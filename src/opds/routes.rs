//! OPDS route handlers: the root navigation document (one subsection per
//! enabled library), each library's landing with All/Recent/Random/Authors/
//! Series/Genres scoped to that library, the global catalog/taxonomy/recent/
//! random feeds, search, and the cover/acquisition routes. The scoped and
//! global feeds share one implementation parameterized by scope.
//!
//! Feeds render from the cached catalogs and never wait on a cold build
//! (`@rules.harbinger.interactive_priority`): a warming catalog answers an
//! empty feed the reader can retry, while cover and acquisition requests —
//! which address one item — use the shared catalog loaders.

use super::feeds::{
    self, ACQUISITION_MIME, ACQUISITION_REL, IMAGE_REL, IMAGE_THUMBNAIL_REL, NAVIGATION_MIME,
    OpdsCategory, OpdsEntry, OpdsLink, SUBSECTION_REL,
};
use crate::harbinger::{
    AppState, is_audiobook_library, is_book_library, url_encode, web_title_sort_key,
};
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, Method, StatusCode, header},
    response::{IntoResponse, Response},
};
use rand_core::{OsRng, RngCore};
use std::collections::{HashMap, HashSet};

/// Feeds are paginated so low-memory OPDS readers (e-ink firmware with a
/// fixed entry buffer) can browse a large library without parsing one huge
/// document.
const FEED_PAGE_SIZE: usize = 25;
const RANDOM_FEED_SIZE: usize = 25;
const SERIES_SORT_REL: &str = "http://opds-spec.org/sort/series";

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

fn page_href(base: &str, query: &[(&str, &str)], page: usize) -> String {
    let mut href = base.to_owned();
    let mut separator = '?';
    for (name, value) in query {
        href.push(separator);
        href.push_str(name);
        href.push('=');
        href.push_str(&url_encode(value));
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
    query: &[(&str, &str)],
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
    start_href: &str,
    query: &[(&str, &str)],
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
        start_href,
        &links,
        &page_entries,
    );
    feed_response(body, ACQUISITION_MIME)
}

fn catalog_href(param: &str, value: &str) -> String {
    format!("/opds/catalog?{param}={}", url_encode(value))
}

fn normalized(value: &str) -> String {
    value.trim().to_lowercase()
}

fn author_names(author: Option<&str>) -> Vec<String> {
    author
        .map(crate::audiobookshelf::scanner::parse_names)
        .unwrap_or_default()
}

#[derive(Clone)]
struct SeriesRef {
    base: String,
    label: String,
    index: Option<f64>,
}

/// One taxonomical series reference per stored label, deduped by base so
/// numbered volumes group together (`@rules.bookorbit.library_taxonomy_links`).
fn series_refs(labels: impl IntoIterator<Item = String>) -> Vec<SeriesRef> {
    let mut refs = Vec::new();
    let mut seen = HashSet::new();
    for label in labels {
        for label in label.split(" · ") {
            let label = label.trim();
            if label.is_empty() {
                continue;
            }
            let (base, index) = crate::harbinger::library_sort::series_parts(label);
            let base = base.trim().to_owned();
            if base.is_empty() || !seen.insert(base.to_lowercase()) {
                continue;
            }
            refs.push(SeriesRef {
                base,
                label: crate::harbinger::library_sort::series_link_title(label),
                index,
            });
        }
    }
    refs
}

fn push_series_links(links: &mut Vec<OpdsLink>, series: &[SeriesRef]) {
    for reference in series {
        links.push(OpdsLink {
            rel: SERIES_SORT_REL,
            mime: ACQUISITION_MIME.to_owned(),
            href: catalog_href("series", &reference.base),
            title: Some(reference.label.clone()),
        });
    }
}

fn entry_categories(series: &[SeriesRef], genres: &[String]) -> Vec<OpdsCategory> {
    let mut categories = Vec::new();
    for reference in series {
        categories.push(OpdsCategory {
            term: reference.base.clone(),
            label: reference.label.clone(),
            scheme: Some(SERIES_SORT_REL),
        });
    }
    for genre in genres {
        categories.push(OpdsCategory {
            term: genre.clone(),
            label: genre.clone(),
            scheme: None,
        });
    }
    categories
}

