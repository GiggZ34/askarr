//! Fake Radarr and Sonarr: status, profiles, root folders, and a small library kept in
//! memory with its download queue, lookup and addition.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get, put},
};
use chrono::{DateTime, NaiveDate, Utc};
use serde_json::{Value, json};

use super::{
    titles::{self, CATALOGUE, FakeTitle},
    unauthorized,
};
use crate::{connectors::tmdb::MediaType, settings};

/// Radarr and Sonarr count free space in bytes.
const BYTES_PER_GB: i64 = settings::BYTES_PER_GB as i64;
/// What a fake torrent that downloads reports: bytes per second, seconds left, and
/// how many people it receives from.
const TORRENT_SPEED: i64 = 12 * 1024 * 1024;
const TORRENT_SECONDS_LEFT: i64 = 480;
const TORRENT_SOURCES: i64 = 24;
/// Added to the TMDB id of a film to make the id of its namesake.
const NAMESAKE_OFFSET: i32 = 1_000_000;
/// The id of an episode: that of its series times this, then its season and its number.
const EPISODE_IDS: i32 = 10_000;
/// Size given to every download of the queue.
const DOWNLOAD_BYTES: f64 = 4_000_000_000.0;
/// Simulated downloads: a title added waits this long, then downloads this long. Askarr
/// reads a library once a minute at most, so a shorter download would never be seen.
const SIMULATED_WAIT_SECS: u64 = 8;
const SIMULATED_DOWNLOAD_SECS: u64 = 150;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Wanted,
    /// Percent received.
    Downloading(u8),
    Available,
}

#[derive(Debug)]
struct Item {
    /// Identifier in the service.
    id: i32,
    title: &'static FakeTitle,
    stage: Stage,
    /// The stage follows the time since the addition instead of `stage`.
    simulated: bool,
    added_at: Instant,
    /// The same moment, as the service reports it.
    added: DateTime<Utc>,
    /// Series: `standard` or `anime`, as sent with the addition.
    series_type: String,
    /// Series: episodes Sonarr monitors, i.e. those of the first season after an addition.
    episodes_monitored: i32,
    /// Series: the seasons Sonarr takes the episodes of.
    monitored_seasons: Vec<i32>,
    /// Series: the episodes asked for one by one, as (season, episode).
    taken: Vec<(i32, i32)>,
    /// Series: how many days after TMDB's each episode aired, as when Sonarr numbers
    /// the episodes otherwise.
    air_days_late: i64,
    /// The service is asking the indexers for it.
    searching: bool,
    /// Series: the episode of the first season the search is at.
    searching_at: i32,
    /// Its download as the queue lists it: `status`, `trackedDownloadState` and
    /// `trackedDownloadStatus`.
    queued_as: (String, String, String),
    /// Its torrent in qBittorrent: its state, and how many people it receives from.
    torrent: (String, i64),
    /// The indexers its downloads came from, the latest first.
    indexers: Vec<String>,
    /// Held from the start: its download is not one qBittorrent still lists.
    seeded: bool,
}

impl Item {
    /// A title just added is searched for until its simulated download starts.
    fn is_searched(&self) -> bool {
        self.searching || (self.simulated && self.stage() == Stage::Wanted)
    }

    /// The hash of its torrent, in lower case.
    fn hash(&self) -> String {
        let kind = match self.title.media_type {
            MediaType::Movie => 'a',
            MediaType::Tv => 'b',
        };
        format!("{kind}{:039x}", self.id)
    }

    /// Its download as qBittorrent lists it, when it has one: under way, or complete and
    /// shared for a title added since the start.
    fn torrent(&self) -> Option<Value> {
        let percent = match self.stage() {
            Stage::Downloading(percent) => percent,
            Stage::Available if !self.seeded => 100,
            _ => return None,
        };
        let complete = percent == 100;
        let (state, sources) = match complete {
            true => (&"stalledUP".to_owned(), &0),
            false => (&self.torrent.0, &self.torrent.1),
        };
        let running = state == "downloading";
        Some(json!({
            "hash": self.hash(),
            "name": format!("{}.{}.MULTi.1080p-FAKE", self.title.original_title.replace(' ', "."), self.title.year),
            "category": if self.title.media_type == MediaType::Movie { "radarr" } else { "tv-sonarr" },
            "size": DOWNLOAD_BYTES,
            "progress": f64::from(percent) / 100.0,
            "num_complete": 120,
            "num_incomplete": 4,
            "num_seeds": sources,
            "num_leechs": 0,
            "ratio": 0.0,
            "uploaded": 0.0,
            "downloaded": DOWNLOAD_BYTES * f64::from(percent) / 100.0,
            "state": state,
            "dlspeed": if running { TORRENT_SPEED } else { 0 },
            "eta": if running { TORRENT_SECONDS_LEFT } else { 8_640_000 },
        }))
    }

    /// Series: how many of its episodes have a file, counted from the first.
    fn files(&self) -> i32 {
        match self.stage() {
            Stage::Wanted => 0,
            Stage::Downloading(percent) => self.episodes_monitored * i32::from(percent) / 100,
            Stage::Available => self.episodes_monitored,
        }
    }

