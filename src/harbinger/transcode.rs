//! The shared FFmpeg transcode core.
//!
//! One engine turns any video container into on-demand HLS segments: FFmpeg
//! produces each segment either by decoding and re-encoding to H.264/AAC or by
//! stream-copying the source into MPEG-TS, one segment per call, cached on
//! disk so a segment is produced once and served to every surface that asks
//! for it. The built-in web player and the Plex clients (and Jellyfin once it
//! lands) all stream through this same core; only the playlist and route
//! shapes around it are per-protocol (`@rules.harbinger.dry`).
//!
//! Nothing here knows about a particular protocol's URLs or manifests. Callers
//! ask for a segment by index and get its bytes; the playlist/manifest rendering
//! lives with the surface that serves it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime};

use super::{AppState, Media};

/// Every HLS segment this core produces is this long. Plex remuxes in 10s and
/// converts in 2s, but a single shared length keeps one cache and one encoder
/// path for every surface; 4s balances start latency against encoder overhead.
pub(crate) const SEGMENT_SECONDS: f64 = 4.0;
const SEGMENT_CONCURRENCY: usize = 2;
const CACHE_DIRS_KEEP: usize = 3;

/// How each segment is produced.
///
/// - [`SegmentMode::Transcode`] decodes the source and re-encodes video to
///   H.264 and audio to AAC, the universal fallback for anything a client
///   cannot play directly.
/// - [`SegmentMode::Remux`] stream-copies the source into MPEG-TS without
///   re-encoding: the cheap path for sources whose codecs the client can
///   already decode. `transcode_audio` copies the audio too, or converts only
///   the audio to AAC while leaving the video stream untouched.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SegmentMode {
    Transcode,
    Remux { transcode_audio: bool },
}

impl SegmentMode {
    /// The cache folder this mode's segments live in, so a transcode and a
    /// remux of the same source never collide in one directory.
    fn folder(self) -> &'static str {
        match self {
            SegmentMode::Transcode => "transcode",
            SegmentMode::Remux {
                transcode_audio: true,
            } => "remux-aac",
            SegmentMode::Remux {
                transcode_audio: false,
            } => "remux",
        }
    }
}

static SEGMENT_LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<tokio::sync::Mutex<()>>>>> =
    OnceLock::new();
static LIMITER: OnceLock<Arc<tokio::sync::Semaphore>> = OnceLock::new();
static DURATIONS: OnceLock<Mutex<HashMap<PathBuf, f64>>> = OnceLock::new();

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

fn limiter() -> Arc<tokio::sync::Semaphore> {
    Arc::clone(
        LIMITER.get_or_init(|| Arc::new(tokio::sync::Semaphore::new(SEGMENT_CONCURRENCY))),
    )
}

fn ffmpeg_binary() -> String {
    std::env::var("HARBINGER_FFMPEG").unwrap_or_else(|_| "ffmpeg".to_owned())
}

