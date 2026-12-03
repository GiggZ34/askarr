//! TMDB client. Step 1 only needs the connection test; search and details come with
//! step 2 (docs/conception/06-connecteurs.md, section 2).

use serde::Deserialize;

use super::{ConnectorError, Service, join, read_json, send_read};

pub const DEFAULT_BASE_URL: &str = "https://api.themoviedb.org/3";

/// TMDB accepts a v4 read access token (`Authorization: Bearer`) or a v3 API key (a
/// 32-character hex string, sent as a query parameter). The settings hold either.
#[derive(Clone)]
enum Credential {
    Bearer(String),
    ApiKey(String),
}

#[derive(Clone)]
pub struct TmdbClient {
    http: reqwest::Client,
    base_url: String,
    credential: Credential,
}

#[derive(Debug, Deserialize)]
struct ConfigurationResponse {
    images: ImagesConfiguration,
}

#[derive(Debug, Deserialize)]
struct ImagesConfiguration {
    secure_base_url: String,
}

impl TmdbClient {
    pub fn new(http: reqwest::Client, base_url: &str, key: &str) -> Self {
        let key = key.trim();
        let credential = if key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit()) {
            Credential::ApiKey(key.to_owned())
        } else {
            Credential::Bearer(key.to_owned())
        };
        Self {
            http,
            base_url: base_url.to_owned(),
            credential,
        }
    }

    fn get(&self, path: &str) -> reqwest::RequestBuilder {
        let request = self.http.get(join(&self.base_url, path));
        match &self.credential {
            Credential::Bearer(token) => request.bearer_auth(token),
            Credential::ApiKey(key) => request.query(&[("api_key", key)]),
        }
    }

    /// Checks that TMDB answers and accepts the key.
    pub async fn check(&self) -> Result<(), ConnectorError> {
        let path = "/configuration";
        let response = send_read(Service::Tmdb, path, || self.get(path)).await?;
        let config: ConfigurationResponse = read_json(Service::Tmdb, response).await?;
        if config.images.secure_base_url.is_empty() {
            return Err(ConnectorError::InvalidResponse {
                service: Service::Tmdb,
                detail: "no image base URL".into(),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{header, method, path, query_param},
    };

    fn config_body() -> serde_json::Value {
        serde_json::json!({ "images": { "secure_base_url": "https://image.tmdb.org/t/p/" } })
    }

    #[tokio::test]
    async fn bearer_token_is_sent_in_header() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/3/configuration"))
            .and(header("authorization", "Bearer eyJ.token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(config_body()))
            .expect(1)
            .mount(&server)
            .await;
        let client = TmdbClient::new(
            reqwest::Client::new(),
            &format!("{}/3", server.uri()),
            "eyJ.token",
        );
        client.check().await.unwrap();
    }

    #[tokio::test]
    async fn v3_key_is_sent_as_query_parameter() {
        let server = MockServer::start().await;
        let key = "0123456789abcdef0123456789abcdef";
        Mock::given(method("GET"))
            .and(path("/3/configuration"))
            .and(query_param("api_key", key))
            .respond_with(ResponseTemplate::new(200).set_body_json(config_body()))
            .expect(1)
            .mount(&server)
            .await;
        let client = TmdbClient::new(reqwest::Client::new(), &format!("{}/3", server.uri()), key);
        client.check().await.unwrap();
    }

    #[tokio::test]
    async fn rejected_key_is_unauthorized() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;
        let client = TmdbClient::new(reqwest::Client::new(), &server.uri(), "bad");
        let err = client.check().await.unwrap_err();
        assert_eq!(err.code(), "tmdb_unauthorized");
    }

    #[tokio::test]
    async fn read_is_retried_once_on_503() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(503))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_json(config_body()))
            .mount(&server)
            .await;
        let client = TmdbClient::new(reqwest::Client::new(), &server.uri(), "t");
        client.check().await.unwrap();
    }
}
