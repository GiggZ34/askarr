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
    tools::{GET_FOLLOWED_REVIEWS, GET_TITLE, Turn},
};
use axum::http::{Method, StatusCode};
use common::{TestApp, answer};
use serde_json::{Value, json};

const PATH: &str = "/api/v1/me/letterboxd";

/// What a tool tells the agent, in a new conversation of the owner.
async fn tool(app: &TestApp, owner: &str, name: &str, input: Value) -> Value {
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
    let output = app.state.tools.call(&token, name, input).await.expect("turn");
    app.state.tools.close_turn(&token);
    assert!(output.ok, "{}", output.text);
    serde_json::from_str(&output.text).expect("json")
}

/// What get_title tells the agent of a film.
async fn title(app: &TestApp, owner: &str, tmdb_id: i64) -> Value {
    tool(
        app,
        owner,
        GET_TITLE,
        json!({ "media_type": "movie", "tmdb_id": tmdb_id }),
    )
    .await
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

    // The agent is told whom the person follows with each message.
    let created = app.post("/api/v1/conversations", &owner, json!({})).await;
    let talk = created.body["id"].as_str().expect("id").to_owned();
    let told = app
        .post(
            &format!("/api/v1/conversations/{talk}/messages"),
            &owner,
            json!({ "text": "Un film" }),
        )
        .await;
    assert!(
        answer(&told).contains(&format!(
            "[Letterboxd cinephiles the person follows: {CINEPHILE}, {OTHER_CINEPHILE}."
        )),
        "{}",
        told.text
    );

    // And lists the films they reviewed, the best rated first, the unrated last, with
    // what the person made of them: no film needs its detail.
    let rated = app
        .call(
            Method::PUT,
            "/api/v1/titles/movie/27205/fiche",
            Some(&owner),
            Some(json!({ "rating": 8 })),
        )
        .await;
    assert_eq!(rated.status, StatusCode::OK, "{}", rated.text);
    let films = tool(&app, &owner, GET_FOLLOWED_REVIEWS, json!({})).await;
    assert_eq!(films["films"][0]["my_rating"], 8, "{films}");
    assert!(films["films"][0]["watch"].is_string(), "{films}");
    let by: Vec<&str> = films["films"]
        .as_array()
        .expect("films")
        .iter()
        .filter_map(|film| film["by"].as_str())
        .collect();
    assert_eq!(by, [CINEPHILE, OTHER_CINEPHILE], "{films}");
    assert_eq!(films["films"][0]["tmdb_id"], 27_205);
    assert_eq!(films["films"][0]["rating"], 9);
    let one = tool(
        &app,
        &owner,
        GET_FOLLOWED_REVIEWS,
        json!({ "username": "@KinoBlog" }),
    )
    .await;
    assert_eq!(one["films"].as_array().map(Vec::len), Some(1), "{one}");
    let best = tool(&app, &owner, GET_FOLLOWED_REVIEWS, json!({ "min_rating": 9 })).await;
    assert_eq!(best["films"][0]["by"], CINEPHILE, "{best}");
    assert_eq!(best["films"].as_array().map(Vec::len), Some(1), "{best}");
    let nobody = tool(
        &app,
        &owner,
        GET_FOLLOWED_REVIEWS,
        json!({ "username": "inconnu" }),
    )
    .await;
    assert_eq!(nobody["films"], json!([]));
    assert!(nobody["note"].is_string(), "{nobody}");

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
