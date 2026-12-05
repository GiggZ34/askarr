//! OpenRouter: hundreds of models behind one API, paid by use with a key.
//!
//! Unlike Claude and OpenAI, no agent program runs on the server: Askarr talks to
//! OpenRouter itself. It sends the conversation and the tools, runs the tools the model
//! asks for, and sends their results back, until the model answers without asking for
//! one (docs/conception/03-agent.md, section 3.4).

use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use async_trait::async_trait;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::sync::mpsc;

use super::{
    AgentBackend, AgentErrorCode, AgentEvent, BackendStatus, LoginError, LoginState, ModelChoice, TurnInput,
    Usage, with_context,
};
use crate::{
    settings::{MAX_MODEL_CHARS, OpenRouterSettings, ProviderId, ProviderMode, SettingsStore, secret_names},
    store,
    tools::ToolBox,
};

pub const DEFAULT_BASE_URL: &str = "https://openrouter.ai/api/v1";
/// Where the owner signs in. OpenRouter then shows a code to bring back to the app.
const SIGN_IN_PAGE: &str = "https://openrouter.ai/auth";
/// Name OpenRouter gives to the key it creates at the sign-in.
const KEY_LABEL: &str = "Askarr";
/// How long OpenRouter keeps the code of a sign-in.
const SIGN_IN_MINUTES: i64 = 10;
const MAX_CODE_CHARS: usize = 512;
/// The list of models is asked to OpenRouter at most this often.
const CATALOGUE_TTL: Duration = Duration::from_secs(60 * 60);
const CATALOGUE_TIMEOUT: Duration = Duration::from_secs(20);
const SIGN_IN_TIMEOUT: Duration = Duration::from_secs(20);
/// One request to a model, from the first byte sent to the last one read. The turn
/// itself has a shorter limit; this one only ends a request nobody waits for.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(300);
/// A model that stays silent this long has stopped.
const SILENCE_TIMEOUT: Duration = Duration::from_secs(90);
/// One line of an answer. A tool call with its arguments fits many times over.
const MAX_LINE_BYTES: usize = 1024 * 1024;
/// Tool calls a model may ask for in one go.
const MAX_CALLS_PER_ROUND: usize = 16;
/// What is read of an answer that is an error.
const MAX_ERROR_BYTES: usize = 8 * 1024;
/// What Askarr remembers of each conversation, in turns, and of how many conversations.
/// Beyond, a conversation goes on with the recap Askarr keeps of it.
const KEPT_TURNS: usize = 6;
const KEPT_CONVERSATIONS: usize = 64;

struct Failure {
    code: AgentErrorCode,
    message: String,
}

fn failure(code: AgentErrorCode, message: impl Into<String>) -> Failure {
    Failure {
        code,
        message: message.into(),
    }
}

/// What an HTTP status of OpenRouter means for the turn, at the start of an answer or
/// in the middle of one.
fn failure_for(status: u64, message: &str) -> Failure {
    let code = match status {
        401 => AgentErrorCode::ProviderNotConnected,
        402 => AgentErrorCode::ProviderOutOfCredit,
        429 => AgentErrorCode::ProviderRateLimited,
        // A request the model or OpenRouter will not serve: unknown model, moderation.
        400 | 403 | 404 | 422 => AgentErrorCode::ProviderRefused,
        _ => AgentErrorCode::ProviderUnavailable,
    };
    failure(code, format!("OpenRouter answered {status}: {message}"))
}

/// A tool call as the model asks for it, put together from the pieces it streams.
#[derive(Debug, Default, Clone, PartialEq)]
struct Call {
    id: String,
    name: String,
    /// JSON text.
    arguments: String,
}

/// What one request to the model gave.
#[derive(Debug, Default)]
struct Reply {
    text: String,
    calls: Vec<Call>,
    input_tokens: Option<i32>,
    output_tokens: Option<i32>,
    done: bool,
}

