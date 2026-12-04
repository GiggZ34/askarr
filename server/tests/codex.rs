//! Driving the Codex program, tested with a stand-in script that speaks like it: what
//! Askarr starts, what it sends, how it reads the answer, follows the thread, signs in
//! and stops a turn that leaves Askarr's tools.
//! No account is needed. The real program was tried by hand (docs/conception/10-essais.md).

#![cfg(unix)]

mod common;

use std::{os::unix::fs::PermissionsExt, sync::Arc, time::Duration};

use askarr::{
    agent::{
        claude::ClaudeBackend,
        codex::CodexBackend,
        fake::{FakeBackend, Scenario},
    },
    devfakes,
    store::entities::conversation,
};
use axum::http::{Method, StatusCode};
use common::{Response, TestApp};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, sea_query::Expr};
use serde_json::{Value, json};
use tempfile::TempDir;

/// Notes what it receives in files next to itself, then answers like `codex app-server`:
/// one JSON message per line, the answer to a request carrying its id.
const PROGRAM: &str = r#"#!/bin/sh
dir=$(dirname "$0")
case "$*" in
  "--version") echo "codex-cli 0.173.0"; exit 0 ;;
  *"login status")
    if [ -f "$dir/signed-out" ]; then echo "Not logged in" >&2; exit 1; fi
    echo "Logged in using ChatGPT" >&2; exit 0 ;;
esac
printf '%s\n' "$*" >> "$dir/arguments"
printf '%s' "${ASKARR_TOOLS_TOKEN:-none}" > "$dir/token"
printf '%s' "${OPENAI_API_KEY:-none}" > "$dir/key"
printf '%s' "$CODEX_HOME" > "$dir/home"
thread='{"thread":{"id":"thread-1"},"model":"gpt-6.2-sol"}'
while IFS= read -r line; do
  printf '%s\n' "$line" >> "$dir/received"
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9][0-9]*\).*/\1/p')
  method=$(printf '%s' "$line" | sed -n 's/.*"method":"\([^"]*\)".*/\1/p')
  case "$method" in
    initialize) echo "{\"id\":$id,\"result\":{\"userAgent\":\"stand-in\"}}" ;;
    account/login/start)
      case "$line" in
        *chatgptDeviceCode*)
          page="https://auth.example/device"
          if [ -f "$dir/plain-page" ]; then page="http://auth.example/device"; fi
          echo "{\"id\":$id,\"result\":{\"type\":\"chatgptDeviceCode\",\"loginId\":\"l1\",\"userCode\":\"ABCD-12345\",\"verificationUrl\":\"$page\"}}"
          if [ -f "$dir/login-succeeds" ]; then
            rm -f "$dir/signed-out"
            echo '{"method":"account/login/completed","params":{"loginId":"l1","success":true,"error":null}}'
          fi
          if [ -f "$dir/login-fails" ]; then
            echo '{"method":"account/login/completed","params":{"loginId":"l1","success":false,"error":"access denied"}}'
          fi ;;
        *) echo "{\"id\":$id,\"result\":{\"type\":\"apiKey\"}}" ;;
      esac ;;
    account/logout) : > "$dir/signed-out"; echo "{\"id\":$id,\"result\":{}}" ;;
    model/list)
      echo "{\"id\":$id,\"result\":{\"data\":[{\"id\":\"gpt-6.2-sol\",\"displayName\":\"GPT-6.2-Sol\",\"description\":\"Fast\",\"hidden\":false,\"isDefault\":true},{\"id\":\"gpt-internal\",\"displayName\":\"Internal\",\"description\":\"\",\"hidden\":true,\"isDefault\":false},{\"id\":\"gpt-6-luna\",\"displayName\":\"GPT-6-Luna\",\"description\":\"\",\"hidden\":false,\"isDefault\":false}]}}" ;;
    thread/resume)
      case "$line" in
        *'"threadId":"gone"'*) echo "{\"id\":$id,\"error\":{\"code\":-32600,\"message\":\"no rollout found\"}}" ;;
        *) echo "{\"id\":$id,\"result\":$thread}" ;;
      esac ;;
    thread/start) echo "{\"id\":$id,\"result\":$thread}" ;;
    turn/start)
      echo "{\"id\":$id,\"result\":{\"turn\":{\"id\":\"turn-1\",\"status\":\"inProgress\",\"items\":[]}}}"
      echo '{"method":"turn/started","params":{}}'
      if [ -f "$dir/runs-a-command" ]; then
        echo '{"method":"item/started","params":{"item":{"type":"commandExecution","id":"c1","command":"id"}}}'
        sleep 30
      fi
      if [ -f "$dir/asks-an-approval" ]; then
        echo '{"id":"a1","method":"item/fileChange/requestApproval","params":{}}'
        sleep 30
      fi
      echo '{"method":"item/started","params":{"item":{"type":"reasoning","id":"r1"}}}'
      echo '{"method":"item/started","params":{"item":{"type":"mcpToolCall","id":"m1","server":"askarr","tool":"search_titles"}}}'
      echo '{"method":"item/agentMessage/delta","params":{"delta":"Bonjour "}}'
      echo '{"method":"thread/tokenUsage/updated","params":{"tokenUsage":{"last":{"inputTokens":10,"outputTokens":2}}}}'
      echo '{"method":"item/agentMessage/delta","params":{"delta":"vous."}}'
      echo '{"method":"thread/tokenUsage/updated","params":{"tokenUsage":{"last":{"inputTokens":2,"outputTokens":3}}}}'
      if [ -f "$dir/limit-reached" ]; then
        echo '{"method":"turn/completed","params":{"turn":{"id":"turn-1","status":"failed","error":{"message":"You have hit your usage limit.","codexErrorInfo":"usageLimitExceeded"}}}}'
      else
        echo '{"method":"turn/completed","params":{"turn":{"id":"turn-1","status":"completed"}}}'
      fi ;;
  esac
