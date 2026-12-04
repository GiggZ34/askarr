//! OpenAI, by driving the Codex program in a subprocess
//! (docs/conception/03-agent.md, section 3.3).
//!
//! Codex is started as `codex app-server` and spoken to in JSON-RPC, one message per
//! line. It is a coding agent: everything it brings of its own is switched off, so that
//! the model only reaches Askarr's tools, and a turn is stopped as soon as the program
//! does anything else (docs/conception/10-essais.md, essai n° 2).

use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::{Duration, Instant},
};

use async_trait::async_trait;
use chrono::Utc;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, Lines},
    process::{Child, ChildStdin, ChildStdout, Command},
    sync::{Mutex, mpsc},
    task::JoinHandle,
};

use super::{
    AgentBackend, AgentErrorCode, AgentEvent, BackendStatus, LoginError, LoginState, ModelChoice,
    SYSTEM_PROMPT, TurnInput, Usage, identity::AgentUser, with_context,
};
use crate::{
    settings::{OpenAiSettings, ProviderId, ProviderMode, SettingsStore, secret_names},
    tools::mcp,
};

/// The state of the sign-in is asked to the program at most this often.
const STATUS_TTL: Duration = Duration::from_secs(30);
const STATUS_TIMEOUT: Duration = Duration::from_secs(15);
/// The list of models is asked to the program at most this often.
const MODELS_TTL: Duration = Duration::from_secs(60 * 60);
/// How long the program has to answer a request that starts nothing long.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// How long a sign-in code can be used, as OpenAI announces it.
const LOGIN_TTL: Duration = Duration::from_secs(15 * 60);
/// What is kept of the program's error output, for the logs.
const MAX_STDERR_BYTES: u64 = 8 * 1024;
/// The variable the program reads the token of the turn from: it never shows in the list
/// of processes.
const TOKEN_VARIABLE: &str = "ASKARR_TOOLS_TOKEN";
/// Keys lying in the server's environment must not replace what the settings say.
const KEY_VARIABLES: [&str; 2] = ["OPENAI_API_KEY", "CODEX_API_KEY"];

/// Everything of Codex that is switched off: its terminal, its apps, the web, its
/// sub-agents, its skills. Found by recording what the program declares to the model.
const SWITCHED_OFF: [&str; 21] = [
    "cli_auth_credentials_store=\"file\"",
    "features.shell_tool=false",
    "features.unified_exec=false",
    "features.apps=false",
    "web_search=\"disabled\"",
    "features.multi_agent=false",
    "agents.enabled=false",
    "features.goals=false",
    "features.sleep_tool=false",
    "features.plugins=false",
    "features.remote_plugin=false",
    "features.skill_search=false",
    "skills.bundled.enabled=false",
    "skills.include_instructions=false",
    "features.image_generation=false",
    "features.view_image=false",
    "features.browser_use=false",
    "features.computer_use=false",
    "features.tool_suggest=false",
    "features.hooks=false",
    "tools.experimental_request_user_input.enabled=false",
];

/// The arguments of `codex app-server`. With `tools_url`, Askarr's tools server is the
/// only one loaded; its tools need no approval, since nothing could give one.
pub fn arguments(tools_url: Option<&str>) -> Vec<String> {
    let mut settings: Vec<String> = SWITCHED_OFF.map(str::to_owned).to_vec();
    if let Some(url) = tools_url {
        let server = format!("mcp_servers.{}", mcp::SERVER_NAME);
        settings.extend([
            format!("{server}.url=\"{url}\""),
            format!("{server}.bearer_token_env_var=\"{TOKEN_VARIABLE}\""),
            format!("{server}.required=true"),
            format!("{server}.default_tools_approval_mode=\"approve\""),
        ]);
    }
    let mut arguments = vec!["app-server".to_owned()];
    for setting in settings {
        arguments.extend(["-c".to_owned(), setting]);
    }
    arguments
}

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

fn unavailable(message: impl Into<String>) -> Failure {
    failure(AgentErrorCode::ProviderUnavailable, message)
}

/// A turn that could not start because the thread to resume is gone.
enum RunError {
    SessionLost,
    Failed(Failure),
}

/// What the program sends.
#[derive(Debug, PartialEq)]
enum Incoming {
    Response {
        id: u64,
        outcome: Result<Value, String>,
    },
    Notification {
        method: String,
        params: Value,
    },
    /// The program asks its client for something, such as an approval. Askarr refuses.
    Request {
        id: Value,
        method: String,
    },
}

