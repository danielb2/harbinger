//! Shared `images` library support: file-type detection, background indexing
//! (dimensions, EXIF taken-date, SHA-1 checksum), maintenance of the sync
//! asset tables used by the Immich listener, and AVIF thumbnail generation.
//!
//! Originals are always served directly from the library folder; derived
//! thumbnails are cached in the central data tree and never written into the
//! media directory (`@rules.immich.immich_no_second_copy`,
//! `@rules.harbinger.config_storage_read_only`).

use crate::harbinger::{media_modified_at, media_snapshot, ConfigLibrary, Media, AppState};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use chrono::Utc;
use rusqlite::{params, Connection};
use sha2::Digest;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::Semaphore;
use tracing::warn;
use uuid::Uuid;

/// Fixed namespace for the stable UUIDs this server hands out to Immich
/// clients. Asset and user identities are derived from Harbinger identifiers
/// so they survive restarts without an extra mapping table.
const IMMICH_NAMESPACE: Uuid = Uuid::from_u128(0x68617262_696e6765_722d696d_6d696368);

pub(crate) fn is_image_library(kind: &str) -> bool {
    kind == "images"
}

/// Image files that an `images` library turns into media items.
pub(crate) fn image_media_type(path: &Path) -> Option<(&'static str, &'static str)> {
    match path
        .extension()
        .and_then(|x| x.to_str())
        .map(|x| x.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg") | Some("jpeg") => Some(("jpeg", "image/jpeg")),
        Some("png") => Some(("png", "image/png")),
        Some("webp") => Some(("webp", "image/webp")),
        Some("gif") => Some(("gif", "image/gif")),
        Some("bmp") => Some(("bmp", "image/bmp")),
        Some("tif") | Some("tiff") => Some(("tiff", "image/tiff")),
        Some("heic") | Some("heif") | Some("hif") => Some(("heic", "image/heif")),
        Some("avif") => Some(("avif", "image/avif")),
        _ => None,
    }
}

/// The configured library kind decides which files on disk are media: video
/// containers for the video kinds, and for `images` libraries both image files
/// and video containers — a photo folder commonly holds short clips / Live
/// Photos alongside stills. Videos are then handled per-item as videos.
pub(crate) fn library_item_type(kind: &str, path: &Path) -> Option<(&'static str, &'static str)> {
    if is_image_library(kind) {
        image_media_type(path).or_else(|| crate::harbinger::media_type(path))
    } else {
        crate::harbinger::media_type(path)
    }
}

/// True when a media item is an actual image file, as opposed to a video that
/// happens to live in an `images` library. Per-item type — not library kind —
/// decides how an item is indexed, served, and rendered.
pub(crate) fn is_image_item(path: &Path) -> bool {
    image_media_type(path).is_some()
}

/// Stable UUID for the single Harbinger user as seen by Immich clients.
pub(crate) fn immich_user_id() -> Uuid {
    Uuid::new_v5(&IMMICH_NAMESPACE, "harbinger:user:admin".as_bytes())
}

/// Stable UUID for one media item as seen by Immich clients.
pub(crate) fn immich_asset_id(media_key: &str) -> Uuid {
    Uuid::new_v5(&IMMICH_NAMESPACE, format!("harbinger:asset:admin:{media_key}").as_bytes())
}

/// A fresh time-ordered UUIDv7 — the monotonically increasing sync "now" id.
pub(crate) fn immich_now_id() -> Uuid {
    Uuid::now_v7()
}

#[derive(Clone)]
pub(crate) struct ImageInfo {
    pub(crate) width: i64,
    pub(crate) height: i64,
    pub(crate) taken_at: i64,
    pub(crate) checksum: String,
    /// EXIF camera/lens/exposure/GPS data as stored JSON (`{}` when the file
    /// carries no readable EXIF).
    pub(crate) exif: serde_json::Value,
    pub(crate) indexed_at: i64,
}

/// Read the cached index for a file when it is still valid (same size and
/// modification time as when it was indexed).
pub(crate) fn image_info_read(connection: &Connection, media: &Media) -> Option<ImageInfo> {
    let row = connection
        .query_row(
            "SELECT width, height, taken_at, checksum, file_size, modified, exif, indexed_at
              FROM image_info WHERE media_key = ?1",
            [media.id.as_str()],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                    row.get::<_, Option<String>>(6)?,
                    row.get::<_, i64>(7)?,
                ))
            },
        )
        .ok()?;
    let (width, height, taken_at, checksum, file_size, stored_modified, exif, indexed_at) = row;
    if width <= 0 || checksum.is_empty() {
        return None;
    }
    if file_size as u64 != media.size || stored_modified != media_modified_at(media) as i64 {
        return None;
    }
    Some(ImageInfo {
        width,
        height,
        taken_at,
        checksum,
        exif: exif
            .as_deref()
            .and_then(|raw| serde_json::from_str(raw).ok())
            .unwrap_or(serde_json::json!({})),
        indexed_at,
    })
}

/// Bind-parameters per `IN (...)` batch — well under SQLite's variable limit
/// so a large image library (thousands of items) is queried in a few bounded
/// round trips rather than one oversized query.
const IMAGE_INFO_BATCH_CHUNK: usize = 500;

