//! Streaming subscriptions and where to watch a title (docs/conception/05-api.md,
//! section 2).

use axum::{
    Json,
    extract::{Query, State},
};
use serde::Deserialize;
use utoipa::IntoParams;

use super::extract::{ApiJson, CurrentProfile, TitlePath};
use crate::{
    app::AppState,
    error::{ApiResult, ErrorBody},
    streaming::{Country, StreamingChoice, StreamingPlatform, StreamingView, WatchOptions},
};

#[utoipa::path(
    get, path = "/api/v1/me/streaming", tag = "pairing",
    description = "The streaming platforms the profile of the request subscribes to, each in its country, and the country it watches from. For every profile.",
    responses((status = 200, body = StreamingView), (status = 401, body = ErrorBody))
)]
pub async fn get_streaming(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
) -> ApiResult<Json<StreamingView>> {
    Ok(Json(state.streaming.view(&profile.id).await?))
}

#[utoipa::path(
    put, path = "/api/v1/me/streaming", tag = "pairing",
    description = "Replaces the subscriptions of the profile of the request, its country, and whether the agent proposes only what they include. The agent is told of them with each message.",
    request_body = StreamingChoice,
    responses(
        (status = 200, body = StreamingView),
        (status = 400, body = ErrorBody, description = "`validation_failed`: a country code that is not two capital letters, more than 60 subscriptions"),
        (status = 401, body = ErrorBody),
    )
)]
pub async fn put_streaming(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
    ApiJson(body): ApiJson<StreamingChoice>,
) -> ApiResult<Json<StreamingView>> {
    Ok(Json(state.streaming.save(&profile.id, body).await?))
}

#[utoipa::path(
    get, path = "/api/v1/streaming/countries", tag = "titles",
    description = "The countries TMDB knows the streaming platforms of, by name.",
    responses(
        (status = 200, body = Vec<Country>),
        (status = 422, body = ErrorBody, description = "`setting_missing`: no TMDB key"),
        (status = 502, body = ErrorBody),
    )
)]
pub async fn countries(State(state): State<AppState>) -> ApiResult<Json<Vec<Country>>> {
    Ok(Json(state.streaming.countries().await?))
}

#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PlatformsParams {
    /// Two-letter code, such as `US`.
    pub country: String,
}

#[utoipa::path(
    get, path = "/api/v1/streaming/platforms", tag = "titles",
    description = "The streaming platforms of a country, the most watched first.",
    params(PlatformsParams),
    responses(
        (status = 200, body = Vec<StreamingPlatform>),
        (status = 400, body = ErrorBody),
        (status = 422, body = ErrorBody, description = "`setting_missing`: no TMDB key"),
        (status = 502, body = ErrorBody),
    )
)]
pub async fn platforms(
    State(state): State<AppState>,
    Query(params): Query<PlatformsParams>,
) -> ApiResult<Json<Vec<StreamingPlatform>>> {
    Ok(Json(state.streaming.platforms(&params.country).await?))
}

#[utoipa::path(
    get, path = "/api/v1/titles/{mediaType}/{tmdbId}/watch", tag = "titles",
    description = "Where the profile of the request can watch a title: its subscriptions first, those of other countries included, then the other offers of its country. From JustWatch, through TMDB. `vod` is set when the title is offered as video on demand, through Dispatcharr.",
    params(
        ("mediaType" = String, Path, description = "`movie` or `tv`"),
        ("tmdbId" = i32, Path, description = "TMDB id"),
    ),
    responses(
        (status = 200, body = WatchOptions),
        (status = 404, body = ErrorBody),
        (status = 422, body = ErrorBody, description = "`setting_missing`: no TMDB key"),
        (status = 502, body = ErrorBody),
    )
)]
pub async fn title_watch(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
    TitlePath { media_type, tmdb_id }: TitlePath,
) -> ApiResult<Json<WatchOptions>> {
    let mut options = state.streaming.options(&profile.id, media_type, tmdb_id).await?;
    options.vod = state.vod.offer(media_type, tmdb_id).await;
    Ok(Json(options))
}