fn parse_incoming(line: &str) -> Option<Incoming> {
    let message: Value = serde_json::from_str(line).ok()?;
    let method = message["method"].as_str();
    let id = message.get("id").filter(|id| !id.is_null());
    match (method, id) {
        (Some(method), Some(id)) => Some(Incoming::Request {
            id: id.clone(),
            method: method.to_owned(),
        }),
        (Some(method), None) => Some(Incoming::Notification {
            method: method.to_owned(),
            params: message["params"].clone(),
        }),
        (None, Some(id)) => {
            let outcome = match message.get("error").filter(|error| !error.is_null()) {
                Some(error) => Err(error["message"].as_str().unwrap_or("error").to_owned()),
                None => Ok(message["result"].clone()),
            };
            Some(Incoming::Response {
                id: id.as_u64()?,
                outcome,
            })
        }
        (None, None) => None,
    }
}

/// Whether the program is doing something Askarr expects: writing, thinking, or calling
/// one of Askarr's tools. Anything else stops the turn: a command, a file, the web, a
/// sub-agent, or a kind of action a later version of the program brings.
fn is_expected(item: &Value) -> bool {
    match item["type"].as_str() {
        Some("userMessage" | "agentMessage" | "reasoning" | "plan" | "contextCompaction") => true,
        Some("mcpToolCall") => item["server"] == mcp::SERVER_NAME,
        _ => false,
    }
}

/// Why the program says a turn failed, as the app is told.
fn error_code(info: &Value) -> AgentErrorCode {
    let name = match info {
        Value::String(name) => name.clone(),
        Value::Object(fields) => fields.keys().next().cloned().unwrap_or_default(),
        _ => String::new(),
    };
    match name.as_str() {
        "usageLimitExceeded"
        | "rateLimitExceeded"
        | "sessionBudgetExceeded"
        | "apiKeySpendLimitExceeded"
        | "projectSpendLimitExceeded"
        | "organizationSpendLimitExceeded" => AgentErrorCode::ProviderRateLimited,
        "unauthorized" => AgentErrorCode::ProviderNotConnected,
        "cyberPolicy" | "bioPolicy" | "misalignmentPolicyViolation" => AgentErrorCode::ProviderRefused,
        _ => AgentErrorCode::ProviderUnavailable,
    }
}

fn add_tokens(total: &mut Option<i32>, spent: &Value) {
    if let Some(spent) = spent.as_i64().and_then(|spent| i32::try_from(spent).ok()) {
        *total = Some(total.unwrap_or(0).saturating_add(spent));
    }
}

/// One running `codex app-server`. Dropping it stops the program.
struct AppServer {
    stdin: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
    errors: Option<JoinHandle<String>>,
    next_id: u64,
    // Kept for its drop: the program must not outlive what started it.
    _child: Child,
}