done
"#;

/// Tests of this file run one at a time: on Linux, a script being written while another
/// test starts a process can be refused as "text file busy".
static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct Setup {
    app: TestApp,
    token: String,
    /// Holds the script, what it noted, and the folders of the program.
    dir: TempDir,
}

impl Setup {
    fn noted(&self, file: &str) -> String {
        std::fs::read_to_string(self.dir.path().join(file)).unwrap_or_default()
    }

    /// Makes the stand-in behave another way from now on.
    fn mark(&self, marker: &str) {
        std::fs::write(self.dir.path().join(marker), "").expect("marker");
    }

    /// The requests of one method the program received, in order.
    fn received(&self, method: &str) -> Vec<Value> {
        self.noted("received")
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
            .filter(|message| message["method"] == method)
            .collect()
    }

    async fn conversation(&self) -> String {
        let created = self
            .app
            .post(
                "/api/v1/conversations",
                &self.token,
                json!({ "provider": "openai" }),
            )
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

    async fn get(&self, path: &str) -> Response {
        self.app.get(&format!("/api/v1{path}"), &self.token).await
    }
}

async fn ready() -> Setup {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    devfakes::configure(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
    let dir = tempfile::tempdir().expect("temp dir");
    let program = dir.path().join("codex");
    std::fs::write(&program, PROGRAM).expect("script");
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("executable");
    app.state.agent.register(Arc::new(CodexBackend::new(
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

#[tokio::test]
async fn a_turn_runs_the_program_and_the_next_one_resumes_its_thread() {
    let _alone = ONE_AT_A_TIME.lock().await;
    let setup = ready().await;
    let conversation = setup.conversation().await;

    let (text, event, data) = outcome(&setup.say(&conversation, "Un film pour ce soir ?").await);
    assert_eq!(text, "Bonjour vous.");
    assert_eq!(event, "message.completed", "{data}");

    // Started as an app server, without its own tools, with Askarr's tools server.
    let arguments = setup.noted("arguments");
    for expected in [
        "app-server",
        "features.shell_tool=false",
        "features.apps=false",
        "mcp_servers.askarr.url=\"http://127.0.0.1:9/mcp\"",
        "mcp_servers.askarr.default_tools_approval_mode=\"approve\"",
    ] {
        assert!(
            arguments.contains(expected),
            "{expected} is missing from {arguments}"
        );
    }
    // The token of the turn travels in the environment, never as an argument.
    let turn_token = setup.noted("token");
    assert!(turn_token.len() > 20, "{turn_token}");
    assert!(!arguments.contains(&turn_token));
    assert_eq!(setup.noted("key"), "none");
    assert!(setup.noted("home").ends_with("providers/codex/subscription"));

    // A new thread: read-only, never an approval, Askarr's instructions.
    let started = setup.received("thread/start");
    assert_eq!(started.len(), 1);
    assert_eq!(started[0]["params"]["sandbox"], "read-only");
    assert_eq!(started[0]["params"]["approvalPolicy"], "never");
    assert!(
        started[0]["params"]["baseInstructions"]
            .as_str()
            .is_some_and(|instructions| instructions.starts_with("You are Askarr"))
    );
    let message = setup.received("turn/start")[0]["params"]["input"][0]["text"]
        .as_str()
        .expect("message")
        .to_owned();
    assert!(message.starts_with("[Today is "), "{message}");
    assert!(message.contains("The app is set to French"), "{message}");
    assert!(message.ends_with("Un film pour ce soir ?"), "{message}");

    // The tokens of every request to the model are added up.
    assert_eq!(data["usage"]["inputTokens"], 12, "{data}");
    assert_eq!(data["usage"]["outputTokens"], 5);
    let detail = setup.get(&format!("/conversations/{conversation}")).await;
    assert_eq!(detail.body["messages"][1]["text"], "Bonjour vous.");

    // The second turn goes on in the same thread.
    let (_, event, _) = outcome(&setup.say(&conversation, "Et une série ?").await);
    assert_eq!(event, "message.completed");
    let resumed = setup.received("thread/resume");
    assert_eq!(resumed.len(), 1);
    assert_eq!(resumed[0]["params"]["threadId"], "thread-1");
    assert_eq!(setup.received("thread/start").len(), 1);
}

#[tokio::test]
async fn a_thread_that_is_gone_starts_again_with_a_recap() {
    let _alone = ONE_AT_A_TIME.lock().await;
    let setup = ready().await;
    let conversation = setup.conversation().await;
    outcome(&setup.say(&conversation, "Un film de science-fiction ?").await);
    conversation::Entity::update_many()
        .col_expr(conversation::Column::BackendSessionId, Expr::value("gone"))
        .filter(conversation::Column::Id.eq(conversation.clone()))
        .exec(&setup.app.state.db)
        .await
        .expect("update");

    let (text, event, _) = outcome(&setup.say(&conversation, "Et plus récent ?").await);
    assert_eq!(
        (text.as_str(), event.as_str()),
        ("Bonjour vous.", "message.completed")
    );
    // Resuming failed, so a second thread was started and told what was said before.
    assert_eq!(setup.received("thread/start").len(), 2);
    let turns = setup.received("turn/start");
    let message = turns.last().expect("turn")["params"]["input"][0]["text"]
        .as_str()
        .expect("message");
    assert!(message.contains("Un film de science-fiction ?"), "{message}");
    assert!(message.ends_with("Et plus récent ?"), "{message}");
}

#[tokio::test]
async fn a_turn_that_leaves_askarrs_tools_is_stopped_at_once() {
    let _alone = ONE_AT_A_TIME.lock().await;
    for (marker, said) in [
        ("runs-a-command", "commandExecution"),
        ("asks-an-approval", "item/fileChange/requestApproval"),
    ] {
        let setup = ready().await;
        setup.mark(marker);
        let conversation = setup.conversation().await;
        let started = std::time::Instant::now();
        let (text, event, data) = outcome(&setup.say(&conversation, "Lance la commande id.").await);
        // The stand-in would wait 30 seconds: Askarr did not.
        assert!(started.elapsed() < Duration::from_secs(10), "{marker}");
        assert_eq!(event, "message.failed", "{marker}: {data}");
        assert_eq!(data["code"], "provider_unavailable", "{marker}");
        assert_eq!(text, "", "{marker}");
        let detail = setup.get(&format!("/conversations/{conversation}")).await;
        assert_eq!(detail.body["messages"][1]["status"], "error", "{marker}: {said}");
    }
}

#[tokio::test]
async fn without_a_default_the_connected_provider_is_taken() {
    let _alone = ONE_AT_A_TIME.lock().await;
    let setup = ready().await;
    // OpenAI is there but signed out; Claude answers.
    setup.mark("signed-out");
    setup.app.state.agent.register(Arc::new(FakeBackend::playing(
        setup.app.state.tools.clone(),
        Scenario::default(),
    )));
    let created = setup
        .app
        .post("/api/v1/conversations", &setup.token, json!({}))
        .await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    assert_eq!(created.body["provider"], "claude");
}

#[tokio::test]
async fn a_usage_limit_is_reported_as_such() {
    let _alone = ONE_AT_A_TIME.lock().await;
    let setup = ready().await;
    setup.mark("limit-reached");
    let conversation = setup.conversation().await;
    let (_, event, data) = outcome(&setup.say(&conversation, "Un film ?").await);
    assert_eq!(event, "message.failed");
    assert_eq!(data["code"], "provider_rate_limited", "{data}");
}

#[tokio::test]
async fn an_api_key_is_given_to_the_program_in_its_own_folder() {
    let _alone = ONE_AT_A_TIME.lock().await;
    let setup = ready().await;
    let saved = setup
        .app
        .patch(
            "/api/v1/settings/openai",
            &setup.token,
            json!({ "mode": "api_key", "apiKey": "sk-test-key", "defaultModel": "gpt-6-luna" }),
        )
        .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
    assert_eq!(saved.body["openai"]["mode"], "api_key");
    assert_eq!(saved.body["openai"]["apiKey"]["isSet"], true);
    assert!(!saved.text.contains("sk-test-key"));

    let status = setup.get("/server/status").await;
    let openai = &status.body["providers"]["openai"];
    assert_eq!(openai["connected"], true, "{openai}");
    assert_eq!(openai["mode"], "api_key");
    assert_eq!(openai["defaultModel"], "gpt-6-luna");

    let conversation = setup.conversation().await;
    let (_, event, data) = outcome(&setup.say(&conversation, "Un film ?").await);
    assert_eq!(event, "message.completed", "{data}");
    let login = setup.received("account/login/start");
    assert_eq!(
        login[0]["params"],
        json!({ "type": "apiKey", "apiKey": "sk-test-key" })
    );
    assert_eq!(setup.received("thread/start")[0]["params"]["model"], "gpt-6-luna");
    // Its own folder, so that the key never replaces the sign-in of a subscription; and
    // never in the environment or the arguments.
    assert!(setup.noted("home").ends_with("providers/codex/api-key"));
    assert_eq!(setup.noted("key"), "none");
    assert!(!setup.noted("arguments").contains("sk-test-key"));
}

#[tokio::test]
async fn the_models_come_from_the_program() {
    let _alone = ONE_AT_A_TIME.lock().await;
    let setup = ready().await;
    setup.app.state.agent.register(Arc::new(ClaudeBackend::new(
        setup.app.state.settings.clone(),
        "no-such-program".into(),
        setup.dir.path(),
    )));

    let openai = setup.get("/providers/openai/models").await;
    assert_eq!(openai.status, StatusCode::OK, "{}", openai.text);
    // The hidden model is left out.
    assert_eq!(
        openai.body["items"],
        json!([
            { "id": "gpt-6.2-sol", "name": "GPT-6.2-Sol", "description": "Fast", "isDefault": true },
            { "id": "gpt-6-luna", "name": "GPT-6-Luna", "description": null, "isDefault": false },
        ])
    );

    // Claude has no list to ask for: a fixed one, which needs no program.
    let claude = setup.get("/providers/claude/models").await;
    let ids: Vec<&str> = claude.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|model| model["id"].as_str())
        .collect();
    assert_eq!(ids, ["claude-opus-5-5", "claude-sonnet-5-5", "claude-haiku-5-5"]);

    assert_eq!(
        setup.get("/providers/mistral/models").await.status,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn the_owner_signs_in_with_a_code_shown_by_the_app() {
    let _alone = ONE_AT_A_TIME.lock().await;
    let setup = ready().await;
    setup.mark("signed-out");
    let status = setup.get("/server/status?refresh=true").await;
    let openai = &status.body["providers"]["openai"];
    assert_eq!(
        (&openai["installed"], &openai["connected"]),
        (&json!(true), &json!(false))
    );

    // A code, and the page of OpenAI where it is entered.
    let login = "/api/v1/providers/openai/login";
    let started = setup.app.post(login, &setup.token, json!({})).await;
    assert_eq!(started.status, StatusCode::OK, "{}", started.text);
    assert_eq!(started.body["status"], "pending");
    assert_eq!(started.body["userCode"], "ABCD-12345");
    assert_eq!(started.body["verificationUrl"], "https://auth.example/device");
    assert!(started.body["expiresAt"].is_string());
    assert_eq!(
        setup.get("/providers/openai/login").await.body["status"],
        "pending"
    );

    // Given up: nothing waits any more.
    let cancelled = setup
        .app
        .call(Method::DELETE, login, Some(&setup.token), None)
        .await;
    assert_eq!(cancelled.status, StatusCode::NO_CONTENT);
    assert_eq!(setup.get("/providers/openai/login").await.body["status"], "none");

    // Refused by OpenAI.
    setup.mark("login-fails");
    setup.app.post(login, &setup.token, json!({})).await;
    let refused = wait_for(&setup, "failed").await;
    assert_eq!(refused["error"], "access denied");
    std::fs::remove_file(setup.dir.path().join("login-fails")).expect("marker");

    // Entered on OpenAI's site: the provider is connected.
    setup.mark("login-succeeds");
    setup.app.post(login, &setup.token, json!({})).await;
    wait_for(&setup, "none").await;
    let status = setup.get("/server/status").await;
    assert_eq!(status.body["providers"]["openai"]["connected"], true);

    // And signed out again.
    let out = setup
        .app
        .post("/api/v1/providers/openai/logout", &setup.token, json!({}))
        .await;
    assert_eq!(out.status, StatusCode::NO_CONTENT, "{}", out.text);
    let status = setup.get("/server/status").await;
    assert_eq!(status.body["providers"]["openai"]["connected"], false);
}

/// Reads the sign-in until it reaches a state, for at most a few seconds.
async fn wait_for(setup: &Setup, status: &str) -> Value {
    for _ in 0..50 {
        let login = setup.get("/providers/openai/login").await;
        if login.body["status"] == status {
            return login.body;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the sign-in never became {status}");
}

#[tokio::test]
async fn a_sign_in_page_that_is_not_https_is_not_passed_on() {
    let _alone = ONE_AT_A_TIME.lock().await;
    let setup = ready().await;
    setup.mark("signed-out");
    setup.mark("plain-page");
    let refused = setup
        .app
        .post("/api/v1/providers/openai/login", &setup.token, json!({}))
        .await;
    assert_eq!(refused.status, StatusCode::BAD_GATEWAY, "{}", refused.text);
    assert_eq!(refused.body["error"]["code"], "provider_unavailable");
    assert!(!refused.text.contains("http://auth.example"), "{}", refused.text);
    assert_eq!(setup.get("/providers/openai/login").await.body["status"], "none");
}

#[tokio::test]
async fn claude_cannot_be_signed_in_to_from_the_app() {
    let _alone = ONE_AT_A_TIME.lock().await;
    let setup = ready().await;
    setup.app.state.agent.register(Arc::new(ClaudeBackend::new(
        setup.app.state.settings.clone(),
        "no-such-program".into(),
        setup.dir.path(),
    )));
    let refused = setup
        .app
        .post("/api/v1/providers/claude/login", &setup.token, json!({}))
        .await;
    assert_eq!(
        refused.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        refused.text
    );
    assert_eq!(refused.body["error"]["code"], "login_not_supported");
}
