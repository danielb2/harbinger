//! Browser-side error capture.
//!
//! The SPA reports `window.onerror` and unhandled rejections here so a
//! debugging client can see what the UI hit, not only what the server logged.
//! The ring is bounded and deduplicated: a broken page that reports in a loop
//! cannot grow the store or drown out other errors.

use serde::Serialize;
use std::{
    collections::VecDeque,
    sync::{Mutex, OnceLock},
};

const MAX_UI_ERRORS: usize = 200;

#[derive(Clone, Debug, Serialize)]
pub(crate) struct UiError {
    pub(crate) at: i64,
    pub(crate) route: String,
    pub(crate) message: String,
    pub(crate) source: Option<String>,
    pub(crate) line: Option<u32>,
    pub(crate) count: u32,
}

#[derive(serde::Deserialize)]
pub(crate) struct UiErrorReport {
    pub(crate) message: String,
    #[serde(default)]
    pub(crate) route: Option<String>,
    #[serde(default)]
    pub(crate) source: Option<String>,
    #[serde(default)]
    pub(crate) line: Option<u32>,
}

fn errors() -> &'static Mutex<VecDeque<UiError>> {
    static ERRORS: OnceLock<Mutex<VecDeque<UiError>>> = OnceLock::new();
    ERRORS.get_or_init(|| Mutex::new(VecDeque::new()))
}

/// Record a report. Repeating the same route and message bumps the count
/// instead of appending, so a looping error stays one entry.
pub(crate) fn record(report: UiErrorReport) {
    let Ok(mut errors) = errors().lock() else {
        return;
    };
    let route = report.route.unwrap_or_else(|| "unknown".to_owned());
    if let Some(existing) = errors
        .iter_mut()
        .find(|error| error.route == route && error.message == report.message)
    {
        existing.count = existing.count.saturating_add(1);
        existing.at = crate::clock::now_seconds();
        return;
    }
    if errors.len() == MAX_UI_ERRORS {
        errors.pop_front();
    }
    errors.push_back(UiError {
        at: crate::clock::now_seconds(),
        route,
        message: report.message.chars().take(500).collect(),
        source: report.source,
        line: report.line,
        count: 1,
    });
}

pub(crate) fn query(limit: usize) -> Vec<UiError> {
    let limit = limit.clamp(1, 200);
    let Ok(errors) = errors().lock() else {
        return Vec::new();
    };
    errors.iter().rev().take(limit).cloned().collect()
}
