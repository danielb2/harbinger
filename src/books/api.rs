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
    let previous = if chapter > 0 {
        format!(
            r#"<a class="reader-arrow reader-arrow-left" data-reader-prev data-spa-link href="{}" aria-label="Previous chapter" title="Previous chapter">‹</a>"#,
            html(&book.href(Some(chapter - 1)))
        )
    } else {
        r#"<span class="reader-arrow reader-arrow-left is-disabled" aria-hidden="true">‹</span>"#
            .to_owned()
    };
    let next = if chapter + 1 < chapter_count {
        format!(
            r#"<a class="reader-arrow reader-arrow-right" data-reader-next data-spa-link href="{}" aria-label="Next chapter" title="Next chapter">›</a>"#,
            html(&book.href(Some(chapter + 1)))
        )
    } else {
        r#"<span class="reader-arrow reader-arrow-right is-disabled" aria-hidden="true">›</span>"#
            .to_owned()
    };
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
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><link rel="icon" href="/favicon.ico" sizes="any"><title>{title} · {name} · harbinger</title><style>{style}</style></head><body class="reader-body"><main class="reader-page" id="book-reader" data-library="{library}" data-path="{path}" data-chapter="{chapter}" data-chapters="{chapters}" data-chapter-title="{chapter_title}" data-offset="{offset}" data-finished="{finished}"><header class="reader-bar"><div class="reader-bar-info"><a class="reader-back" data-spa-link href="/?library={library}" aria-label="Back to library" title="Back to library">←</a><div class="reader-heading"><strong>{title}</strong><span>{byline}</span></div></div><div class="reader-controls"><label class="reader-chapter-select"><span class="sr-only">Chapter</span><select data-book-chapter aria-label="Choose chapter">{chapter_options}</select></label><div class="reader-font" role="group" aria-label="Text size"><button type="button" data-book-font-smaller aria-label="Decrease text size" title="Decrease text size">A−</button><button type="button" data-book-font-larger aria-label="Increase text size" title="Increase text size">A+</button></div><button type="button" data-book-bookmark-add aria-label="Bookmark this place" title="Bookmark this place">Bookmark</button><button type="button" data-book-read-toggle>{read_action}</button></div></header><div class="reader-meter" role="progressbar" aria-label="Reading progress" aria-valuemin="0" aria-valuemax="100" aria-valuenow="{percent_int}"><span style="width:{percent_meter:.2}%"></span></div><div class="reader-stage">{previous}<article class="book-content">{content}</article>{next}</div><details class="reader-bookmarks"><summary>Bookmarks ({bookmark_count})</summary>{bookmarks_markup}</details><script>{script}</script>{spa}</main></body></html>"#,
        title = html(&book.title),
        name = html(library_name),
        style = reader_style(),
        library = library_index,
        path = html(&book.rel_path),
        chapter = chapter,
        chapters = chapter_count,
        chapter_title = html(&chapter_title),
        offset = restore_offset,
        finished = if saved.finished { "1" } else { "0" },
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
                html(&book.href_at(Some(bookmark.chapter), Some(bookmark.offset))),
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
    offset: f64,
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
        ((chapter as f64 + offset) / book.chapters.len().max(1) as f64).clamp(0.0, 1.0)
    };
    let user_id = progress::web_user_id(&state, &headers);
    let key = book_key(update.library, &rel_path);
    let finished = update
        .finished
        .or_else(|| (percent >= 0.995).then_some(true));
    if progress::save_progress(&state, &user_id, &key, chapter, offset, percent, finished).is_err()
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
    match progress::add_bookmark(&state, &user_id, &key, chapter, update.offset, &label) {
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
    r#":root{color-scheme:dark}body.reader-body{margin:0;background:#0b1020;color:#e5e7eb;font:16px system-ui,sans-serif}.reader-page{min-height:100vh;display:flex;flex-direction:column;background:radial-gradient(ellipse at 50% -20%,#1b3151 0,transparent 42rem),#0b1020}.reader-bar{position:sticky;top:0;z-index:30;display:flex;align-items:center;justify-content:space-between;gap:.8rem;flex-wrap:wrap;padding:.55rem .8rem;border-bottom:1px solid #263244;background:rgba(11,16,32,.94);backdrop-filter:blur(10px)}.reader-bar-info{display:flex;align-items:center;gap:.7rem;min-width:0}.reader-back{display:grid;place-items:center;width:2.2rem;height:2.2rem;border:1px solid #374151;border-radius:.5rem;color:#e5e7eb;text-decoration:none;font-size:1.2rem;flex:0 0 auto}.reader-back:hover{background:#1f2937}.reader-heading{display:grid;min-width:0}.reader-heading strong{overflow:hidden;text-overflow:ellipsis;white-space:nowrap;font-size:.95rem}.reader-heading span{overflow:hidden;text-overflow:ellipsis;white-space:nowrap;color:#9ca3af;font-size:.75rem}.reader-controls{display:flex;align-items:center;gap:.4rem;flex-wrap:wrap}.reader-controls button,.reader-controls select{box-sizing:border-box;min-height:2.2rem;border:1px solid #374151;border-radius:.45rem;background:#111827;color:#e5e7eb;font:inherit;font-size:.78rem;cursor:pointer}.reader-controls button{padding:.35rem .6rem}.reader-controls button:hover{background:#1f2937}.reader-chapter-select select{max-width:16rem;padding:.35rem 1.8rem .35rem .55rem}.reader-font{display:flex;gap:.2rem}.reader-font button{min-width:2.2rem;font-weight:700}.reader-meter{height:3px;background:#1f2937}.reader-meter span{display:block;height:100%;background:#3b82f6;transition:width .2s}.reader-stage{flex:1;width:min(100%,90rem);margin:0 auto;padding:2rem 4.5rem 4rem;box-sizing:border-box}.book-content{max-width:52rem;margin:0 auto;font-size:var(--reader-font-size,1.125rem);line-height:1.8;font-family:"Iowan Old Style",Georgia,"Times New Roman",serif;overflow-wrap:anywhere}.book-content p,.book-content div,.book-content section{margin:0 0 1em}.book-content img{max-width:100%;height:auto;border-radius:.35rem}.book-content h1,.book-content h2,.book-content h3{line-height:1.25;margin:1.4em 0 .6em}.book-content h1:first-child,.book-content h2:first-child,.book-content h3:first-child{margin-top:0}.book-content blockquote{margin:1em 0;padding-left:1rem;border-left:3px solid #475569;color:#cbd5e1}.book-content a{color:#93c5fd}.reader-arrow{position:fixed;top:50%;transform:translateY(-50%);z-index:20;display:grid;place-items:center;width:2.8rem;height:4.4rem;border:1px solid #374151;border-radius:.7rem;background:rgba(17,24,39,.88);color:#e5e7eb;text-decoration:none;font-size:2.2rem;line-height:1;backdrop-filter:blur(8px)}.reader-arrow:hover{background:#1f2937}.reader-arrow-left{left:.7rem}.reader-arrow-right{right:.7rem}.reader-arrow.is-disabled{opacity:.25;pointer-events:none}.reader-bookmarks{width:min(52rem,100%);margin:0 auto;padding:1rem .8rem 3rem;color:#cbd5e1}.reader-bookmarks summary{cursor:pointer;color:#93c5fd}.bookmark-list{padding-left:1.2rem}.bookmark-list li{margin:.35rem 0}.bookmark-list a{color:#93c5fd;text-decoration:none}.button-quiet{border:0;background:none;color:#9ca3af;cursor:pointer}.sr-only{position:absolute;width:1px;height:1px;padding:0;margin:-1px;overflow:hidden;clip:rect(0,0,0,0);white-space:nowrap;border:0}@media(max-width:760px){.reader-stage{padding:1.2rem 1rem 6rem}.reader-arrow{top:auto;bottom:1rem;width:3rem;height:3rem;font-size:1.7rem}.reader-arrow-left{left:1rem}.reader-arrow-right{right:1rem}.reader-bar-info{width:100%}.reader-controls{width:100%;justify-content:flex-start;overflow-x:auto}.reader-chapter-select{flex:1 1 12rem}.reader-chapter-select select{width:100%;max-width:none}.reader-heading strong{white-space:normal}}"#
}