impl Reply {
    /// Reads one line of the answer. Gives the text to show, if the line carries some.
    fn read_line(&mut self, line: &str) -> Result<Option<String>, Failure> {
        // Anything else is a comment OpenRouter sends while the model is thinking.
        let Some(data) = line.strip_prefix("data:").map(str::trim) else {
            return Ok(None);
        };
        if data == "[DONE]" {
            self.done = true;
            return Ok(None);
        }
        let Ok(event) = serde_json::from_str::<Value>(data) else {
            return Ok(None);
        };
        if let Some(error) = event.get("error") {
            let status = error["code"].as_u64().unwrap_or(502);
            return Err(failure_for(
                status,
                error["message"].as_str().unwrap_or("no message"),
            ));
        }
        if let Some(usage) = event.get("usage") {
            let tokens = |field: &str| usage[field].as_i64().and_then(|n| i32::try_from(n).ok());
            self.input_tokens = tokens("prompt_tokens").or(self.input_tokens);
            self.output_tokens = tokens("completion_tokens").or(self.output_tokens);
        }
        let delta = &event["choices"][0]["delta"];
        for piece in delta["tool_calls"].as_array().into_iter().flatten() {
            let index = piece["index"]
                .as_u64()
                .and_then(|i| usize::try_from(i).ok())
                .unwrap_or(0);
            if index >= MAX_CALLS_PER_ROUND {
                return Err(failure(
                    AgentErrorCode::ProviderRefused,
                    "the model asked for too many tools at once",
                ));
            }
            if self.calls.len() <= index {
                self.calls.resize_with(index + 1, Call::default);
            }
            let call = &mut self.calls[index];
            if let Some(id) = piece["id"].as_str().filter(|id| !id.is_empty()) {
                call.id = id.to_owned();
            }
            call.name
                .push_str(piece["function"]["name"].as_str().unwrap_or_default());
            call.arguments
                .push_str(piece["function"]["arguments"].as_str().unwrap_or_default());
        }
        match delta["content"].as_str() {
            Some(text) if !text.is_empty() => {
                self.text.push_str(text);
                Ok(Some(text.to_owned()))
            }
            _ => Ok(None),
        }
    }
}

/// What Askarr remembers of the conversations, turn by turn, since OpenRouter keeps
/// nothing between two requests.
#[derive(Default)]
struct Histories {
    /// The least recently used first.
    order: VecDeque<String>,
    turns: HashMap<String, VecDeque<Vec<Value>>>,
}

impl Histories {
    /// The messages of a conversation, when it is still remembered.
    fn messages(&self, session: &str) -> Option<Vec<Value>> {
        self.turns
            .get(session)
            .map(|turns| turns.iter().flatten().cloned().collect())
    }

    fn remember(&mut self, session: &str, turn: Vec<Value>) {
        let turns = self.turns.entry(session.to_owned()).or_default();
        turns.push_back(turn);
        // Whole turns are dropped: a tool result never stays without its call.
        while turns.len() > KEPT_TURNS {
            turns.pop_front();
        }
        self.order.retain(|known| known != session);
        self.order.push_back(session.to_owned());
        while self.order.len() > KEPT_CONVERSATIONS {
            if let Some(oldest) = self.order.pop_front() {
                self.turns.remove(&oldest);
            }
        }
    }

    fn clear(&mut self) {
        self.order.clear();
        self.turns.clear();
    }
}

/// A sign-in the owner is finishing on OpenRouter's site.
struct PendingSignIn {
    /// Proves to OpenRouter that the code comes back to who asked for it.
    verifier: String,
    page: String,
    expires_at: DateTime<Utc>,
}

pub struct OpenRouterBackend {
    settings: SettingsStore,
    http: reqwest::Client,
    base_url: String,
    tools: Arc<ToolBox>,
    catalogue: tokio::sync::Mutex<Option<(Instant, Vec<ModelChoice>)>>,
    sign_in: Mutex<Option<PendingSignIn>>,
    histories: Mutex<Histories>,
}

