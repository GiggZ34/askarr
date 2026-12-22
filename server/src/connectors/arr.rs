//! Radarr and Sonarr clients. Both expose the same v3 API: system status, quality
//! profiles, root folders, the library, the download queue, lookup and addition
//! (docs/conception/06-connecteurs.md, sections 3 and 4).

use std::time::Duration;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use reqwest::Method;
use serde_json::{Value, json};
use thiserror::Error;

use super::{
    ConnectorError, MAX_ANSWER_BYTES, Service, check_status, decode_json, join, read_json, send_once,
    send_read, send_write,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArrKind {
    Radarr,
    Sonarr,
}

impl ArrKind {
    pub fn service(self) -> Service {
        match self {
            ArrKind::Radarr => Service::Radarr,
            ArrKind::Sonarr => Service::Sonarr,
        }
    }

    fn app_name(self) -> &'static str {
        match self {
            ArrKind::Radarr => "Radarr",
            ArrKind::Sonarr => "Sonarr",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemStatus {
    pub app_name: String,
    pub version: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct QualityProfile {
    pub id: i32,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RootFolder {
    pub path: String,
    /// Bytes. Absent when the folder is not accessible.
    #[serde(default)]
    pub free_space: Option<i64>,
    #[serde(default = "default_true")]
    pub accessible: bool,
}

fn default_true() -> bool {
    true
}

/// A film of the Radarr library.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryMovie {
    pub id: i32,
    pub tmdb_id: i32,
    #[serde(default)]
    pub has_file: bool,
    /// Name in Radarr, in its own language.
    #[serde(default)]
    pub title: String,
    pub year: Option<i32>,
    /// When the film entered Radarr, such as `2024-05-01T18:30:00Z`.
    pub added: Option<String>,
    /// Radarr looks for a download of it by itself.
    #[serde(default = "default_true")]
    pub monitored: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesStatistics {
    /// Episodes with a file.
    #[serde(default)]
    pub episode_file_count: i32,
    /// Aired episodes that are monitored.
    #[serde(default)]
    pub episode_count: i32,
}

/// One season of a series, with its own counts.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesSeason {
    #[serde(default)]
    pub season_number: i32,
    /// Sonarr takes the episodes of this season as they come.
    #[serde(default)]
    pub monitored: bool,
    #[serde(default)]
    pub statistics: SeriesStatistics,
}

/// A series of the Sonarr library. Sonarr identifies series by TVDB; `tmdb_id` is 0
/// when it does not know it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibrarySeries {
    pub id: i32,
    #[serde(default)]
    pub tvdb_id: i32,
    #[serde(default)]
    pub tmdb_id: i32,
    #[serde(default)]
    pub statistics: SeriesStatistics,
    /// Name in Sonarr, in its own language.
    #[serde(default)]
    pub title: String,
    pub year: Option<i32>,
    /// When the series entered Sonarr, such as `2024-05-01T18:30:00Z`.
    pub added: Option<String>,
    pub imdb_id: Option<String>,
    /// Sonarr looks for the downloads of it by itself.
    #[serde(default = "default_true")]
    pub monitored: bool,
    #[serde(default)]
    pub seasons: Vec<SeriesSeason>,
}

/// One episode of a series, as Sonarr knows it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeriesEpisode {
    pub id: i32,
    #[serde(default)]
    pub episode_number: i32,
    /// The day it aired, such as `2014-01-03`. Sonarr numbers episodes as TVDB does.
    pub air_date: Option<String>,
    #[serde(default)]
    pub has_file: bool,
    /// Sonarr takes it when a release comes.
    #[serde(default)]
    pub monitored: bool,
}

/// One download in progress. `size` and `sizeleft` are bytes.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueRecord {
    pub movie_id: Option<i32>,
    pub series_id: Option<i32>,
    /// Sonarr: the episode the download is for. A season pack is listed once per episode.
    pub episode_id: Option<i32>,
    #[serde(default)]
    pub size: f64,
    #[serde(default)]
    pub sizeleft: f64,
    /// Where the download client is with it: `queued`, `paused`, `downloading`,
    /// `completed`, `warning`, `failed`, `delay`.
    pub status: Option<String>,
    /// Where the service is with it: `downloading`, `importPending`, `importing`,
    /// `imported`, `importBlocked`, `failedPending`, `failed`.
    pub tracked_download_state: Option<String>,
    /// `ok`, or `warning` or `error` when something needs a look.
    pub tracked_download_status: Option<String>,
    /// The download in its client: for a torrent, its hash in upper case.
    pub download_id: Option<String>,
    /// Time left as the service estimates it: `hh:mm:ss`, or `d.hh:mm:ss`.
    pub timeleft: Option<String>,
}

/// A download the service took from an indexer, as its history keeps it.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Grab {
    pub movie_id: Option<i32>,
    pub series_id: Option<i32>,
    /// The download in its client: for a torrent, its hash in upper case.
    pub download_id: Option<String>,
    /// When it was taken, such as `2024-05-01T18:30:00Z`.
    pub date: Option<String>,
    /// `grabbed` for a download taken; the history holds other events too.
    pub event_type: Option<String>,
    #[serde(default)]
    pub data: GrabData,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct GrabData {
    pub indexer: Option<String>,
}

impl Grab {
    /// The name of the indexer, without the ` (Prowlarr)` that Prowlarr adds to the
    /// indexers it gives the service.
    pub fn indexer(&self) -> Option<String> {
        let name = self.data.indexer.as_deref()?.trim();
        let name = name.strip_suffix("(Prowlarr)").map_or(name, str::trim_end);
        (!name.is_empty()).then(|| name.to_owned())
    }
}

#[derive(Debug, Deserialize)]
struct GrabPage {
    #[serde(default)]
    records: Vec<Grab>,
}

/// Something the service was asked to do, done or not.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Command {
    #[serde(default)]
    pub name: String,
    /// `queued`, `started`, `completed`, `failed`…
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub body: CommandBody,
    /// What the service says it is doing, in its own words.
    pub message: Option<String>,
}

