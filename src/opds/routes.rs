//! OPDS route handlers: the root navigation document, one acquisition feed
//! per books/audiobooks library, search, and the cover/acquisition routes.
//!
//! Feeds render from the cached catalogs and never wait on a cold build
//! (`@rules.harbinger.interactive_priority`): a warming catalog answers an
//! empty feed the reader can retry, while cover and acquisition requests —
//! which address one item — use the shared catalog loaders.

use super::feeds::{
    self, ACQUISITION_REL, CATALOG_MIME, IMAGE_REL, IMAGE_THUMBNAIL_REL, OpdsEntry, OpdsLink,
    SUBSECTION_REL,
};
use crate::harbinger::{AppState, is_audiobook_library, is_book_library};
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, Method, StatusCode, header},
    response::{IntoResponse, Response},
};

fn feed_response(body: String) -> Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, header::HeaderValue::from_static(CATALOG_MIME))],
        body,
    )
        .into_response()
}

/// `GET /opds` — the root navigation document: one subsection per enabled
/// books or audiobooks library, plus the search template.
pub(crate) async fn root_document(State(state): State<AppState>) -> Response {
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let mut entries = Vec::new();
    for (index, library) in config.libraries.iter().enumerate() {
        if !library.enabled || (!is_book_library(&library.kind) && !is_audiobook_library(&library.kind)) {
            continue;
        }
        entries.push(OpdsEntry {
            id_key: format!("library:{index}"),
            title: library.name.clone(),
            updated: None,
            author: None,
            content: None,
            language: None,
            links: vec![OpdsLink {
                rel: SUBSECTION_REL,
                mime: CATALOG_MIME.to_owned(),
                href: format!("/opds/library/{index}"),
                title: None,
            }],
        });
    }
    let search = OpdsLink {
        rel: "search",
        mime: CATALOG_MIME.to_owned(),
        href: "/opds/search?q={searchTerms}".to_owned(),
        title: None,
    };
    let server_name = state
        .server_name
        .read()
        .map(|name| name.clone())
        .unwrap_or_else(|_| "harbinger".to_owned());
    feed_response(feeds::render_feed(
        &server_name,
        "root",
        "/opds",
        "/opds",
        &[search],
        &entries,
    ))
}

/// `GET /opds/library/:section` — the acquisition feed for one configured
/// library, addressed by its index in the server configuration.
pub(crate) async fn library_feed(
    State(state): State<AppState>,
    Path(section): Path<usize>,
) -> Response {
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Some(library) = config.libraries.get(section) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !library.enabled {
        return StatusCode::NOT_FOUND.into_response();
    }
    if is_book_library(&library.kind) {
        return book_library_feed(&state, section, &library.name).await;
    }
    if is_audiobook_library(&library.kind) {
        return audiobook_library_feed(&state, section, &library.name).await;
    }
    StatusCode::NOT_FOUND.into_response()
}

async fn book_library_feed(state: &AppState, section: usize, name: &str) -> Response {
    let Some(catalog) = crate::books::catalog::Catalog::cached_or_refresh(state).await else {
        // The catalog is still warming: an empty feed answers immediately and
        // the reader retries, never blocking on the cold build.
        return feed_response(feeds::render_feed(name, &format!("library:{section}"), &format!("/opds/library/{section}"), &format!("/opds/library/{section}"), &[], &[]));
    };
    let entries = work_entries(&catalog, catalog.works_for_library(section));
    feed_response(feeds::render_feed(
        name,
        &format!("library:{section}"),
        &format!("/opds/library/{section}"),
        &format!("/opds/library/{section}"),
        &[],
        &entries,
    ))
}

async fn audiobook_library_feed(state: &AppState, section: usize, name: &str) -> Response {
    let Some(catalog) = crate::audiobookshelf::catalog::Catalog::cached_or_refresh(state).await
    else {
        return feed_response(feeds::render_feed(name, &format!("library:{section}"), &format!("/opds/library/{section}"), &format!("/opds/library/{section}"), &[], &[]));
    };
    let Some(library) = catalog.libraries.iter().find(|library| library.source_index == section)
    else {
        return feed_response(feeds::render_feed(name, &format!("library:{section}"), &format!("/opds/library/{section}"), &format!("/opds/library/{section}"), &[], &[]));
    };
    let entries = library
        .items
        .iter()
        .map(|item| audiobook_entry(item))
        .collect::<Vec<_>>();
    feed_response(feeds::render_feed(
        name,
        &format!("library:{section}"),
        &format!("/opds/library/{section}"),
        &format!("/opds/library/{section}"),
        &[],
        &entries,
    ))
}

