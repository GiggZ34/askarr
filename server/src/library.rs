//! State of a title in Radarr and Sonarr, and the addition
//! (docs/conception/06-connecteurs.md, section 5).
//!
//! [`Library::add`] is the only code that writes to Radarr or Sonarr. It asks for a
//! [`UserAction`], which only the HTTP routes can create: nothing else can add
//! (docs/conception/02-architecture.md, "La frontière qui porte le garde-fou").

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use thiserror::Error;
use tokio::{sync::Mutex, task::JoinSet};
use utoipa::ToSchema;

use crate::{
    catalog::{Catalog, TitleInfo},
    connectors::{
        ConnectorError, Service,
        arr::{ArrAddError, ArrClient, ArrKind, Command, Grab, LibraryMovie, LibrarySeries, QueueRecord},
        qbittorrent::{QbittorrentClient, Torrent},
        tmdb::MediaType,
    },
    fiches::FicheSummary,
    http::UserAction,
    settings::{
        BYTES_PER_GB, Endpoint, QbittorrentSettings, RadarrSettings, SettingsError, SettingsStore,
        SonarrSettings,
    },
};

/// The whole library of a service is read at most this often.
const SNAPSHOT_TTL: Duration = Duration::from_secs(60);
/// More often while a title is searched for or downloading: its state moves.
const ACTIVE_TTL: Duration = Duration::from_secs(15);
/// What qBittorrent gives as the time left when it cannot tell.
const UNKNOWN_ETA: i64 = 8_640_000;
/// A service that did not answer is asked again after this long.
const FAILURE_TTL: Duration = Duration::from_secs(10);
/// Sonarr reads the episodes of a series it was just given in the background: they are
/// asked for this many times, this far apart.
const NEW_SERIES_TRIES: u32 = 30;
const NEW_SERIES_WAIT: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum LibraryStatus {
    /// Not in the library: it can be added.
    Absent,
    /// A file is there. For a series, at least one episode.
    Available,
    Downloading,
    /// In the library, with no file and no download yet.
    Wanted,
    /// Radarr or Sonarr is not configured or did not answer.
    Unknown,
}

impl LibraryStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            LibraryStatus::Absent => "absent",
            LibraryStatus::Available => "available",
            LibraryStatus::Downloading => "downloading",
            LibraryStatus::Wanted => "wanted",
            LibraryStatus::Unknown => "unknown",
        }
    }
}

/// Where a title that is `wanted` or `downloading` is on its way to the library.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum LibraryStep {
    /// `wanted`: the service is asking the indexers.
    Searching,
    /// `wanted`: the service kept nothing so far, and takes the first release that fits.
    Waiting,
    /// The download waits for its turn.
    Queued,
    Downloading,
    /// The download receives from nobody.
    Stalled,
    /// Paused in the download client.
    Paused,
    /// Downloaded: the service is putting the file in the library.
    Importing,
    /// The download failed, or the service cannot put the file in the library.
    Blocked,
}

impl LibraryStep {
    /// Of the downloads of one title, the one that says most about it comes first.
    fn rank(self) -> u8 {
        match self {
            LibraryStep::Downloading => 0,
            LibraryStep::Importing => 1,
            LibraryStep::Queued => 2,
            LibraryStep::Stalled => 3,
            LibraryStep::Paused => 4,
            LibraryStep::Blocked => 5,
            LibraryStep::Searching | LibraryStep::Waiting => 6,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibraryProgress {
    /// Share of the download already received, from 0 to 100.
    pub percent: Option<u8>,
    /// Series: episodes with a file.
    pub episodes_available: Option<i32>,
    /// Series: episodes aired and monitored.
    pub episodes_total: Option<i32>,
    /// What is being received now. Known with qBittorrent only.
    pub bytes_per_second: Option<u64>,
    /// Time left, as qBittorrent estimates it, or else Radarr or Sonarr.
    pub seconds_left: Option<u64>,
    /// People the download receives from now. Known with qBittorrent only.
    pub sources: Option<u32>,
    /// Series being searched for: the episode Sonarr is asking the indexers for now.
    pub search_episode: Option<i32>,
    /// And how many episodes of that season it looks for.
    pub search_episodes: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct LibraryState {
    pub status: LibraryStatus,
    /// More precise than `status`, when it is known.
    pub step: Option<LibraryStep>,
    pub progress: Option<LibraryProgress>,
}

impl LibraryState {
    fn plain(status: LibraryStatus) -> Self {
        Self {
            status,
            step: None,
            progress: None,
        }
    }
}

/// A title as TMDB describes it, with its state in the library.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct Title {
    #[serde(flatten)]
    pub info: TitleInfo,
    pub library: LibraryState,
    /// The person's record of this title: rating, review, watched or not. Absent when
    /// there is none, and in the lists that do not read the records.
    pub fiche: Option<FicheSummary>,
}

/// Finds the TMDB id of a series Sonarr knows by its TVDB id only. The app and the
/// agent name every title by TMDB: without it, an owned series would look absent.
#[async_trait]
pub trait SeriesIds: Send + Sync {
    /// `None` when TMDB does not know the series, or cannot be asked right now.
    async fn tmdb_id(&self, tvdb_id: i32, imdb_id: Option<&str>) -> Option<i32>;
}

#[async_trait]
impl SeriesIds for Catalog {
    async fn tmdb_id(&self, tvdb_id: i32, imdb_id: Option<&str>) -> Option<i32> {
        match self.series_tmdb_id(Some(tvdb_id), imdb_id).await {
            Ok(found) => found,
            Err(error) => {
                tracing::debug!(tvdb_id, %error, "TMDB id of a series not found");
                None
            }
        }
    }
}

/// A title of the library, as Radarr or Sonarr lists it.
#[derive(Debug, Clone)]
pub struct OwnedTitle {
    pub reference: TitleRef,
    /// Name in the service, in its own language: used to sort, and shown when TMDB
    /// cannot describe the title.
    pub name: String,
    pub year: Option<i32>,
    /// When the title entered the service.
    pub added_at: Option<DateTime<Utc>>,
    pub state: LibraryState,
}

/// What became of the reading of one service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    Read,
    /// No address or no key: the service holds nothing for Askarr.
    NotConfigured,
    /// Configured, but it did not answer.
    Failed,
}

/// The titles of the library, and whether each service could be read.
#[derive(Debug, Clone)]
pub struct Owned {
    pub titles: Vec<OwnedTitle>,
    /// Radarr.
    pub movies: Reading,
    /// Sonarr.
    pub series: Reading,
}

impl Owned {
    pub fn reading(&self, media_type: MediaType) -> Reading {
        match media_type {
            MediaType::Movie => self.movies,
            MediaType::Tv => self.series,
        }
    }
}

/// The reading side of the library. This is all the agent's tools receive: the trait has
/// no way to add, so the compiler keeps a tool from adding a title
/// (docs/conception/02-architecture.md, "La frontière qui porte le garde-fou").
#[async_trait]
pub trait LibraryReader: Send + Sync {
    /// State of each title, in the same order.
    async fn states(&self, titles: &[TitleRef]) -> Vec<LibraryState>;
    /// The episodes of one season as Sonarr holds them. None when it does not hold the
    /// series, or cannot be read.
    async fn season_held(&self, title: TitleRef, season: i32) -> Option<Vec<EpisodeHeld>>;
}

#[async_trait]
impl LibraryReader for Library {
    async fn states(&self, titles: &[TitleRef]) -> Vec<LibraryState> {
        Library::states(self, titles).await
    }

    async fn season_held(&self, title: TitleRef, season: i32) -> Option<Vec<EpisodeHeld>> {
        Library::season_held(self, title, season).await
    }
}

/// Where one episode of a series is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum EpisodeStatus {
    /// Its file is there.
    Available,
    Downloading,
    /// Asked for: Sonarr takes it when a release comes.
    Requested,
    /// Aired, and nothing asked.
    Absent,
    /// Not aired yet.
    Upcoming,
}

impl EpisodeStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            EpisodeStatus::Available => "available",
            EpisodeStatus::Downloading => "downloading",
            EpisodeStatus::Requested => "requested",
            EpisodeStatus::Absent => "absent",
            EpisodeStatus::Upcoming => "upcoming",
        }
    }

    /// From what Sonarr holds of the episode, if anything, and whether it aired.
    pub fn of(held: Option<&EpisodeHeld>, aired: bool) -> Self {
        match held {
            Some(held) if held.has_file => EpisodeStatus::Available,
            Some(held) if held.percent.is_some() => EpisodeStatus::Downloading,
            _ if !aired => EpisodeStatus::Upcoming,
            Some(held) if held.monitored => EpisodeStatus::Requested,
            _ => EpisodeStatus::Absent,
        }
    }
}

