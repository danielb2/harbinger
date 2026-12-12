//! HTTP Basic authentication for the OPDS surface.
//!
//! OPDS reader apps sign in with the same Harbinger web accounts the Users
//! settings tab manages, verified through the one shared Argon2 check the
//! Audiobookshelf login uses. A disabled catalog answers 404, matching the
//! MCP endpoint's live gate.

use crate::harbinger::AppState;
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};

/// The live enable gate for the catalog.
pub(crate) fn enabled(state: &AppState) -> bool {
    state
        .config
        .lock()
        .map(|config| config.opds_enabled)
        .unwrap_or(false)
}

/// Verify the request's `Authorization: Basic` credentials against the active
/// `users` rows, then continue down the OPDS route tree.
pub(crate) async fn require_basic_auth(
    State(state): State<AppState>,
    request: axum::extract::Request<axum::body::Body>,
    next: Next,
) -> Response {
    if !enabled(&state) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some((username, password)) = basic_credentials(request.headers()) else {
        return unauthorized();
    };
    // The identity itself carries no OPDS-specific state; the check that a
    // matching active account exists is the whole gate.
    if crate::audiobookshelf::api::authenticate(&state, &username, &password).is_none() {
        return unauthorized();
    }
    next.run(request).await
}

/// Split an `Authorization: Basic <base64>` header into username and password.
fn basic_credentials(headers: &HeaderMap) -> Option<(String, String)> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let encoded = value.strip_prefix("Basic ")?.trim();
    let decoded = STANDARD.decode(encoded).ok()?;
    let decoded = String::from_utf8_lossy(&decoded).into_owned();
    let (username, password) = decoded.split_once(':')?;
    if username.is_empty() {
        return None;
    }
    Some((username.to_owned(), password.to_owned()))
}

fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        [(
            header::WWW_AUTHENTICATE,
            header::HeaderValue::from_static("Basic realm=\"harbinger\""),
        )],
        "Authentication required for the OPDS catalog.",
    )
        .into_response()
}