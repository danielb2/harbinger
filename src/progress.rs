//! One progress mechanism for every media kind
//! (`@rules.harbinger.media_progress_portable`): the durable home is
//! `progress.json` in the item's sidecar directory — a per-user map written
//! atomically on every save — and the `watch_progress` table is the local
//! index for fast shelf and grid queries. Each kind resolves its own sidecar
//! directory and calls into this module; the storage, reconciliation, and
//! index mechanics live here once, not per kind.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

/// The sidecar file holding one item's per-user progress map.
pub(crate) const PROGRESS_FILE: &str = "progress.json";

/// One user's position and completion state for one item. Playback kinds
/// (movies, TV, audiobooks) fill position/duration/watched; reading kinds
/// (ebooks) fill the locator fields. Fields that do not apply keep their
/// default and are stored as NULL in the index.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct ItemProgress {
    #[serde(default)]
    pub position_ms: i64,
    #[serde(default)]
    pub duration_ms: Option<i64>,
    #[serde(default)]
    pub watched: bool,
    #[serde(default)]
    pub hidden_from_continue: bool,
    #[serde(default)]
    pub finished_at: Option<i64>,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default)]
    pub chapter: Option<i64>,
    #[serde(default)]
    pub char_offset: Option<i64>,
    #[serde(default)]
    pub offset_ratio: Option<f64>,
    #[serde(default)]
    pub percent: Option<f64>,
}

/// Read one item's `progress.json` sidecar. A missing or unreadable file is
/// an empty map, never an error: the index still serves reads.
pub(crate) fn read_sidecar(dir: &Path) -> HashMap<String, ItemProgress> {
    let Ok(bytes) = std::fs::read(dir.join(PROGRESS_FILE)) else {
        return HashMap::new();
    };
    serde_json::from_slice(&bytes).unwrap_or_default()
}

/// Serializes sidecar read-modify-writes across threads: a reader that
/// flushes several positions in one second must not interleave with itself
/// or with another user's save.
static SIDECAR_WRITE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
static SIDECAR_TEMP_SEQUENCE: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

/// Atomically write one user's progress into the item's `progress.json`,
/// preserving every other user's entry: a same-directory temporary file,
/// then a rename, so a reader never observes a partial write.
pub(crate) fn write_sidecar(
    dir: &Path,
    user_id: &str,
    progress: &ItemProgress,
) -> std::io::Result<()> {
    let _guard = SIDECAR_WRITE_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut all = read_sidecar(dir);
    all.insert(user_id.to_owned(), progress.clone());
    write_sidecar_map(dir, &all)
}

/// Remove one user's progress record from the item's `progress.json`,
/// preserving every other user's entry. The reset ("mark unread") paths
/// call this alongside the index-row delete: the durable home must lose
/// the record too, or the next catalog rebuild re-seeds the index row
/// from it and silently undoes the reset
/// (@rules.harbinger.media_progress_portable).
pub(crate) fn remove_sidecar_entry(dir: &Path, user_id: &str) -> std::io::Result<()> {
    let _guard = SIDECAR_WRITE_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut all = read_sidecar(dir);
    if all.remove(user_id).is_none() {
        // Nothing to remove; leave the file untouched.
        return Ok(());
    }
    write_sidecar_map(dir, &all)
}

