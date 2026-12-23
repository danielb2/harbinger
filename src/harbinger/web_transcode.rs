//! On-the-fly HLS for the built-in web player.
//!
//! The web player cannot demux legacy containers (AVI, FLV, WMV), so it streams
//! them as HLS. The segments come from the shared FFmpeg transcode core
//! (`super::transcode`) — the same engine the Plex clients use — so there is one
//! transcode implementation, not one per surface. This module only renders the
//! web player's playlist and serves its two routes.

use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};

use super::transcode::{
    ensure_segment, media_duration, prune_cache_for, segment_count, segment_duration,
    SegmentMode, SEGMENT_SECONDS,
};
use super::{AppState, Media};

/// Containers the built-in web player cannot demux; they are streamed as HLS
/// transcoded segments. The Plex surface serves the original directly when the
/// client can direct-play it.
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
    prune_cache_for(state, media);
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
    match ensure_segment(state, media, index, SegmentMode::Transcode).await {
        Ok(bytes) => segment_http(bytes),
        Err(error) => {
            tracing::warn!(
                media_id = %media.id,
                index,
                %error,
                "web HLS segment transcode failed"
            );
            (StatusCode::INTERNAL_SERVER_ERROR, error).into_response()
        }
    }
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
}