impl OpenRouterBackend {
    /// `base_url` is OpenRouter's API, or a stand-in for it.
    pub fn new(settings: SettingsStore, http: reqwest::Client, base_url: &str, tools: Arc<ToolBox>) -> Self {
        Self {
            settings,
            http,
            base_url: base_url.trim_end_matches('/').to_owned(),
            tools,
            catalogue: tokio::sync::Mutex::new(None),
            sign_in: Mutex::new(None),
            histories: Mutex::new(Histories::default()),
        }
    }

    fn histories(&self) -> std::sync::MutexGuard<'_, Histories> {
        self.histories.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn sign_in(&self) -> std::sync::MutexGuard<'_, Option<PendingSignIn>> {
        self.sign_in.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn stored(&self) -> OpenRouterSettings {
        self.settings.load().await.unwrap_or_default()
    }

    /// Every model of OpenRouter that can use tools, the most used first.
    async fn read_catalogue(&self) -> Result<Vec<ModelChoice>, String> {
        let response = self
            .http
            .get(format!(
                "{}/models?supported_parameters=tools&sort=most-popular",
                self.base_url
            ))
            .timeout(CATALOGUE_TIMEOUT)
            .send()
            .await
            .map_err(|error| format!("OpenRouter did not answer: {}", error.without_url()))?;
        if !response.status().is_success() {
            return Err(format!("OpenRouter answered {}", response.status()));
        }
        let listed: Value = response
            .json()
            .await
            .map_err(|_| "OpenRouter's list of models is unreadable".to_owned())?;
        // Dollars per token, as text; a negative price means "depends on the routing".
        let per_million = |price: &Value| {
            price
                .as_str()
                .and_then(|text| text.parse::<f64>().ok())
                .filter(|price| *price >= 0.0)
                .map(|price| (price * 1e6 * 1e4).round() / 1e4)
        };
        Ok(listed["data"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter_map(|model| {
                let id = model["id"].as_str()?;
                // A conversation could not keep a longer name.
                if id.is_empty() || id.len() > MAX_MODEL_CHARS || id.contains(char::is_whitespace) {
                    return None;
                }
                Some(ModelChoice {
                    id: id.to_owned(),
                    name: model["name"].as_str().unwrap_or(id).to_owned(),
                    description: None,
                    is_default: false,
                    input_price_per_million: per_million(&model["pricing"]["prompt"]),
                    output_price_per_million: per_million(&model["pricing"]["completion"]),
                })
            })
            .collect())
    }

    /// One request to the model. The text is passed on as it comes.
    async fn ask(
        &self,
        key: &str,
        body: &Value,
        events: &mpsc::UnboundedSender<AgentEvent>,
        text_so_far: &mut bool,
    ) -> Result<Reply, Failure> {
        let unavailable = |error: reqwest::Error| {
            failure(
                AgentErrorCode::ProviderUnavailable,
                format!("OpenRouter did not answer: {}", error.without_url()),
            )
        };
        let mut response = self
            .http
            .post(format!("{}/chat/completions", self.base_url))
            .bearer_auth(key)
            .timeout(REQUEST_TIMEOUT)
            .json(body)
            .send()
            .await
            .map_err(unavailable)?;
        let status = response.status();
        if !status.is_success() {
            let mut answer = Vec::new();
            while let Ok(Some(chunk)) = response.chunk().await {
                answer.extend_from_slice(&chunk);
                if answer.len() >= MAX_ERROR_BYTES {
                    break;
                }
            }
            let message = serde_json::from_slice::<Value>(&answer)
                .ok()
                .and_then(|body| body["error"]["message"].as_str().map(str::to_owned))
                .unwrap_or_else(|| "no message".into());
            return Err(failure_for(u64::from(status.as_u16()), &message));
        }

        let mut reply = Reply::default();
        let mut pending: Vec<u8> = Vec::new();
        let mut fresh = true;
        while !reply.done {
            let chunk = tokio::time::timeout(SILENCE_TIMEOUT, response.chunk())
                .await
                .map_err(|_| failure(AgentErrorCode::ProviderUnavailable, "the model went silent"))?
                .map_err(unavailable)?;
            let Some(chunk) = chunk else { break };
            pending.extend_from_slice(&chunk);
            while let Some(end) = pending.iter().position(|byte| *byte == b'\n') {
                let line: Vec<u8> = pending.drain(..=end).collect();
                let line = String::from_utf8_lossy(&line);
                let Some(mut text) = reply.read_line(line.trim_end())? else {
                    continue;
                };
                // A new paragraph for what the model writes after having used tools.
                if fresh && *text_so_far {
                    text.insert_str(0, "\n\n");
                }
                fresh = false;
                *text_so_far = true;
                let _ = events.send(AgentEvent::TextDelta { text });
            }
            if pending.len() > MAX_LINE_BYTES {
                return Err(failure(
                    AgentErrorCode::ProviderUnavailable,
                    "an endless line in the answer",
                ));
            }
        }
        if !reply.done {
            return Err(failure(
                AgentErrorCode::ProviderUnavailable,
                "the answer stopped before its end",
            ));
        }
        Ok(reply)
    }

    async fn run(
        &self,
        input: &TurnInput,
        events: &mpsc::UnboundedSender<AgentEvent>,
    ) -> Result<Usage, Failure> {
        let key = match self.settings.secret(secret_names::OPENROUTER_API_KEY).await {
            Ok(Some(key)) => key,
            Ok(None) => return Err(failure(AgentErrorCode::ProviderNotConnected, "no key")),
            Err(error) => return Err(failure(AgentErrorCode::ProviderUnavailable, error.to_string())),
        };
        if input.model.is_empty() {
            return Err(failure(AgentErrorCode::ProviderNotConnected, "no model chosen"));
        }

        // OpenRouter keeps no session: the id only names what Askarr remembers.
        let session = match &input.backend_session_id {
            Some(session) => session.clone(),
            None => {
                let session = store::new_id();
                let _ = events.send(AgentEvent::Session {
                    backend_session_id: session.clone(),
                });
                session
            }
        };
        let remembered = self.histories().messages(&session);
        // The recap stands in for what a restart made Askarr forget.
        let recap = match remembered {
            Some(_) => None,
            None => input.recap.as_deref(),
        };
        let mut messages = vec![json!({ "role": "system", "content": input.instructions() })];
        messages.extend(remembered.unwrap_or_default());
        let before = messages.len();
        messages.push(json!({ "role": "user", "content": with_context(input, recap) }));

        let tools: Vec<Value> = self
            .tools
            .offered(&input.tools_token)
            .into_iter()
            .map(|tool| {
                json!({
                    "type": "function",
                    "function": {
                        "name": tool.name,
                        "description": tool.description,
                        "parameters": tool.input_schema,
                    },
                })
            })
            .collect();

        let mut usage = Usage::default();
        let mut text_so_far = false;
        let mut rounds = 0;
        loop {
            let mut body = json!({
                "model": input.model,
                "messages": messages,
                "stream": true,
            });
            // A review interview has no tools, and an empty list is refused by some models.
            if !tools.is_empty() {
                body["tools"] = json!(tools);
            }
            let reply = self.ask(&key, &body, events, &mut text_so_far).await?;
            let add = |total: Option<i32>, more: Option<i32>| match (total, more) {
                (Some(total), Some(more)) => Some(total.saturating_add(more)),
                (total, more) => total.or(more),
            };
            usage.input_tokens = add(usage.input_tokens, reply.input_tokens);
            usage.output_tokens = add(usage.output_tokens, reply.output_tokens);

            if reply.calls.is_empty() {
                messages.push(json!({ "role": "assistant", "content": reply.text }));
                self.histories().remember(&session, messages.split_off(before));
                return Ok(usage);
            }
            rounds += 1;
            if rounds > input.max_tool_rounds {
                return Err(failure(
                    AgentErrorCode::TurnLimitReached,
                    "too many rounds of tools",
                ));
            }
            let asked: Vec<Value> = reply
                .calls
                .iter()
                .map(|call| {
                    json!({
                        "id": call.id,
                        "type": "function",
                        "function": { "name": call.name, "arguments": call.arguments },
                    })
                })
                .collect();
            let said = if reply.text.is_empty() {
                Value::Null
            } else {
                Value::String(reply.text)
            };
            messages.push(json!({ "role": "assistant", "content": said, "tool_calls": asked }));
            for call in reply.calls {
                let arguments = if call.arguments.trim().is_empty() {
                    Ok(json!({}))
                } else {
                    serde_json::from_str::<Value>(&call.arguments)
                };
                let result = match arguments {
                    Ok(arguments) => {
                        self.tools
                            .call(&input.tools_token, &call.name, arguments)
                            .await
                            .map_err(|_| failure(AgentErrorCode::ProviderUnavailable, "the turn is over"))?
                            .text
                    }
                    Err(error) => format!("The arguments are not valid JSON: {error}."),
                };
                messages.push(json!({ "role": "tool", "tool_call_id": call.id, "content": result }));
            }
        }
    }
}

#[async_trait]
impl AgentBackend for OpenRouterBackend {
    fn id(&self) -> ProviderId {
        ProviderId::Openrouter
    }

