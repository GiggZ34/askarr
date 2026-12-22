//! API tests for step 3: conversations, turns, the agent's tools and its proposals.
//! The provider is the fake one, playing a scenario; the tools are the real ones.
//! Run on SQLite by default, and on PostgreSQL or MySQL with ASKARR_TEST_DATABASE_URL.

mod common;

use std::{net::SocketAddr, sync::Arc, time::Duration};

use askarr::{
    agent::{
        AgentBackend, AgentErrorCode, AgentEvent, BackendStatus, TurnInput,
        fake::{FakeBackend, Scenario, Step},
    },
    devfakes,
    settings::{Language, ProviderId, ProviderMode},
    store::entities::proposal,
    tools::{self, Turn},
};
use axum::{
    body::Body,
    extract::ConnectInfo,
    http::{Method, Request, StatusCode},
};
use chrono::Utc;
use common::{Response, TestApp};
use http_body_util::BodyExt;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, sea_query::Expr};
use serde_json::{Value, json};
use tower::ServiceExt;

const MATRIX: i32 = 603;
const INCEPTION: i32 = 27_205;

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

fn tool(name: &str, input: Value) -> Step {
    Step::Tool {
        name: name.to_owned(),
        input,
    }
}

fn search(query: &str) -> Step {
    tool(tools::SEARCH_TITLES, json!({ "mode": "search", "query": query }))
}

/// Every title the fake TMDB knows.
fn discover() -> Step {
    tool(tools::SEARCH_TITLES, json!({ "mode": "discover" }))
}

fn propose(titles: &[(&str, i32)]) -> Step {
    let proposals: Vec<Value> = titles
        .iter()
        .map(|(media_type, tmdb_id)| json!({ "media_type": media_type, "tmdb_id": tmdb_id, "reason": "It fits." }))
        .collect();
    tool(tools::PROPOSE_TITLES, json!({ "proposals": proposals }))
}

fn propose_found(count: usize) -> Step {
    Step::ProposeFound {
        count,
        reason: "It fits the request.".into(),
    }
}

async fn new_conversation(app: &TestApp, token: &str) -> String {
    let created = app
        .call(Method::POST, "/api/v1/conversations", Some(token), None)
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    created.body["id"].as_str().expect("id").to_owned()
}

async fn say(app: &TestApp, token: &str, conversation: &str, text: &str) -> Response {
    app.post(
        &format!("/api/v1/conversations/{conversation}/messages"),
        token,
        json!({ "text": text }),
    )
    .await
}

/// The events of a turn, read from the stream: name and data.
fn events(response: &Response) -> Vec<(String, Value)> {
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response
        .text
        .split("\n\n")
        .filter_map(|block| {
            let name = block.lines().find_map(|line| line.strip_prefix("event: "))?;
            let data = block.lines().find_map(|line| line.strip_prefix("data: "))?;
            Some((name.to_owned(), serde_json::from_str(data).expect("event data")))
        })
        .collect()
}

fn names(events: &[(String, Value)]) -> Vec<&str> {
    events.iter().map(|(name, _)| name.as_str()).collect()
}

async fn detail(app: &TestApp, token: &str, conversation: &str) -> Value {
    let found = app
        .get(&format!("/api/v1/conversations/{conversation}"), token)
        .await;
    assert_eq!(found.status, StatusCode::OK, "{}", found.text);
    found.body
}

/// The answer of the only turn of a conversation.
async fn answer(app: &TestApp, token: &str, conversation: &str) -> Value {
    detail(app, token, conversation).await["messages"][1].clone()
}

