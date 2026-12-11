use super::catalog::Book;
use crate::clock::now_seconds;
use crate::harbinger::{AppState, USER_ID};
use axum::http::{header, HeaderMap};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::collections::HashMap;

#[derive(Clone, Debug, Default)]
pub(crate) struct ReadingProgress {
    pub(crate) chapter: usize,
    pub(crate) char_offset: usize,
    pub(crate) offset: f64,
    pub(crate) percent: f64,
    pub(crate) finished: bool,
}

#[derive(Clone, Debug)]
pub(crate) struct Bookmark {
    pub(crate) id: String,
    pub(crate) chapter: usize,
    pub(crate) char_offset: usize,
    pub(crate) offset: f64,
    pub(crate) label: String,
}

pub(crate) fn web_user_id(state: &AppState, headers: &HeaderMap) -> String {
    let token = headers
        .get(header::COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(|cookie| {
            cookie
                .split(';')
                .find_map(|part| part.trim().strip_prefix("harbinger_session="))
        });
    let Some(token) = token else {
        return USER_ID.to_owned();
    };
    let token_hash = format!("{:x}", Sha256::digest(token.as_bytes()));
    let now = now_seconds();
    state
        .db
        .lock()
        .ok()
        .and_then(|db| {
            db.query_row(
                "SELECT COALESCE(user_id, ?1) FROM web_sessions WHERE token_hash = ?2 AND expires_at > ?3",
                (USER_ID, &token_hash, now),
                |row| row.get::<_, String>(0),
            )
            .ok()
        })
        .unwrap_or_else(|| USER_ID.to_owned())
}

pub(crate) fn progress_map(state: &AppState, user_id: &str) -> HashMap<String, ReadingProgress> {
    let Ok(db) = state.db.lock() else {
        return HashMap::new();
    };
    crate::progress::index_map(&db, user_id)
        .into_iter()
        .map(|(key, progress)| (key, reading_progress(progress)))
        .collect()
}

/// The shared index row in the reader's locator shape.
fn reading_progress(progress: crate::progress::ItemProgress) -> ReadingProgress {
    ReadingProgress {
        chapter: progress.chapter.unwrap_or_default().max(0) as usize,
        char_offset: progress.char_offset.unwrap_or_default().max(0) as usize,
        offset: progress.offset_ratio.unwrap_or_default().clamp(0.0, 1.0),
        percent: progress.percent.unwrap_or_default().clamp(0.0, 1.0),
        finished: progress.watched,
    }
}

pub(crate) fn get_progress(
    state: &AppState,
    user_id: &str,
    book_key: &str,
) -> Option<ReadingProgress> {
    let db = state.db.lock().ok()?;
    let progress = crate::progress::index_get(&db, user_id, book_key)?;
    Some(reading_progress(progress))
}

pub(crate) fn save_progress(
    state: &AppState,
    book: &Book,
    user_id: &str,
    chapter: usize,
    char_offset: usize,
    offset: f64,
    percent: f64,
    finished: Option<bool>,
) -> Result<(), ()> {
    let db = state.db.lock().map_err(|_| ())?;
    let existing = crate::progress::index_get(&db, user_id, &book.key).unwrap_or_default();
    drop(db);
    let finished = finished.unwrap_or(existing.watched);
    let now = now_seconds();
    let progress = crate::progress::ItemProgress {
        finished_at: finished.then(|| existing.finished_at.unwrap_or(now)),
        updated_at: now,
        watched: finished,
        chapter: Some(chapter as i64),
        char_offset: Some(char_offset as i64),
        offset_ratio: Some(offset.clamp(0.0, 1.0)),
        percent: Some(percent.clamp(0.0, 1.0)),
        ..Default::default()
    };
    let dir = super::metadata::sidecar_dir(state, book);
    crate::progress::save(state, &dir, user_id, &book.key, &progress)
}

pub(crate) fn set_finished(
    state: &AppState,
    book: &Book,
    user_id: &str,
    finished: bool,
) -> Result<(), ()> {
    let db = state.db.lock().map_err(|_| ())?;
    let existing = crate::progress::index_get(&db, user_id, &book.key).unwrap_or_default();
    drop(db);
    let now = now_seconds();
    // Marking a book unread is a reset, matching the ABS client's "reset
    // progress": the card must read 0% and the work must leave Continue
    // Reading. Marking it read keeps its position and records 100%.
    let progress = crate::progress::ItemProgress {
        finished_at: finished.then(|| existing.finished_at.unwrap_or(now)),
        updated_at: now,
        watched: finished,
        percent: Some(if finished { 1.0 } else { 0.0 }),
        chapter: if finished { existing.chapter } else { Some(0) },
        char_offset: if finished { existing.char_offset } else { Some(0) },
        offset_ratio: if finished { existing.offset_ratio } else { Some(0.0) },
        ..Default::default()
    };
    let dir = super::metadata::sidecar_dir(state, book);
    crate::progress::save(state, &dir, user_id, &book.key, &progress)
}

/// Hide a started book from the Continue Reading shelf without changing its
/// saved position (mirrors the video "Remove from Continue Watching" action).
pub(crate) fn set_hidden_from_continue(
    state: &AppState,
    book: &Book,
    user_id: &str,
    hidden: bool,
) -> Result<(), ()> {
    let db = state.db.lock().map_err(|_| ())?;
    let Some(mut progress) = crate::progress::index_get(&db, user_id, &book.key) else {
        // Nothing has been started, so there is nothing to hide.
        return Ok(());
    };
    drop(db);
    progress.hidden_from_continue = hidden;
    progress.updated_at = now_seconds();
    let dir = super::metadata::sidecar_dir(state, book);
    crate::progress::save(state, &dir, user_id, &book.key, &progress)
}

/// One stored bookmark in the sidecar record's per-user map.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct StoredBookmark {
    id: String,
    chapter: usize,
    #[serde(rename = "charOffset")]
    char_offset: usize,
    offset: f64,
    label: String,
    #[serde(rename = "createdAt")]
    created_at: i64,
}

