//! Test harness: a server on a fresh database, with the fake services.
//!
//! The database is SQLite in a temporary directory, unless `ASKARR_TEST_DATABASE_URL`
//! points at a PostgreSQL or MySQL server: then each test gets its own new database
//! there, so tests can run in parallel.

#![allow(dead_code)]

use askarr::store::entities::tool_call;
use askarr::{
    app::AppState,
    config::Config,
    devfakes::{self, FakeServices},
    http,
};
use axum::{
    Router,
    body::Body,
    http::{Method, Request, StatusCode},
};
use http_body_util::BodyExt;
use sea_orm::{ColumnTrait, ConnectionTrait, Database, EntityTrait, QueryFilter, QueryOrder};
use serde_json::Value;
use tempfile::TempDir;
use tower::ServiceExt;

pub const APP_VERSION: &str = "0.1.0";

pub struct TestApp {
    pub state: AppState,
    pub router: Router,
    pub fakes: FakeServices,
    _dir: TempDir,
}

pub struct Response {
    pub status: StatusCode,
    #[allow(dead_code)]
    pub headers: axum::http::HeaderMap,
    pub body: Value,
    pub text: String,
}

impl TestApp {
    pub async fn new() -> Self {
        Self::with(&[]).await
    }

    /// A server started with these variables on top of the usual ones.
    #[allow(dead_code)]
    pub async fn with(variables: &[(&str, &str)]) -> Self {
        let dir = tempfile::tempdir().expect("temp dir");
        let database_url = test_database_url(&dir).await;
        let data_dir = dir.path().to_string_lossy().into_owned();
        let config = Config::from_lookup(|name| match name {
            "ASKARR_DATA_DIR" => Some(data_dir.clone()),
            "ASKARR_DATABASE_URL" => Some(database_url.clone()),
            // Lets tests choose the client address with X-Forwarded-For.
            "ASKARR_TRUST_PROXY" => Some("true".into()),
            _ => variables
                .iter()
                .find(|(variable, _)| *variable == name)
                .map(|(_, value)| (*value).to_owned()),
        })
        .expect("config");
        let fakes = devfakes::start().await.expect("fake services");
        let state = AppState::build_with(
            config,
            fakes.tmdb_base_url.clone(),
            fakes.letterboxd_base_url.clone(),
        )
        .await
        .expect("app state");
        Self {
            router: http::router(state.clone()),
            state,
            fakes,
            _dir: dir,
        }
    }

    pub async fn call(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> Response {
        self.call_from(method, path, token, body, "10.0.0.1").await
    }

    pub async fn call_from(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
        client_ip: &str,
    ) -> Response {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header("x-askarr-app-version", APP_VERSION)
            .header("x-forwarded-for", client_ip);
        if let Some(token) = token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        let request = match body {
            Some(body) => request
                .header("content-type", "application/json")
                .body(Body::from(body.to_string())),
            None => request.body(Body::empty()),
        }
        .expect("request");
        self.send(request).await
    }

    pub async fn send(&self, request: Request<Body>) -> Response {
        let response = self.router.clone().oneshot(request).await.expect("response");
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response.into_body().collect().await.expect("body").to_bytes();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Response {
            status,
            headers,
            body,
            text,
        }
    }

    pub async fn get(&self, path: &str, token: &str) -> Response {
        self.call(Method::GET, path, Some(token), None).await
    }

    pub async fn post(&self, path: &str, token: &str, body: Value) -> Response {
        self.call(Method::POST, path, Some(token), Some(body)).await
    }

    pub async fn patch(&self, path: &str, token: &str, body: Value) -> Response {
        self.call(Method::PATCH, path, Some(token), Some(body)).await
    }

    /// The tools used for an answer, in order, as `{name, ok, summary}`: the API does
    /// not show them, the database keeps them.
    pub async fn tool_calls(&self, message_id: &Value) -> Vec<Value> {
        let message_id = message_id.as_str().expect("message id");
        tool_call::Entity::find()
            .filter(tool_call::Column::MessageId.eq(message_id))
            .order_by_asc(tool_call::Column::CreatedAt)
            .order_by_asc(tool_call::Column::Id)
            .all(&self.state.db)
            .await
            .expect("tool calls")
            .into_iter()
            .map(|call| serde_json::json!({ "name": call.name, "ok": call.ok, "summary": call.summary }))
            .collect()
    }

    /// Pairs a device with a fresh code and returns its token.
    pub async fn pair(&self, name: &str) -> String {
        let code = self.state.auth.create_code("test").await.expect("code");
        let response = self.pair_with(&code.code, name, "10.0.0.2").await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
        response.body["token"].as_str().expect("token").to_owned()
    }

    pub async fn pair_with(&self, code: &str, name: &str, client_ip: &str) -> Response {
        self.call_from(
            Method::POST,
            "/api/v1/pairing",
            None,
            Some(serde_json::json!({
                "code": code,
                "deviceName": name,
                "platform": "android",
                "appVersion": APP_VERSION,
            })),
            client_ip,
        )
        .await
    }
}

async fn test_database_url(dir: &TempDir) -> String {
    let Ok(base) = std::env::var("ASKARR_TEST_DATABASE_URL") else {
        return format!("sqlite://{}?mode=rwc", dir.path().join("askarr.db").display());
    };
    let name = format!("askarr_test_{}", uuid::Uuid::now_v7().simple());
    let admin = Database::connect(&base).await.expect("test database server");
    let create = if base.starts_with("mysql") || base.starts_with("mariadb") {
        format!("CREATE DATABASE {name} CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci")
    } else {
        format!("CREATE DATABASE {name}")
    };
    admin
        .execute_unprepared(&create)
        .await
        .expect("create test database");
    let mut url = url::Url::parse(&base).expect("ASKARR_TEST_DATABASE_URL");
    url.set_path(&format!("/{name}"));
    url.to_string()
}

/// The text of the answer a turn streamed.
pub fn answer(turn: &Response) -> String {
    assert_eq!(turn.status, axum::http::StatusCode::OK, "{}", turn.text);
    turn.text
        .split("\n\n")
        .filter(|block| block.contains("event: text.delta"))
        .filter_map(|block| block.lines().find_map(|line| line.strip_prefix("data: ")))
        .map(|data| {
            serde_json::from_str::<Value>(data).expect("event data")["text"]
                .as_str()
                .unwrap_or_default()
                .to_owned()
        })
        .collect()
}

impl TestApp {
    /// The person of `token` accepts the invitation to a conversation.
    pub async fn accept_invitation(&self, token: &str, conversation: &str) {
        let accepted = self
            .post(
                &format!("/api/v1/conversations/{conversation}/invitation"),
                token,
                serde_json::json!({ "accept": true }),
            )
            .await;
        assert_eq!(accepted.status, axum::http::StatusCode::OK, "{}", accepted.text);
    }
}
