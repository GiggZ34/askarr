//! Fake OpenRouter: the exchange that ends a sign-in, a list of models, and a "model"
//! that searches for the message, proposes what it finds and says so.
//!
//! It answers in the shapes of OpenRouter's documentation: errors as `{"error": {…}}`,
//! answers as lines of `data:` ending with `[DONE]`, with a comment line first and the
//! arguments of a tool call cut in pieces.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use axum::{
    Json, Router,
    extract::{RawQuery, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde_json::{Value, json};

use crate::tools;

/// The key the sign-in gives, and the only one the fake model accepts.
pub const KEY: &str = "sk-or-v1-dev";
/// The code to bring back to end a sign-in.
pub const SIGN_IN_CODE: &str = "ASKARR-DEV";
/// Titles proposed out of what a search found.
const PROPOSED: usize = 3;

#[derive(Debug, Default)]
struct FakeState {
    /// Bodies of the requests to the model, as received.
    requests: Vec<Value>,
    /// Bodies of the sign-in exchanges, as received.
    exchanges: Vec<Value>,
    /// Queries of the requests for the list of models.
    catalogue_queries: Vec<String>,
    /// The model answers every request with this status.
    fail_with: Option<u16>,
    /// The model breaks down in the middle of its answers.
    break_answers: bool,
}

/// Handle on the fake OpenRouter. The tests use it to change how it answers and to
/// read what it received.
#[derive(Debug, Clone, Default)]
pub struct OpenRouterFake(Arc<Mutex<FakeState>>);

impl OpenRouterFake {
    fn state(&self) -> MutexGuard<'_, FakeState> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn requests(&self) -> Vec<Value> {
        self.state().requests.clone()
    }

    pub fn exchanges(&self) -> Vec<Value> {
        self.state().exchanges.clone()
    }

    pub fn catalogue_queries(&self) -> Vec<String> {
        self.state().catalogue_queries.clone()
    }

    /// From now on the model answers with this HTTP status. `None` mends it.
    pub fn fail_with(&self, status: Option<u16>) {
        self.state().fail_with = status;
    }

    /// From now on the model breaks down in the middle of its answers.
    pub fn break_answers(&self) {
        self.state().break_answers = true;
    }
}

pub(super) fn router(fake: OpenRouterFake) -> Router {
    Router::new()
        .route("/auth/keys", post(exchange))
        .route("/models", get(models))
        .route("/chat/completions", post(complete))
        .with_state(fake)
}

fn error(status: u16, message: &str) -> Response {
    (
        StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
        Json(json!({ "error": { "code": status, "message": message } })),
    )
        .into_response()
}

async fn exchange(State(fake): State<OpenRouterFake>, Json(body): Json<Value>) -> Response {
    fake.state().exchanges.push(body.clone());
    let proven = body["code_verifier"].as_str().is_some_and(|v| !v.is_empty())
        && body["code_challenge_method"] == "S256";
    if body["code"] != SIGN_IN_CODE || !proven {
        return error(400, "Invalid request parameters");
    }
    Json(json!({ "key": KEY, "user_id": "user_dev" })).into_response()
}

async fn models(State(fake): State<OpenRouterFake>, RawQuery(query): RawQuery) -> Response {
    fake.state().catalogue_queries.push(query.unwrap_or_default());
    let model = |id: &str, name: &str, prompt: &str, completion: &str| {
        json!({
            "id": id,
            "name": name,
            "description": "A description in English, which the app does not show.",
            "context_length": 200_000,
            "pricing": { "prompt": prompt, "completion": completion, "request": "0", "image": "0" },
            "supported_parameters": ["tools", "tool_choice", "max_tokens", "temperature"],
        })
    };
    Json(json!({ "data": [
        model("google/gemini-3-flash", "Google: Gemini 3 Flash", "0.0000003", "0.0000025"),
        model("anthropic/claude-sonnet-5.5", "Anthropic: Claude Sonnet 5.5", "0.000003", "0.000015"),
        model("openai/gpt-6.2-sol", "OpenAI: GPT-6.2-Sol", "0.00000125", "0.00001"),
        model("mistralai/mistral-medium-4", "Mistral: Mistral Medium 4", "0.0000004", "0.000002"),
        model("deepseek/deepseek-v4:free", "DeepSeek: DeepSeek V4 (free)", "0", "0"),
        // Its price depends on where the request is routed.
        model("openrouter/auto", "Auto Router", "-1", "-1"),
        // Too long a name for a conversation to keep: Askarr leaves it out.
        model(
            "a-very-long-organisation-name/a-model-with-a-name-that-does-not-fit-anywhere:free",
            "Too long",
            "0",
            "0",
        ),
    ] }))
    .into_response()
}

/// One line of an answer.
fn data(event: &Value) -> String {
    format!("data: {event}\n\n")
}

