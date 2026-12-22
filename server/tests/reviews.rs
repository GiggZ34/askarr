//! The search in reviews, with a stand-in for the embeddings provider: what is sent to
//! it, what is kept, what is computed again, and what the model is offered.

mod common;

use std::{sync::Arc, time::Duration};

use askarr::{
    agent::fake::{FakeBackend, Scenario, Step},
    config::RagProvider,
    connectors::embeddings::Embedder,
    devfakes,
    reviews_index::ReviewsIndex,
    settings::Language,
    store::entities::review_embedding,
    tools::{self, Turn},
};
use axum::{
    body::Body,
    extract::ConnectInfo,
    http::{Method, Request, StatusCode},
};
use common::{Response, TestApp};
use http_body_util::BodyExt;
use sea_orm::EntityTrait;
use serde_json::{Value, json};
use tower::ServiceExt;
use wiremock::{
    Mock, MockServer, Respond, ResponseTemplate,
    matchers::{header, method, path},
};

/// The stand-in counts these words: two texts are close when they share them.
const WORDS: [&str; 6] = ["réalité", "machines", "esprits", "bains", "chimie", "drogue"];

fn vector(text: &str) -> Vec<f32> {
    let text = text.to_lowercase();
    WORDS
        .iter()
        .map(|word| text.matches(word).count() as f32 + 0.01)
        .collect()
}

/// Answers like Voyage AI and Mistral: one vector per text, with its position.
struct Embeds;

impl Respond for Embeds {
    fn respond(&self, request: &wiremock::Request) -> ResponseTemplate {
        let body: Value = serde_json::from_slice(&request.body).expect("JSON body");
        let data: Vec<Value> = body["input"]
            .as_array()
            .expect("input")
            .iter()
            .enumerate()
            .map(|(index, text)| json!({ "index": index, "embedding": vector(text.as_str().expect("text")) }))
            .collect();
        ResponseTemplate::new(200).set_body_json(json!({ "data": data }))
    }
}

struct Setup {
    app: TestApp,
    token: String,
    provider: MockServer,
}

impl Setup {
    /// The bodies the provider received, in order.
    async fn sent(&self) -> Vec<Value> {
        self.provider
            .received_requests()
            .await
            .expect("requests")
            .iter()
            .map(|request| serde_json::from_slice(&request.body).expect("JSON body"))
            .collect()
    }

    /// How many texts the provider was asked to compute as stored texts.
    async fn documents(&self) -> usize {
        self.sent()
            .await
            .iter()
            .filter(|body| body["input_type"] == "document")
            .map(|body| body["input"].as_array().map_or(0, Vec::len))
            .sum()
    }

    fn index(&self) -> &Arc<ReviewsIndex> {
        self.app.state.reviews.as_ref().expect("the option is enabled")
    }

    async fn write(&self, media_type: &str, tmdb_id: i32, body: Value) -> Response {
        let written = self
            .app
            .call(
                Method::PUT,
                &format!("/api/v1/titles/{media_type}/{tmdb_id}/fiche"),
                Some(&self.token),
                Some(body),
            )
            .await;
        assert_eq!(written.status, StatusCode::OK, "{}", written.text);
        written
    }

    async fn three_reviews(&self) {
        self.write(
            "movie",
            603,
            json!({ "rating": 9, "review": "Une réalité simulée par des machines, vertigineux." }),
        )
        .await;
        self.write(
            "movie",
            129,
            json!({ "rating": 10, "review": "Des esprits et des bains, un conte doux." }),
        )
        .await;
        self.write(
            "tv",
            1396,
            json!({ "rating": 8, "review": "Un professeur de chimie qui plonge dans la drogue." }),
        )
        .await;
        // Rated, without a review: not indexed.
        self.write("tv", 1399, json!({ "rating": 6 })).await;
    }

    async fn option(&self) -> Value {
        let status = self.app.get("/api/v1/server/status", &self.token).await;
        status.body["options"][0].clone()
    }

    /// The names of the tools the model is offered.
    async fn offered(&self) -> Vec<String> {
        let turn = self.app.state.tools.open_turn(Turn {
            conversation_id: "conversation".into(),
            profile_id: askarr::profiles::OWNER_PROFILE_ID.into(),
            message_id: "message".into(),
            language: Language::Fr,
            interview: false,
            people: Vec::new(),
            events: Box::new(|_| {}),
        });
        let address: std::net::SocketAddr = "127.0.0.1:40000".parse().expect("address");
        let request = Request::builder()
            .method(Method::POST)
            .uri(tools::mcp::PATH)
            .header("content-type", "application/json")
            .header("authorization", format!("Bearer {turn}"))
            .extension(ConnectInfo(address))
            .body(Body::from(
                json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }).to_string(),
            ))
            .expect("request");
        let response = tools::mcp::router(self.app.state.tools.clone())
            .oneshot(request)
            .await
            .expect("response");
        let bytes = response.into_body().collect().await.expect("body").to_bytes();
        let body: Value = serde_json::from_slice(&bytes).expect("JSON");
        self.app.state.tools.close_turn(&turn);
        body["result"]["tools"]
            .as_array()
            .expect("tools")
            .iter()
            .filter_map(|tool| tool["name"].as_str().map(str::to_owned))
            .collect()
    }
}

