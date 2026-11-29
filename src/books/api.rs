use super::{
    catalog::{preferred_edition, Catalog},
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
use tokio_util::io::ReaderStream;

pub(crate) async fn books_web_client(state: AppState, query: WebPath, user_id: String) -> Response {
    let catalog = Catalog::load_async(&state).await;
    if let Some(item_id) = query.id.as_deref().filter(|id| !id.trim().is_empty()) {
        let Some(book) = catalog.find_id(item_id).cloned() else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let library = state
            .config
            .lock()
            .ok()
            .and_then(|config| config.libraries.get(book.library_index).cloned())
            .filter(|library| library.kind == "books");
        let Some(library) = library else {
            return StatusCode::NOT_FOUND.into_response();
        };
        return book_response(&state, &catalog, &user_id, &book, &library.name, &query).await;
    }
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
    let relative = query.path.as_deref().and_then(clean_relative_path);
    if let Some(relative) = relative.as_ref() {
        let rel_path = relative.to_string_lossy().replace('\\', "/");
        if let Some(book) = catalog.find(library_index, &rel_path).cloned() {
            return book_response(&state, &catalog, &user_id, &book, &library.name, &query).await;
        }
        let exists = library
            .folders
            .iter()
            .any(|root| root.join(relative).is_file());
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

async fn book_response(
    state: &AppState,
    catalog: &Catalog,
    user_id: &str,
    book: &super::catalog::Book,
    library_name: &str,
    query: &WebPath,
) -> Response {
    if query.view.as_deref() == Some("overview") {
        return overview_response(state, catalog, user_id, book, library_name).await;
    }
    if !book.format.eq_ignore_ascii_case("EPUB") {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            "This ebook format is not supported yet. EPUB is the supported format.",
        )
            .into_response();
    }
    if let Some(error) = &book.error {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("This EPUB could not be opened: {error}"),
        )
            .into_response();
    }
    reader_response(
        state,
        user_id,
        book,
        library_name,
        query.chapter,
        query.at,
        query.char_offset,
        query.last,
    )
    .await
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
        .or_else(|| progress::get_progress(state, user_id, &book.legacy_key()))
}

fn bookmarks_for_book(
    state: &AppState,
    user_id: &str,
    book: &super::catalog::Book,
) -> Vec<Bookmark> {
    let mut bookmarks = progress::bookmarks(state, user_id, &book.key);
    let legacy_key = book.legacy_key();
    if legacy_key != book.key {
        for bookmark in progress::bookmarks(state, user_id, &legacy_key) {
            if bookmarks.iter().all(|saved| saved.id != bookmark.id) {
                bookmarks.push(bookmark);
            }
        }
    }
    bookmarks
}

fn delete_bookmark_for_book(
    state: &AppState,
    user_id: &str,
    book: &super::catalog::Book,
    bookmark_id: &str,
) -> Result<(), ()> {
    progress::delete_bookmark(state, user_id, &book.key, bookmark_id)
        .or_else(|_| progress::delete_bookmark(state, user_id, &book.legacy_key(), bookmark_id))
}

fn map_progress<'a>(
    saved: &'a std::collections::HashMap<String, ReadingProgress>,
    book: &super::catalog::Book,
) -> Option<&'a ReadingProgress> {
    saved
        .get(&book.key)
        .or_else(|| saved.get(&book.legacy_key()))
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
    for editions in catalog.works_for_library(library_index) {
        if !prefix.is_empty()
            && !editions
                .iter()
                .any(|book| book.rel_path.starts_with(prefix))
        {
            continue;
        }
        count += 1;
        let book = preferred_edition(&editions);
        let reading = map_progress(&progress, book);
        cards.push_str(&book_card(book, reading, editions.len()));
    }
    if cards.is_empty() {
        cards = r#"<p class="note empty-state" role="status">No EPUB books found in this library yet. Add EPUB files to its folders and scan.</p>"#.to_owned();
    }
    let body = format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><link rel="icon" href="/favicon.ico" sizes="any"><title>{name} · harbinger</title><style>{style}</style></head><body><div class="app-shell">{sidebar}<main class="books-page"><header class="books-header"><a data-spa-link href="/">← Home</a><h1>{name}</h1><p>{count} book{plural}</p></header><div class="books-grid">{cards}</div></main></div>{shell}{actions}{spa}</body></html>"#,
        name = html(library_name),
        style = format!("{}{}", crate::harbinger::app_shell_style(), books_style()),
        sidebar = crate::harbinger::sidebar_nav_for(state, Path::new(""), Some(library_index)),
        shell = crate::harbinger::app_shell_script(),
        count = count,
        plural = if count == 1 { "" } else { "s" },
        cards = cards,
        spa = crate::harbinger::spa_navigation_script(),
        actions = format!(
            "{}{}{}",
            crate::harbinger::fix_match_dialog_markup(),
            crate::harbinger::book_cover_dialog_markup(),
            crate::harbinger::media_card_action_script()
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
            book_card(book, reading.as_ref(), editions.len())
        })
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
        .map(|editions| {
            let book = display_edition(&editions);
            let reading = work_progress(&progress, &editions);
            book_card(book, reading.as_ref(), editions.len())
        })
        .collect()
}

