//! Claude, by driving the Claude Code program in a subprocess
//! (docs/conception/03-agent.md, section 3.2).
//!
//! The program is started once per turn, without any of its own tools: it only gets
//! Askarr's, through the local tools server. Askarr never sees the credentials of a
//! subscription: the owner signs in with the program itself, on the server.

use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, Instant},
};

use async_trait::async_trait;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::Command,
    sync::{Mutex, mpsc},
};

use super::{
    AgentBackend, AgentErrorCode, AgentEvent, BackendStatus, ModelChoice, TurnInput, Usage,
    identity::AgentUser, with_context,
};
use crate::{
    settings::{ClaudeSettings, ProviderId, ProviderMode, SettingsStore, secret_names},
    store,
    tools::{self, mcp},
};

/// The state of the sign-in is asked to the program at most this often.
const STATUS_TTL: Duration = Duration::from_secs(30);
const STATUS_TIMEOUT: Duration = Duration::from_secs(15);
/// What is kept of the program's error output, for the logs.
const MAX_STDERR_BYTES: u64 = 8 * 1024;
const API_KEY_VARIABLE: &str = "ANTHROPIC_API_KEY";
/// Where the program writes its temporary files, when the image says so: the rest of
/// the container may be read-only.
const TEMP_DIR_VARIABLE: &str = "CLAUDE_CODE_TMPDIR";

/// The models offered for Claude: the program has no list to ask for. The first is the
/// default of a new installation.
const MODELS: [(&str, &str, &str); 3] = [
    ("claude-opus-5-5", "Claude Opus 5.5", "The most capable"),
    ("claude-sonnet-5-5", "Claude Sonnet 5.5", "Balanced"),
    ("claude-haiku-5-5", "Claude Haiku 5.5", "Fast and affordable"),
];

/// Which session of the program a turn runs in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Session {
    /// First turn of a conversation: the id is chosen here.
    New(String),
    Resume(String),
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

/// A turn that could not start because the session to resume is gone.
enum RunError {
    SessionLost,
    Failed(Failure),
}

/// The arguments of one turn. Every tool of the program is removed, only Askarr's tools
/// server is loaded, and nothing can ask for a permission
/// (docs/conception/07-securite.md, test 9).
pub fn arguments(
    mcp_config: &Path,
    system_prompt: &Path,
    model: &str,
    max_turns: u32,
    session: &Session,
) -> Vec<String> {
    let mut arguments: Vec<String> = [
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        // No tool of the program itself: no file, no shell, no web.
        "--tools",
        "",
        "--strict-mcp-config",
        "--permission-prompts",
        "none",
        // Nothing inherited from the machine: settings, skills, commands, hooks.
        "--setting-sources",
        "",
        "--disable-slash-commands",
    ]
    .map(str::to_owned)
    .to_vec();
    arguments.extend([
        "--mcp-config".to_owned(),
        mcp_config.display().to_string(),
        "--allowedTools".to_owned(),
        format!("mcp__{}__*", mcp::SERVER_NAME),
        "--system-prompt-file".to_owned(),
        system_prompt.display().to_string(),
        "--model".to_owned(),
        model.to_owned(),
        "--max-turns".to_owned(),
        max_turns.to_string(),
    ]);
    match session {
        Session::New(id) => arguments.extend(["--session-id".to_owned(), id.clone()]),
        Session::Resume(id) => arguments.extend(["--resume".to_owned(), id.clone()]),
    }
    arguments
}

/// The names the model must see, and no other.
fn expected_tools() -> Vec<String> {
    let mut names: Vec<String> = tools::definitions()
        .iter()
        .map(|tool| format!("mcp__{}__{}", mcp::SERVER_NAME, tool.name))
        .collect();
    names.sort();
    names
}

/// Whether the model sees Askarr's tools and no other. The search in reviews is there
/// or not, as the server's option says. In a review interview it must see none at all.
fn are_askarrs(tools: &[String], interview: bool) -> bool {
    if interview {
        return tools.is_empty();
    }
    let optional = format!("mcp__{}__{}", mcp::SERVER_NAME, tools::SEARCH_REVIEWS);
    let always: Vec<&String> = tools.iter().filter(|tool| **tool != optional).collect();
    always.into_iter().eq(expected_tools().iter())
}

/// What Askarr reads in the program's output. Everything else is ignored, including the
/// events later versions will add.
#[derive(Debug, PartialEq)]
enum Line {
    Init {
        session_id: String,
        tools: Vec<String>,
    },
    Text(String),
    /// The plan's limit is reached.
    RateLimited,
    Result {
        is_error: bool,
        subtype: String,
        text: String,
        usage: Usage,
    },
    Other,
}