/// A compact summary line readers can show in list views, where Atom has no
/// dedicated series element. The machine-readable value is also emitted as a
/// `<category>` with the series sort scheme.
fn series_summary(series: &[SeriesRef]) -> Option<String> {
    let labels = series
        .iter()
        .map(|reference| reference.label.as_str())
        .collect::<Vec<_>>();
    (!labels.is_empty()).then(|| format!("Series: {}", labels.join(", ")))
}

/// Combine the series line with the item description: readers that render
/// `<content>` when present otherwise `<summary>` would hide the series on
/// described items. The series stays first so list snippets show it.
fn entry_content(summary: &Option<String>, description: Option<&str>) -> Option<String> {
    let description = description.map(str::trim).filter(|value| !value.is_empty());
    match (summary, description) {
        (Some(summary), Some(description)) => Some(format!("{summary}\n\n{description}")),
        (Some(summary), None) => Some(summary.clone()),
        (None, Some(description)) => Some(description.to_owned()),
        (None, None) => None,
    }
}

/// One catalog item with the facets the OPDS browse tree groups by.
struct CatalogEntry {
    entry: OpdsEntry,
    title_key: String,
    author_text: Option<String>,
    authors: Vec<String>,
    series: Vec<SeriesRef>,
    genres: Vec<String>,
    updated: u64,
    /// The config library section this entry belongs to. The library-scoped
    /// feeds retain exactly the entries of their section, so one entry
    /// builder serves both the global and the per-library surfaces.
    library: usize,
}

fn navigation_entry(
    id_key: &str,
    title: &str,
    content: &str,
    href: &str,
    mime: &'static str,
) -> OpdsEntry {
    OpdsEntry {
        id_key: id_key.to_owned(),
        title: title.to_owned(),
        updated: None,
        author: None,
        content: Some(content.to_owned()),
        summary: None,
        categories: Vec::new(),
        language: None,
        links: vec![OpdsLink {
            rel: SUBSECTION_REL,
            mime: mime.to_owned(),
            href: href.to_owned(),
            title: None,
        }],
    }
}

fn sort_by_title(entries: &mut [CatalogEntry]) {
    entries.sort_by(|left, right| {
        left.title_key
            .cmp(&right.title_key)
            .then_with(|| left.entry.id_key.cmp(&right.entry.id_key))
    });
}

fn counted_values(
    entries: &[CatalogEntry],
    values: impl Fn(&CatalogEntry) -> Vec<String>,
) -> Vec<(String, usize)> {
    let mut counts: HashMap<String, (String, usize)> = HashMap::new();
    for entry in entries {
        let mut seen = HashSet::new();
        for value in values(entry) {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                continue;
            }
            let key = trimmed.to_lowercase();
            if !seen.insert(key.clone()) {
                continue;
            }
            let slot = counts
                .entry(key)
                .or_insert_with(|| (trimmed.to_owned(), 0));
            slot.1 += 1;
        }
    }
    let mut list = counts.into_values().collect::<Vec<_>>();
    list.sort_by(|(left, _), (right, _)| {
        web_title_sort_key(left)
            .cmp(&web_title_sort_key(right))
            .then_with(|| left.cmp(right))
    });
    list
}

fn navigation_feed(
    title: &str,
    id_key: &str,
    self_href: &str,
    filter_base: &str,
    start_href: &str,
    values: Vec<(String, usize)>,
    param: &str,
) -> Response {
    let entries = values
        .into_iter()
        .map(|(name, count)| OpdsEntry {
            id_key: format!("{id_key}:{name}"),
            title: name.clone(),
            updated: None,
            author: None,
            content: Some(format!(
                "{count} {}",
                if count == 1 { "book" } else { "books" }
            )),
            summary: None,
            categories: Vec::new(),
            language: None,
            links: vec![OpdsLink {
                rel: SUBSECTION_REL,
                mime: ACQUISITION_MIME.to_owned(),
                href: format!("{filter_base}?{param}={}", url_encode(&name)),
                title: None,
            }],
        })
        .collect::<Vec<_>>();
    let search = OpdsLink {
        rel: "search",
        mime: ACQUISITION_MIME.to_owned(),
        href: "/opds/search?q={searchTerms}".to_owned(),
        title: None,
    };
    feed_response(
        feeds::render_feed(
            title,
            id_key,
            NAVIGATION_MIME,
            self_href,
            start_href,
            &[search],
            &entries,
        ),
        NAVIGATION_MIME,
    )
}

