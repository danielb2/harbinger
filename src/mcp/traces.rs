//! Bounded HTTP request trace store.
//!
//! `log_http_exchange` already logs every request and response as text. The
//! trace ring keeps the same events structured so a debugging client can ask
//! "what did the UI or a Plex client just ask for, and what came back" without
//! parsing log lines. Bodies and credentials are never stored.
//!
//! Two stores matter for hangs. The *in-flight* map holds requests that have
//! started and not answered yet, so a request stuck behind a lock is visible
//! while it is stuck instead of leaving no trace at all. The *slow* list keeps
//! the slowest completed requests regardless of the ring, so the evidence of a
//! stall survives after hundreds of fast requests have rolled the window.

use serde::Serialize;
use std::{
    collections::{HashMap, VecDeque},
    sync::{Mutex, OnceLock},
    time::Instant,
};

const MAX_TRACES: usize = 500;
const MAX_SLOW: usize = 50;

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

#[derive(Clone, Debug, Serialize)]
pub(crate) struct InflightTrace {
    pub(crate) id: u64,
    pub(crate) at: i64,
    pub(crate) surface: &'static str,
    pub(crate) method: String,
    pub(crate) path: String,
    /// Request context captured at `start` so a stall report is self-contained
    /// without re-deriving it from the (already rolled) text log ring.
    pub(crate) query: Option<String>,
    pub(crate) remote_ip: String,
    pub(crate) user_agent: Option<String>,
    pub(crate) elapsed_ms: u128,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct TraceFilter<'a> {
    pub(crate) path_prefix: Option<&'a str>,
    pub(crate) surface: Option<&'a str>,
    pub(crate) min_status: Option<u16>,
    pub(crate) since_id: Option<u64>,
    pub(crate) min_duration_ms: Option<u128>,
    pub(crate) limit: usize,
}

fn traces() -> &'static Mutex<VecDeque<HttpTrace>> {
    static TRACES: OnceLock<Mutex<VecDeque<HttpTrace>>> = OnceLock::new();
    TRACES.get_or_init(|| Mutex::new(VecDeque::new()))
}

fn slow_traces() -> &'static Mutex<Vec<HttpTrace>> {
    static SLOW: OnceLock<Mutex<Vec<HttpTrace>>> = OnceLock::new();
    SLOW.get_or_init(|| Mutex::new(Vec::new()))
}

struct Inflight {
    at: i64,
    started: Instant,
    surface: &'static str,
    method: String,
    path: String,
    query: Option<String>,
    remote_ip: String,
    user_agent: Option<String>,
}

fn inflight() -> &'static Mutex<HashMap<u64, Inflight>> {
    static INFLIGHT: OnceLock<Mutex<HashMap<u64, Inflight>>> = OnceLock::new();
    INFLIGHT.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Remember a request that has started. Called before the handler runs. The
/// request context (query, remote, agent) is captured here so the stall
/// watchdog can report a wedged request in full without depending on the text
/// log ring still holding the original `http_request` line.
pub(crate) fn start(
    id: u64,
    surface: &'static str,
    method: &str,
    path: &str,
    query: Option<&str>,
    remote_ip: &str,
    user_agent: Option<&str>,
) {
    let Ok(mut inflight) = inflight().lock() else {
        return;
    };
    inflight.insert(
        id,
        Inflight {
            at: crate::clock::now_seconds(),
            started: Instant::now(),
            surface,
            method: method.to_owned(),
            path: path.to_owned(),
            query: query.map(str::to_owned),
            remote_ip: remote_ip.to_owned(),
            user_agent: user_agent.map(str::to_owned),
        },
    );
}

/// Forget a request that has answered. Every start must be paired with this,
/// or the in-flight list fills with requests that already finished.
pub(crate) fn finish(id: u64) {
    if let Ok(mut inflight) = inflight().lock() {
        inflight.remove(&id);
    }
}

/// Requests that have started and not answered yet, slowest first. A lockup
/// shows up here as a growing `elapsed_ms` before any trace is recorded.
pub(crate) fn in_flight() -> Vec<InflightTrace> {
    let Ok(inflight) = inflight().lock() else {
        return Vec::new();
    };
    let mut traces = inflight
        .iter()
        .map(|(id, request)| InflightTrace {
            id: *id,
            at: request.at,
            surface: request.surface,
            method: request.method.clone(),
            path: request.path.clone(),
            query: request.query.clone(),
            remote_ip: request.remote_ip.clone(),
            user_agent: request.user_agent.clone(),
            elapsed_ms: request.started.elapsed().as_millis(),
        })
        .collect::<Vec<_>>();
    traces.sort_by(|left, right| right.elapsed_ms.cmp(&left.elapsed_ms));
    traces
}

/// In-flight requests that have been pending at least `min_elapsed_ms`,
/// slowest first. The stall watchdog uses this to find wedged requests;
/// keeping the threshold filter here makes the detection unit-testable without
/// waiting out real time.
pub(crate) fn stalled(min_elapsed_ms: u128) -> Vec<InflightTrace> {
    let mut traces = in_flight();
    traces.retain(|trace| trace.elapsed_ms >= min_elapsed_ms);
    traces
}

pub(crate) fn record(trace: HttpTrace) {
    remember_slow(&trace);
    let Ok(mut traces) = traces().lock() else {
        return;
    };
    if traces.len() == MAX_TRACES {
        traces.pop_front();
    }
    traces.push_back(trace);
}

/// Keep the slowest requests even after the ring rolls over them.
fn remember_slow(trace: &HttpTrace) {
    // Anything under a quarter second is not evidence of a stall, and keeping
    // it would let normal traffic crowd out the interesting entries.
    if trace.duration_ms < 250 {
        return;
    }
    let Ok(mut slow) = slow_traces().lock() else {
        return;
    };
    if slow.iter().any(|known| known.id == trace.id) {
        return;
    }
    slow.push(trace.clone());
    slow.sort_by(|left, right| right.duration_ms.cmp(&left.duration_ms));
    slow.truncate(MAX_SLOW);
}

/// The slowest retained requests, newest tie-break aside. This is a separate
/// answer from `query` because the ring may no longer contain them.
pub(crate) fn slowest(limit: usize) -> Vec<HttpTrace> {
    let limit = limit.clamp(1, MAX_SLOW);
    slow_traces()
        .lock()
        .map(|slow| slow.iter().take(limit).cloned().collect())
        .unwrap_or_default()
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
                && filter
                    .min_duration_ms
                    .is_none_or(|minimum| trace.duration_ms >= minimum)
        })
        .take(limit)
        .cloned()
        .collect::<Vec<_>>();
    let oldest = traces.front().map(|trace| trace.id).unwrap_or(0);
    (matched, oldest, traces.len())
}