fn ffprobe_binary() -> String {
    std::env::var("HARBINGER_FFPROBE").unwrap_or_else(|_| "ffprobe".to_owned())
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

fn mode_dir(state: &AppState, media: &Media, mode: SegmentMode) -> PathBuf {
    cache_dir(state, media).join(mode.folder())
}

fn segment_name(index: usize) -> String {
    format!("segment-{index:05}.ts")
}

fn segment_start(index: usize) -> f64 {
    index as f64 * SEGMENT_SECONDS
}

/// How many segments a duration of this length needs; the last one is short.
pub(crate) fn segment_count(duration: f64) -> usize {
    (duration / SEGMENT_SECONDS).ceil().max(1.0) as usize
}

/// The length of segment `index`; the final segment carries the remainder.
pub(crate) fn segment_duration(duration: f64, index: usize) -> f64 {
    (duration - segment_start(index)).clamp(0.001, SEGMENT_SECONDS)
}

async fn cached_file_len(path: &Path) -> Option<u64> {
    tokio::fs::metadata(path)
        .await
        .ok()
        .filter(|metadata| metadata.is_file() && metadata.len() > 0)
        .map(|metadata| metadata.len())
}

/// The source's duration in seconds, from the cached media info when available
/// and ffprobe otherwise. Cached per source file so repeated plays do not re-probe.
pub(crate) async fn media_duration(state: &AppState, media: &Media) -> Result<f64, String> {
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

async fn read_segment(path: &Path) -> Option<Vec<u8>> {
    tokio::fs::metadata(path)
        .await
        .ok()
        .filter(|metadata| metadata.is_file() && metadata.len() > 0)?;
    tokio::fs::read(path).await.ok()
}

/// The timeline span for an HLS conversion segment: the fixed slot, offset
/// to the title's clock so consecutive segments are monotonic for HLS
/// players. A remux is produced by a continuous keyframe-cut run instead.
struct HlsSegmentSpan {
    seek_start: f64,
    length: f64,
    timestamp_offset: f64,
    output_seek: bool,
}

fn transcode_hls_span(index: usize) -> HlsSegmentSpan {
    let start = segment_start(index);
    HlsSegmentSpan {
        seek_start: start,
        length: SEGMENT_SECONDS,
        timestamp_offset: start,
        output_seek: false,
    }
}

/// The directory of a continuous HLS remux run. Cuts only at the source's
/// keyframes (segment N is keyframe span N, matching the playlist `EXTINF`
/// entries built from the probed boundaries), so consecutive MPEG-TS segments
/// carry monotonic timestamps and the player never jumps back.
fn hls_run_dir(state: &AppState, media: &Media, mode: SegmentMode) -> PathBuf {
    mode_dir(state, media, mode).join("run")
}

fn hls_run_segment_path(
    state: &AppState,
    media: &Media,
    mode: SegmentMode,
    index: usize,
) -> PathBuf {
    hls_run_dir(state, media, mode).join(segment_name(index))
}

fn hls_run_done_path(state: &AppState, media: &Media, mode: SegmentMode) -> PathBuf {
    hls_run_dir(state, media, mode).join("done")
}

/// Start the continuous HLS remux run, once per cache entry and detached from
/// the request: a client that gives up does not kill the encoder, and waiters
/// poll for their segment (or see the run's `error` marker).
async fn ensure_hls_run(state: &AppState, media: &Media, mode: SegmentMode) -> Result<(), String> {
    let directory = hls_run_dir(state, media, mode);
    let done = hls_run_done_path(state, media, mode);
    if done.is_file() {
        return Ok(());
    }
    if dash_run_active()
        .lock()
        .is_ok_and(|active| active.contains(&directory))
    {
        return Ok(());
    }
    let spawn_lock = segment_lock(&directory);
    let _guard = spawn_lock.lock().await;
    if done.is_file()
        || dash_run_active()
            .lock()
            .is_ok_and(|active| active.contains(&directory))
    {
        return Ok(());
    }
    let _ = tokio::fs::remove_dir_all(&directory).await;
    tokio::fs::create_dir_all(&directory)
        .await
        .map_err(|error| format!("could not create the transcode cache: {error}"))?;
    let mut args = vec![
        "-hide_banner".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
        "-y".to_owned(),
        "-i".to_owned(),
        media.path.to_string_lossy().into_owned(),
        "-map".to_owned(),
        "0:v:0".to_owned(),
        "-map".to_owned(),
        "0:a:0?".to_owned(),
        "-sn".to_owned(),
        "-dn".to_owned(),
    ];
    match mode {
        SegmentMode::Remux {
            transcode_audio: false,
        } => args.extend(["-c", "copy"].map(str::to_owned)),
        SegmentMode::Remux {
            transcode_audio: true,
        } => args.extend(["-c:v", "copy", "-c:a", "aac", "-b:a", "128k", "-ac", "2"].map(str::to_owned)),
        SegmentMode::Transcode => {
            return Err("HLS conversions are generated per segment".to_owned());
        }
    }
    args.extend([
        "-muxdelay".to_owned(),
        "0".to_owned(),
        "-muxpreload".to_owned(),
        "0".to_owned(),
        "-f".to_owned(),
        "segment".to_owned(),
        "-segment_format".to_owned(),
        "mpegts".to_owned(),
        // Split at every source keyframe so segment n is keyframe span n.
        "-segment_time".to_owned(),
        "0".to_owned(),
        "-reset_timestamps".to_owned(),
        "0".to_owned(),
        "-segment_start_number".to_owned(),
        "0".to_owned(),
        directory
            .join("segment-%05d.ts")
            .to_string_lossy()
            .into_owned(),
    ]);
    if let Ok(mut active) = dash_run_active().lock() {
        active.insert(directory.clone());
    }
    let run_directory = directory.clone();
    tokio::spawn(async move {
        let error = run_directory.join("error");
        match run_dash_ffmpeg(args).await {
            Ok(()) => {
                tokio::fs::write(&done, b"1").await.ok();
            }
            Err(message) => {
                tokio::fs::write(&error, message).await.ok();
            }
        }
        if let Ok(mut active) = dash_run_active().lock() {
            active.remove(&run_directory);
        }
    });
    Ok(())
}

/// The MPEG-TS bytes for segment `index`, produced on demand in `mode` and
/// cached. The next segment is warmed in the background while this one is
/// served so playback stays ahead of the player without converting the whole
/// file. Remux modes come from the continuous keyframe-cut run instead.
pub(crate) async fn ensure_segment(
    state: &AppState,
    media: &Media,
    index: usize,
    mode: SegmentMode,
) -> Result<Vec<u8>, String> {
    if index > 100_000 {
        return Err("segment index is out of range".to_owned());
    }
    if matches!(mode, SegmentMode::Remux { .. }) {
        if index > 100_000 {
            return Err("segment index is out of range".to_owned());
        }
        ensure_hls_run(state, media, mode).await?;
        let directory = hls_run_dir(state, media, mode);
        let path = hls_run_segment_path(state, media, mode, index);
        return wait_for_run_file(
            &path,
            &directory.join("error"),
            Duration::from_secs(120),
            "HLS run segment",
        )
        .await;
    }
    let directory = mode_dir(state, media, mode);
    let path = directory.join(segment_name(index));
    if let Some(bytes) = read_segment(&path).await {
        return Ok(bytes);
    }
    tokio::fs::create_dir_all(&directory)
        .await
        .map_err(|error| format!("could not create the transcode cache: {error}"))?;
    let lock = segment_lock(&path);
    let _guard = lock.lock().await;
    if let Some(bytes) = read_segment(&path).await {
        return Ok(bytes);
    }
    let span = transcode_hls_span(index);
    generate_segment(media, &span, &path, mode).await?;
    // Warm the next segment while this one plays.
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
            let span = transcode_hls_span(index + 1);
            if let Err(error) = generate_segment(&media, &span, &next, mode).await {
                tracing::debug!(
                    path = %next.display(),
                    %error,
                    "HLS next-segment prefetch failed"
                );
            }
        });
    }
    read_segment(&path)
        .await
        .ok_or_else(|| "ffmpeg produced no segment output".to_owned())
}

