//! `GET /server/status`: what the app's "Server" screen shows. No secret, no address.

use axum::{
    Json,
    extract::{Query, State},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use super::extract::CurrentProfile;
use crate::{
    app::AppState,
    config::RagConfig,
    connections::ServicesStatus,
    error::{ApiResult, ErrorBody},
    settings::{GeneralSettings, ProviderId},
    store::DatabaseKind,
};

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ServerSection {
    pub version: String,
    pub started_at: DateTime<Utc>,
    pub min_app_version: String,
    /// Kind of database only; never its address.
    pub database: DatabaseKind,
    /// The agent programs run as a second user, who cannot read the server's data.
    /// False on a development machine, or when the container drops what it takes.
    pub agent_isolated: bool,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatus {
    /// The provider's program is present on the server.
    pub installed: bool,
    pub connected: bool,
    pub mode: Option<String>,
    pub default_model: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Providers {
    pub claude: ProviderStatus,
    pub openai: ProviderStatus,
    /// No program here: `installed` is always true. `connected` asks for a key and a
    /// model kept.
    pub openrouter: ProviderStatus,
}

/// An installation option, defined on the server and shown read-only by the app.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ServerOption {
    #[schema(example = "rag")]
    pub id: String,
    pub enabled: bool,
    /// Always `server`: the app cannot change it.
    #[schema(example = "server")]
    pub defined_by: String,
    #[schema(value_type = Object)]
    pub details: serde_json::Value,
    pub error: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Limits {
    /// For each profile.
    pub daily_message_limit: u32,
    /// Sent today by the profile of the request.
    pub messages_today: u32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ServerStatus {
    pub server: ServerSection,
    pub services: ServicesStatus,
    pub providers: Providers,
    pub options: Vec<ServerOption>,
    pub limits: Limits,
}

#[derive(Debug, Deserialize, IntoParams)]
pub struct StatusQuery {
    /// Check the services now instead of using the last check (at most a minute old).
    pub refresh: Option<bool>,
}

#[utoipa::path(
    get, path = "/api/v1/server/status", tag = "server",
    params(StatusQuery),
    responses((status = 200, body = ServerStatus), (status = 401, body = ErrorBody))
)]
pub async fn server_status(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
    Query(query): Query<StatusQuery>,
) -> ApiResult<Json<ServerStatus>> {
    let refresh = query.refresh.unwrap_or(false);
    if refresh {
        // "Check now" also asks the providers again whether they are signed in.
        state.agent.forget_statuses().await;
    }
    let services = state.services_status(refresh).await;
    let general = state.settings.load::<GeneralSettings>().await?;
    Ok(Json(ServerStatus {
        server: ServerSection {
            version: super::SERVER_VERSION.to_owned(),
            started_at: state.started_at,
            min_app_version: super::MIN_APP_VERSION.to_owned(),
            database: state.db_kind,
            agent_isolated: state.agent.isolated(),
        },
        services,
        providers: Providers {
            claude: provider_status(&state, ProviderId::Claude, "claude").await,
            openai: provider_status(&state, ProviderId::Openai, "codex").await,
            openrouter: match state.agent.provider_status(ProviderId::Openrouter).await {
                Some((status, default_model)) => ProviderStatus {
                    installed: status.installed,
                    connected: status.connected,
                    mode: Some(status.mode.as_str().to_owned()),
                    default_model: Some(default_model).filter(|model| !model.is_empty()),
                },
                None => ProviderStatus {
                    installed: true,
                    connected: false,
                    mode: None,
                    default_model: None,
                },
            },
        },
        options: vec![rag_option(&state)],
        limits: Limits {
            daily_message_limit: general.daily_message_limit,
            messages_today: state.agent.messages_today(&profile.id).await?,
        },
    }))
}

/// What the program of a provider says of itself. Before it is wired (development server
/// with the fake provider aside), only its presence is known.
async fn provider_status(state: &AppState, id: ProviderId, binary: &str) -> ProviderStatus {
    match state.agent.provider_status(id).await {
        Some((status, default_model)) => ProviderStatus {
            installed: status.installed,
            connected: status.connected,
            mode: Some(status.mode.as_str().to_owned()),
            default_model: Some(default_model),
        },
        None => provider(binary),
    }
}

/// A provider that is not wired yet: only the program's presence is known.
fn provider(binary: &str) -> ProviderStatus {
    ProviderStatus {
        installed: binary_on_path(binary),
        connected: false,
        mode: None,
        default_model: None,
    }
}

fn rag_option(state: &AppState) -> ServerOption {
    let (enabled, details) = match &state.config.rag {
        RagConfig::Disabled => (false, serde_json::json!({})),
        RagConfig::Enabled { provider, model, .. } => (
            true,
            serde_json::json!({
                "provider": provider.as_str(),
                "model": model,
                "indexedReviews": state.reviews.as_ref().map_or(0, |reviews| reviews.indexed()),
                "pendingReviews": state.reviews.as_ref().map_or(0, |reviews| reviews.pending()),
            }),
        ),
    };
    ServerOption {
        id: "rag".into(),
        enabled,
        defined_by: "server".into(),
        details,
        error: state
            .reviews
            .as_ref()
            .and_then(|reviews| reviews.error())
            .map(str::to_owned),
    }
}

fn binary_on_path(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|dir| {
            let candidate = dir.join(name);
            candidate.is_file()
        })
    })
}