    /// Series: the episodes of one season as `GET /episode` lists them. Every season
    /// has as many as the first.
    fn episodes(&self, season: i32) -> Vec<Value> {
        if !(1..=self.title.seasons).contains(&season) {
            return Vec::new();
        }
        let each = self.title.first_season_episodes();
        (1..=each)
            .map(|episode| {
                json!({
                    "id": self.id * EPISODE_IDS + season * 100 + episode,
                    "seriesId": self.id,
                    "seasonNumber": season,
                    "episodeNumber": episode,
                    // As the fake TMDB dates them, or some days later when told so.
                    "airDate": (NaiveDate::from_ymd_opt(self.title.year + season - 1, 1, u32::try_from(episode.clamp(1, 28)).unwrap_or(1))
                        .unwrap_or_default()
                        + chrono::Duration::days(self.air_days_late))
                    .format("%Y-%m-%d")
                    .to_string(),
                    "hasFile": (season - 1) * each + episode <= self.files(),
                    "monitored": self.monitored_seasons.contains(&season)
                        || self.taken.contains(&(season, episode)),
                })
            })
            .collect()
    }

    fn stage(&self) -> Stage {
        if !self.simulated {
            return self.stage;
        }
        let elapsed = self.added_at.elapsed().as_secs();
        if elapsed < SIMULATED_WAIT_SECS {
            Stage::Wanted
        } else if elapsed < SIMULATED_WAIT_SECS + SIMULATED_DOWNLOAD_SECS {
            let percent = (elapsed - SIMULATED_WAIT_SECS) * 100 / SIMULATED_DOWNLOAD_SECS;
            Stage::Downloading(u8::try_from(percent).unwrap_or(100))
        } else {
            Stage::Available
        }
    }

    /// As an entry of `GET /movie` or `GET /series`.
    fn json(&self) -> Value {
        let stage = self.stage();
        match self.title.media_type {
            MediaType::Movie => json!({
                "id": self.id,
                "title": self.title.original_title,
                "tmdbId": self.title.tmdb_id,
                "year": self.title.year,
                "added": self.added.to_rfc3339(),
                "monitored": true,
                "hasFile": stage == Stage::Available,
                "status": "released",
            }),
            MediaType::Tv => {
                let files = self.files();
                json!({
                    "id": self.id,
                    "title": self.title.original_title,
                    "tvdbId": self.title.tvdb_id,
                    "tmdbId": self.title.tmdb_id,
                    "imdbId": self.title.imdb_id(),
                    "year": self.title.year,
                    "added": self.added.to_rfc3339(),
                    "monitored": true,
                    "seriesType": self.series_type,
                    "statistics": {
                        "episodeFileCount": files,
                        "episodeCount": self.episodes_monitored,
                        "totalEpisodeCount": self.title.episodes,
                    },
                    // The first season alone is monitored after an addition; one still
                    // to come is known, not monitored. Files fill the seasons in order.
                    "seasons": (1..=self.title.seasons.max(1))
                        .map(|season| {
                            let each = self.title.first_season_episodes();
                            json!({
                                "seasonNumber": season,
                                "monitored": self.monitored_seasons.contains(&season),
                                "statistics": {
                                    "episodeFileCount": (files - (season - 1) * each).clamp(0, each),
                                    "episodeCount": each,
                                    "totalEpisodeCount": each,
                                },
                            })
                        })
                    .chain(self.title.next_season().map(|season| json!({
                        "seasonNumber": season,
                        "monitored": self.monitored_seasons.contains(&season),
                        "statistics": { "episodeFileCount": 0, "episodeCount": 0, "totalEpisodeCount": 0 },
                    })))
                    .collect::<Vec<_>>(),
                })
            }
        }
    }
}

#[derive(Debug)]
struct ArrState {
    media_type: MediaType,
    app_name: &'static str,
    version: &'static str,
    key: &'static str,
    folders: Vec<String>,
    free_space: i64,
    simulate_downloads: bool,
    /// The library is listed without TMDB ids, as Sonarr does for the series it only
    /// knows by TVDB.
    hide_tmdb_ids: bool,
    next_id: i32,
    items: Vec<Item>,
    /// Bodies of the additions accepted, as received.
    posted: Vec<Value>,
    /// Bodies of the commands asked for, as received.
    commands: Vec<Value>,
    /// Sonarr: every series given from now on numbers its episodes otherwise, each
    /// one aired this many days after TMDB's.
    new_series_air_days_late: i64,
    /// Quality profiles, each with the score it gives to the custom formats.
    profiles: Vec<Value>,
    /// Radarr: custom formats, as received.
    custom_formats: Vec<Value>,
    next_format_id: i64,
    /// Sonarr: sizes per quality, in MB per minute.
    definitions: Vec<Value>,
    /// Every change of the settings fails, as when the service breaks down.
    refuse_changes: bool,
    /// How long an addition waits before it is answered.
    addition_wait: Option<Duration>,
    /// Radarr: films another film shares its name and its year with.
    namesakes: Vec<i32>,
    /// Radarr: no release says which film it is.
    releases_without_ids: bool,
    /// Radarr: the releases it was asked to download, by their guid.
    downloads: Vec<String>,
}

impl ArrState {
    /// As [`Self::refusal`], for a request that changes the settings of the service.
    fn refusal_of_change(&self, headers: &HeaderMap) -> Option<Response> {
        if self.refuse_changes {
            return Some(StatusCode::INTERNAL_SERVER_ERROR.into_response());
        }
        self.refusal(headers)
    }

    fn refusal(&self, headers: &HeaderMap) -> Option<Response> {
        if headers.get("x-api-key").and_then(|v| v.to_str().ok()) == Some(self.key) {
            None
        } else {
            Some(unauthorized())
        }
    }

    fn insert(&mut self, title: &'static FakeTitle, stage: Stage, simulated: bool, series_type: &str) -> i32 {
        let id = self.next_id;
        self.next_id += 1;
        self.items.push(Item {
            id,
            title,
            stage,
            simulated,
            added_at: Instant::now(),
            added: Utc::now(),
            series_type: series_type.to_owned(),
            episodes_monitored: if stage == Stage::Available {
                title.episodes
            } else {
                title.first_season_episodes()
            },
            monitored_seasons: vec![1],
            taken: Vec::new(),
            air_days_late: 0,
            searching: false,
            searching_at: 3,
            queued_as: ("downloading".into(), "downloading".into(), "ok".into()),
            torrent: ("downloading".into(), TORRENT_SOURCES),
            indexers: vec!["IdIndexer (Prowlarr)".into()],
            seeded: false,
        });
        id
    }
}

