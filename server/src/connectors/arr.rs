//! Radarr and Sonarr clients. Both expose the same v3 API for what step 1 needs:
//! system status, quality profiles and root folders
//! (docs/conception/06-connecteurs.md, sections 3 and 4).

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::{ConnectorError, Service, join, read_json, send_read};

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