async fn overview_response(
    state: &AppState,
    catalog: &Catalog,
    user_id: &str,
    book: &super::catalog::Book,
    library_name: &str,
) -> Response {
    let library_index = book.library_index;
    let mut editions = catalog.editions_of(book);
    editions.sort_by(|left, right| {
        let left_epub = left.format.eq_ignore_ascii_case("EPUB") && left.error.is_none();
        let right_epub = right.format.eq_ignore_ascii_case("EPUB") && right.error.is_none();
        right_epub
            .cmp(&left_epub)
            .then_with(|| left.format.cmp(&right.format))
            .then_with(|| left.rel_path.cmp(&right.rel_path))
    });
    let progress = progress_for_book(state, user_id, book);
    let read_label = if progress.as_ref().is_some_and(|progress| progress.finished) {
        "Read again"
    } else if progress.is_some() {
        "Continue reading"
    } else {
        "Read"
    };
    let read_action = (book.format.eq_ignore_ascii_case("EPUB") && book.error.is_none())
        .then(|| {
            format!(
                r#"<a class="button-link overview-read" data-spa-link href="{}">{read_label}</a>"#,
                html(&book.href(None))
            )
        })
        .unwrap_or_default();
    let cover = book.cover_url();
    let cover_markup = match cover {
        Some(url) => format!(
            r#"<img src="{}" alt="Cover for {}">"#,
            html(&url),
            html(&book.title)
        ),
        None => format!(
            r#"<span class="overview-cover-placeholder" role="img" aria-label="Cover unavailable for {}">No cover available</span>"#,
            html(&book.title)
        ),
    };
    let series = book
        .series
        .as_deref()
        .map(|series| {
            let (name, sequence) = crate::audiobookshelf::scanner::split_series_label(series);
            let label = match sequence {
                Some(sequence) => format!("Book {sequence} in "),
                None => String::new(),
            };
            format!(
                r#"<p class="overview-series">{}<a data-spa-link href="/?library={}&series={}">{}</a></p>"#,
                html(&label),
                library_index,
                html(&crate::harbinger::url_encode(&series_base(series))),
                html(name)
            )
        })
        .unwrap_or_default();
    let matched_markup = matched_source_markup(book);
    let author_markup = book
        .author
        .as_deref()
        .map(|author| {
            format!(
                r#"<a data-spa-link href="/?library={}&author={}">{}</a>"#,
                library_index,
                html(&crate::harbinger::url_encode(author)),
                html(author)
            )
        })
        .unwrap_or_else(|| "Unknown author".to_owned());
    let rating = book.rating.map(|rating| {
        let count = book
            .ratings_count
            .map(|count| format!(" · {count} ratings"))
            .unwrap_or_default();
        let provider = book
            .provider
            .as_deref()
            .map(provider_label)
            .map(|provider| format!(" · {provider}"))
            .unwrap_or_default();
        format!(
            r#"<p class="overview-rating" aria-label="{rating:.1} out of 5 from {provider_label}">★ {rating:.1}{count}{provider}</p>"#,
            provider_label = html(book.provider.as_deref().map(provider_label).unwrap_or("")),
        )
    });
    let meta = [
        book.published_year.clone(),
        book.publisher.clone(),
        book.isbn.clone().map(|isbn| format!("ISBN {isbn}")),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    let meta_markup = (!meta.is_empty())
        .then(|| format!(r#"<p class="overview-meta">{}</p>"#, html(&meta)))
        .unwrap_or_default();
    let mut tags = book.genres.clone();
    for tag in &book.tags {
        if !tags
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(tag))
        {
            tags.push(tag.clone());
        }
    }
    let tags_markup = (!tags.is_empty()).then(|| {
        let chips = tags
            .iter()
            .take(16)
            .map(|tag| {
                format!(
                    r#"<a class="overview-tag" data-spa-link href="/?library={}&genre={}">{}</a>"#,
                    library_index,
                    html(&crate::harbinger::url_encode(tag)),
                    html(tag)
                )
            })
            .collect::<String>();
        format!(r#"<div class="overview-tags">{chips}</div>"#)
    });
    let description = book
        .description
        .as_deref()
        .map(crate::harbinger::audiobook_description_html)
        .filter(|description| !description.trim().is_empty())
        .unwrap_or_else(|| {
            r#"<p class="note">No description yet. Use Match book to fetch metadata.</p>"#
                .to_owned()
        });
    let formats = editions
        .iter()
        .map(|edition| {
            let read = (edition.format.eq_ignore_ascii_case("EPUB") && edition.error.is_none())
                .then(|| {
                    format!(
                        r#"<a class="button-link button-secondary" data-spa-link href="{}">Read</a>"#,
                        html(&edition.href(None))
                    )
                })
                .unwrap_or_default();
            let library = (edition.library_index != library_index).then(|| {
                format!(r#"<span class="format-library">{}</span>"#, html(&edition.library_name))
            });
            format!(
                r#"<li><span class="format-name">{}</span><span class="format-detail">{} · {}</span>{}<span class="format-actions">{} <a class="button-link button-secondary" href="{}" download>Download</a></span></li>"#,
                html(&edition.format),
                html(&format!("{} chapters", edition.chapters.len())),
                html(&format_size(edition.size)),
                library.unwrap_or_default(),
                read,
                html(&edition.download_href())
            )
        })
        .collect::<String>();
    let audiobooks = audiobook_links(state, book).await;
    let movies = movie_links(state, book);
    let mut related_links = String::new();
    for link in &audiobooks {
        related_links.push_str(&related_link_markup(link));
    }
    for link in &movies {
        related_links.push_str(&related_link_markup(link));
    }
    let related = (!related_links.is_empty()).then(|| {
        format!(
            r#"<section class="overview-section"><h2>Also available as</h2><div class="related-links">{related_links}</div></section>"#
        )
    }).unwrap_or_default();
    let actions = format!(
        "{}{}{}",
        crate::harbinger::fix_match_dialog_markup(),
        crate::harbinger::book_cover_dialog_markup(),
        crate::harbinger::media_card_action_script()
    );
    let body = format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><link rel="icon" href="/favicon.ico" sizes="any"><title>{title} · {name} · harbinger</title><style>{style}</style></head><body><div class="app-shell">{sidebar}<main class="books-page overview-page" data-item-id="{item_id}" data-library="{library}" data-path="{path}"><div class="overview-grid"><div class="overview-cover">{cover}</div><div class="overview-info"><h1>{title}</h1><p class="overview-author">by {author}</p>{series}{rating}{matched}{meta}{tags}<div class="overview-actions">{read_action}<button type="button" class="button-secondary" data-set-cover>Set cover</button><button type="button" class="button-secondary" data-ebook-match data-library="{library}" data-path="{path}">Match book</button></div></div></div><section class="overview-section"><h2>About this book</h2><div class="book-description">{description}</div></section><section class="overview-section"><h2>Formats</h2><ul class="format-list">{formats}</ul></section>{related}</main></div>{shell}{actions}{spa}</body></html>"#,
        title = html(&book.title),
        name = html(library_name),
        style = format!(
            "{}{}{}",
            crate::harbinger::app_shell_style(),
            books_style(),
            overview_style()
        ),
        sidebar = crate::harbinger::sidebar_nav_for(state, Path::new(""), Some(library_index)),
        shell = crate::harbinger::app_shell_script(),
        library = library_index,
        cover = cover_markup,
        author = author_markup,
        series = series,
        rating = rating.unwrap_or_default(),
        matched = matched_markup,
        meta = meta_markup,
        tags = tags_markup.unwrap_or_default(),
        read_action = read_action,
        item_id = html(&book.id),
        path = html(&book.rel_path),
        description = description,
        formats = formats,
        related = related,
        actions = actions,
        spa = crate::harbinger::spa_navigation_script(),
    );
    Html(body).into_response()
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

fn matched_source_markup(book: &super::catalog::Book) -> String {
    let Some(provider) = book
        .provider
        .as_deref()
        .map(str::trim)
        .filter(|provider| !provider.is_empty())
    else {
        return String::new();
    };
    let provider_name = provider_label(provider);
    let provider_id = book
        .provider_id
        .as_deref()
        .map(str::trim)
        .filter(|provider_id| !provider_id.is_empty())
        .map(|provider_id| {
            format!(
                r#"<div><dt>Provider ID</dt><dd>{}</dd></div>"#,
                html(provider_id)
            )
        })
        .unwrap_or_default();
    let mode = if book.manual_match {
        "Manual match"
    } else {
        "Automatic match"
    };
    let cover = if book.cover_kept {
        "Kept current cover"
    } else {
        "Replaced with matched cover"
    };
    let title = book.matched_title.as_deref().unwrap_or(&book.title);
    format!(
        r#"<details class="book-matched"><summary title="Matched from {provider_name}"><span class="book-matched-check" aria-hidden="true">✓</span><span>Matched from {provider_name}</span></summary><div class="book-match-detail"><dl><div><dt>Provider</dt><dd>{provider_name}</dd></div>{provider_id}<div><dt>Matched title</dt><dd>{title}</dd></div><div><dt>Match</dt><dd>{mode}</dd></div><div><dt>Cover</dt><dd>{cover}</dd></div></dl></div></details>"#,
        provider_name = html(provider_name),
        title = html(title),
    )
}

fn format_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.0} KB", (bytes as f64 / 1024.0).max(1.0))
    }
}

pub(crate) fn related_title(left: &str, right: &str) -> bool {
    let left_tokens = title_tokens(left);
    let right_tokens = title_tokens(right);
    let left = crate::books::catalog::normalize_work_text(left);
    let right = crate::books::catalog::normalize_work_text(right);
    if left.is_empty() || right.is_empty() {
        return false;
    }
    if left == right {
        return true;
    }
    let shorter = left.len().min(right.len());
    let longer = left.len().max(right.len());
    if shorter >= 8 && longer >= 12 && (left.contains(&right) || right.contains(&left)) {
        return true;
    }
    if left_tokens.is_empty() || right_tokens.is_empty() {
        return false;
    }
    let intersection = left_tokens
        .iter()
        .filter(|token| right_tokens.contains(token))
        .count();
    let union = left_tokens.len() + right_tokens.len() - intersection;
    intersection >= 2 && union > 0 && (intersection as f64 / union as f64) >= 0.6
}

fn title_tokens(value: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    for character in value.to_lowercase().chars() {
        if character.is_alphanumeric() {
            current.push(character);
        } else if !current.is_empty() {
            if current.len() > 2 && !matches!(current.as_str(), "the" | "and" | "for") {
                tokens.push(std::mem::take(&mut current));
            } else {
                current.clear();
            }
        }
    }
    if current.len() > 2 && !matches!(current.as_str(), "the" | "and" | "for") {
        tokens.push(current);
    }
    tokens
}

pub(crate) fn related_author(left: Option<&str>, right: Option<&str>) -> bool {
    let left = left
        .map(crate::books::catalog::normalize_work_text)
        .unwrap_or_default();
    let right = right
        .map(crate::books::catalog::normalize_work_text)
        .unwrap_or_default();
    left.is_empty() || right.is_empty() || left.contains(&right) || right.contains(&left)
}

struct RelatedLink {
    href: String,
    label: String,
    cover: Option<String>,
}

async fn audiobook_links(state: &AppState, book: &super::catalog::Book) -> Vec<RelatedLink> {
    let catalog = crate::audiobookshelf::catalog::Catalog::load_async(state).await;
    let mut links = Vec::new();
    for library in &catalog.libraries {
        for item in &library.items {
            if related_title(&book.title, &item.title)
                && related_author(book.author.as_deref(), Some(item.author.as_str()))
            {
                let (folder_index, relative) = library
                    .folders
                    .iter()
                    .enumerate()
                    .find_map(|(index, folder)| {
                        item.path
                            .strip_prefix(std::path::Path::new(&folder.full_path))
                            .ok()
                            .map(|relative| (index, relative.to_path_buf()))
                    })
                    .unwrap_or_else(|| (0, std::path::PathBuf::from(&item.rel_path)));
                let cover = item.cover_path.as_ref().map(|_| {
                    crate::harbinger::artwork_url_with_version(
                        &relative,
                        Some(library.source_index),
                        (folder_index > 0).then_some(folder_index),
                        "cover",
                        item.cover_version,
                    )
                });
                links.push(RelatedLink {
                    href: format!(
                        "/?library={}&path={}",
                        library.source_index,
                        crate::harbinger::url_encode(&item.rel_path)
                    ),
                    label: format!("Audiobook · {}", library.name),
                    cover,
                });
            }
        }
    }
    links.sort_by(|left, right| left.href.cmp(&right.href));
    links.dedup_by(|left, right| left.href == right.href);
    links.truncate(3);
    links
}

fn movie_links(state: &AppState, book: &super::catalog::Book) -> Vec<RelatedLink> {
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return Vec::new();
    };
    let media = crate::harbinger::media_snapshot(state);
    let mut links = Vec::new();
    for (index, library) in config.libraries.iter().enumerate() {
        if library.kind != "movie" {
            continue;
        }
        let metadata = crate::harbinger::plex_section_metadata(state, index + 1);
        for media in media
            .iter()
            .filter(|media| crate::harbinger::media_in_library(media, library))
        {
            let title = metadata
                .get(&media.id)
                .and_then(|metadata| metadata.get("title").or_else(|| metadata.get("name")))
                .and_then(serde_json::Value::as_str)
                .unwrap_or(&media.title);
            if !related_title(title, &book.title) {
                continue;
            }
            let Some(root) = library
                .folders
                .iter()
                .find(|root| media.path.starts_with(root))
            else {
                continue;
            };
            let Ok(relative) = media.path.strip_prefix(root) else {
                continue;
            };
            links.push(RelatedLink {
                href: format!(
                    "/?library={}&path={}",
                    index,
                    crate::harbinger::url_encode(&relative.to_string_lossy())
                ),
                label: format!("Movie · {}", library.name),
                cover: None,
            });
        }
    }
    links.sort_by(|left, right| left.href.cmp(&right.href));
    links.dedup_by(|left, right| left.href == right.href);
    links.truncate(3);
    links
}

