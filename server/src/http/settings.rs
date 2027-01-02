//! Settings and connections (docs/conception/05-api.md, section 3).

use axum::{
    Json,
    extract::{Path, State},
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::extract::{ApiJson, CurrentDevice, CurrentProfile, OptionalJson};
use crate::{
    app::AppState,
    connections::{ArrOptions, ConnectionTest, ConnectionTestRequest},
    connectors::{Service, arr::ArrKind},
    error::{ApiError, ApiResult, ErrorBody},
    settings::{
        AgentSettings, ClaudeSettings, DispatcharrSettings, GeneralSettings, JellyfinSettings,
        OpenAiSettings, OpenRouterSettings, ProwlarrSettings, QbittorrentSettings, RadarrSettings, Section,
        SettingsStore, SonarrSettings, TmdbSettings, secret_names,
    },
};

/// A secret is never returned; only whether it is set.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SecretState {
    pub is_set: bool,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TmdbView {
    #[serde(flatten)]
    pub settings: TmdbSettings,
    pub api_key: SecretState,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RadarrView {
    #[serde(flatten)]
    pub settings: RadarrSettings,
    pub api_key: SecretState,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SonarrView {
    #[serde(flatten)]
    pub settings: SonarrSettings,
    pub api_key: SecretState,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ProwlarrView {
    #[serde(flatten)]
    pub settings: ProwlarrSettings,
    pub api_key: SecretState,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct DispatcharrView {
    #[serde(flatten)]
    pub settings: DispatcharrSettings,
    pub api_key: SecretState,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct QbittorrentView {
    #[serde(flatten)]
    pub settings: QbittorrentSettings,
    /// The password: qBittorrent has no key.
    pub api_key: SecretState,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct JellyfinView {
    #[serde(flatten)]
    pub settings: JellyfinSettings,
    /// A Jellyfin access token is stored.
    pub connected: bool,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeView {
    #[serde(flatten)]
    pub settings: ClaudeSettings,
    /// The key of the API key mode. A subscription has none: the owner signs in with
    /// the provider's program, on the server.
    pub api_key: SecretState,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OpenAiView {
    #[serde(flatten)]
    pub settings: OpenAiSettings,
    /// The key of the API key mode. A subscription has none: the owner signs in on
    /// OpenAI's site, with a code the app shows.
    pub api_key: SecretState,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct OpenRouterView {
    #[serde(flatten)]
    pub settings: OpenRouterSettings,
    /// The key, obtained by the sign-in or entered by hand.
    pub api_key: SecretState,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SettingsView {
    pub general: GeneralSettings,
    pub tmdb: TmdbView,
    pub radarr: RadarrView,
    pub sonarr: SonarrView,
    pub jellyfin: JellyfinView,
    pub prowlarr: ProwlarrView,
    pub qbittorrent: QbittorrentView,
    pub dispatcharr: DispatcharrView,
    pub agent: AgentSettings,
    pub claude: ClaudeView,
    pub openai: OpenAiView,
    pub openrouter: OpenRouterView,
}

/// Body of `PATCH /settings/{section}`: a JSON merge patch. Only the fields sent change;
/// `null` resets a field. For `tmdb`, `radarr`, `sonarr`, `prowlarr` and `dispatcharr`, `apiKey` sets the key
/// (for `qbittorrent`, its password) and `null` removes it; the same goes for `claude` and `openai`, whose key serves the
/// `api_key` mode, and for `openrouter`.
/// For `jellyfin`, only `syncIntervalHours` can be changed.
/// `maxMovieSizeGb` and `maxSizePerHourGb` are written into Radarr and Sonarr, where
/// they hold for every title; they are saved only once the service took them.
#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPatch {
    pub language: Option<String>,
    pub daily_message_limit: Option<u32>,
    pub conversation_retention_days: Option<u32>,
    pub proposal_ttl_days: Option<u32>,
    pub region: Option<String>,
    pub url: Option<String>,
    pub api_key: Option<String>,
    pub quality_profile_id: Option<i32>,
    pub root_folder_path: Option<String>,
    pub anime_quality_profile_id: Option<i32>,
    pub anime_root_folder_path: Option<String>,
    pub min_free_space_gb: Option<u32>,
    /// `qbittorrent`: the user name.
    pub username: Option<String>,
    /// `radarr`: largest file of a film, written into Radarr.
    pub max_movie_size_gb: Option<f64>,
    /// `sonarr`: largest size of an hour of episode, written into Sonarr.
    pub max_size_per_hour_gb: Option<f64>,
    pub sync_interval_hours: Option<u32>,
    pub default_provider: Option<String>,
    /// `claude`, `openai`: `subscription` or `api_key`.
    pub mode: Option<String>,
    /// `claude`, `openai`: model of the conversations that do not name one.
    /// `openrouter`: one of `models`.
    pub default_model: Option<String>,
    /// `openrouter`: the models kept among OpenRouter's, at most 20.
    pub models: Option<Vec<String>>,
}

/// Jellyfin credentials. The password is used once and never stored.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct JellyfinConnectBody {
    #[schema(example = "http://media:8096")]
    pub url: String,
    pub username: String,
    #[schema(format = Password)]
    pub password: String,
}

async fn view(settings: &SettingsStore) -> ApiResult<SettingsView> {
    let is_set = |name: &'static str| async move {
        settings
            .secret_is_set(name)
            .await
            .map(|is_set| SecretState { is_set })
    };
    Ok(SettingsView {
        general: settings.load().await?,
        tmdb: TmdbView {
            settings: settings.load().await?,
            api_key: is_set(secret_names::TMDB_API_KEY).await?,
        },
        radarr: RadarrView {
            settings: settings.load().await?,
            api_key: is_set(secret_names::RADARR_API_KEY).await?,
        },
        sonarr: SonarrView {
            settings: settings.load().await?,
            api_key: is_set(secret_names::SONARR_API_KEY).await?,
        },
        jellyfin: jellyfin_view(settings, settings.load().await?).await?,
        prowlarr: ProwlarrView {
            settings: settings.load().await?,
            api_key: is_set(secret_names::PROWLARR_API_KEY).await?,
        },
        qbittorrent: QbittorrentView {
            settings: settings.load().await?,
            api_key: is_set(secret_names::QBITTORRENT_PASSWORD).await?,
        },
        dispatcharr: DispatcharrView {
            settings: settings.load().await?,
            api_key: is_set(secret_names::DISPATCHARR_API_KEY).await?,
        },
        agent: settings.load().await?,
        claude: ClaudeView {
            settings: settings.load().await?,
            api_key: is_set(secret_names::CLAUDE_API_KEY).await?,
        },
        openai: OpenAiView {
            settings: settings.load().await?,
            api_key: is_set(secret_names::OPENAI_API_KEY).await?,
        },
        openrouter: OpenRouterView {
            settings: settings.load().await?,
            api_key: is_set(secret_names::OPENROUTER_API_KEY).await?,
        },
    })
}

async fn jellyfin_view(settings: &SettingsStore, section: JellyfinSettings) -> ApiResult<JellyfinView> {
    Ok(JellyfinView {
        settings: section,
        connected: settings
            .secret_is_set(secret_names::JELLYFIN_ACCESS_TOKEN)
            .await?,
    })
}

/// What a member reads in place of an address that is set.
pub const HIDDEN_ADDRESS: &str = "hidden";

/// The settings as a member sees them: whether each service is set, not where it is.
/// The addresses read `hidden`, and the folders and accounts are left out: they would
/// map the owner's network.
fn for_member(mut view: SettingsView) -> SettingsView {
    let hide = |url: &mut Option<String>| {
        if url.is_some() {
            *url = Some(HIDDEN_ADDRESS.to_owned());
        }
    };
    hide(&mut view.radarr.settings.url);
    view.radarr.settings.root_folder_path = None;
    hide(&mut view.sonarr.settings.url);
    view.sonarr.settings.root_folder_path = None;
    view.sonarr.settings.anime_root_folder_path = None;
    hide(&mut view.prowlarr.settings.url);
    hide(&mut view.qbittorrent.settings.url);
    hide(&mut view.dispatcharr.settings.url);
    view.qbittorrent.settings.username = None;
    hide(&mut view.jellyfin.settings.url);
    view.jellyfin.settings.user_id = None;
    view.jellyfin.settings.user_name = None;
    view
}

#[utoipa::path(
    get, path = "/api/v1/settings", tag = "settings",
    description = "Every setting, without secrets: for each secret, only whether it is set. A member reads `hidden` in place of each address, and no folder or account name.",
    responses((status = 200, body = SettingsView), (status = 401, body = ErrorBody))
)]
pub async fn get_settings(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
) -> ApiResult<Json<SettingsView>> {
    let view = view(&state.settings).await?;
    Ok(Json(if profile.is_owner() {
        view
    } else {
        for_member(view)
    }))
}

#[utoipa::path(
    patch, path = "/api/v1/settings/{section}", tag = "settings",
    params(("section" = String, Path, description = "`general`, `tmdb`, `radarr`, `sonarr`, `jellyfin`, `prowlarr`, `qbittorrent`, `dispatcharr`, `agent`, `claude`, `openai` or `openrouter`")),
    request_body = SettingsPatch,
    responses(
        (status = 200, body = SettingsView, description = "All settings after the change"),
        (status = 400, body = ErrorBody, description = "`validation_failed`"),
        (status = 404, body = ErrorBody),
        (status = 422, body = ErrorBody, description = "`setting_missing`: a size limit without the service's address or key"),
        (status = 502, body = ErrorBody, description = "e.g. `radarr_unreachable`: the service did not take the size limit; the other fields are saved"),
    )
)]
pub async fn patch_section(
    State(state): State<AppState>,
    CurrentDevice(device): CurrentDevice,
    Path(section): Path<String>,
    ApiJson(patch): ApiJson<serde_json::Value>,
) -> ApiResult<Json<SettingsView>> {
    let settings = &state.settings;
    match section.as_str() {
        "general" => apply::<GeneralSettings>(settings, patch).await?,
        "tmdb" => apply::<TmdbSettings>(settings, patch).await?,
        "radarr" => patch_radarr(&state, patch).await?,
        "sonarr" => patch_sonarr(&state, patch).await?,
        "jellyfin" => apply::<JellyfinSettings>(settings, patch).await?,
        "prowlarr" => apply::<ProwlarrSettings>(settings, patch).await?,
        "qbittorrent" => apply::<QbittorrentSettings>(settings, patch).await?,
        "dispatcharr" => apply::<DispatcharrSettings>(settings, patch).await?,
        "agent" => apply::<AgentSettings>(settings, patch).await?,
        "claude" => apply::<ClaudeSettings>(settings, patch).await?,
        "openai" => apply::<OpenAiSettings>(settings, patch).await?,
        "openrouter" => apply::<OpenRouterSettings>(settings, patch).await?,
        _ => return Err(ApiError::not_found("Settings section")),
    }
    tracing::info!(section, device_id = %device.id, "settings changed");
    if section == "dispatcharr" {
        state.vod.settings_changed();
    }
    state.invalidate_status().await;
    Ok(Json(view(settings).await?))
}

async fn apply<S: Section>(settings: &SettingsStore, patch: serde_json::Value) -> ApiResult<()> {
    settings.patch::<S>(patch).await?;
    Ok(())
}

/// Radarr's section, then its size limit, which lives in Radarr: it is written there
/// when it changes, or when the address does. If Radarr does not take it, the other
/// fields stay saved and the limit goes back to what Radarr holds.
async fn patch_radarr(state: &AppState, patch: serde_json::Value) -> ApiResult<()> {
    let settings = &state.settings;
    let before: RadarrSettings = settings.load().await?;
    let after = settings.patch::<RadarrSettings>(patch).await?;
    let moved = after.url != before.url;
    let limit = after.max_movie_size_gb;
    if limit == before.max_movie_size_gb && !(moved && limit.is_some()) {
        return Ok(());
    }
    if let Err(error) = state.connections.set_movie_size_limit(limit).await {
        let max_movie_size_gb = if moved { None } else { before.max_movie_size_gb };
        settings
            .save(&RadarrSettings {
                max_movie_size_gb,
                ..after
            })
            .await?;
        state.invalidate_status().await;
        return Err(error.into());
    }
    Ok(())
}

/// Sonarr's section and its size limit, handled as for Radarr.
async fn patch_sonarr(state: &AppState, patch: serde_json::Value) -> ApiResult<()> {
    let settings = &state.settings;
    let before: SonarrSettings = settings.load().await?;
    let after = settings.patch::<SonarrSettings>(patch).await?;
    let moved = after.url != before.url;
    let limit = after.max_size_per_hour_gb;
    if limit == before.max_size_per_hour_gb && !(moved && limit.is_some()) {
        return Ok(());
    }
    // What was set at another address says nothing about this one.
    let previous = if moved { None } else { before.max_size_per_hour_gb };
    if let Err(error) = state.connections.set_size_per_hour_limit(limit, previous).await {
        settings
            .save(&SonarrSettings {
                max_size_per_hour_gb: previous,
                ..after
            })
            .await?;
        state.invalidate_status().await;
        return Err(error.into());
    }
    Ok(())
}

fn parse_service(raw: &str) -> ApiResult<Service> {
    Service::parse(raw).ok_or_else(|| ApiError::not_found("Service"))
}

fn parse_arr(raw: &str) -> ApiResult<ArrKind> {
    match parse_service(raw)? {
        Service::Radarr => Ok(ArrKind::Radarr),
        Service::Sonarr => Ok(ArrKind::Sonarr),
        _ => Err(ApiError::not_found("Service")),
    }
}

#[utoipa::path(
    post, path = "/api/v1/connections/{service}/test", tag = "settings",
    description = "Tests a service with the values sent, or the stored ones. A failing service gives `ok: false`, not an error status.",
    params(("service" = String, Path, description = "`tmdb`, `radarr`, `sonarr`, `jellyfin`, `prowlarr`, `qbittorrent` or `dispatcharr`")),
    request_body(content = Option<ConnectionTestRequest>, description = "Optional values to test instead of the stored ones"),
    responses((status = 200, body = ConnectionTest), (status = 400, body = ErrorBody), (status = 404, body = ErrorBody))
)]
pub async fn test_connection(
    State(state): State<AppState>,
    _device: CurrentDevice,
    Path(service): Path<String>,
    OptionalJson(request): OptionalJson<ConnectionTestRequest>,
) -> ApiResult<Json<ConnectionTest>> {
    let service = parse_service(&service)?;
    Ok(Json(state.connections.test(service, request).await?))
}

#[utoipa::path(
    get, path = "/api/v1/connections/{service}/options", tag = "settings",
    description = "Quality profiles and root folders with their free space, read live.",
    params(("service" = String, Path, description = "`radarr` or `sonarr`")),
    responses(
        (status = 200, body = ArrOptions),
        (status = 422, body = ErrorBody, description = "`setting_missing`"),
        (status = 502, body = ErrorBody, description = "e.g. `radarr_unreachable`"),
    )
)]
pub async fn arr_options(
    State(state): State<AppState>,
    _device: CurrentDevice,
    Path(service): Path<String>,
) -> ApiResult<Json<ArrOptions>> {
    let kind = parse_arr(&service)?;
    Ok(Json(state.connections.arr_options(kind).await?))
}

