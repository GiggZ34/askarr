//! Extractors and middleware shared by the routes: JSON bodies with Askarr errors,
//! device tokens, app version check, client address.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use axum::{
    Json,
    body::Bytes,
    extract::{
        ConnectInfo, FromRequest, FromRequestParts, Path, Query, Request, State, rejection::JsonRejection,
    },
    http::{HeaderMap, StatusCode, header::AUTHORIZATION, request::Parts},
    middleware::Next,
    response::{IntoResponse, Response},
};
use serde::de::DeserializeOwned;

use crate::{
    app::AppState, connectors::tmdb::MediaType, error::ApiError, profiles::Profile, settings::serde_message,
    store::entities::device,
};

pub const APP_VERSION_HEADER: &str = "x-askarr-app-version";

/// Like `Json`, but a bad body gives a `validation_failed` error in Askarr's format.
pub struct ApiJson<T>(pub T);

impl<S, T> FromRequest<S> for ApiJson<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        match Json::<T>::from_request(req, state).await {
            Ok(Json(value)) => Ok(ApiJson(value)),
            Err(rejection) => Err(json_rejection(&rejection)),
        }
    }
}

fn json_rejection(rejection: &JsonRejection) -> ApiError {
    let status = match rejection {
        JsonRejection::MissingJsonContentType(_) => StatusCode::UNSUPPORTED_MEDIA_TYPE,
        JsonRejection::BytesRejection(_) => StatusCode::PAYLOAD_TOO_LARGE,
        _ => StatusCode::BAD_REQUEST,
    };
    let code = if status == StatusCode::BAD_REQUEST {
        "validation_failed"
    } else {
        "invalid_body"
    };
    ApiError::new(status, code, rejection.body_text())
}

/// An optional JSON body: an empty one or `null` gives the defaults, a bad one a
/// `validation_failed` error on `body`.
pub struct OptionalJson<T>(pub T);

impl<S, T> FromRequest<S> for OptionalJson<T>
where
    T: DeserializeOwned + Default,
    S: Send + Sync,
{
    type Rejection = Response;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        let body = Bytes::from_request(req, state)
            .await
            .map_err(IntoResponse::into_response)?;
        if body.iter().all(u8::is_ascii_whitespace) {
            return Ok(OptionalJson(T::default()));
        }
        serde_json::from_slice::<Option<T>>(&body)
            .map(|value| OptionalJson(value.unwrap_or_default()))
            .map_err(|error| ApiError::validation("body", serde_message(&error)).into_response())
    }
}

/// Like `Query`, but bad parameters give a `validation_failed` error on `query`.
pub struct ApiQuery<T>(pub T);

impl<S, T> FromRequestParts<S> for ApiQuery<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Query::<T>::from_request_parts(parts, state)
            .await
            .map(|Query(value)| ApiQuery(value))
            .map_err(|rejection| ApiError::validation("query", rejection.body_text()))
    }
}

/// A title named in the path as `/{mediaType}/{tmdbId}`. An unknown type or an id that
/// is not a positive number is a title that does not exist: `404 not_found`.
pub struct TitlePath {
    pub media_type: MediaType,
    pub tmdb_id: i32,
}

impl<S: Send + Sync> FromRequestParts<S> for TitlePath {
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let Path((media_type, tmdb_id)) = Path::<(String, String)>::from_request_parts(parts, state)
            .await
            .map_err(IntoResponse::into_response)?;
        let not_found = || ApiError::not_found("Title").into_response();
        let media_type = MediaType::parse(&media_type).ok_or_else(not_found)?;
        let tmdb_id = tmdb_id
            .parse()
            .ok()
            .filter(|id: &i32| *id > 0)
            .ok_or_else(not_found)?;
        Ok(TitlePath { media_type, tmdb_id })
    }
}

/// The paired device making the request. Set by [`require_device`].
#[derive(Debug, Clone)]
pub struct CurrentDevice(pub device::Model);

