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
        let needle = format!("id={request_id}");
        let (lines, _) = query_log_lines(LogQueryFilter {
            contains: Some(&needle),
            levels: &[],
            limit: 50,
        });
        // `contains` is a substring match: `id=12` also matches lines of
        // requests 120, 1234, … Keep only the lines whose id ends at a
        // non-digit boundary (or the end of the line).
        let lines: Vec<String> = lines
            .into_iter()
            .filter(|line| {
                let mut search_from = 0;
                while let Some(offset) = line[search_from..].find(&needle) {
                    let end = search_from + offset + needle.len();
                    if line.as_bytes().get(end).is_none_or(|byte| !byte.is_ascii_digit()) {
                        return true;
                    }
                    search_from = end;
                }
                false
            })
            .collect();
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
    let (file_logging, file_logging_path, file_logging_errors) = crate::harbinger::log_file_state();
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
            // The ring dies with the process; the file keeps the history alive
            // across restarts and is seeded into the query window at startup.
            "fileLogging": {
                "enabled": file_logging,
                "path": file_logging_path,
                "writeErrors": file_logging_errors,
            },
        }),
        vec![
            omitted(
                "structured levels",
                "log lines are stored as display-formatted text, so level filtering matches the bracketed level token in the line",
            ),
            omitted(
                "request and response bodies",
                "only method, path, sanitized query, status, and timing are retained",
            ),
        ],
    )
}

/// What the server knows about a library versus what its grid returns.
async fn library_coverage(state: &AppState, library: usize) -> Value {
    let library_config = state
        .config
        .lock()
        .ok()
        .and_then(|config| config.libraries.get(library).cloned());
    let Some(library_config) = library_config else {
        return json!({ "error": format!("No library at index {library}.") });
    };
    let inventory = crate::harbinger::media_snapshot(state)
        .iter()
        .filter(|media| crate::harbinger::media_in_library(media, &library_config))
        .count();
    let metadata = crate::harbinger::plex_section_metadata(state, library + 1).len();
    let page = crate::harbinger::WebPath {
        library: Some(library),
        ..Default::default()
    };
    let (status, value) = handler_json(crate::harbinger::api::api_web_library(
        State(state.clone()),
        axum::http::HeaderMap::new(),
        Query(page),
    ))
    .await;
    let items = value
        .get("items")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let sample = items
        .iter()
        .take(5)
        .map(|item| {
            json!({
                "title": item.get("title"),
                "key": item.get("key"),
                "path": item.get("path"),
            })
        })
        .collect::<Vec<_>>();
    let diagnosis = if status >= 400 {
        format!("the grid route answered {status}")
    } else if inventory == 0 && items.is_empty() {
        "nothing is indexed and the grid is empty: the scan has not run or found no files".to_owned()
    } else if inventory == 0 {
        "the grid returns items but the media inventory is empty for this library".to_owned()
    } else if items.is_empty() {
        "the media inventory has items but the grid renders none: the page is filtered out".to_owned()
    } else {
        "the inventory and the grid agree".to_owned()
    };
    json!({
        "name": library_config.name,
        "kind": library_config.kind,
        "folders": library_config.folders.iter().map(|folder| folder.to_string_lossy()).collect::<Vec<_>>(),
        "inventoryCount": inventory,
        "metadataCount": metadata,
        "gridStatus": status,
        "gridItems": items.len(),
        "gridNextOffset": value.get("nextOffset"),
        "gridSample": sample,
        "diagnosis": diagnosis,
    })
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
    // Inventory versus what the grid actually renders is the comparison that
    // answers "the library looks empty": items can be indexed and still be
    // filtered out of the page.
    let coverage = library_coverage(state, library).await;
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
            "coverage": coverage,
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
