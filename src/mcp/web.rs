//! Token and audit management for the MCP endpoint, served on the web surface
//! behind the admin login. The endpoint itself speaks MCP; these routes are
//! ordinary Harbinger JSON APIs so the Settings page can manage access.

use super::auth::{self, McpScope};
use crate::harbinger::{AppState, USER_ID, save_config};
use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
pub(crate) struct CreateTokenForm {
    pub(crate) name: String,
    pub(crate) scope: String,
}

#[derive(Deserialize)]
pub(crate) struct ScopeForm {
    pub(crate) scope: String,
}

#[derive(Deserialize)]
pub(crate) struct EnabledForm {
    pub(crate) enabled: bool,
}

#[derive(Deserialize)]
pub(crate) struct AuditQuery {
    pub(crate) limit: Option<usize>,
}

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/web/mcp", get(status))
        .route("/api/web/mcp/tokens", post(create_token))
        .route("/api/web/mcp/tokens/:id/revoke", post(revoke_token))
        .route("/api/web/mcp/tokens/:id/scope", post(set_scope))
        .route("/api/web/mcp/tokens/:id/reinstate", post(reinstate_token))
        .route("/api/web/mcp/tokens/:id/delete", post(delete_token))
        .route("/api/web/mcp/enabled", post(set_enabled))
        .route("/api/web/mcp/audit", get(audit))
        .route("/api/web/mcp/confirmations", get(confirmations))
        .route("/api/web/mcp/confirmations/:id/approve", post(approve_confirmation))
        .route("/api/web/mcp/confirmations/:id/deny", post(deny_confirmation))
        .route("/api/web/ui-errors", post(report_ui_error))
}

/// Browser-side error capture. The SPA posts here; the ring is bounded and
/// deduplicated, so this accepts unauthenticated reports without becoming a
/// write amplifier.
async fn report_ui_error(Json(report): Json<super::uerrors::UiErrorReport>) -> Response {
    if report.message.trim().is_empty() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    super::uerrors::record(report);
    StatusCode::NO_CONTENT.into_response()
}

async fn confirmations(State(state): State<AppState>) -> Response {
    match auth::list_confirmations(&state) {
        Ok(pending) => Json(json!({ "confirmations": pending })).into_response(),
        Err(error) => error_response(&error),
    }
}

async fn approve_confirmation(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    decide(state, id, true).await
}

async fn deny_confirmation(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    decide(state, id, false).await
}

async fn decide(state: AppState, id: String, approve: bool) -> Response {
    match auth::decide_confirmation(&state, &id, approve) {
        Ok(()) => Json(json!({ "decided": approve })).into_response(),
        Err(error) => error_response(&error),
    }
}

async fn status(State(state): State<AppState>) -> Response {
    match auth::list_tokens(&state) {
        Ok(tokens) => Json(json!({
            "enabled": auth::enabled(&state),
            "tokens": tokens,
            "scopes": ["read", "manage", "admin"],
        }))
        .into_response(),
        Err(error) => error_response(&error),
    }
}

async fn create_token(
    State(state): State<AppState>,
    Json(form): Json<CreateTokenForm>,
) -> Response {
    let Some(scope) = McpScope::parse(&form.scope) else {
        return error_response("Scope must be read, manage, or admin.");
    };
    match auth::create_token(&state, &form.name, scope, USER_ID) {
        Ok((token, record)) => {
            // The plaintext is returned once and never stored.
            Json(json!({ "token": token, "record": record })).into_response()
        }
        Err(error) => error_response(&error),
    }
}

async fn reinstate_token(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match auth::reinstate_token(&state, &id) {
        Ok(()) => Json(json!({ "reinstate": true })).into_response(),
        Err(error) => error_response(&error),
    }
}

async fn delete_token(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match auth::delete_token(&state, &id) {
        Ok(()) => Json(json!({ "deleted": true })).into_response(),
        Err(error) => error_response(&error),
    }
}

async fn revoke_token(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    match auth::revoke_token(&state, &id) {
        Ok(()) => Json(json!({ "revoked": true })).into_response(),
        Err(error) => error_response(&error),
    }
}

async fn set_scope(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(form): Json<ScopeForm>,
) -> Response {
    let Some(scope) = McpScope::parse(&form.scope) else {
        return error_response("Scope must be read, manage, or admin.");
    };
    match auth::set_token_scope(&state, &id, scope) {
        Ok(()) => Json(json!({ "scope": scope.as_str() })).into_response(),
        Err(error) => error_response(&error),
    }
}

async fn set_enabled(State(state): State<AppState>, Json(form): Json<EnabledForm>) -> Response {
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    config.mcp_enabled = form.enabled;
    let saved = save_config(&state.config_path, &config);
    let enabled = config.mcp_enabled;
    drop(config);
    match saved {
        Ok(()) => Json(json!({ "enabled": enabled })).into_response(),
        Err(error) => error_response(&format!("Could not save the setting: {error}")),
    }
}

async fn audit(State(state): State<AppState>, Query(query): Query<AuditQuery>) -> Response {
    Json(json!({ "actions": auth::recent_audit(&state, query.limit.unwrap_or(50)) })).into_response()
}

fn error_response(error: &str) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": error }))).into_response()
}

/// The shape the Settings panel renders: a status payload plus the token list.
#[allow(dead_code)]
pub(crate) fn panel_value(state: &AppState) -> Value {
    json!({
        "enabled": auth::enabled(state),
        "tokens": auth::list_tokens(state).unwrap_or_default(),
    })
}