fn related_link_markup(link: &RelatedLink) -> String {
    let cover = link
        .cover
        .as_deref()
        .map(|cover| {
            format!(
                r#"<img class="related-cover" src="{}" alt="" loading="lazy">"#,
                html(cover)
            )
        })
        .unwrap_or_default();
    format!(
        r#"<a class="related-link" data-spa-link href="{}">{}{}</a>"#,
        html(&link.href),
        cover,
        html(&link.label)
    )
}

fn overview_style() -> &'static str {
    r#".overview-page{max-width:1080px}.overview-grid{display:grid;grid-template-columns:minmax(180px,260px) minmax(0,1fr);gap:2rem;margin-top:1.2rem;align-items:start}.overview-cover img,.overview-cover-placeholder{display:block;box-sizing:border-box;width:100%;aspect-ratio:2/3;object-fit:cover;border-radius:.6rem;background:#111827}.overview-cover-placeholder{display:grid;place-items:center;padding:1rem;color:#bfdbfe;background:linear-gradient(135deg,#1e3a8a,#312e81 55%,#111827);text-align:center}.overview-info h1{margin:.1rem 0 .3rem;font-size:2rem;line-height:1.2}.overview-author{margin:0 0 .6rem;color:#cbd5e1;font-size:1.05rem}.overview-series{margin:.15rem 0 .8rem;color:#bfdbfe;font-size:1.05rem;font-weight:650}.overview-series a{color:#93c5fd;text-decoration:none}.overview-rating,.overview-meta{margin:.45rem 0;color:#cbd5e1}.overview-rating{color:#fbbf24;font-weight:600}.overview-meta{color:#9ca3af;font-size:.9rem}.overview-tags{display:flex;flex-wrap:wrap;gap:.35rem;margin:.8rem 0}.overview-tag{text-decoration:none;padding:.25rem .55rem;border:1px solid #374151;border-radius:999px;color:#cbd5e1;background:#111827;font-size:.75rem}.overview-actions{display:flex;flex-wrap:wrap;gap:.5rem;margin-top:1rem}.overview-read{display:inline-flex;align-items:center;min-height:2.65rem;padding:0 1.1rem;border-radius:.5rem;background:#2563eb;color:#fff;text-decoration:none;font-weight:700}.overview-section{margin-top:2rem}.overview-section h2{margin:0 0 .7rem;font-size:1.15rem}.book-description{max-width:70ch;color:#cbd5e1;line-height:1.7}.book-description p{margin:0 0 1em}.format-list{display:grid;gap:.5rem;margin:0;padding:0;list-style:none}.format-list li{display:flex;align-items:center;gap:.7rem;flex-wrap:wrap;padding:.65rem .75rem;border:1px solid #263244;border-radius:.45rem;background:rgba(31,41,55,.25)}.format-name{min-width:3.2rem;font-weight:700}.format-detail,.format-library{color:#9ca3af;font-size:.85rem}.format-actions{display:flex;gap:.4rem;margin-left:auto}.related-links{display:flex;flex-wrap:wrap;gap:.5rem}.related-link{display:inline-flex;align-items:center;gap:.6rem;padding:.55rem .75rem;border:1px solid #374151;border-radius:.45rem;background:#111827;color:#93c5fd;text-decoration:none}.related-cover{width:2.4rem;height:3.4rem;object-fit:cover;border-radius:.25rem;background:#0b1020}.button-secondary{display:inline-flex;align-items:center;min-height:2.65rem;padding:0 .9rem;border:1px solid #374151;border-radius:.5rem;background:#111827;color:#e5e7eb;text-decoration:none;cursor:pointer}.button-link{text-decoration:none}.book-matched{display:inline-flex;flex-wrap:wrap;margin:.2rem 0 .6rem}.book-matched summary{display:inline-flex;align-items:center;gap:.35rem;padding:.4rem .6rem;border:1px solid rgba(34,197,94,.45);border-radius:999px;color:#86efac;background:rgba(22,101,52,.25);cursor:pointer;list-style:none;font-size:.8rem}.book-matched summary::-webkit-details-marker{display:none}.book-matched-check{color:#4ade80;font-weight:700}.book-match-detail{flex-basis:100%;margin-top:.6rem;padding:.75rem .9rem;border:1px solid rgba(34,197,94,.3);border-radius:.6rem;background:rgba(22,101,52,.12)}.book-match-detail dl{display:grid;grid-template-columns:repeat(auto-fit,minmax(140px,1fr));gap:.5rem .9rem;margin:0}.book-match-detail dt{color:#9ca3af;font-size:.7rem;letter-spacing:.06em;text-transform:uppercase}.book-match-detail dd{margin:.15rem 0 0;overflow-wrap:anywhere}@media(max-width:700px){.overview-grid{grid-template-columns:1fr}.overview-cover{max-width:240px}.overview-info h1{font-size:1.6rem}}"#
}

