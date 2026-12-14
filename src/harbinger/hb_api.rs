use crate::harbinger::{
    media_in_library, media_snapshot, plex_section_metadata, update, AppState,
};
use std::sync::Arc;
use axum::{
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;

const RESULT_LIMIT: usize = 50;

pub(crate) fn router() -> Router<AppState> {
    Router::new()
        .route("/api/libraries", get(libraries))
        .route("/api/web/shell", get(web_shell))
        .route("/api/web/update", get(update_status))
        .route("/api/web/update/check", post(update_check))
        .route("/api/web/update/install", post(update_install))
        .route("/api/search", get(search))
        .route("/api/related", get(related))
        .route("/web/related", get(related))
}

#[derive(Deserialize)]
pub(crate) struct SearchQuery {
    pub(crate) q: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct RelatedQuery {
    pub(crate) title: Option<String>,
    pub(crate) author: Option<String>,
}

async fn web_shell(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let user_id = crate::books::progress::web_user_id(&state, &headers);
    let libraries = config
        .libraries
        .iter()
        .enumerate()
        .filter(|(_, library)| library.enabled)
        .map(|(index, library)| {
            json!({
                "id": index,
                "name": library.name,
                "kind": library.kind,
                "label": crate::harbinger::library_kind_label(&library.kind),
                "icon": crate::harbinger::library_kind_glyph(&library.kind),
                "folders": library.folders.len(),
                "href": format!("/?library={index}")
            })
        })
        .collect::<Vec<_>>();
    Json(json!({
        "user": { "id": user_id },
        "serverName": crate::harbinger::server_name(&state),
        "version": env!("CARGO_PKG_VERSION"),
        "commit": env!("HARBINGER_GIT_COMMIT"),
        "libraries": libraries
    }))
    .into_response()
}

/// The cached release state the topbar suggestion and MCP status tool read.
pub(crate) async fn update_status(State(state): State<AppState>) -> Response {
    Json(update::status_value(&state)).into_response()
}

/// An explicit "check now" from the suggestion panel. Throttled server-side,
/// so repeated clicks and retrying agents do not hammer GitHub.
pub(crate) async fn update_check(State(state): State<AppState>) -> Response {
    update::check_throttled(&state).await;
    Json(update::status_value(&state)).into_response()
}

/// The operator approving the suggestion: download, verify, replace, restart.
pub(crate) async fn update_install(State(state): State<AppState>) -> Response {
    match update::start_install(&state) {
        Ok(value) => Json(value).into_response(),
        Err(error) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": error })),
        )
            .into_response(),
    }
}

pub(crate) async fn libraries(State(state): State<AppState>) -> Response {
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let libraries = config
        .libraries
        .iter()
        .enumerate()
        .map(|(index, library)| {
            json!({
                "index": index,
                "name": library.name,
                "kind": library.kind,
                "folders": library.folders.len()
            })
        })
        .collect::<Vec<_>>();
    Json(json!({ "libraries": libraries })).into_response()
}

pub(crate) async fn search(State(state): State<AppState>, Query(query): Query<SearchQuery>) -> Response {
    let term = query.q.as_deref().unwrap_or_default().trim().to_owned();
    if term.is_empty() {
        return Json(json!({ "query": term, "results": [] })).into_response();
    }
    let mut results = Vec::new();
    results.extend(book_results(&state, &term, "").await);
    results.extend(audiobook_results(&state, &term, "").await);
    results.extend(movie_results(&state, &term));
    results.extend(tv_results(&state, &term));
    results.sort_by(|left, right| {
        let left_key = left
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_lowercase();
        let right_key = right
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_lowercase();
        left_key.cmp(&right_key)
    });
    results.truncate(RESULT_LIMIT);
    Json(json!({ "query": term, "results": results })).into_response()
}

pub(crate) async fn related(State(state): State<AppState>, Query(query): Query<RelatedQuery>) -> Response {
    let title = query.title.as_deref().unwrap_or_default().trim().to_owned();
    if title.is_empty() {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Json(json!({ "error": "A title is required." })),
        )
            .into_response();
    }
    let author = query
        .author
        .as_deref()
        .unwrap_or_default()
        .trim()
        .to_owned();
    let books = book_results(&state, &title, &author).await;
    let audiobooks = audiobook_results(&state, &title, &author).await;
    let movies = movie_results(&state, &title);
    let tv = tv_results(&state, &title);
    Json(json!({
        "title": title,
        "books": books,
        "audiobooks": audiobooks,
        "movies": movies,
        "tv": tv
    }))
    .into_response()
}

async fn book_results(state: &AppState, title: &str, author: &str) -> Vec<Value> {
    // A search answers within the request budget even when the catalog is
    // still being built, rather than waiting out a cold full-library scan.
    let catalog = match crate::books::catalog::Catalog::cached_or_refresh(state).await {
        Some(catalog) => catalog,
        None => Arc::new(crate::books::catalog::Catalog::default()),
    };
    let mut results = Vec::new();
    for editions in catalog.works(catalog.books.iter()) {
        let book = crate::books::catalog::preferred_edition(&editions);
        if !title_matches(title, &book.title) || !author_matches(author, book.author.as_deref()) {
            continue;
        }
        results.push(json!({
            "kind": "book",
            "title": book.title,
            "subtitle": book.author,
            "library": book.library_index,
            "libraryName": book.library_name,
            "path": book.rel_path,
            "href": book.overview_href(),
            "formats": editions.iter().map(|edition| edition.format.clone()).collect::<Vec<_>>()
        }));
        if results.len() >= RESULT_LIMIT {
            break;
        }
    }
    results
}