async fn generate_segment(
    media: &Media,
    span: &HlsSegmentSpan,
    output: &Path,
    mode: SegmentMode,
) -> Result<(), String> {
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
    let length = format!("{:.3}", span.length);
    let offset = format!("{:.3}", span.timestamp_offset);
    let mut command = tokio::process::Command::new(ffmpeg_binary());
    command.args(["-hide_banner", "-loglevel", "error", "-y"]);
    if span.output_seek {
        command
            .arg("-i")
            .arg(&media.path)
            .arg("-ss")
            .arg(format!("{:.3}", span.seek_start));
    } else {
        command
            .arg("-ss")
            .arg(format!("{:.3}", span.seek_start))
            .arg("-i")
            .arg(&media.path);
    }
    command.args([
        "-t", &length, "-map", "0:v:0", "-map", "0:a:0?", "-sn", "-dn",
    ]);
    match mode {
        // Decode and re-encode: the universal path for sources a client cannot
        // play directly. Odd resolutions are padded to even for H.264.
        SegmentMode::Transcode => command.args([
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
        ]),
        // Stream copy: no re-encode, so codecs the source cannot put in
        // MPEG-TS fail here and the caller falls back to Transcode.
        SegmentMode::Remux {
            transcode_audio: false,
        } => command.args(["-c", "copy"]),
        // Copy the video, convert only the audio to AAC.
        SegmentMode::Remux {
            transcode_audio: true,
        } => command.args(["-c:v", "copy", "-c:a", "aac", "-b:a", "128k", "-ac", "2"]),
    };
    let completed = command
        .args([
            "-muxdelay",
            "0",
            "-muxpreload",
            "0",
            "-output_ts_offset",
            &offset,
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

/// DASH representation ids: 0 is video, 1 is audio, the layout real PMS uses.
pub(crate) const DASH_VIDEO_REP: usize = 0;
pub(crate) const DASH_AUDIO_REP: usize = 1;

fn dash_dir(state: &AppState, media: &Media, mode: SegmentMode) -> PathBuf {
    mode_dir(state, media, mode).join("dash")
}

fn dash_init_path(state: &AppState, media: &Media, mode: SegmentMode, rep: usize) -> PathBuf {
    dash_dir(state, media, mode).join(format!("init-{rep}.m4s"))
}

fn dash_segment_path(
    state: &AppState,
    media: &Media,
    mode: SegmentMode,
    rep: usize,
    index: usize,
) -> PathBuf {
    dash_dir(state, media, mode).join(format!("segment-{rep}-{index:05}.m4s"))
}

/// The FFmpeg stream mapping and codec arguments for one DASH representation in
/// a mode. Video is re-encoded only in [`SegmentMode::Transcode`]; audio is
/// converted to AAC whenever the mode says so, and copied otherwise.
fn dash_stream_args(rep: usize, mode: SegmentMode) -> Vec<String> {
    let mut args = vec![
        "-map".to_owned(),
        if rep == DASH_VIDEO_REP { "0:v:0" } else { "0:a:0?" }.to_owned(),
    ];
    match (rep == DASH_VIDEO_REP, mode) {
        (true, SegmentMode::Transcode) => args.extend(
            [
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
            ]
            .map(str::to_owned),
        ),
        (true, SegmentMode::Remux { .. }) => args.extend(["-c:v", "copy"].map(str::to_owned)),
        (false, SegmentMode::Transcode) | (false, SegmentMode::Remux { transcode_audio: true }) => {
            args.extend(["-c:a", "aac", "-b:a", "128k", "-ac", "2"].map(str::to_owned))
        }
        (false, SegmentMode::Remux { transcode_audio: false }) => {
            args.extend(["-c:a", "copy"].map(str::to_owned))
        }
    }
    args
}

/// The fMP4 init segment for DASH representation `rep`, generated once and
/// cached. The init is byte-identical across seek positions, so the first
/// generation serves every segment of the representation.
pub(crate) async fn ensure_dash_init(
    state: &AppState,
    media: &Media,
    rep: usize,
    mode: SegmentMode,
) -> Result<Vec<u8>, String> {
    if rep == DASH_VIDEO_REP && matches!(mode, SegmentMode::Remux { .. }) {
        // A remux's video cannot seek without losing time on sources whose
        // keyfires do not line up with the slots, so it comes from the
        // continuous run: no seek at all, chunks contiguous by construction.
        ensure_dash_run(state, media, mode, rep).await?;
        let directory = dash_run_dir(state, media, mode, rep);
        return wait_for_run_file(
            &dash_run_init_path(state, media, mode, rep),
            &directory.join("error"),
            Duration::from_secs(60),
            "DASH run init",
        )
        .await;
    }
    let path = dash_init_path(state, media, mode, rep);
    if let Some(bytes) = read_segment(&path).await {
        return Ok(bytes);
    }
    let directory = dash_dir(state, media, mode);
    tokio::fs::create_dir_all(&directory)
        .await
        .map_err(|error| format!("could not create the transcode cache: {error}"))?;
    let lock = segment_lock(&path);
    let _guard = lock.lock().await;
    if let Some(bytes) = read_segment(&path).await {
        return Ok(bytes);
    }
    generate_dash(media, rep, 0, mode, &path, &dash_segment_path(state, media, mode, rep, 0))
        .await?;
    read_segment(&path).await.ok_or_else(|| "ffmpeg produced no DASH init".to_owned())
}

/// The fMP4 media segment for DASH representation `rep` at segment `index`,
/// generated on demand in `mode` and cached, with the next segment warmed in
/// the background. Timestamps are offset onto the title's clock so the segment
/// plays at the position the MPD announces.
pub(crate) async fn ensure_dash_segment(
    state: &AppState,
    media: &Media,
    rep: usize,
    index: usize,
    mode: SegmentMode,
) -> Result<Vec<u8>, String> {
    if index > 100_000 {
        return Err("segment index is out of range".to_owned());
    }
    if rep == DASH_VIDEO_REP && matches!(mode, SegmentMode::Remux { .. }) {
        // The remux MPD's SegmentTimeline numbers its segments from 1, one per
        // source keyframe interval, and the continuous run numbers its chunks
        // from 1 at the same cuts, so segment n is chunk n. The run produces
        // chunks in order and keeps ahead of the player, so this waits for
        // the chunk instead of generating one per request.
        if index == 0 {
            return Err("segment 0 is not part of the remux timeline".to_owned());
        }
        ensure_dash_run(state, media, mode, rep).await?;
        let directory = dash_run_dir(state, media, mode, rep);
        let chunk = dash_run_chunk_path(state, media, mode, rep, index);
        return wait_for_run_file(
            &chunk,
            &directory.join("error"),
            Duration::from_secs(120),
            "DASH run chunk",
        )
        .await;
    }
    let path = dash_segment_path(state, media, mode, rep, index);
    if let Some(bytes) = read_segment(&path).await {
        return Ok(bytes);
    }
    let directory = dash_dir(state, media, mode);
    tokio::fs::create_dir_all(&directory)
        .await
        .map_err(|error| format!("could not create the transcode cache: {error}"))?;
    let lock = segment_lock(&path);
    let _guard = lock.lock().await;
    if let Some(bytes) = read_segment(&path).await {
        return Ok(bytes);
    }
    let init_path = dash_init_path(state, media, mode, rep);
    generate_dash(media, rep, index, mode, &init_path, &path).await?;
    // Warm the next segment of this representation while this one plays.
    let duration = durations()
        .lock()
        .ok()
        .and_then(|map| map.get(&cache_dir(state, media)).copied());
    if duration.is_some_and(|duration| segment_start(index + 1) < duration) {
        let media = media.clone();
        let next = dash_segment_path(state, &media, mode, rep, index + 1);
        let next_init = init_path.clone();
        tokio::spawn(async move {
            if cached_file_len(&next).await.is_some() {
                return;
            }
            let lock = segment_lock(&next);
            let _guard = lock.lock().await;
            if cached_file_len(&next).await.is_some() {
                return;
            }
            if let Err(error) = generate_dash(&media, rep, index + 1, mode, &next_init, &next).await {
                tracing::debug!(
                    path = %next.display(),
                    %error,
                    "DASH next-segment prefetch failed"
                );
            }
        });
    }
    read_segment(&path).await.ok_or_else(|| "ffmpeg produced no DASH segment".to_owned())
}

/// Run FFmpeg's DASH muxer for one representation and segment, writing the init
/// segment to `init_out` and the media segment to `chunk_out`. The muxer writes
/// into a scratch directory so concurrent generations never collide, and the
/// results are renamed into the cache atomically.
async fn generate_dash(
    media: &Media,
    rep: usize,
    index: usize,
    mode: SegmentMode,
    init_out: &Path,
    chunk_out: &Path,
) -> Result<(), String> {
    let Some(directory) = chunk_out.parent() else {
        return Err("segment path has no directory".to_owned());
    };
    tokio::fs::create_dir_all(directory)
        .await
        .map_err(|error| format!("could not create the transcode cache: {error}"))?;
    let _permit = limiter()
        .acquire_owned()
        .await
        .map_err(|_| "transcode scheduler unavailable".to_owned())?;
    let scratch = tempfile::tempdir_in(directory)
        .map_err(|error| format!("could not create the DASH scratch directory: {error}"))?;
    let manifest = scratch.path().join("manifest.mpd");
    // Every conversion produces one slot. Video conversions decode from the
    // keyframe and discard up to the slot, which is accurate in any container
    // and uses the explicit segment length. Audio conversions seek differently
    // per codec path and must NOT pass the segment length: with `-seg_duration
    // 4` FFmpeg's DASH muxer puts a transcoded audio fragment a whole slot
    // late (measured on a Matroska source), and without it the default
    // segment length yields one chunk at the slot.
    let audio = rep == DASH_AUDIO_REP;
    let audio_copy = audio
        && matches!(
            mode,
            SegmentMode::Remux {
                transcode_audio: false
            }
        );
    let slot = segment_start(index);
    let length = if audio {
        SEGMENT_SECONDS + 0.05
    } else {
        SEGMENT_SECONDS
    };
    let mut args: Vec<String> = vec![
        "-hide_banner".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
        "-y".to_owned(),
    ];
    if audio_copy {
        // Audio copy seeks from the output side: an input seek on a Matroska
        // source landed almost a second after the slot (measured), while the
        // output seek drops packets before the slot and keeps the title's
        // clock accurate.
        args.extend(["-i".to_owned(), media.path.to_string_lossy().into_owned()]);
        args.extend(["-ss".to_owned(), format!("{slot:.3}")]);
    } else {
        // Transcode audio and video seek from the input side, then discard up
        // to the slot.
        args.extend(["-ss".to_owned(), format!("{slot:.3}")]);
        args.extend(["-i".to_owned(), media.path.to_string_lossy().into_owned()]);
    }
    args.extend(dash_stream_args(rep, mode));
    args.extend(["-sn".to_owned(), "-dn".to_owned()]);
    args.extend(["-t".to_owned(), format!("{length:.3}")]);
    // Offset the fragment timestamps onto the title's clock so the segment
    // plays where the MPD says it does.
    args.extend(["-output_ts_offset".to_owned(), format!("{slot:.3}")]);
    args.extend([
        "-f".to_owned(),
        "dash".to_owned(),
        "-format_options".to_owned(),
        "movflags=+frag_discont".to_owned(),
    ]);
    if !audio {
        args.extend([
            "-seg_duration".to_owned(),
            format!("{length:.3}"),
        ]);
    }
    args.extend([
        "-use_template".to_owned(),
        "1".to_owned(),
        "-use_timeline".to_owned(),
        "0".to_owned(),
        "-window_size".to_owned(),
        "0".to_owned(),
        "-remove_at_exit".to_owned(),
        "0".to_owned(),
        "-dash_segment_type".to_owned(),
        "mp4".to_owned(),
        "-adaptation_sets".to_owned(),
        format!("id=0,streams={}", if rep == DASH_VIDEO_REP { "v" } else { "a" }),
        "-init_seg_name".to_owned(),
        "init.m4s".to_owned(),
        "-media_seg_name".to_owned(),
        "chunk.m4s".to_owned(),
    ]);
    let completed = tokio::process::Command::new(ffmpeg_binary())
        .args(&args)
        .arg(&manifest)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|error| format!("could not run ffmpeg: {error}"))?;
    if !completed.status.success() {
        let stderr = String::from_utf8_lossy(&completed.stderr);
        let message = stderr
            .lines()
            .rev()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("ffmpeg could not produce this DASH segment");
        return Err(message.to_owned());
    }
    // The muxer wrote init.m4s and chunk.m4s into the scratch directory; move
    // them into the cache under their final names. Renames stay on one file
    // system because the scratch directory lives beside the cache.
    let scratch_init = scratch.path().join("init.m4s");
    let scratch_chunk = scratch.path().join("chunk.m4s");
    if !scratch_chunk.is_file() {
        return Err("ffmpeg produced no DASH segment".to_owned());
    }
    tokio::fs::rename(&scratch_chunk, chunk_out)
        .await
        .map_err(|error| format!("could not store the DASH segment: {error}"))?;
    if scratch_init.is_file() && !init_out.is_file() {
        let _ = tokio::fs::rename(&scratch_init, init_out).await;
    }
    Ok(())
}

/// The source's video keyframe times, ascending. A remux cuts video only
/// there, so these are the only exact segment starts a DASH timeline can
/// announce; the probe is one demux pass over the index, no decoding.
pub(crate) async fn dash_video_boundaries(media: &Media) -> Result<Arc<Vec<f64>>, String> {
    let key = format!(
        "{}:{}:{}",
        media.path.display(),
        media.modified_at,
        media.size
    );
    if let Some(boundaries) = dash_boundaries_cache()
        .lock()
        .ok()
        .and_then(|cache| cache.get(&key).cloned())
    {
        return Ok(boundaries);
    }
    let output = tokio::process::Command::new(ffprobe_binary())
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "packet=pts_time,flags",
            "-of",
            "csv=p=0",
        ])
        .arg(&media.path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|error| format!("could not run ffprobe: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .lines()
            .rev()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("ffprobe could not read the source's keyframes")
            .to_owned());
    }
    let mut times: Vec<f64> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.split_once(','))
        .filter(|(_, flags)| flags.contains('K'))
        .filter_map(|(time, _)| time.trim().parse::<f64>().ok())
        .filter(|time| time.is_finite() && *time >= 0.0)
        .collect();
    times.sort_by(f64::total_cmp);
    times.dedup_by(|left, right| (*right - *left).abs() < 0.000_5);
    if times.is_empty() {
        return Err("the source has no readable video keyframes".to_owned());
    }
    let boundaries = Arc::new(times);
    if let Ok(mut cache) = dash_boundaries_cache().lock() {
        cache.insert(key, boundaries.clone());
    }
    Ok(boundaries)
}

