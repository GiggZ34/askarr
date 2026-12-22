//! Additions to Radarr and Sonarr: the flow of one, from the check of the sources to the
//! journal, and the journal of what Askarr added there and of the attempts that failed
//! (docs/conception/04-donnees.md, "Propositions et ajouts").

use std::collections::HashMap;

use sea_orm::{
    ActiveModelTrait, ColumnTrait, DbErr, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, Set,
};
use thiserror::Error;

use crate::{
    catalog::{Catalog, CatalogError, TitleDetails},
    connectors::{Service, tmdb::MediaType},
    http::UserAction,
    library::{self, AddError, AddRequest, Added, EpisodeRequest, Library, TitleRef},
    proposals::{self, Claim, Proposals},
    sources::{SourceQuery, Sources},
    store::{
        self, Db,
        entities::{addition, title},
    },
};

/// Entries per page of the journal.
pub const PAGE_SIZE: u64 = 20;

pub const OUTCOME_ADDED: &str = "added";
pub const OUTCOME_FAILED: &str = "failed";

#[derive(Clone)]
pub struct Additions {
    db: Db,
}

impl Additions {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    /// Writes one entry. `outcome` is the id of the title in the service, or the code of
    /// the error the service failed with.
    pub async fn record(
        &self,
        profile_id: &str,
        title_id: &str,
        proposal_id: Option<&str>,
        service: Service,
        outcome: Result<i32, &str>,
    ) -> Result<addition::Model, DbErr> {
        addition::ActiveModel {
            id: Set(store::new_id()),
            profile_id: Set(profile_id.to_owned()),
            title_id: Set(title_id.to_owned()),
            proposal_id: Set(proposal_id.map(str::to_owned)),
            service: Set(service.as_str().to_owned()),
            service_id: Set(outcome.ok()),
            outcome: Set(if outcome.is_ok() {
                OUTCOME_ADDED
            } else {
                OUTCOME_FAILED
            }
            .to_owned()),
            error_code: Set(outcome.err().map(str::to_owned)),
            created_at: Set(store::now()),
        }
        .insert(&self.db)
        .await
    }

    /// One page of the journal, newest first, with the title of each entry, and the
    /// number of pages. `page` starts at 1.
    pub async fn page(&self, page: u64) -> Result<(Vec<(addition::Model, title::Model)>, u64), DbErr> {
        let pages = addition::Entity::find()
            // Ids are UUID v7: they sort entries written in the same instant.
            .order_by_desc(addition::Column::CreatedAt)
            .order_by_desc(addition::Column::Id)
            .paginate(&self.db, PAGE_SIZE);
        let total_pages = pages.num_pages().await?;
        let entries = pages.fetch_page(store::page_index(page)).await?;

        let title_ids: Vec<String> = entries.iter().map(|e| e.title_id.clone()).collect();
        let titles: HashMap<String, title::Model> = title::Entity::find()
            .filter(title::Column::Id.is_in(title_ids))
            .all(&self.db)
            .await?
            .into_iter()
            .map(|t| (t.id.clone(), t))
            .collect();
        let entries = entries
            .into_iter()
            .filter_map(|entry| {
                let title = titles.get(&entry.title_id)?.clone();
                Some((entry, title))
            })
            .collect();
        Ok((entries, total_pages))
    }
}

/// Why an addition was not made, or not recorded.
#[derive(Debug, Error)]
pub enum AdditionError {
    /// The indexers have nothing to download for the title, or nothing under the size
    /// limit. Forcing the addition passes over it.
    #[error("the indexers have nothing to download for this title")]
    NoSource {
        found: u32,
        under_limit: Option<u32>,
        limit_gb: Option<f64>,
    },
    #[error("unknown proposal")]
    UnknownProposal,
    #[error("the proposal is too old to be confirmed")]
    ProposalExpired,
    #[error("the proposal was already handled")]
    ProposalNotOpen,
    /// The stored title of a proposal has a media type nothing knows.
    #[error("unreadable stored title")]
    UnreadableTitle,
    /// Only a season still to come is pre-ordered.
    #[error("this season is not one still to come")]
    SeasonNotUpcoming,
    /// Refused by the library, or failed in Radarr or Sonarr.
    #[error(transparent)]
    Add(#[from] AddError),
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error(transparent)]
    Db(#[from] DbErr),
}

/// A title added by hand, with its entry in the journal.
pub struct NewAddition {
    pub entry: addition::Model,
    pub details: TitleDetails,
    pub title: TitleRef,
}

/// The title an entry of the journal points to.
enum JournalTitle<'a> {
    /// Already stored, as the title of a proposal is.
    Stored(&'a str),
    /// Stored once the service was asked.
    Details(&'a TitleDetails),
}

/// What an addition goes through: the sources, the library, the journal, and the
/// proposal it may come from.
pub struct AddFlow<'a> {
    pub sources: &'a Sources,
    pub library: &'a Library,
    pub additions: &'a Additions,
    pub catalog: &'a Catalog,
    pub proposals: &'a Proposals,
}

impl AddFlow<'_> {
    /// Refuses an addition the indexers have nothing for, unless it is forced. A check
    /// that cannot be made does not stand in the way: Prowlarr is a help, not a gate.
    pub async fn check_sources(&self, title: &SourceQuery, force: bool) -> Result<(), AdditionError> {
        if force {
            return Ok(());
        }
        match self.sources.report(title).await {
            Ok(report) if report.nothing_to_download() => Err(AdditionError::NoSource {
                found: report.found,
                under_limit: report.under_limit,
                limit_gb: report.limit_gb,
            }),
            Ok(_) => Ok(()),
            Err(error) => {
                tracing::warn!(%error, "could not check the sources of a title: it is added anyway");
                Ok(())
            }
        }
    }

