//! API tests for the library of step 4: what Radarr and Sonarr hold, and what was
//! watched elsewhere.
//! Run on SQLite by default, and on PostgreSQL or MySQL with ASKARR_TEST_DATABASE_URL.

mod common;

use askarr::{devfakes, settings::secret_names};
use axum::http::{Method, StatusCode};
use common::{Response, TestApp};
use serde_json::{Value, json};

const MATRIX: i32 = 603;
const ARRIVAL: i32 = devfakes::SEEDED_MOVIE;

async fn ready() -> (TestApp, String) {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    devfakes::configure(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
    (app, token)
}

async fn library(app: &TestApp, token: &str, query: &str) -> Response {
    let list = app.get(&format!("/api/v1/library{query}"), token).await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    list
}

/// The titles of a list, in order. The records name theirs under `title`.
fn titles(list: &Response) -> Vec<String> {
    list.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|item| {
            let title = if item["title"].is_object() {
                &item["title"]["title"]
            } else {
                &item["title"]
            };
            title.as_str().unwrap_or_default().to_owned()
        })
        .collect()
}

async fn rate(app: &TestApp, token: &str, tmdb_id: i32, rating: i32) {
    let written = app
        .call(
            Method::PUT,
            &format!("/api/v1/titles/movie/{tmdb_id}/fiche"),
            Some(token),
            Some(json!({ "rating": rating })),
        )
        .await;
    assert_eq!(written.status, StatusCode::OK, "{}", written.text);
}

#[tokio::test]
async fn the_library_lists_what_radarr_and_sonarr_hold() {
    let (app, token) = ready().await;

    let all = library(&app, &token, "").await;
    assert_eq!(all.body["total"], 2);
    assert_eq!(all.body["page"], 1);
    assert_eq!(all.body["totalPages"], 1);
    assert_eq!(all.body["unread"], json!([]));
    let mut names = titles(&all);
    names.sort();
    assert_eq!(names, ["Breaking Bad", "Premier Contact"]);

    // A film is described by TMDB, in the language of the settings.
    let films = library(&app, &token, "?type=movie").await;
    assert_eq!(titles(&films), ["Premier Contact"]);
    let arrival = &films.body["items"][0];
    assert_eq!(arrival["tmdbId"], ARRIVAL);
    assert_eq!(arrival["library"]["status"], "available");
    assert_eq!(arrival["fiche"], Value::Null);
    assert!(arrival["posterUrl"].is_string());
    assert!(arrival["addedAt"].is_string());

    let series = library(&app, &token, "?type=tv").await;
    assert_eq!(titles(&series), ["Breaking Bad"]);
    assert_eq!(series.body["total"], 1);
}

#[tokio::test]
async fn the_last_added_comes_first() {
    let (app, token) = ready().await;
    let added = app
        .post(
            "/api/v1/library/additions",
            &token,
            json!({ "mediaType": "movie", "tmdbId": MATRIX }),
        )
        .await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);

    let films = library(&app, &token, "?type=movie").await;
    assert_eq!(titles(&films), ["Matrix", "Premier Contact"]);
    assert_eq!(films.body["items"][0]["library"]["status"], "wanted");

    // By name, as Radarr writes it: "Arrival" before "The Matrix".
    let by_name = library(&app, &token, "?type=movie&sort=title").await;
    assert_eq!(titles(&by_name), ["Premier Contact", "Matrix"]);
}

#[tokio::test]
async fn the_library_is_filtered_by_what_was_watched_and_rated() {
    let (app, token) = ready().await;
    rate(&app, &token, ARRIVAL, 8).await;

    let watched = library(&app, &token, "?watch=watched").await;
    assert_eq!(titles(&watched), ["Premier Contact"]);
    assert_eq!(watched.body["items"][0]["fiche"]["rating"], 8);
    assert_eq!(
        titles(&library(&app, &token, "?watch=unwatched").await),
        ["Breaking Bad"]
    );
    assert_eq!(
        titles(&library(&app, &token, "?rated=true").await),
        ["Premier Contact"]
    );
    assert_eq!(
        titles(&library(&app, &token, "?rated=false").await),
        ["Breaking Bad"]
    );
    assert_eq!(library(&app, &token, "?watch=in_progress").await.body["total"], 0);
}

