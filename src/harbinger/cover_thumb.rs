//! Small AVIF thumbnails and blur-up placeholders for media covers
//! (`@rules.harbinger.grid_artwork_small_avif`).
//!
//! Source covers (TMDB posters, uploaded art, folder covers) can be megabytes;
//! the web grid only ever shows a ~300px tile. This module pre-generates a
//! small AVIF (`thumbnail/cover.avif`) so list surfaces serve kilobytes
//! instead of the full-size source. A second, tiny source-aspect AVIF
//! (`thumbnail/placeholder.avif`) lets the shared client renderer blur up
//! while either a thumbnail or a full cover is loading. Full covers stay
//! available for the detail hero, banner, and Plex clients.
//!
//! Both assets are written to a *managed* location — beside a cover Harbinger
//! stores, or in the item's sidecar directory for a read-only folder cover
//! that config mode must never write beside (`@rules.harbinger
//! .config_storage_read_only`).

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

/// Grid tiles render around 240-300px; 360px on the long side is the same
/// size class as the image grid thumbnails (IMAGE_GRID_THUMB) and stays well
/// under a hundred kilobytes in AVIF while preserving the source aspect.
const COVER_THUMB_MAX_DIMENSION: u32 = 360;
/// Blur-up placeholders are deliberately tiny; the full image remains the
/// only large request. Source aspect is preserved for detail-view covers.
pub(crate) const COVER_PLACEHOLDER_MAX_DIMENSION: u32 = 32;
static COVER_THUMB_LIMIT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);
static COVER_THUMB_LOCKS: OnceLock<
    std::sync::Mutex<HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>>,
> = OnceLock::new();
static COVER_THUMB_FAILURES: OnceLock<std::sync::Mutex<HashSet<PathBuf>>> = OnceLock::new();

#[cfg(test)]
static TEST_FFMPEG: std::sync::OnceLock<std::sync::Mutex<Option<String>>> =
    std::sync::OnceLock::new();

#[cfg(test)]
pub(crate) fn set_test_ffmpeg(path: &str) {
    TEST_FFMPEG
        .get_or_init(Default::default)
        .lock()
        .unwrap()
        .replace(path.to_owned());
}

pub(crate) fn ffmpeg_binary() -> String {
    #[cfg(test)]
    if let Some(path) = TEST_FFMPEG
        .get()
        .and_then(|m| m.lock().ok().and_then(|m| m.clone()))
    {
        return path;
    }
    std::env::var("HARBINGER_FFMPEG").unwrap_or_else(|_| "ffmpeg".to_owned())
}

fn thumbnail_directory(cover_source: &Path) -> PathBuf {
    cover_source
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(cover_source)
        .join("thumbnail")
}

/// The 360px thumbnail stored beside a cover source file:
/// `<cover dir>/thumbnail/cover.avif`.
pub(crate) fn cover_thumb_path(cover_source: &Path) -> PathBuf {
    thumbnail_directory(cover_source).join("cover.avif")
}

/// The tiny blur-up placeholder stored in `directory`, using the same
/// extension-specific filename as the beside-the-cover cache. Keeping the
/// directory explicit lets books and audiobooks retain their managed sidecar
/// location instead of writing into a read-only media folder.
pub(crate) fn cover_placeholder_path_in(cover_source: &Path, directory: &Path) -> PathBuf {
    // Sidecar episode stills share one directory per season.
    if let Some(name) = cover_source.file_name().filter(|name| *name != "cover.jpg") {
        let mut filename = name.to_owned();
        filename.push(".placeholder.avif");
        return directory.join(filename);
    }
    directory.join("placeholder.avif")
}

/// The tiny blur-up placeholder stored beside a cover source file:
/// `<cover dir>/thumbnail/placeholder.avif` for `cover.jpg`, or an
/// extension-specific sibling for other cover formats.
pub(crate) fn cover_placeholder_path(cover_source: &Path) -> PathBuf {
    cover_placeholder_path_in(cover_source, &thumbnail_directory(cover_source))
}

fn cover_thumb_lock(path: &Path) -> Option<Arc<tokio::sync::Mutex<()>>> {
    let locks = COVER_THUMB_LOCKS.get_or_init(Default::default);
    let mut locks = locks.lock().ok()?;
    Some(
        locks
            .entry(path.to_path_buf())
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone(),
    )
}

fn release_cover_thumb_lock(path: &Path, lock: &Arc<tokio::sync::Mutex<()>>) {
    if Arc::strong_count(lock) != 2 {
        return;
    }
    if let Ok(mut locks) = COVER_THUMB_LOCKS.get_or_init(Default::default).lock() {
        locks.remove(path);
    }
}

