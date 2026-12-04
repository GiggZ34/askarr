//! Titles and library: search by hand, detail of a title, addition and its journal
//! (docs/conception/05-api.md, section 4).

use axum::{
    Json,
    extract::{Path, Query, State, rejection::QueryRejection},
    http::StatusCode,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::json;
use utoipa::ToSchema;

use super::{
    UserAction,
    extract::{ApiJson, CurrentDevice},
};
use crate::{
    additions,
    app::AppState,
    catalog::{self, CastMember, CatalogError, TitleDetails, TitleInfo, Trailer},
    connectors::{ConnectorError, tmdb::MediaType},
    error::{ApiError, ApiResult, ErrorBody},
    library::{self, AddError, AddRequest, Title, TitleRef},
    store::entities::addition,
};

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TitleDetail {
    #[serde(flatten)]
    pub title: Title,
    /// Films only.
    pub runtime_minutes: Option<i32>,
    /// Wide picture for the top of the page.
    pub backdrop_url: Option<String>,
    pub tagline: Option<String>,
    /// First release of a film, first broadcast of a series.
    pub release_date: Option<NaiveDate>,
    /// Two-letter country codes, such as `JP`.
    pub countries: Vec<String>,
    /// Two-letter language code, such as `ja`.
    pub original_language: Option<String>,
    /// How many votes `tmdbRating` rests on.
    pub tmdb_votes: Option<i32>,
    pub trailer: Option<Trailer>,
    /// Wide pictures of the title, without its backdrop; at most 10.
    pub images: Vec<String>,
    /// At most 12 people.
    pub cast: Vec<CastMember>,
    /// Directors of a film; creators of a series, or its directors when it has none.
    pub directors: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    pub items: Vec<Title>,
    pub page: u32,
    pub total_pages: u32,
}

#[derive(Debug, Deserialize)]
pub struct SearchParams {
    q: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    page: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct ShelfParams {
    #[serde(rename = "type")]
    kind: Option<String>,
    page: Option<u32>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AdditionRequest {
    pub media_type: MediaType,
    pub tmdb_id: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum AdditionOutcome {
    Added,
    Failed,
}

/// One entry of the journal of additions.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Addition {
    pub id: String,
    pub title: Title,
    /// `radarr` or `sonarr`.
    pub service: String,
    pub outcome: AdditionOutcome,
    /// Stable code when the service failed, e.g. `radarr_unreachable`.
    pub error_code: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct AdditionList {
    pub items: Vec<Addition>,
    pub page: u64,
    pub total_pages: u64,
}

#[derive(Debug, Deserialize)]
pub struct PageParams {
    page: Option<u64>,
}

impl From<ConnectorError> for ApiError {
    fn from(err: ConnectorError) -> Self {
        ApiError::new(StatusCode::BAD_GATEWAY, err.code(), err.to_string())
    }
}

impl From<CatalogError> for ApiError {
    fn from(err: CatalogError) -> Self {
        match err {
            CatalogError::MissingKey => ApiError::setting_missing("TMDB key"),
            CatalogError::NotFound => ApiError::not_found("Title"),
            CatalogError::UnknownGenre { .. } => ApiError::validation("genres", err.to_string()),
            CatalogError::Connector(e) => e.into(),
            CatalogError::Settings(e) => e.into(),
            CatalogError::Db(e) => e.into(),
        }
    }
}

impl From<AddError> for ApiError {
    fn from(err: AddError) -> Self {
        match err {
            AddError::SettingMissing(what) => ApiError::setting_missing(&what),
            AddError::AlreadyInLibrary => ApiError::new(
                StatusCode::CONFLICT,
                "already_in_library",
                "This title is already in the library.",
            ),
            AddError::NotEnoughDiskSpace { free_gb, min_gb } => ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "not_enough_disk_space",
                err.to_string(),
            )
            .with_details(json!({ "freeSpaceGb": free_gb, "minFreeSpaceGb": min_gb })),
            AddError::Connector(e) => e.into(),
            AddError::Settings(e) => e.into(),
        }
    }
}

fn query<T>(params: Result<Query<T>, QueryRejection>) -> ApiResult<T> {
    params
        .map(|Query(params)| params)
        .map_err(|rejection| ApiError::validation("query", rejection.body_text()))
}

fn reference(details: &TitleDetails) -> TitleRef {
    TitleRef {
        media_type: details.info.media_type,
        tmdb_id: details.info.tmdb_id,
        tvdb_id: details.tvdb_id,
    }
}

#[utoipa::path(
    get, path = "/api/v1/titles/search", tag = "titles",
    description = "Searches TMDB by text. Each result carries its state in the library.",
    params(
        ("q" = String, Query, description = "Text to search for"),
        ("type" = Option<String>, Query, description = "`movie` or `tv`; both when absent"),
        ("page" = Option<u32>, Query, description = "From 1; 20 results per page"),
    ),
    responses(
        (status = 200, body = SearchResults),
        (status = 400, body = ErrorBody, description = "`validation_failed`"),
        (status = 422, body = ErrorBody, description = "`setting_missing`: no TMDB key"),
        (status = 502, body = ErrorBody, description = "`tmdb_unreachable`, `tmdb_unauthorized`, …"),
    )
)]
pub async fn search(
    State(state): State<AppState>,
    _device: CurrentDevice,
    params: Result<Query<SearchParams>, QueryRejection>,
) -> ApiResult<Json<SearchResults>> {
    let params = query(params)?;
    let text = params.q.as_deref().map(str::trim).unwrap_or_default();
    if text.is_empty() {
        return Err(ApiError::validation("q", "required"));
    }
    if text.chars().count() > catalog::MAX_QUERY_CHARS {
        return Err(ApiError::validation(
            "q",
            format!("at most {} characters", catalog::MAX_QUERY_CHARS),
        ));
    }
    let scope = match params.kind.as_deref() {
        None | Some("") => None,
        Some(raw) => {
            Some(MediaType::parse(raw).ok_or_else(|| ApiError::validation("type", "expected movie or tv"))?)
        }
    };
    let page = params.page.unwrap_or(1);
    if !(1..=catalog::MAX_PAGE).contains(&page) {
        return Err(ApiError::validation(
            "page",
            format!("expected 1 to {}", catalog::MAX_PAGE),
        ));
    }

    let found = state.catalog.search(text, scope, page).await?;
    Ok(Json(with_library(&state, found).await?))
}

/// Gives each title of a page its state in the library and its fiche.
async fn with_library(state: &AppState, found: catalog::SearchPage) -> ApiResult<SearchResults> {
    let references: Vec<TitleRef> = found
        .items
        .iter()
        .map(|info| TitleRef {
            media_type: info.media_type,
            tmdb_id: info.tmdb_id,
            tvdb_id: None,
        })
        .collect();
    let states = state.library.states(&references).await;
    let keys: Vec<(MediaType, i32)> = found
        .items
        .iter()
        .map(|info| (info.media_type, info.tmdb_id))
        .collect();
    let mut fiches = state.fiches.summaries(&keys).await?;
    Ok(SearchResults {
        items: found
            .items
            .into_iter()
            .zip(states)
            .map(|(info, library)| Title {
                fiche: fiches.remove(&(info.media_type, info.tmdb_id)),
                info,
                library,
            })
            .collect(),
        page: found.page,
        total_pages: found.total_pages,
    })
}

#[utoipa::path(
    get, path = "/api/v1/titles/shelves/{shelf}", tag = "titles",
    description = "A ready-made list of TMDB titles, to browse without searching. Each title carries its state in the library.",
    params(
        ("shelf" = String, Path, description = "`trending` (this week), `popular` or `upcoming` (films about to be released in the country of the TMDB settings)"),
        ("type" = Option<String>, Query, description = "`movie` or `tv`. Optional for `trending` (both when absent), required for `popular`; `upcoming` only has films"),
        ("page" = Option<u32>, Query, description = "From 1; 20 titles per page"),
    ),
    responses(
        (status = 200, body = SearchResults),
        (status = 400, body = ErrorBody, description = "`validation_failed`"),
        (status = 404, body = ErrorBody, description = "Unknown shelf"),
        (status = 422, body = ErrorBody, description = "`setting_missing`: no TMDB key"),
        (status = 502, body = ErrorBody, description = "`tmdb_unreachable`, `tmdb_unauthorized`, …"),
    )
)]
pub async fn shelf(
    State(state): State<AppState>,
    _device: CurrentDevice,
    Path(shelf): Path<String>,
    params: Result<Query<ShelfParams>, QueryRejection>,
) -> ApiResult<Json<SearchResults>> {
    let params = query(params)?;
    let scope = match params.kind.as_deref() {
        None | Some("") => None,
        Some(raw) => {
            Some(MediaType::parse(raw).ok_or_else(|| ApiError::validation("type", "expected movie or tv"))?)
        }
    };
    let shelf = match (shelf.as_str(), scope) {
        ("trending", scope) => catalog::Shelf::Trending(scope),
        ("popular", Some(media_type)) => catalog::Shelf::Popular(media_type),
        ("popular", None) => return Err(ApiError::validation("type", "required: movie or tv")),
        ("upcoming", None | Some(MediaType::Movie)) => catalog::Shelf::UpcomingMovies,
        ("upcoming", Some(MediaType::Tv)) => {
            return Err(ApiError::validation("type", "this shelf only has films"));
        }
        _ => return Err(ApiError::not_found("Shelf")),
    };
    let page = params.page.unwrap_or(1);
    if !(1..=catalog::MAX_PAGE).contains(&page) {
        return Err(ApiError::validation(
            "page",
            format!("expected 1 to {}", catalog::MAX_PAGE),
        ));
    }
    let found = state.catalog.shelf(shelf, page).await?;
    Ok(Json(with_library(&state, found).await?))
}