impl AppServer {
    fn spawn(mut command: Command) -> std::io::Result<Self> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()?;
        let missing = |what: &str| std::io::Error::other(format!("no {what} for the program"));
        let stdin = child.stdin.take().ok_or_else(|| missing("input"))?;
        let stdout = child.stdout.take().ok_or_else(|| missing("output"))?;
        let errors = child.stderr.take().map(|stderr| {
            tokio::spawn(async move {
                let mut text = String::new();
                let _ = stderr.take(MAX_STDERR_BYTES).read_to_string(&mut text).await;
                text
            })
        });
        Ok(Self {
            stdin,
            lines: BufReader::new(stdout).lines(),
            errors,
            next_id: 1,
            _child: child,
        })
    }

    async fn write(&mut self, message: &Value) -> std::io::Result<()> {
        let mut line = message.to_string();
        line.push('\n');
        self.stdin.write_all(line.as_bytes()).await?;
        self.stdin.flush().await
    }

    /// Sends a request and gives its id, to recognise the answer.
    async fn request(&mut self, method: &str, params: Value) -> Result<u64, String> {
        let id = self.next_id;
        self.next_id += 1;
        self.write(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
            .await
            .map_err(|error| format!("cannot reach the program: {error}"))?;
        Ok(id)
    }

    /// The next message of the program; `None` once it has stopped. What it asks of its
    /// client is refused here, then given to the caller.
    async fn next(&mut self) -> Option<Incoming> {
        loop {
            let line = self.lines.next_line().await.ok()??;
            let Some(incoming) = parse_incoming(&line) else {
                continue;
            };
            if let Incoming::Request { id, .. } = &incoming {
                let refusal = json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32601, "message": "not supported by Askarr" },
                });
                let _ = self.write(&refusal).await;
            }
            return Some(incoming);
        }
    }

    /// Sends a request and waits for its answer. For the requests that start nothing
    /// long: what the program says meanwhile is not kept.
    async fn call(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.request(method, params).await?;
        let answer = async {
            loop {
                match self.next().await {
                    Some(Incoming::Response {
                        id: answered,
                        outcome,
                    }) if answered == id => return outcome,
                    Some(_) => {}
                    None => return Err("the program stopped".to_owned()),
                }
            }
        };
        match tokio::time::timeout(REQUEST_TIMEOUT, answer).await {
            Ok(outcome) => outcome,
            Err(_) => Err(format!("no answer to {method}")),
        }
    }

    async fn handshake(&mut self) -> Result<(), String> {
        let client = json!({
            "clientInfo": { "name": "askarr", "title": "Askarr", "version": env!("CARGO_PKG_VERSION") }
        });
        self.call("initialize", client).await?;
        self.write(&json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }))
            .await
            .map_err(|error| error.to_string())
    }

    /// The first line of what the program wrote on its error output, once it stopped.
    async fn said(&mut self) -> String {
        let text = match self.errors.take() {
            Some(reading) => reading.await.unwrap_or_default(),
            None => String::new(),
        };
        text.lines().next().unwrap_or("no message").to_owned()
    }
}

/// Runs one turn in a thread and reports it. Returning stops the program: the caller
/// drops it.
async fn converse(
    server: &mut AppServer,
    thread_id: &str,
    message: &str,
    max_tool_calls: u32,
    events: &mpsc::UnboundedSender<AgentEvent>,
) -> Result<Usage, Failure> {
    let input = json!({ "threadId": thread_id, "input": [{ "type": "text", "text": message }] });
    let turn = server.request("turn/start", input).await.map_err(unavailable)?;
    let mut usage = Usage {
        input_tokens: None,
        output_tokens: None,
    };
    let mut tool_calls = 0;
    let mut last_error = Value::Null;
    loop {
        let Some(incoming) = server.next().await else {
            let said = server.said().await;
            return Err(unavailable(format!("the program ended early: {said}")));
        };
        match incoming {
            Incoming::Response {
                id,
                outcome: Err(message),
            } if id == turn => {
                return Err(unavailable(format!("the turn did not start: {message}")));
            }
            Incoming::Response { .. } => {}
            Incoming::Request { method, .. } => {
                return Err(unavailable(format!(
                    "the program asked for `{method}`, which Askarr never grants"
                )));
            }
            Incoming::Notification { method, params } => match method.as_str() {
                "item/agentMessage/delta" => {
                    if let Some(text) = params["delta"].as_str() {
                        let _ = events.send(AgentEvent::TextDelta {
                            text: text.to_owned(),
                        });
                    }
                }
                "item/started" => {
                    let item = &params["item"];
                    if !is_expected(item) {
                        let kind = item["type"].as_str().unwrap_or("something unknown");
                        return Err(unavailable(format!(
                            "the program tried `{kind}`, which is not one of Askarr's tools"
                        )));
                    }
                    if item["type"] == "mcpToolCall" {
                        tool_calls += 1;
                        if tool_calls > max_tool_calls {
                            return Err(failure(
                                AgentErrorCode::TurnLimitReached,
                                format!("more than {max_tool_calls} tool calls in one turn"),
                            ));
                        }
                    }
                }
                // One update per request to the model: a turn makes several.
                "thread/tokenUsage/updated" => {
                    let spent = &params["tokenUsage"]["last"];
                    add_tokens(&mut usage.input_tokens, &spent["inputTokens"]);
                    add_tokens(&mut usage.output_tokens, &spent["outputTokens"]);
                }
                "error" if params["willRetry"] != true => last_error = params["error"].clone(),
                "turn/completed" => {
                    let turn = &params["turn"];
                    if turn["status"] == "completed" {
                        return Ok(usage);
                    }
                    let error = match &turn["error"] {
                        Value::Null => &last_error,
                        error => error,
                    };
                    let message = error["message"].as_str().unwrap_or("the turn did not complete");
                    return Err(failure(error_code(&error["codexErrorInfo"]), message));
                }
                _ => {}
            },
        }
    }
}

