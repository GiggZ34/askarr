//! Clients for TMDB, Radarr, Sonarr, Jellyfin, Prowlarr, qBittorrent, Dispatcharr and the embeddings
//! providers.
//!
//! Connectors hold no business rule. Each one translates the service's answers into
//! Askarr types and turns failures into a typed [`ConnectorError`] named after the
//! service (docs/conception/06-connecteurs.md, section 1).

pub mod arr;
pub mod dispatcharr;
pub mod embeddings;
pub mod jellyfin;
pub mod prowlarr;
pub mod qbittorrent;
pub mod tmdb;

use std::time::{Duration, Instant};

use reqwest::{RequestBuilder, Response, StatusCode, redirect::Policy};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use thiserror::Error;
use utoipa::ToSchema;

/// Timeout of a read call.
pub const READ_TIMEOUT: Duration = Duration::from_secs(10);
/// Timeout of a call that changes something (an addition, a login).
pub const WRITE_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Service {
    Tmdb,
    Radarr,
    Sonarr,
    Jellyfin,
    /// Optional: tells whether the indexers have a title before it is added.
    Prowlarr,
    /// Optional: shows what is shared, and where sharing counts.
    Qbittorrent,
    /// Optional: tells which titles are offered as video on demand.
    Dispatcharr,
}

impl Service {
    pub const ALL: [Service; 7] = [
        Service::Tmdb,
        Service::Radarr,
        Service::Sonarr,
        Service::Jellyfin,
        Service::Prowlarr,
        Service::Qbittorrent,
        Service::Dispatcharr,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Service::Tmdb => "tmdb",
            Service::Radarr => "radarr",
            Service::Sonarr => "sonarr",
            Service::Jellyfin => "jellyfin",
            Service::Prowlarr => "prowlarr",
            Service::Qbittorrent => "qbittorrent",
            Service::Dispatcharr => "dispatcharr",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.as_str() == raw)
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Service::Tmdb => "TMDB",
            Service::Radarr => "Radarr",
            Service::Sonarr => "Sonarr",
            Service::Jellyfin => "Jellyfin",
            Service::Prowlarr => "Prowlarr",
            Service::Qbittorrent => "qBittorrent",
            Service::Dispatcharr => "Dispatcharr",
        }
    }
}

#[derive(Debug, Error)]
pub enum ConnectorError {
    #[error("{} did not respond: {detail}", service.display_name())]
    Unreachable { service: Service, detail: String },
    #[error("{} refused the credentials", service.display_name())]
    Unauthorized { service: Service },
    #[error("{} has no such resource", service.display_name())]
    NotFound { service: Service },
    #[error("{} returned an unexpected response: {detail}", service.display_name())]
    InvalidResponse { service: Service, detail: String },
    #[error("the address does not point to {} (found {found:?})", service.display_name())]
    WrongService { service: Service, found: String },
}

impl ConnectorError {
    pub fn service(&self) -> Service {
        match self {
            Self::Unreachable { service, .. }
            | Self::Unauthorized { service }
            | Self::NotFound { service }
            | Self::InvalidResponse { service, .. }
            | Self::WrongService { service, .. } => *service,
        }
    }

    /// Stable error code, e.g. `radarr_unreachable`.
    pub fn code(&self) -> String {
        let suffix = match self {
            Self::Unreachable { .. } => "unreachable",
            Self::Unauthorized { .. } => "unauthorized",
            Self::NotFound { .. } => "not_found",
            Self::InvalidResponse { .. } => "invalid_response",
            Self::WrongService { .. } => "wrong_service",
        };
        format!("{}_{suffix}", self.service().as_str())
    }
}

/// The HTTP client shared by every connector. Redirects are not followed: a service
/// that redirects is misconfigured, and following could send an API key elsewhere.
pub fn http_client() -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(5))
        .timeout(READ_TIMEOUT)
        .user_agent(concat!("Askarr/", env!("CARGO_PKG_VERSION")))
        .build()
}

/// Joins a base URL from the settings (which may carry a path, e.g. `/radarr`) and an
/// API path.
pub(crate) fn join(base: &str, path: &str) -> String {
    format!("{}{}", base.trim_end_matches('/'), path)
}

/// Sends a read request. Retries once on a network failure or a 502/503/504, never on
/// anything else. `path` is logged; the URL is not, since TMDB v3 keys travel in it.
pub(crate) async fn send_read(
    service: Service,
    path: &str,
    build: impl Fn() -> RequestBuilder,
) -> Result<Response, ConnectorError> {
    let mut last_error = String::new();
    for attempt in 0..2 {
        let started = Instant::now();
        match build().send().await {
            Ok(response) => {
                log_call(service.as_str(), path, Some(response.status()), started);
                let retryable = matches!(
                    response.status(),
                    StatusCode::BAD_GATEWAY | StatusCode::SERVICE_UNAVAILABLE | StatusCode::GATEWAY_TIMEOUT
                );
                if retryable && attempt == 0 {
                    last_error = format!("HTTP {}", response.status());
                    continue;
                }
                return Ok(response);
            }
            Err(err) => {
                log_call(service.as_str(), path, None, started);
                last_error = describe(&err);
            }
        }
    }
    Err(ConnectorError::Unreachable {
        service,
        detail: last_error,
    })
}

/// Sends a request that changes something. Never retried.
pub(crate) async fn send_write(
    service: Service,
    path: &str,
    request: RequestBuilder,
) -> Result<Response, ConnectorError> {
    send_once(service, path, request, WRITE_TIMEOUT).await
}