fn cover_thumb_failure_is_memoized(path: &Path) -> bool {
    COVER_THUMB_FAILURES
        .get()
        .and_then(|failures| failures.lock().ok())
        .is_some_and(|failures| failures.contains(path))
}

fn cover_thumb_failure_memoize(path: &Path) {
    if let Ok(mut failures) = COVER_THUMB_FAILURES.get_or_init(Default::default).lock() {
        failures.insert(path.to_path_buf());
    }
}

fn cover_thumb_failure_clear(path: &Path) {
    if let Ok(mut failures) = COVER_THUMB_FAILURES.get_or_init(Default::default).lock() {
        failures.remove(path);
    }
}

/// Generate (or return the cached) source-aspect AVIF at `output_path`.
/// Best-effort: callers fall back to the normal artwork response when this
/// fails. The semaphore and per-path lock bound cold grids and cover refreshes.
async fn ensure_avif_at(
    cover_source: &Path,
    output_path: &Path,
    max_dimension: u32,
) -> Option<PathBuf> {
    if tokio::fs::metadata(output_path).await.is_ok() {
        return Some(output_path.to_path_buf());
    }
    if cover_thumb_failure_is_memoized(output_path) {
        return None;
    }
    let lock = cover_thumb_lock(output_path)?;
    let guard = lock.lock().await;
    let result = async {
        if tokio::fs::metadata(output_path).await.is_ok() {
            return Some(output_path.to_path_buf());
        }
        if cover_thumb_failure_is_memoized(output_path) {
            return None;
        }
        let _permit = COVER_THUMB_LIMIT.acquire().await.ok()?;
        let ffmpeg = ffmpeg_binary();
        if let Some(parent) = output_path.parent() {
            tokio::fs::create_dir_all(parent).await.ok()?;
        }
        // The temporary file keeps a real `.avif` extension: FFmpeg picks the
        // output format from the extension. Include the output stem so two
        // different assets cannot share a temporary name in one process.
        let temporary = output_path.with_file_name(format!(
            "tmp-{}-{}.avif",
            std::process::id(),
            output_path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("artwork")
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
            .arg(cover_source)
            // Preserve the source aspect for both grid tiles and detail covers.
            .arg("-filter_complex")
            .arg(format!(
                "scale='min({max_dimension},iw)':'min({max_dimension},ih)':force_original_aspect_ratio=decrease[v]"
            ))
            .arg("-map")
            .arg("[v]")
            .arg("-frames:v")
            .arg("1")
            .arg("-c:v")
            .arg("libsvtav1")
            .arg("-preset")
            .arg(if max_dimension <= COVER_PLACEHOLDER_MAX_DIMENSION {
                "13"
            } else {
                "5"
            })
            .arg("-crf")
            .arg("32")
            .arg(&temporary);
        let output = command.output().await.ok()?;
        if !output.status.success() {
            let _ = tokio::fs::remove_file(&temporary).await;
            cover_thumb_failure_memoize(output_path);
            tracing::debug!(
                cover = %cover_source.display(),
                "artwork thumbnail generation failed; serving the full cover"
            );
            return None;
        }
        if tokio::fs::rename(&temporary, output_path).await.is_err() {
            let _ = tokio::fs::remove_file(&temporary).await;
            return None;
        }
        Some(output_path.to_path_buf())
    }
    .await;
    drop(guard);
    release_cover_thumb_lock(output_path, &lock);
    result
}

/// Generate (or return the cached) 360px AVIF thumbnail for `cover_source`,
/// written to `thumb_path`.
pub(crate) async fn ensure_cover_thumb_at(
    cover_source: &Path,
    thumb_path: &Path,
) -> Option<PathBuf> {
    ensure_avif_at(cover_source, thumb_path, COVER_THUMB_MAX_DIMENSION).await
}

/// Generate (or return the cached) 32px source-aspect blur-up placeholder.
pub(crate) async fn ensure_cover_placeholder_at(
    cover_source: &Path,
    placeholder_path: &Path,
) -> Option<PathBuf> {
    ensure_avif_at(
        cover_source,
        placeholder_path,
        COVER_PLACEHOLDER_MAX_DIMENSION,
    )
    .await
}

/// Generate (or return the cached) AVIF thumbnail beside a cover source:
/// `<cover dir>/thumbnail/cover.avif`. Used for covers Harbinger stores.
pub(crate) async fn ensure_cover_thumb(cover_source: &Path) -> Option<PathBuf> {
    let thumb = cover_thumb_path(cover_source);
    ensure_cover_thumb_at(cover_source, &thumb).await
}

/// Generate (or return the cached) blur-up placeholder beside a cover source.
pub(crate) async fn ensure_cover_placeholder(cover_source: &Path) -> Option<PathBuf> {
    let placeholder = cover_placeholder_path(cover_source);
    ensure_cover_placeholder_at(cover_source, &placeholder).await
}

/// Regenerate both derived assets after a cover source was written or
/// replaced. A replaced cover must not keep a stale thumbnail or placeholder
/// (`@rules.harbinger.grid_artwork_small_avif`). Background-only and bounded
/// by `COVER_THUMB_LIMIT`; callers never wait on it.
pub(crate) fn refresh_cover_thumb(cover_source: PathBuf) {
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move {
            let thumb = cover_thumb_path(&cover_source);
            let placeholder = cover_placeholder_path(&cover_source);
            for path in [&thumb, &placeholder] {
                cover_thumb_failure_clear(path);
                if tokio::fs::metadata(path).await.is_ok() {
                    let _ = tokio::fs::remove_file(path).await;
                }
            }
            let _ = ensure_cover_thumb(&cover_source).await;
            let _ = ensure_cover_placeholder(&cover_source).await;
        });
    }
}