fn tokens(usage: &Value, field: &str) -> Option<i32> {
    usage[field].as_i64().and_then(|count| i32::try_from(count).ok())
}

fn parse_line(line: &str) -> Line {
    let Ok(event) = serde_json::from_str::<Value>(line) else {
        return Line::Other;
    };
    match event["type"].as_str() {
        Some("system") if event["subtype"] == "init" => {
            let mut tools: Vec<String> = event["tools"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|tool| tool.as_str().map(str::to_owned))
                .collect();
            tools.sort();
            Line::Init {
                session_id: event["session_id"].as_str().unwrap_or_default().to_owned(),
                tools,
            }
        }
        Some("stream_event") => {
            let delta = &event["event"]["delta"];
            if event["event"]["type"] == "content_block_delta" && delta["type"] == "text_delta" {
                Line::Text(delta["text"].as_str().unwrap_or_default().to_owned())
            } else {
                Line::Other
            }
        }
        Some("rate_limit_event") if event["rate_limit_info"]["status"] == "rejected" => Line::RateLimited,
        Some("result") => Line::Result {
            is_error: event["is_error"].as_bool().unwrap_or(false),
            subtype: event["subtype"].as_str().unwrap_or_default().to_owned(),
            text: event["result"].as_str().unwrap_or_default().to_owned(),
            usage: Usage {
                input_tokens: tokens(&event["usage"], "input_tokens"),
                output_tokens: tokens(&event["usage"], "output_tokens"),
            },
        },
        _ => Line::Other,
    }
}

/// The files of one turn: where the program finds the tools, with the token of the turn,
/// and its instructions. Readable by their owner only, and removed when the turn ends.
struct TurnFiles {
    directory: PathBuf,
    mcp_config: PathBuf,
    system_prompt: PathBuf,
}

impl TurnFiles {
    fn write(
        run_dir: &Path,
        tools_url: &str,
        tools_token: &str,
        instructions: &str,
        user: &AgentUser,
    ) -> std::io::Result<Self> {
        let directory = run_dir.join(store::new_id());
        create_private_dir(&directory)?;
        // A second user reads these files without owning them.
        user.let_read(&directory)?;
        let files = Self {
            mcp_config: directory.join("mcp.json"),
            system_prompt: directory.join("instructions.txt"),
            directory,
        };
        let config = json!({
            "mcpServers": {
                mcp::SERVER_NAME: {
                    "type": "http",
                    "url": tools_url,
                    "headers": { "Authorization": format!("Bearer {tools_token}") },
                }
            }
        });
        write_private(&files.mcp_config, config.to_string().as_bytes())?;
        write_private(&files.system_prompt, instructions.as_bytes())?;
        user.let_read(&files.mcp_config)?;
        user.let_read(&files.system_prompt)?;
        Ok(files)
    }
}

