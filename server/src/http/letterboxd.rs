//! The Letterboxd accounts a profile follows (docs/conception/05-api.md, section 2).

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use serde::Deserialize;
use utoipa::ToSchema;

use super::extract::{ApiJson, CurrentProfile};
use crate::{
    app::AppState,
    error::{ApiResult, ErrorBody},
    letterboxd::FollowedList,
};

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FollowRequest {
    /// A Letterboxd name, `@name`, or the link to the profile.
    pub username: String,
}

#[utoipa::path(
    get, path = "/api/v1/me/letterboxd", tag = "pairing",
    description = "The Letterboxd accounts the profile of the request follows, with how many of their reviews are kept. The agent reads those reviews when it reads a film.",
    responses((status = 200, body = FollowedList), (status = 401, body = ErrorBody))
)]
pub async fn followed(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
) -> ApiResult<Json<FollowedList>> {
    Ok(Json(state.letterboxd.followed(&profile.id).await?))
}

#[utoipa::path(
    post, path = "/api/v1/me/letterboxd", tag = "pairing",
    description = "Follows a Letterboxd account once its public feed is read, and keeps its reviews. The feeds are read again every six hours.",
    request_body = FollowRequest,
    responses(
        (status = 201, body = FollowedList),
        (status = 400, body = ErrorBody, description = "`validation_failed`: not a Letterboxd name"),
        (status = 401, body = ErrorBody),
        (status = 404, body = ErrorBody, description = "`letterboxd_user_unknown`"),
        (status = 409, body = ErrorBody, description = "`letterboxd_too_many`: 50 accounts at most"),
        (status = 502, body = ErrorBody, description = "`letterboxd_unreachable`"),
    )
)]
pub async fn follow(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
    ApiJson(body): ApiJson<FollowRequest>,
) -> ApiResult<(StatusCode, Json<FollowedList>)> {
    let list = state.letterboxd.follow(&profile.id, &body.username).await?;
    Ok((StatusCode::CREATED, Json(list)))
}

#[utoipa::path(
    delete, path = "/api/v1/me/letterboxd/{username}", tag = "pairing",
    description = "Stops following a Letterboxd account. Its reviews are no longer kept once nobody follows it.",
    params(("username" = String, Path)),
    responses((status = 200, body = FollowedList), (status = 401, body = ErrorBody))
)]
pub async fn unfollow(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
    Path(username): Path<String>,
) -> ApiResult<Json<FollowedList>> {
    Ok(Json(state.letterboxd.unfollow(&profile.id, &username).await?))
}
