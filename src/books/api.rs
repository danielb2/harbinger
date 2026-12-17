use super::{
    catalog::{is_readable_format, preferred_edition, Book, Catalog},
    progress::{self, Bookmark, ReadingProgress},
    reader,
};
use crate::harbinger::{clean_relative_path, image_response, AppState, WebPath};
use axum::{
    body::Body,
    extract::{Path as AxumPath, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use std::path::Path;
use tokio_util::io::ReaderStream;

/// The book reader, the book overview, and the library grid are all
/// client-rendered now (`/api/web/read`, `/api/web/books`, `/api/web/library`),
/// so this HTML path has nothing left to serve: it answers 404 and the SPA JSON
/// views own these URLs (@rules.harbinger.spa). It stays a tombstone for the
/// `web_client` fallback chain, which the watch-page migration retires.
pub(crate) async fn books_web_client(
    _state: AppState,
    _query: WebPath,
    _user_id: String,
) -> Response {
    StatusCode::NOT_FOUND.into_response()
}


pub(crate) fn resolve_book(
    catalog: &Catalog,
    item_id: Option<&str>,
    library: Option<usize>,
    path: Option<&str>,
) -> Option<super::catalog::Book> {
    if let Some(item_id) = item_id.map(str::trim).filter(|id| !id.is_empty()) {
        if let Some(book) = catalog.find_id(item_id) {
            return Some(book.clone());
        }
    }
    let library = library?;
    let relative = clean_relative_path(path?)?;
    let rel_path = relative.to_string_lossy().replace('\\', "/");
    catalog.find(library, &rel_path).cloned()
}

fn progress_for_book(
    state: &AppState,
    user_id: &str,
    book: &super::catalog::Book,
) -> Option<ReadingProgress> {
    progress::get_progress(state, user_id, &book.key)
}

fn bookmarks_for_book(
    state: &AppState,
    user_id: &str,
    book: &super::catalog::Book,
) -> Vec<Bookmark> {
    progress::bookmarks(state, book, user_id)
}

fn delete_bookmark_for_book(
    state: &AppState,
    user_id: &str,
    book: &super::catalog::Book,
    bookmark_id: &str,
) -> Result<(), ()> {
    progress::delete_bookmark(state, book, user_id, bookmark_id)
}

fn map_progress<'a>(
    saved: &'a std::collections::HashMap<String, ReadingProgress>,
    book: &super::catalog::Book,
) -> Option<&'a ReadingProgress> {
    saved.get(&book.key)
}


pub(crate) fn search_cards(
    state: &AppState,
    catalog: &Catalog,
    user_id: &str,
    query: &str,
) -> String {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return String::new();
    }
    let progress = progress::progress_map(state, user_id);
    catalog
        .works(catalog.books.iter())
        .into_iter()
        .filter(|editions| {
            editions.iter().any(|book| {
                book.title.to_lowercase().contains(&needle)
                    || book
                        .author
                        .as_deref()
                        .is_some_and(|author| author.to_lowercase().contains(&needle))
            })
        })
        .map(|editions| {
            let book = display_edition(&editions);
            let reading = work_progress(&progress, &editions);
            book_card(state, book, reading.as_ref(), editions.len())
        })
        .collect()
}

/// JSON card for one book work (shared editions) — the client-side
/// counterpart of `book_card`, used by the /api/web/* data layer.
pub(crate) fn work_card_json(
    state: &AppState,
    progress: &std::collections::HashMap<String, ReadingProgress>,
    editions: &[&super::catalog::Book],
) -> serde_json::Value {
    let book = display_edition(editions);
    let reading = work_progress(progress, editions);
    let related = crate::harbinger::cross_reference::links_for(
        state,
        &crate::harbinger::cross_reference::book_identity(book),
    );
    let finished = reading.as_ref().is_some_and(|progress| progress.finished);
    let percent = reading.as_ref().map(|progress| progress.percent).unwrap_or(0.0);
    let details = if let Some(error) = &book.error {
        format!("{} · {error}", book.format)
    } else {
        let mut parts = Vec::new();
        if let Some(series) = book
            .series
            .as_deref()
            .filter(|series| !series.trim().is_empty())
        {
            parts.push(crate::harbinger::library_sort::series_label(series));
        }
        if editions.len() > 1 {
            parts.push(format!("{} editions", editions.len()));
        }
        parts.join(" · ")
    };
    serde_json::json!({
        "key": book.id,
        "kind": "book",
        "itemId": book.id,
        "library": book.library_index,
        "path": book.rel_path,
        "href": book.overview_href(),
        "title": book.title,
        "subtitle": book.author,
        "details": (!details.is_empty()).then_some(details),
        "cover": book.cover_url(),
        "progress": percent,
        "finished": finished,
        "watchScope": "ebook",
        "actions": {
            "info": true,
            "watched": true,
            "removeFromContinue": percent > 0.0 && !finished,
            "setCover": true,
            "match": "book",
            "metadata": null
        },
        "related": crate::harbinger::cross_reference::links_json(&related),
    })
}