/// Handle on a fake Radarr or Sonarr. The tests use it to change what the service
/// reports and to read what it received.
#[derive(Debug, Clone)]
pub struct ArrFake(Arc<Mutex<ArrState>>);

impl ArrFake {
    pub(super) fn new(
        app_name: &'static str,
        version: &'static str,
        key: &'static str,
        folders: &[&str],
        simulate_downloads: bool,
    ) -> Self {
        Self(Arc::new(Mutex::new(ArrState {
            media_type: if app_name == "Radarr" {
                MediaType::Movie
            } else {
                MediaType::Tv
            },
            app_name,
            version,
            key,
            folders: folders.iter().map(|f| (*f).to_owned()).collect(),
            free_space: 530 * BYTES_PER_GB,
            simulate_downloads,
            hide_tmdb_ids: false,
            next_id: 1,
            items: Vec::new(),
            posted: Vec::new(),
            commands: Vec::new(),
            new_series_air_days_late: 0,
            profiles: [
                (1, "Any"),
                (2, "SD"),
                (3, "HD-720p"),
                (4, "HD-1080p"),
                (5, "Ultra-HD"),
                (6, "HD - 720p/1080p"),
            ]
            .into_iter()
            .map(|(id, name)| json!({ "id": id, "name": name, "minFormatScore": 0, "formatItems": [] }))
            .collect(),
            custom_formats: Vec::new(),
            next_format_id: 1,
            refuse_changes: false,
            addition_wait: None,
            namesakes: Vec::new(),
            releases_without_ids: false,
            downloads: Vec::new(),
            // As a new Sonarr has them: a remux starts above what an hour limit allows.
            definitions: vec![
                json!({ "id": 1, "quality": { "id": 1, "name": "SDTV" }, "title": "SDTV", "minSize": 2.0, "preferredSize": 95.0, "maxSize": 100.0 }),
                json!({ "id": 2, "quality": { "id": 3, "name": "WEBDL-1080p" }, "title": "WEBDL-1080p", "minSize": 4.0, "preferredSize": 95.0, "maxSize": 130.0 }),
                json!({ "id": 3, "quality": { "id": 20, "name": "Bluray-1080p Remux" }, "title": "Bluray-1080p Remux", "minSize": 35.0, "preferredSize": 95.0, "maxSize": null }),
            ],
        })))
    }

    fn state(&self) -> MutexGuard<'_, ArrState> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Puts a title of the catalogue in the library, complete, as if added some days
    /// ago: each one a day before the one seeded before it.
    pub(super) fn seed(&self, tmdb_id: i32) {
        let mut state = self.state();
        if let Some(title) = titles::find(state.media_type, tmdb_id) {
            let days = i64::try_from(state.items.len()).unwrap_or(0) + 1;
            state.insert(title, Stage::Available, false, "standard");
            if let Some(item) = state.items.last_mut() {
                item.added = Utc::now() - chrono::Duration::days(days);
                item.seeded = true;
            }
        }
    }

    /// Free space reported for every root folder.
    /// From now on the library is listed without TMDB ids.
    pub fn hide_tmdb_ids(&self) {
        self.state().hide_tmdb_ids = true;
    }

    pub fn set_free_space_gb(&self, gb: i64) {
        self.state().free_space = gb * BYTES_PER_GB;
    }

    /// Makes a title of the library download, with this share already received.
    pub fn set_downloading(&self, tmdb_id: i32, percent: u8) {
        self.set_stage(tmdb_id, Stage::Downloading(percent.min(100)));
    }

    /// Gives a title of the library its file, or its monitored episodes.
    pub fn set_available(&self, tmdb_id: i32) {
        self.set_stage(tmdb_id, Stage::Available);
    }

    /// From now on the service is asking the indexers for this title, or no longer.
    pub fn set_searching(&self, tmdb_id: i32, searching: bool) {
        for item in &mut self.state().items {
            if item.title.tmdb_id == tmdb_id {
                item.searching = searching;
            }
        }
    }

    /// From now on Sonarr is asking the indexers for this episode of the first season
    /// of the series.
    pub fn set_searching_at(&self, tmdb_id: i32, episode: i32) {
        for item in &mut self.state().items {
            if item.title.tmdb_id == tmdb_id {
                item.searching = true;
                item.searching_at = episode;
            }
        }
    }

    /// How the queue lists the download of a title: its `status`, its
    /// `trackedDownloadState` and its `trackedDownloadStatus`.
    pub fn set_queued_as(&self, tmdb_id: i32, status: &str, tracked_state: &str, tracked_status: &str) {
        for item in &mut self.state().items {
            if item.title.tmdb_id == tmdb_id {
                item.queued_as = (status.into(), tracked_state.into(), tracked_status.into());
            }
        }
    }

    /// The indexers the downloads of a title came from, the latest first, as the
    /// service names them.
    pub fn set_indexers(&self, tmdb_id: i32, names: &[&str]) {
        for item in &mut self.state().items {
            if item.title.tmdb_id == tmdb_id {
                item.indexers = names.iter().map(|name| (*name).to_owned()).collect();
            }
        }
    }

    /// How qBittorrent lists the torrent of a title: its state, and how many people it
    /// receives from.
    pub fn set_torrent(&self, tmdb_id: i32, state: &str, sources: i64) {
        for item in &mut self.state().items {
            if item.title.tmdb_id == tmdb_id {
                item.torrent = (state.into(), sources);
            }
        }
    }

