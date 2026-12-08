//! API tests for titles still to come: when and where they come out, the search of the
//! agent for them, and pre-ordering one. Run on SQLite by default, and on PostgreSQL or
//! MySQL with ASKARR_TEST_DATABASE_URL.

mod common;

use std::sync::Arc;

use askarr::{
    agent::fake::{FakeBackend, Scenario, Step},
    devfakes,
    profiles::OWNER_PROFILE_ID,
    settings::Language,
    tools::{SEARCH_TITLES, Turn},
};
use axum::http::StatusCode;
use common::TestApp;
use serde_json::{Value, json};

const LAST_WINTER: &str = "/api/v1/titles/movie/990001";

async fn ready() -> (TestApp, String) {
    let app = TestApp::new().await;
    let owner = app.pair("Pixel").await;
    devfakes::configure(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
    (app, owner)
}

#[tokio::test]
async fn a_title_still_to_come_says_when_and_where() {
    let (app, owner) = ready().await;
    let soon = app.get(LAST_WINTER, &owner).await;
    assert_eq!(soon.status, StatusCode::OK, "{}", soon.text);
    assert_eq!(
        soon.body["upcoming"],
        json!({ "date": "2030-12-16", "kind": "cinema", "platform": null, "season": null })
    );
    // Out long ago: nothing to come.
    let out = app.get("/api/v1/titles/movie/27205", &owner).await;
    assert_eq!(out.body["upcoming"], Value::Null, "{}", out.text);
}

#[tokio::test]
async fn the_agent_searches_what_comes_out_soon() {
    let (app, owner) = ready().await;
    app.state.agent.register(Arc::new(FakeBackend::playing(
        app.state.tools.clone(),
        Scenario {
            steps: vec![Step::Text("Bien.".into())],
        },
    )));
    let created = app.post("/api/v1/conversations", &owner, json!({})).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let talk = created.body["id"].as_str().expect("id").to_owned();
    let sent = app
        .post(
            &format!("/api/v1/conversations/{talk}/messages"),
            &owner,
            json!({ "text": "Bientôt ?" }),
        )
        .await;
    assert_eq!(sent.status, StatusCode::OK, "{}", sent.text);
    let found = app.get(&format!("/api/v1/conversations/{talk}"), &owner).await;
    let message = found.body["messages"]
        .as_array()
        .and_then(|all| all.last())
        .and_then(|last| last["id"].as_str())
        .expect("message")
        .to_owned();
    let token = app.state.tools.open_turn(Turn {
        conversation_id: talk,
        profile_id: OWNER_PROFILE_ID.into(),
        message_id: message,
        language: Language::Fr,
        interview: false,
        people: Vec::new(),
        events: Box::new(|_| {}),
    });
    let output = app
        .state
        .tools
        .call(
            &token,
            SEARCH_TITLES,
            json!({ "mode": "upcoming", "media_type": "movie" }),
        )
        .await
        .expect("turn");
    app.state.tools.close_turn(&token);
    assert!(output.ok, "{}", output.text);
    let found: Value = serde_json::from_str(&output.text).expect("json");
    assert_eq!(found["results"][0]["title"], "Le Dernier Hiver", "{found}");
    assert_eq!(found["results"][0]["upcoming"], "in cinemas on 2030-12-16");
    assert_eq!(found["results"].as_array().map(Vec::len), Some(1));
}

#[tokio::test]
async fn a_title_still_to_come_is_pre_ordered() {
    let (app, owner) = ready().await;
    let added = app
        .post(
            "/api/v1/library/additions",
            &owner,
            json!({ "mediaType": "movie", "tmdbId": 990001 }),
        )
        .await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);
    assert_eq!(added.body["title"]["upcoming"]["date"], "2030-12-16");

    let detail = app.get(LAST_WINTER, &owner).await;
    assert_eq!(detail.body["library"]["status"], "wanted", "{}", detail.text);
    assert_eq!(detail.body["upcoming"]["kind"], "cinema");
}

#[tokio::test]
async fn a_season_still_to_come_of_a_series_held_is_pre_ordered() {
    let (app, owner) = ready().await;
    let series = "/api/v1/titles/tv/1396";
    let before = app.get(series, &owner).await;
    assert_eq!(before.status, StatusCode::OK, "{}", before.text);
    assert_eq!(
        before.body["upcoming"],
        json!({ "date": "2030-01-09", "kind": "platform", "platform": "Netflix", "season": 6 })
    );
    assert_eq!(
        before.body["nextSeason"],
        json!({ "number": 6, "monitored": false })
    );

    let ordered = app
        .post(
            "/api/v1/library/seasons",
            &owner,
            json!({ "tmdbId": 1396, "season": 6 }),
        )
        .await;
    assert_eq!(ordered.status, StatusCode::NO_CONTENT, "{}", ordered.text);
    let after = app.get(series, &owner).await;
    assert_eq!(
        after.body["nextSeason"],
        json!({ "number": 6, "monitored": true })
    );

    // Written in the journal, by the profile that asked.
    let journal = app.get("/api/v1/library/additions", &owner).await;
    assert_eq!(
        journal.body["items"][0]["title"]["tmdbId"], 1396,
        "{}",
        journal.text
    );
    assert_eq!(journal.body["items"][0]["service"], "sonarr");

    // Only the season still to come: not a past one, not one of a series without any.
    for (tmdb_id, season) in [(1396, 2), (1396, 9), (1399, 9)] {
        let refused = app
            .post(
                "/api/v1/library/seasons",
                &owner,
                json!({ "tmdbId": tmdb_id, "season": season }),
            )
            .await;
        assert_eq!(refused.status, StatusCode::CONFLICT, "{}", refused.text);
        assert_eq!(refused.body["error"]["code"], "season_not_upcoming");
    }
    let bad = app
        .post(
            "/api/v1/library/seasons",
            &owner,
            json!({ "tmdbId": 1396, "season": 0 }),
        )
        .await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST, "{}", bad.text);
}
