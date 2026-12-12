//! Settings-page management for the OPDS catalog. Like the MCP management
//! routes, these are ordinary Harbinger JSON APIs on the web surface behind
//! the admin login; the catalog itself speaks OPDS on `/opds`.

use super::auth;
use crate::harbinger::{AppState, save_config};
use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
pub(crate) struct EnabledForm {
    pub(crate) enabled: bool,
}

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/web/opds", get(status))
        .route("/api/web/opds/enabled", post(set_enabled))
}

async fn status(State(state): State<AppState>) -> Response {
    Json(json!({ "enabled": auth::enabled(&state) })).into_response()
}

async fn set_enabled(State(state): State<AppState>, Json(form): Json<EnabledForm>) -> Response {
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    config.opds_enabled = form.enabled;
    let saved = save_config(&state.config_path, &config);
    let enabled = config.opds_enabled;
    drop(config);
    match saved {
        Ok(()) => Json(json!({ "enabled": enabled })).into_response(),
        Err(error) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("Could not save the setting: {error}") })),
        )
            .into_response(),
    }
}

/// The shape the Settings panel renders.
#[allow(dead_code)]
pub(crate) fn panel_value(state: &AppState) -> Value {
    json!({ "enabled": auth::enabled(state) })
}