/// Sends a request once, and waits this long for its answer.
pub(crate) async fn send_once(
    service: Service,
    path: &str,
    request: RequestBuilder,
    wait: Duration,
) -> Result<Response, ConnectorError> {
    send_logged(service.as_str(), path, request, wait)
        .await
        .map_err(|err| ConnectorError::Unreachable {
            service,
            detail: describe(&err),
        })
}

/// Sends a request once, waits this long for its answer, and logs the call under
/// `label`: for a caller that is not one of the [`Service`]s.
pub(crate) async fn send_logged(
    label: &str,
    path: &str,
    request: RequestBuilder,
    wait: Duration,
) -> reqwest::Result<Response> {
    let started = Instant::now();
    let result = request.timeout(wait).send().await;
    log_call(label, path, result.as_ref().ok().map(Response::status), started);
    result
}

/// The largest answer read from a service. The whole library of a large installation
/// fits; an answer without an end does not fill the memory.
pub(crate) const MAX_ANSWER_BYTES: usize = 64 * 1024 * 1024;

/// Reads a body up to `limit` bytes, and gives up beyond: on what the service declares
/// first, then on what it really sends.
pub(crate) async fn read_body(mut response: Response, limit: usize) -> Result<Vec<u8>, String> {
    let too_large = || format!("the answer is larger than {limit} bytes");
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err(too_large());
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|err| describe(&err))? {
        if body.len() + chunk.len() > limit {
            return Err(too_large());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// Decodes a JSON body read with [`read_body`]. The error says where the JSON stops
/// making sense, never what it contains.
pub(crate) async fn decode_json<T: DeserializeOwned>(response: Response, limit: usize) -> Result<T, String> {
    let body = read_body(response, limit).await?;
    serde_json::from_slice(&body).map_err(|err| {
        format!(
            "not the expected JSON (line {}, column {})",
            err.line(),
            err.column()
        )
    })
}

/// Checks the status, then decodes the JSON body.
pub(crate) async fn read_json<T: DeserializeOwned>(
    service: Service,
    response: Response,
) -> Result<T, ConnectorError> {
    let response = check_status(service, response)?;
    decode_json(response, MAX_ANSWER_BYTES)
        .await
        .map_err(|detail| ConnectorError::InvalidResponse { service, detail })
}

pub(crate) fn check_status(service: Service, response: Response) -> Result<Response, ConnectorError> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    Err(match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => ConnectorError::Unauthorized { service },
        StatusCode::NOT_FOUND => ConnectorError::NotFound { service },
        s if s.is_server_error() => ConnectorError::Unreachable {
            service,
            detail: format!("HTTP {s}"),
        },
        s if s.is_redirection() => ConnectorError::InvalidResponse {
            service,
            detail: format!("HTTP {s} redirect; check the address"),
        },
        s => ConnectorError::InvalidResponse {
            service,
            detail: format!("HTTP {s}"),
        },
    })
}

fn log_call(label: &str, path: &str, status: Option<StatusCode>, started: Instant) {
    tracing::debug!(
        service = label,
        path,
        status = status.map(|s| s.as_u16()),
        duration_ms = started.elapsed().as_millis() as u64,
        "external call"
    );
}

/// Error text without the URL, which may hold a TMDB v3 key.
fn describe(err: &reqwest::Error) -> String {
    let kind = if err.is_timeout() {
        "timed out"
    } else if err.is_connect() {
        "connection failed"
    } else if err.is_decode() {
        "could not decode the response"
    } else if err.is_body() {
        "could not read the response"
    } else {
        "request failed"
    };
    kind.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn answer_of(bytes: usize) -> Response {
        let server = wiremock::MockServer::start().await;
        wiremock::Mock::given(wiremock::matchers::any())
            .respond_with(wiremock::ResponseTemplate::new(200).set_body_bytes(vec![b'a'; bytes]))
            .mount(&server)
            .await;
        reqwest::get(server.uri()).await.expect("answer")
    }

    #[tokio::test]
    async fn an_answer_is_read_up_to_the_limit_and_no_further() {
        assert_eq!(
            read_body(answer_of(1000).await, 1000)
                .await
                .map(|body| body.len()),
            Ok(1000)
        );
        let refused = read_body(answer_of(1001).await, 1000).await;
        assert_eq!(refused, Err("the answer is larger than 1000 bytes".into()));
    }

    #[tokio::test]
    async fn a_json_error_does_not_quote_the_answer() {
        let refused = decode_json::<Vec<u32>>(answer_of(12).await, 1000).await;
        assert_eq!(refused, Err("not the expected JSON (line 1, column 1)".into()));
    }

    #[test]
    fn join_keeps_base_path() {
        assert_eq!(join("http://h:7878/", "/api/v3/x"), "http://h:7878/api/v3/x");
        assert_eq!(join("http://h/radarr", "/api/v3/x"), "http://h/radarr/api/v3/x");
    }

    #[test]
    fn error_codes_are_stable() {
        let e = ConnectorError::Unreachable {
            service: Service::Radarr,
            detail: String::new(),
        };
        assert_eq!(e.code(), "radarr_unreachable");
        assert_eq!(
            ConnectorError::Unauthorized {
                service: Service::Tmdb
            }
            .code(),
            "tmdb_unauthorized"
        );
        assert_eq!(Service::parse("sonarr"), Some(Service::Sonarr));
        assert_eq!(Service::parse("plex"), None);
    }
}