#[utoipa::path(
    get, path = "/api/v1/titles/{mediaType}/{tmdbId}", tag = "titles",
    description = "Detail of a title, with its state in the library.",
    params(
        ("mediaType" = String, Path, description = "`movie` or `tv`"),
        ("tmdbId" = i32, Path, description = "TMDB id"),
    ),
    responses(
        (status = 200, body = TitleDetail),
        (status = 404, body = ErrorBody),
        (status = 422, body = ErrorBody, description = "`setting_missing`: no TMDB key"),
        (status = 502, body = ErrorBody),
    )
)]
pub async fn title_detail(
    State(state): State<AppState>,
    _device: CurrentDevice,
    Path((media_type, tmdb_id)): Path<(String, String)>,
) -> ApiResult<Json<TitleDetail>> {
    let media_type = MediaType::parse(&media_type).ok_or_else(|| ApiError::not_found("Title"))?;
    let tmdb_id: i32 = tmdb_id
        .parse()
        .ok()
        .filter(|id| *id > 0)
        .ok_or_else(|| ApiError::not_found("Title"))?;
    let details = state.catalog.details(media_type, tmdb_id).await?;
    let library = state.library.state(reference(&details)).await;
    let key = (media_type, tmdb_id);
    let fiche = state.fiches.summaries(&[key]).await?.remove(&key);
    Ok(Json(TitleDetail {
        title: Title {
            info: details.info,
            library,
            fiche,
        },
        runtime_minutes: details.runtime_minutes,
        backdrop_url: details.backdrop_url,
        tagline: details.tagline,
        release_date: details.release_date,
        countries: details.countries,
        original_language: details.original_language,
        tmdb_votes: details.tmdb_votes,
        trailer: details.trailer,
        images: details.images,
        cast: details.cast,
        directors: details.directors,
    }))
}

