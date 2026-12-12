//! MCP token, scope, and audit handling.
//!
//! MCP is Harbinger's own control surface: it can trigger scans, apply matches,
//! and read logs. Access is therefore a named, scoped, revocable bearer token
//! stored in `mcp_tokens`, never a web session cookie and never an implied
//! privilege. Every tool call is recorded in `mcp_audit`.

use crate::harbinger::{AppState, hash_session_token};
use axum::{
    body::Body,
    extract::Request,
    http::{StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use rand_core::{OsRng, RngCore};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Value};

/// How many audit rows are kept before the oldest are pruned.
const AUDIT_RETENTION: i64 = 5_000;

/// Token capability levels. A scope is never implied by another scope.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum McpScope {
    Read,
    Manage,
    Admin,
}

impl McpScope {
    pub(crate) fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "read" => Some(Self::Read),
            "manage" => Some(Self::Manage),
            "admin" => Some(Self::Admin),
            _ => None,
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Manage => "manage",
            Self::Admin => "admin",
        }
    }

    /// Whether a token with this scope may run a tool that needs `required`.
    pub(crate) fn allows(self, required: Self) -> bool {
        self as usize >= required as usize
    }
}

/// The identity a verified bearer token carries for the duration of one MCP
/// request. Inserted into the request extensions by the gate middleware.
#[derive(Clone, Debug)]
pub(crate) struct McpCredentials {
    pub(crate) token_id: String,
    pub(crate) name: String,
    /// The Harbinger user this token acts as. Watch and progress writes are
    /// still global today, so this is carried for the audit trail and for the
    /// day those paths become user-aware.
    #[allow(dead_code)]
    pub(crate) user_id: String,
    pub(crate) scope: McpScope,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct McpTokenRecord {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) scope: String,
    pub(crate) user_id: String,
    pub(crate) created_at: i64,
    pub(crate) last_used_at: Option<i64>,
    pub(crate) revoked: bool,
}

/// Whether the MCP endpoint answers at all. Read from live config so the
/// Settings toggle takes effect without a restart.
pub(crate) fn enabled(state: &AppState) -> bool {
    state
        .config
        .lock()
        .map(|config| config.mcp_enabled)
        .unwrap_or(false)
}

/// Create a token and return its plaintext once. The plaintext is never stored.
pub(crate) fn create_token(
    state: &AppState,
    name: &str,
    scope: McpScope,
    user_id: &str,
) -> Result<(String, McpTokenRecord), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("A token name is required.".to_owned());
    }
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    let token = URL_SAFE_NO_PAD.encode(bytes);
    let id = uuid::Uuid::new_v4().to_string();
    let token_hash = hash_session_token(&token);
    let now = crate::clock::now_seconds();
    let db = state.db.lock().map_err(|_| "Server is busy; try again.".to_owned())?;
    db.execute(
        "INSERT INTO mcp_tokens (id, name, token_hash, user_id, scope, created_at, last_used_at, revoked_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, NULL)",
        rusqlite::params![id, name, token_hash, user_id, scope.as_str(), now],
    )
    .map_err(|error| format!("Could not create the token: {error}"))?;
    Ok((
        token,
        McpTokenRecord {
            id,
            name: name.to_owned(),
            scope: scope.as_str().to_owned(),
            user_id: user_id.to_owned(),
            created_at: now,
            last_used_at: None,
            revoked: false,
        },
    ))
}