async fn audiobook_results(state: &AppState, title: &str, author: &str) -> Vec<Value> {
    // A search never waits on a cold catalog build (@rules.harbinger.
    // interactive_priority): the built catalog answers immediately, and while
    // one is still warming the search comes back empty — the same contract the
    // audiobook grid uses via `cached_or_refresh`.
    let catalog = match crate::audiobookshelf::catalog::Catalog::cached_or_refresh(state).await {
        Some(catalog) => catalog,
        None => Arc::new(crate::audiobookshelf::catalog::Catalog::empty()),
    };
    let mut results = Vec::new();
    for library in &catalog.libraries {
        for item in &library.items {
            if !title_matches(title, &item.title) || !author_matches(author, Some(&item.author)) {
                continue;
            }
            results.push(json!({
                "kind": "audiobook",
                "title": item.title,
                "subtitle": item.author,
                "library": library.source_index,
                "libraryName": library.name,
                "path": item.rel_path,
                "itemId": crate::media_store::short_id(&item.id),
                "href": format!(
                    "/?id={}",
                    crate::harbinger::url_encode(&crate::media_store::short_id(&item.id))
                )
            }));
            if results.len() >= RESULT_LIMIT {
                break;
            }
        }
    }
    results
}

fn movie_results(state: &AppState, title: &str) -> Vec<Value> {
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return Vec::new();
    };
    let media = media_snapshot(state);
    let mut results = Vec::new();
    let mut seen = HashSet::new();
    for (index, library) in config.libraries.iter().enumerate() {
        if !library.enabled || library.kind != "movie" {
            continue;
        }
        let metadata = plex_section_metadata(state, index + 1);
        for item in media.iter().filter(|item| media_in_library(item, library)) {
            let item_title = metadata
                .get(&item.id)
                .and_then(|metadata| metadata.get("title").or_else(|| metadata.get("name")))
                .and_then(Value::as_str)
                .unwrap_or(&item.title);
            if !title_matches(title, item_title) {
                continue;
            }
            let Some(root) = library
                .folders
                .iter()
                .find(|root| item.path.starts_with(root))
            else {
                continue;
            };
            let Ok(relative) = item.path.strip_prefix(root) else {
                continue;
            };
            // @rules.harbinger.media_artwork_ids — the item page is
            // id-addressed (nav id = the stored object id), not `?library=&path=`.
            let href = format!(
                "/?id={}",
                crate::harbinger::url_encode(&crate::media_store::short_id(&item.id))
            );
            if !seen.insert(href.clone()) {
                continue;
            }
            results.push(json!({
                "kind": "movie",
                "title": item_title,
                "subtitle": library.name,
                "library": index,
                "libraryName": library.name,
                "mediaId": crate::media_store::short_id(&item.id),
                "path": relative.to_string_lossy(),
                "href": href
            }));
            if results.len() >= RESULT_LIMIT {
                return results;
            }
        }
    }
    results
}

fn tv_results(state: &AppState, title: &str) -> Vec<Value> {
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return Vec::new();
    };
    let media = media_snapshot(state);
    let mut results = Vec::new();
    let mut seen = HashSet::new();
    for (index, library) in config.libraries.iter().enumerate() {
        if !library.enabled || library.kind != "tv" {
            continue;
        }
        let shows = crate::harbinger::plex_tv_show_groups(
            index + 1,
            &library.folders,
            media.iter().filter(|item| media_in_library(item, library)),
        );
        for show in shows {
            if !title_matches(title, &show.title) {
                continue;
            }
            let Some(episode) = show.episodes.first() else {
                continue;
            };
            let Some(root) = library
                .folders
                .iter()
                .find(|root| episode.path.starts_with(root))
            else {
                continue;
            };
            let Ok(relative) = episode.path.strip_prefix(root) else {
                continue;
            };
            let Some(show_folder) = relative.components().next() else {
                continue;
            };
            let show_path = show_folder.as_os_str().to_string_lossy().into_owned();
            let href = format!(
                "/?library={}&path={}",
                index,
                crate::harbinger::url_encode(&show_path)
            );
            if !seen.insert(href.clone()) {
                continue;
            }
            results.push(json!({
                "kind": "tv",
                "title": show.title,
                "subtitle": library.name,
                "library": index,
                "libraryName": library.name,
                "path": show_path,
                "href": href
            }));
            if results.len() >= RESULT_LIMIT {
                return results;
            }
        }
    }
    results
}

fn title_matches(query: &str, title: &str) -> bool {
    let query = query.trim();
    if query.is_empty() {
        return true;
    }
    if crate::books::api::related_title(query, title) {
        return true;
    }
    let query = crate::books::catalog::normalize_work_text(query);
    let title = crate::books::catalog::normalize_work_text(title);
    !query.is_empty() && title.contains(&query)
}

fn author_matches(query: &str, author: Option<&str>) -> bool {
    let query = query.trim();
    if query.is_empty() {
        return true;
    }
    author.is_none_or(|author| crate::books::api::related_author(Some(query), Some(author)))
}