/// JSON equivalent of `recent_cards`: recently added book works, newest first.
pub(crate) fn recent_works_json(
    state: &AppState,
    user_id: &str,
    limit: usize,
) -> Vec<serde_json::Value> {
    if limit == 0 {
        return Vec::new();
    }
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return Vec::new();
    };
    let show_flags = config
        .libraries
        .iter()
        .map(|library| {
            library.kind == "books" && library.enabled && library.show_recently_added
        })
        .collect::<Vec<_>>();
    if !show_flags.iter().any(|show| *show) {
        return Vec::new();
    }
    let Some(catalog) = Catalog::cached(state) else {
        return Vec::new();
    };
    let progress = progress::progress_map(state, user_id);
    let mut works = catalog
        .works(catalog.books.iter())
        .into_iter()
        .filter(|editions| {
            editions
                .iter()
                .any(|book| show_flags.get(book.library_index).copied().unwrap_or(false))
        })
        .collect::<Vec<_>>();
    works.sort_by(|left, right| {
        let left_newest = left.iter().map(|book| book.modified).max().unwrap_or(0);
        let right_newest = right.iter().map(|book| book.modified).max().unwrap_or(0);
        right_newest
            .cmp(&left_newest)
            .then_with(|| left[0].title.cmp(&right[0].title))
    });
    works
        .into_iter()
        .take(limit)
        .map(|editions| work_card_json(state, &progress, &editions))
        .collect()
}

/// JSON equivalent of `search_cards`: book works matching the query text.
pub(crate) fn search_works_json(
    state: &AppState,
    user_id: &str,
    query: &str,
    catalog: &Catalog,
) -> Vec<serde_json::Value> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }
    let progress = progress::progress_map(state, user_id);
    catalog
        .works(catalog.books.iter())
        .into_iter()
        .filter(|editions| {
            editions.iter().any(|book| {
                book.title.to_lowercase().contains(&needle)
                    || book
                        .author
                        .as_deref()
                        .is_some_and(|author| author.to_lowercase().contains(&needle))
            })
        })
        .map(|editions| work_card_json(state, &progress, &editions))
        .collect()
}

/// JSON payload for a book overview page (client-side renderer data).
pub(crate) fn book_overview_json(
    state: &AppState,
    catalog: &Catalog,
    user_id: &str,
    book: &super::catalog::Book,
) -> serde_json::Value {
    let mut editions = catalog.editions_of(book);
    editions.sort_by(|left, right| left.format.cmp(&right.format));
    let progress = progress::progress_map(state, user_id);
    let editions_ref: Vec<&super::catalog::Book> = editions.to_vec();
    let reading = work_progress(&progress, &editions_ref);
    let related = crate::harbinger::cross_reference::links_for(
        state,
        &crate::harbinger::cross_reference::book_identity(book),
    );
    let percent = reading.as_ref().map(|progress| progress.percent).unwrap_or(0.0);
    let finished = reading.as_ref().is_some_and(|progress| progress.finished);
    serde_json::json!({
        "id": book.id,
        "library": book.library_index,
        "libraryName": book.library_name,
        "relPath": book.rel_path,
        "title": book.title,
        "author": book.author,
        "series": book.series,
        "publisher": book.publisher,
        "publishedYear": book.published_year,
        "genres": book.genres,
        "tags": book.tags,
        "description": book.description,
        "descriptionHtml": book.description.as_deref().map(crate::harbinger::description_html),
        "isbn": book.isbn,
        "rating": book.rating,
        "ratingsCount": book.ratings_count,
        "format": book.format,
        "size": book.size,
        "error": book.error,
        // The opened overview's own cover is full-size; grid cards keep the
        // small thumbnail (@rules.harbinger.grid_artwork_small_avif).
        "cover": book.cover_url_full(),
        "chapters": book.chapters.len(),
        "progress": {
            "percent": percent,
            "finished": finished,
            "chapter": reading.as_ref().map(|progress| progress.chapter),
            "offset": reading.as_ref().map(|progress| progress.offset),
            "charOffset": reading.as_ref().map(|progress| progress.char_offset),
        },
        "href": book.href(None),
        "overviewHref": book.overview_href(),
        "downloadHref": book.download_href(),
        "matched": book.provider.clone().map(|provider| {
            let provider_name = provider_label(&provider);
            serde_json::json!({
                "provider": provider,
                "providerLabel": provider_name,
                "providerId": book.provider_id.clone(),
                "title": book.matched_title.clone().unwrap_or_else(|| book.title.clone()),
                "manual": book.manual_match,
                "coverKept": book.cover_kept,
            })
        }),
        "editions": editions
            .iter()
            .map(|edition| {
                serde_json::json!({
                    "format": edition.format,
                    "detail": format_detail(edition),
                    "size": edition.size,
                    "sizeLabel": format_size(edition.size),
                    "readable": edition.can_read(),
                    "error": edition.error,
                    "library": edition.library_index,
                    "libraryName": edition.library_name,
                    "relPath": edition.rel_path,
                    "downloadHref": edition.download_href(),
                    "href": edition.href(None),
                })
            })
            .collect::<Vec<_>>(),
        "related": crate::harbinger::cross_reference::links_json(&related),
    })
}