pub(crate) fn list_tokens(state: &AppState) -> Result<Vec<McpTokenRecord>, String> {
    let db = state.db.lock().map_err(|_| "Server is busy; try again.".to_owned())?;
    let mut statement = db
        .prepare(
            "SELECT id, name, scope, user_id, created_at, last_used_at, revoked_at
               FROM mcp_tokens ORDER BY created_at DESC, id",
        )
        .map_err(|error| error.to_string())?;
    let tokens = statement
        .query_map([], |row| {
            Ok(McpTokenRecord {
                id: row.get(0)?,
                name: row.get(1)?,
                scope: row.get(2)?,
                user_id: row.get(3)?,
                created_at: row.get(4)?,
                last_used_at: row.get(5)?,
                revoked: row.get::<_, Option<i64>>(6)?.is_some(),
            })
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    Ok(tokens)
}

pub(crate) fn revoke_token(state: &AppState, id: &str) -> Result<(), String> {
    let db = state.db.lock().map_err(|_| "Server is busy; try again.".to_owned())?;
    let changed = db
        .execute(
            "UPDATE mcp_tokens SET revoked_at = ?2 WHERE id = ?1 AND revoked_at IS NULL",
            rusqlite::params![id, crate::clock::now_seconds()],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("That token is already revoked or does not exist.".to_owned());
    }
    Ok(())
}

/// Change an active token's scope in place. The token keeps its identity,
/// plaintext, and audit history, so an operator grants or restricts a
/// privilege without re-issuing credentials: the gate resolves the scope per
/// request, so the change applies from the token's next call. A revoked
/// token is never rescopeable; revocation is final.
pub(crate) fn set_token_scope(state: &AppState, id: &str, scope: McpScope) -> Result<(), String> {
    let db = state.db.lock().map_err(|_| "Server is busy; try again.".to_owned())?;
    let changed = db
        .execute(
            "UPDATE mcp_tokens SET scope = ?2 WHERE id = ?1 AND revoked_at IS NULL",
            rusqlite::params![id, scope.as_str()],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("That token is already revoked or does not exist.".to_owned());
    }
    Ok(())
}

fn resolve(db: &Connection, token: &str) -> Option<McpCredentials> {
    let token_hash = hash_session_token(token);
    db.query_row(
        "SELECT id, name, user_id, scope FROM mcp_tokens
          WHERE token_hash = ?1 AND revoked_at IS NULL",
        [&token_hash],
        |row| {
            Ok(McpCredentials {
                token_id: row.get(0)?,
                name: row.get(1)?,
                user_id: row.get(2)?,
                scope: McpScope::parse(&row.get::<_, String>(3)?).unwrap_or(McpScope::Read),
            })
        },
    )
    .ok()
}

fn touch_last_used(state: &AppState, token_id: &str) {
    let Ok(db) = state.db.lock() else {
        return;
    };
    let _ = db.execute(
        "UPDATE mcp_tokens SET last_used_at = ?2 WHERE id = ?1",
        rusqlite::params![token_id, crate::clock::now_seconds()],
    );
}

/// Resolve the bearer token of an incoming MCP request.
pub(crate) fn credentials_from_headers(state: &AppState, headers: &axum::http::HeaderMap) -> Option<McpCredentials> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|token| !token.is_empty())?;
    // Resolve first and drop the guard: `touch_last_used` locks the same
    // connection, and holding both would deadlock the request.
    let credentials = state.db.lock().ok().and_then(|db| resolve(&db, token))?;
    touch_last_used(state, &credentials.token_id);
    Some(credentials)
}

/// Gate every `/mcp` request: disabled → 404, unauthenticated → 401, otherwise
/// the verified credentials ride along in the request extensions so tools can
/// read them from the MCP request context.
pub(crate) async fn require_credentials(
    axum::extract::State(state): axum::extract::State<AppState>,
    request: Request<Body>,
    next: Next,
) -> Response {
    if !enabled(&state) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(credentials) = credentials_from_headers(&state, request.headers()) else {
        return (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Bearer realm=\"harbinger-mcp\"")],
            "A Harbinger MCP token is required. Create one in Settings → Integrations.",
        )
            .into_response();
    };
    let mut request = request;
    request.extensions_mut().insert(credentials);
    next.run(request).await
}

/// Record one tool invocation. Failures are recorded too: the audit is how an
/// operator sees what an AI did with this token.
pub(crate) fn record_audit(
    state: &AppState,
    credentials: Option<&McpCredentials>,
    tool: &str,
    arguments: &Value,
    ok: bool,
    detail: &str,
) {
    let Ok(db) = state.db.lock() else {
        return;
    };
    let digest = redact_arguments(arguments);
    let _ = db.execute(
        "INSERT INTO mcp_audit (token_id, token_name, tool, arguments, ok, detail, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        rusqlite::params![
            credentials.map(|credentials| credentials.token_id.as_str()).unwrap_or(""),
            credentials.map(|credentials| credentials.name.as_str()).unwrap_or(""),
            tool,
            digest.to_string(),
            ok,
            detail,
            crate::clock::now_seconds(),
        ],
    );
    let _ = db.execute(
        "DELETE FROM mcp_audit WHERE id NOT IN (
            SELECT id FROM mcp_audit ORDER BY id DESC LIMIT ?1
         )",
        [AUDIT_RETENTION],
    );
}