async fn ready_with(provider_name: &str, answers: impl Respond + 'static) -> Setup {
    let provider = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/embeddings"))
        .and(header("authorization", "Bearer rag-key"))
        .respond_with(answers)
        .mount(&provider)
        .await;
    let app = TestApp::with(&[
        ("ASKARR_RAG_ENABLED", "true"),
        ("ASKARR_RAG_PROVIDER", provider_name),
        ("ASKARR_RAG_API_KEY", "rag-key"),
        ("ASKARR_RAG_BASE_URL", &provider.uri()),
    ])
    .await;
    let token = app.pair("Pixel").await;
    devfakes::configure(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
    Setup { app, token, provider }
}

async fn ready() -> Setup {
    ready_with("voyage", Embeds).await
}

#[tokio::test]
async fn reviews_are_found_by_their_meaning() {
    let setup = ready().await;
    setup.three_reviews().await;
    assert_eq!(setup.index().sync().await.expect("sync"), 3);

    // What leaves the server: the title, the year, the genres, the rating, the review.
    let sent = setup.sent().await;
    assert_eq!(sent.len(), 1, "one call for the three reviews");
    assert_eq!(sent[0]["model"], "voyage-4");
    assert_eq!(sent[0]["input_type"], "document");
    let texts: Vec<&str> = sent[0]["input"]
        .as_array()
        .expect("input")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let matrix = texts
        .iter()
        .find(|text| text.starts_with("Matrix (1999)"))
        .expect("Matrix");
    assert!(matrix.contains("Rating: 9/10"), "{matrix}");
    assert!(matrix.contains("Genres: "), "{matrix}");
    assert!(
        matrix.ends_with("Une réalité simulée par des machines, vertigineux."),
        "{matrix}"
    );

    let found = setup
        .index()
        .search(
            askarr::profiles::OWNER_PROFILE_ID,
            "un monde de machines et de réalité virtuelle",
            2,
        )
        .await
        .expect("search");
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].fiche.title.title, "Matrix");
    assert!(found[0].similarity > 0.9, "{}", found[0].similarity);
    assert!(found[0].similarity > found[1].similarity);
    // The question is computed as a question.
    assert_eq!(setup.sent().await.last().expect("call")["input_type"], "query");

    let option = setup.option().await;
    assert_eq!(option["id"], "rag");
    assert_eq!(option["enabled"], true);
    assert_eq!(option["error"], Value::Null);
    assert_eq!(
        option["details"],
        json!({ "provider": "voyage", "model": "voyage-4", "indexedReviews": 3, "pendingReviews": 0 })
    );
}

#[tokio::test]
async fn only_what_changed_is_computed_again() {
    let setup = ready().await;
    setup.three_reviews().await;
    setup.index().sync().await.expect("sync");
    assert_eq!(setup.documents().await, 3);

    // Nothing changed: nothing is sent.
    setup.index().sync().await.expect("sync");
    assert_eq!(setup.documents().await, 3);

    // One review rewritten: one text sent.
    setup
        .write(
            "movie",
            129,
            json!({ "rating": 10, "review": "Des esprits, des bains et une petite fille." }),
        )
        .await;
    assert_eq!(setup.index().sync().await.expect("sync"), 3);
    assert_eq!(setup.documents().await, 4);

    // A review emptied, a record removed: both leave the index, and nothing is sent.
    setup.write("tv", 1396, json!({ "rating": 8 })).await;
    let records = setup.app.get("/api/v1/fiches", &setup.token).await;
    let matrix = records.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|fiche| fiche["title"]["title"] == "Matrix")
        .expect("Matrix")["id"]
        .as_str()
        .expect("id")
        .to_owned();
    let removed = setup
        .app
        .call(
            Method::DELETE,
            &format!("/api/v1/fiches/{matrix}"),
            Some(&setup.token),
            None,
        )
        .await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT);
    assert_eq!(setup.index().sync().await.expect("sync"), 1);
    assert_eq!(setup.documents().await, 4);
    let rows = review_embedding::Entity::find()
        .all(&setup.app.state.db)
        .await
        .expect("rows");
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].provider.as_str(), rows[0].dimensions), ("voyage", 6));

    // Asked from the app: everything is computed again.
    let again = setup
        .app
        .post("/api/v1/rag/reindex", &setup.token, json!({}))
        .await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.text);
    assert_eq!(again.body, json!({ "indexed": 1 }));
    assert_eq!(setup.documents().await, 5);
}

#[tokio::test]
async fn another_model_computes_everything_again() {
    let setup = ready().await;
    setup.three_reviews().await;
    setup.index().sync().await.expect("sync");

    // The same server, started with another model.
    let state = &setup.app.state;
    let embedder = Embedder::new(
        reqwest::Client::new(),
        RagProvider::Voyage,
        "voyage-next".into(),
        "rag-key".into(),
        Some(setup.provider.uri()),
    );
    let index = ReviewsIndex::new(state.db.clone(), state.fiches.clone(), embedder);
    assert_eq!(index.sync().await.expect("sync"), 3);
    assert_eq!(setup.documents().await, 6);
    let rows = review_embedding::Entity::find()
        .all(&state.db)
        .await
        .expect("rows");
    assert!(rows.iter().all(|row| row.model == "voyage-next"), "{rows:?}");
}