fn ensure_avif_at_background(cover_source: PathBuf, output_path: PathBuf, max_dimension: u32) {
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move {
            let _ = ensure_avif_at(&cover_source, &output_path, max_dimension).await;
        });
    }
}

/// Schedule tiny placeholder generation at an explicit path. Like the 360px
/// thumbnail, this is idempotent and never blocks the artwork request.
pub(crate) fn ensure_cover_placeholder_at_background(
    cover_source: PathBuf,
    placeholder_path: PathBuf,
) {
    ensure_avif_at_background(
        cover_source,
        placeholder_path,
        COVER_PLACEHOLDER_MAX_DIMENSION,
    );
}

async fn cached_avif_at(
    cover_source: &Path,
    output_path: &Path,
    max_dimension: u32,
) -> Option<Vec<u8>> {
    if let Ok(bytes) = tokio::fs::read(output_path).await {
        return Some(bytes);
    }
    ensure_avif_at_background(
        cover_source.to_path_buf(),
        output_path.to_path_buf(),
        max_dimension,
    );
    None
}

/// List-surface cover delivery
/// (`@rules.harbinger.grid_artwork_small_avif`): the ready thumbnail bytes at
/// `thumb_path`, or `None` after scheduling background generation — the caller
/// serves the full cover at once. The request never waits on generation.
pub(crate) async fn cached_cover_thumb_at(
    cover_source: &Path,
    thumb_path: &Path,
) -> Option<Vec<u8>> {
    cached_avif_at(cover_source, thumb_path, COVER_THUMB_MAX_DIMENSION).await
}

/// List-surface cover delivery using the beside-the-cover thumbnail path.
pub(crate) async fn cached_cover_thumb(cover_source: &Path) -> Option<Vec<u8>> {
    let thumb = cover_thumb_path(cover_source);
    cached_cover_thumb_at(cover_source, &thumb).await
}

/// Cached tiny placeholder delivery. A miss schedules generation in the
/// background and returns `None`, allowing the caller to serve its normal
/// artwork fallback without waiting for FFmpeg.
pub(crate) async fn cached_cover_placeholder_at(
    cover_source: &Path,
    placeholder_path: &Path,
) -> Option<Vec<u8>> {
    cached_avif_at(
        cover_source,
        placeholder_path,
        COVER_PLACEHOLDER_MAX_DIMENSION,
    )
    .await
}

/// Cached tiny placeholder delivery using the beside-the-cover path.
pub(crate) async fn cached_cover_placeholder(cover_source: &Path) -> Option<Vec<u8>> {
    let placeholder = cover_placeholder_path(cover_source);
    cached_cover_placeholder_at(cover_source, &placeholder).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnail_lives_beside_the_cover() {
        assert_eq!(
            cover_thumb_path(Path::new("/media/.hbgr/cover.jpg")),
            PathBuf::from("/media/.hbgr/thumbnail/cover.avif")
        );
        assert_eq!(
            cover_thumb_path(Path::new("/config/data/ab/abc123/cover.jpg")),
            PathBuf::from("/config/data/ab/abc123/thumbnail/cover.avif")
        );
    }

    #[test]
    fn placeholder_lives_beside_the_cover_without_sharing_the_grid_asset() {
        assert_ne!(
            cover_placeholder_path(Path::new("/media/.hbgr/episodes/S01E01.jpg")),
            cover_placeholder_path(Path::new("/media/.hbgr/episodes/S01E02.jpg"))
        );
        assert_eq!(
            cover_placeholder_path(Path::new("/media/.hbgr/cover.jpg")),
            PathBuf::from("/media/.hbgr/thumbnail/placeholder.avif")
        );
        assert_ne!(
            cover_placeholder_path(Path::new("/media/.hbgr/cover.jpg")),
            cover_thumb_path(Path::new("/media/.hbgr/cover.jpg"))
        );
    }
}
