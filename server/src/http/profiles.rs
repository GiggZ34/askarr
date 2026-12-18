//! Profiles: who is using the app, signing in with a Jellyfin account, and the owner's
//! view of the people of the installation (docs/conception/05-api.md, section 2).

use std::collections::HashMap;

use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::{
    extract::{ApiJson, ClientIp, CurrentDevice, CurrentProfile},
    pairing::{Device, PairedServer, PairingCode, Platform, code_view},
};
use crate::{
    app::AppState,
    auth::NewDevice,
    error::{ApiError, ApiResult, ErrorBody},
    profiles::{self, Person, Profile, ProfileError},
};

/// The device making the request and the profile it belongs to.
#[derive(Debug, Serialize, ToSchema)]
pub struct Me {
    pub profile: Profile,
    pub device: Device,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JellyfinSessionBody {
    /// Name of the person's account in the Jellyfin of the installation.
    pub username: String,
    /// Sent on to Jellyfin and forgotten.
    pub password: String,
    #[schema(example = "iPhone")]
    pub device_name: String,
    pub platform: Platform,
    #[schema(example = "1.0.0")]
    pub app_version: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct SessionResponse {
    pub profile: Profile,
    pub device: Device,
    /// Device token. Returned once; store it in the system keychain.
    pub token: String,
    pub server: PairedServer,
}

/// A profile and how many of its devices still work.
#[derive(Debug, Serialize, ToSchema)]
pub struct ProfileEntry {
    #[serde(flatten)]
    pub profile: Profile,
    pub devices: usize,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ProfileList {
    pub items: Vec<ProfileEntry>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PeopleList {
    pub items: Vec<Person>,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewProfile {
    /// The name the person goes by. Free among the profiles.
    pub name: String,
}

/// A profile the owner just created, and the code its person joins with.
#[derive(Debug, Serialize, ToSchema)]
pub struct ProfileInvitation {
    pub profile: Profile,
    pub code: PairingCode,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct JellyfinLinkBody {
    /// Name of the person's account in the Jellyfin of the installation.
    pub username: String,
    /// Sent on to Jellyfin and forgotten.
    pub password: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MeChange {
    /// The name the others see, and mention.
    pub name: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProfileChange {
    /// The owner declares this profile as another one of theirs: it may then run on
    /// their subscriptions.
    pub owners_own: bool,
}

#[utoipa::path(
    get, path = "/api/v1/me", tag = "pairing",
    description = "The profile and the device of the request. The owner's profile holds the account: connections, models, devices and profiles.",
    responses((status = 200, body = Me), (status = 401, body = ErrorBody))
)]
pub async fn me(CurrentDevice(device): CurrentDevice, CurrentProfile(profile): CurrentProfile) -> Json<Me> {
    let current = device.id.clone();
    Json(Me {
        device: Device::from_model(device, Some(&current), &profile.name),
        profile,
    })
}

#[utoipa::path(
    patch, path = "/api/v1/me", tag = "pairing",
    description = "Renames the profile of the request. Two profiles never share a name, whatever its case.",
    request_body = MeChange,
    responses(
        (status = 200, body = Profile),
        (status = 400, body = ErrorBody, description = "`validation_failed`: an empty name"),
        (status = 401, body = ErrorBody),
        (status = 409, body = ErrorBody, description = "`profile_name_taken`"),
    )
)]
pub async fn change_me(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
    ApiJson(body): ApiJson<MeChange>,
) -> ApiResult<Json<Profile>> {
    if body.name.trim().is_empty() {
        return Err(ApiError::validation("name", "required"));
    }
    let renamed = state.profiles.rename(&profile.id, &body.name).await?;
    tracing::info!(profile_id = %profile.id, "profile renamed");
    Ok(Json(renamed))
}

#[utoipa::path(
    delete, path = "/api/v1/me", tag = "pairing",
    description = "Erases the profile of the request for good, at the person's own request: the conversations they opened, what they wrote in others', their proposals, records, list to watch, subscriptions, preferences and devices. The journal of additions keeps its entries. Not for the owner: their account is the installation.",
    responses(
        (status = 204),
        (status = 400, body = ErrorBody, description = "`validation_failed`: the owner's profile"),
        (status = 401, body = ErrorBody),
    )
)]
pub async fn erase_me(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
) -> ApiResult<StatusCode> {
    if profile.is_owner() {
        return Err(ProfileError::Owner.into());
    }
    state.profiles.erase(&profile.id).await?;
    // The session of their Jellyfin account goes with them.
    state
        .settings
        .delete_secret(&profiles::jellyfin_token_secret(&profile.id))
        .await?;
    tracing::info!(profile_id = %profile.id, "profile erased at its own request");
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    get, path = "/api/v1/people", tag = "pairing",
    description = "The other people of the household, by name: those a conversation can be shared with by mentioning them. Removed profiles are left out. For every profile.",
    responses((status = 200, body = PeopleList), (status = 401, body = ErrorBody))
)]
pub async fn people(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
) -> ApiResult<Json<PeopleList>> {
    Ok(Json(PeopleList {
        items: state.profiles.others(&profile.id).await?,
    }))
}

#[utoipa::path(
    post, path = "/api/v1/session/jellyfin", tag = "pairing",
    description = "Signs a person in with their account of the installation's Jellyfin, and gives their phone a device token. The first sign-in creates their profile. The password is only sent on to Jellyfin. The owner pairs with a code instead.",
    security(()),
    request_body = JellyfinSessionBody,
    responses(
        (status = 200, body = SessionResponse),
        (status = 400, body = ErrorBody, description = "`validation_failed`"),
        (status = 403, body = ErrorBody, description = "`owner_uses_pairing_code` (this Jellyfin account is the owner's) or `profile_removed`"),
        (status = 422, body = ErrorBody, description = "`setting_missing`: the owner has not connected Jellyfin"),
        (status = 429, body = ErrorBody, description = "`too_many_attempts`"),
        (status = 502, body = ErrorBody, description = "`jellyfin_unauthorized` (wrong name or password), `jellyfin_unreachable`, …"),
    )
)]
pub async fn jellyfin_session(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    ApiJson(body): ApiJson<JellyfinSessionBody>,
) -> ApiResult<Json<SessionResponse>> {
    let username = body.username.trim();
    if username.is_empty() || username.chars().count() > profiles::MAX_NAME_CHARS {
        return Err(ApiError::validation("username", "required"));
    }
    let device = NewDevice {
        device_name: body.device_name,
        platform: body.platform.as_str().to_owned(),
        app_version: body.app_version,
    };
    // Before the password goes anywhere: what the phone says of itself, then the
    // number of attempts from its address.
    state.auth.check_device(&device)?;
    state.auth.check_rate(ip)?;

    let signed_in = state
        .connections
        .jellyfin_sign_in(username, &body.password)
        .await?;
    if signed_in.is_owner {
        state
            .connections
            .jellyfin_close(username, &signed_in.access_token)
            .await;
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "owner_uses_pairing_code",
            "This Jellyfin account is the owner's: pair this phone with a code.",
        ));
    }
    let profile = match state
        .profiles
        .member_for(&signed_in.user_id, &signed_in.user_name)
        .await
    {
        Ok(profile) => profile,
        Err(error) => {
            state
                .connections
                .jellyfin_close(username, &signed_in.access_token)
                .await;
            return Err(error.into());
        }
    };
    state
        .settings
        .set_secret(
            &profiles::jellyfin_token_secret(&profile.id),
            &signed_in.access_token,
        )
        .await?;
    let (device, token) = state.auth.add_device(&profile.id, device).await?;
    tracing::info!(profile_id = %profile.id, device_id = %device.id, "signed in with Jellyfin");
    // The watch history of a new profile is imported right away, in the background.
    state.jellyfin_import.request();
    Ok(Json(SessionResponse {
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
    get, path = "/api/v1/profiles", tag = "pairing",
    description = "The people of the installation, the owner first. Removed profiles are included. Owner only.",
    responses((status = 200, body = ProfileList), (status = 403, body = ErrorBody, description = "`owner_only`"))
)]
pub async fn list_profiles(State(state): State<AppState>) -> ApiResult<Json<ProfileList>> {
    let mut devices: HashMap<String, usize> = HashMap::new();
    for device in state.auth.list_devices(None).await? {
        *devices.entry(device.profile_id).or_default() += 1;
    }
    let items = state
        .profiles
        .list()
        .await?
        .into_iter()
        .map(|profile| ProfileEntry {
            devices: devices.get(&profile.id).copied().unwrap_or(0),
            profile,
        })
        .collect();
    Ok(Json(ProfileList { items }))
}

#[utoipa::path(
    delete, path = "/api/v1/profiles/{id}", tag = "pairing",
    description = "Removes a member: their devices stop working at once and their Jellyfin account cannot sign in. Their records and conversations are kept. Owner only.",
    params(("id" = String, Path)),
    responses(
        (status = 204),
        (status = 400, body = ErrorBody, description = "`validation_failed`: the owner's profile"),
        (status = 403, body = ErrorBody, description = "`owner_only`"),
        (status = 404, body = ErrorBody),
    )
)]
pub async fn remove_profile(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<StatusCode> {
    state.profiles.remove(&id).await?;
    tracing::info!(profile_id = %id, "profile removed");
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    patch, path = "/api/v1/profiles/{id}", tag = "pairing",
    description = "Declares a member as another profile of the owner, or takes that back. Such a profile keeps its own records and conversations, and may use the providers that run on the owner's subscriptions: a subscription is its holder's alone, so this is for the owner's own profiles only. Owner only.",
    params(("id" = String, Path)),
    request_body = ProfileChange,
    responses(
        (status = 204),
        (status = 400, body = ErrorBody, description = "`validation_failed`: the owner's profile"),
        (status = 403, body = ErrorBody, description = "`owner_only`"),
        (status = 404, body = ErrorBody),
    )
)]
pub async fn change_profile(
    State(state): State<AppState>,
    Path(id): Path<String>,
    ApiJson(body): ApiJson<ProfileChange>,
) -> ApiResult<StatusCode> {
    state.profiles.set_owners_own(&id, body.owners_own).await?;
    tracing::info!(profile_id = %id, owners_own = body.owners_own, "profile declared as the owner's own, or not");
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post, path = "/api/v1/profiles/{id}/restore", tag = "pairing",
    description = "Lets a removed member sign in again. Owner only.",
    params(("id" = String, Path)),
    responses(
        (status = 204),
        (status = 403, body = ErrorBody, description = "`owner_only`"),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody, description = "`profile_name_taken`: someone took the name meanwhile"),
    )
)]
pub async fn restore_profile(State(state): State<AppState>, Path(id): Path<String>) -> ApiResult<StatusCode> {
    state.profiles.restore(&id).await?;
    tracing::info!(profile_id = %id, "profile restored");
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post, path = "/api/v1/profiles", tag = "pairing",
    description = "Creates a member's profile for someone who joins without Jellyfin, and a code that leads to it: valid 10 minutes, once. Owner only.",
    request_body = NewProfile,
    responses(
        (status = 200, body = ProfileInvitation),
        (status = 400, body = ErrorBody, description = "`validation_failed`: an empty name"),
        (status = 403, body = ErrorBody, description = "`owner_only`"),
        (status = 409, body = ErrorBody, description = "`profile_name_taken`"),
    )
)]
pub async fn invite_profile(
    State(state): State<AppState>,
    CurrentDevice(current): CurrentDevice,
    headers: HeaderMap,
    ApiJson(body): ApiJson<NewProfile>,
) -> ApiResult<Json<ProfileInvitation>> {
    if body.name.trim().is_empty() {
        return Err(ApiError::validation("name", "required"));
    }
    let profile = state.profiles.invite(&body.name).await?;
    let code = state.auth.create_invitation(&current.id, &profile.id).await?;
    tracing::info!(profile_id = %profile.id, "profile created, with an invitation code");
    Ok(Json(ProfileInvitation {
        code: code_view(&state, &headers, code),
        profile,
    }))
}

