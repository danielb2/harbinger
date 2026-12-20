//! OPDS route handlers: the root navigation document, one acquisition feed
//! per books/audiobooks library, search, and the cover/acquisition routes.
//!
//! Feeds render from the cached catalogs and never wait on a cold build
//! (`@rules.harbinger.interactive_priority`): a warming catalog answers an
//! empty feed the reader can retry, while cover and acquisition requests —
//! which address one item — use the shared catalog loaders.

use super::feeds::{
    self, ACQUISITION_MIME, ACQUISITION_REL, IMAGE_REL, IMAGE_THUMBNAIL_REL, NAVIGATION_MIME,
    OpdsEntry, OpdsLink, SUBSECTION_REL,
};
use crate::harbinger::{AppState, is_audiobook_library, is_book_library};
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, Method, StatusCode, header},
    response::{IntoResponse, Response},
};

/// Feeds are paginated so low-memory OPDS readers (e-ink firmware with a
/// fixed entry buffer) can browse a large library without parsing one huge
/// document.
const FEED_PAGE_SIZE: usize = 25;

fn feed_response(body: String, mime: &'static str) -> Response {
    // Declare the charset explicitly on the header: readers that infer the
    // encoding from Content-Type instead of reading the XML declaration
    // otherwise fall back to a single-byte default and fail to parse feeds
    // whose metadata contains multi-byte UTF-8 characters. The link `type`
    // attributes keep the exact OPDS 1.2 media types (§7.1.3), which readers
    // match as strings; only the response header carries the parameter.
    let content_type = match header::HeaderValue::from_str(&format!("{mime};charset=utf-8")) {
        Ok(value) => value,
        Err(_) => header::HeaderValue::from_static(mime),
    };
    (StatusCode::OK, [(header::CONTENT_TYPE, content_type)], body).into_response()
}

#[derive(serde::Deserialize, Default)]
pub(crate) struct PageQuery {
    #[serde(default)]
    pub(crate) page: Option<usize>,
}

fn page_bounds(total: usize, requested: Option<usize>) -> (usize, usize, usize, usize) {
    let total_pages = total.div_ceil(FEED_PAGE_SIZE).max(1);
    let page = requested.unwrap_or(1).clamp(1, total_pages);
    let start = (page - 1) * FEED_PAGE_SIZE;
    let end = (start + FEED_PAGE_SIZE).min(total);
    (page, total_pages, start, end)
}

fn page_href(base: &str, query: Option<(&str, &str)>, page: usize) -> String {
    let mut href = base.to_owned();
    let mut separator = '?';
    if let Some((name, value)) = query {
        href.push('?');
        href.push_str(name);
        href.push('=');
        href.push_str(&crate::harbinger::url_encode(value));
        separator = '&';
    }
    if page > 1 {
        href.push(separator);
        href.push_str("page=");
        href.push_str(&page.to_string());
    }
    href
}

fn pagination_links(
    base: &str,
    query: Option<(&str, &str)>,
    page: usize,
    total_pages: usize,
) -> Vec<OpdsLink> {
    let link = |rel: &'static str, target: usize| OpdsLink {
        rel,
        mime: ACQUISITION_MIME.to_owned(),
        href: page_href(base, query, target),
        title: None,
    };
    let mut links = Vec::new();
    if page > 1 {
        links.push(link("first", 1));
        links.push(link("previous", page - 1));
    }
    if page < total_pages {
        links.push(link("next", page + 1));
        links.push(link("last", total_pages));
    }
    links
}