fn reader_script() -> &'static str {
    r#"(function(){
  const root = document.getElementById("book-reader");
  if (!root) return;
  const generation = (window.__mplexBookGeneration = (Number(window.__mplexBookGeneration) || 0) + 1);
  const library = Number(root.dataset.library);
  const path = root.dataset.path;
  const chapter = Number(root.dataset.chapter);
  const chapters = Math.max(1, Number(root.dataset.chapters));
  const fontKey = "harbingerReaderFontSize";
  const applyFont = value => {
    const size = Math.min(30, Math.max(14, Math.round(value)));
    document.documentElement.style.setProperty("--reader-font-size", size + "px");
    try { localStorage.setItem(fontKey, String(size)); } catch (_) {}
  };
  let savedFont = 18;
  try { savedFont = Number(localStorage.getItem(fontKey)) || 18; } catch (_) {}
  applyFont(savedFont);
  const currentOffset = () => {
    const el = document.scrollingElement || document.documentElement;
    const max = el.scrollHeight - window.innerHeight;
    return max > 0 ? Math.min(1, Math.max(0, el.scrollTop / max)) : 0;
  };
  const save = (finished) => {
    if (generation !== window.__mplexBookGeneration) return;
    const body = { library, path, chapter, offset: currentOffset() };
    if (typeof finished === "boolean") body.finished = finished;
    fetch("/web/book-progress", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
      keepalive: true
    }).catch(() => {});
  };
  const restore = Number(root.dataset.offset || 0);
  if (restore > 0) {
    requestAnimationFrame(() => {
      const el = document.scrollingElement || document.documentElement;
      const max = el.scrollHeight - window.innerHeight;
      if (max > 0) window.scrollTo(0, restore * max);
    });
  }
  let timer = 0;
  window.addEventListener("scroll", () => {
    if (generation !== window.__mplexBookGeneration) return;
    clearTimeout(timer);
    timer = setTimeout(() => save(), 800);
  }, { passive: true });
  window.addEventListener("pagehide", () => save());
  root.addEventListener("click", event => {
    if (event.target.closest("a[data-spa-link]")) save();
  });
  const smaller = root.querySelector("[data-book-font-smaller]");
  const larger = root.querySelector("[data-book-font-larger]");
  const stored = () => {
    try { return Number(localStorage.getItem(fontKey)) || 18; } catch (_) { return 18; }
  };
  if (smaller) smaller.addEventListener("click", () => applyFont(stored() - 2));
  if (larger) larger.addEventListener("click", () => applyFont(stored() + 2));
  const select = root.querySelector("[data-book-chapter]");
  if (select) select.addEventListener("change", () => {
    save();
    const url = select.value;
    if (!url) return;
    if (window.__mplexNavigate) window.__mplexNavigate(url);
    else window.location.assign(url);
  });
  const prev = root.querySelector("[data-reader-prev]");
  const next = root.querySelector("[data-reader-next]");
  document.addEventListener("keydown", event => {
    if (generation !== window.__mplexBookGeneration) return;
    if (event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey) return;
    const target = event.target;
    if (target && target.closest && target.closest("input,select,textarea,button,a")) return;
    if (event.key === "ArrowLeft" && prev) {
      event.preventDefault();
      save();
      prev.click();
    } else if (event.key === "ArrowRight" && next) {
      event.preventDefault();
      save();
      next.click();
    }
  });
  const readToggle = root.querySelector("[data-book-read-toggle]");
  if (readToggle) readToggle.addEventListener("click", async () => {
    await save(root.dataset.finished !== "1");
    window.__mplexRefresh();
  });
  const addBookmark = root.querySelector("[data-book-bookmark-add]");
  if (addBookmark) addBookmark.addEventListener("click", async () => {
    const offset = currentOffset();
    const percent = Math.round(((chapter + offset) / chapters) * 100);
    const label = (root.dataset.chapterTitle || "Bookmark") + " · " + percent + "%";
    await fetch("/web/book-bookmarks", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ library, path, chapter, offset, label })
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
