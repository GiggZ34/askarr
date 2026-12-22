//! Proposals: the titles the agent suggests in an answer, and what becomes of each one
//! (docs/conception/04-donnees.md, "Propositions et ajouts").
//!
//! A proposal only names a title. Confirming it is a tap of the user, handled by an HTTP
//! route through `additions::AddFlow`; nothing here writes to Radarr or Sonarr.

use std::{collections::HashMap, sync::Arc};

use chrono::{DateTime, Duration, Utc};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, Condition, DbErr, EntityTrait, QueryFilter, QueryOrder, Set,
    sea_query::{Expr, Query},
};
use serde::Serialize;
use thiserror::Error;
use utoipa::ToSchema;

use crate::{
    catalog::{self, Catalog, CatalogError, TitleDetails},
    library::{LibraryReader, LibraryState, Title, TitleRef},
    settings::{GeneralSettings, SettingsError, SettingsStore},
    store::{
        self, Db,
        entities::{conversation_participant, proposal, title},
    },
};

/// Most proposals one answer can carry.
pub const MAX_PER_ANSWER: usize = 5;

pub const PROPOSED: &str = "proposed";
pub const ADDING: &str = "adding";
pub const ADDED: &str = "added";
pub const FAILED: &str = "failed";
pub const DISMISSED: &str = "dismissed";
pub const SUPERSEDED: &str = "superseded";

/// The states a proposal can be confirmed or dismissed from.
const OPEN: [&str; 2] = [PROPOSED, FAILED];

/// Whether a proposal is in a state it can be confirmed or dismissed from.
pub fn is_open(status: &str) -> bool {
    OPEN.contains(&status)
}

/// Whether a proposal is too old to be confirmed.
pub fn is_expired(row: &proposal::Model) -> bool {
    row.expires_at <= store::now()
}

/// What became of an attempt to take a proposal for an addition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Claim {
    Taken,
    /// Open, but too old.
    Expired,
    /// Already taken, added, dismissed or superseded.
    NotOpen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ProposalStatus {
    /// Waiting for the person.
    Proposed,
    /// The addition is being sent.
    Adding,
    Added,
    /// The service failed; the addition can be tried again.
    Failed,
    Dismissed,
    /// Too old to be confirmed. The title can still be added from its details.
    Expired,
    /// Replaced by a later list in the same answer.
    Superseded,
}

/// A proposal as the app shows it, with the present state of its title.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Proposal {
    pub id: String,
    /// From 1, in the order the agent chose.
    pub rank: i32,
    /// Why the agent picked this title for the request.
    pub reason: String,
    pub status: ProposalStatus,
    pub title: Title,
    /// One episode of the series, when the agent found the one the person described.
    pub episode: Option<ProposedEpisode>,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

/// The episode a proposal names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProposedEpisode {
    pub season: i32,
    pub number: i32,
    pub name: Option<String>,
}

/// A title the agent proposes, already checked by the tool.
pub struct NewProposal {
    pub details: TitleDetails,
    pub reason: String,
    pub library: LibraryState,
    pub episode: Option<ProposedEpisode>,
}

