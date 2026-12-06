//! Prowlarr client: what the indexers have for a title, with the number of people
//! sharing each release (docs/conception/06-connecteurs.md, section 6 bis).

use std::time::Duration;

use serde::Deserialize;

use super::{ConnectorError, Service, check_status, join, read_json, send_read, send_write};

/// A search asks every indexer: it may take a while, and is never asked twice.
const SEARCH_TIMEOUT: Duration = Duration::from_secs(40);

/// Prowlarr's categories for films and for series, with all that is under them.
pub const MOVIES: u32 = 2000;
pub const SERIES: u32 = 5000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchKind {
    /// By words, on every indexer.
    Text,
    /// A film by its TMDB id, on the indexers that know ids.
    MovieId,
    /// A series by its TMDB id, on the indexers that know ids.
    SeriesId,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemStatus {
    pub app_name: String,
    pub version: String,
}

/// One release an indexer offers.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    #[serde(default)]
    pub title: String,
    /// Bytes.
    #[serde(default)]
    pub size: f64,
    /// People who have the whole of it. Absent for what is not a torrent.
    pub seeders: Option<i64>,
    pub leechers: Option<i64>,
    pub indexer: Option<String>,
    pub guid: Option<String>,
    /// The film the indexer says this is. Absent or 0: the indexer does not say.
    pub tmdb_id: Option<i64>,
    /// The same, as the number of an IMDb id.
    pub imdb_id: Option<i64>,
}

#[derive(Clone)]
pub struct ProwlarrClient {
    http: reqwest::Client,
    base_url: String,
    api_key: String,
}

impl ProwlarrClient {
    pub fn new(http: reqwest::Client, base_url: &str, api_key: &str) -> Self {
        Self {
            http,
            base_url: base_url.to_owned(),
            api_key: api_key.trim().to_owned(),
        }
    }

    /// Checks the address and the key, and that the service is Prowlarr.
    pub async fn status(&self) -> Result<SystemStatus, ConnectorError> {
        let path = "/system/status";
        let url = join(&self.base_url, &format!("/api/v1{path}"));
        let response = send_read(Service::Prowlarr, path, || {
            self.http.get(&url).header("X-Api-Key", &self.api_key)
        })
        .await?;
        let status: SystemStatus = read_json(Service::Prowlarr, response).await?;
        if !status.app_name.eq_ignore_ascii_case("Prowlarr") {
            return Err(ConnectorError::WrongService {
                service: Service::Prowlarr,
                found: status.app_name,
            });
        }
        Ok(status)
    }

    /// What the indexers offer for these words, or for this TMDB id, in a category.
    pub async fn search(
        &self,
        query: &str,
        kind: SearchKind,
        category: u32,
    ) -> Result<Vec<Release>, ConnectorError> {
        let path = "/search";
        let kind = match kind {
            SearchKind::Text => "search",
            SearchKind::MovieId => "movie",
            SearchKind::SeriesId => "tvsearch",
        };
        let category = category.to_string();
        let request = self
            .http
            .get(join(&self.base_url, &format!("/api/v1{path}")))
            .header("X-Api-Key", &self.api_key)
            .query(&[("query", query), ("type", kind), ("categories", &category)])
            .timeout(SEARCH_TIMEOUT);
        // Sent once, like a write: asking every indexer twice would be unkind to them.
        let response = check_status(
            Service::Prowlarr,
            send_write(Service::Prowlarr, path, request).await?,
        )?;
        read_json(Service::Prowlarr, response).await
    }
}

/// The search by TMDB id, as Prowlarr writes it.
pub fn tmdb_query(tmdb_id: i32) -> String {
    format!("{{TmdbId:{tmdb_id}}}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{header, method, path, query_param},
    };

    #[tokio::test]
    async fn a_search_sends_the_key_the_words_and_the_category() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/v1/search"))
            .and(header("x-api-key", "key"))
            .and(query_param("query", "Matrix 1999"))
            .and(query_param("type", "search"))
            .and(query_param("categories", "2000"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!([
                { "title": "Matrix.1999.MULTI.1080p", "size": 4_500_000_000i64, "seeders": 294, "leechers": 12, "indexer": "C411", "guid": "g1" },
                { "title": "Usenet.Thing", "size": 1, "indexer": "N" }
            ])))
            .mount(&server)
            .await;
        let client = ProwlarrClient::new(reqwest::Client::new(), &server.uri(), "key");
        let found = client
            .search("Matrix 1999", SearchKind::Text, MOVIES)
            .await
            .unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].seeders, Some(294));
        assert_eq!(found[1].seeders, None);
    }

    #[tokio::test]
    async fn another_service_at_the_address_is_detected() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(serde_json::json!({ "appName": "Radarr", "version": "7.0.3" })),
            )
            .mount(&server)
            .await;
        let client = ProwlarrClient::new(reqwest::Client::new(), &server.uri(), "key");
        assert_eq!(
            client.status().await.unwrap_err().code(),
            "prowlarr_wrong_service"
        );
    }

    #[test]
    fn a_tmdb_id_is_written_as_prowlarr_expects() {
        assert_eq!(tmdb_query(603), "{TmdbId:603}");
    }
}