fn paged_feed_response(
    title: &str,
    id_key: &str,
    base_href: &str,
    query: Option<(&str, &str)>,
    requested_page: Option<usize>,
    entries: Vec<OpdsEntry>,
) -> Response {
    let (page, total_pages, start, end) = page_bounds(entries.len(), requested_page);
    let page_entries = entries
        .into_iter()
        .skip(start)
        .take(end.saturating_sub(start))
        .collect::<Vec<_>>();
    let links = pagination_links(base_href, query, page, total_pages);
    let self_href = page_href(base_href, query, page);
    let body = feeds::render_feed(
        title,
        id_key,
        ACQUISITION_MIME,
        &self_href,
        base_href,
        &links,
        &page_entries,
    );
    feed_response(body, ACQUISITION_MIME)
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
                mime: ACQUISITION_MIME.to_owned(),
                href: format!("/opds/library/{index}"),
                title: None,
            }],
        });
    }
    let search = OpdsLink {
        rel: "search",
        mime: ACQUISITION_MIME.to_owned(),
        href: "/opds/search?q={searchTerms}".to_owned(),
        title: None,
    };
    let server_name = state
        .server_name
        .read()
        .map(|name| name.clone())
        .unwrap_or_else(|_| "harbinger".to_owned());
    feed_response(
        feeds::render_feed(
            &server_name,
            "root",
            NAVIGATION_MIME,
            "/opds",
            "/opds",
            &[search],
            &entries,
        ),
        NAVIGATION_MIME,
    )
}

/// `GET /opds/library/:section` — the acquisition feed for one configured
/// library, addressed by its index in the server configuration.
pub(crate) async fn library_feed(
    State(state): State<AppState>,
    Path(section): Path<usize>,
    Query(query): Query<PageQuery>,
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
        return book_library_feed(&state, section, &library.name, query.page).await;
    }
    if is_audiobook_library(&library.kind) {
        return audiobook_library_feed(&state, section, &library.name, query.page).await;
    }
    StatusCode::NOT_FOUND.into_response()
}

async fn book_library_feed(
    state: &AppState,
    section: usize,
    name: &str,
    page: Option<usize>,
) -> Response {
    let base_href = format!("/opds/library/{section}");
    let id_key = format!("library:{section}");
    let Some(catalog) = crate::books::catalog::Catalog::cached_or_refresh(state).await else {
        // The catalog is still warming: an empty feed answers immediately and
        // the reader retries, never blocking on the cold build.
        return paged_feed_response(name, &id_key, &base_href, None, page, Vec::new());
    };
    let entries = work_entries(&catalog, catalog.works_for_library(section));
    paged_feed_response(name, &id_key, &base_href, None, page, entries)
}

async fn audiobook_library_feed(
    state: &AppState,
    section: usize,
    name: &str,
    page: Option<usize>,
) -> Response {
    let base_href = format!("/opds/library/{section}");
    let id_key = format!("library:{section}");
    let Some(catalog) = crate::audiobookshelf::catalog::Catalog::cached_or_refresh(state).await
    else {
        return paged_feed_response(name, &id_key, &base_href, None, page, Vec::new());
    };
    let Some(library) = catalog.libraries.iter().find(|library| library.source_index == section)
    else {
        return paged_feed_response(name, &id_key, &base_href, None, page, Vec::new());
    };
    let entries = library
        .items
        .iter()
        .map(audiobook_entry)
        .collect::<Vec<_>>();
    paged_feed_response(name, &id_key, &base_href, None, page, entries)
}

/// `GET /opds/search?q=` — books first, then audiobooks, each in title order
/// (the shared `web_title_sort_key`, so "The …" sorts under its next word).
pub(crate) async fn search_feed(
    State(state): State<AppState>,
    Query(query): Query<SearchQuery>,
) -> Response {
    let needle = query.q.trim().to_lowercase();
    if needle.is_empty() {
        return paged_feed_response(
            "Search",
            "search",
            "/opds/search",
            None,
            query.page,
            Vec::new(),
        );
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
    paged_feed_response(
        "Search",
        "search",
        "/opds/search",
        Some(("q", query.q.as_str())),
        query.page,
        entries,
    )
}

#[derive(serde::Deserialize)]
pub(crate) struct SearchQuery {
    #[serde(default)]
    pub(crate) q: String,
    #[serde(default)]
    pub(crate) page: Option<usize>,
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