use super::catalog::{book_key, Book};
use crate::audiobookshelf::providers::MatchedBook;
use crate::harbinger::AppState;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub(crate) fn sidecar_dir(state: &AppState, library_index: usize, book: &Book) -> PathBuf {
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
    sidecar_dir_for(
        &config_dir,
        &storage,
        library_index,
        &book.path,
        &book.rel_path,
    )
}

pub(crate) fn sidecar_dir_for(
    config_dir: &Path,
    storage: &str,
    library_index: usize,
    path: &Path,
    rel_path: &str,
) -> PathBuf {
    if storage == "media" {
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().replace(['/', '\\'], "_"))
            .unwrap_or_else(|| "book".to_owned());
        parent.join(".hbgr").join("books").join(name)
    } else {
        let key = book_key(library_index, rel_path);
        let hash = format!("{:x}", Sha256::digest(key.as_bytes()));
        config_dir
            .join("book-metadata")
            .join((library_index + 1).to_string())
            .join(&hash[..24])
    }
}

pub(crate) fn recently_attempted(dir: &Path) -> bool {
    std::fs::metadata(dir.join("match.json"))
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .is_some_and(|elapsed| elapsed < std::time::Duration::from_secs(60 * 60))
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

pub(crate) fn store_cover(
    state: &AppState,
    library_index: usize,
    book: &Book,
    bytes: &[u8],
) -> Option<PathBuf> {
    let extension = crate::audiobookshelf::scanner::image_extension(bytes)?;
    let dir = sidecar_dir(state, library_index, book);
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
    if let Some(mut metadata) = read(&dir) {
        if let Some(object) = metadata.as_object_mut() {
            object.insert("cover".to_owned(), serde_json::json!(filename));
            let _ = std::fs::write(
                dir.join("metadata.json"),
                serde_json::to_vec_pretty(&metadata).unwrap_or_default(),
            );
        }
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
    library_index: usize,
    book: &Book,
    matched: &MatchedBook,
    client: &reqwest::Client,
    overwrite_cover: bool,
    manual: bool,
) -> bool {
    let dir = sidecar_dir(state, library_index, book);
    if std::fs::create_dir_all(&dir).is_err() {
        tracing::warn!(path = %dir.display(), "Book metadata folder could not be created");
        return false;
    }
    let existing_cover = read(&dir)
        .and_then(|metadata| metadata.get("cover").cloned())
        .or_else(|| {
            cover(&dir).and_then(|path| {
                path.file_name()
                    .map(|name| serde_json::json!(name.to_string_lossy()))
            })
        });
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
    let mut matched_metadata = matched.metadata_json();
    if let Some(object) = matched_metadata.as_object_mut() {
        object.insert("matchManual".to_owned(), serde_json::json!(manual));
        object.insert("coverKept".to_owned(), serde_json::json!(!overwrite_cover));
        if let Some(cover) = replacement_cover.or(existing_cover) {
            object.insert("cover".to_owned(), cover);
        }
    }
    let metadata = match serde_json::to_vec_pretty(&matched_metadata) {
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
