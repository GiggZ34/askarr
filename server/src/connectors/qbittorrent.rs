//! qBittorrent client: what it shares, with how many people share each torrent and how
//! many wait for it (docs/conception/06-connecteurs.md, section 6 ter).
//!
//! qBittorrent has no key: each use signs in with the name and the password, and the
//! cookie it gives back accompanies the reads that follow.

use reqwest::header::{CONTENT_TYPE, COOKIE, REFERER, SET_COOKIE};
use serde::Deserialize;

use super::{ConnectorError, Service, check_status, join, read_body, read_json, send_read, send_write};

const SERVICE: Service = Service::Qbittorrent;
/// A version is a few characters; anything longer is not one.
const MAX_VERSION_BYTES: usize = 64;

/// What qBittorrent counts for the whole of its activity.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ServerState {
    /// Bytes sent since qBittorrent was installed.
    #[serde(default)]
    pub alltime_ul: f64,
    /// Sent over received, as text such as `0.42`.
    #[serde(default)]
    pub global_ratio: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MainData {
    #[serde(default)]
    server_state: ServerState,
}

/// One torrent.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Torrent {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub category: String,
    /// Bytes.
    #[serde(default)]
    pub size: f64,
    /// From 0 to 1.
    #[serde(default)]
    pub progress: f64,
    /// People who have the whole of it, as the tracker says. -1 when it did not say.
    #[serde(default = "unknown")]
    pub num_complete: i64,
    /// People who wait for it, as the tracker says. -1 when it did not say.
    #[serde(default = "unknown")]
    pub num_incomplete: i64,
    #[serde(default)]
    pub ratio: f64,
    /// Bytes sent.
    #[serde(default)]
    pub uploaded: f64,
    /// Bytes received.
    #[serde(default)]
    pub downloaded: f64,
    #[serde(default)]
    pub hash: String,
    /// Where it is: `downloading`, `stalledDL`, `queuedDL`, `pausedDL`, `uploading`…
    #[serde(default)]
    pub state: String,
    /// Bytes per second being received.
    #[serde(default)]
    pub dlspeed: f64,
    /// Seconds left. 8640000 when qBittorrent cannot tell.
    #[serde(default)]
    pub eta: i64,
    /// People it is receiving from now.
    #[serde(default)]
    pub num_seeds: i64,
}

fn unknown() -> i64 {
    -1
}

#[derive(Clone)]
pub struct QbittorrentClient {
    http: reqwest::Client,
    base_url: String,
    username: String,
    password: String,
}

impl QbittorrentClient {
    pub fn new(http: reqwest::Client, base_url: &str, username: &str, password: &str) -> Self {
        Self {
            http,
            base_url: base_url.to_owned(),
            username: username.to_owned(),
            password: password.to_owned(),
        }
    }

    fn url(&self, path: &str) -> String {
        join(&self.base_url, &format!("/api/v2{path}"))
    }

    /// Signs in and gives the cookie to send with the reads.
    async fn sign_in(&self) -> Result<String, ConnectorError> {
        let path = "/auth/login";
        let request = self
            .http
            .post(self.url(path))
            // qBittorrent refuses a sign-in that does not say where it comes from.
            .header(REFERER, &self.base_url)
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(
                url::form_urlencoded::Serializer::new(String::new())
                    .append_pair("username", &self.username)
                    .append_pair("password", &self.password)
                    .finish(),
            );
        let response = check_status(SERVICE, send_write(SERVICE, path, request).await?)?;
        // Older versions answer 200 without a cookie when the password is wrong.
        response
            .headers()
            .get(SET_COOKIE)
            .and_then(|cookie| cookie.to_str().ok())
            .and_then(|cookie| cookie.split(';').next())
            .filter(|pair| pair.contains('='))
            .map(str::to_owned)
            .ok_or(ConnectorError::Unauthorized { service: SERVICE })
    }

    async fn read(&self, cookie: &str, path: &str) -> Result<reqwest::Response, ConnectorError> {
        let url = self.url(path);
        let response = send_read(SERVICE, path, || self.http.get(&url).header(COOKIE, cookie)).await?;
        check_status(SERVICE, response)
    }

