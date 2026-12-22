//! Titles and library: search by hand, detail of a title, addition and its journal
//! (docs/conception/05-api.md, section 4).

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::{
    UserAction,
    extract::{ApiJson, ApiQuery, CurrentDevice, CurrentProfile, TitlePath},
    to_the_end,
};
use crate::{
    additions::{self, NewAddition},
    app::AppState,
    catalog::{self, CastMember, TitleDetails, TitleInfo, Trailer},
    connectors::tmdb::MediaType,
    error::{ApiError, ApiResult, ErrorBody},
    library::{self, EpisodeStatus, LibraryStatus, Title, TitleRef},
    profiles::Profile,
    sources::{SourceQuery, SourcesReport, SourcesStatus},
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
    /// A series Sonarr holds, with a season still to come: whether Sonarr will take it.
    pub next_season: Option<NextSeason>,
    /// Series: their seasons in order, without the specials. Empty for a film.
    pub season_list: Vec<SeasonSummary>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct NextSeason {
    pub number: i32,
    /// Sonarr takes its episodes as they air: it is pre-ordered.
    pub monitored: bool,
}

/// One season of a series, on its detail.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SeasonSummary {
    pub number: i32,
    /// How many episodes it has.
    pub episodes: i32,
    /// How many of them have a file in Sonarr.
    pub available: i32,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Episode {
    pub number: i32,
    pub name: Option<String>,
    pub overview: Option<String>,
    pub air_date: Option<NaiveDate>,
    pub runtime_minutes: Option<i32>,
    /// Wide picture of the episode.
    pub still_url: Option<String>,
    pub status: EpisodeStatus,
    /// Percent received, while it downloads.
    pub percent: Option<u8>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Season {
    /// Name of the series, in the language of the TMDB settings.
    pub title: String,
    pub number: i32,
    /// Sonarr takes the episodes of this season as they come: the whole season was
    /// asked for.
    pub monitored: bool,
    /// False when Sonarr could not be read: the state of the episodes is not known,
    /// and they are all given as `absent`.
    pub library_known: bool,
    pub episodes: Vec<Episode>,
}

#[utoipa::path(
    get, path = "/api/v1/titles/tv/{tmdbId}/seasons/{season}", tag = "titles",
    description = "The episodes of one season of a series, each with what Sonarr holds of it.",
    params(
        ("tmdbId" = i32, Path, description = "TMDB id of the series"),
        ("season" = i32, Path, description = "Number of the season"),
    ),
    responses(
        (status = 200, body = Season),
        (status = 404, body = ErrorBody),
        (status = 422, body = ErrorBody, description = "`setting_missing`: no TMDB key"),
        (status = 502, body = ErrorBody),
    )
)]
pub async fn season(
    State(state): State<AppState>,
    CurrentProfile(_profile): CurrentProfile,
    Path((tmdb_id, number)): Path<(i32, i32)>,
) -> ApiResult<Json<Season>> {
    if tmdb_id <= 0 || number <= 0 {
        return Err(ApiError::not_found("Season"));
    }
    let details = state.catalog.details(MediaType::Tv, tmdb_id).await?;
    let episodes = state.catalog.season(tmdb_id, number).await?;
    let held = state.library.season_held(reference(&details), number).await;
    // Nothing held of a series Sonarr does not have is known; nothing read is not.
    let library_known =
        held.is_some() || state.library.state(reference(&details)).await.status == LibraryStatus::Absent;
    let held = held.unwrap_or_default();
    let monitored = state
        .library
        .season_monitored(tmdb_id, details.tvdb_id, number)
        .await
        .unwrap_or(false);
    let today = catalog::today();
    Ok(Json(Season {
        title: details.info.title,
        number,
        monitored,
        library_known,
        episodes: episodes
            .into_iter()
            .map(|episode| {
                let held = held.iter().find(|held| held.number == episode.number);
                let aired = episode
                    .air_date
                    .is_some_and(|date| !catalog::still_to_come(date, today));
                let status = EpisodeStatus::of(held, aired);
                Episode {
                    number: episode.number,
                    name: episode.name,
                    overview: episode.overview,
                    air_date: episode.air_date,
                    runtime_minutes: episode.runtime_minutes,
                    still_url: episode.still_url,
                    status,
                    percent: held
                        .and_then(|held| held.percent)
                        .filter(|_| status == EpisodeStatus::Downloading),
                }
            })
            .collect(),
    }))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EpisodesRequest {
    /// A series, in Sonarr or not.
    pub tmdb_id: i32,
    pub season: i32,
    /// One episode. Absent: the whole season.
    pub episode: Option<i32>,
}

#[utoipa::path(
    post, path = "/api/v1/library/episodes", tag = "titles",
    description = "Asks Sonarr for one episode of a series, or for a whole season, and to look for it now. A series Sonarr does not hold is given to it with nothing else monitored. Written in the journal, with the free space checked as for an addition. Called on a tap of the user, never by the agent.",
    request_body = EpisodesRequest,
    responses(
        (status = 204),
        (status = 400, body = ErrorBody, description = "`validation_failed`"),
        (status = 404, body = ErrorBody, description = "TMDB has no such series"),
        (status = 409, body = ErrorBody, description = "`already_in_library`: the episode, or every episode of the season, has its file; `season_not_known`, `episode_not_known`: Sonarr does not know it; `series_not_monitored`: the series is paused in Sonarr"),
        (status = 422, body = ErrorBody, description = "`not_enough_disk_space`, `setting_missing`"),
        (status = 502, body = ErrorBody),
    )
)]
pub async fn take_episodes(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
    ApiJson(body): ApiJson<EpisodesRequest>,
) -> ApiResult<StatusCode> {
    if body.tmdb_id <= 0 || body.season <= 0 || body.episode.is_some_and(|episode| episode <= 0) {
        return Err(ApiError::validation("episode", "expected positive numbers"));
    }
    // To its end, like an addition: Sonarr may have taken it when the phone hangs up.
    to_the_end(async move {
        state
            .add_flow()
            .take_episodes(
                UserAction::tap(),
                &profile.id,
                body.tmdb_id,
                body.season,
                body.episode,
            )
            .await?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SeasonRequest {
    /// A series Sonarr holds.
    pub tmdb_id: i32,
    pub season: i32,
}

#[utoipa::path(
    post, path = "/api/v1/library/seasons", tag = "titles",
    description = "Pre-orders the season still to come of a series Sonarr holds and monitors: Sonarr takes its episodes as they air. Written in the journal, with the free space checked as for an addition. Called on a tap of the user, never by the agent.",
    request_body = SeasonRequest,
    responses(
        (status = 204),
        (status = 400, body = ErrorBody, description = "`validation_failed`"),
        (status = 409, body = ErrorBody, description = "`season_not_known`: Sonarr does not hold the series, or does not know the season yet; `season_not_upcoming`: not the season still to come; `series_not_monitored`: the series is paused in Sonarr"),
        (status = 422, body = ErrorBody, description = "`not_enough_disk_space`, `setting_missing`"),
        (status = 502, body = ErrorBody),
    )
)]
pub async fn preorder_season(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
    ApiJson(body): ApiJson<SeasonRequest>,
) -> ApiResult<StatusCode> {
    if body.tmdb_id <= 0 || body.season <= 0 {
        return Err(ApiError::validation("season", "expected positive numbers"));
    }
    // To its end, like an addition: Sonarr may have taken it when the phone hangs up.
    to_the_end(async move {
        state
            .add_flow()
            .preorder_season(UserAction::tap(), &profile.id, body.tmdb_id, body.season)
            .await?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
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
    ApiQuery(params): ApiQuery<SearchParams>,
) -> ApiResult<Json<SearchResults>> {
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
    ApiQuery(params): ApiQuery<ShelfParams>,
) -> ApiResult<Json<SearchResults>> {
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
    TitlePath { media_type, tmdb_id }: TitlePath,
) -> ApiResult<Json<TitleDetail>> {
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
    // A series held, with a season still to come: whether Sonarr will take it.
    let next_season = match details
        .info
        .upcoming
        .as_ref()
        .and_then(|upcoming| upcoming.season)
    {
        Some(number) if media_type == MediaType::Tv && library.status != LibraryStatus::Absent => {
            Some(NextSeason {
                number,
                monitored: state
                    .library
                    .season_monitored(tmdb_id, details.tvdb_id, number)
                    .await
                    .unwrap_or(false),
            })
        }
        _ => None,
    };
    // What Sonarr holds of each season; nothing when it does not hold the series.
    let held = match details.season_list.is_empty() {
        true => None,
        false => state.library.seasons_held(reference(&details)).await,
    };
    let season_list = details
        .season_list
        .iter()
        .map(|season| SeasonSummary {
            number: season.number,
            episodes: season.episodes,
            available: held
                .as_ref()
                .and_then(|held| held.get(&season.number).copied())
                .unwrap_or(0),
        })
        .collect();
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
        next_season,
        season_list,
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
    let NewAddition {
        entry,
        details,
        title,
    } = state
        .add_flow()
        .add_title(
            UserAction::tap(),
            &profile.id,
            &device_id,
            body.media_type,
            body.tmdb_id,
            body.force,
        )
        .await?;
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
    TitlePath { media_type, tmdb_id }: TitlePath,
) -> ApiResult<Json<SourcesReport>> {
    let details = state.catalog.details(media_type, tmdb_id).await?;
    let mut report = state.sources.report(&additions::source_query(&details)).await?;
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
    ApiQuery(params): ApiQuery<PageParams>,
) -> ApiResult<Json<AdditionList>> {
    let page = params.page.unwrap_or(1);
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
