use super::{
    catalog::{book_key, Catalog},
    progress::{self, Bookmark, ReadingProgress},
    reader,
};
use crate::harbinger::{clean_relative_path, html, image_response, AppState, WebPath};
use axum::{
    body::Body,
    extract::{Path as AxumPath, Query, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use std::path::Path;

pub(crate) async fn books_web_client(state: AppState, query: WebPath, user_id: String) -> Response {
    let Some(library_index) = query.library else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let library = state
        .config
        .lock()
        .ok()
        .and_then(|config| config.libraries.get(library_index).cloned());
    let Some(library) = library.filter(|library| library.kind == "books") else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let catalog = Catalog::load_async(&state).await;
    let relative = query.path.as_deref().and_then(clean_relative_path);
    if let Some(relative) = relative.as_ref() {
        let exists = library
            .folders
            .iter()
            .any(|root| root.join(relative).is_file());
        if is_epub(relative) {
            return reader_response(
                &state,
                &catalog,
                &user_id,
                library_index,
                &library.name,
                relative,
                query.chapter,
                query.at,
                query.char_offset,
                query.last,
            )
            .await;
        }
        if exists {
            return (
                StatusCode::UNPROCESSABLE_ENTITY,
                "This ebook format is not supported yet. EPUB is the supported format.",
            )
                .into_response();
        }
    }
    let prefix = relative
        .as_ref()
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default();
    library_response(
        &state,
        &catalog,
        &user_id,
        library_index,
        &library.name,
        &prefix,
    )
}

fn is_epub(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("epub"))
}

fn library_response(
    state: &AppState,
    catalog: &Catalog,
    user_id: &str,
    library_index: usize,
    library_name: &str,
    prefix: &str,
) -> Response {
    let progress = progress::progress_map(state, user_id);
    let mut cards = String::new();
    let mut count = 0usize;
    for book in catalog.for_library(library_index) {
        if !prefix.is_empty() && !book.rel_path.starts_with(prefix) {
            continue;
        }
        count += 1;
        let reading = progress.get(&book.key);
        cards.push_str(&book_card(book, reading));
    }
    if cards.is_empty() {
        cards = r#"<p class="note empty-state" role="status">No EPUB books found in this library yet. Add EPUB files to its folders and scan.</p>"#.to_owned();
    }
    let body = format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><link rel="icon" href="/favicon.ico" sizes="any"><title>{name} · harbinger</title><style>{style}</style></head><body><main class="books-page"><header class="books-header"><a data-spa-link href="/">← Home</a><h1>{name}</h1><p>{count} book{plural}</p></header><div class="books-grid">{cards}</div></main>{actions}{spa}</body></html>"#,
        name = html(library_name),
        style = books_style(),
        count = count,
        plural = if count == 1 { "" } else { "s" },
        cards = cards,
        spa = crate::harbinger::spa_navigation_script(),
        actions = format!(
            "{}{}",
            crate::harbinger::media_card_action_script(),
            crate::harbinger::fix_match_dialog_markup()
        ),
    );
    Html(body).into_response()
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
        .books
        .iter()
        .filter(|book| {
            book.title.to_lowercase().contains(&needle)
                || book
                    .author
                    .as_deref()
                    .is_some_and(|author| author.to_lowercase().contains(&needle))
        })
        .map(|book| book_card(book, progress.get(&book.key)))
        .collect()
}

pub(crate) fn recent_cards(state: &AppState, user_id: &str, limit: usize) -> String {
    if limit == 0 {
        return String::new();
    }
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return String::new();
    };
    let show_flags = config
        .libraries
        .iter()
        .map(|library| library.kind == "books" && library.show_recently_added)
        .collect::<Vec<_>>();
    if !show_flags.iter().any(|show| *show) {
        return String::new();
    }
    let Some(catalog) = Catalog::cached(state) else {
        return String::new();
    };
    let progress = progress::progress_map(state, user_id);
    let mut books = catalog
        .books
        .iter()
        .filter(|book| show_flags.get(book.library_index).copied().unwrap_or(false))
        .collect::<Vec<_>>();
    books.sort_by(|left, right| {
        right
            .modified
            .cmp(&left.modified)
            .then_with(|| left.title.cmp(&right.title))
    });
    books
        .into_iter()
        .take(limit)
        .map(|book| book_card(book, progress.get(&book.key)))
        .collect()
}

