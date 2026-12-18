//! Server identity, health, pairing and devices (docs/conception/05-api.md, section 2).

use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header::HOST},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use super::extract::{ApiJson, ClientIp, CurrentDevice, CurrentProfile};
use crate::{
    app::AppState,
    auth::{NewPairingCode, PairingRequest},
    error::{ApiError, ApiResult, ErrorBody},
    profiles::Profile,
    server_key::is_challenge,
    store::entities::device,
};

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    /// Stable id of this installation. The app checks it before sending its token.
    pub server_id: String,
    pub version: String,
    pub min_app_version: String,
    /// The public key of this installation, base64url (32 bytes, Ed25519).
    pub identity_key: String,
    /// With `challenge`: its signature, base64url (64 bytes), of
    /// `askarr server proof v1` + newline + serverId + newline + challenge.
    pub proof: Option<String>,
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ServerInfoParams {
    /// Random base64url text, 16 to 128 characters, chosen by the phone: the server
    /// signs it to prove who it is.
    pub challenge: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Health {
    #[schema(example = "ok")]
    pub status: String,
    #[schema(example = "ok")]
    pub database: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Ios,
    Android,
}

impl Platform {
    pub fn as_str(self) -> &'static str {
        match self {
            Platform::Ios => "ios",
            Platform::Android => "android",
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PairingBody {
    /// The 8-symbol code, with or without the dash.
    #[schema(example = "K7M2-9QXD")]
    pub code: String,
    #[schema(example = "iPhone")]
    pub device_name: String,
    pub platform: Platform,
    #[schema(example = "1.0.0")]
    pub app_version: String,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub app_version: String,
    pub created_at: DateTime<Utc>,
    pub last_seen_at: DateTime<Utc>,
    /// True for the device making the request.
    pub current: bool,
    pub profile_id: String,
    /// Name of its profile. Empty: an owner without a Jellyfin account.
    pub profile_name: String,
}

impl Device {
    pub(super) fn from_model(model: device::Model, current_id: Option<&str>, profile_name: &str) -> Self {
        Self {
            current: current_id == Some(model.id.as_str()),
            profile_name: profile_name.to_owned(),
            profile_id: model.profile_id,
            id: model.id,
            name: model.name,
            platform: model.platform,
            app_version: model.app_version,
            created_at: model.created_at.and_utc(),
            last_seen_at: model.last_seen_at.and_utc(),
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PairedServer {
    pub server_id: String,
    pub version: String,
    /// The public key the app keeps, to check the server's proofs later.
    pub identity_key: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PairingResponse {
    /// The owner's profile, or the member's an invitation code led to.
    pub profile: Profile,
    pub device: Device,
    /// Device token. Returned once; store it in the system keychain.
    pub token: String,
    pub server: PairedServer,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct PairingCode {
    #[schema(example = "K7M2-9QXD")]
    pub code: String,
    pub expires_at: DateTime<Utc>,
    /// Content of the QR code: `askarr://pair?url=<address>&code=<code>`.
    pub qr_content: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RenameBody {
    pub name: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct DeviceList {
    pub items: Vec<Device>,
}

#[utoipa::path(
    get, path = "/api/v1/server", tag = "pairing",
    description = "Identifies the server. No token needed: the app calls it to check an address. With `challenge`, the server signs it with the key of this installation: the app checks the signature with the key it kept at pairing before it sends its token.",
    security(()),
    params(ServerInfoParams),
    responses((status = 200, body = ServerInfo), (status = 400, body = ErrorBody, description = "`validation_failed`: a challenge that is not base64url of 16 to 128 characters"))
)]
pub async fn server_info(
    State(state): State<AppState>,
    Query(params): Query<ServerInfoParams>,
) -> ApiResult<Json<ServerInfo>> {
    let proof = match params.challenge.as_deref() {
        Some(challenge) if is_challenge(challenge) => {
            Some(state.server_key.prove(&state.server_id, challenge))
        }
        Some(_) => {
            return Err(ApiError::validation(
                "challenge",
                "expected base64url of 16 to 128 characters",
            ));
        }
        None => None,
    };
    Ok(Json(ServerInfo {
        server_id: state.server_id.clone(),
        version: super::SERVER_VERSION.to_owned(),
        min_app_version: super::MIN_APP_VERSION.to_owned(),
        identity_key: state.server_key.public_key().to_owned(),
        proof,
    }))
}

#[utoipa::path(
    get, path = "/api/v1/health", tag = "pairing",
    description = "Health probe of the server and its database. No token needed, no detail.",
    security(()),
    responses((status = 200, body = Health), (status = 503, body = Health))
)]
pub async fn health(State(state): State<AppState>) -> (StatusCode, Json<Health>) {
    match state.db.ping().await {
        Ok(()) => (
            StatusCode::OK,
            Json(Health {
                status: "ok".into(),
                database: "ok".into(),
            }),
        ),
        Err(e) => {
            tracing::error!(error = %e, "database ping failed");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(Health {
                    status: "degraded".into(),
                    database: "unreachable".into(),
                }),
            )
        }
    }
}

#[utoipa::path(
    post, path = "/api/v1/pairing", tag = "pairing",
    description = "Exchanges a one-time code for a device token: a device of the owner, or of the member an invitation code leads to.",
    security(()),
    request_body = PairingBody,
    responses(
        (status = 200, body = PairingResponse),
        (status = 400, body = ErrorBody, description = "`pairing_code_invalid` or `validation_failed`"),
        (status = 429, body = ErrorBody, description = "`too_many_attempts`"),
    )
)]
pub async fn pair(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    ApiJson(body): ApiJson<PairingBody>,
) -> ApiResult<Json<PairingResponse>> {
    let platform = body.platform.as_str();
    let (device, token) = state
        .auth
        .pair(
            PairingRequest {
                code: body.code,
                device_name: body.device_name,
                platform: platform.to_owned(),
                app_version: body.app_version,
            },
            ip,
        )
        .await?;
    tracing::info!(device_id = %device.id, platform, "device paired");
    let Some(profile) = state.profiles.active(&device.profile_id).await? else {
        return Err(ApiError::not_found("Profile"));
    };
    Ok(Json(PairingResponse {
        device: Device::from_model(device, None, &profile.name),
        profile,
        token,
        server: PairedServer {
            identity_key: state.server_key.public_key().to_owned(),
            server_id: state.server_id.clone(),
            version: super::SERVER_VERSION.to_owned(),
        },
    }))
}

#[utoipa::path(
    post, path = "/api/v1/pairing/codes", tag = "pairing",
    description = "Creates a code to pair another device of the owner. Valid 10 minutes, once. Owner only.",
    responses(
        (status = 200, body = PairingCode),
        (status = 401, body = ErrorBody),
        (status = 403, body = ErrorBody, description = "`owner_only`"),
    )
)]
pub async fn create_code(
    State(state): State<AppState>,
    CurrentDevice(current): CurrentDevice,
    headers: HeaderMap,
) -> ApiResult<Json<PairingCode>> {
    let code = state.auth.create_code(&current.id).await?;
    tracing::info!(device_id = %current.id, "pairing code created by a device");
    Ok(Json(code_view(&state, &headers, code)))
}

/// A code as the app shows it, with the QR content that carries the server's address.
pub(super) fn code_view(state: &AppState, headers: &HeaderMap, code: NewPairingCode) -> PairingCode {
    // The address the phone itself uses, unless the server knows its public address.
    let address = state.config.public_url.clone().unwrap_or_else(|| {
        let host = headers
            .get(HOST)
            .and_then(|h| h.to_str().ok())
            .unwrap_or("localhost");
        format!("http://{host}")
    });
    PairingCode {
        qr_content: super::pairing_link(&address, &code.code),
        code: code.code,
        expires_at: code.expires_at.and_utc(),
    }
}

#[utoipa::path(
    get, path = "/api/v1/devices", tag = "pairing",
    description = "The devices that still work: all of them for the owner, their own for a member.",
    responses((status = 200, body = DeviceList), (status = 401, body = ErrorBody))
)]
pub async fn list_devices(
    State(state): State<AppState>,
    CurrentDevice(current): CurrentDevice,
    profile: CurrentProfile,
) -> ApiResult<Json<DeviceList>> {
    let devices = state.auth.list_devices(profile.devices_scope()).await?;
    let names = state.profiles.names().await?;
    Ok(Json(DeviceList {
        items: devices
            .into_iter()
            .map(|d| {
                let name = names.get(&d.profile_id).map_or("", String::as_str);
                Device::from_model(d, Some(&current.id), name)
            })
            .collect(),
    }))
}

