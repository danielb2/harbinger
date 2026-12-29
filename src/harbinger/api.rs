use super::*;
use axum::routing::{any, get, post};

const FAVICON: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/favicon.ico"));
const APP_JS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/app.js"));
const VIEWS_CARDS_JS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/cards.js"));
const VIEWS_HOME_JS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/home.js"));
const VIEWS_LIBRARY_JS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/library.js"));
const VIEWS_BOOKS_JS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/books.js"));
const VIEWS_SETTINGS_JS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/settings.js"));
const VIEWS_SHOW_JS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/show.js"));
const VIEWS_PHOTO_JS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/photo.js"));
const VIEWS_AUDIOBOOK_JS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/audiobook.js"));
const VIEWS_READER_JS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/reader.js"));
const VIEWS_WATCH_JS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/watch.js"));
const HLS_JS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/hls.min.js"));
const SHELL_HTML: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/index.html"));
const SHELL_CSS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/styles.css"));
const AUTH_HTML: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/auth.html"));
const AUTH_JS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/auth.js"));
const AUTH_CSS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/auth.css"));
async fn web_app_js() -> Response {
    js_module_response(APP_JS).await
}

async fn web_views_cards_js() -> Response {
    js_module_response(VIEWS_CARDS_JS).await
}

async fn web_views_home_js() -> Response {
    js_module_response(VIEWS_HOME_JS).await
}

async fn web_views_library_js() -> Response {
    js_module_response(VIEWS_LIBRARY_JS).await
}

async fn web_views_books_js() -> Response {
    js_module_response(VIEWS_BOOKS_JS).await
}

async fn web_views_settings_js() -> Response {
    js_module_response(VIEWS_SETTINGS_JS).await
}

async fn web_views_show_js() -> Response {
    js_module_response(VIEWS_SHOW_JS).await
}

async fn web_views_photo_js() -> Response {
    js_module_response(VIEWS_PHOTO_JS).await
}

async fn web_views_audiobook_js() -> Response {
    js_module_response(VIEWS_AUDIOBOOK_JS).await
}

async fn web_views_reader_js() -> Response {
    js_module_response(VIEWS_READER_JS).await
}

async fn web_views_watch_js() -> Response {
    js_module_response(VIEWS_WATCH_JS).await
}

async fn web_hls_js() -> Response {
    js_module_response(HLS_JS).await
}

async fn js_module_response(source: &'static str) -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        source,
    )
        .into_response()
}

/// The one static document every UI route serves. The client app (web/app.js)
/// fills in the shell chrome from /api/web/shell and renders views into
/// <main id="app">, so no per-request HTML is built for the shell itself.
fn spa_shell_response() -> Response {
    let mut response = Html(SHELL_HTML).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

async fn web_styles_css() -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        SHELL_CSS,
    )
        .into_response()
}

async fn web_auth_js() -> Response {
    js_module_response(AUTH_JS).await
}

async fn web_auth_css() -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        AUTH_CSS,
    )
        .into_response()
}

/// Routes owned by the Harbinger web UI and its 4826 listener surface.
pub(crate) fn web_routes() -> Router<AppState> {
    Router::new()
        .route("/", get(root_handler))
        .route("/favicon.ico", get(favicon_handler))
        .route("/web/app.js", get(web_app_js))
        .route("/web/styles.css", get(web_styles_css))
        .route("/web/auth.js", get(web_auth_js))
        .route("/web/auth.css", get(web_auth_css))
        .route("/web/views/cards.js", get(web_views_cards_js))
        .route("/web/views/home.js", get(web_views_home_js))
        .route("/web/views/library.js", get(web_views_library_js))
        .route("/web/views/books.js", get(web_views_books_js))
        .route("/web/views/settings.js", get(web_views_settings_js))
        .route("/web/views/show.js", get(web_views_show_js))
        .route("/web/views/photo.js", get(web_views_photo_js))
        .route("/web/views/audiobook.js", get(web_views_audiobook_js))
        .route("/web/views/reader.js", get(web_views_reader_js))
        .route("/web/views/watch.js", get(web_views_watch_js))
        .route("/web/hls.min.js", get(web_hls_js))
        .route("/api/web/watch", get(api_web_watch))
        .route("/api/web/home", get(api_web_home))
        .route("/api/web/library", get(api_web_library))
        .route("/api/web/item", get(api_web_item))
        .route("/api/web/photo", get(api_web_photo))
        .route("/api/web/audiobook", get(api_web_audiobook))
        .route("/api/web/audiobook-bookmark", post(api_web_audiobook_bookmark_save))
        .route("/api/web/audiobook-bookmark/delete", post(api_web_audiobook_bookmark_delete))
        .route("/api/web/show", get(api_web_show))
        .route("/api/web/books/:library/:item", get(api_web_book))
        .route("/api/web/read", get(crate::books::api::reader_metadata))
        .route(
            "/api/web/read/:library/:item/chapter/:index",
            get(crate::books::api::reader_chapter),
        )
        .route("/api/web/settings", get(api_web_settings))
        .route("/api/web/browse", get(api_web_browse))
        .merge(crate::mcp::web::routes())
        .merge(crate::opds::web::routes())
        .route("/auth", get(auth_page))
        .route("/auth/state", get(auth_state))
        .route("/auth/setup", post(auth_setup))
        .route("/auth/login", post(auth_login))
        .route("/auth/logout", post(auth_logout))
        .route("/web/dashboard/stats", get(dashboard_stats))
        .route("/web/background", get(background_status))
        .route("/api/web/search", get(api_web_search))
        .route("/web/stream", any(web_stream))
        .route("/web/hls", get(web_hls))
        .route("/web/index.html", get(web_index_redirect))
        .route("/web/", get(web_index_redirect))
        .route("/web/progress", get(web_progress).post(update_web_progress))
        .route("/web/translation-stop", post(stop_web_translation))
        .route("/web/watch-action", post(web_watch_action))
        .route(
            "/web/audiobook-cover",
            post(set_audiobook_cover).layer(DefaultBodyLimit::max(10 * 1024 * 1024)),
        )
        .route("/web/audiobook-cover/options", get(audiobook_cover_options))
        .route("/web/audiobook-cover/image", get(audiobook_cover_image))
        .route("/web/audiobook-cover/select", post(select_audiobook_cover))
        .route("/web/audiobook-cover/url", post(set_audiobook_cover_url))
        .route("/web/audio-selection", post(update_web_audio_selection))
        .route(
            "/web/subtitle-selection",
            get(web_subtitle_selection).post(update_web_subtitle_selection),
        )
        .route(
            "/web/subtitle-selection/socket",
            get(web_subtitle_selection_socket),
        )
        .route("/web/subtitle", get(web_subtitle))
        .route("/web/subtitle-search", get(web_subtitle_search))
        .route("/web/subtitle-download", post(web_subtitle_download))
        .route(
            "/web/subtitle-download-status",
            get(web_subtitle_download_status),
        )
        .route("/web/translated-subtitle", post(web_translated_subtitle))
        .route("/web/translation-progress", post(web_translation_progress))
        // Artwork bytes are API responses, not pages: they live under /api and
        // address an item by its 7-char MID, never the internal
        // `<library>-<sequence>` id (@rules.harbinger.media_id_format).
        .route("/api/artwork/media/:id/:kind", get(web_media_artwork))
        .route("/api/artwork/episode/:id", get(web_episode_artwork))
        // Legacy artwork paths redirect so a page emitted before the move
        // keeps working; new markup and JSON never emit them.
        .route(
            "/web/artwork/media/:id/:kind",
            get(legacy_web_artwork_redirect),
        )
        .route(
            "/web/episode-artwork/:id",
            get(legacy_web_episode_artwork_redirect),
        )
        .route("/web/info", get(web_info))
        .route("/web/tv-match/search", get(tv_match_search))
        .route("/web/tv-match/select", post(tv_match_select))
        .route("/web/book-match/search", get(book_match_search))
        .route("/web/book-match/select", post(book_match_select))
        .route(
            "/settings",
            get(settings_page).post(save_translation_settings),
        )
        .route("/settings/translation", post(save_translation_settings))
        .route("/settings/skipping", post(save_skip_settings))
        .route("/settings/subtitles", post(save_subtitle_settings))
        .route("/settings/logs/socket", get(settings_logs_socket))
        .route("/settings/logs/download", get(download_logs))
        .route("/settings/logs/level", post(update_log_level))
        .route("/settings/logs/clear", post(clear_logs))
        .route("/settings/libraries", post(create_library))
        .route("/settings/libraries/:id/rename", post(rename_library))
        .route("/settings/libraries/:id/save", post(save_library_settings))
        .route("/settings/libraries/:id/delete", post(delete_library))
        .route("/settings/folders", post(add_library_folder))
        .route("/settings/folders/remove", post(remove_library_folder))
        .route("/settings/folders/edit", post(edit_library_folder))
        .route("/settings/libraries/display", post(update_library_display))
        .route(
            "/settings/libraries/scan-settings",
            post(update_library_scan_settings),
        )
        .route("/settings/scan", post(scan_all_libraries))
        .route("/settings/libraries/:id/rematch", post(rematch_library_handler))
        .route("/settings/preferences", post(update_preferences))
        .route("/settings/server-name", post(update_server_name))
        .route("/settings/users", post(create_user))
        .route("/settings/users/:id/update", post(update_user))
        .route("/settings/users/:id/password", post(update_user_password))
        .route("/settings/plex/start", get(start_plex_auth))
        .route("/settings/plex/status", get(plex_auth_status))
        .route("/settings/plex/callback", get(plex_auth_callback))
        .route("/settings/plex/disconnect", post(disconnect_plex))
        .route("/settings/plex/claim", post(claim_plex_with_code))
        .route(
            "/settings/libraries/:id/scan",
            post(scan_library_metadata_handler),
        )
        .route(
            "/settings/libraries/:id/scan-files",
            post(scan_library_inventory_handler),
        )
        .route("/settings/media/scan", post(scan_media_metadata))
        .merge(crate::books::routes())
        .merge(crate::harbinger::hb_api::router())
}

fn users_redirect(status: Option<&str>, error: Option<&str>) -> Response {
    let mut url = String::from("/settings?tab=users");
    if let Some(status) = status {
        url.push_str("&user_status=");
        url.push_str(&url_encode(status));
    }
    if let Some(error) = error {
        url.push_str("&user_error=");
        url.push_str(&url_encode(error));
    }
    Redirect::to(&url).into_response()
}

/// Async-aware variant of `users_redirect`: SPA form posts get 204 or a plain
/// error body instead of a redirect.
fn users_response(headers: &HeaderMap, status: Option<&str>, error: Option<&str>) -> Response {
    if is_async_settings_action(headers) {
        if let Some(error) = error {
            return (StatusCode::BAD_REQUEST, error.to_owned()).into_response();
        }
        return StatusCode::NO_CONTENT.into_response();
    }
    users_redirect(status, error)
}

fn normalize_user_type(value: &str) -> Option<&'static str> {
    match value {
        "admin" => Some("admin"),
        "guest" => Some("guest"),
        _ => None,
    }
}

pub(crate) async fn create_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<UserCreateForm>,
) -> Response {
    let username = form.username.trim();
    if username.is_empty() || username.chars().count() > 64 {
        return users_response(&headers, None, Some("Enter a username between 1 and 64 characters."));
    }
    if form.password.len() < 8 {
        return users_response(&headers, None, Some("Password must be at least 8 characters."));
    }
    let Some(user_type) = normalize_user_type(&form.user_type) else {
        return users_response(&headers, None, Some("Choose a valid role."));
    };
    let salt = SaltString::generate(&mut OsRng);
    let Ok(hash) = Argon2::default().hash_password(form.password.as_bytes(), &salt) else {
        return users_response(&headers, None, Some("Could not create the user. Try again."));
    };
    let Ok(db) = state.db.lock() else {
        return users_response(&headers, None, Some("Could not access the user database. Try again."));
    };
    let exists = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM users WHERE id = ?1 OR username = ?2)",
            params![username, username],
            |row| row.get::<_, bool>(0),
        )
        .unwrap_or(false);
    if exists {
        return users_response(&headers, None, Some("That username is already taken."));
    }
    if db
        .execute(
            "INSERT INTO users (id, name, username, password_hash, user_type) VALUES (?1, ?2, ?2, ?3, ?4)",
            params![username, username, hash.to_string(), user_type],
        )
        .is_err()
    {
        return users_response(&headers, None, Some("Could not create the user. Try again."));
    }
    users_response(&headers, Some("User created."), None)
}

pub(crate) async fn update_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Form(form): Form<UserUpdateForm>,
) -> Response {
    let username = form.username.trim();
    if username.is_empty() || username.chars().count() > 64 {
        return users_response(&headers, None, Some("Enter a username between 1 and 64 characters."));
    }
    let Some(user_type) = normalize_user_type(&form.user_type) else {
        return users_response(&headers, None, Some("Choose a valid role."));
    };
    let Ok(db) = state.db.lock() else {
        return users_response(&headers, None, Some("Could not access the user database. Try again."));
    };
    let current = db.query_row(
        "SELECT user_type, is_active FROM users WHERE id = ?1",
        [&id],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
    );
    let Ok((current_type, current_active)) = current else {
        return users_response(&headers, None, Some("That user no longer exists."));
    };
    let taken = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM users WHERE username = ?1 AND id <> ?2)",
            params![username, id],
            |row| row.get::<_, bool>(0),
        )
        .unwrap_or(false);
    if taken {
        return users_response(&headers, None, Some("That username is already taken."));
    }
    let remains_admin = current_type == "admin" && current_active != 0;
    if remains_admin && (user_type != "admin" || !form.is_active) {
        let other_admins = db
            .query_row(
                "SELECT COUNT(*) FROM users WHERE user_type = 'admin' AND is_active = 1 AND id <> ?1",
                [&id],
                |row| row.get::<_, i64>(0),
            )
            .unwrap_or(0);
        if other_admins == 0 {
            return users_response(
                &headers,
                None,
                Some("Keep at least one active administrator before changing this account."),
            );
        }
    }
    if db
        .execute(
            "UPDATE users SET name = ?1, username = ?1, user_type = ?2, is_active = ?3 WHERE id = ?4",
            params![username, user_type, i64::from(form.is_active), id],
        )
        .is_err()
    {
        return users_response(&headers, None, Some("Could not save the user. Try again."));
    }
    users_response(&headers, Some("User updated."), None)
}

pub(crate) async fn update_user_password(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Form(form): Form<UserPasswordForm>,
) -> Response {
    if form.password.len() < 8 {
        return users_response(&headers, None, Some("Password must be at least 8 characters."));
    }
    if form.password != form.confirm_password {
        return users_response(&headers, None, Some("The new passwords do not match."));
    }
    let salt = SaltString::generate(&mut OsRng);
    let Ok(hash) = Argon2::default().hash_password(form.password.as_bytes(), &salt) else {
        return users_response(&headers, None, Some("Could not update the password. Try again."));
    };
    let Ok(db) = state.db.lock() else {
        return users_response(&headers, None, Some("Could not access the user database. Try again."));
    };
    match db.execute(
        "UPDATE users SET password_hash = ?1 WHERE id = ?2",
        params![hash.to_string(), id],
    ) {
        Ok(0) => return users_response(&headers, None, Some("That user no longer exists.")),
        Ok(_) => {}
        Err(_) => return users_response(&headers, None, Some("Could not update the password. Try again.")),
    }
    if id == "admin"
        && db
            .execute(
                "INSERT INTO web_admin (id, password_hash) VALUES (1, ?1)
                 ON CONFLICT(id) DO UPDATE SET password_hash = excluded.password_hash",
                [hash.to_string()],
            )
            .is_err()
    {
        return users_response(
            &headers,
            Some("User password updated, but the web sign-in password could not be synchronized."),
            None,
        );
    }
    users_response(&headers, Some("Password updated."), None)
}

#[derive(serde::Deserialize)]
pub(crate) struct UserCreateForm {
    username: String,
    password: String,
    #[serde(default = "default_guest")]
    user_type: String,
}

#[derive(serde::Deserialize)]
pub(crate) struct UserUpdateForm {
    username: String,
    #[serde(default = "default_guest")]
    user_type: String,
    #[serde(default)]
    is_active: bool,
}

#[derive(serde::Deserialize)]
pub(crate) struct UserPasswordForm {
    password: String,
    #[serde(default)]
    confirm_password: String,
}

fn default_guest() -> String {
    "guest".to_owned()
}

pub(crate) async fn favicon_handler() -> Response {
    (
        [
            (header::CONTENT_TYPE, "image/x-icon"),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        FAVICON,
    )
        .into_response()
}

pub(crate) async fn download_logs() -> Response {
    let mut body = recent_log_history().join("\n");
    if !body.is_empty() {
        body.push('\n');
    }
    let filename = format!(
        "harbinger-logs-{}.log",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    );
    let disposition = HeaderValue::from_str(&format!("attachment; filename=\"{filename}\""))
        .unwrap_or_else(|_| HeaderValue::from_static("attachment"));
    (
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/plain; charset=utf-8"),
            ),
            (header::CONTENT_DISPOSITION, disposition),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        ],
        body,
    )
        .into_response()
}

#[derive(Deserialize)]
pub(crate) struct LogLevelForm {
    pub(crate) level: String,
}

pub(crate) async fn update_log_level(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<LogLevelForm>,
) -> Response {
    if let Err(error) = set_log_level(&form.level) {
        return settings_action_error(&headers, StatusCode::BAD_REQUEST, &error);
    }
    store_explicit_setting(&state, "log_level", current_log_level());
    settings_action_response(&headers, "/settings?tab=logs")
}

pub(crate) async fn clear_logs(headers: HeaderMap) -> Response {
    clear_log_lines();
    settings_action_response(&headers, "/settings?tab=logs")
}

pub(crate) async fn settings_logs_socket(upgrade: WebSocketUpgrade) -> Response {
    let mut response = upgrade
        .on_upgrade(|mut socket| async move {
            let mut updates = log_broadcast().subscribe();
            let (mut last_sequence, lines) = recent_log_snapshot();
            let snapshot = serde_json::json!({
                "type": "snapshot",
                "sequence": last_sequence,
                "lines": lines,
            });
            if socket.send(Message::Text(snapshot.to_string().into())).await.is_err() {
                return;
            }
            loop {
                tokio::select! {
                    message = socket.recv() => match message {
                        Some(Ok(Message::Ping(payload))) => {
                            if socket.send(Message::Pong(payload)).await.is_err() {
                                break;
                            }
                        }
                        Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                        Some(Ok(Message::Text(_) | Message::Binary(_) | Message::Pong(_))) => {}
                    },
                    update = updates.recv() => match update {
                        Ok(LogEvent::Entry(sequence, line)) if sequence > last_sequence => {
                            let event = serde_json::json!({
                                "type": "entry",
                                "sequence": sequence,
                                "line": line,
                            });
                            if socket.send(Message::Text(event.to_string().into())).await.is_err() {
                                break;
                            }
                            last_sequence = sequence;
                        }
                        Ok(LogEvent::Cleared(sequence)) => {
                            let event = serde_json::json!({
                                "type": "cleared",
                                "sequence": sequence,
                            });
                            if socket.send(Message::Text(event.to_string().into())).await.is_err() {
                                break;
                            }
                            last_sequence = sequence;
                        }
                        Ok(_) => {}
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                            let (sequence, lines) = recent_log_snapshot();
                            let snapshot = serde_json::json!({
                                "type": "snapshot",
                                "sequence": sequence,
                                "lines": lines,
                            });
                            if socket.send(Message::Text(snapshot.to_string().into())).await.is_err() {
                                break;
                            }
                            last_sequence = sequence;
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            }
        })
        .into_response();
    response.extensions_mut().insert(SuppressHttpResponseLog);
    response
}

pub(crate) async fn web_translation_progress(
    State(state): State<AppState>,
    Json(request): Json<WebTranslationProgressRequest>,
) -> Response {
    if !state
        .config
        .lock()
        .is_ok_and(|config| config.bilingual_subtitles_enabled)
    {
        return (
            StatusCode::FORBIDDEN,
            "Bilingual subtitles are disabled in Settings",
        )
            .into_response();
    }
    if request.first_language == request.second_language
        || isolang::Language::from_639_1(&request.first_language).is_none()
        || isolang::Language::from_639_1(&request.second_language).is_none()
    {
        return (
            StatusCode::BAD_REQUEST,
            "Choose two distinct supported languages",
        )
            .into_response();
    }
    let Some(media) = media_for_nav_id(&state, &request.id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let (final_path, checkpoint_path) = if request.single_language {
        (
            configured_single_subtitle_path(&state, &media, &request.second_language, "srt"),
            single_checkpoint_path(&state, &media, &request.second_language),
        )
    } else {
        (
            configured_bilingual_subtitle_path(
                &state,
                &media,
                &request.first_language,
                &request.second_language,
                "srt",
            ),
            PathBuf::from(format!(
                "{}.part",
                configured_bilingual_subtitle_path(
                    &state,
                    &media,
                    &request.first_language,
                    &request.second_language,
                    "vtt"
                )
                .to_string_lossy()
            )),
        )
    };
    let total = match request.total_cues {
        Some(total) if total <= 20_000 => total,
        Some(_) => {
            return (
                StatusCode::BAD_REQUEST,
                "Subtitle track contains too many cues",
            )
                .into_response()
        }
        None => {
            if let Some(total) =
                crate::harbinger::subtitle_marker_total_cues(&checkpoint_path).await
            {
                total
            } else {
                let (contents, _, format) =
                    match read_subtitle_source(&state, &media, request.stream_id).await {
                        Ok(source) => source,
                        Err(error) => return (StatusCode::BAD_REQUEST, error).into_response(),
                    };
                match subtitles::parse_subtitles(&subtitle_to_vtt(&contents, &format)) {
                    Ok(cues) => cues.len(),
                    Err(error) => return (StatusCode::BAD_REQUEST, error).into_response(),
                }
            }
        }
    };
    let source_key = request.source_key.as_deref();
    let finished =
        if source_key.is_none() || subtitle_marker_source_matches(&final_path, source_key).await {
            tokio::fs::read_to_string(&final_path).await.ok()
        } else {
            None
        };
    let staged = if let Some(contents) = finished.as_ref() {
        contents.clone()
    } else if source_key.is_none()
        || subtitle_marker_source_matches(&checkpoint_path, source_key).await
    {
        tokio::fs::read_to_string(&checkpoint_path)
            .await
            .unwrap_or_default()
    } else {
        String::new()
    };
    let completed = subtitles::parse_subtitles(&staged)
        .map(|cues| cues.len())
        .unwrap_or(0)
        .min(total);
    let percent = if total == 0 {
        0
    } else {
        (completed * 100 / total) as u8
    };
    Json(serde_json::json!({
        "completed": completed,
        "total": total,
        "percent": if finished.is_some() { 100 } else { percent },
        "complete": finished.is_some(),
    }))
    .into_response()
}

pub(crate) async fn web_translated_subtitle(
    State(state): State<AppState>,
    Json(request): Json<WebTranslatedSubtitleRequest>,
) -> Response {
    info!(
        id = %request.id,
        prepared = request.prepared,
        source_stream_id = request.stream_id,
        first_language = %request.first_language,
        second_language = %request.second_language,
        "bilingual subtitle translation request received"
    );

    if !state
        .config
        .lock()
        .is_ok_and(|config| config.bilingual_subtitles_enabled)
    {
        return (
            StatusCode::FORBIDDEN,
            "Bilingual subtitles are disabled in Settings",
        )
            .into_response();
    }
    if !request.prepared {
        return (
            StatusCode::FORBIDDEN,
            "Use the Generate bilingual subtitle button to start generation",
        )
            .into_response();
    }
    if request.first_language == request.second_language
        || isolang::Language::from_639_1(&request.first_language).is_none()
        || isolang::Language::from_639_1(&request.second_language).is_none()
    {
        return (
            StatusCode::BAD_REQUEST,
            "Choose two distinct supported languages",
        )
            .into_response();
    }
    let Some(media) = media_for_nav_id(&state, &request.id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let (contents, inferred_source_language, format) = if request.source_cues.is_empty() {
        match read_subtitle_source(&state, &media, request.stream_id).await {
            Ok(source) => source,
            Err(error) => {
                warn!(media = %media.title, source_stream_id = request.stream_id, error = %error, "bilingual subtitle generation could not start");
                return (StatusCode::BAD_REQUEST, error).into_response();
            }
        }
    } else {
        match browser_cues_to_srt(&request.source_cues) {
            Ok(contents) => (
                contents,
                request
                    .source_language
                    .as_deref()
                    .unwrap_or("und")
                    .to_owned(),
                "srt".to_owned(),
            ),
            Err(error) => return (StatusCode::BAD_REQUEST, error).into_response(),
        }
    };
    let source_language = request
        .source_language
        .as_deref()
        .map(str::trim)
        .filter(|code| {
            code.len() == 2 && isolang::Language::from_639_1(&code.to_ascii_lowercase()).is_some()
        })
        .map(str::to_ascii_lowercase)
        .unwrap_or(inferred_source_language);
    let (contents, format) = if request.prepared {
        (
            vtt_to_srt(&subtitle_to_vtt(&contents, &format)),
            "srt".to_owned(),
        )
    } else {
        (contents, format)
    };
    if request.single_language && request.second_language == source_language {
        return (
            StatusCode::BAD_REQUEST,
            "Choose a target language different from the subtitle's own language",
        )
            .into_response();
    }
    let generation_started = std::time::Instant::now();
    info!(
        media = %media.title,
        prepared = request.prepared,
        single_language = request.single_language,
        source_stream_id = request.stream_id,
        first_language = %request.first_language,
        second_language = %request.second_language,
        client_source_cues = request.source_cues.len(),
        "subtitle generation started"
    );
    let started = spawn_bilingual_generation(
        &state,
        &media,
        &request.first_language,
        &request.second_language,
        contents,
        source_language,
        format,
        request.single_language,
        true,
    )
    .await;
    let checkpoint = if request.single_language {
        staged_single_vtt(&state, &media, &request.second_language).await
    } else {
        staged_bilingual_vtt(
            &state,
            &media,
            &request.first_language,
            &request.second_language,
        )
        .await
    };
    if let Some(vtt) = checkpoint {
        info!(
            media = %media.title,
            prepared = request.prepared,
            single_language = request.single_language,
            started,
            elapsed_ms = generation_started.elapsed().as_millis(),
            "subtitle generation checkpoint ready"
        );
        return (
            [
                (header::CONTENT_TYPE, "text/vtt; charset=utf-8"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            vtt,
        )
            .into_response();
    }
    warn!(media = %media.title, "subtitle generation could not create a checkpoint");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "Subtitle generation could not be started",
    )
        .into_response()
}

pub(crate) async fn web_progress(
    State(state): State<AppState>,
    Query(query): Query<ProgressQuery>,
) -> Response {
    let Some(media_key) = web_progress_key_for_id(&state, &query.id).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(connection) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let progress = connection.query_row(
        "SELECT position_ms, duration_ms, watched FROM watch_progress WHERE user_id = ?1 AND media_key = ?2",
        (USER_ID, media_key.as_str()),
        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, Option<i64>>(1)?, row.get::<_, bool>(2)?)),
    );
    match progress {
        Ok((position_ms, duration_ms, watched)) => Json(serde_json::json!({
            "positionMs": position_ms,
            "durationMs": duration_ms,
            "watched": watched
        }))
        .into_response(),
        Err(rusqlite::Error::QueryReturnedNoRows) => {
            Json(serde_json::json!({"positionMs": 0, "durationMs": null, "watched": false}))
                .into_response()
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

pub(crate) async fn stop_web_translation(
    State(state): State<AppState>,
    Json(request): Json<WebTranslationStopRequest>,
) -> Response {
    let Some(media) = media_for_nav_id(&state, &request.id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    cancel_streaming_translation_jobs(&media.id);
    StatusCode::NO_CONTENT.into_response()
}

pub(crate) async fn update_web_progress(
    State(state): State<AppState>,
    Json(update): Json<ProgressUpdate>,
) -> Response {
    let Some((dir, media_key)) = progress_target(&state, &update.id).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let updated_at = crate::clock::now_seconds();
    let existing = {
        let Ok(db) = state.db.lock() else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        crate::progress::index_get(&db, USER_ID, &media_key).unwrap_or_default()
    };
    // The shared save writes the sidecar record first (the durable home),
    // then the index row (@rules.harbinger.media_progress_portable). The
    // player heartbeat only upgrades progress: once watched, it stays
    // watched. Un-watching is an explicit action (/web/watch-action).
    let watched = update.watched || existing.watched;
    let progress = crate::progress::ItemProgress {
        position_ms: update.position_ms.max(0),
        duration_ms: update.duration_ms,
        watched,
        finished_at: watched.then(|| existing.finished_at.unwrap_or(updated_at)),
        updated_at,
        ..Default::default()
    };
    if crate::progress::save(&state, &dir, USER_ID, &media_key, &progress).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    StatusCode::NO_CONTENT.into_response()
}

pub(crate) async fn web_watch_action(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(update): Json<WebWatchActionUpdate>,
) -> Response {
    // Resolve the 7-char item id to its media kind. Video is an in-memory
    // lookup; audiobooks resolve through their catalog; otherwise the id is
    // an ebook.
    let mut audiobook_scope = false;
    // Sidecar-directory context for the shared progress writer: the video
    // branch carries its library root; the audiobook branch resolves the
    // item's sidecar directory immediately.
    let mut video_root: Option<PathBuf> = None;
    let mut audiobook_dir: Option<PathBuf> = None;
    let media_keys = if let Some(address) = video_media_address(&state, &update.id) {
        video_root = Some(address.root.clone());
        let media_key = address.relative.to_string_lossy().into_owned();
        if update.scope.as_deref() == Some("show") {
            let library_config = state
                .config
                .lock()
                .ok()
                .and_then(|config| config.libraries.get(address.library).cloned());
            if let Some(library_config) = library_config.filter(|library| library.kind == "tv") {
                let show_folder = address
                    .relative
                    .components()
                    .next()
                    .map(|component| PathBuf::from(component.as_os_str()));
                show_folder
                    .map(|show_folder| {
                        media_snapshot(&state)
                            .iter()
                            .filter(|item| media_in_library(item, &library_config))
                            .filter_map(|item| {
                                let relative =
                                    item.path.strip_prefix(&address.root).ok()?;
                                relative
                                    .starts_with(&show_folder)
                                    .then(|| relative.to_string_lossy().into_owned())
                            })
                            .collect::<Vec<_>>()
                    })
                    .filter(|keys| !keys.is_empty())
                    .unwrap_or_else(|| vec![media_key.clone()])
            } else {
                vec![media_key]
            }
        } else if update.scope.as_deref() == Some("season") {
            // Every episode of the season the addressed episode belongs to —
            // one request marks the whole season, never a per-episode storm.
            let library_config = state
                .config
                .lock()
                .ok()
                .and_then(|config| config.libraries.get(address.library).cloned());
            let show_folder = address
                .relative
                .components()
                .next()
                .map(|component| PathBuf::from(component.as_os_str()));
            let season = media_for_nav_id(&state, &update.id)
                .and_then(|media| tv_season_number(&address.root, &media.path));
            match (
                library_config.filter(|library| library.kind == "tv"),
                show_folder,
                season,
            ) {
                (Some(library_config), Some(show_folder), Some(season)) => {
                    let keys = media_snapshot(&state)
                        .iter()
                        .filter(|item| media_in_library(item, &library_config))
                        .filter(|item| {
                            item.path
                                .strip_prefix(&address.root)
                                .is_ok_and(|relative| relative.starts_with(&show_folder))
                                && tv_season_number(&address.root, &item.path) == Some(season)
                        })
                        .filter_map(|item| {
                            item.path
                                .strip_prefix(&address.root)
                                .ok()
                                .map(|relative| relative.to_string_lossy().into_owned())
                        })
                        .collect::<Vec<_>>();
                    if keys.is_empty() {
                        vec![media_key.clone()]
                    } else {
                        keys
                    }
                }
                _ => vec![media_key],
            }
        } else {
            vec![media_key]
        }
    } else if let Some((item, ..)) = audiobook_item_for_id(&state, &update.id).await {
        audiobook_scope = true;
        audiobook_dir = Some(crate::audiobookshelf::catalog::item_sidecar_dir(&state, 0, &item));
        vec![item.id]
    } else {
        let catalog = crate::books::catalog::Catalog::load_async(&state).await;
        let Some(book) = catalog.find_id(&update.id).cloned() else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let user_id = crate::books::progress::web_user_id(&state, &headers);
        // A card represents a work, and Continue Reading groups every edition
        // of that work. Apply read/unread/remove to all editions, otherwise a
        // second edition's progress row brings the card straight back after a
        // reload.
        let mut editions: Vec<&crate::books::catalog::Book> = catalog.editions_of(&book);
        if editions.is_empty() {
            editions.push(&book);
        }
        let result = match update.action.as_str() {
            // Marking a book unread is a full reset: the card returns to 0%
            // and the work leaves Continue Reading. Remove from Continue
            // Reading hides it without touching the saved position.
            "watched" => editions.iter().try_for_each(|edition| {
                crate::books::progress::set_finished(&state, edition, &user_id, true)
            }),
            "unwatched" => editions.iter().try_for_each(|edition| {
                crate::books::progress::set_finished(&state, edition, &user_id, false)
            }),
            "remove_from_continue" => editions.iter().try_for_each(|edition| {
                crate::books::progress::set_hidden_from_continue(&state, edition, &user_id, true)
            }),
            _ => return StatusCode::BAD_REQUEST.into_response(),
        };
        return match result {
            Ok(()) => StatusCode::NO_CONTENT.into_response(),
            Err(()) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        };
    };
    let updated_at = crate::clock::now_seconds();
    for media_key in &media_keys {
        let dir = if let Some(root) = &video_root {
            video_progress_dir(&state, &root.join(media_key), media_key)
        } else if let Some(dir) = &audiobook_dir {
            dir.clone()
        } else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let existing = {
            let Ok(db) = state.db.lock() else {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            };
            crate::progress::index_get(&db, USER_ID, media_key).unwrap_or_default()
        };
        // The shared save writes the sidecar record first (the durable home),
        // then the index row (@rules.harbinger.media_progress_portable), with
        // the same semantics the raw upserts had: marking resets the position,
        // the duration keeps its stored value, hiding keeps everything else.
        let progress = match (update.action.as_str(), audiobook_scope) {
            ("watched", _) => crate::progress::ItemProgress {
                watched: true,
                duration_ms: existing.duration_ms,
                finished_at: Some(existing.finished_at.unwrap_or(updated_at)),
                updated_at,
                ..Default::default()
            },
            // An audiobook marked unread returns to 0% and leaves Continue
            // Listening, matching the ABS client's reset-progress action.
            ("unwatched", true) => crate::progress::ItemProgress {
                hidden_from_continue: true,
                duration_ms: existing.duration_ms,
                updated_at,
                ..Default::default()
            },
            ("unwatched", false) => crate::progress::ItemProgress {
                duration_ms: existing.duration_ms,
                updated_at,
                ..Default::default()
            },
            ("remove_from_continue", _) => {
                let mut progress = existing;
                progress.hidden_from_continue = true;
                progress.updated_at = updated_at;
                progress
            }
            _ => return StatusCode::BAD_REQUEST.into_response(),
        };
        if crate::progress::save(&state, &dir, USER_ID, media_key, &progress).is_err() {
            warn!(action = %update.action, "Web watch action progress save failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    }
    info!(
        action = %update.action,
        scope = ?update.scope,
        id = %update.id,
        media_keys = ?media_keys,
        "Web watch action saved"
    );
    StatusCode::NO_CONTENT.into_response()
}

pub(crate) async fn set_audiobook_cover(
    State(state): State<AppState>,
    Query(query): Query<AudiobookCoverQuery>,
    body: axum::body::Bytes,
) -> Response {
    let Some(id) = query.id.as_deref().map(str::trim).filter(|value| !value.is_empty()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    if body.is_empty() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let Some(item) = cover_item_for_id(&state, id).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match item {
        CoverItem::Book(book) => {
            if crate::books::metadata::store_cover(&state, &book, &body).is_none() {
                return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
            }
            crate::books::catalog::invalidate_cache();
            crate::books::catalog::refresh_in_background(state.clone());
            StatusCode::NO_CONTENT.into_response()
        }
        CoverItem::Media(media) => save_video_cover(&state, &media, &body).await,
        CoverItem::Audiobook(item) => {
            let Some(extension) = crate::audiobookshelf::scanner::image_extension(&body) else {
                return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
            };
            let store = crate::audiobookshelf::catalog::item_sidecar_dir(&state, 0, &item);
            let Some(cover) = crate::audiobookshelf::catalog::write_cover_file(&store, &body, extension)
            else {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            };
            crate::audiobookshelf::catalog::store_cover_reference(&store, &cover);
            crate::audiobookshelf::catalog::invalidate_cache();
            crate::audiobookshelf::catalog::refresh_catalog_in_background(state.clone());
            info!(id = %item.id, "Audiobook cover image saved");
            StatusCode::NO_CONTENT.into_response()
        }
    }
}

/// The item a cover-flow request addresses. Every cover request carries the
/// item's id, never a library index and filesystem path
/// (@rules.harbinger.media_artwork_ids).
enum CoverItem {
    Book(crate::books::catalog::Book),
    Audiobook(crate::audiobookshelf::catalog::Item),
    Media(Media),
}

/// Resolve a cover-flow id to its item. Cards emit the same id they use for
/// navigation: the media nav/stable id, the book content id, or the
/// audiobook item id (full or 7-char short form).
async fn cover_item_for_id(state: &AppState, id: &str) -> Option<CoverItem> {
    let id = id.trim();
    if id.is_empty() {
        return None;
    }
    if let Some(media) = media_for_nav_id(state, id) {
        return Some(CoverItem::Media(media));
    }
    let catalog = crate::books::catalog::Catalog::load_async(state).await;
    if let Some(book) = catalog.find_id(id).cloned() {
        return Some(CoverItem::Book(book));
    }
    let catalog = crate::audiobookshelf::catalog::Catalog::load_async(state).await;
    catalog
        .libraries
        .iter()
        .find_map(|library| {
            library.items.iter().find_map(|item| {
                (item.id == id || crate::media_store::short_id(&item.id) == id)
                    .then(|| item.clone())
            })
        })
        .map(CoverItem::Audiobook)
}

#[derive(Deserialize)]
pub(crate) struct AudiobookCoverQuery {
    pub(crate) id: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct AudiobookCoverSelection {
    pub(crate) id: String,
    pub(crate) source: String,
    pub(crate) file: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct AudiobookCoverUrl {
    pub(crate) id: String,
    pub(crate) url: String,
}

#[derive(Deserialize)]
pub(crate) struct AudiobookCoverImageQuery {
    pub(crate) id: Option<String>,
    pub(crate) source: Option<String>,
    pub(crate) file: Option<String>,
}

pub(crate) async fn audiobook_cover_options(
    State(state): State<AppState>,
    Query(query): Query<AudiobookCoverQuery>,
) -> Response {
    let Some(id) = query.id.as_deref().map(str::trim).filter(|value| !value.is_empty()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(item) = cover_item_for_id(&state, id).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if let CoverItem::Book(book) = item {
        let sidecar = crate::books::metadata::sidecar_dir(&state, &book);
        let stored = crate::audiobookshelf::scanner::images_in_dir(&sidecar)
            .into_iter()
            .filter_map(|path| {
                let file = path.file_name()?.to_str()?.to_owned();
                let resolution = crate::audiobookshelf::scanner::image_file_resolution(&path);
                Some(cover_choice_json(
                    id,
                    "stored",
                    Some(&file),
                    format!("Stored: {file}"),
                    resolution,
                ))
            })
            .collect::<Vec<_>>();
        let folder = book
            .path
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."));
        let mut folder_images = crate::audiobookshelf::scanner::images_in_dir(folder)
            .into_iter()
            .filter_map(|path| {
                let file = path.file_name()?.to_str()?.to_owned();
                let resolution = crate::audiobookshelf::scanner::image_file_resolution(&path);
                Some(cover_choice_json(
                    id,
                    "folder",
                    Some(&file),
                    file.clone(),
                    resolution,
                ))
            })
            .collect::<Vec<_>>();
        folder_images.sort_by(|left, right| left["file"].as_str().cmp(&right["file"].as_str()));
        let embedded_book = book.clone();
        let embedded_bytes = tokio::task::spawn_blocking(move || {
            crate::books::reader::embedded_cover(&embedded_book)
        })
        .await
        .ok()
        .flatten();
        let embedded_resolution = embedded_bytes
            .as_deref()
            .and_then(crate::audiobookshelf::scanner::image_resolution);
        let embedded = embedded_bytes.is_some();
        return Json(serde_json::json!({
            "stored": stored,
            "folder": folder_images,
            "embedded": embedded,
            "embeddedUrl": embedded.then(|| audiobook_cover_image_url(id, "embedded", None)),
            "embeddedResolution": embedded_resolution.map(|(width, height)| format!("{width} × {height}"))
        }))
        .into_response();
    }
    // Video and photo covers are chosen by URL or upload; there are no stored
    // or embedded choices to list.
    let CoverItem::Audiobook(item) = item else {
        return Json(serde_json::json!({
            "stored": [],
            "embedded": false,
            "folder": []
        }))
        .into_response();
    };
    let sidecar = crate::audiobookshelf::catalog::item_sidecar_dir(&state, 0, &item);
    let folder = item
        .path
        .parent()
        .filter(|_| item.is_file)
        .unwrap_or(&item.path);
    let stored = crate::audiobookshelf::scanner::images_in_dir(&sidecar)
        .into_iter()
        .filter_map(|path| {
            let file = path.file_name()?.to_str()?.to_owned();
            let resolution = crate::audiobookshelf::scanner::image_file_resolution(&path);
            Some(cover_choice_json(
                id,
                "stored",
                Some(&file),
                format!("Stored: {file}"),
                resolution,
            ))
        })
        .collect::<Vec<_>>();
    let mut folder_images = crate::audiobookshelf::scanner::images_in_dir(folder)
        .into_iter()
        .filter(|path| {
            !item.is_file
                || path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .is_some_and(|stem| {
                        stem.eq_ignore_ascii_case("cover")
                            || stem.eq_ignore_ascii_case(
                                &crate::audiobookshelf::scanner::file_stem(&item.path),
                            )
                    })
        })
        .filter_map(|path| {
            let file = path.file_name()?.to_str()?.to_owned();
            let resolution = crate::audiobookshelf::scanner::image_file_resolution(&path);
            Some(cover_choice_json(
                id,
                "folder",
                Some(&file),
                file.clone(),
                resolution,
            ))
        })
        .collect::<Vec<_>>();
    folder_images.sort_by(|left, right| left["file"].as_str().cmp(&right["file"].as_str()));
    let embedded_path = item.audio_files.first().map(|file| file.path.clone());
    let embedded_bytes = tokio::task::spawn_blocking(move || {
        embedded_path.and_then(|path| {
            crate::audiobookshelf::scanner::embedded_cover(&path).map(|(bytes, _)| bytes)
        })
    })
    .await
    .ok()
    .flatten();
    let embedded_resolution = embedded_bytes
        .as_deref()
        .and_then(crate::audiobookshelf::scanner::image_resolution);
    let embedded = embedded_bytes.is_some();
    Json(serde_json::json!({
        "stored": stored,
        "folder": folder_images,
        "embedded": embedded,
        "embeddedUrl": embedded.then(|| audiobook_cover_image_url(id, "embedded", None)),
        "embeddedResolution": embedded_resolution.map(|(width, height)| format!("{width} × {height}"))
    }))
    .into_response()
}

/// The cover-choice image URL, addressed by the item id
/// (@rules.harbinger.media_artwork_ids).
fn audiobook_cover_image_url(id: &str, source: &str, file: Option<&str>) -> String {
    let mut url = format!(
        "/web/audiobook-cover/image?id={}&source={source}",
        url_encode(id)
    );
    if let Some(file) = file {
        url.push_str("&file=");
        url.push_str(&url_encode(file));
    }
    url
}

fn cover_choice_json(
    id: &str,
    source: &str,
    file: Option<&str>,
    label: String,
    resolution: Option<(usize, usize)>,
) -> serde_json::Value {
    let (width, height) = resolution
        .map(|(width, height)| (Some(width), Some(height)))
        .unwrap_or((None, None));
    serde_json::json!({
        "file": file,
        "label": label,
        "url": audiobook_cover_image_url(id, source, file),
        "width": width,
        "height": height,
        "resolution": resolution.map(|(width, height)| format!("{width} × {height}"))
    })
}

pub(crate) async fn audiobook_cover_image(
    State(state): State<AppState>,
    Query(query): Query<AudiobookCoverImageQuery>,
) -> Response {
    let Some(id) = query.id.as_deref().map(str::trim).filter(|value| !value.is_empty()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(item) = cover_item_for_id(&state, id).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    // Video and photo covers are set by upload or URL, never served as a
    // stored choice from this endpoint.
    match item {
        CoverItem::Media(_) => return StatusCode::NOT_FOUND.into_response(),
        CoverItem::Book(book) => {
            let source = query.source.as_deref().unwrap_or_default();
            let bytes = match source {
                "embedded" => {
                    let embedded_book = book.clone();
                    tokio::task::spawn_blocking(move || {
                        crate::books::reader::embedded_cover(&embedded_book)
                    })
                    .await
                    .ok()
                    .flatten()
                }
                "stored" => query.file.as_deref().and_then(|file| {
                    safe_cover_file(file).and_then(|file| {
                        std::fs::read(crate::books::metadata::sidecar_dir(&state, &book).join(file))
                            .ok()
                    })
                }),
                "folder" => query.file.as_deref().and_then(|file| {
                    safe_cover_file(file).and_then(|file| {
                        let directory = book
                            .path
                            .parent()
                            .unwrap_or_else(|| std::path::Path::new("."));
                        std::fs::read(directory.join(file)).ok()
                    })
                }),
                _ => None,
            };
            let Some(bytes) = bytes else {
                return StatusCode::NOT_FOUND.into_response();
            };
            let Some(extension) = crate::audiobookshelf::scanner::image_extension(&bytes) else {
                return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
            };
            let content_type = crate::audiobookshelf::catalog::image_content_type(
                std::path::Path::new(&format!("cover.{extension}")),
            );
            image_response(content_type, bytes, 60)
        }
        CoverItem::Audiobook(item) => {
            let source = query.source.as_deref().unwrap_or_default();
            let selected = match source {
                "embedded" => item
                    .audio_files
                    .first()
                    .and_then(|file| crate::audiobookshelf::scanner::embedded_cover(&file.path))
                    .map(|(bytes, extension)| {
                        (
                            bytes,
                            crate::audiobookshelf::catalog::image_content_type(
                                std::path::Path::new(&format!("cover.{extension}")),
                            ),
                        )
                    }),
                "stored" => query.file.as_deref().and_then(|file| {
                    safe_cover_file(file).and_then(|file| {
                        let path =
                            crate::audiobookshelf::catalog::item_sidecar_dir(&state, 0, &item)
                                .join(file);
                        std::fs::read(&path).ok().map(|bytes| {
                            (
                                bytes,
                                crate::audiobookshelf::catalog::image_content_type(&path),
                            )
                        })
                    })
                }),
                "folder" => query.file.as_deref().and_then(|file| {
                    safe_cover_file(file).and_then(|file| {
                        let directory = item
                            .path
                            .parent()
                            .filter(|_| item.is_file)
                            .unwrap_or(&item.path);
                        let path = directory.join(file);
                        std::fs::read(&path).ok().map(|bytes| {
                            (
                                bytes,
                                crate::audiobookshelf::catalog::image_content_type(&path),
                            )
                        })
                    })
                }),
                _ => None,
            };
            let Some((bytes, content_type)) = selected else {
                return StatusCode::NOT_FOUND.into_response();
            };
            (
                [
                    (header::CONTENT_TYPE, content_type),
                    (header::CACHE_CONTROL, "no-store"),
                ],
                bytes,
            )
                .into_response()
        }
    }
}

pub(crate) async fn select_audiobook_cover(
    State(state): State<AppState>,
    Json(selection): Json<AudiobookCoverSelection>,
) -> Response {
    let Some(item) = cover_item_for_id(&state, &selection.id).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match item {
        // Video and photo covers are set by upload or URL; there is no
        // stored choice to select for them.
        CoverItem::Media(_) => StatusCode::NOT_FOUND.into_response(),
        CoverItem::Book(book) => {
            let bytes = match selection.source.as_str() {
                "embedded" => {
                    let embedded_book = book.clone();
                    tokio::task::spawn_blocking(move || {
                        crate::books::reader::embedded_cover(&embedded_book)
                    })
                    .await
                    .ok()
                    .flatten()
                }
                "stored" => selection.file.as_deref().and_then(|file| {
                    safe_cover_file(file).and_then(|file| {
                        std::fs::read(crate::books::metadata::sidecar_dir(&state, &book).join(file))
                            .ok()
                    })
                }),
                "folder" => selection.file.as_deref().and_then(|file| {
                    safe_cover_file(file).and_then(|file| {
                        let directory = book
                            .path
                            .parent()
                            .unwrap_or_else(|| std::path::Path::new("."));
                        std::fs::read(directory.join(file)).ok()
                    })
                }),
                _ => None,
            };
            let Some(bytes) = bytes else {
                return StatusCode::BAD_REQUEST.into_response();
            };
            if crate::books::metadata::store_cover(&state, &book, &bytes).is_none() {
                return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
            }
            crate::books::catalog::invalidate_cache();
            crate::books::catalog::refresh_in_background(state.clone());
            StatusCode::NO_CONTENT.into_response()
        }
        CoverItem::Audiobook(item) => {
            let bytes = match selection.source.as_str() {
                "embedded" => item
                    .audio_files
                    .first()
                    .and_then(|file| crate::audiobookshelf::scanner::embedded_cover(&file.path))
                    .map(|(bytes, _)| bytes),
                "stored" => selection.file.as_deref().and_then(|file| {
                    safe_cover_file(file).and_then(|file| {
                        let path =
                            crate::audiobookshelf::catalog::item_sidecar_dir(&state, 0, &item)
                                .join(file);
                        std::fs::read(&path).ok()
                    })
                }),
                "folder" => selection.file.as_deref().and_then(|file| {
                    safe_cover_file(file).and_then(|file| {
                        let directory = item
                            .path
                            .parent()
                            .filter(|_| item.is_file)
                            .unwrap_or(&item.path);
                        std::fs::read(directory.join(file)).ok()
                    })
                }),
                _ => None,
            };
            let Some(bytes) = bytes else {
                return StatusCode::BAD_REQUEST.into_response();
            };
            let Some(extension) = crate::audiobookshelf::scanner::image_extension(&bytes) else {
                return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
            };
            let store = crate::audiobookshelf::catalog::item_sidecar_dir(&state, 0, &item);
            let Some(cover) = crate::audiobookshelf::catalog::write_cover_file(&store, &bytes, extension)
            else {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            };
            crate::audiobookshelf::catalog::store_cover_reference(&store, &cover);
            crate::audiobookshelf::catalog::invalidate_cache();
            StatusCode::NO_CONTENT.into_response()
        }
    }
}

pub(crate) async fn set_audiobook_cover_url(
    State(state): State<AppState>,
    Json(request): Json<AudiobookCoverUrl>,
) -> Response {
    let Some(item) = cover_item_for_id(&state, &request.id).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match item {
        CoverItem::Book(book) => {
            let bytes = match download_cover_image(&request.url).await {
                Ok(bytes) => bytes,
                Err(response) => return response,
            };
            if crate::books::metadata::store_cover(&state, &book, &bytes).is_none() {
                return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
            }
            crate::books::catalog::invalidate_cache();
            crate::books::catalog::refresh_in_background(state.clone());
            StatusCode::NO_CONTENT.into_response()
        }
        CoverItem::Media(media) => {
            let bytes = match download_cover_image(&request.url).await {
                Ok(bytes) => bytes,
                Err(response) => return response,
            };
            save_video_cover(&state, &media, &bytes).await
        }
        CoverItem::Audiobook(item) => {
            let bytes = match download_cover_image(&request.url).await {
                Ok(bytes) => bytes,
                Err(response) => return response,
            };
            let Some(extension) = crate::audiobookshelf::scanner::image_extension(&bytes) else {
                return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
            };
            let store = crate::audiobookshelf::catalog::item_sidecar_dir(&state, 0, &item);
            let Some(cover) = crate::audiobookshelf::catalog::write_cover_file(&store, &bytes, extension)
            else {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            };
            crate::audiobookshelf::catalog::store_cover_reference(&store, &cover);
            crate::audiobookshelf::catalog::invalidate_cache();
            StatusCode::NO_CONTENT.into_response()
        }
    }
}

fn safe_cover_file(name: &str) -> Option<&str> {
    let path = std::path::Path::new(name);
    (path.components().count() == 1 && !name.starts_with('.')).then_some(name)
}

async fn download_cover_image(url: &str) -> Result<Vec<u8>, Response> {
    let parsed = match reqwest::Url::parse(url.trim()) {
        Ok(url) if matches!(url.scheme(), "http" | "https") => url,
        _ => return Err(StatusCode::BAD_REQUEST.into_response()),
    };
    let client = match crate::http::client_builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent(format!("harbinger/{}", env!("CARGO_PKG_VERSION")))
        .build()
    {
        Ok(client) => client,
        Err(_) => return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response()),
    };
    let response = match client.get(parsed).send().await {
        Ok(response) if response.status().is_success() => response,
        _ => {
            return Err((
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({ "error": "Could not download that cover image." })),
            )
                .into_response())
        }
    };
    match response.bytes().await {
        Ok(bytes) if !bytes.is_empty() && bytes.len() <= 10 * 1024 * 1024 => Ok(bytes.to_vec()),
        _ => Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "The cover image is empty or too large." })),
        )
            .into_response()),
    }
}

fn video_cover_directory(
    state: &AppState,
    library_index: usize,
    library: &ConfigLibrary,
    media: &Media,
) -> Option<PathBuf> {
    let root = library
        .folders
        .iter()
        .find(|root| media.path.starts_with(root))?;
    let group_path = metadata_group_path(root, &media.path, &library.kind);
    let config_mode = state
        .config
        .lock()
        .ok()
        .is_some_and(|config| config.metadata_storage == "config");
    if config_mode {
        let media_index = media_snapshot(state);
        // Match the TMDB artwork writer's group representative (earliest path)
        // so the user-cover marker lands in the same config object directory.
        let representative = media_index
            .iter()
            .filter(|candidate| {
                media_in_library(candidate, library)
                    && metadata_group_path(root, &candidate.path, &library.kind) == group_path
            })
            .min_by(|left, right| left.path.cmp(&right.path))
            .unwrap_or(media);
        let key = group_object_key(
            library_index + 1,
            &library.kind,
            root,
            &group_path,
            representative,
        );
        return Some(config_object_dir(state, &key));
    }
    let group_directory = if group_path.is_file() {
        group_path.parent()?.to_path_buf()
    } else {
        group_path
    };
    if library.kind == "other" {
        return Some(group_directory.join(".hbgr").join(&media.id));
    }
    Some(group_directory.join(".hbgr"))
}

async fn normalize_video_cover_jpeg(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(bytes.to_vec());
    }
    let ffmpeg = std::env::var("HARBINGER_FFMPEG").unwrap_or_else(|_| "ffmpeg".to_owned());
    let mut child = tokio::process::Command::new(ffmpeg)
        .arg("-nostdin")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-threads")
        .arg("1")
        .arg("-i")
        .arg("pipe:0")
        .arg("-frames:v")
        .arg("1")
        .arg("-f")
        .arg("image2")
        .arg("-c:v")
        .arg("mjpeg")
        .arg("-q:v")
        .arg("2")
        .arg("pipe:1")
        .stdin(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .ok()?;
    {
        use tokio::io::AsyncWriteExt;
        let mut stdin = child.stdin.take()?;
        if stdin.write_all(bytes).await.is_err() {
            return None;
        }
    }
    let output = child.wait_with_output().await.ok()?;
    if !output.status.success() || output.stdout.is_empty() {
        return None;
    }
    Some(output.stdout)
}

/// Save an uploaded/downloaded cover for a video, photo, or other media item.
/// The item is addressed by its own id (resolved before this call), never by
/// library index and filesystem path (@rules.harbinger.media_artwork_ids).
async fn save_video_cover(state: &AppState, media: &Media, bytes: &[u8]) -> Response {
    if crate::audiobookshelf::scanner::image_extension(bytes).is_none() {
        return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
    }
    let Some((library_key, library)) = media_library(state, media) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if crate::harbinger::is_audiobook_library(&library.kind) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(jpeg) = normalize_video_cover_jpeg(bytes).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Some(directory) = video_cover_directory(state, library_key - 1, &library, media) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if tokio::fs::create_dir_all(&directory).await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let target = directory.join("cover.jpg");
    let temporary = directory.join(format!("cover.{}.tmp", std::process::id()));
    if tokio::fs::write(&temporary, &jpeg).await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if tokio::fs::rename(&temporary, &target).await.is_err() {
        let _ = tokio::fs::remove_file(&temporary).await;
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    // The uploaded cover replaces whatever was there: the small AVIF beside
    // it must not keep the old image
    // (@rules.harbinger.grid_artwork_small_avif).
    crate::harbinger::cover_thumb::refresh_cover_thumb(target.clone());
    if tokio::fs::write(user_cover_marker(&directory), b"")
        .await
        .is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    info!(
        id = %media.id,
        library = library_key,
        "Video cover image saved"
    );
    StatusCode::NO_CONTENT.into_response()
}

pub(crate) async fn web_subtitle_selection(
    State(state): State<AppState>,
    Query(query): Query<WebSubtitleSelectionQuery>,
) -> Response {
    let Some(media) = media_for_nav_id(&state, &query.id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let subtitles = subtitle_tracks(&state, &media).await;
    let stream_id = selected_web_subtitle_stream_id(&state, &media, &subtitles);
    Json(serde_json::json!({ "streamId": stream_id })).into_response()
}

pub(crate) async fn web_subtitle_selection_socket(
    State(state): State<AppState>,
    Query(query): Query<WebSubtitleSelectionQuery>,
    upgrade: WebSocketUpgrade,
) -> Response {
    let Some(media) = media_for_nav_id(&state, &query.id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let part_id = plex_part_id(&media);
    let mut updates = web_subtitle_selection_broadcast().subscribe();
    let subtitles = subtitle_tracks(&state, &media).await;
    let stream_id = selected_web_subtitle_stream_id(&state, &media, &subtitles);
    upgrade
        .on_upgrade(move |mut socket| async move {
            let snapshot = serde_json::json!({ "streamId": stream_id });
            if socket
                .send(Message::Text(snapshot.to_string().into()))
                .await
                .is_err()
            {
                return;
            }
            let mut heartbeat = tokio::time::interval_at(
                tokio::time::Instant::now() + Duration::from_secs(30),
                Duration::from_secs(30),
            );
            loop {
                tokio::select! {
                    message = socket.recv() => match message {
                        Some(Ok(Message::Ping(payload))) => {
                            if socket.send(Message::Pong(payload)).await.is_err() {
                                break;
                            }
                        }
                        Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                        Some(Ok(Message::Text(_) | Message::Binary(_) | Message::Pong(_))) => {}
                    },
                    update = updates.recv() => match update {
                        Ok((updated_part_id, stream_id)) if updated_part_id == part_id => {
                            let event = serde_json::json!({ "streamId": stream_id });
                            if socket.send(Message::Text(event.to_string().into())).await.is_err() {
                                break;
                            }
                        }
                        Ok(_) => {}
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                            let stream_id =
                                selected_web_subtitle_stream_id(&state, &media, &subtitles);
                            let snapshot = serde_json::json!({ "streamId": stream_id });
                            if socket.send(Message::Text(snapshot.to_string().into())).await.is_err() {
                                break;
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    },
                    _ = heartbeat.tick() => {
                        if socket.send(Message::Ping(vec![b'?'].into())).await.is_err() {
                            break;
                        }
                    }
                }
            }
        })
        .into_response()
}

pub(crate) async fn update_web_audio_selection(
    State(state): State<AppState>,
    Json(update): Json<WebAudioSelectionUpdate>,
) -> Response {
    let Some(media) = media_for_nav_id(&state, &update.id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if update.stream_id != 0
        && !web_audio_tracks(&state, &media)
            .await
            .iter()
            .any(|track| track.stream_id == update.stream_id)
    {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let current = stored_plex_stream_selection(&state, &media).unwrap_or_default();
    save_plex_stream_selection(
        &state,
        &media,
        PlexStreamSelection {
            audio_stream_id: (update.stream_id != 0).then_some(update.stream_id),
            ..current
        },
    );
    StatusCode::NO_CONTENT.into_response()
}

pub(crate) async fn update_web_subtitle_selection(
    State(state): State<AppState>,
    Json(update): Json<WebSubtitleSelectionUpdate>,
) -> Response {
    let Some(media) = media_for_nav_id(&state, &update.id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let external = external_subtitle_files(&media.path).await;
    let info = ensure_media_info(&state, &media)
        .await
        .unwrap_or_else(|| serde_json::json!({"media": {"track": []}}));
    if update.stream_id != 0 {
        let is_external = external
            .iter()
            .any(|path| plex_external_subtitle_id(&media, path) == update.stream_id);
        let is_translated = state.config.lock().ok().is_some_and(|config| {
            update.stream_id
                == plex_translated_subtitle_id(
                    &media,
                    &config.subtitle_language_primary,
                    &config.subtitle_language_secondary,
                )
        });
        let is_embedded = technical_tracks(&info).iter().any(|track| {
            technical_text(track, "@type") == Some("Text")
                && technical_track_id(track).saturating_add(1) == update.stream_id
        });
        let is_downloaded = state.db.lock().ok().is_some_and(|db| {
            crate::harbinger::subtitle_provider::downloaded_subtitle_for_stream(
                &db,
                update.stream_id,
            )
            .is_some_and(|stored| stored.media_id == media.id)
        });
        if !is_external && !is_embedded && !is_translated && !is_downloaded {
            return StatusCode::BAD_REQUEST.into_response();
        }
    }
    let selection = stored_plex_stream_selection(&state, &media).unwrap_or_default();
    save_plex_stream_selection(
        &state,
        &media,
        PlexStreamSelection {
            subtitle_stream_id: Some(update.stream_id),
            ..selection
        },
    );
    // Selecting another subtitle or off deletes the item's downloaded searched
    // subtitles (@rules.subtitles.delete_on_switch).
    crate::harbinger::subtitle_provider::apply_delete_on_switch(
        &state,
        &media,
        Some(update.stream_id),
    );
    let _ = web_subtitle_selection_broadcast().send((plex_part_id(&media), update.stream_id));
    StatusCode::NO_CONTENT.into_response()
}

pub(crate) async fn web_media_for_relative(
    state: &AppState,
    root: &std::path::Path,
    relative: &std::path::Path,
) -> Option<Media> {
    let path = web_path(state, root, relative).await.ok()?;
    if !path.is_file() {
        return None;
    }
    let media_index = media_snapshot(state);
    for media in media_index.iter() {
        if tokio::fs::canonicalize(&media.path)
            .await
            .is_ok_and(|candidate| candidate == path)
        {
            return Some(media.clone());
        }
    }
    None
}

pub(crate) async fn start_plex_auth(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let client = match crate::http::client_builder()
        .timeout(Duration::from_secs(10))
        .build()
    {
        Ok(client) => client,
        Err(_) => return settings_error("Could not initialize Plex authentication"),
    };
    let configured_server_name = server_name(&state);
    let auth_product = plex_auth_product(&state);
    let auth_client_identifier = plex_auth_client_identifier(&state);
    let Ok((signing_key, kid)) = plex_device_key(&state) else {
        return settings_error("Could not initialize Plex device authentication");
    };
    let response = match client
        .post(crate::net::endpoint("https://clients.plex.tv/api/v2/pins").as_str())
        .json(&serde_json::json!({
            "jwk": plex_device_jwk(&signing_key, &kid),
            "strong": true
        }))
        .header("Accept", "application/json")
        .header("X-Plex-Product", &auth_product)
        .header("X-Plex-Client-Identifier", &auth_client_identifier)
        .send()
        .await
    {
        Ok(response) => match response.error_for_status() {
            Ok(response) => response,
            Err(error) => {
                warn!(%error, "Plex PIN request was rejected");
                return settings_error("Plex.tv could not start sign-in");
            }
        },
        Err(error) => {
            warn!(%error, "Plex PIN request failed");
            return settings_error("Plex.tv could not be reached");
        }
    };
    let Ok(pin) = response.json::<PlexPinResponse>().await else {
        return settings_error("Plex.tv returned an invalid authentication response");
    };
    info!(client_identifier = %auth_client_identifier, product = "harbinger", server_name = %configured_server_name, "Created Plex sign-in PIN");
    let Ok(connection) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let created_at = crate::clock::now_millis();
    if connection
        .execute(
            "DELETE FROM plex_auth WHERE created_at < ?1",
            [created_at.saturating_sub(30 * 60 * 1000)],
        )
        .is_err()
        || connection
            .execute(
                "INSERT OR REPLACE INTO plex_auth (id, code, created_at) VALUES (?1, ?2, ?3)",
                (pin.id, &pin.code, created_at),
            )
            .is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    // The fallback names the server's real Plex port, so a client that
    // reaches the PIN endpoint without a Host header still gets a callback
    // URL on the port the Plex listener actually bound.
    let fallback_host = state
        .config
        .lock()
        .ok()
        .and_then(|config| config.bind.parse::<SocketAddr>().ok())
        .map_or_else(
            || "127.0.0.1:32400".to_owned(),
            |address| format!("127.0.0.1:{}", address.port()),
        );
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .unwrap_or(&fallback_host);
    let proto = headers
        .get("x-forwarded-proto")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("http");
    let callback = format!("{proto}://{host}/settings/plex/callback?pin_id={}", pin.id);
    let link = plex_auth_url(
        &auth_client_identifier,
        &pin.code,
        &configured_server_name,
        &callback,
    );
    let mut response = Redirect::to(&link).into_response();
    refresh_web_session_cookie(&headers, &mut response);
    response
}

pub(crate) async fn disconnect_plex(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    let credentials = state.db.lock().ok().and_then(|connection| {
        connection
            .query_row(
                "SELECT plex_account_token FROM server_identity WHERE id = 1",
                [],
                |row| row.get::<_, Option<String>>(0),
            )
            .ok()
            .flatten()
            .map(|token| (token, state.machine_identifier.to_string()))
    });
    let Some((token, machine_identifier)) = credentials else {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "harbinger is not connected to Plex.tv",
        );
    };
    let client = crate::http::client();
    let devices = match client
        .get(crate::net::endpoint("https://plex.tv/devices.xml").as_str())
        .header("Accept", "application/xml")
        .header("X-Plex-Product", "harbinger")
        .header("X-Plex-Client-Identifier", &machine_identifier)
        .header("X-Plex-Token", &token)
        .send()
        .await
    {
        Ok(response) => match response.error_for_status() {
            Ok(response) => response.text().await.ok(),
            Err(_) => None,
        },
        Err(_) => None,
    };
    if let Some(body) = devices {
        if let Some(device_id) = find_plex_device_id(&body, &machine_identifier) {
            let result = client
                .delete(
                    crate::net::endpoint(&format!("https://plex.tv/devices/{device_id}.xml"))
                        .as_str(),
                )
                .header("Accept", "application/xml")
                .header("X-Plex-Product", "harbinger")
                .header("X-Plex-Client-Identifier", &machine_identifier)
                .header("X-Plex-Token", &token)
                .send()
                .await;
            if !matches!(
                result.and_then(|response| response.error_for_status()),
                Ok(_)
            ) {
                return settings_action_error(
                    &headers,
                    StatusCode::BAD_REQUEST,
                    "Plex.tv refused to revoke harbinger",
                );
            }
        }
    }
    let Ok(connection) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if connection
        .execute(
            "UPDATE server_identity SET plex_account_token = NULL, claimed = 0, plex_last_error = NULL, plex_owner_name = NULL WHERE id = 1",
            [],
        )
        .is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    settings_action_response(
        &headers,
        "/settings?metadata_status=Disconnected%20and%20revoked%20from%20Plex.tv",
    )
}

#[derive(serde::Deserialize)]
pub(crate) struct PlexClaimForm {
    #[serde(default)]
    claim_code: String,
}

/// Claim this server with a claim code the operator pasted from plex.tv/claim.
/// The code is redeemed through the same shared helper a client-supplied
/// `/myplex/claim` code uses: redeeming the account-bound code is what
/// associates the server with the account on plex.tv (a self-issued code
/// exchanges successfully but leaves the server unclaimed — measured).
pub(crate) async fn claim_plex_with_code(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<PlexClaimForm>,
) -> Response {
    let claim_code = form.claim_code.trim();
    if claim_code.is_empty() {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "Enter the claim code from plex.tv/claim.",
        );
    }
    let client = match crate::http::client_builder()
        .timeout(Duration::from_secs(10))
        .build()
    {
        Ok(client) => client,
        Err(_) => {
            return settings_action_error(
                &headers,
                StatusCode::BAD_REQUEST,
                "Could not initialize Plex server claim",
            )
        }
    };
    let (server_token, claimed, claim_error) =
        match redeem_plex_claim_code(&state, &client, claim_code).await {
            Ok(result) => result,
            Err(error) => {
                warn!(error = %error, "Plex rejected the pasted claim code");
                return settings_action_error(
                    &headers,
                    StatusCode::BAD_REQUEST,
                    &format!("Plex rejected the claim code: {error}"),
                );
            }
        };
    let Ok(connection) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if connection
        .execute(
            "UPDATE server_identity SET plex_account_token = ?1, claimed = ?2, plex_last_error = ?3 WHERE id = 1",
            (&server_token, claimed, claim_error.as_deref()),
        )
        .is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    drop(connection);
    if claimed {
        let presence_state = state.clone();
        tokio::spawn(async move {
            let client = crate::http::client();
            run_plex_presence(&client, &presence_state, &server_token).await;
        });
    }
    settings_action_response(&headers, "/settings")
}

pub(crate) async fn save_translation_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<TranslationSettingsForm>,
) -> Response {
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let audio_language_primary = form
        .audio_language_primary
        .unwrap_or_else(|| config.audio_language_primary.clone())
        .trim()
        .to_ascii_lowercase();
    let audio_language_secondary = form
        .audio_language_secondary
        .unwrap_or_else(|| config.audio_language_secondary.clone().unwrap_or_default())
        .trim()
        .to_ascii_lowercase();
    let audio_language_secondary = (!audio_language_secondary.is_empty()
        && audio_language_secondary != "none")
        .then_some(audio_language_secondary);
    let subtitle_primary = form.language_primary.trim().to_ascii_lowercase();
    let subtitle_secondary = form.language_secondary.trim().to_ascii_lowercase();
    let supported = |language: &str| isolang::Language::from_639_1(language).is_some();
    let bilingual_enabled = subtitle_primary != "off" && form.bilingual_enabled;
    if !supported(&audio_language_primary)
        || audio_language_secondary
            .as_deref()
            .is_some_and(|language| !supported(language))
        || audio_language_secondary.as_deref() == Some(audio_language_primary.as_str())
        || (subtitle_primary != "off" && !supported(&subtitle_primary))
        || !supported(&subtitle_secondary)
        || (subtitle_primary != "off" && subtitle_primary == subtitle_secondary)
    {
        return (
            StatusCode::BAD_REQUEST,
            "Choose distinct supported languages for voice and subtitles",
        )
            .into_response();
    }
    config.audio_language_primary = audio_language_primary.clone();
    config.audio_language_secondary = audio_language_secondary;
    config.subtitle_language_primary = subtitle_primary.clone();
    config.subtitle_language_secondary = subtitle_secondary;
    config.bilingual_subtitles_enabled = bilingual_enabled;
    config
        .plex_account_preferences
        .insert("defaultAudioLanguage".to_owned(), audio_language_primary);
    config.plex_account_preferences.insert(
        "defaultSubtitleLanguage".to_owned(),
        subtitle_primary.clone(),
    );
    config
        .plex_account_preferences
        .insert("autoSelectAudio".to_owned(), "1".to_owned());
    config.plex_account_preferences.insert(
        "subtitleMode".to_owned(),
        if subtitle_primary == "off" { "0" } else { "2" }.to_owned(),
    );
    if save_config(&state.config_path, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    store_config_settings(&state, &config);
    if !config.bilingual_subtitles_enabled {
        cancel_all_translation_jobs();
    }
    settings_action_response(&headers, "/settings#language-settings")
}

pub(crate) async fn save_skip_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<SkipSettingsForm>,
) -> Response {
    let (Some(skip_intro_mode), Some(skip_credits_mode)) = (
        parse_skip_mode(&form.skip_intro_mode),
        parse_skip_mode(&form.skip_credits_mode),
    ) else {
        return (
            StatusCode::BAD_REQUEST,
            "Choose Automatic, Manual, or Off for both skip settings",
        )
            .into_response();
    };
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    config.skip_intro_mode = skip_intro_mode;
    config.skip_credits_mode = skip_credits_mode;
    config.marker_detection_enabled = !form.marker_detection_disabled;
    if save_config(&state.config_path, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    settings_action_response(&headers, "/settings#skip-settings")
}

/// Subtitle search & download settings (@rules.subtitles.search_settings_persistence).
pub(crate) async fn save_subtitle_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<SubtitleSettingsForm>,
) -> Response {
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    // Blank keeps the saved key, like the TMDB token field.
    if let Some(key) = form.subtitle_provider_api_key {
        let key = key.trim().to_owned();
        config.subtitle_provider_api_key = (!key.is_empty()).then_some(key);
    }
    config.subtitle_automatic_download = form.subtitle_automatic_download;
    if let Some(score) = form.subtitle_minimum_score.as_deref() {
        config.subtitle_minimum_score =
            score.trim().parse().unwrap_or(config.subtitle_minimum_score);
    }
    config.subtitle_minimum_score = config.subtitle_minimum_score.clamp(0, 100);
    if save_config(&state.config_path, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    store_config_settings(&state, &config);
    settings_action_response(&headers, "/settings#subtitle-search")
}

pub(crate) async fn settings_page() -> Response {
    // Settings renders client-side from /api/web/settings; the SPA shell
    // is all this route serves now (the legacy HTML settings builder was
    // retired in Phase 4).
    spa_shell_response()
}


pub(crate) async fn update_preferences(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<PreferencesForm>,
) -> Response {
    let requested_token = form
        .tmdb_bearer_token
        .as_deref()
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(str::to_owned);
    if let Some(token) = requested_token.as_deref() {
        let Ok(response) = crate::http::client()
            .get(endpoint("https://api.themoviedb.org/3/configuration").as_str())
            .bearer_auth(token)
            .send()
            .await
        else {
            return settings_action_error(
                &headers,
                StatusCode::BAD_REQUEST,
                "TMDB could not be reached; token was not saved",
            );
        };
        if !response.status().is_success() {
            return settings_action_error(
                &headers,
                StatusCode::BAD_REQUEST,
                "TMDB rejected this bearer token; token was not saved",
            );
        }
    }
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let token = requested_token.or_else(|| config.tmdb_bearer_token.clone());
    let previous_storage = config.metadata_storage.clone();
    let requested_storage = match form.metadata_storage.as_deref() {
        Some("media") => Some("media"),
        Some("config") => Some("config"),
        _ => None,
    };
    if let Some(storage) = requested_storage {
        config.metadata_storage = storage.to_owned();
    }
    config.tmdb_bearer_token = token;
    let new_storage = config.metadata_storage.clone();
    let token_saved = config.tmdb_bearer_token.is_some();
    if save_config(&state.config_path, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    drop(config);
    let copied = if previous_storage != new_storage && form.copy_existing == Some(true) {
        match copy_metadata_storage(&state, &previous_storage, &new_storage) {
            Ok(count) => Some(count),
            Err(error) => {
                warn!(%error, "metadata storage copy failed");
                return settings_action_error(
                    &headers,
                    StatusCode::CONFLICT,
                    "Storage changed, but some existing metadata could not be copied",
                );
            }
        }
    } else {
        None
    };
    crate::plex::api::invalidate_all_section_metadata(&state);
    let location = match copied {
        Some(count) => format!("/settings?metadata_status=Copied%20{count}%20metadata%20items"),
        None if new_storage != previous_storage => {
            "/settings?metadata_status=Storage%20location%20changed".to_owned()
        }
        None if token_saved => "/settings?metadata_status=TMDB%20token%20accepted".to_owned(),
        _ => "/settings?metadata_status=TMDB%20token%20cleared".to_owned(),
    };
    settings_action_response(&headers, &location)
}

pub(crate) async fn update_server_name(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<ServerNameForm>,
) -> Response {
    let name = form.server_name.trim();
    if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "Server name must be 1–64 characters and contain no control characters",
        );
    }
    let Ok(connection) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if connection
        .execute(
            "UPDATE server_identity SET server_name = ?1 WHERE id = 1",
            [name],
        )
        .is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if let Ok(mut current_name) = state.server_name.write() {
        *current_name = name.to_owned();
    }
    settings_action_response(&headers, "/settings?server_name_saved=true")
}

#[derive(Deserialize)]
pub(crate) struct BookMatchQuery {
    pub(crate) library: Option<usize>,
    pub(crate) folder: Option<usize>,
    pub(crate) item_id: Option<String>,
    pub(crate) path: Option<String>,
    pub(crate) query: Option<String>,
    pub(crate) author: Option<String>,
    pub(crate) provider: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct BookMatchSelection {
    pub(crate) library: Option<usize>,
    pub(crate) folder: Option<usize>,
    pub(crate) item_id: Option<String>,
    pub(crate) path: Option<String>,
    pub(crate) provider: Option<String>,
    pub(crate) id: Option<String>,
    #[serde(default)]
    pub(crate) keep_cover: bool,
}

async fn audiobook_item_for_match(
    state: &AppState,
    library_index: usize,
    folder: Option<usize>,
    relative: &std::path::Path,
) -> Option<crate::audiobookshelf::catalog::Item> {
    let root = selected_library_folder_root(state, Some(library_index), folder);
    let requested = web_path(state, &root, relative).await.ok()?;
    crate::audiobookshelf::catalog::Catalog::load_async(state)
        .await
        .find_item_path(library_index, relative, &root, &requested)
        .cloned()
}

pub(crate) fn manual_search_author(value: Option<&str>) -> String {
    value
        .map(str::trim)
        .filter(|author| !author.is_empty())
        .map(str::to_owned)
        .unwrap_or_default()
}

fn book_match_client() -> Option<reqwest::Client> {
    crate::http::client_builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent(format!("harbinger/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .ok()
}

pub(crate) async fn book_match_search(
    State(state): State<AppState>,
    Query(query): Query<BookMatchQuery>,
) -> Response {
    let catalog = crate::books::catalog::Catalog::load_async(&state).await;
    let item_id = query
        .item_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty());
    let resolved =
        crate::books::api::resolve_book(&catalog, item_id, query.library, query.path.as_deref());
    // The item id is the address of a match request (@rules.harbinger.
    // media_artwork_ids): an audiobook id — nav id or full stable id —
    // resolves on its own, so the detail page, which carries the id alone,
    // can search without a library index or a path.
    if resolved.is_none() {
        if let Some(id) = item_id {
            if let Some((item, ..)) = audiobook_item_for_id(&state, id).await {
                return audiobook_match_search_response(&item, &query).await;
            }
        }
    }
    let Some(library_index) = resolved
        .as_ref()
        .map(|book| book.library_index)
        .or(query.library)
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let library_kind = state.config.lock().ok().and_then(|config| {
        config
            .libraries
            .get(library_index)
            .map(|library| library.kind.clone())
    });
    if library_kind
        .as_deref()
        .is_some_and(crate::harbinger::is_book_library)
    {
        let Some(book) = resolved else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let title = query
            .query
            .as_deref()
            .map(str::trim)
            .filter(|title| !title.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| book.title.clone());
        let author = manual_search_author(query.author.as_deref());
        let Some(client) = book_match_client() else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let mut provider = query
            .provider
            .as_deref()
            .and_then(crate::audiobookshelf::providers::Provider::from_key)
            .unwrap_or(crate::audiobookshelf::providers::Provider::GoogleBooks);
        let mut results =
            crate::audiobookshelf::providers::search(provider, &client, &title, &author).await;
        let mut warning = None;
        if results.is_empty() && provider == crate::audiobookshelf::providers::Provider::GoogleBooks
        {
            let fallback = crate::audiobookshelf::providers::search(
                crate::audiobookshelf::providers::Provider::OpenLibrary,
                &client,
                &title,
                &author,
            )
            .await;
            if fallback.is_empty() {
                warning = Some(
                    "Google Books returned no results. It may be rate-limited; try Open Library or another provider.",
                );
            } else {
                provider = crate::audiobookshelf::providers::Provider::OpenLibrary;
                results = fallback;
                warning =
                    Some("Google Books returned no results; showing Open Library results instead.");
            }
        }
        info!(
            provider = provider.key(),
            title = %title,
            author = %author,
            result_count = results.len(),
            "Ebook match search finished"
        );
        return Json(serde_json::json!({
            "results": crate::audiobookshelf::providers::match_results_json(&results),
            "provider": provider.key(),
            "warning": warning
        }))
        .into_response();
    }
    // Legacy fallback: the audiobook addressed by library/folder/path. The id
    // resolution above is the primary address; the path stays readable so
    // pre-id callers keep working.
    let Some(relative) = query.path.as_deref().and_then(clean_relative_path) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(item) = audiobook_item_for_match(&state, library_index, query.folder, &relative).await
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    audiobook_match_search_response(&item, &query).await
}

/// The audiobook side of the match search: title/author overrides and the
/// provider search. Shared by the id-based and the legacy path-based
/// resolution so both addresses behave identically.
async fn audiobook_match_search_response(
    item: &crate::audiobookshelf::catalog::Item,
    query: &BookMatchQuery,
) -> Response {
    let title = query
        .query
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .unwrap_or(item.title.as_str())
        .to_owned();
    let stored_author = item.metadata.authors.join(", ");
    let mut author = query
        .author
        .as_deref()
        .map(str::trim)
        .filter(|author| !author.is_empty() && !author.eq_ignore_ascii_case("unknown"))
        .map(str::to_owned)
        .unwrap_or_else(|| stored_author.clone());
    if title != item.title
        && !stored_author.is_empty()
        && (author == stored_author || author.eq_ignore_ascii_case("unknown"))
    {
        author.clear();
    }
    let Some(client) = book_match_client() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let provider = query
        .provider
        .as_deref()
        .and_then(crate::audiobookshelf::providers::Provider::from_key)
        .unwrap_or(crate::audiobookshelf::providers::Provider::Audible);
    let results =
        crate::audiobookshelf::providers::search(provider, &client, &title, &author).await;
    info!(
        provider = provider.key(),
        title = %title,
        author = %author,
        result_count = results.len(),
        "Book match search finished"
    );
    Json(
        serde_json::json!({ "results": crate::audiobookshelf::providers::match_results_json(&results) }),
    )
    .into_response()
}

pub(crate) async fn book_match_select(
    State(state): State<AppState>,
    Json(selection): Json<BookMatchSelection>,
) -> Response {
    let catalog = crate::books::catalog::Catalog::load_async(&state).await;
    let item_id = selection
        .item_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty());
    let resolved = crate::books::api::resolve_book(
        &catalog,
        item_id,
        selection.library,
        selection.path.as_deref(),
    );
    // The item id addresses an audiobook on its own, exactly as in the match
    // search (@rules.harbinger.media_artwork_ids): the detail page's select
    // carries the id without a library index or a path.
    let audiobook = if resolved.is_none() {
        if let Some(id) = item_id {
            audiobook_item_for_id(&state, id).await
        } else {
            None
        }
    } else {
        None
    };
    let Some(library_index) = resolved
        .as_ref()
        .map(|book| book.library_index)
        .or(audiobook.as_ref().map(|(_, library, ..)| *library))
        .or(selection.library)
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let provider = selection
        .provider
        .as_deref()
        .and_then(crate::audiobookshelf::providers::Provider::from_key)
        .unwrap_or(crate::audiobookshelf::providers::Provider::Audible);
    let Some(provider_id) = selection
        .id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
    else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "A provider result id is required." })),
        )
            .into_response();
    };
    if provider == crate::audiobookshelf::providers::Provider::Audible
        && (provider_id.len() != 10
            || !provider_id
                .chars()
                .all(|character| character.is_ascii_alphanumeric()))
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "A valid Audible ASIN is required." })),
        )
            .into_response();
    }
    let library_kind = state.config.lock().ok().and_then(|config| {
        config
            .libraries
            .get(library_index)
            .map(|library| library.kind.clone())
    });
    if library_kind
        .as_deref()
        .is_some_and(crate::harbinger::is_book_library)
    {
        let Some(book) = resolved else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let Some(client) = book_match_client() else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let Some(matched) =
            crate::audiobookshelf::providers::lookup(provider, &client, provider_id).await
        else {
            return (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({ "error": "The provider could not load that book." })),
            )
                .into_response();
        };
        if !crate::books::metadata::persist_match(
            &state,
            &book,
            &matched,
            &client,
            !selection.keep_cover,
            true,
            false,
        )
        .await
        {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": "Could not save the matched metadata." })),
            )
                .into_response();
        }
        crate::books::catalog::invalidate_cache();
        crate::books::catalog::refresh_in_background(state.clone());
        info!(
            library = library_index,
            title = %matched.title,
            provider = provider.key(),
            "Ebook match saved"
        );
        return Json(serde_json::json!({ "ok": true, "title": matched.title })).into_response();
    }
    let item = match audiobook {
        Some((item, ..)) => item,
        None => {
            // Legacy fallback: the audiobook addressed by library/folder/path.
            let Some(relative) = selection.path.as_deref().and_then(clean_relative_path) else {
                return StatusCode::BAD_REQUEST.into_response();
            };
            match audiobook_item_for_match(&state, library_index, selection.folder, &relative).await
            {
                Some(item) => item,
                None => return StatusCode::NOT_FOUND.into_response(),
            }
        }
    };
    let client = match crate::http::client_builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent(format!("harbinger/{}", env!("CARGO_PKG_VERSION")))
        .build()
    {
        Ok(client) => client,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let Some(book) = crate::audiobookshelf::providers::lookup(provider, &client, provider_id).await
    else {
        return (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({ "error": "The provider could not load that book." })),
        )
            .into_response();
    };
    if !crate::audiobookshelf::matching::persist_match(
        &client,
        &state,
        library_index,
        &item,
        &book,
        !selection.keep_cover,
        true,
    )
    .await
    {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": "Could not save the matched metadata." })),
        )
            .into_response();
    }
    crate::audiobookshelf::catalog::invalidate_cache();
    info!(
        library = library_index,
        title = %book.title,
        provider = provider.key(),
        provider_id = %book.provider_id,
        "Audiobook match selected"
    );
    Json(serde_json::json!({
        "success": true,
        "title": book.title,
        "provider": provider.key(),
        "id": book.provider_id
    }))
    .into_response()
}

pub(crate) async fn tv_match_search(
    State(state): State<AppState>,
    Query(query): Query<TvMatchSearchQuery>,
) -> Response {
    let (library, _, _, title, _) = match tv_match_target(&state, query.library, &query.path) {
        Ok(target) => target,
        Err(error) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"error": error})),
            )
                .into_response()
        }
    };
    let search = query.query.trim();
    if search.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": "Enter a search title"})),
        )
            .into_response();
    }
    let token = state
        .config
        .lock()
        .ok()
        .and_then(|config| config.tmdb_bearer_token.clone())
        .filter(|token| !token.trim().is_empty());
    let Some(token) = token else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": "Add a TMDB bearer token in Settings first"})),
        )
            .into_response();
    };
    let media_kind = if library.kind == "tv" { "tv" } else { "movie" };
    info!(library = %library.name, title = %title, query = search, "metadata fix-match search started");
    let response = match crate::http::client()
        .get(endpoint(&format!("https://api.themoviedb.org/3/search/{media_kind}")).as_str())
        .bearer_auth(token)
        .query(&[("query", search), ("language", "en-US")])
        .send()
        .await
    {
        Ok(response) => response,
        Err(error) => {
            warn!(library = %library.name, show = %title, error = %error, "TV fix-match search request failed");
            return (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({"error": "TMDB search request failed"})),
            )
                .into_response();
        }
    };
    let status = response.status();
    if !status.is_success() {
        warn!(library = %library.name, show = %title, status = status.as_u16(), "TV fix-match search returned an error status");
        return (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({"error": format!("TMDB returned {status}")})),
        )
            .into_response();
    }
    let payload = match response.json::<serde_json::Value>().await {
        Ok(payload) => payload,
        Err(error) => {
            warn!(library = %library.name, show = %title, error = %error, "TV fix-match search response was invalid");
            return (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({"error": "TMDB search response was invalid"})),
            )
                .into_response();
        }
    };
    let results = payload
        .get("results")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|result| {
            let id = result.get("id")?.as_i64()?;
            Some(serde_json::json!({
                "id": id,
                "title": result.get(if media_kind == "tv" { "name" } else { "title" }).and_then(serde_json::Value::as_str).unwrap_or("Untitled"),
                "first_air_date": result.get(if media_kind == "tv" { "first_air_date" } else { "release_date" }).and_then(serde_json::Value::as_str).unwrap_or(""),
                "overview": result.get("overview").and_then(serde_json::Value::as_str).unwrap_or(""),
                "poster_path": result.get("poster_path").and_then(serde_json::Value::as_str),
            }))
        })
        .take(20)
        .collect::<Vec<_>>();
    info!(library = %library.name, show = %title, result_count = results.len(), "TV fix-match search finished");
    Json(serde_json::json!({"results": results})).into_response()
}

pub(crate) async fn tv_match_select(
    State(state): State<AppState>,
    Json(selection): Json<TvMatchSelection>,
) -> Response {
    let (library, root, media_directory, title, media_items) =
        match tv_match_target(&state, selection.library, &selection.path) {
            Ok(target) => target,
            Err(error) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({"error": error})),
                )
                    .into_response();
            }
        };
    if selection.tmdb_id <= 0 {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": "Invalid TMDB result"})),
        )
            .into_response();
    }
    let config = match state.config.lock() {
        Ok(config) => config.clone(),
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let Some(token) = config
        .tmdb_bearer_token
        .filter(|token| !token.trim().is_empty())
    else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": "Add a TMDB bearer token in Settings first"})),
        )
            .into_response();
    };
    let media_kind = if library.kind == "tv" { "tv" } else { "movie" };
    info!(library = %library.name, title = %title, tmdb_id = selection.tmdb_id, "metadata fix-match selection started");
    let client = crate::http::client();
    let response = match client
        .get(
            endpoint(&format!(
                "https://api.themoviedb.org/3/{media_kind}/{}",
                selection.tmdb_id
            ))
            .as_str()
        )
        .bearer_auth(&token)
        .query(&[("language", "en-US")])
        .send()
        .await
    {
        Ok(response) => response,
        Err(error) => {
            warn!(library = %library.name, show = %title, error = %error, "TV fix-match details request failed");
            return (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({"error": "TMDB details request failed"})),
            )
                .into_response();
        }
    };
    let status = response.status();
    if !status.is_success() {
        warn!(library = %library.name, show = %title, status = status.as_u16(), "TV fix-match details returned an error status");
        return (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({"error": format!("TMDB returned {status}")})),
        )
            .into_response();
    }
    let metadata = match response.json::<serde_json::Value>().await {
        Ok(metadata)
            if metadata.get("id").and_then(serde_json::Value::as_i64)
                == Some(selection.tmdb_id) =>
        {
            metadata
        }
        Ok(_) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({"error": "TMDB returned a different show"})),
            )
                .into_response()
        }
        Err(error) => {
            warn!(library = %library.name, show = %title, error = %error, "TV fix-match details response was invalid");
            return (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({"error": "TMDB details response was invalid"})),
            )
                .into_response();
        }
    };
    if media_kind == "tv" {
        // A TV fix match rewrites the show record — the single source of
        // truth for the series — and refreshes its season/episode facts.
        let section = selection.library + 1;
        let sidecar_mode = config.metadata_storage == "media";
        let Some(show_relative) = media_directory.strip_prefix(&root).ok() else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let mut record = crate::harbinger::metadata_records::read_show_record(
            &state,
            section,
            &root,
            &media_directory,
        )
        .unwrap_or_else(|| {
            crate::harbinger::metadata_records::ShowRecord::new(
                crate::harbinger::metadata_records::show_id_for(section, show_relative),
                title.clone(),
            )
        });
        record.apply_tmdb_show(&metadata);
        super::apply_group_episodes(&mut record, &root, &media_items);
        if crate::harbinger::metadata_records::write_show_record(
            &state,
            section,
            &root,
            &media_directory,
            &record,
        )
        .is_err()
        {
            warn!(library = %library.name, title = %title, "Fix-match metadata could not be saved");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
        super::mark_tv_show_matched(&state, section, show_relative, &record.title);
        let artwork_key =
            group_object_key(section, "tv", &root, &media_directory, &media_items[0]);
        if let Err(error) = download_tmdb_artwork(
            &client,
            &token,
            &root,
            &media_directory,
            &artwork_key,
            &metadata,
            &state,
            true,
        )
        .await
        {
            warn!(library = %library.name, title = %title, error = %error, "Fix-match artwork download failed");
        }
        if let Err(error) = ensure_tv_season_metadata(
            &state,
            &client,
            &token,
            &root,
            &media_directory,
            &media_items,
            section,
            &mut record,
            sidecar_mode,
            true,
            true,
        )
        .await
        {
            warn!(library = %library.name, title = %title, error = %error, "TV season metadata update failed");
        }
        info!(library = %library.name, title = %title, tmdb_id = selection.tmdb_id, "metadata fix-match selection saved");
        return Json(serde_json::json!({"ok": true})).into_response();
    }
    if config.metadata_storage == "media" {
        if let Err(error) =
            store_metadata_sidecar(&state, &root, &media_directory, &title, &media_items[0], &metadata)
                .await
        {
            warn!(library = %library.name, title = %title, error = %error, "Fix-match metadata could not be saved");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    } else {
        for media in &media_items {
            let media_key = database_media_key(selection.library + 1, &media.id);
            if !write_config_metadata(&state, &media_key, &metadata) {
                warn!(library = %library.name, title = %title, media = %media.path.display(), "Fix-match metadata could not be saved");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        }
    }
    if let Err(error) = download_tmdb_artwork(
        &client,
        &token,
        &root,
        &media_directory,
        &database_media_key(selection.library + 1, &media_items[0].id),
        &metadata,
        &state,
        true,
    )
    .await
    {
        warn!(library = %library.name, title = %title, error = %error, "Fix-match artwork download failed");
    }
    info!(library = %library.name, title = %title, tmdb_id = selection.tmdb_id, "metadata fix-match selection saved");
    Json(serde_json::json!({"ok": true})).into_response()
}

pub(crate) async fn scan_media_metadata(
    State(state): State<AppState>,
    Form(form): Form<MediaScanForm>,
) -> Response {
    let library_id = form.library.unwrap_or(0);
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Some(library) = config.libraries.get(library_id) else {
        return settings_error("Library does not exist");
    };
    if !is_metadata_library(&library.kind) {
        return settings_error("TMDB matching is not available for this library type");
    }
    let sidecar_mode = config.metadata_storage == "media";
    let Some(token) = config
        .tmdb_bearer_token
        .as_deref()
        .filter(|token| !token.is_empty())
    else {
        return settings_error("Add a TMDB bearer token in Settings before matching media");
    };
    let Some(relative) = clean_relative_path(form.path.as_str()) else {
        return settings_error("Media path is invalid");
    };
    let Some(root) = library.folders.first() else {
        return settings_error("Library has no folders");
    };
    let path = match web_path(&state, root, &relative).await {
        Ok(path)
            if path.is_file()
                && crate::harbinger::images::library_item_type(&library.kind, &path).is_some() =>
        {
            path
        }
        _ => return settings_error("Media file does not exist"),
    };
    let Ok(files) = scan_media(root, &library.kind).await else {
        return settings_error("Library could not be scanned");
    };
    let Some(media) = files.into_iter().find(|media| media.path == path) else {
        return settings_error("Media file is not in the selected library");
    };
    let kind = if library.kind == "tv" { "tv" } else { "movie" };
    let title = metadata_search_title(form.title.trim());
    if title.is_empty() {
        return settings_error("A match title is required");
    }
    let client = crate::http::client();
    let Ok(response) = client
        .get(endpoint(&format!("https://api.themoviedb.org/3/search/{kind}")).as_str())
        .bearer_auth(token)
        .query(&[
            ("query", title.as_str()),
            ("include_adult", "false"),
            ("language", "en-US"),
        ])
        .send()
        .await
    else {
        return settings_error("TMDB could not be reached");
    };
    let Ok(payload) = response.json::<serde_json::Value>().await else {
        return settings_error("TMDB returned an invalid response");
    };
    let Some(result) = payload
        .get("results")
        .and_then(|results| results.as_array())
        .and_then(|results| results.first())
    else {
        return settings_error("No metadata match was found");
    };
    if kind == "tv" {
        // A single-file TV match updates the show record owning the file —
        // episode files never carry echo copies of show metadata.
        let section = library_id + 1;
        let group_path = metadata_group_path(root, &media.path, kind);
        let Some(show_directory) = super::tv_group_show_directory(&group_path) else {
            return settings_error("Could not resolve the TV show folder");
        };
        let Ok(show_relative) = show_directory.strip_prefix(root.as_path()) else {
            return settings_error("Could not resolve the TV show folder");
        };
        let mut record = crate::harbinger::metadata_records::read_show_record(
            &state,
            section,
            root,
            &show_directory,
        )
        .unwrap_or_else(|| {
            crate::harbinger::metadata_records::ShowRecord::new(
                crate::harbinger::metadata_records::show_id_for(section, show_relative),
                title.clone(),
            )
        });
        record.apply_tmdb_show(&result);
        if crate::harbinger::metadata_records::write_show_record(
            &state,
            section,
            root,
            &show_directory,
            &record,
        )
        .is_err()
        {
            return settings_error("Could not write matched metadata");
        }
        super::mark_tv_show_matched(&state, section, show_relative, &record.title);
        let artwork_key = group_object_key(section, "tv", root, &show_directory, &media);
        let _ = download_tmdb_artwork(
            &client,
            token,
            root,
            &show_directory,
            &artwork_key,
            &result,
            &state,
            true,
        )
        .await;
        let parent = relative.parent().unwrap_or(std::path::Path::new(""));
        return Redirect::to(&format!(
            "/?library={library_id}&path={}",
            url_encode(&parent.to_string_lossy())
        ))
        .into_response();
    }
    let media_key = database_media_key(library_id + 1, &media.id);
    let group_path = metadata_group_path(root, &media.path, kind);
    if !sidecar_mode && !write_config_metadata(&state, &media_key, result) {
        return settings_error("Could not write matched metadata to the config-folder sidecar");
    }
    if sidecar_mode
        && store_metadata_sidecar(&state, root, &group_path, &title, &media, result)
            .await
            .is_err()
    {
        return settings_error("Could not write matched metadata to the media-folder sidecar");
    }
    let _ = download_tmdb_artwork(
        &client,
        token,
        root,
        &group_path,
        &media_key,
        result,
        &state,
        true,
    )
    .await;
    let parent = relative.parent().unwrap_or(std::path::Path::new(""));
    Redirect::to(&format!(
        "/?library={library_id}&path={}",
        url_encode(&parent.to_string_lossy())
    ))
    .into_response()
}

pub(crate) fn settings_error(message: &str) -> Response {
    let location = format!("/settings?error={}", url_encode(message));
    Redirect::to(&location).into_response()
}

pub(crate) fn is_async_settings_action(headers: &HeaderMap) -> bool {
    headers
        .get("X-Mplex-Async")
        .and_then(|value| value.to_str().ok())
        == Some("1")
}

pub(crate) fn settings_action_error(
    headers: &HeaderMap,
    status: StatusCode,
    message: &str,
) -> Response {
    if is_async_settings_action(headers) {
        (status, message.to_owned()).into_response()
    } else {
        settings_error(message)
    }
}

pub(crate) fn settings_action_response(headers: &HeaderMap, redirect: &str) -> Response {
    if is_async_settings_action(headers) {
        StatusCode::NO_CONTENT.into_response()
    } else {
        Redirect::to(redirect).into_response()
    }
}

/// Async settings actions answer with a short plain-text confirmation the
/// settings UI flashes at the top of the page; regular form posts still
/// follow the redirect. Scan actions use this so the user always sees that
/// the command was noticed, even when it finishes in milliseconds.
pub(crate) fn settings_action_message(
    headers: &HeaderMap,
    redirect: &str,
    message: &str,
) -> Response {
    if is_async_settings_action(headers) {
        (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
            message.to_owned(),
        )
            .into_response()
    } else {
        Redirect::to(redirect).into_response()
    }
}

pub(crate) fn library_form_error(message: &str) -> Response {
    Redirect::to(&format!(
        "/settings?add_library=true&error={}",
        url_encode(message)
    ))
    .into_response()
}

pub(crate) fn library_form_response(headers: &HeaderMap, message: &str) -> Response {
    if is_async_settings_action(headers) {
        (StatusCode::BAD_REQUEST, message.to_owned()).into_response()
    } else {
        library_form_error(message)
    }
}

/// One visible subfolder of a browsed directory.
struct BrowseFolder {
    name: String,
    path: PathBuf,
}

/// Why a browse request could not be listed.
enum BrowseError {
    NotFound,
    NotDirectory,
    Forbidden,
}

fn browse_error_response(error: BrowseError) -> Response {
    match error {
        BrowseError::NotFound => (StatusCode::NOT_FOUND, "Directory does not exist").into_response(),
        BrowseError::NotDirectory => (StatusCode::BAD_REQUEST, "Path is not a directory").into_response(),
        BrowseError::Forbidden => StatusCode::FORBIDDEN.into_response(),
    }
}

/// Resolve a browse path (defaulting to the current directory) and list its
/// visible subfolders, sorted case-insensitively by name. The single listing
/// decision behind both the settings HTML browser and the `/api/web/browse`
/// JSON surface; each surface renders the result in its own shape.
async fn browse_listing(
    path: Option<&str>,
) -> Result<(PathBuf, Vec<BrowseFolder>), BrowseError> {
    let directory = path
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")));
    let Ok(metadata) = tokio::fs::metadata(&directory).await else {
        return Err(BrowseError::NotFound);
    };
    if !metadata.is_dir() {
        return Err(BrowseError::NotDirectory);
    }
    let mut entries = match tokio::fs::read_dir(&directory).await {
        Ok(entries) => entries,
        Err(_) => return Err(BrowseError::Forbidden),
    };
    let mut folders = Vec::new();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        if entry.file_type().await.is_ok_and(|kind| kind.is_dir()) {
            folders.push(BrowseFolder { name, path });
        }
    }
    folders.sort_by(|left, right| {
        left.name.to_ascii_lowercase().cmp(&right.name.to_ascii_lowercase())
    });
    Ok((directory, folders))
}

pub(crate) async fn create_library(
    State(state): State<AppState>,
    headers: HeaderMap,
    RawForm(raw): RawForm,
) -> Response {
    let fields = match serde_urlencoded::from_bytes::<Vec<(String, String)>>(&raw) {
        Ok(fields) => fields,
        Err(_) => return library_form_response(&headers, "Invalid library form"),
    };
    let mut name = String::new();
    let mut kind = String::new();
    let mut paths = Vec::new();
    for (key, value) in fields {
        match key.as_str() {
            "name" => name = value,
            "kind" => kind = value,
            "path" | "path[]" => paths.push(value),
            _ => {}
        }
    }
    if !is_valid_library_kind(&kind) {
        return library_form_response(&headers, "Invalid library type");
    }
    let name = name.trim();
    if name.is_empty() {
        return library_form_response(&headers, "Library name is required");
    }
    if paths.is_empty() {
        return library_form_response(&headers, "At least one folder is required");
    }
    let mut canonical_paths = Vec::with_capacity(paths.len());
    for value in paths
        .iter()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
    {
        let Ok(path_metadata) = tokio::fs::metadata(value).await else {
            return library_form_response(
                &headers,
                &format!("Directory does not exist: {}", value),
            );
        };
        if !path_metadata.is_dir() {
            return library_form_response(&headers, &format!("Not a directory: {}", value));
        }
        let Ok(path) = tokio::fs::canonicalize(value).await else {
            return library_form_response(
                &headers,
                &format!("Directory could not be resolved: {}", value),
            );
        };
        if !canonical_paths.contains(&path) {
            canonical_paths.push(path);
        }
    }
    if canonical_paths.is_empty() {
        return library_form_response(&headers, "At least one folder is required");
    }
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if config.libraries.iter().any(|library| library.name == name) {
        return library_form_response(&headers, "A library with that name already exists");
    }
    config.libraries.push(ConfigLibrary {
        name: name.to_owned(),
        kind,
        enabled: true,
        folders: canonical_paths,
        show_recently_added: true,
        show_continue_watching: true,
        scan_enabled: true,
        scan_interval_value: default_scan_interval_value(),
        scan_interval_unit: default_scan_interval_unit(),
        plex_agent: None,
        plex_scanner: None,
        plex_language: None,
        metadata_agent_provider_group_id: None,
        plex_preferences: None,
    });
    if save_config(&state.config_path, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let Ok(connection) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if sync_config_libraries(&connection, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    crate::plex::api::invalidate_all_section_metadata(&state);
    settings_action_response(
        &headers,
        &format!(
            "/settings?library_created=true&add_library=true&library_open={}",
            config.libraries.len() - 1
        ),
    )
}

pub(crate) async fn add_library_folder(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<LibraryFolderForm>,
) -> Response {
    let requested = PathBuf::from(form.path.trim());
    let Ok(metadata) = tokio::fs::metadata(&requested).await else {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Directory does not exist");
    };
    if !metadata.is_dir() {
        return settings_action_error(&headers, StatusCode::BAD_REQUEST, "Path is not a directory");
    }
    let Ok(path) = tokio::fs::canonicalize(requested).await else {
        return settings_action_error(
            &headers,
            StatusCode::NOT_FOUND,
            "Directory could not be resolved",
        );
    };
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Some(library) = config.libraries.get_mut(form.library_id as usize) else {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Library does not exist");
    };
    if library.folders.iter().any(|folder| folder == &path) {
        return settings_action_response(
            &headers,
            &format!("/settings?library_open={}", form.library_id),
        );
    }
    library.folders.push(path);
    if save_config(&state.config_path, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let Ok(connection) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if sync_config_libraries(&connection, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    crate::plex::api::invalidate_all_section_metadata(&state);
    settings_action_response(
        &headers,
        &format!("/settings?library_open={}", form.library_id),
    )
}

pub(crate) async fn remove_library_folder(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<RemoveLibraryFolderForm>,
) -> Response {
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Some(library) = config.libraries.get(form.library_id) else {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Library does not exist");
    };
    let Some(folder) = library.folders.get(form.folder_index) else {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Folder does not exist");
    };
    let path = folder.to_string_lossy().into_owned();
    if path != form.path {
        return settings_action_error(
            &headers,
            StatusCode::CONFLICT,
            "Folder list changed. Reload and try again",
        );
    }
    let library_name = library.name.clone();
    let mut updated_config = config.clone();
    updated_config.libraries[form.library_id]
        .folders
        .remove(form.folder_index);

    let Ok(mut connection) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Ok(transaction) = connection.transaction() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if transaction
        .execute(
            "DELETE FROM library_folders WHERE library_id = (SELECT id FROM library_groups WHERE name = ?1) AND path = ?2",
            (&library_name, &path),
        )
        .is_err()
        || transaction
            .execute(
                "UPDATE library_groups SET updated_at = MAX(updated_at + 1, CAST(strftime('%s', 'now') AS INTEGER)) WHERE name = ?1",
                [&library_name],
            )
            .is_err()
        || update_library_catalog_timestamp(&transaction).is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if save_config(&state.config_path, &updated_config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if transaction.commit().is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    *config = updated_config;
    crate::plex::api::invalidate_all_section_metadata(&state);
    settings_action_response(
        &headers,
        &format!("/settings?library_open={}", form.library_id),
    )
}

pub(crate) async fn edit_library_folder(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<EditLibraryFolderForm>,
) -> Response {
    let requested = PathBuf::from(form.new_path.trim());
    if requested.as_os_str().is_empty() {
        return settings_action_error(&headers, StatusCode::BAD_REQUEST, "Folder path is required");
    }
    let Ok(metadata) = tokio::fs::metadata(&requested).await else {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "Directory does not exist",
        );
    };
    if !metadata.is_dir() {
        return settings_action_error(&headers, StatusCode::BAD_REQUEST, "Path is not a directory");
    }
    let Ok(new_path) = tokio::fs::canonicalize(requested).await else {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "Directory could not be resolved",
        );
    };

    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Some(library) = config.libraries.get(form.library_id) else {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Library does not exist");
    };
    let Some(folder) = library.folders.get(form.folder_index) else {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Folder does not exist");
    };
    let old_path = folder.to_string_lossy().into_owned();
    if old_path != form.old_path {
        return settings_action_error(
            &headers,
            StatusCode::CONFLICT,
            "Folder list changed. Reload and try again",
        );
    }
    if new_path == PathBuf::from(&old_path) {
        return settings_action_response(
            &headers,
            &format!("/settings?library_open={}", form.library_id),
        );
    }
    if library.folders.iter().any(|folder| folder == &new_path) {
        return settings_action_error(
            &headers,
            StatusCode::CONFLICT,
            "That folder is already in this library",
        );
    }
    let library_name = library.name.clone();
    let mut updated_config = config.clone();
    updated_config.libraries[form.library_id].folders[form.folder_index] = new_path.clone();

    let Ok(mut connection) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Ok(transaction) = connection.transaction() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if transaction
        .execute(
            "UPDATE library_folders SET path = ?1 WHERE library_id = (SELECT id FROM library_groups WHERE name = ?2) AND path = ?3",
            (new_path.to_string_lossy().into_owned(), &library_name, &old_path),
        )
        .is_err()
        || transaction
            .execute(
                "UPDATE library_groups SET updated_at = MAX(updated_at + 1, CAST(strftime('%s', 'now') AS INTEGER)) WHERE name = ?1",
                [&library_name],
            )
            .is_err()
        || update_library_catalog_timestamp(&transaction).is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if save_config(&state.config_path, &updated_config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if transaction.commit().is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    *config = updated_config;
    crate::plex::api::invalidate_all_section_metadata(&state);
    settings_action_response(
        &headers,
        &format!("/settings?library_open={}", form.library_id),
    )
}

pub(crate) async fn rename_library(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(library_id): Path<usize>,
    RawForm(raw): RawForm,
) -> Response {
    let form = match serde_urlencoded::from_bytes::<RenameLibraryForm>(&raw) {
        Ok(form) => form,
        Err(_) => return settings_action_error(&headers, StatusCode::BAD_REQUEST, "Invalid library name form"),
    };
    let name = form.name.trim();
    if name.is_empty() {
        return settings_action_error(&headers, StatusCode::BAD_REQUEST, "Library name is required");
    }
    if name.chars().count() > 64 {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "Library names must be 64 characters or fewer",
        );
    }
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if library_id >= config.libraries.len() {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Library does not exist");
    }
    let old_name = config.libraries[library_id].name.clone();
    if config
        .libraries
        .iter()
        .enumerate()
        .any(|(index, library)| index != library_id && library.name.eq_ignore_ascii_case(name))
    {
        return settings_action_error(
            &headers,
            StatusCode::CONFLICT,
            "A library with that name already exists",
        );
    }
    config.libraries[library_id].name = name.to_owned();
    if save_config(&state.config_path, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let Ok(connection) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let updated = connection.execute(
        "UPDATE library_groups SET name = ?1, updated_at = MAX(updated_at + 1, CAST(strftime('%s', 'now') AS INTEGER)) WHERE name = ?2",
        (&name, &old_name),
    );
    if updated.is_err() || update_library_catalog_timestamp(&connection).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    crate::plex::api::invalidate_all_section_metadata(&state);
    settings_action_response(&headers, "/settings?library_renamed=true")
}

fn sync_library_catalog_after_save(
    state: &AppState,
    config: &Config,
    old_name: Option<&str>,
    name: &str,
) -> Result<(), ()> {
    let connection = state.db.lock().map_err(|_| ())?;
    if let Some(old_name) = old_name {
        connection
            .execute(
                "UPDATE library_groups SET name = ?1, updated_at = MAX(updated_at + 1, CAST(strftime('%s', 'now') AS INTEGER)) WHERE name = ?2",
                (&name, old_name),
            )
            .map_err(|_| ())?;
    }
    sync_config_libraries(&connection, config).map_err(|_| ())?;
    update_library_catalog_timestamp(&connection).map_err(|_| ())?;
    crate::plex::api::invalidate_all_section_metadata(state);
    Ok(())
}

pub(crate) async fn save_library_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(library_id): Path<usize>,
    Form(form): Form<LibrarySettingsForm>,
) -> Response {
    let name = form.name.trim();
    let requested_type = form.library_type.as_deref().unwrap_or("").trim();
    if !is_valid_library_kind(requested_type) {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "Invalid library type",
        );
    }
    if name.is_empty() {
        return settings_action_error(&headers, StatusCode::BAD_REQUEST, "Library name is required");
    }
    if name.chars().count() > 64 {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "Library names must be 64 characters or fewer",
        );
    }
    if form.scan_interval_value == 0
        || !matches!(
            form.scan_interval_unit.as_str(),
            "seconds" | "minutes" | "hours"
        )
    {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "Scan intervals need a positive integer and a valid time unit",
        );
    }
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if library_id >= config.libraries.len() {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Library does not exist");
    }
    let old_name = config.libraries[library_id].name.clone();
    if config
        .libraries
        .iter()
        .enumerate()
        .any(|(index, library)| index != library_id && library.name.eq_ignore_ascii_case(name))
    {
        return settings_action_error(
            &headers,
            StatusCode::CONFLICT,
            "A library with that name already exists",
        );
    }
    let library = &mut config.libraries[library_id];
    let old_kind = library.kind.clone();
    library.name = name.to_owned();
    library.kind = requested_type.to_owned();
    library.enabled = form.enabled.is_some();
    library.scan_enabled = form.scan_enabled.is_some();
    library.scan_interval_value = form.scan_interval_value;
    library.scan_interval_unit = form.scan_interval_unit;
    library.show_recently_added = form.show_recently_added.is_some();
    library.show_continue_watching = form.show_continue_watching.is_some();
    let kind_changed = old_kind != library.kind;
    if kind_changed {
        // Stored Plex agent/scanner overrides are kind-specific. Keep the
        // language preference, but fall back to the new kind's defaults.
        library.plex_agent = None;
        library.plex_scanner = None;
        library.metadata_agent_provider_group_id = None;
    }
    if save_config(&state.config_path, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let previous_name = (old_name != name).then_some(old_name.as_str());
    if sync_library_catalog_after_save(&state, &config, previous_name, name).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    drop(config);
    if kind_changed {
        crate::books::catalog::invalidate_cache();
        crate::audiobookshelf::catalog::invalidate_cache();
        queue_library_inventory_scan(
            state,
            library_id,
            true,
            is_audiobook_library(requested_type) || is_book_library(requested_type),
            true,
        );
    }
    settings_action_response(&headers, &format!("/settings?library_saved=true&library_open={library_id}"))
}

pub(crate) async fn update_library_display(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<LibraryDisplayForm>,
) -> Response {
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Some(library) = config.libraries.get_mut(form.library_id) else {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Library does not exist");
    };
    library.show_recently_added = form.show_recently_added.is_some();
    library.show_continue_watching = form.show_continue_watching.is_some();
    if save_config(&state.config_path, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if sync_library_catalog_after_save(&state, &config, None, "").is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    settings_action_response(&headers, "/settings")
}

pub(crate) async fn update_library_scan_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<LibraryScanSettingsForm>,
) -> Response {
    if form.scan_interval_value == 0
        || !matches!(
            form.scan_interval_unit.as_str(),
            "seconds" | "minutes" | "hours"
        )
    {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "Scan intervals need a positive integer and a valid time unit",
        );
    }
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Some(library) = config.libraries.get_mut(form.library_id) else {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Library does not exist");
    };
    library.scan_enabled = form.scan_enabled.is_some();
    library.scan_interval_value = form.scan_interval_value;
    library.scan_interval_unit = form.scan_interval_unit;
    if save_config(&state.config_path, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if sync_library_catalog_after_save(&state, &config, None, "").is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    settings_action_response(&headers, "/settings")
}

pub(crate) async fn scan_all_libraries(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<BTreeMap<String, String>>,
) -> Response {
    let force = query_bool(&query, "force");
    let libraries = match state.config.lock() {
        Ok(config) => config.libraries.clone(),
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let library_count = libraries.len();
    for library_id in 0..library_count {
        queue_library_inventory_scan(state.clone(), library_id, force, true, true);
    }
    settings_action_message(
        &headers,
        &format!("/settings?inventory_scan_started={library_count}&force={force}"),
        &format!("Scan started — {library_count} libraries queued."),
    )
}

/// `POST /settings/libraries/:id/rematch?provider=<key>` — re-match every
/// non-manual item of an audiobook library against one chosen provider in the
/// background, with its own dashboard progress phase. The request answers as
/// soon as the job is queued.
pub(crate) async fn rematch_library_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(library_id): Path<usize>,
    Query(query): Query<BTreeMap<String, String>>,
) -> Response {
    let Some(provider) = query
        .get("provider")
        .and_then(|provider| crate::audiobookshelf::providers::Provider::from_key(provider))
    else {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "Choose a metadata provider to re-match with.",
        );
    };
    let library = match state.config.lock() {
        Ok(config) => config.libraries.get(library_id).cloned(),
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let Some(library) = library else {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Library does not exist");
    };
    let audiobooks = crate::harbinger::is_audiobook_library(&library.kind);
    let books = crate::harbinger::is_book_library(&library.kind);
    if !audiobooks && !books {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "Re-matching with a chosen provider is available for audiobook and book libraries.",
        );
    }
    let library_name = library.name.clone();
    let match_state = state.clone();
    tokio::spawn(async move {
        let _match_guard = crate::harbinger::metadata_match_lock_for(&state, library_id)
            .lock_owned()
            .await;
        let matched = if audiobooks {
            crate::audiobookshelf::matching::rematch_library(&match_state, library_id, &library, provider).await
        } else {
            crate::books::matching::rematch_library(&match_state, library_id, &library, provider).await
        };
        info!(
            tag = "match",
            library = %library.name,
            kind = %library.kind,
            provider = provider.key(),
            matched,
            "provider re-match finished"
        );
    });
    settings_action_message(
        &headers,
        "/settings",
        &format!(
            "{library_name}: re-matching with {} started — progress shows on the dashboard.",
            provider.display_name()
        ),
    )
}

/// Queue a library metadata refresh and acknowledge it immediately. The
/// in-process `scan_library_metadata` remains available to callers that need
/// to await the completed match.
pub(crate) async fn scan_library_metadata_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(library_id): Path<usize>,
    Query(query): Query<ScanQuery>,
) -> Response {
    let library = match state.config.lock() {
        Ok(config) => config.libraries.get(library_id).cloned(),
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let Some(library) = library else {
        return settings_action_error(
            &headers,
            StatusCode::NOT_FOUND,
            "Library does not exist",
        );
    };
    let message = format!("{}: metadata refresh started.", library.name);
    tokio::spawn(async move {
        let response = scan_library_metadata(
            State(state),
            HeaderMap::new(),
            Path(library_id),
            Query(query),
        )
        .await;
        let location = response
            .headers()
            .get(header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        if location.contains("error=")
            || (response.status() != StatusCode::SEE_OTHER && !response.status().is_success())
        {
            warn!(
                library_id,
                status = response.status().as_u16(),
                location = %location,
                "manual metadata scan failed"
            );
        }
    });
    settings_action_message(
        &headers,
        &format!("/settings?metadata_scan_started={library_id}"),
        &message,
    )
}

pub(crate) async fn scan_library_inventory_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(library_id): Path<usize>,
    Query(query): Query<BTreeMap<String, String>>,
) -> Response {
    let force = query_bool(&query, "force");
    let library = match state.config.lock() {
        Ok(config) => config.libraries.get(library_id).cloned(),
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let Some(library) = library else {
        return settings_action_error(
            &headers,
            StatusCode::NOT_FOUND,
            "Library does not exist",
        );
    };
    queue_library_inventory_scan(state, library_id, force, true, true);
    settings_action_message(
        &headers,
        &format!("/settings?inventory_scan_started={library_id}&force={force}"),
        &format!("{}: scan started.", library.name),
    )
}

pub(crate) async fn delete_library(
    State(state): State<AppState>,
    Path(library_id): Path<usize>,
    headers: HeaderMap,
) -> Response {
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Some(library) = config.libraries.get(library_id) else {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Library does not exist");
    };
    let library_name = library.name.clone();
    let mut updated_config = config.clone();
    updated_config.libraries.remove(library_id);

    let Ok(mut connection) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Ok(transaction) = connection.transaction() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if transaction
        .execute(
            "DELETE FROM library_folders WHERE library_id = (SELECT id FROM library_groups WHERE name = ?1)",
            [&library_name],
        )
        .and_then(|_| {
            transaction.execute("DELETE FROM library_groups WHERE name = ?1", [&library_name])
        })
        .is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if update_library_catalog_timestamp(&transaction).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if save_config(&state.config_path, &updated_config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if transaction.commit().is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    *config = updated_config;
    crate::plex::api::invalidate_all_section_metadata(&state);
    settings_action_response(&headers, "/settings")
}

pub(crate) fn selected_library_folder_root(
    state: &AppState,
    library: Option<usize>,
    folder: Option<usize>,
) -> PathBuf {
    let Ok(config) = state.config.lock() else {
        return state.root.as_ref().clone();
    };
    library
        .and_then(|index| config.libraries.get(index))
        .and_then(|library| library.folders.get(folder.unwrap_or_default()))
        .cloned()
        .unwrap_or_else(|| state.root.as_ref().clone())
}

/// One entry on a home shelf (continue watching / recently added).
pub(crate) struct HomeShelfItem {
    pub(crate) media: Media,
    pub(crate) library_index: usize,
    pub(crate) root: std::path::PathBuf,
}

/// Shared computation for the home page shelves, used by both the legacy HTML
/// path and the /api/web/home JSON endpoint so the two can never disagree.
async fn home_shelves_data(
    state: &AppState,
    config: &Config,
    media_index: &[Media],
) -> (Vec<HomeShelfItem>, Vec<HomeShelfItem>) {
    let (
        continue_watching,
        watched_paths,
        hidden_paths,
        last_activity,
    ) = state
        .db
        .lock()
        .ok()
        .and_then(|connection| {
            let mut statement = connection
                .prepare("SELECT media_key, watched, hidden_from_continue, updated_at FROM watch_progress WHERE user_id = ?1")
                .ok()?;
            let rows = statement
                .query_map([USER_ID], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, bool>(1)?,
                        row.get::<_, bool>(2)?,
                        row.get::<_, i64>(3)?,
                    ))
                })
                .ok()?;
            let mut continue_watching = Vec::new();
            let mut watched_paths = std::collections::HashSet::new();
            let mut hidden_paths = std::collections::HashSet::new();
            let mut last_activity = std::collections::HashMap::new();
            for row in rows.filter_map(Result::ok) {
                let (path, watched, hidden, updated_at) = row;
                if watched {
                    watched_paths.insert(path.clone());
                }
                if hidden {
                    hidden_paths.insert(path);
                    continue;
                }
                last_activity.insert(path.clone(), updated_at);
                if !watched {
                    continue_watching.push((path, updated_at));
                }
            }
            Some((
                continue_watching,
                watched_paths,
                hidden_paths,
                last_activity,
            ))
        })
        .unwrap_or_default();
    let mut tv_episode_paths = std::collections::HashSet::new();
    for library in config
        .libraries
        .iter()
        .filter(|library| library.enabled && library.kind == "tv")
    {
        for root in &library.folders {
            for media in media_index.iter() {
                let Ok(relative) = media.path.strip_prefix(root) else {
                    continue;
                };
                if tv_episode_info(root, &media.path).is_some() {
                    tv_episode_paths.insert(relative.to_string_lossy().into_owned());
                }
            }
        }
    }
    let mut continue_candidates = next_tv_episode_paths(
        &config.libraries,
        media_index,
        &watched_paths,
        &hidden_paths,
        &last_activity,
    );
    for (path, updated_at) in continue_watching {
        if !tv_episode_paths.contains(&path) {
            continue_candidates.push((path, updated_at));
        }
    }
    let continue_paths = ordered_continue_paths(continue_candidates);
    let mut continue_items = Vec::new();
    for path in continue_paths {
        let Some((library_index, root, media)) = config
            .libraries
            .iter()
            .enumerate()
            .find_map(|(index, library)| {
                if !library.enabled || !library.show_continue_watching {
                    return None;
                }
                library.folders.iter().find_map(|root| {
                    media_index
                        .iter()
                        .find(|media| {
                            media
                                .path
                                .strip_prefix(root)
                                .ok()
                                .is_some_and(|relative| relative.to_string_lossy() == path)
                        })
                        .map(|media| (index, root.clone(), media.clone()))
                })
            })
        else {
            continue;
        };
        continue_items.push(HomeShelfItem {
            media,
            library_index,
            root,
        });
    }
    let mut recent_items = Vec::new();
    for media in media_index.iter() {
        if recent_items.len() >= crate::harbinger::WEB_HOME_SHELF_LIMIT {
            break;
        }
        let Some((library_index, root)) = config
            .libraries
            .iter()
            .enumerate()
            .find_map(|(index, library)| {
                if !library.enabled || !library.show_recently_added {
                    return None;
                }
                library
                    .folders
                    .iter()
                    .find(|folder| media.path.starts_with(folder))
                    .map(|folder| (index, folder.clone()))
            })
        else {
            continue;
        };
        recent_items.push(HomeShelfItem {
            media: media.clone(),
            library_index,
            root,
        });
    }
    (continue_items, recent_items)
}

pub(crate) fn ordered_continue_paths(mut candidates: Vec<(String, i64)>) -> Vec<String> {
    candidates.sort_by(|(left_path, left_time), (right_path, right_time)| {
        right_time
            .cmp(left_time)
            .then_with(|| left_path.cmp(right_path))
    });
    let mut seen = std::collections::HashSet::new();
    candidates
        .into_iter()
        .filter_map(|(path, _)| seen.insert(path.clone()).then_some(path))
        .take(crate::harbinger::WEB_HOME_SHELF_LIMIT)
        .collect()
}

/// Home "Continue listening", "Continue series", and "Continue reading"
/// shelves. Video continue-watching resolves through the media snapshot in
/// `home_shelves_data`; books and audiobooks live in separate catalogs and
/// tables, but the same rules apply: the viewer's own progress, each
/// library's `show_continue_watching` toggle, most recently active first,
/// and — like the rest of the home data — never block on a cold catalog
/// build (@rules.harbinger.no_request_storms). ABS Continue Series shares the
/// same computation as the ABS-compatible personalized shelves.
fn home_book_continue_shelves(
    state: &AppState,
    config: &Config,
    user_id: &str,
) -> (
    Vec<serde_json::Value>,
    Vec<serde_json::Value>,
    Vec<serde_json::Value>,
) {
    let show_continue = |index: usize| {
        config
            .libraries
            .get(index)
            .is_some_and(|library| library.enabled && library.show_continue_watching)
    };

    // Continue listening: ABS progress rows share watch_progress with the
    // video rows; audiobook media keys are stable item ids (`li_...`).
    let mut listening = Vec::new();
    let mut continue_series = Vec::new();
    if let Some(catalog) = crate::audiobookshelf::catalog::Catalog::cached(state) {
        let progress = state
            .db
            .lock()
            .ok()
            .map(|db| crate::progress::index_map(&db, user_id))
            .unwrap_or_default();
        let mut rows = progress
            .iter()
            .filter_map(|(item_id, saved)| {
                (item_id.starts_with("li_")
                    && !saved.watched
                    && !saved.hidden_from_continue
                    && saved.position_ms > 0)
                    .then_some((
                        item_id.clone(),
                        (saved.position_ms, saved.duration_ms, saved.updated_at),
                    ))
            })
            .collect::<Vec<_>>();
        rows.sort_by(|left, right| {
            right.1.2.cmp(&left.1.2).then_with(|| left.0.cmp(&right.0))
        });
        for (item_id, (position, duration, _)) in
            rows.into_iter().take(crate::harbinger::WEB_HOME_SHELF_LIMIT)
        {
            let Some(item) = catalog.find_item(&item_id) else {
                continue;
            };
            let Some(source) = catalog.item_library(item) else {
                continue;
            };
            if !show_continue(source.source_index) {
                continue;
            }
            listening.push(audiobook_home_card_json(
                state,
                item,
                source,
                (position, duration, false),
            ));
            if listening.len() >= crate::harbinger::WEB_HOME_SHELF_LIMIT {
                break;
            }
        }

        let hidden_series = crate::audiobookshelf::api::hidden_series_values(state, user_id)
            .into_iter()
            .collect::<std::collections::HashSet<_>>();
        for book in crate::audiobookshelf::api::continue_series_books(
            &catalog,
            config,
            &progress,
            &hidden_series,
            None,
            crate::harbinger::WEB_HOME_SHELF_LIMIT,
        ) {
            continue_series.push(audiobook_home_card_json(
                state,
                book.item,
                book.library,
                (
                    book.progress.position_ms,
                    book.progress.duration_ms,
                    book.progress.watched,
                ),
            ));
            if continue_series.len() >= crate::harbinger::WEB_HOME_SHELF_LIMIT {
                break;
            }
        }
    }

    // Continue reading: watch_progress is the shared index keyed by item id,
    // and a work can have several editions — group by work and order by the
    // most recent activity across its editions. Rows that are not books fall
    // out at the catalog membership check below.
    let mut reading = Vec::new();
    if let Some(catalog) = crate::books::catalog::Catalog::cached(state) {
        let mut rows = state
            .db
            .lock()
            .ok()
            .and_then(|db| {
                let mut statement = db
                    .prepare(
                        "SELECT media_key, updated_at FROM watch_progress
                          WHERE user_id = ?1 AND watched = 0
                            AND percent > 0 AND hidden_from_continue = 0",
                    )
                    .ok()?;
                let rows = statement
                    .query_map([user_id], |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
                    })
                    .ok()?;
                Some(rows.filter_map(Result::ok).collect::<Vec<_>>())
            })
            .unwrap_or_default();
        rows.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));
        let mut works: Vec<(Vec<&crate::books::catalog::Book>, i64)> = Vec::new();
        let mut seen_works = std::collections::HashSet::new();
        for (book_key, updated_at) in rows {
            let Some(book) = catalog.books.iter().find(|book| book.key == book_key) else {
                continue;
            };
            if !seen_works.insert(book.work_group) {
                continue;
            }
            let editions = catalog.editions_of(book);
            if !editions
                .iter()
                .any(|edition| show_continue(edition.library_index))
            {
                continue;
            }
            works.push((editions, updated_at));
        }
        let progress = crate::books::progress::progress_map(state, user_id);
        for (editions, _) in works
            .into_iter()
            .take(crate::harbinger::WEB_HOME_SHELF_LIMIT)
        {
            let book = crate::books::api::display_edition(&editions);
            let mut card = crate::books::api::work_card_json(state, &progress, &editions);
            // Open the reader at the saved position instead of the overview:
            // the reader auto-resumes without an explicit position, but a
            // direct link keeps "Continue reading" honest on a cold load.
            if let Some(saved) = crate::books::api::work_progress(&progress, &editions) {
                card["href"] = serde_json::json!(book.href_char(
                    Some(saved.chapter),
                    Some(saved.char_offset)
                ));
            }
            reading.push(card);
        }
    }

    (listening, reading, continue_series)
}

pub(crate) fn web_title_sort_key(title: &str) -> String {
    let title = title.trim();
    let sortable = title
        .get(..4)
        .filter(|prefix| prefix.eq_ignore_ascii_case("the "))
        .map(|_| &title[4..])
        .unwrap_or(title);
    sortable.to_lowercase()
}

/// `GET /api/web/search?query=` — the navbar's live search results as JSON
/// cards (movies, TV episodes, books, audiobooks) for the SPA renderer.
pub(crate) async fn api_web_search(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<WebSearchQuery>,
) -> Response {
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let metadata_by_library = config
        .libraries
        .iter()
        .enumerate()
        .map(|(index, _)| plex_section_metadata(&state, index + 1))
        .collect::<Vec<_>>();
    let media = media_snapshot(&state);
    let user_id = crate::books::progress::web_user_id(&state, &headers);
    let query_text = query.query.as_deref().unwrap_or_default().trim();
    let results = if query_text.is_empty() {
        Vec::new()
    } else {
        web_api_search_results(
            &state,
            &config,
            &media[..],
            &metadata_by_library,
            &user_id,
            query_text,
        )
        .await
    };
    Json(serde_json::json!({ "query": query_text, "results": results })).into_response()
}

/// One audiobook item matches a lowercase search needle. Shared by the web
/// search and the OPDS search feed.
pub(crate) fn audiobook_item_matches(item: &crate::audiobookshelf::catalog::Item, needle: &str) -> bool {
    let title = item.metadata.title.as_deref().unwrap_or(&item.title);
    let contains = |value: &str| value.to_lowercase().contains(needle);
    contains(title)
        || contains(&item.title)
        || contains(&item.author)
        || contains(&item.rel_path)
        || item.metadata.authors.iter().any(|value| contains(value))
        || item.metadata.narrators.iter().any(|value| contains(value))
        || item.metadata.series.iter().any(|value| contains(value))
}

/// The number of thumbnails a home library card layers "like a hand of
/// index and configuration, the library folder root that contains it, and
/// its section metadata.
struct SearchMatch<'a> {
    media: &'a Media,
    library_index: usize,
    library: &'a ConfigLibrary,
    root: &'a PathBuf,
    metadata: Option<&'a serde_json::Value>,
}

/// The one video search path for both search surfaces: media from every
/// enabled library sorted by title, deduplicated by canonical path, matched
/// on title or original title, and TV episodes collapsed so a double episode
/// never shows twice (@rules.harbinger.search_media,
/// @rules.harbinger.no_doubles). `seen_paths` belongs to the caller so the
/// JSON surface keeps deduplicating its audiobook results against the same
/// canonical paths. `canonical_paths` is the caller's batch-resolved map
/// (path -> canonical path): resolving it here would run one blocking
/// `canonicalize` per item on the request path
/// (@rules.harbinger.no_request_storms).
fn search_media_matches<'a>(
    canonical_paths: &HashMap<std::path::PathBuf, std::path::PathBuf>,
    libraries: &'a [ConfigLibrary],
    metadata_by_library: &'a [Arc<HashMap<String, serde_json::Value>>],
    media_index: &'a [Media],
    needle: &str,
    seen_paths: &mut std::collections::HashSet<std::path::PathBuf>,
) -> Vec<SearchMatch<'a>> {
    let mut matches = Vec::new();
    let mut seen_episodes = std::collections::HashSet::new();
    let mut searchable_media = media_index.iter().collect::<Vec<_>>();
    searchable_media.sort_by_key(|media| web_title_sort_key(&media.title));
    for media in searchable_media {
        let Some((library_index, library, root)) =
            libraries.iter().enumerate().find_map(|(index, library)| {
                if !library.enabled {
                    return None;
                }
                let root = library
                    .folders
                    .iter()
                    .find(|root| media.path.starts_with(*root))?;
                media_in_library(media, library).then_some((index, library, root))
            })
        else {
            continue;
        };
        let canonical_path = canonical_paths
            .get(&media.path)
            .cloned()
            .unwrap_or_else(|| media.path.clone());
        if !seen_paths.insert(canonical_path) {
            continue;
        }
        let metadata = metadata_by_library
            .get(library_index)
            .and_then(|items| items.get(&media.id));
        let title = metadata
            .and_then(|item| item.get("title").or_else(|| item.get("name")))
            .and_then(serde_json::Value::as_str)
            .unwrap_or(&media.title);
        let original_title_matches = metadata
            .and_then(|item| item.get("originalTitle"))
            .and_then(serde_json::Value::as_str)
            .is_some_and(|title| title.to_lowercase().contains(needle));
        if !title.to_lowercase().contains(needle) && !original_title_matches {
            continue;
        }
        if library.kind == "tv" {
            if let Some(episode) = tv_episode_info(root, &media.path) {
                let show = media
                    .path
                    .strip_prefix(root)
                    .ok()
                    .and_then(|path| path.components().next())
                    .map(|part| part.as_os_str().to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                if !seen_episodes.insert((library_index, show, episode.season, episode.episode)) {
                    continue;
                }
            }
        }
        matches.push(SearchMatch {
            media,
            library_index,
            library,
            root,
            metadata,
        });
    }
    matches
}

/// The number of thumbnails a home library card layers "like a hand of
/// cards". Bounded on purpose: the home page must never fan out per-item
/// work (`@rules.harbinger.no_request_storms`).
pub(crate) const HOME_LIBRARY_COVERS: usize = 3;

pub(crate) struct LibraryArtwork {
    pub(crate) covers: Vec<String>,
    pub(crate) cache_keys: Vec<String>,
}

impl LibraryArtwork {
    fn new(covers: Vec<String>) -> Self {
        let cache_keys = covers.clone();
        Self { covers, cache_keys }
    }
}

pub(crate) async fn library_artwork(
    state: &AppState,
    library: &ConfigLibrary,
    index: usize,
) -> Option<LibraryArtwork> {
    let media_index = media_snapshot(state);
    let in_library = |media: &Media| media_in_library(media, library);
    // Books and audiobooks live in their own catalogs, not the media
    // snapshot, so their home cards need the catalog covers. Read the
    // cached catalogs only — the home page must never wait for a cold
    // catalog build (@rules.harbinger.no_request_storms).
    if crate::harbinger::is_book_library(&library.kind) {
        let Some(catalog) = crate::books::catalog::Catalog::cached(state) else {
            return None;
        };
        return Some(LibraryArtwork::new(
            catalog
                .books
                .iter()
                .filter(|book| book.library_index == index && book.cover_path.is_some())
                .take(HOME_LIBRARY_COVERS)
                .filter_map(|book| book.cover_url())
                .collect(),
        ));
    }
    if crate::harbinger::is_audiobook_library(&library.kind) {
        let Some(catalog) = crate::audiobookshelf::catalog::Catalog::cached(state) else {
            return None;
        };
        return Some(LibraryArtwork::new(
            catalog
                .libraries
                .iter()
                .find(|source| source.source_index == index)
                .map(|source| {
                    source
                        .items
                        .iter()
                        .filter(|item| item.cover_version.is_some())
                        .take(HOME_LIBRARY_COVERS)
                        .map(|item| {
                            item_artwork_url_with_version(&item.id, "cover", item.cover_version)
                        })
                        .collect()
                })
                .unwrap_or_default(),
        ));
    }
    if crate::harbinger::images::is_image_library(&library.kind) || library.kind == "other" {
        // Photos have no sidecar covers: their generated per-item
        // thumbnails (the same route the grid scrolls through) are the
        // library's art. "Other" libraries carry no metadata at all.
        return Some(LibraryArtwork::new(
            media_index
                .iter()
                .filter(|media| in_library(media))
                .take(HOME_LIBRARY_COVERS)
                .map(|media| media_cover_url(&media.id))
                .collect(),
        ));
    }
    let root = library.folders.first()?;
    let config_mode = state
        .config
        .lock()
        .ok()
        .is_some_and(|config| config.metadata_storage == "config");
    let mut covers = Vec::new();
    let mut cache_keys = Vec::new();
    for media in media_index.iter().filter(|media| in_library(media)) {
        if covers.len() >= HOME_LIBRARY_COVERS {
            break;
        }
        let group_path = metadata_group_path(root, &media.path, &library.kind);
        let parent = if group_path.is_file() {
            group_path.parent().unwrap_or(root)
        } else {
            group_path.as_path()
        };
        let key = group_object_key(index + 1, &library.kind, root, &group_path, media);
        let config_dir = config_object_dir(state, &key);
        let media_dir = parent.join(".hbgr");
        let mut paths = [config_dir.join("cover.jpg"), media_dir.join("cover.jpg")];
        if !config_mode {
            paths.reverse();
        }
        let Some(cover_path) = paths.iter().find(|path| path.is_file()) else {
            continue;
        };
        // The item id resolves the same group sidecar through
        // /api/artwork/media/<mid>/<kind> (@rules.harbinger.media_artwork_ids).
        let cover = if library.kind == "tv" {
            group_artwork_url(&media.id, "cover")
        } else {
            media_cover_url(&media.id)
        };
        let cache_key = if library.kind == "tv" {
            tv_show_id(index + 1, root, media)
        } else {
            cover.clone()
        };
        covers.push(cover);
        cache_keys.push(cache_key);
        let _ = cover_path;
    }
    Some(LibraryArtwork { covers, cache_keys })
}

pub(crate) fn library_page_bounds(total: usize, offset: usize) -> (std::ops::Range<usize>, bool) {
    let start = offset.min(total);
    let end = (start + WEB_LIBRARY_PAGE_SIZE).min(total);
    (start..end, end < total)
}

fn media_for_item_id(state: &AppState, id: &str) -> Option<(usize, usize, PathBuf, Media)> {
    let config = state.config.lock().ok()?.clone();
    let media_index = media_snapshot(state);
    for (library_index, library) in config.libraries.iter().enumerate() {
        let Some(media) = media_index.iter().find(|media| {
            (crate::media_store::short_id(&media.id) == id || media.id == id)
                && media_in_library(media, library)
        }) else {
            continue;
        };
        let folder_index = library
            .folders
            .iter()
            .position(|root| media.path.starts_with(root))?;
        return Some((
            library_index,
            folder_index,
            library.folders[folder_index].clone(),
            media.clone(),
        ));
    }
    None
}

/// Resolve a video/image media item by its 7-char navigation id or full id.
pub(crate) fn media_for_nav_id(state: &AppState, id: &str) -> Option<Media> {
    media_snapshot(state)
        .iter()
        .find(|media| {
            media.id == id || crate::media_store::short_id(&media.id) == id
        })
        .cloned()
}

/// A video/image item resolved together with its library and relative path.
struct WebMediaAddress {
    library: usize,
    root: PathBuf,
    relative: PathBuf,
}

fn video_media_address(state: &AppState, id: &str) -> Option<WebMediaAddress> {
    let media = media_for_nav_id(state, id)?;
    let (library_id, library) = media_library(state, &media)?;
    let folder = library
        .folders
        .iter()
        .position(|folder| media.path.starts_with(folder))?;
    let root = library.folders[folder].clone();
    let relative = media.path.strip_prefix(&root).ok()?.to_path_buf();
    Some(WebMediaAddress {
        library: library_id - 1,
        root,
        relative,
    })
}

/// Resolve a show page id to the show's library and folder. Episode ids (any
/// indexed episode of the show) keep working for old links, and the stable
/// show id emitted by cards and the show page resolves directly
/// (@rules.harbinger.media_artwork_ids).
fn web_tv_show_address(state: &AppState, id: &str) -> Option<WebMediaAddress> {
    if let Some(address) = video_media_address(state, id) {
        let media = media_for_nav_id(state, id)?;
        let show_directory =
            crate::harbinger::metadata_records::show_directory_for_media(&address.root, &media.path)?;
        let relative = show_directory.strip_prefix(&address.root).ok()?.to_path_buf();
        return Some(WebMediaAddress {
            library: address.library,
            root: address.root,
            relative,
        });
    }
    // Show ids are derived from the library section and the show folder.
    let libraries = state.config.lock().ok()?.libraries.clone();
    let media = media_snapshot(state);
    let mut seen = std::collections::HashSet::new();
    for (index, library) in libraries.iter().enumerate() {
        if library.kind != "tv" {
            continue;
        }
        for root in &library.folders {
            for item in media.iter().filter(|media| media.path.starts_with(root)) {
                let Some(show_directory) =
                    crate::harbinger::metadata_records::show_directory_for_media(root, &item.path)
                else {
                    continue;
                };
                if !seen.insert(show_directory.clone()) {
                    continue;
                }
                let Ok(relative) = show_directory.strip_prefix(root) else {
                    continue;
                };
                if crate::harbinger::metadata_records::show_id_for(index + 1, relative) == id {
                    return Some(WebMediaAddress {
                        library: index,
                        root: root.clone(),
                        relative: relative.to_path_buf(),
                    });
                }
            }
        }
    }
    None
}

/// Resolve an audiobook item id (7-char nav id or full stable id) together with
/// its library/folder and library root.
async fn audiobook_item_for_id(
    state: &AppState,
    id: &str,
) -> Option<(
    crate::audiobookshelf::catalog::Item,
    usize,
    usize,
    PathBuf,
)> {
    let catalog = crate::audiobookshelf::catalog::Catalog::load_async(state).await;
    let item = catalog.find_item(id)?.clone();
    let library = catalog.item_library(&item)?;
    let folder = library
        .folders
        .iter()
        .position(|folder| item.path.starts_with(std::path::Path::new(&folder.full_path)))
        .unwrap_or(0);
    let root = library
        .folders
        .get(folder)
        .map(|folder| PathBuf::from(&folder.full_path))
        .unwrap_or_default();
    Some((item, library.source_index, folder, root))
}

/// The `watch_progress.media_key` for an item addressed by id: the library
/// relative path for video/images, the item id for audiobooks — the same keys
/// the server already writes.
async fn web_progress_key_for_id(state: &AppState, id: &str) -> Option<String> {
    if let Some(address) = video_media_address(state, id) {
        return Some(address.relative.to_string_lossy().into_owned());
    }
    audiobook_item_for_id(state, id)
        .await
        .map(|(item, ..)| item.id)
}

/// The sidecar directory holding one video item's `progress.json`: the item's
/// object directory in the active storage mode, keyed by the same media_key
/// the progress index uses (`@rules.harbinger.media_progress_portable`).
pub(crate) fn video_progress_dir(
    state: &AppState,
    media_path: &std::path::Path,
    media_key: &str,
) -> PathBuf {
    let config_dir = state
        .config_path
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."));
    let storage = if crate::harbinger::metadata_records::config_mode(state) {
        "config"
    } else {
        "media"
    };
    crate::media_store::object_dir(config_dir, storage, media_path, media_key)
}

/// Resolve a nav id to its progress target: the item's sidecar directory and
/// its index key. Video items resolve through their media address (the key is
/// the library-relative path); audiobooks through their catalog (the key is
/// the item id).
pub(crate) async fn progress_target(state: &AppState, id: &str) -> Option<(PathBuf, String)> {
    if let Some(address) = video_media_address(state, id) {
        let media_key = address.relative.to_string_lossy().into_owned();
        let dir = video_progress_dir(state, &address.root.join(&address.relative), &media_key);
        return Some((dir, media_key));
    }
    if let Some((item, ..)) = audiobook_item_for_id(state, id).await {
        let dir = crate::audiobookshelf::catalog::item_sidecar_dir(state, 0, &item);
        return Some((dir, item.id.clone()));
    }
    None
}

/// Schedules the gated library metadata scan when a media item is opened
/// without stored metadata, so a visit alone recovers it (@rules.harbinger
/// .interactive_priority: the visit never waits on the scan).
fn schedule_missing_metadata_scan(
    state: &AppState,
    library_index: usize,
    root: &std::path::Path,
    media: &Media,
) {
    let Ok(config) = state.config.lock() else {
        return;
    };
    let Some(library) = config.libraries.get(library_index) else {
        return;
    };
    if !is_metadata_library(&library.kind) {
        return;
    }
    let kind = library.kind.clone();
    drop(config);
    let root = root.to_path_buf();
    let group_path = metadata_group_path(&root, &media.path, &kind);
    let media_key = database_media_key(library_index + 1, &media.id);
    if read_metadata_sidecar(state, &media_key, &group_path).is_some() {
        return;
    }
    info!(
        library_id = library_index,
        media_id = %media.id,
        "item opened without stored metadata; scheduling a metadata scan"
    );
    crate::plex::api::schedule_artwork_metadata_scan(state, library_index);
}

pub(crate) async fn web_subtitle(
    State(s): State<AppState>,
    Query(query): Query<WebPath>,
) -> Response {
    let Some(id) = query
        .id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(media) = media_for_nav_id(&s, id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if let Some(language) = query
        .translated
        .as_deref()
        .map(str::trim)
        .filter(|language| !language.is_empty())
    {
        let language = language.to_ascii_lowercase();
        if language.len() != 2 || isolang::Language::from_639_1(&language).is_none() {
            return StatusCode::BAD_REQUEST.into_response();
        }
        for extension in ["srt", "vtt", "ass"] {
            let path = configured_single_subtitle_path(&s, &media, &language, extension);
            let Ok(contents) = tokio::fs::read_to_string(&path).await else {
                continue;
            };
            let vtt = match extension {
                "vtt" => contents,
                "srt" => srt_to_vtt(&contents),
                "ass" => ass_to_vtt(&contents),
                _ => continue,
            };
            return ([(header::CONTENT_TYPE, "text/vtt; charset=utf-8")], vtt).into_response();
        }
        return StatusCode::NOT_FOUND.into_response();
    }
    if query.bilingual.unwrap_or(false) {
        let languages = s.config.lock().ok().and_then(|config| {
            config.bilingual_subtitles_enabled.then(|| {
                (
                    config.subtitle_language_primary.clone(),
                    config.subtitle_language_secondary.clone(),
                )
            })
        });
        let Some((first, second)) = languages else {
            return StatusCode::NOT_FOUND.into_response();
        };
        return translated_subtitle_stream_response(&s, &media, &first, &second, "vtt").await;
    }
    let Some(stream_id) = query.stream.map(|stream| stream as u64) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    // Provider-downloaded subtitles are addressed by their stable stream id
    // like every other source, with their timing correction applied at
    // delivery (@rules.subtitles.sync_correction).
    let downloaded = s
        .db
        .lock()
        .ok()
        .and_then(|db| {
            crate::harbinger::subtitle_provider::downloaded_subtitle_for_stream(&db, stream_id)
        })
        .filter(|stored| stored.media_id == media.id);
    if let Some(stored) = downloaded {
        let config_dir = s
            .config_path
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .to_path_buf();
        let path =
            crate::harbinger::subtitle_provider::downloaded_subtitle_path(&config_dir, &stored);
        let Ok(bytes) = tokio::fs::read(&path).await else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let text = if stored.timing.is_identity() {
            text
        } else {
            crate::harbinger::subtitle_provider::retime_subtitle(
                &text,
                &stored.format,
                &stored.timing,
            )
            .unwrap_or(text)
        };
        let vtt = match stored.format.as_str() {
            "vtt" => text,
            "srt" => srt_to_vtt(&text),
            "ass" | "ssa" => ass_to_vtt(&text),
            _ => return StatusCode::NOT_FOUND.into_response(),
        };
        return ([(header::CONTENT_TYPE, "text/vtt; charset=utf-8")], vtt).into_response();
    }
    // External subtitle files are addressed by their stable subtitle stream
    // id, not by a file path (@rules.harbinger.media_artwork_ids).
    for path in external_subtitle_files(&media.path).await {
        if plex_external_subtitle_id(&media, &path) != stream_id {
            continue;
        }
        let Ok(contents) = tokio::fs::read_to_string(&path).await else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let vtt = match extension.as_str() {
            "vtt" => contents,
            "srt" => srt_to_vtt(&contents),
            "ass" => ass_to_vtt(&contents),
            _ => return StatusCode::NOT_FOUND.into_response(),
        };
        return ([(header::CONTENT_TYPE, "text/vtt; charset=utf-8")], vtt).into_response();
    }
    match embedded_subtitle_source(&s, &media, stream_id).await {
        Ok((srt, _language)) => (
            [(header::CONTENT_TYPE, "text/vtt; charset=utf-8")],
            srt_to_vtt(&srt),
        )
            .into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(Deserialize)]
pub(crate) struct WebSubtitleDownloadRequest {
    pub(crate) id: String,
    pub(crate) token: String,
}

/// Subtitle search for the web player. The same shared provider service the
/// Plex routes use (@rules.subtitles.search_sources, @rules.harbinger.dry).
pub(crate) async fn web_subtitle_search(
    State(state): State<AppState>,
    Query(query): Query<BTreeMap<String, String>>,
) -> Response {
    let Some(id) = query
        .get("id")
        .map(String::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty())
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(media) = media_for_nav_id(&state, id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let settings = crate::harbinger::subtitle_provider::subtitle_provider_settings(&state);
    if !settings.available() {
        // The UI distinguishes "this server cannot search" from "no matches"
        // (@rules.subtitles.provider_status).
        return Json(serde_json::json!({
            "available": false,
            "message": "Subtitle search needs a claimed Plex server or an OpenSubtitles API key saved in Settings."
        }))
        .into_response();
    }
    let Some(mut request) =
        crate::harbinger::subtitle_provider::subtitle_search_context(&state, &media).await
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let language = query
        .get("language")
        .map(|language| language.trim().to_ascii_lowercase())
        .filter(|language| !language.is_empty())
        .or_else(|| {
            state
                .config
                .lock()
                .ok()
                .map(|config| config.subtitle_language_primary.clone())
        })
        .unwrap_or_else(|| "en".to_owned());
    request.languages = vec![language];
    let client = crate::http::client();
    let outcome =
        crate::harbinger::subtitle_provider::search_subtitle_candidates(&client, &settings, &request)
            .await;
    let results = crate::harbinger::subtitle_provider::cache_search_candidates(outcome.candidates)
        .iter()
        .map(|(token, candidate)| {
            let provider_title = if candidate.provider == "plex" {
                "Plex"
            } else {
                "OpenSubtitles"
            };
            serde_json::json!({
                "token": token,
                "streamId": crate::harbinger::subtitle_provider::subtitle_stream_id(
                    &media.id, &candidate.provider, &candidate.id
                ),
                "label": format!(
                    "Downloaded: {} ({provider_title})",
                    plex_language(&candidate.language).1
                ),
                "language": candidate.language,
                "release": candidate.release,
                "score": candidate.score.round() as i64,
                "perfectMatch": candidate.hash_matched,
                "hearingImpaired": candidate.hearing_impaired,
                "format": candidate.format,
            })
        })
        .collect::<Vec<_>>();
    Json(serde_json::json!({
        "available": true,
        "warnings": outcome.warnings,
        "results": results,
    }))
    .into_response()
}

/// Start a subtitle download chosen in the web player. The download runs in
/// the background as it does for Plex clients; the dialog polls the status
/// route until the record lands (@rules.subtitles.download_selection).
pub(crate) async fn web_subtitle_download(
    State(state): State<AppState>,
    Json(request): Json<WebSubtitleDownloadRequest>,
) -> Response {
    let Some(media) = media_for_nav_id(&state, &request.id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(candidate) =
        crate::harbinger::subtitle_provider::resolve_cached_candidate(&request.token)
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let settings = crate::harbinger::subtitle_provider::subtitle_provider_settings(&state);
    if !settings.available() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let stream_id = crate::harbinger::subtitle_provider::subtitle_stream_id(
        &media.id,
        &candidate.provider,
        &candidate.id,
    );
    let state = state.clone();
    let media = media.clone();
    tokio::spawn(async move {
        match crate::harbinger::subtitle_provider::download_and_store_subtitle(
            &state, &settings, &candidate, &media, true,
        )
        .await
        {
            Ok(stored) => {
                let selection = stored_plex_stream_selection(&state, &media).unwrap_or_default();
                save_plex_stream_selection(
                    &state,
                    &media,
                    PlexStreamSelection {
                        subtitle_stream_id: Some(stored.stream_id),
                        ..selection
                    },
                );
                crate::harbinger::subtitle_provider::apply_delete_on_switch(
                    &state,
                    &media,
                    Some(stored.stream_id),
                );
                let _ = web_subtitle_selection_broadcast()
                    .send((plex_part_id(&media), stored.stream_id));
            }
            Err(error) => {
                warn!(media_id = %media.id, %error, "web subtitle download failed");
            }
        }
    });
    Json(serde_json::json!({ "started": true, "streamId": stream_id })).into_response()
}

/// The download dialog's polling endpoint: whether the downloaded subtitle
/// record has landed, and the track it becomes.
pub(crate) async fn web_subtitle_download_status(
    State(state): State<AppState>,
    Query(query): Query<BTreeMap<String, String>>,
) -> Response {
    let Some(id) = query
        .get("id")
        .map(String::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty())
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(stream_id) = query
        .get("stream")
        .and_then(|stream| stream.parse::<u64>().ok())
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(media) = media_for_nav_id(&state, id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let stored = state
        .db
        .lock()
        .ok()
        .and_then(|db| {
            crate::harbinger::subtitle_provider::downloaded_subtitle_for_stream(&db, stream_id)
        })
        .filter(|stored| stored.media_id == media.id);
    match stored {
        Some(stored) => {
            let provider_title = if stored.provider == "plex" {
                "Plex"
            } else {
                "OpenSubtitles"
            };
            Json(serde_json::json!({
                "done": true,
                "track": {
                    "streamId": stored.stream_id,
                    "label": format!(
                        "Downloaded: {} ({provider_title})",
                        plex_language(&stored.language).1
                    ),
                    "url": web_subtitle_stream_url(&media, stored.stream_id),
                }
            }))
            .into_response()
        }
        None => Json(serde_json::json!({ "done": false })).into_response(),
    }
}

/// First media id inside a group directory. Show, season, and folder
/// artwork is addressed through this stable id rather than the directory
/// path (@rules.harbinger.media_artwork_ids).
fn representative_media_id(
    media_index: &[Media],
    group_directory: &std::path::Path,
) -> Option<String> {
    media_index
        .iter()
        .find(|media| media.path.starts_with(group_directory))
        .map(|media| media.id.clone())
}

/// The 7-char nav id of a folder's preview media file, when the inventory has
/// indexed it. Folder previews play by item id like every other stream
/// (@rules.harbinger.media_artwork_ids).
fn preview_media_id(
    media_index: &[Media],
    root: &std::path::Path,
    preview: Option<&std::path::Path>,
) -> Option<String> {
    let preview = preview?;
    let target = root.join(preview);
    media_index
        .iter()
        .find(|media| media.path == target)
        .map(|media| crate::media_store::short_id(&media.id))
}


/// The episode metadata record's effective facts (canonical facts with the
/// file's user overrides applied) for one episode file.
fn tv_episode_metadata(
    state: &AppState,
    path: &std::path::Path,
    episode_info: &TvEpisodeInfo,
) -> Option<serde_json::Value> {
    let media_index = media_snapshot(state);
    let Some(media) = media_index.iter().find(|media| media.path == path) else {
        return None;
    };
    let (section, library) = media_library(state, media)?;
    let library_root = library
        .folders
        .iter()
        .find(|folder| path.starts_with(folder))?;
    let record = metadata_records::read_show_record(
        state,
        section,
        library_root,
        &metadata_records::show_directory_for_media(library_root, path)?,
    )?;
    let episode_record =
        metadata_records::read_episode_record(state, section, library_root, media);
    record
        .episode(episode_info.season, episode_info.episode)
        .map(|fact| {
            metadata_records::episode_metadata_json(
                fact,
                episode_record
                    .as_ref()
                    .and_then(|record| record.overrides.as_ref()),
            )
        })
}

async fn tv_episode_overview(
    state: &AppState,
    root: &std::path::Path,
    relative: &std::path::Path,
) -> Option<String> {
    let path = root.join(relative);
    let episode = tv_episode_info(&root.to_path_buf(), &path)?;
    tv_episode_metadata(state, &path, &episode)
        .and_then(|details| {
            details
                .get("overview")
                .and_then(serde_json::Value::as_str)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        })
}

#[derive(Deserialize)]
pub(crate) struct ArtworkQuery {
    #[serde(alias = "v")]
    version: Option<i64>,
    /// Present on an opened item's own cover: serve the full-size cover
    /// instead of the small grid AVIF
    /// (@rules.harbinger.grid_artwork_small_avif).
    full: Option<String>,
    /// Present on folder-level artwork: a TV show's poster/backdrop comes
    /// from the show's own object directory, never from a representative
    /// episode's still or season poster.
    group: Option<String>,
    /// Present when the shared blur-up renderer requests a tiny placeholder
    /// for this exact artwork URL. The other query flags select the same
    /// cover, group, or full-size source as the normal artwork request.
    placeholder: Option<String>,
}

/// Old artwork URL → canonical `/api/artwork/...` URL, preserving the query
/// string. A page or bookmark emitted before the route moved keeps working;
/// nothing new emits the `/web` form (`@rules.harbinger.media_id_format`).
async fn legacy_web_artwork_redirect(
    Path((id, kind)): Path<(String, String)>,
    RawQuery(query): RawQuery,
) -> Response {
    redirect_artwork(
        "/api/artwork/media",
        &format!("{}/{}", url_encode(&id), kind),
        query,
    )
}

/// Old episode-artwork URL → `/api/artwork/episode/<mid>`.
async fn legacy_web_episode_artwork_redirect(
    Path(id): Path<String>,
    RawQuery(query): RawQuery,
) -> Response {
    redirect_artwork("/api/artwork/episode", &url_encode(&id), query)
}

fn redirect_artwork(prefix: &str, path: &str, query: Option<String>) -> Response {
    let suffix = query
        .filter(|query| !query.is_empty())
        .map(|query| format!("?{query}"))
        .unwrap_or_default();
    Redirect::permanent(&format!("{prefix}/{path}{suffix}")).into_response()
}

/// The single artwork route for every media kind (@rules.harbinger.media_artwork_ids).
/// `:id` is the item's 7-char MID (`@rules.harbinger.media_id_format`): a
/// video media id, a book id, or an audiobook item id, all addressed by
/// `short_id`. A full stable id is still resolved so a legacy link works. A
/// `?v=` version marks the URL immutable for long caching.
pub(crate) async fn web_media_artwork(
    State(state): State<AppState>,
    Path((id, kind)): Path<(String, String)>,
    Query(query): Query<ArtworkQuery>,
) -> Response {
    let versioned = query.version.is_some();
    let full = query.full.is_some();
    let group = query.group.is_some();
    let placeholder = kind == "placeholder" || query.placeholder.is_some();
    // Photo originals and their dedicated blur-up placeholders resolve before
    // the filename switch; neither uses stored cover artwork.
    if placeholder && web_photo_media(&state, &id).is_some() {
        return web_photo_placeholder(&state, &id, versioned).await;
    }
    if kind == "photo" {
        return web_photo_original(&state, &id, versioned).await;
    }
    let filename = match kind.as_str() {
        "cover" | "placeholder" => "cover.jpg",
        "banner" => "banner.jpg",
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    // Video and image-library items use the shared Plex artwork source. A
    // placeholder request keeps the same source/group resolution as its
    // normal cover URL and substitutes a tiny cached AVIF when available.
    if let Some(media) = media_for_nav_id(&state, &id) {
        if placeholder {
            return crate::plex::api::plex_artwork_placeholder(
                &state,
                &media.id,
                filename,
                group,
                full,
            )
            .await;
        }
        // No-cache on the web surface: the frame-cover fallback and the
        // fetched poster share this URL, so a positive cache would keep
        // serving the generated frame grab after metadata lands. Versioned
        // URLs below still get their long cache.
        return crate::plex::api::plex_artwork_with_cache(
            &state,
            &media.id,
            filename,
            0,
            // Web covers are list-surface artwork: prefer the small AVIF
            // (@rules.harbinger.grid_artwork_small_avif). An opened item's
            // own cover asks for the full size (`?full=1`).
            filename == "cover.jpg" && !full,
            group,
        )
        .await;
    }
    if matches!(kind.as_str(), "cover" | "placeholder") {
        // Resolve against an already-built catalog first so an audiobook
        // cover never warms the (slow) ebook catalog, and vice versa; only a
        // cold pair falls back to the normal loaders
        // (@rules.harbinger.interactive_priority).
        if let Some(book) = crate::books::catalog::Catalog::cached(&state)
            .and_then(|catalog| catalog.find_id(&id).cloned())
        {
            return if placeholder {
                crate::books::api::book_cover_placeholder_response(
                    &state, &book, versioned, full,
                )
                .await
            } else {
                crate::books::api::book_cover_response(&state, &book, versioned, full).await
            };
        }
        if let Some(catalog) = crate::audiobookshelf::catalog::Catalog::cached(&state) {
            if let Some(item) = catalog.find_item(&id) {
                let source_index = catalog
                    .item_library(item)
                    .map(|library| library.source_index)
                    .unwrap_or_default();
                return if placeholder {
                    audiobook_item_cover_placeholder(
                        &state, source_index, item, versioned, full,
                    )
                    .await
                } else {
                    audiobook_item_cover(&state, source_index, item, versioned, full).await
                };
            }
        }
        let book_catalog = crate::books::catalog::Catalog::load_async(&state).await;
        if let Some(book) = book_catalog.find_id(&id).cloned() {
            return if placeholder {
                crate::books::api::book_cover_placeholder_response(
                    &state, &book, versioned, full,
                )
                .await
            } else {
                crate::books::api::book_cover_response(&state, &book, versioned, full).await
            };
        }
        let audiobook_catalog = crate::audiobookshelf::catalog::Catalog::load_async(&state).await;
        if let Some(item) = audiobook_catalog.find_item(&id) {
            let source_index = audiobook_catalog
                .item_library(item)
                .map(|library| library.source_index)
                .unwrap_or_default();
            return if placeholder {
                audiobook_item_cover_placeholder(
                    &state, source_index, item, versioned, full,
                )
                .await
            } else {
                audiobook_item_cover(&state, source_index, item, versioned, full).await
            };
        }
    }
    StatusCode::NOT_FOUND.into_response()
}

/// Photo original for the web client. Modern browsers (Chrome, Edge,
/// Safari, Firefox) decode every format an images library indexes natively,
/// so the web client always streams the original file straight from the
/// library folder — never a transcoded copy
/// (`@rules.immich.immich_no_second_copy`). Small generated AVIF
/// thumbnails exist only for grid/cover routes (web grid, Plex `cover.jpg`,
/// Immich thumbnails) — one format, one cache file per photo.
fn web_photo_media(state: &AppState, id: &str) -> Option<Media> {
    // The photo route is addressed by the item's 7-char MID
    // (@rules.harbinger.media_id_format); a legacy full id still resolves.
    let media = media_for_nav_id(state, id)?;
    let (_, library) = media_library(state, &media)?;
    // Photo originals only; a video in an `images` library streams through the
    // video route instead.
    (crate::harbinger::images::is_image_library(&library.kind)
        && crate::harbinger::images::is_image_item(&media.path))
    .then_some(media)
}

pub(crate) async fn web_photo_original(
    state: &AppState,
    id: &str,
    versioned: bool,
) -> Response {
    let Some(media) = web_photo_media(state, id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(bytes) = tokio::fs::read(&media.path).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mime = crate::harbinger::images::image_media_type(&media.path)
        .map(|(_, mime)| mime)
        .unwrap_or("image/jpeg");
    image_response(mime, bytes, if versioned { 31_536_000 } else { 300 })
}

/// Serve the cached source-aspect blur-up placeholder. If FFmpeg cannot
/// decode a source, fall back to the original just as the existing photo
/// thumbnail route does; the client also handles a failed placeholder load.
pub(crate) async fn web_photo_placeholder(
    state: &AppState,
    id: &str,
    versioned: bool,
) -> Response {
    let Some(media) = web_photo_media(state, id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if let Some(bytes) = crate::harbinger::images::cached_image_placeholder(state, &media).await {
        return image_response(
            "image/avif",
            bytes,
            if versioned { 31_536_000 } else { 300 },
        );
    }
    web_photo_original(state, id, versioned).await
}

/// Render a photo EXIF value the way a caption would: `f/1.8`, `1/60 s`,
/// `35 mm`. Whole numbers drop the decimal; sub-second exposures use the
/// 1/N form.
fn photo_exif_label(value: f64, unit: &str, inverse: bool) -> String {
    if !value.is_finite() || value <= 0.0 {
        return String::new();
    }
    if inverse && value < 1.0 {
        return format!("1/{} {}", (1.0 / value).round(), unit);
    }
    if (value - value.round()).abs() < 0.05 {
        format!("{} {}", value.round(), unit)
    } else {
        format!("{:.1} {}", value, unit)
    }
}

/// Stable element id fragment for a label: "Focal length" → "focal-length".
fn slugify_label(label: &str) -> String {
    label
        .split_whitespace()
        .map(|word| word.to_lowercase())
        .collect::<Vec<_>>()
        .join("-")
}

/// Decimal degrees to a readable position: "13.7276° N, 100.5323° E".
fn photo_exif_coordinates(latitude: f64, longitude: f64) -> String {
    let latitude_hemisphere = if latitude < 0.0 { "S" } else { "N" };
    let longitude_hemisphere = if longitude < 0.0 { "W" } else { "E" };
    format!(
        "{:.4}° {latitude_hemisphere}, {:.4}° {longitude_hemisphere}",
        latitude.abs(),
        longitude.abs()
    )
}

/// The altitude in whole metres — shared by the photo panel and the
/// media-info modal so both surfaces report it the same way.
fn photo_altitude_label(meters: f64) -> String {
    format!("{} m", meters.round() as i64)
}

/// ExifTool's depth-of-field formatting: "0.04 m (0.23 - 0.27 m)", with the
/// width deciding the precision (three decimals below 2 cm) and a far limit
/// at or past infinity printing "inf".
fn photo_depth_of_field_label(near: f64, far: f64) -> String {
    if far.is_infinite() {
        return format!("inf ({near:.2} m - inf)");
    }
    let width = far - near;
    if width > 0.0 && width < 0.02 {
        format!("{width:.3} m ({near:.3} - {far:.3} m)")
    } else {
        format!("{width:.2} m ({near:.2} - {far:.2} m)")
    }
}

/// The single ordering implementation for an images library's items: the
/// same comparator the top-level grid sorts with, over the whole library
/// (path-deduped). Returns the sorted items and the batched EXIF index.
/// The grid, the photo view's prev/next, and the date timeline all share it,
/// so "the next item in the sorted results" can never disagree between them.
fn sort_image_media(
    media: &mut [Media],
    image_infos: &std::collections::HashMap<String, crate::harbinger::images::ImageInfo>,
    sort_mode: crate::harbinger::library_sort::LibrarySort,
) {
    crate::harbinger::library_sort::sort_items(media, sort_mode, |item| {
        let info = image_infos.get(&item.id);
        let mut key = crate::harbinger::library_sort::LibrarySortKey::new(
            &item.title,
            None,
            info.map(|info| info.indexed_at).unwrap_or_default(),
            None,
            false,
        )
        .with_size(item.size);
        // A photo's "publication" is its EXIF taken date (full
        // timestamp, not a coarse year).
        if let Some(taken_at) = info.filter(|info| info.taken_at > 0) {
            key.published = taken_at.taken_at;
        }
        key
    });
}

fn sorted_image_library_media(
    state: &AppState,
    library: &ConfigLibrary,
    media_index: &[Media],
    sort_mode: crate::harbinger::library_sort::LibrarySort,
) -> (
    Vec<Media>,
    std::collections::HashMap<String, crate::harbinger::images::ImageInfo>,
) {
    let mut media: Vec<Media> = media_index
        .iter()
        .filter(|item| media_in_library(item, library))
        .cloned()
        .collect();
    let mut seen_paths = std::collections::HashSet::new();
    media.retain(|item| seen_paths.insert(item.path.clone()));
    let ids: Vec<String> = media.iter().map(|item| item.id.clone()).collect();
    let image_infos = crate::harbinger::images::image_info_batch(state, &ids);
    sort_image_media(&mut media, &image_infos, sort_mode);
    (media, image_infos)
}

/// The photo view's navigation sequence: the items directly before/after the
/// current one and a bounded filmstrip window in the library's active grid sort
/// order. Every href is an id-only SPA link; the shared link handler adds the
/// library context (@rules.harbinger.library_context_nav). The filmstrip and
/// arrows deliberately come from this one sorted sequence so they cannot
/// disagree about the order.
fn photo_view_browse(
    state: &AppState,
    library: &ConfigLibrary,
    media_index: &[Media],
    sort_mode: crate::harbinger::library_sort::LibrarySort,
    current_id: &str,
) -> (Option<String>, Option<String>, Vec<serde_json::Value>) {
    let (media, _) = sorted_image_library_media(state, library, media_index, sort_mode);
    let href = |item: &Media| format!("/?id={}", crate::media_store::short_id(&item.id));
    let position = media.iter().position(|item| item.id == current_id);
    let prev = position
        .and_then(|index| index.checked_sub(1))
        .and_then(|index| media.get(index))
        .map(&href);
    let next = position.and_then(|index| media.get(index + 1)).map(&href);
    let filmstrip = position
        .map(|index| {
            // Keep the current photo and four neighbors on either side. This
            // is a bounded request payload, not a whole-library filmstrip.
            let start = index.saturating_sub(4);
            let end = index.saturating_add(5).min(media.len());
            media[start..end]
                .iter()
                .map(|item| {
                    let nav_id = crate::media_store::short_id(&item.id);
                    serde_json::json!({
                        "id": nav_id,
                        "href": format!("/?id={nav_id}"),
                        "thumbUrl": item_artwork_url(&item.id, "cover"),
                        "title": item.title,
                        "video": !crate::harbinger::images::is_image_item(&item.path),
                        "active": item.id == current_id,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    (prev, next, filmstrip)
}

/// Resolve the photo browse sequence for a request. Both the photo viewer and
/// videos inside an images library use this helper, so their arrows, filmstrip,
/// and keyboard navigation share one ordering and library-context implementation.
fn photo_view_browse_for_query(
    state: &AppState,
    query: &WebPath,
    media: &Media,
    media_index: &[Media],
) -> (Option<String>, Option<String>, Vec<serde_json::Value>) {
    let sort_mode = crate::harbinger::library_sort::LibrarySort::parse(query.sort.as_deref());
    let neighbors_library = query
        .library
        .and_then(|index| {
            state
                .config
                .lock()
                .ok()
                .and_then(|config| config.libraries.get(index).cloned())
        })
        .or_else(|| media_library(state, media).map(|(_, library)| library));
    match neighbors_library {
        Some(library) => photo_view_browse(state, &library, media_index, sort_mode, &media.id),
        None => (None, None, Vec::new()),
    }
}

/// One entry per calendar month of material, newest first (the Published
/// grid order). Each carries the grid offset of the month's first item and
/// the month's item count — the count is what lets the client's scrubber draw
/// the month as a band proportional to how much material it holds (the
/// Immich-style timeline), with label/dot thinning done client-side.
fn image_timeline_points(
    media: &[Media],
    image_infos: &std::collections::HashMap<String, crate::harbinger::images::ImageInfo>,
) -> Option<serde_json::Value> {
    use chrono::Datelike;
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun",
        "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    // (year, month, first item index, count) — the grid is sorted newest-first,
    // so months are first encountered newest-first and counts accumulate in
    // order.
    let mut months: Vec<(i32, u32, usize, usize)> = Vec::new();
    for (index, item) in media.iter().enumerate() {
        let Some(taken_at) = image_infos
            .get(&item.id)
            .filter(|info| info.taken_at > 0)
            .map(|info| info.taken_at)
        else {
            continue;
        };
        let Some(date) = chrono::DateTime::from_timestamp(taken_at, 0) else {
            continue;
        };
        let (year, month) = (date.year(), date.month0());
        if let Some(last) = months.last_mut() {
            if last.0 == year && last.1 == month {
                last.3 += 1;
                continue;
            }
        }
        months.push((year, month, index, 1));
    }
    if months.len() < 2 {
        return None;
    }
    let points: Vec<serde_json::Value> = months
        .iter()
        .map(|(year, month, offset, count)| {
            serde_json::json!({
                "year": year,
                "month": month,
                "offset": offset,
                "count": count,
                "label": format!("{} {}", MONTHS[*month as usize], year),
            })
        })
        .collect();
    Some(serde_json::json!(points))
}

/// Stored cover for an audiobook item: sidecar cover first, then a cover
/// extracted from the embedded audio metadata. Missing covers spawn the
/// background extraction and 404 so the client falls back to a placeholder.
/// Shared by the web artwork route and the OPDS cover route.
pub(crate) async fn audiobook_item_cover(
    state: &AppState,
    library_index: usize,
    item: &crate::audiobookshelf::catalog::Item,
    versioned: bool,
    full: bool,
) -> Response {
    let sidecar = crate::audiobookshelf::catalog::item_sidecar_dir(state, library_index, item);
    let cover = crate::audiobookshelf::catalog::existing_cover(item, &sidecar);
    let Some(cover) = cover else {
        crate::audiobookshelf::catalog::spawn_embedded_cover_extraction(
            state.clone(),
            library_index,
            item.clone(),
        );
        return StatusCode::NOT_FOUND.into_response();
    };
    let cache_seconds = if versioned { 31_536_000 } else { 300 };
    // The thumbnail always lives in the item's managed sidecar directory, even
    // when the cover is a read-only folder cover in a media folder that config
    // mode must never write beside (@rules.harbinger.config_storage_read_only).
    // Generation is scheduled in the background and never blocks the request
    // (@rules.harbinger.grid_artwork_small_avif); an opened item's own cover
    // asks for the full size.
    let thumb_path = sidecar.join("thumbnail").join("cover.avif");
    let mut thumb_pending = false;
    if !full {
        if let Some(bytes) =
            crate::harbinger::cover_thumb::cached_cover_thumb_at(&cover, &thumb_path).await
        {
            return image_response("image/avif", bytes, cache_seconds);
        }
        // The thumbnail is pending at this same URL: the full-cover fallback
        // must not be pinned — a long or immutable cache would keep showing
        // the full cover long after the AVIF lands. Cap the fallback so the
        // next load picks up the thumbnail.
        thumb_pending = true;
    }
    match tokio::fs::read(&cover).await {
        Ok(bytes) => {
            let content_type = crate::audiobookshelf::catalog::image_content_type(&cover);
            let served_cache = if thumb_pending {
                cache_seconds.min(300)
            } else {
                cache_seconds
            };
            image_response(content_type, bytes, served_cache)
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Serve an audiobook's tiny blur-up placeholder through the same managed
/// sidecar cache as its 360px thumbnail. A pending placeholder falls back to
/// the normal cover response without waiting for generation.
pub(crate) async fn audiobook_item_cover_placeholder(
    state: &AppState,
    library_index: usize,
    item: &crate::audiobookshelf::catalog::Item,
    versioned: bool,
    full: bool,
) -> Response {
    let sidecar = crate::audiobookshelf::catalog::item_sidecar_dir(state, library_index, item);
    let Some(cover) = crate::audiobookshelf::catalog::existing_cover(item, &sidecar) else {
        return audiobook_item_cover(state, library_index, item, versioned, full).await;
    };
    let placeholder_path = crate::harbinger::cover_thumb::cover_placeholder_path_in(
        &cover,
        &sidecar.join("thumbnail"),
    );
    if let Some(bytes) =
        crate::harbinger::cover_thumb::cached_cover_placeholder_at(&cover, &placeholder_path).await
    {
        let cache_seconds = if versioned { 31_536_000 } else { 300 };
        return image_response("image/avif", bytes, cache_seconds);
    }
    audiobook_item_cover(state, library_index, item, versioned, full).await
}

pub(crate) async fn web_episode_artwork(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Query(query): Query<ArtworkQuery>,
) -> Response {
    // Episode artwork is addressed by the item's 7-char MID
    // (@rules.harbinger.media_id_format); resolve it once and use the
    // internal id with the Plex artwork source, which is keyed by it.
    let Some(media) = media_for_nav_id(&state, &id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some((library_key, library)) = media_library(&state, &media) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(root) = library
        .folders
        .iter()
        .find(|folder| media.path.starts_with(folder))
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if query.placeholder.is_some() {
        return crate::plex::api::plex_artwork_placeholder(
            &state,
            &media.id,
            "cover.jpg",
            false,
            false,
        )
        .await;
    }
    let sidecar_mode = state
        .config
        .lock()
        .is_ok_and(|config| config.metadata_storage == "media");
    if let Some(path) = tv_episode_artwork_path(&state, library_key, root, &media, sidecar_mode) {
        if let Ok(bytes) = tokio::fs::read(path).await {
            return image_response("image/jpeg", bytes, 300);
        }
    }
    plex_artwork(&state, &media.id, "cover.jpg").await
}

pub(crate) fn media_info_location(info: &serde_json::Value) -> Option<(f64, f64)> {
    fn find_location(value: &serde_json::Value) -> Option<String> {
        match value {
            serde_json::Value::Object(object) => {
                for (key, value) in object {
                    if key.eq_ignore_ascii_case("location")
                        || key.eq_ignore_ascii_case("location-eng")
                        || key.eq_ignore_ascii_case("gpsposition")
                    {
                        if let Some(location) = value.as_str() {
                            return Some(location.to_owned());
                        }
                    }
                    if let Some(location) = find_location(value) {
                        return Some(location);
                    }
                }
                None
            }
            serde_json::Value::Array(values) => values.iter().find_map(find_location),
            _ => None,
        }
    }

    fn parse_location(value: &str) -> Option<(f64, f64)> {
        let value = value.trim();
        let mut coordinates = Vec::new();
        let mut start = 0;
        for (index, character) in value.char_indices() {
            if (character == '+' || character == '-') && index > 0 {
                coordinates.push(value[start..index].parse::<f64>().ok()?);
                start = index;
            }
        }
        let end = value.find('/').unwrap_or(value.len());
        coordinates.push(value[start..end].parse::<f64>().ok()?);
        if coordinates.len() < 2 {
            return None;
        }
        let (latitude, longitude) = (coordinates[0], coordinates[1]);
        (latitude.abs() <= 90.0 && longitude.abs() <= 180.0).then_some((latitude, longitude))
    }

    if let Some(location) = find_location(info) {
        if let Some(coordinates) = parse_location(&location) {
            return Some(coordinates);
        }
    }
    let latitude = find_metadata_value(info, &["gpslatitude", "latitude"])
        .and_then(serde_json::Value::as_f64)?;
    let longitude = find_metadata_value(info, &["gpslongitude", "longitude"])
        .and_then(serde_json::Value::as_f64)?;
    let latitude = if video_metadata_text(find_metadata_value(info, &["gpslatituderef"]))
        .is_some_and(|reference| reference.eq_ignore_ascii_case("S"))
    {
        -latitude
    } else {
        latitude
    };
    let longitude = if video_metadata_text(find_metadata_value(info, &["gpslongituderef"]))
        .is_some_and(|reference| reference.eq_ignore_ascii_case("W"))
    {
        -longitude
    } else {
        longitude
    };
    (latitude.abs() <= 90.0 && longitude.abs() <= 180.0).then_some((latitude, longitude))
}

fn media_info_map(latitude: f64, longitude: f64) -> serde_json::Value {
    serde_json::json!({
        "latitude": latitude,
        "longitude": longitude,
    })
}

fn find_metadata_value<'a>(
    value: &'a serde_json::Value,
    keys: &[&str],
) -> Option<&'a serde_json::Value> {
    match value {
        serde_json::Value::Object(object) => {
            for (key, value) in object {
                if keys.iter().any(|wanted| key.eq_ignore_ascii_case(wanted)) {
                    return Some(value);
                }
            }
            object
                .values()
                .find_map(|value| find_metadata_value(value, keys))
        }
        serde_json::Value::Array(values) => values
            .iter()
            .find_map(|value| find_metadata_value(value, keys)),
        _ => None,
    }
}

fn video_metadata_text(value: Option<&serde_json::Value>) -> Option<String> {
    match value? {
        serde_json::Value::String(value) => Some(value.clone()),
        serde_json::Value::Number(value) => Some(value.to_string()),
        serde_json::Value::Bool(value) => Some(value.to_string()),
        _ => None,
    }
}

pub(crate) fn video_photo_metadata(info: &serde_json::Value) -> Option<serde_json::Value> {
    let text = |keys: &[&str]| video_metadata_text(find_metadata_value(info, keys));
    let number = |keys: &[&str]| {
        find_metadata_value(info, keys).and_then(serde_json::Value::as_f64)
    };
    let mut photo = serde_json::Map::new();
    if let Some(value) = text(&["creation_time", "encoded_date", "date_time_original"]) {
        let taken = chrono::DateTime::parse_from_rfc3339(&value)
            .map(|date| date.format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or(value);
        photo.insert("Taken".to_owned(), serde_json::json!(taken));
    }
    let make = text(&["make", "camera_make"]);
    let model = text(&["model", "camera_model"]);
    let camera = match (make, model) {
        (Some(make), Some(model)) => Some(if make == model {
            make
        } else {
            format!("{make} {model}")
        }),
        (make, model) => make.or(model),
    };
    if let Some(camera) = camera {
        photo.insert("Camera".to_owned(), serde_json::json!(camera));
    }
    if let Some(lens) = text(&["lens", "lens_name", "lens_model", "lensmodel"]) {
        photo.insert("Lens".to_owned(), serde_json::json!(lens));
    }
    if let Some(value) = number(&["fnumber", "aperture"]) {
        photo.insert("Aperture".to_owned(), serde_json::json!(format!("f/{value:.1}")));
    } else if let Some(value) = text(&["fnumber", "aperture"]) {
        photo.insert(
            "Aperture".to_owned(),
            serde_json::json!(if value.starts_with("f/") {
                value
            } else {
                format!("f/{value}")
            }),
        );
    }
    if let Some(value) = number(&["exposuretime", "shutter", "shutterspeed"]) {
        let label = photo_exif_label(value, "s", true);
        if !label.is_empty() {
            photo.insert("Shutter".to_owned(), serde_json::json!(label));
        }
    } else if let Some(value) = text(&["exposuretime", "shutter", "shutterspeed"]) {
        photo.insert("Shutter".to_owned(), serde_json::json!(value));
    }
    if let Some(value) = number(&["isospeed", "iso", "photographicsensitivity"]) {
        photo.insert("ISO".to_owned(), serde_json::json!(value.round() as u64));
    } else if let Some(value) = text(&["isospeed", "iso", "photographicsensitivity"]) {
        photo.insert("ISO".to_owned(), serde_json::json!(value));
    }
    if let Some(value) = number(&["focallength", "focal_length", "focallengthmm"]) {
        let label = photo_exif_label(value, "mm", false);
        if !label.is_empty() {
            photo.insert("Focal length".to_owned(), serde_json::json!(label));
        }
    } else if let Some(value) = text(&["focallength", "focal_length", "focallengthmm"]) {
        photo.insert("Focal length".to_owned(), serde_json::json!(value));
    }
    (!photo.is_empty()).then_some(serde_json::Value::Object(photo))
}

fn insert_media_info_location(info: &mut serde_json::Value, raw: &serde_json::Value) {
    if let Some((latitude, longitude)) = media_info_location(raw) {
        info["Map"] = media_info_map(latitude, longitude);
        info["Location"] = serde_json::json!({
            "Position": photo_exif_coordinates(latitude, longitude),
        });
        if let Some(altitude) = find_metadata_value(raw, &["altitude", "gpsaltitude"])
            .and_then(serde_json::Value::as_f64)
        {
            info["Location"]["Altitude"] = serde_json::json!(photo_altitude_label(altitude));
        }
    }
}

pub(crate) fn insert_video_metadata(info: &mut serde_json::Value, raw: &serde_json::Value) {
    insert_media_info_location(info, raw);
    if let Some(video_photo) = video_photo_metadata(raw) {
        let mut photo = info
            .get("Photo")
            .and_then(serde_json::Value::as_object)
            .cloned()
            .unwrap_or_default();
        if let Some(values) = video_photo.as_object() {
            for (key, value) in values {
                photo.entry(key.clone()).or_insert_with(|| value.clone());
            }
        }
        info["Photo"] = serde_json::Value::Object(photo);
    }
}

pub(crate) async fn web_info(State(s): State<AppState>, Query(query): Query<WebPath>) -> Response {
    let Some(id) = query
        .id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let book_catalog = crate::books::catalog::Catalog::load_async(&s).await;
    if let Some(book) = book_catalog.find_id(id).cloned() {
        let files = book_catalog
            .editions_of(&book)
            .iter()
            .map(|edition| {
                serde_json::json!({
                    "Format": edition.format,
                    "Path": edition.path.to_string_lossy(),
                    "Relative": edition.rel_path,
                    "Size": edition.size,
                })
            })
            .collect::<Vec<_>>();
        return Json(serde_json::json!({
            "Title": book.title,
            "Author": book.author,
            "Library": book.library_name,
            "Files": files,
        }))
        .into_response();
    }
    if let Some((item, ..)) = audiobook_item_for_id(&s, id).await {
        let mut info = serde_json::json!({
            "Path": item.path.to_string_lossy(),
            "Relative": item.rel_path,
            "Title": item.title,
            "Author": item.author,
        });
        info["Files"] = serde_json::Value::Array(
            item.audio_files
                .iter()
                .map(|file| {
                    serde_json::json!({
                        "Path": file.path.to_string_lossy(),
                        "Relative": file.rel_path,
                        "Title": file.title,
                    })
                })
                .collect(),
        );
        if let Some(first) = item.audio_files.first() {
            if let Some(mut summary) =
                crate::harbinger::audio_technical_summary(&first.path).await
            {
                if let Some(object) = summary.as_object_mut() {
                    object.insert("File".to_owned(), serde_json::json!(first.rel_path));
                }
                info["Technical"] = summary;
            }
        }
        if info.get("Technical").is_none() {
            if let Some(sidecar) = read_sidecar_info(
                item.path
                    .parent()
                    .unwrap_or(std::path::Path::new(".")),
            )
            .await
            {
                if let Some(technical) = sidecar.get("technical") {
                    info["Technical"] = technical_summary(technical);
                }
            }
        }
        return Json(info).into_response();
    }
    let Some(address) = video_media_address(&s, id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(media) = media_for_nav_id(&s, id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let relative = address.relative;
    let path = media.path.clone();
    let library = s
        .config
        .lock()
        .ok()
        .and_then(|config| config.libraries.get(address.library).cloned());
    let mut info = serde_json::json!({
        "Path": path.to_string_lossy(),
        "Relative": relative.to_string_lossy(),
    });
    if library.as_ref().is_some_and(|library| library.kind == "images") {
        // Photo file info: dimensions, taken date, EXIF camera/exposure
        // data, and the GPS location — no ffprobe involved.
        let media = Some(media.clone());
        info["Title"] = serde_json::json!(path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| relative.to_string_lossy().into_owned()));
        info["Files"] = serde_json::json!([{
            "Path": path.to_string_lossy(),
            "Size": media.as_ref().map(|media| media.size),
            "Format": media.as_ref().map(|media| media.container.clone()),
        }]);
        if let Some(media) = media.as_ref() {
            if let Some(image_info) = s
                .db
                .lock()
                .ok()
                .and_then(|db| crate::harbinger::images::image_info_read(&db, media))
            {
                let exif = &image_info.exif;
                let exif_str = |key: &str| -> Option<String> {
                    exif.get(key).and_then(serde_json::Value::as_str).map(str::to_owned)
                };
                let exif_num = |key: &str| -> Option<f64> {
                    exif.get(key).and_then(serde_json::Value::as_f64)
                };
                let mut photo = serde_json::Map::new();
                if image_info.width > 0 && image_info.height > 0 {
                    photo.insert(
                        "Dimensions".to_owned(),
                        serde_json::json!(format!(
                            "{} × {}",
                            image_info.width, image_info.height
                        )),
                    );
                }
                if image_info.taken_at > 0 {
                    if let Some(taken) =
                        chrono::DateTime::from_timestamp(image_info.taken_at, 0)
                    {
                        photo.insert(
                            "Taken".to_owned(),
                            serde_json::json!(taken.format("%Y-%m-%d %H:%M").to_string()),
                        );
                    }
                }
                if let Some(value) = exif_str("camera") {
                    photo.insert("Camera".to_owned(), serde_json::json!(value));
                }
                if let Some(value) = exif_str("lens") {
                    photo.insert("Lens".to_owned(), serde_json::json!(value));
                }
                if let Some(value) = exif_num("aperture") {
                    photo.insert("Aperture".to_owned(), serde_json::json!(format!("f/{value:.1}")));
                }
                if let Some(value) = exif_num("shutterSeconds") {
                    photo.insert(
                        "Shutter".to_owned(),
                        serde_json::json!(photo_exif_label(value, "s", true)),
                    );
                }
                if let Some(value) = exif_num("iso").filter(|value| *value > 0.0) {
                    photo.insert("ISO".to_owned(), serde_json::json!(value.round()));
                }
                if let Some(value) = exif_num("focalLengthMm") {
                    photo.insert(
                        "Focal length".to_owned(),
                        serde_json::json!(photo_exif_label(value, "mm", false)),
                    );
                }
                // The complete photo record: every fact the indexer captures
                // is reported here, with the same words ExifTool uses.
                let insert_photo_str = |photo: &mut serde_json::Map<String, serde_json::Value>,
                                        label: &str,
                                        key: &str| {
                    if let Some(value) = exif_str(key) {
                        photo.insert(label.to_owned(), serde_json::json!(value));
                    }
                };
                insert_photo_str(&mut photo, "Software", "software");
                insert_photo_str(&mut photo, "Orientation", "orientation");
                insert_photo_str(&mut photo, "Exposure program", "exposureProgram");
                insert_photo_str(&mut photo, "Exposure mode", "exposureMode");
                insert_photo_str(&mut photo, "Metering", "meteringMode");
                insert_photo_str(&mut photo, "White balance", "whiteBalance");
                insert_photo_str(&mut photo, "Flash", "flash");
                insert_photo_str(&mut photo, "Scene type", "sceneType");
                insert_photo_str(&mut photo, "Sensing method", "sensingMethod");
                insert_photo_str(&mut photo, "Custom rendered", "customRendered");
                insert_photo_str(&mut photo, "Contrast", "contrast");
                insert_photo_str(&mut photo, "Saturation", "saturation");
                insert_photo_str(&mut photo, "Sharpness", "sharpness");
                insert_photo_str(&mut photo, "Subject distance range", "subjectDistanceRange");
                insert_photo_str(&mut photo, "Color space", "colorSpace");
                if let Some(value) = exif_num("subjectDistanceMeters") {
                    photo.insert(
                        "Subject distance".to_owned(),
                        serde_json::json!(format!("{value} m")),
                    );
                }
                if let Some(value) = exif_num("digitalZoomRatio") {
                    photo.insert(
                        "Digital zoom".to_owned(),
                        serde_json::json!(format!("{value}")),
                    );
                }
                if let Some(value) = exif_num("exposureBiasEv") {
                    photo.insert(
                        "Exposure compensation".to_owned(),
                        serde_json::json!(format!("{value} EV")),
                    );
                }
                if let Some(value) = exif_num("focalLength35mmMm") {
                    photo.insert(
                        "35mm equivalent".to_owned(),
                        serde_json::json!(photo_exif_label(value, "mm", false)),
                    );
                    if let Some(fov) =
                        crate::harbinger::images::photo_field_of_view_degrees(value)
                    {
                        photo.insert(
                            "Field of view".to_owned(),
                            serde_json::json!(format!("{fov:.1}°")),
                        );
                    }
                }
                // The derived photo facts ExifTool computes, with the same
                // formulas (verified against its output on a Pixel photo):
                // the circle of confusion and hyperfocal distance from the
                // 35mm factor, the depth-of-field limits from the subject
                // distance, and the ISO-100 light value.
                let derived = exif_num("focalLengthMm")
                    .zip(exif_num("focalLength35mmMm"))
                    .and_then(|(focal, focal35)| {
                        crate::harbinger::images::photo_scale_factor_35efl(focal, focal35)
                            .map(|scale| (focal, scale))
                    });
                if let Some((focal, scale)) = derived {
                    let coc = crate::harbinger::images::photo_circle_of_confusion_mm(scale);
                    photo.insert(
                        "Circle of confusion".to_owned(),
                        serde_json::json!(format!("{coc:.3} mm")),
                    );
                    if let Some(aperture) = exif_num("aperture") {
                        let hyperfocal =
                            crate::harbinger::images::photo_hyperfocal_metres(focal, aperture, coc);
                        photo.insert(
                            "Hyperfocal distance".to_owned(),
                            serde_json::json!(format!("{hyperfocal:.2} m")),
                        );
                        if let Some(distance) = exif_num("subjectDistanceMeters") {
                            if let Some((near, far)) = crate::harbinger::images::
                                photo_depth_of_field_metres(focal, aperture, coc, distance)
                            {
                                photo.insert(
                                    "Depth of field".to_owned(),
                                    serde_json::json!(photo_depth_of_field_label(near, far)),
                                );
                            }
                        }
                    }
                }
                if let (Some(aperture), Some(shutter), Some(iso)) = (
                    exif_num("aperture"),
                    exif_num("shutterSeconds"),
                    exif_num("iso"),
                ) {
                    if let Some(light_value) =
                        crate::harbinger::images::photo_light_value(aperture, shutter, iso)
                    {
                        photo.insert(
                            "Light value".to_owned(),
                            serde_json::json!(format!("{light_value:.1}")),
                        );
                    }
                }
                if let Some(direction) = exif_num("gpsImgDirection") {
                    let reference = exif_str("gpsImgDirectionRef")
                        .map(|reference| format!(" ({reference})"))
                        .unwrap_or_default();
                    photo.insert(
                        "GPS direction".to_owned(),
                        serde_json::json!(format!("{direction}°{reference}")),
                    );
                }
                if !photo.is_empty() {
                    info["Photo"] = serde_json::Value::Object(photo);
                }
                let location = match (exif_num("latitude"), exif_num("longitude")) {
                    (Some(latitude), Some(longitude))
                        if latitude.abs() <= 90.0 && longitude.abs() <= 180.0 =>
                    {
                        Some((latitude, longitude))
                    }
                    _ => None,
                };
                if let Some((latitude, longitude)) = location {
                    // The position reads like the photo panel's, not as raw
                    // floats; the stored altitude joins it.
                    let mut place = serde_json::Map::new();
                    place.insert(
                        "Position".to_owned(),
                        serde_json::json!(photo_exif_coordinates(latitude, longitude)),
                    );
                    if let Some(altitude) = exif_num("altitudeMeters") {
                        place.insert(
                            "Altitude".to_owned(),
                            serde_json::json!(photo_altitude_label(altitude)),
                        );
                    }
                    info["Location"] = serde_json::Value::Object(place);
                    info["Map"] = media_info_map(latitude, longitude);
                }
            }
        }
        // Videos in image libraries use the same EXIF/location rail as photos,
        // while retaining their technical stream metadata as well.
        if crate::harbinger::images::image_media_type(&path).is_none() {
            if let Some(media) = media.as_ref() {
                if let Some(technical) = ensure_media_info(&s, media).await {
                    insert_video_metadata(&mut info, &technical);
                    info["Technical"] = technical_summary(&technical);
                }
            }
        }
    } else if path.is_file() {
        let media = Some(media.clone());
        info["Files"] = serde_json::json!([{
            "Path": path.to_string_lossy(),
            "Size": media.as_ref().map(|media| media.size),
            "Container": media.as_ref().map(|media| media.container.clone()),
        }]);
        if let Some(media) = media.as_ref() {
            if let Some(technical) = media_info_for(&s, media).await {
                insert_video_metadata(&mut info, &technical);
                info["Technical"] = technical_summary(&technical);
            }
        }
    } else {
        info["Directory"] = serde_json::json!(path.to_string_lossy());
    }
    let directory = if path.is_dir() {
        path
    } else {
        path.parent()
            .unwrap_or(std::path::Path::new("."))
            .to_path_buf()
    };
    if info.get("Technical").is_none() {
        if let Some(sidecar) = read_sidecar_info(&directory).await {
            if let Some(technical) = sidecar.get("technical") {
                info["Technical"] = technical_summary(technical);
            }
        }
    }
    Json(info).into_response()
}

/// Uniform artwork URL for any media item
/// (`@rules.harbinger.media_artwork_ids`,
/// `@rules.harbinger.media_id_format`): video media ids, book ids, and
/// audiobook item ids all resolve through `/api/artwork/media/<mid>/<kind>`,
/// and every emitted URL carries the item's 7-char MID, never the internal
/// `<library>-<sequence>` id or an `li_…` audiobook id. `short_id` is
/// idempotent, so a book id (already a MID) passes through unchanged.
pub(crate) fn item_artwork_url(id: &str, kind: &str) -> String {
    format!(
        "/api/artwork/media/{}/{}",
        url_encode(&crate::media_store::short_id(id)),
        kind
    )
}

/// Episode thumbnail URL, addressed by the episode's 7-char MID
/// (`@rules.harbinger.media_id_format`).
pub(crate) fn episode_artwork_url(id: &str) -> String {
    format!(
        "/api/artwork/episode/{}",
        url_encode(&crate::media_store::short_id(id))
    )
}

/// The only builder for web playback URLs. A stream addresses its media item
/// by the same 7-char navigation id as `/?id=` and artwork, never by a
/// library/path query (@rules.harbinger.media_artwork_ids).
pub(crate) fn web_stream_url(id: &str) -> String {
    format!(
        "/web/stream?id={}",
        url_encode(&crate::media_store::short_id(id))
    )
}

/// Stream URL for one track of a multi-file item (audiobooks).
pub(crate) fn web_stream_url_for_track(id: &str, track: usize) -> String {
    format!("{}&track={track}", web_stream_url(id))
}

/// Stream-info dialog URL, addressed by the same item id as playback.
pub(crate) fn web_info_url(id: &str) -> String {
    format!(
        "/web/info?id={}",
        url_encode(&crate::media_store::short_id(id))
    )
}

pub(crate) fn item_artwork_url_with_version(id: &str, kind: &str, version: Option<i64>) -> String {
    match version {
        Some(version) => {
            format!(
                "/api/artwork/media/{}/{}?v={version}",
                url_encode(&crate::media_store::short_id(id)),
                kind
            )
        }
        None => item_artwork_url(id, kind),
    }
}

/// Cover URL for an item's own opened surface (item page, show hero, book
/// overview, audiobook detail). These request the full-size cover; the grid,
/// shelf, and search use the plain URL and get the small AVIF thumbnail
/// (`@rules.harbinger.grid_artwork_small_avif`). One opened item loads one
/// full cover, not a grid full of them.
pub(crate) fn item_cover_full_url(id: &str) -> String {
    with_full_query(&item_artwork_url(id, "cover"))
}

pub(crate) fn item_cover_full_url_with_version(id: &str, version: Option<i64>) -> String {
    with_full_query(&item_artwork_url_with_version(id, "cover", version))
}

/// Folder-level artwork for a TV show, still addressed by a media id in the
/// group so the item-id URL contract holds. `group=1` makes the artwork
/// resolver skip the representative episode's still and season poster and
/// read the show's own object directory instead.
pub(crate) fn group_artwork_url(id: &str, kind: &str) -> String {
    let url = item_artwork_url(id, kind);
    if url.contains('?') {
        format!("{url}&group=1")
    } else {
        format!("{url}?group=1")
    }
}

/// The opened show's hero poster: full-size, from the show object directory.
pub(crate) fn group_cover_full_url(id: &str) -> String {
    with_full_query(&group_artwork_url(id, "cover"))
}

/// Add `full=1` to an artwork URL, keeping any existing query string.
pub(crate) fn with_full_query(url: &str) -> String {
    if url.contains('?') {
        format!("{url}&full=1")
    } else {
        format!("{url}?full=1")
    }
}

/// The fixed 639-1 language table shared by the HTML option builders and the
/// settings JSON data layer.
pub(crate) const TRANSLATION_LANGUAGES: &[(&str, &str)] = &[
    ("ar", "Arabic"),
    ("zh", "Chinese"),
    ("cs", "Czech"),
    ("da", "Danish"),
    ("nl", "Dutch"),
    ("en", "English"),
    ("fi", "Finnish"),
    ("fr", "French"),
    ("de", "German"),
    ("el", "Greek"),
    ("he", "Hebrew"),
    ("hi", "Hindi"),
    ("hu", "Hungarian"),
    ("id", "Indonesian"),
    ("it", "Italian"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("no", "Norwegian"),
    ("pl", "Polish"),
    ("pt", "Portuguese"),
    ("ro", "Romanian"),
    ("ru", "Russian"),
    ("es", "Spanish"),
    ("sv", "Swedish"),
    ("th", "Thai"),
    ("tr", "Turkish"),
    ("uk", "Ukrainian"),
    ("vi", "Vietnamese"),
];

fn metadata_text(metadata: Option<&serde_json::Value>, keys: &[&str]) -> Option<String> {
    for key in keys {
        let Some(value) = metadata.and_then(|item| item.get(*key)) else {
            continue;
        };
        if let Some(text) = value.as_str().filter(|text| !text.trim().is_empty()) {
            return Some(text.to_owned());
        }
        if let Some(values) = value.as_array() {
            let joined = values
                .iter()
                .filter_map(|entry| {
                    entry
                        .as_str()
                        .or_else(|| entry.get("name")?.as_str())
                        .map(str::to_owned)
                })
                .collect::<Vec<_>>()
                .join(", ");
            if !joined.is_empty() {
                return Some(joined);
            }
        }
    }
    None
}

#[derive(Default)]
struct TrackSummary {
    display: String,
    full: String,
    detail: String,
}

struct WatchDetail {
    title: String,
    year: String,
    runtime: String,
    resolution: String,
    codec: String,
    genres: String,
    audio: String,
    subtitles: String,
    subtitles_full: String,
    episode: Option<String>,
    rating: Option<String>,
}

fn metadata_year(metadata: Option<&serde_json::Value>) -> Option<u32> {
    for key in ["year", "release_date", "first_air_date"] {
        let Some(value) = metadata.and_then(|metadata| metadata.get(key)) else {
            continue;
        };
        if let Some(year) = value.as_str().and_then(release_year) {
            return Some(year);
        }
        if let Some(year) = value.as_u64().and_then(|year| u32::try_from(year).ok()) {
            return Some(year);
        }
    }
    None
}

fn metadata_rating(metadata: Option<&serde_json::Value>) -> Option<String> {
    for key in [
        "vote_average",
        "rating",
        "audienceRating",
        "audience_rating",
    ] {
        let Some(value) = metadata.and_then(|metadata| metadata.get(key)) else {
            continue;
        };
        let Some(rating) = value
            .as_f64()
            .or_else(|| value.as_str().and_then(|value| value.parse::<f64>().ok()))
        else {
            continue;
        };
        if rating.is_finite() && rating > 0.0 {
            return Some(format!("{rating:.1}"));
        }
    }
    None
}

fn runtime_minutes_label(minutes: u64) -> String {
    let hours = minutes / 60;
    let minutes = minutes % 60;
    match (hours, minutes) {
        (0, minutes) => format!("{minutes}m"),
        (hours, 0) => format!("{hours}h"),
        (hours, minutes) => format!("{hours}h {minutes}m"),
    }
}

fn detail_runtime(
    metadata: Option<&serde_json::Value>,
    info: Option<&serde_json::Value>,
) -> String {
    if let Some(duration) = info
        .and_then(technical_duration_ms)
        .filter(|value| *value > 0)
    {
        return runtime_minutes_label((duration / 60_000) as u64);
    }
    if let Some(duration) = metadata
        .and_then(|metadata| metadata.get("mplex_duration"))
        .and_then(serde_json::Value::as_i64)
        .filter(|value| *value > 0)
    {
        return runtime_minutes_label((duration / 60_000) as u64);
    }
    for key in ["runtime", "Runtime"] {
        let Some(value) = metadata.and_then(|metadata| metadata.get(key)) else {
            continue;
        };
        if let Some(minutes) = value.as_i64().filter(|value| *value > 0) {
            return runtime_minutes_label(minutes as u64);
        }
        if let Some(text) = value
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
        {
            if let Ok(minutes) = text.parse::<i64>() {
                if minutes > 0 {
                    return runtime_minutes_label(minutes as u64);
                }
            }
            return text.to_owned();
        }
    }
    "—".to_owned()
}

fn video_track(info: Option<&serde_json::Value>) -> Option<&serde_json::Value> {
    info.and_then(|info| {
        technical_tracks(info)
            .iter()
            .find(|track| technical_text(track, "@type") == Some("Video"))
    })
}

fn detail_resolution(
    metadata: Option<&serde_json::Value>,
    info: Option<&serde_json::Value>,
) -> String {
    let Some(track) = video_track(info) else {
        return metadata_text(metadata, &["resolution", "Resolution", "video_resolution"])
            .unwrap_or_else(|| "—".to_owned());
    };
    let height = technical_text(track, "Height")
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or_default();
    match height {
        0 => metadata_text(metadata, &["resolution", "Resolution", "video_resolution"])
            .unwrap_or_else(|| "—".to_owned()),
        1..=480 => "480p".to_owned(),
        481..=576 => "576p".to_owned(),
        577..=720 => "720p".to_owned(),
        721..=1080 => "1080p".to_owned(),
        _ => "4K".to_owned(),
    }
}

fn detail_codec(metadata: Option<&serde_json::Value>, info: Option<&serde_json::Value>) -> String {
    let Some(track) = video_track(info) else {
        return metadata_text(metadata, &["video_codec", "VideoCodec", "codec"])
            .unwrap_or_else(|| "—".to_owned());
    };
    let Some(value) = technical_text(track, "Format").or_else(|| technical_text(track, "CodecID"))
    else {
        return metadata_text(metadata, &["video_codec", "VideoCodec", "codec"])
            .unwrap_or_else(|| "—".to_owned());
    };
    match value.to_ascii_lowercase().as_str() {
        "avc" | "h.264" | "h264" => "H.264".to_owned(),
        "hevc" | "h.265" | "h265" => "H.265".to_owned(),
        "av1" => "AV1".to_owned(),
        "vp9" => "VP9".to_owned(),
        "mpeg4" => "MPEG-4".to_owned(),
        "vc-1" => "VC-1".to_owned(),
        _ => value.to_ascii_uppercase(),
    }
}

fn display_language_code(code: &str) -> String {
    let code = code.trim();
    if code.is_empty() || code.eq_ignore_ascii_case("und") {
        return "??".to_owned();
    }
    let code = code.split('-').next().unwrap_or(code);
    // Media UIs commonly label Japanese as JP even though its ISO 639-1 code is ja.
    if code.eq_ignore_ascii_case("ja") {
        "JP".to_owned()
    } else {
        code.to_ascii_uppercase()
    }
}

fn audio_track_detail(track: &AudioTrack) -> String {
    track
        .label
        .rsplit_once(" (")
        .and_then(|(_, detail)| detail.strip_suffix(')'))
        .map(str::trim)
        .filter(|detail| !detail.is_empty())
        .unwrap_or(&track.label)
        .to_owned()
}

fn audio_track_summary(
    tracks: &[AudioTrack],
    primary: &str,
    secondary: Option<&str>,
) -> TrackSummary {
    let primary = display_language_code(primary);
    let secondary = secondary.map(display_language_code);
    let mut ordered = tracks.iter().collect::<Vec<_>>();
    ordered.sort_by_key(|track| {
        let code = display_language_code(&track.language);
        if code == primary {
            0
        } else if secondary.as_deref() == Some(code.as_str()) {
            1
        } else {
            2
        }
    });
    let mut groups = Vec::<(String, Vec<String>)>::new();
    for track in ordered {
        let detail = audio_track_detail(track);
        let code = display_language_code(&track.language);
        if let Some((_, languages)) = groups.iter_mut().find(|(existing, _)| existing == &detail) {
            if !languages.contains(&code) {
                languages.push(code);
            }
        } else {
            groups.push((detail, vec![code]));
        }
    }
    let display = groups
        .iter()
        .map(|(detail, languages)| {
            if detail.is_empty() {
                languages.join("/")
            } else {
                format!("{} {}", languages.join("/"), detail)
            }
        })
        .collect::<Vec<_>>()
        .join(" / ");
    TrackSummary {
        full: display.clone(),
        display,
        detail: groups
            .first()
            .map(|(detail, _)| detail.clone())
            .unwrap_or_default(),
    }
}

fn subtitle_track_summary(
    tracks: &[SubtitleTrack],
    primary: &str,
    secondary: &str,
) -> TrackSummary {
    let primary = display_language_code(primary);
    let secondary = display_language_code(secondary);
    let mut codes = Vec::new();
    for track in tracks {
        let code = if track.bilingual || track.pending_bilingual || track.generating {
            if primary == "??" || secondary == "??" {
                "BIL".to_owned()
            } else {
                format!("{secondary}+{primary}")
            }
        } else {
            display_language_code(track.language.as_deref().unwrap_or("und"))
        };
        if !codes.contains(&code) {
            codes.push(code);
        }
    }
    codes.sort_by_key(|code| {
        if code == &primary {
            0
        } else if code == &secondary {
            1
        } else if code.contains('+') {
            2
        } else {
            3
        }
    });
    let full = codes.join(",");
    let display = if codes.len() > 4 {
        format!("{},...", codes[..4].join(","))
    } else {
        full.clone()
    };
    TrackSummary {
        display,
        full,
        detail: String::new(),
    }
}

fn genres_from_metadata(metadata: Option<&serde_json::Value>) -> std::collections::HashSet<String> {
    metadata_text(metadata, &["genres", "Genre"])
        .map(|value| {
            value
                .split(',')
                .map(|genre| genre.trim().to_ascii_lowercase())
                .filter(|genre| !genre.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn tv_next_episode_title(media: &Media, metadata: Option<&serde_json::Value>) -> String {
    metadata
        .and_then(|metadata| metadata.get("mplex_episode_metadata"))
        .and_then(|metadata| metadata.get("name"))
        .and_then(serde_json::Value::as_str)
        .and_then(meaningful_episode_title)
        .or_else(|| {
            metadata_text(metadata, &["mplex_episode_title"])
                .and_then(|title| meaningful_episode_title(&title))
        })
        .or_else(|| {
            metadata_text(metadata, &["title", "name"])
                .and_then(|title| meaningful_episode_title(&title))
        })
        .or_else(|| {
            let display = tv_episode_display_name(&media.title);
            meaningful_episode_title(&display).or_else(|| meaningful_episode_title(&media.title))
        })
        .unwrap_or_else(|| media.title.clone())
}

fn meaningful_episode_title(title: &str) -> Option<String> {
    let title = title.trim();
    if title.is_empty() {
        return None;
    }
    let tokens = title
        .to_ascii_lowercase()
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    const PLACEHOLDERS: [&str; 24] = [
        "1080p", "720p", "2160p", "480p", "4k", "x264", "x265", "h264", "h265", "hevc", "avc",
        "web", "webrip", "webdl", "bluray", "brrip", "hdtv", "remux", "aac", "ac3", "eac3", "dts",
        "proper", "repack",
    ];
    if tokens.is_empty()
        || tokens.iter().all(|token| {
            PLACEHOLDERS.contains(&token.as_str())
                || token.chars().all(|character| character.is_ascii_digit())
        })
    {
        return None;
    }
    Some(title.to_owned())
}

fn watch_detail(
    kind: &str,
    root: &std::path::PathBuf,
    media: &Media,
    metadata: Option<&serde_json::Value>,
    info: Option<&serde_json::Value>,
    audio: &TrackSummary,
    subtitles: &TrackSummary,
) -> WatchDetail {
    let (title, episode) = if kind == "tv" {
        let show = tv_show_title(root, &media.path);
        let episode = tv_episode_info(root, &media.path);
        let episode_title = metadata
            .and_then(|metadata| metadata.get("mplex_episode_metadata"))
            .and_then(|metadata| metadata.get("name"))
            .and_then(serde_json::Value::as_str)
            .and_then(meaningful_episode_title)
            .or_else(|| {
                metadata_text(metadata, &["mplex_episode_title"])
                    .and_then(|title| meaningful_episode_title(&title))
            })
            .or_else(|| {
                episode
                    .as_ref()
                    .and_then(|episode| episode.episode_title.as_deref())
                    .and_then(meaningful_episode_title)
            });
        let label = episode.as_ref().map(|episode| {
            match episode.episode_end.filter(|end| *end > episode.episode) {
                Some(end) => format!(
                    "EP: S{:02}E{:02}-E{:02}",
                    episode.season, episode.episode, end
                ),
                None => format!("EP: S{:02}E{:02}", episode.season, episode.episode),
            }
        });
        let title = match (episode_title, episode.as_ref()) {
            (Some(title), _) => title,
            (None, Some(episode)) => {
                format!("{show} S{:02}E{:02}", episode.season, episode.episode)
            }
            (None, None) => show,
        };
        (title, label)
    } else {
        (
            metadata_text(metadata, &["title", "name"]).unwrap_or_else(|| media.title.clone()),
            None,
        )
    };
    let year = metadata_year(metadata)
        .or_else(|| title_year(&title))
        .or_else(|| title_year(&media.title))
        .map(|year| year.to_string())
        .unwrap_or_else(|| "—".to_owned());
    let audio_detail = audio.detail.clone();
    let audio = if audio.display.is_empty() {
        metadata_text(metadata, &["audio", "Audio", "audio_codec"])
            .unwrap_or_else(|| "—".to_owned())
    } else {
        audio.display.clone()
    };
    let video_codec = detail_codec(metadata, info);
    let codec = match (video_codec.as_str(), audio_detail.as_str()) {
        ("—", "") => "—".to_owned(),
        ("—", audio) => audio.to_owned(),
        (video, "") => video.to_owned(),
        (video, audio) => format!("{video} • {audio}"),
    };
    let subtitles_display = if subtitles.display.is_empty() {
        metadata_text(metadata, &["subtitles", "Subtitles"]).unwrap_or_else(|| "—".to_owned())
    } else {
        subtitles.display.clone()
    };
    let subtitles_full = if subtitles.full.is_empty() {
        subtitles_display.clone()
    } else {
        subtitles.full.clone()
    };
    WatchDetail {
        title,
        year,
        runtime: detail_runtime(metadata, info),
        resolution: detail_resolution(metadata, info),
        codec,
        genres: metadata_text(metadata, &["genres", "Genre"])
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "—".to_owned()),
        audio,
        subtitles: subtitles_display,
        subtitles_full,
        episode,
        rating: metadata_rating(metadata),
    }
}

pub(crate) fn media_cover_url(media_id: &str) -> String {
    item_artwork_url(media_id, "cover")
}

/// Versioned URL for the dedicated source-aspect blur-up placeholder. The
/// source modification time changes the URL when a photo is replaced.
fn photo_placeholder_url(media: &Media) -> String {
    item_artwork_url_with_version(
        &media.id,
        "placeholder",
        Some(media.modified_at as i64),
    )
}

/// Serve image bytes with a short private cache. Versioned cover URLs may be
/// cached much longer because replacing the file changes the URL.
pub(crate) fn image_response(
    content_type: &'static str,
    bytes: Vec<u8>,
    cache_seconds: u32,
) -> Response {
    let value = if cache_seconds >= 86_400 {
        // Versioned URLs never need revalidation: a changed cover gets a new
        // URL, so the browser can keep this image until its cache evicts it.
        format!("private, max-age={cache_seconds}, immutable")
    } else if cache_seconds == 0 {
        // Zero means "this URL can be replaced by a different image"
        // (a generated fallback becoming a fetched poster): always revalidate
        // so the new image shows on the next load.
        "private, max-age=0, must-revalidate".to_owned()
    } else {
        format!("private, max-age={cache_seconds}")
    };
    let cache = HeaderValue::from_str(&value)
        .unwrap_or_else(|_| HeaderValue::from_static("private, max-age=60"));
    (
        [
            (header::CONTENT_TYPE, HeaderValue::from_static(content_type)),
            (header::CACHE_CONTROL, cache),
        ],
        bytes,
    )
        .into_response()
}

/// The show page link for one indexed episode: always the stable show id so
/// the card, the page URL, and the page's ID chip agree
/// (@rules.harbinger.media_artwork_ids). The show page still accepts episode
/// ids, which is the fallback when the show folder cannot be derived.
fn tv_show_id(section: usize, root: &std::path::Path, media: &Media) -> String {
    crate::harbinger::metadata_records::show_directory_for_media(root, &media.path)
        .and_then(|show_directory| {
            let relative = show_directory.strip_prefix(root).ok()?;
            Some(crate::harbinger::metadata_records::show_id_for(
                section, relative,
            ))
        })
        .unwrap_or_else(|| crate::media_store::short_id(&media.id))
}

fn tv_show_href(
    folder_query: &str,
    section: usize,
    root: &std::path::Path,
    media: &Media,
) -> String {
    let show_id = tv_show_id(section, root, media);
    format!("/?{folder_query}id={}&view=show", url_encode(&show_id))
}

pub(crate) fn tv_episode_card_labels(
    root: &std::path::Path,
    media_path: &std::path::Path,
    metadata: Option<&serde_json::Value>,
) -> (Option<String>, Option<String>) {
    let episode = tv_episode_info(&root.to_path_buf(), media_path);
    let tmdb_title = metadata
        .and_then(|item| item.get("mplex_episode_metadata"))
        .and_then(|details| details.get("name"))
        .and_then(serde_json::Value::as_str)
        .filter(|title| !title.is_empty())
        .map(str::to_owned);
    let episode_title = tmdb_title
        .or_else(|| {
            episode
                .as_ref()
                .and_then(|episode| episode.episode_title.clone())
        })
        .or_else(|| {
            let metadata_matches = episode.as_ref().is_some_and(|episode| {
                metadata.is_some_and(|item| {
                    item.get("mplex_season").and_then(serde_json::Value::as_u64)
                        == Some(episode.season as u64)
                        && item
                            .get("mplex_episode")
                            .and_then(serde_json::Value::as_u64)
                            == Some(episode.episode as u64)
                })
            });
            metadata_matches
                .then(|| {
                    metadata
                        .and_then(|item| item.get("mplex_episode_title"))
                        .and_then(serde_json::Value::as_str)
                        .filter(|title| !title.is_empty())
                        .map(str::to_owned)
                })
                .flatten()
        });
    let episode_number =
        episode.map(|episode| format!("S{} · E{}", episode.season, episode.episode));
    (
        episode_title.and_then(|title| meaningful_episode_title(&title)),
        episode_number,
    )
}

pub(crate) fn release_year(date: &str) -> Option<u32> {
    let year = date.get(..4)?.parse::<u32>().ok()?;
    (1888..=2100).contains(&year).then_some(year)
}

pub(crate) fn media_card_progress(metadata: &serde_json::Value) -> f64 {
    if metadata
        .get("mplex_view_count")
        .and_then(serde_json::Value::as_i64)
        .is_some_and(|count| count > 0)
    {
        return 1.0;
    }
    let offset = metadata
        .get("mplex_view_offset")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or_default();
    let duration = metadata
        .get("mplex_duration")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or_default();
    if duration > 0 {
        (offset as f64 / duration as f64).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

pub(crate) fn average_media_progress(
    media: &[&Media],
    metadata: &HashMap<String, serde_json::Value>,
) -> f64 {
    if media.is_empty() {
        return 0.0;
    }
    media
        .iter()
        .map(|item| {
            metadata
                .get(&item.id)
                .map(media_card_progress)
                .unwrap_or_default()
        })
        .sum::<f64>()
        / media.len() as f64
}

pub(crate) fn unwatched_episode_count(
    episodes: &[&Media],
    roots: &[PathBuf],
    metadata: &HashMap<String, serde_json::Value>,
) -> usize {
    let mut groups = BTreeMap::<(u32, u32, String), bool>::new();
    for media in episodes {
        let key = roots
            .iter()
            .find(|root| media.path.starts_with(*root))
            .and_then(|root| tv_episode_info(root, &media.path))
            .map(|episode| (episode.season, episode.episode, String::new()))
            .unwrap_or_else(|| (1, u32::MAX, media.id.clone()));
        let watched = metadata
            .get(&media.id)
            .and_then(|item| item.get("mplex_view_count"))
            .and_then(serde_json::Value::as_i64)
            .is_some_and(|count| count > 0);
        *groups.entry(key).or_insert(false) |= watched;
    }
    groups.values().filter(|watched| !**watched).count()
}

/// The raw published-year string of a Plex section metadata record: `year`,
/// falling back to `release_date`. One ladder for every sort key and identity
/// year so the server-rendered grid, the SPA JSON grid, and card years can
/// never disagree (@rules.bookorbit.library_ordering).
pub(crate) fn metadata_published(metadata: &serde_json::Value) -> Option<&str> {
    metadata
        .get("year")
        .and_then(serde_json::Value::as_str)
        .or_else(|| metadata.get("release_date").and_then(serde_json::Value::as_str))
}

/// Sort key for one video media item in a library grid: the title falls back
/// from the section metadata `title`/`name`, the published year comes from
/// the metadata ladder, and finished status is the card progress at 100%.
/// Shared by the server-rendered grid and the SPA JSON grid.
pub(crate) fn media_library_sort_key(
    item: &Media,
    section_metadata: &HashMap<String, serde_json::Value>,
) -> crate::harbinger::library_sort::LibrarySortKey {
    let metadata = section_metadata.get(&item.id);
    let title = metadata
        .and_then(|metadata| metadata.get("title").or_else(|| metadata.get("name")))
        .and_then(serde_json::Value::as_str)
        .unwrap_or(&item.title);
    crate::harbinger::library_sort::LibrarySortKey::new(
        title,
        None,
        item.metadata_revision as i64,
        metadata.and_then(metadata_published),
        metadata.map(media_card_progress).unwrap_or_default() >= 0.999,
    )
}

/// Sort key for one TV show group: the newest episode revision, the
/// representative episode's published year, and watched status when no
/// episode is unwatched.
pub(crate) fn show_library_sort_key(
    show: &PlexTvShowGroup<'_>,
    roots: &[PathBuf],
    section_metadata: &HashMap<String, serde_json::Value>,
) -> crate::harbinger::library_sort::LibrarySortKey {
    crate::harbinger::library_sort::LibrarySortKey::new(
        &show.title,
        None,
        show.episodes
            .iter()
            .map(|episode| episode.metadata_revision as i64)
            .max()
            .unwrap_or_default(),
        show.episodes
            .first()
            .and_then(|episode| section_metadata.get(&episode.id))
            .and_then(metadata_published),
        unwatched_episode_count(&show.episodes, roots, section_metadata) == 0,
    )
}

/// The identity year of a work for cross-referencing: its metadata year,
/// then release date, then a year parsed from the title.
pub(crate) fn identity_year(
    section_metadata: &HashMap<String, serde_json::Value>,
    media_id: &str,
    title: &str,
) -> Option<u32> {
    section_metadata
        .get(media_id)
        .and_then(metadata_published)
        .and_then(release_year)
        .or_else(|| title_year(title))
}

fn audiobook_saved_progress(state: &AppState, item_id: &str) -> (i64, Option<i64>, bool) {
    state
        .db
        .lock()
        .ok()
        .and_then(|db| {
            db.query_row(
                "SELECT position_ms, duration_ms, watched FROM watch_progress WHERE user_id = ?1 AND media_key = ?2",
                params![USER_ID, item_id],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, Option<i64>>(1)?,
                        row.get::<_, bool>(2)?,
                    ))
                },
            )
            .ok()
        })
        .unwrap_or((0, None, false))
}

/// Load all saved progress for a library page in one query. Rendering a
/// 700-book grid must not issue 700 individual database queries.
fn audiobook_progress_map(state: &AppState) -> HashMap<String, (i64, Option<i64>, bool)> {
    state
        .db
        .lock()
        .ok()
        .and_then(|db| {
            let mut statement = db
                .prepare(
                    "SELECT media_key, position_ms, duration_ms, watched
                       FROM watch_progress
                      WHERE user_id = ?1",
                )
                .ok()?;
            let rows = statement
                .query_map([USER_ID], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        (
                            row.get::<_, i64>(1)?,
                            row.get::<_, Option<i64>>(2)?,
                            row.get::<_, bool>(3)?,
                        ),
                    ))
                })
                .ok()?;
            Some(rows.filter_map(Result::ok).collect())
        })
        .unwrap_or_default()
}

fn audiobook_series_sequence(
    item: &crate::audiobookshelf::catalog::Item,
    series: &str,
) -> Option<f64> {
    item.metadata
        .series
        .iter()
        .filter(|value| {
            crate::harbinger::library_sort::series_base(value)
                .to_lowercase()
                .contains(&crate::harbinger::library_sort::series_base(series).to_lowercase())
        })
        .find_map(|value| crate::harbinger::library_sort::series_index(value))
}

/// Sanitize a provider-supplied description so it can be rendered as HTML in
/// the UI. Shared by audiobook detail pages and book overviews.
pub(crate) fn description_html(value: &str) -> String {
    let mut sanitizer = ammonia::Builder::new();
    sanitizer
        .tags(std::collections::HashSet::from([
            "a",
            "b",
            "blockquote",
            "br",
            "div",
            "em",
            "h3",
            "h4",
            "h5",
            "h6",
            "i",
            "li",
            "ol",
            "p",
            "s",
            "span",
            "strong",
            "u",
            "ul",
        ]))
        .tag_attributes(std::collections::HashMap::from([(
            "a",
            std::collections::HashSet::from(["href", "title"]),
        )]))
        .generic_attributes(std::collections::HashSet::new())
        .url_schemes(std::collections::HashSet::from(["http", "https", "mailto"]))
        .link_rel(Some("noopener noreferrer"))
        .clean_content_tags(std::collections::HashSet::from([
            "audio", "base", "button", "embed", "form", "iframe", "img", "input", "link", "math",
            "meta", "noscript", "object", "script", "select", "style", "svg", "template",
            "textarea", "video",
        ]))
        .strip_comments(true);
    sanitizer.clean(value).to_string()
}

fn clock_duration(seconds: f64) -> String {
    crate::harbinger::format_clock_seconds(seconds.max(0.0).round() as u64)
}

fn web_media_type(path: &std::path::Path) -> Option<(&'static str, &'static str)> {
    media_type(path)
        .or_else(|| crate::audiobookshelf::catalog::audio_mime(path).map(|mime| ("audio", mime)))
}

/// Whether `path` is a browsable media file for a library of `kind`: image
/// files for `images` libraries, video (plus audio for audiobook libraries)
/// otherwise.
fn web_library_media_type(kind: Option<&str>, include_audio: bool, path: &std::path::Path) -> bool {
    match kind {
        Some(kind) if crate::harbinger::images::is_image_library(kind) => {
            // An `images` library accepts image files and video containers;
            // per-item type is decided downstream.
            crate::harbinger::images::image_media_type(path).is_some() || media_type(path).is_some()
        }
        _ => web_media_type(path).is_some()
            && (include_audio || media_type(path).is_some()),
    }
}

pub(crate) async fn first_media_file(
    directory: &std::path::Path,
    include_audio: bool,
    kind: Option<&str>,
) -> Option<PathBuf> {
    let mut pending = vec![directory.to_path_buf()];
    while let Some(directory) = pending.pop() {
        let mut entries = tokio::fs::read_dir(directory).await.ok()?;
        let mut children = Vec::new();
        while let Ok(Some(entry)) = entries.next_entry().await {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            let file_type = entry.file_type().await.ok()?;
            if file_type.is_file()
                && web_library_media_type(kind, include_audio, &path)
            {
                return Some(path);
            }
            if file_type.is_dir() {
                children.push(path);
            }
        }
        children.sort();
        pending.extend(children.into_iter().rev());
    }
    None
}

pub(crate) async fn media_file_count(
    directory: &std::path::Path,
    include_audio: bool,
    kind: Option<&str>,
) -> usize {
    let mut pending = vec![directory.to_path_buf()];
    let mut count = 0;
    while let Some(directory) = pending.pop() {
        let Ok(mut entries) = tokio::fs::read_dir(directory).await else {
            continue;
        };
        while let Ok(Some(entry)) = entries.next_entry().await {
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let path = entry.path();
            let Ok(file_type) = entry.file_type().await else {
                continue;
            };
            if file_type.is_dir() {
                pending.push(path);
            } else if file_type.is_file()
                && web_library_media_type(kind, include_audio, &path)
            {
                count += 1;
            }
        }
    }
    count
}

pub(crate) async fn web_stream(
    State(s): State<AppState>,
    Query(query): Query<WebPath>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    // Every stream addresses its media item by the same 7-char id as `/?id=`
    // and artwork. There is deliberately no library/path fallback: a filename
    // is not an item address (@rules.harbinger.media_artwork_ids).
    let Some(id) = query
        .id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    web_stream_item(&s, id, query.track, method, headers).await
}

/// Stream a video/image item or one audiobook track, addressed by the item's
/// 7-char navigation id.
async fn web_stream_item(
    state: &AppState,
    id: &str,
    track: Option<usize>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    // `track` only exists for audiobooks; resolve that catalog directly.
    if let Some(track) = track {
        return web_stream_audiobook_track(state, id, Some(track), method, headers).await;
    }
    // Video and image items live in the in-memory media snapshot, so they
    // resolve without touching the audiobook catalog. This is the hot path for
    // movie/TV playback.
    if let Some(media) = media_for_nav_id(state, id) {
        return stream_file(&media, method, headers, false).await;
    }
    web_stream_audiobook_track(state, id, None, method, headers).await
}

#[derive(serde::Deserialize)]
pub(crate) struct WebHlsQuery {
    #[serde(default)]
    pub(crate) id: Option<String>,
    #[serde(default)]
    pub(crate) segment: Option<usize>,
}

/// `GET /web/hls?id=<mid>` — the on-the-fly HLS playlist for a legacy video
/// container; `&segment=N` returns one transcoded MPEG-TS segment.
pub(crate) async fn web_hls(
    State(s): State<AppState>,
    Query(query): Query<WebHlsQuery>,
) -> Response {
    let Some(id) = query
        .id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(media) = media_for_nav_id(&s, id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    crate::harbinger::web_transcode::hls_response(&s, &media, query.segment).await
}

/// Stream one audio track of an audiobook item (or its first track when the
/// caller did not name one).
async fn web_stream_audiobook_track(
    state: &AppState,
    id: &str,
    track: Option<usize>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    // The catalog is already warm when the player page renders; a stale entry
    // answers immediately and refreshes in the background
    // (@rules.harbinger.interactive_priority).
    let catalog = crate::audiobookshelf::catalog::Catalog::load_async(state).await;
    let Some(item) = catalog.find_item(id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let file = match track {
        Some(index) => item.audio_files.iter().find(|file| file.index == index),
        None => item.audio_files.first(),
    };
    let Some(file) = file else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let media = Media {
        id: item.id.clone(),
        title: file.title.clone(),
        path: file.path.clone(),
        size: file.size,
        container: file
            .path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or("audio")
            .to_ascii_lowercase(),
        mime: file.mime.clone(),
        modified_at: 0,
        metadata_revision: item.updated_ms.max(0) as u64,
    };
    stream_file(&media, method, headers, false).await
}

pub(crate) async fn web_path(
    _state: &AppState,
    root: &std::path::Path,
    relative: &std::path::Path,
) -> Result<PathBuf, StatusCode> {
    let root = tokio::fs::canonicalize(root)
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;
    let path = tokio::fs::canonicalize(root.join(relative))
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;
    if path.starts_with(&root) {
        Ok(path)
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}

pub(crate) fn clean_relative_path(value: &str) -> Option<PathBuf> {
    let mut result = PathBuf::new();
    for component in PathBuf::from(value).components() {
        match component {
            Component::Normal(part) => result.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(result)
}

pub(crate) fn is_hidden_path(path: &std::path::Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with('.'))
}

pub(crate) fn contains_hidden_component(path: &std::path::Path) -> bool {
    path.components().any(|component| {
        matches!(component, Component::Normal(name) if name.to_str().is_some_and(|name| name.starts_with('.')))
    })
}

/// Lightweight background-work feed for the topbar indicator: the dashboard
/// owns the progress bars, this lets any page answer "is something running,
/// and how much is left?" without the full metrics payload.
pub(crate) async fn background_status(State(state): State<AppState>) -> Response {
    let work: Vec<serde_json::Value> = state
        .metrics
        .snapshot()
        .scans
        .iter()
        .map(|scan| {
            serde_json::json!({
                "key": scan.key,
                "library": scan.library,
                "phase": scan.phase,
                "processed": scan.processed,
                "total": scan.total,
            })
        })
        .collect();
    Json(serde_json::json!({
        "work": work,
        "catalogRevision": library_catalog_updated_at(&state),
    }))
    .into_response()
}

pub(crate) async fn dashboard_stats(State(state): State<AppState>) -> Response {
    let snapshot = state.metrics.snapshot();
    let current = snapshot.latest.clone().unwrap_or_default();
    let generated_at = crate::clock::now_seconds();
    let config = state
        .config
        .lock()
        .map(|config| config.clone())
        .unwrap_or_else(|poison| poison.into_inner().clone());
    let library_count = config.libraries.len();
    let media = media_snapshot(&state);
    let media_count = media.len();
    let movies = config
        .libraries
        .iter()
        .filter(|library| library.kind == "movie")
        .map(|library| {
            media
                .iter()
                .filter(|item| {
                    library
                        .folders
                        .iter()
                        .any(|root| item.path.starts_with(root))
                })
                .count()
        })
        .sum::<usize>();
    let mut series = std::collections::BTreeSet::new();
    for (index, library) in config
        .libraries
        .iter()
        .enumerate()
        .filter(|(_, library)| library.kind == "tv")
    {
        for root in &library.folders {
            for item in media.iter().filter(|item| item.path.starts_with(root)) {
                series.insert((index, tv_show_title(root, &item.path)));
            }
        }
    }
    let audiobooks = crate::audiobookshelf::catalog::Catalog::cached(&state)
        .map(|catalog| {
            catalog
                .libraries
                .iter()
                .map(|library| library.items.len())
                .sum::<usize>()
        })
        .unwrap_or(0);
    let (markers_total, markers_last_24h) = state
        .db
        .lock()
        .ok()
        .and_then(|db| {
            let total = db
                .query_row("SELECT COUNT(*) FROM media_markers", [], |row| {
                    row.get::<_, i64>(0)
                })
                .ok()?;
            let recent = db
                .query_row(
                    "SELECT COUNT(*) FROM media_markers WHERE created_at >= ?1",
                    [generated_at - 86_400],
                    |row| row.get::<_, i64>(0),
                )
                .ok()?;
            Some((total, recent))
        })
        .unwrap_or((0, 0));

    Json(serde_json::json!({
        "generated_at": generated_at,
        "current": current,
        "series": snapshot.series,
        "activities": snapshot.activities,
        "scans": snapshot.scans,
        "library": {
            "libraries": library_count,
            "media_items": media_count,
            "audiobooks": audiobooks,
            "movies": movies,
            "series": series.len(),
            "markers_total": markers_total,
            "markers_last_24h": markers_last_24h,
        },
        "disks": snapshot.disks,
    }))
    .into_response()
}

pub(crate) async fn web_index_redirect(
    State(s): State<AppState>,
    headers: HeaderMap,
    surface: Option<axum::Extension<ListenerSurface>>,
) -> Response {
    if matches!(surface, Some(axum::Extension(ListenerSurface::Web))) {
        return Redirect::to("/").into_response();
    }
    let Some(host) = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<axum::http::uri::Authority>().ok())
        .map(|authority| authority.host().to_owned())
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let host = match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V6(_)) => format!("[{host}]"),
        _ => host,
    };
    let port = s.web_port.load(std::sync::atomic::Ordering::Relaxed);
    Redirect::temporary(&format!("http://{host}:{port}/")).into_response()
}

pub(crate) async fn root_handler(
    State(s): State<AppState>,
    headers: HeaderMap,
    uri: Uri,
    Query(_query): Query<WebPath>,
    surface: Option<axum::Extension<ListenerSurface>>,
) -> Response {
    if matches!(surface, Some(axum::Extension(ListenerSurface::Plex))) {
        return plex_root(&s).await;
    }
    // Every web UI URL serves the one static shell; the client router reads
    // the URL and renders the view from /api/web/* JSON. On the shared
    // listener a Plex client (or a request carrying Plex's identity query
    // parameters) still gets the Plex XML root.
    let is_plex_client = headers.contains_key("X-Plex-Product")
        || headers.contains_key("X-Plex-Client-Identifier")
        || headers.contains_key("X-Plex-Token");
    let is_plex_query = plex_query_value(&uri, "X-Plex-Product").is_some()
        || plex_query_value(&uri, "X-Plex-Client-Identifier").is_some()
        || plex_query_value(&uri, "X-Plex-Token").is_some();
    if is_plex_client || is_plex_query {
        plex_root(&s).await
    } else {
        spa_shell_response()
    }
}

#[allow(dead_code)]
pub(crate) fn web_admin_exists(state: &AppState) -> bool {
    state
        .db
        .lock()
        .ok()
        .and_then(|db| {
            db.query_row(
                "SELECT EXISTS(SELECT 1 FROM web_admin WHERE id = 1)",
                [],
                |row| row.get::<_, bool>(0),
            )
            .ok()
        })
        .unwrap_or(false)
}

pub(crate) fn users_exist(state: &AppState) -> bool {
    state
        .db
        .lock()
        .ok()
        .and_then(|db| {
            db.query_row(
                "SELECT EXISTS(SELECT 1 FROM users WHERE password_hash IS NOT NULL)",
                [],
                |row| row.get::<_, bool>(0),
            )
            .ok()
        })
        .unwrap_or(false)
}

/// Verify a password against the Harbinger administrator hash. Shared by the
/// web login and the Immich-compatible login (which asks for an email plus
/// the account password).
pub(crate) fn admin_password_valid(state: &AppState, password: &str) -> bool {
    let Some(hash) = state.db.lock().ok().and_then(|db| {
        db.query_row(
            "SELECT password_hash FROM web_admin WHERE id = 1",
            [],
            |row| row.get::<_, String>(0),
        )
        .ok()
    }) else {
        return false;
    };
    let Ok(parsed) = PasswordHash::new(&hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

pub(crate) fn web_session_valid(state: &AppState, headers: &HeaderMap) -> bool {
    let token = session_cookie_token(headers).or_else(|| {
        headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "))
            .map(str::trim)
            .filter(|token| !token.is_empty())
    });
    let Some(token) = token else {
        return false;
    };
    let token_hash = hash_session_token(&token);
    let now = crate::clock::now_seconds();
    state
        .db
        .lock()
        .ok()
        .and_then(|db| {
            db.query_row(
        "SELECT EXISTS(SELECT 1 FROM web_sessions WHERE token_hash = ?1 AND expires_at > ?2)",
        (&token_hash, now), |row| row.get::<_, bool>(0)
    ).ok()
        })
        .unwrap_or(false)
}

pub(crate) async fn web_auth_gate(
    State(state): State<AppState>,
    request: Request<Body>,
    next: Next,
) -> Response {
    if matches!(
        request.extensions().get::<ListenerSurface>(),
        Some(ListenerSurface::Plex)
    ) {
        return next.run(request).await;
    }
    let path = request.uri().path();
    let plex_client = request.headers().contains_key("X-Plex-Product")
        || request.headers().contains_key("X-Plex-Client-Identifier")
        || request.headers().contains_key("X-Plex-Token")
        || plex_query_value(request.uri(), "X-Plex-Product").is_some()
        || plex_query_value(request.uri(), "X-Plex-Client-Identifier").is_some()
        || plex_query_value(request.uri(), "X-Plex-Token").is_some();
    // The auth document's own stylesheet and script load before a session
    // exists (@rules.harbinger.spa: the auth page is a standalone document).
    if matches!(path, "/web/auth.js" | "/web/auth.css") {
        return next.run(request).await;
    }
    let web_page = path == "/"
        || path == "/web"
        || path.starts_with("/web/")
        || path == "/settings"
        || path.starts_with("/settings/")
        || path == "/api"
        || path.starts_with("/api/");
    if !web_page || (path == "/" && plex_client) || path.starts_with("/auth") {
        return next.run(request).await;
    }
    // The retired connection probe lives in stale tabs from old builds and
    // polls /web/ping every 5 seconds; it clears its timer permanently on a
    // 404. Falling through to the router's 404 (instead of a 303 to /auth,
    // which fetch() would follow into sign-in-page spam) lets those tabs
    // silence themselves.
    if path == "/web/ping" {
        return next.run(request).await;
    }
    // First run: no account exists yet, so nothing can be signed in. Show the
    // setup page instead of the app shell, whose static chrome ("Sign out",
    // account menu) would otherwise imply an account that does not exist. A
    // stale cookie from another instance on the same host (cookies are scoped
    // by host, not port) must not make a fresh database look signed in.
    if !users_exist(&state) {
        if path == "/api" || path.starts_with("/api/") {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        return Redirect::to("/auth").into_response();
    }
    if !web_session_valid(&state, request.headers()) {
        // Fetch-based callers (the SPA polls the API) get a plain 401:
        // a 303 to /auth would be silently followed by fetch().
        if path == "/api" || path.starts_with("/api/") {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        return Redirect::to("/auth").into_response();
    }
    next.run(request).await
}

pub(crate) async fn auth_page() -> Response {
    // The auth document is its own static asset (web/auth.html), not a
    // Rust-built page: it must work before a session exists and never boots
    // the app shell. The build-version badge stays the one dynamic piece.
    let mut response = Html(add_build_info_footer(AUTH_HTML.to_owned())).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

/// `GET /auth/state` — first-run state for the static auth page: `setup` is
/// true while no administrator exists yet. Unauthenticated by design (the
/// auth gate lets `/auth*` through).
pub(crate) async fn auth_state(State(state): State<AppState>) -> Response {
    Json(serde_json::json!({ "setup": !users_exist(&state) })).into_response()
}

pub(crate) async fn auth_setup(
    State(state): State<AppState>,
    Form(form): Form<AdminLoginForm>,
) -> Response {
    if form.password.len() < 8 || form.password != form.confirm_password || users_exist(&state) {
        return (
            StatusCode::BAD_REQUEST,
            "Setup is unavailable, passwords do not match, or the password is too short",
        )
            .into_response();
    }
    let salt = SaltString::generate(&mut OsRng);
    let Ok(hash) = Argon2::default().hash_password(form.password.as_bytes(), &salt) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Ok(db) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let _ = db.execute(
        "INSERT OR IGNORE INTO web_admin (id, password_hash) VALUES (1, ?1)",
        [hash.to_string()],
    );
    match db.execute(
        "INSERT OR IGNORE INTO users (id, name, username, password_hash, user_type) VALUES ('admin', 'Administrator', 'admin', ?1, 'admin')",
        [hash.to_string()],
    ) {
        Ok(1) => {}
        Ok(_) => {
            return (
                StatusCode::CONFLICT,
                "Administrator setup has already completed",
            )
                .into_response()
        }
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
    drop(db);
    issue_web_session(&state)
}

pub(crate) async fn auth_login(
    State(state): State<AppState>,
    Form(form): Form<AdminLoginForm>,
) -> Response {
    let hash = state.db.lock().ok().and_then(|db| {
        db.query_row(
            "SELECT password_hash FROM web_admin WHERE id = 1",
            [],
            |row| row.get::<_, String>(0),
        )
        .ok()
    });
    let valid = hash
        .and_then(|hash| {
            PasswordHash::new(&hash).ok().map(|parsed| {
                Argon2::default()
                    .verify_password(form.password.as_bytes(), &parsed)
                    .is_ok()
            })
        })
        .unwrap_or(false);
    if !valid {
        return (
            StatusCode::UNAUTHORIZED,
            Html("<p>Incorrect password. <a href=\"/auth\">Try again</a></p>"),
        )
            .into_response();
    }
    issue_web_session(&state)
}

pub(crate) async fn auth_logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(token) = session_cookie_token(&headers) {
        let token_hash = hash_session_token(&token);
        if let Ok(db) = state.db.lock() {
            let _ = db.execute(
                "DELETE FROM web_sessions WHERE token_hash = ?1",
                [&token_hash],
            );
        }
    }
    let mut response = Redirect::to("/auth").into_response();
    if let Ok(value) = HeaderValue::from_str(&session_cookie_header(None)) {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }
    response
}

pub(crate) async fn stream_for_id(
    s: AppState,
    id: String,
    method: Method,
    headers: HeaderMap,
) -> Response {
    let Some(media) = find_media(&s, &id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    stream_file(&media, method, headers, false).await
}

// ============================================================================
// /api/web/* — JSON data layer for the client-side SPA
//
// The static shell (web/index.html) + web/app.js fetch these endpoints and
// render the views client-side. The data is computed with the same catalog,
// config, and cross-reference helpers as the legacy HTML paths so the two can
// never disagree. The playback watch page is intentionally absent: it stays
// on the in-page HTML path, and endpoints below answer 404 for it so the
// client router falls back.
// ============================================================================

/// A photo's card subtitle: its EXIF taken date (date only — EXIF dates are
/// camera-local and carry no timezone), or nothing when the file has not
/// been indexed yet.
fn photo_card_date(taken_at: i64) -> Option<String> {
    (taken_at > 0)
        .then(|| {
            chrono::DateTime::from_timestamp(taken_at, 0)
                .map(|date| date.format("%Y-%m-%d").to_string())
                .unwrap_or_default()
        })
        .filter(|date| !date.is_empty())
}

/// Card JSON for a media item (movie/TV/episode) — the client-side counterpart
/// of `media_card_render`.
pub(crate) fn media_card_json(
    state: &AppState,
    media: &Media,
    library: &ConfigLibrary,
    metadata: Option<&serde_json::Value>,
    image: Option<&crate::harbinger::images::ImageInfo>,
    root: &std::path::Path,
    library_index: usize,
    show_remove_from_continue: bool,
) -> serde_json::Value {
    let folder_index = library
        .folders
        .iter()
        .position(|folder| folder == root)
        .unwrap_or_default();
    let folder_query = (folder_index > 0)
        .then(|| format!("folder={folder_index}&"))
        .unwrap_or_default();
    let tv = library.kind == "tv";
    // Per-item: an item in an `images` library is a photo only if it is an
    // actual image file; a video living there is a normal media item (watch
    // page, progress, cross-references) rather than a photo. This drives the
    // card *kind* and its photo-specific fields.
    let is_photo = crate::harbinger::images::is_image_library(&library.kind)
        && crate::harbinger::images::is_image_item(&media.path);
    // Item hrefs stay id-only: the SPA preserves the clicked-from library
    // context in the URL on navigation
    // (@rules.harbinger.library_context_nav). Item pages are server-rendered,
    // so the library view does not claim them.
    let href = if tv {
        tv_show_href(&folder_query, library_index + 1, root, media)
    } else {
        format!(
            "/?{folder_query}id={}",
            url_encode(&crate::media_store::short_id(&media.id))
        )
    };
    let title = if tv {
        metadata
            .and_then(|item| item.get("name"))
            .and_then(serde_json::Value::as_str)
            .filter(|title| !title.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                media
                    .path
                    .strip_prefix(root)
                    .ok()?
                    .components()
                    .next()
                    .map(|component| component.as_os_str().to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| media.title.clone())
    } else {
        metadata
            .and_then(|item| item.get("title"))
            .and_then(serde_json::Value::as_str)
            .filter(|title| !title.is_empty())
            .unwrap_or(&media.title)
            .to_owned()
    };
    let year = metadata
        .and_then(|item| item.get("year"))
        .and_then(serde_json::Value::as_str)
        .and_then(release_year)
        .or_else(|| {
            metadata
                .and_then(|item| item.get("release_date"))
                .and_then(serde_json::Value::as_str)
                .and_then(release_year)
        })
        .or_else(|| title_year(&title))
        .or_else(|| title_year(&media.title));
    let is_image = is_photo;
    let (subtitle, details) = if tv {
        tv_episode_card_labels(root, &media.path, metadata)
    } else if is_image {
        // Photos have no release metadata: the EXIF taken date is their
        // human-readable "when" on the card.
        (image.and_then(|info| photo_card_date(info.taken_at)), None)
    } else {
        year.map(|year| year.to_string())
            .map(|year| (Some(year), None))
            .unwrap_or_default()
    };
    let related = if is_image {
        // Photos are not video works: they never cross-reference movies.
        Vec::new()
    } else {
        let identity = if tv {
            let show_path = media
                .path
                .components()
                .next()
                .map(|component| component.as_os_str().to_string_lossy().into_owned())
                .unwrap_or_default();
            crate::harbinger::cross_reference::tv_identity(library_index, &show_path, &title, year)
        } else {
            crate::harbinger::cross_reference::movie_identity(
                library_index,
                &media.path.to_string_lossy(),
                &title,
                year,
            )
        };
        crate::harbinger::cross_reference::links_for(state, &identity)
    };
    let progress = metadata.map(media_card_progress).unwrap_or_default();
    let watched = progress >= 0.999;
    let card_path = media
        .path
        .strip_prefix(root)
        .ok()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|| media.title.clone());
    let watch_key = if tv {
        media
            .path
            .components()
            .next()
            .map(|component| component.as_os_str().to_string_lossy().into_owned())
            .unwrap_or_else(|| card_path.clone())
    } else {
        card_path.clone()
    };
    let allow_metadata_actions = is_metadata_library(&library.kind);
    let allow_cover_upload = !is_audiobook_library(&library.kind);
    let metadata_action_path = if allow_metadata_actions {
        let action_path = if tv {
            media
                .path
                .components()
                .next()
                .map(|component| std::path::PathBuf::from(component.as_os_str()))
                .unwrap_or_default()
        } else {
            media
                .path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| media.path.clone())
        };
        serde_json::json!({
            "library": library_index,
            "path": action_path.to_string_lossy(),
        })
    } else {
        serde_json::Value::Null
    };
    let mut card = serde_json::json!({
        "key": crate::media_store::short_id(&media.id),
        "kind": if tv { "tv" } else if is_image { "image" } else { "media" },
        // A video living in an images library is marked so the client can
        // badge its thumbnail with a play button (photos never get one).
        "videoBadge": crate::harbinger::images::is_image_library(&library.kind) && !is_image,
        "mediaId": crate::media_store::short_id(&media.id),
        "href": href,
        "title": title,
        "subtitle": subtitle,
        "details": details,
        // A TV episode card on Home/search shows the series poster; only the
        // season view lists episodes with their individual stills.
        "cover": if tv {
            group_artwork_url(&media.id, "cover")
        } else {
            media_cover_url(&media.id)
        },
        "artworkCacheKey": if tv {
            Some(tv_show_id(library_index + 1, root, media))
        } else {
            None
        },
        // While this library's artwork work is running, cover-less cards say
        // "refreshing" instead of "unavailable" (client placeholder text).
        "backgroundWork": crate::harbinger::library_artwork_work_active(state, library_index),
        "progress": progress,
        "watched": watched,
        "unwatched": null,
        "library": library_index,
        "folder": folder_index,
        "path": card_path,
        "watchScope": "item",
        "watchKey": watch_key,
        "actions": {
            "info": true,
            "watched": !is_image,
            "removeFromContinue": show_remove_from_continue,
            "setCover": allow_cover_upload,
            "match": null,
            "metadata": metadata_action_path,
        },
        "related": crate::harbinger::cross_reference::links_json(&related),
    });
    if is_photo {
        card["placeholderUrl"] = serde_json::json!(photo_placeholder_url(media));
        if let Some(image) = image {
            card["imageWidth"] = serde_json::json!(image.width);
            card["imageHeight"] = serde_json::json!(image.height);
        }
    }
    card
}

/// Card JSON for a TV show (top-level TV grid) — the client show card.
fn show_card_json(
    state: &AppState,
    show: &crate::harbinger::PlexTvShowGroup,
    library: &ConfigLibrary,
    section_metadata: &HashMap<String, serde_json::Value>,
    library_index: usize,
) -> Option<serde_json::Value> {
    let representative = show.episodes.iter().max_by_key(|episode| {
        section_metadata
            .get(&episode.id)
            .and_then(|metadata| metadata.get("mplex_last_viewed_at"))
            .and_then(serde_json::Value::as_i64)
            .unwrap_or_default()
    })?;
    let source_root = library
        .folders
        .iter()
        .find(|root| representative.path.starts_with(root))?;
    let show_path = representative.path.strip_prefix(source_root).ok()?.components().next()?;
    let show_path_buf = std::path::PathBuf::from(show_path.as_os_str());
    let folder_index = library
        .folders
        .iter()
        .position(|root| representative.path.starts_with(root))
        .unwrap_or_default();
    let folder_query = (folder_index > 0)
        .then(|| format!("folder={folder_index}&"))
        .unwrap_or_default();
    let href = tv_show_href(&folder_query, library_index + 1, source_root, representative);
    let progress = average_media_progress(&show.episodes, section_metadata);
    let unwatched = unwatched_episode_count(
        &show.episodes,
        &library.folders,
        section_metadata,
    );
    let season_count = show
        .episodes
        .iter()
        .filter_map(|episode| {
            library
                .folders
                .iter()
                .find(|root| episode.path.starts_with(root))
                .and_then(|root| tv_season_number(root, &episode.path))
        })
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let season_label = format!(
        "{season_count} season{}",
        if season_count == 1 { "" } else { "s" }
    );
    let show_path_lossy = show_path_buf.to_string_lossy();
    let show_year = identity_year(section_metadata, &representative.id, &show.title);
    let related = crate::harbinger::cross_reference::links_for(
        state,
        &crate::harbinger::cross_reference::tv_identity(
            library_index,
            &show_path_lossy,
            &show.title,
            show_year,
        ),
    );
    Some(serde_json::json!({
        "key": crate::media_store::short_id(&representative.id),
        "kind": "show",
        "mediaId": crate::media_store::short_id(&representative.id),
        "href": href,
        "title": show.title,
        "subtitle": season_label,
        "details": null,
        // A TV show's card is the show's poster, not the representative
        // episode's still.
        "cover": group_artwork_url(&representative.id, "cover"),
        "artworkCacheKey": tv_show_id(library_index + 1, source_root, representative),
        "progress": progress,
        "watched": unwatched == 0 && !show.episodes.is_empty(),
        "unwatched": unwatched,
        "library": library_index,
        "folder": folder_index,
        "path": show_path_buf.to_string_lossy().into_owned(),
        "watchScope": "show",
        "watchKey": show_path_lossy.into_owned(),
        "actions": {
            "info": true,
            "watched": false,
            "removeFromContinue": false,
            "setCover": true,
            "match": null,
            "metadata": { "library": library_index, "path": show_path_buf.to_string_lossy() },
        },
        "related": crate::harbinger::cross_reference::links_json(&related),
    }))
}

/// Folder card JSON — mirrors `folder_card`.
pub(crate) fn folder_card_json(
    name: &str,
    relative: &std::path::Path,
    library: Option<usize>,
    folder: Option<usize>,
    preview_id: Option<&str>,
    cover_id: Option<&str>,
    banner_id: Option<&str>,
    media_count: usize,
) -> serde_json::Value {
    let location_query = format!(
        "{}{}",
        library
            .map(|index| format!("library={index}&"))
            .unwrap_or_default(),
        folder
            .map(|index| format!("folder={index}&"))
            .unwrap_or_default()
    );
    serde_json::json!({
        "kind": "folder",
        "name": name,
        "href": format!("/?{}path={}", location_query, url_encode(&relative.to_string_lossy())),
        "mediaCount": media_count,
        // The folder's preview plays by media id like every other stream
        // (@rules.harbinger.media_artwork_ids).
        "preview": preview_id.map(web_stream_url),
        // The preview card's still comes from the same server-side cover URL
        // the SSR card uses — poster or generated frame grab, never a
        // client-side seek.
        "previewCover": preview_id.map(|id| item_artwork_url(id, "cover")),
        // Folder artwork is addressed by a media id in the folder
        // (@rules.harbinger.media_artwork_ids).
        "cover": cover_id.map(|id| group_artwork_url(id, "cover")),
        "banner": banner_id.map(|id| group_artwork_url(id, "banner")),
    })
}

fn audiobook_home_card_json(
    state: &AppState,
    item: &crate::audiobookshelf::catalog::Item,
    source: &crate::audiobookshelf::catalog::Library,
    saved_progress: (i64, Option<i64>, bool),
) -> serde_json::Value {
    let (folder_index, relative) = source
        .folders
        .iter()
        .enumerate()
        .find_map(|(index, folder)| {
            item.path
                .strip_prefix(std::path::Path::new(&folder.full_path))
                .ok()
                .map(|path| (index, path.to_path_buf()))
        })
        .unwrap_or_else(|| (0, std::path::PathBuf::from(&item.rel_path)));
    audiobook_card_json(
        state,
        item,
        &relative,
        source.source_index,
        (folder_index > 0).then_some(folder_index),
        saved_progress,
    )
}

/// Card JSON for an audiobook catalog item — mirrors `audiobook_media_card`.
fn audiobook_card_json(
    state: &AppState,
    item: &crate::audiobookshelf::catalog::Item,
    relative: &std::path::Path,
    library_index: usize,
    folder: Option<usize>,
    saved_progress: (i64, Option<i64>, bool),
) -> serde_json::Value {
    // The navigation id addresses the page (the same id that names the
    // stored object directory); the stable id addresses the cover
    // (@rules.harbinger.media_artwork_ids).
    let href = format!(
        "/?id={}",
        url_encode(&crate::media_store::short_id(&item.id))
    );
    let mut details_parts = Vec::new();
    if !item.metadata.series.is_empty() {
        details_parts.push(
            item.metadata
                .series
                .iter()
                .map(|series| crate::harbinger::library_sort::series_label(series))
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    if !item.metadata.narrators.is_empty() {
        details_parts.push(format!(
            "Narrated by {}",
            item.metadata.narrators.join(", ")
        ));
    }
    let details = details_parts.join(" · ");
    let cover = item_artwork_url_with_version(&item.id, "cover", item.cover_version);
    let (position, duration, watched) = saved_progress;
    let progress = if watched {
        1.0
    } else {
        match duration {
            Some(duration) if duration > 0 => (position as f64 / duration as f64).clamp(0.0, 1.0),
            _ => 0.0,
        }
    };
    let related = crate::harbinger::cross_reference::links_for(
        state,
        &crate::harbinger::cross_reference::audiobook_identity(library_index, item),
    );
    serde_json::json!({
        "key": crate::media_store::short_id(&item.id),
        "kind": "audiobook",
        "itemId": crate::media_store::short_id(&item.id),
        "href": href,
        "title": item.title,
        "subtitle": item.author,
        "details": (!details.is_empty()).then_some(details),
        "cover": cover,
        "progress": progress,
        "watched": watched,
        "unwatched": watched.then_some(0usize),
        "backgroundWork": crate::harbinger::library_artwork_work_active(state, library_index),
        "library": library_index,
        "folder": folder,
        "path": relative.to_string_lossy().into_owned(),
        "watchScope": "audiobook",
        "watchKey": relative.to_string_lossy().into_owned(),
        "actions": {
            "info": true,
            "watched": true,
            "removeFromContinue": !watched && position > 0,
            "setCover": true,
            "match": "audiobook",
            "metadata": null,
        },
        "related": crate::harbinger::cross_reference::links_json(&related),
    })
}

/// Live search results as JSON (video + books + audiobooks) — the
/// client-side counterpart of `web_search_results_markup`.
/// Resolve canonical paths in one batch on the blocking pool: search dedup
/// must never run a blocking `canonicalize` per item on a Tokio worker
/// (@rules.harbinger.no_request_storms). A path that fails to resolve keeps
/// its original value, the same fallback the inline calls used.
async fn canonicalize_paths(
    paths: Vec<std::path::PathBuf>,
) -> HashMap<std::path::PathBuf, std::path::PathBuf> {
    tokio::task::spawn_blocking(move || {
        paths
            .into_iter()
            .map(|path| {
                let canonical = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
                (path, canonical)
            })
            .collect()
    })
    .await
    .unwrap_or_default()
}

async fn web_api_search_results(
    state: &AppState,
    config: &Config,
    media_index: &[Media],
    metadata_by_library: &[Arc<HashMap<String, serde_json::Value>>],
    user_id: &str,
    query: &str,
) -> Vec<serde_json::Value> {
    let needle = query.to_lowercase();
    let mut results = Vec::new();
    let mut seen_paths = std::collections::HashSet::new();
    let media_paths = media_index
        .iter()
        .map(|media| media.path.clone())
        .collect::<Vec<_>>();
    let canonical_paths = canonicalize_paths(media_paths).await;
    for hit in search_media_matches(
        &canonical_paths,
        &config.libraries,
        metadata_by_library,
        media_index,
        &needle,
        &mut seen_paths,
    ) {
        results.push(media_card_json(
            state,
            hit.media,
            hit.library,
            hit.metadata,
            None,
            hit.root,
            hit.library_index,
            false,
        ));
    }
    let book_catalog = crate::books::catalog::Catalog::load_async(state).await;
    results.extend(crate::books::api::search_works_json(
        state,
        user_id,
        query,
        &book_catalog,
    ));
    let audiobook_catalog = crate::audiobookshelf::catalog::Catalog::load_async(state).await;
    let progress_map = audiobook_progress_map(state);
    let matched_audiobooks = audiobook_catalog
        .libraries
        .iter()
        .flat_map(|library| library.items.iter().map(move |item| (library, item)))
        .filter(|(_library, item)| audiobook_item_matches(item, &needle))
        .collect::<Vec<_>>();
    let audiobook_paths = matched_audiobooks
        .iter()
        .map(|(_library, item)| item.path.clone())
        .collect::<Vec<_>>();
    let audiobook_canonical = canonicalize_paths(audiobook_paths).await;
    for (library, item) in matched_audiobooks {
        let canonical = audiobook_canonical
            .get(&item.path)
            .cloned()
            .unwrap_or_else(|| item.path.clone());
        if !seen_paths.insert(canonical) {
            continue;
        }
        let saved_progress = progress_map.get(&item.id).copied().unwrap_or((0, None, false));
        results.push(audiobook_home_card_json(
            state,
            item,
            library,
            saved_progress,
        ));
    }
    results
}

#[derive(Deserialize)]
pub(crate) struct WebApiHomeQuery {
    pub(crate) search: Option<String>,
}

/// `GET /api/web/home` — home page data: libraries, continue watching,
/// recently added, and live search results.
pub(crate) async fn api_web_home(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<WebApiHomeQuery>,
) -> Response {
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let media_index = media_snapshot(&state);
    let metadata_by_library: Vec<Arc<HashMap<String, serde_json::Value>>> = config
        .libraries
        .iter()
        .enumerate()
        .map(|(index, _)| plex_section_metadata(&state, index + 1))
        .collect();

    let mut libraries = Vec::new();
    for (index, library) in config.libraries.iter().enumerate() {
        if !library.enabled {
            continue;
        }
        let artwork = library_artwork(&state, library, index)
            .await
            .map(|artwork| {
                let banner = artwork.covers.first().cloned();
                serde_json::json!({
                    "covers": artwork.covers,
                    "cacheKeys": artwork.cache_keys,
                    "banner": banner,
                })
            })
            .unwrap_or(serde_json::Value::Null);
        libraries.push(serde_json::json!({
            "id": index,
            "name": library.name,
            "kind": library.kind,
            "label": library_kind_label(&library.kind),
            "emoji": library_kind_emoji(&library.kind),
            "href": format!("/?library={index}"),
            "folders": library.folders.len(),
            "artwork": artwork,
        }));
    }

    let user_id = crate::books::progress::web_user_id(&state, &headers);
    let (continue_items, recent_items) =
        home_shelves_data(&state, &config, &media_index[..]).await;
    let (continue_listening_cards, continue_reading_cards, continue_series_cards) =
        home_book_continue_shelves(&state, &config, &user_id);
    // Photos can surface on the home shelves; batch their EXIF taken dates
    // once so the card subtitles don't fan out per item.
    let home_image_ids: Vec<String> = continue_items
        .iter()
        .chain(recent_items.iter())
        .filter(|item| config.libraries[item.library_index].kind == "images")
        .map(|item| item.media.id.clone())
        .collect();
    let home_image_infos = crate::harbinger::images::image_info_batch(&state, &home_image_ids);
    let continue_cards: Vec<serde_json::Value> = continue_items
        .iter()
        .map(|item| {
            media_card_json(
                &state,
                &item.media,
                &config.libraries[item.library_index],
                metadata_by_library
                    .get(item.library_index)
                    .and_then(|items| items.get(&item.media.id)),
                home_image_infos.get(&item.media.id),
                &item.root,
                item.library_index,
                true,
            )
        })
        .collect();
    let mut recent_cards: Vec<serde_json::Value> = recent_items
        .iter()
        .map(|item| {
            media_card_json(
                &state,
                &item.media,
                &config.libraries[item.library_index],
                metadata_by_library
                    .get(item.library_index)
                    .and_then(|items| items.get(&item.media.id)),
                home_image_infos.get(&item.media.id),
                &item.root,
                item.library_index,
                false,
            )
        })
        .collect();
    if recent_cards.len() < crate::harbinger::WEB_HOME_SHELF_LIMIT {
        recent_cards.extend(crate::books::api::recent_works_json(
            &state,
            &user_id,
            crate::harbinger::WEB_HOME_SHELF_LIMIT - recent_cards.len(),
        ));
    }

    let search = match query.search.as_deref().unwrap_or_default().trim() {
        query if query.is_empty() => serde_json::Value::Null,
        query => serde_json::json!({
            "query": query,
            "results": web_api_search_results(
                &state,
                &config,
                &media_index[..],
                &metadata_by_library,
                &user_id,
                query,
            )
            .await,
        }),
    };

    Json(serde_json::json!({
        "libraries": libraries,
        "continueWatching": continue_cards,
        "continueListening": continue_listening_cards,
        "continueSeries": continue_series_cards,
        "continueReading": continue_reading_cards,
        "recentlyAdded": recent_cards,
        "search": search,
    }))
    .into_response()
}

/// `GET /api/web/library` — library grid data for every media kind: movie
/// top-level and folder browsing, TV show grid, book work grid, and audiobook
/// item grid. Watch pages, readers, overviews, audiobook details, and TV
/// show/season views answer 404 so the client router falls back to the
/// in-page HTML path.
pub(crate) async fn api_web_library(
    State(s): State<AppState>,
    headers: HeaderMap,
    Query(mut query): Query<WebPath>,
) -> Response {
    if query.play.is_some()
        || query.episode.is_some()
        || query.chapter.is_some()
        || query.at.is_some()
        || query.char_offset.is_some()
        || query.last.is_some()
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    if query.view.is_some() || query.season.is_some() {
        return StatusCode::NOT_FOUND.into_response();
    }
    if let Some(id) = query.id.clone() {
        // Media ids are watch pages, book ids belong to /api/web/books.
        let _ = media_for_item_id(&s, &id);
        return StatusCode::NOT_FOUND.into_response();
    }
    if query.library.is_none() {
        query.library = s
            .config
            .lock()
            .ok()
            .and_then(|config| (!config.libraries.is_empty()).then_some(0));
    }
    let Some(library_index) = query.library else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(library) = s
        .config
        .lock()
        .ok()
        .and_then(|config| config.libraries.get(library_index).cloned())
        .filter(|library| library.enabled)
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let relative = match clean_relative_path(query.path.as_deref().unwrap_or("")) {
        Some(path) => path,
        None => return StatusCode::BAD_REQUEST.into_response(),
    };
    if contains_hidden_component(&relative) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let sort_mode = crate::harbinger::library_sort::LibrarySort::parse(query.sort.as_deref());
    let offset = query.offset.unwrap_or(0);
    match library.kind.as_str() {
        "books" => {
            return api_web_book_grid(
                &s,
                &headers,
                &query,
                &library,
                library_index,
                &relative,
                sort_mode,
                offset,
            )
            .await;
        }
        "audiobooks" => {
            return api_web_audiobook_grid(
                &s,
                &query,
                &library,
                library_index,
                sort_mode,
                offset,
            )
            .await;
        }
        _ => {}
    }
    let tv = library.kind == "tv";
    // Any TV path is a show or season view (HTML); only the TV top level is a grid.
    if tv && !relative.as_os_str().is_empty() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let library_root = selected_library_folder_root(&s, Some(library_index), query.folder);
    let requested_path = match web_path(&s, &library_root, &relative).await {
        Ok(path) => path,
        Err(status) => return status.into_response(),
    };
    if !requested_path.is_dir() {
        // A movie file path is the watch page.
        return StatusCode::NOT_FOUND.into_response();
    }
    let directory = requested_path;
    let media_index = media_snapshot(&s);
    let section_metadata = plex_section_metadata(&s, library_index + 1);
    let sidecar_mode = s
        .config
        .lock()
        .is_ok_and(|config| config.metadata_storage == "media");

    let mut items: Vec<serde_json::Value> = Vec::new();
    let has_more: bool;
    let mut timeline: Option<serde_json::Value> = None;

    let media_sort_key = |item: &Media| {
        media_library_sort_key(item, &section_metadata).with_size(item.size)
    };

    if tv {
        let mut media: Vec<&Media> = media_index
            .iter()
            .filter(|item| media_in_library(item, &library))
            .collect();
        let mut seen_paths = std::collections::HashSet::new();
        media.retain(|item| seen_paths.insert(item.path.clone()));
        crate::harbinger::library_sort::sort_items(&mut media, sort_mode, |item| {
            media_sort_key(*item)
        });
        let mut shows = plex_tv_show_groups(
            library_index + 1,
            &library.folders,
            media.iter().copied(),
        );
        crate::harbinger::library_sort::sort_items(&mut shows, sort_mode, |show| {
            show_library_sort_key(show, &library.folders, &section_metadata)
                .with_size(show.episodes.iter().map(|episode| episode.size).sum())
        });
        let (range, more) = library_page_bounds(shows.len(), offset);
        has_more = more;
        for show in &shows[range] {
            if let Some(card) =
                show_card_json(&s, show, &library, &section_metadata, library_index)
            {
                items.push(card);
            }
        }
    } else if relative.as_os_str().is_empty() {
        let mut media: Vec<Media> = media_index
            .iter()
            .filter(|item| media_in_library(item, &library))
            .cloned()
            .collect();
        let mut seen_paths = std::collections::HashSet::new();
        media.retain(|item| seen_paths.insert(item.path.clone()));
        let is_images = crate::harbinger::images::is_image_library(&library.kind);
        // Photos: batch the library's EXIF index once so the sort keys (taken
        // date, indexed date) and card subtitles don't fan out per item.
        let image_infos: std::collections::HashMap<
            String,
            crate::harbinger::images::ImageInfo,
        > = if is_images {
            let ids: Vec<String> = media.iter().map(|item| item.id.clone()).collect();
            crate::harbinger::images::image_info_batch(&s, &ids)
        } else {
            std::collections::HashMap::new()
        };
        if is_images {
            sort_image_media(&mut media, &image_infos, sort_mode);
        } else {
            crate::harbinger::library_sort::sort_items(&mut media, sort_mode, &media_sort_key);
        }
        // Date-sorted image grids carry the month timeline for the client's
        // right-edge rail; every other grid answers null.
        if is_images && sort_mode == crate::harbinger::library_sort::LibrarySort::Published {
            timeline = image_timeline_points(&media, &image_infos);
            tracing::info!(
                tag = "hb",
                library = %library.name,
                items = media.len(),
                points = timeline
                    .as_ref()
                    .and_then(|value| value.as_array())
                    .map_or(0, |points| points.len()),
                "image grid date timeline computed"
            );
        }
        let (range, more) = library_page_bounds(media.len(), offset);
        has_more = more;
        for media_item in &media[range] {
            let Some(source_root) = library
                .folders
                .iter()
                .find(|root| media_item.path.starts_with(root))
            else {
                continue;
            };
            items.push(media_card_json(
                &s,
                media_item,
                &library,
                section_metadata.get(&media_item.id),
                image_infos.get(&media_item.id),
                source_root,
                library_index,
                false,
            ));
        }
    } else {
        // Movie folder browsing: subfolder cards + media cards.
        let mut directories = Vec::new();
        let mut files = Vec::new();
        let mut entries = match tokio::fs::read_dir(&directory).await {
            Ok(entries) => entries,
            Err(_) => return StatusCode::NOT_FOUND.into_response(),
        };
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            let Ok(file_type) = entry.file_type().await else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let child_relative = relative.join(&name);
            if file_type.is_dir() {
                directories.push((name, child_relative));
            } else if file_type.is_file()
                && web_library_media_type(Some(library.kind.as_str()), false, &path)
            {
                files.push((child_relative, path));
            }
        }
        directories.sort_by_key(|(name, _)| name.to_ascii_lowercase());
        files.sort_by_key(|(relative, _)| relative.to_string_lossy().to_lowercase());
        // Folders list first, then files, paginated one window at a time
        // (`@rules.harbinger.library_infinite_scroll`).
        let total = directories.len() + files.len();
        let (range, more) = library_page_bounds(total, offset);
        has_more = more;
        let dir_total = directories.len();
        let dir_end = range.end.min(dir_total);
        let dir_range = range.start..dir_end;
        let file_range = range.start.saturating_sub(dir_total)
            ..range.end.saturating_sub(dir_total);
        for (name, child_relative) in &directories[dir_range.clone()] {
            let folder_path = directory.join(name);
            let media_count =
                media_file_count(&folder_path, false, Some(library.kind.as_str())).await;
            if media_count == 0 {
                continue;
            }
            let preview = first_media_file(&folder_path, false, Some(library.kind.as_str()))
                .await
                .and_then(|path| path.strip_prefix(&library_root).ok().map(PathBuf::from));
            let preview_id = preview_media_id(&media_index, &library_root, preview.as_deref());
            let cover_id = (sidecar_mode
                && tokio::fs::metadata(folder_path.join(".hbgr/cover.jpg"))
                    .await
                    .is_ok())
            .then(|| representative_media_id(&media_index, &folder_path))
            .flatten();
            let banner_id = (sidecar_mode
                && tokio::fs::metadata(folder_path.join(".hbgr/banner.jpg"))
                    .await
                    .is_ok())
            .then(|| representative_media_id(&media_index, &folder_path))
            .flatten();
            items.push(folder_card_json(
                name,
                child_relative,
                Some(library_index),
                query.folder,
                preview_id.as_deref(),
                cover_id.as_deref(),
                banner_id.as_deref(),
                media_count,
            ));
        }
        for (child_relative, _path) in &files[file_range.clone()] {
            if let Some(media) =
                web_media_for_relative(&s, &library_root, child_relative).await
            {
                let source_root = library
                    .folders
                    .iter()
                    .find(|root| media.path.starts_with(root))
                    .unwrap_or(&library_root);
                items.push(media_card_json(
                    &s,
                    &media,
                    &library,
                    section_metadata.get(&media.id),
                    None,
                    source_root,
                    library_index,
                    false,
                ));
            }
        }
    }

    let mut breadcrumbs = Vec::new();
    let prefix = format!("library={library_index}&");
    let mut current = std::path::PathBuf::new();
    for component in relative.components() {
        if let std::path::Component::Normal(name) = component {
            current.push(name);
            breadcrumbs.push(serde_json::json!({
                "label": name.to_string_lossy(),
                "href": format!("/?{}path={}", prefix, url_encode(&current.to_string_lossy())),
            }));
        }
    }

    library_grid_response(
        &library,
        library_index,
        breadcrumbs,
        items,
        sort_mode,
        has_more,
        offset,
        timeline,
    )
}

/// `GET /api/web/item?id=<mid>` — resolve one item's view with a single
/// request: classify the item and redirect (307) to its kind's endpoint,
/// carrying the query through unchanged.
///
/// The SPA opens every `/?id=` item with this one request instead of probing
/// each kind's endpoint in parallel, where every kind that does not match
/// answers a 404 the browser logs as an error
/// (@rules.harbinger.ui_failure_feedback). Classification mirrors the kind
/// guards of the four endpoints: the media inventory (warm) owns video and
/// images, while books and audiobooks live in their own catalogs. Catalogs
/// are read cached-only — never rebuilt on this hot path
/// (@rules.harbinger.interactive_priority); a cold catalog for a configured
/// library redirects to the kind endpoint so it answers its preparing payload
/// and the client retries. An id nothing resolves answers 404 and the SPA
/// renders its not-found view.
pub(crate) async fn api_web_item(
    State(s): State<AppState>,
    RawQuery(query): RawQuery,
) -> Response {
    let query = query.unwrap_or_default();
    let parsed: WebPath = serde_urlencoded::from_str(&query).unwrap_or_default();
    let Some(id) = parsed
        .id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let redirect = |target: &str| {
        let suffix = if query.is_empty() {
            String::new()
        } else {
            format!("?{query}")
        };
        Redirect::temporary(&format!("{target}{suffix}")).into_response()
    };
    // The media inventory owns video and image items and is warm (the cached
    // inventory loads at startup), so classification never waits on it.
    if let Some((library_index, _, _, media)) = media_for_item_id(&s, id) {
        let library = s
            .config
            .lock()
            .ok()
            .and_then(|config| {
                config
                    .libraries
                    .get(library_index)
                    .filter(|library| library.enabled)
                    .cloned()
            });
        let Some(library) = library else {
            // A disabled library's item has no view, exactly as each kind
            // endpoint answers today.
            return StatusCode::NOT_FOUND.into_response();
        };
        let target = if is_book_library(&library.kind) {
            "/api/web/read"
        } else if is_audiobook_library(&library.kind) {
            "/api/web/audiobook"
        } else if crate::harbinger::images::is_image_library(&library.kind)
            && crate::harbinger::images::is_image_item(&media.path)
        {
            "/api/web/photo"
        } else {
            "/api/web/watch"
        };
        return redirect(target);
    }
    // Books and audiobooks live in their own catalogs, not the inventory.
    if crate::books::catalog::Catalog::cached(&s)
        .is_some_and(|catalog| catalog.find_id(id).is_some())
    {
        return redirect("/api/web/read");
    }
    if crate::audiobookshelf::catalog::Catalog::cached(&s)
        .is_some_and(|catalog| catalog.find_item(id).is_some())
    {
        return redirect("/api/web/audiobook");
    }
    // A cold catalog for a configured library may simply not know the item
    // yet: redirect to the kind endpoint so it answers its preparing payload
    // and the client retries, exactly as the parallel probes did. The config
    // guard is dropped before the cached reads — `Catalog::cached` locks the
    // config internally, so holding the guard across it would deadlock.
    let (has_book_library, has_audiobook_library) = {
        let config = s.config.lock().ok();
        let has = |is_kind: fn(&str) -> bool| {
            config.as_ref().is_some_and(|config| {
                config
                    .libraries
                    .iter()
                    .any(|library| library.enabled && is_kind(&library.kind))
            })
        };
        (has(is_book_library), has(is_audiobook_library))
    };
    if has_book_library && crate::books::catalog::Catalog::cached(&s).is_none() {
        return redirect("/api/web/read");
    }
    if has_audiobook_library && crate::audiobookshelf::catalog::Catalog::cached(&s).is_none() {
        return redirect("/api/web/audiobook");
    }
    // Nothing resolves the id: the item is genuinely gone.
    StatusCode::NOT_FOUND.into_response()
}

/// `GET /api/web/photo?id=<mid>` — photo viewer data for web/views/photo.js:
/// the card identity, EXIF rows, header chips, GPS position, the original
/// photo URL, and the sorted prev/next links and bounded filmstrip window.
/// An id that is not an image item (watch page, reader, audiobook detail)
/// answers 404; the SPA router reaches items through /api/web/item, which
/// redirects to the matching kind endpoint, so this 404 only answers a direct
/// wrong-kind request. A missing file answers 404 the same way the photo
/// artwork route does.
pub(crate) async fn api_web_photo(
    State(s): State<AppState>,
    Query(query): Query<WebPath>,
) -> Response {
    let Some(id) = query.id.as_deref().map(str::trim).filter(|id| !id.is_empty()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some((library_index, _folder_index, root, media)) = media_for_item_id(&s, id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(library) = s
        .config
        .lock()
        .ok()
        .and_then(|config| config.libraries.get(library_index).cloned())
        .filter(|library| library.enabled)
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    // Only image items have a photo view: a video in an `images` library is
    // a watch page, and books/audiobooks/movies have their own views.
    if !crate::harbinger::images::is_image_library(&library.kind)
        || !crate::harbinger::images::is_image_item(&media.path)
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    // The file may have disappeared since indexing; the viewer reports the
    // same missing state as the photo artwork route (a broken <img> with no
    // explanation is not a view).
    if !tokio::fs::metadata(&media.path)
        .await
        .is_ok_and(|metadata| metadata.is_file())
    {
        return StatusCode::NOT_FOUND.into_response();
    }

    // The EXIF summary, chips, and map mirror the viewer's facts: labels and
    // values are built here (one implementation) and rendered as data.
    let info = s
        .db
        .lock()
        .ok()
        .and_then(|db| crate::harbinger::images::image_info_read(&db, &media));
    let exif = info.as_ref().map(|info| &info.exif);
    let exif_str = |key: &str| -> Option<String> {
        exif.and_then(|exif| exif.get(key)).and_then(serde_json::Value::as_str).map(str::to_owned)
    };
    let exif_num = |key: &str| -> Option<f64> {
        exif.and_then(|exif| exif.get(key)).and_then(serde_json::Value::as_f64)
    };
    let mut rows: Vec<(&str, String)> = Vec::new();
    if let Some(info) = info.as_ref() {
        if info.taken_at > 0 {
            if let Some(date) = chrono::DateTime::from_timestamp(info.taken_at, 0) {
                rows.push(("Taken", date.format("%Y-%m-%d %H:%M").to_string()));
            }
        }
    }
    if let Some(value) = exif_str("camera") {
        rows.push(("Camera", value));
    }
    if let Some(value) = exif_str("lens") {
        rows.push(("Lens", value));
    }
    if let Some(value) = exif_num("aperture") {
        rows.push(("Aperture", format!("f/{value:.1}")));
    }
    if let Some(value) = exif_num("shutterSeconds") {
        let label = photo_exif_label(value, "s", true);
        if !label.is_empty() {
            rows.push(("Shutter", label));
        }
    }
    if let Some(value) = exif_num("iso") {
        if value > 0.0 {
            rows.push(("ISO", format!("{}", value.round())));
        }
    }
    if let Some(value) = exif_num("focalLengthMm") {
        rows.push(("Focal length", photo_exif_label(value, "mm", false)));
    }
    // The indexer stores the GPS position and altitude; the panel shows the
    // position on the embedded map but carries the numeric facts as rows too.
    if let (Some(latitude), Some(longitude)) = (exif_num("latitude"), exif_num("longitude")) {
        if latitude.abs() <= 90.0 && longitude.abs() <= 180.0 {
            rows.push(("Position", photo_exif_coordinates(latitude, longitude)));
            if let Some(altitude) = exif_num("altitudeMeters") {
                rows.push(("Altitude", photo_altitude_label(altitude)));
            }
        }
    }
    if let Some(info) = info.as_ref() {
        if info.width > 0 && info.height > 0 {
            rows.push(("Dimensions", format!("{} × {}", info.width, info.height)));
        }
    }
    rows.push(("File size", format_file_size(media.size)));
    if !media.container.is_empty() {
        rows.push(("Format", media.container.to_ascii_uppercase()));
    }

    let exif_rows: Vec<serde_json::Value> = rows
        .iter()
        .map(|(label, value)| {
            serde_json::json!({
                "id": format!("photo-exif-{}", slugify_label(label)),
                "label": label,
                "value": value,
            })
        })
        .collect();

    // Header chips: the at-most-three summary facts, then the ID chip that
    // ties the item to its id-keyed storage (the movie watch page's
    // convention). Both are built here so the renderer is pure markup.
    let mut chips: Vec<serde_json::Value> = rows
        .iter()
        .filter(|(label, _)| matches!(*label, "Taken" | "Dimensions" | "File size"))
        .take(3)
        .map(|(label, value)| {
            serde_json::json!({
                "id": format!("photo-chip-{}", slugify_label(label)),
                "text": value,
            })
        })
        .collect();
    chips.push(serde_json::json!({
        "id": "photo-id-chip",
        "text": format!("ID: {}", crate::media_store::short_id(&media.id)),
    }));

    // Embedded map when the photo's EXIF carries a GPS position.
    let map = match (exif_num("latitude"), exif_num("longitude")) {
        (Some(latitude), Some(longitude))
            if latitude.abs() <= 90.0 && longitude.abs() <= 180.0 =>
        {
            Some(media_info_map(latitude, longitude))
        }
        _ => None,
    };

    // Prev/next follow the grid's active sort order — the same items the
    // neighboring cards show (DRY with the grid through
    // sorted_image_library_media). The library is the URL's when it names a
    // valid one, otherwise the item's own.
    let media_index = media_snapshot(&s);
    let (prev_href, next_href, filmstrip) =
        photo_view_browse_for_query(&s, &query, &media, &media_index);

    let title = media
        .path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| media.title.clone());
    Json(serde_json::json!({
        "item": media_card_json(&s, &media, &library, None, info.as_ref(), &root, library_index, false),
        "library": { "id": library_index, "name": library.name, "kind": library.kind },
        "photo": {
            "title": title,
            "photoUrl": item_artwork_url(&media.id, "photo"),
            "placeholderUrl": photo_placeholder_url(&media),
            "width": info.as_ref().map(|info| info.width),
            "height": info.as_ref().map(|info| info.height),
            "infoUrl": web_info_url(&media.id),
            "exif": exif_rows,
            "chips": chips,
            "map": map,
        },
        "navigation": { "prev": prev_href, "next": next_href },
        "filmstrip": filmstrip,
    }))
    .into_response()
}

#[derive(Deserialize)]
pub(crate) struct AudiobookBookmarkRequest {
    /// The audiobook item's 7-char MID (a full stable id still resolves).
    id: String,
    /// Bookmark timestamp in seconds.
    time: f64,
    /// Bookmark label (the chapter or track title at the timestamp).
    title: String,
}

/// `GET /api/web/audiobook` — audiobook detail/player data for
/// web/views/audiobook.js: the card identity (the shared serializer), the
/// metadata the detail view shows, tracks addressed by id + track index,
/// chapters, saved progress, the persisted bookmarks, the cover, the
/// cross-reference links (the card's `related`), and the library's other
/// items ("More in Audiobooks").
///
/// The item resolves by its 7-char MID (`?id=`) or by a legacy
/// `?library=&path=` link (@rules.harbinger.media_artwork_ids: new links stay
/// id-only). A cold catalog answers the grid's preparing payload — the
/// client shows the note and retries — instead of blocking on a cold build
/// (@rules.harbinger.interactive_priority).
pub(crate) async fn api_web_audiobook(
    State(s): State<AppState>,
    Query(query): Query<WebPath>,
) -> Response {
    let Some(catalog) = crate::audiobookshelf::catalog::Catalog::cached_or_refresh(&s).await
    else {
        return Json(serde_json::json!({ "preparing": true })).into_response();
    };
    // Strictly MID-only: an item is addressed by its id. No legacy
    // `library`+`path` resolution — Harbinger is in alpha.
    let resolved: Option<(crate::audiobookshelf::catalog::Item, usize)> =
        query
            .id
            .as_deref()
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .and_then(|id| {
            catalog.find_item(id).and_then(|item| {
                catalog
                    .item_library(item)
                    .map(|library| (item.clone(), library.source_index))
            })
        });
    let Some((mut item, library_index)) = resolved else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(library) = s
        .config
        .lock()
        .ok()
        .and_then(|config| config.libraries.get(library_index).cloned())
        .filter(|library| library.enabled)
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !is_audiobook_library(&library.kind) {
        return StatusCode::NOT_FOUND.into_response();
    }
    // Opening an item page re-reads its stored metadata.json so edits show
    // up immediately, without a catalog rebuild or restart (the retired
    // server page did the same).
    crate::audiobookshelf::catalog::refresh_item_metadata(&s, library_index, &mut item);

    let book = &item.metadata;
    let chapters = item.chapters();
    let chapter_end = chapters.last().map(|chapter| chapter.end).unwrap_or_default();
    let duration = item.duration.max(chapter_end).max(0.0);
    let saved_progress = audiobook_saved_progress(&s, &item.id);
    let (saved_position, saved_duration, watched) = saved_progress;
    let saved_seconds = if watched {
        duration
    } else {
        let reported = if saved_duration.unwrap_or_default() > 0 {
            saved_position as f64 / saved_duration.unwrap() as f64 * duration
        } else {
            saved_position as f64 / 1000.0
        };
        reported.clamp(0.0, duration)
    };
    let total_size = item.audio_files.iter().map(|file| file.size).sum::<u64>();
    // Tracks are addressed by the audiobook's 7-char item id and the track
    // index, never by a filesystem path
    // (@rules.harbinger.media_artwork_ids).
    let tracks: Vec<serde_json::Value> = item
        .audio_files
        .iter()
        .map(|file| {
            let estimated_duration = if file.duration > 0.0 {
                file.duration
            } else if total_size > 0 {
                duration * file.size as f64 / total_size as f64
            } else if !item.audio_files.is_empty() {
                duration / item.audio_files.len() as f64
            } else {
                0.0
            };
            let mut meta = vec![clock_duration(file.duration)];
            if file.size > 0 {
                meta.push(format_file_size(file.size));
            }
            serde_json::json!({
                "index": file.index,
                "title": file.title,
                "name": std::path::Path::new(&file.rel_path)
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or(&file.title),
                "duration": estimated_duration,
                "meta": meta.join(" · "),
                "url": web_stream_url_for_track(&item.id, file.index),
            })
        })
        .collect();
    let chapters_json: Vec<serde_json::Value> = chapters
        .iter()
        .map(|chapter| {
            serde_json::json!({
                "id": chapter.id,
                "title": chapter.title,
                "start": chapter.start,
                "end": chapter.end,
            })
        })
        .collect();

    // The facts panel: the same selection and ordering the detail page used,
    // capped at six tiles. Labels and values are formatted here (one
    // implementation) and rendered as data.
    let published = if book.published_year.is_empty() {
        book.published_date.as_str()
    } else {
        book.published_year.as_str()
    };
    let mut facts: Vec<serde_json::Value> = Vec::new();
    if !book.publisher.is_empty() {
        facts.push(serde_json::json!({ "label": "Publisher", "value": book.publisher }));
    }
    if !published.is_empty() {
        facts.push(serde_json::json!({ "label": "Release Year", "value": published }));
    }
    if !book.language.is_empty() {
        facts.push(serde_json::json!({ "label": "Language", "value": book.language }));
    }
    let identifier = if !book.asin.is_empty() {
        Some(book.asin.as_str())
    } else if !book.isbn.is_empty() {
        Some(book.isbn.as_str())
    } else {
        None
    };
    if let Some(identifier) = identifier {
        facts.push(serde_json::json!({ "label": "ASIN / ISBN", "value": identifier }));
    }
    let format_label = item
        .audio_files
        .first()
        .map(|file| {
            std::path::Path::new(&file.rel_path)
                .extension()
                .and_then(|extension| extension.to_str())
                .map(|extension| extension.to_ascii_uppercase())
                .unwrap_or_else(|| "AUDIO".to_owned())
        })
        .unwrap_or_else(|| "AUDIO".to_owned());
    let bitrate_label = if duration > 0.0 && item.size > 0 {
        format!(
            "{} · {} kbps",
            format_label,
            ((item.size as f64 * 8.0) / duration / 1000.0).round() as i64
        )
    } else {
        format_label.clone()
    };
    facts.push(serde_json::json!({ "label": "Format & Bitrate", "value": bitrate_label }));
    if item.size > 0 {
        facts.push(serde_json::json!({ "label": "File Size", "value": format_file_size(item.size) }));
    }
    facts.truncate(6);

    // The matched badge: provider, matched title, and the manual/automatic
    // and cover-kept facts, as the detail page's details element showed them.
    let match_info = book
        .match_provider
        .as_deref()
        .filter(|provider| !provider.trim().is_empty())
        .map(|provider| {
            let provider_name = crate::audiobookshelf::providers::Provider::from_key(provider)
                .map(|provider| provider.display_name())
                .unwrap_or(provider);
            let provider_id = book
                .match_provider_id
                .as_deref()
                .filter(|id| !id.trim().is_empty());
            let entry_url = provider_id
                .and_then(|id| crate::audiobookshelf::providers::provider_entry_url(provider, id));
            serde_json::json!({
                "providerName": provider_name,
                "matchedTitle": book.title.as_deref().unwrap_or(&item.title),
                "mode": if book.match_manual { "Manual match" } else { "Automatic match" },
                "cover": if book.cover_kept { "Kept current cover" } else { "Replaced with matched cover" },
                "providerId": provider_id,
                "entryUrl": entry_url,
            })
        });

    // Genre/tag chips: deduplicated, capped at six, in order.
    let mut genre_tags: Vec<String> = Vec::new();
    for genre in book.genres.iter().chain(book.tags.iter()) {
        let genre = genre.trim();
        if genre.is_empty() || genre_tags.iter().any(|existing| existing == genre) {
            continue;
        }
        if genre_tags.len() >= 6 {
            break;
        }
        genre_tags.push(genre.to_owned());
    }

    let description_source = if item.description.trim().is_empty() {
        "No book description is available in metadata.json."
    } else {
        &item.description
    };
    // The rich description is one of the documented HTML fields; it is
    // sanitized server-side.
    let description = description_html(description_source);

    // "More in Audiobooks": the library's other items, as the detail page's
    // related section showed them.
    let more_in_library: Vec<serde_json::Value> = catalog
        .libraries
        .iter()
        .find(|candidate| candidate.id == item.library_id || candidate.source_index == library_index)
        .map(|catalog_library| {
            catalog_library
                .items
                .iter()
                .filter(|other| other.id != item.id)
                .take(3)
                .map(|other| {
                    let other_id = crate::media_store::short_id(&other.id);
                    serde_json::json!({
                        "key": other_id,
                        "title": other.title,
                        "author": other.author,
                        "cover": item_artwork_url_with_version(&other.id, "cover", other.cover_version),
                        "durationLabel": clock_duration(other.duration),
                        "href": format!("/?id={}", url_encode(&other_id)),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    // The bookmarks persisted for this item — the same storage the ABS
    // surface reads and writes (@rules.dry).
    let bookmarks: Vec<serde_json::Value> =
        crate::audiobookshelf::api::read_bookmarks(&s, USER_ID, Some(&item.id))
            .iter()
            .map(crate::audiobookshelf::api::bookmark_json)
            .collect();

    let folder_index = library
        .folders
        .iter()
        .position(|folder| item.path.starts_with(folder))
        .unwrap_or(0);
    let relative = std::path::PathBuf::from(&item.rel_path);
    // The detail cover must agree with what the artwork route serves: the
    // cover file that exists now (catalog path or the sidecar's stored
    // cover), not the build-time cover_path alone — an extracted cover
    // lands in the sidecar after the catalog build (@rules.dry).
    let sidecar = crate::audiobookshelf::catalog::item_sidecar_dir(&s, library_index, &item);
    let cover = crate::audiobookshelf::catalog::existing_cover(&item, &sidecar)
        .is_some()
        .then(|| item_cover_full_url_with_version(&item.id, item.cover_version));
    Json(serde_json::json!({
        "item": audiobook_card_json(&s, &item, &relative, library_index, (folder_index > 0).then_some(folder_index), saved_progress),
        "library": { "id": library_index, "name": library.name, "kind": library.kind },
        "audiobook": {
            "title": item.title,
            "subtitle": (!book.subtitle.trim().is_empty()).then(|| book.subtitle.trim().to_owned()),
            "author": if item.author.is_empty() {
                (!book.authors.is_empty()).then(|| book.authors.join(", "))
            } else {
                Some(item.author.clone())
            },
            "narrators": book.narrators,
            "series": book.series.first().cloned(),
            "genres": genre_tags,
            "descriptionHtml": description,
            "published": (!published.is_empty()).then(|| published.to_owned()),
            "match": match_info,
            "duration": duration,
            "position": saved_seconds,
            "watched": watched,
            "tracks": tracks,
            "chapters": chapters_json,
            "cover": cover,
            "facts": facts,
            "format": format_label,
            "sourceTrack": item.audio_files.first().map(|file| file.rel_path.clone()).unwrap_or_default(),
            "trackCount": item.audio_files.len(),
            "bookmarks": bookmarks,
            "infoUrl": web_info_url(&item.id),
        },
        "moreInLibrary": more_in_library,
    }))
    .into_response()
}

/// `POST /api/web/audiobook-bookmark` — save a bookmark at one timestamp of
/// an audiobook. Shares the ABS surface's bookmark storage through the same
/// upsert operation (@rules.dry); the web surface's per-item state uses the
/// same user the progress endpoints use.
pub(crate) async fn api_web_audiobook_bookmark_save(
    State(s): State<AppState>,
    Json(request): Json<AudiobookBookmarkRequest>,
) -> Response {
    let title = request.title.trim();
    if !request.time.is_finite() || title.is_empty() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let catalog = crate::audiobookshelf::catalog::Catalog::load_async(&s).await;
    // The id may be the 7-char nav id; storage is keyed by the catalog's full
    // item id, which is what the detail view reads back (@rules.dry).
    let item_id = match catalog.find_item(&request.id) {
        Some(item) => item.id.clone(),
        None => return StatusCode::NOT_FOUND.into_response(),
    };
    match crate::audiobookshelf::api::upsert_bookmark_record(
        &s,
        USER_ID,
        &item_id,
        request.time,
        title,
    ) {
        Some(bookmark) => {
            Json(crate::audiobookshelf::api::bookmark_json(&bookmark)).into_response()
        }
        None => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// `POST /api/web/audiobook-bookmark/delete` — remove the bookmark at one
/// timestamp. Shares the ABS surface's bookmark storage (@rules.dry).
pub(crate) async fn api_web_audiobook_bookmark_delete(
    State(s): State<AppState>,
    Json(request): Json<AudiobookBookmarkRequest>,
) -> Response {
    if !request.time.is_finite() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let catalog = crate::audiobookshelf::catalog::Catalog::load_async(&s).await;
    let item_id = match catalog.find_item(&request.id) {
        Some(item) => item.id.clone(),
        None => return StatusCode::NOT_FOUND.into_response(),
    };
    if crate::audiobookshelf::api::read_bookmark(&s, USER_ID, &item_id, request.time).is_none() {
        return StatusCode::NOT_FOUND.into_response();
    }
    match crate::audiobookshelf::api::delete_bookmark_record(
        &s,
        USER_ID,
        &item_id,
        request.time,
    ) {
        None => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        Some(_) => StatusCode::NO_CONTENT.into_response(),
    }
}

/// Shared JSON shape for every kind of /api/web/library grid answer.
/// `timeline` is only answered for date-sorted image grids (the client's
/// right-edge rail); every other grid carries null.
fn library_grid_value(
    library: &ConfigLibrary,
    library_index: usize,
    breadcrumbs: Vec<serde_json::Value>,
    items: Vec<serde_json::Value>,
    sort_mode: crate::harbinger::library_sort::LibrarySort,
    has_more: bool,
    offset: usize,
    timeline: Option<serde_json::Value>,
) -> serde_json::Value {
    let options = crate::harbinger::library_sort::LibrarySort::options(&library.kind)
        .iter()
        .map(|option| option.value())
        .collect::<Vec<_>>();
    serde_json::json!({
        "view": "grid",
        "library": { "id": library_index, "name": library.name, "kind": library.kind },
        "breadcrumbs": breadcrumbs,
        "items": items,
        "sort": {
            "current": sort_mode.value(),
            "options": options,
        },
        "nextOffset": has_more.then(|| offset + crate::harbinger::WEB_LIBRARY_PAGE_SIZE),
        "timeline": timeline,
    })
}

fn library_grid_response(
    library: &ConfigLibrary,
    library_index: usize,
    breadcrumbs: Vec<serde_json::Value>,
    items: Vec<serde_json::Value>,
    sort_mode: crate::harbinger::library_sort::LibrarySort,
    has_more: bool,
    offset: usize,
    timeline: Option<serde_json::Value>,
) -> Response {
    Json(library_grid_value(
        library,
        library_index,
        breadcrumbs,
        items,
        sort_mode,
        has_more,
        offset,
        timeline,
    ))
    .into_response()
}

/// How many times show-page visits may schedule one background re-match for
/// the same show per process. The budget bounds recovery for shows that
/// genuinely have no match so repeated visits never keep searching TMDB
/// (@rules.harbinger.interactive_priority: refresh work is scheduled,
/// coalesced, and bounded).
pub(crate) const SHOW_PAGE_REMATCH_MAX_ATTEMPTS: u32 = 2;

pub(crate) fn show_page_rematch_in_flight() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    static IN_FLIGHT: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
        std::sync::OnceLock::new();
    IN_FLIGHT.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

pub(crate) fn show_page_rematch_attempts() -> &'static std::sync::Mutex<std::collections::HashMap<String, u32>>
{
    static ATTEMPTS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, u32>>> =
        std::sync::OnceLock::new();
    ATTEMPTS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// Clears the in-flight entry when a recovery task finishes, even if it
/// unwinds, so a show never stays permanently un-recoverable.
struct ShowRecoveryGuard(String);

impl Drop for ShowRecoveryGuard {
    fn drop(&mut self) {
        if let Ok(mut in_flight) = show_page_rematch_in_flight().lock() {
            in_flight.remove(&self.0);
        }
    }
}

/// The show-page recovery trigger: when a show page renders without a matched
/// show record, schedule a bounded background re-match of that one show. The
/// page itself answers immediately with the fallback data (@rules.harbinger.interactive_priority);
/// the match runs in the background through the normal single-group scan path,
/// which writes the show record and marks the recovery ledger. Coalesced by
/// the in-flight set and bounded by the per-show attempt budget.
pub(crate) fn schedule_tv_show_recovery(
    state: &AppState,
    library_id: usize,
    show_id: &str,
    show_folder: &std::path::Path,
) -> bool {
    let has_token = state.config.lock().is_ok_and(|config| {
        config
            .tmdb_bearer_token
            .as_deref()
            .is_some_and(|token| !token.is_empty())
    });
    if !has_token {
        return false;
    }
    let Ok(mut in_flight) = show_page_rematch_in_flight().lock() else {
        return false;
    };
    if in_flight.contains(show_id) {
        return false;
    }
    let Ok(mut attempts) = show_page_rematch_attempts().lock() else {
        return false;
    };
    let used = attempts.get(show_id).copied().unwrap_or(0);
    if used >= SHOW_PAGE_REMATCH_MAX_ATTEMPTS {
        return false;
    }
    attempts.insert(show_id.to_owned(), used + 1);
    in_flight.insert(show_id.to_owned());
    drop(attempts);
    drop(in_flight);
    let state = state.clone();
    let folder = show_folder.to_path_buf();
    let show_id = show_id.to_owned();
    tokio::spawn(async move {
        let _guard = ShowRecoveryGuard(show_id.clone());
        let query = super::ScanQuery {
            force: None,
            path: Some(folder.to_string_lossy().into_owned()),
            refresh: None,
            assets_only: Some(false),
            manual: Some(false),
        };
        let _response =
            super::scan_library_metadata(State(state), HeaderMap::new(), Path(library_id), Query(query)).await;
    });
    true
}

/// `GET /api/web/show` — data for the unified TV show view (web/views/show.js):
/// one answer carrying the show metadata plus every season and its episodes,
/// so the client switches seasons in-page without navigating between a show
/// page and season pages. The show is addressed by the id of any of its
/// episodes (@rules.harbinger.media_artwork_ids). Episodes are deduplicated
/// per (season, episode) (@rules.harbinger.no_doubles), watch state comes from
/// the same section metadata the grids and cards read, and everything is
/// answered from the in-memory index plus bounded sidecar/DB reads — no scan
/// and no per-item fan-out (@rules.harbinger.interactive_priority).
pub(crate) async fn api_web_show(
    State(s): State<AppState>,
    Query(query): Query<WebPath>,
) -> Response {
    if query.play.is_some()
        || query.episode.is_some()
        || query.chapter.is_some()
        || query.at.is_some()
        || query.char_offset.is_some()
        || query.last.is_some()
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(id) = query.id.as_deref().map(str::trim).filter(|id| !id.is_empty()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(address) = web_tv_show_address(&s, id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(library) = s
        .config
        .lock()
        .ok()
        .and_then(|config| config.libraries.get(address.library).cloned())
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if library.kind != "tv" {
        return StatusCode::NOT_FOUND.into_response();
    }
    // `web_tv_show_address` answers the show folder itself, so the page has a
    // single stable id no matter which item it was opened from
    // (@rules.harbinger.media_artwork_ids).
    let show_folder = address.relative.clone();
    let show_directory = address.root.join(&show_folder);
    let show_id = crate::harbinger::metadata_records::show_id_for(
        address.library + 1,
        &show_folder,
    );
    let folder_index = library
        .folders
        .iter()
        .position(|folder| *folder == address.root)
        .unwrap_or_default();

    let media_index = media_snapshot(&s);
    let section_metadata = plex_section_metadata(&s, address.library + 1);

    // The show's episodes, deduplicated per (season, episode) so an episode
    // represented by multiple files appears once (@rules.harbinger.no_doubles),
    // in a deterministic order.
    let mut ordered: Vec<&Media> = media_index
        .iter()
        .filter(|media| {
            media_in_library(media, &library)
                && media
                    .path
                    .strip_prefix(&address.root)
                    .is_ok_and(|relative| relative.starts_with(&show_folder))
        })
        .collect();
    ordered.sort_by(|left, right| left.path.cmp(&right.path));
    let mut seen_episodes = std::collections::HashSet::new();
    let mut episodes: Vec<&Media> = Vec::new();
    for media in ordered {
        let season = tv_season_number(&address.root, &media.path).unwrap_or(1);
        let key = tv_episode_info(&address.root, &media.path)
            .map(|info| format!("{season}:{}", info.episode))
            .unwrap_or_else(|| format!("{season}:{}", media.id));
        if seen_episodes.insert(key) {
            episodes.push(media);
        }
    }
    let mut seasons_by_number: BTreeMap<u32, Vec<&Media>> = BTreeMap::new();
    for media in &episodes {
        let season = tv_season_number(&address.root, &media.path).unwrap_or(1);
        seasons_by_number.entry(season).or_default().push(media);
    }
    for season_episodes in seasons_by_number.values_mut() {
        season_episodes.sort_by_key(|media| {
            tv_episode_info(&address.root, &media.path)
                .map(|info| info.episode)
                .unwrap_or(u32::MAX)
        });
    }

    let episode_watched = |media: &Media| {
        section_metadata
            .get(&media.id)
            .and_then(|metadata| metadata.get("mplex_view_count"))
            .and_then(serde_json::Value::as_i64)
            .is_some_and(|count| count > 0)
    };
    let total_episodes = episodes.len();
    let watched_episodes = episodes.iter().filter(|media| episode_watched(media)).count();

    let representative = episodes.first().copied();
    let show_metadata = matched_tv_show_metadata(&s, &media_index, &show_directory);
    // A show page without a matched record schedules a bounded background
    // re-match, so a deleted or never-written show record recovers on visit
    // instead of vanishing until a manual scan (@rules.harbinger.interactive_priority).
    if show_metadata.is_none() {
        schedule_tv_show_recovery(&s, address.library, &show_id, &show_folder);
    }
    // The matched show object carries TMDB's per-season records (overview,
    // air date, episode count) — the season info source in both storage
    // modes, keyed by season number.
    let tmdb_seasons: BTreeMap<u32, &serde_json::Value> = show_metadata
        .as_ref()
        .and_then(|metadata| metadata.get("seasons"))
        .and_then(serde_json::Value::as_array)
        .map(|seasons| {
            seasons
                .iter()
                .filter_map(|season| {
                    season
                        .get("season_number")
                        .and_then(serde_json::Value::as_u64)
                        .map(|number| (number as u32, season))
                })
                .collect()
        })
        .unwrap_or_default();
    let show_title = representative
        .map(|media| tv_show_title(&address.root, &media.path))
        .unwrap_or_else(|| {
            show_folder.to_string_lossy().into_owned()
        });
    let show_year = show_metadata
        .as_ref()
        .and_then(|metadata| {
            metadata
                .get("year")
                .or_else(|| metadata.get("release_date"))
                .or_else(|| metadata.get("first_air_date"))
                .and_then(serde_json::Value::as_str)
        })
        .and_then(release_year)
        .or_else(|| title_year(&show_title));
    let show_year_end = show_metadata
        .as_ref()
        .and_then(|metadata| {
            metadata
                .get("last_episode_to_air")
                .and_then(|air| air.get("air_date"))
                .and_then(serde_json::Value::as_str)
        })
        .and_then(release_year)
        .filter(|year| show_year.is_none_or(|start| *year > start));
    let show_genres: Vec<String> = show_metadata
        .as_ref()
        .and_then(|metadata| metadata.get("genres"))
        .and_then(serde_json::Value::as_array)
        .map(|genres| {
            genres
                .iter()
                .filter_map(|genre| {
                    genre
                        .get("name")
                        .and_then(serde_json::Value::as_str)
                        .or_else(|| genre.as_str())
                })
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let show_network = show_metadata
        .as_ref()
        .and_then(|metadata| metadata.get("networks"))
        .and_then(serde_json::Value::as_array)
        .and_then(|networks| networks.first())
        .and_then(|network| {
            network
                .get("name")
                .and_then(serde_json::Value::as_str)
                .or_else(|| network.as_str())
        })
        .filter(|name| !name.is_empty())
        .map(str::to_owned);
    let show_summary = show_metadata
        .as_ref()
        .and_then(|metadata| {
            metadata
                .get("mplex_show_description")
                .or_else(|| metadata.get("overview"))
                .and_then(serde_json::Value::as_str)
        })
        .filter(|summary| !summary.is_empty())
        .map(str::to_owned);
    // The hero poster URL is emitted unconditionally whenever the show has
    // media: a missing cover must reach the artwork endpoint so its fetch
    // chain (poster -> frame grab -> background generate) can run, and a
    // reload lands on the artwork once it exists. The client falls back to
    // the placeholder when the URL answers 404.
    let artwork_id = representative_media_id(&media_index, &show_directory);
    let show_cover = artwork_id.as_deref()
        // The opened show's hero poster is full-size and comes from the
        // show's own object directory, never from the representative
        // episode's still; grid show cards keep the small thumbnail
        // (@rules.harbinger.grid_artwork_small_avif).
        .map(group_cover_full_url);

    // Intro/credits marker coverage for the whole series in one bounded query
    // (the "Series files" dialog), never one query per episode.
    let markers_indexed = match s.db.lock() {
        Ok(connection) if !episodes.is_empty() => {
            let keys = episodes
                .iter()
                .map(|media| media.id.as_str())
                .collect::<Vec<_>>();
            let placeholders = vec!["?"; keys.len()].join(", ");
            connection
                .query_row(
                    &format!(
                        "SELECT COUNT(DISTINCT media_key) FROM media_markers WHERE media_key IN ({placeholders})"
                    ),
                    rusqlite::params_from_iter(keys.iter()),
                    |row| row.get::<_, i64>(0),
                )
                .ok()
                .unwrap_or(0)
        }
        _ => 0,
    };

    let mut season_json = Vec::new();
    // Numbered seasons first in ascending order, Specials (season 0) last.
    let ordered_seasons = seasons_by_number
        .iter()
        .filter(|(number, _)| **number > 0)
        .map(|(number, season_episodes)| (*number, season_episodes.as_slice()))
        .collect::<Vec<_>>();
    let ordered_seasons = if let Some(specials) = seasons_by_number.get(&0) {
        let mut with_specials = ordered_seasons;
        with_specials.push((0, specials.as_slice()));
        with_specials
    } else {
        ordered_seasons
    };
    for (number, season_episodes) in ordered_seasons {
        // The season's own info comes from the show record's season list
        // (present in both storage modes); a season without one omits the
        // description instead of falling back to the show summary.
        let tmdb_season = tmdb_seasons.get(&number).copied();
        let mut description = tmdb_season
            .and_then(|season| season.get("overview"))
            .and_then(serde_json::Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_owned);
        let mut season_year = tmdb_season
            .and_then(|season| season.get("air_date"))
            .and_then(serde_json::Value::as_str)
            .and_then(release_year)
            .map(|year| year.to_string());
        if description.is_none() {
            description = season_episodes.iter().find_map(|media| {
                section_metadata
                    .get(&media.id)
                    .and_then(|metadata| metadata.get("mplex_season_description"))
                    .and_then(serde_json::Value::as_str)
                    .filter(|text| !text.is_empty())
                    .map(str::to_owned)
            });
        }
        // Without a season-level air date, the season year is the earliest
        // episode air date in it.
        if season_year.is_none() {
            season_year = season_episodes
                .iter()
                .filter_map(|media| {
                    section_metadata
                        .get(&media.id)
                        .and_then(|metadata| metadata.get("mplex_episode_metadata"))
                        .and_then(|details| details.get("air_date"))
                        .and_then(serde_json::Value::as_str)
                        .and_then(release_year)
                })
                .min()
                .map(|year| year.to_string());
        }
        let episode_json = season_episodes
            .iter()
            .map(|media| {
                let metadata = section_metadata.get(&media.id);
                let episode_details = metadata.and_then(|metadata| {
                    metadata.get("mplex_episode_metadata")
                });
                let (title, _) = tv_episode_card_labels(&address.root, &media.path, metadata);
                serde_json::json!({
                    "id": crate::media_store::short_id(&media.id),
                    "mediaId": crate::media_store::short_id(&media.id),
                    "number": tv_episode_info(&address.root, &media.path)
                        .map(|info| info.episode),
                    "title": title.unwrap_or_else(|| media.title.clone()),
                    "overview": episode_details
                        .and_then(|details| details.get("overview"))
                        .and_then(serde_json::Value::as_str)
                        .filter(|text| !text.is_empty()),
                    "airDate": episode_details
                        .and_then(|details| details.get("air_date"))
                        .and_then(serde_json::Value::as_str)
                        .filter(|text| !text.is_empty()),
                    "runtime": episode_details
                        .and_then(|details| details.get("runtime"))
                        .and_then(serde_json::Value::as_u64),
                    "progress": metadata.map(media_card_progress).unwrap_or_default(),
                    "watched": episode_watched(media),
                    "artwork": episode_artwork_url(&media.id),
                })
            })
            .collect::<Vec<_>>();
        season_json.push(serde_json::json!({
            "number": number,
            "title": if number == 0 {
                "Specials".to_owned()
            } else {
                format!("Season {number}")
            },
            "description": description,
            "year": season_year,
            "episodes": episode_json,
        }));
    }

    let related = crate::harbinger::cross_reference::links_for(
        &s,
        &crate::harbinger::cross_reference::tv_identity(
            address.library,
            &show_folder.to_string_lossy(),
            &show_title,
            show_year,
        ),
    );

    Json(serde_json::json!({
        "view": "show",
        "library": { "id": address.library, "name": library.name, "kind": library.kind },
        "folder": folder_index,
        "show": {
            "id": show_id,
            "mediaId": representative.map(|media| crate::media_store::short_id(&media.id)),
            // Series pages use the representative episode for technical file
            // information; the aggregate Series files dialog remains separate.
            "infoUrl": representative.map(|media| web_info_url(&media.id)),
            "title": show_title,
            "path": show_folder.to_string_lossy(),
            "rootPath": show_directory.to_string_lossy(),
            "cover": show_cover,
            "banner": artwork_id.as_deref().map(|id| group_artwork_url(id, "banner")),
            "summary": show_summary,
            "year": show_year,
            "yearEnd": show_year_end,
            "network": show_network,
            "genres": show_genres,
            "tmdbId": show_metadata
                .as_ref()
                .and_then(|metadata| metadata.get("id"))
                .and_then(serde_json::Value::as_i64),
            "episodes": total_episodes,
            "watched": watched_episodes,
        },
        "markersIndexed": markers_indexed,
        "seasons": season_json,
        "related": crate::harbinger::cross_reference::links_json(&related),
    }))
    .into_response()
}

/// `GET /api/web/watch?id=<mid>` — watch page / player data for
/// web/views/watch.js: the shared card identity, the library breadcrumb trail,
/// the detail strip (title, year, runtime, resolution, codec, rating, genres,
/// audio/subtitle summaries, synopsis), the playback contract (stream URL,
/// mime, poster artwork, audio/subtitle tracks with selections, bilingual
/// state, skip modes and markers), the secondary rail (poster summary and up
/// next / related items), the cross-reference links, the action state, and — for
/// videos in an images library — the shared photo browse navigation.
/// Only video items answer; every other `?id=` target 404s. The SPA router
/// reaches items through /api/web/item, which redirects to the matching kind
/// endpoint, so this 404 only answers a direct wrong-kind request.
pub(crate) async fn api_web_watch(
    State(s): State<AppState>,
    Query(query): Query<WebPath>,
) -> Response {
    if query.view.is_some()
        || query.play.is_some()
        || query.episode.is_some()
        || query.chapter.is_some()
        || query.at.is_some()
        || query.char_offset.is_some()
        || query.last.is_some()
        || query.season.is_some()
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(id) = query.id.as_deref().map(str::trim).filter(|id| !id.is_empty()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some((library_index, folder_index, root, media)) = media_for_item_id(&s, id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(library) = s
        .config
        .lock()
        .ok()
        .and_then(|config| config.libraries.get(library_index).cloned())
        .filter(|library| library.enabled)
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if is_book_library(&library.kind) || is_audiobook_library(&library.kind) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some((_, mime)) = media_type(&media.path) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !tokio::fs::metadata(&media.path)
        .await
        .is_ok_and(|metadata| metadata.is_file())
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    // Opening an item without stored metadata is the user's explicit signal
    // to fetch it now: schedule the same gated scan an artwork miss schedules
    // without blocking the view (@rules.harbinger.interactive_priority).
    schedule_missing_metadata_scan(&s, library_index, &root, &media);

    let media_index = media_snapshot(&s);
    let section_metadata = plex_section_metadata(&s, library_index + 1);
    let metadata = section_metadata.get(&media.id);
    let watch_info = media_info_for(&s, &media).await;
    let (
        _,
        audio_language_primary,
        audio_language_secondary,
        subtitle_language_primary,
        subtitle_language_secondary,
    ) = effective_plex_language_settings(&s);
    let (bilingual_enabled, language_primary, language_secondary) =
        configured_bilingual_languages(&s);
    let (skip_intro_mode, skip_credits_mode) = s
        .config
        .lock()
        .ok()
        .map(|config| {
            (
                config.skip_intro_mode.as_str().to_owned(),
                config.skip_credits_mode.as_str().to_owned(),
            )
        })
        .unwrap_or_else(|| {
            (
                default_skip_mode().as_str().to_owned(),
                default_skip_mode().as_str().to_owned(),
            )
        });
    let subtitles = subtitle_tracks(&s, &media).await;
    let audio_tracks = web_audio_tracks(&s, &media).await;
    let stream_selection = s
        .plex_stream_selections
        .lock()
        .ok()
        .and_then(|selections| selections.get(&plex_part_id(&media)).copied());
    let selected_audio_stream_id = stream_selection
        .and_then(|selection| selection.audio_stream_id)
        .unwrap_or_default();
    let selected_subtitle_stream_id = selected_web_subtitle_stream_id(&s, &media, &subtitles);
    let bilingual_stream_id = if bilingual_enabled {
        plex_translated_subtitle_id(&media, &language_primary, &language_secondary)
    } else {
        0
    };
    let audio_summary = audio_track_summary(
        &audio_tracks,
        &audio_language_primary,
        audio_language_secondary.as_deref(),
    );
    let subtitle_summary = subtitle_track_summary(
        &subtitles,
        &subtitle_language_primary,
        &subtitle_language_secondary,
    );
    let detail = watch_detail(
        &library.kind,
        &root,
        &media,
        metadata,
        watch_info.as_ref(),
        &audio_summary,
        &subtitle_summary,
    );
    let preferred_audio_stream_id =
        [Some(audio_language_primary.as_str()), audio_language_secondary.as_deref()]
            .into_iter()
            .flatten()
            .find_map(|language| {
                audio_tracks
                    .iter()
                    .find(|track| track.language == language)
                    .map(|track| track.stream_id)
            });
    let effective_audio_stream_id = if selected_audio_stream_id != 0 {
        selected_audio_stream_id
    } else {
        preferred_audio_stream_id
            .or_else(|| audio_tracks.first().map(|track| track.stream_id))
            .unwrap_or_default()
    };

    let relative = media
        .path
        .strip_prefix(&root)
        .unwrap_or(std::path::Path::new(""));
    let episode_overview = if library.kind == "tv" {
        tv_episode_overview(&s, &root, relative).await
    } else {
        None
    };
    let synopsis = if library.kind == "tv" {
        episode_overview.or_else(|| {
            metadata_text(
                metadata.and_then(|metadata| metadata.get("mplex_episode_metadata")),
                &["overview", "description", "summary"],
            )
        })
    } else {
        metadata_text(
            metadata,
            &["summary", "Summary", "overview", "description"],
        )
    }
    .unwrap_or_else(|| "No synopsis available yet.".to_owned());

    let watched = metadata
        .and_then(|metadata| metadata.get("mplex_view_count"))
        .and_then(serde_json::Value::as_i64)
        .is_some_and(|count| count > 0);
    let media_id = crate::media_store::short_id(&media.id);
    let markers = watch_markers_value(&s, &media);
    let artwork = item_cover_full_url(&media.id);
    let stream_url = web_stream_url(&media.id);
    let web_transcode =
        crate::harbinger::web_transcode::needs_web_transcode(&media.container, watch_info.as_ref());
    let hls_url = web_transcode.then(|| format!("/web/hls?id={media_id}"));
    let info_url = web_info_url(&media.id);
    let rail = watch_rail_json(
        &s,
        &media_index,
        &section_metadata,
        &library,
        &media,
        &media_cover_url(&media.id),
        &detail,
    );
    let related = if library.kind == "movie" {
        let year = identity_year(&section_metadata, &media.id, &detail.title)
            .or_else(|| title_year(&detail.title));
        crate::harbinger::cross_reference::links_for(
            &s,
            &crate::harbinger::cross_reference::movie_identity(
                library_index,
                &relative.to_string_lossy(),
                &detail.title,
                year,
            ),
        )
    } else {
        Vec::new()
    };
    let breadcrumbs = watch_breadcrumbs_json(&s, library_index, &root, &media, &library.kind);
    let subtitle_tracks_json: Vec<serde_json::Value> = subtitles
        .iter()
        .map(|track| {
            serde_json::json!({
                "label": track.label,
                "url": track.url,
                "streamId": track.stream_id,
                "language": track.language.as_deref().unwrap_or("und"),
                "bilingual": track.bilingual,
                "pendingBilingual": track.pending_bilingual,
                "generating": track.generating,
            })
        })
        .collect();
    let audio_tracks_json: Vec<serde_json::Value> = audio_tracks
        .iter()
        .map(|track| {
            serde_json::json!({
                "index": track.index,
                "streamId": track.stream_id,
                "label": track.label,
                "language": track.language,
            })
        })
        .collect();
    let languages: Vec<serde_json::Value> = TRANSLATION_LANGUAGES
        .iter()
        .map(|(code, name)| serde_json::json!({ "code": code, "name": name }))
        .collect();

    // Videos in an images library continue the photo browser's sorted sequence.
    // Other watch pages keep their existing playback-only keyboard behavior.
    let mut filmstrip = Vec::new();
    let navigation = if crate::harbinger::images::is_image_library(&library.kind)
        && !crate::harbinger::images::is_image_item(&media.path)
    {
        let (prev, next, items) = photo_view_browse_for_query(&s, &query, &media, &media_index);
        filmstrip = items;
        Some(serde_json::json!({ "prev": prev, "next": next }))
    } else {
        None
    };
    let video_map = if navigation.is_some() {
        watch_info
            .as_ref()
            .and_then(media_info_location)
            .map(|(latitude, longitude)| media_info_map(latitude, longitude))
    } else {
        None
    };

    let mut response = serde_json::json!({
        "item": media_card_json(
            &s,
            &media,
            &library,
            metadata,
            None,
            &root,
            library_index,
            false,
        ),
        "library": { "id": library_index, "name": library.name, "kind": library.kind },
        "folder": folder_index,
        "breadcrumbs": breadcrumbs,
        "watch": {
            "banner": match library.kind.as_str() {
                "tv" => Some(group_artwork_url(&media.id, "banner")),
                "movie" => Some(item_artwork_url(&media.id, "banner")),
                _ => None,
            },
            "kind": library.kind,
            "mediaId": media_id,
            "title": detail.title,
            "year": detail.year,
            "runtime": detail.runtime,
            "resolution": detail.resolution,
            "codec": detail.codec,
            "genres": detail.genres,
            "audio": detail.audio,
            "subtitles": detail.subtitles,
            "subtitlesFull": detail.subtitles_full,
            "episode": detail.episode,
            "rating": detail.rating,
            "synopsis": synopsis,
            "watched": watched,
            "infoUrl": info_url,
            "map": video_map,
            "fixMatch": {
                "itemId": media_id,
                "library": library_index,
                "folder": folder_index,
                "path": relative.to_string_lossy(),
            },
            "markers": markers,
        },
        "player": {
            "streamUrl": stream_url,
            "mime": mime,
            "webTranscode": web_transcode,
            "hlsUrl": hls_url,
            "artwork": artwork,
            "title": detail.title,
            "audioTracks": audio_tracks_json,
            "selectedAudioStreamId": effective_audio_stream_id,
            "subtitleTracks": subtitle_tracks_json,
            "selectedSubtitleStreamId": selected_subtitle_stream_id,
            "bilingualEnabled": bilingual_enabled,
            "bilingualStreamId": bilingual_stream_id,
            "languages": languages,
            "languagePrimary": language_primary,
            "languageSecondary": language_secondary,
            "skipIntroMode": skip_intro_mode,
            "skipCreditsMode": skip_credits_mode,
            "markers": markers,
        },
        "rail": rail,
        "related": crate::harbinger::cross_reference::links_json(&related),
    });
    if let Some(navigation) = navigation {
        response["navigation"] = navigation;
    }
    if !filmstrip.is_empty() {
        response["filmstrip"] = serde_json::Value::Array(filmstrip);
    }
    Json(response).into_response()
}

/// The marker list as JSON (the same shape the retired page embedded in
/// `data-skip-markers`): id, type, start/end ms, final, and source.
fn watch_markers_value(state: &AppState, media: &Media) -> serde_json::Value {
    let markers = state
        .db
        .lock()
        .ok()
        .and_then(|db| markers::markers_for_media(&db, &media.id).ok());
    match markers {
        Some(markers) => serde_json::Value::Array(
            markers
                .iter()
                .map(|marker| {
                    let mut value = serde_json::json!({
                        "id": marker.id,
                        "type": marker.kind.as_str(),
                        "startTimeOffset": marker.start_ms,
                        "endTimeOffset": marker.end_ms,
                        "source": marker.source,
                    });
                    if marker.final_marker {
                        value["final"] = serde_json::Value::Bool(true);
                    }
                    value
                })
                .collect(),
        ),
        None => serde_json::json!([]),
    }
}

/// The TV watch page's breadcrumb trail: the show (show page) and its season
/// (the show page's season tab). Movies carry no breadcrumb.
fn watch_breadcrumbs_json(
    state: &AppState,
    library_index: usize,
    root: &std::path::Path,
    media: &Media,
    library_kind: &str,
) -> Vec<serde_json::Value> {
    if library_kind != "tv" {
        return Vec::new();
    }
    let show_directory = crate::harbinger::metadata_records::show_directory_for_media(root, &media.path);
    let show_id = show_directory
        .as_ref()
        .and_then(|directory| directory.strip_prefix(root).ok())
        .map(|relative| {
            crate::harbinger::metadata_records::show_id_for(library_index + 1, relative)
        });
    let mut crumbs = Vec::new();
    if let Some(show_id) = show_id {
        crumbs.push(serde_json::json!({
            "label": tv_show_title(&root.to_path_buf(), &media.path),
            "href": format!("/?id={}&view=show", url_encode(&show_id)),
        }));
        if let Some(season) = tv_season_number(&root.to_path_buf(), &media.path)
            .or_else(|| tv_episode_info(&root.to_path_buf(), &media.path).map(|episode| episode.season))
        {
            crumbs.push(serde_json::json!({
                "label": format!("Season {season:02}"),
                "href": format!("/?id={}&view=season&season={season}", url_encode(&show_id)),
            }));
        }
    }
    let _ = state;
    crumbs
}

/// The secondary rail's data: poster summary plus up-next episodes (TV) or
/// related movies in the same library (movies), capped at four — the exact
/// selection the retired watch rail performed.
fn watch_rail_json(
    _state: &AppState,
    media_index: &[Media],
    section_metadata: &HashMap<String, serde_json::Value>,
    library: &ConfigLibrary,
    selected: &Media,
    artwork: &str,
    detail: &WatchDetail,
) -> serde_json::Value {
    let selected_root = library
        .folders
        .iter()
        .find(|root| selected.path.starts_with(*root));
    let selected_show = selected_root
        .and_then(|root| selected.path.strip_prefix(root).ok())
        .and_then(|relative| relative.components().next())
        .and_then(|component| component.as_os_str().to_str())
        .map(str::to_owned);
    let mut items = Vec::new();
    if library.kind == "tv" {
        let current_end = selected_root
            .zip(Some(selected))
            .and_then(|(root, media)| tv_episode_info(root, &media.path))
            .map(|episode| (episode.season, episode.episode_end.unwrap_or(episode.episode)));
        let mut seen_episodes = std::collections::HashSet::new();
        let mut candidates = Vec::new();
        for media in media_index {
            if !media_in_library(media, library) {
                continue;
            }
            if media.id == selected.id {
                continue;
            }
            let Some(root) = library
                .folders
                .iter()
                .find(|root| media.path.starts_with(*root))
            else {
                continue;
            };
            if selected_root.is_some_and(|selected_root| selected_root != root) {
                continue;
            }
            let Ok(relative) = media.path.strip_prefix(root) else {
                continue;
            };
            let media_show = relative
                .components()
                .next()
                .and_then(|component| component.as_os_str().to_str());
            if let Some(show) = selected_show.as_deref() {
                if media_show != Some(show) {
                    continue;
                }
            }
            let Some(info) = tv_episode_info(root, &media.path) else {
                continue;
            };
            if !seen_episodes.insert((info.season, info.episode)) {
                continue;
            }
            candidates.push((media, info));
        }
        candidates.sort_by_key(|(_, info)| (info.season, info.episode));
        for (media, info) in candidates {
            if let Some((season, episode)) = current_end {
                if (info.season, info.episode) <= (season, episode) {
                    continue;
                }
            }
            let item_metadata = section_metadata.get(&media.id);
            let title = tv_next_episode_title(media, item_metadata);
            let sub = match info.episode_end.filter(|end| *end > info.episode) {
                Some(end) => format!("S{:02}E{:02}-E{:02}", info.season, info.episode, end),
                None => format!("S{:02}E{:02}", info.season, info.episode),
            };
            items.push(watch_rail_item(media, &title, &sub));
            if items.len() == 4 {
                break;
            }
        }
    } else {
        let selected_genres =
            genres_from_metadata(section_metadata.get(&selected.id));
        let mut candidates = Vec::new();
        let mut seen_titles = std::collections::HashSet::new();
        for media in media_index {
            if !media_in_library(media, library) {
                continue;
            }
            if media.id == selected.id {
                continue;
            }
            let item_metadata = section_metadata.get(&media.id);
            let title = metadata_text(item_metadata, &["title", "name"])
                .unwrap_or_else(|| media.title.clone());
            let score = genres_from_metadata(item_metadata)
                .intersection(&selected_genres)
                .count();
            let year = metadata_year(item_metadata)
                .or_else(|| title_year(&title))
                .or_else(|| title_year(&media.title));
            let title_key = format!("{}:{}", title.to_lowercase(), year.unwrap_or_default());
            if !seen_titles.insert(title_key) {
                continue;
            }
            candidates.push((score, title.to_lowercase(), media, title, year));
        }
        candidates.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
        for (_, _, media, title, year) in candidates {
            let sub = year
                .map(|year| year.to_string())
                .unwrap_or_else(|| "Movie".to_owned());
            items.push(watch_rail_item(media, &title, &sub));
            if items.len() == 4 {
                break;
            }
        }
    }
    let count = items.len();
    let (heading, empty) = if library.kind == "tv" {
        ("Up Next", "No later episodes in this show yet.")
    } else {
        ("Related Movies", "No other movies in this library yet.")
    };
    serde_json::json!({
        "poster": {
            "artwork": artwork,
            "initial": detail.title.chars().next().unwrap_or('H').to_string(),
        },
        "heading": heading,
        "empty": empty,
        "count": count,
        "items": items,
    })
}

fn watch_rail_item(media: &Media, title: &str, sub: &str) -> serde_json::Value {
    let media_id = crate::media_store::short_id(&media.id);
    serde_json::json!({
        "id": media_id,
        "mediaId": media_id,
        "title": title,
        "sub": sub,
        "href": format!("/?id={}", url_encode(&media_id)),
        "cover": media_cover_url(&media.id),
    })
}

/// Empty first page for a catalog-backed grid whose catalog is still warming
/// in the background. Answering immediately, instead of awaiting the build,
/// keeps library navigation responsive; the client shows a preparing note
/// and re-fetches on a bounded timer
/// (@rules.harbinger.interactive_priority).
fn library_grid_preparing_response(
    library: &ConfigLibrary,
    library_index: usize,
    sort_mode: crate::harbinger::library_sort::LibrarySort,
) -> Response {
    let mut payload = library_grid_value(
        library,
        library_index,
        Vec::new(),
        Vec::new(),
        sort_mode,
        false,
        0,
        None,
    );
    payload["preparing"] = serde_json::Value::Bool(true);
    Json(payload).into_response()
}

/// Book work grid: one card per work (shared editions), filterable by
/// `?path=` prefix, author, series, and genre — the client-side counterpart
/// of the retired HTML book grid.
async fn api_web_book_grid(
    s: &AppState,
    headers: &HeaderMap,
    query: &WebPath,
    library: &ConfigLibrary,
    library_index: usize,
    relative: &std::path::Path,
    sort_mode: crate::harbinger::library_sort::LibrarySort,
    offset: usize,
) -> Response {
    // Never wait for a cold catalog build on a web request
    // (@rules.harbinger.interactive_priority): the last built catalog answers
    // immediately, and a missing one is rebuilt in the background while the
    // client renders a preparing note.
    let Some(catalog) = crate::books::catalog::Catalog::cached_or_refresh(s).await else {
        tracing::info!(
            tag = "hb",
            library = %library.name,
            "book catalog still warming; serving a preparing grid"
        );
        return library_grid_preparing_response(library, library_index, sort_mode);
    };
    let user_id = crate::books::progress::web_user_id(s, headers);
    let progress = crate::books::progress::progress_map(s, &user_id);
    let prefix = relative.to_string_lossy().replace('\\', "/");
    let author = query.author.as_deref().map(str::trim).filter(|value| !value.is_empty());
    let series = query.series.as_deref().map(str::trim).filter(|value| !value.is_empty());
    let genre = query.genre.as_deref().map(str::trim).filter(|value| !value.is_empty());
    let mut works: Vec<Vec<&crate::books::catalog::Book>> = catalog
        .works_for_library(library_index)
        .into_iter()
        .filter(|editions| {
            let book = crate::books::api::display_edition(editions);
            if !prefix.is_empty()
                && !editions
                    .iter()
                    .any(|edition| edition.rel_path.starts_with(&prefix))
            {
                return false;
            }
            if !crate::harbinger::library_sort::author_filter_matches(
                book.author.as_deref(),
                author,
            ) || !crate::harbinger::library_sort::series_filter_matches(
                book.series.as_deref().into_iter(),
                series,
            ) || !crate::harbinger::library_sort::genre_filter_matches(
                book.genres
                    .iter()
                    .chain(book.tags.iter())
                    .map(String::as_str),
                genre,
            ) {
                return false;
            }
            true
        })
        .collect();
    crate::harbinger::library_sort::sort_series_grid(&mut works, series, sort_mode, |editions, series| {
        crate::books::api::series_sequence(editions, series)
    }, |editions| {
        let book = crate::books::api::display_edition(editions);
        let reading = crate::books::api::work_progress(&progress, editions);
        crate::harbinger::library_sort::LibrarySortKey::new(
            &book.title,
            book.author.as_deref(),
            book.modified as i64,
            book.published_year.as_deref(),
            reading.is_some_and(|progress| progress.finished),
        )
        .with_size(book.size)
    });
    let (range, more) = library_page_bounds(works.len(), offset);
    let items = works[range]
        .iter()
        .map(|editions| crate::books::api::work_card_json(s, &progress, editions))
        .collect::<Vec<_>>();
    library_grid_response(
        library,
        library_index,
        Vec::new(),
        items,
        sort_mode,
        more,
        offset,
        None,
    )
}

/// Audiobook item grid. `?path=` selects an item detail page and therefore
/// 404s here so the client router falls back to the in-page HTML detail.
async fn api_web_audiobook_grid(
    s: &AppState,
    query: &WebPath,
    library: &ConfigLibrary,
    library_index: usize,
    sort_mode: crate::harbinger::library_sort::LibrarySort,
    offset: usize,
) -> Response {
    if query.path.is_some() {
        return StatusCode::NOT_FOUND.into_response();
    }
    // Never wait for a cold catalog build on a web request
    // (@rules.harbinger.interactive_priority): the last built catalog answers
    // immediately, and a missing/stale one is rebuilt in the background while
    // the client renders a preparing note.
    let Some(catalog) = crate::audiobookshelf::catalog::Catalog::cached_or_refresh(s).await else {
        tracing::info!(
            tag = "hb",
            library = %library.name,
            "audiobook catalog still warming; serving a preparing grid"
        );
        return library_grid_preparing_response(library, library_index, sort_mode);
    };
    let Some(abs_library) = catalog
        .libraries
        .iter()
        .find(|entry| entry.source_index == library_index)
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let progress = audiobook_progress_map(s);
    let author = query.author.as_deref().map(str::trim).filter(|value| !value.is_empty());
    let series = query.series.as_deref().map(str::trim).filter(|value| !value.is_empty());
    let genre = query.genre.as_deref().map(str::trim).filter(|value| !value.is_empty());
    let mut items: Vec<&crate::audiobookshelf::catalog::Item> = abs_library
        .items
        .iter()
        .filter(|item| {
            crate::harbinger::library_sort::author_filter_matches(Some(&item.author), author)
                && crate::harbinger::library_sort::series_filter_matches(
                    item.metadata.series.iter().map(String::as_str),
                    series,
                )
                && crate::harbinger::library_sort::genre_filter_matches(
                    item.metadata
                        .genres
                        .iter()
                        .chain(item.metadata.tags.iter())
                        .map(String::as_str),
                    genre,
                )
        })
        .collect();
    crate::harbinger::library_sort::sort_series_grid(&mut items, series, sort_mode, |item, series| {
        audiobook_series_sequence(item, series)
    }, |item| {
        let title = item
            .metadata
            .title
            .as_deref()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(&item.title);
        let published = {
            let year = item.metadata.published_year.trim();
            let date = item.metadata.published_date.trim();
            if !year.is_empty() {
                Some(year)
            } else if !date.is_empty() {
                Some(date)
            } else {
                None
            }
        };
        let watched = progress
            .get(&item.id)
            .is_some_and(|(_, _, watched)| *watched);
        crate::harbinger::library_sort::LibrarySortKey::new(
            title,
            Some(&item.author),
            item.added_ms,
            published,
            watched,
        )
        .with_size(item.size)
    });
    let (range, more) = library_page_bounds(items.len(), offset);
    let cards = items[range].iter().map(|item| {
        let (folder_index, relative) = abs_library
            .folders
            .iter()
            .enumerate()
            .find_map(|(index, folder)| {
                item.path
                    .strip_prefix(std::path::Path::new(&folder.full_path))
                    .ok()
                    .map(|path| (index, path.to_path_buf()))
            })
            .unwrap_or_else(|| (0, std::path::PathBuf::from(&item.rel_path)));
        let saved = progress.get(&item.id).copied().unwrap_or((0, None, false));
        audiobook_card_json(
            s,
            item,
            &relative,
            library_index,
            (folder_index > 0).then_some(folder_index),
            saved,
        )
    });
    library_grid_response(
        library,
        library_index,
        Vec::new(),
        cards.collect(),
        sort_mode,
        more,
        offset,
        None,
    )
}

/// `GET /api/web/books/:library/:item` — book overview data. `:library` may
/// be `auto` (or any non-numeric value), in which case the book id alone
/// identifies the item.
pub(crate) async fn api_web_book(
    State(state): State<AppState>,
    Path((library, item)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let catalog = crate::books::catalog::Catalog::load_async(&state).await;
    let Some(book) = catalog.find_id(&item).cloned() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if let Ok(library) = library.parse::<usize>() {
        if book.library_index != library {
            return StatusCode::NOT_FOUND.into_response();
        }
    }
    let user_id = crate::books::progress::web_user_id(&state, &headers);
    Json(crate::books::api::book_overview_json(&state, &catalog, &user_id, &book))
        .into_response()
}

/// `GET /api/web/browse?path=...` — directory listing for the settings
/// folder-browser modal. Returns the current path, its parent (if any), and the
/// subdirectories to enter; the client modal navigates with the JSON listing.
pub(crate) async fn api_web_browse(Query(query): Query<BrowseQuery>) -> Response {
    let (directory, folders) = match browse_listing(query.path.as_deref()).await {
        Ok(listing) => listing,
        Err(error) => return browse_error_response(error),
    };
    let parent = directory.parent().map(|p| p.to_string_lossy().into_owned());
    Json(serde_json::json!({
        "path": directory.to_string_lossy(),
        "parent": parent,
        "folders": folders
            .iter()
            .map(|folder| serde_json::json!({ "name": folder.name, "path": folder.path.to_string_lossy() }))
            .collect::<Vec<_>>(),
    }))
    .into_response()
}

/// `GET /api/web/settings` — everything the tabbed settings views render.
pub(crate) async fn api_web_settings(State(state): State<AppState>) -> Response {
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let (
        bilingual_enabled,
        audio_primary,
        audio_secondary,
        subtitle_primary,
        subtitle_secondary,
    ) = effective_plex_language_settings(&state);
    let users = state
        .db
        .lock()
        .ok()
        .map(|db| {
            db.prepare(
                "SELECT id, username, user_type, is_active FROM users
                 ORDER BY user_type = 'admin' DESC, username COLLATE NOCASE",
            )
            .ok()
            .map(|mut stmt| {
                stmt.query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, i64>(3)?,
                    ))
                })
                .ok()
                .map(|rows| {
                    rows.filter_map(Result::ok)
                        .map(|(id, username, user_type, is_active)| {
                            serde_json::json!({
                                "id": id,
                                "username": username.unwrap_or(id.clone()),
                                "role": user_type,
                                "active": is_active != 0,
                            })
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
            })
            .unwrap_or_default()
        })
        .unwrap_or_default();
    let plex_pin = state
        .db
        .lock()
        .ok()
        .and_then(|db| crate::plex::api::plex_auth_pin_id(&db, None))
        .is_some();
    // Same server_identity state the legacy settings page renders from:
    // signed-in to Plex.tv, claiming/publication complete, last error.
    let plex_status = state
        .db
        .lock()
        .ok()
        .and_then(|connection| {
            connection
                .query_row(
                    "SELECT plex_account_token IS NOT NULL, claimed, plex_last_error FROM server_identity WHERE id = 1",
                    [],
                    |row| {
                        Ok((
                            row.get::<_, bool>(0)?,
                            row.get::<_, bool>(1)?,
                            row.get::<_, Option<String>>(2)?,
                        ))
                    },
                )
                .ok()
        })
        .unwrap_or((false, false, None));
    let tmdb_token_saved = config
        .tmdb_bearer_token
        .as_deref()
        .is_some_and(|token| !token.trim().is_empty());
    Json(serde_json::json!({
        "server": {
            "name": crate::harbinger::server_name(&state),
            "metadataStorage": config.metadata_storage,
        },
        "plex": {
            "authorized": plex_pin,
            "signedIn": plex_status.0,
            "claimed": plex_status.1,
            "lastError": plex_status.2,
        },
        "languages": {
            "bilingualSubtitles": bilingual_enabled,
            "audioPrimary": audio_primary,
            "audioSecondary": audio_secondary,
            "subtitlePrimary": subtitle_primary,
            "subtitleSecondary": subtitle_secondary,
        },
        "subtitleSearch": {
            // Whether any provider can answer right now (@rules.subtitles.provider_status).
            "available": crate::harbinger::subtitle_provider::subtitle_provider_settings(&state)
                .available(),
            "keySaved": config
                .subtitle_provider_api_key
                .as_deref()
                .is_some_and(|key| !key.trim().is_empty()),
            "automaticDownload": config.subtitle_automatic_download,
            "minimumScore": config.subtitle_minimum_score,
            // Where a download will be written, so the settings note states
            // the current location instead of a fixed claim.
            "storage": config.metadata_storage.clone(),
        },
        "skipping": {
            "intro": config.skip_intro_mode.as_str(),
            "credits": config.skip_credits_mode.as_str(),
            "markerDetection": config.marker_detection_enabled,
        },
        "logLevel": current_log_level().to_string(),
        "tmdbTokenSaved": tmdb_token_saved,
        "options": {
            "languages": TRANSLATION_LANGUAGES
                .iter()
                .map(|(code, label)| serde_json::json!({ "value": code, "label": label }))
                .collect::<Vec<_>>(),
            "skipModes": [
                serde_json::json!({ "value": "automatic", "label": "Automatic" }),
                serde_json::json!({ "value": "manual", "label": "Manual" }),
                serde_json::json!({ "value": "off", "label": "Off" })
            ],
            "logLevels": [
                serde_json::json!({ "value": "error", "label": "Error" }),
                serde_json::json!({ "value": "warn", "label": "Warning" }),
                serde_json::json!({ "value": "info", "label": "Info" }),
                serde_json::json!({ "value": "debug", "label": "Debug" }),
                serde_json::json!({ "value": "trace", "label": "Trace" })
            ],
            "scanUnits": [
                serde_json::json!({ "value": "seconds", "label": "seconds" }),
                serde_json::json!({ "value": "minutes", "label": "minutes" }),
                serde_json::json!({ "value": "hours", "label": "hours" })
            ],
            "libraryKinds": LIBRARY_KINDS
                .iter()
                .map(|(value, label, emoji)| {
                    serde_json::json!({ "value": value, "label": label, "emoji": emoji })
                })
                .collect::<Vec<_>>()
        },
        "libraries": config
            .libraries
            .iter()
            .enumerate()
            .map(|(id, library)| {
                serde_json::json!({
                    "id": id,
                    "name": library.name,
                    "kind": library.kind,
                    "enabled": library.enabled,
                    "folders": library.folders.iter().map(|folder| folder.to_string_lossy().into_owned()).collect::<Vec<_>>(),
                    "showRecentlyAdded": library.show_recently_added,
                    "showContinueWatching": library.show_continue_watching,
                    "scanEnabled": library.scan_enabled,
                    "scanIntervalValue": library.scan_interval_value,
                    "scanIntervalUnit": library.scan_interval_unit,
                    "plexAgent": library.plex_agent,
                    "plexScanner": library.plex_scanner,
                    "plexLanguage": library.plex_language,
                })
            })
            .collect::<Vec<_>>(),
        "users": users,
    }))
    .into_response()
}
