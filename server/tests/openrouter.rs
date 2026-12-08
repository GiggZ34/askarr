//! API tests for OpenRouter: the sign-in by a code brought back, the models kept, and
//! turns answered by a fake OpenRouter that speaks as the real one is documented to.

mod common;

use std::sync::Arc;

use askarr::{
    agent::openrouter::OpenRouterBackend,
    connectors,
    devfakes::{self, openrouter},
};
use axum::http::{Method, StatusCode};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use common::{Response, TestApp};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const GEMINI: &str = "google/gemini-3-flash";
const MISTRAL: &str = "mistralai/mistral-medium-4";

struct Setup {
    app: TestApp,
    token: String,
}

impl Setup {
    async fn get(&self, path: &str) -> Response {
        self.app.get(&format!("/api/v1{path}"), &self.token).await
    }

    async fn post(&self, path: &str, body: Value) -> Response {
        self.app.post(&format!("/api/v1{path}"), &self.token, body).await
    }

    async fn patch(&self, body: Value) -> Response {
        self.app
            .patch("/api/v1/settings/openrouter", &self.token, body)
            .await
    }

    async fn status(&self) -> Value {
        self.get("/server/status?refresh=true").await.body["providers"]["openrouter"].clone()
    }

    async fn conversation(&self) -> String {
        let created = self
            .post("/conversations", json!({ "provider": "openrouter" }))
            .await;
        assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
        assert_eq!(created.body["model"], GEMINI);
        created.body["id"].as_str().expect("id").to_owned()
    }

    async fn say(&self, conversation: &str, text: &str) -> Response {
        self.post(
            &format!("/conversations/{conversation}/messages"),
            json!({ "text": text }),
        )
        .await
    }

    /// A new driver, as after a restart of the server: it remembers no conversation.
    fn restart_the_driver(&self) {
        self.app.state.agent.register(Arc::new(OpenRouterBackend::new(
            self.app.state.settings.clone(),
            connectors::http_client().expect("client"),
            &self.app.fakes.openrouter_url,
            self.app.state.tools.clone(),
        )));
    }
}

/// A server with a paired phone, the services set to the fakes, and OpenRouter wired
/// to the fake one but not connected.
async fn ready() -> Setup {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    devfakes::configure(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
    let setup = Setup { app, token };
    setup.restart_the_driver();
    setup
}

/// The same, with a key and a model kept.
async fn connected() -> Setup {
    let setup = ready().await;
    let saved = setup
        .patch(json!({ "apiKey": openrouter::KEY, "models": [GEMINI] }))
        .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
    setup
}

/// The events of a turn, in order, the text put together, and the last event.
fn outcome(turn: &Response) -> (Vec<String>, String, Value) {
    assert_eq!(turn.status, StatusCode::OK, "{}", turn.text);
    let mut names = Vec::new();
    let mut text = String::new();
    let mut last = Value::Null;
    for block in turn.text.split("\n\n") {
        let name = block.lines().find_map(|line| line.strip_prefix("event: "));
        let data = block.lines().find_map(|line| line.strip_prefix("data: "));
        let (Some(name), Some(data)) = (name, data) else {
            continue;
        };
        let data: Value = serde_json::from_str(data).expect("event data");
        if name == "text.delta" {
            text.push_str(data["text"].as_str().unwrap_or_default());
        }
        names.push(name.to_owned());
        last = data;
    }
    (names, text, last)
}

#[tokio::test]
async fn the_owner_signs_in_by_bringing_back_a_code() {
    let setup = ready().await;
    let before = setup.status().await;
    // No program to install; nothing to answer with yet.
    assert_eq!(
        (&before["installed"], &before["connected"]),
        (&json!(true), &json!(false))
    );

    // A code without a sign-in waiting for it is not sent to OpenRouter.
    let early = setup
        .post("/providers/openrouter/login/code", json!({ "code": "ABC" }))
        .await;
    assert_eq!(early.status, StatusCode::CONFLICT, "{}", early.text);
    assert_eq!(early.body["error"]["code"], "login_not_waiting");
    assert!(setup.app.fakes.openrouter.exchanges().is_empty());

    // The page of OpenRouter, and no code to enter there: it will show one.
    let started = setup.post("/providers/openrouter/login", json!({})).await;
    assert_eq!(started.status, StatusCode::OK, "{}", started.text);
    assert_eq!(started.body["status"], "pending");
    assert_eq!(started.body["userCode"], Value::Null);
    assert!(started.body["expiresAt"].is_string());
    let page = started.body["verificationUrl"].as_str().expect("page");
    assert!(
        page.starts_with("https://openrouter.ai/auth?code_challenge="),
        "{page}"
    );
    assert!(
        page.contains("&code_challenge_method=S256&key_label=Askarr"),
        "{page}"
    );
    let challenge = page
        .split_once("code_challenge=")
        .and_then(|(_, rest)| rest.split('&').next())
        .expect("challenge");
    assert_eq!(
        setup.get("/providers/openrouter/login").await.body["status"],
        "pending"
    );

    // A wrong code: the sign-in stays open.
    let wrong = setup
        .post("/providers/openrouter/login/code", json!({ "code": "WRONG" }))
        .await;
    assert_eq!(wrong.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", wrong.text);
    assert_eq!(wrong.body["error"]["code"], "login_code_refused");
    assert_eq!(
        setup.get("/providers/openrouter/login").await.body["status"],
        "pending"
    );

    // The right one, with the secret whose fingerprint went in the page's address.
    let done = setup
        .post(
            "/providers/openrouter/login/code",
            json!({ "code": format!(" {} ", openrouter::SIGN_IN_CODE) }),
        )
        .await;
    assert_eq!(done.status, StatusCode::NO_CONTENT, "{}", done.text);
    let exchange = setup.app.fakes.openrouter.exchanges().pop().expect("exchange");
    assert_eq!(exchange["code"], openrouter::SIGN_IN_CODE);
    let verifier = exchange["code_verifier"].as_str().expect("verifier");
    assert_eq!(
        URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())),
        challenge
    );
    assert_eq!(
        setup.get("/providers/openrouter/login").await.body["status"],
        "none"
    );

    // The key is kept, never shown; a model is still missing.
    let settings = setup.get("/settings").await;
    assert_eq!(settings.body["openrouter"]["apiKey"], json!({ "isSet": true }));
    assert!(!settings.text.contains(openrouter::KEY));
    assert_eq!(setup.status().await["connected"], false);
    let created = setup
        .post("/conversations", json!({ "provider": "openrouter" }))
        .await;
    assert_eq!(
        created.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        created.text
    );

    let kept = setup.patch(json!({ "models": [GEMINI] })).await;
    assert_eq!(kept.body["openrouter"]["defaultModel"], GEMINI);
    let after = setup.status().await;
    assert_eq!(after["connected"], true);
    assert_eq!(after["mode"], "api_key");
    assert_eq!(after["defaultModel"], GEMINI);

    // Signed out: the key is forgotten.
    let out = setup.post("/providers/openrouter/logout", json!({})).await;
    assert_eq!(out.status, StatusCode::NO_CONTENT, "{}", out.text);
    assert_eq!(
        setup.get("/settings").await.body["openrouter"]["apiKey"],
        json!({ "isSet": false })
    );
    assert_eq!(setup.status().await["connected"], false);
}