fn book_card(book: &super::catalog::Book, reading: Option<&ReadingProgress>) -> String {
    let finished = reading.is_some_and(|progress| progress.finished);
    let percent = reading.map(|progress| progress.percent).unwrap_or(0.0);
    let details = if let Some(error) = &book.error {
        format!("{} · {error}", book.format)
    } else {
        format!("{} · {} chapters", book.format, book.chapters.len())
    };
    let subtitle = book.author.as_deref();
    let cover = book.cover_url();
    let path = Path::new(&book.rel_path);
    crate::harbinger::media_card_with_options(
        None,
        &book.href(None),
        &book.title,
        subtitle,
        Some(&details),
        percent,
        finished.then_some(0),
        path,
        book.library_index,
        false,
        false,
        "book",
        false,
        cover.as_deref(),
        Some(&book.rel_path),
        false,
    )
}

async fn reader_response(
    state: &AppState,
    catalog: &Catalog,
    user_id: &str,
    library_index: usize,
    library_name: &str,
    relative: &Path,
    requested_chapter: Option<usize>,
    requested_offset: Option<f64>,
    requested_char: Option<usize>,
    open_last: Option<bool>,
) -> Response {
    let rel_path = relative.to_string_lossy().replace('\\', "/");
    let Some(book) = catalog.find(library_index, &rel_path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if let Some(error) = &book.error {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("This EPUB could not be opened: {error}"),
        )
            .into_response();
    }
    let key = book_key(library_index, &rel_path);
    let saved = progress::get_progress(state, user_id, &key).unwrap_or_default();
    let chapter = requested_chapter.unwrap_or(saved.chapter);
    let restore_offset = requested_offset
        .or_else(|| {
            (requested_chapter.is_none() || requested_chapter == Some(saved.chapter))
                .then_some(saved.offset)
        })
        .unwrap_or(0.0)
        .clamp(0.0, 1.0);
    let restore_char = requested_char
        .or_else(|| {
            (requested_chapter.is_none() || requested_chapter == Some(saved.chapter))
                .then_some(saved.char_offset)
        })
        .unwrap_or(0);
    let asset_base = format!("/web/book-asset/{}", book.id);
    let (chapter_html, chapter_count) = {
        let render_book = book.clone();
        let render_base = asset_base.clone();
        let render_chapter = chapter;
        match tokio::task::spawn_blocking(move || {
            reader::render_chapter(&render_book, render_chapter, &render_base)
        })
        .await
        {
            Ok(Ok(result)) => result,
            Ok(Err(error)) => {
                return (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    format!("This EPUB could not be read: {error}"),
                )
                    .into_response()
            }
            Err(error) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    format!("The book reader stopped unexpectedly: {error}"),
                )
                    .into_response()
            }
        }
    };
    let chapter = chapter.min(chapter_count.saturating_sub(1));
    let chapter_title = book
        .chapters
        .get(chapter)
        .map(|chapter| chapter.title.clone())
        .unwrap_or_else(|| format!("Chapter {}", chapter + 1));
    let percent = ((chapter as f64 + restore_offset) / chapter_count.max(1) as f64).clamp(0.0, 1.0);
    let bookmarks = progress::bookmarks(state, user_id, &key);
    let bookmarks_markup = bookmarks_list(book, &bookmarks);
    let chapter_options = chapter_options(book, chapter);
    let previous_chapter = (chapter > 0).then(|| book.href(Some(chapter - 1)));
    let next_chapter = (chapter + 1 < chapter_count).then(|| book.href(Some(chapter + 1)));
    let previous = format!(
        r#"<button type="button" class="reader-arrow reader-arrow-left" data-reader-prev aria-label="Previous page" title="Previous page"{}>‹</button>"#,
        if previous_chapter.is_some() {
            ""
        } else {
            " disabled"
        }
    );
    let next = format!(
        r#"<button type="button" class="reader-arrow reader-arrow-right" data-reader-next aria-label="Next page" title="Next page"{}>›</button>"#,
        if next_chapter.is_some() {
            ""
        } else {
            " disabled"
        }
    );
    let read_action = if saved.finished {
        "Mark as unread"
    } else {
        "Mark as read"
    };
    let byline = format!(
        "{}{}{} · {:.0}%",
        html(book.author.as_deref().unwrap_or("")),
        if book.author.is_some() { " · " } else { "" },
        html(&chapter_title),
        percent * 100.0
    );
    let body = format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><link rel="icon" href="/favicon.ico" sizes="any"><title>{title} · {name} · harbinger</title><style>{style}</style></head><body class="reader-body"><main class="reader-page" id="book-reader" data-library="{library}" data-path="{path}" data-chapter="{chapter}" data-chapters="{chapters}" data-chapter-title="{chapter_title}" data-offset="{offset}" data-char-offset="{char_offset}" data-open-last="{open_last}" data-finished="{finished}" data-prev-chapter="{prev_chapter}" data-next-chapter="{next_chapter}"><header class="reader-bar"><div class="reader-bar-info"><a class="reader-back" data-spa-link href="/?library={library}" aria-label="Back to library" title="Back to library">←</a><div class="reader-heading"><strong>{title}</strong><span>{byline}</span></div></div><div class="reader-controls"><span class="reader-page-label" data-page-label>1 / 1</span><label class="reader-chapter-select"><span class="sr-only">Chapter</span><select data-book-chapter aria-label="Choose chapter">{chapter_options}</select></label><div class="reader-font" role="group" aria-label="Text size"><button type="button" data-book-font-smaller aria-label="Decrease text size" title="Decrease text size">A−</button><button type="button" data-book-font-larger aria-label="Increase text size" title="Increase text size">A+</button></div><button type="button" data-book-bookmark-add aria-label="Bookmark this place" title="Bookmark this place">Bookmark</button><button type="button" data-book-read-toggle>{read_action}</button></div></header><div class="reader-meter" role="progressbar" aria-label="Reading progress" aria-valuemin="0" aria-valuemax="100" aria-valuenow="{percent_int}"><span style="width:{percent_meter:.2}%"></span></div>{previous}<div class="reader-viewport" data-reader-viewport><article class="book-content" data-reader-content>{content}</article></div>{next}<details class="reader-bookmarks"><summary>Bookmarks ({bookmark_count})</summary>{bookmarks_markup}</details><script>{script}</script>{spa}</main></body></html>"#,
        title = html(&book.title),
        name = html(library_name),
        style = reader_style(),
        library = library_index,
        path = html(&book.rel_path),
        chapter = chapter,
        chapters = chapter_count,
        chapter_title = html(&chapter_title),
        offset = restore_offset,
        char_offset = restore_char,
        open_last = if open_last.unwrap_or(false) { "1" } else { "0" },
        finished = if saved.finished { "1" } else { "0" },
        prev_chapter = html(previous_chapter.as_deref().unwrap_or("")),
        next_chapter = html(next_chapter.as_deref().unwrap_or("")),
        byline = byline,
        percent_int = (percent * 100.0).round() as i64,
        percent_meter = percent * 100.0,
        read_action = read_action,
        chapter_options = chapter_options,
        previous = previous,
        next = next,
        content = chapter_html,
        bookmark_count = bookmarks.len(),
        bookmarks_markup = bookmarks_markup,
        script = reader_script(),
        spa = crate::harbinger::spa_navigation_script(),
    );
    Html(body).into_response()
}

