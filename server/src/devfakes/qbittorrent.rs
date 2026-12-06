//! Fake qBittorrent: a sign-in that gives a cookie, its version, its totals and a few
//! torrents, some well shared, some not, one still coming. It also lists the downloads
//! of the fake Radarr and Sonarr, as the real one holds theirs.
//!
//! It answers as qBittorrent 5 does: 401 to a wrong password, 403 to a read without
//! the cookie, and a version as plain text.

use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde_json::{Value, json};

use super::arr::ArrFake;

pub const USER: &str = "dev";
pub const PASSWORD: &str = "dev";
pub const VERSION: &str = "v5.3.1";
const COOKIE: &str = "QBT_SID_8080=dev-session";
const GB: f64 = 1024.0 * 1024.0 * 1024.0;

/// `services` are the fake Radarr and Sonarr whose downloads it holds.
pub(super) fn router(services: Vec<ArrFake>) -> Router {
    Router::new()
        .route("/api/v2/auth/login", post(sign_in))
        .route("/api/v2/app/version", get(version))
        .route("/api/v2/sync/maindata", get(main_data))
        .route("/api/v2/torrents/info", get(torrents))
        .with_state(services)
}

async fn sign_in(body: String) -> Response {
    let sent = |name: &str| {
        url::form_urlencoded::parse(body.as_bytes())
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    };
    if sent("username").as_deref() != Some(USER) || sent("password").as_deref() != Some(PASSWORD) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    (
        [(
            header::SET_COOKIE,
            format!("{COOKIE}; HttpOnly; SameSite=Strict; path=/"),
        )],
        "Ok.",
    )
        .into_response()
}

fn refused(headers: &HeaderMap) -> bool {
    headers.get(header::COOKIE).and_then(|value| value.to_str().ok()) != Some(COOKIE)
}

async fn version(headers: HeaderMap) -> Response {
    if refused(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    VERSION.into_response()
}

async fn main_data(headers: HeaderMap) -> Response {
    if refused(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    Json(json!({
        "rid": 1,
        "full_update": true,
        "server_state": {
            "alltime_dl": 96.0 * GB,
            // More than its torrents sent: some were removed since.
            "alltime_ul": 62.0 * GB,
            "up_info_speed": 184_320,
            "dl_info_speed": 0,
            "global_ratio": "0.65",
            "connection_status": "connected",
        },
    }))
    .into_response()
}

fn torrent(
    name: &str,
    category: &str,
    gb: f64,
    seeders: i64,
    leechers: i64,
    ratio: f64,
    progress: f64,
) -> Value {
    json!({
        "hash": format!("{:040x}", name.len() * 7919 + name.bytes().map(usize::from).sum::<usize>()),
        "name": name,
        "category": category,
        "size": gb * GB,
        "progress": progress,
        "num_complete": seeders,
        "num_incomplete": leechers,
        "num_seeds": 0,
        "num_leechs": 0,
        "ratio": ratio,
        "uploaded": gb * GB * ratio,
        "downloaded": gb * GB * progress,
        "state": if progress < 1.0 { "downloading" } else { "stalledUP" },
    })
}

async fn torrents(State(services): State<Vec<ArrFake>>, headers: HeaderMap) -> Response {
    if refused(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let mut torrents = vec![
        torrent(
            "Inception.2010.MULTi.1080p.BluRay.x265-DEV",
            "radarr",
            3.4,
            1912,
            8,
            0.12,
            1.0,
        ),
        torrent(
            "Spirited.Away.2001.MULTi.1080p.BluRay.x264-DEV",
            "radarr",
            2.8,
            13,
            6,
            1.84,
            1.0,
        ),
        torrent(
            "Parasite.2019.MULTi.1080p.WEB.x264-DEV",
            "radarr",
            3.1,
            240,
            3,
            0.31,
            1.0,
        ),
        torrent(
            "Stranger.Things.S01.MULTi.1080p.WEB.x265-DEV",
            "tv-sonarr",
            11.6,
            19,
            0,
            0.52,
            1.0,
        ),
        torrent(
            "Game.of.Thrones.S01.MULTi.1080p.BluRay.x265-DEV",
            "tv-sonarr",
            14.2,
            4,
            9,
            2.6,
            1.0,
        ),
        // A tracker that said nothing.
        torrent(
            "Some.Old.Film.1962.1080p.BluRay.x264-DEV",
            "",
            1.9,
            -1,
            -1,
            0.0,
            1.0,
        ),
        // Still coming: not a shared file yet.
        torrent(
            "The.Matrix.1999.MULTi.1080p.BluRay.x264-DEV",
            "radarr",
            3.5,
            120,
            40,
            0.0,
            0.4,
        ),
    ];
    torrents.extend(services.iter().flat_map(ArrFake::torrents));
    Json(torrents).into_response()
}
