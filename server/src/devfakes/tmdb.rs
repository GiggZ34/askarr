//! Fake TMDB: configuration, search by text or by criteria, related titles, details and
//! genre lists.

use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
};
use serde_json::{Value, json};

use super::{
    TMDB_TOKEN,
    titles::{self, CATALOGUE, MOVIE_GENRES, TV_GENRES},
};
use crate::connectors::tmdb::MediaType;

/// Handle on the fake TMDB: the tests read how many calls it received, to check that
/// answers are cached.
#[derive(Debug, Clone, Default)]
pub struct TmdbFake {
    requests: Arc<AtomicUsize>,
}

impl TmdbFake {
    /// Calls received since the start, whatever their answer.
    pub fn requests(&self) -> usize {
        self.requests.load(Ordering::SeqCst)
    }

    /// Counts the call, and gives the answer to send when the token is wrong.
    fn refusal(&self, headers: &HeaderMap) -> Option<Response> {
        self.requests.fetch_add(1, Ordering::SeqCst);
        let expected = format!("Bearer {TMDB_TOKEN}");
        if headers.get("authorization").and_then(|v| v.to_str().ok()) == Some(expected.as_str()) {
            return None;
        }
        Some(
            (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "success": false, "status_code": 7, "status_message": "Invalid API key" })),
            )
                .into_response(),
        )
    }
}

pub(super) fn router(fake: TmdbFake) -> Router {
    Router::new()
        .route("/3/configuration", get(configuration))
        .route("/3/search/{scope}", get(search))
        .route("/3/discover/{media_type}", get(discover))
        .route("/3/trending/{scope}/week", get(trending))
        .route("/3/movie/upcoming", get(upcoming))
        .route("/3/movie/{id}", get(movie))
        .route("/3/tv/{id}", get(series))
        .route("/3/tv/{id}/season/{season}", get(season))
        .route("/3/{media_type}/{id}/{relation}", get(related))
        .route("/3/genre/{media_type}/list", get(genres))
        .route("/3/find/{external_id}", get(find))
        .route("/3/watch/providers/regions", get(watch_regions))
        .route("/3/watch/providers/{media_type}", get(watch_providers))
        .route("/3/{media_type}/{id}/watch/providers", get(title_providers))
        .with_state(fake)
}

fn not_found() -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(json!({
            "success": false,
            "status_code": 34,
            "status_message": "The resource you requested could not be found."
        })),
    )
        .into_response()
}

async fn configuration(State(fake): State<TmdbFake>, headers: HeaderMap) -> Response {
    if let Some(refusal) = fake.refusal(&headers) {
        return refusal;
    }
    Json(json!({
        "images": {
            "base_url": "http://image.tmdb.org/t/p/",
            "secure_base_url": "https://image.tmdb.org/t/p/",
            "poster_sizes": ["w92", "w154", "w185", "w342", "w500", "w780", "original"]
        },
        "change_keys": []
    }))
    .into_response()
}

async fn search(
    State(fake): State<TmdbFake>,
    headers: HeaderMap,
    Path(scope): Path<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    if let Some(refusal) = fake.refusal(&headers) {
        return refusal;
    }
    let scope = match scope.as_str() {
        "multi" => None,
        other => match MediaType::parse(other) {
            Some(media_type) => Some(media_type),
            None => return not_found(),
        },
    };
    let text = params
        .get("query")
        .map(|q| q.trim().to_lowercase())
        .unwrap_or_default();
    let mut results: Vec<Value> = CATALOGUE
        .iter()
        .filter(|title| !text.is_empty() && scope.is_none_or(|s| s == title.media_type))
        .filter(|title| title.matches(&text))
        .map(|title| title.search_result(scope.is_none()))
        .collect();
    // A search on both kinds also returns people, which Askarr must leave out.
    if scope.is_none() && !text.is_empty() && "keanu reeves".contains(&text) {
        results.push(json!({
            "id": 6384,
            "media_type": "person",
            "name": "Keanu Reeves",
            "known_for_department": "Acting"
        }));
    }
    let total = results.len();
    Json(json!({ "page": 1, "results": results, "total_pages": 1, "total_results": total })).into_response()
}

