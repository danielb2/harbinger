use super::catalog::Catalog;
use crate::harbinger::{metrics, AppState, Config, ConfigLibrary, SkipMode};
use crate::plex::plex_tls::PlexTls;
use argon2::{password_hash::SaltString, Argon2, PasswordHasher};
use axum::{
    body::{to_bytes, Body},
    http::{header, Method, Request, StatusCode},
    Router,
};
use base64::Engine as _;
use chrono::Datelike as _;
use rand_core::OsRng;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Mutex, RwLock},
};
use tower::ServiceExt;

const PASSWORD: &str = "abs-test-password";

static NEXT_FIXTURE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

struct Fixture {
    app: Router,
    state: AppState,
    root: PathBuf,
    item_id: String,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn fixture() -> Fixture {
    Catalog::clear_cache();
    let id = NEXT_FIXTURE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "mplex-abs-endpoint-tests-{}-{id}",
        std::process::id()
    ));
    let config_dir = root.join("config");
    let library_dir = root.join("library");
    let movie_dir = root.join("movies");
    let book_dir = library_dir.join("Author One").join("Book One");
    std::fs::create_dir_all(&config_dir).unwrap();
    std::fs::create_dir_all(&book_dir).unwrap();
    std::fs::create_dir_all(&movie_dir).unwrap();
    let track_path = book_dir.join("Track 01.mp3");
    std::fs::write(&track_path, b"0123456789abcdef").unwrap();
    std::fs::write(book_dir.join("cover.jpg"), b"cover-bytes").unwrap();
    std::fs::write(
        book_dir.join("metadata.json"),
        json!({
            "title": "Harbor of Shadows",
            "subtitle": "The Lighthouse File",
            "authors": ["Nora Vale"],
            "narrators": ["Iris Quinn"],
            "series": ["Stormbound #2"],
            "genres": ["Mystery"],
            "tags": ["favorite"],
            "publishedYear": "2024",
            "publishedDate": "2024-05-17",
            "publisher": "Northwind Audio",
            "description": "A harbor town keeps a dangerous secret.",
            "isbn": "9780000000001",
            "asin": "B000000001",
            "language": "en",
            "explicit": false,
            "abridged": false,
            "chapters": [
                {"id": 1, "title": "Prologue", "start": 0.0, "end": 5.0},
                {"id": 2, "title": "The Arrival", "start": 5.0, "end": 16.0}
            ]
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(movie_dir.join("Movie Theme.mp3"), b"movie-theme").unwrap();

    let db = rusqlite::Connection::open(config_dir.join("state.sqlite")).unwrap();
    db.execute_batch(
        "CREATE TABLE users (
             id TEXT PRIMARY KEY,
             name TEXT NOT NULL,
             username TEXT UNIQUE,
             password_hash TEXT,
             user_type TEXT NOT NULL DEFAULT 'admin',
             is_active INTEGER NOT NULL DEFAULT 1,
             created_at INTEGER NOT NULL DEFAULT 0,
             last_seen INTEGER NOT NULL DEFAULT 0,
             permissions TEXT NOT NULL DEFAULT '{}',
             libraries TEXT NOT NULL DEFAULT '[]'
         );
         CREATE TABLE web_sessions (
             token_hash TEXT PRIMARY KEY,
             expires_at INTEGER NOT NULL,
             user_id TEXT
         );
         CREATE TABLE watch_progress (
             user_id TEXT NOT NULL,
             media_key TEXT NOT NULL,
             position_ms INTEGER NOT NULL DEFAULT 0,
             duration_ms INTEGER,
             watched INTEGER NOT NULL DEFAULT 0,
             hidden_from_continue INTEGER NOT NULL DEFAULT 0,
             updated_at INTEGER NOT NULL,
             finished_at INTEGER,
             chapter INTEGER,
             char_offset INTEGER,
             offset_ratio REAL,
             percent REAL,
             PRIMARY KEY (user_id, media_key)
         );
         CREATE TABLE abs_collections (
             id TEXT PRIMARY KEY,
             library_id TEXT NOT NULL,
             name TEXT NOT NULL,
             description TEXT NOT NULL DEFAULT '',
             created_at INTEGER NOT NULL,
             updated_at INTEGER NOT NULL
         );
         CREATE TABLE abs_collection_items (
             collection_id TEXT NOT NULL,
             item_id TEXT NOT NULL,
             position INTEGER NOT NULL,
             added_at INTEGER NOT NULL,
             PRIMARY KEY (collection_id, item_id)
         );
         CREATE TABLE abs_playlists (
             id TEXT PRIMARY KEY,
             library_id TEXT NOT NULL,
             user_id TEXT NOT NULL,
             name TEXT NOT NULL,
             description TEXT NOT NULL DEFAULT '',
             created_at INTEGER NOT NULL,
             updated_at INTEGER NOT NULL
         );
         CREATE TABLE abs_playlist_items (
             playlist_id TEXT NOT NULL,
             item_id TEXT NOT NULL,
             position INTEGER NOT NULL,
             added_at INTEGER NOT NULL,
             PRIMARY KEY (playlist_id, item_id)
         );
         CREATE TABLE abs_playback_sessions (
             id TEXT PRIMARY KEY,
             user_id TEXT NOT NULL,
             library_id TEXT NOT NULL,
             item_id TEXT NOT NULL,
             duration REAL NOT NULL DEFAULT 0,
             current_time REAL NOT NULL DEFAULT 0,
             time_listened REAL NOT NULL DEFAULT 0,
             start_time REAL NOT NULL DEFAULT 0,
             started_at INTEGER NOT NULL,
             updated_at INTEGER NOT NULL,
             closed_at INTEGER
         );
         CREATE TABLE abs_bookmarks (
             id TEXT PRIMARY KEY,
             user_id TEXT NOT NULL,
             item_id TEXT NOT NULL,
             time REAL NOT NULL,
             title TEXT NOT NULL,
             created_at INTEGER NOT NULL,
             updated_at INTEGER NOT NULL,
             UNIQUE (user_id, item_id, time)
         );
         CREATE TABLE abs_hidden_series (
             user_id TEXT NOT NULL,
             series_id TEXT NOT NULL,
             PRIMARY KEY (user_id, series_id)
         );",
    )
    .unwrap();
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(PASSWORD.as_bytes(), &salt)
        .unwrap();
    db.execute(
        "INSERT INTO users (id, name, username, password_hash, user_type) VALUES (?1, 'root', 'root', ?2, 'admin')",
        ["abs-test-user", &hash.to_string()],
    )
    .unwrap();
    let config = Config {
        bind: "127.0.0.1:0".to_owned(),
        libraries: vec![
            ConfigLibrary {
                name: "Audiobooks".to_owned(),
                kind: "audiobooks".to_owned(),
                enabled: true,
                folders: vec![library_dir.clone()],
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
            },
            ConfigLibrary {
                name: "Movies".to_owned(),
                kind: "movie".to_owned(),
                enabled: true,
                folders: vec![movie_dir],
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
            },
        ],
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
    let state = AppState {
        config: Arc::new(Mutex::new(config)),
        config_path: Arc::new(config_dir.join("config.toml")),
        db: Arc::new(Mutex::new(db)),
        server_name: Arc::new(RwLock::new("harbinger".to_owned())),
        machine_identifier: Arc::from(format!("abs-test-{id}")),
        root: Arc::new(library_dir),
        media: Arc::new(RwLock::new(Arc::new(Vec::new()))),
        inventory_scan_lock: Arc::new(tokio::sync::Mutex::new(())),
        scan_locks: Arc::new(Default::default()),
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
        metrics: metrics::Metrics::new(),
        updates: crate::harbinger::update::UpdateManager::new(),
        web_port: Arc::new(std::sync::atomic::AtomicU16::new(
            crate::harbinger::WEB_UI_PORT,
        )),
        plex_tls: PlexTls::load(config_dir.join("certs")).unwrap(),
    };
    let catalog = Catalog::load(&state);
    let item_id = catalog.libraries[0].items[0].id.clone();
    Fixture {
        app: super::router(state.clone()),
        state,
        root,
        item_id,
    }
}

async fn send(
    app: &Router,
    method: Method,
    path: &str,
    token: Option<&str>,
    body: Option<Value>,
    range: Option<&str>,
) -> (StatusCode, Vec<u8>, axum::http::HeaderMap) {
    let mut builder = Request::builder().method(method).uri(path);
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    if let Some(range) = range {
        builder = builder.header(header::RANGE, range);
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
    login_as(fixture, "root", PASSWORD).await
}

async fn login_as(fixture: &Fixture, username: &str, password: &str) -> String {
    let (status, body, _) = send(
        &fixture.app,
        Method::POST,
        "/login",
        None,
        Some(json!({"username": username, "password": password})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let value: Value = serde_json::from_slice(&body).unwrap();
    value["user"]["token"].as_str().unwrap().to_owned()
}

fn add_user(
    fixture: &Fixture,
    id: &str,
    username: &str,
    password: &str,
    user_type: &str,
    is_active: bool,
) {
    let db = rusqlite::Connection::open(fixture.root.join("config").join("state.sqlite")).unwrap();
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .unwrap();
    db.execute(
        "INSERT INTO users (id, name, username, password_hash, user_type, is_active)
         VALUES (?1, ?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![id, username, hash.to_string(), user_type, is_active],
    )
    .unwrap();
}

async fn login_body(fixture: &Fixture, username: &str, password: &str) -> (StatusCode, Value) {
    let (status, body, _) = send(
        &fixture.app,
        Method::POST,
        "/login",
        None,
        Some(json!({"username": username, "password": password})),
        None,
    )
    .await;
    let value = serde_json::from_slice::<Value>(&body).unwrap_or(Value::Null);
    (status, value)
}

#[tokio::test]
async fn discovery_endpoints_are_public() {
    let fixture = fixture();
    let (status, body, _) = send(&fixture.app, Method::GET, "/ping", None, None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap()["success"],
        true
    );

    let (status, body, _) = send(&fixture.app, Method::GET, "/status", None, None, None).await;
    assert_eq!(status, StatusCode::OK);
    let status = serde_json::from_slice::<Value>(&body).unwrap();
    assert_eq!(status["app"], "audiobookshelf");
    assert!(status["serverVersion"].as_str().unwrap() >= "2.26.0");

    let (status, _, _) = send(&fixture.app, Method::GET, "/healthcheck", None, None, None).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn login_rejects_bad_credentials_and_accepts_admin_password() {
    let fixture = fixture();
    let (status, _, _) = send(
        &fixture.app,
        Method::POST,
        "/login",
        None,
        Some(json!({"username": "root", "password": "wrong"})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(!login(&fixture).await.is_empty());
}

#[tokio::test]
async fn authorize_accepts_post_and_returns_the_current_user() {
    let fixture = fixture();
    let token = login(&fixture).await;

    for path in ["/api/authorize", "/abs/api/authorize"] {
        let (status, body, _) =
            send(&fixture.app, Method::POST, path, Some(&token), None, None).await;
        assert_eq!(status, StatusCode::OK);
        let value: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(value["user"]["username"], "root");
        assert!(value["serverSettings"].is_object());
        assert!(value["Source"].is_string());
    }

    let (status, _, _) = send(
        &fixture.app,
        Method::POST,
        "/api/authorize",
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, _, _) = send(
        &fixture.app,
        Method::GET,
        "/api/authorize",
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn login_uses_submitted_username_and_isolates_user_data() {
    let fixture = fixture();
    add_user(
        &fixture,
        "daniel-id",
        "daniel",
        "daniel-password",
        "guest",
        true,
    );
    add_user(
        &fixture,
        "disabled-id",
        "disabled",
        PASSWORD,
        "guest",
        false,
    );

    let (status, body) = login_body(&fixture, "daniel", "daniel-password").await;
    assert_eq!(status, StatusCode::OK);
    let user = &body["user"];
    assert_eq!(user["id"], "daniel-id");
    assert_eq!(user["username"], "daniel");
    assert_eq!(user["type"], "guest");
    let daniel_token = user["token"].as_str().unwrap().to_owned();

    // ABS looks up usernames case-insensitively.
    let (status, _) = login_body(&fixture, "DANIEL", "daniel-password").await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = login_body(&fixture, "daniel", "wrong-password").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = login_body(&fixture, "missing", PASSWORD).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = login_body(&fixture, "disabled", PASSWORD).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        "/api/me",
        Some(&daniel_token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let me: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(me["username"], "daniel");

    let root_token = login(&fixture).await;
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        "/api/me",
        Some(&root_token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let me: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(me["username"], "root");
    assert_eq!(me["type"], "root");

    let (status, _, _) = send(
        &fixture.app,
        Method::PATCH,
        &format!("/api/me/progress/{}", fixture.item_id),
        Some(&daniel_token),
        Some(json!({"currentTime": 30.0, "duration": 100.0})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/me/progress/{}", fixture.item_id),
        Some(&daniel_token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let progress: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(progress["userId"], "daniel-id");
    assert_eq!(progress["currentTime"], 30.0);

    let (status, _, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/me/progress/{}", fixture.item_id),
        Some(&root_token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        "/api/me",
        Some(&root_token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let me: Value = serde_json::from_slice(&body).unwrap();
    assert!(me["mediaProgress"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn resetting_progress_persists_and_leaves_items_in_progress() {
    let fixture = fixture();
    let token = login(&fixture).await;
    let progress_path = format!("/api/me/progress/{}", fixture.item_id);

    let (status, _, _) = send(
        &fixture.app,
        Method::PATCH,
        &progress_path,
        Some(&token),
        Some(json!({"currentTime": 30.0, "duration": 100.0})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        "/api/me/items-in-progress",
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let in_progress: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(in_progress["results"].as_array().unwrap().len(), 1);

    // Removing from Continue Listening keeps progress but hides the item from
    // every in-progress/continue shelf (the ABS client reads this flag).
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("{progress_path}/remove-from-continue-listening"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let user: Value = serde_json::from_slice(&body).unwrap();
    let progress = user["mediaProgress"]
        .as_array()
        .unwrap()
        .iter()
        .find(|progress| progress["libraryItemId"] == fixture.item_id)
        .expect("saved progress in the user payload");
    assert_eq!(progress["hideFromContinueListening"], true);
    assert_eq!(progress["currentTime"], 30.0);

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        "/api/me/items-in-progress",
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let in_progress: Value = serde_json::from_slice(&body).unwrap();
    assert!(in_progress["results"].as_array().unwrap().is_empty());

    // Marking unread (the ABS client's reset progress) deletes the row.
    let (status, _, _) = send(
        &fixture.app,
        Method::DELETE,
        &progress_path,
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = send(
        &fixture.app,
        Method::GET,
        &progress_path,
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        "/api/me",
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let user: Value = serde_json::from_slice(&body).unwrap();
    assert!(user["mediaProgress"].as_array().unwrap().is_empty());

    let (status, _, _) = send(
        &fixture.app,
        Method::DELETE,
        &progress_path,
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn reset_progress_clears_the_sidecar_so_a_rebuild_cannot_resurrect() {
    // Regression: DELETE removed the index row but left the user's
    // progress.json record, so the next catalog rebuild re-seeded the row
    // from it and the item returned to Continue Listening — a reset that
    // landed between DELETE and GET made the row flaky in this suite.
    let fixture = fixture();
    let token = login(&fixture).await;
    let progress_path = format!("/api/me/progress/{}", fixture.item_id);
    let (status, _, _) = send(
        &fixture.app,
        Method::PATCH,
        &progress_path,
        Some(&token),
        Some(json!({"currentTime": 30.0, "duration": 100.0})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = send(
        &fixture.app,
        Method::DELETE,
        &progress_path,
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // Force the rebuild that used to resurrect the row: a catalog build
    // re-seeds index rows from any surviving sidecar record.
    Catalog::clear_cache();
    let _ = Catalog::load(&fixture.state);
    let (status, _, _) = send(
        &fixture.app,
        Method::GET,
        &progress_path,
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a reset must survive a catalog rebuild"
    );
}

#[tokio::test]
async fn series_can_be_hidden_and_readded_to_continue_listening() {
    let fixture = fixture();
    let token = login(&fixture).await;
    let library_id = catalog_library_id(&fixture, &token).await;
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}/series"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let series: Value = serde_json::from_slice(&body).unwrap();
    let series_id = series["results"][0]["id"].as_str().unwrap().to_owned();

    let remove_path = format!("/api/me/series/{series_id}/remove-from-continue-listening");
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &remove_path,
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let user: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        user["seriesHideFromContinueListening"],
        json!([series_id.clone()])
    );

    let readd_path = format!("/api/me/series/{series_id}/readd-to-continue-listening");
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &readd_path,
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let user: Value = serde_json::from_slice(&body).unwrap();
    assert!(user["seriesHideFromContinueListening"]
        .as_array()
        .unwrap()
        .is_empty());

    let (status, _, _) = send(
        &fixture.app,
        Method::GET,
        "/api/me/series/missing/remove-from-continue-listening",
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn libraries_browse_and_cover_routes_work_with_prefix_aliases() {
    let fixture = fixture();
    let token = login(&fixture).await;
    for path in ["/api/libraries", "/libraries", "/abs/api/libraries"] {
        let (status, body, _) =
            send(&fixture.app, Method::GET, path, Some(&token), None, None).await;
        assert_eq!(status, StatusCode::OK, "path {path}");
        let value: Value = serde_json::from_slice(&body).unwrap();
        let libraries = value["libraries"].as_array().unwrap();
        assert_eq!(libraries.len(), 1);
        assert_eq!(libraries[0]["name"], "Audiobooks");
    }
    let items_path = format!(
        "/api/libraries/{}/items?minified=1",
        catalog_library_id(&fixture, &token).await
    );
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &items_path,
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let value: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(value["total"], 1);
    assert_eq!(value["results"][0]["id"], fixture.item_id);
    assert_eq!(value["results"][0]["media"]["numAudioFiles"], 1);
    assert!(value["results"][0]["media"]["audioFiles"].is_null());

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/items/{}", fixture.item_id),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let value: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(value["media"]["audioFiles"].as_array().unwrap().len(), 1);
    assert_eq!(value["media"]["tracks"].as_array().unwrap().len(), 1);

    let (status, body, headers) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/items/{}/cover", fixture.item_id),
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, b"cover-bytes");
    assert_eq!(headers[header::CONTENT_TYPE], "image/jpeg");
}

#[tokio::test]
async fn library_details_include_every_filterdata_field() {
    let fixture = fixture();
    let token = login(&fixture).await;
    let library_id = catalog_library_id(&fixture, &token).await;
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}?include=filterdata"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let value: Value = serde_json::from_slice(&body).unwrap();
    for key in [
        "authors",
        "genres",
        "tags",
        "series",
        "narrators",
        "languages",
        "publishers",
        "publishedDecades",
    ] {
        assert!(
            value["filterdata"][key].is_array(),
            "filterdata.{key} must be an array"
        );
    }
}

#[tokio::test]
async fn metadata_json_populates_abs_item_and_filter_data() {
    let fixture = fixture();
    let token = login(&fixture).await;
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/items/{}", fixture.item_id),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let value: Value = serde_json::from_slice(&body).unwrap();
    let metadata = &value["media"]["metadata"];
    assert_eq!(metadata["title"], "Harbor of Shadows");
    assert_eq!(metadata["subtitle"], "The Lighthouse File");
    assert_eq!(metadata["authors"][0]["name"], "Nora Vale");
    assert_eq!(metadata["narrators"][0], "Iris Quinn");
    assert_eq!(metadata["series"][0]["name"], "Stormbound");
    assert_eq!(metadata["series"][0]["sequence"], "2");
    assert_eq!(metadata["genres"][0], "Mystery");
    assert_eq!(metadata["publishedYear"], "2024");
    assert_eq!(metadata["publisher"], "Northwind Audio");
    assert_eq!(
        metadata["description"],
        "A harbor town keeps a dangerous secret."
    );
    assert_eq!(metadata["isbn"], "9780000000001");
    assert_eq!(metadata["asin"], "B000000001");
    assert_eq!(metadata["language"], "en");
    assert_eq!(value["media"]["tags"][0], "favorite");
    assert_eq!(value["media"]["numChapters"], 2);
    assert_eq!(value["media"]["chapters"][0]["id"], 1);
    assert_eq!(value["media"]["chapters"][1]["id"], 2);
    assert_eq!(value["media"]["chapters"][1]["title"], "The Arrival");
    assert_eq!(value["media"]["chapters"][1]["start"], 5.0);

    let library_id = catalog_library_id(&fixture, &token).await;
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}?include=filterdata"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let value: Value = serde_json::from_slice(&body).unwrap();
    let has_named_value = |key: &str, expected: &str| {
        value["filterdata"][key].as_array().is_some_and(|values| {
            values.iter().any(|entry| {
                let text = entry.as_str().unwrap_or_default();
                let name = entry["name"].as_str().unwrap_or_default();
                text == expected || name == expected
            })
        })
    };
    assert!(has_named_value("authors", "Nora Vale"));
    assert!(has_named_value("genres", "Mystery"));
    assert!(has_named_value("tags", "favorite"));
    assert!(has_named_value("series", "Stormbound"));
    assert!(has_named_value("narrators", "Iris Quinn"));
    assert!(has_named_value("publishers", "Northwind Audio"));
    assert!(has_named_value("publishedDecades", "2020s"));

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}/items?minified=1"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let value: Value = serde_json::from_slice(&body).unwrap();
    let minified = &value["results"][0]["media"]["metadata"];
    assert_eq!(minified["narratorName"], "Iris Quinn");
    assert_eq!(minified["seriesName"], "Stormbound #2");
    assert_eq!(minified["genres"][0], "Mystery");
}

#[tokio::test]
async fn folder_structure_scan_matches_abs_book_layout() {
    let fixture = fixture();
    let library = fixture.root.join("library");
    let files = [
        (
            "Terry Goodkind/Sword of Truth/Vol 1 - 1994 - Wizards First Rule {Sam Tsoutsouvas}/Audio Track 1.mp3",
            b"track-one".as_slice(),
        ),
        (
            "Terry Goodkind/Sword of Truth/Vol 1 - 1994 - Wizards First Rule {Sam Tsoutsouvas}/Audio Track 2.mp3",
            b"track-two".as_slice(),
        ),
        (
            "Terry Goodkind/Sword of Truth/Vol 2 - 1995 - Stone of Tears/Audiobook.m4b",
            b"stone".as_slice(),
        ),
        (
            "Terry Goodkind/Heart of Black Ice - Sister of Darkness/Audio File.m4a",
            b"heart".as_slice(),
        ),
        (
            "Steven Levy/Hackers - Heroes of the Computer Revolution {Mike Chamberlain}/Audio File.m4a",
            b"hackers".as_slice(),
        ),
        ("1945 - Animal Farm/Audiobook.mp3", b"farm".as_slice()),
        ("Ender's Game.m4b", b"ender".as_slice()),
        ("Only Author/Only Author.m4a", b"author".as_slice()),
        ("Lee Child/No Metadata Book/Chapter 01.mp3", b"chapter".as_slice()),
        (
            "Lee Child/No Metadata Book/desc.txt",
            b"Description from desc.txt".as_slice(),
        ),
        (
            "Lee Child/No Metadata Book/reader.txt",
            b"Dick Hill\nIgnored second line".as_slice(),
        ),
        ("Disc Book/Disc 1/01.mp3", b"disc-one".as_slice()),
        ("Disc Book/Disc 2/01.mp3", b"disc-two".as_slice()),
        ("Disc Book/cover.jpg", b"disc-cover".as_slice()),
        ("Disc Book/art.jpg", b"wrong-cover".as_slice()),
    ];
    for (relative, contents) in files {
        let path = library.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, contents).unwrap();
    }
    Catalog::clear_cache();

    let token = login(&fixture).await;
    let library_id = catalog_library_id(&fixture, &token).await;
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}/items?limit=100&minified=1"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let value: Value = serde_json::from_slice(&body).unwrap();
    let results = value["results"].as_array().unwrap();
    let find = |title: &str| {
        results
            .iter()
            .find(|item| item["media"]["metadata"]["title"] == title)
            .unwrap_or_else(|| panic!("missing item {title}"))
    };

    let wizards = find("Wizards First Rule");
    assert_eq!(wizards["media"]["metadata"]["authorName"], "Terry Goodkind");
    assert_eq!(
        wizards["media"]["metadata"]["seriesName"],
        "Sword of Truth #1"
    );
    assert_eq!(wizards["media"]["metadata"]["publishedYear"], "1994");
    assert_eq!(
        wizards["media"]["metadata"]["narratorName"],
        "Sam Tsoutsouvas"
    );
    assert_eq!(wizards["media"]["numAudioFiles"], 2);
    assert_eq!(wizards["isFile"], false);

    let stone = find("Stone of Tears");
    assert_eq!(
        stone["media"]["metadata"]["seriesName"],
        "Sword of Truth #2"
    );
    assert_eq!(stone["media"]["metadata"]["publishedYear"], "1995");

    let hackers = find("Hackers - Heroes of the Computer Revolution");
    assert_eq!(hackers["media"]["metadata"]["authorName"], "Steven Levy");
    assert_eq!(
        hackers["media"]["metadata"]["narratorName"],
        "Mike Chamberlain"
    );
    assert_eq!(hackers["media"]["metadata"]["seriesName"], "");

    let animal_farm = find("Animal Farm");
    assert_eq!(animal_farm["media"]["metadata"]["publishedYear"], "1945");
    assert_eq!(animal_farm["media"]["metadata"]["authorName"], "Unknown");

    let author_only = find("Only Author");
    assert_eq!(author_only["media"]["metadata"]["authorName"], "Unknown");

    let text_metadata = find("No Metadata Book");
    assert_eq!(
        text_metadata["media"]["metadata"]["authorName"],
        "Lee Child"
    );
    assert_eq!(
        text_metadata["media"]["metadata"]["narratorName"],
        "Dick Hill"
    );
    let text_metadata_id = text_metadata["id"].as_str().unwrap();
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/items/{text_metadata_id}"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let detail: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        detail["media"]["metadata"]["description"],
        "Description from desc.txt"
    );

    let ender = find("Ender's Game");
    assert_eq!(ender["isFile"], true);
    assert_eq!(ender["media"]["numAudioFiles"], 1);

    let disc_book = find("Disc Book");
    assert_eq!(disc_book["media"]["numAudioFiles"], 2);
    let disc_id = disc_book["id"].as_str().unwrap();
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/items/{disc_id}"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let detail: Value = serde_json::from_slice(&body).unwrap();
    let audio_files = detail["media"]["audioFiles"].as_array().unwrap();
    assert!(audio_files[0]["metadata"]["relPath"]
        .as_str()
        .unwrap()
        .contains("Disc 1"));
    assert!(audio_files[1]["metadata"]["relPath"]
        .as_str()
        .unwrap()
        .contains("Disc 2"));
    assert_eq!(audio_files[0]["discNumFromFilename"], 1);
    assert_eq!(audio_files[1]["discNumFromFilename"], 2);

    let (status, cover, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/items/{disc_id}/cover"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(cover, b"disc-cover");
}

#[tokio::test]
async fn library_items_use_zero_based_pages_and_limit_zero_means_all() {
    let fixture = fixture();
    let library = fixture.root.join("library");
    for name in [
        "Paged One.m4b",
        "Paged Two.m4b",
        "Paged Three.m4b",
        "Paged Four.m4b",
    ] {
        std::fs::write(library.join(name), b"audio").unwrap();
    }
    Catalog::clear_cache();
    let token = login(&fixture).await;
    let library_id = catalog_library_id(&fixture, &token).await;

    let first = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}/items?limit=2&page=0&minified=1"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(first.0, StatusCode::OK);
    let first: Value = serde_json::from_slice(&first.1).unwrap();
    assert_eq!(first["page"], 0);
    assert_eq!(first["results"].as_array().unwrap().len(), 2);

    let second = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}/items?limit=2&page=1&minified=1"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(second.0, StatusCode::OK);
    let second: Value = serde_json::from_slice(&second.1).unwrap();
    assert_eq!(second["page"], 1);
    assert_eq!(second["results"].as_array().unwrap().len(), 2);
    assert_ne!(
        first["results"][0]["id"], second["results"][0]["id"],
        "page 1 must not repeat page 0"
    );

    let all = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}/items?limit=0&minified=1"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(all.0, StatusCode::OK);
    let all: Value = serde_json::from_slice(&all.1).unwrap();
    assert_eq!(all["limit"], 0);
    assert_eq!(
        all["results"].as_array().unwrap().len(),
        all["total"].as_u64().unwrap() as usize
    );
}

#[tokio::test]
async fn playback_streams_ranges_and_syncs_progress() {
    let fixture = fixture();
    let token = login(&fixture).await;
    let (status, body, _) = send(
        &fixture.app,
        Method::POST,
        &format!("/api/items/{}/play", fixture.item_id),
        Some(&token),
        Some(json!({"forceDirectPlay": true})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let session: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(session["chapters"].as_array().unwrap().len(), 2);
    assert_eq!(session["chapters"][1]["title"], "The Arrival");
    let session_id = session["id"].as_str().unwrap();
    let content_url = session["audioTracks"][0]["contentUrl"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(content_url.starts_with(&format!("/public/session/{session_id}/track/")));

    let (status, body, headers) = send(
        &fixture.app,
        Method::GET,
        &content_url,
        None,
        None,
        Some("bytes=0-3"),
    )
    .await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(body, b"0123");
    assert_eq!(headers[header::CONTENT_RANGE], "bytes 0-3/16");

    let (status, _, _) = send(
        &fixture.app,
        Method::GET,
        &content_url,
        None,
        None,
        Some("bytes=99-"),
    )
    .await;
    assert_eq!(status, StatusCode::RANGE_NOT_SATISFIABLE);

    let (status, _, _) = send(
        &fixture.app,
        Method::POST,
        &format!("/api/session/{session_id}/sync"),
        Some(&token),
        Some(json!({"currentTime": 12.0, "duration": 120.0, "timeListened": 5.0})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/me/progress/{}", fixture.item_id),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let progress: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(progress["currentTime"], 12.0);
    assert_eq!(progress["duration"], 120.0);
    assert_eq!(progress["progress"], 0.1);

    let (status, body, _) = send(
        &fixture.app,
        Method::POST,
        &format!("/api/session/{session_id}/close"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap()["success"],
        true
    );
}

#[tokio::test]
async fn audio_file_download_route_matches_abs_and_supports_ranges() {
    let fixture = fixture();
    let token = login(&fixture).await;
    let path = format!("/api/items/{}/file/1/download", fixture.item_id);

    let (status, body, headers) = send(
        &fixture.app,
        Method::GET,
        &path,
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, b"0123456789abcdef");
    let disposition = headers[header::CONTENT_DISPOSITION].to_str().unwrap();
    assert!(disposition.starts_with("attachment;"));
    assert!(disposition.contains("Track%2001.mp3"));

    let (status, body, headers) = send(
        &fixture.app,
        Method::GET,
        &path,
        Some(&token),
        None,
        Some("bytes=4-7"),
    )
    .await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(body, b"4567");
    assert_eq!(headers[header::CONTENT_RANGE], "bytes 4-7/16");
}

#[tokio::test]
async fn protected_routes_reject_missing_auth_and_unknown_ids() {
    let fixture = fixture();
    let (status, _, _) = send(
        &fixture.app,
        Method::GET,
        "/api/libraries",
        None,
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let token = login(&fixture).await;
    let (status, _, _) = send(
        &fixture.app,
        Method::GET,
        "/api/items/li_unknown",
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _, _) = send(
        &fixture.app,
        Method::GET,
        "/api/libraries/lib_unknown",
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn legacy_shaped_library_id_recovers_the_only_library() {
    let fixture = fixture();
    let token = login(&fixture).await;
    let real_id = catalog_library_id(&fixture, &token).await;
    // A client can hold an id minted before the library was renamed. The
    // single-library case resolves it so `activeLibraryDetails` succeeds and
    // the client can store the current id again.
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        "/api/libraries/lib_182a7c57d1d5359ae0065ee0?include=filterdata",
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let value: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(value["library"]["id"], real_id);
    assert_eq!(value["library"]["name"], "Audiobooks");
}

#[tokio::test]
async fn series_endpoints_group_by_name_and_report_real_counts() {
    let fixture = fixture();
    let library = fixture.root.join("library");
    add_test_book(
        &library,
        "Author One/Sword of Truth/Book One",
        json!({
            "title": "Book One",
            "authors": ["Nora Vale"],
            "series": ["Sword of Truth #1"],
            "narrators": ["Iris Quinn"],
            "genres": ["Mystery"]
        }),
    );
    add_test_book(
        &library,
        "Author One/Sword of Truth/Book Two",
        json!({
            "title": "Book Two",
            "authors": ["Nora Vale"],
            "series": ["Sword of Truth #2"],
            "narrators": ["Iris Quinn"],
            "genres": ["Mystery"]
        }),
    );
    Catalog::clear_cache();
    let token = login(&fixture).await;
    let library_id = catalog_library_id(&fixture, &token).await;

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}?include=filterdata"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let detail: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(detail["filterdata"]["bookCount"], 3);
    assert_eq!(detail["filterdata"]["seriesCount"], 2);
    let sword_filter = detail["filterdata"]["series"]
        .as_array()
        .unwrap()
        .iter()
        .find(|series| series["name"] == "Sword of Truth")
        .unwrap();
    assert_eq!(sword_filter["numBooks"], 2);

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}/series"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let series: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(series["total"], 2);
    assert_eq!(series["filterBy"], "all");
    let sword = series["results"]
        .as_array()
        .unwrap()
        .iter()
        .find(|series| series["name"] == "Sword of Truth")
        .unwrap();
    assert_eq!(sword["numBooks"], 2);
    assert_eq!(sword["books"].as_array().unwrap().len(), 2);
    let series_id = sword["id"].as_str().unwrap();

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}/series/{series_id}?include=progress"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let detail: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(detail["numBooks"], 2);
    assert_eq!(
        detail["progress"]["libraryItemIds"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(detail["progress"]["isFinished"], false);

    let filter = format!(
        "series.{}",
        base64::engine::general_purpose::STANDARD.encode(series_id)
    );
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}/items?limit=100&filter={filter}"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let filtered: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(filtered["total"], 2);
    assert!(filtered["results"]
        .as_array()
        .unwrap()
        .iter()
        .all(|item| { item["media"]["metadata"]["series"][0]["name"] == "Sword of Truth" }));
}

#[tokio::test]
async fn collections_accept_books_and_report_them_back() {
    let fixture = fixture();
    let library = fixture.root.join("library");
    add_test_book(
        &library,
        "Author Two/Second Book",
        json!({"title": "Second Book", "authors": ["Another Author"]}),
    );
    Catalog::clear_cache();
    let token = login(&fixture).await;
    let library_id = catalog_library_id(&fixture, &token).await;
    let second_id = {
        let catalog = Catalog::load(&fixture.state);
        catalog.libraries[0]
            .items
            .iter()
            .find(|item| item.title == "Second Book")
            .unwrap()
            .id
            .clone()
    };

    let (status, body, _) = send(
        &fixture.app,
        Method::POST,
        "/api/collections",
        Some(&token),
        Some(json!({
            "libraryId": library_id,
            "name": "Favorites",
            "books": [fixture.item_id]
        })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let collection: Value = serde_json::from_slice(&body).unwrap();
    let collection_id = collection["id"].as_str().unwrap().to_owned();
    assert_eq!(collection["name"], "Favorites");
    assert_eq!(collection["books"].as_array().unwrap().len(), 1);

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}/collections"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let collections: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(collections["total"], 1);

    let (status, body, _) = send(
        &fixture.app,
        Method::POST,
        &format!("/api/collections/{collection_id}/book"),
        Some(&token),
        Some(json!({"id": second_id})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let collection: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(collection["books"].as_array().unwrap().len(), 2);

    let (status, body, _) = send(
        &fixture.app,
        Method::DELETE,
        &format!("/api/collections/{collection_id}/book/{}", fixture.item_id),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let collection: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(collection["books"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn playlists_accept_books_and_report_them_back() {
    let fixture = fixture();
    let library = fixture.root.join("library");
    add_test_book(
        &library,
        "Author Two/Second Book",
        json!({"title": "Second Book", "authors": ["Another Author"]}),
    );
    Catalog::clear_cache();
    let token = login(&fixture).await;
    let library_id = catalog_library_id(&fixture, &token).await;
    let second_id = {
        let catalog = Catalog::load(&fixture.state);
        catalog.libraries[0]
            .items
            .iter()
            .find(|item| item.title == "Second Book")
            .unwrap()
            .id
            .clone()
    };

    let (status, body, _) = send(
        &fixture.app,
        Method::POST,
        "/api/playlists",
        Some(&token),
        Some(json!({
            "libraryId": library_id,
            "name": "Road Trip",
            "items": [{"libraryItemId": fixture.item_id}]
        })),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let playlist: Value = serde_json::from_slice(&body).unwrap();
    let playlist_id = playlist["id"].as_str().unwrap().to_owned();
    assert_eq!(playlist["items"].as_array().unwrap().len(), 1);

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}/playlists"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let playlists: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(playlists["total"], 1);

    let (status, body, _) = send(
        &fixture.app,
        Method::POST,
        &format!("/api/playlists/{playlist_id}/batch/add"),
        Some(&token),
        Some(json!({"items": [{"libraryItemId": second_id}]})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let playlist: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(playlist["items"].as_array().unwrap().len(), 2);

    let (status, body, _) = send(
        &fixture.app,
        Method::DELETE,
        &format!("/api/playlists/{playlist_id}/item/{}", fixture.item_id),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let playlist: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(playlist["items"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn year_stats_report_sessions_and_finished_books() {
    let fixture = fixture();
    let token = login(&fixture).await;
    let (status, body, _) = send(
        &fixture.app,
        Method::POST,
        &format!("/api/items/{}/play", fixture.item_id),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let session: Value = serde_json::from_slice(&body).unwrap();
    let session_id = session["id"].as_str().unwrap();

    let (status, _, _) = send(
        &fixture.app,
        Method::POST,
        &format!("/api/session/{session_id}/sync"),
        Some(&token),
        Some(json!({"currentTime": 30.0, "duration": 120.0, "timeListened": 25.0})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = send(
        &fixture.app,
        Method::POST,
        &format!("/api/session/{session_id}/close"),
        Some(&token),
        Some(json!({"currentTime": 30.0, "duration": 120.0, "isFinished": true})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _, _) = send(
        &fixture.app,
        Method::PATCH,
        &format!("/api/me/progress/{}", fixture.item_id),
        Some(&token),
        Some(json!({"currentTime": 120.0, "duration": 120.0, "isFinished": true})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let year = chrono::Utc::now().year();
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/me/stats/year/{year}"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let stats: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(stats["totalListeningSessions"], 1);
    assert_eq!(stats["totalListeningTime"], 25);
    assert_eq!(stats["numBooksListened"], 1);
    assert_eq!(stats["numBooksFinished"], 1);
    assert_eq!(
        stats["finishedBooksWithCovers"].as_array().unwrap().len(),
        1
    );

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/stats/year/{year}"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let stats: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(stats["numBooks"], 1);
    assert_eq!(stats["totalListeningTime"], 25);

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        "/api/me/listening-stats",
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let listening: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(listening["totalTime"], 25);
    assert_eq!(listening["recentSessions"].as_array().unwrap().len(), 1);
    let recent = &listening["recentSessions"][0];
    assert_eq!(recent["mediaType"], "book");
    assert!(recent["libraryId"].as_str().is_some());
    assert!(recent["bookId"].as_str().is_some());
    assert!(recent["duration"].is_number());
    assert!(recent["startedAt"].is_number());
    assert!(recent["updatedAt"].is_number());
    assert_eq!(recent["timeListening"], 25);
    assert!(listening["recentSessions"][0]["dayOfWeek"]
        .as_str()
        .is_some());
    assert!(listening["days"].is_object());
    assert!(listening["dayOfWeek"].is_object());
    assert!(listening["dayOfWeek"]
        .as_object()
        .unwrap()
        .keys()
        .all(|key| [
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday"
        ]
        .contains(&key.as_str())));
    assert!(listening["items"].is_object());

    let library_id = catalog_library_id(&fixture, &token).await;
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}/stats"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let library_stats: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(library_stats["totalItems"], 1);
    assert_eq!(library_stats["totalAuthors"], 1);
    assert_eq!(library_stats["authorsWithCount"][0]["name"], "Nora Vale");
    assert_eq!(library_stats["authorsWithCount"][0]["count"], 1);
    assert_eq!(library_stats["genresWithCount"][0]["genre"], "Mystery");
    assert_eq!(library_stats["longestItems"].as_array().unwrap().len(), 1);
    assert_eq!(library_stats["largestItems"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn continue_series_shelf_offers_the_next_unstarted_book() {
    let fixture = fixture();
    let token = login(&fixture).await;
    let book_dir = fixture
        .root
        .join("library")
        .join("Author One")
        .join("Book Three");
    std::fs::create_dir_all(&book_dir).unwrap();
    std::fs::write(book_dir.join("Chapter 01.m4b"), b"0123456789abcdef").unwrap();
    std::fs::write(
        book_dir.join("metadata.json"),
        json!({
            "title": "Harbor Reborn",
            "authors": ["Nora Vale"],
            "series": ["Stormbound #3"],
        })
        .to_string(),
    )
    .unwrap();
    Catalog::clear_cache();
    let catalog = Catalog::load(&fixture.state);
    let library_id = catalog.libraries[0].id.clone();
    let next_id = catalog.libraries[0]
        .items
        .iter()
        .find(|item| item.title == "Harbor Reborn")
        .unwrap()
        .id
        .clone();

    let (status, _, _) = send(
        &fixture.app,
        Method::PATCH,
        &format!("/api/me/progress/{}", fixture.item_id),
        Some(&token),
        Some(json!({"currentTime": 120.0, "duration": 120.0, "isFinished": true})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}/personalized"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let shelves: Value = serde_json::from_slice(&body).unwrap();
    let continue_series = shelves
        .as_array()
        .unwrap()
        .iter()
        .find(|shelf| shelf["id"] == "continue-series")
        .unwrap();
    assert_eq!(continue_series["total"], 1);
    assert_eq!(continue_series["entities"][0]["id"], next_id);
    assert_eq!(
        continue_series["entities"][0]["media"]["metadata"]["title"],
        "Harbor Reborn"
    );

    let (status, _, _) = send(
        &fixture.app,
        Method::PATCH,
        &format!("/api/me/progress/{next_id}"),
        Some(&token),
        Some(json!({"currentTime": 30.0, "duration": 120.0})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}/personalized"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let shelves: Value = serde_json::from_slice(&body).unwrap();
    let continue_series = shelves
        .as_array()
        .unwrap()
        .iter()
        .find(|shelf| shelf["id"] == "continue-series")
        .unwrap();
    assert_eq!(continue_series["total"], 0);
    assert!(continue_series["entities"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn authors_home_shelves_and_search_are_abs_compatible() {
    let fixture = fixture();
    let token = login(&fixture).await;
    let library_id = catalog_library_id(&fixture, &token).await;

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let detail: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(detail["name"], "Audiobooks");
    assert!(detail["library"].is_null());

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}/authors?limit=20&page=0&sort=name"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let authors: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(authors["total"], 1);
    assert_eq!(authors["results"][0]["name"], "Nora Vale");
    assert_eq!(authors["results"][0]["numBooks"], 1);
    let author_id = authors["results"][0]["id"].as_str().unwrap();

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}/authors"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let authors: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(authors["authors"].as_array().unwrap().len(), 1);

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/authors/{author_id}?include=items,series"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let author: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(author["name"], "Nora Vale");
    assert_eq!(author["libraryItems"].as_array().unwrap().len(), 1);
    assert_eq!(author["series"][0]["name"], "Stormbound");
    assert_eq!(author["series"][0]["items"].as_array().unwrap().len(), 1);
    assert_eq!(
        author["series"][0]["items"][0]["media"]["metadata"]["series"]["name"],
        "Stormbound"
    );
    assert_eq!(
        author["series"][0]["items"][0]["media"]["metadata"]["series"]["sequence"],
        "2"
    );

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}/personalized"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let shelves: Value = serde_json::from_slice(&body).unwrap();
    let shelves = shelves.as_array().unwrap();
    assert_eq!(shelves.len(), 6);
    assert_eq!(shelves[2]["id"], "newest");
    assert_eq!(shelves[2]["total"], 1);
    assert_eq!(shelves[2]["entities"][0]["id"], fixture.item_id);
    assert_eq!(shelves[3]["id"], "recent-series");
    assert_eq!(shelves[3]["total"], 1);

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}/search?q=harbor"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let search: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(search["book"].as_array().unwrap().len(), 1);
    assert_eq!(search["authors"].as_array().unwrap().len(), 0);
    assert_eq!(search["series"].as_array().unwrap().len(), 0);

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}/search?q=nora"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let search: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(search["authors"].as_array().unwrap().len(), 1);

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}/search?q=storm"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let search: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(search["series"].as_array().unwrap().len(), 1);

    let series_id = author["series"][0]["id"].as_str().unwrap();
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/series/{series_id}"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let series: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(series["name"], "Stormbound");
    assert_eq!(series["numBooks"], 1);
}

#[tokio::test]
async fn bookmarks_round_trip_through_the_user_and_item_endpoints() {
    let fixture = fixture();
    let token = login(&fixture).await;

    let (status, body, _) = send(
        &fixture.app,
        Method::POST,
        &format!("/api/me/item/{}/bookmark", fixture.item_id),
        Some(&token),
        Some(json!({"time": 12.5, "title": "Chapter one"})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let bookmark: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(bookmark["libraryItemId"], fixture.item_id);
    assert_eq!(bookmark["time"], 12.5);
    assert_eq!(bookmark["title"], "Chapter one");
    assert!(bookmark["id"].as_str().is_some());
    assert!(bookmark["createdAt"].as_i64().unwrap() > 0);

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        "/api/me/bookmarks",
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let all: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(all["bookmarks"].as_array().unwrap().len(), 1);

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/me/bookmarks/{}", fixture.item_id),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let item: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(item["bookmarks"].as_array().unwrap().len(), 1);

    let (status, body, _) = send(
        &fixture.app,
        Method::PATCH,
        &format!("/api/me/item/{}/bookmark", fixture.item_id),
        Some(&token),
        Some(json!({"time": 12.5, "title": "Renamed chapter"})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let bookmark: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(bookmark["title"], "Renamed chapter");

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        "/api/me",
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let me: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(me["bookmarks"].as_array().unwrap().len(), 1);
    assert_eq!(me["bookmarks"][0]["title"], "Renamed chapter");

    let (status, _, _) = send(
        &fixture.app,
        Method::DELETE,
        &format!("/api/me/item/{}/bookmark/12.5", fixture.item_id),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        "/api/me/bookmarks",
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let all: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(all["bookmarks"].as_array().unwrap().len(), 0);

    let (status, _, _) = send(
        &fixture.app,
        Method::POST,
        &format!("/api/me/item/{}/bookmark", fixture.item_id),
        Some(&token),
        Some(json!({"title": "Missing time"})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn concurrent_bookmark_saves_at_one_timestamp_leave_a_single_consistent_row() {
    let fixture = fixture();
    let state = fixture.state.clone();
    let item_id = fixture.item_id.clone();
    // Eight saves racing at the same timestamp: the old check-then-act
    // INSERT/UPDATE let the UNIQUE loser's title vanish silently. The atomic
    // upsert must leave exactly one row whose title is one of the saved
    // titles, and every caller must observe a consistent bookmark.
    let results = std::thread::scope(|scope| {
        let handles = (0..8)
            .map(|index| {
                let state = state.clone();
                let item_id = item_id.clone();
                scope.spawn(move || {
                    let title = if index % 2 == 0 { "first title" } else { "second title" };
                    crate::audiobookshelf::api::upsert_bookmark_record(
                        &state,
                        "abs-test-user",
                        &item_id,
                        12.5,
                        title,
                    )
                })
            })
            .collect::<Vec<_>>();
        handles
            .into_iter()
            .map(|handle| handle.join().expect("bookmark save thread"))
            .collect::<Vec<_>>()
    });
    assert!(
        results.iter().all(|bookmark| bookmark.is_some()),
        "every concurrent save must observe the stored bookmark: {results:?}"
    );
    let db = fixture.state.db.lock().unwrap();
    let mut statement = db
        .prepare("SELECT title FROM abs_bookmarks WHERE item_id = ?1 AND time = 12.5")
        .unwrap();
    let titles = statement
        .query_map([item_id], |row| rusqlite::Row::get(row, 0))
        .unwrap()
        .map(|title| title.unwrap())
        .collect::<Vec<String>>();
    assert_eq!(
        titles.len(),
        1,
        "the race must not duplicate or lose the row: {titles:?}"
    );
    assert!(
        titles[0] == "first title" || titles[0] == "second title",
        "the stored title must be one of the saved titles: {titles:?}"
    );
}

#[tokio::test]
async fn stats_fall_back_to_saved_progress_when_no_sessions_exist() {
    let fixture = fixture();
    let token = login(&fixture).await;
    let (status, _, _) = send(
        &fixture.app,
        Method::PATCH,
        &format!("/api/me/progress/{}", fixture.item_id),
        Some(&token),
        Some(json!({"currentTime": 60.0, "duration": 120.0})),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        "/api/me/listening-stats",
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let listening: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(listening["totalTime"], 60);
    assert_eq!(listening["recentSessions"].as_array().unwrap().len(), 1);

    let year = chrono::Utc::now().year();
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/me/stats/year/{year}"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let stats: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(stats["totalListeningTime"], 60);
    assert_eq!(stats["numBooksListened"], 1);
}

#[tokio::test]
async fn include_expands_only_on_exact_tokens() {
    let fixture = fixture();
    Catalog::clear_cache();
    let token = login(&fixture).await;
    let library_id = catalog_library_id(&fixture, &token).await;

    // The fixture's default book carries series "Stormbound #2".
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}/series"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let series: Value = serde_json::from_slice(&body).unwrap();
    let stormbound = series["results"]
        .as_array()
        .unwrap()
        .iter()
        .find(|series| series["name"] == "Stormbound")
        .unwrap();
    let series_id = stormbound["id"].as_str().unwrap().to_owned();

    // The exact token `progress` expands the series detail.
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}/series/{series_id}?include=progress"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let detail: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(
        detail["progress"]["libraryItemIds"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // A value that merely contains "progress" is not a request for it, on
    // the series detail and on the item detail alike.
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/libraries/{library_id}/series/{series_id}?include=noprogress"),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let detail: Value = serde_json::from_slice(&body).unwrap();
    assert!(detail.get("progress").is_none());

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/items/{}?include=progress", fixture.item_id),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let detail: Value = serde_json::from_slice(&body).unwrap();
    assert!(detail.get("userMediaProgress").is_some());

    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        &format!("/api/items/{}?include=noprogress", fixture.item_id),
        Some(&token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let detail: Value = serde_json::from_slice(&body).unwrap();
    assert!(detail.get("userMediaProgress").is_none());
}

fn add_test_book(library: &std::path::Path, relative: &str, metadata: Value) {
    let directory = library.join(relative);
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join("Track 01.mp3"), b"fake-audio").unwrap();
    std::fs::write(directory.join("metadata.json"), metadata.to_string()).unwrap();
}

async fn catalog_library_id(fixture: &Fixture, token: &str) -> String {
    let (status, body, _) = send(
        &fixture.app,
        Method::GET,
        "/api/libraries",
        Some(token),
        None,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let value: Value = serde_json::from_slice(&body).unwrap();
    value["libraries"][0]["id"].as_str().unwrap().to_owned()
}