fn chapter_options(book: &super::catalog::Book, current: usize) -> String {
    book.chapters
        .iter()
        .enumerate()
        .map(|(index, chapter)| {
            format!(
                r#"<option value="{}"{}>{}. {}</option>"#,
                html(&book.href(Some(index))),
                if index == current { " selected" } else { "" },
                index + 1,
                html(&chapter.title)
            )
        })
        .collect()
}

fn bookmarks_list(book: &super::catalog::Book, bookmarks: &[Bookmark]) -> String {
    if bookmarks.is_empty() {
        return r#"<p class="note">No bookmarks yet. Use Bookmark to save your place.</p>"#
            .to_owned();
    }
    let items = bookmarks
        .iter()
        .map(|bookmark| {
            let chapter = book
                .chapters
                .get(bookmark.chapter)
                .map(|chapter| chapter.title.as_str())
                .unwrap_or("Chapter");
            let percent = (((bookmark.chapter as f64 + bookmark.offset)
                / book.chapters.len().max(1) as f64)
                * 100.0)
                .round();
            let label = if bookmark.label.is_empty() {
                chapter.to_owned()
            } else {
                bookmark.label.clone()
            };
            format!(
                r#"<li><a data-spa-link href="{}">{} · {:.0}%</a> <button type="button" class="button-quiet" data-book-bookmark-delete="{}" aria-label="Delete bookmark" title="Delete bookmark">✕</button></li>"#,
                html(&if bookmark.char_offset > 0 {
                    book.href_char(Some(bookmark.chapter), Some(bookmark.char_offset))
                } else {
                    book.href_at(Some(bookmark.chapter), Some(bookmark.offset))
                }),
                html(&label),
                percent,
                html(&bookmark.id)
            )
        })
        .collect::<String>();
    format!(r#"<ul class="bookmark-list">{items}</ul>"#)
}

#[derive(Deserialize)]
pub(crate) struct BookProgressUpdate {
    library: usize,
    path: String,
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
    let Some(relative) = clean_relative_path(&update.path) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let rel_path = relative.to_string_lossy().replace('\\', "/");
    let catalog = Catalog::load_async(&state).await;
    let Some(book) = catalog.find(update.library, &rel_path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let chapter = update.chapter.min(book.chapters.len().saturating_sub(1));
    let offset = update.offset.clamp(0.0, 1.0);
    let percent = if update.finished == Some(true) {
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
    let key = book_key(update.library, &rel_path);
    let finished = update
        .finished
        .or_else(|| (percent >= 0.995).then_some(true));
    if progress::save_progress(
        &state,
        &user_id,
        &key,
        chapter,
        update.char_offset,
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
    library: usize,
    path: String,
}

pub(crate) async fn list_bookmarks(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<BookQuery>,
) -> Response {
    let Some(relative) = clean_relative_path(&query.path) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let rel_path = relative.to_string_lossy().replace('\\', "/");
    let catalog = Catalog::load_async(&state).await;
    let Some(book) = catalog.find(query.library, &rel_path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let user_id = progress::web_user_id(&state, &headers);
    let key = book_key(query.library, &rel_path);
    Html(bookmarks_list(
        book,
        &progress::bookmarks(&state, &user_id, &key),
    ))
    .into_response()
}

#[derive(Deserialize)]
pub(crate) struct BookmarkCreate {
    library: usize,
    path: String,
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
    let Some(relative) = clean_relative_path(&update.path) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let rel_path = relative.to_string_lossy().replace('\\', "/");
    let catalog = Catalog::load_async(&state).await;
    let Some(book) = catalog.find(update.library, &rel_path) else {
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
    let key = book_key(update.library, &rel_path);
    match progress::add_bookmark(
        &state,
        &user_id,
        &key,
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
    library: usize,
    path: String,
    id: String,
}

pub(crate) async fn delete_bookmark(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(update): Json<BookmarkDelete>,
) -> Response {
    let Some(relative) = clean_relative_path(&update.path) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let rel_path = relative.to_string_lossy().replace('\\', "/");
    let user_id = progress::web_user_id(&state, &headers);
    let key = book_key(update.library, &rel_path);
    match progress::delete_bookmark(&state, &user_id, &key, &update.id) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(()) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

pub(crate) async fn book_cover(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let catalog = Catalog::load_async(&state).await;
    let Some(book) = catalog.find_id(&id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(path) = book.cover_path.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };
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
    image_response(content_type, bytes, 86_400)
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
        .route("/web/book-cover/:id", get(book_cover))
        .route("/web/book-asset/:id/*asset", get(book_asset))
        .route("/web/book-progress", post(save_book_progress))
        .route(
            "/web/book-bookmarks",
            get(list_bookmarks).post(create_bookmark),
        )
        .route("/web/book-bookmarks/delete", post(delete_bookmark))
}

pub(crate) fn books_style() -> &'static str {
    r#"body{margin:0;background:#0b1020;color:#f9fafb;font:16px system-ui,sans-serif}.books-page{max-width:1180px;margin:0 auto;padding:1.5rem 1rem 4rem}.books-header a{color:#93c5fd;text-decoration:none}.books-header h1{margin:.6rem 0 .2rem;font-size:1.7rem}.books-header p{margin:0;color:#9ca3af}.books-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(9rem,1fr));gap:.9rem;margin-top:1.4rem}.media-card{position:relative;display:block;border-radius:.6rem;background:rgba(31,41,55,.3);padding:.7rem;color:inherit;text-decoration:none}.media-card-artwork{position:relative}.media-card-cover{display:block;width:100%;aspect-ratio:1/2}.media-card-book .media-card-cover{aspect-ratio:1/1}.media-card-cover img{display:block;width:100%;height:100%;border-radius:.35rem;object-fit:cover;background:#111827}.media-cover-placeholder{display:grid;place-items:center;width:100%;height:100%;border-radius:.35rem;background:linear-gradient(135deg,#1e3a8a,#312e81);font-size:.8rem;line-height:1.25;text-align:center;padding:.5rem}.media-card-info{display:grid;gap:.15rem;padding-top:.55rem;color:inherit;text-decoration:none}.media-card-title{overflow:hidden;white-space:nowrap;text-overflow:ellipsis;font-weight:600}.media-card-subtitle,.media-card-details{overflow:hidden;white-space:nowrap;text-overflow:ellipsis;color:#9ca3af;font-size:.78rem}.media-card-menu{position:absolute;right:.8rem;top:.8rem}.media-card-menu summary{list-style:none;cursor:pointer;padding:.2rem .35rem;border-radius:.3rem;background:rgba(17,24,39,.82);color:#e5e7eb}.media-card-menu-items{position:absolute;right:0;z-index:5;display:none;min-width:10rem;padding:.35rem;border:1px solid #374151;border-radius:.45rem;background:#111827}.media-card-menu[open] .media-card-menu-items{display:grid}.media-card-menu-items button{text-align:left;padding:.4rem .5rem;border:0;border-radius:.3rem;background:none;color:#e5e7eb;cursor:pointer}.media-card-menu-items button:hover{background:#1f2937}.media-card-unwatched{position:absolute;right:0;top:0;z-index:2;padding:.2rem .4rem;border-radius:0 0 0 .35rem;background:rgba(17,24,39,.8);font-size:.85rem;font-weight:700}.empty-state{grid-column:1/-1;color:#9ca3af}"#
}

fn reader_style() -> &'static str {
    r#":root{color-scheme:dark}html,body.reader-body{height:100%}body.reader-body{margin:0;overflow:hidden;background:#0b1020;color:#e5e7eb;font:16px system-ui,sans-serif}.reader-page{height:100vh;display:flex;flex-direction:column;overflow:hidden;background:radial-gradient(ellipse at 50% -20%,#1b3151 0,transparent 42rem),#0b1020}.reader-bar{flex:0 0 auto;position:relative;z-index:30;display:flex;align-items:center;justify-content:space-between;gap:.8rem;flex-wrap:wrap;padding:.55rem .8rem;border-bottom:1px solid #263244;background:rgba(11,16,32,.94)}.reader-bar-info{display:flex;align-items:center;gap:.7rem;min-width:0}.reader-back{display:grid;place-items:center;width:2.2rem;height:2.2rem;border:1px solid #374151;border-radius:.5rem;color:#e5e7eb;text-decoration:none;font-size:1.2rem;flex:0 0 auto}.reader-back:hover{background:#1f2937}.reader-heading{display:grid;min-width:0}.reader-heading strong{overflow:hidden;text-overflow:ellipsis;white-space:nowrap;font-size:.95rem}.reader-heading span{overflow:hidden;text-overflow:ellipsis;white-space:nowrap;color:#9ca3af;font-size:.75rem}.reader-controls{display:flex;align-items:center;gap:.4rem;flex-wrap:wrap}.reader-controls button,.reader-controls select{box-sizing:border-box;min-height:2.2rem;border:1px solid #374151;border-radius:.45rem;background:#111827;color:#e5e7eb;font:inherit;font-size:.78rem;cursor:pointer}.reader-controls button{padding:.35rem .6rem}.reader-controls button:hover{background:#1f2937}.reader-page-label{min-width:4.5rem;text-align:center;color:#9ca3af;font-size:.75rem;font-variant-numeric:tabular-nums}.reader-chapter-select select{max-width:16rem;padding:.35rem 1.8rem .35rem .55rem}.reader-font{display:flex;gap:.2rem}.reader-font button{min-width:2.2rem;font-weight:700}.reader-meter{flex:0 0 3px;height:3px;background:#1f2937}.reader-meter span{display:block;height:100%;background:#3b82f6;transition:width .2s}.reader-viewport{flex:1 1 auto;overflow:hidden;position:relative;padding:2rem 4.5rem;box-sizing:border-box}.book-content{width:100%;height:100%;column-width:100%;column-gap:48px;column-fill:auto;font-size:var(--reader-font-size,1.125rem);line-height:1.75;font-family:"Iowan Old Style",Georgia,"Times New Roman",serif;overflow-wrap:anywhere}.book-content p,.book-content div,.book-content section{margin:0 0 1em}.book-content img{max-width:100%;height:auto;border-radius:.35rem}.book-content h1,.book-content h2,.book-content h3{line-height:1.25;margin:1.4em 0 .6em}.book-content h1:first-child,.book-content h2:first-child,.book-content h3:first-child{margin-top:0}.book-content blockquote{margin:1em 0;padding-left:1rem;border-left:3px solid #475569;color:#cbd5e1}.book-content a{color:#93c5fd}.reader-arrow{position:fixed;top:50%;transform:translateY(-50%);z-index:20;display:grid;place-items:center;width:2.8rem;height:4.4rem;border:1px solid #374151;border-radius:.7rem;background:rgba(17,24,39,.9);color:#e5e7eb;cursor:pointer;font:inherit;font-size:2.2rem;line-height:1;backdrop-filter:blur(8px)}.reader-arrow:hover{background:#1f2937}.reader-arrow-left{left:.7rem}.reader-arrow-right{right:.7rem}.reader-arrow:disabled{opacity:.25;cursor:default}.reader-bookmarks{position:fixed;right:1rem;bottom:1rem;z-index:35;width:min(20rem,calc(100vw - 2rem));max-height:50vh;overflow:auto;padding:.65rem .8rem;border:1px solid #374151;border-radius:.6rem;background:rgba(11,16,32,.96);color:#cbd5e1;box-shadow:0 12px 40px rgba(0,0,0,.45)}.reader-bookmarks summary{cursor:pointer;color:#93c5fd}.bookmark-list{padding-left:1.2rem}.bookmark-list li{margin:.35rem 0}.bookmark-list a{color:#93c5fd;text-decoration:none}.button-quiet{border:0;background:none;color:#9ca3af;cursor:pointer}.sr-only{position:absolute;width:1px;height:1px;padding:0;margin:-1px;overflow:hidden;clip:rect(0,0,0,0);white-space:nowrap;border:0}@media(max-width:760px){.reader-viewport{padding:1rem 1rem 6rem}.reader-arrow{top:auto;bottom:1rem;width:3rem;height:3rem;font-size:1.7rem}.reader-arrow-left{left:1rem}.reader-arrow-right{right:1rem}.reader-bar-info{width:100%}.reader-controls{width:100%;justify-content:flex-start;overflow-x:auto}.reader-chapter-select{flex:1 1 12rem}.reader-chapter-select select{width:100%;max-width:none}.reader-heading strong{white-space:normal}.reader-bookmarks{bottom:4.5rem}}"#
}

fn reader_script() -> &'static str {
    r#"(function(){
  const root = document.getElementById("book-reader");
  if (!root) return;
  const viewport = root.querySelector("[data-reader-viewport]");
  const content = root.querySelector("[data-reader-content]");
  if (!viewport || !content) return;
  const generation = (window.__mplexBookGeneration = (Number(window.__mplexBookGeneration) || 0) + 1);
  const library = Number(root.dataset.library);
  const path = root.dataset.path;
  const chapter = Number(root.dataset.chapter);
  const chapters = Math.max(1, Number(root.dataset.chapters));
  const prevChapter = root.dataset.prevChapter || "";
  const nextChapter = root.dataset.nextChapter || "";
  const pageLabel = root.querySelector("[data-page-label]");
  const meter = root.querySelector(".reader-meter");
  const meterFill = meter?.querySelector("span");
  const gap = Math.max(0, parseFloat(getComputedStyle(content).columnGap) || 48);
  let pageStep = 1;
  let pageCount = 1;
  let page = 0;

  const navigate = url => {
    if (!url) return;
    if (window.__mplexNavigate) window.__mplexNavigate(url);
    else window.location.assign(url);
  };
  const layout = () => {
    viewport.scrollLeft = 0;
    const width = Math.max(1, content.clientWidth);
    content.style.columnWidth = width + "px";
    pageStep = width + gap;
    pageCount = Math.max(1, Math.round((content.scrollWidth + gap) / pageStep));
  };
  const pageRatio = () => (pageCount > 1 ? page / (pageCount - 1) : 1);
  const globalPercent = () => Math.min(1, Math.max(0, (chapter + pageRatio()) / chapters));
  const updateStatus = () => {
    if (pageLabel) pageLabel.textContent = (page + 1) + " / " + pageCount;
    if (meter) meter.setAttribute("aria-valuenow", String(Math.round(globalPercent() * 100)));
    if (meterFill) meterFill.style.width = (globalPercent() * 100).toFixed(2) + "%";
    const prevButton = root.querySelector("[data-reader-prev]");
    const nextButton = root.querySelector("[data-reader-next]");
    if (prevButton) prevButton.disabled = page === 0 && !prevChapter;
    if (nextButton) nextButton.disabled = page === pageCount - 1 && !nextChapter;
  };
  const charOffsetAtPoint = () => {
    const rect = viewport.getBoundingClientRect();
    const x = rect.left + Math.min(rect.width / 2, 80);
    const y = rect.top + Math.min(rect.height / 2, 48);
    let position = null;
    if (document.caretPositionFromPoint) {
      const found = document.caretPositionFromPoint(x, y);
      if (found) position = { node: found.offsetNode, offset: found.offset };
    } else if (document.caretRangeFromPoint) {
      const range = document.caretRangeFromPoint(x, y);
      if (range) position = { node: range.startContainer, offset: range.startOffset };
    }
    if (!position) return 0;
    let node = position.node;
    if (node.nodeType !== Node.TEXT_NODE) {
      const first = document.createTreeWalker(node, NodeFilter.SHOW_TEXT).nextNode();
      if (!first) return 0;
      node = first;
      position.offset = 0;
    }
    if (!content.contains(node)) return 0;
    let total = 0;
    const walker = document.createTreeWalker(content, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) {
      const current = walker.currentNode;
      if (current === node) return total + Math.min(position.offset, current.nodeValue.length);
      total += current.nodeValue.length;
    }
    return 0;
  };
  const pageForCharOffset = target => {
    if (target <= 0) return 0;
    let total = 0;
    const walker = document.createTreeWalker(content, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) {
      const node = walker.currentNode;
      const length = node.nodeValue.length;
      if (total + length >= target) {
        const local = Math.max(0, Math.min(length, target - total));
        try {
          const range = document.createRange();
          range.setStart(node, local);
          range.setEnd(node, Math.min(length, local + 1));
          const textRect = range.getBoundingClientRect();
          const contentRect = content.getBoundingClientRect();
          return Math.min(pageCount - 1, Math.max(0, Math.round((textRect.left - contentRect.left) / pageStep)));
        } catch (_) {
          return 0;
        }
      }
      total += length;
    }
    return pageCount - 1;
  };
  const save = () => {
    if (generation !== window.__mplexBookGeneration) return;
    const body = {
      library,
      path,
      chapter,
      char_offset: charOffsetAtPoint(),
      offset: pageRatio(),
      percent: globalPercent()
    };
    fetch("/web/book-progress", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
      keepalive: true
    }).catch(() => {});
  };
  const showPage = (target, persist) => {
    page = Math.min(pageCount - 1, Math.max(0, Math.round(target)));
    viewport.scrollLeft = page * pageStep;
    updateStatus();
    if (persist) save();
  };
  const restore = () => {
    const charOffset = Number(root.dataset.charOffset || 0);
    const ratio = Number(root.dataset.offset || 0);
    if (root.dataset.openLast === "1") return pageCount - 1;
    if (charOffset > 0) return pageForCharOffset(charOffset);
    if (ratio > 0) return Math.round(ratio * (pageCount - 1));
    return 0;
  };
  const repaginate = charOffset => {
    layout();
    showPage(charOffset > 0 ? pageForCharOffset(charOffset) : page, false);
    save();
  };
  const nextPage = () => {
    if (page + 1 < pageCount) {
      showPage(page + 1, true);
    } else if (nextChapter) {
      save();
      navigate(nextChapter);
    }
  };
  const prevPage = () => {
    if (page > 0) {
      showPage(page - 1, true);
    } else if (prevChapter) {
      save();
      navigate(prevChapter + (prevChapter.includes("?") ? "&" : "?") + "last=true");
    }
  };

  layout();
  showPage(restore(), false);
  requestAnimationFrame(() => {
    layout();
    showPage(restore(), false);
  });

  const fontKey = "harbingerReaderFontSize";
  const applyFont = value => {
    const anchor = charOffsetAtPoint();
    const size = Math.min(30, Math.max(14, Math.round(value)));
    document.documentElement.style.setProperty("--reader-font-size", size + "px");
    try { localStorage.setItem(fontKey, String(size)); } catch (_) {}
    requestAnimationFrame(() => repaginate(anchor));
  };
  const storedFont = () => {
    try { return Number(localStorage.getItem(fontKey)) || 18; } catch (_) { return 18; }
  };
  applyFont(storedFont());

  window.addEventListener("resize", () => {
    const anchor = charOffsetAtPoint();
    requestAnimationFrame(() => repaginate(anchor));
  });
  window.addEventListener("pagehide", () => save());
  const previous = root.querySelector("[data-reader-prev]");
  const next = root.querySelector("[data-reader-next]");
  if (previous) previous.addEventListener("click", prevPage);
  if (next) next.addEventListener("click", nextPage);
  document.addEventListener("keydown", event => {
    if (generation !== window.__mplexBookGeneration) return;
    if (event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey) return;
    const target = event.target;
    if (target && target.closest && target.closest("input,select,textarea")) return;
    if (event.key === "ArrowLeft") {
      event.preventDefault();
      prevPage();
    } else if (event.key === "ArrowRight") {
      event.preventDefault();
      nextPage();
    }
  });
  const smaller = root.querySelector("[data-book-font-smaller]");
  const larger = root.querySelector("[data-book-font-larger]");
  if (smaller) smaller.addEventListener("click", () => applyFont(storedFont() - 2));
  if (larger) larger.addEventListener("click", () => applyFont(storedFont() + 2));
  const select = root.querySelector("[data-book-chapter]");
  if (select) select.addEventListener("change", () => {
    save();
    navigate(select.value);
  });
  const readToggle = root.querySelector("[data-book-read-toggle]");
  if (readToggle) readToggle.addEventListener("click", async () => {
    const finished = root.dataset.finished !== "1";
    await fetch("/web/book-progress", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        library,
        path,
        chapter,
        char_offset: charOffsetAtPoint(),
        offset: pageRatio(),
        percent: globalPercent(),
        finished
      })
    });
    window.__mplexRefresh();
  });
  const addBookmark = root.querySelector("[data-book-bookmark-add]");
  if (addBookmark) addBookmark.addEventListener("click", async () => {
    const charOffset = charOffsetAtPoint();
    const percent = Math.round(globalPercent() * 100);
    const label = (root.dataset.chapterTitle || "Bookmark") + " · " + percent + "%";
    await fetch("/web/book-bookmarks", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ library, path, chapter, char_offset: charOffset, offset: pageRatio(), label })
    });
    window.__mplexRefresh();
  });
  root.querySelectorAll("[data-book-bookmark-delete]").forEach(button => {
    button.addEventListener("click", async () => {
      await fetch("/web/book-bookmarks/delete", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ library, path, id: button.dataset.bookBookmarkDelete })
      });
      window.__mplexRefresh();
    });
  });
})();"#
}
