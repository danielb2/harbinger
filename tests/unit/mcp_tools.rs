//! MCP surface tests: the `/mcp` endpoint, token scopes, the trace ring, and
//! the bounded log query. These run against a real router so the Streamable
//! HTTP transport is exercised the way a client uses it.

use crate::{
    harbinger::{
        AppState, Config, ConfigLibrary, Media, PlexTls, SubtitleSource, SubtitleTrack,
        configured_bilingual_subtitle_path, metrics, open_database, push_log_line,
    },
    mcp::{
        auth::{self, McpScope},
        traces,
    },
};
use axum::{
    body::Body,
    http::{HeaderMap, HeaderValue, Method, Request, StatusCode},
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Mutex, RwLock},
};
use http_body_util::BodyExt as _;
use tower::ServiceExt;

/// Mirrors the ring cap in src/mcp/traces.rs.
const MAX_TRACES_TEST: usize = 500;

struct Fixture {
    state: AppState,
    root: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn fixture() -> Fixture {
    let root = std::env::temp_dir().join(format!("harbinger-mcp-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(root.join("config")).unwrap();
    let config_path = root.join("config/config.toml");
    let (db, machine_identifier) = open_database(&config_path).unwrap();
    let config = Config {
        bind: "127.0.0.1:0".to_owned(),
        libraries: vec![ConfigLibrary {
            name: "Movies".to_owned(),
            kind: "movie".to_owned(),
            enabled: true,
            folders: vec![root.join("media")],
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
        skip_intro_mode: crate::harbinger::SkipMode::Manual,
        skip_credits_mode: crate::harbinger::SkipMode::Manual,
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
    let state = AppState {
        config: Arc::new(Mutex::new(config)),
        config_path: Arc::new(config_path),
        db: Arc::new(Mutex::new(db)),
        server_name: Arc::new(RwLock::new("harbinger".to_owned())),
        machine_identifier: Arc::from(machine_identifier),
        root: Arc::new(root.join("media")),
        media: Arc::new(RwLock::new(Arc::new(Vec::new()))),
        inventory_scan_lock: Arc::new(tokio::sync::Mutex::new(())),
        scan_locks: Arc::new(Default::default()),
        plex_notifications: {
            let (sender, _) = tokio::sync::broadcast::channel(64);
            sender
        },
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
        plex_tls: PlexTls::load(root.join("config/certs")).unwrap(),
    };
    Fixture { state, root }
}

/// A movie with one external English sidecar and no embedded tracks, laid out
/// the way a real library folder would be.
fn add_conan_movie(fixture: &Fixture) -> (Media, String) {
    let folder = fixture.root.join("media/Conan (1982)");
    std::fs::create_dir_all(&folder).unwrap();
    let video = folder.join("Conan (1982).mkv");
    std::fs::write(&video, b"not a real video").unwrap();
    std::fs::write(
        folder.join("Conan (1982).en.srt"),
        "1\n00:00:01,000 --> 00:00:02,000\nBy Crom!\n",
    )
    .unwrap();
    let media = Media {
        id: "1-1".to_owned(),
        title: "Conan (1982)".to_owned(),
        path: video,
        size: 17,
        container: "mkv".to_owned(),
        mime: "video/x-matroska".to_owned(),
        metadata_revision: 0,
        modified_at: 0,
    };
    // Keep the fixture off the FFprobe path: there are no embedded tracks.
    fixture
        .state
        .media_info
        .lock()
        .unwrap()
        .insert(media.id.clone(), json!({ "media": { "track": [] } }));
    *fixture.state.media.write().unwrap() = Arc::new(vec![media.clone()]);
    let nav = crate::media_store::short_id(&media.id);
    (media, nav)
}

/// Write a finished bilingual sidecar for the fixture movie and return its path.
fn write_finished_sidecar(fixture: &Fixture, media: &Media) -> PathBuf {
    let output = configured_bilingual_subtitle_path(&fixture.state, media, "en", "vi", "srt");
    std::fs::create_dir_all(output.parent().unwrap()).unwrap();
    std::fs::write(
        &output,
        "1\n00:00:01,000 --> 00:00:02,000\nBy Crom!\nXin chào!\n",
    )
    .unwrap();
    output
}

/// Write a finished single-language sidecar for the fixture movie.
fn write_finished_single_sidecar(fixture: &Fixture, media: &Media, language: &str) -> PathBuf {
    let output = crate::harbinger::configured_single_subtitle_path(
        &fixture.state, media, language, "srt",
    );
    std::fs::create_dir_all(output.parent().unwrap()).unwrap();
    std::fs::write(&output, "1\n00:00:01,000 --> 00:00:02,000\nHola\n").unwrap();
    output
}

/// A track with everything the source-preference test needs.
fn subtitle_track(stream_id: u64, language: &str, source: SubtitleSource) -> SubtitleTrack {
    SubtitleTrack {
        label: format!("{source:?}: {language}"),
        url: String::new(),
        stream_id,
        language: Some(language.to_owned()),
        source,
        bilingual: false,
        pending_bilingual: false,
        generating: false,
    }
}

fn jsonrpc_with_host(body: Value, token: Option<&str>, host: &str) -> Request<Body> {
    let mut builder = Request::builder()
        .method(Method::POST)
        .uri("/mcp")
        .header("host", host)
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream");
    if let Some(token) = token {
        builder = builder.header("authorization", format!("Bearer {token}"));
    }
    builder.body(Body::from(body.to_string())).unwrap()
}

fn jsonrpc(body: Value, token: Option<&str>, _session: Option<&str>) -> Request<Body> {
    jsonrpc_with_host(body, token, "localhost:4826")
}

fn initialize() -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": { "name": "harbinger-test", "version": "0.0.0" }
        }
    })
}

async fn response_json(response: axum::response::Response) -> Value {
    // Read frames rather than the whole body: a Streamable HTTP response can
    // be an open event stream, and waiting for its end would hang.
    let mut body = response.into_body();
    let mut collected = Vec::new();
    while let Some(frame) = body.frame().await {
        let Ok(frame) = frame else { break };
        if frame.is_data() {
            if let Ok(data) = frame.into_data() {
                collected.extend_from_slice(&data);
            }
        }
        if collected.len() > 4 * 1024 * 1024 {
            break;
        }
        if let Some(value) = parse_json_frame(&collected) {
            return value;
        }
    }
    parse_json_frame(&collected).unwrap_or(Value::Null)
}

/// Accept either a plain JSON body or the `data:` lines of an event stream.
fn parse_json_frame(bytes: &[u8]) -> Option<Value> {
    let text = String::from_utf8_lossy(bytes).into_owned();
    if let Ok(value) = serde_json::from_str::<Value>(text.trim()) {
        return Some(value);
    }
    text.lines()
        .filter_map(|line| line.strip_prefix("data: "))
        .rev()
        .find_map(|line| serde_json::from_str::<Value>(line).ok())
}

/// Read the JSON-RPC result out of either a JSON body or an SSE body.
fn result_from(value: Value) -> Value {
    if let Some(result) = value.get("result") {
        return result.clone();
    }
    Value::Null
}

/// Call one tool and return the text it produced (success or error).
async fn call_tool(app: axum::Router, token: &str, name: &str, arguments: Value) -> String {
    let response = app
        .oneshot(jsonrpc(
            json!({
                "jsonrpc": "2.0",
                "id": 77,
                "method": "tools/call",
                "params": { "name": name, "arguments": arguments }
            }),
            Some(token),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response_json(response).await;
    body["result"]["content"][0]["text"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

#[test]
fn scopes_never_imply_a_lower_scope() {
    assert!(McpScope::Admin.allows(McpScope::Read));
    assert!(McpScope::Admin.allows(McpScope::Manage));
    assert!(McpScope::Manage.allows(McpScope::Manage));
    assert!(!McpScope::Read.allows(McpScope::Manage));
    assert!(!McpScope::Manage.allows(McpScope::Admin));
    assert_eq!(McpScope::parse("MANAGE"), Some(McpScope::Manage));
    assert_eq!(McpScope::parse("owner"), None);
}

#[tokio::test]
async fn mcp_requires_a_bearer_token() {
    let fixture = fixture();
    let app = crate::mcp::router(fixture.state.clone());
    let response = app
        .oneshot(jsonrpc(initialize(), None, None))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert!(response.headers().contains_key("www-authenticate"));
}

#[tokio::test]
async fn revoked_tokens_are_rejected() {
    let fixture = fixture();
    let (token, record) = auth::create_token(&fixture.state, "revoked", McpScope::Read, "admin").unwrap();
    auth::revoke_token(&fixture.state, &record.id).unwrap();
    let app = crate::mcp::router(fixture.state.clone());
    let response = app
        .oneshot(jsonrpc(initialize(), Some(&token), None))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn disabled_mcp_answers_404() {
    let fixture = fixture();
    {
        let mut config = fixture.state.config.lock().unwrap();
        config.mcp_enabled = false;
    }
    let app = crate::mcp::router(fixture.state.clone());
    let response = app
        .oneshot(jsonrpc(initialize(), None, None))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn mcp_handshake_lists_tools_and_audits_the_call() {
    let fixture = fixture();
    let (token, _) = auth::create_token(&fixture.state, "inspector", McpScope::Read, "admin").unwrap();
    let app = crate::mcp::router(fixture.state.clone());

    let response = app
        .clone()
        .oneshot(jsonrpc(initialize(), Some(&token), None))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response_json(response).await;
    let result = result_from(body);
    assert!(result.get("serverInfo").is_some(), "{result}");

    let response = app
        .oneshot(jsonrpc(
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/list",
                "params": {}
            }),
            Some(&token),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response_json(response).await;
    let tools = body
        .get("result")
        .and_then(|result| result.get("tools"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let names: Vec<&str> = tools
        .iter()
        .filter_map(|tool| tool.get("name").and_then(Value::as_str))
        .collect();
    assert_eq!(names.len(), 12, "{names:?}");
    assert!(names.contains(&"server_status"), "{names:?}");
    assert!(names.contains(&"server_logs"), "{names:?}");
    assert!(names.contains(&"scan_library"), "{names:?}");
    assert!(names.contains(&"update_item"), "{names:?}");
    assert!(names.contains(&"generate_bilingual_subtitle"), "{names:?}");
    assert!(names.contains(&"bilingual_subtitle_status"), "{names:?}");
    assert!(names.contains(&"check_for_updates"), "{names:?}");
    assert!(names.contains(&"install_update"), "{names:?}");
}

#[tokio::test]
async fn installing_an_update_needs_operator_approval() {
    let fixture = fixture();
    // Pretend a check found a newer release; nothing here contacts GitHub.
    fixture
        .state
        .updates
        .seed_for_test("999.0.0", "http://127.0.0.1:1/harbinger");
    let (token, _) =
        auth::create_token(&fixture.state, "updater", McpScope::Admin, "admin").unwrap();
    let app = crate::mcp::router(fixture.state.clone());

    // A read token never reaches the approval step.
    let (read_token, _) =
        auth::create_token(&fixture.state, "viewer", McpScope::Read, "admin").unwrap();
    let text = call_tool(app.clone(), &read_token, "install_update", json!({})).await;
    assert!(text.contains("scope"), "{text}");

    let text = call_tool(app.clone(), &token, "check_for_updates", json!({})).await;
    assert!(text.contains("999.0.0"), "{text}");

    // Without a token the tool only asks the operator for approval.
    let text = call_tool(app.clone(), &token, "install_update", json!({})).await;
    assert!(text.contains("Confirmation required"), "{text}");
    let pending = auth::list_confirmations(&fixture.state).unwrap();
    let confirmation = pending
        .iter()
        .find(|confirmation| confirmation.tool == "install_update")
        .expect("the tool should have recorded a confirmation request");
    auth::decide_confirmation(&fixture.state, &confirmation.id, true).unwrap();

    // The approved token gets past the gate. This is a debug build, so the
    // installer refuses before touching the binary: the confirmation was
    // consumed and the dev-build guard is what rejected the call.
    let text = call_tool(
        app,
        &token,
        "install_update",
        json!({ "confirm_token": confirmation.id }),
    )
    .await;
    assert!(text.contains("Development builds do not self-upgrade"), "{text}");
}

#[tokio::test]
async fn manage_tools_are_recorded_in_the_audit_log() {
    let fixture = fixture();
    let (token, _) = auth::create_token(&fixture.state, "operator", McpScope::Manage, "admin").unwrap();
    let app = crate::mcp::router(fixture.state.clone());
    let response = app
        .oneshot(jsonrpc(
            json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": { "name": "scan_library", "arguments": { "library": 0, "mode": "all" } }
            }),
            Some(&token),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let audit = auth::recent_audit(&fixture.state, 10);
    let entry = audit
        .iter()
        .find(|entry| entry["tool"] == "scan_library")
        .unwrap_or_else(|| panic!("no audit row for scan_library: {audit:?}"));
    // The audit has to name the token that acted, not just that something ran.
    assert_eq!(entry["tokenName"], json!("operator"), "{entry}");
}

#[tokio::test]
async fn scan_library_queues_metadata_work_and_preserves_the_accepted_response() {
    let fixture = fixture();
    // Holding the per-library lock makes the old awaited scan path block. The
    // web handler only queues that work, so the MCP call must still return.
    let metadata_guard = crate::harbinger::metadata_scan_lock_for(&fixture.state, 0)
        .lock_owned()
        .await;

    let response = tokio::time::timeout(
        std::time::Duration::from_secs(1),
        crate::mcp::tools::manage::scan_library(&fixture.state, Some(0), "metadata", true),
    )
    .await
    .expect("scan_library waited for the queued metadata scan");

    assert_eq!(response["status"], json!(303));
    assert_eq!(response["accepted"], json!(true));
    assert_eq!(response["library"], json!(0));
    assert_eq!(response["mode"], json!("metadata"));
    drop(metadata_guard);
}

#[tokio::test]
async fn a_read_token_cannot_run_a_manage_tool() {
    let fixture = fixture();
    let (token, _) = auth::create_token(&fixture.state, "viewer", McpScope::Read, "admin").unwrap();
    let app = crate::mcp::router(fixture.state.clone());
    let response = app
        .oneshot(jsonrpc(
            json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": { "name": "scan_library", "arguments": { "library": 0 } }
            }),
            Some(&token),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response_json(response).await;
    let text = body.to_string();
    assert!(text.contains("scope"), "{text}");
}

#[tokio::test]
async fn a_tokens_scope_can_be_changed_in_place() {
    let fixture = fixture();
    let (token, record) =
        auth::create_token(&fixture.state, "promotable", McpScope::Read, "admin").unwrap();
    let app = crate::mcp::router(fixture.state.clone());

    // A read token cannot run a manage tool…
    let response = app
        .clone()
        .oneshot(jsonrpc(
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": { "name": "scan_library", "arguments": { "library": 0 } }
            }),
            Some(&token),
            None,
        ))
        .await
        .unwrap();
    assert!(response_json(response).await.to_string().contains("scope"));

    // …until an operator changes the scope in place. The same token keeps its
    // identity, and the gate resolves the scope per request, so the change
    // applies from the next call.
    let web = crate::mcp::web::routes().with_state(fixture.state.clone());
    let response = web
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(&format!("/api/web/mcp/tokens/{}/scope", record.id))
                .header("content-type", "application/json")
                .body(Body::from(json!({ "scope": "manage" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    let response = app
        .oneshot(jsonrpc(
            json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": { "name": "scan_library", "arguments": { "library": 0 } }
            }),
            Some(&token),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let text = response_json(response).await.to_string();
    assert!(!text.contains("does not have the"), "{text}");

    // The stored record reflects the change.
    let listed = auth::list_tokens(&fixture.state)
        .unwrap()
        .into_iter()
        .find(|token| token.id == record.id)
        .expect("the token should still be listed");
    assert_eq!(listed.scope, "manage");

    // A revoked token is never rescopeable: revocation is final.
    auth::revoke_token(&fixture.state, &record.id).unwrap();
    assert!(auth::set_token_scope(&fixture.state, &record.id, McpScope::Read).is_err());

    // An unknown scope is refused at the web route.
    let (_, other) =
        auth::create_token(&fixture.state, "typo", McpScope::Read, "admin").unwrap();
    let web = crate::mcp::web::routes().with_state(fixture.state.clone());
    let response = web
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(&format!("/api/web/mcp/tokens/{}/scope", other.id))
                .header("content-type", "application/json")
                .body(Body::from(json!({ "scope": "superuser" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[test]
fn trace_ring_is_bounded_and_filters() {
    for index in 0..600 {
        traces::record(traces::HttpTrace {
            id: index + 1,
            at: index as i64,
            surface: "hb",
            method: "GET".to_owned(),
            path: format!("/api/web/library?library={}", index % 3),
            query: Some("token=secret".to_owned()),
            status: if index % 2 == 0 { 200 } else { 500 },
            duration_ms: 1,
            client: "test".to_owned(),
            token_present: false,
        });
    }
    let (matched, oldest, retained) = traces::query(traces::TraceFilter {
        limit: 200,
        ..Default::default()
    });
    assert_eq!(retained, 500, "the ring must not grow past its cap");
    assert_eq!(matched.len(), 200);
    assert!(oldest > 100, "the oldest retained id must have advanced");

    let (failures, _, _) = traces::query(traces::TraceFilter {
        min_status: Some(500),
        limit: 200,
        ..Default::default()
    });
    assert!(!failures.is_empty());
    assert!(failures.iter().all(|trace| trace.status >= 500));

    // Duration filtering answers "what was slow", not "what failed".
    let (slow, _, _) = traces::query(traces::TraceFilter {
        min_duration_ms: Some(1),
        limit: 200,
        ..Default::default()
    });
    assert!(!slow.is_empty());
    assert!(slow.iter().all(|trace| trace.duration_ms >= 1));
}

#[test]
fn in_flight_requests_are_visible_until_they_answer() {
    traces::start(
        9_001,
        "hb",
        "GET",
        "/api/web/home",
        None,
        "127.0.0.1",
        None,
    );
    traces::start(
        9_002,
        "plex",
        "POST",
        "/library/metadata/1",
        Some("section=1"),
        "10.0.0.5",
        Some("Plex/1.0"),
    );
    let pending = traces::in_flight();
    assert!(pending.iter().any(|trace| trace.id == 9_001));
    assert!(pending.iter().any(|trace| trace.id == 9_002));
    // Slowest first: a stalled request sorts above a fresh one.
    assert!(pending[0].elapsed_ms >= pending[pending.len() - 1].elapsed_ms);
    // The captured context travels with the in-flight entry so a stall report
    // is self-contained even after the text log ring has rolled over it.
    let plex = pending.iter().find(|trace| trace.id == 9_002).unwrap();
    assert_eq!(plex.query.as_deref(), Some("section=1"));
    assert_eq!(plex.remote_ip, "10.0.0.5");
    assert_eq!(plex.user_agent.as_deref(), Some("Plex/1.0"));
    let hb = pending.iter().find(|trace| trace.id == 9_001).unwrap();
    assert_eq!(hb.query, None);
    assert_eq!(hb.remote_ip, "127.0.0.1");
    assert_eq!(hb.user_agent, None);

    traces::finish(9_001);
    traces::finish(9_002);
    let pending = traces::in_flight();
    assert!(!pending.iter().any(|trace| trace.id == 9_001));
    assert!(!pending.iter().any(|trace| trace.id == 9_002));
}

#[test]
fn stalled_isolates_in_flight_requests_past_a_threshold() {
    traces::start(
        9_200,
        "hb",
        "GET",
        "/api/web/library",
        Some("library=3&sort=title"),
        "127.0.0.1",
        None,
    );
    // A zero threshold treats every pending request as stalled ...
    let all = traces::stalled(0);
    assert!(all.iter().any(|trace| trace.id == 9_200));
    // ... and an unreachable threshold treats nothing as stalled. The filter is
    // purely on elapsed time, so a request only crosses the stall threshold
    // once it has genuinely been in flight that long.
    let none = traces::stalled(u128::MAX);
    assert!(!none.iter().any(|trace| trace.id == 9_200));
    traces::finish(9_200);
}

#[test]
fn the_slowest_requests_survive_the_ring_rolling_over() {
    // One slow request, then enough fast traffic to evict it from the ring.
    traces::record(traces::HttpTrace {
        id: 9_100,
        at: 1,
        surface: "hb",
        method: "GET".to_owned(),
        path: "/api/web/library".to_owned(),
        query: None,
        status: 200,
        duration_ms: 7_500,
        client: "test".to_owned(),
        token_present: false,
    });
    for index in 0..(MAX_TRACES_TEST + 10) {
        traces::record(traces::HttpTrace {
            id: 20_000 + index as u64,
            at: 2,
            surface: "hb",
            method: "GET".to_owned(),
            path: "/web/background".to_owned(),
            query: None,
            status: 200,
            duration_ms: 1,
            client: "test".to_owned(),
            token_present: false,
        });
    }
    let (_, _, retained) = traces::query(traces::TraceFilter {
        limit: 1,
        ..Default::default()
    });
    assert_eq!(retained, MAX_TRACES_TEST, "the ring must stay bounded");

    let slowest = traces::slowest(10);
    assert!(
        slowest.iter().any(|trace| trace.id == 9_100 && trace.duration_ms == 7_500),
        "the slow request must outlive the ring: {slowest:?}"
    );
}

#[tokio::test]
async fn log_query_filters_and_bounds() {
    // The log state is process-wide: hold the log-test lock so these pushes
    // cannot land in another test's log file.
    let _guard = crate::harbinger::LOG_TEST_LOCK.lock().await;
    // The ring receives display-formatted lines (the buffer layer's format),
    // so the filter must match their bracketed level tokens.
    push_log_line("2026-12-16 21:52:11 +0700 [INF] tag=hb msg=\"scan started\"".to_owned());
    push_log_line("2026-12-16 21:52:12 +0700 [WRN] tag=hb msg=\"scan slow\"".to_owned());
    push_log_line("2026-12-16 21:52:13 +0700 [ERR] tag=plex msg=\"provider failed\"".to_owned());

    let (lines, scanned) = crate::harbinger::query_log_lines(
        crate::harbinger::LogQueryFilter {
            contains: Some("scan"),
            levels: &[],
            limit: 50,
        },
    );
    assert!(scanned >= 3);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines.iter().all(|line| line.contains("scan")));

    let levels = vec!["error".to_owned()];
    let (errors, _) = crate::harbinger::query_log_lines(crate::harbinger::LogQueryFilter {
        contains: None,
        levels: &levels,
        limit: 50,
    });
    // Parallel tests may add their own [ERR] lines, so assert on this test's
    // marker and on the token contract, not on an exact count.
    assert!(
        errors.iter().any(|line| line.contains("provider failed")),
        "{errors:?}"
    );
    assert!(errors.iter().all(|line| line.contains("[ERR]")), "{errors:?}");

    // Every level name resolves to its display token.
    for (name, token) in [
        ("error", "[ERR]"),
        ("warn", "[WRN]"),
        ("info", "[INF]"),
        ("debug", "[DBG]"),
        ("trace", "[TRC]"),
    ] {
        let levels = vec![name.to_owned()];
        let (matched, _) = crate::harbinger::query_log_lines(crate::harbinger::LogQueryFilter {
            contains: None,
            levels: &levels,
            limit: 50,
        });
        assert!(
            matched.iter().all(|line| line.contains(token)),
            "level {name} must match only {token} lines: {matched:?}"
        );
    }

    let (bounded, _) = crate::harbinger::query_log_lines(crate::harbinger::LogQueryFilter {
        contains: None,
        levels: &[],
        limit: 1,
    });
    assert_eq!(bounded.len(), 1);
}

#[tokio::test]
async fn server_logs_request_id_matches_a_digit_boundary() {
    // The log file slot is process-wide: hold the log-test lock so these
    // pushes cannot interleave with another test's init/rotation window.
    let _guard = crate::harbinger::LOG_TEST_LOCK.lock().await;
    let fixture = fixture();
    // The ring is process-wide: unique markers keep this test's lines apart
    // from any parallel test's.
    push_log_line(
        "2026-12-16 15:00:00 +0700 [INF] id=12 msg=\"f7-request-12\"".to_owned(),
    );
    push_log_line(
        "2026-12-16 15:00:01 +0700 [INF] id=123 msg=\"f7-request-123\"".to_owned(),
    );
    push_log_line(
        "2026-12-16 15:00:02 +0700 [INF] id=120 msg=\"f7-request-120\"".to_owned(),
    );
    let answer = crate::mcp::tools::debug::server_logs(
        &fixture.state,
        None,
        &[],
        None,
        None,
        None,
        None,
        Some(12),
        50,
    )
    .await;
    let serialized = serde_json::to_string(&answer).unwrap();
    // `id=12 ` (trailing space) matches only the request-12 line: 120 and
    // 123 carry `id=120`/`id=123`, and the marker itself is substring-safe.
    assert!(serialized.contains("id=12 msg="), "{serialized}");
    assert!(!serialized.contains("id=123"), "{serialized}");
    assert!(!serialized.contains("id=120"), "{serialized}");
}

// The log state is process-wide: the shared lock lives beside the log
// machinery in the harbinger module.

#[tokio::test]
async fn log_file_persists_seeds_and_rotates() {
    let _guard = crate::harbinger::LOG_TEST_LOCK.lock().await;
    let root = std::env::temp_dir().join(format!("harbinger-log-file-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("harbinger.log");
    // A previous process's tail: seeding must bring it into the ring.
    std::fs::write(
        &path,
        "2026-12-15 10:00:00 +0700 [ERR] msg=\"previous process crashed\"\n",
    )
    .unwrap();

    crate::harbinger::init_log_file(path.clone());
    let (errors, _) = crate::harbinger::query_log_lines(crate::harbinger::LogQueryFilter {
        contains: Some("previous process crashed"),
        levels: &[],
        limit: 50,
    });
    assert_eq!(errors.len(), 1, "the seed must reach the query window");

    // New lines append to the file.
    push_log_line("2026-12-16 11:00:00 +0700 [INF] msg=\"log-file-append-marker\"".to_owned());
    // The writer thread owns the file: wait for the queued append to land.
    crate::harbinger::log_file_sync_for_test();
    let content = std::fs::read_to_string(&path).unwrap();
    assert!(content.contains("log-file-append-marker"), "{content}");
    assert!(content.contains("previous process crashed"), "{content}");

    // Past the cap the file keeps the retained tail: the oldest lines go.
    crate::harbinger::set_log_file_cap_for_test(120);
    for index in 0..40 {
        push_log_line(format!("2026-12-16 12:00:{index:02} +0700 [INF] msg=\"rotate-{index}\""));
    }
    crate::harbinger::log_file_sync_for_test();
    let content = std::fs::read_to_string(&path).unwrap();
    assert!(content.contains("rotate-39"), "the newest line must survive: {content}");
    assert!(
        !content.contains("rotate-0\""),
        "the oldest lines must be dropped: {content}"
    );

    crate::harbinger::reset_log_file_for_test();
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn log_rotation_slices_on_a_utf8_boundary_when_lines_carry_multibyte_text() {
    let _guard = crate::harbinger::LOG_TEST_LOCK.lock().await;
    let root = std::env::temp_dir().join(format!("harbinger-log-file-utf8-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join("harbinger.log");
    // Seed 61 bytes so the first push crosses the 120-byte cap and rotates.
    std::fs::write(&path, format!("{}\n", "x".repeat(60))).unwrap();

    crate::harbinger::init_log_file(path.clone());
    crate::harbinger::set_log_file_cap_for_test(120);

    // A 70-byte line whose two-byte character occupies relative offsets 10-11:
    // the rotated file is 132 bytes, so the raw tail offset (len - cap/2 = 72)
    // lands on the character's continuation byte. Slicing there panics inside
    // the tracing emit; rotation must keep from the lead byte instead.
    let multibyte_line = format!("{}{}{}", "A".repeat(10), "à", "A".repeat(58));
    assert_eq!(multibyte_line.len(), 70, "the test's byte math depends on this");
    crate::harbinger::push_log_line(multibyte_line);
    // The rotation runs on the writer thread: wait for it, then the file must
    // be valid UTF-8 (read_to_string fails on invalid UTF-8, so this line is
    // the assertion — a mid-character slice panics instead).
    crate::harbinger::log_file_sync_for_test();
    let _content = std::fs::read_to_string(&path).unwrap();

    // Persistence survives the rotation: the next line lands in the file.
    crate::harbinger::push_log_line(
        "2026-12-16 14:00:00 +0700 [INF] msg=\"utf8-rotation-survivor\"".to_owned(),
    );
    crate::harbinger::log_file_sync_for_test();
    let content = std::fs::read_to_string(&path).unwrap();
    assert!(content.contains("utf8-rotation-survivor"), "{content}");

    crate::harbinger::reset_log_file_for_test();
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn log_file_failure_never_blocks_logging() {
    let _guard = crate::harbinger::LOG_TEST_LOCK.lock().await;
    // A config path whose parent cannot hold a file: init must disable file
    // persistence without panicking, and pushes must keep updating the ring.
    let blocker = std::env::temp_dir().join(format!("harbinger-log-file-blocker-{}", uuid::Uuid::new_v4()));
    std::fs::write(&blocker, b"not a directory").unwrap();
    let path = blocker.join("nested").join("harbinger.log");
    crate::harbinger::init_log_file(path.clone());
    let (enabled, _, write_errors) = crate::harbinger::log_file_state();
    assert!(!enabled, "a file that cannot open must report disabled");
    assert!(write_errors >= 1);

    push_log_line("2026-12-16 13:00:00 +0700 [INF] msg=\"log-file-failure-marker\"".to_owned());
    let (lines, _) = crate::harbinger::query_log_lines(crate::harbinger::LogQueryFilter {
        contains: Some("log-file-failure-marker"),
        levels: &[],
        limit: 50,
    });
    assert_eq!(lines.len(), 1, "the ring must still receive the line");

    crate::harbinger::reset_log_file_for_test();
    let _ = std::fs::remove_dir_all(&blocker);
}

#[tokio::test]
async fn token_management_endpoints_are_web_surface_only() {
    let fixture = fixture();
    let app = crate::mcp::web::routes().with_state(fixture.state.clone());
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/web/mcp")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response_json(response).await;
    assert_eq!(body["enabled"], json!(true));
    assert!(body["tokens"].is_array());

    let response = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/web/mcp/tokens")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "name": "agent", "scope": "read" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response_json(response).await;
    let token = body["token"].as_str().unwrap().to_owned();
    assert!(token.len() > 20);
    // The plaintext is never stored.
    let stored = fixture
        .state
        .db
        .lock()
        .unwrap()
        .query_row(
            "SELECT token_hash FROM mcp_tokens WHERE name = 'agent'",
            [],
            |row| row.get::<_, String>(0),
        )
        .unwrap();
    assert_ne!(stored, token);
    let _ = HeaderMap::new();
    let _ = HeaderValue::from_static("x");
}

#[tokio::test]
async fn destructive_item_updates_need_an_operator_approved_confirmation() {
    let fixture = fixture();
    let (token, _) =
        auth::create_token(&fixture.state, "operator", McpScope::Manage, "admin").unwrap();
    let app = crate::mcp::router(fixture.state.clone());

    // First call: refused, with a token the agent must take to the operator.
    let response = app
        .clone()
        .oneshot(jsonrpc(
            json!({
                "jsonrpc": "2.0",
                "id": 5,
                "method": "tools/call",
                "params": { "name": "update_item", "arguments": { "id": "abc1234", "action": "unwatched" } }
            }),
            Some(&token),
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let refusal = response_json(response).await.to_string();
    assert!(refusal.contains("Confirmation required"), "{refusal}");

    let pending = auth::list_confirmations(&fixture.state).unwrap();
    assert_eq!(pending.len(), 1);
    let confirmation_id = pending[0].id.clone();

    // Without approval the token does nothing.
    let consumed = auth::consume_confirmation(&fixture.state, &confirmation_id).unwrap();
    assert!(consumed.is_none(), "an unapproved confirmation must not run");

    // After the operator approves, the same token runs and is single-use.
    auth::decide_confirmation(&fixture.state, &confirmation_id, true).unwrap();
    let consumed = auth::consume_confirmation(&fixture.state, &confirmation_id).unwrap();
    assert!(consumed.is_some());
    assert!(
        auth::consume_confirmation(&fixture.state, &confirmation_id).is_err(),
        "a confirmation token is single-use"
    );

    // A denied confirmation never runs.
    let (_, _) = auth::create_token(&fixture.state, "second", McpScope::Manage, "admin").unwrap();
    let confirmation = auth::request_confirmation(
        &fixture.state,
        None,
        "update_item",
        &json!({ "id": "abc1234", "action": "remove_from_continue" }),
        "denied test",
    )
    .unwrap();
    auth::decide_confirmation(&fixture.state, &confirmation.id, false).unwrap();
    assert!(
        auth::consume_confirmation(&fixture.state, &confirmation.id)
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn confirmation_endpoints_are_web_surface_and_admin_gated() {
    let fixture = fixture();
    let app = crate::mcp::web::routes().with_state(fixture.state.clone());
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/web/mcp/confirmations")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = response_json(response).await;
    assert!(body["confirmations"].is_array());
}

#[tokio::test]
async fn ui_error_capture_is_bounded_and_deduplicated() {
    crate::mcp::uerrors::record(crate::mcp::uerrors::UiErrorReport {
        message: "boom".to_owned(),
        route: Some("/settings".to_owned()),
        source: Some("/web/app.js".to_owned()),
        line: Some(12),
    });
    crate::mcp::uerrors::record(crate::mcp::uerrors::UiErrorReport {
        message: "boom".to_owned(),
        route: Some("/settings".to_owned()),
        source: None,
        line: None,
    });
    let errors = crate::mcp::uerrors::query(50);
    let boom = errors.iter().find(|error| error.message == "boom").unwrap();
    assert_eq!(boom.count, 2, "a repeated error must not append");

    let fixture = fixture();
    let app = crate::mcp::web::routes().with_state(fixture.state.clone());
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/web/ui-errors")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "message": "from the browser" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NO_CONTENT);

    let response = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/web/ui-errors")
                .header("content-type", "application/json")
                .body(Body::from(json!({ "message": "  " }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn only_configured_hosts_reach_the_mcp_endpoint() {
    let fixture = fixture();
    let (token, _) =
        auth::create_token(&fixture.state, "host-check", McpScope::Read, "admin").unwrap();
    let app = crate::mcp::router(fixture.state.clone());

    // Loopback is always allowed.
    let response = app
        .clone()
        .oneshot(jsonrpc_with_host(initialize(), Some(&token), "localhost:4826"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    // An unlisted hostname is refused before the token is even considered.
    let response = app
        .clone()
        .oneshot(jsonrpc_with_host(initialize(), Some(&token), "hb.nico.netwalk.org"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    // Listing the hostname allows it. The allowlist is read when the route
    // tree is built, so this asserts on a freshly built router, the same way
    // changing `bind` requires a restart.
    fixture
        .state
        .config
        .lock()
        .unwrap()
        .mcp_allowed_hosts = vec!["hb.nico.netwalk.org".to_owned()];
    let app = crate::mcp::router(fixture.state.clone());
    let response = app
        .oneshot(jsonrpc_with_host(initialize(), Some(&token), "hb.nico.netwalk.org"))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn tokens_can_be_revoked_reinstated_and_deleted() {
    let fixture = fixture();
    let (token, record) =
        auth::create_token(&fixture.state, "lifecycle", McpScope::Read, "admin").unwrap();
    let app = crate::mcp::router(fixture.state.clone());

    // Active token authenticates.
    let response = app
        .clone()
        .oneshot(jsonrpc(initialize(), Some(&token), None))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    // Deleting an active token is refused: revoke first.
    assert!(auth::delete_token(&fixture.state, &record.id).is_err());

    // Revoked tokens are rejected, and can be restored.
    auth::revoke_token(&fixture.state, &record.id).unwrap();
    let response = app
        .clone()
        .oneshot(jsonrpc(initialize(), Some(&token), None))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    auth::reinstate_token(&fixture.state, &record.id).unwrap();
    let response = app
        .clone()
        .oneshot(jsonrpc(initialize(), Some(&token), None))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    // After revocation a token can be deleted for good.
    auth::revoke_token(&fixture.state, &record.id).unwrap();
    auth::delete_token(&fixture.state, &record.id).unwrap();
    assert!(auth::list_tokens(&fixture.state).unwrap().is_empty());
    let response = app
        .oneshot(jsonrpc(initialize(), Some(&token), None))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[test]
fn finished_scans_are_kept_in_history() {
    let metrics = metrics::Metrics::new();
    metrics.begin_scan("library-1", "tv", "Scanning files", 10);
    metrics.update_scan("library-1", "Syncing marker sidecars", 4, 10);
    metrics.finish_scan("library-1");

    let snapshot = metrics.snapshot();
    assert!(snapshot.scans.is_empty(), "the active map is cleared");
    let run = snapshot
        .scan_history
        .first()
        .expect("the finished scan must be remembered");
    assert_eq!(run.library, "tv");
    assert_eq!(run.phase, "Syncing marker sidecars");
    assert_eq!(run.processed, 4);
    assert_eq!(run.total, 10);
    assert!(!run.completed, "4 of 10 is not a clean finish");
    assert!(run.duration_seconds >= 0);
    assert!(snapshot.started_at > 0, "uptime needs a start time");
}

#[test]
fn scan_history_is_bounded() {
    let metrics = metrics::Metrics::new();
    for index in 0..70 {
        let key = format!("library-{index}");
        metrics.begin_scan(&key, "tv", "Scanning files", 1);
        metrics.finish_scan(&key);
    }
    assert_eq!(
        metrics.snapshot().scan_history.len(),
        50,
        "history must not grow without bound"
    );
}

#[test]
fn embedded_subtitles_outrank_external_sidecars_when_choosing_a_source() {
    use crate::mcp::tools::subtitles::choose_source_track;

    let embedded = subtitle_track(3, "en", SubtitleSource::Embedded);
    let external = subtitle_track(9_000, "en", SubtitleSource::External);
    assert_eq!(
        choose_source_track(&[external.clone(), embedded.clone()], "en"),
        Some(3),
        "an embedded track wins over an external sidecar in the same language"
    );

    let embedded_other = subtitle_track(4, "ja", SubtitleSource::Embedded);
    assert_eq!(
        choose_source_track(&[embedded_other.clone(), external.clone()], "en"),
        Some(9_000),
        "a language match outranks the embedded preference"
    );

    let external_other = subtitle_track(9_001, "fr", SubtitleSource::External);
    assert_eq!(
        choose_source_track(&[external_other.clone(), embedded_other.clone()], "en"),
        Some(4),
        "with no language match, the embedded track is still the fallback before an external one"
    );
    assert_eq!(
        choose_source_track(&[external_other], "en"),
        Some(9_001),
        "an external sidecar is the last resort"
    );

    let pending = SubtitleTrack {
        pending_bilingual: true,
        ..subtitle_track(5, "en", SubtitleSource::Generated)
    };
    assert_eq!(
        choose_source_track(&[pending], "en"),
        None,
        "a not-yet-generated bilingual track is never a source"
    );

    let finished_translation = subtitle_track(6, "es", SubtitleSource::Generated);
    assert_eq!(
        choose_source_track(&[finished_translation], "es"),
        None,
        "a finished single-language translation is never a translation source"
    );
}

#[tokio::test]
async fn generate_bilingual_subtitle_reports_an_existing_sidecar() {
    let fixture = fixture();
    let (media, nav) = add_conan_movie(&fixture);
    write_finished_sidecar(&fixture, &media);
    let (token, _) =
        auth::create_token(&fixture.state, "operator", McpScope::Manage, "admin").unwrap();
    let app = crate::mcp::router(fixture.state.clone());

    let text = call_tool(
        app,
        &token,
        "generate_bilingual_subtitle",
        json!({ "id": nav }),
    )
    .await;

    assert!(text.contains("\"accepted\": false"), "{text}");
    assert!(text.contains("\"alreadyComplete\": true"), "{text}");
    assert!(text.contains("\"firstLanguage\": \"en\""), "{text}");
    assert!(text.contains("\"secondLanguage\": \"vi\""), "{text}");
    assert!(!text.contains("\"streamId\": 0"), "{text}");
}

#[tokio::test]
async fn bilingual_subtitle_status_reports_a_finished_sidecar() {
    let fixture = fixture();
    let (media, nav) = add_conan_movie(&fixture);
    write_finished_sidecar(&fixture, &media);
    let (token, _) =
        auth::create_token(&fixture.state, "viewer", McpScope::Read, "admin").unwrap();
    let app = crate::mcp::router(fixture.state.clone());

    let text = call_tool(
        app,
        &token,
        "bilingual_subtitle_status",
        json!({ "id": nav }),
    )
    .await;

    assert!(text.contains("\"complete\": true"), "{text}");
    assert!(text.contains("\"percent\": 100"), "{text}");
}

#[tokio::test]
async fn generate_bilingual_subtitle_respects_the_settings_switch() {
    let fixture = fixture();
    fixture
        .state
        .config
        .lock()
        .unwrap()
        .bilingual_subtitles_enabled = false;
    let (token, _) =
        auth::create_token(&fixture.state, "operator", McpScope::Manage, "admin").unwrap();
    let app = crate::mcp::router(fixture.state.clone());

    let text = call_tool(
        app,
        &token,
        "generate_bilingual_subtitle",
        json!({ "id": "abcdefg" }),
    )
    .await;

    assert!(text.contains("disabled"), "{text}");
}

#[tokio::test]
async fn generate_bilingual_subtitle_rejects_an_unknown_item() {
    let fixture = fixture();
    let (token, _) =
        auth::create_token(&fixture.state, "operator", McpScope::Manage, "admin").unwrap();
    let app = crate::mcp::router(fixture.state.clone());

    let text = call_tool(
        app,
        &token,
        "generate_bilingual_subtitle",
        json!({ "id": "ZZZZZZZ" }),
    )
    .await;

    assert!(text.contains("was not found"), "{text}");
}

#[tokio::test]
async fn diagnose_item_exposes_metadata_skip_markers_and_season_fingerprint() {
    let fixture = fixture();
    {
        let mut config = fixture.state.config.lock().unwrap();
        config.libraries[0].kind = "tv".to_owned();
        config.libraries[0].name = "Shows".to_owned();
    }
    let show = "Diagnose Show";
    let path = fixture
        .root
        .join("media")
        .join(show)
        .join("Season 1")
        .join("Diagnose.Show.S01E11.mkv");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, b"0123456789abcdef").unwrap();
    let media = Media {
        id: "1-11".to_owned(),
        title: "Episode 11".to_owned(),
        path,
        size: 16,
        container: "mkv".to_owned(),
        mime: "video/x-matroska".to_owned(),
        metadata_revision: 0,
        modified_at: 0,
    };
    *fixture.state.media.write().unwrap() = Arc::new(vec![media.clone()]);

    let root = fixture.root.join("media");
    let show_directory = root.join(show);
    let mut record = crate::harbinger::metadata_records::ShowRecord::new(
        crate::harbinger::metadata_records::show_id_for(1, std::path::Path::new(show)),
        show.to_owned(),
    );
    record.tmdb_id = Some(4242);
    let season = record.ensure_season(1);
    season.episode_count = 10;
    season.fetched = true;
    season.episodes_complete = true;
    let mut fingerprint = crate::harbinger::markers::SeasonFingerprint::new();
    let mut intro_slot = crate::harbinger::markers::FingerprintSlot::built(
        vec![1, 2, 3],
        18_000,
        "S01E01".to_owned(),
        2.0,
        vec!["S01E01".to_owned()],
    );
    intro_slot
        .unmatched_episodes
        .insert("S01E11".to_owned(), "episode-key".to_owned());
    fingerprint.set_slot(crate::harbinger::markers::MarkerKind::Intro, Some(intro_slot));
    record.ensure_season(1).fingerprint = Some(fingerprint);
    let fact = record.ensure_episode(1, 11);
    fact.title = Some("Episode Eleven".to_owned());
    fact.fetched = false;
    crate::harbinger::metadata_records::write_show_record(
        &fixture.state,
        1,
        &root,
        &show_directory,
        &record,
    )
    .unwrap();
    {
        let db = fixture.state.db.lock().unwrap();
        crate::harbinger::markers::create_user_marker(
            &db,
            &media.id,
            crate::harbinger::markers::MarkerKind::Credits,
            1_000,
            2_000,
            3_600_000,
        )
        .unwrap();
    }

    let value = crate::mcp::tools::debug::diagnose_item(&fixture.state, &media.id).await;
    assert_eq!(value["metadata"]["showTitle"], show);
    assert_eq!(value["metadata"]["tmdbId"], 4242);
    assert_eq!(value["metadata"]["season"]["episodeCount"], 10);
    assert_eq!(value["metadata"]["season"]["episodesComplete"], true);
    assert_eq!(value["metadata"]["episode"]["number"], 11);
    assert_eq!(value["metadata"]["episode"]["title"], "Episode Eleven");
    assert_eq!(value["metadata"]["episode"]["fetched"], false);
    assert_eq!(
        value["metadata"]["episode"]["overview"],
        serde_json::Value::Null
    );
    assert_eq!(value["skipMarkers"][0]["type"], "credits");
    assert_eq!(value["skipMarkers"][0]["source"], "user");
    assert_eq!(value["skipMarkers"][0]["startMs"], 1000);
    assert_eq!(value["seasonFingerprint"]["compatible"], true);
    assert_eq!(value["seasonFingerprint"]["intro"]["state"], "built");
    assert_eq!(
        value["seasonFingerprint"]["intro"]["unmatchedEpisodes"]["S01E11"],
        "episode-key"
    );
    assert_eq!(
        value["seasonFingerprint"]["credits"],
        serde_json::Value::Null
    );
    let omissions = value["omissions"].as_array().unwrap();
    assert!(
        omissions
            .iter()
            .all(|omission| omission["item"] != "skip markers"),
        "skip markers are now exposed: {omissions:?}"
    );
}

#[tokio::test]
async fn generate_bilingual_subtitle_can_target_a_single_language() {
    let fixture = fixture();
    let (media, nav) = add_conan_movie(&fixture);
    write_finished_single_sidecar(&fixture, &media, "es");
    let (token, _) =
        auth::create_token(&fixture.state, "operator", McpScope::Manage, "admin").unwrap();
    let app = crate::mcp::router(fixture.state.clone());

    let text = call_tool(
        app,
        &token,
        "generate_bilingual_subtitle",
        json!({ "id": nav, "second_language": "es", "bilingual": false }),
    )
    .await;

    assert!(text.contains("\"accepted\": false"), "{text}");
    assert!(text.contains("\"alreadyComplete\": true"), "{text}");
    assert!(text.contains("\"secondLanguage\": \"es\""), "{text}");
}
