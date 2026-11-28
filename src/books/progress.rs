use crate::harbinger::{AppState, USER_ID};
use axum::http::{header, HeaderMap};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    time::{SystemTime, UNIX_EPOCH},
};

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
    let Ok(mut statement) = db.prepare(
        "SELECT book_key, chapter, char_offset, offset_ratio, percent, finished
           FROM book_reading_progress WHERE user_id = ?1",
    ) else {
        return HashMap::new();
    };
    let Ok(rows) = statement.query_map([user_id], |row| {
        Ok((
            row.get::<_, String>(0)?,
            ReadingProgress {
                chapter: row.get::<_, i64>(1)?.max(0) as usize,
                char_offset: row.get::<_, i64>(2)?.max(0) as usize,
                offset: row.get::<_, f64>(3)?.clamp(0.0, 1.0),
                percent: row.get::<_, f64>(4)?.clamp(0.0, 1.0),
                finished: row.get::<_, bool>(5)?,
            },
        ))
    }) else {
        return HashMap::new();
    };
    rows.filter_map(Result::ok).collect()
}

pub(crate) fn get_progress(
    state: &AppState,
    user_id: &str,
    book_key: &str,
) -> Option<ReadingProgress> {
    state
        .db
        .lock()
        .ok()?
        .query_row(
            "SELECT chapter, char_offset, offset_ratio, percent, finished
               FROM book_reading_progress WHERE user_id = ?1 AND book_key = ?2",
            (user_id, book_key),
            |row| {
                Ok(ReadingProgress {
                    chapter: row.get::<_, i64>(0)?.max(0) as usize,
                    char_offset: row.get::<_, i64>(1)?.max(0) as usize,
                    offset: row.get::<_, f64>(2)?.clamp(0.0, 1.0),
                    percent: row.get::<_, f64>(3)?.clamp(0.0, 1.0),
                    finished: row.get::<_, bool>(4)?,
                })
            },
        )
        .ok()
}

pub(crate) fn save_progress(
    state: &AppState,
    user_id: &str,
    book_key: &str,
    chapter: usize,
    char_offset: usize,
    offset: f64,
    percent: f64,
    finished: Option<bool>,
) -> Result<(), ()> {
    let db = state.db.lock().map_err(|_| ())?;
    db.execute(
        "INSERT INTO book_reading_progress
             (user_id, book_key, chapter, char_offset, offset_ratio, percent, finished, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, COALESCE(?7, 0), ?8)
         ON CONFLICT(user_id, book_key) DO UPDATE SET
             chapter = excluded.chapter,
             char_offset = excluded.char_offset,
             offset_ratio = excluded.offset_ratio,
             percent = excluded.percent,
             finished = COALESCE(?7, book_reading_progress.finished),
             updated_at = excluded.updated_at",
        (
            user_id,
            book_key,
            chapter as i64,
            char_offset as i64,
            offset.clamp(0.0, 1.0),
            percent.clamp(0.0, 1.0),
            finished.map(|finished| if finished { 1 } else { 0 }),
            now_seconds(),
        ),
    )
    .map(|_| ())
    .map_err(|_| ())
}

pub(crate) fn set_finished(
    state: &AppState,
    user_id: &str,
    book_key: &str,
    finished: bool,
) -> Result<(), ()> {
    let db = state.db.lock().map_err(|_| ())?;
    db.execute(
        "INSERT INTO book_reading_progress
             (user_id, book_key, chapter, char_offset, offset_ratio, percent, finished, updated_at)
         VALUES (?1, ?2, 0, 0, 0, CASE WHEN ?3 THEN 1 ELSE 0 END, ?3, ?4)
         ON CONFLICT(user_id, book_key) DO UPDATE SET
             finished = excluded.finished,
             percent = CASE WHEN excluded.finished = 1 THEN 1 ELSE book_reading_progress.percent END,
             updated_at = excluded.updated_at",
        (user_id, book_key, finished, now_seconds()),
    )
    .map(|_| ())
    .map_err(|_| ())
}

pub(crate) fn bookmarks(state: &AppState, user_id: &str, book_key: &str) -> Vec<Bookmark> {
    let Ok(db) = state.db.lock() else {
        return Vec::new();
    };
    let Ok(mut statement) = db.prepare(
        "SELECT id, chapter, char_offset, offset_ratio, label
           FROM book_bookmarks
          WHERE user_id = ?1 AND book_key = ?2
          ORDER BY chapter, offset_ratio, created_at",
    ) else {
        return Vec::new();
    };
    let Ok(rows) = statement.query_map((user_id, book_key), |row| {
        Ok(Bookmark {
            id: row.get(0)?,
            chapter: row.get::<_, i64>(1)?.max(0) as usize,
            char_offset: row.get::<_, i64>(2)?.max(0) as usize,
            offset: row.get::<_, f64>(3)?.clamp(0.0, 1.0),
            label: row.get(4)?,
        })
    }) else {
        return Vec::new();
    };
    rows.filter_map(Result::ok).collect()
}

pub(crate) fn add_bookmark(
    state: &AppState,
    user_id: &str,
    book_key: &str,
    chapter: usize,
    char_offset: usize,
    offset: f64,
    label: &str,
) -> Option<String> {
    let offset = (offset.clamp(0.0, 1.0) * 10_000.0).round() / 10_000.0;
    let created_at = now_seconds();
    let id = format!(
        "{:x}",
        Sha256::digest(format!(
            "{user_id}\n{book_key}\n{chapter}\n{char_offset}\n{offset}\n{created_at}"
        ))
    );
    let id = id.chars().take(24).collect::<String>();
    let db = state.db.lock().ok()?;
    db.execute(
        "INSERT OR IGNORE INTO book_bookmarks
             (id, user_id, book_key, chapter, char_offset, offset_ratio, label, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        (
            id.as_str(),
            user_id,
            book_key,
            chapter as i64,
            char_offset as i64,
            offset,
            label,
            created_at,
        ),
    )
    .ok()?;
    db.query_row(
        "SELECT id FROM book_bookmarks
          WHERE user_id = ?1 AND book_key = ?2 AND chapter = ?3 AND offset_ratio = ?4",
        (user_id, book_key, chapter as i64, offset),
        |row| row.get::<_, String>(0),
    )
    .ok()
}

pub(crate) fn delete_bookmark(
    state: &AppState,
    user_id: &str,
    book_key: &str,
    id: &str,
) -> Result<(), ()> {
    state
        .db
        .lock()
        .map_err(|_| ())?
        .execute(
            "DELETE FROM book_bookmarks WHERE id = ?1 AND user_id = ?2 AND book_key = ?3",
            (id, user_id, book_key),
        )
        .map(|_| ())
        .map_err(|_| ())
}

fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}