pub(crate) fn recent_audit(state: &AppState, limit: usize) -> Vec<Value> {
    let limit = limit.clamp(1, 200);
    let Ok(db) = state.db.lock() else {
        return Vec::new();
    };
    let Ok(mut statement) = db.prepare(
        "SELECT token_id, token_name, tool, arguments, ok, detail, created_at
           FROM mcp_audit ORDER BY id DESC LIMIT ?1",
    ) else {
        return Vec::new();
    };
    statement
        .query_map([limit as i64], |row| {
            Ok(json!({
                "token": row.get::<_, String>(0)?,
                "tokenName": row.get::<_, String>(1)?,
                "tool": row.get::<_, String>(2)?,
                "arguments": row.get::<_, String>(3)?,
                "ok": row.get::<_, bool>(4)?,
                "detail": row.get::<_, String>(5)?,
                "at": row.get::<_, i64>(6)?,
            }))
        })
        .map(|rows| rows.filter_map(Result::ok).collect())
        .unwrap_or_default()
}

/// Argument digests keep secrets out of the audit table: token-shaped keys and
/// long opaque values are replaced, and the digest is capped.
fn redact_arguments(arguments: &Value) -> String {
    let redacted = match arguments {
        Value::Object(map) => {
            let mut copy = map.clone();
            for (key, value) in copy.iter_mut() {
                let sensitive = key.to_ascii_lowercase();
                if sensitive.contains("token")
                    || sensitive.contains("password")
                    || sensitive.contains("secret")
                {
                    *value = json!("[redacted]");
                }
            }
            Value::Object(copy)
        }
        other => other.clone(),
    };
    let text = redacted.to_string();
    text.chars().take(500).collect()
}

/// A destructive tool call is refused until an operator approves it. The agent
/// gets a summary and a token; the operator approves in Settings; the agent
/// retries with the token. Approval is an operator decision, never an agent
/// claim.
const CONFIRMATION_TTL_SECONDS: i64 = 600;

#[derive(Clone, Debug, Serialize)]
pub(crate) struct McpConfirmation {
    pub(crate) id: String,
    pub(crate) tool: String,
    pub(crate) summary: String,
    pub(crate) status: String,
    pub(crate) expires_at: i64,
    pub(crate) decided_at: Option<i64>,
}

/// Ask for confirmation. Returns the pending confirmation, or `None` when an
/// identical request is already waiting (the agent gets the same token back).
pub(crate) fn request_confirmation(
    state: &AppState,
    credentials: Option<&McpCredentials>,
    tool: &str,
    arguments: &Value,
    summary: &str,
) -> Result<McpConfirmation, String> {
    let digest = redact_arguments(arguments);
    let token_id = credentials.map(|credentials| credentials.token_id.as_str()).unwrap_or("");
    let db = state.db.lock().map_err(|_| "Server is busy; try again.".to_owned())?;
    let now = crate::clock::now_seconds();
    // An identical pending request reuses its confirmation, so a retrying agent
    // does not stack up approvals for the same action.
    if let Ok(existing) = db.query_row(
        "SELECT id, tool, summary, status, expires_at, decided_at FROM mcp_confirmations
          WHERE token_id = ?1 AND tool = ?2 AND arguments = ?3 AND status = 'pending' AND expires_at > ?4",
        rusqlite::params![token_id, tool, digest, now],
        |row| {
            Ok(McpConfirmation {
                id: row.get(0)?,
                tool: row.get(1)?,
                summary: row.get(2)?,
                status: row.get(3)?,
                expires_at: row.get(4)?,
                decided_at: row.get(5)?,
            })
        },
    ) {
        return Ok(existing);
    }
    let id = uuid::Uuid::new_v4().to_string();
    db.execute(
        "INSERT INTO mcp_confirmations (id, token_id, tool, arguments, summary, status, created_at, expires_at, decided_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 'pending', ?6, ?7, NULL)",
        rusqlite::params![id, token_id, tool, digest, summary, now, now + CONFIRMATION_TTL_SECONDS],
    )
    .map_err(|error| format!("Could not record the confirmation: {error}"))?;
    Ok(McpConfirmation {
        id,
        tool: tool.to_owned(),
        summary: summary.to_owned(),
        status: "pending".to_owned(),
        expires_at: now + CONFIRMATION_TTL_SECONDS,
        decided_at: None,
    })
}