/// `GET /opds/search?q=` — books first, then audiobooks, each in title order
/// (the shared `web_title_sort_key`, so "The …" sorts under its next word).
pub(crate) async fn search_feed(
    State(state): State<AppState>,
    Query(query): Query<SearchQuery>,
) -> Response {
    let needle = query.q.trim().to_lowercase();
    if needle.is_empty() {
        return feed_response(feeds::render_feed(
            "Search",
            "search",
            "/opds/search",
            "/opds",
            &[],
            &[],
        ));
    }
    let mut entries = Vec::new();
    if let Some(catalog) = crate::books::catalog::Catalog::cached_or_refresh(&state).await {
        let matches = catalog
            .books
            .iter()
            .filter(|book| book_matches(book, &needle))
            .collect::<Vec<_>>();
        entries.extend(work_entries(&catalog, catalog.works(matches.into_iter())));
    }
    if let Some(catalog) = crate::audiobookshelf::catalog::Catalog::cached_or_refresh(&state).await {
        let mut matches = catalog
            .libraries
            .iter()
            .flat_map(|library| &library.items)
            .filter(|item| crate::harbinger::audiobook_item_matches(item, &needle))
            .collect::<Vec<_>>();
        matches.sort_by(|left, right| {
            crate::harbinger::web_title_sort_key(&audiobook_title(left))
                .cmp(&crate::harbinger::web_title_sort_key(&audiobook_title(right)))
                .then_with(|| left.path.cmp(&right.path))
        });
        entries.extend(matches.iter().map(|item| audiobook_entry(item)));
    }
    feed_response(feeds::render_feed(
        "Search",
        "search",
        "/opds/search",
        "/opds",
        &[],
        &entries,
    ))
}

#[derive(serde::Deserialize)]
pub(crate) struct SearchQuery {
    #[serde(default)]
    pub(crate) q: String,
}

fn book_matches(book: &crate::books::catalog::Book, needle: &str) -> bool {
    let contains = |value: &str| value.to_lowercase().contains(needle);
    contains(&book.title)
        || book
            .author
            .as_deref()
            .is_some_and(|author| contains(author))
        || book.series.as_deref().is_some_and(|series| contains(series))
        || book.description.as_deref().is_some_and(|description| contains(description))
        || book.publisher.as_deref().is_some_and(|publisher| contains(publisher))
}

/// One entry per work: the grouped editions become acquisition links on the
/// preferred edition's record (`@rules.bookorbit.book_grouping`).
fn work_entries(
    catalog: &crate::books::catalog::Catalog,
    works: Vec<Vec<&crate::books::catalog::Book>>,
) -> Vec<OpdsEntry> {
    works
        .iter()
        .map(|editions| {
            let preferred = crate::books::catalog::preferred_edition(editions);
            let mut links = Vec::new();
            if preferred.cover_path.is_some() {
                let cover = format!("/opds/cover/{}", preferred.id);
                links.push(OpdsLink {
                    rel: IMAGE_REL,
                    mime: "image/jpeg".to_owned(),
                    href: cover.clone(),
                    title: None,
                });
                links.push(OpdsLink {
                    rel: IMAGE_THUMBNAIL_REL,
                    mime: "image/jpeg".to_owned(),
                    href: cover,
                    title: None,
                });
            }
            for edition in catalog.editions_of(preferred) {
                links.push(OpdsLink {
                    rel: ACQUISITION_REL,
                    mime: crate::books::api::ebook_content_type(&edition.path).to_owned(),
                    href: format!("/opds/acquire/{}", edition.id),
                    title: Some(edition.format.clone()),
                });
            }
            OpdsEntry {
                id_key: preferred.id.clone(),
                title: preferred.title.clone(),
                updated: Some(preferred.modified),
                author: preferred.author.clone(),
                content: preferred.description.clone(),
                language: None,
                links,
            }
        })
        .collect()
}

fn audiobook_title(item: &crate::audiobookshelf::catalog::Item) -> String {
    item.metadata
        .title
        .clone()
        .unwrap_or_else(|| item.title.clone())
}