/// Batch the image index rows for a page of media items — a few bounded queries
/// so grid renders sort and label photos without per-item file or database
/// round trips (`@rules.harbinger.no_request_storms`).
pub(crate) fn image_info_batch(state: &AppState, media_ids: &[String]) -> HashMap<String, ImageInfo> {
    let mut result = HashMap::new();
    if media_ids.is_empty() {
        return result;
    }
    let Some(connection) = state.db.lock().ok() else {
        return result;
    };
    // Chunk the IN list so a large image library (thousands of items) never
    // builds one query with more bind parameters than SQLite allows, and each
    // query stays bounded (`@rules.harbinger.no_request_storms`).
    for chunk in media_ids.chunks(IMAGE_INFO_BATCH_CHUNK) {
        let placeholders = std::iter::repeat("?")
            .take(chunk.len())
            .collect::<Vec<_>>()
            .join(", ");
        let Ok(mut statement) = connection.prepare(&format!(
            "SELECT media_key, width, height, taken_at, checksum, exif, indexed_at
              FROM image_info WHERE media_key IN ({placeholders})"
        )) else {
            continue;
        };
        let id_refs: Vec<&str> = chunk.iter().map(|id| id.as_str()).collect();
        let Ok(rows) = statement
            .query_map(rusqlite::params_from_iter(id_refs.iter()), |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, i64>(6)?,
                ))
            }) else {
            continue;
        };
        for row in rows.filter_map(std::result::Result::ok) {
            let (key, width, height, taken_at, checksum, exif, indexed_at) = row;
            result.insert(
                key,
                ImageInfo {
                    width,
                    height,
                    taken_at,
                    checksum,
                    exif: exif
                        .as_deref()
                        .and_then(|raw| serde_json::from_str(raw).ok())
                        .unwrap_or(serde_json::json!({})),
                    indexed_at,
                },
            );
        }
    }
    result
}

fn exif_ascii(value: &exif::Value) -> Option<String> {
    match value {
        exif::Value::Ascii(parts) => {
            let mut text = String::new();
            for part in parts {
                text.push_str(&String::from_utf8_lossy(part));
            }
            Some(text)
        }
        _ => None,
    }
}

/// Parse one EXIF date field ("YYYY:MM:DD HH:MM:SS", camera local time with
/// no offset) into Unix seconds.
fn exif_datetime_value(value: &exif::Value) -> Option<i64> {
    let text = exif_ascii(value)?;
    let text = text.trim();
    if let Ok(parsed) = chrono::NaiveDateTime::parse_from_str(text, "%Y:%m:%d %H:%M:%S") {
        return Some(parsed.and_utc().timestamp());
    }
    None
}

fn exif_rational_first(value: &exif::Value) -> Option<f64> {
    match value {
        exif::Value::Rational(entries) if !entries.is_empty() => {
            let first = &entries[0];
            (first.denom > 0)
                .then(|| first.num as f64 / first.denom as f64)
        }
        _ => None,
    }
}

/// Degree-minute-second EXIF GPS rational triplet to signed degrees.
fn exif_gps_dms(value: &exif::Value) -> Option<f64> {
    let entries = match value {
        exif::Value::Rational(entries) if entries.len() >= 3 => entries,
        _ => return None,
    };
    let to_degrees = |index: usize| -> Option<f64> {
        let entry = &entries[index];
        (entry.denom > 0)
            .then(|| entry.num as f64 / entry.denom as f64)
    };
    Some(to_degrees(0)? + to_degrees(1)? / 60.0 + to_degrees(2)? / 3600.0)
}

