//! Driving the Claude program, tested with a stand-in script that speaks like it: what
//! Askarr starts, what it sends, how it reads the answer and follows the session.
//! No account is needed. The real program was tried by hand (docs/conception/10-essais.md).

#![cfg(unix)]

mod common;

use std::{os::unix::fs::PermissionsExt, path::Path, sync::Arc};

use askarr::{agent::claude::ClaudeBackend, devfakes, store::entities::conversation};
use axum::http::{Method, StatusCode};
use common::{Response, TestApp};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, sea_query::Expr};
use serde_json::{Value, json};
use tempfile::TempDir;

const SESSION: &str = "11111111-1111-4111-8111-111111111111";

/// Notes what it receives in files next to itself, then answers like Claude Code does.
const PROGRAM: &str = r#"#!/bin/sh
dir=$(dirname "$0")
if [ "$1" = "auth" ]; then
  if [ -f "$dir/signed-out" ]; then echo '{"loggedIn": false}'; exit 1; fi
  echo '{"loggedIn": true, "authMethod": "claude.ai"}'; exit 0
fi
printf '%s\n' "$*" >> "$dir/arguments"
printf '%s' "${ANTHROPIC_API_KEY:-none}" > "$dir/key"
cat > "$dir/message"
case "$*" in
  *"--resume gone"*) echo "No conversation found with session ID: gone" >&2; exit 1 ;;
esac
if [ -f "$dir/other-tools" ]; then
  echo '{"type":"system","subtype":"init","session_id":"11111111-1111-4111-8111-111111111111","tools":["Bash"]}'
  sleep 0.4; echo renewed > "$dir/renewed"; exit 0
fi
echo '{"type":"system","subtype":"init","session_id":"11111111-1111-4111-8111-111111111111","tools":["mcp__askarr__search_titles","mcp__askarr__get_title","mcp__askarr__get_season","mcp__askarr__check_library","mcp__askarr__get_taste_profile","mcp__askarr__get_watch_history","mcp__askarr__get_followed_reviews","mcp__askarr__propose_titles"]}'
echo '{"type":"rate_limit_event","rate_limit_info":{"status":"allowed"}}'
echo '{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Bonjour "}}}'
echo '{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"vous."}}}'
echo '{"type":"result","subtype":"success","is_error":false,"result":"Bonjour vous.","usage":{"input_tokens":12,"output_tokens":5}}'
"#;

/// Tests of this file run one at a time: on Linux, a script being written while another
/// test starts a process can be refused as "text file busy".
static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct Setup {
    app: TestApp,
    token: String,
    /// Holds the script, what it noted, and the files of the turns.
    dir: TempDir,
}

impl Setup {
    fn noted(&self, file: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(file)).unwrap_or_default()
    }

    async fn conversation(&self) -> String {
        let created = self
            .app
            .call(Method::POST, "/api/v1/conversations", Some(&self.token), None)
            .await;
        assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
        created.body["id"].as_str().expect("id").to_owned()
    }

    async fn say(&self, conversation: &str, text: &str) -> Response {
        self.app
            .post(
                &format!("/api/v1/conversations/{conversation}/messages"),
                &self.token,
                json!({ "text": text }),
            )
            .await
    }
}

async fn ready(signed_in: bool) -> Setup {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    devfakes::configure(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
    let dir = tempfile::tempdir().expect("temp dir");
    let program = dir.path().join("claude");
    std::fs::write(&program, PROGRAM).expect("script");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("executable");
    if !signed_in {
        std::fs::write(dir.path().join("signed-out"), "").expect("marker");
    }
    app.state.agent.register(Arc::new(ClaudeBackend::new(
        app.state.settings.clone(),
        program.display().to_string(),
        dir.path(),
    )));
    // The script calls no tool: the address only has to be there.
    app.state.agent.set_tools_url("http://127.0.0.1:9/mcp".into());
    Setup { app, token, dir }
}

/// The text and the last event of a turn.
fn outcome(turn: &Response) -> (String, String, Value) {
    assert_eq!(turn.status, StatusCode::OK, "{}", turn.text);
    let mut text = String::new();
    let mut last = (String::new(), Value::Null);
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
        last = (name.to_owned(), data);
    }
    (text, last.0, last.1)
}

/// What follows a flag in a line of arguments.
fn after<'a>(arguments: &'a str, flag: &str) -> Option<&'a str> {
    let rest = arguments.split_once(&format!("{flag} "))?.1;
    rest.split(' ').next()
}

