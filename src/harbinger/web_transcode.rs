//! On-the-fly HLS transcoding for video containers browsers cannot demux
//! (AVI, FLV, WMV).
//!
//! The playlist is a static VOD list computed from the source duration; each
//! 4-second segment is transcoded to MPEG-TS by FFmpeg on demand and cached
//! on disk, so playback starts as soon as the first segment is ready, seeking
//! transcodes only the segment jumped to, and the source file is untouched.
//! No request waits for a whole-file conversion
//! (`@rules.harbinger.interactive_priority`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use tokio::sync::Semaphore;

use super::{AppState, Media};

const SEGMENT_SECONDS: f64 = 4.0;
const SEGMENT_CONCURRENCY: usize = 2;
const CACHE_DIRS_KEEP: usize = 3;

static SEGMENT_LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>>> =
    OnceLock::new();
static LIMITER: OnceLock<Arc<Semaphore>> = OnceLock::new();
static DURATIONS: OnceLock<Mutex<HashMap<PathBuf, f64>>> = OnceLock::new();

/// Containers the built-in web player cannot demux; they are streamed as HLS
/// transcoded segments. The Plex surface still serves the original directly.
pub(crate) fn needs_web_transcode(container: &str) -> bool {
    matches!(
        container.to_ascii_lowercase().as_str(),
        "avi" | "flv" | "wmv"
    )
}

/// `GET /web/hls?id=<mid>` (playlist) or `...&segment=N` (one segment).
pub(crate) async fn hls_response(
    state: &AppState,
    media: &Media,
    segment: Option<usize>,
) -> Response {
    if !needs_web_transcode(&media.container) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match segment {
        Some(index) => segment_response(state, media, index).await,
        None => playlist_response(state, media).await,
    }
}

fn cache_root(state: &AppState) -> PathBuf {
    state
        .config_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("transcode-cache")
}

fn cache_name(media: &Media) -> String {
    let id = media
        .id
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_') {
                character
            } else {
                '_'
            }
        })
        .collect::<String>();
    format!("hls-{id}-{}-{}", media.modified_at, media.size)
}

fn cache_dir(state: &AppState, media: &Media) -> PathBuf {
    cache_root(state).join(cache_name(media))
}

fn segment_name(index: usize) -> String {
    format!("segment-{index:05}.ts")
}

fn segment_start(index: usize) -> f64 {
    index as f64 * SEGMENT_SECONDS
}

fn segment_count(duration: f64) -> usize {
    (duration / SEGMENT_SECONDS).ceil().max(1.0) as usize
}

fn segment_duration(duration: f64, index: usize) -> f64 {
    (duration - segment_start(index)).clamp(0.001, SEGMENT_SECONDS)
}

fn ffmpeg_binary() -> String {
    std::env::var("HARBINGER_FFMPEG").unwrap_or_else(|_| "ffmpeg".to_owned())
}

fn ffprobe_binary() -> String {
    std::env::var("HARBINGER_FFPROBE").unwrap_or_else(|_| "ffprobe".to_owned())
}

fn durations() -> &'static Mutex<HashMap<PathBuf, f64>> {
    DURATIONS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn segment_locks() -> &'static Mutex<HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>> {
    SEGMENT_LOCKS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn segment_lock(path: &Path) -> Arc<tokio::sync::Mutex<()>> {
    let mut locks = segment_locks()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    Arc::clone(
        locks
            .entry(path.to_path_buf())
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(()))),
    )
}

fn limiter() -> Arc<Semaphore> {
    Arc::clone(
        LIMITER.get_or_init(|| Arc::new(Semaphore::new(SEGMENT_CONCURRENCY))),
    )
}

async fn cached_file_len(path: &Path) -> Option<u64> {
    tokio::fs::metadata(path)
        .await
        .ok()
        .filter(|metadata| metadata.is_file() && metadata.len() > 0)
        .map(|metadata| metadata.len())
}

async fn media_duration(state: &AppState, media: &Media) -> Result<f64, String> {
    let key = cache_dir(state, media);
    if let Some(duration) = durations()
        .lock()
        .ok()
        .and_then(|map| map.get(&key).copied())
    {
        return Ok(duration);
    }
    if let Some(seconds) = super::media_info_for(state, media)
        .await
        .and_then(|info| super::technical_duration_ms(&info))
        .filter(|milliseconds| *milliseconds > 0)
        .map(|milliseconds| milliseconds as f64 / 1000.0)
    {
        if let Ok(mut map) = durations().lock() {
            map.insert(key, seconds);
        }
        return Ok(seconds);
    }
    let output = tokio::time::timeout(
        Duration::from_secs(10),
        tokio::process::Command::new(ffprobe_binary())
            .args([
                "-v",
                "error",
                "-show_entries",
                "format=duration",
                "-of",
                "default=noprint_wrappers=1:nokey=1",
            ])
            .arg(&media.path)
            .stdin(Stdio::null())
            .output(),
    )
    .await
    .map_err(|_| "timed out probing the video duration".to_owned())?
    .map_err(|error| format!("could not run ffprobe: {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(stderr
            .lines()
            .rev()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("could not probe the video duration")
            .to_owned());
    }
    let duration = String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|duration| duration.is_finite() && *duration > 0.0)
        .ok_or_else(|| "the video has no readable duration".to_owned())?;
    if let Ok(mut map) = durations().lock() {
        map.insert(key, duration);
    }
    Ok(duration)
}