/// Read one photo's EXIF in a single pass: taken date, camera, lens,
/// exposure, and GPS position. The taken date falls back to
/// `fallback_taken_at` (usually the file modification time) so photos without
/// readable EXIF still get a timeline date. The returned JSON carries display
/// data for the web photo view (`camera`, `lens`, `aperture`,
/// `shutterSeconds`, `iso`, `focalLengthMm`, `latitude`/`longitude`/
/// `altitudeMeters`); an empty object means no EXIF was readable.
fn image_exif_read(path: &Path, fallback_taken_at: i64) -> (i64, serde_json::Value) {
    let Ok(file) = std::fs::File::open(path) else {
        return (fallback_taken_at, serde_json::json!({}));
    };
    let mut reader = std::io::BufReader::new(file);
    let Ok(exif) = exif::Reader::new().read_from_container(&mut reader) else {
        return (fallback_taken_at, serde_json::json!({}));
    };
    let mut taken_at: Option<i64> = None;
    let mut make = String::new();
    let mut model = String::new();
    let mut lens = String::new();
    let mut aperture: Option<f64> = None;
    let mut shutter: Option<f64> = None;
    let mut iso: Option<u32> = None;
    let mut focal_length: Option<f64> = None;
    let mut gps_latitude: Option<f64> = None;
    let mut gps_longitude: Option<f64> = None;
    let mut gps_altitude: Option<f64> = None;
    for field in exif.fields() {
        match field.tag {
            exif::Tag::DateTimeOriginal => {
                if taken_at.is_none() {
                    taken_at = exif_datetime_value(&field.value);
                }
            }
            exif::Tag::DateTime => {
                if taken_at.is_none() {
                    taken_at = exif_datetime_value(&field.value);
                }
            }
            exif::Tag::Make => make = exif_ascii(&field.value).unwrap_or_default(),
            exif::Tag::Model => model = exif_ascii(&field.value).unwrap_or_default(),
            exif::Tag::LensMake if lens.is_empty() => {
                lens = exif_ascii(&field.value).unwrap_or_default();
            }
            exif::Tag::LensModel if lens.is_empty() => {
                lens = exif_ascii(&field.value).unwrap_or_default();
            }
            exif::Tag::FNumber => {
                if aperture.is_none() {
                    aperture = exif_rational_first(&field.value);
                }
            }
            exif::Tag::ExposureTime => {
                if shutter.is_none() {
                    shutter = exif_rational_first(&field.value);
                }
            }
            exif::Tag::ISOSpeed => {
                if iso.is_none() {
                    iso = match &field.value {
                        exif::Value::Short(entries) if !entries.is_empty() => {
                            Some(u32::from(entries[0]))
                        }
                        _ => None,
                    };
                }
            }
            exif::Tag::FocalLength => {
                if focal_length.is_none() {
                    focal_length = exif_rational_first(&field.value);
                }
            }
            exif::Tag::GPSLatitude => gps_latitude = exif_gps_dms(&field.value),
            exif::Tag::GPSLatitudeRef => {
                if let Some(value) = exif_ascii(&field.value) {
                    if value.trim_start().eq_ignore_ascii_case("s") {
                        gps_latitude = gps_latitude.map(|degrees| -degrees);
                    }
                }
            }
            exif::Tag::GPSLongitude => gps_longitude = exif_gps_dms(&field.value),
            exif::Tag::GPSLongitudeRef => {
                if let Some(value) = exif_ascii(&field.value) {
                    if value.trim_start().eq_ignore_ascii_case("w") {
                        gps_longitude = gps_longitude.map(|degrees| -degrees);
                    }
                }
            }
            exif::Tag::GPSAltitude => gps_altitude = exif_rational_first(&field.value),
            exif::Tag::GPSAltitudeRef => {
                if let exif::Value::Byte(entries) = &field.value {
                    if entries.first() == Some(&1) {
                        gps_altitude = gps_altitude.map(|altitude| -altitude);
                    }
                }
            }
            _ => {}
        }
    }
    let taken_at = taken_at.unwrap_or(fallback_taken_at);
    let mut exif_json = serde_json::Map::new();
    let camera = [make.trim(), model.trim()]
        .iter()
        .filter(|part| !part.is_empty())
        .cloned()
        .collect::<Vec<_>>()
        .join(" ");
    if !camera.is_empty() {
        exif_json.insert("camera".into(), serde_json::json!(camera));
    }
    if !lens.trim().is_empty() {
        exif_json.insert("lens".into(), serde_json::json!(lens.trim()));
    }
    if let Some(value) = aperture {
        exif_json.insert("aperture".into(), serde_json::json!(value));
    }
    if let Some(value) = shutter {
        exif_json.insert("shutterSeconds".into(), serde_json::json!(value));
    }
    if let Some(value) = iso {
        exif_json.insert("iso".into(), serde_json::json!(value));
    }
    if let Some(value) = focal_length {
        exif_json.insert("focalLengthMm".into(), serde_json::json!(value));
    }
    exif_json.insert("takenAt".into(), serde_json::json!(taken_at));
    if let Some(latitude) = gps_latitude {
        exif_json.insert("latitude".into(), serde_json::json!(latitude));
    }
    if let Some(longitude) = gps_longitude {
        exif_json.insert("longitude".into(), serde_json::json!(longitude));
    }
    if let Some(altitude) = gps_altitude {
        exif_json.insert("altitudeMeters".into(), serde_json::json!(altitude));
    }
    (taken_at, exif_json.into())
}