fn page(results: Vec<Value>) -> Response {
    let total = results.len();
    Json(json!({ "page": 1, "results": results, "total_pages": 1, "total_results": total })).into_response()
}

/// The year at the start of a date parameter such as `1990-01-01`.
fn year_param(params: &HashMap<String, String>, name: &str) -> Option<i32> {
    params.get(name)?.get(..4)?.parse().ok()
}

async fn discover(
    State(fake): State<TmdbFake>,
    headers: HeaderMap,
    Path(media_type): Path<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    if let Some(refusal) = fake.refusal(&headers) {
        return refusal;
    }
    let Some(media_type) = MediaType::parse(&media_type) else {
        return not_found();
    };
    let date = match media_type {
        MediaType::Movie => "primary_release_date",
        MediaType::Tv => "first_air_date",
    };
    let genres: Vec<i32> = params
        .get("with_genres")
        .map(|ids| ids.split(',').filter_map(|id| id.parse().ok()).collect())
        .unwrap_or_default();
    let from = year_param(&params, &format!("{date}.gte"));
    let to = year_param(&params, &format!("{date}.lte"));
    let country = params.get("with_origin_country");
    let max_runtime: Option<i32> = params.get("with_runtime.lte").and_then(|m| m.parse().ok());
    // A day other than the first of January: what comes out soon.
    let soon = params
        .get(&format!("{date}.gte"))
        .is_some_and(|day| !day.ends_with("-01-01"));
    let pool = if soon { titles::UPCOMING } else { CATALOGUE };
    let mut found: Vec<&titles::FakeTitle> = pool
        .iter()
        .filter(|title| title.media_type == media_type)
        .filter(|title| genres.iter().all(|id| title.genre_ids.contains(id)))
        // The titles to come are all in the window asked for, whatever the day.
        .filter(|title| {
            soon || (from.is_none_or(|year| title.year >= year) && to.is_none_or(|year| title.year <= year))
        })
        .filter(|title| country.is_none_or(|c| c == title.origin_country))
        .filter(|title| max_runtime.is_none_or(|minutes| title.runtime <= minutes))
        .collect();
    if params
        .get("sort_by")
        .is_some_and(|sort| sort.starts_with("vote_average"))
    {
        found.sort_by(|a, b| b.rating.total_cmp(&a.rating));
    }
    page(
        found
            .into_iter()
            .map(|title| title.search_result(false))
            .collect(),
    )
}

/// What is watched this week: the best rated titles of the catalogue. A list of both
/// kinds also carries a person, which Askarr must leave out.
async fn trending(State(fake): State<TmdbFake>, headers: HeaderMap, Path(scope): Path<String>) -> Response {
    if let Some(refusal) = fake.refusal(&headers) {
        return refusal;
    }
    let scope = match scope.as_str() {
        "all" => None,
        other => match MediaType::parse(other) {
            Some(media_type) => Some(media_type),
            None => return not_found(),
        },
    };
    let mut found: Vec<&titles::FakeTitle> = CATALOGUE
        .iter()
        .filter(|title| scope.is_none_or(|s| s == title.media_type))
        .collect();
    found.sort_by(|a, b| b.rating.total_cmp(&a.rating));
    let mut results: Vec<Value> = found.into_iter().map(|title| title.search_result(true)).collect();
    if scope.is_none() {
        results.push(json!({ "id": 6384, "media_type": "person", "name": "Keanu Reeves" }));
    }
    page(results)
}

/// Films about to be released: the most recent films of the catalogue, with the dates
/// TMDB adds to this list.
async fn upcoming(State(fake): State<TmdbFake>, headers: HeaderMap) -> Response {
    if let Some(refusal) = fake.refusal(&headers) {
        return refusal;
    }
    let mut found: Vec<&titles::FakeTitle> = CATALOGUE
        .iter()
        .filter(|title| title.media_type == MediaType::Movie)
        .collect();
    found.sort_by_key(|title| std::cmp::Reverse(title.year));
    let results: Vec<Value> = found
        .into_iter()
        .take(3)
        .map(|title| title.search_result(false))
        .collect();
    let total = results.len();
    Json(json!({
        "dates": { "minimum": "2026-12-01", "maximum": "2027-01-05" },
        "page": 1, "results": results, "total_pages": 1, "total_results": total,
    }))
    .into_response()
}