#[utoipa::path(
    patch, path = "/api/v1/devices/{id}", tag = "pairing",
    description = "Renames a device. A member can only rename their own.",
    params(("id" = String, Path)),
    request_body = RenameBody,
    responses((status = 200, body = Device), (status = 404, body = ErrorBody))
)]
pub async fn rename_device(
    State(state): State<AppState>,
    CurrentDevice(current): CurrentDevice,
    profile: CurrentProfile,
    Path(id): Path<String>,
    ApiJson(body): ApiJson<RenameBody>,
) -> ApiResult<Json<Device>> {
    let device = state
        .auth
        .rename_device(&id, &body.name, profile.devices_scope())
        .await?;
    let names = state.profiles.names().await?;
    let name = names.get(&device.profile_id).map_or("", String::as_str);
    Ok(Json(Device::from_model(device, Some(&current.id), name)))
}

#[utoipa::path(
    delete, path = "/api/v1/devices/{id}", tag = "pairing",
    description = "Revokes a device. Its token stops working at once. A member can only revoke their own.",
    params(("id" = String, Path)),
    responses((status = 204), (status = 404, body = ErrorBody))
)]
pub async fn revoke_device(
    State(state): State<AppState>,
    CurrentDevice(current): CurrentDevice,
    profile: CurrentProfile,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    state.auth.revoke_device(&id, profile.devices_scope()).await?;
    tracing::info!(device_id = %id, by = %current.id, "device revoked");
    Ok(StatusCode::NO_CONTENT)
}