/// What a command is about. A search names the films or the series it looks for.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandBody {
    #[serde(default)]
    pub movie_ids: Vec<i32>,
    pub series_id: Option<i32>,
}

impl Command {
    /// Sonarr is reading a series it was given, or about to: what it monitors of it is
    /// only settled once this ends.
    pub fn is_running_refresh(&self) -> bool {
        self.name == "RefreshSeries" && matches!(self.status.as_str(), "queued" | "started")
    }

    /// A search for a download that is waiting its turn or running.
    pub fn is_running_search(&self) -> bool {
        self.name.contains("Search") && matches!(self.status.as_str(), "queued" | "started")
    }

    /// The season and the episode Sonarr is asking the indexers for now. Sonarr only
    /// says it in its message, such as `Searching indexers for [Black Clover : S01E106
    /// (106)]. 4 active indexers`: read there, and unknown when the words differ.
    pub fn episode_searched(&self) -> Option<(i32, i32)> {
        let (_, place) = self.message.as_deref()?.rsplit_once(" : S")?;
        let (season, rest) = place.split_once('E')?;
        let episode: String = rest.chars().take_while(char::is_ascii_digit).collect();
        Some((season.parse().ok()?, episode.parse().ok()?))
    }
}

/// A film as Radarr's search by name gives it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundMovie {
    #[serde(default)]
    pub tmdb_id: i32,
    #[serde(default)]
    pub title: String,
    pub original_title: Option<String>,
    #[serde(default)]
    pub year: i32,
}

/// One release Radarr found for a film of its library, with what Radarr thinks of it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FilmRelease {
    pub guid: String,
    pub indexer_id: i32,
    #[serde(default)]
    pub title: String,
    /// The film the indexer says this is. Absent or 0: the indexer does not say.
    pub tmdb_id: Option<i64>,
    /// The same, as the number of an IMDb id.
    pub imdb_id: Option<i64>,
    /// Radarr would not download it by itself: quality, size, too few sources.
    #[serde(default)]
    pub rejected: bool,
}

#[derive(Debug, Deserialize)]
struct QueuePage {
    #[serde(default)]
    records: Vec<QueueRecord>,
}

#[derive(Debug, Deserialize)]
struct Created {
    id: i32,
}

/// One entry of the validation errors Radarr and Sonarr answer with a `400`.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ValidationFailure {
    error_code: Option<String>,
}