    /// Adds a title chosen by hand, and records it in the journal.
    pub async fn add_title(
        &self,
        proof: UserAction,
        profile_id: &str,
        device_id: &str,
        media_type: MediaType,
        tmdb_id: i32,
        force: bool,
    ) -> Result<NewAddition, AdditionError> {
        let details = self.catalog.details(media_type, tmdb_id).await?;
        self.check_sources(&source_query(&details), force).await?;
        let title = TitleRef {
            media_type: details.info.media_type,
            tmdb_id: details.info.tmdb_id,
            tvdb_id: details.tvdb_id,
        };
        let request = AddRequest {
            title,
            is_anime: details.info.is_anime,
            forced: force,
        };
        let (_, entry) = self
            .add_and_record(
                proof,
                profile_id,
                device_id,
                JournalTitle::Details(&details),
                None,
                request,
            )
            .await?;
        Ok(NewAddition {
            entry,
            details,
            title,
        })
    }

    /// Adds the title of a proposal, records it in the journal, and writes what became of
    /// the proposal.
    pub async fn confirm(
        &self,
        proof: UserAction,
        profile_id: &str,
        device_id: &str,
        proposal_id: &str,
        force: bool,
    ) -> Result<Added, AdditionError> {
        let (row, title) = self
            .proposals
            .stored(profile_id, proposal_id)
            .await?
            .ok_or(AdditionError::UnknownProposal)?;
        let media_type = MediaType::parse(&title.media_type);
        // Before the proposal is taken: a refusal leaves it open, to be forced or left.
        if let Some(media_type) = media_type {
            let query = SourceQuery {
                media_type,
                tmdb_id: title.tmdb_id,
                titles: std::iter::once(title.title.clone())
                    .chain(title.original_title.clone())
                    .collect(),
                year: title.year,
                release_date: None,
            };
            self.check_sources(&query, force).await?;
        }
        // Only one request takes the proposal: two confirmations sent together add once.
        match self.proposals.claim(&row).await? {
            Claim::Taken => {}
            Claim::Expired => return Err(AdditionError::ProposalExpired),
            Claim::NotOpen => return Err(AdditionError::ProposalNotOpen),
        }
        let Some(media_type) = media_type else {
            self.proposals.settle(proposal_id, proposals::PROPOSED).await?;
            return Err(AdditionError::UnreadableTitle);
        };
        // A proposal that names one episode asks for that episode, not for the series.
        if let (Some(season), Some(episode)) = (row.season, row.episode) {
            return match self
                .take_episodes(proof, profile_id, title.tmdb_id, season, Some(episode))
                .await
            {
                Ok(entry) => {
                    self.proposals.settle(proposal_id, proposals::ADDED).await?;
                    Ok(Added {
                        service: Service::Sonarr,
                        service_id: entry.service_id.unwrap_or_default(),
                    })
                }
                // It stays open: the episode can be asked for again.
                Err(error) => {
                    self.proposals.settle(proposal_id, proposals::PROPOSED).await?;
                    Err(error)
                }
            };
        }
        let request = AddRequest {
            title: TitleRef {
                media_type,
                tmdb_id: title.tmdb_id,
                tvdb_id: title.tvdb_id,
            },
            is_anime: title.is_anime,
            forced: force,
        };
        let (added, _) = self
            .add_and_record(
                proof,
                profile_id,
                device_id,
                JournalTitle::Stored(&title.id),
                Some(proposal_id),
                request,
            )
            .await?;
        Ok(added)
    }

