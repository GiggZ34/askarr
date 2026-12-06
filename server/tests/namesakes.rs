//! API tests for the films that share their name and their year with another one.
//! Radarr tells a release by its name and its year, and could download the other film:
//! Askarr then chooses the release itself, among those that say which film they are.

mod common;

use askarr::devfakes;
use axum::http::StatusCode;
use common::{Response, TestApp};
use serde_json::{Value, json};

const MATRIX: i32 = 603;

/// A server with a paired phone and every service set to the fakes.
async fn ready() -> (TestApp, String) {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    devfakes::configure(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
    (app, token)
}

async fn sources(app: &TestApp, token: &str) -> Value {
    let found = app
        .get(&format!("/api/v1/titles/movie/{MATRIX}/sources"), token)
        .await;
    assert_eq!(found.status, StatusCode::OK, "{}", found.text);
    found.body
}

async fn add(app: &TestApp, token: &str, force: bool) -> Response {
    app.post(
        "/api/v1/library/additions",
        token,
        json!({ "mediaType": "movie", "tmdbId": MATRIX, "force": force }),
    )
    .await
}

#[tokio::test]
async fn a_film_alone_of_its_name_is_left_to_radarr() {
    let (app, token) = ready().await;

    // Two of its three releases carry its id; nothing is made of it.
    let found = sources(&app, &token).await;
    assert_eq!(found["namesake"], false);
    assert_eq!(found["found"], 3);
    assert_eq!(found["identified"], 2);

    let added = add(&app, &token, false).await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);
    let sent = &app.fakes.radarr.posted()[0];
    assert_eq!(sent["monitored"], true);
    assert_eq!(sent["addOptions"]["searchForMovie"], true);
    assert!(app.fakes.radarr.downloads().is_empty());
}

#[tokio::test]
async fn a_film_with_a_namesake_gets_the_release_askarr_chooses() {
    let (app, token) = ready().await;
    app.fakes.radarr.with_namesake(MATRIX);

    let found = sources(&app, &token).await;
    assert_eq!(found["namesake"], true);
    assert_eq!(found["identified"], 2);

    let added = add(&app, &token, false).await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);

    // Radarr neither searches nor monitors the film: it would take the other one.
    let sent = &app.fakes.radarr.posted()[0];
    assert_eq!(sent["monitored"], false);
    assert_eq!(sent["addOptions"]["searchForMovie"], false);
    // Of what Radarr lists, the first carries no id and the second is refused: the
    // third is taken.
    let downloads = app.fakes.radarr.downloads();
    assert_eq!(downloads.len(), 1, "{downloads:?}");
    assert!(downloads[0].ends_with(":known-1080p"), "{downloads:?}");
    assert!(app.fakes.radarr.holds(MATRIX));

    let journal = app.get("/api/v1/library/additions", &token).await;
    assert_eq!(journal.body["items"][0]["outcome"], "added", "{}", journal.text);
}

#[tokio::test]
async fn without_a_release_that_says_which_film_it_is_the_person_decides() {
    let (app, token) = ready().await;
    app.fakes.radarr.with_namesake(MATRIX);
    app.fakes.radarr.releases_without_ids();
    app.fakes.prowlarr.without_ids();

    let found = sources(&app, &token).await;
    assert_eq!(found["namesake"], true);
    assert_eq!(found["found"], 3);
    assert_eq!(found["identified"], 0);

    // Refused, and the film does not stay in Radarr with nothing to come.
    let refused = add(&app, &token, false).await;
    assert_eq!(
        refused.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        refused.text
    );
    assert_eq!(refused.body["error"]["code"], "no_identified_source");
    assert!(!app.fakes.radarr.holds(MATRIX));
    assert!(app.fakes.radarr.downloads().is_empty());

    // Asked for all the same, the film is added as any other: Radarr chooses.
    let forced = add(&app, &token, true).await;
    assert_eq!(forced.status, StatusCode::CREATED, "{}", forced.text);
    let sent = app.fakes.radarr.posted();
    let last = sent.last().expect("an addition");
    assert_eq!(last["monitored"], true);
    assert_eq!(last["addOptions"]["searchForMovie"], true);
    assert!(app.fakes.radarr.downloads().is_empty());
    assert!(app.fakes.radarr.holds(MATRIX));
}
