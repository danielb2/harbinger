use super::{
    build_app, build_plex_listener_app, build_web_listener_app, group_fingerprint, introdb,
    introdb_lookup_needed, load_cached_media, markers, media_fingerprint, open_database,
    persist_media_records, plex_external_subtitle_id, plex_part_id, plex_remux_audio_mode,
    store_introdb_segments, store_missing_introdb_lookup,
    sync_config_libraries, sync_marker_sidecars, AppState, Config, ConfigLibrary, Media, PlexTls,
    SkipMode,
};
use argon2::{password_hash::PasswordHash, Argon2, PasswordVerifier};
use axum::{
    body::{to_bytes, Body},
    http::{header, HeaderMap, HeaderValue, Method, Request, StatusCode},
    response::IntoResponse,
    Router,
};
use base64::Engine as _;
use sha2::Digest as _;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
};
use tower::ServiceExt;

#[path = "plex_regressions.rs"]
mod regression_suite;

#[derive(serde::Deserialize)]
struct PlexApiInventory {
    spec_version: String,
    operation_count: usize,
    operations: Vec<PlexApiOperation>,
}

#[derive(serde::Deserialize)]
struct PlexApiOperation {
    method: String,
    path: String,
    operation_id: String,
    summary: String,
    expected_status: u16,
}

fn inventory_request_path(path: &str, fixture: &Fixture) -> String {
    let mut result = String::new();
    let mut remaining = path;
    while let Some(open) = remaining.find('{') {
        result.push_str(&remaining[..open]);
        let after_open = &remaining[open + 1..];
        let Some(close) = after_open.find('}') else {
            result.push_str(&remaining[open..]);
            remaining = "";
            break;
        };
        let name = &after_open[..close];
        let sample = match name {
            "transcodeType" => "video".to_owned(),
            "identifier" => "test".to_owned(),
            "ext" => "srt".to_owned(),
            "filename" => "file.mkv".to_owned(),
            "country" | "region" => "US".to_owned(),
            "task" => "refresh".to_owned(),
            "element" => "thumb".to_owned(),
            "ids" | "metadataId" => "1-1".to_owned(),
            "partId" => fixture.part_id.to_string(),
            "streamId" => fixture.subtitle_id.to_string(),
            "changestamp" => fixture.change_stamp.to_string(),
            _ => "1".to_owned(),
        };
        result.push_str(&sample);
        remaining = &after_open[close + 1..];
    }
    result.push_str(remaining);
    result.replace("start.*", "start.mkv")
}

/// The 7-char web id for the default fixture's media item (`1-1`).
fn demo_nav() -> String {
    crate::media_store::short_id("1-1")
}

static NEXT_FIXTURE: AtomicU64 = AtomicU64::new(1);
// The log state is process-wide: the shared lock lives beside the log
// machinery in this module (`super::LOG_TEST_LOCK`).
// The book catalog is a process-wide cache. Serialize tests that rebuild or
// read it so one fixture cannot invalidate another test's catalog mid-request.
static BOOK_TEST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

// The audiobook catalog is a process-wide cache too: serialize every test
// that builds an audiobook fixture or reads through the catalog, or one
// test's clear_cache()/load() races another test's in-flight requests.
// Other surfaces' tests (e.g. the OPDS audiobook feed) share this lock.
pub(crate) static AUDIOBOOK_TEST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct Fixture {
    app: Router,
    state: AppState,
    config: Arc<Mutex<Config>>,
    db: Arc<Mutex<rusqlite::Connection>>,
    root: PathBuf,
    part_id: u64,
    subtitle_id: u64,
    change_stamp: u64,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn fixture() -> Fixture {
    let id = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "mplex-plex-endpoint-tests-{}-{id}",
        std::process::id()
    ));
    let config_dir = root.join("config");
    let media_dir = root.join("media");
    std::fs::create_dir_all(&config_dir).unwrap();
    std::fs::create_dir_all(media_dir.join(".hbgr")).unwrap();
    let media_path = media_dir.join("Demo.mkv");
    std::fs::write(&media_path, b"0123456789abcdef").unwrap();
    std::fs::write(media_dir.join(".hbgr/cover.jpg"), b"cover").unwrap();
    std::fs::write(media_dir.join(".hbgr/banner.jpg"), b"banner").unwrap();
    std::fs::write(
        media_dir.join("Demo.en.srt"),
        b"1\n00:00:01,000 --> 00:00:02,000\nHello\n",
    )
    .unwrap();

    let config_path = config_dir.join("config.toml");
    let (db, machine_identifier) = open_database(&config_path).unwrap();
    authorize_test_fixture(&db);
    let library = ConfigLibrary {
        name: "Movies".to_owned(),
        kind: "movie".to_owned(),
        enabled: true,
        folders: vec![media_dir.clone()],
        show_recently_added: true,
        show_continue_watching: true,
        scan_enabled: true,
        scan_interval_value: 5,
        scan_interval_unit: "minutes".to_owned(),
        plex_agent: None,
        plex_scanner: None,
        plex_language: None,
        metadata_agent_provider_group_id: None,
        plex_preferences: None,
    };
    let config = Config {
        bind: "127.0.0.1:0".to_owned(),
        libraries: vec![library],
        metadata_storage: "media".to_owned(),
        tmdb_bearer_token: None,
        audio_language_primary: "en".to_owned(),
        audio_language_secondary: None,
        subtitle_language_primary: "en".to_owned(),
        subtitle_language_secondary: "vi".to_owned(),
        bilingual_subtitles_enabled: true,
        subtitle_provider_api_key: None,
        subtitle_automatic_download: false,
        subtitle_minimum_score: 60,
        skip_intro_mode: SkipMode::Manual,
        skip_credits_mode: SkipMode::Manual,
        marker_detection_enabled: true,
        mcp_enabled: true,
        mcp_allowed_hosts: Vec::new(),
        opds_enabled: true,
        plex_enabled: true,
        audiobookshelf_enabled: true,
        immich_enabled: true,
        web_port: 4826,
        audiobookshelf_port: 13378,
        immich_port: 2283,
        plex_account_preferences: BTreeMap::new(),
    };
    sync_config_libraries(&db, &config).unwrap();
    let mut media = Media {
        id: "1-1".to_owned(),
        title: "Demo".to_owned(),
        path: media_path.clone(),
        size: 16,
        container: "mkv".to_owned(),
        mime: "video/x-matroska".to_owned(),
        metadata_revision: 0,
        modified_at: 0,
    };
    let part_id = plex_part_id(&media);
    let subtitle_id = plex_external_subtitle_id(&media, &media_dir.join("Demo.en.srt"));
    let change_stamp = super::media_modified_at(&media);
    media.modified_at = change_stamp;
    media.metadata_revision = change_stamp.saturating_add(60);
    let shared_config = Arc::new(Mutex::new(config));
    let shared_db = Arc::new(Mutex::new(db));
    let (plex_notifications, _) = tokio::sync::broadcast::channel(64);
    let state = AppState {
        config: shared_config.clone(),
        config_path: Arc::new(config_path),
        db: shared_db.clone(),
        server_name: Arc::new(super::RwLock::new("harbinger".to_owned())),
        machine_identifier: Arc::from(machine_identifier),
        root: Arc::new(media_dir),
        media: Arc::new(super::RwLock::new(Arc::new(vec![media]))),
        inventory_scan_lock: Arc::new(tokio::sync::Mutex::new(())),
        plex_notifications,
        media_info: Arc::new(Mutex::new(HashMap::new())),
        media_info_pending: Arc::new(Mutex::new(HashSet::new())),
        media_info_inspection_lock: Arc::new(tokio::sync::Mutex::new(())),
        plex_stream_selections: Arc::new(Mutex::new(HashMap::new())),
        plex_play_queues: Arc::new(Mutex::new(HashMap::new())),
        next_plex_play_queue_id: Arc::new(std::sync::atomic::AtomicU64::new(1)),
        plex_playback_states: Arc::new(Mutex::new(HashMap::new())),
        plex_remux_sessions: Arc::new(Mutex::new(HashMap::new())),
        plex_scrobbled_sessions: Arc::new(Mutex::new(HashSet::new())),
        plex_webhook_delivery_lock: Arc::new(tokio::sync::Mutex::new(())),
        metrics: super::metrics::Metrics::new(),
        updates: crate::harbinger::update::UpdateManager::new(),
        web_port: Arc::new(std::sync::atomic::AtomicU16::new(super::WEB_UI_PORT)),

        plex_tls: PlexTls::load(root.join("config/certs")).unwrap(),
    };
    Fixture {
        app: build_app(state.clone()).layer(axum::middleware::from_fn(inject_test_cookie)),
        state,
        config: shared_config,
        db: shared_db,
        root,
        part_id,
        subtitle_id,
        change_stamp,
    }
}

#[test]
fn cached_media_is_loaded_from_database_without_scanning() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let media_dir = media.path.parent().unwrap().to_path_buf();
    let canonical_dir = std::fs::canonicalize(&media_dir).unwrap();
    {
        let db = fixture.db.lock().unwrap();
        let mut items = vec![media.clone()];
        super::assign_media_ids(&db, 1, &canonical_dir, &media_dir, &mut items).unwrap();
        persist_media_records(&db, &media_dir, &items).unwrap();
    }
    let config = fixture.config.lock().unwrap().clone();
    let cached = load_cached_media(&fixture.db.lock().unwrap(), &config).unwrap();
    assert_eq!(cached.len(), 1);
    assert_eq!(cached[0].id, "1-1");
    assert_eq!(cached[0].path, media.path);
    assert_eq!(cached[0].title, media.title);
}

#[test]
fn cached_media_skips_records_whose_files_are_missing() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let media_dir = media.path.parent().unwrap().to_path_buf();
    let canonical_dir = std::fs::canonicalize(&media_dir).unwrap();
    {
        let db = fixture.db.lock().unwrap();
        let mut items = vec![media.clone()];
        super::assign_media_ids(&db, 1, &canonical_dir, &media_dir, &mut items).unwrap();
        persist_media_records(&db, &media_dir, &items).unwrap();
    }
    std::fs::remove_file(&media.path).unwrap();
    let config = fixture.config.lock().unwrap().clone();
    let cached = load_cached_media(&fixture.db.lock().unwrap(), &config).unwrap();
    assert!(cached.is_empty());
}

#[test]
fn cached_media_ignores_entries_outside_library_folders() {
    let fixture = fixture();
    let stray = fixture.root.join("outside/Stray.mkv");
    std::fs::create_dir_all(stray.parent().unwrap()).unwrap();
    std::fs::write(&stray, b"0123456789abcdef").unwrap();
    let canonical = std::fs::canonicalize(&stray).unwrap();
    let canonical = canonical.to_string_lossy().into_owned();
    {
        let db = fixture.db.lock().unwrap();
        db.execute(
            "INSERT INTO media_identity (library_section, canonical_path, media_key) VALUES (?1, ?2, ?3)",
            (1_i64, canonical.as_str(), "1-999"),
        )
        .unwrap();
        db.execute(
            "INSERT INTO media (media_key, path, title) VALUES (?1, ?2, ?3)",
            ("1-999", canonical.as_str(), "Stray"),
        )
        .unwrap();
    }
    let config = fixture.config.lock().unwrap().clone();
    let cached = load_cached_media(&fixture.db.lock().unwrap(), &config).unwrap();
    assert!(!cached.iter().any(|media| media.path == stray));
}

#[tokio::test]
async fn media_info_for_uses_sidecar_without_inspection() {
    let fixture = fixture();
    fixture.state.media_info.lock().unwrap().clear();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let sidecar = serde_json::json!({
        "technical": {"media": {"track": [{"@type": "General", "Duration": "12000"}]}}
    });
    std::fs::write(
        media.path.parent().unwrap().join(".hbgr/data.json"),
        serde_json::to_string(&sidecar).unwrap(),
    )
    .unwrap();

    let cached = super::cached_media_info(&fixture.state, &media)
        .await
        .expect("sidecar technical info should be cached");
    assert_eq!(cached["media"]["track"][0]["Duration"], "12000");
    assert!(fixture.state.media_info_pending.lock().unwrap().is_empty());

    let through_helper = super::media_info_for(&fixture.state, &media)
        .await
        .expect("media_info_for should return cached sidecar info");
    assert_eq!(through_helper, cached);
    assert!(fixture.state.media_info_pending.lock().unwrap().is_empty());
}

#[tokio::test]
async fn web_info_summarizes_technical_codec_and_bitrate() {
    let fixture = fixture();
    std::fs::write(
        fixture.root.join("media/.hbgr/data.json"),
        serde_json::json!({
            "technical": {
                "media": {
                    "track": [
                        {"@type": "General", "Format": "Matroska", "Duration": "12.5", "FileSize": "12345"},
                        {"@type": "Audio", "Format": "AAC", "CodecID": "A_AAC", "BitRate": "128000", "SamplingRate": "44100", "Channels": "2"}
                    ]
                }
            }
        })
        .to_string(),
    )
    .unwrap();
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/web/info?id={}", demo_nav()),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let info: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(info["Technical"]["Container"], "Matroska");
    assert_eq!(info["Technical"]["Audio codec"], "A_AAC");
    assert_eq!(info["Technical"]["Audio bitrate"], "128 kbps");
    assert_eq!(info["Technical"]["Sample rate"], "44.1 kHz");
    assert_eq!(info["Technical"]["Channels"], 2);
    assert_eq!(info["Technical"]["Duration"], "0:12");
}

#[tokio::test]
async fn web_info_includes_detailed_video_audio_and_subtitle_tracks() {
    let fixture = fixture();
    std::fs::write(
        fixture.root.join("media/.hbgr/data.json"),
        serde_json::json!({
            "technical": {
                "media": {
                    "track": [
                        {"@type": "General", "Format": "Matroska", "Duration": "3661", "FileSize": "123456789", "BitRate": "5000000", "Title": "Demo"},
                        {"@type": "Video", "Format": "AVC", "Format_Profile": "High@L4.1", "Format_Level": "4.1", "Width": "1920", "Height": "1080", "FrameRate": "23.976", "BitRate": "4500000", "BitDepth": "10", "ColorSpace": "YUV", "ChromaSubsampling": "4:2:0", "HDR_Format": "HDR10", "ScanType": "Progressive", "DisplayAspectRatio": "1.778"},
                        {"@type": "Audio", "Format": "AAC", "CodecID": "A_AAC", "Channels": "6", "ChannelLayout": "5.1", "SamplingRate": "48000", "BitRate": "384000", "Language": "en", "Title": "Surround", "Default": "Yes"},
                        {"@type": "Audio", "Format": "E-AC-3", "CodecID": "A_EAC3", "Channels": "8", "ChannelLayout": "7.1", "SamplingRate": "48000", "BitRate": "640000", "Language": "ja", "Default": "No"},
                        {"@type": "Text", "Format": "UTF-8", "CodecID": "S_TEXT/UTF8", "Language": "en", "Title": "English", "Default": "Yes"},
                        {"@type": "Text", "Format": "UTF-8", "CodecID": "S_TEXT/UTF8", "Language": "es", "Title": "Spanish", "Forced": "No"}
                    ]
                },
                "menus": [{
                    "stream_id": 1,
                    "duration_ms": 3661000.0,
                    "chapters": [
                        {"timestamp_ms": 0.0, "title": "Opening", "language": null},
                        {"timestamp_ms": 60000.0, "title": "Part 1", "language": null}
                    ]
                }]
            }
        })
        .to_string(),
    )
    .unwrap();

    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/web/info?id={}", demo_nav()),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let info: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(info["Files"][0]["Size"], 16);
    assert_eq!(info["Files"][0]["Container"], "mkv");
    assert_eq!(info["Technical"]["Overall bitrate"], "5000 kbps");
    assert_eq!(info["Technical"]["Video profile"], "High@L4.1");
    assert_eq!(info["Technical"]["Bit depth"], "10");
    assert_eq!(info["Technical"]["HDR format"], "HDR10");
    assert_eq!(info["Technical"]["Resolution"], "1920×1080");
    assert_eq!(info["Technical"]["Audio language"], "English (en)");
    assert_eq!(
        info["Technical"]["Audio tracks"][0]["Language"],
        "English (en)"
    );
    assert_eq!(info["Technical"]["Audio tracks"][0]["Channels"], "6");
    assert_eq!(
        info["Technical"]["Audio tracks"][0]["Channel layout"],
        "5.1"
    );
    assert_eq!(
        info["Technical"]["Audio tracks"][1]["Language"],
        "Japanese (ja)"
    );
    assert_eq!(
        info["Technical"]["Subtitle tracks"][0]["Codec ID"],
        "S_TEXT/UTF8"
    );
    assert_eq!(
        info["Technical"]["Subtitle tracks"][0]["Language"],
        "English (en)"
    );
    assert_eq!(
        info["Technical"]["Subtitle tracks"][1]["Language"],
        "Spanish (es)"
    );
    assert_eq!(info["Technical"]["Chapters"][0]["Start"], "0:00");
    assert_eq!(info["Technical"]["Chapters"][0]["Title"], "Opening");
    assert_eq!(info["Technical"]["Chapters"][1]["Start"], "1:00");
}

#[tokio::test]
async fn config_metadata_writes_preserve_technical_info() {
    let fixture = fixture();
    fixture.config.lock().unwrap().metadata_storage = "config".to_owned();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let key = super::database_media_key(1, &media.id);
    let path = super::config_metadata_sidecar_path(&fixture.state, &key);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        serde_json::to_vec_pretty(&serde_json::json!({
            "metadata_json": {"id": 1, "title": "Original"},
            "technical": {"media": {"track": [{"@type": "General", "Duration": "12000"}]}}
        }))
        .unwrap(),
    )
    .unwrap();

    assert!(super::write_config_metadata(
        &fixture.state,
        &key,
        &serde_json::json!({"id": 1, "title": "Updated"})
    ));

    let info: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(info["metadata_json"]["title"], "Updated");
    assert_eq!(info["technical"]["media"]["track"][0]["Duration"], "12000");

    fixture.state.media_info.lock().unwrap().clear();
    let cached = super::cached_media_info(&fixture.state, &media)
        .await
        .expect("config sidecar should provide cached technical info");
    assert_eq!(cached["media"]["track"][0]["Duration"], "12000");
}

#[tokio::test]
async fn tv_episode_record_preserves_technical_across_writes() {
    let fixture = tv_fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let root = fixture.root.join("media");
    let (section, _library) = super::media_library(&fixture.state, &media)
        .expect("fixture media belongs to a library");
    let technical =
        serde_json::json!({"media": {"track": [{"@type": "General", "Duration": "12000"}]}});
    let mut record = super::metadata_records::EpisodeRecord {
        version: super::metadata_records::RECORD_VERSION,
        show_id: "tvshow1".to_owned(),
        season: 1,
        number: 1,
        overrides: Some(super::metadata_records::EpisodeOverrides {
            title: Some("Pilot".to_owned()),
            overview: None,
        }),
        technical: Some(technical),
    };
    super::metadata_records::write_episode_record(&fixture.state, section, &root, &media, &record)
        .unwrap();

    // The technical-info persist rewrites the record with a fresh probe; the
    // user override must survive the rewrite.
    record.technical = Some(serde_json::json!({
        "media": {"track": [{"@type": "General", "Duration": "13000"}]}
    }));
    super::metadata_records::write_episode_record(&fixture.state, section, &root, &media, &record)
        .unwrap();

    let reread = super::metadata_records::read_episode_record(&fixture.state, section, &root, &media)
        .expect("episode record should round-trip");
    assert_eq!(
        reread
            .overrides
            .as_ref()
            .and_then(|overrides| overrides.title.as_deref()),
        Some("Pilot")
    );
    assert_eq!(
        reread.technical.unwrap()["media"]["track"][0]["Duration"],
        "13000"
    );

    fixture.state.media_info.lock().unwrap().clear();
    let cached = super::cached_media_info(&fixture.state, &media)
        .await
        .expect("episode record should provide cached technical info");
    assert_eq!(cached["media"]["track"][0]["Duration"], "13000");
}

#[tokio::test]
async fn web_watch_streams_legacy_containers_as_hls_segments() {
    let ffmpeg_available = std::process::Command::new("ffmpeg")
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    let ffprobe_available = std::process::Command::new("ffprobe")
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !ffmpeg_available || !ffprobe_available {
        eprintln!("skipping HLS transcode test because ffmpeg/ffprobe are unavailable");
        return;
    }
    let fixture = fixture();
    let avi_path = fixture.root.join("media/Legacy Clip.avi");
    let generated = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("testsrc=duration=9:size=64x48:rate=10")
        .args(["-f", "lavfi", "-i", "sine=frequency=440:duration=9"])
        .args(["-c:v", "mpeg4", "-c:a", "mp3", "-shortest"])
        .arg(&avi_path)
        .status()
        .unwrap();
    assert!(generated.success(), "could not generate the sample AVI");
    let original = std::fs::read(&avi_path).unwrap();
    let avi = Media {
        id: "1-2".to_owned(),
        title: "Legacy Clip".to_owned(),
        path: avi_path,
        size: original.len() as u64,
        container: "avi".to_owned(),
        mime: "video/x-msvideo".to_owned(),
        metadata_revision: 0,
        modified_at: 7,
    };
    {
        let mut media = fixture.state.media.write().unwrap();
        let mut list = (**media).clone();
        list.push(avi.clone());
        *media = Arc::new(list);
    }
    let nav = crate::media_store::short_id(&avi.id);
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/watch?id={nav}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 200_000).await.unwrap()).unwrap();
    assert_eq!(payload["player"]["webTranscode"], true);
    assert_eq!(payload["player"]["hlsUrl"], format!("/web/hls?id={nav}"));
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/watch?id={}", demo_nav()),
        Body::empty(),
    )
    .await;
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 200_000).await.unwrap()).unwrap();
    assert_eq!(payload["player"]["webTranscode"], false);
    assert!(payload["player"]["hlsUrl"].is_null());

    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/web/hls?id={nav}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(response.headers()[header::CONTENT_TYPE]
        .to_str()
        .unwrap()
        .starts_with("application/vnd.apple.mpegurl"));
    let playlist = body_string(response).await;
    assert!(playlist.starts_with("#EXTM3U\n"), "{playlist}");
    assert!(playlist.contains("#EXT-X-ENDLIST"), "{playlist}");
    for index in 0..3 {
        assert!(
            playlist.contains(&format!("/web/hls?id={nav}&segment={index}")),
            "{playlist}"
        );
    }

    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/web/hls?id={nav}&segment=0"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "video/mp2t");
    let segment = to_bytes(response.into_body(), 10_000_000).await.unwrap();
    assert!(segment.len() > 100);
    assert_eq!(segment[0], 0x47, "segment is not MPEG-TS");

    // Only the requested segment (and at most the next prefetched one) is
    // converted; the whole movie is never transcoded up front. Segments live
    // in the mode's own cache folder under the per-media directory.
    let cache_root = fixture.root.join("config/transcode-cache");
    let cache_dir = std::fs::read_dir(&cache_root)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.is_dir())
        .expect("HLS segment cache directory");
    let transcode_dir = cache_dir.join("transcode");
    assert!(transcode_dir.join("segment-00000.ts").is_file());
    assert!(
        !transcode_dir.join("segment-00002.ts").exists(),
        "whole file was converted instead of on-demand segments"
    );

    // Seeking to a later segment transcodes only that segment.
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/web/hls?id={nav}&segment=2"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let seek_segment = to_bytes(response.into_body(), 10_000_000).await.unwrap();
    assert!(seek_segment.len() > 100);
    assert_eq!(seek_segment[0], 0x47);

    // The original stream endpoint still serves the original AVI bytes.
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/web/stream?id={nav}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "video/x-msvideo");
    assert_eq!(
        to_bytes(response.into_body(), 20_000_000)
            .await
            .unwrap()
            .to_vec(),
        original
    );
}

#[tokio::test]
async fn web_page_does_not_await_media_inspection() {
    let fixture = fixture();
    fixture.state.media_info.lock().unwrap().clear();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let inspection_guard = fixture.state.media_info_inspection_lock.lock().await;

    let response = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        send(
            &fixture.app,
            Method::GET,
            &format!("/api/web/watch?id={}", demo_nav()),
            Body::empty(),
        ),
    )
    .await
    .expect("web page render waited for media inspection");
    assert_eq!(response.status(), StatusCode::OK);
    assert!(fixture
        .state
        .media_info_pending
        .lock()
        .unwrap()
        .contains(&media.id));

    drop(inspection_guard);
}

fn tv_fixture() -> Fixture {
    let id = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "mplex-plex-tv-endpoint-tests-{}-{id}",
        std::process::id()
    ));
    let config_dir = root.join("config");
    let media_dir = root.join("media");
    std::fs::create_dir_all(&config_dir).unwrap();
    let relative_paths = [
        "Example Show/Season 01/Example.Show.S01E01.Pilot.mkv",
        "Example Show/Season 01/Example.Show.S01E02.Next.mkv",
    ];
    let media = relative_paths
        .iter()
        .enumerate()
        .map(|(index, relative)| {
            let path = media_dir.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"0123456789abcdef").unwrap();
            Media {
                id: format!("tv-{index}"),
                title: format!("Episode {index}"),
                path,
                size: 16,
                container: "mkv".to_owned(),
                mime: "video/x-matroska".to_owned(),
                metadata_revision: 0,
                modified_at: 0,
            }
        })
        .collect::<Vec<_>>();
    let config_path = config_dir.join("config.toml");
    let (db, machine_identifier) = open_database(&config_path).unwrap();
    authorize_test_fixture(&db);
    let config = Config {
        bind: "127.0.0.1:0".to_owned(),
        libraries: vec![ConfigLibrary {
            name: "Shows".to_owned(),
            kind: "tv".to_owned(),
            enabled: true,
            folders: vec![media_dir.clone()],
            show_recently_added: true,
            show_continue_watching: true,
            scan_enabled: true,
            scan_interval_value: 5,
            scan_interval_unit: "minutes".to_owned(),
            plex_agent: None,
            plex_scanner: None,
            plex_language: None,
            metadata_agent_provider_group_id: None,
            plex_preferences: None,
        }],
        metadata_storage: "media".to_owned(),
        tmdb_bearer_token: None,
        audio_language_primary: "en".to_owned(),
        audio_language_secondary: None,
        subtitle_language_primary: "en".to_owned(),
        subtitle_language_secondary: "vi".to_owned(),
        bilingual_subtitles_enabled: true,
        subtitle_provider_api_key: None,
        subtitle_automatic_download: false,
        subtitle_minimum_score: 60,
        skip_intro_mode: SkipMode::Manual,
        skip_credits_mode: SkipMode::Manual,
        marker_detection_enabled: true,
        mcp_enabled: true,
        mcp_allowed_hosts: Vec::new(),
        opds_enabled: true,
        plex_enabled: true,
        audiobookshelf_enabled: true,
        immich_enabled: true,
        web_port: 4826,
        audiobookshelf_port: 13378,
        immich_port: 2283,
        plex_account_preferences: BTreeMap::new(),
    };
    sync_config_libraries(&db, &config).unwrap();
    let part_id = plex_part_id(&media[0]);
    let change_stamp = super::media_modified_at(&media[0]);
    let shared_config = Arc::new(Mutex::new(config));
    let shared_db = Arc::new(Mutex::new(db));
    let (plex_notifications, _) = tokio::sync::broadcast::channel(64);
    let state = AppState {
        config: shared_config.clone(),
        config_path: Arc::new(config_path),
        db: shared_db.clone(),
        server_name: Arc::new(super::RwLock::new("harbinger".to_owned())),
        machine_identifier: Arc::from(machine_identifier),
        root: Arc::new(media_dir),
        media: Arc::new(super::RwLock::new(Arc::new(media))),
        inventory_scan_lock: Arc::new(tokio::sync::Mutex::new(())),
        plex_notifications,
        media_info: Arc::new(Mutex::new(HashMap::new())),
        media_info_pending: Arc::new(Mutex::new(HashSet::new())),
        media_info_inspection_lock: Arc::new(tokio::sync::Mutex::new(())),
        plex_stream_selections: Arc::new(Mutex::new(HashMap::new())),
        plex_play_queues: Arc::new(Mutex::new(HashMap::new())),
        next_plex_play_queue_id: Arc::new(std::sync::atomic::AtomicU64::new(1)),
        plex_playback_states: Arc::new(Mutex::new(HashMap::new())),
        plex_remux_sessions: Arc::new(Mutex::new(HashMap::new())),
        plex_scrobbled_sessions: Arc::new(Mutex::new(HashSet::new())),
        plex_webhook_delivery_lock: Arc::new(tokio::sync::Mutex::new(())),
        metrics: super::metrics::Metrics::new(),
        updates: crate::harbinger::update::UpdateManager::new(),
        web_port: Arc::new(std::sync::atomic::AtomicU16::new(super::WEB_UI_PORT)),

        plex_tls: PlexTls::load(root.join("config/certs")).unwrap(),
    };
    Fixture {
        app: build_app(state.clone()).layer(axum::middleware::from_fn(inject_test_cookie)),
        state,
        config: shared_config,
        db: shared_db,
        root,
        part_id,
        subtitle_id: 0,
        change_stamp,
    }
}

fn authorize_test_fixture(db: &rusqlite::Connection) {
    let token = "unit-test-session";
    let token_hash = format!("{:x}", super::Sha256::digest(token.as_bytes()));
    db.execute(
        "INSERT INTO web_admin (id, password_hash) VALUES (1, 'test-hash')",
        [],
    )
    .unwrap();
    db.execute(
        "INSERT INTO web_sessions (token_hash, expires_at) VALUES (?1, 4102444800)",
        [&token_hash],
    )
    .unwrap();
    // The first-run gate requires an account to exist before the web surface
    // is served at all; without this row every web test would land on setup.
    db.execute(
        "INSERT INTO users (id, name, username, password_hash, user_type) VALUES ('admin', 'Administrator', 'admin', 'test-hash', 'admin')",
        [],
    )
    .unwrap();
}

async fn inject_test_cookie(
    mut request: Request<Body>,
    next: axum::middleware::Next,
) -> axum::response::Response {
    request.headers_mut().insert(
        header::COOKIE,
        "harbinger_session=unit-test-session".parse().unwrap(),
    );
    next.run(request).await
}

async fn send(app: &Router, method: Method, uri: &str, body: Body) -> axum::response::Response {
    app.clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(uri)
                .body(body)
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn send_form(
    app: &Router,
    method: Method,
    uri: &str,
    body: &str,
) -> axum::response::Response {
    app.clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(uri)
                .header(header::COOKIE, "harbinger_session=unit-test-session")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(body.to_owned()))
                .unwrap(),
        )
        .await
        .unwrap()
}

async fn send_async_form(
    app: &Router,
    method: Method,
    uri: &str,
    body: &str,
) -> axum::response::Response {
    app.clone()
        .oneshot(
            Request::builder()
                .method(method)
                .uri(uri)
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .header("X-Mplex-Async", "1")
                .body(Body::from(body.to_owned()))
                .unwrap(),
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn web_ui_requires_admin_session_while_plex_api_remains_available() {
    let fixture = fixture();
    if let Ok(db) = fixture.state.db.lock() {
        let _ = db.execute(
            "INSERT OR IGNORE INTO users (id, name, username, password_hash, user_type) VALUES ('admin', 'Administrator', 'admin', 'test-hash', 'admin')",
            [],
        );
    }
    let app = build_app(fixture.state.clone());
    for path in [
        "/",
        "/settings?tab=dashboard",
        "/settings",
        "/web/dashboard/stats",
        "/web/watch-action",
    ] {
        let response = app
            .clone()
            .oneshot(Request::builder().uri(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::SEE_OTHER, "{path}");
        assert_eq!(response.headers()[header::LOCATION], "/auth");
    }
    // The retired connection probe must reach the router's 404 (which makes
    // stale tabs clear their polling timer), never a redirect to the sign-in
    // page that fetch() would silently follow.
    let ping = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/web/ping")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(ping.status(), StatusCode::NOT_FOUND);
    assert!(!ping.headers().contains_key(header::LOCATION));
    let spoofed = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/settings")
                .header("X-Plex-Product", "Plex Web")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(spoofed.status(), StatusCode::SEE_OTHER);
    let plex = app
        .oneshot(
            Request::builder()
                .uri("/library/sections")
                .header("X-Plex-Product", "Plex Web")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(plex.status(), StatusCode::OK);
}

#[tokio::test]
async fn web_and_plex_listener_surfaces_are_separated() {
    let fixture = fixture();
    if let Ok(db) = fixture.state.db.lock() {
        let _ = db.execute(
            "INSERT OR IGNORE INTO users (id, name, username, password_hash, user_type) VALUES ('admin', 'Administrator', 'admin', 'test-hash', 'admin')",
            [],
        );
    }
    let web = build_web_listener_app(fixture.state.clone());
    let plex = build_plex_listener_app(fixture.state.clone());

    let web_plex_request = web
        .oneshot(
            Request::builder()
                .uri("/identity")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(web_plex_request.status(), StatusCode::NOT_FOUND);

    let plex_web_request = plex
        .oneshot(
            Request::builder()
                .uri("/settings")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(plex_web_request.status(), StatusCode::NOT_FOUND);

    let web_dashboard = build_web_listener_app(fixture.state.clone())
        .oneshot(
            Request::builder()
                .uri("/settings?tab=dashboard")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(web_dashboard.status(), StatusCode::SEE_OTHER);
    assert_eq!(web_dashboard.headers()[header::LOCATION], "/auth");

    let plex_dashboard = build_plex_listener_app(fixture.state.clone())
        .oneshot(
            Request::builder()
                .uri("/settings?tab=dashboard")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(plex_dashboard.status(), StatusCode::NOT_FOUND);

    let plex_root = build_plex_listener_app(fixture.state.clone())
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(plex_root.status(), StatusCode::OK);

    let legacy_web = build_plex_listener_app(fixture.state.clone())
        .oneshot(
            Request::builder()
                .uri("/web/index.html")
                .header(header::HOST, "localhost:32400")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(legacy_web.status(), StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(
        legacy_web.headers()[header::LOCATION],
        "http://localhost:4826/"
    );

    let legacy_web_root = build_plex_listener_app(fixture.state.clone())
        .oneshot(
            Request::builder()
                .uri("/web/")
                .header(header::HOST, "localhost:32400")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(legacy_web_root.status(), StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(
        legacy_web_root.headers()[header::LOCATION],
        "http://localhost:4826/"
    );

    let web_root = build_web_listener_app(fixture.state.clone())
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(web_root.status(), StatusCode::SEE_OTHER);
    assert_eq!(web_root.headers()[header::LOCATION], "/auth");
}

#[tokio::test]
async fn favicon_is_served_without_web_authentication() {
    let fixture = fixture();
    let app = build_web_listener_app(fixture.state.clone());
    let response = send(&app, Method::GET, "/favicon.ico", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "image/x-icon");
    let body = to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    assert_eq!(&body[..4], &[0, 0, 1, 0]);
}

#[tokio::test]
async fn web_pages_reference_the_favicon() {
    let fixture = fixture();
    let app = build_app(fixture.state.clone());
    for uri in ["/", "/auth", "/settings"] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(uri)
                    .header(header::COOKIE, "harbinger_session=unit-test-session")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
        let body = to_bytes(response.into_body(), 4 * 1024 * 1024)
            .await
            .unwrap();
        let html = String::from_utf8(body.to_vec()).unwrap();
        assert!(
            html.contains(r#"<link rel="icon" href="/favicon.ico" sizes="any">"#),
            "{uri} does not reference the favicon"
        );
    }
    // The dead folder-browser page is gone: the picker is a client dialog on
    // /api/web/browse.
    let gone = app
        .oneshot(
            Request::builder()
                .uri("/settings/browse")
                .header(header::COOKIE, "harbinger_session=unit-test-session")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(gone.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn first_run_creates_admin_and_starts_an_authenticated_session() {
    let fixture = fixture();
    let app = build_app(fixture.state.clone());
    {
        let db = fixture.db.lock().unwrap();
        db.execute("DELETE FROM web_sessions", []).unwrap();
        db.execute("DELETE FROM users", []).unwrap();
        db.execute("DELETE FROM web_admin", []).unwrap();
    }
    let setup = send(&app, Method::GET, "/auth", Body::empty()).await;
    assert_eq!(setup.status(), StatusCode::OK);
    // The first-run state endpoint is unauthenticated by design (the auth
    // gate lets /auth* through): it answers the setup question before any
    // session exists.
    let (state_status, state_payload) = web_json_response(&app, "/auth/state").await;
    assert_eq!(state_status, StatusCode::OK);
    assert_eq!(state_payload["setup"], serde_json::json!(true));
    let created = send_form(
        &app,
        Method::POST,
        "/auth/setup",
        "password=correct-horse-battery&confirm_password=correct-horse-battery",
    )
    .await;
    assert_eq!(created.status(), StatusCode::SEE_OTHER);
    let (state_status, state_payload) = web_json_response(&app, "/auth/state").await;
    assert_eq!(state_status, StatusCode::OK);
    assert_eq!(state_payload["setup"], serde_json::json!(false));
    assert!(created.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .contains("SameSite=Lax"));
    let cookie = created.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    let settings = app
        .oneshot(
            Request::builder()
                .uri("/settings")
                .header(header::COOKIE, cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(settings.status(), StatusCode::OK);
}

#[test]
fn plex_sign_in_upgrades_existing_admin_cookie_for_cross_site_forwarding() {
    let headers = HeaderMap::from_iter([(
        header::COOKIE,
        HeaderValue::from_static("harbinger_session=existing-session"),
    )]);
    let mut response = StatusCode::SEE_OTHER.into_response();

    super::refresh_web_session_cookie(&headers, &mut response);

    assert_eq!(
        response.headers()[header::SET_COOKIE],
        "harbinger_session=existing-session; Path=/; HttpOnly; SameSite=Lax; Max-Age=1209600"
    );
}

#[test]
fn plex_auth_keeps_product_identity_separate_from_server_display_name() {
    let configured_name = "Living Room Server";
    let auth_url = super::plex_auth_url(
        "stable-client-id",
        "pin-code",
        configured_name,
        "http://localhost:32400/settings/plex/callback?pin_id=1234",
    );

    assert!(auth_url.contains("clientID=stable-client-id"));
    assert!(auth_url.contains("context%5Bdevice%5D%5Bproduct%5D=harbinger"));
    assert!(auth_url.contains("context%5Bdevice%5D%5BdeviceName%5D=Living%20Room%20Server"));
    assert!(auth_url.contains(
        "forwardUrl=http%3A%2F%2Flocalhost%3A32400%2Fsettings%2Fplex%2Fcallback%3Fpin_id%3D1234"
    ));
}

#[test]
fn plex_auth_uses_a_stable_auth_client_identifier_and_product_for_pin_creation_and_polling() {
    let fixture = fixture();
    *fixture.state.server_name.write().unwrap() = "Living Room Server".to_owned();

    assert_eq!(
        super::plex_auth_client_identifier(&fixture.state),
        format!("{}-auth", fixture.state.machine_identifier)
    );
    assert_eq!(super::plex_auth_product(&fixture.state), "harbinger");
}

#[test]
fn plex_device_jwk_declares_signing_use() {
    let signing_key = ed25519_dalek::SigningKey::from_bytes(&[1; 32]);
    let jwk = super::plex_device_jwk(&signing_key, "test-key-id");

    assert_eq!(jwk["kty"], "OKP");
    assert_eq!(jwk["crv"], "Ed25519");
    assert_eq!(jwk["use"], "sig");
    assert_eq!(jwk["kid"], "test-key-id");
    assert_eq!(jwk["alg"], "EdDSA");
}

#[test]
fn plex_pin_status_request_uses_the_documented_device_jwt_parameter() {
    let url = super::plex_pin_status_url(1234, "signed-device-jwt");
    let query = url.query_pairs().collect::<Vec<_>>();

    assert!(query
        .iter()
        .any(|(key, value)| key == "deviceJWT" && value == "signed-device-jwt"));
    assert!(!query.iter().any(|(key, _)| key == "code"));
}

#[test]
fn plex_pin_status_accepts_the_documented_auth_token_response() {
    let pending: super::PlexPinStatusResponse =
        serde_json::from_str(r#"{"authToken":null}"#).unwrap();
    assert!(pending.auth_token.is_none());

    let confirmed: super::PlexPinStatusResponse =
        serde_json::from_str(r#"{"authToken":"plex-account-token"}"#).unwrap();
    assert_eq!(confirmed.auth_token.as_deref(), Some("plex-account-token"));
}

#[test]
fn plex_pin_error_summary_keeps_the_api_reason_without_raw_response_data() {
    assert_eq!(
        super::plex_pin_error_summary(r#"{"error":"Code not found or expired","status":404}"#),
        Some("Code not found or expired".to_owned())
    );
    assert_eq!(super::plex_pin_error_summary("not json"), None);
}

#[test]
fn plex_auth_status_selects_the_newest_pin_or_the_callback_specific_pin() {
    let fixture = fixture();
    let connection = fixture.db.lock().unwrap();
    connection
        .execute(
            "INSERT INTO plex_auth (id, code, created_at) VALUES (101, 'older', 1000), (202, 'newer', 2000)",
            [],
        )
        .unwrap();

    assert_eq!(super::plex_auth_pin_id(&connection, None), Some(202));
    assert_eq!(super::plex_auth_pin_id(&connection, Some(101)), Some(101));
}

#[test]
fn plex_server_registration_uses_the_configured_server_name() {
    let fixture = fixture();
    let configured_name = "Living Room Plex";

    let xml = super::plex_server_registration_xml(&fixture.state, configured_name).unwrap();
    let date = xml
        .split(" date=\"")
        .nth(1)
        .and_then(|value| value.split('\"').next())
        .expect("registration XML contains a date");
    assert!(date.parse::<u128>().is_ok());
    let xml = xml.replace(&format!("date=\"{date}\""), "date=\"DATE\"");

    assert_eq!(
        xml,
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?><MediaContainer size=\"2\"><Server name=\"Living Room Plex\" host=\"\" localAddresses=\"127.0.0.1\" machineIdentifier=\"{}\" version=\"1.43.4.10903-e5521bd8c\" date=\"DATE\" relay=\"0\" /><Directory key=\"1\" type=\"movie\" title=\"Movies\" uuid=\"mplex-1\" /></MediaContainer>",
            fixture.state.machine_identifier
        )
    );
}

#[test]
fn plex_server_registration_keeps_instance_identity_distinct() {
    let first = fixture();
    let second = fixture();
    first.config.lock().unwrap().bind = "10.20.61.51:32400".to_owned();
    second.config.lock().unwrap().bind = "10.20.61.172:32400".to_owned();

    let first_xml = super::plex_server_registration_xml(&first.state, "harbinger-ace").unwrap();
    let second_xml = super::plex_server_registration_xml(&second.state, "hb-nico").unwrap();

    assert!(first_xml.contains("name=\"harbinger-ace\" host=\"\" localAddresses=\"10.20.61.51\""));
    assert!(second_xml.contains("name=\"hb-nico\" host=\"\" localAddresses=\"10.20.61.172\""));
    assert!(first_xml.contains(&format!(
        "machineIdentifier=\"{}\"",
        first.state.machine_identifier
    )));
    assert!(second_xml.contains(&format!(
        "machineIdentifier=\"{}\"",
        second.state.machine_identifier
    )));
    assert_ne!(
        first.state.machine_identifier,
        second.state.machine_identifier
    );
    assert!(!first_xml.contains(" port=\""));
    assert!(!second_xml.contains(" port=\""));
}

#[tokio::test]
async fn plex_server_registration_uses_reference_pms_endpoint() {
    // The reference endpoint is the production URL; run under the provider
    // mock lock so an overlapping mocked test's override cannot answer.
    let _guard = provider_mock_context().await;
    assert_eq!(
        super::plex_server_registration_url(),
        "https://plex.tv/servers.xml"
    );
}

#[test]
fn plex_resource_summary_exposes_http_only_publication_without_tokens() {
    let resources = serde_json::json!([{
        "clientIdentifier": "server-id",
        "name": "Living Room Server",
        "provides": "server",
        "accessToken": "must-not-be-logged",
        "connections": [
            {
                "address": "10.20.61.51",
                "port": 32400,
                "protocol": "http",
                "local": true,
                "uri": "http://10.20.61.51:32400"
            },
            {
                "address": "14.161.43.148",
                "port": 32400,
                "protocol": "http",
                "local": false,
                "uri": "http://14.161.43.148:32400"
            }
        ]
    }]);

    assert!(super::plex_resources_contain(&resources, "server-id"));
    assert!(!super::plex_resources_contain_local_https(
        &resources,
        "server-id"
    ));

    let summary = super::plex_resource_connection_summary(&resources, "server-id");

    assert!(summary.to_string().contains("10.20.61.51"));
    assert!(summary.to_string().contains("14.161.43.148"));
    assert!(!summary.to_string().contains("must-not-be-logged"));
}

#[test]
fn plex_account_resource_inventory_lists_servers_without_tokens_or_connections() {
    let resources = serde_json::json!([
        {
            "clientIdentifier": "nico-id",
            "name": "hb-nico",
            "provides": "server",
            "accessToken": "nico-secret",
            "connections": [{"uri": "http://nico.example:32400"}]
        },
        {
            "machineIdentifier": "ace-id",
            "name": "harbinger-ace",
            "provides": "server",
            "accessToken": "ace-secret"
        },
        {
            "clientIdentifier": "client-id",
            "name": "Plex Client",
            "provides": "player",
            "accessToken": "client-secret"
        }
    ]);

    let inventory = super::plex_account_resource_inventory(&resources).to_string();

    assert!(inventory.contains("nico-id"));
    assert!(inventory.contains("hb-nico"));
    assert!(inventory.contains("ace-id"));
    assert!(inventory.contains("harbinger-ace"));
    assert!(!inventory.contains("nico-secret"));
    assert!(!inventory.contains("ace-secret"));
    assert!(!inventory.contains("client-secret"));
    assert!(!inventory.contains("nico.example"));
}

#[tokio::test]
async fn settings_server_name_is_saved_and_advertised_to_plex_clients() {
    let fixture = fixture();
    let saved = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/settings/server-name")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from("server_name=Living+Room+Plex"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(saved.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        saved.headers()[header::LOCATION],
        "/settings?server_name_saved=true"
    );

    let identity = send(&fixture.app, Method::GET, "/identity", Body::empty()).await;
    assert_eq!(identity.status(), StatusCode::OK);
    let identity_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(identity.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(
        identity_json["MediaContainer"]["friendlyName"],
        "Living Room Plex"
    );
}

#[tokio::test]
async fn settings_indicates_saved_tmdb_token_without_disclosing_it() {
    let fixture = fixture();
    let initial = send(&fixture.app, Method::GET, "/api/web/settings", Body::empty()).await;
    assert_eq!(initial.status(), StatusCode::OK);
    let initial: serde_json::Value = serde_json::from_slice(
        &to_bytes(initial.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    assert_eq!(initial["tmdbTokenSaved"], false);
    // The client renders both status strings from this flag.
    let view_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/settings.js", Body::empty()).await,
    )
    .await;
    assert!(view_js.contains("No TMDB token is saved."));
    assert!(view_js.contains("TMDB token is saved."));
    assert!(view_js.contains("Leave the field blank to keep it"));

    let secret = "tmdb-test-token-must-not-render";
    fixture.config.lock().unwrap().tmdb_bearer_token = Some(secret.to_owned());
    let saved = send(&fixture.app, Method::GET, "/api/web/settings", Body::empty()).await;
    assert_eq!(saved.status(), StatusCode::OK);
    let saved: serde_json::Value = serde_json::from_slice(
        &to_bytes(saved.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    assert_eq!(saved["tmdbTokenSaved"], true);
    assert!(!saved.to_string().contains(secret));
}

#[tokio::test]
async fn settings_folder_browse_lists_directories_for_the_picker() {
    let fixture = fixture();
    // An existing directory returns its path, its parent, and its subdirectories.
    let web_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/web");
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/browse?path={}", web_dir),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let value: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 1_000_000).await.unwrap())
            .unwrap();
    assert_eq!(value["path"], web_dir);
    assert!(value["parent"].is_string());
    let folders = value["folders"].as_array().unwrap();
    assert_eq!(folders[0]["name"], "views");
    assert!(folders.iter().all(|f| f["path"].as_str().unwrap().starts_with(web_dir)));

    // A nonexistent directory is 404; a path that is a file is 400.
    let missing = send(
        &fixture.app,
        Method::GET,
        "/api/web/browse?path=/does-not-exist-harbinger-browse-test",
        Body::empty(),
    )
    .await;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    let file = send(
        &fixture.app,
        Method::GET,
        &format!(
            "/api/web/browse?path={}",
            concat!(env!("CARGO_MANIFEST_DIR"), "/web/styles.css")
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(file.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn settings_logs_tab_displays_recent_events() {
    let _log_guard = super::LOG_TEST_LOCK.lock().await;
    let mut log_updates = super::log_broadcast().subscribe();
    let fixture = fixture();
    super::push_log_line("event=http_request method=GET path=/settings".to_owned());
    super::push_log_line("event=tmdb \x1b[31msearch\x1b[0m finished".to_owned());
    let mut streamed_lines = Vec::new();
    while let Ok(event) = log_updates.try_recv() {
        if let super::LogEvent::Entry(_, line) = event {
            streamed_lines.push(line);
        }
    }
    assert!(streamed_lines.contains(&"event=http_request method=GET path=/settings".to_owned()));
    assert!(streamed_lines.contains(&"event=tmdb search finished".to_owned()));
    let response = send(&fixture.app, Method::GET, "/api/web/settings", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let settings: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let log_levels = settings["options"]["logLevels"].as_array().unwrap();
    assert_eq!(log_levels[0]["value"], "error");
    assert_eq!(log_levels.last().unwrap()["value"], "trace");

    // The logs tab (search, reverse, copy, download, level, clear, live
    // socket) renders client-side from the settings view module.
    let view_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/settings.js", Body::empty()).await,
    )
    .await;
    for needle in [
        "id=\"settings-logs-search\"",
        "id=\"settings-logs-reverse\"",
        "id=\"settings-logs-copy\"",
        "id=\"settings-logs-copy-status\"",
        "id=\"settings-logs-download\"",
        "href=\"/settings/logs/download\"",
        "aria-label=\"Download log history\"",
        "aria-label=\"Copy visible log entries\"",
        "/settings/logs/level",
        "id=\"settings-logs-level\"",
        "Log level",
        "id=\"settings-logs-clear\"",
        "aria-label=\"Clear log\"",
        "/settings/logs/clear",
        "visibleLogLines.map(localLogLine)",
        "navigator.clipboard?.writeText",
        "\"log-timestamp\"",
        "\"log-tag-source\"",
        "const logTimestampPattern = /^(\\d\\d\\d\\d-\\d\\d-\\d\\d",
        "\\[(TRC|DBG|INF|WRN|ERR)\\]",
        "localLogTimestamp(parts[1], parts[2])",
        "const threshold = levelThreshold(logLevelSelect.value)",
        "lineLevelRank(line)",
        "logLevelSelect.addEventListener(\"change\"",
        "\"log-key\"",
        "\"log-value\"",
        "renderLogLines(visibleLogLines)",
        "update.type === \"cleared\"",
        "id=\"settings-logs-output\"",
        "Reverse filter (show non-matching)",
        "id=\"settings-logs-live\"",
        "id=\"settings-logs-follow\"",
        "id=\"settings-logs-pause\"",
        "aria-label=\"Pause log updates\"",
        "aria-pressed=\"false\"",
        "classList.toggle(\"is-paused\", paused)",
        "class=\"log-actions\"",
        "class=\"log-search-field\"",
        "const setLogPaused",
        "if (!logsPaused) filterLogs();",
        "/settings/logs/socket",
    ] {
        assert!(view_js.contains(needle), "logs view is missing {needle}");
    }
    assert!(!view_js.contains(">Refresh</a>"));

    // Recent events reach the UI through the log download feed.
    let download = send(
        &fixture.app,
        Method::GET,
        "/settings/logs/download",
        Body::empty(),
    )
    .await;
    assert_eq!(download.status(), StatusCode::OK);
    let download = body_string(download).await;
    assert!(download.contains("event=http_request method=GET path=/settings"));
    assert!(download.contains("event=tmdb search finished"));
    assert!(!download.contains('\u{1b}'));

    let (_, log_snapshot) = super::recent_log_snapshot();
    assert!(log_snapshot.contains(&"event=http_request method=GET path=/settings".to_owned()));
    assert!(log_snapshot.contains(&"event=tmdb search finished".to_owned()));

}

#[tokio::test]
async fn settings_logs_can_clear_the_in_memory_buffer() {
    let _log_guard = super::LOG_TEST_LOCK.lock().await;
    let fixture = fixture();
    let mut log_updates = super::log_broadcast().subscribe();
    let token = format!(
        "event=clear_log_test_{}",
        NEXT_FIXTURE.load(Ordering::Relaxed)
    );
    super::push_log_line(token.clone());

    let response = send(
        &fixture.app,
        Method::POST,
        "/settings/logs/clear",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        response.headers()[header::LOCATION].to_str().unwrap(),
        "/settings?tab=logs"
    );

    let mut cleared = false;
    while let Ok(event) = log_updates.try_recv() {
        if matches!(event, super::LogEvent::Cleared(_)) {
            cleared = true;
        }
    }
    assert!(cleared);
    assert!(!super::recent_log_snapshot().1.contains(&token));
}

#[tokio::test]
async fn library_refresh_rerenders_the_view_from_json() {
    // The SPA refreshes the library view by re-fetching /api/web/library and
    // re-rendering it client-side (no server-side card diffing anymore).
    let fixture = fixture();
    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/library?library=0",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    assert_eq!(payload["view"], "grid");
    assert!(!payload["items"].as_array().unwrap().is_empty());
    let app_js = body_string(
        send(&fixture.app, Method::GET, "/web/app.js", Body::empty()).await,
    )
    .await;
    assert!(app_js.contains(
        "window.__mplexRefresh = () => navigate(location.href, { push: false, keepScroll: true })"
    ));
}

#[tokio::test]
async fn spa_navigation_inherits_the_library_context_once() {
    // @rules.harbinger.library_context_nav — the inheritance lives in
    // navigate() so link clicks and a view's internal navigation inherit
    // alike; a second copy in the click handler would drift.
    let fixture = fixture();
    let app_js = body_string(
        send(&fixture.app, Method::GET, "/web/app.js", Body::empty()).await,
    )
    .await;
    assert!(app_js.contains("pageUrl.searchParams.set(\"library\", currentLibrary)"));
    assert!(app_js.contains("window.__mplexNavigate = (url) => navigate(url, { push: true })"));
    // The click handler carries no duplicate: only navigate() sets it.
    assert!(!app_js.contains("url.searchParams.set(\"library\""));
}

#[tokio::test]
async fn dead_document_prefixes_are_not_ui_urls() {
    // The legacy /books/ and /library/ document prefixes are dead: the
    // server serves no route for them (MID-only addressing — items live at
    // /?id=<mid>), so isUiPath must not intercept them as UI URLs.
    let fixture = fixture();
    let app_js = body_string(
        send(&fixture.app, Method::GET, "/web/app.js", Body::empty()).await,
    )
    .await;
    assert!(!app_js.contains("pathname.startsWith(\"/books/\")"));
    assert!(!app_js.contains("pathname.startsWith(\"/library/\")"));
}

#[tokio::test]
async fn watch_view_inserts_the_translated_subtitle_option_first() {
    // Bilingual entries lead the subtitle list — the shared order the server
    // applies to both the web track list and the Plex stream list — so the
    // client-created live translation joins them at the front instead of
    // being appended last.
    let fixture = fixture();
    let watch_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/watch.js", Body::empty()).await,
    )
    .await;
    assert!(watch_js.contains("subtitleSelect.insertBefore(translatedOption"));
    assert!(!watch_js.contains("subtitleSelect.append(translatedOption)"));
}

#[tokio::test]
async fn settings_log_download_keeps_history_beyond_the_live_buffer() {
    let _log_guard = super::LOG_TEST_LOCK.lock().await;
    let fixture = fixture();
    super::clear_log_lines();
    let token = "event=history_marker";
    super::push_log_line(token.to_owned());
    for index in 0..super::MAX_LOG_LINES {
        super::push_log_line(format!("event=history_filler_{index}"));
    }
    let (_, live) = super::recent_log_snapshot();
    assert!(!live.contains(&token.to_owned()));

    let response = send(
        &fixture.app,
        Method::GET,
        "/settings/logs/download",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body = String::from_utf8(body.to_vec()).unwrap();
    assert!(body.contains(token));
}

#[tokio::test]
async fn settings_logs_can_select_the_lowest_visible_level() {
    let _log_guard = super::LOG_TEST_LOCK.lock().await;
    let fixture = fixture();
    let _ = super::set_log_level("info");

    let response = send_form(
        &fixture.app,
        Method::POST,
        "/settings/logs/level",
        "level=trace",
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        response.headers()[header::LOCATION].to_str().unwrap(),
        "/settings?tab=logs"
    );
    assert_eq!(super::current_log_level(), "trace");
    let page = send(&fixture.app, Method::GET, "/api/web/settings", Body::empty()).await;
    assert_eq!(page.status(), StatusCode::OK);
    let page: serde_json::Value =
        serde_json::from_slice(&to_bytes(page.into_body(), 1_000_000).await.unwrap()).unwrap();
    assert_eq!(page["logLevel"], "trace");
    let levels = page["options"]["logLevels"].as_array().unwrap();
    assert_eq!(levels[0]["value"], "error");
    assert!(levels.iter().position(|level| level["value"] == "trace").unwrap()
        > levels.iter().position(|level| level["value"] == "error").unwrap());

    let response = send_form(
        &fixture.app,
        Method::POST,
        "/settings/logs/level",
        "level=error",
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(super::current_log_level(), "error");
    let page = send(&fixture.app, Method::GET, "/api/web/settings", Body::empty()).await;
    let page: serde_json::Value =
        serde_json::from_slice(&to_bytes(page.into_body(), 1_000_000).await.unwrap()).unwrap();
    assert_eq!(page["logLevel"], "error");

    let response = send_form(
        &fixture.app,
        Method::POST,
        "/settings/logs/level",
        "level=info",
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(super::current_log_level(), "info");
}

#[tokio::test]
async fn settings_logs_can_be_downloaded_as_a_text_file() {
    let _log_guard = super::LOG_TEST_LOCK.lock().await;
    let fixture = fixture();
    let token = format!(
        "event=download_log_test_{}",
        NEXT_FIXTURE.load(Ordering::Relaxed)
    );
    super::push_log_line(token.clone());

    let response = send(
        &fixture.app,
        Method::GET,
        "/settings/logs/download",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE].to_str().unwrap(),
        "text/plain; charset=utf-8"
    );
    assert_eq!(
        response.headers()[header::CACHE_CONTROL].to_str().unwrap(),
        "no-store"
    );
    let disposition = response.headers()[header::CONTENT_DISPOSITION]
        .to_str()
        .unwrap();
    assert!(disposition.starts_with("attachment; filename=\"harbinger-logs-"));
    assert!(disposition.ends_with(".log\""));
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body = String::from_utf8(body.to_vec()).unwrap();
    assert!(body.contains(&token));
    assert!(body.ends_with('\n'));
}

#[tokio::test]
async fn settings_can_rename_a_library() {
    let fixture = fixture();
    let response = send_form(
        &fixture.app,
        Method::POST,
        "/settings/libraries/0/rename",
        "name=My+Films",
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert!(response.headers()[header::LOCATION]
        .to_str()
        .unwrap()
        .contains("library_renamed=true"));
    assert_eq!(fixture.config.lock().unwrap().libraries[0].name, "My Films");
    let saved_config = std::fs::read_to_string(fixture.root.join("config/config.toml")).unwrap();
    assert!(saved_config.contains("My Films"));

    let response = send(&fixture.app, Method::GET, "/api/web/settings", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let settings: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let library = &settings["libraries"][0];
    assert_eq!(library["id"], 0);
    assert_eq!(library["name"], "My Films");
}

#[tokio::test]
async fn library_rename_rejects_blank_names_and_unknown_libraries() {
    let fixture = fixture();
    for (path, body) in [
        ("/settings/libraries/0/rename", "name=%20%20"),
        ("/settings/libraries/9/rename", "name=Unknown"),
    ] {
        let response = send_form(&fixture.app, Method::POST, path, body).await;
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
    }

    let mut duplicate = fixture.config.lock().unwrap().libraries[0].clone();
    duplicate.name = "Archive".to_owned();
    fixture.config.lock().unwrap().libraries.push(duplicate);
    let response = send_form(
        &fixture.app,
        Method::POST,
        "/settings/libraries/0/rename",
        "name=archive",
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(fixture.config.lock().unwrap().libraries[0].name, "Movies");
}

#[tokio::test]
async fn plex_artwork_serves_config_sidecar_cover() {
    let fixture = fixture();
    fixture.config.lock().unwrap().metadata_storage = "config".to_owned();
    let artwork_dir = super::config_metadata_sidecar_path(&fixture.state, "1-1")
        .parent()
        .unwrap()
        .to_path_buf();
    std::fs::create_dir_all(&artwork_dir).unwrap();
    std::fs::write(artwork_dir.join("cover.jpg"), b"cover bytes").unwrap();

    let response = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1/thumb",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(body.as_ref(), b"cover bytes");

    let web_app = build_web_listener_app(fixture.state.clone())
        .layer(axum::middleware::from_fn(inject_test_cookie));
    let response = web_app
        .oneshot(
            Request::builder()
                .uri("/api/artwork/media/1-1/cover")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(body.as_ref(), b"cover bytes");
}

#[cfg(unix)]
#[tokio::test]
async fn generated_video_frame_cover_is_cached_and_reused() {
    use std::os::unix::fs::PermissionsExt;

    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let bytes = [0xFFu8, 0xD8, 0xFF, 0xE0, 0x01, 0x02, 0x03];
    let frame = fixture.root.join("frame.jpg");
    std::fs::write(&frame, bytes).unwrap();
    let script = fixture.root.join("fake-ffmpeg");
    std::fs::write(&script, format!("#!/bin/sh\ncat '{}'\n", frame.display())).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

    let generated =
        super::plex_frame_cover_with_ffmpeg(&fixture.state, &media, script.to_str().unwrap()).await;
    assert_eq!(generated.as_deref(), Some(bytes.as_slice()));
    let cache = super::plex_frame_cover_cache_path(&fixture.state, &media);
    assert_eq!(std::fs::read(cache).unwrap(), bytes);

    let cached =
        super::plex_frame_cover_with_ffmpeg(&fixture.state, &media, "/definitely/missing/ffmpeg")
            .await;
    assert_eq!(cached.as_deref(), Some(bytes.as_slice()));
}

#[tokio::test]
async fn tv_artwork_comes_from_the_show_object_directory() {
    let fixture = fixture();
    {
        let mut config = fixture.config.lock().unwrap();
        config.metadata_storage = "config".to_owned();
        config.libraries[0].kind = "tv".to_owned();
    }
    let show = fixture.root.join("media/Show");
    let season = show.join("season.01");
    std::fs::create_dir_all(&season).unwrap();
    let first_path = season.join("Show.S01E01.mkv");
    let second_path = season.join("Show.S01E02.mkv");
    std::fs::write(&first_path, b"first").unwrap();
    std::fs::write(&second_path, b"second").unwrap();
    let first = Media {
        id: "1-1".to_owned(),
        title: "Show.S01E01".to_owned(),
        path: first_path,
        size: 5,
        container: "mkv".to_owned(),
        mime: "video/x-matroska".to_owned(),
        metadata_revision: 0,
        modified_at: 0,
    };
    let second = Media {
        id: "1-2".to_owned(),
        title: "Show.S01E02".to_owned(),
        path: second_path,
        size: 6,
        container: "mkv".to_owned(),
        mime: "video/x-matroska".to_owned(),
        metadata_revision: 0,
        modified_at: 0,
    };
    // Put the later episode first in the snapshot. The show's cover is stored
    // once in the show's own object directory, so snapshot order and which
    // episode requested it never matter.
    *fixture.state.media.write().unwrap() = Arc::new(vec![second.clone(), first.clone()]);
    let show_key = super::metadata_records::show_key(1, std::path::Path::new("Show"));
    let cover_path = super::config_object_dir(&fixture.state, &show_key).join("cover.jpg");
    std::fs::create_dir_all(cover_path.parent().unwrap()).unwrap();
    std::fs::write(&cover_path, b"tv cover").unwrap();

    let app = build_web_listener_app(fixture.state.clone())
        .layer(axum::middleware::from_fn(inject_test_cookie));
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/artwork/media/1-2/cover")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(body.as_ref(), b"tv cover");
}

#[tokio::test]
async fn tv_artwork_ignores_episode_object_directories() {
    let fixture = fixture();
    {
        let mut config = fixture.config.lock().unwrap();
        config.metadata_storage = "config".to_owned();
        config.libraries[0].kind = "tv".to_owned();
    }
    let season = fixture.root.join("media/Show/season.01");
    std::fs::create_dir_all(&season).unwrap();
    let first_path = season.join("Show.S01E01.mkv");
    let second_path = season.join("Show.S01E02.mkv");
    std::fs::write(&first_path, b"first").unwrap();
    std::fs::write(&second_path, b"second").unwrap();
    let first = Media {
        id: "1-1".to_owned(),
        title: "Show.S01E01".to_owned(),
        path: first_path,
        size: 5,
        container: "mkv".to_owned(),
        mime: "video/x-matroska".to_owned(),
        metadata_revision: 0,
        modified_at: 0,
    };
    let second = Media {
        id: "1-2".to_owned(),
        title: "Show.S01E02".to_owned(),
        path: second_path,
        size: 6,
        container: "mkv".to_owned(),
        mime: "video/x-matroska".to_owned(),
        metadata_revision: 0,
        modified_at: 0,
    };
    *fixture.state.media.write().unwrap() = Arc::new(vec![first.clone(), second.clone()]);
    // An image in an episode object directory is not show artwork: the show's
    // own object directory owns the poster and backdrop.
    let key = super::database_media_key(1, &second.id);
    let cover_path = super::config_object_dir(&fixture.state, &key).join("cover.jpg");
    std::fs::create_dir_all(cover_path.parent().unwrap()).unwrap();
    std::fs::write(&cover_path, b"wrong place").unwrap();

    let app = build_web_listener_app(fixture.state.clone())
        .layer(axum::middleware::from_fn(inject_test_cookie));
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/artwork/media/1-1/cover")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn missing_artwork_does_not_wait_for_a_running_inventory_scan() {
    let fixture = fixture();
    std::fs::remove_file(fixture.root.join("media/.hbgr/banner.jpg")).unwrap();
    let _scan_guard = fixture.state.inventory_scan_lock.lock().await;
    let response = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        super::plex_artwork(&fixture.state, "1-1", "banner.jpg"),
    )
    .await
    .expect("artwork must not wait for the inventory scan lock");
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn plex_episode_still_outranks_the_season_cover() {
    // Plex clients draw one card per episode; an episode's own TMDB still
    // must answer its `cover.jpg` request even when a season poster exists.
    let fixture = tv_fixture();
    let snapshot = super::media_snapshot(&fixture.state);
    let media = snapshot
        .iter()
        .find(|media| media.id == "tv-0")
        .cloned()
        .expect("the TV fixture has an episode");
    let season = media.path.parent().unwrap();
    let episode_artwork = season.join(".hbgr/episodes");
    std::fs::create_dir_all(&episode_artwork).unwrap();
    std::fs::write(episode_artwork.join("s01e01.jpg"), b"episode still").unwrap();
    // The season's poster would otherwise win the shared cover lookup.
    std::fs::create_dir_all(season.join(".hbgr")).unwrap();
    std::fs::write(season.join(".hbgr/cover.jpg"), b"season cover").unwrap();

    let response = super::plex_artwork(&fixture.state, &media.id, "cover.jpg").await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(body.as_ref(), b"episode still");
}

#[tokio::test]
async fn other_video_cover_upload_overrides_artwork() {
    let fixture = fixture();
    fixture.config.lock().unwrap().libraries[0].kind = "other".to_owned();
    std::fs::remove_file(fixture.root.join("media/.hbgr/cover.jpg")).unwrap();
    let cover = [0xFFu8, 0xD8, 0xFF, 0xE0, 0x10, 0x20, 0x30];
    let response = send(
        &fixture.app,
        Method::POST,
        // The cover flow addresses the item by id, never by path
        // (@rules.harbinger.media_artwork_ids).
        "/web/audiobook-cover?id=1-1",
        Body::from(cover.to_vec()),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        std::fs::read(fixture.root.join("media/.hbgr/1-1/cover.jpg")).unwrap(),
        cover
    );
    assert!(fixture
        .root
        .join("media/.hbgr/1-1")
        .join(super::USER_COVER_MARKER)
        .exists());
    assert!(!fixture.root.join("media/.hbgr/cover.jpg").exists());

    let artwork = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1/thumb",
        Body::empty(),
    )
    .await;
    assert_eq!(artwork.status(), StatusCode::OK);
    let body = to_bytes(artwork.into_body(), usize::MAX).await.unwrap();
    assert_eq!(body.as_ref(), cover.as_slice());
}

#[tokio::test]
async fn other_video_cover_upload_respects_config_storage_mode() {
    let fixture = fixture();
    {
        let mut config = fixture.config.lock().unwrap();
        config.metadata_storage = "config".to_owned();
        config.libraries[0].kind = "other".to_owned();
    }
    let media_cover = fixture.root.join("media/.hbgr/cover.jpg");
    std::fs::remove_file(&media_cover).unwrap();
    let cover = [0xFFu8, 0xD8, 0xFF, 0xE0, 0x40, 0x50, 0x60];
    let response = send(
        &fixture.app,
        Method::POST,
        "/web/audiobook-cover?id=1-1",
        Body::from(cover.to_vec()),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert!(!media_cover.exists());
    let config_cover = super::config_metadata_sidecar_path(&fixture.state, "1-1")
        .parent()
        .unwrap()
        .join("cover.jpg");
    assert_eq!(std::fs::read(&config_cover).unwrap(), cover);
    assert!(super::user_cover_marker(config_cover.parent().unwrap()).exists());

    let artwork = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1/thumb",
        Body::empty(),
    )
    .await;
    assert_eq!(artwork.status(), StatusCode::OK);
    let body = to_bytes(artwork.into_body(), usize::MAX).await.unwrap();
    assert_eq!(body.as_ref(), cover.as_slice());
}

#[tokio::test]
async fn tmdb_artwork_never_overwrites_a_user_cover() {
    let _prompt = provider_mock_context().await;
    let fixture = fixture();
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/t/p/w780/poster.jpg"))
        .respond_with(
            wiremock::ResponseTemplate::new(200).set_body_raw(b"tmdb".to_vec(), "image/jpeg"),
        )
        .mount(&server)
        .await;
    crate::net::set_test_url_override("https://image.tmdb.org", &server.uri());

    let media_root = fixture.root.join("media");
    let cover = media_root.join(".hbgr/cover.jpg");
    std::fs::write(&cover, b"user").unwrap();
    let marker = super::user_cover_marker(cover.parent().unwrap());
    std::fs::write(&marker, b"").unwrap();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let metadata = serde_json::json!({"poster_path": "/poster.jpg"});
    let client = crate::http::client();

    super::download_tmdb_artwork(
        &client,
        "token",
        &media_root,
        &media.path,
        "1-1",
        &metadata,
        &fixture.state,
        true,
    )
    .await
    .unwrap();
    assert_eq!(std::fs::read(&cover).unwrap(), b"user");
    assert!(marker.exists());

    // Without the user marker a metadata refresh may replace provider art.
    std::fs::remove_file(&marker).unwrap();
    super::download_tmdb_artwork(
        &client,
        "token",
        &media_root,
        &media.path,
        "1-1",
        &metadata,
        &fixture.state,
        true,
    )
    .await
    .unwrap();
    assert_eq!(std::fs::read(&cover).unwrap(), b"tmdb");
}

#[tokio::test]
async fn other_library_tile_falls_back_to_first_item_cover() {
    let fixture = fixture();
    fixture.config.lock().unwrap().libraries[0].kind = "other".to_owned();
    std::fs::remove_file(fixture.root.join("media/.hbgr/cover.jpg")).unwrap();

    let home = send(&fixture.app, Method::GET, "/api/web/home", Body::empty()).await;
    assert_eq!(home.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(home.into_body(), 1_000_000)
            .await
            .unwrap(),
    )
    .unwrap();
    // The home card layers up to three thumbnails; a one-item "other"
    // library fans a single cover.
    let covers = &payload["libraries"][0]["artwork"]["covers"];
    let covers = covers.as_array().unwrap();
    assert_eq!(covers.len(), 1);
    assert!(covers[0]
        .as_str()
        .unwrap()
        .contains(&format!(
            "/api/artwork/media/{}/cover",
            crate::media_store::short_id("1-1")
        )));
    assert_eq!(
        payload["libraries"][0]["artwork"]["banner"],
        covers[0].clone()
    );
}

#[tokio::test]
async fn plex_section_composite_serves_library_artwork() {
    let fixture = fixture();
    let response = send(
        &fixture.app,
        Method::GET,
        "/library/sections/1/composite/123",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(body.as_ref(), b"cover");

    let sections = send(
        &fixture.app,
        Method::GET,
        "/library/sections",
        Body::empty(),
    )
    .await;
    let sections: serde_json::Value =
        serde_json::from_slice(&to_bytes(sections.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert!(sections["MediaContainer"]["Directory"][0]["composite"]
        .as_str()
        .unwrap()
        .starts_with("/library/sections/1/composite/"));
    assert_eq!(
        sections["MediaContainer"]["Directory"][0]["thumb"],
        sections["MediaContainer"]["Directory"][0]["composite"]
    );
}

#[tokio::test]
async fn hbweb_serves_config_sidecar_banner() {
    let fixture = fixture();
    fixture.config.lock().unwrap().metadata_storage = "config".to_owned();
    let artwork_dir = super::config_metadata_sidecar_path(&fixture.state, "1-1")
        .parent()
        .unwrap()
        .to_path_buf();
    std::fs::create_dir_all(&artwork_dir).unwrap();
    std::fs::write(artwork_dir.join("banner.jpg"), b"banner bytes").unwrap();

    let web_app = build_web_listener_app(fixture.state.clone())
        .layer(axum::middleware::from_fn(inject_test_cookie));
    let response = web_app
        .oneshot(
            Request::builder()
                .uri("/api/artwork/media/1-1/banner")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(body.as_ref(), b"banner bytes");
}

#[tokio::test]
async fn hbweb_uses_config_sidecar_banner_as_show_background() {
    let fixture = tv_fixture();
    fixture.config.lock().unwrap().metadata_storage = "config".to_owned();
    let root = fixture.root.join("media");
    let show_directory = root.join("Example Show");
    let record_path = super::metadata_records::show_record_path(
        &fixture.state,
        1,
        &root,
        &show_directory,
    )
    .expect("config show record path");
    let artwork_dir = record_path.parent().unwrap().to_path_buf();
    std::fs::create_dir_all(&artwork_dir).unwrap();
    std::fs::write(artwork_dir.join("banner.jpg"), b"banner bytes").unwrap();

    let nav_id = crate::media_store::short_id("tv-0");
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/artwork/media/{nav_id}/banner"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        to_bytes(response.into_body(), usize::MAX).await.unwrap().as_ref(),
        b"banner bytes"
    );
    let show_id = super::metadata_records::show_id_for(1, std::path::Path::new("Example Show"));
    let (status, payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/show?id={show_id}&view=show"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // @rules.harbinger.media_artwork_ids — the show cover is id-addressed.
    assert!(payload["show"]["cover"]
        .as_str()
        .unwrap()
        .contains("/api/artwork/media/"));
}

#[tokio::test]
async fn hbweb_show_backdrop_main_tag_closes_its_style_attribute() {
    let fixture = tv_fixture();
    let show_artwork = fixture.root.join("media/Example Show/.hbgr");
    std::fs::create_dir_all(&show_artwork).unwrap();
    std::fs::write(show_artwork.join("banner.jpg"), b"show banner").unwrap();

    // The banner is served through the id-addressed artwork route; the shell
    // document's <main> is static and never builds an inline style attribute.
    let banner = send(
        &fixture.app,
        Method::GET,
        &format!(
            "/api/artwork/media/{}/banner",
            crate::media_store::short_id("tv-0")
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(banner.status(), StatusCode::OK);
    assert_eq!(
        to_bytes(banner.into_body(), usize::MAX).await.unwrap().as_ref(),
        b"show banner"
    );
    let shell = body_string(send(&fixture.app, Method::GET, "/", Body::empty()).await).await;
    assert!(shell.contains(r#"<main id="app""#));
    assert!(!shell.contains("<main style="));
}

#[test]
fn startup_retries_saved_plex_token_after_publication_failure() {
    let fixture = fixture();
    fixture
        .db
        .lock()
        .unwrap()
        .execute(
            "UPDATE server_identity SET plex_account_token = 'saved-server-token', claimed = 0, plex_last_error = 'Plex.tv did not publish the local HTTPS connection' WHERE id = 1",
            [],
        )
        .unwrap();

    assert_eq!(
        super::plex_startup_registration(&fixture.db.lock().unwrap()),
        Some(("saved-server-token".to_owned(), false))
    );

    super::set_plex_registration_state(&fixture.db.lock().unwrap(), true, None).unwrap();
    let (claimed, error): (bool, Option<String>) = fixture
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT claimed, plex_last_error FROM server_identity WHERE id = 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert!(claimed);
    assert_eq!(error, None);
}

#[test]
fn plex_resources_recognize_a_plex_direct_url_with_a_local_ip_address() {
    let resources = serde_json::json!([{
        "clientIdentifier": "server-id",
        "provides": "server",
        "connections": [{
            "address": "10.20.61.51",
            "port": 32400,
            "protocol": "https",
            "local": true,
            "uri": "https://10-20-61-51.cert-hash.plex.direct:32400"
        }]
    }]);

    assert!(super::plex_resources_contain_local_https(
        &resources,
        "server-id"
    ));
}

#[test]
fn plex_local_http_connection_keeps_registration_usable_without_local_https() {
    let resources = serde_json::json!([{
        "clientIdentifier": "server-id",
        "provides": "server",
        "accessToken": "server-token",
        "connections": [{
            "address": "10.20.61.51",
            "port": 32400,
            "protocol": "http",
            "local": true,
            "uri": "http://10.20.61.51:32400"
        }]
    }]);

    assert!(super::plex_resources_contain(&resources, "server-id"));
    assert!(super::plex_resources_contain_local_connection(
        &resources,
        "server-id"
    ));
    assert!(!super::plex_resources_contain_local_https(
        &resources,
        "server-id"
    ));
}

#[test]
fn plex_registration_contract_accepts_local_http_with_remote_plex_direct_https() {
    let fixture = fixture();
    fixture
        .db
        .lock()
        .unwrap()
        .execute(
            "UPDATE server_identity SET plex_account_token = 'saved-server-token', claimed = 0, plex_last_error = 'previous publication failure' WHERE id = 1",
            [],
        )
        .unwrap();

    let urls =
        super::plex_publish_urls(&["10.20.61.51".parse().unwrap()], 32400, Some("cert-hash"));
    assert_eq!(
        urls,
        [
            "http://10.20.61.51:32400",
            "https://10-20-61-51.cert-hash.plex.direct:32400"
        ]
    );
    let announce = super::plex_device_announce_query(&urls, true, "saved-server-token");
    assert!(announce.contains(&(
        "Connection[][uri]",
        "https://10-20-61-51.cert-hash.plex.direct:32400"
    )));

    let machine_identifier = fixture.state.machine_identifier.as_ref();
    let resources = serde_json::json!([{
        "clientIdentifier": machine_identifier,
        "provides": "server",
        "accessToken": "server-access-token",
        "connections": [
            {
                "address": "10.20.61.51",
                "port": 32400,
                "protocol": "http",
                "local": true,
                "uri": "http://10.20.61.51:32400"
            },
            {
                "address": "10-20-61-51.cert-hash.plex.direct",
                "port": 32400,
                "protocol": "https",
                "local": false,
                "uri": "https://10-20-61-51.cert-hash.plex.direct:32400"
            }
        ]
    }]);
    assert!(super::plex_resources_contain(
        &resources,
        machine_identifier
    ));
    assert!(super::plex_resources_contain_local_connection(
        &resources,
        machine_identifier
    ));
    assert!(!super::plex_resources_contain_local_https(
        &resources,
        machine_identifier
    ));

    assert_eq!(
        super::plex_startup_registration(&fixture.db.lock().unwrap()),
        Some(("saved-server-token".to_owned(), false))
    );
    super::set_plex_registration_state(&fixture.db.lock().unwrap(), true, None).unwrap();
    let claimed: bool = fixture
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT claimed FROM server_identity WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(claimed);
}

#[tokio::test]
async fn settings_saves_and_validates_per_library_scan_schedule() {
    let fixture = fixture();
    let response = send(&fixture.app, Method::GET, "/api/web/settings", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let settings: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let library = &settings["libraries"][0];
    assert_eq!(library["scanIntervalValue"], 5);
    assert_eq!(library["scanIntervalUnit"], "minutes");
    assert_eq!(library["scanEnabled"], true);
    let scan_units = settings["options"]["scanUnits"].as_array().unwrap();
    assert_eq!(
        scan_units
            .iter()
            .map(|unit| unit["value"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["seconds", "minutes", "hours"]
    );
    // The library card chrome (scan actions, folders, delete, save) ships in
    // the client settings module.
    let view_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/settings.js", Body::empty()).await,
    )
    .await;
    for needle in [
        "library-scan-refresh-metadata-",
        "library-scan-force-",
        "/settings/libraries/${i}/scan",
        "library-add-folder-form-",
        "action=\"/settings/folders/remove\"",
        "Remove folder",
        "library-delete-form-",
        "library-save-${i}",
        "open-add-library",
        "Store metadata with media",
        "Store metadata in config folder",
        "X-Mplex-Async",
        "window.scrollTo(0, scrollTop)",
        // The master-detail render must query the (possibly detached) stack
        // element it is handed, not the live document — otherwise the rail
        // and detail pane render empty until a later re-render.
        "root.querySelector(\"#libraries-list-container\")",
        "root.querySelector(\"#library-detail-pane\")",
        "renderLibraryRail(stack, json)",
    ] {
        assert!(view_js.contains(needle), "settings view is missing {needle}");
    }

    let saved = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/settings/libraries/scan-settings")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(
                    "library_id=0&scan_enabled=true&scan_interval_value=2&scan_interval_unit=seconds",
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(saved.status(), StatusCode::SEE_OTHER);
    {
        let config = fixture.config.lock().unwrap();
        let library = &config.libraries[0];
        assert!(library.scan_enabled);
        assert_eq!(library.scan_interval_value, 2);
        assert_eq!(library.scan_interval_unit, "seconds");
        assert_eq!(
            super::library_scan_interval(library),
            std::time::Duration::from_secs(2)
        );
    }

    let disabled = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/settings/libraries/scan-settings")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(
                    "library_id=0&scan_interval_value=1&scan_interval_unit=hours",
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(disabled.status(), StatusCode::SEE_OTHER);
    {
        let config = fixture.config.lock().unwrap();
        assert!(!config.libraries[0].scan_enabled);
        assert_eq!(config.libraries[0].scan_interval_unit, "hours");
    }

    let invalid = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/settings/libraries/scan-settings")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(Body::from(
                    "library_id=0&scan_enabled=true&scan_interval_value=0&scan_interval_unit=minutes",
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(invalid.status(), StatusCode::SEE_OTHER);
    let config = fixture.config.lock().unwrap();
    assert!(!config.libraries[0].scan_enabled);
    assert_eq!(config.libraries[0].scan_interval_value, 1);
    assert_eq!(config.libraries[0].scan_interval_unit, "hours");
}

#[tokio::test]
async fn removing_a_library_folder_keeps_media_files_and_rejects_stale_paths() {
    let fixture = fixture();
    let folder_path = fixture.root.join("media").to_string_lossy().into_owned();
    let media_file = fixture.root.join("media/Demo.mkv");

    let stale = send_form(
        &fixture.app,
        Method::POST,
        "/settings/folders/remove",
        "library_id=0&folder_index=0&path=%2Fstale",
    )
    .await;
    assert_eq!(stale.status(), StatusCode::SEE_OTHER);
    assert_eq!(fixture.config.lock().unwrap().libraries[0].folders.len(), 1);

    let response = send_form(
        &fixture.app,
        Method::POST,
        "/settings/folders/remove",
        &format!("library_id=0&folder_index=0&path={folder_path}"),
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert!(fixture.config.lock().unwrap().libraries[0]
        .folders
        .is_empty());
    assert!(media_file.exists());

    let connection = fixture.db.lock().unwrap();
    let folder_count: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM library_folders WHERE path = ?1",
            [&folder_path],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(folder_count, 0);
    let group_count: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM library_groups WHERE name = 'Movies'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(group_count, 1);
}

#[tokio::test]
async fn removing_a_library_folder_uses_async_responses() {
    let fixture = fixture();
    let folder_path = fixture.root.join("media").to_string_lossy().into_owned();
    let media_file = fixture.root.join("media/Demo.mkv");

    let stale = send_async_form(
        &fixture.app,
        Method::POST,
        "/settings/folders/remove",
        "library_id=0&folder_index=0&path=%2Fstale",
    )
    .await;
    assert_eq!(stale.status(), StatusCode::CONFLICT);
    assert_eq!(fixture.config.lock().unwrap().libraries[0].folders.len(), 1);

    let removed = send_async_form(
        &fixture.app,
        Method::POST,
        "/settings/folders/remove",
        &format!("library_id=0&folder_index=0&path={folder_path}"),
    )
    .await;
    assert_eq!(removed.status(), StatusCode::NO_CONTENT);
    assert!(fixture.config.lock().unwrap().libraries[0]
        .folders
        .is_empty());
    assert!(media_file.exists());
}

#[tokio::test]
async fn library_settings_save_updates_name_schedule_and_home_sections_together() {
    let fixture = fixture();
    let original_name = fixture.config.lock().unwrap().libraries[0].name.clone();
    let invalid = send_form(
        &fixture.app,
        Method::POST,
        "/settings/libraries/0/save",
        "name=Ignored&scan_interval_value=0&scan_interval_unit=seconds",
    )
    .await;
    assert_eq!(invalid.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        fixture.config.lock().unwrap().libraries[0].name,
        original_name
    );

    let response = send_form(
        &fixture.app,
        Method::POST,
        "/settings/libraries/0/save",
        "name=Series&scan_enabled=true&scan_interval_value=2&scan_interval_unit=seconds&show_recently_added=true&show_continue_watching=true",
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let location = response.headers()[header::LOCATION].to_str().unwrap();
    assert!(location.contains("library_saved=true"));
    assert!(location.contains("library_open=0"));
    {
        let config = fixture.config.lock().unwrap();
        let library = &config.libraries[0];
        assert_eq!(library.name, "Series");
        assert!(library.scan_enabled);
        assert_eq!(library.scan_interval_value, 2);
        assert_eq!(library.scan_interval_unit, "seconds");
        assert!(library.show_recently_added);
        assert!(library.show_continue_watching);
    }
    let connection = fixture.db.lock().unwrap();
    assert!(connection
        .query_row(
            "SELECT id FROM library_groups WHERE name = ?1",
            ["Series"],
            |row| { row.get::<_, i64>(0) }
        )
        .is_ok());
}

#[tokio::test]
async fn forced_scan_all_libraries_reports_forced_mode() {
    let fixture = fixture();
    let response = send(
        &fixture.app,
        Method::POST,
        "/settings/scan?force=true",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let location = response.headers()[header::LOCATION].to_str().unwrap();
    assert!(location.contains("force=true"));

    // The forced-mode report rides the redirect query; the SPA surfaces it.
    assert!(location.contains("inventory_scan=1"));
}

#[tokio::test]
async fn manual_scan_updates_web_and_plex_inventory_without_changing_existing_ids() {
    let fixture = fixture();
    let media_dir = fixture.root.join("media");
    std::fs::write(media_dir.join("Added.mp4"), b"new media").unwrap();
    std::fs::write(media_dir.join("notes.txt"), b"not a video").unwrap();

    let scanned = send(&fixture.app, Method::POST, "/settings/scan", Body::empty()).await;
    assert_eq!(scanned.status(), StatusCode::SEE_OTHER);
    let location = scanned.headers()[header::LOCATION].to_str().unwrap();
    assert!(location.contains("inventory_scan=2"));
    std::fs::write(media_dir.join("PlexAdded.mp4"), b"new Plex media").unwrap();
    let refreshed = send(
        &fixture.app,
        Method::GET,
        "/library/sections/1/refresh",
        Body::empty(),
    )
    .await;
    assert_eq!(refreshed.status(), StatusCode::OK);

    let web = send(
        &fixture.app,
        Method::GET,
        "/api/web/library?library=0",
        Body::empty(),
    )
    .await;
    assert_eq!(web.status(), StatusCode::OK);
    let web: serde_json::Value =
        serde_json::from_slice(&to_bytes(web.into_body(), 1_000_000).await.unwrap()).unwrap();
    assert!(web["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["title"] == "Added"));

    let plex = send(
        &fixture.app,
        Method::GET,
        "/library/sections/1/all",
        Body::empty(),
    )
    .await;
    assert_eq!(plex.status(), StatusCode::OK);
    let plex: serde_json::Value =
        serde_json::from_slice(&to_bytes(plex.into_body(), usize::MAX).await.unwrap()).unwrap();
    let items = plex["MediaContainer"]["Metadata"].as_array().unwrap();
    assert_eq!(items.len(), 3);
    assert!(items.iter().any(|item| item["title"] == "Added"));
    assert!(items.iter().any(|item| item["title"] == "PlexAdded"));
    assert_eq!(
        send(
            &fixture.app,
            Method::GET,
            "/library/metadata/1048577",
            Body::empty(),
        )
        .await
        .status(),
        StatusCode::OK
    );
    let canonical_root = tokio::fs::canonicalize(&media_dir).await.unwrap();
    let mut restarted_media = super::scan_media(&canonical_root, "movie").await.unwrap();
    {
        let connection = fixture.db.lock().unwrap();
        super::assign_media_ids(
            &connection,
            1,
            &canonical_root,
            &media_dir,
            &mut restarted_media,
        )
        .unwrap();
    }
    assert_eq!(
        restarted_media
            .iter()
            .find(|media| media.path.ends_with("Demo.mkv"))
            .unwrap()
            .id,
        "1-1"
    );
    assert_eq!(
        restarted_media
            .iter()
            .find(|media| media.path.ends_with("Added.mp4"))
            .unwrap()
            .id,
        "1-2"
    );
    assert_eq!(
        send(
            &fixture.app,
            Method::POST,
            "/playQueues?type=video&uri=%2Flibrary%2Fmetadata%2F1048577",
            Body::empty(),
        )
        .await
        .status(),
        StatusCode::OK
    );
    assert_eq!(
        send(
            &fixture.app,
            Method::POST,
            "/playQueues?type=video&uri=%2Flibrary%2Fmetadata%2F1048578",
            Body::empty(),
        )
        .await
        .status(),
        StatusCode::OK
    );
    let second_media_dir = fixture.root.join("second-media");
    std::fs::create_dir_all(&second_media_dir).unwrap();
    std::fs::write(
        second_media_dir.join("SectionTwo.mkv"),
        b"section two media",
    )
    .unwrap();
    fixture
        .config
        .lock()
        .unwrap()
        .libraries
        .push(super::ConfigLibrary {
            name: "Other videos".to_owned(),
            kind: "other".to_owned(),
            enabled: true,
            folders: vec![second_media_dir],
            show_recently_added: true,
            show_continue_watching: true,
            scan_enabled: true,
            scan_interval_value: 5,
            scan_interval_unit: "minutes".to_owned(),
            plex_agent: None,
            plex_scanner: None,
            plex_language: None,
            metadata_agent_provider_group_id: None,
            plex_preferences: None,
        });
    {
        let config = fixture.config.lock().unwrap();
        let connection = fixture.db.lock().unwrap();
        super::sync_config_libraries(&connection, &config).unwrap();
    }
    let second_refresh = send(
        &fixture.app,
        Method::GET,
        "/library/sections/2/refresh",
        Body::empty(),
    )
    .await;
    assert_eq!(second_refresh.status(), StatusCode::OK);
    let second_listing = send(
        &fixture.app,
        Method::GET,
        "/library/sections/2/all",
        Body::empty(),
    )
    .await;
    let second_listing: serde_json::Value = serde_json::from_slice(
        &to_bytes(second_listing.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    let second_items = second_listing["MediaContainer"]["Metadata"]
        .as_array()
        .unwrap();
    assert_eq!(second_items.len(), 1);
    assert_eq!(second_items[0]["title"], "SectionTwo");
}

#[test]
fn manual_scans_match_existing_unmatched_media() {
    assert!(!crate::metadata_scan_assets_only(0, true));
    assert!(crate::metadata_scan_assets_only(0, false));
    assert!(!crate::metadata_scan_assets_only(1, false));
}

#[tokio::test]
async fn scans_keep_existing_supported_media_omitted_by_scan() {
    let fixture = fixture();
    let omitted_dir = fixture.root.join("media/.scanner-hidden");
    std::fs::create_dir_all(&omitted_dir).unwrap();
    let omitted_path = omitted_dir.join("Demo.mkv");
    std::fs::write(&omitted_path, b"video").unwrap();
    let mut media = fixture.state.media.write().unwrap();
    let mut items = media.as_ref().clone();
    let mut stale_item = items[0].clone();
    stale_item.id = "1-2".to_owned();
    stale_item.title = "Demo hidden".to_owned();
    stale_item.path = omitted_path.clone();
    items.push(stale_item);
    *media = Arc::new(items);
    drop(media);

    let mut notifications = fixture.state.plex_notifications.subscribe();
    let scan = send(&fixture.app, Method::POST, "/settings/scan", Body::empty()).await;
    assert_eq!(scan.status(), StatusCode::SEE_OTHER);
    assert!(omitted_path.exists());
    assert!(fixture
        .state
        .media
        .read()
        .unwrap()
        .iter()
        .any(|media| media.id == "1-2" && media.path == omitted_path));
    assert!(notifications.try_recv().is_err());
}

#[tokio::test]
async fn stale_episode_request_rescans_without_hiding_its_library() {
    let fixture = tv_fixture();
    {
        let mut media = fixture.state.media.write().unwrap();
        let mut updated = media.as_ref().clone();
        updated[0].id = "1-1".to_owned();
        updated[1].id = "1-2".to_owned();
        *media = Arc::new(updated);
    }
    let initial_scan = send(&fixture.app, Method::POST, "/settings/scan", Body::empty()).await;
    assert_eq!(initial_scan.status(), StatusCode::SEE_OTHER);
    let mut notifications = fixture.state.plex_notifications.subscribe();

    let removed_episode = super::media_snapshot(&fixture.state)[0].clone();
    let rating_key = super::plex_rating_key(&removed_episode);
    std::fs::remove_file(&removed_episode.path).unwrap();

    let scan = send(&fixture.app, Method::POST, "/settings/scan", Body::empty()).await;
    assert_eq!(scan.status(), StatusCode::SEE_OTHER);
    let notification: serde_json::Value =
        serde_json::from_str(&notifications.try_recv().unwrap()).unwrap();
    assert_eq!(notification["NotificationContainer"]["type"], "timeline");
    assert_eq!(
        notification["NotificationContainer"]["TimelineEntry"][0]["sectionID"],
        "1"
    );
    assert_eq!(
        notification["NotificationContainer"]["TimelineEntry"][0]["itemID"],
        rating_key.to_string()
    );
    assert_eq!(
        notification["NotificationContainer"]["TimelineEntry"][0]["state"],
        9
    );

    let stale_item = send(
        &fixture.app,
        Method::GET,
        &format!("/library/metadata/{rating_key}"),
        Body::empty(),
    )
    .await;
    assert_eq!(stale_item.status(), StatusCode::OK);
    let stale_item: serde_json::Value =
        serde_json::from_slice(&to_bytes(stale_item.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    assert_eq!(stale_item["MediaContainer"]["size"], 0);

    let sections = send(
        &fixture.app,
        Method::GET,
        "/library/sections",
        Body::empty(),
    )
    .await;
    assert_eq!(sections.status(), StatusCode::OK);
    let shows = send(
        &fixture.app,
        Method::GET,
        "/library/sections/1/all?type=2",
        Body::empty(),
    )
    .await;
    assert_eq!(shows.status(), StatusCode::OK);
    let shows: serde_json::Value =
        serde_json::from_slice(&to_bytes(shows.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(shows["MediaContainer"]["totalSize"], 1);
}

#[tokio::test]
async fn notification_websocket_does_not_replay_historical_media_as_deleted() {
    let fixture = tv_fixture();
    let stale_path = fixture.root.join("media/.ignored/old-episode.mkv");
    std::fs::create_dir_all(stale_path.parent().unwrap()).unwrap();
    std::fs::write(&stale_path, b"video").unwrap();
    let canonical_path = std::fs::canonicalize(&stale_path).unwrap();
    fixture
        .db
        .lock()
        .unwrap()
        .execute(
            "INSERT INTO media_identity (library_section, canonical_path, media_key) VALUES (?1, ?2, ?3)",
            rusqlite::params![1, canonical_path.to_string_lossy(), "1-999"],
        )
        .unwrap();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let app = fixture.app.clone();
    let server = tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let mut stream = tokio::net::TcpStream::connect(address).await.unwrap();
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let websocket_key = base64::engine::general_purpose::STANDARD.encode([0_u8; 16]);
    let request = format!(
        "GET /:/websocket/notifications HTTP/1.1\r\nHost: localhost\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Key: {websocket_key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).await.unwrap();

    let mut response = Vec::new();
    let mut byte = [0_u8; 1];
    while !response.ends_with(b"\r\n\r\n") {
        tokio::time::timeout(
            std::time::Duration::from_secs(2),
            stream.read_exact(&mut byte),
        )
        .await
        .unwrap()
        .unwrap();
        response.push(byte[0]);
    }
    assert!(String::from_utf8_lossy(&response).starts_with("HTTP/1.1 101"));

    let mut frame = [0_u8; 2];
    assert!(tokio::time::timeout(
        std::time::Duration::from_millis(250),
        stream.read(&mut frame)
    )
    .await
    .is_err());
    server.abort();
}

#[tokio::test]
async fn manual_scan_adds_new_tv_episode_to_plex_inventory() {
    let fixture = tv_fixture();
    let season = fixture.root.join("media/Example Show/Season 01");
    std::fs::write(season.join("Example.Show.S01E03.Added.mkv"), b"new episode").unwrap();

    let scanned = send(&fixture.app, Method::POST, "/settings/scan", Body::empty()).await;
    assert_eq!(scanned.status(), StatusCode::SEE_OTHER);
    assert!(scanned.headers()[header::LOCATION]
        .to_str()
        .unwrap()
        .contains("inventory_scan=3"));

    let response = send(
        &fixture.app,
        Method::GET,
        "/library/sections/1/all",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let json: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    let shows = json["MediaContainer"]["Metadata"].as_array().unwrap();
    assert_eq!(shows.len(), 1);
    assert_eq!(shows[0]["leafCount"], 3);
}

#[tokio::test]
async fn duplicate_tv_episode_files_are_versions_of_one_plex_item() {
    let fixture = tv_fixture();
    let duplicate_path = fixture
        .root
        .join("media/Example Show/Season 01/Example.Show.S01E02.Next-copy.mkv");
    std::fs::write(&duplicate_path, b"alternate-version").unwrap();

    let scan = send(&fixture.app, Method::POST, "/settings/scan", Body::empty()).await;
    assert_eq!(scan.status(), StatusCode::SEE_OTHER);

    let show_response = send(
        &fixture.app,
        Method::GET,
        "/library/sections/1/all",
        Body::empty(),
    )
    .await;
    let show_json: serde_json::Value = serde_json::from_slice(
        &to_bytes(show_response.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(show_json["MediaContainer"]["Metadata"][0]["leafCount"], 2);

    let response = send(
        &fixture.app,
        Method::GET,
        "/library/all?type=4",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let json: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    let items = json["MediaContainer"]["Metadata"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    let episode = items
        .iter()
        .find(|item| item["index"].as_u64() == Some(2))
        .unwrap();
    let media = episode["Media"].as_array().unwrap();
    assert_eq!(media.len(), 2);
    assert_ne!(media[0]["id"], media[1]["id"]);
    let part_ids = media
        .iter()
        .map(|source| source["Part"][0]["id"].as_u64().unwrap())
        .collect::<Vec<_>>();
    assert_ne!(part_ids[0], part_ids[1]);

    let original_path = fixture
        .root
        .join("media/Example Show/Season 01/Example.Show.S01E02.Next.mkv")
        .to_string_lossy()
        .into_owned();
    let original_path_copy = duplicate_path.to_string_lossy().into_owned();
    let mut listed_paths = Vec::new();
    for source in media {
        let part = &source["Part"][0];
        let path = part["file"].as_str().unwrap();
        listed_paths.push(path.to_owned());
        let expected_bytes = if path == original_path.as_str() {
            b"0123456789abcdef".as_slice()
        } else if path == original_path_copy.as_str() {
            b"alternate-version".as_slice()
        } else {
            panic!("unexpected episode file path: {path}");
        };
        let response = send(
            &fixture.app,
            Method::GET,
            part["key"].as_str().unwrap(),
            Body::empty(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            to_bytes(response.into_body(), usize::MAX).await.unwrap(),
            expected_bytes
        );
    }
    assert!(listed_paths.contains(&original_path));
    assert!(listed_paths.contains(&original_path_copy));

    let rating_key = episode["ratingKey"].as_str().unwrap();
    let direct = send(
        &fixture.app,
        Method::GET,
        &format!("/library/metadata/{rating_key}"),
        Body::empty(),
    )
    .await;
    assert_eq!(direct.status(), StatusCode::OK);
    let direct: serde_json::Value =
        serde_json::from_slice(&to_bytes(direct.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(
        direct["MediaContainer"]["Metadata"][0]["Media"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    let queue = send(
        &fixture.app,
        Method::POST,
        &format!("/playQueues?type=video&uri=%2Flibrary%2Fmetadata%2F{rating_key}"),
        Body::empty(),
    )
    .await;
    assert_eq!(queue.status(), StatusCode::OK);
    let queue: serde_json::Value =
        serde_json::from_slice(&to_bytes(queue.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(
        queue["MediaContainer"]["Metadata"][0]["Media"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    let decision = send(
        &fixture.app,
        Method::GET,
        &format!("/video/:/transcode/universal/decision?ratingKey={rating_key}&directPlay=1"),
        Body::empty(),
    )
    .await;
    assert_eq!(decision.status(), StatusCode::OK);
    let decision: serde_json::Value =
        serde_json::from_slice(&to_bytes(decision.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(
        decision["MediaContainer"]["Metadata"][0]["Media"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[tokio::test]
async fn other_libraries_skip_tmdb_metadata_matching() {
    let fixture = fixture();
    fixture.config.lock().unwrap().libraries[0].kind = "other".to_owned();

    let scan = send(
        &fixture.app,
        Method::POST,
        "/settings/libraries/0/scan",
        Body::empty(),
    )
    .await;
    assert_eq!(scan.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        scan.headers()[header::LOCATION],
        "/settings?metadata_matched=0"
    );

    let manual_match = send_form(
        &fixture.app,
        Method::POST,
        "/settings/media/scan",
        "library=0&path=Demo.mkv&title=Demo",
    )
    .await;
    assert_eq!(manual_match.status(), StatusCode::SEE_OTHER);
    assert!(manual_match.headers()[header::LOCATION]
        .to_str()
        .unwrap()
        .contains("TMDB"));
}

#[tokio::test]
async fn audiobook_libraries_skip_tmdb_metadata_matching() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    fixture.config.lock().unwrap().libraries[0].kind = "audiobooks".to_owned();

    let scan = send(
        &fixture.app,
        Method::POST,
        "/settings/libraries/0/scan",
        Body::empty(),
    )
    .await;
    assert_eq!(scan.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        scan.headers()[header::LOCATION],
        "/settings?metadata_matched=0"
    );

    let manual_match = send_form(
        &fixture.app,
        Method::POST,
        "/settings/media/scan",
        "library=0&path=Demo.mkv&title=Demo",
    )
    .await;
    assert_eq!(manual_match.status(), StatusCode::SEE_OTHER);
    assert!(manual_match.headers()[header::LOCATION]
        .to_str()
        .unwrap()
        .contains("TMDB"));
}

#[tokio::test]
async fn scan_files_counts_audio_for_audiobook_libraries() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let root = fixture.root.join("audiobooks-scan");
    std::fs::create_dir_all(&root).unwrap();
    {
        let mut config = fixture.config.lock().unwrap();
        let mut audiobooks = config.libraries[0].clone();
        audiobooks.name = "Scan Audiobooks".to_owned();
        audiobooks.kind = "audiobooks".to_owned();
        audiobooks.folders = vec![root.clone()];
        config.libraries.push(audiobooks);
    }
    crate::audiobookshelf::catalog::Catalog::clear_cache();
    let empty = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);
    assert!(empty.libraries[0].items.is_empty());

    let book_dir = root.join("Author Two").join("Book Two");
    std::fs::create_dir_all(&book_dir).unwrap();
    std::fs::write(book_dir.join("01.m4b"), b"one").unwrap();
    std::fs::write(book_dir.join("02.mp3"), b"two").unwrap();
    std::fs::write(book_dir.join("notes.txt"), b"ignored").unwrap();

    let response = send_form(
        &fixture.app,
        Method::POST,
        "/settings/libraries/1/scan-files",
        "",
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        response.headers()[header::LOCATION],
        "/settings?inventory_scan=2"
    );

    let catalog = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);
    assert_eq!(catalog.libraries.len(), 1);
    assert_eq!(catalog.libraries[0].items.len(), 1);
    assert_eq!(catalog.libraries[0].items[0].audio_files.len(), 2);
}

fn audiobook_web_fixture(name: &str) -> Fixture {
    let fixture = fixture();
    let root = fixture.root.join(name);
    let book_dir = root.join("Author One").join("Book One");
    std::fs::create_dir_all(&book_dir).unwrap();
    std::fs::write(book_dir.join("Chapter 01.m4b"), b"0123456789abcdef").unwrap();
    std::fs::write(book_dir.join("cover.png"), b"cover-bytes").unwrap();
    {
        let mut config = fixture.config.lock().unwrap();
        config.libraries[0].name = format!("{name} Library");
        config.libraries[0].kind = "audiobooks".to_owned();
        config.libraries[0].folders = vec![root];
    }
    crate::audiobookshelf::catalog::Catalog::clear_cache();
    let _ = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);
    fixture
}

fn audiobook_web_fixture_with_metadata(name: &str, description: &str) -> Fixture {
    let fixture = audiobook_web_fixture(name);
    let book_dir = fixture.root.join(name).join("Author One").join("Book One");
    std::fs::write(
        book_dir.join("metadata.json"),
        serde_json::json!({
            "title": "The Silent Harbor",
            "subtitle": "A Stormbound Mystery",
            "authors": ["Nora Vale"],
            "narrators": ["Iris Quinn"],
            "series": ["Stormbound #2"],
            "genres": ["Mystery", "Audio Drama"],
            "publishedYear": "2024",
            "publisher": "Northwind Audio",
            "description": description,
            "chapters": [
                {"id": 1, "title": "The Arrival", "start": 0.0, "end": 12.5},
                {"id": 2, "title": "The Lighthouse", "start": 12.5, "end": 25.0}
            ]
        })
        .to_string(),
    )
    .unwrap();
    crate::audiobookshelf::catalog::Catalog::clear_cache();
    let _ = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);
    fixture
}

async fn body_string(response: axum::response::Response) -> String {
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    String::from_utf8(bytes.to_vec()).unwrap()
}

async fn watch_json(app: &Router, id: &str) -> serde_json::Value {
    let (status, payload) = web_json_response(app, &format!("/api/web/watch?id={id}")).await;
    assert_eq!(status, StatusCode::OK, "watch JSON for {id}");
    payload
}

fn subtitle_track_label<'a>(
    payload: &'a serde_json::Value,
    label: &str,
) -> Option<&'a serde_json::Value> {
    payload["player"]["subtitleTracks"]
        .as_array()?
        .iter()
        .find(|track| {
            track["label"]
                .as_str()
                .is_some_and(|candidate| candidate.starts_with(label))
        })
}

async fn response_json(response: axum::response::Response) -> serde_json::Value {
    serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap()
}

#[tokio::test]
async fn web_library_root_shows_audiobook_cards() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-web-root");
    let item_id = crate::audiobookshelf::catalog::Catalog::load(&fixture.state)
        .libraries[0]
        .items[0]
        .id
        .clone();
    let mid = crate::media_store::short_id(&item_id);
    let (status, payload) = web_json_response(
        &fixture.app,
        "/api/web/library?library=0",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let items = payload["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    let card = &items[0];
    assert_eq!(card["title"], "Book One");
    assert_eq!(card["subtitle"], "Author One");
    assert_eq!(card["kind"], "audiobook");
    assert_eq!(card["key"], mid);
    assert_eq!(card["itemId"], mid);
    assert_eq!(card["href"], format!("/?id={mid}"));
    assert!(card["cover"]
        .as_str()
        .unwrap()
        .contains(&format!("/api/artwork/media/{mid}/cover")));
    assert_eq!(card["actions"]["watched"], true);
    assert_eq!(card["actions"]["setCover"], true);
    assert_eq!(card["actions"]["info"], true);
    assert_eq!(card["actions"]["match"], "audiobook");
    let payload_text = payload.to_string();
    assert!(!payload_text.contains("path=Author%20One%2FBook%20One"));
    assert!(!payload_text.contains("1 track"));

    // The client card renderer carries the book card actions and the cover
    // placeholder/broken-image handling; the geometry lives in styles.css.
    let cards_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/cards.js", Body::empty()).await,
    )
    .await;
    for needle in [
        "Mark as read",
        "Mark as unread",
        "data-watch-action=\"watched\"",
        "data-watch-action=\"unwatched\"",
        "data-set-cover",
        "Set cover image",
        "data-media-info",
        "File information",
        "Match audiobook",
        "data-book-match",
        "option value=\"itunes\"",
        "option value=\"google\"",
        "option value=\"openlibrary\"",
        "option value=\"fantlab\"",
        "image.complete && image.naturalWidth === 0",
        "replaceBrokenCoverImage",
        "media-card-book",
    ] {
        assert!(cards_js.contains(needle), "cards.js is missing {needle}");
    }
    let styles = body_string(
        send(&fixture.app, Method::GET, "/web/styles.css", Body::empty()).await,
    )
    .await;
    assert!(styles.contains(".media-card-book .media-card-cover img { aspect-ratio: 1 / 1; }"));
    assert!(styles.contains(".media-card-ebook .media-card-cover img { aspect-ratio: 2 / 3; }"));
    assert!(styles.contains(".media-cover-placeholder { display: grid;"));

    let info_uri = format!("/web/info?id={item_id}");
    let response = send(&fixture.app, Method::GET, &info_uri, Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 200_000).await.unwrap();
    let info: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(info["Files"].as_array().is_some_and(|files| {
        files.iter().any(|file| {
            file["Path"]
                .as_str()
                .is_some_and(|path| path.ends_with(".m4b"))
        })
    }));
}

#[tokio::test]
async fn video_media_cards_offer_set_cover_image() {
    let fixture = fixture();
    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/library?library=0",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let items = payload["items"].as_array().unwrap();
    let movie_mid = crate::media_store::short_id("1-1");
    let card = items
        .iter()
        .find(|item| item["mediaId"] == movie_mid.as_str())
        .unwrap();
    assert_eq!(card["actions"]["setCover"], true);

    let tv = tv_fixture();
    let response = send(
        &tv.app,
        Method::GET,
        "/api/web/library?library=0",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    assert!(payload["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|item| item["actions"]["setCover"] == true));
}

#[tokio::test]
async fn audiobook_without_cover_fails_fast_for_the_placeholder() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-no-cover");
    let root = fixture.root.join("audiobooks-no-cover");
    std::fs::remove_file(root.join("Author One/Book One/cover.png")).unwrap();
    crate::audiobookshelf::catalog::Catalog::clear_cache();
    let catalog = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);
    let item_id = catalog.libraries[0].items[0].id.clone();

    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/artwork/media/{item_id}/cover"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

    // The client renderer swaps a broken cover for the placeholder as soon
    // as the image fails (no permanent spinner or broken-image icon).
    let cards_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/cards.js", Body::empty()).await,
    )
    .await;
    assert!(cards_js.contains("image.complete && image.naturalWidth === 0"));
    assert!(cards_js.contains("replaceBrokenCoverImage"));
    let (status, payload) = web_json_response(
        &fixture.app,
        "/api/web/library?library=0",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["items"][0]["title"], "Book One");
}

#[tokio::test]
async fn audiobook_library_paginates_with_a_scroll_sentinel() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-pagination");
    let root = fixture.root.join("audiobooks-pagination");
    for index in 0..60 {
        let book_dir = root
            .join(format!("Author {index:02}"))
            .join(format!("Book {index:02}"));
        std::fs::create_dir_all(&book_dir).unwrap();
        std::fs::write(book_dir.join("Chapter.m4b"), b"0123456789abcdef").unwrap();
    }
    crate::audiobookshelf::catalog::Catalog::clear_cache();
    let _ = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);

    let (status, first) = web_json_response(
        &fixture.app,
        "/api/web/library?library=0",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(first["items"].as_array().unwrap().len(), 60);
    assert_eq!(first["nextOffset"], 60);
    assert!(first["items"][0]["kind"] == "audiobook");

    let (status, second) = web_json_response(
        &fixture.app,
        "/api/web/library?library=0&offset=60",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(second["items"].as_array().unwrap().len(), 1);
    assert_eq!(second["nextOffset"], serde_json::Value::Null);

    // The infinite-scroll sentinel and scroll restoration are client-owned:
    // library.js observes the sentinel and reads the nextOffset; app.js
    // restores grid scroll on history navigation.
    let library_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/library.js", Body::empty()).await,
    )
    .await;
    assert!(library_js.contains("new IntersectionObserver"));
    assert!(library_js.contains("library-sentinel"));
    assert!(library_js.contains("nextOffset"));
    let app_js = body_string(
        send(&fixture.app, Method::GET, "/web/app.js", Body::empty()).await,
    )
    .await;
    assert!(app_js.contains("popstate"));
    assert!(app_js.contains("scrollY"));
}

#[tokio::test]
async fn audiobook_grid_answers_preparing_instead_of_waiting_for_a_cold_catalog() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    // Regression: GET /api/web/library?library=<audiobooks> called
    // Catalog::load_async, which waited on the startup catalog build for the
    // whole full-library scan (~24 s+ on a large library). A cold cache must
    // answer a preparing grid immediately and rebuild in the background
    // (@rules.harbinger.interactive_priority).
    let fixture = audiobook_web_fixture("audiobooks-grid-cold-catalog");
    // Rename the library so the warmed cache key no longer matches: the next
    // request sees a genuinely cold catalog. (`clear_cache` only marks the
    // built catalog stale so request paths keep serving it while rebuilding.)
    {
        let mut config = fixture.config.lock().unwrap();
        config.libraries[0].name = "Cold Catalog Audiobooks".to_owned();
    }

    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/library?library=0",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 200_000).await.unwrap()).unwrap();
    assert_eq!(payload["view"], "grid");
    assert_eq!(payload["preparing"], true);
    assert_eq!(payload["library"]["kind"], "audiobooks");
    assert!(payload["items"].as_array().unwrap().is_empty());
    assert!(payload["nextOffset"].is_null());

    // The request scheduled the rebuild; let it land so no build is left in
    // flight for later tests. (Leave the built entry in place rather than
    // clearing the shared catalog cache out from under parallel tests.)
    let _ = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);
}

#[tokio::test]
async fn connection_probe_is_removed() {
    let fixture = fixture();
    // The SPA shell detects connectivity from its data fetches; the
    // lightweight /web/ping probe and its route are gone, so no page polls
    // in the background.
    let ping = send(&fixture.app, Method::GET, "/web/ping", Body::empty()).await;
    assert_eq!(ping.status(), StatusCode::NOT_FOUND);
    let watch = send(
        &fixture.app,
        Method::GET,
        "/?library=0&path=Demo.mkv",
        Body::empty(),
    )
    .await;
    assert_eq!(watch.status(), StatusCode::OK);
    let page = body_string(watch).await;
    assert!(!page.contains("/web/ping"));
    assert!(!page.contains("__mplexConnectionCheckTimer"));
    let shell = send(&fixture.app, Method::GET, "/", Body::empty()).await;
    assert_eq!(shell.status(), StatusCode::OK);
    assert!(!body_string(shell).await.contains("/web/ping"));
}

#[tokio::test]
async fn movie_library_paginates_with_a_scroll_sentinel() {
    let fixture = fixture();
    let media_dir = fixture.root.join("media");
    let items = (0..61)
        .map(|index| {
            let path = media_dir.join(format!("Movie {index:02}.mkv"));
            std::fs::write(&path, b"0123456789abcdef").unwrap();
            Media {
                id: format!("1-{}", index + 1),
                title: format!("Movie {index:02}"),
                path,
                size: 16,
                container: "mkv".to_owned(),
                mime: "video/x-matroska".to_owned(),
                metadata_revision: 0,
                modified_at: 0,
            }
        })
        .collect::<Vec<_>>();
    *fixture.state.media.write().unwrap() = Arc::new(items);

    let first = send(
        &fixture.app,
        Method::GET,
        "/api/web/library?library=0",
        Body::empty(),
    )
    .await;
    assert_eq!(first.status(), StatusCode::OK);
    let first: serde_json::Value =
        serde_json::from_slice(&to_bytes(first.into_body(), 1_000_000).await.unwrap()).unwrap();
    assert_eq!(first["items"].as_array().unwrap().len(), 60);
    assert_eq!(first["nextOffset"], 60);

    let second = send(
        &fixture.app,
        Method::GET,
        "/api/web/library?library=0&offset=60",
        Body::empty(),
    )
    .await;
    assert_eq!(second.status(), StatusCode::OK);
    let second: serde_json::Value =
        serde_json::from_slice(&to_bytes(second.into_body(), 1_000_000).await.unwrap()).unwrap();
    assert_eq!(second["items"].as_array().unwrap().len(), 1);
    assert_eq!(second["nextOffset"], serde_json::Value::Null);
}

#[tokio::test]
async fn tv_library_paginates_with_a_scroll_sentinel() {
    let fixture = fixture();
    fixture.config.lock().unwrap().libraries[0].kind = "tv".to_owned();
    let media_dir = fixture.root.join("media");
    let items = (0..61)
        .map(|index| {
            let path = media_dir.join(format!(
                "Show {index:02}/season.01/Show {index:02} s01e01.mkv"
            ));
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, b"0123456789abcdef").unwrap();
            Media {
                id: format!("1-{}", index + 1),
                title: format!("Show {index:02} s01e01"),
                path,
                size: 16,
                container: "mkv".to_owned(),
                mime: "video/x-matroska".to_owned(),
                metadata_revision: 0,
                modified_at: 0,
            }
        })
        .collect::<Vec<_>>();
    *fixture.state.media.write().unwrap() = Arc::new(items);

    let first = send(
        &fixture.app,
        Method::GET,
        "/api/web/library?library=0",
        Body::empty(),
    )
    .await;
    assert_eq!(first.status(), StatusCode::OK);
    let first: serde_json::Value =
        serde_json::from_slice(&to_bytes(first.into_body(), 1_000_000).await.unwrap()).unwrap();
    let items = first["items"].as_array().unwrap();
    assert_eq!(items.len(), 60);
    assert!(items.iter().all(|item| item["kind"] == "show"));
    assert_eq!(first["nextOffset"], 60);

    let second = send(
        &fixture.app,
        Method::GET,
        "/api/web/library?library=0&offset=60",
        Body::empty(),
    )
    .await;
    assert_eq!(second.status(), StatusCode::OK);
    let second: serde_json::Value =
        serde_json::from_slice(&to_bytes(second.into_body(), 1_000_000).await.unwrap()).unwrap();
    assert_eq!(second["items"].as_array().unwrap().len(), 1);
    assert_eq!(second["nextOffset"], serde_json::Value::Null);
}

#[tokio::test]
async fn web_search_finds_audiobooks_by_author() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-web-search-author");
    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/home?search=Author%20One",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 1_000_000).await.unwrap()).unwrap();
    let results = payload["search"]["results"].as_array().unwrap();
    let book = results
        .iter()
        .find(|item| item["title"] == "Book One")
        .expect("audiobook search finds Book One");
    assert_eq!(book["kind"], "audiobook");

    // The navbar's live search endpoint answers the same JSON cards; the old
    // HTML fragment route is gone.
    let (status, payload) = web_json_response(
        &fixture.app,
        "/api/web/search?query=Author%20One",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["query"], "Author One");
    let results = payload["results"].as_array().unwrap();
    let book = results
        .iter()
        .find(|item| item["title"] == "Book One")
        .expect("JSON search finds Book One");
    assert_eq!(book["kind"], "audiobook");
    assert!(book["href"].as_str().unwrap().starts_with("/?id="));
    let legacy = send(
        &fixture.app,
        Method::GET,
        "/web/search?query=Author%20One",
        Body::empty(),
    )
    .await;
    assert_eq!(legacy.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn web_audiobook_card_shows_series_instead_of_track_count() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture_with_metadata(
        "audiobooks-web-card-series",
        "A harbor town keeps a dangerous secret.",
    );
    let (status, payload) = web_json_response(
        &fixture.app,
        "/api/web/library?library=0",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let card = &payload["items"][0];
    assert_eq!(card["details"], "#2 · Stormbound · Narrated by Iris Quinn");
    assert_eq!(card["kind"], "audiobook");
    assert!(!payload.to_string().contains("Stormbound #2"));
    assert!(!payload.to_string().contains("1 track"));

    // The detail view answers the series as data; the renderer formats it
    // as the "#2 · Stormbound" series link. MID-only: addressed by id.
    let item_id = crate::audiobookshelf::catalog::Catalog::load(&fixture.state)
        .libraries[0]
        .items[0]
        .id
        .clone();
    let (status, payload) = web_audiobook_json(
        &fixture.app,
        &format!("/api/web/audiobook?id={}", crate::media_store::short_id(&item_id)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["audiobook"]["series"], "Stormbound #2");
    // The card identity carries the series label, not a track count.
    assert_eq!(
        payload["item"]["details"],
        "#2 · Stormbound · Narrated by Iris Quinn"
    );
}

#[tokio::test]
async fn web_watch_action_marks_audiobook_with_catalog_item_key() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-web-watch-action");
    let catalog = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);
    let item = &catalog.libraries[0].items[0];

    let watched = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/watch-action")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "id": item.id,
                        "action": "watched",
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(watched.status(), StatusCode::NO_CONTENT);

    let saved = fixture
        .state
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT watched FROM watch_progress WHERE user_id = ?1 AND media_key = ?2",
            rusqlite::params![crate::harbinger::USER_ID, &item.id],
            |row| row.get::<_, bool>(0),
        )
        .unwrap();
    assert!(saved);

    let (status, payload) = web_json_response(
        &fixture.app,
        "/api/web/library?library=0",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let card = payload["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["key"] == crate::media_store::short_id(&item.id))
        .expect("audiobook card");
    assert_eq!(card["watched"], true);
    assert_eq!(card["progress"], 1.0);
    assert_eq!(card["unwatched"], 0);
}

#[tokio::test]
async fn audiobook_unread_and_remove_both_clear_continue_listening() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-web-continue-actions");
    let catalog = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);
    let item = &catalog.libraries[0].items[0];
    let item_id = item.id.clone();

    let response = send_json(
        &fixture.app,
        "/web/progress",
        serde_json::json!({
            "id": item_id,
            "position_ms": 30_000,
            "duration_ms": 100_000,
            "watched": false
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let home = send(&fixture.app, Method::GET, "/api/web/home", Body::empty()).await;
    let home: serde_json::Value =
        serde_json::from_slice(&to_bytes(home.into_body(), 1_000_000).await.unwrap()).unwrap();
    let listening = home["continueListening"].as_array().unwrap();
    assert_eq!(listening.len(), 1);
    assert_eq!(listening[0]["actions"]["removeFromContinue"], true);

    let response = send_json(
        &fixture.app,
        "/web/watch-action",
        serde_json::json!({
            "id": item_id,
            "action": "remove_from_continue",
            "scope": "audiobook"
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let home = send(&fixture.app, Method::GET, "/api/web/home", Body::empty()).await;
    let home: serde_json::Value =
        serde_json::from_slice(&to_bytes(home.into_body(), 1_000_000).await.unwrap()).unwrap();
    assert!(home["continueListening"].as_array().unwrap().is_empty());
    let progress = send(
        &fixture.app,
        Method::GET,
        &format!("/web/progress?id={item_id}"),
        Body::empty(),
    )
    .await;
    let progress: serde_json::Value =
        serde_json::from_slice(&to_bytes(progress.into_body(), 100_000).await.unwrap()).unwrap();
    assert_eq!(progress["positionMs"], 30_000);

    // Resuming unhides the audiobook, then marking it unread resets progress
    // to 0% and removes it from Continue Listening again.
    let response = send_json(
        &fixture.app,
        "/web/progress",
        serde_json::json!({
            "id": item_id,
            "position_ms": 30_000,
            "duration_ms": 100_000,
            "watched": false
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let response = send_json(
        &fixture.app,
        "/web/watch-action",
        serde_json::json!({
            "id": item_id,
            "action": "unwatched",
            "scope": "audiobook"
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let progress = send(
        &fixture.app,
        Method::GET,
        &format!("/web/progress?id={item_id}"),
        Body::empty(),
    )
    .await;
    let progress: serde_json::Value =
        serde_json::from_slice(&to_bytes(progress.into_body(), 100_000).await.unwrap()).unwrap();
    assert_eq!(progress["positionMs"], 0);
    let home = send(&fixture.app, Method::GET, "/api/web/home", Body::empty()).await;
    let home: serde_json::Value =
        serde_json::from_slice(&to_bytes(home.into_body(), 1_000_000).await.unwrap()).unwrap();
    assert!(home["continueListening"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn web_library_book_folder_answers_the_audiobook_json_view() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-web-player");
    // @rules.harbinger.media_artwork_ids — the detail view is id-addressed.
    let item_id = crate::audiobookshelf::catalog::Catalog::load(&fixture.state)
        .libraries[0]
        .items[0]
        .id
        .clone();
    let nav_id = crate::media_store::short_id(&item_id);
    // The audiobook detail view is answered as JSON from /api/web/audiobook
    // (web/views/audiobook.js); the server no longer builds a player page.
    let (status, payload) = web_audiobook_json(
        &fixture.app,
        &format!("/api/web/audiobook?id={nav_id}&library=0"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // The card identity is the shared serializer's.
    assert_eq!(payload["item"]["itemId"], nav_id);
    assert_eq!(payload["item"]["title"], "Book One");
    // The player data: tracks addressed by the item id + track index, never
    // a filesystem path (@rules.harbinger.media_artwork_ids).
    let tracks = payload["audiobook"]["tracks"].as_array().unwrap();
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0]["url"], format!("/web/stream?id={nav_id}&track=1"));
    assert_eq!(tracks[0]["name"], "Chapter 01.m4b");
    assert_eq!(payload["audiobook"]["author"], "Author One");
    assert_eq!(payload["audiobook"]["trackCount"], 1);
    let payload_text = payload.to_string();
    assert!(!payload_text.contains("Chapter%2001"));
    assert!(!payload_text.contains("Author%20One"));

    // MID-only: the legacy `?library=&path=` form no longer resolves —
    // Harbinger is in alpha, so a path link 404s and the item is reached by id.
    let (path_status, _) = web_audiobook_json(
        &fixture.app,
        &format!(
            "/api/web/audiobook?library=0&path={}",
            super::url_encode("Author One/Book One")
        ),
    )
    .await;
    assert_eq!(path_status, StatusCode::NOT_FOUND);

    // The shell is the one static document; its chrome and sidebar rules live
    // in web/index.html and web/styles.css, with the right-pointing chevron.
    let shell = body_string(send(&fixture.app, Method::GET, "/", Body::empty()).await).await;
    assert!(shell.contains("id=\"app\""));
    assert!(shell.contains("src=\"/web/app.js\""));
    let html = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/index.html"));
    let css = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/styles.css"));
    assert!(html.contains("sidebar-mobile-toggle"));
    assert!(html.contains("app-sidebar-panel"));
    assert!(html.contains("id=\"sidebar-settings-chevron\""));
    assert!(html.contains("M9 6l6 6-6 6"));
    assert!(!css.contains("rotate(-90deg)"));
    assert!(css.contains(".sidebar-collapsed .sidebar-brand { font-size: 1.25rem; }"));
    assert!(css.contains(".sidebar-nav { display: flex; flex-wrap: wrap;"));
    assert!(css.contains(".sidebar-chevron { margin-left: auto; color: #7f8ea3; transition: transform .15s ease; }"));
    assert!(css.contains(".sidebar-settings-group[open] > summary .sidebar-chevron { transform: rotate(90deg); }"));
    assert!(css.contains(".sidebar-subnav { display: grid; gap: .15rem;"));
    assert!(css.contains("translateX(102%)"));
    assert!(css.contains("input, select, textarea { font-size: 16px; }"));
    // The audiobook player styles live in the shared stylesheet now (the
    // retired server page carried them inline).
    assert!(css.contains(".audiobook-player-options { display: flex; align-items: center; justify-content: space-between;"));
    assert!(css.contains(".audiobook-stage { position: relative; z-index: 1; display: grid; grid-template-columns: minmax(0, 380px)"));
    assert!(css.contains(".audiobook-transport .audiobook-transport-play { width: 48px;"));
}

#[tokio::test]
async fn web_single_file_audiobook_answers_the_json_view() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-web-single-file");
    let root = fixture.root.join("audiobooks-web-single-file");
    std::fs::write(root.join("Ender's Game.m4b"), b"0123456789abcdef").unwrap();
    crate::audiobookshelf::catalog::Catalog::clear_cache();
    let _ = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);

    let (status, payload) = web_json_response(
        &fixture.app,
        "/api/web/library?library=0",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let item_id = crate::audiobookshelf::catalog::Catalog::load(&fixture.state)
        .libraries[0]
        .items
        .iter()
        .find(|item| item.title.contains("Ender"))
        .expect("Ender's Game is catalogued")
        .id
        .clone();
    let mid = crate::media_store::short_id(&item_id);
    let card = payload["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["title"] == "Ender's Game")
        .expect("Ender's Game card in the library JSON");
    assert_eq!(card["href"], format!("/?id={mid}"));
    let payload_text = payload.to_string();
    assert!(!payload_text.contains(&format!(
        "path={}",
        super::url_encode("Ender's Game.m4b")
    )));

    // The nav id (the one stored in the object directory) addresses the JSON
    // detail view.
    let (status, payload) = web_audiobook_json(
        &fixture.app,
        &format!("/api/web/audiobook?id={mid}"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["item"]["title"], "Ender's Game");
    assert_eq!(
        payload["audiobook"]["tracks"][0]["url"],
        format!("/web/stream?id={mid}&track=1")
    );
    assert!(!payload.to_string().contains("path=Ender"));
}

#[tokio::test]
async fn web_audiobook_detail_advertises_a_sidecar_cover() {
    // A cover that landed in the item's sidecar after the catalog build
    // (embedded-cover extraction shape) must be advertised on the detail
    // page exactly when the artwork route serves it — one cover
    // resolution, not the build-time cover_path alone (@rules.dry,
    // @rules.harbinger.cover_display_state_machine).
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let root = fixture.root.join("audiobooks-sidecar-cover");
    let book_dir = root.join("Author One").join("Book One");
    std::fs::create_dir_all(&book_dir).unwrap();
    std::fs::write(book_dir.join("Chapter 01.m4b"), b"0123456789abcdef").unwrap();
    {
        let mut config = fixture.config.lock().unwrap();
        config.libraries[0].kind = "audiobooks".to_owned();
        config.libraries[0].folders = vec![root];
    }
    crate::audiobookshelf::catalog::Catalog::clear_cache();
    let catalog = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);
    let item = catalog.libraries[0].items[0].clone();
    // Precondition: no cover anywhere at build time — the catalog
    // resolved none, so cover_path stays None through this test.
    assert!(item.cover_path.is_none());
    let mid = crate::media_store::short_id(&item.id);
    // The cover arrives in the sidecar after the build.
    let sidecar = crate::audiobookshelf::catalog::item_sidecar_dir(&fixture.state, 0, &item);
    std::fs::create_dir_all(&sidecar).unwrap();
    std::fs::write(sidecar.join("cover.png"), b"sidecar-cover").unwrap();
    // The detail JSON advertises the full-size cover…
    let (status, payload) =
        web_audiobook_json(&fixture.app, &format!("/api/web/audiobook?id={mid}")).await;
    assert_eq!(status, StatusCode::OK);
    let cover = payload["audiobook"]["cover"]
        .as_str()
        .expect("a sidecar cover must be advertised on the detail page");
    assert!(
        cover.starts_with(&format!("/api/artwork/media/{mid}/cover")),
        "{cover}"
    );
    assert!(cover.contains("full=1"), "{cover}");
    // …and the artwork route serves it: the two agree.
    let artwork = send(
        &fixture.app,
        Method::GET,
        &format!("/api/artwork/media/{mid}/cover"),
        Body::empty(),
    )
    .await;
    assert_eq!(artwork.status(), StatusCode::OK);
}

#[tokio::test]
async fn web_audiobook_detail_omits_the_cover_when_none_exists() {
    // With no cover anywhere the detail JSON stays null — the client keeps
    // its "No cover available" placeholder for genuinely coverless items
    // (@rules.harbinger.cover_display_state_machine: the fallback is only
    // the last resort, never a substitute for a cover that exists).
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let root = fixture.root.join("audiobooks-no-cover");
    let book_dir = root.join("Author One").join("Book One");
    std::fs::create_dir_all(&book_dir).unwrap();
    std::fs::write(book_dir.join("Chapter 01.m4b"), b"0123456789abcdef").unwrap();
    {
        let mut config = fixture.config.lock().unwrap();
        config.libraries[0].kind = "audiobooks".to_owned();
        config.libraries[0].folders = vec![root];
    }
    crate::audiobookshelf::catalog::Catalog::clear_cache();
    let catalog = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);
    let item = catalog.libraries[0].items[0].clone();
    let mid = crate::media_store::short_id(&item.id);
    let (status, payload) =
        web_audiobook_json(&fixture.app, &format!("/api/web/audiobook?id={mid}")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        payload["audiobook"]["cover"].is_null(),
        "a coverless item must not advertise a cover"
    );
    let artwork = send(
        &fixture.app,
        Method::GET,
        &format!("/api/artwork/media/{mid}/cover"),
        Body::empty(),
    )
    .await;
    assert_eq!(artwork.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn web_audiobook_detail_uses_abs_metadata_and_saves_progress() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture_with_metadata(
        "audiobooks-web-metadata-player",
        "A harbor town keeps a dangerous secret.",
    );
    let item_id = crate::audiobookshelf::catalog::Catalog::load(&fixture.state).libraries[0].items
        [0]
    .id
    .clone();
    let nav_id = crate::media_store::short_id(&item_id);
    // @rules.harbinger.media_artwork_ids — the detail view is id-addressed.
    let (status, payload) = web_audiobook_json(
        &fixture.app,
        &format!("/api/web/audiobook?id={nav_id}"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // The stored metadata drives the detail view: title, subtitle, author,
    // narrator, series, publisher, genres, and the description.
    assert_eq!(payload["audiobook"]["title"], "The Silent Harbor");
    assert_eq!(payload["audiobook"]["subtitle"], "A Stormbound Mystery");
    assert_eq!(payload["audiobook"]["author"], "Nora Vale");
    assert_eq!(payload["audiobook"]["narrators"][0], "Iris Quinn");
    assert_eq!(payload["audiobook"]["series"], "Stormbound #2");
    assert!(payload["audiobook"]["genres"]
        .as_array()
        .unwrap()
        .contains(&serde_json::json!("Mystery")));
    let facts = payload["audiobook"]["facts"].as_array().unwrap();
    assert!(facts
        .iter()
        .any(|fact| fact["label"] == "Publisher" && fact["value"] == "Northwind Audio"));
    assert!(payload["audiobook"]["descriptionHtml"]
        .as_str()
        .unwrap()
        .contains("A harbor town keeps a dangerous secret."));
    // The chapters come from the stored metadata, in order.
    let chapters = payload["audiobook"]["chapters"].as_array().unwrap();
    assert_eq!(chapters.len(), 2);
    assert_eq!(chapters[0]["title"], "The Arrival");
    assert_eq!(chapters[0]["start"], 0.0);
    assert_eq!(chapters[0]["end"], 12.5);
    assert_eq!(chapters[1]["title"], "The Lighthouse");
    assert_eq!(chapters[1]["start"], 12.5);
    assert_eq!(chapters[1]["end"], 25.0);
    assert_eq!(payload["audiobook"]["duration"], 25.0);
    assert_eq!(payload["audiobook"]["watched"], false);
    // Tracks are id-addressed: the item's 7-char id plus its track index,
    // never a filesystem path (@rules.harbinger.media_artwork_ids).
    assert_eq!(
        payload["audiobook"]["tracks"][0]["url"],
        format!("/web/stream?id={nav_id}&track=1")
    );

    let update = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/progress")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "id": item_id,
                        "position_ms": 12500,
                        "duration_ms": 25000,
                        "watched": false,
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(update.status(), StatusCode::NO_CONTENT);

    let saved = fixture
        .state
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT position_ms, duration_ms, watched FROM watch_progress WHERE user_id = ?1 AND media_key = ?2",
            rusqlite::params![crate::harbinger::USER_ID, &item_id],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, Option<i64>>(1)?,
                    row.get::<_, bool>(2)?,
                ))
            },
        )
        .unwrap();
    assert_eq!(saved, (12500, Some(25000), false));

    let progress_response = send(
        &fixture.app,
        Method::GET,
        &format!("/web/progress?id={item_id}"),
        Body::empty(),
    )
    .await;
    assert_eq!(progress_response.status(), StatusCode::OK);
    let progress: serde_json::Value = serde_json::from_slice(
        &to_bytes(progress_response.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(progress["positionMs"], 12500);
    assert_eq!(progress["durationMs"], 25000);

    // Reopening the item resumes at the saved position: the detail view's
    // `position` is the saved seconds.
    let (_, resumed) = web_audiobook_json(
        &fixture.app,
        &format!("/api/web/audiobook?id={nav_id}"),
    )
    .await;
    assert_eq!(resumed["audiobook"]["position"], 12.5);

    // The player script keeps the progress-flush behavior: it saves on a
    // throttle, flushes on pagehide, and uses a keepalive request so a
    // closing tab still reports the last position.
    let module = body_string(
        send(
            &fixture.app,
            Method::GET,
            "/web/views/audiobook.js",
            Body::empty(),
        )
        .await,
    )
    .await;
    assert!(module.contains(r#"window.addEventListener("pagehide""#));
    assert!(module.contains("keepalive: true"));
    assert!(module.contains("if (hasStarted && !pageClosing) save(false)"));
}

#[tokio::test]
async fn web_audiobook_detail_shows_provider_match_indicator() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-web-match-indicator");
    let book_dir = fixture
        .root
        .join("audiobooks-web-match-indicator")
        .join("Author One")
        .join("Book One");
    std::fs::write(
        book_dir.join("metadata.json"),
        serde_json::json!({
            "title": "The Silent Harbor",
            "authors": ["Nora Vale"],
            "matchProvider": "audible",
            "matchProviderId": "B002V0QK4C",
            "matchManual": true,
            "coverKept": true
        })
        .to_string(),
    )
    .unwrap();
    crate::audiobookshelf::catalog::Catalog::clear_cache();
    let item_id = crate::audiobookshelf::catalog::Catalog::load(&fixture.state)
        .libraries[0]
        .items[0]
        .id
        .clone();

    let (status, payload) = web_audiobook_json(
        &fixture.app,
        &format!("/api/web/audiobook?id={}", crate::media_store::short_id(&item_id)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // The matched badge carries the provider, the matched title, and the
    // manual/automatic and cover-kept facts.
    let matched = &payload["audiobook"]["match"];
    assert_eq!(matched["providerName"], "Audible");
    assert_eq!(matched["providerId"], "B002V0QK4C");
    assert_eq!(
        matched["entryUrl"],
        "https://www.audible.com/pd/B002V0QK4C"
    );
    assert_eq!(matched["matchedTitle"], "The Silent Harbor");
    assert_eq!(matched["mode"], "Manual match");
    assert_eq!(matched["cover"], "Kept current cover");
}

#[tokio::test]
async fn web_audiobook_detail_hides_match_indicator_without_provider() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-web-no-match-indicator");
    let item_id = crate::audiobookshelf::catalog::Catalog::load(&fixture.state)
        .libraries[0]
        .items[0]
        .id
        .clone();
    let (status, payload) = web_audiobook_json(
        &fixture.app,
        &format!("/api/web/audiobook?id={}", crate::media_store::short_id(&item_id)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(payload["audiobook"]["match"].is_null());
}

#[tokio::test]
async fn web_audiobook_description_renders_sanitized_html() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let description = r#"<p><strong>Safe</strong> harbor <em>secret</em>.</p><ul><li>One</li><li>Two</li></ul><script>alert('xss')</script><a href="javascript:alert(1)" onclick="alert(2)">bad link</a><a href="https://example.com" title="safe">good link</a><img src="https://example.com/cover.png"><div onclick="alert(3)">Trick <span>text</span></div><p>unclosed"#;
    let fixture =
        audiobook_web_fixture_with_metadata("audiobooks-web-html-description", description);
    let item_id = crate::audiobookshelf::catalog::Catalog::load(&fixture.state)
        .libraries[0]
        .items[0]
        .id
        .clone();
    let (status, payload) = web_audiobook_json(
        &fixture.app,
        &format!("/api/web/audiobook?id={}", crate::media_store::short_id(&item_id)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // The sanitized description is a documented HTML field: the safe markup
    // survives, the active content is stripped.
    let sanitized = payload["audiobook"]["descriptionHtml"]
        .as_str()
        .expect("description is rendered");
    assert!(sanitized.contains("<p><strong>Safe</strong> harbor <em>secret</em>.</p>"));
    assert!(sanitized.contains("<ul><li>One</li><li>Two</li></ul>"));
    assert!(sanitized.contains("good link"));
    assert!(sanitized.contains("href=\"https://example.com\""));
    assert!(sanitized.contains("rel=\"noopener noreferrer\""));
    assert!(sanitized.contains("Trick <span>text</span>"));
    assert!(sanitized.contains("unclosed</p>"));
    assert!(!sanitized.contains("<script"));
    assert!(!sanitized.contains("alert("));
    assert!(!sanitized.contains("javascript:"));
    assert!(!sanitized.contains("onclick="));
    assert!(!sanitized.contains("<img"));
}

#[tokio::test]
async fn web_audiobook_unknown_or_non_audiobook_id_is_not_found() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let audiobook_fixture = audiobook_web_fixture("audiobooks-web-unknown-id");
    // An unknown id answers a JSON 404 (the client router then falls through
    // to the other item views and the not-found view).
    let (status, _) = web_audiobook_json(
        &audiobook_fixture.app,
        "/api/web/audiobook?id=zzzzzzz",
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // An id that resolves to a different media kind (the default fixture's
    // movie) is not an audiobook: 404 as well. The audiobook catalog for
    // that config starts cold, so this also exercises the warming retry.
    let movie_fixture = fixture();
    let (status, _) = web_audiobook_json(
        &movie_fixture.app,
        &format!(
            "/api/web/audiobook?id={}",
            crate::media_store::short_id("1-1")
        ),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn web_audiobook_bookmarks_persist_through_the_shared_storage() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-web-bookmarks");
    let item_id = crate::audiobookshelf::catalog::Catalog::load(&fixture.state)
        .libraries[0]
        .items[0]
        .id
        .clone();
    let nav_id = crate::media_store::short_id(&item_id);

    // A fresh audiobook has no bookmarks.
    let (_, payload) = web_audiobook_json(
        &fixture.app,
        &format!("/api/web/audiobook?id={nav_id}"),
    )
    .await;
    assert_eq!(payload["audiobook"]["bookmarks"].as_array().unwrap().len(), 0);

    // Saving a bookmark persists it, and the detail view reports it.
    let save = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/web/audiobook-bookmark")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "id": nav_id,
                        "time": 12.5,
                        "title": "The Arrival",
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(save.status(), StatusCode::OK);
    let saved: serde_json::Value = response_json(save).await;
    assert_eq!(saved["time"], 12.5);
    assert_eq!(saved["title"], "The Arrival");

    let (_, payload) = web_audiobook_json(
        &fixture.app,
        &format!("/api/web/audiobook?id={nav_id}"),
    )
    .await;
    let bookmarks = payload["audiobook"]["bookmarks"].as_array().unwrap();
    assert_eq!(bookmarks.len(), 1);
    assert_eq!(bookmarks[0]["time"], 12.5);
    assert_eq!(bookmarks[0]["title"], "The Arrival");

    // Deleting it removes it from the shared storage.
    let delete = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/web/audiobook-bookmark/delete")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({ "id": nav_id, "time": 12.5, "title": "" }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(delete.status(), StatusCode::NO_CONTENT);

    let (_, payload) = web_audiobook_json(
        &fixture.app,
        &format!("/api/web/audiobook?id={nav_id}"),
    )
    .await;
    assert_eq!(payload["audiobook"]["bookmarks"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn web_stream_serves_audio_with_range_requests() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-web-stream");
    let item_id = crate::audiobookshelf::catalog::Catalog::load(&fixture.state).libraries[0].items
        [0]
    .id
        .clone();
    // The player streams by item id and track index, not by path
    // (@rules.harbinger.media_artwork_ids).
    let uri = format!(
        "/web/stream?id={}&track=1",
        crate::media_store::short_id(&item_id)
    );
    let response = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(uri)
                .header(header::RANGE, "bytes=2-5")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "audio/mp4");
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(&bytes[..], b"2345");
}

#[tokio::test]
async fn web_stream_id_rejects_unknown_items_and_tracks() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-web-stream-missing");
    let item_id = crate::audiobookshelf::catalog::Catalog::load(&fixture.state).libraries[0].items
        [0]
    .id
        .clone();
    let unknown_item = send(
        &fixture.app,
        Method::GET,
        "/web/stream?id=ZZZZZZZ&track=1",
        Body::empty(),
    )
    .await;
    assert_eq!(unknown_item.status(), StatusCode::NOT_FOUND);
    let unknown_track = send(
        &fixture.app,
        Method::GET,
        &format!(
            "/web/stream?id={}&track=99",
            crate::media_store::short_id(&item_id)
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(unknown_track.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn web_player_endpoints_require_an_item_id() {
    let fixture = fixture();
    let nav = demo_nav();
    // Player endpoints address the item by id; a path-only request is not a
    // valid item address (@rules.harbinger.media_artwork_ids).
    for uri in [
        "/web/progress?path=Demo.mkv",
        "/web/subtitle?library=0&path=Demo.mkv&stream=1",
        "/web/subtitle-selection?path=Demo.mkv",
        "/web/subtitle-selection/socket?path=Demo.mkv",
    ] {
        let response = send(&fixture.app, Method::GET, uri, Body::empty()).await;
        assert!(
            matches!(
                response.status(),
                StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY
            ),
            "{uri} answered {}",
            response.status()
        );
    }
    let unknown = send(
        &fixture.app,
        Method::GET,
        "/web/progress?id=ZZZZZZZ",
        Body::empty(),
    )
    .await;
    assert_eq!(unknown.status(), StatusCode::NOT_FOUND);
    let ok = send(
        &fixture.app,
        Method::GET,
        &format!("/web/progress?id={nav}"),
        Body::empty(),
    )
    .await;
    assert_eq!(ok.status(), StatusCode::OK);
}

#[tokio::test]
async fn web_artwork_serves_local_audiobook_cover() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-web-cover");
    let catalog = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);
    let item = catalog.libraries[0].items[0].clone();
    let item_id = item.id.clone();
    let sidecar = crate::audiobookshelf::catalog::item_sidecar_dir(&fixture.state, 0, &item);

    // No thumbnail yet: the full cover is served and the cache is kept short
    // so a versioned URL is never pinned while the AVIF is still generating
    // (@rules.harbinger.grid_artwork_small_avif — a pinned full cover would
    // outlive the thumbnail and keep showing the original size).
    let plain = send(
        &fixture.app,
        Method::GET,
        &format!("/api/artwork/media/{item_id}/cover"),
        Body::empty(),
    )
    .await;
    assert_eq!(plain.status(), StatusCode::OK);
    assert_eq!(plain.headers()[header::CONTENT_TYPE], "image/png");
    assert_eq!(
        plain.headers()[header::CACHE_CONTROL],
        "private, max-age=300"
    );
    let bytes = to_bytes(plain.into_body(), usize::MAX).await.unwrap();
    assert_eq!(&bytes[..], b"cover-bytes");

    // Once the thumbnail exists in the managed sidecar, the versioned URL
    // serves the small AVIF with the long immutable cache; the plain URL keeps
    // the short revalidation cache.
    std::fs::create_dir_all(sidecar.join("thumbnail")).unwrap();
    let avif = [0xFFu8, 0xD8, 0xFF, 0xE0, b'A', b'V', b'I', b'F'];
    std::fs::write(sidecar.join("thumbnail").join("cover.avif"), avif).unwrap();

    let versioned = send(
        &fixture.app,
        Method::GET,
        &format!("/api/artwork/media/{item_id}/cover?v=123"),
        Body::empty(),
    )
    .await;
    assert_eq!(versioned.status(), StatusCode::OK);
    assert_eq!(versioned.headers()[header::CONTENT_TYPE], "image/avif");
    assert_eq!(
        versioned.headers()[header::CACHE_CONTROL],
        "private, max-age=31536000, immutable"
    );
    let bytes = to_bytes(versioned.into_body(), usize::MAX).await.unwrap();
    assert_eq!(bytes.to_vec(), avif.to_vec());
}

#[tokio::test]
async fn web_artwork_serves_stored_sidecar_cover_before_catalog_rebuild() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let root = fixture.root.join("audiobooks-web-sidecar-cover");
    let book_dir = root.join("Author One").join("Book One");
    std::fs::create_dir_all(&book_dir).unwrap();
    std::fs::write(book_dir.join("Chapter 01.m4b"), b"0123456789abcdef").unwrap();
    {
        let mut config = fixture.config.lock().unwrap();
        config.libraries[0].name = "Audiobooks".to_owned();
        config.libraries[0].kind = "audiobooks".to_owned();
        config.libraries[0].folders = vec![root];
    }
    crate::audiobookshelf::catalog::Catalog::clear_cache();
    let catalog = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);
    assert_eq!(catalog.libraries.len(), 1);
    // No cover anywhere yet, so the cached item has no cover_path.
    assert!(catalog.libraries[0].items[0].cover_path.is_none());
    let item_id = catalog.libraries[0].items[0].id.clone();

    // A background embedded-cover extraction wrote the cover to the item
    // sidecar after the catalog was cached. The cached catalog is still the
    // one the artwork endpoint sees, so it must find the stored cover on
    // disk instead of 404ing until the next catalog rebuild.
    let sidecar = book_dir.join(".hbgr");
    std::fs::create_dir_all(&sidecar).unwrap();
    std::fs::write(sidecar.join("cover.jpg"), b"extracted-cover").unwrap();

    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/artwork/media/{item_id}/cover"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "image/jpeg");
    assert_eq!(
        &to_bytes(response.into_body(), usize::MAX).await.unwrap()[..],
        b"extracted-cover"
    );
}

#[tokio::test]
async fn web_audiobook_cover_upload_replaces_the_card_cover() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-web-cover-upload");
    let item_id = crate::audiobookshelf::catalog::Catalog::load(&fixture.state)
        .libraries[0]
        .items[0]
        .id
        .clone();
    let upload = b"\xFF\xD8\xFF\xE0uploaded-cover".to_vec();
    let response = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/web/audiobook-cover?id={item_id}"))
                .header(header::CONTENT_TYPE, "image/jpeg")
                .body(Body::from(upload.clone()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let book_dir = fixture
        .root
        .join("audiobooks-web-cover-upload")
        .join("Author One")
        .join("Book One");
    assert_eq!(
        std::fs::read(book_dir.join(".hbgr/cover.jpg")).unwrap(),
        upload
    );
    let metadata: serde_json::Value =
        serde_json::from_slice(&std::fs::read(book_dir.join(".hbgr/metadata.json")).unwrap())
            .unwrap();
    assert_eq!(metadata["cover"], "cover.jpg");

    // The cover upload invalidates the catalog and it rebuilds in the
    // background (@rules.harbinger.interactive_priority) — poll the artwork
    // route until the fresh cover is served.
    let cover_uri = format!("/api/artwork/media/{item_id}/cover");
    let mut response = send(&fixture.app, Method::GET, &cover_uri, Body::empty()).await;
    for _ in 0..400 {
        if response
            .headers()
            .get(header::CONTENT_TYPE)
            .is_some_and(|value| value.as_bytes() == b"image/jpeg")
        {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        response = send(&fixture.app, Method::GET, &cover_uri, Body::empty()).await;
    }
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "image/jpeg");
    assert_eq!(
        &to_bytes(response.into_body(), usize::MAX).await.unwrap()[..],
        upload
    );

    let response = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/web/audiobook-cover?id={item_id}"))
                .header(header::CONTENT_TYPE, "text/plain")
                .body(Body::from("not an image"))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
}

#[tokio::test]
async fn web_audiobook_cover_options_and_select_folder_image() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-web-cover-options");
    let book_dir = fixture
        .root
        .join("audiobooks-web-cover-options")
        .join("Author One")
        .join("Book One");
    std::fs::write(book_dir.join("cover.png"), b"\x89PNG\r\n\x1a\ncover-bytes").unwrap();
    let item_id = crate::audiobookshelf::catalog::Catalog::load(&fixture.state)
        .libraries[0]
        .items[0]
        .id
        .clone();
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/web/audiobook-cover/options?id={item_id}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let options: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert!(options["folder"]
        .as_array()
        .unwrap()
        .iter()
        .any(|choice| { choice["file"] == "cover.png" }));

    let response = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/audiobook-cover/select")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "id": item_id,
                        "source": "folder",
                        "file": "cover.png"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        std::fs::read(book_dir.join(".hbgr/cover.png")).unwrap(),
        b"\x89PNG\r\n\x1a\ncover-bytes"
    );
    let metadata: serde_json::Value =
        serde_json::from_slice(&std::fs::read(book_dir.join(".hbgr/metadata.json")).unwrap())
            .unwrap();
    assert_eq!(metadata["cover"], "cover.png");
}

#[tokio::test]
async fn web_book_match_rejects_invalid_asin() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-web-book-match");
    let response = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/book-match/select")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "library": 0,
                        "path": "Author One/Book One",
                        "provider": "audible",
                        "id": "not-an-asin"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn web_audiobook_cover_upload_respects_config_storage_mode() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-web-cover-config");
    fixture.config.lock().unwrap().metadata_storage = "config".to_owned();
    let item_id = crate::audiobookshelf::catalog::Catalog::load(&fixture.state)
        .libraries[0]
        .items[0]
        .id
        .clone();
    let upload = b"\x89PNG\r\n\x1a\nuploaded-cover".to_vec();
    let response = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/web/audiobook-cover?id={item_id}"))
                .header(header::CONTENT_TYPE, "image/png")
                .body(Body::from(upload.clone()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let book_dir = fixture
        .root
        .join("audiobooks-web-cover-config")
        .join("Author One")
        .join("Book One");
    assert!(!book_dir.join(".hbgr").exists());
    let config_covers = std::fs::read_dir(fixture.root.join("config/data"))
        .unwrap()
        .flatten()
        .flat_map(|shard| {
            std::fs::read_dir(shard.path())
                .ok()
                .into_iter()
                .flatten()
                .filter_map(Result::ok)
        })
        .map(|entry| entry.path().join("cover.png"))
        .filter(|path| path.is_file())
        .collect::<Vec<_>>();
    assert_eq!(config_covers.len(), 1);
    assert_eq!(std::fs::read(&config_covers[0]).unwrap(), upload);
    let metadata: serde_json::Value = serde_json::from_slice(
        &std::fs::read(config_covers[0].parent().unwrap().join("metadata.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(metadata["cover"], "cover.png");
}

#[test]
fn tv_episode_info_accepts_trailing_episode_number_without_filename_marker() {
    let root = PathBuf::from("/media/tv/Rurouni Kenshin");
    let media = root.join("Rurouni_Kenshin_16.mp4");
    let info = super::tv_episode_info(&root, &media).unwrap();
    assert_eq!(info.season, 1);
    assert_eq!(info.episode, 16);
    assert_eq!(super::tv_show_title(&root, &media), "Rurouni Kenshin");
    assert!(super::tv_episode_marker("Rurouni_Kenshin_16").is_some());
    assert!(super::tv_episode_display_name("Rurouni_Kenshin_16.mp4").contains("Episode 16"));

    assert!(super::tv_episode_info(&root, &root.join("Movie (2020).mkv")).is_none());
    assert!(super::tv_episode_info(&root, &root.join("Show.1080p.mkv")).is_none());
}

#[test]
fn tmdb_episode_requests_skip_numbers_outside_known_season_range() {
    use crate::harbinger::metadata_records::{EpisodeFact, ShowRecord};
    let mut record = ShowRecord::new("abc1234".to_owned(), "Example Show".to_owned());
    record.ensure_season(1).episode_count = 47;
    let outside = EpisodeFact {
        season: 1,
        number: 96,
        ..EpisodeFact::default()
    };
    let inside = EpisodeFact {
        season: 1,
        number: 16,
        ..EpisodeFact::default()
    };
    assert!(!super::tv_episode_request_needed(&record, 1, 96, &outside, true));
    assert!(super::tv_episode_request_needed(&record, 1, 16, &inside, false));
}

#[test]
fn tmdb_404_cache_prevents_repeated_requests_until_forced() {
    use crate::harbinger::metadata_records::{EpisodeFact, ShowRecord};
    let record = ShowRecord::new("abc1234".to_owned(), "Example Show".to_owned());
    let not_found = EpisodeFact {
        fetched: true,
        not_found: true,
        ..EpisodeFact::default()
    };
    assert!(!super::tv_episode_request_needed(
        &record, 1, 96, &not_found, false
    ));
    assert!(super::tv_episode_request_needed(
        &record, 1, 96, &not_found, true
    ));
    // A fetched episode never re-requests details — a missing still is
    // downloaded straight from the stored still path.
    let fetched = EpisodeFact {
        fetched: true,
        still_path: Some("/still.jpg".to_owned()),
        ..EpisodeFact::default()
    };
    assert!(!super::tv_episode_request_needed(&record, 1, 16, &fetched, false));
    assert!(super::tv_episode_request_needed(&record, 1, 16, &fetched, true));
}

#[tokio::test]
async fn marker_grouping_uses_the_same_episode_resolver_as_the_library() {
    let fixture = tv_fixture();
    let root = fixture.root.join("media");
    let show_directory = root.join("Example Show");
    let files = [
        (show_directory.join("Example.Show_1.mkv"), "tv-1", 1),
        (show_directory.join("Example.Show_2.mkv"), "tv-2", 2),
    ];
    for (path, _, _) in &files {
        std::fs::write(path, b"0123456789abcdef").unwrap();
    }
    {
        let inventory = files
            .iter()
            .map(|(path, id, episode)| Media {
                id: (*id).to_owned(),
                title: format!("Episode {episode}"),
                path: path.clone(),
                size: 16,
                container: "mkv".to_owned(),
                mime: "video/x-matroska".to_owned(),
                metadata_revision: 0,
                modified_at: 0,
            })
            .collect::<Vec<_>>();
        *fixture.state.media.write().unwrap() = Arc::new(inventory);
    }
    let library = fixture.config.lock().unwrap().libraries[0].clone();

    let groups = super::season_episode_candidates_by_number(
        &fixture.state,
        &library,
        &root,
        "Example Show",
        1,
    );
    assert_eq!(groups.keys().copied().collect::<Vec<_>>(), vec![1, 2]);
}

#[tokio::test]
async fn new_tv_episode_inherits_the_show_record_match() {
    let fixture = tv_fixture();
    fixture.config.lock().unwrap().metadata_storage = "config".to_owned();
    {
        let mut inventory = fixture.state.media.write().unwrap();
        let mut media = inventory.as_ref().clone();
        for (index, item) in media.iter_mut().enumerate() {
            item.id = format!("1-{}", index + 1);
        }
        *inventory = Arc::new(media);
    }
    super::scan_library_inventory(&fixture.state, 0, true, false, false)
        .await
        .unwrap();

    let initial = super::media_snapshot(&fixture.state);
    let first_episode = initial
        .iter()
        .find(|media| media.path.ends_with("Example.Show.S01E01.Pilot.mkv"))
        .unwrap();
    // The show match lives in the show record — the single source of truth.
    let root = fixture.root.join("media");
    let show_directory = root.join("Example Show");
    let mut record = super::metadata_records::ShowRecord::new(
        super::metadata_records::show_id_for(1, std::path::Path::new("Example Show")),
        "Example Show".to_owned(),
    );
    record.tmdb_id = Some(4242);
    record.overview = "Matched show".to_owned();
    super::metadata_records::write_show_record(
        &fixture.state,
        1,
        &root,
        &show_directory,
        &record,
    )
    .unwrap();
    let _ = first_episode;

    let new_path = fixture
        .root
        .join("media/Example Show/Season 01/Example.Show.S01E03.Added.mkv");
    std::fs::write(&new_path, b"new episode").unwrap();
    super::scan_library_inventory(&fixture.state, 0, true, false, false)
        .await
        .unwrap();

    // The reused record picks the new file up as a canonical fact, and the
    // section metadata serves it with the show match and its own episode
    // numbering.
    let new_episode = super::media_snapshot(&fixture.state)
        .iter()
        .find(|media| media.path == new_path)
        .unwrap()
        .clone();
    let record = super::metadata_records::read_show_record(
        &fixture.state,
        1,
        &root,
        &show_directory,
    )
    .expect("the show record survives the scan");
    assert_eq!(record.tmdb_id, Some(4242));
    let fact = record
        .episode(1, 3)
        .expect("the new episode has a canonical fact");
    assert_eq!(fact.title.as_deref(), Some("Added"));
    assert!(fact.files.contains(&new_episode.id));

    let section_metadata = super::plex_section_metadata(&fixture.state, 1);
    let item = section_metadata
        .get(&new_episode.id)
        .expect("the new episode is served");
    assert_eq!(item["id"], 4242);
    assert_eq!(item["name"], "Example Show");
    assert_eq!(item["mplex_season"], 1);
    assert_eq!(item["mplex_episode"], 3);
    assert_eq!(item["mplex_episode_title"], "Added");
}

#[tokio::test]
async fn deleted_show_record_is_re_matched_by_a_routine_scan() {
    let _guard = provider_mock_context().await;
    let fixture = tv_fixture();
    fixture
        .config
        .lock()
        .unwrap()
        .tmdb_bearer_token = Some("mock-tmdb-token".to_owned());
    let server = wiremock::MockServer::start().await;
    // No poster/backdrop paths: the artwork steps stay local, keeping the
    // test hermetic.
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/3/search/tv"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "results": [{
                "id": 777,
                "name": "Example Show",
                "first_air_date": "2020-01-01",
                "overview": "A mocked show.",
                "poster_path": null
            }]
        })))
        .mount(&server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/3/tv/777"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": 777,
            "name": "Example Show",
            "overview": "A mocked show.",
            "genres": [{"id": 18, "name": "Drama"}],
            "first_air_date": "2020-01-01",
            "poster_path": null,
            "backdrop_path": null
        })))
        .mount(&server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/3/tv/777/season/1"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "overview": "Season summary",
            "air_date": "2020-01-01",
            "episode_count": 2,
            "poster_path": null,
            "episodes": [
                {"episode_number": 1, "name": "Pilot", "overview": null, "air_date": "2020-01-02", "runtime": 42, "still_path": null},
                {"episode_number": 2, "name": "Next", "overview": null, "air_date": "2020-01-09", "runtime": 41, "still_path": null}
            ]
        })))
        .mount(&server)
        .await;
    crate::net::set_test_url_override("https://api.themoviedb.org", &server.uri());
    crate::net::set_test_url_override("https://image.tmdb.org", &server.uri());

    // A manual (non-assets-only) scan matches the show: the record lands and
    // the recovery ledger remembers the match.
    super::scan_library_inventory(&fixture.state, 0, true, false, false)
        .await
        .unwrap();
    let root = fixture.root.join("media");
    let show_directory = root.join("Example Show");
    let record = super::metadata_records::read_show_record(&fixture.state, 1, &root, &show_directory)
        .expect("the first scan matches the show");
    assert_eq!(record.tmdb_id, Some(777));
    assert!(super::tv_show_matched_keys(&fixture.state, 1).contains("Example Show"));

    // The user deletes the record folder: the show must not vanish forever.
    std::fs::remove_dir_all(show_directory.join(".hbgr")).unwrap();
    assert!(super::metadata_records::read_show_record(
        &fixture.state,
        1,
        &root,
        &show_directory
    )
    .is_none());

    // A routine scan finds nothing new (assets-only), yet re-matches the
    // ledgered show and restores the same deterministic id.
    super::scan_library_inventory(&fixture.state, 0, false, false, false)
        .await
        .unwrap();
    let restored = super::metadata_records::read_show_record(
        &fixture.state,
        1,
        &root,
        &show_directory,
    )
    .expect("a routine scan recovers the deleted show record");
    assert_eq!(
        restored.show_id,
        super::metadata_records::show_id_for(1, std::path::Path::new("Example Show"))
    );
    assert_eq!(restored.tmdb_id, Some(777));
}

#[tokio::test]
async fn show_page_visit_recovers_a_deleted_show_record() {
    let _guard = provider_mock_context().await;
    let fixture = tv_fixture();
    fixture
        .config
        .lock()
        .unwrap()
        .tmdb_bearer_token = Some("mock-tmdb-token".to_owned());
    let server = wiremock::MockServer::start().await;
    // The same hermetic mocks as the routine-scan recovery test: search,
    // details, and the season call. No artwork paths: the artwork steps stay
    // local.
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/3/search/tv"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "results": [{
                "id": 777,
                "name": "Example Show",
                "first_air_date": "2020-01-01",
                "overview": "A mocked show.",
                "poster_path": null
            }]
        })))
        .mount(&server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/3/tv/777"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": 777,
            "name": "Example Show",
            "overview": "A mocked show.",
            "genres": [{"id": 18, "name": "Drama"}],
            "first_air_date": "2020-01-01",
            "poster_path": null,
            "backdrop_path": null
        })))
        .mount(&server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/3/tv/777/season/1"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "overview": "Season summary",
            "air_date": "2020-01-01",
            "episode_count": 2,
            "poster_path": null,
            "episodes": [
                {"episode_number": 1, "name": "Pilot", "overview": null, "air_date": "2020-01-02", "runtime": 42, "still_path": null},
                {"episode_number": 2, "name": "Next", "overview": null, "air_date": "2020-01-09", "runtime": 41, "still_path": null}
            ]
        })))
        .mount(&server)
        .await;
    crate::net::set_test_url_override("https://api.themoviedb.org", &server.uri());
    crate::net::set_test_url_override("https://image.tmdb.org", &server.uri());

    // The show has no record: the page answers immediately with the fallback
    // data instead of waiting on TMDB.
    let show_id = super::metadata_records::show_id_for(1, std::path::Path::new("Example Show"));
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/show?id={show_id}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);

    // The visit scheduled a background re-match that restores the record with
    // the same deterministic id.
    let root = fixture.root.join("media");
    let show_directory = root.join("Example Show");
    let mut restored = None;
    for _ in 0..200 {
        restored = super::metadata_records::read_show_record(
            &fixture.state,
            1,
            &root,
            &show_directory,
        );
        if restored.is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    let restored = restored.expect("the show page visit recovers the show record");
    assert_eq!(restored.show_id, show_id);
    assert_eq!(restored.tmdb_id, Some(777));
}

#[tokio::test]
async fn show_page_recovery_is_coalesced_and_bounded() {
    let _guard = provider_mock_context().await;
    let fixture = tv_fixture();
    fixture
        .config
        .lock()
        .unwrap()
        .tmdb_bearer_token = Some("mock-tmdb-token".to_owned());
    let server = wiremock::MockServer::start().await;
    // No mocks: TMDB search answers 404, so every scheduled match fails fast.
    crate::net::set_test_url_override("https://api.themoviedb.org", &server.uri());
    let show_folder = std::path::Path::new("Example Show");
    let show_id = "guard-test-show";

    // Coalescing: a show with a match in flight is not scheduled twice.
    super::show_page_rematch_in_flight()
        .lock()
        .unwrap()
        .insert(show_id.to_owned());
    assert!(!super::schedule_tv_show_recovery(
        &fixture.state,
        0,
        show_id,
        show_folder
    ));
    super::show_page_rematch_in_flight()
        .lock()
        .unwrap()
        .remove(show_id);

    // Budget: a show that spent its attempts is not scheduled again.
    super::show_page_rematch_attempts()
        .lock()
        .unwrap()
        .insert(show_id.to_owned(), super::SHOW_PAGE_REMATCH_MAX_ATTEMPTS);
    assert!(!super::schedule_tv_show_recovery(
        &fixture.state,
        0,
        show_id,
        show_folder
    ));
    super::show_page_rematch_attempts()
        .lock()
        .unwrap()
        .remove(show_id);

    // No token: the page never schedules recovery work at all.
    fixture.config.lock().unwrap().tmdb_bearer_token = None;
    assert!(!super::schedule_tv_show_recovery(
        &fixture.state,
        0,
        show_id,
        show_folder
    ));
    fixture.config.lock().unwrap().tmdb_bearer_token = Some("mock-tmdb-token".to_owned());

    // Live wiring: each scheduled attempt runs to completion and releases the
    // in-flight entry, and the budget stops further visits.
    let wait_idle = || async {
        for _ in 0..200 {
            if !super::show_page_rematch_in_flight()
                .lock()
                .unwrap()
                .contains(show_id)
            {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        panic!("the recovery task never finished");
    };
    assert!(super::schedule_tv_show_recovery(
        &fixture.state,
        0,
        show_id,
        show_folder
    ));
    wait_idle().await;
    assert!(super::schedule_tv_show_recovery(
        &fixture.state,
        0,
        show_id,
        show_folder
    ));
    wait_idle().await;
    assert!(
        !super::schedule_tv_show_recovery(&fixture.state, 0, show_id, show_folder),
        "the per-show attempt budget bounds recovery"
    );
}

#[tokio::test]
async fn web_and_plex_clients_share_playback_progress() {
    let fixture = fixture();
    let saved = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/progress")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    format!(r#"{{"id":"{}","position_ms":2500,"duration_ms":10000,"watched":false}}"#, demo_nav()),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(saved.status(), StatusCode::NO_CONTENT);

    let metadata = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1",
        Body::empty(),
    )
    .await;
    let metadata: serde_json::Value =
        serde_json::from_slice(&to_bytes(metadata.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(
        metadata["MediaContainer"]["Metadata"][0]["viewOffset"],
        2500
    );

    let timeline = send(
        &fixture.app,
        Method::GET,
        "/:/timeline?ratingKey=1-1&time=4000&duration=10000&state=playing",
        Body::empty(),
    )
    .await;
    assert_eq!(timeline.status(), StatusCode::OK);
    assert_eq!(
        fixture
            .state
            .plex_playback_states
            .lock()
            .unwrap()
            .get("unknown:1-1")
            .map(String::as_str),
        Some("playing")
    );
    let scrobble_timeline = send(
        &fixture.app,
        Method::GET,
        "/:/timeline?ratingKey=1-1&time=9000&duration=10000&state=playing",
        Body::empty(),
    )
    .await;
    assert_eq!(scrobble_timeline.status(), StatusCode::OK);
    assert!(fixture
        .state
        .plex_scrobbled_sessions
        .lock()
        .unwrap()
        .contains("unknown:1-1"));
    let duplicate_scrobble_timeline = send(
        &fixture.app,
        Method::GET,
        "/:/timeline?ratingKey=1-1&time=9500&duration=10000&state=playing",
        Body::empty(),
    )
    .await;
    assert_eq!(duplicate_scrobble_timeline.status(), StatusCode::OK);
    assert_eq!(
        fixture.state.plex_scrobbled_sessions.lock().unwrap().len(),
        1
    );

    let timeline_body = to_bytes(timeline.into_body(), usize::MAX).await.unwrap();
    let timeline_json: serde_json::Value = serde_json::from_slice(&timeline_body).unwrap();
    assert_eq!(timeline_json["MediaContainer"]["size"], 0);
    let progress = send(
        &fixture.app,
        Method::GET,
        &format!("/web/progress?id={}", demo_nav()),
        Body::empty(),
    )
    .await;
    let progress: serde_json::Value =
        serde_json::from_slice(&to_bytes(progress.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(progress["positionMs"], 0);
    assert_eq!(progress["watched"], true);

    // Re-watching a few seconds of the watched item, and a passive web
    // heartbeat (watched:false on timeupdate/pause), must not un-mark it.
    let rewatch = send(
        &fixture.app,
        Method::GET,
        "/:/timeline?ratingKey=1-1&time=1000&duration=10000&state=playing",
        Body::empty(),
    )
    .await;
    assert_eq!(rewatch.status(), StatusCode::OK);
    let heartbeat = send_json(
        &fixture.app,
        "/web/progress",
        serde_json::json!({"id": demo_nav(), "position_ms": 3000, "duration_ms": 10000, "watched": false}),
    )
    .await;
    assert_eq!(heartbeat.status(), StatusCode::NO_CONTENT);
    let progress = response_json(
        send(
            &fixture.app,
            Method::GET,
            &format!("/web/progress?id={}", demo_nav()),
            Body::empty(),
        )
        .await,
    )
    .await;
    assert_eq!(progress["watched"], true);
}

#[tokio::test]
async fn plex_continue_watching_hub_tracks_progress_and_remove_action() {
    let fixture = fixture();
    let empty = send(
        &fixture.app,
        Method::GET,
        "/hubs/continueWatching",
        Body::empty(),
    )
    .await;
    assert_eq!(empty.status(), StatusCode::OK);
    let empty: serde_json::Value =
        serde_json::from_slice(&to_bytes(empty.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(
        empty["MediaContainer"]["Hub"][0]["Metadata"],
        serde_json::json!([])
    );

    let timeline = send(
        &fixture.app,
        Method::GET,
        "/:/timeline?ratingKey=1-1&time=4000&duration=10000",
        Body::empty(),
    )
    .await;
    assert_eq!(timeline.status(), StatusCode::OK);

    let hub = send(
        &fixture.app,
        Method::GET,
        "/hubs/continueWatching",
        Body::empty(),
    )
    .await;
    assert_eq!(hub.status(), StatusCode::OK);
    let hub: serde_json::Value =
        serde_json::from_slice(&to_bytes(hub.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(hub["MediaContainer"]["Hub"][0]["size"], 1);
    assert_eq!(
        hub["MediaContainer"]["Hub"][0]["Metadata"][0]["ratingKey"],
        "1048577"
    );
    assert_eq!(
        hub["MediaContainer"]["Hub"][0]["Metadata"][0]["viewOffset"],
        4000
    );
    assert_eq!(
        hub["MediaContainer"]["Hub"][0]["hubIdentifier"],
        "home.continue"
    );
    assert_eq!(
        hub["MediaContainer"]["Hub"][0]["context"],
        "hub.home.continue"
    );

    let section_hubs = send(&fixture.app, Method::GET, "/hubs/sections/1", Body::empty()).await;
    assert_eq!(section_hubs.status(), StatusCode::OK);
    let section_hubs: serde_json::Value = serde_json::from_slice(
        &to_bytes(section_hubs.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        section_hubs["MediaContainer"]["Hub"][0]["title"],
        "Continue Watching"
    );
    let section_shelves = section_hubs["MediaContainer"]["Hub"].as_array().unwrap();
    assert!(section_shelves
        .iter()
        .any(|hub| { hub["key"] == "/hubs/items?identifier=movie.recentlyadded.1" }));
    assert!(section_shelves
        .iter()
        .any(|hub| hub["title"] == "Recommended in Movies"));

    let recommended = send(
        &fixture.app,
        Method::GET,
        "/hubs/items?identifier=movie.recommended.1",
        Body::empty(),
    )
    .await;
    assert_eq!(recommended.status(), StatusCode::OK);
    let recommended: serde_json::Value =
        serde_json::from_slice(&to_bytes(recommended.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    assert!(recommended["MediaContainer"]["size"].as_u64().unwrap() > 0);
    assert_eq!(
        recommended["MediaContainer"]["Metadata"][0]["type"],
        "movie"
    );

    let providers = send(&fixture.app, Method::GET, "/media/providers", Body::empty()).await;
    let providers: serde_json::Value =
        serde_json::from_slice(&to_bytes(providers.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    let directories = providers
        .pointer("/MediaContainer/MediaProvider/0/Feature/0/Directory")
        .unwrap()
        .as_array()
        .unwrap();
    let movie_directory = directories
        .iter()
        .find(|directory| directory["type"] == "movie")
        .unwrap();
    let pivots = movie_directory["Pivot"].as_array().unwrap();
    assert_eq!(pivots[0]["id"], "recommended");
    assert!(!pivots.iter().any(|pivot| pivot["id"] == "continueWatching"));
    assert!(!pivots.iter().any(|pivot| pivot["id"] == "recentlyAdded"));
    let continue_hub = section_hubs["MediaContainer"]["Hub"]
        .as_array()
        .unwrap()
        .iter()
        .find(|hub| hub["title"] == "Continue Watching")
        .unwrap();
    assert_eq!(
        continue_hub["key"],
        "/hubs/sections/1/continueWatching/items"
    );
    assert_eq!(continue_hub["Metadata"][0]["ratingKey"], "1048577");

    let section_continue_items = send(
        &fixture.app,
        Method::GET,
        "/hubs/sections/1/continueWatching/items?X-Plex-Container-Start=0&X-Plex-Container-Size=7",
        Body::empty(),
    )
    .await;
    assert_eq!(section_continue_items.status(), StatusCode::OK);
    let section_continue_items: serde_json::Value = serde_json::from_slice(
        &to_bytes(section_continue_items.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(section_continue_items["MediaContainer"]["size"], 1);
    assert_eq!(section_continue_items["MediaContainer"]["totalSize"], 1);
    assert_eq!(section_continue_items["MediaContainer"]["offset"], 0);
    assert_eq!(
        section_continue_items["MediaContainer"]["Metadata"][0]["ratingKey"],
        "1048577"
    );

    let section_continue = send(
        &fixture.app,
        Method::GET,
        "/hubs/sections/1/continueWatching",
        Body::empty(),
    )
    .await;
    assert_eq!(section_continue.status(), StatusCode::OK);

    let removed = send(
        &fixture.app,
        Method::PUT,
        "/actions/removeFromContinueWatching?ratingKey=1-1",
        Body::empty(),
    )
    .await;
    assert_eq!(removed.status(), StatusCode::OK);
    let hub = send(
        &fixture.app,
        Method::GET,
        "/hubs/continueWatching",
        Body::empty(),
    )
    .await;
    let hub: serde_json::Value =
        serde_json::from_slice(&to_bytes(hub.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(
        hub["MediaContainer"]["Hub"][0]["Metadata"],
        serde_json::json!([])
    );

    let missing_key = send(
        &fixture.app,
        Method::PUT,
        "/actions/removeFromContinueWatching",
        Body::empty(),
    )
    .await;
    assert_eq!(missing_key.status(), StatusCode::BAD_REQUEST);
    let missing_media = send(
        &fixture.app,
        Method::PUT,
        "/actions/removeFromContinueWatching?ratingKey=missing",
        Body::empty(),
    )
    .await;
    assert_eq!(missing_media.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn plex_hub_items_honor_container_pagination() {
    let fixture = fixture();
    let media_dir = fixture.root.join("media");
    let items = (0..15)
        .map(|index| {
            let path = media_dir.join(format!("Movie {index:02}.mkv"));
            std::fs::write(&path, b"0123456789abcdef").unwrap();
            Media {
                id: format!("1-{}", index + 1),
                title: format!("Movie {index:02}"),
                path,
                size: 16,
                container: "mkv".to_owned(),
                mime: "video/x-matroska".to_owned(),
                metadata_revision: 0,
                modified_at: index as u64 + 1,
            }
        })
        .collect::<Vec<_>>();
    *fixture.state.media.write().unwrap() = Arc::new(items);

    let all = send(
        &fixture.app,
        Method::GET,
        "/hubs/items?identifier=movie.recommended.1&X-Plex-Container-Size=50",
        Body::empty(),
    )
    .await;
    assert_eq!(all.status(), StatusCode::OK);
    let all: serde_json::Value =
        serde_json::from_slice(&to_bytes(all.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(all["MediaContainer"]["size"], 15);
    assert_eq!(all["MediaContainer"]["totalSize"], 15);
    assert_eq!(all["MediaContainer"]["offset"], 0);
    let all_keys = all["MediaContainer"]["Metadata"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["ratingKey"].as_str().unwrap().to_owned())
        .collect::<Vec<_>>();

    let tail = send(
        &fixture.app,
        Method::GET,
        "/hubs/items?identifier=movie.recommended.1&X-Plex-Container-Start=12&X-Plex-Container-Size=42",
        Body::empty(),
    )
    .await;
    assert_eq!(tail.status(), StatusCode::OK);
    assert_eq!(
        tail.headers()
            .get("X-Plex-Container-Start")
            .and_then(|value| value.to_str().ok()),
        Some("12")
    );
    assert_eq!(
        tail.headers()
            .get("X-Plex-Container-Total-Size")
            .and_then(|value| value.to_str().ok()),
        Some("15")
    );
    let tail: serde_json::Value =
        serde_json::from_slice(&to_bytes(tail.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(tail["MediaContainer"]["size"], 3);
    assert_eq!(tail["MediaContainer"]["totalSize"], 15);
    assert_eq!(tail["MediaContainer"]["offset"], 12);
    let tail_keys = tail["MediaContainer"]["Metadata"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["ratingKey"].as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    assert_eq!(tail_keys, all_keys[12..15]);
    assert!(tail["MediaContainer"]["Metadata"]
        .as_array()
        .unwrap()
        .iter()
        .all(|item| !item["title"].as_str().unwrap_or_default().is_empty()));

    let counted = send(
        &fixture.app,
        Method::GET,
        "/hubs/items?identifier=movie.recommended.1&count=5",
        Body::empty(),
    )
    .await;
    let counted: serde_json::Value =
        serde_json::from_slice(&to_bytes(counted.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(counted["MediaContainer"]["size"], 5);
    assert_eq!(counted["MediaContainer"]["totalSize"], 15);
    assert_eq!(counted["MediaContainer"]["offset"], 0);
}

#[tokio::test]
async fn library_home_visibility_flags_hide_plex_continue_watching_and_recently_added() {
    let fixture = fixture();
    {
        let mut config = fixture.config.lock().unwrap();
        config.libraries[0].show_continue_watching = false;
    }
    let timeline = send(
        &fixture.app,
        Method::GET,
        "/:/timeline?ratingKey=1-1&time=4000&duration=10000",
        Body::empty(),
    )
    .await;
    assert_eq!(timeline.status(), StatusCode::OK);

    let home = send(&fixture.app, Method::GET, "/api/web/home", Body::empty()).await;
    assert_eq!(home.status(), StatusCode::OK);
    let home: serde_json::Value = serde_json::from_slice(
        &to_bytes(home.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let continue_paths: Vec<&str> = home["continueWatching"]
        .as_array()
        .unwrap()
        .iter()
        .map(|card| card["path"].as_str().unwrap())
        .collect();
    assert!(!continue_paths.iter().any(|path| *path == "Demo.mkv"));

    let hub = send(
        &fixture.app,
        Method::GET,
        "/hubs/continueWatching",
        Body::empty(),
    )
    .await;
    assert_eq!(hub.status(), StatusCode::OK);
    let hub: serde_json::Value =
        serde_json::from_slice(&to_bytes(hub.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(hub["MediaContainer"]["Hub"][0]["totalSize"], 0);
    assert_eq!(
        hub["MediaContainer"]["Hub"][0]["Metadata"],
        serde_json::json!([])
    );

    let section_hubs = send(&fixture.app, Method::GET, "/hubs/sections/1", Body::empty()).await;
    assert_eq!(section_hubs.status(), StatusCode::OK);
    let section_hubs: serde_json::Value = serde_json::from_slice(
        &to_bytes(section_hubs.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    assert!(!section_hubs["MediaContainer"]["Hub"]
        .as_array()
        .unwrap()
        .iter()
        .any(|hub| hub["title"] == "Continue Watching"));

    let section_items = send(
        &fixture.app,
        Method::GET,
        "/hubs/sections/1/continueWatching/items",
        Body::empty(),
    )
    .await;
    assert_eq!(section_items.status(), StatusCode::OK);
    let section_items: serde_json::Value = serde_json::from_slice(
        &to_bytes(section_items.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(section_items["MediaContainer"]["size"], 0);
    assert_eq!(section_items["MediaContainer"]["totalSize"], 0);
    assert_eq!(
        section_items["MediaContainer"]["Metadata"],
        serde_json::json!([])
    );

    {
        let mut config = fixture.config.lock().unwrap();
        config.libraries[0].show_continue_watching = true;
        config.libraries[0].show_recently_added = false;
    }

    let home = send(&fixture.app, Method::GET, "/api/web/home", Body::empty()).await;
    assert_eq!(home.status(), StatusCode::OK);
    let home: serde_json::Value = serde_json::from_slice(
        &to_bytes(home.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let recent_paths: Vec<&str> = home["recentlyAdded"]
        .as_array()
        .unwrap()
        .iter()
        .map(|card| card["path"].as_str().unwrap())
        .collect();
    assert!(!recent_paths.iter().any(|path| *path == "Demo.mkv"));

    let home_hubs = send(&fixture.app, Method::GET, "/hubs", Body::empty()).await;
    assert_eq!(home_hubs.status(), StatusCode::OK);
    let home_hubs: serde_json::Value =
        serde_json::from_slice(&to_bytes(home_hubs.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    let hubs = home_hubs["MediaContainer"]["Hub"].as_array().unwrap();
    assert!(!hubs
        .iter()
        .any(|hub| hub["key"] == "/hubs/items?identifier=movie.recentlyadded.1"));
    assert!(hubs
        .iter()
        .any(|hub| hub["key"] == "/hubs/items?identifier=movie.recommended.1"));

    let section_hubs = send(&fixture.app, Method::GET, "/hubs/sections/1", Body::empty()).await;
    let section_hubs: serde_json::Value = serde_json::from_slice(
        &to_bytes(section_hubs.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    let section_shelves = section_hubs["MediaContainer"]["Hub"].as_array().unwrap();
    assert!(!section_shelves
        .iter()
        .any(|hub| hub["key"] == "/hubs/items?identifier=movie.recentlyadded.1"));
    assert!(section_shelves
        .iter()
        .any(|hub| hub["title"] == "Recommended in Movies"));

    let section_recent = send(
        &fixture.app,
        Method::GET,
        "/hubs/sections/1/recentlyAdded",
        Body::empty(),
    )
    .await;
    assert_eq!(section_recent.status(), StatusCode::OK);
    let section_recent: serde_json::Value = serde_json::from_slice(
        &to_bytes(section_recent.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        section_recent["MediaContainer"]["Hub"],
        serde_json::json!([])
    );

    let hub_items = send(
        &fixture.app,
        Method::GET,
        "/hubs/items?identifier=movie.recentlyadded.1",
        Body::empty(),
    )
    .await;
    assert_eq!(hub_items.status(), StatusCode::OK);
    let hub_items: serde_json::Value =
        serde_json::from_slice(&to_bytes(hub_items.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    assert_eq!(hub_items["MediaContainer"]["size"], 0);
    assert_eq!(
        hub_items["MediaContainer"]["Metadata"],
        serde_json::json!([])
    );
}

#[tokio::test]
async fn watch_card_actions_change_and_hide_continue_progress() {
    let fixture = fixture();
    let saved = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/progress")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    format!(r#"{{"id":"{}","position_ms":2500,"duration_ms":10000,"watched":false}}"#, demo_nav()),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(saved.status(), StatusCode::NO_CONTENT);

    let remove = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/watch-action")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    format!(r#"{{"id":"{}","action":"remove_from_continue"}}"#, demo_nav()),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(remove.status(), StatusCode::NO_CONTENT);

    let progress = send(
        &fixture.app,
        Method::GET,
        &format!("/web/progress?id={}", demo_nav()),
        Body::empty(),
    )
    .await;
    let progress: serde_json::Value =
        serde_json::from_slice(&to_bytes(progress.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(progress["positionMs"], 2500);
    let home = send(&fixture.app, Method::GET, "/api/web/home", Body::empty()).await;
    assert_eq!(home.status(), StatusCode::OK);
    let home: serde_json::Value = serde_json::from_slice(
        &to_bytes(home.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let continue_paths: Vec<&str> = home["continueWatching"]
        .as_array()
        .unwrap()
        .iter()
        .map(|card| card["path"].as_str().unwrap())
        .collect();
    assert!(!continue_paths.iter().any(|path| *path == "Demo.mkv"));

    let unwatched = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/watch-action")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    format!(r#"{{"id":"{}","action":"unwatched"}}"#, demo_nav()),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unwatched.status(), StatusCode::NO_CONTENT);
    let progress = send(
        &fixture.app,
        Method::GET,
        &format!("/web/progress?id={}", demo_nav()),
        Body::empty(),
    )
    .await;
    let progress: serde_json::Value =
        serde_json::from_slice(&to_bytes(progress.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(progress["positionMs"], 0);

    let watched = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/watch-action")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    format!(r#"{{"id":"{}","action":"watched"}}"#, demo_nav()),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(watched.status(), StatusCode::NO_CONTENT);
    let progress = send(
        &fixture.app,
        Method::GET,
        &format!("/web/progress?id={}", demo_nav()),
        Body::empty(),
    )
    .await;
    let progress: serde_json::Value =
        serde_json::from_slice(&to_bytes(progress.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(progress["positionMs"], 0);
    assert_eq!(progress["watched"], true);
}

#[tokio::test]
async fn marking_a_tv_episode_watched_shows_the_next_episode_in_continue_watching() {
    let fixture = tv_fixture();
    let media_nav = crate::media_store::short_id("tv-0");
    let watched = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/watch-action")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    format!(r#"{{"id":"{media_nav}","action":"watched"}}"#),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(watched.status(), StatusCode::NO_CONTENT);

    let home = send(&fixture.app, Method::GET, "/api/web/home", Body::empty()).await;
    assert_eq!(home.status(), StatusCode::OK);
    let home: serde_json::Value = serde_json::from_slice(
        &to_bytes(home.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let continue_paths: Vec<String> = home["continueWatching"]
        .as_array()
        .unwrap()
        .iter()
        .map(|card| card["path"].to_string())
        .collect();
    assert!(continue_paths
        .iter()
        .any(|path| path.contains("Example.Show.S01E02.Next.mkv")));
    assert!(!continue_paths
        .iter()
        .any(|path| path.contains("Example.Show.S01E01.Pilot.mkv")));
}

#[tokio::test]
async fn plex_dashboard_shows_the_next_episode_after_an_episode_is_watched() {
    let fixture = tv_fixture();
    let media_nav = crate::media_store::short_id("tv-0");
    let watched = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/watch-action")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    format!(r#"{{"id":"{media_nav}","action":"watched"}}"#),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(watched.status(), StatusCode::NO_CONTENT);

    let dashboard = send(
        &fixture.app,
        Method::GET,
        "/hubs/continueWatching",
        Body::empty(),
    )
    .await;
    assert_eq!(dashboard.status(), StatusCode::OK);
    let dashboard: serde_json::Value =
        serde_json::from_slice(&to_bytes(dashboard.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    let items = dashboard["MediaContainer"]["Hub"][0]["Metadata"]
        .as_array()
        .unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["index"], 2);
    assert_eq!(items[0]["title"], "Episode 1");
    assert_eq!(
        items[0]["thumb"], items[0]["grandparentThumb"],
        "a Continue Watching episode card uses the series poster"
    );
}

#[tokio::test]
async fn plex_timeline_at_ninety_percent_marks_episode_watched_and_advances_continue_watching() {
    let fixture = tv_fixture();
    let first_episode = fixture
        .state
        .media
        .read()
        .unwrap()
        .iter()
        .find(|media| media.path.ends_with("Example.Show.S01E01.Pilot.mkv"))
        .unwrap()
        .clone();
    let rating_key = super::plex_rating_key(&first_episode).to_string();
    for state in ["playing", "stopped"] {
        let timeline = send(
            &fixture.app,
            Method::POST,
            &format!("/:/timeline?ratingKey={rating_key}&time=9000&duration=10000&state={state}"),
            Body::empty(),
        )
        .await;
        assert_eq!(timeline.status(), StatusCode::OK);
    }

    let dashboard = send(
        &fixture.app,
        Method::GET,
        "/hubs/continueWatching",
        Body::empty(),
    )
    .await;
    assert_eq!(dashboard.status(), StatusCode::OK);
    let dashboard: serde_json::Value =
        serde_json::from_slice(&to_bytes(dashboard.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    let items = dashboard["MediaContainer"]["Hub"][0]["Metadata"]
        .as_array()
        .unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["index"], 2);
    assert_eq!(items[0]["title"], "Episode 1");
    assert!(items
        .iter()
        .all(|item| item["ratingKey"] != serde_json::json!(rating_key)));

    let metadata = send(
        &fixture.app,
        Method::GET,
        &format!("/library/metadata/{rating_key}"),
        Body::empty(),
    )
    .await;
    assert_eq!(metadata.status(), StatusCode::OK);
    let metadata: serde_json::Value =
        serde_json::from_slice(&to_bytes(metadata.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(metadata["MediaContainer"]["Metadata"][0]["viewCount"], 1);
    assert_eq!(metadata["MediaContainer"]["Metadata"][0]["viewOffset"], 0);
}

#[tokio::test]
async fn continue_watching_shows_only_the_first_unwatched_episode_per_show() {
    let fixture = tv_fixture();
    for (path, position_ms) in [
        (
            "Example Show/Season 01/Example.Show.S01E01.Pilot.mkv",
            2_000,
        ),
        ("Example Show/Season 01/Example.Show.S01E02.Next.mkv", 1_000),
    ] {
        let media_nav = crate::media_store::short_id(match path {
            "Example Show/Season 01/Example.Show.S01E01.Pilot.mkv" => "tv-0",
            _ => "tv-1",
        });
        let response = fixture
            .app
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/web/progress")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "id": media_nav,
                            "position_ms": position_ms,
                            "duration_ms": 10_000,
                            "watched": false
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
    }

    let home = send(&fixture.app, Method::GET, "/api/web/home", Body::empty()).await;
    assert_eq!(home.status(), StatusCode::OK);
    let home: serde_json::Value = serde_json::from_slice(
        &to_bytes(home.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let continue_cards = home["continueWatching"].as_array().unwrap();
    assert_eq!(continue_cards.len(), 1);
    let path = &continue_cards[0]["path"];
    assert!(path.to_string().contains("Example.Show.S01E01.Pilot.mkv"));
    assert!(!path.to_string().contains("Example.Show.S01E02.Next.mkv"));

    let plex_hub = send(
        &fixture.app,
        Method::GET,
        "/hubs/continueWatching",
        Body::empty(),
    )
    .await;
    assert_eq!(plex_hub.status(), StatusCode::OK);
    let plex_hub: serde_json::Value =
        serde_json::from_slice(&to_bytes(plex_hub.into_body(), usize::MAX).await.unwrap()).unwrap();
    let episodes = plex_hub["MediaContainer"]["Hub"][0]["Metadata"]
        .as_array()
        .unwrap();
    assert_eq!(episodes.len(), 1);
    assert!(episodes[0]["Media"][0]["Part"][0]["file"]
        .as_str()
        .unwrap()
        .contains("S01E01.Pilot.mkv"));

    let section_hubs = send(&fixture.app, Method::GET, "/hubs/sections/1", Body::empty()).await;
    let section_hubs: serde_json::Value = serde_json::from_slice(
        &to_bytes(section_hubs.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    let hubs = section_hubs["MediaContainer"]["Hub"].as_array().unwrap();
    assert_eq!(hubs[0]["title"], "Continue Watching");
    assert!(hubs
        .iter()
        .any(|hub| { hub["key"] == "/hubs/items?identifier=show.recentlyadded.1" }));
    assert!(hubs
        .iter()
        .any(|hub| hub["title"] == "Recommended in Shows"));

    let recommended = send(
        &fixture.app,
        Method::GET,
        "/hubs/items?identifier=show.recommended.1",
        Body::empty(),
    )
    .await;
    assert_eq!(recommended.status(), StatusCode::OK);
    let recommended: serde_json::Value =
        serde_json::from_slice(&to_bytes(recommended.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    assert!(recommended["MediaContainer"]["size"].as_u64().unwrap() > 0);
    assert_eq!(recommended["MediaContainer"]["Metadata"][0]["type"], "show");

    let show_rating_key = recommended["MediaContainer"]["Metadata"][0]["ratingKey"]
        .as_str()
        .unwrap();
    let play_queue = send(
        &fixture.app,
        Method::POST,
        &format!(
            "/playQueues?type=video&uri=%2Flibrary%2Fmetadata%2F{show_rating_key}&key=%2Flibrary%2Fmetadata%2F{show_rating_key}"
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(play_queue.status(), StatusCode::OK);
    let play_queue: serde_json::Value =
        serde_json::from_slice(&to_bytes(play_queue.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    assert_eq!(
        play_queue["MediaContainer"]["Metadata"][0]["type"],
        "episode"
    );
    assert_ne!(
        play_queue["MediaContainer"]["Metadata"][0]["ratingKey"],
        show_rating_key
    );

    let providers = send(&fixture.app, Method::GET, "/media/providers", Body::empty()).await;
    let providers: serde_json::Value =
        serde_json::from_slice(&to_bytes(providers.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    let directories = providers
        .pointer("/MediaContainer/MediaProvider/0/Feature/0/Directory")
        .unwrap()
        .as_array()
        .unwrap();
    let tv_directory = directories
        .iter()
        .find(|directory| directory["type"] == "show")
        .unwrap();
    let pivots = tv_directory["Pivot"].as_array().unwrap();
    assert_eq!(pivots[0]["id"], "recommended");
    assert!(!pivots.iter().any(|pivot| pivot["id"] == "continueWatching"));
    assert!(!pivots.iter().any(|pivot| pivot["id"] == "recentlyAdded"));
}

#[tokio::test]
async fn plex_episode_metadata_includes_guid_ancestry_and_watch_state() {
    let fixture = tv_fixture();
    let listing = send(
        &fixture.app,
        Method::GET,
        "/library/all?type=4",
        Body::empty(),
    )
    .await;
    let listing: serde_json::Value =
        serde_json::from_slice(&to_bytes(listing.into_body(), usize::MAX).await.unwrap()).unwrap();
    let episode = &listing["MediaContainer"]["Metadata"][0];
    let rating_key = episode["ratingKey"].as_str().unwrap();
    let show_key = episode["grandparentRatingKey"].as_str().unwrap();
    let season_key = episode["parentRatingKey"].as_str().unwrap();
    assert_eq!(episode["type"], "episode");
    assert!(episode["guid"]
        .as_str()
        .unwrap()
        .starts_with("com.plexapp.plugins.library://episode/"));
    assert!(episode["parentGuid"]
        .as_str()
        .unwrap()
        .starts_with("com.plexapp.plugins.library://season/"));
    assert!(episode["grandparentGuid"].is_string());

    let show = send(
        &fixture.app,
        Method::GET,
        &format!("/library/metadata/{show_key}"),
        Body::empty(),
    )
    .await;
    let show: serde_json::Value =
        serde_json::from_slice(&to_bytes(show.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(
        show["MediaContainer"]["Metadata"][0]["guid"],
        episode["grandparentGuid"]
    );

    let season = send(
        &fixture.app,
        Method::GET,
        &format!("/library/metadata/{season_key}"),
        Body::empty(),
    )
    .await;
    let season: serde_json::Value =
        serde_json::from_slice(&to_bytes(season.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(
        season["MediaContainer"]["Metadata"][0]["guid"],
        episode["parentGuid"]
    );
    let webhook_metadata =
        super::plex_webhook_metadata(&fixture.state, rating_key, 2500, Some(10000))
            .await
            .unwrap()
            .1;
    assert_eq!(webhook_metadata["type"], "episode");
    assert_eq!(webhook_metadata["librarySectionType"], "show");
    assert_eq!(webhook_metadata["parentGuid"], episode["parentGuid"]);
    assert_eq!(
        webhook_metadata["grandparentGuid"],
        episode["grandparentGuid"]
    );
    assert_eq!(webhook_metadata["viewOffset"], 2500);
    assert!(webhook_metadata.get("Media").is_none());

    let watched = send(
        &fixture.app,
        Method::GET,
        &format!("/:/scrobble?ratingKey={rating_key}"),
        Body::empty(),
    )
    .await;
    assert_eq!(watched.status(), StatusCode::OK);
    let metadata = send(
        &fixture.app,
        Method::GET,
        &format!("/library/metadata/{rating_key}"),
        Body::empty(),
    )
    .await;
    let metadata: serde_json::Value =
        serde_json::from_slice(&to_bytes(metadata.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(metadata["MediaContainer"]["Metadata"][0]["viewCount"], 1);

    let unwatched = send(
        &fixture.app,
        Method::GET,
        &format!("/:/unscrobble?ratingKey={rating_key}"),
        Body::empty(),
    )
    .await;
    assert_eq!(unwatched.status(), StatusCode::OK);
    let metadata = send(
        &fixture.app,
        Method::GET,
        &format!("/library/metadata/{rating_key}"),
        Body::empty(),
    )
    .await;
    let metadata: serde_json::Value =
        serde_json::from_slice(&to_bytes(metadata.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(metadata["MediaContainer"]["Metadata"][0]["viewCount"], 0);
    assert_eq!(metadata["MediaContainer"]["Metadata"][0]["lastViewedAt"], 0);
}

#[tokio::test]
async fn marking_a_continue_watching_episode_unwatched_keeps_it_at_zero_progress() {
    let fixture = tv_fixture();
    let media_nav = crate::media_store::short_id("tv-0");
    let saved = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/progress")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(format!(
                    r#"{{"id":"{media_nav}","position_ms":2500,"duration_ms":10000,"watched":false}}"#
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(saved.status(), StatusCode::NO_CONTENT);

    let unwatched = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/watch-action")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(format!(
                    r#"{{"id":"{media_nav}","action":"unwatched"}}"#
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unwatched.status(), StatusCode::NO_CONTENT);

    let progress = send(
        &fixture.app,
        Method::GET,
        &format!("/web/progress?id={media_nav}"),
        Body::empty(),
    )
    .await;
    let progress: serde_json::Value =
        serde_json::from_slice(&to_bytes(progress.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(progress["positionMs"], 0);
    assert_eq!(progress["watched"], false);

    let home = send(&fixture.app, Method::GET, "/api/web/home", Body::empty()).await;
    assert_eq!(home.status(), StatusCode::OK);
    let home: serde_json::Value = serde_json::from_slice(
        &to_bytes(home.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let card = home["continueWatching"]
        .as_array()
        .unwrap()
        .iter()
        .find(|card| card["path"].to_string().contains("Example.Show.S01E01.Pilot.mkv"))
        .expect("Pilot stays in continue watching at zero progress");
    assert_eq!(card["progress"].as_f64(), Some(0.0));
}

#[tokio::test]
async fn web_and_plex_clients_share_subtitle_selection() {
    let fixture = fixture();
    let update = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/subtitle-selection")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(format!(
                    r#"{{"id":"{}","stream_id":{}}}"#,
                    demo_nav(),
                    fixture.subtitle_id
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(update.status(), StatusCode::NO_CONTENT);

    let metadata = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1",
        Body::empty(),
    )
    .await;
    let metadata: serde_json::Value =
        serde_json::from_slice(&to_bytes(metadata.into_body(), usize::MAX).await.unwrap()).unwrap();
    let streams = metadata["MediaContainer"]["Metadata"][0]["Media"][0]["Part"][0]["Stream"]
        .as_array()
        .unwrap();
    assert!(streams
        .iter()
        .any(|stream| { stream["id"] == fixture.subtitle_id && stream["selected"] == true }));

    // Video playback is id-addressed: the watch JSON carries the stream URL.
    let mid = demo_nav();
    let web_player = watch_json(&fixture.app, &mid).await;
    let player = &web_player["player"];
    assert_eq!(player["streamUrl"], format!("/web/stream?id={mid}"));
    assert_eq!(player["selectedSubtitleStreamId"], fixture.subtitle_id);
    assert!(player["bilingualEnabled"].as_bool().unwrap_or(false));
    assert!(player["subtitleTracks"]
        .as_array()
        .unwrap()
        .iter()
        .any(|track| track["label"]
            .as_str()
            .is_some_and(|label| label.contains("English"))));
    let watch_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/watch.js", Body::empty()).await,
    )
    .await;
    assert!(watch_js.contains("new WebSocket(subtitleSocketUrl)"));
    assert!(watch_js.contains("/web/translation-progress"));
    assert!(watch_js.contains("Generate bilingual subtitle"));
    assert!(!watch_js.contains("setInterval(syncSubtitleSelection, 3000)"));
    // The path-based playback route is gone, not just unused
    // (@rules.harbinger.media_artwork_ids).
    let path_stream = send(
        &fixture.app,
        Method::GET,
        "/web/stream?library=0&path=Demo.mkv",
        Body::empty(),
    )
    .await;
    assert_eq!(path_stream.status(), StatusCode::BAD_REQUEST);
    // The infinite-scroll library view lives in its own client module; no
    // server page injects an auto-refresh timer or scroll script.
    let library_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/library.js", Body::empty()).await,
    )
    .await;
    assert!(library_js.contains("new IntersectionObserver"));
    assert!(library_js.contains("library-sentinel"));
    assert!(!library_js.contains("setInterval(refreshLibrary, 5000)"));

    let plex_selection = send(
        &fixture.app,
        Method::PUT,
        &format!(
            "/library/parts/{}?subtitleStreamID={}",
            fixture.part_id, fixture.subtitle_id
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(plex_selection.status(), StatusCode::OK);
    let web_selection = send(
        &fixture.app,
        Method::GET,
        &format!("/web/subtitle-selection?id={}", demo_nav()),
        Body::empty(),
    )
    .await;
    let web_selection: serde_json::Value = serde_json::from_slice(
        &to_bytes(web_selection.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(web_selection["streamId"], fixture.subtitle_id);
}

#[tokio::test]
async fn built_in_player_lists_embedded_text_subtitle_tracks() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    fixture.state.media_info.lock().unwrap().insert(media.id.clone(), serde_json::json!({
        "media":{"track":[
            {"@type":"Video","StreamOrder":"0","Format":"AVC"},
            {"@type":"Audio","StreamOrder":"1","Format":"AAC","Language":"eng"},
            {"@type":"Text","StreamOrder":"2","Format":"UTF-8","Language":"eng","Title":"English"}
        ]}
    }));
    let payload = watch_json(&fixture.app, &demo_nav()).await;
    let embedded = subtitle_track_label(&payload, "Embedded: English")
        .expect("embedded text subtitle track should be offered");
    assert!(embedded["url"]
        .as_str()
        .unwrap()
        .contains(&format!("id={}&stream=3", demo_nav())));
}

#[tokio::test]
async fn built_in_player_selects_primary_subtitle_language_by_default() {
    let fixture = fixture();
    let payload = watch_json(&fixture.app, &demo_nav()).await;
    assert_eq!(
        payload["player"]["selectedSubtitleStreamId"],
        fixture.subtitle_id
    );
    let selected = payload["player"]["subtitleTracks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|track| track["streamId"] == fixture.subtitle_id)
        .expect("the external English subtitle track");
    assert_eq!(selected["bilingual"], false);

    let selection = send(
        &fixture.app,
        Method::GET,
        &format!("/web/subtitle-selection?id={}", demo_nav()),
        Body::empty(),
    )
    .await;
    let selection: serde_json::Value =
        serde_json::from_slice(&to_bytes(selection.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    assert_eq!(selection["streamId"], fixture.subtitle_id);
}

#[tokio::test]
async fn saved_subtitle_off_overrides_the_language_default() {
    let fixture = fixture();
    let update = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/subtitle-selection")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    format!(r#"{{"id":"{}","stream_id":0}}"#, demo_nav()),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(update.status(), StatusCode::NO_CONTENT);
    fixture.state.plex_stream_selections.lock().unwrap().clear();
    let media_path = fixture.state.media.read().unwrap()[0]
        .path
        .to_string_lossy()
        .into_owned();
    let stored_subtitle: Option<i64> = fixture
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT subtitle_stream_id FROM stream_selections WHERE media_path = ?1",
            [&media_path],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(stored_subtitle, Some(0));

    let payload = watch_json(&fixture.app, &demo_nav()).await;
    assert_eq!(payload["player"]["selectedSubtitleStreamId"], 0);

    let metadata = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1",
        Body::empty(),
    )
    .await;
    let metadata: serde_json::Value =
        serde_json::from_slice(&to_bytes(metadata.into_body(), usize::MAX).await.unwrap()).unwrap();
    let streams = metadata["MediaContainer"]["Metadata"][0]["Media"][0]["Part"][0]["Stream"]
        .as_array()
        .unwrap();
    assert!(!streams
        .iter()
        .any(|stream| stream["streamType"] == 3 && stream["selected"] == true));
}

#[tokio::test]
async fn subtitle_selection_survives_an_in_memory_reset() {
    let fixture = fixture();
    let update = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/subtitle-selection")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(format!(
                    r#"{{"id":"{}","stream_id":{}}}"#,
                    demo_nav(),
                    fixture.subtitle_id
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(update.status(), StatusCode::NO_CONTENT);
    fixture.state.plex_stream_selections.lock().unwrap().clear();

    let selection = send(
        &fixture.app,
        Method::GET,
        &format!("/web/subtitle-selection?id={}", demo_nav()),
        Body::empty(),
    )
    .await;
    let selection: serde_json::Value =
        serde_json::from_slice(&to_bytes(selection.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    assert_eq!(selection["streamId"], fixture.subtitle_id);
}

#[tokio::test]
async fn plex_subtitle_selection_is_remembered_by_hb_web() {
    let fixture = fixture();
    let update = send(
        &fixture.app,
        Method::PUT,
        &format!(
            "/library/parts/{}?subtitleStreamID={}",
            fixture.part_id, fixture.subtitle_id
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(update.status(), StatusCode::OK);
    fixture.state.plex_stream_selections.lock().unwrap().clear();

    let payload = watch_json(&fixture.app, &demo_nav()).await;
    assert_eq!(
        payload["player"]["selectedSubtitleStreamId"],
        fixture.subtitle_id
    );
}

#[tokio::test]
async fn subtitle_selection_is_not_reused_for_another_item() {
    let fixture = fixture();
    fixture.config.lock().unwrap().subtitle_language_secondary = "ja".to_owned();
    let first = fixture.state.media.read().unwrap()[0].clone();
    let media_dir = first.path.parent().unwrap().to_path_buf();
    let first_vietnamese = media_dir.join("Demo.vi.srt");
    std::fs::write(
        &first_vietnamese,
        b"1\n00:00:01,000 --> 00:00:02,000\nXin chao\n",
    )
    .unwrap();
    let first_vietnamese_id = super::plex_external_subtitle_id(&first, &first_vietnamese);

    let second_path = media_dir.join("Second.mkv");
    std::fs::write(&second_path, b"0123456789abcdef").unwrap();
    let second = Media {
        id: "1-2".to_owned(),
        path: second_path.clone(),
        title: "Second".to_owned(),
        size: 16,
        container: "mkv".to_owned(),
        mime: "video/x-matroska".to_owned(),
        metadata_revision: 0,
        modified_at: 0,
    };
    let second_english = media_dir.join("Second.en.srt");
    std::fs::write(
        &second_english,
        b"1\n00:00:01,000 --> 00:00:02,000\nHello\n",
    )
    .unwrap();
    let second_english_id = super::plex_external_subtitle_id(&second, &second_english);
    let second_vietnamese = media_dir.join("Second.vi.srt");
    std::fs::write(
        &second_vietnamese,
        b"1\n00:00:01,000 --> 00:00:02,000\nXin chao\n",
    )
    .unwrap();
    let second_vietnamese_id = super::plex_external_subtitle_id(&second, &second_vietnamese);
    {
        let mut media = (**fixture.state.media.read().unwrap()).clone();
        media.push(second);
        *fixture.state.media.write().unwrap() = Arc::new(media);
    }

    let update = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/subtitle-selection")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(format!(
                    r#"{{"id":"{}","stream_id":{first_vietnamese_id}}}"#,
                    demo_nav()
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(update.status(), StatusCode::NO_CONTENT);
    fixture.state.plex_stream_selections.lock().unwrap().clear();

    let second_mid = crate::media_store::short_id("1-2");
    let payload = watch_json(&fixture.app, &second_mid).await;
    assert_eq!(
        payload["player"]["selectedSubtitleStreamId"],
        second_english_id
    );
    assert_ne!(
        payload["player"]["selectedSubtitleStreamId"],
        second_vietnamese_id
    );
}

#[tokio::test]
async fn built_in_player_selects_primary_embedded_subtitle_by_default() {
    let fixture = fixture();
    {
        let mut config = fixture.config.lock().unwrap();
        config.subtitle_language_primary = "vi".to_owned();
    }
    let media = fixture.state.media.read().unwrap()[0].clone();
    fixture.state.media_info.lock().unwrap().insert(media.id.clone(), serde_json::json!({
        "media":{"track":[
            {"@type":"Video","StreamOrder":"0","Format":"AVC"},
            {"@type":"Text","StreamOrder":"1","Format":"UTF-8","Language":"eng","Title":"English"},
            {"@type":"Text","StreamOrder":"2","Format":"UTF-8","Language":"vie","Title":"Vietnamese"}
        ]}
    }));

    let payload = watch_json(&fixture.app, &demo_nav()).await;
    assert_eq!(payload["player"]["selectedSubtitleStreamId"], 3);
    let track = subtitle_track_label(&payload, "Embedded: Vietnamese")
        .expect("embedded Vietnamese subtitle");
    assert_eq!(track["streamId"], 3);
}

#[tokio::test]
async fn translation_settings_do_not_require_credentials() {
    let fixture = fixture();
    // The language settings section ships in the client settings module and
    // needs no API credentials.
    let view_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/settings.js", Body::empty()).await,
    )
    .await;
    assert!(view_js.contains("No API key is required"));
    assert!(view_js.contains("Enable bilingual subtitles"));
    assert!(view_js.contains("id=\"language-settings\""));
    assert!(!view_js.contains("google_translate_api_key"));
    let response = send(&fixture.app, Method::GET, "/api/web/settings", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let settings: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    assert!(settings["languages"]["bilingualSubtitles"].is_boolean());
    assert!(settings["options"]["languages"].as_array().unwrap().len() > 1);
}

#[tokio::test]
async fn language_settings_save_voice_preferences_and_sync_plex_preferences() {
    let fixture = fixture();
    let response = send_form(
        &fixture.app,
        Method::POST,
        "/settings",
        "audio_language_primary=ja&audio_language_secondary=ko&language_primary=ja&language_secondary=ko&bilingual_enabled=true",
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);

    let config = fixture.config.lock().unwrap();
    assert_eq!(config.audio_language_primary, "ja");
    assert_eq!(config.audio_language_secondary.as_deref(), Some("ko"));
    assert_eq!(config.subtitle_language_primary, "ja");
    assert_eq!(config.subtitle_language_secondary, "ko");
    assert!(config.bilingual_subtitles_enabled);
    assert_eq!(
        config
            .plex_account_preferences
            .get("defaultAudioLanguage")
            .map(String::as_str),
        Some("ja")
    );
    assert_eq!(
        config
            .plex_account_preferences
            .get("defaultSubtitleLanguage")
            .map(String::as_str),
        Some("ja")
    );
    drop(config);

    let db = fixture.db.lock().unwrap();
    let stored = |key: &str| {
        db.query_row(
            "SELECT value FROM playback_preferences WHERE key = ?1",
            [format!("setting:{key}")],
            |row| row.get::<_, String>(0),
        )
        .unwrap()
    };
    assert_eq!(stored("audio_language_primary"), "ja");
    assert_eq!(stored("audio_language_secondary"), "ko");
    assert_eq!(stored("subtitle_language_primary"), "ja");
    assert_eq!(stored("subtitle_language_secondary"), "ko");
    assert_eq!(stored("bilingual_subtitles_enabled"), "true");
    assert!(stored("plex_account_preferences").contains("\"defaultSubtitleLanguage\":\"ja\""));
    drop(db);

    let response = send(&fixture.app, Method::GET, "/api/web/settings", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let settings: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    assert_eq!(settings["languages"]["audioPrimary"], "ja");
    assert_eq!(settings["languages"]["audioSecondary"], "ko");
    assert_eq!(settings["languages"]["subtitlePrimary"], "ja");
    assert_eq!(settings["languages"]["subtitleSecondary"], "ko");
    assert_eq!(settings["languages"]["bilingualSubtitles"], true);
}

#[tokio::test]
async fn primary_subtitle_off_disables_bilingual_and_is_mirrored_to_plex() {
    let fixture = fixture();
    let response = send_form(
        &fixture.app,
        Method::POST,
        "/settings",
        "audio_language_primary=en&audio_language_secondary=none&language_primary=off&language_secondary=vi&bilingual_enabled=true",
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);

    {
        let config = fixture.config.lock().unwrap();
        assert_eq!(config.subtitle_language_primary, "off");
        assert!(!config.bilingual_subtitles_enabled);
        assert_eq!(
            config
                .plex_account_preferences
                .get("defaultSubtitleLanguage")
                .map(String::as_str),
            Some("off")
        );
        assert_eq!(
            config
                .plex_account_preferences
                .get("subtitleMode")
                .map(String::as_str),
            Some("0")
        );
    }
    {
        let db = fixture.db.lock().unwrap();
        let primary: String = db
            .query_row(
                "SELECT value FROM playback_preferences WHERE key = ?1",
                ["setting:subtitle_language_primary"],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(primary, "off");
        let bilingual: String = db
            .query_row(
                "SELECT value FROM playback_preferences WHERE key = ?1",
                ["setting:bilingual_subtitles_enabled"],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(bilingual, "false");
        let preferences: String = db
            .query_row(
                "SELECT value FROM playback_preferences WHERE key = ?1",
                ["setting:plex_account_preferences"],
                |row| row.get(0),
            )
            .unwrap();
        assert!(preferences.contains("\"defaultSubtitleLanguage\":\"off\""));
    }
    let mut restored = fixture.config.lock().unwrap().clone();
    restored.subtitle_language_primary = "en".to_owned();
    restored.bilingual_subtitles_enabled = true;
    restored.plex_account_preferences.clear();
    {
        let db = fixture.db.lock().unwrap();
        super::apply_stored_settings(&db, &mut restored);
    }
    assert_eq!(restored.subtitle_language_primary, "off");
    assert!(!restored.bilingual_subtitles_enabled);
    assert_eq!(
        restored
            .plex_account_preferences
            .get("defaultSubtitleLanguage")
            .map(String::as_str),
        Some("off")
    );

    let settings = send(&fixture.app, Method::GET, "/api/web/settings", Body::empty()).await;
    assert_eq!(settings.status(), StatusCode::OK);
    let settings: serde_json::Value = serde_json::from_slice(
        &to_bytes(settings.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    assert_eq!(settings["languages"]["subtitlePrimary"], "off");
    assert_eq!(settings["languages"]["bilingualSubtitles"], false);

    let payload = watch_json(&fixture.app, &demo_nav()).await;
    assert_eq!(payload["player"]["selectedSubtitleStreamId"], 0);
    assert_eq!(payload["player"]["bilingualEnabled"], false);

    let metadata = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1",
        Body::empty(),
    )
    .await;
    let metadata: serde_json::Value =
        serde_json::from_slice(&to_bytes(metadata.into_body(), usize::MAX).await.unwrap()).unwrap();
    let streams = metadata["MediaContainer"]["Metadata"][0]["Media"][0]["Part"][0]["Stream"]
        .as_array()
        .unwrap();
    assert!(!streams
        .iter()
        .any(|stream| stream["streamType"] == 3 && stream["selected"] == true));
    assert!(!streams
        .iter()
        .any(|stream| stream["displayTitle"] == "English + Vietnamese"));
}

#[tokio::test]
async fn bilingual_combo_is_offered_from_config_metadata_location() {
    let fixture = fixture();
    {
        let mut config = fixture.config.lock().unwrap();
        config.metadata_storage = "config".to_owned();
        config.bilingual_subtitles_enabled = true;
        config.subtitle_language_primary = "en".to_owned();
        config.subtitle_language_secondary = "vi".to_owned();
    }
    let media = fixture.state.media.read().unwrap()[0].clone();
    let saved =
        super::configured_bilingual_subtitle_path(&fixture.state, &media, "en", "vi", "vtt");
    std::fs::create_dir_all(saved.parent().unwrap()).unwrap();
    std::fs::write(
        &saved,
        "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHello\nXin chào\n",
    )
    .unwrap();

    let payload = watch_json(&fixture.app, &demo_nav()).await;
    let bilingual = subtitle_track_label(&payload, "Bilingual: English + Vietnamese")
        .expect("the bilingual sidecar should be offered");
    assert_eq!(bilingual["bilingual"], true);
    assert!(bilingual["url"]
        .as_str()
        .unwrap()
        .contains("bilingual=true"));
    assert!(!bilingual["url"].as_str().unwrap().contains("bilingual=1"));
    assert!(!fixture.root.join("media/Demo.en-vi.vtt").exists());
}

#[tokio::test]
async fn missing_bilingual_combo_is_offered_for_generation_but_not_selected() {
    let fixture = fixture();
    let payload = watch_json(&fixture.app, &demo_nav()).await;
    let generate = subtitle_track_label(&payload, "English + Vietnamese (generate)")
        .expect("the generate option should be offered before generation");
    assert_eq!(generate["pendingBilingual"], true);
    assert_ne!(
        payload["player"]["selectedSubtitleStreamId"],
        generate["streamId"]
    );
    let external = subtitle_track_label(&payload, "External: English")
        .expect("the external English subtitle");
    assert_eq!(external["pendingBilingual"], false);
    assert_eq!(
        payload["player"]["selectedSubtitleStreamId"],
        external["streamId"]
    );
    assert!(payload["player"]["bilingualStreamId"].as_u64().is_some());

    let watch_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/watch.js", Body::empty()).await,
    )
    .await;
    assert!(watch_js.contains("startPendingBilingual"));
    assert!(watch_js.contains("(generating…)"));
    assert!(watch_js.contains("showTranslationError(\"Google Translate rate limit reached. Wait a while and try again.\")"));
    assert!(watch_js.contains("video.addEventListener(\"play\", resumePartialTranslation)"));
    assert!(watch_js.contains("\"/web/translation-progress\""));
    assert!(!watch_js
        .contains("if (pendingOption && !bilingualReady && selectedOption && subtitleSelect)"));
    assert!(!watch_js.contains("Showing the original subtitle"));
}

#[tokio::test]
async fn bilingual_subtitle_option_is_listed_before_other_tracks() {
    let fixture = fixture();
    fixture.config.lock().unwrap().subtitle_language_primary = "ja".to_owned();
    let payload = watch_json(&fixture.app, &demo_nav()).await;
    let tracks = payload["player"]["subtitleTracks"].as_array().unwrap();
    let bilingual = tracks
        .iter()
        .position(|track| track["label"] == "Japanese + Vietnamese (generate)")
        .expect("the generate option");
    let external = tracks
        .iter()
        .position(|track| {
            track["label"]
                .as_str()
                .is_some_and(|label| label.starts_with("External: English"))
        })
        .expect("the external English subtitle");
    assert!(bilingual < external, "bilingual option must come first");
}

#[tokio::test]
async fn generate_option_survives_a_plex_subtitle_preference_of_off() {
    let fixture = fixture();
    fixture
        .config
        .lock()
        .unwrap()
        .plex_account_preferences
        .insert("defaultSubtitleLanguage".to_owned(), "off".to_owned());
    let media = fixture.state.media.read().unwrap()[0].clone();

    let payload = watch_json(&fixture.app, &demo_nav()).await;
    let generate = subtitle_track_label(&payload, "English + Vietnamese (generate)")
        .expect("the generate option should survive a Plex subtitle preference of off");
    assert_eq!(generate["pendingBilingual"], true);
    let watch_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/watch.js", Body::empty()).await,
    )
    .await;
    assert!(watch_js.contains("startPendingBilingual"));

    let metadata = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1",
        Body::empty(),
    )
    .await;
    let metadata: serde_json::Value =
        serde_json::from_slice(&to_bytes(metadata.into_body(), usize::MAX).await.unwrap()).unwrap();
    let streams = metadata["MediaContainer"]["Metadata"][0]["Media"][0]["Part"][0]["Stream"]
        .as_array()
        .unwrap();
    let translated_id = super::plex_translated_subtitle_id(&media, "en", "vi");
    let generate = streams
        .iter()
        .find(|stream| stream["id"] == translated_id)
        .expect("pending bilingual stream should be offered before the sidecar exists");
    assert_eq!(generate["pending"], true);
    assert_eq!(generate["displayTitle"], "English + Vietnamese (generate)");
    assert_eq!(generate["title"], "SRT External • Generate");
    assert_eq!(generate["selected"], false);
    assert!(streams
        .iter()
        .any(|stream| stream["displayTitle"] == "English" && stream["selected"] == true));

    let external = subtitle_track_label(&payload, "External: English")
        .expect("the external English subtitle");
    assert_eq!(external["pendingBilingual"], false);
    assert_eq!(
        payload["player"]["selectedSubtitleStreamId"],
        external["streamId"]
    );
}

#[tokio::test]
async fn plex_metadata_offers_generate_note_without_auto_selecting_it() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let translated_id = super::plex_translated_subtitle_id(&media, "en", "vi");
    let metadata = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1",
        Body::empty(),
    )
    .await;
    assert_eq!(metadata.status(), StatusCode::OK);
    let metadata: serde_json::Value =
        serde_json::from_slice(&to_bytes(metadata.into_body(), usize::MAX).await.unwrap()).unwrap();
    let streams = metadata["MediaContainer"]["Metadata"][0]["Media"][0]["Part"][0]["Stream"]
        .as_array()
        .unwrap();
    let generate = streams
        .iter()
        .find(|stream| stream["id"] == translated_id)
        .expect("generate option should be advertised before the sidecar exists");
    assert_eq!(generate["displayTitle"], "English + Vietnamese (generate)");
    assert_eq!(generate["extendedDisplayTitle"], "SRT External • Generate");
    assert_eq!(generate["title"], "SRT External • Generate");
    assert_eq!(generate["codec"], "srt");
    assert_eq!(generate["language"], "English");
    assert_eq!(generate["languageCode"], "eng");
    assert_eq!(generate["languageTag"], "en");
    assert_eq!(generate["pending"], true);
    assert_eq!(generate["selected"], false);
    assert!(streams
        .iter()
        .any(|stream| { stream["displayTitle"] == "English" && stream["selected"] == true }));
}

#[tokio::test]
async fn plex_pending_stream_prefetch_serves_placeholder_without_starting_generation() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let translated_id = super::plex_translated_subtitle_id(&media, "en", "vi");
    let checkpoint =
        super::configured_bilingual_subtitle_path(&fixture.state, &media, "en", "vi", "vtt");
    let checkpoint = PathBuf::from(format!("{}.part", checkpoint.to_string_lossy()));

    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/library/streams/{translated_id}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    let body = String::from_utf8(
        to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(body.starts_with("WEBVTT\n\n"));
    assert!(body
        .contains("00:00:00.000 --> 09:00:00.000\nGenerating bilingual subtitles, please reload"));
    assert!(!body.contains("Hello"));
    assert!(!body.contains("Google Translate rate limit reached. Wait a while and try again."));
    assert!(checkpoint.exists());
    let job_key = super::bilingual_translation_job_key(&media, "en", "vi");
    assert!(!super::ACTIVE_TRANSLATION_JOBS
        .get()
        .and_then(|jobs| jobs.lock().ok())
        .is_some_and(|jobs| jobs.contains_key(&job_key)));
}

#[tokio::test]
async fn web_generate_bilingual_stream_serves_checkpoint_immediately() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let job_key = super::bilingual_translation_job_key(&media, "en", "vi");
    super::finish_translation_job(&job_key);
    let cancellation = super::start_translation_job(job_key.clone(), media.id.clone(), true)
        .expect("test should reserve the generation job to avoid network translation");
    let checkpoint =
        super::configured_bilingual_subtitle_path(&fixture.state, &media, "en", "vi", "vtt");
    let checkpoint = PathBuf::from(format!("{}.part", checkpoint.to_string_lossy()));
    std::fs::create_dir_all(checkpoint.parent().unwrap()).unwrap();
    std::fs::write(
        &checkpoint,
        "WEBVTT\n\n00:00:00.000 --> 09:00:00.000\nGenerating bilingual subtitles, please reload\n",
    )
    .unwrap();

    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/web/subtitle?id={}&bilingual=true", demo_nav()),
        Body::empty(),
    )
    .await;
    let status = response.status();
    let body = String::from_utf8(
        to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert_eq!(status, StatusCode::OK, "body: {body}");
    assert!(body.contains("Generating bilingual subtitles, please reload"));
    assert!(body.contains("09:00:00.000"));
    assert!(!body.contains("Hello\nXin chào"));
    assert!(checkpoint.exists());

    super::finish_translation_job(&job_key);
    drop(cancellation);
}

#[tokio::test]
async fn plex_selecting_generate_stream_starts_generation_and_persists_the_source() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let translated_id = super::plex_translated_subtitle_id(&media, "en", "vi");
    let _source_stream_id =
        super::bilingual_generation_source_stream_id(&fixture.state, &media, translated_id)
            .await
            .expect("fixture should have an English source subtitle");
    let job_key = super::bilingual_translation_job_key(&media, "en", "vi");
    let cancellation = super::start_translation_job(job_key.clone(), media.id.clone(), true)
        .expect("test should reserve the generation job to avoid network translation");

    let response = send(
        &fixture.app,
        Method::PUT,
        &format!(
            "/library/parts/{}?subtitleStreamID={translated_id}",
            fixture.part_id
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let selection = super::stored_plex_stream_selection(&fixture.state, &media).unwrap();
    assert_eq!(selection.subtitle_stream_id, Some(translated_id));

    super::finish_translation_job(&job_key);
    drop(cancellation);
}

#[tokio::test]
async fn plex_metadata_does_not_select_saved_generate_option() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let translated_id = super::plex_translated_subtitle_id(&media, "en", "vi");
    super::save_plex_stream_selection(
        &fixture.state,
        &media,
        super::PlexStreamSelection {
            audio_stream_id: None,
            subtitle_stream_id: Some(translated_id),
        },
    );

    let response = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let metadata: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    let streams = metadata["MediaContainer"]["Metadata"][0]["Media"][0]["Part"][0]["Stream"]
        .as_array()
        .unwrap();
    let generate = streams
        .iter()
        .find(|stream| stream["id"] == translated_id)
        .expect("generate option should remain advertised");
    assert_eq!(generate["pending"], true);
    assert_eq!(generate["selected"], false);
    assert!(streams
        .iter()
        .any(|stream| { stream["displayTitle"] == "English" && stream["selected"] == true }));
}

#[tokio::test]
async fn stale_bilingual_selection_does_not_select_the_generation_option() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let translated_id = super::plex_translated_subtitle_id(&media, "en", "vi");
    super::save_plex_stream_selection(
        &fixture.state,
        &media,
        super::PlexStreamSelection {
            audio_stream_id: None,
            subtitle_stream_id: Some(translated_id),
        },
    );
    let payload = watch_json(&fixture.app, &demo_nav()).await;
    let generate = subtitle_track_label(&payload, "English + Vietnamese (generate)")
        .expect("generate option");
    assert_eq!(generate["pendingBilingual"], true);
    assert_ne!(
        payload["player"]["selectedSubtitleStreamId"],
        generate["streamId"]
    );
    let external = subtitle_track_label(&payload, "External: English")
        .expect("external English subtitle");
    assert_eq!(
        payload["player"]["selectedSubtitleStreamId"],
        external["streamId"]
    );
}

#[tokio::test]
async fn stale_subtitle_stream_falls_back_to_preferred_existing_subtitle() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    super::save_plex_stream_selection(
        &fixture.state,
        &media,
        super::PlexStreamSelection {
            audio_stream_id: None,
            subtitle_stream_id: Some(u64::MAX),
        },
    );
    let payload = watch_json(&fixture.app, &demo_nav()).await;
    let external = subtitle_track_label(&payload, "External: English")
        .expect("external English subtitle");
    assert_eq!(external["pendingBilingual"], false);
    assert_eq!(
        payload["player"]["selectedSubtitleStreamId"],
        external["streamId"]
    );
    assert_ne!(payload["player"]["selectedSubtitleStreamId"], u64::MAX);
}

#[tokio::test]
async fn stale_bilingual_selection_falls_back_to_primary_language() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let translated_id = super::plex_translated_subtitle_id(&media, "en", "vi");
    super::save_plex_stream_selection(
        &fixture.state,
        &media,
        super::PlexStreamSelection {
            audio_stream_id: None,
            subtitle_stream_id: Some(translated_id),
        },
    );
    let payload = watch_json(&fixture.app, &demo_nav()).await;
    let external = subtitle_track_label(&payload, "External: English")
        .expect("external English subtitle");
    assert_eq!(external["pendingBilingual"], false);
    assert_eq!(
        payload["player"]["selectedSubtitleStreamId"],
        external["streamId"]
    );
    assert_ne!(payload["player"]["selectedSubtitleStreamId"], 0);
}

#[tokio::test]
async fn completed_bilingual_is_preferred_over_primary_language() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let saved =
        super::configured_bilingual_subtitle_path(&fixture.state, &media, "en", "vi", "srt");
    std::fs::create_dir_all(saved.parent().unwrap()).unwrap();
    std::fs::write(
        &saved,
        "1\n00:00:01,000 --> 00:00:02,000\nHello\nXin chào\n",
    )
    .unwrap();

    let payload = watch_json(&fixture.app, &demo_nav()).await;
    let bilingual = subtitle_track_label(&payload, "Bilingual: English + Vietnamese")
        .expect("bilingual sidecar");
    assert_eq!(bilingual["pendingBilingual"], false);
    assert_eq!(
        payload["player"]["selectedSubtitleStreamId"],
        bilingual["streamId"]
    );
    let external = subtitle_track_label(&payload, "External: English")
        .expect("external English subtitle");
    assert_ne!(
        payload["player"]["selectedSubtitleStreamId"],
        external["streamId"]
    );

    let metadata = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1",
        Body::empty(),
    )
    .await;
    let metadata: serde_json::Value =
        serde_json::from_slice(&to_bytes(metadata.into_body(), usize::MAX).await.unwrap()).unwrap();
    let streams = metadata["MediaContainer"]["Metadata"][0]["Media"][0]["Part"][0]["Stream"]
        .as_array()
        .unwrap();
    let selected = streams
        .iter()
        .filter(|stream| stream["streamType"] == 3 && stream["selected"] == true)
        .collect::<Vec<_>>();
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0]["bilingual"], true);
}

#[tokio::test]
async fn explicit_subtitle_off_is_preserved() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    super::save_plex_stream_selection(
        &fixture.state,
        &media,
        super::PlexStreamSelection {
            audio_stream_id: None,
            subtitle_stream_id: Some(0),
        },
    );
    let payload = watch_json(&fixture.app, &demo_nav()).await;
    assert_eq!(payload["player"]["selectedSubtitleStreamId"], 0);
}

#[tokio::test]
async fn bilingual_subtitles_can_be_disabled_globally() {
    let fixture = fixture();
    std::fs::write(
        fixture.root.join("media/Demo.en-vi.srt"),
        "1\n00:00:01,000 --> 00:00:02,000\nHello\nXin chào\n",
    )
    .unwrap();
    let response = send_form(
        &fixture.app,
        Method::POST,
        "/settings",
        "language_primary=en&language_secondary=vi",
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert!(
        !fixture
            .state
            .config
            .lock()
            .unwrap()
            .bilingual_subtitles_enabled
    );

    let metadata = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1",
        Body::empty(),
    )
    .await;
    let metadata: serde_json::Value =
        serde_json::from_slice(&to_bytes(metadata.into_body(), usize::MAX).await.unwrap()).unwrap();
    let streams = metadata["MediaContainer"]["Metadata"][0]["Media"][0]["Part"][0]["Stream"]
        .as_array()
        .unwrap();
    assert!(!streams
        .iter()
        .any(|stream| stream["extendedDisplayTitle"] == "Bilingual VTT External"));
    assert!(streams
        .iter()
        .any(|stream| stream["displayTitle"] == "English"));
    assert!(!streams
        .iter()
        .any(|stream| stream["displayTitle"] == "English + Vietnamese"));

    let media = fixture.state.media.read().unwrap()[0].clone();
    let web_tracks = super::subtitle_tracks(&fixture.state, &media).await;
    assert!(!web_tracks.iter().any(|track| track.bilingual));
}

async fn captured_client_hello(client: &reqwest::Client) -> Vec<u8> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let captured = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = [0_u8; 4096];
        let size = tokio::io::AsyncReadExt::read(&mut socket, &mut buffer)
            .await
            .unwrap_or(0);
        buffer[..size].to_vec()
    });
    // The handshake never completes; the ClientHello alone identifies the TLS
    // backend. reqwest's rustls backend advertises http/1.1 via ALPN while the
    // platform backend used by the Ruby translator does not.
    let _ = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        client.get(format!("https://127.0.0.1:{port}/")).send(),
    )
    .await;
    tokio::time::timeout(std::time::Duration::from_secs(5), captured)
        .await
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn translation_client_avoids_the_rustls_fingerprint_google_rejects() {
    let advertises_http_1_1_alpn =
        |hello: &[u8]| hello.windows(8).any(|window| window == b"http/1.1");

    let rustls_client = crate::http::client_builder().use_rustls_tls().build().unwrap();
    assert!(advertises_http_1_1_alpn(
        &captured_client_hello(&rustls_client).await
    ));

    let translation_client = super::translation_http_client().expect("translation client");
    let hello = captured_client_hello(&translation_client).await;
    assert!(
        !advertises_http_1_1_alpn(&hello),
        "Google Translate client fell back to rustls; Google returns HTTP 429 for that TLS fingerprint"
    );
}

#[tokio::test]
async fn bilingual_sidecar_is_recognized_and_reused_without_translation() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let sidecar_path = fixture.root.join("media/Demo.en-vi.srt");
    std::fs::write(
        &sidecar_path,
        "1\n00:00:01,000 --> 00:00:02,000\nHello\nXin chào\n",
    )
    .unwrap();

    let translated = super::translate_subtitle_cached(
        &fixture.state,
        &media,
        "ignored source contents",
        "en",
        "srt",
        "en",
        "vi",
        false,
    )
    .await
    .unwrap();
    assert!(translated.contains("Hello\nXin chào"));

    let metadata = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1",
        Body::empty(),
    )
    .await;
    let metadata: serde_json::Value =
        serde_json::from_slice(&to_bytes(metadata.into_body(), usize::MAX).await.unwrap()).unwrap();
    let streams = metadata["MediaContainer"]["Metadata"][0]["Media"][0]["Part"][0]["Stream"]
        .as_array()
        .unwrap();
    assert!(streams.iter().any(|stream| {
        stream["displayTitle"] == "English + Vietnamese"
            && stream["extendedDisplayTitle"] == "Bilingual SRT External"
            && stream["title"] == "Bilingual SRT External"
            && stream["external"] == true
    }));
    let generated_id = super::plex_translated_subtitle_id(&media, "en", "vi");
    assert!(!streams.iter().any(|stream| stream["id"] == generated_id));

    let payload = watch_json(&fixture.app, &demo_nav()).await;
    let tracks = payload["player"]["subtitleTracks"].as_array().unwrap();
    let bilingual = subtitle_track_label(&payload, "Bilingual: English + Vietnamese")
        .expect("the bilingual sidecar track");
    assert_eq!(bilingual["bilingual"], true);
    assert!(!tracks.iter().any(|track| track["label"]
        .as_str()
        .is_some_and(|label| label.contains("External: English + Vietnamese"))));
}

#[tokio::test]
async fn completed_bilingual_track_is_written_as_a_named_srt_sidecar() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let sidecar = super::configured_bilingual_subtitle_path(&fixture.state, &media, "en", "vi", "srt");
    super::save_bilingual_sidecar(
        &sidecar,
        "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHello\nXin chào\n\n",
        "srt",
    )
    .await
    .unwrap();
    assert_eq!(sidecar.file_name().unwrap(), "en-vi.srt");
    let contents = std::fs::read_to_string(sidecar).unwrap();
    assert!(contents.starts_with("1\n00:00:01,000 --> 00:00:02,000"));
    assert!(contents.contains("Hello\nXin chào"));
}

#[tokio::test]
async fn successful_translation_removes_its_part_checkpoint_but_failures_keep_it() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let sidecar = super::configured_bilingual_subtitle_path(&fixture.state, &media, "en", "vi", "srt");
    let checkpoint = std::path::PathBuf::from(format!(
        "{}.part",
        super::configured_bilingual_subtitle_path(&fixture.state, &media, "en", "vi", "vtt").display()
    ));
    std::fs::create_dir_all(checkpoint.parent().unwrap()).unwrap();
    std::fs::write(
        &checkpoint,
        "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHello\nXin chào\n\n",
    )
    .unwrap();

    super::finalize_bilingual_translation(
        &sidecar,
        &checkpoint,
        "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHello\nXin chào\n\n",
        "srt",
    )
    .await
    .unwrap();
    assert!(sidecar.exists());
    assert!(!checkpoint.exists());

    let failed_checkpoint = checkpoint.with_file_name("Demo.en-vi.failed.vtt.part");
    std::fs::write(&failed_checkpoint, "checkpoint").unwrap();
    let unsupported_sidecar = sidecar.with_extension("unsupported");
    assert!(super::finalize_bilingual_translation(
        &unsupported_sidecar,
        &failed_checkpoint,
        "WEBVTT\n\n",
        "unsupported",
    )
    .await
    .is_err());
    assert!(failed_checkpoint.exists());
}

#[tokio::test]
async fn changing_translation_source_resets_the_partial_without_mixing_cues() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let checkpoint = super::configured_bilingual_subtitle_path(&fixture.state, &media, "en", "vi", "vtt");
    let checkpoint = std::path::PathBuf::from(format!("{}.part", checkpoint.to_string_lossy()));
    let source_a = "1\n00:00:01,000 --> 00:00:02,000\nHello\n";
    let source_b = "1\n00:00:01,000 --> 00:00:02,000\nGoodbye\n";
    let fingerprint_a = super::subtitle_translation_fingerprint(
        &media,
        source_a,
        "en",
        "srt",
        "en",
        "vi",
        Some("stream:1"),
    )
    .unwrap();
    let fingerprint_b = super::subtitle_translation_fingerprint(
        &media,
        source_b,
        "en",
        "srt",
        "en",
        "vi",
        Some("stream:2"),
    )
    .unwrap();
    assert_ne!(fingerprint_a, fingerprint_b);
    std::fs::create_dir_all(checkpoint.parent().unwrap()).unwrap();
    std::fs::write(
        &checkpoint,
        "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHello\nXin chào\n\n",
    )
    .unwrap();
    super::write_subtitle_source_marker(&checkpoint, &fingerprint_a, Some("stream:1"), None)
        .await
        .unwrap();

    super::prepare_translation_checkpoint(&checkpoint, source_b, &fingerprint_b, Some("stream:2"))
        .await
        .unwrap();

    assert_eq!(std::fs::read_to_string(&checkpoint).unwrap(), "WEBVTT\n\n");
    assert!(
        super::subtitle_source_marker_matches(&checkpoint, &fingerprint_b, Some("stream:2")).await
    );
}

#[tokio::test]
async fn translation_checkpoint_preparation_preserves_the_initial_generating_notice() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let checkpoint = super::configured_bilingual_subtitle_path(&fixture.state, &media, "en", "vi", "vtt");
    let checkpoint = std::path::PathBuf::from(format!("{}.part", checkpoint.to_string_lossy()));
    let source = "1\n00:00:01,000 --> 00:00:02,000\nHello\n";
    let fingerprint = super::subtitle_translation_fingerprint(
        &media,
        source,
        "en",
        "srt",
        "en",
        "vi",
        Some("stream:1"),
    )
    .unwrap();
    let notice = format!(
        "WEBVTT\n\n00:00:00.000 --> 09:00:00.000\n{}\n",
        super::BILINGUAL_GENERATING_NOTICE
    );
    std::fs::create_dir_all(checkpoint.parent().unwrap()).unwrap();
    std::fs::write(&checkpoint, &notice).unwrap();

    super::prepare_translation_checkpoint(&checkpoint, source, &fingerprint, Some("stream:1"))
        .await
        .unwrap();

    assert_eq!(std::fs::read_to_string(&checkpoint).unwrap(), notice);
    assert!(
        super::subtitle_source_marker_matches(&checkpoint, &fingerprint, Some("stream:1")).await
    );
}

#[tokio::test]
async fn bilingual_sidecar_keeps_vtt_or_ass_source_format() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let vtt = super::configured_bilingual_subtitle_path(&fixture.state, &media, "en", "vi", "vtt");
    super::save_bilingual_sidecar(
        &vtt,
        "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHello\nXin chào\n\n",
        "vtt",
    )
    .await
    .unwrap();
    assert_eq!(vtt.extension().unwrap(), "vtt");
    assert!(std::fs::read_to_string(vtt).unwrap().starts_with("WEBVTT"));

    let ass = super::configured_bilingual_subtitle_path(&fixture.state, &media, "en", "vi", "ass");
    super::save_bilingual_sidecar(
        &ass,
        "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHello\nXin chào\n\n",
        "ass",
    )
    .await
    .unwrap();
    assert_eq!(ass.extension().unwrap(), "ass");
    let contents = std::fs::read_to_string(ass).unwrap();
    assert!(contents.contains("[Events]"));
    assert!(contents.contains("Hello\\NXin chào"));
}

#[tokio::test]
async fn individual_language_sidecars_merge_into_the_bilingual_object() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    std::fs::write(
        fixture.root.join("media/Demo.vi.srt"),
        "1\n00:00:01,000 --> 00:00:02,000\nXin chào\n",
    )
    .unwrap();
    let merged = super::ensure_merged_bilingual_sidecar(&fixture.state, &media, "en", "vi")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(merged.file_name().unwrap(), "en-vi.srt");
    let mid = crate::media_store::short_id(&media.id);
    assert!(merged.starts_with(
        media
            .path
            .parent()
            .unwrap()
            .join(".hbgr/objects")
            .join(mid)
    ));
    let contents = std::fs::read_to_string(&merged).unwrap();
    assert!(contents.contains("Hello\nXin chào"));
    let metadata = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1",
        Body::empty(),
    )
    .await;
    let metadata: serde_json::Value =
        serde_json::from_slice(&to_bytes(metadata.into_body(), usize::MAX).await.unwrap()).unwrap();
    let streams = metadata["MediaContainer"]["Metadata"][0]["Media"][0]["Part"][0]["Stream"]
        .as_array()
        .unwrap();
    assert!(streams.iter().any(|stream| {
        stream["displayTitle"] == "English + Vietnamese"
            && stream["extendedDisplayTitle"] == "Bilingual SRT External"
    }));
}

#[tokio::test]
async fn plex_translated_stream_returns_the_staged_part_without_waiting_for_completion() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let checkpoint = super::configured_bilingual_subtitle_path(&fixture.state, &media, "en", "vi", "vtt");
    let checkpoint = std::path::PathBuf::from(format!("{}.part", checkpoint.to_string_lossy()));
    std::fs::create_dir_all(checkpoint.parent().unwrap()).unwrap();
    std::fs::write(
        &checkpoint,
        "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHello\nXin chào\n\n",
    )
    .unwrap();
    super::write_subtitle_source_marker(&checkpoint, "test-source", Some("stream:7"), Some(1))
        .await
        .unwrap();
    let final_path = super::configured_bilingual_subtitle_path(&fixture.state, &media, "en", "vi", "vtt");
    let (resume_job, wait_for_resume) = tokio::sync::oneshot::channel::<()>();
    let contents = tokio::time::timeout(
        std::time::Duration::from_secs(1),
        super::staged_subtitle_preview(
            &final_path,
            &checkpoint,
            &media.id,
            final_path.to_string_lossy().into_owned(),
            false,
            true,
            true,
            move |_cancelled| async move {
                let _ = wait_for_resume.await;
            },
        ),
    )
    .await
    .expect("subtitle request waited for the stalled background translation");
    resume_job.send(()).unwrap();
    assert!(contents.contains("Hello\nXin chào"));
}

#[tokio::test]
async fn plex_translated_subtitle_stream_serves_staged_partial_then_manually_generated_files() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    std::fs::write(
        fixture.root.join("media/Demo.en.srt"),
        "1\n00:00:01,000 --> 00:00:02,000\nHello\n\n2\n00:00:03,000 --> 00:00:04,000\nGoodbye\n",
    )
    .unwrap();
    let checkpoint =
        super::configured_bilingual_subtitle_path(&fixture.state, &media, "en", "vi", "vtt");
    let checkpoint = std::path::PathBuf::from(format!("{}.part", checkpoint.to_string_lossy()));
    std::fs::create_dir_all(checkpoint.parent().unwrap()).unwrap();
    std::fs::write(
        &checkpoint,
        "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHello\nXin chào\n\n00:00:01.000 --> 09:00:00.000\nGoogle Translate rate limit reached. Wait a while and try again.\n",
    )
    .unwrap();

    let job_key = super::bilingual_translation_job_key(&media, "en", "vi");
    let cancellation = super::start_translation_job(job_key.clone(), media.id.clone(), true)
        .expect("test should reserve the generation job to avoid network translation");
    let partial =
        super::translated_subtitle_stream_response(&fixture.state, &media, "en", "vi", "vtt").await;
    assert_eq!(partial.status(), StatusCode::OK);
    let partial = to_bytes(partial.into_body(), usize::MAX).await.unwrap();
    let partial = String::from_utf8(partial.to_vec()).unwrap();
    assert!(partial.contains("00:00:01.000 --> 00:00:02.000\nHello\nXin chào"));
    assert!(partial
        .contains("00:00:01.000 --> 09:00:00.000\nGenerating bilingual subtitles, please reload"));
    assert!(!partial.contains("Google Translate rate limit reached"));
    super::finish_translation_job(&job_key);
    drop(cancellation);

    let final_path =
        super::configured_bilingual_subtitle_path(&fixture.state, &media, "en", "vi", "srt");
    std::fs::create_dir_all(final_path.parent().unwrap()).unwrap();
    std::fs::write(
        &final_path,
        "1\n00:00:01,000 --> 00:00:02,000\nHello\nXin chào\n",
    )
    .unwrap();
    let response =
        super::translated_subtitle_stream_response(&fixture.state, &media, "en", "vi", "vtt").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/vtt; charset=utf-8"
    );
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body = String::from_utf8(body.to_vec()).unwrap();
    assert!(body.starts_with("WEBVTT\n\n"));
    assert!(body.contains("00:00:01.000 --> 00:00:02.000\nHello\nXin chào"));
    assert!(!body.contains("Google Translate rate limit reached. Wait a while and try again."));
}

#[tokio::test]
async fn plex_translated_subtitle_stream_marks_an_empty_checkpoint_like_a_partial_translation() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    std::fs::write(
        fixture.root.join("media/Demo.en.srt"),
        "1\n00:00:01,000 --> 00:00:02,000\nHello\n\n",
    )
    .unwrap();
    let checkpoint =
        super::configured_bilingual_subtitle_path(&fixture.state, &media, "en", "vi", "vtt");
    let checkpoint = std::path::PathBuf::from(format!("{}.part", checkpoint.to_string_lossy()));
    std::fs::create_dir_all(checkpoint.parent().unwrap()).unwrap();
    std::fs::write(&checkpoint, "WEBVTT\n\n").unwrap();

    let job_key = super::bilingual_translation_job_key(&media, "en", "vi");
    let cancellation = super::start_translation_job(job_key.clone(), media.id.clone(), true)
        .expect("test should reserve the generation job to avoid network translation");
    let response =
        super::translated_subtitle_stream_response(&fixture.state, &media, "en", "vi", "vtt").await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body = String::from_utf8(body.to_vec()).unwrap();
    assert!(body.contains("Generating bilingual subtitles, please reload"));
    assert!(body.contains("00:00:00.000 --> 09:00:00.000"));
    super::finish_translation_job(&job_key);
    drop(cancellation);
}

#[test]
fn stopping_playback_cancels_stream_translation_but_preserves_explicit_preparation() {
    let media_id = format!("test-{}", NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed));
    let streaming =
        super::start_translation_job(format!("{media_id}.stream"), media_id.clone(), false)
            .unwrap();
    let prepared =
        super::start_translation_job(format!("{media_id}.prepared"), media_id.clone(), true)
            .unwrap();
    super::cancel_streaming_translation_jobs(&media_id);
    assert!(streaming.load(std::sync::atomic::Ordering::Acquire));
    assert!(!prepared.load(std::sync::atomic::Ordering::Acquire));
    super::finish_translation_job(&format!("{media_id}.stream"));
    super::finish_translation_job(&format!("{media_id}.prepared"));
}

#[tokio::test]
async fn plex_stopped_timeline_cancels_streaming_subtitle_generation() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let job_key = format!("{}.stream", media.path.display());
    let cancellation =
        super::start_translation_job(job_key.clone(), media.id.clone(), false).unwrap();
    let rating_key = super::plex_rating_key(&media);
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/:/timeline?ratingKey={rating_key}&time=2000&duration=10000&state=stopped"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(cancellation.load(std::sync::atomic::Ordering::Acquire));
    super::finish_translation_job(&job_key);
}

#[tokio::test]
async fn embedded_text_subtitle_can_be_selected_as_translation_source() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    fixture.state.media_info.lock().unwrap().insert(
        media.id.clone(),
        serde_json::json!({
            "media":{"track":[{"@type":"Text","StreamOrder":"2","Format":"UTF-8","Language":"eng"}]}
        }),
    );
    let response = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/translated-subtitle")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "id": demo_nav(), "stream_id":3,
                        "first_language":"en", "second_language":"vi", "prepared":true
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let message = String::from_utf8(
        to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(message.contains("Embedded subtitles could not be read"));
}

#[tokio::test]
async fn unprepared_subtitle_requests_are_rejected_without_creating_output() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let output =
        super::configured_bilingual_subtitle_path(&fixture.state, &media, "en", "vi", "srt");
    let response = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/translated-subtitle")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "id": demo_nav(), "stream_id":3,
                        "first_language":"en", "second_language":"vi", "prepared":false
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(!output.exists());
}

#[tokio::test]
async fn web_translation_progress_reports_staged_cues_and_completed_srt() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let checkpoint = super::configured_bilingual_subtitle_path(&fixture.state, &media, "en", "vi", "vtt");
    let checkpoint = std::path::PathBuf::from(format!("{}.part", checkpoint.to_string_lossy()));
    std::fs::create_dir_all(checkpoint.parent().unwrap()).unwrap();
    std::fs::write(
        &checkpoint,
        "WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHello\nXin chào\n\n",
    )
    .unwrap();
    super::write_subtitle_source_marker(&checkpoint, "test-source", Some("stream:7"), Some(1))
        .await
        .unwrap();
    let request = || {
        Request::builder()
            .method(Method::POST)
            .uri("/web/translation-progress")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::json!({
                    "id": demo_nav(), "stream_id":0,
                    "first_language":"en", "second_language":"vi",
                    "source_key":"stream:7", "total_cues":1
                })
                .to_string(),
            ))
            .unwrap()
    };
    let response = fixture.app.clone().oneshot(request()).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let progress: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(progress["completed"], 1);
    assert_eq!(progress["total"], 1);
    assert_eq!(progress["percent"], 100);
    assert_eq!(progress["complete"], false);

    let final_path = super::configured_bilingual_subtitle_path(&fixture.state, &media, "en", "vi", "srt");
    std::fs::create_dir_all(final_path.parent().unwrap()).unwrap();
    std::fs::write(
        &final_path,
        "1\n00:00:01,000 --> 00:00:02,000\nHello\nXin chào\n",
    )
    .unwrap();
    super::write_subtitle_source_marker(&final_path, "test-source", Some("stream:7"), Some(1))
        .await
        .unwrap();
    let response = fixture.app.clone().oneshot(request()).await.unwrap();
    let progress: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(progress["percent"], 100);
    assert_eq!(progress["complete"], true);
}

#[tokio::test]
async fn single_language_translations_are_listed_and_served() {
    let fixture = fixture();
    fixture.config.lock().unwrap().metadata_storage = "config".to_owned();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let path = super::configured_single_subtitle_path(&fixture.state, &media, "es", "srt");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "1\n00:00:01,000 --> 00:00:02,000\nHola\n").unwrap();

    let payload = watch_json(&fixture.app, &demo_nav()).await;
    let translated = subtitle_track_label(&payload, "Translated: Spanish")
        .expect("the player must offer the generated translation");
    let url = translated["url"].as_str().unwrap();
    assert!(url.contains("translated=es"), "{url}");

    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/web/subtitle?id={}&translated=es", demo_nav()),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body =
        String::from_utf8(to_bytes(response.into_body(), usize::MAX).await.unwrap().to_vec()).unwrap();
    assert!(body.contains("Hola"), "{body}");
    assert!(!body.contains("Hello"), "{body}");

    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/web/subtitle?id={}&translated=../../x", demo_nav()),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    let response = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/translation-progress")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "id": demo_nav(),
                        "first_language": "en",
                        "second_language": "es",
                        "single_language": true,
                        "total_cues": 1
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let progress: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(progress["complete"], true);
    assert_eq!(progress["percent"], 100);
}

#[test]
fn storage_copy_keeps_single_subtitles_in_the_mid_object_directory() {
    let fixture = fixture();
    fixture.state.config.lock().unwrap().metadata_storage = "config".to_owned();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let source = super::configured_single_subtitle_path(&fixture.state, &media, "sv", "srt");
    std::fs::create_dir_all(source.parent().unwrap()).unwrap();
    std::fs::write(&source, b"1\n00:00:01,000 --> 00:00:02,000\nHej\n").unwrap();

    super::copy_metadata_storage(&fixture.state, "config", "media").unwrap();

    fixture.state.config.lock().unwrap().metadata_storage = "media".to_owned();
    let destination = super::configured_single_subtitle_path(&fixture.state, &media, "sv", "srt");
    let mid = crate::media_store::short_id(&media.id);
    assert_eq!(
        destination,
        media
            .path
            .parent()
            .unwrap()
            .join(".hbgr/objects")
            .join(&mid)
            .join("sv.srt")
    );
    assert!(
        destination.is_file(),
        "the translation must move into the media object directory"
    );
    assert!(
        !media.path.parent().unwrap().join("Demo.sv.srt").exists(),
        "a subtitle must never be written beside the media file"
    );
    assert!(source.is_file(), "the config copy is kept");
}

#[tokio::test]
async fn plex_metadata_and_selection_expose_configured_bilingual_track() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    fixture.config.lock().unwrap().metadata_storage = "config".to_owned();
    let translated_id = super::plex_translated_subtitle_id(&media, "en", "vi");
    let metadata = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1",
        Body::empty(),
    )
    .await;
    let metadata: serde_json::Value =
        serde_json::from_slice(&to_bytes(metadata.into_body(), usize::MAX).await.unwrap()).unwrap();
    let streams = metadata["MediaContainer"]["Metadata"][0]["Media"][0]["Part"][0]["Stream"]
        .as_array()
        .unwrap();
    let generate = streams
        .iter()
        .find(|stream| stream["id"] == translated_id)
        .expect("pending bilingual stream should be offered before generation");
    assert_eq!(generate["displayTitle"], "English + Vietnamese (generate)");
    assert_eq!(generate["extendedDisplayTitle"], "SRT External • Generate");
    assert_eq!(generate["codec"], "srt");
    assert_eq!(generate["language"], "English");
    assert_eq!(generate["languageCode"], "eng");
    assert_eq!(generate["languageTag"], "en");
    assert_eq!(generate["pending"], true);
    assert_eq!(generate["selected"], false);

    let saved_path =
        super::configured_bilingual_subtitle_path(&fixture.state, &media, "en", "vi", "srt");
    std::fs::create_dir_all(saved_path.parent().unwrap()).unwrap();
    std::fs::write(
        &saved_path,
        "1\n00:00:01,000 --> 00:00:02,000\nHello\nXin chào\n",
    )
    .unwrap();
    let metadata = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1",
        Body::empty(),
    )
    .await;
    let metadata: serde_json::Value =
        serde_json::from_slice(&to_bytes(metadata.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert!(
        metadata["MediaContainer"]["Metadata"][0]["Media"][0]["Part"][0]["Stream"]
            .as_array()
            .unwrap()
            .iter()
            .any(|stream| stream["id"] == translated_id && stream["external"] == true)
    );
    let selection = send(
        &fixture.app,
        Method::PUT,
        &format!(
            "/library/parts/{}?subtitleStreamID={translated_id}",
            fixture.part_id
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(selection.status(), StatusCode::OK);
}

#[tokio::test]
async fn library_media_view_starts_with_flat_cover_cards_and_progress() {
    let fixture = fixture();
    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/library?library=0",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let card = &payload["items"][0];
    assert_eq!(card["title"], "Demo");
    assert_eq!(card["kind"], "media");
    assert!(card["cover"]
        .to_string()
        .contains(&format!(
            "/api/artwork/media/{}/cover",
            crate::media_store::short_id("1-1")
        )));
    let movie_nav = crate::media_store::short_id("1-1");
    assert_eq!(card["href"], format!("/?id={movie_nav}"));
    assert_eq!(card["progress"], 0.0);
    assert_eq!(card["actions"]["watched"], true);
    assert_eq!(card["actions"]["removeFromContinue"], false);
}

#[tokio::test]
async fn web_library_combines_multiple_folders_and_streams_from_the_selected_folder() {
    let fixture = fixture();
    let second_root = fixture.root.join("second-media");
    std::fs::create_dir_all(&second_root).unwrap();
    let second_path = second_root.join("Second.mkv");
    std::fs::write(&second_path, b"second-folder-media").unwrap();
    fixture.config.lock().unwrap().libraries[0]
        .folders
        .push(second_root);

    let mut media = fixture.state.media.read().unwrap().as_ref().clone();
    media.push(Media {
        id: "1-2".to_owned(),
        title: "Second Folder Movie".to_owned(),
        path: second_path,
        size: 19,
        container: "mkv".to_owned(),
        mime: "video/x-matroska".to_owned(),
        metadata_revision: 0,
        modified_at: 0,
    });
    *fixture.state.media.write().unwrap() = Arc::new(media);

    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/library?library=0",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let items = payload["items"].as_array().unwrap();
    let second = items
        .iter()
        .find(|item| item["title"] == "Second Folder Movie")
        .expect("second-folder media in the grid");
    assert_eq!(second["folder"], 1);
    assert!(second["href"].to_string().contains("folder=1&"));

    let second_nav = crate::media_store::short_id("1-2");
    let (status, watch) = web_json_response(
        &fixture.app,
        &format!("/api/web/watch?id={second_nav}&library=0&folder=1"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        watch["player"]["streamUrl"],
        format!("/web/stream?id={second_nav}")
    );

    let watched = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/watch-action")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    format!(r#"{{"id":"{second_nav}","action":"watched"}}"#),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(watched.status(), StatusCode::NO_CONTENT);
    let progress = send(
        &fixture.app,
        Method::GET,
        &format!("/web/progress?id={second_nav}"),
        Body::empty(),
    )
    .await;
    let progress: serde_json::Value =
        serde_json::from_slice(&to_bytes(progress.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(progress["watched"], true);

    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/web/stream?id={second_nav}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        to_bytes(response.into_body(), usize::MAX).await.unwrap(),
        "second-folder-media"
    );
}

#[tokio::test]
async fn web_tv_library_lists_and_navigates_shows_from_all_folders() {
    let fixture = tv_fixture();
    let second_root = fixture.root.join("second-media");
    let second_path = second_root.join("Another Show/Season 01/Another.Show.S01E01.Pilot.mkv");
    std::fs::create_dir_all(second_path.parent().unwrap()).unwrap();
    std::fs::write(&second_path, b"second-folder-episode").unwrap();
    fixture.config.lock().unwrap().libraries[0]
        .folders
        .push(second_root);

    let mut media = fixture.state.media.read().unwrap().as_ref().clone();
    let mut episode = media[0].clone();
    episode.id = "tv-second".to_owned();
    episode.title = "Another Pilot".to_owned();
    episode.path = second_path;
    episode.size = 21;
    media.push(episode);
    *fixture.state.media.write().unwrap() = Arc::new(media);

    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/library?library=0",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let items = payload["items"].as_array().unwrap();
    let show = items
        .iter()
        .find(|item| item["title"] == "Another Show")
        .expect("show from the second folder");
    assert_eq!(show["kind"], "show");
    assert!(show["href"].to_string().contains("folder=1&"));
    assert!(show["href"].to_string().contains("view=show"));
    assert!(show["unwatched"].is_number());

    let show_id = super::metadata_records::show_id_for(1, std::path::Path::new("Another Show"));
    let (status, payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/show?id={show_id}&view=season&season=1"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let season = payload["seasons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|season| season["number"] == 1)
        .expect("season 1");
    assert_eq!(season["title"], "Season 1");
    assert!(season["episodes"].as_array().unwrap().iter().any(|episode| {
        episode["artwork"]
            .as_str()
            .is_some_and(|artwork| artwork.contains("/api/artwork/episode/"))
    }));
    let show_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/show.js", Body::empty()).await,
    )
    .await;
    assert!(show_js.contains("data-season-tab"));
    assert!(show_js.contains("view=season"));
    assert!(!show_js.contains("&path="));
}

#[tokio::test]
async fn tv_season_navigation_renders_episode_cover_cards() {
    let fixture = tv_fixture();
    let show_id = super::metadata_records::show_id_for(1, std::path::Path::new("Example Show"));
    let (status, payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/show?id={show_id}&view=season&season=1"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let season = payload["seasons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|season| season["number"] == 1)
        .expect("season 1");
    let episodes = season["episodes"].as_array().unwrap();
    let pilot = episodes
        .iter()
        .find(|episode| episode["title"] == "Pilot")
        .expect("Pilot episode");
    assert_eq!(
        pilot["artwork"],
        format!("/api/artwork/episode/{}", crate::media_store::short_id("tv-0"))
    );
    assert_eq!(pilot["number"], 1);
    assert!(episodes.iter().any(|episode| episode["title"] == "Next"));

    let show_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/show.js", Body::empty()).await,
    )
    .await;
    assert!(show_js.contains("show-episode-thumb"));
    assert!(show_js.contains("show-episode-card"));
    assert!(show_js.contains("No artwork for"));
    assert!(show_js.contains("data-spa-link"));
    let styles = body_string(
        send(&fixture.app, Method::GET, "/web/styles.css", Body::empty()).await,
    )
    .await;
    assert!(styles.contains("aspect-ratio: 16 / 9"));
}

#[tokio::test]
async fn hbweb_episode_uses_tmdb_details_still_and_show_banner() {
    let fixture = tv_fixture();
    let show_root = fixture.root.join("media/Example Show");
    let episode_path = show_root.join("Season 01/Example.Show.S01E01.Pilot.mkv");
    assert_eq!(
        super::tv_episode_show_directory(&show_root, &episode_path),
        Some(show_root.clone())
    );
    let season_dir = fixture.root.join("media/Example Show/Season 01");
    let episode_dir = season_dir.join(".hbgr/episodes");
    std::fs::create_dir_all(&episode_dir).unwrap();
    std::fs::write(episode_dir.join("s01e01.jpg"), b"episode still").unwrap();
    // Episode facts live in the show record; the still stays a file object.
    let root = fixture.root.join("media");
    let show_directory = root.join("Example Show");
    let mut record = super::metadata_records::ShowRecord::new(
        super::metadata_records::show_id_for(1, std::path::Path::new("Example Show")),
        "Example Show".to_owned(),
    );
    record.tmdb_id = Some(4242);
    let fact = record.ensure_episode(1, 1);
    fact.title = Some("TMDB Episode Title".to_owned());
    fact.overview = Some("TMDB episode summary".to_owned());
    super::metadata_records::write_show_record(
        &fixture.state,
        1,
        &root,
        &show_directory,
        &record,
    )
    .unwrap();
    let show_artwork = fixture.root.join("media/Example Show/.hbgr");
    std::fs::create_dir_all(&show_artwork).unwrap();
    std::fs::write(show_artwork.join("banner.jpg"), b"show banner").unwrap();

    let show_id = super::metadata_records::show_id_for(1, std::path::Path::new("Example Show"));
    let (status, payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/show?id={show_id}&view=season&season=1"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let season = payload["seasons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|season| season["number"] == 1)
        .expect("season 1");
    let pilot = season["episodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|episode| episode["number"] == 1)
        .expect("episode 1");
    assert_eq!(pilot["title"], "TMDB Episode Title");
    assert_eq!(
        pilot["artwork"],
        format!("/api/artwork/episode/{}", crate::media_store::short_id("tv-0"))
    );

    let payload = watch_json(&fixture.app, &crate::media_store::short_id("tv-0")).await;
    assert_eq!(payload["watch"]["title"], "TMDB Episode Title");
    assert_eq!(payload["watch"]["synopsis"], "TMDB episode summary");

    let banner_response = send(
        &fixture.app,
        Method::GET,
        &format!(
            "/api/artwork/media/{}/banner",
            crate::media_store::short_id("tv-0")
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(banner_response.status(), StatusCode::OK);
    let banner = to_bytes(banner_response.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(banner.as_ref(), b"show banner");

    let still_response = send(
        &fixture.app,
        Method::GET,
        &format!(
            "/api/artwork/episode/{}",
            crate::media_store::short_id("tv-0")
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(still_response.status(), StatusCode::OK);
    let still = to_bytes(still_response.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(still.as_ref(), b"episode still");
}

#[tokio::test]
async fn hbweb_episode_metadata_and_still_use_config_storage() {
    let fixture = tv_fixture();
    fixture.config.lock().unwrap().metadata_storage = "config".to_owned();
    let root = fixture.root.join("media");
    let media = super::media_snapshot(&fixture.state)
        .iter()
        .find(|media| media.id == "tv-0")
        .unwrap()
        .clone();
    // The show record carries the episode facts; the config object directory
    // beside it carries the still.
    let show_directory = root.join("Example Show");
    let mut record =
        super::metadata_records::read_show_record(&fixture.state, 1, &root, &show_directory)
            .unwrap_or_else(|| {
                super::metadata_records::ShowRecord::new(
                    super::metadata_records::show_id_for(
                        1,
                        std::path::Path::new("Example Show"),
                    ),
                    "Example Show".to_owned(),
                )
            });
    record.tmdb_id = Some(42);
    let fact = record.ensure_episode(1, 1);
    fact.title = Some("Config Episode Title".to_owned());
    fact.overview = Some("Config episode summary".to_owned());
    fact.still_path = Some("/still.jpg".to_owned());
    fact.fetched = true;
    super::metadata_records::write_show_record(
        &fixture.state,
        1,
        &root,
        &show_directory,
        &record,
    )
    .unwrap();
    let key = super::database_media_key(1, &media.id);
    let artwork_dir = super::config_metadata_sidecar_path(&fixture.state, &key)
        .parent()
        .unwrap()
        .to_path_buf();
    std::fs::create_dir_all(&artwork_dir).unwrap();
    std::fs::write(artwork_dir.join("episode.jpg"), b"config episode still").unwrap();

    let payload = watch_json(&fixture.app, &crate::media_store::short_id("tv-0")).await;
    assert_eq!(payload["watch"]["title"], "Config Episode Title");
    assert_eq!(payload["watch"]["synopsis"], "Config episode summary");

    let still_response = send(
        &fixture.app,
        Method::GET,
        &format!(
            "/api/artwork/episode/{}",
            crate::media_store::short_id("tv-0")
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(still_response.status(), StatusCode::OK);
    let still = to_bytes(still_response.into_body(), usize::MAX)
        .await
        .unwrap();
    assert_eq!(still.as_ref(), b"config episode still");
}

#[tokio::test]
async fn tv_records_travel_with_the_media_directory() {
    // @rules.harbinger.media_sidecars_portable: in media mode the normalized
    // records are files beside the media, so copying the media directory to a
    // fresh host restores the match and episode facts without a database.
    let fixture = tv_fixture();
    fixture.config.lock().unwrap().metadata_storage = "media".to_owned();
    let root = fixture.root.join("media");
    let show_directory = root.join("Example Show");
    let mut record = super::metadata_records::ShowRecord::new(
        super::metadata_records::show_id_for(1, std::path::Path::new("Example Show")),
        "Example Show".to_owned(),
    );
    record.tmdb_id = Some(4242);
    record.overview = "A portable show.".to_owned();
    record.ensure_episode(1, 1).title = Some("Pilot".to_owned());
    super::metadata_records::write_show_record(
        &fixture.state,
        1,
        &root,
        &show_directory,
        &record,
    )
    .unwrap();
    let media = super::media_snapshot(&fixture.state)
        .iter()
        .find(|media| media.id == "tv-0")
        .unwrap()
        .clone();
    super::metadata_records::write_episode_record(
        &fixture.state,
        1,
        &root,
        &media,
        &super::metadata_records::EpisodeRecord {
            version: super::metadata_records::RECORD_VERSION,
            show_id: record.show_id.clone(),
            season: 1,
            number: 1,
            overrides: None,
            technical: Some(serde_json::json!({
                "media": {"track": [{"@type": "General", "Duration": "1200"}]}
            })),
        },
    )
    .unwrap();

    // The record files live inside the media tree.
    assert!(show_directory.join(".hbgr/show.json").is_file());
    assert!(media
        .path
        .parent()
        .unwrap()
        .join(".hbgr/episodes/s01e01.json")
        .is_file());

    // Copy the show tree to a fresh location: the records come along and
    // parse back without any host-local state.
    let temp = tempfile::tempdir().unwrap();
    let fresh_show = temp.path().join("Example Show");
    super::copy_sidecar_tree(&show_directory, &fresh_show).unwrap();
    let copied = super::metadata_records::read_media_show_record(&fresh_show)
        .expect("the show record travels with the media directory");
    assert_eq!(copied.tmdb_id, Some(4242));
    assert_eq!(copied.overview, "A portable show.");
    assert_eq!(
        copied
            .episode(1, 1)
            .and_then(|fact| fact.title.as_deref()),
        Some("Pilot")
    );
    let copied_episode =
        fresh_show.join("Season 01/.hbgr/episodes/s01e01.json");
    let episode_record = std::fs::read_to_string(copied_episode).unwrap();
    let episode_record: serde_json::Value = serde_json::from_str(&episode_record).unwrap();
    assert_eq!(episode_record["technical"]["media"]["track"][0]["Duration"], "1200");
}

#[tokio::test]
async fn flat_tv_files_still_navigate_as_show_season_and_episode() {
    let fixture = tv_fixture();
    let file_names = [
        "04 Episode 3 - Tales of the Gold Monkey 1982  -Türkçe Altyazılı-D3A1oEjHlyM.mkv",
        "05 Episode 4 - Tales of the Gold Monkey 1982  -Türkçe Altyazılı-m-pfIkToDtE.mkv",
    ];
    {
        let mut media = fixture.state.media.write().unwrap();
        let mut flat_media = media.as_ref().clone();
        for (item, file_name) in flat_media.iter_mut().zip(file_names) {
            let flat_path = fixture.root.join("media/Example Show").join(file_name);
            std::fs::write(&flat_path, b"0123456789abcdef").unwrap();
            item.path = flat_path;
        }
        *media = Arc::new(flat_media);
    }
    assert!(super::media_snapshot(&fixture.state).iter().all(|media| {
        media.path.parent() == Some(fixture.root.join("media/Example Show").as_path())
    }));
    assert!(super::media_snapshot(&fixture.state).iter().all(|media| {
        super::tv_season_number(&fixture.root.join("media"), &media.path) == Some(1)
    }));

    let show_id = super::metadata_records::show_id_for(1, std::path::Path::new("Example Show"));
    let (status, show_payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/show?id={show_id}&view=show"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let season_numbers: Vec<u64> = show_payload["seasons"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|season| season["number"].as_u64())
        .collect();
    assert_eq!(season_numbers, vec![1]);

    let (status, season_payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/show?id={show_id}&view=season&season=1"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let season = season_payload["seasons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|season| season["number"] == 1)
        .expect("season 1");
    let episodes = season["episodes"].as_array().unwrap();
    let titles: Vec<&str> = episodes
        .iter()
        .filter_map(|episode| episode["title"].as_str())
        .collect();
    assert!(
        titles
            .iter()
            .any(|title| title.contains("Tales of the Gold Monkey 1982")),
        "{titles:?}"
    );
    let numbers: Vec<u64> = episodes
        .iter()
        .filter_map(|episode| episode["number"].as_u64())
        .collect();
    assert_eq!(numbers, vec![3, 4]);
    assert!(episodes.iter().all(|episode| episode["artwork"]
        .as_str()
        .is_some_and(|artwork| artwork.contains("/api/artwork/episode/"))));

    // The episode is addressed by id; a flat-layout episode still renders its
    // player data.
    let payload = watch_json(&fixture.app, &crate::media_store::short_id("tv-0")).await;
    assert!(payload["player"]["streamUrl"]
        .as_str()
        .unwrap()
        .contains("id="));
    assert!(payload["watch"]["title"]
        .as_str()
        .unwrap()
        .contains("Tales of the Gold Monkey"));
}

#[tokio::test]
async fn show_sidecar_stores_show_metadata_without_a_representative_episode_path() {
    let fixture = tv_fixture();
    let media = super::media_snapshot(&fixture.state)[0].clone();
    let folder = fixture.root.join("media");
    let show_directory = folder.join("Example Show");
    let metadata = serde_json::json!({
        "id": 42,
        "overview": "Show overview",
        "first_air_date": "1982-09-22",
        "number_of_seasons": 1,
        "number_of_episodes": 22
    });
    super::store_metadata_sidecar(
        &folder,
        &show_directory,
        "Tales of the Gold Monkey",
        &media,
        &metadata,
    )
    .await
    .unwrap();

    let sidecar = std::fs::read(show_directory.join(".hbgr/data.json")).unwrap();
    let sidecar: serde_json::Value = serde_json::from_slice(&sidecar).unwrap();
    assert_eq!(sidecar["title"], "Tales of the Gold Monkey");
    assert_eq!(sidecar["metadata_json"]["number_of_episodes"], 22);
    assert!(sidecar.get("media_path").is_none());
    assert!(sidecar.get("season").is_none());
    assert!(sidecar.get("episode").is_none());
    assert!(sidecar.get("technical").is_none());
}

#[tokio::test]
async fn tv_show_cards_display_the_season_count() {
    let fixture = tv_fixture();
    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/library?library=0",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let card = payload["items"][0].clone();
    assert_eq!(card["kind"], "show");
    assert_eq!(card["title"], "Example Show");
    assert_eq!(card["subtitle"], "1 season");
    assert!(card["actions"]["metadata"].is_object());
    // The Fix Match dialog ships in the client card module.
    let cards_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/cards.js", Body::empty()).await,
    )
    .await;
    assert!(cards_js.contains("/web/tv-match/search"));
}

#[tokio::test]
async fn home_page_renders_the_fix_match_dialog_for_home_card_actions() {
    let fixture = tv_fixture();
    // Home cards carry the fix-match action in JSON; the client card module
    // renders the Fix Match button and the shared dialog.
    let home = send(&fixture.app, Method::GET, "/api/web/home", Body::empty()).await;
    assert_eq!(home.status(), StatusCode::OK);
    let home: serde_json::Value = serde_json::from_slice(
        &to_bytes(home.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let shelves: Vec<&serde_json::Value> = home["continueWatching"]
        .as_array()
        .unwrap()
        .iter()
        .chain(home["recentlyAdded"].as_array().unwrap().iter())
        .collect();
    assert!(
        shelves.iter().any(|card| {
            card["actions"]["metadata"].is_object()
                && card["actions"]["metadata"]["library"] == 0
                && card["kind"] == "tv"
        }),
        "a home card exposes the fix match action"
    );
    let tv_cards: Vec<&serde_json::Value> =
        shelves.iter().copied().filter(|card| card["kind"] == "tv").collect();
    assert!(!tv_cards.is_empty());
    assert!(
        tv_cards.iter().all(|card| card["cover"]
            .as_str()
            .is_some_and(|cover| cover.contains("group=1"))),
        "Home TV cards use the series poster, not per-episode stills"
    );

    let cards_js = send(&fixture.app, Method::GET, "/web/views/cards.js", Body::empty()).await;
    assert_eq!(cards_js.status(), StatusCode::OK);
    let cards_js = body_string(cards_js).await;
    assert!(cards_js.contains("tv-fix-match-dialog"));
    assert!(cards_js.contains("tv-fix-match-search"));
    assert!(cards_js.contains("data-fix-match"));
    assert!(cards_js.contains("!fixMatchDialog ||"));
    // The detail page's h1 can be a combined "Author - Title" heading, so the
    // match dialog prefills from the article's clean data-title instead.
    assert!(cards_js.contains("detail?.dataset.title?.trim()"));
}

#[tokio::test]
async fn home_page_search_returns_matching_media_and_empty_state() {
    let fixture = fixture();
    // The shell keeps the global search input; the results come from the
    // home JSON contract.
    let shell = send(&fixture.app, Method::GET, "/", Body::empty()).await;
    assert_eq!(shell.status(), StatusCode::OK);
    let shell = body_string(shell).await;
    assert!(shell.contains("Search all media"));
    assert!(shell.contains("id=\"global-media-search\""));
    assert!(!shell.contains("<h1>Home</h1>"));
    assert!(
        shell.find("class=\"global-topbar\"").unwrap()
            < shell.find("<aside class=\"sidebar\">").unwrap()
    );
    assert!(shell.find("<aside class=\"sidebar\">").unwrap() < shell.find("<main").unwrap());

    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/home?search=Demo",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    assert_eq!(payload["search"]["query"], "Demo");
    let results = payload["search"]["results"].as_array().unwrap();
    assert!(results.iter().any(|item| item["path"] == "Demo.mkv"));

    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/home?search=not-a-real-title",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    assert!(payload["search"]["results"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn web_search_endpoint_returns_results_for_live_search() {
    let fixture = fixture();
    let (status, payload) = web_json_response(
        &fixture.app,
        "/api/web/search?query=Demo",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["query"], "Demo");
    let results = payload["results"].as_array().unwrap();
    assert!(!results.is_empty());
    let card = results
        .iter()
        .find(|item| item["title"] == "Demo")
        .expect("Demo movie in search results");
    let mid = crate::media_store::short_id("1-1");
    assert_eq!(card["mediaId"], mid);
    assert_eq!(card["href"], format!("/?id={mid}"));
    assert!(card["path"].as_str().unwrap().contains("Demo.mkv"));
    // An empty query answers an empty result list, and the retired HTML
    // fragment route is gone.
    let (status, empty) = web_json_response(&fixture.app, "/api/web/search?query=").await;
    assert_eq!(status, StatusCode::OK);
    assert!(empty["results"].as_array().unwrap().is_empty());
    let legacy = send(
        &fixture.app,
        Method::GET,
        "/web/search?query=Demo",
        Body::empty(),
    )
    .await;
    assert_eq!(legacy.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn web_media_library_deduplicates_the_same_canonical_file() {
    let fixture = fixture();
    let mut media = fixture.state.media.read().unwrap().as_ref().clone();
    media.push(media[0].clone());
    *fixture.state.media.write().unwrap() = Arc::new(media);

    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/library?library=0",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    assert_eq!(payload["items"].as_array().unwrap().len(), 1);
    assert!(payload["breadcrumbs"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn tv_episode_breadcrumbs_link_back_to_season_and_show() {
    let fixture = tv_fixture();
    let show_id = super::metadata_records::show_id_for(1, std::path::Path::new("Example Show"));
    let payload = watch_json(&fixture.app, &crate::media_store::short_id("tv-0")).await;
    let crumbs = payload["breadcrumbs"].as_array().unwrap();
    assert_eq!(crumbs.len(), 2, "{crumbs:?}");
    let show_href = format!("/?id={show_id}&view=show");
    let season_href = format!("/?id={show_id}&view=season&season=1");
    assert_eq!(crumbs[0]["label"], "Example Show");
    assert_eq!(crumbs[0]["href"], show_href);
    assert_eq!(crumbs[1]["label"], "Season 01");
    assert_eq!(crumbs[1]["href"], season_href);
    assert!(!crumbs.iter().any(|crumb| crumb["href"]
        .as_str()
        .is_some_and(|href| href.contains("episode="))));

    for (uri, season) in [
        (format!("/api/web/show?id={show_id}&view=show"), None),
        (format!("/api/web/show?id={show_id}&view=season&season=1"), Some(1)),
    ] {
        let response = send(&fixture.app, Method::GET, &uri, Body::empty()).await;
        assert_eq!(response.status(), StatusCode::OK, "{uri} season={season:?}");
    }
    let watch_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/watch.js", Body::empty()).await,
    )
    .await;
    assert!(watch_js.contains("watch-breadcrumb"));
    assert!(watch_js.contains("\"breadcrumb\""));
}

#[tokio::test]
async fn tv_breadcrumbs_derive_the_season_from_the_selected_episode() {
    let fixture = tv_fixture();
    let show_id = super::metadata_records::show_id_for(1, std::path::Path::new("Example Show"));
    let payload = watch_json(&fixture.app, &crate::media_store::short_id("tv-0")).await;
    let crumbs = payload["breadcrumbs"].as_array().unwrap();
    let hrefs: Vec<&str> = crumbs.iter().filter_map(|crumb| crumb["href"].as_str()).collect();
    assert!(hrefs.contains(&format!("/?id={show_id}&view=show").as_str()));
    assert!(hrefs.contains(&format!("/?id={show_id}&view=season&season=1").as_str()));
    assert!(!crumbs.iter().any(|crumb| crumb["href"]
        .as_str()
        .is_some_and(|href| href.contains("episode="))));
}

#[tokio::test]
async fn tv_breadcrumbs_preserve_the_selected_library_folder() {
    let fixture = tv_fixture();
    let second_root = fixture.root.join("second-media");
    let episode_relative = "Another Show/Season 01/Another.Show.S01E01.Pilot.mkv";
    let second_path = second_root.join(episode_relative);
    std::fs::create_dir_all(second_path.parent().unwrap()).unwrap();
    std::fs::write(&second_path, b"second-folder-episode").unwrap();
    fixture.config.lock().unwrap().libraries[0]
        .folders
        .push(second_root);
    let mut media = fixture.state.media.read().unwrap().as_ref().clone();
    let mut episode = media[0].clone();
    episode.id = "tv-second".to_owned();
    episode.path = second_path;
    media.push(episode);
    *fixture.state.media.write().unwrap() = Arc::new(media);

    let show_id = super::metadata_records::show_id_for(1, std::path::Path::new("Another Show"));
    let payload = watch_json(&fixture.app, &crate::media_store::short_id("tv-second")).await;
    let crumbs = payload["breadcrumbs"].as_array().unwrap();
    let labels: Vec<&str> = crumbs.iter().filter_map(|crumb| crumb["label"].as_str()).collect();
    assert_eq!(labels, vec!["Another Show", "Season 01"]);
    assert!(crumbs
        .iter()
        .all(|crumb| crumb["href"]
            .as_str()
            .is_some_and(|href| href.starts_with("/?id="))));
    let show_href = format!("/?id={show_id}&view=show");
    let season_href = format!("/?id={show_id}&view=season&season=1");
    assert_eq!(crumbs[0]["href"], show_href);
    assert_eq!(crumbs[1]["href"], season_href);
    for uri in [
        format!("/api/web/show?id={show_id}&view=show"),
        format!("/api/web/show?id={show_id}&view=season&season=1"),
    ] {
        let (status, payload) = web_json_response(&fixture.app, &uri).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        assert_eq!(payload["show"]["title"], "Another Show");
    }
}

#[tokio::test]
async fn tv_show_view_places_show_description_above_the_library_items() {
    let fixture = tv_fixture();
    let root = fixture.root.join("media");
    let show_directory = root.join("Example Show");
    let mut record = super::metadata_records::ShowRecord::new(
        super::metadata_records::show_id_for(1, std::path::Path::new("Example Show")),
        "Example Show".to_owned(),
    );
    record.tmdb_id = Some(42);
    record.overview = "A show description".to_owned();
    super::metadata_records::write_show_record(
        &fixture.state,
        1,
        &root,
        &show_directory,
        &record,
    )
    .unwrap();

    let show_id = super::metadata_records::show_id_for(1, std::path::Path::new("Example Show"));
    let (status, payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/show?id={show_id}&view=show"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["show"]["summary"], "A show description");
    let show_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/show.js", Body::empty()).await,
    )
    .await;
    let hero = show_js.find("show-hero-synopsis").expect("hero synopsis markup");
    let explorer = show_js.find("id=\"show-explorer\"").expect("explorer markup");
    assert!(hero < explorer, "show description sits above the season/episode explorer");
}

#[tokio::test]
async fn tv_episode_view_uses_episode_description_in_the_shared_card_location() {
    let fixture = tv_fixture();
    // The show record carries the show, season, and episode descriptions;
    // the episode view shows the episode's own.
    let root = fixture.root.join("media");
    let show_directory = root.join("Example Show");
    let mut record = super::metadata_records::ShowRecord::new(
        super::metadata_records::show_id_for(1, std::path::Path::new("Example Show")),
        "Example Show".to_owned(),
    );
    record.tmdb_id = Some(42);
    record.overview = "A show description".to_owned();
    let season = record.ensure_season(1);
    season.overview = "A season description".to_owned();
    season.episode_count = 1;
    let fact = record.ensure_episode(1, 1);
    fact.title = Some("Pilot".to_owned());
    fact.overview = Some("An episode description".to_owned());
    fact.air_date = Some("2025-01-02".to_owned());
    fact.runtime = Some(42);
    super::metadata_records::write_show_record(
        &fixture.state,
        1,
        &root,
        &show_directory,
        &record,
    )
    .unwrap();

    let payload = watch_json(&fixture.app, &crate::media_store::short_id("tv-0")).await;
    assert_eq!(payload["watch"]["title"], "Pilot");
    assert_eq!(payload["watch"]["synopsis"], "An episode description");
    assert_ne!(payload["watch"]["synopsis"], "A season description");
    assert_ne!(payload["watch"]["synopsis"], "A show description");

    let watch_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/watch.js", Body::empty()).await,
    )
    .await;
    assert!(watch_js
        .contains("event.target.closest(\"input, textarea, select, [contenteditable='true']\")"));
    assert!(watch_js.contains("event.key === \"Escape\" && window.document.fullscreenElement"));
    assert!(watch_js.contains("window.document.exitFullscreen().catch"));
}

#[tokio::test]
async fn movie_fix_match_accepts_movie_paths_without_calling_tmdb() {
    let fixture = fixture();
    let response = send(
        &fixture.app,
        Method::GET,
        "/web/tv-match/search?library=0&path=Demo.mkv&query=Demo",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body = String::from_utf8(body.to_vec()).unwrap();
    assert!(body.contains("Add a TMDB bearer token"));
}

#[tokio::test]
async fn movie_fix_match_accepts_movie_file_paths_inside_folders() {
    let fixture = fixture();
    let nested = fixture.root.join("media/Films/Nested.mkv");
    std::fs::create_dir_all(nested.parent().unwrap()).unwrap();
    std::fs::write(&nested, b"0123456789abcdef").unwrap();
    {
        let mut media = fixture.state.media.write().unwrap();
        let mut items = media.as_ref().clone();
        items.push(Media {
            id: "1-3".to_owned(),
            title: "Nested".to_owned(),
            path: nested,
            size: 16,
            container: "mkv".to_owned(),
            mime: "video/x-matroska".to_owned(),
            metadata_revision: 0,
            modified_at: 0,
        });
        *media = Arc::new(items);
    }
    let response = send(
        &fixture.app,
        Method::GET,
        "/web/tv-match/search?library=0&path=Films%2FNested.mkv&query=Nested",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body = String::from_utf8(body.to_vec()).unwrap();
    assert!(body.contains("Add a TMDB bearer token"));
}

#[tokio::test]
async fn refresh_metadata_requires_and_preserves_existing_match() {
    let fixture = fixture();
    super::scan_library_inventory(&fixture.state, 0, true, false, false)
        .await
        .unwrap();
    let media = super::media_snapshot(&fixture.state)
        .iter()
        .find(|media| media.path.ends_with("Demo.mkv"))
        .unwrap()
        .clone();
    let refresh_url = "/settings/libraries/0/scan?path=Demo.mkv&refresh=true";
    let response = send(&fixture.app, Method::POST, refresh_url, Body::empty()).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert!(response.headers()[header::LOCATION]
        .to_str()
        .unwrap()
        .contains("Refresh%20requires%20an%20existing%20metadata%20match"));
    let media_key = super::database_media_key(1, &media.id);
    assert!(super::read_config_metadata(&fixture.state, &media_key).is_none());

    assert!(super::write_config_metadata(
        &fixture.state,
        &media_key,
        &serde_json::json!({"id": 4242, "title": "Selected movie"})
    ));
    let response = send(&fixture.app, Method::POST, refresh_url, Body::empty()).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        super::read_config_metadata(&fixture.state, &media_key).unwrap()["id"],
        4242
    );
}

#[tokio::test]
async fn tv_fix_match_rejects_invalid_show_paths_without_calling_tmdb() {
    let fixture = tv_fixture();
    let response = send(
        &fixture.app,
        Method::GET,
        "/web/tv-match/search?library=0&path=..%2Foutside&query=Example",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body = String::from_utf8(body.to_vec()).unwrap();
    assert!(body.contains("Invalid TV show path"));
}

#[tokio::test]
async fn tv_fix_match_accepts_episode_paths_and_uses_show_folder() {
    let fixture = tv_fixture();
    let response = send(
        &fixture.app,
        Method::GET,
        "/web/tv-match/search?library=0&path=Example%20Show%2FSeason%2001%2FExample.Show.S01E01.Pilot.mkv&query=Example",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let body = String::from_utf8(body.to_vec()).unwrap();
    assert!(body.contains("Add a TMDB bearer token"));
    assert!(!body.contains("Invalid TV show path"));
}

#[tokio::test]
async fn tv_season_without_description_has_no_empty_metadata_panel() {
    let fixture = tv_fixture();
    let response = send(
        &fixture.app,
        Method::GET,
        "/?library=0&path=Example%20Show%2FSeason%2001",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = String::from_utf8(
        to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();

    assert!(!body.contains("class=\"metadata-panel\""));
}

#[tokio::test]
async fn config_sidecar_metadata_renders_in_the_selected_movie_view() {
    let fixture = fixture();
    fixture.config.lock().unwrap().metadata_storage = "config".to_owned();
    let sidecar_dir = super::config_metadata_sidecar_path(&fixture.state, "1-1")
        .parent()
        .unwrap()
        .to_path_buf();
    std::fs::create_dir_all(&sidecar_dir).unwrap();
    std::fs::write(
        sidecar_dir.join("data.json"),
        serde_json::json!({
            "title": "Config Film",
            "description": "Stored film description",
            "release_date": "2024-03-14",
            "first_air_date": "",
            "metadata_json": {
                "title": "Config Film",
                "overview": "Stored film description",
                "release_date": "2024-03-14"
            }
        })
        .to_string(),
    )
    .unwrap();

    let payload = watch_json(&fixture.app, &demo_nav()).await;
    assert_eq!(payload["watch"]["title"], "Config Film");
    assert_eq!(payload["watch"]["synopsis"], "Stored film description");
    assert_eq!(payload["watch"]["year"], "2024");
}

#[tokio::test]
async fn hbweb_movie_view_places_cover_beside_description() {
    let fixture = fixture();
    std::fs::write(
        fixture.root.join("media/.hbgr/data.json"),
        serde_json::json!({
            "title": "Demo Film",
            "description": "A film description",
            "metadata_json": {
                "title": "Demo Film",
                "overview": "A film description"
            }
        })
        .to_string(),
    )
    .unwrap();

    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/library?library=0",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let card = &payload["items"][0];
    assert_eq!(card["title"], "Demo Film");
    assert!(card["cover"].to_string().contains(&format!(
        "/api/artwork/media/{}/cover",
        crate::media_store::short_id("1-1")
    )));
    assert_eq!(card["kind"], "media");
}

#[tokio::test]
async fn hbweb_show_view_places_cover_beside_description() {
    let fixture = tv_fixture();
    let root = fixture.root.join("media");
    let show_directory = root.join("Example Show");
    let show_artwork = show_directory.join(".hbgr");
    std::fs::create_dir_all(&show_artwork).unwrap();
    std::fs::write(show_artwork.join("cover.jpg"), b"show cover").unwrap();
    let mut record = super::metadata_records::ShowRecord::new(
        super::metadata_records::show_id_for(1, std::path::Path::new("Example Show")),
        "Example Show".to_owned(),
    );
    record.tmdb_id = Some(42);
    record.overview = "A show description".to_owned();
    super::metadata_records::write_show_record(
        &fixture.state,
        1,
        &root,
        &show_directory,
        &record,
    )
    .unwrap();

    let show_id = super::metadata_records::show_id_for(1, std::path::Path::new("Example Show"));
    let (status, payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/show?id={show_id}&view=show"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["show"]["summary"], "A show description");
    let cover = payload["show"]["cover"].as_str().expect("show cover URL");
    assert!(cover.contains("/api/artwork/media/"));
    let show_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/show.js", Body::empty()).await,
    )
    .await;
    let poster = show_js.find("show-hero-poster").expect("hero poster markup");
    let synopsis = show_js.find("show-hero-synopsis").expect("hero synopsis markup");
    assert!(poster < synopsis, "cover sits beside/above the description in the hero");
    assert!(!show_js.contains("show-overview-cover"));
}

#[test]
fn metadata_sidecar_reads_prefer_selected_location_and_fall_back() {
    let fixture = fixture();
    fixture.config.lock().unwrap().metadata_storage = "config".to_owned();
    let media = super::media_snapshot(&fixture.state)
        .iter()
        .find(|media| media.path.ends_with("Demo.mkv"))
        .unwrap()
        .clone();
    let media_key = super::database_media_key(1, &media.id);
    let root = fixture.root.join("media");
    let group_path = super::metadata_group_path(&root, &media.path, "movie");
    let media_sidecar_path = super::metadata_sidecar_info_path(&group_path);
    std::fs::create_dir_all(media_sidecar_path.parent().unwrap()).unwrap();
    let media_info = super::MediaInfo {
        title: "Media location".to_owned(),
        media_path: None,
        description: "Media description".to_owned(),
        release_date: String::new(),
        first_air_date: String::new(),
        number_of_seasons: None,
        number_of_episodes: None,
        season: None,
        episode: None,
        episode_end: None,
        episode_title: None,
        metadata_json: serde_json::json!({"id": 101}),
        technical: None,
        show_id: None,
    };
    std::fs::write(
        &media_sidecar_path,
        serde_json::to_vec(&media_info).unwrap(),
    )
    .unwrap();
    assert!(super::write_config_metadata(
        &fixture.state,
        &media_key,
        &serde_json::json!({"id": 202, "title": "Config location"})
    ));
    assert_eq!(
        super::read_metadata_sidecar(&fixture.state, &media_key, &group_path).unwrap()["id"],
        202
    );

    let config_path = super::config_metadata_sidecar_path(&fixture.state, &media_key);
    std::fs::remove_file(config_path).unwrap();
    assert_eq!(
        super::read_metadata_sidecar(&fixture.state, &media_key, &group_path).unwrap()["id"],
        101
    );

    assert!(super::write_config_metadata(
        &fixture.state,
        &media_key,
        &serde_json::json!({"id": 202, "title": "Config location"})
    ));
    fixture.config.lock().unwrap().metadata_storage = "media".to_owned();
    assert_eq!(
        super::read_metadata_sidecar(&fixture.state, &media_key, &group_path).unwrap()["id"],
        101
    );
}

#[tokio::test]
async fn media_cards_use_the_selected_media_cover_and_path() {
    let fixture = fixture();
    let movie = super::Media {
        id: "1-42".to_owned(),
        title: "Demo Movie".to_owned(),
        path: PathBuf::from("Films/Demo Movie.mkv"),
        size: 0,
        container: "mkv".to_owned(),
        mime: "video/x-matroska".to_owned(),
        metadata_revision: 0,
        modified_at: 0,
    };
    let movie_metadata = serde_json::json!({
        "title": "Demo Movie",
        "release_date": "2024-05-03",
        "mplex_view_offset": 40,
        "mplex_duration": 100
    });
    let movie_config = super::ConfigLibrary {
        name: "Films".to_owned(),
        kind: "movie".to_owned(),
        enabled: true,
        folders: vec![PathBuf::from("Films")],
        show_recently_added: true,
        show_continue_watching: true,
        scan_enabled: true,
        scan_interval_value: 5,
        scan_interval_unit: "minutes".to_owned(),
        plex_agent: None,
        plex_scanner: None,
        plex_language: None,
        metadata_agent_provider_group_id: None,
        plex_preferences: None,
    };
    let movie_nav = crate::media_store::short_id("1-42");
    let movie_card = super::media_card_json(
        &fixture.state,
        &movie,
        &movie_config,
        Some(&movie_metadata),
        None,
        Path::new("Films"),
        0,
        false,
    );
    assert_eq!(movie_card["key"], movie_nav);
    assert_eq!(movie_card["mediaId"], movie_nav);
    assert_eq!(movie_card["title"], "Demo Movie");
    assert_eq!(movie_card["subtitle"], "2024");
    let href = movie_card["href"].as_str().unwrap();
    assert!(href.contains(&format!("id={movie_nav}")), "{href}");
    assert!(!href.contains("library="), "{href}");
    assert!(movie_card["cover"]
        .as_str()
        .unwrap()
        .contains(&format!("/api/artwork/media/{movie_nav}/cover")));
    assert_eq!(movie_card["actions"]["removeFromContinue"], false);
    assert_eq!(movie_card["actions"]["watched"], true);
    assert_eq!(movie_card["progress"], 0.4);
    assert_eq!(movie_card["watched"], false);
    assert_eq!(movie_card["library"], 0);

    let continue_card = super::media_card_json(
        &fixture.state,
        &movie,
        &movie_config,
        Some(&movie_metadata),
        None,
        Path::new("Films"),
        0,
        true,
    );
    assert_eq!(continue_card["actions"]["removeFromContinue"], true);

    let episode = super::Media {
        id: "1-43".to_owned(),
        title: "Example.Show.S02E04.mkv".to_owned(),
        path: PathBuf::from("Shows/Example Show/Season 02/Example.Show.S02E04.mkv"),
        size: 0,
        container: "mkv".to_owned(),
        mime: "video/x-matroska".to_owned(),
        metadata_revision: 0,
        modified_at: 0,
    };
    let tv_config = super::ConfigLibrary {
        name: "Shows".to_owned(),
        kind: "tv".to_owned(),
        enabled: true,
        folders: vec![PathBuf::from("Shows")],
        show_recently_added: true,
        show_continue_watching: true,
        scan_enabled: true,
        scan_interval_value: 5,
        scan_interval_unit: "minutes".to_owned(),
        plex_agent: None,
        plex_scanner: None,
        plex_language: None,
        metadata_agent_provider_group_id: None,
        plex_preferences: None,
    };
    let tv_metadata = serde_json::json!({"name":"Example Show"});
    let tv_card = super::media_card_json(
        &fixture.state,
        &episode,
        &tv_config,
        Some(&tv_metadata),
        None,
        Path::new("Shows"),
        1,
        false,
    );
    assert_eq!(tv_card["kind"], "tv");
    assert_eq!(tv_card["title"], "Example Show");
    assert_eq!(tv_card["details"], "S2 · E4");
    assert!(tv_card["href"]
        .as_str()
        .unwrap()
        .contains("view=show"));
    assert_eq!(tv_card["library"], 1);

    let episode_title = serde_json::json!({
        "name":"Example Show",
        "mplex_season":2,
        "mplex_episode":4,
        "mplex_episode_title":"The Lost Episode"
    });
    let titled_tv_card = super::media_card_json(
        &fixture.state,
        &episode,
        &tv_config,
        Some(&episode_title),
        None,
        Path::new("Shows"),
        1,
        false,
    );
    assert_eq!(titled_tv_card["subtitle"], "The Lost Episode");
}

#[tokio::test]
async fn deleting_a_library_removes_its_settings_but_keeps_media_files() {
    let fixture = fixture();
    let media_file = fixture.root.join("media/Demo.mkv");
    assert!(media_file.exists());

    let response = send(
        &fixture.app,
        Method::POST,
        "/settings/libraries/0/delete",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert!(media_file.exists());

    let sections = send(
        &fixture.app,
        Method::GET,
        "/library/sections",
        Body::empty(),
    )
    .await;
    let sections_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(sections.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(sections_json["MediaContainer"]["size"], 0);
}

#[tokio::test]
async fn deleting_a_library_uses_an_async_response() {
    let fixture = fixture();
    let media_file = fixture.root.join("media/Demo.mkv");

    let missing = send_async_form(
        &fixture.app,
        Method::POST,
        "/settings/libraries/9/delete",
        "",
    )
    .await;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    assert_eq!(fixture.config.lock().unwrap().libraries.len(), 1);

    let deleted = send_async_form(
        &fixture.app,
        Method::POST,
        "/settings/libraries/0/delete",
        "",
    )
    .await;
    assert_eq!(deleted.status(), StatusCode::NO_CONTENT);
    assert!(fixture.config.lock().unwrap().libraries.is_empty());
    assert!(media_file.exists());
}

#[tokio::test]
async fn plex_post_sections_creates_a_library_from_query_parameters() {
    let fixture = fixture();
    let media_root = fixture.root.join("morem");
    std::fs::create_dir_all(&media_root).unwrap();
    let mut query = form_urlencoded::Serializer::new(String::new());
    query
        .append_pair("name", "Other Videos")
        .append_pair("type", "movie")
        .append_pair("agent", "tv.plex.agents.none")
        .append_pair("scanner", "Plex Video Files")
        .append_pair("language", "en-US")
        .append_pair("metadataAgentProviderGroupId", "4")
        .append_pair("location", media_root.to_str().unwrap())
        .append_pair("prefs[hidden]", "1")
        .append_pair("prefs[collectionMode]", "0");
    let uri = format!("/library/sections?{}", query.finish());
    let request = Request::builder()
        .method(Method::POST)
        .uri(&uri)
        .header(header::ACCEPT, "application/xml")
        .body(Body::empty())
        .unwrap();

    let response = fixture.app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "application/xml");
    let xml = String::from_utf8(
        to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(xml.starts_with("<?xml version=\"1.0\""));
    assert!(xml.contains("<MediaContainer size=\"1\">"));
    assert!(xml.contains("title=\"Other Videos\""));
    assert!(xml.contains("agent=\"tv.plex.agents.none\""));
    assert!(xml.contains("scanner=\"Plex Video Files\""));
    assert!(xml.contains("metadataAgentProviderGroupId=\"4\""));

    let sections = send(
        &fixture.app,
        Method::GET,
        "/library/sections",
        Body::empty(),
    )
    .await;
    let sections: serde_json::Value =
        serde_json::from_slice(&to_bytes(sections.into_body(), usize::MAX).await.unwrap()).unwrap();
    let directory = sections["MediaContainer"]["Directory"]
        .as_array()
        .unwrap()
        .iter()
        .find(|directory| directory["title"] == "Other Videos")
        .unwrap();
    assert_eq!(directory["key"], "2");
    assert_eq!(directory["type"], "movie");
    assert_eq!(directory["agent"], "tv.plex.agents.none");
    assert_eq!(directory["scanner"], "Plex Video Files");
    assert_eq!(directory["language"], "en-US");
    assert_eq!(directory["metadataAgentProviderGroupId"], 4);
    assert_eq!(
        directory["Location"][0]["path"],
        tokio::fs::canonicalize(&media_root)
            .await
            .unwrap()
            .to_str()
            .unwrap()
    );

    let duplicate = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(&uri)
                .header(header::ACCEPT, "application/xml")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(duplicate.status(), StatusCode::OK);
    assert_eq!(
        String::from_utf8(
            to_bytes(duplicate.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec()
        )
        .unwrap(),
        xml
    );

    let config: super::Config =
        toml::from_str(&std::fs::read_to_string(fixture.state.config_path.as_ref()).unwrap())
            .unwrap();
    let created = &config.libraries[1];
    assert_eq!(created.plex_agent.as_deref(), Some("tv.plex.agents.none"));
    assert_eq!(created.plex_scanner.as_deref(), Some("Plex Video Files"));
    assert_eq!(created.plex_language.as_deref(), Some("en-US"));
    assert_eq!(created.metadata_agent_provider_group_id, Some(4));
    let preferences = created.plex_preferences.as_ref().unwrap();
    assert_eq!(preferences.get("hidden").map(String::as_str), Some("1"));
    assert_eq!(
        preferences.get("collectionMode").map(String::as_str),
        Some("0")
    );

    let invalid = send(
        &fixture.app,
        Method::POST,
        "/library/sections?name=Invalid&type=movie&agent=tv.plex.agents.none&scanner=Plex%20Video%20Files&location=%2Fdoes-not-exist",
        Body::empty(),
    )
    .await;
    assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
    assert_eq!(fixture.config.lock().unwrap().libraries.len(), 2);
}

#[tokio::test]
async fn official_post_sections_all_accepts_numeric_media_types() {
    let fixture = fixture();
    let mut movie_query = form_urlencoded::Serializer::new(String::new());
    movie_query
        .append_pair("name", "Documented Movies")
        .append_pair("type", "1")
        .append_pair("agent", "tv.plex.agents.none")
        .append_pair("language", "en-US")
        .append_pair("locations", fixture.root.join("media").to_str().unwrap());
    let movie_uri = format!("/library/sections/all?{}", movie_query.finish());
    let movie_response = send(&fixture.app, Method::POST, &movie_uri, Body::empty()).await;
    assert_eq!(movie_response.status(), StatusCode::OK);
    let movie: serde_json::Value = serde_json::from_slice(
        &to_bytes(movie_response.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(movie["MediaContainer"]["Directory"][0]["type"], "movie");
    assert_eq!(
        movie["MediaContainer"]["Directory"][0]["scanner"],
        "Plex Video Files"
    );

    let mut tv_query = form_urlencoded::Serializer::new(String::new());
    tv_query
        .append_pair("name", "Documented Shows")
        .append_pair("type", "2")
        .append_pair("agent", "tv.plex.agents.series")
        .append_pair("language", "en-US")
        .append_pair("locations", fixture.root.join("media").to_str().unwrap());
    let tv_uri = format!("/library/sections/all?{}", tv_query.finish());
    let tv_response = send(&fixture.app, Method::POST, &tv_uri, Body::empty()).await;
    assert_eq!(tv_response.status(), StatusCode::OK);
    let tv: serde_json::Value =
        serde_json::from_slice(&to_bytes(tv_response.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    assert_eq!(tv["MediaContainer"]["Directory"][0]["type"], "show");
    assert_eq!(
        tv["MediaContainer"]["Directory"][0]["scanner"],
        "Plex TV Series"
    );
}

#[tokio::test]
async fn plex_delete_section_removes_library_and_keeps_media_files() {
    let fixture = fixture();
    let create_uri = format!(
        "/library/sections?name=Delete%20Me&type=movie&agent=tv.plex.agents.none&location={}",
        fixture.root.join("media").display()
    );
    let created = send(&fixture.app, Method::POST, &create_uri, Body::empty()).await;
    assert_eq!(created.status(), StatusCode::OK);

    let response = send(
        &fixture.app,
        Method::DELETE,
        "/library/sections/2",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(fixture.config.lock().unwrap().libraries.len(), 1);
    assert_eq!(fixture.config.lock().unwrap().libraries[0].name, "Movies");
    assert!(fixture.root.join("media/Demo.mkv").exists());
    let connection = fixture.db.lock().unwrap();
    let library_count: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM library_groups WHERE name = 'Delete Me'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(library_count, 0);
    drop(connection);

    for section in ["0", "99"] {
        let response = send(
            &fixture.app,
            Method::DELETE,
            &format!("/library/sections/{section}"),
            Body::empty(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}

#[tokio::test]
async fn library_creation_keeps_settings_open_and_publishes_stable_scan_metadata() {
    let fixture = fixture();
    let media_root = fixture.root.join("media");
    let form = format!(
        "name=TV&kind=tv&path%5B%5D={}",
        media_root.to_string_lossy()
    );
    let response = send_form(&fixture.app, Method::POST, "/settings/libraries", &form).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let location = response.headers()[header::LOCATION].to_str().unwrap();
    assert!(location.contains("add_library=true"));
    assert!(location.contains("library_open=1"));

    let settings = send(&fixture.app, Method::GET, "/api/web/settings", Body::empty()).await;
    assert_eq!(settings.status(), StatusCode::OK);
    let settings: serde_json::Value = serde_json::from_slice(
        &to_bytes(settings.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let libraries = settings["libraries"].as_array().unwrap();
    assert_eq!(libraries.len(), 2);
    assert_eq!(libraries[1]["name"], "TV");
    assert_eq!(libraries[1]["kind"], "tv");
    // The add-library dialog and folder picker are client-rendered; the
    // add_library redirect param drives the dialog open.
    let view_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/settings.js", Body::empty()).await,
    )
    .await;
    assert!(view_js.contains("id=\"add-library-dialog\""));
    assert!(view_js.contains("id=\"folder-picker\""));
    assert!(view_js.contains("url_param(\"add_library\")"));
    // The folder picker is a native modal backed by the JSON listing endpoint
    // (the legacy /settings/browse iframe picker was replaced by the redesign).
    assert!(view_js.contains("/api/web/browse"));
    assert!(view_js.contains("browser-dir-list"));
    // The dead server folder-browser page is gone; the picker is a native
    // client dialog backed by /api/web/browse JSON.
    let browser = send(&fixture.app, Method::GET, "/settings/browse", Body::empty()).await;
    assert_eq!(browser.status(), StatusCode::NOT_FOUND);
    let (browse_status, listing) = web_json_response(&fixture.app, "/api/web/browse").await;
    assert_eq!(browse_status, StatusCode::OK);
    assert!(listing["path"].is_string());
    assert!(listing["folders"].is_array());

    let providers = send(&fixture.app, Method::GET, "/media/providers", Body::empty()).await;
    let providers: serde_json::Value =
        serde_json::from_slice(&to_bytes(providers.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    let sections_feature = providers["MediaContainer"]["MediaProvider"][0]["Feature"]
        .as_array()
        .unwrap()
        .iter()
        .find(|feature| feature["key"] == "/library/sections")
        .unwrap();
    let tv = sections_feature["Directory"]
        .as_array()
        .unwrap()
        .iter()
        .find(|directory| directory["title"] == "TV")
        .unwrap();
    let tv_uuid = tv["uuid"].as_str().unwrap().to_owned();
    assert_eq!(tv["scannedAt"], 0);
    let updated_at_before_scan = providers["MediaContainer"]["updatedAt"].as_u64().unwrap();

    assert_eq!(
        crate::scan_library_inventory(&fixture.state, 1, true, false, false)
            .await
            .unwrap(),
        1
    );
    let providers = send(&fixture.app, Method::GET, "/media/providers", Body::empty()).await;
    let providers: serde_json::Value =
        serde_json::from_slice(&to_bytes(providers.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    let sections_feature = providers["MediaContainer"]["MediaProvider"][0]["Feature"]
        .as_array()
        .unwrap()
        .iter()
        .find(|feature| feature["key"] == "/library/sections")
        .unwrap();
    let tv = sections_feature["Directory"]
        .as_array()
        .unwrap()
        .iter()
        .find(|directory| directory["title"] == "TV")
        .unwrap();
    assert!(tv["scannedAt"].as_u64().unwrap() > 0);
    assert_eq!(tv["uuid"], tv_uuid);
    let updated_at_after_scan = providers["MediaContainer"]["updatedAt"].as_u64().unwrap();
    assert!(
        updated_at_after_scan > updated_at_before_scan,
        "updatedAt did not advance: before={updated_at_before_scan}, after={updated_at_after_scan}"
    );

    let response = send(
        &fixture.app,
        Method::POST,
        "/settings/libraries/0/delete",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let providers = send(&fixture.app, Method::GET, "/media/providers", Body::empty()).await;
    let providers: serde_json::Value =
        serde_json::from_slice(&to_bytes(providers.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    let sections_feature = providers["MediaContainer"]["MediaProvider"][0]["Feature"]
        .as_array()
        .unwrap()
        .iter()
        .find(|feature| feature["key"] == "/library/sections")
        .unwrap();
    let directories = sections_feature["Directory"].as_array().unwrap();
    assert_eq!(directories.len(), 2);
    let tv = directories
        .iter()
        .find(|directory| directory["title"] == "TV")
        .unwrap();
    assert_eq!(tv["key"], "/library/sections/1");
    assert_eq!(tv["uuid"], tv_uuid);
    assert!(providers["MediaContainer"]["updatedAt"].as_u64().unwrap() > updated_at_after_scan);
}

#[tokio::test]
async fn library_creation_accepts_audiobooks_kind() {
    let fixture = fixture();
    let media_root = fixture.root.join("audiobooks");
    std::fs::create_dir_all(&media_root).unwrap();
    let form = format!(
        "name=Books&kind=audiobooks&path%5B%5D={}",
        media_root.to_string_lossy()
    );

    let response = send_form(&fixture.app, Method::POST, "/settings/libraries", &form).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        fixture.config.lock().unwrap().libraries[1].kind,
        "audiobooks"
    );

    let settings = send(&fixture.app, Method::GET, "/api/web/settings", Body::empty()).await;
    assert_eq!(settings.status(), StatusCode::OK);
    let settings: serde_json::Value = serde_json::from_slice(
        &to_bytes(settings.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let library = &settings["libraries"][1];
    assert_eq!(library["kind"], "audiobooks");
    assert_eq!(library["name"], "Books");
}

#[tokio::test]
async fn plex_web_dash_start_reports_transcoding_unavailable() {
    let fixture = fixture();
    let response = send(
        &fixture.app,
        Method::GET,
        "/video/:/transcode/universal/start.mpd?protocol=dash&path=%2Flibrary%2Fmetadata%2F1048577",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_IMPLEMENTED);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/plain; charset=utf-8"
    );
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert!(String::from_utf8(body.to_vec())
        .unwrap()
        .contains("DASH transcoding is not supported."));
}

#[test]
fn plex_web_dash_start_defaults_missing_audio_flag_to_aac_conversion() {
    let query = std::collections::BTreeMap::from([
        ("directPlay".to_owned(), "0".to_owned()),
        ("directStream".to_owned(), "1".to_owned()),
    ]);
    assert_eq!(plex_remux_audio_mode("dash", &query), Some(true));
    assert_eq!(plex_remux_audio_mode("hls", &query), None);
}

#[tokio::test]
async fn plex_hls_start_does_not_claim_success_for_invalid_media() {
    let fixture = fixture();
    let response = send(
        &fixture.app,
        Method::GET,
        "/video/:/transcode/universal/start.m3u8?protocol=hls&directPlay=0&directStream=1&directStreamAudio=1&path=%2Flibrary%2Fmetadata%2F1048577",
        Body::empty(),
    )
    .await;

    assert_eq!(response.status(), StatusCode::NOT_IMPLEMENTED);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/plain; charset=utf-8"
    );
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert!(String::from_utf8(body.to_vec())
        .unwrap()
        .contains("HLS playback is not supported."));
    assert!(fixture.state.plex_remux_sessions.lock().unwrap().is_empty());
}

#[tokio::test]
async fn plex_hls_start_stream_copies_the_source_when_direct_stream_is_requested() {
    let ffmpeg_available = std::process::Command::new("ffmpeg")
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    let ffprobe_available = std::process::Command::new("ffprobe")
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !ffmpeg_available || !ffprobe_available {
        eprintln!("skipping Plex remux test because ffmpeg/ffprobe are unavailable");
        return;
    }
    let fixture = fixture();
    let avi_path = fixture.root.join("media/Legacy Clip.avi");
    let generated = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("testsrc=duration=9:size=64x48:rate=10")
        .args(["-f", "lavfi", "-i", "sine=frequency=440:duration=9"])
        .args(["-c:v", "mpeg4", "-c:a", "mp3", "-shortest"])
        .arg(&avi_path)
        .status()
        .unwrap();
    assert!(generated.success(), "could not generate the sample AVI");
    let avi_size = std::fs::metadata(&avi_path).unwrap().len();
    let avi = Media {
        id: "1-2".to_owned(),
        title: "Legacy Clip".to_owned(),
        path: avi_path,
        size: avi_size,
        container: "avi".to_owned(),
        mime: "video/x-msvideo".to_owned(),
        metadata_revision: 0,
        modified_at: 7,
    };
    {
        let mut media = fixture.state.media.write().unwrap();
        let mut list = (**media).clone();
        list.push(avi.clone());
        *media = Arc::new(list);
    }

    // directStream=1 asks for a remux: the playlist is served and the session
    // records the stream-copy mode.
    let response = send(
        &fixture.app,
        Method::GET,
        "/video/:/transcode/universal/start.m3u8?protocol=hls&directPlay=0&directStream=1&directStreamAudio=1&ratingKey=1-2",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let playlist = body_string(response).await;
    assert!(playlist.starts_with("#EXTM3U\n"), "{playlist}");
    assert!(playlist.contains("#EXT-X-ENDLIST"), "{playlist}");
    let session_id = fixture
        .state
        .plex_remux_sessions
        .lock()
        .unwrap()
        .keys()
        .next()
        .cloned()
        .expect("remux session");
    assert_eq!(
        fixture.state.plex_remux_sessions.lock().unwrap()[&session_id].mode,
        crate::harbinger::transcode::SegmentMode::Remux {
            transcode_audio: false
        }
    );

    // The segment is stream-copied, not re-encoded, and cached in the remux
    // folder rather than the transcode one.
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/video/:/transcode/universal/session/{session_id}/segment-0.ts"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "video/mp2t");
    let bytes = to_bytes(response.into_body(), 10_000_000).await.unwrap();
    assert!(bytes.len() > 100);
    assert_eq!(bytes[0], 0x47, "segment is not MPEG-TS");
    let cache_root = fixture.root.join("config/transcode-cache");
    let media_dir = std::fs::read_dir(&cache_root)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .find(|path| path.is_dir())
        .expect("segment cache directory");
    assert!(media_dir.join("remux").join("run").join("segment-00000.ts").is_file());
    assert!(
        !media_dir.join("transcode").join("segment-00000.ts").exists(),
        "directStream=1 re-encoded instead of stream-copying"
    );
}

#[tokio::test]
async fn plex_dash_remux_start_serves_contiguous_run_chunks() {
    let ffmpeg_available = std::process::Command::new("ffmpeg")
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    let ffprobe_available = std::process::Command::new("ffprobe")
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !ffmpeg_available || !ffprobe_available {
        eprintln!("skipping Plex DASH remux test because ffmpeg/ffprobe are unavailable");
        return;
    }
    let fixture = fixture();
    let sample_path = fixture.root.join("media/Keyframed Clip.mp4");
    // A keyframe every second: the remux timeline's cut points.
    let generated = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("testsrc=duration=6:size=64x48:rate=10")
        .args(["-f", "lavfi", "-i", "sine=frequency=440:duration=6"])
        .args(["-c:v", "libx264", "-g", "10", "-c:a", "aac", "-shortest"])
        .arg(&sample_path)
        .status()
        .unwrap();
    assert!(generated.success(), "could not generate the sample MP4");
    let sample_size = std::fs::metadata(&sample_path).unwrap().len();
    let sample = Media {
        id: "1-2".to_owned(),
        title: "Keyframed Clip".to_owned(),
        path: sample_path,
        size: sample_size,
        container: "mp4".to_owned(),
        mime: "video/mp4".to_owned(),
        metadata_revision: 0,
        modified_at: 7,
    };
    {
        let mut media = fixture.state.media.write().unwrap();
        let mut list = (**media).clone();
        list.push(sample);
        *media = Arc::new(list);
    }

    // The remux MPD announces the video's measured keyframe cuts as a
    // SegmentTimeline numbered from 1, and keeps the fixed slots for audio;
    // the segments come from a continuous run whose chunks are contiguous.
    let response = send(
        &fixture.app,
        Method::GET,
        "/video/:/transcode/universal/start.mpd?protocol=dash&directPlay=0&directStream=1&directStreamAudio=1&ratingKey=1-2",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "application/dash+xml"
    );
    let mpd =
        String::from_utf8(to_bytes(response.into_body(), usize::MAX).await.unwrap().to_vec())
            .unwrap();
    assert!(mpd.contains("<SegmentTimeline>"), "{mpd}");
    assert!(mpd.contains("timescale=\"1000\""), "{mpd}");
    assert!(mpd.contains("startNumber=\"1\""), "{mpd}");
    let audio_set = &mpd[mpd.find("contentType=\"audio\"").unwrap()..];
    assert!(!audio_set.contains("<SegmentTimeline>"), "{audio_set}");
    assert!(audio_set.contains("duration=\"4\""), "{audio_set}");
    let session_id = fixture
        .state
        .plex_remux_sessions
        .lock()
        .unwrap()
        .keys()
        .next()
        .cloned()
        .expect("remux session");

    // The init of the video run, its first timeline chunk, and the audio's
    // first fixed slot are served.
    let init = send(
        &fixture.app,
        Method::GET,
        &format!("/video/:/transcode/universal/session/{session_id}/0/header"),
        Body::empty(),
    )
    .await;
    assert_eq!(init.status(), StatusCode::OK);
    assert_eq!(
        init.headers()[header::CONTENT_TYPE],
        "application/octet-stream"
    );
    for (rep, segment) in [(0, 1), (1, 0)] {
        let chunk = send(
            &fixture.app,
            Method::GET,
            &format!("/video/:/transcode/universal/session/{session_id}/{rep}/{segment}.m4s"),
            Body::empty(),
        )
        .await;
        assert_eq!(chunk.status(), StatusCode::OK);
        assert_eq!(
            chunk.headers()[header::CONTENT_TYPE],
            "application/octet-stream"
        );
        let bytes = to_bytes(chunk.into_body(), 10_000_000).await.unwrap();
        assert!(bytes.len() > 100, "segment {rep}/{segment} is empty");
        assert!(
            bytes.windows(4).any(|w| w == b"moof" || w == b"styp"),
            "segment {rep}/{segment} lacks fMP4 boxes"
        );
    }
}

#[tokio::test]
async fn plex_dash_transcode_start_serves_video_and_audio_segments() {
    let ffmpeg_available = std::process::Command::new("ffmpeg")
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    let ffprobe_available = std::process::Command::new("ffprobe")
        .arg("-version")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success());
    if !ffmpeg_available || !ffprobe_available {
        eprintln!("skipping Plex DASH transcode test because ffmpeg/ffprobe are unavailable");
        return;
    }
    let fixture = fixture();
    let sample_path = fixture.root.join("media/Plain Clip.mp4");
    let generated = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
        .arg("testsrc=duration=6:size=64x48:rate=10")
        .args(["-f", "lavfi", "-i", "sine=frequency=440:duration=6"])
        .args(["-c:v", "mpeg4", "-c:a", "mp3", "-shortest"])
        .arg(&sample_path)
        .status()
        .unwrap();
    assert!(generated.success(), "could not generate the sample MP4");
    let sample_size = std::fs::metadata(&sample_path).unwrap().len();
    let sample = Media {
        id: "1-2".to_owned(),
        title: "Plain Clip".to_owned(),
        path: sample_path,
        size: sample_size,
        container: "mp4".to_owned(),
        mime: "video/mp4".to_owned(),
        metadata_revision: 0,
        modified_at: 7,
    };
    {
        let mut media = fixture.state.media.write().unwrap();
        let mut list = (**media).clone();
        list.push(sample);
        *media = Arc::new(list);
    }

    let response = send(
        &fixture.app,
        Method::GET,
        "/video/:/transcode/universal/start.mpd?protocol=dash&directPlay=0&directStream=0&directStreamAudio=0&ratingKey=1-2",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let session_id = fixture
        .state
        .plex_remux_sessions
        .lock()
        .unwrap()
        .keys()
        .next()
        .cloned()
        .expect("remux session");

    // The video representation is converted per segment; the audio comes from
    // the continuous run at its exact slot.
    for uri in [
        format!("/video/:/transcode/universal/session/{session_id}/0/0.m4s"),
        format!("/video/:/transcode/universal/session/{session_id}/1/0.m4s"),
    ] {
        let chunk = send(&fixture.app, Method::GET, &uri, Body::empty()).await;
        assert_eq!(chunk.status(), StatusCode::OK);
        let bytes = to_bytes(chunk.into_body(), 10_000_000).await.unwrap();
        assert!(bytes.len() > 100, "{uri} is empty");
    }
}

#[tokio::test]
async fn plex_android_audio_conversion_decision_selects_aac() {
    let fixture = fixture();
    fixture.state.media_info.lock().unwrap().insert(
        "1-1".to_owned(),
        serde_json::json!({
            "media": {
                "track": [
                    {
                        "@type": "Video",
                        "ID": "1",
                        "Format": "HEVC",
                        "Default": "Yes"
                    },
                    {
                        "@type": "Audio",
                        "ID": "2",
                        "Format": "E-AC-3",
                        "Channels": "6",
                        "SamplingRate": "48000",
                        "Default": "Yes"
                    }
                ]
            }
        }),
    );

    let response = send(
        &fixture.app,
        Method::GET,
        "/video/:/transcode/universal/decision?ratingKey=1-1&protocol=hls&directPlay=0&directStream=1&directStreamAudio=0&X-Plex-Platform=Android&X-Plex-Product=Plex%20for%20Android%20(Mobile)",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let decision: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(decision["MediaContainer"]["generalDecisionCode"], 1001);
    assert_eq!(decision["MediaContainer"]["transcodeDecisionCode"], 1001);
    assert_eq!(
        decision["MediaContainer"]["Metadata"][0]["Media"][0]["container"],
        "mp4"
    );
    let part = &decision["MediaContainer"]["Metadata"][0]["Media"][0]["Part"][0];
    assert_eq!(part["decision"], "transcode");
    assert_eq!(part["Stream"][0]["codec"], "hevc");
    assert_eq!(part["Stream"][0]["decision"], "copy");
    assert_eq!(part["Stream"][1]["codec"], "aac");
    assert_eq!(part["Stream"][1]["decision"], "transcode");
    let mkv_response = send(
        &fixture.app,
        Method::GET,
        "/video/:/transcode/universal/decision?ratingKey=1-1&protocol=hls&directPlay=0&directStream=1&directStreamAudio=0&X-Plex-Client-Profile-Extra=add-transcode-target%28type%3DvideoProfile%26context%3Dall%26protocol%3Dhls%26container%3Dmkv%26videoCodec%3Dh264%2Chevc%26audioCodec%3Daac%2Cac3%29",
        Body::empty(),
    )
    .await;
    assert_eq!(mkv_response.status(), StatusCode::OK);
    let mkv_decision: serde_json::Value = serde_json::from_slice(
        &to_bytes(mkv_response.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    let mkv_media = &mkv_decision["MediaContainer"]["Metadata"][0]["Media"][0];
    assert_eq!(mkv_media["container"], "mkv");
    assert_eq!(mkv_media["Part"][0]["container"], "mkv");
}

#[tokio::test]
async fn plex_web_dash_video_conversion_decision_selects_h264_and_aac() {
    let fixture = fixture();
    fixture.state.media_info.lock().unwrap().insert(
        "1-1".to_owned(),
        serde_json::json!({
            "media": {
                "track": [
                    {
                        "@type": "Video",
                        "ID": "1",
                        "Format": "HEVC",
                        "Default": "Yes"
                    },
                    {
                        "@type": "Audio",
                        "ID": "2",
                        "Format": "E-AC-3",
                        "Channels": "6",
                        "SamplingRate": "48000",
                        "Default": "Yes"
                    }
                ]
            }
        }),
    );

    let response = send(
        &fixture.app,
        Method::GET,
        "/video/:/transcode/universal/decision?ratingKey=1-1&protocol=dash&directPlay=0&directStream=0&directStreamAudio=0",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let decision: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(decision["MediaContainer"]["generalDecisionCode"], 1001);
    assert_eq!(decision["MediaContainer"]["transcodeDecisionCode"], 1001);
    assert_eq!(decision["MediaContainer"]["directPlayDecisionCode"], 3000);
    let media = &decision["MediaContainer"]["Metadata"][0]["Media"][0];
    // The shared core serves DASH fMP4 as well as HLS, so the decision reports
    // the protocol the client asked about instead of steering to HLS.
    assert_eq!(media["protocol"], "dash");
    assert_eq!(media["container"], "mp4");
    let part = &media["Part"][0];
    assert_eq!(part["decision"], "transcode");
    assert_eq!(part["protocol"], "dash");
    assert_eq!(part["Stream"][0]["codec"], "h264");
    assert_eq!(part["Stream"][0]["decision"], "transcode");
    assert_eq!(part["Stream"][1]["codec"], "aac");
    assert_eq!(part["Stream"][1]["decision"], "transcode");
}

#[tokio::test]
async fn plex_web_dash_pure_remux_decision_copies_video_and_audio() {
    let fixture = fixture();
    fixture.state.media_info.lock().unwrap().insert(
        "1-1".to_owned(),
        serde_json::json!({
            "media": {
                "track": [
                    {
                        "@type": "Video",
                        "ID": "1",
                        "Format": "HEVC",
                        "Default": "Yes"
                    },
                    {
                        "@type": "Audio",
                        "ID": "2",
                        "Format": "AAC",
                        "Channels": "2",
                        "SamplingRate": "44100",
                        "Default": "Yes"
                    }
                ]
            }
        }),
    );

    // directStream=1 with directStreamAudio=1 asks for a pure remux: Plex Web
    // sends this for items whose codecs it can decode but cannot container.
    let response = send(
        &fixture.app,
        Method::GET,
        "/video/:/transcode/universal/decision?ratingKey=1-1&protocol=dash&directPlay=0&directStream=1&directStreamAudio=1",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let decision: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(decision["MediaContainer"]["generalDecisionCode"], 1001);
    assert_eq!(decision["MediaContainer"]["transcodeDecisionCode"], 1001);
    let media = &decision["MediaContainer"]["Metadata"][0]["Media"][0];
    assert_eq!(media["decision"], "transcode");
    assert_eq!(media["protocol"], "dash");
    assert_eq!(media["container"], "mp4");
    let part = &media["Part"][0];
    // Plex distinguishes direct stream from direct play by Part@decision, and
    // every stream stays "copy" with its source codec (rex and ether agree).
    assert_eq!(part["decision"], "transcode");
    assert_eq!(part["protocol"], "dash");
    assert_eq!(part["Stream"][0]["codec"], "hevc");
    assert_eq!(part["Stream"][0]["decision"], "copy");
    assert_eq!(part["Stream"][1]["codec"], "aac");
    assert_eq!(part["Stream"][1]["decision"], "copy");
}

#[tokio::test]
async fn plex_hls_pure_remux_decision_copies_video_and_audio() {
    let fixture = fixture();
    fixture.state.media_info.lock().unwrap().insert(
        "1-1".to_owned(),
        serde_json::json!({
            "media": {
                "track": [
                    {
                        "@type": "Video",
                        "ID": "1",
                        "Format": "H264",
                        "Default": "Yes"
                    },
                    {
                        "@type": "Audio",
                        "ID": "2",
                        "Format": "AAC",
                        "Channels": "2",
                        "SamplingRate": "44100",
                        "Default": "Yes"
                    }
                ]
            }
        }),
    );

    let response = send(
        &fixture.app,
        Method::GET,
        "/video/:/transcode/universal/decision?ratingKey=1-1&protocol=hls&directPlay=0&directStream=1&directStreamAudio=1",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let decision: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    let media = &decision["MediaContainer"]["Metadata"][0]["Media"][0];
    assert_eq!(media["protocol"], "hls");
    assert_eq!(media["container"], "mp4");
    let part = &media["Part"][0];
    assert_eq!(part["decision"], "transcode");
    assert_eq!(part["Stream"][0]["decision"], "copy");
    assert_eq!(part["Stream"][1]["decision"], "copy");
}

#[tokio::test]
async fn plex_playback_endpoints_cover_success_and_failure_paths() {
    let fixture = fixture();

    let providers = send(&fixture.app, Method::GET, "/media/providers", Body::empty()).await;
    assert_eq!(providers.status(), StatusCode::OK);
    let providers_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(providers.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    assert_eq!(providers_json["MediaContainer"]["transcoderVideo"], true);

    let root = send(
        &fixture.app,
        Method::GET,
        "/?X-Plex-Token=test",
        Body::empty(),
    )
    .await;
    assert_eq!(root.status(), StatusCode::OK);
    let root_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(root.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(root_json["MediaContainer"]["transcoderVideo"], true);

    let preflight = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::OPTIONS)
                .uri("/playQueues")
                .header(header::ORIGIN, "file://")
                .header("access-control-request-method", "POST")
                .header(
                    "access-control-request-headers",
                    "content-type,x-plex-token",
                )
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(preflight.status(), StatusCode::OK);
    assert_eq!(
        preflight.headers()["access-control-allow-origin"],
        "file://"
    );
    assert_eq!(
        preflight.headers()["access-control-allow-methods"],
        "GET, POST, PUT, DELETE, HEAD, OPTIONS"
    );

    let queue_from_file_origin = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/playQueues?type=video&uri=%2Flibrary%2Fmetadata%2F1-1")
                .header(header::ORIGIN, "file://")
                .header(header::ACCEPT, "application/json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(queue_from_file_origin.status(), StatusCode::OK);
    assert_eq!(
        queue_from_file_origin.headers()["access-control-allow-origin"],
        "file://"
    );

    let item = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1",
        Body::empty(),
    )
    .await;
    assert_eq!(item.status(), StatusCode::OK);
    let item_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(item.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(item_json["MediaContainer"]["directPlayDecisionCode"], 1000);
    assert_eq!(item_json["MediaContainer"]["generalDecisionCode"], 1000);
    assert!(
        item_json["MediaContainer"]["Metadata"][0]["updatedAt"]
            .as_u64()
            .unwrap()
            > fixture.change_stamp
    );
    assert_eq!(
        item_json["MediaContainer"]["Metadata"][0]["Media"][0]["decision"],
        "directplay"
    );
    assert_eq!(
        item_json["MediaContainer"]["Metadata"][0]["Media"][0]["Part"][0]["decision"],
        "directplay"
    );
    let rating_key = item_json["MediaContainer"]["Metadata"][0]["ratingKey"]
        .as_str()
        .unwrap();
    assert_eq!(item_json["MediaContainer"]["Metadata"][0]["type"], "movie");
    assert!(
        item_json["MediaContainer"]["Metadata"][0]["Media"][0]["Part"][0]["key"]
            .as_str()
            .unwrap()
            .starts_with("/library/parts/")
    );

    assert_eq!(
        send(
            &fixture.app,
            Method::GET,
            "/library/metadata/missing",
            Body::empty()
        )
        .await
        .status(),
        StatusCode::NOT_FOUND
    );

    let queue_uri = format!(
        "/playQueues?type=video&uri=%2Flibrary%2Fmetadata%2F1-1&key=%2Flibrary%2Fmetadata%2F1-1"
    );
    let queue = send(&fixture.app, Method::POST, &queue_uri, Body::empty()).await;
    assert_eq!(queue.status(), StatusCode::OK);
    let queue_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(queue.into_body(), usize::MAX).await.unwrap()).unwrap();
    let queue_id = queue_json["MediaContainer"]["playQueueID"]
        .as_u64()
        .unwrap();
    assert_eq!(
        queue_json["MediaContainer"]["playQueueSelectedMetadataItemID"],
        rating_key
    );
    assert_eq!(
        queue_json["MediaContainer"]["Metadata"][0]["ratingKey"],
        rating_key
    );
    assert_eq!(
        queue_json["MediaContainer"]["Metadata"][0]["Media"][0]["decision"],
        "directplay"
    );
    assert_eq!(
        queue_json["MediaContainer"]["Metadata"][0]["Media"][0]["Part"][0]["decision"],
        "directplay"
    );
    assert_eq!(
        send(
            &fixture.app,
            Method::GET,
            &format!("/playQueues/{queue_id}"),
            Body::empty()
        )
        .await
        .status(),
        StatusCode::OK
    );

    assert_eq!(
        send(&fixture.app, Method::GET, "/playQueues/999", Body::empty())
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send(&fixture.app, Method::POST, "/playQueues", Body::empty())
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        send(
            &fixture.app,
            Method::POST,
            "/playQueues?type=audio&uri=%2Flibrary%2Fmetadata%2F1-1",
            Body::empty()
        )
        .await
        .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        send(
            &fixture.app,
            Method::POST,
            "/playQueues?type=video&uri=%2Flibrary%2Fmetadata%2F404",
            Body::empty()
        )
        .await
        .status(),
        StatusCode::NOT_FOUND
    );

    let decision = send(
        &fixture.app,
        Method::GET,
        &format!("/video/:/transcode/universal/decision?ratingKey=1-1&directPlay=1"),
        Body::empty(),
    )
    .await;
    assert_eq!(decision.status(), StatusCode::OK);
    let decision_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(decision.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(
        decision_json["MediaContainer"]["directPlayDecisionCode"],
        1000
    );
    assert_eq!(
        decision_json["MediaContainer"]["Metadata"][0]["ratingKey"],
        rating_key
    );

    let conversion_decision = send(
        &fixture.app,
        Method::GET,
        "/video/:/transcode/universal/decision?ratingKey=1-1&protocol=dash&directPlay=0&directStream=1&subtitles=auto",
        Body::empty(),
    )
    .await;
    assert_eq!(conversion_decision.status(), StatusCode::NOT_IMPLEMENTED);
    assert_eq!(
        send(
            &fixture.app,
            Method::GET,
            "/video/:/transcode/universal/decision",
            Body::empty()
        )
        .await
        .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        send(
            &fixture.app,
            Method::GET,
            "/video/:/transcode/universal/decision?ratingKey=missing",
            Body::empty()
        )
        .await
        .status(),
        StatusCode::NOT_FOUND
    );

    let part = send(
        &fixture.app,
        Method::GET,
        &format!("/library/metadata/1-1/media/{}", fixture.part_id),
        Body::empty(),
    )
    .await;
    assert_eq!(part.status(), StatusCode::OK);
    let part_file = send(
        &fixture.app,
        Method::GET,
        &format!(
            "/library/parts/{}/{}/file.mkv",
            fixture.part_id, fixture.change_stamp
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(part_file.status(), StatusCode::OK);
    assert_eq!(part_file.headers()[header::ACCEPT_RANGES], "bytes");
    let download = send(
        &fixture.app,
        Method::GET,
        &format!(
            "/library/parts/{}/{}/file.mkv?download=1",
            fixture.part_id, fixture.change_stamp
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(download.status(), StatusCode::OK);
    assert_eq!(
        download.headers()[header::CONTENT_DISPOSITION],
        "attachment; filename=\"Demo.mkv\"; filename*=UTF-8''Demo.mkv"
    );
    let part_range = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri(format!(
                    "/library/parts/{}/{}/file.mkv",
                    fixture.part_id, fixture.change_stamp
                ))
                .header(header::RANGE, "bytes=2-5")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(part_range.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(part_range.headers()[header::CONTENT_RANGE], "bytes 2-5/16");
    assert_eq!(
        to_bytes(part_range.into_body(), usize::MAX)
            .await
            .unwrap()
            .as_ref(),
        b"2345"
    );
    assert_eq!(
        send(
            &fixture.app,
            Method::GET,
            &format!(
                "/library/parts/{}/{}/wrong.mkv",
                fixture.part_id, fixture.change_stamp
            ),
            Body::empty()
        )
        .await
        .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send(
            &fixture.app,
            Method::GET,
            &format!(
                "/library/parts/{}/{}/file.mkv",
                fixture.part_id, fixture.change_stamp
            ),
            Body::empty()
        )
        .await
        .status(),
        StatusCode::OK
    );

    let ranged = send(&fixture.app, Method::GET, "/media/1-1", Body::empty()).await;
    assert_eq!(ranged.status(), StatusCode::OK);
    let range_request = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/media/1-1")
                .header(header::RANGE, "bytes=2-5")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(range_request.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        range_request.headers()[header::CONTENT_RANGE],
        "bytes 2-5/16"
    );
    assert_eq!(
        to_bytes(range_request.into_body(), usize::MAX)
            .await
            .unwrap()
            .as_ref(),
        b"2345"
    );
    let invalid_range = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/media/1-1")
                .header(header::RANGE, "bytes=99-")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(invalid_range.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(
        send(&fixture.app, Method::GET, "/media/missing", Body::empty())
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send(
            &fixture.app,
            Method::PUT,
            &format!("/library/parts/{}", fixture.part_id),
            Body::empty()
        )
        .await
        .status(),
        StatusCode::OK
    );
    assert_eq!(
        send(
            &fixture.app,
            Method::PUT,
            &format!("/library/parts/{}?audioStreamID=999", fixture.part_id),
            Body::empty()
        )
        .await
        .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        send(
            &fixture.app,
            Method::GET,
            &format!("/library/streams/{}", fixture.subtitle_id),
            Body::empty()
        )
        .await
        .status(),
        StatusCode::OK
    );
    assert_eq!(
        send(
            &fixture.app,
            Method::GET,
            &format!("/library/streams/{}.srt?format=vtt", fixture.subtitle_id),
            Body::empty()
        )
        .await
        .status(),
        StatusCode::OK
    );
    assert_eq!(
        send(
            &fixture.app,
            Method::GET,
            &format!(
                "/library/streams/{}.srt.srt?format=vtt",
                fixture.subtitle_id
            ),
            Body::empty()
        )
        .await
        .status(),
        StatusCode::OK
    );
    assert_eq!(
        send(
            &fixture.app,
            Method::GET,
            "/library/streams/0.unknown",
            Body::empty()
        )
        .await
        .status(),
        StatusCode::NOT_FOUND
    );
    let thumb = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1/thumb",
        Body::empty(),
    )
    .await;
    assert_eq!(thumb.status(), StatusCode::OK);
    assert_eq!(
        to_bytes(thumb.into_body(), usize::MAX)
            .await
            .unwrap()
            .as_ref(),
        b"cover"
    );
    let photo = send(
        &fixture.app,
        Method::GET,
        "/photo/:/transcode?url=%2Flibrary%2Fmetadata%2F1-1%2Fthumb",
        Body::empty(),
    )
    .await;
    assert_eq!(photo.status(), StatusCode::OK);

    assert_eq!(
        send(
            &fixture.app,
            Method::GET,
            "/:/timeline?ratingKey=1-1&time=500&duration=1000",
            Body::empty()
        )
        .await
        .status(),
        StatusCode::OK
    );
    let progress_item = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1",
        Body::empty(),
    )
    .await;
    let progress_json: serde_json::Value = serde_json::from_slice(
        &to_bytes(progress_item.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        progress_json["MediaContainer"]["Metadata"][0]["viewOffset"],
        500
    );
    assert_eq!(
        send(&fixture.app, Method::GET, "/:/timeline", Body::empty())
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        send(
            &fixture.app,
            Method::GET,
            "/:/scrobble?ratingKey=1-1",
            Body::empty()
        )
        .await
        .status(),
        StatusCode::OK
    );
    let watched_item = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1",
        Body::empty(),
    )
    .await;
    let watched_json: serde_json::Value = serde_json::from_slice(
        &to_bytes(watched_item.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        watched_json["MediaContainer"]["Metadata"][0]["viewCount"],
        1
    );
    assert_eq!(
        send(
            &fixture.app,
            Method::GET,
            "/:/unscrobble?ratingKey=1-1",
            Body::empty()
        )
        .await
        .status(),
        StatusCode::OK
    );
    assert_eq!(
        send(&fixture.app, Method::GET, "/:/prefs", Body::empty())
            .await
            .status(),
        StatusCode::OK
    );
}

#[tokio::test]
async fn plex_continuous_play_queue_includes_following_episodes() {
    let fixture = tv_fixture();
    let continuous = send(
        &fixture.app,
        Method::POST,
        "/playQueues?type=video&uri=%2Flibrary%2Fmetadata%2Ftv-0&key=%2Flibrary%2Fmetadata%2Ftv-0&continuous=1&includeMarkers=1",
        Body::empty(),
    )
    .await;
    assert_eq!(continuous.status(), StatusCode::OK);
    let continuous: serde_json::Value =
        serde_json::from_slice(&to_bytes(continuous.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    let container = &continuous["MediaContainer"];
    assert_eq!(container["playQueueSelectedItemOffset"], 0);
    assert_eq!(container["playQueueTotalCount"], 2);
    assert_eq!(container["size"], 2);
    let items = container["Metadata"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["index"], 1);
    assert_eq!(items[1]["index"], 2);
    assert_ne!(items[0]["ratingKey"], items[1]["ratingKey"]);
    assert_eq!(
        container["playQueueSelectedMetadataItemID"],
        items[0]["ratingKey"]
    );
    let first_item_id = items[0]["playQueueItemID"].as_u64().unwrap();
    let second_item_id = items[1]["playQueueItemID"].as_u64().unwrap();
    assert_ne!(first_item_id, second_item_id);
    assert_eq!(container["playQueueSelectedItemID"], first_item_id);
    for item in items {
        assert_eq!(item["Media"][0]["decision"], "directplay");
    }

    let single = send(
        &fixture.app,
        Method::POST,
        "/playQueues?type=video&uri=%2Flibrary%2Fmetadata%2Ftv-0&key=%2Flibrary%2Fmetadata%2Ftv-0",
        Body::empty(),
    )
    .await;
    assert_eq!(single.status(), StatusCode::OK);
    let single: serde_json::Value =
        serde_json::from_slice(&to_bytes(single.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(single["MediaContainer"]["playQueueTotalCount"], 1);
    assert_eq!(single["MediaContainer"]["size"], 1);
    assert_eq!(
        single["MediaContainer"]["Metadata"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn myplex_claim_and_reachability_require_a_claimed_account() {
    let fixture = fixture();
    let claim = send(&fixture.app, Method::POST, "/myplex/claim", Body::empty()).await;
    assert_eq!(claim.status(), StatusCode::UNAUTHORIZED);

    let reachability = send(
        &fixture.app,
        Method::PUT,
        "/myplex/refreshReachability",
        Body::empty(),
    )
    .await;
    assert_eq!(reachability.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn plex_account_preferences_can_be_updated_and_read_back() {
    let fixture = fixture();
    let update = send(
        &fixture.app,
        Method::PUT,
        "/accounts/1?defaultAudioLanguage=ab&autoSelectAudio=1&defaultSubtitleLanguage=ab&subtitleMode=2",
        Body::empty(),
    )
    .await;
    assert_eq!(update.status(), StatusCode::OK);
    assert_eq!(
        fixture
            .config
            .lock()
            .unwrap()
            .plex_account_preferences
            .get("defaultAudioLanguage")
            .map(String::as_str),
        Some("ab")
    );

    let response = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/accounts/1")
                .header(header::ACCEPT, "application/json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let account: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let account = &account["MediaContainer"]["Account"][0];
    assert_eq!(account["defaultAudioLanguage"], "ab");
    assert_eq!(account["defaultSubtitleLanguage"], "ab");
    assert_eq!(account["subtitleMode"], 2);

    let response = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/accounts/1")
                .header(header::ACCEPT, "text/plain, */*; q=0.01")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/xml; charset=utf-8"
    );

    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let account_xml = String::from_utf8(body.to_vec()).unwrap();
    assert!(account_xml.contains("autoSelectAudio=\"1\""));
    assert!(account_xml.contains("defaultAudioLanguage=\"ab\""));
}

#[tokio::test]
async fn plex_language_preferences_select_default_audio_and_subtitle_streams() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    fixture.state.media_info.lock().unwrap().insert(
        media.id.clone(),
        serde_json::json!({"media":{"track":[
            {"@type":"Video", "StreamOrder":"0", "Format":"AVC"},
            {"@type":"Audio", "StreamOrder":"1", "Format":"AAC", "Channels":"2", "Language":"eng", "Title":"English"},
            {"@type":"Audio", "StreamOrder":"2", "Format":"AAC", "Channels":"2", "Language":"jpn", "Title":"Japanese"}
        ]}}),
    );

    let metadata = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1",
        Body::empty(),
    )
    .await;
    assert_eq!(metadata.status(), StatusCode::OK);
    let metadata: serde_json::Value =
        serde_json::from_slice(&to_bytes(metadata.into_body(), usize::MAX).await.unwrap()).unwrap();
    let streams = metadata["MediaContainer"]["Metadata"][0]["Media"][0]["Part"][0]["Stream"]
        .as_array()
        .unwrap();
    let audio = streams
        .iter()
        .find(|stream| stream["streamType"] == 2 && stream["selected"] == true)
        .unwrap();
    assert_eq!(audio["languageTag"], "en");
    let subtitles = streams
        .iter()
        .filter(|stream| stream["streamType"] == 3 && stream["selected"] == true)
        .collect::<Vec<_>>();
    assert_eq!(subtitles.len(), 1);
    assert_eq!(subtitles[0]["id"], fixture.subtitle_id);

    let update = send(
        &fixture.app,
        Method::PUT,
        "/accounts/1?defaultAudioLanguage=ja&defaultSubtitleLanguage=en&autoSelectAudio=1&subtitleMode=2",
        Body::empty(),
    )
    .await;
    assert_eq!(update.status(), StatusCode::OK);

    let metadata = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1",
        Body::empty(),
    )
    .await;
    let metadata: serde_json::Value =
        serde_json::from_slice(&to_bytes(metadata.into_body(), usize::MAX).await.unwrap()).unwrap();
    let streams = metadata["MediaContainer"]["Metadata"][0]["Media"][0]["Part"][0]["Stream"]
        .as_array()
        .unwrap();
    let audio = streams
        .iter()
        .find(|stream| stream["streamType"] == 2 && stream["selected"] == true)
        .unwrap();
    assert_eq!(audio["languageTag"], "ja");
    let subtitles = streams
        .iter()
        .filter(|stream| stream["streamType"] == 3 && stream["selected"] == true)
        .collect::<Vec<_>>();
    assert_eq!(subtitles.len(), 1);
    assert_eq!(subtitles[0]["id"], fixture.subtitle_id);
}

#[tokio::test]
async fn every_registered_plex_route_has_success_and_failure_cases() {
    let fixture = fixture();
    let _guard = provider_mock_context().await;
    // Subtitle search routes must never reach the network: point the
    // provider endpoints at a closed loopback port so calls refuse at once.
    crate::net::set_test_url_override("https://api.opensubtitles.com", "http://127.0.0.1:9");
    crate::net::set_test_url_override("https://metadata.provider.plex.tv", "http://127.0.0.1:9");
    let queue = send(
        &fixture.app,
        Method::POST,
        "/playQueues?type=video&uri=%2Flibrary%2Fmetadata%2F1-1",
        Body::empty(),
    )
    .await;
    assert_eq!(queue.status(), StatusCode::OK);

    let cases = [
        (Method::GET, "/?X-Plex-Product=Plex%20Test"),
        (Method::GET, "/identity"),
        (Method::GET, "/myplex/account"),
        (Method::PUT, "/myplex/account?username=user%40example.com&password=x"),
        (Method::GET, "/accounts"),
        (Method::GET, "/devices"),
        (Method::GET, "/accounts/1"),
        (Method::GET, "/activities"),
        (Method::GET, "/status/sessions"),
        (Method::GET, "/status/sessions/history/all"),
        (Method::GET, "/servers"),
        (Method::GET, "/media/providers"),
        (Method::GET, "/services/browse?includeFiles=0"),
        (Method::GET, "/security/resources"),
        (Method::GET, "/hubs"),
        (Method::GET, "/hubs/promoted"),
        (Method::GET, "/hubs/search?query=Demo"),
        (Method::GET, "/hubs/continueWatching"),
        (
            Method::PUT,
            "/actions/removeFromContinueWatching?ratingKey=1-1",
        ),
        (Method::GET, "/hubs/sections/1"),
        (
            Method::GET,
            "/hubs/sections/1/continueWatching/items?X-Plex-Container-Size=7",
        ),

        (
            Method::GET,
            "/hubs/items?identifier=movie.recommended.1",
        ),

        (Method::GET, "/hubs/metadata/1-1/related"),
        (Method::GET, "/library/sections"),
        (Method::GET, "/library/sections/prefs?type=1"),
        (
            Method::POST,
            &format!(
                "/library/sections?name=Route%20Library&type=movie&agent=tv.plex.agents.none&scanner=Plex%20Video%20Files&location={}",
                fixture.root.join("media").display()
            ),
        ),

        (Method::GET, "/system/scanners/1?action=update"),
        (Method::GET, "/library/sections/1"),
        (Method::GET, "/library/sections/1/refresh"),
        (Method::GET, "/library/sections/1/composite"),
        (Method::GET, "/library/sections/1/collections"),
        (Method::GET, "/library/sections/1/prefs"),
        (Method::PUT, "/library/sections/1/prefs?hidden=1"),
        (Method::GET, "/library/sections/1/sorts"),
        (Method::GET, "/library/sections/1/filters"),
        (Method::GET, "/library/sections/1/firstCharacter"),
        (Method::GET, "/library/sections/1/firstCharacter/D"),
        (Method::GET, "/library/sections/1/firstCharacters"),
        (Method::GET, "/library/search?query=Demo"),
        (Method::GET, "/library/all"),
        (Method::GET, "/library/sections/1/all"),
        (Method::GET, "/library/metadata/1-1"),
        (Method::GET, "/library/metadata/1-1/children"),
        (Method::GET, "/library/metadata/1-1/related"),
        (Method::GET, "/library/metadata/1-1/extras"),
        (
            Method::GET,
            &format!("/library/metadata/1-1/media/{}", fixture.part_id),
        ),
        (Method::PUT, &format!("/library/parts/{}", fixture.part_id)),
        (
            Method::GET,
            &format!(
                "/library/parts/{}/{}/file.mkv",
                fixture.part_id, fixture.change_stamp
            ),
        ),
        (
            Method::GET,
            &format!("/library/streams/{}.srt", fixture.subtitle_id),
        ),
        (
            Method::POST,
            "/playQueues?type=video&uri=%2Flibrary%2Fmetadata%2F1-1",
        ),
        (Method::GET, "/playQueues/1"),
        (Method::GET, "/playlists"),
        (
            Method::POST,
            "/playlists?title=Route%20Test&playlistType=video&smart=0",
        ),
        (Method::GET, "/library/collections"),
        (
            Method::POST,
            "/library/collections?title=Route%20Collection&sectionId=1&smart=0",
        ),
        (Method::GET, "/library/metadata/1-1/thumb"),
        (Method::GET, "/library/metadata/1-1/art"),
        (Method::GET, "/media/1-1"),
        (Method::HEAD, "/media/1-1"),
        (
            Method::GET,
            "/video/:/transcode/universal/decision?ratingKey=1-1",
        ),
        (
            Method::GET,
            "/photo/:/transcode?url=%2Flibrary%2Fmetadata%2F1-1%2Fthumb",
        ),
        (Method::GET, "/:/timeline?ratingKey=1-1&time=100"),
        (Method::GET, "/:/scrobble?ratingKey=1-1"),
        (Method::GET, "/:/unscrobble?ratingKey=1-1"),
        (Method::GET, "/:/prefs"),
        (Method::GET, "/library/metadata/1-1/subtitles?language=en"),
    ];

    for (method, uri) in cases {
        let response = send(&fixture.app, method.clone(), uri, Body::empty()).await;
        let expected_status = if method == Method::POST && uri.starts_with("/library/sections?") {
            StatusCode::OK
        } else if method == Method::POST
            && (uri.starts_with("/playlists?") || uri.starts_with("/library/collections?"))
        {
            StatusCode::CREATED
        } else {
            StatusCode::OK
        };
        assert_eq!(
            response.status(),
            expected_status,
            "{method} {uri} did not dispatch successfully"
        );
        if uri.starts_with("/video/:/") || uri.starts_with("/photo/:/") || uri.starts_with("/:/") {
            continue;
        }
        let (failure_uri, failure_status) = if uri == "/library/sections/1" {
            ("/library/sections/999", StatusCode::NOT_FOUND)
        } else if uri.starts_with("/media/") {
            ("/media/no-such-item", StatusCode::NOT_FOUND)
        } else if uri.starts_with("/myplex/account") {
            // The real PMS (server.py, per rex) checks no verb on this route,
            // so DELETE dispatches to the same handler as GET/PUT.
            (uri, StatusCode::OK)
        } else if uri.starts_with("/library/streams/") {
            // DELETE /library/streams removes a downloaded subtitle
            // (plexapi's removeSubtitles); an unknown stream is not found.
            (uri, StatusCode::NOT_FOUND)
        } else {
            (uri, StatusCode::METHOD_NOT_ALLOWED)
        };
        assert_eq!(
            send(&fixture.app, Method::DELETE, failure_uri, Body::empty())
                .await
                .status(),
            failure_status,
            "DELETE {failure_uri} did not produce its expected failure"
        );
    }

    // Axum's in-process oneshot service has no Hyper OnUpgrade extension,
    // so it can verify dispatch and the expected upgrade rejection only.
    let websocket = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/:/websockets/notifications")
                .header(header::CONNECTION, "Upgrade")
                .header(header::UPGRADE, "websocket")
                .header("sec-websocket-version", "13")
                .header("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(websocket.status(), StatusCode::UPGRADE_REQUIRED);
}

#[tokio::test]
async fn plex_section_prefs_returns_library_settings_for_movies_and_tv() {
    for (fixture, expected_size, expected_tv_setting) in
        [(fixture(), 18, false), (tv_fixture(), 22, true)]
    {
        let response = send(
            &fixture.app,
            Method::GET,
            "/library/sections/1/prefs",
            Body::empty(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let body: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        let settings = body["MediaContainer"]["Setting"].as_array().unwrap();
        assert_eq!(body["MediaContainer"]["size"], expected_size);
        assert_eq!(settings.len(), expected_size);
        assert_eq!(
            settings
                .iter()
                .any(|setting| setting["id"] == "episodeSort"),
            expected_tv_setting
        );
        assert!(settings.iter().any(|setting| {
            setting["id"] == "collectionMode"
                && setting["enumValues"]
                    .as_str()
                    .unwrap()
                    .contains("2:Show both")
        }));
        assert!(settings.iter().all(|setting| {
            setting["value"].is_string()
                && setting["default"].is_string()
                && setting["hidden"] == false
                && setting["advanced"] == false
                && setting["group"] == ""
        }));
    }
}

#[tokio::test]
async fn plex_global_section_prefs_validates_type_and_agent_prefs_route_is_available() {
    let fixture = fixture();
    let response = send(
        &fixture.app,
        Method::GET,
        "/library/sections/prefs?type=1&agent=tv.plex.agents.none",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(body["MediaContainer"]["size"], 18);

    let missing_type = send(
        &fixture.app,
        Method::GET,
        "/library/sections/prefs",
        Body::empty(),
    )
    .await;
    assert_eq!(missing_type.status(), StatusCode::BAD_REQUEST);

    let agent_prefs = send(
        &fixture.app,
        Method::GET,
        "/:/plugins/tv.plex.agents.none/prefs",
        Body::empty(),
    )
    .await;
    assert_eq!(agent_prefs.status(), StatusCode::OK);
    let body: serde_json::Value =
        serde_json::from_slice(&to_bytes(agent_prefs.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    assert_eq!(body["MediaContainer"]["size"], 0);

    let unknown_agent = send(
        &fixture.app,
        Method::GET,
        "/:/plugins/unknown.agent/prefs",
        Body::empty(),
    )
    .await;
    assert_eq!(unknown_agent.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn plex_section_prefs_put_persists_preferences_and_rejects_empty_updates() {
    let fixture = fixture();
    let response = send(
        &fixture.app,
        Method::PUT,
        "/library/sections/1/prefs?hidden=1&collectionMode=0",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    {
        let config = fixture.config.lock().unwrap();
        let preferences = config.libraries[0].plex_preferences.as_ref().unwrap();
        assert_eq!(preferences.get("hidden").map(String::as_str), Some("1"));
        assert_eq!(
            preferences.get("collectionMode").map(String::as_str),
            Some("0")
        );
    }

    let missing_preferences = send(
        &fixture.app,
        Method::PUT,
        "/library/sections/1/prefs",
        Body::empty(),
    )
    .await;
    assert_eq!(missing_preferences.status(), StatusCode::BAD_REQUEST);

    let missing_section = send(
        &fixture.app,
        Method::PUT,
        "/library/sections/99/prefs?hidden=1",
        Body::empty(),
    )
    .await;
    assert_eq!(missing_section.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn plex_services_browse_lists_directories_and_optional_files() {
    let fixture = fixture();
    let root_response = send(
        &fixture.app,
        Method::GET,
        "/services/browse?includeFiles=0",
        Body::empty(),
    )
    .await;
    assert_eq!(root_response.status(), StatusCode::OK);

    let parent = fixture.root.join("browse");
    let child = parent.join("Child Folder");
    std::fs::create_dir_all(&child).unwrap();
    std::fs::write(parent.join("sample.mkv"), b"sample").unwrap();
    let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .encode(parent.to_string_lossy().as_bytes());

    let directories = send(
        &fixture.app,
        Method::GET,
        &format!("/services/browse/{encoded}?includeFiles=0"),
        Body::empty(),
    )
    .await;
    assert_eq!(directories.status(), StatusCode::OK);
    let body = String::from_utf8(
        to_bytes(directories.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(body.contains("<Path"));
    assert!(body.contains(&child.to_string_lossy().to_string()));
    assert!(!body.contains("<File"));

    let files = send(
        &fixture.app,
        Method::GET,
        &format!("/services/browse/{encoded}?includeFiles=1"),
        Body::empty(),
    )
    .await;
    assert_eq!(files.status(), StatusCode::OK);
    let body = String::from_utf8(
        to_bytes(files.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(body.contains("<File"));

    let invalid_path = send(
        &fixture.app,
        Method::GET,
        "/services/browse/not-base64",
        Body::empty(),
    )
    .await;
    assert_eq!(invalid_path.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn plex_system_agents_returns_movie_languages_as_xml() {
    let fixture = fixture();
    let mut bodies = Vec::new();
    for uri in [
        "/system/agents?mediaType=1&",
        "/system/agents?mediaType=2&action=update&X-Plex-Token=test",
    ] {
        let response = send(&fixture.app, Method::GET, uri, Body::empty()).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[header::CONTENT_TYPE], "application/xml");
        bodies.push(
            String::from_utf8(
                to_bytes(response.into_body(), usize::MAX)
                    .await
                    .unwrap()
                    .to_vec(),
            )
            .unwrap(),
        );
    }
    assert_eq!(bodies[0], bodies[1]);
    let body = &bodies[0];
    assert!(
        body.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?><MediaContainer size=\"3\">")
    );
    assert_eq!(body.matches("<Agent ").count(), 3);
    assert_eq!(body.matches("<Language ").count(), 135);
    assert_eq!(body.matches("default=\"1\"").count(), 3);
    assert!(body.contains("identifier=\"tv.plex.agents.movie\" name=\"Plex Movie\""));
    assert!(body.contains("code=\"en-US\" title=\"English\" default=\"1\""));
    assert!(body.contains("code=\"nb-NO\" title=\"Norwegian Bokm&#229;l\""));

    assert_eq!(
        send(&fixture.app, Method::GET, "/system/agents", Body::empty())
            .await
            .status(),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        send(
            &fixture.app,
            Method::GET,
            "/system/agents?mediaType=3",
            Body::empty(),
        )
        .await
        .status(),
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn plex_section_put_adds_locations_and_preserves_existing_folders() {
    let fixture = fixture();
    let existing = fixture.root.join("media");
    let added = fixture.root.join("more-media");
    let duplicate = fixture.root.join("more-media-2");
    std::fs::create_dir_all(&added).unwrap();
    std::fs::create_dir_all(&duplicate).unwrap();
    let added = tokio::fs::canonicalize(added).await.unwrap();
    let duplicate = tokio::fs::canonicalize(duplicate).await.unwrap();

    let uri = format!(
        "/library/sections/1?agent=tv.plex.agents.movie&locations={}&locations={}&locations={}",
        existing.display(),
        added.display(),
        duplicate.display()
    );
    let response = send(&fixture.app, Method::PUT, &uri, Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);

    {
        let config = fixture.config.lock().unwrap();
        assert_eq!(
            config.libraries[0].folders,
            vec![existing.clone(), added.clone(), duplicate.clone()]
        );
    }

    let sections = send(
        &fixture.app,
        Method::GET,
        "/library/sections",
        Body::empty(),
    )
    .await;
    let sections: serde_json::Value =
        serde_json::from_slice(&to_bytes(sections.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(
        sections["MediaContainer"]["Directory"][0]["Location"]
            .as_array()
            .unwrap()
            .len(),
        3
    );

    let missing_agent = send(
        &fixture.app,
        Method::PUT,
        &format!("/library/sections/1?locations={}", added.display()),
        Body::empty(),
    )
    .await;
    assert_eq!(missing_agent.status(), StatusCode::BAD_REQUEST);

    let invalid_location = send(
        &fixture.app,
        Method::PUT,
        "/library/sections/1?agent=tv.plex.agents.movie&locations=%2Fdoes-not-exist",
        Body::empty(),
    )
    .await;
    assert_eq!(invalid_location.status(), StatusCode::BAD_REQUEST);

    let unknown_section = send(
        &fixture.app,
        Method::PUT,
        &format!(
            "/library/sections/99?agent=tv.plex.agents.movie&locations={}",
            added.display()
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(unknown_section.status(), StatusCode::NOT_FOUND);

    let tv_fixture = tv_fixture();
    let tv_folder = tv_fixture.root.join("more-tv");
    std::fs::create_dir_all(&tv_folder).unwrap();
    let tv_folder = tokio::fs::canonicalize(tv_folder).await.unwrap();
    let response = send(
        &tv_fixture.app,
        Method::PUT,
        &format!(
            "/library/sections/1?agent=tv.plex.agents.series&locations={}",
            tv_folder.display()
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        tv_fixture.config.lock().unwrap().libraries[0].folders.len(),
        2
    );
}

#[tokio::test]
async fn plex_section_put_updates_optional_section_fields_without_locations() {
    let fixture = fixture();
    let response = send(
        &fixture.app,
        Method::PUT,
        "/library/sections/1?agent=tv.plex.agents.movie&name=Renamed&scanner=Plex%20Video%20Files&language=fr&metadataAgentProviderGroupId=77&prefs%5Bhidden%5D=2",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);

    {
        let config = fixture.config.lock().unwrap();
        let library = &config.libraries[0];
        assert_eq!(library.name, "Renamed");
        assert_eq!(library.plex_agent.as_deref(), Some("tv.plex.agents.movie"));
        assert_eq!(library.plex_scanner.as_deref(), Some("Plex Video Files"));
        assert_eq!(library.plex_language.as_deref(), Some("fr"));
        assert_eq!(library.metadata_agent_provider_group_id, Some(77));
        assert_eq!(
            library.plex_preferences.as_ref().unwrap().get("hidden"),
            Some(&"2".to_owned())
        );
        assert_eq!(library.folders.len(), 1);
    }

    let connection = fixture.db.lock().unwrap();
    let renamed_count: i64 = connection
        .query_row(
            "SELECT COUNT(*) FROM library_groups WHERE name = 'Renamed'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(renamed_count, 1);
    drop(connection);

    let preferences = send(
        &fixture.app,
        Method::GET,
        "/library/sections/1/prefs",
        Body::empty(),
    )
    .await;
    let preferences: serde_json::Value =
        serde_json::from_slice(&to_bytes(preferences.into_body(), usize::MAX).await.unwrap())
            .unwrap();
    let hidden = preferences["MediaContainer"]["Setting"]
        .as_array()
        .unwrap()
        .iter()
        .find(|setting| setting["id"] == "hidden")
        .unwrap();
    assert_eq!(hidden["value"], "2");

    let xml_response = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/library/sections/1?agent=tv.plex.agents.movie")
                .header(header::ACCEPT, "application/xml")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(xml_response.status(), StatusCode::OK);
    assert_eq!(
        xml_response.headers().get(header::CONTENT_TYPE).unwrap(),
        "application/xml"
    );
    let xml = String::from_utf8(
        to_bytes(xml_response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(xml.contains("<Directory"));
    assert!(xml.contains("title=\"Renamed\""));
}

#[tokio::test]
async fn plex_desktop_bootstrap_endpoints_return_compatible_containers() {
    let fixture = fixture();

    let sections = send(
        &fixture.app,
        Method::GET,
        "/library/sections",
        Body::empty(),
    )
    .await;
    assert_eq!(sections.status(), StatusCode::OK);
    let sections: serde_json::Value =
        serde_json::from_slice(&to_bytes(sections.into_body(), usize::MAX).await.unwrap()).unwrap();
    let container = &sections["MediaContainer"];
    assert_eq!(container["size"], 1);
    assert_eq!(container["allowSync"], false);
    assert_eq!(container["title1"], "Plex Library");
    let directory = &container["Directory"][0];
    assert_eq!(directory["allowSync"], true);
    assert_eq!(directory["filters"], true);
    assert_eq!(directory["key"], "1");
    assert_eq!(directory["type"], "movie");
    assert_eq!(directory["metadataAgentProviderGroupId"], 1);
    assert!(directory["createdAt"].as_u64().unwrap() > 0);
    assert_eq!(
        directory["contentChangedAt"],
        super::library_catalog_updated_at(&fixture.state)
    );
    assert_eq!(directory["content"], true);
    assert_eq!(directory["directory"], true);
    assert_eq!(directory["hidden"], 0);
    assert_eq!(directory["Location"][0]["id"], 1);
    assert_eq!(
        directory["Location"][0]["path"],
        fixture.root.join("media").to_str().unwrap()
    );

    let tv_fixture = tv_fixture();
    let sections = send(
        &tv_fixture.app,
        Method::GET,
        "/library/sections",
        Body::empty(),
    )
    .await;
    let sections: serde_json::Value =
        serde_json::from_slice(&to_bytes(sections.into_body(), usize::MAX).await.unwrap()).unwrap();
    let directory = &sections["MediaContainer"]["Directory"][0];
    assert_eq!(directory["type"], "show");
    assert_eq!(directory["metadataAgentProviderGroupId"], 2);
    assert_eq!(
        directory["Location"][0]["path"],
        tv_fixture.root.join("media").to_str().unwrap()
    );

    let movie_scanners = send(
        &fixture.app,
        Method::GET,
        "/system/scanners/1?action=update",
        Body::empty(),
    )
    .await;
    assert_eq!(movie_scanners.status(), StatusCode::OK);
    assert_eq!(
        movie_scanners.headers()[header::CONTENT_TYPE],
        "application/xml"
    );
    let movie_scanners = String::from_utf8(
        to_bytes(movie_scanners.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert_eq!(
        movie_scanners,
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><MediaContainer><Scanner name=\"Plex Movie\" /><Scanner name=\"Plex Video Files\" /></MediaContainer>"
    );

    let tv_scanners = send(
        &tv_fixture.app,
        Method::GET,
        "/system/scanners/1?action=update",
        Body::empty(),
    )
    .await;
    let tv_scanners = String::from_utf8(
        to_bytes(tv_scanners.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(tv_scanners.contains("<Scanner name=\"Plex TV Series\" />"));
    assert!(tv_scanners.contains("<Scanner name=\"Plex Series Scanner\" />"));
    assert_eq!(
        send(
            &fixture.app,
            Method::GET,
            "/system/scanners/99?action=update",
            Body::empty(),
        )
        .await
        .status(),
        StatusCode::NOT_FOUND
    );

    let devices = send(&fixture.app, Method::GET, "/devices", Body::empty()).await;
    assert_eq!(devices.status(), StatusCode::OK);
    let devices: serde_json::Value =
        serde_json::from_slice(&to_bytes(devices.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(devices["MediaContainer"]["size"], 0);
    assert_eq!(devices["MediaContainer"]["Device"], serde_json::json!([]));

    let history = send(
        &fixture.app,
        Method::GET,
        "/status/sessions/history/all",
        Body::empty(),
    )
    .await;
    assert_eq!(history.status(), StatusCode::OK);
    let history: serde_json::Value =
        serde_json::from_slice(&to_bytes(history.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(history["MediaContainer"]["size"], 0);
    assert_eq!(history["MediaContainer"]["totalSize"], 0);
    assert_eq!(history["MediaContainer"]["offset"], 0);
    assert_eq!(history["MediaContainer"]["Metadata"], serde_json::json!([]));

    let accounts = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/accounts")
                .header(header::ACCEPT, "application/json")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(accounts.status(), StatusCode::OK);
    let accounts: serde_json::Value =
        serde_json::from_slice(&to_bytes(accounts.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(accounts["MediaContainer"]["Account"][0]["id"], 1);
}

#[tokio::test]
async fn static_playlists_support_crud_and_item_management() {
    let fixture = fixture();
    let created = send(
        &fixture.app,
        Method::POST,
        "/playlists?title=Favorites&playlistType=video&smart=0",
        Body::empty(),
    )
    .await;
    assert_eq!(created.status(), StatusCode::CREATED);
    let created: serde_json::Value =
        serde_json::from_slice(&to_bytes(created.into_body(), usize::MAX).await.unwrap()).unwrap();
    let playlist_id = created["MediaContainer"]["Metadata"][0]["ratingKey"]
        .as_str()
        .unwrap();
    assert_eq!(
        created["MediaContainer"]["Metadata"][0]["playlistType"],
        "video"
    );
    assert_eq!(created["MediaContainer"]["Metadata"][0]["smart"], false);

    let listed = send(
        &fixture.app,
        Method::GET,
        "/playlists?playlistType=video",
        Body::empty(),
    )
    .await;
    assert_eq!(listed.status(), StatusCode::OK);
    let listed: serde_json::Value =
        serde_json::from_slice(&to_bytes(listed.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(listed["MediaContainer"]["size"], 1);

    let updated = send(
        &fixture.app,
        Method::PUT,
        &format!("/playlists/{playlist_id}?title=Renamed"),
        Body::empty(),
    )
    .await;
    assert_eq!(updated.status(), StatusCode::OK);

    let added = send(
        &fixture.app,
        Method::PUT,
        &format!(
            "/playlists/{playlist_id}/items?uri=server%3A%2F%2Fmplex-test%2Fcom.plexapp.plugins.library%2Flibrary%2Fmetadata%2F1-1"
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(added.status(), StatusCode::OK);

    let items = send(
        &fixture.app,
        Method::GET,
        &format!("/playlists/{playlist_id}/items"),
        Body::empty(),
    )
    .await;
    assert_eq!(items.status(), StatusCode::OK);
    let items: serde_json::Value =
        serde_json::from_slice(&to_bytes(items.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(items["MediaContainer"]["size"], 1);
    assert_eq!(items["MediaContainer"]["Metadata"][0]["title"], "Demo");
    let item_id = items["MediaContainer"]["Metadata"][0]["playlistItemID"]
        .as_i64()
        .unwrap();

    let moved = send(
        &fixture.app,
        Method::PUT,
        &format!("/playlists/{playlist_id}/items/{item_id}/move?after=-1"),
        Body::empty(),
    )
    .await;
    assert_eq!(moved.status(), StatusCode::NO_CONTENT);

    let removed = send(
        &fixture.app,
        Method::DELETE,
        &format!("/playlists/{playlist_id}/items/{item_id}"),
        Body::empty(),
    )
    .await;
    assert_eq!(removed.status(), StatusCode::NO_CONTENT);
    let cleared = send(
        &fixture.app,
        Method::DELETE,
        &format!("/playlists/{playlist_id}/items"),
        Body::empty(),
    )
    .await;
    assert_eq!(cleared.status(), StatusCode::NO_CONTENT);

    let deleted = send(
        &fixture.app,
        Method::DELETE,
        &format!("/playlists/{playlist_id}"),
        Body::empty(),
    )
    .await;
    assert_eq!(deleted.status(), StatusCode::NO_CONTENT);
    let missing = send(
        &fixture.app,
        Method::GET,
        &format!("/playlists/{playlist_id}"),
        Body::empty(),
    )
    .await;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);

    let invalid_smart = send(
        &fixture.app,
        Method::POST,
        "/playlists?title=Smart&playlistType=video&smart=1",
        Body::empty(),
    )
    .await;
    assert_eq!(invalid_smart.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn static_collections_support_listing_and_item_management() {
    let fixture = fixture();
    let created = send(
        &fixture.app,
        Method::POST,
        "/library/collections?title=Favorites&sectionId=1&smart=0",
        Body::empty(),
    )
    .await;
    assert_eq!(created.status(), StatusCode::CREATED);
    let created: serde_json::Value =
        serde_json::from_slice(&to_bytes(created.into_body(), usize::MAX).await.unwrap()).unwrap();
    let collection_id = created["MediaContainer"]["Metadata"][0]["ratingKey"]
        .as_str()
        .unwrap();

    let listed = send(
        &fixture.app,
        Method::GET,
        "/library/collections?sectionId=1",
        Body::empty(),
    )
    .await;
    assert_eq!(listed.status(), StatusCode::OK);
    let listed: serde_json::Value =
        serde_json::from_slice(&to_bytes(listed.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(listed["MediaContainer"]["size"], 1);

    let section_collections = send(
        &fixture.app,
        Method::GET,
        "/library/sections/1/collections",
        Body::empty(),
    )
    .await;
    assert_eq!(section_collections.status(), StatusCode::OK);
    let section_collections: serde_json::Value = serde_json::from_slice(
        &to_bytes(section_collections.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        section_collections["MediaContainer"]["Metadata"][0]["title"],
        "Favorites"
    );

    let added = send(
        &fixture.app,
        Method::PUT,
        &format!(
            "/library/collections/{collection_id}/items?uri=server%3A%2F%2Fmplex-test%2Fcom.plexapp.plugins.library%2Flibrary%2Fmetadata%2F1-1"
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(added.status(), StatusCode::OK);

    let duplicate = send(
        &fixture.app,
        Method::PUT,
        &format!(
            "/library/collections/{collection_id}/items?uri=server%3A%2F%2Fmplex-test%2Fcom.plexapp.plugins.library%2Flibrary%2Fmetadata%2F1-1"
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(duplicate.status(), StatusCode::OK);

    let items = send(
        &fixture.app,
        Method::GET,
        &format!("/library/collections/{collection_id}/items"),
        Body::empty(),
    )
    .await;
    assert_eq!(items.status(), StatusCode::OK);
    let items: serde_json::Value =
        serde_json::from_slice(&to_bytes(items.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(items["MediaContainer"]["size"], 1);
    assert_eq!(items["MediaContainer"]["Metadata"][0]["title"], "Demo");
    let media_rating_key = items["MediaContainer"]["Metadata"][0]["ratingKey"]
        .as_str()
        .unwrap();

    let removed = send(
        &fixture.app,
        Method::PUT,
        &format!("/library/collections/{collection_id}/items/{media_rating_key}"),
        Body::empty(),
    )
    .await;
    assert_eq!(removed.status(), StatusCode::OK);

    let missing_item = send(
        &fixture.app,
        Method::PUT,
        &format!("/library/collections/{collection_id}/items/{media_rating_key}"),
        Body::empty(),
    )
    .await;
    assert_eq!(missing_item.status(), StatusCode::NOT_FOUND);
    let items = send(
        &fixture.app,
        Method::GET,
        &format!("/library/collections/{collection_id}/items"),
        Body::empty(),
    )
    .await;
    let items: serde_json::Value =
        serde_json::from_slice(&to_bytes(items.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(items["MediaContainer"]["Metadata"], serde_json::json!([]));

    let smart = send(
        &fixture.app,
        Method::POST,
        "/library/collections?title=Smart&sectionId=1&smart=1",
        Body::empty(),
    )
    .await;
    assert_eq!(smart.status(), StatusCode::BAD_REQUEST);
    let missing_section = send(
        &fixture.app,
        Method::POST,
        "/library/collections?title=Missing&sectionId=2",
        Body::empty(),
    )
    .await;
    assert_eq!(missing_section.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn plex_library_all_lists_filtered_and_paged_media() {
    let fixture = fixture();

    let response = send(&fixture.app, Method::GET, "/library/all", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let response: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(response["MediaContainer"]["size"], 1);
    assert_eq!(response["MediaContainer"]["totalSize"], 1);
    assert_eq!(response["MediaContainer"]["Metadata"][0]["type"], "movie");
    assert_eq!(response["MediaContainer"]["Metadata"][0]["title"], "Demo");

    let filtered = send(
        &fixture.app,
        Method::GET,
        "/library/all?type=1&title==Demo",
        Body::empty(),
    )
    .await;
    let filtered: serde_json::Value =
        serde_json::from_slice(&to_bytes(filtered.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(filtered["MediaContainer"]["size"], 1);

    let episodes = send(
        &fixture.app,
        Method::GET,
        "/library/all?type=4",
        Body::empty(),
    )
    .await;
    let episodes: serde_json::Value =
        serde_json::from_slice(&to_bytes(episodes.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(episodes["MediaContainer"]["size"], 0);

    let page = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/library/all")
                .header("X-Plex-Container-Start", "1")
                .header("X-Plex-Container-Size", "1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    let page: serde_json::Value =
        serde_json::from_slice(&to_bytes(page.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(page["MediaContainer"]["size"], 0);
    assert_eq!(page["MediaContainer"]["offset"], 1);
    assert_eq!(page["MediaContainer"]["totalSize"], 1);

    let tv_fixture = tv_fixture();
    for (uri, expected_type, expected_count) in [
        ("/library/all", "show", 1),
        ("/library/all?type=3", "season", 1),
        ("/library/all?type=4", "episode", 2),
    ] {
        let response = send(&tv_fixture.app, Method::GET, uri, Body::empty()).await;
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
        let response: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        let items = response["MediaContainer"]["Metadata"].as_array().unwrap();
        assert_eq!(items.len(), expected_count, "{uri}");
        assert_eq!(items[0]["type"], expected_type, "{uri}");
    }
}

#[tokio::test]
async fn every_official_pms_openapi_operation_has_a_real_router_test() {
    let inventory: PlexApiInventory =
        serde_json::from_str(include_str!("../plex_pms_api_inventory.json"))
            .expect("checked-in PMS API inventory must be valid JSON");
    assert_eq!(inventory.spec_version, "1.2.3");
    assert_eq!(inventory.operations.len(), inventory.operation_count);
    assert_eq!(inventory.operation_count, 261);

    let fixture = fixture();
    let _guard = provider_mock_context().await;
    // The implemented on-demand subtitle search must stay hermetic: point
    // the provider endpoints at a closed loopback port so calls refuse at
    // once instead of reaching the network.
    crate::net::set_test_url_override("https://api.opensubtitles.com", "http://127.0.0.1:9");
    crate::net::set_test_url_override("https://metadata.provider.plex.tv", "http://127.0.0.1:9");
    let delete_probe = format!(
        "/library/sections?name=Delete%20Probe&type=movie&agent=tv.plex.agents.none&location={}",
        fixture.root.join("media").display()
    );
    let response = send(&fixture.app, Method::POST, &delete_probe, Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    // `expected_status` is the checked-in baseline, including expected
    // 404/405 results for documented operations not implemented yet.
    // When an operation is implemented, update its status alongside
    // request/response assertions rather than masking the old gap.
    let initial_queue = send(
        &fixture.app,
        Method::POST,
        "/playQueues?type=video&uri=%2Flibrary%2Fmetadata%2F1-1&key=%2Flibrary%2Fmetadata%2F1-1",
        Body::empty(),
    )
    .await;
    assert_eq!(initial_queue.status(), StatusCode::OK);
    for operation in &inventory.operations {
        let method = Method::from_bytes(operation.method.as_bytes())
            .unwrap_or_else(|_| panic!("invalid HTTP method: {}", operation.method));
        let mut uri = inventory_request_path(&operation.path, &fixture);
        match operation.operation_id.as_str() {
            "playQueuePostSlash" => uri.push_str(
                "?type=video&uri=%2Flibrary%2Fmetadata%2F1-1&key=%2Flibrary%2Fmetadata%2F1-1",
            ),
            "transcodeStart" => uri.push_str("?path=%2Flibrary%2Fmetadata%2F1-1"),
            "transcodeDecision" => uri.push_str("?ratingKey=1-1"),
            "imageTranscode" => uri.push_str("?url=%2Flibrary%2Fmetadata%2F1-1%2Fthumb"),
            "libraryPostSection" => uri.push_str(&format!(
                "?name=OpenAPI%20Section&type=1&agent=tv.plex.agents.none&language=en-US&locations={}",
                fixture.root.join("media").display()
            )),
            "libraryDeleteSection" => uri = "/library/sections/2".to_owned(),
            "libraryGetSectionsPrefs" => {
                uri.push_str("?type=1&agent=tv.plex.agents.none")
            },
            "librarySectionPutPrefs" => uri.push_str("?hidden=0"),

            "librarySectionPutSection" => uri.push_str(&format!(
                "?agent=tv.plex.agents.movie&locations={}",
                fixture.root.join("media").display()
            )),

            _ => {}
        }
        let request = Request::builder()
            .method(method.clone())
            .uri(&uri)
            .header(header::ACCEPT, "application/json")
            .header("X-Plex-Product", "mplex-openapi-tests")
            .header("X-Plex-Client-Identifier", "mplex-openapi-tests")
            .body(Body::empty())
            .unwrap_or_else(|error| {
                panic!("could not build {} {} test request: {error}", method, uri)
            });
        let response = fixture
            .app
            .clone()
            .oneshot(request)
            .await
            .unwrap_or_else(|error| panic!("router failed for {} {}: {error}", method, uri));
        let status = response.status();
        eprintln!(
            "PMS_OPERATION_STATUS\t{}\t{}\t{}\t{}\t{}",
            operation.operation_id,
            operation.method,
            uri,
            status.as_u16(),
            operation.summary
        );
        assert_eq!(
            status.as_u16(),
            operation.expected_status,
            "{} {} ({}) status changed",
            method,
            uri,
            operation.operation_id
        );
    }
}

#[tokio::test]
async fn plex_route_errors_are_explicit_for_unknown_resources_and_bad_requests() {
    let fixture = fixture();
    let failures = [
        (Method::GET, "/accounts/2", StatusCode::NOT_FOUND),
        (
            Method::GET,
            "/hubs/sections/1/not-a-hub",
            StatusCode::NOT_FOUND,
        ),
        (Method::GET, "/library/sections/99", StatusCode::NOT_FOUND),
        (
            Method::GET,
            "/library/sections/99/refresh",
            StatusCode::NOT_FOUND,
        ),
        (
            Method::GET,
            "/library/sections/0/refresh",
            StatusCode::NOT_FOUND,
        ),
        (
            Method::GET,
            "/library/sections/99/collections",
            StatusCode::NOT_FOUND,
        ),
        (
            Method::GET,
            "/library/sections/99/prefs",
            StatusCode::NOT_FOUND,
        ),
        (
            Method::GET,
            "/library/sections/99/sorts",
            StatusCode::NOT_FOUND,
        ),
        (
            Method::GET,
            "/library/sections/99/filters",
            StatusCode::NOT_FOUND,
        ),
        (
            Method::GET,
            "/library/sections/99/firstCharacter",
            StatusCode::NOT_FOUND,
        ),
        (
            Method::GET,
            "/library/sections/99/firstCharacter/A",
            StatusCode::NOT_FOUND,
        ),
        (
            Method::GET,
            "/library/sections/99/firstCharacters",
            StatusCode::NOT_FOUND,
        ),
        (Method::GET, "/library/search", StatusCode::BAD_REQUEST),
        (Method::GET, "/hubs/search", StatusCode::BAD_REQUEST),
        (Method::GET, "/hubs/items", StatusCode::BAD_REQUEST),
        (
            Method::GET,
            "/hubs/items?identifier=movie.recommended.99",
            StatusCode::NOT_FOUND,
        ),
        (
            Method::GET,
            "/library/metadata/missing/related",
            StatusCode::BAD_REQUEST,
        ),
        (
            Method::GET,
            "/library/metadata/missing/extras",
            StatusCode::NOT_FOUND,
        ),
        (
            Method::GET,
            "/library/metadata/missing/media/1",
            StatusCode::NOT_FOUND,
        ),
        (Method::PUT, "/library/parts/missing", StatusCode::NOT_FOUND),
        (Method::GET, "/playQueues/999", StatusCode::NOT_FOUND),
        (
            Method::GET,
            "/playQueues/not-a-number",
            StatusCode::BAD_REQUEST,
        ),
        (
            Method::GET,
            "/library/metadata/missing/thumb",
            StatusCode::NOT_FOUND,
        ),
        (
            Method::GET,
            "/library/metadata/missing/art",
            StatusCode::NOT_FOUND,
        ),
        (Method::GET, "/media/missing", StatusCode::NOT_FOUND),
        (Method::GET, "/photo/:/transcode", StatusCode::BAD_REQUEST),
        (
            Method::GET,
            "/video/:/transcode/universal/decision",
            StatusCode::BAD_REQUEST,
        ),
        (Method::GET, "/:/timeline", StatusCode::BAD_REQUEST),
        (Method::GET, "/:/scrobble", StatusCode::BAD_REQUEST),
        (Method::GET, "/:/unscrobble", StatusCode::BAD_REQUEST),
        (Method::POST, "/identity", StatusCode::METHOD_NOT_ALLOWED),
    ];

    for (method, uri, expected) in failures {
        let response = send(&fixture.app, method.clone(), uri, Body::empty()).await;
        assert_eq!(
            response.status(),
            expected,
            "{method} {uri} returned an unexpected failure response"
        );
    }
}

#[tokio::test]
async fn dashboard_settings_tab_shows_live_charts_without_entering_browse_navigation() {
    let fixture = fixture();
    let response = send(
        &fixture.app,
        Method::GET,
        "/settings?tab=dashboard",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let page = body_string(response).await;
    assert!(page.contains("src=\"/web/app.js\""));

    // The dashboard tab (live charts, scans, activities, filesystems) renders
    // client-side from the settings view module.
    let view_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/settings.js", Body::empty()).await,
    )
    .await;
    for needle in [
        "id=\"dashboard-heading\"",
        "id=\"dashboard-cpu-chart\"",
        "id=\"dashboard-memory-chart\"",
        "id=\"dashboard-network-chart\"",
        "id=\"dashboard-disk-chart\"",
        "id=\"dashboard-activities-body\"",
        "id=\"dashboard-disks-body\"",
        "id=\"dashboard-scan-progress\"",
        "id=\"dashboard-scan-empty\"",
        "fetch(\"/web/dashboard/stats\"",
        "window.__harbingerDashboardCleanup",
        "setInterval(refresh, 2000)",
    ] {
        assert!(view_js.contains(needle), "dashboard is missing {needle}");
    }
    let shell = body_string(send(&fixture.app, Method::GET, "/", Body::empty()).await).await;
    assert!(!shell.contains("href=\"/dashboard\""));
    assert!(shell.contains("href=\"/settings?tab=dashboard\">Dashboard</a>"));
}

#[tokio::test]
async fn dashboard_stats_reports_samples_and_active_tasks() {
    let fixture = fixture();
    fixture.state.metrics.record(super::metrics::MetricSample {
        at: 1_700_000_000,
        host_cpu_percent: 42.5,
        process_cpu_percent: 12.25,
        host_memory_used_bytes: 4_000,
        host_memory_total_bytes: 16_000,
        host_memory_percent: 25.0,
        process_memory_bytes: 2_000,
        network_received_bytes_per_sec: 1_024.0,
        network_transmitted_bytes_per_sec: 512.0,
        disk_read_bytes_per_sec: 2_048.0,
        disk_write_bytes_per_sec: 256.0,
        process_disk_read_bytes_per_sec: 128.0,
        process_disk_write_bytes_per_sec: 64.0,
    });
    assert!(fixture.state.metrics.begin_activity(
        "test:marker:1",
        "intro detection",
        "Example Show · Season 1",
        "Library: TV Shows",
    ));
    fixture
        .state
        .metrics
        .begin_scan("library-0", "Movies", "Scanning files", 10);
    fixture
        .state
        .metrics
        .update_scan("library-0", "Scanning files", 4, 10);

    let response = send(
        &fixture.app,
        Method::GET,
        "/web/dashboard/stats",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let stats: serde_json::Value = serde_json::from_slice(&body).unwrap();

    assert_eq!(stats["series"].as_array().map(Vec::len), Some(1));
    assert_eq!(stats["current"]["host_cpu_percent"], 42.5);
    assert_eq!(stats["current"]["process_cpu_percent"], 12.25);
    assert_eq!(stats["current"]["host_memory_percent"], 25.0);
    assert_eq!(stats["current"]["network_received_bytes_per_sec"], 1_024.0);
    let activity = &stats["activities"][0];
    assert_eq!(activity["kind"], "intro detection");
    assert_eq!(activity["title"], "Example Show · Season 1");
    assert_eq!(activity["detail"], "Library: TV Shows");
    let scan = &stats["scans"][0];
    assert_eq!(scan["library"], "Movies");
    assert_eq!(scan["processed"], 4);
    assert_eq!(scan["total"], 10);
    assert!(stats["library"]["libraries"].as_u64().is_some());
    assert!(stats["library"]["media_items"].as_u64().is_some());
}

#[tokio::test]
async fn web_ui_pages_show_the_build_version_and_commit() {
    let fixture = fixture();
    let expected = format!(
        "Harbinger v{} · commit {}",
        env!("CARGO_PKG_VERSION"),
        env!("HARBINGER_GIT_COMMIT")
    );

    // The SPA shell renders the build identity into the sidebar from
    // /api/web/shell; the auth document keeps the inline badge.
    let shell = send(&fixture.app, Method::GET, "/api/web/shell", Body::empty()).await;
    assert_eq!(shell.status(), StatusCode::OK);
    let shell: serde_json::Value =
        serde_json::from_slice(&to_bytes(shell.into_body(), 1_000_000).await.unwrap()).unwrap();
    assert_eq!(shell["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(shell["commit"], env!("HARBINGER_GIT_COMMIT"));

    for path in ["/", "/?path=", "/settings?tab=dashboard", "/settings"] {
        let response = send(&fixture.app, Method::GET, path, Body::empty()).await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        let page = body_string(response).await;
        assert!(
            page.contains("id=\"sidebar-version\""),
            "{path} is missing the sidebar version slot"
        );
        assert!(
            page.contains("src=\"/web/app.js\""),
            "{path} is missing the SPA app"
        );
    }
    let response = send(&fixture.app, Method::GET, "/auth", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let page = body_string(response).await;
    assert!(page.contains("class=\"harbinger-build-info\""));
    assert!(page.contains(&expected));
}

#[tokio::test]
async fn web_sidebar_uses_reference_icons_signout_and_version() {
    let fixture = fixture();
    // The SPA shell carries the sidebar chrome; the version text is filled by
    // the client from /api/web/shell.
    for path in ["/", "/settings"] {
        let response = send(&fixture.app, Method::GET, path, Body::empty()).await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        let body = body_string(response).await;
        for id in [
            "sidebar-home-icon",
            "sidebar-settings-icon",
            "sidebar-signout-icon",
            "sidebar-discord-icon",
            "sidebar-footer",
            "sidebar-version",
        ] {
            assert!(body.contains(&format!("id=\"{id}\"")), "{path} missing {id}");
        }
        assert!(
            body.find("id=\"sidebar-main-nav\"").unwrap()
                < body.find("id=\"sidebar-footer\"").unwrap(),
            "{path}"
        );
        assert!(body.contains("action=\"/auth/logout\""), "{path} signout form");
        // The community Discord from README.md sits beside sign out.
        assert!(
            body.contains("id=\"sidebar-discord-link\""),
            "{path} missing the Discord link"
        );
        assert!(
            body.contains("https://discord.gg/mHaPetPB5"),
            "{path} Discord link must use the README URL"
        );
    }
    let shell = send(&fixture.app, Method::GET, "/api/web/shell", Body::empty()).await;
    assert_eq!(shell.status(), StatusCode::OK);
    let shell: serde_json::Value =
        serde_json::from_slice(&to_bytes(shell.into_body(), 1_000_000).await.unwrap()).unwrap();
    assert_eq!(shell["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(shell["commit"], env!("HARBINGER_GIT_COMMIT"));
}

#[tokio::test]
async fn marker_routes_create_edit_delete_and_project_markers() {
    let fixture = fixture();
    let create = send(
        &fixture.app,
        Method::POST,
        "/library/metadata/1-1/marker?type=1&startTimeOffset=5000&endTimeOffset=45000",
        Body::empty(),
    )
    .await;
    assert_eq!(create.status(), StatusCode::OK);
    let created: serde_json::Value =
        serde_json::from_slice(&to_bytes(create.into_body(), usize::MAX).await.unwrap()).unwrap();
    let marker = created["MediaContainer"]["Marker"][0].clone();
    assert_eq!(marker["type"], "intro");
    assert_eq!(marker["startTimeOffset"], 5_000);
    assert_eq!(marker["endTimeOffset"], 45_000);
    let marker_id = marker["id"].as_u64().expect("created marker has an id");

    let metadata = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1?includeMarkers=1",
        Body::empty(),
    )
    .await;
    assert_eq!(metadata.status(), StatusCode::OK);
    let metadata: serde_json::Value =
        serde_json::from_slice(&to_bytes(metadata.into_body(), usize::MAX).await.unwrap()).unwrap();
    let item = &metadata["MediaContainer"]["Metadata"][0];
    assert_eq!(item["Marker"][0]["id"], marker_id);
    assert_eq!(item["Marker"][0]["type"], "intro");

    let plain = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1",
        Body::empty(),
    )
    .await;
    let plain: serde_json::Value =
        serde_json::from_slice(&to_bytes(plain.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert!(plain["MediaContainer"]["Metadata"][0]
        .get("Marker")
        .is_none());

    let edit = send(
        &fixture.app,
        Method::PUT,
        &format!("/library/metadata/1-1/marker/{marker_id}?type=2&startTimeOffset=300000&endTimeOffset=345000"),
        Body::empty(),
    )
    .await;
    assert_eq!(edit.status(), StatusCode::OK);
    let edited: serde_json::Value =
        serde_json::from_slice(&to_bytes(edit.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(edited["MediaContainer"]["Marker"][0]["id"], marker_id);
    assert_eq!(edited["MediaContainer"]["Marker"][0]["type"], "credits");
    assert_eq!(
        edited["MediaContainer"]["Marker"][0]["startTimeOffset"],
        300_000
    );

    let metadata = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1?includeMarkers=1",
        Body::empty(),
    )
    .await;
    let metadata: serde_json::Value =
        serde_json::from_slice(&to_bytes(metadata.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(
        metadata["MediaContainer"]["Metadata"][0]["Marker"][0]["type"],
        "credits"
    );

    let delete = send(
        &fixture.app,
        Method::DELETE,
        &format!("/library/metadata/1-1/marker/{marker_id}"),
        Body::empty(),
    )
    .await;
    assert_eq!(delete.status(), StatusCode::OK);

    let metadata = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1?includeMarkers=1",
        Body::empty(),
    )
    .await;
    let metadata: serde_json::Value =
        serde_json::from_slice(&to_bytes(metadata.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert!(metadata["MediaContainer"]["Metadata"][0]
        .get("Marker")
        .is_none());
}

#[tokio::test]
async fn marker_routes_write_records_and_sync_restores_markers() {
    let fixture = fixture();
    let create = send(
        &fixture.app,
        Method::POST,
        "/library/metadata/1-1/marker?type=1&startTimeOffset=5000&endTimeOffset=45000",
        Body::empty(),
    )
    .await;
    assert_eq!(create.status(), StatusCode::OK);

    // The marker record lives inside the item's id-keyed object directory,
    // never in a shared path-keyed sidecar.
    let record_path = fixture
        .root
        .join(format!(
            "media/.hbgr/objects/{}/markers.json",
            crate::media_store::short_id("1-1")
        ));
    let record: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&record_path).unwrap()).unwrap();
    assert_eq!(record["version"], 1);
    assert_eq!(record["markers"][0]["type"], "intro");
    assert_eq!(record["markers"][0]["startTimeOffset"], 5_000);
    assert_eq!(record["markers"][0]["endTimeOffset"], 45_000);

    {
        let db = fixture.db.lock().unwrap();
        db.execute("DELETE FROM media_markers", []).unwrap();
    }
    let media = fixture.state.media.read().unwrap().clone();
    sync_marker_sidecars(&fixture.state, &media);

    let db = fixture.db.lock().unwrap();
    let restored = markers::markers_for_media(&db, "1-1").unwrap();
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].kind, markers::MarkerKind::Intro);
    assert_eq!(restored[0].start_ms, 5_000);
    assert_eq!(restored[0].end_ms, 45_000);
}

#[tokio::test]
async fn marker_sync_skips_unchanged_records() {
    let fixture = fixture();
    let create = send(
        &fixture.app,
        Method::POST,
        "/library/metadata/1-1/marker?type=1&startTimeOffset=5000&endTimeOffset=45000",
        Body::empty(),
    )
    .await;
    assert_eq!(create.status(), StatusCode::OK);
    let record_path = fixture
        .root
        .join(format!(
            "media/.hbgr/objects/{}/markers.json",
            crate::media_store::short_id("1-1")
        ));
    let media = fixture.state.media.read().unwrap().as_ref().clone();

    sync_marker_sidecars(&fixture.state, &media);
    {
        let db = fixture.db.lock().unwrap();
        db.execute("DELETE FROM media_markers", []).unwrap();
    }
    // An unchanged record file is skipped, so the emptied database stays empty.
    sync_marker_sidecars(&fixture.state, &media);
    {
        let db = fixture.db.lock().unwrap();
        assert!(markers::markers_for_media(&db, "1-1").unwrap().is_empty());
    }

    let record = markers::MarkerRecord {
        version: markers::MARKER_RECORD_VERSION,
        markers: vec![markers::PortableMarker {
            kind: markers::MarkerKind::Intro,
            start_ms: 7_000,
            end_ms: 45_000,
            final_marker: false,
            source: "detected".to_owned(),
            media_fingerprint: String::new(),
            group_fingerprint: String::new(),
        }],
        fingerprints: Default::default(),
    };
    markers::write_marker_record(&record_path, &record).unwrap();
    sync_marker_sidecars(&fixture.state, &media);

    let db = fixture.db.lock().unwrap();
    let restored = markers::markers_for_media(&db, "1-1").unwrap();
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].start_ms, 7_000);
}

#[cfg(unix)]
#[test]
fn marker_sync_reads_records_without_holding_the_database_lock() {
    use std::os::unix::ffi::OsStrExt;
    // The item's record path is a FIFO: opening it for reading blocks until a
    // writer appears, stalling the sync inside the record read. Per
    // @rules.harbinger.interactive_priority the shared connection lock must
    // never be held across that filesystem read — every request needing the
    // connection (session checks, settings saves, page loads) would stall for
    // the duration of a library-wide sync otherwise.
    let fixture = fixture();
    let id = crate::media_store::short_id("1-1");
    let record_path = fixture
        .root
        .join(format!("media/.hbgr/objects/{id}/markers.json"));
    std::fs::create_dir_all(record_path.parent().unwrap()).unwrap();
    let fifo = std::ffi::CString::new(record_path.as_os_str().as_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o644) }, 0);

    let media = fixture.state.media.read().unwrap().as_ref().clone();
    let sync_state = fixture.state.clone();
    let (opened_tx, opened_rx) = std::sync::mpsc::channel();
    let (release_tx, release_rx) = std::sync::mpsc::channel();
    let fifo_path = record_path.clone();
    std::thread::spawn(move || {
        // Opening for write blocks until the sync opens the FIFO for reading.
        let file = std::fs::OpenOptions::new().write(true).open(&fifo_path).unwrap();
        opened_tx.send(()).unwrap();
        // Keep the FIFO open — no data, no close — so the sync stays stalled
        // inside the read while the lock is probed.
        let _ = release_rx.recv();
        drop(file);
    });
    let sync_handle = std::thread::spawn(move || sync_marker_sidecars(&sync_state, &media));

    opened_rx
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("the sync never reached the record read");
    let mut acquired = false;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while std::time::Instant::now() < deadline {
        if let Ok(guard) = fixture.state.db.try_lock() {
            drop(guard);
            acquired = true;
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let _ = release_tx.send(());
    assert!(
        acquired,
        "marker sync held the database lock across its record read; \
         every request needing the connection would stall (@rules.harbinger.interactive_priority)"
    );
    sync_handle.join().expect("sync thread panicked");
}

#[test]
fn config_storage_writes_marker_record_only_to_config() {
    let fixture = fixture();
    fixture.config.lock().unwrap().metadata_storage = "config".to_owned();
    {
        let db = fixture.db.lock().unwrap();
        markers::create_user_marker(
            &db,
            "1-1",
            markers::MarkerKind::Intro,
            5_000,
            45_000,
            60_000,
        )
        .unwrap();
    }
    let media = fixture.state.media.read().unwrap().as_ref().clone();
    sync_marker_sidecars(&fixture.state, &media);

    let id = crate::media_store::short_id("1-1");
    let record_path = fixture
        .root
        .join(format!("config/data/{}/{id}/markers.json", crate::media_store::shard(&id)));
    assert!(record_path.is_file());
    let record: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&record_path).unwrap()).unwrap();
    assert_eq!(record["markers"][0]["type"], "intro");

    // Config mode never writes into the media folder.
    assert!(!fixture
        .root
        .join(format!("media/.hbgr/objects/{id}/markers.json"))
        .exists());
}

#[test]
fn config_storage_detection_export_writes_only_to_config() {
    let fixture = fixture();
    fixture.config.lock().unwrap().metadata_storage = "config".to_owned();
    {
        let db = fixture.db.lock().unwrap();
        markers::create_user_marker(
            &db,
            "1-1",
            markers::MarkerKind::Credits,
            50_000,
            60_000,
            60_000,
        )
        .unwrap();
    }
    let media = fixture.state.media.read().unwrap()[0].clone();
    {
        let db = fixture.db.lock().unwrap();
        super::export_marker_record(&fixture.state, &media, &db, None).unwrap();
    }

    let id = crate::media_store::short_id("1-1");
    assert!(fixture
        .root
        .join(format!("config/data/{}/{id}/markers.json", crate::media_store::shard(&id)))
        .is_file());
    assert!(!fixture
        .root
        .join(format!("media/.hbgr/objects/{id}/markers.json"))
        .exists());
}

#[test]
fn config_storage_reads_existing_media_record_without_writing_to_media() {
    let fixture = fixture();
    fixture.config.lock().unwrap().metadata_storage = "config".to_owned();
    // A media-folder record (from media mode or a copied media folder) is a
    // read-only fallback: config mode imports it but never rewrites it.
    let id = crate::media_store::short_id("1-1");
    let media_record = fixture
        .root
        .join(format!("media/.hbgr/objects/{id}/markers.json"));
    let record = markers::MarkerRecord {
        version: markers::MARKER_RECORD_VERSION,
        markers: vec![markers::PortableMarker {
            kind: markers::MarkerKind::Intro,
            start_ms: 5_000,
            end_ms: 45_000,
            final_marker: false,
            source: "detected".to_owned(),
            media_fingerprint: String::new(),
            group_fingerprint: String::new(),
        }],
        fingerprints: Default::default(),
    };
    markers::write_marker_record(&media_record, &record).unwrap();
    let before = std::fs::read(&media_record).unwrap();

    let media = fixture.state.media.read().unwrap().as_ref().clone();
    sync_marker_sidecars(&fixture.state, &media);

    assert_eq!(std::fs::read(&media_record).unwrap(), before);
    let db = fixture.db.lock().unwrap();
    let restored = markers::markers_for_media(&db, "1-1").unwrap();
    assert_eq!(restored.len(), 1);
    assert_eq!(restored[0].start_ms, 5_000);
}

#[test]
fn legacy_media_sidecar_migrates_into_item_record_and_is_removed() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap().as_ref().clone();
    // The legacy path-keyed sidecar, as older builds wrote it.
    let legacy_path = fixture.root.join("media/.hbgr/skip_markers.json");
    let entry = markers::MarkerSidecarEntry {
        markers: vec![markers::PortableMarker {
            kind: markers::MarkerKind::Intro,
            start_ms: 5_000,
            end_ms: 45_000,
            final_marker: false,
            source: "detected".to_owned(),
            media_fingerprint: String::new(),
            group_fingerprint: String::new(),
        }],
        fingerprints: Default::default(),
    };
    let mut items = std::collections::BTreeMap::new();
    items.insert("Demo.mkv".to_owned(), entry);
    markers::write_marker_sidecar_snapshot(
        &legacy_path,
        &markers::MarkerSidecar {
            version: markers::MARKER_SIDECAR_VERSION,
            items,
        },
    )
    .unwrap();

    super::migrate_legacy_marker_sidecars(&fixture.state, 1, &media);

    let record_path = fixture
        .root
        .join(format!(
            "media/.hbgr/objects/{}/markers.json",
            crate::media_store::short_id("1-1")
        ));
    let record: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&record_path).unwrap()).unwrap();
    assert_eq!(record["markers"][0]["type"], "intro");
    assert_eq!(record["markers"][0]["startTimeOffset"], 5_000);
    // The legacy file is gone and the migration is flagged complete.
    assert!(!legacy_path.exists());
    {
        let db = fixture.db.lock().unwrap();
        assert_eq!(
            db.query_row(
                "SELECT COUNT(*) FROM marker_migration WHERE key = 'library:1'",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
            1
        );
    }

    // The imported record feeds the live store through the regular sync.
    {
        let db = fixture.db.lock().unwrap();
        db.execute("DELETE FROM media_markers", []).unwrap();
    }
    sync_marker_sidecars(&fixture.state, &media);
    let db = fixture.db.lock().unwrap();
    assert_eq!(markers::markers_for_media(&db, "1-1").unwrap().len(), 1);
}

#[test]
fn legacy_config_sidecar_migrates_and_is_removed_once_every_library_scanned() {
    let fixture = fixture();
    fixture.config.lock().unwrap().metadata_storage = "config".to_owned();
    {
        let db = fixture.db.lock().unwrap();
        db.execute("UPDATE library_groups SET scanned_at = 1", [])
            .unwrap();
    }
    let legacy_path = fixture.root.join("config/data/skip_markers.json");
    let entry = markers::MarkerSidecarEntry {
        markers: vec![markers::PortableMarker {
            kind: markers::MarkerKind::Credits,
            start_ms: 50_000,
            end_ms: 60_000,
            final_marker: true,
            source: "user".to_owned(),
            media_fingerprint: String::new(),
            group_fingerprint: String::new(),
        }],
        fingerprints: Default::default(),
    };
    let mut items = std::collections::BTreeMap::new();
    items.insert("1/Demo.mkv".to_owned(), entry);
    markers::write_marker_sidecar_snapshot(
        &legacy_path,
        &markers::MarkerSidecar {
            version: markers::MARKER_SIDECAR_VERSION,
            items,
        },
    )
    .unwrap();

    let media = fixture.state.media.read().unwrap().as_ref().clone();
    super::migrate_legacy_marker_sidecars(&fixture.state, 1, &media);

    let id = crate::media_store::short_id("1-1");
    let record_path = fixture
        .root
        .join(format!("config/data/{}/{id}/markers.json", crate::media_store::shard(&id)));
    let record: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&record_path).unwrap()).unwrap();
    assert_eq!(record["markers"][0]["type"], "credits");
    assert!(!legacy_path.exists());
    let db = fixture.db.lock().unwrap();
    assert_eq!(
        db.query_row(
            "SELECT COUNT(*) FROM marker_migration WHERE key = 'config'",
            [],
            |row| row.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
}

#[tokio::test]
async fn removing_media_deletes_its_object_directory() {
    let fixture = fixture();
    let create = send(
        &fixture.app,
        Method::POST,
        "/library/metadata/1-1/marker?type=1&startTimeOffset=5000&endTimeOffset=45000",
        Body::empty(),
    )
    .await;
    assert_eq!(create.status(), StatusCode::OK);
    let object_dir = fixture
        .root
        .join(format!(
            "media/.hbgr/objects/{}",
            crate::media_store::short_id("1-1")
        ));
    assert!(object_dir.is_dir(), "the marker record owns an object dir");

    // The media file goes away; the next inventory scan drops the item and
    // its whole object directory, markers included.
    std::fs::remove_file(fixture.root.join("media/Demo.mkv")).unwrap();
    super::scan_library_inventory(&fixture.state, 0, false, false, true)
        .await
        .unwrap();
    assert!(!object_dir.exists(), "removed media must not leave its object dir behind");
}

#[test]
fn marker_sync_rewrites_legacy_fingerprints_to_stable_values() {
    let fixture = tv_fixture();
    let media_dir = fixture.root.join("media");
    let media = fixture.state.media.read().unwrap().as_ref().clone();
    {
        let db = fixture.db.lock().unwrap();
        markers::replace_detected_markers(
            &db,
            &media[0].id,
            markers::MarkerKind::Intro,
            Some(&markers::DetectedRange {
                start_ms: 5_000,
                end_ms: 45_000,
            }),
            "legacy-media",
            "legacy-group",
            60_000,
        )
        .unwrap();
    }

    sync_marker_sidecars(&fixture.state, &media);

    let expected_media = super::media_fingerprint(&media_dir, &media[0]);
    let expected_group = super::group_fingerprint(&media_dir, &media);
    {
        let db = fixture.db.lock().unwrap();
        assert_eq!(
            markers::marker_fingerprints(&db, &media[0].id, markers::MarkerKind::Intro).unwrap(),
            Some((expected_media.clone(), expected_group.clone()))
        );
    }
    let locations =
        super::marker_record_locations(&fixture.state, &media[0]).expect("record locations");
    let record: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(locations.primary).unwrap()).unwrap();
    let fingerprint = &record["fingerprints"]["intro"];
    assert_eq!(fingerprint["mediaFingerprint"], expected_media);
    assert_eq!(fingerprint["groupFingerprint"], expected_group);
}

#[tokio::test]
async fn marker_detection_and_section_delete_routes_are_wired() {
    let fixture = fixture();
    let create = send(
        &fixture.app,
        Method::POST,
        "/library/metadata/1-1/marker?type=intro&startTimeOffset=5000&endTimeOffset=45000",
        Body::empty(),
    )
    .await;
    assert_eq!(create.status(), StatusCode::OK);

    for marker_type in ["intro", "credits"] {
        let response = send(
            &fixture.app,
            Method::PUT,
            &format!("/library/metadata/1-1/{marker_type}"),
            Body::empty(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK, "{marker_type} detection");
    }
    let unknown = send(
        &fixture.app,
        Method::PUT,
        "/library/metadata/missing/intro",
        Body::empty(),
    )
    .await;
    assert_eq!(unknown.status(), StatusCode::NOT_FOUND);

    let clear = send(
        &fixture.app,
        Method::DELETE,
        "/library/sections/1/intros",
        Body::empty(),
    )
    .await;
    assert_eq!(clear.status(), StatusCode::OK);

    let metadata = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1?includeMarkers=1",
        Body::empty(),
    )
    .await;
    let metadata: serde_json::Value =
        serde_json::from_slice(&to_bytes(metadata.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert!(metadata["MediaContainer"]["Metadata"][0]
        .get("Marker")
        .is_none());

    let record_path = fixture
        .root
        .join(format!(
            "media/.hbgr/objects/{}/markers.json",
            crate::media_store::short_id("1-1")
        ));
    let record: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&record_path).unwrap()).unwrap();
    assert!(record["markers"].as_array().unwrap().is_empty());
}

#[test]
fn season_directory_media_is_recognized_for_marker_groups() {
    let root = PathBuf::from("/tv");
    assert!(super::media_has_season_directory(
        &root,
        Path::new("/tv/Bones/season.9/Bones - S09E04.mkv")
    ));
    assert!(!super::media_has_season_directory(
        &root,
        Path::new("/tv/Bones/Bones - S09E04.mkv")
    ));
}

#[test]
fn marker_fingerprints_ignore_local_identity_and_scan_revisions() {
    let root = PathBuf::from("/tv");
    let relative = PathBuf::from("Example Show/Season 01/ep01.mkv");
    let episode = |id: &str, metadata_revision: u64, size: u64| Media {
        id: id.to_owned(),
        title: "Episode".to_owned(),
        path: root.join(&relative),
        size,
        container: "mkv".to_owned(),
        mime: "video/x-matroska".to_owned(),
        metadata_revision,
        modified_at: 0,
    };

    let original = episode("1-1", 100, 512);
    let copied = episode("9-4", 999, 512);
    assert_eq!(
        super::media_fingerprint(&root, &original),
        super::media_fingerprint(&root, &copied)
    );
    assert_ne!(
        super::media_fingerprint(&root, &original),
        super::media_fingerprint(&root, &episode("1-1", 100, 513))
    );

    // The legacy path-keyed target is only used by the one-time migration;
    // records now live in the item's id-keyed object directory.
    let (sidecar_path, key) =
        super::legacy_marker_sidecar_target("tv", &root, &original).expect("legacy target");
    assert_eq!(key, "Season 01/ep01.mkv");
    assert_eq!(
        sidecar_path,
        root.join("Example Show/.hbgr/skip_markers.json")
    );
}

#[test]
fn marker_detection_groups_keep_duplicate_episode_files() {
    let fixture = tv_fixture();
    let media_dir = fixture.root.join("media");
    let preferred = media_dir.join("Example Show/Season 01/Example.Show.S01E01.Pilot.mkv");
    let duplicate = media_dir.join("Example Show/Example.Show.S01E01.Pilot.mkv");
    std::fs::create_dir_all(duplicate.parent().unwrap()).unwrap();
    std::fs::write(&duplicate, b"0123456789abcdef").unwrap();

    {
        let mut media = fixture.state.media.read().unwrap().as_ref().clone();
        media.push(Media {
            id: "tv-duplicate".to_owned(),
            title: "Episode 1 duplicate".to_owned(),
            path: duplicate.clone(),
            size: 16,
            container: "mkv".to_owned(),
            mime: "video/x-matroska".to_owned(),
            metadata_revision: 0,
            modified_at: 0,
        });
        *fixture.state.media.write().unwrap() = Arc::new(media);
    }
    let library = fixture.state.config.lock().unwrap().libraries[0].clone();
    let groups = super::season_episode_candidates_by_number(
        &fixture.state,
        &library,
        &media_dir,
        "Example Show",
        1,
    );

    let episode_one = groups.get(&1).expect("episode 1 group is missing");
    assert_eq!(episode_one.first().unwrap().path, preferred);
    assert!(episode_one.iter().any(|media| media.path == duplicate));
    assert_eq!(groups.get(&2).unwrap().len(), 1);
}

#[tokio::test]
async fn skipping_settings_render_validate_and_persist_both_modes() {
    let fixture = fixture();
    let response = send(&fixture.app, Method::GET, "/api/web/settings", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let settings: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    assert_eq!(settings["skipping"]["intro"], "manual");
    assert_eq!(settings["skipping"]["credits"], "manual");
    let skip_modes = settings["options"]["skipModes"].as_array().unwrap();
    assert_eq!(
        skip_modes
            .iter()
            .map(|mode| mode["value"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["automatic", "manual", "off"]
    );

    let response = send_form(
        &fixture.app,
        Method::POST,
        "/settings/skipping",
        "skip_intro_mode=automatic&skip_credits_mode=off",
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        response.headers()[header::LOCATION],
        "/settings#skip-settings"
    );
    {
        let config = fixture.state.config.lock().unwrap();
        assert_eq!(config.skip_intro_mode, super::SkipMode::Automatic);
        assert_eq!(config.skip_credits_mode, super::SkipMode::Off);
    }

    let response = send(&fixture.app, Method::GET, "/api/web/settings", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let settings: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    assert_eq!(settings["skipping"]["intro"], "automatic");
    assert_eq!(settings["skipping"]["credits"], "off");

    let response = send_form(
        &fixture.app,
        Method::POST,
        "/settings/skipping",
        "skip_intro_mode=sometimes&skip_credits_mode=manual",
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    {
        let config = fixture.state.config.lock().unwrap();
        assert_eq!(config.skip_intro_mode, super::SkipMode::Automatic);
        assert_eq!(config.skip_credits_mode, super::SkipMode::Off);
    }
}

#[tokio::test]
async fn automatic_marker_detection_can_be_disabled_in_settings() {
    let fixture = tv_fixture();
    let response = send(&fixture.app, Method::GET, "/api/web/settings", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let settings: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    assert_eq!(settings["skipping"]["markerDetection"], true);

    let response = send_form(
        &fixture.app,
        Method::POST,
        "/settings/skipping",
        "skip_intro_mode=manual&skip_credits_mode=manual&marker_detection_disabled=true",
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert!(
        !fixture
            .state
            .config
            .lock()
            .unwrap()
            .marker_detection_enabled
    );

    let response = send(&fixture.app, Method::GET, "/api/web/settings", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let settings: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    assert_eq!(settings["skipping"]["markerDetection"], false);

    assert!(!super::marker_detection_allowed(false, false));
    assert!(super::marker_detection_allowed(false, true));
    assert!(super::marker_detection_allowed(true, false));

    let detected =
        super::detect_markers_for_library(fixture.state.clone(), 1, false, 0.6, false).await;
    assert_eq!(detected, Ok(0));

    let manual =
        super::detect_markers_for_library(fixture.state.clone(), 1, false, 0.6, true).await;
    assert!(manual.is_ok());

    let response = send_form(
        &fixture.app,
        Method::POST,
        "/settings/skipping",
        "skip_intro_mode=manual&skip_credits_mode=manual",
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert!(
        fixture
            .state
            .config
            .lock()
            .unwrap()
            .marker_detection_enabled
    );
}

#[tokio::test]
async fn web_player_receives_markers_and_independent_skip_modes() {
    let fixture = fixture();
    for (kind, start, end) in [("intro", 5_000, 45_000), ("2", 300_000, 345_000)] {
        let response = send(
            &fixture.app,
            Method::POST,
            &format!("/library/metadata/1-1/marker?type={kind}&startTimeOffset={start}&endTimeOffset={end}"),
            Body::empty(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
    }
    let response = send_form(
        &fixture.app,
        Method::POST,
        "/settings/skipping",
        "skip_intro_mode=automatic&skip_credits_mode=off",
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);

    let payload = watch_json(&fixture.app, &demo_nav()).await;
    let player = &payload["player"];
    assert_eq!(player["skipIntroMode"], "automatic");
    assert_eq!(player["skipCreditsMode"], "off");
    let markers = player["markers"].as_array().unwrap();
    assert_eq!(markers.len(), 2);
    assert!(markers
        .iter()
        .any(|marker| marker["type"] == "intro" && marker["startTimeOffset"] == 5_000));
    assert!(markers.iter().any(|marker| marker["type"] == "credits"
        && marker["endTimeOffset"] == 345_000
        && marker["source"] == "user"));
    let watch_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/watch.js", Body::empty()).await,
    )
    .await;
    assert!(watch_js.contains("const syncSkipMarkers ="));
    assert!(watch_js.contains("mode === \"automatic\""));
    assert!(watch_js.contains("mode === \"manual\""));
    assert!(watch_js.contains("Number(marker.endTimeOffset) / 1000"));
    assert!(watch_js.contains("class=\"skip-intro-button\" data-skip-kind=\"intro\""));
    assert!(watch_js.contains("class=\"skip-credits-button\" data-skip-kind=\"credits\""));
    let cards_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/cards.js", Body::empty()).await,
    )
    .await;
    assert!(cards_js.contains("const renderMarkerInfo"));
    assert!(cards_js.contains("const formatMarkerTime"));
    assert!(cards_js.contains("addMediaInfoRow(parent, \"Markers\", \"None detected\")"));
    assert!(cards_js.contains("info-path-relative"));
    assert!(cards_js.contains("item.Path"));
    assert!(cards_js.contains("\"Credits\""));
    assert!(cards_js.contains("\"Introduction\""));
    assert!(cards_js.contains("Downloaded from TheIntroDB"));
    assert!(cards_js.contains("Generated locally"));
    // Marker info is rendered first, near the top of the info dialog, not
    // appended after all file information and chapters.
    let marker_pos = cards_js
        .find("renderMarkerInfo(mediaInfoContent, button)")
        .expect("watch marker renderer");
    let value_pos = cards_js
        .find("renderMediaInfoValue(mediaInfoContent, value)")
        .expect("media info renderer");
    assert!(
        marker_pos < value_pos,
        "skip markers must render before the file information"
    );
}

#[tokio::test]
async fn settings_users_edits_accounts_and_resets_passwords() {
    let fixture = fixture();
    let response = send_form(
        &fixture.app,
        Method::POST,
        "/settings/users",
        "username=alice&password=alice-password&user_type=guest",
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let location = response.headers()[header::LOCATION].to_str().unwrap();
    assert!(location.starts_with("/settings?tab=users"));
    assert!(location.contains("user_status=User%20created"));

    {
        let db = fixture.db.lock().unwrap();
        let (user_type, is_active): (String, i64) = db
            .query_row(
                "SELECT user_type, is_active FROM users WHERE username = 'alice'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert_eq!(user_type, "guest");
        assert_eq!(is_active, 1);
    }

    let response = send_form(
        &fixture.app,
        Method::POST,
        "/settings/users/alice/update",
        "username=alice&user_type=admin&is_active=true",
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    {
        let db = fixture.db.lock().unwrap();
        let user_type: String = db
            .query_row(
                "SELECT user_type FROM users WHERE username = 'alice'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(user_type, "admin");
    }

    let response = send_form(
        &fixture.app,
        Method::POST,
        "/settings/users/alice/password",
        "password=new-alice-password&confirm_password=new-alice-password",
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    {
        let db = fixture.db.lock().unwrap();
        let hash: String = db
            .query_row(
                "SELECT password_hash FROM users WHERE username = 'alice'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let parsed = PasswordHash::new(&hash).unwrap();
        assert!(Argon2::default()
            .verify_password(b"new-alice-password", &parsed)
            .is_ok());
    }

    let response = send(&fixture.app, Method::GET, "/api/web/settings", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let settings: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let alice = settings["users"]
        .as_array()
        .unwrap()
        .iter()
        .find(|user| user["username"] == "alice")
        .expect("alice is listed in the users settings data");
    assert_eq!(alice["role"], "admin");
    assert_eq!(alice["active"], true);
}

#[tokio::test]
async fn settings_users_keeps_at_least_one_active_administrator() {
    let fixture = fixture();
    let response = send_form(
        &fixture.app,
        Method::POST,
        "/settings/users/admin/update",
        "username=admin&user_type=guest&is_active=true",
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let location = response.headers()[header::LOCATION].to_str().unwrap();
    assert!(
        location.contains("user_error=Keep%20at%20least%20one%20active%20administrator"),
        "location: {location}"
    );
    let db = fixture.db.lock().unwrap();
    let user_type: String = db
        .query_row(
            "SELECT user_type FROM users WHERE id = 'admin'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(user_type, "admin");
}

#[tokio::test]
async fn settings_user_password_change_syncs_the_web_sign_in() {
    let fixture = fixture();
    let response = send_form(
        &fixture.app,
        Method::POST,
        "/settings/users/admin/password",
        "password=admin-new-password&confirm_password=admin-new-password",
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let db = fixture.db.lock().unwrap();
    let hash: String = db
        .query_row(
            "SELECT password_hash FROM web_admin WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let parsed = PasswordHash::new(&hash).unwrap();
    assert!(Argon2::default()
        .verify_password(b"admin-new-password", &parsed)
        .is_ok());
}

#[tokio::test]
async fn home_continue_watching_reads_admin_progress_rows() {
    let fixture = fixture();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    fixture
        .db
        .lock()
        .unwrap()
        .execute(
            "INSERT INTO watch_progress (user_id, media_key, position_ms, duration_ms, watched, hidden_from_continue, updated_at) VALUES (?1, 'Demo.mkv', 2500, 10000, 0, 0, ?2)",
            rusqlite::params![crate::harbinger::USER_ID, now],
        )
        .unwrap();
    let response = send(&fixture.app, Method::GET, "/api/web/home", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 1_000_000).await.unwrap()).unwrap();
    let continue_cards = payload["continueWatching"].as_array().unwrap();
    assert!(continue_cards.iter().any(|card| card["path"] == "Demo.mkv"));
}

#[tokio::test]
async fn introdb_fallback_persists_markers_and_skips_repeated_lookups() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let root = fixture.root.join("media");
    let fingerprint = media_fingerprint(&root, &media);
    let group = group_fingerprint(&root, std::slice::from_ref(&media));
    let kinds = [markers::MarkerKind::Intro, markers::MarkerKind::Credits];

    assert!(introdb_lookup_needed(
        &fixture.state,
        std::slice::from_ref(&media),
        std::slice::from_ref(&fingerprint),
        &group,
        markers::MarkerKind::Intro,
        false,
    ));

    let updated = store_introdb_segments(
        &fixture.state,
        std::slice::from_ref(&media),
        std::slice::from_ref(&fingerprint),
        &group,
        introdb::Segments {
            intro: Some(introdb::Segment {
                start_ms: 5_000,
                end_ms: 45_000,
            }),
            credits: Some(introdb::Segment {
                start_ms: 3_500_000,
                end_ms: 3_599_500,
            }),
        },
        &kinds,
        3_600_000,
    )
    .await
    .unwrap();
    assert_eq!(updated, 2);

    {
        let db = fixture.db.lock().unwrap();
        let stored = markers::markers_for_media(&db, "1-1").unwrap();
        assert_eq!(stored.len(), 2);
        assert_eq!(stored[0].kind, markers::MarkerKind::Intro);
        assert_eq!(stored[0].start_ms, 5_000);
        assert_eq!(stored[0].end_ms, 45_000);
        assert_eq!(stored[1].kind, markers::MarkerKind::Credits);
        assert_eq!(stored[1].start_ms, 3_500_000);
        assert!(stored[1].final_marker);
    }

    let record_path = media
        .path
        .parent()
        .unwrap()
        .join(format!(
            ".hbgr/objects/{}/markers.json",
            crate::media_store::short_id("1-1")
        ));
    let record: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(record_path).unwrap()).unwrap();
    assert_eq!(record["markers"][0]["type"], "intro");
    assert_eq!(
        record["fingerprints"]["intro"]["groupFingerprint"],
        serde_json::json!(group)
    );

    // The recorded lookup keeps the next scan from repeating the request.
    for kind in kinds {
        assert!(!introdb_lookup_needed(
            &fixture.state,
            std::slice::from_ref(&media),
            std::slice::from_ref(&fingerprint),
            &group,
            kind,
            false,
        ));
        assert!(introdb_lookup_needed(
            &fixture.state,
            std::slice::from_ref(&media),
            std::slice::from_ref(&fingerprint),
            &group,
            kind,
            true,
        ));
    }

    // Existing markers suppress the fallback even when the group changes (for
    // example, when sibling episodes are deleted). Once a second episode is
    // present the library scan selects the audio path by episode count, not by
    // asking TheIntroDB again.
    let changed_group = group_fingerprint(&root, &[media.clone(), media.clone()]);
    assert!(!introdb_lookup_needed(
        &fixture.state,
        std::slice::from_ref(&media),
        std::slice::from_ref(&fingerprint),
        &changed_group,
        markers::MarkerKind::Intro,
        false,
    ));
    // A forced refresh still reaches TheIntroDB.
    assert!(introdb_lookup_needed(
        &fixture.state,
        std::slice::from_ref(&media),
        std::slice::from_ref(&fingerprint),
        &changed_group,
        markers::MarkerKind::Intro,
        true,
    ));
}

#[tokio::test]
async fn introdb_missing_lookup_keeps_existing_markers_and_caches_negative_result() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let root = fixture.root.join("media");
    let fingerprint = media_fingerprint(&root, &media);
    let group = group_fingerprint(&root, std::slice::from_ref(&media));

    {
        let db = fixture.db.lock().unwrap();
        markers::create_user_marker(
            &db,
            "1-1",
            markers::MarkerKind::Intro,
            5_000,
            45_000,
            3_600_000,
        )
        .unwrap();
        markers::record_marker_lookup(
            &db,
            "1-1",
            markers::MarkerKind::Credits,
            &fingerprint,
            &group,
            true,
        )
        .unwrap();
    }

    store_missing_introdb_lookup(
        &fixture.state,
        std::slice::from_ref(&media),
        std::slice::from_ref(&fingerprint),
        &group,
        &[markers::MarkerKind::Credits],
    )
    .unwrap();

    {
        let db = fixture.db.lock().unwrap();
        let stored = markers::markers_for_media(&db, "1-1").unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0].kind, markers::MarkerKind::Intro);
    }
    assert!(!introdb_lookup_needed(
        &fixture.state,
        std::slice::from_ref(&media),
        std::slice::from_ref(&fingerprint),
        &group,
        markers::MarkerKind::Credits,
        false,
    ));
    // The user marker already covers intro, so the fallback must not replace
    // it; credits has no marker and a cached negative result.
    assert!(!introdb_lookup_needed(
        &fixture.state,
        std::slice::from_ref(&media),
        std::slice::from_ref(&fingerprint),
        &group,
        markers::MarkerKind::Intro,
        false,
    ));

    markers::delete_section_markers(&fixture.db.lock().unwrap(), 1).unwrap();
    assert!(
        markers::markers_for_media(&fixture.db.lock().unwrap(), "1-1")
            .unwrap()
            .is_empty()
    );
    assert!(introdb_lookup_needed(
        &fixture.state,
        std::slice::from_ref(&media),
        std::slice::from_ref(&fingerprint),
        &group,
        markers::MarkerKind::Credits,
        false,
    ));
}

#[tokio::test]
async fn introdb_fallback_does_not_refetch_after_fresh_host_sidecar_import() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let root = fixture.root.join("media");
    let fingerprint = media_fingerprint(&root, &media);
    let group = group_fingerprint(&root, std::slice::from_ref(&media));
    let kinds = [markers::MarkerKind::Intro, markers::MarkerKind::Credits];

    store_introdb_segments(
        &fixture.state,
        std::slice::from_ref(&media),
        std::slice::from_ref(&fingerprint),
        &group,
        introdb::Segments {
            intro: Some(introdb::Segment {
                start_ms: 5_000,
                end_ms: 45_000,
            }),
            credits: Some(introdb::Segment {
                start_ms: 3_500_000,
                end_ms: 3_599_500,
            }),
        },
        &kinds,
        3_600_000,
    )
    .await
    .unwrap();

    // Simulate a fresh host: the local database has no marker rows and no
    // lookup state, but the media sidecar still carries the markers and their
    // fingerprints.
    {
        let db = fixture.db.lock().unwrap();
        db.execute("DELETE FROM media_markers", []).unwrap();
        db.execute("DELETE FROM marker_lookup_state", []).unwrap();
    }
    for kind in kinds {
        assert!(!introdb_lookup_needed(
            &fixture.state,
            std::slice::from_ref(&media),
            std::slice::from_ref(&fingerprint),
            &group,
            kind,
            false,
        ));
    }

    let media_snapshot = fixture.state.media.read().unwrap().clone();
    sync_marker_sidecars(&fixture.state, &media_snapshot);
    {
        let db = fixture.db.lock().unwrap();
        assert_eq!(markers::markers_for_media(&db, "1-1").unwrap().len(), 2);
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM marker_lookup_state", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
    assert!(!introdb_lookup_needed(
        &fixture.state,
        std::slice::from_ref(&media),
        std::slice::from_ref(&fingerprint),
        &group,
        markers::MarkerKind::Intro,
        false,
    ));
}

async fn send_json(app: &Router, uri: &str, value: serde_json::Value) -> axum::response::Response {
    app.clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(uri)
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(value.to_string()))
                .unwrap(),
        )
        .await
        .unwrap()
}

fn write_test_epub(path: &Path) {
    write_test_epub_named(path, "Cross Reference Test", "Test Author");
}

const TINY_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4,
    0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0xf0,
    0x1f, 0x00, 0x05, 0x00, 0x01, 0xff, 0x89, 0x99, 0x3d, 0x1d, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
];

fn write_test_epub_named(path: &Path, title: &str, author: &str) {
    write_test_epub_with_series(path, title, author, None);
}

fn write_test_epub_with_series(
    path: &Path,
    title: &str,
    author: &str,
    series: Option<(&str, &str)>,
) {
    write_test_epub_with_metadata(path, title, author, series, &[]);
}

fn write_test_epub_with_metadata(
    path: &Path,
    title: &str,
    author: &str,
    series: Option<(&str, &str)>,
    subjects: &[&str],
) {
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    fn xml(value: &str) -> String {
        value
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }

    let series_meta = series
        .map(|(name, index)| {
            format!(
                r#"<meta name="calibre:series" content="{name}"/><meta name="calibre:series_index" content="{index}"/>"#,
                name = xml(name),
                index = xml(index)
            )
        })
        .unwrap_or_default();
    let subject_meta = subjects
        .iter()
        .map(|subject| format!("<dc:subject>{}</dc:subject>", xml(subject)))
        .collect::<String>();
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = std::fs::File::create(path).unwrap();
    let mut zip = ZipWriter::new(file);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/epub+zip").unwrap();
    let container = r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#;
    zip.start_file("META-INF/container.xml", deflated).unwrap();
    zip.write_all(container.as_bytes()).unwrap();
    let opf = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:test:book</dc:identifier>
    <dc:title>{title}</dc:title>
    <dc:creator>{author}</dc:creator>
    <dc:language>en</dc:language>
    {series_meta}{subject_meta}
  </metadata>
  <manifest>
    <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
    <item id="ch1" href="c1.xhtml" media-type="application/xhtml+xml"/>
    <item id="ch2" href="c2.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine toc="ncx">
    <itemref idref="ch1"/>
    <itemref idref="ch2"/>
  </spine>
</package>"#,
        title = xml(title),
        author = xml(author),
        series_meta = series_meta
    );
    zip.start_file("OEBPS/content.opf", deflated).unwrap();
    zip.write_all(opf.as_bytes()).unwrap();
    let ncx = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1">
  <head><meta name="dtb:uid" content="urn:test:book"/></head>
  <docTitle><text>{title}</text></docTitle>
  <navMap>
    <navPoint id="np1" playOrder="1"><navLabel><text>Chapter One</text></navLabel><content src="c1.xhtml"/></navPoint>
    <navPoint id="np2" playOrder="2"><navLabel><text>Chapter Two</text></navLabel><content src="c2.xhtml"/></navPoint>
  </navMap>
</ncx>"#,
        title = xml(title)
    );
    zip.start_file("OEBPS/toc.ncx", deflated).unwrap();
    zip.write_all(ncx.as_bytes()).unwrap();
    for (name, body) in [
        (
            "OEBPS/c1.xhtml",
            r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>One</title></head><body><h1>One</h1><p>Hello world.</p></body></html>"#,
        ),
        (
            "OEBPS/c2.xhtml",
            r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Two</title></head><body><h1>Two</h1><p>Second chapter.</p></body></html>"#,
        ),
    ] {
        zip.start_file(name, deflated).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

/// A single-chapter EPUB whose body carries the markup the chapter sanitizer
/// must defuse: an executable script, an embedded frame, an event handler, a
/// live link, and a data: image that must survive.
fn write_test_epub_unsafe(path: &Path) {
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = std::fs::File::create(path).unwrap();
    let mut zip = ZipWriter::new(file);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/epub+zip").unwrap();
    let container = r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#;
    zip.start_file("META-INF/container.xml", deflated).unwrap();
    zip.write_all(container.as_bytes()).unwrap();
    let opf = r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:test:unsafe</dc:identifier>
    <dc:title>Unsafe Chapter</dc:title>
    <dc:creator>Test Author</dc:creator>
    <dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="ch1" href="c1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine>
    <itemref idref="ch1"/>
  </spine>
</package>"#;
    zip.start_file("OEBPS/content.opf", deflated).unwrap();
    zip.write_all(opf.as_bytes()).unwrap();
    let body = r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>Unsafe</title></head><body><p onclick="evil()">Safe <strong>text</strong> end.</p><script>steal()</script><iframe src="https://evil.example/frame"></iframe><a href="https://example.com/chapter">good link</a><img src="data:image/png;base64,iVBORw0KGgo=" alt="pic"></body></html>"#;
    zip.start_file("OEBPS/c1.xhtml", deflated).unwrap();
    zip.write_all(body.as_bytes()).unwrap();
    zip.finish().unwrap();
}

fn write_test_pdf(path: &Path, title: &str, author: &str) {
    let source = path.with_extension("source.epub");
    write_test_epub_named(&source, title, author);
    let book = ebook_rs::Book::from_file(&source).unwrap();
    std::fs::write(path, book.export_pdf_bytes().unwrap()).unwrap();
    let _ = std::fs::remove_file(source);
}

fn write_test_mobi_and_azw3(epub: &Path) {
    let book = ebook_rs::Book::from_file(epub).unwrap();
    std::fs::write(
        epub.with_extension("mobi"),
        book.export_mobi_bytes().unwrap(),
    )
    .unwrap();
    std::fs::write(
        epub.with_extension("azw3"),
        book.export_azw3_bytes().unwrap(),
    )
    .unwrap();
}

fn write_test_cbz(path: &Path) {
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = std::fs::File::create(path).unwrap();
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for page in ["001.png", "002.png"] {
        zip.start_file(page, options).unwrap();
        zip.write_all(TINY_PNG).unwrap();
    }
    zip.finish().unwrap();
}

fn write_test_fb2(path: &Path, title: &str, author: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        path,
        format!(
            r#"<?xml version="1.0" encoding="utf-8"?>
<FictionBook xmlns="http://www.gribuser.ru/xml/fictionbook/2.0">
  <description>
    <title-info>
      <book-title>{title}</book-title>
      <author><first-name>{author}</first-name></author>
      <lang>en</lang>
    </title-info>
  </description>
  <body>
    <section>
      <title><p>Chapter One</p></title>
      <p>Hello FB2 world.</p>
    </section>
  </body>
</FictionBook>"#
        ),
    )
    .unwrap();
}

fn add_books_library(fixture: &Fixture, name: &str, directory: &Path) {
    let canonical = std::fs::canonicalize(directory).unwrap();
    {
        let mut config = fixture.config.lock().unwrap();
        config.libraries.push(ConfigLibrary {
            name: name.to_owned(),
            kind: "books".to_owned(),
            enabled: true,
            folders: vec![canonical],
            show_recently_added: true,
            show_continue_watching: true,
            scan_enabled: true,
            scan_interval_value: 5,
            scan_interval_unit: "minutes".to_owned(),
            plex_agent: None,
            plex_scanner: None,
            plex_language: None,
            metadata_agent_provider_group_id: None,
            plex_preferences: None,
        });
        sync_config_libraries(&fixture.db.lock().unwrap(), &config).unwrap();
    }
    crate::books::catalog::clear_cache();
}

#[tokio::test]
async fn book_request_serves_stale_catalog_instead_of_blocking_on_rebuild() {
    // Regression: a books-grid request arrived during the startup-scan
    // catalog rebuild and blocked on it (~6 s against a 17 s scan).
    // Invalidating the catalog now keeps the last built catalog as a stale
    // fallback, so a request gets the previous data immediately while the
    // rebuild finishes in the background
    // (@rules.harbinger.interactive_priority).
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let books_dir = fixture.root.join("stale-books");
    std::fs::create_dir_all(books_dir.join("Author")).unwrap();
    write_test_epub_named(&books_dir.join("Author/First Book.epub"), "First Book", "Author One");
    add_books_library(&fixture, "Ebooks", &books_dir);
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    assert!(catalog.find(1, "Author/First Book.epub").is_some());

    write_test_epub_named(
        &books_dir.join("Author/Second Book.epub"),
        "Second Book",
        "Author Two",
    );
    crate::books::catalog::invalidate_cache();

    // The next load must return the pre-change catalog immediately instead of
    // waiting for a rebuild that would already see the second book.
    let stale = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    assert!(stale.find(1, "Author/First Book.epub").is_some());
    assert!(
        stale.find(1, "Author/Second Book.epub").is_none(),
        "request path blocked on the in-flight catalog rebuild"
    );
}

/// The sidecar `metadata.json` path for a book, through the shared object-dir
/// mechanism, so a test can read the durable record directly.
fn book_record_path(fixture: &Fixture, book: &crate::books::catalog::Book) -> PathBuf {
    let config_dir = fixture
        .state
        .config_path
        .parent()
        .unwrap_or(Path::new("."))
        .to_path_buf();
    let storage = fixture.config.lock().unwrap().metadata_storage.clone();
    crate::books::metadata::sidecar_dir_for(&config_dir, &storage, &book.path, &book.content_id())
        .join("metadata.json")
}

fn read_book_record(path: &Path) -> Option<serde_json::Value> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

#[tokio::test]
async fn book_metadata_is_extracted_once_into_the_sidecar() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let books_dir = fixture.root.join("extract-books");
    std::fs::create_dir_all(books_dir.join("Author")).unwrap();
    write_test_epub_named(&books_dir.join("Author/Book.epub"), "Cached Book", "Author One");
    add_books_library(&fixture, "Ebooks", &books_dir);

    // The first build extracts once and writes the durable sidecar record
    // (@rules.bookorbit.book_metadata_extraction).
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog.find(1, "Author/Book.epub").expect("book missing");
    assert_eq!(book.title, "Cached Book");
    assert!(!book.chapters.is_empty(), "extraction did not store chapters");
    let record_path = book_record_path(&fixture, book);
    let record = read_book_record(&record_path)
        .expect("the first build did not write the sidecar record");
    assert_eq!(record["source"], "extracted");
    assert_eq!(record["title"], "Cached Book");
    assert_eq!(record["id"], book.id);
    assert!(record["chapters"].is_array());

    // The stored record is the single source of truth: change it the way a
    // user edit or a match would, and rebuild. The file still carries
    // "Cached Book"; the catalog must show the record, proving the build
    // read the sidecar instead of re-parsing the file.
    let mut edited = record.clone();
    edited["title"] = serde_json::json!("Sidecar Title");
    std::fs::write(&record_path, serde_json::to_vec_pretty(&edited).unwrap()).unwrap();
    crate::books::catalog::clear_cache();
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    assert_eq!(
        catalog
            .find(1, "Author/Book.epub")
            .map(|book| book.title.as_str()),
        Some("Sidecar Title"),
        "the build re-derived metadata from the file instead of reading the stored record"
    );
}

#[tokio::test]
async fn book_refresh_metadata_reextracts_embedded_series_and_genres() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let books_dir = fixture.root.join("rescan-books");
    std::fs::create_dir_all(books_dir.join("Author")).unwrap();
    write_test_epub_with_metadata(
        &books_dir.join("Author/Book.epub"),
        "The Shadow of the Gods",
        "John Gwynne",
        Some(("Bloodsworn", "1")),
        &["Fantasy", "High Fantasy", "FIC009000"],
    );
    add_books_library(&fixture, "Ebooks", &books_dir);
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog
        .find(1, "Author/Book.epub")
        .expect("book missing")
        .clone();
    let record_path = book_record_path(&fixture, &book);
    let original = read_book_record(&record_path).expect("sidecar missing");
    assert_eq!(original["series"], serde_json::json!(["Bloodsworn #1"]));
    assert_eq!(
        original["genres"],
        serde_json::json!(["Fantasy", "High Fantasy"]),
        "embedded subjects must be extracted as genres, minus BISAC codes"
    );

    // A stale auto-matched record: fetched series, no genres, a stale parse
    // error from an old path. The card action must offer Refresh metadata for
    // books, and it re-extracts the file with embedded precedence.
    let mut stale = original.clone();
    stale["series"] = serde_json::json!(["The Bloodsworn Saga"]);
    stale["genres"] = serde_json::json!([]);
    stale["source"] = serde_json::json!("matched");
    stale["matchProvider"] = serde_json::json!("openlibrary");
    stale["matchProviderId"] = serde_json::json!("/works/OL24243445W");
    stale["matchManual"] = serde_json::json!(false);
    stale["error"] = serde_json::json!("i/o error: missing old path");
    std::fs::write(&record_path, serde_json::to_vec_pretty(&stale).unwrap()).unwrap();
    crate::books::catalog::clear_cache();

    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/library?library=1",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 2_000_000).await.unwrap()).unwrap();
    let item = payload["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["title"] == "The Shadow of the Gods")
        .expect("book card missing");
    assert_eq!(item["actions"]["metadata"]["library"], 1);
    assert_eq!(item["actions"]["metadata"]["path"], "Author/Book.epub");

    let response = send(
        &fixture.app,
        Method::POST,
        "/settings/libraries/1/scan?path=Author%2FBook.epub&refresh=true",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(
        response.headers()[header::LOCATION],
        "/settings?metadata_matched=1"
    );

    let record = read_book_record(&record_path).expect("sidecar missing after refresh");
    assert_eq!(record["series"], serde_json::json!(["Bloodsworn #1"]));
    assert_eq!(
        record["genres"],
        serde_json::json!(["Fantasy", "High Fantasy"])
    );
    assert!(record.get("error").is_none(), "stale error survived: {record}");
    assert_eq!(record["matchProvider"], "openlibrary");
}

#[tokio::test]
async fn book_build_publishes_filename_entries_and_the_sweep_extracts_once() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let books_dir = fixture.root.join("defer-books");
    std::fs::create_dir_all(books_dir.join("Author")).unwrap();
    write_test_epub_named(
        &books_dir.join("Author/Book.epub"),
        "Embedded Title",
        "Embedded Author",
    );
    add_books_library(&fixture, "Ebooks", &books_dir);
    crate::books::catalog::clear_cache();

    // A build never parses a book file: the catalog publishes the
    // filename-derived entry immediately, so the grid is never gated on
    // metadata extraction (@rules.harbinger.interactive_priority).
    let catalog = crate::books::catalog::prime(&fixture.state);
    let book = catalog.find(1, "Author/Book.epub").expect("book missing");
    assert_eq!(book.title, "Book");
    assert!(
        book.needs_extraction,
        "a book without a stored record must be flagged for extraction"
    );
    assert!(book.chapters.is_empty());
    let record_path = book_record_path(&fixture, book);
    assert!(
        !record_path.exists(),
        "the build parsed the file instead of deferring extraction"
    );

    // The sweep parses each owed book exactly once and writes the record;
    // the next build reads the stored record instead of the filename
    // (@rules.bookorbit.book_metadata_extraction).
    crate::books::catalog::extract_pending_books(&fixture.state, &catalog).await;
    let record = read_book_record(&record_path).expect("the sweep did not write the record");
    assert_eq!(record["title"], "Embedded Title");
    assert_eq!(record["source"], "extracted");
    crate::books::catalog::clear_cache();
    let catalog = crate::books::catalog::prime(&fixture.state);
    let book = catalog.find(1, "Author/Book.epub").expect("book missing");
    assert_eq!(book.title, "Embedded Title");
    assert!(!book.needs_extraction);
}

#[tokio::test]
async fn legacy_matched_record_is_upgraded_with_chapters_and_keeps_the_match() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let books_dir = fixture.root.join("legacy-books");
    std::fs::create_dir_all(books_dir.join("Author")).unwrap();
    write_test_epub_named(
        &books_dir.join("Author/Book.epub"),
        "Embedded Title",
        "Embedded Author",
    );
    add_books_library(&fixture, "Ebooks", &books_dir);
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog.find(1, "Author/Book.epub").expect("book missing");
    let record_path = book_record_path(&fixture, book);

    // A record written by a match action before extraction existed: match
    // evidence, no chapters, no source.
    let legacy = serde_json::json!({
        "title": "Matched Title",
        "authors": ["Matched Author"],
        "matchProvider": "google",
        "matchProviderId": "xyz",
        "matchManual": false,
        "id": book.id,
        "contentHash": book.content_hash,
    });
    std::fs::write(&record_path, serde_json::to_vec_pretty(&legacy).unwrap()).unwrap();

    // The next build parses once, merges the embedded fields, keeps the match
    // evidence, and upgrades the record so later builds never parse again.
    crate::books::catalog::clear_cache();
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog.find(1, "Author/Book.epub").expect("book missing");
    assert!(
        !book.chapters.is_empty(),
        "the legacy record was not upgraded with chapters"
    );
    assert_eq!(book.provider.as_deref(), Some("google"));
    let record = read_book_record(&record_path).expect("record missing");
    assert!(record["chapters"].is_array());
    assert_eq!(record["matchProvider"], "google");
    assert_eq!(record["source"], "matched");
    // Embedded metadata wins over the discovered match unless the match was
    // manual (@rules.harbinger.embedded_metadata_first).
    assert_eq!(record["title"], "Embedded Title");
}

#[tokio::test]
async fn web_book_library_reader_progress_and_bookmarks_round_trip() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let books_dir = fixture.root.join("media/books");
    let book_path = books_dir.join("Author/Book.epub");
    write_test_epub(&book_path);
    write_test_epub(&books_dir.join("Author/Book Copy.epub"));
    write_test_pdf(&books_dir.join("Author/Notes.pdf"), "Notes", "Test Author");
    std::fs::write(books_dir.join("Author/Broken.cbr"), b"Rar!\x1a\x07\x00").unwrap();
    std::fs::write(books_dir.join("Author/cover.png"), TINY_PNG).unwrap();
    write_test_epub_named(
        &books_dir.join(
            "matt_dinniman/Matt Dinniman - [Dungeon Crawler Carl 05] The Butcher's Masquerade (2022).epub",
        ),
        "The Butcher's Masquerade",
        "Matt Dinniman",
    );
    write_test_epub_named(
        &books_dir.join("shirtaloon/Shirtaloon - He Who Fights with Monsters 11.epub"),
        "He Who Fights with Monsters 11: A LitRPG Adventure",
        "Shirtaloon",
    );
    write_test_epub_named(
        &books_dir.join(
            "matt_dinniman/Matt Dinniman - [Dungeon Crawler Carl 02] Carl's Doomsday Scenario (2021).epub",
        ),
        "Carl's Doomsday Scenario",
        "Matt Dinniman",
    );
    write_test_epub_named(
        &books_dir.join(
            "matt_dinniman/Matt Dinniman - [Dungeon Crawler Carl 10] This Inevitable Ruin (2024).epub",
        ),
        "This Inevitable Ruin",
        "Matt Dinniman",
    );
    add_books_library(&fixture, "Ebooks", &books_dir);
    let book_id = crate::books::catalog::Catalog::load_async(&fixture.state)
        .await
        .find(1, "Author/Book.epub")
        .unwrap()
        .id
        .clone();

    let info_uri = format!("/web/info?id={book_id}&library=1");
    let response = send(&fixture.app, Method::GET, &info_uri, Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 200_000).await.unwrap();
    let info: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(info["Files"]
        .as_array()
        .is_some_and(|files| files.iter().any(|file| file["Path"]
            .as_str()
            .is_some_and(|path| path.ends_with("Author/Book.epub")))));

    // The library grid is client-rendered; its data comes from the JSON
    // contract. The card dialogs and the sidebar ship with the shell and
    // cards.js, asserted by their own tests.
    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/library?library=1",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 2_000_000).await.unwrap()).unwrap();
    let items = payload["items"].as_array().unwrap();
    let cross_reference = items
        .iter()
        .find(|item| item["title"] == "Cross Reference Test")
        .expect("Cross Reference Test work");
    assert_eq!(cross_reference["subtitle"], "Test Author");
    assert_eq!(cross_reference["watchScope"], "ebook");
    assert!(cross_reference["details"]
        .as_str()
        .is_some_and(|details| details.contains("2 editions")));
    // Work links are MID-addressed overview links.
    let href = cross_reference["href"].as_str().unwrap();
    assert!(href.contains("view=overview"), "{href}");
    assert!(href.contains("?id="), "{href}");
    assert!(items.iter().any(|item| item["title"] == "Notes"));
    assert!(items.iter().any(|item| item["details"]
        .as_str()
        .is_some_and(|details| details.contains("CBR · This format is not supported yet."))));

    write_test_epub_named(
        &books_dir.join("Author/Late Arrival.epub"),
        "Late Arrival",
        "Test Author",
    );
    crate::scan_library_inventory(&fixture.state, 1, false, false, false)
        .await
        .unwrap();
    // The scan invalidates the book catalog and rebuilds it in the
    // background (@rules.harbinger.interactive_priority) — wait for the
    // rebuild to land before asserting the grid sees the new book.
    for _ in 0..400 {
        let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
        if catalog.find(1, "Author/Late Arrival.epub").is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/library?library=1",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 2_000_000).await.unwrap()).unwrap();
    assert!(payload["items"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["title"] == "Late Arrival"));

    let (status, search) = web_json_response(
        &fixture.app,
        "/api/web/search?query=Cross",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(search["results"]
        .as_array()
        .unwrap()
        .iter()
        .any(|item| item["title"] == "Cross Reference Test"));
    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/home?search=Cross",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 2_000_000).await.unwrap()).unwrap();
    assert!(payload["search"]["results"].to_string().contains("Cross Reference Test"));
    // The home shelf reads the book catalog fresh-only, and a catalog build
    // that owes metadata extraction spawns a detached sweep that expires the
    // entry once its records land
    // (@rules.bookorbit.book_metadata_extraction). Wait for a settled
    // catalog — fresh with nothing owed extraction, read stable twice in a
    // row — so no straggler sweep can expire the entry between the wait and
    // the shelf read.
    let mut settled_reads = 0;
    for _ in 0..400 {
        let _ = crate::books::catalog::Catalog::load_async(&fixture.state).await;
        let settled = crate::books::catalog::Catalog::cached(&fixture.state)
            .is_some_and(|catalog| !catalog.books.iter().any(|book| book.needs_extraction));
        settled_reads = if settled { settled_reads + 1 } else { 0 };
        if settled_reads >= 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    let response = send(&fixture.app, Method::GET, "/api/web/home", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 2_000_000).await.unwrap()).unwrap();
    assert!(payload["recentlyAdded"].to_string().contains("Cross Reference Test"));

    // An unsupported format is flagged in the reader metadata and fails the
    // chapter request with 422.
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let broken = catalog.find(1, "Author/Broken.cbr").expect("cbr catalog entry");
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/read?id={}", broken.id),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 200_000).await.unwrap()).unwrap();
    assert_eq!(payload["readable"], false);
    assert!(payload["error"]
        .as_str()
        .is_some_and(|error| error.contains("not supported")));
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/read/auto/{}/chapter/0", broken.id),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);

    // The PDF opens through the reader JSON contract: the TOC titles the
    // pages and the chapter carries the text.
    let pdf = catalog.find(1, "Author/Notes.pdf").expect("pdf catalog entry");
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/read?id={}", pdf.id),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 200_000).await.unwrap()).unwrap();
    assert_eq!(payload["readable"], true);
    assert!(payload["chapters"]
        .as_array()
        .unwrap()
        .iter()
        .any(|chapter| chapter["title"] == "Page 1"));
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/read/auto/{}/chapter/0", pdf.id),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let chapter: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 2_000_000).await.unwrap()).unwrap();
    assert!(chapter["html"].as_str().unwrap().contains("Hello world."));

    // Legacy path links no longer resolve to a server-rendered page
    // (MID-only addressing): the URL serves the shell, and the overview data
    // ships through the books JSON contract.
    let response = send(
        &fixture.app,
        Method::GET,
        &format!(
            "/?library=1&path={}&view=overview",
            super::url_encode("Author/Notes.pdf")
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let shell = body_string(response).await;
    assert!(shell.contains("id=\"app\""));
    assert!(!shell.contains("Notes.pdf"));
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/books/1/{}", pdf.id),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 200_000).await.unwrap()).unwrap();
    assert_eq!(payload["author"], "Test Author");
    let editions = payload["editions"].as_array().unwrap();
    assert!(editions
        .iter()
        .any(|edition| edition["format"] == "PDF" && edition["detail"] == "1 page"));

    // The reader is client-rendered; its metadata comes from the JSON
    // contract. The TOC arrives in order, the locator starts at the top, and
    // the links are MID-addressed.
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/read?id={book_id}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 200_000).await.unwrap()).unwrap();
    let chapters = payload["chapters"].as_array().unwrap();
    assert_eq!(chapters.len(), 2);
    assert_eq!(chapters[0]["title"], "Chapter One");
    assert_eq!(chapters[1]["title"], "Chapter Two");
    assert_eq!(payload["locator"]["chapter"], 0);
    assert_eq!(payload["locator"]["offset"], 0.0);
    assert!(payload["href"].as_str().unwrap().contains("?id="));
    // The back link returns to this book's overview, not the library grid.
    let overview_href = payload["overviewHref"].as_str().unwrap();
    assert!(overview_href.contains("view=overview"), "{overview_href}");
    assert!(overview_href.contains(&format!("id={book_id}")), "{overview_href}");
    assert!(payload["bookmarks"].as_array().unwrap().is_empty());
    assert!(payload["nextChapterHref"].is_string());
    assert!(payload["prevChapterHref"].is_null());

    // The first chapter's sanitized content ships from the chapter endpoint.
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/read/auto/{book_id}/chapter/0"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let chapter: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 2_000_000).await.unwrap()).unwrap();
    assert!(chapter["html"].as_str().unwrap().contains("Hello world."));
    assert_eq!(chapter["chapterCount"], 2);

    // An unknown book id 404s; an out-of-range chapter clamps to the last
    // chapter instead of failing.
    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/read?id=does-not-exear",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/read/auto/{book_id}/chapter/0"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/read/auto/{book_id}/chapter/99"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let chapter: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 2_000_000).await.unwrap()).unwrap();
    assert_eq!(chapter["chapter"], 1);

    let response = send_json(
        &fixture.app,
        "/web/book-progress",
        serde_json::json!({
            "item_id": book_id,
            "chapter": 1,
            "offset": 0.25
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let (chapter, offset): (i64, f64) = fixture
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT chapter, offset_ratio FROM watch_progress WHERE user_id = 'admin' AND media_key = ?1",
            [book_id.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(chapter, 1);
    assert!((offset - 0.25).abs() < 0.0001);

    // The sidecar is the durable home: the save also wrote progress.json
    // beside the media, carrying the same position
    // (@rules.harbinger.media_progress_portable).
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog.find_id(&book_id).expect("book for sidecar check");
    let dir = crate::books::metadata::sidecar_dir(&fixture.state, book);
    let sidecar: serde_json::Value = serde_json::from_slice(
        &std::fs::read(dir.join("progress.json")).expect("progress.json sidecar missing"),
    )
    .unwrap();
    let entry = &sidecar["admin"];
    assert_eq!(entry["chapter"], 1);
    assert!((entry["offset_ratio"].as_f64().unwrap() - 0.25).abs() < 0.0001);

    // The saved locator comes back from the reader metadata; the saved
    // chapter's content ships from the chapter endpoint.
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/read?id={book_id}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 200_000).await.unwrap()).unwrap();
    assert_eq!(payload["locator"]["chapter"], 1);
    assert!((payload["locator"]["offset"].as_f64().unwrap() - 0.25).abs() < 0.0001);
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/read/auto/{book_id}/chapter/1"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let chapter: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 2_000_000).await.unwrap()).unwrap();
    assert!(chapter["html"].as_str().unwrap().contains("Second chapter."));

    // An explicit `at` in the URL wins over the saved offset.
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/read?id={book_id}&at=0.5"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 200_000).await.unwrap()).unwrap();
    assert!((payload["locator"]["offset"].as_f64().unwrap() - 0.5).abs() < 0.0001);

    let response = send_json(
        &fixture.app,
        "/web/book-bookmarks",
        serde_json::json!({
            "item_id": book_id,
            "chapter": 1,
            "offset": 0.5,
            "label": "Halfway"
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 100_000).await.unwrap();
    let bookmark: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let bookmark_id = bookmark["id"].as_str().unwrap().to_owned();

    // The bookmark list is JSON, in the shared bookmark shape.
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/web/book-bookmarks?id={book_id}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 200_000).await.unwrap()).unwrap();
    let bookmarks = payload["bookmarks"].as_array().unwrap();
    assert_eq!(bookmarks.len(), 1);
    assert_eq!(bookmarks[0]["label"], "Halfway");
    assert_eq!(bookmarks[0]["chapter"], 1);
    assert!((bookmarks[0]["offset"].as_f64().unwrap() - 0.5).abs() < 0.0001);
    assert!(bookmarks[0]["href"].as_str().unwrap().contains("at=0.5000"));

    let response = send_json(
        &fixture.app,
        "/web/book-bookmarks/delete",
        serde_json::json!({
            "item_id": book_id,
            "id": bookmark_id
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/web/book-bookmarks?id={book_id}"),
        Body::empty(),
    )
    .await;
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 200_000).await.unwrap()).unwrap();
    assert!(payload["bookmarks"].as_array().unwrap().is_empty());

    let response = send_json(
        &fixture.app,
        "/web/book-progress",
        serde_json::json!({
            "item_id": book_id,
            "chapter": 1,
            "offset": 1.0
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let finished: bool = fixture
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT watched FROM watch_progress WHERE user_id = 'admin' AND media_key = ?1",
            [book_id.as_str()],
            |row| row.get(0),
        )
        .unwrap();
    assert!(finished);
    // The grid shows the book as read.
    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/library?library=1",
        Body::empty(),
    )
    .await;
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 2_000_000).await.unwrap()).unwrap();
    let cross_reference = payload["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["title"] == "Cross Reference Test")
        .expect("Cross Reference Test work");
    assert_eq!(cross_reference["finished"], true);

    let response = send_json(
        &fixture.app,
        "/web/book-progress",
        serde_json::json!({
            "item_id": book_id,
            "chapter": 1,
            "char_offset": 42,
            "offset": 0.5,
            "percent": 0.75
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let (char_offset, percent): (i64, f64) = fixture
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT char_offset, percent FROM watch_progress WHERE user_id = 'admin' AND media_key = ?1",
            [book_id.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(char_offset, 42);
    assert!((percent - 0.75).abs() < 0.0001);
    // The saved character locator comes back from the reader metadata…
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/read?id={book_id}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 200_000).await.unwrap()).unwrap();
    assert_eq!(payload["locator"]["charOffset"], 42);
    // …and an explicit `char` in the URL resolves to it too.
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/read?id={book_id}&char=42"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 200_000).await.unwrap()).unwrap();
    assert_eq!(payload["locator"]["charOffset"], 42);

    let response = send_json(
        &fixture.app,
        "/web/book-bookmarks",
        serde_json::json!({
            "item_id": book_id,
            "chapter": 1,
            "char_offset": 64,
            "offset": 0.5,
            "label": "Locator bookmark"
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/web/book-bookmarks?id={book_id}"),
        Body::empty(),
    )
    .await;
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 200_000).await.unwrap()).unwrap();
    let bookmarks = payload["bookmarks"].as_array().unwrap();
    assert_eq!(bookmarks.len(), 1);
    assert_eq!(bookmarks[0]["charOffset"], 64);
    assert!(bookmarks[0]["href"].as_str().unwrap().contains("char=64"));

    let mut matched = crate::audiobookshelf::providers::MatchedBook::default();
    matched.provider = "google".to_owned();
    matched.provider_id = "google-book-1".to_owned();
    matched.title = "Cross Reference Test".to_owned();
    matched.authors = vec!["Test Author".to_owned()];
    matched.description = Some("A matched book description.".to_owned());
    matched.series = vec!["Matched Series #2".to_owned()];
    matched.genres = vec!["Science Fiction".to_owned()];
    matched.rating = Some(4.5);
    matched.ratings_count = Some(120);
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog.find(1, "Author/Book.epub").cloned().unwrap();
    let client = crate::http::client();
    assert!(
        crate::books::metadata::persist_match(
            &fixture.state,
            &book,
            &matched,
            &client,
            true,
            false,
            true,
        )
        .await
    );
    let options_uri = format!("/web/audiobook-cover/options?id={}", book.id);
    let response = send(&fixture.app, Method::GET, &options_uri, Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 200_000).await.unwrap();
    let body = String::from_utf8_lossy(&body);
    assert!(body.contains("cover.png"));
    assert!(body.contains("\"resolution\":\"1 × 1\""));
    let response = send_json(
        &fixture.app,
        "/web/audiobook-cover/select",
        serde_json::json!({
            "id": book.id,
            "source": "folder",
            "file": "cover.png"
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let sidecar = crate::books::metadata::sidecar_dir(&fixture.state, &book);
    assert!(crate::books::metadata::cover(&sidecar).is_some());
    crate::books::catalog::clear_cache();
    // The grid endpoint never waits on a cold catalog build; warm the catalog
    // (the way the retired server page did through its loader) before
    // asserting the matched metadata on the grid.
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    assert!(catalog
        .books
        .iter()
        .any(|book| book.title == "Cross Reference Test"));
    // The grid is client-rendered; the matched metadata comes from the JSON
    // contract. The series label replaces the old chapter-count line.
    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/library?library=1",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 2_000_000).await.unwrap()).unwrap();
    let items = payload["items"].as_array().unwrap();
    let cross_reference = items
        .iter()
        .find(|item| item["title"] == "Cross Reference Test")
        .expect("Cross Reference Test work");
    assert_eq!(cross_reference["subtitle"], "Test Author");
    let details = cross_reference["details"].as_str().unwrap_or_default();
    assert!(details.contains("#2 · Matched Series"), "{details}");
    assert!(!details.contains("chapters"), "{details}");
    // The grid filters resolve against the matched metadata.
    for filter in [
        "series=Matched%20Series",
        "author=Test%20Author",
        "genre=Science%20Fiction",
    ] {
        let response = send(
            &fixture.app,
            Method::GET,
            &format!("/api/web/library?library=1&{filter}"),
            Body::empty(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK, "{filter}");
        let payload: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 2_000_000).await.unwrap())
                .unwrap();
        assert!(
            payload["items"]
                .as_array()
                .unwrap()
                .iter()
                .any(|item| item["title"] == "Cross Reference Test"),
            "{filter} lost the matched work"
        );
    }
    // The overview now ships as JSON; the client renders the matched metadata.
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/books/1/{}", book_id),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 200_000).await.unwrap()).unwrap();
    assert!(payload["description"].to_string().contains("A matched book description."));
    assert!(payload["series"].to_string().contains("Matched Series"));
    assert_eq!(payload["matched"]["providerLabel"], "Google Books");
    assert_eq!(payload["matched"]["providerId"], "google-book-1");
    assert_eq!(
        payload["matched"]["entryUrl"],
        "https://books.google.com/books?id=google-book-1"
    );
    assert_eq!(payload["matched"]["manual"], false);
    assert_eq!(payload["matched"]["coverKept"], false);
    let genres = payload["genres"].as_array().unwrap();
    assert!(genres.iter().any(|genre| genre == "Science Fiction"));
    assert_eq!(payload["rating"], 4.5);
    let editions = payload["editions"].as_array().unwrap();
    assert!(!editions.is_empty());
    for edition in editions {
        assert!(edition["downloadHref"]
            .to_string()
            .contains("/web/book-download"));
    }
    let download_uri = format!(
        "/web/book-download?library=1&path={}",
        super::url_encode("Author/Book.epub")
    );
    let response = send(&fixture.app, Method::GET, &download_uri, Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers().get(header::CONTENT_TYPE).unwrap(),
        "application/epub+zip"
    );
    let bytes = to_bytes(response.into_body(), 2_000_000).await.unwrap();
    assert!(bytes.starts_with(b"PK"));
    let download_by_id = format!("/web/book-download?id={book_id}");
    let response = send(&fixture.app, Method::GET, &download_by_id, Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), 2_000_000).await.unwrap();
    assert!(bytes.starts_with(b"PK"));

    let sidecar = crate::books::metadata::sidecar_dir(&fixture.state, &book);
    std::fs::create_dir_all(&sidecar).unwrap();
    let cover = sidecar.join("cover.png");
    std::fs::write(&cover, b"keep-me").unwrap();
    matched.title = "Demo".to_owned();
    assert!(
        crate::books::metadata::persist_match(
            &fixture.state,
            &book,
            &matched,
            &client,
            false,
            true,
            false,
        )
        .await
    );
    assert!(cover.is_file());
    assert_eq!(std::fs::read(&cover).unwrap(), b"keep-me");
    let metadata: serde_json::Value =
        serde_json::from_slice(&std::fs::read(sidecar.join("metadata.json")).unwrap()).unwrap();
    assert_eq!(metadata["coverKept"], true);
    assert_eq!(metadata["matchManual"], true);
    crate::books::catalog::clear_cache();
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/books/1/{}", book_id),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 200_000).await.unwrap()).unwrap();
    assert_eq!(payload["title"], "Demo");
    let related = payload["related"].as_array().unwrap();
    assert!(related
        .iter()
        .any(|link| link["kind"] == "movie" && link["library"] == "Movies"));
    assert_eq!(payload["matched"]["manual"], true);
    assert_eq!(payload["matched"]["coverKept"], true);
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/web/related?title={}", super::url_encode("Demo")),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 200_000).await.unwrap();
    assert!(String::from_utf8_lossy(&body).contains("Demo.mkv"));

    let response = send(
        &fixture.app,
        Method::GET,
        "/library/sections",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 1_000_000).await.unwrap();
    assert!(!String::from_utf8_lossy(&body).contains("Ebooks"));
}

#[tokio::test]
async fn web_reader_chapter_content_is_sanitized() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let books_dir = fixture.root.join("media/books/unsafe");
    write_test_epub_unsafe(&books_dir.join("Author/Unsafe.epub"));
    add_books_library(&fixture, "Ebooks", &books_dir);
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog
        .find(1, "Author/Unsafe.epub")
        .expect("unsafe catalog entry");
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/read/auto/{}/chapter/0", book.id),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 2_000_000).await.unwrap()).unwrap();
    let html = payload["html"].as_str().unwrap();
    // Executable markup and event handlers do not survive the sanitizer.
    assert!(!html.contains("<script"), "{html}");
    assert!(!html.contains("<iframe"), "{html}");
    assert!(!html.contains("onclick"), "{html}");
    // Safe formatting survives; the link keeps its text but loses its dead
    // route; the data: image survives.
    assert!(html.contains("<strong>text</strong>"), "{html}");
    assert!(html.contains("good link"), "{html}");
    assert!(!html.contains("href=\"https://example.com"), "{html}");
    assert!(html.contains("data:image/png"), "{html}");
}

#[tokio::test]
async fn reader_js_owns_the_reader_ui() {
    // The reader page is retired; the client renderer owns the UI the server
    // page used to embed. Assert the ported hooks stay in place.
    let fixture = fixture();
    let response = send(
        &fixture.app,
        Method::GET,
        "/web/views/reader.js",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let js = body_string(response).await;
    assert!(js.contains(r#"event.key === "ArrowLeft""#));
    assert!(js.contains(r#"event.key === "ArrowRight""#));
    assert!(js.contains("reader-font-dialog"));
    assert!(js.contains("reader-chapter-dialog"));
    assert!(js.contains("reader-bookmark-dialog"));
    assert!(js.contains("Add bookmark at this page"));
    assert!(js.contains("data-reader-viewport"));
    assert!(js.contains("harbingerReaderLineHeight"));
    assert!(js.contains("harbingerReaderParagraphSpacing"));
    assert!(js.contains("bookerly"));
}

#[tokio::test]
async fn book_unread_resets_progress_and_both_book_shelves_remove_cards() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let books_dir = fixture.root.join("media/unread-books");
    write_test_epub_named(
        &books_dir.join("Author/Unread Book.epub"),
        "Unread Book",
        "Author One",
    );
    add_books_library(&fixture, "Ebooks", &books_dir);
    let book_id = crate::books::catalog::Catalog::load_async(&fixture.state)
        .await
        .find(1, "Author/Unread Book.epub")
        .unwrap()
        .id
        .clone();

    let response = send_json(
        &fixture.app,
        "/web/book-progress",
        serde_json::json!({
            "library": 1,
            "path": "Author/Unread Book.epub",
            "chapter": 1,
            "offset": 0.5,
            "percent": 0.5
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let home = send(&fixture.app, Method::GET, "/api/web/home", Body::empty()).await;
    let home: serde_json::Value =
        serde_json::from_slice(&to_bytes(home.into_body(), 1_000_000).await.unwrap()).unwrap();
    let reading = home["continueReading"].as_array().unwrap();
    assert_eq!(reading.len(), 1);
    assert_eq!(reading[0]["key"], book_id);
    // Every continue card can be removed.
    assert_eq!(reading[0]["actions"]["removeFromContinue"], true);

    // Mark as unread: the card reads 0% and the work leaves Continue Reading.
    let response = send_json(
        &fixture.app,
        "/web/watch-action",
        serde_json::json!({
            "id": book_id,
            "action": "unwatched",
            "scope": "ebook"
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let (percent, finished): (f64, bool) = fixture
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT percent, watched FROM watch_progress WHERE user_id = 'admin' AND media_key = ?1",
            [book_id.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(percent, 0.0);
    assert!(!finished);
    let home = send(&fixture.app, Method::GET, "/api/web/home", Body::empty()).await;
    let home: serde_json::Value =
        serde_json::from_slice(&to_bytes(home.into_body(), 1_000_000).await.unwrap()).unwrap();
    assert!(home["continueReading"].as_array().unwrap().is_empty());

    // The reader's read toggle reports its current page even when unmarking;
    // the server must still reset the saved position to 0%.
    let response = send_json(
        &fixture.app,
        "/web/book-progress",
        serde_json::json!({
            "library": 1,
            "path": "Author/Unread Book.epub",
            "chapter": 1,
            "offset": 1.0,
            "percent": 1.0,
            "finished": false
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let (chapter, offset, percent): (i64, f64, f64) = fixture
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT chapter, offset_ratio, percent FROM watch_progress WHERE user_id = 'admin' AND media_key = ?1",
            [book_id.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(chapter, 0);
    assert_eq!(offset, 0.0);
    assert_eq!(percent, 0.0);

    let response = send_json(
        &fixture.app,
        "/web/book-progress",
        serde_json::json!({
            "library": 1,
            "path": "Author/Unread Book.epub",
            "chapter": 1,
            "offset": 0.5,
            "percent": 0.5
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    // Remove from Continue Reading hides the work without clearing progress.
    let response = send_json(
        &fixture.app,
        "/web/watch-action",
        serde_json::json!({
            "id": book_id,
            "action": "remove_from_continue",
            "scope": "ebook"
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let (percent, hidden): (f64, bool) = fixture
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT percent, hidden_from_continue FROM watch_progress WHERE user_id = 'admin' AND media_key = ?1",
            [book_id.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert!((percent - 0.5).abs() < 0.0001);
    assert!(hidden);
    let home = send(&fixture.app, Method::GET, "/api/web/home", Body::empty()).await;
    let home: serde_json::Value =
        serde_json::from_slice(&to_bytes(home.into_body(), 1_000_000).await.unwrap()).unwrap();
    assert!(home["continueReading"].as_array().unwrap().is_empty());

    // Resuming reading puts the work back on the shelf.
    let response = send_json(
        &fixture.app,
        "/web/book-progress",
        serde_json::json!({
            "library": 1,
            "path": "Author/Unread Book.epub",
            "chapter": 1,
            "offset": 0.6,
            "percent": 0.6
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let (percent, hidden): (f64, bool) = fixture
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT percent, hidden_from_continue FROM watch_progress WHERE user_id = 'admin' AND media_key = ?1",
            [book_id.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert!((percent - 0.6).abs() < 0.0001);
    assert!(!hidden);
    let home = send(&fixture.app, Method::GET, "/api/web/home", Body::empty()).await;
    let home: serde_json::Value =
        serde_json::from_slice(&to_bytes(home.into_body(), 1_000_000).await.unwrap()).unwrap();
    assert_eq!(home["continueReading"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn removing_a_book_edition_hides_the_whole_work_until_it_is_reopened() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let books_dir = fixture.root.join("media/edition-books");
    write_test_epub_named(&books_dir.join("Author/Duplicate.epub"), "Duplicate", "Author One");
    write_test_epub_named(
        &books_dir.join("Author/Duplicate Copy.epub"),
        "Duplicate",
        "Author One",
    );
    add_books_library(&fixture, "Ebooks", &books_dir);
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let first = catalog.find(1, "Author/Duplicate.epub").unwrap();
    let keys = catalog
        .editions_of(first)
        .iter()
        .map(|edition| edition.key.clone())
        .collect::<Vec<_>>();
    assert_eq!(keys.len(), 2);

    for key in &keys {
        let book = catalog
            .books
            .iter()
            .find(|book| &book.key == key)
            .unwrap();
        let response = send_json(
            &fixture.app,
            "/web/book-progress",
            serde_json::json!({
                "library": 1,
                "path": book.rel_path,
                "chapter": 0,
                "offset": 0.5,
                "percent": 0.5
            }),
        )
        .await;
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
    }

    let home = send(&fixture.app, Method::GET, "/api/web/home", Body::empty()).await;
    let home: serde_json::Value =
        serde_json::from_slice(&to_bytes(home.into_body(), 1_000_000).await.unwrap()).unwrap();
    let reading = home["continueReading"].as_array().unwrap();
    assert_eq!(reading.len(), 1);
    let card_key = reading[0]["key"].as_str().unwrap().to_owned();
    assert_eq!(reading[0]["actions"]["removeFromContinue"], true);

    let response = send_json(
        &fixture.app,
        "/web/watch-action",
        serde_json::json!({
            "id": card_key,
            "action": "remove_from_continue",
            "scope": "ebook"
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let hidden: i64 = fixture
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT COUNT(*) FROM watch_progress
              WHERE user_id = 'admin' AND hidden_from_continue = 1
                AND media_key IN (?1, ?2)",
            [keys[0].as_str(), keys[1].as_str()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(hidden, 2, "every edition must leave Continue Reading");

    // This is the reload path: the work must stay gone until an edition is
    // opened (progress saved) again.
    let home = send(&fixture.app, Method::GET, "/api/web/home", Body::empty()).await;
    let home: serde_json::Value =
        serde_json::from_slice(&to_bytes(home.into_body(), 1_000_000).await.unwrap()).unwrap();
    assert!(home["continueReading"].as_array().unwrap().is_empty());

    let response = send_json(
        &fixture.app,
        "/web/book-progress",
        serde_json::json!({
            "library": 1,
            "path": "Author/Duplicate.epub",
            "chapter": 0,
            "offset": 0.6,
            "percent": 0.6
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let home = send(&fixture.app, Method::GET, "/api/web/home", Body::empty()).await;
    let home: serde_json::Value =
        serde_json::from_slice(&to_bytes(home.into_body(), 1_000_000).await.unwrap()).unwrap();
    assert_eq!(home["continueReading"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn web_book_library_reads_mobi_azw3_and_pdf() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let books_dir = fixture.root.join("media/books/formats");
    let epub_path = books_dir.join("Author/Formats Test.epub");
    write_test_epub_named(&epub_path, "Formats Test", "Format Author");
    write_test_mobi_and_azw3(&epub_path);
    write_test_pdf(
        &books_dir.join("Author/Formats Test.pdf"),
        "Formats Test",
        "Format Author",
    );
    add_books_library(&fixture, "Formats", &books_dir);

    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    for (path, format) in [
        ("Author/Formats Test.epub", "EPUB"),
        ("Author/Formats Test.mobi", "MOBI"),
        ("Author/Formats Test.azw3", "AZW3"),
        ("Author/Formats Test.pdf", "PDF"),
    ] {
        let book = catalog
            .find(1, path)
            .unwrap_or_else(|| panic!("missing {path}"));
        assert_eq!(book.format, format);
        assert!(book.error.is_none(), "{path} failed: {:?}", book.error);
        assert!(book.can_read());
        assert!(!book.chapters.is_empty());
    }

    // The library grid is client-rendered; its data comes from the JSON
    // contract.
    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/library?library=1",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 2_000_000).await.unwrap()).unwrap();
    let items = payload["items"].as_array().unwrap();
    let work = items
        .iter()
        .find(|item| item["title"] == "Formats Test")
        .expect("Formats Test work");
    assert_eq!(work["subtitle"], "Format Author");
    assert!(work["details"]
        .as_str()
        .is_some_and(|details| details.contains("4 editions")));
    assert!(items.iter().all(|item| item["details"]
        .as_str()
        .is_none_or(|details| !details.contains("not supported"))));

    // Every format opens through the reader JSON contract: the metadata
    // carries the TOC, the chapter endpoint carries the sanitized content.
    for (path, chapter_title) in [
        ("Author/Formats Test.mobi", "Chapter 1"),
        ("Author/Formats Test.azw3", "Chapter 1"),
        ("Author/Formats Test.pdf", "Page 1"),
    ] {
        let book = catalog.find(1, path).unwrap();
        let id = book.id.clone();
        let response = send(
            &fixture.app,
            Method::GET,
            &format!("/api/web/read?id={id}"),
            Body::empty(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        let payload: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 200_000).await.unwrap()).unwrap();
        assert_eq!(payload["readable"], true, "{path}");
        assert!(
            payload["chapters"]
                .as_array()
                .unwrap()
                .iter()
                .any(|chapter| chapter["title"] == chapter_title),
            "{path}"
        );
        let response = send(
            &fixture.app,
            Method::GET,
            &format!("/api/web/read/auto/{id}/chapter/0"),
            Body::empty(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        let chapter: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 2_000_000).await.unwrap()).unwrap();
        assert!(
            chapter["html"].as_str().unwrap().contains("Hello world."),
            "{path}"
        );
    }

    let pdf_id = catalog
        .find(1, "Author/Formats Test.pdf")
        .unwrap()
        .id
        .clone();
    let response = send_json(
        &fixture.app,
        "/web/book-progress",
        serde_json::json!({
            "item_id": pdf_id,
            "chapter": 0,
            "offset": 0.5
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn web_book_library_reads_cbz_and_fb2() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let books_dir = fixture.root.join("media/books/comics");
    write_test_cbz(&books_dir.join("Comic.cbz"));
    write_test_fb2(&books_dir.join("Story.fb2"), "Story", "Test Author");
    std::fs::write(books_dir.join("Broken.cbr"), b"Rar!\x1a\x07\x00").unwrap();
    add_books_library(&fixture, "Comics", &books_dir);

    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    for (path, format) in [("Comic.cbz", "CBZ"), ("Story.fb2", "FB2")] {
        let book = catalog
            .find(1, path)
            .unwrap_or_else(|| panic!("missing {path}"));
        assert_eq!(book.format, format);
        assert!(book.error.is_none(), "{path} failed: {:?}", book.error);
        assert!(book.can_read());
        assert!(!book.chapters.is_empty());
    }
    let broken = catalog.find(1, "Broken.cbr").unwrap();
    assert_eq!(broken.format, "CBR");
    assert!(!broken.can_read());

    // The reader is client-rendered; chapters arrive through the JSON
    // contract addressed by the item id.
    let comic = catalog.find(1, "Comic.cbz").unwrap();
    let comic_id = comic.id.clone();
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/read?id={comic_id}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 200_000).await.unwrap()).unwrap();
    assert!(
        payload["chapters"]
            .as_array()
            .unwrap()
            .iter()
            .any(|chapter| chapter["title"] == "Page 1"),
        "CBZ pages are titled Page N"
    );
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/read/auto/{comic_id}/chapter/0"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let chapter: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 2_000_000).await.unwrap()).unwrap();
    assert!(
        chapter["html"].as_str().unwrap().contains("data:image/png"),
        "CBZ page images should be inlined"
    );

    let story = catalog.find(1, "Story.fb2").unwrap();
    let story_id = story.id.clone();
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/read/auto/{story_id}/chapter/0"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let chapter: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 2_000_000).await.unwrap()).unwrap();
    assert!(chapter["html"].as_str().unwrap().contains("Hello FB2 world."));

    // An unsupported format fails the chapter request with 422, not a silent
    // empty page.
    let broken = catalog.find(1, "Broken.cbr").unwrap();
    let broken_id = broken.id.clone();
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/read/auto/{broken_id}/chapter/0"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn embedded_epub_series_survives_the_reader_engine() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let books_dir = fixture.root.join("media/books/series");
    write_test_epub_with_series(
        &books_dir.join("Series.epub"),
        "Series Book",
        "Series Author",
        Some(("Test Series", "2")),
    );
    add_books_library(&fixture, "Series", &books_dir);

    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog.find(1, "Series.epub").unwrap();
    assert_eq!(book.series.as_deref(), Some("Test Series #2"));
}

#[tokio::test]
async fn book_editions_group_across_author_order_and_subtitles() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let books_dir = fixture.root.join("media/books/grouping");
    write_test_epub_named(&books_dir.join("It.epub"), "It", "Stephen King");
    write_test_epub_named(
        &books_dir.join("It Novel.epub"),
        "It: A Novel",
        "King, Stephen",
    );
    add_books_library(&fixture, "Grouping", &books_dir);

    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let works = catalog.works_for_library(1);
    assert_eq!(works.len(), 1);
    assert_eq!(works[0].len(), 2);

    let (status, payload) = web_json_response(
        &fixture.app,
        "/api/web/library?library=1",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let items = payload["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert!(items[0]["details"]
        .as_str()
        .is_some_and(|details| details.contains("2 editions")));
    let cards_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/cards.js", Body::empty()).await,
    )
    .await;
    assert!(cards_js.contains("data-media-info"));
    assert!(cards_js.contains("File information"));
}

#[tokio::test]
async fn embedded_book_metadata_outranks_automatic_match_until_manual_override() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let books_dir = fixture.root.join("media/embedded-trust");
    write_test_epub_named(
        &books_dir.join("Author/Trust.epub"),
        "Embedded Title",
        "Embedded Author",
    );
    let canonical_books = std::fs::canonicalize(&books_dir).unwrap();
    let library_index = {
        let mut config = fixture.config.lock().unwrap();
        config.libraries.push(ConfigLibrary {
            name: "Embedded Trust".to_owned(),
            kind: "books".to_owned(),
            enabled: true,
            folders: vec![canonical_books],
            show_recently_added: false,
            show_continue_watching: false,
            scan_enabled: false,
            scan_interval_value: 5,
            scan_interval_unit: "minutes".to_owned(),
            plex_agent: None,
            plex_scanner: None,
            plex_language: None,
            metadata_agent_provider_group_id: None,
            plex_preferences: None,
        });
        sync_config_libraries(&fixture.db.lock().unwrap(), &config).unwrap();
        config.libraries.len() - 1
    };
    crate::books::catalog::clear_cache();
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog
        .find(library_index, "Author/Trust.epub")
        .cloned()
        .unwrap();
    assert_eq!(book.title, "Embedded Title");
    assert_eq!(book.author.as_deref(), Some("Embedded Author"));

    let mut matched = crate::audiobookshelf::providers::MatchedBook::default();
    matched.provider = "google".to_owned();
    matched.provider_id = "trust-1".to_owned();
    matched.title = "Discovered Title".to_owned();
    matched.authors = vec!["Discovered Author".to_owned()];
    let client = crate::http::client();
    assert!(
        crate::books::metadata::persist_match(
            &fixture.state,
            &book,
            &matched,
            &client,
            false,
            false,
            true,
        )
        .await
    );
    crate::books::catalog::clear_cache();
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog
        .find(library_index, "Author/Trust.epub")
        .cloned()
        .unwrap();
    assert_eq!(book.title, "Embedded Title");
    assert_eq!(book.author.as_deref(), Some("Embedded Author"));
    assert!(!book.manual_match);
    assert_eq!(book.matched_title.as_deref(), Some("Discovered Title"));
    assert_eq!(book.provider.as_deref(), Some("google"));
    assert_eq!(book.provider_id.as_deref(), Some("trust-1"));

    assert!(
        crate::books::metadata::persist_match(
            &fixture.state,
            &book,
            &matched,
            &client,
            false,
            true,
            false,
        )
        .await
    );
    crate::books::catalog::clear_cache();
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog
        .find(library_index, "Author/Trust.epub")
        .cloned()
        .unwrap();
    assert_eq!(book.title, "Discovered Title");
    assert_eq!(book.author.as_deref(), Some("Discovered Author"));
    assert!(book.manual_match);
}

#[tokio::test]
async fn book_related_endpoint_finds_matching_audiobook() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture =
        audiobook_web_fixture_with_metadata("book-related-audio", "A related description.");
    let books_dir = fixture.root.join("books");
    write_test_epub_named(
        &books_dir.join("Nora Vale/The Silent Harbor.epub"),
        "The Silent Harbor",
        "Nora Vale",
    );
    let canonical_books = std::fs::canonicalize(&books_dir).unwrap();
    {
        let mut config = fixture.config.lock().unwrap();
        config.libraries.push(ConfigLibrary {
            name: "Ebooks".to_owned(),
            kind: "books".to_owned(),
            enabled: true,
            folders: vec![canonical_books],
            show_recently_added: true,
            show_continue_watching: true,
            scan_enabled: true,
            scan_interval_value: 5,
            scan_interval_unit: "minutes".to_owned(),
            plex_agent: None,
            plex_scanner: None,
            plex_language: None,
            metadata_agent_provider_group_id: None,
            plex_preferences: None,
        });
        sync_config_libraries(&fixture.db.lock().unwrap(), &config).unwrap();
    }
    crate::books::catalog::clear_cache();
    let uri = format!(
        "/web/related?title={}&author={}",
        super::url_encode("The Silent Harbor"),
        super::url_encode("Nora Vale")
    );
    let response = send(&fixture.app, Method::GET, &uri, Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 200_000).await.unwrap();
    let body = String::from_utf8_lossy(&body);
    assert!(body.contains("audiobook"));
    // @rules.harbinger.media_artwork_ids — related items link by item id,
    // never `?path=`.
    let audiobook_id = crate::audiobookshelf::catalog::Catalog::load(&fixture.state)
        .libraries[0]
        .items[0]
        .id
        .clone();
    assert!(body.contains(&format!(
        "/?id={}",
        crate::media_store::short_id(&audiobook_id)
    )));
    assert!(body.contains("The Silent Harbor"));
    // The legacy path overview URL serves the shell; the data lives in the
    // books JSON contract.
    let overview_uri = format!(
        "/?library=1&path={}&view=overview",
        super::url_encode("Nora Vale/The Silent Harbor.epub")
    );
    let response = send(&fixture.app, Method::GET, &overview_uri, Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let shell = body_string(response).await;
    assert!(shell.contains("id=\"app\""));
    assert!(!shell.contains("The Silent Harbor"));
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog
        .find(1, "Nora Vale/The Silent Harbor.epub")
        .expect("book catalog entry");
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/books/1/{}", book.id),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 200_000).await.unwrap()).unwrap();
    let related = payload["related"].as_array().unwrap();
    let audiobook = related
        .iter()
        .find(|link| link["kind"] == "audiobook" && link["title"] == "The Silent Harbor")
        .expect("related audiobook link");
    let audiobook_library = fixture.config.lock().unwrap().libraries[0].name.clone();
    assert_eq!(audiobook["library"], audiobook_library);
    assert!(audiobook["cover"].to_string().contains("/api/artwork"));
    // @rules.harbinger.media_artwork_ids — the link is id-addressed.
    assert!(audiobook["href"]
        .as_str()
        .is_some_and(|href| href.starts_with("/?id=")));
}

#[tokio::test]
async fn cross_reference_links_every_medium_in_both_directions() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture_with_metadata("cross-reference-all", "Related.");
    let books_dir = fixture.root.join("cross-books");
    write_test_epub_named(
        &books_dir.join("Nora Vale/The Silent Harbor.epub"),
        "The Silent Harbor",
        "Nora Vale",
    );
    let movie_dir = fixture.root.join("cross-movies");
    std::fs::create_dir_all(&movie_dir).unwrap();
    let movie_path = movie_dir.join("The Silent Harbor (2024).mkv");
    std::fs::write(&movie_path, b"0123456789abcdef").unwrap();
    let movie_dir_b = fixture.root.join("cross-movies-b");
    std::fs::create_dir_all(&movie_dir_b).unwrap();
    let movie_path_b = movie_dir_b.join("The Silent Harbor (2024).mkv");
    std::fs::write(&movie_path_b, b"0123456789abcdef").unwrap();
    let tv_dir = fixture.root.join("cross-tv");
    let season_dir = tv_dir.join("The Silent Harbor").join("Season 01");
    std::fs::create_dir_all(&season_dir).unwrap();
    let episode_path = season_dir.join("The Silent Harbor S01E01.mkv");
    std::fs::write(&episode_path, b"0123456789abcdef").unwrap();

    let canonical = |path: &std::path::Path| std::fs::canonicalize(path).unwrap();
    let (book_library, movie_library, _movie_library_b, tv_library) = {
        let mut config = fixture.config.lock().unwrap();
        let book_library = config.libraries.len();
        config.libraries.push(ConfigLibrary {
            name: "Ebooks".to_owned(),
            kind: "books".to_owned(),
            enabled: true,
            folders: vec![canonical(&books_dir)],
            show_recently_added: true,
            show_continue_watching: true,
            scan_enabled: true,
            scan_interval_value: 5,
            scan_interval_unit: "minutes".to_owned(),
            plex_agent: None,
            plex_scanner: None,
            plex_language: None,
            metadata_agent_provider_group_id: None,
            plex_preferences: None,
        });
        let movie_library = config.libraries.len();
        config.libraries.push(ConfigLibrary {
            name: "Films".to_owned(),
            kind: "movie".to_owned(),
            enabled: true,
            folders: vec![canonical(&movie_dir)],
            show_recently_added: true,
            show_continue_watching: true,
            scan_enabled: true,
            scan_interval_value: 5,
            scan_interval_unit: "minutes".to_owned(),
            plex_agent: None,
            plex_scanner: None,
            plex_language: None,
            metadata_agent_provider_group_id: None,
            plex_preferences: None,
        });
        let movie_library_b = config.libraries.len();
        let mut second_movie_library = config.libraries[movie_library].clone();
        second_movie_library.name = "Films B".to_owned();
        second_movie_library.folders = vec![canonical(&movie_dir_b)];
        config.libraries.push(second_movie_library);
        let tv_library = config.libraries.len();
        config.libraries.push(ConfigLibrary {
            name: "Shows".to_owned(),
            kind: "tv".to_owned(),
            enabled: true,
            folders: vec![canonical(&tv_dir)],
            show_recently_added: true,
            show_continue_watching: true,
            scan_enabled: true,
            scan_interval_value: 5,
            scan_interval_unit: "minutes".to_owned(),
            plex_agent: None,
            plex_scanner: None,
            plex_language: None,
            metadata_agent_provider_group_id: None,
            plex_preferences: None,
        });
        sync_config_libraries(&fixture.db.lock().unwrap(), &config).unwrap();
        (book_library, movie_library, movie_library_b, tv_library)
    };
    {
        let mut media = fixture.state.media.write().unwrap();
        let mut items = (**media).clone();
        items.push(Media {
            id: "cross-movie-1".to_owned(),
            title: "The Silent Harbor (2024)".to_owned(),
            path: canonical(&movie_path),
            size: 16,
            container: "mkv".to_owned(),
            mime: "video/x-matroska".to_owned(),
            metadata_revision: 0,
            modified_at: 0,
        });
        items.push(Media {
            id: "cross-movie-2".to_owned(),
            title: "The Silent Harbor (2024)".to_owned(),
            path: canonical(&movie_path_b),
            size: 16,
            container: "mkv".to_owned(),
            mime: "video/x-matroska".to_owned(),
            metadata_revision: 0,
            modified_at: 0,
        });
        items.push(Media {
            id: "cross-tv-1".to_owned(),
            title: "The Silent Harbor".to_owned(),
            path: canonical(&episode_path),
            size: 16,
            container: "mkv".to_owned(),
            mime: "video/x-matroska".to_owned(),
            metadata_revision: 0,
            modified_at: 0,
        });
        *media = Arc::new(items);
    }
    crate::books::catalog::clear_cache();
    crate::audiobookshelf::catalog::invalidate_cache();
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    assert!(catalog
        .find(book_library, "Nora Vale/The Silent Harbor.epub")
        .is_some());
    // The movie watch view is client-rendered; its related links come from
    // the watch JSON contract (id-addressed, naming the other medium/library).
    let audiobook_library = fixture.config.lock().unwrap().libraries[0].name.clone();
    let movie_payload = watch_json(&fixture.app, &crate::media_store::short_id("cross-movie-1")).await;
    assert!(movie_payload["related"].as_array().unwrap().iter().any(|link| {
        link["kind"] == "audiobook" && link["library"] == audiobook_library
    }));
    assert!(movie_payload["related"].as_array().unwrap().iter().any(|link| {
        link["kind"] == "book" && link["library"] == "Ebooks"
    }));
    assert!(movie_payload["related"].as_array().unwrap().iter().any(|link| {
        link["kind"] == "movie" && link["library"] == "Films B"
    }));
    let movie_payload_b = watch_json(&fixture.app, &crate::media_store::short_id("cross-movie-2")).await;
    assert!(movie_payload_b["related"].as_array().unwrap().iter().any(|link| {
        link["kind"] == "movie" && link["library"] == "Films"
    }));

    let tv_show_id = super::metadata_records::show_id_for(tv_library + 1, std::path::Path::new("The Silent Harbor"));
    let (status, tv_payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/show?id={tv_show_id}&view=show"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let tv_related = tv_payload["related"].as_array().unwrap();
    assert!(tv_related.iter().any(|link| link["kind"] == "audiobook"));
    assert!(tv_related.iter().any(|link| link["kind"] == "book"));

    let (status, book_payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/library?library={book_library}"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let book_related = book_payload["items"][0]["related"].as_array().unwrap();
    assert!(book_related.iter().any(|link| link["kind"] == "audiobook"));
    let (status, audiobook_payload) = web_json_response(
        &fixture.app,
        "/api/web/library?library=0",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let audiobook_related = audiobook_payload["items"][0]["related"].as_array().unwrap();
    assert!(audiobook_related.iter().any(|link| link["kind"] == "book"));

    // The movie/TV grids are client-rendered; their related links come from
    // the library JSON contract.
    let grid = |library_index: usize| {
        let app = fixture.app.clone();
        async move {
            let response = send(
                &app,
                Method::GET,
                &format!("/api/web/library?library={library_index}"),
                Body::empty(),
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK, "library {library_index} grid");
            serde_json::from_slice(&to_bytes(response.into_body(), 200_000).await.unwrap())
                .unwrap()
        }
    };
    let movie_grid: serde_json::Value = grid(movie_library).await;
    let tv_grid: serde_json::Value = grid(tv_library).await;
    for payload in [movie_grid, tv_grid] {
        let related = payload["items"][0]["related"].as_array().unwrap();
        assert!(related.iter().any(|link| link["kind"] == "audiobook"));
        assert!(related.iter().any(|link| link["kind"] == "book"));
    }

    let (status, search) = web_json_response(
        &fixture.app,
        &format!(
            "/api/web/search?query={}",
            super::url_encode("The Silent Harbor")
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let results = search["results"].as_array().unwrap();
    assert!(results.iter().any(|item| item["related"]
        .as_array()
        .is_some_and(|related| related.iter().any(|link| link["kind"] == "audiobook"))));
}


#[tokio::test]
async fn nested_book_folders_do_not_duplicate_a_book() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let books_dir = fixture.root.join("nested-books");
    let nested = books_dir.join("Fantasy");
    write_test_epub_named(&nested.join("Book.epub"), "Nested Book", "Nested Author");
    let library_index = {
        let mut config = fixture.config.lock().unwrap();
        let index = config.libraries.len();
        config.libraries.push(ConfigLibrary {
            name: "Nested Ebooks".to_owned(),
            kind: "books".to_owned(),
            enabled: true,
            folders: vec![
                std::fs::canonicalize(&nested).unwrap(),
                std::fs::canonicalize(&books_dir).unwrap(),
            ],
            show_recently_added: true,
            show_continue_watching: true,
            scan_enabled: true,
            scan_interval_value: 5,
            scan_interval_unit: "minutes".to_owned(),
            plex_agent: None,
            plex_scanner: None,
            plex_language: None,
            metadata_agent_provider_group_id: None,
            plex_preferences: None,
        });
        sync_config_libraries(&fixture.db.lock().unwrap(), &config).unwrap();
        index
    };
    crate::books::catalog::clear_cache();
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    assert_eq!(catalog.for_library(library_index).count(), 1);
    let library = fixture.config.lock().unwrap().libraries[library_index].clone();
    assert_eq!(crate::books::catalog::count_books(&library), 1);
}

#[tokio::test]
async fn book_rename_keeps_content_identity_and_sidecar_metadata() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let books_dir = fixture.root.join("rename-books");
    let old_path = books_dir.join("Author/Old Name.epub");
    write_test_epub_named(&old_path, "Embedded Title", "Embedded Author");
    let content_hash = crate::books::catalog::file_content_hash(&old_path).unwrap();
    let sidecar_library_index = fixture.config.lock().unwrap().libraries.len();
    let book_object_id =
        crate::books::catalog::content_book_id(sidecar_library_index, &content_hash);
    let hashed_sidecar = books_dir.join(format!("Author/.hbgr/objects/{book_object_id}"));
    std::fs::create_dir_all(&hashed_sidecar).unwrap();
    std::fs::write(
        hashed_sidecar.join("metadata.json"),
        serde_json::json!({
            "id": book_object_id,
            "title": "Manual Title",
            "authors": ["Manual Author"],
            "contentHash": content_hash,
            "matchManual": true
        })
        .to_string(),
    )
    .unwrap();
    let library_index = {
        let mut config = fixture.config.lock().unwrap();
        let index = config.libraries.len();
        config.libraries.push(ConfigLibrary {
            name: "Rename Ebooks".to_owned(),
            kind: "books".to_owned(),
            enabled: true,
            folders: vec![std::fs::canonicalize(&books_dir).unwrap()],
            show_recently_added: true,
            show_continue_watching: true,
            scan_enabled: true,
            scan_interval_value: 5,
            scan_interval_unit: "minutes".to_owned(),
            plex_agent: None,
            plex_scanner: None,
            plex_language: None,
            metadata_agent_provider_group_id: None,
            plex_preferences: None,
        });
        sync_config_libraries(&fixture.db.lock().unwrap(), &config).unwrap();
        index
    };
    crate::books::catalog::clear_cache();
    let book = crate::books::catalog::Catalog::load_async(&fixture.state)
        .await
        .find(library_index, "Author/Old Name.epub")
        .cloned()
        .expect("book");
    assert_eq!(book.title, "Manual Title");
    assert_eq!(book.author.as_deref(), Some("Manual Author"));
    let book_id = book.id.clone();
    assert!(hashed_sidecar.is_dir());

    let response = send_json(
        &fixture.app,
        "/web/book-progress",
        serde_json::json!({
            "item_id": book_id,
            "chapter": 1,
            "offset": 0.5
        }),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let new_path = books_dir.join("Author/New Name.epub");
    std::fs::rename(&old_path, &new_path).unwrap();
    crate::books::catalog::clear_cache();
    let renamed = crate::books::catalog::Catalog::load_async(&fixture.state)
        .await
        .find_id(&book_id)
        .cloned()
        .expect("content identity survives the rename");
    assert_eq!(renamed.rel_path, "Author/New Name.epub");
    assert_eq!(renamed.title, "Manual Title");
    assert_eq!(renamed.author.as_deref(), Some("Manual Author"));
    assert!(hashed_sidecar.is_dir());

    // The reader is client-rendered; the saved locator comes from the reader
    // metadata JSON, still addressed by the (unchanged) book id.
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/read?id={book_id}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 200_000).await.unwrap()).unwrap();
    assert!((payload["locator"]["offset"].as_f64().unwrap() - 0.5).abs() < 0.0001);
}

#[tokio::test]
async fn book_progress_and_bookmarks_are_scoped_per_user() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = book_grid_fixture("scoped-progress");
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog
        .find(0, "Author One/Book One.epub")
        .cloned()
        .expect("scoped-progress book");
    let key = book.key.clone();
    crate::books::progress::save_progress(
        &fixture.state, &book, "admin", 1, 120, 0.4, 0.7, None,
    )
    .unwrap();
    crate::books::progress::save_progress(
        &fixture.state, &book, "guest", 0, 0, 0.0, 0.0, None,
    )
    .unwrap();
    let admin = crate::books::progress::get_progress(&fixture.state, "admin", &key).unwrap();
    let guest = crate::books::progress::get_progress(&fixture.state, "guest", &key).unwrap();
    assert_eq!(admin.chapter, 1);
    assert_eq!(admin.char_offset, 120);
    assert!((admin.offset - 0.4).abs() < 0.0001);
    assert_eq!(guest.chapter, 0);
    assert_eq!(guest.offset, 0.0);

    let id = crate::books::progress::add_bookmark(
        &fixture.state,
        &book,
        "admin",
        1,
        220,
        0.5,
        "Admin bookmark",
    )
    .unwrap();
    let again =
        crate::books::progress::add_bookmark(&fixture.state, &book, "admin", 1, 220, 0.5, "Dup")
            .unwrap();
    assert_eq!(again, id, "a second bookmark at the same locator must collapse");
    assert_eq!(
        crate::books::progress::bookmarks(&fixture.state, &book, "guest").len(),
        0
    );
    assert_eq!(
        crate::books::progress::bookmarks(&fixture.state, &book, "admin").len(),
        1
    );
    crate::books::progress::delete_bookmark(&fixture.state, &book, "guest", &id).unwrap();
    assert_eq!(
        crate::books::progress::bookmarks(&fixture.state, &book, "admin").len(),
        1
    );
}

#[tokio::test]
async fn legacy_bookmark_rows_migrate_into_the_sidecar_record() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = book_grid_fixture("legacy-bookmarks");
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog
        .find(0, "Author One/Book One.epub")
        .cloned()
        .expect("legacy-bookmarks book");

    // Simulate a pre-migration database: the retired table with one row.
    {
        let db = fixture.state.db.lock().unwrap();
        db.execute_batch(
            "CREATE TABLE book_bookmarks (
                id TEXT PRIMARY KEY,
                user_id TEXT NOT NULL,
                book_key TEXT NOT NULL,
                chapter INTEGER NOT NULL,
                char_offset INTEGER NOT NULL DEFAULT 0,
                offset_ratio REAL NOT NULL,
                label TEXT NOT NULL DEFAULT '',
                created_at INTEGER NOT NULL,
                UNIQUE (user_id, book_key, chapter, offset_ratio)
            );",
        )
        .unwrap();
        db.execute(
            "INSERT INTO book_bookmarks (id, user_id, book_key, chapter, char_offset, offset_ratio, label, created_at)
             VALUES ('bm1', 'admin', ?1, 2, 30, 0.6, 'Legacy mark', 99)",
            [book.key.as_str()],
        )
        .unwrap();
    }

    // The first access migrates the row into the sidecar record.
    let found = crate::books::progress::bookmarks(&fixture.state, &book, "admin");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, "bm1");
    assert_eq!(found[0].chapter, 2);
    let record = read_book_record(&book_record_path(&fixture, &book)).expect("record missing");
    assert_eq!(record["bookmarks"]["admin"][0]["id"], "bm1");

    // The startup migration retires the table; reads keep working from the
    // sidecar afterwards.
    crate::books::progress::migrate_legacy_bookmarks(&fixture.state).await;
    let table_gone: bool = {
        let db = fixture.state.db.lock().unwrap();
        db.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'book_bookmarks')",
            [],
            |row| row.get(0),
        )
        .unwrap()
    };
    assert!(!table_gone, "the legacy bookmark table must be dropped");
    assert_eq!(
        crate::books::progress::bookmarks(&fixture.state, &book, "admin").len(),
        1
    );
}

#[tokio::test]
async fn book_progress_backfills_sidecars_from_the_index_on_build() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = book_grid_fixture("progress-backfill");
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog
        .find(0, "Author One/Book One.epub")
        .cloned()
        .expect("backfill book");
    // An upgrade left an index row without its sidecar.
    {
        let db = fixture.state.db.lock().unwrap();
        db.execute(
            "INSERT INTO watch_progress
                (user_id, media_key, position_ms, duration_ms, watched, hidden_from_continue,
                 updated_at, chapter, char_offset, offset_ratio, percent)
             VALUES ('admin', ?1, 0, NULL, 0, 0, 4242, 3, 77, 0.5, 0.6)",
            [book.key.as_str()],
        )
        .unwrap();
    }
    // The next build backfills the durable sidecar from the index row
    // (@rules.harbinger.media_progress_portable).
    crate::books::catalog::clear_cache();
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog
        .find(0, "Author One/Book One.epub")
        .cloned()
        .expect("backfill book");
    let dir = crate::books::metadata::sidecar_dir(&fixture.state, &book);
    let progress: serde_json::Value = serde_json::from_slice(
        &std::fs::read(dir.join("progress.json")).expect("progress.json backfill missing"),
    )
    .unwrap();
    assert_eq!(progress["admin"]["chapter"], 3);
    assert_eq!(progress["admin"]["char_offset"], 77);
    assert_eq!(progress["admin"]["updated_at"], 4242);
    // The backfill never clobbers the index: the row is still authoritative
    // until a newer save lands.
    let saved = crate::books::progress::get_progress(&fixture.state, "admin", &book.key)
        .expect("index row survived the backfill");
    assert_eq!(saved.chapter, 3);
}

#[tokio::test]
async fn book_progress_seeds_the_index_from_copied_sidecars() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = book_grid_fixture("progress-seeding");
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog
        .find(0, "Author One/Book One.epub")
        .cloned()
        .expect("seeding book");
    // A fresh host: empty index, but the copied directory carries the
    // progress.json sidecar.
    {
        let db = fixture.state.db.lock().unwrap();
        db.execute("DELETE FROM watch_progress", []).unwrap();
    }
    let dir = crate::books::metadata::sidecar_dir(&fixture.state, &book);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("progress.json"),
        serde_json::to_vec(&serde_json::json!({
            "admin": {
                "position_ms": 0,
                "watched": false,
                "hidden_from_continue": false,
                "updated_at": 777,
                "chapter": 5,
                "char_offset": 90,
                "offset_ratio": 0.4,
                "percent": 0.55
            }
        }))
        .unwrap(),
    )
    .unwrap();
    // The next build seeds the index from the sidecar, so the shelf and the
    // reader restore the position without any fetch.
    crate::books::catalog::clear_cache();
    let _catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let row = crate::books::progress::get_progress(&fixture.state, "admin", &book.key)
        .expect("index row not seeded from the sidecar");
    assert_eq!(row.chapter, 5);
    assert_eq!(row.char_offset, 90);
    assert!((row.offset - 0.4).abs() < 0.0001);
}

#[tokio::test]
async fn saved_bilingual_sidecar_is_listed_once_and_its_stream_loads() {
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let saved =
        super::configured_bilingual_subtitle_path(&fixture.state, &media, "en", "vi", "srt");
    std::fs::create_dir_all(saved.parent().unwrap()).unwrap();
    std::fs::write(
        &saved,
        "1\n00:00:01,000 --> 00:00:02,000\nHello\nXin chào\n",
    )
    .unwrap();

    let payload = watch_json(&fixture.app, &demo_nav()).await;
    let tracks = payload["player"]["subtitleTracks"].as_array().unwrap();
    assert_eq!(
        tracks
            .iter()
            .filter(|track| track["label"] == "Bilingual: English + Vietnamese")
            .count(),
        1
    );
    assert!(!tracks
        .iter()
        .any(|track| track["label"] == "External: English + Vietnamese"));
    assert!(tracks
        .iter()
        .any(|track| track["label"]
            .as_str()
            .is_some_and(|label| label.starts_with("External: English"))));
    let bilingual = subtitle_track_label(&payload, "Bilingual: English + Vietnamese")
        .expect("bilingual track");
    let src = bilingual["url"].as_str().unwrap();
    assert!(src.contains("bilingual=true"), "src: {src}");
    let stream = send(&fixture.app, Method::GET, src, Body::empty()).await;
    let status = stream.status();
    let body = body_string(stream).await;
    assert_eq!(status, StatusCode::OK, "body: {body}");
    assert!(body.contains("Xin chào"));
}

#[tokio::test]
async fn watch_page_uses_shared_compact_layout_and_topbar_controls() {
    let fixture = fixture();
    // The shell owns the topbar chrome; the watch view module owns the
    // player markup and the shared client dialogs render the Fix Match and
    // media-information dialogs for every surface.
    let shell = body_string(send(&fixture.app, Method::GET, "/", Body::empty()).await).await;
    assert!(shell.contains("class=\"global-topbar\""));
    assert!(shell.contains("id=\"mobile-menu-btn\""));
    assert!(shell.contains("class=\"brand-link\""));
    assert!(shell.contains("id=\"global-media-search\""));
    assert!(shell.contains("id=\"btn-topbar-theater\""));
    assert!(shell.contains("class=\"sidebar-version-compact\""));

    let watch_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/watch.js", Body::empty()).await,
    )
    .await;
    assert!(watch_js.contains("watch-grid"));
    assert!(watch_js.contains("primary-column"));
    assert!(watch_js.contains("secondary-rail"));
    assert!(watch_js.contains("id=\"player-card\""));
    // The stage overlay (play/pause + "Harbinger Stream" + view-mode badges)
    // was removed because it sat over the video; the player and its controls
    // remain.
    assert!(!shell.contains("id=\"stage-mode-badge\""));
    assert!(!shell.contains("stage-overlay"));
    assert!(!shell.contains("Harbinger Stream"));
    assert!(!watch_js.contains("id=\"stage-mode-badge\""));
    assert!(!watch_js.contains("stage-overlay"));
    assert!(watch_js.contains("id=\"seek-bar\""));
    assert!(watch_js.contains("id=\"time-readout\""));
    assert!(watch_js.contains("data-player-control=\"play-pause\""));
    assert!(watch_js.contains("id=\"play-btn-icon\""));
    assert!(watch_js.contains("const PLAY_SVG"));
    assert!(watch_js.contains("const PAUSE_SVG"));
    assert!(watch_js.contains("playButtonIcon.innerHTML = playing ? PAUSE_SVG : PLAY_SVG"));
    assert!(!watch_js.contains("play-btn-text"));
    assert!(watch_js.contains("id=\"btn-player-theater\""));
    assert!(watch_js.contains("id=\"btn-fullscreen\""));
    // Player controls are overlaid on the video bottom and detailed
    // audio/subtitle/generation controls live behind CC and Settings dialogs.
    assert!(watch_js.contains("id=\"player-controls\""));
    assert!(watch_js.contains("id=\"btn-player-cc\""));
    assert!(watch_js.contains("id=\"btn-player-settings\""));
    assert!(watch_js.contains("id=\"player-cc-dialog\""));
    assert!(watch_js.contains("id=\"player-settings-dialog\""));
    assert!(watch_js.contains("controls-hidden"));
    assert!(watch_js.contains("class=\"player-stage controls-hidden\""));
    assert!(!watch_js.contains("PLAYER_CONTROLS_HIDE_MS"));
    assert!(watch_js.contains("pointermove"));
    assert!(watch_js.contains("pointerenter"));
    assert!(watch_js.contains("pointerleave"));
    assert!(watch_js.contains("focusin"));
    assert!(!watch_js.contains("controlsFocused"));
    assert!(watch_js.contains("aria-label=\"Close subtitle settings\" title=\"Close\""));
    assert!(watch_js.contains("aria-label=\"Close player settings\" title=\"Close\""));
    assert!(watch_js.contains("id=\"subtitle-switcher\""));
    assert!(watch_js.contains("id=\"audio-switcher\""));
    assert!(watch_js.contains("id=\"player-cc-dialog-close\""));
    assert!(watch_js.contains("id=\"player-settings-dialog-close\""));
    assert!(watch_js.find("id=\"player-controls\"") > watch_js.find("id=\"player-stage\""));
    assert!(watch_js.find("id=\"player-cc-dialog\"") > watch_js.find("id=\"player-stage\""));
    // The watch-page info button uses the shared info icon (no text pill).
    assert!(watch_js.contains("action-chip-btn icon-only"));
    assert!(watch_js.contains("${infoIconSvg(16)}"));
    assert!(!watch_js.contains("<span>Stream Info</span>"));
    assert!(watch_js.contains("id=\"btn-fix-match\""));
    assert!(watch_js.contains("data-fix-match"));
    assert!(watch_js.contains("data-library=\"${esc(String(fixMatch.library"));
    assert!(watch_js.contains("id=\"movie-info-strip\""));
    assert!(watch_js.contains("id=\"movie-title\""));
    assert!(watch_js.contains("id=\"movie-synopsis\""));
    assert!(watch_js.contains("id=\"rail-poster-summary\""));
    let cards_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/cards.js", Body::empty()).await,
    )
    .await;
    assert!(cards_js.contains("\"tv-fix-match-dialog\""));
    assert!(cards_js.contains("\"media-info-dialog\""));
    assert!(cards_js.contains("\"media-info-chapters\""));
    assert!(cards_js.contains("aria-label=\"Close media information\""));
    assert!(cards_js.contains("event.target === mediaInfoDialog"));
    assert!(!cards_js.contains("id=\"match-drawer\""));
    assert!(!cards_js.contains("Applying match…"));
    let app_js = body_string(
        send(&fixture.app, Method::GET, "/web/app.js", Body::empty()).await,
    )
    .await;
    assert!(app_js.contains("window.__mplexToggleTheater"));
    assert!(app_js.contains("mplex-not-found"));
    assert!(app_js.contains("isTyping(event.target) || event.metaKey || event.ctrlKey || event.altKey"));
    let styles = body_string(
        send(&fixture.app, Method::GET, "/web/styles.css", Body::empty()).await,
    )
    .await;
    assert!(styles.contains(".app-shell.theater-mode .secondary-rail { order: 4; }"));
    assert!(styles.contains(".player-controls { position: absolute;"));
    assert!(styles.contains(".player-play-toggle { width: 34px; padding: 0; border-radius: 999px; }"));
    assert!(styles.contains(".player-stage.controls-hidden .player-controls, .player-stage.controls-hidden .skip-controls { opacity: 0; pointer-events: none; }"));
    assert!(styles.contains(".player-panel-dialog { position: fixed;"));
    assert!(styles.contains(".player-panel-close { position: absolute; top: .65rem; right: .65rem;"));
    assert!(styles.contains(".action-chip-btn.icon-only {"));
}

#[tokio::test]
async fn watch_page_synopsis_marks_expandable_bulk_text() {
    let fixture = fixture();
    let watch_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/watch.js", Body::empty()).await,
    )
    .await;
    // Long bulk text is expanded/collapsed by the shared expandable-text
    // component (web/app.js). The synopsis carries data-expandable; app.js
    // truncates it and inserts the toggle, styled by the shell CSS.
    assert!(watch_js
        .contains("id=\"movie-synopsis\" class=\"compact-synopsis\" data-expandable"));
    let styles = send(&fixture.app, Method::GET, "/web/styles.css", Body::empty()).await;
    assert_eq!(styles.status(), StatusCode::OK);
    let styles = body_string(styles).await;
    assert!(styles.contains(".read-more-btn"));
    // One rule, in the shell CSS: the view carries no second copy of the
    // toggle-button style.
    assert!(!watch_js.contains(".read-more-btn {"));
}

#[tokio::test]
async fn tv_watch_page_populates_detail_chips_from_episode_technical_info() {
    let fixture = tv_fixture();
    // The episode record carries the file-scoped probe data.
    let root = fixture.root.join("media");
    let episode_path = root.join("Example Show/Season 01/Example.Show.S01E01.Pilot.mkv");
    let media = super::media_snapshot(&fixture.state)
        .iter()
        .find(|media| media.path == episode_path)
        .unwrap()
        .clone();
    let (section, _library) = super::media_library(&fixture.state, &media)
        .expect("fixture media belongs to a library");
    let record = super::metadata_records::EpisodeRecord {
        version: super::metadata_records::RECORD_VERSION,
        show_id: super::metadata_records::show_id_for(
            section,
            std::path::Path::new("Example Show"),
        ),
        season: 1,
        number: 1,
        overrides: None,
        technical: Some(serde_json::json!({
            "media": {
                "track": [
                    {"@type": "General", "Duration": "2520"},
                    {"@type": "Video", "Format": "HEVC", "Width": "1920", "Height": "1080"},
                    {"@type": "Audio", "Format": "AAC", "CodecID": "A_AAC", "Channels": "2", "Language": "en"}
                ]
            }
        })),
    };
    super::metadata_records::write_episode_record(&fixture.state, section, &root, &media, &record)
        .unwrap();

    let nav_id = crate::media_store::short_id(&media.id);
    let payload = watch_json(&fixture.app, &nav_id).await;
    let watch = &payload["watch"];
    assert_eq!(watch["runtime"], "42m");
    assert_eq!(watch["mediaId"], nav_id);
    assert_ne!(watch["mediaId"], media.id.as_str());
    assert_eq!(watch["resolution"], "1080p");
    assert_eq!(watch["codec"], "H.265 • AAC Stereo");
    assert_eq!(watch["title"], "Pilot");
    assert_eq!(watch["episode"], "EP: S01E01");
    assert_eq!(payload["item"]["mediaId"], nav_id);
}

#[tokio::test]
async fn tv_episode_title_falls_back_to_series_and_episode() {
    let fixture = tv_fixture();
    let relative = "Example Show/Season 01/Example.Show.S01E02.1080p.mkv";
    let path = fixture.root.join("media").join(relative);
    std::fs::write(&path, b"0123456789abcdef").unwrap();
    {
        let mut media = fixture.state.media.write().unwrap();
        let mut items = media.as_ref().clone();
        items.push(Media {
            id: "tv-9".to_owned(),
            title: "1080p".to_owned(),
            path,
            size: 16,
            container: "mkv".to_owned(),
            mime: "video/x-matroska".to_owned(),
            metadata_revision: 0,
            modified_at: 0,
        });
        *media = Arc::new(items);
    }
    let payload = watch_json(&fixture.app, &crate::media_store::short_id("tv-9")).await;
    assert_eq!(payload["watch"]["title"], "Example Show S01E02");
}

#[tokio::test]
async fn book_overview_renders_from_the_id_link() {
    // The book catalog cache is one process-wide slot: hold the lock so a
    // parallel book test's fixture cannot replace this entry mid-test.
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let books_dir = fixture.root.join("books");
    let book_path = books_dir.join("Author/Overview.epub");
    std::fs::create_dir_all(book_path.parent().unwrap()).unwrap();
    write_test_epub_named(&book_path, "Overview Title", "Test Author");
    add_books_library(&fixture, "Ebooks", &books_dir);
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog
        .books
        .iter()
        .find(|book| book.title == "Overview Title")
        .expect("book catalog entry");
    // The overview no longer renders server-side; the client renders it from
    // the books JSON API.
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/?id={}&view=overview", book.id),
        Body::empty(),
    )
    .await;
    // The server no longer renders the overview for that URL shape.
    assert!(!body_string(response).await.contains("Overview Title"));
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/books/auto/{}", book.id),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    assert_eq!(payload["title"], "Overview Title");
}

#[tokio::test]
async fn library_cards_keep_the_cover_menu_above_the_sidebar() {
    let fixture = fixture();
    let response = send(&fixture.app, Method::GET, "/web/styles.css", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_string(response).await;
    assert!(body.contains(
        ".media-card-menu { position: absolute; right: 0; bottom: 0; z-index: 4; }"
    ));
    assert!(body.contains(
        ".media-card-menu-items { position: absolute; right: 0; bottom: calc(100% + .35rem); z-index: 5;"
    ));
}

#[tokio::test]
async fn tv_season_view_uses_show_cover_when_season_cover_is_missing() {
    let fixture = tv_fixture();
    let cover = fixture.root.join("media/Example Show/.hbgr/cover.jpg");
    std::fs::create_dir_all(cover.parent().unwrap()).unwrap();
    std::fs::write(&cover, b"cover").unwrap();
    let show_id = super::metadata_records::show_id_for(1, std::path::Path::new("Example Show"));
    let (status, payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/show?id={show_id}&view=season&season=1"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // The show hero cover is emitted even when the season cover is missing
    // (the client falls back to the placeholder on 404).
    let cover = payload["show"]["cover"].as_str().unwrap();
    assert!(cover.contains(&format!(
        "/api/artwork/media/{}/cover",
        crate::media_store::short_id("tv-0")
    )));
    assert!(cover.contains("group=1"));
    assert!(cover.contains("full=1"));
}

#[tokio::test]
async fn tv_season_view_does_not_list_subfolders() {
    let fixture = tv_fixture();
    std::fs::create_dir_all(fixture.root.join("media/Example Show/Season 01/Subs")).unwrap();
    let response = send(
        &fixture.app,
        Method::GET,
        "/?library=0&path=Example%20Show%2FSeason%2001",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = String::from_utf8(
        to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(!body.contains("class=\"folder-card\""));
    assert!(!body.contains("Subs"));
}

#[tokio::test]
async fn season_id_link_opens_the_season_view() {
    let fixture = tv_fixture();
    let id = crate::media_store::short_id("tv-0");
    let (status, payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/show?id={id}&view=season&season=1"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["show"]["title"], "Example Show");
    let season = payload["seasons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|season| season["number"] == 1)
        .expect("season 1 in the show JSON");
    assert_eq!(season["title"], "Season 1");
    let titles: Vec<&str> = season["episodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|episode| episode["title"].as_str())
        .collect();
    assert!(titles.contains(&"Pilot"), "{titles:?}");
    assert!(titles.contains(&"Next"), "{titles:?}");
}

#[tokio::test]
async fn season_view_renders_only_one_breadcrumb_trail() {
    let fixture = tv_fixture();
    let show_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/show.js", Body::empty()).await,
    )
    .await;
    assert_eq!(show_js.matches("id=\"show-breadcrumb\"").count(), 1);
    let id = crate::media_store::short_id("tv-0");
    let (status, payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/show?id={id}&view=season&season=1"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["view"], "show");
}

#[tokio::test]
async fn home_hides_disabled_libraries() {
    let fixture = fixture();
    {
        let mut config = fixture.config.lock().unwrap();
        let mut disabled = config.libraries[0].clone();
        disabled.name = "Hidden Library".to_owned();
        disabled.enabled = false;
        config.libraries.push(disabled);
    }
    let response = send(&fixture.app, Method::GET, "/api/web/home", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let names: Vec<String> = payload["libraries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|library| library["name"].to_string())
        .collect();
    assert!(names.iter().any(|name| name.contains("Movies")));
    assert!(!names.iter().any(|name| name.contains("Hidden Library")));
}

#[tokio::test]
async fn missing_media_id_answers_not_found() {
    let fixture = fixture();
    // The UI URL serves the shell; the client's view endpoints answer 404 and
    // the client router surfaces the not-found view.
    let response = send(&fixture.app, Method::GET, "/?id=ZZZZZZZ", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let shell = body_string(response).await;
    assert!(shell.contains("id=\"app\""));
    let api = send(
        &fixture.app,
        Method::GET,
        "/api/web/watch?id=ZZZZZZZ",
        Body::empty(),
    )
    .await;
    assert_eq!(api.status(), StatusCode::NOT_FOUND);
    let api = send(
        &fixture.app,
        Method::GET,
        "/api/web/library?id=ZZZZZZZ",
        Body::empty(),
    )
    .await;
    assert_eq!(api.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn movie_id_link_opens_the_watch_page() {
    let fixture = fixture();
    let id = crate::media_store::short_id("1-1");
    let payload = watch_json(&fixture.app, &id).await;
    assert_eq!(payload["watch"]["title"], "Demo");
    assert_eq!(payload["watch"]["mediaId"], id);
    assert_eq!(payload["player"]["streamUrl"], format!("/web/stream?id={id}"));
    let watch_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/watch.js", Body::empty()).await,
    )
    .await;
    assert!(watch_js.contains("id=\"movie-title\""));
    assert!(watch_js.contains("id=\"player-card\""));
}

#[tokio::test]
async fn movie_file_path_without_play_opens_the_watch_page() {
    let fixture = fixture();
    // MID-only addressing: the legacy path URL serves the shell (the client
    // router renders the library/not-found view from the URL), and the watch
    // view itself is addressed by `?id=<mid>`.
    let response = send(
        &fixture.app,
        Method::GET,
        "/?library=0&path=Demo.mkv",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_string(response).await;
    assert!(body.contains("id=\"app\""));
    assert!(!body.contains("<div class=\"watch-grid\">"));
    let watch_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/watch.js", Body::empty()).await,
    )
    .await;
    assert!(watch_js.contains("id=\"player-card\""));
    assert!(watch_js.contains("id=\"movie-title\""));
    let payload = watch_json(&fixture.app, &crate::media_store::short_id("1-1")).await;
    assert_eq!(payload["watch"]["kind"], "movie");
}

#[tokio::test]
async fn watch_page_populates_detail_chips_and_track_lists() {
    let fixture = fixture();
    std::fs::write(
        fixture.root.join("media/.hbgr/data.json"),
        serde_json::json!({
            "metadata_json": {
                "title": "Demo Movie",
                "release_date": "2024-05-01",
                "vote_average": 8.2,
                "genres": [{"name": "Action"}, {"name": "Adventure"}]
            },
            "technical": {
                "media": {
                    "track": [
                        {"@type": "General", "Duration": "3661"},
                        {"@type": "Video", "Format": "AVC", "Width": "1920", "Height": "1080"},
                        {"@type": "Audio", "Format": "AAC", "CodecID": "A_AAC", "Channels": "6", "Language": "en", "Default": "Yes"},
                        {"@type": "Audio", "Format": "AAC", "CodecID": "A_AAC", "Channels": "6", "Language": "ja"},
                        {"@type": "Text", "Format": "UTF-8", "CodecID": "S_TEXT/UTF8", "Language": "en"},
                        {"@type": "Text", "Format": "UTF-8", "CodecID": "S_TEXT/UTF8", "Language": "vi"}
                    ]
                }
            }
        })
        .to_string(),
    )
    .unwrap();

    let payload = watch_json(&fixture.app, &demo_nav()).await;
    let watch = &payload["watch"];
    assert_eq!(watch["title"], "Demo Movie");
    assert_eq!(watch["year"], "2024");
    assert_eq!(watch["rating"], "8.2");
    assert_eq!(watch["runtime"], "1h 1m");
    assert_eq!(watch["resolution"], "1080p");
    assert_eq!(watch["codec"], "H.264 • AAC 5.1");
    assert_eq!(watch["audio"], "EN/JP AAC 5.1");
    assert_eq!(watch["subtitles"], "EN,VI,VI+EN");
    assert_eq!(watch["subtitlesFull"], "EN,VI,VI+EN");
    assert_eq!(payload["rail"]["heading"], "Related Movies");
    assert!(payload["rail"]["items"].as_array().unwrap().is_empty());
    assert_eq!(
        payload["rail"]["empty"],
        "No other movies in this library yet."
    );
}

#[tokio::test]
async fn movie_watch_page_lists_related_movies() {
    let fixture = fixture();
    let other_path = fixture.root.join("media/Other.mkv");
    std::fs::write(&other_path, b"0123456789abcdef").unwrap();
    {
        let mut media = fixture.state.media.write().unwrap();
        let mut items = media.as_ref().clone();
        items.push(Media {
            id: "1-2".to_owned(),
            title: "Other Movie".to_owned(),
            path: other_path,
            size: 16,
            container: "mkv".to_owned(),
            mime: "video/x-matroska".to_owned(),
            metadata_revision: 0,
            modified_at: 0,
        });
        *media = Arc::new(items);
    }

    let payload = watch_json(&fixture.app, &demo_nav()).await;
    let rail = &payload["rail"];
    assert_eq!(rail["count"], 1);
    let items = rail["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    let other_id = crate::media_store::short_id("1-2");
    assert_eq!(items[0]["id"], other_id);
    assert_eq!(items[0]["title"], "Other Movie");
    assert_eq!(items[0]["href"], format!("/?id={other_id}"));
    assert!(!items[0]["href"].as_str().unwrap().contains("path="));
    assert!(!items[0]["href"].as_str().unwrap().contains("play="));
}

#[tokio::test]
async fn tv_watch_page_lists_the_four_next_episodes_in_order() {
    let fixture = tv_fixture();
    {
        let mut media = fixture.state.media.write().unwrap();
        let mut items = media.as_ref().clone();
        for (index, episode) in [(2, "03"), (3, "04"), (4, "05"), (5, "06")] {
            let relative = format!("Example Show/Season 01/Example.Show.S01E{episode}.Episode.mkv");
            let path = fixture.root.join("media").join(&relative);
            std::fs::write(&path, b"0123456789abcdef").unwrap();
            items.push(Media {
                id: format!("tv-{index}"),
                title: format!("Episode {episode}"),
                path,
                size: 16,
                container: "mkv".to_owned(),
                mime: "video/x-matroska".to_owned(),
                metadata_revision: 0,
                modified_at: 0,
            });
        }
        *media = Arc::new(items);
    }

    let payload = watch_json(&fixture.app, &crate::media_store::short_id("tv-0")).await;
    let rail = &payload["rail"];
    assert_eq!(rail["heading"], "Up Next");
    assert_eq!(rail["count"], 4);
    let items = rail["items"].as_array().unwrap();
    let ids: Vec<&str> = items.iter().filter_map(|item| item["id"].as_str()).collect();
    let expected: Vec<String> = ["tv-1", "tv-2", "tv-3", "tv-4"]
        .iter()
        .map(|id| crate::media_store::short_id(id))
        .collect();
    assert_eq!(ids, expected);
    let subs: Vec<&str> = items.iter().filter_map(|item| item["sub"].as_str()).collect();
    assert_eq!(subs, vec!["S01E02", "S01E03", "S01E04", "S01E05"]);
}

#[tokio::test]
async fn web_listener_serves_the_spa_shell_for_ui_routes() {
    let fixture = fixture();
    let app = build_web_listener_app(fixture.state.clone());
    for uri in ["/", "/settings", "/settings?tab=logs"] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(uri)
                    .header(header::COOKIE, "harbinger_session=unit-test-session")
                    .header(header::ACCEPT, "text/html,application/xhtml+xml")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
        let body = String::from_utf8(
            to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        assert!(body.contains(r#"<main id="app""#), "{uri} did not render the app shell");
        assert!(body.contains(r#"src="/web/app.js""#), "{uri} did not load the client router");
        assert!(body.contains(r#"id="sidebar-version""#), "{uri} lost the sidebar");
        assert!(!body.contains(r#"id="settings-page-header""#), "{uri} embedded the settings view");
    }
}

#[tokio::test]
async fn web_listener_serves_shell_for_spa_views_and_unwrapped_html_views() {
    let fixture = fixture();
    let app = build_web_listener_app(fixture.state.clone());
    // Every UI URL serves the one static shell, independent of Accept or any
    // view header; the client router reads the URL and renders the view from
    // /api/web/* JSON.
    for uri in ["/", "/settings", "/?id=abc1234", "/?library=0"] {
        for accept in ["text/html", "application/json", "*/*"] {
            let response = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(uri)
                        .header(header::COOKIE, "harbinger_session=unit-test-session")
                        .header(header::ACCEPT, accept)
                        .header("X-Harbinger-View", "1")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK, "{uri} accept={accept}");
            let body = String::from_utf8(
                to_bytes(response.into_body(), usize::MAX)
                    .await
                    .unwrap()
                    .to_vec(),
            )
            .unwrap();
            assert!(
                body.contains(r#"<main id="app""#),
                "{uri} should return the SPA shell"
            );
            assert!(
                body.contains(r#"src="/web/app.js""#),
                "{uri} should load the SPA app"
            );
        }
    }

    // No server-rendered view pages remain: the dead folder browser is gone
    // and an unknown /api/web route answers 404, never the shell.
    let browse = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/settings/browse")
                .header(header::COOKIE, "harbinger_session=unit-test-session")
                .header(header::ACCEPT, "text/html")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(browse.status(), StatusCode::NOT_FOUND);
    let unknown = app
        .oneshot(
            Request::builder()
                .uri("/api/web/does-not-exist")
                .header(header::COOKIE, "harbinger_session=unit-test-session")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(unknown.status(), StatusCode::NOT_FOUND);
    let unknown_body = String::from_utf8(
        to_bytes(unknown.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(
        !unknown_body.contains(r#"<main id="app""#),
        "an unknown API route must not return the shell"
    );
}

#[tokio::test]
async fn web_shell_api_reports_libraries_and_build_identity() {
    let fixture = fixture();
    let app = build_web_listener_app(fixture.state.clone());
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/web/shell")
                .header(header::COOKIE, "harbinger_session=unit-test-session")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(payload["version"], env!("CARGO_PKG_VERSION"));
    assert!(payload["commit"].is_string());
    assert_eq!(payload["libraries"][0]["name"], "Movies");
    assert_eq!(payload["libraries"][0]["kind"], "movie");
    assert_eq!(payload["libraries"][0]["href"], "/?library=0");
    assert_eq!(payload["user"]["id"], "admin");
}

#[tokio::test]
async fn web_app_router_is_served_as_javascript() {
    let fixture = fixture();
    let app = build_web_listener_app(fixture.state.clone());
    let response = app
        .oneshot(
            Request::builder()
                .uri("/web/app.js")
                .header(header::COOKIE, "harbinger_session=unit-test-session")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(response.headers()[header::CONTENT_TYPE]
        .to_str()
        .unwrap()
        .starts_with("text/javascript"));
    let body = String::from_utf8(
        to_bytes(response.into_body(), 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(body.contains("__harbingerSpaBooted"));
    assert!(body.contains("history.pushState"));
    assert!(body.contains("popstate"));
    assert!(!body.contains("window.location.reload"));
}

#[tokio::test]
async fn web_app_router_clears_reader_body_lock_on_navigation() {
    // Regression: the reader page arrives through the in-page HTML swap with
    // <body class="reader-body"> (stylesheet: overflow hidden, paginated
    // reader). Leaving the reader through a client-rendered view used to keep
    // that class — and the collected reader stylesheet — on the document, so
    // the whole app stopped scrolling after reading a book. updateChrome runs
    // on every navigation path and must re-sync `reader-body` with the
    // reader page state, and the not-found render must clear it too.
    let fixture = fixture();
    let response = send(&fixture.app, Method::GET, "/web/app.js", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_string(response).await;
    assert!(
        body.contains(r#"document.body.classList.toggle("reader-body", readerMode);"#),
        "updateChrome must toggle reader-body so leaving the reader restores scrolling"
    );
    assert!(
        body.contains(r#"document.body.classList.remove("reader-mode", "reader-body");"#),
        "the not-found render must clear the reader body state"
    );
}

#[tokio::test]
async fn web_app_router_skips_reinjecting_the_legacy_shell_stylesheet() {
    // Regression: the in-page HTML swap used to graft the server page's
    // second copy of the shell CSS onto the document, which let the stale
    // copy override web/styles.css (the right-pointing settings chevron
    // rotated -90deg while collapsed). The fallback machinery is gone
    // entirely: app.js has no HTML import path and styles.css owns the shell.
    let fixture = fixture();
    let response = send(&fixture.app, Method::GET, "/web/app.js", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_string(response).await;
    for needle in [
        "X-Harbinger-View",
        "data-shell-style",
        "data-spa-view-style",
        "applyPage",
        "collectStyles",
        "collectScripts",
        "executeInlineScript",
        "fallbackHtml",
    ] {
        assert!(
            !body.contains(needle),
            "the fallback machinery is back: {needle}"
        );
    }
    let css = body_string(
        send(&fixture.app, Method::GET, "/web/styles.css", Body::empty()).await,
    )
    .await;
    assert!(css.contains(
        ".sidebar-settings-group[open] > summary .sidebar-chevron { transform: rotate(90deg); }"
    ));
    assert!(!css.contains("rotate(-90deg)"));
}

// ---------------------------------------------------------------------------
// /api/web/* JSON data layer (client-side SPA)
// ---------------------------------------------------------------------------

async fn web_json_response(
    app: &Router,
    uri: &str,
) -> (StatusCode, serde_json::Value) {
    let response = send(app, Method::GET, uri, Body::empty()).await;
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let payload: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    (status, payload)
}

/// `web_json_response` with the client's retry for the audiobook detail
/// endpoint's warming answer. The catalog cache is one process-wide slot: a
/// parallel test's fixture can replace its entry mid-test, and the endpoint
/// answers `{"preparing": true}` (HTTP 200) for a cold key while a background
/// build runs (@rules.harbinger.interactive_priority). The client retries a
/// warming answer, so the test retries the same way instead of treating
/// "warming" as a failure.
async fn web_audiobook_json(app: &Router, uri: &str) -> (StatusCode, serde_json::Value) {
    for _ in 0..100 {
        let response = send(app, Method::GET, uri, Body::empty()).await;
        let status = response.status();
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        if status != StatusCode::OK {
            // 404 and friends carry no JSON body.
            return (status, serde_json::Value::Null);
        }
        let payload: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        if payload.get("preparing").is_none() {
            return (status, payload);
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    web_json_response(app, uri).await
}

#[tokio::test]
async fn web_home_api_reports_libraries_and_shelves() {
    let fixture = fixture();
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let (status, payload) = web_json_response(&fixture.app, "/api/web/home").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["libraries"].as_array().unwrap().len(), 1);
    assert_eq!(payload["libraries"][0]["name"], "Movies");
    assert_eq!(payload["libraries"][0]["kind"], "movie");
    assert_eq!(payload["libraries"][0]["href"], "/?library=0");
    assert!(payload["libraries"][0]["artwork"].is_object());
    let recent = payload["recentlyAdded"].as_array().unwrap();
    assert_eq!(recent.len(), 1, "fixture media missing from recently added: {payload}");
    assert_eq!(recent[0]["title"], "Demo");
    assert!(recent[0]["href"]
        .as_str()
        .unwrap()
        .starts_with("/?id="));
    assert!(recent[0]["cover"]
        .as_str()
        .unwrap()
        .contains("/api/artwork/"));
    assert!(recent[0]["progress"].is_number());
    assert!(recent[0]["actions"]["info"].is_boolean());
    assert!(payload["continueWatching"].is_array());
    assert!(payload["search"].is_null());
}

#[tokio::test]
async fn web_home_api_search_returns_matching_media() {
    let fixture = fixture();
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let (status, payload) =
        web_json_response(&fixture.app, "/api/web/home?search=Demo").await;
    assert_eq!(status, StatusCode::OK);
    let search = &payload["search"];
    assert_eq!(search["query"], "Demo");
    let results = search["results"].as_array().unwrap();
    assert!(
        results
            .iter()
            .any(|result| result["title"] == "Demo" && result["kind"] == "media"),
        "Demo missing from search results: {payload}"
    );
}

#[tokio::test]
async fn web_library_api_reports_grid_cards() {
    let fixture = fixture();
    let (status, payload) = web_json_response(&fixture.app, "/api/web/library?library=0").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["view"], "grid");
    assert_eq!(payload["library"]["name"], "Movies");
    assert_eq!(payload["library"]["kind"], "movie");
    let items = payload["items"].as_array().unwrap();
    assert_eq!(items.len(), 1, "fixture media missing from grid: {payload}");
    assert_eq!(items[0]["title"], "Demo");
    assert_eq!(items[0]["kind"], "media");
    assert!(items[0]["href"].as_str().unwrap().starts_with("/?id="));
    assert!(payload["nextOffset"].is_null());
    assert!(payload["breadcrumbs"].is_array());
}

#[tokio::test]
async fn web_library_api_watch_and_book_urls_fall_back() {
    let fixture = fixture();
    // Watch URLs, id URLs, and non-movie grids answer 404 so the client router
    // falls back to the in-page HTML path.
    for uri in [
        "/api/web/library?library=0&play=Demo.mkv",
        "/api/web/library?library=0&path=Demo.mkv",
        "/api/web/library?library=0&id=1-1",
        "/api/web/library?library=0&season=1",
    ] {
        let response = send(&fixture.app, Method::GET, uri, Body::empty()).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{uri}");
    }
}

#[tokio::test]
async fn web_settings_api_reports_server_libraries_users() {
    let fixture = fixture();
    let (status, payload) = web_json_response(&fixture.app, "/api/web/settings").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["server"]["metadataStorage"], "media");
    assert!(payload["plex"]["authorized"].is_boolean());
    assert!(payload["languages"]["bilingualSubtitles"].is_boolean());
    assert_eq!(payload["skipping"]["intro"], "manual");
    assert!(payload["logLevel"].is_string());
    let libraries = payload["libraries"].as_array().unwrap();
    assert_eq!(libraries.len(), 1);
    assert_eq!(libraries[0]["name"], "Movies");
    assert!(libraries[0]["folders"].as_array().unwrap().len() == 1);
    assert!(libraries[0]["showRecentlyAdded"].as_bool().unwrap());
    assert!(payload["users"].is_array());
}

#[tokio::test]
async fn web_settings_api_reports_options_and_statuses() {
    let fixture = fixture();
    let (status, payload) = web_json_response(&fixture.app, "/api/web/settings").await;
    assert_eq!(status, StatusCode::OK);
    // Plex account state for the "Server & Plex" section.
    assert!(payload["plex"]["signedIn"].is_boolean());
    assert!(payload["plex"]["claimed"].is_boolean());
    assert!(payload["plex"]["lastError"].is_null());
    assert!(payload["tmdbTokenSaved"].is_boolean());
    let options = &payload["options"];
    assert!(options["languages"]
        .as_array()
        .unwrap()
        .iter()
        .any(|language| language["value"] == "en" && language["label"] == "English"));
    assert_eq!(options["skipModes"].as_array().unwrap().len(), 3);
    assert_eq!(options["logLevels"].as_array().unwrap().len(), 5);
    assert_eq!(options["scanUnits"].as_array().unwrap().len(), 3);
    assert!(options["libraryKinds"]
        .as_array()
        .unwrap()
        .iter()
        .any(|kind| kind["value"] == "movie" && kind["emoji"] == "🎬"));
}

#[tokio::test]
async fn web_settings_forms_answer_204_for_async_requests() {
    let fixture = fixture();
    // Playback languages.
    let response = send_async_form(
        &fixture.app,
        Method::POST,
        "/settings",
        "audio_language_primary=en&language_primary=en&language_secondary=vi&bilingual_enabled=true",
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    // Skipping.
    let response = send_async_form(
        &fixture.app,
        Method::POST,
        "/settings/skipping",
        "skip_intro_mode=automatic&skip_credits_mode=off",
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    // Server name.
    let response = send_async_form(
        &fixture.app,
        Method::POST,
        "/settings/server-name",
        "server_name=Harbinger%20Test",
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    // Metadata storage (no token change, so no TMDB round trip).
    let response = send_async_form(
        &fixture.app,
        Method::POST,
        "/settings/preferences",
        "metadata_storage=media",
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    // Library save.
    let response = send_async_form(
        &fixture.app,
        Method::POST,
        "/settings/libraries/0/save",
        "name=Movies&scan_interval_value=5&scan_interval_unit=minutes",
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    // Create a user, then update and re-password it.
    let response = send_async_form(
        &fixture.app,
        Method::POST,
        "/settings/users",
        "username=alice&password=12345678&user_type=guest",
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let response = send_async_form(
        &fixture.app,
        Method::POST,
        "/settings/users/alice/update",
        "username=alice&user_type=guest&is_active=true",
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let response = send_async_form(
        &fixture.app,
        Method::POST,
        "/settings/users/alice/password",
        "password=87654321&confirm_password=87654321",
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    // Logs.
    let response =
        send_async_form(&fixture.app, Method::POST, "/settings/logs/level", "level=debug").await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let response =
        send_async_form(&fixture.app, Method::POST, "/settings/logs/clear", "").await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    // Plex disconnect while not connected is a plain async error, not a redirect.
    let response = send_async_form(&fixture.app, Method::POST, "/settings/plex/disconnect", "").await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains("not connected to Plex.tv"));
}

#[tokio::test]
async fn web_settings_async_errors_return_plain_text_not_redirects() {
    let fixture = fixture();
    let response =
        send_async_form(&fixture.app, Method::POST, "/settings/server-name", "server_name=").await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(!response.headers().contains_key(header::LOCATION));
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert!(String::from_utf8_lossy(&bytes).contains("Server name must be"));

    let response = send_async_form(
        &fixture.app,
        Method::POST,
        "/settings/users",
        "username=bob&password=short&user_type=guest",
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    assert!(!response.headers().contains_key(header::LOCATION));
}

#[tokio::test]
async fn web_book_api_reports_404_for_missing_item() {
    let fixture = fixture();
    let response =
        send(&fixture.app, Method::GET, "/api/web/books/0/does-not-exist", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn web_book_api_reports_overview_json_contract() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let books_dir = fixture.root.join("media/books-contract");
    write_test_epub(&books_dir.join("Author/Contract Book.epub"));
    add_books_library(&fixture, "Ebooks", &books_dir);
    let book = crate::books::catalog::Catalog::load_async(&fixture.state)
        .await
        .find(1, "Author/Contract Book.epub")
        .unwrap()
        .clone();

    let (status, payload) =
        web_json_response(&fixture.app, &format!("/api/web/books/auto/{}", book.id)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["id"].as_str().unwrap(), book.id.as_str());
    assert_eq!(payload["library"].as_u64(), Some(1));
    assert!(!payload["title"].as_str().unwrap().is_empty());
    // The client overview always renders Read / info / Set cover from `href`.
    assert!(payload["href"].is_string());
    assert!(payload["overviewHref"].is_string());
    assert!(payload["downloadHref"].is_string());
    assert!(payload["progress"].is_object());
    let editions = payload["editions"].as_array().unwrap();
    assert!(!editions.is_empty());
    for edition in editions {
        assert!(edition["format"].is_string());
        assert!(edition["detail"].is_string());
        assert!(edition["sizeLabel"].is_string());
        assert!(edition["readable"].is_boolean());
        assert!(edition["library"].is_number());
        assert!(edition["href"].is_string());
        assert!(edition["downloadHref"].is_string());
    }
    assert!(payload["related"].is_array());
    // `matched` is null until a provider match is applied; the client overview
    // only renders the matched block when it is an object.
    assert!(payload["matched"].is_null() || payload["matched"].is_object());
}

#[tokio::test]
async fn web_view_modules_are_served_as_javascript() {
    let fixture = fixture();
    for path in [
        "/web/views/cards.js",
        "/web/views/home.js",
        "/web/views/library.js",
        "/web/views/books.js",
        "/web/views/settings.js",
        "/web/views/show.js",
        "/web/views/watch.js",
    ] {
        let response = send(&fixture.app, Method::GET, path, Body::empty()).await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert!(response.headers()[header::CONTENT_TYPE]
            .to_str()
            .unwrap()
            .starts_with("text/javascript"), "{path}");
        let body = String::from_utf8(
            to_bytes(response.into_body(), 1024 * 1024)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap();
        if path == "/web/views/cards.js" {
            assert!(body.contains("export function renderItems"), "{path} lost the card API");
        } else if path == "/web/views/watch.js" {
            assert!(body.contains("__harbingerRegisterItemView"), "{path} did not register an item view");
        } else {
            assert!(body.contains("__harbingerRegisterView"), "{path} did not register a view");
        }
        if path == "/web/views/show.js" {
            assert!(
                body.contains("https://www.themoviedb.org/tv/"),
                "matched show chip must link to TMDB"
            );
        }
        if path == "/web/views/books.js" {
            assert!(
                body.contains("json.matched.entryUrl"),
                "book overview must link the matched provider entry"
            );
        }
        if path == "/web/views/watch.js" {
            assert!(
                body.contains("player.webTranscode"),
                "watch page must attach the HLS player for legacy containers"
            );
        }
    }
    let response = send(&fixture.app, Method::GET, "/web/hls.min.js", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(response.headers()[header::CONTENT_TYPE]
        .to_str()
        .unwrap()
        .starts_with("text/javascript"));
}

#[tokio::test]
async fn web_styles_css_is_served_as_css() {
    let fixture = fixture();
    let response = send(&fixture.app, Method::GET, "/web/styles.css", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(response.headers()[header::CONTENT_TYPE]
        .to_str()
        .unwrap()
        .starts_with("text/css"));
    let body = String::from_utf8(
        to_bytes(response.into_body(), 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(body.contains(".media-card"), "styles.css lost the card styles");
    assert!(body.contains(".global-topbar"), "styles.css lost the topbar styles");
    // Photo detail styles moved out of the server-only universal CSS (which
    // the SPA collector now skips); the swapped photo view still needs them.
    assert!(body.contains(".photo-exif"), "styles.css lost the photo EXIF styles");
    assert!(body.contains(".photo-map"), "styles.css lost the photo map styles");
}

#[tokio::test]
async fn folder_picker_rows_keep_their_own_justification() {
    // The generic `.settings-page button` rule centers button content. The
    // folder picker rows must explicitly keep their icon+name at the left
    // edge; a headless render showed centered rows when the override was
    // missing, so the rule is locked here.
    let fixture = fixture();
    let response = send(&fixture.app, Method::GET, "/web/styles.css", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = String::from_utf8(
        to_bytes(response.into_body(), 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    let rule = body
        .lines()
        .find(|line| line.starts_with(".settings-page .hb-browser-item {"))
        .expect("the folder picker row rule");
    assert!(
        rule.contains("justify-content: flex-start"),
        "picker rows must override the generic button centering: {rule}"
    );
}

#[tokio::test]
async fn web_library_api_reports_sort_state() {
    let fixture = fixture();
    let (status, payload) = web_json_response(&fixture.app, "/api/web/library?library=0").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["sort"]["current"], "title");
    let options = payload["sort"]["options"].as_array().unwrap();
    assert!(options.iter().any(|option| option == "added"));
}

#[tokio::test]
async fn static_shell_serves_the_client_app() {
    let fixture = fixture();
    let app = build_web_listener_app(fixture.state.clone());
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/")
                .header(header::COOKIE, "harbinger_session=unit-test-session")
                .header(header::ACCEPT, "text/html")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = String::from_utf8(
        to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(body.contains(r#"href="/web/styles.css""#), "shell lost the stylesheet link");
    assert!(body.contains(r#"<script type="module" src="/web/app.js">"#), "shell lost the module app");
    assert!(body.contains(r#"id="sidebar-library-links""#), "shell lost the sidebar library slot");
    assert!(body.contains(r#"id="global-media-search""#), "shell lost the global search");
}

#[tokio::test]
async fn disabled_library_is_hidden_from_every_plex_surface() {
    let fixture = fixture();

    // Baseline: the section is published and listed.
    let sections = send(&fixture.app, Method::GET, "/library/sections", Body::empty()).await;
    assert_eq!(sections.status(), StatusCode::OK);
    let sections: serde_json::Value =
        serde_json::from_slice(&to_bytes(sections.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(sections["MediaContainer"]["size"], 1);

    let set_enabled = |enabled: bool| {
        let mut guard = fixture.config.lock().unwrap();
        guard.libraries[0].enabled = enabled;
    };

    set_enabled(false);

    // Disabled: the section list, section routes, /library/all, hubs, and
    // search all answer as if the library does not exist.
    let sections = send(&fixture.app, Method::GET, "/library/sections", Body::empty()).await;
    let sections: serde_json::Value =
        serde_json::from_slice(&to_bytes(sections.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(sections["MediaContainer"]["size"], 0);
    assert!(sections["MediaContainer"]["Directory"].as_array().unwrap().is_empty());

    assert_eq!(
        send(&fixture.app, Method::GET, "/library/sections/1", Body::empty())
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        send(&fixture.app, Method::GET, "/library/sections/1/all", Body::empty())
            .await
            .status(),
        StatusCode::NOT_FOUND
    );

    let all = send(&fixture.app, Method::GET, "/library/all", Body::empty()).await;
    assert_eq!(all.status(), StatusCode::OK);
    let all: serde_json::Value =
        serde_json::from_slice(&to_bytes(all.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(all["MediaContainer"]["size"], 0);

    let hubs = send(&fixture.app, Method::GET, "/hubs", Body::empty()).await;
    assert_eq!(hubs.status(), StatusCode::OK);
    let hubs: serde_json::Value =
        serde_json::from_slice(&to_bytes(hubs.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(hubs["MediaContainer"]["size"], 0);

    let search = send(
        &fixture.app,
        Method::GET,
        "/library/search?query=demo",
        Body::empty(),
    )
    .await;
    assert_eq!(search.status(), StatusCode::OK);
    let search: serde_json::Value =
        serde_json::from_slice(&to_bytes(search.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(search["MediaContainer"]["size"], 0);

    // Re-enabling restores publication.
    set_enabled(true);
    let sections = send(&fixture.app, Method::GET, "/library/sections", Body::empty()).await;
    let sections: serde_json::Value =
        serde_json::from_slice(&to_bytes(sections.into_body(), usize::MAX).await.unwrap()).unwrap();
    assert_eq!(sections["MediaContainer"]["size"], 1);
}

fn book_grid_fixture(name: &str) -> Fixture {
    let fixture = fixture();
    let root = fixture.root.join(name);
    let author_dir = root.join("Author One");
    std::fs::create_dir_all(&author_dir).unwrap();
    std::fs::write(author_dir.join("Book One.epub"), b"0123456789abcdef").unwrap();
    std::fs::write(author_dir.join("Book Two.epub"), b"fedcba9876543210").unwrap();
    {
        let mut config = fixture.config.lock().unwrap();
        config.libraries[0].name = format!("{name} Books");
        config.libraries[0].kind = "books".to_owned();
        config.libraries[0].folders = vec![root];
    }
    crate::books::catalog::clear_cache();
    // A grid never waits for a cold catalog build, so a test that expects
    // items primes the catalog the way a warmed server would.
    crate::books::catalog::prime(&fixture.state);
    fixture
}

#[tokio::test]
async fn web_library_grid_answers_json_for_books_and_audiobooks() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    // Audiobook grid: JSON, id-addressed artwork, author sort offered.
    let ab_fixture = audiobook_web_fixture("ab-json-grid");
    let response = send(
        &ab_fixture.app,
        Method::GET,
        "/api/web/library?library=0",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let grid: serde_json::Value =
        serde_json::from_str(&body_string(response).await).unwrap();
    assert_eq!(grid["view"], "grid");
    assert_eq!(grid["library"]["kind"], "audiobooks");
    let items = grid["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["kind"], "audiobook");
    let cover = items[0]["cover"].as_str().unwrap();
    assert!(
        cover.starts_with("/api/artwork/media/"),
        "audiobook artwork must be id-addressed: {cover}"
    );
    let options = grid["sort"]["options"].as_array().unwrap();
    assert!(options.iter().any(|option| option == "author"));

    // The uniform artwork route resolves the audiobook cover by item id.
    let item_id = items[0]["itemId"].as_str().unwrap().to_owned();
    let cover_response = send(
        &ab_fixture.app,
        Method::GET,
        &format!("/api/artwork/media/{item_id}/cover"),
        Body::empty(),
    )
    .await;
    assert_eq!(cover_response.status(), StatusCode::OK);

    // Book grid: JSON work cards with id-addressed cover URLs.
    let books = book_grid_fixture("book-json-grid");
    let response = send(
        &books.app,
        Method::GET,
        "/api/web/library?library=0",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let grid: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    assert_eq!(grid["library"]["kind"], "books");
    let items = grid["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["kind"], "book");
    assert!(items[0]["cover"].is_null());
    assert_eq!(grid["sort"]["current"], "title");
    let author_grid = send(
        &books.app,
        Method::GET,
        "/api/web/library?library=0&sort=author",
        Body::empty(),
    )
    .await;
    assert_eq!(author_grid.status(), StatusCode::OK);
    let grid: serde_json::Value =
        serde_json::from_str(&body_string(author_grid).await).unwrap();
    assert_eq!(grid["sort"]["current"], "author");

    // A disabled book library answers 404, like every other Plex/web surface.
    {
        let mut config = books.config.lock().unwrap();
        config.libraries[0].enabled = false;
    }
    crate::books::catalog::clear_cache();
    let disabled = send(&books.app, Method::GET, "/api/web/library?library=0", Body::empty()).await;
    assert_eq!(disabled.status(), StatusCode::NOT_FOUND);

    // Video media ids keep resolving through the same route.
    let movie = fixture();
    let media = crate::harbinger::media_snapshot(&movie.state)
        .iter()
        .find(|media| media.path.extension().is_some_and(|ext| ext == "mkv"))
        .cloned()
        .expect("fixture media");
    let artwork = send(
        &movie.app,
        Method::GET,
        &format!("/api/artwork/media/{}/cover", media.id),
        Body::empty(),
    )
    .await;
    assert_eq!(artwork.status(), StatusCode::OK);
}

/// A series-filtered grid shows the books in series order, not title order:
/// the SPA JSON grids must match the server-rendered fallback
/// (@rules.harbinger.dry — one shared `sort_series_grid` implementation).
#[tokio::test]
async fn web_library_grid_orders_series_filter_by_series_position() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    // Books: zero-padded volume numbers, the real-library pattern. Title
    // order would place 10 before 5 while series order must place #5 before
    // #10. (No "Author - " prefix here: that collapses volumes into one
    // shared-base work card, which is edition grouping, not series order.)
    let books = book_grid_fixture("book-series-order");
    let author_dir = books.root.join("book-series-order").join("Author One");
    for name in [
        "Alpha Loop 10.epub",
        "Alpha Loop 05.epub",
        "Alpha Loop 12.epub",
        "Alpha Loop 06.epub",
        "Alpha Loop 09.epub",
        "Alpha Loop 11.epub",
    ] {
        // Distinct real epubs per volume: distinct content, distinct identity.
        // Byte-identical stubs would be one content under the content-derived
        // identity and share a single extraction record
        // (@rules.bookorbit.book_metadata_extraction).
        let title = name.strip_suffix(".epub").unwrap_or(name);
        write_test_epub_named(&author_dir.join(name), title, "Author One");
    }
    crate::books::catalog::clear_cache();
    // The SPA re-applies the library's remembered sort (per-library sort
    // memory) to series links, so a series-filtered grid must keep series
    // order even under `sort=added`.
    let response = send(
        &books.app,
        Method::GET,
        "/api/web/library?library=0&series=Alpha%20Loop&sort=added",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let grid: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    let volumes = grid["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| {
            item["title"]
                .as_str()
                .unwrap()
                .rsplit(' ')
                .next()
                .unwrap()
                .to_owned()
        })
        .collect::<Vec<_>>();
    assert_eq!(
        volumes,
        vec!["05", "06", "09", "10", "11", "12"],
        "series-filtered book grid must order by series position"
    );

    // Audiobooks: the same ordering applies through the JSON grid. Titles
    // sort "Alpha Harbor" first, but series position must decide instead.
    let ab_fixture = audiobook_web_fixture("ab-series-order");
    let ab_root = ab_fixture.root.join("ab-series-order");
    for (directory, title, sequence) in [
        ("Zebra Harbor", "Zebra Harbor", 2),
        ("Alpha Harbor", "Alpha Harbor", 10),
    ] {
        let book_dir = ab_root.join("Author One").join(directory);
        std::fs::create_dir_all(&book_dir).unwrap();
        std::fs::write(book_dir.join("Chapter 01.m4b"), b"0123456789abcdef").unwrap();
        std::fs::write(
            book_dir.join("metadata.json"),
            serde_json::json!({
                "title": title,
                "authors": ["Nora Vale"],
                "series": [format!("Stormbound #{sequence}")],
            })
            .to_string(),
        )
        .unwrap();
    }
    crate::audiobookshelf::catalog::Catalog::clear_cache();
    let _ = crate::audiobookshelf::catalog::Catalog::load(&ab_fixture.state);
    let response = send(
        &ab_fixture.app,
        Method::GET,
        "/api/web/library?library=0&series=Stormbound&sort=added",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let grid: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    let titles = grid["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["title"].as_str().unwrap().to_owned())
        .collect::<Vec<_>>();
    assert_eq!(
        titles,
        vec!["Zebra Harbor".to_owned(), "Alpha Harbor".to_owned()],
        "series-filtered audiobook grid must order by series position"
    );
}

#[tokio::test]
async fn home_shelves_cap_continue_watching_and_recently_added() {
    let fixture = fixture();
    // Grow the media index to twelve movies so both shelves overflow.
    let media_dir = fixture.config.lock().unwrap().libraries[0].folders[0].clone();
    let mut media = crate::harbinger::media_snapshot(&fixture.state).to_vec();
    for index in 0..11 {
        let path = media_dir.join(format!("Shelf Movie {index}.mkv"));
        std::fs::write(&path, b"0123456789abcdef").unwrap();
        media.push(Media {
            id: format!("shelf-cap-{index}"),
            title: format!("Shelf Movie {index}"),
            path,
            size: 16,
            container: "mkv".to_owned(),
            mime: "video/x-matroska".to_owned(),
            metadata_revision: 0,
            modified_at: 0,
        });
    }
    *fixture.state.media.write().unwrap() = Arc::new(media.clone());
    // Video progress rows key watch_progress by the library-relative path.
    for (index, item) in media.iter().enumerate() {
        let key = item
            .path
            .strip_prefix(&media_dir)
            .unwrap()
            .to_string_lossy()
            .into_owned();
        fixture.db.lock().unwrap().execute(
            "INSERT INTO watch_progress (user_id, media_key, position_ms, duration_ms, watched, hidden_from_continue, updated_at)
             VALUES ('admin', ?1, 120000, 60000, 0, 0, ?2)
             ON CONFLICT(user_id, media_key) DO NOTHING",
            rusqlite::params![key, index as i64],
        )
        .unwrap();
    }
    let response = send(&fixture.app, Method::GET, "/api/web/home", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let home: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    // The client slides a responsive visible window through the items, so the
    // server returns the whole bounded shelf (cap 40), not a truncated one.
    let continue_shelf = home["continueWatching"].as_array().unwrap();
    let recent_shelf = home["recentlyAdded"].as_array().unwrap();
    assert_eq!(
        continue_shelf.len(),
        12,
        "all unwatched items must reach the carousel"
    );
    assert_eq!(
        recent_shelf.len(),
        12,
        "all recent items must reach the carousel"
    );
}

#[tokio::test]
async fn audiobook_detail_page_is_addressed_by_item_id() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-detail-id");
    let item = crate::audiobookshelf::catalog::Catalog::load(&fixture.state)
        .libraries[0]
        .items[0]
        .clone();
    // @rules.harbinger.media_artwork_ids — the item view is id-addressed.
    let (status, payload) = web_audiobook_json(
        &fixture.app,
        &format!("/api/web/audiobook?id={}", super::url_encode(&item.id)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["item"]["title"], "Book One");
    assert_eq!(payload["audiobook"]["author"], "Author One");

    // The nav id — the same id that names the stored object directory —
    // addresses the same view.
    let (nav_status, _) = web_audiobook_json(
        &fixture.app,
        &format!("/api/web/audiobook?id={}", crate::media_store::short_id(&item.id)),
    )
    .await;
    assert_eq!(nav_status, StatusCode::OK);

    // MID-only: the legacy path form no longer resolves — Harbinger is in
    // alpha, so a `?library=&path=` link 404s.
    let (path_status, _) = web_audiobook_json(
        &fixture.app,
        "/api/web/audiobook?library=0&path=Author%20One%2FBook%20One",
    )
    .await;
    assert_eq!(path_status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn audiobook_detail_page_rereads_stored_metadata_on_open() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-reread-metadata");
    let book_dir = fixture
        .root
        .join("audiobooks-reread-metadata")
        .join("Author One")
        .join("Book One");
    // The fixture already loaded the catalog (with no stored metadata), so
    // the cached in-memory item still has the old description.
    std::fs::write(
        book_dir.join("metadata.json"),
        serde_json::json!({
            "title": "The Silent Harbor",
            "description": "A freshly edited description.",
        })
        .to_string(),
    )
    .unwrap();
    let item_id = crate::audiobookshelf::catalog::Catalog::load(&fixture.state)
        .libraries[0]
        .items[0]
        .id
        .clone();

    // Opening the item by its nav id re-reads the stored metadata: the edit
    // is visible without a catalog rebuild or a server restart.
    let (status, payload) = web_audiobook_json(
        &fixture.app,
        &format!("/api/web/audiobook?id={}", crate::media_store::short_id(&item_id)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["audiobook"]["title"], "The Silent Harbor");
    assert!(payload["audiobook"]["descriptionHtml"]
        .as_str()
        .unwrap()
        .contains("A freshly edited description."));
}

// ---------------------------------------------------------------------------
// Images library: web browsing, photo view, EXIF, and infinite scroll
// (`@rules.harbinger.library_infinite_scroll`).
// ---------------------------------------------------------------------------

/// Turn the default fixture into a one-photo `images` library and record the
/// photo in the background index table as if indexing had already run.
fn photo_fixture_with_exif(exif: serde_json::Value, taken_at: i64) -> (Fixture, Media) {
    let fixture = fixture();
    {
        let mut config = fixture.config.lock().unwrap();
        config.libraries[0].name = "Photos".to_owned();
        config.libraries[0].kind = "images".to_owned();
    }
    let media_dir = fixture.root.join("media");
    let (path, bytes) = {
        let path = media_dir.join("beach.jpg");
        let bytes = b"fake-jpeg-bytes".to_vec();
        std::fs::write(&path, &bytes).unwrap();
        (path, bytes)
    };
    let media = Media {
        id: "1-1".to_owned(),
        title: "beach.jpg".to_owned(),
        path: path.clone(),
        size: bytes.len() as u64,
        container: "jpg".to_owned(),
        mime: "image/jpeg".to_owned(),
        metadata_revision: 0,
        modified_at: 0,
    };
    *fixture.state.media.write().unwrap() = Arc::new(vec![media.clone()]);
    let modified = std::fs::metadata(&path)
        .unwrap()
        .modified()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    fixture.db.lock().unwrap().execute(
        "INSERT OR REPLACE INTO image_info (media_key, width, height, taken_at, checksum, indexed_at, file_size, modified, exif)
          VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        (
            media.id.as_str(),
            4000_i64,
            3000_i64,
            taken_at,
            "test-checksum",
            1_700_000_000_i64,
            media.size as i64,
            modified,
            serde_json::to_string(&exif).unwrap(),
        ),
    )
    .unwrap();
    (fixture, media)
}

/// An images library with several photos, each carrying an EXIF taken date
/// in the image index.
fn photo_grid_fixture(names: &[&str], taken_at: &[i64]) -> Fixture {
    assert_eq!(names.len(), taken_at.len());
    let fixture = fixture();
    {
        let mut config = fixture.config.lock().unwrap();
        config.libraries[0].name = "Photos".to_owned();
        config.libraries[0].kind = "images".to_owned();
    }
    let media_dir = fixture.root.join("media");
    let mut media = Vec::new();
    for (index, name) in names.iter().enumerate() {
        let path = media_dir.join(name);
        std::fs::write(&path, b"fake-jpeg-bytes").unwrap();
        let item = Media {
            id: format!("1-{}", index + 1),
            title: (*name).to_owned(),
            path: path.clone(),
            size: 15,
            container: "jpg".to_owned(),
            mime: "image/jpeg".to_owned(),
            metadata_revision: 0,
            modified_at: 0,
        };
        media.push(item);
    }
    *fixture.state.media.write().unwrap() = Arc::new(media.clone());
    for (index, item) in media.iter().enumerate() {
        let modified = std::fs::metadata(&item.path)
            .unwrap()
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        fixture.db.lock().unwrap().execute(
            "INSERT OR REPLACE INTO image_info (media_key, width, height, taken_at, checksum, indexed_at, file_size, modified, exif)
               VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            (
                item.id.as_str(),
                4000_i64,
                3000_i64,
                taken_at[index],
                "test-checksum",
                1_700_000_000_i64 + index as i64,
                item.size as i64,
                modified,
                "{}",
            ),
        )
        .unwrap();
    }
    fixture
}

#[tokio::test]
async fn photo_view_prev_next_follows_the_grid_sort_order() {
    let fixture = photo_grid_fixture(
        &["alpha.jpg", "beta.jpg", "gamma.jpg"],
        &[1_704_067_200, 1_709_251_200, 1_714_521_600], // Jan/Mar/May 2024
    );
    // Title order (the default): alpha → beta → gamma.
    let (status, payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/photo?id={}", crate::media_store::short_id("1-2")),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // The arrows are id-only SPA links: the shared link navigation keeps the
    // library context on the URL (@rules.harbinger.library_context_nav).
    assert_eq!(
        payload["navigation"]["prev"],
        format!("/?id={}", crate::media_store::short_id("1-1")),
        "prev is not the title-order neighbor: {payload}"
    );
    assert_eq!(
        payload["navigation"]["next"],
        format!("/?id={}", crate::media_store::short_id("1-3")),
        "next is not the title-order neighbor: {payload}"
    );

    // Same photo, date sort (newest first): gamma → beta → alpha — the
    // neighbors must swap, so the buttons track the active sort, not file
    // order.
    let (_, payload) = web_json_response(
        &fixture.app,
        &format!(
            "/api/web/photo?id={}&sort=published",
            crate::media_store::short_id("1-2")
        ),
    )
    .await;
    assert_eq!(
        payload["navigation"]["prev"],
        format!("/?id={}", crate::media_store::short_id("1-3")),
        "date-sort prev neighbor missing: {payload}"
    );
    assert_eq!(
        payload["navigation"]["next"],
        format!("/?id={}", crate::media_store::short_id("1-1")),
        "date-sort next neighbor missing: {payload}"
    );

    // At the start of the sorted list there is no previous link; at the end
    // there is no next link.
    let (_, payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/photo?id={}", crate::media_store::short_id("1-1")),
    )
    .await;
    assert!(
        payload["navigation"]["prev"].is_null(),
        "first item must have no prev link: {payload}"
    );
    assert!(!payload["navigation"]["next"].is_null());
    let (_, payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/photo?id={}", crate::media_store::short_id("1-3")),
    )
    .await;
    assert!(!payload["navigation"]["prev"].is_null());
    assert!(
        payload["navigation"]["next"].is_null(),
        "last item must have no next link: {payload}"
    );
}

#[tokio::test]
async fn photo_view_filmstrip_uses_the_same_sorted_window() {
    let fixture = photo_grid_fixture(
        &["alpha.jpg", "beta.jpg", "gamma.jpg"],
        &[1_704_067_200, 1_709_251_200, 1_714_521_600],
    );
    let (_, payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/photo?id={}", crate::media_store::short_id("1-2")),
    )
    .await;
    let strip = payload["filmstrip"].as_array().unwrap();
    assert_eq!(
        strip.len(),
        3,
        "the filmstrip must contain the sorted window: {payload}"
    );
    assert_eq!(strip[0]["id"], crate::media_store::short_id("1-1"));
    assert_eq!(strip[1]["id"], crate::media_store::short_id("1-2"));
    assert_eq!(strip[1]["active"], true);
    assert_eq!(strip[2]["id"], crate::media_store::short_id("1-3"));
    assert_eq!(
        strip[0]["thumbUrl"],
        format!(
            "/api/artwork/media/{}/cover",
            crate::media_store::short_id("1-1")
        )
    );
}

#[test]
fn photo_viewer_uses_shared_media_info_panel() {
    let view = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/photo.js"));
    let cards = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/cards.js"));
    let styles = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/styles.css"));
    assert!(view.contains("bindCardActions()"));
    assert!(view.contains("dataset.mediaInfo"));
    assert!(view.contains("dataset.infoUrl"));
    assert!(view.contains("media-info-panel"));
    assert!(view.contains("dataset.map"));
    assert!(!view.contains("photo-view-details"));
    assert!(cards.contains("media-info-panel"));
    assert!(cards.contains("renderMediaInfoMap"));
    assert!(styles.contains("#media-info-panel"));
    assert!(styles.contains("media-info-panel-in"));
    assert!(styles.contains("media-info-panel-out"));
}

#[test]
fn photo_viewer_fits_media_inside_the_stage() {
    let styles = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/styles.css"));
    assert!(styles.contains("position: absolute; inset: 12px"));
    assert!(styles.contains("max-height: calc(100% - 24px)"));
    assert!(styles.contains("object-fit: contain"));
}

#[test]
fn photo_viewer_overlays_controls_and_remembers_filmstrip() {
    let view = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/photo.js"));
    let app = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/app.js"));
    let styles = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/styles.css"));
    assert!(view.contains("stage.append(header)"));
    assert!(!view.contains("photo-view-stage-badge"));
    assert!(!styles.contains(".photo-view-stage-badge"));
    assert!(view.contains("photo-view-search"));
    assert!(view.contains("photo-view-back"));
    assert!(view.contains("ESC"));
    assert!(view.contains("photo-view-back-esc"));
    assert!(styles.contains("body.photo-mode .photo-view-back .kbd-hint { text-decoration: none; }"));
    assert!(styles.contains("body.photo-mode .global-topbar-form { display: block;"));
    assert!(styles.contains("opacity: 0; pointer-events: auto;"));
    assert!(styles.contains("body.photo-mode.photo-controls-visible .global-topbar-form"));
    assert!(styles.contains("body.photo-mode .global-topbar-form:hover"));
    assert!(styles.contains("body.photo-mode .global-topbar-form:focus-within"));
    assert!(styles.contains("body.photo-mode .global-topbar-form #global-media-search { background: rgba(10, 14, 22, .62);"));
    assert!(view.contains("fullscreenButton.addEventListener(\"click\", toggleFullscreen)"));
    assert!(view.contains("PHOTO_FILMSTRIP_STORAGE_KEY"));
    assert!(view.contains("setPhotoFilmstripVisible(stripVisible)"));
    assert!(view.contains("getPhotoFilmstripVisible()"));
    assert!(app.contains("photo-mode"));
    assert!(styles.contains("body.photo-mode .global-topbar-form"));
    assert!(styles.contains("body.photo-mode .global-topbar"));
    assert!(styles.contains("body.photo-mode .sidebar"));
    assert!(styles.contains("body.photo-mode .app-shell > main { grid-column: 1 / -1; padding: 0; }"));
    assert!(styles.contains("width: var(--hb-photo-nav-width)"));
    assert!(styles.contains("body.photo-mode .photo-view-stage { height: 100vh;"));
    assert!(styles.contains("body.photo-mode .photo-view-heading { display: none; }"));
    assert!(styles.contains("body.photo-mode .photo-view-primary { position: relative; height: 100vh; }"));
    assert!(styles.contains("body.photo-mode .photo-view-filmstrip { position: absolute;"));
    assert!(styles.contains("body.photo-mode .photo-view-filmstrip { position: absolute; right: 0; bottom: 0; left: 0; z-index: 6; height: 5vh;"));
    assert!(styles.contains("body.photo-mode .photo-view-actions .icon-btn"));
    assert!(styles.contains("background: transparent;"));
    assert!(view.contains("controls-hidden"));
    assert!(view.contains("export function setPhotoControlsVisible"));
    assert!(view.contains("bindPhotoControlEvents("));
    assert!(!view.contains("primary.addEventListener(\"pointerenter\", showPhotoControls)"));
    assert!(view.contains("cleanupPhotoControls()"));
    assert!(view.contains("export function bindPhotoControlEvents"));
    assert!(view.contains("window.addEventListener(\"scroll\", onScroll"));
    assert!(styles.contains(".photo-view.controls-hidden .photo-view-actions"));
    assert!(!styles.contains(".photo-view.controls-hidden .photo-view-filmstrip"));
    assert!(styles.contains("#media-info-panel"));
    assert!(styles.contains("body.photo-mode .photo-view .photo-view-stage:fullscreen { height: 100vh; }"));
}

// ---------------------------------------------------------------------------
// Item view resolution: /api/web/item classifies an item and redirects to its
// kind's endpoint, so the SPA opens one item with one request and no kind ever
// probes another's endpoint (@rules.harbinger.ui_failure_feedback).
// ---------------------------------------------------------------------------

#[tokio::test]
async fn web_item_resolution_redirects_video_to_the_watch_endpoint() {
    let fixture = fixture();
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/item?id={}", demo_nav()),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(
        response.headers()[header::LOCATION],
        format!("/api/web/watch?id={}", demo_nav())
    );
    // The query carries through unchanged for the kind endpoint.
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/item?id={}&library=0", demo_nav()),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(
        response.headers()[header::LOCATION],
        format!("/api/web/watch?id={}&library=0", demo_nav())
    );
}

#[tokio::test]
async fn web_item_resolution_redirects_photos_to_the_photo_endpoint() {
    let fixture = photo_grid_fixture(&["alpha.jpg"], &[1_704_067_200]);
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/item?id={}", crate::media_store::short_id("1-1")),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(
        response.headers()[header::LOCATION],
        format!("/api/web/photo?id={}", crate::media_store::short_id("1-1"))
    );
}

#[tokio::test]
async fn web_item_resolution_redirects_books_to_the_reader_endpoint() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let books_dir = fixture.root.join("media/books");
    std::fs::create_dir_all(&books_dir).unwrap();
    write_test_epub(&books_dir.join("Author/Book.epub"));
    add_books_library(&fixture, "Ebooks", &books_dir);
    let book_id = crate::books::catalog::Catalog::load_async(&fixture.state)
        .await
        .find(1, "Author/Book.epub")
        .expect("book catalog entry")
        .id
        .clone();
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/item?id={book_id}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(
        response.headers()[header::LOCATION],
        format!("/api/web/read?id={book_id}")
    );
}

#[tokio::test]
async fn web_item_resolution_redirects_audiobooks_to_their_endpoint() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let root = fixture.root.join("item-resolution-audiobook");
    let book_dir = root.join("Author One").join("Book One");
    std::fs::create_dir_all(&book_dir).unwrap();
    std::fs::write(book_dir.join("Chapter 01.m4b"), b"0123456789abcdef").unwrap();
    {
        let mut config = fixture.config.lock().unwrap();
        config.libraries[0].name = "item-resolution-audiobook Library".to_owned();
        config.libraries[0].kind = "audiobooks".to_owned();
        config.libraries[0].folders = vec![root];
    }
    // Build this fixture's catalog under its unique cache key WITHOUT
    // clearing the process-wide cache (as `audiobook_web_fixture` does): a
    // clear here could land inside another test's request window, and a cold
    // catalog build re-seeds progress sidecars — resurrecting rows another
    // test just deleted. This fixture's name and folder are unique, so no
    // stale entry can exist under its key and the clear buys nothing.
    let catalog = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);
    let nav_id = crate::media_store::short_id(&catalog.libraries[0].items[0].id);
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/item?id={nav_id}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(
        response.headers()[header::LOCATION],
        format!("/api/web/audiobook?id={nav_id}")
    );
}

#[tokio::test]
async fn web_item_resolution_rejects_unknown_and_missing_ids() {
    let fixture = fixture();
    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/item?id=zzzzzzz",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    let response = send(&fixture.app, Method::GET, "/api/web/item", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn image_grid_timeline_lists_months_for_date_sort() {
    let fixture = photo_grid_fixture(
        &["alpha.jpg", "beta.jpg", "gamma.jpg"],
        &[1_704_067_200, 1_709_251_200, 1_714_521_600],
    );
    let (status, payload) = web_json_response(&fixture.app, "/api/web/library?library=0&sort=published").await;
    assert_eq!(status, StatusCode::OK);
    let timeline = payload["timeline"].as_array().unwrap();
    assert_eq!(timeline.len(), 3, "one entry per month of material: {payload}");
    // Newest first, matching the date-sorted grid. Each entry carries the
    // month's first-item offset and its photo count so the client can draw a
    // band proportional to how much material the month holds.
    assert_eq!(timeline[0]["year"], 2024);
    assert_eq!(timeline[0]["month"], 4);
    assert_eq!(timeline[0]["offset"], 0);
    assert_eq!(timeline[0]["count"], 1);
    assert_eq!(timeline[0]["label"], "May 2024");
    assert_eq!(timeline[1]["month"], 2);
    assert_eq!(timeline[1]["offset"], 1);
    assert_eq!(timeline[1]["count"], 1);
    assert_eq!(timeline[1]["label"], "Mar 2024");
    assert_eq!(timeline[2]["month"], 0);
    assert_eq!(timeline[2]["offset"], 2);
    assert_eq!(timeline[2]["count"], 1);
    assert_eq!(timeline[2]["label"], "Jan 2024");

    // Any other sort (or kind) answers a null timeline.
    let (_, payload) = web_json_response(&fixture.app, "/api/web/library?library=0").await;
    assert!(payload["timeline"].is_null());
    let (_, payload) =
        web_json_response(&fixture.app, "/api/web/library?library=0&sort=size").await;
    assert!(payload["timeline"].is_null());
}

#[tokio::test]
async fn home_library_card_layers_up_to_three_covers() {
    let fixture = photo_grid_fixture(
        &["a.jpg", "b.jpg", "c.jpg", "d.jpg"],
        &[1_704_067_200, 1_709_251_200, 1_714_521_600, 1_717_000_000],
    );
    let (status, payload) = web_json_response(&fixture.app, "/api/web/home").await;
    assert_eq!(status, StatusCode::OK);
    let artwork = &payload["libraries"][0]["artwork"];
    let covers = artwork["covers"].as_array().unwrap();
    // Capped at three even when the library holds more photos.
    assert_eq!(covers.len(), 3);
    for cover in covers {
        assert!(cover
            .as_str()
            .unwrap()
            .contains("/api/artwork/media/"));
    }
    assert_eq!(artwork["banner"], covers[0].clone());
}

#[tokio::test]
async fn book_matching_phase_skips_already_matched_books() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    crate::books::catalog::clear_cache();
    let fixture = fixture();
    let books_dir = fixture.root.join("books");
    std::fs::create_dir_all(&books_dir).unwrap();
    // .cbr is a cataloged book file but not a readable format, so the
    // catalog entry carries no parse error.
    let book_path = books_dir.join("Book.cbr");
    std::fs::write(&book_path, b"fake-comic-bytes").unwrap();
    // Sidecar metadata marking this book as already matched.
    let content_hash = crate::books::catalog::file_content_hash(&book_path).unwrap();
    let id = crate::books::catalog::content_book_id(1, &content_hash);
    let config_dir = fixture.root.join("config");
    let sidecar = crate::media_store::object_dir(&config_dir, "media", &book_path, &id);
    std::fs::create_dir_all(&sidecar).unwrap();
    std::fs::write(
        sidecar.join("metadata.json"),
        r#"{"title":"Book","matchProvider":"google"}"#,
    )
    .unwrap();
    {
        let mut config = fixture.config.lock().unwrap();
        config.libraries.push(ConfigLibrary {
            name: "Books".to_owned(),
            kind: "books".to_owned(),
            enabled: true,
            folders: vec![books_dir],
            show_recently_added: true,
            show_continue_watching: true,
            scan_enabled: true,
            scan_interval_value: 5,
            scan_interval_unit: "minutes".to_owned(),
            plex_agent: None,
            plex_scanner: None,
            plex_language: None,
            metadata_agent_provider_group_id: None,
            plex_preferences: None,
        });
    }
    let library = fixture
        .config
        .lock()
        .unwrap()
        .libraries
        .last()
        .unwrap()
        .clone();
    let matched =
        crate::books::matching::match_library(&fixture.state, 1, &library, false).await;
    assert_eq!(matched, 0);
    assert!(
        !sidecar.join("match.json").exists(),
        "an already-matched book must not be re-matched (no attempt marker may be written)"
    );
    crate::books::catalog::clear_cache();
}

#[tokio::test]
async fn photo_grid_serves_image_cards_without_progress() {
    let (fixture, _media) = photo_fixture_with_exif(
        serde_json::json!({
            "camera": "Canon EOS R5",
            "aperture": 1.8,
            "shutterSeconds": 0.0166,
            "iso": 200,
            "focalLengthMm": 35.0,
        }),
        1_718_000_000,
    );
    let (status, payload) = web_json_response(&fixture.app, "/api/web/library?library=0").await;
    assert_eq!(status, StatusCode::OK);
    let items = payload["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    let card = &items[0];
    assert_eq!(card["kind"], "image");
    assert_eq!(card["subtitle"], "2024-06-10");
    // @rules.harbinger.library_context_nav — item URLs are id-only; the SPA
    // adds the clicked-from library on navigation. Photos never carry a
    // video badge.
    assert!(card["href"].as_str().unwrap().starts_with("/?id="));
    assert_eq!(card["videoBadge"], false);
    assert!(card["cover"]
        .as_str()
        .unwrap()
        .contains("/api/artwork/media/"));
    // Photos have no playback state: no watched action, empty related list.
    assert_eq!(card["actions"]["watched"], false);
    assert_eq!(card["actions"]["info"], true);
    assert!(card["related"].as_array().unwrap().is_empty());
    assert_eq!(payload["nextOffset"], serde_json::Value::Null);
}

#[tokio::test]
async fn photos_are_addressed_by_item_id_not_url_path() {
    let (fixture, media) = photo_fixture_with_exif(serde_json::json!({}), 1_718_000_000);
    // @rules.harbinger.media_artwork_ids — the photo view opens by item id.
    let (status, payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/photo?id={}", crate::media_store::short_id(&media.id)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["item"]["mediaId"], crate::media_store::short_id(&media.id));

    // A URL play/episode path selecting a photo directly is a legacy
    // path-based item address: the UI URL serves the shell and no longer
    // resolves an item, and the photo JSON endpoint only knows the id.
    for uri in [
        "/?library=0&play=beach.jpg",
        "/?library=0&path=&episode=beach.jpg",
    ] {
        let response = send(&fixture.app, Method::GET, uri, Body::empty()).await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_string(response).await;
        assert!(body.contains("id=\"app\""));
        assert!(!body.contains("beach.jpg"));
    }
    let photo = send(
        &fixture.app,
        Method::GET,
        "/api/web/photo?library=0&play=beach.jpg",
        Body::empty(),
    )
    .await;
    assert_eq!(photo.status(), StatusCode::NOT_FOUND);

    // The cover flow likewise rejects path addressing: without an id it is a
    // bad request, and library/path parameters alone no longer resolve.
    let response = send(
        &fixture.app,
        Method::GET,
        "/web/audiobook-cover/options?library=0&path=beach.jpg",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn photo_view_json_unknown_id_is_not_found() {
    let fixture = fixture();
    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/photo?id=zzzzzzz",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn photo_view_json_non_image_item_is_not_found() {
    // The default fixture's item is a movie: its id belongs to the watch
    // page, so the photo endpoint answers 404 and the client falls back to
    // that view.
    let fixture = fixture();
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/photo?id={}", crate::media_store::short_id("1-1")),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn photo_view_json_missing_file_is_not_found() {
    // The photo's file disappeared since indexing: the viewer reports the
    // same missing state as the photo artwork route instead of rendering a
    // broken image.
    let (fixture, media) = photo_fixture_with_exif(serde_json::json!({}), 1_718_000_000);
    std::fs::remove_file(&media.path).unwrap();
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/photo?id={}", crate::media_store::short_id(&media.id)),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn image_grid_marks_videos_with_a_play_badge() {
    let fixture = fixture();
    {
        let mut config = fixture.config.lock().unwrap();
        config.libraries[0].name = "Photos".to_owned();
        config.libraries[0].kind = "images".to_owned();
    }
    let path = fixture.root.join("media/clip.mp4");
    std::fs::write(&path, b"fake-video-bytes").unwrap();
    let media = Media {
        id: "1-1".to_owned(),
        title: "clip.mp4".to_owned(),
        path: path.clone(),
        size: 16,
        container: "mp4".to_owned(),
        mime: "video/mp4".to_owned(),
        metadata_revision: 0,
        modified_at: 0,
    };
    *fixture.state.media.write().unwrap() = Arc::new(vec![media.clone()]);
    let (status, payload) = web_json_response(&fixture.app, "/api/web/library?library=0").await;
    assert_eq!(status, StatusCode::OK);
    let items = payload["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    let card = &items[0];
    // A video living in an images library is badged with a play button over
    // its thumbnail so it reads as video, not photo.
    assert_eq!(card["videoBadge"], true);
    assert_eq!(card["kind"], "media");
    assert!(card["href"].as_str().unwrap().starts_with("/?id="));
}

#[tokio::test]
async fn image_library_video_shares_photo_browse_navigation() {
    let image_fixture = fixture();
    {
        let mut config = image_fixture.config.lock().unwrap();
        config.libraries[0].name = "Photos".to_owned();
        config.libraries[0].kind = "images".to_owned();
    }
    let media_dir = image_fixture.root.join("media");
    let mut items = Vec::new();
    for (id, name, container, mime) in [
        ("1-1", "alpha.jpg", "jpg", "image/jpeg"),
        ("1-2", "clip.mp4", "mp4", "video/mp4"),
        ("1-3", "gamma.jpg", "jpg", "image/jpeg"),
    ] {
        let path = media_dir.join(name);
        std::fs::write(&path, b"fake-media-bytes").unwrap();
        items.push(Media {
            id: id.to_owned(),
            title: name.to_owned(),
            path,
            size: 16,
            container: container.to_owned(),
            mime: mime.to_owned(),
            metadata_revision: 0,
            modified_at: 0,
        });
    }
    *image_fixture.state.media.write().unwrap() = Arc::new(items);

    let (status, payload) = web_json_response(
        &image_fixture.app,
        &format!("/api/web/watch?id={}", crate::media_store::short_id("1-2")),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "watch payload: {payload}");
    assert_eq!(
        payload["navigation"]["prev"],
        format!("/?id={}", crate::media_store::short_id("1-1"))
    );
    assert_eq!(
        payload["navigation"]["next"],
        format!("/?id={}", crate::media_store::short_id("1-3"))
    );
    assert!(payload["filmstrip"].as_array().is_some_and(|items| items.len() >= 3));

    // Ordinary movie watch pages retain their original payload and seek keys.
    let movie_fixture = fixture();
    let (movie_status, movie_payload) =
        web_json_response(&movie_fixture.app, &format!("/api/web/watch?id={}", demo_nav())).await;
    assert_eq!(movie_status, StatusCode::OK);
    assert!(movie_payload.get("navigation").is_none());

    let watch_js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/watch.js"));
    assert!(watch_js.contains("if (!navigation)"));
    assert!(watch_js.contains("window.__mplexNavigate(href)"));
    assert!(watch_js.contains("photo-view-info"));
    assert!(watch_js.contains("photoDownloadLink"));
    assert!(watch_js.contains("renderPhotoFilmstrip"));
    assert!(watch_js.contains("getPhotoFilmstripVisible"));
    assert!(watch_js.contains("photoNavArrow(\"prev\""));
    assert!(watch_js.contains("photoNavArrow(\"next\""));
}

#[test]
fn image_library_video_view_uses_photo_shell_and_play_overlay() {
    let watch_js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/watch.js"));
    let photo_js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/photo.js"));
    let styles = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/styles.css"));

    // Image-library videos use the full-screen photo shell, not the movie
    // watch grid's secondary rail. Ordinary watch pages keep that rail.
    assert!(watch_js.contains("function renderImageLibraryVideo"));
    assert!(watch_js.contains("json.library?.kind === \"images\""));
    assert!(watch_js.contains("photo-view controls-hidden image-library-video-view"));
    assert!(watch_js.contains("renderImageLibraryVideo(json, root, navigation, mid, markersJson);"));
    assert!(watch_js.contains("image-library-video-play"));
    assert!(watch_js.contains("centralPlayButton?.addEventListener"));
    assert!(watch_js.contains("IMAGE_LIBRARY_PLAY_SVG"));
    assert!(watch_js.contains("M6 1.6077v20.7846L24 12Z"));
    assert!(watch_js.contains("rgba(15, 23, 42, .22)"));
    assert!(photo_js.contains("export function photoNavArrow"));
    assert!(photo_js.contains("export function photoBackLink"));
    assert!(styles.contains("body.photo-mode .photo-view-player-card"));
    assert!(styles.contains("rgba(255, 255, 255, .8)"));
    assert!(styles.contains(".image-library-video-view.controls-hidden .photo-view-arrow"));
    assert!(!styles.contains(".image-library-video-view .photo-view-arrow { bottom: 5vh; }"));
    assert!(styles.contains("body.photo-mode .photo-view.is-filmstrip-visible .photo-view-stage:not(:fullscreen) { height: 95vh; }"));
    assert!(styles.contains("view-transition-name: photo-media"));
    assert!(watch_js.contains("btn-player-theater"));
    assert!(watch_js.contains("#btn-player-theater\")?.remove()"));
    assert!(watch_js.contains("requestFullscreen"));
    assert!(watch_js.contains("photo-view-fullscreen"));
    assert!(watch_js.contains("setPhotoControlsVisible(imageVideoView, !hidden)"));
    assert!(watch_js.contains("fullscreenButton.addEventListener(\"click\""));
    assert!(watch_js.contains("#btn-fullscreen\")?.remove()"));
}

#[test]
fn fullscreen_viewers_escape_returns_to_library() {
    let watch_js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/watch.js"));
    let photo_js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/photo.js"));

    assert!(watch_js.contains("root.querySelector(\"#photo-view-back\")?.click()"));
    assert!(photo_js.contains("backLink.click()"));
}

#[test]
fn image_library_return_focus_loads_and_centers_current_item() {
    let library_js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/library.js"));
    let photo_js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/photo.js"));
    let watch_js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/watch.js"));
    let app_js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/app.js"));

    assert!(photo_js.contains("photoBackLink(libraryId, mediaId)"));
    assert!(photo_js.contains("focus=${encodeURIComponent(mediaId)}"));
    assert!(watch_js.contains("photoBackLink(json.library?.id, mid)"));
    assert!(library_js.contains("url.searchParams.get(\"focus\")"));
    assert!(library_js.contains("card.scrollIntoView({ block: \"center\", inline: \"nearest\" })"));
    assert!(library_js.contains("json.nextOffset != null || focusId"));
    assert!(library_js.contains("restore: focusRestore"));
    assert!(library_js.contains("setTimeout(resolve, 250)"));
    assert!(app_js.contains("await viewScroll"));
    assert!(app_js.contains("imageVideoStage"));
    assert!(app_js.contains("root.querySelector(\".image-library-video-view\")"));
}

#[test]
fn photo_viewer_shortcuts_use_question_mark_dialog() {
    let cards_js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/cards.js"));
    let photo_js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/photo.js"));
    let watch_js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/watch.js"));

    assert!(cards_js.contains("export function showShortcutsDialog"));
    assert!(cards_js.contains("photo-shortcuts-dialog"));
    assert!(photo_js.contains("showShortcutsDialog(PHOTO_SHORTCUTS)"));
    assert!(!photo_js.contains("photo-view-info-shortcuts"));
    assert!(watch_js.contains("showShortcutsDialog(IMAGE_LIBRARY_SHORTCUTS)"));
    assert!(photo_js.contains("event.key === \"?\""));
    assert!(watch_js.contains("event.key === \"?\""));
    assert!(photo_js.contains("document.querySelector(\"dialog[open]\")"));
    assert!(watch_js.contains("document.querySelector(\"dialog[open]\")"));
}

#[test]
fn photo_viewer_preloads_and_transitions_adjacent_media() {
    let photo_js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/photo.js"));
    let watch_js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/watch.js"));
    let styles = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/styles.css"));

    assert!(photo_js.contains("preloadAdjacentPhotos"));
    assert!(photo_js.contains("previousItem"));
    assert!(photo_js.contains("nextItems"));
    assert!(photo_js.contains("PHOTO_PRELOAD_AHEAD = 3"));
    assert!(photo_js.contains("slice(nextStart, nextStart + PHOTO_PRELOAD_AHEAD)"));
    assert!(photo_js.contains("photoPreloadCache"));
    assert!(photo_js.contains("PHOTO_PRELOAD_CACHE_LIMIT"));
    assert!(!photo_js.contains("adjacentPhotoPreloads = null"));
    assert!(photo_js.contains("bindPhotoViewTransitions"));
    assert!(watch_js.contains("preloadAdjacentPhotos"));
    assert!(watch_js.contains("bindPhotoViewTransitions"));
    assert!(photo_js.contains("startViewTransition"));
    assert!(styles.contains("view-transition-name: photo-media"));
    assert!(styles.contains("is-filmstrip-visible"));
    assert!(styles.contains("height: 95vh"));
}

#[test]
fn photo_viewer_controls_hide_on_scroll_and_ignore_stationary_pointer() {
    let photo_js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/photo.js"));
    let watch_js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/watch.js"));

    assert!(photo_js.contains("export function bindPhotoControlEvents"));
    assert!(photo_js.contains("lastPointer.x === x && lastPointer.y === y"));
    assert!(photo_js.contains("window.addEventListener(\"scroll\", onScroll"));
    assert!(photo_js.contains("window.removeEventListener(\"scroll\", onScroll"));
    assert!(photo_js.contains("surface.addEventListener(\"pointerenter\", onPointerEnter)"));
    assert!(!photo_js.contains("surface.addEventListener(\"pointerenter\", show"));
    assert!(watch_js.contains("bindPhotoControlEvents("));
    assert!(watch_js.contains("if (imageVideoView) {"));
}

#[test]
fn photo_viewer_info_controls_stay_right_clear_of_navigation() {
    let photo_js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/photo.js"));
    let watch_js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/watch.js"));
    let app_js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/app.js"));
    let styles = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/styles.css"));

    assert!(photo_js.contains("actions.append(searchButton, stripButton, fullscreenButton, downloadLink, infoButton)"));
    assert!(photo_js.contains("header.append(backLink, heading, actions)"));
    assert!(watch_js.contains("actions.append(searchButton, stripButton, fullscreenButton, downloadLink, infoButton)"));
    assert!(watch_js.contains("header.append(photoBackLink(json.library?.id, mid), actions)"));
    assert!(photo_js.contains("if (event.target.closest(\"button\")) return;"));
    assert!(app_js.contains("event.target.closest(\"#photo-view button\")"));
    assert!(styles.contains("--hb-photo-nav-width: 44px"));
    assert!(styles.contains("margin-inline-end: var(--hb-photo-nav-width)"));
    assert!(styles.contains("margin-inline-start: var(--hb-photo-nav-width)"));
    assert!(styles.contains("width: var(--hb-photo-nav-width)"));
    assert!(styles.contains("body.photo-mode .photo-view-info-button"));
    assert!(styles.contains(".photo-view.controls-hidden .photo-view-info-button"));
}

#[test]
fn photo_viewer_info_and_fullscreen_shortcuts_toggle_persistently() {
    let photo_js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/photo.js"));
    let watch_js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/watch.js"));
    let cards_js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/cards.js"));
    let app_js = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/app.js"));

    assert!(cards_js.contains("export function toggleMediaInfoDialog"));
    assert!(cards_js.contains("if (dialog.open)"));
    assert!(photo_js.contains("toggleMediaInfoDialog(infoButton)"));
    assert!(watch_js.contains("toggleMediaInfoDialog(root.querySelector(\"#photo-view-info\"))"));
    assert!(photo_js.contains("export async function togglePhotoFullscreen"));
    assert!(photo_js.contains("document.documentElement"));
    assert!(photo_js.contains("photo-fullscreen"));
    assert!(watch_js.contains("togglePhotoFullscreen()"));
    assert!(app_js.contains("syncPhotoFullscreen(photoMode)"));
}

#[tokio::test]
async fn image_grid_sort_options_have_no_read_unread_status() {
    let (fixture, _media) = photo_fixture_with_exif(serde_json::json!({}), 1_718_000_000);
    let (status, payload) = web_json_response(&fixture.app, "/api/web/library?library=0").await;
    assert_eq!(status, StatusCode::OK);
    // @rules.harbinger.library_sort_topbar — photos have no read status: the
    // grid offers filename, EXIF taken date, added date, and file size.
    let options = payload["sort"]["options"].as_array().unwrap();
    assert_eq!(
        options
            .iter()
            .map(|option| option.as_str().unwrap())
            .collect::<Vec<_>>(),
        vec!["title", "added", "published", "size"]
    );
}

#[tokio::test]
async fn photo_library_paginates_with_infinite_scroll() {
    let fixture = fixture();
    {
        let mut config = fixture.config.lock().unwrap();
        config.libraries[0].kind = "images".to_owned();
    }
    let media_dir = fixture.root.join("media");
    let mut media = Vec::new();
    for index in 0..61 {
        let name = format!("photo_{index:03}.jpg");
        let path = media_dir.join(&name);
        std::fs::write(&path, format!("photo-{index}").as_bytes()).unwrap();
        media.push(Media {
            id: format!("1-{}", index + 1),
            title: name,
            path,
            size: 10,
            container: "jpg".to_owned(),
            mime: "image/jpeg".to_owned(),
            metadata_revision: 0,
            modified_at: 0,
        });
    }
    *fixture.state.media.write().unwrap() = Arc::new(media);

    let (status, first) =
        web_json_response(&fixture.app, "/api/web/library?library=0").await;
    assert_eq!(status, StatusCode::OK);
    let first_items = first["items"].as_array().unwrap();
    assert_eq!(first_items.len(), 60, "first page must be one bounded page");
    assert!(first_items
        .iter()
        .all(|card| card["kind"] == "image"));
    assert_eq!(first["nextOffset"], 60);

    let (status, second) =
        web_json_response(&fixture.app, "/api/web/library?library=0&offset=60").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(second["items"].as_array().unwrap().len(), 1);
    assert_eq!(second["nextOffset"], serde_json::Value::Null);
}

#[tokio::test]
async fn photo_library_sorts_by_taken_date_and_added() {
    let fixture = fixture();
    {
        let mut config = fixture.config.lock().unwrap();
        config.libraries[0].kind = "images".to_owned();
    }
    let media_dir = fixture.root.join("media");
    // Filenames sort a-b-c; taken dates are the reverse (c is newest).
    let spec = [
        ("a.jpg", 1_700_000_000, 1_600_i64),
        ("b.jpg", 1_710_000_000, 1_400_i64),
        ("c.jpg", 1_720_000_000, 1_500_i64),
    ];
    let mut media = Vec::new();
    for (name, taken_at, indexed_at) in spec {
        let path = media_dir.join(name);
        std::fs::write(&path, b"photo").unwrap();
        let media_id = format!("1-{}", name.as_bytes()[0] as i64 - b'a' as i64 + 1);
        let m = Media {
            id: media_id.clone(),
            title: name.to_owned(),
            path: path.clone(),
            size: 5,
            container: "jpg".to_owned(),
            mime: "image/jpeg".to_owned(),
            metadata_revision: 0,
            modified_at: 0,
        };
        let modified = std::fs::metadata(&path)
            .unwrap()
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        fixture.db.lock().unwrap().execute(
            "INSERT OR REPLACE INTO image_info (media_key, width, height, taken_at, checksum, indexed_at, file_size, modified, exif)
              VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            (
                media_id.as_str(),
                100_i64,
                100_i64,
                taken_at,
                "checksum",
                indexed_at,
                m.size as i64,
                modified,
                "[]",
            ),
        )
        .unwrap();
        media.push(m);
    }
    *fixture.state.media.write().unwrap() = Arc::new(media);

    let (status, payload) =
        web_json_response(&fixture.app, "/api/web/library?library=0&sort=published").await;
    assert_eq!(status, StatusCode::OK);
    let titles: Vec<&str> = payload["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|card| card["title"].as_str().unwrap())
        .collect();
    assert_eq!(titles, vec!["c.jpg", "b.jpg", "a.jpg"]);

    let (status, payload) =
        web_json_response(&fixture.app, "/api/web/library?library=0&sort=added").await;
    assert_eq!(status, StatusCode::OK);
    let titles: Vec<&str> = payload["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|card| card["title"].as_str().unwrap())
        .collect();
    // Indexed dates: b(1400) < c(1500) < a(1600); newest first.
    assert_eq!(titles, vec!["a.jpg", "c.jpg", "b.jpg"]);
}

#[tokio::test]
async fn photo_folder_browse_lists_images_with_breadcrumbs() {
    let fixture = fixture();
    {
        let mut config = fixture.config.lock().unwrap();
        config.libraries[0].kind = "images".to_owned();
    }
    let trips = fixture.root.join("media").join("Trips");
    std::fs::create_dir_all(&trips).unwrap();
    let mut media = Vec::new();
    for (index, name) in ["one.jpg", "two.jpg"].into_iter().enumerate() {
        let path = trips.join(name);
        std::fs::write(&path, b"photo").unwrap();
        media.push(Media {
            id: format!("1-{}", index + 1),
            title: name.to_owned(),
            path,
            size: 5,
            container: "jpg".to_owned(),
            mime: "image/jpeg".to_owned(),
            metadata_revision: 0,
            modified_at: 0,
        });
    }
    *fixture.state.media.write().unwrap() = Arc::new(media);

    let (status, payload) = web_json_response(
        &fixture.app,
        "/api/web/library?library=0&path=Trips",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let items = payload["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert!(items.iter().all(|card| card["kind"] == "image"));
    let crumbs = payload["breadcrumbs"].as_array().unwrap();
    assert_eq!(crumbs.len(), 1);
    assert_eq!(crumbs[0]["label"], "Trips");
    assert_eq!(crumbs[0]["href"], "/?library=0&path=Trips");
    assert_eq!(payload["nextOffset"], serde_json::Value::Null);
}

#[tokio::test]
async fn movie_folder_browse_keeps_breadcrumbs_for_up_navigation() {
    let fixture = fixture();
    let sub = fixture.root.join("media").join("Sub");
    std::fs::create_dir_all(&sub).unwrap();
    let path = sub.join("Demo.mkv");
    std::fs::write(&path, b"0123456789abcdef").unwrap();
    let media = fixture.state.media.read().unwrap().clone();
    let mut items = (*media).clone();
    items.push(Media {
        id: "1-2".to_owned(),
        title: "Demo".to_owned(),
        path: path.clone(),
        size: 16,
        container: "mkv".to_owned(),
        mime: "video/x-matroska".to_owned(),
        metadata_revision: 0,
        modified_at: 0,
    });
    *fixture.state.media.write().unwrap() = Arc::new(items);

    let (status, payload) =
        web_json_response(&fixture.app, "/api/web/library?library=0&path=Sub").await;
    assert_eq!(status, StatusCode::OK);
    // The client renders these crumbs as the movie "Up" navigation header
    // (web/views/library.js) — the server contract must stay intact.
    let crumbs = payload["breadcrumbs"].as_array().unwrap();
    assert_eq!(crumbs.len(), 1);
    assert_eq!(crumbs[0]["label"], "Sub");
    assert_eq!(payload["items"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn photo_view_json_renders_image_exif_and_map() {
    let (fixture, media) = photo_fixture_with_exif(
        serde_json::json!({
            "camera": "Canon EOS R5",
            "lens": "RF 35mm f/1.8",
            "aperture": 1.8,
            "shutterSeconds": 0.0166,
            "iso": 200,
            "focalLengthMm": 35.0,
            "latitude": 45.4642,
            "longitude": 12.3558,
        }),
        1_718_000_000,
    );
    let (status, payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/photo?id={}", crate::media_store::short_id(&media.id)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // The card identity is the shared serializer's: the 7-char MID and the
    // id-addressed original artwork URL.
    let nav_id = crate::media_store::short_id(&media.id);
    assert_eq!(payload["item"]["mediaId"], nav_id);
    assert_eq!(payload["item"]["kind"], "image");
    assert_eq!(payload["photo"]["photoUrl"], format!("/api/artwork/media/{nav_id}/photo"));
    // The EXIF rows carry stable ids and formatted values.
    let exif = payload["photo"]["exif"].as_array().unwrap();
    let row = |label: &str| {
        exif.iter()
            .find(|row| row["label"] == label)
            .unwrap_or_else(|| panic!("EXIF row {label} missing: {payload}"))
    };
    assert_eq!(row("Camera")["value"], "Canon EOS R5");
    assert_eq!(row("Lens")["value"], "RF 35mm f/1.8");
    assert_eq!(row("Aperture")["value"], "f/1.8");
    assert_eq!(row("Shutter")["value"], "1/60 s");
    assert_eq!(row("ISO")["id"], "photo-exif-iso");
    assert_eq!(row("ISO")["value"], "200");
    assert_eq!(row("Focal length")["value"], "35 mm");
    assert_eq!(row("Dimensions")["value"], "4000 × 3000");
    assert_eq!(row("File size")["value"], "15 B");
    // The GPS position renders as readable coordinates.
    assert_eq!(row("Position")["id"], "photo-exif-position");
    assert_eq!(row("Position")["value"], "45.4642° N, 12.3558° E");
    // The embedded map carries the GPS position for the client's iframe.
    assert_eq!(payload["photo"]["map"]["latitude"], 45.4642);
    assert_eq!(payload["photo"]["map"]["longitude"], 12.3558);
    // The header chips summarize the facts, and the ID chip shows the 7-char
    // navigation id the URL and object dirs use.
    let chips = payload["photo"]["chips"].as_array().unwrap();
    assert!(chips.len() <= 4, "summary chips plus the ID chip: {payload}");
    let id_chip = chips
        .iter()
        .find(|chip| chip["id"] == "photo-id-chip")
        .expect("photo id chip");
    assert_eq!(id_chip["text"], format!("ID: {nav_id}"));
    // The info button addresses the shared media-info endpoint by id.
    assert_eq!(payload["photo"]["infoUrl"], format!("/web/info?id={nav_id}"));
}

#[tokio::test]
async fn background_cover_jobs_report_progress_on_the_dashboard() {
    // The two fire-and-forget background jobs (image indexing/thumbnails and
    // frame-cover warmup) must register dashboard progress entries — begun
    // synchronously so the bar exists the moment the call returns, counted
    // per item, and cleared when the job finishes.
    let (fixture, media) = photo_fixture_with_exif(serde_json::json!({}), 1_718_000_000);
    let items = vec![media];

    let handle = crate::harbinger::images::spawn_image_indexing(
        fixture.state.clone(),
        items.clone(),
        "library-9-images".to_owned(),
        "Photos".to_owned(),
    );
    let entry = fixture
        .state
        .metrics
        .snapshot()
        .scans
        .iter()
        .find(|scan| scan.key == "library-9-images")
        .cloned()
        .expect("the image job must register its progress entry before returning");
    assert_eq!(entry.phase, "Indexing photos & thumbnails");
    assert_eq!(entry.total, 1);
    handle.await.unwrap();
    assert!(
        !fixture
            .state
            .metrics
            .snapshot()
            .scans
            .iter()
            .any(|scan| scan.key == "library-9-images"),
        "the image job must clear its progress entry when done"
    );

    let handle = crate::plex::api::spawn_frame_cover_warmup(
        fixture.state.clone(),
        items,
        "library-9-covers".to_owned(),
        "Photos".to_owned(),
    );
    let entry = fixture
        .state
        .metrics
        .snapshot()
        .scans
        .iter()
        .find(|scan| scan.key == "library-9-covers")
        .cloned()
        .expect("the frame-cover job must register its progress entry before returning");
    assert_eq!(entry.phase, "Generating video frame covers");
    handle.await.unwrap();
    assert!(
        !fixture
            .state
            .metrics
            .snapshot()
            .scans
            .iter()
            .any(|scan| scan.key == "library-9-covers"),
        "the frame-cover job must clear its progress entry when done"
    );
}

#[tokio::test]
async fn metadata_scan_reports_its_own_progress_and_cleans_up() {
    use crate::harbinger::metrics::{Metrics, ScanProgressGuard};
    // The guard's lifecycle: the entry exists from begin and is cleared by
    // drop on every exit path (the metadata scan has validation early
    // returns, so only an RAII guard keeps the dashboard honest).
    let metrics = Metrics::new();
    {
        let _guard =
            ScanProgressGuard::begin(&metrics, "library-9-metadata", "Photos", "Matching metadata", 0);
        let snap = metrics.snapshot();
        assert!(
            snap.scans
                .iter()
                .any(|scan| scan.key == "library-9-metadata" && scan.phase == "Matching metadata"),
            "the guard must register its entry synchronously"
        );
    }
    assert!(
        !metrics
            .snapshot()
            .scans
            .iter()
            .any(|scan| scan.key == "library-9-metadata"),
        "the guard must clear its entry on drop"
    );

    // A gated metadata scan refuses without a token and while the scan lock
    // is held elsewhere — both deterministic, neither touches the network.
    let fixture = fixture();
    {
        let mut config = fixture.config.lock().unwrap();
        config.tmdb_bearer_token = None;
    }
    assert!(
        !crate::plex::api::run_gated_metadata_scan(&fixture.state, 998).await,
        "without a TMDB token the gated scan must refuse"
    );
    {
        let mut config = fixture.config.lock().unwrap();
        config.tmdb_bearer_token = Some("test-token".to_owned());
    }
    // The config guard must be released before the call: the gated scan
    // locks the same config internally and std Mutex is not reentrant.
    // The lock is per library, so hold the one this gated scan would take.
    let lock_999 = super::metadata_scan_lock_for(999);
    let _held = lock_999.lock().await;
    assert!(
        !crate::plex::api::run_gated_metadata_scan(&fixture.state, 999).await,
        "a busy metadata scan lock must refuse the gated scan"
    );
    drop(_held);
    {
        let mut config = fixture.config.lock().unwrap();
        config.tmdb_bearer_token = None;
    }

    // A completed metadata scan leaves no stale entry behind.
    let response = super::scan_library_metadata_locked(
        axum::extract::State(fixture.state.clone()),
        axum::http::HeaderMap::new(),
        axum::extract::Path(0usize),
        axum::extract::Query(super::ScanQuery {
            force: Some(false),
            path: None,
            refresh: None,
            assets_only: Some(false),
            manual: Some(true),
        }),
    )
    .await;
    assert!(response.status().is_redirection() || response.status().is_success());
    assert!(
        !fixture
            .state
            .metrics
            .snapshot()
            .scans
            .iter()
            .any(|scan| scan.key == "library-0-metadata"),
        "a finished metadata scan must clear its progress entry"
    );
}

#[tokio::test]
async fn coverless_cards_say_refreshing_while_artwork_work_runs() {
    // While a library's artwork work is running (metadata pull, image
    // thumbnails, frame covers), its cards advertise backgroundWork so the
    // client can say "No cover, fetching metadata" instead of "No cover
    // available".
    let movie_fixture = fixture();
    async fn grid_json(fixture: &Fixture, uri: &str) -> serde_json::Value {
        let response = send(&fixture.app, Method::GET, uri, Body::empty()).await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_string(response).await;
        serde_json::from_str::<serde_json::Value>(&body).unwrap()
    }

    let json = grid_json(&movie_fixture, "/api/web/library?library=0").await;
    let items = json["items"].as_array().unwrap();
    assert!(!items.is_empty(), "the fixture grid must have cards");
    assert!(
        items
            .iter()
            .all(|item| item["backgroundWork"] == serde_json::Value::Bool(false)),
        "an idle library must not advertise background work"
    );
    movie_fixture
        .state
        .metrics
        .begin_scan("library-0-metadata", "Movies", "Matching metadata", 0);
    let json = grid_json(&movie_fixture, "/api/web/library?library=0").await;
    assert!(
        json["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["backgroundWork"] == serde_json::Value::Bool(true)),
        "an active artwork job must advertise backgroundWork on every card"
    );
    movie_fixture.state.metrics.finish_scan("library-0-metadata");
    let json = grid_json(&movie_fixture, "/api/web/library?library=0").await;
    assert!(
        json["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["backgroundWork"] == serde_json::Value::Bool(false)),
        "finished work must stop advertising background work"
    );

    let cards_js = body_string(
        send(
            &movie_fixture.app,
            Method::GET,
            "/web/views/cards.js",
            Body::empty(),
        )
        .await,
    )
    .await;
    assert!(cards_js.contains("No cover, fetching metadata"));
    assert!(cards_js.contains("No cover available"));
    assert!(cards_js.contains("coverRefreshing"));

    // The book grid carries the same flag through the same JSON endpoint.
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let book_fixture = fixture();
    let books_dir = book_fixture.root.join("refresh-books");
    std::fs::create_dir_all(books_dir.join("Author")).unwrap();
    write_test_epub_named(&books_dir.join("Author/Book.epub"), "Refresh Book", "Author One");
    add_books_library(&book_fixture, "Ebooks", &books_dir);
    let _ = crate::books::catalog::Catalog::load_async(&book_fixture.state).await;

    let idle = grid_json(&book_fixture, "/api/web/library?library=1").await;
    assert!(idle["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|item| item["backgroundWork"] == serde_json::Value::Bool(false)));
    book_fixture
        .state
        .metrics
        .begin_scan("library-1-metadata", "Ebooks", "Matching metadata", 0);
    let busy = grid_json(&book_fixture, "/api/web/library?library=1").await;
    assert!(busy["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|item| item["backgroundWork"] == serde_json::Value::Bool(true)));
    book_fixture.state.metrics.finish_scan("library-1-metadata");
    let done = grid_json(&book_fixture, "/api/web/library?library=1").await;
    assert!(done["items"]
        .as_array()
        .unwrap()
        .iter()
        .all(|item| item["backgroundWork"] == serde_json::Value::Bool(false)));
}

#[tokio::test]
async fn background_status_feeds_the_topbar_indicator() {
    // The topbar pill polls /web/background: the endpoint mirrors the active
    // scan entries (library, phase, processed/total) and the shell carries
    // the hidden pill the poll reveals.
    let fixture = fixture();
    async fn work_json(fixture: &Fixture) -> serde_json::Value {
        let response = send(&fixture.app, Method::GET, "/web/background", Body::empty()).await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = body_string(response).await;
        serde_json::from_str::<serde_json::Value>(&body).unwrap()
    }
    let payload = work_json(&fixture).await;
    assert!(payload["work"].as_array().unwrap().is_empty());

    fixture
        .state
        .metrics
        .begin_scan("library-0-metadata", "Movies", "Matching metadata", 0);
    fixture
        .state
        .metrics
        .update_scan("library-0-metadata", "Matching metadata", 3, 10);
    let payload = work_json(&fixture).await;
    let work = payload["work"].as_array().unwrap();
    assert_eq!(work.len(), 1);
    assert_eq!(work[0]["key"], "library-0-metadata");
    assert_eq!(work[0]["library"], "Movies");
    assert_eq!(work[0]["phase"], "Matching metadata");
    assert_eq!(work[0]["processed"], 3);
    assert_eq!(work[0]["total"], 10);

    fixture.state.metrics.finish_scan("library-0-metadata");
    assert!(work_json(&fixture).await["work"].as_array().unwrap().is_empty());

    let shell = send(&fixture.app, Method::GET, "/", Body::empty()).await;
    let shell = body_string(shell).await;
    assert!(shell.contains(r#"id="topbar-work""#));
    assert!(shell.contains("topbar-work-dot"));
}

#[tokio::test]
async fn photo_view_json_omits_map_without_gps() {
    let (fixture, media) = photo_fixture_with_exif(
        serde_json::json!({
            "camera": "Nikon Z6",
            "aperture": 2.8,
        }),
        1_718_000_000,
    );
    let (status, payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/photo?id={}", crate::media_store::short_id(&media.id)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let exif = payload["photo"]["exif"].as_array().unwrap();
    assert!(
        exif.iter().any(|row| row["value"] == "Nikon Z6"),
        "camera row missing: {payload}"
    );
    assert!(
        payload["photo"]["map"].is_null(),
        "no map without GPS EXIF: {payload}"
    );
}

#[tokio::test]
async fn photo_view_json_omits_the_folder_breadcrumb() {
    // A photo inside a subfolder: the viewer must not carry a folder
    // breadcrumb (a path-based `?library=&path=` link) above the photo, and
    // no back link either — the page shell's sidebar and the browser's own
    // back button handle navigation. The JSON answer carries neither, so the
    // renderer has nothing to draw them from.
    let fixture = fixture();
    {
        let mut config = fixture.config.lock().unwrap();
        config.libraries[0].name = "Photos".to_owned();
        config.libraries[0].kind = "images".to_owned();
    }
    let folder = fixture.root.join("media").join("10");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("beach.jpg");
    let bytes = b"fake-jpeg-bytes".to_vec();
    std::fs::write(&path, &bytes).unwrap();
    let media = Media {
        id: "1-1".to_owned(),
        title: "beach.jpg".to_owned(),
        path: path.clone(),
        size: bytes.len() as u64,
        container: "jpg".to_owned(),
        mime: "image/jpeg".to_owned(),
        metadata_revision: 0,
        modified_at: 0,
    };
    *fixture.state.media.write().unwrap() = Arc::new(vec![media.clone()]);
    let modified = std::fs::metadata(&path)
        .unwrap()
        .modified()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    fixture.db.lock().unwrap().execute(
        "INSERT OR REPLACE INTO image_info (media_key, width, height, taken_at, checksum, indexed_at, file_size, modified, exif)
          VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        (
            media.id.as_str(),
            4000_i64,
            3000_i64,
            1_718_000_000_i64,
            "test-checksum",
            1_700_000_000_i64,
            media.size as i64,
            modified,
            "{}",
        ),
    )
    .unwrap();

    let (status, payload) = web_json_response(
        &fixture.app,
        &format!(
            "/api/web/photo?id={}&library=0",
            crate::media_store::short_id(&media.id)
        ),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        payload.get("breadcrumbs").is_none(),
        "the photo view must not carry a folder breadcrumb: {payload}"
    );
    assert!(
        payload["navigation"].get("back").is_none(),
        "the photo view must not carry a back link: the sidebar and browser back navigate"
    );
}

#[tokio::test]
async fn photo_view_info_button_addresses_the_shared_info_endpoint() {
    // The viewer's "file information" button opens the shared media-info
    // dialog; it addresses the item through the same id-keyed /web/info URL
    // every other surface uses. The glyph itself is the client's shared
    // infoIconSvg (the counterpart of the server's info_button_icon).
    let (fixture, media) = photo_fixture_with_exif(serde_json::json!({}), 1_718_000_000);
    let (status, payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/photo?id={}", crate::media_store::short_id(&media.id)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        payload["photo"]["infoUrl"],
        format!("/web/info?id={}", crate::media_store::short_id(&media.id))
    );
}

#[tokio::test]
async fn photo_view_json_shows_gps_position_and_altitude() {
    // The indexer stores the GPS position and altitude; the EXIF panel shows
    // them as facts (the map alone carried no numeric position or altitude).
    let (fixture, media) = photo_fixture_with_exif(
        serde_json::json!({
            "camera": "Google Pixel 7 Pro",
            "latitude": 13.727586,
            "longitude": 100.532303,
            "altitudeMeters": -22.5,
        }),
        1_718_000_000,
    );
    let (status, payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/photo?id={}", crate::media_store::short_id(&media.id)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let exif = payload["photo"]["exif"].as_array().unwrap();
    let row = |label: &str| {
        exif.iter()
            .find(|row| row["label"] == label)
            .unwrap_or_else(|| panic!("EXIF row {label} missing: {payload}"))
    };
    assert_eq!(row("Position")["id"], "photo-exif-position");
    assert_eq!(row("Position")["value"], "13.7276° N, 100.5323° E");
    assert_eq!(row("Altitude")["id"], "photo-exif-altitude");
    assert_eq!(row("Altitude")["value"], "-23 m");
}

#[test]
fn blur_up_renderer_preserves_placeholder_and_ratio_contract() {
    let cards = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/cards.js"));
    let photo = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/photo.js"));
    let styles = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/styles.css"));

    assert!(cards.contains("export function createBlurUpImage"));
    assert!(cards.contains("placeholder.loading = \"eager\""));
    assert!(cards.contains("image.loading = lazy ? \"lazy\" : \"eager\""));
    assert!(cards.contains("image.decoding = \"async\""));
    assert!(cards.contains("frame.style.aspectRatio"));
    assert!(cards.contains("if (image.complete)"));
    assert!(cards.contains("frame.classList.add(\"is-loaded\")"));
    assert!(cards.contains("placeholder.remove()"));
    assert!(cards.contains("cover.querySelector(\".blur-up-image-full\")"));
    assert!(cards.contains("image.closest(\".blur-up-image\")"));
    assert!(photo.contains("createBlurUpImage({"));
    assert!(photo.contains("fit: \"contain\""));
    assert!(!photo.contains("id: \"photo-view-photo\""));
    assert!(styles.contains(".blur-up-image-placeholder"));
    assert!(styles.contains("filter: blur(14px)"));
    assert!(styles.contains("transform: scale(1.08)"));
    assert!(styles.contains(".blur-up-image.is-loaded .blur-up-image-full"));
    assert!(styles.contains("aspect-ratio: 1 / 1"));
}

#[tokio::test]
async fn photo_blur_up_json_contract() {
    let (fixture, media) = photo_fixture_with_exif(serde_json::json!({}), 1_718_000_000);
    let nav_id = crate::media_store::short_id(&media.id);
    let (status, payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/photo?id={nav_id}"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let placeholder = payload["photo"]["placeholderUrl"]
        .as_str()
        .expect("photo placeholder URL");
    assert!(placeholder.starts_with(&format!("/api/artwork/media/{nav_id}/placeholder?v=")));
    assert_eq!(payload["photo"]["width"], 4000);
    assert_eq!(payload["photo"]["height"], 3000);
    assert_eq!(
        payload["photo"]["photoUrl"],
        format!("/api/artwork/media/{nav_id}/photo")
    );

    let (status, grid) = web_json_response(&fixture.app, "/api/web/library?library=0").await;
    assert_eq!(status, StatusCode::OK);
    let item = grid["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["key"] == nav_id)
        .expect("photo card");
    assert_eq!(item["kind"], "image");
    assert_eq!(item["placeholderUrl"], placeholder);
    assert_eq!(item["imageWidth"], 4000);
    assert_eq!(item["imageHeight"], 3000);
}

#[tokio::test]
async fn photo_placeholder_is_cached_avif_with_source_aspect() {
    let ffmpeg_available = std::process::Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_ok();
    let ffprobe_available = std::process::Command::new("ffprobe")
        .arg("-version")
        .output()
        .is_ok();
    if !ffmpeg_available || !ffprobe_available {
        eprintln!("skipping placeholder AVIF test because ffmpeg/ffprobe are unavailable");
        return;
    }

    let (fixture, mut media) = photo_fixture_with_exif(serde_json::json!({}), 1_718_000_000);
    let source = fixture.root.join("media/placeholder.png");
    let status = std::process::Command::new("ffmpeg")
        .arg("-nostdin")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-i")
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/logo.png"))
        .arg("-vf")
        .arg("scale=400:300")
        .arg("-frames:v")
        .arg("1")
        .arg("-update")
        .arg("1")
        .arg(&source)
        .status()
        .unwrap();
    assert!(status.success(), "could not create the 4:3 test source");
    let bytes = std::fs::read(&source).unwrap();
    media.path = source.clone();
    media.container = "png".to_owned();
    media.mime = "image/png".to_owned();
    media.size = bytes.len() as u64;
    *fixture.state.media.write().unwrap() = Arc::new(vec![media.clone()]);
    let modified = std::fs::metadata(&source)
        .unwrap()
        .modified()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    fixture
        .db
        .lock()
        .unwrap()
        .execute(
            "UPDATE image_info SET file_size = ?1, modified = ?2, width = 400, height = 300 WHERE media_key = ?3",
            rusqlite::params![media.size as i64, modified, media.id],
        )
        .unwrap();

    let nav_id = crate::media_store::short_id(&media.id);
    let (_, payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/photo?id={nav_id}"),
    )
    .await;
    let placeholder = payload["photo"]["placeholderUrl"]
        .as_str()
        .expect("placeholder URL")
        .to_owned();
    let response = send(&fixture.app, Method::GET, &placeholder, Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get(header::CONTENT_TYPE)
            .unwrap()
            .to_str()
            .unwrap(),
        "image/avif"
    );
    let first = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let cache_path = crate::harbinger::images::image_placeholder_cache_path(&fixture.state, &media);
    assert!(cache_path.is_file(), "placeholder was not cached");
    let first_modified = std::fs::metadata(&cache_path)
        .unwrap()
        .modified()
        .unwrap();

    let probe = std::process::Command::new("ffprobe")
        .arg("-v")
        .arg("error")
        .arg("-select_streams")
        .arg("v:0")
        .arg("-show_entries")
        .arg("stream=width,height")
        .arg("-of")
        .arg("json")
        .arg(&cache_path)
        .output()
        .unwrap();
    assert!(probe.status.success());
    let probe: serde_json::Value = serde_json::from_slice(&probe.stdout).unwrap();
    let width = probe["streams"][0]["width"].as_u64().unwrap();
    let height = probe["streams"][0]["height"].as_u64().unwrap();
    assert!(width <= 32 && height <= 32, "placeholder is too large: {width}x{height}");
    assert_eq!(width * 300, height * 400, "placeholder lost the 4:3 aspect ratio");

    let response = send(&fixture.app, Method::GET, &placeholder, Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let second = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(first, second, "cached placeholder bytes changed");
    let second_modified = std::fs::metadata(&cache_path)
        .unwrap()
        .modified()
        .unwrap();
    assert_eq!(first_modified, second_modified, "placeholder was regenerated");
}

#[tokio::test]
async fn web_photo_view_streams_original_without_transcoding() {
    let (fixture, _media) = photo_fixture_with_exif(serde_json::json!({}), 1_718_000_000);
    // Swap in a HEIC photo: browsers decode HEIC natively, so the photo view
    // streams the original file — never a generated JPEG.
    let path = fixture.root.join("media").join("sunset.heic");
    let bytes = b"fake-heic-bytes".to_vec();
    std::fs::write(&path, &bytes).unwrap();
    let heic = Media {
        id: "1-1".to_owned(),
        title: "sunset.heic".to_owned(),
        path,
        size: bytes.len() as u64,
        container: "heic".to_owned(),
        mime: "image/heif".to_owned(),
        metadata_revision: 0,
        modified_at: 0,
    };
    *fixture.state.media.write().unwrap() = Arc::new(vec![heic.clone()]);

    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/artwork/media/{}/photo", heic.id),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get(header::CONTENT_TYPE)
            .unwrap()
            .to_str()
            .unwrap(),
        "image/heif"
    );
    let got = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let expected: Vec<u8> = b"fake-heic-bytes".to_vec();
    assert_eq!(got, expected);
}

#[tokio::test]
async fn web_photo_cover_falls_back_to_original_when_undecodable() {
    let (fixture, _media) = photo_fixture_with_exif(serde_json::json!({}), 1_718_000_000);
    // The grid card cover is a generated small JPEG thumbnail; when the
    // source cannot be decoded (fake bytes here) it falls back to serving
    // the original so the card still renders.
    let path = fixture.root.join("media").join("sunset.heic");
    let bytes = b"fake-heic-bytes".to_vec();
    std::fs::write(&path, &bytes).unwrap();
    let heic = Media {
        id: "1-1".to_owned(),
        title: "sunset.heic".to_owned(),
        path,
        size: bytes.len() as u64,
        container: "heic".to_owned(),
        mime: "image/heif".to_owned(),
        metadata_revision: 0,
        modified_at: 0,
    };
    *fixture.state.media.write().unwrap() = Arc::new(vec![heic.clone()]);

    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/artwork/media/{}/cover", heic.id),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let got = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let expected: Vec<u8> = b"fake-heic-bytes".to_vec();
    assert_eq!(got, expected);
}

#[tokio::test]
async fn photo_artwork_route_serves_original_bytes() {
    let (fixture, media) = photo_fixture_with_exif(serde_json::json!({}), 1_718_000_000);
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/artwork/media/{}/photo", media.id),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get(header::CONTENT_TYPE)
            .unwrap()
            .to_str()
            .unwrap(),
        "image/jpeg"
    );
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let expected: Vec<u8> = b"fake-jpeg-bytes".to_vec();
    assert_eq!(bytes, expected);
}

#[tokio::test]
async fn web_info_for_photo_reports_exif_and_location() {
    let (fixture, media) = photo_fixture_with_exif(
        serde_json::json!({
            "camera": "Canon EOS R5",
            "aperture": 1.8,
            "shutterSeconds": 0.0166,
            "iso": 200,
            "latitude": 45.4642,
            "longitude": 12.3558,
        }),
        1_718_000_000,
    );
    let (status, payload) = web_json_response(
        &fixture.app,
        &format!("/web/info?id={}", media.id),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["Title"], "beach.jpg");
    let photo = &payload["Photo"];
    assert_eq!(photo["Camera"], "Canon EOS R5");
    assert_eq!(photo["Dimensions"], "4000 × 3000");
    assert_eq!(photo["Aperture"], "f/1.8");
    assert_eq!(photo["Shutter"], "1/60 s");
    assert_eq!(photo["ISO"].as_f64(), Some(200.0));
    // The position reads like the photo panel's, not as raw floats.
    assert_eq!(payload["Location"]["Position"], "45.4642° N, 12.3558° E");
    assert!(payload["Location"].get("Altitude").is_none());
    assert_eq!(payload["Files"][0]["Format"], "jpg");
    let _ = media;
}

#[tokio::test]
async fn web_info_for_photo_reports_the_complete_photo_record() {
    // The full fact set of a Pixel photo, with every derived value the
    // media info computes. The golden strings are exiftool 13.55's own
    // output for this photo: ScaleFactor 3.5, CoC 0.009 mm, Hyperfocal
    // 2.94 m, DoF 0.04 m (0.23 - 0.27 m), FOV 73.7 deg, LightValue 7.2.
    let (fixture, media) = photo_fixture_with_exif(
        serde_json::json!({
            "camera": "Google Pixel 7 Pro",
            "lens": "Google Pixel 7 Pro back camera 6.81mm f/1.85",
            "software": "HDR+ 1.0.773153310zd",
            "orientation": "Horizontal (normal)",
            "aperture": 1.85,
            "shutterSeconds": 0.01,
            "iso": 239,
            "focalLengthMm": 6.81,
            "focalLength35mmMm": 24.0,
            "exposureBiasEv": 0.0,
            "subjectDistanceMeters": 0.244,
            "subjectDistanceRange": "Macro",
            "digitalZoomRatio": 0.0,
            "exposureProgram": "Program AE",
            "exposureMode": "Auto",
            "meteringMode": "Center-weighted average",
            "whiteBalance": "Auto",
            "flash": "Off, Did not fire",
            "sceneType": "Directly photographed",
            "sensingMethod": "One-chip color area",
            "customRendered": "Custom",
            "contrast": "Normal",
            "saturation": "Normal",
            "sharpness": "Normal",
            "colorSpace": "Uncalibrated",
            "latitude": 10.797888888888888,
            "longitude": 106.68906111111112,
            "altitudeMeters": 2.59,
            "gpsImgDirection": 302.0,
            "gpsImgDirectionRef": "magnetic north",
        }),
        1_718_000_000,
    );
    let (status, payload) =
        web_json_response(&fixture.app, &format!("/web/info?id={}", media.id)).await;
    assert_eq!(status, StatusCode::OK);
    let photo = &payload["Photo"];
    assert_eq!(photo["Camera"], "Google Pixel 7 Pro");
    assert_eq!(photo["Lens"], "Google Pixel 7 Pro back camera 6.81mm f/1.85");
    assert_eq!(photo["ISO"].as_f64(), Some(239.0));
    assert_eq!(photo["Software"], "HDR+ 1.0.773153310zd");
    assert_eq!(photo["Orientation"], "Horizontal (normal)");
    assert_eq!(photo["Exposure program"], "Program AE");
    assert_eq!(photo["Exposure mode"], "Auto");
    assert_eq!(photo["Metering"], "Center-weighted average");
    assert_eq!(photo["White balance"], "Auto");
    assert_eq!(photo["Flash"], "Off, Did not fire");
    assert_eq!(photo["Scene type"], "Directly photographed");
    assert_eq!(photo["Sensing method"], "One-chip color area");
    assert_eq!(photo["Custom rendered"], "Custom");
    assert_eq!(photo["Contrast"], "Normal");
    assert_eq!(photo["Saturation"], "Normal");
    assert_eq!(photo["Sharpness"], "Normal");
    assert_eq!(photo["Subject distance range"], "Macro");
    assert_eq!(photo["Color space"], "Uncalibrated");
    assert_eq!(photo["Subject distance"], "0.244 m");
    assert_eq!(photo["Digital zoom"], "0");
    assert_eq!(photo["Exposure compensation"], "0 EV");
    assert_eq!(photo["35mm equivalent"], "24 mm");
    assert_eq!(photo["Field of view"], "73.7°");
    assert_eq!(photo["Circle of confusion"], "0.009 mm");
    assert_eq!(photo["Hyperfocal distance"], "2.94 m");
    assert_eq!(photo["Depth of field"], "0.04 m (0.23 - 0.27 m)");
    assert_eq!(photo["Light value"], "7.2");
    assert_eq!(photo["GPS direction"], "302° (magnetic north)");
    assert_eq!(payload["Location"]["Position"], "10.7979° N, 106.6891° E");
    assert_eq!(payload["Location"]["Altitude"], "3 m");
}

#[tokio::test]
async fn movie_watch_page_uses_up_header_instead_of_breadcrumbs() {
    let fixture = fixture();
    // A movie inside a folder so the up-target is the containing folder.
    let folder = fixture.root.join("media").join("Trips");
    std::fs::create_dir_all(&folder).unwrap();
    let beach_path = folder.join("Beach.mkv");
    std::fs::write(&beach_path, b"0123456789abcdef").unwrap();
    let beach = Media {
        id: "1-2".to_owned(),
        title: "Beach".to_owned(),
        path: beach_path,
        size: 16,
        container: "mkv".to_owned(),
        mime: "video/x-matroska".to_owned(),
        metadata_revision: 0,
        modified_at: 0,
    };
    let mut list = fixture.state.media.read().unwrap().as_ref().clone();
    list.push(beach);
    *fixture.state.media.write().unwrap() = Arc::new(list);

    // The movie watch page is server-rendered; it carries no breadcrumb
    // chain and no replacement header — the title/info strip is enough.
    let response = send(
        &fixture.app,
        Method::GET,
        "/?library=0&path=Trips%2FBeach.mkv",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_string(response).await;
    assert!(
        !body.contains("\"breadcrumb\""),
        "movie watch page must not render the breadcrumb chain"
    );
    assert!(
        !body.contains("library-folder-header"),
        "movie watch page must not render a replacement header"
    );
}

#[tokio::test]
async fn tv_episode_page_keeps_breadcrumb_navigation() {
    let fixture = tv_fixture();
    let payload = watch_json(&fixture.app, &crate::media_store::short_id("tv-0")).await;
    assert!(!payload["breadcrumbs"].as_array().unwrap().is_empty());
    let watch_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/watch.js", Body::empty()).await,
    )
    .await;
    assert!(
        watch_js.contains("\"breadcrumb\""),
        "TV keeps the breadcrumb chain (season crumbs are real navigation)"
    );
    assert!(watch_js.contains("watch-breadcrumb"));
    assert!(!watch_js.contains("library-folder-header"));
}

// ---------------------------------------------------------------------------
// Book/audiobook match search addressing (@rules.harbinger.media_artwork_ids):
// the item id alone is the address; library/folder/path stay as the legacy
// fallback. The match dialog on the audiobook detail page carries the id
// only — an address-less or empty-parameter request must not be the shape the
// server accepts.
// ---------------------------------------------------------------------------

#[tokio::test]
async fn absolute_episode_numbers_fetch_the_matching_tmdb_episode() {
    let _prompt = provider_mock_context().await;
    let fixture = tv_fixture();
    let media_root = fixture.root.join("media");
    let path = media_root
        .join("Yu Yu Hakusho")
        .join("YuuYuuHakusho_057.mp4");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"0123456789abcdef").unwrap();
    let media = Media {
        id: "tv-57".to_owned(),
        title: "YuuYuuHakusho_057".to_owned(),
        path,
        size: 16,
        container: "mp4".to_owned(),
        mime: "video/mp4".to_owned(),
        metadata_revision: 0,
        modified_at: 0,
    };

    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path(
            "/3/tv/30669/season/2/episode/32",
        ))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(
            serde_json::json!({
                "season_number": 2,
                "episode_number": 32,
                "name": "The Toguro Brothers",
                "overview": "Yusuke faces the Toguro brothers."
            }),
        ))
        .mount(&server)
        .await;
    crate::net::set_test_url_override("https://api.themoviedb.org", &server.uri());

    let mut record = super::metadata_records::ShowRecord::new(
        super::metadata_records::show_id_for(
            1,
            std::path::Path::new("Yu Yu Hakusho"),
        ),
        "Yu Yu Hakusho".to_owned(),
    );
    record.tmdb_id = Some(30669);
    for (number, count) in [(1, 25), (2, 41), (3, 28), (4, 18)] {
        record.ensure_season(number).episode_count = count;
    }
    let client = crate::http::client();
    let changed = super::fetch_tv_episode_details(
        &fixture.state,
        &client,
        "token",
        &mut record,
        &media_root,
        &media,
        1,
        true,
        false,
    )
    .await
    .unwrap();
    assert!(changed, "the episode details should update the record");

    // The fact is keyed by the file's own coordinates (S1 E57 absolute) and
    // carries the TMDB details fetched at the mapped coordinates (S2 E32).
    let fact = record
        .episode(1, 57)
        .expect("episode fact for the file's coordinates");
    assert_eq!(fact.title.as_deref(), Some("The Toguro Brothers"));
    assert_eq!(
        fact.overview.as_deref(),
        Some("Yusuke faces the Toguro brothers.")
    );
    assert!(fact.fetched);
    assert!(!fact.not_found);
}

#[tokio::test]
async fn season_response_seeds_explicit_episode_facts_without_per_episode_calls() {
    let _prompt = provider_mock_context().await;
    let fixture = tv_fixture();
    let media_root = fixture.root.join("media");
    // Two explicitly numbered files: their coordinates equal TMDB's, so the
    // single season call must seed their facts.
    let season_dir = media_root.join("Seeded Show/Season 01");
    std::fs::create_dir_all(&season_dir).unwrap();
    let pilot_path = season_dir.join("Seeded.Show.S01E01.Pilot.mkv");
    let next_path = season_dir.join("Seeded.Show.S01E02.Next.mkv");
    std::fs::write(&pilot_path, b"0123456789abcdef").unwrap();
    std::fs::write(&next_path, b"0123456789abcdef").unwrap();
    let pilot = Media {
        id: "tv-p1".to_owned(),
        title: "Seeded.Show.S01E01.Pilot".to_owned(),
        path: pilot_path,
        size: 16,
        container: "mkv".to_owned(),
        mime: "video/x-matroska".to_owned(),
        metadata_revision: 0,
        modified_at: 0,
    };
    let next = Media {
        id: "tv-p2".to_owned(),
        title: "Seeded.Show.S01E02.Next".to_owned(),
        path: next_path,
        size: 16,
        container: "mkv".to_owned(),
        mime: "video/x-matroska".to_owned(),
        metadata_revision: 0,
        modified_at: 0,
    };

    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/3/tv/777/season/1"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(
            serde_json::json!({
                "overview": "Season summary",
                "air_date": "2020-01-01",
                "episode_count": 3,
                "poster_path": "/poster.jpg",
                "episodes": [
                    {"episode_number": 1, "name": "Pilot", "overview": "Pilot summary", "air_date": "2020-01-02", "runtime": 42, "still_path": null},
                    {"episode_number": 2, "name": "Next", "overview": "Next summary", "air_date": "2020-01-09", "runtime": 41, "still_path": null},
                    {"episode_number": 3, "name": "Later", "overview": "Later summary", "air_date": "2020-01-16", "runtime": 40, "still_path": null}
                ]
            }),
        ))
        .mount(&server)
        .await;
    crate::net::set_test_url_override("https://api.themoviedb.org", &server.uri());
    crate::net::set_test_url_override("https://image.tmdb.org", &server.uri());

    let mut record = super::metadata_records::ShowRecord::new(
        super::metadata_records::show_id_for(1, std::path::Path::new("Seeded Show")),
        "Seeded Show".to_owned(),
    );
    record.tmdb_id = Some(777);
    let client = crate::http::client();
    let changed = super::fetch_tv_season_details(
        &client,
        "token",
        777,
        1,
        &mut record,
        &media_root,
        &[&pilot, &next],
        false,
    )
    .await
    .unwrap();
    assert!(changed);
    let season = record.season_record(1).expect("season record");
    assert_eq!(season.overview, "Season summary");
    assert!(season.fetched);
    assert!(season.episodes_complete);
    let fact = record.episode(1, 1).expect("seeded pilot fact");
    assert_eq!(fact.title.as_deref(), Some("Pilot"));
    assert_eq!(fact.overview.as_deref(), Some("Pilot summary"));
    assert_eq!(fact.air_date.as_deref(), Some("2020-01-02"));
    assert_eq!(fact.runtime, Some(42));
    assert!(fact.fetched);
    assert_eq!(
        record
            .episode(1, 2)
            .and_then(|fact| fact.title.as_deref()),
        Some("Next")
    );
    // The season call stores the full episode list, not only files on disk:
    // an episode that appears later already has its facts and still path.
    let later = record.episode(1, 3).expect("seeded later fact");
    assert_eq!(later.title.as_deref(), Some("Later"));
    assert_eq!(later.runtime, Some(40));
    assert!(later.fetched);
    assert!(later.files.is_empty());

    // Seeded episodes never make their own details request: no episode
    // endpoint is mocked, and the per-episode pass is a no-op.
    let changed = super::fetch_tv_episode_details(
        &fixture.state,
        &client,
        "token",
        &mut record,
        &media_root,
        &pilot,
        1,
        true,
        false,
    )
    .await
    .unwrap();
    assert!(!changed, "seeded episodes need no per-episode request");
}

#[tokio::test]
async fn season_refreshes_when_on_disk_episode_outgrows_stored_list() {
    let _prompt = provider_mock_context().await;
    let fixture = tv_fixture();
    let media_root = fixture.root.join("media");
    let show = "Airing Show";
    let season_dir = media_root.join(show).join("Season 01");
    std::fs::create_dir_all(&season_dir).unwrap();
    let mut media = Vec::new();
    for number in [1u32, 2, 11] {
        let path = season_dir.join(format!("Airing.Show.S01E{number:02}.mkv"));
        std::fs::write(&path, b"0123456789abcdef").unwrap();
        media.push(Media {
            id: format!("air-{number}"),
            title: format!("Airing.Show.S01E{number:02}"),
            path,
            size: 16,
            container: "mkv".to_owned(),
            mime: "video/x-matroska".to_owned(),
            metadata_revision: 0,
            modified_at: 0,
        });
    }
    let server = wiremock::MockServer::start().await;
    let episodes: Vec<serde_json::Value> = (1..=12u32)
        .map(|number| {
            serde_json::json!({
                "episode_number": number,
                "name": format!("Episode {number}"),
                "overview": format!("Summary {number}"),
                "air_date": "2020-01-01",
                "runtime": 24,
                "still_path": null
            })
        })
        .collect();
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/3/tv/888/season/1"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(
            serde_json::json!({
                "overview": "Season summary",
                "air_date": "2020-01-01",
                "episode_count": 12,
                "poster_path": null,
                "episodes": episodes
            }),
        ))
        .mount(&server)
        .await;
    crate::net::set_test_url_override("https://api.themoviedb.org", &server.uri());
    crate::net::set_test_url_override("https://image.tmdb.org", &server.uri());

    let mut record = super::metadata_records::ShowRecord::new(
        super::metadata_records::show_id_for(1, std::path::Path::new(show)),
        show.to_owned(),
    );
    record.tmdb_id = Some(888);
    let season = record.ensure_season(1);
    season.episode_count = 2;
    season.fetched = true;
    season.episodes_complete = true;
    for number in [1u32, 2] {
        let fact = record.ensure_episode(1, number);
        fact.title = Some(format!("Episode {number}"));
        fact.overview = Some(format!("Summary {number}"));
        fact.fetched = true;
    }
    // Episode 11 arrived after the season was first fetched: the stored list
    // (complete, count 2) no longer covers the files on disk.
    let client = crate::http::client();
    super::ensure_tv_season_metadata(
        &fixture.state,
        &client,
        "token",
        &media_root,
        &media_root.join(show),
        &media,
        1,
        &mut record,
        false,
        false,
        false,
    )
    .await
    .unwrap();

    let fact = record.episode(1, 11).expect("episode 11 fact");
    assert_eq!(fact.title.as_deref(), Some("Episode 11"));
    assert_eq!(fact.overview.as_deref(), Some("Summary 11"));
    assert!(fact.fetched);
    assert_eq!(
        record.season_record(1).map(|season| season.episode_count),
        Some(12)
    );
    let requests = server.received_requests().await.unwrap();
    assert_eq!(
        requests
            .iter()
            .filter(|request| request.url.path() == "/3/tv/888/season/1")
            .count(),
        1,
        "one season refresh fills the missing episode"
    );
    assert!(
        requests
            .iter()
            .all(|request| !request.url.path().contains("/episode/")),
        "covered episodes need no per-episode request"
    );
}

#[tokio::test]
async fn show_artwork_is_stored_in_the_show_object_directory() {
    let _prompt = provider_mock_context().await;
    let fixture = tv_fixture();
    fixture.config.lock().unwrap().metadata_storage = "config".to_owned();
    let server = wiremock::MockServer::start().await;
    for (path, bytes) in [
        ("/t/p/w780/poster.jpg", b"poster".to_vec()),
        ("/t/p/w780/backdrop.jpg", b"backdrop".to_vec()),
    ] {
        wiremock::Mock::given(wiremock::matchers::method("GET"))
            .and(wiremock::matchers::path(path))
            .respond_with(
                wiremock::ResponseTemplate::new(200).set_body_raw(bytes, "image/jpeg"),
            )
            .mount(&server)
            .await;
    }
    crate::net::set_test_url_override("https://image.tmdb.org", &server.uri());

    let media_root = fixture.root.join("media");
    let show_directory = media_root.join("Example Show");
    let show_key = super::metadata_records::show_key(1, std::path::Path::new("Example Show"));
    let metadata = serde_json::json!({
        "poster_path": "/poster.jpg",
        "backdrop_path": "/backdrop.jpg",
    });
    super::download_tmdb_artwork(
        &crate::http::client(),
        "token",
        &media_root,
        &show_directory,
        &show_key,
        &metadata,
        &fixture.state,
        true,
    )
    .await
    .unwrap();

    // The show's poster and backdrop belong to the show's own object
    // directory (its MID), not to the episode that represented the group.
    let show_object_dir = super::config_object_dir(&fixture.state, &show_key);
    assert_eq!(
        std::fs::read(show_object_dir.join("cover.jpg")).unwrap(),
        b"poster"
    );
    assert_eq!(
        std::fs::read(show_object_dir.join("banner.jpg")).unwrap(),
        b"backdrop"
    );
    for media in fixture.state.media.read().unwrap().iter() {
        let episode_dir = super::config_object_dir(
            &fixture.state,
            &super::database_media_key(1, &media.id),
        );
        assert!(!episode_dir.join("cover.jpg").exists());
        assert!(!episode_dir.join("banner.jpg").exists());
    }

    // Every episode resolves the same show artwork after its own still.
    for id in ["tv-0", "tv-1"] {
        let thumb = send(
            &fixture.app,
            Method::GET,
            &format!("/library/metadata/{id}/thumb"),
            Body::empty(),
        )
        .await;
        assert_eq!(thumb.status(), StatusCode::OK);
        assert_eq!(
            to_bytes(thumb.into_body(), usize::MAX).await.unwrap().as_ref(),
            b"poster"
        );
        let art = send(
            &fixture.app,
            Method::GET,
            &format!("/library/metadata/{id}/art"),
            Body::empty(),
        )
        .await;
        assert_eq!(art.status(), StatusCode::OK);
        assert_eq!(
            to_bytes(art.into_body(), usize::MAX).await.unwrap().as_ref(),
            b"backdrop"
        );
    }

    // The show page and show cards request the show-level artwork, not a
    // representative episode's still.
    let show_id = super::metadata_records::show_id_for(1, std::path::Path::new("Example Show"));
    let show = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/show?id={show_id}"),
        Body::empty(),
    )
    .await;
    assert_eq!(show.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(show.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let cover = payload["show"]["cover"].as_str().expect("show cover");
    assert!(cover.contains("group=1"), "{cover}");
    assert!(cover.contains("full=1"), "{cover}");
    let hero = send(&fixture.app, Method::GET, cover, Body::empty()).await;
    assert_eq!(hero.status(), StatusCode::OK);
    assert_eq!(
        to_bytes(hero.into_body(), usize::MAX).await.unwrap().as_ref(),
        b"poster"
    );

    // An episode's own cover stays its still even though the show poster
    // exists; only the group-level request skips the still.
    let episode = fixture.state.media.read().unwrap()[0].clone();
    let episode_dir = super::config_object_dir(
        &fixture.state,
        &super::database_media_key(1, &episode.id),
    );
    std::fs::create_dir_all(&episode_dir).unwrap();
    std::fs::write(episode_dir.join("episode.jpg"), b"episode still").unwrap();
    let episode_mid = crate::media_store::short_id(&episode.id);
    let still = send(
        &fixture.app,
        Method::GET,
        &format!("/api/artwork/media/{episode_mid}/cover"),
        Body::empty(),
    )
    .await;
    assert_eq!(still.status(), StatusCode::OK);
    assert_eq!(
        to_bytes(still.into_body(), usize::MAX).await.unwrap().as_ref(),
        b"episode still"
    );
    let grouped = send(
        &fixture.app,
        Method::GET,
        &format!("/api/artwork/media/{episode_mid}/cover?group=1&full=1"),
        Body::empty(),
    )
    .await;
    assert_eq!(grouped.status(), StatusCode::OK);
    assert_eq!(
        to_bytes(grouped.into_body(), usize::MAX).await.unwrap().as_ref(),
        b"poster"
    );

    // Plex asks for the show's own rating key (and a season key), neither of
    // which is a file rating key; both must resolve the show artwork.
    let library = fixture.config.lock().unwrap().libraries[0].clone();
    let snapshot = fixture.state.media.read().unwrap().clone();
    let show_key = crate::plex::api::plex_tv_show_groups(1, &library.folders, snapshot.iter())
        .first()
        .expect("a show group")
        .rating_key
        .clone();
    let season_key = crate::plex::api::plex_tv_season_key(&show_key, 1);
    for key in [&show_key, &season_key] {
        for (kind, bytes) in [
            ("thumb", b"poster".as_slice()),
            ("art", b"backdrop".as_slice()),
        ] {
            let response = send(
                &fixture.app,
                Method::GET,
                &format!("/library/metadata/{key}/{kind}"),
                Body::empty(),
            )
            .await;
            assert_eq!(response.status(), StatusCode::OK, "{key} {kind}");
            assert_eq!(
                to_bytes(response.into_body(), usize::MAX).await.unwrap().as_ref(),
                bytes,
                "{key} {kind}"
            );
        }
    }

    // A user-selected show cover also lands in the show object directory;
    // uploading it from any episode must not create an episode cover.
    let uploaded = b"\xFF\xD8\xFF\xE0uploaded show cover";
    let upload = send(
        &fixture.app,
        Method::POST,
        "/web/audiobook-cover?id=tv-1",
        Body::from(uploaded.to_vec()),
    )
    .await;
    assert_eq!(upload.status(), StatusCode::NO_CONTENT);
    assert_eq!(
        std::fs::read(show_object_dir.join("cover.jpg")).unwrap(),
        uploaded
    );
    assert!(super::user_cover_marker(&show_object_dir).exists());
    for media in fixture.state.media.read().unwrap().iter() {
        let episode_dir = super::config_object_dir(
            &fixture.state,
            &super::database_media_key(1, &media.id),
        );
        assert!(!episode_dir.join("cover.jpg").exists());
    }
}

#[tokio::test]
async fn book_match_search_resolves_an_audiobook_by_id_alone() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-match-search-by-id");
    let _guard = provider_mock_context().await;
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/search.json"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(
            serde_json::json!({ "docs": [] }),
        ))
        .mount(&server)
        .await;
    crate::net::set_test_url_override(
        "https://openlibrary.org",
        &server.uri(),
    );
    let catalog = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);
    let item = &catalog.libraries[0].items[0];
    let nav_id = crate::media_store::short_id(&item.id);
    let rel_path = item.rel_path.clone();

    // The detail-page request shape: the item id alone, with no
    // library/folder/path. Before the id-first fix this answered 400.
    let response = send(
        &fixture.app,
        Method::GET,
        &format!(
            "/web/book-match/search?item_id={nav_id}&query=Book&provider=openlibrary"
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(
        response.status(),
        StatusCode::OK,
        "a match search addressed by the item id alone must resolve"
    );

    // The full stable id resolves identically to the nav id.
    let response = send(
        &fixture.app,
        Method::GET,
        &format!(
            "/web/book-match/search?item_id={}&query=Book&provider=openlibrary",
            item.id
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);

    // The legacy path addressing keeps working.
    let encoded = rel_path.replace(' ', "%20");
    let response = send(
        &fixture.app,
        Method::GET,
        &format!(
            "/web/book-match/search?library=0&folder=0&path={encoded}&query=Book&provider=openlibrary"
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn book_match_search_still_requires_an_address() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-match-search-no-address");
    // No item id, no library, no path: nothing to resolve.
    let response = send(
        &fixture.app,
        Method::GET,
        "/web/book-match/search?query=Book&provider=openlibrary",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);

    // The old front-end shape (an empty `library=`) stays rejected by the
    // query extractor — which is why the dialog omits empty parameters.
    let response = send(
        &fixture.app,
        Method::GET,
        "/web/book-match/search?library=&folder=0&query=Book&provider=openlibrary",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn book_match_select_accepts_an_audiobook_id_without_path() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-match-select-by-id");
    let _guard = provider_mock_context().await;
    let server = wiremock::MockServer::start().await;
    // The provider cannot load the ASIN; that failure must come after the
    // item resolved (502), not as an address 400.
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/books/B0NOTREAL1"))
        .respond_with(wiremock::ResponseTemplate::new(404))
        .mount(&server)
        .await;
    crate::net::set_test_url_override(
        "https://api.audnex.us",
        &server.uri(),
    );
    let catalog = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);
    let item = &catalog.libraries[0].items[0];
    let nav_id = crate::media_store::short_id(&item.id);
    let body = serde_json::json!({
        "item_id": nav_id,
        "provider": "audible",
        "id": "B0NOTREAL1",
    });
    let response = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/book-match/select")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    // The id resolution must succeed: the bogus provider id then fails at
    // the provider (502). Before the id-first fix this request died with a
    // 400 because the detail page sends no library/path.
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
}

#[tokio::test]
async fn web_show_endpoint_answers_the_unified_show_view() {
    let fixture = tv_fixture();
    let nav = crate::media_store::short_id(&"tv-0");
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/show?id={nav}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    assert_eq!(payload["view"], "show");
    assert_eq!(payload["library"]["name"], "Shows");
    assert_eq!(payload["show"]["title"], "Example Show");
    // The show and every episode are addressed by their 7-char media id
    // (@rules.harbinger.media_id_format, @rules.harbinger.media_artwork_ids).
    assert_eq!(payload["show"]["id"].as_str().unwrap().len(), 7);
    let seasons = payload["seasons"].as_array().unwrap();
    assert_eq!(seasons.len(), 1);
    assert_eq!(seasons[0]["number"], 1);
    assert_eq!(seasons[0]["title"], "Season 1");
    let episodes = seasons[0]["episodes"].as_array().unwrap();
    assert_eq!(episodes.len(), 2);
    assert_eq!(episodes[0]["number"], 1);
    assert_eq!(episodes[1]["number"], 2);
    assert_eq!(episodes[0]["watched"], false);
    assert_eq!(episodes[0]["progress"].as_f64(), Some(0.0));
    assert_eq!(
        episodes[0]["artwork"],
        format!(
            "/api/artwork/episode/{}",
            crate::media_store::short_id("tv-0")
        )
    );
    for episode in episodes {
        assert_eq!(episode["id"].as_str().unwrap().len(), 7);
        assert_eq!(episode["mediaId"].as_str().unwrap().len(), 7);
    }
}

#[tokio::test]
async fn web_show_endpoint_emits_cover_url_even_when_no_cover_exists() {
    // Regression (0d90a26): the unified show view gated the hero cover
    // behind an on-disk existence check, so a show without a stored poster
    // never requested artwork at all and the endpoint's fetch chain
    // (poster -> frame grab -> background generate) never ran. Visiting a
    // page with a missing cover must always attempt to get one; the client
    // falls back to the placeholder when the URL answers 404.
    let fixture = tv_fixture();
    // The fixture writes no cover.jpg anywhere: neither `.hbgr` sidecars nor
    // config metadata.
    let nav = crate::media_store::short_id(&"tv-0");
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/show?id={nav}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    assert_eq!(
        payload["show"]["cover"],
        format!(
            "/api/artwork/media/{}/cover?group=1&full=1",
            crate::media_store::short_id("tv-0")
        )
    );
}

#[tokio::test]
async fn hbweb_season_view_emits_cover_url_even_when_no_cover_exists() {
    // The show cover URL must be emitted without an on-disk cover so the
    // artwork fetch chain gets its chance; the client falls back to the
    // placeholder when the URL answers 404.
    let fixture = tv_fixture();
    let show_id = super::metadata_records::show_id_for(1, std::path::Path::new("Example Show"));
    let (status, payload) = web_json_response(
        &fixture.app,
        &format!("/api/web/show?id={show_id}&view=season&season=1"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let cover = payload["show"]["cover"].as_str().expect("show cover URL");
    assert!(cover.contains("/api/artwork/media/"));
    assert!(cover.contains("/cover"));
    let show_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/show.js", Body::empty()).await,
    )
    .await;
    assert!(show_js.contains("show-hero-poster-placeholder"));
    assert!(show_js.contains("No cover available"));
}

#[tokio::test]
async fn web_show_endpoint_reports_web_watch_state() {
    let fixture = tv_fixture();
    let nav = crate::media_store::short_id(&"tv-0");
    let mark = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/watch-action")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(format!(
                    r#"{{"id":"{nav}","action":"watched"}}"#
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(mark.status(), StatusCode::NO_CONTENT);

    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/show?id={nav}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let episodes = payload["seasons"][0]["episodes"].as_array().unwrap();
    assert_eq!(episodes[0]["watched"], true);
    assert_eq!(episodes[0]["progress"].as_f64(), Some(1.0));
    assert_eq!(episodes[1]["watched"], false);
}

#[tokio::test]
async fn web_watch_action_season_scope_marks_only_the_addressed_season() {
    let fixture = tv_fixture();
    let second = fixture
        .root
        .join("media/Example Show/Season 02/Example.Show.S02E01.Premiere.mkv");
    std::fs::create_dir_all(second.parent().unwrap()).unwrap();
    std::fs::write(&second, b"0123456789abcdef").unwrap();
    let mut media = fixture.state.media.read().unwrap().as_ref().clone();
    let mut episode = media[0].clone();
    episode.id = "tv-2".to_owned();
    episode.title = "Premiere".to_owned();
    episode.path = second;
    media.push(episode);
    *fixture.state.media.write().unwrap() = Arc::new(media);

    let nav = crate::media_store::short_id(&"tv-0");
    let mark = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/watch-action")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(format!(
                    r#"{{"id":"{nav}","action":"watched","scope":"season"}}"#
                )))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(mark.status(), StatusCode::NO_CONTENT);

    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/show?id={nav}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let seasons = payload["seasons"].as_array().unwrap();
    assert_eq!(seasons.len(), 2);
    assert_eq!(seasons[0]["number"], 1);
    for episode in seasons[0]["episodes"].as_array().unwrap() {
        assert_eq!(episode["watched"], true);
    }
    assert_eq!(seasons[1]["number"], 2);
    for episode in seasons[1]["episodes"].as_array().unwrap() {
        assert_eq!(episode["watched"], false);
    }
}

#[tokio::test]
async fn web_show_endpoint_lists_each_episode_once() {
    let fixture = tv_fixture();
    // A second file for the same episode must not duplicate the row
    // (@rules.harbinger.no_doubles).
    let duplicate = fixture
        .root
        .join("media/Example Show/Season 01/Example.Show.S01E01.Duplicate.mkv");
    std::fs::write(&duplicate, b"0123456789abcdef").unwrap();
    let mut media = fixture.state.media.read().unwrap().as_ref().clone();
    let mut episode = media[0].clone();
    episode.id = "tv-3".to_owned();
    episode.title = "Pilot (duplicate)".to_owned();
    episode.path = duplicate;
    media.push(episode);
    *fixture.state.media.write().unwrap() = Arc::new(media);

    let nav = crate::media_store::short_id(&"tv-0");
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/show?id={nav}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let episodes = payload["seasons"][0]["episodes"].as_array().unwrap();
    assert_eq!(episodes.len(), 2);
    let numbers: Vec<u64> = episodes
        .iter()
        .map(|episode| episode["number"].as_u64().unwrap())
        .collect();
    assert_eq!(numbers, vec![1, 2]);
}

#[tokio::test]
async fn web_show_endpoint_rejects_unknown_ids_and_missing_id() {
    let fixture = tv_fixture();
    let missing = send(&fixture.app, Method::GET, "/api/web/show", Body::empty()).await;
    assert_eq!(missing.status(), StatusCode::BAD_REQUEST);
    let unknown = send(
        &fixture.app,
        Method::GET,
        "/api/web/show?id=zzzzzzz",
        Body::empty(),
    )
    .await;
    assert_eq!(unknown.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn show_card_href_and_show_page_agree_on_one_stable_id() {
    // The library card, the show page URL, and the page's ID chip all use
    // the show's stable identity; episode ids keep resolving to the same
    // show for old links.
    let fixture = tv_fixture();
    let root = fixture.root.join("media");
    let show_directory = root.join("Example Show");
    let expected_id =
        super::metadata_records::show_id_for(1, std::path::Path::new("Example Show"));
    let mut record = super::metadata_records::ShowRecord::new(
        expected_id.clone(),
        "Example Show".to_owned(),
    );
    record.tmdb_id = Some(4242);
    super::metadata_records::write_show_record(
        &fixture.state,
        1,
        &root,
        &show_directory,
        &record,
    )
    .unwrap();

    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/library?library=0",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let show = payload["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|item| item["title"] == "Example Show")
        .expect("the show card");
    assert!(
        show["href"].to_string().contains(&format!("id={expected_id}&")),
        "the card links the show by its stable id: {}",
        show["href"]
    );

    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/show?id={expected_id}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    assert_eq!(payload["show"]["id"], expected_id);

    // An episode id from an old link resolves to the same show.
    let episode_nav = crate::media_store::short_id("tv-0");
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/show?id={episode_nav}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    assert_eq!(payload["show"]["id"], expected_id);
}

#[tokio::test]
async fn web_show_endpoint_answers_season_info_from_the_show_metadata() {
    let fixture = tv_fixture();
    // The show record carries the per-season records and the canonical
    // episode facts the unified view renders.
    let root = fixture.root.join("media");
    let show_directory = root.join("Example Show");
    let mut record = super::metadata_records::ShowRecord::new(
        super::metadata_records::show_id_for(1, std::path::Path::new("Example Show")),
        "Example Show".to_owned(),
    );
    record.tmdb_id = Some(42);
    record.overview = "The show.".to_owned();
    let season = record.ensure_season(1);
    season.air_date = Some("2022-02-18".to_owned());
    season.overview = "The first season overview.".to_owned();
    let fact = record.ensure_episode(1, 1);
    fact.title = Some("Pilot".to_owned());
    fact.overview = Some("Episode one.".to_owned());
    fact.air_date = Some("2022-02-25".to_owned());
    fact.runtime = Some(42);
    super::metadata_records::write_show_record(
        &fixture.state,
        1,
        &root,
        &show_directory,
        &record,
    )
    .unwrap();

    let nav = crate::media_store::short_id(&"tv-0");
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/show?id={nav}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let season = &payload["seasons"][0];
    assert_eq!(season["description"], "The first season overview.");
    // The season-level air date wins over the episode air dates.
    assert_eq!(season["year"], "2022");
    let episode = &season["episodes"][0];
    assert_eq!(episode["overview"], "Episode one.");
    assert_eq!(episode["airDate"], "2022-02-25");
    assert_eq!(episode["runtime"], 42);
}

#[tokio::test]
async fn web_show_endpoint_derives_the_season_year_from_episode_air_dates() {
    let fixture = tv_fixture();
    // No season record: the season year falls back to the earliest episode
    // air date, and a season without a description stays null.
    let root = fixture.root.join("media");
    let show_directory = root.join("Example Show");
    let mut record = super::metadata_records::ShowRecord::new(
        super::metadata_records::show_id_for(1, std::path::Path::new("Example Show")),
        "Example Show".to_owned(),
    );
    record.tmdb_id = Some(42);
    record
        .ensure_episode(1, 1)
        .air_date = Some("2023-01-15".to_owned());
    record
        .ensure_episode(1, 2)
        .air_date = Some("2023-01-08".to_owned());
    super::metadata_records::write_show_record(
        &fixture.state,
        1,
        &root,
        &show_directory,
        &record,
    )
    .unwrap();

    let nav = crate::media_store::short_id(&"tv-0");
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/show?id={nav}"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let season = &payload["seasons"][0];
    assert_eq!(season["year"], "2023");
    assert!(season["description"].is_null());
}

#[tokio::test]
async fn web_show_endpoint_watch_then_unwatch_round_trips() {
    let fixture = tv_fixture();
    let nav = crate::media_store::short_id(&"tv-0");
    let media_key = "Example Show/Season 01/Example.Show.S01E01.Pilot.mkv";
    // The episode already has real playback progress before anything is
    // toggled.
    fixture
        .db
        .lock()
        .unwrap()
        .execute(
            "INSERT INTO watch_progress (user_id, media_key, position_ms, duration_ms, watched, hidden_from_continue, updated_at, finished_at) VALUES ('admin', ?1, 5000, 60000, 0, 0, 100, NULL)",
            [media_key],
        )
        .unwrap();

    let show_uri = format!("/api/web/show?id={nav}");
    let response = send(&fixture.app, Method::GET, &show_uri, Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let episode = payload["seasons"][0]["episodes"][0].as_object().unwrap().clone();
    assert_eq!(episode["watched"], false);
    assert!(episode["progress"].as_f64().unwrap() > 0.0);

    let post_action = |action: String| {
        let app = fixture.app.clone();
        let nav = nav.clone();
        async move {
            let response = app
                .oneshot(
                    Request::builder()
                        .method(Method::POST)
                        .uri("/web/watch-action")
                        .header(header::CONTENT_TYPE, "application/json")
                        .body(Body::from(
                            format!(r#"{{"id":"{nav}","action":"{action}"}}"#),
                        ))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::NO_CONTENT);
        }
    };

    post_action("watched".to_owned()).await;
    let response = send(&fixture.app, Method::GET, &show_uri, Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let episode = payload["seasons"][0]["episodes"][0].as_object().unwrap().clone();
    assert_eq!(episode["watched"], true);
    assert_eq!(episode["progress"].as_f64(), Some(1.0));

    post_action("unwatched".to_owned()).await;
    let response = send(&fixture.app, Method::GET, &show_uri, Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let payload: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    let episode = payload["seasons"][0]["episodes"][0].as_object().unwrap().clone();
    assert_eq!(episode["watched"], false);
    assert_eq!(episode["progress"].as_f64(), Some(0.0));
}

// ---------------------------------------------------------------------------
// Provider-mocked match tests: provider endpoints are redirected to a local
// wiremock server through the `#[cfg(test)]` override in providers::endpoint,
// so these tests assert provider behavior (mapping, fallbacks, persistence)
// without ever touching the network.
// ---------------------------------------------------------------------------

/// Provider URL overrides are process-wide: tests that redirect them run one
/// at a time and start from a clean override set. The returned guard clears
/// the overrides when the test ends so they can never leak into a later
/// test's URL-builder assertions or provider fetches.
static PROVIDER_MOCK_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct ProviderMockGuard(#[allow(dead_code)] tokio::sync::MutexGuard<'static, ()>);

impl Drop for ProviderMockGuard {
    fn drop(&mut self) {
        crate::net::clear_test_url_overrides();
    }
}

async fn provider_mock_context() -> ProviderMockGuard {
    let guard = PROVIDER_MOCK_LOCK.lock().await;
    crate::net::clear_test_url_overrides();
    ProviderMockGuard(guard)
}

fn audiobook_fixture_item_nav_id(fixture: &Fixture) -> String {
    let catalog = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);
    let item = &catalog.libraries[0].items[0];
    crate::media_store::short_id(&item.id)
}

#[tokio::test]
async fn book_match_search_maps_mocked_audible_results() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-match-audible-mock");
    let _guard = provider_mock_context().await;
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/1.0/catalog/products"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "products": [{
                "asin": "B0MOCKBOOK",
                "title": "The Mocked Tide",
                "authors": [{ "name": "Iris Vale" }],
                "narrators": [{ "name": "Nora Quinn" }],
                "runtime_length_min": 420,
                "release_date": "2024-05-01T00:00:00Z"
            }]
        })))
        .mount(&server)
        .await;
    crate::net::set_test_url_override(
        "https://api.audible.com",
        &server.uri(),
    );
    let nav_id = audiobook_fixture_item_nav_id(&fixture);
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/web/book-match/search?item_id={nav_id}&query=Mocked&provider=audible"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    let results = body["results"].as_array().expect("results array");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["title"], "The Mocked Tide");
    assert_eq!(results[0]["provider"], "audible");
    assert_eq!(results[0]["provider_id"], "B0MOCKBOOK");
    assert_eq!(
        results[0]["provider_url"],
        "https://www.audible.com/pd/B0MOCKBOOK"
    );
    assert_eq!(results[0]["authors"][0], "Iris Vale");
    assert_eq!(results[0]["narrators"][0], "Nora Quinn");
    assert_eq!(results[0]["published_year"], "2024");
    assert_eq!(results[0]["duration_minutes"], 420);
}

#[tokio::test]
async fn book_match_select_saves_a_mocked_audible_match() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-match-select-mock");
    let _guard = provider_mock_context().await;
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/books/B0MOCKBOOK"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "asin": "B0MOCKBOOK",
            "title": "The Mocked Tide",
            "authors": [{ "name": "Iris Vale" }],
            "releaseDate": "2024-05-01T00:00:00Z",
            "runtimeLengthMin": 420
        })))
        .mount(&server)
        .await;
    crate::net::set_test_url_override("https://api.audnex.us", &server.uri());
    let nav_id = audiobook_fixture_item_nav_id(&fixture);
    let body = serde_json::json!({
        "item_id": nav_id,
        "provider": "audible",
        "id": "B0MOCKBOOK",
    });
    let response = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/book-match/select")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    assert_eq!(body["success"], true);
    assert_eq!(body["title"], "The Mocked Tide");
    assert_eq!(body["provider"], "audible");
    assert_eq!(body["id"], "B0MOCKBOOK");
}

fn books_match_fixture(name: &str) -> (Fixture, std::path::PathBuf) {
    // The books catalog is a process-wide cache; serialize with the other
    // book tests. Callers must also hold provider_mock_context().
    let fixture = fixture();
    let books_dir = fixture.root.join(name);
    std::fs::create_dir_all(books_dir.join("Author")).unwrap();
    write_test_epub_named(
        &books_dir.join("Author/First Book.epub"),
        "First Book",
        "Author One",
    );
    add_books_library(&fixture, name, &books_dir);
    (fixture, books_dir)
}

#[tokio::test]
async fn book_match_search_google_fallback_uses_openlibrary_results() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let _guard = provider_mock_context().await;
    let (fixture, _books_dir) = books_match_fixture("match-books-fallback");
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/books/v1/volumes"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(
            serde_json::json!({ "totalItems": 0, "items": [] }),
        ))
        .mount(&server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/search.json"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "docs": [{
                "key": "/works/OL123W",
                "title": "The First Book",
                "author_name": ["Author One"],
                "first_publish_year": 2001
            }]
        })))
        .mount(&server)
        .await;
    crate::net::set_test_url_override(
        "https://www.googleapis.com",
        &server.uri(),
    );
    crate::net::set_test_url_override("https://openlibrary.org", &server.uri());
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog
        .find(1, "Author/First Book.epub")
        .expect("book in catalog");
    let response = send(
        &fixture.app,
        Method::GET,
        &format!(
            "/web/book-match/search?item_id={}&query=First%20Book&provider=google",
            book.id
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    assert_eq!(body["provider"], "openlibrary");
    assert_eq!(
        body["warning"],
        "Google Books returned no results; showing Open Library results instead."
    );
    let results = body["results"].as_array().expect("results array");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["title"], "The First Book");
    assert_eq!(results[0]["provider_id"], "/works/OL123W");
}

#[tokio::test]
async fn book_match_search_google_error_warns_when_both_providers_empty() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let _guard = provider_mock_context().await;
    let (fixture, _books_dir) = books_match_fixture("match-books-ratelimit");
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/books/v1/volumes"))
        .respond_with(wiremock::ResponseTemplate::new(429))
        .mount(&server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/search.json"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(
            serde_json::json!({ "docs": [] }),
        ))
        .mount(&server)
        .await;
    crate::net::set_test_url_override(
        "https://www.googleapis.com",
        &server.uri(),
    );
    crate::net::set_test_url_override("https://openlibrary.org", &server.uri());
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog
        .find(1, "Author/First Book.epub")
        .expect("book in catalog");
    let response = send(
        &fixture.app,
        Method::GET,
        &format!(
            "/web/book-match/search?item_id={}&query=First%20Book&provider=google",
            book.id
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    // A rate-limited Google keeps its provider and explains the empty results.
    assert_eq!(body["provider"], "google");
    assert_eq!(
        body["warning"],
        "Google Books returned no results. It may be rate-limited; try Open Library or another provider."
    );
    assert_eq!(body["results"].as_array().unwrap().len(), 0);
}

#[tokio::test]
async fn book_match_search_maps_mocked_google_results() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let _guard = provider_mock_context().await;
    let (fixture, _books_dir) = books_match_fixture("match-books-google");
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/books/v1/volumes"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "totalItems": 1,
            "items": [{
                "id": "MOCKVOL2",
                "volumeInfo": {
                    "title": "The Mocked Harbor",
                    "authors": ["Nora Vale"],
                    "publishedDate": "2019-03-05"
                }
            }]
        })))
        .mount(&server)
        .await;
    crate::net::set_test_url_override(
        "https://www.googleapis.com",
        &server.uri(),
    );
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog
        .find(1, "Author/First Book.epub")
        .expect("book in catalog");
    let response = send(
        &fixture.app,
        Method::GET,
        &format!(
            "/web/book-match/search?item_id={}&query=Mocked&provider=google",
            book.id
        ),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    // Non-empty Google results mean no fallback and no warning.
    assert_eq!(body["provider"], "google");
    assert!(body["warning"].is_null());
    let results = body["results"].as_array().expect("results array");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["title"], "The Mocked Harbor");
    assert_eq!(results[0]["provider"], "google");
    assert_eq!(results[0]["provider_id"], "MOCKVOL2");
    assert_eq!(results[0]["authors"][0], "Nora Vale");
    assert_eq!(results[0]["published_year"], "2019");
}

#[tokio::test]
async fn book_match_select_saves_a_mocked_ebook_match() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let _guard = provider_mock_context().await;
    let (fixture, _books_dir) = books_match_fixture("match-books-select");
    let server = wiremock::MockServer::start().await;
    // No imageLinks: the match has no cover_url, so persistence stays local.
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/books/v1/volumes/MOCKVOL1"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": "MOCKVOL1",
            "volumeInfo": {
                "title": "The Mocked Harbor",
                "authors": ["Nora Vale"],
                "publishedDate": "2019-03-05",
                "description": "A mocked description."
            }
        })))
        .mount(&server)
        .await;
    crate::net::set_test_url_override(
        "https://www.googleapis.com",
        &server.uri(),
    );
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog
        .find(1, "Author/First Book.epub")
        .expect("book in catalog");
    let body = serde_json::json!({
        "item_id": book.id,
        "provider": "google",
        "id": "MOCKVOL1",
    });
    let response = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/book-match/select")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    assert_eq!(body["ok"], true);
    assert_eq!(body["title"], "The Mocked Harbor");
    // The match must be persisted to the book's sidecar.
    let sidecar = crate::books::metadata::sidecar_dir(&fixture.state, &book)
        .join("metadata.json");
    let saved: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&sidecar).expect("sidecar metadata.json written"),
    )
    .unwrap();
    assert_eq!(saved["title"], "The Mocked Harbor");
    assert_eq!(saved["matchManual"], true);
    assert_eq!(saved["matchProvider"], "google");
    assert_eq!(saved["matchProviderId"], "MOCKVOL1");
}

#[tokio::test]
async fn book_match_select_keeps_embedded_author_when_provider_has_none() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let _guard = provider_mock_context().await;
    let (fixture, _books_dir) = books_match_fixture("match-books-keep-embedded-author");
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog
        .find(1, "Author/First Book.epub")
        .expect("book in catalog")
        .clone();
    let sidecar =
        crate::books::metadata::sidecar_dir(&fixture.state, &book).join("metadata.json");
    let before: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&sidecar).unwrap()).unwrap();
    assert_eq!(before["authors"], serde_json::json!(["Author One"]));

    // The provider record supplies a title but no authors (the Open Library
    // lookup bug that wiped embedded authors): the manual match must keep the
    // EPUB's author while overriding the title it does provide.
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/books/v1/volumes/MOCKVOL_NOAUTHOR"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": "MOCKVOL_NOAUTHOR",
            "volumeInfo": {
                "title": "The Mocked Harbor"
            }
        })))
        .mount(&server)
        .await;
    crate::net::set_test_url_override("https://www.googleapis.com", &server.uri());
    let body = serde_json::json!({
        "item_id": book.id,
        "provider": "google",
        "id": "MOCKVOL_NOAUTHOR",
    });
    let response = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/book-match/select")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let saved: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&sidecar).expect("sidecar metadata.json written"),
    )
    .unwrap();
    assert_eq!(saved["title"], "The Mocked Harbor");
    assert_eq!(
        saved["authors"],
        serde_json::json!(["Author One"]),
        "manual match erased the EPUB's embedded author"
    );
    assert_eq!(saved["matchManual"], true);
    assert_eq!(saved["matchProvider"], "google");
}

#[tokio::test]
async fn book_match_select_saves_openlibrary_authors_and_genres() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    let _guard = provider_mock_context().await;
    let (fixture, _books_dir) = books_match_fixture("match-books-openlibrary-select");
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/works/OL453670W.json"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "title": "The Mocked Rites",
            "authors": [{ "author": { "key": "/authors/OL25712A" } }],
            "subjects": ["Fantasy", "series:The Mocked Saga"],
            "first_publish_date": "1987",
            "description": "A mocked Open Library work."
        })))
        .mount(&server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/works/OL453670W/editions.json"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "entries": []
        })))
        .mount(&server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/authors/OL25712A.json"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "name": "Terry Pratchett"
        })))
        .mount(&server)
        .await;
    crate::net::set_test_url_override("https://openlibrary.org", &server.uri());
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = catalog
        .find(1, "Author/First Book.epub")
        .expect("book in catalog");
    let body = serde_json::json!({
        "item_id": book.id,
        "provider": "openlibrary",
        "id": "/works/OL453670W",
    });
    let response = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/book-match/select")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let sidecar = crate::books::metadata::sidecar_dir(&fixture.state, &book).join("metadata.json");
    let saved: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&sidecar).expect("sidecar metadata.json written"),
    )
    .unwrap();
    assert_eq!(saved["authors"], serde_json::json!(["Terry Pratchett"]));
    assert_eq!(saved["genres"], serde_json::json!(["Fantasy"]));
    assert_eq!(saved["matchProvider"], "openlibrary");
    assert_eq!(saved["matchManual"], true);
}

// ---------------------------------------------------------------------------
// TMDB (movie/TV) match mocks: /web/tv-match/* through the same seam.
// ---------------------------------------------------------------------------

fn tmdb_match_fixture() -> Fixture {
    let fixture = fixture();
    fixture
        .config
        .lock()
        .unwrap()
        .tmdb_bearer_token = Some("mock-tmdb-token".to_owned());
    fixture
}

#[tokio::test]
async fn tv_match_search_maps_mocked_tmdb_movie_results() {
    let _guard = provider_mock_context().await;
    crate::plex::api::reset_gated_metadata_scan_cooldown();
    let fixture = tmdb_match_fixture();
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/3/search/movie"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "total_results": 1,
            "results": [{
                "id": 550,
                "title": "Fight Mockbook",
                "release_date": "1999-10-15",
                "overview": "A mocked overview.",
                "poster_path": null
            }]
        })))
        .mount(&server)
        .await;
    crate::net::set_test_url_override("https://api.themoviedb.org", &server.uri());
    let response = send(
        &fixture.app,
        Method::GET,
        "/web/tv-match/search?library=0&path=Demo.mkv&query=Fight",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    let results = body["results"].as_array().expect("results array");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["id"], 550);
    assert_eq!(results[0]["title"], "Fight Mockbook");
    // Movie results map release_date into the shared first_air_date field.
    assert_eq!(results[0]["first_air_date"], "1999-10-15");
    assert_eq!(results[0]["overview"], "A mocked overview.");
}

#[tokio::test]
async fn tv_match_search_maps_mocked_tmdb_tv_results() {
    let _guard = provider_mock_context().await;
    let fixture = tv_fixture();
    fixture
        .config
        .lock()
        .unwrap()
        .tmdb_bearer_token = Some("mock-tmdb-token".to_owned());
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/3/search/tv"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "results": [{
                "id": 770,
                "name": "Gomorrah Mockwork",
                "first_air_date": "2008-01-20",
                "overview": "A mocked TV overview.",
                "poster_path": null
            }]
        })))
        .mount(&server)
        .await;
    crate::net::set_test_url_override("https://api.themoviedb.org", &server.uri());
    let response = send(
        &fixture.app,
        Method::GET,
        "/web/tv-match/search?library=0&path=Example%20Show&query=Gomorrah",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    let results = body["results"].as_array().expect("results array");
    assert_eq!(results.len(), 1);
    assert_eq!(results[0]["id"], 770);
    // TV results map name into title and keep first_air_date.
    assert_eq!(results[0]["title"], "Gomorrah Mockwork");
    assert_eq!(results[0]["first_air_date"], "2008-01-20");
}

#[tokio::test]
async fn tv_match_select_saves_a_mocked_movie_match() {
    let _guard = provider_mock_context().await;
    crate::plex::api::reset_gated_metadata_scan_cooldown();
    let fixture = tmdb_match_fixture();
    let server = wiremock::MockServer::start().await;
    // No poster_path/backdrop_path: the artwork step stays local, keeping
    // the test hermetic.
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/3/movie/550"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "id": 550,
            "title": "Fight Mockbook",
            "release_date": "1999-10-15",
            "overview": "A mocked overview."
        })))
        .mount(&server)
        .await;
    crate::net::set_test_url_override("https://api.themoviedb.org", &server.uri());
    let body = serde_json::json!({
        "library": 0,
        "path": "Demo.mkv",
        "tmdb_id": 550,
    });
    let response = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/tv-match/select")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    assert_eq!(body["ok"], true);
    // The match must be persisted as a sidecar under the media folder.
    let persisted = std::fs::read_dir(fixture.root.join("media/.hbgr"))
        .expect("sidecar directory exists")
        .flatten()
        .filter_map(|entry| std::fs::read_to_string(entry.path()).ok())
        .any(|contents| contents.contains("Fight Mockbook"));
    assert!(persisted, "matched metadata was not persisted to the sidecar");
}

#[tokio::test]
async fn tv_match_search_reports_tmdb_error_status() {
    let _guard = provider_mock_context().await;
    crate::plex::api::reset_gated_metadata_scan_cooldown();
    let fixture = tmdb_match_fixture();
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/3/search/movie"))
        .respond_with(wiremock::ResponseTemplate::new(401))
        .mount(&server)
        .await;
    crate::net::set_test_url_override("https://api.themoviedb.org", &server.uri());
    let response = send(
        &fixture.app,
        Method::GET,
        "/web/tv-match/search?library=0&path=Demo.mkv&query=Fight",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_GATEWAY);
    let body: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    assert_eq!(body["error"], "TMDB returned 401 Unauthorized");
}

// ---------------------------------------------------------------------------
// Server registration/claim: the whole Plex sign-in -> claim -> publish ->
// verify flow runs against a local wiremock server through the `net::endpoint`
// seam, so the @rules.plex.plex_registration contract (success only with a
// usable published connection; a rejected PIN or missing connection is not
// success; disconnect and reconnect work) is covered end to end without
// touching the network.
// ---------------------------------------------------------------------------

/// Start a mock server and redirect every Plex cloud host to it. Callers
/// must hold `provider_mock_context()` first.
async fn plex_cloud_mock() -> wiremock::MockServer {
    let server = wiremock::MockServer::start().await;
    for prefix in [
        "https://clients.plex.tv",
        "https://servers.plex.tv",
        "https://pubsub.plex.tv",
        "https://plex.tv",
    ] {
        crate::net::set_test_url_override(prefix, &server.uri());
    }
    server
}

/// A published server resource for the machine identifier. With `local` the
/// server has a usable local connection; without it only a remote one, which
/// must never count as a successful registration.
fn plex_mock_resources(machine_identifier: &str, local: bool) -> serde_json::Value {
    let local_address = if local { "127.0.0.1" } else { "10.0.0.9" };
    serde_json::json!([{
        "clientIdentifier": machine_identifier,
        "name": "harbinger",
        "provides": "server",
        "accessToken": "srv-mock-token",
        "connections": [
            {
                "address": local_address,
                "port": 32400,
                "protocol": "http",
                "local": local,
                "uri": format!("http://{local_address}:32400")
            },
            {
                "address": "10.0.0.5",
                "port": 32400,
                "protocol": "https",
                "local": false,
                "uri": "https://10-0-0-5.abc123def456.plex.direct:32400"
            }
        ]
    }])
}

/// Mount the mocked Plex cloud backend for the sign-in -> claim -> publish ->
/// verify flow. The certificate subject endpoint answers 500 on purpose so
/// the run exercises the documented HTTP fallback: registration still
/// succeeds and the TLS error is only recorded.
async fn mount_mocked_plex_cloud(
    server: &wiremock::MockServer,
    resources: serde_json::Value,
) {
    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::path("/api/v2/pins"))
        .respond_with(
            wiremock::ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"id": 42, "code": "MOCK1234"})),
        )
        .mount(server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/api/v2/pins/42"))
        .respond_with(
            wiremock::ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"authToken": "account-token"})),
        )
        .mount(server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/api/claim/token.json"))
        .respond_with(
            wiremock::ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"token": "claim-mock-token"})),
        )
        .mount(server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::path("/api/claim/exchange"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_string(
            "<Server><name>harbinger</name><authentication-token>srv-mock-token</authentication-token><username>sunrock</username></Server>",
        ))
        .mount(server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path_regex(
            "/api/v2/devices/[^/]+/certificate/subject",
        ))
        .respond_with(wiremock::ResponseTemplate::new(500))
        .mount(server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::path("/servers.xml"))
        .respond_with(wiremock::ResponseTemplate::new(200))
        .mount(server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("PUT"))
        .and(wiremock::matchers::path_regex("/devices/[^/]+"))
        .respond_with(wiremock::ResponseTemplate::new(200))
        .mount(server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/api/v2/resources"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(resources))
        .mount(server)
        .await;
}

fn plex_registration_state(fixture: &Fixture) -> (Option<String>, bool, Option<String>) {
    fixture
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT plex_account_token, claimed, plex_last_error FROM server_identity WHERE id = 1",
            [],
            |row| {
                Ok((
                    row.get::<_, Option<String>>(0)?,
                    row.get::<_, bool>(1)?,
                    row.get::<_, Option<String>>(2)?,
                ))
            },
        )
        .unwrap()
}

#[tokio::test]
async fn plex_sign_in_completes_a_mocked_claim_and_persists_registration() {
    let _guard = provider_mock_context().await;
    let fixture = fixture();
    let machine = fixture.state.machine_identifier.to_string();
    let server = plex_cloud_mock().await;
    mount_mocked_plex_cloud(&server, plex_mock_resources(&machine, true)).await;
    let response = send(&fixture.app, Method::GET, "/settings/plex/start", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let location = response
        .headers()
        .get(header::LOCATION)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    assert!(
        location.contains("code=MOCK1234"),
        "auth URL carries the PIN code: {location}"
    );
    assert!(
        location.contains("pin_id%3D42"),
        "callback targets the created PIN: {location}"
    );
    let response = send(&fixture.app, Method::GET, "/settings/plex/status", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    assert_eq!(body["authorized"], true);
    assert_eq!(
        body["claimed"], true,
        "a usable local connection is a successful registration: {body}"
    );
    let (token, claimed, error) = plex_registration_state(&fixture);
    assert_eq!(token.as_deref(), Some("srv-mock-token"));
    assert!(claimed);
    // The certificate endpoint fails in this mock, so the HTTP fallback error
    // is recorded without blocking registration.
    assert!(
        error.as_deref().is_some_and(|message| message.contains("certificate")),
        "the TLS fallback error is surfaced: {error:?}"
    );
    let pins: i64 = fixture
        .db
        .lock()
        .unwrap()
        .query_row("SELECT COUNT(*) FROM plex_auth WHERE id = 42", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(pins, 0, "the consumed PIN is deleted");
    let requests = server.received_requests().await.unwrap_or_default();
    assert!(
        requests.iter().any(|request| {
            request.method.as_str() == "PUT" && request.url.path().starts_with("/devices/")
        }),
        "the device announce published the connection URLs"
    );
    assert!(
        requests.iter().any(|request| {
            request.method.as_str() == "POST" && request.url.path() == "/servers.xml"
        }),
        "the server registration ran"
    );
}

#[tokio::test]
async fn plex_sign_in_with_a_rejected_pin_is_not_a_registration() {
    let _guard = provider_mock_context().await;
    let fixture = fixture();
    let server = plex_cloud_mock().await;
    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::path("/api/v2/pins"))
        .respond_with(
            wiremock::ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"id": 43, "code": "MOCKEXPI"})),
        )
        .mount(&server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/api/v2/pins/43"))
        .respond_with(
            wiremock::ResponseTemplate::new(404)
                .set_body_json(serde_json::json!({"error": "PIN not found"})),
        )
        .mount(&server)
        .await;
    let response = send(&fixture.app, Method::GET, "/settings/plex/start", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let response = send(&fixture.app, Method::GET, "/settings/plex/status", Body::empty()).await;
    assert_eq!(
        response.status(),
        StatusCode::NOT_FOUND,
        "a PIN 404 is not a successful registration"
    );
    let body: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    assert_eq!(body["authorized"], false);
    let (token, claimed, _) = plex_registration_state(&fixture);
    assert_eq!(token, None);
    assert!(!claimed);
}

#[tokio::test]
async fn plex_claim_without_a_usable_local_connection_reports_failure() {
    let _guard = provider_mock_context().await;
    let fixture = fixture();
    let machine = fixture.state.machine_identifier.to_string();
    let server = plex_cloud_mock().await;
    mount_mocked_plex_cloud(&server, plex_mock_resources(&machine, false)).await;
    let response = send(&fixture.app, Method::GET, "/settings/plex/start", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let response = send(&fixture.app, Method::GET, "/settings/plex/status", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    assert_eq!(body["authorized"], true);
    assert_eq!(
        body["claimed"],
        false,
        "a resource list without a usable local connection is not success: {body}"
    );
    assert!(
        body["error"]
            .as_str()
            .is_some_and(|error| error.contains("usable local")),
        "the failure explains itself: {body}"
    );
    let (_, claimed, _) = plex_registration_state(&fixture);
    assert!(!claimed);
}

#[tokio::test]
async fn plex_client_claim_redeems_the_supplied_claim_code() {
    let _guard = provider_mock_context().await;
    let fixture = fixture();
    let machine = fixture.state.machine_identifier.to_string();
    let server = plex_cloud_mock().await;
    mount_mocked_plex_cloud(&server, plex_mock_resources(&machine, true)).await;
    // A Plex client obtains a claim code bound to its signed-in account and
    // POSTs it here (measured from app.plex.tv); redeeming that exact code
    // is what associates the server with the account (rex's `do_claim`).
    let response = send(
        &fixture.app,
        Method::POST,
        "/myplex/claim?token=claim-client-supplied",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_string(response).await;
    assert!(
        body.contains("authToken=\"srv-mock-token\""),
        "the claim response carries the exchanged server token: {body}"
    );
    let (token, claimed, _) = plex_registration_state(&fixture);
    assert_eq!(token.as_deref(), Some("srv-mock-token"));
    assert!(claimed, "a client-supplied claim redeems as claimed");
    let requests = server.received_requests().await.unwrap_or_default();
    let paths = requests
        .iter()
        .map(|request| format!("{} {}", request.method.as_str(), request.url.path()))
        .collect::<Vec<_>>();
    assert!(
        requests.iter().any(|request| {
            request.method.as_str() == "POST"
                && request.url.path() == "/api/claim/exchange"
                && request.url.query().is_some_and(|query| {
                    query
                        .split('&')
                        .any(|pair| pair == "token=claim-client-supplied")
                })
        }),
        "the supplied claim code was exchanged with plex.tv: {paths:?}"
    );
    // A self-issued claim code does not bind the server to the client's
    // account, so the handler must not request one.
    assert!(
        !requests.iter().any(|request| {
            request.method.as_str() == "GET" && request.url.path() == "/api/claim/token.json"
        }),
        "no replacement claim code was self-issued: {paths:?}"
    );
}

#[tokio::test]
async fn plex_settings_claim_redeems_a_pasted_claim_code() {
    let _guard = provider_mock_context().await;
    let fixture = fixture();
    let machine = fixture.state.machine_identifier.to_string();
    let server = plex_cloud_mock().await;
    mount_mocked_plex_cloud(&server, plex_mock_resources(&machine, true)).await;
    // The operator pastes a claim code from plex.tv/claim into the settings
    // UI; the route redeems exactly that code through the shared helper.
    let response = send_async_form(
        &fixture.app,
        Method::POST,
        "/settings/plex/claim",
        "claim_code=claim-pasted-code",
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let (token, claimed, _) = plex_registration_state(&fixture);
    assert_eq!(token.as_deref(), Some("srv-mock-token"));
    assert!(claimed, "a pasted claim code claims the server");
    let requests = server.received_requests().await.unwrap_or_default();
    assert!(
        requests.iter().any(|request| {
            request.method.as_str() == "POST"
                && request.url.path() == "/api/claim/exchange"
                && request.url.query().is_some_and(|query| {
                    query
                        .split('&')
                        .any(|pair| pair == "token=claim-pasted-code")
                })
        }),
        "the pasted claim code was exchanged with plex.tv"
    );
    assert!(
        !requests.iter().any(|request| {
            request.method.as_str() == "GET" && request.url.path() == "/api/claim/token.json"
        }),
        "no replacement claim code was self-issued"
    );
}

#[tokio::test]
async fn plex_settings_claim_with_an_empty_code_is_rejected() {
    let _guard = provider_mock_context().await;
    let fixture = fixture();
    let server = plex_cloud_mock().await;
    let response = send_async_form(
        &fixture.app,
        Method::POST,
        "/settings/plex/claim",
        "claim_code=%20",
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = body_string(response).await;
    assert!(
        body.contains("claim code"),
        "the rejection explains itself: {body}"
    );
    let (_, claimed, _) = plex_registration_state(&fixture);
    assert!(!claimed, "an empty code claims nothing");
    let requests = server.received_requests().await.unwrap_or_default();
    assert!(
        requests.is_empty(),
        "an empty code never reaches plex.tv: {:?}",
        requests
            .iter()
            .map(|request| request.url.path().to_string())
            .collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn plex_settings_claim_with_a_rejected_code_reports_failure() {
    let _guard = provider_mock_context().await;
    let fixture = fixture();
    let server = plex_cloud_mock().await;
    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::path("/api/claim/exchange"))
        .respond_with(wiremock::ResponseTemplate::new(401).set_body_string("invalid claim"))
        .mount(&server)
        .await;
    let response = send_async_form(
        &fixture.app,
        Method::POST,
        "/settings/plex/claim",
        "claim_code=claim-bad-code",
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = body_string(response).await;
    assert!(
        body.contains("rejected"),
        "the failure explains itself: {body}"
    );
    let (_, claimed, _) = plex_registration_state(&fixture);
    assert!(!claimed, "a rejected code leaves the server unclaimed");
}

#[tokio::test]
async fn plex_settings_claim_persists_the_exchange_owner_username() {
    let _guard = provider_mock_context().await;
    let fixture = fixture();
    let machine = fixture.state.machine_identifier.to_string();
    let server = plex_cloud_mock().await;
    mount_mocked_plex_cloud(&server, plex_mock_resources(&machine, true)).await;
    let response = send_async_form(
        &fixture.app,
        Method::POST,
        "/settings/plex/claim",
        "claim_code=claim-owner-test",
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let owner: Option<String> = fixture
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT plex_owner_name FROM server_identity WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(
        owner.as_deref(),
        Some("sunrock"),
        "the exchange answer's username is persisted like rex's claim state"
    );
}

#[tokio::test]
async fn plex_server_info_reports_the_claim_fields() {
    let _guard = provider_mock_context().await;
    let fixture = fixture();
    // Unclaimed: a real PMS answers "none" and carries no owner username.
    for path in ["/media/providers", "/?X-Plex-Product=Plex%20Test"] {
        let response = send(&fixture.app, Method::GET, path, Body::empty()).await;
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        let body: serde_json::Value =
            serde_json::from_str(&body_string(response).await).unwrap();
        let container = &body["MediaContainer"];
        assert_eq!(container["myPlexSigninState"], "none", "{path}");
        assert_eq!(container["myPlexSubscription"], true, "{path}");
        assert!(
            container.get("myPlexUsername").is_none(),
            "{path} omits the username while unclaimed"
        );
    }
    // Claimed with a persisted owner: "ok" and the username.
    fixture
        .db
        .lock()
        .unwrap()
        .execute(
            "UPDATE server_identity SET claimed = 1, plex_owner_name = 'sunrock' WHERE id = 1",
            [],
        )
        .unwrap();
    for path in ["/media/providers", "/?X-Plex-Product=Plex%20Test"] {
        let response = send(&fixture.app, Method::GET, path, Body::empty()).await;
        let body: serde_json::Value =
            serde_json::from_str(&body_string(response).await).unwrap();
        let container = &body["MediaContainer"];
        assert_eq!(container["myPlexSigninState"], "ok", "{path}");
        assert_eq!(container["myPlexUsername"], "sunrock", "{path}");
    }
    // Claimed without a stored owner: the field is omitted, not empty.
    fixture
        .db
        .lock()
        .unwrap()
        .execute(
            "UPDATE server_identity SET plex_owner_name = NULL WHERE id = 1",
            [],
        )
        .unwrap();
    let response = send(&fixture.app, Method::GET, "/media/providers", Body::empty()).await;
    let body: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    assert!(
        body["MediaContainer"].get("myPlexUsername").is_none(),
        "an unknown owner omits the username"
    );
}

#[tokio::test]
async fn plex_claim_fetches_and_persists_the_account_feature_uuids() {
    let _guard = provider_mock_context().await;
    let fixture = fixture();
    let machine = fixture.state.machine_identifier.to_string();
    let server = plex_cloud_mock().await;
    mount_mocked_plex_cloud(&server, plex_mock_resources(&machine, true)).await;
    // rex's `fetch_features`: the claim run reads the account's feature UUIDs
    // from plex.tv and keeps them for the ownerFeatures string.
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/api/v2/features"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_string(
            r#"<?xml version="1.0"?><MediaContainer><feature uuid="bbb-uuid"/><feature uuid="aaa-uuid"/><feature uuid="bbb-uuid"/></MediaContainer>"#,
        ))
        .mount(&server)
        .await;
    let response = send_async_form(
        &fixture.app,
        Method::POST,
        "/settings/plex/claim",
        "claim_code=claim-features-test",
    )
    .await;
    assert_eq!(response.status(), StatusCode::NO_CONTENT);
    let features: Option<String> = fixture
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT plex_owner_features FROM server_identity WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(
        features.as_deref(),
        Some("aaa-uuid,bbb-uuid"),
        "the account UUIDs are persisted sorted and deduped"
    );
}

#[tokio::test]
async fn plex_owner_features_report_the_named_defaults_and_account_uuids() {
    let _guard = provider_mock_context().await;
    let fixture = fixture();
    // Unclaimed: the named defaults, sorted.
    let response = send(&fixture.app, Method::GET, "/media/providers", Body::empty()).await;
    let body: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    let features = body["MediaContainer"]["ownerFeatures"]
        .as_str()
        .unwrap()
        .to_owned();
    let values: Vec<&str> = features.split(',').collect();
    assert!(
        values.contains(&"session_kick")
            && values.contains(&"collections")
            && values.contains(&"pass"),
        "{features}"
    );
    let mut sorted = values.clone();
    sorted.sort();
    assert_eq!(values, sorted, "ownerFeatures is sorted: {features}");
    // Claimed with stored UUIDs: merged, sorted, deduped — on `/` too.
    fixture
        .db
        .lock()
        .unwrap()
        .execute(
            "UPDATE server_identity SET claimed = 1, plex_owner_features = 'aaa-uuid,zzz-uuid' WHERE id = 1",
            [],
        )
        .unwrap();
    let response = send(
        &fixture.app,
        Method::GET,
        "/?X-Plex-Product=Plex%20Test",
        Body::empty(),
    )
    .await;
    let body: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    let features = body["MediaContainer"]["ownerFeatures"]
        .as_str()
        .unwrap()
        .to_owned();
    let values: Vec<&str> = features.split(',').collect();
    assert!(
        values.contains(&"aaa-uuid") && values.contains(&"zzz-uuid"),
        "{features}"
    );
    let mut sorted = values.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(values, sorted, "the merged list stays sorted: {features}");
}

#[tokio::test]
async fn plex_myplex_account_follows_the_claim() {
    let _guard = provider_mock_context().await;
    let fixture = fixture();
    let response = send(&fixture.app, Method::GET, "/myplex/account", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    let account = &body["MyPlex"];
    assert_eq!(account["signInState"], "none", "unclaimed answers none");
    assert!(
        account["username"].is_null(),
        "rex answers an explicit null username while unclaimed: {account}"
    );
    assert_eq!(account["subscriptionState"], "Active");
    assert_eq!(account["subscriptionActive"], true);
    assert!(
        account["subscriptionFeatures"]
            .as_str()
            .unwrap()
            .contains("session_kick"),
        "subscriptionFeatures is the ownerFeatures string: {account}"
    );
    fixture
        .db
        .lock()
        .unwrap()
        .execute("UPDATE server_identity SET claimed = 1 WHERE id = 1", [])
        .unwrap();
    let response = send(&fixture.app, Method::GET, "/myplex/account", Body::empty()).await;
    let body: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    assert_eq!(body["MyPlex"]["signInState"], "ok");
}

#[tokio::test]
async fn plex_myplex_account_sign_in_put_marks_the_server_claimable() {
    let _guard = provider_mock_context().await;
    let fixture = fixture();
    fixture
        .db
        .lock()
        .unwrap()
        .execute(
            "UPDATE server_identity SET claimed = 1, plex_owner_name = 'sunrock' WHERE id = 1",
            [],
        )
        .unwrap();
    // Plex Web's signInServer flow PUTs the account credentials here; a 405
    // fails the only client path that sets myPlexSigninState="ok" and leaves
    // the settings page claiming the server is unclaimed. The real PMS
    // (server.py, per rex) checks no verb on this route.
    let response = send(
        &fixture.app,
        Method::PUT,
        "/myplex/account?username=user%40example.com&password=secret",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    // The client's CloudAccountModel reads the MyPlex root; signInState must
    // not be "invalid" or the sign-in flow rejects it.
    assert_eq!(body["MyPlex"]["signInState"], "ok");
    assert_eq!(body["MyPlex"]["username"], "sunrock");
    assert_eq!(body["MyPlex"]["mappingState"], "mapped");
    assert_eq!(body["MyPlex"]["subscriptionActive"], true);
}

#[tokio::test]
async fn plex_disconnect_revokes_the_device_and_clears_registration() {
    let _guard = provider_mock_context().await;
    let fixture = fixture();
    let machine = fixture.state.machine_identifier.to_string();
    fixture
        .db
        .lock()
        .unwrap()
        .execute(
            "UPDATE server_identity SET plex_account_token = 'srv-token', claimed = 1, plex_last_error = 'stale', plex_owner_name = 'sunrock' WHERE id = 1",
            [],
        )
        .unwrap();
    let server = plex_cloud_mock().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/devices.xml"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_string(format!(
            "<MediaContainer><Device id=\"777\" clientIdentifier=\"{machine}\" name=\"harbinger\"/></MediaContainer>"
        )))
        .mount(&server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("DELETE"))
        .and(wiremock::matchers::path("/devices/777.xml"))
        .respond_with(wiremock::ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let response =
        send_async_form(&fixture.app, Method::POST, "/settings/plex/disconnect", "").await;
    assert!(
        response.status().is_success() || response.status() == StatusCode::SEE_OTHER,
        "disconnect succeeds: {}",
        response.status()
    );
    let (token, claimed, error) = plex_registration_state(&fixture);
    assert_eq!(token, None, "the account token is cleared");
    assert!(!claimed, "the claimed flag is cleared");
    assert_eq!(error, None, "the stale error is cleared");
    let owner: Option<String> = fixture
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT plex_owner_name FROM server_identity WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(
        owner, None,
        "the owner username is cleared with the claim, like rex's dropped claim state"
    );
    let requests = server.received_requests().await.unwrap_or_default();
    assert!(
        requests.iter().any(|request| {
            request.method.as_str() == "DELETE" && request.url.path() == "/devices/777.xml"
        }),
        "the device was revoked with Plex before local state was cleared"
    );
}

#[tokio::test]
async fn plex_reconnect_after_disconnect_claims_again() {
    let _guard = provider_mock_context().await;
    let fixture = fixture();
    let machine = fixture.state.machine_identifier.to_string();
    fixture
        .db
        .lock()
        .unwrap()
        .execute(
            "UPDATE server_identity SET plex_account_token = 'srv-token', claimed = 1 WHERE id = 1",
            [],
        )
        .unwrap();
    let server = plex_cloud_mock().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/devices.xml"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_string(format!(
            "<MediaContainer><Device id=\"777\" clientIdentifier=\"{machine}\" name=\"harbinger\"/></MediaContainer>"
        )))
        .mount(&server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("DELETE"))
        .and(wiremock::matchers::path("/devices/777.xml"))
        .respond_with(wiremock::ResponseTemplate::new(200))
        .mount(&server)
        .await;
    let response =
        send_async_form(&fixture.app, Method::POST, "/settings/plex/disconnect", "").await;
    assert!(response.status().is_success() || response.status() == StatusCode::SEE_OTHER);
    let (token, claimed, _) = plex_registration_state(&fixture);
    assert_eq!(token, None);
    assert!(!claimed);
    // A full sign-in + claim run re-registers the server after the disconnect.
    mount_mocked_plex_cloud(&server, plex_mock_resources(&machine, true)).await;
    let response = send(&fixture.app, Method::GET, "/settings/plex/start", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    let response = send(&fixture.app, Method::GET, "/settings/plex/status", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    assert_eq!(body["claimed"], true, "reconnect re-claims the server: {body}");
    let (token, claimed, _) = plex_registration_state(&fixture);
    assert_eq!(token.as_deref(), Some("srv-mock-token"));
    assert!(claimed);
}

// ---------------------------------------------------------------------------
// Plex certificate rotation tests: plex.tv can rotate a device's plex.direct
// subject server-side, so `ensure_certificate` verifies the installed
// certificate against the subject endpoint on every pass and reissues on a
// mismatch (measured against servers.plex.tv; ether's CertManager.Ensure runs
// the same check). A stale certificate fails Plex clients' plex.direct TLS
// connections, which leaves the web app rendering the server unclaimed even
// though the claim itself succeeded.
// ---------------------------------------------------------------------------

/// A temp certificate directory holding a plex.direct certificate for `hash`,
/// self-signed with its own key so `PlexTls::load` accepts the pair. The
/// state file records a fresh issuance so only the subject check can trigger
/// a renewal.
fn installed_plex_certificate(hash: &str) -> (tempfile::TempDir, PlexTls) {
    let directory = tempfile::tempdir().unwrap();
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_RSA_SHA256).unwrap();
    let mut params = rcgen::CertificateParams::default();
    let mut name = rcgen::DistinguishedName::new();
    name.push(rcgen::DnType::CommonName, format!("*.{hash}.plex.direct"));
    params.distinguished_name = name;
    let certificate = params.self_signed(&key).unwrap();
    std::fs::write(directory.path().join("plexdirect.crt"), certificate.pem()).unwrap();
    std::fs::write(directory.path().join("plexdirect.key"), key.serialize_pem()).unwrap();
    let issued_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    std::fs::write(
        directory.path().join("plexdirect.json"),
        serde_json::to_vec_pretty(&serde_json::json!({
            "hash": hash,
            "issued_at": issued_at,
            "last_attempt": issued_at,
            "last_error": null,
        }))
        .unwrap(),
    )
    .unwrap();
    let tls = PlexTls::load(directory.path().to_path_buf()).unwrap();
    (directory, tls)
}

fn plex_mock_subject(hash: &str) -> wiremock::Mock {
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path_regex("/api/v2/devices/[^/]+/certificate/subject"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_string(format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><subject commonName="*.{hash}.plex.direct" subject="MDkx"/>"#
        )))
}

#[tokio::test]
async fn plex_certificate_rotation_reissues_when_plex_tv_rotates_the_subject() {
    let _guard = provider_mock_context().await;
    let server = plex_cloud_mock().await;
    let (directory, tls) = installed_plex_certificate("oldhash0000");
    assert_eq!(tls.hash().as_deref(), Some("oldhash0000"));

    // plex.tv rotated the subject after the local certificate was issued.
    plex_mock_subject("newhash1111").mount(&server).await;
    wiremock::Mock::given(wiremock::matchers::method("PUT"))
        .and(wiremock::matchers::path_regex("/api/v2/devices/[^/]+/certificate/csr"))
        .respond_with(wiremock::ResponseTemplate::new(200))
        .mount(&server)
        .await;
    // The mock download returns a chain matching the seam-installed key so
    // the refreshed config builds like the real plex.tv-issued certificate.
    let new_key = rcgen::KeyPair::generate_for(&rcgen::PKCS_RSA_SHA256).unwrap();
    let mut params = rcgen::CertificateParams::default();
    let mut name = rcgen::DistinguishedName::new();
    name.push(
        rcgen::DnType::CommonName,
        "*.newhash1111.plex.direct",
    );
    params.distinguished_name = name;
    let certificate_pem = params.self_signed(&new_key).unwrap().pem();
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path_regex(
            "/api/v2/devices/[^/]+/certificate/download",
        ))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_string(certificate_pem))
        .mount(&server)
        .await;
    crate::plex::plex_tls::set_test_key_pair(Some(&new_key));

    let client = crate::http::client();
    let result = tls
        .ensure_certificate(&client, "machine-rotation", "harbinger", "srv-token")
        .await;
    crate::plex::plex_tls::set_test_key_pair(None);
    assert!(
        result.is_ok(),
        "the rotated subject triggers a successful reissue: {result:?}"
    );
    assert_eq!(tls.hash().as_deref(), Some("newhash1111"));
    let state: serde_json::Value = serde_json::from_slice(
        &std::fs::read(directory.path().join("plexdirect.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(state["hash"], "newhash1111");
    assert!(state["last_error"].is_null());
    let installed = std::fs::read_to_string(directory.path().join("plexdirect.crt")).unwrap();
    assert!(
        installed.contains("BEGIN CERTIFICATE"),
        "the certificate file was replaced"
    );
    let requests = server.received_requests().await.unwrap_or_default();
    assert!(
        requests.iter().any(|request| {
            request.method.as_str() == "PUT"
                && request.url.path().ends_with("/certificate/csr")
        }),
        "the rotated subject triggered a new certificate request"
    );
}

#[tokio::test]
async fn plex_certificate_keeps_the_installed_certificate_when_the_subject_matches() {
    let _guard = provider_mock_context().await;
    let server = plex_cloud_mock().await;
    let (directory, tls) = installed_plex_certificate("stablehash0");
    // Only the subject endpoint is mocked: a reissue would hit wiremock's
    // 404 for the unmounted CSR endpoint and fail the run.
    plex_mock_subject("stablehash0").mount(&server).await;
    let client = crate::http::client();
    let result = tls
        .ensure_certificate(&client, "machine-stable", "harbinger", "srv-token")
        .await;
    assert!(result.is_ok(), "a matching subject keeps the certificate: {result:?}");
    assert_eq!(tls.hash().as_deref(), Some("stablehash0"));
    let state: serde_json::Value = serde_json::from_slice(
        &std::fs::read(directory.path().join("plexdirect.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(state["hash"], "stablehash0");
    assert!(directory.path().join("plexdirect.crt").exists());
    let requests = server.received_requests().await.unwrap_or_default();
    assert!(
        requests
            .iter()
            .all(|request| !request.url.path().contains("/certificate/csr")),
        "a matching subject reissues nothing"
    );
}

#[tokio::test]
async fn plex_certificate_rotation_records_a_plex_failure_and_keeps_the_installed_certificate() {
    let _guard = provider_mock_context().await;
    let server = plex_cloud_mock().await;
    let (directory, tls) = installed_plex_certificate("oldhash0000");
    plex_mock_subject("newhash1111").mount(&server).await;
    wiremock::Mock::given(wiremock::matchers::method("PUT"))
        .and(wiremock::matchers::path_regex("/api/v2/devices/[^/]+/certificate/csr"))
        .respond_with(wiremock::ResponseTemplate::new(403).set_body_string("forbidden"))
        .mount(&server)
        .await;
    let client = crate::http::client();
    let error = tls
        .ensure_certificate(&client, "machine-denied", "harbinger", "srv-token")
        .await
        .unwrap_err();
    assert!(
        error.contains("rejected"),
        "the plex.tv refusal surfaces: {error}"
    );
    assert_eq!(
        tls.hash().as_deref(),
        Some("oldhash0000"),
        "the installed certificate keeps serving after a failed reissue"
    );
    let state: serde_json::Value = serde_json::from_slice(
        &std::fs::read(directory.path().join("plexdirect.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(state["hash"], "oldhash0000");
    assert!(
        state["last_error"]
            .as_str()
            .is_some_and(|message| message.contains("rejected")),
        "the failure is recorded for the request backoff: {state}"
    );
    let requests = server.received_requests().await.unwrap_or_default();
    assert!(
        requests.iter().any(|request| {
            request.method.as_str() == "PUT"
                && request.url.path().ends_with("/certificate/csr")
        }),
        "the mismatch still triggered a reissue attempt"
    );
}

#[tokio::test]
async fn plex_certificate_keeps_the_installed_certificate_when_the_subject_fetch_fails() {
    let _guard = provider_mock_context().await;
    let server = plex_cloud_mock().await;
    let (_directory, tls) = installed_plex_certificate("stablehash0");
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path_regex(
            "/api/v2/devices/[^/]+/certificate/subject",
        ))
        .respond_with(wiremock::ResponseTemplate::new(500))
        .mount(&server)
        .await;
    let client = crate::http::client();
    let result = tls
        .ensure_certificate(&client, "machine-offline", "harbinger", "srv-token")
        .await;
    assert!(
        result.is_ok(),
        "an installed certificate survives a subject fetch failure: {result:?}"
    );
    assert_eq!(tls.hash().as_deref(), Some("stablehash0"));
}

#[tokio::test]
async fn audiobook_scan_actions_confirm_over_async() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-async-confirm");
    // Seed the book as already matched so the scan's matching pass has no
    // pending work and never reaches the network.
    crate::audiobookshelf::catalog::Catalog::clear_cache();
    let catalog = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);
    let item = &catalog.libraries[0].items[0];
    let sidecar = crate::audiobookshelf::catalog::item_sidecar_dir(&fixture.state, 0, item);
    std::fs::create_dir_all(&sidecar).unwrap();
    std::fs::write(
        sidecar.join("metadata.json"),
        serde_json::json!({
            "title": "Book One",
            "authors": ["Author One"],
            "matchProvider": "audible",
            "matchProviderId": "B0SEALED1",
            "matchManual": false
        })
        .to_string(),
    )
    .unwrap();
    crate::audiobookshelf::catalog::Catalog::clear_cache();
    // The async settings actions answer with a plain-text confirmation so the
    // UI can flash that the command was noticed, even for instant scans.
    let scan = send_async_form(
        &fixture.app,
        Method::POST,
        "/settings/libraries/0/scan-files",
        "",
    )
    .await;
    assert_eq!(scan.status(), StatusCode::OK);
    let body = body_string(scan).await;
    assert!(body.contains("scan finished"), "got: {body}");
    assert!(body.contains("1 item"), "got: {body}");
}

#[tokio::test]
async fn audiobook_metadata_refresh_runs_audiobook_matching() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-refresh-dispatch");
    let _guard = provider_mock_context().await;
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/1.0/catalog/products"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "products": [{
                "asin": "B0REFRESH1",
                "title": "Book One",
                "authors": [{ "name": "Author One" }],
                "narrators": [{ "name": "Narrator One" }],
                "runtime_length_min": 300,
                "release_date": "2023-01-01T00:00:00Z"
            }]
        })))
        .mount(&server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/books/B0REFRESH1"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "asin": "B0REFRESH1",
            "title": "Book One",
            "authors": [{ "name": "Author One" }],
            "narrators": [{ "name": "Narrator One" }],
            "runtimeLengthMin": 300
        })))
        .mount(&server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/cover/bytext/"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!([])))
        .mount(&server)
        .await;
    crate::net::set_test_url_override("https://api.audible.com", &server.uri());
    crate::net::set_test_url_override("https://api.audnex.us", &server.uri());
    crate::net::set_test_url_override("https://api.audiobookcovers.com", &server.uri());

    // The metadata refresh used to skip audiobook libraries entirely; it now
    // dispatches to the audiobook matcher and confirms with the matched count.
    let response = send_async_form(&fixture.app, Method::POST, "/settings/libraries/0/scan", "").await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_string(response).await;
    assert!(body.contains("metadata refresh finished"), "got: {body}");
    assert!(body.contains("1 newly matched"), "got: {body}");

    let catalog = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);
    let item = &catalog.libraries[0].items[0];
    let sidecar = crate::audiobookshelf::catalog::item_sidecar_dir(&fixture.state, 0, item);
    let metadata: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(sidecar.join("metadata.json")).unwrap()).unwrap();
    assert_eq!(metadata["matchProvider"], "audible");
    assert_eq!(metadata["matchManual"], false);
}

fn audiobook_sidecar_metadata(fixture: &Fixture, title: &str) -> Option<serde_json::Value> {
    crate::audiobookshelf::catalog::Catalog::clear_cache();
    let catalog = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);
    let item = catalog
        .libraries[0]
        .items
        .iter()
        .find(|item| item.title == title)?;
    let sidecar = crate::audiobookshelf::catalog::item_sidecar_dir(&fixture.state, 0, item);
    let raw = std::fs::read_to_string(sidecar.join("metadata.json")).ok()?;
    serde_json::from_str(&raw).ok()
}

#[tokio::test]
async fn audiobook_rematch_switches_provider_and_keeps_manual_matches() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("audiobooks-rematch-provider");
    let second = fixture.root.join("audiobooks-rematch-provider/Author Two/Book Two");
    std::fs::create_dir_all(&second).unwrap();
    std::fs::write(second.join("01.m4b"), b"0123456789abcdef").unwrap();
    crate::audiobookshelf::catalog::Catalog::clear_cache();
    let catalog = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);
    assert_eq!(catalog.libraries[0].items.len(), 2);
    // Book One was matched by iTunes (to be re-matched); Book Two was matched
    // manually (an explicit choice re-match must never overwrite).
    for (title, author, manual) in [
        ("Book One", "Author One", false),
        ("Book Two", "Author Two", true),
    ] {
        let target = catalog
            .libraries[0]
            .items
            .iter()
            .find(|item| item.title == title)
            .cloned()
            .unwrap_or_else(|| panic!("catalog item {title} is missing"));
        let sidecar = crate::audiobookshelf::catalog::item_sidecar_dir(&fixture.state, 0, &target);
        std::fs::create_dir_all(&sidecar).unwrap();
        std::fs::write(
            sidecar.join("metadata.json"),
            serde_json::json!({
                "title": title,
                "authors": [author],
                "matchProvider": "itunes",
                "matchProviderId": "111",
                "matchManual": manual
            })
            .to_string(),
        )
        .unwrap();
    }
    crate::audiobookshelf::catalog::Catalog::clear_cache();

    let _guard = provider_mock_context().await;
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/1.0/catalog/products"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "products": [{
                "asin": "B0REMATCH1",
                "title": "Book One",
                "authors": [{ "name": "Author One" }],
                "runtime_length_min": 300
            }]
        })))
        .mount(&server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/books/B0REMATCH1"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "asin": "B0REMATCH1",
            "title": "Book One",
            "authors": [{ "name": "Author One" }],
            "runtimeLengthMin": 300
        })))
        .mount(&server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/cover/bytext/"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!([])))
        .mount(&server)
        .await;
    crate::net::set_test_url_override("https://api.audible.com", &server.uri());
    crate::net::set_test_url_override("https://api.audnex.us", &server.uri());
    crate::net::set_test_url_override("https://api.audiobookcovers.com", &server.uri());

    let response = send_async_form(
        &fixture.app,
        Method::POST,
        "/settings/libraries/0/rematch?provider=audible",
        "",
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_string(response).await;
    assert!(body.contains("re-matching with Audible started"), "got: {body}");

    // The re-match runs in the background; wait for the switched sidecar.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        if audiobook_sidecar_metadata(&fixture, "Book One")
            .and_then(|metadata| metadata["matchProvider"].as_str().map(str::to_owned))
            .is_some_and(|provider| provider == "audible")
        {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the re-match never switched Book One to Audible"
        );
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    // The manual match is untouched, and the manual item was never queried.
    let kept = audiobook_sidecar_metadata(&fixture, "Book Two").expect("Book Two sidecar");
    assert_eq!(kept["matchProvider"], "itunes");
    assert_eq!(kept["matchManual"], true);
}

#[tokio::test]
async fn audiobook_rematch_validates_provider_and_library_kind() {
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    // A missing provider is rejected with a readable confirmation.
    let missing = send_async_form(
        &fixture.app,
        Method::POST,
        "/settings/libraries/0/rematch",
        "",
    )
    .await;
    assert_eq!(missing.status(), StatusCode::BAD_REQUEST);
    assert!(body_string(missing).await.contains("Choose a metadata provider"));
    // Re-matching by provider is an audiobook-library action.
    let wrong_kind = send_async_form(
        &fixture.app,
        Method::POST,
        "/settings/libraries/0/rematch?provider=audible",
        "",
    )
    .await;
    assert_eq!(wrong_kind.status(), StatusCode::BAD_REQUEST);
    assert!(body_string(wrong_kind).await.contains("audiobook and book libraries"));
}

#[tokio::test]
async fn book_rematch_switches_provider_and_keeps_manual_matches() {
    let _book_guard = BOOK_TEST_LOCK.lock().await;
    crate::books::catalog::clear_cache();
    let fixture = fixture();
    let books_dir = fixture.root.join("books-rematch");
    std::fs::create_dir_all(&books_dir).unwrap();
    // .cbr is a cataloged book file but not a readable format, so the
    // catalog entry carries no parse error.
    let one = books_dir.join("Book One.cbr");
    let two = books_dir.join("Book Two.cbr");
    // The book id is derived from the content hash: the two fixtures must
    // have different bytes or they would share one sidecar directory.
    std::fs::write(&one, b"fake-comic-bytes-one").unwrap();
    std::fs::write(&two, b"fake-comic-bytes-two").unwrap();
    let config_dir = fixture.root.join("config");
    // Seed the sidecars: Book One is matched with google (to be re-matched);
    // Book Two is a manual match (an explicit choice re-match must never
    // overwrite).
    let mut sidecars = std::collections::BTreeMap::new();
    for (path, title, manual) in [(&one, "Book One", false), (&two, "Book Two", true)] {
        let content_hash = crate::books::catalog::file_content_hash(path).unwrap();
        let id = crate::books::catalog::content_book_id(1, &content_hash);
        let sidecar = crate::media_store::object_dir(&config_dir, "media", path, &id);
        std::fs::create_dir_all(&sidecar).unwrap();
        std::fs::write(
            sidecar.join("metadata.json"),
            serde_json::json!({
                "title": title,
                "matchProvider": "google",
                "matchManual": manual
            })
            .to_string(),
        )
        .unwrap();
        sidecars.insert(title, sidecar);
    }
    {
        let mut config = fixture.config.lock().unwrap();
        config.libraries.push(ConfigLibrary {
            name: "Rematch Books".to_owned(),
            kind: "books".to_owned(),
            enabled: true,
            folders: vec![books_dir],
            show_recently_added: true,
            show_continue_watching: true,
            scan_enabled: true,
            scan_interval_value: 5,
            scan_interval_unit: "minutes".to_owned(),
            plex_agent: None,
            plex_scanner: None,
            plex_language: None,
            metadata_agent_provider_group_id: None,
            plex_preferences: None,
        });
    }
    crate::books::catalog::clear_cache();

    let _guard = provider_mock_context().await;
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/1.0/catalog/products"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "products": [{
                "asin": "B0BOOKS1",
                "title": "Book One",
                "authors": [{ "name": "Author One" }],
                "runtime_length_min": 300,
                "release_date": "2023-01-01T00:00:00Z"
            }]
        })))
        .mount(&server)
        .await;
    crate::net::set_test_url_override("https://api.audible.com", &server.uri());

    let response = send_async_form(
        &fixture.app,
        Method::POST,
        "/settings/libraries/1/rematch?provider=audible",
        "",
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_string(response).await;
    assert!(body.contains("re-matching with Audible started"), "got: {body}");

    // The re-match runs in the background; wait for the switched sidecar.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let switched = std::fs::read_to_string(sidecars["Book One"].join("metadata.json"))
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .and_then(|metadata| metadata["matchProvider"].as_str().map(str::to_owned))
            .is_some_and(|provider| provider == "audible");
        if switched {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the re-match never switched Book One to Audible"
        );
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    // The manual match is untouched and was never queried.
    let kept = serde_json::from_str::<serde_json::Value>(
        &std::fs::read_to_string(sidecars["Book Two"].join("metadata.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(kept["matchProvider"], "google");
    assert_eq!(kept["matchManual"], true);
}

#[tokio::test]
async fn wiped_movie_metadata_is_recovered_by_a_visit() {
    let _guard = provider_mock_context().await;
    crate::plex::api::reset_gated_metadata_scan_cooldown();
    let fixture = tmdb_match_fixture();
    // The real-world storage: config mode keeps metadata under config/data,
    // the folder an accidental metadata wipe deletes.
    fixture
        .config
        .lock()
        .unwrap()
        .metadata_storage = "config".to_owned();
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/3/search/movie"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "total_results": 1,
            "results": [{
                "id": 550,
                "title": "Demo",
                "release_date": "1999-10-15",
                "overview": "A mocked overview.",
                "poster_path": null
            }]
        })))
        .mount(&server)
        .await;
    crate::net::set_test_url_override("https://api.themoviedb.org", &server.uri());
    crate::net::set_test_url_override("https://image.tmdb.org", &server.uri());

    super::scan_library_inventory(&fixture.state, 0, true, false, false)
        .await
        .unwrap();
    let media_path = fixture.root.join("media").join("Demo.mkv");
    let media_id = super::media_snapshot(&fixture.state)
        .iter()
        .find(|media| media.path == media_path)
        .map(|media| media.id.clone())
        .expect("the movie is indexed");
    let media_key = super::database_media_key(1, &media_id);
    assert!(
        super::read_metadata_sidecar(&fixture.state, &media_key, &media_path).is_some(),
        "the first pass matches the movie"
    );

    // Wipe the metadata store; the media file itself stays indexed.
    std::fs::remove_dir_all(fixture.root.join("config").join("data")).unwrap();

    // Opening the item schedules the metadata scan on the spot — no routine
    // pass, no startup special case, no artwork request required.
    let nav_id = crate::media_store::short_id(&media_id);
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/watch?id={nav_id}&library=0"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    loop {
        if super::read_metadata_sidecar(&fixture.state, &media_key, &media_path).is_some() {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "a visit must recover the wiped movie metadata"
        );
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    let recovered = super::read_metadata_sidecar(&fixture.state, &media_key, &media_path)
        .expect("the visit recovered the metadata");
    assert_eq!(recovered["id"], 550);
}

#[tokio::test]
async fn blocked_metadata_scan_does_not_burn_the_visit_cooldown() {
    let _guard = provider_mock_context().await;
    let fixture = fixture();
    fixture.config.lock().unwrap().tmdb_bearer_token = Some("mock-tmdb-token".to_owned());
    // A unique library id keeps the process-wide cooldown map isolated from
    // the other gated-scan tests.
    let library_id = 997usize;

    // The lock is per library: hold the one this gated scan would take.
    let lock_997 = super::metadata_scan_lock_for(library_id);
    let held = lock_997.lock().await;
    assert!(
        !crate::plex::api::run_gated_metadata_scan(&fixture.state, library_id).await,
        "a busy metadata scan lock must refuse the gated scan"
    );
    drop(held);
    // The refused attempt must not consume the cooldown: the next visit can
    // still run the scan it was told to do.
    assert!(
        crate::plex::api::run_gated_metadata_scan(&fixture.state, library_id).await,
        "a refused scan must not burn the cooldown"
    );
    assert!(
        !crate::plex::api::run_gated_metadata_scan(&fixture.state, library_id).await,
        "a scan that ran does hold the cooldown"
    );
}




#[tokio::test]
async fn recovered_poster_wins_over_the_generated_frame_cover_on_the_web() {
    let _guard = provider_mock_context().await;
    crate::plex::api::reset_gated_metadata_scan_cooldown();
    let fixture = tmdb_match_fixture();
    fixture.config.lock().unwrap().metadata_storage = "config".to_owned();
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/3/search/movie"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "total_results": 1,
            "results": [{"id": 550, "title": "Demo", "release_date": "1999-10-15", "overview": "x", "poster_path": "/poster.jpg"}]
        })))
        .mount(&server)
        .await;
    let poster = [0xFFu8, 0xD8, 0xFF, 0xE0, b'P', b'O', b'S', b'T', b'E', b'R'];
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path_regex(r"^/t/p/w780/"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_bytes(poster.to_vec()))
        .mount(&server)
        .await;
    crate::net::set_test_url_override("https://api.themoviedb.org", &server.uri());
    crate::net::set_test_url_override("https://image.tmdb.org", &server.uri());

    super::scan_library_inventory(&fixture.state, 0, true, false, false)
        .await
        .unwrap();
    let media_path = fixture.root.join("media").join("Demo.mkv");
    let media_id = super::media_snapshot(&fixture.state)
        .iter()
        .find(|media| media.path == media_path)
        .map(|media| media.id.clone())
        .expect("the movie is indexed");
    let cover_path = super::config_metadata_sidecar_path(
        &fixture.state,
        &super::database_media_key(1, &media_id),
    )
    .parent()
    .unwrap()
    .join("cover.jpg");
    assert_eq!(std::fs::read(&cover_path).unwrap(), poster, "the scan stored the poster");

    // Wipe the metadata store and reopen the item: the gated scan recovers it.
    std::fs::remove_dir_all(fixture.root.join("config").join("data")).unwrap();
    let nav_id = crate::media_store::short_id(&media_id);
    let _ = send(
        &fixture.app,
        Method::GET,
        &format!("/api/web/watch?id={nav_id}&library=0"),
        Body::empty(),
    )
    .await;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while std::fs::read(&cover_path).is_err() {
        assert!(
            std::time::Instant::now() < deadline,
            "a visit must recover the wiped artwork"
        );
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }

    // Plant a generated frame grab in the fallback cache: the stored poster
    // must still win, and the response must never be positively cached (the
    // fallback and the poster share one URL).
    let media = super::media_snapshot(&fixture.state)
        .iter()
        .find(|media| media.id == media_id)
        .cloned()
        .unwrap();
    let frame_path = crate::plex::api::plex_frame_cover_cache_path(&fixture.state, &media);
    std::fs::create_dir_all(frame_path.parent().unwrap()).unwrap();
    std::fs::write(&frame_path, [0xFFu8, 0xD8, 0xFF, 0xE0, b'F', b'R', b'A', b'M', b'E']).unwrap();

    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/artwork/media/{media_id}/cover"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let cache = response.headers()[header::CACHE_CONTROL].to_str().unwrap();
    assert!(
        cache.contains("max-age=0") && cache.contains("must-revalidate"),
        "the web cover must revalidate, not cache the fallback: {cache}"
    );
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(
        bytes.to_vec(),
        poster.to_vec(),
        "the stored poster must win over the generated frame cover"
    );
}

#[tokio::test]
async fn generated_grab_yields_to_a_pending_metadata_fetch() {
    let _guard = provider_mock_context().await;
    crate::plex::api::reset_gated_metadata_scan_cooldown();
    let fixture = fixture();
    let media_id = "1-1";

    // No stored cover: the generated grab is the fallback under test.
    std::fs::remove_file(fixture.root.join("media/.hbgr/cover.jpg")).unwrap();

    // The cached generated grab exists (the last-resort fallback).
    let media = fixture.state.media.read().unwrap()[0].clone();
    let frame_path = crate::plex::api::plex_frame_cover_cache_path(&fixture.state, &media);
    std::fs::create_dir_all(frame_path.parent().unwrap()).unwrap();
    let grab = [0xFFu8, 0xD8, 0xFF, 0xE0, b'F', b'R', b'A', b'M', b'E'];
    std::fs::write(&frame_path, grab).unwrap();

    // With no metadata work pending, the grab is the fallback and is served.
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/artwork/media/{media_id}/cover"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(bytes.to_vec(), grab.to_vec());

    // While a metadata fetch is in flight, the route must not serve (or
    // generate) the grab: the client shows its "no cover yet" placeholder.
    let scan_key = "library-0-metadata".to_owned();
    fixture.state.metrics.begin_scan(&scan_key, "Movies", "Matching metadata", 0);
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/artwork/media/{media_id}/cover"),
        Body::empty(),
    )
    .await;
    assert_eq!(
        response.status(),
        StatusCode::NOT_FOUND,
        "a pending metadata fetch must suppress the generated grab"
    );

    // Once the fetch has run and produced no poster, the grab returns as the
    // last resort.
    fixture.state.metrics.finish_scan(&scan_key);
    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/artwork/media/{media_id}/cover"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(bytes.to_vec(), grab.to_vec());
}

#[tokio::test]
async fn a_routine_scan_matches_a_known_but_unmatched_movie() {
    // Regression for the 2026-12-09 incident: a movie library whose files are
    // already inventoried but whose metadata is missing (new library, wiped
    // store) got no covers for 13+ minutes because routine (assets-only)
    // scans skipped every item without a stored match and only a visit
    // triggered the recovery scan.
    let _guard = provider_mock_context().await;
    crate::plex::api::reset_gated_metadata_scan_cooldown();
    super::reset_group_match_failures();
    let fixture = tmdb_match_fixture();
    fixture
        .config
        .lock()
        .unwrap()
        .metadata_storage = "config".to_owned();
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/3/search/movie"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "total_results": 1,
            "results": [{
                "id": 550,
                "title": "Demo",
                "release_date": "1999-10-15",
                "overview": "A mocked overview.",
                "poster_path": "/poster.jpg"
            }]
        })))
        .mount(&server)
        .await;
    let poster = [0xFFu8, 0xD8, 0xFF, 0xE0, b'P', b'O', b'S', b'T', b'E', b'R'];
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path_regex(r"^/t/p/w780/"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_bytes(poster.to_vec()))
        .mount(&server)
        .await;
    crate::net::set_test_url_override("https://api.themoviedb.org", &server.uri());
    crate::net::set_test_url_override("https://image.tmdb.org", &server.uri());

    // The movie is indexed by the fixture but has no stored metadata — the
    // known-but-unmatched state a new library or a wiped store leaves behind.
    // A routine (assets-only) scan must still match it; before the fix this
    // scan skipped every item without a stored match, so covers never arrived
    // for a new library until a visit triggered a gated scan.
    let media_path = fixture.root.join("media").join("Demo.mkv");
    let media_id = super::media_snapshot(&fixture.state)
        .iter()
        .find(|media| media.path == media_path)
        .map(|media| media.id.clone())
        .expect("the movie is indexed");
    let media_key = super::database_media_key(1, &media_id);
    let cover_path = super::config_metadata_sidecar_path(&fixture.state, &media_key)
        .parent()
        .unwrap()
        .join("cover.jpg");

    let response = super::scan_library_metadata_locked(
        axum::extract::State(fixture.state.clone()),
        axum::http::HeaderMap::new(),
        axum::extract::Path(0usize),
        axum::extract::Query(super::ScanQuery {
            force: Some(false),
            path: None,
            refresh: None,
            assets_only: Some(true),
            manual: Some(false),
        }),
    )
    .await;
    assert!(
        response.status().is_redirection() || response.status().is_success(),
        "the routine scan must succeed"
    );

    assert!(
        super::read_metadata_sidecar(&fixture.state, &media_key, &media_path).is_some(),
        "a routine scan must match a known-but-unmatched movie"
    );
    assert_eq!(
        std::fs::read(&cover_path).unwrap(),
        poster,
        "a routine scan must restore the cover"
    );
}

#[tokio::test]
async fn a_busy_library_scan_does_not_refuse_another_library_recovery() {
    // Regression for the same incident: one library's long metadata scan
    // (the global lock held by a TV walk through TMDB) refused the gated
    // cover recovery of every other library. The locks are per library now.
    let fixture = fixture();
    fixture
        .config
        .lock()
        .unwrap()
        .tmdb_bearer_token = Some("mock-tmdb-token".to_owned());
    // Unique library ids keep the process-wide cooldown map isolated.
    let busy_library = 994usize;
    let quiet_library = 995usize;
    let busy_lock = super::metadata_scan_lock_for(busy_library);
    let held = busy_lock.lock().await;
    assert!(
        crate::plex::api::run_gated_metadata_scan(&fixture.state, quiet_library).await,
        "another library's cover recovery must not be refused by a busy library"
    );
    assert!(
        !crate::plex::api::run_gated_metadata_scan(&fixture.state, busy_library).await,
        "the busy library's own gated scan is still refused"
    );
    drop(held);
}

#[test]
fn a_never_matching_group_stops_being_re_searched_after_its_budget() {
    // Routine scans must match known-but-unmatched items (covers first), but
    // a group TMDB cannot match must not be re-searched forever: the ledger
    // bounds it, and a match or a manual scan restarts the budget.
    super::reset_group_match_failures();
    let section = 993usize;
    let group = std::path::Path::new("/library/Home Movies/Home Movie");
    assert!(
        !super::group_match_budget_exhausted(section, group),
        "a group that was never searched keeps its budget"
    );
    for _ in 0..super::GROUP_MATCH_MAX_ATTEMPTS {
        super::record_group_match_failure(section, group);
    }
    assert!(
        super::group_match_budget_exhausted(section, group),
        "a group TMDB cannot match stops being re-searched by routine scans"
    );
    super::clear_group_match_failures(section, Some(group));
    assert!(
        !super::group_match_budget_exhausted(section, group),
        "a match restarts the group's budget"
    );
    for _ in 0..super::GROUP_MATCH_MAX_ATTEMPTS {
        super::record_group_match_failure(section, group);
    }
    super::clear_group_match_failures(section, None);
    assert!(
        !super::group_match_budget_exhausted(section, group),
        "a manual scan restarts the whole library's budget"
    );
    super::reset_group_match_failures();
}

#[tokio::test]
async fn a_cover_request_never_waits_on_the_frame_cover_pipeline() {
    // Regression for the 15-43s artwork responses in the same incident: the
    // request path used to run ffprobe + ffmpeg inline (bounded by a global
    // 2-permit semaphore), holding the HTTP response hostage. The request may
    // only serve the cached grab or answer at once, leaving generation to the
    // background (@rules.harbinger.interactive_priority).
    let fixture = fixture();
    std::fs::remove_file(fixture.root.join("media/.hbgr/cover.jpg")).unwrap();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let frame_path = crate::plex::api::plex_frame_cover_cache_path(&fixture.state, &media);
    // No stored artwork and no cached grab.
    assert!(!frame_path.exists());
    // Hold the frame-cover generation pipeline busy: if the request path ran
    // ffmpeg inline it would block here instead of answering.
    let lock = crate::plex::api::frame_cover_lock_for_test(&fixture.state, &media);
    let held = lock.lock().await;
    let response = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        send(
            &fixture.app,
            Method::GET,
            "/api/artwork/media/1-1/cover",
            Body::empty(),
        ),
    )
    .await
    .expect("the cover request must not wait on the frame-cover pipeline");
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    drop(held);
}

#[tokio::test]
async fn web_cover_route_prefers_the_small_avif_and_plex_keeps_the_full_cover() {
    // @rules.harbinger.grid_artwork_small_avif: web cover routes serve the
    // small AVIF beside the full cover; an opened item's own surface asks
    // for the full size with `?full=1`; Plex clients keep the full cover.
    let fixture = fixture();
    let thumb_dir = fixture.root.join("media/.hbgr/thumbnail");
    std::fs::create_dir_all(&thumb_dir).unwrap();
    let thumb = [0xFFu8, 0xD8, 0xFF, 0xE0, b'A', b'V', b'I', b'F'];
    std::fs::write(thumb_dir.join("cover.avif"), thumb).unwrap();

    let response = send(
        &fixture.app,
        Method::GET,
        "/api/artwork/media/1-1/cover",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "image/avif");
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(bytes.to_vec(), thumb.to_vec());

    // The opened item's own cover request gets the full-size cover.
    let response = send(
        &fixture.app,
        Method::GET,
        "/api/artwork/media/1-1/cover?full=1",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "image/jpeg");
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(bytes.to_vec(), b"cover".to_vec());

    let response = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1/thumb",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "image/jpeg");
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(bytes.to_vec(), b"cover".to_vec());
}

#[tokio::test]
async fn a_cover_without_its_thumbnail_serves_the_full_cover_immediately() {
    // The thumbnail is generated in the background; the request answers with
    // the full cover at once and never waits on ffmpeg
    // (@rules.harbinger.grid_artwork_small_avif, interactive_priority).
    let fixture = fixture();
    let thumb = fixture.root.join("media/.hbgr/thumbnail/cover.avif");
    assert!(!thumb.exists());
    let response = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        send(
            &fixture.app,
            Method::GET,
            "/api/artwork/media/1-1/cover",
            Body::empty(),
        ),
    )
    .await
    .expect("the cover request must not wait on thumbnail generation");
    assert_eq!(response.status(), StatusCode::OK);
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(bytes.to_vec(), b"cover".to_vec());
}

#[cfg(unix)]
#[tokio::test]
async fn a_replaced_cover_regenerates_its_thumbnail() {
    // A replaced cover must not keep its stale thumbnail
    // (@rules.harbinger.grid_artwork_small_avif). The fake ffmpeg only acts
    // on sources carrying a unique marker, so parallel tests are untouched.
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("hbgr-cover-thumb-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let source = dir.join("cover.jpg");
    std::fs::write(&source, b"OLD HBGR-THUMB-MAGIC").unwrap();
    let script = dir.join("fake-ffmpeg");
    std::fs::write(
        &script,
        "#!/bin/sh\nsrc=\"\"; out=\"\"; prev=\"\"\nfor a in \"$@\"; do\n  if [ \"$prev\" = \"-i\" ]; then src=\"$a\"; fi\n  out=\"$a\"; prev=\"$a\"\ndone\nif grep -q HBGR-THUMB-MAGIC \"$src\" 2>/dev/null; then\n  cat \"$src\" > \"$out\"\n  exit 0\nfi\nexit 1\n",
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    crate::harbinger::cover_thumb::set_test_ffmpeg(script.to_str().unwrap());

    let thumb = crate::harbinger::cover_thumb::cover_thumb_path(&source);
    crate::harbinger::cover_thumb::ensure_cover_thumb(&source).await;
    assert_eq!(std::fs::read(&thumb).unwrap(), b"OLD HBGR-THUMB-MAGIC");

    std::fs::write(&source, b"NEW HBGR-THUMB-MAGIC").unwrap();
    crate::harbinger::cover_thumb::refresh_cover_thumb(source.clone());
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let regenerated = std::fs::read(&thumb)
            .map(|bytes| bytes == b"NEW HBGR-THUMB-MAGIC")
            .unwrap_or(false);
        if regenerated {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the replaced cover's thumbnail must be regenerated"
        );
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn audiobook_folder_cover_is_read_only_and_served_full_size() {
    // @rules.harbinger.grid_artwork_small_avif only generates thumbnails
    // beside covers Harbinger itself stores. A cover discovered in a media
    // folder is a read-only source: the route serves the full cover and
    // never writes a thumbnail beside it (@rules.harbinger
    // .config_storage_read_only).
    let _audiobook_guard = AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = audiobook_web_fixture("ab-folder-cover");
    let response = send(
        &fixture.app,
        Method::GET,
        "/api/web/library?library=0",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let grid: serde_json::Value = serde_json::from_str(&body_string(response).await).unwrap();
    let item_id = grid["items"][0]["itemId"]
        .as_str()
        .unwrap()
        .to_owned();

    let response = send(
        &fixture.app,
        Method::GET,
        &format!("/api/artwork/media/{item_id}/cover"),
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CONTENT_TYPE], "image/png");
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    assert_eq!(bytes.to_vec(), b"cover-bytes".to_vec());

    // Give any (wrongly) scheduled generation a moment: nothing may appear
    // beside the read-only folder cover.
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(
        !fixture
            .root
            .join("ab-folder-cover/Author One/Book One/thumbnail/cover.avif")
            .exists(),
        "a folder cover is read-only: no thumbnail may be written beside it"
    );
}

#[test]
fn opened_item_cover_urls_request_full_size() {
    // The opened item's own surfaces ask for the full cover; the grids use
    // the plain URL and get the small AVIF
    // (@rules.harbinger.grid_artwork_small_avif).
    let mid = crate::media_store::short_id("1-1");
    assert_eq!(
        super::item_cover_full_url("1-1"),
        format!("/api/artwork/media/{mid}/cover?full=1")
    );
    assert_eq!(
        super::item_cover_full_url_with_version("1-1", Some(7)),
        format!("/api/artwork/media/{mid}/cover?v=7&full=1")
    );
}

#[tokio::test]
async fn artwork_urls_address_items_by_mid_and_live_under_api() {
    // @rules.harbinger.media_id_format: every emitted artwork URL carries the
    // 7-char MID, never the internal `<library>-<sequence>` id, and artwork
    // bytes are API responses under /api rather than /web pages.
    let fixture = fixture();
    let mid = crate::media_store::short_id("1-1");
    assert_eq!(mid.len(), 7);
    assert_ne!(mid, "1-1");

    // Shared builders emit the MID and the /api route.
    assert_eq!(
        super::item_artwork_url("1-1", "cover"),
        format!("/api/artwork/media/{mid}/cover")
    );
    assert_eq!(
        super::episode_artwork_url("1-1"),
        format!("/api/artwork/episode/{mid}")
    );

    // Server JSON carries the MID, never the internal id.
    let (status, payload) = web_json_response(&fixture.app, "/api/web/library?library=0").await;
    assert_eq!(status, StatusCode::OK);
    let card = &payload["items"][0];
    assert_eq!(card["mediaId"], mid.as_str());
    assert_eq!(
        card["cover"],
        format!("/api/artwork/media/{mid}/cover")
    );
    assert!(
        !payload.to_string().contains("artwork/media/1-1"),
        "no artwork URL may be built from the internal id: {payload}"
    );

    // The canonical route resolves the MID; a legacy full id still resolves
    // so a link emitted before the move keeps working.
    for id in [mid.as_str(), "1-1"] {
        let response = send(
            &fixture.app,
            Method::GET,
            &format!("/api/artwork/media/{id}/cover"),
            Body::empty(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK, "id {id}");
        assert_eq!(response.headers()[header::CONTENT_TYPE], "image/jpeg");
    }

    // The old /web artwork paths only redirect to the canonical route,
    // preserving the query string.
    let cover = send(
        &fixture.app,
        Method::GET,
        "/web/artwork/media/1-1/cover?v=9",
        Body::empty(),
    )
    .await;
    assert_eq!(cover.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(
        cover.headers()[header::LOCATION].to_str().unwrap(),
        "/api/artwork/media/1-1/cover?v=9"
    );
    let episode = send(
        &fixture.app,
        Method::GET,
        "/web/episode-artwork/1-1",
        Body::empty(),
    )
    .await;
    assert_eq!(episode.status(), StatusCode::PERMANENT_REDIRECT);
    assert_eq!(
        episode.headers()[header::LOCATION].to_str().unwrap(),
        "/api/artwork/episode/1-1"
    );
}

// The poster-capture fallback used to seek every <video> without native
// controls to 10% of its runtime to fabricate a poster frame — and never
// seeked back, so opening a movie parked the player about ten minutes in.
// Posters are server-side only now: the cover URL (fetched poster or the
// generated frame grab behind it).
#[tokio::test]
async fn the_watch_page_does_not_seek_the_player_to_fabricate_a_poster() {
    let fixture = fixture();
    let mid = crate::media_store::short_id("1-1");
    let web_app = build_web_listener_app(fixture.state.clone())
        .layer(axum::middleware::from_fn(inject_test_cookie));
    let response = web_app
        .oneshot(
            Request::builder()
                .uri(format!("/?id={mid}"))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let watch_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/watch.js", Body::empty()).await,
    )
    .await;
    assert!(watch_js.contains("id=\"player-card\""), "the item page lost its player");
    assert!(
        !watch_js.contains("capturePoster"),
        "the client-side poster-capture hack is back"
    );
    assert!(
        !watch_js.contains("duration * 0.1"),
        "the player must not seek to fabricate a poster"
    );
    let payload = watch_json(&fixture.app, &mid).await;
    assert!(payload["player"]["artwork"]
        .as_str()
        .unwrap()
        .contains("/api/artwork/media/"));
}

#[test]
fn the_folder_card_json_offers_the_preview_cover() {
    let json =
        super::folder_card_json("Sub", Path::new("Sub"), None, None, Some("1-1"), None, None, 3);
    let mid = crate::media_store::short_id("1-1");
    assert_eq!(
        json["preview"],
        serde_json::json!(format!("/web/stream?id={mid}"))
    );
    assert_eq!(
        json["previewCover"],
        serde_json::json!(format!("/api/artwork/media/{mid}/cover"))
    );
}

#[tokio::test]
async fn web_update_status_reports_the_running_build() {
    let fixture = fixture();
    let response = send(&fixture.app, Method::GET, "/api/web/update", Body::empty()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["currentVersion"], env!("CARGO_PKG_VERSION"));
    assert_eq!(json["available"], serde_json::json!(false));
    // Unit tests run debug builds, which never self-upgrade.
    assert_eq!(json["canSelfUpgrade"], serde_json::json!(false));
    assert!(json["selfUpgradeReason"]
        .as_str()
        .is_some_and(|reason| reason.contains("Development builds")));
}

#[tokio::test]
async fn web_update_install_refuses_without_an_available_release() {
    let fixture = fixture();
    let response = send(
        &fixture.app,
        Method::POST,
        "/api/web/update/install",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(json["error"].as_str().is_some(), "{json}");
}

#[test]
fn cli_flags_set_the_web_port_and_disable_the_compatibility_apis() {
    use clap::Parser as _;
    let args = super::Args::try_parse_from(["harbinger", "--no-api", "--port", "1234"])
        .expect("the flags parse");
    assert!(args.no_api);
    assert_eq!(args.port, Some(1234));
    let defaults = super::Args::try_parse_from(["harbinger"]).expect("no flags parse");
    assert!(!defaults.no_api);
    assert_eq!(defaults.port, None);
}

#[test]
fn config_defaults_keep_every_service_on_and_the_documented_ports() {
    let config: super::Config = toml::from_str("").unwrap();
    assert!(config.plex_enabled);
    assert!(config.audiobookshelf_enabled);
    assert!(config.immich_enabled);
    assert_eq!(config.web_port, 4826);
    assert_eq!(config.audiobookshelf_port, 13378);
    assert_eq!(config.immich_port, 2283);
}

#[test]
fn config_toggles_and_ports_override_the_defaults() {
    let config: super::Config = toml::from_str(
        "plex_enabled = false\naudiobookshelf_enabled = false\nimmich_enabled = false\nweb_port = 5001\naudiobookshelf_port = 5002\nimmich_port = 5003\n",
    )
    .unwrap();
    assert!(!config.plex_enabled);
    assert!(!config.audiobookshelf_enabled);
    assert!(!config.immich_enabled);
    assert_eq!(config.web_port, 5001);
    assert_eq!(config.audiobookshelf_port, 5002);
    assert_eq!(config.immich_port, 5003);
}

#[tokio::test]
async fn a_fresh_database_requires_setup_instead_of_looking_signed_in() {
    let fixture = fixture();
    {
        let db = fixture.db.lock().unwrap();
        db.execute("DELETE FROM web_sessions", []).unwrap();
        db.execute("DELETE FROM users", []).unwrap();
        db.execute("DELETE FROM web_admin", []).unwrap();
    }
    // Bypass the fixture's injected cookie so this is a stale session token
    // from another instance on the same host (cookies are not port-scoped).
    let app = build_app(fixture.state.clone());
    let request = |uri: &str| {
        Request::builder()
            .uri(uri)
            .header(header::COOKIE, "harbinger_session=stale-from-another-instance")
            .body(Body::empty())
            .unwrap()
    };
    let response = app.clone().oneshot(request("/")).await.unwrap();
    assert_eq!(response.status(), StatusCode::SEE_OTHER);
    assert_eq!(response.headers()[header::LOCATION], "/auth");
    let response = app.clone().oneshot(request("/api/web/shell")).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let response = app.oneshot(request("/auth")).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_string(response).await;
    assert!(body.contains("Create administrator login"), "{body}");
}

// -- subtitle search & download (@rules.subtitles.subtitle search rules) ----------

/// Poll `check` until it holds or the deadline passes; the download flow runs
/// in a background task like Plex's, so tests wait for the record to land.
async fn wait_for_subtitle_condition(
    mut check: impl FnMut() -> bool,
) -> bool {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        if check() {
            return true;
        }
        if tokio::time::Instant::now() >= deadline {
            return check();
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

/// Poll the item metadata until the downloaded stream appears in the part's
/// stream list.
async fn wait_for_metadata_stream(
    fixture: &Fixture,
    stream_id: u64,
) -> Option<serde_json::Value> {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let response = send(
            &fixture.app,
            Method::GET,
            "/library/metadata/1-1",
            Body::empty(),
        )
        .await;
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        if let Ok(metadata) = serde_json::from_slice::<serde_json::Value>(&bytes) {
            if let Some(stream) = metadata["MediaContainer"]["Metadata"][0]["Media"][0]["Part"]
                [0]["Stream"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|stream| stream["id"].as_u64() == Some(stream_id))
                .cloned()
            {
                return Some(stream);
            }
        }
        if tokio::time::Instant::now() >= deadline {
            return None;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

/// Poll the web download status until the record lands.
async fn wait_for_web_download_status(
    fixture: &Fixture,
    stream_id: u64,
) -> Option<serde_json::Value> {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let response = send(
            &fixture.app,
            Method::GET,
            &format!(
                "/web/subtitle-download-status?id={}&stream={stream_id}",
                demo_nav()
            ),
            Body::empty(),
        )
        .await;
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        if let Ok(status) = serde_json::from_slice::<serde_json::Value>(&bytes) {
            if status["done"] == true {
                return Some(status);
            }
        }
        if tokio::time::Instant::now() >= deadline {
            return None;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

fn opensubtitles_search_response() -> serde_json::Value {
    serde_json::json!({
        "data": [
            {
                "id": "1",
                "type": "movie",
                "attributes": {
                    "language": "en",
                    "download_count": 100,
                    "hearing_impaired": false,
                    "release": "Demo.2024.1080p.WEB-DL",
                    "moviehash_match": true,
                    "files": [{"file_id": 11, "file_name": "Demo.2024.en.srt"}]
                }
            },
            {
                "id": "2",
                "type": "movie",
                "attributes": {
                    "language": "en",
                    "download_count": 5,
                    "hearing_impaired": true,
                    "release": "Other.Movie.2020.720p",
                    "moviehash_match": false,
                    "files": [{"file_id": 22, "file_name": "Other.en.srt"}]
                }
            }
        ]
    })
}

async fn mount_opensubtitles_mocks(server: &wiremock::MockServer) {
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/api/v1/subtitles"))
        .respond_with(
            wiremock::ResponseTemplate::new(200).set_body_json(opensubtitles_search_response()),
        )
        .mount(server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::path("/api/v1/download"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "link": format!("{}/file.srt", server.uri()),
            "file_name": "Demo.en.srt",
            "requests": 1,
            "remaining": 4
        })))
        .mount(server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/file.srt"))
        .respond_with(
            wiremock::ResponseTemplate::new(200)
                .set_body_raw(
                    b"1\n00:00:01,000 --> 00:00:02,000\nDownloaded hello\n".to_vec(),
                    "text/srt",
                ),
        )
        .mount(server)
        .await;
}

#[tokio::test]
async fn subtitle_search_returns_provider_candidates_with_hash_star() {
    let fixture = fixture();
    let _guard = provider_mock_context().await;
    let server = wiremock::MockServer::start().await;
    crate::net::set_test_url_override("https://api.opensubtitles.com", &server.uri());
    mount_opensubtitles_mocks(&server).await;

    let response = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1/subtitles?language=en",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), usize::MAX).await.unwrap(),
    )
    .unwrap();
    let streams = body["MediaContainer"]["Stream"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    assert_eq!(streams.len(), 2);
    // Best-scored first: the hash-matched candidate carries Plex's star.
    assert_eq!(streams[0]["perfectMatch"], true);
    assert_eq!(streams[0]["hearingImpaired"], false);
    assert_eq!(streams[0]["providerTitle"], "OpenSubtitles");
    assert_eq!(streams[0]["languageTag"], "en");
    let key = streams[0]["key"].as_str().unwrap();
    assert!(
        key.starts_with("/library/streams/search/"),
        "unexpected search key {key}"
    );
    assert!(key.len() > "/library/streams/search/".len());
    // The pre-download id is the one the stream will carry once stored.
    let id = streams[0]["id"].as_u64().unwrap();
    assert!(id > 0);
    assert_eq!(
        id,
        crate::harbinger::subtitle_provider::subtitle_stream_id("1-1", "opensubtitles", "11")
    );
}

#[tokio::test]
async fn subtitle_search_answers_empty_without_a_provider_and_never_errors() {
    let fixture = fixture();
    let _guard = provider_mock_context().await;
    // Point the providers at a closed loopback port: the search still runs
    // and answers with an empty container, never an error.
    crate::net::set_test_url_override("https://api.opensubtitles.com", "http://127.0.0.1:9");
    crate::net::set_test_url_override("https://metadata.provider.plex.tv", "http://127.0.0.1:9");
    let response = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1/subtitles?language=en",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    // Non-video and unknown items answer 404 before any provider call.
    let missing = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/9-9/subtitles?language=en",
        Body::empty(),
    )
    .await;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn subtitle_download_stores_selects_and_serves_with_timing() {
    let fixture = fixture();
    fixture.config.lock().unwrap().metadata_storage = "config".to_owned();
    let _guard = provider_mock_context().await;
    let server = wiremock::MockServer::start().await;
    crate::net::set_test_url_override("https://api.opensubtitles.com", &server.uri());
    mount_opensubtitles_mocks(&server).await;

    let response = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1/subtitles?language=en",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), usize::MAX).await.unwrap(),
    )
    .unwrap();
    let streams = body["MediaContainer"]["Stream"].as_array().unwrap().clone();
    let stream_id = streams[0]["id"].as_u64().unwrap();
    let key = streams[0]["key"].as_str().unwrap().to_owned();

    let put = send(
        &fixture.app,
        Method::PUT,
        &format!("/library/metadata/1-1/subtitles?key={key}"),
        Body::empty(),
    )
    .await;
    assert_eq!(put.status(), StatusCode::OK);

    // The background download lands: the record exists and the bytes are
    // stored in the config object store, never beside the media.
    let stored = wait_for_subtitle_condition(|| {
        fixture
            .db
            .lock()
            .unwrap()
            .prepare("SELECT COUNT(*) FROM downloaded_subtitles WHERE stream_id = ?1")
            .ok()
            .and_then(|mut statement| {
                statement
                    .query_row([stream_id as i64], |row| row.get::<_, i64>(0))
                    .ok()
            })
            .is_some_and(|count| count > 0)
    })
    .await;
    assert!(stored, "downloaded subtitle record never landed");
    let storage_path: String = fixture
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT storage_path FROM downloaded_subtitles WHERE stream_id = ?1",
            [stream_id as i64],
            |row| row.get(0),
        )
        .unwrap();
    let mid = crate::media_store::short_id("1-1");
    let config_object_dir = fixture
        .root
        .join("config/data")
        .join(&mid[..2])
        .join(&mid);
    assert!(
        std::path::PathBuf::from(&storage_path).starts_with(&config_object_dir),
        "config storage must keep the download in {config_object_dir:?}, got {storage_path:?}"
    );
    assert!(
        !fixture.root.join("media").join("Demo.en.download.srt").exists(),
        "downloaded subtitles must not become sidecars in the media folder"
    );
    // Config storage never adds a subtitle file beside the media.
    assert!(!fixture.root.join("media").join("Demo.en.2.srt").exists());

    // The stream appears in the item's metadata and is the selected one.
    let downloaded = wait_for_metadata_stream(&fixture, stream_id)
        .await
        .expect("downloaded subtitle missing from the part's stream list");
    assert_eq!(downloaded["streamType"], 3);
    assert_eq!(downloaded["selected"], true);
    assert_eq!(downloaded["external"], true);
    assert_eq!(downloaded["key"], format!("/library/streams/{stream_id}"));

    // Serving applies format conversion; the stored bytes stay untouched.
    let served = send(
        &fixture.app,
        Method::GET,
        &format!("/library/streams/{stream_id}.srt"),
        Body::empty(),
    )
    .await;
    assert_eq!(served.status(), StatusCode::OK);
    let contents = body_string(served).await;
    assert!(contents.contains("Downloaded hello"), "{contents}");

    // A stored timing correction is applied at delivery, not in the bytes.
    {
        let db = fixture.db.lock().unwrap();
        db.execute(
            "UPDATE downloaded_subtitles SET timing_offset_ms = -500 WHERE stream_id = ?1",
            [stream_id as i64],
        )
        .unwrap();
    }
    let retimed = send(
        &fixture.app,
        Method::GET,
        &format!("/library/streams/{stream_id}.srt"),
        Body::empty(),
    )
    .await;
    assert_eq!(retimed.status(), StatusCode::OK);
    let contents = body_string(retimed).await;
    assert!(contents.contains("00:00:00,500 --> 00:00:01,500"), "{contents}");
}

#[tokio::test]
async fn subtitle_media_storage_keeps_downloads_in_the_mid_object_directory() {
    let fixture = fixture();
    fixture.config.lock().unwrap().metadata_storage = "media".to_owned();
    let _guard = provider_mock_context().await;
    let server = wiremock::MockServer::start().await;
    crate::net::set_test_url_override("https://api.opensubtitles.com", &server.uri());
    mount_opensubtitles_mocks(&server).await;

    let response = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1/subtitles?language=en",
        Body::empty(),
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let body: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), usize::MAX).await.unwrap(),
    )
    .unwrap();
    let stream_id = body["MediaContainer"]["Stream"][0]["id"].as_u64().unwrap();
    let key = body["MediaContainer"]["Stream"][0]["key"]
        .as_str()
        .unwrap()
        .to_owned();
    let put = send(
        &fixture.app,
        Method::PUT,
        &format!("/library/metadata/1-1/subtitles?key={key}"),
        Body::empty(),
    )
    .await;
    assert_eq!(put.status(), StatusCode::OK);

    let stored = wait_for_subtitle_condition(|| {
        fixture
            .db
            .lock()
            .unwrap()
            .query_row(
                "SELECT storage_path FROM downloaded_subtitles WHERE stream_id = ?1",
                [stream_id as i64],
                |row| row.get::<_, Option<String>>(0),
            )
            .ok()
            .flatten()
            .is_some()
    })
    .await;
    assert!(stored, "downloaded subtitle never recorded a storage path");
    let storage_path: String = fixture
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT storage_path FROM downloaded_subtitles WHERE stream_id = ?1",
            [stream_id as i64],
            |row| row.get(0),
        )
        .unwrap();
    let mid = crate::media_store::short_id("1-1");
    let object_dir = fixture
        .root
        .join("media/.hbgr/objects")
        .join(&mid);
    let sidecar = std::path::PathBuf::from(&storage_path);
    assert!(
        sidecar.starts_with(&object_dir),
        "media storage must keep the download in {object_dir:?}, got {sidecar:?}"
    );
    assert!(
        !fixture.root.join("media").join("Demo.en.2.srt").exists(),
        "a subtitle must never be written beside the media file"
    );
    let sidecar_bytes = std::fs::read(&sidecar).unwrap();
    assert!(String::from_utf8_lossy(&sidecar_bytes).contains("Downloaded hello"));
    // The user's own sidecar is untouched.
    let own = std::fs::read(fixture.root.join("media").join("Demo.en.srt")).unwrap();
    assert!(String::from_utf8_lossy(&own).contains("Hello"));

    // The stored subtitle is listed once, as the downloaded stream, not again
    // as an external subtitle file.
    let downloaded = wait_for_metadata_stream(&fixture, stream_id)
        .await
        .expect("downloaded stream missing from the part's stream list");
    assert_eq!(downloaded["downloaded"], true);
    let metadata = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1",
        Body::empty(),
    )
    .await;
    let metadata: serde_json::Value = serde_json::from_slice(
        &to_bytes(metadata.into_body(), usize::MAX).await.unwrap(),
    )
    .unwrap();
    let streams = metadata["MediaContainer"]["Metadata"][0]["Media"][0]["Part"][0]["Stream"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let sidecar_external_id = plex_external_subtitle_id(&media, &sidecar);
    assert!(
        streams
            .iter()
            .all(|stream| stream["id"].as_u64() != Some(sidecar_external_id)),
        "the written sidecar must not also appear as an external track: {streams:#?}"
    );
    assert_eq!(
        streams
            .iter()
            .filter(|stream| stream["downloaded"] == true)
            .count(),
        1
    );

    // Serving reads the stored object; switching off deletes it and keeps the
    // user's own subtitle.
    let served = send(
        &fixture.app,
        Method::GET,
        &format!("/library/streams/{stream_id}.srt"),
        Body::empty(),
    )
    .await;
    assert_eq!(served.status(), StatusCode::OK);
    assert!(body_string(served).await.contains("Downloaded hello"));
    let off = send(
        &fixture.app,
        Method::PUT,
        &format!("/library/parts/{}?subtitleStreamID=0", fixture.part_id),
        Body::empty(),
    )
    .await;
    assert_eq!(off.status(), StatusCode::OK);
    let removed = wait_for_subtitle_condition(|| !sidecar.exists()).await;
    assert!(removed, "delete-on-switch must remove the written sidecar");
    assert!(fixture.root.join("media").join("Demo.en.srt").exists());
}

#[tokio::test]
async fn generated_subtitles_stay_in_the_item_mid_directory() {
    // @rules.subtitles.subtitle_storage_mid: generated files live in the MID
    // object directory in both storage modes, never beside the media file.
    let fixture = fixture();
    let media = fixture.state.media.read().unwrap()[0].clone();
    let mid = crate::media_store::short_id(&media.id);
    let config_dir = fixture.root.join("config/data").join(&mid[..2]).join(&mid);
    let media_dir = fixture
        .root
        .join("media/.hbgr/objects")
        .join(&mid);

    fixture.config.lock().unwrap().metadata_storage = "config".to_owned();
    assert_eq!(
        super::configured_bilingual_subtitle_path(&fixture.state, &media, "en", "vi", "srt"),
        config_dir.join("en-vi.srt")
    );
    assert_eq!(
        super::configured_single_subtitle_path(&fixture.state, &media, "vi", "srt"),
        config_dir.join("vi.srt")
    );

    fixture.config.lock().unwrap().metadata_storage = "media".to_owned();
    assert_eq!(
        super::configured_bilingual_subtitle_path(&fixture.state, &media, "en", "vi", "srt"),
        media_dir.join("en-vi.srt")
    );
    assert_eq!(
        super::configured_single_subtitle_path(&fixture.state, &media, "vi", "srt"),
        media_dir.join("vi.srt")
    );
    assert!(
        !fixture.root.join("media").join("Demo.en-vi.srt").exists(),
        "generated subtitles must not be written beside the media file"
    );
}

#[tokio::test]
async fn subtitle_delete_on_switch_and_delete_route() {
    let fixture = fixture();
    let _guard = provider_mock_context().await;
    let server = wiremock::MockServer::start().await;
    crate::net::set_test_url_override("https://api.opensubtitles.com", &server.uri());
    mount_opensubtitles_mocks(&server).await;

    let response = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1/subtitles?language=en",
        Body::empty(),
    )
    .await;
    let body: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), usize::MAX).await.unwrap(),
    )
    .unwrap();
    let stream_id = body["MediaContainer"]["Stream"][0]["id"].as_u64().unwrap();
    let key = body["MediaContainer"]["Stream"][0]["key"]
        .as_str()
        .unwrap()
        .to_owned();
    let put = send(
        &fixture.app,
        Method::PUT,
        &format!("/library/metadata/1-1/subtitles?key={key}"),
        Body::empty(),
    )
    .await;
    assert_eq!(put.status(), StatusCode::OK);
    let stored = wait_for_subtitle_condition(|| {
        fixture
            .db
            .lock()
            .unwrap()
            .prepare("SELECT COUNT(*) FROM downloaded_subtitles WHERE stream_id = ?1")
            .ok()
            .and_then(|mut statement| {
                statement
                    .query_row([stream_id as i64], |row| row.get::<_, i64>(0))
                    .ok()
            })
            .is_some_and(|count| count > 0)
    })
    .await;
    assert!(stored);

    // Selecting off deletes the downloaded searched subtitle
    // (@rules.subtitles.delete_on_switch) but never touches sidecars.
    let off = send(
        &fixture.app,
        Method::PUT,
        &format!("/library/parts/{}?subtitleStreamID=0", fixture.part_id),
        Body::empty(),
    )
    .await;
    assert_eq!(off.status(), StatusCode::OK);
    let gone = wait_for_subtitle_condition(|| {
        fixture
            .db
            .lock()
            .unwrap()
            .prepare("SELECT COUNT(*) FROM downloaded_subtitles WHERE stream_id = ?1")
            .ok()
            .and_then(|mut statement| {
                statement
                    .query_row([stream_id as i64], |row| row.get::<_, i64>(0))
                    .ok()
            })
            .is_some_and(|count| count == 0)
    })
    .await;
    assert!(gone, "downloaded subtitle survived the selection switch");
    let served = send(
        &fixture.app,
        Method::GET,
        &format!("/library/streams/{stream_id}.srt"),
        Body::empty(),
    )
    .await;
    assert_eq!(served.status(), StatusCode::NOT_FOUND);
    assert!(fixture.root.join("media").join("Demo.en.srt").exists());

    // The delete route removes a downloaded subtitle and 404s afterwards.
    let response = send(
        &fixture.app,
        Method::GET,
        "/library/metadata/1-1/subtitles?language=en",
        Body::empty(),
    )
    .await;
    let body: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), usize::MAX).await.unwrap(),
    )
    .unwrap();
    let stream_id = body["MediaContainer"]["Stream"][0]["id"].as_u64().unwrap();
    let key = body["MediaContainer"]["Stream"][0]["key"]
        .as_str()
        .unwrap()
        .to_owned();
    let put = send(
        &fixture.app,
        Method::PUT,
        &format!("/library/metadata/1-1/subtitles?key={key}"),
        Body::empty(),
    )
    .await;
    assert_eq!(put.status(), StatusCode::OK);
    let stored = wait_for_subtitle_condition(|| {
        fixture
            .db
            .lock()
            .unwrap()
            .prepare("SELECT COUNT(*) FROM downloaded_subtitles WHERE stream_id = ?1")
            .ok()
            .and_then(|mut statement| {
                statement
                    .query_row([stream_id as i64], |row| row.get::<_, i64>(0))
                    .ok()
            })
            .is_some_and(|count| count > 0)
    })
    .await;
    assert!(stored);
    let deleted = send(
        &fixture.app,
        Method::DELETE,
        &format!("/library/streams/{stream_id}"),
        Body::empty(),
    )
    .await;
    assert_eq!(deleted.status(), StatusCode::NO_CONTENT);
    let again = send(
        &fixture.app,
        Method::DELETE,
        &format!("/library/streams/{stream_id}"),
        Body::empty(),
    )
    .await;
    assert_eq!(again.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn web_subtitle_search_download_and_status_flow() {
    let fixture = fixture();
    let _guard = provider_mock_context().await;
    let server = wiremock::MockServer::start().await;
    crate::net::set_test_url_override("https://api.opensubtitles.com", &server.uri());
    mount_opensubtitles_mocks(&server).await;

    let search = send(
        &fixture.app,
        Method::GET,
        &format!("/web/subtitle-search?id={}&language=en", demo_nav()),
        Body::empty(),
    )
    .await;
    assert_eq!(search.status(), StatusCode::OK);
    let search: serde_json::Value = serde_json::from_slice(
        &to_bytes(search.into_body(), usize::MAX).await.unwrap(),
    )
    .unwrap();
    assert_eq!(search["available"], true);
    let results = search["results"].as_array().unwrap().clone();
    assert!(!results.is_empty());
    let token = results[0]["token"].as_str().unwrap().to_owned();
    let stream_id = results[0]["streamId"].as_u64().unwrap();

    let download = fixture
        .app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/web/subtitle-download")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({ "id": demo_nav(), "token": token }).to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(download.status(), StatusCode::OK);

    let status = wait_for_web_download_status(&fixture, stream_id)
        .await
        .expect("web download never completed");
    let url = status["track"]["url"].as_str().unwrap().to_owned();
    let served = send(&fixture.app, Method::GET, &url, Body::empty()).await;
    assert_eq!(served.status(), StatusCode::OK);
    let contents = body_string(served).await;
    assert!(contents.contains("Downloaded hello"), "{contents}");
    assert!(contents.contains("WEBVTT"), "{contents}");
}

#[tokio::test]
async fn subtitle_settings_save_and_persist() {
    let fixture = fixture();
    let saved = send_form(
        &fixture.app,
        Method::POST,
        "/settings/subtitles",
        "subtitle_provider_api_key=test-key&subtitle_automatic_download=true\
         &subtitle_minimum_score=75",
    )
    .await;
    assert_eq!(saved.status(), StatusCode::SEE_OTHER);
    {
        let config = fixture.config.lock().unwrap();
        assert_eq!(config.subtitle_provider_api_key.as_deref(), Some("test-key"));
        assert!(config.subtitle_automatic_download);
        assert_eq!(config.subtitle_minimum_score, 75);
    }
    // The settings persist in the database and restore on startup
    // (@rules.subtitles.search_settings_persistence).
    let db = fixture.db.lock().unwrap();
    let mut restored = fixture.config.lock().unwrap().clone();
    restored.subtitle_provider_api_key = None;
    restored.subtitle_automatic_download = false;
    restored.subtitle_minimum_score = 0;
    super::apply_stored_settings(&db, &mut restored);
    assert_eq!(restored.subtitle_provider_api_key.as_deref(), Some("test-key"));
    assert!(restored.subtitle_automatic_download);
    assert_eq!(restored.subtitle_minimum_score, 75);
}

#[tokio::test]
async fn built_in_player_offers_subtitle_search_and_settings_section() {
    let fixture = fixture();
    let watch_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/watch.js", Body::empty()).await,
    )
    .await;
    assert!(watch_js.contains("subtitle-search-button"));
    assert!(watch_js.contains("subtitle-search-dialog"));
    assert!(watch_js.contains("Search subtitles online"));
    assert!(watch_js.contains("translate-lang-select"));
    assert!(watch_js.contains("player-cc-dialog"));
    assert!(watch_js.contains("player-settings-dialog"));
    let view_js = body_string(
        send(&fixture.app, Method::GET, "/web/views/settings.js", Body::empty())
            .await,
    )
    .await;
    assert!(view_js.contains("Subtitle search &amp; download"));
    assert!(view_js.contains("subtitle-search-form"));
    // The note names the current metadata storage location for downloads.
    assert!(view_js.contains("Downloaded subtitles are stored in the config folder, deduplicated by content."));
    assert!(view_js.contains("Downloaded subtitles are written beside each media file (Demo.mkv → Demo.en.srt)"));
    let settings = send(
        &fixture.app,
        Method::GET,
        "/api/web/settings",
        Body::empty(),
    )
    .await;
    let settings: serde_json::Value = serde_json::from_slice(
        &to_bytes(settings.into_body(), 1_000_000).await.unwrap(),
    )
    .unwrap();
    assert_eq!(settings["subtitleSearch"]["available"], true);
    assert_eq!(settings["subtitleSearch"]["automaticDownload"], false);
    assert_eq!(settings["subtitleSearch"]["minimumScore"], 60);
    assert_eq!(settings["subtitleSearch"]["storage"], "media");
}

// --- rusty-chromaprint season fingerprint detection -----------------------

fn chromaprint_test_melody(seed: u64, milliseconds: usize) -> Vec<i16> {
    let rate = 11_025usize;
    let samples = rate * milliseconds / 1000;
    let note_samples = rate / 8;
    let mut state = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
    let mut out = Vec::with_capacity(samples);
    let mut remaining = note_samples;
    let mut phase = 0.0f64;
    let mut frequency = 220.0f64;
    for _ in 0..samples {
        if remaining == 0 {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let step = ((state >> 33) % 12) as f64;
            frequency = 220.0 * 2f64.powf(step / 12.0);
            remaining = note_samples;
            phase = 0.0;
        }
        phase += 2.0 * std::f64::consts::PI * frequency / rate as f64;
        out.push((phase.sin() * 9_000.0 + (phase * 2.0).sin() * 1_500.0) as i16);
        remaining -= 1;
    }
    out
}

fn write_chromaprint_test_wav(path: &Path, samples: &[i16]) {
    let data_len = (samples.len() * 2) as u32;
    let mut bytes = Vec::with_capacity(44 + samples.len() * 2);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&11_025u32.to_le_bytes());
    bytes.extend_from_slice(&(11_025u32 * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn chromaprint_test_media(
    fixture_root: &Path,
    show: &str,
    season: u32,
    episode: u32,
    samples: &[i16],
) -> Media {
    let far: String = show.chars().filter(|c| !c.is_whitespace()).collect();
    let name = format!("{far}.S{season:02}E{episode:02}.mkv");
    let path = fixture_root.join(format!(
        "media/{show}/Season {season:02}/{name}"
    ));
    write_chromaprint_test_wav(&path, samples);
    let size = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
    Media {
        id: format!("cp-{}-s{season:02}e{episode:02}", show.replace(' ', "-")),
        title: format!("Episode {episode}"),
        path,
        size,
        container: "mkv".to_owned(),
        mime: "video/x-matroska".to_owned(),
        metadata_revision: 0,
        modified_at: 0,
    }
}

fn chromaprint_test_episode_with_intro(filler_seed: u64, intro_seed: u64, lead_ms: usize, tail_ms: usize) -> Vec<i16> {
    let mut samples = chromaprint_test_melody(filler_seed, lead_ms);
    samples.extend(chromaprint_test_melody(intro_seed, 18_000));
    samples.extend(chromaprint_test_melody(filler_seed + 500, tail_ms));
    samples
}

fn set_fixture_media(fixture: &Fixture, items: Vec<Media>) {
    *fixture.state.media.write().unwrap() = Arc::new(items);
}

fn fixture_intro_markers(fixture: &Fixture, media_id: &str) -> Vec<markers::SkipMarker> {
    let db = fixture.db.lock().unwrap();
    markers::markers_for_media(&db, media_id)
        .unwrap()
        .into_iter()
        .filter(|marker| marker.kind == markers::MarkerKind::Intro)
        .collect()
}

/// The show record is where season fingerprints live: `seasons[].fingerprint`.
fn fixture_season_fingerprint(fixture: &Fixture, show: &str, season: u32) -> serde_json::Value {
    let path = fixture.root.join(format!("media/{show}/.hbgr/show.json"));
    let record: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    record["seasons"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["number"].as_u64() == Some(u64::from(season)))
        .and_then(|entry| entry.get("fingerprint"))
        .cloned()
        .unwrap_or(serde_json::Value::Null)
}

#[tokio::test]
async fn chromaprint_detection_builds_season_fingerprint_and_reuses_it_for_new_episodes() {
    let fixture = tv_fixture();
    let show = "Chromaprint Show";
    let season_one_episode_one = chromaprint_test_media(
        &fixture.root,
        show,
        1,
        1,
        &chromaprint_test_episode_with_intro(11, 101, 3_000, 3_000),
    );
    let season_one_episode_two = chromaprint_test_media(
        &fixture.root,
        show,
        1,
        2,
        &chromaprint_test_episode_with_intro(12, 101, 5_000, 2_000),
    );
    set_fixture_media(
        &fixture,
        vec![season_one_episode_one.clone(), season_one_episode_two.clone()],
    );

    // Two episodes of season 1 build the season's intro fingerprint and mark
    // both episodes.
    let updated = super::detect_markers_for_episode(
        fixture.state.clone(),
        season_one_episode_one.clone(),
        markers::MarkerKind::Intro,
        false,
        markers::detection_threshold(None),
    )
    .await
    .unwrap();
    assert_eq!(updated, 2);

    let record = fixture_season_fingerprint(&fixture, show, 1);
    assert_eq!(record["intro"]["state"], "built");
    assert!(record["intro"]["frames"].as_str().is_some_and(|frames| !frames.is_empty()));
    assert_eq!(record["intro"]["built_from"].as_array().unwrap().len(), 2);

    for (media, expected_start) in [
        (&season_one_episode_one, 3_000i64),
        (&season_one_episode_two, 5_000i64),
    ] {
        let intro = fixture_intro_markers(&fixture, &media.id);
        assert_eq!(intro.len(), 1, "intro marker missing for {}", media.id);
        assert!(
            (intro[0].start_ms - expected_start).abs() <= 1_000,
            "intro for {} started at {} instead of ~{expected_start}",
            media.id,
            intro[0].start_ms
        );
    }

    // Remove the first two episode files: a single newly downloaded episode
    // must resolve its intro from the stored season fingerprint alone.
    std::fs::remove_file(&season_one_episode_one.path).unwrap();
    std::fs::remove_file(&season_one_episode_two.path).unwrap();
    let season_one_episode_three = chromaprint_test_media(
        &fixture.root,
        show,
        1,
        3,
        &chromaprint_test_episode_with_intro(13, 101, 7_000, 3_000),
    );
    set_fixture_media(&fixture, vec![season_one_episode_three.clone()]);
    let updated = super::detect_markers_for_episode(
        fixture.state.clone(),
        season_one_episode_three.clone(),
        markers::MarkerKind::Intro,
        false,
        markers::detection_threshold(None),
    )
    .await
    .unwrap();
    assert_eq!(updated, 1);
    let intro = fixture_intro_markers(&fixture, &season_one_episode_three.id);
    assert_eq!(intro.len(), 1);
    assert!(
        (intro[0].start_ms - 7_000).abs() <= 1_000,
        "solo episode intro started at {} instead of ~7000",
        intro[0].start_ms
    );

    // Season 9 brings back season 1's theme: a single season 9 episode
    // inherits from any other season of the show that has a fingerprint.
    let season_nine_episode_one = chromaprint_test_media(
        &fixture.root,
        show,
        9,
        1,
        &chromaprint_test_episode_with_intro(19, 101, 4_000, 2_000),
    );
    set_fixture_media(&fixture, vec![season_nine_episode_one.clone()]);
    let updated = super::detect_markers_for_episode(
        fixture.state.clone(),
        season_nine_episode_one.clone(),
        markers::MarkerKind::Intro,
        false,
        markers::detection_threshold(None),
    )
    .await
    .unwrap();
    assert!(updated >= 1);
    let record = fixture_season_fingerprint(&fixture, show, 9);
    assert_eq!(record["intro"]["state"], "built");
    assert_eq!(record["intro"]["inherited_from"], 1);
    let intro = fixture_intro_markers(&fixture, &season_nine_episode_one.id);
    assert_eq!(intro.len(), 1);
    assert!(
        (intro[0].start_ms - 4_000).abs() <= 1_000,
        "season 9 intro started at {} instead of ~4000",
        intro[0].start_ms
    );
}

#[tokio::test]
async fn chromaprint_template_verdict_is_deferred_and_refuted_after_three_failures() {
    let fixture = tv_fixture();
    let show = "Verdict Show";
    let s01e01 = chromaprint_test_media(
        &fixture.root,
        show,
        1,
        1,
        &chromaprint_test_episode_with_intro(21, 301, 3_000, 3_000),
    );
    let s01e02 = chromaprint_test_media(
        &fixture.root,
        show,
        1,
        2,
        &chromaprint_test_episode_with_intro(22, 301, 4_000, 3_000),
    );
    set_fixture_media(&fixture, vec![s01e01.clone(), s01e02.clone()]);
    super::detect_markers_for_episode(
        fixture.state.clone(),
        s01e01.clone(),
        markers::MarkerKind::Intro,
        false,
        markers::detection_threshold(None),
    )
    .await
    .unwrap();
    assert_eq!(fixture_intro_markers(&fixture, &s01e01.id).len(), 1);

    // Season 2 starts with a different theme: the first mismatch leaves the
    // verdict pending instead of rejecting the template.
    let s02e01 = chromaprint_test_media(
        &fixture.root,
        show,
        2,
        1,
        &chromaprint_test_episode_with_intro(31, 401, 3_000, 3_000),
    );
    set_fixture_media(&fixture, vec![s02e01.clone()]);
    super::detect_markers_for_episode(
        fixture.state.clone(),
        s02e01.clone(),
        markers::MarkerKind::Intro,
        false,
        markers::detection_threshold(None),
    )
    .await
    .unwrap();
    let record = fixture_season_fingerprint(&fixture, show, 2);
    assert_eq!(record["intro"]["state"], "pending");
    assert_eq!(record["intro"]["failures"], 1);
    assert!(fixture_intro_markers(&fixture, &s02e01.id).is_empty());

    // The next episode still checks every season template and inherits.
    let s02e02 = chromaprint_test_media(
        &fixture.root,
        show,
        2,
        2,
        &chromaprint_test_episode_with_intro(32, 301, 6_000, 3_000),
    );
    set_fixture_media(&fixture, vec![s02e01.clone(), s02e02.clone()]);
    super::detect_markers_for_episode(
        fixture.state.clone(),
        s02e02.clone(),
        markers::MarkerKind::Intro,
        false,
        markers::detection_threshold(None),
    )
    .await
    .unwrap();
    let record = fixture_season_fingerprint(&fixture, show, 2);
    assert_eq!(record["intro"]["state"], "built");
    assert_eq!(record["intro"]["inherited_from"], 1);
    assert_eq!(fixture_intro_markers(&fixture, &s02e02.id).len(), 1);

    // Season 3 keeps changing its theme: three consecutive mismatches refute
    // the template and the season stays fail-closed.
    for episode in 1..=3u32 {
        let media = chromaprint_test_media(
            &fixture.root,
            show,
            3,
            episode,
            &chromaprint_test_episode_with_intro(
                40 + u64::from(episode) * 10,
                500 + u64::from(episode) * 50,
                3_000,
                3_000,
            ),
        );
        set_fixture_media(&fixture, vec![media.clone()]);
        super::detect_markers_for_episode(
            fixture.state.clone(),
            media.clone(),
            markers::MarkerKind::Intro,
            false,
            markers::detection_threshold(None),
        )
        .await
        .unwrap();
        assert!(fixture_intro_markers(&fixture, &media.id).is_empty());
    }
    let record = fixture_season_fingerprint(&fixture, show, 3);
    assert_eq!(record["intro"]["state"], "refuted");
    assert!(record["intro"]["failures"].as_u64().unwrap() >= 3);
}

#[tokio::test]
async fn chromaprint_unbuildable_season_refutes_after_one_pass_and_stops_re_decoding() {
    let fixture = tv_fixture();
    let show = "Chromaprint Unbuildable Show";
    // Two episodes with unrelated melodies: no recurring segment exists for
    // the season fingerprint to build from, so the build fails — the same
    // shape as a real show whose episodes never share a theme above the
    // threshold. The intro kind keeps the test off the credits path's
    // duration requirement; the fail-closed recording is kind-agnostic.
    let episode_one = chromaprint_test_media(
        &fixture.root,
        show,
        1,
        1,
        &chromaprint_test_melody(11, 6_000),
    );
    let episode_two = chromaprint_test_media(
        &fixture.root,
        show,
        1,
        2,
        &chromaprint_test_melody(77, 9_000),
    );
    set_fixture_media(&fixture, vec![episode_one.clone(), episode_two.clone()]);

    let updated = super::detect_markers_for_episode(
        fixture.state.clone(),
        episode_one.clone(),
        markers::MarkerKind::Intro,
        false,
        markers::detection_threshold(None),
    )
    .await
    .unwrap();
    assert_eq!(updated, 0, "unrelated windows must not mark anything");
    assert!(fixture_intro_markers(&fixture, &episode_one.id).is_empty());

    // Regression: a first failed build must record a refuted slot naming the
    // attempted episodes. While the slot was absent nothing was recorded, so
    // every scan re-decoded both windows forever while updating nothing.
    let record = fixture_season_fingerprint(&fixture, show, 1);
    assert_eq!(record["intro"]["state"], "refuted");
    let failed = record["intro"]["failed_episodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value.as_str().unwrap_or_default().to_owned())
        .collect::<Vec<_>>();
    assert_eq!(failed, vec!["S01E01".to_owned(), "S01E02".to_owned()]);

    // A later scan sees the refuted slot with every episode recorded: the
    // gate skips the rebuild, so nothing is re-decoded and nothing changes.
    let updated = super::detect_markers_for_episode(
        fixture.state.clone(),
        episode_one.clone(),
        markers::MarkerKind::Intro,
        false,
        markers::detection_threshold(None),
    )
    .await
    .unwrap();
    assert_eq!(updated, 0);
    let record_again = fixture_season_fingerprint(&fixture, show, 1);
    assert_eq!(record_again["intro"]["state"], "refuted");
    assert_eq!(
        record_again["intro"]["failed_episodes"],
        record["intro"]["failed_episodes"]
    );
}

#[tokio::test]
async fn chromaprint_missed_episode_falls_back_to_introdb_and_stops_re_decoding() {
    let _prompt = provider_mock_context().await;
    let fixture = tv_fixture();
    let show = "IntroDB Fallback Show";
    let root = fixture.root.join("media");
    let show_directory = root.join(show);
    let mut record = super::metadata_records::ShowRecord::new(
        super::metadata_records::show_id_for(1, std::path::Path::new(show)),
        show.to_owned(),
    );
    record.tmdb_id = Some(987654);
    super::metadata_records::write_show_record(
        &fixture.state,
        1,
        &root,
        &show_directory,
        &record,
    )
    .unwrap();

    // Two episodes share the season's opening theme; the special has its own.
    let episode_one = chromaprint_test_media(
        &fixture.root,
        show,
        1,
        1,
        &chromaprint_test_episode_with_intro(11, 101, 3_000, 3_000),
    );
    let episode_two = chromaprint_test_media(
        &fixture.root,
        show,
        1,
        2,
        &chromaprint_test_episode_with_intro(12, 101, 5_000, 2_000),
    );
    let special = chromaprint_test_media(
        &fixture.root,
        show,
        1,
        3,
        &chromaprint_test_episode_with_intro(13, 777, 4_000, 3_000),
    );
    set_fixture_media(
        &fixture,
        vec![episode_one.clone(), episode_two.clone(), special.clone()],
    );

    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/media"))
        .and(wiremock::matchers::query_param("tmdb_id", "987654"))
        .respond_with(wiremock::ResponseTemplate::new(200).set_body_json(
            serde_json::json!({
                "tvdb_id": 987654,
                "type": "tv",
                "intro": [{"start_ms": 0, "end_ms": 30000}]
            }),
        ))
        .mount(&server)
        .await;
    crate::net::set_test_url_override("https://api.theintrodb.org/v4", &server.uri());

    let updated = super::detect_markers_for_episode(
        fixture.state.clone(),
        episode_one.clone(),
        markers::MarkerKind::Intro,
        false,
        markers::detection_threshold(None),
    )
    .await
    .unwrap();
    assert_eq!(updated, 3, "two detected markers plus one fallback marker");

    for media in [&episode_one, &episode_two] {
        let intro = fixture_intro_markers(&fixture, &media.id);
        assert_eq!(intro.len(), 1, "detected intro missing for {}", media.id);
        assert_eq!(intro[0].source, "detected");
    }
    let fallback = fixture_intro_markers(&fixture, &special.id);
    assert_eq!(fallback.len(), 1, "the missed episode has no fallback marker");
    assert_eq!(fallback[0].source, "introdb");
    assert_eq!(fallback[0].start_ms, 0);
    assert_eq!(fallback[0].end_ms, 30_000);

    let season_record = fixture_season_fingerprint(&fixture, show, 1);
    assert_eq!(season_record["intro"]["state"], "built");
    assert!(
        season_record["intro"]["unmatched_episodes"]
            .get("S01E03")
            .and_then(|value| value.as_str())
            .is_some(),
        "the miss must be recorded against the fingerprint: {season_record}"
    );

    let all_first = server.received_requests().await.unwrap();
    let urls: Vec<String> = all_first.iter().map(|request| request.url.to_string()).collect();
    let requests_after_first = all_first
        .iter()
        .filter(|request| request.url.query().is_some_and(|query| query.contains("tmdb_id=987654")))
        .count();
    assert_eq!(requests_after_first, 1, "{urls:?}");
    let first_miss_key = season_record["intro"]["unmatched_episodes"]["S01E03"]
        .as_str()
        .unwrap()
        .to_owned();

    let updated = super::detect_markers_for_episode(
        fixture.state.clone(),
        episode_one.clone(),
        markers::MarkerKind::Intro,
        false,
        markers::detection_threshold(None),
    )
    .await
    .unwrap();
    assert_eq!(updated, 0);
    let requests_after_second = server
        .received_requests()
        .await
        .unwrap()
        .into_iter()
        .filter(|request| request.url.query().is_some_and(|query| query.contains("tmdb_id=987654")))
        .count();
    assert_eq!(
        requests_after_second, requests_after_first,
        "a settled fallback must not re-query TheIntroDB"
    );
    let season_record = fixture_season_fingerprint(&fixture, show, 1);
    assert_eq!(
        season_record["intro"]["unmatched_episodes"]["S01E03"].as_str(),
        Some(first_miss_key.as_str()),
        "the same miss stays recorded when nothing changed"
    );

    // Audit A1: a different detection threshold must retry the window instead
    // of trusting a miss recorded under another threshold, re-recording the
    // miss against the new threshold.
    let updated = super::detect_markers_for_episode(
        fixture.state.clone(),
        episode_one.clone(),
        markers::MarkerKind::Intro,
        false,
        markers::detection_threshold(Some(9.5)),
    )
    .await
    .unwrap();
    assert_eq!(updated, 0);
    let season_record = fixture_season_fingerprint(&fixture, show, 1);
    let retried_miss_key = season_record["intro"]["unmatched_episodes"]["S01E03"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert_ne!(
        retried_miss_key, first_miss_key,
        "a changed threshold must re-record the miss under the new threshold"
    );
    assert_eq!(
        server
            .received_requests()
            .await
            .unwrap()
            .into_iter()
            .filter(|request| request
                .url
                .query()
                .is_some_and(|query| query.contains("tmdb_id=987654")))
            .count(),
        requests_after_first,
        "a changed threshold must not re-query a settled IntroDB fallback"
    );

    // Audit A2: an episode that later matches the fingerprint gets a detected
    // marker and its stale miss entry is cleared.
    write_chromaprint_test_wav(
        &special.path,
        &chromaprint_test_episode_with_intro(13, 101, 4_000, 4_000),
    );
    let mut matched_special = special.clone();
    matched_special.size = std::fs::metadata(&special.path).unwrap().len();
    set_fixture_media(
        &fixture,
        vec![episode_one.clone(), episode_two.clone(), matched_special],
    );
    let updated = super::detect_markers_for_episode(
        fixture.state.clone(),
        episode_one.clone(),
        markers::MarkerKind::Intro,
        false,
        markers::detection_threshold(None),
    )
    .await
    .unwrap();
    assert_eq!(updated, 1);
    let intro = fixture_intro_markers(&fixture, &special.id);
    assert_eq!(intro.len(), 1);
    assert_eq!(intro[0].source, "detected");
    let season_record = fixture_season_fingerprint(&fixture, show, 1);
    assert!(
        season_record["intro"]["unmatched_episodes"]
            .get("S01E03")
            .is_none(),
        "a matched episode must clear its stale miss entry: {season_record}"
    );
}

#[test]
fn season_fingerprint_show_record_writes_are_atomic_and_preserve_metadata() {
    let fixture = tv_fixture();
    let root = fixture.root.join("media");
    let show_directory = root.join("Record Test Show");
    let mut fingerprint = markers::SeasonFingerprint::new();
    fingerprint.set_slot(
        markers::MarkerKind::Intro,
        Some(markers::FingerprintSlot::built(
            vec![7, 8, 9],
            18_000,
            "S01E01".to_owned(),
            2.0,
            vec!["S01E01".to_owned()],
        )),
    );
    use super::metadata_records;
    metadata_records::write_season_fingerprint(
        &fixture.state,
        1,
        &root,
        &show_directory,
        "Record Test Show",
        1,
        &fingerprint,
    )
    .unwrap();
    let stored = metadata_records::read_season_fingerprint(
        &fixture.state,
        1,
        &root,
        &show_directory,
        1,
    )
    .unwrap();
    assert_eq!(
        stored
            .slot(markers::MarkerKind::Intro)
            .and_then(|slot| slot.decoded_frames()),
        Some(vec![7, 8, 9])
    );

    // A metadata rewrite (scan/refresh path) must not erase the fingerprint
    // even though it writes a record built from its own earlier copy.
    let mut record = metadata_records::read_show_record(
        &fixture.state,
        1,
        &root,
        &show_directory,
    )
    .unwrap();
    record.title = "Renamed Show".to_owned();
    metadata_records::write_show_record(&fixture.state, 1, &root, &show_directory, &record).unwrap();
    let record =
        metadata_records::read_show_record(&fixture.state, 1, &root, &show_directory).unwrap();
    assert_eq!(record.title, "Renamed Show");
    assert!(record
        .season_record(1)
        .and_then(|season| season.fingerprint.as_ref())
        .is_some());

    // An unreadable existing record is never silently replaced with a fresh
    // one; the write fails and leaves the file untouched.
    let path = show_directory.join(".hbgr/show.json");
    std::fs::write(&path, b"{ not valid show json").unwrap();
    assert!(metadata_records::write_season_fingerprint(
        &fixture.state,
        1,
        &root,
        &show_directory,
        "Record Test Show",
        2,
        &fingerprint,
    )
    .is_err());
    assert_eq!(std::fs::read(&path).unwrap(), b"{ not valid show json");
}

#[test]
fn show_record_rewrite_preserves_fingerprint_for_seasons_missing_from_copy() {
    let fixture = tv_fixture();
    let root = fixture.root.join("media");
    let show_directory = root.join("Stale Copy Show");
    let mut fingerprint = markers::SeasonFingerprint::new();
    fingerprint.set_slot(
        markers::MarkerKind::Intro,
        Some(markers::FingerprintSlot::built(
            vec![9, 10, 11],
            18_000,
            "S02E01".to_owned(),
            1.2,
            vec!["S02E01".to_owned()],
        )),
    );
    use super::metadata_records;
    metadata_records::write_season_fingerprint(
        &fixture.state,
        1,
        &root,
        &show_directory,
        "Stale Copy Show",
        2,
        &fingerprint,
    )
    .unwrap();

    // A metadata writer whose earlier read predates the season detection holds
    // a show record with no season entries; rewriting it must keep the stored
    // season fingerprint.
    let stale = metadata_records::ShowRecord::new(
        metadata_records::show_id_for(1, std::path::Path::new("Stale Copy Show")),
        "Stale Copy Show".to_owned(),
    );
    metadata_records::write_show_record(&fixture.state, 1, &root, &show_directory, &stale).unwrap();
    let stored = metadata_records::read_season_fingerprint(
        &fixture.state,
        1,
        &root,
        &show_directory,
        2,
    )
    .unwrap();
    assert_eq!(
        stored
            .slot(markers::MarkerKind::Intro)
            .and_then(|slot| slot.decoded_frames()),
        Some(vec![9, 10, 11])
    );
}

#[test]
fn season_fingerprint_show_record_respects_config_mode() {
    let fixture = tv_fixture();
    fixture.state.config.lock().unwrap().metadata_storage = "config".to_owned();
    let root = fixture.root.join("media");
    let show_directory = root.join("Config Mode Show");
    let mut fingerprint = markers::SeasonFingerprint::new();
    fingerprint.set_slot(
        markers::MarkerKind::Intro,
        Some(markers::FingerprintSlot::built(
            vec![4, 5, 6],
            18_000,
            "S02E03".to_owned(),
            1.5,
            vec!["S02E02".to_owned(), "S02E03".to_owned()],
        )),
    );
    use super::metadata_records;
    metadata_records::write_season_fingerprint(
        &fixture.state,
        1,
        &root,
        &show_directory,
        "Config Mode Show",
        2,
        &fingerprint,
    )
    .unwrap();
    assert!(
        !show_directory.join(".hbgr").exists(),
        "config mode must not write into the media directory"
    );
    let stored = metadata_records::read_season_fingerprint(
        &fixture.state,
        1,
        &root,
        &show_directory,
        2,
    )
    .unwrap();
    assert_eq!(
        stored
            .slot(markers::MarkerKind::Intro)
            .and_then(|slot| slot.decoded_frames()),
        Some(vec![4, 5, 6])
    );
    let config_store = fixture.root.join("config");
    let config_path =
        metadata_records::show_record_path(&fixture.state, 1, &root, &show_directory).unwrap();
    assert!(config_path.exists());
    assert!(config_path.starts_with(&config_store));
    assert!(config_path.ends_with("show.json"));
}

#[test]
fn src_contains_no_server_rendered_app_views() {
    // Final guard (@rules.harbinger.spa, plans/all-spa.md step 7): no Rust
    // source builds an HTML document for web app views, and the removed
    // fallback machinery cannot creep back into the client modules.
    fn collect_rust_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                collect_rust_files(&path, out);
            } else if path.extension().and_then(|extension| extension.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    collect_rust_files(&src, &mut files);
    assert!(!files.is_empty());
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        let lower = text.to_lowercase();
        assert!(
            !lower.contains("<!doctype html>"),
            "{} builds an HTML document",
            file.display()
        );
        for needle in [
            "X-Harbinger-View",
            "x-harbinger-view",
            "data-shell-style",
            "data-spa-view-style",
            "fallbackHtml",
        ] {
            assert!(
                !text.contains(needle),
                "{} still references the removed fallback machinery: {needle}",
                file.display()
            );
        }
    }
    let web = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("web");
    let app_js = std::fs::read_to_string(web.join("app.js")).unwrap();
    for needle in [
        "X-Harbinger-View",
        "data-shell-style",
        "data-spa-view-style",
        "fallbackHtml",
        "applyPage",
        "collectStyles",
        "collectScripts",
    ] {
        assert!(
            !app_js.contains(needle),
            "web/app.js still references the removed fallback machinery: {needle}"
        );
    }
    // The only static HTML documents are the app shell and the auth page.
    let mut html = Vec::new();
    for entry in std::fs::read_dir(&web).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|extension| extension.to_str()) == Some("html") {
            html.push(path.file_name().unwrap().to_string_lossy().into_owned());
        }
    }
    html.sort();
    assert_eq!(html, vec!["auth.html".to_owned(), "index.html".to_owned()]);
}

#[test]
fn photo_media_info_panel_restores_the_224610a_rail_and_map() {
    let view = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/photo.js"));
    let watch = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/watch.js"));
    let cards = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/cards.js"));
    let styles = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/styles.css"));

    assert!(view.contains("dataset.photoExif"));
    assert!(view.contains("dataset.photoChips"));
    assert!(cards.contains("const renderPhotoViewerRail"));
    assert!(cards.contains("fileTitle.textContent = \"File\""));
    assert!(cards.contains("detailsHeading.textContent = \"Details\""));
    assert!(cards.contains("appendPhotoExifRows(detailsSection"));
    assert!(cards.contains("renderMediaInfoMap(parent, button, true, data?.map)"));
    assert!(cards.contains("const appendAdditionalPhotoInfo"));
    assert!(cards.contains("Additional EXIF"));
    assert!(styles.contains("#media-info-panel-content .photo-view-info-section"));
    assert!(styles.contains("#media-info-panel-content .photo-exif"));
    assert!(styles.contains("#media-info-panel-content .photo-map"));
    assert!(styles.contains("overflow-y: auto"));
    assert!(styles.contains("media-info-panel-out"));
    assert!(cards.contains("const photoViewer = button.dataset.photoExif !== undefined;"));
    assert!(view.contains("syncPhotoFilmstrip"));
    assert!(watch.contains("syncPhotoFilmstrip"));
    assert!(styles.contains("photo-filmstrip-in"));
    assert!(styles.contains("photo-filmstrip-out"));
}

#[test]
fn image_library_video_uses_the_shared_rail_and_jk_navigation() {
    let photo = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/photo.js"));
    let watch = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/watch.js"));
    let cards = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/cards.js"));
    let api = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/src/harbinger/api.rs"));

    assert!(photo.contains("key === \"j\""));
    assert!(photo.contains("key === \"k\""));
    assert!(watch.contains("key === \"j\""));
    assert!(watch.contains("key === \"k\""));
    assert!(watch.contains("dataset.mediaInfoRail"));
    assert!(cards.contains("const mediaInfoRailData"));
    assert!(cards.contains("appendMediaInfoObjectRows(details, value.Technical)"));
    assert!(cards.contains("renderPhotoViewerRail(mediaInfoContent, button, railData)"));
    assert!(cards.contains("appendAdditionalPhotoInfo(mediaInfoContent, value, button, railData.details)"));
    assert!(api.contains("info[\"Map\"]"));
}

#[test]
fn media_info_location_parses_ffprobe_iso6709() {
    let info = serde_json::json!({
        "format": {
            "tags": {
                "location-eng": "+10.8017+106.6847/",
                "location": "+10.8017+106.6847/"
            }
        }
    });
    let (latitude, longitude) = super::api::media_info_location(&info).expect("video GPS location");
    assert!((latitude - 10.8017).abs() < 0.00001);
    assert!((longitude - 106.6847).abs() < 0.00001);
}

#[test]
fn photo_viewer_idle_and_shortcut_navigation_hide_controls() {
    let photo = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/photo.js"));
    let watch = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/watch.js"));
    let styles = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/styles.css"));

    assert!(photo.contains("PHOTO_CONTROLS_IDLE_MS = 2500"));
    assert!(photo.contains("setPhotoControlsVisible(view, false)"));
    assert!(watch.contains("hidePlayerControls();"));
    assert!(watch.contains("setPhotoControlsVisible(imageVideoView, false)"));
    assert!(watch.contains("root.querySelector(\"#player-stage\")?.classList.add(\"controls-hidden\")"));
    assert!(styles.contains("background: rgba(10, 14, 22, .62)"));
    assert!(styles.contains("background: rgba(10, 14, 22, .78)"));
}

#[tokio::test]
async fn web_info_for_image_library_video_includes_gps_map() {
    let (fixture, mut media) = photo_fixture_with_exif(serde_json::json!({}), 1_718_000_000);
    let path = fixture.root.join("media/clip.mp4");
    std::fs::write(&path, b"fake-video-bytes").unwrap();
    media.path = path;
    media.title = "clip.mp4".to_owned();
    media.container = "mp4".to_owned();
    media.mime = "video/mp4".to_owned();
    *fixture.state.media.write().unwrap() = Arc::new(vec![media.clone()]);
    fixture.state.media_info.lock().unwrap().insert(
        media.id.clone(),
        serde_json::json!({
            "format": {
                "tags": {
                    "location": "+10.8017+106.6847/"
                }
            },
            "media": {
                "track": [
                    {"@type": "General", "Format": "Matroska"}
                ]
            }
        }),
    );

    let (status, payload) = web_json_response(
        &fixture.app,
        &format!("/web/info?id={}", media.id),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(payload["Map"]["latitude"], 10.8017);
    assert_eq!(payload["Map"]["longitude"], 106.6847);
    assert_eq!(
        payload["Location"]["Position"],
        "10.8017° N, 106.6847° E"
    );
}
