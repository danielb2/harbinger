//! Inspection tools. Each one calls the same Harbinger code the web surface
//! calls, so a tool result and the corresponding API response cannot drift
//! apart. The catalog is deliberately small: these answer what an agent cannot
//! see on its own, not every read the web API offers.

use super::{handler_json, section, omitted};
use crate::harbinger::{
    AppState, WebPath,
    api::{api_web_library, dashboard_stats},
    hb_api::{search as api_search, SearchQuery},
};
use axum::{extract::Query, extract::State, http::HeaderMap};
use serde_json::{Value, json};

/// One call that answers "what is this server and what is it doing right now".
pub(crate) async fn server_status(state: &AppState) -> Value {
    // Read the configuration into owned values first: the dashboard call below
    // awaits, and a config guard must never be held across it.
    let (libraries, enabled, metadata_storage, mcp_enabled) = state
        .config
        .lock()
        .map(|config| {
            (
                config
                    .libraries
                    .iter()
                    .map(|library| {
                        json!({
                            "name": library.name,
                            "kind": library.kind,
                            "enabled": library.enabled,
                            "folders": library.folders.len(),
                        })
                    })
                    .collect::<Vec<_>>(),
                config.libraries.iter().filter(|library| library.enabled).count(),
                config.metadata_storage.clone(),
                config.mcp_enabled,
            )
        })
        .unwrap_or_default();
    let items = state.media.read().map(|media| media.len()).unwrap_or(0);
    let snapshot = state.metrics.snapshot();
    let work = snapshot
        .scans
        .iter()
        .map(|scan| {
            json!({
                "library": scan.library,
                "phase": scan.phase,
                "processed": scan.processed,
                "total": scan.total,
            })
        })
        .collect::<Vec<_>>();
    let (errors, _) = crate::harbinger::query_log_lines(crate::harbinger::LogQueryFilter {
        contains: None,
        levels: &["warn".to_owned(), "error".to_owned()],
        limit: 10,
    });
    let (status, mut dashboard) = handler_json(dashboard_stats(State(state.clone()))).await;
    // `server_status` answers "what is happening now". The sampled series is
    // history and is available from `get_metrics`; inlining it here made a
    // status call return tens of kilobytes of one-second samples.
    if let Some(object) = dashboard.as_object_mut() {
        object.remove("series");
    }
    section(
        json!({
            "serverName": crate::harbinger::server_name(state),
            "version": env!("CARGO_PKG_VERSION"),
            "commit": env!("HARBINGER_GIT_COMMIT"),
            "metadataStorage": metadata_storage,
            "mcpEnabled": mcp_enabled,
            "libraries": libraries,
            "enabledLibraries": enabled,
            "items": items,
            "scanning": work,
            "dashboard": if status < 400 { dashboard } else { Value::Null },
            "recentWarnings": errors,
        }),
        vec![omitted(
            "uptime",
            "the server does not track a process start time yet",
        )],
    )
}

/// Search every library, or read one bounded page of a single library.
pub(crate) async fn find_media(
    state: &AppState,
    query: Option<&str>,
    library: Option<usize>,
    sort: Option<&str>,
    offset: Option<usize>,
    path: Option<&str>,
) -> Value {
    if let Some(query) = query.filter(|query| !query.trim().is_empty()) {
        let (_, value) = handler_json(api_search(
            State(state.clone()),
            Query(SearchQuery {
                q: Some(query.to_owned()),
            }),
        ))
        .await;
        return value;
    }
    let Some(library) = library else {
        return json!({
            "error": "Provide query to search, or library with an optional offset to browse a page.",
        });
    };
    let page = WebPath {
        library: Some(library),
        sort: sort.map(str::to_owned),
        offset,
        path: path.map(str::to_owned),
        ..Default::default()
    };
    let (_, value) = handler_json(api_web_library(
        State(state.clone()),
        HeaderMap::new(),
        Query(page),
    ))
    .await;
    value
}