impl<S: Send + Sync> FromRequestParts<S> for CurrentDevice {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<CurrentDevice>()
            .cloned()
            .ok_or_else(ApiError::unauthorized)
    }
}

/// The profile of the device making the request. Set by [`require_device`].
#[derive(Debug, Clone)]
pub struct CurrentProfile(pub Profile);

impl CurrentProfile {
    /// The profile whose devices this one may see and change: every profile for the
    /// owner, their own for a member.
    pub fn devices_scope(&self) -> Option<&str> {
        (!self.0.is_owner()).then_some(self.0.id.as_str())
    }
}

impl<S: Send + Sync> FromRequestParts<S> for CurrentProfile {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<CurrentProfile>()
            .cloned()
            .ok_or_else(ApiError::unauthorized)
    }
}

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then(|| token.trim())
}

/// Rejects any request without the token of a device that still works, of a profile
/// that was not removed.
pub async fn require_device(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let token = bearer_token(request.headers()).ok_or_else(ApiError::unauthorized)?;
    let device = state
        .auth
        .authenticate(token)
        .await
        .map_err(ApiError::from)?
        .ok_or_else(ApiError::unauthorized)?;
    let profile = state
        .profiles
        .active(&device.profile_id)
        .await?
        .ok_or_else(ApiError::unauthorized)?;
    request.extensions_mut().insert(CurrentDevice(device));
    request.extensions_mut().insert(CurrentProfile(profile));
    Ok(next.run(request).await)
}

/// `403 owner_only` unless the request comes from a device of the owner: the account
/// (connections, models, pairing codes, profiles) is theirs alone. Runs after
/// [`require_device`].
pub async fn require_owner(request: Request, next: Next) -> Result<Response, ApiError> {
    let owner = request
        .extensions()
        .get::<CurrentProfile>()
        .is_some_and(|profile| profile.0.is_owner());
    if !owner {
        return Err(ApiError::owner_only());
    }
    Ok(next.run(request).await)
}

/// `426 app_too_old` when the app announces a version older than the server accepts.
pub async fn check_app_version(request: Request, next: Next) -> Response {
    if let Some(raw) = request.headers().get(APP_VERSION_HEADER) {
        let parsed = raw
            .to_str()
            .ok()
            .and_then(|v| semver::Version::parse(v.trim()).ok());
        let Some(version) = parsed else {
            return ApiError::validation("X-Askarr-App-Version", "expected a version such as 1.0.0")
                .into_response();
        };
        if version < super::min_app_version() {
            return ApiError::new(
                StatusCode::UPGRADE_REQUIRED,
                "app_too_old",
                "This app version is too old for this server.",
            )
            .with_details(serde_json::json!({ "minAppVersion": super::MIN_APP_VERSION }))
            .into_response();
        }
    }
    next.run(request).await
}

/// Address of the phone, for rate limiting. Behind a proxy (`ASKARR_TRUST_PROXY`), the
/// last address of `X-Forwarded-For`: the one the proxy added. Earlier entries come
/// from the client and can be forged.
pub struct ClientIp(pub IpAddr);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        if state.config.trust_proxy {
            let forwarded = parts
                .headers
                .get("x-forwarded-for")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.rsplit(',').next())
                .and_then(|v| v.trim().parse::<IpAddr>().ok());
            if let Some(ip) = forwarded {
                return Ok(ClientIp(ip));
            }
        }
        let ip = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED), |c| c.0.ip());
        Ok(ClientIp(ip))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;

    #[test]
    fn bearer_parsing() {
        let mut headers = HeaderMap::new();
        assert_eq!(bearer_token(&headers), None);
        headers.insert(AUTHORIZATION, HeaderValue::from_static("Bearer abc"));
        assert_eq!(bearer_token(&headers), Some("abc"));
        headers.insert(AUTHORIZATION, HeaderValue::from_static("bearer  abc "));
        assert_eq!(bearer_token(&headers), Some("abc"));
        headers.insert(AUTHORIZATION, HeaderValue::from_static("Basic abc"));
        assert_eq!(bearer_token(&headers), None);
    }
}
