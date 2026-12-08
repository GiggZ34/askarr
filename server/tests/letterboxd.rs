//! API tests for the Letterboxd accounts a profile follows: read from their public
//! feeds, kept, and given to the agent with a film.
//! Run on SQLite by default, and on PostgreSQL or MySQL with ASKARR_TEST_DATABASE_URL.

mod common;

use std::sync::Arc;

use askarr::{
    agent::fake::{FakeBackend, Scenario, Step},
    devfakes::{
        self,
        letterboxd::{CINEPHILE, OTHER_CINEPHILE},
    },
    profiles::OWNER_PROFILE_ID,
    settings::Language,
    tools::{GET_TITLE, Turn},
};
use axum::http::{Method, StatusCode};
use common::TestApp;
use serde_json::{Value, json};

const PATH: &str = "/api/v1/me/letterboxd";

/// What get_title tells the agent of a film, in a conversation of the owner.
async fn title(app: &TestApp, owner: &str, tmdb_id: i64) -> Value {
    let created = app.post("/api/v1/conversations", owner, json!({})).await;
    let talk = created.body["id"].as_str().expect("id").to_owned();
    let said = app
        .post(
            &format!("/api/v1/conversations/{talk}/messages"),
            owner,
            json!({ "text": "Un film" }),
        )
        .await;
    assert_eq!(said.status, StatusCode::OK, "{}", said.text);
    let found = app.get(&format!("/api/v1/conversations/{talk}"), owner).await;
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
    let output = app
        .state
        .tools
        .call(
            &token,
            GET_TITLE,
            json!({ "media_type": "movie", "tmdb_id": tmdb_id }),
        )
        .await
        .expect("turn");
    app.state.tools.close_turn(&token);
    assert!(output.ok, "{}", output.text);
    serde_json::from_str(&output.text).expect("json")
}

#[tokio::test]
async fn the_cinephiles_followed_are_read_and_given_with_a_film() {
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

    let none = app.get(PATH, &owner).await;
    assert_eq!(none.status, StatusCode::OK, "{}", none.text);
    assert_eq!(none.body, json!({ "items": [] }));
    assert_eq!(title(&app, &owner, 27_205).await.get("followed_reviews"), None);

    // A link to the profile is taken; the plain diary entry and the list are not kept.
    let followed = app
        .post(
            PATH,
            &owner,
            json!({ "username": "https://letterboxd.com/CinemaDuClair/" }),
        )
        .await;
    assert_eq!(followed.status, StatusCode::CREATED, "{}", followed.text);
    assert_eq!(
        followed.body,
        json!({ "items": [{ "username": CINEPHILE, "reviews": 1 }] })
    );
    let again = app.post(PATH, &owner, json!({ "username": "@kinoblog" })).await;
    assert_eq!(again.status, StatusCode::CREATED, "{}", again.text);
    assert_eq!(
        again.body["items"][1],
        json!({ "username": OTHER_CINEPHILE, "reviews": 1 })
    );

    for (refused, status, code) in [
        (
            json!({ "username": "nobody_here" }),
            StatusCode::NOT_FOUND,
            "letterboxd_user_unknown",
        ),
        (
            json!({ "username": "../etc" }),
            StatusCode::BAD_REQUEST,
            "validation_failed",
        ),
    ] {
        let response = app.post(PATH, &owner, refused.clone()).await;
        assert_eq!(response.status, status, "{refused}: {}", response.text);
        assert_eq!(response.body["error"]["code"], code);
    }

    // The newest review first, the rating out of ten.
    let inception = title(&app, &owner, 27_205).await;
    assert_eq!(
        inception["followed_reviews"],
        json!([
            { "by": OTHER_CINEPHILE, "rating": null, "text": "Brillant, mais froid." },
            { "by": CINEPHILE, "rating": 9, "text": "Un rêve dans un rêve, et un vertige qui dure." },
        ])
    );
    assert_eq!(title(&app, &owner, 603).await.get("followed_reviews"), None);

    // Unfollowed, its reviews go.
    let left = app
        .call(
            Method::DELETE,
            &format!("{PATH}/{OTHER_CINEPHILE}"),
            Some(&owner),
            None,
        )
        .await;
    assert_eq!(left.status, StatusCode::OK, "{}", left.text);
    assert_eq!(
        left.body,
        json!({ "items": [{ "username": CINEPHILE, "reviews": 1 }] })
    );
    let inception = title(&app, &owner, 27_205).await;
    assert_eq!(inception["followed_reviews"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        app.call(Method::GET, PATH, None, None).await.status,
        StatusCode::UNAUTHORIZED
    );
}