    /// Empty until the owner has kept a model.
    async fn default_model(&self) -> String {
        self.stored().await.default_model.unwrap_or_default()
    }

    async fn status(&self) -> BackendStatus {
        let has_key = self
            .settings
            .secret_is_set(secret_names::OPENROUTER_API_KEY)
            .await
            .unwrap_or(false);
        BackendStatus {
            // There is no program to install.
            installed: true,
            // A key alone cannot answer: a model has to be kept as well.
            connected: has_key && self.stored().await.default_model.is_some(),
            mode: ProviderMode::ApiKey,
        }
    }

    async fn run_turn(&self, input: TurnInput, events: mpsc::UnboundedSender<AgentEvent>) {
        let _ = events.send(match self.run(&input, &events).await {
            Ok(usage) => AgentEvent::Completed { usage },
            Err(Failure { code, message }) => AgentEvent::Failed { code, message },
        });
    }

    /// The models the owner kept, named and priced as OpenRouter lists them.
    async fn models(&self) -> Result<Vec<ModelChoice>, String> {
        let stored = self.stored().await;
        // Without the list, the kept models are still offered, under their bare names.
        let catalogue = self.catalogue().await.unwrap_or_default();
        Ok(stored
            .models
            .iter()
            .map(|id| {
                let mut model = catalogue
                    .iter()
                    .find(|listed| &listed.id == id)
                    .cloned()
                    .unwrap_or_else(|| ModelChoice {
                        id: id.clone(),
                        name: id.clone(),
                        description: None,
                        is_default: false,
                        input_price_per_million: None,
                        output_price_per_million: None,
                    });
                model.is_default = stored.default_model.as_ref() == Some(id);
                model
            })
            .collect())
    }