/// A sign-in by code, and the task that waits for its end.
struct Login {
    state: LoginState,
    waiting: Option<JoinHandle<()>>,
}

type StatusCache = Arc<Mutex<Option<(Instant, BackendStatus)>>>;

pub struct CodexBackend {
    settings: SettingsStore,
    /// Name or path of the Codex binary.
    program: String,
    /// Where Codex keeps its sign-in and its threads: one folder per way of paying, so
    /// that an API key never replaces the sign-in of a subscription.
    home: PathBuf,
    status: StatusCache,
    models: Mutex<Option<(Instant, Vec<ModelChoice>)>>,
    login: Arc<Mutex<Login>>,
    user: AgentUser,
}

impl CodexBackend {
    pub fn new(settings: SettingsStore, program: String, data_dir: &Path) -> Self {
        Self {
            settings,
            program,
            home: data_dir.join("providers").join("codex"),
            status: Arc::new(Mutex::new(None)),
            models: Mutex::new(None),
            login: Arc::new(Mutex::new(Login {
                state: LoginState::None,
                waiting: None,
            })),
            user: AgentUser::same(),
        }
    }

    /// Runs the program as this user instead of the server's own.
    pub fn run_as(mut self, user: AgentUser) -> Self {
        self.user = user;
        self
    }

    async fn stored(&self) -> OpenAiSettings {
        self.settings.load::<OpenAiSettings>().await.unwrap_or_default()
    }

    fn home_of(&self, mode: ProviderMode) -> PathBuf {
        self.home.join(match mode {
            ProviderMode::Subscription => "subscription",
            ProviderMode::ApiKey => "api-key",
        })
    }

    /// Always the same, and empty: the program must find no project there.
    fn work_dir(&self) -> PathBuf {
        self.home.join("work")
    }

    /// The program, in the folder of this way of paying, without any key of the server's
    /// environment.
    fn command(&self, mode: ProviderMode) -> std::io::Result<Command> {
        let home = self.home_of(mode);
        let work_dir = self.work_dir();
        self.user.make_dir(&home)?;
        self.user.make_dir(&work_dir)?;
        let mut command = Command::new(&self.program);
        self.user.apply(&mut command);
        command.current_dir(work_dir).env("CODEX_HOME", home);
        for variable in KEY_VARIABLES {
            command.env_remove(variable);
        }
        Ok(command)
    }

    /// Starts `codex app-server`; with `tools`, it reaches Askarr's tools with the token
    /// of the turn.
    fn start(&self, mode: ProviderMode, tools: Option<(&str, &str)>) -> std::io::Result<AppServer> {
        let mut command = self.command(mode)?;
        command.args(arguments(tools.map(|(url, _)| url)));
        if let Some((_, token)) = tools {
            command.env(TOKEN_VARIABLE, token);
        }
        AppServer::spawn(command)
    }

    /// Runs the program for a short question and says whether it ended well. `None`: it
    /// is not there, or does not answer.
    async fn ask(&self, mode: ProviderMode, arguments: &[&str]) -> Option<bool> {
        let mut command = self.command(mode).ok()?;
        let asked = command
            .args(arguments)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .status();
        match tokio::time::timeout(STATUS_TIMEOUT, asked).await {
            Ok(Ok(status)) => Some(status.success()),
            Ok(Err(_)) | Err(_) => None,
        }
    }

    async fn read_status(&self) -> BackendStatus {
        let mode = self.stored().await.mode;
        if self.ask(mode, &["--version"]).await != Some(true) {
            return BackendStatus {
                installed: false,
                connected: false,
                mode,
            };
        }
        let connected = match mode {
            ProviderMode::Subscription => {
                let question = ["-c", SWITCHED_OFF[0], "login", "status"];
                self.ask(mode, &question).await == Some(true)
            }
            ProviderMode::ApiKey => self
                .settings
                .secret_is_set(secret_names::OPENAI_API_KEY)
                .await
                .unwrap_or(false),
        };
        BackendStatus {
            installed: true,
            connected,
            mode,
        }
    }

    /// The key to give the program, in API key mode.
    async fn api_key(&self, mode: ProviderMode) -> Result<Option<String>, Failure> {
        if mode != ProviderMode::ApiKey {
            return Ok(None);
        }
        match self.settings.secret(secret_names::OPENAI_API_KEY).await {
            Ok(Some(key)) => Ok(Some(key)),
            Ok(None) => Err(failure(
                AgentErrorCode::ProviderNotConnected,
                "API key mode without a key",
            )),
            Err(error) => Err(unavailable(error.to_string())),
        }
    }

