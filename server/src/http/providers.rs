//! The model providers: their models, and the sign-in the app can start
//! (docs/conception/05-api.md, section 3).
//!
//! OpenAI and OpenRouter let another application start their sign-in. For OpenAI, the
//! owner enters on OpenAI's site a code the app shows; for OpenRouter, they bring back
//! to the app a code OpenRouter's site shows. Claude is signed in to with its own
//! program, on the server.

use std::sync::Arc;

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::extract::{ApiJson, CurrentDevice};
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
    /// `pending`: the page of the provider where the owner signs in.
    pub verification_url: Option<String>,
    /// `pending`: the code to enter on that page. Without one, the page shows a code
    /// to send to `POST /providers/{provider}/login/code`.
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
                user_code,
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
            LoginError::NotWaiting => {
                ApiError::new(StatusCode::CONFLICT, "login_not_waiting", err.to_string())
            }
            LoginError::CodeRefused => ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "login_code_refused",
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
        "openrouter" => ProviderId::Openrouter,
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
    description = "The models a provider offers, for the lists of the app. OpenAI's come from its program; Claude's are a fixed list; OpenRouter's are the ones the owner kept.",
    params(("provider" = String, Path, description = "`claude`, `openai` or `openrouter`")),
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
    get, path = "/api/v1/providers/{provider}/catalogue", tag = "settings",
    description = "Every model of a provider the owner can keep. For OpenRouter: its models that can use tools, the most used first, with their prices. For the others: the same as their models.",
    params(("provider" = String, Path, description = "`claude`, `openai` or `openrouter`")),
    responses(
        (status = 200, body = ModelList),
        (status = 404, body = ErrorBody),
        (status = 422, body = ErrorBody, description = "`provider_not_available`"),
        (status = 502, body = ErrorBody, description = "`provider_unavailable`: the provider did not answer"),
    )
)]
pub async fn catalogue(
    State(state): State<AppState>,
    _device: CurrentDevice,
    Path(raw): Path<String>,
) -> ApiResult<Json<ModelList>> {
    let items = provider(&state, &raw)?
        .catalogue()
        .await
        .map_err(|message| ApiError::new(StatusCode::BAD_GATEWAY, "provider_unavailable", message))?;
    Ok(Json(ModelList { items }))
}

#[utoipa::path(
    post, path = "/api/v1/providers/{provider}/login", tag = "settings",
    description = "Starts a sign-in: gives a page of the provider, and for OpenAI a code to enter there. The password never goes through Askarr. A sign-in already waiting is replaced.",
    params(("provider" = String, Path, description = "`openai` or `openrouter`")),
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

/// The code the provider's site showed at the end of the sign-in.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct LoginCode {
    pub code: String,
}

#[utoipa::path(
    post, path = "/api/v1/providers/{provider}/login/code", tag = "settings",
    description = "Ends a sign-in with the code the provider's site showed. The server exchanges it for a key, which it keeps encrypted.",
    params(("provider" = String, Path, description = "`openrouter`")),
    request_body = LoginCode,
    responses(
        (status = 204),
        (status = 409, body = ErrorBody, description = "`login_not_waiting`: no sign-in is waiting, or it expired"),
        (status = 422, body = ErrorBody, description = "`login_code_refused`, `login_not_supported`"),
        (status = 502, body = ErrorBody, description = "`provider_unavailable`"),
    )
)]
pub async fn finish_login(
    State(state): State<AppState>,
    CurrentDevice(device): CurrentDevice,
    Path(raw): Path<String>,
    ApiJson(body): ApiJson<LoginCode>,
) -> ApiResult<StatusCode> {
    provider(&state, &raw)?.finish_login(&body.code).await?;
    state.invalidate_status().await;
    tracing::info!(provider = raw, device_id = %device.id, "provider signed in");
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post, path = "/api/v1/providers/{provider}/logout", tag = "settings",
    description = "Signs out of the subscription on the server. For OpenRouter: forgets the key, which stays valid at OpenRouter until it is deleted there.",
    params(("provider" = String, Path, description = "`openai` or `openrouter`")),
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
