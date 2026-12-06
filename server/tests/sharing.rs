//! API tests for what the server shares, read in qBittorrent.

mod common;

use askarr::devfakes::{self, qbittorrent};
use axum::http::StatusCode;
use common::TestApp;
use serde_json::{Value, json};

/// Nothing listens there.
const DEAD_ADDRESS: &str = "http://127.0.0.1:9";

/// A server with a paired phone and every service set to the fakes.
async fn ready() -> (TestApp, String) {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    devfakes::configure(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
    (app, token)
}

#[tokio::test]
async fn the_files_where_sharing_counts_most_come_first() {
    let (app, token) = ready().await;
    let shared = app.get("/api/v1/sharing", &token).await;
    assert_eq!(shared.status, StatusCode::OK, "{}", shared.text);
    assert_eq!(shared.body["status"], "read");
    // The totals are those of the files listed.
    assert_eq!(shared.body["uploadedGb"], 49.473);
    assert_eq!(shared.body["ratio"], 1.34);
    // Since qBittorrent was installed, torrents since removed included.
    assert_eq!(shared.body["allTimeUploadedGb"], 62.0);
    assert_eq!(shared.body["allTimeRatio"], 0.65);
    assert_eq!(shared.body["uploadSpeed"], 184_320.0);

    let files = shared.body["files"].as_array().expect("files");
    let names: Vec<&str> = files.iter().filter_map(|file| file["name"].as_str()).collect();
    // The film still downloading is not there; the one whose tracker said nothing is last.
    assert_eq!(
        names,
        [
            "Game of Thrones",
            "Spirited Away (2001)",
            "Stranger Things",
            "Parasite (2019)",
            "Inception (2010)",
            "Some Old Film (1962)",
        ]
    );
    assert_eq!(
        files[0],
        json!({
            "name": "Game of Thrones",
            "mediaType": "tv",
            "sizeGb": 14.2,
            "seeders": 4,
            "leechers": 9,
            "fewSources": true,
            "ratio": 2.6,
            "uploadedGb": 36.92,
            // Held from before Sonarr remembers: no indexer to name.
            "indexer": null,
        })
    );
    assert_eq!(files[1]["mediaType"], "movie");
    assert_eq!(files[4]["fewSources"], false);
    assert_eq!(files[5]["seeders"], Value::Null);
    assert_eq!(files[5]["mediaType"], Value::Null);

    // Paired phones only.
    let stranger = app.get("/api/v1/sharing", "not-a-token").await;
    assert_eq!(stranger.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn without_qbittorrent_nothing_is_known() {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    let shared = app.get("/api/v1/sharing", &token).await;
    assert_eq!(shared.status, StatusCode::OK, "{}", shared.text);
    assert_eq!(shared.body["status"], "not_configured");
    assert_eq!(shared.body["files"], json!([]));

    let status = app.get("/api/v1/server/status?refresh=true", &token).await;
    assert_eq!(status.body["services"]["qbittorrent"]["configured"], false);
}

#[tokio::test]
async fn qbittorrent_is_set_tested_and_reported_like_the_other_services() {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;

    // Tested with the values typed, before anything is saved.
    let typed = json!({ "url": app.fakes.qbittorrent_url, "username": qbittorrent::USER, "apiKey": qbittorrent::PASSWORD });
    let tested = app
        .post("/api/v1/connections/qbittorrent/test", &token, typed.clone())
        .await;
    assert_eq!(tested.status, StatusCode::OK, "{}", tested.text);
    assert_eq!(tested.body["ok"], true, "{}", tested.text);
    assert_eq!(tested.body["version"], qbittorrent::VERSION);

    let wrong = app
        .post(
            "/api/v1/connections/qbittorrent/test",
            &token,
            json!({ "url": app.fakes.qbittorrent_url, "username": qbittorrent::USER, "apiKey": "not-the-password" }),
        )
        .await;
    assert_eq!(wrong.body["ok"], false);
    assert_eq!(wrong.body["error"], "qbittorrent_unauthorized");

    // Something else answers at Radarr's address.
    let radarr = app
        .post(
            "/api/v1/connections/qbittorrent/test",
            &token,
            json!({ "url": app.fakes.radarr_url, "username": qbittorrent::USER, "apiKey": qbittorrent::PASSWORD }),
        )
        .await;
    assert_eq!(radarr.body["ok"], false, "{}", radarr.text);

    let saved = app.patch("/api/v1/settings/qbittorrent", &token, typed).await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
    assert_eq!(saved.body["qbittorrent"]["url"], app.fakes.qbittorrent_url);
    assert_eq!(saved.body["qbittorrent"]["username"], qbittorrent::USER);
    assert_eq!(saved.body["qbittorrent"]["apiKey"], json!({ "isSet": true }));

    // Tested again with what is stored.
    let stored = app
        .post("/api/v1/connections/qbittorrent/test", &token, json!({}))
        .await;
    assert_eq!(stored.body["ok"], true, "{}", stored.text);

    let status = app.get("/api/v1/server/status?refresh=true", &token).await;
    let service = &status.body["services"]["qbittorrent"];
    assert_eq!(service["configured"], true);
    assert_eq!(service["reachable"], true);
    assert_eq!(service["version"], qbittorrent::VERSION);

    let shared = app.get("/api/v1/sharing", &token).await;
    assert_eq!(shared.body["status"], "read");

    // Removing the address forgets the password with it.
    let unset = app
        .patch("/api/v1/settings/qbittorrent", &token, json!({ "url": null }))
        .await;
    assert_eq!(unset.body["qbittorrent"]["apiKey"], json!({ "isSet": false }));
    let shared = app.get("/api/v1/sharing", &token).await;
    assert_eq!(shared.body["status"], "not_configured");
}

#[tokio::test]
async fn a_qbittorrent_that_fails_says_so() {
    let (app, token) = ready().await;
    app.patch(
        "/api/v1/settings/qbittorrent",
        &token,
        json!({ "apiKey": "not-the-password" }),
    )
    .await;
    let refused = app.get("/api/v1/sharing", &token).await;
    assert_eq!(refused.status, StatusCode::BAD_GATEWAY, "{}", refused.text);
    assert_eq!(refused.body["error"]["code"], "qbittorrent_unauthorized");

    app.patch(
        "/api/v1/settings/qbittorrent",
        &token,
        json!({ "url": DEAD_ADDRESS, "apiKey": qbittorrent::PASSWORD }),
    )
    .await;
    let dead = app.get("/api/v1/sharing", &token).await;
    assert_eq!(dead.status, StatusCode::BAD_GATEWAY, "{}", dead.text);
    assert_eq!(dead.body["error"]["code"], "qbittorrent_unreachable");
}