fn render_playlist(media_id: &str, duration: f64) -> String {
    let count = segment_count(duration);
    let target = SEGMENT_SECONDS.ceil().max(1.0) as u64;
    let mut playlist = format!(
        "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:{target}\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:VOD\n"
    );
    for index in 0..count {
        playlist.push_str(&format!(
            "#EXTINF:{:.3},\n/web/hls?id={media_id}&segment={index}\n",
            segment_duration(duration, index)
        ));
    }
    playlist.push_str("#EXT-X-ENDLIST\n");
    playlist
}

async fn playlist_response(state: &AppState, media: &Media) -> Response {
    let duration = match media_duration(state, media).await {
        Ok(duration) => duration,
        Err(error) => return (StatusCode::INTERNAL_SERVER_ERROR, error).into_response(),
    };
    let directory = cache_dir(state, media);
    if let Err(error) = tokio::fs::create_dir_all(&directory).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("could not create the transcode cache: {error}"),
        )
            .into_response();
    }
    let root = cache_root(state);
    let keep = directory.clone();
    tokio::task::spawn_blocking(move || prune_cache(&root, &keep));
    let media_id = crate::media_store::short_id(&media.id);
    let playlist = render_playlist(&media_id, duration);
    (
        StatusCode::OK,
        [
            (
                header::CONTENT_TYPE,
                "application/vnd.apple.mpegurl; charset=utf-8",
            ),
            (header::CACHE_CONTROL, "no-store"),
        ],
        playlist,
    )
        .into_response()
}

async fn segment_response(state: &AppState, media: &Media, index: usize) -> Response {
    if index > 100_000 {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let directory = cache_dir(state, media);
    let path = directory.join(segment_name(index));
    if let Some(bytes) = read_segment(&path).await {
        return segment_http(bytes);
    }
    if let Err(error) = tokio::fs::create_dir_all(&directory).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("could not create the transcode cache: {error}"),
        )
            .into_response();
    }
    let lock = segment_lock(&path);
    let _guard = lock.lock().await;
    if let Some(bytes) = read_segment(&path).await {
        return segment_http(bytes);
    }
    if let Err(error) = generate_segment(media, index, &path).await {
        tracing::warn!(
            path = %path.display(),
            %error,
            "web HLS segment transcode failed"
        );
        return (StatusCode::INTERNAL_SERVER_ERROR, error).into_response();
    }
    // Warm the next segment while the browser plays this one so playback
    // stays ahead of the player without ever converting the whole file.
    let duration = durations()
        .lock()
        .ok()
        .and_then(|map| map.get(&cache_dir(state, media)).copied());
    if duration.is_some_and(|duration| segment_start(index + 1) < duration) {
        let media = media.clone();
        let next = directory.join(segment_name(index + 1));
        tokio::spawn(async move {
            if cached_file_len(&next).await.is_some() {
                return;
            }
            let lock = segment_lock(&next);
            let _guard = lock.lock().await;
            if cached_file_len(&next).await.is_some() {
                return;
            }
            if let Err(error) = generate_segment(&media, index + 1, &next).await {
                tracing::debug!(
                    path = %next.display(),
                    %error,
                    "web HLS next-segment prefetch failed"
                );
            }
        });
    }
    match read_segment(&path).await {
        Some(bytes) => segment_http(bytes),
        None => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn read_segment(path: &Path) -> Option<Vec<u8>> {
    tokio::fs::metadata(path)
        .await
        .ok()
        .filter(|metadata| metadata.is_file() && metadata.len() > 0)?;
    tokio::fs::read(path).await.ok()
}

fn segment_http(bytes: Vec<u8>) -> Response {
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "video/mp2t"),
            (header::CACHE_CONTROL, "public, max-age=3600"),
        ],
        bytes,
    )
        .into_response()
}

