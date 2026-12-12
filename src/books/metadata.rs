use super::catalog::Book;
use crate::audiobookshelf::providers::MatchedBook;
use crate::harbinger::AppState;
use std::path::{Path, PathBuf};

pub(crate) fn sidecar_dir(state: &AppState, book: &Book) -> PathBuf {
    let storage = state
        .config
        .lock()
        .map(|config| config.metadata_storage.clone())
        .unwrap_or_else(|_| "config".to_owned());
    let config_dir = state
        .config_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    sidecar_dir_for(&config_dir, &storage, &book.path, &book.content_id())
}

/// Object data is keyed by the media object's navigation ID, so renaming the
/// file keeps the same directory. Media storage keeps it under the containing
/// `.hbgr/objects`; config storage keeps it in the central `data` tree.
pub(crate) fn sidecar_dir_for(
    config_dir: &Path,
    storage: &str,
    path: &Path,
    object_id: &str,
) -> PathBuf {
    let target = crate::media_store::object_dir(config_dir, storage, path, object_id);
    if target.is_dir() {
        match read_object_id(&target) {
            Some(stored) if stored == object_id => target,
            Some(_) => colliding_sidecar(&target, object_id),
            None => {
                record_object_id(&target, object_id);
                target
            }
        }
    } else {
        target
    }
}

fn colliding_sidecar(target: &Path, object_id: &str) -> PathBuf {
    let suffix = object_id.chars().take(4).collect::<String>();
    let dir = target.with_file_name(format!(
        "{}-{suffix}",
        target
            .file_name()
            .map(|name| name.to_string_lossy())
            .unwrap_or_default()
    ));
    if std::fs::create_dir_all(&dir).is_ok() {
        record_object_id(&dir, object_id);
    }
    dir
}

fn read_object_id(dir: &Path) -> Option<String> {
    read(dir)
        .and_then(|metadata| metadata.get("id").cloned())
        .and_then(|value| value.as_str().map(str::to_owned))
}

fn record_object_id(dir: &Path, id: &str) {
    let mut metadata = read(dir).unwrap_or_else(|| serde_json::json!({}));
    let Some(object) = metadata.as_object_mut() else {
        return;
    };
    if object.get("id").and_then(serde_json::Value::as_str) == Some(id) {
        return;
    }
    object.insert("id".to_owned(), serde_json::json!(id));
    if std::fs::create_dir_all(dir).is_ok() {
        let _ = std::fs::write(dir.join("metadata.json"), metadata.to_string());
    }
}

/// True when an automatic match was attempted within the last 24 hours.
/// Failed lookups are retried once a day, not on every scan interval — a
/// library of books the providers never resolve must not re-search (and
/// throttle-burn) the providers hourly. Manual scans bypass this cooldown.
pub(crate) fn recently_attempted(dir: &Path) -> bool {
    std::fs::metadata(dir.join("match.json"))
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .is_some_and(|elapsed| elapsed < std::time::Duration::from_secs(24 * 60 * 60))
}

pub(crate) fn record_attempt(dir: &Path) {
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let attempted_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default();
    let _ = std::fs::write(
        dir.join("match.json"),
        serde_json::json!({ "attemptedAt": attempted_at }).to_string(),
    );
}

pub(crate) fn read(dir: &Path) -> Option<serde_json::Value> {
    let bytes = std::fs::read(dir.join("metadata.json")).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Atomically write the sidecar's `metadata.json` record: a same-directory
/// temporary file, then a rename, so a reader never observes a partial write.
pub(crate) fn write(dir: &Path, record: &serde_json::Value) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let temp = dir.join("metadata.json.tmp");
    std::fs::write(
        &temp,
        serde_json::to_vec_pretty(record)
            .map_err(|error| std::io::Error::other(error.to_string()))?,
    )?;
    std::fs::rename(temp, dir.join("metadata.json"))
}