#[tokio::test]
async fn a_sign_in_can_be_given_up() {
    let setup = ready().await;
    setup.post("/providers/openrouter/login", json!({})).await;
    let cancelled = setup
        .app
        .call(
            Method::DELETE,
            "/api/v1/providers/openrouter/login",
            Some(&setup.token),
            None,
        )
        .await;
    assert_eq!(cancelled.status, StatusCode::NO_CONTENT);
    let late = setup
        .post(
            "/providers/openrouter/login/code",
            json!({ "code": openrouter::SIGN_IN_CODE }),
        )
        .await;
    assert_eq!(late.body["error"]["code"], "login_not_waiting");
}

#[tokio::test]
async fn the_models_kept_are_chosen_in_openrouters_list() {
    let setup = ready().await;
    let catalogue = setup.get("/providers/openrouter/catalogue").await;
    assert_eq!(catalogue.status, StatusCode::OK, "{}", catalogue.text);
    let items = catalogue.body["items"].as_array().expect("items");
    // The model whose name a conversation could not keep is left out.
    let ids: Vec<&str> = items.iter().filter_map(|m| m["id"].as_str()).collect();
    assert_eq!(
        ids,
        [
            GEMINI,
            "anthropic/claude-sonnet-5.5",
            "openai/gpt-6.2-sol",
            MISTRAL,
            "deepseek/deepseek-v4:free",
            "openrouter/auto",
        ]
    );
    // Prices are per million tokens; OpenRouter gives them per token.
    assert_eq!(items[0]["name"], "Google: Gemini 3 Flash");
    assert_eq!(items[0]["inputPricePerMillion"], 0.3);
    assert_eq!(items[0]["outputPricePerMillion"], 2.5);
    assert_eq!(items[0]["description"], Value::Null);
    assert_eq!(items[2]["inputPricePerMillion"], 1.25);
    assert_eq!(items[4]["inputPricePerMillion"], 0.0);
    // The price of the automatic routing is not known in advance.
    assert_eq!(items[5]["inputPricePerMillion"], Value::Null);
    // Only the models that can use tools are asked for, and the list is kept a while.
    setup.get("/providers/openrouter/catalogue").await;
    let queries = setup.app.fakes.openrouter.catalogue_queries();
    assert_eq!(queries.len(), 1);
    assert!(
        queries[0].contains("supported_parameters=tools"),
        "{}",
        queries[0]
    );

    // Nothing kept: nothing offered.
    assert_eq!(
        setup.get("/providers/openrouter/models").await.body["items"],
        json!([])
    );
    let kept = setup
        .patch(json!({
            "models": [MISTRAL, GEMINI, MISTRAL, "someone/unlisted"],
            "defaultModel": GEMINI,
        }))
        .await;
    assert_eq!(kept.status, StatusCode::OK, "{}", kept.text);
    assert_eq!(
        kept.body["openrouter"]["models"],
        json!([MISTRAL, GEMINI, "someone/unlisted"])
    );
    let offered = setup.get("/providers/openrouter/models").await;
    let offered = offered.body["items"].as_array().expect("items");
    assert_eq!(offered.len(), 3);
    assert_eq!(offered[0]["name"], "Mistral: Mistral Medium 4");
    assert_eq!(offered[0]["isDefault"], false);
    assert_eq!(offered[1]["isDefault"], true);
    assert_eq!(offered[1]["outputPricePerMillion"], 2.5);
    // A model OpenRouter no longer lists keeps its bare name.
    assert_eq!(offered[2]["name"], "someone/unlisted");

    // The default leaves the list: the first one kept takes its place.
    let fewer = setup.patch(json!({ "models": [MISTRAL] })).await;
    assert_eq!(fewer.body["openrouter"]["defaultModel"], MISTRAL);
    let none = setup.patch(json!({ "models": [] })).await;
    assert_eq!(none.body["openrouter"]["defaultModel"], Value::Null);

    let too_many: Vec<String> = (0..21).map(|n| format!("maker/model-{n}")).collect();
    for refused in [
        json!({ "models": ["a model"] }),
        json!({ "models": [""] }),
        json!({ "models": too_many }),
        json!({ "models": "google/gemini-3-flash" }),
    ] {
        let answer = setup.patch(refused.clone()).await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST, "{refused}");
    }
}