async fn generate_segment(media: &Media, index: usize, output: &Path) -> Result<(), String> {
    let Some(directory) = output.parent() else {
        return Err("segment path has no directory".to_owned());
    };
    tokio::fs::create_dir_all(directory)
        .await
        .map_err(|error| format!("could not create the transcode cache: {error}"))?;
    let _permit = limiter()
        .acquire_owned()
        .await
        .map_err(|_| "transcode scheduler unavailable".to_owned())?;
    let mut temp_name = output.as_os_str().to_os_string();
    temp_name.push(".tmp");
    let temp = PathBuf::from(temp_name);
    let completed = tokio::process::Command::new(ffmpeg_binary())
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .arg("-ss")
        .arg(format!("{:.3}", segment_start(index)))
        .arg("-i")
        .arg(&media.path)
        .args([
            "-t",
            &format!("{:.3}", SEGMENT_SECONDS),
            "-map",
            "0:v:0",
            "-map",
            "0:a:0?",
            "-sn",
            "-dn",
            "-vf",
            "scale=trunc(iw/2)*2:trunc(ih/2)*2",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "23",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "128k",
            "-ac",
            "2",
            "-muxdelay",
            "0",
            "-muxpreload",
            "0",
            "-f",
            "mpegts",
        ])
        .arg(&temp)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|error| format!("could not run ffmpeg: {error}"))?;
    if !completed.status.success() {
        let _ = tokio::fs::remove_file(&temp).await;
        let stderr = String::from_utf8_lossy(&completed.stderr);
        let message = stderr
            .lines()
            .rev()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("ffmpeg could not transcode this segment");
        return Err(message.to_owned());
    }
    if tokio::fs::metadata(&temp)
        .await
        .map_or(true, |metadata| metadata.len() == 0)
    {
        let _ = tokio::fs::remove_file(&temp).await;
        return Err("ffmpeg produced no segment output".to_owned());
    }
    tokio::fs::rename(&temp, output)
        .await
        .map_err(|error| format!("could not store the transcoded segment: {error}"))
}

/// Remove old cached segment folders and the obsolete whole-file MP4s from
/// the previous web-conversion implementation.
fn prune_cache(root: &Path, keep: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    let mut directories = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_file()
            && path.extension().and_then(|extension| extension.to_str()) == Some("mp4")
        {
            let _ = std::fs::remove_file(&path);
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !file_type.is_dir() || !name.starts_with("hls-") || path == keep {
            continue;
        }
        let modified = entry
            .metadata()
            .and_then(|metadata| metadata.modified())
            .unwrap_or(SystemTime::UNIX_EPOCH);
        directories.push((modified, path));
    }
    if directories.len() < CACHE_DIRS_KEEP {
        return;
    }
    directories.sort_by(|left, right| right.0.cmp(&left.0));
    for (_, path) in directories.into_iter().skip(CACHE_DIRS_KEEP - 1) {
        let _ = std::fs::remove_dir_all(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_transcode_covers_the_non_browser_containers() {
        for container in ["avi", "AVI", "flv", "wmv"] {
            assert!(needs_web_transcode(container), "{container}");
        }
        for container in ["mp4", "m4v", "mkv", "webm", ""] {
            assert!(!needs_web_transcode(container), "{container}");
        }
    }

    #[test]
    fn playlist_lists_fixed_segments_and_a_short_last_segment() {
        let playlist = render_playlist("abc1234", 10.0);
        assert!(playlist.starts_with("#EXTM3U\n"), "{playlist}");
        assert!(playlist.contains("#EXT-X-PLAYLIST-TYPE:VOD\n"), "{playlist}");
        assert!(playlist.contains("#EXT-X-TARGETDURATION:4\n"), "{playlist}");
        assert!(playlist.contains("#EXTINF:4.000,\n/web/hls?id=abc1234&segment=0\n"), "{playlist}");
        assert!(playlist.contains("#EXTINF:4.000,\n/web/hls?id=abc1234&segment=1\n"), "{playlist}");
        assert!(playlist.contains("#EXTINF:2.000,\n/web/hls?id=abc1234&segment=2\n"), "{playlist}");
        assert!(playlist.ends_with("#EXT-X-ENDLIST\n"), "{playlist}");
        assert!(!playlist.contains("segment=3"), "{playlist}");
    }

    #[tokio::test]
    async fn converts_one_real_avi_segment_to_mpegts() {
        let probe = std::process::Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if !probe.is_ok_and(|status| status.success()) {
            eprintln!("skipping real AVI segment test because ffmpeg is unavailable");
            return;
        }
        let directory = tempfile::tempdir().unwrap();
        let input = directory.path().join("sample.avi");
        let generated = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .arg("testsrc=duration=2:size=64x48:rate=10")
            .args(["-f", "lavfi", "-i", "sine=frequency=440:duration=2"])
            .args(["-c:v", "mpeg4", "-c:a", "mp3", "-shortest"])
            .arg(&input)
            .status()
            .unwrap();
        assert!(generated.success(), "could not generate the sample AVI");
        let size = std::fs::metadata(&input).unwrap().len();
        let media = Media {
            id: "1-9".to_owned(),
            title: "Sample".to_owned(),
            path: input,
            size,
            container: "avi".to_owned(),
            mime: "video/x-msvideo".to_owned(),
            metadata_revision: 0,
            modified_at: 1,
        };
        let output = directory.path().join("segment-00000.ts");
        generate_segment(&media, 0, &output)
            .await
            .expect("AVI segment transcode failed");
        let bytes = std::fs::read(&output).unwrap();
        assert!(bytes.len() > 100, "transcoded segment is empty");
        // MPEG-TS packets begin with the 0x47 sync byte.
        assert_eq!(bytes[0], 0x47, "output is not an MPEG-TS segment");
    }
}