pub(crate) fn text(metadata: Option<&serde_json::Value>, key: &str) -> Option<String> {
    metadata
        .and_then(|metadata| metadata.get(key))
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

pub(crate) fn strings(metadata: Option<&serde_json::Value>, key: &str) -> Vec<String> {
    metadata
        .and_then(|metadata| metadata.get(key))
        .and_then(serde_json::Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn number(metadata: Option<&serde_json::Value>, key: &str) -> Option<f64> {
    metadata
        .and_then(|metadata| metadata.get(key))
        .and_then(serde_json::Value::as_f64)
}

pub(crate) fn count(metadata: Option<&serde_json::Value>, key: &str) -> Option<u64> {
    metadata
        .and_then(|metadata| metadata.get(key))
        .and_then(serde_json::Value::as_u64)
}

pub(crate) fn title(metadata: Option<&serde_json::Value>) -> Option<String> {
    metadata
        .and_then(|metadata| metadata.get("title"))
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .map(str::to_owned)
}

pub(crate) fn authors(metadata: Option<&serde_json::Value>) -> Option<String> {
    let authors = metadata?
        .get("authors")?
        .as_array()?
        .iter()
        .filter_map(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|author| !author.is_empty())
        .collect::<Vec<_>>();
    (!authors.is_empty()).then(|| authors.join(", "))
}

pub(crate) fn store_cover(state: &AppState, book: &Book, bytes: &[u8]) -> Option<PathBuf> {
    let extension = crate::audiobookshelf::scanner::image_extension(bytes)?;
    let dir = sidecar_dir(state, book);
    std::fs::create_dir_all(&dir).ok()?;
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .is_some_and(|stem| stem.eq_ignore_ascii_case("cover"))
            {
                let _ = std::fs::remove_file(path);
            }
        }
    }
    let filename = format!("cover.{extension}");
    std::fs::write(dir.join(&filename), bytes).ok()?;
    // The replaced cover must not keep its stale small AVIF
    // (@rules.harbinger.grid_artwork_small_avif); background-only.
    crate::harbinger::cover_thumb::refresh_cover_thumb(dir.join(&filename));
    let mut metadata = read(&dir).unwrap_or_else(|| serde_json::json!({}));
    if let Some(object) = metadata.as_object_mut() {
        object.insert("id".to_owned(), serde_json::json!(book.content_id()));
        object.insert("cover".to_owned(), serde_json::json!(filename));
        object.insert(
            "contentHash".to_owned(),
            serde_json::json!(book.content_hash),
        );
        let _ = std::fs::write(
            dir.join("metadata.json"),
            serde_json::to_vec_pretty(&metadata).unwrap_or_default(),
        );
    }
    Some(dir.join(filename))
}

pub(crate) fn cover(dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    entries.flatten().find_map(|entry| {
        let path = entry.path();
        let stem = path.file_stem()?.to_str()?;
        if !stem.eq_ignore_ascii_case("cover") {
            return None;
        }
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        matches!(
            extension.as_str(),
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif"
        )
        .then_some(path)
    })
}

pub(crate) async fn persist_match(
    state: &AppState,
    book: &Book,
    matched: &MatchedBook,
    client: &reqwest::Client,
    overwrite_cover: bool,
    manual: bool,
    merge: bool,
) -> bool {
    let dir = sidecar_dir(state, book);
    if std::fs::create_dir_all(&dir).is_err() {
        tracing::warn!(path = %dir.display(), "Book metadata folder could not be created");
        return false;
    }
    let existing = read(&dir);
    let existing_cover = existing
        .as_ref()
        .and_then(|metadata| metadata.get("cover").cloned())
        .or_else(|| {
            cover(&dir).and_then(|path| {
                path.file_name()
                    .map(|name| serde_json::json!(name.to_string_lossy()))
            })
        });
    let existing_chapters = existing
        .as_ref()
        .and_then(|record| record.get("chapters").cloned());
    let mut replacement_cover = None;
    if overwrite_cover {
        if let Some(url) = matched.cover_url.as_deref() {
            if let Some(bytes) = crate::audiobookshelf::matching::download_image(client, url).await
            {
                if let Some(extension) = crate::audiobookshelf::scanner::image_extension(&bytes) {
                    if let Ok(entries) = std::fs::read_dir(&dir) {
                        for entry in entries.flatten() {
                            let path = entry.path();
                            if path
                                .file_stem()
                                .and_then(|stem| stem.to_str())
                                .is_some_and(|stem| stem.eq_ignore_ascii_case("cover"))
                            {
                                let _ = std::fs::remove_file(path);
                            }
                        }
                    }
                    let filename = format!("cover.{extension}");
                    if std::fs::write(dir.join(&filename), bytes).is_ok() {
                        replacement_cover = Some(serde_json::json!(filename));
                    }
                }
            }
        }
    }
    // A merge (automatic matching) starts from the stored record so extracted
    // fields and chapters survive and fills only the fields the record does
    // not provide (@rules.harbinger.embedded_metadata_first). A manual match
    // or a wholesale re-match is the user's explicit choice and replaces the
    // stored values.
    let mut record = if merge {
        let mut base = existing.unwrap_or_else(|| matched.metadata_json());
        if let (Some(base), Some(incoming)) =
            (base.as_object_mut(), matched.metadata_json().as_object())
        {
            for (key, value) in incoming {
                if value.is_null() {
                    continue;
                }
                let missing = base.get(key).map_or(true, |current| {
                    current.is_null()
                        || current
                            .as_str()
                            .is_some_and(|text| text.trim().is_empty())
                });
                if missing {
                    base.insert(key.clone(), value.clone());
                }
            }
        }
        base
    } else {
        matched.metadata_json()
    };
    if let Some(object) = record.as_object_mut() {
        if let Some(chapters) = existing_chapters {
            object.insert("chapters".to_owned(), chapters);
        }
        // The provider's own title stays visible as the matched title even
        // when an embedded title outranks it for display
        // (@rules.bookorbit.book_match_source).
        object.insert(
            "matchedTitle".to_owned(),
            serde_json::json!(matched.title),
        );
        object.insert(
            "source".to_owned(),
            serde_json::json!(if manual { "manual" } else { "matched" }),
        );
        object.insert("matchManual".to_owned(), serde_json::json!(manual));
        object.insert("coverKept".to_owned(), serde_json::json!(!overwrite_cover));
        object.insert("id".to_owned(), serde_json::json!(book.content_id()));
        object.insert(
            "contentHash".to_owned(),
            serde_json::json!(book.content_hash),
        );
        if let Some(cover) = replacement_cover.or(existing_cover) {
            object.insert("cover".to_owned(), cover);
        }
    }
    let metadata = match serde_json::to_vec_pretty(&record) {
        Ok(metadata) => metadata,
        Err(error) => {
            tracing::warn!(title = %book.title, %error, "Book metadata could not be serialized");
            return false;
        }
    };
    if let Err(error) = std::fs::write(dir.join("metadata.json"), metadata) {
        tracing::warn!(path = %dir.display(), %error, "Book metadata could not be saved");
        return false;
    }
    true
}