#[tokio::test]
async fn a_conversation_takes_only_a_model_the_owner_kept() {
    let setup = connected().await;
    // Kept: taken.
    let kept = setup
        .post(
            "/conversations",
            json!({ "provider": "openrouter", "model": GEMINI }),
        )
        .await;
    assert_eq!(kept.status, StatusCode::CREATED, "{}", kept.text);
    // Listed by OpenRouter but not kept, or unknown: refused, whoever asks.
    for model in [MISTRAL, "someone/expensive-model"] {
        let refused = setup
            .post(
                "/conversations",
                json!({ "provider": "openrouter", "model": model }),
            )
            .await;
        assert_eq!(
            refused.status,
            StatusCode::BAD_REQUEST,
            "{model}: {}",
            refused.text
        );
    }
}

#[tokio::test]
async fn a_turn_searches_proposes_and_answers() {
    let setup = connected().await;
    let conversation = setup.conversation().await;

    let (names, text, last) = outcome(&setup.say(&conversation, "matrix").await);
    assert_eq!(
        names.last().map(String::as_str),
        Some("message.completed"),
        "{last}"
    );
    // What the model wrote before and after its tools, as two paragraphs.
    assert_eq!(
        text,
        "Je regarde ce qui correspond à votre demande.\n\nVoici ce que j'ai trouvé. Dites-moi si vous voulez autre chose."
    );
    // Two tools ran, and the app got the proposals.
    assert_eq!(names.iter().filter(|name| *name == "tool.started").count(), 2);
    assert!(names.iter().any(|name| name == "proposals"), "{names:?}");
    // Three requests to the model: their tokens are added up.
    assert_eq!(last["usage"]["inputTokens"], 300, "{last}");
    assert_eq!(last["usage"]["outputTokens"], 60);

    let requests = setup.app.fakes.openrouter.requests();
    assert_eq!(requests.len(), 3);
    let first = &requests[0];
    assert_eq!(first["model"], GEMINI);
    assert_eq!(first["stream"], true);
    let messages = first["messages"].as_array().expect("messages");
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0]["role"], "system");
    assert!(
        messages[0]["content"]
            .as_str()
            .is_some_and(|instructions| instructions.starts_with("You are Askarr"))
    );
    let asked = messages[1]["content"].as_str().expect("message");
    assert!(asked.starts_with("[Today is "), "{asked}");
    assert!(asked.contains("The app is set to French"), "{asked}");
    assert!(asked.ends_with("matrix"), "{asked}");
    // Askarr's tools, in the shape OpenRouter expects.
    let tools: Vec<&str> = first["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .filter_map(|tool| tool["function"]["name"].as_str())
        .collect();
    assert!(
        tools.contains(&"search_titles") && tools.contains(&"propose_titles"),
        "{tools:?}"
    );
    assert_eq!(first["tools"][0]["type"], "function");
    assert!(first["tools"][0]["function"]["parameters"].is_object());

    // The second request carries what the model asked for and what the tool found.
    let messages = requests[1]["messages"].as_array().expect("messages");
    assert_eq!(messages.len(), 4);
    assert_eq!(messages[2]["tool_calls"][0]["function"]["name"], "search_titles");
    let arguments: Value = serde_json::from_str(
        messages[2]["tool_calls"][0]["function"]["arguments"]
            .as_str()
            .expect("arguments"),
    )
    .expect("JSON arguments");
    assert_eq!(arguments, json!({ "mode": "search", "query": "matrix" }));
    assert_eq!(messages[3]["role"], "tool");
    assert_eq!(messages[3]["tool_call_id"], "call_search_titles");
    assert!(
        messages[3]["content"]
            .as_str()
            .is_some_and(|found| found.contains("\"tmdb_id\":603")),
        "{}",
        messages[3]["content"]
    );

    let detail = setup.get(&format!("/conversations/{conversation}")).await;
    assert_eq!(detail.body["messages"][1]["text"], text);
    assert_eq!(
        setup
            .app
            .tool_calls(&detail.body["messages"][1]["id"])
            .await
            .len(),
        2
    );

    // The next turn goes on from what was said: OpenRouter itself remembers nothing.
    let (names, _, _) = outcome(&setup.say(&conversation, "et une série ?").await);
    assert_eq!(names.last().map(String::as_str), Some("message.completed"));
    let requests = setup.app.fakes.openrouter.requests();
    let messages = requests[3]["messages"].as_array().expect("messages");
    let roles: Vec<&str> = messages.iter().filter_map(|m| m["role"].as_str()).collect();
    assert_eq!(
        roles,
        [
            "system",
            "user",
            "assistant",
            "tool",
            "assistant",
            "tool",
            "assistant",
            "user"
        ]
    );
    assert!(
        messages[7]["content"]
            .as_str()
            .is_some_and(|asked| !asked.contains("Earlier in this conversation"))
    );
}

