//! API tests for the size limits: the largest file of a film and the largest size of an
//! hour of episode, set in Askarr and written into Radarr and Sonarr.

mod common;

use askarr::devfakes;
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

async fn stored(app: &TestApp, token: &str, section: &str, field: &str) -> Value {
    app.get("/api/v1/settings", token).await.body[section][field].clone()
}

#[tokio::test]
async fn a_film_limit_is_written_into_radarr() {
    let (app, token) = ready().await;
    assert_eq!(app.fakes.radarr.movie_size_limit_gb(), None);

    let set = app
        .patch("/api/v1/settings/radarr", &token, json!({ "maxMovieSizeGb": 4 }))
        .await;
    assert_eq!(set.status, StatusCode::OK, "{}", set.text);
    assert_eq!(set.body["radarr"]["maxMovieSizeGb"], 4.0);
    // Every quality profile refuses what is above 4 GB.
    assert_eq!(app.fakes.radarr.movie_size_limit_gb(), Some(4.0));

    // A new value changes the same rule instead of adding one.
    let changed = app
        .patch(
            "/api/v1/settings/radarr",
            &token,
            json!({ "maxMovieSizeGb": 2.5 }),
        )
        .await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.text);
    assert_eq!(app.fakes.radarr.movie_size_limit_gb(), Some(2.5));
    assert_eq!(app.fakes.radarr.custom_format_count(), 1);

    // Saving another field leaves the limit alone.
    let other = app
        .patch("/api/v1/settings/radarr", &token, json!({ "minFreeSpaceGb": 40 }))
        .await;
    assert_eq!(other.body["radarr"]["maxMovieSizeGb"], 2.5);
    assert_eq!(app.fakes.radarr.movie_size_limit_gb(), Some(2.5));

    let removed = app
        .patch(
            "/api/v1/settings/radarr",
            &token,
            json!({ "maxMovieSizeGb": null }),
        )
        .await;
    assert_eq!(removed.status, StatusCode::OK, "{}", removed.text);
    assert_eq!(removed.body["radarr"]["maxMovieSizeGb"], Value::Null);
    assert_eq!(app.fakes.radarr.custom_format_count(), 0);
    assert_eq!(app.fakes.radarr.movie_size_limit_gb(), None);
}

#[tokio::test]
async fn an_hour_limit_is_written_into_sonarr() {
    let (app, token) = ready().await;
    // SDTV, WEBDL-1080p, and a remux whose smallest size is 35 MB a minute.
    assert_eq!(app.fakes.sonarr.max_sizes(), [Some(100.0), Some(130.0), None]);

    let set = app
        .patch(
            "/api/v1/settings/sonarr",
            &token,
            json!({ "maxSizePerHourGb": 1.5 }),
        )
        .await;
    assert_eq!(set.status, StatusCode::OK, "{}", set.text);
    assert_eq!(set.body["sonarr"]["maxSizePerHourGb"], 1.5);
    // 1.5 GB an hour is 25.6 MB a minute; the remux cannot fit and is left alone.
    assert_eq!(app.fakes.sonarr.max_sizes(), [Some(25.6), Some(25.6), None]);

    // 3 GB an hour is 51.2 MB a minute: the remux fits now.
    app.patch(
        "/api/v1/settings/sonarr",
        &token,
        json!({ "maxSizePerHourGb": 3 }),
    )
    .await;
    assert_eq!(app.fakes.sonarr.max_sizes(), [Some(51.2), Some(51.2), Some(51.2)]);

    // Back to a lower limit: the remux loses the maximum it had been given.
    app.patch(
        "/api/v1/settings/sonarr",
        &token,
        json!({ "maxSizePerHourGb": 1.5 }),
    )
    .await;
    assert_eq!(app.fakes.sonarr.max_sizes(), [Some(25.6), Some(25.6), None]);

    let removed = app
        .patch(
            "/api/v1/settings/sonarr",
            &token,
            json!({ "maxSizePerHourGb": null }),
        )
        .await;
    assert_eq!(removed.body["sonarr"]["maxSizePerHourGb"], Value::Null);
    assert_eq!(app.fakes.sonarr.max_sizes(), [None, None, None]);
}

#[tokio::test]
async fn a_limit_the_service_did_not_take_is_not_kept() {
    let (app, token) = ready().await;
    app.patch("/api/v1/settings/radarr", &token, json!({ "maxMovieSizeGb": 4 }))
        .await;

    // Radarr moves to an address where nothing answers: the address is saved, the limit
    // is not, since that Radarr does not hold it.
    let moved = app
        .patch(
            "/api/v1/settings/radarr",
            &token,
            json!({ "url": DEAD_ADDRESS, "apiKey": devfakes::RADARR_KEY }),
        )
        .await;
    assert_eq!(moved.status, StatusCode::BAD_GATEWAY, "{}", moved.text);
    assert_eq!(moved.body["error"]["code"], "radarr_unreachable");
    assert_eq!(stored(&app, &token, "radarr", "url").await, DEAD_ADDRESS);
    assert_eq!(
        stored(&app, &token, "radarr", "maxMovieSizeGb").await,
        Value::Null
    );

    // Asking for a limit there fails the same way and keeps none.
    let asked = app
        .patch("/api/v1/settings/radarr", &token, json!({ "maxMovieSizeGb": 3 }))
        .await;
    assert_eq!(asked.status, StatusCode::BAD_GATEWAY, "{}", asked.text);
    assert_eq!(
        stored(&app, &token, "radarr", "maxMovieSizeGb").await,
        Value::Null
    );

    // Sonarr refuses the change of its limit: the old one stays, there and here.
    app.patch(
        "/api/v1/settings/sonarr",
        &token,
        json!({ "maxSizePerHourGb": 1.5 }),
    )
    .await;
    app.fakes.sonarr.refuse_changes();
    let refused = app
        .patch(
            "/api/v1/settings/sonarr",
            &token,
            json!({ "maxSizePerHourGb": 2 }),
        )
        .await;
    assert_eq!(refused.status, StatusCode::BAD_GATEWAY, "{}", refused.text);
    assert_eq!(stored(&app, &token, "sonarr", "maxSizePerHourGb").await, 1.5);
    assert_eq!(app.fakes.sonarr.max_sizes(), [Some(25.6), Some(25.6), None]);
}

#[tokio::test]
async fn a_limit_needs_a_sensible_size_and_a_service() {
    let (app, token) = ready().await;
    for (section, patch) in [
        ("radarr", json!({ "maxMovieSizeGb": 0 })),
        ("radarr", json!({ "maxMovieSizeGb": 5000 })),
        ("radarr", json!({ "maxMovieSizeGb": "4" })),
        // Under Sonarr's own smallest sizes, nothing could be downloaded.
        ("sonarr", json!({ "maxSizePerHourGb": 0.2 })),
    ] {
        let refused = app
            .patch(&format!("/api/v1/settings/{section}"), &token, patch.clone())
            .await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{patch}");
        assert_eq!(refused.body["error"]["code"], "validation_failed", "{patch}");
    }
    assert_eq!(app.fakes.radarr.custom_format_count(), 0);

    // Without an address there is no Radarr to hold a limit: none is kept.
    let unset = app
        .patch(
            "/api/v1/settings/radarr",
            &token,
            json!({ "url": null, "maxMovieSizeGb": 4 }),
        )
        .await;
    assert_eq!(unset.status, StatusCode::OK, "{}", unset.text);
    assert_eq!(unset.body["radarr"]["maxMovieSizeGb"], Value::Null);
}