/// `GET /opds` — the root navigation document: one subsection per enabled
/// books or audiobooks library. The first level groups by library; each
/// library's landing offers All, Recent, Random, Authors, Series, and Genres
/// scoped to that library.
pub(crate) async fn root_document(State(state): State<AppState>) -> Response {
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let mut entries = Vec::new();
    for (index, library) in config.libraries.iter().enumerate() {
        if !library.enabled || (!is_book_library(&library.kind) && !is_audiobook_library(&library.kind)) {
            continue;
        }
        entries.push(navigation_entry(
            &format!("library:{index}"),
            &library.name,
            "",
            &format!("/opds/library/{index}"),
            NAVIGATION_MIME,
        ));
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

/// `GET /opds/library/:section` — the library's navigation landing: the six
/// browse options (All, Recent, Random, Authors, Series, Genres) scoped to
/// this library. Pure navigation rendered from the configuration, so it
/// answers even while the catalogs are still warming.
pub(crate) async fn library_feed(
    State(state): State<AppState>,
    Path(section): Path<usize>,
) -> Response {
    let Some(name) = configured_library(&state, section) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let base = format!("/opds/library/{section}");
    let entries = vec![
        navigation_entry(
            &format!("library:{section}:all"),
            "All",
            "Every item in this library",
            &format!("{base}/all"),
            ACQUISITION_MIME,
        ),
        navigation_entry(
            &format!("library:{section}:recent"),
            "Recent",
            "Recently added items",
            &format!("{base}/recent"),
            ACQUISITION_MIME,
        ),
        navigation_entry(
            &format!("library:{section}:random"),
            "Random",
            "25 random picks",
            &format!("{base}/random"),
            ACQUISITION_MIME,
        ),
        navigation_entry(
            &format!("library:{section}:authors"),
            "Authors",
            "Browse by author",
            &format!("{base}/authors"),
            NAVIGATION_MIME,
        ),
        navigation_entry(
            &format!("library:{section}:series"),
            "Series",
            "Browse by series",
            &format!("{base}/series"),
            NAVIGATION_MIME,
        ),
        navigation_entry(
            &format!("library:{section}:genres"),
            "Genres",
            "Browse by genre",
            &format!("{base}/genres"),
            NAVIGATION_MIME,
        ),
    ];
    let body = feeds::render_feed(
        &name,
        &format!("library:{section}"),
        NAVIGATION_MIME,
        &base,
        "/opds",
        &[],
        &entries,
    );
    feed_response(body, NAVIGATION_MIME)
}

/// The display name of a configured library servable by OPDS, or `None` when
/// the section is unknown, disabled, or not a books/audiobooks library.
fn configured_library(state: &AppState, section: usize) -> Option<String> {
    let config = state.config.lock().ok()?;
    let library = config.libraries.get(section)?;
    if !library.enabled || (!is_book_library(&library.kind) && !is_audiobook_library(&library.kind)) {
        return None;
    }
    Some(library.name.clone())
}

/// `GET /opds/library/:section/all` — the acquisition feed of one library.
pub(crate) async fn library_catalog_feed(
    State(state): State<AppState>,
    Path(section): Path<usize>,
    Query(query): Query<CatalogQuery>,
) -> Response {
    let Some(name) = configured_library(&state, section) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    catalog_response(
        &state,
        Some(section),
        Some(&name),
        &query,
        &format!("/opds/library/{section}/all"),
    )
    .await
}

/// `GET /opds/library/:section/recent` — the library's recently changed
/// items, newest first.
pub(crate) async fn library_recent_feed(
    State(state): State<AppState>,
    Path(section): Path<usize>,
    Query(query): Query<PageQuery>,
) -> Response {
    if configured_library(&state, section).is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    recent_response(
        &state,
        Some(section),
        "Recent",
        &format!("library:{section}:recent"),
        &format!("/opds/library/{section}/recent"),
        &format!("/opds/library/{section}"),
        query.page,
    )
    .await
}

/// `GET /opds/library/:section/random` — a fresh bounded random sample of
/// one library.
pub(crate) async fn library_random_feed(
    State(state): State<AppState>,
    Path(section): Path<usize>,
) -> Response {
    if configured_library(&state, section).is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    random_response(
        &state,
        Some(section),
        "Random",
        &format!("library:{section}:random"),
        &format!("/opds/library/{section}/random"),
        &format!("/opds/library/{section}"),
    )
    .await
}

/// `GET /opds/library/:section/authors` — the library's author navigation.
pub(crate) async fn library_authors_feed(
    State(state): State<AppState>,
    Path(section): Path<usize>,
) -> Response {
    taxonomy_response(&state, Some(section), Taxonomy::Authors).await
}

/// `GET /opds/library/:section/series` — the library's series navigation.
pub(crate) async fn library_series_feed(
    State(state): State<AppState>,
    Path(section): Path<usize>,
) -> Response {
    taxonomy_response(&state, Some(section), Taxonomy::Series).await
}

/// `GET /opds/library/:section/genres` — the library's genre navigation.
pub(crate) async fn library_genres_feed(
    State(state): State<AppState>,
    Path(section): Path<usize>,
) -> Response {
    taxonomy_response(&state, Some(section), Taxonomy::Genres).await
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
            "/opds/search",
            &[],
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
        let mut matches: Vec<(usize, &crate::audiobookshelf::catalog::Item)> = Vec::new();
        for library in &catalog.libraries {
            matches.extend(
                library
                    .items
                    .iter()
                    .filter(|item| crate::harbinger::audiobook_item_matches(item, &needle))
                    .map(|item| (library.source_index, item)),
            );
        }
        matches.sort_by(|left, right| {
            crate::harbinger::web_title_sort_key(&audiobook_title(left.1))
                .cmp(&crate::harbinger::web_title_sort_key(&audiobook_title(right.1)))
                .then_with(|| left.1.path.cmp(&right.1.path))
        });
        entries.extend(
            matches
                .iter()
                .map(|(source_index, item)| audiobook_entry(*source_index, item)),
        );
    }
    paged_feed_response(
        "Search",
        "search",
        "/opds/search",
        "/opds/search",
        &[("q", query.q.as_str())],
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
fn book_work_entry(
    catalog: &crate::books::catalog::Catalog,
    editions: &[&crate::books::catalog::Book],
) -> CatalogEntry {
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
    let series = series_refs(preferred.series.iter().cloned());
    push_series_links(&mut links, &series);
    let genres = crate::harbinger::library_sort::genre_terms(
        preferred
            .genres
            .iter()
            .chain(preferred.tags.iter())
            .map(String::as_str),
    );
    let categories = entry_categories(&series, &genres);
    let summary = series_summary(&series);
    let content = entry_content(&summary, preferred.description.as_deref());
    let authors = author_names(preferred.author.as_deref());
    let entry = OpdsEntry {
        id_key: preferred.id.clone(),
        title: preferred.title.clone(),
        updated: Some(preferred.modified),
        author: preferred.author.clone(),
        content,
        summary,
        categories,
        language: None,
        links,
    };
    CatalogEntry {
        title_key: web_title_sort_key(&entry.title),
        author_text: preferred.author.clone(),
        authors,
        series,
        genres,
        updated: preferred.modified,
        library: preferred.library_index,
        entry,
    }
}

fn work_entries(
    catalog: &crate::books::catalog::Catalog,
    works: Vec<Vec<&crate::books::catalog::Book>>,
) -> Vec<OpdsEntry> {
    works
        .iter()
        .map(|editions| book_work_entry(catalog, editions).entry)
        .collect()
}

fn book_catalog_entries(catalog: &crate::books::catalog::Catalog) -> Vec<CatalogEntry> {
    catalog
        .works(catalog.books.iter())
        .iter()
        .map(|editions| book_work_entry(catalog, editions))
        .collect()
}

fn audiobook_title(item: &crate::audiobookshelf::catalog::Item) -> String {
    item.metadata
        .title
        .clone()
        .unwrap_or_else(|| item.title.clone())
}

fn audiobook_catalog_entry(
    source_index: usize,
    item: &crate::audiobookshelf::catalog::Item,
) -> CatalogEntry {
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
    let series = series_refs(item.metadata.series.iter().cloned());
    push_series_links(&mut links, &series);
    let genres = crate::harbinger::library_sort::genre_terms(
        item.metadata
            .genres
            .iter()
            .chain(item.metadata.tags.iter())
            .map(String::as_str),
    );
    let categories = entry_categories(&series, &genres);
    let summary = series_summary(&series);
    let author_text = if item.metadata.authors.is_empty() {
        Some(item.author.clone())
    } else {
        Some(item.metadata.authors.join(", "))
    }
    .filter(|author| !author.is_empty());
    let authors = author_names(author_text.as_deref());
    let language = if item.metadata.language.is_empty() {
        None
    } else {
        Some(item.metadata.language.clone())
    };
    let updated = u64::try_from(item.updated_ms / 1000).ok();
    let content = entry_content(&summary, Some(item.metadata.description.as_str()));
    let entry = OpdsEntry {
        id_key: mid,
        title: audiobook_title(item),
        updated,
        author: author_text.clone(),
        content,
        summary,
        categories,
        language,
        links,
    };
    CatalogEntry {
        title_key: web_title_sort_key(&entry.title),
        author_text,
        authors,
        series,
        genres,
        updated: updated.unwrap_or_default(),
        library: source_index,
        entry,
    }
}

fn audiobook_entry(source_index: usize, item: &crate::audiobookshelf::catalog::Item) -> OpdsEntry {
    audiobook_catalog_entry(source_index, item).entry
}

fn audiobook_catalog_entries(catalog: &crate::audiobookshelf::catalog::Catalog) -> Vec<CatalogEntry> {
    catalog
        .libraries
        .iter()
        .flat_map(|library| {
            library
                .items
                .iter()
                .map(move |item| audiobook_catalog_entry(library.source_index, item))
        })
        .collect()
}

/// Catalog entries across enabled ebook and audiobook libraries, from the
/// already-built catalogs; `scope` retains only the entries of one library
/// section. A warming catalog contributes nothing so the feed still answers
/// immediately (`@rules.harbinger.interactive_priority`).
async fn catalog_entries(state: &AppState, scope: Option<usize>) -> Vec<CatalogEntry> {
    let mut entries = Vec::new();
    if let Some(catalog) = crate::books::catalog::Catalog::cached_or_refresh(state).await {
        entries.extend(book_catalog_entries(&catalog));
    }
    if let Some(catalog) = crate::audiobookshelf::catalog::Catalog::cached_or_refresh(state).await {
        entries.extend(audiobook_catalog_entries(&catalog));
    }
    if let Some(section) = scope {
        entries.retain(|entry| entry.library == section);
        // Keep the entry's series sort link inside the scoped feed: browsing
        // one library must not jump to the global catalog. The prefix matches
        // catalog_href("series", …); an unmatched href degrades safely to the
        // global link.
        for entry in &mut entries {
            for link in &mut entry.entry.links {
                if link.rel == SERIES_SORT_REL {
                    if let Some(value) = link.href.strip_prefix("/opds/catalog?series=") {
                        link.href = format!("/opds/library/{section}/all?series={value}");
                    }
                }
            }
        }
    }
    entries
}

#[derive(serde::Deserialize, Default)]
pub(crate) struct CatalogQuery {
    #[serde(default)]
    pub(crate) author: Option<String>,
    #[serde(default)]
    pub(crate) series: Option<String>,
    #[serde(default)]
    pub(crate) genre: Option<String>,
    #[serde(default)]
    pub(crate) page: Option<usize>,
}

fn matching_series_index(entry: &CatalogEntry, filter: &str) -> Option<f64> {
    let needle = crate::harbinger::library_sort::series_base(filter).to_lowercase();
    entry
        .series
        .iter()
        .find(|series| series.base.to_lowercase() == needle)
        .and_then(|series| series.index)
}

/// The catalog feed core shared by the global and library-scoped catalog:
/// optional author, series, or genre filters (the targets of the taxonomy
/// links), series-ordered sorting when a series filter is present, and
/// pagination. `library_name` titles an unfiltered scoped feed after its
/// library; the global feed titles it "All Books".
async fn catalog_response(
    state: &AppState,
    scope: Option<usize>,
    library_name: Option<&str>,
    query: &CatalogQuery,
    base_href: &str,
) -> Response {
    let author = query
        .author
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let series = query
        .series
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let genre = query
        .genre
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let mut entries = catalog_entries(state, scope).await;
    entries.retain(|entry| {
        crate::harbinger::library_sort::author_filter_matches(entry.author_text.as_deref(), author)
            && crate::harbinger::library_sort::series_filter_matches(
                entry.series.iter().map(|series| series.base.as_str()),
                series,
            )
            && crate::harbinger::library_sort::genre_filter_matches(
                entry.genres.iter().map(String::as_str),
                genre,
            )
    });
    if let Some(series) = series {
        entries.sort_by(|left, right| {
            crate::harbinger::library_sort::compare_series(
                matching_series_index(left, series),
                matching_series_index(right, series),
            )
            .then_with(|| left.title_key.cmp(&right.title_key))
            .then_with(|| left.entry.id_key.cmp(&right.entry.id_key))
        });
    } else {
        sort_by_title(&mut entries);
    }
    let mut params = Vec::new();
    if let Some(author) = author {
        params.push(("author", author));
    }
    if let Some(series) = series {
        params.push(("series", series));
    }
    if let Some(genre) = genre {
        params.push(("genre", genre));
    }
    let title = match (author, series, genre) {
        (Some(author), None, None) => format!("Books by {author}"),
        (None, Some(series), None) => {
            format!("Series: {}", crate::harbinger::library_sort::series_base(series))
        }
        (None, None, Some(genre)) => format!("Genre: {genre}"),
        _ => match library_name {
            Some(name) => name.to_owned(),
            None => "All Books".to_owned(),
        },
    };
    let mut id_key = match scope {
        Some(section) => format!("library:{section}:all"),
        None => "catalog".to_owned(),
    };
    for (name, value) in &params {
        id_key.push(':');
        id_key.push_str(name);
        id_key.push('=');
        id_key.push_str(&normalized(value));
    }
    paged_feed_response(
        &title,
        &id_key,
        base_href,
        base_href,
        &params,
        query.page,
        entries.into_iter().map(|entry| entry.entry).collect(),
    )
}

/// `GET /opds/catalog` — the full ebook and audiobook catalog, optionally
/// filtered by author, series, or genre (the targets of the taxonomy links).
pub(crate) async fn catalog_feed(
    State(state): State<AppState>,
    Query(query): Query<CatalogQuery>,
) -> Response {
    catalog_response(&state, None, None, &query, "/opds/catalog").await
}

/// The taxonomy a navigation feed groups by: the counted values, the filter
/// parameter, and the feed titles and slugs.
#[derive(Clone, Copy)]
enum Taxonomy {
    Authors,
    Series,
    Genres,
}

impl Taxonomy {
    fn title(self) -> &'static str {
        match self {
            Taxonomy::Authors => "Authors",
            Taxonomy::Series => "Series",
            Taxonomy::Genres => "Genres",
        }
    }

    fn param(self) -> &'static str {
        match self {
            Taxonomy::Authors => "author",
            Taxonomy::Series => "series",
            Taxonomy::Genres => "genre",
        }
    }

    fn slug(self) -> &'static str {
        match self {
            Taxonomy::Authors => "authors",
            Taxonomy::Series => "series",
            Taxonomy::Genres => "genres",
        }
    }

    fn values(self, entry: &CatalogEntry) -> Vec<String> {
        match self {
            Taxonomy::Authors => entry.authors.clone(),
            Taxonomy::Series => entry
                .series
                .iter()
                .map(|series| series.base.clone())
                .collect(),
            Taxonomy::Genres => entry.genres.clone(),
        }
    }
}