#[derive(Debug, Error)]
pub enum ArrAddError {
    #[error("already in the library")]
    AlreadyExists,
    /// The quality profile or the root folder sent is not one the service knows.
    #[error("the service refused the addition ({0})")]
    Rejected(String),
    #[error(transparent)]
    Connector(#[from] ConnectorError),
}

/// Downloads read from the history in one call: the latest ones.
const GRABS_LISTED: u32 = 1000;
/// The event of the history that is a download taken, as the services number it.
const GRABBED: u32 = 1;

/// How long Radarr may take to ask every indexer for the releases of a film.
const RELEASES_TIMEOUT: Duration = Duration::from_secs(60);

/// Downloads listed in one call. A home queue holds a handful of entries.
const QUEUE_PAGE_SIZE: u32 = 1000;

/// Name of the custom format Askarr keeps in Radarr for the size limit.
pub const SIZE_LIMIT_FORMAT: &str = "Askarr size limit";
/// Score of that format in every quality profile: a release carrying it falls below
/// the profile's minimum and is refused.
const REFUSED_SCORE: i64 = -10_000;
/// Upper bound of the size rule, in GB. No file is that large.
const SIZE_RULE_CEILING_GB: f64 = 10_000.0;
/// Sonarr refuses a maximum too close to a quality's minimum size; a quality whose
/// minimum is nearer than this to the limit is left as it is. MB per minute.
const DEFINITION_MARGIN: f64 = 2.0;

/// Keeps the downloads taken, the newest first. The dates are written so that their
/// text sorts as they do.
fn newest_first(mut grabs: Vec<Grab>) -> Vec<Grab> {
    grabs.retain(|grab| grab.event_type.as_deref().is_none_or(|event| event == "grabbed"));
    grabs.sort_by(|a, b| b.date.cmp(&a.date));
    grabs
}

/// Sonarr counts sizes in MB per minute of episode.
fn mb_per_minute(gb_per_hour: f64) -> f64 {
    (gb_per_hour * 1024.0 / 60.0 * 10.0).round() / 10.0
}

/// Writes the size into a custom format rule of Radarr: it then matches every release
/// above `limit_gb`. False when the rule has no minimum size to set.
fn set_size_rule(rule: &mut Value, limit_gb: f64) -> bool {
    let Some(fields) = rule["fields"].as_array_mut() else {
        return false;
    };
    let mut found = false;
    for field in fields {
        if field["name"] == "min" {
            field["value"] = json!(limit_gb);
            found = true;
        } else if field["name"] == "max" {
            field["value"] = json!(SIZE_RULE_CEILING_GB);
        }
    }
    found
}

/// Gives the format the refusing score in a quality profile. True when the profile
/// changed and has to be sent back.
fn refuse_format(profile: &mut Value, format_id: i64) -> bool {
    let Some(items) = profile["formatItems"].as_array_mut() else {
        return false;
    };
    match items.iter_mut().find(|item| item["format"] == format_id) {
        Some(item) if item["score"] == REFUSED_SCORE => false,
        Some(item) => {
            item["score"] = json!(REFUSED_SCORE);
            true
        }
        None => {
            items.push(json!({ "format": format_id, "name": SIZE_LIMIT_FORMAT, "score": REFUSED_SCORE }));
            true
        }
    }
}

/// Applies a limit, in MB per minute, to Sonarr's quality definitions: each quality
/// that fits under it gets it as its maximum. A quality that carried the previous limit
/// and does not get the new one loses its maximum. Returns the definitions to send
/// back, changed.
fn cap_definitions(definitions: Vec<Value>, limit: Option<f64>, previous: Option<f64>) -> Vec<Value> {
    let mut changed = Vec::new();
    for mut definition in definitions {
        let min = definition["minSize"].as_f64().unwrap_or(0.0);
        let max = definition["maxSize"].as_f64();
        let wanted = match limit {
            Some(limit) if min < limit - DEFINITION_MARGIN => Some(limit),
            _ if same_size(max, previous) => None,
            _ => continue,
        };
        if same_size(max, wanted) {
            continue;
        }
        definition["maxSize"] = json!(wanted);
        definition["preferredSize"] = json!(wanted.map(|limit| limit - 1.0));
        changed.push(definition);
    }
    changed
}

fn same_size(a: Option<f64>, b: Option<f64>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if (a - b).abs() < 0.05)
}

#[derive(Clone)]
pub struct ArrClient {
    http: reqwest::Client,
    kind: ArrKind,
    base_url: String,
    api_key: String,
}

impl ArrClient {
    pub fn new(http: reqwest::Client, kind: ArrKind, base_url: &str, api_key: &str) -> Self {
        Self {
            http,
            kind,
            base_url: base_url.to_owned(),
            api_key: api_key.trim().to_owned(),
        }
    }