#[utoipa::path(
    post, path = "/api/v1/library/additions", tag = "titles",
    description = "Adds a film to Radarr, or the first season of a series to Sonarr, and starts the search for a download. Called on a tap of the user, never by the agent.",
    request_body = AdditionRequest,
    responses(
        (status = 201, body = Addition),
        (status = 400, body = ErrorBody, description = "`validation_failed`"),
        (status = 404, body = ErrorBody, description = "TMDB has no such title"),
        (status = 409, body = ErrorBody, description = "`already_in_library`"),
        (status = 422, body = ErrorBody, description = "`not_enough_disk_space`, `setting_missing`"),
        (status = 502, body = ErrorBody, description = "`radarr_unreachable`, `sonarr_unauthorized`, …"),
    )
)]
pub async fn add_title(
    State(state): State<AppState>,
    CurrentDevice(device): CurrentDevice,
    ApiJson(body): ApiJson<AdditionRequest>,
) -> ApiResult<(StatusCode, Json<Addition>)> {
    if body.tmdb_id <= 0 {
        return Err(ApiError::validation("tmdbId", "expected a positive number"));
    }
    let details = state.catalog.details(body.media_type, body.tmdb_id).await?;
    let title = reference(&details);
    let service = library::service_for(body.media_type);
    let request = AddRequest {
        title,
        is_anime: details.info.is_anime,
    };
    match state.library.add(UserAction::tap(), request).await {
        Ok(added) => {
            let row = state.catalog.remember(&details).await?;
            let entry = state
                .additions
                .record(&row.id, None, service, Ok(added.service_id))
                .await?;
            tracing::info!(
                service = service.as_str(),
                media_type = body.media_type.as_str(),
                tmdb_id = body.tmdb_id,
                device_id = %device.id,
                "title added"
            );
            let library = state.library.state(title).await;
            Ok((
                StatusCode::CREATED,
                Json(addition(
                    entry,
                    Title {
                        info: details.info,
                        library,
                        fiche: None,
                    },
                )),
            ))
        }
        // The service was asked and failed: the attempt is kept in the journal.
        Err(AddError::Connector(error)) => {
            let row = state.catalog.remember(&details).await?;
            state
                .additions
                .record(&row.id, None, service, Err(&error.code()))
                .await?;
            Err(error.into())
        }
        Err(refusal) => Err(refusal.into()),
    }
}