    /// The downloads of the service as qBittorrent lists them.
    pub(super) fn torrents(&self) -> Vec<Value> {
        self.state().items.iter().filter_map(Item::torrent).collect()
    }

    fn set_stage(&self, tmdb_id: i32, stage: Stage) {
        for item in &mut self.state().items {
            if item.title.tmdb_id == tmdb_id {
                item.stage = stage;
                item.simulated = false;
            }
        }
    }

    /// Whether the library holds the title with this TMDB id.
    pub fn holds(&self, tmdb_id: i32) -> bool {
        self.state().items.iter().any(|i| i.title.tmdb_id == tmdb_id)
    }

    /// Bodies of the additions accepted so far, oldest first.
    /// Radarr: the size above which a release is refused in every profile, in GB.
    /// `None` when no custom format refuses anything.
    pub fn movie_size_limit_gb(&self) -> Option<f64> {
        let state = self.state();
        let format = state.custom_formats.first()?;
        let id = format["id"].as_i64()?;
        let refused_everywhere = state.profiles.iter().all(|profile| {
            profile["formatItems"]
                .as_array()
                .is_some_and(|items| items.iter().any(|i| i["format"] == id && i["score"] == -10_000))
        });
        let min = format["specifications"][0]["fields"]
            .as_array()?
            .iter()
            .find(|field| field["name"] == "min")?["value"]
            .as_f64()?;
        refused_everywhere.then_some(min)
    }

    /// From now on the service fails every change of its settings.
    pub fn refuse_changes(&self) {
        self.state().refuse_changes = true;
    }

    /// Radarr: how many custom formats it holds.
    pub fn custom_format_count(&self) -> usize {
        self.state().custom_formats.len()
    }

    /// Sonarr: the largest size of each quality, in MB per minute, in the order of the
    /// definitions.
    pub fn max_sizes(&self) -> Vec<Option<f64>> {
        self.state()
            .definitions
            .iter()
            .map(|d| d["maxSize"].as_f64())
            .collect()
    }

    pub fn posted(&self) -> Vec<Value> {
        self.state().posted.clone()
    }

    /// Sonarr: from now on a series given numbers its episodes otherwise.
    pub fn number_new_series_otherwise(&self) {
        self.state().new_series_air_days_late = 30;
    }

    /// Bodies of the commands asked for so far, oldest first.
    pub fn commands_asked(&self) -> Vec<Value> {
        self.state().commands.clone()
    }

    /// Sonarr: the episodes of a series asked for one by one, as (season, episode).
    pub fn episodes_taken(&self, tmdb_id: i32) -> Vec<(i32, i32)> {
        self.state()
            .items
            .iter()
            .find(|item| item.title.tmdb_id == tmdb_id)
            .map(|item| item.taken.clone())
            .unwrap_or_default()
    }

    /// Sonarr: the seasons of a series it takes the episodes of.
    pub fn seasons_monitored(&self, tmdb_id: i32) -> Vec<i32> {
        self.state()
            .items
            .iter()
            .find(|item| item.title.tmdb_id == tmdb_id)
            .map(|item| item.monitored_seasons.clone())
            .unwrap_or_default()
    }

    /// Radarr: from now on another film has the name and the year of this one.
    pub fn with_namesake(&self, tmdb_id: i32) {
        self.state().namesakes.push(tmdb_id);
    }

    /// Radarr: from now on no release says which film it is.
    pub fn releases_without_ids(&self) {
        self.state().releases_without_ids = true;
    }

    /// Radarr: the releases it was asked to download, by their guid.
    pub fn downloads(&self) -> Vec<String> {
        self.state().downloads.clone()
    }

    /// From now on the service takes this long to answer an addition.
    pub fn answer_additions_after(&self, wait: Duration) {
        self.state().addition_wait = Some(wait);
    }
}

pub(super) fn router(fake: ArrFake) -> Router {
    let media_type = fake.state().media_type;
    let router = Router::new()
        .route("/api/v3/system/status", get(status))
        .route("/api/v3/qualityprofile", get(quality_profiles))
        .route("/api/v3/rootfolder", get(root_folders))
        .route("/api/v3/queue", get(queue))
        .route("/api/v3/command", get(commands).post(ask_command))
        .route("/api/v3/history", get(history))
        .route("/api/v3/history/movie", get(history_of))
        .route("/api/v3/history/series", get(history_of));
    let router = match media_type {
        MediaType::Movie => router
            .route("/api/v3/movie", get(list).post(add))
            .route("/api/v3/movie/lookup/tmdb", get(lookup_movie))
            .route("/api/v3/movie/lookup", get(find_movies))
            .route("/api/v3/movie/{id}", delete(remove_movie))
            .route("/api/v3/release", get(releases).post(download))
            .route(
                "/api/v3/customformat",
                get(custom_formats).post(add_custom_format),
            )
            .route("/api/v3/customformat/schema", get(custom_format_rules))
            .route(
                "/api/v3/customformat/{id}",
                put(replace_custom_format).delete(delete_custom_format),
            )
            .route("/api/v3/qualityprofile/{id}", put(replace_quality_profile)),
        MediaType::Tv => router
            .route("/api/v3/series", get(list).post(add))
            .route("/api/v3/series/lookup", get(lookup_series))
            .route(
                "/api/v3/series/{id}",
                get(one_series).put(replace_series).delete(remove_movie),
            )
            .route("/api/v3/episode", get(episodes))
            .route("/api/v3/episode/monitor", put(monitor_episodes))
            .route("/api/v3/qualitydefinition", get(definitions))
            .route("/api/v3/qualitydefinition/{id}", put(replace_definition)),
    };
    router.with_state(fake)
}

