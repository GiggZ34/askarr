//! The titles a person keeps to watch (docs/conception/01-produit.md, "À regarder").
//!
//! Without Radarr or Sonarr, a proposal cannot be added to a library: it goes here, and
//! the person watches it on a platform. Each item says which of their subscriptions
//! include it. Every profile has its own list.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use sea_orm::{
    ColumnTrait, DbErr, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, Set, sea_query::OnConflict,
};
use serde::Serialize;
use thiserror::Error;
use utoipa::ToSchema;

use crate::{
    catalog::{self, Catalog, CatalogError, TitleInfo},
    connectors::tmdb::MediaType,
    store::{
        self, Db,
        entities::{title, watchlist_entry},
    },
    streaming::{OnSubscription, Streaming},
};

/// A list is for what one means to watch, not a catalogue.
pub const MAX_ITEMS: u64 = 500;

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WatchlistItem {
    #[serde(flatten)]
    pub info: TitleInfo,
    pub added_at: DateTime<Utc>,
    /// The person's subscriptions that include it, those of other countries included.
    pub on_subscriptions: Vec<OnSubscription>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct WatchlistView {
    /// The last kept first.
    pub items: Vec<WatchlistItem>,
}

#[derive(Debug, Error)]
pub enum WatchlistError {
    #[error("the list holds {MAX_ITEMS} titles at most")]
    Full,
    #[error(transparent)]
    Catalog(#[from] CatalogError),
    #[error(transparent)]
    Db(#[from] DbErr),
}

#[derive(Clone)]
pub struct Watchlist {
    db: Db,
    catalog: Catalog,
    streaming: Streaming,
}

impl Watchlist {
    pub fn new(db: Db, catalog: Catalog, streaming: Streaming) -> Self {
        Self {
            db,
            catalog,
            streaming,
        }
    }

    /// The list of a profile, the last kept first.
    pub async fn list(&self, profile_id: &str) -> Result<WatchlistView, WatchlistError> {
        let entries = watchlist_entry::Entity::find()
            .filter(watchlist_entry::Column::ProfileId.eq(profile_id))
            .order_by_desc(watchlist_entry::Column::CreatedAt)
            .all(&self.db)
            .await?;
        let ids: Vec<String> = entries.iter().map(|entry| entry.title_id.clone()).collect();
        let titles: HashMap<String, title::Model> = title::Entity::find()
            .filter(title::Column::Id.is_in(ids))
            .all(&self.db)
            .await?
            .into_iter()
            .map(|row| (row.id.clone(), row))
            .collect();
        let kept: Vec<(TitleInfo, DateTime<Utc>)> = entries
            .iter()
            .filter_map(|entry| {
                let info = catalog::stored_title(titles.get(&entry.title_id)?)?;
                Some((info, entry.created_at.and_utc()))
            })
            .collect();
        let keys: Vec<(MediaType, i32)> = kept
            .iter()
            .map(|(info, _)| (info.media_type, info.tmdb_id))
            .collect();
        let mut included = self.streaming.included(&[profile_id], &keys).await?;
        let items = kept
            .into_iter()
            .map(|(info, added_at)| WatchlistItem {
                on_subscriptions: included
                    .remove(&(info.media_type, info.tmdb_id))
                    .unwrap_or_default(),
                info,
                added_at,
            })
            .collect();
        Ok(WatchlistView { items })
    }

    /// Keeps a title to watch. Keeping it again changes nothing.
    pub async fn add(
        &self,
        profile_id: &str,
        media_type: MediaType,
        tmdb_id: i32,
    ) -> Result<(), WatchlistError> {
        let held = watchlist_entry::Entity::find()
            .filter(watchlist_entry::Column::ProfileId.eq(profile_id))
            .count(&self.db)
            .await?;
        let details = self.catalog.details(media_type, tmdb_id).await?;
        let stored = self.catalog.remember(&details).await?;
        let known = watchlist_entry::Entity::find_by_id((profile_id.to_owned(), stored.id.clone()))
            .one(&self.db)
            .await?
            .is_some();
        if known {
            return Ok(());
        }
        if held >= MAX_ITEMS {
            return Err(WatchlistError::Full);
        }
        watchlist_entry::Entity::insert(watchlist_entry::ActiveModel {
            profile_id: Set(profile_id.to_owned()),
            title_id: Set(stored.id.clone()),
            created_at: Set(store::now()),
        })
        .on_conflict(
            OnConflict::columns([
                watchlist_entry::Column::ProfileId,
                watchlist_entry::Column::TitleId,
            ])
            .do_nothing()
            .to_owned(),
        )
        .exec_without_returning(&self.db)
        .await?;
        // Two titles kept at once could both have found room: the last one leaves.
        let held = watchlist_entry::Entity::find()
            .filter(watchlist_entry::Column::ProfileId.eq(profile_id))
            .count(&self.db)
            .await?;
        if held > MAX_ITEMS {
            watchlist_entry::Entity::delete_by_id((profile_id.to_owned(), stored.id))
                .exec(&self.db)
                .await?;
            return Err(WatchlistError::Full);
        }
        Ok(())
    }

    /// Takes a title off the list. Taking off one that is not there changes nothing.
    pub async fn remove(&self, profile_id: &str, media_type: MediaType, tmdb_id: i32) -> Result<(), DbErr> {
        let Some(stored) = title::Entity::find()
            .filter(title::Column::MediaType.eq(media_type.as_str()))
            .filter(title::Column::TmdbId.eq(tmdb_id))
            .one(&self.db)
            .await?
        else {
            return Ok(());
        };
        watchlist_entry::Entity::delete_by_id((profile_id.to_owned(), stored.id))
            .exec(&self.db)
            .await?;
        Ok(())
    }
}
