//! Import of the watch history from Jellyfin: what was watched there becomes records
//! without a rating (docs/conception/06-connecteurs.md, "Règles d'import").
//!
//! The import only reads Jellyfin. It never touches a rating or a review. Each profile
//! gets the history of its own Jellyfin account: the owner's is the one linked in the
//! settings, a member's the one they signed in with.

use std::collections::HashMap;

use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use thiserror::Error;
use tokio::{
    sync::{Mutex, Notify},
    task::JoinSet,
};
use utoipa::ToSchema;

use crate::{
    catalog::Catalog,
    connectors::{
        ConnectorError,
        jellyfin::{self, AccountState, JellyfinClient, LibraryItem},
        tmdb::MediaType,
    },
    fiches::{FicheError, Fiches, Recorded, Viewing, WatchStatus},
    profiles::{self, OWNER_PROFILE_ID, Profiles},
    settings::{JellyfinSettings, SettingsError, SettingsStore, secret_names},
};

/// Titles looked up and written at the same time.
const CONCURRENCY: usize = 8;

/// What an import did.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    /// Records created: titles seen as watched for the first time.
    pub created: u32,
    /// Records whose state, date or episode count changed.
    pub updated: u32,
    /// Watched items left out: Jellyfin gives them no id TMDB knows, or TMDB could not
    /// describe them right now.
    pub ignored: u32,
    pub last_sync_at: DateTime<Utc>,
}