    async fn catalogue(&self) -> Result<Vec<ModelChoice>, String> {
        let mut cached = self.catalogue.lock().await;
        if let Some((at, models)) = cached.as_ref()
            && at.elapsed() < CATALOGUE_TTL
        {
            return Ok(models.clone());
        }
        let models = self.read_catalogue().await?;
        *cached = Some((Instant::now(), models.clone()));
        Ok(models)
    }

    /// OpenRouter's sign-in for applications: the owner signs in on its site, which
    /// shows a code; the code and a secret only this server holds give a key.
    async fn start_login(&self) -> Result<LoginState, LoginError> {
        let mut secret = [0u8; 32];
        rand::fill(&mut secret);
        let verifier = URL_SAFE_NO_PAD.encode(secret);
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let pending = PendingSignIn {
            verifier,
            page: format!(
                "{SIGN_IN_PAGE}?code_challenge={challenge}&code_challenge_method=S256&key_label={KEY_LABEL}"
            ),
            expires_at: Utc::now() + chrono::Duration::minutes(SIGN_IN_MINUTES),
        };
        let state = LoginState::Pending {
            verification_url: pending.page.clone(),
            user_code: None,
            expires_at: pending.expires_at,
        };
        *self.sign_in() = Some(pending);
        Ok(state)
    }