#[utoipa::path(
    post, path = "/api/v1/profiles/{id}/invitation", tag = "pairing",
    description = "A new code that leads to a member's profile, to add one of their phones. Their earlier codes stop working. Owner only.",
    params(("id" = String, Path)),
    responses(
        (status = 200, body = PairingCode),
        (status = 400, body = ErrorBody, description = "`validation_failed`: the owner's profile"),
        (status = 403, body = ErrorBody, description = "`owner_only`"),
        (status = 404, body = ErrorBody, description = "Unknown or removed profile"),
    )
)]
pub async fn new_invitation(
    State(state): State<AppState>,
    CurrentDevice(current): CurrentDevice,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> ApiResult<Json<PairingCode>> {
    let Some(profile) = state.profiles.active(&id).await? else {
        return Err(ProfileError::NotFound.into());
    };
    if profile.is_owner() {
        return Err(ProfileError::Owner.into());
    }
    let code = state.auth.create_invitation(&current.id, &profile.id).await?;
    tracing::info!(profile_id = %profile.id, "invitation code created");
    Ok(Json(code_view(&state, &headers, code)))
}

#[utoipa::path(
    post, path = "/api/v1/me/jellyfin", tag = "pairing",
    description = "Links the member's profile to their account of the installation's Jellyfin. Their ratings, reviews and conversations stay; what the account watched is imported next. The password is only sent on to Jellyfin. Not for the owner: their account is the one of the Jellyfin connection.",
    request_body = JellyfinLinkBody,
    responses(
        (status = 200, body = Profile),
        (status = 400, body = ErrorBody, description = "`validation_failed`: an empty name, or the owner's profile"),
        (status = 401, body = ErrorBody),
        (status = 403, body = ErrorBody, description = "`jellyfin_account_is_owners`"),
        (status = 409, body = ErrorBody, description = "`jellyfin_account_taken`, or `jellyfin_already_linked`: this profile has another account"),
        (status = 422, body = ErrorBody, description = "`setting_missing`: the owner has not connected Jellyfin"),
        (status = 429, body = ErrorBody, description = "`too_many_attempts`"),
        (status = 502, body = ErrorBody, description = "`jellyfin_unauthorized` (wrong name or password), `jellyfin_unreachable`, …"),
    )
)]
pub async fn link_jellyfin(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    CurrentProfile(profile): CurrentProfile,
    ApiJson(body): ApiJson<JellyfinLinkBody>,
) -> ApiResult<Json<Profile>> {
    if profile.is_owner() {
        return Err(ProfileError::Owner.into());
    }
    let username = body.username.trim();
    if username.is_empty() || username.chars().count() > profiles::MAX_NAME_CHARS {
        return Err(ApiError::validation("username", "required"));
    }
    state.auth.check_rate(ip)?;
    let signed_in = state
        .connections
        .jellyfin_sign_in(username, &body.password)
        .await?;
    if signed_in.is_owner {
        state
            .connections
            .jellyfin_close(username, &signed_in.access_token)
            .await;
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            "jellyfin_account_is_owners",
            "This Jellyfin account is the owner's.",
        ));
    }
    let linked = match state
        .profiles
        .link_jellyfin(&profile.id, &signed_in.user_id, &signed_in.user_name)
        .await
    {
        Ok(linked) => linked,
        Err(error) => {
            state
                .connections
                .jellyfin_close(username, &signed_in.access_token)
                .await;
            return Err(error.into());
        }
    };
    state
        .settings
        .set_secret(
            &profiles::jellyfin_token_secret(&profile.id),
            &signed_in.access_token,
        )
        .await?;
    tracing::info!(profile_id = %profile.id, "profile linked to a Jellyfin account");
    // What the account watched is imported right away, in the background.
    state.jellyfin_import.request();
    Ok(Json(linked))
}
