//! Bounded HTTP request trace store.
//!
//! `log_http_exchange` already logs every request and response as text. The
//! trace ring keeps the same events structured so a debugging client can ask
//! "what did the UI or a Plex client just ask for, and what came back" without
//! parsing log lines. Bodies and credentials are never stored.

use serde::Serialize;
use std::{
    collections::VecDeque,
    sync::{Mutex, OnceLock},
};

const MAX_TRACES: usize = 500;

#[derive(Clone, Debug, Serialize)]
pub(crate) struct HttpTrace {
    pub(crate) id: u64,
    pub(crate) at: i64,
    pub(crate) surface: &'static str,
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) query: Option<String>,
    pub(crate) status: u16,
    pub(crate) duration_ms: u128,
    pub(crate) client: String,
    pub(crate) token_present: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct TraceFilter<'a> {
    pub(crate) path_prefix: Option<&'a str>,
    pub(crate) surface: Option<&'a str>,
    pub(crate) min_status: Option<u16>,
    pub(crate) since_id: Option<u64>,
    pub(crate) limit: usize,
}

fn traces() -> &'static Mutex<VecDeque<HttpTrace>> {
    static TRACES: OnceLock<Mutex<VecDeque<HttpTrace>>> = OnceLock::new();
    TRACES.get_or_init(|| Mutex::new(VecDeque::new()))
}

pub(crate) fn record(trace: HttpTrace) {
    let Ok(mut traces) = traces().lock() else {
        return;
    };
    if traces.len() == MAX_TRACES {
        traces.pop_front();
    }
    traces.push_back(trace);
}

/// Newest first, bounded by the filter limit. The oldest retained id and the
/// total retained count come back with the page so a caller can tell "nothing
/// matched" from "the window rolled over".
pub(crate) fn query(filter: TraceFilter<'_>) -> (Vec<HttpTrace>, u64, usize) {
    let limit = filter.limit.clamp(1, 200);
    let Ok(traces) = traces().lock() else {
        return (Vec::new(), 0, 0);
    };
    let matched = traces
        .iter()
        .rev()
        .filter(|trace| {
            filter
                .path_prefix
                .is_none_or(|prefix| trace.path.starts_with(prefix))
                && filter
                    .surface
                    .is_none_or(|surface| trace.surface == surface)
                && filter.min_status.is_none_or(|status| trace.status >= status)
                && filter.since_id.is_none_or(|id| trace.id > id)
        })
        .take(limit)
        .cloned()
        .collect::<Vec<_>>();
    let oldest = traces.front().map(|trace| trace.id).unwrap_or(0);
    (matched, oldest, traces.len())
}