/// Titles of the same kind that share a genre with the one asked for.
async fn related(
    State(fake): State<TmdbFake>,
    headers: HeaderMap,
    Path((media_type, id, relation)): Path<(String, String, String)>,
) -> Response {
    if let Some(refusal) = fake.refusal(&headers) {
        return refusal;
    }
    if relation != "similar" && relation != "recommendations" && relation != "reviews" {
        return not_found();
    }
    let source = MediaType::parse(&media_type)
        .zip(id.parse().ok())
        .and_then(|(media_type, id)| titles::find(media_type, id));
    let Some(source) = source else {
        return not_found();
    };
    if relation == "reviews" {
        return Json(source.reviews()).into_response();
    }
    page(
        CATALOGUE
            .iter()
            .filter(|title| title.media_type == source.media_type && title.tmdb_id != source.tmdb_id)
            .filter(|title| title.genre_ids.iter().any(|id| source.genre_ids.contains(id)))
            .map(|title| title.search_result(false))
            .collect(),
    )
}

/// The series known under a TVDB or an IMDb id.
async fn find(
    State(fake): State<TmdbFake>,
    headers: HeaderMap,
    Path(external_id): Path<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    if let Some(refusal) = fake.refusal(&headers) {
        return refusal;
    }
    let source = params.get("external_source").map(String::as_str);
    let found = |media_type: MediaType| -> Vec<Value> {
        CATALOGUE
            .iter()
            .filter(|title| title.media_type == media_type)
            .filter(|title| match source {
                Some("tvdb_id") => media_type == MediaType::Tv && title.tvdb_id.to_string() == external_id,
                Some("imdb_id") => title.imdb_id() == external_id,
                _ => false,
            })
            .map(|title| title.search_result(true))
            .collect()
    };
    let series = found(MediaType::Tv);
    Json(json!({
        "movie_results": found(MediaType::Movie),
        "person_results": [],
        "tv_results": series,
        "tv_episode_results": [],
        "tv_season_results": [],
    }))
    .into_response()
}

fn details(fake: &TmdbFake, headers: &HeaderMap, media_type: MediaType, id: &str) -> Response {
    if let Some(refusal) = fake.refusal(headers) {
        return refusal;
    }
    match id.parse().ok().and_then(|id| titles::find(media_type, id)) {
        Some(title) => Json(title.details()).into_response(),
        None => not_found(),
    }
}

async fn movie(State(fake): State<TmdbFake>, headers: HeaderMap, Path(id): Path<String>) -> Response {
    details(&fake, &headers, MediaType::Movie, &id)
}

async fn series(State(fake): State<TmdbFake>, headers: HeaderMap, Path(id): Path<String>) -> Response {
    details(&fake, &headers, MediaType::Tv, &id)
}

async fn season(
    State(fake): State<TmdbFake>,
    headers: HeaderMap,
    Path((id, season)): Path<(i32, i32)>,
) -> Response {
    if let Some(refusal) = fake.refusal(&headers) {
        return refusal;
    }
    match titles::find(MediaType::Tv, id).and_then(|title| title.season(season)) {
        Some(season) => Json(season).into_response(),
        None => not_found(),
    }
}

async fn genres(
    State(fake): State<TmdbFake>,
    headers: HeaderMap,
    Path(media_type): Path<String>,
) -> Response {
    if let Some(refusal) = fake.refusal(&headers) {
        return refusal;
    }
    let names = match MediaType::parse(&media_type) {
        Some(MediaType::Movie) => MOVIE_GENRES,
        Some(MediaType::Tv) => TV_GENRES,
        None => return not_found(),
    };
    let genres: Vec<Value> = names
        .iter()
        .map(|(id, name)| json!({ "id": id, "name": name }))
        .collect();
    Json(json!({ "genres": genres })).into_response()
}