#[tokio::test]
async fn a_written_review_is_indexed_without_being_asked() {
    let setup = ready().await;
    let index = setup.index().clone();
    let following = tokio::spawn(async move { index.run().await });
    setup
        .write(
            "movie",
            603,
            json!({ "rating": 9, "review": "Une réalité simulée par des machines." }),
        )
        .await;
    for _ in 0..50 {
        if setup.index().indexed() == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    following.abort();
    assert_eq!(setup.index().indexed(), 1);
}

#[tokio::test]
async fn the_model_is_offered_the_search_and_can_use_it() {
    let setup = ready().await;
    setup.three_reviews().await;
    setup.index().sync().await.expect("sync");
    assert_eq!(
        setup.offered().await,
        [
            "search_titles",
            "get_title",
            "get_season",
            "check_library",
            "get_taste_profile",
            "get_watch_history",
            "get_followed_reviews",
            "search_reviews",
            "propose_titles"
        ]
    );

    setup.app.state.agent.register(Arc::new(FakeBackend::playing(
        setup.app.state.tools.clone(),
        Scenario {
            steps: vec![
                Step::Tool {
                    name: tools::SEARCH_REVIEWS.into(),
                    input: json!({ "query": "des machines et la réalité", "limit": 2 }),
                },
                Step::Tool {
                    name: tools::SEARCH_REVIEWS.into(),
                    input: json!({ "query": "  " }),
                },
            ],
        },
    )));
    let created = setup
        .app
        .post("/api/v1/conversations", &setup.token, json!({}))
        .await;
    let conversation = created.body["id"].as_str().expect("id");
    let turn = setup
        .app
        .post(
            &format!("/api/v1/conversations/{conversation}/messages"),
            &setup.token,
            json!({ "text": "Un film dans le ton de ce que j'ai écrit sur Matrix." }),
        )
        .await;
    assert_eq!(turn.status, StatusCode::OK, "{}", turn.text);
    let finished: Vec<Value> = turn
        .text
        .split("\n\n")
        .filter(|block| block.contains("event: tool.finished"))
        .filter_map(|block| block.lines().find_map(|line| line.strip_prefix("data: ")))
        .map(|data| serde_json::from_str(data).expect("event"))
        .collect();
    assert_eq!(finished.len(), 2, "{}", turn.text);
    assert_eq!(
        (&finished[0]["ok"], &finished[0]["summary"]),
        (&json!(true), &json!("2 avis"))
    );
    // An empty question is refused with a message, and the turn goes on.
    assert_eq!(finished[1]["ok"], false);
}

#[tokio::test]
async fn a_refused_key_shows_in_the_status_and_withdraws_the_tool() {
    let setup = ready_with("voyage", ResponseTemplate::new(401)).await;
    setup.three_reviews().await;
    let failed = setup.index().sync().await.expect_err("the key is refused");
    assert_eq!(failed.code(), "rag_unauthorized");

    let option = setup.option().await;
    assert_eq!(option["enabled"], true);
    assert_eq!(option["error"], "rag_unauthorized");
    assert_eq!(option["details"]["indexedReviews"], 0);
    assert_eq!(option["details"]["pendingReviews"], 3);
    assert!(!setup.offered().await.contains(&"search_reviews".to_owned()));

    let again = setup
        .app
        .post("/api/v1/rag/reindex", &setup.token, json!({}))
        .await;
    assert_eq!(again.status, StatusCode::BAD_GATEWAY, "{}", again.text);
    assert_eq!(again.body["error"]["code"], "rag_unauthorized");
    // The key never shows.
    assert!(!again.text.contains("rag-key"));
}

#[tokio::test]
async fn mistral_is_asked_in_its_own_way() {
    let setup = ready_with("mistral", Embeds).await;
    setup.three_reviews().await;
    assert_eq!(setup.index().sync().await.expect("sync"), 3);
    let sent = setup.sent().await;
    assert_eq!(sent[0]["model"], "mistral-embed");
    // Mistral has no kind of text.
    assert_eq!(sent[0].get("input_type"), None);
    let found = setup
        .index()
        .search(
            askarr::profiles::OWNER_PROFILE_ID,
            "de la chimie et de la drogue",
            1,
        )
        .await
        .expect("search");
    assert_eq!(found[0].fiche.title.title, "Breaking Bad");
}

#[tokio::test]
async fn without_the_option_nothing_is_offered() {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    assert!(app.state.reviews.is_none());
    let status = app.get("/api/v1/server/status", &token).await;
    assert_eq!(status.body["options"][0]["enabled"], false);
    assert_eq!(status.body["options"][0]["details"], json!({}));
    let refused = app.post("/api/v1/rag/reindex", &token, json!({})).await;
    assert_eq!(
        refused.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        refused.text
    );
    assert_eq!(refused.body["error"]["code"], "option_disabled");
}
