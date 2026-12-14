//! Small AVIF thumbnails for media covers (`@rules.harbinger.grid_artwork_small_avif`).
//!
//! Source covers (TMDB posters, uploaded art, folder covers) can be megabytes;
//! the web grid only ever shows a ~300px tile. This module pre-generates a
//! small AVIF (`thumbnail/cover.avif`) so list surfaces serve kilobytes
//! instead of the full-size source. Full covers stay available for the detail
//! hero, banner, and Plex clients.
//!
//! The thumbnail is written to a *managed* location — beside a cover Harbinger
//! stores, or in the item's sidecar directory for a read-only folder cover
//! that config mode must never write beside (`@rules.harbinger
//! .config_storage_read_only`).

use std::path::{Path, PathBuf};

/// Grid tiles render around 240-300px; 360px on the long side is the same
/// size class as the image grid thumbnails (IMAGE_GRID_THUMB) and stays well
/// under a hundred kilobytes in AVIF while preserving the source aspect.
const COVER_THUMB_MAX_DIMENSION: u32 = 360;
static COVER_THUMB_LIMIT: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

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

/// The thumbnail stored beside a cover source file: `<cover dir>/thumbnail/cover.avif`.
/// Cover sources are files; the path never depends on the filesystem so it
/// stays stable for logging and tests.
pub(crate) fn cover_thumb_path(cover_source: &Path) -> PathBuf {
    let directory = cover_source
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(cover_source);
    directory.join("thumbnail").join("cover.avif")
}

/// Generate (or return the cached) AVIF thumbnail for `cover_source`, written
/// to `thumb_path`. Best-effort: callers fall back to the full cover when this
/// fails. `thumb_path` is a managed location (beside a stored cover, or the
/// item's sidecar dir for a read-only folder cover).
pub(crate) async fn ensure_cover_thumb_at(
    cover_source: &Path,
    thumb_path: &Path,
) -> Option<PathBuf> {
    if tokio::fs::metadata(thumb_path).await.is_ok() {
        return Some(thumb_path.to_path_buf());
    }
    let _permit = COVER_THUMB_LIMIT.acquire().await.ok()?;
    if tokio::fs::metadata(thumb_path).await.is_ok() {
        return Some(thumb_path.to_path_buf());
    }
    let ffmpeg = ffmpeg_binary();
    if let Some(parent) = thumb_path.parent() {
        tokio::fs::create_dir_all(parent).await.ok()?;
    }
    // The temporary file keeps a real `.avif` extension: FFmpeg picks the
    // output format from the extension.
    let temporary = thumb_path.with_file_name(format!("tmp-{}.avif", std::process::id()));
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
        // Posters are portrait; scale the long side down, never up.
        .arg("-filter_complex")
        .arg(format!(
            "scale='min({COVER_THUMB_MAX_DIMENSION},iw)':'min({COVER_THUMB_MAX_DIMENSION},ih)':force_original_aspect_ratio=decrease[v]"
        ))
        .arg("-map")
        .arg("[v]")
        .arg("-frames:v")
        .arg("1")
        .arg("-c:v")
        .arg("libsvtav1")
        .arg("-preset")
        .arg("5")
        .arg("-crf")
        .arg("32")
        .arg(&temporary);
    let output = command.output().await.ok()?;
    if !output.status.success() {
        let _ = tokio::fs::remove_file(&temporary).await;
        tracing::debug!(
            cover = %cover_source.display(),
            "cover thumbnail generation failed; serving the full cover"
        );
        return None;
    }
    if tokio::fs::rename(&temporary, thumb_path).await.is_err() {
        let _ = tokio::fs::remove_file(&temporary).await;
        return None;
    }
    Some(thumb_path.to_path_buf())
}

/// Generate (or return the cached) AVIF thumbnail beside a cover source:
/// `<cover dir>/thumbnail/cover.avif`. Used for covers Harbinger stores.
pub(crate) async fn ensure_cover_thumb(cover_source: &Path) -> Option<PathBuf> {
    let thumb = cover_thumb_path(cover_source);
    ensure_cover_thumb_at(cover_source, &thumb).await
}

/// Regenerate the thumbnail after a cover source was written or replaced:
/// a replaced cover must not keep its stale thumbnail
/// (`@rules.harbinger.grid_artwork_small_avif`). Background-only and bounded
/// by `COVER_THUMB_LIMIT`; callers never wait on it.
pub(crate) fn refresh_cover_thumb(cover_source: PathBuf) {
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move {
            let thumb = cover_thumb_path(&cover_source);
            if tokio::fs::metadata(&thumb).await.is_ok() {
                let _ = tokio::fs::remove_file(&thumb).await;
            }
            let _ = ensure_cover_thumb(&cover_source).await;
        });
    }
}

/// Schedule thumbnail generation at an explicit path without invalidating an
/// existing one: idempotent and double-checked, so delivery may call it on
/// every request while a thumbnail is still missing. The request never waits.
pub(crate) fn ensure_cover_thumb_at_background(cover_source: PathBuf, thumb_path: PathBuf) {
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move {
            let _ = ensure_cover_thumb_at(&cover_source, &thumb_path).await;
        });
    }
}

/// List-surface cover delivery
/// (`@rules.harbinger.grid_artwork_small_avif`): the ready thumbnail bytes at
/// `thumb_path`, or `None` after scheduling background generation — the caller
/// serves the full cover at once. The request never waits on generation.
pub(crate) async fn cached_cover_thumb_at(
    cover_source: &Path,
    thumb_path: &Path,
) -> Option<Vec<u8>> {
    if let Ok(bytes) = tokio::fs::read(thumb_path).await {
        return Some(bytes);
    }
    ensure_cover_thumb_at_background(
        cover_source.to_path_buf(),
        thumb_path.to_path_buf(),
    );
    None
}

/// List-surface cover delivery using the beside-the-cover thumbnail path.
pub(crate) async fn cached_cover_thumb(cover_source: &Path) -> Option<Vec<u8>> {
    let thumb = cover_thumb_path(cover_source);
    cached_cover_thumb_at(cover_source, &thumb).await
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
}