/// Waits until a turn is under way in the conversation, then leaves the fake provider
/// the time to say its first words. A fixed wait from the sending of the message was
/// too short on a slow database: the turn had not always begun.
async fn turn_under_way(app: &TestApp, token: &str, conversation: &str) {
    for _ in 0..400 {
        if answer(app, token, conversation).await["status"] == "streaming" {
            tokio::time::sleep(Duration::from_millis(200)).await;
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("the turn never began");
}

async fn confirm(app: &TestApp, token: &str, proposal: &str) -> Response {
    app.call(
        Method::POST,
        &format!("/api/v1/proposals/{proposal}/confirm"),
        Some(token),
        None,
    )
    .await
}

/// Runs one turn that proposes Matrix, and returns the id of the proposal.
async fn matrix_proposed(app: &TestApp, token: &str) -> (String, String) {
    let conversation = new_conversation(app, token).await;
    let turn = say(app, token, &conversation, "matrix").await;
    assert_eq!(turn.status, StatusCode::OK, "{}", turn.text);
    let answer = answer(app, token, &conversation).await;
    let proposal = answer["proposals"][0]["id"]
        .as_str()
        .expect("proposal")
        .to_owned();
    (conversation, proposal)
}

#[tokio::test]
async fn the_agent_cannot_propose_what_the_indexers_do_not_have() {
    let (app, token) = ready(vec![search("matrix"), propose_found(1)]).await;
    app.fakes.prowlarr.without(MATRIX);
    let conversation = new_conversation(&app, &token).await;
    let turn = say(&app, &token, &conversation, "matrix").await;
    assert_eq!(turn.status, StatusCode::OK, "{}", turn.text);

    // The proposal was refused to the model, which is told why; the app shows none.
    let answer = answer(&app, &token, &conversation).await;
    assert_eq!(answer["proposals"], json!([]));
    let calls = app.tool_calls(&answer["id"]).await;
    let proposing = calls
        .iter()
        .find(|call| call["name"] == "propose_titles")
        .expect("the proposal");
    assert_eq!(proposing["ok"], false);
    assert!(
        proposing["summary"]
            .as_str()
            .is_some_and(|summary| summary.starts_with("Nothing can be downloaded for: movie 603")),
        "{proposing}"
    );
}

#[tokio::test]
async fn a_proposal_the_indexers_have_nothing_for_is_not_confirmed() {
    let (app, token) = ready(vec![search("matrix"), propose_found(1)]).await;
    let (_, proposal) = matrix_proposed(&app, &token).await;
    // The indexers lose the film after it was proposed.
    app.fakes.prowlarr.without(MATRIX);
    app.state.sources.forget();

    let refused = confirm(&app, &token, &proposal).await;
    assert_eq!(
        refused.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        refused.text
    );
    assert_eq!(refused.body["error"]["code"], "no_source");
    assert!(!app.fakes.radarr.holds(MATRIX));

    // The proposal stays open: it can be confirmed all the same.
    let forced = app
        .call(
            Method::POST,
            &format!("/api/v1/proposals/{proposal}/confirm?force=true"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(forced.status, StatusCode::OK, "{}", forced.text);
    assert!(app.fakes.radarr.holds(MATRIX));
}

#[tokio::test]
async fn a_turn_streams_the_answer_and_keeps_its_trace() {
    let (app, token) = ready(vec![
        Step::Text("Je cherche. ".into()),
        search("matrix"),
        propose_found(1),
        Step::Text("Voilà.".into()),
    ])
    .await;
    let conversation = new_conversation(&app, &token).await;

    let turn = say(
        &app,
        &token,
        &conversation,
        "  Un film de science-fiction culte  ",
    )
    .await;
    let events = events(&turn);
    assert_eq!(
        names(&events),
        [
            "message.started",
            "text.delta",
            "text.delta",
            "tool.started",
            "tool.finished",
            "tool.started",
            "proposals",
            "tool.finished",
            "text.delta",
            "message.completed",
        ]
    );
    assert_eq!(events[3].1["name"], "search_titles");
    assert_eq!(events[4].1["ok"], true);
    assert_eq!(events[4].1["summary"], "1 titre");
    let proposed = &events[6].1["items"];
    assert_eq!(proposed.as_array().map(Vec::len), Some(1));
    assert_eq!(proposed[0]["rank"], 1);
    assert_eq!(proposed[0]["reason"], "It fits the request.");
    assert_eq!(proposed[0]["status"], "proposed");
    assert_eq!(proposed[0]["title"]["title"], "Matrix");
    assert_eq!(proposed[0]["title"]["tmdbId"], MATRIX);
    assert_eq!(proposed[0]["title"]["library"]["status"], "absent");

    let kept = detail(&app, &token, &conversation).await;
    assert_eq!(kept["title"], "Un film de science-fiction culte");
    assert_eq!(kept["provider"], "claude");
    let messages = kept["messages"].as_array().expect("messages");
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0]["role"], "user");
    assert_eq!(messages[0]["text"], "Un film de science-fiction culte");
    assert_eq!(messages[1]["role"], "assistant");
    assert_eq!(messages[1]["status"], "complete");
    assert_eq!(messages[1]["text"], "Je cherche. Voilà.");
    let calls = app.tool_calls(&messages[1]["id"]).await;
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[1]["name"], "propose_titles");
    assert_eq!(messages[1]["proposals"][0]["title"]["title"], "Matrix");

    let history = app.get("/api/v1/conversations", &token).await;
    assert_eq!(history.status, StatusCode::OK, "{}", history.text);
    assert_eq!(history.body["items"][0]["id"], conversation.as_str());
    assert_eq!(
        history.body["items"][0]["proposals"],
        json!({ "count": 1, "added": 0, "titles": ["Matrix"] })
    );

    let status = app.get("/api/v1/server/status", &token).await;
    assert_eq!(status.body["limits"]["messagesToday"], 1);
}

#[tokio::test]
async fn titles_are_found_by_criteria() {
    let (app, token) = ready(vec![
        // An anime of the nineties, science fiction, film or series.
        tool(
            tools::SEARCH_TITLES,
            json!({
                "mode": "discover",
                "media_type": "any",
                "genres": ["science fiction"],
                "anime_only": true,
                "year_from": 1990,
                "year_to": 1999,
            }),
        ),
        propose_found(5),
        tool(
            tools::SEARCH_TITLES,
            json!({ "mode": "discover", "genres": ["Western"] }),
        ),
        tool(
            tools::SEARCH_TITLES,
            json!({ "mode": "similar", "similar_to": { "media_type": "movie", "tmdb_id": MATRIX } }),
        ),
        tool(
            tools::GET_TITLE,
            json!({ "media_type": "movie", "tmdb_id": MATRIX }),
        ),
        tool(
            tools::CHECK_LIBRARY,
            json!({ "titles": [{ "media_type": "movie", "tmdb_id": devfakes::SEEDED_MOVIE }] }),
        ),
        tool(tools::SEARCH_TITLES, json!({ "mode": "search" })),
        tool("add_title", json!({})),
    ])
    .await;
    let conversation = new_conversation(&app, &token).await;

    say(&app, &token, &conversation, "un anime de SF des années 90").await;

    let answer = answer(&app, &token, &conversation).await;
    let proposals = answer["proposals"].as_array().expect("proposals");
    assert_eq!(proposals.len(), 1, "{proposals:?}");
    assert_eq!(proposals[0]["title"]["title"], "Cowboy Bebop");
    assert_eq!(proposals[0]["title"]["isAnime"], true);

    let calls = app.tool_calls(&answer["id"]).await;
    let outcome = |index: usize| {
        (
            calls[index]["ok"].as_bool(),
            calls[index]["summary"].as_str().unwrap_or(""),
        )
    };
    assert_eq!(outcome(0), (Some(true), "1 titre"));
    let (ok, unknown_genre) = outcome(2);
    assert_eq!(ok, Some(false));
    assert!(
        unknown_genre.contains("unknown genre \"Western\""),
        "{unknown_genre}"
    );
    assert!(unknown_genre.contains("Science-Fiction"), "{unknown_genre}");
    let (ok, similar) = outcome(3);
    assert_eq!(ok, Some(true), "{similar}");
    assert_ne!(similar, "0 titre");
    assert_eq!(outcome(4), (Some(true), "Matrix"));
    assert_eq!(outcome(5), (Some(true), "1 titre"));
    assert_eq!(outcome(6).0, Some(false));
    // No tool adds a title, whatever its name.
    assert_eq!(outcome(7), (Some(false), "Unknown tool \"add_title\"."));
    assert!(app.fakes.radarr.posted().is_empty());
}

#[tokio::test]
async fn six_proposals_are_refused() {
    let (app, token) = ready(vec![discover(), propose_found(6)]).await;
    let conversation = new_conversation(&app, &token).await;

    let turn = say(&app, &token, &conversation, "tout").await;
    assert!(!names(&events(&turn)).contains(&"proposals"), "{}", turn.text);

    let answer = answer(&app, &token, &conversation).await;
    let calls = app.tool_calls(&answer["id"]).await;
    assert_eq!(calls[0]["ok"], true);
    assert_eq!(calls[1]["ok"], false);
    let refusal = calls[1]["summary"].as_str().expect("summary");
    assert!(refusal.starts_with("At most 5 proposals"), "{refusal}");
    assert_eq!(answer["proposals"], json!([]));
}

#[tokio::test]
async fn a_title_no_tool_returned_cannot_be_proposed() {
    let (app, token) = ready(vec![
        search("matrix"),
        propose(&[("movie", INCEPTION)]),
        propose(&[("movie", MATRIX), ("movie", MATRIX)]),
    ])
    .await;
    let conversation = new_conversation(&app, &token).await;

    say(&app, &token, &conversation, "matrix").await;

    let answer = answer(&app, &token, &conversation).await;
    let calls = app.tool_calls(&answer["id"]).await;
    assert_eq!(calls[1]["ok"], false);
    let unseen = calls[1]["summary"].as_str().expect("summary");
    assert!(unseen.contains("was not returned by a tool"), "{unseen}");
    assert_eq!(calls[2]["ok"], false);
    let twice = calls[2]["summary"].as_str().expect("summary");
    assert!(twice.contains("listed twice"), "{twice}");
    assert_eq!(answer["proposals"], json!([]));
}

#[tokio::test]
async fn a_second_list_replaces_the_first() {
    let (app, token) = ready(vec![
        search("matrix"),
        search("inception"),
        propose(&[("movie", MATRIX)]),
        propose(&[("movie", INCEPTION)]),
    ])
    .await;
    let conversation = new_conversation(&app, &token).await;

    say(&app, &token, &conversation, "deux films").await;

    let answer = answer(&app, &token, &conversation).await;
    let proposals = answer["proposals"].as_array().expect("proposals");
    assert_eq!(proposals.len(), 1);
    assert_eq!(proposals[0]["title"]["tmdbId"], INCEPTION);
}

#[tokio::test]
async fn two_confirmations_sent_together_add_once() {
    let (app, token) = ready(vec![search("matrix"), propose_found(1)]).await;
    let (conversation, proposal) = matrix_proposed(&app, &token).await;

    let (first, second) = tokio::join!(confirm(&app, &token, &proposal), confirm(&app, &token, &proposal));
    let mut statuses = [first.status, second.status];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::CONFLICT]);
    let done = if first.status == StatusCode::OK {
        &first
    } else {
        &second
    };
    assert_eq!(done.body["proposal"]["status"], "added");
    assert_eq!(done.body["addition"]["service"], "radarr");
    assert_eq!(app.fakes.radarr.posted().len(), 1);
    assert!(app.fakes.radarr.holds(MATRIX));

    let again = confirm(&app, &token, &proposal).await;
    assert_eq!(again.status, StatusCode::CONFLICT);
    assert_eq!(again.body["error"]["code"], "proposal_not_open");
    assert_eq!(app.fakes.radarr.posted().len(), 1);

    let journal = app.get("/api/v1/library/additions", &token).await;
    assert_eq!(journal.body["items"].as_array().map(Vec::len), Some(1));
    let history = app.get("/api/v1/conversations", &token).await;
    assert_eq!(history.body["items"][0]["proposals"]["added"], 1);

    // The conversation goes; what was added stays in the journal.
    let deleted = app
        .call(
            Method::DELETE,
            &format!("/api/v1/conversations/{conversation}"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.text);
    let gone = app
        .get(&format!("/api/v1/conversations/{conversation}"), &token)
        .await;
    assert_eq!(gone.status, StatusCode::NOT_FOUND);
    let journal = app.get("/api/v1/library/additions", &token).await;
    assert_eq!(journal.body["items"].as_array().map(Vec::len), Some(1));
}

