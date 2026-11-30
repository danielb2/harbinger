use super::catalog::{book_key, Book};
use crate::audiobookshelf::providers::MatchedBook;
use crate::harbinger::AppState;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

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
        &book.content_hash,
    )
}

const HASH_PREFIX_LEN: usize = 7;

/// Sidecars are keyed by the first seven characters of the file's XXH3-128
/// hash plus a readable filename. Renaming the EPUB therefore keeps the same
/// metadata directory, while the suffix still says what the directory is.
pub(crate) fn sidecar_dir_for(
    config_dir: &Path,
    storage: &str,
    library_index: usize,
    path: &Path,
    rel_path: &str,
    content_hash: &str,
) -> PathBuf {
    let prefix = content_hash
        .chars()
        .take(HASH_PREFIX_LEN)
        .collect::<String>();
    let slug = sidecar_slug(path);
    let (base, legacy) = if storage == "media" {
        let base = path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(".hbgr")
            .join("books");
        let legacy = base.join(&slug);
        (base, legacy)
    } else {
        let base = config_dir
            .join("book-metadata")
            .join((library_index + 1).to_string());
        let key = book_key(library_index, rel_path);
        let hash = format!("{:x}", Sha256::digest(key.as_bytes()));
        let legacy = base.join(&hash[..24]);
        (base, legacy)
    };
    let target = base.join(format!("{prefix}-{slug}"));
    // Fast path: the steady-state directory name. Only fall back to a scan
    // when the file was renamed, so a library render never walks the whole
    // sidecar directory once per book.
    if target.is_dir() {
        match read_content_hash(&target) {
            Some(stored) if stored == content_hash => return target,
            Some(_) => return colliding_sidecar(&base, content_hash, &slug),
            None => {
                record_content_hash(&target, content_hash);
                return target;
            }
        }
    }
    if legacy.is_dir() && legacy != target {
        if std::fs::create_dir_all(&base).is_ok() && std::fs::rename(&legacy, &target).is_ok() {
            invalidate_sidecar_index(&base);
            record_content_hash(&target, content_hash);
            return target;
        }
        return legacy;
    }
    if let Some(existing) = find_hashed_sidecar(&base, &prefix, content_hash, &slug) {
        record_content_hash(&existing, content_hash);
        if existing != target && !target.exists() {
            let _ = std::fs::rename(&existing, &target);
            if target.is_dir() {
                invalidate_sidecar_index(&base);
                return target;
            }
        }
        return existing;
    }
    target
}

fn colliding_sidecar(base: &Path, content_hash: &str, slug: &str) -> PathBuf {
    let extended = content_hash.chars().take(12).collect::<String>();
    let dir = base.join(format!("{extended}-{slug}"));
    if std::fs::create_dir_all(&dir).is_ok() {
        record_content_hash(&dir, content_hash);
        invalidate_sidecar_index(base);
    }
    dir
}

fn sidecar_slug(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().replace(['/', '\\'], "_"))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "book".to_owned())
}

type SidecarIndex = HashMap<String, Vec<PathBuf>>;

static SIDECAR_INDEX_CACHE: OnceLock<Mutex<HashMap<PathBuf, (SystemTime, Arc<SidecarIndex>)>>> =
    OnceLock::new();

fn sidecar_index(base: &Path) -> Arc<SidecarIndex> {
    let modified = std::fs::metadata(base)
        .and_then(|metadata| metadata.modified())
        .unwrap_or(SystemTime::UNIX_EPOCH);
    let cache = SIDECAR_INDEX_CACHE.get_or_init(Default::default);
    if let Ok(guard) = cache.lock() {
        if let Some((cached_at, index)) = guard.get(base) {
            if *cached_at == modified {
                return index.clone();
            }
        }
    }
    let mut index = SidecarIndex::new();
    if let Ok(entries) = std::fs::read_dir(base) {
        for entry in entries.flatten() {
            if !entry.file_type().ok().is_some_and(|kind| kind.is_dir()) {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let prefix = name.chars().take(HASH_PREFIX_LEN).collect::<String>();
            if !prefix.is_empty() {
                index.entry(prefix).or_default().push(entry.path());
            }
        }
    }
    let index = Arc::new(index);
    if let Ok(mut guard) = cache.lock() {
        guard.insert(base.to_path_buf(), (modified, index.clone()));
    }
    index
}

fn invalidate_sidecar_index(base: &Path) {
    if let Ok(mut guard) = SIDECAR_INDEX_CACHE.get_or_init(Default::default).lock() {
        guard.remove(base);
    }
}

fn find_hashed_sidecar(
    base: &Path,
    prefix: &str,
    content_hash: &str,
    slug: &str,
) -> Option<PathBuf> {
    let index = sidecar_index(base);
    let candidates = index.get(prefix)?;
    if candidates.len() == 1 {
        let candidate = candidates.first()?;
        return match read_content_hash(candidate) {
            Some(stored) if stored != content_hash => None,
            _ => Some(candidate.clone()),
        };
    }
    if let Some(existing) = candidates
        .iter()
        .find(|path| read_content_hash(path).is_some_and(|stored| stored == content_hash))
    {
        return Some(existing.clone());
    }
    let slug_suffix = format!("-{slug}");
    let mut slug_matches = candidates
        .iter()
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().ends_with(&slug_suffix))
        })
        .cloned();
    let first = slug_matches.next();
    if first.is_some() && slug_matches.next().is_none() {
        return first;
    }
    None
}

fn read_content_hash(dir: &Path) -> Option<String> {
    read(dir)
        .and_then(|metadata| metadata.get("contentHash").cloned())
        .and_then(|value| value.as_str().map(str::to_owned))
}

fn record_content_hash(dir: &Path, content_hash: &str) {
    let mut metadata = read(dir).unwrap_or_else(|| serde_json::json!({}));
    let Some(object) = metadata.as_object_mut() else {
        return;
    };
    if object
        .get("contentHash")
        .and_then(serde_json::Value::as_str)
        == Some(content_hash)
    {
        return;
    }
    object.insert("contentHash".to_owned(), serde_json::json!(content_hash));
    if std::fs::create_dir_all(dir).is_ok() {
        let _ = std::fs::write(dir.join("metadata.json"), metadata.to_string());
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
    let mut metadata = read(&dir).unwrap_or_else(|| serde_json::json!({}));
    if let Some(object) = metadata.as_object_mut() {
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
        object.insert(
            "contentHash".to_owned(),
            serde_json::json!(book.content_hash),
        );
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
