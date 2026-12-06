//! API tests for what a title says of itself between its addition and its file: the
//! search of the service, then the download as the queue and qBittorrent tell it.

mod common;

use askarr::{devfakes, settings::QbittorrentSettings};
use axum::http::StatusCode;
use common::TestApp;
use serde_json::{Value, json};

const MATRIX: i32 = 603;
const BEBOP: i32 = 30_991;

/// A server with a paired phone, every service set to the fakes, and Matrix added.
async fn with_matrix_added() -> (TestApp, String) {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    devfakes::configure(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
    add(&app, &token, "movie", MATRIX).await;
    (app, token)
}

async fn add(app: &TestApp, token: &str, media_type: &str, tmdb_id: i32) {
    let added = app
        .post(
            "/api/v1/library/additions",
            token,
            json!({ "mediaType": media_type, "tmdbId": tmdb_id }),
        )
        .await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);
}

/// The state of a title, read from the services again.
async fn state(app: &TestApp, token: &str, media_type: &str, tmdb_id: i32) -> Value {
    app.state.library.forget().await;
    let title = app
        .get(&format!("/api/v1/titles/{media_type}/{tmdb_id}"), token)
        .await;
    assert_eq!(title.status, StatusCode::OK, "{}", title.text);
    title.body["library"].clone()
}

#[tokio::test]
async fn a_wanted_title_says_whether_it_is_searched_for() {
    let (app, token) = with_matrix_added().await;

    // Nothing kept yet: Radarr takes the first release that fits.
    let waiting = state(&app, &token, "movie", MATRIX).await;
    assert_eq!(waiting["status"], "wanted");
    assert_eq!(waiting["step"], "waiting");

    app.fakes.radarr.set_searching(MATRIX, true);
    let searching = state(&app, &token, "movie", MATRIX).await;
    assert_eq!(searching["status"], "wanted");
    assert_eq!(searching["step"], "searching");

    // A film search is one question: it has no place to tell.
    assert_eq!(searching["progress"], Value::Null);
}

#[tokio::test]
async fn a_series_searched_for_says_which_episode_sonarr_is_at() {
    let (app, token) = with_matrix_added().await;
    add(&app, &token, "tv", BEBOP).await;

    // Sonarr asks the indexers for one episode after the other: the 12th of the 26
    // of the first season, the only one it monitors.
    app.fakes.sonarr.set_searching_at(BEBOP, 12);
    let searching = state(&app, &token, "tv", BEBOP).await;
    assert_eq!(searching["status"], "wanted");
    assert_eq!(searching["step"], "searching");
    assert_eq!(searching["progress"]["searchEpisode"], 12);
    assert_eq!(searching["progress"]["searchEpisodes"], 26);

    // The search over, nothing is said of it any more.
    app.fakes.sonarr.set_searching(BEBOP, false);
    let waiting = state(&app, &token, "tv", BEBOP).await;
    assert_eq!(waiting["step"], "waiting");
    assert_eq!(waiting["progress"]["searchEpisode"], Value::Null);
}

#[tokio::test]
async fn a_download_says_how_it_goes() {
    let (app, token) = with_matrix_added().await;
    app.fakes.radarr.set_downloading(MATRIX, 40);

    let running = state(&app, &token, "movie", MATRIX).await;
    assert_eq!(running["status"], "downloading");
    assert_eq!(running["step"], "downloading");
    assert_eq!(running["progress"]["percent"], 40);
    assert_eq!(running["progress"]["bytesPerSecond"], 12 * 1024 * 1024);
    assert_eq!(running["progress"]["secondsLeft"], 480);
    assert_eq!(running["progress"]["sources"], 24);

    // Each state of the torrent, and what the title then says. Speed, time left and
    // sources are those of a download that runs: they go with it.
    for (torrent, sources, step) in [
        ("queuedDL", 0, "queued"),
        ("stalledDL", 0, "stalled"),
        ("pausedDL", 0, "paused"),
    ] {
        app.fakes.radarr.set_torrent(MATRIX, torrent, sources);
        let found = state(&app, &token, "movie", MATRIX).await;
        assert_eq!(found["status"], "downloading", "{torrent}");
        assert_eq!(found["step"], step, "{torrent}");
        assert_eq!(found["progress"]["percent"], 40, "{torrent}");
        assert_eq!(found["progress"]["bytesPerSecond"], Value::Null, "{torrent}");
    }

    // Downloaded: Radarr puts the file in the library, or cannot.
    app.fakes.radarr.set_torrent(MATRIX, "stalledUP", 0);
    app.fakes
        .radarr
        .set_queued_as(MATRIX, "completed", "importPending", "ok");
    assert_eq!(state(&app, &token, "movie", MATRIX).await["step"], "importing");
    app.fakes
        .radarr
        .set_queued_as(MATRIX, "completed", "importPending", "warning");
    assert_eq!(state(&app, &token, "movie", MATRIX).await["step"], "blocked");
}

#[tokio::test]
async fn without_qbittorrent_the_queue_of_the_service_says_enough() {
    let (app, token) = with_matrix_added().await;
    app.state
        .settings
        .save(&QbittorrentSettings {
            url: None,
            username: None,
        })
        .await
        .expect("settings");
    app.fakes.radarr.set_downloading(MATRIX, 40);

    let running = state(&app, &token, "movie", MATRIX).await;
    assert_eq!(running["step"], "downloading");
    assert_eq!(running["progress"]["percent"], 40);
    // The time left is the one Radarr gives; nobody knows the speed or the sources.
    assert_eq!(running["progress"]["secondsLeft"], 1200);
    assert_eq!(running["progress"]["bytesPerSecond"], Value::Null);
    assert_eq!(running["progress"]["sources"], Value::Null);

    app.fakes
        .radarr
        .set_queued_as(MATRIX, "warning", "downloading", "warning");
    assert_eq!(state(&app, &token, "movie", MATRIX).await["step"], "stalled");
}