/// The `400` Radarr and Sonarr answer when they refuse a body.
fn validation(code: &str, message: &str) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!([{
            "propertyName": "",
            "errorMessage": message,
            "errorCode": code,
            "severity": "error"
        }])),
    )
        .into_response()
}

async fn status(State(fake): State<ArrFake>, headers: HeaderMap) -> Response {
    let state = fake.state();
    if let Some(refusal) = state.refusal(&headers) {
        return refusal;
    }
    Json(json!({
        "appName": state.app_name,
        "instanceName": state.app_name,
        "version": state.version,
        "isDocker": true,
        "branch": "main"
    }))
    .into_response()
}

async fn quality_profiles(State(fake): State<ArrFake>, headers: HeaderMap) -> Response {
    let state = fake.state();
    if let Some(refusal) = state.refusal(&headers) {
        return refusal;
    }
    Json(state.profiles.clone()).into_response()
}

async fn replace_quality_profile(
    State(fake): State<ArrFake>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Response {
    let mut state = fake.state();
    if let Some(refusal) = state.refusal_of_change(&headers) {
        return refusal;
    }
    match state.profiles.iter_mut().find(|profile| profile["id"] == id) {
        Some(profile) => {
            *profile = body.clone();
            (StatusCode::ACCEPTED, Json(body)).into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn custom_formats(State(fake): State<ArrFake>, headers: HeaderMap) -> Response {
    let state = fake.state();
    if let Some(refusal) = state.refusal(&headers) {
        return refusal;
    }
    Json(state.custom_formats.clone()).into_response()
}

/// The rules a custom format can be made of. Only the size rule is listed.
async fn custom_format_rules(State(fake): State<ArrFake>, headers: HeaderMap) -> Response {
    if let Some(refusal) = fake.state().refusal(&headers) {
        return refusal;
    }
    Json(json!([{
        "implementation": "SizeSpecification",
        "implementationName": "Size",
        "negate": false,
        "required": false,
        "fields": [
            { "order": 0, "name": "min", "label": "Minimum Size", "unit": "GB", "value": 0, "type": "number" },
            { "order": 1, "name": "max", "label": "Maximum Size", "unit": "GB", "value": 0, "type": "number" }
        ]
    }]))
    .into_response()
}

/// As Radarr does, a new custom format enters every quality profile with a score of 0.
async fn add_custom_format(
    State(fake): State<ArrFake>,
    headers: HeaderMap,
    Json(mut body): Json<Value>,
) -> Response {
    let mut state = fake.state();
    if let Some(refusal) = state.refusal_of_change(&headers) {
        return refusal;
    }
    if body["specifications"][0]["implementation"] != "SizeSpecification" {
        return validation("CustomFormatValidator", "Unknown rule");
    }
    let id = state.next_format_id;
    state.next_format_id += 1;
    body["id"] = json!(id);
    let name = body["name"].clone();
    for profile in &mut state.profiles {
        if let Some(items) = profile["formatItems"].as_array_mut() {
            items.push(json!({ "format": id, "name": name, "score": 0 }));
        }
    }
    state.custom_formats.push(body.clone());
    (StatusCode::CREATED, Json(body)).into_response()
}

async fn replace_custom_format(
    State(fake): State<ArrFake>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Response {
    let mut state = fake.state();
    if let Some(refusal) = state.refusal_of_change(&headers) {
        return refusal;
    }
    match state.custom_formats.iter_mut().find(|format| format["id"] == id) {
        Some(format) => {
            *format = body.clone();
            (StatusCode::ACCEPTED, Json(body)).into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn delete_custom_format(
    State(fake): State<ArrFake>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Response {
    let mut state = fake.state();
    if let Some(refusal) = state.refusal_of_change(&headers) {
        return refusal;
    }
    state.custom_formats.retain(|format| format["id"] != id);
    for profile in &mut state.profiles {
        if let Some(items) = profile["formatItems"].as_array_mut() {
            items.retain(|item| item["format"] != id);
        }
    }
    Json(json!({})).into_response()
}

async fn definitions(State(fake): State<ArrFake>, headers: HeaderMap) -> Response {
    let state = fake.state();
    if let Some(refusal) = state.refusal(&headers) {
        return refusal;
    }
    Json(state.definitions.clone()).into_response()
}

/// As Sonarr does, a preferred or a maximum size below the minimum is refused.
async fn replace_definition(
    State(fake): State<ArrFake>,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(body): Json<Value>,
) -> Response {
    let mut state = fake.state();
    if let Some(refusal) = state.refusal_of_change(&headers) {
        return refusal;
    }
    let min = body["minSize"].as_f64().unwrap_or(0.0);
    let below = |field: &str| body[field].as_f64().is_some_and(|size| size < min);
    if below("preferredSize") || below("maxSize") {
        return validation(
            "LessThanOrEqualTo",
            "'Min Size' must be less than or equal to the others",
        );
    }
    match state.definitions.iter_mut().find(|d| d["id"] == id) {
        Some(definition) => {
            *definition = body.clone();
            (StatusCode::ACCEPTED, Json(body)).into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn root_folders(State(fake): State<ArrFake>, headers: HeaderMap) -> Response {
    let state = fake.state();
    if let Some(refusal) = state.refusal(&headers) {
        return refusal;
    }
    let folders: Vec<Value> = state
        .folders
        .iter()
        .enumerate()
        .map(|(i, path)| json!({ "id": i + 1, "path": path, "accessible": true, "freeSpace": state.free_space }))
        .collect();
    Json(folders).into_response()
}

async fn queue(State(fake): State<ArrFake>, headers: HeaderMap) -> Response {
    let state = fake.state();
    if let Some(refusal) = state.refusal(&headers) {
        return refusal;
    }
    let owner = match state.media_type {
        MediaType::Movie => "movieId",
        MediaType::Tv => "seriesId",
    };
    let records: Vec<Value> = state
        .items
        .iter()
        .filter_map(|item| match item.stage() {
            Stage::Downloading(percent) => Some(json!({
                "id": 1000 + item.id,
                owner: item.id,
                "size": DOWNLOAD_BYTES,
                "sizeleft": DOWNLOAD_BYTES * f64::from(100 - percent) / 100.0,
                "status": item.queued_as.0,
                "trackedDownloadState": item.queued_as.1,
                "trackedDownloadStatus": item.queued_as.2,
                "downloadId": item.hash().to_uppercase(),
                "timeleft": "00:20:00",
                "protocol": "torrent",
            })),
            _ => None,
        })
        .collect();
    let total = records.len();
    Json(json!({ "page": 1, "pageSize": 1000, "totalRecords": total, "records": records })).into_response()
}

/// The downloads taken for an item, the latest first, each with the import that
/// followed: the history holds more than downloads. A title that is only wanted has none.
fn grabs(media_type: MediaType, item: &Item) -> Vec<Value> {
    if item.stage() == Stage::Wanted {
        return Vec::new();
    }
    let owner = match media_type {
        MediaType::Movie => "movieId",
        MediaType::Tv => "seriesId",
    };
    let mut events = Vec::new();
    for (age, indexer) in item.indexers.iter().enumerate() {
        let date = (item.added - chrono::Duration::hours(i64::try_from(age).unwrap_or(0))).to_rfc3339();
        // Only the latest download is the one qBittorrent holds.
        let download = if age == 0 {
            item.hash().to_uppercase()
        } else {
            format!("{:040X}", item.id * 1000 + i32::try_from(age).unwrap_or(0))
        };
        events.push(json!({
            owner: item.id,
            "eventType": "downloadFolderImported",
            "downloadId": download,
            "date": date,
            "data": {},
        }));
        events.push(json!({
            owner: item.id,
            "eventType": "grabbed",
            "downloadId": download,
            "date": date,
            "data": { "indexer": indexer, "downloadClient": "qBittorrent" },
        }));
    }
    events
}

/// Keeps the events of the kind asked for: `eventType=1` is a download taken.
fn of_kind(events: Vec<Value>, params: &HashMap<String, String>) -> Vec<Value> {
    match params.get("eventType").map(String::as_str) {
        Some("1") => events
            .into_iter()
            .filter(|event| event["eventType"] == "grabbed")
            .collect(),
        _ => events,
    }
}

/// `GET /history`: one page of the history of every title.
async fn history(
    State(fake): State<ArrFake>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let state = fake.state();
    if let Some(refusal) = state.refusal(&headers) {
        return refusal;
    }
    let events: Vec<Value> = state
        .items
        .iter()
        .flat_map(|item| grabs(state.media_type, item))
        .collect();
    let records = of_kind(events, &params);
    Json(json!({ "page": 1, "pageSize": 1000, "totalRecords": records.len(), "records": records }))
        .into_response()
}

/// `GET /history/movie?movieId=` and `GET /history/series?seriesId=`: the whole history
/// of one title, as a plain list.
async fn history_of(
    State(fake): State<ArrFake>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let state = fake.state();
    if let Some(refusal) = state.refusal(&headers) {
        return refusal;
    }
    let id: Option<i32> = params
        .get("movieId")
        .or_else(|| params.get("seriesId"))
        .and_then(|raw| raw.parse().ok());
    let events: Vec<Value> = state
        .items
        .iter()
        .filter(|item| Some(item.id) == id)
        .flat_map(|item| grabs(state.media_type, item))
        .collect();
    Json(of_kind(events, &params)).into_response()
}

/// `GET /command`: a housekeeping command that ended, and the search of each title the
/// service is asking the indexers for.
async fn commands(State(fake): State<ArrFake>, headers: HeaderMap) -> Response {
    let state = fake.state();
    if let Some(refusal) = state.refusal(&headers) {
        return refusal;
    }
    let mut commands = vec![json!({
        "id": 1,
        "name": "RssSync",
        "status": "completed",
        "body": { "name": "RssSync", "trigger": "scheduled" },
    })];
    for item in state.items.iter().filter(|item| item.is_searched()) {
        commands.push(match state.media_type {
            MediaType::Movie => json!({
                "id": 100 + item.id,
                "name": "MoviesSearch",
                "status": "started",
                "body": { "name": "MoviesSearch", "movieIds": [item.id] },
                "message": format!("Searching indexers for [{} ({})]. 4 active indexers", item.title.original_title, item.title.year),
            }),
            MediaType::Tv => json!({
                "id": 100 + item.id,
                "name": "MissingEpisodeSearch",
                "status": "started",
                "body": { "name": "MissingEpisodeSearch", "seriesId": item.id, "monitored": true },
                "message": format!(
                    "Searching indexers for [{} : S01E{:02} ({})]. 4 active indexers",
                    item.title.original_title, item.searching_at, item.searching_at
                ),
            }),
        });
    }
    Json(commands).into_response()
}

/// `POST /command`: kept as received.
async fn ask_command(State(fake): State<ArrFake>, headers: HeaderMap, Json(body): Json<Value>) -> Response {
    let mut state = fake.state();
    if let Some(refusal) = state.refusal(&headers) {
        return refusal;
    }
    let name = body["name"].clone();
    state.commands.push(body);
    let id = 500 + state.commands.len();
    (
        StatusCode::CREATED,
        Json(json!({ "id": id, "name": name, "status": "queued" })),
    )
        .into_response()
}

/// `GET /episode?seriesId=&seasonNumber=`.
async fn episodes(
    State(fake): State<ArrFake>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let state = fake.state();
    if let Some(refusal) = state.refusal(&headers) {
        return refusal;
    }
    let number = |name: &str| params.get(name).and_then(|raw| raw.parse::<i32>().ok());
    let (Some(series_id), Some(season)) = (number("seriesId"), number("seasonNumber")) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    match state.items.iter().find(|item| item.id == series_id) {
        Some(item) => Json(item.episodes(season)).into_response(),
        None => Json(json!([])).into_response(),
    }
}

/// `PUT /episode/monitor`: the episodes named are asked for one by one.
async fn monitor_episodes(
    State(fake): State<ArrFake>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let mut state = fake.state();
    if let Some(refusal) = state.refusal(&headers) {
        return refusal;
    }
    let ids = body["episodeIds"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|id| id.as_i64().and_then(|id| i32::try_from(id).ok()));
    for id in ids {
        let place = (id % EPISODE_IDS / 100, id % 100);
        if let Some(item) = state.items.iter_mut().find(|item| item.id == id / EPISODE_IDS)
            && !item.taken.contains(&place)
        {
            item.taken.push(place);
        }
    }
    (StatusCode::ACCEPTED, Json(json!([]))).into_response()
}

/// `GET /movie` and `GET /series`, whole or narrowed by `tmdbId` or `tvdbId`.
async fn list(
    State(fake): State<ArrFake>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let state = fake.state();
    if let Some(refusal) = state.refusal(&headers) {
        return refusal;
    }
    let id = |name: &str| params.get(name).and_then(|raw| raw.parse::<i32>().ok());
    let items: Vec<Value> = state
        .items
        .iter()
        .filter(|item| id("tmdbId").is_none_or(|wanted| item.title.tmdb_id == wanted))
        .filter(|item| id("tvdbId").is_none_or(|wanted| item.title.tvdb_id == wanted))
        .map(|item| {
            let mut entry = item.json();
            if state.hide_tmdb_ids {
                entry["tmdbId"] = json!(0);
            }
            entry
        })
        .collect();
    Json(items).into_response()
}

async fn lookup_movie(
    State(fake): State<ArrFake>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    if let Some(refusal) = fake.state().refusal(&headers) {
        return refusal;
    }
    let title = params
        .get("tmdbId")
        .and_then(|raw| raw.parse().ok())
        .and_then(|id| titles::find(MediaType::Movie, id));
    match title {
        Some(title) => Json(title.lookup()).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// `GET /movie/lookup?term=`: the films whose name holds the words, a year at the end
/// left aside. A film with a namesake comes back with it.
async fn find_movies(
    State(fake): State<ArrFake>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let state = fake.state();
    if let Some(refusal) = state.refusal(&headers) {
        return refusal;
    }
    let words = params.get("term").cloned().unwrap_or_default().to_lowercase();
    let name = words
        .rsplit_once(' ')
        .filter(|(_, last)| last.len() == 4 && last.chars().all(|c| c.is_ascii_digit()))
        .map_or(words.as_str(), |(name, _)| name);
    let mut found = Vec::new();
    for title in CATALOGUE
        .iter()
        .filter(|t| t.media_type == MediaType::Movie && !name.is_empty() && t.matches(name))
    {
        found.push(title.lookup());
        if state.namesakes.contains(&title.tmdb_id) {
            let mut other = title.lookup();
            other["tmdbId"] = json!(title.tmdb_id + NAMESAKE_OFFSET);
            other["imdbId"] = json!(format!("tt{:07}", title.tmdb_id + NAMESAKE_OFFSET));
            found.push(other);
        }
    }
    Json(found).into_response()
}

/// `GET /release?movieId=`: what the indexers have for a film of the library, in the
/// order Radarr prefers. The first carries no id, the second is refused, the third is
/// the one to take, and the last is known by its IMDb id alone.
async fn releases(
    State(fake): State<ArrFake>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let state = fake.state();
    if let Some(refusal) = state.refusal(&headers) {
        return refusal;
    }
    let id: Option<i32> = params.get("movieId").and_then(|raw| raw.parse().ok());
    let Some(item) = state.items.iter().find(|item| Some(item.id) == id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let title = item.title;
    let with_ids = !state.releases_without_ids;
    let name = title.original_title.replace(' ', ".");
    let release = |guid: &str, indexer: i32, quality: &str, tmdb: bool, imdb: bool, rejected: bool| {
        json!({
            "guid": format!("{}:{guid}", item.id),
            "indexerId": indexer,
            "title": format!("{name}.{}.{quality}-FAKE", title.year),
            "tmdbId": if tmdb && with_ids { title.tmdb_id } else { 0 },
            "imdbId": if imdb && with_ids { title.tmdb_id } else { 0 },
            "rejected": rejected,
            "rejections": if rejected { json!(["Too large"]) } else { json!([]) },
        })
    };
    Json(json!([
        release("unknown-2160p", 2, "2160p", false, false, false),
        release("known-remux", 1, "REMUX", true, true, true),
        release("known-1080p", 1, "1080p", true, true, false),
        release("known-720p", 3, "720p", false, true, false),
    ]))
    .into_response()
}

/// `POST /release`: downloads one of the releases listed, named by its guid.
async fn download(State(fake): State<ArrFake>, headers: HeaderMap, Json(body): Json<Value>) -> Response {
    let mut state = fake.state();
    if let Some(refusal) = state.refusal(&headers) {
        return refusal;
    }
    let Some(guid) = body["guid"].as_str() else {
        return validation("NotEmptyValidator", "No release");
    };
    let movie: Option<i32> = guid.split_once(':').and_then(|(id, _)| id.parse().ok());
    let simulate = state.simulate_downloads;
    let Some(item) = state.items.iter_mut().find(|item| Some(item.id) == movie) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    // The download starts now.
    item.simulated = simulate;
    item.added_at = Instant::now();
    state.downloads.push(guid.to_owned());
    Json(body).into_response()
}

/// `DELETE /movie/{id}`.
async fn one_series(State(fake): State<ArrFake>, headers: HeaderMap, Path(id): Path<i32>) -> Response {
    let state = fake.state();
    if let Some(refusal) = state.refusal(&headers) {
        return refusal;
    }
    match state.items.iter().find(|item| item.id == id) {
        Some(item) => Json(item.json()).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Keeps which seasons the series monitors, as sent.
async fn replace_series(
    State(fake): State<ArrFake>,
    headers: HeaderMap,
    Path(id): Path<i32>,
    Json(body): Json<Value>,
) -> Response {
    let mut state = fake.state();
    if let Some(refusal) = state.refusal(&headers) {
        return refusal;
    }
    let Some(item) = state.items.iter_mut().find(|item| item.id == id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    item.monitored_seasons = body["seasons"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|season| season["monitored"].as_bool() == Some(true))
        .filter_map(|season| {
            season["seasonNumber"]
                .as_i64()
                .and_then(|n| i32::try_from(n).ok())
        })
        .collect();
    Json(item.json()).into_response()
}

async fn remove_movie(State(fake): State<ArrFake>, headers: HeaderMap, Path(id): Path<i32>) -> Response {
    let mut state = fake.state();
    if let Some(refusal) = state.refusal(&headers) {
        return refusal;
    }
    let before = state.items.len();
    state.items.retain(|item| item.id != id);
    if state.items.len() == before {
        return StatusCode::NOT_FOUND.into_response();
    }
    Json(json!({})).into_response()
}

/// `term` is `tmdb:<id>`, `tvdb:<id>` or a text.
async fn lookup_series(
    State(fake): State<ArrFake>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    if let Some(refusal) = fake.state().refusal(&headers) {
        return refusal;
    }
    let term = params.get("term").map(String::as_str).unwrap_or_default();
    let series = CATALOGUE.iter().filter(|t| t.media_type == MediaType::Tv);
    let found: Vec<Value> = match term.split_once(':') {
        Some(("tmdb", id)) => series
            .filter(|t| id.parse() == Ok(t.tmdb_id))
            .map(FakeTitle::lookup)
            .collect(),
        Some(("tvdb", id)) => series
            .filter(|t| id.parse() == Ok(t.tvdb_id))
            .map(FakeTitle::lookup)
            .collect(),
        _ => series
            .filter(|t| !term.is_empty() && t.matches(&term.to_lowercase()))
            .map(FakeTitle::lookup)
            .collect(),
    };
    Json(found).into_response()
}

/// `POST /movie` and `POST /series`, with the validations seen on the real services.
async fn add(State(fake): State<ArrFake>, headers: HeaderMap, Json(mut body): Json<Value>) -> Response {
    let wait = fake.state().addition_wait;
    if let Some(wait) = wait {
        tokio::time::sleep(wait).await;
    }
    let mut state = fake.state();
    if let Some(refusal) = state.refusal(&headers) {
        return refusal;
    }
    let (id_field, exists) = match state.media_type {
        MediaType::Movie => ("tmdbId", "MovieExistsValidator"),
        MediaType::Tv => ("tvdbId", "SeriesExistsValidator"),
    };
    let media_type = state.media_type;
    let title = body.get(id_field).and_then(Value::as_i64).and_then(|id| {
        CATALOGUE.iter().chain(titles::UPCOMING).find(|t| {
            t.media_type == media_type
                && i64::from(match media_type {
                    MediaType::Movie => t.tmdb_id,
                    MediaType::Tv => t.tvdb_id,
                }) == id
        })
    });
    let Some(title) = title else {
        return validation("NotEmptyValidator", "Unknown title");
    };
    if state.items.iter().any(|i| i.title.tmdb_id == title.tmdb_id) {
        return validation(exists, "This title has already been added");
    }
    let profile = body.get("qualityProfileId").and_then(Value::as_i64);
    if !profile.is_some_and(|id| (1..=6).contains(&id)) {
        return validation("QualityProfileExistsValidator", "Quality Profile does not exist");
    }
    let folder = body.get("rootFolderPath").and_then(Value::as_str);
    if !folder.is_some_and(|path| state.folders.iter().any(|f| f == path)) {
        return validation("RootFolderExistsValidator", "Root folder does not exist");
    }
    let series_type = body
        .get("seriesType")
        .and_then(Value::as_str)
        .unwrap_or("standard")
        .to_owned();
    // Told not to search, the service downloads nothing by itself.
    let simulated = state.simulate_downloads && body["addOptions"]["searchForMovie"] != false;
    let id = state.insert(title, Stage::Wanted, simulated, &series_type);
    let late = state.new_series_air_days_late;
    if let Some(item) = state.items.iter_mut().find(|item| item.id == id) {
        item.air_days_late = late;
    }
    // Given with nothing to monitor: no season, no episode, no download.
    if body["addOptions"]["monitor"] == "none"
        && let Some(item) = state.items.iter_mut().find(|item| item.id == id)
    {
        item.monitored_seasons.clear();
        item.episodes_monitored = 0;
        item.simulated = false;
    }
    state.posted.push(body.clone());
    body["id"] = json!(id);
    (StatusCode::CREATED, Json(body)).into_response()
}