fn chunk(delta: Value, finish_reason: Option<&str>) -> Value {
    json!({
        "id": "gen-dev",
        "object": "chat.completion.chunk",
        "model": "dev",
        "choices": [{ "index": 0, "delta": delta, "finish_reason": finish_reason }],
    })
}

/// Cuts a text in two, on a character boundary.
fn halves(text: &str) -> (&str, &str) {
    let middle = text
        .char_indices()
        .nth(text.chars().count() / 2)
        .map_or(0, |(at, _)| at);
    text.split_at(middle)
}

/// A whole answer: a comment, the text in two pieces, the tool call with its arguments
/// in two pieces, then what the request consumed.
fn answer(text: &str, call: Option<(&str, Value)>) -> String {
    let mut lines = String::from(": OPENROUTER PROCESSING\n\n");
    let (start, end) = halves(text);
    for piece in [start, end] {
        if !piece.is_empty() {
            lines.push_str(&data(&chunk(
                json!({ "role": "assistant", "content": piece }),
                None,
            )));
        }
    }
    let finish_reason = if call.is_some() { "tool_calls" } else { "stop" };
    if let Some((name, arguments)) = call {
        let arguments = arguments.to_string();
        let (start, end) = halves(&arguments);
        lines.push_str(&data(&chunk(
            json!({ "tool_calls": [{
                "index": 0, "id": format!("call_{name}"), "type": "function",
                "function": { "name": name, "arguments": start },
            }] }),
            None,
        )));
        lines.push_str(&data(&chunk(
            json!({ "tool_calls": [{ "index": 0, "function": { "arguments": end } }] }),
            None,
        )));
    }
    lines.push_str(&data(&chunk(json!({ "content": "" }), Some(finish_reason))));
    let mut last = chunk(json!({ "content": "" }), Some(finish_reason));
    last["usage"] = json!({ "prompt_tokens": 100, "completion_tokens": 20, "cost": 0.0001 });
    lines.push_str(&data(&last));
    lines.push_str("data: [DONE]\n\n");
    lines
}

fn stream(lines: String) -> Response {
    ([(header::CONTENT_TYPE, "text/event-stream")], lines).into_response()
}

/// What the person asked, without the date and the language Askarr puts in front.
fn question(message: &Value) -> String {
    let content = message["content"].as_str().unwrap_or_default();
    content
        .rsplit("\n\n")
        .next()
        .unwrap_or(content)
        .chars()
        .take(80)
        .collect()
}

async fn complete(
    State(fake): State<OpenRouterFake>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let authorized = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value == format!("Bearer {KEY}"));
    let (fail_with, break_answers) = {
        let mut state = fake.state();
        state.requests.push(body.clone());
        (state.fail_with, state.break_answers)
    };
    if !authorized {
        return error(401, "No auth credentials found");
    }
    if let Some(status) = fail_with {
        return error(status, "The scenario says the model fails");
    }
    if break_answers {
        let mut broken = chunk(json!({ "content": "" }), Some("error"));
        broken["error"] = json!({ "code": 502, "message": "Provider disconnected unexpectedly" });
        return stream(format!(
            "{}{}",
            data(&chunk(
                json!({ "role": "assistant", "content": "Je cherche" }),
                None
            )),
            data(&broken)
        ));
    }

    let messages = body["messages"].as_array().cloned().unwrap_or_default();
    let last = messages.last().cloned().unwrap_or(Value::Null);
    // Results of tools since the person last spoke.
    let results = messages
        .iter()
        .rev()
        .take_while(|message| message["role"] != "user")
        .filter(|message| message["role"] == "tool")
        .count();
    if last["role"] != "tool" {
        let search = json!({ "mode": "search", "query": question(&last) });
        return stream(answer(
            "Je regarde ce qui correspond à votre demande.",
            Some((tools::SEARCH_TITLES, search)),
        ));
    }
    if results == 1 {
        let found: Value =
            serde_json::from_str(last["content"].as_str().unwrap_or_default()).unwrap_or(Value::Null);
        let proposals: Vec<Value> = found["results"]
            .as_array()
            .into_iter()
            .flatten()
            .take(PROPOSED)
            .map(|title| {
                json!({
                    "media_type": title["media_type"],
                    "tmdb_id": title["tmdb_id"],
                    "reason": "Proposé par le faux OpenRouter du serveur de développement.",
                })
            })
            .collect();
        if !proposals.is_empty() {
            return stream(answer(
                "",
                Some((tools::PROPOSE_TITLES, json!({ "proposals": proposals }))),
            ));
        }
        return stream(answer("Je n'ai rien trouvé pour cette demande.", None));
    }
    stream(answer(
        "Voici ce que j'ai trouvé. Dites-moi si vous voulez autre chose.",
        None,
    ))
}