#[derive(Debug, Error)]
pub enum ProposalError {
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error(transparent)]
    Settings(#[from] SettingsError),
    #[error(transparent)]
    Db(#[from] DbErr),
}

#[derive(Clone)]
pub struct Proposals {
    db: Db,
    catalog: Catalog,
    settings: SettingsStore,
    library: Arc<dyn LibraryReader>,
}

impl Proposals {
    pub fn new(db: Db, catalog: Catalog, settings: SettingsStore, library: Arc<dyn LibraryReader>) -> Self {
        Self {
            db,
            catalog,
            settings,
            library,
        }
    }

    /// Records the proposals of an answer. Those the answer already carried are
    /// superseded: one answer shows one list.
    pub async fn replace(
        &self,
        profile_id: &str,
        conversation_id: &str,
        message_id: &str,
        items: Vec<NewProposal>,
    ) -> Result<Vec<Proposal>, ProposalError> {
        proposal::Entity::update_many()
            .col_expr(proposal::Column::Status, Expr::value(SUPERSEDED))
            .filter(proposal::Column::MessageId.eq(message_id))
            .filter(proposal::Column::Status.is_in(OPEN))
            .exec(&self.db)
            .await?;

        let ttl_days = self.settings.load::<GeneralSettings>().await?.proposal_ttl_days;
        let now = store::now();
        let mut proposals = Vec::with_capacity(items.len());
        for (index, item) in items.into_iter().enumerate() {
            let row = self.catalog.remember(&item.details).await?;
            let stored = proposal::ActiveModel {
                id: Set(store::new_id()),
                profile_id: Set(profile_id.to_owned()),
                conversation_id: Set(Some(conversation_id.to_owned())),
                message_id: Set(Some(message_id.to_owned())),
                title_id: Set(row.id),
                rank: Set(i32::try_from(index + 1).unwrap_or(i32::MAX)),
                reason: Set(item.reason),
                library_status: Set(item.library.status.as_str().to_owned()),
                status: Set(PROPOSED.to_owned()),
                season: Set(item.episode.as_ref().map(|episode| episode.season)),
                episode: Set(item.episode.as_ref().map(|episode| episode.number)),
                episode_name: Set(item.episode.and_then(|episode| episode.name)),
                expires_at: Set(now + Duration::days(i64::from(ttl_days))),
                created_at: Set(now),
            }
            .insert(&self.db)
            .await?;
            proposals.push(view(
                stored,
                Title {
                    info: item.details.info,
                    library: item.library,
                    fiche: None,
                },
            ));
        }
        Ok(proposals)
    }

    /// What a profile may see and confirm: its own proposals, and those of the
    /// conversations it was invited to.
    fn within_reach(profile_id: &str) -> Condition {
        let invited_to = Query::select()
            .column(conversation_participant::Column::ConversationId)
            .from(conversation_participant::Entity)
            .and_where(conversation_participant::Column::ProfileId.eq(profile_id))
            .and_where(conversation_participant::Column::Status.eq(conversation_participant::ACCEPTED))
            .to_owned();
        Condition::any()
            .add(proposal::Column::ProfileId.eq(profile_id))
            .add(proposal::Column::ConversationId.in_subquery(invited_to))
    }

    /// One proposal a profile can reach, with the present state of its title.
    pub async fn find(&self, profile_id: &str, id: &str) -> Result<Option<Proposal>, DbErr> {
        let found = proposal::Entity::find_by_id(id)
            .filter(Self::within_reach(profile_id))
            .one(&self.db)
            .await?;
        let Some(row) = found else {
            return Ok(None);
        };
        Ok(self.views(vec![row]).await?.pop())
    }

    /// The proposal as stored, with its title: what an addition needs.
    pub async fn stored(
        &self,
        profile_id: &str,
        id: &str,
    ) -> Result<Option<(proposal::Model, title::Model)>, DbErr> {
        let found = proposal::Entity::find_by_id(id)
            .filter(Self::within_reach(profile_id))
            .one(&self.db)
            .await?;
        let Some(row) = found else {
            return Ok(None);
        };
        let title = title::Entity::find_by_id(row.title_id.clone())
            .one(&self.db)
            .await?;
        Ok(title.map(|title| (row, title)))
    }

    /// The proposals of these answers that were not superseded, by answer, in rank order.
    pub async fn of_messages(&self, message_ids: &[String]) -> Result<HashMap<String, Vec<Proposal>>, DbErr> {
        if message_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let rows = proposal::Entity::find()
            .filter(proposal::Column::MessageId.is_in(message_ids.iter().cloned()))
            .filter(proposal::Column::Status.ne(SUPERSEDED))
            .order_by_asc(proposal::Column::Rank)
            .all(&self.db)
            .await?;
        let owners: Vec<Option<String>> = rows.iter().map(|row| row.message_id.clone()).collect();
        let mut by_message: HashMap<String, Vec<Proposal>> = HashMap::new();
        for (owner, proposal) in owners.into_iter().zip(self.views(rows).await?) {
            if let Some(owner) = owner {
                by_message.entry(owner).or_default().push(proposal);
            }
        }
        Ok(by_message)
    }

    /// Takes a proposal for an addition: `proposed` or `failed`, and not expired, becomes
    /// `adding`. Only one of two confirmations sent together takes it, so they give one
    /// addition. `row` is the proposal as read before: it tells why it was not taken.
    pub async fn claim(&self, row: &proposal::Model) -> Result<Claim, DbErr> {
        let claimed = proposal::Entity::update_many()
            .col_expr(proposal::Column::Status, Expr::value(ADDING))
            .filter(proposal::Column::Id.eq(row.id.as_str()))
            .filter(proposal::Column::Status.is_in(OPEN))
            .filter(proposal::Column::ExpiresAt.gt(store::now()))
            .exec(&self.db)
            .await?;
        Ok(if claimed.rows_affected == 1 {
            Claim::Taken
        } else if is_open(&row.status) && is_expired(row) {
            Claim::Expired
        } else {
            Claim::NotOpen
        })
    }

    /// Writes what the addition gave.
    pub async fn settle(&self, id: &str, status: &str) -> Result<(), DbErr> {
        proposal::Entity::update_many()
            .col_expr(proposal::Column::Status, Expr::value(status))
            .filter(proposal::Column::Id.eq(id))
            .exec(&self.db)
            .await?;
        Ok(())
    }

    /// Sets a proposal aside. False when it is no longer open.
    pub async fn dismiss(&self, id: &str) -> Result<bool, DbErr> {
        let dismissed = proposal::Entity::update_many()
            .col_expr(proposal::Column::Status, Expr::value(DISMISSED))
            .filter(proposal::Column::Id.eq(id))
            .filter(proposal::Column::Status.is_in(OPEN))
            .exec(&self.db)
            .await?;
        Ok(dismissed.rows_affected == 1)
    }

    /// The stored proposals with their titles and the present state of each in the library.
    async fn views(&self, rows: Vec<proposal::Model>) -> Result<Vec<Proposal>, DbErr> {
        let title_ids: Vec<String> = rows.iter().map(|row| row.title_id.clone()).collect();
        let titles: HashMap<String, title::Model> = title::Entity::find()
            .filter(title::Column::Id.is_in(title_ids))
            .all(&self.db)
            .await?
            .into_iter()
            .map(|title| (title.id.clone(), title))
            .collect();
        let known: Vec<(proposal::Model, catalog::TitleInfo, TitleRef)> = rows
            .into_iter()
            .filter_map(|row| {
                let stored = titles.get(&row.title_id)?;
                let info = catalog::stored_title(stored)?;
                let reference = TitleRef {
                    media_type: info.media_type,
                    tmdb_id: info.tmdb_id,
                    tvdb_id: stored.tvdb_id,
                };
                Some((row, info, reference))
            })
            .collect();
        let references: Vec<TitleRef> = known.iter().map(|(_, _, reference)| *reference).collect();
        let states = self.library.states(&references).await;
        Ok(known
            .into_iter()
            .zip(states)
            .map(|((row, info, _), library)| {
                view(
                    row,
                    Title {
                        info,
                        library,
                        fiche: None,
                    },
                )
            })
            .collect())
    }
}

fn view(row: proposal::Model, title: Title) -> Proposal {
    let status = match row.status.as_str() {
        ADDING => ProposalStatus::Adding,
        ADDED => ProposalStatus::Added,
        DISMISSED => ProposalStatus::Dismissed,
        SUPERSEDED => ProposalStatus::Superseded,
        _ if is_expired(&row) => ProposalStatus::Expired,
        FAILED => ProposalStatus::Failed,
        _ => ProposalStatus::Proposed,
    };
    Proposal {
        id: row.id,
        rank: row.rank,
        reason: row.reason,
        status,
        title,
        episode: row
            .season
            .zip(row.episode)
            .map(|(season, number)| ProposedEpisode {
                season,
                number,
                name: row.episode_name,
            }),
        created_at: row.created_at.and_utc(),
        expires_at: row.expires_at.and_utc(),
    }
}