    /// Checks the address, the name and the password, and reads the version.
    pub async fn version(&self) -> Result<String, ConnectorError> {
        let cookie = self.sign_in().await?;
        let response = self.read(&cookie, "/app/version").await?;
        let invalid = |detail: String| ConnectorError::InvalidResponse {
            service: SERVICE,
            detail,
        };
        let body = read_body(response, MAX_VERSION_BYTES).await.map_err(invalid)?;
        let version = String::from_utf8_lossy(&body).trim().to_owned();
        // Something else answering at this address would send a page, not a version.
        if !version.starts_with('v') || version.contains(char::is_whitespace) {
            return Err(invalid("the answer is not a version of qBittorrent".into()));
        }
        Ok(version)
    }

    /// Every torrent qBittorrent holds.
    pub async fn torrents(&self) -> Result<Vec<Torrent>, ConnectorError> {
        let cookie = self.sign_in().await?;
        read_json(SERVICE, self.read(&cookie, "/torrents/info").await?).await
    }

    /// The same, with the cookie of an earlier sign-in when there is one: qBittorrent
    /// is signed into again only when it refuses it, and `cookie` keeps the new one.
    pub async fn torrents_with(&self, cookie: &mut Option<String>) -> Result<Vec<Torrent>, ConnectorError> {
        if let Some(known) = cookie.as_deref() {
            match self.read(known, "/torrents/info").await {
                Ok(response) => return read_json(SERVICE, response).await,
                Err(ConnectorError::Unauthorized { .. }) => *cookie = None,
                Err(error) => return Err(error),
            }
        }
        let fresh = self.sign_in().await?;
        let response = self.read(&fresh, "/torrents/info").await?;
        *cookie = Some(fresh);
        read_json(SERVICE, response).await
    }

    /// The totals of qBittorrent and every torrent it holds.
    pub async fn overview(&self) -> Result<(ServerState, Vec<Torrent>), ConnectorError> {
        let cookie = self.sign_in().await?;
        let main: MainData = read_json(SERVICE, self.read(&cookie, "/sync/maindata").await?).await?;
        let torrents: Vec<Torrent> = read_json(SERVICE, self.read(&cookie, "/torrents/info").await?).await?;
        Ok((main.server_state, torrents))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{body_string_contains, header, method, path},
    };

    async fn signed_in(server: &MockServer) {
        Mock::given(method("POST"))
            .and(path("/api/v2/auth/login"))
            .and(body_string_contains("username=admin"))
            .and(body_string_contains("password=secret"))
            .respond_with(
                ResponseTemplate::new(200).insert_header("set-cookie", "QBT_SID_8080=abc; HttpOnly; path=/"),
            )
            .mount(server)
            .await;
    }

    #[tokio::test]
    async fn the_cookie_of_the_sign_in_accompanies_the_reads() {
        let server = MockServer::start().await;
        signed_in(&server).await;
        Mock::given(method("GET"))
            .and(path("/api/v2/app/version"))
            .and(header("cookie", "QBT_SID_8080=abc"))
            .respond_with(ResponseTemplate::new(200).set_body_string("v5.3.1"))
            .mount(&server)
            .await;
        let client = QbittorrentClient::new(reqwest::Client::new(), &server.uri(), "admin", "secret");
        assert_eq!(client.version().await.unwrap(), "v5.3.1");
    }

    #[tokio::test]
    async fn a_wrong_password_is_unauthorized_with_or_without_a_status() {
        let refusing = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&refusing)
            .await;
        let client = QbittorrentClient::new(reqwest::Client::new(), &refusing.uri(), "admin", "x");
        assert_eq!(
            client.version().await.unwrap_err().code(),
            "qbittorrent_unauthorized"
        );

        // As older versions do: 200, the word "Fails.", and no cookie.
        let older = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_body_string("Fails."))
            .mount(&older)
            .await;
        let client = QbittorrentClient::new(reqwest::Client::new(), &older.uri(), "admin", "x");
        assert_eq!(
            client.version().await.unwrap_err().code(),
            "qbittorrent_unauthorized"
        );
    }

    #[tokio::test]
    async fn a_page_instead_of_a_version_is_another_service() {
        let server = MockServer::start().await;
        signed_in(&server).await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_string("<html>hello</html>"))
            .mount(&server)
            .await;
        let client = QbittorrentClient::new(reqwest::Client::new(), &server.uri(), "admin", "secret");
        assert_eq!(
            client.version().await.unwrap_err().code(),
            "qbittorrent_invalid_response"
        );
    }
}