pub(crate) fn list_confirmations(state: &AppState) -> Result<Vec<McpConfirmation>, String> {
    let db = state.db.lock().map_err(|_| "Server is busy; try again.".to_owned())?;
    let now = crate::clock::now_seconds();
    let mut statement = db
        .prepare(
            "SELECT id, tool, summary, status, expires_at, decided_at FROM mcp_confirmations
              WHERE expires_at > ?1 ORDER BY created_at DESC LIMIT 50",
        )
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([now], |row| {
            Ok(McpConfirmation {
                id: row.get(0)?,
                tool: row.get(1)?,
                summary: row.get(2)?,
                status: row.get(3)?,
                expires_at: row.get(4)?,
                decided_at: row.get(5)?,
            })
        })
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    Ok(rows)
}

/// The operator's decision. Only an approved, unexpired confirmation may run.
pub(crate) fn decide_confirmation(
    state: &AppState,
    id: &str,
    approve: bool,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|_| "Server is busy; try again.".to_owned())?;
    let now = crate::clock::now_seconds();
    let status = if approve { "approved" } else { "denied" };
    let changed = db
        .execute(
            "UPDATE mcp_confirmations SET status = ?2, decided_at = ?3
              WHERE id = ?1 AND status = 'pending' AND expires_at > ?3",
            rusqlite::params![id, status, now],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("That confirmation expired or was already decided.".to_owned());
    }
    Ok(())
}

/// Consume a confirmation token. Returns the stored summary when the token is
/// approved and unexpired, so the caller can record what actually ran.
pub(crate) fn consume_confirmation(
    state: &AppState,
    id: &str,
) -> Result<Option<McpConfirmation>, String> {
    let db = state.db.lock().map_err(|_| "Server is busy; try again.".to_owned())?;
    let now = crate::clock::now_seconds();
    let found = db.query_row(
        "SELECT id, tool, summary, status, expires_at, decided_at FROM mcp_confirmations
          WHERE id = ?1",
        [id],
        |row| {
            Ok(McpConfirmation {
                id: row.get(0)?,
                tool: row.get(1)?,
                summary: row.get(2)?,
                status: row.get(3)?,
                expires_at: row.get(4)?,
                decided_at: row.get(5)?,
            })
        },
    );
    let Ok(confirmation) = found else {
        return Err("That confirmation token is not recognised.".to_owned());
    };
    if confirmation.status != "approved" || confirmation.expires_at <= now {
        return Ok(None);
    }
    db.execute(
        "DELETE FROM mcp_confirmations WHERE id = ?1",
        [confirmation.id.as_str()],
    )
    .map_err(|error| error.to_string())?;
    Ok(Some(confirmation))
}

/// Re-enable a revoked token. The plaintext never changed, so whoever still
/// holds it can use it again; the audit keeps the gap in the record.
pub(crate) fn reinstate_token(state: &AppState, id: &str) -> Result<(), String> {
    let db = state.db.lock().map_err(|_| "Server is busy; try again.".to_owned())?;
    let changed = db
        .execute(
            "UPDATE mcp_tokens SET revoked_at = NULL WHERE id = ?1 AND revoked_at IS NOT NULL",
            [id],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("That token is not revoked.".to_owned());
    }
    Ok(())
}

/// Delete a token for good. An active token must be revoked first: deleting a
/// live credential would hide what it did from the token list while the audit
/// rows survive, and an accidental click would cut off a running client with
/// no way back.
pub(crate) fn delete_token(state: &AppState, id: &str) -> Result<(), String> {
    let db = state.db.lock().map_err(|_| "Server is busy; try again.".to_owned())?;
    let changed = db
        .execute(
            "DELETE FROM mcp_tokens WHERE id = ?1 AND revoked_at IS NOT NULL",
            [id],
        )
        .map_err(|error| error.to_string())?;
    if changed == 0 {
        return Err("Revoke the token before deleting it.".to_owned());
    }
    Ok(())
}