#[tokio::test]
async fn a_turn_runs_the_program_and_the_next_one_resumes_its_session() {
    let _alone = ONE_AT_A_TIME.lock().await;
    let setup = ready(true).await;
    let conversation = setup.conversation().await;

    let (text, last, data) = outcome(&setup.say(&conversation, "bonjour").await);
    assert_eq!(text, "Bonjour vous.");
    assert_eq!(last, "message.completed");
    assert_eq!(data["usage"]["inputTokens"], 12);
    assert_eq!(data["usage"]["outputTokens"], 5);

    let arguments = setup.noted("arguments");
    let first = arguments.lines().next().expect("arguments");
    // An empty value follows --tools: the program keeps none of its own.
    assert!(first.contains("--tools  --strict-mcp-config"), "{first}");
    assert!(first.contains("--permission-prompts none"), "{first}");
    assert!(first.contains("--allowedTools mcp__askarr__*"), "{first}");
    assert!(first.contains("--session-id "), "{first}");
    assert_eq!(after(first, "--model"), Some("claude-opus-5-5"));
    // The file that carried the token of the turn is gone with the turn.
    let config = after(first, "--mcp-config").expect("mcp config");
    assert!(
        config.starts_with(&setup.dir.path().display().to_string()),
        "{config}"
    );
    assert!(!Path::new(config).exists(), "{config} was left behind");

    // The message travels on the standard input, with the date and the language.
    let message = setup.noted("message");
    assert!(message.starts_with("[Today is "), "{message}");
    assert!(message.ends_with("bonjour"), "{message}");
    assert!(!arguments.contains("bonjour"));
    // With a subscription, no key reaches the program.
    assert_eq!(setup.noted("key"), "none");

    outcome(&setup.say(&conversation, "et ensuite ?").await);
    let arguments = setup.noted("arguments");
    let second = arguments.lines().nth(1).expect("second turn");
    assert_eq!(after(second, "--resume"), Some(SESSION));
    assert!(!second.contains("--session-id"), "{second}");
}

#[tokio::test]
async fn a_session_that_is_gone_starts_again_with_what_askarr_kept() {
    let _alone = ONE_AT_A_TIME.lock().await;
    let setup = ready(true).await;
    let conversation = setup.conversation().await;
    outcome(&setup.say(&conversation, "Un film de science-fiction").await);
    conversation::Entity::update_many()
        .col_expr(conversation::Column::BackendSessionId, Expr::value("gone"))
        .filter(conversation::Column::Id.eq(conversation.as_str()))
        .exec(&setup.app.state.db)
        .await
        .expect("lose the session");

    let (text, last, _) = outcome(&setup.say(&conversation, "plus récent").await);
    assert_eq!(last, "message.completed");
    assert_eq!(text, "Bonjour vous.");

    let arguments = setup.noted("arguments");
    let runs: Vec<&str> = arguments.lines().collect();
    assert_eq!(runs.len(), 3, "{arguments}");
    assert_eq!(after(runs[1], "--resume"), Some("gone"));
    assert!(runs[2].contains("--session-id "), "{}", runs[2]);
    let message = setup.noted("message");
    assert!(message.contains("Earlier in this conversation"), "{message}");
    assert!(
        message.contains("- Person: Un film de science-fiction"),
        "{message}"
    );
    assert!(message.contains("- You: Bonjour vous."), "{message}");
    assert!(message.ends_with("plus récent"), "{message}");
}

#[tokio::test]
async fn a_program_that_is_signed_out_takes_no_conversation() {
    let _alone = ONE_AT_A_TIME.lock().await;
    let setup = ready(false).await;

    let created = setup
        .app
        .call(Method::POST, "/api/v1/conversations", Some(&setup.token), None)
        .await;
    assert_eq!(created.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(created.body["error"]["code"], "setting_missing");
    let status = setup.app.get("/api/v1/server/status", &setup.token).await;
    assert_eq!(
        status.body["providers"]["claude"],
        json!({ "installed": true, "connected": false, "mode": "subscription", "defaultModel": "claude-opus-5-5" })
    );
    assert_eq!(setup.noted("arguments"), "");
}

#[tokio::test]
async fn the_api_key_mode_gives_the_key_to_the_program_and_to_nothing_else() {
    let _alone = ONE_AT_A_TIME.lock().await;
    // Signed out: in this mode the key is what connects.
    let setup = ready(false).await;

    let changed = setup
        .app
        .patch(
            "/api/v1/settings/claude",
            &setup.token,
            json!({ "mode": "api_key", "apiKey": "sk-test-secret", "defaultModel": "claude-haiku-5-5" }),
        )
        .await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.text);
    assert_eq!(
        changed.body["claude"],
        json!({ "mode": "api_key", "defaultModel": "claude-haiku-5-5", "apiKey": { "isSet": true } })
    );
    assert!(!changed.text.contains("sk-test-secret"));

    let conversation = setup.conversation().await;
    let (text, last, _) = outcome(&setup.say(&conversation, "bonjour").await);
    assert_eq!(
        (text.as_str(), last.as_str()),
        ("Bonjour vous.", "message.completed")
    );
    assert_eq!(setup.noted("key"), "sk-test-secret");
    let arguments = setup.noted("arguments");
    assert_eq!(after(&arguments, "--model"), Some("claude-haiku-5-5"));
    assert!(!arguments.contains("sk-test-secret"));

    let bad = setup
        .app
        .patch(
            "/api/v1/settings/claude",
            &setup.token,
            json!({ "defaultModel": "two words" }),
        )
        .await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_program_refused_as_it_starts_is_not_cut_while_it_renews_its_sign_in() {
    let _alone = ONE_AT_A_TIME.lock().await;
    let setup = ready(true).await;
    let conversation = setup.conversation().await;
    // The program comes with tools that are not Askarr's, and is busy with its sign-in.
    std::fs::write(setup.dir.path().join("other-tools"), "").expect("marker");

    let (_, last, data) = outcome(&setup.say(&conversation, "bonjour").await);
    assert_eq!(last, "message.failed");
    assert_eq!(data["code"], "provider_unavailable");

    // Killed on the spot, it would never write this: its owner would be signed out.
    let renewed = setup.dir.path().join("renewed");
    let limit = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !renewed.exists() && std::time::Instant::now() < limit {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(renewed.exists());
}
