//! API tests for the sources of a title: what the indexers have, read through a fake
//! Prowlarr, and the additions refused when they have nothing.

mod common;

use askarr::devfakes;
use axum::http::StatusCode;
use common::{Response, TestApp};
use serde_json::{Value, json};

const MATRIX: i32 = 603;
const BEBOP: i32 = 30_991;
/// Nothing listens there.
const DEAD_ADDRESS: &str = "http://127.0.0.1:9";

/// A server with a paired phone and every service set to the fakes, Prowlarr included.
async fn ready() -> (TestApp, String) {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    devfakes::configure(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
    (app, token)
}

async fn sources(app: &TestApp, token: &str, media_type: &str, tmdb_id: i32) -> Response {
    app.get(&format!("/api/v1/titles/{media_type}/{tmdb_id}/sources"), token)
        .await
}

async fn add(app: &TestApp, token: &str, body: Value) -> Response {
    app.post("/api/v1/library/additions", token, body).await
}

#[tokio::test]
async fn the_sources_of_a_title_are_counted() {
    let (app, token) = ready().await;
    let found = sources(&app, &token, "movie", MATRIX).await;
    assert_eq!(found.status, StatusCode::OK, "{}", found.text);
    assert_eq!(found.body["status"], "checked");
    // Two releases from the indexer that knows ids, one found by words; the stranger
    // that came back with it is left out.
    assert_eq!(found.body["found"], 3, "{}", found.text);
    assert_eq!(found.body["bestSeeders"], 120);
    // No size limit is set: nothing to count against.
    assert_eq!(found.body["underLimit"], Value::Null);
    let releases = found.body["releases"].as_array().expect("releases");
    assert_eq!(releases.len(), 3);
    assert_eq!(releases[0]["seeders"], 120);
    assert_eq!(releases[0]["sizeGb"], 3.5);
    assert!(
        releases
            .iter()
            .all(|release| release["title"] != "Something.Else.Entirely.2001.FRENCH.720p")
    );
    assert!(found.body["checkedAt"].is_string());

    // A series is found the same way.
    let series = sources(&app, &token, "tv", BEBOP).await;
    assert_eq!(series.body["found"], 3, "{}", series.text);

    // Looked at again: the indexers are not asked twice.
    let asked = app.fakes.prowlarr.searches();
    sources(&app, &token, "movie", MATRIX).await;
    assert_eq!(app.fakes.prowlarr.searches(), asked);

    // With a size limit for the films, the releases that fit are counted. A change of
    // the settings makes the next look ask again.
    app.patch("/api/v1/settings/radarr", &token, json!({ "maxMovieSizeGb": 4 }))
        .await;
    let limited = sources(&app, &token, "movie", MATRIX).await;
    assert_eq!(limited.body["underLimit"], 2, "{}", limited.text);
    assert_eq!(limited.body["limitGb"], 4.0);
    assert!(app.fakes.prowlarr.searches() > asked);
}

#[tokio::test]
async fn without_prowlarr_nothing_is_known_and_nothing_is_refused() {
    let (app, token) = ready().await;
    let unset = app
        .patch("/api/v1/settings/prowlarr", &token, json!({ "url": null }))
        .await;
    assert_eq!(unset.status, StatusCode::OK, "{}", unset.text);
    assert_eq!(unset.body["prowlarr"]["apiKey"], json!({ "isSet": false }));

    let found = sources(&app, &token, "movie", MATRIX).await;
    assert_eq!(found.body["status"], "not_configured");
    assert_eq!(found.body["found"], 0);
    assert_eq!(app.fakes.prowlarr.searches(), 0);

    let added = add(&app, &token, json!({ "mediaType": "movie", "tmdbId": MATRIX })).await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);
}

#[tokio::test]
async fn a_title_the_indexers_do_not_have_is_not_added() {
    let (app, token) = ready().await;
    app.fakes.prowlarr.without(MATRIX);

    let found = sources(&app, &token, "movie", MATRIX).await;
    assert_eq!(found.body["status"], "checked");
    assert_eq!(found.body["found"], 0);
    assert_eq!(found.body["bestSeeders"], Value::Null);

    let refused = add(&app, &token, json!({ "mediaType": "movie", "tmdbId": MATRIX })).await;
    assert_eq!(
        refused.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        refused.text
    );
    assert_eq!(refused.body["error"]["code"], "no_source");
    assert_eq!(refused.body["error"]["details"]["found"], 0);
    assert!(!app.fakes.radarr.holds(MATRIX));
    // Nothing was tried: the journal has no entry for it.
    let journal = app.get("/api/v1/library/additions", &token).await;
    assert_eq!(journal.body["items"], json!([]));

    // Forced: Radarr gets the film and will wait for a release.
    let forced = add(
        &app,
        &token,
        json!({ "mediaType": "movie", "tmdbId": MATRIX, "force": true }),
    )
    .await;
    assert_eq!(forced.status, StatusCode::CREATED, "{}", forced.text);
    assert!(app.fakes.radarr.holds(MATRIX));
}