    /// Asks the service for the title and records the answer in the journal, then, for a
    /// proposal, writes what became of it.
    async fn add_and_record(
        &self,
        proof: UserAction,
        profile_id: &str,
        device_id: &str,
        title: JournalTitle<'_>,
        proposal_id: Option<&str>,
        request: AddRequest,
    ) -> Result<(Added, addition::Model), AdditionError> {
        let media_type = request.title.media_type;
        let tmdb_id = request.title.tmdb_id;
        let service = library::service_for(media_type);
        match self.library.add(proof, request).await {
            Ok(added) => {
                let title_id = self.title_id(title).await?;
                let entry = self
                    .additions
                    .record(profile_id, &title_id, proposal_id, service, Ok(added.service_id))
                    .await?;
                match proposal_id {
                    Some(proposal_id) => {
                        self.proposals.settle(proposal_id, proposals::ADDED).await?;
                        tracing::info!(
                            service = service.as_str(),
                            media_type = media_type.as_str(),
                            tmdb_id,
                            proposal_id = %proposal_id,
                            device_id = %device_id,
                            "proposal confirmed"
                        );
                    }
                    None => tracing::info!(
                        service = service.as_str(),
                        media_type = media_type.as_str(),
                        tmdb_id,
                        device_id = %device_id,
                        "title added"
                    ),
                }
                Ok((added, entry))
            }
            // The service was asked and failed: the attempt is kept in the journal, and a
            // proposal can be confirmed again.
            Err(AddError::Connector(error)) => {
                let title_id = self.title_id(title).await?;
                self.additions
                    .record(profile_id, &title_id, proposal_id, service, Err(&error.code()))
                    .await?;
                if let Some(proposal_id) = proposal_id {
                    self.proposals.settle(proposal_id, proposals::FAILED).await?;
                }
                Err(AddError::Connector(error).into())
            }
            // Refused before anything was sent: a proposal stays open, and shows the state
            // of its title as it is now.
            Err(refusal) => {
                if let Some(proposal_id) = proposal_id {
                    self.proposals.settle(proposal_id, proposals::PROPOSED).await?;
                }
                Err(refusal.into())
            }
        }
    }

    /// Pre-orders the season still to come of a series Sonarr holds, and writes it in
    /// the journal.
    pub async fn preorder_season(
        &self,
        proof: UserAction,
        profile_id: &str,
        tmdb_id: i32,
        season: i32,
    ) -> Result<addition::Model, AdditionError> {
        let details = self.catalog.details(MediaType::Tv, tmdb_id).await?;
        if details
            .info
            .upcoming
            .as_ref()
            .and_then(|upcoming| upcoming.season)
            != Some(season)
        {
            return Err(AdditionError::SeasonNotUpcoming);
        }
        let title = TitleRef {
            media_type: MediaType::Tv,
            tmdb_id,
            tvdb_id: details.tvdb_id,
        };
        let series_id = self
            .library
            .monitor_season(proof, title, details.info.is_anime, season)
            .await?;
        let title_id = self.title_id(JournalTitle::Details(&details)).await?;
        Ok(self
            .additions
            .record(profile_id, &title_id, None, Service::Sonarr, Ok(series_id))
            .await?)
    }

    /// Asks Sonarr for one episode of a series, or for a whole season when `episode` is
    /// none, and writes it in the journal. A series Sonarr does not hold is given to it.
    pub async fn take_episodes(
        &self,
        proof: UserAction,
        profile_id: &str,
        tmdb_id: i32,
        season: i32,
        episode: Option<i32>,
    ) -> Result<addition::Model, AdditionError> {
        let details = self.catalog.details(MediaType::Tv, tmdb_id).await?;
        // Before Sonarr is given anything: TMDB must know what is asked for.
        if !details.season_list.iter().any(|known| known.number == season) {
            return Err(AddError::SeasonUnknown.into());
        }
        let air_date = match episode {
            Some(number) => {
                self.catalog
                    .season(tmdb_id, season)
                    .await?
                    .iter()
                    .find(|known| known.number == number)
                    .ok_or(AddError::EpisodeUnknown)?
                    .air_date
            }
            None => None,
        };
        let request = EpisodeRequest {
            title: TitleRef {
                media_type: MediaType::Tv,
                tmdb_id,
                tvdb_id: details.tvdb_id,
            },
            is_anime: details.info.is_anime,
            season,
            episode,
            air_date,
        };
        match self.library.take_episodes(proof, request).await {
            Ok(series_id) => {
                let title_id = self.title_id(JournalTitle::Details(&details)).await?;
                tracing::info!(tmdb_id, season, episode, "episodes asked for");
                Ok(self
                    .additions
                    .record(profile_id, &title_id, None, Service::Sonarr, Ok(series_id))
                    .await?)
            }
            // Sonarr was asked and failed: the attempt is kept in the journal.
            Err(AddError::Connector(error)) => {
                let title_id = self.title_id(JournalTitle::Details(&details)).await?;
                self.additions
                    .record(profile_id, &title_id, None, Service::Sonarr, Err(&error.code()))
                    .await?;
                Err(AddError::Connector(error).into())
            }
            Err(refusal) => Err(refusal.into()),
        }
    }

    async fn title_id(&self, title: JournalTitle<'_>) -> Result<String, CatalogError> {
        Ok(match title {
            JournalTitle::Stored(id) => id.to_owned(),
            JournalTitle::Details(details) => self.catalog.remember(details).await?.id,
        })
    }
}

/// What the indexers are asked for a title.
pub fn source_query(details: &TitleDetails) -> SourceQuery {
    SourceQuery {
        media_type: details.info.media_type,
        tmdb_id: details.info.tmdb_id,
        titles: std::iter::once(details.info.title.clone())
            .chain(details.info.original_title.clone())
            .collect(),
        year: details.info.year,
        release_date: details.release_date,
    }
}
