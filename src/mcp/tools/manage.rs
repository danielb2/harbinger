//! Management tools. Every action schedules background work through the same
//! code path the Settings buttons use, so a tool call never waits on a scan,
//! a provider, or a lock (`@rules.harbinger.interactive_priority`).
//!
//! Lossy actions are refused until an operator approves a confirmation token.

use super::{handler_json, section, omitted};
use crate::harbinger::{
    AppState, ProgressUpdate, ScanQuery, WebWatchActionUpdate,
    api::{
        scan_all_libraries as scan_all_libraries_handler, scan_library_metadata_handler,
        update_log_level, update_web_progress, web_watch_action,
    },
};
use axum::{
    extract::{Path, Query, State},
    http::HeaderMap,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Scan one library, or every library when `library` is `None`. Returns
/// immediately; `server_status` reports progress.
pub(crate) async fn scan_library(
    state: &AppState,
    library: Option<usize>,
    mode: &str,
    force: bool,
) -> Value {
    let Some(library) = library else {
        let mut query = BTreeMap::new();
        if force {
            query.insert("force".to_owned(), "1".to_owned());
        }
        let (status, value) = handler_json(scan_all_libraries_handler(
            State(state.clone()),
            HeaderMap::new(),
            Query(query),
        ))
        .await;
        return section(
            json!({
                "status": status,
                "accepted": status < 400,
                "scope": "all",
                "response": value,
            }),
            vec![omitted(
                "completion",
                "scans run in the background; server_status reports progress",
            )],
        );
    };
    let scan = ScanQuery {
        force: Some(force),
        path: None,
        refresh: Some(matches!(mode, "metadata" | "all")),
        assets_only: Some(matches!(mode, "assets")),
        manual: Some(true),
    };
    let (status, value) = handler_json(scan_library_metadata_handler(
        State(state.clone()),
        HeaderMap::new(),
        Path(library),
        Query(scan),
    ))
    .await;
    section(
        json!({
            "status": status,
            "accepted": status < 400,
            "library": library,
            "mode": mode,
            "response": value,
        }),
        vec![omitted(
            "completion",
            "scans run in the background; server_status reports progress",
        )],
    )
}

/// The actions that destroy saved state and therefore need an operator
/// approval before they run.
pub(crate) const DESTRUCTIVE_ACTIONS: [&str; 2] = ["unwatched", "remove_from_continue"];

pub(crate) fn is_destructive(action: &str) -> bool {
    DESTRUCTIVE_ACTIONS.contains(&action)
}

/// Watch state and playback position in one call, reusing the web handlers so
/// the write path is identical to the UI's.
pub(crate) async fn update_item(
    state: &AppState,
    id: &str,
    action: Option<&str>,
    scope: Option<&str>,
    position_ms: Option<i64>,
    duration_ms: Option<i64>,
    watched: Option<bool>,
) -> Value {
    if let Some(action) = action {
        let update = WebWatchActionUpdate {
            id: id.to_owned(),
            action: action.to_owned(),
            scope: scope.map(str::to_owned),
        };
        let (status, value) = handler_json(web_watch_action(
            State(state.clone()),
            HeaderMap::new(),
            axum::extract::Json(update),
        ))
        .await;
        return section(
            json!({
                "status": status,
                "applied": status < 400,
                "id": id,
                "action": action,
                "response": value,
            }),
            Vec::new(),
        );
    }
    let update = ProgressUpdate {
        id: id.to_owned(),
        position_ms: position_ms.unwrap_or(0).max(0),
        duration_ms,
        watched: watched.unwrap_or(false),
    };
    let (status, value) = handler_json(update_web_progress(
        State(state.clone()),
        axum::extract::Json(update),
    ))
    .await;
    section(
        json!({
            "status": status,
            "applied": status < 400,
            "id": id,
            "response": value,
        }),
        Vec::new(),
    )
}

/// Start an approved upgrade. Returns as soon as the download is scheduled; the
/// server restarts itself when verification and replacement finish.
pub(crate) fn install_update(state: &AppState) -> Value {
    match crate::harbinger::update::start_install(state) {
        Ok(value) => section(
            json!({
                "accepted": true,
                "restarting": true,
                "response": value,
            }),
            vec![omitted(
                "completion",
                "the server restarts in place; check_for_updates reports the new version once it answers",
            )],
        ),
        Err(error) => json!({ "error": error }),
    }
}

pub(crate) async fn set_log_level(state: &AppState, level: &str) -> Value {
    let form = crate::harbinger::api::LogLevelForm {
        level: level.to_owned(),
    };
    let (status, value) = handler_json(update_log_level(
        State(state.clone()),
        HeaderMap::new(),
        axum::extract::Form(form),
    ))
    .await;
    section(
        json!({
            "status": status,
            "applied": status < 400,
            "level": level,
            "response": value,
        }),
        Vec::new(),
    )
}
