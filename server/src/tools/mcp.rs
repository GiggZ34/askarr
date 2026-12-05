//! The tools served to the agent programs over MCP (Model Context Protocol), as JSON-RPC
//! on one HTTP route (docs/conception/03-agent.md, section 3.1).
//!
//! The route is meant for a listener bound to the loopback address. It answers only to a
//! local caller that holds the token of a turn in progress
//! (docs/conception/07-securite.md, test 10).

use std::{net::SocketAddr, sync::Arc};

use axum::{
    Json, Router,
    extract::{ConnectInfo, Request, State},
    http::{HeaderMap, StatusCode, header::AUTHORIZATION},
    response::{IntoResponse, Response},
    routing::post,
};
use serde_json::{Value, json};

use super::ToolBox;

pub const PATH: &str = "/mcp";
/// Name of the server in the agent program's configuration: tools appear to the model as
/// `mcp__askarr__<tool>`.
pub const SERVER_NAME: &str = "askarr";

const SUPPORTED_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];
const MAX_BODY_BYTES: usize = 256 * 1024;

const METHOD_NOT_FOUND: i32 = -32601;
const INVALID_REQUEST: i32 = -32600;
const INVALID_PARAMS: i32 = -32602;

pub fn router(tools: Arc<ToolBox>) -> Router {
    Router::new().route(PATH, post(handle)).with_state(tools)
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;
    scheme.eq_ignore_ascii_case("bearer").then(|| token.trim())
}

fn result(id: &Value, result: Value) -> Response {
    Json(json!({ "jsonrpc": "2.0", "id": id, "result": result })).into_response()
}

fn error(id: &Value, code: i32, message: &str) -> Response {
    Json(json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })).into_response()
}

async fn handle(State(tools): State<Arc<ToolBox>>, request: Request) -> Response {
    // No address means the caller cannot be placed: refused like a remote one.
    let local = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .is_some_and(|ConnectInfo(address)| address.ip().is_loopback());
    if !local {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(token) = bearer(request.headers()).map(str::to_owned) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    if !tools.knows(&token) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Ok(bytes) = axum::body::to_bytes(request.into_body(), MAX_BODY_BYTES).await else {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };
    let Ok(message) = serde_json::from_slice::<Value>(&bytes) else {
        return error(&Value::Null, INVALID_REQUEST, "The body is not JSON.");
    };
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        return error(&Value::Null, INVALID_REQUEST, "One JSON-RPC request is expected.");
    };
    // A message without an id is a notification: it gets no answer.
    let Some(id) = message.get("id") else {
        return StatusCode::ACCEPTED.into_response();
    };
    let params = message.get("params").cloned().unwrap_or(Value::Null);

    match method {
        "initialize" => {
            let asked = params.get("protocolVersion").and_then(Value::as_str);
            let version = asked
                .filter(|version| SUPPORTED_VERSIONS.contains(version))
                .unwrap_or(SUPPORTED_VERSIONS[0]);
            result(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": SERVER_NAME, "version": env!("CARGO_PKG_VERSION") },
                }),
            )
        }
        "ping" => result(id, json!({})),
        "tools/list" => {
            let listed: Vec<Value> = tools
                .offered(&token)
                .into_iter()
                .map(|tool| {
                    json!({
                        "name": tool.name,
                        "description": tool.description,
                        "inputSchema": tool.input_schema,
                        "annotations": { "readOnlyHint": tool.read_only },
                    })
                })
                .collect();
            result(id, json!({ "tools": listed }))
        }
        "tools/call" => {
            let Some(name) = params.get("name").and_then(Value::as_str) else {
                return error(id, INVALID_PARAMS, "name: required.");
            };
            let input = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match tools.call(&token, name, input).await {
                Ok(output) => result(
                    id,
                    json!({
                        "content": [{ "type": "text", "text": output.text }],
                        "isError": !output.ok,
                    }),
                ),
                // The turn ended while the call was on its way.
                Err(_) => StatusCode::UNAUTHORIZED.into_response(),
            }
        }
        _ => error(id, METHOD_NOT_FOUND, "Unknown method."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bearer_token_is_read_from_the_header() {
        let mut headers = HeaderMap::new();
        assert_eq!(bearer(&headers), None);
        headers.insert(AUTHORIZATION, "Bearer abc".parse().unwrap());
        assert_eq!(bearer(&headers), Some("abc"));
        headers.insert(AUTHORIZATION, "Basic abc".parse().unwrap());
        assert_eq!(bearer(&headers), None);
    }
}