/// What identifies a title in the library.
#[derive(Debug, Clone, Copy)]
pub struct TitleRef {
    pub media_type: MediaType,
    pub tmdb_id: i32,
    /// Series: known from the detail of a title only.
    pub tvdb_id: Option<i32>,
}

#[derive(Debug, Clone, Copy)]
pub struct AddRequest {
    pub title: TitleRef,
    pub is_anime: bool,
    /// The person asked for the title all the same: the service looks for the download
    /// by itself, even for a film that has a namesake.
    pub forced: bool,
}

/// What a tap asks Sonarr to take of a series: one episode, or a whole season.
#[derive(Debug, Clone, Copy)]
pub struct EpisodeRequest {
    pub title: TitleRef,
    pub is_anime: bool,
    pub season: i32,
    /// None: every episode of the season.
    pub episode: Option<i32>,
    /// The day TMDB says that episode aired, when it knows. Sonarr numbers episodes as
    /// TVDB does: the day tells whether the number names the same episode there.
    pub air_date: Option<NaiveDate>,
}

/// One episode of a season, as Sonarr holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EpisodeHeld {
    pub number: i32,
    pub has_file: bool,
    /// Sonarr takes it when a release comes.
    pub monitored: bool,
    /// Percent received of its download, when one is under way.
    pub percent: Option<u8>,
}

#[derive(Debug, Clone, Copy)]
pub struct Added {
    pub service: Service,
    /// Identifier of the film or series in Radarr or Sonarr.
    pub service_id: i32,
}