    async fn run(
        &self,
        input: &TurnInput,
        events: &mpsc::UnboundedSender<AgentEvent>,
    ) -> Result<Usage, Failure> {
        let Some(tools_url) = &input.tools_url else {
            return Err(unavailable("the tools server is not listening"));
        };
        let mode = self.stored().await.mode;
        let api_key = self.api_key(mode).await?;
        let thread = input.backend_session_id.as_deref();
        let message = with_context(input, None);
        match self
            .run_once(
                input,
                tools_url,
                mode,
                api_key.as_deref(),
                thread,
                &message,
                events,
            )
            .await
        {
            Ok(usage) => Ok(usage),
            Err(RunError::Failed(failure)) => Err(failure),
            // The thread is gone (purged, or the program was reinstalled): a new one
            // starts, reminded of what Askarr kept of the conversation.
            Err(RunError::SessionLost) => {
                tracing::info!(conversation_id = %input.conversation_id, "the agent thread is gone; starting a new one");
                let message = with_context(input, input.recap.as_deref());
                match self
                    .run_once(input, tools_url, mode, api_key.as_deref(), None, &message, events)
                    .await
                {
                    Ok(usage) => Ok(usage),
                    Err(RunError::Failed(failure)) => Err(failure),
                    Err(RunError::SessionLost) => Err(unavailable("the program did not start a thread")),
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_once(
        &self,
        input: &TurnInput,
        tools_url: &str,
        mode: ProviderMode,
        api_key: Option<&str>,
        thread: Option<&str>,
        message: &str,
        events: &mpsc::UnboundedSender<AgentEvent>,
    ) -> Result<Usage, RunError> {
        let failed = |failure: Failure| RunError::Failed(failure);
        let mut server = self
            .start(mode, Some((tools_url, &input.tools_token)))
            .map_err(|error| failed(unavailable(format!("cannot start the program: {error}"))))?;
        server
            .handshake()
            .await
            .map_err(|message| failed(unavailable(message)))?;
        if let Some(key) = api_key {
            server
                .call("account/login/start", json!({ "type": "apiKey", "apiKey": key }))
                .await
                .map_err(|message| failed(failure(AgentErrorCode::ProviderNotConnected, message)))?;
        }

        // Read-only and never an approval: what Codex keeps of its own tools can change
        // nothing. The instructions replace those of a coding agent.
        let mut settings = json!({
            "cwd": self.work_dir(),
            "sandbox": "read-only",
            "approvalPolicy": "never",
            "baseInstructions": SYSTEM_PROMPT,
        });
        if !input.model.is_empty() {
            settings["model"] = json!(input.model);
        }
        let started = match thread {
            Some(id) => {
                settings["threadId"] = json!(id);
                match server.call("thread/resume", settings).await {
                    Ok(started) => started,
                    Err(_) => return Err(RunError::SessionLost),
                }
            }
            None => server
                .call("thread/start", settings)
                .await
                .map_err(|message| failed(unavailable(message)))?,
        };
        let Some(thread_id) = started["thread"]["id"].as_str() else {
            return Err(failed(unavailable("the program named no thread")));
        };
        let _ = events.send(AgentEvent::Session {
            backend_session_id: thread_id.to_owned(),
        });
        converse(&mut server, thread_id, message, input.max_tool_rounds, events)
            .await
            .map_err(failed)
    }

    async fn read_models(&self) -> Result<Vec<ModelChoice>, String> {
        let mode = self.stored().await.mode;
        let mut server = self.start(mode, None).map_err(|error| error.to_string())?;
        server.handshake().await?;
        let listed = server.call("model/list", json!({})).await?;
        Ok(listed["data"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter(|model| model["hidden"] != true)
            .filter_map(|model| {
                let id = model["id"].as_str()?;
                Some(ModelChoice {
                    id: id.to_owned(),
                    name: model["displayName"].as_str().unwrap_or(id).to_owned(),
                    description: model["description"]
                        .as_str()
                        .filter(|text| !text.is_empty())
                        .map(str::to_owned),
                    is_default: model["isDefault"] == true,
                    input_price_per_million: None,
                    output_price_per_million: None,
                })
            })
            .collect())
    }
}

#[async_trait]
impl AgentBackend for CodexBackend {
    fn id(&self) -> ProviderId {
        ProviderId::Openai
    }

    /// The model of the settings; left empty, the program uses its own default.
    async fn default_model(&self) -> String {
        self.stored().await.default_model.unwrap_or_default()
    }

    async fn status(&self) -> BackendStatus {
        let mut cached = self.status.lock().await;
        if let Some((at, status)) = cached.as_ref()
            && at.elapsed() < STATUS_TTL
        {
            return *status;
        }
        let status = self.read_status().await;
        *cached = Some((Instant::now(), status));
        status
    }

    async fn forget_status(&self) {
        *self.status.lock().await = None;
        *self.models.lock().await = None;
    }

    async fn run_turn(&self, input: TurnInput, events: mpsc::UnboundedSender<AgentEvent>) {
        let _ = events.send(match self.run(&input, &events).await {
            Ok(usage) => AgentEvent::Completed { usage },
            Err(failure) => AgentEvent::Failed {
                code: failure.code,
                message: failure.message,
            },
        });
    }

    async fn models(&self) -> Result<Vec<ModelChoice>, String> {
        let mut cached = self.models.lock().await;
        if let Some((at, models)) = cached.as_ref()
            && at.elapsed() < MODELS_TTL
        {
            return Ok(models.clone());
        }
        let models = self.read_models().await?;
        *cached = Some((Instant::now(), models.clone()));
        Ok(models)
    }

    /// Asks OpenAI for a sign-in code. The owner enters it on OpenAI's site: Askarr only
    /// shows it, and never sees a password.
    async fn start_login(&self) -> Result<LoginState, LoginError> {
        self.cancel_login().await;
        let failed = |message: String| LoginError::Failed(message);
        let mut server = self
            .start(ProviderMode::Subscription, None)
            .map_err(|error| failed(format!("cannot start the program: {error}")))?;
        server.handshake().await.map_err(failed)?;
        let asked = server
            .call("account/login/start", json!({ "type": "chatgptDeviceCode" }))
            .await
            .map_err(failed)?;
        let (Some(verification_url), Some(user_code)) =
            (asked["verificationUrl"].as_str(), asked["userCode"].as_str())
        else {
            return Err(failed("the program gave no sign-in code".into()));
        };
        // The app opens this address: only a page over HTTPS is passed on.
        if !verification_url.starts_with("https://") {
            return Err(failed(
                "the program gave a sign-in address that is not HTTPS".into(),
            ));
        }
        let state = LoginState::Pending {
            verification_url: verification_url.to_owned(),
            user_code: Some(user_code.to_owned()),
            expires_at: Utc::now() + LOGIN_TTL,
        };

        // Held until the wait is recorded: the task cannot report before that.
        let mut login = self.login.lock().await;
        let (shared, status) = (self.login.clone(), self.status.clone());
        let waiting = tokio::spawn(async move {
            let wait = async {
                loop {
                    match server.next().await {
                        Some(Incoming::Notification { method, params })
                            if method == "account/login/completed" =>
                        {
                            return match params["success"].as_bool() {
                                Some(true) => Ok(()),
                                _ => Err(params["error"]
                                    .as_str()
                                    .unwrap_or("the sign-in was refused")
                                    .to_owned()),
                            };
                        }
                        Some(_) => {}
                        None => return Err("the program stopped".to_owned()),
                    }
                }
            };
            let outcome = match tokio::time::timeout(LOGIN_TTL, wait).await {
                Ok(outcome) => outcome,
                Err(_) => Err("the code expired".to_owned()),
            };
            let mut login = shared.lock().await;
            login.state = match outcome {
                Ok(()) => LoginState::None,
                Err(message) => LoginState::Failed { message },
            };
            login.waiting = None;
            *status.lock().await = None;
        });
        login.state = state.clone();
        login.waiting = Some(waiting);
        Ok(state)
    }

    async fn login_state(&self) -> LoginState {
        self.login.lock().await.state.clone()
    }

    async fn cancel_login(&self) {
        let mut login = self.login.lock().await;
        // Stopping the task drops the program it holds.
        if let Some(waiting) = login.waiting.take() {
            waiting.abort();
        }
        login.state = LoginState::None;
    }

    async fn logout(&self) -> Result<(), LoginError> {
        self.cancel_login().await;
        let failed = |message: String| LoginError::Failed(message);
        let mut server = self
            .start(ProviderMode::Subscription, None)
            .map_err(|error| failed(format!("cannot start the program: {error}")))?;
        server.handshake().await.map_err(failed)?;
        server.call("account/logout", json!({})).await.map_err(failed)?;
        *self.status.lock().await = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_is_started_without_its_own_tools() {
        let arguments = arguments(Some("http://127.0.0.1:4000/mcp"));
        assert_eq!(arguments[0], "app-server");
        let settings: Vec<&str> = arguments[1..]
            .chunks(2)
            .map(|pair| {
                assert_eq!(pair[0], "-c");
                pair[1].as_str()
            })
            .collect();
        for expected in [
            "features.shell_tool=false",
            "features.unified_exec=false",
            "features.apps=false",
            "web_search=\"disabled\"",
            "agents.enabled=false",
            "mcp_servers.askarr.url=\"http://127.0.0.1:4000/mcp\"",
            "mcp_servers.askarr.bearer_token_env_var=\"ASKARR_TOOLS_TOKEN\"",
            "mcp_servers.askarr.default_tools_approval_mode=\"approve\"",
        ] {
            assert!(settings.contains(&expected), "{expected} is missing");
        }
        // The token of the turn is never an argument.
        assert!(!arguments.iter().any(|argument| argument.contains("Bearer")));
        // Without a turn, no tools server at all.
        assert!(
            !super::arguments(None)
                .iter()
                .any(|argument| argument.contains("mcp_servers"))
        );
    }

    #[test]
    fn the_messages_of_the_program_are_told_apart() {
        assert_eq!(
            parse_incoming(r#"{"jsonrpc":"2.0","id":3,"result":{"thread":{"id":"t1"}}}"#),
            Some(Incoming::Response {
                id: 3,
                outcome: Ok(json!({ "thread": { "id": "t1" } })),
            })
        );
        assert_eq!(
            parse_incoming(r#"{"id":4,"error":{"code":-32600,"message":"no such thread"}}"#),
            Some(Incoming::Response {
                id: 4,
                outcome: Err("no such thread".into()),
            })
        );
        assert_eq!(
            parse_incoming(r#"{"method":"item/agentMessage/delta","params":{"delta":"Bon"}}"#),
            Some(Incoming::Notification {
                method: "item/agentMessage/delta".into(),
                params: json!({ "delta": "Bon" }),
            })
        );
        assert_eq!(
            parse_incoming(r#"{"id":"a1","method":"item/commandExecution/requestApproval","params":{}}"#),
            Some(Incoming::Request {
                id: json!("a1"),
                method: "item/commandExecution/requestApproval".into(),
            })
        );
        assert_eq!(parse_incoming("not json"), None);
        assert_eq!(parse_incoming("{}"), None);
    }

    #[test]
    fn only_writing_thinking_and_askarrs_tools_are_expected() {
        for expected in [
            json!({ "type": "agentMessage" }),
            json!({ "type": "reasoning" }),
            json!({ "type": "mcpToolCall", "server": "askarr", "tool": "search_titles" }),
        ] {
            assert!(is_expected(&expected), "{expected}");
        }
        for refused in [
            json!({ "type": "commandExecution", "command": "id" }),
            json!({ "type": "fileChange" }),
            json!({ "type": "webSearch" }),
            json!({ "type": "collabAgentToolCall" }),
            json!({ "type": "mcpToolCall", "server": "codex_apps", "tool": "sites" }),
            json!({ "type": "something a later version brings" }),
            json!({}),
        ] {
            assert!(!is_expected(&refused), "{refused}");
        }
    }

    #[test]
    fn the_reason_of_a_failed_turn_is_named() {
        assert_eq!(
            error_code(&json!("usageLimitExceeded")),
            AgentErrorCode::ProviderRateLimited
        );
        assert_eq!(
            error_code(&json!("unauthorized")),
            AgentErrorCode::ProviderNotConnected
        );
        assert_eq!(error_code(&json!("cyberPolicy")), AgentErrorCode::ProviderRefused);
        // Some reasons carry details.
        assert_eq!(
            error_code(&json!({ "responseStreamDisconnected": { "httpStatusCode": null } })),
            AgentErrorCode::ProviderUnavailable
        );
        assert_eq!(error_code(&Value::Null), AgentErrorCode::ProviderUnavailable);
    }
}
