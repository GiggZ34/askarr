//! API tests for the titles a person keeps to watch: the list belongs to the profile, and
//! each item names the subscriptions that include it. Run on SQLite by default, and on
//! PostgreSQL or MySQL with ASKARR_TEST_DATABASE_URL.

mod common;

use std::sync::Arc;

use askarr::{
    agent::fake::{FakeBackend, Scenario, Step},
    devfakes,
};
use axum::http::{Method, StatusCode};
use common::{Response, TestApp};
use serde_json::{Value, json};

const LIST: &str = "/api/v1/me/watchlist";

async fn ready() -> (TestApp, String) {
    let app = TestApp::new().await;
    let owner = app.pair("Pixel").await;
    devfakes::configure(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
    (app, owner)
}

async fn keep(app: &TestApp, token: &str, title: &str) -> StatusCode {
    app.call(Method::PUT, &format!("{LIST}/{title}"), Some(token), None)
        .await
        .status
}

fn titles(list: &Value) -> Vec<&str> {
    list["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|item| item["title"].as_str())
        .collect()
}

#[tokio::test]
async fn a_profile_keeps_titles_to_watch() {
    let (app, owner) = ready().await;
    let empty = app.get(LIST, &owner).await;
    assert_eq!(empty.status, StatusCode::OK, "{}", empty.text);
    assert_eq!(empty.body, json!({ "items": [] }));

    assert_eq!(keep(&app, &owner, "movie/603").await, StatusCode::NO_CONTENT);
    assert_eq!(keep(&app, &owner, "tv/1396").await, StatusCode::NO_CONTENT);
    // Kept again: nothing changes.
    assert_eq!(keep(&app, &owner, "movie/603").await, StatusCode::NO_CONTENT);

    let list = app.get(LIST, &owner).await;
    assert_eq!(
        titles(&list.body),
        vec!["Breaking Bad", "Matrix"],
        "{}",
        list.text
    );
    assert_eq!(list.body["items"][1]["mediaType"], "movie");
    assert_eq!(list.body["items"][1]["tmdbId"], 603);
    assert_eq!(list.body["items"][1]["onSubscriptions"], json!([]));

    // Each item names the subscriptions that include it, those abroad included.
    app.call(
        Method::PUT,
        "/api/v1/me/streaming",
        Some(&owner),
        Some(json!({ "subscriptions": [{ "providerId": 8, "country": "US" }] })),
    )
    .await;
    let list = app.get(LIST, &owner).await;
    assert_eq!(
        list.body["items"][1]["onSubscriptions"],
        json!([{ "providerId": 8, "country": "US", "name": "Netflix" }])
    );

    // Another phone of the same profile sees the same list.
    let other = app.pair("iPad").await;
    assert_eq!(
        app.get(LIST, &other).await.body["items"].as_array().map(Vec::len),
        Some(2)
    );

    let dropped = app
        .call(Method::DELETE, &format!("{LIST}/movie/603"), Some(&owner), None)
        .await;
    assert_eq!(dropped.status, StatusCode::NO_CONTENT, "{}", dropped.text);
    let again = app
        .call(Method::DELETE, &format!("{LIST}/movie/603"), Some(&owner), None)
        .await;
    assert_eq!(again.status, StatusCode::NO_CONTENT);
    assert_eq!(titles(&app.get(LIST, &owner).await.body), vec!["Breaking Bad"]);

    assert_eq!(keep(&app, &owner, "movie/1").await, StatusCode::NOT_FOUND);
    assert_eq!(keep(&app, &owner, "book/603").await, StatusCode::NOT_FOUND);
    assert_eq!(
        app.call(Method::GET, LIST, None, None).await.status,
        StatusCode::UNAUTHORIZED
    );
}

/// The text of the answer a turn streamed.
fn answer(turn: &Response) -> String {
    assert_eq!(turn.status, StatusCode::OK, "{}", turn.text);
    turn.text
        .split("\n\n")
        .filter(|block| block.contains("event: text.delta"))
        .filter_map(|block| block.lines().find_map(|line| line.strip_prefix("data: ")))
        .map(|data| {
            serde_json::from_str::<Value>(data).expect("event data")["text"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        })
        .collect()
}

#[tokio::test]
async fn the_agent_knows_what_the_server_cannot_add() {
    let (app, owner) = ready().await;
    app.state.agent.register(Arc::new(FakeBackend::playing(
        app.state.tools.clone(),
        Scenario {
            steps: vec![Step::EchoMessage],
        },
    )));
    let created = app.post("/api/v1/conversations", &owner, json!({})).await;
    let talk = created.body["id"].as_str().expect("id").to_owned();
    let path = format!("/api/v1/conversations/{talk}/messages");

    // Radarr and Sonarr set: nothing is said.
    let both = app.post(&path, &owner, json!({ "text": "Un film" })).await;
    assert!(!answer(&both).contains("This server has no"), "{}", both.text);

    let cleared = app
        .patch("/api/v1/settings/radarr", &owner, json!({ "url": "" }))
        .await;
    assert_eq!(cleared.status, StatusCode::OK, "{}", cleared.text);
    let told = answer(&app.post(&path, &owner, json!({ "text": "Un film" })).await);
    assert!(
        told.contains("[This server has no Radarr: films cannot be added to it."),
        "{told}"
    );
}