impl From<StoredBookmark> for Bookmark {
    fn from(entry: StoredBookmark) -> Self {
        Bookmark {
            id: entry.id,
            chapter: entry.chapter,
            char_offset: entry.char_offset,
            offset: entry.offset,
            label: entry.label,
        }
    }
}

/// The book's sidecar record with the per-user `bookmarks` map in place.
///
/// The sidecar `metadata.json` is the only home for bookmarks
/// (@rules.bookorbit.ebook_bookmarks). A record written before that shipped
/// migrates its legacy `book_bookmarks` rows in once, on first access, so no
/// bookmark is ever invisible; the startup migration drops the table.
fn bookmarks_record(state: &AppState, book: &Book) -> Option<serde_json::Value> {
    let dir = super::metadata::sidecar_dir(state, book);
    let mut record = super::metadata::read(&dir).unwrap_or_else(|| serde_json::json!({}));
    if record.get("bookmarks").is_some() {
        return Some(record);
    }
    let legacy = legacy_bookmark_rows(state, book);
    if legacy.is_empty() {
        // Nothing to migrate; an absent map is not worth creating a record for.
        return Some(record);
    }
    let mut map = serde_json::Map::new();
    for (user_id, entry) in legacy {
        let value = serde_json::to_value(&entry).ok()?;
        map.entry(user_id.clone()).or_insert_with(|| serde_json::json!([]));
        if let Some(list) = map
            .get_mut(&user_id)
            .and_then(|entries| entries.as_array_mut())
        {
            list.push(value);
        }
    }
    record
        .as_object_mut()?
        .insert("bookmarks".to_owned(), serde_json::Value::Object(map));
    let _ = super::metadata::write(&dir, &record);
    Some(record)
}

/// The rows this book still has in the retired `book_bookmarks` table, if a
/// pre-migration database still carries it.
fn legacy_bookmark_rows(state: &AppState, book: &Book) -> Vec<(String, StoredBookmark)> {
    let Ok(db) = state.db.lock() else {
        return Vec::new();
    };
    let exists: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'book_bookmarks')",
            [],
            |row| row.get(0),
        )
        .unwrap_or(false);
    if !exists {
        return Vec::new();
    }
    let Ok(mut statement) = db.prepare(
        "SELECT user_id, id, chapter, char_offset, offset_ratio, label, created_at
           FROM book_bookmarks WHERE book_key = ?1
           ORDER BY chapter, offset_ratio, created_at",
    ) else {
        return Vec::new();
    };
    let Ok(rows) = statement.query_map([book.key.as_str()], |row| {
        Ok((
            row.get::<_, String>(0)?,
            StoredBookmark {
                id: row.get(1)?,
                chapter: row.get::<_, i64>(2)?.max(0) as usize,
                char_offset: row.get::<_, i64>(3)?.max(0) as usize,
                offset: row.get::<_, f64>(4)?.clamp(0.0, 1.0),
                label: row.get(5)?,
                created_at: row.get(6)?,
            },
        ))
    }) else {
        return Vec::new();
    };
    rows.filter_map(Result::ok).collect()
}