fn dash_boundaries_cache() -> &'static Mutex<HashMap<String, Arc<Vec<f64>>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<Vec<f64>>>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The directory of one representation's continuous remux run.
///
/// Seeking a remux per segment is not trustworthy across containers: on some
/// sources the input seek lands seconds off its slot, and on others the audio
/// index is so sparse the seek misses, so the segments leave holes in the
/// player's buffer. One continuous run per representation cuts its chunks
/// sequentially with no seek at all — video at the source's keyframes — so
/// the chunks are contiguous by construction and each carries its true
/// fragment timestamp. (Audio is not run this way: transcoding a whole movie's
/// audio takes far longer than a client will wait on the first chunk, so
/// audio stays per-segment with its own accurate seek.)
fn dash_run_dir(state: &AppState, media: &Media, mode: SegmentMode, rep: usize) -> PathBuf {
    dash_dir(state, media, mode).join(format!("run-{rep}"))
}

fn dash_run_init_path(state: &AppState, media: &Media, mode: SegmentMode, rep: usize) -> PathBuf {
    dash_run_dir(state, media, mode, rep).join("init.m4s")
}

fn dash_run_chunk_path(
    state: &AppState,
    media: &Media,
    mode: SegmentMode,
    rep: usize,
    chunk: usize,
) -> PathBuf {
    dash_run_dir(state, media, mode, rep).join(format!("chunk-{chunk:05}.m4s"))
}