    async fn login_state(&self) -> LoginState {
        match self.sign_in().as_ref() {
            Some(pending) if pending.expires_at > Utc::now() => LoginState::Pending {
                verification_url: pending.page.clone(),
                user_code: None,
                expires_at: pending.expires_at,
            },
            _ => LoginState::None,
        }
    }

    async fn cancel_login(&self) {
        *self.sign_in() = None;
    }

    async fn finish_login(&self, code: &str) -> Result<(), LoginError> {
        let code = code.trim();
        if code.is_empty() || code.len() > MAX_CODE_CHARS || code.contains(char::is_whitespace) {
            return Err(LoginError::CodeRefused);
        }
        let verifier = match self.sign_in().as_ref() {
            Some(pending) if pending.expires_at > Utc::now() => pending.verifier.clone(),
            _ => return Err(LoginError::NotWaiting),
        };
        let response = self
            .http
            .post(format!("{}/auth/keys", self.base_url))
            .timeout(SIGN_IN_TIMEOUT)
            .json(&json!({
                "code": code,
                "code_verifier": verifier,
                "code_challenge_method": "S256",
            }))
            .send()
            .await
            .map_err(|error| {
                LoginError::Failed(format!("OpenRouter did not answer: {}", error.without_url()))
            })?;
        let status = response.status();
        if status.is_client_error() {
            // The sign-in stays open: the owner may have mistyped the code.
            return Err(LoginError::CodeRefused);
        }
        if !status.is_success() {
            return Err(LoginError::Failed(format!("OpenRouter answered {status}")));
        }
        let answer: Value = response
            .json()
            .await
            .map_err(|_| LoginError::Failed("OpenRouter's answer is unreadable".into()))?;
        let key = answer["key"]
            .as_str()
            .filter(|key| !key.is_empty())
            .ok_or_else(|| LoginError::Failed("OpenRouter gave no key".into()))?;
        self.settings
            .set_secret(secret_names::OPENROUTER_API_KEY, key)
            .await
            .map_err(|error| LoginError::Failed(error.to_string()))?;
        *self.sign_in() = None;
        Ok(())
    }