fn audiobook_entry(item: &crate::audiobookshelf::catalog::Item) -> OpdsEntry {
    // The acquisition and cover links address the item by its MID, the one
    // canonical client-visible id (@rules.harbinger.media_id_format).
    let mid = crate::media_store::short_id(&item.id);
    let mut links = Vec::new();
    if item.cover_path.is_some() {
        let cover = format!("/opds/cover/{mid}");
        links.push(OpdsLink {
            rel: IMAGE_REL,
            mime: "image/jpeg".to_owned(),
            href: cover.clone(),
            title: None,
        });
        links.push(OpdsLink {
            rel: IMAGE_THUMBNAIL_REL,
            mime: "image/jpeg".to_owned(),
            href: cover,
            title: None,
        });
    }
    for file in &item.audio_files {
        links.push(OpdsLink {
            rel: ACQUISITION_REL,
            mime: file.mime.clone(),
            href: format!("/opds/acquire/{mid}/{}", file.index),
            title: Some(if file.title.is_empty() {
                format!("Track {}", file.index)
            } else {
                file.title.clone()
            }),
        });
    }
    let author = if item.metadata.authors.is_empty() {
        Some(item.author.clone())
    } else {
        Some(item.metadata.authors.join(", "))
    };
    let language = if item.metadata.language.is_empty() {
        None
    } else {
        Some(item.metadata.language.clone())
    };
    OpdsEntry {
        id_key: mid,
        title: audiobook_title(item),
        updated: u64::try_from(item.updated_ms / 1000).ok(),
        author: author.filter(|author| !author.is_empty()),
        content: Some(item.metadata.description.clone()),
        language,
        links,
    }
}

/// `GET /opds/cover/:id` — the item's stored cover, the same bytes the web
/// artwork route serves, behind OPDS Basic auth.
pub(crate) async fn cover(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    // Resolve against an already-built catalog first so neither catalog
    // warms the other (@rules.harbinger.interactive_priority).
    if let Some(book) = crate::books::catalog::Catalog::cached(&state)
        .and_then(|catalog| catalog.find_id(&id).cloned())
    {
        return crate::books::api::book_cover_response(&state, &book, false, true).await;
    }
    if let Some(catalog) = crate::audiobookshelf::catalog::Catalog::cached(&state) {
        if let Some(item) = catalog.find_item(&id) {
            let source_index = catalog
                .item_library(item)
                .map(|library| library.source_index)
                .unwrap_or_default();
            return crate::harbinger::audiobook_item_cover(&state, source_index, item, false, true)
                .await;
        }
    }
    let book_catalog = crate::books::catalog::Catalog::load_async(&state).await;
    if let Some(book) = book_catalog.find_id(&id).cloned() {
        return crate::books::api::book_cover_response(&state, &book, false, true).await;
    }
    let audiobook_catalog = crate::audiobookshelf::catalog::Catalog::load_async(&state).await;
    if let Some(item) = audiobook_catalog.find_item(&id) {
        let source_index = audiobook_catalog
            .item_library(item)
            .map(|library| library.source_index)
            .unwrap_or_default();
        return crate::harbinger::audiobook_item_cover(&state, source_index, item, false, true)
            .await;
    }
    StatusCode::NOT_FOUND.into_response()
}

/// `GET /opds/acquire/:id` — one ebook edition's original file as an
/// attachment, the same bytes and content type the web download serves.
pub(crate) async fn acquire_book(State(state): State<AppState>, Path(id): Path<String>) -> Response {
    let catalog = crate::books::catalog::Catalog::load_async(&state).await;
    let Some(book) = catalog.find_id(&id).cloned() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    crate::books::api::serve_book_file(&state, &book).await
}

/// `GET /opds/acquire/:id/:track` — one audiobook track file, range-enabled
/// and served as a download.
pub(crate) async fn acquire_track(
    State(state): State<AppState>,
    Path((id, track)): Path<(String, String)>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    let Ok(track) = track.parse::<usize>() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let catalog = crate::audiobookshelf::catalog::Catalog::load_async(&state).await;
    let Some(item) = catalog.find_item(&id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(file) = item.audio_files.iter().find(|file| file.index == track) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    crate::audiobookshelf::api::serve_audio(item, file, method, headers, true).await
}