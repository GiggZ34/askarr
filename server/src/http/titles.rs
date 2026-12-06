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
    extract::{ApiJson, CurrentDevice, CurrentProfile},
    to_the_end,
};
use crate::{
    additions,
    app::AppState,
    catalog::{self, CastMember, CatalogError, TitleDetails, TitleInfo, Trailer},
    connectors::{ConnectorError, tmdb::MediaType},
    error::{ApiError, ApiResult, ErrorBody},
    library::{self, AddError, AddRequest, LibraryStatus, Title, TitleRef},
    profiles::Profile,
    sources::{SourceQuery, SourcesError, SourcesReport, SourcesStatus},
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
    /// The indexers what the title has, or is downloading, came from, the latest first:
    /// one for a film, each one once for a series. Empty when nothing is known.
    pub indexers: Vec<String>,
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
    /// Adds the title even when the indexers have nothing for it: Radarr or Sonarr will
    /// then wait for a release.
    #[serde(default)]
    pub force: bool,
}

/// Refuses an addition the indexers have nothing for, unless it is forced. A check
/// that cannot be made does not stand in the way: Prowlarr is a help, not a gate.
pub(super) async fn check_sources(state: &AppState, title: &SourceQuery, force: bool) -> ApiResult<()> {
    if force {
        return Ok(());
    }
    match state.sources.report(title).await {
        Ok(report) if report.nothing_to_download() => Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "no_source",
            "The indexers have nothing to download for this title.",
        )
        .with_details(json!({
            "found": report.found,
            "underLimit": report.under_limit,
            "limitGb": report.limit_gb,
        }))),
        Ok(_) => Ok(()),
        Err(error) => {
            tracing::warn!(%error, "could not check the sources of a title: it is added anyway");
            Ok(())
        }
    }
}

fn source_query(details: &TitleDetails) -> SourceQuery {
    SourceQuery {
        media_type: details.info.media_type,
        tmdb_id: details.info.tmdb_id,
        titles: std::iter::once(details.info.title.clone())
            .chain(details.info.original_title.clone())
            .collect(),
        year: details.info.year,
        release_date: details.release_date,
    }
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
    /// Name of the profile that asked for it. Empty: an owner without a Jellyfin account.
    pub added_by: String,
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
            AddError::NoIdentifiedRelease => ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "no_identified_source",
                "Another film has this name and this year, and no release says which one it is.",
            ),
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
    description = "Searches TMDB by text. Each result carries its state in the library. With Prowlarr, a title the indexers are known to have nothing for is left out.",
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
    CurrentProfile(profile): CurrentProfile,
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
    Ok(Json(
        with_library(&state, &profile.id, downloadable(&state, found).await).await?,
    ))
}

/// Leaves out the titles the indexers are known to have nothing for, and asks for the
/// others to be checked in the background: a list only shows what can be added. A
/// title not checked yet stays until it is; without Prowlarr, nothing is left out.
async fn downloadable(state: &AppState, mut found: catalog::SearchPage) -> catalog::SearchPage {
    let unknown: Vec<SourceQuery> = found
        .items
        .iter()
        .filter(|info| state.sources.known(info.media_type, info.tmdb_id).is_none())
        .map(|info| SourceQuery {
            media_type: info.media_type,
            tmdb_id: info.tmdb_id,
            titles: std::iter::once(info.title.clone())
                .chain(info.original_title.clone())
                .collect(),
            year: info.year,
            release_date: None,
        })
        .collect();
    state.sources.check_later(unknown).await;
    found
        .items
        .retain(|info| state.sources.known(info.media_type, info.tmdb_id) != Some(false));
    found
}

/// Gives each title of a page its state in the library and its fiche.
async fn with_library(
    state: &AppState,
    profile_id: &str,
    found: catalog::SearchPage,
) -> ApiResult<SearchResults> {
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
    let mut fiches = state.fiches.summaries(profile_id, &keys).await?;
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
    description = "A ready-made list of TMDB titles, to browse without searching. Each title carries its state in the library. With Prowlarr, a title the indexers are known to have nothing for is left out of `trending` and `popular`.",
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
    CurrentProfile(profile): CurrentProfile,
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
    // Films still to come have no release by nature: that shelf is shown whole.
    let found = match shelf {
        catalog::Shelf::UpcomingMovies => found,
        _ => downloadable(&state, found).await,
    };
    Ok(Json(with_library(&state, &profile.id, found).await?))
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
    CurrentProfile(profile): CurrentProfile,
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
    // Something was downloaded for it, or is being: where from.
    let indexers = match library.status {
        LibraryStatus::Downloading | LibraryStatus::Available => {
            state.library.indexers(reference(&details)).await
        }
        _ => Vec::new(),
    };
    let key = (media_type, tmdb_id);
    let fiche = state.fiches.summaries(&profile.id, &[key]).await?.remove(&key);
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
        indexers,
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
        (status = 422, body = ErrorBody, description = "`not_enough_disk_space`, `setting_missing`, `no_source` (the indexers have nothing, or nothing under the size limit; `force` adds anyway), `no_identified_source` (a film with a namesake, and no release says which film it is; `force` lets Radarr choose)"),
        (status = 502, body = ErrorBody, description = "`radarr_unreachable`, `sonarr_unauthorized`, …"),
    )
)]
pub async fn add_title(
    State(state): State<AppState>,
    CurrentDevice(device): CurrentDevice,
    CurrentProfile(profile): CurrentProfile,
    ApiJson(body): ApiJson<AdditionRequest>,
) -> ApiResult<(StatusCode, Json<Addition>)> {
    if body.tmdb_id <= 0 {
        return Err(ApiError::validation("tmdbId", "expected a positive number"));
    }
    to_the_end(added(state, device.id, profile, body)).await
}

