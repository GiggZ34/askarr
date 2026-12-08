//! The titles a person keeps to watch (docs/conception/05-api.md, section 2).

use axum::{Json, extract::State, http::StatusCode};

use super::extract::{CurrentProfile, TitlePath};
use crate::{
    app::AppState,
    error::{ApiResult, ErrorBody},
    watchlist::WatchlistView,
};

#[utoipa::path(
    get, path = "/api/v1/me/watchlist", tag = "titles",
    description = "The titles the profile of the request keeps to watch, the last kept first, each with the subscriptions of the profile that include it.",
    responses((status = 200, body = WatchlistView), (status = 401, body = ErrorBody))
)]
pub async fn get_watchlist(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
) -> ApiResult<Json<WatchlistView>> {
    Ok(Json(state.watchlist.list(&profile.id).await?))
}

#[utoipa::path(
    put, path = "/api/v1/me/watchlist/{mediaType}/{tmdbId}", tag = "titles",
    description = "Keeps a title to watch. Keeping it again changes nothing.",
    params(
        ("mediaType" = String, Path, description = "`movie` or `tv`"),
        ("tmdbId" = i32, Path, description = "TMDB id"),
    ),
    responses(
        (status = 204),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody, description = "`watchlist_full`: 500 titles already"),
        (status = 422, body = ErrorBody, description = "`setting_missing`: no TMDB key"),
        (status = 502, body = ErrorBody),
    )
)]
pub async fn keep(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
    TitlePath { media_type, tmdb_id }: TitlePath,
) -> ApiResult<StatusCode> {
    state.watchlist.add(&profile.id, media_type, tmdb_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    delete, path = "/api/v1/me/watchlist/{mediaType}/{tmdbId}", tag = "titles",
    description = "Takes a title off the list. Taking off one that is not there changes nothing.",
    params(
        ("mediaType" = String, Path, description = "`movie` or `tv`"),
        ("tmdbId" = i32, Path, description = "TMDB id"),
    ),
    responses((status = 204), (status = 404, body = ErrorBody))
)]
pub async fn drop_title(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
    TitlePath { media_type, tmdb_id }: TitlePath,
) -> ApiResult<StatusCode> {
    state.watchlist.remove(&profile.id, media_type, tmdb_id).await?;
    Ok(StatusCode::NO_CONTENT)
}
