//! Immich-compatible read-only API served on Harbinger's own listener
//! (`@rules.immich.immich_own_listener`). Targets the current stable Immich
//! client (v3.4) whose photo timeline is driven by the NDJSON sync stream:
//! the app syncs users/assets/exifs locally, then fetches thumbnails and
//! originals by asset id (`@rules.immich.immich_check_references` — spec:
//! `open-api/immich-openapi-specs.json` on the `release/v3.4` branch).

use crate::harbinger::images;
use crate::harbinger::{find_media, media_modified_at, stream_file, AppState};
use axum::extract::Path;
use axum::http::{header, HeaderMap, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::extract::State;
use axum::{Json, Router};
use chrono::{DateTime, Utc};
use rand_core::{OsRng, RngCore};
use rusqlite::params;
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use tracing::{info, warn};

/// The client version this API speaks. The mobile app gates its sync type
/// selection on this (see `ServerCapability` in the app): 3.4.x selects the
/// V2 asset payloads and V2 auth users, which this implementation serves.
const IMMICH_MAJOR: u32 = 3;
const IMMICH_MINOR: u32 = 4;
const IMMICH_PATCH: u32 = 2;

/// The single Harbinger user as presented to Immich clients.
const IMMICH_USER_NAME: &str = "Administrator";

pub(crate) fn router(state: AppState) -> Router {
    let api = Router::new()
        // Server info (public; the app probes ping to validate a server URL).
        .route("/server/ping", get(ping))
        .route("/server/version", get(version))
        .route("/server/features", get(features))
        .route("/server/config", get(server_config))
        .route("/public/config", get(public_config))
        // Auth (login is public; the rest need a session).
        .route("/auth/login", post(login))
        .route("/auth/validateToken", post(validate_token))
        .route("/auth/status", get(auth_status))
        .route("/auth/logout", post(logout))
        // Users.
        .route("/users", get(users))
        .route("/users/me", get(me))
        .route("/users/me/preferences", get(me_preferences))
        // Sync (the mobile timeline's data source).
        .route("/sync/stream", post(sync_stream))
        .route("/sync/ack", post(sync_ack).delete(sync_ack_delete))
        // Assets (browse, thumbnails, originals).
        .route("/assets", get(assets_search))
        .route("/assets/:id", get(asset_detail))
        .route("/assets/:id/metadata", get(asset_metadata))
        .route("/assets/:id/thumbnail", get(asset_thumbnail))
        .route("/assets/:id/original", get(asset_original))
        // Supporting read surfaces.
        .route("/map/markers", get(map_markers))
        .route("/timeline/buckets", get(timeline_buckets))
        .route("/timeline/bucket", get(timeline_bucket))
        .route("/activities", get(activities))
        .route("/search/explore", get(search_explore));
    Router::new()
        .nest("/api", api)
        .route("/.well-known/immich", get(well_known))
        .fallback(immich_not_found)
        .with_state(state)
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn immich_json(value: serde_json::Value) -> Response {
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json")],
        value.to_string(),
    )
        .into_response()
}

fn immich_error(status: StatusCode, message: &str) -> Response {
    (
        status,
        json!({"message": message, "error": status.canonical_reason().unwrap_or("error"), "statusCode": status.as_u16()}).to_string(),
    )
        .into_response()
}

async fn immich_not_found() -> Response {
    let response = immich_error(
        StatusCode::NOT_FOUND,
        "The resource you requested was not found on this server",
    );
    response
}

struct ImmichUser {
    session_id: String,
    email: String,
}

fn token_hash(token: &str) -> String {
    let mut digest = Sha256::digest(token.as_bytes()).to_vec();
    digest.reverse();
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn random_token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    let mut out = String::with_capacity(64);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// Authenticate an Immich session from the request headers. The mobile app
/// sends `Authorization: Bearer <accessToken>` (the web app uses the
/// `accessToken` cookie).
fn authenticate(state: &AppState, headers: &HeaderMap) -> Result<ImmichUser, Response> {
    let token = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .or_else(|| {
            headers
                .get(header::COOKIE)
                .and_then(|value| value.to_str().ok())
                .and_then(|cookies| {
                    cookies
                        .split(';')
                        .filter_map(|pair| pair.trim().strip_prefix("accessToken="))
                        .next()
                })
        })
        .ok_or_else(|| immich_error(StatusCode::UNAUTHORIZED, "Access token missing"))?;
    let hash = token_hash(token);
    let user = state
        .db
        .lock()
        .map_err(|_| immich_error(StatusCode::INTERNAL_SERVER_ERROR, "Database unavailable"))
        .and_then(|db| {
            db.query_row(
                "SELECT session_id, email FROM immich_sessions WHERE token_hash = ?1",
                params![hash],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .map_err(|_| immich_error(StatusCode::UNAUTHORIZED, "Invalid or expired session"))
        })?;
    let now = Utc::now().timestamp();
    if let Ok(db) = state.db.lock() {
        let _ = db.execute(
            "UPDATE immich_sessions SET last_seen = ?1 WHERE session_id = ?2",
            params![now, user.0],
        );
    }
    Ok(ImmichUser {
        session_id: user.0,
        email: user.1,
    })
}

/// The single Harbinger user as an Immich user object (users/me shape).
fn user_admin_json(state: &AppState, email: &str) -> serde_json::Value {
    let user_id = images::immich_user_id().to_string();
    let now = Utc::now();
    let created = state
        .db
        .lock()
        .ok()
        .and_then(|db| {
            db.query_row(
                "SELECT MIN(created_at) FROM immich_sessions",
                [],
                |row| row.get::<_, i64>(0),
            )
            .ok()
        })
        .unwrap_or_else(|| now.timestamp());
    let created_at = DateTime::from_timestamp(created, 0)
        .map(|dt| dt.to_rfc3339())
        .unwrap_or_else(|| now.to_rfc3339());
    json!({
        "id": user_id,
        "name": IMMICH_USER_NAME,
        "email": email,
        "isAdmin": true,
        "avatarColor": "primary",
        "profileImagePath": "",
        "profileChangedAt": now.to_rfc3339(),
        "createdAt": created_at,
        "updatedAt": now.to_rfc3339(),
        "deletedAt": null,
        "quotaSizeInBytes": -1,
        "quotaUsageInBytes": 0,
        "shouldChangePassword": false,
        "status": "active",
        "storageLabel": "",
        "oauthId": "",
        "license": null,
        "clusterGroupId": ""
    })
}

fn user_json(email: &str) -> serde_json::Value {
    let user_id = images::immich_user_id().to_string();
    json!({
        "id": user_id,
        "email": email,
        "name": IMMICH_USER_NAME,
        "profileImagePath": "",
        "profileChangedAt": Utc::now().to_rfc3339(),
        "avatarColor": "primary"
    })
}

fn image_asset_media(state: &AppState, asset_id: &str) -> Option<crate::harbinger::Media> {
    let media_key = {
        let connection = state.db.lock().ok()?;
        connection
            .query_row(
                "SELECT media_key FROM sync_asset WHERE asset_id = ?1",
                params![asset_id],
                |row| row.get::<_, String>(0),
            )
            .ok()?
    };
    find_media(state, &media_key)
}

fn iso_utc(secs: i64) -> String {
    DateTime::from_timestamp(secs, 0)
        .map(|dt| dt.to_rfc3339())
        .unwrap_or_else(|| Utc::now().to_rfc3339())
}

/// Local naive ISO string ("2024-05-01T12:34:56") — the field the mobile
/// app's timeline groups buckets on (`localDateTime`).
fn local_date_time(secs: i64) -> String {
    let Some(dt) = DateTime::from_timestamp(secs, 0) else {
        return iso_utc(secs);
    };
    dt.with_timezone(&chrono::Local)
        .format("%Y-%m-%dT%H:%M:%S")
        .to_string()
}

// ---------------------------------------------------------------------------
// Server info
// ---------------------------------------------------------------------------

async fn ping() -> Response {
    immich_json(json!({"res": "pong"}))
}

async fn version() -> Response {
    immich_json(json!({
        "major": IMMICH_MAJOR,
        "minor": IMMICH_MINOR,
        "patch": IMMICH_PATCH,
        "prerelease": null,
        "featureLevel": 0
    }))
}

async fn features() -> Response {
    immich_json(json!({
        "smartSearch": false,
        "duplicateDetection": false,
        "configFile": false,
        "facialRecognition": false,
        "map": false,
        "backups": false,
        "trash": false,
        "reverseGeocoding": false,
        "importFaces": false,
        "oauth": false,
        "oauthAutoLaunch": false,
        "passwordLogin": true,
        "sidecar": false,
        "search": true,
        "email": false,
        "ocr": false,
        "realtimeTranscoding": false
    }))
}

async fn server_config() -> Response {
    immich_json(json!({
        "oauthButtonText": "",
        "loginPageMessage": "",
        "trashDays": 30,
        "userDeleteDelay": 1,
        "isInitialized": true,
        "isOnboarded": true,
        "externalDomain": "",
        "publicUsers": false,
        "mapDarkStyleUrl": "",
        "mapLightStyleUrl": "",
        "maintenanceMode": false,
        "minFaces": 3
    }))
}

async fn public_config() -> Response {
    immich_json(json!({
        "ffmpeg": {"realtime": {"enabled": false}},
        "map": {"enabled": false, "darkStyle": "", "lightStyle": ""},
        "oauth": {"enabled": false, "buttonText": "", "autoLaunch": false},
        "passkey": {"enabled": false},
        "passwordLogin": {"enabled": true},
        "server": {"loginPageMessage": ""}
    }))
}

async fn well_known() -> Response {
    immich_json(json!({"api": {"endpoint": "/api"}}))
}

// ---------------------------------------------------------------------------
// Auth
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct LoginBody {
    email: String,
    password: String,
}

async fn login(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<LoginBody>,
) -> Response {
    if body.email.trim().is_empty() {
        return immich_error(StatusCode::UNAUTHORIZED, "Incorrect email or password");
    }
    let email = body.email.trim().to_lowercase();
    // Harbinger has a single administrator. The Immich client asks for an
    // email plus the account password; any non-empty email is accepted so
    // the phone user does not need to know a server-specific address.
    if !crate::harbinger::admin_password_valid(&state, &body.password) {
        info!(email = %email, "Immich login failed: wrong password");
        return immich_error(StatusCode::UNAUTHORIZED, "Incorrect email or password");
    }
    let token = random_token();
    let hash = token_hash(&token);
    let session_id = uuid::Uuid::new_v4().to_string();
    let now = Utc::now().timestamp();
    let Ok(db) = state.db.lock() else {
        return immich_error(StatusCode::INTERNAL_SERVER_ERROR, "Database unavailable");
    };
    let device_model = headers
        .get("deviceModel")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    let device_type = headers
        .get("deviceType")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    if let Err(error) = db.execute(
        "INSERT INTO immich_sessions (session_id, token_hash, email, device_model, device_type, created_at, last_seen)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![session_id, hash, email, device_model, device_type, now],
    ) {
        warn!(%error, "could not create Immich session");
        return immich_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Could not create session",
        );
    }
    let user_id = images::immich_user_id().to_string();
    let cookie = format!(
        "accessToken={token}; Path=/; HttpOnly; SameSite=Lax"
    );
    let response = immich_json(json!({
        "accessToken": token,
        "userId": user_id,
        "userEmail": email,
        "name": IMMICH_USER_NAME,
        "profileImagePath": "",
        "isAdmin": true,
        "shouldChangePassword": false,
        "isOnboarded": true
    }));
    let mut response = response;
    if let Ok(value) = header::HeaderValue::from_str(&cookie) {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    response
}

async fn validate_token(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if authenticate(&state, &headers).is_err() {
        return immich_error(StatusCode::UNAUTHORIZED, "Invalid session");
    }
    immich_json(json!({"authStatus": true}))
}

async fn auth_status(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if authenticate(&state, &headers).is_err() {
        return immich_error(StatusCode::UNAUTHORIZED, "Invalid session");
    }
    immich_json(json!({
        "pinCode": false,
        "password": true,
        "isElevated": false
    }))
}

async fn logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Ok(user) = authenticate(&state, &headers) {
        if let Ok(db) = state.db.lock() {
            let _ = db.execute(
                "DELETE FROM immich_sessions WHERE session_id = ?1",
                params![user.session_id],
            );
            let _ = db.execute(
                "DELETE FROM sync_checkpoint WHERE session_id = ?1",
                params![user.session_id],
            );
        }
    }
    let mut response = immich_json(json!({"successful": true, "redirectUri": ""}));
    response.headers_mut().append(
        header::SET_COOKIE,
        header::HeaderValue::from_str("accessToken=; Path=/; Max-Age=0")
            .expect("static cookie value"),
    );
    response
}

// ---------------------------------------------------------------------------
// Users
// ---------------------------------------------------------------------------

async fn users(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Ok(user) = authenticate(&state, &headers) else {
        return immich_error(StatusCode::UNAUTHORIZED, "Invalid session");
    };
    immich_json(json!([user_admin_json(&state, &user.email)]))
}

async fn me(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let Ok(user) = authenticate(&state, &headers) else {
        return immich_error(StatusCode::UNAUTHORIZED, "Invalid session");
    };
    immich_json(user_admin_json(&state, &user.email))
}

async fn me_preferences(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if authenticate(&state, &headers).is_err() {
        return immich_error(StatusCode::UNAUTHORIZED, "Invalid session");
    }
    immich_json(json!({
        "albums": {"defaultAssetOrder": "desc"},
        "cast": {"gCastEnabled": false},
        "download": {"archiveSize": 0, "includeEmbeddedVideos": false},
        "emailNotifications": {"albumInvite": false, "albumUpdate": false, "enabled": false},
        "folders": {"enabled": false, "sidebarWeb": false},
        "memories": {"duration": 30, "enabled": false, "sidebarWeb": false},
        "people": {"enabled": false, "sidebarWeb": false, "updateStrategy": "self"},
        "purchase": {"hideBuyButtonUntil": "2000-01-01T00:00:00.000Z", "showSupportBadge": true},
        "ratings": {"enabled": false},
        "recentlyAdded": {"sidebarWeb": false},
        "sharedLinks": {"enabled": false, "sidebarWeb": false},
        "tags": {"enabled": false, "sidebarWeb": false}
    }))
}

// ---------------------------------------------------------------------------
// Sync
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct SyncStreamBody {
    #[serde(default)]
    types: Vec<String>,
    #[serde(default)]
    reset: bool,
}

fn parse_ack(ack: &str) -> (String, String, String) {
    let mut parts = ack.split('|');
    let ty = parts.next().unwrap_or_default().to_owned();
    let update_id = parts.next().unwrap_or_default().to_owned();
    let extra_id = parts.next().unwrap_or_default().to_owned();
    (ty, update_id, extra_id)
}

/// One streamed sync line.
struct SyncLine {
    ty: &'static str,
    data: serde_json::Value,
    ack: String,
}

fn sync_line(ty: &'static str, data: serde_json::Value, update_id: &str) -> SyncLine {
    SyncLine {
        ty,
        data,
        ack: format!("{ty}|{update_id}"),
    }
}

async fn sync_stream(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<SyncStreamBody>,
) -> Response {
    let Ok(user) = authenticate(&state, &headers) else {
        return immich_error(StatusCode::UNAUTHORIZED, "Invalid session");
    };
    if body.reset {
        images::sync_checkpoint_delete(&state, &user.session_id, &[]);
    }
    if let Err(error) = images::reconcile_sync_assets(&state) {
        warn!(%error, "image sync reconcile failed");
    }
    let checkpoints = images::sync_checkpoint_get(&state, &user.session_id);
    let now_id = images::immich_now_id().to_string();
    let requested: std::collections::HashSet<&str> =
        body.types.iter().map(String::as_str).collect();

    let mut lines: Vec<SyncLine> = Vec::new();

    // Auth users and full users: a single stable row each.
    let user_update_id = images::immich_user_id().to_string();
    let auth_user_data = || {
        json!({
            "id": user_update_id,
            "name": IMMICH_USER_NAME,
            "email": user.email,
            "isAdmin": true,
            "deletedAt": null,
            "pinCode": "",
            "profileChangedAt": Utc::now().to_rfc3339(),
            "hasProfileImage": false,
            "oauthId": "",
            "quotaSizeInBytes": -1,
            "quotaUsageInBytes": 0,
            "storageLabel": "",
            "avatarColor": "primary"
        })
    };
    if requested.contains("AuthUsersV1") {
        if let Some(ack) = checkpoints.get("AuthUserV1") {
            let (_, update_id, _) = parse_ack(ack);
            if update_id != user_update_id {
                lines.push(sync_line("AuthUserV1", auth_user_data(), &user_update_id));
            }
        } else {
            lines.push(sync_line("AuthUserV1", auth_user_data(), &user_update_id));
        }
    }
    if requested.contains("AuthUsersV2") {
        if let Some(ack) = checkpoints.get("AuthUserV2") {
            let (_, update_id, _) = parse_ack(ack);
            if update_id != user_update_id {
                lines.push(sync_line("AuthUserV2", auth_user_data(), &user_update_id));
            }
        } else {
            lines.push(sync_line("AuthUserV2", auth_user_data(), &user_update_id));
        }
    }
    let user_data = || {
        json!({
            "id": user_update_id,
            "name": IMMICH_USER_NAME,
            "email": user.email,
            "deletedAt": null,
            "profileChangedAt": Utc::now().to_rfc3339(),
            "hasProfileImage": false,
            "avatarColor": "primary"
        })
    };
    if requested.contains("UsersV1") {
        if let Some(ack) = checkpoints.get("UserV1") {
            let (_, update_id, _) = parse_ack(ack);
            if update_id != user_update_id {
                lines.push(sync_line("UserV1", user_data(), &user_update_id));
            }
        } else {
            lines.push(sync_line("UserV1", user_data(), &user_update_id));
        }
    }

    // Assets: deletes first, then upserts (mirrors the reference server).
    // Checkpoints are stored only when the client acks (`/sync/ack`), exactly
    // like the reference implementation, so a mid-stream disconnect simply
    // re-sends from the last acked id.
    let streamed_assets: Vec<images::SyncAssetRow> = if requested.contains("AssetsV1")
        || requested.contains("AssetsV2")
    {
        let asset_type = if requested.contains("AssetsV2") {
            "AssetV2"
        } else {
            "AssetV1"
        };
        let (rows, deletes) = match images::sync_asset_view(&state) {
            Ok(view) => view,
            Err(error) => {
                warn!(%error, "could not read sync assets");
                return immich_error(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Could not read sync assets",
                );
            }
        };
        let delete_ack = checkpoints
            .get("AssetDeleteV1")
            .map(|ack| parse_ack(ack).1)
            .unwrap_or_default();
        for delete in &deletes {
            if delete.create_id <= delete_ack {
                continue;
            }
            lines.push(sync_line(
                "AssetDeleteV1",
                json!({"assetId": delete.asset_id}),
                &delete.create_id,
            ));
        }
        let upsert_ack = checkpoints
            .get(asset_type)
            .map(|ack| parse_ack(ack).1)
            .unwrap_or_default();
        let streamed: Vec<images::SyncAssetRow> = rows
            .into_iter()
            .filter(|row| row.update_id > upsert_ack)
            .collect();
        for row in &streamed {
            let data = asset_sync_json(row, &user);
            lines.push(sync_line(asset_type, data, &row.update_id));
        }
        streamed
    } else {
        Vec::new()
    };

    // Exif rows follow the assets they describe.
    if requested.contains("AssetExifsV1") && !streamed_assets.is_empty() {
        let exif_ack = checkpoints
            .get("AssetExifV1")
            .map(|ack| parse_ack(ack).1)
            .unwrap_or_default();
        for row in streamed_assets
            .iter()
            .filter(|row| row.update_id > exif_ack)
            .cloned()
        {
            if row.file_created_at == 0 && row.file_modified_at == 0 {
                continue;
            }
            let data = json!({
                "assetId": row.asset_id,
                "city": "",
                "state": "",
                "country": "",
                "dateTimeOriginal": if row.file_created_at > 0 { iso_utc(row.file_created_at) } else { String::new() },
                "description": "",
                "exifImageHeight": row.height,
                "exifImageWidth": row.width,
                "exposureTime": "",
                "fNumber": 0.0,
                "fileSizeInByte": row.file_size,
                "focalLength": 0.0,
                "fps": 0.0,
                "iso": 0,
                "latitude": 0.0,
                "lensModel": "",
                "longitude": 0.0,
                "make": "",
                "model": "",
                "modifyDate": iso_utc(row.file_modified_at),
                "orientation": "1",
                "profileDescription": "",
                "projectionType": "EPSG:4326",
                "rating": 0,
                "timeZone": ""
            });
            lines.push(sync_line("AssetExifV1", data, &row.update_id));
        }
    }

    // Stream complete, then end the response (the reference server is a
    // one-shot stream; the app re-syncs on resume).
    lines.push(SyncLine {
        ty: "SyncCompleteV1",
        data: json!({}),
        ack: format!("SyncCompleteV1|{now_id}"),
    });

    let mut body = String::with_capacity(lines.len() * 512);
    for line in &lines {
        let value = json!({"type": line.ty, "data": line.data, "ack": line.ack});
        body.push_str(&value.to_string());
        body.push('\n');
    }
    info!(
        session = %user.session_id,
        events = lines.len(),
        "Immich sync stream served"
    );
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/jsonlines+json")],
        body,
    )
        .into_response()
}

fn asset_sync_json(row: &images::SyncAssetRow, _user: &ImmichUser) -> serde_json::Value {
    json!({
        "id": row.asset_id,
        "checksum": row.checksum,
        "createdAt": iso_utc(row.created_at),
        "deletedAt": null,
        "duration": 0,
        "fileCreatedAt": iso_utc(row.file_created_at),
        "fileModifiedAt": iso_utc(row.file_modified_at),
        "height": row.height,
        "isEdited": false,
        "isFavorite": false,
        "libraryId": null,
        "livePhotoVideoId": null,
        "localDateTime": local_date_time(row.file_created_at),
        "originalFileName": row.original_filename,
        "ownerId": images::immich_user_id().to_string(),
        "stackId": null,
        "thumbhash": "",
        "type": "IMAGE",
        "visibility": "timeline",
        "width": row.width
    })
}

#[derive(Deserialize)]
struct SyncAckSetBody {
    acks: Vec<String>,
}

async fn sync_ack(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<SyncAckSetBody>,
) -> Response {
    let Ok(user) = authenticate(&state, &headers) else {
        return immich_error(StatusCode::UNAUTHORIZED, "Invalid session");
    };
    for ack in &body.acks {
        let (entity_type, _, _) = parse_ack(ack);
        if entity_type.is_empty() {
            continue;
        }
        images::sync_checkpoint_store(&state, &user.session_id, &entity_type, ack);
    }
    StatusCode::NO_CONTENT.into_response()
}

#[derive(Deserialize)]
struct SyncAckDeleteBody {
    #[serde(default)]
    types: Vec<String>,
}

async fn sync_ack_delete(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<SyncAckDeleteBody>,
) -> Response {
    let Ok(user) = authenticate(&state, &headers) else {
        return immich_error(StatusCode::UNAUTHORIZED, "Invalid session");
    };
    let types: Vec<&str> = body.types.iter().map(String::as_str).collect();
    images::sync_checkpoint_delete(&state, &user.session_id, &types);
    StatusCode::NO_CONTENT.into_response()
}

// ---------------------------------------------------------------------------
// Assets
// ---------------------------------------------------------------------------

async fn assets_search(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if authenticate(&state, &headers).is_err() {
        return immich_error(StatusCode::UNAUTHORIZED, "Invalid session");
    }
    immich_json(json!({
        "items": [],
        "total": 0,
        "count": 0,
        "facets": [],
        "nextCursor": "",
        "nextPage": ""
    }))
}

async fn asset_detail(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(asset_id): Path<String>,
) -> Response {
    let Ok(user) = authenticate(&state, &headers) else {
        return immich_error(StatusCode::UNAUTHORIZED, "Invalid session");
    };
    let Some(media) = image_asset_media(&state, &asset_id) else {
        return immich_error(StatusCode::NOT_FOUND, "Asset not found");
    };
    let (width, height, taken_at, checksum) = {
        let connection = state.db.lock().ok();
        let info = connection
            .as_ref()
            .and_then(|db| images::image_info_read(db, &media));
        match info {
            Some(info) => (info.width, info.height, info.taken_at, info.checksum),
            None => (0, 0, media_modified_at(&media) as i64, String::new()),
        }
    };
    immich_json(json!({
        "id": asset_id,
        "checksum": checksum,
        "createdAt": iso_utc(taken_at),
        "duration": 0,
        "fileCreatedAt": iso_utc(taken_at),
        "fileModifiedAt": iso_utc(media_modified_at(&media) as i64),
        "hasMetadata": true,
        "height": height,
        "isArchived": false,
        "isEdited": false,
        "isFavorite": false,
        "isOffline": false,
        "isTrashed": false,
        "libraryId": null,
        "livePhotoVideoId": null,
        "localDateTime": local_date_time(taken_at),
        "originalFileName": media.title,
        "originalMimeType": media.mime,
        "originalPath": media.path.to_string_lossy(),
        "owner": user_json(&user.email),
        "ownerId": images::immich_user_id().to_string(),
        "people": [],
        "stack": null,
        "tags": [],
        "thumbhash": "",
        "type": "IMAGE",
        "updatedAt": iso_utc(media_modified_at(&media) as i64),
        "visibility": "timeline",
        "width": width,
        "exifInfo": {
            "dateTimeOriginal": iso_utc(taken_at),
            "exifImageWidth": width,
            "exifImageHeight": height,
            "fileSizeInByte": media.size as i64,
            "modifyDate": iso_utc(media_modified_at(&media) as i64),
            "orientation": "1",
            "projectionType": "EPSG:4326",
            "make": "",
            "model": "",
            "city": "",
            "state": "",
            "country": "",
            "description": "",
            "timeZone": ""
        }
    }))
}

async fn asset_metadata(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(asset_id): Path<String>,
) -> Response {
    if authenticate(&state, &headers).is_err() {
        return immich_error(StatusCode::UNAUTHORIZED, "Invalid session");
    }
    if image_asset_media(&state, &asset_id).is_none() {
        return immich_error(StatusCode::NOT_FOUND, "Asset not found");
    }
    immich_json(json!([]))
}

async fn asset_thumbnail(
    State(state): State<AppState>,
    headers: HeaderMap,
    uri: Uri,
    Path(asset_id): Path<String>,
) -> Response {
    if authenticate(&state, &headers).is_err() {
        return immich_error(StatusCode::UNAUTHORIZED, "Invalid session");
    }
    let Some(media) = image_asset_media(&state, &asset_id) else {
        return immich_error(StatusCode::NOT_FOUND, "Asset not found");
    };
    let size = uri
        .query()
        .and_then(|query| {
            form_urlencoded::parse(query.as_bytes())
                .find(|(key, _)| key == "size")
                .map(|(_, value)| value.into_owned())
        })
        .unwrap_or_default();
    if size == "original" {
        // The reference server redirects full-size requests to the
        // download endpoint.
        let mut response = stream_file(&media, axum::http::Method::GET, headers, false).await;
        if let Ok(location) = header::HeaderValue::from_str(&format!("/api/assets/{asset_id}/original")) {
            response.headers_mut().insert(header::LOCATION, location);
            return response;
        }
        return response;
    }
    if let Some(bytes) = images::image_thumb_jpeg(&state, &media, 1024).await {
        let mut response =
            (StatusCode::OK, [(header::CONTENT_TYPE, "image/jpeg")], bytes).into_response();
        set_image_cache_headers(response.headers_mut());
        return response;
    }
    // Source format is not decodable (e.g. HEIC without FFmpeg support):
    // fall back to the original so the client still renders something.
    let response = stream_file(&media, axum::http::Method::GET, headers, false).await;
    response
}

async fn asset_original(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(asset_id): Path<String>,
) -> Response {
    if authenticate(&state, &headers).is_err() {
        return immich_error(StatusCode::UNAUTHORIZED, "Invalid session");
    }
    let Some(media) = image_asset_media(&state, &asset_id) else {
        return immich_error(StatusCode::NOT_FOUND, "Asset not found");
    };
    stream_file(&media, axum::http::Method::GET, headers, false).await
}

fn set_image_cache_headers(headers: &mut axum::http::HeaderMap) {
    if let Ok(value) = header::HeaderValue::from_str("private, max-age=86400") {
        headers.insert(header::CACHE_CONTROL, value);
    }
}

// ---------------------------------------------------------------------------
// Timeline + supporting reads
// ---------------------------------------------------------------------------

/// Collect the current image assets for timeline queries (single pass over
/// the sync table).
fn timeline_assets(state: &AppState) -> Vec<images::SyncAssetRow> {
    let Ok((rows, _)) = images::sync_asset_view(state) else {
        return Vec::new();
    };
    rows
}

fn bucket_key(secs: i64, group_by: &str) -> String {
    let dt = DateTime::from_timestamp(secs, 0);
    let Some(dt) = dt else {
        return Utc::now().format("%Y-%m-%d").to_string();
    };
    match group_by {
        "month" => dt.format("%Y-%m-01T00:00:00.000Z").to_string(),
        _ => dt.format("%Y-%m-%dT00:00:00.000Z").to_string(),
    }
}

async fn timeline_buckets(State(state): State<AppState>, headers: HeaderMap, uri: Uri) -> Response {
    if authenticate(&state, &headers).is_err() {
        return immich_error(StatusCode::UNAUTHORIZED, "Invalid session");
    }
    let query = parse_query(&uri);
    let order = query.get("order").map(String::as_str).unwrap_or("DESC");
    let descending = order.eq_ignore_ascii_case("DESC");
    let mut buckets: HashMap<String, i64> = HashMap::new();
    for row in timeline_assets(&state) {
        let secs = if row.file_created_at > 0 {
            row.file_created_at
        } else {
            row.file_modified_at
        };
        *buckets.entry(bucket_key(secs, "day")).or_insert(0) += 1;
    }
    let mut entries: Vec<serde_json::Value> = buckets
        .into_iter()
        .map(|(time_bucket, count)| json!({"timeBucket": time_bucket, "count": count}))
        .collect();
    entries.sort_by(|a, b| {
        let left = a["timeBucket"].as_str().unwrap_or_default();
        let right = b["timeBucket"].as_str().unwrap_or_default();
        left.cmp(right)
    });
    if descending {
        entries.reverse();
    }
    immich_json(json!(entries))
}

async fn timeline_bucket(State(state): State<AppState>, headers: HeaderMap, uri: Uri) -> Response {
    if authenticate(&state, &headers).is_err() {
        return immich_error(StatusCode::UNAUTHORIZED, "Invalid session");
    }
    let query = parse_query(&uri);
    let Some(bucket) = query.get("timeBucket").cloned() else {
        return immich_error(StatusCode::BAD_REQUEST, "Missing timeBucket");
    };
    let descending = query
        .get("order")
        .map(|value| value.eq_ignore_ascii_case("DESC"))
        .unwrap_or(true);
    let with_coordinates = query
        .get("withCoordinates")
        .map(|value| value == "true")
        .unwrap_or(false);
    let mut selected: Vec<(String, i64, f64)> = Vec::new();
    for row in timeline_assets(&state) {
        let secs = if row.file_created_at > 0 {
            row.file_created_at
        } else {
            row.file_modified_at
        };
        if bucket_key(secs, "day") == bucket {
            selected.push((row.asset_id.clone(), secs, row.width as f64 / row.height.max(1) as f64));
        }
    }
    selected.sort_by(|a, b| a.1.cmp(&b.1));
    if descending {
        selected.reverse();
    }
    let ids: Vec<&str> = selected.iter().map(|item| item.0.as_str()).collect();
    let mut response = json!({
        "id": ids,
        "createdAt": selected.iter().map(|item| iso_utc(item.1)).collect::<Vec<_>>(),
        "duration": selected.iter().map(|_| 0).collect::<Vec<_>>(),
        "fileCreatedAt": selected.iter().map(|item| iso_utc(item.1)).collect::<Vec<_>>(),
        "isFavorite": selected.iter().map(|_| false).collect::<Vec<_>>(),
        "isImage": selected.iter().map(|_| true).collect::<Vec<_>>(),
        "isTrashed": selected.iter().map(|_| false).collect::<Vec<_>>(),
        "livePhotoVideoId": selected.iter().map(|_| "").collect::<Vec<_>>(),
        "localOffsetHours": selected.iter().map(|_| 0.0).collect::<Vec<_>>(),
        "ownerId": selected.iter().map(|_| images::immich_user_id().to_string()).collect::<Vec<_>>(),
        "projectionType": selected.iter().map(|_| "EPSG:4326").collect::<Vec<_>>(),
        "ratio": selected.iter().map(|item| if item.2 > 0.0 { item.2 } else { 1.0 }).collect::<Vec<_>>(),
        "thumbhash": selected.iter().map(|_| "").collect::<Vec<_>>(),
        "visibility": selected.iter().map(|_| "timeline").collect::<Vec<_>>()
    });
    if with_coordinates {
        if let Some(object) = response.as_object_mut() {
            object.insert("city".to_owned(), json!([]));
            object.insert("country".to_owned(), json!([]));
            object.insert(
                "latitude".to_owned(),
                json!(selected.iter().map(|_| 0.0).collect::<Vec<_>>()),
            );
            object.insert(
                "longitude".to_owned(),
                json!(selected.iter().map(|_| 0.0).collect::<Vec<_>>()),
            );
        }
    }
    immich_json(response)
}

fn parse_query(uri: &Uri) -> HashMap<String, String> {
    uri.query()
        .map(|query| {
            form_urlencoded::parse(query.as_bytes())
                .map(|(key, value)| (key.into_owned(), value.into_owned()))
                .collect()
        })
        .unwrap_or_default()
}

async fn map_markers(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if authenticate(&state, &headers).is_err() {
        return immich_error(StatusCode::UNAUTHORIZED, "Invalid session");
    }
    immich_json(json!([]))
}

async fn activities(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if authenticate(&state, &headers).is_err() {
        return immich_error(StatusCode::UNAUTHORIZED, "Invalid session");
    }
    immich_json(json!([]))
}

async fn search_explore(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if authenticate(&state, &headers).is_err() {
        return immich_error(StatusCode::UNAUTHORIZED, "Invalid session");
    }
    immich_json(json!([]))
}

// ---------------------------------------------------------------------------

/// Convenience: the shared media snapshot (used by tests).
#[cfg(test)]
pub(crate) fn immich_media_snapshot(state: &AppState) -> Vec<crate::harbinger::Media> {
    crate::harbinger::media_snapshot(state).iter().cloned().collect()
}

/// All enabled image libraries' media (used by tests).
#[cfg(test)]
pub(crate) fn immich_image_media(state: &AppState) -> Vec<crate::harbinger::Media> {
    let Ok(config) = state.config.lock() else {
        return Vec::new();
    };
    let media_index = crate::harbinger::media_snapshot(state);
    config
        .libraries
        .iter()
        .filter(|library| library.enabled && images::is_image_library(&library.kind))
        .flat_map(|library| {
            media_index
                .iter()
                .filter(|media| crate::harbinger::media_in_library(media, library))
                .cloned()
        })
        .collect()
}
