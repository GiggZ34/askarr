//! API tests for the import of the Jellyfin watch history.
//! Run on SQLite by default, and on PostgreSQL or MySQL with ASKARR_TEST_DATABASE_URL.

mod common;

use askarr::devfakes::{self, Ids};
use axum::http::{Method, StatusCode};
use common::{Response, TestApp};
use serde_json::{Value, json};

const MATRIX: i32 = 603;
const INCEPTION: i32 = 27_205;
const BEBOP: i32 = 30_991;
const BREAKING_BAD: i32 = devfakes::SEEDED_SERIES;

const NOVEMBER: &str = "2026-11-20T21:00:00.0000000Z";
const OCTOBER: &str = "2026-10-01T20:00:00.0000000Z";

async fn ready() -> (TestApp, String) {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    devfakes::configure(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
    (app, token)
}

async fn connect(app: &TestApp, token: &str) {
    let connected = app
        .post(
            "/api/v1/connections/jellyfin/connect",
            token,
            json!({
                "url": app.fakes.jellyfin_url,
                "username": devfakes::JELLYFIN_USER,
                "password": devfakes::JELLYFIN_PASSWORD,
            }),
        )
        .await;
    assert_eq!(connected.status, StatusCode::OK, "{}", connected.text);
}

async fn sync(app: &TestApp, token: &str) -> Response {
    app.post("/api/v1/jellyfin/sync", token, json!({})).await
}

/// The counts of an import that worked.
async fn imported(app: &TestApp, token: &str) -> (u64, u64, u64) {
    let report = sync(app, token).await;
    assert_eq!(report.status, StatusCode::OK, "{}", report.text);
    assert!(report.body["lastSyncAt"].is_string());
    let count = |name: &str| report.body[name].as_u64().expect("count");
    (count("created"), count("updated"), count("ignored"))
}

/// The record a title carries, or `null`.
async fn fiche(app: &TestApp, token: &str, media_type: &str, tmdb_id: i32) -> Value {
    let title = app
        .get(&format!("/api/v1/titles/{media_type}/{tmdb_id}"), token)
        .await;
    assert_eq!(title.status, StatusCode::OK, "{}", title.text);
    title.body["fiche"].clone()
}

#[tokio::test]
async fn what_was_watched_becomes_records_without_a_rating() {
    let (app, token) = ready().await;
    connect(&app, &token).await;
    let jellyfin = &app.fakes.jellyfin;
    jellyfin.movie(MATRIX, true, NOVEMBER, Ids::All);
    // Only started: no record.
    jellyfin.movie(INCEPTION, false, NOVEMBER, Ids::All);
    jellyfin.series(BEBOP, 12, 26, NOVEMBER, Ids::All);
    jellyfin.series(BREAKING_BAD, 62, 62, OCTOBER, Ids::All);

    assert_eq!(imported(&app, &token).await, (3, 0, 0));

    let matrix = fiche(&app, &token, "movie", MATRIX).await;
    assert_eq!(matrix["watchStatus"], "watched");
    assert_eq!(matrix["rating"], Value::Null);
    assert_eq!(matrix["watchedAt"], "2026-11-20T21:00:00Z");
    assert_eq!(fiche(&app, &token, "movie", INCEPTION).await, Value::Null);

    let series = app.get("/api/v1/fiches?type=tv", &token).await;
    let by_title = |title: &str| {
        series.body["items"]
            .as_array()
            .expect("items")
            .iter()
            .find(|fiche| fiche["title"]["title"] == title)
            .cloned()
            .unwrap_or_else(|| panic!("no record for {title}: {}", series.text))
    };
    let bebop = by_title("Cowboy Bebop");
    assert_eq!(bebop["watchStatus"], "in_progress");
    assert_eq!(bebop["episodesWatched"], 12);
    assert_eq!(bebop["source"], "jellyfin");
    assert_eq!(bebop["watchedAt"], Value::Null);
    let breaking_bad = by_title("Breaking Bad");
    assert_eq!(breaking_bad["watchStatus"], "watched");
    assert_eq!(breaking_bad["episodesWatched"], 62);

    // The library knows what was watched, and the settings when.
    let watched = app.get("/api/v1/library?type=tv&watch=watched", &token).await;
    assert_eq!(watched.body["items"][0]["title"], "Breaking Bad");
    let settings = app.get("/api/v1/settings", &token).await;
    assert!(
        settings.body["jellyfin"]["lastSyncAt"].is_string(),
        "{}",
        settings.text
    );

    // Nothing new: nothing changes.
    assert_eq!(imported(&app, &token).await, (0, 0, 0));

    // The series was finished since.
    jellyfin.series(BEBOP, 26, 26, NOVEMBER, Ids::All);
    assert_eq!(imported(&app, &token).await, (0, 1, 0));
    let bebop = fiche(&app, &token, "tv", BEBOP).await;
    assert_eq!(bebop["watchStatus"], "watched");
    assert_eq!(bebop["watchedAt"], "2026-11-20T21:00:00Z");
}

#[tokio::test]
async fn a_rating_and_a_review_given_by_hand_are_kept() {
    let (app, token) = ready().await;
    let written = app
        .call(
            Method::PUT,
            &format!("/api/v1/titles/movie/{MATRIX}/fiche"),
            Some(&token),
            Some(json!({ "rating": 9, "review": "Une claque." })),
        )
        .await;
    assert_eq!(written.status, StatusCode::OK, "{}", written.text);
    let id = written.body["id"].as_str().expect("id").to_owned();

    connect(&app, &token).await;
    app.fakes.jellyfin.movie(MATRIX, true, NOVEMBER, Ids::All);
    assert_eq!(imported(&app, &token).await, (0, 1, 0));

    let kept = app.get(&format!("/api/v1/fiches/{id}"), &token).await;
    assert_eq!(kept.body["rating"], 9);
    assert_eq!(kept.body["review"], "Une claque.");
    assert_eq!(kept.body["source"], "manual");
    // The import brought the date of the viewing.
    assert_eq!(kept.body["watchedAt"], "2026-11-20T21:00:00Z");
}

#[tokio::test]
async fn an_item_is_matched_by_its_other_ids_or_left_out() {
    let (app, token) = ready().await;
    connect(&app, &token).await;
    let jellyfin = &app.fakes.jellyfin;
    // Without a TMDB id: found by IMDb for a film, by TVDB for a series.
    jellyfin.movie(MATRIX, true, NOVEMBER, Ids::WithoutTmdb);
    jellyfin.series(BEBOP, 26, 26, NOVEMBER, Ids::WithoutTmdb);
    // Without any id: counted, not recorded.
    jellyfin.movie(INCEPTION, true, NOVEMBER, Ids::None);

    assert_eq!(imported(&app, &token).await, (2, 0, 1));
    assert_eq!(
        fiche(&app, &token, "movie", MATRIX).await["watchStatus"],
        "watched"
    );
    assert_eq!(fiche(&app, &token, "tv", BEBOP).await["watchStatus"], "watched");
    assert_eq!(fiche(&app, &token, "movie", INCEPTION).await, Value::Null);
}

#[tokio::test]
async fn the_import_needs_a_live_session() {
    let (app, token) = ready().await;
    let not_connected = sync(&app, &token).await;
    assert_eq!(
        not_connected.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        not_connected.text
    );
    assert_eq!(not_connected.body["error"]["code"], "setting_missing");

    connect(&app, &token).await;
    app.fakes.jellyfin.movie(MATRIX, true, NOVEMBER, Ids::All);
    // The token was revoked on the Jellyfin side.
    app.fakes.jellyfin.end_session();
    let refused = sync(&app, &token).await;
    assert_eq!(refused.status, StatusCode::BAD_GATEWAY, "{}", refused.text);
    assert_eq!(refused.body["error"]["code"], "jellyfin_unauthorized");
    assert_eq!(fiche(&app, &token, "movie", MATRIX).await, Value::Null);
}
