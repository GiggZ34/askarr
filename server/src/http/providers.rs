//! The model providers: their models, and the sign-in the app can start
//! (docs/conception/05-api.md, section 3).
//!
//! Only OpenAI lets another application start its sign-in: the owner enters a code on
//! OpenAI's own site. Claude is signed in to with its own program, on the server.

use std::sync::Arc;

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use chrono::{DateTime, Utc};
use serde::Serialize;
use utoipa::ToSchema;

use super::extract::CurrentDevice;
use crate::{
    agent::{AgentBackend, LoginError, LoginState, ModelChoice},
    app::AppState,
    error::{ApiError, ApiResult, ErrorBody},
    settings::ProviderId,
};

#[derive(Debug, Serialize, ToSchema)]
pub struct ModelList {
    pub items: Vec<ModelChoice>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum LoginStatus {
    /// No sign-in is waiting: none was asked for, or the last one succeeded.
    None,
    Pending,
    Failed,
}

/// Where a sign-in started from the app stands.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LoginView {
    pub status: LoginStatus,
    /// `pending`: the page of the provider where the code is entered.
    pub verification_url: Option<String>,
    /// `pending`: the code to enter there.
    pub user_code: Option<String>,
    /// `pending`: until when the code can be used.
    pub expires_at: Option<DateTime<Utc>>,
    /// `failed`: what the provider's program said, in English, for the logs.
    pub error: Option<String>,
}

impl From<LoginState> for LoginView {
    fn from(state: LoginState) -> Self {
        let empty = |status| Self {
            status,
            verification_url: None,
            user_code: None,
            expires_at: None,
            error: None,
        };
        match state {
            LoginState::None => empty(LoginStatus::None),
            LoginState::Pending {
                verification_url,
                user_code,
                expires_at,
            } => Self {
                verification_url: Some(verification_url),
                user_code: Some(user_code),
                expires_at: Some(expires_at),
                ..empty(LoginStatus::Pending)
            },
            LoginState::Failed { message } => Self {
                error: Some(message),
                ..empty(LoginStatus::Failed)
            },
        }
    }
}

impl From<LoginError> for ApiError {
    fn from(err: LoginError) -> Self {
        match err {
            LoginError::Unsupported => ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "login_not_supported",
                err.to_string(),
            ),
            LoginError::Failed(message) => {
                ApiError::new(StatusCode::BAD_GATEWAY, "provider_unavailable", message)
            }
        }
    }
}

/// The provider named in the path, when it is wired on this server.
fn provider(state: &AppState, raw: &str) -> ApiResult<Arc<dyn AgentBackend>> {
    let id = match raw {
        "claude" => ProviderId::Claude,
        "openai" => ProviderId::Openai,
        _ => return Err(ApiError::not_found("Provider")),
    };
    state.agent.provider(id).ok_or_else(|| {
        ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "provider_not_available",
            "This provider is not wired on this server.",
        )
    })
}

#[utoipa::path(
    get, path = "/api/v1/providers/{provider}/models", tag = "settings",
    description = "The models a provider offers, for the lists of the app. OpenAI's come from its program; Claude's are a fixed list.",
    params(("provider" = String, Path, description = "`claude` or `openai`")),
    responses(
        (status = 200, body = ModelList),
        (status = 404, body = ErrorBody),
        (status = 422, body = ErrorBody, description = "`provider_not_available`"),
        (status = 502, body = ErrorBody, description = "`provider_unavailable`: the program did not answer"),
    )
)]
pub async fn models(
    State(state): State<AppState>,
    _device: CurrentDevice,
    Path(raw): Path<String>,
) -> ApiResult<Json<ModelList>> {
    let items = provider(&state, &raw)?
        .models()
        .await
        .map_err(|message| ApiError::new(StatusCode::BAD_GATEWAY, "provider_unavailable", message))?;
    Ok(Json(ModelList { items }))
}

#[utoipa::path(
    post, path = "/api/v1/providers/{provider}/login", tag = "settings",
    description = "Starts a sign-in: gives a page of the provider and a code to enter there. The password never goes through Askarr. A sign-in already waiting is replaced.",
    params(("provider" = String, Path, description = "`openai`")),
    responses(
        (status = 200, body = LoginView),
        (status = 422, body = ErrorBody, description = "`login_not_supported` (Claude), `provider_not_available`"),
        (status = 502, body = ErrorBody, description = "`provider_unavailable`"),
    )
)]
pub async fn start_login(
    State(state): State<AppState>,
    CurrentDevice(device): CurrentDevice,
    Path(raw): Path<String>,
) -> ApiResult<Json<LoginView>> {
    let started = provider(&state, &raw)?.start_login().await?;
    tracing::info!(provider = raw, device_id = %device.id, "provider sign-in started");
    Ok(Json(started.into()))
}

#[utoipa::path(
    get, path = "/api/v1/providers/{provider}/login", tag = "settings",
    description = "Where the sign-in started from the app stands. Once it is `none` again, the status of the server says whether the provider is connected.",
    params(("provider" = String, Path, description = "`claude` or `openai`")),
    responses((status = 200, body = LoginView), (status = 422, body = ErrorBody))
)]
pub async fn login_state(
    State(state): State<AppState>,
    _device: CurrentDevice,
    Path(raw): Path<String>,
) -> ApiResult<Json<LoginView>> {
    let backend = provider(&state, &raw)?;
    let login = backend.login_state().await;
    // The sign-in just ended: what the status remembered of the provider is stale.
    if login == LoginState::None {
        state.invalidate_status().await;
    }
    Ok(Json(login.into()))
}

#[utoipa::path(
    delete, path = "/api/v1/providers/{provider}/login", tag = "settings",
    description = "Gives up the sign-in that is waiting.",
    params(("provider" = String, Path, description = "`claude` or `openai`")),
    responses((status = 204), (status = 422, body = ErrorBody))
)]
pub async fn cancel_login(
    State(state): State<AppState>,
    _device: CurrentDevice,
    Path(raw): Path<String>,
) -> ApiResult<StatusCode> {
    provider(&state, &raw)?.cancel_login().await;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post, path = "/api/v1/providers/{provider}/logout", tag = "settings",
    description = "Signs out of the subscription on the server.",
    params(("provider" = String, Path, description = "`openai`")),
    responses(
        (status = 204),
        (status = 422, body = ErrorBody, description = "`login_not_supported` (Claude)"),
        (status = 502, body = ErrorBody),
    )
)]
pub async fn logout(
    State(state): State<AppState>,
    CurrentDevice(device): CurrentDevice,
    Path(raw): Path<String>,
) -> ApiResult<StatusCode> {
    provider(&state, &raw)?.logout().await?;
    state.invalidate_status().await;
    tracing::info!(provider = raw, device_id = %device.id, "provider signed out");
    Ok(StatusCode::NO_CONTENT)
}
