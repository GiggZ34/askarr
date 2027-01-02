//! Fake Dispatcharr: its version, and its two lists of video on demand.
//!
//! The lists hold a film and a series of the fake catalogue, and a title of each kind
//! that carries no TMDB id, which Askarr must leave out. The version answers without a
//! key, as the real one does; the lists ask for it.

use axum::{
    Json, Router,
    extract::Query,
    http::HeaderMap,
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::unauthorized;

pub const KEY: &str = "dev-dispatcharr-key";
pub const VERSION: &str = "0.27.0";
/// The film offered on demand: Inception.
pub const VOD_MOVIE: i32 = 27_205;
/// The series offered on demand: Breaking Bad.
pub const VOD_SERIES: i32 = 1396;

pub(super) fn router() -> Router {
    Router::new()
        .route("/api/core/version/", get(version))
        .route("/api/vod/movies/", get(movies))
        .route("/api/vod/series/", get(series))
}

fn refused(headers: &HeaderMap) -> bool {
    headers.get("x-api-key").and_then(|value| value.to_str().ok()) != Some(KEY)
}

async fn version() -> Json<Value> {
    Json(json!({ "version": VERSION, "timestamp": "20261201000000" }))
}

#[derive(Deserialize)]
struct Paging {
    page: Option<usize>,
    page_size: Option<usize>,
}

async fn movies(headers: HeaderMap, Query(paging): Query<Paging>) -> Response {
    let titles = [
        json!({ "id": 1, "uuid": "6f1c1c0e-0000-4000-8000-000000000001", "name": "Inception", "year": 2010, "tmdb_id": VOD_MOVIE.to_string() }),
        json!({ "id": 2, "uuid": "6f1c1c0e-0000-4000-8000-000000000002", "name": "A film the list does not identify", "year": 1999, "tmdb_id": null }),
    ];
    list(&headers, &paging, "movies", &titles)
}

async fn series(headers: HeaderMap, Query(paging): Query<Paging>) -> Response {
    let titles = [
        json!({ "id": 1, "uuid": "6f1c1c0e-0000-4000-8000-000000000011", "name": "Breaking Bad", "year": 2008, "tmdb_id": VOD_SERIES.to_string() }),
        json!({ "id": 2, "uuid": "6f1c1c0e-0000-4000-8000-000000000012", "name": "A series the list does not identify", "year": 2001, "tmdb_id": "" }),
    ];
    list(&headers, &paging, "series", &titles)
}

/// A page of a list, as Django REST framework gives it.
fn list(headers: &HeaderMap, paging: &Paging, name: &str, titles: &[Value]) -> Response {
    if refused(headers) {
        return unauthorized();
    }
    let size = paging.page_size.unwrap_or(20).max(1);
    let page = paging.page.unwrap_or(1).max(1);
    let results: Vec<&Value> = titles.iter().skip((page - 1) * size).take(size).collect();
    let next = (page * size < titles.len()).then(|| {
        format!(
            "http://dispatcharr/api/vod/{name}/?page={}&page_size={size}",
            page + 1
        )
    });
    Json(json!({ "count": titles.len(), "next": next, "previous": null, "results": results })).into_response()
}
