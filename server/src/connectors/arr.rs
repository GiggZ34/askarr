//! Radarr and Sonarr clients. Both expose the same v3 API: system status, quality
//! profiles, root folders, the library, the download queue, lookup and addition
//! (docs/conception/06-connecteurs.md, sections 3 and 4).

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use serde_json::Value;
use thiserror::Error;

use super::{
    ConnectorError, MAX_ANSWER_BYTES, Service, check_status, decode_json, join, read_json, send_read,
    send_write,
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
}

/// One download in progress. `size` and `sizeleft` are bytes.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueRecord {
    pub movie_id: Option<i32>,
    pub series_id: Option<i32>,
    #[serde(default)]
    pub size: f64,
    #[serde(default)]
    pub sizeleft: f64,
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

/// Downloads listed in one call. A home queue holds a handful of entries.
const QUEUE_PAGE_SIZE: u32 = 1000;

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
}