#[tokio::test]
async fn releases_that_are_all_too_large_do_not_count() {
    let (app, token) = ready().await;
    // The smallest release of the fake indexers is 1.2 GB.
    app.patch("/api/v1/settings/radarr", &token, json!({ "maxMovieSizeGb": 1 }))
        .await;
    let found = sources(&app, &token, "movie", MATRIX).await;
    assert_eq!(found.body["found"], 3);
    assert_eq!(found.body["underLimit"], 0);

    let refused = add(&app, &token, json!({ "mediaType": "movie", "tmdbId": MATRIX })).await;
    assert_eq!(
        refused.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        refused.text
    );
    assert_eq!(refused.body["error"]["code"], "no_source");
    assert_eq!(
        refused.body["error"]["details"],
        json!({ "found": 3, "underLimit": 0, "limitGb": 1.0 })
    );
    // The limit is for the films: a series is not held back by it.
    let series = add(&app, &token, json!({ "mediaType": "tv", "tmdbId": BEBOP })).await;
    assert_eq!(series.status, StatusCode::CREATED, "{}", series.text);
}

#[tokio::test]
async fn a_prowlarr_that_does_not_answer_does_not_stand_in_the_way() {
    let (app, token) = ready().await;
    let moved = app
        .patch(
            "/api/v1/settings/prowlarr",
            &token,
            json!({ "url": DEAD_ADDRESS, "apiKey": devfakes::prowlarr::KEY }),
        )
        .await;
    assert_eq!(moved.status, StatusCode::OK, "{}", moved.text);

    let found = sources(&app, &token, "movie", MATRIX).await;
    assert_eq!(found.status, StatusCode::BAD_GATEWAY, "{}", found.text);
    assert_eq!(found.body["error"]["code"], "prowlarr_unreachable");

    let added = add(&app, &token, json!({ "mediaType": "movie", "tmdbId": MATRIX })).await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);
}

#[tokio::test]
async fn prowlarr_is_tested_and_reported_like_the_other_services() {
    let (app, token) = ready().await;
    let tested = app
        .post("/api/v1/connections/prowlarr/test", &token, json!({}))
        .await;
    assert_eq!(tested.status, StatusCode::OK, "{}", tested.text);
    assert_eq!(tested.body["ok"], true);
    assert_eq!(tested.body["version"], devfakes::prowlarr::VERSION);

    let wrong = app
        .post(
            "/api/v1/connections/prowlarr/test",
            &token,
            json!({ "url": app.fakes.prowlarr_url, "apiKey": "not-the-key" }),
        )
        .await;
    assert_eq!(wrong.body["ok"], false);
    assert_eq!(wrong.body["error"], "prowlarr_unauthorized");
    // The address of Radarr: it has nothing where Prowlarr's API is.
    let radarr = app
        .post(
            "/api/v1/connections/prowlarr/test",
            &token,
            json!({ "url": app.fakes.radarr_url, "apiKey": devfakes::RADARR_KEY }),
        )
        .await;
    assert_eq!(radarr.body["error"], "prowlarr_not_found");

    let status = app.get("/api/v1/server/status?refresh=true", &token).await;
    let prowlarr = &status.body["services"]["prowlarr"];
    assert_eq!(prowlarr["configured"], true);
    assert_eq!(prowlarr["reachable"], true);
    assert_eq!(prowlarr["version"], devfakes::prowlarr::VERSION);

    let settings = app.get("/api/v1/settings", &token).await;
    assert_eq!(settings.body["prowlarr"]["url"], app.fakes.prowlarr_url);
    assert_eq!(settings.body["prowlarr"]["apiKey"], json!({ "isSet": true }));
    assert!(!settings.text.contains(devfakes::prowlarr::KEY));
}

fn ids(response: &Response) -> Vec<i64> {
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|title| title["tmdbId"].as_i64())
        .collect()
}

#[tokio::test]
async fn the_lists_leave_out_what_the_indexers_do_not_have() {
    const INCEPTION: i64 = 27_205;
    let (app, token) = ready().await;
    app.fakes.prowlarr.without(MATRIX);
    app.fakes.prowlarr.without(27_205);
    let search = "/api/v1/titles/search?q=matrix";
    let trending = "/api/v1/titles/shelves/trending";

    // Not checked yet: the titles are still listed, and their check is asked for.
    assert_eq!(ids(&app.get(search, &token).await), [i64::from(MATRIX)]);
    assert!(ids(&app.get(trending, &token).await).contains(&INCEPTION));
    app.state.sources.check_waiting().await;

    // Checked: what cannot be downloaded is gone, the rest stays.
    assert_eq!(ids(&app.get(search, &token).await), Vec::<i64>::new());
    let listed = ids(&app.get(trending, &token).await);
    assert!(
        !listed.contains(&INCEPTION) && !listed.contains(&i64::from(MATRIX)),
        "{listed:?}"
    );
    assert_eq!(listed.len(), 9);
    assert!(!ids(&app.get("/api/v1/titles/shelves/popular?type=movie", &token).await).contains(&INCEPTION));
    // Films still to come have no release by nature: that shelf is shown whole.
    assert!(ids(&app.get("/api/v1/titles/shelves/upcoming", &token).await).contains(&INCEPTION));
    // The page of a title left out still opens, and says why.
    let detail = app.get("/api/v1/titles/movie/603", &token).await;
    assert_eq!(detail.status, StatusCode::OK);
    assert_eq!(sources(&app, &token, "movie", MATRIX).await.body["found"], 0);

    // Without Prowlarr, nothing is left out.
    app.patch("/api/v1/settings/prowlarr", &token, json!({ "url": null }))
        .await;
    assert_eq!(ids(&app.get(search, &token).await), [i64::from(MATRIX)]);
}
