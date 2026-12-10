//! Shared MCP tool plumbing: credential access, scope enforcement, auditing,
//! and the bridge that runs an existing Harbinger handler and returns its JSON
//! payload.
//!
//! Tools never reimplement library behavior. They call the same handlers and
//! functions the web surface calls, so a tool result and the corresponding API
//! response can never drift (`@rules.dry`).

use super::auth::{McpCredentials, McpScope};
use crate::harbinger::AppState;
use axum::response::Response;
use rmcp::{RoleServer, model::CallToolResult, service::RequestContext};
use serde_json::{Value, json};

pub(crate) mod debug;
pub(crate) mod manage;
pub(crate) mod observe;
pub(crate) mod subtitles;

/// Largest response body a tool will read back from a handler.
const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;

/// The credentials the `/mcp` gate verified for this request. `rmcp` copies the
/// HTTP request extensions into the MCP request context.
pub(crate) fn credentials(context: &RequestContext<RoleServer>) -> Option<McpCredentials> {
    let parts = context.extensions.get::<axum::http::request::Parts>()?;
    parts.extensions.get::<McpCredentials>().cloned()
}

/// A tool-level denial: the call was valid, but this token may not run it. The
/// message reaches the caller, unlike a protocol error.
pub(crate) fn denied(scope: McpScope) -> CallToolResult {
    CallToolResult::error(vec![rmcp::model::ContentBlock::text(format!(
        "This MCP token does not have the '{}' scope required by that tool. Create a token with that scope in Settings → Integrations.",
        scope.as_str()
    ))])
}

pub(crate) fn require(
    context: &RequestContext<RoleServer>,
    scope: McpScope,
) -> Result<Option<McpCredentials>, CallToolResult> {
    match credentials(context) {
        Some(credentials) if credentials.scope.allows(scope) => Ok(Some(credentials)),
        _ => Err(denied(scope)),
    }
}

/// A successful tool result: a short human line plus the JSON payload.
pub(crate) fn ok(summary: &str, value: &Value) -> CallToolResult {
    CallToolResult::success(vec![rmcp::model::ContentBlock::text(format!(
        "{summary}\n{}",
        serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
    ))])
}

/// A tool-level failure the caller can act on.
pub(crate) fn failed(summary: &str) -> CallToolResult {
    CallToolResult::error(vec![rmcp::model::ContentBlock::text(summary.to_owned())])
}

/// Record the invocation in the audit log.
pub(crate) fn audit(
    state: &AppState,
    context: &RequestContext<RoleServer>,
    tool: &str,
    arguments: &Value,
    ok: bool,
    detail: &str,
) {
    super::auth::record_audit(state, credentials(context).as_ref(), tool, arguments, ok, detail);
}

/// Run an existing handler and read its JSON body. Handlers stay the single
/// implementation of each behavior; MCP is only another caller.
pub(crate) async fn handler_json<F>(future: F) -> (u16, Value)
where
    F: std::future::Future<Output = Response>,
{
    let response = future.await;
    let status = response.status().as_u16();
    let body = axum::body::to_bytes(response.into_body(), MAX_BODY_BYTES)
        .await
        .unwrap_or_default();
    let value = serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null);
    (status, value)
}

/// Run a handler whose body is text or VTT instead of JSON, keeping its status
/// so a tool can report the handler's own error message.
pub(crate) async fn handler_text<F>(future: F) -> (u16, String)
where
    F: std::future::Future<Output = Response>,
{
    let response = future.await;
    let status = response.status().as_u16();
    let body = axum::body::to_bytes(response.into_body(), MAX_BODY_BYTES)
        .await
        .unwrap_or_default();
    (status, String::from_utf8_lossy(&body).into_owned())
}

/// The standard shape every diagnostics tool returns: a payload that is always
/// present, plus an `omissions` list naming what was deliberately left out.
pub(crate) fn section(value: Value, omissions: Vec<Value>) -> Value {
    let mut object = match value {
        Value::Object(object) => object,
        other => {
            let mut wrapped = serde_json::Map::new();
            wrapped.insert("value".to_owned(), other);
            wrapped
        }
    };
    object.insert("omissions".to_owned(), Value::Array(omissions));
    Value::Object(object)
}

pub(crate) fn omitted(item: &str, reason: &str) -> Value {
    json!({ "item": item, "reason": reason })
}

