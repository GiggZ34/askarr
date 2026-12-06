//! Fake Prowlarr: its status, and a search that answers from the fake catalogue.
//!
//! By TMDB id, as an indexer that knows ids does, a title has two releases: one of
//! 3.5 GB shared by 120 people, one of 12 GB shared by 40, each carrying the id. By
//! words, as the other indexers do, it has one of 1.2 GB shared by 15 that carries no
//! id, and a stranger comes back with it, which Askarr must leave out.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use axum::{
    Json, Router,
    extract::{Query, State},
    http::HeaderMap,
    response::{IntoResponse, Response},
    routing::get,
};
use serde_json::{Value, json};

use super::{
    titles::{CATALOGUE, FakeTitle},
    unauthorized,
};
use crate::connectors::tmdb::MediaType;

pub const KEY: &str = "dev-prowlarr-key";
pub const VERSION: &str = "3.1.0.5799";
const GB: f64 = 1024.0 * 1024.0 * 1024.0;

#[derive(Debug, Default)]
struct FakeState {
    /// Searches received since the start.
    searches: usize,
    /// Titles the indexers have nothing for.
    missing: Vec<i32>,
    /// No release says which title it is.
    without_ids: bool,
}

/// Handle on the fake Prowlarr. The tests use it to empty the indexers of a title and to
/// count the searches.
#[derive(Debug, Clone, Default)]
pub struct ProwlarrFake(Arc<Mutex<FakeState>>);

impl ProwlarrFake {
    fn state(&self) -> MutexGuard<'_, FakeState> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// From now on the indexers have nothing for this title.
    pub fn without(&self, tmdb_id: i32) {
        self.state().missing.push(tmdb_id);
    }

    /// From now on no release carries the id of its title.
    pub fn without_ids(&self) {
        self.state().without_ids = true;
    }

    pub fn searches(&self) -> usize {
        self.state().searches
    }
}

pub(super) fn router(fake: ProwlarrFake) -> Router {
    Router::new()
        .route("/api/v1/system/status", get(status))
        .route("/api/v1/search", get(search))
        .with_state(fake)
}

fn refused(headers: &HeaderMap) -> bool {
    headers.get("x-api-key").and_then(|value| value.to_str().ok()) != Some(KEY)
}

async fn status(headers: HeaderMap) -> Response {
    if refused(&headers) {
        return unauthorized();
    }
    Json(json!({ "appName": "Prowlarr", "instanceName": "Prowlarr", "version": VERSION })).into_response()
}

fn release(title: &FakeTitle, name: String, gb: f64, seeders: i64, indexer: &str, with_id: bool) -> Value {
    json!({
        "guid": format!("{indexer}-{}-{gb}", title.tmdb_id),
        "title": name,
        "size": (gb * GB) as i64,
        "seeders": seeders,
        "leechers": seeders / 10,
        "indexer": indexer,
        "protocol": "torrent",
        "tmdbId": if with_id { title.tmdb_id } else { 0 },
        "categories": [{ "id": if title.media_type == MediaType::Movie { 2000 } else { 5000 } }],
    })
}

/// The name of a release as the indexers write it: dots, the year of a film, the
/// season of a series.
fn dotted(title: &FakeTitle, name: &str, quality: &str) -> String {
    let name = name.replace([' ', ':'], ".").replace("..", ".");
    match title.media_type {
        MediaType::Movie => format!("{name}.{}.MULTI.{quality}.x265-FAKE", title.year),
        MediaType::Tv => format!("{name}.S01.MULTI.{quality}.x265-FAKE"),
    }
}

async fn search(
    State(fake): State<ProwlarrFake>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    if refused(&headers) {
        return unauthorized();
    }
    let (missing, with_ids) = {
        let mut state = fake.state();
        state.searches += 1;
        (state.missing.clone(), !state.without_ids)
    };
    let query = params.get("query").cloned().unwrap_or_default();
    let kind = params.get("type").map(String::as_str).unwrap_or("search");
    let media_type = match params.get("categories").map(String::as_str) {
        Some("5000") => MediaType::Tv,
        _ => MediaType::Movie,
    };
    let known = |title: &&FakeTitle| title.media_type == media_type && !missing.contains(&title.tmdb_id);

    // By id: only the indexer that knows ids answers, and exactly.
    if kind != "search" {
        let id: Option<i32> = query
            .strip_prefix("{TmdbId:")
            .and_then(|rest| rest.strip_suffix('}'))
            .and_then(|id| id.parse().ok());
        let found: Vec<Value> = CATALOGUE
            .iter()
            .filter(known)
            .filter(|title| Some(title.tmdb_id) == id)
            .flat_map(|title| {
                [
                    release(
                        title,
                        dotted(title, title.original_title, "1080p"),
                        3.5,
                        120,
                        "IdIndexer",
                        with_ids,
                    ),
                    release(
                        title,
                        dotted(title, title.original_title, "2160p"),
                        12.0,
                        40,
                        "IdIndexer",
                        with_ids,
                    ),
                ]
            })
            .collect();
        return Json(found).into_response();
    }

    // By words: the year a film is asked with is not part of its name.
    let words = query.to_lowercase();
    let name = words
        .rsplit_once(' ')
        .filter(|(_, last)| last.len() == 4 && last.chars().all(|c| c.is_ascii_digit()))
        .map_or(words.as_str(), |(name, _)| name)
        .to_owned();
    let mut found: Vec<Value> = CATALOGUE
        .iter()
        .filter(known)
        .filter(|title| !name.is_empty() && title.matches(&name))
        .map(|title| {
            release(
                title,
                dotted(title, title.title, "720p"),
                1.2,
                15,
                "WordIndexer",
                false,
            )
        })
        .collect();
    if !found.is_empty() {
        found.push(json!({
            "guid": "stranger",
            "title": "Something.Else.Entirely.2001.FRENCH.720p",
            "size": (0.7 * GB) as i64,
            "seeders": 999,
            "leechers": 1,
            "indexer": "WordIndexer",
        }));
    }
    Json(found).into_response()
}