fn file_sha1_base64(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = sha1::Sha1::new();
    let mut buffer = [0u8; 65536];
    loop {
        let read = file.read(&mut buffer).ok()?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Some(BASE64.encode(hasher.finalize()))
}

fn image_dimensions(path: &Path) -> Option<(i64, i64)> {
    let size = imagesize::size(path).ok()?;
    let width = size.width as i64;
    let height = size.height as i64;
    (width > 0 && height > 0).then_some((width, height))
}

fn image_info_store(connection: &Connection, media: &Media, info: &ImageInfo) {
    let modified = media_modified_at(media) as i64;
    let _ = connection.execute(
        "INSERT INTO image_info (media_key, width, height, taken_at, checksum, indexed_at, file_size, modified, exif)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(media_key) DO UPDATE SET width = excluded.width, height = excluded.height, taken_at = excluded.taken_at, checksum = excluded.checksum, indexed_at = excluded.indexed_at, file_size = excluded.file_size, modified = excluded.modified, exif = excluded.exif",
        params![
            media.id,
            info.width,
            info.height,
            info.taken_at,
            info.checksum,
            Utc::now().timestamp(),
            media.size as i64,
            modified,
            serde_json::to_string(&info.exif).unwrap_or_else(|_| "{}".to_owned())
        ],
    );
}

/// Background index for a set of image files: dimensions, EXIF taken date,
/// and SHA-1 checksum for every file whose index row is missing or stale
/// (size/modification time changed). Files with a still-valid row are
/// verified with one cheap database read and skipped — a routine scan must
/// not re-read whole files for a large library. Every item, indexed or not,
/// also gets its grid thumbnail back-filled when the cache file is missing
/// (for example after the cache-key format changed), so the first browse
/// renders from cache. Bounded concurrency keeps a large first scan from
/// fanning out unbounded file work (`@rules.harbinger.interactive_priority`,
/// `@rules.harbinger.no_request_storms`).
pub(crate) fn spawn_image_indexing(
    state: AppState,
    items: Vec<Media>,
    scan_key: String,
    library_name: String,
) -> tokio::task::JoinHandle<()> {
    // The job registers its own progress entry (begun synchronously, so the
    // dashboard sees it the moment the call returns) and reports per-item
    // counts while it runs: the inventory scan's entry finishes before this
    // background work starts, so without this the thumbnail/indexing phase
    // would be invisible (@rules.harbinger.interactive_priority keeps it off
    // the request path; this keeps it visible on the dashboard).
    let total = items.len() as u64;
    if total > 0 {
        state.metrics.begin_scan(&scan_key, library_name, "Indexing photos & thumbnails", total);
    }
    let limit = Arc::new(Semaphore::new(4));
    tokio::spawn(async move {
        let mut handles = Vec::new();
        for item in items {
            let state = state.clone();
            let limit = limit.clone();
            let path = item.path.clone();
            let id = item.id.clone();
            let size = item.size;
            handles.push(tokio::spawn(async move {
                let media = Media {
                    id,
                    title: String::new(),
                    path,
                    size,
                    container: String::new(),
                    mime: String::new(),
                    metadata_revision: 0,
                    modified_at: 0,
                };
                // Cheap up-to-date check first: a file whose size and
                // modification time still match its index row is already
                // indexed, so a routine scan must not re-read the whole file
                // (SHA-1 + EXIF) for every photo in a large library — that
                // background storm is exactly what
                // @rules.harbinger.no_request_storms forbids.
                let needs_index = match state.db.lock() {
                    Ok(connection) => image_info_read(&connection, &media).is_none(),
                    // Cannot verify: index to be safe.
                    Err(_) => true,
                };
                if needs_index {
                    // The heavy file work stays bounded by `limit`…
                    let permit = match limit.acquire_owned().await {
                        Ok(permit) => permit,
                        Err(_) => return,
                    };
                    let blocking_path = media.path.clone();
                    let result = tokio::task::spawn_blocking(move || {
                        let modified = std::fs::metadata(&blocking_path)
                            .and_then(|meta| meta.modified())
                            .ok()
                            .and_then(|modified| modified.duration_since(std::time::UNIX_EPOCH).ok())
                            .map(|duration| duration.as_secs() as i64)
                            .unwrap_or_default();
                        let checksum = file_sha1_base64(&blocking_path)?;
                        let (width, height) = image_dimensions(&blocking_path)?;
                        let (taken_at, exif) = image_exif_read(&blocking_path, modified);
                        Some((checksum, width, height, taken_at, modified, exif))
                    })
                    .await
                    .ok()
                    .flatten();
                    drop(permit);
                    let Some((checksum, width, height, taken_at, modified, exif)) = result else {
                        return;
                    };
                    let info = ImageInfo {
                        width,
                        height,
                        taken_at,
                        checksum,
                        exif,
                        indexed_at: Utc::now().timestamp(),
                    };
                    if let Ok(connection) = state.db.lock() {
                        image_info_store(&connection, &media, &info);
                        // Refresh the sync row so clients see the new index data.
                        let _ = connection.execute(
                            "UPDATE sync_asset SET update_id = ?1, checksum = ?2, width = ?3, height = ?4, file_created_at = ?5, modified = ?6 WHERE media_key = ?7",
                            params![
                                Uuid::now_v7().to_string(),
                                info.checksum,
                                info.width,
                                info.height,
                                info.taken_at,
                                modified,
                                media.id
                            ],
                        );
                    }
                }
                // …and the encoding stage is bounded by its own semaphore, so
                // the indexing permit is released before waiting on FFmpeg.
                // Pre-generate (or back-fill) the grid thumbnail so the first
                // browse renders from cache instead of paying for the ffmpeg
                // fan-out on the request path
                // (@rules.harbinger.no_request_storms). The cache check is a
                // single stat: already-cached photos cost nothing, and a
                // missing file — for example after the cache-key format
                // changed — is regenerated here in the background instead of
                // on the first grid request.
                let cache_path = image_thumb_cache_path(&state, &media, IMAGE_GRID_THUMB);
                if tokio::fs::metadata(&cache_path).await.is_err() {
                    let _ = image_thumb(&state, &media, IMAGE_GRID_THUMB).await;
                }
            }));
        }
        let mut processed = 0u64;
        for handle in handles {
            let _ = handle.await;
            processed += 1;
            state.metrics.update_scan(&scan_key, "Indexing photos & thumbnails", processed, total);
        }
        let _ = reconcile_sync_assets(&state);
        state.metrics.finish_scan(&scan_key);
    })
}

/// Bounded generation fan-out for on-demand thumbnail requests. A grid page
/// is 60 tiles; with only two encoders in flight a cold page (or a few
/// pages of infinite scroll) queues requests behind each other for tens of
/// seconds — exactly the request-storm latency
/// `@rules.harbinger.no_request_storms` forbids. Eight single-threaded
/// FFmpeg processes keep a cold page in the low single-digit seconds while
/// background backfills share the same bound.
static IMAGE_THUMBNAIL_LIMIT: Semaphore = Semaphore::const_new(8);
static IMAGE_THUMBNAIL_LOCKS: std::sync::OnceLock<
    std::sync::Mutex<HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>>,
> = std::sync::OnceLock::new();
/// Sources that failed to encode are remembered for the life of the process
/// so a broken file does not re-run FFmpeg (and re-log) on every request that
/// touches it (`@rules.harbinger.no_request_storms`). The key embeds size/mtime,
/// so a replaced file is re-attempted automatically.
static IMAGE_THUMBNAIL_FAILURES: std::sync::OnceLock<std::sync::Mutex<HashSet<PathBuf>>> =
    std::sync::OnceLock::new();

/// Generated thumbnails are AVIF: one format for every consumer (web grid,
/// Plex cover, Immich), so each photo caches to exactly one file per size.
/// Every modern browser and the supported clients decode AVIF natively.
fn image_thumb_cache_path(state: &AppState, media: &Media, max_dimension: u32) -> PathBuf {
    let config_dir = state
        .config_path
        .parent()
        .unwrap_or_else(|| Path::new("config"));
    // The digest is the invalidation key (source size/mtime/dimension); the
    // file name uses the usual 7-char short id style — the per-media
    // thumbnail folder holds at most a handful of files, so 7 base62 chars
    // cannot realistically collide.
    let digest = sha2::Sha256::digest(format!(
        // v3: thumbnails are center-cropped to a square to match the
        // 1:1 photo tiles (v2 files were full-aspect and half-discarded).
        "photo:v3:{}:{}:{}:{}",
        media.id,
        media.size,
        media_modified_at(media),
        max_dimension
    ));
    let cache_key = crate::media_store::short_id(&format!("{:x}", digest));
    crate::media_store::object_dir(config_dir, "config", Path::new(""), &media.id)
        .join("thumbnail")
        .join(format!("{cache_key}.avif"))
}

/// Grid thumbnail size: one shared dimension so the web grid, the Plex
/// cover route, and the background pre-generation all share one cache file
/// per photo instead of one per consumer. Photo tiles render at ~300 CSS
/// px, so 360 keeps files small while staying sharp on 1x displays
/// (slightly soft on 2x; bump to 512–640 if that matters).
pub(crate) const IMAGE_GRID_THUMB: u32 = 360;

/// Generate or read a cached AVIF thumbnail (scaled into `max_dimension`)
/// for an image. AVIF is the one thumbnail format for every consumer; at
/// grid dimensions it is the same size as JPEG. Returns `None` when the
/// source cannot be processed (for example HEIC without FFmpeg support);
/// callers then serve the original.
pub(crate) async fn image_thumb(
    state: &AppState,
    media: &Media,
    max_dimension: u32,
) -> Option<Vec<u8>> {
    let cache_path = image_thumb_cache_path(state, media, max_dimension);
    if image_thumb_failure_is_memoized(&cache_path) {
        return None;
    }
    if let Ok(bytes) = tokio::fs::read(&cache_path).await {
        return Some(bytes);
    }
    let lock = {
        let locks = IMAGE_THUMBNAIL_LOCKS.get_or_init(Default::default);
        let mut locks = locks.lock().ok()?;
        locks
            .entry(cache_path.as_path().to_path_buf())
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    };
    let guard = lock.lock().await;
    if let Ok(bytes) = tokio::fs::read(&cache_path).await {
        drop(guard);
        release_image_thumb_lock(cache_path.as_path(), &lock);
        return Some(bytes);
    }
    let result = async {
        let _permit = IMAGE_THUMBNAIL_LIMIT.acquire().await.ok()?;
        let ffmpeg = std::env::var("HARBINGER_FFMPEG").unwrap_or_else(|_| "ffmpeg".to_owned());
        // FFmpeg cannot create directories, so a missing thumbnail folder
        // would make every generation fail with "No such file or directory".
        if let Some(parent) = cache_path.parent() {
            tokio::fs::create_dir_all(parent).await.ok()?;
        }
        // The temporary file must keep a real `.avif` extension: FFmpeg
        // selects the output format from the extension, so any other suffix
        // (for example ".avif.12345") fails with "Unable to choose an output
        // format" even when the directory exists.
        let temporary = cache_path.with_file_name(format!(
            "tmp-{}.avif",
            std::process::id()
        ));
        let mut command = tokio::process::Command::new(&ffmpeg);
        command
            .arg("-nostdin")
            .arg("-hide_banner")
            .arg("-loglevel")
            .arg("error")
            .arg("-threads")
            .arg("1")
            .arg("-i")
            .arg(&media.path)
            // Photo tiles are 1:1 squares (object-fit: cover), so center-
            // crop to a square before scaling: the encoder only spends bits
            // on pixels the grid actually displays, and a 640px square
            // resolves the ~300px tile at 2x without upscaling.
            //
            // The filter chain must run through `-filter_complex` + `-map`,
            // not `-vf`: for AVIF (AV1 still-image) input, FFmpeg already
            // feeds the decoded stream through an internal complex
            // filtergraph, and combining that with a simple `-vf` aborts
            // with "Simple and complex filtering cannot be used together
            // for the same stream" before a single frame is encoded.
            .arg("-filter_complex")
            .arg(format!(
                "crop='min(iw,ih)':'min(iw,ih)',scale='min({max_dimension},iw)':'min({max_dimension},ih)':force_original_aspect_ratio=decrease[v]"
            ))
            .arg("-map")
            .arg("[v]")
            .arg("-frames:v")
            .arg("1")
            .arg("-c:v")
            .arg("libsvtav1")
            // Preset 13 (fastest): thumbnails are 360–1024px displays, where
            // the extra compression efficiency of the slow presets is not
            // visible but the encode time is — measured ~25% faster per
            // thumbnail, which is what a cold grid page of 60 tiles feels.
            .arg("-preset")
            .arg("13")
            .arg("-crf")
            .arg("32")
            .arg(&temporary);
        let output = command.output().await.ok()?;
        if !output.status.success() {
            let _ = tokio::fs::remove_file(&temporary).await;
            // Generation is best-effort: consumers fall back to the original
            // file, so a failure is non-fatal (a warn, not an error). Keep
            // FFmpeg's stderr so the cause is diagnosable, and memoize it so
            // the same broken source is not re-encoded (and re-logged) on
            // every request.
            let detail = String::from_utf8_lossy(&output.stderr)
                .trim()
                .chars()
                .take(400)
                .collect::<String>();
            image_thumb_failure_memoize(&cache_path);
            warn!(
                ffmpeg = %ffmpeg,
                path = %media.path.display(),
                detail = %detail,
                "thumbnail generation failed"
            );
            return None;
        }
        let bytes = tokio::fs::read(&temporary).await.ok()?;
        if tokio::fs::rename(&temporary, &cache_path).await.is_err() {
            let _ = tokio::fs::remove_file(&temporary).await;
        }
        Some(bytes)
    }
    .await;
    drop(guard);
    release_image_thumb_lock(cache_path.as_path(), &lock);
    result
}

fn release_image_thumb_lock(cache_path: &Path, lock: &Arc<tokio::sync::Mutex<()>>) {
    if Arc::strong_count(lock) != 2 {
        return;
    }
    if let Ok(mut locks) = IMAGE_THUMBNAIL_LOCKS.get_or_init(Default::default).lock() {
        locks.remove(cache_path);
    }
}

/// True when this exact thumbnail (same source size/mtime/dimension) already
/// failed to encode, so the caller skips re-running FFmpeg.
fn image_thumb_failure_is_memoized(cache_path: &Path) -> bool {
    IMAGE_THUMBNAIL_FAILURES
        .get()
        .and_then(|failures| failures.lock().ok())
        .is_some_and(|set| set.contains(cache_path))
}

/// Record that `cache_path` failed to encode so subsequent requests fall back
/// to the original instead of re-running FFmpeg.
fn image_thumb_failure_memoize(cache_path: &Path) {
    if let Ok(mut set) = IMAGE_THUMBNAIL_FAILURES.get_or_init(Default::default).lock() {
        set.insert(cache_path.to_path_buf());
    }
}

#[derive(Clone)]
pub(crate) struct SyncAssetRow {
    pub(crate) asset_id: String,
    pub(crate) update_id: String,
    pub(crate) checksum: String,
    pub(crate) original_filename: String,
    pub(crate) width: i64,
    pub(crate) height: i64,
    pub(crate) file_created_at: i64,
    pub(crate) file_modified_at: i64,
    pub(crate) created_at: i64,
    pub(crate) file_size: i64,
}

pub(crate) struct SyncAssetDelete {
    pub(crate) create_id: String,
    pub(crate) asset_id: String,
}

/// Keep the sync asset tables in line with the current inventory: insert
/// assets that are not present yet, move gone or now-hidden assets to the
/// delete audit, and refresh change markers when a file changed on disk.
/// Set-based SQL keeps this cheap even for large libraries
/// (`@rules.harbinger.no_request_storms`).
pub(crate) fn reconcile_sync_assets(state: &AppState) -> Result<(), String> {
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return Err("Configuration is unavailable".to_owned());
    };
    let Ok(connection) = state.db.lock() else {
        return Err("Media database is unavailable".to_owned());
    };
    let media_index = media_snapshot(state);
    let desired: Vec<Media> = config
        .libraries
        .iter()
        .filter(|library| library.enabled && is_image_library(&library.kind))
        .flat_map(|library| media_index.iter().filter(|media| media_in_library(media, library)))
        .cloned()
        .collect();
    let desired_keys: HashSet<String> = desired.iter().map(|media| media.id.clone()).collect();
    let mut statement = connection
        .prepare("SELECT media_key, asset_id, modified, file_size FROM sync_asset")
        .map_err(|error| format!("Could not read sync assets: {error}"))?;
    let existing: HashMap<String, (String, i64, i64)> = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })
        .map_err(|error| format!("Could not read sync assets: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?
        .into_iter()
        .map(|(key, asset_id, modified, file_size)| (key, (asset_id, modified, file_size)))
        .collect();
    let transaction = connection
        .unchecked_transaction()
        .map_err(|error| format!("Could not start sync transaction: {error}"))?;
    for media in &desired {
        let modified = media_modified_at(media) as i64;
        match existing.get(&media.id) {
            Some((_asset_id, stored_modified, stored_size)) => {
                if *stored_modified != modified || *stored_size as u64 != media.size {
                    let _ = transaction.execute(
                        "UPDATE sync_asset SET update_id = ?1, modified = ?2, file_size = ?3 WHERE media_key = ?4",
                        params![Uuid::now_v7().to_string(), modified, media.size as i64, media.id],
                    );
                }
            }
            None => {
                let info = image_info_read(&transaction, media);
                let (width, height, taken_at, checksum) = match info {
                    Some(info) => (info.width, info.height, info.taken_at, info.checksum),
                    None => (0, 0, modified, String::new()),
                };
                let filename = media
                    .path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| media.title.clone());
                let _ = transaction.execute(
                    "INSERT INTO sync_asset (asset_id, update_id, create_id, media_key, owner_id, checksum, original_filename, width, height, file_created_at, file_modified_at, created_at, modified, file_size)
                     VALUES (?1, ?2, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?9, ?9, ?10, ?11)",
                    params![
                        immich_asset_id(&media.id).to_string(),
                        Uuid::now_v7().to_string(),
                        media.id,
                        immich_user_id().to_string(),
                        checksum,
                        filename,
                        width,
                        height,
                        taken_at,
                        modified,
                        media.size as i64
                    ],
                );
            }
        }
    }
    for (media_key, (asset_id, _, _)) in existing.iter() {
        if desired_keys.contains(media_key) {
            continue;
        }
        let _ = transaction.execute(
            "INSERT INTO sync_asset_audit (create_id, asset_id, media_key) VALUES (?1, ?2, ?3)
             ON CONFLICT(asset_id) DO UPDATE SET create_id = excluded.create_id, media_key = excluded.media_key",
            params![Uuid::now_v7().to_string(), asset_id, media_key],
        );
        let _ = transaction.execute(
            "DELETE FROM sync_asset WHERE media_key = ?1",
            [media_key],
        );
    }
    transaction
        .commit()
        .map_err(|error| format!("Could not commit sync assets: {error}"))?;
    Ok(())
}