#[utoipa::path(
    post, path = "/api/v1/connections/jellyfin/connect", tag = "settings",
    description = "Signs in to Jellyfin, keeps the access token and forgets the password. The account becomes the owner's: their watch history comes from it, and the other people of the installation sign in to Askarr with their own account of this Jellyfin.",
    request_body = JellyfinConnectBody,
    responses(
        (status = 200, body = JellyfinView),
        (status = 400, body = ErrorBody),
        (status = 502, body = ErrorBody, description = "`jellyfin_unauthorized`, `jellyfin_unreachable`, …"),
    )
)]
pub async fn jellyfin_connect(
    State(state): State<AppState>,
    _device: CurrentDevice,
    ApiJson(body): ApiJson<JellyfinConnectBody>,
) -> ApiResult<Json<JellyfinView>> {
    if body.username.trim().is_empty() {
        return Err(ApiError::validation("username", "required"));
    }
    let section = state
        .connections
        .jellyfin_connect(&body.url, body.username.trim(), &body.password)
        .await?;
    // The owner's profile takes the name of the account they linked, unless they
    // already chose one.
    if let Some(name) = &section.user_name {
        state.profiles.name_owner_if_unnamed(name).await?;
    }
    state.invalidate_status().await;
    // The watch history is imported right away, in the background.
    state.jellyfin_import.request();
    Ok(Json(jellyfin_view(&state.settings, section).await?))
}

#[utoipa::path(
    delete, path = "/api/v1/connections/jellyfin", tag = "settings",
    description = "Closes the Jellyfin session and forgets the token.",
    responses((status = 200, body = JellyfinView))
)]
pub async fn jellyfin_disconnect(
    State(state): State<AppState>,
    _device: CurrentDevice,
) -> ApiResult<Json<JellyfinView>> {
    let section = state.connections.jellyfin_disconnect().await?;
    state.invalidate_status().await;
    Ok(Json(jellyfin_view(&state.settings, section).await?))
}