#[tokio::test]
async fn a_confirmation_goes_to_its_end_when_the_phone_stops_waiting() {
    let (app, token) = ready(vec![search("matrix"), propose_found(1)]).await;
    let (conversation, proposal) = matrix_proposed(&app, &token).await;
    app.fakes
        .radarr
        .answer_additions_after(Duration::from_millis(400));

    // The phone hangs up before Radarr has answered.
    let waited = tokio::time::timeout(Duration::from_millis(100), confirm(&app, &token, &proposal)).await;
    assert!(waited.is_err(), "the confirmation was answered at once");

    // The addition is made all the same, written in the journal, and the proposal is
    // not left taken.
    let mut status = Value::Null;
    for _ in 0..200 {
        status = answer(&app, &token, &conversation).await["proposals"][0]["status"].clone();
        if status == "added" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(status, "added");
    assert_eq!(app.fakes.radarr.posted().len(), 1);
    let journal = app.get("/api/v1/library/additions", &token).await;
    assert_eq!(journal.body["items"].as_array().map(Vec::len), Some(1));
}

#[tokio::test]
async fn a_dismissed_or_expired_proposal_cannot_be_confirmed() {
    let (app, token) = ready(vec![discover(), propose_found(2)]).await;
    let conversation = new_conversation(&app, &token).await;
    say(&app, &token, &conversation, "deux titres").await;
    let answer = answer(&app, &token, &conversation).await;
    let dismissed = answer["proposals"][0]["id"].as_str().expect("id");
    let expired = answer["proposals"][1]["id"].as_str().expect("id");

    let set_aside = app
        .call(
            Method::POST,
            &format!("/api/v1/proposals/{dismissed}/dismiss"),
            Some(&token),
            None,
        )
        .await;
    assert_eq!(set_aside.status, StatusCode::OK, "{}", set_aside.text);
    assert_eq!(set_aside.body["status"], "dismissed");
    let refused = confirm(&app, &token, dismissed).await;
    assert_eq!(refused.status, StatusCode::CONFLICT);
    assert_eq!(refused.body["error"]["code"], "proposal_not_open");

    proposal::Entity::update_many()
        .col_expr(
            proposal::Column::ExpiresAt,
            Expr::value(Utc::now().naive_utc() - chrono::Duration::hours(1)),
        )
        .filter(proposal::Column::Id.eq(expired))
        .exec(&app.state.db)
        .await
        .expect("expire");
    let seen = app.get(&format!("/api/v1/proposals/{expired}"), &token).await;
    assert_eq!(seen.body["status"], "expired");
    let refused = confirm(&app, &token, expired).await;
    assert_eq!(refused.status, StatusCode::CONFLICT);
    assert_eq!(refused.body["error"]["code"], "proposal_expired");

    assert!(app.fakes.radarr.posted().is_empty());
    assert!(app.fakes.sonarr.posted().is_empty());
    let unknown = confirm(&app, &token, "no-such-proposal").await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_refused_addition_leaves_the_proposal_open() {
    let (app, token) = ready(vec![search("matrix"), propose_found(1)]).await;
    let (_, proposal) = matrix_proposed(&app, &token).await;

    app.fakes.radarr.set_free_space_gb(10);
    let refused = confirm(&app, &token, &proposal).await;
    assert_eq!(
        refused.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        refused.text
    );
    assert_eq!(refused.body["error"]["code"], "not_enough_disk_space");
    let seen = app.get(&format!("/api/v1/proposals/{proposal}"), &token).await;
    assert_eq!(seen.body["status"], "proposed");

    app.fakes.radarr.set_free_space_gb(500);
    let added = confirm(&app, &token, &proposal).await;
    assert_eq!(added.status, StatusCode::OK, "{}", added.text);
    assert_eq!(added.body["proposal"]["title"]["library"]["status"], "wanted");
}

#[tokio::test]
async fn the_daily_limit_refuses_a_message_before_any_turn() {
    let (app, token) = ready(vec![Step::Text("Oui.".into())]).await;
    let limited = app
        .patch(
            "/api/v1/settings/general",
            &token,
            json!({ "dailyMessageLimit": 1 }),
        )
        .await;
    assert_eq!(limited.status, StatusCode::OK, "{}", limited.text);
    let conversation = new_conversation(&app, &token).await;

    let first = say(&app, &token, &conversation, "bonjour").await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let second = say(&app, &token, &conversation, "encore").await;
    assert_eq!(second.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(second.body["error"]["code"], "daily_limit_reached");
    let messages = detail(&app, &token, &conversation).await["messages"].clone();
    assert_eq!(messages.as_array().map(Vec::len), Some(2));
}

#[tokio::test]
async fn two_messages_sent_together_cannot_both_take_the_last_place() {
    let (app, token) = ready(vec![Step::Text("Oui.".into())]).await;
    let limited = app
        .patch(
            "/api/v1/settings/general",
            &token,
            json!({ "dailyMessageLimit": 1 }),
        )
        .await;
    assert_eq!(limited.status, StatusCode::OK, "{}", limited.text);
    let (one, other) = (
        new_conversation(&app, &token).await,
        new_conversation(&app, &token).await,
    );

    let (first, second) = tokio::join!(
        say(&app, &token, &one, "bonjour"),
        say(&app, &token, &other, "bonjour")
    );
    let mut statuses = [first.status, second.status];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::OK, StatusCode::TOO_MANY_REQUESTS]);
}

/// A provider whose program falls over in the middle of a turn.
struct Panics;

#[async_trait::async_trait]
impl AgentBackend for Panics {
    fn id(&self) -> ProviderId {
        ProviderId::Claude
    }

    async fn default_model(&self) -> String {
        "panics".into()
    }

    async fn status(&self) -> BackendStatus {
        BackendStatus {
            installed: true,
            connected: true,
            mode: ProviderMode::Subscription,
        }
    }

    async fn run_turn(&self, _input: TurnInput, _events: tokio::sync::mpsc::UnboundedSender<AgentEvent>) {
        panic!("the provider fell over (expected by the test)");
    }
}

#[tokio::test]
async fn a_turn_that_panics_frees_its_conversation() {
    let (app, token) = ready(vec![]).await;
    app.state.agent.register(Arc::new(Panics));
    let conversation = new_conversation(&app, &token).await;

    // The turn fails at once, not at the end of its time limit.
    let started = std::time::Instant::now();
    let first = events(&say(&app, &token, &conversation, "bonjour").await);
    assert!(started.elapsed() < Duration::from_secs(10));
    let (name, data) = first.last().expect("an event");
    assert_eq!(name, "message.failed");
    assert_eq!(data["code"], "provider_unavailable");
    // Not "a turn is in progress": the conversation takes another message.
    let second = say(&app, &token, &conversation, "encore").await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.text);
}