#[tokio::test]
async fn a_conversation_the_server_forgot_goes_on_with_a_recap() {
    let setup = connected().await;
    let conversation = setup.conversation().await;
    outcome(&setup.say(&conversation, "matrix").await);

    setup.restart_the_driver();
    let (names, _, _) = outcome(&setup.say(&conversation, "plus récent ?").await);
    assert_eq!(names.last().map(String::as_str), Some("message.completed"));
    let requests = setup.app.fakes.openrouter.requests();
    let messages = requests[3]["messages"].as_array().expect("messages");
    assert_eq!(messages.len(), 2);
    let asked = messages[1]["content"].as_str().expect("message");
    assert!(asked.contains("Earlier in this conversation"), "{asked}");
    assert!(asked.contains("- Person: matrix"), "{asked}");
    assert!(asked.ends_with("plus récent ?"), "{asked}");
}

#[tokio::test]
async fn what_goes_wrong_at_openrouter_is_told_apart() {
    let setup = connected().await;
    let fake = &setup.app.fakes.openrouter;
    for (status, code, retryable) in [
        (402, "provider_out_of_credit", false),
        (429, "provider_rate_limited", true),
        (403, "provider_refused", false),
        (404, "provider_refused", false),
        (503, "provider_unavailable", true),
    ] {
        fake.fail_with(Some(status));
        let conversation = setup.conversation().await;
        let (names, text, last) = outcome(&setup.say(&conversation, "matrix").await);
        assert_eq!(
            names.last().map(String::as_str),
            Some("message.failed"),
            "{status}"
        );
        assert_eq!(last["code"], code, "{status}");
        assert_eq!(last["retryable"], retryable, "{status}");
        assert_eq!(text, "", "{status}");
    }
    fake.fail_with(None);

    // A model that breaks down after its first words.
    fake.break_answers();
    let conversation = setup.conversation().await;
    let (_, text, last) = outcome(&setup.say(&conversation, "matrix").await);
    assert_eq!(last["code"], "provider_unavailable");
    assert_eq!(text, "Je cherche");

    // A key OpenRouter does not know.
    let other = setup.patch(json!({ "apiKey": "sk-or-v1-revoked" })).await;
    assert_eq!(other.status, StatusCode::OK, "{}", other.text);
    let conversation = setup.conversation().await;
    let (_, _, last) = outcome(&setup.say(&conversation, "matrix").await);
    assert_eq!(last["code"], "provider_not_connected");
}