fn dash_run_done_path(state: &AppState, media: &Media, mode: SegmentMode, rep: usize) -> PathBuf {
    dash_run_dir(state, media, mode, rep).join("done")
}

/// Runs currently producing a representation in this process, keyed by their
/// run directory, so a second request joins the run instead of restarting it.
fn dash_run_active() -> &'static Mutex<std::collections::HashSet<PathBuf>> {
    static ACTIVE: OnceLock<Mutex<std::collections::HashSet<PathBuf>>> = OnceLock::new();
    ACTIVE.get_or_init(|| Mutex::new(std::collections::HashSet::new()))
}

/// Start the continuous DASH run for one representation, detached from the
/// request that asked for it.
///
/// A run muxes the whole source in one pass, and a client that gives up on a
/// slow first chunk drops its HTTP request. Tying the encoder process to that
/// request would kill it, leave partial chunks and restart from zero on the
/// next attempt; instead the run owns its task and reports through files
/// beside its chunks: `done` when complete, `error` with the reason when it
/// fails. Waiters poll for the chunk they need.
async fn ensure_dash_run(
    state: &AppState,
    media: &Media,
    mode: SegmentMode,
    rep: usize,
) -> Result<(), String> {
    let done = dash_run_done_path(state, media, mode, rep);
    if done.is_file() {
        return Ok(());
    }
    let directory = dash_run_dir(state, media, mode, rep);
    if dash_run_active()
        .lock()
        .is_ok_and(|active| active.contains(&directory))
    {
        return Ok(());
    }
    let spawn_lock = segment_lock(&directory);
    let _guard = spawn_lock.lock().await;
    if done.is_file()
        || dash_run_active()
            .lock()
            .is_ok_and(|active| active.contains(&directory))
    {
        return Ok(());
    }
    // A run from a previous server process may have died mid-flight without
    // an outcome marker; clear its partial chunks so a retry starts clean.
    let _ = tokio::fs::remove_dir_all(&directory).await;
    tokio::fs::create_dir_all(&directory)
        .await
        .map_err(|error| format!("could not create the transcode cache: {error}"))?;
    let mut args = vec![
        "-hide_banner".to_owned(),
        "-loglevel".to_owned(),
        "error".to_owned(),
        "-y".to_owned(),
        "-i".to_owned(),
        media.path.to_string_lossy().into_owned(),
        "-map".to_owned(),
        if rep == DASH_VIDEO_REP { "0:v:0" } else { "0:a:0?" }.to_owned(),
    ];
    match (rep, mode) {
        (0, SegmentMode::Remux { .. }) => args.extend(["-c:v", "copy"].map(str::to_owned)),
        (_, SegmentMode::Remux { transcode_audio: false }) => {
            args.extend(["-c:a", "copy"].map(str::to_owned))
        }
        (_, SegmentMode::Remux { transcode_audio: true }) => {
            args.extend(["-c:a", "aac", "-b:a", "128k", "-ac", "2"].map(str::to_owned))
        }
        (_, SegmentMode::Transcode) => args.extend(["-c:a", "aac"].map(str::to_owned)),
    }
    args.extend([
        "-sn".to_owned(),
        "-dn".to_owned(),
        "-f".to_owned(),
        "dash".to_owned(),
        "-format_options".to_owned(),
        "movflags=+frag_discont".to_owned(),
        "-seg_duration".to_owned(),
        format!("{:.3}", SEGMENT_SECONDS),
        "-use_template".to_owned(),
        "1".to_owned(),
        "-use_timeline".to_owned(),
        "0".to_owned(),
        "-window_size".to_owned(),
        "0".to_owned(),
        "-remove_at_exit".to_owned(),
        "0".to_owned(),
        "-dash_segment_type".to_owned(),
        "mp4".to_owned(),
        "-adaptation_sets".to_owned(),
        format!("id=0,streams={}", if rep == DASH_VIDEO_REP { "v" } else { "a" }),
        "-init_seg_name".to_owned(),
        "init.m4s".to_owned(),
        "-media_seg_name".to_owned(),
        "chunk-$Number%05d$.m4s".to_owned(),
        directory.join("manifest.mpd").to_string_lossy().into_owned(),
    ]);
    if let Ok(mut active) = dash_run_active().lock() {
        active.insert(directory.clone());
    }
    let init = dash_run_init_path(state, media, mode, rep);
    let run_directory = directory.clone();
    tokio::spawn(async move {
        let error = run_directory.join("error");
        let outcome = run_dash_ffmpeg(args).await;
        match outcome {
            Ok(()) if init.is_file() => {
                tokio::fs::write(&done, b"1").await.ok();
            }
            Ok(()) => {
                tokio::fs::write(&error, "ffmpeg produced no DASH init for the run")
                    .await
                    .ok();
            }
            Err(message) => {
                tokio::fs::write(&error, message).await.ok();
            }
        }
        if let Ok(mut active) = dash_run_active().lock() {
            active.remove(&run_directory);
        }
    });
    Ok(())
}