#[tokio::test]
async fn one_turn_at_a_time_in_a_conversation() {
    // The first turn lasts long enough for the second message to find it under way,
    // on a slow database too: at 400 ms it was sometimes over by then.
    let (app, token) = ready(vec![Step::Wait { ms: 3_000 }, Step::Text("Oui.".into())]).await;
    let conversation = new_conversation(&app, &token).await;

    let (first, second) = tokio::join!(say(&app, &token, &conversation, "un"), async {
        turn_under_way(&app, &token, &conversation).await;
        say(&app, &token, &conversation, "deux").await
    });
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    assert_eq!(second.status, StatusCode::CONFLICT);
    assert_eq!(second.body["error"]["code"], "turn_in_progress");

    // Once the first turn is over, the conversation takes a message again.
    let third = say(&app, &token, &conversation, "trois").await;
    assert_eq!(third.status, StatusCode::OK, "{}", third.text);
}

#[tokio::test]
async fn a_turn_can_be_cancelled() {
    let (app, token) = ready(vec![
        Step::Text("Début. ".into()),
        Step::Wait { ms: 10_000 },
        Step::Text("Fin.".into()),
    ])
    .await;
    let conversation = new_conversation(&app, &token).await;

    let (turn, cancelled) = tokio::join!(say(&app, &token, &conversation, "long"), async {
        turn_under_way(&app, &token, &conversation).await;
        app.call(
            Method::POST,
            &format!("/api/v1/conversations/{conversation}/cancel"),
            Some(&token),
            None,
        )
        .await
    });
    assert_eq!(cancelled.status, StatusCode::NO_CONTENT);
    let events = events(&turn);
    let (last, data) = events.last().expect("events");
    assert_eq!(last, "message.failed");
    assert_eq!(data["code"], "turn_cancelled");

    let answer = answer(&app, &token, &conversation).await;
    assert_eq!(answer["status"], "cancelled");
    assert_eq!(answer["errorCode"], "turn_cancelled");
    assert_eq!(answer["text"], "Début. ");
}

