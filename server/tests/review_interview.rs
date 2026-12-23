//! API tests for review interviews: the agent asks a few questions about a title the
//! person watched, then writes the review. The provider is the fake one; it answers with
//! the message as a model would receive it, so that what each turn asks can be read.
//! Run on SQLite by default, and on PostgreSQL or MySQL with ASKARR_TEST_DATABASE_URL.

mod common;

use std::{net::SocketAddr, sync::Arc};

use askarr::{
    agent::fake::{FakeBackend, Scenario, Step},
    devfakes,
    settings::Language,
    store::entities::conversation,
    tools::{self, Turn},
};
use axum::{
    body::Body,
    extract::ConnectInfo,
    http::{Method, Request, StatusCode},
};
use common::{Response, TestApp};
use http_body_util::BodyExt;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, sea_query::Expr};
use serde_json::{Value, json};
use tower::ServiceExt;

const MATRIX: i32 = 603;

/// A server with a paired phone, every service set to the fakes, and a provider that
/// plays these steps at every turn.
async fn ready(steps: Vec<Step>) -> (TestApp, String) {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    devfakes::configure(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
    app.state.agent.register(Arc::new(FakeBackend::playing(
        app.state.tools.clone(),
        Scenario { steps },
    )));
    (app, token)
}

async fn interview(app: &TestApp, token: &str) -> String {
    let started = app
        .call(
            Method::POST,
            &format!("/api/v1/titles/movie/{MATRIX}/review-interview"),
            Some(token),
            None,
        )
        .await;
    assert_eq!(started.status, StatusCode::CREATED, "{}", started.text);
    assert_eq!(started.body["kind"], "review");
    assert_ne!(started.body["title"], "");
    started.body["id"].as_str().expect("id").to_owned()
}

async fn say(app: &TestApp, token: &str, conversation: &str, text: &str) -> Response {
    app.post(
        &format!("/api/v1/conversations/{conversation}/messages"),
        token,
        json!({ "text": text }),
    )
    .await
}

/// What `message.started` says of the turn.
fn started(response: &Response) -> Value {
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response
        .text
        .split("\n\n")
        .find_map(|block| {
            block
                .lines()
                .find_map(|line| line.strip_prefix("event: "))
                .filter(|name| *name == "message.started")?;
            let data = block.lines().find_map(|line| line.strip_prefix("data: "))?;
            Some(serde_json::from_str(data).expect("event data"))
        })
        .expect("message.started")
}

async fn messages(app: &TestApp, token: &str, conversation: &str) -> Vec<Value> {
    let found = app
        .get(&format!("/api/v1/conversations/{conversation}"), token)
        .await;
    assert_eq!(found.status, StatusCode::OK, "{}", found.text);
    found.body["messages"].as_array().expect("messages").clone()
}

#[tokio::test]
async fn an_interview_asks_five_questions_about_the_title_then_writes_the_review() {
    let (app, token) = ready(vec![Step::EchoMessage]).await;
    let rated = app
        .call(
            Method::PUT,
            &format!("/api/v1/titles/movie/{MATRIX}/fiche"),
            Some(&token),
            Some(json!({ "rating": 8, "review": null, "watchedAt": null })),
        )
        .await;
    assert_eq!(rated.status, StatusCode::OK, "{}", rated.text);
    let conversation = interview(&app, &token).await;

    for answer in [
        "I loved it.",
        "The mood.",
        "Slow, and better for it.",
        "Neo, mostly.",
        "The ending felt rushed.",
    ] {
        let turn = say(&app, &token, &conversation, answer).await;
        assert_eq!(started(&turn)["reviewDraft"], false);
    }
    let asked = messages(&app, &token, &conversation).await;
    assert_eq!(asked.len(), 10);
    let question = asked[1]["text"].as_str().expect("text");
    assert!(
        question.contains("[Review interview about the film \""),
        "{question}"
    );
    assert!(question.contains("The person rated it 8/10."), "{question}");
    // The title is known: its synopsis and who plays whom travel with every turn.
    assert!(
        question.contains("Synopsis: Un programmeur découvre"),
        "{question}"
    );
    assert!(question.contains("Keanu Reeves (Neo)"), "{question}");
    assert!(question.contains("[Ask one question.]"), "{question}");
    assert!(question.ends_with("I loved it."), "{question}");
    assert_eq!(asked[1]["reviewDraft"], false);

    // Five questions were asked: the sixth answer gets the review.
    let turn = say(&app, &token, &conversation, "Everyone should see it.").await;
    assert_eq!(started(&turn)["reviewDraft"], true);
    // And what comes after changes the review: no more questions.
    let turn = say(&app, &token, &conversation, "Say that the ending is great.").await;
    assert_eq!(started(&turn)["reviewDraft"], true);
    let all = messages(&app, &token, &conversation).await;
    assert_eq!(all.len(), 14);
    assert_eq!(all[11]["reviewDraft"], true);
    assert!(
        all[11]["text"]
            .as_str()
            .is_some_and(|text| text.contains("[Write the review.]")),
        "{}",
        all[11]
    );
    assert_eq!(all[13]["reviewDraft"], true);
}

#[tokio::test]
async fn what_the_model_says_instead_of_the_review_is_a_message() {
    let (app, token) = ready(vec![Step::Text("[note] Which actress do you mean?".into())]).await;
    let conversation = interview(&app, &token).await;
    let path = format!("/api/v1/conversations/{conversation}/review-draft");
    let turn = app.call(Method::POST, &path, Some(&token), None).await;
    assert_eq!(turn.status, StatusCode::OK, "{}", turn.text);
    // Announced as the review, then again as a message once its first words are read.
    let announced: Vec<bool> = turn
        .text
        .split("\n\n")
        .filter(|block| block.contains("event: message.started"))
        .filter_map(|block| block.lines().find_map(|line| line.strip_prefix("data: ")))
        .map(|data| serde_json::from_str::<Value>(data).expect("event data")["reviewDraft"] == true)
        .collect();
    assert_eq!(announced, [true, false], "{}", turn.text);
    assert!(!turn.text.contains("[note]"), "{}", turn.text);
    let all = messages(&app, &token, &conversation).await;
    assert_eq!(all.len(), 1);
    assert_eq!(all[0]["reviewDraft"], false);
    assert_eq!(all[0]["text"], "Which actress do you mean?");
}

#[tokio::test]
async fn the_review_can_be_asked_for_before_the_questions_end() {
    let (app, token) = ready(vec![Step::EchoMessage]).await;
    let conversation = interview(&app, &token).await;
    let turn = say(&app, &token, &conversation, "A classic.").await;
    assert_eq!(started(&turn)["reviewDraft"], false);

    let path = format!("/api/v1/conversations/{conversation}/review-draft");
    let turn = app.call(Method::POST, &path, Some(&token), None).await;
    let begun = started(&turn);
    assert_eq!(begun["reviewDraft"], true);
    // No message of the person in this turn.
    assert_eq!(begun["userMessageId"], Value::Null);
    let all = messages(&app, &token, &conversation).await;
    assert_eq!(all.len(), 3);
    assert_eq!(all[2]["role"], "assistant");
    assert_eq!(all[2]["reviewDraft"], true);
    // A title that was not rated is said so.
    assert!(
        all[2]["text"]
            .as_str()
            .is_some_and(|text| text.contains("The person has not rated it.")),
        "{}",
        all[2]
    );

    // A conversation to find something to watch has no review to write. Its body may be
    // `null`, as the app sends it when it asks for the defaults.
    let created = app
        .call(
            Method::POST,
            "/api/v1/conversations",
            Some(&token),
            Some(Value::Null),
        )
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let discussion = created.body["id"].as_str().expect("id");
    assert_eq!(created.body["kind"], "discussion");
    let refused = app
        .call(
            Method::POST,
            &format!("/api/v1/conversations/{discussion}/review-draft"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{}", refused.text);
}

#[tokio::test]
async fn an_interview_reads_but_proposes_nothing_and_is_not_in_the_history() {
    let search = Step::Tool {
        name: tools::SEARCH_TITLES.to_owned(),
        input: json!({ "mode": "search", "query": "matrix" }),
    };
    let taste = Step::Tool {
        name: tools::PROPOSE_TITLES.to_owned(),
        input: json!({ "titles": [{ "media_type": "movie", "tmdb_id": 603, "reason": "A classic." }] }),
    };
    let (app, token) = ready(vec![search, taste, Step::Text("And then?".into())]).await;
    let conversation = interview(&app, &token).await;
    let turn = say(&app, &token, &conversation, "A classic.").await;
    assert_eq!(turn.status, StatusCode::OK, "{}", turn.text);
    // Another title can be looked up, for a comparison the person makes. The tool that
    // proposes titles was refused: it did not run, and it is not recorded.
    let all = messages(&app, &token, &conversation).await;
    assert_eq!(all[1]["text"], "And then?");
    let calls = app.tool_calls(&all[1]["id"]).await;
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert!(calls[0].to_string().contains(tools::SEARCH_TITLES), "{calls:?}");
    assert!(!turn.text.contains("event: proposals"), "{}", turn.text);

    // An agent program that lists the tools of such a turn finds all but that one.
    let turn = app.state.tools.open_turn(Turn {
        conversation_id: conversation.clone(),
        profile_id: askarr::profiles::OWNER_PROFILE_ID.into(),
        message_id: all[1]["id"].as_str().expect("id").to_owned(),
        language: Language::En,
        interview: true,
        people: Vec::new(),
        events: Box::new(|_| {}),
    });
    let address: SocketAddr = "127.0.0.1:40000".parse().expect("address");
    let list = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
    let response = tools::mcp::router(app.state.tools.clone())
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(tools::mcp::PATH)
                .header("content-type", "application/json")
                .header("authorization", format!("Bearer {turn}"))
                .extension(ConnectInfo(address))
                .body(Body::from(list.to_string()))
                .expect("request"),
        )
        .await
        .expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = response.into_body().collect().await.expect("body").to_bytes();
    let listed: Value = serde_json::from_slice(&bytes).expect("json");
    let names: Vec<&str> = listed["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    assert!(names.contains(&tools::GET_TASTE_PROFILE), "{names:?}");
    assert!(names.contains(&tools::GET_WATCH_HISTORY), "{names:?}");
    assert!(!names.contains(&tools::PROPOSE_TITLES), "{names:?}");
    app.state.tools.close_turn(&turn);

    let history = app.get("/api/v1/conversations", &token).await;
    assert_eq!(history.body["items"], json!([]));
}

#[tokio::test]
async fn an_interview_is_deleted_a_day_after_its_last_message() {
    let (app, token) = ready(vec![Step::EchoMessage]).await;
    let conversation = interview(&app, &token).await;
    say(&app, &token, &conversation, "A classic.").await;
    assert_eq!(app.state.agent.purge().await.expect("purge"), 0);

    let two_days_ago = chrono::Utc::now().naive_utc() - chrono::Duration::days(2);
    conversation::Entity::update_many()
        .col_expr(conversation::Column::UpdatedAt, Expr::value(two_days_ago))
        .filter(conversation::Column::Id.eq(conversation.clone()))
        .exec(&app.state.db)
        .await
        .expect("backdated");
    assert_eq!(app.state.agent.purge().await.expect("purge"), 1);
    let gone = app
        .get(&format!("/api/v1/conversations/{conversation}"), &token)
        .await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
}