fn series_sequence(editions: &[&super::catalog::Book], series: &str) -> Option<f64> {
    editions
        .iter()
        .filter_map(|book| book.series.as_deref())
        .filter(|value| matches_filter(Some(value), Some(series)))
        .find_map(crate::harbinger::library_sort::series_index)
}

fn work_progress(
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
                    || series_base(value)
                        .to_lowercase()
                        .contains(&series_base(&filter).to_lowercase())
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
            || book.author.as_deref().is_some_and(|value| {
                crate::books::catalog::normalize_work_text(value)
                    .contains(&crate::books::catalog::normalize_work_text(author))
            })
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

pub(crate) fn series_card_label(value: &str) -> String {
    let (name, sequence) = crate::audiobookshelf::scanner::split_series_label(value);
    match sequence {
        Some(sequence) => format!("#{sequence} · {name}"),
        None => name.to_owned(),
    }
}

pub(crate) fn series_base(value: &str) -> String {
    let mut base = value.trim();
    if let Some(index) = base.find('#') {
        base = &base[..index];
    }
    let lower = base.to_lowercase();
    if let Some(index) = lower.find(" book ") {
        let tail = &base[index + 6..];
        if tail
            .chars()
            .next()
            .is_some_and(|character| character.is_ascii_digit())
        {
            base = &base[..index];
        }
    }
    base.trim().to_owned()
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
    let series_order = series.filter(|series| !series.trim().is_empty());
    if series_order.is_some() && sort == crate::harbinger::library_sort::LibrarySort::Title {
        works.sort_by(|left, right| {
            let left_sequence = series_sequence(left, series_order.unwrap_or_default());
            let right_sequence = series_sequence(right, series_order.unwrap_or_default());
            crate::harbinger::library_sort::compare_series(left_sequence, right_sequence).then_with(
                || {
                    crate::harbinger::web_title_sort_key(&display_edition(left).title).cmp(
                        &crate::harbinger::web_title_sort_key(&display_edition(right).title),
                    )
                },
            )
        });
    } else {
        crate::harbinger::library_sort::sort_items(&mut works, sort, |editions| {
            let book = preferred_edition(editions);
            let finished = work_progress(&progress, editions).is_some_and(|saved| saved.finished);
            crate::harbinger::library_sort::LibrarySortKey::new(
                &book.title,
                editions
                    .iter()
                    .map(|edition| edition.modified as i64)
                    .max()
                    .unwrap_or_default(),
                book.published_year.as_deref(),
                finished,
            )
        });
    }
    let (range, more) = crate::harbinger::library_page_bounds(works.len(), offset);
    let cards = works[range]
        .iter()
        .map(|editions| {
            let book = display_edition(editions);
            let reading = work_progress(&progress, editions);
            book_card(book, reading.as_ref(), editions.len())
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
    book: &super::catalog::Book,
    reading: Option<&ReadingProgress>,
    edition_count: usize,
) -> String {
    let finished = reading.is_some_and(|progress| progress.finished);
    let percent = reading.map(|progress| progress.percent).unwrap_or(0.0);
    let details = if let Some(error) = &book.error {
        format!("{} · {error}", book.format)
    } else {
        let mut parts = Vec::new();
        if let Some(series) = book
            .series
            .as_deref()
            .filter(|series| !series.trim().is_empty())
        {
            parts.push(series_card_label(series));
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
        false,
        false,
        "ebook",
        false,
        cover.as_deref(),
        Some(&book.rel_path),
        false,
        Some(&book.id),
    )
}

async fn reader_response(
    state: &AppState,
    user_id: &str,
    book: &super::catalog::Book,
    library_name: &str,
    requested_chapter: Option<usize>,
    requested_offset: Option<f64>,
    requested_char: Option<usize>,
    open_last: Option<bool>,
) -> Response {
    let library_index = book.library_index;
    if let Some(error) = &book.error {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            format!("This EPUB could not be opened: {error}"),
        )
            .into_response();
    }
    let saved = progress_for_book(state, user_id, book).unwrap_or_default();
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
    let bookmarks = bookmarks_for_book(state, user_id, book);
    let bookmarks_markup = bookmarks_list(book, &bookmarks);
    let chapter_links_markup = chapter_links(book, chapter);
    let font_options = reader_font_options();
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
    let read_icon = if saved.finished { "↺" } else { "✓" };
    let byline = format!(
        "{}{}{} · {:.0}%",
        html(book.author.as_deref().unwrap_or("")),
        if book.author.is_some() { " · " } else { "" },
        html(&chapter_title),
        percent * 100.0
    );
    let body = format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><link rel="icon" href="/favicon.ico" sizes="any"><title>{title} · {name} · harbinger</title><style>{style}</style></head><body class="reader-body"><main class="reader-page" id="book-reader" data-item-id="{item_id}" data-library="{library}" data-path="{path}" data-chapter="{chapter}" data-chapters="{chapters}" data-chapter-title="{chapter_title}" data-offset="{offset}" data-char-offset="{char_offset}" data-open-last="{open_last}" data-finished="{finished}" data-prev-chapter="{prev_chapter}" data-next-chapter="{next_chapter}"><header class="reader-bar"><div class="reader-bar-info"><a class="reader-back" data-spa-link href="/?library={library}" aria-label="Back to library" title="Back to library">←</a><div class="reader-heading"><strong>{title}</strong><span>{byline}</span></div></div><div class="reader-controls"><span class="reader-page-label" data-page-label>1 / 1</span><button type="button" class="reader-icon-button" data-reader-chapters aria-label="Choose chapter" title="Choose chapter"><span aria-hidden="true">☰</span></button><button type="button" class="reader-icon-button" data-reader-font aria-label="Reading settings" title="Reading settings"><span class="reader-aa" aria-hidden="true">Aa</span></button><button type="button" class="reader-icon-button" data-reader-bookmarks aria-label="Bookmarks" title="Bookmarks"><svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M6 3h12v18l-6-4-6 4z"/></svg></button><button type="button" class="reader-icon-button" data-book-read-toggle aria-label="{read_action}" title="{read_action}"><span aria-hidden="true">{read_icon}</span></button></div></header><div class="reader-meter" role="progressbar" aria-label="Reading progress" aria-valuemin="0" aria-valuemax="100" aria-valuenow="{percent_int}"><span style="width:{percent_meter:.2}%"></span></div>{previous}<div class="reader-frame"><div class="reader-viewport" data-reader-viewport><article class="book-content" data-reader-content>{content}</article></div></div>{next}<dialog id="reader-font-dialog" class="reader-dialog" aria-labelledby="reader-font-heading"><button type="button" class="reader-dialog-close" aria-label="Close reading settings" title="Close">×</button><h2 id="reader-font-heading">Reading settings</h2><p class="reader-dialog-label">Font</p><div class="font-grid">{font_options}</div><p class="reader-dialog-label">Text size</p><div class="reader-size-controls"><button type="button" class="reader-icon-button" data-book-font-smaller aria-label="Decrease text size" title="Decrease text size">A−</button><span data-font-size-value>18 px</span><button type="button" class="reader-icon-button" data-book-font-larger aria-label="Increase text size" title="Increase text size">A+</button></div><form method="dialog" class="reader-dialog-actions"><button type="submit">Done</button></form></dialog><dialog id="reader-chapter-dialog" class="reader-dialog" aria-labelledby="reader-chapter-heading"><button type="button" class="reader-dialog-close" aria-label="Close chapter list" title="Close">×</button><h2 id="reader-chapter-heading">Chapters</h2><div class="chapter-list">{chapter_links}</div></dialog><dialog id="reader-bookmark-dialog" class="reader-dialog" aria-labelledby="reader-bookmark-heading"><button type="button" class="reader-dialog-close" aria-label="Close bookmarks" title="Close">×</button><h2 id="reader-bookmark-heading">Bookmarks ({bookmark_count})</h2><p><button type="button" class="button-secondary reader-add-bookmark" data-book-bookmark-add>Add bookmark at this page</button></p>{bookmarks_markup}</dialog><script>{script}</script>{spa}</main></body></html>"#,
        title = html(&book.title),
        name = html(library_name),
        style = format!("{}{}", reader_font_faces(state), reader_style()),
        library = library_index,
        item_id = html(&book.id),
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
        read_action = html(read_action),
        read_icon = read_icon,
        chapter_links = chapter_links_markup,
        font_options = font_options,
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

fn chapter_links(book: &super::catalog::Book, current: usize) -> String {
    book.chapters
        .iter()
        .enumerate()
        .map(|(index, chapter)| {
            format!(
                r#"<a class="chapter-link{}" data-spa-link href="{}"{}><span class="chapter-number">{}</span><span>{}</span></a>"#,
                if index == current { " is-current" } else { "" },
                html(&book.href(Some(index))),
                if index == current {
                    r#" aria-current="page""#
                } else {
                    ""
                },
                index + 1,
                html(&chapter.title)
            )
        })
        .collect()
}

const READER_FONTS: &[(&str, &str, &str)] = &[
    (
        "bookerly",
        "Bookerly",
        "'Bookerly', 'Literata', Georgia, serif",
    ),
    ("literata", "Literata", "'Literata', Georgia, serif"),
    ("georgia", "Georgia", "Georgia, 'Times New Roman', serif"),
    (
        "palatino",
        "Palatino",
        "'Palatino Linotype', 'Book Antiqua', Palatino, 'URW Palladio L', serif",
    ),
    (
        "baskerville",
        "Baskerville",
        "Baskerville, 'Libre Baskerville', Georgia, serif",
    ),
    (
        "iowan",
        "Iowan Old Style",
        "'Iowan Old Style', 'Palatino Linotype', Palatino, Georgia, serif",
    ),
    (
        "charter",
        "Charter",
        "Charter, 'Bitstream Charter', 'Sitka Text', Georgia, serif",
    ),
    (
        "hoefler",
        "Hoefler Text",
        "'Hoefler Text', Baskerville, Georgia, serif",
    ),
    (
        "garamond",
        "Garamond",
        "Garamond, 'EB Garamond', 'Cormorant Garamond', Georgia, serif",
    ),
    (
        "times",
        "Times New Roman",
        "'Times New Roman', Times, serif",
    ),
    (
        "system",
        "System UI",
        "system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif",
    ),
    (
        "helvetica",
        "Helvetica",
        "'Helvetica Neue', Helvetica, Arial, sans-serif",
    ),
    (
        "arial",
        "Arial",
        "Arial, 'Helvetica Neue', Helvetica, sans-serif",
    ),
    ("verdana", "Verdana", "Verdana, Geneva, sans-serif"),
    (
        "trebuchet",
        "Trebuchet MS",
        "'Trebuchet MS', Tahoma, sans-serif",
    ),
    (
        "segoe",
        "Segoe UI",
        "'Segoe UI', Tahoma, Geneva, sans-serif",
    ),
    (
        "calibri",
        "Calibri",
        "Calibri, Candara, 'Segoe UI', sans-serif",
    ),
];

fn reader_font_options() -> String {
    READER_FONTS
        .iter()
        .map(|(key, label, family)| {
            format!(
                r#"<button type="button" class="font-choice" data-font-key="{}" data-font-css="{}" style="font-family:{}"><span class="font-choice-name">{}</span><span class="font-choice-sample">The quick brown fox</span></button>"#,
                html(key),
                html(family),
                html(family),
                html(label)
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
                    let mut href =
                        book.href_char(Some(bookmark.chapter), Some(bookmark.char_offset));
                    href.push_str(&format!("&at={:.4}", bookmark.offset));
                    href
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
    let key = book.key.clone();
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
    Html(bookmarks_list(
        &book,
        &bookmarks_for_book(&state, &user_id, &book),
    ))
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
        &user_id,
        &book.key,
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
    let content_type = match path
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
    };
    let disposition =
        header::HeaderValue::from_str(&format!("attachment; filename=\"{filename}\""))
            .unwrap_or_else(|_| header::HeaderValue::from_static("attachment"));
    (
        [
            (
                header::CONTENT_TYPE,
                header::HeaderValue::from_static(content_type),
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

fn reader_font_faces(state: &AppState) -> String {
    let directory = state
        .config_path
        .parent()
        .map(|path| path.join("fonts"))
        .unwrap_or_else(|| Path::new("fonts").to_path_buf());
    let faces = [
        ("Bookerly-Regular", "400", "normal"),
        ("Bookerly-Italic", "400", "italic"),
        ("Bookerly-Bold", "700", "normal"),
        ("Bookerly-BoldItalic", "700", "italic"),
    ];
    let mut css = String::new();
    for (stem, weight, style) in faces {
        for extension in ["woff2", "woff", "ttf", "otf"] {
            let filename = format!("{stem}.{extension}");
            if !directory.join(&filename).is_file() {
                continue;
            }
            let format = match extension {
                "woff2" => "woff2",
                "woff" => "woff",
                "ttf" => "truetype",
                _ => "opentype",
            };
            css.push_str(&format!(
                "@font-face{{font-family:\"Bookerly\";src:url(\"/web/reader-font/{}\") format(\"{}\");font-weight:{};font-style:{};font-display:swap}}",
                crate::harbinger::url_encode(&filename),
                format,
                weight,
                style
            ));
            break;
        }
    }
    css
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

pub(crate) fn books_style() -> &'static str {
    r#"body{margin:0;background:#0b1020;color:#f9fafb;font:16px system-ui,sans-serif}.books-page{max-width:1180px;margin:0 auto;padding:1.5rem 1rem 4rem}.books-header a{color:#93c5fd;text-decoration:none}.books-header h1{margin:.6rem 0 .2rem;font-size:1.7rem}.books-header p{margin:0;color:#9ca3af}.books-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(9rem,1fr));gap:.9rem;margin-top:1.4rem}.media-card{position:relative;display:block;border-radius:.6rem;background:rgba(31,41,55,.3);padding:.7rem;color:inherit;text-decoration:none}.media-card-artwork{position:relative}.media-card-cover{display:block;width:100%;aspect-ratio:1/2}.media-card-book .media-card-cover{aspect-ratio:1/1}.media-card-ebook .media-card-cover{aspect-ratio:2/3}.media-card-cover img{display:block;width:100%;height:100%;border-radius:.35rem;object-fit:cover;background:#111827}.media-cover-placeholder{display:grid;place-items:center;width:100%;height:100%;border-radius:.35rem;background:linear-gradient(135deg,#1e3a8a,#312e81);font-size:.8rem;line-height:1.25;text-align:center;padding:.5rem}.media-card-info{display:grid;gap:.15rem;padding-top:.55rem;color:inherit;text-decoration:none}.media-card-title{overflow:hidden;white-space:nowrap;text-overflow:ellipsis;font-weight:600}.media-card-subtitle,.media-card-details{overflow:hidden;white-space:nowrap;text-overflow:ellipsis;color:#9ca3af;font-size:.78rem}.media-card-menu{position:absolute;right:.8rem;top:.8rem}.media-card-menu summary{list-style:none;cursor:pointer;padding:.2rem .35rem;border-radius:.3rem;background:rgba(17,24,39,.82);color:#e5e7eb}.media-card-menu-items{position:absolute;right:0;z-index:5;display:none;min-width:10rem;padding:.35rem;border:1px solid #374151;border-radius:.45rem;background:#111827}.media-card-menu[open] .media-card-menu-items{display:grid}.media-card-menu-items button{text-align:left;padding:.4rem .5rem;border:0;border-radius:.3rem;background:none;color:#e5e7eb;cursor:pointer}.media-card-menu-items button:hover{background:#1f2937}.media-card-unwatched{position:absolute;right:0;top:0;z-index:2;padding:.2rem .4rem;border-radius:0 0 0 .35rem;background:rgba(17,24,39,.8);font-size:.85rem;font-weight:700}.empty-state{grid-column:1/-1;color:#9ca3af}"#
}

fn reader_style() -> &'static str {
    r#":root{color-scheme:dark}html,body.reader-body{height:100%}body.reader-body{margin:0;overflow:hidden;background:#0b1020;color:#e5e7eb;font:16px system-ui,sans-serif}.reader-page{height:100vh;display:flex;flex-direction:column;overflow:hidden;background:radial-gradient(ellipse at 50% -20%,#1b3151 0,transparent 42rem),#0b1020}.reader-bar{flex:0 0 auto;position:relative;z-index:30;display:flex;align-items:center;justify-content:space-between;gap:.8rem;flex-wrap:wrap;padding:.55rem .8rem;border-bottom:1px solid #263244;background:rgba(11,16,32,.94)}.reader-bar-info{display:flex;align-items:center;gap:.7rem;min-width:0}.reader-back{display:grid;place-items:center;width:2.2rem;height:2.2rem;border:1px solid #374151;border-radius:.5rem;color:#e5e7eb;text-decoration:none;font-size:1.2rem;flex:0 0 auto}.reader-back:hover{background:#1f2937}.reader-heading{display:grid;min-width:0}.reader-heading strong{overflow:hidden;text-overflow:ellipsis;white-space:nowrap;font-size:.95rem}.reader-heading span{overflow:hidden;text-overflow:ellipsis;white-space:nowrap;color:#9ca3af;font-size:.75rem}.reader-controls{display:flex;align-items:center;gap:.4rem;flex-wrap:wrap}.reader-controls button,.reader-controls select{box-sizing:border-box;min-height:2.2rem;border:1px solid #374151;border-radius:.45rem;background:#111827;color:#e5e7eb;font:inherit;font-size:.78rem;cursor:pointer}.reader-controls button{padding:.35rem .6rem}.reader-controls button:hover{background:#1f2937}.reader-page-label{min-width:4.5rem;text-align:center;color:#9ca3af;font-size:.75rem;font-variant-numeric:tabular-nums}.reader-icon-button{display:grid;place-items:center;width:2.35rem!important;height:2.35rem;min-height:2.35rem!important;padding:0!important;font-size:1rem!important}.reader-icon-button svg{display:block}.reader-icon-button span{line-height:1}.reader-aa{font-family:Georgia,serif;font-size:1rem;font-weight:700}.reader-meter{flex:0 0 3px;height:3px;background:#1f2937}.reader-meter span{display:block;height:100%;background:#3b82f6;transition:width .2s}.reader-frame{flex:1 1 auto;min-height:0;display:flex;padding:2rem 4.5rem;box-sizing:border-box}.reader-viewport{flex:1;min-width:0;height:100%;overflow:hidden;position:relative;padding:0}.book-content{width:100%;height:100%;column-width:100%;column-gap:48px;column-fill:auto;font-size:var(--reader-font-size,1.125rem);line-height:1.75;font-family:var(--reader-font-family,"Bookerly","Literata",Georgia,"Times New Roman",serif);overflow-wrap:anywhere}.book-content p,.book-content div,.book-content section{margin:0 0 1em}.book-content img{max-width:100%;height:auto;border-radius:.35rem}.book-content h1,.book-content h2,.book-content h3{line-height:1.25;margin:1.4em 0 .6em}.book-content h1:first-child,.book-content h2:first-child,.book-content h3:first-child{margin-top:0}.book-content blockquote{margin:1em 0;padding-left:1rem;border-left:3px solid #475569;color:#cbd5e1}.book-content a{color:#93c5fd}.reader-arrow{position:fixed;top:50%;transform:translateY(-50%);z-index:20;display:grid;place-items:center;width:2.8rem;height:4.4rem;border:1px solid #374151;border-radius:.7rem;background:rgba(17,24,39,.9);color:#e5e7eb;cursor:pointer;font:inherit;font-size:2.2rem;line-height:1;backdrop-filter:blur(8px)}.reader-arrow:hover{background:#1f2937}.reader-arrow-left{left:.7rem}.reader-arrow-right{right:.7rem}.reader-arrow:disabled{opacity:.25;cursor:default}.reader-bookmarks{position:fixed;right:1rem;bottom:1rem;z-index:35;width:min(20rem,calc(100vw - 2rem));max-height:50vh;overflow:auto;padding:.65rem .8rem;border:1px solid #374151;border-radius:.6rem;background:rgba(11,16,32,.96);color:#cbd5e1;box-shadow:0 12px 40px rgba(0,0,0,.45)}.reader-bookmarks summary{cursor:pointer;color:#93c5fd}.bookmark-list{padding-left:1.2rem}.bookmark-list li{margin:.35rem 0}.bookmark-list a{color:#93c5fd;text-decoration:none}.button-quiet{border:0;background:none;color:#9ca3af;cursor:pointer}.sr-only{position:absolute;width:1px;height:1px;padding:0;margin:-1px;overflow:hidden;clip:rect(0,0,0,0);white-space:nowrap;border:0}.reader-dialog{position:fixed;inset:0;width:min(680px,calc(100vw - 2rem));max-height:calc(100vh - 2rem);margin:auto;padding:1.25rem;overflow:auto;color:#f9fafb;border:1px solid #4b5563;border-radius:.75rem;background:#111827}.reader-dialog::backdrop{background:rgba(0,0,0,.72)}.reader-dialog h2{margin:0 2.5rem .9rem 0}.reader-dialog-close{position:absolute;top:.65rem;right:.65rem;display:grid;place-items:center;width:2.3rem;height:2.3rem;border:1px solid #4b5563;border-radius:.4rem;color:#e5e7eb;background:#1f2937;font:inherit;font-size:1.1rem;cursor:pointer}.reader-dialog-label{margin:1rem 0 .45rem;color:#9ca3af;font-size:.72rem;font-weight:700;letter-spacing:.08em;text-transform:uppercase}.font-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(13rem,1fr));gap:.5rem;max-height:48vh;overflow:auto;padding:.15rem}.font-choice{display:grid;gap:.2rem;padding:.65rem .75rem;border:1px solid #374151;border-radius:.5rem;color:#e5e7eb;background:#0b1020;text-align:left;cursor:pointer;font:inherit}.font-choice:hover{border-color:#64748b}.font-choice.is-selected{border-color:#3b82f6;background:rgba(37,99,235,.18)}.font-choice-name{font-family:system-ui,sans-serif;font-size:.7rem;color:#9ca3af}.font-choice-sample{font-size:1.05rem;line-height:1.4}.reader-add-bookmark{display:inline-flex;align-items:center;min-height:2.5rem;padding:0 .9rem;border:1px solid #374151;border-radius:.5rem;background:#111827;color:#e5e7eb;font:inherit;cursor:pointer}.reader-size-controls{display:flex;align-items:center;gap:.7rem}.reader-size-controls span{min-width:4rem;text-align:center;color:#cbd5e1;font-variant-numeric:tabular-nums}.reader-dialog-actions{display:flex;justify-content:flex-end;margin:1.2rem 0 0}.reader-dialog-actions button{min-height:2.6rem;padding:0 1.1rem;border:0;border-radius:.45rem;background:#2563eb;color:#fff;font:inherit;font-weight:700;cursor:pointer}.chapter-list{display:grid;gap:.25rem;max-height:60vh;overflow:auto}.chapter-link{display:flex;gap:.7rem;padding:.55rem .65rem;border-radius:.4rem;color:#cbd5e1;text-decoration:none}.chapter-link:hover{background:#1f2937}.chapter-link.is-current{background:#1e3a8a;color:#fff}.chapter-number{min-width:2rem;color:#9ca3af;text-align:right}.chapter-link.is-current .chapter-number{color:#bfdbfe}@media(max-width:760px){.reader-frame{padding:1rem 1rem 6rem}.reader-arrow{top:auto;bottom:1rem;width:3rem;height:3rem;font-size:1.7rem}.reader-arrow-left{left:1rem}.reader-arrow-right{right:1rem}.reader-bar-info{width:100%}.reader-controls{width:100%;justify-content:flex-start}.reader-heading strong{white-space:normal}.reader-bookmarks{bottom:4.5rem}.reader-dialog{padding:1rem}.font-grid{grid-template-columns:1fr}}"#
}

fn reader_script() -> &'static str {
    r#"(function(){
  const root = document.getElementById("book-reader");
  if (!root) return;
  const viewport = root.querySelector("[data-reader-viewport]");
  const content = root.querySelector("[data-reader-content]");
  if (!viewport || !content) return;
  const generation = (window.__mplexBookGeneration = (Number(window.__mplexBookGeneration) || 0) + 1);
  const itemId = root.dataset.itemId;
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
      item_id: itemId,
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
    if (charOffset > 0) {
      const target = pageForCharOffset(charOffset);
      if (target > 0 || ratio <= 0) return target;
    }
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
  const familyKey = "harbingerReaderFontFamily";
  const fontChoices = [...root.querySelectorAll("[data-font-key]")];
  const fontDialog = document.getElementById("reader-font-dialog");
  const chapterDialog = document.getElementById("reader-chapter-dialog");
  const bookmarkDialog = document.getElementById("reader-bookmark-dialog");
  const applyFamily = value => {
    const chosen = fontChoices.find(choice => choice.dataset.fontKey === value) || fontChoices[0];
    if (!chosen) return;
    const anchor = charOffsetAtPoint();
    document.documentElement.style.setProperty("--reader-font-family", chosen.dataset.fontCss);
    try { localStorage.setItem(familyKey, chosen.dataset.fontKey); } catch (_) {}
    fontChoices.forEach(choice => choice.classList.toggle("is-selected", choice === chosen));
    requestAnimationFrame(() => repaginate(anchor));
  };
  const applyFont = value => {
    const anchor = charOffsetAtPoint();
    const size = Math.min(36, Math.max(14, Math.round(value)));
    document.documentElement.style.setProperty("--reader-font-size", size + "px");
    try { localStorage.setItem(fontKey, String(size)); } catch (_) {}
    const label = root.querySelector("[data-font-size-value]");
    if (label) label.textContent = size + " px";
    requestAnimationFrame(() => repaginate(anchor));
  };
  const storedFont = () => {
    try { return Number(localStorage.getItem(fontKey)) || 18; } catch (_) { return 18; }
  };
  applyFont(storedFont());
  let storedFamily = "bookerly";
  try { storedFamily = localStorage.getItem(familyKey) || "bookerly"; } catch (_) {}
  applyFamily(storedFamily);
  fontChoices.forEach(choice => choice.addEventListener("click", () => applyFamily(choice.dataset.fontKey)));
  const openDialog = dialog => {
    if (!dialog || dialog.open) return;
    dialog.showModal();
  };
  const bindDialog = dialog => {
    if (!dialog) return;
    dialog.querySelector(".reader-dialog-close")?.addEventListener("click", () => dialog.close());
    dialog.addEventListener("click", event => {
      if (event.target === dialog) dialog.close();
    });
  };
  bindDialog(fontDialog);
  bindDialog(chapterDialog);
  bindDialog(bookmarkDialog);
  root.querySelector("[data-reader-font]")?.addEventListener("click", () => openDialog(fontDialog));
  root.querySelector("[data-reader-chapters]")?.addEventListener("click", () => openDialog(chapterDialog));
  root.querySelector("[data-reader-bookmarks]")?.addEventListener("click", () => openDialog(bookmarkDialog));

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
  const readToggle = root.querySelector("[data-book-read-toggle]");
  if (readToggle) readToggle.addEventListener("click", async () => {
    const finished = root.dataset.finished !== "1";
    await fetch("/web/book-progress", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        item_id: itemId,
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
      body: JSON.stringify({ item_id: itemId, chapter, char_offset: charOffset, offset: pageRatio(), label })
    });
    window.__mplexRefresh();
  });
  root.querySelectorAll("[data-book-bookmark-delete]").forEach(button => {
    button.addEventListener("click", async () => {
      await fetch("/web/book-bookmarks/delete", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ item_id: itemId, id: button.dataset.bookBookmarkDelete })
      });
      window.__mplexRefresh();
    });
  });
})();"#
}