/// Retire the `book_bookmarks` table (@rules.bookorbit.ebook_bookmarks):
/// migrate every book's rows into its sidecar record, then drop the table.
/// A no-op on databases that never had it. Runs in the background at startup
/// once the book catalog is warm; first access migrates a book early.
pub(crate) async fn migrate_legacy_bookmarks(state: &AppState) {
    let table_exists = {
        let Ok(db) = state.db.lock() else {
            return;
        };
        db.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'book_bookmarks')",
            [],
            |row| row.get(0),
        )
        .unwrap_or(false)
    };
    if !table_exists {
        return;
    }
    let catalog = super::catalog::Catalog::load_async(state).await;
    for book in catalog.books.iter() {
        let _ = bookmarks_record(state, book);
    }
    if let Ok(db) = state.db.lock() {
        let _ = db.execute("DROP TABLE book_bookmarks", []);
    }
}

pub(crate) fn bookmarks(state: &AppState, book: &Book, user_id: &str) -> Vec<Bookmark> {
    let Some(record) = bookmarks_record(state, book) else {
        return Vec::new();
    };
    let Some(entries) = record
        .get("bookmarks")
        .and_then(|bookmarks| bookmarks.get(user_id))
        .and_then(serde_json::Value::as_array)
    else {
        return Vec::new();
    };
    let mut stored: Vec<StoredBookmark> = entries
        .iter()
        .filter_map(|entry| serde_json::from_value::<StoredBookmark>(entry.clone()).ok())
        .collect();
    stored.sort_by(|left, right| {
        left.chapter
            .cmp(&right.chapter)
            .then_with(|| left.offset.partial_cmp(&right.offset).unwrap_or(Ordering::Equal))
            .then_with(|| left.created_at.cmp(&right.created_at))
    });
    stored.into_iter().map(Bookmark::from).collect()
}

pub(crate) fn add_bookmark(
    state: &AppState,
    book: &Book,
    user_id: &str,
    chapter: usize,
    char_offset: usize,
    offset: f64,
    label: &str,
) -> Option<String> {
    let dir = super::metadata::sidecar_dir(state, book);
    let mut record = bookmarks_record(state, book)?;
    let offset = (offset.clamp(0.0, 1.0) * 10_000.0).round() / 10_000.0;
    let created_at = now_seconds();
    let bookmarks = record
        .as_object_mut()?
        .entry("bookmarks".to_owned())
        .or_insert_with(|| serde_json::json!({}));
    let entries = bookmarks
        .as_object_mut()?
        .entry(user_id.to_owned())
        .or_insert_with(|| serde_json::json!([]));
    let list = entries.as_array_mut()?;
    // A second bookmark at the same locator collapses into the first, exactly
    // as the old UNIQUE(user, book, chapter, offset_ratio) constraint did.
    if let Some(existing) = list.iter().find(|entry| {
        entry.get("chapter").and_then(serde_json::Value::as_u64) == Some(chapter as u64)
            && (entry
                .get("offset")
                .and_then(serde_json::Value::as_f64)
                .unwrap_or_default()
                - offset)
                .abs()
                < 0.00005
    }) {
        return existing
            .get("id")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned);
    }
    let id = format!(
        "{:x}",
        Sha256::digest(format!(
            "{user_id}\n{}\n{chapter}\n{char_offset}\n{offset}\n{created_at}",
            book.key
        ))
    );
    let id = id.chars().take(24).collect::<String>();
    list.push(serde_json::json!({
        "id": id,
        "chapter": chapter,
        "charOffset": char_offset,
        "offset": offset,
        "label": label,
        "createdAt": created_at,
    }));
    super::metadata::write(&dir, &record).ok()?;
    Some(id)
}

pub(crate) fn delete_bookmark(
    state: &AppState,
    book: &Book,
    user_id: &str,
    id: &str,
) -> Result<(), ()> {
    let dir = super::metadata::sidecar_dir(state, book);
    let mut record = bookmarks_record(state, book).ok_or(())?;
    if let Some(entries) = record
        .get_mut("bookmarks")
        .and_then(|bookmarks| bookmarks.get_mut(user_id))
        .and_then(|entries| entries.as_array_mut())
    {
        entries.retain(|entry| entry.get("id").and_then(serde_json::Value::as_str) != Some(id));
    }
    super::metadata::write(&dir, &record).map_err(|_| ())
}