    async fn get<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T, ConnectorError> {
        let url = join(&self.base_url, &format!("/api/v3{path}"));
        let response = send_read(self.kind.service(), path, || {
            self.http.get(&url).header("X-Api-Key", &self.api_key)
        })
        .await?;
        read_json(self.kind.service(), response).await
    }

    /// Sends a change and checks that the service took it. Never retried.
    async fn write(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<reqwest::Response, ConnectorError> {
        let service = self.kind.service();
        let mut request = self
            .http
            .request(method, join(&self.base_url, &format!("/api/v3{path}")))
            .header("X-Api-Key", &self.api_key);
        if let Some(body) = body {
            request = request.json(body);
        }
        check_status(service, send_write(service, path, request).await?)
    }

    fn invalid(&self, detail: &str) -> ConnectorError {
        ConnectorError::InvalidResponse {
            service: self.kind.service(),
            detail: detail.to_owned(),
        }
    }

    /// Sets, changes or removes the largest file Radarr may download for a film.
    ///
    /// Radarr has no such setting. The limit is a custom format that matches every
    /// release above the size, with a score so low in every quality profile that the
    /// release is refused. It holds for every film of Radarr, however it was added.
    pub async fn set_movie_size_limit(&self, limit_gb: Option<f64>) -> Result<(), ConnectorError> {
        let formats: Vec<Value> = self.get("/customformat").await?;
        let existing = formats
            .iter()
            .find(|format| format["name"] == SIZE_LIMIT_FORMAT)
            .and_then(|format| format["id"].as_i64());
        let Some(limit_gb) = limit_gb else {
            if let Some(id) = existing {
                self.write(Method::DELETE, &format!("/customformat/{id}"), None)
                    .await?;
            }
            return Ok(());
        };

        // The rule is taken from Radarr's own list, so it has the shape this version
        // of Radarr expects.
        let rules: Vec<Value> = self.get("/customformat/schema").await?;
        let mut rule = rules
            .into_iter()
            .find(|rule| rule["implementation"] == "SizeSpecification")
            .ok_or_else(|| self.invalid("no size rule among the custom format rules"))?;
        if !set_size_rule(&mut rule, limit_gb) {
            return Err(self.invalid("the size rule has no minimum size"));
        }
        rule["name"] = json!("Size");
        rule["negate"] = json!(false);
        rule["required"] = json!(true);
        let mut format = json!({
            "name": SIZE_LIMIT_FORMAT,
            "includeCustomFormatWhenRenaming": false,
            "specifications": [rule],
        });
        let format_id = match existing {
            Some(id) => {
                format["id"] = json!(id);
                self.write(Method::PUT, &format!("/customformat/{id}"), Some(&format))
                    .await?;
                id
            }
            None => {
                let response = self.write(Method::POST, "/customformat", Some(&format)).await?;
                let created: Created = decode_json(response, MAX_ANSWER_BYTES)
                    .await
                    .map_err(|_| self.invalid("no id in the answer to the new custom format"))?;
                i64::from(created.id)
            }
        };

        let profiles: Vec<Value> = self.get("/qualityprofile").await?;
        for mut profile in profiles {
            if !refuse_format(&mut profile, format_id) {
                continue;
            }
            let id = profile["id"]
                .as_i64()
                .ok_or_else(|| self.invalid("a quality profile without id"))?;
            self.write(Method::PUT, &format!("/qualityprofile/{id}"), Some(&profile))
                .await?;
        }
        Ok(())
    }

    /// Sets, changes or removes the largest size Sonarr may download for one hour of
    /// episode.
    ///
    /// Sonarr counts sizes by the minute, per quality, and applies them to a whole
    /// season as well. The limit becomes the maximum of every quality that fits under
    /// it; `previous_gb` is the limit set before, whose maximums are lifted where the
    /// new one does not replace them. It holds for every series of Sonarr.
    pub async fn set_size_per_hour_limit(
        &self,
        limit_gb: Option<f64>,
        previous_gb: Option<f64>,
    ) -> Result<(), ConnectorError> {
        let definitions: Vec<Value> = self.get("/qualitydefinition").await?;
        let changed = cap_definitions(
            definitions,
            limit_gb.map(mb_per_minute),
            previous_gb.map(mb_per_minute),
        );
        // One quality at a time: Sonarr applies that at once, whereas it only applies
        // its update of the whole list some seconds after having answered.
        for definition in changed {
            let id = definition["id"]
                .as_i64()
                .ok_or_else(|| self.invalid("a quality definition without id"))?;
            self.write(
                Method::PUT,
                &format!("/qualitydefinition/{id}"),
                Some(&definition),
            )
            .await?;
        }
        Ok(())
    }

    /// Checks the address and the key, and that the service is the expected one.
    pub async fn status(&self) -> Result<SystemStatus, ConnectorError> {
        let status: SystemStatus = self.get("/system/status").await?;
        if !status.app_name.eq_ignore_ascii_case(self.kind.app_name()) {
            return Err(ConnectorError::WrongService {
                service: self.kind.service(),
                found: status.app_name,
            });
        }
        Ok(status)
    }

    pub async fn quality_profiles(&self) -> Result<Vec<QualityProfile>, ConnectorError> {
        self.get("/qualityprofile").await
    }

    pub async fn root_folders(&self) -> Result<Vec<RootFolder>, ConnectorError> {
        self.get("/rootfolder").await
    }

    /// Every film of the Radarr library.
    pub async fn movies(&self) -> Result<Vec<LibraryMovie>, ConnectorError> {
        self.get("/movie").await
    }

    /// The film with this TMDB id, read without any cache. Empty when absent.
    pub async fn movies_by_tmdb(&self, tmdb_id: i32) -> Result<Vec<LibraryMovie>, ConnectorError> {
        self.get(&format!("/movie?tmdbId={tmdb_id}")).await
    }

    /// Radarr's own record of a film, the base of the addition body.
    pub async fn lookup_movie(&self, tmdb_id: i32) -> Result<Value, ConnectorError> {
        self.get(&format!("/movie/lookup/tmdb?tmdbId={tmdb_id}")).await
    }

    /// The films Radarr finds for these words: a name, with a year or not.
    pub async fn find_movies(&self, words: &str) -> Result<Vec<FoundMovie>, ConnectorError> {
        let path = "/movie/lookup";
        let url = join(&self.base_url, &format!("/api/v3{path}"));
        let response = send_read(self.kind.service(), path, || {
            self.http
                .get(&url)
                .header("X-Api-Key", &self.api_key)
                .query(&[("term", words)])
        })
        .await?;
        read_json(self.kind.service(), response).await
    }

    /// What the indexers have for a film of the library, in the order Radarr prefers.
    /// Radarr asks every indexer: sent once, and given the time that takes.
    pub async fn film_releases(&self, movie_id: i32) -> Result<Vec<FilmRelease>, ConnectorError> {
        let service = self.kind.service();
        let path = "/release";
        let request = self
            .http
            .get(join(&self.base_url, &format!("/api/v3{path}")))
            .header("X-Api-Key", &self.api_key)
            .query(&[("movieId", movie_id)]);
        let response = check_status(
            service,
            send_once(service, path, request, RELEASES_TIMEOUT).await?,
        )?;
        read_json(service, response).await
    }

    /// Has Radarr download one of the releases it just listed.
    pub async fn download(&self, release: &FilmRelease) -> Result<(), ConnectorError> {
        let body = json!({ "guid": release.guid, "indexerId": release.indexer_id });
        self.write(Method::POST, "/release", Some(&body)).await?;
        Ok(())
    }

    /// Takes a film out of Radarr. Nothing was downloaded for it yet.
    pub async fn remove_movie(&self, movie_id: i32) -> Result<(), ConnectorError> {
        self.write(Method::DELETE, &format!("/movie/{movie_id}"), None)
            .await?;
        Ok(())
    }

    /// Takes a series out of Sonarr, without touching its files.
    pub async fn remove_series(&self, series_id: i32) -> Result<(), ConnectorError> {
        self.write(
            Method::DELETE,
            &format!("/series/{series_id}?deleteFiles=false"),
            None,
        )
        .await?;
        Ok(())
    }

    /// Monitors one season of a series, so that Sonarr takes its episodes as they air.
    /// False when Sonarr does not know that season yet.
    pub async fn monitor_season(&self, series_id: i32, season: i32) -> Result<bool, ConnectorError> {
        let mut series: Value = self.get(&format!("/series/{series_id}")).await?;
        // The series itself is left as it is: one paused in Sonarr stays paused.
        let Some(seasons) = series.get_mut("seasons").and_then(Value::as_array_mut) else {
            return Err(self.invalid("a series without seasons"));
        };
        let Some(found) = seasons
            .iter_mut()
            .find(|known| known.get("seasonNumber").and_then(Value::as_i64) == Some(i64::from(season)))
        else {
            return Ok(false);
        };
        found["monitored"] = json!(true);
        self.write(Method::PUT, &format!("/series/{series_id}"), Some(&series))
            .await?;
        Ok(true)
    }

    /// The episodes of one season of a series Sonarr holds. Empty while Sonarr is still
    /// reading the series it was just given.
    pub async fn episodes(&self, series_id: i32, season: i32) -> Result<Vec<SeriesEpisode>, ConnectorError> {
        self.get(&format!("/episode?seriesId={series_id}&seasonNumber={season}"))
            .await
    }

    /// Monitors episodes, so that Sonarr takes them when a release comes.
    pub async fn monitor_episodes(&self, episode_ids: &[i32]) -> Result<(), ConnectorError> {
        let body = json!({ "episodeIds": episode_ids, "monitored": true });
        self.write(Method::PUT, "/episode/monitor", Some(&body)).await?;
        Ok(())
    }

    /// Asks Sonarr to look for these episodes at the indexers now.
    pub async fn search_episodes(&self, episode_ids: &[i32]) -> Result<(), ConnectorError> {
        let body = json!({ "name": "EpisodeSearch", "episodeIds": episode_ids });
        self.write(Method::POST, "/command", Some(&body)).await?;
        Ok(())
    }

    /// Asks Sonarr to look for a whole season at the indexers now.
    pub async fn search_season(&self, series_id: i32, season: i32) -> Result<(), ConnectorError> {
        let body = json!({ "name": "SeasonSearch", "seriesId": series_id, "seasonNumber": season });
        self.write(Method::POST, "/command", Some(&body)).await?;
        Ok(())
    }

    /// Every series of the Sonarr library.
    pub async fn series(&self) -> Result<Vec<LibrarySeries>, ConnectorError> {
        self.get("/series").await
    }

    /// The series with this TVDB id, read without any cache. Empty when absent.
    pub async fn series_by_tvdb(&self, tvdb_id: i32) -> Result<Vec<LibrarySeries>, ConnectorError> {
        self.get(&format!("/series?tvdbId={tvdb_id}")).await
    }

    /// Sonarr's own records for a term such as `tmdb:30991` or `tvdb:76885`. Each one
    /// carries its TVDB id and is the base of the addition body.
    pub async fn lookup_series(&self, term: &str) -> Result<Vec<Value>, ConnectorError> {
        self.get(&format!("/series/lookup?term={term}")).await
    }

    pub async fn queue(&self) -> Result<Vec<QueueRecord>, ConnectorError> {
        let page: QueuePage = self
            .get(&format!("/queue?page=1&pageSize={QUEUE_PAGE_SIZE}"))
            .await?;
        Ok(page.records)
    }

    /// The downloads the service took lately, the newest first.
    pub async fn grabs(&self) -> Result<Vec<Grab>, ConnectorError> {
        let page: GrabPage = self
            .get(&format!(
                "/history?page=1&pageSize={GRABS_LISTED}&eventType={GRABBED}&sortKey=date&sortDirection=descending"
            ))
            .await?;
        Ok(newest_first(page.records))
    }

    /// The downloads the service took for one of its films or series, the newest first.
    pub async fn grabs_of(&self, id: i32) -> Result<Vec<Grab>, ConnectorError> {
        let path = match self.kind {
            ArrKind::Radarr => format!("/history/movie?movieId={id}&eventType={GRABBED}"),
            ArrKind::Sonarr => format!("/history/series?seriesId={id}&eventType={GRABBED}"),
        };
        Ok(newest_first(self.get(&path).await?))
    }

    /// What the service was asked to do lately, and is doing now.
    pub async fn commands(&self) -> Result<Vec<Command>, ConnectorError> {
        self.get("/command").await
    }

    /// Adds a film (`/movie`) or a series (`/series`) and returns its id in the service.
    /// Sent once: an addition is never retried.
    pub async fn add(&self, body: &Value) -> Result<i32, ArrAddError> {
        let service = self.kind.service();
        let path = match self.kind {
            ArrKind::Radarr => "/movie",
            ArrKind::Sonarr => "/series",
        };
        let request = self
            .http
            .post(join(&self.base_url, &format!("/api/v3{path}")))
            .header("X-Api-Key", &self.api_key)
            .json(body);
        let response = send_write(service, path, request).await?;
        if response.status() == reqwest::StatusCode::BAD_REQUEST {
            let failures: Vec<ValidationFailure> =
                decode_json(response, MAX_ANSWER_BYTES).await.unwrap_or_default();
            let codes: Vec<String> = failures.into_iter().filter_map(|f| f.error_code).collect();
            return Err(
                if codes
                    .iter()
                    .any(|c| c == "MovieExistsValidator" || c == "SeriesExistsValidator")
                {
                    ArrAddError::AlreadyExists
                } else {
                    ArrAddError::Rejected(codes.join(", "))
                },
            );
        }
        let created: Created = decode_json(check_status(service, response)?, MAX_ANSWER_BYTES)
            .await
            .map_err(|_| ConnectorError::InvalidResponse {
                service,
                detail: "no id in the answer to the addition".into(),
            })?;
        Ok(created.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_indexer_is_named_without_what_prowlarr_adds() {
        let from = |name: Option<&str>| Grab {
            data: GrabData {
                indexer: name.map(str::to_owned),
            },
            ..Grab::default()
        };
        assert_eq!(from(Some("C411 (Prowlarr)")).indexer().as_deref(), Some("C411"));
        assert_eq!(
            from(Some("YggReborn (API) (Prowlarr)")).indexer().as_deref(),
            Some("YggReborn (API)")
        );
        assert_eq!(from(Some("Nyaa")).indexer().as_deref(), Some("Nyaa"));
        assert_eq!(from(Some("  ")).indexer(), None);
        assert_eq!(from(None).indexer(), None);
    }

    #[test]
    fn the_downloads_taken_are_kept_the_newest_first() {
        let event = |kind: &str, date: &str| Grab {
            event_type: Some(kind.into()),
            date: Some(date.into()),
            ..Grab::default()
        };
        let kept = newest_first(vec![
            event("grabbed", "2026-12-05T20:24:00Z"),
            event("downloadFolderImported", "2026-12-06T13:20:00Z"),
            event("grabbed", "2026-12-06T12:58:00Z"),
        ]);
        let dates: Vec<&str> = kept.iter().filter_map(|grab| grab.date.as_deref()).collect();
        assert_eq!(dates, ["2026-12-06T12:58:00Z", "2026-12-05T20:24:00Z"]);
    }

    #[test]
    fn the_episode_searched_is_read_in_what_sonarr_says() {
        let saying = |message: &str| Command {
            name: "MissingEpisodeSearch".into(),
            status: "started".into(),
            body: CommandBody::default(),
            message: Some(message.into()),
        };
        let at = |message: &str| saying(message).episode_searched();
        assert_eq!(
            at("Searching indexers for [Black Clover : S01E106 (106)]. 4 active indexers"),
            Some((1, 106))
        );
        assert_eq!(
            at("Searching indexers for [Re:Zero : Starting Life : S02E07]. 2 active indexers"),
            Some((2, 7))
        );
        // A whole season, a film, or words that changed: nothing is known.
        assert_eq!(
            at("Searching indexers for [Black Clover : S01]. 4 active indexers"),
            None
        );
        assert_eq!(
            at("Searching indexers for [The Matrix (1999)]. 4 active indexers"),
            None
        );
        assert_eq!(at("Completed"), None);
    }
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{header, method, path},
    };

    async fn radarr() -> (MockServer, ArrClient) {
        let server = MockServer::start().await;
        let client = ArrClient::new(reqwest::Client::new(), ArrKind::Radarr, &server.uri(), "key");
        (server, client)
    }

    #[tokio::test]
    async fn status_sends_api_key_and_reads_version() {
        let (server, client) = radarr().await;
        Mock::given(method("GET"))
            .and(path("/api/v3/system/status"))
            .and(header("x-api-key", "key"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({ "appName": "Radarr", "version": "7.0.3.10918" })),
            )
            .mount(&server)
            .await;
        assert_eq!(client.status().await.unwrap().version, "7.0.3.10918");
    }

    #[tokio::test]
    async fn sonarr_address_in_radarr_settings_is_detected() {
        let (server, client) = radarr().await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({ "appName": "Sonarr", "version": "4.0.20" })),
            )
            .mount(&server)
            .await;
        assert_eq!(client.status().await.unwrap_err().code(), "radarr_wrong_service");
    }

