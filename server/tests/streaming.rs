//! API tests for streaming subscriptions: each profile chooses its platforms, each in a
//! country; a title says where the profile can watch it; the agent and its tools are told.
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
use axum::http::{Method, StatusCode};
use common::{Response, TestApp};
use serde_json::{Value, json};

const PATH: &str = "/api/v1/me/streaming";
const NETFLIX: i64 = 8;
const PRIME_VIDEO: i64 = 119;
const INCEPTION: &str = "/api/v1/titles/movie/27205/watch";

async fn ready() -> (TestApp, String) {
    let app = TestApp::new().await;
    let owner = app.pair("Pixel").await;
    devfakes::configure(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
    (app, owner)
}

async fn save(app: &TestApp, token: &str, chosen: Value) -> Response {
    app.call(Method::PUT, PATH, Some(token), Some(chosen)).await
}

#[tokio::test]
async fn a_profile_chooses_its_platforms_each_in_a_country() {
    let (app, owner) = ready().await;

    // Nothing chosen: the server's country, no subscription.
    let nothing = app.get(PATH, &owner).await;
    assert_eq!(nothing.status, StatusCode::OK, "{}", nothing.text);
    assert_eq!(
        nothing.body,
        json!({ "country": "FR", "countryChosen": false, "onlyMine": false, "subscriptions": [] })
    );

    let saved = save(
        &app,
        &owner,
        json!({
            "onlyMine": true,
            "subscriptions": [
                { "providerId": NETFLIX, "country": "FR" },
                { "providerId": NETFLIX, "country": "US" },
                { "providerId": NETFLIX, "country": "US" },
            ],
        }),
    )
    .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
    assert_eq!(saved.body["country"], "FR");
    assert_eq!(saved.body["onlyMine"], true);
    let subscriptions = saved.body["subscriptions"].as_array().expect("list");
    assert_eq!(subscriptions.len(), 2, "{}", saved.text);
    assert_eq!(subscriptions[1]["name"], "Netflix");
    assert_eq!(subscriptions[1]["country"], "US");
    assert_eq!(
        subscriptions[1]["logoUrl"],
        "https://image.tmdb.org/t/p/w92/fake-8.png"
    );
    assert_eq!(app.get(PATH, &owner).await.body, saved.body);

    // Moving: the country changes, the subscriptions stay.
    let moved = save(
        &app,
        &owner,
        json!({ "country": "US", "subscriptions": [{ "providerId": NETFLIX, "country": "FR" }] }),
    )
    .await;
    assert_eq!(moved.body["country"], "US");
    assert_eq!(moved.body["countryChosen"], true);

    let too_many: Vec<Value> = (1..=61)
        .map(|id| json!({ "providerId": id, "country": "FR" }))
        .collect();
    for refused in [
        json!({ "country": "fr" }),
        json!({ "subscriptions": [{ "providerId": 8, "country": "FRA" }] }),
        json!({ "subscriptions": [{ "providerId": 0, "country": "FR" }] }),
        json!({ "subscriptions": too_many }),
        json!({ "unknown": true }),
    ] {
        let response = save(&app, &owner, refused.clone()).await;
        assert_eq!(
            response.status,
            StatusCode::BAD_REQUEST,
            "{refused}: {}",
            response.text
        );
    }
    assert_eq!(
        app.call(Method::GET, PATH, None, None).await.status,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn countries_and_their_platforms_are_listed() {
    let (app, owner) = ready().await;
    let countries = app.get("/api/v1/streaming/countries", &owner).await;
    assert_eq!(countries.status, StatusCode::OK, "{}", countries.text);
    assert_eq!(
        countries.body,
        json!([
            { "code": "BE", "name": "Belgique" },
            { "code": "US", "name": "États-Unis" },
            { "code": "FR", "name": "France" },
        ])
    );

    let american = app.get("/api/v1/streaming/platforms?country=US", &owner).await;
    assert_eq!(american.status, StatusCode::OK, "{}", american.text);
    let names: Vec<&str> = american
        .body
        .as_array()
        .expect("list")
        .iter()
        .filter_map(|platform| platform["name"].as_str())
        .collect();
    assert!(names.contains(&"Hulu"), "{names:?}");
    assert!(!names.contains(&"Canal+"), "{names:?}");
    assert_eq!(american.body[0]["id"], NETFLIX);

    let bad = app.get("/api/v1/streaming/platforms?country=usa", &owner).await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST, "{}", bad.text);
}

#[tokio::test]
async fn a_title_says_where_the_profile_can_watch_it() {
    let (app, owner) = ready().await;

    // No subscription: the offers of the country, none of them the person's.
    let plain = app.get(INCEPTION, &owner).await;
    assert_eq!(plain.status, StatusCode::OK, "{}", plain.text);
    assert_eq!(plain.body["country"], "FR");
    assert_eq!(
        plain.body["link"],
        "https://www.themoviedb.org/movie/27205/watch?locale=FR"
    );
    let offers = plain.body["offers"].as_array().expect("offers");
    assert_eq!(offers[0]["providerId"], PRIME_VIDEO);
    assert_eq!(offers[0]["kind"], "subscription");
    assert_eq!(offers[0]["mine"], false);
    assert_eq!(offers[1]["kind"], "rent");

    // On Netflix in the United States only: a subscription there comes first.
    save(
        &app,
        &owner,
        json!({ "subscriptions": [{ "providerId": NETFLIX, "country": "US" }] }),
    )
    .await;
    let abroad = app.get(INCEPTION, &owner).await;
    assert_eq!(abroad.body["offers"][0]["name"], "Netflix");
    assert_eq!(abroad.body["offers"][0]["country"], "US");
    assert_eq!(abroad.body["offers"][0]["mine"], true);
    assert_eq!(abroad.body["offers"][1]["providerId"], PRIME_VIDEO);
    assert_eq!(abroad.body["offers"][1]["mine"], false);

    let unknown = app.get("/api/v1/titles/movie/1/watch", &owner).await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND, "{}", unknown.text);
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
async fn the_agent_and_its_tools_are_told() {
    let (app, owner) = ready().await;
    app.state.agent.register(Arc::new(FakeBackend::playing(
        app.state.tools.clone(),
        Scenario {
            steps: vec![Step::EchoMessage],
        },
    )));
    let created = app.post("/api/v1/conversations", &owner, json!({})).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let talk = created.body["id"].as_str().expect("id").to_owned();
    let path = format!("/api/v1/conversations/{talk}/messages");

    let before = app.post(&path, &owner, json!({ "text": "Un film" })).await;
    assert!(
        !answer(&before).contains("Streaming subscriptions"),
        "{}",
        before.text
    );

    save(
        &app,
        &owner,
        json!({ "subscriptions": [
            { "providerId": NETFLIX, "country": "FR" },
            { "providerId": NETFLIX, "country": "US" },
        ] }),
    )
    .await;
    let after = app.post(&path, &owner, json!({ "text": "Un film" })).await;
    let told = answer(&after);
    assert!(
        told.contains("[Streaming subscriptions of the person: Netflix (FR), Netflix (US).")
            && told.contains("titles they include come first"),
        "{told}"
    );

    // The tools name the subscriptions a title is on.
    let found = app.get(&format!("/api/v1/conversations/{talk}"), &owner).await;
    let last = found.body["messages"]
        .as_array()
        .and_then(|all| all.last())
        .and_then(|message| message["id"].as_str())
        .expect("message")
        .to_owned();
    let token = app.state.tools.open_turn(Turn {
        conversation_id: talk.clone(),
        profile_id: OWNER_PROFILE_ID.into(),
        message_id: last,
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
    assert_eq!(title(27_205).await["streaming"], json!(["Netflix (US)"]));
    assert_eq!(
        title(603).await["streaming"],
        json!(["Netflix (FR)", "Netflix (US)"])
    );
    assert_eq!(title(329_865).await.get("streaming"), None);
    app.state.tools.close_turn(&token);
}