/// The taxonomy navigation feed core shared by the global and library-scoped
/// authors, series, and genres feeds. A scoped feed counts only its library's
/// entries and its filter links stay inside the library.
async fn taxonomy_response(state: &AppState, scope: Option<usize>, taxonomy: Taxonomy) -> Response {
    let entries = catalog_entries(state, scope).await;
    let values = counted_values(&entries, |entry| taxonomy.values(entry));
    let (self_href, filter_base, start_href, id_key) = match scope {
        Some(section) => (
            format!("/opds/library/{section}/{}", taxonomy.slug()),
            format!("/opds/library/{section}/all"),
            format!("/opds/library/{section}"),
            format!("library:{section}:{}", taxonomy.slug()),
        ),
        None => (
            format!("/opds/{}", taxonomy.slug()),
            "/opds/catalog".to_owned(),
            "/opds".to_owned(),
            taxonomy.slug().to_owned(),
        ),
    };
    navigation_feed(
        taxonomy.title(),
        &id_key,
        &self_href,
        &filter_base,
        &start_href,
        values,
        taxonomy.param(),
    )
}

/// `GET /opds/authors` — navigation feed of catalog authors.
pub(crate) async fn authors_feed(State(state): State<AppState>) -> Response {
    taxonomy_response(&state, None, Taxonomy::Authors).await
}