fn provider_label(provider: &str) -> &'static str {
    match provider {
        "google" => "Google Books",
        "openlibrary" => "Open Library",
        "itunes" => "iTunes",
        "audible" => "Audible",
        "fantlab" => "FantLab",
        _ => "Metadata provider",
    }
}

fn format_detail(edition: &super::catalog::Book) -> String {
    let count = edition.chapters.len();
    if edition.format.eq_ignore_ascii_case("PDF") || edition.format.eq_ignore_ascii_case("CBZ") {
        format!("{count} page{}", if count == 1 { "" } else { "s" })
    } else {
        format!("{count} chapters")
    }
}

fn format_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.0} KB", (bytes as f64 / 1024.0).max(1.0))
    }
}

pub(crate) use super::catalog::related_title;

pub(crate) fn related_author(left: Option<&str>, right: Option<&str>) -> bool {
    super::catalog::authors_compatible(left, right)
}

pub(crate) fn series_sequence(editions: &[&super::catalog::Book], series: &str) -> Option<f64> {
    editions
        .iter()
        .filter_map(|book| book.series.as_deref())
        .filter(|value| matches_filter(Some(value), Some(series)))
        .find_map(crate::harbinger::library_sort::series_index)
}

pub(crate) fn work_progress(
    progress: &std::collections::HashMap<String, ReadingProgress>,
    editions: &[&super::catalog::Book],
) -> Option<ReadingProgress> {
    let mut result: Option<ReadingProgress> = None;
    for edition in editions {
        let Some(saved) = map_progress(progress, edition) else {
            continue;
        };
        match result.as_mut() {
            Some(current) => {
                current.finished |= saved.finished;
                if saved.percent > current.percent {
                    current.chapter = saved.chapter;
                    current.char_offset = saved.char_offset;
                    current.offset = saved.offset;
                    current.percent = saved.percent;
                }
            }
            None => result = Some(saved.clone()),
        }
    }
    result
}

fn matches_filter(value: Option<&str>, filter: Option<&str>) -> bool {
    filter.is_none_or(|filter| {
        let filter = filter.trim().to_lowercase();
        filter.is_empty()
            || value.is_some_and(|value| {
                value.to_lowercase().contains(&filter)
                    || crate::harbinger::library_sort::series_base(value)
                        .to_lowercase()
                        .contains(&crate::harbinger::library_sort::series_base(&filter).to_lowercase())
            })
    })
}

fn book_matches_filters(
    book: &super::catalog::Book,
    author: Option<&str>,
    series: Option<&str>,
    genre: Option<&str>,
) -> bool {
    let author_ok = author.is_none_or(|author| {
        author.trim().is_empty()
            || super::catalog::authors_compatible(book.author.as_deref(), Some(author))
    });
    let series_ok = series.is_none_or(|series| {
        series.trim().is_empty()
            || book
                .series
                .as_deref()
                .is_some_and(|value| matches_filter(Some(value), Some(series)))
    });
    let genre_ok = genre.is_none_or(|genre| {
        let genre = genre.trim().to_lowercase();
        genre.is_empty()
            || book
                .genres
                .iter()
                .chain(book.tags.iter())
                .any(|tag| tag.to_lowercase().contains(&genre))
    });
    author_ok && series_ok && genre_ok
}

