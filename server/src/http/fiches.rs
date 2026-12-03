//! Records: the rating and the review of a title (docs/conception/05-api.md, section 7).

use axum::{
    Json,
    extract::{Path, Query, State, rejection::QueryRejection},
    http::StatusCode,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::extract::{ApiJson, CurrentDevice};
use crate::{
    app::AppState,
    connectors::tmdb::MediaType,
    error::{ApiError, ApiResult, ErrorBody},
    fiches::{Fiche, FicheError, FicheFilter, FicheInput, FicheSort},
};

/// What the person writes. A field left out or `null` empties the stored one.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FicheBody {
    /// A whole number from 1 to 10.
    #[schema(minimum = 1, maximum = 10, example = 8)]
    pub rating: Option<i32>,
    pub review: Option<String>,
    /// When the title was watched, if the person says so.
    pub watched_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct FicheList {
    pub items: Vec<Fiche>,
    pub page: u64,
    pub total_pages: u64,
}

#[derive(Debug, Deserialize)]
pub struct ListParams {
    #[serde(rename = "type")]
    kind: Option<String>,
    rated: Option<bool>,
    sort: Option<String>,
    page: Option<u64>,
}

impl From<FicheError> for ApiError {
    fn from(err: FicheError) -> Self {
        match err {
            FicheError::NotFound => ApiError::not_found("Record"),
            FicheError::Invalid { field, reason } => ApiError::validation(field, reason),
            FicheError::Catalog(e) => e.into(),
            FicheError::Db(e) => e.into(),
        }
    }
}

#[utoipa::path(
    put, path = "/api/v1/titles/{mediaType}/{tmdbId}/fiche", tag = "fiches",
    description = "Writes the record of a title: its rating, its review, when it was watched. Creates the record at the first call. A title with a record counts as watched.",
    params(
        ("mediaType" = String, Path, description = "`movie` or `tv`"),
        ("tmdbId" = i32, Path, description = "TMDB id"),
    ),
    request_body = FicheBody,
    responses(
        (status = 200, body = Fiche),
        (status = 400, body = ErrorBody, description = "`validation_failed`"),
        (status = 404, body = ErrorBody, description = "TMDB has no such title"),
        (status = 422, body = ErrorBody, description = "`setting_missing`: no TMDB key"),
    )
)]
pub async fn put_fiche(
    State(state): State<AppState>,
    _device: CurrentDevice,
    Path((media_type, tmdb_id)): Path<(String, String)>,
    ApiJson(body): ApiJson<FicheBody>,
) -> ApiResult<Json<Fiche>> {
    let media_type = MediaType::parse(&media_type).ok_or_else(|| ApiError::not_found("Title"))?;
    let tmdb_id: i32 = tmdb_id
        .parse()
        .ok()
        .filter(|id| *id > 0)
        .ok_or_else(|| ApiError::not_found("Title"))?;
    let input = FicheInput {
        rating: body.rating,
        review: body.review,
        watched_at: body.watched_at,
    };
    Ok(Json(state.fiches.put(media_type, tmdb_id, input).await?))
}

#[utoipa::path(
    get, path = "/api/v1/fiches", tag = "fiches",
    description = "The records, 20 per page: the last changed first, or the best rated first.",
    params(
        ("type" = Option<String>, Query, description = "`movie` or `tv`; both when absent"),
        ("rated" = Option<bool>, Query, description = "`false`: only the records waiting for a rating"),
        ("sort" = Option<String>, Query, description = "`recent` (default) or `rating`"),
        ("page" = Option<u64>, Query, description = "From 1"),
    ),
    responses((status = 200, body = FicheList), (status = 400, body = ErrorBody))
)]
pub async fn list_fiches(
    State(state): State<AppState>,
    _device: CurrentDevice,
    params: Result<Query<ListParams>, QueryRejection>,
) -> ApiResult<Json<FicheList>> {
    let Query(params) = params.map_err(|rejection| ApiError::validation("query", rejection.body_text()))?;
    let media_type = match params.kind.as_deref() {
        None | Some("") => None,
        Some(raw) => {
            Some(MediaType::parse(raw).ok_or_else(|| ApiError::validation("type", "expected movie or tv"))?)
        }
    };
    let sort = match params.sort.as_deref() {
        None | Some("" | "recent") => FicheSort::Recent,
        Some("rating") => FicheSort::Rating,
        Some(_) => return Err(ApiError::validation("sort", "expected recent or rating")),
    };
    let page = params.page.unwrap_or(1);
    if page == 0 {
        return Err(ApiError::validation("page", "starts at 1"));
    }
    let filter = FicheFilter {
        media_type,
        rated: params.rated,
        sort,
    };
    let (items, total_pages) = state.fiches.list(filter, page).await?;
    Ok(Json(FicheList {
        items,
        page,
        total_pages,
    }))
}

#[utoipa::path(
    get, path = "/api/v1/fiches/{id}", tag = "fiches",
    params(("id" = String, Path)),
    responses((status = 200, body = Fiche), (status = 404, body = ErrorBody))
)]
pub async fn get_fiche(
    State(state): State<AppState>,
    _device: CurrentDevice,
    Path(id): Path<String>,
) -> ApiResult<Json<Fiche>> {
    Ok(Json(state.fiches.get(&id).await?))
}

#[utoipa::path(
    delete, path = "/api/v1/fiches/{id}", tag = "fiches",
    description = "Deletes a record: its rating and its review are lost.",
    params(("id" = String, Path)),
    responses((status = 204), (status = 404, body = ErrorBody))
)]
pub async fn delete_fiche(
    State(state): State<AppState>,
    _device: CurrentDevice,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    state.fiches.delete(&id).await?;
    Ok(StatusCode::NO_CONTENT)
}
