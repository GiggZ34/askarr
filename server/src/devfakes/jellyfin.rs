//! Fake Jellyfin: address check, sign-in, token check, sign-out, and the items of its
//! library with what each user watched. It has the account Askarr's owner links, and
//! the accounts the tests add for the other people of the installation.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use axum::{
    Json, Router,
    extract::{Path, Query, State},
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
    /// The sessions that are open: the token, then the id and the name of the account.
    sessions: Vec<(String, String, String)>,
    /// How many sessions were opened: each one gets a token of its own.
    opened: usize,
    /// Name and password of the accounts beside the owner's.
    members: Vec<(String, String)>,
    /// The ids of the accounts disabled by the administrator.
    disabled: Vec<String>,
    /// What each account watched: its id, then the item.
    items: Vec<(String, Value)>,
}

/// The id of an account added with [`JellyfinFake::add_member`].
pub fn member_id(name: &str) -> String {
    format!("member-{}", name.to_lowercase())
}

/// Handle on the fake Jellyfin: the tests fill its library and end its session.
#[derive(Debug, Clone, Default)]
pub struct JellyfinFake(Arc<Mutex<JellyfinState>>);

impl JellyfinFake {
    fn state(&self) -> MutexGuard<'_, JellyfinState> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn put(&self, user_id: &str, item: Value) {
        let mut state = self.state();
        state
            .items
            .retain(|(owner, known)| owner != user_id || known["Id"] != item["Id"]);
        state.items.push((user_id.to_owned(), item));
    }

    /// Another account of this Jellyfin: someone who signs in to Askarr with it.
    pub fn add_member(&self, name: &str, password: &str) {
        let mut state = self.state();
        state.members.retain(|(known, _)| known != name);
        state.members.push((name.to_owned(), password.to_owned()));
    }

    /// A film the owner's account watched to the end at `last_played`, or only started.
    pub fn movie(&self, tmdb_id: i32, played: bool, last_played: &str, ids: Ids) {
        self.movie_of(USER_ID, tmdb_id, played, last_played, ids);
    }

    /// A film a member's account watched to the end.
    pub fn member_movie(&self, name: &str, tmdb_id: i32, last_played: &str) {
        self.movie_of(&member_id(name), tmdb_id, true, last_played, Ids::All);
    }

    fn movie_of(&self, user_id: &str, tmdb_id: i32, played: bool, last_played: &str, ids: Ids) {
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
        self.put(
            user_id,
            json!({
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
            }),
        );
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
        self.put(
            USER_ID,
            json!({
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
            }),
        );
    }

    /// Deletes a member's account: its sessions end with it.
    pub fn remove_member(&self, name: &str) {
        let mut state = self.state();
        state.members.retain(|(known, _)| known != name);
        let id = member_id(name);
        state.sessions.retain(|(_, known, _)| *known != id);
    }

    /// Disables a member's account: its sessions end, the account stays.
    pub fn disable_member(&self, name: &str) {
        let mut state = self.state();
        let id = member_id(name);
        state.sessions.retain(|(_, known, _)| *known != id);
        state.disabled.push(id);
    }

    /// Ends a member's session only, as when they sign out of every device.
    pub fn end_member_session(&self, name: &str) {
        let id = member_id(name);
        self.state().sessions.retain(|(_, known, _)| *known != id);
    }

    /// Ends the owner's session, as when the token is revoked on the Jellyfin side.
    pub fn end_session(&self) {
        self.state().sessions.retain(|(_, id, _)| id != USER_ID);
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Credentials {
    username: String,
    pw: String,
}

/// The token a request carries, as Askarr sends it.
fn token(headers: &HeaderMap) -> Option<String> {
    let header = headers.get("authorization")?.to_str().ok()?;
    let (_, rest) = header.split_once(r#"Token=""#)?;
    Some(rest.split('"').next()?.to_owned())
}

/// The account whose open session a request belongs to: its id and its name.
fn signed_in(state: &JellyfinState, headers: &HeaderMap) -> Option<(String, String)> {
    let token = token(headers)?;
    state
        .sessions
        .iter()
        .find(|(known, _, _)| *known == token)
        .map(|(_, id, name)| (id.clone(), name.clone()))
}

pub(super) fn router(fake: JellyfinFake) -> Router {
    Router::new()
        .route("/System/Info/Public", get(public_info))
        .route("/Users/AuthenticateByName", post(authenticate))
        .route("/Users/Me", get(me))
        .route("/Users/{id}", get(user))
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
    let mut state = fake.state();
    let (id, name) = if credentials.username == JELLYFIN_USER && credentials.pw == JELLYFIN_PASSWORD {
        (USER_ID.to_owned(), JELLYFIN_USER.to_owned())
    } else {
        // Jellyfin takes the name whatever its capitals, and answers with its own.
        let member = state.members.iter().find(|(name, password)| {
            name.eq_ignore_ascii_case(&credentials.username) && *password == credentials.pw
        });
        let Some((name, _)) = member else {
            return unauthorized();
        };
        (member_id(name), name.clone())
    };
    // Like Jellyfin: each sign-in opens a session of its own, closed on its own.
    state.opened += 1;
    let token = match state.opened {
        1 if id == USER_ID => JELLYFIN_TOKEN.to_owned(),
        opened => format!("{JELLYFIN_TOKEN}-{opened}"),
    };
    state.sessions.push((token.clone(), id.clone(), name.clone()));
    Json(json!({
        "AccessToken": token,
        "ServerId": SERVER_ID,
        "User": { "Id": id, "Name": name, "Policy": { "IsAdministrator": false } }
    }))
    .into_response()
}

async fn me(State(fake): State<JellyfinFake>, headers: HeaderMap) -> Response {
    match signed_in(&fake.state(), &headers) {
        Some((id, name)) => Json(json!({ "Name": name, "Id": id })).into_response(),
        None => unauthorized(),
    }
}

/// An account, as the owner's administrator session reads it.
async fn user(State(fake): State<JellyfinFake>, headers: HeaderMap, Path(id): Path<String>) -> Response {
    let state = fake.state();
    match signed_in(&state, &headers) {
        Some((caller, _)) if caller == USER_ID => {}
        Some(_) => return StatusCode::FORBIDDEN.into_response(),
        None => return unauthorized(),
    }
    let known = id == USER_ID || state.members.iter().any(|(name, _)| member_id(name) == id);
    if !known {
        return StatusCode::NOT_FOUND.into_response();
    }
    Json(json!({ "Id": id, "Policy": { "IsDisabled": state.disabled.contains(&id), "IsAdministrator": id == USER_ID } }))
        .into_response()
}

async fn logout(State(fake): State<JellyfinFake>, headers: HeaderMap) -> Response {
    let Some(token) = token(&headers) else {
        return unauthorized();
    };
    fake.state().sessions.retain(|(known, _, _)| *known != token);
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
    let Some((user_id, _)) = signed_in(&state, &headers) else {
        return unauthorized();
    };
    // An account only reads what it watched itself.
    if params.get("userId") != Some(&user_id) {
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
        .filter(|(owner, _)| *owner == user_id)
        .map(|(_, item)| item)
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
