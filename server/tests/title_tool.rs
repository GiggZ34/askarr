//! API tests for what the agent reads of one title: TMDB's keywords, and a few reviews
//! other viewers wrote there.
//! Run on SQLite by default, and on PostgreSQL or MySQL with ASKARR_TEST_DATABASE_URL.

mod common;

use std::sync::Arc;

use askarr::{
    agent::fake::{FakeBackend, Scenario, Step},
    devfakes,
    profiles::OWNER_PROFILE_ID,
    settings::Language,
    tools::{GET_TITLE, Turn},
};
use axum::http::StatusCode;
use common::TestApp;
use serde_json::{Value, json};

#[tokio::test]
async fn a_title_comes_with_its_keywords_and_what_viewers_wrote() {
    let app = TestApp::new().await;
    let owner = app.pair("Pixel").await;
    devfakes::configure(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
    app.state.agent.register(Arc::new(FakeBackend::playing(
        app.state.tools.clone(),
        Scenario {
            steps: vec![Step::EchoMessage],
        },
    )));
    let created = app.post("/api/v1/conversations", &owner, json!({})).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let talk = created.body["id"].as_str().expect("id").to_owned();
    let said = app
        .post(
            &format!("/api/v1/conversations/{talk}/messages"),
            &owner,
            json!({ "text": "Un film" }),
        )
        .await;
    assert_eq!(said.status, StatusCode::OK, "{}", said.text);
    let found = app.get(&format!("/api/v1/conversations/{talk}"), &owner).await;
    let last = found.body["messages"]
        .as_array()
        .and_then(|all| all.last())
        .and_then(|message| message["id"].as_str())
        .expect("message")
        .to_owned();

    let token = app.state.tools.open_turn(Turn {
        conversation_id: talk,
        profile_id: OWNER_PROFILE_ID.into(),
        message_id: last,
        language: Language::Fr,
        interview: false,
        people: Vec::new(),
        events: Box::new(|_| {}),
    });
    let title = |media_type: &'static str, id: i64| {
        let tools = app.state.tools.clone();
        let token = token.clone();
        async move {
            let output = tools
                .call(
                    &token,
                    GET_TITLE,
                    json!({ "media_type": media_type, "tmdb_id": id }),
                )
                .await
                .expect("turn");
            assert!(output.ok, "{}", output.text);
            serde_json::from_str::<Value>(&output.text).expect("json")
        }
    };

    let inception = title("movie", 27_205).await;
    assert_eq!(inception["keywords"], json!(["dream", "heist", "subconscious"]));
    // The empty review is left out.
    assert_eq!(
        inception["viewer_reviews"],
        json!([
            { "rating": 9.0, "text": "A puzzle that rewards a second viewing." },
            { "rating": null, "text": "Clever, but cold." },
        ])
    );
    // A series lists its keywords elsewhere at TMDB.
    let series = title("tv", 1396).await;
    assert_eq!(series["keywords"], json!(["drug dealer", "chemistry teacher"]));
    // Without any, neither is given.
    let matrix = title("movie", 603).await;
    assert_eq!(matrix.get("keywords"), None);
    assert_eq!(matrix.get("viewer_reviews"), None);
    app.state.tools.close_turn(&token);
}