#[utoipa::path(
    get, path = "/api/v1/library/additions", tag = "titles",
    description = "Journal of the additions, newest first, 20 per page.",
    params(("page" = Option<u64>, Query, description = "From 1")),
    responses((status = 200, body = AdditionList), (status = 400, body = ErrorBody))
)]
pub async fn list_additions(
    State(state): State<AppState>,
    _device: CurrentDevice,
    params: Result<Query<PageParams>, QueryRejection>,
) -> ApiResult<Json<AdditionList>> {
    let page = query(params)?.page.unwrap_or(1);
    if page == 0 {
        return Err(ApiError::validation("page", "starts at 1"));
    }
    let (entries, total_pages) = state.additions.page(page).await?;
    let entries: Vec<(addition::Model, TitleInfo, TitleRef)> = entries
        .into_iter()
        .filter_map(|(entry, row)| {
            let info = catalog::stored_title(&row)?;
            let title = TitleRef {
                media_type: info.media_type,
                tmdb_id: info.tmdb_id,
                tvdb_id: row.tvdb_id,
            };
            Some((entry, info, title))
        })
        .collect();
    let references: Vec<TitleRef> = entries.iter().map(|(_, _, title)| *title).collect();
    let states = state.library.states(&references).await;
    Ok(Json(AdditionList {
        items: entries
            .into_iter()
            .zip(states)
            .map(|((entry, info, _), library)| {
                addition(
                    entry,
                    Title {
                        info,
                        library,
                        fiche: None,
                    },
                )
            })
            .collect(),
        page,
        total_pages,
    }))
}

fn addition(entry: addition::Model, title: Title) -> Addition {
    Addition {
        id: entry.id,
        title,
        service: entry.service,
        outcome: if entry.outcome == additions::OUTCOME_ADDED {
            AdditionOutcome::Added
        } else {
            AdditionOutcome::Failed
        },
        error_code: entry.error_code,
        created_at: entry.created_at.and_utc(),
    }
}