/// Whether a media item belongs to the given library.
pub(crate) fn media_in_library(media: &Media, library: &ConfigLibrary) -> bool {
    crate::harbinger::media_in_library(media, library)
}

/// Snapshot the sync asset tables for one stream: current assets ordered by
/// `update_id`, and the delete audit.
pub(crate) fn sync_asset_view(
    state: &AppState,
) -> Result<(Vec<SyncAssetRow>, Vec<SyncAssetDelete>), String> {
    let Ok(connection) = state.db.lock() else {
        return Err("Media database is unavailable".to_owned());
    };
    let mut statement = connection
        .prepare(
            "SELECT asset_id, update_id, checksum, original_filename, width, height, file_created_at, file_modified_at, created_at, file_size
             FROM sync_asset ORDER BY update_id",
        )
        .map_err(|error| format!("Could not read sync assets: {error}"))?;
    let assets = statement
        .query_map([], |row| {
            Ok(SyncAssetRow {
                asset_id: row.get(0)?,
                update_id: row.get(1)?,
                checksum: row.get(2)?,
                original_filename: row.get(3)?,
                width: row.get(4)?,
                height: row.get(5)?,
                file_created_at: row.get(6)?,
                file_modified_at: row.get(7)?,
                created_at: row.get(8)?,
                file_size: row.get(9)?,
            })
        })
        .map_err(|error| format!("Could not read sync assets: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    let mut delete_statement = connection
        .prepare("SELECT create_id, asset_id FROM sync_asset_audit ORDER BY create_id")
        .map_err(|error| format!("Could not read sync deletes: {error}"))?;
    let deletes = delete_statement
        .query_map([], |row| {
            Ok(SyncAssetDelete {
                create_id: row.get(0)?,
                asset_id: row.get(1)?,
            })
        })
        .map_err(|error| format!("Could not read sync deletes: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    Ok((assets, deletes))
}

pub(crate) fn sync_checkpoint_store(
    state: &AppState,
    session_id: &str,
    entity_type: &str,
    ack: &str,
) {
    if let Ok(connection) = state.db.lock() {
        let _ = connection.execute(
            "INSERT INTO sync_checkpoint (session_id, entity_type, ack) VALUES (?1, ?2, ?3)
             ON CONFLICT(session_id, entity_type) DO UPDATE SET ack = excluded.ack",
            params![session_id, entity_type, ack],
        );
    }
}

pub(crate) fn sync_checkpoint_get(state: &AppState, session_id: &str) -> HashMap<String, String> {
    let Ok(connection) = state.db.lock() else {
        return HashMap::new();
    };
    let mut result = HashMap::new();
    if let Ok(mut statement) = connection.prepare(
        "SELECT entity_type, ack FROM sync_checkpoint WHERE session_id = ?1",
    ) {
        if let Ok(rows) = statement.query_map([session_id], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        }) {
            for row in rows {
                let Ok((entity_type, ack)) = row else { continue };
                result.insert(entity_type, ack);
            }
        }
    }
    result
}

pub(crate) fn sync_checkpoint_delete(state: &AppState, session_id: &str, types: &[&str]) {
    if let Ok(connection) = state.db.lock() {
        for entity_type in types {
            let _ = connection.execute(
                "DELETE FROM sync_checkpoint WHERE session_id = ?1 AND entity_type = ?2",
                params![session_id, entity_type],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_type_detection_covers_common_formats() {
        assert_eq!(
            image_media_type(Path::new("a/b/photo.JPG")),
            Some(("jpeg", "image/jpeg"))
        );
        assert_eq!(
            image_media_type(Path::new("a/b/photo.png")),
            Some(("png", "image/png"))
        );
        assert_eq!(
            image_media_type(Path::new("a/b/photo.heic")),
            Some(("heic", "image/heif"))
        );
        assert_eq!(
            image_media_type(Path::new("a/b/photo.hif")),
            Some(("heic", "image/heif"))
        );
        assert_eq!(image_media_type(Path::new("a/b/video.mp4")), None);
        assert_eq!(image_media_type(Path::new("a/b/notes.txt")), None);
    }

    #[test]
    fn library_item_type_is_kind_aware() {
        assert_eq!(
            library_item_type("images", Path::new("a/photo.jpg")),
            Some(("jpeg", "image/jpeg"))
        );
        // A photo file inside a movie library must not become media.
        assert_eq!(library_item_type("movie", Path::new("a/poster.jpg")), None);
        assert_eq!(
            library_item_type("movie", Path::new("a/movie.mp4")),
            Some(("mp4", "video/mp4"))
        );
        // An `images` library also accepts video containers (a photo folder
        // commonly holds clips / Live Photos); they are handled per-item.
        assert_eq!(
            library_item_type("images", Path::new("a/movie.mp4")),
            Some(("mp4", "video/mp4"))
        );
        assert!(is_image_item(Path::new("a/photo.jpg")));
        assert!(!is_image_item(Path::new("a/movie.mp4")));
    }

    #[test]
    fn image_scan_skips_reindexing_unchanged_files() {
        // The scan-time skip decision rests on image_info_read comparing the
        // stored row against the file's *current* size and modification time;
        // pin that contract so a routine scan keeps skipping already-indexed
        // libraries instead of re-reading every file
        // (@rules.harbinger.no_request_storms).
        use std::io::Write as _;
        let db = Connection::open_in_memory().unwrap();
        db.execute(
            "CREATE TABLE image_info (
                media_key TEXT PRIMARY KEY,
                width INTEGER NOT NULL DEFAULT 0,
                height INTEGER NOT NULL DEFAULT 0,
                taken_at INTEGER NOT NULL DEFAULT 0,
                checksum TEXT NOT NULL DEFAULT '',
                indexed_at INTEGER NOT NULL DEFAULT 0,
                file_size INTEGER NOT NULL DEFAULT 0,
                modified INTEGER NOT NULL DEFAULT 0,
                exif TEXT
            )",
            [],
        )
        .unwrap();

        let dir = std::env::temp_dir().join(format!(
            "hb-image-index-skip-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("photo.bin");
        {
            let mut file = std::fs::File::create(&path).unwrap();
            file.write_all(b"photo-bytes").unwrap();
        }
        let size = std::fs::metadata(&path).unwrap().len();
        let modified = std::fs::metadata(&path)
            .unwrap()
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let media = Media {
            id: "1-1".to_owned(),
            title: String::new(),
            path,
            size,
            container: String::new(),
            mime: String::new(),
            metadata_revision: 0,
            modified_at: 0,
        };

        // No index row: the file must be indexed.
        assert!(image_info_read(&db, &media).is_none());

        // A row matching the file's current size and modification time: skip.
        db.execute(
            "INSERT INTO image_info (media_key, width, height, taken_at, checksum, indexed_at, file_size, modified, exif)
             VALUES (?1, 1, 1, 0, 'abc', 0, ?2, ?3, '{}')",
            params![media.id, size as i64, modified],
        )
        .unwrap();
        assert!(image_info_read(&db, &media).is_some());

        // The file grew: the row is stale, index again.
        db.execute("UPDATE image_info SET file_size = ?1", params![size as i64 + 1])
            .unwrap();
        assert!(image_info_read(&db, &media).is_none());

        // The file was touched: the row is stale, index again.
        db.execute(
            "UPDATE image_info SET file_size = ?1, modified = ?2",
            params![size as i64, modified + 1],
        )
        .unwrap();
        assert!(image_info_read(&db, &media).is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn immich_ids_are_stable_and_well_formed() {
        let first = immich_asset_id("3-7");
        let second = immich_asset_id("3-7");
        assert_eq!(first, second);
        assert_ne!(first, immich_asset_id("3-8"));
        assert!(!first.is_nil());
        assert_eq!(immich_user_id().to_string().len(), 36);
    }
}