#[tokio::test]
async fn a_provider_that_fails_is_reported() {
    let (app, token) = ready(vec![
        Step::Text("Je ".into()),
        Step::Fail {
            code: AgentErrorCode::ProviderRateLimited,
        },
    ])
    .await;
    let conversation = new_conversation(&app, &token).await;

    let turn = say(&app, &token, &conversation, "bonjour").await;
    let events = events(&turn);
    let (last, data) = events.last().expect("events");
    assert_eq!(last, "message.failed");
    assert_eq!(
        *data,
        json!({ "code": "provider_rate_limited", "retryable": true })
    );
    let answer = answer(&app, &token, &conversation).await;
    assert_eq!(answer["status"], "error");
    assert_eq!(answer["errorCode"], "provider_rate_limited");
}

#[tokio::test]
async fn without_a_provider_no_conversation_starts() {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;

    let created = app
        .call(Method::POST, "/api/v1/conversations", Some(&token), None)
        .await;
    assert_eq!(created.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(created.body["error"]["code"], "setting_missing");
    let empty = app.get("/api/v1/conversations", &token).await;
    assert_eq!(empty.body["items"], json!([]));
}

#[tokio::test]
async fn messages_are_checked() {
    let (app, token) = ready(vec![Step::Text("Oui.".into())]).await;
    let conversation = new_conversation(&app, &token).await;

    let empty = say(&app, &token, &conversation, "   ").await;
    assert_eq!(empty.status, StatusCode::BAD_REQUEST);
    assert_eq!(empty.body["error"]["code"], "validation_failed");
    let unknown = say(&app, &token, "no-such-conversation", "bonjour").await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
    let wrong_provider = app
        .post("/api/v1/conversations", &token, json!({ "provider": "openai" }))
        .await;
    assert_eq!(wrong_provider.status, StatusCode::UNPROCESSABLE_ENTITY);
}

async fn tools_call(app: &TestApp, from: &str, token: Option<&str>, body: Value) -> (StatusCode, Value) {
    let address: SocketAddr = from.parse().expect("address");
    let mut request = Request::builder()
        .method(Method::POST)
        .uri(tools::mcp::PATH)
        .header("content-type", "application/json")
        .extension(ConnectInfo(address));
    if let Some(token) = token {
        request = request.header("authorization", format!("Bearer {token}"));
    }
    let response = tools::mcp::router(app.state.tools.clone())
        .oneshot(request.body(Body::from(body.to_string())).expect("request"))
        .await
        .expect("response");
    let status = response.status();
    let bytes = response.into_body().collect().await.expect("body").to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[tokio::test]
async fn the_tools_server_wants_a_local_caller_and_a_turn_in_progress() {
    let (app, _) = ready(vec![]).await;
    let list = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" });
    let local = "127.0.0.1:40000";

    let (status, _) = tools_call(&app, local, None, list.clone()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = tools_call(&app, local, Some("not-a-turn"), list.clone()).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let turn = app.state.tools.open_turn(Turn {
        conversation_id: "conversation".into(),
        profile_id: askarr::profiles::OWNER_PROFILE_ID.into(),
        message_id: "message".into(),
        language: Language::Fr,
        interview: false,
        people: Vec::new(),
        events: Box::new(|_| {}),
    });
    let (status, _) = tools_call(&app, "192.168.1.20:40000", Some(&turn), list.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, body) = tools_call(&app, local, Some(&turn), list.clone()).await;
    assert_eq!(status, StatusCode::OK);
    let listed: Vec<&str> = body["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    assert_eq!(
        listed,
        [
            "search_titles",
            "get_title",
            "get_season",
            "check_library",
            "get_taste_profile",
            "get_watch_history",
            "get_followed_reviews",
            "propose_titles"
        ]
    );
    assert_eq!(body["result"]["tools"][0]["inputSchema"]["type"], "object");
    let (status, body) = tools_call(
        &app,
        local,
        Some(&turn),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["result"]["serverInfo"]["name"], "askarr");

    // The token dies with the turn.
    app.state.tools.close_turn(&turn);
    let (status, _) = tools_call(&app, local, Some(&turn), list).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

/// Runs one tool for a conversation of its own and gives back what the model reads.
async fn run_tool(app: &TestApp, token: &str, name: &str, input: Value) -> (bool, Value) {
    let conversation = app.post("/api/v1/conversations", token, json!({})).await;
    assert_eq!(conversation.status, StatusCode::CREATED, "{}", conversation.text);
    let turn = app.state.tools.open_turn(Turn {
        conversation_id: conversation.body["id"].as_str().expect("id").to_owned(),
        profile_id: askarr::profiles::OWNER_PROFILE_ID.into(),
        message_id: "message".into(),
        language: Language::Fr,
        interview: false,
        people: Vec::new(),
        events: Box::new(|_| {}),
    });
    let output = app.state.tools.call(&turn, name, input).await.expect("turn");
    app.state.tools.close_turn(&turn);
    let read = serde_json::from_str(&output.text).unwrap_or(Value::String(output.text));
    (output.ok, read)
}

async fn rate(app: &TestApp, token: &str, media_type: &str, tmdb_id: i32, body: Value) {
    let written = app
        .call(
            Method::PUT,
            &format!("/api/v1/titles/{media_type}/{tmdb_id}/fiche"),
            Some(token),
            Some(body),
        )
        .await;
    assert_eq!(written.status, StatusCode::OK, "{}", written.text);
}

#[tokio::test]
async fn the_agent_reads_the_ratings_and_what_was_watched() {
    let (app, token) = ready(vec![]).await;

    let (ok, empty) = run_tool(&app, &token, tools::GET_TASTE_PROFILE, json!({})).await;
    assert!(ok, "{empty}");
    assert_eq!(empty["rated"], 0);
    assert!(empty["note"].is_string());

    // Two science-fiction films liked, one disliked comedy, and a title only reviewed.
    rate(
        &app,
        &token,
        "movie",
        MATRIX,
        json!({ "rating": 9, "review": "Une claque." }),
    )
    .await;
    rate(
        &app,
        &token,
        "movie",
        INCEPTION,
        json!({ "rating": 8, "watchedAt": "2026-11-20T21:00:00Z" }),
    )
    .await;
    rate(&app, &token, "movie", 496_243, json!({ "rating": 2 })).await;
    rate(&app, &token, "tv", 30_991, json!({ "review": "À finir." })).await;

    let (ok, taste) = run_tool(&app, &token, tools::GET_TASTE_PROFILE, json!({})).await;
    assert!(ok, "{taste}");
    assert_eq!(taste["records"], 4);
    assert_eq!(taste["rated"], 3);
    assert_eq!(taste["average_rating"], 6.3);
    let liked: Vec<&str> = taste["liked_genres"]
        .as_array()
        .expect("genres")
        .iter()
        .filter_map(|genre| genre["genre"].as_str())
        .collect();
    assert_eq!(liked, ["Action", "Science-Fiction"]);
    assert_eq!(taste["top_rated"][0]["title"], "Matrix");
    assert_eq!(taste["top_rated"][0]["my_rating"], 9);
    assert_eq!(taste["top_rated"][0]["my_review"], "Une claque.");
    assert_eq!(taste["lowest_rated"][0]["title"], "Parasite");

    // The history: the most recent first, with the day and the rating.
    let (ok, history) = run_tool(
        &app,
        &token,
        tools::GET_WATCH_HISTORY,
        json!({ "media_type": "movie" }),
    )
    .await;
    assert!(ok, "{history}");
    let titles = history["titles"].as_array().expect("titles");
    assert_eq!(titles.len(), 3);
    let inception = titles
        .iter()
        .find(|title| title["tmdb_id"] == INCEPTION)
        .expect("Inception");
    assert_eq!(inception["date"], "2026-11-20");
    assert_eq!(inception["my_rating"], 8);
    assert_eq!(inception["watch"], "watched");
    let (_, one) = run_tool(&app, &token, tools::GET_WATCH_HISTORY, json!({ "limit": 1 })).await;
    assert_eq!(one["titles"].as_array().map(Vec::len), Some(1));
    let (_, later) = run_tool(
        &app,
        &token,
        tools::GET_WATCH_HISTORY,
        json!({ "since": "2099-01-01" }),
    )
    .await;
    assert_eq!(later["titles"], json!([]));
    for refused in [
        json!({ "limit": 0 }),
        json!({ "limit": 51 }),
        json!({ "since": "hier" }),
    ] {
        let (ok, message) = run_tool(&app, &token, tools::GET_WATCH_HISTORY, refused.clone()).await;
        assert!(!ok, "{refused}: {message}");
    }

    // A search says what was watched and rated, so that the model can leave it out.
    let (ok, found) = run_tool(
        &app,
        &token,
        tools::SEARCH_TITLES,
        json!({ "mode": "search", "query": "matrix" }),
    )
    .await;
    assert!(ok, "{found}");
    assert_eq!(found["results"][0]["watch"], "watched");
    assert_eq!(found["results"][0]["my_rating"], 9);
    let (_, unseen) = run_tool(
        &app,
        &token,
        tools::SEARCH_TITLES,
        json!({ "mode": "search", "query": "chihiro" }),
    )
    .await;
    assert_eq!(unseen["results"][0]["watch"], Value::Null);

    let (ok, detail) = run_tool(
        &app,
        &token,
        tools::GET_TITLE,
        json!({ "media_type": "movie", "tmdb_id": MATRIX }),
    )
    .await;
    assert!(ok, "{detail}");
    assert_eq!(detail["my_review"], "Une claque.");
    assert_eq!(detail["my_rating"], 9);
}

/// The agent side must have no way to add a title: its modules never name the library
/// itself, only its reading side, and never the proof of a tap of the user
/// (docs/conception/07-securite.md, test 5).
#[test]
fn the_agent_modules_cannot_reach_the_addition() {
    fn sources(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("source directory").flatten() {
            let path = entry.path();
            if path.is_dir() {
                sources(&path, found);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                found.push(path);
            }
        }
    }
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    for module in ["agent", "tools"] {
        sources(&src.join(module), &mut files);
    }
    files.push(src.join("proposals.rs"));
    assert!(files.len() >= 5, "{files:?}");
    for file in files {
        let code = std::fs::read_to_string(&file).expect("source file");
        assert!(
            !code.contains("UserAction"),
            "{} names UserAction",
            file.display()
        );
        // `LibraryReader`, `LibraryState` and `LibraryStatus` are fine; `Library` alone is not.
        for (at, _) in code.match_indices("Library") {
            let next = code[at + "Library".len()..].chars().next();
            assert!(
                next.is_some_and(char::is_alphabetic),
                "{} names the library itself",
                file.display()
            );
        }
    }

    // And the proof of a tap is only made by the HTTP routes.
    let mut all = Vec::new();
    sources(&src, &mut all);
    for file in all {
        let code = std::fs::read_to_string(&file).expect("source file");
        if code.contains("UserAction::tap(") {
            assert!(
                file.starts_with(src.join("http")),
                "{} creates a UserAction outside the HTTP routes",
                file.display()
            );
        }
    }
}
