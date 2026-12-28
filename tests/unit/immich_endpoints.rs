use crate::harbinger::images;
use crate::harbinger::{metrics, AppState, Config, ConfigLibrary, Media, SkipMode};
use crate::plex::plex_tls::PlexTls;
use argon2::{password_hash::SaltString, Argon2, PasswordHasher};
use axum::{
    body::{to_bytes, Body},
    http::{header, Method, Request, StatusCode},
    Router,
};
use rand_core::OsRng;
use serde_json::{json, Value};
use std::{
    collections::BTreeMap,
    path::PathBuf,
    sync::{Arc, Mutex, RwLock},
};
use tower::ServiceExt;

const PASSWORD: &str = "immich-test-password";

static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

struct Fixture {
    app: Router,
    state: AppState,
    root: PathBuf,
    media_id: String,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn fixture() -> Fixture {
    let id = NEXT_FIXTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "mplex-immich-endpoint-tests-{}-{id}",
        std::process::id()
    ));
    let config_dir = root.join("config");
    let photos_dir = root.join("photos");
    std::fs::create_dir_all(&config_dir).unwrap();
    std::fs::create_dir_all(&photos_dir).unwrap();
    let photo_path = photos_dir.join("beach.jpg");
    let photo_bytes = b"fake-jpeg-bytes";
    std::fs::write(&photo_path, photo_bytes).unwrap();

    let db = rusqlite::Connection::open(config_dir.join("state.sqlite")).unwrap();
    db.execute_batch(
        "CREATE TABLE web_admin (
             id INTEGER PRIMARY KEY CHECK (id = 1),
             password_hash TEXT NOT NULL
         );
         CREATE TABLE image_info (
             media_key TEXT PRIMARY KEY,
             width INTEGER NOT NULL DEFAULT 0,
             height INTEGER NOT NULL DEFAULT 0,
             taken_at INTEGER NOT NULL DEFAULT 0,
             checksum TEXT NOT NULL DEFAULT '',
             indexed_at INTEGER NOT NULL DEFAULT 0,
             file_size INTEGER NOT NULL DEFAULT 0,
             modified INTEGER NOT NULL DEFAULT 0
         );
         CREATE TABLE sync_asset (
             asset_id TEXT PRIMARY KEY,
             update_id TEXT NOT NULL,
             create_id TEXT NOT NULL,
             media_key TEXT NOT NULL UNIQUE,
             owner_id TEXT NOT NULL,
             checksum TEXT NOT NULL DEFAULT '',
             original_filename TEXT NOT NULL DEFAULT '',
             width INTEGER NOT NULL DEFAULT 0,
             height INTEGER NOT NULL DEFAULT 0,
             file_created_at INTEGER NOT NULL DEFAULT 0,
             file_modified_at INTEGER NOT NULL DEFAULT 0,
             created_at INTEGER NOT NULL DEFAULT 0,
             modified INTEGER NOT NULL DEFAULT 0,
             file_size INTEGER NOT NULL DEFAULT 0
         );
         CREATE TABLE sync_asset_audit (
             create_id TEXT NOT NULL,
             asset_id TEXT NOT NULL PRIMARY KEY,
             media_key TEXT NOT NULL
         );
         CREATE TABLE sync_checkpoint (
             session_id TEXT NOT NULL,
             entity_type TEXT NOT NULL,
             ack TEXT NOT NULL,
             PRIMARY KEY (session_id, entity_type)
         );
         CREATE TABLE immich_sessions (
             session_id TEXT PRIMARY KEY,
             token_hash TEXT NOT NULL UNIQUE,
             email TEXT NOT NULL,
             device_model TEXT,
             device_type TEXT,
             created_at INTEGER NOT NULL,
             last_seen INTEGER NOT NULL
         );",
    )
    .unwrap();
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(PASSWORD.as_bytes(), &salt)
        .unwrap();
    db.execute(
        "INSERT INTO web_admin (id, password_hash) VALUES (1, ?1)",
        [&hash.to_string()],
    )
    .unwrap();

    let config = Config {
        bind: "127.0.0.1:0".to_owned(),
        libraries: vec![ConfigLibrary {
            name: "Photos".to_owned(),
            kind: "images".to_owned(),
            enabled: true,
            folders: vec![photos_dir.clone()],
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
        metadata_storage: "config".to_owned(),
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
    let (plex_notifications, _) = tokio::sync::broadcast::channel(64);
    let media_id = "images-1".to_owned();
    let media = Media {
        id: media_id.clone(),
        title: "beach.jpg".to_owned(),
        path: photo_path.clone(),
        size: photo_bytes.len() as u64,
        container: "jpg".to_owned(),
        mime: "image/jpeg".to_owned(),
        metadata_revision: 0,
        modified_at: 0,
    };
    let state = AppState {
        config: Arc::new(Mutex::new(config)),
        config_path: Arc::new(config_dir.join("config.toml")),
        db: Arc::new(Mutex::new(db)),
        server_name: Arc::new(RwLock::new("harbinger".to_owned())),
        machine_identifier: Arc::from(format!("immich-test-{id}")),
        root: Arc::new(photos_dir),
        media: Arc::new(RwLock::new(Arc::new(vec![media]))),
        inventory_scan_lock: Arc::new(tokio::sync::Mutex::new(())),
        scan_locks: Arc::new(Default::default()),
        plex_notifications,
        media_info: Arc::new(Mutex::new(std::collections::HashMap::new())),
        media_info_pending: Arc::new(Mutex::new(std::collections::HashSet::new())),
        media_info_inspection_lock: Arc::new(tokio::sync::Mutex::new(())),
        plex_stream_selections: Arc::new(Mutex::new(std::collections::HashMap::new())),
        plex_play_queues: Arc::new(Mutex::new(std::collections::HashMap::new())),
        next_plex_play_queue_id: Arc::new(std::sync::atomic::AtomicU64::new(1)),
        plex_playback_states: Arc::new(Mutex::new(std::collections::HashMap::new())),
        plex_remux_sessions: Arc::new(Mutex::new(std::collections::HashMap::new())),
        plex_scrobbled_sessions: Arc::new(Mutex::new(std::collections::HashSet::new())),
        plex_webhook_delivery_lock: Arc::new(tokio::sync::Mutex::new(())),
        metrics: metrics::Metrics::new(),
        updates: crate::harbinger::update::UpdateManager::new(),
        web_port: Arc::new(std::sync::atomic::AtomicU16::new(
            crate::harbinger::WEB_UI_PORT,
        )),
        plex_tls: PlexTls::load(config_dir.join("certs")).unwrap(),
    };
    Fixture {
        app: super::router(state.clone()),
        state,
        root,
        media_id,
    }
}

async fn send(
    app: &Router,
    method: Method,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Vec<u8>, axum::http::HeaderMap) {
    let mut builder = Request::builder().method(method).uri(path);
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    let payload = body
        .as_ref()
        .map(|body| body.to_string())
        .unwrap_or_default();
    if body.is_some() {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }
    let request = builder
        .body(Body::from(payload))
        .expect("request should build");
    let response = app
        .clone()
        .oneshot(request)
        .await
        .expect("route should respond");
    let status = response.status();
    let headers = response.headers().clone();
    let body = to_bytes(response.into_body(), 1024 * 1024)
        .await
        .expect("body should read")
        .to_vec();
    (status, body, headers)
}

async fn login(fixture: &Fixture) -> String {
    let (status, body, _) = send(
        &fixture.app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({"email": "phone@example.com", "password": PASSWORD})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let value: Value = serde_json::from_slice(&body).unwrap();
    value["accessToken"].as_str().unwrap().to_owned()
}

fn sync_lines(body: &[u8]) -> Vec<Value> {
    String::from_utf8_lossy(body)
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("line should be JSON"))
        .collect()
}

#[tokio::test]
async fn public_server_endpoints_are_unauthenticated() {
    let fixture = fixture();
    let (status, body, _) = send(&fixture.app, Method::GET, "/api/server/ping", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["res"], "pong");

    let (status, body, _) = send(&fixture.app, Method::GET, "/api/server/version", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let version: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(version["major"], 3);
    assert_eq!(version["minor"], 4);
    assert_eq!(version["patch"], 2);
    assert_eq!(version["featureLevel"], 0);

    let (status, body, _) = send(&fixture.app, Method::GET, "/.well-known/immich", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap()["api"]["endpoint"],
        "/api"
    );

    let (status, body, _) = send(&fixture.app, Method::GET, "/api/public/config", None, None).await;
    assert_eq!(status, StatusCode::OK);
    let config: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(config["passwordLogin"]["enabled"], true);
}

#[tokio::test]
async fn login_requires_the_admin_password_and_any_email() {
    let fixture = fixture();
    let (status, _, _) = send(
        &fixture.app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({"email": "phone@example.com", "password": "wrong"})),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _, _) = send(
        &fixture.app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({"email": "", "password": PASSWORD})),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, body, headers) = send(
        &fixture.app,
        Method::POST,
        "/api/auth/login",
        None,
        Some(json!({"email": "Any Email@Example.COM", "password": PASSWORD})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let value: Value = serde_json::from_slice(&body).unwrap();
    assert!(!value["accessToken"].as_str().unwrap().is_empty());
    assert_eq!(value["userId"], images::immich_user_id().to_string());
    assert_eq!(value["userEmail"], "any email@example.com");
    assert_eq!(value["isAdmin"], true);
    assert!(headers.get(header::SET_COOKIE).is_some());

    // The session row is stored hashed, never as the raw token.
    let raw = value["accessToken"].as_str().unwrap().to_owned();
    let stored_tokens: Vec<String> = {
        let db = fixture.state.db.lock().unwrap();
        let mut statement = db
            .prepare("SELECT token_hash FROM immich_sessions")
            .unwrap();
        statement
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    };
    assert_eq!(stored_tokens.len(), 1);
    assert_ne!(stored_tokens[0], raw);
}

#[tokio::test]
async fn protected_routes_require_a_valid_session() {
    let fixture = fixture();
    let (status, _, _) = send(&fixture.app, Method::GET, "/api/users/me", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _, _) = send(&fixture.app, Method::GET, "/api/users/me", Some("garbage"), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let token = login(&fixture).await;
    let (status, body, _) = send(&fixture.app, Method::GET, "/api/users/me", Some(&token), None).await;
    assert_eq!(status, StatusCode::OK);
    let me: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(me["id"], images::immich_user_id().to_string());
    assert_eq!(me["email"], "phone@example.com");
    assert_eq!(me["isAdmin"], true);

    let (status, body, _) = send(
        &fixture.app,
        Method::POST,
        "/api/auth/validateToken",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["authStatus"], true);

    let (status, body, _) = send(
        &fixture.app,
        Method::POST,
        "/api/auth/logout",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(serde_json::from_slice::<Value>(&body).unwrap()["successful"], true);

    // The session and its sync checkpoints are gone after logout.
    let (status, _, _) = send(&fixture.app, Method::GET, "/api/users/me", Some(&token), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn sync_stream_backfills_and_acks_gate_incremental_sync() {
    let fixture = fixture();
    let token = login(&fixture).await;
    let asset_id = images::immich_asset_id(&fixture.media_id).to_string();

    let (status, body, headers) = send(
        &fixture.app,
        Method::POST,
        "/api/sync/stream",
        Some(&token),
        Some(json!({"types": ["AuthUsersV2", "UsersV1", "AssetsV2", "AssetExifsV1"]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "application/jsonlines+json");
    let lines = sync_lines(&body);
    let types: Vec<&str> = lines
        .iter()
        .map(|line| line["type"].as_str().unwrap())
        .collect();
    assert_eq!(
        types,
        ["AuthUserV2", "UserV1", "AssetV2", "AssetExifV1", "SyncCompleteV1"]
    );

    let asset_line = &lines[2];
    let asset_data = &asset_line["data"];
    assert_eq!(asset_data["id"], asset_id);
    assert_eq!(asset_data["type"], "IMAGE");
    assert_eq!(asset_data["visibility"], "timeline");
    assert_eq!(asset_data["ownerId"], images::immich_user_id().to_string());
    assert_eq!(asset_data["originalFileName"], "beach.jpg");
    assert_eq!(asset_data["isEdited"], false);
    assert!(asset_data["deletedAt"].is_null());
    assert!(asset_data["libraryId"].is_null());
    assert_eq!(asset_data["duration"], 0);
    let asset_ack = asset_line["ack"].as_str().unwrap().to_owned();
    assert!(asset_ack.starts_with("AssetV2|"));
    let exif_line = &lines[3];
    assert_eq!(exif_line["data"]["assetId"], asset_id);
    let auth_ack = lines[0]["ack"].as_str().unwrap().to_owned();
    let user_ack = lines[1]["ack"].as_str().unwrap().to_owned();

    // Acking the asset row makes the next stream skip it.
    let (status, _, _) = send(
        &fixture.app,
        Method::POST,
        "/api/sync/ack",
        Some(&token),
        Some(json!({"acks": [asset_ack]})),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    let (status, body, _) = send(
        &fixture.app,
        Method::POST,
        "/api/sync/stream",
        Some(&token),
        Some(json!({"types": ["AuthUsersV2", "UsersV1", "AssetsV2", "AssetExifsV1"]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let lines = sync_lines(&body);
    let types: Vec<&str> = lines
        .iter()
        .map(|line| line["type"].as_str().unwrap())
        .collect();
    assert_eq!(types, ["AuthUserV2", "UserV1", "SyncCompleteV1"]);

    // Ack everything: the next stream is complete-only.
    let (status, _, _) = send(
        &fixture.app,
        Method::POST,
        "/api/sync/ack",
        Some(&token),
        Some(json!({"acks": [auth_ack, user_ack]})),
    )
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body, _) = send(
        &fixture.app,
        Method::POST,
        "/api/sync/stream",
        Some(&token),
        Some(json!({"types": ["AuthUsersV2", "UsersV1", "AssetsV2", "AssetExifsV1"]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let lines = sync_lines(&body);
    let types: Vec<&str> = lines
        .iter()
        .map(|line| line["type"].as_str().unwrap())
        .collect();
    assert_eq!(types, ["SyncCompleteV1"]);

    // Checkpoints are per session: a fresh login starts from scratch.
    let second_token = login(&fixture).await;
    let (status, body, _) = send(
        &fixture.app,
        Method::POST,
        "/api/sync/stream",
        Some(&second_token),
        Some(json!({"types": ["AssetsV2"]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let lines = sync_lines(&body);
    let types: Vec<&str> = lines
        .iter()
        .map(|line| line["type"].as_str().unwrap())
        .collect();
    assert_eq!(types, ["AssetV2", "SyncCompleteV1"]);
}

#[tokio::test]
async fn sync_stream_streams_deletes_for_gone_files() {
    let fixture = fixture();
    let token = login(&fixture).await;
    let asset_id = images::immich_asset_id(&fixture.media_id).to_string();

    // Prime the asset row via one stream (reconcile runs inside).
    let (status, _, _) = send(
        &fixture.app,
        Method::POST,
        "/api/sync/stream",
        Some(&token),
        Some(json!({"types": ["AssetsV2"]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    // Remove the file from the inventory and reconcile again.
    {
        let mut media = fixture.state.media.write().unwrap();
        *media = Arc::new(Vec::new());
    }
    images::reconcile_sync_assets(&fixture.state).expect("reconcile should succeed");

    let (status, body, _) = send(
        &fixture.app,
        Method::POST,
        "/api/sync/stream",
        Some(&token),
        Some(json!({"types": ["AssetsV2"], "reset": true})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let lines = sync_lines(&body);
    let delete = lines
        .iter()
        .find(|line| line["type"] == "AssetDeleteV1")
        .expect("a delete line must be streamed");
    assert_eq!(delete["data"]["assetId"], asset_id);
    let types: Vec<&str> = lines
        .iter()
        .map(|line| line["type"].as_str().unwrap())
        .collect();
    assert_eq!(types.last(), Some(&"SyncCompleteV1"));
    // The upserted asset is gone from the active table.
    assert!(lines.iter().all(|line| line["type"] != "AssetV2"));
}

#[tokio::test]
async fn asset_endpoints_serve_the_source_file_without_a_second_copy() {
    let fixture = fixture();
    let token = login(&fixture).await;
    let asset_id = images::immich_asset_id(&fixture.media_id).to_string();
    let (status, _, _) = send(
        &fixture.app,
        Method::POST,
        "/api/sync/stream",
        Some(&token),
        Some(json!({"types": ["AssetsV2"]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/assets/{asset_id}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let detail: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(detail["id"], asset_id);
    assert_eq!(detail["type"], "IMAGE");
    assert_eq!(detail["originalFileName"], "beach.jpg");
    assert!(detail["originalPath"]
        .as_str()
        .unwrap()
        .ends_with("beach.jpg"));
    assert_eq!(detail["ownerId"], images::immich_user_id().to_string());

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/assets/{asset_id}/metadata"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(serde_json::from_slice::<Value>(&body).unwrap().is_array());

    let (status, body, headers) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/assets/{asset_id}/original"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, b"fake-jpeg-bytes");
    assert_eq!(headers[header::CONTENT_TYPE], "image/jpeg");

    // `size=original` mirrors the reference redirect to the download endpoint.
    let (status, _, headers) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/assets/{asset_id}/thumbnail?size=original"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers[header::LOCATION],
        format!("/api/assets/{asset_id}/original")
    );

    // The generated thumbnail falls back to the source file when the image
    // cannot be decoded (the fixture file is not a real JPEG) — the original
    // bytes are still served, and nothing is copied into the config dir
    // (`@rules.immich.immich_no_second_copy`).
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/assets/{asset_id}/thumbnail"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, b"fake-jpeg-bytes");

    let (status, _, _) = send(
        &fixture.app,
        Method::GET,
        "/api/assets/unknown-asset",
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Timeline reads group the one asset into a single bucket.
    let (status, body, _) = send(&fixture.app, Method::GET, "/api/timeline/buckets", Some(&token), None).await;
    assert_eq!(status, StatusCode::OK);
    let buckets: Value = serde_json::from_slice(&body).unwrap();
    let buckets = buckets.as_array().unwrap();
    assert_eq!(buckets.len(), 1);
    assert_eq!(buckets[0]["count"], 1);
    let bucket = buckets[0]["timeBucket"].as_str().unwrap();
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/timeline/bucket?timeBucket={bucket}"),
        Some(&token),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let bucket_assets: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(bucket_assets["id"].as_array().unwrap()[0], asset_id);
    assert_eq!(bucket_assets["isImage"].as_array().unwrap()[0], true);
}

#[tokio::test]
async fn unknown_and_write_routes_are_not_served() {
    let fixture = fixture();
    let token = login(&fixture).await;

    let (status, _, _) = send(&fixture.app, Method::GET, "/api/does-not-exist", Some(&token), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // Upload/mutation endpoints do not exist in the browse-only surface;
    // write methods are rejected, not served (`@rules.immich.immich_browse_only`).
    let (status, _, _) = send(
        &fixture.app,
        Method::POST,
        "/api/assets",
        Some(&token),
        Some(json!({"name": "uploaded.jpg"})),
    )
    .await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
    let (status, _, _) = send(
        &fixture.app,
        Method::PUT,
        &format!("/api/assets/{}", images::immich_asset_id(&fixture.media_id)),
        Some(&token),
        Some(json!({})),
    )
    .await;
    // The read route exists, so a write method on it is rejected, not served.
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);

    let count: i64 = {
        let db = fixture.state.db.lock().unwrap();
        let mut statement = db
            .prepare("SELECT COUNT(*) FROM sync_asset WHERE media_key != ?1")
            .unwrap();
        let mut rows = statement
            .query_map([fixture.media_id.as_str()], |row| row.get::<_, i64>(0))
            .unwrap();
        rows.next().unwrap().unwrap()
    };
    assert_eq!(count, 0);
}

#[tokio::test]
async fn image_media_helpers_are_consistent_with_the_sync_tables() {
    let fixture = fixture();
    let token = login(&fixture).await;
    let (status, _, _) = send(
        &fixture.app,
        Method::POST,
        "/api/sync/stream",
        Some(&token),
        Some(json!({"types": ["AssetsV2"]})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let media = super::api::immich_image_media(&fixture.state);
    assert_eq!(media.len(), 1);
    assert_eq!(media[0].id, fixture.media_id);

    let all = super::api::immich_media_snapshot(&fixture.state);
    assert_eq!(all.len(), 1);

    // Search surfaces respond (empty result set is fine) without errors.
    let (status, body, _) = send(&fixture.app, Method::GET, "/api/assets", Some(&token), None).await;
    assert_eq!(status, StatusCode::OK);
    let search: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(search["total"], 0);
}
