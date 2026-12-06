//! What a person states of their own taste (docs/conception/05-api.md, section 2).

use axum::{Json, extract::State};

use super::extract::{ApiJson, CurrentProfile};
use crate::{
    app::AppState,
    error::{ApiError, ApiResult, ErrorBody},
    preferences::{Preferences, PreferencesError},
};

impl From<PreferencesError> for ApiError {
    fn from(err: PreferencesError) -> Self {
        match err {
            PreferencesError::Invalid { field, reason } => ApiError::validation(field, reason),
            PreferencesError::Db(e) => e.into(),
        }
    }
}

#[utoipa::path(
    get, path = "/api/v1/me/preferences", tag = "pairing",
    description = "What the profile of the request stated of its own taste. The defaults, which say nothing, when it stated nothing. For every profile.",
    responses((status = 200, body = Preferences), (status = 401, body = ErrorBody))
)]
pub async fn get_preferences(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
) -> ApiResult<Json<Preferences>> {
    Ok(Json(state.preferences.of(&profile.id).await?))
}

#[utoipa::path(
    put, path = "/api/v1/me/preferences", tag = "pairing",
    description = "Replaces what the profile of the request stated of its own taste: a few words, genres liked and avoided, what it watches, the audience, the longest film and the earliest year accepted. Every field is optional. The agent receives it with each message of a conversation, for every person the conversation is for.",
    request_body = Preferences,
    responses(
        (status = 200, body = Preferences),
        (status = 400, body = ErrorBody, description = "`validation_failed`: more than 600 characters, a genre both liked and avoided, a number out of range"),
        (status = 401, body = ErrorBody),
    )
)]
pub async fn put_preferences(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
    ApiJson(body): ApiJson<Preferences>,
) -> ApiResult<Json<Preferences>> {
    Ok(Json(state.preferences.save(&profile.id, body).await?))
}