impl Drop for TurnFiles {
    fn drop(&mut self) {
        // The token in there is dead with the turn; the file goes with it all the same.
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

fn create_private_dir(path: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

fn write_private(path: &Path, content: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)?.write_all(content)
}

pub struct ClaudeBackend {
    settings: SettingsStore,
    /// Name or path of the Claude Code binary.
    program: String,
    /// Always the same, and empty: the program files its sessions by working directory,
    /// and resumes one only from the directory it started in.
    work_dir: PathBuf,
    run_dir: PathBuf,
    status: Mutex<Option<(Instant, BackendStatus)>>,
    user: AgentUser,
}

impl ClaudeBackend {
    pub fn new(settings: SettingsStore, program: String, data_dir: &Path) -> Self {
        let run_dir = data_dir.join("run").join("claude");
        // A turn cut by a crash leaves its files behind. Their token died with the
        // server, but nothing else would remove them.
        for left_over in std::fs::read_dir(&run_dir).into_iter().flatten().flatten() {
            let _ = std::fs::remove_dir_all(left_over.path());
        }
        Self {
            settings,
            program,
            work_dir: data_dir.join("providers").join("claude").join("work"),
            run_dir,
            status: Mutex::new(None),
            user: AgentUser::same(),
        }
    }

    /// Runs the program as this user instead of the server's own.
    pub fn run_as(mut self, user: AgentUser) -> Self {
        self.user = user;
        self
    }

    async fn mode(&self) -> ProviderMode {
        self.settings
            .load::<ClaudeSettings>()
            .await
            .map(|settings| settings.mode)
            .unwrap_or_default()
    }

    /// The key to give the program, in API key mode.
    async fn api_key(&self) -> Result<Option<String>, Failure> {
        if self.mode().await != ProviderMode::ApiKey {
            return Ok(None);
        }
        match self.settings.secret(secret_names::CLAUDE_API_KEY).await {
            Ok(Some(key)) => Ok(Some(key)),
            Ok(None) => Err(failure(
                AgentErrorCode::ProviderNotConnected,
                "API key mode without a key",
            )),
            Err(error) => Err(failure(AgentErrorCode::ProviderUnavailable, error.to_string())),
        }
    }

    /// Asks the program whether its owner is signed in.
    async fn read_status(&self) -> BackendStatus {
        let mode = self.mode().await;
        let mut command = Command::new(&self.program);
        self.user.apply(&mut command);
        let asked = command
            .args(["auth", "status"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .output();
        let output = match tokio::time::timeout(STATUS_TIMEOUT, asked).await {
            Ok(Ok(output)) => output,
            // Not there, or not answering.
            Ok(Err(_)) | Err(_) => {
                return BackendStatus {
                    installed: false,
                    connected: false,
                    mode,
                };
            }
        };
        let signed_in = serde_json::from_slice::<Value>(&output.stdout)
            .ok()
            .and_then(|status| status["loggedIn"].as_bool())
            .unwrap_or(false);
        let connected = match mode {
            ProviderMode::Subscription => signed_in,
            ProviderMode::ApiKey => self
                .settings
                .secret_is_set(secret_names::CLAUDE_API_KEY)
                .await
                .unwrap_or(false),
        };
        BackendStatus {
            installed: true,
            connected,
            mode,
        }
    }

    async fn run(
        &self,
        input: &TurnInput,
        events: &mpsc::UnboundedSender<AgentEvent>,
    ) -> Result<Usage, Failure> {
        let Some(tools_url) = &input.tools_url else {
            return Err(failure(
                AgentErrorCode::ProviderUnavailable,
                "the tools server is not listening",
            ));
        };
        let api_key = self.api_key().await?;
        let io_failure =
            |error: std::io::Error| failure(AgentErrorCode::ProviderUnavailable, error.to_string());
        self.user.make_dir(&self.work_dir).map_err(io_failure)?;
        if let Some(temp_dir) = std::env::var_os(TEMP_DIR_VARIABLE) {
            self.user.make_dir(Path::new(&temp_dir)).map_err(io_failure)?;
        }
        let files = TurnFiles::write(
            &self.run_dir,
            tools_url,
            &input.tools_token,
            input.instructions(),
            &self.user,
        )
        .map_err(io_failure)?;

        let session = match &input.backend_session_id {
            Some(id) => Session::Resume(id.clone()),
            None => Session::New(store::new_id()),
        };
        let message = with_context(input, None);
        match self
            .run_once(input, &files, &session, &message, api_key.as_deref(), events)
            .await
        {
            Ok(usage) => Ok(usage),
            Err(RunError::Failed(failure)) => Err(failure),
            // The session is gone (purged, or the program was reinstalled): a new one
            // starts, reminded of what Askarr kept of the conversation.
            Err(RunError::SessionLost) => {
                tracing::info!(conversation_id = %input.conversation_id, "the agent session is gone; starting a new one");
                let session = Session::New(store::new_id());
                let message = with_context(input, input.recap.as_deref());
                match self
                    .run_once(input, &files, &session, &message, api_key.as_deref(), events)
                    .await
                {
                    Ok(usage) => Ok(usage),
                    Err(RunError::Failed(failure)) => Err(failure),
                    Err(RunError::SessionLost) => Err(failure(
                        AgentErrorCode::ProviderUnavailable,
                        "the program did not start a session",
                    )),
                }
            }
        }
    }

    async fn run_once(
        &self,
        input: &TurnInput,
        files: &TurnFiles,
        session: &Session,
        message: &str,
        api_key: Option<&str>,
        events: &mpsc::UnboundedSender<AgentEvent>,
    ) -> Result<Usage, RunError> {
        let unavailable =
            |message: String| RunError::Failed(failure(AgentErrorCode::ProviderUnavailable, message));
        let mut command = Command::new(&self.program);
        self.user.apply(&mut command);
        command
            .args(arguments(
                &files.mcp_config,
                &files.system_prompt,
                &input.model,
                input.max_tool_rounds,
                session,
            ))
            .current_dir(&self.work_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            // Stopping the turn drops this future: the program must not outlive it.
            .kill_on_drop(true);
        match api_key {
            Some(key) => command.env(API_KEY_VARIABLE, key),
            // A key lying in the server's environment must not replace the subscription.
            None => command.env_remove(API_KEY_VARIABLE),
        };
        let mut child = command
            .spawn()
            .map_err(|error| unavailable(format!("cannot start the program: {error}")))?;

        // The message goes through the standard input, never as an argument: it does not
        // show in the list of processes.
        if let Some(mut stdin) = child.stdin.take() {
            let written = stdin.write_all(message.as_bytes()).await;
            drop(stdin);
            written.map_err(|error| unavailable(format!("cannot send the message: {error}")))?;
        }
        let errors = child.stderr.take().map(|stderr| {
            tokio::spawn(async move {
                let mut text = String::new();
                let _ = stderr.take(MAX_STDERR_BYTES).read_to_string(&mut text).await;
                text
            })
        });
        let Some(stdout) = child.stdout.take() else {
            return Err(unavailable("no output from the program".into()));
        };

        let mut started = false;
        let mut rate_limited = false;
        let mut result = None;
        let mut lines = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            match parse_line(&line) {
                Line::Init { session_id, tools } => {
                    // The model must have Askarr's tools and no other: anything else
                    // means the program was not started the way it should be.
                    if !are_askarrs(&tools, input.review.is_some()) {
                        return Err(unavailable(format!("unexpected tools: {tools:?}")));
                    }
                    started = true;
                    let _ = events.send(AgentEvent::Session {
                        backend_session_id: session_id,
                    });
                }
                Line::Text(text) => {
                    let _ = events.send(AgentEvent::TextDelta { text });
                }
                Line::RateLimited => rate_limited = true,
                Line::Result {
                    is_error,
                    subtype,
                    text,
                    usage,
                } => result = Some((is_error, subtype, text, usage)),
                Line::Other => {}
            }
        }
        let _ = child.wait().await;
        let errors = match errors {
            Some(reading) => reading.await.unwrap_or_default(),
            None => String::new(),
        };

        let Some((is_error, subtype, text, usage)) = result else {
            if !started && matches!(session, Session::Resume(_)) {
                return Err(RunError::SessionLost);
            }
            let said = errors.lines().next().unwrap_or("no result").to_owned();
            return Err(unavailable(format!("the program ended early: {said}")));
        };
        if !is_error {
            return Ok(usage);
        }
        let code = if subtype == "error_max_turns" {
            AgentErrorCode::TurnLimitReached
        } else if rate_limited {
            AgentErrorCode::ProviderRateLimited
        } else if !self.read_status().await.connected {
            AgentErrorCode::ProviderNotConnected
        } else {
            AgentErrorCode::ProviderUnavailable
        };
        Err(RunError::Failed(failure(code, text)))
    }
}

#[async_trait]
impl AgentBackend for ClaudeBackend {
    fn id(&self) -> ProviderId {
        ProviderId::Claude
    }

    async fn default_model(&self) -> String {
        self.settings
            .load::<ClaudeSettings>()
            .await
            .map(|settings| settings.default_model)
            .unwrap_or_else(|_| ClaudeSettings::default().default_model)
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

    /// The fixed list, plus the model of the settings when it is another one.
    async fn models(&self) -> Result<Vec<ModelChoice>, String> {
        let chosen = self.default_model().await;
        let mut models: Vec<ModelChoice> = MODELS
            .iter()
            .enumerate()
            .map(|(position, (id, name, description))| ModelChoice {
                id: (*id).to_owned(),
                name: (*name).to_owned(),
                description: Some((*description).to_owned()),
                is_default: position == 0,
                input_price_per_million: None,
                output_price_per_million: None,
            })
            .collect();
        if !models.iter().any(|model| model.id == chosen) {
            models.push(ModelChoice {
                name: chosen.clone(),
                id: chosen,
                description: None,
                is_default: false,
                input_price_per_million: None,
                output_price_per_million: None,
            });
        }
        Ok(models)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_is_started_without_its_own_tools() {
        let arguments = arguments(
            Path::new("/run/mcp.json"),
            Path::new("/run/instructions.txt"),
            "claude-opus-5-5",
            12,
            &Session::New("0190-new".into()),
        );
        let follows = |flag: &str| {
            let at = arguments.iter().position(|argument| argument == flag)?;
            arguments.get(at + 1).map(String::as_str)
        };
        assert_eq!(follows("--tools"), Some(""));
        assert_eq!(follows("--permission-prompts"), Some("none"));
        assert_eq!(follows("--setting-sources"), Some(""));
        assert_eq!(follows("--mcp-config"), Some("/run/mcp.json"));
        assert_eq!(follows("--allowedTools"), Some("mcp__askarr__*"));
        assert_eq!(follows("--system-prompt-file"), Some("/run/instructions.txt"));
        assert_eq!(follows("--session-id"), Some("0190-new"));
        assert_eq!(follows("--max-turns"), Some("12"));
        for flag in ["-p", "--strict-mcp-config", "--disable-slash-commands"] {
            assert!(arguments.iter().any(|argument| argument == flag), "{flag}");
        }
        // Nothing that would lift the limits.
        for forbidden in ["--dangerously-skip-permissions", "--add-dir", "--bare"] {
            assert!(
                !arguments.iter().any(|argument| argument == forbidden),
                "{forbidden}"
            );
        }
        assert!(!arguments.iter().any(|argument| argument == "--resume"));
    }

    #[test]
    fn a_later_turn_resumes_the_session() {
        let arguments = arguments(
            Path::new("a"),
            Path::new("b"),
            "m",
            12,
            &Session::Resume("0190-old".into()),
        );
        let at = arguments.iter().position(|argument| argument == "--resume");
        assert_eq!(
            at.and_then(|at| arguments.get(at + 1)).map(String::as_str),
            Some("0190-old")
        );
        assert!(!arguments.iter().any(|argument| argument == "--session-id"));
    }

    #[test]
    fn only_the_useful_events_are_read() {
        assert_eq!(
            parse_line(
                r#"{"type":"system","subtype":"init","session_id":"s1","tools":["mcp__askarr__b","mcp__askarr__a"]}"#
            ),
            Line::Init {
                session_id: "s1".into(),
                tools: vec!["mcp__askarr__a".into(), "mcp__askarr__b".into()],
            }
        );
        assert_eq!(
            parse_line(
                r#"{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Bonjour"}}}"#
            ),
            Line::Text("Bonjour".into())
        );
        assert_eq!(
            parse_line(r#"{"type":"rate_limit_event","rate_limit_info":{"status":"rejected"}}"#),
            Line::RateLimited
        );
        assert_eq!(
            parse_line(r#"{"type":"rate_limit_event","rate_limit_info":{"status":"allowed"}}"#),
            Line::Other
        );
        assert_eq!(
            parse_line(
                r#"{"type":"result","subtype":"success","is_error":false,"result":"ok","usage":{"input_tokens":12,"output_tokens":5}}"#
            ),
            Line::Result {
                is_error: false,
                subtype: "success".into(),
                text: "ok".into(),
                usage: Usage {
                    input_tokens: Some(12),
                    output_tokens: Some(5),
                },
            }
        );
        for ignored in [
            r#"{"type":"system","subtype":"status","status":"requesting"}"#,
            r#"{"type":"stream_event","event":{"type":"message_stop"}}"#,
            r#"{"type":"something_new"}"#,
            "not json",
        ] {
            assert_eq!(parse_line(ignored), Line::Other, "{ignored}");
        }
    }

    #[test]
    fn the_search_in_reviews_may_be_there_or_not() {
        let mut tools = expected_tools();
        assert!(are_askarrs(&tools, false));
        tools.push("mcp__askarr__search_reviews".into());
        tools.sort();
        assert!(are_askarrs(&tools, false));
        tools.push("Bash".into());
        assert!(!are_askarrs(&tools, false));
        assert!(!are_askarrs(&["mcp__askarr__search_titles".to_owned()], false));
    }

    #[test]
    fn a_review_interview_has_no_tools_at_all() {
        assert!(are_askarrs(&[], true));
        assert!(!are_askarrs(&expected_tools(), true));
        assert!(!are_askarrs(&["Bash".to_owned()], true));
        // A conversation to find something to watch needs its tools.
        assert!(!are_askarrs(&[], false));
    }

    #[test]
    fn the_tools_expected_are_askarrs() {
        assert_eq!(
            expected_tools(),
            [
                "mcp__askarr__check_library",
                "mcp__askarr__get_taste_profile",
                "mcp__askarr__get_title",
                "mcp__askarr__get_watch_history",
                "mcp__askarr__propose_titles",
                "mcp__askarr__search_titles",
            ]
        );
    }
}