/// The platforms of the fake: TMDB's real ids, made-up logo paths.
const PLATFORMS: &[(i32, &str, &[&str])] = &[
    (8, "Netflix", &["FR", "US", "BE"]),
    (119, "Amazon Prime Video", &["FR", "US", "BE"]),
    (337, "Disney Plus", &["FR", "US", "BE"]),
    (381, "Canal+", &["FR", "BE"]),
    (1899, "Max", &["FR", "US"]),
    (15, "Hulu", &["US"]),
    (234, "Arte", &["FR", "BE"]),
    (2, "Apple TV", &["FR", "US", "BE"]),
];

fn platform(id: i32) -> Value {
    let (id, name, _) = PLATFORMS
        .iter()
        .find(|(known, _, _)| *known == id)
        .copied()
        .unwrap_or((id, "Unknown", &[]));
    json!({
        "provider_id": id,
        "provider_name": name,
        "logo_path": format!("/fake-{id}.png"),
        "display_priority": PLATFORMS.iter().position(|(known, _, _)| *known == id).unwrap_or(99),
    })
}

async fn watch_regions(State(fake): State<TmdbFake>, headers: HeaderMap) -> Response {
    if let Some(refusal) = fake.refusal(&headers) {
        return refusal;
    }
    let regions = [
        ("BE", "Belgium", "Belgique"),
        ("FR", "France", "France"),
        ("US", "United States of America", "États-Unis"),
    ];
    let results: Vec<Value> = regions
        .iter()
        .map(|(code, english, native)| json!({ "iso_3166_1": code, "english_name": english, "native_name": native }))
        .collect();
    Json(json!({ "results": results })).into_response()
}

async fn watch_providers(
    State(fake): State<TmdbFake>,
    headers: HeaderMap,
    Path(media_type): Path<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    if let Some(refusal) = fake.refusal(&headers) {
        return refusal;
    }
    if MediaType::parse(&media_type).is_none() {
        return not_found();
    }
    let region = params.get("watch_region").map(String::as_str).unwrap_or("US");
    let results: Vec<Value> = PLATFORMS
        .iter()
        .filter(|(_, _, countries)| countries.contains(&region))
        .map(|(id, _, _)| platform(*id))
        .collect();
    Json(json!({ "results": results })).into_response()
}

/// Where the titles of the fake are streamed: a few in France, some elsewhere only.
async fn title_providers(
    State(fake): State<TmdbFake>,
    headers: HeaderMap,
    Path((media_type, id)): Path<(String, String)>,
) -> Response {
    if let Some(refusal) = fake.refusal(&headers) {
        return refusal;
    }
    let Some(media_type) = MediaType::parse(&media_type) else {
        return not_found();
    };
    let Some(title) = id.parse().ok().and_then(|id| titles::find(media_type, id)) else {
        return not_found();
    };
    let country = |code: &str, flatrate: &[i32], rent: &[i32]| {
        json!({
            "link": format!("https://www.themoviedb.org/{}/{}/watch?locale={code}", media_type.as_str(), title.tmdb_id),
            "flatrate": flatrate.iter().map(|id| platform(*id)).collect::<Vec<_>>(),
            "rent": rent.iter().map(|id| platform(*id)).collect::<Vec<_>>(),
            "buy": rent.iter().map(|id| platform(*id)).collect::<Vec<_>>(),
        })
    };
    let results = match title.tmdb_id {
        // The Matrix.
        603 => json!({ "FR": country("FR", &[8], &[2]), "US": country("US", &[8, 1899], &[2]) }),
        // Arrival.
        329_865 => json!({ "FR": country("FR", &[381], &[2]), "US": country("US", &[119], &[2]) }),
        // Inception: on Netflix in the United States only.
        27_205 => json!({ "FR": country("FR", &[119], &[2]), "US": country("US", &[8], &[2]) }),
        // Breaking Bad.
        1396 => json!({ "FR": country("FR", &[8], &[]), "US": country("US", &[8], &[]) }),
        // Game of Thrones.
        1399 => json!({ "FR": country("FR", &[1899], &[2]), "US": country("US", &[1899], &[2]) }),
        _ => json!({ "FR": country("FR", &[], &[2]) }),
    };
    Json(json!({ "id": title.tmdb_id, "results": results })).into_response()
}