#[tokio::test]
async fn a_service_that_gives_nothing_is_named() {
    // Paired, but neither Radarr nor Sonarr is set up.
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;

    let all = library(&app, &token, "").await;
    assert_eq!(all.body["items"], json!([]));
    assert_eq!(all.body["total"], 0);
    assert_eq!(all.body["unread"], json!(["radarr", "sonarr"]));
    assert_eq!(
        library(&app, &token, "?type=tv").await.body["unread"],
        json!(["sonarr"])
    );
}

#[tokio::test]
async fn without_tmdb_a_title_keeps_the_name_of_its_service() {
    let (app, token) = ready().await;
    app.state
        .settings
        .delete_secret(secret_names::TMDB_API_KEY)
        .await
        .expect("secret");

    let films = library(&app, &token, "?type=movie").await;
    assert_eq!(titles(&films), ["Arrival"]);
    assert_eq!(films.body["items"][0]["year"], 2016);
    assert_eq!(films.body["items"][0]["posterUrl"], Value::Null);
    assert_eq!(films.body["items"][0]["library"]["status"], "available");
}

#[tokio::test]
async fn what_is_asked_is_checked() {
    let (app, token) = ready().await;
    for query in [
        "?type=book",
        "?watch=later",
        "?sort=rating",
        "?page=0",
        "?rated=maybe",
    ] {
        let refused = app.get(&format!("/api/v1/library{query}"), &token).await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{query}");
        assert_eq!(refused.body["error"]["code"], "validation_failed", "{query}");
    }
    // A page beyond the last one is empty, not an error.
    let beyond = library(&app, &token, "?page=9").await;
    assert_eq!(beyond.body["items"], json!([]));
    assert_eq!(beyond.body["total"], 2);
}

#[tokio::test]
async fn the_records_are_split_between_the_library_and_elsewhere() {
    let (app, token) = ready().await;
    // One film Radarr holds, one it does not.
    rate(&app, &token, ARRIVAL, 8).await;
    rate(&app, &token, MATRIX, 9).await;

    let fiches = |query: &'static str| {
        let (app, token) = (&app, &token);
        async move {
            let list = app.get(&format!("/api/v1/fiches{query}"), token).await;
            assert_eq!(list.status, StatusCode::OK, "{}", list.text);
            list
        }
    };
    let elsewhere = fiches("?owned=false").await;
    assert_eq!(titles(&elsewhere), ["Matrix"]);
    assert_eq!(elsewhere.body["totalPages"], 1);
    assert_eq!(titles(&fiches("?owned=true").await), ["Premier Contact"]);
    assert_eq!(titles(&fiches("").await), ["Matrix", "Premier Contact"]);
    assert_eq!(fiches("?owned=false&page=2").await.body["items"], json!([]));
}

#[tokio::test]
async fn a_series_sonarr_knows_by_tvdb_only_is_found_on_tmdb() {
    let (app, token) = ready().await;
    app.fakes.sonarr.hide_tmdb_ids();

    let series = library(&app, &token, "?type=tv").await;
    assert_eq!(titles(&series), ["Breaking Bad"]);
    assert_eq!(series.body["items"][0]["tmdbId"], devfakes::SEEDED_SERIES);

    // A search does not know the TVDB id of its results: the series is still seen as held.
    let found = app.get("/api/v1/titles/search?q=breaking&type=tv", &token).await;
    assert_eq!(found.status, StatusCode::OK, "{}", found.text);
    assert_eq!(found.body["items"][0]["library"]["status"], "available");
}

#[tokio::test]
async fn without_tmdb_such_a_series_is_left_out() {
    let (app, token) = ready().await;
    app.fakes.sonarr.hide_tmdb_ids();
    app.state
        .settings
        .delete_secret(secret_names::TMDB_API_KEY)
        .await
        .expect("secret");

    let series = library(&app, &token, "?type=tv").await;
    assert_eq!(series.body["items"], json!([]));
    // Sonarr answered: it is not named as unread.
    assert_eq!(series.body["unread"], json!([]));
}