    #[tokio::test]
    async fn bad_key_is_unauthorized() {
        let (server, client) = radarr().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;
        assert_eq!(client.status().await.unwrap_err().code(), "radarr_unauthorized");
    }

    #[tokio::test]
    async fn html_answer_is_an_invalid_response() {
        let (server, client) = radarr().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string("<html>login</html>"))
            .mount(&server)
            .await;
        assert_eq!(
            client.status().await.unwrap_err().code(),
            "radarr_invalid_response"
        );
    }

    #[tokio::test]
    async fn redirect_is_not_followed() {
        let (server, _) = radarr().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(302).insert_header("location", "http://elsewhere/"))
            .mount(&server)
            .await;
        let client = ArrClient::new(
            crate::connectors::http_client().unwrap(),
            ArrKind::Radarr,
            &server.uri(),
            "key",
        );
        assert_eq!(
            client.status().await.unwrap_err().code(),
            "radarr_invalid_response"
        );
    }

    #[tokio::test]
    async fn unreachable_service() {
        // Nothing listens on port 9 of localhost.
        let client = ArrClient::new(reqwest::Client::new(), ArrKind::Sonarr, "http://127.0.0.1:9", "k");
        assert_eq!(client.status().await.unwrap_err().code(), "sonarr_unreachable");
    }

    #[tokio::test]
    async fn profiles_and_folders() {
        let (server, client) = radarr().await;
        Mock::given(method("GET"))
            .and(path("/api/v3/qualityprofile"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
                { "id": 4, "name": "HD-1080p", "cutoff": 7, "items": [] }
            ])))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/api/v3/rootfolder"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
                { "id": 1, "path": "/data/media/movies", "accessible": true, "freeSpace": 530000000000i64 }
            ])))
            .mount(&server)
            .await;
        let profiles = client.quality_profiles().await.unwrap();
        assert_eq!(profiles[0].name, "HD-1080p");
        let folders = client.root_folders().await.unwrap();
        assert_eq!(folders[0].free_space, Some(530_000_000_000));
    }

    #[test]
    fn a_size_rule_matches_what_is_above_the_limit() {
        let mut rule = json!({ "implementation": "SizeSpecification", "fields": [
            { "name": "min", "value": 0 }, { "name": "max", "value": 100 }
        ] });
        assert!(set_size_rule(&mut rule, 4.0));
        assert_eq!(rule["fields"][0]["value"], 4.0);
        assert_eq!(rule["fields"][1]["value"], SIZE_RULE_CEILING_GB);
        assert!(!set_size_rule(&mut json!({ "fields": [] }), 4.0));
    }

    #[test]
    fn a_profile_refuses_the_format_once() {
        let mut profile = json!({ "id": 4, "formatItems": [{ "format": 9, "name": "x", "score": 0 }] });
        assert!(refuse_format(&mut profile, 9));
        assert_eq!(profile["formatItems"][0]["score"], REFUSED_SCORE);
        assert!(!refuse_format(&mut profile, 9));
        // A profile that does not list the format yet gets it.
        let mut bare = json!({ "id": 5, "formatItems": [] });
        assert!(refuse_format(&mut bare, 9));
        assert_eq!(bare["formatItems"][0]["format"], 9);
    }

    #[test]
    fn a_limit_caps_the_qualities_that_fit_under_it() {
        let web = json!({ "id": 1, "minSize": 4.0, "preferredSize": 95.0, "maxSize": 130.0 });
        let remux = json!({ "id": 2, "minSize": 35.0, "preferredSize": 95.0, "maxSize": null });
        let fresh = || vec![web.clone(), remux.clone()];
        // 1.5 GB an hour is 25.6 MB a minute.
        let limit = mb_per_minute(1.5);
        assert_eq!(limit, 25.6);

        // The remux starts above the limit: it is not sent back.
        let capped = cap_definitions(fresh(), Some(limit), None);
        assert_eq!(capped.len(), 1);
        assert_eq!(capped[0]["id"], 1);
        assert_eq!(capped[0]["maxSize"], 25.6);
        assert_eq!(capped[0]["preferredSize"], 24.6);
        // The same limit again changes nothing.
        let state = vec![capped[0].clone(), remux.clone()];
        assert!(cap_definitions(state.clone(), Some(limit), Some(limit)).is_empty());

        // Removing the limit lifts the maximums it had set, and only those.
        let lifted = cap_definitions(state, None, Some(limit));
        assert_eq!(lifted.len(), 1);
        assert_eq!(lifted[0]["maxSize"], Value::Null);
        assert_eq!(lifted[0]["preferredSize"], Value::Null);
        assert!(cap_definitions(fresh(), None, Some(limit)).is_empty());

        // A higher limit reaches the quality the lower one left out.
        let raised = cap_definitions(fresh(), Some(mb_per_minute(3.0)), None);
        assert_eq!(raised.len(), 2);
        assert_eq!(raised[1]["maxSize"], 51.2);
    }
}
