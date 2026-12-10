//! Debugging tools: one correlated log-and-trace query plus item and library
//! diagnosis.
//!
//! Every tool states the window it searched. A zero-result answer from a
//! bounded buffer means "not in the window", never "nothing is wrong".

use super::{handler_json, section, omitted};
use super::super::traces;
use crate::harbinger::{
    AppState, LogQueryFilter, WebPath, api::dashboard_stats, query_log_lines,
};
use axum::{extract::Query, extract::State};
use serde_json::{Value, json};

/// Logs and HTTP traces in one query. `request_id` narrows to a single
/// request; the rest filter the retained window.
pub(crate) async fn server_logs(
    _state: &AppState,
    contains: Option<&str>,
    levels: &[String],
    path_prefix: Option<&str>,
    surface: Option<&str>,
    min_status: Option<u16>,
    min_duration_ms: Option<u128>,
    request_id: Option<u64>,
    limit: usize,
) -> Value {
    if let Some(request_id) = request_id {
        let (matched, oldest, retained) = traces::query(traces::TraceFilter {
            limit: 200,
            ..Default::default()
        });
        let trace = matched.iter().find(|trace| trace.id == request_id).cloned();
        let (lines, _) = query_log_lines(LogQueryFilter {
            contains: Some(&format!("id={request_id}")),
            levels: &[],
            limit: 50,
        });
        return section(
            json!({
                "trace": trace,
                "logLines": lines,
                "oldestRetainedId": oldest,
                "retained": retained,
            }),
            Vec::new(),
        );
    }
    let (lines, scanned) = query_log_lines(LogQueryFilter {
        contains,
        levels,
        limit,
    });
    let (matched, oldest, retained) = traces::query(traces::TraceFilter {
        path_prefix,
        surface,
        min_status,
        min_duration_ms,
        limit,
        ..Default::default()
    });
    section(
        json!({
            "lines": lines,
            "returned": lines.len(),
            "scanned": scanned,
            "traces": matched,
            // Started and not answered yet: the place a stall shows up first.
            "inFlight": traces::in_flight(),
            // Slowest retained, even after the ring rolled over them.
            "slowest": traces::slowest(10),
            "uiErrors": super::super::uerrors::query(limit),
            "oldestRetainedId": oldest,
            "retained": retained,
            "fileLogging": false,
        }),
        vec![
            omitted(
                "structured levels",
                "log lines are stored as formatted text, so level filtering matches the level token in the line",
            ),
            omitted(
                "request and response bodies",
                "only method, path, sanitized query, status, and timing are retained",
            ),
        ],
    )
}

/// What is wrong with one item, from cached state only: no file reads, no
/// provider calls, no scan lock.
pub(crate) async fn diagnose_item(state: &AppState, id: &str) -> Value {
    let info = {
        let query = WebPath {
            id: Some(id.to_owned()),
            ..Default::default()
        };
        let (status, value) =
            handler_json(crate::harbinger::api::web_info(State(state.clone()), Query(query))).await;
        if status >= 400 {
            json!({ "error": format!("Harbinger answered {status}") })
        } else {
            value
        }
    };
    let title = info
        .get("Title")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let author = info
        .get("Author")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let related = if title.is_empty() {
        Value::Null
    } else {
        let query = crate::harbinger::hb_api::RelatedQuery {
            title: Some(title.clone()),
            author: author.clone(),
        };
        let (_, value) =
            handler_json(crate::harbinger::hb_api::related(State(state.clone()), Query(query)))
                .await;
        value
    };
    let (all_traces, _, _) = traces::query(traces::TraceFilter {
        limit: 200,
        ..Default::default()
    });
    let touching = all_traces
        .iter()
        .filter(|trace| {
            trace.path.contains(id)
                || trace
                    .query
                    .as_deref()
                    .is_some_and(|query| query.contains(id))
        })
        .cloned()
        .collect::<Vec<_>>();
    let (lines, _) = query_log_lines(LogQueryFilter {
        contains: Some(id),
        levels: &[],
        limit: 50,
    });
    section(
        json!({
            "id": id,
            "info": info,
            "crossReferences": related,
            "recentRequests": touching,
            "recentLogLines": lines,
        }),
        vec![
            omitted(
                "metadata provenance",
                "embedded versus provider versus manual provenance is not exposed yet",
            ),
            omitted(
                "cover state",
                "pending, ready, and fallback artwork state is not exposed yet",
            ),
            omitted(
                "skip markers",
                "per-episode marker state is not exposed yet",
            ),
        ],
    )
}

pub(crate) async fn diagnose_library(state: &AppState, library: usize) -> Value {
    let (status, value) = handler_json(dashboard_stats(State(state.clone()))).await;
    let dashboard = if status >= 400 {
        json!({ "error": format!("Harbinger answered {status}") })
    } else {
        value
    };
    let (failed, _, _) = traces::query(traces::TraceFilter {
        min_status: Some(400),
        limit: 200,
        ..Default::default()
    });
    let (lines, _) = query_log_lines(LogQueryFilter {
        contains: Some(&format!("library=\"{library}\"")),
        levels: &["warn".to_owned(), "error".to_owned()],
        limit: 50,
    });
    section(
        json!({
            "library": library,
            "dashboard": dashboard,
            "failedRequests": failed,
            "warningAndErrorLines": lines,
        }),
        vec![omitted(
            "unmatched and missing-artwork lists",
            "per-item coverage lists are not computed yet",
        )],
    )
}