/// The atomic write mechanism shared by [`write_sidecar`] and
/// [`remove_sidecar_entry`]: a unique temp name per write — two processes
/// sharing the directory (the upgrade path runs them briefly side by side)
/// must not rename each other's temp file away mid-write; a lost rename
/// was a 500 on save. A failed write or rename leaves no stray temp file
/// behind: the directory only ever holds progress.json plus this write's
/// temp.
fn write_sidecar_map(dir: &Path, all: &HashMap<String, ItemProgress>) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let temp = dir.join(format!(
        "{PROGRESS_FILE}.tmp.{}.{}",
        std::process::id(),
        SIDECAR_TEMP_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    let bytes = serde_json::to_vec_pretty(all)
        .map_err(|error| std::io::Error::other(error.to_string()))?;
    if let Err(error) = std::fs::write(&temp, bytes) {
        let _ = std::fs::remove_file(&temp);
        return Err(error);
    }
    if let Err(error) = std::fs::rename(&temp, dir.join(PROGRESS_FILE)) {
        let _ = std::fs::remove_file(&temp);
        return Err(error);
    }
    Ok(())
}

/// Map the ten `watch_progress` progress columns of one row into an
/// `ItemProgress`, starting at `column` so callers can place a leading
/// key column (user id or media key) before them. The column order is the
/// order every index query selects them in.
fn progress_from_row(row: &rusqlite::Row<'_>, column: usize) -> rusqlite::Result<ItemProgress> {
    Ok(ItemProgress {
        position_ms: row.get(column)?,
        duration_ms: row.get(column + 1)?,
        watched: row.get(column + 2)?,
        hidden_from_continue: row.get(column + 3)?,
        finished_at: row.get(column + 4)?,
        updated_at: row.get(column + 5)?,
        chapter: row.get(column + 6)?,
        char_offset: row.get(column + 7)?,
        offset_ratio: row.get(column + 8)?,
        percent: row.get(column + 9)?,
    })
}

/// The shared index row for one user and item.
pub(crate) fn index_get(
    db: &rusqlite::Connection,
    user_id: &str,
    media_key: &str,
) -> Option<ItemProgress> {
    db.query_row(
        "SELECT position_ms, duration_ms, watched, hidden_from_continue, finished_at, updated_at,
                chapter, char_offset, offset_ratio, percent
           FROM watch_progress WHERE user_id = ?1 AND media_key = ?2",
        (user_id, media_key),
        |row| progress_from_row(row, 0),
    )
    .ok()
}

/// Every index row for one user, keyed by item id. Shelf and grid queries
/// filter by the items they represent; kinds never share an id namespace.
pub(crate) fn index_map(
    db: &rusqlite::Connection,
    user_id: &str,
) -> HashMap<String, ItemProgress> {
    let Ok(mut statement) = db.prepare(
        "SELECT media_key, position_ms, duration_ms, watched, hidden_from_continue, finished_at,
                updated_at, chapter, char_offset, offset_ratio, percent
           FROM watch_progress WHERE user_id = ?1",
    ) else {
        return HashMap::new();
    };
    let Ok(rows) = statement.query_map([user_id], |row| {
        Ok((row.get::<_, String>(0)?, progress_from_row(row, 1)?))
    }) else {
        return HashMap::new();
    };
    rows.filter_map(Result::ok).collect()
}

/// Upsert one item's row in the shared index.
pub(crate) fn upsert_index(
    db: &rusqlite::Connection,
    user_id: &str,
    media_key: &str,
    progress: &ItemProgress,
) -> Result<(), rusqlite::Error> {
    db.execute(
        "INSERT INTO watch_progress
            (user_id, media_key, position_ms, duration_ms, watched, hidden_from_continue,
             updated_at, finished_at, chapter, char_offset, offset_ratio, percent)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
         ON CONFLICT(user_id, media_key) DO UPDATE SET
            position_ms = excluded.position_ms,
            duration_ms = excluded.duration_ms,
            watched = excluded.watched,
            hidden_from_continue = excluded.hidden_from_continue,
            updated_at = excluded.updated_at,
            finished_at = excluded.finished_at,
            chapter = excluded.chapter,
            char_offset = excluded.char_offset,
            offset_ratio = excluded.offset_ratio,
            percent = excluded.percent",
        rusqlite::params![
            user_id,
            media_key,
            progress.position_ms,
            progress.duration_ms,
            progress.watched,
            progress.hidden_from_continue,
            progress.updated_at,
            progress.finished_at,
            progress.chapter,
            progress.char_offset,
            progress.offset_ratio,
            progress.percent,
        ],
    )?;
    Ok(())
}

/// Every user's index row for one item.
pub(crate) fn index_rows_for_key(
    db: &rusqlite::Connection,
    media_key: &str,
) -> HashMap<String, ItemProgress> {
    let Ok(mut statement) = db.prepare(
        "SELECT user_id, position_ms, duration_ms, watched, hidden_from_continue, finished_at,
                updated_at, chapter, char_offset, offset_ratio, percent
           FROM watch_progress WHERE media_key = ?1",
    ) else {
        return HashMap::new();
    };
    let Ok(rows) = statement.query_map([media_key], |row| {
        Ok((row.get::<_, String>(0)?, progress_from_row(row, 1)?))
    }) else {
        return HashMap::new();
    };
    rows.filter_map(Result::ok).collect()
}

/// Reconcile one item's two homes during a scan
/// (`@rules.harbinger.media_progress_portable`): a fresh host seeds missing
/// index rows from a copied `progress.json`, an upgrade backfills a missing
/// sidecar from an existing index row, and per user the newest
/// `updated_at` wins. Filesystem work happens with no database lock held.
pub(crate) fn sync_item(state: &crate::harbinger::AppState, dir: &Path, media_key: &str) {
    let sidecar = read_sidecar(dir);
    let rows = {
        let Ok(db) = state.db.lock() else {
            return;
        };
        index_rows_for_key(&db, media_key)
    };
    let mut seeded: Vec<(String, ItemProgress)> = Vec::new();
    for (user_id, entry) in &sidecar {
        match rows.get(user_id) {
            None => seeded.push((user_id.clone(), entry.clone())),
            Some(existing) if entry.updated_at > existing.updated_at => {
                seeded.push((user_id.clone(), entry.clone()))
            }
            Some(_) => {}
        }
    }
    if !seeded.is_empty() {
        let Ok(db) = state.db.lock() else {
            return;
        };
        for (user_id, progress) in seeded {
            let _ = upsert_index(&db, &user_id, media_key, &progress);
        }
    }
    for (user_id, row) in &rows {
        if !sidecar.contains_key(user_id) {
            let _ = write_sidecar(dir, user_id, row);
        }
    }
}

/// The one save path every kind goes through: the sidecar is the durable
/// home and is written first, then the index row. Filesystem work happens
/// with no database lock held.
pub(crate) fn save(
    state: &crate::harbinger::AppState,
    dir: &Path,
    user_id: &str,
    media_key: &str,
    progress: &ItemProgress,
) -> Result<(), ()> {
    write_sidecar(dir, user_id, progress).map_err(|_| ())?;
    let db = state.db.lock().map_err(|_| ())?;
    upsert_index(&db, user_id, media_key, progress).map_err(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory_db() -> rusqlite::Connection {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE watch_progress (
                user_id TEXT NOT NULL,
                media_key TEXT NOT NULL,
                position_ms INTEGER NOT NULL DEFAULT 0,
                duration_ms INTEGER,
                watched INTEGER NOT NULL DEFAULT 0,
                hidden_from_continue INTEGER NOT NULL DEFAULT 0,
                updated_at INTEGER NOT NULL,
                finished_at INTEGER,
                chapter INTEGER,
                char_offset INTEGER,
                offset_ratio REAL,
                percent REAL,
                PRIMARY KEY (user_id, media_key)
            );",
        )
        .unwrap();
        db
    }

    #[test]
    fn concurrent_sidecar_writes_never_lose_an_entry() {
        // A reader flushing several positions in one second (or two users
        // saving at once) must not race the temp-file rename or lose an
        // entry: every writer succeeds and every user's entry survives.
        let dir = std::env::temp_dir().join(format!(
            "mplex-progress-concurrent-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::thread::scope(|scope| {
            for index in 0..8 {
                let dir = dir.clone();
                scope.spawn(move || {
                    for round in 0..4 {
                        let progress = ItemProgress {
                            updated_at: round,
                            percent: Some(index as f64 / 10.0),
                            ..Default::default()
                        };
                        write_sidecar(&dir, &format!("user-{index}"), &progress).unwrap();
                    }
                });
            }
        });
        let all = read_sidecar(&dir);
        for index in 0..8 {
            let entry = all
                .get(&format!("user-{index}"))
                .unwrap_or_else(|| panic!("lost user-{index}: {all:?}"));
            // Every thread's last round survives intact: no interleaved or
            // partially merged entry.
            assert_eq!(entry.updated_at, 3, "user-{index} lost its last write: {entry:?}");
            assert_eq!(entry.percent, Some(index as f64 / 10.0), "user-{index}: {entry:?}");
        }
        // No stray temp files: the directory holds progress.json and nothing
        // else — a collided or failed write would leave one behind.
        let strays = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_name().to_string_lossy().contains(".tmp"))
            .count();
        assert_eq!(strays, 0, "stray temp files remain in {dir:?}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn sidecar_round_trip_preserves_every_user() {
        let dir = std::env::temp_dir().join(format!(
            "mplex-progress-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let first = ItemProgress {
            position_ms: 1500,
            duration_ms: Some(9000),
            watched: false,
            updated_at: 7,
            ..Default::default()
        };
        let second = ItemProgress {
            watched: true,
            percent: Some(1.0),
            updated_at: 9,
            ..Default::default()
        };
        write_sidecar(&dir, "admin", &first).unwrap();
        write_sidecar(&dir, "second-user", &second).unwrap();
        let all = read_sidecar(&dir);
        assert_eq!(all.get("admin"), Some(&first));
        assert_eq!(all.get("second-user"), Some(&second));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn index_round_trip_covers_every_column() {
        let db = memory_db();
        let progress = ItemProgress {
            position_ms: 42,
            duration_ms: Some(100),
            watched: true,
            hidden_from_continue: false,
            finished_at: Some(5),
            updated_at: 6,
            chapter: Some(3),
            char_offset: Some(40),
            offset_ratio: Some(0.5),
            percent: Some(0.75),
        };
        upsert_index(&db, "admin", "1-1", &progress).unwrap();
        assert_eq!(index_get(&db, "admin", "1-1"), Some(progress.clone()));
        upsert_index(&db, "admin", "1-1", &ItemProgress::default()).unwrap();
        assert_eq!(
            index_get(&db, "admin", "1-1"),
            Some(ItemProgress::default())
        );
        let map = index_map(&db, "admin");
        assert_eq!(map.len(), 1);
        assert!(index_get(&db, "other", "1-1").is_none());
    }

    #[test]
    fn remove_sidecar_entry_clears_one_user_and_preserves_the_rest() {
        let dir = std::env::temp_dir().join(format!(
            "mplex-progress-remove-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        write_sidecar(
            &dir,
            "first",
            &ItemProgress {
                position_ms: 100,
                updated_at: 1,
                ..Default::default()
            },
        )
        .unwrap();
        write_sidecar(
            &dir,
            "second",
            &ItemProgress {
                position_ms: 200,
                updated_at: 2,
                ..Default::default()
            },
        )
        .unwrap();
        remove_sidecar_entry(&dir, "first").unwrap();
        let all = read_sidecar(&dir);
        assert!(
            !all.contains_key("first"),
            "removed user's record survived: {all:?}"
        );
        assert_eq!(all.get("second").unwrap().position_ms, 200);
        // Removing again is a no-op, and removing the last user leaves an
        // empty map that a rebuild seeds nothing from.
        remove_sidecar_entry(&dir, "first").unwrap();
        remove_sidecar_entry(&dir, "second").unwrap();
        assert!(read_sidecar(&dir).is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }
}