#[derive(Debug, Error)]
pub enum AddError {
    #[error("{0} is not configured")]
    SettingMissing(String),
    #[error("already in the library")]
    AlreadyInLibrary,
    #[error("not enough free space: {free_gb} GB free, {min_gb} GB required")]
    NotEnoughDiskSpace { free_gb: u64, min_gb: u32 },
    /// Another film has this name and this year, and no release Radarr accepts says
    /// which of them it is.
    #[error("no release is known to be this film rather than its namesake")]
    NoIdentifiedRelease,
    /// Sonarr does not know this season of the series yet, or not the series.
    #[error("Sonarr does not know this season yet")]
    SeasonUnknown,
    /// The series is paused in Sonarr: its seasons are left alone.
    #[error("the series is not monitored in Sonarr")]
    SeriesPaused,
    /// Sonarr knows the season, not this episode of it.
    #[error("Sonarr does not know this episode")]
    EpisodeUnknown,
    /// Sonarr numbers the episodes of this series otherwise: the one with this number
    /// aired on another day there.
    #[error("Sonarr numbers the episodes of this series otherwise")]
    EpisodeNumberedOtherwise,
    #[error(transparent)]
    Connector(#[from] ConnectorError),
    #[error(transparent)]
    Settings(#[from] SettingsError),
}

/// Why a library could not be read. The titles of that service are then `unknown`.
#[derive(Debug, Error)]
enum ReadError {
    #[error(transparent)]
    Connector(#[from] ConnectorError),
    #[error(transparent)]
    Settings(#[from] SettingsError),
}

/// Monitors what a request names in a series Sonarr holds, and starts the search. The
/// episodes are read up to `tries` times: Sonarr reads those of a series it was just
/// given in the background, and only then settles what it monitors of it.
async fn ask_episodes(
    client: &ArrClient,
    series_id: i32,
    request: &EpisodeRequest,
    tries: u32,
) -> Result<(), AddError> {
    let mut episodes = Vec::new();
    for attempt in 0..tries {
        if attempt > 0 {
            tokio::time::sleep(NEW_SERIES_WAIT).await;
        }
        // Written before the reading ends, what is monitored would be undone by it.
        let reading = tries > 1
            && client
                .commands()
                .await
                .is_ok_and(|commands| commands.iter().any(Command::is_running_refresh));
        episodes = client.episodes(series_id, request.season).await?;
        if !episodes.is_empty() && !reading {
            break;
        }
    }
    if episodes.is_empty() {
        return Err(AddError::SeasonUnknown);
    }
    match request.episode {
        Some(number) => {
            let episode = episodes
                .iter()
                .find(|episode| episode.episode_number == number)
                .ok_or(AddError::EpisodeUnknown)?;
            let aired = episode
                .air_date
                .as_deref()
                .and_then(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok());
            // A day apart is the same episode aired in another time zone.
            if let (Some(wanted), Some(aired)) = (request.air_date, aired)
                && (wanted - aired).num_days().abs() > 1
            {
                return Err(AddError::EpisodeNumberedOtherwise);
            }
            if episode.has_file {
                return Err(AddError::AlreadyInLibrary);
            }
            client.monitor_episodes(&[episode.id]).await?;
            client.search_episodes(&[episode.id]).await?;
        }
        None => {
            if episodes.iter().all(|episode| episode.has_file) {
                return Err(AddError::AlreadyInLibrary);
            }
            if !client.monitor_season(series_id, request.season).await? {
                return Err(AddError::SeasonUnknown);
            }
            // Also the episodes one by one: a season already monitored may hold
            // episodes that are not. Those to come are taken as they air.
            let ids: Vec<i32> = episodes.iter().map(|episode| episode.id).collect();
            client.monitor_episodes(&ids).await?;
            client.search_season(series_id, request.season).await?;
        }
    }
    Ok(())
}

/// What Sonarr monitors of a series it is given.
#[derive(Debug, Clone, Copy)]
enum Monitor {
    /// The first season, searched for at once: an addition.
    FirstSeason,
    /// Nothing yet: the episodes asked for are monitored one by one after it.
    Nothing,
}

/// The service a kind of title is added to. An anime film goes to Radarr like any film.
pub fn service_for(media_type: MediaType) -> Service {
    match media_type {
        MediaType::Movie => Service::Radarr,
        MediaType::Tv => Service::Sonarr,
    }
}

/// The downloads of one film or series, taken together.
#[derive(Debug, Clone, Copy)]
struct Download {
    size: f64,
    left: f64,
    step: LibraryStep,
    bytes_per_second: Option<u64>,
    seconds_left: Option<u64>,
    sources: Option<u32>,
}

impl Download {
    fn percent(self) -> u8 {
        if self.size <= 0.0 {
            return 0;
        }
        ((self.size - self.left) / self.size * 100.0).clamp(0.0, 100.0) as u8
    }

    /// Speed, time left and sources are those of a download that is running.
    fn progress(self, episodes: Option<(i32, i32)>) -> LibraryProgress {
        let running = self.step == LibraryStep::Downloading;
        LibraryProgress {
            percent: Some(self.percent()),
            episodes_available: episodes.map(|(available, _)| available),
            episodes_total: episodes.map(|(_, total)| total),
            bytes_per_second: self.bytes_per_second.filter(|_| running),
            seconds_left: self.seconds_left.filter(|_| running),
            sources: self.sources.filter(|_| running),
            search_episode: None,
            search_episodes: None,
        }
    }
}

/// Where one download is. The service says what it did with it; the download client,
/// when it is known, says how the download itself goes.
fn step_of(record: &QueueRecord, torrent: Option<&Torrent>) -> LibraryStep {
    let trouble = matches!(
        record.tracked_download_status.as_deref(),
        Some("warning" | "error")
    );
    match record.tracked_download_state.as_deref() {
        Some("failed" | "failedPending" | "importBlocked") => return LibraryStep::Blocked,
        Some("importPending") if trouble => return LibraryStep::Blocked,
        Some("importPending" | "importing" | "imported") => return LibraryStep::Importing,
        _ => {}
    }
    if let Some(torrent) = torrent {
        return match torrent.state.as_str() {
            "pausedDL" | "stoppedDL" => LibraryStep::Paused,
            "queuedDL" | "metaDL" | "forcedMetaDL" | "allocating" | "checkingDL" | "checkingResumeData" => {
                LibraryStep::Queued
            }
            "stalledDL" if torrent.num_seeds <= 0 => LibraryStep::Stalled,
            "error" | "missingFiles" => LibraryStep::Blocked,
            // Complete in the client: the service has still to take it.
            "uploading" | "stalledUP" | "pausedUP" | "stoppedUP" | "queuedUP" | "forcedUP" | "checkingUP" => {
                LibraryStep::Importing
            }
            _ => LibraryStep::Downloading,
        };
    }
    match record.status.as_deref() {
        Some("queued" | "delay") => LibraryStep::Queued,
        Some("paused") => LibraryStep::Paused,
        Some("completed") => LibraryStep::Importing,
        Some("failed") => LibraryStep::Blocked,
        // What the services say of a download that receives from nobody.
        Some("warning") => LibraryStep::Stalled,
        _ if trouble => LibraryStep::Stalled,
        _ => LibraryStep::Downloading,
    }
}

/// Seconds in a time such as `00:17:34` or `1.02:03:04`.
fn seconds_in(time: &str) -> Option<u64> {
    let (days, clock) = match time.split_once('.') {
        Some((days, clock)) if clock.contains(':') => (days.parse::<u64>().ok()?, clock),
        _ => (0, time),
    };
    let mut parts = clock.split(':');
    let hours: u64 = parts.next()?.parse().ok()?;
    let minutes: u64 = parts.next()?.parse().ok()?;
    // Seconds may come with a fraction.
    let seconds: u64 = parts.next()?.split('.').next()?.parse().ok()?;
    parts
        .next()
        .is_none()
        .then_some(((days * 24 + hours) * 60 + minutes) * 60 + seconds)
}

/// The library and the download queue of one service, indexed.
#[derive(Debug, Default)]
struct Snapshot {
    /// By TMDB id.
    movies: HashMap<i32, LibraryMovie>,
    series: Vec<LibrarySeries>,
    series_by_tmdb: HashMap<i32, usize>,
    series_by_tvdb: HashMap<i32, usize>,
    /// By the id of the film or series in the service.
    downloads: HashMap<i32, Download>,
    /// The films or series the service is asking the indexers for, by their id in it,
    /// with the season and the episode it is at when it says so.
    searching: HashMap<i32, Option<(i32, i32)>>,
}

impl Snapshot {
    fn of_radarr(movies: Vec<LibraryMovie>, queue: &[QueueRecord], moving: Moving) -> Self {
        Self {
            movies: movies.into_iter().map(|m| (m.tmdb_id, m)).collect(),
            downloads: downloads(queue, &moving.torrents, |record| record.movie_id),
            searching: moving.searching,
            ..Self::default()
        }
    }

    /// Whether a title is searched for or downloading: its state changes by the minute.
    fn is_active(&self) -> bool {
        !self.downloads.is_empty() || !self.searching.is_empty()
    }

    /// The step of a title that has no file and no download.
    fn wanted_step(&self, id: i32, monitored: bool) -> Option<LibraryStep> {
        if self.searching.contains_key(&id) {
            Some(LibraryStep::Searching)
        } else {
            // What is not monitored waits for nothing: the service will not take a release.
            monitored.then_some(LibraryStep::Waiting)
        }
    }

    fn of_sonarr(series: Vec<LibrarySeries>, queue: &[QueueRecord], moving: Moving) -> Self {
        let index = |id: fn(&LibrarySeries) -> i32| {
            series
                .iter()
                .enumerate()
                .filter(|(_, s)| id(s) > 0)
                .map(|(position, s)| (id(s), position))
                .collect()
        };
        Self {
            series_by_tmdb: index(|s| s.tmdb_id),
            series_by_tvdb: index(|s| s.tvdb_id),
            downloads: downloads(queue, &moving.torrents, |record| record.series_id),
            searching: moving.searching,
            series,
            ..Self::default()
        }
    }

    fn movie_state(&self, tmdb_id: i32) -> LibraryState {
        let Some(movie) = self.movies.get(&tmdb_id) else {
            return LibraryState::plain(LibraryStatus::Absent);
        };
        if movie.has_file {
            return LibraryState::plain(LibraryStatus::Available);
        }
        match self.downloads.get(&movie.id) {
            Some(download) => LibraryState {
                status: LibraryStatus::Downloading,
                step: Some(download.step),
                progress: Some(download.progress(None)),
            },
            None => LibraryState {
                status: LibraryStatus::Wanted,
                step: self.wanted_step(movie.id, movie.monitored),
                progress: None,
            },
        }
    }

    /// The series with this TMDB id, or else with this TVDB id.
    fn series_of(&self, tmdb_id: i32, tvdb_id: Option<i32>) -> Option<&LibrarySeries> {
        let position = self
            .series_by_tmdb
            .get(&tmdb_id)
            .or_else(|| tvdb_id.and_then(|id| self.series_by_tvdb.get(&id)));
        position.and_then(|p| self.series.get(*p))
    }

    fn series_state(&self, tmdb_id: i32, tvdb_id: Option<i32>) -> LibraryState {
        let Some(series) = self.series_of(tmdb_id, tvdb_id) else {
            return LibraryState::plain(LibraryStatus::Absent);
        };
        let download = self.downloads.get(&series.id);
        let files = series.statistics.episode_file_count;
        let status = if download.is_some() {
            LibraryStatus::Downloading
        } else if files > 0 {
            LibraryStatus::Available
        } else {
            LibraryStatus::Wanted
        };
        let episodes = Some((files, series.statistics.episode_count));
        let searched = self
            .searching
            .get(&series.id)
            .copied()
            .flatten()
            .filter(|_| status == LibraryStatus::Wanted);
        LibraryState {
            status,
            step: match status {
                LibraryStatus::Downloading => download.map(|d| d.step),
                LibraryStatus::Wanted => self.wanted_step(series.id, series.monitored),
                _ => None,
            },
            progress: Some(match download {
                Some(download) => download.progress(episodes),
                None => LibraryProgress {
                    percent: None,
                    episodes_available: Some(files),
                    episodes_total: Some(series.statistics.episode_count),
                    bytes_per_second: None,
                    seconds_left: None,
                    sources: None,
                    search_episode: searched.map(|(_, episode)| episode),
                    search_episodes: searched.and_then(|(season, episode)| {
                        series
                            .seasons
                            .iter()
                            .find(|s| s.season_number == season)
                            .map(|s| s.statistics.episode_count)
                            // A count that the episode passes would say "106 of 100".
                            .filter(|count| *count >= episode)
                    }),
                },
            }),
        }
    }
}

impl Snapshot {
    fn owned_movies(&self) -> impl Iterator<Item = OwnedTitle> {
        self.movies.values().map(|movie| OwnedTitle {
            reference: TitleRef {
                media_type: MediaType::Movie,
                tmdb_id: movie.tmdb_id,
                tvdb_id: None,
            },
            name: movie.title.clone(),
            year: movie.year.filter(|year| *year > 0),
            added_at: added_at(movie.added.as_deref()),
            state: self.movie_state(movie.tmdb_id),
        })
    }

    /// A series TMDB does not know is left out: the app names titles by TMDB.
    fn owned_series(&self) -> impl Iterator<Item = OwnedTitle> {
        self.series
            .iter()
            .filter(|series| series.tmdb_id > 0)
            .map(|series| {
                let tvdb_id = Some(series.tvdb_id).filter(|id| *id > 0);
                OwnedTitle {
                    reference: TitleRef {
                        media_type: MediaType::Tv,
                        tmdb_id: series.tmdb_id,
                        tvdb_id,
                    },
                    name: series.title.clone(),
                    year: series.year.filter(|year| *year > 0),
                    added_at: added_at(series.added.as_deref()),
                    state: self.series_state(series.tmdb_id, tvdb_id),
                }
            })
    }
}

/// The date a service gives for an addition. Radarr and Sonarr write year 1 for "never".
fn added_at(raw: Option<&str>) -> Option<DateTime<Utc>> {
    use chrono::Datelike;
    let date = DateTime::parse_from_rfc3339(raw?).ok()?.with_timezone(&Utc);
    (date.year() > 1970).then_some(date)
}

/// Takes together the downloads of each film or series: a series may download several
/// episodes. `torrents` are those of qBittorrent by their hash in lower case, empty
/// when it is not set.
fn downloads(
    queue: &[QueueRecord],
    torrents: &HashMap<String, Torrent>,
    id: impl Fn(&QueueRecord) -> Option<i32>,
) -> HashMap<i32, Download> {
    let mut downloads: HashMap<i32, Download> = HashMap::new();
    // A season pack is one torrent listed once per episode: it counts once.
    let mut counted = HashSet::new();
    for record in queue {
        let Some(id) = id(record) else { continue };
        let hash = record.download_id.as_deref().map(str::to_lowercase);
        let torrent = hash.as_ref().and_then(|hash| torrents.get(hash));
        let step = step_of(record, torrent);
        let first = hash.is_none_or(|hash| counted.insert((id, hash)));
        let seconds_left = torrent
            .map(|torrent| torrent.eta)
            .filter(|eta| (1..UNKNOWN_ETA).contains(eta))
            .and_then(|eta| u64::try_from(eta).ok())
            .or_else(|| record.timeleft.as_deref().and_then(seconds_in));
        let download = downloads.entry(id).or_insert(Download {
            size: 0.0,
            left: 0.0,
            step,
            bytes_per_second: None,
            seconds_left: None,
            sources: None,
        });
        download.size += record.size;
        download.left += record.sizeleft;
        if step.rank() < download.step.rank() {
            download.step = step;
        }
        if step == LibraryStep::Downloading {
            download.seconds_left = download.seconds_left.max(seconds_left);
            if let (Some(torrent), true) = (torrent, first) {
                let speed = torrent.dlspeed.max(0.0) as u64;
                download.bytes_per_second = Some(download.bytes_per_second.unwrap_or(0) + speed);
                let sources = u32::try_from(torrent.num_seeds.max(0)).unwrap_or(u32::MAX);
                download.sources = download.sources.max(Some(sources));
            }
        }
    }
    downloads
}

/// What moves in a service: its searches, and the torrents of its downloads.
#[derive(Debug, Default)]
struct Moving {
    /// By the id of the film or series, with the season and the episode searched now.
    searching: HashMap<i32, Option<(i32, i32)>>,
    /// By their hash in lower case.
    torrents: HashMap<String, Torrent>,
}

/// A snapshot and when it was taken. `None`: the service gave none.
struct Slot {
    at: Instant,
    snapshot: Option<Arc<Snapshot>>,
}

pub struct Library {
    settings: SettingsStore,
    http: reqwest::Client,
    series_ids: Arc<dyn SeriesIds>,
    radarr: Mutex<Option<Slot>>,
    sonarr: Mutex<Option<Slot>>,
    /// Held during an addition: one at a time.
    adding: Mutex<()>,
    qbittorrent: Mutex<QbittorrentSession>,
}

/// The sign-in to qBittorrent, kept between readings: signing in at each one would open
/// a session every few seconds, and a wrong password would get the server banned.
#[derive(Default)]
struct QbittorrentSession {
    /// The address, name and password it was opened with.
    with: Option<(String, String, String)>,
    cookie: Option<String>,
    /// After a refused password: not tried again before then.
    refused_until: Option<Instant>,
}

/// How long a refused password is not tried again. qBittorrent bans an address after
/// a few failed sign-ins.
const QBITTORRENT_RETRY_AFTER: Duration = Duration::from_secs(10 * 60);

impl Library {
    pub fn new(settings: SettingsStore, http: reqwest::Client, series_ids: Arc<dyn SeriesIds>) -> Self {
        Self {
            settings,
            http,
            series_ids,
            radarr: Mutex::new(None),
            sonarr: Mutex::new(None),
            adding: Mutex::new(()),
            qbittorrent: Mutex::new(QbittorrentSession::default()),
        }
    }

    /// State of each title, in the same order. Reads each service at most once a minute.
    pub async fn states(&self, titles: &[TitleRef]) -> Vec<LibraryState> {
        let wanted = |media_type| titles.iter().any(|t| t.media_type == media_type);
        let (radarr, sonarr) = tokio::join!(
            async {
                if wanted(MediaType::Movie) {
                    self.snapshot(ArrKind::Radarr).await
                } else {
                    None
                }
            },
            async {
                if wanted(MediaType::Tv) {
                    self.snapshot(ArrKind::Sonarr).await
                } else {
                    None
                }
            },
        );
        let unknown = || LibraryState::plain(LibraryStatus::Unknown);
        titles
            .iter()
            .map(|title| match title.media_type {
                MediaType::Movie => radarr
                    .as_deref()
                    .map_or_else(unknown, |s| s.movie_state(title.tmdb_id)),
                MediaType::Tv => sonarr
                    .as_deref()
                    .map_or_else(unknown, |s| s.series_state(title.tmdb_id, title.tvdb_id)),
            })
            .collect()
    }

    pub async fn state(&self, title: TitleRef) -> LibraryState {
        self.states(&[title])
            .await
            .pop()
            .unwrap_or_else(|| LibraryState::plain(LibraryStatus::Unknown))
    }

    /// Every title of Radarr and of Sonarr, or of one of them, with its state. A service
    /// that could not be read gives no title; `movies` and `series` say which.
    pub async fn owned(&self, media_type: Option<MediaType>) -> Owned {
        let (radarr, sonarr) = tokio::join!(self.snapshot(ArrKind::Radarr), self.snapshot(ArrKind::Sonarr));
        let wanted = |kind| media_type.is_none_or(|asked| asked == kind);
        let mut titles = Vec::new();
        if let Some(snapshot) = radarr.as_deref().filter(|_| wanted(MediaType::Movie)) {
            titles.extend(snapshot.owned_movies());
        }
        if let Some(snapshot) = sonarr.as_deref().filter(|_| wanted(MediaType::Tv)) {
            titles.extend(snapshot.owned_series());
        }
        Owned {
            titles,
            movies: self.reading(ArrKind::Radarr, radarr.is_some()).await,
            series: self.reading(ArrKind::Sonarr, sonarr.is_some()).await,
        }
    }

    async fn reading(&self, kind: ArrKind, read: bool) -> Reading {
        if read {
            return Reading::Read;
        }
        match self.client(kind).await {
            Ok(None) => Reading::NotConfigured,
            Ok(Some(_)) | Err(_) => Reading::Failed,
        }
    }

    /// Forgets what was read from Radarr and Sonarr: after an addition or a settings
    /// change, the next question reads them again.
    /// Whether Sonarr takes the episodes of a season of a series it holds. None when
    /// it does not hold the series, does not know the season, or cannot be read.
    pub async fn season_monitored(&self, tmdb_id: i32, tvdb_id: Option<i32>, season: i32) -> Option<bool> {
        let snapshot = self.snapshot(ArrKind::Sonarr).await?;
        let series = snapshot.series_of(tmdb_id, tvdb_id)?;
        series
            .seasons
            .iter()
            .find(|known| known.season_number == season)
            .map(|known| known.monitored)
    }

    /// Asks Sonarr to take the episodes of a season of a series it holds, as they air:
    /// a season still to come is pre-ordered so.
    pub async fn monitor_season(
        &self,
        _proof: UserAction,
        title: TitleRef,
        is_anime: bool,
        season: i32,
    ) -> Result<i32, AddError> {
        let settings = self.settings.load::<SonarrSettings>().await?;
        let client = self
            .client(ArrKind::Sonarr)
            .await?
            .ok_or_else(|| missing("Sonarr"))?;
        let (series_id, monitored) = self
            .snapshot(ArrKind::Sonarr)
            .await
            .and_then(|snapshot| {
                snapshot
                    .series_of(title.tmdb_id, title.tvdb_id)
                    .map(|series| (series.id, series.monitored))
            })
            .ok_or(AddError::SeasonUnknown)?;
        // Paused by the owner in Sonarr: not for a tap in the app to undo.
        if !monitored {
            return Err(AddError::SeriesPaused);
        }
        // The same room is needed as for an addition.
        let folder = if is_anime {
            settings.anime_root_folder_path.or(settings.root_folder_path)
        } else {
            settings.root_folder_path
        }
        .ok_or_else(|| missing("Sonarr root folder"))?;
        check_free_space(&client, ArrKind::Sonarr, &folder, settings.min_free_space_gb).await?;
        let known = client.monitor_season(series_id, season).await;
        self.forget().await;
        if known? {
            Ok(series_id)
        } else {
            Err(AddError::SeasonUnknown)
        }
    }

    /// The episodes with a file in each season of a series Sonarr holds, by the number
    /// of the season. None when it does not hold the series, or cannot be read.
    pub async fn seasons_held(&self, title: TitleRef) -> Option<HashMap<i32, i32>> {
        let snapshot = self.snapshot(ArrKind::Sonarr).await?;
        let series = snapshot.series_of(title.tmdb_id, title.tvdb_id)?;
        Some(
            series
                .seasons
                .iter()
                .map(|season| (season.season_number, season.statistics.episode_file_count))
                .collect(),
        )
    }

    /// The episodes of one season as Sonarr holds them. None when it does not hold the
    /// series, or cannot be read.
    pub async fn season_held(&self, title: TitleRef, season: i32) -> Option<Vec<EpisodeHeld>> {
        let series_id = self
            .snapshot(ArrKind::Sonarr)
            .await?
            .series_of(title.tmdb_id, title.tvdb_id)?
            .id;
        let client = self.client(ArrKind::Sonarr).await.ok().flatten()?;
        let (episodes, queue) = tokio::join!(client.episodes(series_id, season), client.queue());
        let episodes = episodes
            .inspect_err(|error| tracing::warn!(%error, "could not read the episodes of a season"))
            .ok()?;
        // Without the queue, the episodes are still known: only their progress is not.
        let queue = queue.unwrap_or_default();
        Some(
            episodes
                .into_iter()
                .map(|episode| EpisodeHeld {
                    number: episode.episode_number,
                    has_file: episode.has_file,
                    monitored: episode.monitored,
                    percent: queue
                        .iter()
                        .find(|record| record.episode_id == Some(episode.id))
                        .map(|record| {
                            if record.size <= 0.0 {
                                0
                            } else {
                                ((record.size - record.sizeleft) / record.size * 100.0).clamp(0.0, 100.0)
                                    as u8
                            }
                        })
                        .filter(|_| !episode.has_file),
                })
                .collect(),
        )
    }

    /// Asks Sonarr for one episode of a series, or for a whole season, and to look for
    /// it now. A series Sonarr does not hold is given to it first, with nothing else
    /// monitored. Returns the id of the series in Sonarr.
    pub async fn take_episodes(&self, _proof: UserAction, request: EpisodeRequest) -> Result<i32, AddError> {
        // One at a time: the second of two taps finds the series already there.
        let _one_at_a_time = self.adding.lock().await;
        let result = self.take(request).await;
        // Also after a failure: a call that timed out may have gone through.
        self.forget().await;
        result
    }

    async fn take(&self, request: EpisodeRequest) -> Result<i32, AddError> {
        let client = self
            .client(ArrKind::Sonarr)
            .await?
            .ok_or_else(|| missing("Sonarr"))?;
        let held = self.snapshot(ArrKind::Sonarr).await.and_then(|snapshot| {
            snapshot
                .series_of(request.title.tmdb_id, request.title.tvdb_id)
                .map(|series| (series.id, series.monitored))
        });
        let series_id = match held {
            // Paused by the owner in Sonarr: not for a tap in the app to undo.
            Some((_, false)) => return Err(AddError::SeriesPaused),
            Some((id, true)) => {
                let settings = self.settings.load::<SonarrSettings>().await?;
                let folder = if request.is_anime {
                    settings.anime_root_folder_path.or(settings.root_folder_path)
                } else {
                    settings.root_folder_path
                }
                .ok_or_else(|| missing("Sonarr root folder"))?;
                check_free_space(&client, ArrKind::Sonarr, &folder, settings.min_free_space_gb).await?;
                id
            }
            None => {
                let added = self
                    .add_series(
                        AddRequest {
                            title: request.title,
                            is_anime: request.is_anime,
                            forced: false,
                        },
                        Monitor::Nothing,
                    )
                    .await?;
                let series_id = added.service_id;
                // Given for this alone: when it cannot be asked for, the series is taken
                // back, rather than left in Sonarr with nothing to take.
                let asked = ask_episodes(&client, series_id, &request, NEW_SERIES_TRIES).await;
                if asked.is_err()
                    && let Err(error) = client.remove_series(series_id).await
                {
                    tracing::warn!(%error, series_id, "could not take back a series given for an episode");
                }
                return asked.map(|()| series_id);
            }
        };
        ask_episodes(&client, series_id, &request, 1).await?;
        Ok(series_id)
    }

    pub async fn forget(&self) {
        *self.radarr.lock().await = None;
        *self.sonarr.lock().await = None;
    }

    async fn snapshot(&self, kind: ArrKind) -> Option<Arc<Snapshot>> {
        let slot = match kind {
            ArrKind::Radarr => &self.radarr,
            ArrKind::Sonarr => &self.sonarr,
        };
        // The lock is held while reading, so that concurrent requests share one read.
        let mut slot = slot.lock().await;
        if let Some(current) = slot.as_ref() {
            let ttl = match &current.snapshot {
                Some(snapshot) if snapshot.is_active() => ACTIVE_TTL,
                Some(_) => SNAPSHOT_TTL,
                None => FAILURE_TTL,
            };
            if current.at.elapsed() < ttl {
                return current.snapshot.clone();
            }
        }
        let snapshot = match self.read(kind).await {
            Ok(snapshot) => snapshot.map(Arc::new),
            Err(error) => {
                tracing::warn!(service = kind.service().as_str(), %error, "could not read the library");
                None
            }
        };
        *slot = Some(Slot {
            at: Instant::now(),
            snapshot: snapshot.clone(),
        });
        snapshot
    }

    /// `None` when the service is not configured.
    async fn read(&self, kind: ArrKind) -> Result<Option<Snapshot>, ReadError> {
        let Some(client) = self.client(kind).await? else {
            return Ok(None);
        };
        Ok(Some(match kind {
            ArrKind::Radarr => {
                let (movies, queue) = tokio::try_join!(client.movies(), client.queue())?;
                let moving = self.moving(&client, &queue).await;
                Snapshot::of_radarr(movies, &queue, moving)
            }
            ArrKind::Sonarr => {
                let (mut series, queue) = tokio::try_join!(client.series(), client.queue())?;
                let (moving, ()) =
                    tokio::join!(self.moving(&client, &queue), self.complete_tmdb_ids(&mut series));
                Snapshot::of_sonarr(series, &queue, moving)
            }
        }))
    }

    /// What says more than "wanted" or "downloading": the searches the service runs,
    /// and the torrents of qBittorrent when something downloads. Neither is needed to
    /// read the library: what cannot be read is left out.
    async fn moving(&self, client: &ArrClient, queue: &[QueueRecord]) -> Moving {
        let searching = async {
            match client.commands().await {
                Ok(commands) => commands
                    .iter()
                    .filter(|command| command.is_running_search())
                    .flat_map(|command| {
                        let at = command.episode_searched();
                        command
                            .body
                            .movie_ids
                            .iter()
                            .copied()
                            .chain(command.body.series_id)
                            .map(move |id| (id, at))
                    })
                    .collect(),
                Err(error) => {
                    tracing::warn!(%error, "could not read the searches of a service");
                    HashMap::new()
                }
            }
        };
        let torrents = async {
            if queue.is_empty() {
                return HashMap::new();
            }
            match self.torrents().await {
                Ok(torrents) => torrents
                    .into_iter()
                    .map(|torrent| (torrent.hash.to_lowercase(), torrent))
                    .collect(),
                Err(error) => {
                    tracing::warn!(%error, "could not read the downloads of qBittorrent");
                    HashMap::new()
                }
            }
        };
        let (searching, torrents) = tokio::join!(searching, torrents);
        Moving { searching, torrents }
    }

    /// The torrents of qBittorrent. None when it is not set.
    async fn torrents(&self) -> Result<Vec<Torrent>, ReadError> {
        let Some(Endpoint {
            settings:
                QbittorrentSettings {
                    username: Some(username),
                    ..
                },
            url,
            secret: password,
        }) = self.settings.endpoint::<QbittorrentSettings>().await?
        else {
            return Ok(Vec::new());
        };
        let mut session = self.qbittorrent.lock().await;
        let with = (url, username, password);
        // Other settings: a new session, and the old refusal no longer holds.
        if session.with.as_ref() != Some(&with) {
            *session = QbittorrentSession {
                with: Some(with.clone()),
                ..QbittorrentSession::default()
            };
        }
        if session.refused_until.is_some_and(|until| Instant::now() < until) {
            return Ok(Vec::new());
        }
        let (url, username, password) = &with;
        let client = QbittorrentClient::new(self.http.clone(), url, username, password);
        match client.torrents_with(&mut session.cookie).await {
            Err(error @ ConnectorError::Unauthorized { .. }) => {
                session.refused_until = Some(Instant::now() + QBITTORRENT_RETRY_AFTER);
                Err(error.into())
            }
            other => Ok(other?),
        }
    }

    /// Fills in the TMDB id of the series Sonarr gives none for, all at once. The
    /// answers are kept a day, so that only the first reading asks TMDB.
    async fn complete_tmdb_ids(&self, series: &mut [LibrarySeries]) {
        let mut lookups = JoinSet::new();
        let mut found = Vec::new();
        for (position, entry) in series.iter().enumerate() {
            if entry.tmdb_id > 0 || entry.tvdb_id <= 0 {
                continue;
            }
            let series_ids = self.series_ids.clone();
            let (tvdb_id, imdb_id) = (entry.tvdb_id, entry.imdb_id.clone());
            // A few at a time: a large library would flood TMDB, while the lock of the
            // Sonarr snapshot is held.
            if lookups.len() >= crate::catalog::LOOKUPS_AT_ONCE
                && let Some(Ok((done, Some(tmdb_id)))) = lookups.join_next().await
            {
                found.push((done, tmdb_id));
            }
            lookups.spawn(async move { (position, series_ids.tmdb_id(tvdb_id, imdb_id.as_deref()).await) });
        }
        while let Some(lookup) = lookups.join_next().await {
            if let Ok((position, Some(tmdb_id))) = lookup {
                found.push((position, tmdb_id));
            }
        }
        for (position, tmdb_id) in found {
            series[position].tmdb_id = tmdb_id;
        }
    }

    async fn client(&self, kind: ArrKind) -> Result<Option<ArrClient>, SettingsError> {
        let reached = match kind {
            ArrKind::Radarr => self
                .settings
                .endpoint::<RadarrSettings>()
                .await?
                .map(|e| (e.url, e.secret)),
            ArrKind::Sonarr => self
                .settings
                .endpoint::<SonarrSettings>()
                .await?
                .map(|e| (e.url, e.secret)),
        };
        Ok(reached.map(|(url, key)| ArrClient::new(self.http.clone(), kind, &url, &key)))
    }

    /// The indexers the downloads of a title came from, the latest first: one for a
    /// film, whose latest download is the one it has or is getting; each one once for
    /// a series. Empty when the title is not in the library or the service cannot tell.
    pub async fn indexers(&self, title: TitleRef) -> Vec<String> {
        let kind = match title.media_type {
            MediaType::Movie => ArrKind::Radarr,
            MediaType::Tv => ArrKind::Sonarr,
        };
        let Some(snapshot) = self.snapshot(kind).await else {
            return Vec::new();
        };
        let id = match title.media_type {
            MediaType::Movie => snapshot.movies.get(&title.tmdb_id).map(|movie| movie.id),
            MediaType::Tv => snapshot
                .series_of(title.tmdb_id, title.tvdb_id)
                .map(|series| series.id),
        };
        let (Some(id), Ok(Some(client))) = (id, self.client(kind).await) else {
            return Vec::new();
        };
        let grabs = match client.grabs_of(id).await {
            Ok(grabs) => grabs,
            Err(error) => {
                tracing::warn!(%error, "could not read where a title was downloaded from");
                return Vec::new();
            }
        };
        let mut names: Vec<String> = Vec::new();
        for name in grabs.iter().filter_map(Grab::indexer) {
            if !names.contains(&name) {
                names.push(name);
            }
        }
        if title.media_type == MediaType::Movie {
            names.truncate(1);
        }
        names
    }

    /// The indexer of each download Radarr and Sonarr took lately, by the hash of its
    /// torrent in lower case. A service that is not set or does not answer gives none.
    pub async fn indexers_by_download(&self) -> HashMap<String, String> {
        let of = |kind| async move {
            let Ok(Some(client)) = self.client(kind).await else {
                return Vec::new();
            };
            client.grabs().await.unwrap_or_else(|error| {
                tracing::warn!(%error, "could not read the downloads a service took");
                Vec::new()
            })
        };
        let (films, series) = tokio::join!(of(ArrKind::Radarr), of(ArrKind::Sonarr));
        let mut indexers = HashMap::new();
        // The newest come first: a download taken twice keeps its latest indexer.
        for grab in films.iter().chain(&series) {
            if let (Some(hash), Some(name)) = (&grab.download_id, grab.indexer()) {
                indexers.entry(hash.to_lowercase()).or_insert(name);
            }
        }
        indexers
    }

    /// Whether another film has the name and the year of this one. False when Radarr is
    /// not set or cannot tell.
    pub async fn has_namesake(&self, tmdb_id: i32) -> bool {
        let Ok(Some(client)) = self.client(ArrKind::Radarr).await else {
            return false;
        };
        match client.lookup_movie(tmdb_id).await {
            Ok(record) => namesake(&client, &record).await,
            Err(error) => {
                tracing::warn!(%error, tmdb_id, "could not look for films of the same name");
                false
            }
        }
    }

    /// Adds a film to Radarr or the first season of a series to Sonarr, after checking
    /// that it is not there yet and that the target folder has room.
    pub async fn add(&self, _proof: UserAction, request: AddRequest) -> Result<Added, AddError> {
        // One at a time: the second of two taps finds the title already there.
        let _one_at_a_time = self.adding.lock().await;
        let result = match request.title.media_type {
            MediaType::Movie => self.add_movie(request).await,
            MediaType::Tv => self.add_series(request, Monitor::FirstSeason).await,
        };
        // Also after a failure: a call that timed out may have gone through.
        self.forget().await;
        result
    }

    async fn add_movie(&self, request: AddRequest) -> Result<Added, AddError> {
        let settings = self.settings.load::<RadarrSettings>().await?;
        let client = self
            .client(ArrKind::Radarr)
            .await?
            .ok_or_else(|| missing("Radarr"))?;
        let profile = settings
            .quality_profile_id
            .ok_or_else(|| missing("Radarr quality profile"))?;
        let folder = settings
            .root_folder_path
            .ok_or_else(|| missing("Radarr root folder"))?;

        let tmdb_id = request.title.tmdb_id;
        if !client.movies_by_tmdb(tmdb_id).await?.is_empty() {
            return Err(AddError::AlreadyInLibrary);
        }
        let mut body = client.lookup_movie(tmdb_id).await?;
        check_free_space(&client, ArrKind::Radarr, &folder, settings.min_free_space_gb).await?;
        // Radarr tells a release by its name and its year. For a film with a namesake
        // it neither searches nor monitors: it would download the other film, now or
        // later as a better file. Askarr picks the release instead.
        let chosen_here = !request.forced && namesake(&client, &body).await;
        let imdb = body["imdbId"].as_str().and_then(imdb_number);
        complete(
            &mut body,
            Service::Radarr,
            json!({
                "qualityProfileId": profile,
                "rootFolderPath": folder,
                "monitored": !chosen_here,
                "minimumAvailability": "released",
                "addOptions": { "searchForMovie": !chosen_here },
            }),
        )?;
        let service_id = client.add(&body).await.map_err(|e| refused(e, Service::Radarr))?;
        if chosen_here && let Err(error) = download_identified(&client, service_id, tmdb_id, imdb).await {
            // Left there, the film would be in Radarr with nothing to come, and could
            // not be asked for again.
            if let Err(removal) = client.remove_movie(service_id).await {
                tracing::warn!(error = %removal, tmdb_id, "could not take back a film left without a download");
            }
            return Err(error);
        }
        Ok(Added {
            service: Service::Radarr,
            service_id,
        })
    }

    async fn add_series(&self, request: AddRequest, monitor: Monitor) -> Result<Added, AddError> {
        let settings = self.settings.load::<SonarrSettings>().await?;
        let client = self
            .client(ArrKind::Sonarr)
            .await?
            .ok_or_else(|| missing("Sonarr"))?;
        // Anime have their own profile and folder when these are set.
        let (profile, folder) = if request.is_anime {
            (
                settings.anime_quality_profile_id.or(settings.quality_profile_id),
                settings.anime_root_folder_path.or(settings.root_folder_path),
            )
        } else {
            (settings.quality_profile_id, settings.root_folder_path)
        };
        let profile = profile.ok_or_else(|| missing("Sonarr quality profile"))?;
        let folder = folder.ok_or_else(|| missing("Sonarr root folder"))?;

        // Sonarr converts the TMDB id to the TVDB id it works with.
        let mut found = client
            .lookup_series(&format!("tmdb:{}", request.title.tmdb_id))
            .await?;
        if found.is_empty()
            && let Some(tvdb_id) = request.title.tvdb_id
        {
            found = client.lookup_series(&format!("tvdb:{tvdb_id}")).await?;
        }
        let mut body = found.into_iter().next().ok_or(ConnectorError::NotFound {
            service: Service::Sonarr,
        })?;
        let tvdb_id = body
            .get("tvdbId")
            .and_then(Value::as_i64)
            .and_then(|id| i32::try_from(id).ok())
            .filter(|id| *id > 0)
            .ok_or_else(|| ConnectorError::InvalidResponse {
                service: Service::Sonarr,
                detail: "the series has no TVDB id".into(),
            })?;
        if !client.series_by_tvdb(tvdb_id).await?.is_empty() {
            return Err(AddError::AlreadyInLibrary);
        }
        check_free_space(&client, ArrKind::Sonarr, &folder, settings.min_free_space_gb).await?;
        complete(
            &mut body,
            Service::Sonarr,
            json!({
                "qualityProfileId": profile,
                "rootFolderPath": folder,
                "monitored": true,
                "seasonFolder": true,
                "seriesType": if request.is_anime { "anime" } else { "standard" },
                // Without this, Sonarr would monitor every season announced later.
                "monitorNewItems": "none",
                "addOptions": match monitor {
                    Monitor::FirstSeason => json!({ "monitor": "firstSeason", "searchForMissingEpisodes": true }),
                    Monitor::Nothing => json!({ "monitor": "none", "searchForMissingEpisodes": false }),
                },
            }),
        )?;
        let service_id = client.add(&body).await.map_err(|e| refused(e, Service::Sonarr))?;
        Ok(Added {
            service: Service::Sonarr,
            service_id,
        })
    }
}

/// The number of an IMDb id such as `tt7711170`, as the indexers give it.
pub fn imdb_number(id: &str) -> Option<i64> {
    id.strip_prefix("tt")?.parse().ok().filter(|number| *number > 0)
}

/// Whether another film has the name and the year of this one, `record` being Radarr's
/// own record of it. False when Radarr cannot tell: the film is then added as any other.
async fn namesake(client: &ArrClient, record: &Value) -> bool {
    let (Some(title), Some(year)) = (record["title"].as_str(), record["year"].as_i64()) else {
        return false;
    };
    if year <= 0 {
        return false;
    }
    let tmdb_id = record["tmdbId"].as_i64();
    let names: Vec<String> = [Some(title), record["originalTitle"].as_str()]
        .into_iter()
        .flatten()
        .map(crate::text::letters)
        .filter(|name| !name.is_empty())
        .collect();
    match client.find_movies(&format!("{title} {year}")).await {
        Ok(found) => found.iter().any(|film| {
            Some(i64::from(film.tmdb_id)) != tmdb_id
                && i64::from(film.year) == year
                && [Some(film.title.as_str()), film.original_title.as_deref()]
                    .into_iter()
                    .flatten()
                    .any(|name| names.contains(&crate::text::letters(name)))
        }),
        Err(error) => {
            tracing::warn!(%error, "could not look for films of the same name");
            false
        }
    }
}

/// Has Radarr download the release it prefers among those it accepts and that carry the
/// id of the film.
async fn download_identified(
    client: &ArrClient,
    movie_id: i32,
    tmdb_id: i32,
    imdb: Option<i64>,
) -> Result<(), AddError> {
    let releases = client.film_releases(movie_id).await?;
    let chosen = releases
        .iter()
        .find(|release| {
            !release.rejected
                && (release.tmdb_id == Some(i64::from(tmdb_id))
                    || (imdb.is_some() && release.imdb_id == imdb))
        })
        .ok_or(AddError::NoIdentifiedRelease)?;
    client.download(chosen).await?;
    tracing::info!(tmdb_id, release = %chosen.title, "release chosen for a film with a namesake");
    Ok(())
}

fn missing(what: &str) -> AddError {
    AddError::SettingMissing(what.to_owned())
}

fn refused(error: ArrAddError, service: Service) -> AddError {
    match error {
        ArrAddError::AlreadyExists => AddError::AlreadyInLibrary,
        ArrAddError::Rejected(codes) => AddError::SettingMissing(format!(
            "A quality profile and a root folder that {} accepts ({codes})",
            service.display_name()
        )),
        ArrAddError::Connector(e) => AddError::Connector(e),
    }
}

/// Writes Askarr's choices over the record the service gave for the title.
fn complete(body: &mut Value, service: Service, choices: Value) -> Result<(), AddError> {
    let (Value::Object(fields), Value::Object(choices)) = (body, choices) else {
        return Err(ConnectorError::InvalidResponse {
            service,
            detail: "the lookup did not return an object".into(),
        }
        .into());
    };
    fields.extend(choices);
    Ok(())
}

/// Refuses the addition when the target folder has less free space than the threshold.
async fn check_free_space(
    client: &ArrClient,
    kind: ArrKind,
    folder: &str,
    min_gb: u32,
) -> Result<(), AddError> {
    let service = kind.service();
    let same = |path: &str| path.trim_end_matches('/') == folder.trim_end_matches('/');
    let target = client
        .root_folders()
        .await?
        .into_iter()
        .find(|f| same(&f.path))
        .ok_or_else(|| missing(&format!("{} root folder {folder}", service.display_name())))?;
    let free =
        target
            .free_space
            .filter(|_| target.accessible)
            .ok_or_else(|| ConnectorError::InvalidResponse {
                service,
                detail: format!("the root folder {folder} is not accessible"),
            })?;
    let free = u64::try_from(free).unwrap_or(0);
    if free < u64::from(min_gb) * BYTES_PER_GB {
        return Err(AddError::NotEnoughDiskSpace {
            free_gb: free / BYTES_PER_GB,
            min_gb,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connectors::arr::SeriesStatistics;

    fn movie(id: i32, tmdb_id: i32, has_file: bool) -> LibraryMovie {
        LibraryMovie {
            id,
            tmdb_id,
            has_file,
            ..LibraryMovie::default()
        }
    }

    fn series(id: i32, tmdb_id: i32, tvdb_id: i32, files: i32, episodes: i32) -> LibrarySeries {
        LibrarySeries {
            id,
            tvdb_id,
            tmdb_id,
            statistics: SeriesStatistics {
                episode_file_count: files,
                episode_count: episodes,
            },
            ..LibrarySeries::default()
        }
    }

    fn download(movie_id: Option<i32>, series_id: Option<i32>, size: f64, sizeleft: f64) -> QueueRecord {
        QueueRecord {
            movie_id,
            series_id,
            size,
            sizeleft,
            ..QueueRecord::default()
        }
    }

    #[test]
    fn the_owned_titles_carry_their_state_and_their_date() {
        let mut matrix = movie(7, 603, true);
        matrix.title = "The Matrix".into();
        matrix.year = Some(1999);
        matrix.added = Some("2024-05-01T18:30:00Z".into());
        let mut unknown_date = movie(8, 27_205, false);
        unknown_date.added = Some("0001-01-01T00:00:00Z".into());
        let radarr = Snapshot::of_radarr(vec![matrix, unknown_date], &[], Moving::default());
        let mut movies: Vec<OwnedTitle> = radarr.owned_movies().collect();
        movies.sort_by_key(|title| title.reference.tmdb_id);
        assert_eq!(movies[0].name, "The Matrix");
        assert_eq!(movies[0].year, Some(1999));
        assert_eq!(movies[0].state.status, LibraryStatus::Available);
        assert_eq!(
            movies[0].added_at.map(|date| date.to_rfc3339()).as_deref(),
            Some("2024-05-01T18:30:00+00:00")
        );
        assert_eq!(movies[1].state.status, LibraryStatus::Wanted);
        assert_eq!(movies[1].added_at, None);

        // A series Sonarr knows by TVDB only cannot be named to the app.
        let sonarr = Snapshot::of_sonarr(
            vec![series(1, 1396, 81_189, 62, 62), series(2, 0, 76_885, 0, 26)],
            &[],
            Moving::default(),
        );
        let series: Vec<OwnedTitle> = sonarr.owned_series().collect();
        assert_eq!(series.len(), 1);
        assert_eq!(series[0].reference.tvdb_id, Some(81_189));
        assert_eq!(series[0].state.status, LibraryStatus::Available);
    }

    #[test]
    fn a_film_is_absent_wanted_downloading_or_available() {
        let snapshot = Snapshot::of_radarr(
            vec![movie(1, 603, false), movie(2, 604, false), movie(3, 605, true)],
            &[download(Some(2), None, 4000.0, 1000.0)],
            Moving::default(),
        );
        assert_eq!(snapshot.movie_state(1).status, LibraryStatus::Absent);
        assert_eq!(snapshot.movie_state(603).status, LibraryStatus::Wanted);
        let downloading = snapshot.movie_state(604);
        assert_eq!(downloading.status, LibraryStatus::Downloading);
        assert_eq!(downloading.progress.unwrap().percent, Some(75));
        assert_eq!(snapshot.movie_state(605).status, LibraryStatus::Available);
    }

    #[test]
    fn a_series_is_found_by_either_id_and_counts_its_episodes() {
        let snapshot = Snapshot::of_sonarr(
            vec![series(7, 1396, 81189, 62, 62), series(8, 0, 76885, 0, 26)],
            &[],
            Moving::default(),
        );
        let available = snapshot.series_state(1396, None);
        assert_eq!(available.status, LibraryStatus::Available);
        let progress = available.progress.unwrap();
        assert_eq!(
            (progress.episodes_available, progress.episodes_total),
            (Some(62), Some(62))
        );
        // Sonarr does not know the TMDB id of this one: the TVDB id finds it.
        assert_eq!(snapshot.series_state(30991, None).status, LibraryStatus::Absent);
        assert_eq!(
            snapshot.series_state(30991, Some(76885)).status,
            LibraryStatus::Wanted
        );
    }

    #[test]
    fn the_downloads_of_a_series_add_up() {
        let snapshot = Snapshot::of_sonarr(
            vec![series(7, 1396, 81189, 3, 7)],
            &[
                download(None, Some(7), 1000.0, 1000.0),
                download(None, Some(7), 1000.0, 0.0),
            ],
            Moving::default(),
        );
        let state = snapshot.series_state(1396, None);
        assert_eq!(state.status, LibraryStatus::Downloading);
        assert_eq!(state.progress.unwrap().percent, Some(50));
    }

    #[test]
    fn a_download_without_a_size_is_at_zero() {
        let snapshot = Snapshot::of_radarr(
            vec![movie(2, 604, false)],
            &[download(Some(2), None, 0.0, 0.0)],
            Moving::default(),
        );
        assert_eq!(snapshot.movie_state(604).progress.unwrap().percent, Some(0));
    }

    /// A download as the queue lists it, with its torrent in qBittorrent.
    fn queued(status: &str, tracked_state: &str, tracked_status: &str) -> QueueRecord {
        QueueRecord {
            status: Some(status.into()),
            tracked_download_state: Some(tracked_state.into()),
            tracked_download_status: Some(tracked_status.into()),
            ..download(Some(2), None, 4000.0, 1000.0)
        }
    }

    fn torrent(state: &str, sources: i64) -> Torrent {
        Torrent {
            state: state.into(),
            num_seeds: sources,
            ..Torrent::default()
        }
    }

    #[test]
    fn the_download_client_says_how_a_download_goes() {
        let going = queued("downloading", "downloading", "ok");
        let step = |state: &str, sources: i64| step_of(&going, Some(&torrent(state, sources)));
        assert_eq!(step("downloading", 12), LibraryStep::Downloading);
        assert_eq!(step("forcedDL", 0), LibraryStep::Downloading);
        assert_eq!(step("queuedDL", 0), LibraryStep::Queued);
        assert_eq!(step("metaDL", 0), LibraryStep::Queued);
        assert_eq!(step("pausedDL", 0), LibraryStep::Paused);
        assert_eq!(step("stoppedDL", 0), LibraryStep::Paused);
        assert_eq!(step("stalledDL", 0), LibraryStep::Stalled);
        // Connected to people who send nothing for now: it is not stuck.
        assert_eq!(step("stalledDL", 3), LibraryStep::Downloading);
        assert_eq!(step("missingFiles", 0), LibraryStep::Blocked);
        // Complete in the client, not yet taken by the service.
        assert_eq!(step("stalledUP", 0), LibraryStep::Importing);
    }

    #[test]
    fn the_service_says_what_it_did_with_a_download() {
        let done = torrent("stalledUP", 0);
        let step = |tracked_state: &str, tracked_status: &str| {
            step_of(&queued("completed", tracked_state, tracked_status), Some(&done))
        };
        assert_eq!(step("importPending", "ok"), LibraryStep::Importing);
        assert_eq!(step("importing", "ok"), LibraryStep::Importing);
        assert_eq!(step("importPending", "warning"), LibraryStep::Blocked);
        assert_eq!(step("importBlocked", "warning"), LibraryStep::Blocked);
        assert_eq!(step("failedPending", "error"), LibraryStep::Blocked);
    }

    #[test]
    fn without_a_download_client_the_queue_says_enough() {
        let step = |status: &str, tracked_status: &str| {
            step_of(&queued(status, "downloading", tracked_status), None)
        };
        assert_eq!(step("downloading", "ok"), LibraryStep::Downloading);
        assert_eq!(step("queued", "ok"), LibraryStep::Queued);
        assert_eq!(step("delay", "ok"), LibraryStep::Queued);
        assert_eq!(step("paused", "ok"), LibraryStep::Paused);
        assert_eq!(step("completed", "ok"), LibraryStep::Importing);
        assert_eq!(step("warning", "warning"), LibraryStep::Stalled);
        assert_eq!(step("failed", "error"), LibraryStep::Blocked);
    }

    #[test]
    fn a_time_left_is_read_in_seconds() {
        assert_eq!(seconds_in("00:17:34"), Some(1054));
        assert_eq!(seconds_in("1.02:03:04"), Some(93_784));
        assert_eq!(seconds_in("00:00:07.5000000"), Some(7));
        assert_eq!(seconds_in("soon"), None);
    }

    #[test]
    fn a_wanted_film_is_searched_for_or_waits() {
        let mut unmonitored = movie(3, 605, false);
        unmonitored.monitored = false;
        let mut searched = movie(1, 603, false);
        searched.monitored = true;
        let mut waiting = movie(2, 604, false);
        waiting.monitored = true;
        let snapshot = Snapshot::of_radarr(
            vec![searched, waiting, unmonitored],
            &[],
            Moving {
                searching: HashMap::from([(1, None)]),
                torrents: HashMap::new(),
            },
        );
        assert_eq!(snapshot.movie_state(603).step, Some(LibraryStep::Searching));
        assert_eq!(snapshot.movie_state(604).step, Some(LibraryStep::Waiting));
        // Radarr takes nothing by itself for a film it does not monitor.
        assert_eq!(snapshot.movie_state(605).step, None);
    }

    #[test]
    fn a_season_pack_counts_once_and_the_running_download_speaks_for_the_series() {
        let episode = |hash: &str| QueueRecord {
            download_id: Some(hash.to_uppercase()),
            ..download(None, Some(7), 1000.0, 500.0)
        };
        let running = Torrent {
            dlspeed: 2_000_000.0,
            eta: 300,
            ..torrent("downloading", 9)
        };
        let paused = torrent("pausedDL", 0);
        let mut monitored = series(7, 1396, 81189, 0, 7);
        monitored.monitored = true;
        let snapshot = Snapshot::of_sonarr(
            vec![monitored],
            &[episode("aa"), episode("aa"), episode("bb")],
            Moving {
                searching: HashMap::new(),
                torrents: HashMap::from([("aa".to_owned(), running), ("bb".to_owned(), paused)]),
            },
        );
        let state = snapshot.series_state(1396, None);
        assert_eq!(state.step, Some(LibraryStep::Downloading));
        let progress = state.progress.unwrap();
        assert_eq!(progress.bytes_per_second, Some(2_000_000));
        assert_eq!(progress.seconds_left, Some(300));
        assert_eq!(progress.sources, Some(9));
        assert_eq!(progress.episodes_total, Some(7));
    }
}
