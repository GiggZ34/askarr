//! State of a title in Radarr and Sonarr, and the addition
//! (docs/conception/06-connecteurs.md, section 5).
//!
//! [`Library::add`] is the only code that writes to Radarr or Sonarr. It asks for a
//! [`UserAction`], which only the HTTP routes can create: nothing else can add
//! (docs/conception/02-architecture.md, "La frontière qui porte le garde-fou").

use std::{
    collections::HashMap,
    sync::Arc,
    time::{Duration, Instant},
};

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Value, json};
use thiserror::Error;
use tokio::{sync::Mutex, task::JoinSet};
use utoipa::ToSchema;

use crate::{
    catalog::{Catalog, TitleInfo},
    connectors::{
        ConnectorError, Service,
        arr::{ArrAddError, ArrClient, ArrKind, LibraryMovie, LibrarySeries, QueueRecord},
        tmdb::MediaType,
    },
    fiches::FicheSummary,
    http::UserAction,
    settings::{RadarrSettings, SettingsError, SettingsStore, SonarrSettings, secret_names},
};

/// The whole library of a service is read at most this often.
const SNAPSHOT_TTL: Duration = Duration::from_secs(60);
/// A service that did not answer is asked again after this long.
const FAILURE_TTL: Duration = Duration::from_secs(10);
const BYTES_PER_GB: i64 = 1_000_000_000;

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibraryProgress {
    /// Share of the download already received, from 0 to 100.
    pub percent: Option<u8>,
    /// Series: episodes with a file.
    pub episodes_available: Option<i32>,
    /// Series: episodes aired and monitored.
    pub episodes_total: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
pub struct LibraryState {
    pub status: LibraryStatus,
    pub progress: Option<LibraryProgress>,
}

impl LibraryState {
    fn plain(status: LibraryStatus) -> Self {
        Self {
            status,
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
}

#[async_trait]
impl LibraryReader for Library {
    async fn states(&self, titles: &[TitleRef]) -> Vec<LibraryState> {
        Library::states(self, titles).await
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

/// The service a kind of title is added to. An anime film goes to Radarr like any film.
pub fn service_for(media_type: MediaType) -> Service {
    match media_type {
        MediaType::Movie => Service::Radarr,
        MediaType::Tv => Service::Sonarr,
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct Download {
    size: f64,
    left: f64,
}

impl Download {
    fn percent(self) -> u8 {
        if self.size <= 0.0 {
            return 0;
        }
        ((self.size - self.left) / self.size * 100.0).clamp(0.0, 100.0) as u8
    }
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
}

impl Snapshot {
    fn of_radarr(movies: Vec<LibraryMovie>, queue: &[QueueRecord]) -> Self {
        Self {
            movies: movies.into_iter().map(|m| (m.tmdb_id, m)).collect(),
            downloads: downloads(queue, |record| record.movie_id),
            ..Self::default()
        }
    }

    fn of_sonarr(series: Vec<LibrarySeries>, queue: &[QueueRecord]) -> Self {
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
            downloads: downloads(queue, |record| record.series_id),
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
                progress: Some(LibraryProgress {
                    percent: Some(download.percent()),
                    episodes_available: None,
                    episodes_total: None,
                }),
            },
            None => LibraryState::plain(LibraryStatus::Wanted),
        }
    }

    fn series_state(&self, tmdb_id: i32, tvdb_id: Option<i32>) -> LibraryState {
        let position = self
            .series_by_tmdb
            .get(&tmdb_id)
            .or_else(|| tvdb_id.and_then(|id| self.series_by_tvdb.get(&id)));
        let Some(series) = position.and_then(|p| self.series.get(*p)) else {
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
        LibraryState {
            status,
            progress: Some(LibraryProgress {
                percent: download.map(|d| d.percent()),
                episodes_available: Some(files),
                episodes_total: Some(series.statistics.episode_count),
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

/// Sums the downloads of each film or series: a series may download several episodes.
fn downloads(queue: &[QueueRecord], id: impl Fn(&QueueRecord) -> Option<i32>) -> HashMap<i32, Download> {
    let mut downloads: HashMap<i32, Download> = HashMap::new();
    for record in queue {
        if let Some(id) = id(record) {
            let download = downloads.entry(id).or_default();
            download.size += record.size;
            download.left += record.sizeleft;
        }
    }
    downloads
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
}

impl Library {
    pub fn new(settings: SettingsStore, http: reqwest::Client, series_ids: Arc<dyn SeriesIds>) -> Self {
        Self {
            settings,
            http,
            series_ids,
            radarr: Mutex::new(None),
            sonarr: Mutex::new(None),
            adding: Mutex::new(()),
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
            let ttl = if current.snapshot.is_some() {
                SNAPSHOT_TTL
            } else {
                FAILURE_TTL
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
                Snapshot::of_radarr(movies, &queue)
            }
            ArrKind::Sonarr => {
                let (mut series, queue) = tokio::try_join!(client.series(), client.queue())?;
                self.complete_tmdb_ids(&mut series).await;
                Snapshot::of_sonarr(series, &queue)
            }
        }))
    }

    /// Fills in the TMDB id of the series Sonarr gives none for, all at once. The
    /// answers are kept a day, so that only the first reading asks TMDB.
    async fn complete_tmdb_ids(&self, series: &mut [LibrarySeries]) {
        let mut lookups = JoinSet::new();
        for (position, entry) in series.iter().enumerate() {
            if entry.tmdb_id > 0 || entry.tvdb_id <= 0 {
                continue;
            }
            let series_ids = self.series_ids.clone();
            let (tvdb_id, imdb_id) = (entry.tvdb_id, entry.imdb_id.clone());
            lookups.spawn(async move { (position, series_ids.tmdb_id(tvdb_id, imdb_id.as_deref()).await) });
        }
        while let Some(lookup) = lookups.join_next().await {
            if let Ok((position, Some(tmdb_id))) = lookup {
                series[position].tmdb_id = tmdb_id;
            }
        }
    }

    async fn client(&self, kind: ArrKind) -> Result<Option<ArrClient>, SettingsError> {
        let (url, secret) = match kind {
            ArrKind::Radarr => (
                self.settings.load::<RadarrSettings>().await?.url,
                secret_names::RADARR_API_KEY,
            ),
            ArrKind::Sonarr => (
                self.settings.load::<SonarrSettings>().await?.url,
                secret_names::SONARR_API_KEY,
            ),
        };
        let (Some(url), Some(key)) = (url, self.settings.secret(secret).await?) else {
            return Ok(None);
        };
        Ok(Some(ArrClient::new(self.http.clone(), kind, &url, &key)))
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
            MediaType::Tv => self.add_series(request).await,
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

    async fn add_series(&self, request: AddRequest) -> Result<Added, AddError> {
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
                "addOptions": { "monitor": "firstSeason", "searchForMissingEpisodes": true },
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

/// A name without its case, spaces and punctuation, as the names of releases are read.
fn plain(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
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
        .map(plain)
        .filter(|name| !name.is_empty())
        .collect();
    match client.find_movies(&format!("{title} {year}")).await {
        Ok(found) => found.iter().any(|film| {
            Some(i64::from(film.tmdb_id)) != tmdb_id
                && i64::from(film.year) == year
                && [Some(film.title.as_str()), film.original_title.as_deref()]
                    .into_iter()
                    .flatten()
                    .any(|name| names.contains(&plain(name)))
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
    if free < i64::from(min_gb) * BYTES_PER_GB {
        return Err(AddError::NotEnoughDiskSpace {
            free_gb: u64::try_from(free / BYTES_PER_GB).unwrap_or(0),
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
        let radarr = Snapshot::of_radarr(vec![matrix, unknown_date], &[]);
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
        );
        let state = snapshot.series_state(1396, None);
        assert_eq!(state.status, LibraryStatus::Downloading);
        assert_eq!(state.progress.unwrap().percent, Some(50));
    }

    #[test]
    fn a_download_without_a_size_is_at_zero() {
        assert_eq!(Download::default().percent(), 0);
    }
}