async fn added(
    state: AppState,
    device_id: String,
    profile: Profile,
    body: AdditionRequest,
) -> ApiResult<(StatusCode, Json<Addition>)> {
    let details = state.catalog.details(body.media_type, body.tmdb_id).await?;
    check_sources(&state, &source_query(&details), body.force).await?;
    let title = reference(&details);
    let service = library::service_for(body.media_type);
    let request = AddRequest {
        title,
        is_anime: details.info.is_anime,
        forced: body.force,
    };
    match state.library.add(UserAction::tap(), request).await {
        Ok(added) => {
            let row = state.catalog.remember(&details).await?;
            let entry = state
                .additions
                .record(&profile.id, &row.id, None, service, Ok(added.service_id))
                .await?;
            tracing::info!(
                service = service.as_str(),
                media_type = body.media_type.as_str(),
                tmdb_id = body.tmdb_id,
                device_id = %device_id,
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
                    profile.name.clone(),
                )),
            ))
        }
        // The service was asked and failed: the attempt is kept in the journal.
        Err(AddError::Connector(error)) => {
            let row = state.catalog.remember(&details).await?;
            state
                .additions
                .record(&profile.id, &row.id, None, service, Err(&error.code()))
                .await?;
            Err(error.into())
        }
        Err(refusal) => Err(refusal.into()),
    }
}

#[utoipa::path(
    get, path = "/api/v1/titles/{mediaType}/{tmdbId}/sources", tag = "titles",
    description = "What the indexers have for a title, read through Prowlarr: releases found, how many fit under the size limit of the films, how many people share the best one. An estimate, kept half an hour. Without Prowlarr, `status` is `not_configured`. For a film, also whether another film has its name and its year, and how many releases carry its id.",
    params(
        ("mediaType" = String, Path, description = "`movie` or `tv`"),
        ("tmdbId" = i32, Path, description = "TMDB id"),
    ),
    responses(
        (status = 200, body = SourcesReport),
        (status = 404, body = ErrorBody),
        (status = 502, body = ErrorBody, description = "`prowlarr_unreachable`, `prowlarr_unauthorized`, …"),
    )
)]
pub async fn title_sources(
    State(state): State<AppState>,
    _device: CurrentDevice,
    Path((media_type, tmdb_id)): Path<(String, String)>,
) -> ApiResult<Json<SourcesReport>> {
    let media_type = MediaType::parse(&media_type).ok_or_else(|| ApiError::not_found("Title"))?;
    let tmdb_id: i32 = tmdb_id.parse().map_err(|_| ApiError::not_found("Title"))?;
    let details = state.catalog.details(media_type, tmdb_id).await?;
    let report = state.sources.report(&source_query(&details)).await;
    let mut report = report.map_err(|error| match error {
        SourcesError::Settings(e) => ApiError::from(e),
        SourcesError::Connector(e) => ApiError::from(e),
    })?;
    if media_type == MediaType::Movie {
        report.namesake = state.library.has_namesake(tmdb_id).await;
        if report.status == SourcesStatus::Checked {
            let imdb = details.imdb_id.as_deref().and_then(library::imdb_number);
            report.identified = Some(report.identified_as(tmdb_id, imdb));
        }
    }
    Ok(Json(report))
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
    let names = state.profiles.names().await?;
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
                let added_by = names.get(&entry.profile_id).cloned().unwrap_or_default();
                addition(
                    entry,
                    Title {
                        info,
                        library,
                        fiche: None,
                    },
                    added_by,
                )
            })
            .collect(),
        page,
        total_pages,
    }))
}

fn addition(entry: addition::Model, title: Title, added_by: String) -> Addition {
    Addition {
        id: entry.id,
        title,
        added_by,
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
