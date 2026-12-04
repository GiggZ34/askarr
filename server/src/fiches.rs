//! Records ("fiches"): the rating and the review the person gives a title, and whether
//! it was watched (docs/conception/04-donnees.md, "Fiches").
//!
//! One record per title. A record is never removed because its title left the library:
//! the rating outlives the file.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use sea_orm::{
    ActiveModelTrait, ColumnTrait, DbErr, EntityTrait, Order, PaginatorTrait, QueryFilter, QueryOrder,
    QuerySelect, Select, Set,
    sea_query::{Expr, ExprTrait, Query},
};
use serde::Serialize;
use thiserror::Error;
use utoipa::ToSchema;

use crate::{
    catalog::{self, Catalog, CatalogError, TitleInfo},
    connectors::tmdb::MediaType,
    store::{
        self, Db,
        entities::{fiche, title},
    },
    taste::Rated,
};

/// Records per page of a list.
pub const PAGE_SIZE: u64 = 20;
pub const MAX_REVIEW_CHARS: usize = 5000;
/// A rating is a whole number from 1 to 10.
const MIN_RATING: i32 = 1;
const MAX_RATING: i32 = 10;

const WATCHED: &str = "watched";
const IN_PROGRESS: &str = "in_progress";
const MANUAL: &str = "manual";
const JELLYFIN: &str = "jellyfin";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum WatchStatus {
    Watched,
    /// A series with episodes still to watch.
    InProgress,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum FicheSource {
    /// Created by the import of the watch history.
    Jellyfin,
    /// Written by the person.
    Manual,
}

/// The record of a title, as a list of titles carries it.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct FicheSummary {
    pub id: String,
    /// A whole number from 1 to 10. Absent: not rated yet.
    pub rating: Option<i32>,
    pub has_review: bool,
    pub watch_status: WatchStatus,
    pub watched_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Fiche {
    pub id: String,
    pub title: TitleInfo,
    /// A whole number from 1 to 10. Absent: not rated yet.
    pub rating: Option<i32>,
    pub review: Option<String>,
    pub watch_status: WatchStatus,
    /// Last complete viewing.
    pub watched_at: Option<DateTime<Utc>>,
    /// Series: episodes watched so far.
    pub episodes_watched: Option<i32>,
    pub source: FicheSource,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// What the person writes in a record. Each field replaces the stored one.
#[derive(Debug, Clone, Default)]
pub struct FicheInput {
    pub rating: Option<i32>,
    pub review: Option<String>,
    pub watched_at: Option<DateTime<Utc>>,
}

/// A title of the watch history, as the agent reads it.
#[derive(Debug, Clone)]
pub struct Viewed {
    pub title: TitleInfo,
    pub status: WatchStatus,
    /// When it was watched; when its record last changed if the date is not known.
    pub date: DateTime<Utc>,
    pub rating: Option<i32>,
    /// Series: episodes watched so far.
    pub episodes_watched: Option<i32>,
}

/// What the watch history says of a title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Viewing {
    pub status: WatchStatus,
    /// Last complete viewing.
    pub watched_at: Option<DateTime<Utc>>,
    /// Series: episodes watched so far.
    pub episodes_watched: Option<i32>,
    pub jellyfin_item_id: String,
}

/// What recording a viewing did to the record of the title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recorded {
    Created,
    Updated,
    Unchanged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FicheSort {
    /// Last changed first.
    #[default]
    Recent,
    /// Best rated first, unrated last.
    Rating,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct FicheFilter {
    pub media_type: Option<MediaType>,
    /// `Some(false)`: only the records waiting for a rating.
    pub rated: Option<bool>,
    pub sort: FicheSort,
}

#[derive(Debug, Error)]
pub enum FicheError {
    #[error("no such record")]
    NotFound,
    #[error("{field}: {reason}")]
    Invalid { field: &'static str, reason: String },
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error(transparent)]
    Db(#[from] DbErr),
}

#[derive(Clone)]
pub struct Fiches {
    db: Db,
    catalog: Catalog,
}

/// Refuses a rating that is not from 1 to 10.
fn checked_rating(rating: i32) -> Result<i32, FicheError> {
    if (MIN_RATING..=MAX_RATING).contains(&rating) {
        Ok(rating)
    } else {
        Err(FicheError::Invalid {
            field: "rating",
            reason: format!("expected a whole number from {MIN_RATING} to {MAX_RATING}"),
        })
    }
}

fn watch_status(row: &fiche::Model) -> WatchStatus {
    if row.watch_status == IN_PROGRESS {
        WatchStatus::InProgress
    } else {
        WatchStatus::Watched
    }
}

fn summary(row: &fiche::Model) -> FicheSummary {
    FicheSummary {
        id: row.id.clone(),
        rating: row.rating,
        has_review: row.review.is_some(),
        watch_status: watch_status(row),
        watched_at: row.watched_at.map(|at| at.and_utc()),
    }
}

fn view(row: fiche::Model, title: TitleInfo) -> Fiche {
    Fiche {
        rating: row.rating,
        watch_status: watch_status(&row),
        source: if row.source == JELLYFIN {
            FicheSource::Jellyfin
        } else {
            FicheSource::Manual
        },
        watched_at: row.watched_at.map(|at| at.and_utc()),
        created_at: row.created_at.and_utc(),
        updated_at: row.updated_at.and_utc(),
        id: row.id,
        title,
        review: row.review,
        episodes_watched: row.episodes_watched,
    }
}

impl Fiches {
    pub fn new(db: Db, catalog: Catalog) -> Self {
        Self { db, catalog }
    }

    /// Writes the record of a title, creating it at the first rating or review. A record
    /// written by hand counts the title as watched.
    pub async fn put(
        &self,
        profile_id: &str,
        media_type: MediaType,
        tmdb_id: i32,
        input: FicheInput,
    ) -> Result<Fiche, FicheError> {
        let rating = input.rating.map(checked_rating).transpose()?;
        let review = input
            .review
            .map(|review| review.trim().to_owned())
            .filter(|review| !review.is_empty());
        if review
            .as_ref()
            .is_some_and(|review| review.chars().count() > MAX_REVIEW_CHARS)
        {
            return Err(FicheError::Invalid {
                field: "review",
                reason: format!("at most {MAX_REVIEW_CHARS} characters"),
            });
        }
        let watched_at = input.watched_at.map(|at| at.naive_utc());

        let details = self.catalog.details(media_type, tmdb_id).await?;
        let stored = self.catalog.remember(&details).await?;
        let existing = fiche::Entity::find()
            .filter(fiche::Column::ProfileId.eq(profile_id))
            .filter(fiche::Column::TitleId.eq(stored.id.clone()))
            .one(&self.db)
            .await?;
        let now = store::now();
        let row = match existing {
            Some(existing) => {
                let mut changed: fiche::ActiveModel = existing.into();
                changed.rating = Set(rating);
                changed.review = Set(review);
                changed.watched_at = Set(watched_at);
                changed.updated_at = Set(now);
                changed.update(&self.db).await?
            }
            None => {
                fiche::ActiveModel {
                    id: Set(store::new_id()),
                    profile_id: Set(profile_id.to_owned()),
                    title_id: Set(stored.id),
                    rating: Set(rating),
                    review: Set(review),
                    watch_status: Set(WATCHED.to_owned()),
                    watched_at: Set(watched_at),
                    episodes_watched: Set(None),
                    source: Set(MANUAL.to_owned()),
                    jellyfin_item_id: Set(None),
                    created_at: Set(now),
                    updated_at: Set(now),
                }
                .insert(&self.db)
                .await?
            }
        };
        Ok(view(row, details.info))
    }

    /// Writes what the watch history says of a title: creates its record, without a
    /// rating, or brings its state up to date. The rating and the review are never
    /// touched, and a title watched to the end never goes back to "in progress".
    pub async fn record_viewing(
        &self,
        profile_id: &str,
        media_type: MediaType,
        tmdb_id: i32,
        viewing: Viewing,
    ) -> Result<Recorded, FicheError> {
        let status = match viewing.status {
            WatchStatus::Watched => WATCHED,
            WatchStatus::InProgress => IN_PROGRESS,
        };
        let watched_at = viewing.watched_at.map(|at| at.naive_utc());
        // A title already known needs nothing from TMDB.
        let known = title::Entity::find()
            .filter(title::Column::MediaType.eq(media_type.as_str()))
            .filter(title::Column::TmdbId.eq(tmdb_id))
            .one(&self.db)
            .await?;
        let existing = match &known {
            Some(title) => {
                fiche::Entity::find()
                    .filter(fiche::Column::ProfileId.eq(profile_id))
                    .filter(fiche::Column::TitleId.eq(title.id.clone()))
                    .one(&self.db)
                    .await?
            }
            None => None,
        };
        let now = store::now();
        let Some(existing) = existing else {
            let title_id = match known {
                Some(title) => title.id,
                None => {
                    let details = self.catalog.details(media_type, tmdb_id).await?;
                    self.catalog.remember(&details).await?.id
                }
            };
            fiche::ActiveModel {
                id: Set(store::new_id()),
                profile_id: Set(profile_id.to_owned()),
                title_id: Set(title_id),
                rating: Set(None),
                review: Set(None),
                watch_status: Set(status.to_owned()),
                watched_at: Set(watched_at),
                episodes_watched: Set(viewing.episodes_watched),
                source: Set(JELLYFIN.to_owned()),
                jellyfin_item_id: Set(Some(viewing.jellyfin_item_id)),
                created_at: Set(now),
                updated_at: Set(now),
            }
            .insert(&self.db)
            .await?;
            return Ok(Recorded::Created);
        };

        let status = if existing.watch_status == WATCHED {
            WATCHED
        } else {
            status
        };
        // The later of the two dates: a viewing noted by hand is not pushed back.
        let watched_at = match (existing.watched_at, watched_at) {
            (Some(stored), Some(seen)) => Some(Ord::max(stored, seen)),
            (stored, seen) => seen.or(stored),
        };
        let episodes_watched = viewing.episodes_watched.or(existing.episodes_watched);
        let jellyfin_item_id = Some(viewing.jellyfin_item_id);
        if existing.watch_status == status
            && existing.watched_at == watched_at
            && existing.episodes_watched == episodes_watched
            && existing.jellyfin_item_id == jellyfin_item_id
        {
            return Ok(Recorded::Unchanged);
        }
        let mut changed: fiche::ActiveModel = existing.into();
        changed.watch_status = Set(status.to_owned());
        changed.watched_at = Set(watched_at);
        changed.episodes_watched = Set(episodes_watched);
        changed.jellyfin_item_id = Set(jellyfin_item_id);
        changed.updated_at = Set(now);
        changed.update(&self.db).await?;
        Ok(Recorded::Updated)
    }

    /// How many titles have a record in a profile.
    pub async fn count(&self, profile_id: &str) -> Result<u64, FicheError> {
        Ok(fiche::Entity::find()
            .filter(fiche::Column::ProfileId.eq(profile_id))
            .count(&self.db)
            .await?)
    }

    /// Every rated title, for the taste profile.
    pub async fn rated(&self, profile_id: &str) -> Result<Vec<Rated>, FicheError> {
        let rows = fiche::Entity::find()
            .filter(fiche::Column::ProfileId.eq(profile_id))
            .filter(fiche::Column::Rating.is_not_null())
            .all(&self.db)
            .await?;
        let titles = self.titles_of(&rows).await?;
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                Some(Rated {
                    title: catalog::stored_title(titles.get(&row.title_id)?)?,
                    rating: row.rating?,
                    review: row.review,
                    updated_at: row.updated_at.and_utc(),
                })
            })
            .collect())
    }

    /// The titles watched, the most recent first: those of one kind or of both, since a
    /// day or since ever.
    pub async fn watch_history(
        &self,
        profile_id: &str,
        media_type: Option<MediaType>,
        since: Option<DateTime<Utc>>,
        limit: usize,
    ) -> Result<Vec<Viewed>, FicheError> {
        let filter = FicheFilter {
            media_type,
            ..FicheFilter::default()
        };
        let rows = Self::selection(Some(profile_id), filter).all(&self.db).await?;
        let titles = self.titles_of(&rows).await?;
        let mut viewed: Vec<Viewed> = rows
            .into_iter()
            .filter_map(|row| {
                Some(Viewed {
                    title: catalog::stored_title(titles.get(&row.title_id)?)?,
                    status: watch_status(&row),
                    date: row.watched_at.unwrap_or(row.updated_at).and_utc(),
                    rating: row.rating,
                    episodes_watched: row.episodes_watched,
                })
            })
            .filter(|viewed| since.is_none_or(|since| viewed.date >= since))
            .collect();
        // The dates are compared here: where a record has none, the day it changed
        // stands for it, which the database cannot sort on the same way everywhere.
        viewed.sort_by(|a, b| b.date.cmp(&a.date).then(a.title.tmdb_id.cmp(&b.title.tmdb_id)));
        viewed.truncate(limit);
        Ok(viewed)
    }

    async fn titles_of(&self, rows: &[fiche::Model]) -> Result<HashMap<String, title::Model>, FicheError> {
        Ok(title::Entity::find()
            .filter(title::Column::Id.is_in(rows.iter().map(|row| row.title_id.clone())))
            .all(&self.db)
            .await?
            .into_iter()
            .map(|title| (title.id.clone(), title))
            .collect())
    }

    /// A record of a profile. One of another profile is not found.
    pub async fn get(&self, profile_id: &str, id: &str) -> Result<Fiche, FicheError> {
        let row = fiche::Entity::find_by_id(id)
            .filter(fiche::Column::ProfileId.eq(profile_id))
            .one(&self.db)
            .await?
            .ok_or(FicheError::NotFound)?;
        let title = title::Entity::find_by_id(row.title_id.clone())
            .one(&self.db)
            .await?
            .as_ref()
            .and_then(catalog::stored_title)
            .ok_or(FicheError::NotFound)?;
        Ok(view(row, title))
    }

    pub async fn delete(&self, profile_id: &str, id: &str) -> Result<(), FicheError> {
        let deleted = fiche::Entity::delete_many()
            .filter(fiche::Column::Id.eq(id))
            .filter(fiche::Column::ProfileId.eq(profile_id))
            .exec(&self.db)
            .await?;
        if deleted.rows_affected == 0 {
            return Err(FicheError::NotFound);
        }
        Ok(())
    }

    /// The records a filter keeps, in its order: those of one profile, or of all.
    fn selection(profile_id: Option<&str>, filter: FicheFilter) -> Select<fiche::Entity> {
        let mut query = fiche::Entity::find();
        if let Some(profile_id) = profile_id {
            query = query.filter(fiche::Column::ProfileId.eq(profile_id));
        }
        if let Some(media_type) = filter.media_type {
            query = query.filter(
                fiche::Column::TitleId.in_subquery(
                    Query::select()
                        .column(title::Column::Id)
                        .from(title::Entity)
                        .and_where(title::Column::MediaType.eq(media_type.as_str()))
                        .to_owned(),
                ),
            );
        }
        query = match filter.rated {
            Some(true) => query.filter(fiche::Column::Rating.is_not_null()),
            Some(false) => query.filter(fiche::Column::Rating.is_null()),
            None => query,
        };
        if filter.sort == FicheSort::Rating {
            // Databases do not agree on where empty values sort: they are put last here.
            query = query
                .order_by(Expr::col(fiche::Column::Rating).is_null(), Order::Asc)
                .order_by_desc(fiche::Column::Rating);
        }
        query
            .order_by_desc(fiche::Column::UpdatedAt)
            .order_by_desc(fiche::Column::Id)
    }

    /// One page of the records, and the number of pages. `page` starts at 1.
    pub async fn list(
        &self,
        profile_id: &str,
        filter: FicheFilter,
        page: u64,
    ) -> Result<(Vec<Fiche>, u64), FicheError> {
        let pages = Self::selection(Some(profile_id), filter).paginate(&self.db, PAGE_SIZE);
        let total_pages = pages.num_pages().await?;
        let rows = pages.fetch_page(store::page_index(page)).await?;
        Ok((self.views(rows).await?, total_pages))
    }

    /// Every record a filter keeps: for the lists that sort them by what Radarr and
    /// Sonarr hold, which the database does not know.
    pub async fn all(&self, profile_id: &str, filter: FicheFilter) -> Result<Vec<Fiche>, FicheError> {
        let rows = Self::selection(Some(profile_id), filter).all(&self.db).await?;
        self.views(rows).await
    }

    /// The records of every profile: for the index of the reviews, which holds them all.
    pub async fn of_everyone(&self) -> Result<Vec<Fiche>, FicheError> {
        let rows = Self::selection(None, FicheFilter::default())
            .all(&self.db)
            .await?;
        self.views(rows).await
    }

    async fn views(&self, rows: Vec<fiche::Model>) -> Result<Vec<Fiche>, FicheError> {
        let titles: HashMap<String, title::Model> = title::Entity::find()
            .filter(title::Column::Id.is_in(rows.iter().map(|row| row.title_id.clone())))
            .all(&self.db)
            .await?
            .into_iter()
            .map(|title| (title.id.clone(), title))
            .collect();
        let fiches = rows
            .into_iter()
            .filter_map(|row| {
                let title = catalog::stored_title(titles.get(&row.title_id)?)?;
                Some(view(row, title))
            })
            .collect();
        Ok(fiches)
    }

    /// The records of these titles, for the lists that show them.
    pub async fn summaries(
        &self,
        profile_id: &str,
        titles: &[(MediaType, i32)],
    ) -> Result<HashMap<(MediaType, i32), FicheSummary>, DbErr> {
        if titles.is_empty() {
            return Ok(HashMap::new());
        }
        let known: HashMap<String, (MediaType, i32)> = title::Entity::find()
            .filter(title::Column::TmdbId.is_in(titles.iter().map(|(_, tmdb_id)| *tmdb_id)))
            .all(&self.db)
            .await?
            .into_iter()
            .filter_map(|row| {
                let key = (MediaType::parse(&row.media_type)?, row.tmdb_id);
                titles.contains(&key).then_some((row.id, key))
            })
            .collect();
        if known.is_empty() {
            return Ok(HashMap::new());
        }
        let rows = fiche::Entity::find()
            .filter(fiche::Column::ProfileId.eq(profile_id))
            .filter(fiche::Column::TitleId.is_in(known.keys().cloned()))
            .limit(u64::try_from(titles.len()).unwrap_or(u64::MAX))
            .all(&self.db)
            .await?;
        Ok(rows
            .iter()
            .filter_map(|row| Some((*known.get(&row.title_id)?, summary(row))))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ratings_are_whole_numbers_from_1_to_10() {
        for accepted in [1, 7, 10] {
            assert_eq!(checked_rating(accepted).ok(), Some(accepted));
        }
        for refused in [-1, 0, 11] {
            assert!(checked_rating(refused).is_err(), "{refused}");
        }
    }
}