pub(crate) fn library_cards(
    catalog: &Catalog,
    state: &AppState,
    user_id: &str,
    library_index: usize,
    offset: usize,
    sort: crate::harbinger::library_sort::LibrarySort,
    author: Option<&str>,
    series: Option<&str>,
    genre: Option<&str>,
) -> (String, bool) {
    let mut works = catalog
        .works_for_library(library_index)
        .into_iter()
        .filter(|editions| {
            editions
                .iter()
                .any(|book| book_matches_filters(book, author, series, genre))
        })
        .collect::<Vec<_>>();
    let progress = progress::progress_map(state, user_id);
    crate::harbinger::library_sort::sort_series_grid(
        &mut works,
        series,
        sort,
        |editions, series| series_sequence(editions, series),
        |editions| {
            let book = preferred_edition(editions);
            let finished = work_progress(&progress, editions).is_some_and(|saved| saved.finished);
            crate::harbinger::library_sort::LibrarySortKey::new(
                &book.title,
                book.author.as_deref(),
                editions
                    .iter()
                    .map(|edition| edition.modified as i64)
                    .max()
                    .unwrap_or_default(),
                book.published_year.as_deref(),
                finished,
            )
        },
    );
    let (range, more) = crate::harbinger::library_page_bounds(works.len(), offset);
    let cards = works[range]
        .iter()
        .map(|editions| {
            let book = display_edition(editions);
            let reading = work_progress(&progress, editions);
            book_card(state, book, reading.as_ref(), editions.len())
        })
        .collect();
    (cards, more)
}

pub(crate) fn display_edition<'a>(
    editions: &[&'a super::catalog::Book],
) -> &'a super::catalog::Book {
    editions
        .iter()
        .copied()
        .find(|book| book.series.is_some() || book.description.is_some())
        .unwrap_or_else(|| preferred_edition(editions))
}

fn book_card(
    state: &AppState,
    book: &super::catalog::Book,
    reading: Option<&ReadingProgress>,
    edition_count: usize,
) -> String {
    let related = crate::harbinger::cross_reference::card_links(
        &crate::harbinger::cross_reference::links_for(
            state,
            &crate::harbinger::cross_reference::book_identity(book),
        ),
    );
    let finished = reading.as_ref().is_some_and(|progress| progress.finished);
    let percent = reading.as_ref().map(|progress| progress.percent).unwrap_or(0.0);
    let details = if let Some(error) = &book.error {
        format!("{} · {error}", book.format)
    } else {
        let mut parts = Vec::new();
        if let Some(series) = book
            .series
            .as_deref()
            .filter(|series| !series.trim().is_empty())
        {
            parts.push(crate::harbinger::library_sort::series_label(series));
        }
        if edition_count > 1 {
            parts.push(format!("{edition_count} editions"));
        }
        parts.join(" · ")
    };
    let details = (!details.is_empty()).then_some(details.as_str());
    let subtitle = book.author.as_deref();
    let cover = book.cover_url();
    let path = Path::new(&book.rel_path);
    crate::harbinger::media_card_with_options(
        None,
        &book.overview_href(),
        &book.title,
        subtitle,
        details,
        percent,
        finished.then_some(0),
        path,
        book.library_index,
        crate::harbinger::library_artwork_work_active(state, book.library_index),
        false,
        false,
        "ebook",
        false,
        cover.as_deref(),
        Some(&book.rel_path),
        false,
        Some(&book.id),
        &related,
        false,
    )
}






#[derive(Deserialize)]
pub(crate) struct BookProgressUpdate {
    #[serde(default)]
    item_id: Option<String>,
    #[serde(default)]
    library: Option<usize>,
    #[serde(default)]
    path: Option<String>,
    chapter: usize,
    #[serde(default)]
    char_offset: usize,
    #[serde(default)]
    offset: f64,
    #[serde(default)]
    percent: Option<f64>,
    finished: Option<bool>,
}

