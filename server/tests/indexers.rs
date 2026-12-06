//! API tests for the indexer a download came from, as Radarr and Sonarr keep it in
//! their history: on the page of a title, and on each file the server shares.

mod common;

use askarr::devfakes;
use axum::http::StatusCode;
use common::TestApp;
use serde_json::{Value, json};

const MATRIX: i32 = 603;
const BEBOP: i32 = 30_991;

/// A server with a paired phone and every service set to the fakes.
async fn ready() -> (TestApp, String) {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    devfakes::configure(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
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

/// The indexers the page of a title names, the services read again.
async fn indexers(app: &TestApp, token: &str, media_type: &str, tmdb_id: i32) -> Value {
    app.state.library.forget().await;
    let title = app
        .get(&format!("/api/v1/titles/{media_type}/{tmdb_id}"), token)
        .await;
    assert_eq!(title.status, StatusCode::OK, "{}", title.text);
    title.body["indexers"].clone()
}

#[tokio::test]
async fn a_film_names_the_indexer_of_its_latest_download() {
    let (app, token) = ready().await;
    // Not in the library, then only wanted: nothing was downloaded.
    assert_eq!(indexers(&app, &token, "movie", MATRIX).await, json!([]));
    add(&app, &token, "movie", MATRIX).await;
    assert_eq!(indexers(&app, &token, "movie", MATRIX).await, json!([]));

    // Taken twice: the first download was the wrong film, the second is the one coming.
    app.fakes
        .radarr
        .set_indexers(MATRIX, &["C411 (Prowlarr)", "YggReborn (API) (Prowlarr)"]);
    app.fakes.radarr.set_downloading(MATRIX, 40);
    assert_eq!(indexers(&app, &token, "movie", MATRIX).await, json!(["C411"]));

    app.fakes.radarr.set_available(MATRIX);
    assert_eq!(indexers(&app, &token, "movie", MATRIX).await, json!(["C411"]));
}

#[tokio::test]
async fn a_series_names_each_indexer_once_the_latest_first() {
    let (app, token) = ready().await;
    add(&app, &token, "tv", BEBOP).await;
    app.fakes.sonarr.set_indexers(
        BEBOP,
        &[
            "YggReborn (API) (Prowlarr)",
            "C411 (Prowlarr)",
            "YggReborn (API) (Prowlarr)",
        ],
    );
    app.fakes.sonarr.set_downloading(BEBOP, 10);
    assert_eq!(
        indexers(&app, &token, "tv", BEBOP).await,
        json!(["YggReborn (API)", "C411"])
    );
}

#[tokio::test]
async fn a_shared_file_names_the_indexer_it_was_taken_from() {
    let (app, token) = ready().await;
    add(&app, &token, "movie", MATRIX).await;
    app.fakes.radarr.set_indexers(MATRIX, &["C411 (Prowlarr)"]);
    app.fakes.radarr.set_available(MATRIX);

    let shared = app.get("/api/v1/sharing", &token).await;
    assert_eq!(shared.status, StatusCode::OK, "{}", shared.text);
    let files = shared.body["files"].as_array().expect("files");
    let matrix = files
        .iter()
        .find(|file| file["name"] == "The Matrix (1999)")
        .expect("the film just downloaded");
    assert_eq!(matrix["indexer"], "C411");
    // What qBittorrent holds from before, that Radarr never took: no indexer to name.
    let older = files
        .iter()
        .find(|file| file["name"] == "Inception (2010)")
        .expect("an older file");
    assert_eq!(older["indexer"], Value::Null);
}