async fn run_dash_ffmpeg(args: Vec<String>) -> Result<(), String> {
    let permit = limiter()
        .acquire_owned()
        .await
        .map_err(|_| "transcode scheduler unavailable".to_owned())?;
    let completed = tokio::process::Command::new(ffmpeg_binary())
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|error| format!("could not run ffmpeg: {error}"))?;
    drop(permit);
    if completed.status.success() {
        return Ok(());
    }
    Err(String::from_utf8_lossy(&completed.stderr)
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("ffmpeg could not produce the DASH run")
        .to_owned())
}

/// Wait for a file the continuous run produces, failing fast if the run
/// recorded an error or the bounded wait expires.
async fn wait_for_run_file(
    path: &Path,
    error_path: &Path,
    wait: Duration,
    what: &str,
) -> Result<Vec<u8>, String> {
    let started = SystemTime::now();
    loop {
        if let Some(bytes) = read_segment(path).await {
            return Ok(bytes);
        }
        if let Ok(message) = tokio::fs::read_to_string(error_path).await {
            if !message.is_empty() {
                return Err(message);
            }
        }
        if started.elapsed().unwrap_or_default() >= wait {
            return Err(format!(
                "{what} did not appear at {}",
                path.display()
            ));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Remove old cached segment folders and the obsolete whole-file MP4s from the
/// previous web-conversion implementation.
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

/// Prune the cache for `media`, keeping its own segment folder. Called when a
/// playlist is served so old sources do not accumulate.
pub(crate) fn prune_cache_for(state: &AppState, media: &Media) {
    let directory = cache_dir(state, media);
    let root = cache_root(state);
    let keep = directory.clone();
    tokio::task::spawn_blocking(move || prune_cache(&root, &keep));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_math_covers_the_whole_duration() {
        assert_eq!(segment_count(10.0), 3);
        assert_eq!(segment_duration(10.0, 0), 4.0);
        assert_eq!(segment_duration(10.0, 1), 4.0);
        assert_eq!(segment_duration(10.0, 2), 2.0);
        assert_eq!(segment_count(0.0), 1);
        assert_eq!(segment_duration(0.0, 0), 0.001);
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
        let span = HlsSegmentSpan {
            seek_start: 0.0,
            length: SEGMENT_SECONDS,
            timestamp_offset: 0.0,
            output_seek: false,
        };
        generate_segment(&media, &span, &output, SegmentMode::Transcode)
            .await
            .expect("AVI segment transcode failed");
        let bytes = std::fs::read(&output).unwrap();
        assert!(bytes.len() > 100, "transcoded segment is empty");
        // MPEG-TS packets begin with the 0x47 sync byte.
        assert_eq!(bytes[0], 0x47, "output is not an MPEG-TS segment");
    }

    #[tokio::test]
    async fn remux_modes_copy_the_source_into_mpegts() {
        let probe = std::process::Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if !probe.is_ok_and(|status| status.success()) {
            eprintln!("skipping real AVI remux test because ffmpeg is unavailable");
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
        // Full stream copy: video and audio both untouched.
        let copied = directory.path().join("remux.ts");
        let span = HlsSegmentSpan {
            seek_start: 0.0,
            length: SEGMENT_SECONDS,
            timestamp_offset: 0.0,
            output_seek: false,
        };
        generate_segment(&media, &span, &copied, SegmentMode::Remux { transcode_audio: false })
            .await
            .expect("AVI remux failed");
        let bytes = std::fs::read(&copied).unwrap();
        assert!(bytes.len() > 100, "remuxed segment is empty");
        assert_eq!(bytes[0], 0x47, "remuxed output is not an MPEG-TS segment");
        // Video copy with audio converted to AAC.
        let aac = directory.path().join("remux-aac.ts");
        generate_segment(&media, &span, &aac, SegmentMode::Remux { transcode_audio: true })
            .await
            .expect("AVI remux with audio conversion failed");
        let bytes = std::fs::read(&aac).unwrap();
        assert!(bytes.len() > 100, "remuxed segment is empty");
        assert_eq!(bytes[0], 0x47, "remuxed output is not an MPEG-TS segment");
    }

    #[tokio::test]
    async fn dash_modes_produce_fmp4_init_and_media_segments() {
        let probe = std::process::Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if !probe.is_ok_and(|status| status.success()) {
            eprintln!("skipping DASH segment test because ffmpeg is unavailable");
            return;
        }
        let directory = tempfile::tempdir().unwrap();
        let input = directory.path().join("sample.mp4");
        let generated = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .arg("testsrc=duration=8:size=64x48:rate=10")
            .args(["-f", "lavfi", "-i", "sine=frequency=440:duration=8"])
            .args(["-c:v", "libx264", "-c:a", "aac", "-shortest"])
            .arg(&input)
            .status()
            .unwrap();
        assert!(generated.success(), "could not generate the sample MP4");
        let size = std::fs::metadata(&input).unwrap().len();
        let media = Media {
            id: "1-9".to_owned(),
            title: "Sample".to_owned(),
            path: input,
            size,
            container: "mp4".to_owned(),
            mime: "video/mp4".to_owned(),
            metadata_revision: 0,
            modified_at: 1,
        };
        let cache = directory.path().join("cache");
        // Video representation: transcode mode produces an init and a media
        // segment; the init carries the codec config boxes.
        let video_init = cache.join("init-0.m4s");
        let video_chunk = cache.join("segment-0-00001.m4s");
        generate_dash(&media, DASH_VIDEO_REP, 1, SegmentMode::Transcode, &video_init, &video_chunk)
            .await
            .expect("DASH video segment failed");
        let init = std::fs::read(&video_init).unwrap();
        assert!(init.len() > 100, "DASH init is empty");
        assert!(
            init.windows(4).any(|w| w == b"ftyp" || w == b"moov"),
            "DASH init lacks ftyp/moov"
        );
        let chunk = std::fs::read(&video_chunk).unwrap();
        assert!(chunk.len() > 100, "DASH video segment is empty");
        assert!(
            chunk.windows(4).any(|w| w == b"moof" || w == b"mdat"),
            "DASH video segment lacks moof/mdat"
        );
        // Audio representation: a second segment index does not clobber the
        // video init, and each segment is independently produced.
        let audio_init = cache.join("init-1.m4s");
        let audio_chunk = cache.join("segment-1-00000.m4s");
        generate_dash(&media, DASH_AUDIO_REP, 0, SegmentMode::Transcode, &audio_init, &audio_chunk)
            .await
            .expect("DASH audio segment failed");
        let audio = std::fs::read(&audio_chunk).unwrap();
        assert!(audio.len() > 100, "DASH audio segment is empty");
        assert!(
            audio.windows(4).any(|w| w == b"moof" || w == b"mdat"),
            "DASH audio segment lacks moof/mdat"
        );
        // The video init survived the audio generation untouched.
        assert!(video_init.is_file(), "video init was clobbered");
    }

    #[tokio::test]
    async fn dash_video_boundaries_return_the_source_keyframes() {
        let probe = std::process::Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let ffprobe = std::process::Command::new("ffprobe")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if !probe.is_ok_and(|status| status.success())
            || !ffprobe.is_ok_and(|status| status.success())
        {
            eprintln!("skipping DASH boundaries test because ffmpeg/ffprobe are unavailable");
            return;
        }
        let directory = tempfile::tempdir().unwrap();
        let input = directory.path().join("keyframes.mp4");
        // A keyframe every second: the remux timeline's cut points.
        let generated = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .arg("testsrc=duration=6:size=64x48:rate=10")
            .args(["-c:v", "libx264", "-g", "10"])
            .arg(&input)
            .status()
            .unwrap();
        assert!(generated.success(), "could not generate the sample MP4");
        let size = std::fs::metadata(&input).unwrap().len();
        let media = Media {
            id: "1-9".to_owned(),
            title: "Keyframes".to_owned(),
            path: input,
            size,
            container: "mp4".to_owned(),
            mime: "video/mp4".to_owned(),
            metadata_revision: 0,
            modified_at: 1,
        };
        let boundaries = dash_video_boundaries(&media)
            .await
            .expect("keyframe boundaries failed");
        assert!(boundaries.len() >= 4, "expected several keyframes: {boundaries:?}");
        assert!(
            boundaries.windows(2).all(|pair| pair[1] > pair[0]),
            "boundaries are not ascending: {boundaries:?}"
        );
        assert!(
            boundaries.windows(2).all(|pair| (pair[1] - pair[0] - 1.0).abs() < 0.2),
            "keyframe spacing is not one second: {boundaries:?}"
        );
    }

    #[tokio::test]
    async fn transcode_dash_segments_start_exactly_at_their_slot() {
        let probe = std::process::Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let ffprobe = std::process::Command::new("ffprobe")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if !probe.is_ok_and(|status| status.success())
            || !ffprobe.is_ok_and(|status| status.success())
        {
            eprintln!("skipping transcode DASH test because ffmpeg/ffprobe are unavailable");
            return;
        }
        let directory = tempfile::tempdir().unwrap();
        let input = directory.path().join("gop.mp4");
        let generated = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .arg("testsrc=duration=12:size=64x48:rate=10")
            .args(["-f", "lavfi", "-i"])
            .arg("sine=frequency=440:duration=12")
            .args(["-c:v", "libx264", "-g", "25", "-c:a", "aac", "-shortest"])
            .arg(&input)
            .status()
            .unwrap();
        assert!(generated.success(), "could not generate the sample MP4");
        let size = std::fs::metadata(&input).unwrap().len();
        let media = Media {
            id: "1-9".to_owned(),
            title: "GOP".to_owned(),
            path: input,
            size,
            container: "mp4".to_owned(),
            mime: "video/mp4".to_owned(),
            metadata_revision: 0,
            modified_at: 1,
        };
        // A conversion decodes from the source's keyframes and discards up to
        // the slot, so its first frame lands exactly on the slot boundary in
        // any container; consecutive slots tile without holes. Transcode audio
        // must omit `-seg_duration` (see generate_dash), and copy audio seeks
        // from the output side, so both audio paths are covered here too.
        for rep in [DASH_VIDEO_REP, DASH_AUDIO_REP] {
            let init = directory.path().join(format!("init-{rep}.m4s"));
            let chunk = directory.path().join(format!("chunk-{rep}.m4s"));
            generate_dash(
                &media,
                rep,
                1,
                SegmentMode::Transcode,
                &init,
                &chunk,
            )
            .await
            .expect("transcode DASH segment failed");
            let joined = directory.path().join(format!("joined-{rep}.mp4"));
            let mut bytes = std::fs::read(&init).unwrap();
            bytes.extend(std::fs::read(&chunk).unwrap());
            std::fs::write(&joined, &bytes).unwrap();
            let output = std::process::Command::new("ffprobe")
                .args([
                    "-v",
                    "error",
                    "-show_entries",
                    "format=start_time,duration",
                    "-of",
                    "compact",
                ])
                .arg(&joined)
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&output.stdout).to_string();
            let start: f64 = text
                .split('|')
                .map(str::trim)
                .find_map(|field| field.strip_prefix("start_time="))
                .and_then(|value| value.trim().parse().ok())
                .unwrap_or_default();
            let duration: f64 = text
                .split('|')
                .map(str::trim)
                .find_map(|field| field.strip_prefix("duration="))
                .and_then(|value| value.trim().parse().ok())
                .unwrap_or_default();
            assert!(
                (3.95..4.05).contains(&start),
                "rep {rep} does not start at its slot: {text}"
            );
            assert!(duration >= 3.9, "rep {rep} does not cover its slot: {text}");
        }
    }

    #[tokio::test]
    async fn remux_dash_audio_segments_cover_their_slot() {
        let probe = std::process::Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let ffprobe = std::process::Command::new("ffprobe")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if !probe.is_ok_and(|status| status.success())
            || !ffprobe.is_ok_and(|status| status.success())
        {
            eprintln!("skipping remux audio DASH test because ffmpeg/ffprobe are unavailable");
            return;
        }
        let directory = tempfile::tempdir().unwrap();
        let input = directory.path().join("audio.mp4");
        let generated = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .arg("testsrc=duration=16:size=64x48:rate=10")
            .args(["-f", "lavfi", "-i"])
            .arg("sine=frequency=440:duration=16")
            .args(["-c:v", "libx264", "-g", "25", "-c:a", "aac", "-shortest"])
            .arg(&input)
            .status()
            .unwrap();
        assert!(generated.success(), "could not generate the sample MP4");
        let size = std::fs::metadata(&input).unwrap().len();
        let media = Media {
            id: "1-9".to_owned(),
            title: "Audio".to_owned(),
            path: input,
            size,
            container: "mp4".to_owned(),
            mime: "video/mp4".to_owned(),
            metadata_revision: 0,
            modified_at: 1,
        };
        for (label, mode) in [
            (
                "copy",
                SegmentMode::Remux {
                    transcode_audio: false,
                },
            ),
            (
                "aac",
                SegmentMode::Remux {
                    transcode_audio: true,
                },
            ),
        ] {
            let init = directory.path().join(format!("init-{label}.m4s"));
            let chunk = directory.path().join(format!("chunk-{label}.m4s"));
            generate_dash(&media, DASH_AUDIO_REP, 1, mode, &init, &chunk)
                .await
                .expect("remux DASH audio segment failed");
            let joined = directory.path().join(format!("joined-{label}.mp4"));
            let mut bytes = std::fs::read(&init).unwrap();
            bytes.extend(std::fs::read(&chunk).unwrap());
            std::fs::write(&joined, &bytes).unwrap();
            let output = std::process::Command::new("ffprobe")
                .args([
                    "-v",
                    "error",
                    "-show_entries",
                    "format=start_time,duration",
                    "-of",
                    "compact",
                ])
                .arg(&joined)
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&output.stdout).to_string();
            let start: f64 = text
                .split('|')
                .map(str::trim)
                .find_map(|field| field.strip_prefix("start_time="))
                .and_then(|value| value.trim().parse().ok())
                .unwrap_or_default();
            let duration: f64 = text
                .split('|')
                .map(str::trim)
                .find_map(|field| field.strip_prefix("duration="))
                .and_then(|value| value.trim().parse().ok())
                .unwrap_or_default();
            assert!(
                (3.9..4.1).contains(&start),
                "remux audio {label} does not start at its slot: {text}"
            );
            assert!(
                duration >= 3.9,
                "remux audio {label} does not cover its slot: {text}"
            );
        }
    }

    #[tokio::test]
    async fn hls_segments_carry_the_title_clock_and_remux_spans() {
        let probe = std::process::Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let ffprobe = std::process::Command::new("ffprobe")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if !probe.is_ok_and(|status| status.success())
            || !ffprobe.is_ok_and(|status| status.success())
        {
            eprintln!("skipping HLS timestamp test because ffmpeg/ffprobe are unavailable");
            return;
        }
        let directory = tempfile::tempdir().unwrap();
        let input = directory.path().join("sample.mp4");
        let generated = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .arg("testsrc=duration=12:size=64x48:rate=10")
            .args(["-f", "lavfi", "-i"])
            .arg("sine=frequency=440:duration=12")
            .args(["-c:v", "libx264", "-g", "10", "-c:a", "aac", "-shortest"])
            .arg(&input)
            .status()
            .unwrap();
        assert!(generated.success(), "could not generate the sample MP4");
        let size = std::fs::metadata(&input).unwrap().len();
        let media = Media {
            id: "1-9".to_owned(),
            title: "Sample".to_owned(),
            path: input,
            size,
            container: "mp4".to_owned(),
            mime: "video/mp4".to_owned(),
            metadata_revision: 0,
            modified_at: 1,
        };
        let start_end = |path: &Path| -> (f64, f64) {
            let output = std::process::Command::new("ffprobe")
                .args([
                    "-v",
                    "error",
                    "-show_entries",
                    "format=start_time,duration",
                    "-of",
                    "compact",
                ])
                .arg(path)
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&output.stdout).to_string();
            let field = |prefix: &str| {
                text.split('|')
                    .map(str::trim)
                    .find_map(|part| part.strip_prefix(prefix))
                    .and_then(|value| value.trim().parse::<f64>().ok())
                    .unwrap_or_default()
            };
            (field("start_time="), field("duration="))
        };
        // Conversion segment for slot 1 starts at 4s on the title clock, not 0.
        let converted = directory.path().join("converted.ts");
        let span = HlsSegmentSpan {
            seek_start: 4.0,
            length: 4.0,
            timestamp_offset: 4.0,
            output_seek: false,
        };
        generate_segment(&media, &span, &converted, SegmentMode::Transcode)
            .await
            .expect("transcode HLS segment failed");
        let (start, duration) = start_end(&converted);
        assert!(
            (3.9..4.2).contains(&start),
            "transcode segment does not start at its slot: {start}"
        );
        assert!(duration >= 3.8, "transcode segment is too short: {duration}");
        // Remux segment for a keyframe span seeks from the output side and
        // keeps the title clock, so consecutive segments are monotonic.
        let remuxed = directory.path().join("remuxed.ts");
        let span = HlsSegmentSpan {
            seek_start: 4.0,
            length: 4.0,
            timestamp_offset: 4.0,
            output_seek: true,
        };
        generate_segment(
            &media,
            &span,
            &remuxed,
            SegmentMode::Remux {
                transcode_audio: false,
            },
        )
        .await
        .expect("remux HLS segment failed");
        let (start, duration) = start_end(&remuxed);
        assert!(
            (3.9..4.2).contains(&start),
            "remux segment does not start at its keyframe: {start}"
        );
        assert!(duration >= 3.8, "remux segment is too short: {duration}");
    }
}
