//! API tests for video on demand: Dispatcharr is connected like the other services, its
//! films and series are known by their TMDB id, a title says when it is on demand and
//! where to watch it, and the tools tell the agent.
//! Run on SQLite by default, and on PostgreSQL or MySQL with ASKARR_TEST_DATABASE_URL.

mod common;

use std::sync::Arc;

use askarr::{
    agent::fake::{FakeBackend, Scenario, Step},
    devfakes::{self, Ids, dispatcharr},
    profiles::OWNER_PROFILE_ID,
    settings::Language,
    tools::{GET_TITLE, Turn},
};
use axum::http::StatusCode;
use common::TestApp;
use serde_json::{Value, json};

const INCEPTION: &str = "/api/v1/titles/movie/27205/watch";
const TEST: &str = "/api/v1/connections/dispatcharr/test";

async fn ready(app: &TestApp) -> String {
    let owner = app.pair("Pixel").await;
    devfakes::configure(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
    owner
}

async fn connected(app: &TestApp) {
    devfakes::connect_dispatcharr(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
    app.state.vod.refresh().await.expect("lists");
}

#[tokio::test]
async fn dispatcharr_is_connected_with_an_address_and_a_key() {
    let app = TestApp::new().await;
    let owner = ready(&app).await;

    let missing = app.post(TEST, &owner, json!({})).await;
    assert_eq!(missing.body["error"], "setting_missing", "{}", missing.text);
    let status = app.get("/api/v1/server/status", &owner).await;
    assert_eq!(
        status.body["services"]["dispatcharr"]["configured"], false,
        "{}",
        status.text
    );

    // The version answers without a key: a wrong key is still refused.
    let url = app.fakes.dispatcharr_url.clone();
    let wrong = app
        .post(TEST, &owner, json!({ "url": url, "apiKey": "wrong" }))
        .await;
    assert_eq!(wrong.body["ok"], false, "{}", wrong.text);
    assert_eq!(wrong.body["error"], "dispatcharr_unauthorized");
    let tried = app
        .post(TEST, &owner, json!({ "url": url, "apiKey": dispatcharr::KEY }))
        .await;
    assert_eq!(tried.body["ok"], true, "{}", tried.text);
    assert_eq!(tried.body["version"], dispatcharr::VERSION);

    let saved = app
        .patch(
            "/api/v1/settings/dispatcharr",
            &owner,
            json!({ "url": url, "apiKey": dispatcharr::KEY }),
        )
        .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
    assert_eq!(saved.body["dispatcharr"]["url"], url);
    assert_eq!(saved.body["dispatcharr"]["apiKey"], json!({ "isSet": true }));
    assert!(!saved.text.contains(dispatcharr::KEY));

    // The status counts what the lists hold, with or without a TMDB id.
    let status = app.get("/api/v1/server/status", &owner).await;
    let service = &status.body["services"]["dispatcharr"];
    assert_eq!(service["reachable"], true, "{}", status.text);
    assert_eq!(service["version"], dispatcharr::VERSION);
    assert_eq!(service["vodMovies"], 2);
    assert_eq!(service["vodSeries"], 2);
}

#[tokio::test]
async fn a_title_says_when_it_is_on_demand() {
    let app = TestApp::new().await;
    let owner = ready(&app).await;

    let before = app.get(INCEPTION, &owner).await;
    assert_eq!(before.status, StatusCode::OK, "{}", before.text);
    assert!(before.body["vod"].is_null(), "{}", before.text);

    connected(&app).await;
    assert!(
        app.state
            .vod
            .has(askarr::connectors::tmdb::MediaType::Movie, dispatcharr::VOD_MOVIE)
    );
    assert!(
        app.state
            .vod
            .has(askarr::connectors::tmdb::MediaType::Tv, dispatcharr::VOD_SERIES)
    );
    // A film is not a series of the same id.
    assert!(
        !app.state
            .vod
            .has(askarr::connectors::tmdb::MediaType::Tv, dispatcharr::VOD_MOVIE)
    );

    // On demand, but not in Jellyfin: nothing to open.
    let on_demand = app.get(INCEPTION, &owner).await;
    assert_eq!(
        on_demand.body["vod"],
        json!({ "watchUrl": null }),
        "{}",
        on_demand.text
    );
    let series = app.get("/api/v1/titles/tv/1396/watch", &owner).await;
    assert_eq!(series.body["vod"], json!({ "watchUrl": null }), "{}", series.text);
    let other = app.get("/api/v1/titles/movie/603/watch", &owner).await;
    assert!(other.body["vod"].is_null(), "{}", other.text);

    // Dispatcharr taken away: nothing is on demand any more.
    let unset = app
        .patch("/api/v1/settings/dispatcharr", &owner, json!({ "url": null }))
        .await;
    assert_eq!(unset.status, StatusCode::OK, "{}", unset.text);
    app.state.vod.refresh().await.expect("lists");
    assert!(app.get(INCEPTION, &owner).await.body["vod"].is_null());
}

#[tokio::test]
async fn a_title_on_demand_opens_in_jellyfin() {
    // The fake Jellyfin is on this machine: phones reach it at the host of the server.
    let app = TestApp::with(&[("ASKARR_PUBLIC_URL", "http://192.168.1.20:5056")]).await;
    let owner = ready(&app).await;
    app.fakes
        .jellyfin
        .movie(dispatcharr::VOD_MOVIE, false, "2026-12-01T00:00:00Z", Ids::All);
    let signed_in = app
        .post(
            "/api/v1/connections/jellyfin/connect",
            &owner,
            json!({
                "url": app.fakes.jellyfin_url,
                "username": devfakes::JELLYFIN_USER,
                "password": devfakes::JELLYFIN_PASSWORD,
            }),
        )
        .await;
    assert_eq!(signed_in.status, StatusCode::OK, "{}", signed_in.text);
    connected(&app).await;

    let on_demand = app.get(INCEPTION, &owner).await;
    let port = app.fakes.jellyfin_url.rsplit(':').next().expect("port");
    assert_eq!(
        on_demand.body["vod"]["watchUrl"],
        format!(
            "http://192.168.1.20:{port}/web/#/details?id=jf-movie-27205&serverId=0f6b3a52c5c84d6f9d8f0a5d2b3c4e5f"
        ),
        "{}",
        on_demand.text
    );
}

#[tokio::test]
async fn the_tools_tell_the_agent() {
    let app = TestApp::new().await;
    let owner = ready(&app).await;
    connected(&app).await;
    app.state.agent.register(Arc::new(FakeBackend::playing(
        app.state.tools.clone(),
        Scenario {
            steps: vec![Step::EchoMessage],
        },
    )));

    let created = app.post("/api/v1/conversations", &owner, json!({})).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let token = app.state.tools.open_turn(Turn {
        conversation_id: created.body["id"].as_str().expect("id").to_owned(),
        profile_id: OWNER_PROFILE_ID.into(),
        message_id: "message".into(),
        language: Language::Fr,
        interview: false,
        people: Vec::new(),
        events: Box::new(|_| {}),
    });
    let title = |id: i64| {
        let tools = app.state.tools.clone();
        let token = token.clone();
        async move {
            let output = tools
                .call(&token, GET_TITLE, json!({ "media_type": "movie", "tmdb_id": id }))
                .await
                .expect("turn");
            assert!(output.ok, "{}", output.text);
            serde_json::from_str::<Value>(&output.text).expect("json")
        }
    };
    assert_eq!(title(27_205).await["vod"], true);
    assert_eq!(title(603).await.get("vod"), None);
    app.state.tools.close_turn(&token);
}