pub(crate) async fn save_book_progress(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(update): Json<BookProgressUpdate>,
) -> Response {
    if update.item_id.is_none()
        && update
            .path
            .as_deref()
            .and_then(clean_relative_path)
            .is_none()
    {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let catalog = Catalog::load_async(&state).await;
    let Some(book) = resolve_book(
        &catalog,
        update.item_id.as_deref(),
        update.library,
        update.path.as_deref(),
    ) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    // "Mark as unread" is a reset: a client that was at the last page still
    // reports that position, so discard it instead of saving 100% with
    // finished = false.
    let reset = update.finished == Some(false);
    let chapter = if reset {
        0
    } else {
        update.chapter.min(book.chapters.len().saturating_sub(1))
    };
    let char_offset = if reset { 0 } else { update.char_offset };
    let offset = if reset { 0.0 } else { update.offset.clamp(0.0, 1.0) };
    let percent = if reset {
        0.0
    } else if update.finished == Some(true) {
        1.0
    } else {
        update
            .percent
            .map(|percent| percent.clamp(0.0, 1.0))
            .unwrap_or_else(|| {
                ((chapter as f64 + offset) / book.chapters.len().max(1) as f64).clamp(0.0, 1.0)
            })
    };
    let user_id = progress::web_user_id(&state, &headers);
    let finished = update
        .finished
        .or_else(|| (percent >= 0.995).then_some(true));
    if progress::save_progress(
        &state,
        &book,
        &user_id,
        chapter,
        char_offset,
        offset,
        percent,
        finished,
    )
    .is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    StatusCode::NO_CONTENT.into_response()
}

#[derive(Deserialize)]
pub(crate) struct BookQuery {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    library: Option<usize>,
    #[serde(default)]
    path: Option<String>,
}

pub(crate) async fn list_bookmarks(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<BookQuery>,
) -> Response {
    if query.id.is_none()
        && query
            .path
            .as_deref()
            .and_then(clean_relative_path)
            .is_none()
    {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let catalog = Catalog::load_async(&state).await;
    let Some(book) = resolve_book(
        &catalog,
        query.id.as_deref(),
        query.library,
        query.path.as_deref(),
    ) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let user_id = progress::web_user_id(&state, &headers);
    // JSON, matching the create/delete responses and the reader metadata's
    // `bookmarks` field — the shared `bookmark_json` shape (@rules.dry). The
    // retired HTML list is gone; the client renders bookmarks from this JSON.
    let bookmarks = bookmarks_for_book(&state, &user_id, &book);
    Json(serde_json::json!({
        "bookmarks": bookmarks
            .iter()
            .map(|bookmark| bookmark_json(&book, bookmark))
            .collect::<Vec<_>>(),
    }))
    .into_response()
}

#[derive(Deserialize)]
pub(crate) struct BookmarkCreate {
    #[serde(default)]
    item_id: Option<String>,
    #[serde(default)]
    library: Option<usize>,
    #[serde(default)]
    path: Option<String>,
    chapter: usize,
    #[serde(default)]
    char_offset: usize,
    #[serde(default)]
    offset: f64,
    #[serde(default)]
    label: String,
}

pub(crate) async fn create_bookmark(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(update): Json<BookmarkCreate>,
) -> Response {
    if update.item_id.is_none()
        && update
            .path
            .as_deref()
            .and_then(clean_relative_path)
            .is_none()
    {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let catalog = Catalog::load_async(&state).await;
    let Some(book) = resolve_book(
        &catalog,
        update.item_id.as_deref(),
        update.library,
        update.path.as_deref(),
    ) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let chapter = update.chapter.min(book.chapters.len().saturating_sub(1));
    let label = if update.label.trim().is_empty() {
        book.chapters
            .get(chapter)
            .map(|chapter| chapter.title.clone())
            .unwrap_or_else(|| format!("Chapter {}", chapter + 1))
    } else {
        update.label.trim().to_owned()
    };
    let user_id = progress::web_user_id(&state, &headers);
    match progress::add_bookmark(
        &state,
        &book,
        &user_id,
        chapter,
        update.char_offset,
        update.offset,
        &label,
    ) {
        Some(id) => Json(serde_json::json!({ "id": id })).into_response(),
        None => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

#[derive(Deserialize)]
pub(crate) struct BookmarkDelete {
    #[serde(default)]
    item_id: Option<String>,
    #[serde(default)]
    library: Option<usize>,
    #[serde(default)]
    path: Option<String>,
    id: String,
}

pub(crate) async fn delete_bookmark(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(update): Json<BookmarkDelete>,
) -> Response {
    if update.item_id.is_none()
        && update
            .path
            .as_deref()
            .and_then(clean_relative_path)
            .is_none()
    {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let catalog = Catalog::load_async(&state).await;
    let Some(book) = resolve_book(
        &catalog,
        update.item_id.as_deref(),
        update.library,
        update.path.as_deref(),
    ) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let user_id = progress::web_user_id(&state, &headers);
    match delete_bookmark_for_book(&state, &user_id, &book, &update.id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(()) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// One bookmark as JSON — the single shape the reader metadata, the bookmark
/// list endpoint, and the client renderer all use (@rules.dry). The href is
/// the id-addressed reader locator for this bookmark.
fn bookmark_json(book: &super::catalog::Book, bookmark: &Bookmark) -> serde_json::Value {
    let chapter_title = book
        .chapters
        .get(bookmark.chapter)
        .map(|chapter| chapter.title.as_str())
        .unwrap_or("Chapter");
    let percent =
        (((bookmark.chapter as f64 + bookmark.offset) / book.chapters.len().max(1) as f64) * 100.0)
            .round();
    let label = if bookmark.label.is_empty() {
        chapter_title.to_owned()
    } else {
        bookmark.label.clone()
    };
    let href = if bookmark.char_offset > 0 {
        let mut href = book.href_char(Some(bookmark.chapter), Some(bookmark.char_offset));
        href.push_str(&format!("&at={:.4}", bookmark.offset));
        href
    } else {
        book.href_at(Some(bookmark.chapter), Some(bookmark.offset))
    };
    serde_json::json!({
        "id": bookmark.id,
        "chapter": bookmark.chapter,
        "charOffset": bookmark.char_offset,
        "offset": bookmark.offset,
        "label": label,
        "percent": percent,
        "href": href,
    })
}

/// `GET /api/web/read` — reader metadata for one book, addressed strictly by
/// its MID (@rules.harbinger.media_id_format). Harbinger is in alpha, so there
/// are no legacy `library`+`path` links to resolve. Returns the
/// table of contents, the resolved reading locator (an explicit `chapter`/
/// `at`/`char`/`last` in the URL wins over the saved position), bookmarks,
/// and the download/overview links. A cold book catalog answers a preparing
/// payload instead of blocking the request
/// (@rules.harbinger.interactive_priority); the client retries.
pub(crate) async fn reader_metadata(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<WebPath>,
) -> Response {
    let Some(catalog) = Catalog::cached_or_refresh(&state).await else {
        return Json(serde_json::json!({ "preparing": true })).into_response();
    };
    // Strictly MID-only: an item is addressed by its id. No legacy
    // `library`+`path` resolution — Harbinger is in alpha.
    let Some(id) = query.id.as_deref().map(str::trim).filter(|id| !id.is_empty()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(book) = catalog.find_id(id).cloned() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let user_id = progress::web_user_id(&state, &headers);
    let saved = progress_for_book(&state, &user_id, &book).unwrap_or_default();
    let chapter_count = book.chapters.len();
    let requested_chapter = query.chapter;
    let chapter = requested_chapter.unwrap_or(saved.chapter);
    let chapter = if chapter_count == 0 {
        0
    } else {
        chapter.min(chapter_count - 1)
    };
    let restore_offset = query
        .at
        .or_else(|| {
            (requested_chapter.is_none() || requested_chapter == Some(saved.chapter))
                .then_some(saved.offset)
        })
        .unwrap_or(0.0)
        .clamp(0.0, 1.0);
    let restore_char = query
        .char_offset
        .or_else(|| {
            (requested_chapter.is_none() || requested_chapter == Some(saved.chapter))
                .then_some(saved.char_offset)
        })
        .unwrap_or(0);
    let percent =
        ((chapter as f64 + restore_offset) / chapter_count.max(1) as f64).clamp(0.0, 1.0);
    let bookmarks = bookmarks_for_book(&state, &user_id, &book);
    Json(serde_json::json!({
        "id": book.id,
        "library": book.library_index,
        "libraryName": book.library_name,
        "title": book.title,
        "author": book.author,
        "format": book.format,
        "readable": is_readable_format(&book.format) && book.error.is_none(),
        "error": book.error,
        "cover": book.cover_url_full(),
        "chapters": book.chapters.iter().enumerate().map(|(index, chapter)| {
            serde_json::json!({
                "index": index,
                "title": chapter.title,
                "href": book.href(Some(index)),
            })
        }).collect::<Vec<_>>(),
        "chapterCount": chapter_count,
        "locator": {
            "chapter": chapter,
            "offset": restore_offset,
            "charOffset": restore_char,
            "percent": percent,
            "finished": saved.finished,
            "openLast": query.last.unwrap_or(false),
        },
        "bookmarks": bookmarks.iter().map(|bookmark| bookmark_json(&book, bookmark)).collect::<Vec<_>>(),
        "prevChapterHref": (chapter > 0).then(|| book.href(Some(chapter - 1))),
        "nextChapterHref": (chapter + 1 < chapter_count).then(|| book.href(Some(chapter + 1))),
        "overviewHref": book.overview_href(),
        "downloadHref": book.download_href(),
        "href": book.href(None),
    }))
    .into_response()
}

/// `GET /api/web/read/:library/:item/chapter/:index` — one reader chapter as
/// sanitized HTML. `:library` may be `auto` (the book id alone identifies the
/// item), matching the overview route. Only the requested chapter is rendered;
/// the existing extraction + sanitizer is reused (@rules.dry). A cold catalog
/// answers a preparing payload (@rules.harbinger.interactive_priority).
pub(crate) async fn reader_chapter(
    State(state): State<AppState>,
    AxumPath((library, item, index)): AxumPath<(String, String, usize)>,
) -> Response {
    let Some(catalog) = Catalog::cached_or_refresh(&state).await else {
        return Json(serde_json::json!({ "preparing": true })).into_response();
    };
    let Some(book) = catalog.find_id(&item).cloned() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if let Ok(library) = library.parse::<usize>() {
        if book.library_index != library {
            return StatusCode::NOT_FOUND.into_response();
        }
    }
    if !is_readable_format(&book.format) {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            format!(
                "This {} is not supported yet. EPUB, PDF, MOBI/AZW/AZW3, CBZ, and FB2 are supported.",
                book.format
            ),
        )
            .into_response();
    }
    let asset_base = format!("/web/book-asset/{}", book.id);
    let render_book = book.clone();
    match tokio::task::spawn_blocking(move || {
        reader::render_chapter(&render_book, index, &asset_base)
    })
    .await
    {
        Ok(Ok((html, count))) => Json(serde_json::json!({
            "html": html,
            "chapterCount": count,
            "chapter": index.min(count.saturating_sub(1)),
        }))
        .into_response(),
        Ok(Err(error)) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("This {} could not be read: {error}", book.format),
        )
            .into_response(),
        Err(error) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("The book reader stopped unexpectedly: {error}"),
        )
            .into_response(),
    }
}

/// The original file content type for an ebook edition, by extension. Shared
/// by the web download, the OPDS acquisition route, and the feed links.
pub(crate) fn ebook_content_type(path: &std::path::Path) -> &'static str {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "epub" => "application/epub+zip",
        "pdf" => "application/pdf",
        "cbz" => "application/vnd.comicbook+zip",
        "cbr" => "application/vnd.comicbook-rar",
        "mobi" => "application/x-mobipocket-ebook",
        "azw" | "azw3" => "application/vnd.amazon.ebook",
        "fb2" => "application/x-fictionbook+xml",
        _ => "application/octet-stream",
    }
}

/// Stream one ebook edition's original file as an attachment. Shared by the
/// web download route and the OPDS acquisition route; the library kind and
/// configured-folder checks keep it to files the server actually indexes.
pub(crate) async fn serve_book_file(state: &AppState, book: &Book) -> Response {
    let library = state
        .config
        .lock()
        .ok()
        .and_then(|config| config.libraries.get(book.library_index).cloned());
    let Some(library) = library.filter(|library| library.kind == "books") else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let path = book.path.clone();
    if !library
        .folders
        .iter()
        .any(|root| book.path.starts_with(root))
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Ok(metadata) = tokio::fs::metadata(&path).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(file) = tokio::fs::File::open(&path).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let filename = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("book")
        .replace('"', "");
    let disposition =
        header::HeaderValue::from_str(&format!("attachment; filename=\"{filename}\""))
            .unwrap_or_else(|_| header::HeaderValue::from_static("attachment"));
    (
        [
            (
                header::CONTENT_TYPE,
                header::HeaderValue::from_static(ebook_content_type(&path)),
            ),
            (header::CONTENT_DISPOSITION, disposition),
            (
                header::CONTENT_LENGTH,
                header::HeaderValue::from_str(&metadata.len().to_string())
                    .unwrap_or_else(|_| header::HeaderValue::from_static("0")),
            ),
            (
                header::CACHE_CONTROL,
                header::HeaderValue::from_static("private, no-store"),
            ),
        ],
        Body::from_stream(ReaderStream::new(file)),
    )
        .into_response()
}

pub(crate) async fn download_book(
    State(state): State<AppState>,
    Query(query): Query<BookQuery>,
) -> Response {
    if query.id.is_none()
        && query
            .path
            .as_deref()
            .and_then(clean_relative_path)
            .is_none()
    {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let catalog = Catalog::load_async(&state).await;
    let Some(book) = resolve_book(
        &catalog,
        query.id.as_deref(),
        query.library,
        query.path.as_deref(),
    ) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    serve_book_file(&state, &book).await
}


pub(crate) async fn reader_font(
    State(state): State<AppState>,
    AxumPath(file): AxumPath<String>,
) -> Response {
    if file.is_empty()
        || file.contains('/')
        || file.contains('\\')
        || file.contains("..")
        || !file.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
        })
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    let directory = state
        .config_path
        .parent()
        .map(|path| path.join("fonts"))
        .unwrap_or_else(|| Path::new("fonts").to_path_buf());
    let path = directory.join(&file);
    let Ok(bytes) = tokio::fs::read(&path).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let content_type = match path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        _ => "application/octet-stream",
    };
    (
        [
            (
                header::CONTENT_TYPE,
                header::HeaderValue::from_static(content_type),
            ),
            (
                header::CACHE_CONTROL,
                header::HeaderValue::from_static("private, max-age=86400"),
            ),
        ],
        bytes,
    )
        .into_response()
}

/// Serve a book's stored cover bytes. Shared by the uniform artwork route
/// (`/api/artwork/media/<mid>/cover`). `full` is set by an opened item's own
/// surface; grid surfaces get the small AVIF while it is ready, with
/// generation scheduled in the background and never blocking the request
/// (`@rules.harbinger.grid_artwork_small_avif`). The thumbnail always lives in
/// the book's managed sidecar directory — even for a read-only folder cover in
/// a media folder that config mode must never write beside
/// (`@rules.harbinger.config_storage_read_only`).
pub(crate) async fn book_cover_response(
    state: &crate::harbinger::AppState,
    book: &super::catalog::Book,
    versioned: bool,
    full: bool,
) -> Response {
    let Some(path) = book.cover_path.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let cache_seconds = if versioned { 31_536_000 } else { 86_400 };
    let sidecar = super::metadata::sidecar_dir(state, book);
    let thumb_path = sidecar.join("thumbnail").join("cover.avif");
    let mut thumb_pending = false;
    if !full {
        if let Some(bytes) =
            crate::harbinger::cover_thumb::cached_cover_thumb_at(path, &thumb_path).await
        {
            return image_response("image/avif", bytes, cache_seconds);
        }
        // The thumbnail is pending at this same URL: the full-cover fallback
        // must not be pinned — a long or immutable cache would keep showing
        // the full cover long after the AVIF lands. Cap the fallback so the
        // next load picks up the thumbnail.
        thumb_pending = true;
    }
    let Ok(bytes) = tokio::fs::read(path).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let content_type = match path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    };
    let served_cache = if thumb_pending {
        cache_seconds.min(300)
    } else {
        cache_seconds
    };
    image_response(content_type, bytes, served_cache)
}

pub(crate) async fn book_asset(
    State(state): State<AppState>,
    AxumPath((id, asset)): AxumPath<(String, String)>,
) -> Response {
    let catalog = Catalog::load_async(&state).await;
    let Some(book) = catalog.find_id(&id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let asset_book = book.clone();
    let asset_name = asset.clone();
    let Some((bytes, content_type)) =
        tokio::task::spawn_blocking(move || reader::read_asset(&asset_book, &asset_name))
            .await
            .ok()
            .flatten()
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    (
        [
            (
                header::CONTENT_TYPE,
                header::HeaderValue::from_static(content_type),
            ),
            (
                header::CACHE_CONTROL,
                header::HeaderValue::from_static("private, max-age=3600"),
            ),
        ],
        Body::from(bytes),
    )
        .into_response()
}

pub(crate) fn routes() -> axum::Router<AppState> {
    use axum::routing::{get, post};
    axum::Router::new()
        .route("/web/book-download", get(download_book))
        .route("/web/reader-font/:file", get(reader_font))
        .route("/web/book-asset/:id/*asset", get(book_asset))
        .route("/web/book-progress", post(save_book_progress))
        .route(
            "/web/book-bookmarks",
            get(list_bookmarks).post(create_bookmark),
        )
        .route("/web/book-bookmarks/delete", post(delete_bookmark))
}