    /// Forgets the key. It stays valid at OpenRouter until the owner deletes it there.
    async fn logout(&self) -> Result<(), LoginError> {
        self.settings
            .delete_secret(secret_names::OPENROUTER_API_KEY)
            .await
            .map_err(|error| LoginError::Failed(error.to_string()))?;
        *self.sign_in() = None;
        self.histories().clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(reply: &mut Reply, line: &str) -> Option<String> {
        reply.read_line(line).ok().expect("a readable line")
    }

    #[test]
    fn text_is_passed_on_and_comments_are_skipped() {
        let mut reply = Reply::default();
        assert_eq!(read(&mut reply, ": OPENROUTER PROCESSING"), None);
        assert_eq!(read(&mut reply, ""), None);
        assert_eq!(
            read(&mut reply, r#"data: {"choices":[{"delta":{"content":"Bon"}}]}"#),
            Some("Bon".into())
        );
        assert_eq!(
            read(&mut reply, r#"data:{"choices":[{"delta":{"content":"soir"}}]}"#),
            Some("soir".into())
        );
        assert_eq!(
            read(&mut reply, r#"data: {"choices":[{"delta":{"content":""}}]}"#),
            None
        );
        assert_eq!(reply.text, "Bonsoir");
        assert!(!reply.done);
        assert_eq!(read(&mut reply, "data: [DONE]"), None);
        assert!(reply.done);
    }

    #[test]
    fn a_tool_call_is_put_together_from_its_pieces() {
        let mut reply = Reply::default();
        for line in [
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","function":{"name":"search_titles","arguments":""}}]}}]}"#,
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"mode\":"}}]}}]}"#,
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"search\"}"}},{"index":1,"id":"call_2","function":{"name":"get_title","arguments":"{}"}}]}}]}"#,
        ] {
            assert_eq!(read(&mut reply, line), None);
        }
        assert_eq!(
            reply.calls,
            [
                Call {
                    id: "call_1".into(),
                    name: "search_titles".into(),
                    arguments: r#"{"mode":"search"}"#.into(),
                },
                Call {
                    id: "call_2".into(),
                    name: "get_title".into(),
                    arguments: "{}".into(),
                },
            ]
        );
    }

    #[test]
    fn the_last_event_carries_what_the_request_consumed() {
        let mut reply = Reply::default();
        read(
            &mut reply,
            r#"data: {"choices":[{"delta":{"content":""},"finish_reason":"stop"}],"usage":{"prompt_tokens":120,"completion_tokens":30,"cost":0.0004}}"#,
        );
        assert_eq!((reply.input_tokens, reply.output_tokens), (Some(120), Some(30)));
    }

    #[test]
    fn an_error_in_the_middle_of_an_answer_fails_the_turn() {
        let code = |line: &str| Reply::default().read_line(line).err().map(|failure| failure.code);
        let error = |status: u16| {
            format!(
                r#"data: {{"error":{{"code":{status},"message":"x"}},"choices":[{{"delta":{{"content":""}},"finish_reason":"error"}}]}}"#
            )
        };
        assert_eq!(code(&error(502)), Some(AgentErrorCode::ProviderUnavailable));
        assert_eq!(code(&error(429)), Some(AgentErrorCode::ProviderRateLimited));
        assert_eq!(code(&error(402)), Some(AgentErrorCode::ProviderOutOfCredit));
        assert_eq!(code(&error(401)), Some(AgentErrorCode::ProviderNotConnected));
        assert_eq!(code(&error(403)), Some(AgentErrorCode::ProviderRefused));
    }

    #[test]
    fn too_many_tool_calls_at_once_are_refused() {
        let line = format!(
            r#"data: {{"choices":[{{"delta":{{"tool_calls":[{{"index":{MAX_CALLS_PER_ROUND},"id":"c","function":{{"name":"x","arguments":""}}}}]}}}}]}}"#
        );
        assert!(Reply::default().read_line(&line).is_err());
    }

    #[test]
    fn only_the_last_turns_of_the_last_conversations_are_remembered() {
        let mut histories = Histories::default();
        assert_eq!(histories.messages("a"), None);
        for turn in 0..KEPT_TURNS + 2 {
            histories.remember("a", vec![json!({ "turn": turn }), json!({ "answer": turn })]);
        }
        let kept = histories.messages("a").expect("remembered");
        assert_eq!(kept.len(), KEPT_TURNS * 2);
        assert_eq!(kept[0], json!({ "turn": 2 }));

        for other in 0..KEPT_CONVERSATIONS {
            histories.remember(&format!("other-{other}"), vec![json!({})]);
        }
        // The oldest conversation made room for the newer ones.
        assert_eq!(histories.messages("a"), None);
        assert!(histories.messages("other-0").is_some());
        histories.clear();
        assert_eq!(histories.messages("other-0"), None);
    }
}