/// `GET /opds/series` — navigation feed of series bases.
pub(crate) async fn series_feed(State(state): State<AppState>) -> Response {
    taxonomy_response(&state, None, Taxonomy::Series).await
}

/// `GET /opds/genres` — navigation feed of catalog genres.
pub(crate) async fn genres_feed(State(state): State<AppState>) -> Response {
    taxonomy_response(&state, None, Taxonomy::Genres).await
}

/// The recent-feed core shared by the global and library-scoped feeds.
async fn recent_response(
    state: &AppState,
    scope: Option<usize>,
    title: &str,
    id_key: &str,
    base_href: &str,
    start_href: &str,
    page: Option<usize>,
) -> Response {
    let mut entries = catalog_entries(state, scope).await;
    entries.sort_by(|left, right| {
        right
            .updated
            .cmp(&left.updated)
            .then_with(|| left.title_key.cmp(&right.title_key))
            .then_with(|| left.entry.id_key.cmp(&right.entry.id_key))
    });
    paged_feed_response(
        title,
        id_key,
        base_href,
        start_href,
        &[],
        page,
        entries.into_iter().map(|entry| entry.entry).collect(),
    )
}

/// `GET /opds/recent` — acquisition feed of recently changed items, newest
/// first.
pub(crate) async fn recent_feed(
    State(state): State<AppState>,
    Query(query): Query<PageQuery>,
) -> Response {
    recent_response(
        &state,
        None,
        "Recent Books",
        "recent",
        "/opds/recent",
        "/opds",
        query.page,
    )
    .await
}

/// The random-feed core shared by the global and library-scoped feeds: a
/// fresh bounded sample of unique entries.
async fn random_response(
    state: &AppState,
    scope: Option<usize>,
    title: &str,
    id_key: &str,
    self_href: &str,
    start_href: &str,
) -> Response {
    let mut entries = catalog_entries(state, scope).await;
    let count = entries.len().min(RANDOM_FEED_SIZE);
    for index in 0..count {
        let remaining = entries.len() - index;
        let offset = (OsRng.next_u64() % remaining as u64) as usize;
        entries.swap(index, index + offset);
    }
    entries.truncate(count);
    let page_entries = entries
        .into_iter()
        .map(|entry| entry.entry)
        .collect::<Vec<_>>();
    let body = feeds::render_feed(
        title,
        id_key,
        ACQUISITION_MIME,
        self_href,
        start_href,
        &[],
        &page_entries,
    );
    feed_response(body, ACQUISITION_MIME)
}

/// `GET /opds/random` — a fresh set of random picks across the whole catalog.
pub(crate) async fn random_feed(State(state): State<AppState>) -> Response {
    random_response(&state, None, "Random Books", "random", "/opds/random", "/opds").await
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