//! Fake Jellyfin: address check, sign-in, token check, sign-out, and the items of its
//! library with what the user watched.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use axum::{
    Json, Router,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{JELLYFIN_PASSWORD, JELLYFIN_TOKEN, JELLYFIN_USER, JELLYFIN_VERSION, titles, unauthorized};
use crate::connectors::tmdb::MediaType;

const USER_ID: &str = "5e2f0c7a9b1d4e3f8a6b2c1d0e9f8a7b";
const SERVER_ID: &str = "0f6b3a52c5c84d6f9d8f0a5d2b3c4e5f";

/// Which ids of the other sites an item carries. Jellyfin has them from the files'
/// metadata, and some are missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ids {
    All,
    /// No TMDB id: Askarr has to ask TMDB for it.
    WithoutTmdb,
    None,
}

#[derive(Debug, Default)]
struct JellyfinState {
    signed_in: bool,
    items: Vec<Value>,
}

/// Handle on the fake Jellyfin: the tests fill its library and end its session.
#[derive(Debug, Clone, Default)]
pub struct JellyfinFake(Arc<Mutex<JellyfinState>>);

impl JellyfinFake {
    fn state(&self) -> MutexGuard<'_, JellyfinState> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn put(&self, item: Value) {
        let mut state = self.state();
        state.items.retain(|known| known["Id"] != item["Id"]);
        state.items.push(item);
    }

    /// A film of the catalogue, watched to the end at `last_played` or only started.
    pub fn movie(&self, tmdb_id: i32, played: bool, last_played: &str, ids: Ids) {
        let Some(title) = titles::find(MediaType::Movie, tmdb_id) else {
            return;
        };
        let mut providers = serde_json::Map::new();
        if ids != Ids::None {
            providers.insert("Imdb".into(), json!(title.imdb_id()));
        }
        if ids == Ids::All {
            providers.insert("Tmdb".into(), json!(tmdb_id.to_string()));
        }
        self.put(json!({
            "Id": format!("jf-movie-{tmdb_id}"),
            "Name": title.original_title,
            "Type": "Movie",
            "ProductionYear": title.year,
            "ProviderIds": providers,
            "UserData": {
                "Played": played,
                "PlayCount": 1,
                "PlayedPercentage": if played { 100.0 } else { 12.5 },
                "LastPlayedDate": last_played,
                "IsFavorite": false,
            },
        }));
    }

    /// A series of the catalogue with `watched` of its `episodes` watched. Adding it
    /// again replaces it: the person watched more.
    pub fn series(&self, tmdb_id: i32, watched: i32, episodes: i32, last_played: &str, ids: Ids) {
        let Some(title) = titles::find(MediaType::Tv, tmdb_id) else {
            return;
        };
        let mut providers = serde_json::Map::new();
        if ids != Ids::None {
            providers.insert("Tvdb".into(), json!(title.tvdb_id.to_string()));
            providers.insert("Imdb".into(), json!(title.imdb_id()));
        }
        if ids == Ids::All {
            providers.insert("Tmdb".into(), json!(tmdb_id.to_string()));
        }
        self.put(json!({
            "Id": format!("jf-series-{tmdb_id}"),
            "Name": title.original_title,
            "Type": "Series",
            "ProductionYear": title.year,
            "ProviderIds": providers,
            "RecursiveItemCount": episodes,
            "UserData": {
                "Played": watched >= episodes,
                "UnplayedItemCount": (episodes - watched).max(0),
                "PlayCount": 0,
                "LastPlayedDate": last_played,
                "IsFavorite": false,
            },
        }));
    }

    /// Ends the session, as when the token is revoked on the Jellyfin side.
    pub fn end_session(&self) {
        self.state().signed_in = false;
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Credentials {
    username: String,
    pw: String,
}

fn has_token(headers: &HeaderMap) -> bool {
    headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains(&format!(r#"Token="{JELLYFIN_TOKEN}""#)))
}

pub(super) fn router(fake: JellyfinFake) -> Router {
    Router::new()
        .route("/System/Info/Public", get(public_info))
        .route("/Users/AuthenticateByName", post(authenticate))
        .route("/Users/Me", get(me))
        .route("/Sessions/Logout", post(logout))
        .route("/Items", get(items))
        .with_state(fake)
}

async fn public_info() -> Response {
    Json(json!({
        "LocalAddress": "http://127.0.0.1:8096",
        "ServerName": "dev",
        "Version": JELLYFIN_VERSION,
        "ProductName": "Jellyfin Server",
        "Id": SERVER_ID,
        "StartupWizardCompleted": true
    }))
    .into_response()
}

async fn authenticate(State(fake): State<JellyfinFake>, Json(credentials): Json<Credentials>) -> Response {
    if credentials.username != JELLYFIN_USER || credentials.pw != JELLYFIN_PASSWORD {
        return unauthorized();
    }
    fake.state().signed_in = true;
    Json(json!({
        "AccessToken": JELLYFIN_TOKEN,
        "ServerId": SERVER_ID,
        "User": { "Id": USER_ID, "Name": JELLYFIN_USER, "Policy": { "IsAdministrator": false } }
    }))
    .into_response()
}

async fn me(State(fake): State<JellyfinFake>, headers: HeaderMap) -> Response {
    if !has_token(&headers) || !fake.state().signed_in {
        return unauthorized();
    }
    Json(json!({ "Name": JELLYFIN_USER, "Id": USER_ID })).into_response()
}

async fn logout(State(fake): State<JellyfinFake>, headers: HeaderMap) -> Response {
    if !has_token(&headers) {
        return unauthorized();
    }
    fake.state().signed_in = false;
    StatusCode::NO_CONTENT.into_response()
}

/// `GET /Items`, with the parameters Askarr sends: the kinds of items, the "watched to
/// the end" filter, and the page.
async fn items(
    State(fake): State<JellyfinFake>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let state = fake.state();
    if !has_token(&headers) || !state.signed_in {
        return unauthorized();
    }
    if params.get("userId").map(String::as_str) != Some(USER_ID) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let kinds: Vec<&str> = params
        .get("IncludeItemTypes")
        .map(|kinds| kinds.split(',').collect())
        .unwrap_or_default();
    let played_only = params.get("Filters").is_some_and(|filters| filters == "IsPlayed");
    let number = |name: &str, default: usize| {
        params
            .get(name)
            .and_then(|raw| raw.parse().ok())
            .unwrap_or(default)
    };
    let kept: Vec<&Value> = state
        .items
        .iter()
        .filter(|item| kinds.is_empty() || item["Type"].as_str().is_some_and(|kind| kinds.contains(&kind)))
        .filter(|item| !played_only || item["UserData"]["Played"] == true)
        .collect();
    let start = number("StartIndex", 0);
    let page: Vec<&Value> = kept
        .iter()
        .skip(start)
        .take(number("Limit", usize::MAX))
        .copied()
        .collect();
    Json(json!({ "Items": page, "TotalRecordCount": kept.len(), "StartIndex": start })).into_response()
}