#[derive(Debug, Error)]
pub enum ImportError {
    #[error("Jellyfin is not connected")]
    NotConnected,
    #[error(transparent)]
    Connector(#[from] ConnectorError),
    #[error(transparent)]
    Settings(#[from] SettingsError),
    #[error(transparent)]
    Db(#[from] sea_orm::DbErr),
}

/// What Jellyfin says the person watched of one item.
#[derive(Debug, Clone)]
struct Seen {
    media_type: MediaType,
    tmdb_id: Option<i32>,
    tvdb_id: Option<i32>,
    imdb_id: Option<String>,
    viewing: Viewing,
}

pub struct JellyfinImport {
    settings: SettingsStore,
    http: reqwest::Client,
    /// Sent to Jellyfin as the device id of this installation.
    server_id: String,
    catalog: Catalog,
    fiches: Fiches,
    profiles: Profiles,
    /// Held during an import: one at a time.
    running: Mutex<()>,
    requested: Notify,
}

impl JellyfinImport {
    pub fn new(
        settings: SettingsStore,
        http: reqwest::Client,
        server_id: String,
        catalog: Catalog,
        fiches: Fiches,
        profiles: Profiles,
    ) -> Self {
        Self {
            settings,
            http,
            server_id,
            catalog,
            fiches,
            profiles,
            running: Mutex::new(()),
            requested: Notify::new(),
        }
    }

    /// Asks the background job to run the imports that are due, without waiting for
    /// them: after a Jellyfin account was linked or signed in with.
    pub fn request(&self) {
        self.requested.notify_one();
    }

    /// Waits until imports are asked for with [`Self::request`].
    pub async fn requested(&self) {
        self.requested.notified().await;
    }

    /// Runs the import of every profile whose last one is older than the interval of
    /// the settings. A profile that fails is said in the journal and does not stop the
    /// others.
    pub async fn run_due(&self) {
        let settings = match self.settings.load::<JellyfinSettings>().await {
            Ok(settings) => settings,
            Err(error) => {
                tracing::warn!(%error, "could not read the Jellyfin settings");
                return;
            }
        };
        let interval = Duration::hours(i64::from(settings.sync_interval_hours));
        let due = |last: Option<DateTime<Utc>>| last.is_none_or(|last| Utc::now() - last >= interval);
        if settings.user_id.is_some() && due(settings.last_sync_at) {
            self.attempt(OWNER_PROFILE_ID).await;
        }
        let members = match self.profiles.linked_members().await {
            Ok(members) => members,
            Err(error) => {
                tracing::warn!(%error, "could not read the profiles");
                return;
            }
        };
        for member in members {
            if due(member.synced_at) {
                self.attempt(&member.profile_id).await;
            }
        }
    }

    async fn attempt(&self, profile_id: &str) {
        match self.run(profile_id).await {
            Ok(_) | Err(ImportError::NotConnected) => {}
            Err(error) => {
                tracing::warn!(profile_id, %error, "could not import the Jellyfin watch history");
            }
        }
    }

    /// The Jellyfin account of a profile: its id there, and a client signed in as it.
    async fn account(&self, profile_id: &str) -> Result<(String, JellyfinClient), ImportError> {
        let settings = self.settings.load::<JellyfinSettings>().await?;
        let url = settings.url.ok_or(ImportError::NotConnected)?;
        if profile_id == OWNER_PROFILE_ID {
            let token = self.settings.secret(secret_names::JELLYFIN_ACCESS_TOKEN).await?;
            let (Some(user_id), Some(token)) = (settings.user_id, token) else {
                return Err(ImportError::NotConnected);
            };
            let client = JellyfinClient::new(self.http.clone(), &url, &self.server_id, Some(token));
            return Ok((user_id, client));
        }
        let member = self
            .profiles
            .linked_member(profile_id)
            .await?
            .ok_or(ImportError::NotConnected)?;
        let token = self
            .settings
            .secret(&profiles::jellyfin_token_secret(profile_id))
            .await?
            .ok_or(ImportError::NotConnected)?;
        let device_id = jellyfin::member_device_id(&self.server_id, &member.name);
        let client = JellyfinClient::new(self.http.clone(), &url, &device_id, Some(token));
        Ok((member.jellyfin_user_id, client))
    }

    /// A member whose Jellyfin account was removed or disabled loses Askarr too: their
    /// profile is removed as the owner would, which revokes their phones, and the owner
    /// can restore it. Only the owner's account can tell, when it is an administrator's;
    /// a session that merely ended changes nothing.
    async fn end_if_account_gone(&self, profile_id: &str, user_id: &str) {
        let Ok((_, owners)) = self.account(OWNER_PROFILE_ID).await else {
            return;
        };
        match owners.account_state(user_id).await {
            Ok(Some(AccountState::Removed | AccountState::Disabled)) => {
                match self.profiles.remove(profile_id).await {
                    Ok(()) => tracing::info!(profile_id, "Jellyfin account gone: profile removed"),
                    Err(error) => {
                        tracing::warn!(profile_id, %error, "could not remove the profile of a Jellyfin account gone")
                    }
                }
            }
            Ok(_) => {}
            Err(error) => tracing::warn!(profile_id, %error, "could not check a Jellyfin account"),
        }
    }

    /// Reads what a profile watched in Jellyfin and writes it in its records.
    pub async fn run(&self, profile_id: &str) -> Result<ImportReport, ImportError> {
        let _one_at_a_time = self.running.lock().await;
        let (user_id, client) = self.account(profile_id).await?;
        let history = tokio::try_join!(client.played_movies(&user_id), client.series(&user_id));
        let (movies, series) = match history {
            Ok(history) => history,
            Err(error) => {
                if matches!(error, ConnectorError::Unauthorized { .. }) && profile_id != OWNER_PROFILE_ID {
                    // The member's session ended at Jellyfin: they sign in again to
                    // bring their history back, and nothing is retried until then.
                    self.settings
                        .delete_secret(&profiles::jellyfin_token_secret(profile_id))
                        .await?;
                    self.end_if_account_gone(profile_id, &user_id).await;
                }
                return Err(error.into());
            }
        };
        let seen: Vec<Seen> = movies
            .iter()
            .filter_map(seen_movie)
            .chain(series.iter().filter_map(seen_series))
            .collect();

        let mut ignored = 0;
        // Two files of one film are one title: the fullest viewing is kept.
        let mut by_title: HashMap<(MediaType, i32), Viewing> = HashMap::new();
        for (seen, tmdb_id) in self.with_tmdb_ids(seen).await {
            let Some(tmdb_id) = tmdb_id else {
                ignored += 1;
                continue;
            };
            by_title
                .entry((seen.media_type, tmdb_id))
                .and_modify(|known| {
                    if fuller(&seen.viewing, known) {
                        *known = seen.viewing.clone();
                    }
                })
                .or_insert(seen.viewing);
        }

        let (mut created, mut updated) = (0, 0);
        for outcome in self.record(profile_id, by_title).await {
            match outcome {
                Ok(Recorded::Created) => created += 1,
                Ok(Recorded::Updated) => updated += 1,
                Ok(Recorded::Unchanged) => {}
                Err(FicheError::Db(error)) => return Err(error.into()),
                Err(error) => {
                    tracing::warn!(%error, "watched title not recorded");
                    ignored += 1;
                }
            }
        }

        let last_sync_at = Utc::now();
        if profile_id == OWNER_PROFILE_ID {
            // Read again: the interval may have been changed while the import ran.
            let mut settings = self.settings.load::<JellyfinSettings>().await?;
            settings.last_sync_at = Some(last_sync_at);
            self.settings.save(&settings).await?;
        } else {
            self.profiles.mark_synced(profile_id, last_sync_at).await?;
        }
        tracing::info!(
            profile_id,
            created,
            updated,
            ignored,
            "Jellyfin watch history imported"
        );
        Ok(ImportReport {
            created,
            updated,
            ignored,
            last_sync_at,
        })
    }

    /// The TMDB id of each item: the one Jellyfin gives, or the one TMDB finds from the
    /// TVDB or the IMDb id.
    async fn with_tmdb_ids(&self, seen: Vec<Seen>) -> Vec<(Seen, Option<i32>)> {
        let mut found = Vec::with_capacity(seen.len());
        let mut lookups = JoinSet::new();
        for item in seen {
            if item.tmdb_id.is_some() {
                let tmdb_id = item.tmdb_id;
                found.push((item, tmdb_id));
                continue;
            }
            if lookups.len() >= CONCURRENCY {
                found.extend(lookups.join_next().await.and_then(Result::ok));
            }
            let catalog = self.catalog.clone();
            lookups.spawn(async move {
                let lookup = match item.media_type {
                    MediaType::Tv => {
                        catalog
                            .series_tmdb_id(item.tvdb_id, item.imdb_id.as_deref())
                            .await
                    }
                    MediaType::Movie => match item.imdb_id.as_deref() {
                        Some(imdb_id) => catalog.movie_tmdb_id(imdb_id).await,
                        None => Ok(None),
                    },
                };
                let tmdb_id = lookup.unwrap_or_else(|error| {
                    tracing::debug!(%error, "TMDB id of a watched item not found");
                    None
                });
                (item, tmdb_id)
            });
        }
        while let Some(lookup) = lookups.join_next().await {
            found.extend(lookup.ok());
        }
        found
    }

    async fn record(
        &self,
        profile_id: &str,
        viewings: HashMap<(MediaType, i32), Viewing>,
    ) -> Vec<Result<Recorded, FicheError>> {
        let mut outcomes = Vec::with_capacity(viewings.len());
        let mut writes = JoinSet::new();
        for ((media_type, tmdb_id), viewing) in viewings {
            if writes.len() >= CONCURRENCY {
                outcomes.extend(writes.join_next().await.and_then(Result::ok));
            }
            let fiches = self.fiches.clone();
            let profile_id = profile_id.to_owned();
            writes.spawn(async move {
                fiches
                    .record_viewing(&profile_id, media_type, tmdb_id, viewing)
                    .await
            });
        }
        while let Some(write) = writes.join_next().await {
            outcomes.extend(write.ok());
        }
        outcomes
    }
}

/// Whether `candidate` says more than `known`: watched to the end beats in progress,
/// then the more episodes, then the later date.
fn fuller(candidate: &Viewing, known: &Viewing) -> bool {
    let rank = |viewing: &Viewing| {
        (
            viewing.status == WatchStatus::Watched,
            viewing.episodes_watched,
            viewing.watched_at,
        )
    };
    rank(candidate) > rank(known)
}

fn id_number(item: &LibraryItem, site: &str) -> Option<i32> {
    item.provider_id(site)?.parse().ok().filter(|id| *id > 0)
}

fn played_at(item: &LibraryItem) -> Option<DateTime<Utc>> {
    let raw = item.user_data.last_played_date.as_deref()?;
    Some(DateTime::parse_from_rfc3339(raw).ok()?.with_timezone(&Utc))
}

fn seen(item: &LibraryItem, media_type: MediaType, viewing: Viewing) -> Seen {
    Seen {
        media_type,
        tmdb_id: id_number(item, "Tmdb"),
        tvdb_id: id_number(item, "Tvdb"),
        imdb_id: item.provider_id("Imdb").map(str::to_owned),
        viewing,
    }
}

/// A film counts once it was watched to the end. One only started gives no record.
fn seen_movie(item: &LibraryItem) -> Option<Seen> {
    item.user_data.played.then(|| {
        seen(
            item,
            MediaType::Movie,
            Viewing {
                status: WatchStatus::Watched,
                watched_at: played_at(item),
                episodes_watched: None,
                jellyfin_item_id: item.id.clone(),
            },
        )
    })
}

/// A series is watched when every episode is, in progress from the first one.
fn seen_series(item: &LibraryItem) -> Option<Seen> {
    let total = item.recursive_item_count.filter(|total| *total > 0);
    let watched = match (total, item.user_data.unplayed_item_count) {
        (Some(total), Some(unplayed)) => Some((total - unplayed).clamp(0, total)),
        _ => None,
    };
    let viewing = if item.user_data.played {
        Viewing {
            status: WatchStatus::Watched,
            watched_at: played_at(item),
            episodes_watched: total,
            jellyfin_item_id: item.id.clone(),
        }
    } else if watched.is_some_and(|episodes| episodes > 0) {
        Viewing {
            status: WatchStatus::InProgress,
            watched_at: None,
            episodes_watched: watched,
            jellyfin_item_id: item.id.clone(),
        }
    } else {
        return None;
    };
    Some(seen(item, MediaType::Tv, viewing))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(raw: serde_json::Value) -> LibraryItem {
        serde_json::from_value(raw).expect("item")
    }

    #[test]
    fn a_film_counts_once_watched_to_the_end() {
        let played = item(serde_json::json!({
            "Id": "a", "Type": "Movie",
            "ProviderIds": { "Tmdb": "603", "Imdb": "tt0133093" },
            "UserData": { "Played": true, "LastPlayedDate": "2026-12-02T18:45:14.6604768Z" }
        }));
        let seen = seen_movie(&played).expect("seen");
        assert_eq!(seen.tmdb_id, Some(603));
        assert_eq!(seen.imdb_id.as_deref(), Some("tt0133093"));
        assert_eq!(seen.viewing.status, WatchStatus::Watched);
        assert_eq!(
            seen.viewing.watched_at.map(|at| at.to_rfc3339()).as_deref(),
            Some("2026-12-02T18:45:14.660476800+00:00")
        );

        let started = item(serde_json::json!({
            "Id": "b", "Type": "Movie", "UserData": { "Played": false, "PlayCount": 2 }
        }));
        assert!(seen_movie(&started).is_none());
    }

    #[test]
    fn a_series_is_in_progress_from_its_first_episode() {
        let series = |played: bool, total: i32, unplayed: i32| {
            item(serde_json::json!({
                "Id": "s", "Type": "Series", "ProviderIds": { "tvdb": "76885" },
                "RecursiveItemCount": total,
                "UserData": { "Played": played, "UnplayedItemCount": unplayed }
            }))
        };
        let started = seen_series(&series(false, 26, 14)).expect("seen");
        assert_eq!(started.viewing.status, WatchStatus::InProgress);
        assert_eq!(started.viewing.episodes_watched, Some(12));
        // The name of the site is read whatever its capitals.
        assert_eq!(started.tvdb_id, Some(76_885));
        assert_eq!(started.tmdb_id, None);

        let finished = seen_series(&series(true, 26, 0)).expect("seen");
        assert_eq!(finished.viewing.status, WatchStatus::Watched);
        assert_eq!(finished.viewing.episodes_watched, Some(26));

        assert!(seen_series(&series(false, 26, 26)).is_none());
    }

    #[test]
    fn the_fullest_viewing_of_a_title_is_kept() {
        let viewing = |status, episodes| Viewing {
            status,
            watched_at: None,
            episodes_watched: episodes,
            jellyfin_item_id: "x".into(),
        };
        let watched = viewing(WatchStatus::Watched, Some(26));
        let halfway = viewing(WatchStatus::InProgress, Some(12));
        let begun = viewing(WatchStatus::InProgress, Some(2));
        assert!(fuller(&watched, &halfway));
        assert!(fuller(&halfway, &begun));
        assert!(!fuller(&begun, &halfway));
        assert!(!fuller(&halfway, &halfway));
    }
}
