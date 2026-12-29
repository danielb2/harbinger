use crate::net::endpoint;
use crate::plex::plex_tls;
#[path = "api.rs"]
pub(crate) mod api;
pub(crate) mod cover_thumb;
pub(crate) mod cross_reference;
#[path = "hb_api.rs"]
pub(crate) mod hb_api;
pub(crate) mod images;
pub(crate) mod introdb;
#[path = "library_sort.rs"]
pub(crate) mod library_sort;
pub(crate) mod listener;
pub(crate) mod markers;
pub(crate) mod media_watch;
pub(crate) mod metadata_records;
pub(crate) mod metrics;
mod subtitles;
pub(crate) mod subtitle_language;
pub(crate) mod subtitle_provider;
pub(crate) mod transcode;
pub(crate) mod update;
pub(crate) mod web_transcode;

pub(crate) use api::{
    admin_password_valid, audiobook_item_cover, audiobook_item_matches, clean_relative_path,
    description_html, image_response, is_hidden_path, item_artwork_url_with_version,
    settings_error, stream_for_id, web_auth_gate, web_title_sort_key, with_full_query,
};
#[cfg(test)]
pub(crate) use api::{
    contains_hidden_component, episode_artwork_url, folder_card_json, item_artwork_url,
    item_cover_full_url, item_cover_full_url_with_version, manual_search_author,
    media_card_json, ordered_continue_paths,
    schedule_tv_show_recovery, show_page_rematch_attempts, show_page_rematch_in_flight,
    unwatched_episode_count, SHOW_PAGE_REMATCH_MAX_ATTEMPTS,
};

pub(crate) use crate::plex::api::{
    plex_account_id, plex_account_resource_inventory, plex_artwork, plex_auth_callback,
    plex_auth_client_identifier, plex_auth_product, plex_auth_status, plex_auth_url, plex_codec,
    plex_connection_urls, plex_connectivity_check, plex_cors, plex_device_announce_query,
    plex_device_announce_url, plex_device_jwk, plex_device_key, plex_external_subtitle_id,
    plex_frame_cover, plex_json, plex_language, plex_language_code_3, plex_machine_identifier,
    plex_media_id, plex_notification_response, plex_part_id, plex_photo_source,
    plex_playback_decision, plex_playback_media_from_query, plex_prefs, plex_presence_url,
    plex_profile_requests_hls_mkv, plex_protocol_response, plex_query_value, plex_rating_key,
    plex_remux_resource, plex_remux_start, plex_request_token, plex_resource_connection_summary,
    plex_resources_contain, plex_resources_contain_local_connection,
    plex_resources_contain_local_https, plex_root, plex_scrobble, plex_section_metadata,
    plex_server_identity_headers, plex_server_registration_url, plex_server_registration_xml,
    plex_startup_registration,
    plex_timeline, plex_track_label, plex_track_label_with_fallback, plex_track_language,
    plex_translated_single_subtitle_id, plex_translated_subtitle_id, plex_tv_season_groups,
    plex_tv_season_key, plex_tv_show_groups,
    plex_user_avatar, plex_user_avatar_source, plex_video_level, plex_video_profile,
    plex_video_resolution, plex_webhook_access_tokens, plex_webhook_account,
    plex_webhook_account_from_access_tokens, plex_webhook_destinations,
    plex_webhook_destinations_for_account, plex_webhook_metadata, plex_webhook_player,
    plex_webhook_server_token, PlexClaimTokenResponse, PlexPinResponse, PlexRemuxSession,
    PlexScrobbleQuery, PlexStreamSelection, PlexTimelineQuery, PlexTvShowGroup,
    PLEX_DEFAULT_AUDIO_LANGUAGE,
};
#[cfg(test)]
pub(crate) use crate::plex::api::{
    plex_auth_pin_id, plex_children_json, plex_connectivity_url,
    plex_direct_play_decision_response, plex_empty_extras_response, plex_episode_search_rank,
    plex_frame_cover_cache_path, plex_frame_cover_with_ffmpeg, plex_genre_tokens,
    plex_hub_categories, plex_library_children_container, plex_library_media_container,
    plex_library_provider_features, plex_mark_direct_play, plex_paged_children,
    plex_pin_error_summary, plex_pin_status_url, plex_play_queue_response,
    plex_play_queue_source_uri, plex_publish_urls, plex_publishable_address, plex_query_media_id,
    plex_queue_item_without_playback_decision, plex_ranked_tv_shows, plex_rating_key_from_source,
    plex_remux_audio_mode, plex_safe_numeric_id, plex_scrobble_threshold_reached, plex_search_hubs,
    plex_search_rank, plex_search_result_entries, plex_search_type_matches, plex_stream_id,
    plex_stream_id_and_format, plex_tv_episode_parents, plex_tv_season_json, plex_tv_show_json,
    plex_video_json, plex_webhook_destinations_from_response, plex_webhook_event_for_transition,
    PlexPinStatusResponse,
};

use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use axum::{
    body::Body,
    extract::{
        ws::{Message, WebSocketUpgrade},
        DefaultBodyLimit, Form, FromRequestParts, Path, Query, RawForm, RawQuery, State,
    },
    http::{header, HeaderMap, HeaderValue, Method, Request, StatusCode, Uri},
    middleware::{self, Next},
    response::{Html, IntoResponse, Redirect, Response},
    Json, Router,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use clap::Parser;
use matroska_demuxer::{Frame as MatroskaFrame, MatroskaFile, TrackType};
pub(crate) use plex_tls::PlexTls;
use rand_core::{OsRng, RngCore};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    io::{self, Write},
    net::SocketAddr,
    path::{Component, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicU16, AtomicU64, AtomicU8, Ordering},
        Arc, Mutex, OnceLock, RwLock,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncSeekExt, SeekFrom},
};
use tokio_util::io::ReaderStream;
use tracing::{
    debug,
    field::{Field, Visit},
    info, warn, Event, Subscriber,
};
use tracing_subscriber::{
    filter::EnvFilter,
    fmt::{
        format::{FormatEvent, FormatFields, Writer},
        time::FormatTime,
        FmtContext,
    },
    layer::SubscriberExt,
    registry::LookupSpan,
    reload,
    util::SubscriberInitExt,
    Layer,
};

pub(crate) const WEB_LIBRARY_PAGE_SIZE: usize = 60;

/// Per-shelf cap for /api/web/home. The client carousels the shelf in
/// windows of 8 (continue watching) and 10 (recently added), so the server
/// returns enough items to page through.
pub(crate) const WEB_HOME_SHELF_LIMIT: usize = 40;
pub(crate) const WEB_UI_PORT: u16 = 4826;
const ABS_PORT: u16 = 13378;
/// The Immich-compatible listener uses Immich's conventional port so an
/// Immich phone client only needs the host address.
const IMMICH_PORT: u16 = 2283;
pub(crate) const USER_ID: &str = "admin";

static MARKER_DETECTION_GROUPS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

fn begin_marker_detection_group(
    state: &AppState,
    key: String,
    library_name: String,
    show: &str,
    season: u32,
    kind: markers::MarkerKind,
) -> Option<metrics::ActivityGuard> {
    let inserted = MARKER_DETECTION_GROUPS
        .get_or_init(Default::default)
        .lock()
        .map(|mut groups| groups.insert(key.clone()))
        .unwrap_or(false);
    if !inserted {
        return None;
    }
    Some(metrics::ActivityGuard::begin(
        &state.metrics,
        format!("markers:{key}"),
        format!("{} detection", kind.as_str()),
        format!("{show} · Season {season}"),
        format!("Library: {library_name}"),
    ))
}

fn begin_movie_marker_detection(
    state: &AppState,
    key: String,
    library_name: String,
    title: &str,
) -> Option<metrics::ActivityGuard> {
    let inserted = MARKER_DETECTION_GROUPS
        .get_or_init(Default::default)
        .lock()
        .map(|mut groups| groups.insert(key.clone()))
        .unwrap_or(false);
    if !inserted {
        return None;
    }
    Some(metrics::ActivityGuard::begin(
        &state.metrics,
        format!("markers:{key}"),
        "markers detection",
        title.to_owned(),
        format!("Library: {library_name}"),
    ))
}

fn end_marker_detection_group(key: &str) {
    if let Ok(mut groups) = MARKER_DETECTION_GROUPS.get_or_init(Default::default).lock() {
        groups.remove(key);
    }
}

#[derive(Parser, Debug, Clone)]
#[command(version, disable_version_flag = true)]
struct Args {
    /// Print version
    #[arg(short = 'v', long = "version", action = clap::ArgAction::Version)]
    version: (),

    /// Config directory, or a path to config.toml (default: ./config).
    #[arg(long, value_name = "DIRECTORY")]
    config: Option<PathBuf>,
    /// Bind address for the Plex API listener (default: 0.0.0.0:32400).
    /// Its IP is also used for the other listeners.
    #[arg(long)]
    bind: Option<SocketAddr>,
    /// Port for the Harbinger web UI (default 4826). This is not the Plex
    /// API port.
    #[arg(long, value_name = "PORT")]
    port: Option<u16>,
    /// Skip the Plex, Audiobookshelf, and Immich API listeners and Plex GDM
    /// discovery. Only the Harbinger web UI is served.
    #[arg(long)]
    no_api: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SkipMode {
    Automatic,
    Manual,
    Off,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct Config {
    #[serde(default = "default_bind")]
    pub(crate) bind: String,
    #[serde(default)]
    pub(crate) libraries: Vec<ConfigLibrary>,
    #[serde(default = "default_metadata_storage")]
    pub(crate) metadata_storage: String,
    #[serde(default)]
    pub(crate) tmdb_bearer_token: Option<String>,
    #[serde(default = "default_audio_language_primary")]
    pub(crate) audio_language_primary: String,
    #[serde(default)]
    pub(crate) audio_language_secondary: Option<String>,
    #[serde(default = "default_subtitle_language_primary")]
    pub(crate) subtitle_language_primary: String,
    #[serde(default = "default_subtitle_language_secondary")]
    pub(crate) subtitle_language_secondary: String,
    #[serde(default = "default_true")]
    pub(crate) bilingual_subtitles_enabled: bool,
    /// User OpenSubtitles REST API key. Overrides the bundled key for the
    /// OpenSubtitles fallback provider; the Plex provider needs no key.
    #[serde(default)]
    pub(crate) subtitle_provider_api_key: Option<String>,
    /// Opt-in background subtitle downloading after library scans
    /// (@rules.subtitles.automatic_download). Off by default.
    #[serde(default)]
    pub(crate) subtitle_automatic_download: bool,
    /// Minimum 0-100 score an automatic search result must reach to be
    /// downloaded (@rules.subtitles.automatic_download).
    #[serde(default = "default_subtitle_minimum_score")]
    pub(crate) subtitle_minimum_score: u32,
    #[serde(default = "default_skip_mode")]
    pub(crate) skip_intro_mode: SkipMode,
    #[serde(default = "default_skip_mode")]
    pub(crate) skip_credits_mode: SkipMode,
    #[serde(default = "default_true")]
    pub(crate) marker_detection_enabled: bool,
    /// Whether the MCP endpoint answers. The listener is shared with the web
    /// surface, so this is a live gate rather than a startup-only bind.
    #[serde(default = "default_true")]
    pub(crate) mcp_enabled: bool,
    /// Hostnames the MCP endpoint accepts in the `Host` header. The SDK allows
    /// loopback by default to stop DNS rebinding; a server reached by its own
    /// name or through a reverse proxy must list it here.
    #[serde(default)]
    pub(crate) mcp_allowed_hosts: Vec<String>,
    /// Whether the OPDS catalog answers on the web surface. Like MCP, this is
    /// a live gate on a shared listener rather than a startup-only bind.
    #[serde(default = "default_true")]
    pub(crate) opds_enabled: bool,
    /// Whether the Plex API listener binds. `--no-api` turns it off for one
    /// run; GDM discovery and plex.tv publication follow the listener.
    #[serde(default = "default_true")]
    pub(crate) plex_enabled: bool,
    /// Whether the Audiobookshelf compatibility listener binds.
    #[serde(default = "default_true")]
    pub(crate) audiobookshelf_enabled: bool,
    /// Whether the Immich compatibility listener binds.
    #[serde(default = "default_true")]
    pub(crate) immich_enabled: bool,
    /// Port for the Harbinger web UI. `--port` overrides it for one run.
    #[serde(default = "default_web_port")]
    pub(crate) web_port: u16,
    /// Port for the Audiobookshelf compatibility listener.
    #[serde(default = "default_audiobookshelf_port")]
    pub(crate) audiobookshelf_port: u16,
    /// Port for the Immich compatibility listener.
    #[serde(default = "default_immich_port")]
    pub(crate) immich_port: u16,
    #[serde(default)]
    pub(crate) plex_account_preferences: BTreeMap<String, String>,
}

impl SkipMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::Manual => "manual",
            Self::Off => "off",
        }
    }
}

fn parse_skip_mode(value: &str) -> Option<SkipMode> {
    match value.trim() {
        "automatic" => Some(SkipMode::Automatic),
        "manual" => Some(SkipMode::Manual),
        "off" => Some(SkipMode::Off),
        _ => None,
    }
}

fn default_skip_mode() -> SkipMode {
    SkipMode::Manual
}

fn default_audio_language_primary() -> String {
    PLEX_DEFAULT_AUDIO_LANGUAGE.to_owned()
}

fn default_subtitle_language_primary() -> String {
    "en".to_owned()
}
fn default_subtitle_language_secondary() -> String {
    "vi".to_owned()
}

fn default_subtitle_minimum_score() -> u32 {
    60
}

fn normalize_preferred_language(language: &str) -> Option<String> {
    let trimmed = language.trim();
    if trimmed.is_empty() {
        return None;
    }
    let code = plex_language(trimmed).0;
    let normalized = if code == "und" {
        trimmed.to_ascii_lowercase()
    } else {
        code.to_owned()
    };
    (!normalized.is_empty()).then_some(normalized)
}

pub(crate) fn configured_bilingual_languages(state: &AppState) -> (bool, String, String) {
    state
        .config
        .lock()
        .ok()
        .map(|config| {
            (
                config.bilingual_subtitles_enabled && config.subtitle_language_primary != "off",
                config.subtitle_language_primary.clone(),
                config.subtitle_language_secondary.clone(),
            )
        })
        .unwrap_or_else(|| {
            (
                false,
                default_subtitle_language_primary(),
                default_subtitle_language_secondary(),
            )
        })
}

pub(crate) fn effective_plex_language_settings(
    state: &AppState,
) -> (bool, String, Option<String>, String, String) {
    state
        .config
        .lock()
        .ok()
        .map(|config| {
            let preferred = |key: &str, fallback: &str| {
                config
                    .plex_account_preferences
                    .get(key)
                    .and_then(|language| normalize_preferred_language(language))
                    .unwrap_or_else(|| {
                        normalize_preferred_language(fallback)
                            .unwrap_or_else(|| fallback.to_owned())
                    })
            };
            let audio_secondary = config
                .audio_language_secondary
                .as_deref()
                .and_then(normalize_preferred_language);
            let subtitle_primary =
                preferred("defaultSubtitleLanguage", &config.subtitle_language_primary);
            let subtitle_secondary =
                normalize_preferred_language(&config.subtitle_language_secondary)
                    .unwrap_or_else(|| config.subtitle_language_secondary.clone());
            (
                config.bilingual_subtitles_enabled && subtitle_primary != "off",
                preferred("defaultAudioLanguage", &config.audio_language_primary),
                audio_secondary,
                subtitle_primary,
                subtitle_secondary,
            )
        })
        .unwrap_or_else(|| {
            (
                false,
                default_audio_language_primary(),
                None,
                default_subtitle_language_primary(),
                default_subtitle_language_secondary(),
            )
        })
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct ConfigLibrary {
    pub(crate) name: String,
    pub(crate) kind: String,
    #[serde(default = "default_true")]
    pub(crate) enabled: bool,
    #[serde(default)]
    pub(crate) folders: Vec<PathBuf>,
    #[serde(default = "default_true")]
    pub(crate) show_recently_added: bool,
    #[serde(default = "default_true")]
    pub(crate) show_continue_watching: bool,
    #[serde(default = "default_true")]
    pub(crate) scan_enabled: bool,
    #[serde(default = "default_scan_interval_value")]
    pub(crate) scan_interval_value: u32,
    #[serde(default = "default_scan_interval_unit")]
    pub(crate) scan_interval_unit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) plex_agent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) plex_scanner: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) plex_language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) metadata_agent_provider_group_id: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) plex_preferences: Option<BTreeMap<String, String>>,
}

fn default_bind() -> String {
    "0.0.0.0:32400".to_owned()
}
fn default_metadata_storage() -> String {
    "config".to_owned()
}
fn default_true() -> bool {
    true
}
fn default_web_port() -> u16 {
    WEB_UI_PORT
}
fn default_audiobookshelf_port() -> u16 {
    ABS_PORT
}
fn default_immich_port() -> u16 {
    IMMICH_PORT
}

pub(crate) fn default_scan_interval_value() -> u32 {
    5
}

pub(crate) fn default_scan_interval_unit() -> String {
    "minutes".to_owned()
}

#[derive(Default)]
pub(crate) struct LibraryScanLocks {
    locks: Mutex<HashMap<(usize, LibraryScanLock), Arc<tokio::sync::Mutex<()>>>>,
    inventory_queue: Mutex<InventoryScanQueue>,
}

#[derive(Default)]
struct InventoryScanQueue {
    active: HashSet<usize>,
    // At most one rerun is retained for each library. The tuple is
    // (force, match_unmatched, manual).
    pending: HashMap<usize, (bool, bool, bool)>,
}

#[derive(Clone)]
pub(crate) struct AppState {
    pub(crate) config: Arc<Mutex<Config>>,
    pub(crate) config_path: Arc<PathBuf>,
    pub(crate) db: Arc<Mutex<Connection>>,
    pub(crate) server_name: Arc<RwLock<String>>,
    pub(crate) machine_identifier: Arc<str>,
    pub(crate) root: Arc<PathBuf>,
    pub(crate) media: Arc<RwLock<Arc<Vec<Media>>>>,
    pub(crate) inventory_scan_lock: Arc<tokio::sync::Mutex<()>>,
    pub(crate) scan_locks: Arc<LibraryScanLocks>,
    pub(crate) plex_notifications: tokio::sync::broadcast::Sender<String>,
    pub(crate) media_info: Arc<Mutex<HashMap<String, serde_json::Value>>>,
    pub(crate) media_info_pending: Arc<Mutex<HashSet<String>>>,
    pub(crate) media_info_inspection_lock: Arc<tokio::sync::Mutex<()>>,
    pub(crate) plex_stream_selections: Arc<Mutex<HashMap<u64, PlexStreamSelection>>>,
    pub(crate) plex_play_queues: Arc<Mutex<HashMap<u64, serde_json::Value>>>,
    pub(crate) next_plex_play_queue_id: Arc<AtomicU64>,
    pub(crate) plex_playback_states: Arc<Mutex<HashMap<String, String>>>,
    pub(crate) plex_remux_sessions: Arc<Mutex<HashMap<String, PlexRemuxSession>>>,
    pub(crate) plex_scrobbled_sessions: Arc<Mutex<HashSet<String>>>,
    pub(crate) plex_webhook_delivery_lock: Arc<tokio::sync::Mutex<()>>,
    pub(crate) metrics: metrics::Metrics,
    pub(crate) updates: Arc<update::UpdateManager>,
    /// The port the web UI listener bound, so surfaces that hand out web
    /// URLs (the cross-surface redirect) name the real port. Shared because
    /// the listener binds after `AppState` is cloned out, and an ephemeral
    /// port (0) only resolves to its real value at bind time.
    pub(crate) web_port: Arc<std::sync::atomic::AtomicU16>,

    pub(crate) plex_tls: PlexTls,
}

static TRANSLATION_CACHE_LOCKS: OnceLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> =
    OnceLock::new();
static ACTIVE_TRANSLATION_JOBS: OnceLock<Mutex<HashMap<String, ActiveTranslationJob>>> =
    OnceLock::new();

struct ActiveTranslationJob {
    media_id: String,
    explicit: bool,
    cancelled: Arc<std::sync::atomic::AtomicBool>,
}

const BILINGUAL_INCOMPLETE_NOTICE: &str =
    "Google Translate rate limit reached. Wait a while and try again.";
const BILINGUAL_GENERATING_NOTICE: &str = "Generating bilingual subtitles, please reload";

pub(crate) fn bilingual_translation_job_key(media: &Media, first: &str, second: &str) -> String {
    format!(
        "prepared:{}:{}:{}:{}",
        media.id,
        media.path.display(),
        first,
        second
    )
}

fn start_translation_job(
    job_key: String,
    media_id: String,
    explicit: bool,
) -> Option<Arc<std::sync::atomic::AtomicBool>> {
    let mut jobs = ACTIVE_TRANSLATION_JOBS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .ok()?;
    if jobs.contains_key(&job_key) {
        return None;
    }
    let cancelled = Arc::new(std::sync::atomic::AtomicBool::new(false));
    jobs.insert(
        job_key,
        ActiveTranslationJob {
            media_id,
            explicit,
            cancelled: cancelled.clone(),
        },
    );
    Some(cancelled)
}

fn finish_translation_job(job_key: &str) {
    if let Some(jobs) = ACTIVE_TRANSLATION_JOBS.get() {
        if let Ok(mut jobs) = jobs.lock() {
            jobs.remove(job_key);
        }
    }
}

pub(crate) fn cancel_streaming_translation_jobs(media_id: &str) {
    if let Some(jobs) = ACTIVE_TRANSLATION_JOBS.get() {
        if let Ok(jobs) = jobs.lock() {
            let mut cancelled = 0;
            for job in jobs
                .values()
                .filter(|job| job.media_id == media_id && !job.explicit)
            {
                if !job
                    .cancelled
                    .swap(true, std::sync::atomic::Ordering::AcqRel)
                {
                    cancelled += 1;
                }
            }
            if cancelled > 0 {
                info!(
                    media_id,
                    jobs = cancelled,
                    "playback stopped; cancelling streaming subtitle translation"
                );
            }
        }
    }
}

fn cancel_all_translation_jobs() {
    if let Some(jobs) = ACTIVE_TRANSLATION_JOBS.get() {
        if let Ok(jobs) = jobs.lock() {
            for job in jobs.values() {
                job.cancelled
                    .store(true, std::sync::atomic::Ordering::Release);
            }
        }
    }
}

#[derive(Clone)]
pub(crate) struct Media {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) path: PathBuf,
    pub(crate) size: u64,
    pub(crate) container: String,
    pub(crate) mime: String,
    pub(crate) metadata_revision: u64,
    /// File mtime in seconds, captured when the inventory was built. Request
    /// paths sort and build cache stamps from this instead of calling
    /// `fs::metadata` per item (`@rules.harbinger.no_request_storms`).
    pub(crate) modified_at: u64,
}

pub(crate) fn media_snapshot(state: &AppState) -> Arc<Vec<Media>> {
    state
        .media
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
}

pub(crate) fn load_cached_media(
    db: &Connection,
    config: &Config,
) -> Result<Vec<Media>, rusqlite::Error> {
    let metadata_revision = crate::clock::now_seconds() as u64;
    let mut result = Vec::new();
    for (library_index, library) in config.libraries.iter().enumerate() {
        let folders = library
            .folders
            .iter()
            .filter_map(|configured| {
                std::fs::canonicalize(configured)
                    .ok()
                    .map(|canonical| (configured.clone(), canonical))
            })
            .collect::<Vec<_>>();
        let mut statement = db.prepare(
            "SELECT i.media_key, i.canonical_path, m.title
               FROM media_identity i
               JOIN media m ON m.media_key = i.media_key
              WHERE i.library_section = ?1
              ORDER BY i.canonical_path",
        )?;
        let mut dropped: Vec<(String, PathBuf, &'static str)> = Vec::new();
        let rows = statement.query_map([library_index as i64 + 1], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (media_key, canonical_path, title) = row?;
            let canonical_path = PathBuf::from(canonical_path);
            let path = folders
                .iter()
                .find_map(|(configured, canonical)| {
                    canonical_path
                        .strip_prefix(canonical)
                        .ok()
                        .map(|relative| configured.join(relative))
                })
                .unwrap_or(canonical_path);
            let belongs_to_library = folders.iter().any(|(configured, canonical)| {
                path.starts_with(configured) || path.starts_with(canonical)
            });
            if !belongs_to_library {
                continue;
            }
            let Some((container, mime)) =
                crate::harbinger::images::library_item_type(&library.kind, &path)
            else {
                dropped.push((media_key.clone(), path.clone(), "unsupported container"));
                continue;
            };
            let file_metadata = match std::fs::metadata(&path) {
                Ok(metadata) if metadata.is_file() => metadata,
                Ok(_) => {
                    dropped.push((media_key.clone(), path.clone(), "not a file"));
                    continue;
                }
                Err(_) => {
                    dropped.push((media_key.clone(), path.clone(), "stat failed"));
                    continue;
                }
            };
            result.push(Media {
                id: media_key,
                title,
                size: file_metadata.len(),
                path,
                container: container.to_owned(),
                mime: mime.to_owned(),
                metadata_revision,
                modified_at: file_metadata
                    .modified()
                    .ok()
                    .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                    .map(|duration| duration.as_secs())
                    .unwrap_or_default(),
            });
        }
        if !dropped.is_empty() {
            warn!(
                library = %library.name,
                dropped = dropped.len(),
                indexed = result.len(),
                samples = ?dropped
                    .iter()
                    .take(3)
                    .map(|(id, path, reason)| format!("{id} {} ({reason})", path.display()))
                    .collect::<Vec<_>>(),
                "cached media dropped while rebuilding the inventory"
            );
        }
    }
    Ok(result)
}

struct LocalSecondTimer;

impl FormatTime for LocalSecondTimer {
    fn format_time(&self, writer: &mut Writer<'_>) -> std::fmt::Result {
        write!(
            writer,
            "{}",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S %z")
        )
    }
}

fn default_log_tag(target: &str) -> &'static str {
    if target.starts_with("harbinger::audiobookshelf") {
        "abs"
    } else if target.starts_with("harbinger::plex") {
        "plex"
    } else if target.starts_with("harbinger::opds") {
        "opds"
    } else {
        "hb"
    }
}

/// The effective surface tag for an HTTP request. The web listener carries the
/// admin API and SPA as `hb`, but OPDS is its own catalog surface on the same
/// listener: tag its requests `opds` so traces and logs filter cleanly.
fn http_request_tag(listener: &'static str, path: &str) -> &'static str {
    if listener == "hb" && (path == "/opds" || path.starts_with("/opds/")) {
        "opds"
    } else {
        listener
    }
}

fn logfmt_needs_quotes(value: &str) -> bool {
    value.is_empty()
        || value
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control() || matches!(ch, '"' | '=' | '\\'))
}

fn logfmt_value(value: &str) -> String {
    use std::fmt::Write as _;

    if !logfmt_needs_quotes(value) {
        return value.to_owned();
    }
    let mut output = String::with_capacity(value.len() + 2);
    output.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => output.push_str("\\\\"),
            '"' => output.push_str("\\\""),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            ch if ch.is_control() => {
                let _ = write!(output, "\\u{{{:x}}}", ch as u32);
            }
            ch => output.push(ch),
        }
    }
    output.push('"');
    output
}

#[derive(Default)]
struct LogfmtFields {
    values: Vec<(String, String)>,
}

impl LogfmtFields {
    fn push(&mut self, field: &Field, value: String) {
        self.values.push((field.name().to_owned(), value));
    }
}

impl Visit for LogfmtFields {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.push(field, format!("{value:?}"));
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.push(field, value.to_owned());
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.push(field, value.to_string());
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.push(field, value.to_string());
    }

    fn record_i128(&mut self, field: &Field, value: i128) {
        self.push(field, value.to_string());
    }

    fn record_u128(&mut self, field: &Field, value: u128) {
        self.push(field, value.to_string());
    }

    fn record_f64(&mut self, field: &Field, value: f64) {
        self.push(field, value.to_string());
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.push(field, value.to_string());
    }

    fn record_error(&mut self, field: &Field, value: &(dyn std::error::Error + 'static)) {
        self.push(field, value.to_string());
    }
}

struct LogfmtFormat<T> {
    timer: T,
}

impl<S, N, T> FormatEvent<S, N> for LogfmtFormat<T>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
    T: FormatTime,
{
    fn format_event(
        &self,
        _ctx: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> std::fmt::Result {
        let mut timestamp = String::new();
        self.timer.format_time(&mut Writer::new(&mut timestamp))?;
        let level = match *event.metadata().level() {
            tracing::Level::ERROR => "ERR",
            tracing::Level::WARN => "WRN",
            tracing::Level::INFO => "INF",
            tracing::Level::DEBUG => "DBG",
            tracing::Level::TRACE => "TRC",
        };
        write!(writer, "{timestamp} [{level}]")?;

        let mut recorded = LogfmtFields::default();
        event.record(&mut recorded);
        let mut source_tag = None;
        let mut message = None;
        let mut fields = Vec::new();
        for (name, value) in recorded.values {
            match name.as_str() {
                "tag" => source_tag = Some(value),
                "message" => message = Some(value),
                _ => fields.push((name, value)),
            }
        }

        let source =
            source_tag.unwrap_or_else(|| default_log_tag(event.metadata().target()).to_owned());
        write!(writer, " tag={}", logfmt_value(&source))?;
        for (name, value) in fields {
            write!(writer, " {}={}", name, logfmt_value(&value))?;
        }
        if let Some(message) = message {
            write!(writer, " msg={}", logfmt_value(&message))?;
        }
        writeln!(writer)
    }
}

/// Raw logfmt wire format for stdout — `ts=... level=... tag=...`. This is
/// the machine-oriented form the terminal pipeline (`hl`) and `output.log`
/// are written for; the human-readable `YYYY-MM-DD HH:MM:SS +ZZZZ [LVL]`
/// display form (above) exists only in the web log view, its live socket,
/// and the download.
struct RawLogfmtFormat<T> {
    timer: T,
}

impl<S, N, T> FormatEvent<S, N> for RawLogfmtFormat<T>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
    T: FormatTime,
{
    fn format_event(
        &self,
        _ctx: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> std::fmt::Result {
        let mut timestamp = String::new();
        self.timer.format_time(&mut Writer::new(&mut timestamp))?;
        write!(writer, "ts={}", logfmt_value(&timestamp))?;

        let mut recorded = LogfmtFields::default();
        event.record(&mut recorded);
        let mut source_tag = None;
        let mut message = None;
        let mut fields = Vec::new();
        for (name, value) in recorded.values {
            match name.as_str() {
                "tag" => source_tag = Some(value),
                "message" => message = Some(value),
                _ => fields.push((name, value)),
            }
        }

        let level = event.metadata().level().as_str().to_ascii_lowercase();
        let source =
            source_tag.unwrap_or_else(|| default_log_tag(event.metadata().target()).to_owned());
        write!(writer, " level={}", logfmt_value(&level))?;
        write!(writer, " tag={}", logfmt_value(&source))?;
        for (name, value) in fields {
            write!(writer, " {}={}", name, logfmt_value(&value))?;
        }
        if let Some(message) = message {
            write!(writer, " msg={}", logfmt_value(&message))?;
        }
        writeln!(writer)
    }
}

const MAX_LOG_LINES: usize = 1000;
/// The UI keeps a short live buffer; downloads retain a much longer history so
/// a slow startup is still available after the live buffer has rolled over.
const MAX_LOG_HISTORY_LINES: usize = 20_000;
const MAX_LOG_LINE_BYTES: usize = 4096;
/// The ring dies with the process, so lines before a crash or a restart would
/// be lost. A log file beside the config keeps the retained history alive
/// across restarts; startup seeds the ring from it, so a log query right
/// after a crash still shows what killed the previous process. The cap bounds
/// the file: past it the oldest lines are dropped, keeping the retained tail.
const DEFAULT_LOG_FILE_CAP: u64 = 8 * 1024 * 1024;
static LOG_BUFFER: OnceLock<Mutex<VecDeque<String>>> = OnceLock::new();
static LOG_HISTORY: OnceLock<Mutex<VecDeque<String>>> = OnceLock::new();
static LOG_SEQUENCE: AtomicU64 = AtomicU64::new(0);
/// Commands for the one writer thread that owns the log file. Log appends
/// and the byte-cap rotation are blocking filesystem work, so they never run
/// on a Tokio worker (@rules.harbinger.no_request_storms): the emitting
/// thread only queues the payload.
enum LogWriterCommand {
    /// Open `path` for appending and report the result to the caller.
    Init {
        path: PathBuf,
        reply: std::sync::mpsc::Sender<Option<std::io::Error>>,
    },
    Append(Vec<u8>),
    /// Forget the file's lines: truncate it and reset the byte counter.
    Clear,
    /// Answer once every queued command has been processed; tests use it to
    /// observe the file after pushing lines.
    #[cfg_attr(not(test), allow(dead_code))]
    Sync(std::sync::mpsc::Sender<()>),
}
/// Bounded so a wedged disk cannot grow the queue without limit; a full
/// queue drops the line (the in-memory ring still holds it).
const LOG_WRITER_QUEUE_CAPACITY: usize = 4096;
static LOG_WRITER: OnceLock<std::sync::mpsc::SyncSender<LogWriterCommand>> = OnceLock::new();
/// Whether the writer thread currently holds a live log file.
static LOG_FILE_AVAILABLE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static LOG_FILE_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);
/// Bytes currently in the file, tracked in-process so rotation needs no stat.
static LOG_FILE_BYTES: AtomicU64 = AtomicU64::new(0);
/// Write failures since init; file persistence is disabled after the first.
static LOG_FILE_WRITE_ERRORS: AtomicU64 = AtomicU64::new(0);
static LOG_FILE_CAP: AtomicU64 = AtomicU64::new(DEFAULT_LOG_FILE_CAP);
/// Serializes tests that touch the process-wide log state — the in-memory
/// ring, the broadcast, and the log-file slot — so one test's pushes, init,
/// rotation, or clear cannot interleave with another's assertions. The log
/// file keeps the retained history alive across restarts: startup seeds the
/// ring from the file's tail, pushes append to it, rotation keeps the tail
/// bounded, and a failed file never blocks logging.
#[cfg(test)]
pub(crate) static LOG_TEST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static HTTP_REQUEST_SEQUENCE: AtomicU64 = AtomicU64::new(0);
static LOG_BROADCAST: OnceLock<tokio::sync::broadcast::Sender<LogEvent>> = OnceLock::new();

#[derive(Clone)]
pub(crate) enum LogEvent {
    Entry(u64, String),
    Cleared(u64),
}

fn log_broadcast() -> &'static tokio::sync::broadcast::Sender<LogEvent> {
    LOG_BROADCAST.get_or_init(|| tokio::sync::broadcast::channel(1024).0)
}

static WEB_SUBTITLE_SELECTION_BROADCAST: OnceLock<tokio::sync::broadcast::Sender<(u64, u64)>> =
    OnceLock::new();

pub(crate) fn web_subtitle_selection_broadcast(
) -> &'static tokio::sync::broadcast::Sender<(u64, u64)> {
    WEB_SUBTITLE_SELECTION_BROADCAST.get_or_init(|| tokio::sync::broadcast::channel(128).0)
}

#[derive(Clone)]
struct LogBufferMakeWriter;

struct LogBufferWriter {
    pending: Vec<u8>,
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for LogBufferMakeWriter {
    type Writer = LogBufferWriter;

    fn make_writer(&'a self) -> Self::Writer {
        LogBufferWriter {
            pending: Vec::new(),
        }
    }
}

// The buffer writer feeds only the in-memory log store that backs the web
// log view, the live socket, and the download — stdout gets its own
// raw-format layer (see `RawLogfmtFormat`), so the terminal pipeline and
// output.log keep the machine-oriented wire format.
impl Write for LogBufferWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.pending.extend_from_slice(bytes);
        while let Some(newline) = self.pending.iter().position(|byte| *byte == b'\n') {
            let line = self.pending.drain(..=newline).collect::<Vec<_>>();
            push_log_line(String::from_utf8_lossy(&line[..line.len() - 1]).into_owned());
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if !self.pending.is_empty() {
            push_log_line(String::from_utf8_lossy(&std::mem::take(&mut self.pending)).into_owned());
        }
        Ok(())
    }
}

impl Drop for LogBufferWriter {
    fn drop(&mut self) {
        if !self.pending.is_empty() {
            push_log_line(String::from_utf8_lossy(&std::mem::take(&mut self.pending)).into_owned());
        }
    }
}

fn strip_ansi_sequences(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(character) = chars.next() {
        if character != '\u{1b}' {
            output.push(character);
            continue;
        }
        match chars.next() {
            Some('[') => {
                for sequence_character in chars.by_ref() {
                    if ('@'..='~').contains(&sequence_character) {
                        break;
                    }
                }
            }
            Some(']') => {
                while let Some(sequence_character) = chars.next() {
                    if sequence_character == '\u{7}'
                        || (sequence_character == '\u{1b}' && chars.next() == Some('\\'))
                    {
                        break;
                    }
                }
            }
            Some(_) => {}
            None => break,
        }
    }
    output
}

pub(crate) fn push_log_line(line: String) {
    let line = strip_ansi_sequences(&line)
        .chars()
        .take(MAX_LOG_LINE_BYTES)
        .collect::<String>();
    {
        let mut logs = LOG_BUFFER
            .get_or_init(|| Mutex::new(VecDeque::new()))
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if logs.len() == MAX_LOG_LINES {
            logs.pop_front();
        }
        logs.push_back(line.clone());
    }
    {
        let mut history = LOG_HISTORY
            .get_or_init(|| Mutex::new(VecDeque::new()))
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if history.len() == MAX_LOG_HISTORY_LINES {
            history.pop_front();
        }
        history.push_back(line.clone());
    }
    let sequence = LOG_SEQUENCE.fetch_add(1, Ordering::Relaxed) + 1;
    let _ = log_broadcast().send(LogEvent::Entry(sequence, line.clone()));
    // No ring lock is held here: a failed append warns through tracing, and
    // the nested line re-enters this function.
    append_log_file(&line);
}

/// The log file path for a config path: beside config.toml.
pub(crate) fn log_file_path_for(config_path: &std::path::Path) -> PathBuf {
    config_path
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .join("harbinger.log")
}

/// Start persisting log lines at `path` and seed the retained history from
/// the file's tail, so a restart — or a crash followed by one — still answers
/// log queries with what the previous process recorded. A failure disables
/// file persistence; logging itself must never wedge the server.
/// The writer thread that owns the log file: opens it, appends queued
/// lines, rotates past the byte cap, and truncates on clear — all blocking
/// filesystem work confined to this one thread, never a Tokio worker.
fn log_writer() -> &'static std::sync::mpsc::SyncSender<LogWriterCommand> {
    LOG_WRITER.get_or_init(|| {
        let (sender, receiver) = std::sync::mpsc::sync_channel(LOG_WRITER_QUEUE_CAPACITY);
        std::thread::Builder::new()
            .name("harbinger-log-writer".to_owned())
            .spawn(move || log_writer_thread(receiver))
            .expect("spawn the log writer thread");
        sender
    })
}

fn log_writer_thread(receiver: std::sync::mpsc::Receiver<LogWriterCommand>) {
    let mut file: Option<std::fs::File> = None;
    let mut path: Option<PathBuf> = None;
    while let Ok(command) = receiver.recv() {
        match command {
            LogWriterCommand::Init { path: next, reply } => {
                file = None;
                match std::fs::OpenOptions::new().append(true).create(true).open(&next) {
                    Ok(handle) => {
                        let bytes = std::fs::metadata(&next).map(|meta| meta.len()).unwrap_or(0);
                        LOG_FILE_BYTES.store(bytes, Ordering::Relaxed);
                        LOG_FILE_AVAILABLE.store(true, Ordering::Relaxed);
                        file = Some(handle);
                        path = Some(next.clone());
                        if let Ok(mut slot) = LOG_FILE_PATH.lock() {
                            *slot = Some(next);
                        }
                        let _ = reply.send(None);
                    }
                    Err(error) => {
                        LOG_FILE_AVAILABLE.store(false, Ordering::Relaxed);
                        let _ = reply.send(Some(error));
                    }
                }
            }
            LogWriterCommand::Append(payload) => {
                let Some(handle) = file.as_mut() else {
                    continue;
                };
                match handle.write_all(&payload) {
                    Ok(()) => {
                        let total =
                            LOG_FILE_BYTES.fetch_add(payload.len() as u64, Ordering::Relaxed)
                                + payload.len() as u64;
                        if total >= LOG_FILE_CAP.load(Ordering::Relaxed) {
                            if !rotate_log_file(path.as_ref()) {
                                // A rotation that cannot read or rewrite the
                                // file would retry a full-file rewrite on
                                // every later line (the cap stays crossed):
                                // disable persistence like a write failure.
                                file = None;
                                LOG_FILE_AVAILABLE.store(false, Ordering::Relaxed);
                                LOG_FILE_WRITE_ERRORS.fetch_add(1, Ordering::Relaxed);
                                tracing::warn!("log rotation failed; keeping logs in memory only");
                            }
                        }
                    }
                    Err(_) => {
                        // One failure is enough: keep logging in memory,
                        // report the file state through the log query.
                        file = None;
                        LOG_FILE_AVAILABLE.store(false, Ordering::Relaxed);
                        LOG_FILE_WRITE_ERRORS.fetch_add(1, Ordering::Relaxed);
                        tracing::warn!("log file write failed; keeping logs in memory only");
                    }
                }
            }
            LogWriterCommand::Clear => {
                if let Some(path) = path.as_ref() {
                    match std::fs::File::create(path) {
                        Ok(_) => LOG_FILE_BYTES.store(0, Ordering::Relaxed),
                        Err(_) => {
                            // A clear that cannot truncate is a failure the
                            // operator must see: the old lines survive in the
                            // file and would re-seed the ring on restart.
                            LOG_FILE_WRITE_ERRORS.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
            }
            LogWriterCommand::Sync(reply) => {
                let _ = reply.send(());
            }
        }
    }
}

/// Wait until every queued log write has landed, so a test can read the file
/// right after pushing lines.
#[cfg(test)]
pub(crate) fn log_file_sync_for_test() {
    let (reply_sender, reply_receiver) = std::sync::mpsc::channel();
    if log_writer().send(LogWriterCommand::Sync(reply_sender)).is_ok() {
        let _ = reply_receiver.recv();
    }
}

pub(crate) fn init_log_file(path: PathBuf) {
    let seeded = read_log_tail(&path, MAX_LOG_HISTORY_LINES);
    if !seeded.is_empty() {
        seed_log_history(seeded);
    }
    // The writer thread opens the file; wait for its result so availability
    // is reported synchronously, exactly as the inline open used to be.
    let (reply_sender, reply_receiver) = std::sync::mpsc::channel();
    if log_writer()
        .send(LogWriterCommand::Init {
            path: path.clone(),
            reply: reply_sender,
        })
        .is_err()
    {
        LOG_FILE_WRITE_ERRORS.fetch_add(1, Ordering::Relaxed);
        tracing::warn!(
            path = %path.display(),
            "log writer unavailable; keeping logs in memory only"
        );
        return;
    }
    match reply_receiver.recv() {
        Ok(None) => {}
        Ok(Some(error)) => {
            LOG_FILE_WRITE_ERRORS.fetch_add(1, Ordering::Relaxed);
            tracing::warn!(
                %error,
                path = %path.display(),
                "log file unavailable; keeping logs in memory only"
            );
        }
        Err(_) => {
            LOG_FILE_WRITE_ERRORS.fetch_add(1, Ordering::Relaxed);
            tracing::warn!(
                path = %path.display(),
                "log writer died before reporting; keeping logs in memory only"
            );
        }
    }
}

/// The last `limit` lines of a log file, oldest first. A missing or unreadable
/// file is an empty tail.
fn read_log_tail(path: &std::path::Path, limit: usize) -> Vec<String> {
    let Ok(content) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let lines: Vec<&str> = content.lines().collect();
    let start = lines.len().saturating_sub(limit);
    lines[start..].iter().map(|line| (*line).to_owned()).collect()
}

/// Seed the retained history without broadcasting or re-appending: these
/// lines already live in the file.
fn seed_log_history(lines: Vec<String>) {
    let history = LOG_HISTORY.get_or_init(|| Mutex::new(VecDeque::new()));
    let Ok(mut history) = history.lock() else {
        return;
    };
    for line in lines {
        if history.len() == MAX_LOG_HISTORY_LINES {
            history.pop_front();
        }
        history.push_back(line);
    }
}

fn append_log_file(line: &str) {
    if !LOG_FILE_AVAILABLE.load(Ordering::Relaxed) {
        return;
    }
    // Non-blocking queue: the emitting worker never waits on the disk, and a
    // full queue drops the line (the in-memory ring still holds it).
    let _ = log_writer().try_send(LogWriterCommand::Append(format!("{line}\n").into_bytes()));
}

/// Bound the file by its byte tail: keep the last half of the cap, dropping
/// the first partial line. Runs on the writer thread; the append handle keeps
/// writing at the new end of file (O_APPEND). Returns whether the rotation
/// completed — a failure means the byte cap stays crossed, so the caller
/// disables persistence instead of retrying a full-file rewrite per line.
fn rotate_log_file(path: Option<&PathBuf>) -> bool {
    let Some(path) = path else {
        return false;
    };
    let Ok(content) = std::fs::read_to_string(path) else {
        return false;
    };
    let keep = (LOG_FILE_CAP.load(Ordering::Relaxed) / 2) as usize;
    let start = content.len().saturating_sub(keep);
    // Never slice mid-character: a log line carrying non-ASCII text (titles,
    // messages) can put the raw byte offset inside a multi-byte character,
    // and slicing there panics — on the writer thread that would kill file
    // persistence for the process.
    let start = content.floor_char_boundary(start);
    let tail = &content[start..];
    // Drop the first partial line so the file stays line-aligned.
    let tail = match tail.find('\n') {
        Some(index) => &tail[index + 1..],
        None => tail,
    };
    match std::fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(path)
    {
        Ok(mut file) => match file.write_all(tail.as_bytes()) {
            Ok(()) => {
                LOG_FILE_BYTES.store(tail.len() as u64, Ordering::Relaxed);
                true
            }
            Err(_) => false,
        },
        Err(_) => false,
    }
}

/// The persisted log state for the log query: whether the file is live, where
/// it is, and how many writes failed.
pub(crate) fn log_file_state() -> (bool, Option<String>, u64) {
    let enabled = LOG_FILE_AVAILABLE.load(Ordering::Relaxed);
    let path = LOG_FILE_PATH
        .lock()
        .ok()
        .and_then(|slot| slot.as_ref().map(|path| path.display().to_string()));
    (enabled, path, LOG_FILE_WRITE_ERRORS.load(Ordering::Relaxed))
}

#[cfg(test)]
pub(crate) fn set_log_file_cap_for_test(bytes: u64) {
    LOG_FILE_CAP.store(bytes, Ordering::Relaxed);
}

#[cfg(test)]
pub(crate) fn reset_log_file_for_test() {
    LOG_FILE_AVAILABLE.store(false, Ordering::Relaxed);
    LOG_FILE_BYTES.store(0, Ordering::Relaxed);
    LOG_FILE_WRITE_ERRORS.store(0, Ordering::Relaxed);
    LOG_FILE_CAP.store(DEFAULT_LOG_FILE_CAP, Ordering::Relaxed);
    if let Ok(mut slot) = LOG_FILE_PATH.lock() {
        *slot = None;
    }
    // Drain the queue so the next test starts with no pending writes; the
    // writer thread drops its handle on the next Init.
    log_file_sync_for_test();
}

pub(crate) fn clear_log_lines() {
    if let Some(logs) = LOG_BUFFER.get() {
        logs.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }
    if let Some(history) = LOG_HISTORY.get() {
        history
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }
    // The file is the durable copy: a clear forgets the lines everywhere, so
    // a restart does not re-seed what the operator cleared. The writer thread
    // truncates it — queued behind pending appends, so those land first and
    // are forgotten with everything else. A line pushed in the instant between
    // this function clearing the ring and the writer truncating can still
    // survive in the file (it was logged while the operator cleared); the
    // window is the microseconds between the ring push and the queue send.
    let _ = log_writer().try_send(LogWriterCommand::Clear);
    let sequence = LOG_SEQUENCE.fetch_add(1, Ordering::Relaxed) + 1;
    let _ = log_broadcast().send(LogEvent::Cleared(sequence));
}

pub(crate) fn recent_log_history() -> Vec<String> {
    LOG_HISTORY
        .get_or_init(|| Mutex::new(VecDeque::new()))
        .lock()
        .map(|logs| logs.iter().cloned().collect())
        .unwrap_or_default()
}

/// A bounded log query over the retained history. Filtering happens before any
/// cloning, so asking for a few lines never copies the whole buffer.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LogQueryFilter<'a> {
    pub(crate) contains: Option<&'a str>,
    pub(crate) levels: &'a [String],
    pub(crate) limit: usize,
}

/// The retained lines are display-formatted, so a level name matches its
/// bracketed token (`info` → `[INF]`). An unrecognized token falls back to a
/// raw substring match, so an explicitly passed token still filters.
fn log_level_token(level: &str) -> String {
    match level.trim().to_lowercase().as_str() {
        "error" | "err" => "[ERR]".to_owned(),
        "warn" | "warning" | "wrn" => "[WRN]".to_owned(),
        "info" => "[INF]".to_owned(),
        "debug" | "dbg" => "[DBG]".to_owned(),
        "trace" | "trc" => "[TRC]".to_owned(),
        other => other.trim().to_owned(),
    }
}

/// Newest first. Returns the matching lines and how many were scanned.
pub(crate) fn query_log_lines(filter: LogQueryFilter<'_>) -> (Vec<String>, usize) {
    let limit = filter.limit.clamp(1, 200);
    let Some(history) = LOG_HISTORY.get() else {
        return (Vec::new(), 0);
    };
    let Ok(history) = history.lock() else {
        return (Vec::new(), 0);
    };
    let needle = filter.contains.map(|contains| contains.to_lowercase());
    let levels: Vec<String> = filter.levels.iter().map(|level| log_level_token(level)).collect();
    let mut matched = Vec::new();
    let mut scanned = 0usize;
    for line in history.iter().rev() {
        scanned += 1;
        if let Some(needle) = needle.as_deref() {
            if !line.to_lowercase().contains(needle) {
                continue;
            }
        }
        if !levels.is_empty() && !levels.iter().any(|level| line.contains(level.as_str())) {
            continue;
        }
        matched.push(line.clone());
        if matched.len() == limit {
            break;
        }
    }
    (matched, scanned)
}

fn recent_log_snapshot() -> (u64, Vec<String>) {
    let logs = LOG_BUFFER
        .get_or_init(|| Mutex::new(VecDeque::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    (
        LOG_SEQUENCE.load(Ordering::Relaxed),
        logs.iter().cloned().collect(),
    )
}

type LogFilterHandle = reload::Handle<EnvFilter, tracing_subscriber::Registry>;
static LOG_FILTER: OnceLock<LogFilterHandle> = OnceLock::new();
const LOG_LEVEL_TRACE: u8 = 0;
const LOG_LEVEL_DEBUG: u8 = 1;
const LOG_LEVEL_INFO: u8 = 2;
const LOG_LEVEL_WARN: u8 = 3;
const LOG_LEVEL_ERROR: u8 = 4;
static LOG_LEVEL_RANK: AtomicU8 = AtomicU8::new(LOG_LEVEL_INFO);

fn log_level_name(rank: u8) -> &'static str {
    match rank {
        LOG_LEVEL_TRACE => "trace",
        LOG_LEVEL_DEBUG => "debug",
        LOG_LEVEL_WARN => "warn",
        LOG_LEVEL_ERROR => "error",
        _ => "info",
    }
}

pub(crate) fn current_log_level() -> &'static str {
    log_level_name(LOG_LEVEL_RANK.load(Ordering::Relaxed))
}

fn log_filter_directives(level: &str) -> &'static str {
    match level {
        "trace" => "harbinger=trace,warn",
        "debug" => "harbinger=debug,warn",
        "warn" => "warn",
        "error" => "error",
        _ => "info",
    }
}

pub(crate) fn set_log_level(level: &str) -> Result<(), String> {
    let normalized = level.trim().to_ascii_lowercase();
    let rank = match normalized.as_str() {
        "trace" => LOG_LEVEL_TRACE,
        "debug" => LOG_LEVEL_DEBUG,
        "info" | "" => LOG_LEVEL_INFO,
        "warn" => LOG_LEVEL_WARN,
        "error" => LOG_LEVEL_ERROR,
        _ => return Err("Unknown log level".to_owned()),
    };
    LOG_LEVEL_RANK.store(rank, Ordering::Relaxed);
    let Some(handle) = LOG_FILTER.get() else {
        return Ok(());
    };
    handle
        .modify(|filter| *filter = EnvFilter::new(log_filter_directives(log_level_name(rank))))
        .map_err(|error| error.to_string())
}

/// Panics normally bypass the log pipeline, so a worker can die with only a
/// stderr trace that never reaches the log viewer. Route every panic through
/// the same logfmt event stream before the default hook prints it.
fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(String::as_str))
            .unwrap_or("non-string panic payload");
        let location = info
            .location()
            .map(|location| {
                format!(
                    "{}:{}:{}",
                    location.file(),
                    location.line(),
                    location.column()
                )
            })
            .unwrap_or_else(|| "unknown".to_owned());
        let thread = std::thread::current();
        let thread_name = thread.name().unwrap_or("unnamed");
        let backtrace = std::env::var("RUST_BACKTRACE")
            .ok()
            .filter(|value| value != "0")
            .map(|_| std::backtrace::Backtrace::force_capture().to_string());
        match backtrace {
            Some(backtrace) => tracing::error!(
                panic = true,
                thread = %thread_name,
                location = %location,
                panic_message = %message,
                backtrace = %backtrace,
                "panic captured"
            ),
            None => tracing::error!(
                panic = true,
                thread = %thread_name,
                location = %location,
                panic_message = %message,
                "panic captured"
            ),
        }
        default_hook(info);
    }));
}

pub(super) async fn run() -> Result<(), Box<dyn std::error::Error>> {
    let (filter, handle) = reload::Layer::new(
        EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| EnvFilter::new(log_filter_directives("info"))),
    );
    // The in-memory buffer always records at the widest useful level —
    // every level of our own logs, with third-party crates still capped at
    // warn so dependency trace noise cannot flood the live window —
    // independent of the selected level. The web log view filters at display
    // time, so lowering the selected level later still shows the lines that
    // were already recorded.
    let buffer_filter = EnvFilter::new(log_filter_directives("trace"));
    tracing_subscriber::registry()
        .with(
            // stdout: the raw `ts=`/`level=` wire format for the terminal
            // pipeline (`hl`) and output.log — deliberately not the display
            // form, which belongs to the web log surfaces. The selected log
            // level (and dependency noise suppression) is a per-layer filter
            // on this wire layer only.
            tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_writer(io::stdout)
                .event_format(RawLogfmtFormat {
                    timer: LocalSecondTimer,
                })
                .with_filter(filter),
        )
        .with(
            // In-memory buffer for the web log view, its live socket, and
            // the download: the human-readable display form.
            tracing_subscriber::fmt::layer()
                .with_ansi(false)
                .with_writer(LogBufferMakeWriter)
                .event_format(LogfmtFormat {
                    timer: LocalSecondTimer,
                })
                .with_filter(buffer_filter),
        )
        .init();
    let _ = LOG_FILTER.set(handle);
    install_panic_hook();
    // The Windows upgrade path starts the replacement while this process still
    // owns the listeners. Wait for the old process to exit before binding.
    #[cfg(not(unix))]
    if std::env::var_os("HARBINGER_RESTARTING").is_some() {
        std::env::remove_var("HARBINGER_RESTARTING");
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    if let Ok(build_date) = std::env::var("IMAGE_BUILD_DATE") {
        if build_date != "unknown" {
            info!(image_build_date = %build_date, "image build date");
        }
    }
    let args = Args::parse();
    if run_server(args).await? == RunOutcome::Reload {
        restart_process()?;
    }
    Ok(())
}

#[derive(PartialEq)]
enum RunOutcome {
    Reload,
    Shutdown,
}

fn config_path_in_dir(config_dir: &std::path::Path) -> Result<PathBuf, std::io::Error> {
    Ok(config_dir.join("config.toml"))
}

async fn run_server(args: Args) -> Result<RunOutcome, Box<dyn std::error::Error>> {
    let startup_started = Instant::now();
    let config_arg = args.config.unwrap_or_else(|| PathBuf::from("config"));
    let config_path = if config_arg
        .extension()
        .is_some_and(|extension| extension == "toml")
    {
        if config_arg.is_absolute() {
            config_arg
        } else {
            std::env::current_dir()?.join(config_arg)
        }
    } else {
        let config_dir = if config_arg.is_absolute() {
            config_arg
        } else {
            std::env::current_dir()?.join(config_arg)
        };
        config_path_in_dir(&config_dir)?
    };
    // Persist log lines beside the config from the first line onward, and
    // seed the ring from the previous process's tail so a crash survives its
    // own restart in the log query.
    init_log_file(log_file_path_for(&config_path));
    let mut config = load_config(&config_path)?;
    if let Some(bind) = args.bind {
        config.bind = bind.to_string();
    }
    // Which compatibility listeners bind, and where, is config: `bind`
    // (host and port) for the Plex API, the `*_enabled` toggles and
    // `*_port` fields for the rest. `--no-api` turns all three listeners
    // off and `--port` overrides the web UI port, both for one run only;
    // the flags win over the config and are never written back to it.
    let web_port = args.port.unwrap_or(config.web_port);
    let abs_port = config.audiobookshelf_port;
    let immich_port = config.immich_port;
    let no_api = args.no_api;
    let plex_disabled = no_api || !config.plex_enabled;
    let abs_disabled = no_api || !config.audiobookshelf_enabled;
    let immich_disabled = no_api || !config.immich_enabled;
    let (db, machine_identifier) = open_database(&config_path)?;
    apply_stored_settings(&db, &mut config);
    if let Some(level) = explicit_setting_from_db(&db, "log_level") {
        let _ = set_log_level(&level);
    }
    save_config(&config_path, &config)?;
    let server_name = db
        .query_row(
            "SELECT server_name FROM server_identity WHERE id = 1",
            [],
            |row| row.get::<_, String>(0),
        )
        .unwrap_or_else(|_| "harbinger".to_owned());
    sync_config_libraries(&db, &config)?;
    let root = config
        .libraries
        .iter()
        .flat_map(|library| library.folders.iter())
        .find_map(|path| std::fs::canonicalize(path).ok())
        .unwrap_or_else(|| {
            config_path
                .parent()
                .unwrap_or(std::path::Path::new("."))
                .to_path_buf()
        });
    let media = load_cached_media(&db, &config)?;
    info!(
        items = media.len(),
        elapsed_ms = startup_started.elapsed().as_millis(),
        "loaded cached media inventory"
    );

    let gdm_machine_identifier = machine_identifier.clone();
    let cert_dir = config_path
        .parent()
        .unwrap_or(std::path::Path::new("config"))
        .join("certs");
    let plex_tls = PlexTls::load(cert_dir).map_err(std::io::Error::other)?;
    let (plex_notifications, _) = tokio::sync::broadcast::channel(64);
    let web_port_cell = Arc::new(AtomicU16::new(web_port));
    let state = AppState {
        config: Arc::new(Mutex::new(config.clone())),
        config_path: Arc::new(config_path),
        db: Arc::new(Mutex::new(db)),
        server_name: Arc::new(RwLock::new(server_name.clone())),
        machine_identifier: Arc::from(machine_identifier),
        root: Arc::new(root),
        media: Arc::new(RwLock::new(Arc::new(media))),
        inventory_scan_lock: Arc::new(tokio::sync::Mutex::new(())),
        scan_locks: Arc::new(Default::default()),
        plex_notifications,
        media_info: Arc::new(Mutex::new(HashMap::new())),
        media_info_pending: Arc::new(Mutex::new(HashSet::new())),
        media_info_inspection_lock: Arc::new(tokio::sync::Mutex::new(())),
        plex_stream_selections: Arc::new(Mutex::new(HashMap::new())),
        plex_play_queues: Arc::new(Mutex::new(HashMap::new())),
        next_plex_play_queue_id: Arc::new(AtomicU64::new(1)),
        plex_playback_states: Arc::new(Mutex::new(HashMap::new())),
        plex_remux_sessions: Arc::new(Mutex::new(HashMap::new())),
        plex_scrobbled_sessions: Arc::new(Mutex::new(HashSet::new())),
        plex_webhook_delivery_lock: Arc::new(tokio::sync::Mutex::new(())),
        metrics: metrics::Metrics::new(),
        updates: update::UpdateManager::new(),
        web_port: web_port_cell.clone(),

        plex_tls,
    };
    // Sweep a half-written download from an upgrade that was interrupted
    // before `exec`, then start the release checker. The check is a suggestion
    // only; nothing downloads until an operator approves it.
    update::cleanup_stale_staging();
    let update_state = state.clone();
    let update_check_task = tokio::spawn(update::run_checker(update_state));
    let scan_state = state.clone();
    let inventory_scan_task = tokio::spawn(library_scan_scheduler(scan_state));
    // Prewarm the book and audiobook catalogs in the background so the first
    // click into a book or audiobook never blocks on a cold full-library
    // scan (@rules.harbinger.interactive_priority).
    let catalog_prewarm_state = state.clone();
    let catalog_prewarm_task = tokio::spawn(async move {
        tokio::time::sleep(AUTOMATIC_SCAN_STARTUP_GRACE).await;
        let books_state = catalog_prewarm_state.clone();
        tokio::spawn(async move {
            let _ = crate::books::catalog::Catalog::load_async(&books_state).await;
            // Retire the legacy bookmark table into sidecar records once the
            // catalog is warm (@rules.bookorbit.ebook_bookmarks).
            crate::books::progress::migrate_legacy_bookmarks(&books_state).await;
        });
        let audiobooks_state = catalog_prewarm_state;
        tokio::spawn(async move {
            let _ = crate::audiobookshelf::catalog::Catalog::load_async(&audiobooks_state).await;
        });
    });
    // Build Plex/web section snapshots off the request path. Each section has
    // its own coalesced build, so a large library never blocks another one.
    let section_prewarm_state = state.clone();
    let section_prewarm_task = tokio::spawn(async move {
        let sections = section_prewarm_state
            .config
            .lock()
            .ok()
            .map(|config| {
                config
                    .libraries
                    .iter()
                    .enumerate()
                    .filter(|(_, library)| matches!(library.kind.as_str(), "movie" | "tv"))
                    .map(|(index, _)| index + 1)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        for section in sections {
            crate::plex::api::refresh_section_metadata(&section_prewarm_state, section);
        }
    });
    let metrics_task = tokio::spawn(metrics::run_sampler(state.metrics.clone()));
    // Background watchdog: logs any request still in flight past the stall
    // threshold so a wedged request is captured in the act with full context.
    let stall_watchdog_state = state.clone();
    let stall_watchdog_task = tokio::spawn(run_stall_watchdog(stall_watchdog_state));
    let remux_cleanup_state = state.clone();
    let remux_cleanup_task = tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(300)).await;
            prune_plex_remux_sessions(&remux_cleanup_state);
        }
    });
    let server_tls = state.plex_tls.clone();
    let publication_state = state.clone();
    let startup_server_name = server_name.clone();
    let publication_task = (!plex_disabled).then(|| tokio::spawn(async move {
        let saved_registration = publication_state
            .db
            .lock()
            .ok()
            .and_then(|connection| plex_startup_registration(&connection));
        if let Some((server_token, was_claimed)) = saved_registration {
            if !was_claimed {
                info!("retrying Plex server registration with the saved server token");
            }
            let client = crate::http::client();
            if let Err(error) = publication_state
                .plex_tls
                .ensure_certificate(
                    &client,
                    &publication_state.machine_identifier,
                    &startup_server_name,
                    &server_token,
                )
                .await
            {
                warn!(error = %error, "could not ensure Plex TLS certificate at startup");
            }
            match publish_plex_connections(
                &client,
                &publication_state,
                &startup_server_name,
                &server_token,
            )
            .await
            {
                Ok(()) => {
                    if let Ok(connection) = publication_state.db.lock() {
                        if let Err(error) = set_plex_registration_state(&connection, true, None) {
                            warn!(%error, "could not save successful Plex registration state");
                        }
                    }
                    run_plex_presence(&client, &publication_state, &server_token).await;
                }
                Err(error) => {
                    if let Ok(connection) = publication_state.db.lock() {
                        if let Err(save_error) =
                            set_plex_registration_state(&connection, false, Some(&error))
                        {
                            warn!(%save_error, "could not save failed Plex registration state");
                        }
                    }
                    warn!(error = %error, "could not refresh Plex connection URLs at startup");
                }
            }
        }
    }));
    let has_audiobooks = state.config.lock().is_ok_and(|config| {
        config
            .libraries
            .iter()
            .any(|library| is_audiobook_library(&library.kind))
    });
    if has_audiobooks {
        let warm_state = state.clone();
        tokio::task::spawn_blocking(move || {
            let _ = crate::audiobookshelf::catalog::Catalog::load(&warm_state);
        });
    }
    let has_books = state.config.lock().is_ok_and(|config| {
        config
            .libraries
            .iter()
            .any(|library| is_book_library(&library.kind))
    });
    if has_books {
        let warm_state = state.clone();
        tokio::spawn(async move {
            let _ = crate::books::catalog::Catalog::load_async(&warm_state).await;
        });
    }
    let plex_app = build_plex_listener_app(state.clone());
    let web_app = build_web_listener_app(state.clone());
    let abs_app = crate::audiobookshelf::router(state.clone());
    let immich_app = crate::immich::router(state.clone());
    let bind_address = config.bind.parse::<SocketAddr>()?;
    // A compatibility listener turned off by `--no-api` or its config
    // toggle leaves none of its ports occupied.
    let plex_listener = if plex_disabled {
        None
    } else {
        match tokio::net::TcpListener::bind(bind_address).await {
            Ok(listener) => Some(listener),
            Err(error) => {
                return Err(listener::bind_error("Plex API listener", bind_address, &error));
            }
        }
    };
    let plex_address = match &plex_listener {
        Some(listener) => Some(listener.local_addr()?),
        None => None,
    };
    let bind_ip = plex_address.map_or(bind_address.ip(), |address| address.ip());
    let web_address = SocketAddr::new(bind_ip, web_port);
    let web_listener = match tokio::net::TcpListener::bind(web_address).await {
        Ok(listener) => listener,
        Err(error) => {
            return Err(listener::bind_error("web UI listener", web_address, &error));
        }
    };
    let web_address = web_listener.local_addr()?;
    // An ephemeral web port only resolves to its real value here; hand it
    // to the surfaces that name the web UI.
    web_port_cell.store(web_address.port(), Ordering::Relaxed);
    let abs_address = SocketAddr::new(bind_ip, abs_port);
    let abs_listener = if abs_disabled {
        None
    } else {
        match tokio::net::TcpListener::bind(abs_address).await {
            Ok(listener) => Some(listener),
            Err(error) => {
                warn!(%error, address = %abs_address, "could not bind Audiobookshelf compatibility listener");
                None
            }
        }
    };
    let immich_address = SocketAddr::new(bind_ip, immich_port);
    let immich_listener = if immich_disabled {
        None
    } else {
        match tokio::net::TcpListener::bind(immich_address).await {
            Ok(listener) => Some(listener),
            Err(error) => {
                warn!(%error, address = %immich_address, "could not bind Immich compatibility listener");
                None
            }
        }
    };
    info!(
        elapsed_ms = startup_started.elapsed().as_millis(),
        "startup listeners are ready"
    );
    let gdm_task = plex_address.map(|address| {
        tokio::spawn(run_gdm_responder(
            gdm_machine_identifier,
            address.port(),
            state.server_name.clone(),
        ))
    });
    let host = if web_address.ip().is_unspecified() {
        "127.0.0.1".to_owned()
    } else {
        format!("{}", web_address.ip())
    };
    let mut banner = startup_core_banner(&host, plex_address, web_address);
    if abs_disabled {
        banner.push_str("Harbinger Audiobookshelf API is disabled\n");
    } else {
        // Name the port the listener actually bound, not the requested one.
        let port = abs_listener
            .as_ref()
            .and_then(|listener| listener.local_addr().ok())
            .map_or(abs_address.port(), |address| address.port());
        banner.push_str(&format!(
            "Harbinger Audiobookshelf API: http://{host}:{port}/\n"
        ));
    }
    if immich_disabled {
        banner.push_str("Harbinger Immich API is disabled\n");
    } else {
        let port = immich_listener
            .as_ref()
            .and_then(|listener| listener.local_addr().ok())
            .map_or(immich_address.port(), |address| address.port());
        banner.push_str(&format!(
            "Harbinger Immich API: http://{host}:{port}/\n"
        ));
    }
    print!("\n");
    print_startup_banner();
    println!("{banner}");
    #[cfg(unix)]
    let mut hangup = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::hangup())?;
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel();
    let (web_shutdown_tx, web_shutdown_rx) = tokio::sync::oneshot::channel();
    let (abs_shutdown_tx, abs_shutdown_rx) = tokio::sync::oneshot::channel();
    let (immich_shutdown_tx, immich_shutdown_rx) = tokio::sync::oneshot::channel();
    let plex_server = async move {
        match plex_listener {
            Some(listener) => {
                server_tls
                    .serve_until(listener, plex_app, async move {
                        let _ = shutdown_rx.await;
                    })
                    .await
            }
            None => {
                let _ = shutdown_rx.await;
                Ok(())
            }
        }
    };
    let web_server = async move {
        axum::serve(
            web_listener,
            web_app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(async move {
            let _ = web_shutdown_rx.await;
        })
        .await
    };
    let abs_server = async move {
        match abs_listener {
            Some(listener) => {
                axum::serve(
                    listener,
                    abs_app.into_make_service_with_connect_info::<SocketAddr>(),
                )
                .with_graceful_shutdown(async move {
                    let _ = abs_shutdown_rx.await;
                })
                .await
            }
            // A disabled surface must not look like a finished server: it
            // waits for shutdown so `select!` keeps serving the web UI.
            None => {
                let _ = abs_shutdown_rx.await;
                Ok(())
            }
        }
    };
    let immich_server = async move {
        match immich_listener {
            Some(listener) => {
                axum::serve(
                    listener,
                    immich_app.into_make_service_with_connect_info::<SocketAddr>(),
                )
                .with_graceful_shutdown(async move {
                    let _ = immich_shutdown_rx.await;
                })
                .await
            }
            None => {
                let _ = immich_shutdown_rx.await;
                Ok(())
            }
        }
    };
    tokio::pin!(plex_server);
    tokio::pin!(web_server);
    tokio::pin!(abs_server);
    tokio::pin!(immich_server);
    // `select!` drops the loser futures without completing them, but the
    // winner is finished. Remember which one so the drain below never polls a
    // completed future (`async fn resumed after completion`).
    let mut plex_finished = false;
    let mut web_finished = false;
    let mut abs_finished = false;
    let mut immich_finished = false;
    #[cfg(unix)]
    let outcome = tokio::select! {
        result = &mut plex_server => {
            result?;
            plex_finished = true;
            RunOutcome::Shutdown
        }
        result = &mut web_server => {
            result?;
            web_finished = true;
            RunOutcome::Shutdown
        }
        result = &mut abs_server => {
            result?;
            abs_finished = true;
            RunOutcome::Shutdown
        }
        result = &mut immich_server => {
            result?;
            immich_finished = true;
            RunOutcome::Shutdown
        }
        _ = hangup.recv() => {
            info!("SIGHUP received; gracefully reloading Harbinger");
            RunOutcome::Reload
        }
        _ = tokio::signal::ctrl_c() => {
            info!("shutdown signal received");
            RunOutcome::Shutdown
        }
    };
    #[cfg(not(unix))]
    let outcome = tokio::select! {
        result = &mut plex_server => {
            result?;
            plex_finished = true;
            RunOutcome::Shutdown
        }
        result = &mut web_server => {
            result?;
            web_finished = true;
            RunOutcome::Shutdown
        }
        result = &mut abs_server => {
            result?;
            abs_finished = true;
            RunOutcome::Shutdown
        }
        result = &mut immich_server => {
            result?;
            immich_finished = true;
            RunOutcome::Shutdown
        }
        _ = tokio::signal::ctrl_c() => {
            info!("shutdown signal received");
            RunOutcome::Shutdown
        }
    };
    let _ = shutdown_tx.send(());
    let _ = web_shutdown_tx.send(());
    let _ = abs_shutdown_tx.send(());
    let _ = immich_shutdown_tx.send(());
    let (plex_result, web_result, abs_result, immich_result) = tokio::join!(
        drain_server(plex_finished, &mut plex_server),
        drain_server(web_finished, &mut web_server),
        drain_server(abs_finished, &mut abs_server),
        drain_server(immich_finished, &mut immich_server),
    );
    if plex_result.is_err() || web_result.is_err() || abs_result.is_err() || immich_result.is_err()
    {
        warn!("timed out waiting for active connections to close during shutdown");
    }
    if let Some(task) = gdm_task {
        task.abort();
    }
    if let Some(task) = publication_task {
        task.abort();
    }
    inventory_scan_task.abort();
    catalog_prewarm_task.abort();
    section_prewarm_task.abort();
    metrics_task.abort();
    stall_watchdog_task.abort();
    remux_cleanup_task.abort();
    update_check_task.abort();
    Ok(outcome)
}

/// Wait up to five seconds for a listener to finish its graceful shutdown.
/// A future that `select!` already completed is not polled again; resuming a
/// completed `async fn` panics.
async fn drain_server<S>(finished: bool, server: S) -> std::io::Result<()>
where
    S: std::future::Future<Output = std::io::Result<()>>,
{
    if finished {
        return Ok(());
    }
    match tokio::time::timeout(Duration::from_secs(5), server).await {
        Ok(result) => result,
        Err(_) => Err(std::io::Error::from(std::io::ErrorKind::TimedOut)),
    }
}

/// Replace the running process with the executable at the current path.
///
/// Unix uses `execve`: the PID, environment, and controlling terminal are
/// preserved, and there is no supervisor or child process. Windows cannot
/// replace a running image, so the updated binary is started as a child and
/// this process exits; the child waits briefly (`HARBINGER_RESTARTING`) for
/// the old process to release the listener sockets before it binds.
#[cfg(unix)]
pub(crate) fn restart_process() -> Result<(), Box<dyn std::error::Error>> {
    use std::os::unix::process::CommandExt;

    let executable = std::env::current_exe()?;
    let error = Command::new(executable)
        .args(std::env::args_os().skip(1))
        .exec();
    Err(error.into())
}

#[cfg(not(unix))]
pub(crate) fn restart_process() -> Result<(), Box<dyn std::error::Error>> {
    let executable = std::env::current_exe()?;
    Command::new(executable)
        .args(std::env::args_os().skip(1))
        .env("HARBINGER_RESTARTING", "1")
        .spawn()?;
    std::process::exit(0);
}

#[cfg(test)]
fn build_app(state: AppState) -> Router {
    build_base_app(state).layer(middleware::from_fn(
        |request: Request<Body>, next: Next| async move {
            log_http_exchange("plex", request, next).await
        },
    ))
}

/// Build the shared Plex/web router without the request-log layer so listener
/// variants can put their own surface gate *inside* request logging. That way
/// a request sent to the wrong port is still logged before it is rejected.
fn build_base_app(state: AppState) -> Router {
    Router::new()
        .merge(api::web_routes())
        .merge(crate::plex::api::plex_routes())
        .fallback(log_not_found)
        .layer(middleware::from_fn(plex_cors))
        .layer(middleware::from_fn_with_state(state.clone(), web_auth_gate))
        .with_state(state)
}

pub(crate) fn next_http_request_id() -> u64 {
    HTTP_REQUEST_SEQUENCE.fetch_add(1, Ordering::Relaxed) + 1
}

async fn log_http_exchange(tag: &'static str, request: Request<Body>, next: Next) -> Response {
    if request.uri().path() == "/settings/logs/socket" {
        return next.run(request).await;
    }
    let request_id = next_http_request_id();
    // The Plex listener inserts the bare SocketAddr; the axum listeners use
    // into_make_service_with_connect_info, which inserts ConnectInfo<SocketAddr>.
    let remote_ip = request
        .extensions()
        .get::<axum::extract::connect_info::ConnectInfo<SocketAddr>>()
        .map(|info| info.0.ip().to_string())
        .or_else(|| {
            request
                .extensions()
                .get::<SocketAddr>()
                .map(|addr| addr.ip().to_string())
        })
        .unwrap_or_else(|| "unknown".to_owned());
    let method = request.method().clone();
    let path = request.uri().path().to_owned();
    let tag = http_request_tag(tag, &path);
    let query = sanitized_query(request.uri());
    let accept = request.headers().get(header::ACCEPT).cloned();
    let user_agent = request
        .headers()
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let referer = request
        .headers()
        .get(header::REFERER)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let plex_product = request
        .headers()
        .get("X-Plex-Product")
        .and_then(|value| value.to_str().ok())
        .or_else(|| plex_query_value(request.uri(), "X-Plex-Product"))
        .map(str::to_owned);
    let client_profile = request
        .headers()
        .get("X-Plex-Client-Profile-Name")
        .and_then(|value| value.to_str().ok())
        .or_else(|| plex_query_value(request.uri(), "X-Plex-Client-Profile-Name"))
        .map(str::to_owned);
    let client_platform = request
        .headers()
        .get("X-Plex-Platform")
        .and_then(|value| value.to_str().ok())
        .or_else(|| plex_query_value(request.uri(), "X-Plex-Platform"))
        .map(str::to_owned);
    let token_present = plex_request_token(request.headers(), request.uri()).is_some();
    let noisy = is_noisy_http_path(&path);
    if noisy {
        debug!(
            tag,
            event = "http_request",
            id = request_id,
            remote_ip = %remote_ip,
            method = %method,
            path = %path,
            query = ?query,
            accept = ?accept,
            user_agent = ?user_agent,
            referer = ?referer,
            plex_product = ?plex_product,
            client_profile = ?client_profile,
            client_platform = ?client_platform,
            token_present
        );
    } else {
        info!(
            tag,
            event = "http_request",
            id = request_id,
            remote_ip = %remote_ip,
            method = %method,
            path = %path,
            query = ?query,
            accept = ?accept,
            user_agent = ?user_agent,
            referer = ?referer,
            plex_product = ?plex_product,
            client_profile = ?client_profile,
            client_platform = ?client_platform,
            token_present
        );
    }
    // The in-flight map makes a hung request visible while it is hung: a
    // request that never answers records no trace, so without this a stall
    // behind a lock looks like silence.
    crate::mcp::traces::start(
        request_id,
        tag,
        method.as_str(),
        path.as_str(),
        query.as_deref(),
        &remote_ip,
        user_agent.as_deref(),
    );
    let started = Instant::now();
    let response = next.run(request).await;
    crate::mcp::traces::finish(request_id);
    if response
        .extensions()
        .get::<SuppressHttpResponseLog>()
        .is_none()
    {
        let latency_ms = started.elapsed().as_millis();
        crate::mcp::traces::record(crate::mcp::traces::HttpTrace {
            id: request_id,
            at: crate::clock::now_seconds(),
            surface: tag,
            method: method.to_string(),
            path: path.clone(),
            query: query.clone(),
            status: response.status().as_u16(),
            duration_ms: latency_ms,
            client: client_profile
                .clone()
                .or_else(|| plex_product.clone())
                .or_else(|| user_agent.clone())
                .unwrap_or_else(|| "unknown".to_owned()),
            token_present,
        });
        // A slow request stands out at warn level so it is easy to spot in
        // the log without grepping for large latency numbers. The line
        // carries method+path so it identifies the request on its own —
        // reading "what was slow" must not require a second grep for the
        // paired http_request line.
        if latency_ms > 2_000 {
            warn!(
                tag,
                event = "http_response",
                id = request_id,
                method = %method,
                path = %path,
                status = response.status().as_u16(),
                latency_ms,
            );
        } else if noisy {
            debug!(
                tag,
                event = "http_response",
                id = request_id,
                method = %method,
                path = %path,
                status = response.status().as_u16(),
                latency_ms,
            );
        } else {
            info!(
                tag,
                event = "http_response",
                id = request_id,
                method = %method,
                path = %path,
                status = response.status().as_u16(),
                latency_ms,
            );
        }
    }
    response
}

/// High-volume playback/artwork endpoints that are rarely useful at the
/// default log level; they are still recorded when debug logging is enabled.
/// HLS segment requests repeat every few seconds during playback, so logging
/// them at info spams the log for a whole movie.
pub(crate) fn is_noisy_http_path(path: &str) -> bool {
    path == "/favicon.ico"
        || path == "/web/artwork"
        || path.starts_with("/web/artwork/")
        || path.starts_with("/web/episode-artwork/")
        || path.starts_with("/api/artwork/")
        || path == "/web/hls"
}

/// A request still in flight after this long is anomalous: every served
/// request answers in well under a second, so one still in flight here is
/// wedged. The cold-start grid hang that motivated this hook ran 800+ seconds
/// with the server otherwise idle and no response ever recorded. A background
/// watchdog logs the first time each such request is seen, with its full
/// context and what else the server is doing, so a stall is captured in the
/// act instead of leaving no trace (@rules.harbinger.interactive_priority:
/// this is the evidence trail for a request that was never allowed to wait on
/// a scan, and for the orphan that still escaped it).
const STALL_THRESHOLD: Duration = Duration::from_secs(15);
const STALL_CHECK_INTERVAL: Duration = Duration::from_secs(5);
/// Safety valve: each wedged request is reported once, so this only grows on
/// a genuine stall. Cleared past the cap rather than bounding memory forever.
const STALL_REPORTED_CAP: usize = 1000;

async fn run_stall_watchdog(state: AppState) {
    let mut reported = std::collections::HashSet::new();
    loop {
        tokio::time::sleep(STALL_CHECK_INTERVAL).await;
        let in_flight = crate::mcp::traces::in_flight();
        let stalled = crate::mcp::traces::stalled(STALL_THRESHOLD.as_millis());
        for trace in &stalled {
            if !reported.insert(trace.id) {
                continue;
            }
            let snapshot = state.metrics.snapshot();
            warn!(
                tag = "stall",
                event = "request_stalled",
                id = trace.id,
                surface = %trace.surface,
                method = %trace.method,
                path = %trace.path,
                elapsed_ms = u64::try_from(trace.elapsed_ms).unwrap_or(u64::MAX),
                query = ?trace.query,
                remote_ip = %trace.remote_ip,
                user_agent = ?trace.user_agent,
                in_flight = %serde_json::to_string(&in_flight).unwrap_or_default(),
                scans = %serde_json::to_string(&snapshot.scans).unwrap_or_default(),
                activities = %serde_json::to_string(&snapshot.activities).unwrap_or_default(),
            );
        }
        if reported.len() > STALL_REPORTED_CAP {
            reported.clear();
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum ListenerSurface {
    Web,
    Plex,
}

fn build_web_listener_app(state: AppState) -> Router {
    build_base_app(state.clone())
        .merge(crate::mcp::router(state.clone()))
        .merge(crate::opds::router(state))
        .layer(middleware::from_fn(
            |mut request: Request<Body>, next: Next| async move {
                if !is_web_surface_path(request.uri().path()) {
                    return StatusCode::NOT_FOUND.into_response();
                }
                request.extensions_mut().insert(ListenerSurface::Web);
                next.run(request).await
            },
        ))
        .layer(middleware::from_fn(
            |request: Request<Body>, next: Next| async move {
                log_http_exchange("hb", request, next).await
            },
        ))
}

pub(crate) fn sanitized_query(uri: &Uri) -> Option<String> {
    let query = uri.query()?;
    let mut parts = Vec::new();
    for (key, value) in form_urlencoded::parse(query.as_bytes()) {
        let key = key.into_owned();
        let sensitive = matches!(
            key.to_ascii_lowercase().as_str(),
            "token"
                | "x-plex-token"
                | "password"
                | "auth"
                | "access_token"
                | "refresh_token"
                | "pin"
                | "code"
        );
        parts.push(if sensitive {
            format!("{key}=[redacted]")
        } else {
            format!("{key}={value}")
        });
    }
    Some(parts.join("&"))
}

fn build_plex_listener_app(state: AppState) -> Router {
    build_base_app(state)
        .layer(middleware::from_fn(
            |mut request: Request<Body>, next: Next| async move {
                if is_web_surface_path(request.uri().path())
                    && request.uri().path() != "/"
                    && request.uri().path() != "/web/index.html"
                    && request.uri().path() != "/web/"
                {
                    return StatusCode::NOT_FOUND.into_response();
                }
                request.extensions_mut().insert(ListenerSurface::Plex);
                next.run(request).await
            },
        ))
        .layer(middleware::from_fn(
            |request: Request<Body>, next: Next| async move {
                log_http_exchange("plex", request, next).await
            },
        ))
}

fn is_web_surface_path(path: &str) -> bool {
    path == "/"
        || path == "/favicon.ico"
        || path == "/auth"
        || path.starts_with("/auth/")
        || path == "/web"
        || path.starts_with("/web/")
        || path == "/settings"
        || path.starts_with("/settings/")
        || path == "/api"
        || path.starts_with("/api/")
        // The MCP endpoint lives on Harbinger's own surface, never on a
        // compatibility listener (`@rules.protocol_isolation`).
        || path == "/mcp"
        || path.starts_with("/mcp/")
        // The OPDS catalog is Harbinger's own distribution surface too: it
        // serves ebook and audiobook feeds to OPDS reader apps, and never a
        // compatibility listener.
        || path == "/opds"
        || path.starts_with("/opds/")
}

async fn run_gdm_responder(
    machine_identifier: String,
    port: u16,
    configured_name: Arc<RwLock<String>>,
) {
    let multicast = std::net::Ipv4Addr::new(239, 0, 0, 250);
    for gdm_port in [32410, 32412, 32413, 32414] {
        let socket = match std::net::UdpSocket::bind((std::net::Ipv4Addr::UNSPECIFIED, gdm_port)) {
            Ok(socket) => socket,
            Err(error) => {
                warn!(%error, gdm_port, "Plex GDM discovery port unavailable");
                continue;
            }
        };
        if let Err(error) = socket.join_multicast_v4(&multicast, &std::net::Ipv4Addr::UNSPECIFIED) {
            warn!(%error, gdm_port, "could not join Plex GDM multicast group");
        }
        if let Err(error) = socket.set_nonblocking(true) {
            warn!(%error, gdm_port, "could not configure Plex GDM socket");
            continue;
        }
        let Ok(socket) = tokio::net::UdpSocket::from_std(socket) else {
            warn!(gdm_port, "could not hand Plex GDM socket to Tokio");
            continue;
        };
        let configured_name = configured_name.clone();
        let machine_identifier = machine_identifier.clone();
        tokio::spawn(async move {
            let mut buffer = [0u8; 2048];
            loop {
                let Ok((size, peer)) = socket.recv_from(&mut buffer).await else {
                    return;
                };
                if buffer[..size].starts_with(b"M-SEARCH * HTTP/1.") {
                    let name = configured_name
                        .read()
                        .map(|name| name.clone())
                        .unwrap_or_else(|_| "harbinger".to_owned());
                    let response = gdm_message("HTTP/1.0 200 OK", &machine_identifier, port, &name);
                    let _ = socket.send_to(response.as_bytes(), peer).await;
                }
            }
        });
    }

    let name = configured_name
        .read()
        .map(|name| name.clone())
        .unwrap_or_else(|_| "harbinger".to_owned());
    let announcement = gdm_message("HELLO", &machine_identifier, port, &name);
    let announcement_socket = std::net::UdpSocket::bind((std::net::Ipv4Addr::UNSPECIFIED, 0));
    if let Ok(announcement_socket) = announcement_socket {
        let _ = announcement_socket.send_to(announcement.as_bytes(), (multicast, 32413));
    }
}

fn gdm_message(prefix: &str, machine_identifier: &str, port: u16, name: &str) -> String {
    let updated_at = crate::clock::now_seconds() as u64;
    format!(
        "{prefix}\r\nContent-Type: plex/media-server\r\nResource-Identifier: {machine_identifier}\r\nName: {name}\r\nPort: {port}\r\nUpdated-At: {updated_at}\r\nVersion: {version}\r\n\r\n",
        version = crate::plex::PMS_VERSION
    )
}

fn startup_core_banner(
    host: &str,
    plex_address: Option<SocketAddr>,
    web_address: SocketAddr,
) -> String {
    let mut banner = format!("Harbinger web UI: http://{host}:{}/\n", web_address.port());
    if let Some(address) = plex_address {
        banner.push_str(&format!(
            "Harbinger Plex API: http://{host}:{}/\n",
            address.port()
        ));
    } else {
        banner.push_str("Harbinger Plex API is disabled\n");
    }
    banner
}

fn startup_banner() -> &'static str {
    r#"
|              |    o
|---.,---.,---.|---..,---.,---.,---.,---.
|   |,---||    |   |||   ||   ||---'|
`   '`---^`    `---'``   '`---|`---'`
                          `---'`
"#
}

fn print_startup_banner() {
    println!("{}", startup_banner());
}

async fn scan_media(dir: &PathBuf, kind: &str) -> Result<Vec<Media>, Box<dyn std::error::Error>> {
    let mut directories = vec![dir.clone()];
    let mut paths = Vec::new();
    while let Some(directory) = directories.pop() {
        let mut entries = tokio::fs::read_dir(&directory).await?;
        while let Some(entry) = entries.next_entry().await? {
            let path = entry.path();
            if is_hidden_path(&path) {
                continue;
            }
            let file_type = entry.file_type().await?;
            if file_type.is_dir() {
                directories.push(path);
            } else if file_type.is_file() && crate::harbinger::images::library_item_type(kind, &path).is_some() {
                paths.push(path);
            }
        }
    }
    paths.sort_by_key(|path| path.file_name().map(|name| name.to_ascii_lowercase()));

    let metadata_revision = crate::clock::now_seconds() as u64;
    let mut result = Vec::with_capacity(paths.len());
    for (index, path) in paths.into_iter().enumerate() {
        let metadata = tokio::fs::metadata(&path).await?;
        let (container, mime) = crate::harbinger::images::library_item_type(kind, &path)
            .expect("item type was checked during scan");
        let title = path
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("Video")
            .to_owned();
        result.push(Media {
            id: (index + 1).to_string(),
            title,
            path,
            size: metadata.len(),
            container: container.to_owned(),
            mime: mime.to_owned(),
            metadata_revision,
            modified_at: metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|duration| duration.as_secs())
                .unwrap_or_default(),
        });
    }
    Ok(result)
}

fn media_type(path: &std::path::Path) -> Option<(&'static str, &'static str)> {
    match path
        .extension()
        .and_then(|x| x.to_str())
        .map(|x| x.to_ascii_lowercase())
        .as_deref()
    {
        Some("mp4") | Some("m4v") => Some(("mp4", "video/mp4")),
        Some("mkv") => Some(("mkv", "video/x-matroska")),
        Some("webm") => Some(("webm", "video/webm")),
        Some("avi") => Some(("avi", "video/x-msvideo")),
        Some("flv") => Some(("flv", "video/x-flv")),
        Some("wmv") => Some(("wmv", "video/x-ms-wmv")),
        _ => None,
    }
}

pub(crate) fn find_media(state: &AppState, id: &str) -> Option<Media> {
    let public_rating_key = id.parse::<u64>().ok();
    media_snapshot(state)
        .iter()
        .find(|item| item.id == id || public_rating_key == Some(plex_rating_key(item)))
        .cloned()
}

fn persist_media_records(
    connection: &Connection,
    root: &std::path::Path,
    media: &[Media],
) -> Result<(), rusqlite::Error> {
    let transaction = connection.unchecked_transaction()?;
    for item in media {
        let path = item
            .path
            .strip_prefix(root)
            .unwrap_or(&item.path)
            .to_string_lossy();
        transaction.execute(
            "INSERT INTO media (media_key, path, title) VALUES (?1, ?2, ?3)
             ON CONFLICT(media_key) DO UPDATE SET path = excluded.path, title = excluded.title",
            (&item.id, path.as_ref(), &item.title),
        )?;
    }
    transaction.commit()
}

fn assign_media_ids(
    connection: &Connection,
    library_section: usize,
    canonical_root: &std::path::Path,
    configured_root: &std::path::Path,
    media: &mut [Media],
) -> Result<(), rusqlite::Error> {
    const MAX_ITEM_ID: u64 = (1 << 20) - 1;

    let transaction = connection.unchecked_transaction()?;
    let section = library_section as i64;
    let id_prefix = format!("{library_section}-");
    let mut identity_by_path = HashMap::<String, String>::new();
    let mut reserved_keys = std::collections::HashSet::new();
    let mut assigned_keys = std::collections::HashSet::new();
    let mut next_id = 1_u64;
    {
        let mut statement = transaction.prepare(
            "SELECT canonical_path, media_key FROM media_identity WHERE library_section = ?1",
        )?;
        let rows = statement.query_map([section], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (path, media_key) = row?;
            if let Some(item_id) = media_key
                .strip_prefix(&id_prefix)
                .and_then(|value| value.parse::<u64>().ok())
            {
                next_id = next_id.max(item_id.saturating_add(1));
            }
            reserved_keys.insert(media_key.clone());
            identity_by_path.insert(path, media_key);
        }
    }
    for item in media {
        let relative_path = item
            .path
            .strip_prefix(configured_root)
            .or_else(|_| item.path.strip_prefix(canonical_root))
            .unwrap_or(&item.path)
            .to_path_buf();
        let canonical_path = canonical_root
            .join(&relative_path)
            .to_string_lossy()
            .into_owned();
        let existing_key = identity_by_path.get(&canonical_path).cloned();
        let id_is_non_numeric = item.id.split_once('-').map_or_else(
            || item.id.parse::<u64>().is_err(),
            |(section, item_id)| section.parse::<u64>().is_err() || item_id.parse::<u64>().is_err(),
        );
        let current_key = (item.id.starts_with(&id_prefix) || id_is_non_numeric)
            .then(|| item.id.clone())
            .filter(|key| !reserved_keys.contains(key) && !assigned_keys.contains(key));
        let media_key = if let Some(key) = existing_key.or(current_key) {
            key
        } else {
            loop {
                if next_id > MAX_ITEM_ID {
                    return Err(rusqlite::Error::InvalidQuery);
                }
                let key = format!("{id_prefix}{next_id}");
                next_id = next_id.saturating_add(1);
                if !reserved_keys.contains(&key) && !assigned_keys.contains(&key) {
                    break key;
                }
            }
        };
        assigned_keys.insert(media_key.clone());
        reserved_keys.insert(media_key.clone());
        item.id.clone_from(&media_key);
        transaction.execute(
            "INSERT INTO media_identity (library_section, canonical_path, media_key) VALUES (?1, ?2, ?3)
             ON CONFLICT(library_section, canonical_path) DO UPDATE SET media_key = excluded.media_key",
            (section, canonical_path, media_key),
        )?;
    }
    transaction.commit()
}

/// Give the web UI and Plex endpoints a chance to serve the cached inventory
/// before the first automatic scan starts touching media storage.
const AUTOMATIC_SCAN_STARTUP_GRACE: Duration = Duration::from_secs(30);

fn library_scan_interval(library: &ConfigLibrary) -> Duration {
    let value = u64::from(library.scan_interval_value.max(1));
    let seconds = match library.scan_interval_unit.as_str() {
        "seconds" => value,
        "hours" => value.saturating_mul(60 * 60),
        _ => value.saturating_mul(60),
    };
    Duration::from_secs(seconds)
}

/// Inventory, metadata, and provider matching are independent per library.
/// The shared `AppState.inventory_scan_lock` is reserved for the short final
/// media-list merge; it must never be held while scanning files or waiting on
/// a provider (@rules.harbinger.automatic_media_discovery).
#[derive(Clone, Copy, Hash, Eq, PartialEq)]
enum LibraryScanLock {
    Inventory,
    Metadata,
    Match,
}

impl LibraryScanLocks {
    fn lock_for(
        &self,
        library_id: usize,
        lock: LibraryScanLock,
    ) -> Arc<tokio::sync::Mutex<()>> {
        self.locks
            .lock()
            .expect("library scan locks are never poisoned while held")
            .entry((library_id, lock))
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    }
}

pub(crate) fn inventory_scan_lock_for(
    state: &AppState,
    library_id: usize,
) -> Arc<tokio::sync::Mutex<()>> {
    state
        .scan_locks
        .lock_for(library_id, LibraryScanLock::Inventory)
}

pub(crate) fn metadata_scan_lock_for(
    state: &AppState,
    library_id: usize,
) -> Arc<tokio::sync::Mutex<()>> {
    state
        .scan_locks
        .lock_for(library_id, LibraryScanLock::Metadata)
}

pub(crate) fn metadata_match_lock_for(
    state: &AppState,
    library_id: usize,
) -> Arc<tokio::sync::Mutex<()>> {
    state
        .scan_locks
        .lock_for(library_id, LibraryScanLock::Match)
}

pub(crate) fn metadata_scan_assets_only(newly_found: usize, match_unmatched: bool) -> bool {
    newly_found == 0 && !match_unmatched
}

/// How often a group whose TMDB search found no confident match is
/// re-searched by routine (assets-only) scans before the budget stops the
/// re-searches. Covers must arrive for a new library on its first routine
/// pass — a known-but-unmatched item is never skipped just because the
/// inventory found nothing new — but a group TMDB cannot match must not be
/// re-searched every scan interval forever. A restart or a manual scan
/// starts the budget over (mirrors `SEASON_404_MAX_ATTEMPTS`).
const GROUP_MATCH_MAX_ATTEMPTS: u32 = 5;

/// Bounded per-group search ledger, keyed by (section, group path).
static GROUP_MATCH_FAILURES: OnceLock<Mutex<HashMap<(usize, String), u32>>> = OnceLock::new();

fn group_match_failures() -> &'static Mutex<HashMap<(usize, String), u32>> {
    GROUP_MATCH_FAILURES.get_or_init(|| Mutex::new(HashMap::new()))
}

fn group_match_budget_exhausted(section: usize, group_path: &std::path::Path) -> bool {
    group_match_failures()
        .lock()
        .ok()
        .and_then(|failures| {
            failures
                .get(&(section, group_path.display().to_string()))
                .copied()
        })
        .is_some_and(|attempts| attempts >= GROUP_MATCH_MAX_ATTEMPTS)
}

fn record_group_match_failure(section: usize, group_path: &std::path::Path) {
    if let Ok(mut failures) = group_match_failures().lock() {
        *failures
            .entry((section, group_path.display().to_string()))
            .or_insert(0) += 1;
    }
}

/// A successful match (or a manual scan) restarts the group's budget.
fn clear_group_match_failures(section: usize, group_path: Option<&std::path::Path>) {
    if let Ok(mut failures) = group_match_failures().lock() {
        match group_path {
            Some(path) => {
                failures.remove(&(section, path.display().to_string()));
            }
            None => failures.retain(|(owner, _), _| *owner != section),
        }
    }
}

#[cfg(test)]
pub(crate) fn reset_group_match_failures() {
    if let Ok(mut failures) = group_match_failures().lock() {
        failures.clear();
    }
}

/// Queue an inventory scan without blocking the caller. One active scan and at
/// most one pending rerun are retained per library; other libraries run
/// independently (@rules.harbinger.automatic_media_discovery).
pub(crate) fn queue_library_inventory_scan(
    state: AppState,
    library_id: usize,
    force: bool,
    match_unmatched: bool,
    manual: bool,
) {
    {
        let Ok(mut queue) = state.scan_locks.inventory_queue.lock() else {
            return;
        };
        if queue.active.contains(&library_id) {
            queue
                .pending
                .insert(library_id, (force, match_unmatched, manual));
            return;
        }
        queue.active.insert(library_id);
    }
    tokio::spawn(async move {
        let mut next = Some((force, match_unmatched, manual));
        while let Some((force, match_unmatched, manual)) = next {
            let library_name = state
                .config
                .lock()
                .ok()
                .and_then(|config| {
                    config
                        .libraries
                        .get(library_id)
                        .map(|library| library.name.clone())
                })
                .unwrap_or_else(|| "Library".to_owned());
            if let Err(error) =
                scan_library_inventory(&state, library_id, match_unmatched, force, manual).await
            {
                warn!(library = %library_name, library_id, %error, "library scan failed");
            }
            let Ok(mut queue) = state.scan_locks.inventory_queue.lock() else {
                return;
            };
            next = queue.pending.remove(&library_id);
            if next.is_none() {
                queue.active.remove(&library_id);
            }
        }
    });
}

pub(crate) async fn scan_library_inventory(
    state: &AppState,
    library_id: usize,
    match_unmatched: bool,
    force: bool,
    manual: bool,
) -> Result<usize, String> {
    let _scan_guard = inventory_scan_lock_for(state, library_id)
        .lock_owned()
        .await;
    let library = state
        .config
        .lock()
        .map_err(|_| "Configuration is unavailable".to_owned())?
        .libraries
        .get(library_id)
        .cloned()
        .ok_or_else(|| "Library does not exist".to_owned())?;
    let _scan_activity = metrics::ActivityGuard::begin(
        &state.metrics,
        format!("scan:{library_id}"),
        "library scan",
        library.name.clone(),
        "Scanning configured folders",
    );
    let scan_key = format!("library-{library_id}");
    // RAII: an early return (a failed folder, a failed id assignment) must not
    // leave a permanent "scanning" entry, and the failed run belongs in the
    // history where diagnose_library can see it.
    let _scan_progress = metrics::ScanProgressGuard::begin(
        &state.metrics,
        &scan_key,
        &library.name,
        "Scanning files",
        0,
    );
    if manual {
        info!(
            tag = "scan",
            library = %library.name,
            force,
            "manual scan initiated"
        );
    }
    if is_audiobook_library(&library.kind) {
        let count_library = library.clone();
        let count = tokio::task::spawn_blocking(move || {
            crate::audiobookshelf::catalog::count_audio_files(&count_library)
        })
        .await
        .unwrap_or_else(|error| {
            warn!(library = %library.name, %error, "audiobook file count failed");
            0
        });
        crate::audiobookshelf::catalog::invalidate_cache();
        // Rebuild in the background so the cache stays warm: an on-demand
        // request must never block on a cold catalog build
        // (@rules.harbinger.no_request_storms).
        crate::audiobookshelf::catalog::refresh_catalog_in_background(state.clone());
        let matched = if match_unmatched {
            if manual {
                let _match_guard = metadata_match_lock_for(state, library_id).lock_owned().await;
                crate::audiobookshelf::matching::match_library(state, library_id, &library, manual)
                    .await
            } else {
                let match_state = state.clone();
                let match_library = library.clone();
                tokio::spawn(async move {
                    let _match_guard = metadata_match_lock_for(&match_state, library_id)
                        .lock_owned()
                        .await;
                    let matched = crate::audiobookshelf::matching::match_library(
                        &match_state,
                        library_id,
                        &match_library,
                        false,
                    )
                    .await;
                    if matched > 0 {
                        crate::audiobookshelf::catalog::invalidate_cache();
                    }
                    info!(tag = "match",
                        library = %match_library.name,
                        matched,
                        "audiobook metadata matching completed"
                    );
                });
                0
            }
        } else {
            0
        };
        if matched > 0 {
            crate::audiobookshelf::catalog::invalidate_cache();
        }
        if let Ok(connection) = state.db.lock() {
            let _ = mark_library_updated(&connection, &library.name, true);
        }
        info!(library = %library.name, count, matched, manual, "audiobook file scan completed");
        state
            .metrics
            .update_scan(&scan_key, "Scanning files", count as u64, count as u64);
        state.metrics.finish_scan(&scan_key);
        return Ok(count);
    }
    if is_book_library(&library.kind) {
        let count_library = library.clone();
        let count =
            tokio::task::spawn_blocking(move || crate::books::catalog::count_books(&count_library))
                .await
                .unwrap_or_else(|error| {
                    warn!(%error, "book file count failed");
                    0
                });
        crate::books::catalog::invalidate_cache();
        // Rebuild in the background so the cache stays warm: an on-demand request
        // must never block on a cold catalog build (@rules.harbinger.no_request_storms).
        crate::books::catalog::refresh_in_background(state.clone());
        let matched = if match_unmatched {
            if manual {
                let _match_guard = metadata_match_lock_for(state, library_id).lock_owned().await;
                crate::books::matching::match_library(state, library_id, &library, manual).await
            } else {
                let match_state = state.clone();
                let match_library = library.clone();
                tokio::spawn(async move {
                    let _match_guard = metadata_match_lock_for(&match_state, library_id)
                        .lock_owned()
                        .await;
                    let matched = crate::books::matching::match_library(
                        &match_state,
                        library_id,
                        &match_library,
                        false,
                    )
                    .await;
                    if matched > 0 {
                        crate::books::catalog::invalidate_cache();
                    }
                    info!(tag = "match",
                        library = %match_library.name,
                        matched,
                        "book metadata matching completed"
                    );
                });
                0
            }
        } else {
            0
        };
        if matched > 0 {
            crate::books::catalog::invalidate_cache();
        }
        if let Ok(connection) = state.db.lock() {
            let _ = mark_library_updated(&connection, &library.name, true);
        }
        info!(library = %library.name, count, matched, manual, "book file scan completed");
        state
            .metrics
            .update_scan(&scan_key, "Scanning files", count as u64, count as u64);
        state.metrics.finish_scan(&scan_key);
        return Ok(count);
    }
    let mut roots = Vec::with_capacity(library.folders.len());
    for configured_root in &library.folders {
        let canonical_root = tokio::fs::canonicalize(configured_root)
            .await
            .map_err(|error| format!("Could not access configured library folder: {error}"))?;
        roots.push((configured_root.clone(), canonical_root));
    }
    let current = media_snapshot(state);
    let id_prefix = format!("{}-", library_id + 1);
    let mut existing_ids = HashMap::new();
    for media in current.iter() {
        for (root_index, (configured_root, canonical_root)) in roots.iter().enumerate() {
            let relative = media
                .path
                .strip_prefix(configured_root)
                .or_else(|_| media.path.strip_prefix(canonical_root));
            if let Ok(relative) = relative {
                existing_ids.insert((root_index, relative.to_path_buf()), media.id.clone());
                break;
            }
        }
    }
    let mut next_id = current
        .iter()
        .filter_map(|media| media.id.strip_prefix(&id_prefix)?.parse::<u64>().ok())
        .max()
        .unwrap_or_default()
        .saturating_add(1);
    let mut scanned_roots = Vec::new();
    let mut newly_found = Vec::new();
    for (root_index, (configured_root, canonical_root)) in roots.iter().enumerate() {
        let mut media = scan_media(canonical_root, &library.kind)
            .await
            .map_err(|error| format!("Could not scan library folder: {error}"))?;
        for item in &mut media {
            let relative = item
                .path
                .strip_prefix(canonical_root)
                .map_err(|error| format!("Scanned file escaped its library folder: {error}"))?
                .to_path_buf();
            if let Some(id) = existing_ids.get(&(root_index, relative.clone())) {
                item.id.clone_from(id);
            } else {
                let media_path = configured_root.join(&relative);
                info!(library = %library.name, path = %media_path.display(), media_kind = %library.kind, container = %item.container, "new media detected");
                newly_found.push(media_path);
                item.id = format!("{id_prefix}{next_id}");
                next_id = next_id.saturating_add(1);
            }
            item.path = configured_root.join(relative);
        }
        scanned_roots.push((configured_root.clone(), canonical_root.clone(), media));
    }
    {
        let connection = state
            .db
            .lock()
            .map_err(|_| "Media database is unavailable".to_owned())?;
        for (configured_root, canonical_root, media) in &mut scanned_roots {
            assign_media_ids(
                &connection,
                library_id + 1,
                canonical_root,
                configured_root,
                media,
            )
            .map_err(|error| format!("Could not assign stable media IDs: {error}"))?;
            persist_media_records(&connection, configured_root, media)
                .map_err(|error| format!("Could not save scanned media: {error}"))?;
        }
    }
    let scanned = scanned_roots
        .into_iter()
        .flat_map(|(_, _, media)| media)
        .collect::<Vec<_>>();
    let scanned_total = scanned.len() as u64;
    state
        .metrics
        .update_scan(&scan_key, "Indexing files", scanned_total, scanned_total);
    state
        .metrics
        .update_scan(&scan_key, "Syncing marker sidecars", 0, scanned_total);
    let migration_state = state.clone();
    let migration_items = scanned.clone();
    if let Err(error) = tokio::task::spawn_blocking(move || {
        migrate_legacy_marker_sidecars(&migration_state, library_id + 1, &migration_items);
    })
    .await
    {
        warn!(library = %library.name, %error, "legacy marker sidecar migration failed");
    }
    let sidecar_state = state.clone();
    let sidecar_items = scanned.clone();
    if let Err(error) = tokio::task::spawn_blocking(move || {
        sync_marker_sidecars(&sidecar_state, &sidecar_items);
    })
    .await
    {
        warn!(library = %library.name, %error, "skip marker sidecar sync failed");
    }
    let progress_state = state.clone();
    let progress_items = scanned.clone();
    let progress_roots = roots.clone();
    if let Err(error) = tokio::task::spawn_blocking(move || {
        sync_video_progress_sidecars(&progress_state, &progress_roots, &progress_items);
    })
    .await
    {
        warn!(library = %library.name, %error, "progress sidecar sync failed");
    }
    let scanned_count = scanned.len();
    let belongs_to_library = |media: &Media| {
        roots.iter().any(|(configured_root, canonical_root)| {
            media.path.starts_with(configured_root) || media.path.starts_with(canonical_root)
        })
    };
    let scanned_ids = scanned
        .iter()
        .map(|media| media.id.as_str())
        .collect::<HashSet<_>>();
    let previous_count = current
        .iter()
        .filter(|media| belongs_to_library(media))
        .count();
    let retained_media = current
        .iter()
        .filter(|media| {
            belongs_to_library(media)
                && !scanned_ids.contains(media.id.as_str())
                && media.path.is_file()
                && crate::harbinger::images::library_item_type(&library.kind, &media.path)
                    .is_some()
        })
        .cloned()
        .collect::<Vec<_>>();
    for media in &retained_media {
        warn!(
            library = %library.name,
            id = %media.id,
            path = %media.path.display(),
            "retaining existing media omitted by library scan"
        );
    }
    let removed_media = current
        .iter()
        .filter(|media| {
            belongs_to_library(media)
                && !scanned_ids.contains(media.id.as_str())
                && !media.path.exists()
        })
        .cloned()
        .collect::<Vec<_>>();
    info!(
        library = %library.name,
        previous_count,
        scanned_count,
        retained_count = retained_media.len(),
        removed_count = removed_media.len(),
        manual,
        "library inventory scan completed"
    );
    // Other libraries may have finished their inventory while this scan was
    // reading files. Re-read only under the shared merge mutex, then replace
    // this library's entries without losing their completed updates.
    let _inventory_merge_guard = state.inventory_scan_lock.lock().await;
    let current = media_snapshot(state);
    let insertion_index = current
        .iter()
        .position(belongs_to_library)
        .unwrap_or(current.len());
    let mut updated = Vec::with_capacity(current.len() + scanned_count + retained_media.len());
    for (index, media) in current.iter().enumerate() {
        if index == insertion_index {
            updated.extend(scanned.iter().cloned());
            updated.extend(retained_media.iter().cloned());
        }
        if !belongs_to_library(media) {
            updated.push(media.clone());
        }
    }
    if insertion_index == current.len() {
        updated.extend(scanned);
        updated.extend(retained_media);
    }
    // Only warm inspection for files discovered by this scan. Existing items
    // are inspected lazily on demand, so a routine scan must not walk the
    // whole library again.
    let warm_media = updated
        .iter()
        .filter(|media| {
            belongs_to_library(media)
                && media_type(&media.path).is_some()
                && newly_found.contains(&media.path)
        })
        .cloned()
        .collect::<Vec<_>>();
    {
        let mut media = state
            .media
            .write()
            .map_err(|_| "Media inventory is unavailable".to_owned())?;
        *media = Arc::new(updated);
    }
    drop(_inventory_merge_guard);
    {
        let connection = state
            .db
            .lock()
            .map_err(|_| "Media database is unavailable".to_owned())?;
        mark_library_updated(&connection, &library.name, true)
            .map_err(|error| format!("Could not save library scan time: {error}"))?;
    }
    drop(_scan_guard);
    if matches!(library.kind.as_str(), "tv" | "movie") {
        crate::plex::api::invalidate_section_metadata(&state, library_id + 1);
        crate::plex::api::refresh_section_metadata(&state, library_id + 1);
    }
    if crate::harbinger::images::is_image_library(&library.kind) {
        if let Err(error) = crate::harbinger::images::reconcile_sync_assets(&state) {
            warn!(library = %library.name, %error, "image sync reconcile failed");
        }
        let snapshot = media_snapshot(&state);
        let index_items: Vec<Media> = snapshot
            .iter()
            .filter(|media| belongs_to_library(media))
            .cloned()
            .collect();
        crate::harbinger::images::spawn_image_indexing(
            state.clone(),
            index_items,
            format!("library-{library_id}-images"),
            library.name.clone(),
        );
        // Videos in an `images` library have no image dimensions/EXIF, so the
        // image indexer skips them; they still need frame covers for artwork.
        let video_items: Vec<Media> = snapshot
            .iter()
            .filter(|media| belongs_to_library(media) && media_type(&media.path).is_some())
            .cloned()
            .collect();
        crate::plex::api::spawn_frame_cover_warmup(
            state.clone(),
            video_items,
            format!("library-{library_id}-covers"),
            library.name.clone(),
        );
    } else {
        // Video libraries: metadata first, covers second. Frame covers are
        // the artwork *fallback*, so pulling metadata before generating them
        // avoids covers appearing with no metadata behind them (and wasted
        // ffmpeg work on items a TMDB poster would cover). The gated
        // metadata scan (token/cooldown/lock) runs first when it is allowed;
        // a skipped or blocked scan returns immediately so covers are never
        // held up (@rules.harbinger.interactive_priority).
        let thumb_items: Vec<Media> = media_snapshot(&state)
            .iter()
            .filter(|media| belongs_to_library(media) && media_type(&media.path).is_some())
            .cloned()
            .collect();
        let metadata_state = state.clone();
        let warmup_state = state.clone();
        let warmup_key = format!("library-{library_id}-covers");
        let warmup_library = library.name.clone();
        tokio::spawn(async move {
            let _ =
                crate::plex::api::run_gated_metadata_scan(&metadata_state, library_id).await;
            let _ = crate::plex::api::spawn_frame_cover_warmup(
                warmup_state,
                thumb_items,
                warmup_key,
                warmup_library,
            )
            .await;
        });
    }
    if !removed_media.is_empty() {
        // A removed media object takes its whole object directory with it:
        // stored metadata, artwork, and now its markers.json record live in
        // the id-keyed object dir, so no path-keyed leftovers accumulate.
        for media in &removed_media {
            if let Some(locations) = marker_record_locations(&state, media) {
                if let Some(directory) = locations.primary.parent() {
                    match tokio::fs::remove_dir_all(directory).await {
                        Ok(()) => {}
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                        Err(error) => {
                            warn!(
                                library = %library.name,
                                id = %media.id,
                                %error,
                                "could not remove object directory of deleted media"
                            );
                        }
                    }
                }
            }
        }
        let timeline_entries = removed_media
            .iter()
            .map(|media| {
                serde_json::json!({
                    "identifier": "com.plexapp.plugins.library",
                    "sectionID": (library_id + 1).to_string(),
                    "itemID": plex_rating_key(media).to_string(),
                    "type": 1,
                    "title": media.title,
                    "state": 9,
                    "updatedAt": crate::clock::now_seconds() as u64
                })
            })
            .collect::<Vec<_>>();
        let notification = serde_json::json!({
            "NotificationContainer": {
                "type": "timeline",
                "size": timeline_entries.len(),
                "TimelineEntry": timeline_entries
            }
        });
        let _ = state.plex_notifications.send(notification.to_string());
    }
    if !warm_media.is_empty() {
        let warm_state = state.clone();
        let warm_library_name = library.name.clone();
        tokio::spawn(async move {
            let mut inspected = 0usize;
            for media in &warm_media {
                if ensure_media_info(&warm_state, media).await.is_some() {
                    inspected += 1;
                }
            }
            debug!(
                library = %warm_library_name,
                items = warm_media.len(),
                inspected,
                "background media inspection warm-up completed"
            );
        });
    }
    if is_metadata_library(&library.kind) {
        // Manual scans always run the full metadata pass, even when the file
        // inventory found nothing new. Automatic scans retain assets-only
        // matching for routine refreshes.
        let assets_only = !manual && metadata_scan_assets_only(newly_found.len(), match_unmatched);
        if !assets_only {
            info!(library = %library.name, count = newly_found.len(), "automatic metadata detection started");
        }
        let response = scan_library_metadata(
            State(state.clone()),
            HeaderMap::new(),
            Path(library_id),
            Query(ScanQuery {
                force: Some(force),
                path: None,
                refresh: None,
                assets_only: Some(assets_only),
                manual: Some(manual),
            }),
        )
        .await;
        if !assets_only {
            info!(library = %library.name, status = response.status().as_u16(), "automatic metadata detection finished");
        }
        crate::plex::api::refresh_section_metadata(&state, library_id + 1);
    }
    if matches!(library.kind.as_str(), "tv" | "movie") {
        let detection_state = state.clone();
        tokio::spawn(async move {
            let mode = if manual { "manual" } else { "automatic" };
            if let Err(error) = detect_markers_for_library(
                detection_state,
                library_id + 1,
                force,
                markers::detection_threshold(None),
                manual,
            )
            .await
            {
                warn!(tag = "mark", %error, mode, "marker detection failed");
            }
        });
        // Automatic subtitle downloading runs beside marker detection, off
        // the scan's own path (@rules.subtitles.automatic_download).
        let subtitle_state = state.clone();
        tokio::spawn(async move {
            if let Err(error) =
                subtitle_provider::subtitle_automatic_pass(&subtitle_state, library_id + 1).await
            {
                warn!(tag = "subtitle", %error, "automatic subtitle download failed");
            }
        });
    }
    state
        .metrics
        .update_scan(&scan_key, "Scan complete", scanned_total, scanned_total);
    state.metrics.finish_scan(&scan_key);
    Ok(scanned_count)
}

async fn library_scan_scheduler(state: AppState) {
    info!(
        delay_seconds = AUTOMATIC_SCAN_STARTUP_GRACE.as_secs(),
        "automatic library scans deferred after startup"
    );
    tokio::time::sleep(AUTOMATIC_SCAN_STARTUP_GRACE).await;
    let watch = media_watch::MediaWatch::new(state.clone());
    let mut ticker = tokio::time::interval(Duration::from_secs(5));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut last_scans = HashMap::<usize, tokio::time::Instant>::new();
    let mut initial_scan = true;
    loop {
        ticker.tick().await;
        let libraries = match state.config.lock() {
            Ok(config) => config.libraries.clone(),
            Err(_) => continue,
        };
        let now = tokio::time::Instant::now();
        last_scans.retain(|index, _| *index < libraries.len());
        let sync = watch.sync_libraries(&libraries).await;
        if initial_scan {
            for (index, library) in libraries.iter().enumerate() {
                if !library.enabled || !library.scan_enabled {
                    last_scans.remove(&index);
                    continue;
                }
                last_scans.insert(index, now);
                let match_unmatched =
                    is_audiobook_library(&library.kind) || is_book_library(&library.kind);
                queue_library_inventory_scan(state.clone(), index, false, match_unmatched, false);
            }
            initial_scan = false;
            continue;
        }
        // Filesystem events drive normal discovery. New roots get an initial
        // scan; polling is only a recovery mechanism for failed watches or a
        // root that has just been restored.
        let mut initial = sync.added;
        initial.extend(sync.recovered);
        for library_id in initial {
            let Some(library) = libraries.get(library_id) else {
                continue;
            };
            if !library.enabled || !library.scan_enabled {
                continue;
            }
            last_scans.insert(library_id, now);
            let match_unmatched =
                is_audiobook_library(&library.kind) || is_book_library(&library.kind);
            queue_library_inventory_scan(state.clone(), library_id, false, match_unmatched, false);
        }
        for library_id in sync.failed {
            let Some(library) = libraries.get(library_id) else {
                continue;
            };
            if !library.enabled || !library.scan_enabled {
                last_scans.remove(&library_id);
                continue;
            }
            let last_scan = last_scans.entry(library_id).or_insert(now);
            if now.duration_since(*last_scan) < library_scan_interval(library) {
                continue;
            }
            *last_scan = now;
            let match_unmatched =
                is_audiobook_library(&library.kind) || is_book_library(&library.kind);
            queue_library_inventory_scan(state.clone(), library_id, false, match_unmatched, false);
        }
    }
}

fn load_config(path: &std::path::Path) -> Result<Config, Box<dyn std::error::Error>> {
    if !path.exists() {
        return Ok(Config {
            bind: default_bind(),
            libraries: Vec::new(),
            metadata_storage: default_metadata_storage(),
            tmdb_bearer_token: None,
            audio_language_primary: default_audio_language_primary(),
            audio_language_secondary: None,
            subtitle_language_primary: default_subtitle_language_primary(),
            subtitle_language_secondary: default_subtitle_language_secondary(),
            bilingual_subtitles_enabled: default_true(),
            subtitle_provider_api_key: None,
            subtitle_automatic_download: false,
            subtitle_minimum_score: default_subtitle_minimum_score(),
            skip_intro_mode: default_skip_mode(),
            skip_credits_mode: default_skip_mode(),
            marker_detection_enabled: default_true(),
            mcp_enabled: default_true(),
            mcp_allowed_hosts: Vec::new(),
            opds_enabled: default_true(),
            plex_enabled: default_true(),
            audiobookshelf_enabled: default_true(),
            immich_enabled: default_true(),
            web_port: default_web_port(),
            audiobookshelf_port: default_audiobookshelf_port(),
            immich_port: default_immich_port(),
            plex_account_preferences: BTreeMap::new(),
        });
    }
    let contents = std::fs::read_to_string(path)?;
    let mut config: Config = toml::from_str(&contents)?;
    config.metadata_storage = match config.metadata_storage.as_str() {
        "config" => "config".to_owned(),
        "media" => "media".to_owned(),
        _ => default_metadata_storage(),
    };
    Ok(config)
}

pub(crate) fn save_config(
    path: &std::path::Path,
    config: &Config,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let serialized = toml::to_string_pretty(config)?;
    if std::fs::read_to_string(path).ok().as_deref() == Some(serialized.as_str()) {
        return Ok(());
    }
    std::fs::write(path, serialized)?;
    Ok(())
}

fn explicit_setting_key(name: &str) -> String {
    format!("setting:{name}")
}

fn explicit_setting_from_db(connection: &Connection, name: &str) -> Option<String> {
    let mut statement = connection
        .prepare("SELECT value FROM playback_preferences WHERE key = ?1")
        .ok()?;
    let mut rows = statement
        .query_map([explicit_setting_key(name)], |row| row.get::<_, String>(0))
        .ok()?;
    rows.next().and_then(Result::ok)
}

pub(crate) fn store_explicit_setting(state: &AppState, name: &str, value: &str) {
    let Ok(connection) = state.db.lock() else {
        return;
    };
    let result = connection.execute(
        "INSERT INTO playback_preferences (key, value, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        params![explicit_setting_key(name), value, crate::clock::now_seconds()],
    );
    if result.is_err() {
        warn!(name, "Could not persist explicit setting");
    }
}

pub(crate) fn store_config_settings(state: &AppState, config: &Config) {
    store_explicit_setting(
        state,
        "audio_language_primary",
        &config.audio_language_primary,
    );
    store_explicit_setting(
        state,
        "audio_language_secondary",
        config
            .audio_language_secondary
            .as_deref()
            .unwrap_or_default(),
    );
    store_explicit_setting(
        state,
        "subtitle_language_primary",
        &config.subtitle_language_primary,
    );
    store_explicit_setting(
        state,
        "subtitle_language_secondary",
        &config.subtitle_language_secondary,
    );
    store_explicit_setting(
        state,
        "bilingual_subtitles_enabled",
        if config.bilingual_subtitles_enabled {
            "true"
        } else {
            "false"
        },
    );
    store_explicit_setting(
        state,
        "subtitle_provider_api_key",
        config.subtitle_provider_api_key.as_deref().unwrap_or_default(),
    );
    store_explicit_setting(
        state,
        "subtitle_automatic_download",
        if config.subtitle_automatic_download {
            "true"
        } else {
            "false"
        },
    );
    store_explicit_setting(
        state,
        "subtitle_minimum_score",
        &config.subtitle_minimum_score.to_string(),
    );
    if let Ok(preferences) = serde_json::to_string(&config.plex_account_preferences) {
        store_explicit_setting(state, "plex_account_preferences", &preferences);
    }
}

pub(crate) fn apply_stored_settings(db: &Connection, config: &mut Config) {
    if let Some(value) = explicit_setting_from_db(db, "audio_language_primary") {
        config.audio_language_primary = value;
    }
    if let Some(value) = explicit_setting_from_db(db, "audio_language_secondary") {
        config.audio_language_secondary = (!value.is_empty()).then_some(value);
    }
    if let Some(value) = explicit_setting_from_db(db, "subtitle_language_primary") {
        config.subtitle_language_primary = value;
    }
    if let Some(value) = explicit_setting_from_db(db, "subtitle_language_secondary") {
        config.subtitle_language_secondary = value;
    }
    if let Some(value) = explicit_setting_from_db(db, "bilingual_subtitles_enabled") {
        config.bilingual_subtitles_enabled = value == "true";
    }
    if let Some(value) = explicit_setting_from_db(db, "subtitle_provider_api_key") {
        config.subtitle_provider_api_key = (!value.is_empty()).then_some(value);
    }
    if let Some(value) = explicit_setting_from_db(db, "subtitle_automatic_download") {
        config.subtitle_automatic_download = value == "true";
    }
    if let Some(value) = explicit_setting_from_db(db, "subtitle_minimum_score") {
        config.subtitle_minimum_score = value.parse().unwrap_or(default_subtitle_minimum_score());
    }
    if let Some(value) = explicit_setting_from_db(db, "plex_account_preferences") {
        if let Ok(preferences) = serde_json::from_str(&value) {
            config.plex_account_preferences = preferences;
        }
    }
}

pub(crate) fn sync_config_libraries(
    connection: &Connection,
    config: &Config,
) -> Result<(), rusqlite::Error> {
    for library in &config.libraries {
        let inserted = connection.execute(
            "INSERT OR IGNORE INTO library_groups (name, kind, added_at, updated_at) VALUES (?1, ?2, strftime('%s', 'now'), strftime('%s', 'now'))",
            (&library.name, &library.kind),
        )?;
        if inserted > 0 {
            update_library_catalog_timestamp(connection)?;
        }
        let id: i64 = connection.query_row(
            "SELECT id FROM library_groups WHERE name = ?1",
            [&library.name],
            |row| row.get(0),
        )?;
        let kind_changed = connection.execute(
            "UPDATE library_groups SET kind = ?1, updated_at = MAX(updated_at + 1, CAST(strftime('%s', 'now') AS INTEGER)) WHERE id = ?2 AND kind != ?1",
            (&library.kind, id),
        )?;
        if kind_changed > 0 {
            update_library_catalog_timestamp(connection)?;
        }
        for folder in &library.folders {
            let inserted = connection.execute(
                "INSERT OR IGNORE INTO library_folders (library_id, path, added_at) VALUES (?1, ?2, strftime('%s', 'now'))",
                (id, folder.to_string_lossy().as_ref()),
            )?;
            if inserted > 0 {
                connection.execute(
                    "UPDATE library_groups SET updated_at = MAX(updated_at + 1, CAST(strftime('%s', 'now') AS INTEGER)) WHERE id = ?1",
                    [id],
                )?;
                update_library_catalog_timestamp(connection)?;
            }
        }
    }
    Ok(())
}

pub(crate) fn update_library_catalog_timestamp(
    connection: &Connection,
) -> Result<(), rusqlite::Error> {
    connection.execute(
        "UPDATE library_catalog_state SET updated_at = MAX(updated_at + 1, CAST(strftime('%s', 'now') AS INTEGER)) WHERE id = 1",
        [],
    )?;
    Ok(())
}

fn mark_library_updated(
    connection: &Connection,
    library_name: &str,
    scanned: bool,
) -> Result<(), rusqlite::Error> {
    let query = if scanned {
        "UPDATE library_groups SET scanned_at = MAX(scanned_at + 1, CAST(strftime('%s', 'now') AS INTEGER)), updated_at = MAX(updated_at + 1, CAST(strftime('%s', 'now') AS INTEGER)) WHERE name = ?1"
    } else {
        "UPDATE library_groups SET updated_at = MAX(updated_at + 1, CAST(strftime('%s', 'now') AS INTEGER)) WHERE name = ?1"
    };
    connection.execute(query, [library_name])?;
    update_library_catalog_timestamp(connection)
}

pub(crate) fn library_publication_state(
    state: &AppState,
    library_name: &str,
    fallback_section: usize,
) -> (i64, u64, u64) {
    state
        .db
        .lock()
        .ok()
        .and_then(|connection| {
            connection
                .query_row(
                    "SELECT id, scanned_at, updated_at FROM library_groups WHERE name = ?1",
                    [library_name],
                    |row| {
                        Ok((
                            row.get::<_, i64>(0)?,
                            row.get::<_, u64>(1)?,
                            row.get::<_, u64>(2)?,
                        ))
                    },
                )
                .ok()
        })
        .unwrap_or((fallback_section as i64, 0, 0))
}

pub(crate) fn library_catalog_updated_at(state: &AppState) -> u64 {
    state
        .db
        .lock()
        .ok()
        .and_then(|connection| {
            connection
                .query_row(
                    "SELECT updated_at FROM library_catalog_state WHERE id = 1",
                    [],
                    |row| row.get(0),
                )
                .ok()
        })
        .unwrap_or_default()
}

/// One-time migration: fold the audiobook-only `audio_durations` cache into the
/// unified `media_facts` table (kind = "audiobook"), then retire it, so every
/// media kind shares one derived-data cache and no per-type table remains
/// (@rules.harbinger.dry). `media_facts` is a rebuildable cache, so this is a
/// no-op once `audio_durations` is gone.
fn migrate_audio_durations_to_media_facts(
    connection: &Connection,
) -> Result<(), rusqlite::Error> {
    let exists: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'audio_durations')",
        [],
        |row| row.get(0),
    )?;
    if !exists {
        return Ok(());
    }
    let rows: Vec<(String, u64, i64, Option<f64>, Option<String>)> = connection
        .prepare("SELECT path, size, modified, duration, chapters FROM audio_durations")?
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, u64>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, Option<f64>>(3)?,
                row.get::<_, Option<String>>(4)?,
            ))
        })?
        .flatten()
        .collect();
    {
        let transaction = connection.unchecked_transaction()?;
        for (path, size, modified, duration, chapters) in rows {
            // The old `chapters` column was a JSON array string or NULL; embed it
            // as a nested JSON value so the payload matches AudioProbe's
            // serialization ({duration, chapters}) exactly.
            let chapters_value = chapters
                .as_deref()
                .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok());
            let payload = serde_json::json!({
                "duration": duration,
                "chapters": chapters_value,
            })
            .to_string();
            transaction.execute(
                "INSERT OR IGNORE INTO media_facts (path, size, modified, kind, payload)
                 VALUES (?1, ?2, ?3, 'audiobook', ?4)",
                rusqlite::params![path, size, modified, payload],
            )?;
        }
        transaction.commit()?;
    }
    connection.execute("DROP TABLE audio_durations", [])?;
    Ok(())
}

/// One-time migration: fold the book-only `book_reading_progress` table into
/// the shared `watch_progress` index and retire it, so every media kind shares
/// one progress mechanism (`@rules.harbinger.media_progress_portable`). The
/// reading locators map onto the locator columns; the book "finished" flag is
/// the shared completion flag (`watched`). A no-op once the table is gone.
fn migrate_book_progress_to_watch_progress(
    connection: &Connection,
) -> Result<(), rusqlite::Error> {
    let exists: bool = connection.query_row(
        "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'book_reading_progress')",
        [],
        |row| row.get(0),
    )?;
    if !exists {
        return Ok(());
    }
    {
        let transaction = connection.unchecked_transaction()?;
        transaction.execute(
            "INSERT OR IGNORE INTO watch_progress
                (user_id, media_key, position_ms, duration_ms, watched, hidden_from_continue,
                 updated_at, finished_at, chapter, char_offset, offset_ratio, percent)
             SELECT user_id, book_key, 0, NULL, finished, hidden_from_continue,
                    updated_at, NULL, chapter, char_offset, offset_ratio, percent
             FROM book_reading_progress",
            [],
        )?;
        transaction.execute("DROP TABLE book_reading_progress", [])?;
        transaction.commit()?;
    }
    Ok(())
}

pub(crate) fn open_database(
    config_path: &std::path::Path,
) -> Result<(Connection, String), Box<dyn std::error::Error>> {
    let state_dir = config_path
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .to_path_buf();
    std::fs::create_dir_all(&state_dir)?;
    let connection = Connection::open(state_dir.join("state.sqlite"))?;
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS server_identity (
             id INTEGER PRIMARY KEY CHECK (id = 1),
             machine_identifier TEXT NOT NULL UNIQUE,
             server_name TEXT NOT NULL,
             plex_account_token TEXT,
             claimed INTEGER NOT NULL DEFAULT 0,
             plex_last_error TEXT
         );
         CREATE TABLE IF NOT EXISTS tv_show_identity (
             show_id TEXT PRIMARY KEY,
             library_section INTEGER NOT NULL,
             relative_path TEXT NOT NULL,
             title TEXT NOT NULL,
             UNIQUE (library_section, relative_path)
         );
         CREATE TABLE IF NOT EXISTS plex_auth (
             id INTEGER PRIMARY KEY,
             code TEXT NOT NULL,
             created_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS plex_device_keys (
             id INTEGER PRIMARY KEY CHECK (id = 1),
             private_key BLOB NOT NULL,
             public_key BLOB NOT NULL,
             kid TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS users (
             id TEXT PRIMARY KEY,
             plex_user_id TEXT UNIQUE,
             name TEXT NOT NULL,
             username TEXT UNIQUE,
             password_hash TEXT,
             user_type TEXT NOT NULL DEFAULT 'guest',
             is_active INTEGER NOT NULL DEFAULT 1,
             created_at INTEGER NOT NULL DEFAULT 0,
             last_seen INTEGER NOT NULL DEFAULT 0,
             permissions TEXT NOT NULL DEFAULT '{}',
             libraries TEXT NOT NULL DEFAULT '[]'
         );
         CREATE TABLE IF NOT EXISTS web_admin (
             id INTEGER PRIMARY KEY CHECK (id = 1),
             password_hash TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS web_sessions (
             token_hash TEXT PRIMARY KEY,
             expires_at INTEGER NOT NULL,
             user_id TEXT
         );
         CREATE TABLE IF NOT EXISTS mcp_tokens (
             id TEXT PRIMARY KEY,
             name TEXT NOT NULL,
             token_hash TEXT NOT NULL UNIQUE,
             user_id TEXT NOT NULL,
             scope TEXT NOT NULL,
             created_at INTEGER NOT NULL,
             last_used_at INTEGER,
             revoked_at INTEGER
         );
         CREATE TABLE IF NOT EXISTS mcp_confirmations (
             id TEXT PRIMARY KEY,
             token_id TEXT NOT NULL,
             tool TEXT NOT NULL,
             arguments TEXT NOT NULL,
             summary TEXT NOT NULL,
             status TEXT NOT NULL,
             created_at INTEGER NOT NULL,
             expires_at INTEGER NOT NULL,
             decided_at INTEGER
         );
         CREATE TABLE IF NOT EXISTS mcp_audit (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             token_id TEXT NOT NULL,
             tool TEXT NOT NULL,
             arguments TEXT NOT NULL,
             ok INTEGER NOT NULL,
             detail TEXT NOT NULL,
             created_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS media (
             media_key TEXT PRIMARY KEY,
             path TEXT NOT NULL,
             title TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS media_identity (
             library_section INTEGER NOT NULL,
             canonical_path TEXT NOT NULL,
             media_key TEXT NOT NULL UNIQUE,
             PRIMARY KEY (library_section, canonical_path)
         );
         CREATE TABLE IF NOT EXISTS watch_progress (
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
         CREATE TABLE IF NOT EXISTS stream_selections (
             media_path TEXT PRIMARY KEY,
             audio_stream_id INTEGER,
             subtitle_stream_id INTEGER,
             updated_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS downloaded_subtitles (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             media_id TEXT NOT NULL,
             provider TEXT NOT NULL,
             provider_id TEXT NOT NULL,
             language TEXT NOT NULL,
             format TEXT NOT NULL,
             release TEXT NOT NULL DEFAULT '',
             score REAL NOT NULL DEFAULT 0,
             hearing_impaired INTEGER NOT NULL DEFAULT 0,
             forced INTEGER NOT NULL DEFAULT 0,
             hash_matched INTEGER NOT NULL DEFAULT 0,
             content_sha256 TEXT NOT NULL,
             storage_path TEXT,
             stream_id INTEGER NOT NULL UNIQUE,
             timing_scale REAL NOT NULL DEFAULT 1,
             timing_offset_ms INTEGER NOT NULL DEFAULT 0,
             created_at INTEGER NOT NULL,
             UNIQUE(media_id, provider, provider_id)
         );
         CREATE INDEX IF NOT EXISTS idx_downloaded_subtitles_media
             ON downloaded_subtitles(media_id);
         CREATE TABLE IF NOT EXISTS subtitle_search_state (
             media_id TEXT PRIMARY KEY,
             modified INTEGER NOT NULL,
             searched_at INTEGER NOT NULL,
             found INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS playback_preferences (
             key TEXT PRIMARY KEY,
             value TEXT NOT NULL,
             updated_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS media_facts (
             path TEXT PRIMARY KEY,
             size INTEGER NOT NULL,
             modified INTEGER NOT NULL,
             kind TEXT NOT NULL,
             payload TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS marker_sidecar_state (
             path TEXT PRIMARY KEY,
             modified_ns INTEGER NOT NULL,
             len INTEGER NOT NULL,
             updated_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS marker_migration (
             key TEXT PRIMARY KEY,
             completed_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS library_groups (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             name TEXT NOT NULL UNIQUE,
             kind TEXT NOT NULL DEFAULT 'other',
             added_at INTEGER NOT NULL,
             scanned_at INTEGER NOT NULL DEFAULT 0,
             updated_at INTEGER NOT NULL DEFAULT 0,
             abs_id TEXT
         );
         CREATE TABLE IF NOT EXISTS library_catalog_state (
             id INTEGER PRIMARY KEY CHECK (id = 1),
             updated_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS library_folders (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             library_id INTEGER NOT NULL REFERENCES library_groups(id) ON DELETE CASCADE,
             path TEXT NOT NULL UNIQUE,
             added_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS playlists (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             title TEXT NOT NULL,
             playlist_type TEXT NOT NULL,
             smart INTEGER NOT NULL DEFAULT 0,
             added_at INTEGER NOT NULL,
             updated_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS playlist_items (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             playlist_id INTEGER NOT NULL,
             media_key TEXT NOT NULL,
             position INTEGER NOT NULL,
             added_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS collections (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             title TEXT NOT NULL,
             section_id INTEGER NOT NULL,
             added_at INTEGER NOT NULL,
             updated_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS collection_items (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             collection_id INTEGER NOT NULL,
             media_key TEXT NOT NULL,
             position INTEGER NOT NULL,
             added_at INTEGER NOT NULL
         );
         CREATE UNIQUE INDEX IF NOT EXISTS collection_items_collection_media
             ON collection_items(collection_id, media_key);
         CREATE TABLE IF NOT EXISTS abs_collections (
             id TEXT PRIMARY KEY,
             library_id TEXT NOT NULL,
             name TEXT NOT NULL,
             description TEXT NOT NULL DEFAULT '',
             created_at INTEGER NOT NULL,
             updated_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS abs_collection_items (
             collection_id TEXT NOT NULL,
             item_id TEXT NOT NULL,
             position INTEGER NOT NULL,
             added_at INTEGER NOT NULL,
             PRIMARY KEY (collection_id, item_id)
         );
         CREATE TABLE IF NOT EXISTS abs_playlists (
             id TEXT PRIMARY KEY,
             library_id TEXT NOT NULL,
             user_id TEXT NOT NULL,
             name TEXT NOT NULL,
             description TEXT NOT NULL DEFAULT '',
             created_at INTEGER NOT NULL,
             updated_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS abs_playlist_items (
             playlist_id TEXT NOT NULL,
             item_id TEXT NOT NULL,
             position INTEGER NOT NULL,
             added_at INTEGER NOT NULL,
             PRIMARY KEY (playlist_id, item_id)
         );
         CREATE TABLE IF NOT EXISTS abs_playback_sessions (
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
         CREATE TABLE IF NOT EXISTS abs_bookmarks (
             id TEXT PRIMARY KEY,
             user_id TEXT NOT NULL,
             item_id TEXT NOT NULL,
             time REAL NOT NULL,
             title TEXT NOT NULL,
             created_at INTEGER NOT NULL,
             updated_at INTEGER NOT NULL,
             UNIQUE (user_id, item_id, time)
         );
         CREATE TABLE IF NOT EXISTS abs_hidden_series (
             user_id TEXT NOT NULL,
             series_id TEXT NOT NULL,
             PRIMARY KEY (user_id, series_id)
         );
         CREATE TABLE IF NOT EXISTS image_info (
             media_key TEXT PRIMARY KEY,
             width INTEGER NOT NULL DEFAULT 0,
             height INTEGER NOT NULL DEFAULT 0,
             taken_at INTEGER NOT NULL DEFAULT 0,
             checksum TEXT NOT NULL DEFAULT '',
             indexed_at INTEGER NOT NULL DEFAULT 0,
             file_size INTEGER NOT NULL DEFAULT 0,
             modified INTEGER NOT NULL DEFAULT 0,
             exif TEXT
         );
         CREATE TABLE IF NOT EXISTS sync_asset (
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
         CREATE INDEX IF NOT EXISTS idx_sync_asset_update ON sync_asset (update_id);
         CREATE TABLE IF NOT EXISTS sync_asset_audit (
             create_id TEXT NOT NULL,
             asset_id TEXT NOT NULL PRIMARY KEY,
             media_key TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS sync_checkpoint (
             session_id TEXT NOT NULL,
             entity_type TEXT NOT NULL,
             ack TEXT NOT NULL,
             PRIMARY KEY (session_id, entity_type)
         );
         CREATE TABLE IF NOT EXISTS immich_sessions (
             session_id TEXT PRIMARY KEY,
             token_hash TEXT NOT NULL UNIQUE,
             email TEXT NOT NULL,
             device_model TEXT,
             device_type TEXT,
             created_at INTEGER NOT NULL,
             last_seen INTEGER NOT NULL
         );",
    )?;
    markers::ensure_marker_schema(&connection)?;
    // The MCP audit trail gained a token name after it shipped. Existing
    // databases keep their rows; the column defaults to empty for them.
    let _ = connection.execute(
        "ALTER TABLE mcp_audit ADD COLUMN token_name TEXT NOT NULL DEFAULT ''",
        [],
    );
    // Databases created before the EXIF column: `ALTER TABLE ... ADD COLUMN`
    // errors on a fresh schema that already has the column, so the failure is
    // expected and ignored there.
    let _ = connection.execute("ALTER TABLE image_info ADD COLUMN exif TEXT", []);
    // Downloaded subtitles stored beside the media file record the sidecar
    // they wrote; config-storage records leave it NULL.
    let _ = connection.execute("ALTER TABLE downloaded_subtitles ADD COLUMN storage_path TEXT", []);
    // Chapter markers joined the duration cache after it shipped. SQLite only
    // reports an error when the column already exists; ignore it then.
    let _ = connection.execute("ALTER TABLE audio_durations ADD COLUMN chapters TEXT", []);
    // ABS library ids were added after `library_groups` shipped. The id is
    // assigned once (see the audiobook catalog) so renaming a library does not
    // invalidate clients that stored it.
    let _ = connection.execute("ALTER TABLE library_groups ADD COLUMN abs_id TEXT", []);
    // Removing a book from Continue Reading shipped after the progress table:
    // add the flag for existing databases (created earlier without it).
    let _ = connection.execute(
        "ALTER TABLE book_reading_progress ADD COLUMN hidden_from_continue INTEGER NOT NULL DEFAULT 0",
        [],
    );
    // Reading locators joined the shared progress index when books moved onto
    // it (@rules.harbinger.media_progress_portable). `ALTER TABLE ... ADD
    // COLUMN` errors when the column already exists; ignoring that keeps
    // fresh schemas working.
    let _ = connection.execute("ALTER TABLE watch_progress ADD COLUMN chapter INTEGER", []);
    let _ = connection.execute("ALTER TABLE watch_progress ADD COLUMN char_offset INTEGER", []);
    let _ = connection.execute("ALTER TABLE watch_progress ADD COLUMN offset_ratio REAL", []);
    let _ = connection.execute("ALTER TABLE watch_progress ADD COLUMN percent REAL", []);
    // The owner's Plex username arrives in the claim exchange answer (rex
    // reads `username` from the exchange root); persist it so `/` and
    // `/media/providers` report `myPlexUsername` for a claimed server.
    let _ = connection.execute(
        "ALTER TABLE server_identity ADD COLUMN plex_owner_name TEXT",
        [],
    );
    // The account's feature UUIDs are fetched at claim time (rex's
    // `fetch_features`) and merged into the `ownerFeatures` string Plex Web
    // reads on `/` and `/media/providers`.
    let _ = connection.execute(
        "ALTER TABLE server_identity ADD COLUMN plex_owner_features TEXT",
        [],
    );
    // One-time: fold the old audiobook-only `audio_durations` cache into the
    // unified `media_facts` table and retire it, so every media kind shares one
    // derived-data cache (@rules.harbinger.dry). A no-op once the table is gone.
    migrate_audio_durations_to_media_facts(&connection)?;
    // One-time: fold `book_reading_progress` into the shared `watch_progress`
    // index and retire the book-only table, so every kind shares one progress
    // mechanism (@rules.harbinger.media_progress_portable). A no-op once gone.
    migrate_book_progress_to_watch_progress(&connection)?;

    connection.execute(
        "INSERT OR IGNORE INTO library_catalog_state (id, updated_at) VALUES (1, strftime('%s', 'now'))",
        [],
    )?;
    let machine_identifier = connection
        .query_row(
            "SELECT machine_identifier FROM server_identity WHERE id = 1",
            [],
            |row| row.get::<_, String>(0),
        )
        .or_else(|error| {
            if !matches!(error, rusqlite::Error::QueryReturnedNoRows) {
                return Err(error);
            }
            let timestamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
            let generated =
                plex_machine_identifier(&format!("harbinger-{:x}", timestamp.as_nanos()));
            connection.execute(
                "INSERT INTO server_identity (id, machine_identifier, server_name) VALUES (1, ?1, 'harbinger')",
                [&generated],
            )?;
            Ok(generated)
        })?;
    Ok((connection, machine_identifier))
}

pub(crate) const LIBRARY_KINDS: &[(&str, &str, &str)] = &[
    ("movie", "Movies", "🎬"),
    ("tv", "TV Shows", "📺"),
    ("images", "Images", "🖼️"),
    ("audiobooks", "Audiobooks", "🎧"),
    ("books", "Books", "📚"),
    ("other", "Other", "📁"),
];

pub(crate) fn is_valid_library_kind(kind: &str) -> bool {
    LIBRARY_KINDS.iter().any(|(value, _, _)| *value == kind)
}

pub(crate) fn is_metadata_library(kind: &str) -> bool {
    matches!(kind, "movie" | "tv")
}

pub(crate) fn is_audiobook_library(kind: &str) -> bool {
    kind == "audiobooks"
}

pub(crate) fn is_book_library(kind: &str) -> bool {
    kind == "books"
}

fn library_kind_label(kind: &str) -> &str {
    LIBRARY_KINDS
        .iter()
        .find(|(value, _, _)| *value == kind)
        .map(|(_, label, _)| *label)
        .unwrap_or("Other")
}

fn library_kind_emoji(kind: &str) -> &'static str {
    LIBRARY_KINDS
        .iter()
        .find(|(value, _, _)| *value == kind)
        .map(|(_, _, emoji)| *emoji)
        .unwrap_or("🎬")
}

fn library_kind_glyph(kind: &str) -> &'static str {
    match kind {
        "tv" => {
            r#"<svg class="sidebar-icon-svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2" y="7" width="20" height="15" rx="2" ry="2"/><polyline points="17 2 12 7 7 2"/></svg>"#
        }
        "images" => {
            r#"<svg class="sidebar-icon-svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="3" width="18" height="18" rx="2" ry="2"/><circle cx="8.5" cy="8.5" r="1.5"/><polyline points="21 15 16 10 5 21"/></svg>"#
        }
        "audiobooks" => {
            r#"<svg class="sidebar-icon-svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 18v-6a9 9 0 0 1 18 0v6"/><path d="M21 19a2 2 0 0 1-2 2h-1a2 2 0 0 1-2-2v-3a2 2 0 0 1 2-2h3zM3 19a2 2 0 0 0 2 2h1a2 2 0 0 0 2-2v-3a2 2 0 0 0-2-2H3z"/></svg>"#
        }
        "books" => {
            r#"<svg class="sidebar-icon-svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20"/><path d="M6.5 2H20v20H6.5A2.5 2.5 0 0 1 4 19.5v-15A2.5 2.5 0 0 1 6.5 2z"/></svg>"#
        }
        _ => {
            r#"<svg class="sidebar-icon-svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2" y="2" width="20" height="20" rx="2.18" ry="2.18"/><line x1="7" y1="2" x2="7" y2="22"/><line x1="17" y1="2" x2="17" y2="22"/><line x1="2" y1="12" x2="22" y2="12"/></svg>"#
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct LibraryFolderForm {
    pub(crate) library_id: i64,
    pub(crate) path: String,
}

#[derive(Deserialize)]
pub(crate) struct RemoveLibraryFolderForm {
    pub(crate) library_id: usize,
    pub(crate) folder_index: usize,
    pub(crate) path: String,
}

#[derive(Deserialize)]
pub(crate) struct EditLibraryFolderForm {
    pub(crate) library_id: usize,
    pub(crate) folder_index: usize,
    pub(crate) old_path: String,
    pub(crate) new_path: String,
}

#[derive(Deserialize)]
pub(crate) struct LibraryDisplayForm {
    pub(crate) library_id: usize,
    pub(crate) show_recently_added: Option<String>,
    pub(crate) show_continue_watching: Option<String>,
}

#[derive(Deserialize)]
struct RenameLibraryForm {
    name: String,
}

#[derive(Deserialize)]
pub(crate) struct LibrarySettingsForm {
    pub(crate) name: String,
    #[serde(rename = "kind")]
    pub(crate) library_type: Option<String>,
    pub(crate) enabled: Option<String>,
    pub(crate) scan_enabled: Option<String>,
    pub(crate) scan_interval_value: u32,
    pub(crate) scan_interval_unit: String,
    pub(crate) show_recently_added: Option<String>,
    pub(crate) show_continue_watching: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct LibraryScanSettingsForm {
    pub(crate) library_id: usize,
    pub(crate) scan_enabled: Option<String>,
    pub(crate) scan_interval_value: u32,
    pub(crate) scan_interval_unit: String,
}

#[derive(Deserialize)]
pub(crate) struct PreferencesForm {
    pub(crate) metadata_storage: Option<String>,
    pub(crate) tmdb_bearer_token: Option<String>,
    pub(crate) copy_existing: Option<bool>,
}

#[derive(Deserialize)]
pub(crate) struct ServerNameForm {
    pub(crate) server_name: String,
}

#[derive(Deserialize, Default)]
pub(crate) struct ScanQuery {
    pub(crate) force: Option<bool>,
    pub(crate) path: Option<String>,
    pub(crate) refresh: Option<bool>,
    pub(crate) assets_only: Option<bool>,
    /// Set by the server-side callers that invoke a scan in-process: true when
    /// the user initiated the scan (settings route), false for the automatic
    /// scheduler. HTTP clients never send this parameter.
    #[serde(default)]
    pub(crate) manual: Option<bool>,
}

#[derive(Deserialize)]
pub(crate) struct TvMatchSearchQuery {
    pub(crate) library: usize,
    pub(crate) path: String,
    pub(crate) query: String,
}

#[derive(Deserialize)]
pub(crate) struct TvMatchSelection {
    pub(crate) library: usize,
    pub(crate) path: String,
    pub(crate) tmdb_id: i64,
}

#[derive(Deserialize)]
pub(crate) struct MediaScanForm {
    pub(crate) path: String,
    pub(crate) library: Option<usize>,
    pub(crate) title: String,
}

#[derive(Deserialize, Default)]
pub(crate) struct BrowseQuery {
    pub(crate) path: Option<String>,
}

// Every player-facing request addresses its media item by the same 7-char id
// as `/?id=` and `/web/stream?id=` — never by `library`/`folder`/`path`
// (@rules.harbinger.media_artwork_ids).
#[derive(Deserialize)]
pub(crate) struct ProgressQuery {
    pub(crate) id: String,
}

#[derive(Deserialize)]
pub(crate) struct ProgressUpdate {
    pub(crate) id: String,
    pub(crate) position_ms: i64,
    pub(crate) duration_ms: Option<i64>,
    pub(crate) watched: bool,
}

#[derive(Deserialize)]
pub(crate) struct WebTranslationStopRequest {
    pub(crate) id: String,
}

#[derive(Deserialize)]
pub(crate) struct WebSubtitleSelectionUpdate {
    pub(crate) id: String,
    pub(crate) stream_id: u64,
}

#[derive(Deserialize)]
pub(crate) struct WebAudioSelectionUpdate {
    pub(crate) id: String,
    pub(crate) stream_id: u64,
}

#[derive(Deserialize)]
pub(crate) struct WebSubtitleSelectionQuery {
    pub(crate) id: String,
}

#[derive(Deserialize)]
pub(crate) struct WebTranslatedSubtitleRequest {
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) stream_id: u64,
    #[serde(default)]
    pub(crate) source_language: Option<String>,
    #[serde(default)]
    pub(crate) source_cues: Vec<BrowserSubtitleCue>,
    #[serde(default)]
    #[allow(dead_code)]
    pub(crate) source_key: Option<String>,
    pub(crate) first_language: String,
    pub(crate) second_language: String,
    /// Keep only the second language instead of a bilingual pair.
    #[serde(default)]
    pub(crate) single_language: bool,
    #[serde(default)]
    pub(crate) prepared: bool,
}

#[derive(Deserialize)]
pub(crate) struct WebTranslationProgressRequest {
    pub(crate) id: String,
    #[serde(default)]
    pub(crate) stream_id: u64,
    pub(crate) first_language: String,
    pub(crate) second_language: String,
    #[serde(default)]
    pub(crate) single_language: bool,
    #[serde(default)]
    pub(crate) source_key: Option<String>,
    #[serde(default)]
    pub(crate) total_cues: Option<usize>,
}

#[derive(Serialize, Deserialize)]
struct SubtitleSourceMarker {
    fingerprint: String,
    source_key: Option<String>,
    #[serde(default)]
    total_cues: Option<usize>,
}

#[derive(Deserialize)]
pub(crate) struct BrowserSubtitleCue {
    start_ms: f64,
    end_ms: f64,
    text: String,
}

fn browser_cues_to_srt(cues: &[BrowserSubtitleCue]) -> Result<String, String> {
    if cues.len() > 20_000 {
        return Err("Subtitle track contains too many cues".to_owned());
    }
    let mut normalized = Vec::with_capacity(cues.len());
    for cue in cues {
        if !cue.start_ms.is_finite()
            || !cue.end_ms.is_finite()
            || cue.start_ms < 0.0
            || cue.end_ms <= cue.start_ms
            || cue.text.is_empty()
        {
            return Err("Embedded subtitle cue data is invalid".to_owned());
        }
        if cue.text.len() > 16_384 {
            return Err("Embedded subtitle cue is too large".to_owned());
        }
        normalized.push((
            cue.start_ms.round() as u64,
            cue.end_ms.round() as u64,
            cue.text.clone(),
        ));
    }
    Ok(cues_to_srt(&normalized))
}

fn subtitle_source_marker_path(path: &std::path::Path) -> PathBuf {
    let file_name = path.file_name().unwrap_or_default().to_string_lossy();
    path.with_file_name(format!(".{file_name}.source.json"))
}

fn subtitle_translation_fingerprint(
    media: &Media,
    contents: &str,
    source_language: &str,
    source_format: &str,
    first: &str,
    second: &str,
    _source_key: Option<&str>,
) -> Result<String, String> {
    let translation_input = match source_format.to_ascii_lowercase().as_str() {
        "srt" | "vtt" => contents.to_owned(),
        "ass" => ass_to_vtt(contents),
        _ => return Err("This subtitle format cannot be translated".to_owned()),
    };
    let cues = subtitles::parse_subtitles(&translation_input)?;
    let mut normalized_source = String::new();
    for cue in cues {
        normalized_source.push_str(&cue.start.replace(',', "."));
        normalized_source.push_str(" --> ");
        normalized_source.push_str(&cue.end.replace(',', "."));
        normalized_source.push('\n');
        normalized_source.push_str(cue.text.trim());
        normalized_source.push_str("\n\n");
    }
    let mut hash = Sha256::new();
    hash.update(&media.id);
    hash.update(normalized_source);
    hash.update(source_language.as_bytes());
    hash.update(first.as_bytes());
    hash.update(second.as_bytes());
    Ok(hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

pub(crate) async fn subtitle_marker_total_cues(artifact_path: &std::path::Path) -> Option<usize> {
    let contents = tokio::fs::read_to_string(subtitle_source_marker_path(artifact_path))
        .await
        .ok()?;
    serde_json::from_str::<SubtitleSourceMarker>(&contents)
        .ok()
        .and_then(|marker| marker.total_cues)
}

async fn subtitle_source_marker_matches(
    artifact_path: &std::path::Path,
    fingerprint: &str,
    _source_key: Option<&str>,
) -> bool {
    let marker_path = subtitle_source_marker_path(artifact_path);
    let Ok(contents) = tokio::fs::read_to_string(marker_path).await else {
        return false;
    };
    let Ok(marker) = serde_json::from_str::<SubtitleSourceMarker>(&contents) else {
        return false;
    };
    marker.fingerprint == fingerprint
}

async fn subtitle_marker_source_matches(
    artifact_path: &std::path::Path,
    source_key: Option<&str>,
) -> bool {
    let marker_path = subtitle_source_marker_path(artifact_path);
    let Ok(contents) = tokio::fs::read_to_string(marker_path).await else {
        return false;
    };
    serde_json::from_str::<SubtitleSourceMarker>(&contents)
        .is_ok_and(|marker| marker.source_key.as_deref() == source_key)
}

async fn write_subtitle_source_marker(
    artifact_path: &std::path::Path,
    fingerprint: &str,
    source_key: Option<&str>,
    total_cues: Option<usize>,
) -> Result<(), String> {
    let marker_path = subtitle_source_marker_path(artifact_path);
    let total_cues = match total_cues {
        Some(total_cues) => Some(total_cues),
        None => tokio::fs::read_to_string(&marker_path)
            .await
            .ok()
            .and_then(|contents| serde_json::from_str::<SubtitleSourceMarker>(&contents).ok())
            .and_then(|marker| marker.total_cues),
    };
    let temporary_path = PathBuf::from(format!("{}.tmp", marker_path.to_string_lossy()));
    let contents = serde_json::to_vec(&SubtitleSourceMarker {
        fingerprint: fingerprint.to_owned(),
        source_key: source_key.map(str::to_owned),
        total_cues,
    })
    .map_err(|_| "Could not encode subtitle source metadata".to_owned())?;
    tokio::fs::write(&temporary_path, contents)
        .await
        .map_err(|_| "Could not write subtitle source metadata".to_owned())?;
    tokio::fs::rename(&temporary_path, &marker_path)
        .await
        .map_err(|_| "Could not save subtitle source metadata".to_owned())
}

async fn prepare_translation_checkpoint(
    checkpoint_path: &std::path::Path,
    translation_input: &str,
    fingerprint: &str,
    source_key: Option<&str>,
) -> Result<(), String> {
    let total_cues = subtitles::parse_subtitles(translation_input)
        .ok()
        .map(|cues| cues.len());
    if subtitle_source_marker_matches(checkpoint_path, fingerprint, source_key).await {
        write_subtitle_source_marker(checkpoint_path, fingerprint, source_key, total_cues).await?;
        return Ok(());
    }
    let has_checkpoint = tokio::fs::metadata(checkpoint_path).await.is_ok();
    let has_marker = tokio::fs::metadata(subtitle_source_marker_path(checkpoint_path))
        .await
        .is_ok();
    let has_generating_placeholder = tokio::fs::read_to_string(checkpoint_path)
        .await
        .ok()
        .filter(|contents| contents.contains(BILINGUAL_GENERATING_NOTICE))
        .is_some_and(|contents| {
            let without_notice = contents
                .replace("\r\n", "\n")
                .split("\n\n")
                .filter(|block| !block.contains(BILINGUAL_GENERATING_NOTICE))
                .collect::<Vec<_>>()
                .join("\n\n");
            subtitles::parse_subtitles(&without_notice).map_or(true, |cues| cues.is_empty())
        });
    let keep_legacy_checkpoint = has_checkpoint
        && ((!has_marker
            && subtitles::staged_vtt_matches_source(checkpoint_path, translation_input).await)
            || has_generating_placeholder);
    if has_checkpoint && !keep_legacy_checkpoint {
        tokio::fs::write(checkpoint_path, "WEBVTT\n\n")
            .await
            .map_err(|_| "Could not reset the subtitle checkpoint for this source".to_owned())?;
        info!("subtitle checkpoint belongs to a different source; restarting from the first cue");
    }
    write_subtitle_source_marker(checkpoint_path, fingerprint, source_key, total_cues).await
}

#[cfg(test)]
async fn translate_subtitle_cached(
    state: &AppState,
    media: &Media,
    contents: &str,
    source: &str,
    extension: &str,
    first: &str,
    second: &str,
    single_language: bool,
) -> Result<String, String> {
    translate_subtitle_cached_cancellable(
        state,
        media,
        contents,
        source,
        extension,
        first,
        second,
        single_language,
        None,
        None,
    )
    .await
}

async fn translate_subtitle_cached_cancellable(
    state: &AppState,
    media: &Media,
    contents: &str,
    source: &str,
    extension: &str,
    first: &str,
    second: &str,
    single_language: bool,
    cancellation: Option<Arc<std::sync::atomic::AtomicBool>>,
    source_key: Option<&str>,
) -> Result<String, String> {
    translate_subtitle_cached_with_progress(
        state,
        media,
        contents,
        source,
        extension,
        first,
        second,
        single_language,
        cancellation,
        None,
        source_key,
    )
    .await
}

/// Google's `client=gtx` endpoint returns HTTP 429 when a client advertises
/// `http/1.1` via ALPN. reqwest's rustls backend does that by default; the Ruby
/// translator sends no ALPN. Keep rustls (no OpenSSL dependency for Docker) but
/// send the same ClientHello shape Google accepts.
fn translation_http_client() -> Result<reqwest::Client, String> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().map(|trust| {
        rustls::pki_types::TrustAnchor {
            subject: trust.subject.clone(),
            subject_public_key_info: trust.subject_public_key_info.clone(),
            name_constraints: trust.name_constraints.clone(),
        }
    }));
    let provider = std::sync::Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|_| "Could not initialize Google Translate".to_owned())?
        .with_root_certificates(roots)
        .with_no_client_auth();
    tls.alpn_protocols.clear();
    crate::http::client_builder()
        .use_preconfigured_tls(tls)
        .timeout(Duration::from_secs(45))
        .build()
        .map_err(|_| "Could not initialize Google Translate".to_owned())
}

async fn translate_subtitle_cached_with_progress(
    state: &AppState,
    media: &Media,
    contents: &str,
    source: &str,
    extension: &str,
    first: &str,
    second: &str,
    single_language: bool,
    cancellation: Option<Arc<std::sync::atomic::AtomicBool>>,
    progress: Option<tokio::sync::mpsc::UnboundedSender<String>>,
    source_key: Option<&str>,
) -> Result<String, String> {
    let output_extension = match extension.to_ascii_lowercase().as_str() {
        "srt" | "vtt" | "ass" => extension.to_ascii_lowercase(),
        _ => return Err("This subtitle format cannot be translated".to_owned()),
    };
    let sidecar_path = if single_language {
        configured_single_subtitle_path(state, media, second, &output_extension)
    } else {
        configured_bilingual_subtitle_path(state, media, first, second, &output_extension)
    };
    // A generated file without a source marker predates the marker mechanism.
    // Reuse it when it parses instead of overwriting it.
    if tokio::fs::metadata(&sidecar_path).await.is_ok()
        && tokio::fs::metadata(subtitle_source_marker_path(&sidecar_path))
            .await
            .is_err()
    {
        if let Ok(contents) = tokio::fs::read_to_string(&sidecar_path).await {
            if let Ok(vtt) =
                subtitles::parse_subtitles(&subtitle_to_vtt(&contents, &output_extension))
            {
                if !vtt.is_empty() {
                    return Ok(subtitle_to_vtt(&contents, &output_extension));
                }
            }
        }
    }
    if !single_language {
        // A user's own bilingual sidecar beside the media is an external
        // track; reuse it instead of generating a duplicate in the object
        // directory, and never copy it out of the media folder.
        let external =
            external_bilingual_subtitle_path(media, first, second, &output_extension);
        if let Ok(contents) = tokio::fs::read_to_string(&external).await {
            if let Ok(vtt) =
                subtitles::parse_subtitles(&subtitle_to_vtt(&contents, &output_extension))
            {
                if !vtt.is_empty() {
                    return Ok(subtitle_to_vtt(&contents, &output_extension));
                }
            }
        }
    }
    let translation_input = match extension {
        "srt" | "vtt" => contents.to_owned(),
        "ass" => ass_to_vtt(contents),
        _ => return Err("This subtitle format cannot be translated".to_owned()),
    };
    let sidecar_part_path = if single_language {
        single_checkpoint_path(state, media, second)
    } else {
        let path = configured_bilingual_subtitle_path(state, media, first, second, "vtt");
        PathBuf::from(format!("{}.part", path.to_string_lossy()))
    };
    let fingerprint = subtitle_translation_fingerprint(
        media,
        &translation_input,
        source,
        "vtt",
        first,
        second,
        source_key,
    )?;
    let cache_lock = TRANSLATION_CACHE_LOCKS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .map_err(|_| "Translation cache is unavailable".to_owned())?
        .entry(sidecar_path.to_string_lossy().into_owned())
        .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
        .clone();
    let _cache_guard = cache_lock.lock().await;
    if subtitle_source_marker_matches(&sidecar_path, &fingerprint, source_key).await {
        if let Ok(contents) = tokio::fs::read_to_string(&sidecar_path).await {
            write_subtitle_source_marker(&sidecar_path, &fingerprint, source_key, None).await?;
            cleanup_translation_checkpoint(&sidecar_part_path).await;
            let vtt = subtitle_to_vtt(&contents, &output_extension);
            send_vtt_progress(progress.as_ref(), &vtt)?;
            return Ok(vtt);
        }
    }
    let client = translation_http_client()?;
    if let Some(parent) = sidecar_part_path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|_| "Could not create subtitle checkpoint directory".to_owned())?;
    }
    prepare_translation_checkpoint(
        &sidecar_part_path,
        &translation_input,
        &fingerprint,
        source_key,
    )
    .await?;
    ensure_generating_checkpoint_exists(&sidecar_part_path, &translation_input, false).await;
    let translated = if single_language {
        subtitles::translate_single_resumable_cancellable(
            &client,
            &translation_input,
            source,
            second,
            &sidecar_part_path,
            cancellation.clone(),
            progress,
        )
        .await
    } else if cancellation.is_some() || progress.is_some() {
        subtitles::translate_bilingual_resumable_cancellable(
            &client,
            &translation_input,
            source,
            first,
            second,
            &sidecar_part_path,
            cancellation.clone(),
            progress,
        )
        .await
    } else {
        subtitles::translate_bilingual_resumable(
            &client,
            &translation_input,
            source,
            first,
            second,
            &sidecar_part_path,
        )
        .await
    };
    let vtt = match translated {
        Ok(vtt) => vtt,
        Err(error) => {
            if error.starts_with("Google Translate rate limit (HTTP 429)") {
                record_incomplete_notice(&sidecar_part_path, &translation_input).await;
            }
            return Err(error);
        }
    };
    if cancellation
        .as_ref()
        .is_some_and(|token| token.load(std::sync::atomic::Ordering::Acquire))
    {
        return Err("Bilingual translation stopped with playback".to_owned());
    }
    finalize_bilingual_translation(&sidecar_path, &sidecar_part_path, &vtt, &output_extension)
        .await?;
    write_subtitle_source_marker(&sidecar_path, &fingerprint, source_key, None).await?;
    Ok(vtt)
}

fn send_vtt_progress(
    progress: Option<&tokio::sync::mpsc::UnboundedSender<String>>,
    vtt: &str,
) -> Result<(), String> {
    let Some(progress) = progress else {
        return Ok(());
    };
    for cue in subtitles::parse_subtitles(vtt)? {
        progress
            .send(format!(
                "{} --> {}\n{}\n\n",
                cue.start.replace(',', "."),
                cue.end.replace(',', "."),
                cue.text
            ))
            .map_err(|_| "Bilingual subtitle stream closed".to_owned())?;
    }
    Ok(())
}

async fn finalize_bilingual_translation(
    sidecar_path: &std::path::Path,
    checkpoint_path: &std::path::Path,
    vtt: &str,
    extension: &str,
) -> Result<(), String> {
    save_bilingual_sidecar(sidecar_path, vtt, extension).await?;
    cleanup_translation_checkpoint(checkpoint_path).await;
    Ok(())
}

async fn cleanup_translation_checkpoint(path: &std::path::Path) {
    for artifact in [path.to_path_buf(), subtitle_source_marker_path(path)] {
        if let Err(error) = tokio::fs::remove_file(&artifact).await {
            if error.kind() != std::io::ErrorKind::NotFound {
                warn!(path = %artifact.display(), error = %error, "could not remove completed subtitle checkpoint metadata");
            }
        }
    }
}

async fn save_bilingual_sidecar(
    path: &std::path::Path,
    vtt: &str,
    extension: &str,
) -> Result<(), String> {
    let temporary = PathBuf::from(format!("{}.part", path.to_string_lossy()));
    let contents = match extension {
        "srt" => vtt_to_srt(vtt),
        "vtt" => vtt.to_owned(),
        "ass" => vtt_to_ass(vtt),
        _ => return Err("This subtitle format cannot be written".to_owned()),
    };
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|_| "Could not create the subtitle object directory".to_owned())?;
    }
    tokio::fs::write(&temporary, contents)
        .await
        .map_err(|_| "Could not write bilingual subtitle sidecar".to_owned())?;
    tokio::fs::rename(&temporary, path)
        .await
        .map_err(|_| "Could not finalize bilingual subtitle sidecar".to_owned())
}

pub(crate) async fn bilingual_generation_source_stream_id(
    state: &AppState,
    media: &Media,
    translated_stream_id: u64,
) -> Option<u64> {
    if let Some(stream_id) = stored_plex_stream_selection(state, media)
        .and_then(|selection| selection.subtitle_stream_id)
        .filter(|stream_id| *stream_id != 0 && *stream_id != translated_stream_id)
    {
        return Some(stream_id);
    }
    let effective_primary = effective_plex_language_settings(state).3;
    let primary = if effective_primary == "off" {
        state
            .config
            .lock()
            .map(|config| config.subtitle_language_primary.clone())
            .unwrap_or(effective_primary)
    } else {
        effective_primary
    };
    let mut fallback = None;
    for path in external_subtitle_files(&media.path).await {
        if external_subtitle_pair(&media.path, &path).is_some() {
            continue;
        }
        let stream_id = plex_external_subtitle_id(media, &path);
        if external_subtitle_language(&media.path, &path).0 == primary {
            return Some(stream_id);
        }
        fallback.get_or_insert(stream_id);
    }
    if let Some(stream_id) = fallback {
        return Some(stream_id);
    }
    let info = ensure_media_info(state, media).await?;
    let mut fallback = None;
    for track in technical_tracks(&info) {
        if !is_translatable_embedded_track(&track) {
            continue;
        }
        let stream_id = technical_track_id(&track).saturating_add(1);
        if plex_track_language(&track).0 == primary {
            return Some(stream_id);
        }
        fallback.get_or_insert(stream_id);
    }
    fallback
}

fn vtt_time_millis(timestamp: &str) -> Option<u64> {
    let timestamp = timestamp.trim().replace(',', ".");
    let mut parts = timestamp.split(':');
    let first = parts.next()?.parse::<u64>().ok()?;
    let second = parts.next()?;
    let (hours, minutes, seconds) = match parts.next() {
        Some(seconds) => (first, second.parse::<u64>().ok()?, seconds),
        None => (0, first, second),
    };
    if parts.next().is_some() {
        return None;
    }
    let seconds = seconds.parse::<f64>().ok()?;
    Some((hours * 3_600 + minutes * 60) * 1_000 + (seconds * 1_000.0).round() as u64)
}

fn vtt_time_from_millis(total: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        total / 3_600_000,
        (total / 60_000) % 60,
        (total / 1_000) % 60,
        total % 1_000
    )
}

fn vtt_with_notice(vtt: &str, fallback_start: Option<&str>, notice: &str) -> Option<String> {
    let normalized = vtt.replace("\r\n", "\n").replace('\r', "\n");
    let blocks = normalized
        .trim()
        .split("\n\n")
        .filter(|block| {
            !block.contains(BILINGUAL_INCOMPLETE_NOTICE)
                && !block.contains(BILINGUAL_GENERATING_NOTICE)
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    let cues = subtitles::parse_subtitles(&blocks).unwrap_or_default();
    let last_start = cues
        .last()
        .and_then(|cue| vtt_time_millis(&cue.start))
        .or_else(|| fallback_start.and_then(vtt_time_millis))?;
    let mut output = if blocks.is_empty() {
        "WEBVTT".to_owned()
    } else {
        blocks
    };
    output.push_str(&format!(
        "\n\n{} --> 09:00:00.000\n{}\n",
        vtt_time_from_millis(last_start),
        notice
    ));
    Some(output)
}

#[cfg(test)]
fn vtt_with_incomplete_notice(vtt: &str, fallback_start: Option<&str>) -> Option<String> {
    vtt_with_notice(vtt, fallback_start, BILINGUAL_INCOMPLETE_NOTICE)
}

fn vtt_with_generating_notice(vtt: &str, fallback_start: Option<&str>) -> Option<String> {
    vtt_with_notice(vtt, fallback_start, BILINGUAL_GENERATING_NOTICE)
}

async fn record_checkpoint_notice(
    checkpoint_path: &std::path::Path,
    translation_input: &str,
    notice: &str,
) {
    let Ok(vtt) = tokio::fs::read_to_string(checkpoint_path).await else {
        return;
    };
    let fallback_start = subtitles::parse_subtitles(translation_input)
        .ok()
        .and_then(|cues| cues.first().map(|cue| cue.start.clone()));
    if let Some(updated) = vtt_with_notice(&vtt, fallback_start.as_deref(), notice) {
        let _ = tokio::fs::write(checkpoint_path, updated).await;
    }
}

async fn record_incomplete_notice(checkpoint_path: &std::path::Path, translation_input: &str) {
    record_checkpoint_notice(
        checkpoint_path,
        translation_input,
        BILINGUAL_INCOMPLETE_NOTICE,
    )
    .await;
}

async fn ensure_generating_notice(
    checkpoint_path: &std::path::Path,
    _translation_input: &str,
    replace_failure: bool,
) {
    let vtt = tokio::fs::read_to_string(checkpoint_path)
        .await
        .unwrap_or_else(|_| "WEBVTT\n\n".to_owned());
    let without_notices = vtt
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .trim()
        .split("\n\n")
        .filter(|block| {
            !block.contains(BILINGUAL_INCOMPLETE_NOTICE)
                && !block.contains(BILINGUAL_GENERATING_NOTICE)
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    let has_failure_notice = vtt.contains(BILINGUAL_INCOMPLETE_NOTICE);
    let has_generating_notice = vtt.contains(BILINGUAL_GENERATING_NOTICE);
    if has_failure_notice && !replace_failure {
        return;
    }
    if let Ok(cues) = subtitles::parse_subtitles(&without_notices) {
        if !cues.is_empty() {
            if has_generating_notice && !has_failure_notice {
                return;
            }
            if let Some(updated) = vtt_with_generating_notice(&vtt, None) {
                let _ = tokio::fs::write(checkpoint_path, updated).await;
            }
            return;
        }
    }
    if has_generating_notice {
        return;
    }
    if let Some(parent) = checkpoint_path.parent() {
        let _ = tokio::fs::create_dir_all(parent).await;
    }
    let _ = tokio::fs::write(
        checkpoint_path,
        format!(
            "WEBVTT\n\n00:00:00.000 --> 09:00:00.000\n{}\n",
            BILINGUAL_GENERATING_NOTICE
        ),
    )
    .await;
}

async fn ensure_generating_checkpoint_exists(
    checkpoint_path: &std::path::Path,
    translation_input: &str,
    replace_failure: bool,
) {
    if tokio::fs::metadata(checkpoint_path).await.is_ok() {
        ensure_generating_notice(checkpoint_path, translation_input, replace_failure).await;
        return;
    }
    let vtt = format!(
        "WEBVTT\n\n{} --> 09:00:00.000\n{}\n",
        "00:00:00.000", BILINGUAL_GENERATING_NOTICE
    );
    if let Some(parent) = checkpoint_path.parent() {
        let _ = tokio::fs::create_dir_all(parent).await;
    }
    let _ = tokio::fs::write(checkpoint_path, vtt).await;
}

fn bilingual_checkpoint_path(
    state: &AppState,
    media: &Media,
    first: &str,
    second: &str,
) -> PathBuf {
    let path = configured_bilingual_subtitle_path(state, media, first, second, "vtt");
    PathBuf::from(format!("{}.part", path.to_string_lossy()))
}

async fn staged_bilingual_vtt(
    state: &AppState,
    media: &Media,
    first: &str,
    second: &str,
) -> Option<String> {
    tokio::fs::read_to_string(bilingual_checkpoint_path(state, media, first, second))
        .await
        .ok()
}

pub(crate) fn single_checkpoint_path(state: &AppState, media: &Media, language: &str) -> PathBuf {
    let path = configured_single_subtitle_path(state, media, language, "vtt");
    PathBuf::from(format!("{}.part", path.to_string_lossy()))
}

pub(crate) async fn staged_single_vtt(state: &AppState, media: &Media, language: &str) -> Option<String> {
    tokio::fs::read_to_string(single_checkpoint_path(state, media, language))
        .await
        .ok()
}

/// Target languages with a finished single-language translation in config
/// mode. The per-item directory keeps this to one small listing.
pub(crate) async fn generated_single_languages(state: &AppState, media: &Media) -> Vec<String> {
    let Ok(mut entries) = tokio::fs::read_dir(subtitle_object_dir(state, media)).await else {
        return Vec::new();
    };
    let mut languages = Vec::new();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let path = entry.path();
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !matches!(extension.as_str(), "srt" | "vtt" | "ass") {
            continue;
        }
        let Some(language) = path
            .file_stem()
            .and_then(|value| value.to_str())
            .map(|value| value.to_ascii_lowercase())
        else {
            continue;
        };
        if language.len() == 2
            && isolang::Language::from_639_1(&language).is_some()
            && !languages.contains(&language)
        {
            languages.push(language);
        }
    }
    languages.sort();
    languages
}

pub(crate) async fn spawn_bilingual_generation(
    state: &AppState,
    media: &Media,
    first: &str,
    second: &str,
    contents: String,
    source_language: String,
    format: String,
    single_language: bool,
    explicit: bool,
) -> bool {
    let job_key = if single_language {
        format!("{}:single:{}", media.id, second)
    } else {
        bilingual_translation_job_key(media, first, second)
    };
    let Some(cancellation) = start_translation_job(job_key.clone(), media.id.clone(), explicit)
    else {
        return false;
    };
    let checkpoint = if single_language {
        single_checkpoint_path(state, media, second)
    } else {
        bilingual_checkpoint_path(state, media, first, second)
    };
    let translation_input = match format.as_str() {
        "srt" | "vtt" => contents.clone(),
        "ass" => ass_to_vtt(&contents),
        _ => contents.clone(),
    };
    ensure_generating_checkpoint_exists(&checkpoint, &translation_input, true).await;
    let state = state.clone();
    let media = media.clone();
    let first = first.to_owned();
    let second = second.to_owned();
    tokio::spawn(async move {
        let result = translate_subtitle_cached_cancellable(
            &state,
            &media,
            &contents,
            &source_language,
            &format,
            &first,
            &second,
            single_language,
            Some(cancellation),
            None,
        )
        .await;
        finish_translation_job(&job_key);
        match result {
            Ok(_) => info!(
                media = %media.title,
                source_language,
                first_language = %first,
                second_language = %second,
                single_language,
                "subtitle generation completed"
            ),
            Err(error) => warn!(
                media = %media.title,
                source_language,
                first_language = %first,
                second_language = %second,
                single_language,
                error = %error,
                "subtitle generation failed"
            ),
        }
    });
    true
}

pub(crate) async fn start_bilingual_generation_for_plex_selection(
    state: &AppState,
    media: &Media,
    subtitle_stream_id: Option<u64>,
) -> Option<u64> {
    let (enabled, first, second) = configured_bilingual_languages(state);
    let translated_stream_id = plex_translated_subtitle_id(media, &first, &second);
    if !enabled || subtitle_stream_id != Some(translated_stream_id) {
        return None;
    }
    if ["srt", "vtt", "ass"].into_iter().any(|extension| {
        configured_bilingual_subtitle_path(state, media, &first, &second, extension).is_file()
    }) {
        return None;
    }
    let source_stream_id =
        bilingual_generation_source_stream_id(state, media, translated_stream_id).await?;
    let Ok((contents, source_language, source_format)) =
        read_subtitle_source(state, media, source_stream_id).await
    else {
        return None;
    };
    let _ = spawn_bilingual_generation(
        state,
        media,
        &first,
        &second,
        contents,
        source_language,
        source_format,
        false,
        true,
    )
    .await;
    Some(source_stream_id)
}

pub(crate) async fn translated_subtitle_stream_response(
    state: &AppState,
    media: &Media,
    first: &str,
    second: &str,
    requested_format: &str,
) -> Response {
    for extension in ["srt", "vtt", "ass"] {
        let path = configured_bilingual_subtitle_path(state, media, first, second, extension);
        let Ok(contents) = tokio::fs::read_to_string(&path).await else {
            continue;
        };
        let Some((content_type, contents)) =
            external_subtitle_content(&contents, extension, requested_format)
        else {
            return StatusCode::NOT_FOUND.into_response();
        };
        return ([(header::CONTENT_TYPE, content_type)], contents).into_response();
    }
    let translated_stream_id = plex_translated_subtitle_id(media, first, second);
    let Some(source_stream_id) =
        bilingual_generation_source_stream_id(state, media, translated_stream_id).await
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok((contents, source_language, source_format)) =
        read_subtitle_source(state, media, source_stream_id).await
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let translation_input = match source_format.as_str() {
        "srt" | "vtt" => contents.clone(),
        "ass" => ass_to_vtt(&contents),
        _ => contents.clone(),
    };
    let checkpoint = bilingual_checkpoint_path(state, media, first, second);
    ensure_generating_checkpoint_exists(&checkpoint, &translation_input, true).await;
    let translated_stream_id = plex_translated_subtitle_id(media, first, second);
    if stored_plex_stream_selection(state, media).and_then(|selection| selection.subtitle_stream_id)
        == Some(translated_stream_id)
    {
        let _ = spawn_bilingual_generation(
            state,
            media,
            first,
            second,
            contents,
            source_language,
            source_format,
            false,
            false,
        )
        .await;
    }
    let staged = staged_bilingual_vtt(state, media, first, second)
        .await
        .unwrap_or_default();
    let Some((content_type, body)) = external_subtitle_content(&staged, "vtt", requested_format)
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body,
    )
        .into_response()
}

#[cfg(test)]
async fn staged_subtitle_preview<F, Fut>(
    final_path: &std::path::Path,
    checkpoint_path: &std::path::Path,
    media_id: &str,
    job_key: String,
    explicit: bool,
    allow_final: bool,
    allow_checkpoint: bool,
    background_job: F,
) -> String
where
    F: FnOnce(Arc<std::sync::atomic::AtomicBool>) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    if let Some(cancellation) =
        start_translation_job(job_key.clone(), media_id.to_owned(), explicit)
    {
        tokio::spawn(async move {
            background_job(cancellation).await;
            finish_translation_job(&job_key);
        });
    }

    if allow_final {
        if let Ok(contents) = tokio::fs::read_to_string(final_path).await {
            let extension = final_path
                .extension()
                .and_then(|extension| extension.to_str())
                .unwrap_or("srt");
            return subtitle_to_vtt(&contents, extension);
        }
    }
    let mut preview = if allow_checkpoint {
        tokio::fs::read_to_string(checkpoint_path)
            .await
            .unwrap_or_else(|_| "WEBVTT\n\n".to_owned())
    } else {
        "WEBVTT\n\n".to_owned()
    };
    for _ in 0..30 {
        if subtitles::parse_subtitles(&preview).is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
        if let Ok(contents) = tokio::fs::read_to_string(&checkpoint_path).await {
            preview = contents;
        }
    }
    preview
}

#[derive(Deserialize)]
pub(crate) struct WebWatchActionUpdate {
    pub(crate) id: String,
    pub(crate) action: String,
    pub(crate) scope: Option<String>,
}

fn stream_selection_media_key(media: &Media) -> String {
    media.path.to_string_lossy().to_string()
}

pub(crate) fn stored_plex_stream_selection(
    state: &AppState,
    media: &Media,
) -> Option<PlexStreamSelection> {
    if let Some(selection) = state
        .plex_stream_selections
        .lock()
        .ok()
        .and_then(|selections| selections.get(&plex_part_id(media)).copied())
    {
        return Some(selection);
    }
    let connection = state.db.lock().ok()?;
    let mut statement = connection
        .prepare(
            "SELECT audio_stream_id, subtitle_stream_id FROM stream_selections WHERE media_path = ?1",
        )
        .ok()?;
    let mut rows = statement
        .query_map([stream_selection_media_key(media)], |row| {
            Ok(PlexStreamSelection {
                audio_stream_id: row.get(0)?,
                subtitle_stream_id: row.get(1)?,
            })
        })
        .ok()?;
    rows.next().and_then(Result::ok)
}

pub(crate) fn save_plex_stream_selection(
    state: &AppState,
    media: &Media,
    selection: PlexStreamSelection,
) {
    if let Ok(mut selections) = state.plex_stream_selections.lock() {
        selections.insert(plex_part_id(media), selection);
    }
    if let Ok(connection) = state.db.lock() {
        let _ = connection.execute(
            "INSERT INTO stream_selections (media_path, audio_stream_id, subtitle_stream_id, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(media_path) DO UPDATE SET
                 audio_stream_id = excluded.audio_stream_id,
                 subtitle_stream_id = excluded.subtitle_stream_id,
                 updated_at = excluded.updated_at",
            params![
                stream_selection_media_key(media),
                selection.audio_stream_id,
                selection.subtitle_stream_id,
                crate::clock::now_seconds()
            ],
        );
    }
}

pub(crate) fn selected_web_subtitle_stream_id(
    state: &AppState,
    media: &Media,
    subtitles: &[SubtitleTrack],
) -> u64 {
    if let Some(stream_id) = stored_plex_stream_selection(state, media)
        .and_then(|selection| selection.subtitle_stream_id)
    {
        if stream_id == 0
            || subtitles
                .iter()
                .any(|track| track.stream_id == stream_id && !track.pending_bilingual)
        {
            return stream_id;
        }
    }
    let effective_primary = effective_plex_language_settings(state).3;
    let primary = if effective_primary == "off" {
        state
            .config
            .lock()
            .map(|config| config.subtitle_language_primary.clone())
            .unwrap_or(effective_primary)
    } else {
        effective_primary
    };
    if primary == "off" {
        return 0;
    }
    if let Some(track) = subtitles
        .iter()
        .find(|track| track.bilingual && !track.pending_bilingual)
    {
        return track.stream_id;
    }
    subtitles
        .iter()
        .find(|track| track.language.as_deref() == Some(primary.as_str()))
        .map(|track| track.stream_id)
        .unwrap_or_default()
}

fn find_plex_device_id(body: &str, machine_identifier: &str) -> Option<String> {
    body.split("<Device")
        .skip(1)
        .find(|device| {
            xml_attribute(device, "clientIdentifier").as_deref() == Some(machine_identifier)
        })
        .and_then(|device| xml_attribute(device, "id"))
}

pub(crate) fn xml_attribute(value: &str, name: &str) -> Option<String> {
    let marker = format!("{name}=\"");
    let start = value.find(&marker)? + marker.len();
    let end = value[start..].find('\"')? + start;
    Some(value[start..end].to_owned())
}

pub(crate) async fn claim_and_publish_plex_server(
    state: &AppState,
    account_token: &str,
) -> Result<(String, bool, Option<String>), String> {
    let configured_server_name = server_name(state);
    let client = crate::http::client_builder()
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|error| format!("could not initialize Plex server claim: {error}"))?;
    let claim_response = client
        .get(endpoint("https://plex.tv/api/claim/token.json").as_str())
        .header("Accept", "application/json")
        .header("X-Plex-Product", "Plex Media Server")
        .header("X-Plex-Version", crate::plex::PMS_VERSION)
        .header("X-Plex-Platform", "MacOSX")
        .header("X-Plex-Platform-Version", std::env::consts::ARCH)
        .header("X-Plex-Device-Name", &configured_server_name)
        .header("X-Plex-Device", "MacOSX")
        .header("X-Plex-Provides", "server")
        .header(
            "X-Plex-Client-Identifier",
            state.machine_identifier.as_ref(),
        )
        .header("X-Plex-Token", account_token)
        .send()
        .await
        .map_err(|error| format!("could not request a Plex claim token: {error}"))?
        .error_for_status()
        .map_err(|error| format!("Plex rejected the claim-token request: {error}"))?;
    let claim = claim_response
        .json::<PlexClaimTokenResponse>()
        .await
        .map_err(|error| format!("Plex returned an invalid claim token: {error}"))?;
    if !claim.token.starts_with("claim-") {
        return Err("Plex returned an invalid claim token".to_owned());
    }
    redeem_plex_claim_code(state, &client, &claim.token).await
}

/// Redeem a claim code with plex.tv, then register and publish the server.
///
/// A Plex client claiming a server first obtains a claim code bound to the
/// client's signed-in account and POSTs it to `/myplex/claim`; redeeming
/// that code is what associates this server with the account on plex.tv.
/// A real PMS redeems the token it is handed (measured in rex's `do_claim`),
/// so a client-supplied code is exchanged directly instead of being
/// replaced with a self-issued one: the self-issued claim leaves the server
/// unclaimed in the client's account even though the exchange succeeds.
pub(crate) async fn redeem_plex_claim_code(
    state: &AppState,
    client: &reqwest::Client,
    claim_token: &str,
) -> Result<(String, bool, Option<String>), String> {
    let configured_server_name = server_name(state);
    let exchange_response = client
        .post(endpoint("https://plex.tv/api/claim/exchange").as_str())
        .query(&[("token", claim_token)])
        .header("Accept", "application/xml")
        .header("X-Plex-Product", "Plex Media Server")
        .header("X-Plex-Version", crate::plex::PMS_VERSION)
        .header("X-Plex-Platform", "MacOSX")
        .header("X-Plex-Platform-Version", std::env::consts::ARCH)
        .header("X-Plex-Device-Name", &configured_server_name)
        .header("X-Plex-Device", "MacOSX")
        .header("X-Plex-Provides", "server")
        .header(
            "X-Plex-Client-Identifier",
            state.machine_identifier.as_ref(),
        )
        .send()
        .await
        .map_err(|error| format!("could not exchange the Plex claim token: {error}"))?
        .error_for_status()
        .map_err(|error| format!("Plex rejected the server claim: {error}"))?;
    let exchange_body = exchange_response
        .text()
        .await
        .map_err(|error| format!("could not read the Plex claim response: {error}"))?;
    let server_token = extract_xml_token(&exchange_body)
        .ok_or_else(|| "Plex claim response did not contain a server token".to_owned())?;
    // rex reads `username` from the exchange answer's root and persists it
    // with the token; `/` and `/media/providers` report it as
    // `myPlexUsername` for a claimed server.
    if let Some(owner) = extract_xml_value(&exchange_body, "username") {
        if let Ok(connection) = state.db.lock() {
            let _ = connection.execute(
                "UPDATE server_identity SET plex_owner_name = ?1 WHERE id = 1",
                [owner],
            );
        }
    }
    // rex fetches the account's feature UUIDs right after the exchange and
    // merges them into `ownerFeatures`; a failure here must not fail the
    // claim — the named defaults still report without the account UUIDs.
    match fetch_plex_owner_features(client, &server_token).await {
        Ok(uuids) if !uuids.is_empty() => {
            if let Ok(connection) = state.db.lock() {
                let _ = connection.execute(
                    "UPDATE server_identity SET plex_owner_features = ?1 WHERE id = 1",
                    [uuids.join(",")],
                );
            }
        }
        Ok(_) => {}
        Err(error) => warn!(error = %error, "could not fetch the Plex account features"),
    }

    let tls_error = state
        .plex_tls
        .ensure_certificate(
            client,
            &state.machine_identifier,
            &configured_server_name,
            &server_token,
        )
        .await
        .err();
    if let Some(error) = &tls_error {
        warn!(error = %error, "Plex TLS certificate unavailable; publishing the HTTP connection fallback");
    }
    if let Err(error) =
        publish_plex_connections(client, state, &configured_server_name, &server_token).await
    {
        return Ok((server_token, false, Some(error)));
    }

    Ok((server_token, true, tls_error))
}

fn set_plex_registration_state(
    connection: &rusqlite::Connection,
    claimed: bool,
    error: Option<&str>,
) -> rusqlite::Result<()> {
    connection.execute(
        "UPDATE server_identity SET claimed = ?1, plex_last_error = ?2 WHERE id = 1",
        (claimed, error),
    )?;
    Ok(())
}

async fn publish_plex_connections(
    client: &reqwest::Client,
    state: &AppState,
    configured_server_name: &str,
    server_token: &str,
) -> Result<(), String> {
    let registration = plex_server_registration_xml(state, configured_server_name)?;
    info!(server_name = %configured_server_name, "Registering Harbinger with Plex");
    let registration_request = client
        .post(plex_server_registration_url())
        .query(&[("auth_token", server_token)])
        .header("User-Agent", format!("PlexMediaServer/{}", crate::plex::PMS_VERSION))
        .header("Accept", "*/*")
        .header("Accept-Encoding", "gzip")
        .header("Content-Type", "application/xml");
    let registration_response =
        plex_server_identity_headers(registration_request, state, configured_server_name)
            .body(registration)
            .send()
            .await
            .map_err(|error| format!("could not register harbinger libraries with Plex: {error}"))?;
    // Plex Media Server's measured servers.xml registration can answer 422
    // after creating/updating the server record. Continue with the device
    // announce, which is the request that publishes client connection URIs.
    if !registration_response.status().is_success()
        && registration_response.status() != reqwest::StatusCode::UNPROCESSABLE_ENTITY
    {
        return Err(format!(
            "Plex rejected harbinger library registration: HTTP {}",
            registration_response.status()
        ));
    }
    info!(
        status = registration_response.status().as_u16(),
        server_name = %configured_server_name,
        "Plex server registration response"
    );
    publish_plex_device(client, state, server_token).await?;
    verify_plex_resource(client, state, server_token).await?;
    Ok(())
}

async fn verify_plex_resource(
    client: &reqwest::Client,
    state: &AppState,
    server_token: &str,
) -> Result<(), String> {
    const ATTEMPTS: usize = 6;
    let mut last_error = "Plex.tv did not publish a usable Harbinger server resource".to_owned();
    let mut last_resources = serde_json::Value::Null;
    for attempt in 0..ATTEMPTS {
        let resources = client
            .get(endpoint("https://clients.plex.tv/api/v2/resources").as_str())
            .query(&[
                ("includeHttps", "1"),
                ("includeRelay", "1"),
                ("includeIPv6", "1"),
            ])
            .header("Accept", "application/json")
            .header("X-Plex-Product", "harbinger")
            .header(
                "X-Plex-Client-Identifier",
                state.machine_identifier.as_ref(),
            )
            .header("X-Plex-Token", server_token)
            .send()
            .await
            .map_err(|error| format!("could not verify harbinger in Plex resources: {error}"))?
            .error_for_status()
            .map_err(|error| format!("Plex resource verification failed: {error}"))?
            .json::<serde_json::Value>()
            .await
            .map_err(|error| format!("Plex returned invalid resource data: {error}"))?;
        info!(
            resources = %plex_account_resource_inventory(&resources),
            "Plex account resource inventory"
        );

        let has_server = plex_resources_contain(&resources, state.machine_identifier.as_ref());
        let has_local_https =
            plex_resources_contain_local_https(&resources, state.machine_identifier.as_ref());
        let has_local_connection =
            plex_resources_contain_local_connection(&resources, state.machine_identifier.as_ref());
        if has_server && has_local_connection {
            if state.plex_tls.hash().is_some() && !has_local_https {
                warn!(
                    resources = %plex_resource_connection_summary(
                        &resources,
                        state.machine_identifier.as_ref(),
                    ),
                    "Plex.tv has no local HTTPS connection for Harbinger; keeping its verified local HTTP connection"
                );
            }
            return Ok(());
        }
        last_error = "Plex.tv did not publish a usable local Harbinger connection".to_owned();
        last_resources =
            plex_resource_connection_summary(&resources, state.machine_identifier.as_ref());
        if attempt + 1 < ATTEMPTS {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }
    warn!(resources = %last_resources, error = %last_error, "Plex resource publication did not converge");
    Err(last_error)
}

pub(crate) async fn run_plex_presence(
    client: &reqwest::Client,
    state: &AppState,
    server_token: &str,
) {
    let account_id = loop {
        match plex_account_id(client, state, server_token).await {
            Ok(id) => break id,
            Err(error) => {
                warn!(error = %error, "Plex presence account lookup failed; retrying in 15 seconds");
                tokio::time::sleep(std::time::Duration::from_secs(15)).await;
            }
        }
    };

    loop {
        let stream_request = client
            .get(plex_presence_url(&account_id, &state.machine_identifier))
            .query(&[("X-Plex-Token", server_token)])
            .header(
                "User-Agent",
                format!("PlexMediaServer-EventSourceClient/{}", crate::plex::PMS_VERSION),
            )
            .header("Accept", "*/*");
        let stream = plex_server_identity_headers(stream_request, state, &server_name(state))
            .send()
            .await;

        match stream {
            Ok(mut response) if response.status().is_success() => {
                info!("Plex presence stream connected");
                if let Err(error) = plex_connectivity_check(client, state, server_token).await {
                    warn!(error = %error, "Plex connectivity check failed");
                }
                loop {
                    match response.chunk().await {
                        Ok(Some(_event)) => {}
                        Ok(None) => {
                            warn!("Plex presence stream closed; reconnecting in 15 seconds");
                            break;
                        }
                        Err(error) => {
                            warn!(error = %error, "Plex presence stream failed; reconnecting in 15 seconds");
                            break;
                        }
                    }
                }
            }
            Ok(response) => {
                warn!(
                    status = response.status().as_u16(),
                    "Plex presence stream rejected; reconnecting in 15 seconds"
                );
            }
            Err(error) => {
                warn!(error = %error, "Plex presence stream could not connect; reconnecting in 15 seconds");
            }
        }
        tokio::time::sleep(std::time::Duration::from_secs(15)).await;
    }
}

async fn publish_plex_device(
    client: &reqwest::Client,
    state: &AppState,
    server_token: &str,
) -> Result<(), String> {
    let urls = plex_connection_urls(state);
    if urls.is_empty() {
        return Err("could not determine a local connection address".to_owned());
    }
    info!(urls = ?urls, "publishing Plex connection URLs");
    let https_enabled = state.plex_tls.hash().is_some();
    let query = plex_device_announce_query(&urls, https_enabled, server_token);
    let version = crate::plex::PMS_VERSION;
    let request = client
        .put(plex_device_announce_url(&state.machine_identifier))
        .query(&query)
        .header("User-Agent", format!("PlexMediaServer/{version}"))
        .header("Accept", "*/*")
        .header("Accept-Encoding", "gzip")
        .header("Content-Length", "0");
    plex_server_identity_headers(request, state, &server_name(state))
        .body(Vec::new())
        .send()
        .await
        .map_err(|error| format!("could not publish harbinger to Plex: {error}"))?
        .error_for_status()
        .map_err(|error| format!("Plex rejected harbinger publication: {error}"))?;
    info!("Plex device announce accepted");
    Ok(())
}

fn extract_xml_token(body: &str) -> Option<String> {
    ["authentication-token", "authenticationToken", "authToken"]
        .iter()
        .find_map(|tag| extract_xml_tag(body, tag))
}

/// The value of `tag` in a plex.tv XML answer, in either observed shape: a
/// child element (`<tag>value</tag>`) or a root-element attribute
/// (`tag="value"` — the form rex's claim-exchange fixture records).
fn extract_xml_value(body: &str, tag: &str) -> Option<String> {
    extract_xml_tag(body, tag).or_else(|| extract_xml_attribute(body, tag))
}

fn extract_xml_tag(body: &str, tag: &str) -> Option<String> {
    let start = body.find(&format!("<{tag}>"))? + tag.len() + 2;
    let end = body[start..].find(&format!("</{tag}>"))? + start;
    let value = body[start..end].trim();
    (!value.is_empty()).then(|| value.to_owned())
}

fn extract_xml_attribute(body: &str, tag: &str) -> Option<String> {
    let mut rest = body;
    loop {
        let index = rest.find(&format!(" {tag}=\""))?;
        let after = &rest[index + tag.len() + 3..];
        let end = after.find('"')?;
        let value = after[..end].trim();
        if !value.is_empty() {
            return Some(value.to_owned());
        }
        rest = &after[end + 1..];
    }
}

/// The account's feature UUIDs, copied from rex's `fetch_features`: ask
/// `https://servers.plex.tv/api/v2/features` with the server token and read
/// the `uuid` attribute of every `<feature>` element, sorted and deduped.
async fn fetch_plex_owner_features(
    client: &reqwest::Client,
    server_token: &str,
) -> Result<Vec<String>, String> {
    let response = client
        .get(
            crate::net::endpoint("https://servers.plex.tv/api/v2/features").as_str(),
        )
        .query(&[("X-Plex-Token", server_token)])
        .header("Accept", "application/xml")
        .header("X-Plex-Product", "Plex Media Server")
        .header("X-Plex-Version", crate::plex::PMS_VERSION)
        .header("X-Plex-Provides", "server")
        .send()
        .await
        .map_err(|error| format!("could not fetch the Plex account features: {error}"))?
        .error_for_status()
        .map_err(|error| format!("Plex refused the account features request: {error}"))?
        .text()
        .await
        .map_err(|error| format!("could not read the Plex account features: {error}"))?;
    Ok(extract_feature_uuids(&response))
}

fn extract_feature_uuids(body: &str) -> Vec<String> {
    let mut uuids = Vec::new();
    let mut rest = body;
    while let Some(index) = rest.find("<feature ") {
        let tag = &rest[index..];
        let end = tag.find('>').unwrap_or(tag.len());
        if let Some(uuid) = extract_xml_attribute(&tag[..end], "uuid") {
            uuids.push(uuid);
        }
        rest = &rest[index + "<feature ".len()..];
    }
    uuids.sort();
    uuids.dedup();
    uuids
}

#[derive(Deserialize)]
pub(crate) struct TranslationSettingsForm {
    #[serde(default)]
    pub(crate) audio_language_primary: Option<String>,
    #[serde(default)]
    pub(crate) audio_language_secondary: Option<String>,
    pub(crate) language_primary: String,
    pub(crate) language_secondary: String,
    #[serde(default)]
    pub(crate) bilingual_enabled: bool,
}

#[derive(Deserialize)]
pub(crate) struct SkipSettingsForm {
    pub(crate) skip_intro_mode: String,
    pub(crate) skip_credits_mode: String,
    #[serde(default)]
    pub(crate) marker_detection_disabled: bool,
}

#[derive(Deserialize)]
pub(crate) struct SubtitleSettingsForm {
    #[serde(default)]
    pub(crate) subtitle_provider_api_key: Option<String>,
    #[serde(default)]
    pub(crate) subtitle_automatic_download: bool,
    #[serde(default)]
    pub(crate) subtitle_minimum_score: Option<String>,
}

fn copy_metadata_storage(
    state: &AppState,
    source: &str,
    destination: &str,
) -> Result<usize, std::io::Error> {
    let config = state
        .config
        .lock()
        .map_err(|_| std::io::Error::other("configuration lock is unavailable"))?
        .clone();
    let media_index = media_snapshot(state);
    // Subtitles are per item and live in the MID object directory in both
    // storage modes; move them even when several items share one group.
    let config_dir = state
        .config_path
        .parent()
        .unwrap_or(std::path::Path::new("."));
    for media in media_index.iter() {
        let from = crate::media_store::object_dir(config_dir, source, &media.path, &media.id);
        let to =
            crate::media_store::object_dir(config_dir, destination, &media.path, &media.id);
        if from != to {
            copy_subtitle_tree(&from, &to)?;
        }
    }
    let mut copied = 0;
    let mut copied_groups = HashSet::new();
    for (library_index, library) in config.libraries.iter().enumerate() {
        let section = library_index + 1;
        for media in media_index
            .iter()
            .filter(|media| media_in_library(media, library))
        {
            let Some(root) = library
                .folders
                .iter()
                .find(|folder| media.path.starts_with(folder.as_path()))
            else {
                continue;
            };
            let group_path = metadata_group_path(root, &media.path, &library.kind);
            if !copied_groups.insert((section, group_path.clone())) {
                continue;
            }
            let object_key =
                group_object_key(section, &library.kind, root, &group_path, &media);
            let (from, to) = if source == "config" {
                (
                    config_object_dir(state, &object_key),
                    metadata_sidecar_info_path(&group_path)
                        .parent()
                        .unwrap()
                        .to_path_buf(),
                )
            } else {
                (
                    metadata_sidecar_info_path(&group_path)
                        .parent()
                        .unwrap()
                        .to_path_buf(),
                    config_object_dir(state, &object_key),
                )
            };
            if source != destination {
                if copy_sidecar_tree(&from, &to)? {
                    copied += 1;
                }
            }
        }
    }
    Ok(copied)
}

fn copy_sidecar_tree(
    source: &std::path::Path,
    destination: &std::path::Path,
) -> Result<bool, std::io::Error> {
    let entries = match std::fs::read_dir(source) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    let mut copied = false;
    for entry in entries {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        let target = destination.join(entry.file_name());
        if file_type.is_dir() {
            copied |= copy_sidecar_tree(&entry.path(), &target)?;
        } else if file_type.is_file()
            && !is_subtitle_artifact(&entry.path())
            && std::fs::metadata(&target).is_err()
        {
            std::fs::create_dir_all(destination)?;
            std::fs::copy(entry.path(), target)?;
            copied = true;
        }
    }
    Ok(copied)
}

fn is_subtitle_artifact(path: &std::path::Path) -> bool {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    matches!(
        path.extension()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "srt" | "vtt" | "ass" | "ssa"
    ) || name.ends_with(".source.json")
        || name.contains(".vtt.part")
        || name.contains(".srt.part")
        || name.contains(".ass.part")
}

/// Copy subtitle artifacts between the config and media MID object
/// directories, including checkpoints and source markers alongside them.
fn copy_subtitle_tree(
    source: &std::path::Path,
    destination: &std::path::Path,
) -> Result<bool, std::io::Error> {
    let entries = match std::fs::read_dir(source) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    let mut copied = false;
    for entry in entries {
        let entry = entry?;
        if !entry.file_type()?.is_file() || !is_subtitle_artifact(&entry.path()) {
            continue;
        }
        let target = destination.join(entry.file_name());
        if std::fs::metadata(&target).is_ok() {
            continue;
        }
        std::fs::create_dir_all(destination)?;
        std::fs::copy(entry.path(), target)?;
        copied = true;
    }
    Ok(copied)
}

pub(crate) fn server_name(state: &AppState) -> String {
    state
        .server_name
        .read()
        .map(|name| name.clone())
        .unwrap_or_else(|_| "harbinger".to_owned())
}

const METADATA_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const METADATA_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

fn metadata_http_client() -> reqwest::Client {
    crate::http::client_builder()
        .connect_timeout(METADATA_CONNECT_TIMEOUT)
        .timeout(METADATA_REQUEST_TIMEOUT)
        .build()
        .unwrap_or_else(|_| crate::http::client())
}

#[axum::debug_handler]
pub(crate) async fn scan_library_metadata(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(library_id): Path<usize>,
    Query(mut scan_query): Query<ScanQuery>,
) -> Response {
    // The settings route only answers to a user-initiated scan; the in-process
    // callers set `manual` explicitly.
    scan_query.manual.get_or_insert(true);
    // The lock is per library: one library's match must never block another
    // library's metadata scan (or the cover recovery a visit schedules).
    let metadata_lock = metadata_scan_lock_for(&state, library_id);
    let _metadata_guard = metadata_lock.lock().await;
    scan_library_metadata_locked(
        State(state),
        headers,
        Path(library_id),
        Query(scan_query),
    )
    .await
}

/// Metadata scanning mutates shared sidecars and object directories, so callers
/// that already hold the library's `metadata_scan_lock_for` entry use this
/// entry point directly.
pub(crate) async fn scan_library_metadata_locked(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(library_id): Path<usize>,
    Query(scan_query): Query<ScanQuery>,
) -> Response {
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Some(library) = config.libraries.get(library_id) else {
        return settings_error("Library does not exist");
    };
    // The metadata refresh dispatches on the library kind: audiobook and book
    // libraries run their own matchers instead of the TMDB video path, so the
    // settings button never silently no-ops on them.
    if is_audiobook_library(&library.kind) || is_book_library(&library.kind) {
        let audiobooks = is_audiobook_library(&library.kind);
        // The settings route answers a user-initiated refresh (manual=true);
        // in-process callers keep their cooldown semantics.
        let forced = scan_query.force.unwrap_or(false);
        let manual = scan_query.manual.unwrap_or(false) || forced;
        // A per-book Refresh metadata on a book re-reads the file's embedded
        // metadata into its sidecar: embedded values replace fetched or
        // filename values unless the user manually matched the book
        // (@rules.harbinger.embedded_metadata_first). Provider matching only
        // runs for items without a stored record, so this is the one path
        // that refreshes an existing book sidecar from the file.
        if !audiobooks && scan_query.refresh.unwrap_or(false) {
            let Some(relative_path) = scan_query
                .path
                .as_deref()
                .and_then(clean_relative_path)
            else {
                return settings_error("Media path is invalid");
            };
            let Some(relative) = relative_path.to_str() else {
                return settings_error("Media path is invalid");
            };
            let _match_guard = metadata_match_lock_for(&state, library_id).lock_owned().await;
            return match crate::books::catalog::rescan_book(&state, library_id, relative).await {
                Ok(()) => {
                    crate::books::catalog::invalidate_cache();
                    crate::books::catalog::refresh_in_background(state.clone());
                    info!(
                        tag = "match",
                        library = %library.name,
                        path = %relative,
                        "book metadata rescanned from the file"
                    );
                    crate::harbinger::api::settings_action_message(
                        &headers,
                        "/settings?metadata_matched=1",
                        &format!("{}: book metadata rescanned from the file.", library.name),
                    )
                }
                Err(error) => settings_error(&error),
            };
        }
        let _match_guard = metadata_match_lock_for(&state, library_id).lock_owned().await;
        let matched = if audiobooks {
            crate::audiobookshelf::matching::match_library(&state, library_id, library, manual)
                .await
        } else {
            crate::books::matching::match_library(&state, library_id, library, manual).await
        };
        if matched > 0 && !audiobooks {
            crate::books::catalog::invalidate_cache();
        }
        info!(
            tag = "match",
            library = %library.name,
            kind = %library.kind,
            matched,
            manual,
            "metadata refresh finished"
        );
        let hint = if matched == 0 {
            " Matched items keep their provider — use “Re-match with…” to switch providers."
        } else {
            ""
        };
        return crate::harbinger::api::settings_action_message(
            &headers,
            &format!("/settings?metadata_matched={matched}"),
            &format!(
                "{}: metadata refresh finished — {matched} newly matched.{hint}",
                library.name
            ),
        );
    }
    if !is_metadata_library(&library.kind) {
        info!(library = %library.name, kind = %library.kind, "TMDB metadata matching skipped for library kind");
        return crate::harbinger::api::settings_action_message(
            &headers,
            "/settings?metadata_matched=0",
            &format!("{}: no metadata matching for this library kind.", library.name),
        );
    }
    let client = metadata_http_client();
    let token = config
        .tmdb_bearer_token
        .as_deref()
        .filter(|token| !token.is_empty());
    let sidecar_mode = config.metadata_storage == "media";
    let kind = if library.kind == "tv" { "tv" } else { "movie" };
    // The recovery ledger: shows matched at some point, so a deleted record
    // can be re-matched by routine scans.
    let tv_matched_keys: std::collections::HashSet<String> = if kind == "tv" {
        tv_show_matched_keys(&state, library_id + 1)
    } else {
        std::collections::HashSet::new()
    };
    let mut matched = 0;
    let mut technical_items = Vec::<(usize, PathBuf, String, Media)>::new();
    let indexed_ids = media_snapshot(&state)
        .iter()
        .map(|media| (media.path.clone(), media.id.clone()))
        .collect::<HashMap<_, _>>();
    let forced = scan_query.force.unwrap_or(false);
    let manual = scan_query.manual.unwrap_or(false) || forced;
    let refreshing = scan_query.refresh.unwrap_or(false);
    let assets_only = scan_query.assets_only.unwrap_or(false);
    if manual || forced {
        // A user-initiated scan starts the group search budget over, the same
        // way the season-404 budget resets on a manual scan.
        clear_group_match_failures(library_id + 1, None);
    }
    let target_path = match scan_query.path.as_deref() {
        Some(path) => match clean_relative_path(path) {
            Some(path) => Some(path),
            None => return settings_error("Media path is invalid"),
        },
        None => None,
    };
    if refreshing && target_path.is_none() {
        return settings_error("Refresh requires a media path");
    }
    if manual {
        info!(tag = "match", library = %library.name, forced, refreshing, "manual metadata scan started");
    } else {
        debug!(library = %library.name, "automatic metadata scan started");
    }
    // The metadata scan owns its own progress entry: the inventory scan's
    // entry (library-{id}) is finished before metadata runs, so without
    // this the whole pull — matching, TMDB artwork, technical detection —
    // would be invisible on the dashboard. The guard clears the entry on
    // every exit path, including the validation early returns below.
    let scan_key = format!("library-{library_id}-metadata");
    let _scan_entry = metrics::ScanProgressGuard::begin(
        &state.metrics,
        scan_key.clone(),
        &library.name,
        "Matching metadata",
        0,
    );
    for folder in &library.folders {
        let mut files = match scan_media(folder, &library.kind).await {
            Ok(files) => files,
            Err(error) => {
                warn!(library = %library.name, folder = %folder.display(), error = %error, "metadata scan could not read a library folder");
                continue;
            }
        };
        for media in &mut files {
            if let Some(id) = indexed_ids.get(&media.path) {
                media.id.clone_from(id);
            }
        }
        let mut groups = BTreeMap::<PathBuf, Vec<Media>>::new();
        for media in files {
            let group_path = metadata_group_path(folder, &media.path, kind);
            groups.entry(group_path).or_default().push(media);
        }
        for group in groups.values_mut() {
            group.sort_by(|left, right| left.path.cmp(&right.path));
        }
        for (group_path, group) in groups {
            if let Some(target_path) = &target_path {
                let group_relative = group_path.strip_prefix(folder).unwrap_or(&group_path);
                if group_relative != target_path {
                    continue;
                }
            }

            let group_title = metadata_group_title(&group_path, folder);
            for media in &group {
                technical_items.push((
                    library_id + 1,
                    folder.clone(),
                    kind.to_owned(),
                    media.clone(),
                ));
            }
            if refreshing {
                if let Err(error) = refresh_matched_metadata(
                    &state,
                    &client,
                    token,
                    folder,
                    &group_path,
                    &group_title,
                    &group,
                    library_id,
                    kind,
                    sidecar_mode,
                    manual,
                )
                .await
                {
                    return settings_error(&error);
                }
                matched += 1;
                continue;
            }
            if kind == "tv" {
                // A show whose record went missing after it matched is
                // re-matched even on routine (assets-only) scans; the ledger
                // keeps that recoverable state.
                let previously_matched = tv_group_show_directory(&group_path)
                    .and_then(|directory| {
                        let relative = directory.strip_prefix(folder.as_path()).ok()?;
                        Some(tv_matched_keys.contains(&relative.to_string_lossy().into_owned()))
                    })
                    .unwrap_or(false);
                // TV groups are matched through the normalized show record
                // (@rules.harbinger.metadata normalization); movies keep the
                // sidecar/config path below.
                match scan_tv_group(
                    &state,
                    &client,
                    token,
                    folder,
                    &group_path,
                    &group_title,
                    &group,
                    library_id + 1,
                    sidecar_mode,
                    assets_only,
                    previously_matched,
                    forced,
                    manual,
                )
                .await
                {
                    Ok(is_matched) => {
                        if is_matched {
                            matched += 1;
                        }
                    }
                    Err(error) => return settings_error(&error),
                }
                continue;
            }
            let media_key = database_media_key(library_id + 1, &group[0].id);
            let selected = read_metadata_sidecar(&state, &media_key, &group_path);
            let stored_match = selected
                .as_ref()
                .is_some_and(|metadata| metadata.get("id").is_some());
            if assets_only
                && !stored_match
                && group_match_budget_exhausted(library_id + 1, &group_path)
            {
                // Budget exhausted: TMDB could not match this group
                // repeatedly. Stay quiet until a restart or a manual scan
                // instead of re-searching it on every routine pass.
                continue;
            }
            if !forced || stored_match {
                if let Some(metadata) = selected.filter(|metadata| metadata.get("id").is_some()) {
                    if sidecar_mode {
                        if !metadata_sidecar_info_path(&group_path).is_file()
                            && store_metadata_sidecar(
                                &state,
                                folder,
                                &group_path,
                                &group_title,
                                &group[0],
                                &metadata,
                            )
                            .await
                            .is_err()
                        {
                            return settings_error(
                                "Could not migrate matched metadata to the JSON sidecar",
                            );
                        }
                    } else {
                        for media in &group {
                            let key = database_media_key(library_id + 1, &media.id);
                            let existing = read_config_metadata(&state, &key);
                            if existing
                                .as_ref()
                                .is_some_and(|metadata| metadata.get("id").is_some())
                            {
                                continue;
                            }
                            if !write_config_metadata(&state, &key, &metadata) {
                                warn!(library = %library.name, path = %media.path.display(), "existing match could not be applied to newly found media");
                                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                            }
                        }
                    }
                    if let Some(token) = token {
                        let media_key = database_media_key(library_id + 1, &group[0].id);
                        if let Err(error) = download_tmdb_artwork(
                            &client,
                            token,
                            folder,
                            &group_path,
                            &media_key,
                            &metadata,
                            &state,
                            false,
                        )
                        .await
                        {
                            warn!(library = %library.name, title = %group_title, error = %error, "TMDB artwork refresh failed");
                        }
                    }

                    matched += 1;
                    continue;
                }
            }
            let Some(token) = token else {
                if manual {
                    warn!(tag = "match", library = %library.name, title = %group_title, "metadata matching skipped because no TMDB bearer token is configured");
                    return settings_error(
                        "Add a TMDB bearer token before matching media without stored metadata",
                    );
                }
                // An automatic scan with no TMDB token configured cannot
                // match: skip this group without aborting the rest of the
                // library or burning the search budget.
                continue;
            };
            let title = metadata_search_title(&group_title);
            info!(tag = "match", library = %library.name, title = %group_title, media_kind = kind, "TMDB metadata search started");
            let response = client
                .get(endpoint(&format!("https://api.themoviedb.org/3/search/{}", kind)).as_str())
                .bearer_auth(token)
                .query(&[
                    ("query", title.as_str()),
                    ("include_adult", "false"),
                    ("language", "en-US"),
                ])
                .send()
                .await;
            let response = match response {
                Ok(response) => response,
                Err(error) => {
                    warn!(tag = "match", library = %library.name, title = %group_title, error = %error, "TMDB metadata search request failed");
                    continue;
                }
            };
            let status = response.status();
            if !status.is_success() {
                warn!(tag = "match", library = %library.name, title = %group_title, status = status.as_u16(), "TMDB metadata search returned an error status");
                continue;
            }
            let payload = match response.json::<serde_json::Value>().await {
                Ok(payload) => payload,
                Err(error) => {
                    warn!(tag = "match", library = %library.name, title = %group_title, error = %error, "TMDB metadata response could not be parsed");
                    continue;
                }
            };
            let Some(results) = payload.get("results").and_then(serde_json::Value::as_array) else {
                info!(tag = "match", library = %library.name, title = %group_title, search = %title, "TMDB metadata search returned no results");
                record_group_match_failure(library_id + 1, &group_path);
                continue;
            };
            let Some((result, match_score)) = best_metadata_result(results, &group_title, kind)
            else {
                info!(tag = "match", library = %library.name, title = %group_title, search = %title, result_count = results.len(), "TMDB results had no confident title match");
                record_group_match_failure(library_id + 1, &group_path);
                continue;
            };
            clear_group_match_failures(library_id + 1, Some(&group_path));
            let full_result = result.clone();
            let result = &full_result;
            info!(tag = "match",
                library = %library.name,
                title = %group_title,
                match_score,
                matched_title = ?result.get("title"),
                tmdb_id = ?result.get("id"),
                poster_available = result.get("poster_path").and_then(serde_json::Value::as_str).is_some(),
                "TMDB metadata matched"
            );
            if !sidecar_mode {
                for media in &group {
                    let media_key = database_media_key(library_id + 1, &media.id);
                    if !write_config_metadata(&state, &media_key, result) {
                        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
                    }
                }
            }
            if sidecar_mode {
                let representative = &group[0];
                if store_metadata_sidecar(
                    &state,
                    folder,
                    &group_path,
                    &group_title,
                    representative,
                    result,
                )
                .await
                .is_err()
                {
                    return settings_error(
                        "Could not write matched metadata to the media-folder sidecar",
                    );
                }
            }
            let representative = &group[0];
            let media_key = database_media_key(library_id + 1, &representative.id);
            if let Err(error) = download_tmdb_artwork(
                &client,
                token,
                folder,
                &group_path,
                &media_key,
                result,
                &state,
                true,
            )
            .await
            {
                warn!(library = %library.name, title = %group_title, error = %error, "TMDB artwork download failed");
            }
            matched += 1;
        }
    }
    if !technical_items.is_empty() {
        let total = technical_items.len() as u64;
        state
            .metrics
            .update_scan(&scan_key, "Reading media details", 0, total);
        for (index, (section, folder, kind, media)) in technical_items.iter().enumerate() {
            if let Err(error) =
                persist_media_technical_info(&state, *section, folder, kind, media).await
            {
                warn!(
                    library = %library.name,
                    path = %media.path.display(),
                    %error,
                    "technical metadata detection failed"
                );
            }
            state
                .metrics
                .update_scan(&scan_key, "Reading media details", index as u64 + 1, total);
        }
    }
    info!(tag = "match", library = %library.name, matched, manual, "metadata scan finished");
    let suffix = if forced { "&metadata_forced=true" } else { "" };
    crate::harbinger::api::settings_action_message(
        &headers,
        &format!("/settings?metadata_matched={matched}{suffix}"),
        &format!("{}: metadata scan finished — {matched} matched.", library.name),
    )
}

/// The show directory owning a scan group. TV groups key on the show folder,
/// but a flat library makes the group path the episode file itself.
fn tv_group_show_directory(
    group_path: &std::path::Path,
) -> Option<PathBuf> {
    if group_path.is_file() {
        group_path.parent().map(|parent| parent.to_path_buf())
    } else {
        Some(group_path.to_path_buf())
    }
}

/// The object key that owns a metadata group's stored artwork and cover
/// marker: a TV group's belongs to the show's own object directory (the show
/// MID), because its poster and backdrop are the show's, not an episode's.
/// Every other group uses its representative media item's key.
pub(crate) fn group_object_key(
    section: usize,
    kind: &str,
    root: &std::path::Path,
    group_path: &std::path::Path,
    representative: &Media,
) -> String {
    if kind == "tv" {
        if let Some(show_directory) = tv_group_show_directory(group_path) {
            if let Ok(show_relative) = show_directory.strip_prefix(root) {
                return crate::harbinger::metadata_records::show_key(section, show_relative);
            }
        }
    }
    database_media_key(section, &representative.id)
}

/// Give every episode file in the group its canonical fact, seeded from the
/// filename, and reference the file from that fact. Existing facts (fetch
/// state, provider details, user-driven values) are preserved.
fn apply_group_episodes(record: &mut crate::harbinger::metadata_records::ShowRecord, folder: &PathBuf, group: &[Media]) {
    for media in group {
        let Some(info) = tv_episode_info(folder, &media.path) else {
            continue;
        };
        let fact = record.ensure_episode(info.season, info.episode);
        if fact.number_end.is_none() {
            fact.number_end = info.episode_end;
        }
        if fact.title.is_none() {
            fact.title = info.episode_title.filter(|title| !title.is_empty());
        }
        if !fact.files.contains(&media.id) {
            fact.files.push(media.id.clone());
        }
    }
}

/// The artwork payload for a show record: `download_tmdb_artwork` only needs
/// the two TMDB image paths the record owns.
fn record_artwork_payload(record: &crate::harbinger::metadata_records::ShowRecord) -> serde_json::Value {
    serde_json::json!({
        "poster_path": record.poster_path,
        "backdrop_path": record.backdrop_path,
    })
}

/// Match or re-use one TV group through the normalized show record. The
/// record is the single source of truth for the series — overall info, season
/// descriptions, and the canonical episode list — and episode files keep
/// only file-scoped records (@rules.dry, @rules.harbinger.no_doubles).
/// Remember that a show folder was matched, so a show record deleted after
/// matching is re-matched by routine scans instead of vanishing forever.
/// The record file stays the source of truth; this ledger is only a
/// recovery hint.
fn mark_tv_show_matched(
    state: &AppState,
    section: usize,
    show_relative: &std::path::Path,
    title: &str,
) {
    let Ok(connection) = state.db.lock() else {
        return;
    };
    let _ = connection.execute(
        "INSERT INTO tv_show_identity (show_id, library_section, relative_path, title)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(library_section, relative_path)
         DO UPDATE SET show_id = excluded.show_id, title = excluded.title",
        rusqlite::params![
            crate::harbinger::metadata_records::show_id_for(section, show_relative),
            section as i64,
            show_relative.to_string_lossy(),
            title,
        ],
    );
}

/// The show folders of one section that were matched at some point (the
/// recovery ledger behind `mark_tv_show_matched`).
fn tv_show_matched_keys(state: &AppState, section: usize) -> std::collections::HashSet<String> {
    let mut keys = std::collections::HashSet::new();
    let Ok(connection) = state.db.lock() else {
        return keys;
    };
    let Ok(mut statement) = connection.prepare(
        "SELECT relative_path FROM tv_show_identity WHERE library_section = ?1",
    ) else {
        return keys;
    };
    let Ok(rows) =
        statement.query_map([section as i64], |row| row.get::<_, String>(0))
    else {
        return keys;
    };
    keys.extend(rows.filter_map(Result::ok));
    keys
}

async fn scan_tv_group(
    state: &AppState,
    client: &reqwest::Client,
    token: Option<&str>,
    folder: &PathBuf,
    group_path: &std::path::Path,
    group_title: &str,
    group: &[Media],
    section: usize,
    sidecar_mode: bool,
    assets_only: bool,
    previously_matched: bool,
    forced: bool,
    manual: bool,
) -> Result<bool, String> {
    use crate::harbinger::metadata_records::{
        read_show_record, show_id_for, write_show_record, ShowRecord,
    };
    let Some(show_directory) = tv_group_show_directory(group_path) else {
        return Ok(false);
    };
    let Ok(show_relative) = show_directory.strip_prefix(folder.as_path()) else {
        return Ok(false);
    };
    let mut record = read_show_record(state, section, folder, &show_directory)
        .unwrap_or_else(|| ShowRecord::new(show_id_for(section, show_relative), group_title.to_owned()));
    let stored_match = record.tmdb_id.is_some();
    if assets_only && !stored_match {
        // Routine scans still match never-matched groups so a new library's
        // covers arrive without waiting for a visit; only a group that
        // already burned its search budget stays skipped, so routine scans
        // never flood TMDB with unmatched noise. A show whose record went
        // missing after it matched (the recovery ledger) is re-matched: the
        // state of things must be recoverable, not vanish forever.
        if !previously_matched {
            if group_match_budget_exhausted(section, group_path) {
                return Ok(false);
            }
        } else {
            if token.is_none() {
                return Ok(false);
            }
            info!(library_title = %group_title, "re-matching a show whose record is missing");
        }
    }
    if stored_match {
        // Keep the record's facts aligned with the files on disk, then
        // refresh provider details, artwork, and season/episode facts.
        apply_group_episodes(&mut record, folder, group);
        if let Some(token) = token {
            if record.genres.is_empty() || record.content_rating.is_none() {
                let payload = serde_json::json!({ "id": record.tmdb_id });
                if let Some(details) = tmdb_tv_show_details(client, token, &payload).await {
                    record.apply_tmdb_show(&details);
                }
            }
        }
        write_show_record(state, section, folder, &show_directory, &record)
            .map_err(|error| format!("Could not save the show record: {error}"))?;
        mark_tv_show_matched(state, section, show_relative, &record.title);
        if let Some(token) = token {
            let artwork_key = group_object_key(section, "tv", folder, group_path, &group[0]);
            if let Err(error) = download_tmdb_artwork(
                client,
                token,
                folder,
                group_path,
                &artwork_key,
                &record_artwork_payload(&record),
                state,
                false,
            )
            .await
            {
                warn!(library_title = %group_title, error = %error, "TMDB artwork refresh failed");
            }
            if let Err(error) = ensure_tv_season_metadata(
                state,
                client,
                token,
                folder,
                &show_directory,
                group,
                section,
                &mut record,
                sidecar_mode,
                false,
                manual,
            )
            .await
            {
                warn!(library_title = %group_title, error = %error, "TV season metadata scan failed");
            }
        }
        return Ok(true);
    }
    let Some(token) = token else {
        if manual {
            warn!(tag = "match", library_title = %group_title, "metadata matching skipped because no TMDB bearer token is configured");
            return Err(
                "Add a TMDB bearer token before matching media without stored metadata".to_owned(),
            );
        }
        // An automatic scan with no TMDB token configured cannot match: skip
        // this show without aborting the rest of the library.
        return Ok(false);
    };
    let title = metadata_search_title(group_title);
    info!(tag = "match", library_title = %group_title, media_kind = "tv", "TMDB metadata search started");
    let response = client
        .get(endpoint("https://api.themoviedb.org/3/search/tv"))
        .bearer_auth(token)
        .query(&[
            ("query", title.as_str()),
            ("include_adult", "false"),
            ("language", "en-US"),
        ])
        .send()
        .await;
    let response = match response {
        Ok(response) => response,
        Err(error) => {
            warn!(tag = "match", library_title = %group_title, error = %error, "TMDB metadata search request failed");
            return Ok(false);
        }
    };
    let status = response.status();
    if !status.is_success() {
        warn!(tag = "match", library_title = %group_title, status = status.as_u16(), "TMDB metadata search returned an error status");
        return Ok(false);
    }
    let payload = match response.json::<serde_json::Value>().await {
        Ok(payload) => payload,
        Err(error) => {
            warn!(tag = "match", library_title = %group_title, error = %error, "TMDB metadata response could not be parsed");
            return Ok(false);
        }
    };
    let Some(results) = payload.get("results").and_then(serde_json::Value::as_array) else {
        info!(tag = "match", library_title = %group_title, search = %title, "TMDB metadata search returned no results");
        record_group_match_failure(section, group_path);
        return Ok(false);
    };
    let Some((result, match_score)) = best_metadata_result(results, group_title, "tv") else {
        info!(tag = "match", library_title = %group_title, search = %title, result_count = results.len(), "TMDB results had no confident title match");
        record_group_match_failure(section, group_path);
        return Ok(false);
    };
    clear_group_match_failures(section, Some(group_path));
    let full_result = if let Some(details) = tmdb_tv_show_details(client, token, result).await {
        merge_tv_show_details(result, &details)
    } else {
        result.clone()
    };
    info!(tag = "match",
        library_title = %group_title,
        match_score,
        matched_title = ?full_result.get("name"),
        tmdb_id = ?full_result.get("id"),
        poster_available = full_result.get("poster_path").and_then(serde_json::Value::as_str).is_some(),
        "TMDB metadata matched"
    );
    record.apply_tmdb_show(&full_result);
    apply_group_episodes(&mut record, folder, group);
    write_show_record(state, section, folder, &show_directory, &record)
        .map_err(|error| format!("Could not save the matched show record: {error}"))?;
    mark_tv_show_matched(state, section, show_relative, &record.title);
    let artwork_key = group_object_key(section, "tv", folder, group_path, &group[0]);
    if let Err(error) = download_tmdb_artwork(
        client,
        token,
        folder,
        group_path,
        &artwork_key,
        &full_result,
        state,
        true,
    )
    .await
    {
        warn!(library_title = %group_title, error = %error, "TMDB artwork download failed");
    }
    if let Err(error) = ensure_tv_season_metadata(
        state,
        client,
        token,
        folder,
        &show_directory,
        group,
        section,
        &mut record,
        sidecar_mode,
        forced,
        manual,
    )
    .await
    {
        warn!(tag = "match", library_title = %group_title, error = %error, "TV season metadata scan failed");
    }
    Ok(true)
}

async fn refresh_matched_metadata(
    state: &AppState,
    client: &reqwest::Client,
    token: Option<&str>,
    folder: &PathBuf,
    group_path: &std::path::Path,
    group_title: &str,
    group: &[Media],
    library_id: usize,
    kind: &str,
    sidecar_mode: bool,
    manual: bool,
) -> Result<(), String> {
    if kind == "tv" {
        return refresh_tv_matched_metadata(
            state,
            client,
            token,
            folder,
            group_path,
            group_title,
            group,
            library_id + 1,
            sidecar_mode,
            manual,
        )
        .await;
    }
    let media_key = database_media_key(library_id + 1, &group[0].id);
    let metadata = read_metadata_sidecar(state, &media_key, group_path)
        .filter(|metadata| {
            metadata
                .get("id")
                .and_then(serde_json::Value::as_i64)
                .is_some()
        })
        .ok_or_else(|| "Refresh requires an existing metadata match".to_owned())?;
    let token =
        token.ok_or_else(|| "Add a TMDB bearer token before refreshing metadata".to_owned())?;
    let details = {
        let id = metadata["id"].as_i64().unwrap_or_default();
        let response = client
            .get(endpoint(&format!("https://api.themoviedb.org/3/movie/{id}")).as_str())
            .bearer_auth(token)
            .query(&[("language", "en-US")])
            .send()
            .await
            .map_err(|_| "Could not reach TMDB to refresh the matched movie".to_owned())?;
        if !response.status().is_success() {
            return Err("TMDB could not refresh the matched movie".to_owned());
        }
        response
            .json::<serde_json::Value>()
            .await
            .map_err(|_| "TMDB returned invalid movie details".to_owned())?
    };
    if details.get("id").and_then(serde_json::Value::as_i64)
        != metadata.get("id").and_then(serde_json::Value::as_i64)
    {
        return Err("TMDB returned details for a different match".to_owned());
    }
    let refreshed = merge_tv_show_details(&metadata, &details);
    if sidecar_mode {
        store_metadata_sidecar(state, folder, group_path, group_title, &group[0], &refreshed)
            .await
            .map_err(|_| "Could not save refreshed metadata sidecar".to_owned())?;
    } else {
        for media in group {
            let key = database_media_key(library_id + 1, &media.id);
            if !write_config_metadata(state, &key, &refreshed) {
                return Err("Could not save refreshed metadata".to_owned());
            }
        }
    }
    if let Err(error) = download_tmdb_artwork(
        client, token, folder, group_path, &media_key, &refreshed, state, true,
    )
    .await
    {
        warn!(title = %group_title, error = %error, "TMDB artwork refresh failed");
    }
    Ok(())
}

/// Refresh one matched TV show through its record: re-fetch the TMDB
/// details, apply them to the single source of truth, and refresh artwork
/// and season/episode facts.
async fn refresh_tv_matched_metadata(
    state: &AppState,
    client: &reqwest::Client,
    token: Option<&str>,
    folder: &PathBuf,
    group_path: &std::path::Path,
    group_title: &str,
    group: &[Media],
    section: usize,
    sidecar_mode: bool,
    manual: bool,
) -> Result<(), String> {
    use crate::harbinger::metadata_records::{read_show_record, write_show_record};
    let Some(show_directory) = tv_group_show_directory(group_path) else {
        return Err("Refresh requires an existing metadata match".to_owned());
    };
    let Some(mut record) = read_show_record(state, section, folder, &show_directory)
        .filter(|record| record.tmdb_id.is_some())
    else {
        return Err("Refresh requires an existing metadata match".to_owned());
    };
    let token =
        token.ok_or_else(|| "Add a TMDB bearer token before refreshing metadata".to_owned())?;
    let details = tmdb_tv_show_details(client, token, &record.to_metadata_json())
        .await
        .ok_or_else(|| "Could not refresh the matched TV show from TMDB".to_owned())?;
    if details.get("id").and_then(serde_json::Value::as_i64) != record.tmdb_id {
        return Err("TMDB returned details for a different match".to_owned());
    }
    record.apply_tmdb_show(&details);
    apply_group_episodes(&mut record, folder, group);
    write_show_record(state, section, folder, &show_directory, &record)
        .map_err(|_| "Could not save refreshed metadata".to_owned())?;
    let artwork_key = group_object_key(section, "tv", folder, group_path, &group[0]);
    if let Err(error) = download_tmdb_artwork(
        client,
        token,
        folder,
        group_path,
        &artwork_key,
        &record_artwork_payload(&record),
        state,
        true,
    )
    .await
    {
        warn!(title = %group_title, error = %error, "TMDB artwork refresh failed");
    }
    if let Err(error) = ensure_tv_season_metadata(
        state,
        client,
        token,
        folder,
        &show_directory,
        group,
        section,
        &mut record,
        sidecar_mode,
        true,
        manual,
    )
    .await
    {
        warn!(title = %group_title, error = %error, "TV season metadata refresh failed");
    }
    Ok(())
}

fn tv_match_target(
    state: &AppState,
    library_index: usize,
    relative_path: &str,
) -> Result<(ConfigLibrary, PathBuf, PathBuf, String, Vec<Media>), String> {
    let library = state
        .config
        .lock()
        .map_err(|_| "Configuration is unavailable".to_owned())?
        .libraries
        .get(library_index)
        .cloned()
        .ok_or_else(|| "Library does not exist".to_owned())?;
    if !matches!(library.kind.as_str(), "tv" | "movie") {
        return Err("Fix Match is only available for movie and TV libraries".to_owned());
    }
    let relative = clean_relative_path(relative_path).ok_or_else(|| {
        if library.kind == "tv" {
            "Invalid TV show path".to_owned()
        } else {
            "Invalid media path".to_owned()
        }
    })?;
    if library.kind == "tv" {
        let show_relative = relative
            .components()
            .next()
            .map(|component| PathBuf::from(component.as_os_str()))
            .ok_or_else(|| "Invalid TV show path".to_owned())?;
        let (root, show_directory) = library
            .folders
            .iter()
            .find_map(|root| {
                let show_directory = root.join(&show_relative);
                show_directory
                    .is_dir()
                    .then(|| (root.clone(), show_directory))
            })
            .ok_or_else(|| "TV show folder does not exist".to_owned())?;
        let episodes = media_snapshot(state)
            .iter()
            .filter(|media| media.path.starts_with(&show_directory))
            .cloned()
            .collect::<Vec<_>>();
        if episodes.is_empty() {
            return Err("No indexed media found for this TV show".to_owned());
        }
        let title = show_directory
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("TV Show")
            .to_owned();
        return Ok((library, root, show_directory, title, episodes));
    }
    for root in library.folders.clone() {
        let media = media_snapshot(state)
            .iter()
            .filter(|media| {
                let group_matches = metadata_group_path(&root, &media.path, "movie")
                    .strip_prefix(&root)
                    .is_ok_and(|path| path == relative);
                let file_matches = media
                    .path
                    .strip_prefix(&root)
                    .is_ok_and(|path| path == relative);
                group_matches || file_matches
            })
            .cloned()
            .collect::<Vec<_>>();
        if let Some(first) = media.first() {
            let group_path = metadata_group_path(&root, &first.path, "movie");
            let title = metadata_group_title(&group_path, &root);
            return Ok((library, root, group_path, title, media));
        }
    }
    Err("No indexed media found for this movie".to_owned())
}

pub(crate) fn metadata_group_path(root: &PathBuf, media: &std::path::Path, kind: &str) -> PathBuf {
    if kind == "tv" {
        if let Ok(relative) = media.strip_prefix(root) {
            if let Some(Component::Normal(show)) = relative.components().next() {
                return root.join(show);
            }
        }
    }
    let parent = media.parent().unwrap_or(root);
    if parent == root {
        media.to_path_buf()
    } else {
        parent.to_path_buf()
    }
}

fn tv_episode_show_directory(root: &PathBuf, media_path: &std::path::Path) -> Option<PathBuf> {
    tv_episode_info(root, media_path)?;
    let relative = media_path.strip_prefix(root).ok()?;
    let mut components = relative.components();
    let first = components.next()?;
    let first_name = first.as_os_str().to_str()?;
    if media_path.parent() == Some(root.as_path())
        || parse_tv_season_directory(first_name).is_some()
    {
        Some(root.clone())
    } else {
        Some(root.join(first.as_os_str()))
    }
}

fn metadata_sidecar_info_path(group_path: &std::path::Path) -> PathBuf {
    let directory = if group_path.is_file() {
        group_path.parent().unwrap_or(group_path)
    } else {
        group_path
    };
    directory.join(".hbgr/data.json")
}

fn parse_sidecar_info(contents: &str) -> Option<serde_json::Value> {
    serde_json::from_str(contents).ok()
}

async fn read_sidecar_info(directory: &std::path::Path) -> Option<serde_json::Value> {
    tokio::fs::read_to_string(directory.join(".hbgr/data.json"))
        .await
        .ok()
        .and_then(|contents| parse_sidecar_info(&contents))
}

fn parse_sidecar_metadata(contents: &str) -> Option<serde_json::Value> {
    parse_sidecar_info(contents)?
        .get("metadata_json")?
        .as_object()
        .map(|metadata| serde_json::Value::Object(metadata.clone()))
}

pub(crate) fn read_sidecar_metadata(group_path: &std::path::Path) -> Option<serde_json::Value> {
    std::fs::read_to_string(metadata_sidecar_info_path(group_path))
        .ok()
        .and_then(|contents| parse_sidecar_metadata(&contents))
}

pub(crate) fn database_media_key(section_id: usize, media_id: &str) -> String {
    let prefix = format!("{section_id}-");
    if media_id.starts_with(&prefix) {
        media_id.to_owned()
    } else {
        format!("{prefix}{media_id}")
    }
}

/// The config-storage object directory for an object key: a media id or a
/// TV show key. Every artifact stored for that object in config mode lives
/// here — metadata, artwork, subtitle artifacts, and stills.
pub(crate) fn config_object_dir(state: &AppState, object_key: &str) -> PathBuf {
    let config_dir = state
        .config_path
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."));
    crate::media_store::object_dir(config_dir, "config", std::path::Path::new(""), object_key)
}

pub(crate) fn config_metadata_sidecar_path(state: &AppState, media_key: &str) -> PathBuf {
    config_object_dir(state, media_key).join("data.json")
}

pub(crate) fn read_config_metadata(state: &AppState, media_key: &str) -> Option<serde_json::Value> {
    let contents = std::fs::read_to_string(config_metadata_sidecar_path(state, media_key)).ok()?;
    parse_sidecar_metadata(&contents)
}

pub(crate) fn read_metadata_sidecar(
    state: &AppState,
    media_key: &str,
    group_path: &std::path::Path,
) -> Option<serde_json::Value> {
    let config_mode = state
        .config
        .lock()
        .is_ok_and(|config| config.metadata_storage == "config");
    if config_mode {
        read_config_metadata(state, media_key).or_else(|| read_sidecar_metadata(group_path))
    } else {
        read_sidecar_metadata(group_path).or_else(|| read_config_metadata(state, media_key))
    }
}

fn read_info_file(path: &std::path::Path) -> Option<serde_json::Value> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|contents| parse_sidecar_info(&contents))
}

fn read_config_info(state: &AppState, media_key: &str) -> Option<serde_json::Value> {
    read_info_file(&config_metadata_sidecar_path(state, media_key))
}

fn sidecar_media_info(state: &AppState, media: &Media) -> Option<serde_json::Value> {
    let (section, library) = media_library(state, media)?;
    let root = library
        .folders
        .iter()
        .find(|folder| media.path.starts_with(folder))?;
    if library.kind == "tv" {
        // TV episode records own the file-scoped technical data; there is no
        // sidecar fallback chain to walk.
        return crate::harbinger::metadata_records::read_episode_record(state, section, root, media)
            .and_then(|record| record.technical)
            .filter(|technical| !technical.is_null());
    }
    let media_key = database_media_key(section, &media.id);
    let group_path = metadata_group_path(root, &media.path, &library.kind);
    let config_info = read_config_info(state, &media_key);
    let group_info = read_info_file(&metadata_sidecar_info_path(&group_path));
    let media_info = media
        .path
        .parent()
        .and_then(|directory| read_info_file(&directory.join(".hbgr/data.json")));
    let config_mode = metadata_records::config_mode(state);
    let candidates = if config_mode {
        vec![config_info, group_info, media_info]
    } else {
        vec![media_info, group_info, config_info]
    };
    candidates
        .into_iter()
        .flatten()
        .find_map(|info| info.get("technical").cloned())
        .filter(|technical| !technical.is_null())
}

fn write_config_metadata(state: &AppState, media_key: &str, metadata: &serde_json::Value) -> bool {
    let path = config_metadata_sidecar_path(state, media_key);
    let Some(directory) = path.parent() else {
        return false;
    };
    if std::fs::create_dir_all(directory).is_err() {
        return false;
    }
    let title = json_string(metadata, "name");
    let title = if title.is_empty() {
        json_string(metadata, "title")
    } else {
        title
    };
    let technical = read_info_file(&path)
        .and_then(|info| info.get("technical").cloned())
        .filter(|technical| !technical.is_null());
    let info = MediaInfo {
        title,
        media_path: None,
        description: json_string(metadata, "overview"),
        release_date: json_string(metadata, "release_date"),
        first_air_date: json_string(metadata, "first_air_date"),
        number_of_seasons: json_i64(metadata, "number_of_seasons"),
        number_of_episodes: json_i64(metadata, "number_of_episodes"),
        season: None,
        episode: None,
        episode_end: None,
        episode_title: None,
        metadata_json: metadata.clone(),
        technical,
        show_id: metadata.get("id").map(|id| id.to_string()),
    };
    let written = serde_json::to_vec_pretty(&info)
        .ok()
        .is_some_and(|contents| std::fs::write(path, contents).is_ok());
    if written {
        crate::plex::api::invalidate_section_metadata_for_media(state, media_key);
    }
    written
}

/// True when any translatable embedded text track still lacks a language —
/// no container tag, no track name, and no stored detection.
fn needs_subtitle_detection(info: &serde_json::Value) -> bool {
    technical_tracks(info)
        .iter()
        .any(|track| is_translatable_embedded_track(track) && plex_track_language(track).0 == "und")
}

/// Embed content-based language detections into the technical info's text
/// tracks that carry no language. Detections only fill gaps: a track with a
/// container language tag, a track name, or an existing detection is left
/// alone (`@rules.harbinger.embedded_metadata_first`). Extraction failures and
/// low-confidence results leave the track Unknown rather than guessing.
async fn embed_subtitle_languages(
    media: &Media,
    mut info: serde_json::Value,
) -> serde_json::Value {
    if !supports_embedded_subtitle_extraction(media) {
        return info;
    }
    // Snapshot the tracks that need a detection so the info can be mutated
    // while each track is extracted and detected.
    let pending: Vec<(usize, serde_json::Value)> = technical_tracks(&info)
        .iter()
        .enumerate()
        .filter(|(_, track)| {
            is_translatable_embedded_track(track) && plex_track_language(track).0 == "und"
        })
        .map(|(index, track)| (index, track.clone()))
        .collect();
    for (index, track) in pending {
        let Ok(srt) = extract_embedded_subtitle_text(media, &track).await else {
            continue;
        };
        let Some(detected) = subtitle_language::detect_from_subtitle_text(&srt) else {
            continue;
        };
        if let Some(track_obj) = info
            .pointer_mut("/media/track")
            .and_then(|tracks| tracks.get_mut(index))
            .and_then(serde_json::Value::as_object_mut)
        {
            track_obj.insert(
                "DetectedLanguage".to_owned(),
                serde_json::json!({
                    "code": detected.code,
                    "confidence": detected.confidence,
                    "method": detected.method,
                }),
            );
        }
    }
    info
}

async fn persist_media_technical_info(
    state: &AppState,
    section: usize,
    root: &PathBuf,
    kind: &str,
    media: &Media,
) -> Result<bool, String> {
    let technical = match cached_media_info(state, media).await {
        Some(info) if !needs_subtitle_detection(&info) => return Ok(false),
        Some(info) => info,
        None => inspect_media(&media.path)
            .await
            .ok_or_else(|| format!("Could not inspect {}", media.path.display()))?,
    };
    let technical = embed_subtitle_languages(media, technical).await;
    if kind == "tv" {
        // TV episodes carry only file-scoped facts: the probe result lands in
        // the episode record, never in an echo of the show metadata.
        use crate::harbinger::metadata_records::{
            read_episode_record, show_directory_for_media, show_id_for, write_episode_record,
            EpisodeRecord, RECORD_VERSION,
        };
        let Some(info) = tv_episode_info(root, &media.path) else {
            return Err(format!(
                "Could not parse episode info for {}",
                media.path.display()
            ));
        };
        let Some(show_directory) = show_directory_for_media(root, &media.path) else {
            return Err(format!(
                "Could not build episode technical path for {}",
                media.path.display()
            ));
        };
        let show_relative = show_directory
            .strip_prefix(root)
            .map_err(|_| format!("Episode is outside its library root: {}", media.path.display()))?
            .to_path_buf();
        let mut record =
            read_episode_record(state, section, root, media).unwrap_or(EpisodeRecord {
                version: RECORD_VERSION,
                show_id: show_id_for(section, &show_relative),
                season: info.season,
                number: info.episode,
                overrides: None,
                technical: None,
            });
        record.technical = Some(technical.clone());
        write_episode_record(state, section, root, media, &record)
            .map_err(|error| format!("Could not save technical metadata: {error}"))?;
        store_media_info(state, media, technical);
        return Ok(true);
    }
    let path = if metadata_records::config_mode(state) {
        config_metadata_sidecar_path(state, &database_media_key(section, &media.id))
    } else {
        metadata_sidecar_info_path(&metadata_group_path(root, &media.path, kind))
    };
    let Some(directory) = path.parent() else {
        return Err(format!(
            "Could not build technical metadata directory for {}",
            media.path.display()
        ));
    };
    std::fs::create_dir_all(directory)
        .map_err(|error| format!("Could not create technical metadata directory: {error}"))?;
    let mut info = read_info_file(&path).unwrap_or_else(|| serde_json::json!({}));
    if !info.is_object() {
        info = serde_json::json!({});
    }
    info.as_object_mut()
        .expect("technical metadata is an object")
        .insert("technical".to_owned(), technical.clone());
    std::fs::write(
        &path,
        serde_json::to_vec_pretty(&info).map_err(|error| error.to_string())?,
    )
    .map_err(|error| format!("Could not save technical metadata: {error}"))?;
    store_media_info(state, media, technical);
    Ok(true)
}

fn metadata_group_title(group: &std::path::Path, root: &PathBuf) -> String {
    if group.is_file() {
        return group
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("Video")
            .to_owned();
    }
    group
        .file_name()
        .and_then(|value| value.to_str())
        .or_else(|| root.file_name().and_then(|value| value.to_str()))
        .unwrap_or("Media")
        .to_owned()
}

fn metadata_search_title(title: &str) -> String {
    let mut words = Vec::new();
    let title = title
        .replace('.', " ")
        .replace('_', " ")
        .replace('-', " ")
        .replace('(', " ")
        .replace(')', " ")
        .replace('[', " ")
        .replace(']', " ");
    for word in title.split_whitespace() {
        let lower = word.to_ascii_lowercase();
        let is_year = word.len() == 4
            && word
                .parse::<u16>()
                .is_ok_and(|year| (1900..=2099).contains(&year));
        let is_release_tag = matches!(
            lower.as_str(),
            "480p"
                | "720p"
                | "1080p"
                | "2160p"
                | "4k"
                | "8k"
                | "bluray"
                | "brrip"
                | "dvdrip"
                | "hdrip"
                | "hdtv"
                | "webrip"
                | "webdl"
                | "web-dl"
                | "x264"
                | "x265"
                | "h264"
                | "h265"
                | "hevc"
                | "remux"
        );
        if is_release_tag || (is_year && !words.is_empty()) {
            break;
        }
        words.push(word);
    }
    words.join(" ")
}

fn normalized_metadata_title(title: &str) -> String {
    metadata_search_title(title)
        .chars()
        .flat_map(char::to_lowercase)
        .filter(|character| character.is_alphanumeric())
        .collect()
}

fn metadata_title_year(title: &str) -> Option<&str> {
    title
        .split(|character: char| !character.is_ascii_digit())
        .find(|part| {
            part.len() == 4
                && part
                    .parse::<u16>()
                    .is_ok_and(|year| (1900..=2099).contains(&year))
        })
}

fn metadata_result_score(title: &str, result: &serde_json::Value, kind: &str) -> i32 {
    let candidate = if kind == "tv" {
        result.get("name").or_else(|| result.get("original_name"))
    } else {
        result.get("title").or_else(|| result.get("original_title"))
    }
    .and_then(serde_json::Value::as_str)
    .unwrap_or_default();
    let expected = normalized_metadata_title(title);
    let actual = normalized_metadata_title(candidate);
    if expected.is_empty() || actual.is_empty() {
        return 0;
    }
    let mut score = if expected == actual {
        100
    } else if expected.contains(&actual) || actual.contains(&expected) {
        70
    } else {
        let expected_words = metadata_search_title(title)
            .split_whitespace()
            .map(str::to_lowercase)
            .collect::<Vec<_>>();
        let actual_words = metadata_search_title(candidate)
            .split_whitespace()
            .map(str::to_lowercase)
            .collect::<Vec<_>>();
        let overlap = expected_words
            .iter()
            .filter(|word| actual_words.contains(word))
            .count();
        (60 * overlap / expected_words.len().max(1)) as i32
    };
    let expected_year = metadata_title_year(title);
    let candidate_year = result
        .get(if kind == "tv" {
            "first_air_date"
        } else {
            "release_date"
        })
        .and_then(serde_json::Value::as_str)
        .and_then(metadata_title_year);
    if let Some(year) = expected_year {
        score += if candidate_year == Some(year) {
            15
        } else {
            -10
        };
    }
    score
}

fn best_metadata_result<'a>(
    results: &'a [serde_json::Value],
    title: &str,
    kind: &str,
) -> Option<(&'a serde_json::Value, i32)> {
    results
        .iter()
        .map(|result| (result, metadata_result_score(title, result, kind)))
        .reduce(|best, candidate| {
            if candidate.1 > best.1 {
                candidate
            } else {
                best
            }
        })
        .filter(|(_, score)| *score >= 40)
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct TvEpisodeInfo {
    pub(crate) season: u32,
    pub(crate) episode: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) episode_end: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) episode_title: Option<String>,
}

async fn tmdb_tv_show_details(
    client: &reqwest::Client,
    token: &str,
    metadata: &serde_json::Value,
) -> Option<serde_json::Value> {
    let id = metadata.get("id")?.as_u64()?;
    let response = client
        .get(endpoint(&format!("https://api.themoviedb.org/3/tv/{id}")).as_str())
        .bearer_auth(token)
        .query(&[
            ("language", "en-US"),
            ("append_to_response", "content_ratings"),
        ])
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    response.json().await.ok()
}

fn merge_tv_show_details(
    metadata: &serde_json::Value,
    details: &serde_json::Value,
) -> serde_json::Value {
    let mut metadata = metadata.clone();
    if let (Some(target), Some(details)) = (metadata.as_object_mut(), details.as_object()) {
        target.extend(details.clone());
    }
    metadata
}

pub(crate) fn tv_episode_info(root: &PathBuf, media: &std::path::Path) -> Option<TvEpisodeInfo> {
    let stem = media.file_stem()?.to_str()?;
    let (season_from_name, episode, marker_end) = tv_episode_marker(stem)?;
    let season = media
        .strip_prefix(root)
        .ok()?
        .components()
        .filter_map(|component| component.as_os_str().to_str())
        .find_map(parse_tv_season_directory)
        .or(season_from_name)
        .unwrap_or(1);
    Some(TvEpisodeInfo {
        season,
        episode: episode.0,
        episode_end: episode.1,
        episode_title: clean_episode_title(&stem[marker_end..]),
    })
}

fn media_has_season_directory(root: &std::path::Path, media: &std::path::Path) -> bool {
    let Ok(relative) = media.strip_prefix(root) else {
        return false;
    };
    let components = relative
        .components()
        .filter_map(|component| component.as_os_str().to_str())
        .collect::<Vec<_>>();
    components
        .iter()
        .take(components.len().saturating_sub(1))
        .any(|name| parse_tv_season_directory(name).is_some())
}

pub(crate) fn tv_season_number(root: &PathBuf, media_path: &std::path::Path) -> Option<u32> {
    tv_episode_info(root, media_path)
        .map(|episode| episode.season)
        .or_else(|| {
            media_path
                .strip_prefix(root)
                .ok()?
                .components()
                .filter_map(|component| component.as_os_str().to_str())
                .find_map(parse_tv_season_directory)
        })
        .or(Some(1))
}

pub(crate) fn tv_season_directory(
    show_directory: &std::path::Path,
    season: u32,
    episode_path: &std::path::Path,
) -> PathBuf {
    let physical_directory = episode_path.parent();
    if physical_directory
        .and_then(std::path::Path::file_name)
        .and_then(|name| name.to_str())
        .and_then(parse_tv_season_directory)
        == Some(season)
    {
        physical_directory.unwrap_or(show_directory).to_path_buf()
    } else {
        show_directory.join(format!("Season {season:02}"))
    }
}

pub(crate) fn tv_show_title(root: &PathBuf, media: &std::path::Path) -> String {
    let relative = media.strip_prefix(root).unwrap_or(media);
    let components = relative
        .components()
        .filter_map(|component| match component {
            Component::Normal(value) => value.to_str(),
            _ => None,
        })
        .collect::<Vec<_>>();
    if components.len() > 1 {
        if parse_tv_season_directory(components[0]).is_some() {
            return root
                .file_name()
                .and_then(|value| value.to_str())
                .unwrap_or("TV Shows")
                .to_owned();
        }
        return components[0].to_owned();
    }
    let stem = media
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("Episode");
    if let Some((_, _, marker_start)) = tv_episode_marker(stem) {
        let prefix = stem[..marker_start]
            .trim_end_matches([' ', '.', '_', '-'])
            .replace(['.', '_'], " ");
        if !prefix.trim().is_empty() {
            return prefix.trim().to_owned();
        }
    }
    root.file_name()
        .and_then(|value| value.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or(stem)
        .to_owned()
}

fn parse_tv_season_directory(name: &str) -> Option<u32> {
    let normalized_name = name.trim().replace(['.', '_', '-'], " ");
    let normalized = normalized_name.split_whitespace().collect::<Vec<_>>();
    if normalized.len() == 1 && normalized[0].eq_ignore_ascii_case("specials") {
        return Some(0);
    }
    if normalized.len() == 2 && normalized[0].eq_ignore_ascii_case("season") {
        return normalized[1].parse().ok();
    }
    None
}

fn parse_tv_episode_marker(stem: &str) -> Option<(Option<u32>, (u32, Option<u32>), usize)> {
    let bytes = stem.as_bytes();
    for start in 0..bytes.len() {
        if !bytes[start].eq_ignore_ascii_case(&b's')
            || (start > 0 && bytes[start - 1].is_ascii_alphanumeric())
        {
            continue;
        }
        let Some((season, after_season)) = parse_digits(bytes, start + 1) else {
            continue;
        };
        if bytes.get(after_season)?.to_ascii_lowercase() != b'e' {
            continue;
        }
        let Some((episode, after_episode)) = parse_digits(bytes, after_season + 1) else {
            continue;
        };
        let (episode_end, marker_end) = if bytes.get(after_episode) == Some(&b'-')
            && bytes
                .get(after_episode + 1)
                .is_some_and(|byte| byte.eq_ignore_ascii_case(&b'e'))
        {
            if let Some((end, marker_end)) = parse_digits(bytes, after_episode + 2) {
                (Some(end), marker_end)
            } else {
                (None, after_episode)
            }
        } else {
            (None, after_episode)
        };
        return Some((Some(season), (episode, episode_end), marker_end));
    }
    for start in 0..bytes.len() {
        if start + 7 > bytes.len() || !bytes[start..start + 7].eq_ignore_ascii_case(b"episode") {
            continue;
        }
        let mut number_start = start + 7;
        while bytes
            .get(number_start)
            .is_some_and(|byte| byte.is_ascii_whitespace() || matches!(byte, b'.' | b'-' | b'#'))
        {
            number_start += 1;
        }
        if let Some((episode, marker_end)) = parse_digits(bytes, number_start) {
            return Some((None, (episode, None), marker_end));
        }
    }
    None
}

/// Single episode-recognition entry point for every UI, metadata, Plex, and marker surface.
///
/// Callers must use this instead of the individual parsers so a filename accepted in one place is
/// accepted everywhere.
pub(crate) fn tv_episode_marker(stem: &str) -> Option<(Option<u32>, (u32, Option<u32>), usize)> {
    parse_tv_episode_marker(stem).or_else(|| trailing_episode_marker(stem))
}

fn trailing_episode_marker(stem: &str) -> Option<(Option<u32>, (u32, Option<u32>), usize)> {
    let bytes = stem.as_bytes();
    let mut end = bytes.len();
    while end > 0 && bytes[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    let start = bytes[..end]
        .iter()
        .rposition(|byte| !byte.is_ascii_digit())
        .map_or(0, |index| index + 1);
    if start == end || end - start > 3 {
        return None;
    }
    if start > 0 {
        let separator = bytes[start - 1];
        if separator.is_ascii_alphanumeric() || matches!(separator, b'(' | b')' | b']') {
            return None;
        }
    }
    let episode = std::str::from_utf8(&bytes[start..end])
        .ok()?
        .parse::<u32>()
        .ok()
        .filter(|episode| *episode > 0)?;
    Some((None, (episode, None), start))
}

fn parse_digits(bytes: &[u8], start: usize) -> Option<(u32, usize)> {
    let mut end = start;
    while end < bytes.len() && bytes[end].is_ascii_digit() && end - start < 3 {
        end += 1;
    }
    if end == start {
        return None;
    }
    Some((
        std::str::from_utf8(&bytes[start..end]).ok()?.parse().ok()?,
        end,
    ))
}

fn clean_episode_title(value: &str) -> Option<String> {
    let title = value
        .trim_start_matches(|character: char| {
            character == '-' || character == '_' || character == '.' || character.is_whitespace()
        })
        .trim();
    (!title.is_empty()).then(|| title.to_owned())
}

async fn store_metadata_sidecar(
    state: &AppState,
    folder: &PathBuf,
    group_path: &std::path::Path,
    title: &str,
    media: &Media,
    metadata: &serde_json::Value,
) -> Result<(), std::io::Error> {
    let media_directory = if group_path.is_file() {
        group_path.parent().unwrap_or(folder)
    } else {
        group_path
    };
    let directory = media_directory.join(".hbgr");
    tokio::fs::create_dir_all(&directory).await?;
    let tv_show =
        metadata.get("first_air_date").is_some() || metadata.get("number_of_seasons").is_some();
    let path = media
        .path
        .strip_prefix(folder)
        .unwrap_or(&media.path)
        .to_string_lossy();
    let episode = (!tv_show)
        .then(|| tv_episode_info(folder, &media.path))
        .flatten();
    let show_id = read_sidecar_info(media_directory)
        .await
        .and_then(|value| value.get("show_id")?.as_str().map(str::to_owned));
    let technical = if tv_show {
        None
    } else {
        match read_info_file(&directory.join("data.json"))
            .and_then(|info| info.get("technical").cloned())
        {
            Some(technical) => Some(technical),
            None => inspect_media(&media.path).await,
        }
    };
    let info = MediaInfo {
        title: title.to_owned(),
        media_path: (!tv_show).then(|| path.into_owned()),
        description: json_string(metadata, "overview"),
        release_date: json_string(metadata, "release_date"),
        first_air_date: json_string(metadata, "first_air_date"),
        number_of_seasons: json_i64(metadata, "number_of_seasons"),
        number_of_episodes: json_i64(metadata, "number_of_episodes"),
        season: episode.as_ref().map(|value| value.season),
        episode: episode.as_ref().map(|value| value.episode),
        episode_end: episode.as_ref().and_then(|value| value.episode_end),
        episode_title: episode.and_then(|value| value.episode_title),
        metadata_json: metadata.clone(),
        technical,
        show_id,
    };
    let contents = serde_json::to_string_pretty(&info).map_err(std::io::Error::other)?;
    let result = tokio::fs::write(directory.join("data.json"), contents).await;
    if result.is_ok() {
        if let Some((section, _)) = media_library(state, media) {
            crate::plex::api::invalidate_section_metadata(state, section);
        }
    }
    result
}

#[derive(Serialize)]
struct MediaInfo {
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    media_path: Option<String>,
    description: String,
    release_date: String,
    first_air_date: String,
    number_of_seasons: Option<i64>,
    number_of_episodes: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    season: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    episode: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    episode_end: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    episode_title: Option<String>,
    metadata_json: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    technical: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    show_id: Option<String>,
}

fn location_from_metadata(metadata: &isobmff::metadata::Metadata) -> Option<String> {
    for item in &metadata.items {
        match item {
            isobmff::metadata::MetadataItem::Location(location) => {
                return Some(location.as_str().to_owned());
            }
            isobmff::metadata::MetadataItem::Loci(loci) => {
                let latitude = loci.latitude_degrees();
                let longitude = loci.longitude_degrees();
                let altitude = loci.altitude_metres();
                return Some(format!("{latitude:+.6}{longitude:+.6}{altitude:+.6}/"));
            }
            _ => {}
        }
    }
    None
}

/// Read QuickTime `©xyz` and 3GPP `loci` location boxes without spawning
/// FFprobe. The resulting ISO-6709 string uses the same representation as
/// FFprobe's `location` and `location-eng` tags.
fn mp4_location(path: &std::path::Path) -> Option<String> {
    use isobmff::driver::{DriverStep, FileReader};
    use isobmff::ReaderConfig;

    let file = std::fs::File::open(path).ok()?;
    let limits = isobmff::Limits::for_profile(broadcast_core::Profile::Server);
    let mut reader = FileReader::new(file, ReaderConfig::new(limits)).ok()?;
    for _ in 0..64 {
        match reader.step().ok()? {
            DriverStep::Metadata(found) => {
                for scope in std::iter::once(&found.movie)
                    .chain(found.tracks.iter().map(|(_, metadata)| metadata))
                {
                    if let Some(location) = location_from_metadata(scope) {
                        return Some(location);
                    }
                }
                return None;
            }
            DriverStep::Done => return None,
            _ => {}
        }
    }
    None
}

/// In-process inspection cache: probing the same unchanged file repeatedly (a
/// second scan pass, the frame-cover warm-up, an item opened twice) must not
/// pay for ffprobe again. Entries are validated against the file's size and
/// mtime; past the cap the whole cache is dropped — it is a convenience, not
/// a store.
const INSPECT_CACHE_LIMIT: usize = 4096;

type InspectCacheEntry = ((u64, SystemTime), Option<serde_json::Value>);

static INSPECT_CACHE: OnceLock<Mutex<HashMap<PathBuf, InspectCacheEntry>>> = OnceLock::new();

fn inspect_cache() -> &'static Mutex<HashMap<PathBuf, InspectCacheEntry>> {
    INSPECT_CACHE.get_or_init(Default::default)
}

pub(crate) async fn inspect_media(path: &std::path::Path) -> Option<serde_json::Value> {
    let fingerprint = tokio::fs::metadata(path).await.ok().map(|metadata| {
        (
            metadata.len(),
            metadata.modified().unwrap_or(UNIX_EPOCH),
        )
    });
    if let Some(fingerprint) = &fingerprint {
        if let Ok(cache) = inspect_cache().lock() {
            if let Some((cached, result)) = cache.get(path) {
                if cached == fingerprint {
                    return result.clone();
                }
            }
        }
    }
    let started = Instant::now();
    let inspect_path = path.to_owned();
    let result = tokio::task::spawn_blocking(move || {
        let report = vuio_media_info::inspect(&inspect_path).ok()?;
        let mut json: serde_json::Value = serde_json::from_str(&report.to_json().ok()?).ok()?;
        if !report.menus.is_empty() {
            json["menus"] = serde_json::to_value(&report.menus).ok()?;
        }
        if inspect_path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                matches!(
                    extension.to_ascii_lowercase().as_str(),
                    "mp4" | "mov" | "m4v" | "hevc"
                )
            })
        {
            if let Some(location) = mp4_location(&inspect_path) {
                json["format"]["tags"]["location"] = serde_json::json!(location.clone());
                json["format"]["tags"]["location-eng"] = serde_json::json!(location);
            }
        }
        Some(json)
    })
    .await
    .ok()
    .flatten();
    if result.is_some() {
        if let (Some(fingerprint), Ok(mut cache)) = (fingerprint, inspect_cache().lock()) {
            if cache.len() >= INSPECT_CACHE_LIMIT {
                cache.clear();
            }
            cache.insert(path.to_owned(), (fingerprint, result.clone()));
        }
    }
    let elapsed_ms = started.elapsed().as_millis();
    if elapsed_ms > 250 {
        info!(
            path = %path.display(),
            elapsed_ms,
            inspected = result.is_some(),
            "media inspection completed"
        );
    }
    result
}

#[cfg(test)]
mod media_info_language_tests {
    use std::io::Write;

    fn element(id: &[u8], payload: &[u8]) -> Vec<u8> {
        assert!(payload.len() < 0x7F);
        let mut out = id.to_vec();
        out.push(0x80 | payload.len() as u8);
        out.extend_from_slice(payload);
        out
    }

    fn text_track(number: u8, legacy: Option<&[u8]>, bcp47: Option<&[u8]>) -> Vec<u8> {
        let mut entry = element(&[0xD7], &[number]); // TrackNumber
        entry.extend(element(&[0x83], &[17])); // TrackType = subtitle
        entry.extend(element(&[0x86], b"S_TEXT/UTF8")); // CodecID
        if let Some(language) = legacy {
            entry.extend(element(&[0x22, 0xB5, 0x9C], language));
        }
        if let Some(language) = bcp47 {
            entry.extend(element(&[0x22, 0xB5, 0x9D], language));
        }
        element(&[0xAE], &entry)
    }

    /// A BCP 47-only Matroska track language must survive inspection without
    /// the former header-reading workaround (vuio-media-info issue #6).
    #[test]
    fn vuio_reports_matroska_language_from_bcp47() {
        let mut tracks = Vec::new();
        tracks.extend(text_track(1, None, Some(b"en")));
        tracks.extend(text_track(2, Some(b"jpn"), Some(b"ja")));
        tracks.extend(text_track(3, Some(b"kor\0\0"), None));
        let segment = element(&[0x16, 0x54, 0xAE, 0x6B], &tracks);

        let path = std::env::temp_dir().join(format!(
            "harbinger-vuio-language-{}.mkv",
            std::process::id()
        ));
        {
            let mut file = std::fs::File::create(&path).unwrap();
            file.write_all(&[0x1A, 0x45, 0xDF, 0xA3, 0x84, 0x42, 0x86, 0x81, 0x01])
                .unwrap();
            file.write_all(&element(&[0x18, 0x53, 0x80, 0x67], &segment))
                .unwrap();
        }
        let json = vuio_media_info::inspect(&path).unwrap().to_json().unwrap();
        let _ = std::fs::remove_file(&path);
        let info: serde_json::Value = serde_json::from_str(&json).unwrap();
        let languages: Vec<Option<&str>> = info["media"]["track"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|track| track["@type"] == "Text")
            .map(|track| track["Language"].as_str())
            .collect();
        assert_eq!(languages, [Some("en"), Some("ja"), Some("kor")]);
    }

    #[test]
    fn mp4_location_reads_three_gpp_loci() {
        let longitude = (106.6927_f64 * 65536.0) as i32;
        let latitude = (10.7834_f64 * 65536.0) as i32;
        let mut loci_payload = vec![0; 6];
        loci_payload.push(0);
        loci_payload.push(0);
        for value in [longitude, latitude, 0] {
            loci_payload.extend_from_slice(&value.to_be_bytes());
        }
        loci_payload.extend_from_slice(b"earth\0");
        loci_payload.push(0);
        let loci = isobmff::metadata::Loci::parse_body(&loci_payload).unwrap();
        let mut metadata = isobmff::metadata::Metadata::default();
        metadata
            .items
            .push(isobmff::metadata::MetadataItem::Loci(loci));
        let location = super::location_from_metadata(&metadata).expect("loci location");
        assert_eq!(location, "+10.783386+106.692688+0.000000/");
    }
}

pub(crate) fn technical_tracks(info: &serde_json::Value) -> &[serde_json::Value] {
    info.get("media")
        .and_then(|media| media.get("track"))
        .and_then(serde_json::Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default()
}

pub(crate) fn technical_text<'a>(track: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    track.get(key).and_then(serde_json::Value::as_str)
}

fn technical_bitrate_kbps(track: &serde_json::Value) -> Option<u64> {
    technical_text(track, "BitRate")
        .or_else(|| technical_text(track, "BitRate_Nominal"))
        .and_then(|value| value.parse::<u64>().ok())
        .map(|bits_per_second| bits_per_second / 1000)
}

fn average_bitrate_kbps(size_bytes: u64, duration_ms: i64) -> Option<u64> {
    let duration_ms = u128::try_from(duration_ms).ok()?;
    if duration_ms == 0 {
        return None;
    }
    let bits = u128::from(size_bytes).checked_mul(8)?;
    u64::try_from((bits + duration_ms / 2) / duration_ms).ok()
}

pub(crate) fn technical_track_id(track: &serde_json::Value) -> u64 {
    technical_text(track, "StreamOrder")
        .or_else(|| technical_text(track, "ID"))
        .and_then(|id| id.parse::<u64>().ok())
        .unwrap_or_default()
}

pub(crate) fn technical_duration_ms(info: &serde_json::Value) -> Option<i64> {
    technical_tracks(info)
        .iter()
        .find(|track| technical_text(track, "@type") == Some("General"))
        .and_then(|track| technical_text(track, "Duration"))
        .and_then(|seconds| seconds.parse::<f64>().ok())
        .filter(|seconds| seconds.is_finite() && *seconds > 0.0)
        .map(|seconds| (seconds * 1000.0).round() as i64)
}

fn insert_technical_text(
    summary: &mut serde_json::Map<String, serde_json::Value>,
    track: &serde_json::Value,
    source: &str,
    label: &str,
) {
    if let Some(value) = technical_text(track, source).filter(|value| !value.is_empty()) {
        summary.insert(label.to_owned(), serde_json::json!(value));
    }
}

fn insert_technical_bitrate(
    summary: &mut serde_json::Map<String, serde_json::Value>,
    track: &serde_json::Value,
    label: &str,
) {
    if let Some(bitrate) = technical_bitrate_kbps(track) {
        summary.insert(
            label.to_owned(),
            serde_json::json!(format!("{bitrate} kbps")),
        );
    }
}

fn technical_track_json(track: &serde_json::Value) -> serde_json::Value {
    let mut item = serde_json::Map::new();
    let (language_code, language_name) = plex_track_language(track);
    if language_code != "und" {
        item.insert(
            "Language".to_owned(),
            serde_json::json!(format!("{language_name} ({language_code})")),
        );
    }
    for (source, label) in [
        ("Format", "Format"),
        ("Format_Profile", "Profile"),
        ("Format_Level", "Level"),
        ("CodecID", "Codec ID"),
        ("BitDepth", "Bit depth"),
        ("ColorSpace", "Color space"),
        ("ChromaSubsampling", "Chroma subsampling"),
        ("ScanType", "Scan type"),
        ("HDR_Format", "HDR format"),
        ("DisplayAspectRatio", "Aspect ratio"),
        ("FrameRate", "Frame rate"),
        ("ChannelLayout", "Channel layout"),
        ("Channels", "Channels"),
        ("Title", "Title"),
        ("Default", "Default"),
        ("Forced", "Forced"),
    ] {
        insert_technical_text(&mut item, track, source, label);
    }
    let width = technical_text(track, "Width")
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or_default();
    let height = technical_text(track, "Height")
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or_default();
    if width > 0 && height > 0 {
        item.insert(
            "Resolution".to_owned(),
            serde_json::json!(format!("{width}×{height}")),
        );
    }
    if let Some(rate) = technical_text(track, "SamplingRate")
        .and_then(|value| value.parse::<f64>().ok())
        .filter(|rate| *rate > 0.0)
    {
        item.insert(
            "Sample rate".to_owned(),
            serde_json::json!(format!("{:.1} kHz", rate / 1000.0)),
        );
    }
    insert_technical_bitrate(&mut item, track, "Bit rate");
    serde_json::Value::Object(item)
}

pub(crate) fn technical_summary(info: &serde_json::Value) -> serde_json::Value {
    let mut summary = serde_json::Map::new();
    let tracks = technical_tracks(info);
    if let Some(general) = tracks
        .iter()
        .find(|track| technical_text(track, "@type") == Some("General"))
    {
        if let Some(container) =
            technical_text(general, "Format").or_else(|| technical_text(general, "CodecID"))
        {
            summary.insert("Container".to_owned(), serde_json::json!(container));
        }
        if let Some(duration) = technical_duration_ms(info) {
            summary.insert(
                "Duration".to_owned(),
                serde_json::json!(format_clock_ms(duration)),
            );
        }
        if let Some(size) =
            technical_text(general, "FileSize").and_then(|value| value.parse::<u64>().ok())
        {
            summary.insert(
                "Size".to_owned(),
                serde_json::json!(format_file_size(size)),
            );
        }
        insert_technical_bitrate(&mut summary, general, "Overall bitrate");
        insert_technical_text(&mut summary, general, "Title", "Title");
        insert_technical_text(&mut summary, general, "Encoded_Date", "Encoded date");
        insert_technical_text(
            &mut summary,
            general,
            "Encoded_Application",
            "Writing application",
        );
    }
    if let Some(video) = tracks
        .iter()
        .find(|track| technical_text(track, "@type") == Some("Video"))
    {
        if let Some(codec) =
            technical_text(video, "Format").or_else(|| technical_text(video, "CodecID"))
        {
            summary.insert("Video codec".to_owned(), serde_json::json!(codec));
        }
        let width = technical_text(video, "Width")
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or_default();
        let height = technical_text(video, "Height")
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or_default();
        if width > 0 && height > 0 {
            summary.insert(
                "Resolution".to_owned(),
                serde_json::json!(format!("{width}×{height}")),
            );
        }
        insert_technical_text(&mut summary, video, "FrameRate", "Frame rate");
        insert_technical_text(&mut summary, video, "Format_Profile", "Video profile");
        insert_technical_text(&mut summary, video, "Format_Level", "Video level");
        insert_technical_text(&mut summary, video, "DisplayAspectRatio", "Aspect ratio");
        insert_technical_text(&mut summary, video, "BitDepth", "Bit depth");
        insert_technical_text(&mut summary, video, "ColorSpace", "Color space");
        insert_technical_text(
            &mut summary,
            video,
            "ChromaSubsampling",
            "Chroma subsampling",
        );
        insert_technical_text(&mut summary, video, "HDR_Format", "HDR format");
        insert_technical_text(&mut summary, video, "ScanType", "Scan type");
        insert_technical_bitrate(&mut summary, video, "Video bitrate");
    }
    if let Some(audio) = tracks
        .iter()
        .find(|track| technical_text(track, "@type") == Some("Audio"))
    {
        if let Some(codec) =
            technical_text(audio, "CodecID").or_else(|| technical_text(audio, "Format"))
        {
            summary.insert("Audio codec".to_owned(), serde_json::json!(codec));
        }
        insert_technical_bitrate(&mut summary, audio, "Audio bitrate");
        if let Some(rate) = technical_text(audio, "SamplingRate")
            .and_then(|value| value.parse::<f64>().ok())
            .filter(|rate| *rate > 0.0)
        {
            summary.insert(
                "Sample rate".to_owned(),
                serde_json::json!(format!("{:.1} kHz", rate / 1000.0)),
            );
        }
        if let Some(channels) =
            technical_text(audio, "Channels").and_then(|value| value.parse::<u64>().ok())
        {
            summary.insert("Channels".to_owned(), serde_json::json!(channels));
        }
        let (language_code, language_name) = plex_track_language(audio);
        if language_code != "und" {
            summary.insert(
                "Audio language".to_owned(),
                serde_json::json!(format!("{language_name} ({language_code})")),
            );
        }
        insert_technical_text(&mut summary, audio, "ChannelLayout", "Channel layout");
        insert_technical_text(&mut summary, audio, "Title", "Audio title");
        insert_technical_text(&mut summary, audio, "Default", "Audio default");
        insert_technical_text(&mut summary, audio, "Forced", "Audio forced");
    }
    let video_tracks = tracks
        .iter()
        .filter(|track| technical_text(track, "@type") == Some("Video"))
        .map(technical_track_json)
        .collect::<Vec<_>>();
    let audio_tracks = tracks
        .iter()
        .filter(|track| technical_text(track, "@type") == Some("Audio"))
        .map(technical_track_json)
        .collect::<Vec<_>>();
    let subtitle_tracks = tracks
        .iter()
        .filter(|track| technical_text(track, "@type") == Some("Text"))
        .map(technical_track_json)
        .collect::<Vec<_>>();
    for (label, tracks) in [
        ("Video tracks", video_tracks),
        ("Audio tracks", audio_tracks),
        ("Subtitle tracks", subtitle_tracks),
    ] {
        if !tracks.is_empty() {
            summary.insert(label.to_owned(), serde_json::Value::Array(tracks));
        }
    }
    let chapters = info
        .get("menus")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|menu| menu.get("chapters").and_then(serde_json::Value::as_array))
        .flatten()
        .filter_map(|chapter| {
            let timestamp = chapter
                .get("timestamp_ms")
                .and_then(serde_json::Value::as_f64)?;
            let title = chapter
                .get("title")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("Chapter");
            Some(serde_json::json!({
                "Start": format_clock_ms(timestamp.max(0.0) as i64),
                "Title": title,
            }))
        })
        .collect::<Vec<_>>();
    if !chapters.is_empty() {
        summary.insert("Chapters".to_owned(), serde_json::Value::Array(chapters));
    }
    serde_json::Value::Object(summary)
}

pub(crate) async fn audio_technical_summary(path: &std::path::Path) -> Option<serde_json::Value> {
    let info = tokio::time::timeout(Duration::from_secs(10), inspect_media(path))
        .await
        .ok()
        .flatten()?;
    Some(technical_summary(&info))
}

/// Clock layout for elapsed time: `h:mm:ss` over an hour, `m:ss` below.
/// The single implementation behind every duration label; callers convert
/// their own time units before calling.
pub(crate) fn format_clock_seconds(total_seconds: u64) -> String {
    let hours = total_seconds / 3600;
    let minutes = (total_seconds % 3600) / 60;
    let seconds = total_seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes}:{seconds:02}")
    }
}

fn format_clock_ms(duration_ms: i64) -> String {
    format_clock_seconds((duration_ms.max(0) / 1000) as u64)
}

/// File-size label: `123 B` below 1 KiB, one-decimal `KiB/MiB/GiB/TiB` above.
pub(crate) fn format_file_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

pub(crate) fn find_media_part(state: &AppState, id: &str) -> Option<Media> {
    let id = id.parse::<u64>().ok()?;
    media_snapshot(state)
        .iter()
        .find(|media| plex_part_id(media) == id)
        .cloned()
}

pub(crate) fn iso_639_2_bibliographic_alias(code: &str) -> Option<&'static str> {
    match code {
        "alb" => Some("sqi"),
        "arm" => Some("hye"),
        "baq" => Some("eus"),
        "bur" => Some("mya"),
        "chi" => Some("zho"),
        "cze" => Some("ces"),
        "dut" => Some("nld"),
        "fre" => Some("fra"),
        "geo" => Some("kat"),
        "ger" => Some("deu"),
        "gre" => Some("ell"),
        "ice" => Some("isl"),
        "mac" => Some("mkd"),
        "mao" => Some("mri"),
        "may" => Some("msa"),
        "per" => Some("fas"),
        "rum" => Some("ron"),
        "slo" => Some("slk"),
        "tib" => Some("bod"),
        "wel" => Some("cym"),
        _ => None,
    }
}

#[derive(Clone, Copy)]
struct PlexBilingualStream {
    extension: &'static str,
    pending: bool,
    generating: bool,
}

pub(crate) async fn add_plex_technical_metadata(
    state: &AppState,
    item: &mut serde_json::Value,
    media: &Media,
) {
    let info = media_info_for(state, media)
        .await
        .unwrap_or_else(|| serde_json::json!({"media": {"track": []}}));
    let (
        _bilingual_enabled,
        audio_language_primary,
        audio_language_secondary,
        subtitle_language_primary,
        _subtitle_language_secondary,
    ) = effective_plex_language_settings(state);
    let subtitle_default_language = if subtitle_language_primary == "off" {
        state
            .config
            .lock()
            .map(|config| config.subtitle_language_primary.clone())
            .unwrap_or_else(|_| subtitle_language_primary.clone())
    } else {
        subtitle_language_primary
    };
    let (enabled, language_primary, language_secondary) = configured_bilingual_languages(state);
    let downloaded_subtitles = state
        .db
        .lock()
        .ok()
        .map(|db| subtitle_provider::downloaded_subtitles_for_media(&db, &media.id))
        .unwrap_or_default();
    let external_subtitles = if enabled {
        let _ =
            ensure_merged_bilingual_sidecar(state, media, &language_primary, &language_secondary)
                .await;
        external_subtitle_files(&media.path).await
    } else {
        external_subtitle_files(&media.path)
            .await
            .into_iter()
            .filter(|path| external_subtitle_pair(&media.path, path).is_none())
            .collect()
    };
    // A downloaded subtitle written beside the media is listed once, as its
    // downloaded stream, not again as an external file
    // (@rules.subtitles.downloaded_storage).
    let downloaded_paths = downloaded_subtitles
        .iter()
        .filter_map(|downloaded| downloaded.storage_path.as_deref())
        .collect::<Vec<_>>();
    let external_subtitles = external_subtitles
        .into_iter()
        .filter(|path| {
            !downloaded_paths
                .iter()
                .any(|owned| std::path::Path::new(owned) == path)
        })
        .collect::<Vec<_>>();
    let has_requested_bilingual_file = external_subtitles.iter().any(|path| {
        external_subtitle_pair(&media.path, path).is_some_and(|(first, second)| {
            first == language_primary && second == language_secondary
        })
    });
    let saved_translation_extension = ["srt", "vtt", "ass"].into_iter().find(|extension| {
        configured_bilingual_subtitle_path(
            state,
            media,
            &language_primary,
            &language_secondary,
            extension,
        )
        .is_file()
    });
    let has_checkpoint =
        bilingual_checkpoint_path(state, media, &language_primary, &language_secondary).is_file();
    let selected_stream_id = stored_plex_stream_selection(state, media)
        .and_then(|selection| selection.subtitle_stream_id);
    let translated_stream_id =
        plex_translated_subtitle_id(media, &language_primary, &language_secondary);
    let selected_checkpoint = selected_stream_id == Some(translated_stream_id);
    let translation_stream =
        (enabled && language_primary != language_secondary && !has_requested_bilingual_file)
            .then_some(PlexBilingualStream {
                extension: saved_translation_extension.unwrap_or("srt"),
                pending: saved_translation_extension.is_none()
                    && (!has_checkpoint || !selected_checkpoint),
                generating: saved_translation_extension.is_none()
                    && has_checkpoint
                    && selected_checkpoint,
            });
    let selection = stored_plex_stream_selection(state, media);
    apply_plex_technical_metadata(
        item,
        media,
        &info,
        &external_subtitles,
        selection,
        &audio_language_primary,
        audio_language_secondary.as_deref(),
        &language_primary,
        &language_secondary,
        &subtitle_default_language,
        translation_stream,
        &downloaded_subtitles,
    );
}

fn plex_stream_is_subtitle(stream: &serde_json::Value) -> bool {
    stream.get("streamType").and_then(serde_json::Value::as_u64) == Some(3)
}

fn plex_stream_is_pending_bilingual(stream: &serde_json::Value) -> bool {
    stream.get("pending").and_then(serde_json::Value::as_bool) == Some(true)
}

fn plex_default_subtitle_stream_id(streams: &[serde_json::Value], language: &str) -> Option<u64> {
    if language == "off" {
        return None;
    }
    let subtitles = streams
        .iter()
        .filter(|stream| {
            plex_stream_is_subtitle(stream) && !plex_stream_is_pending_bilingual(stream)
        })
        .collect::<Vec<_>>();
    let preferred_code = plex_language(language).0;
    let preferred = if preferred_code == "und" {
        None
    } else {
        subtitles.iter().find(|stream| {
            stream
                .get("languageTag")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|tag| plex_language(tag).0 == preferred_code)
        })
    };
    subtitles
        .iter()
        .find(|stream| stream.get("bilingual").and_then(serde_json::Value::as_bool) == Some(true))
        .or_else(|| preferred)
        .and_then(|stream| stream.get("id").and_then(serde_json::Value::as_u64))
}

fn apply_plex_technical_metadata(
    item: &mut serde_json::Value,
    media: &Media,
    info: &serde_json::Value,
    external_subtitles: &[PathBuf],
    selection: Option<PlexStreamSelection>,
    audio_language_primary: &str,
    audio_language_secondary: Option<&str>,
    language_primary: &str,
    language_secondary: &str,
    subtitle_default_language: &str,
    translation_stream: Option<PlexBilingualStream>,
    downloaded_subtitles: &[subtitle_provider::DownloadedSubtitle],
) {
    let tracks = technical_tracks(info);
    let duration = technical_duration_ms(&info)
        .or_else(|| item.get("duration").and_then(serde_json::Value::as_i64))
        .unwrap_or_default();
    let selected_stream_id = |stream_type: &str| {
        tracks
            .iter()
            .filter(|track| technical_text(track, "@type") == Some(stream_type))
            .find(|track| technical_text(track, "Default") == Some("Yes"))
            .or_else(|| {
                tracks
                    .iter()
                    .find(|track| technical_text(track, "@type") == Some(stream_type))
            })
            .map(|track| technical_track_id(track))
    };
    let selected_video = selected_stream_id("Video");
    let preferred_audio = [Some(audio_language_primary), audio_language_secondary]
        .into_iter()
        .flatten()
        .find_map(|language| {
            tracks
                .iter()
                .find(|track| {
                    technical_text(track, "@type") == Some("Audio")
                        && plex_track_language(track).0 == language
                })
                .map(technical_track_id)
        });
    let selected_audio = preferred_audio.or_else(|| selected_stream_id("Audio"));
    let audio_track_count = tracks
        .iter()
        .filter(|track| technical_text(track, "@type") == Some("Audio"))
        .count();
    if let Some(metadata) = item.as_object_mut() {
        metadata.insert("duration".to_owned(), serde_json::json!(duration));
    }
    let Some(media_json) = item
        .get_mut("Media")
        .and_then(serde_json::Value::as_array_mut)
        .and_then(|media| media.first_mut())
    else {
        return;
    };
    media_json["duration"] = serde_json::json!(duration);
    if let Some(bitrate) = tracks
        .iter()
        .find(|track| technical_text(track, "@type") == Some("General"))
        .and_then(|track| technical_bitrate_kbps(track))
        .or_else(|| average_bitrate_kbps(media.size, duration))
    {
        media_json["bitrate"] = serde_json::json!(bitrate);
    }
    let mut plex_streams = Vec::new();
    for track in tracks {
        let stream_type = match technical_text(track, "@type") {
            Some("Video") => 1,
            Some("Audio") => 2,
            Some("Text") => 3,
            _ => continue,
        };
        let track_id = technical_track_id(track);
        let codec_value = technical_text(track, "Format")
            .or_else(|| technical_text(track, "CodecID"))
            .unwrap_or("unknown");
        let codec = plex_codec(codec_value);
        let (mut language_code, mut language_name) = plex_track_language(track);
        let fallback_audio_language =
            (stream_type == 2 && audio_track_count == 1 && language_code == "und")
                .then_some(plex_language(PLEX_DEFAULT_AUDIO_LANGUAGE).1);
        if fallback_audio_language.is_some() {
            (language_code, language_name) = plex_language(PLEX_DEFAULT_AUDIO_LANGUAGE);
        }
        let display_title = fallback_audio_language
            .map(|language| plex_track_label_with_fallback(track, stream_type, Some(language)))
            .unwrap_or_else(|| plex_track_label(track, stream_type));
        let (stream_display_title, stream_extended_display_title) = if stream_type == 3 {
            let detail = display_title
                .split_once(" (")
                .and_then(|(_, detail)| detail.strip_suffix(')'))
                .unwrap_or(codec_value);
            (
                if language_name == "Unknown" {
                    display_title.as_str()
                } else {
                    language_name
                },
                detail,
            )
        } else {
            (display_title.as_str(), display_title.as_str())
        };
        let mut plex_stream = serde_json::json!({
            "id": track_id + 1,
            "streamType": stream_type,
            "type": stream_type,
            "index": track_id,
            "codec": codec,
            "language": if language_code == "und" { "None" } else { language_name },
            "languageCode": plex_language_code_3(language_code),
            "languageTag": language_code,
            "displayTitle": stream_display_title,
            "extendedDisplayTitle": stream_extended_display_title,
            "title": technical_text(track, "Title")
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    if stream_type == 3 {
                        stream_extended_display_title.to_owned()
                    } else {
                        display_title.clone()
                    }
                }),
            "default": technical_text(track, "Default") == Some("Yes"),
            "selected": match stream_type {
                1 => selected_video == Some(track_id),
                2 => selection
                    .and_then(|selection| selection.audio_stream_id)
                    .map(|selected| selected == track_id + 1)
                    .unwrap_or(selected_audio == Some(track_id)),
                3 => false,
                _ => false,
            },
            "forced": technical_text(track, "Forced") == Some("Yes")
        });
        if stream_type == 1 {
            let width = technical_text(track, "Width")
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or_default();
            let height = technical_text(track, "Height")
                .and_then(|value| value.parse::<u64>().ok())
                .unwrap_or_default();
            if height > 0 {
                media_json["videoResolution"] = serde_json::json!(plex_video_resolution(height));
            }
            media_json["width"] = serde_json::json!(width);
            media_json["height"] = serde_json::json!(height);
            media_json["videoCodec"] = serde_json::json!(codec);
            plex_stream["width"] = serde_json::json!(width);
            plex_stream["height"] = serde_json::json!(height);
            if let Some(profile) = technical_text(track, "Format_Profile") {
                let profile = plex_video_profile(profile);
                media_json["videoProfile"] = serde_json::json!(profile);
                plex_stream["profile"] = serde_json::json!(profile);
            }
            if let Some(level) = technical_text(track, "Format_Level").and_then(plex_video_level) {
                media_json["videoLevel"] = serde_json::json!(level);
                plex_stream["level"] = serde_json::json!(level);
            }
            if let Some(bitrate) = technical_bitrate_kbps(track) {
                plex_stream["bitrate"] = serde_json::json!(bitrate);
            }
            if let Some(aspect_ratio) = technical_text(track, "DisplayAspectRatio")
                .and_then(|value| value.parse::<f64>().ok())
            {
                media_json["aspectRatio"] = serde_json::json!(aspect_ratio);
            } else if height > 0 {
                media_json["aspectRatio"] = serde_json::json!(width as f64 / height as f64);
            }
            if let Some(frame_rate) = technical_text(track, "FrameRate") {
                media_json["videoFrameRate"] = serde_json::json!(frame_rate);
                plex_stream["frameRate"] = serde_json::json!(frame_rate);
            }
        } else if stream_type == 2 {
            media_json["audioCodec"] = serde_json::json!(codec);
            if let Some(layout) = technical_text(track, "ChannelLayout") {
                media_json["audioChannelLayout"] = serde_json::json!(layout);
            }
            if let Some(channels) =
                technical_text(track, "Channels").and_then(|value| value.parse::<u64>().ok())
            {
                media_json["audioChannels"] = serde_json::json!(channels);
                plex_stream["channels"] = serde_json::json!(channels);
            }
            if let Some(rate) =
                technical_text(track, "SamplingRate").and_then(|value| value.parse::<u64>().ok())
            {
                plex_stream["samplingRate"] = serde_json::json!(rate);
            }
        }
        plex_streams.push(plex_stream);
    }
    for subtitle_path in external_subtitles {
        let id = plex_external_subtitle_id(media, &subtitle_path);
        let (display_title, extended_display_title) =
            external_subtitle_titles(&media.path, &subtitle_path);
        let bilingual =
            external_subtitle_pair(&media.path, &subtitle_path).is_some_and(|(first, second)| {
                first == language_primary && second == language_secondary
            });
        plex_streams.push(serde_json::json!({
            "id": id,
            "streamType": 3,
            "type": 3,
            "index": -1,
            "codec": subtitle_path.extension().and_then(|value| value.to_str()).unwrap_or("srt").to_ascii_lowercase(),
            "language": external_subtitle_language(&media.path, &subtitle_path).1,
            "languageCode": plex_language_code_3(external_subtitle_language(&media.path, &subtitle_path).0),
            "languageTag": external_subtitle_language(&media.path, &subtitle_path).0,
            "displayTitle": display_title,
            "extendedDisplayTitle": extended_display_title,
            "title": extended_display_title,
            "external": true,
            // Plex clients such as Plezy append the requested subtitle codec
            // extension to Stream.key when fetching the sidecar.
            "key": format!("/library/streams/{id}"),
            "default": false,
            "selected": false,
            "forced": false,
            "bilingual": bilingual
        }));
    }
    // Provider-downloaded subtitles join the part's stream list beside
    // embedded, external, and translated sources (@rules.subtitles.downloaded_storage).
    for downloaded in downloaded_subtitles {
        let language = plex_language(&downloaded.language);
        let provider_title = if downloaded.provider == "plex" {
            "Plex"
        } else {
            "OpenSubtitles"
        };
        let extra_info = format!(
            "{} External • {provider_title}",
            downloaded.format.to_ascii_uppercase()
        );
        plex_streams.push(serde_json::json!({
            "id": downloaded.stream_id,
            "streamType": 3,
            "type": 3,
            "index": -1,
            "codec": downloaded.format,
            "language": language.1,
            "languageCode": plex_language_code_3(&downloaded.language),
            "languageTag": downloaded.language,
            "displayTitle": language.1,
            "extendedDisplayTitle": extra_info,
            "title": extra_info,
            "external": true,
            "downloaded": true,
            "providerTitle": provider_title,
            "perfectMatch": downloaded.hash_matched,
            "hearingImpaired": downloaded.hearing_impaired,
            // Plex clients such as Plezy append the requested subtitle codec
            // extension to Stream.key when fetching the sidecar.
            "key": format!("/library/streams/{}", downloaded.stream_id),
            "default": false,
            "selected": false,
            "forced": downloaded.forced
        }));
    }
    if let Some(translation) = translation_stream {
        let id = plex_translated_subtitle_id(media, language_primary, language_secondary);
        let label = format!(
            "{} + {}",
            plex_language(language_primary).1,
            plex_language(language_secondary).1
        );
        let language = plex_language(language_primary);
        let display_title = if translation.pending {
            format!("{label} (generate)")
        } else if translation.generating {
            format!("{label} (generating…)")
        } else {
            label.clone()
        };
        let extra_info = if translation.pending {
            format!(
                "{} External • Generate",
                translation.extension.to_ascii_uppercase()
            )
        } else if translation.generating {
            format!(
                "{} External • Generating",
                translation.extension.to_ascii_uppercase()
            )
        } else {
            format!(
                "Bilingual {} External",
                translation.extension.to_ascii_uppercase()
            )
        };
        plex_streams.push(serde_json::json!({
            "id": id, "streamType": 3, "type": 3, "index": -1, "codec": translation.extension,
            "language": language.1,
            "languageCode": plex_language_code_3(language.0), "languageTag": language.0,
            "displayTitle": display_title, "extendedDisplayTitle": extra_info, "title": extra_info,
            "external": true, "key": format!("/library/streams/{id}"), "default": false,
            "selected": false, "pending": translation.pending, "bilingual": true,
            "generating": translation.generating,
            "forced": false
        }));
    }
    // Bilingual subtitle first among subtitle streams: Plex clients list
    // streams in array order. The same shared key orders the web track list.
    plex_streams.sort_by_key(|stream| {
        if !plex_stream_is_subtitle(stream) {
            return (0u8, (false, String::new()));
        }
        let bilingual = stream["bilingual"] == serde_json::Value::Bool(true);
        let label = stream["displayTitle"].as_str().unwrap_or_default();
        (1, subtitle_order_key(bilingual, label))
    });
    let saved_subtitle_stream_id = selection.and_then(|selection| selection.subtitle_stream_id);
    let selected_subtitle_stream_id = match saved_subtitle_stream_id {
        Some(0) => None,
        Some(stream_id)
            if plex_streams.iter().any(|stream| {
                plex_stream_is_subtitle(stream)
                    && stream.get("id").and_then(serde_json::Value::as_u64) == Some(stream_id)
                    && !plex_stream_is_pending_bilingual(stream)
            }) =>
        {
            Some(stream_id)
        }
        _ => plex_default_subtitle_stream_id(&plex_streams, subtitle_default_language),
    };
    for stream in &mut plex_streams {
        if plex_stream_is_subtitle(stream) {
            stream["selected"] = serde_json::json!(
                stream.get("id").and_then(serde_json::Value::as_u64) == selected_subtitle_stream_id
            );
        }
    }
    media_json["id"] = serde_json::json!(plex_media_id(media));
    let part_technical_fields = ["bitrate", "videoProfile", "videoLevel"]
        .iter()
        .filter_map(|field| media_json.get(*field).cloned().map(|value| (*field, value)))
        .collect::<Vec<_>>();
    let part = media_json
        .get_mut("Part")
        .and_then(serde_json::Value::as_array_mut)
        .and_then(|parts| parts.first_mut());
    if let Some(part) = part {
        let part_id = plex_part_id(media);
        part["id"] = serde_json::json!(part_id);
        part["key"] = serde_json::json!(format!(
            "/library/parts/{part_id}/{}/file.{}",
            media_modified_at(media),
            media.container
        ));
        part["duration"] = serde_json::json!(duration);
        part["Stream"] = serde_json::json!(plex_streams);
        for (field, value) in part_technical_fields {
            part[field] = value;
        }
    }
}

fn json_string(value: &serde_json::Value, key: &str) -> String {
    value
        .get(key)
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .to_owned()
}

fn json_i64(value: &serde_json::Value, key: &str) -> Option<i64> {
    value.get(key).and_then(|value| value.as_i64())
}

/// Marker written beside a user-uploaded cover. Provider artwork refreshes
/// must never replace a cover the user picked, even when they replace other
/// metadata fields.
pub(crate) const USER_COVER_MARKER: &str = "cover.user";

pub(crate) fn user_cover_marker(artwork: &std::path::Path) -> PathBuf {
    artwork.join(USER_COVER_MARKER)
}

async fn download_tmdb_artwork(
    client: &reqwest::Client,
    token: &str,
    folder: &PathBuf,
    group_path: &std::path::Path,
    object_key: &str,
    metadata: &serde_json::Value,
    state: &AppState,
    replace_existing: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let config_mode = state
        .config
        .lock()
        .map_err(|_| "Configuration is unavailable")?
        .metadata_storage
        == "config";
    let media_directory = if group_path.is_file() {
        group_path.parent().unwrap_or(folder)
    } else {
        group_path
    };
    // A TV group's poster and backdrop belong to the show, so they live in
    // the show's own object directory (its MID) in config mode and beside
    // the show record in media mode — never in whichever episode happens to
    // represent the group. Every other group owns its artwork itself.
    let artwork = if config_mode {
        config_object_dir(state, object_key)
    } else {
        media_directory.join(".hbgr")
    };
    tokio::fs::create_dir_all(&artwork).await?;
    for (kind, field) in [("cover", "poster_path"), ("banner", "backdrop_path")] {
        let Some(path) = metadata.get(field).and_then(|value| value.as_str()) else {
            info!(artwork = kind, "TMDB match has no artwork path");
            continue;
        };
        // A cover the user uploaded is authoritative: metadata refreshes may
        // update text fields but must leave that image alone.
        if kind == "cover" && tokio::fs::metadata(user_cover_marker(&artwork)).await.is_ok() {
            continue;
        }
        let local = artwork.join(format!("{kind}.jpg"));
        if !replace_existing && tokio::fs::metadata(&local).await.is_ok() {
            continue;
        }

        info!(
            tag = "match",
            artwork = kind,
            image_path = path,
            "TMDB artwork request started"
        );
        let response = match client
            .get(endpoint(&format!("https://image.tmdb.org/t/p/w780{}", path)))
            .bearer_auth(token)
            .send()
            .await
        {
            Ok(response) => response,
            Err(error) => {
                warn!(tag = "match", artwork = kind, error = %error, "TMDB artwork request failed");
                return Err(Box::new(error));
            }
        };
        let status = response.status();
        if !status.is_success() {
            warn!(
                tag = "match",
                artwork = kind,
                status = status.as_u16(),
                "TMDB artwork request returned an error status"
            );
            continue;
        }
        let bytes = response.bytes().await?;
        tokio::fs::write(&local, &bytes).await?;
        if kind == "cover" {
            // List surfaces serve the small AVIF beside the full cover
            // (@rules.harbinger.grid_artwork_small_avif); generation is
            // background-only and never blocks this scan step.
            cover_thumb::refresh_cover_thumb(local.clone());
        }
        info!(
            tag = "match",
            artwork = kind,
            bytes = bytes.len(),
            "TMDB artwork downloaded"
        );
    }
    Ok(())
}

/// The season poster beside the season directory (media mode only — the
/// season description itself lives in the show record). Uses the poster path
/// the season fetch already stored, so no extra TMDB request is made.
async fn download_tmdb_season_cover(
    client: &reqwest::Client,
    token: &str,
    season_directory: &std::path::Path,
    poster_path: Option<&str>,
    replace_existing: bool,
) -> Result<(), String> {
    let artwork = season_directory.join(".hbgr");
    if !replace_existing && artwork.join("cover.jpg").is_file() {
        return Ok(());
    }
    let Some(path) = poster_path.filter(|path| !path.is_empty()) else {
        return Ok(());
    };
    let image = client
        .get(endpoint(&format!("https://image.tmdb.org/t/p/w780{path}")))
        .bearer_auth(token)
        .send()
        .await
        .map_err(|error| error.to_string())?;
    if !image.status().is_success() {
        return Ok(());
    }
    tokio::fs::create_dir_all(&artwork)
        .await
        .map_err(|error| error.to_string())?;
    tokio::fs::write(artwork.join("cover.jpg"), image.bytes().await.map_err(|error| error.to_string())?)
        .await
        .map_err(|error| error.to_string())?;
    cover_thumb::refresh_cover_thumb(artwork.join("cover.jpg"));
    Ok(())
}

/// How often a season that TMDB answers with a 404 is re-requested by
/// automatic scans before the lookups stop for the life of the process
/// (a restart or a manual scan starts the budget over).
const SEASON_404_MAX_ATTEMPTS: u32 = 5;

static SEASON_404_ATTEMPTS: OnceLock<Mutex<HashMap<(i64, u32), u32>>> = OnceLock::new();

fn season_404_attempts() -> &'static Mutex<HashMap<(i64, u32), u32>> {
    SEASON_404_ATTEMPTS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// How often a season whose stored episode list does not cover the episode
/// files on disk (an airing show whose new episode arrived after the season
/// was first fetched) is re-requested before automatic scans stop trying for
/// the life of the process. A restart or a manual scan starts the budget
/// over, like `SEASON_404_MAX_ATTEMPTS`.
const SEASON_COVERAGE_MAX_ATTEMPTS: u32 = 5;

static SEASON_COVERAGE_ATTEMPTS: OnceLock<Mutex<HashMap<(i64, u32, u32), u32>>> =
    OnceLock::new();

fn season_coverage_attempts() -> &'static Mutex<HashMap<(i64, u32, u32), u32>> {
    SEASON_COVERAGE_ATTEMPTS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// On-disk episodes of one season that have no canonical fact yet (an airing
/// show's newly arrived file). Absolute-numbered files keep the per-episode
/// path because their filename coordinates do not match TMDB's.
fn tv_season_uncovered_episodes(
    record: &crate::harbinger::metadata_records::ShowRecord,
    folder: &PathBuf,
    episodes: &[&Media],
    season: u32,
) -> Vec<u32> {
    let mut uncovered = Vec::new();
    for media in episodes {
        let Some(info) = tv_episode_info(folder, &media.path) else {
            continue;
        };
        if info.season != season || !tv_episode_has_explicit_season(folder, &media.path) {
            continue;
        }
        let covered = record
            .episode(info.season, info.episode)
            .is_some_and(|fact| fact.fetched || fact.not_found);
        if !covered {
            uncovered.push(info.episode);
        }
    }
    uncovered.sort_unstable();
    uncovered.dedup();
    uncovered
}

/// Fetch one season's own info (description, air date, episode count, poster
/// path) into the show record. A 404 season is retried under the same bounded
/// budget as before and is not marked fetched.
async fn fetch_tv_season_details(
    client: &reqwest::Client,
    token: &str,
    show_id: i64,
    season: u32,
    record: &mut crate::harbinger::metadata_records::ShowRecord,
    folder: &PathBuf,
    episodes: &[&Media],
    manual: bool,
) -> Result<bool, String> {
    // A 404 season (the matched TMDB entry has no such season) is retried a
    // bounded number of times — the season may be added to TMDB later — then
    // the lookups stop for the life of the process: a restart or a manual
    // scan starts the budget over. The budget is per (show, season).
    let season_key = (show_id, season);
    if manual {
        // Manual scan: clear any exhausted budget so this attempt counts fresh.
        if let Ok(mut attempts) = season_404_attempts().lock() {
            attempts.remove(&season_key);
        }
    } else if season_404_attempts()
        .lock()
        .ok()
        .and_then(|attempts| attempts.get(&season_key).copied())
        .is_some_and(|attempts| attempts >= SEASON_404_MAX_ATTEMPTS)
    {
        // Budget exhausted: stay quiet until a restart or manual scan.
        return Ok(false);
    }
    let response = client
        .get(
            endpoint(&format!(
                "https://api.themoviedb.org/3/tv/{show_id}/season/{season}"
            ))
            .as_str(),
        )
        .bearer_auth(token)
        .query(&[("language", "en-US")])
        .send()
        .await
        .map_err(|error| format!("Could not fetch season {season}: {error}"))?;
    if !response.status().is_success() {
        if response.status() == reqwest::StatusCode::NOT_FOUND {
            if manual {
                // Manual scan: a fresh attempt restarts the retry window.
                if let Ok(mut attempts) = season_404_attempts().lock() {
                    attempts.insert(season_key, 1);
                }
                warn!(
                    show_id,
                    season,
                    attempt = 1,
                    max_attempts = SEASON_404_MAX_ATTEMPTS,
                    "TMDB has no season {season} for this show; season scan continues without it"
                );
            } else {
                let attempt = season_404_attempts()
                    .lock()
                    .ok()
                    .and_then(|mut attempts| {
                        let count = attempts.entry(season_key).or_insert(0);
                        *count += 1;
                        Some(*count)
                    })
                    .unwrap_or(1);
                if attempt >= SEASON_404_MAX_ATTEMPTS {
                    info!(
                        show_id,
                        season,
                        attempts = attempt,
                        "TMDB still has no season {season} for this show; retries stop until a restart or manual scan"
                    );
                } else {
                    warn!(
                        show_id,
                        season,
                        attempt,
                        max_attempts = SEASON_404_MAX_ATTEMPTS,
                        "TMDB has no season {season} for this show; will retry on the next scan"
                    );
                }
            }
            // The scan keeps going; only this season is skipped.
            return Ok(false);
        }
        return Err(format!(
            "TMDB returned {} for season {season}",
            response.status()
        ));
    }
    if let Ok(mut attempts) = season_404_attempts().lock() {
        attempts.remove(&season_key);
    }
    let season_metadata = response
        .json::<serde_json::Value>()
        .await
        .map_err(|error| format!("TMDB returned invalid details for season {season}: {error}"))?;
    let season_record = record.ensure_season(season);
    season_record.overview = json_string(&season_metadata, "overview");
    season_record.air_date = season_metadata
        .get("air_date")
        .and_then(serde_json::Value::as_str)
        .filter(|date| !date.is_empty())
        .map(str::to_owned);
    season_record.episode_count = season_metadata
        .get("episode_count")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or_else(|| {
            season_metadata
                .get("episodes")
                .and_then(serde_json::Value::as_array)
                .map(|episodes| episodes.len() as u64)
                .unwrap_or_default()
        }) as u32;
    season_record.poster_path = season_metadata
        .get("poster_path")
        .and_then(serde_json::Value::as_str)
        .filter(|path| !path.is_empty())
        .map(str::to_owned);
    season_record.fetched = true;
    season_record.episodes_complete = true;
    // The season response already lists every episode of the season. Store
    // the whole list once so episode facts never need their own details
    // request: a still is downloaded straight from the stored path when its
    // file exists. Absolute-numbered files (no `SxxExx` and no season folder)
    // keep file-coordinate seeding, because TMDB's episode numbers do not
    // match their filename coordinates.
    if let Some(list) = season_metadata
        .get("episodes")
        .and_then(serde_json::Value::as_array)
    {
        let explicit = episodes
            .iter()
            .all(|media| tv_episode_has_explicit_season(folder, &media.path));
        if explicit {
            for entry in list {
                let Some(number) = entry
                    .get("episode_number")
                    .and_then(serde_json::Value::as_u64)
                else {
                    continue;
                };
                let Ok(number) = u32::try_from(number) else {
                    continue;
                };
                let fact = record.ensure_episode(season, number);
                apply_tv_episode_entry(fact, entry);
                fact.fetched = true;
                fact.not_found = false;
            }
        } else {
            for media in episodes {
                let Some(info) = tv_episode_info(folder, &media.path) else {
                    continue;
                };
                if info.season != season || !tv_episode_has_explicit_season(folder, &media.path) {
                    continue;
                }
                let Some(entry) = list.iter().find(|entry| {
                    entry
                        .get("episode_number")
                        .and_then(serde_json::Value::as_u64)
                        == Some(info.episode as u64)
                }) else {
                    continue;
                };
                let fact = record.ensure_episode(info.season, info.episode);
                apply_tv_episode_entry(fact, entry);
                fact.fetched = true;
                fact.not_found = false;
            }
        }
    }
    Ok(true)
}

/// Copy one TMDB season-list episode entry onto its canonical fact. Only the
/// provider facts are touched: file references and the scan-seeded title stay
/// as they are.
fn apply_tv_episode_entry(
    fact: &mut crate::harbinger::metadata_records::EpisodeFact,
    entry: &serde_json::Value,
) {
    if let Some(name) = entry
        .get("name")
        .and_then(serde_json::Value::as_str)
        .filter(|name| !name.is_empty())
    {
        fact.title = Some(name.to_owned());
    }
    if let Some(overview) = entry
        .get("overview")
        .and_then(serde_json::Value::as_str)
        .filter(|overview| !overview.is_empty())
    {
        fact.overview = Some(overview.to_owned());
    }
    fact.air_date = entry
        .get("air_date")
        .and_then(serde_json::Value::as_str)
        .filter(|date| !date.is_empty())
        .map(str::to_owned);
    fact.runtime = entry
        .get("runtime")
        .or_else(|| entry.get("episode_run_time"))
        .and_then(serde_json::Value::as_u64);
    fact.still_path = entry
        .get("still_path")
        .and_then(serde_json::Value::as_str)
        .filter(|path| !path.is_empty())
        .map(str::to_owned);
}


fn tv_episode_has_explicit_season(root: &std::path::Path, media: &std::path::Path) -> bool {
    let season_in_name = media
        .file_stem()
        .and_then(|stem| stem.to_str())
        .and_then(tv_episode_marker)
        .is_some_and(|(season, ..)| season.is_some());
    season_in_name || media_has_season_directory(root, media)
}

/// How many episodes TMDB lists for one season of the matched show.
fn tmdb_season_episode_count(record: &crate::harbinger::metadata_records::ShowRecord, season: u32) -> Option<u32> {
    record
        .season_record(season)
        .map(|season| season.episode_count)
        .filter(|count| *count > 0)
}

/// Map an implicit absolute episode number (no `SxxExx` and no season folder,
/// as many anime libraries use) onto TMDB's season/episode coordinates using
/// the show record's per-season episode counts. An explicit season marker
/// always wins over this mapping.
fn tmdb_season_episode_for_absolute(
    record: &crate::harbinger::metadata_records::ShowRecord,
    absolute: u32,
) -> Option<(u32, u32)> {
    if absolute == 0 {
        return None;
    }
    let mut counts = record
        .seasons
        .iter()
        .filter(|season| season.number != 0 && season.episode_count > 0)
        .map(|season| (season.number, season.episode_count))
        .collect::<Vec<_>>();
    counts.sort_by_key(|(number, _)| *number);
    let mut remaining = absolute;
    for (season, count) in counts {
        if remaining <= count {
            return Some((season, remaining));
        }
        remaining -= count;
    }
    None
}

/// The TMDB season/episode coordinates to request for one episode file.
fn tmdb_episode_coordinates(
    record: &crate::harbinger::metadata_records::ShowRecord,
    root: &std::path::Path,
    media: &std::path::Path,
    episode: &TvEpisodeInfo,
) -> (u32, u32) {
    if !tv_episode_has_explicit_season(root, media) {
        if let Some((season, number)) =
            tmdb_season_episode_for_absolute(record, episode.episode)
        {
            return (season, number);
        }
    }
    (episode.season, episode.episode)
}

fn tv_episode_cache_stem(episode: &TvEpisodeInfo) -> String {
    format!("s{:02}e{:02}", episode.season, episode.episode)
}

pub(crate) fn tv_episode_artwork_path(
    state: &AppState,
    library_key: usize,
    root: &std::path::Path,
    media: &Media,
    sidecar_mode: bool,
) -> Option<PathBuf> {
    let episode = tv_episode_info(&root.to_path_buf(), &media.path)?;
    if sidecar_mode {
        Some(
            media
                .path
                .parent()?
                .join(".hbgr/episodes")
                .join(format!("{}.jpg", tv_episode_cache_stem(&episode))),
        )
    } else {
        let key = database_media_key(library_key, &media.id);
        Some(
            config_metadata_sidecar_path(state, &key)
                .parent()?
                .join("episode.jpg"),
        )
    }
}

/// Whether one episode file needs a TMDB details request: the episode must
/// exist within its TMDB season's known range, and a fetched or cached-404
/// episode is not re-requested unless the caller forces a refresh. A missing
/// still is fetched straight from the stored still path — it never needs a
/// details request.
fn tv_episode_request_needed(
    record: &crate::harbinger::metadata_records::ShowRecord,
    tmdb_season: u32,
    tmdb_episode: u32,
    fact: &crate::harbinger::metadata_records::EpisodeFact,
    replace_existing: bool,
) -> bool {
    if tmdb_season_episode_count(record, tmdb_season).is_some_and(|count| tmdb_episode > count) {
        return false;
    }
    if !replace_existing && (fact.not_found || fact.fetched) {
        return false;
    }
    true
}

/// Download one episode's TMDB still to its file-scoped artwork path. Image
/// request failures are non-fatal (logged); storage failures propagate.
async fn download_episode_still(
    state: &AppState,
    client: &reqwest::Client,
    token: &str,
    show_id: i64,
    info: &TvEpisodeInfo,
    folder: &PathBuf,
    media: &Media,
    section: usize,
    sidecar_mode: bool,
    replace_existing: bool,
    still_path: &str,
) -> Result<(), String> {
    let Some(artwork_path) = tv_episode_artwork_path(state, section, folder, media, sidecar_mode)
    else {
        return Ok(());
    };
    if !replace_existing && artwork_path.is_file() {
        return Ok(());
    }
    let image = match client
        .get(endpoint(&format!("https://image.tmdb.org/t/p/w780{still_path}")))
        .bearer_auth(token)
        .send()
        .await
    {
        Ok(response) if response.status().is_success() => response,
        Ok(response) => {
            warn!(
                show_id,
                season = info.season,
                episode = info.episode,
                status = response.status().as_u16(),
                "TMDB episode still request returned an error status"
            );
            return Ok(());
        }
        Err(error) => {
            warn!(show_id, season = info.season, episode = info.episode, error = %error, "TMDB episode still request failed");
            return Ok(());
        }
    };
    let bytes = image
        .bytes()
        .await
        .map_err(|error| error.to_string())?;
    if let Some(directory) = artwork_path.parent() {
        tokio::fs::create_dir_all(directory)
            .await
            .map_err(|error| format!("Could not create episode artwork directory: {error}"))?;
    }
    tokio::fs::write(&artwork_path, bytes)
        .await
        .map_err(|error| format!("Could not save episode still: {error}"))?;
    Ok(())
}

/// Fetch one episode's TMDB details into its canonical fact and download its
/// still. Returns whether the record changed. Skip rules live in
/// `tv_episode_request_needed` so scans stay bounded (@rules.harbinger.no_request_storms).
async fn fetch_tv_episode_details(
    state: &AppState,
    client: &reqwest::Client,
    token: &str,
    record: &mut crate::harbinger::metadata_records::ShowRecord,
    folder: &PathBuf,
    media: &Media,
    section: usize,
    sidecar_mode: bool,
    replace_existing: bool,
) -> Result<bool, String> {
    let Some(info) = tv_episode_info(folder, &media.path) else {
        return Ok(false);
    };
    let Some(show_id) = record.tmdb_id else {
        return Ok(false);
    };
    let (tmdb_season, tmdb_episode) =
        tmdb_episode_coordinates(record, folder, &media.path, &info);
    let needs_request = {
        record.ensure_episode(info.season, info.episode);
        let Some(fact) = record.episode(info.season, info.episode) else {
            return Ok(false);
        };
        tv_episode_request_needed(record, tmdb_season, tmdb_episode, fact, replace_existing)
    };
    if !needs_request {
        // Details are already cached (or a cached 404 / out of range). If the
        // still is missing on disk, fetch it straight from the stored path —
        // never with a details request.
        if !replace_existing {
            let still = record
                .episode(info.season, info.episode)
                .and_then(|fact| fact.still_path.clone());
            if let Some(still_path) = still {
                download_episode_still(
                    state,
                    client,
                    token,
                    show_id,
                    &info,
                    folder,
                    media,
                    section,
                    sidecar_mode,
                    replace_existing,
                    &still_path,
                )
                .await?;
            }
        }
        debug!(
            show_id,
            season = info.season,
            episode = info.episode,
            tmdb_season,
            tmdb_episode,
            "TMDB episode details request skipped"
        );
        return Ok(false);
    }
    let fact = record.ensure_episode(info.season, info.episode);
    let response = match client
        .get(
            endpoint(&format!(
                "https://api.themoviedb.org/3/tv/{show_id}/season/{tmdb_season}/episode/{tmdb_episode}"
            ))
            .as_str(),
        )
        .bearer_auth(token)
        .query(&[("language", "en-US")])
        .send()
        .await
    {
        Ok(response) if response.status().is_success() => response,
        Ok(response) => {
            let status = response.status();
            warn!(
                show_id,
                season = info.season,
                episode = info.episode,
                status = status.as_u16(),
                "TMDB episode details request returned an error status"
            );
            if status == reqwest::StatusCode::NOT_FOUND {
                fact.not_found = true;
                fact.fetched = true;
                return Ok(true);
            }
            return Ok(false);
        }
        Err(error) => {
            warn!(show_id, season = info.season, episode = info.episode, error = %error, "TMDB episode details request failed");
            return Ok(false);
        }
    };
    let episode_metadata = match response.json::<serde_json::Value>().await {
        Ok(metadata) => metadata,
        Err(error) => {
            warn!(show_id, season = info.season, episode = info.episode, error = %error, "TMDB episode details response was invalid");
            return Ok(false);
        }
    };
    let matches_requested_episode = episode_metadata
        .get("season_number")
        .and_then(serde_json::Value::as_u64)
        .is_none_or(|season| season == tmdb_season as u64)
        && episode_metadata
            .get("episode_number")
            .and_then(serde_json::Value::as_u64)
            .is_none_or(|number| number == tmdb_episode as u64);
    if !matches_requested_episode {
        warn!(
            show_id,
            season = info.season,
            episode = info.episode,
            tmdb_season,
            tmdb_episode,
            "TMDB returned details for a different episode"
        );
        return Ok(false);
    }
    if let Some(name) = episode_metadata
        .get("name")
        .and_then(serde_json::Value::as_str)
        .filter(|name| !name.is_empty())
    {
        fact.title = Some(name.to_owned());
    }
    if let Some(overview) = episode_metadata
        .get("overview")
        .and_then(serde_json::Value::as_str)
        .filter(|overview| !overview.is_empty())
    {
        fact.overview = Some(overview.to_owned());
    }
    fact.air_date = episode_metadata
        .get("air_date")
        .and_then(serde_json::Value::as_str)
        .filter(|date| !date.is_empty())
        .map(str::to_owned);
    fact.runtime = episode_metadata
        .get("runtime")
        .or_else(|| episode_metadata.get("episode_run_time"))
        .and_then(serde_json::Value::as_u64);
    fact.still_path = episode_metadata
        .get("still_path")
        .and_then(serde_json::Value::as_str)
        .filter(|path| !path.is_empty())
        .map(str::to_owned);
    fact.fetched = true;
    fact.not_found = false;
    let Some(still_path) = fact.still_path.clone() else {
        return Ok(true);
    };
    download_episode_still(
        state,
        client,
        token,
        show_id,
        &info,
        folder,
        media,
        section,
        sidecar_mode,
        replace_existing,
        &still_path,
    )
    .await?;
    Ok(true)
}

/// Refresh one show's season and episode facts into its record: season info
/// first (skipped when already fetched), then each episode file's own
/// details, then the media-mode season cover. One record write at the end —
/// never a write per episode file.
async fn ensure_tv_season_metadata(
    state: &AppState,
    client: &reqwest::Client,
    token: &str,
    folder: &PathBuf,
    show_directory: &std::path::Path,
    group: &[Media],
    section: usize,
    record: &mut crate::harbinger::metadata_records::ShowRecord,
    sidecar_mode: bool,
    replace_existing: bool,
    manual: bool,
) -> Result<(), String> {
    let Some(show_id) = record.tmdb_id else {
        return Ok(());
    };
    apply_group_episodes(record, folder, group);
    let mut seasons = BTreeMap::<u32, Vec<&Media>>::new();
    for media in group {
        if let Some(season) = tv_season_number(folder, &media.path) {
            seasons.entry(season).or_default().push(media);
        }
    }
    let mut dirty = false;
    for (season, episodes) in seasons {
        let Some(episode_path) = episodes.first().map(|media| media.path.as_path()) else {
            continue;
        };
        // Season-level info: description, air date, episode count, poster.
        let season_complete = record
            .season_record(season)
            .is_some_and(|season| season.fetched && season.episodes_complete);
        // An airing show's new episode file outgrows the stored episode list
        // fetched earlier: refresh the season (bounded) so the new episode
        // gets its canonical facts instead of staying without a description.
        let uncovered = tv_season_uncovered_episodes(record, folder, &episodes, season);
        if manual {
            if let Ok(mut attempts) = season_coverage_attempts().lock() {
                for episode in &uncovered {
                    attempts.remove(&(show_id, season, *episode));
                }
            }
        }
        let coverage_needs_refresh = uncovered.iter().any(|episode| {
            season_coverage_attempts()
                .lock()
                .ok()
                .map_or(true, |attempts| {
                    attempts
                        .get(&(show_id, season, *episode))
                        .copied()
                        .unwrap_or(0)
                        < SEASON_COVERAGE_MAX_ATTEMPTS
                })
        });
        if (replace_existing || !season_complete || coverage_needs_refresh)
            && fetch_tv_season_details(client, token, show_id, season, record, folder, &episodes, manual)
                .await?
        {
            dirty = true;
            if !uncovered.is_empty() {
                let remaining = tv_season_uncovered_episodes(record, folder, &episodes, season);
                if let Ok(mut attempts) = season_coverage_attempts().lock() {
                    for episode in &uncovered {
                        if remaining.contains(episode) {
                            *attempts.entry((show_id, season, *episode)).or_insert(0) += 1;
                        } else {
                            attempts.remove(&(show_id, season, *episode));
                        }
                    }
                }
            }
        }
        if sidecar_mode {
            let season_directory = tv_season_directory(show_directory, season, episode_path);
            let poster = record
                .season_record(season)
                .and_then(|season| season.poster_path.clone());
            download_tmdb_season_cover(
                client,
                token,
                &season_directory,
                poster.as_deref(),
                replace_existing,
            )
            .await?;
            dirty = true;
        }
        // Per-episode details, each file at its own TMDB coordinates.
        for media in episodes {
            if fetch_tv_episode_details(
                state,
                client,
                token,
                record,
                folder,
                media,
                section,
                sidecar_mode,
                replace_existing,
            )
            .await?
            {
                dirty = true;
            }
        }
    }
    if dirty {
        crate::harbinger::metadata_records::write_show_record(
            state,
            section,
            folder,
            show_directory,
            record,
        )
        .map_err(|error| format!("Could not save the show record: {error}"))?;
    }
    Ok(())
}

#[derive(Deserialize, Default, Clone)]
pub(crate) struct WebPath {
    pub(crate) id: Option<String>,
    pub(crate) path: Option<String>,
    pub(crate) library: Option<usize>,
    pub(crate) folder: Option<usize>,
    pub(crate) offset: Option<usize>,
    pub(crate) stream: Option<usize>,
    /// Audio track index within an audiobook item addressed by `id`.
    pub(crate) track: Option<usize>,
    pub(crate) play: Option<String>,
    pub(crate) episode: Option<String>,
    pub(crate) season: Option<u32>,
    pub(crate) chapter: Option<usize>,
    #[serde(alias = "char")]
    pub(crate) char_offset: Option<usize>,
    pub(crate) at: Option<f64>,
    pub(crate) last: Option<bool>,
    pub(crate) view: Option<String>,
    pub(crate) sort: Option<String>,
    pub(crate) author: Option<String>,
    pub(crate) series: Option<String>,
    pub(crate) genre: Option<String>,
    pub(crate) bilingual: Option<bool>,
    /// Target language for a generated single-language subtitle.
    pub(crate) translated: Option<String>,
}

#[derive(Deserialize, Default)]
pub(crate) struct WebSearchQuery {
    pub(crate) query: Option<String>,
}

pub(crate) fn next_tv_episode_paths(
    libraries: &[ConfigLibrary],
    media_items: &[Media],
    watched_paths: &std::collections::HashSet<String>,
    hidden_paths: &std::collections::HashSet<String>,
    last_activity: &std::collections::HashMap<String, i64>,
) -> Vec<(String, i64)> {
    let mut next_paths = Vec::new();
    for library in libraries
        .iter()
        .filter(|library| library.enabled && library.kind == "tv" && library.show_continue_watching)
    {
        for root in &library.folders {
            let mut shows =
                std::collections::BTreeMap::<String, Vec<(String, (u32, u32, u32))>>::new();
            for media in media_items {
                let Ok(relative) = media.path.strip_prefix(root) else {
                    continue;
                };
                let Some(show_folder) = relative.components().next() else {
                    continue;
                };
                let Some(episode) = tv_episode_info(root, &media.path) else {
                    continue;
                };
                let path = relative.to_string_lossy().into_owned();
                let show = show_folder.as_os_str().to_string_lossy().into_owned();
                let last_episode = episode.episode_end.unwrap_or(episode.episode);
                shows
                    .entry(show)
                    .or_default()
                    .push((path, (episode.season, episode.episode, last_episode)));
            }
            for mut episodes in shows.into_values() {
                episodes.sort_by_key(|(_, (season, episode, _))| (*season, *episode));
                let Some(show_activity) = episodes
                    .iter()
                    .filter_map(|(path, _)| last_activity.get(path))
                    .copied()
                    .max()
                else {
                    continue;
                };
                if let Some((path, _)) = episodes
                    .iter()
                    .filter(|(path, _)| {
                        !watched_paths.contains(path) && !hidden_paths.contains(path)
                    })
                    .min_by_key(|(_, (season, episode, _))| (*season, *episode))
                {
                    next_paths.push((path.clone(), show_activity));
                }
            }
        }
    }
    next_paths
}

pub(crate) struct AudioTrack {
    pub(crate) label: String,
    pub(crate) language: String,
    pub(crate) stream_id: u64,
    pub(crate) index: usize,
}

/// Where a subtitle track comes from. The order matters: a tool that picks a
/// translation source prefers an embedded track over an external sidecar, and
/// never translates a sidecar this server generated.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum SubtitleSource {
    Embedded,
    External,
    Generated,
    Downloaded,
}

#[derive(Clone)]
pub(crate) struct SubtitleTrack {
    pub(crate) label: String,
    pub(crate) url: String,
    pub(crate) stream_id: u64,
    pub(crate) language: Option<String>,
    pub(crate) source: SubtitleSource,
    pub(crate) bilingual: bool,
    pub(crate) pending_bilingual: bool,
    pub(crate) generating: bool,
}

fn store_media_info(state: &AppState, media: &Media, info: serde_json::Value) {
    if let Ok(mut cache) = state.media_info.lock() {
        cache.insert(media.id.clone(), info);
    }
    if let Ok(mut pending) = state.media_info_pending.lock() {
        pending.remove(&media.id);
    }
}

pub(crate) async fn cached_media_info(
    state: &AppState,
    media: &Media,
) -> Option<serde_json::Value> {
    if let Some(info) = state
        .media_info
        .lock()
        .ok()
        .and_then(|cache| cache.get(&media.id).cloned())
    {
        return Some(info);
    }
    let read_state = state.clone();
    let read_media = media.clone();
    let info = tokio::task::spawn_blocking(move || sidecar_media_info(&read_state, &read_media))
        .await
        .ok()
        .flatten()?;
    store_media_info(state, media, info.clone());
    Some(info)
}

async fn inspect_and_store_media_info(
    state: &AppState,
    media: &Media,
) -> Option<serde_json::Value> {
    let info = inspect_media(&media.path).await?;
    store_media_info(state, media, info.clone());
    Some(info)
}

pub(crate) fn schedule_media_info_inspection(state: &AppState, media: &Media) {
    {
        let Ok(mut pending) = state.media_info_pending.lock() else {
            return;
        };
        if !pending.insert(media.id.clone()) {
            return;
        }
    }
    let state = state.clone();
    let media = media.clone();
    tokio::spawn(async move {
        let _inspection = state.media_info_inspection_lock.lock().await;
        if cached_media_info(&state, &media).await.is_some() {
            if let Ok(mut pending) = state.media_info_pending.lock() {
                pending.remove(&media.id);
            }
            return;
        }
        inspect_and_store_media_info(&state, &media).await;
    });
}

pub(crate) async fn ensure_media_info(
    state: &AppState,
    media: &Media,
) -> Option<serde_json::Value> {
    let has_raw_metadata = |info: &serde_json::Value| {
        info.get("format").is_some() || info.get("media").is_some()
    };
    if let Some(info) = cached_media_info(state, media).await {
        if has_raw_metadata(&info) {
            return Some(info);
        }
    }
    let _inspection = state.media_info_inspection_lock.lock().await;
    if let Some(info) = cached_media_info(state, media).await {
        if has_raw_metadata(&info) {
            return Some(info);
        }
    }
    inspect_and_store_media_info(state, media).await
}

pub(crate) async fn media_info_for(state: &AppState, media: &Media) -> Option<serde_json::Value> {
    if let Some(info) = cached_media_info(state, media).await {
        return Some(info);
    }
    schedule_media_info_inspection(state, media);
    None
}

pub(crate) async fn external_subtitle_files(video: &std::path::Path) -> Vec<PathBuf> {
    let Some(stem) = video.file_stem().and_then(|value| value.to_str()) else {
        return Vec::new();
    };
    let Ok(mut entries) =
        tokio::fs::read_dir(video.parent().unwrap_or(std::path::Path::new("."))).await
    else {
        return Vec::new();
    };
    let mut tracks = Vec::new();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let path = entry.path();
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let Some(candidate_stem) = path.file_stem().and_then(|value| value.to_str()) else {
            continue;
        };
        let candidate_stem_lower = candidate_stem.to_ascii_lowercase();
        let stem_lower = stem.to_ascii_lowercase();
        if matches!(extension.as_str(), "srt" | "ass" | "vtt")
            && entry.file_type().await.is_ok_and(|kind| kind.is_file())
            && (candidate_stem_lower == stem_lower
                || candidate_stem_lower.starts_with(&format!("{stem_lower}.")))
        {
            tracks.push(path);
        }
    }
    tracks.sort_by_key(|path| path.file_name().unwrap_or_default().to_ascii_lowercase());
    tracks
}

const EMBEDDED_SUBTITLE_UNSUPPORTED: &str =
    "Embedded subtitle extraction supports Matroska text tracks and MP4 mov_text tracks";
const EMBEDDED_SUBTITLE_IMAGE_BASED: &str =
    "This embedded subtitle is image based and cannot be translated as text";

/// Extract an embedded subtitle track's text as SRT. Shared by subtitle
/// serving (bilingual translation) and scan-time language detection.
async fn extract_embedded_subtitle_text(
    media: &Media,
    track: &serde_json::Value,
) -> Result<String, String> {
    if !supports_embedded_subtitle_extraction(media) {
        return Err(EMBEDDED_SUBTITLE_UNSUPPORTED.to_owned());
    }
    let codec = technical_text(track, "Format")
        .or_else(|| technical_text(track, "CodecID"))
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !is_translatable_text_codec(&codec) {
        return Err(EMBEDDED_SUBTITLE_IMAGE_BASED.to_owned());
    }
    let stream_order =
        technical_text(track, "StreamOrder").and_then(|value| value.parse::<u64>().ok());
    let container_track_id =
        technical_text(track, "ID").and_then(|value| value.parse::<u64>().ok());
    let track_name = technical_text(track, "Title").map(str::to_owned);
    let track_language = technical_text(track, "Language")
        .or_else(|| technical_text(track, "Language_String"))
        .map(str::to_owned);
    let track_codec = technical_text(track, "CodecID")
        .or_else(|| technical_text(track, "Format"))
        .unwrap_or_default()
        .to_owned();
    let path = media.path.clone();
    let mp4_text = is_mov_text_codec(&track_codec);
    tokio::task::spawn_blocking(move || {
        if mp4_text {
            extract_mp4_mov_text_subtitle(&path, container_track_id)
        } else {
            extract_matroska_subtitle(
                &path,
                container_track_id,
                stream_order,
                track_name.as_deref(),
                track_language.as_deref(),
                &track_codec,
            )
        }
    })
    .await
    .map_err(|_| "Embedded subtitle extraction failed".to_owned())?
}

async fn embedded_subtitle_source(
    state: &AppState,
    media: &Media,
    stream_id: u64,
) -> Result<(String, String), String> {
    if !supports_embedded_subtitle_extraction(media) {
        return Err(EMBEDDED_SUBTITLE_UNSUPPORTED.to_owned());
    }
    let info = ensure_media_info(state, media)
        .await
        .ok_or_else(|| "Embedded subtitle metadata is unavailable".to_owned())?;
    let track = technical_tracks(&info)
        .into_iter()
        .find(|track| {
            technical_text(track, "@type") == Some("Text")
                && technical_track_id(track).saturating_add(1) == stream_id
        })
        .ok_or_else(|| "The selected subtitle stream was not found".to_owned())?;
    let srt = extract_embedded_subtitle_text(media, track).await?;
    let language = plex_track_language(track).0.to_owned();
    Ok((srt, language))
}

/// The first readable embedded text subtitle of the item, as SRT text. The
/// subtitle timing meter measures downloaded candidates against it
/// (@rules.subtitles.sync_correction).
pub(crate) async fn first_embedded_subtitle_text(
    state: &AppState,
    media: &Media,
) -> Option<String> {
    if !supports_embedded_subtitle_extraction(media) {
        return None;
    }
    let info = media_info_for(state, media).await?;
    for track in technical_tracks(&info) {
        if technical_text(track, "@type") != Some("Text") {
            continue;
        }
        let codec = technical_text(track, "Format")
            .or_else(|| technical_text(track, "CodecID"))
            .unwrap_or_default()
            .to_ascii_lowercase();
        if !is_translatable_text_codec(&codec) {
            continue;
        }
        let stream_id = technical_track_id(track).saturating_add(1);
        if let Ok((srt, _language)) = embedded_subtitle_source(state, media, stream_id).await {
            return Some(srt);
        }
    }
    None
}

async fn read_subtitle_source(
    state: &AppState,
    media: &Media,
    stream_id: u64,
) -> Result<(String, String, String), String> {
    for path in external_subtitle_files(&media.path).await {
        if plex_external_subtitle_id(media, &path) != stream_id {
            continue;
        }
        if external_subtitle_pair(&media.path, &path).is_some() {
            return Err("The selected subtitle is already bilingual".to_owned());
        }
        let contents = tokio::fs::read_to_string(&path)
            .await
            .map_err(|_| "Subtitle source could not be read".to_owned())?;
        let language = external_subtitle_language(&media.path, &path).0.to_owned();
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        return Ok((contents, language, extension));
    }
    let (contents, language) = embedded_subtitle_source(state, media, stream_id).await?;
    Ok((contents, language, "srt".to_owned()))
}

fn extract_matroska_subtitle(
    video: &std::path::Path,
    container_track_id: Option<u64>,
    stream_order: Option<u64>,
    track_name: Option<&str>,
    track_language: Option<&str>,
    source_codec: &str,
) -> Result<String, String> {
    let file =
        std::fs::File::open(video).map_err(|_| "Media file could not be opened".to_owned())?;
    let mut container = MatroskaFile::open(file)
        .map_err(|_| "Embedded subtitles could not be read from this container".to_owned())?;
    let subtitle_tracks = container
        .tracks()
        .iter()
        .filter(|track| track.track_type() == TrackType::Subtitle)
        .collect::<Vec<_>>();
    let codec_matches = |track: &&matroska_demuxer::TrackEntry| {
        let matroska_codec = track.codec_id().to_ascii_lowercase();
        let source_codec = source_codec.to_ascii_lowercase();
        match matroska_codec.as_str() {
            "s_text/utf8" => ["utf-8", "utf8", "subrip", "s_text/utf8"]
                .iter()
                .any(|codec| source_codec.contains(codec)),
            "s_text/ass" => ["ass", "s_text/ass"]
                .iter()
                .any(|codec| source_codec.contains(codec)),
            "s_text/ssa" => ["ssa", "s_text/ssa"]
                .iter()
                .any(|codec| source_codec.contains(codec)),
            _ => false,
        }
    };
    let track_by_id = container_track_id.and_then(|id| {
        subtitle_tracks
            .iter()
            .copied()
            .find(|track| track.track_number().get() == id && codec_matches(track))
    });
    let track_by_metadata = subtitle_tracks.iter().copied().find(|track| {
        if !codec_matches(track) {
            return false;
        }
        let name_matches = track_name
            .zip(track.name())
            .is_some_and(|(source, container)| source.eq_ignore_ascii_case(container));
        let language_matches = track_language
            .zip(track.language_bcp47().or_else(|| track.language()))
            .is_some_and(|(source, container)| {
                let source_code = plex_language(source).0;
                let container_code = plex_language(container).0;
                (source_code != "und" && source_code == container_code)
                    || source.eq_ignore_ascii_case(container)
            });
        name_matches || language_matches
    });
    let track_by_order = stream_order
        .and_then(|order| container.tracks().get(order as usize))
        .filter(|track| track.track_type() == TrackType::Subtitle && codec_matches(track));
    let track = track_by_id
        .or(track_by_metadata)
        .or(track_by_order)
        .or_else(|| (subtitle_tracks.len() == 1).then(|| subtitle_tracks[0]))
        .ok_or_else(|| {
            "Could not match this subtitle to a text track in the Matroska container".to_owned()
        })?;
    let track_number = track.track_number().get();
    let codec = track.codec_id().to_ascii_uppercase();
    if !matches!(codec.as_str(), "S_TEXT/UTF8" | "S_TEXT/ASS" | "S_TEXT/SSA") {
        return Err(
            "This embedded subtitle is image based and cannot be translated as text".to_owned(),
        );
    }
    let scale = container.info().timestamp_scale().get();
    let default_duration_ms = track
        .default_duration()
        .map(|duration| duration.get() / 1_000_000)
        .unwrap_or(4_000)
        .max(1);
    let mut frame = MatroskaFrame::default();
    let mut cues = Vec::new();
    while container
        .next_frame(&mut frame)
        .map_err(|_| "Embedded subtitle frames could not be demuxed".to_owned())?
    {
        if frame.track != track_number {
            continue;
        }
        let start_ms = frame.timestamp.saturating_mul(scale) / 1_000_000;
        let duration_ms = frame
            .duration
            .map(|duration| duration.saturating_mul(scale) / 1_000_000)
            .filter(|duration| *duration > 0)
            .unwrap_or(default_duration_ms);
        let end_ms = start_ms.saturating_add(duration_ms);
        let raw_text = String::from_utf8_lossy(&frame.data)
            .trim_matches('\0')
            .trim()
            .to_owned();
        let text = if matches!(codec.as_str(), "S_TEXT/ASS" | "S_TEXT/SSA") {
            let payload = raw_text.splitn(9, ',').nth(8).unwrap_or(&raw_text);
            strip_ass_tags(payload)
                .replace("\\N", "\n")
                .replace("\\n", "\n")
        } else {
            raw_text
        };
        if text.trim().is_empty() {
            continue;
        }
        cues.push((start_ms, end_ms, text));
    }
    if cues.is_empty() {
        return Err("The selected embedded subtitle track has no readable text cues".to_owned());
    }
    Ok(cues_to_srt(&cues))
}

fn extract_mp4_mov_text_subtitle(
    video: &std::path::Path,
    container_track_id: Option<u64>,
) -> Result<String, String> {
    let file =
        std::fs::File::open(video).map_err(|_| "Media file could not be opened".to_owned())?;
    let size = file
        .metadata()
        .map_err(|_| "Media file size could not be read".to_owned())?
        .len();
    let mut reader = mp4::Mp4Reader::read_header(file, size)
        .map_err(|_| "Embedded MP4 subtitles could not be read".to_owned())?;
    let mut tracks = reader
        .tracks()
        .iter()
        .filter(|(_, track)| {
            track.track_type().ok() == Some(mp4::TrackType::Subtitle)
                && track
                    .box_type()
                    .is_ok_and(|box_type| box_type.value == *b"tx3g")
        })
        .map(|(track_id, _)| *track_id)
        .collect::<Vec<_>>();
    tracks.sort_unstable();
    let track_id = container_track_id
        .and_then(|id| u32::try_from(id).ok())
        .filter(|id| tracks.contains(id))
        .or_else(|| (tracks.len() == 1).then(|| tracks[0]))
        .ok_or_else(|| "Could not match this subtitle to a mov_text track in the MP4".to_owned())?;
    let timescale = reader
        .tracks()
        .get(&track_id)
        .map(|track| track.timescale())
        .filter(|timescale| *timescale > 0)
        .ok_or_else(|| "The MP4 subtitle track has an invalid time scale".to_owned())?;
    let sample_count = reader
        .sample_count(track_id)
        .map_err(|_| "The MP4 subtitle sample table could not be read".to_owned())?;
    if sample_count > 20_000 {
        return Err("Subtitle track contains too many cues".to_owned());
    }
    let mut cues = Vec::new();
    for sample_id in 1..=sample_count {
        let Some(sample) = reader
            .read_sample(track_id, sample_id)
            .map_err(|_| "The MP4 subtitle sample could not be read".to_owned())?
        else {
            continue;
        };
        let Some(text) = mov_text_sample_text(&sample.bytes)? else {
            continue;
        };
        let start_ms = sample.start_time.saturating_mul(1_000) / u64::from(timescale);
        let duration_ms = u64::from(sample.duration).saturating_mul(1_000) / u64::from(timescale);
        cues.push((start_ms, start_ms.saturating_add(duration_ms.max(1)), text));
    }
    if cues.is_empty() {
        return Err("The selected embedded subtitle track has no readable text cues".to_owned());
    }
    Ok(cues_to_srt(&cues))
}

fn mov_text_sample_text(sample: &[u8]) -> Result<Option<String>, String> {
    let length = sample
        .get(..2)
        .map(|header| u16::from_be_bytes([header[0], header[1]]) as usize)
        .ok_or_else(|| "The MP4 subtitle sample is truncated".to_owned())?;
    let text = sample
        .get(2..2 + length)
        .ok_or_else(|| "The MP4 subtitle sample has an invalid text length".to_owned())?;
    if text.is_empty() {
        return Ok(None);
    }
    Ok(Some(String::from_utf8_lossy(text).into_owned()))
}

fn is_mov_text_codec(format: &str) -> bool {
    let format = format.to_ascii_lowercase();
    ["mov_text", "tx3g", "timed text"]
        .iter()
        .any(|codec| format.contains(codec))
}

fn is_translatable_text_codec(format: &str) -> bool {
    let format = format.to_ascii_lowercase();
    is_mov_text_codec(&format)
        || ["utf-8", "utf8", "ass", "ssa", "subrip", "webvtt"]
            .iter()
            .any(|codec| format.contains(codec))
}

#[cfg(test)]
mod mov_text_tests {
    use super::{is_translatable_text_codec, mov_text_sample_text};

    #[test]
    fn reads_mov_text_sample_and_ignores_trailing_style_data() {
        assert_eq!(
            mov_text_sample_text(&[0, 5, b'H', b'e', b'l', b'l', b'o', 0, 1, 0, 0]),
            Ok(Some("Hello".to_owned()))
        );
    }

    #[test]
    fn handles_empty_and_malformed_mov_text_samples() {
        assert_eq!(mov_text_sample_text(&[0, 0]), Ok(None));
        assert!(mov_text_sample_text(&[0, 4, b'x']).is_err());
        assert!(mov_text_sample_text(&[0]).is_err());
    }

    #[test]
    fn recognizes_mov_text_as_a_translatable_subtitle_format() {
        assert!(is_translatable_text_codec("mov_text"));
        assert!(is_translatable_text_codec("Timed Text"));
        assert!(is_translatable_text_codec("tx3g"));
        assert!(!is_translatable_text_codec("HDMV PGS"));
    }
}

fn srt_time(milliseconds: u64) -> String {
    let hours = milliseconds / 3_600_000;
    let minutes = (milliseconds / 60_000) % 60;
    let seconds = (milliseconds / 1_000) % 60;
    let millis = milliseconds % 1_000;
    format!("{hours:02}:{minutes:02}:{seconds:02},{millis:03}")
}

/// Serialize `(start_ms, end_ms, text)` cues as indexed SRT. The single
/// writer for every SRT output (browser captions, Matroska and MP4
/// embedded-subtitle extraction).
fn cues_to_srt(cues: &[(u64, u64, String)]) -> String {
    let mut output = String::new();
    for (index, (start, end, text)) in cues.iter().enumerate() {
        output.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            index + 1,
            srt_time(*start),
            srt_time(*end),
            text
        ));
    }
    output
}

fn external_subtitle_label(video: &std::path::Path, subtitle: &std::path::Path) -> String {
    let (language, detail) = external_subtitle_titles(video, subtitle);
    format!("{language} ({detail})")
}

fn external_subtitle_titles(
    video: &std::path::Path,
    subtitle: &std::path::Path,
) -> (String, String) {
    let stem = video
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    let candidate = subtitle
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    let format = subtitle
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_uppercase();
    if let Some((first, second)) = external_subtitle_pair(video, subtitle) {
        let merged = subtitle
            .file_stem()
            .and_then(|value| value.to_str())
            .is_some_and(|candidate| {
                candidate
                    .to_ascii_lowercase()
                    .split(['.', '_', ' '])
                    .skip(1)
                    .any(|part| part == "merge")
            });
        return (
            format!("{} + {}", plex_language(&first).1, plex_language(&second).1),
            if merged {
                format!("Bilingual {format} External · Merged")
            } else {
                format!("Bilingual {format} External")
            },
        );
    }
    let (_, language) = plex_language(&external_subtitle_language_token(stem, candidate));
    if language == "Unknown" {
        (format, "External".to_owned())
    } else {
        (language.to_owned(), format!("{format} External"))
    }
}

fn external_subtitle_language(
    video: &std::path::Path,
    subtitle: &std::path::Path,
) -> (&'static str, &'static str) {
    if let Some((first, _)) = external_subtitle_pair(video, subtitle) {
        return plex_language(&first);
    }
    let stem = video
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    let candidate = subtitle
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or_default();
    plex_language(&external_subtitle_language_token(stem, candidate))
}

pub(crate) fn external_subtitle_pair(
    video: &std::path::Path,
    subtitle: &std::path::Path,
) -> Option<(String, String)> {
    let stem = video.file_stem()?.to_str()?;
    let candidate = subtitle.file_stem()?.to_str()?;
    let suffix = candidate
        .get(stem.len()..)
        .filter(|_| {
            candidate
                .get(..stem.len())
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case(stem))
        })?
        .trim_start_matches(['.', '_']);
    let pair = suffix.split(['.', '_', ' ']).next()?;
    let mut languages = pair.split('-');
    let first = languages.next()?.to_ascii_lowercase();
    let second = languages.next()?.to_ascii_lowercase();
    if languages.next().is_some()
        || first.len() != 2
        || second.len() != 2
        || isolang::Language::from_639_1(&first).is_none()
        || isolang::Language::from_639_1(&second).is_none()
        || first == second
    {
        return None;
    }
    Some((first, second))
}

/// The item's MID object directory (`data/<shard>/<MID>` in config storage,
/// `.hbgr/objects/<MID>` in media storage). Every stored subtitle lives here,
/// never beside the media file (@rules.subtitles.subtitle_storage_mid).
fn subtitle_object_dir(state: &AppState, media: &Media) -> PathBuf {
    let storage = state
        .config
        .lock()
        .ok()
        .map(|config| config.metadata_storage.clone())
        .unwrap_or_else(|| "config".to_owned());
    let config_dir = state
        .config_path
        .parent()
        .unwrap_or(std::path::Path::new("."));
    crate::media_store::object_dir(config_dir, &storage, &media.path, &media.id)
}

/// A user-provided bilingual subtitle beside the media. It is read and reused
/// as an external track, never copied or overwritten.
fn external_bilingual_subtitle_path(
    media: &Media,
    first: &str,
    second: &str,
    extension: &str,
) -> PathBuf {
    let stem = media
        .path
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("subtitle");
    media
        .path
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .join(format!(
            "{stem}.{}-{}.{}",
            first.to_ascii_lowercase(),
            second.to_ascii_lowercase(),
            extension.to_ascii_lowercase()
        ))
}

pub(crate) fn configured_bilingual_subtitle_path(
    state: &AppState,
    media: &Media,
    first: &str,
    second: &str,
    extension: &str,
) -> PathBuf {
    subtitle_object_dir(state, media).join(format!(
        "{}-{}.{}",
        first.to_ascii_lowercase(),
        second.to_ascii_lowercase(),
        extension.to_ascii_lowercase()
    ))
}

/// A single-language translation, stored in the item's MID object directory in
/// both storage modes.
pub(crate) fn configured_single_subtitle_path(
    state: &AppState,
    media: &Media,
    language: &str,
    extension: &str,
) -> PathBuf {
    subtitle_object_dir(state, media).join(format!(
        "{}.{}",
        language.to_ascii_lowercase(),
        extension.to_ascii_lowercase()
    ))
}

async fn ensure_merged_bilingual_sidecar(
    state: &AppState,
    media: &Media,
    first_language: &str,
    second_language: &str,
) -> Result<Option<PathBuf>, String> {
    let files = external_subtitle_files(&media.path).await;
    let source_for = |language: &str| {
        files.iter().find(|path| {
            external_subtitle_pair(&media.path, path).is_none()
                && external_subtitle_language(&media.path, path).0 == language
        })
    };
    let (Some(first_path), Some(second_path)) =
        (source_for(first_language), source_for(second_language))
    else {
        return Ok(None);
    };
    let first_extension = first_path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("srt")
        .to_ascii_lowercase();
    let second_extension = second_path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("srt")
        .to_ascii_lowercase();
    let output_extension = if first_extension == second_extension {
        first_extension.as_str()
    } else {
        "srt"
    };
    // Two individual external language files merge into the canonical
    // bilingual artifact inside the item's MID object directory.
    let output_path = configured_bilingual_subtitle_path(
        state,
        media,
        first_language,
        second_language,
        output_extension,
    );
    if tokio::fs::metadata(&output_path).await.is_ok() {
        return Ok(Some(output_path));
    }
    let first_contents = tokio::fs::read_to_string(first_path)
        .await
        .map_err(|_| "Could not read the first subtitle track for merging".to_owned())?;
    let second_contents = tokio::fs::read_to_string(second_path)
        .await
        .map_err(|_| "Could not read the second subtitle track for merging".to_owned())?;
    let first_cues =
        subtitles::parse_subtitles(&subtitle_to_vtt(&first_contents, &first_extension))?;
    let second_cues =
        subtitles::parse_subtitles(&subtitle_to_vtt(&second_contents, &second_extension))?;
    let merged = merge_subtitle_cues(&first_cues, &second_cues)?;
    save_bilingual_sidecar(&output_path, &merged, output_extension).await?;
    Ok(Some(output_path))
}

fn merge_subtitle_cues(
    first: &[subtitles::Cue],
    second: &[subtitles::Cue],
) -> Result<String, String> {
    let first_times = first
        .iter()
        .map(|cue| Some((subtitle_time_ms(&cue.start)?, subtitle_time_ms(&cue.end)?)))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| "Subtitle merge found an invalid timestamp".to_owned())?;
    let second_times = second
        .iter()
        .map(|cue| Some((subtitle_time_ms(&cue.start)?, subtitle_time_ms(&cue.end)?)))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| "Subtitle merge found an invalid timestamp".to_owned())?;
    let mut used_second = vec![false; second.len()];
    let mut merged = Vec::new();
    for (index, cue) in first.iter().enumerate() {
        let (start, end) = first_times[index];
        let candidate = second
            .iter()
            .enumerate()
            .filter(|(index, _)| !used_second[*index])
            .filter_map(|(index, candidate)| {
                let (other_start, other_end) = second_times[index];
                let close = (start - other_start).abs() <= 1_500
                    && start <= other_end
                    && other_start <= end;
                close.then_some((
                    index,
                    candidate,
                    other_start,
                    other_end,
                    (start - other_start).abs(),
                ))
            })
            .min_by_key(|(_, _, _, _, distance)| *distance);
        let (start_text, end_text, text) =
            if let Some((index, other, other_start, other_end, _)) = candidate {
                used_second[index] = true;
                let merged_start = if start <= other_start {
                    &cue.start
                } else {
                    &other.start
                };
                let merged_end = if end >= other_end {
                    &cue.end
                } else {
                    &other.end
                };
                (
                    merged_start.clone(),
                    merged_end.clone(),
                    format!("{}\n{}", cue.text, other.text),
                )
            } else {
                (cue.start.clone(), cue.end.clone(), cue.text.clone())
            };
        merged.push(subtitles::Cue {
            start: start_text,
            end: end_text,
            text,
        });
    }
    for (index, cue) in second.iter().enumerate() {
        if !used_second[index] {
            merged.push(cue.clone());
        }
    }
    merged.sort_by_key(|cue| subtitle_time_ms(&cue.start).unwrap_or_default());
    let mut vtt = String::from("WEBVTT\n\n");
    for cue in merged {
        vtt.push_str(&format!(
            "{} --> {}\n{}\n\n",
            cue.start.replace(',', "."),
            cue.end.replace(',', "."),
            cue.text
        ));
    }
    Ok(vtt)
}

fn subtitle_time_ms(value: &str) -> Option<i64> {
    let value = value.split_whitespace().next()?;
    let parts = value.split(':').collect::<Vec<_>>();
    let (hours, minutes, seconds) = match parts.as_slice() {
        [minutes, seconds] => (0i64, minutes.parse::<i64>().ok()?, *seconds),
        [hours, minutes, seconds] => (
            hours.parse::<i64>().ok()?,
            minutes.parse::<i64>().ok()?,
            *seconds,
        ),
        _ => return None,
    };
    let (seconds, millis) = seconds.replace(',', ".").split_once('.').map_or_else(
        || Some((seconds.parse::<i64>().ok()?, 0i64)),
        |(seconds, millis)| {
            Some((
                seconds.parse::<i64>().ok()?,
                millis
                    .chars()
                    .take(3)
                    .collect::<String>()
                    .parse::<i64>()
                    .ok()?
                    * 10i64.pow(3u32.saturating_sub(millis.len().min(3) as u32)),
            ))
        },
    )?;
    Some(((hours * 60 + minutes) * 60 + seconds) * 1000 + millis)
}

fn subtitle_to_vtt(contents: &str, extension: &str) -> String {
    match extension {
        "srt" => srt_to_vtt(contents),
        "ass" => ass_to_vtt(contents),
        _ => contents.to_owned(),
    }
}

fn vtt_to_ass(contents: &str) -> String {
    let mut output = String::from(
        "[Script Info]\nScriptType: v4.00+\nWrapStyle: 0\nScaledBorderAndShadow: yes\n\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Default,Arial,20,&H00FFFFFF,&H000000FF,&H00000000,&H80000000,0,0,1,2,0,2,20,20,20,1\n\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
    );
    for block in contents.replace("\r\n", "\n").split("\n\n") {
        let mut lines = block.lines();
        let first = lines.next().unwrap_or_default();
        if first.trim_start().starts_with("WEBVTT") || !first.contains(" --> ") {
            continue;
        }
        let mut timing = first.split(" --> ");
        let Some(start) = timing.next() else { continue };
        let Some(end) = timing.next() else { continue };
        let text = lines.collect::<Vec<_>>().join("\\N");
        if text.is_empty() {
            continue;
        }
        output.push_str(&format!(
            "Dialogue: 0,{},{},Default,,0,0,0,,{}\n",
            vtt_time_to_ass(start),
            vtt_time_to_ass(end),
            text
        ));
    }
    output
}

fn vtt_time_to_ass(value: &str) -> String {
    let value = value.split_whitespace().next().unwrap_or(value);
    let mut parts = value.split(':');
    let hours = parts
        .next()
        .unwrap_or("0")
        .parse::<u32>()
        .unwrap_or_default();
    let minutes = parts
        .next()
        .unwrap_or("0")
        .parse::<u32>()
        .unwrap_or_default();
    let seconds = parts
        .next()
        .unwrap_or("0")
        .parse::<f64>()
        .unwrap_or_default();
    format!("{}:{:02}:{:05.2}", hours, minutes, seconds)
}

fn external_subtitle_language_token<'a>(stem: &str, candidate: &'a str) -> String {
    let suffix = candidate
        .get(stem.len()..)
        .filter(|_| {
            candidate
                .get(..stem.len())
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case(stem))
        })
        .unwrap_or_default()
        .trim_start_matches(['.', '_']);
    suffix
        .split(['.', '_', ' '])
        .find(|token| {
            !token.is_empty()
                && !matches!(
                    token.to_ascii_lowercase().as_str(),
                    "forced" | "default" | "sdh" | "hi"
                )
        })
        .unwrap_or_default()
        .to_owned()
}

fn is_translatable_embedded_track(track: &serde_json::Value) -> bool {
    technical_text(track, "@type") == Some("Text")
        && technical_text(track, "Format")
            .or_else(|| technical_text(track, "CodecID"))
            .is_some_and(is_translatable_text_codec)
}

fn supports_embedded_subtitle_extraction(media: &Media) -> bool {
    matches!(
        media.container.to_ascii_lowercase().as_str(),
        "mkv" | "matroska" | "webm" | "mp4" | "m4v" | "mov"
    )
}

pub(crate) async fn web_audio_tracks(state: &AppState, media: &Media) -> Vec<AudioTrack> {
    let Some(info) = media_info_for(state, media).await else {
        return Vec::new();
    };
    technical_tracks(&info)
        .iter()
        .filter(|track| technical_text(track, "@type") == Some("Audio"))
        .enumerate()
        .filter_map(|(index, track)| {
            let stream_id = technical_track_id(track).saturating_add(1);
            (stream_id <= (1_u64 << 53) - 1).then(|| AudioTrack {
                label: plex_track_label(track, 2),
                language: plex_track_language(track).0.to_owned(),
                stream_id,
                index,
            })
        })
        .collect()
}

/// Shared subtitle display order: bilingual entries first, then alphabetical
/// by label. Used by both the web track list and the Plex stream list.
pub(crate) fn subtitle_order_key(is_bilingual: bool, label: &str) -> (bool, String) {
    (!is_bilingual, label.to_ascii_lowercase())
}

pub(crate) async fn subtitle_tracks(state: &AppState, media: &Media) -> Vec<SubtitleTrack> {
    let started = Instant::now();
    let mut tracks = Vec::new();
    let (bilingual_enabled, subtitle_primary, subtitle_secondary) =
        configured_bilingual_languages(state);
    let languages = bilingual_enabled.then_some((subtitle_primary, subtitle_secondary));
    let bilingual_enabled = languages.is_some();
    if let Some((first, second)) = languages.as_ref() {
        let _ = ensure_merged_bilingual_sidecar(state, media, first, second).await;
    }
    let downloaded_subtitles = state
        .db
        .lock()
        .ok()
        .map(|db| subtitle_provider::downloaded_subtitles_for_media(&db, &media.id))
        .unwrap_or_default();
    let downloaded_paths = downloaded_subtitles
        .iter()
        .filter_map(|downloaded| downloaded.storage_path.as_deref())
        .collect::<Vec<_>>();
    let generated_bilingual_paths = languages.as_ref().map(|(first, second)| {
        ["srt", "vtt", "ass"].map(|extension| {
            configured_bilingual_subtitle_path(state, media, first, second, extension)
        })
    });
    for path in external_subtitle_files(&media.path).await {
        // A downloaded subtitle written beside the media is listed once, as
        // its downloaded stream, not again as an external file.
        if downloaded_paths
            .iter()
            .any(|owned| std::path::Path::new(owned) == path)
        {
            continue;
        }
        if !bilingual_enabled && external_subtitle_pair(&media.path, &path).is_some() {
            continue;
        }
        if generated_bilingual_paths
            .as_ref()
            .is_some_and(|paths| paths.contains(&path))
        {
            continue;
        }
        let pair = external_subtitle_pair(&media.path, &path);
        let label = match pair.as_ref() {
            Some((first, second)) => format!(
                "Bilingual: {} + {}",
                plex_language(first).1,
                plex_language(second).1
            ),
            None => format!("External: {}", external_subtitle_label(&media.path, &path)),
        };
        tracks.push(SubtitleTrack {
            label,
            url: web_subtitle_stream_url(media, plex_external_subtitle_id(media, &path)),
            stream_id: plex_external_subtitle_id(media, &path),
            language: Some(external_subtitle_language(&media.path, &path).0.to_owned()),
            source: SubtitleSource::External,
            bilingual: pair.is_some(),
            pending_bilingual: false,
            generating: false,
        });
    }
    if let Some((first, second)) = languages.as_ref() {
        let stream_id = plex_translated_subtitle_id(media, first, second);
        if !tracks.iter().any(|track| track.stream_id == stream_id) {
            let saved = ["srt", "vtt", "ass"].into_iter().any(|extension| {
                configured_bilingual_subtitle_path(state, media, first, second, extension).is_file()
            });
            let checkpoint = bilingual_checkpoint_path(state, media, first, second).is_file();
            let selected_checkpoint = stored_plex_stream_selection(state, media)
                .and_then(|selection| selection.subtitle_stream_id)
                == Some(stream_id);
            let language_pair = format!("{} + {}", plex_language(first).1, plex_language(second).1);
            if saved {
                tracks.push(SubtitleTrack {
                    label: format!("Bilingual: {language_pair}"),
                    url: web_bilingual_subtitle_url(media),
                    stream_id,
                    language: Some(first.clone()),
                    source: SubtitleSource::Generated,
                    bilingual: true,
                    pending_bilingual: false,
                    generating: false,
                });
            } else if checkpoint && selected_checkpoint {
                tracks.push(SubtitleTrack {
                    label: format!("{language_pair} (generating…)"),
                    url: web_bilingual_subtitle_url(media),
                    stream_id,
                    language: Some(first.clone()),
                    source: SubtitleSource::Generated,
                    bilingual: true,
                    pending_bilingual: false,
                    generating: true,
                });
            } else {
                tracks.push(SubtitleTrack {
                    label: format!("{language_pair} (generate)"),
                    url: web_bilingual_subtitle_url(media),
                    stream_id,
                    language: None,
                    source: SubtitleSource::Generated,
                    bilingual: false,
                    pending_bilingual: true,
                    generating: false,
                });
            }
        }
    }
    for language in generated_single_languages(state, media).await {
        tracks.push(SubtitleTrack {
            label: format!("Translated: {}", plex_language(&language).1),
            url: format!("{}&translated={language}", web_subtitle_url(media)),
            stream_id: plex_translated_single_subtitle_id(media, &language),
            language: Some(language),
            source: SubtitleSource::Generated,
            bilingual: false,
            pending_bilingual: false,
            generating: false,
        });
    }
    // Provider-downloaded subtitles are addressed by their stable stream id
    // like every other source (@rules.subtitles.downloaded_storage).
    for downloaded in downloaded_subtitles {
        let provider_title = if downloaded.provider == "plex" {
            "Plex"
        } else {
            "OpenSubtitles"
        };
        tracks.push(SubtitleTrack {
            label: format!(
                "Downloaded: {} ({provider_title})",
                plex_language(&downloaded.language).1
            ),
            url: web_subtitle_stream_url(media, downloaded.stream_id),
            stream_id: downloaded.stream_id,
            language: Some(downloaded.language.clone()),
            source: SubtitleSource::Downloaded,
            bilingual: false,
            pending_bilingual: false,
            generating: false,
        });
    }
    let info = media_info_for(state, media).await;
    if supports_embedded_subtitle_extraction(media) {
        if let Some(info) = info {
            for track in technical_tracks(&info)
                .into_iter()
                .filter(|track| is_translatable_embedded_track(track))
            {
                let stream_id = technical_track_id(track).saturating_add(1);
                if stream_id > (1_u64 << 53) - 1 {
                    continue;
                }
                let label = plex_track_label(track, 3);
                tracks.push(SubtitleTrack {
                    label: format!("Embedded: {label}"),
                    url: web_subtitle_stream_url(media, stream_id),
                    stream_id,
                    language: Some(plex_track_language(track).0.to_owned()),
                    source: SubtitleSource::Embedded,
                    bilingual: false,
                    pending_bilingual: false,
                    generating: false,
                });
            }
        }
    }
    tracks.sort_by_key(|track| {
        subtitle_order_key(
            track.bilingual || track.pending_bilingual || track.generating,
            &track.label,
        )
    });
    let elapsed_ms = started.elapsed().as_millis();
    if elapsed_ms > 250 {
        info!(
            path = %media.path.display(),
            elapsed_ms,
            tracks = tracks.len(),
            "subtitle tracks built"
        );
    }
    tracks
}

fn matched_tv_show_metadata(
    state: &AppState,
    media_index: &[Media],
    show_directory: &std::path::Path,
) -> Option<serde_json::Value> {
    media_index
        .iter()
        .filter(|media| media.path.starts_with(show_directory))
        .find_map(|media| {
            let (library_id, library) = media_library(state, media)?;
            let root = library
                .folders
                .iter()
                .find(|folder| media.path.starts_with(folder))?;
            // The show record is the single source of truth; its TMDB-shaped
            // view is the one conversion every consumer reads (@rules.dry).
            let record =
                metadata_records::read_show_record(state, library_id, root, show_directory)?;
            record
                .tmdb_id
                .is_some()
                .then(|| record.to_metadata_json())
        })
}

fn srt_to_vtt(contents: &str) -> String {
    let mut output = String::from("WEBVTT\n\n");
    for block in contents.replace("\r\n", "\n").split("\n\n") {
        let mut lines = block.lines();
        let first = lines.next().unwrap_or_default();
        let timing = if first.contains(" --> ") {
            first
        } else {
            lines.next().unwrap_or_default()
        };
        if !timing.contains(" --> ") {
            continue;
        }
        output.push_str(&timing.replace(',', "."));
        output.push('\n');
        for line in lines {
            output.push_str(line);
            output.push('\n');
        }
        output.push('\n');
    }
    output
}

fn ass_to_vtt(contents: &str) -> String {
    let mut output = String::from("WEBVTT\n\n");
    for line in contents
        .lines()
        .filter(|line| line.starts_with("Dialogue:"))
    {
        let fields = line
            .strip_prefix("Dialogue:")
            .unwrap_or_default()
            .trim()
            .splitn(10, ',')
            .collect::<Vec<_>>();
        if fields.len() < 10 {
            continue;
        }
        let start = ass_timestamp(fields[1]);
        let end = ass_timestamp(fields[2]);
        let text = fields[9].replace("\\N", "\n").replace("\\n", "\n");
        let text = strip_ass_tags(&text);
        output.push_str(&format!("{} --> {}\n{}\n\n", start, end, text));
    }
    output
}

fn ass_timestamp(value: &str) -> String {
    let parts = value.trim().split(':').collect::<Vec<_>>();
    if parts.len() != 3 {
        return "00:00:00.000".to_owned();
    }
    let seconds = parts[2].parse::<f32>().unwrap_or_default();
    format!(
        "{:02}:{:02}:{:06.3}",
        parts[0].parse::<u32>().unwrap_or_default(),
        parts[1].parse::<u32>().unwrap_or_default(),
        seconds
    )
}

fn strip_ass_tags(value: &str) -> String {
    let mut output = String::new();
    let mut in_tag = false;
    for character in value.chars() {
        match character {
            '{' => in_tag = true,
            '}' => in_tag = false,
            _ if !in_tag => output.push(character),
            _ => {}
        }
    }
    output
}

pub(crate) fn tv_episode_display_name(name: &str) -> String {
    let stem = std::path::Path::new(name)
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or(name);
    let Some((_, (episode, episode_end), marker_end)) = tv_episode_marker(stem) else {
        return name.to_owned();
    };
    let title = clean_episode_title(&stem[marker_end..]);
    let episode_label = episode_end
        .map(|end| format!("Episodes {episode}–{end}"))
        .unwrap_or_else(|| format!("Episode {episode}"));
    title
        .map(|title| format!("{episode_label} · {title}"))
        .unwrap_or(episode_label)
}

/// True while a library's artwork-related background work is running — the
/// metadata pull, image indexing/thumbnails, or frame-cover warmup — so
/// cover-less cards can say "refreshing" instead of "unavailable" while the
/// pull is in flight.
pub(crate) fn library_artwork_work_active(state: &AppState, library_index: usize) -> bool {
    let metadata = format!("library-{library_index}-metadata");
    let images = format!("library-{library_index}-images");
    let covers = format!("library-{library_index}-covers");
    state
        .metrics
        .any_scan(|scan| scan.key == metadata || scan.key == images || scan.key == covers)
}

/// Subtitle URLs address the media item by the same 7-char id as every other
/// web item URL (@rules.harbinger.media_artwork_ids). External and embedded
/// tracks are selected by stream id; bilingual tracks by the flag.
pub(crate) fn web_subtitle_url(media: &Media) -> String {
    format!(
        "/web/subtitle?id={}",
        crate::media_store::short_id(&media.id)
    )
}

pub(crate) fn web_subtitle_stream_url(media: &Media, stream_id: u64) -> String {
    format!("{}&stream={stream_id}", web_subtitle_url(media))
}

pub(crate) fn web_bilingual_subtitle_url(media: &Media) -> String {
    format!("{}&bilingual=true", web_subtitle_url(media))
}

pub(crate) fn url_encode(value: &str) -> String {
    value
        .as_bytes()
        .iter()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (*byte as char).to_string()
            }
            _ => format!("%{:02X}", byte),
        })
        .collect()
}

pub(crate) fn xml_escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            // XML 1.0 forbids C0 controls other than tab/LF/CR and the two
            // noncharacters; a strict reader rejects the whole feed over one.
            '\t' | '\n' | '\r'
            | '\u{20}'..='\u{D7FF}'
            | '\u{E000}'..='\u{FFFD}'
            | '\u{10000}'..='\u{10FFFF}' => escaped.push(character),
            _ => {}
        }
    }
    escaped
}

async fn log_not_found(State(state): State<AppState>, req: Request<Body>) -> Response {
    if let Some(resource) = req
        .uri()
        .path()
        .strip_prefix("/video/:/transcode/universal/session/")
    {
        return plex_remux_resource(
            &state,
            resource,
            req.method().clone(),
            req.headers().clone(),
        )
        .await;
    }

    if req.uri().path() == "/video/:/transcode/universal/decision" {
        let query = req
            .uri()
            .query()
            .and_then(|query| serde_urlencoded::from_str::<BTreeMap<String, String>>(query).ok());
        let Some(query) = query else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        info!(
            protocol = ?query.get("protocol"),
            direct_play = ?query.get("directPlay"),
            direct_stream = ?query.get("directStream"),
            direct_stream_audio = ?query.get("directStreamAudio"),
            media_index = ?query.get("mediaIndex"),
            part_index = ?query.get("partIndex"),
            media_path = ?query.get("path"),
            plex_product = ?query.get("X-Plex-Product"),
            client_profile = ?query.get("X-Plex-Client-Profile-Name"),
            client_platform = ?query.get("X-Plex-Platform"),
            "Plex universal playback decision requested"
        );
        return plex_playback_decision(State(state), Query(query)).await;
    }
    if let Some(extension) = req
        .uri()
        .path()
        .strip_prefix("/video/:/transcode/universal/start.")
    {
        let query = req
            .uri()
            .query()
            .and_then(|query| serde_urlencoded::from_str::<BTreeMap<String, String>>(query).ok())
            .unwrap_or_default();
        info!(
            extension,
            protocol = ?query.get("protocol"),
            direct_play = ?query.get("directPlay"),
            direct_stream = ?query.get("directStream"),
            direct_stream_audio = ?query.get("directStreamAudio"),
            offset = ?query.get("offset"),
            media_path = ?query.get("path"),
            plex_product = ?query.get("X-Plex-Product"),
            client_profile = ?query.get("X-Plex-Client-Profile-Name"),
            client_platform = ?query.get("X-Plex-Platform"),
            profile_requests_hls_mkv = plex_profile_requests_hls_mkv(&query),
            "Plex universal stream start requested"
        );
        if extension.eq_ignore_ascii_case("mpd") || extension.eq_ignore_ascii_case("m3u8") {
            return plex_remux_start(&state, extension, &query).await;
        }
        let Some(media) = plex_playback_media_from_query(&state, &query) else {
            warn!(
                extension,
                reason = "media_not_found",
                "Plex passthrough stream rejected"
            );
            return StatusCode::NOT_FOUND.into_response();
        };
        return plex_protocol_response(
            stream_file(&media, req.method().clone(), req.headers().clone(), false).await,
        );
    }
    if req.uri().path() == "/photo/:/transcode" {
        let query = req
            .uri()
            .query()
            .and_then(|query| serde_urlencoded::from_str::<BTreeMap<String, String>>(query).ok());
        let Some(source) = query.and_then(|query| query.get("url").cloned()) else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        if let Some(user_id) = plex_user_avatar_source(&source) {
            return plex_user_avatar(&state, &user_id).await;
        }

        let Some((id, filename)) = plex_photo_source(&source) else {
            let source_path = Uri::try_from(source.as_str())
                .ok()
                .map(|uri| uri.path().to_owned())
                .unwrap_or_else(|| "<invalid-uri>".to_owned());
            warn!(
                status = StatusCode::NOT_FOUND.as_u16(),
                source_path, "unsupported Plex photo source"
            );
            let mut response = StatusCode::NOT_FOUND.into_response();
            response.extensions_mut().insert(SuppressHttpResponseLog);
            return response;
        };
        return plex_artwork(&state, &id, filename).await;
    }
    if matches!(
        req.uri().path(),
        "/:/websockets/notifications" | "/:/websocket/notifications"
    ) {
        let (mut parts, _) = req.into_parts();
        return match WebSocketUpgrade::from_request_parts(&mut parts, &()).await {
            Ok(upgrade) => plex_notification_response(upgrade, state.clone()),
            Err(rejection) => rejection.into_response(),
        };
    }
    if req.uri().path() == "/:/timeline" {
        let query = req
            .uri()
            .query()
            .and_then(|query| serde_urlencoded::from_str::<PlexTimelineQuery>(query).ok());
        let Some(query) = query else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let headers = req.headers().clone();
        let request_token = plex_request_token(&headers, req.uri()).map(str::to_owned);
        return plex_timeline(&state, query, headers, request_token);
    }
    if req.uri().path() == "/:/prefs" {
        return plex_prefs(&state);
    }
    if matches!(req.uri().path(), "/:/scrobble" | "/:/unscrobble") {
        let watched = req.uri().path() == "/:/scrobble";
        let query = req
            .uri()
            .query()
            .and_then(|query| serde_urlencoded::from_str::<PlexScrobbleQuery>(query).ok());
        let Some(query) = query else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let headers = req.headers().clone();
        let request_token = plex_request_token(&headers, req.uri()).map(str::to_owned);
        return plex_scrobble(&state, query, watched, headers, request_token);
    }
    warn!(method = %req.method(), path = %req.uri().path(), "unsupported route");
    StatusCode::NOT_FOUND.into_response()
}

pub(crate) fn prune_plex_remux_sessions(state: &AppState) {
    if let Ok(mut sessions) = state.plex_remux_sessions.lock() {
        let now = Instant::now();
        sessions.retain(|_, session| session.expires_at > now);
    }
}

pub(crate) fn spawn_plex_webhook_delivery(
    state: &AppState,
    event: &'static str,
    media_id: String,
    position: i64,
    duration: Option<i64>,
    headers: HeaderMap,
    request_token: Option<String>,
) {
    let state = state.clone();
    let player = plex_webhook_player(&headers);
    let delivery_lock = state.plex_webhook_delivery_lock.clone();

    tokio::spawn(async move {
        let _guard = delivery_lock.lock().await;
        deliver_plex_webhook(
            &state,
            event,
            &media_id,
            position,
            duration,
            player,
            request_token,
        )
        .await;
    });
}

async fn deliver_plex_webhook(
    state: &AppState,
    event: &'static str,
    media_id: &str,
    position: i64,
    duration: Option<i64>,
    player: serde_json::Value,
    request_token: Option<String>,
) {
    let Some(server_token) = plex_webhook_server_token(state) else {
        warn!(
            event,
            reason = "server_not_claimed",
            "Plex webhook delivery skipped"
        );
        return;
    };
    let Some((media, metadata)) = plex_webhook_metadata(state, media_id, position, duration).await
    else {
        warn!(
            event,
            reason = "media_not_found",
            "Plex webhook delivery skipped"
        );
        return;
    };
    let Ok(client) = crate::http::client_builder()
        .timeout(Duration::from_secs(5))
        .build()
    else {
        warn!(
            event,
            reason = "http_client_unavailable",
            "Plex webhook delivery skipped"
        );
        return;
    };
    let (profile, access_tokens, configuration) = tokio::join!(
        plex_webhook_account(&client, state, &server_token),
        plex_webhook_access_tokens(&client, state, &server_token),
        plex_webhook_destinations(&client, state, &server_token)
    );
    let Ok(configuration) = configuration else {
        warn!(
            event,
            reason = "destination_lookup_failed",
            "Plex webhook delivery skipped"
        );
        return;
    };
    let owner_id = configuration.owner_id;
    let mut account = access_tokens
        .as_deref()
        .map(|body| {
            plex_webhook_account_from_access_tokens(
                body,
                request_token.as_deref(),
                &server_token,
                owner_id.as_deref(),
            )
        })
        .unwrap_or_else(|| serde_json::json!({}));
    for field in ["id", "title", "username", "thumb"] {
        if account.get(field).is_none() {
            if let Some(value) = profile.get(field) {
                account[field] = value.clone();
            }
        }
    }
    if account.get("id").is_none() {
        if let Some(id) = &owner_id {
            account["id"] = id
                .parse::<u64>()
                .map(serde_json::Value::from)
                .unwrap_or_else(|_| serde_json::json!(id));
        }
    }
    let account_id = account.get("id").and_then(|id| {
        id.as_str()
            .map(str::to_owned)
            .or_else(|| id.as_u64().map(|id| id.to_string()))
    });
    let is_owner = owner_id.as_deref() == account_id.as_deref();
    let destinations =
        plex_webhook_destinations_for_account(configuration.destinations, account_id.as_deref());
    if destinations.is_empty() {
        info!(
            event,
            "no Plex webhook destinations are configured for this account"
        );
        return;
    }
    let payload = serde_json::json!({
        "event": event,
        "user": true,
        "owner": is_owner,
        "Account": account,
        "Server": {
            "title": server_name(state),
            "uuid": state.machine_identifier.as_ref()
        },
        "Player": player,
        "Metadata": metadata
    });
    let thumbnail = if event == "media.play" {
        plex_frame_cover(state, &media).await
    } else {
        None
    };
    for (index, destination) in destinations.iter().enumerate() {
        let Ok(payload_part) =
            reqwest::multipart::Part::text(payload.to_string()).mime_str("application/json")
        else {
            continue;
        };
        let mut form = reqwest::multipart::Form::new().part("payload", payload_part);
        if let Some(thumbnail) = &thumbnail {
            if let Ok(part) = reqwest::multipart::Part::bytes(thumbnail.clone())
                .file_name("thumb.jpg")
                .mime_str("image/jpeg")
            {
                form = form.part("thumb", part);
            }
        }
        match client
            .post(destination.clone())
            .multipart(form)
            .send()
            .await
        {
            Ok(response) if response.status().is_success() => {
                info!(event, destination_index = index, "Plex webhook delivered");
            }
            Ok(response) => {
                warn!(
                    event,
                    destination_index = index,
                    status = response.status().as_u16(),
                    "Plex webhook destination rejected event"
                );
            }
            Err(error) => {
                warn!(
                    event,
                    destination_index = index,
                    timed_out = error.is_timeout(),
                    "Plex webhook destination request failed"
                );
            }
        }
    }
}

#[derive(Clone)]
struct SuppressHttpResponseLog;

#[derive(Deserialize)]
pub(crate) struct AdminLoginForm {
    pub(crate) password: String,
    #[serde(default)]
    pub(crate) confirm_password: String,
}

/// The name of Harbinger's web session cookie, shared by every web surface
/// that issues, reads, or clears it.
pub(crate) const SESSION_COOKIE: &str = "harbinger_session";

/// The web session token this request carries in its cookie, if any.
pub(crate) fn session_cookie_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(|cookie| {
            cookie
                .split(';')
                .find_map(|part| part.trim().strip_prefix(SESSION_COOKIE).and_then(|rest| rest.strip_prefix('=')))
        })
}

/// The key a web session token is stored under in `web_sessions`.
pub(crate) fn hash_session_token(token: &str) -> String {
    format!("{:x}", Sha256::digest(token.as_bytes()))
}

/// The `Set-Cookie` header value for the web session; `None` clears it.
pub(crate) fn session_cookie_header(token: Option<&str>) -> String {
    match token {
        Some(token) => {
            format!("{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age=1209600")
        }
        None => {
            format!("{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0")
        }
    }
}

fn issue_web_session(state: &AppState) -> Response {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    let token = URL_SAFE_NO_PAD.encode(bytes);
    let token_hash = hash_session_token(&token);
    let now = crate::clock::now_seconds();
    if state.db.lock().ok().is_none_or(|db| {
        db.execute(
            "INSERT INTO web_sessions (token_hash, expires_at, user_id) VALUES (?1, ?2, 'admin')",
            (&token_hash, now + 60 * 60 * 24 * 14),
        )
        .is_err()
    }) {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let mut response = Redirect::to("/").into_response();
    if let Ok(value) = HeaderValue::from_str(&session_cookie_header(Some(&token))) {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }
    response
}

fn refresh_web_session_cookie(headers: &HeaderMap, response: &mut Response) {
    let Some(token) = session_cookie_token(headers) else {
        return;
    };
    if let Ok(value) = HeaderValue::from_str(&session_cookie_header(Some(&token))) {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }
}

pub(crate) fn media_modified_at(media: &Media) -> u64 {
    std::fs::metadata(&media.path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}

pub(crate) fn query_bool(query: &BTreeMap<String, String>, key: &str) -> bool {
    matches!(
        query.get(key).map(String::as_str),
        Some("1") | Some("true") | Some("TRUE")
    )
}

pub(crate) fn query_i64(query: &BTreeMap<String, String>, key: &str) -> Option<i64> {
    query.get(key).and_then(|value| value.trim().parse().ok())
}

pub(crate) fn marker_include_value(value: Option<&str>) -> bool {
    matches!(value, Some("1") | Some("true") | Some("TRUE"))
}

pub(crate) fn marker_include_requested(uri: &Uri) -> bool {
    marker_include_value(plex_query_value(uri, "includeMarkers"))
}

pub(crate) fn attach_markers_to_item(
    state: &AppState,
    item: &mut serde_json::Value,
    media_key: &str,
    include_markers: bool,
) {
    if !include_markers {
        return;
    }
    let Ok(markers) = state
        .db
        .lock()
        .map_err(|_| ())
        .and_then(|db| markers::markers_for_media(&db, media_key).map_err(|_| ()))
    else {
        return;
    };
    if !markers.is_empty() {
        item["Marker"] = serde_json::json!(markers);
    }
}

pub(crate) fn marker_response(markers: Vec<markers::SkipMarker>) -> Response {
    plex_json(serde_json::json!({
        "MediaContainer": {
            "size": markers.len(),
            "Marker": markers,
        }
    }))
}

pub(crate) async fn media_duration_ms(media: &Media) -> Option<i64> {
    inspect_media(&media.path)
        .await
        .and_then(|info| technical_duration_ms(&info))
}

fn portable_relative_path(path: &std::path::Path) -> String {
    path.components()
        .filter_map(|component| match component {
            Component::Normal(part) => Some(part.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn media_fingerprint(root: &std::path::Path, media: &Media) -> String {
    let relative = media.path.strip_prefix(root).unwrap_or(&media.path);
    let mut hasher = Sha256::new();
    hasher.update(portable_relative_path(relative).as_bytes());
    hasher.update(media.size.to_le_bytes());
    format!("{:x}", hasher.finalize())
}

fn group_fingerprint(root: &std::path::Path, episodes: &[Media]) -> String {
    let mut fingerprints = episodes
        .iter()
        .map(|episode| media_fingerprint(root, episode))
        .collect::<Vec<_>>();
    fingerprints.sort();
    let mut hasher = Sha256::new();
    for fingerprint in fingerprints {
        hasher.update(fingerprint.as_bytes());
        hasher.update([0]);
    }
    format!("{:x}", hasher.finalize())
}

/// The per-item marker record location: `markers.json` inside the item's
/// id-keyed object directory (the same directory that owns the item's stored
/// data), so markers travel with the item and die with it. The fallback is
/// the other storage mode's object directory, read-only: a mode switch or a
/// media folder copied from another host still finds the markers without
/// writing outside the active mode (@rules.harbinger.media_sidecars_portable,
/// @rules.harbinger.config_storage_read_only).
struct MarkerRecordLocations {
    primary: PathBuf,
    fallback: Option<PathBuf>,
}

fn marker_record_locations(state: &AppState, media: &Media) -> Option<MarkerRecordLocations> {
    let (library_key, _library) = media_library(state, media)?;
    let media_key = database_media_key(library_key, &media.id);
    let config_dir = state
        .config_path
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."));
    let config_mode = metadata_records::config_mode(state);
    let (primary_storage, fallback_storage) = if config_mode {
        ("config", "media")
    } else {
        ("media", "config")
    };
    let primary_dir =
        crate::media_store::object_dir(config_dir, primary_storage, &media.path, &media_key);
    let fallback_dir =
        crate::media_store::object_dir(config_dir, fallback_storage, &media.path, &media_key);
    let primary = primary_dir.join("markers.json");
    let fallback = (fallback_dir != primary_dir).then(|| fallback_dir.join("markers.json"));
    Some(MarkerRecordLocations { primary, fallback })
}

/// Legacy path-keyed sidecar location, used only by the one-time migration
/// that moves `skip_markers.json` entries into per-item marker records.
fn legacy_marker_sidecar_target(
    kind: &str,
    root: &std::path::Path,
    media: &Media,
) -> Option<(PathBuf, String)> {
    if !media.path.starts_with(root) {
        return None;
    }
    let group_path = metadata_group_path(&root.to_path_buf(), &media.path, kind);
    let directory = if group_path.is_file() {
        group_path.parent().unwrap_or(group_path.as_path())
    } else {
        group_path.as_path()
    };
    let key = portable_relative_path(media.path.strip_prefix(directory).ok()?);
    (!key.is_empty()).then(|| (directory.join(".hbgr").join("skip_markers.json"), key))
}

#[derive(Hash, Eq, PartialEq)]
struct SeasonFingerprintKey {
    library: usize,
    root: PathBuf,
    show_title: String,
    season: u32,
}

#[derive(Hash, Eq, PartialEq)]
struct SeasonFingerprintRecordKey {
    library: usize,
    root: PathBuf,
    show_directory: PathBuf,
    season: u32,
}

#[derive(Default)]
struct SeasonFingerprintCache {
    records: HashMap<SeasonFingerprintRecordKey, Option<String>>,
    legacy: HashMap<SeasonFingerprintKey, HashMap<String, (String, String)>>,
}

impl SeasonFingerprintCache {
    fn new() -> Self {
        Self::default()
    }
}

fn season_fingerprints(
    state: &AppState,
    library: &ConfigLibrary,
    root: &std::path::Path,
    show_title: &str,
    season: u32,
) -> HashMap<String, (String, String)> {
    let groups = season_episode_candidates_by_number(
        state,
        library,
        &root.to_path_buf(),
        show_title,
        season,
    );
    if groups.len() < 2 {
        return HashMap::new();
    }
    let episodes = groups
        .values()
        .filter_map(|files| files.first().cloned())
        .collect::<Vec<_>>();
    let group_fingerprint = group_fingerprint(root, &episodes);
    groups
        .values()
        .flatten()
        .map(|episode| {
            (
                episode.id.clone(),
                (media_fingerprint(root, episode), group_fingerprint.clone()),
            )
        })
        .collect()
}

fn stable_marker_fingerprints(
    state: &AppState,
    cache: &mut SeasonFingerprintCache,
    library_key: usize,
    library: &ConfigLibrary,
    root: &std::path::Path,
    media: &Media,
) -> Option<(String, String)> {
    if library.kind != "tv" {
        return None;
    }
    let info = tv_episode_info(&root.to_path_buf(), &media.path)?;
    let show_directory = metadata_records::show_directory_for_media(root, &media.path)
        .unwrap_or_else(|| root.to_path_buf());
    let record_key = SeasonFingerprintRecordKey {
        library: library_key,
        root: root.to_path_buf(),
        show_directory: show_directory.clone(),
        season: info.season,
    };
    let record_id = if let Some(cached) = cache.records.get(&record_key) {
        cached.clone()
    } else {
        let id = metadata_records::read_season_fingerprint(
            state,
            library_key,
            root,
            &show_directory,
            info.season,
        )
        .filter(markers::SeasonFingerprint::is_compatible)
        .map(|record| markers::season_fingerprint_id(&record));
        cache.records.insert(record_key, id.clone());
        id
    };
    if let Some(group_id) = record_id {
        return Some((media_fingerprint(root, media), group_id));
    }
    let key = SeasonFingerprintKey {
        library: library_key,
        root: root.to_path_buf(),
        show_title: tv_show_title(&root.to_path_buf(), &media.path),
        season: info.season,
    };
    let fingerprints = if let Some(cached) = cache.legacy.get(&key) {
        cached
    } else {
        let computed = season_fingerprints(state, library, root, &key.show_title, key.season);
        cache.legacy.entry(key).or_insert(computed)
    };
    fingerprints.get(&media.id).cloned()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SidecarStamp {
    Missing,
    Present { modified_ns: i64, len: i64 },
}

fn sidecar_stamp_unchanged(
    current: SidecarStamp,
    stored: SidecarStamp,
    missing_unchanged: bool,
) -> bool {
    match (current, stored) {
        (SidecarStamp::Present { .. }, SidecarStamp::Present { .. }) => current == stored,
        (SidecarStamp::Missing, SidecarStamp::Missing) => missing_unchanged,
        _ => false,
    }
}

fn current_sidecar_stamp(path: &std::path::Path) -> SidecarStamp {
    let Ok(metadata) = std::fs::metadata(path) else {
        return SidecarStamp::Missing;
    };
    let Ok(modified) = metadata.modified() else {
        return SidecarStamp::Missing;
    };
    let modified_ns = modified
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos().min(i64::MAX as u128) as i64)
        .unwrap_or_default();
    SidecarStamp::Present {
        modified_ns,
        len: metadata.len() as i64,
    }
}

fn set_stored_sidecar_stamp(db: &Connection, path: &std::path::Path, stamp: SidecarStamp) {
    let path = path.to_string_lossy();
    let result = match stamp {
        SidecarStamp::Present { modified_ns, len } => db.execute(
            "INSERT INTO marker_sidecar_state (path, modified_ns, len, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(path) DO UPDATE SET
                 modified_ns = excluded.modified_ns,
                 len = excluded.len,
                 updated_at = excluded.updated_at",
            params![path.as_ref(), modified_ns, len, crate::clock::now_seconds()],
        ),
        SidecarStamp::Missing => db.execute(
            "DELETE FROM marker_sidecar_state WHERE path = ?1",
            [path.as_ref()],
        ),
    };
    if result.is_err() {
        warn!(path = %path, "could not record marker sidecar state");
    }
}

fn cached_current_stamp(
    cache: &mut HashMap<PathBuf, SidecarStamp>,
    path: &std::path::Path,
) -> SidecarStamp {
    *cache
        .entry(path.to_path_buf())
        .or_insert_with(|| current_sidecar_stamp(path))
}

/// Reconcile every scanned video item's two progress homes
/// (`@rules.harbinger.media_progress_portable`): a fresh host seeds missing
/// index rows from copied `progress.json` sidecars; an upgrade backfills a
/// missing sidecar from an existing index row. The progress index key is the
/// library-relative path, the same key the player routes use.
pub(crate) fn sync_video_progress_sidecars(
    state: &AppState,
    roots: &[(PathBuf, PathBuf)],
    media: &[Media],
) {
    for item in media {
        let Some(relative) = roots.iter().find_map(|(configured, canonical)| {
            item.path
                .strip_prefix(configured)
                .or_else(|_| item.path.strip_prefix(canonical))
                .ok()
        }) else {
            continue;
        };
        let media_key = relative.to_string_lossy().into_owned();
        let dir = crate::harbinger::api::video_progress_dir(state, &item.path, &media_key);
        crate::progress::sync_item(state, &dir, &media_key);
    }
}

pub(crate) fn sync_marker_sidecars(state: &AppState, items: &[Media]) {
    // Load the stored stamps in one query and drop the database lock before
    // touching the filesystem. Holding the lock across per-item record stats
    // blocks every request that needs the connection (including admin session
    // checks) for as long as the media storage takes to answer.
    let stored_stamps = match state.db.lock() {
        Ok(db) => db
            .prepare("SELECT path, modified_ns, len FROM marker_sidecar_state")
            .and_then(|mut statement| {
                statement
                    .query_map([], |row| {
                        Ok((
                            PathBuf::from(row.get::<_, String>(0)?),
                            row.get::<_, i64>(1)?,
                            row.get::<_, i64>(2)?,
                        ))
                    })
                    .map(|rows| {
                        rows.filter_map(Result::ok)
                            .map(|(path, modified_ns, len)| {
                                (path, SidecarStamp::Present { modified_ns, len })
                            })
                            .collect::<HashMap<_, _>>()
                    })
            })
            .unwrap_or_default(),
        Err(_) => return,
    };
    let mut current_stamps = HashMap::<PathBuf, SidecarStamp>::new();
    let mut prepared = Vec::new();

    for media in items {
        let Some((library_key, library)) = media_library(state, media) else {
            continue;
        };
        let Some(root) = library
            .folders
            .iter()
            .find(|folder| media.path.starts_with(folder))
        else {
            continue;
        };
        let Some(locations) = marker_record_locations(state, media) else {
            continue;
        };
        let path = locations.primary.clone();
        let primary_changed = !sidecar_stamp_unchanged(
            cached_current_stamp(&mut current_stamps, &path),
            stored_stamps
                .get(&path)
                .copied()
                .unwrap_or(SidecarStamp::Missing),
            false,
        );
        let fallback_changed = locations.fallback.as_ref().is_some_and(|fallback| {
            !sidecar_stamp_unchanged(
                cached_current_stamp(&mut current_stamps, fallback),
                stored_stamps
                    .get(fallback)
                    .copied()
                    .unwrap_or(SidecarStamp::Missing),
                true,
            )
        });
        if !primary_changed && !fallback_changed {
            continue;
        }
        let root_path = root.clone();
        prepared.push((media, library_key, library, root_path, locations));
    }

    // @rules.harbinger.interactive_priority: the record reads are filesystem
    // work and the fingerprint pass is CPU work over the in-memory snapshot;
    // both run before the lock is taken, so a library-wide sync can never
    // hold the shared connection across them while requests that need it
    // (session checks, settings saves, page loads) wait. Only the pure
    // database decisions below hold the lock.
    let mut season_fingerprints = SeasonFingerprintCache::new();
    let mut prepared_records = Vec::with_capacity(prepared.len());
    let mut prepared_fingerprints = Vec::with_capacity(prepared.len());
    for (media, library_key, library, root, locations) in &prepared {
        prepared_records.push(
            markers::read_marker_record(&locations.primary).or_else(|| {
                locations
                    .fallback
                    .as_ref()
                    .and_then(|fallback| markers::read_marker_record(fallback))
            }),
        );
        prepared_fingerprints.push(stable_marker_fingerprints(
            state,
            &mut season_fingerprints,
            *library_key,
            library,
            root,
            media,
        ));
    }

    let Ok(db) = state.db.lock() else {
        return;
    };
    let mut dirty = HashMap::<PathBuf, markers::MarkerRecord>::new();
    let mut imported_count = 0usize;
    let mut exported_count = 0usize;

    for (index, (media, _, _, _, locations)) in prepared.iter().enumerate() {
        let record = prepared_records[index].take();
        match record {
            Some(record) => {
                debug!(
                    path = %locations.primary.display(),
                    markers = record.markers.len(),
                    "importing skip markers from marker record"
                );
                if let Err(error) =
                    markers::replace_markers_from_sidecar(&db, &media.id, &record.markers)
                {
                    warn!(
                        path = %locations.primary.display(),
                        %error,
                        "could not import markers from marker record"
                    );
                    continue;
                }
                imported_count += 1;
                let stable = prepared_fingerprints[index].take();
                let mut updated = record;
                let mut changed = false;
                if let Some((media_fingerprint, group_fingerprint)) = &stable {
                    for kind in [markers::MarkerKind::Intro, markers::MarkerKind::Credits] {
                        let detected = updated.fingerprints.contains_key(kind.as_str())
                            || markers::marker_fingerprints(&db, &media.id, kind)
                                .ok()
                                .flatten()
                                .is_some();
                        if !detected {
                            continue;
                        }
                        let fingerprint = markers::MarkerFingerprint {
                            media: media_fingerprint.clone(),
                            group: group_fingerprint.clone(),
                        };
                        if updated.fingerprints.get(kind.as_str()) != Some(&fingerprint) {
                            updated
                                .fingerprints
                                .insert(kind.as_str().to_owned(), fingerprint);
                            changed = true;
                        }
                        if let Err(error) = markers::update_detected_marker_fingerprints(
                            &db,
                            &media.id,
                            kind,
                            media_fingerprint,
                            group_fingerprint,
                        ) {
                            warn!(
                                path = %locations.primary.display(),
                                %error,
                                "could not update detected marker fingerprints"
                            );
                        }
                    }
                }
                if changed {
                    dirty.insert(locations.primary.clone(), updated);
                }
            }
            None => {
                let Ok(database_markers) = markers::database_markers_for_sidecar(&db, &media.id)
                else {
                    continue;
                };
                if database_markers.is_empty() {
                    continue;
                }
                debug!(
                    path = %locations.primary.display(),
                    markers = database_markers.len(),
                    "exporting database skip markers to marker record"
                );
                exported_count += 1;
                let stable = prepared_fingerprints[index].take();
                let mut fingerprints =
                    markers::marker_fingerprint_map(&db, &media.id).unwrap_or_default();
                if let Some((media_fingerprint, group_fingerprint)) = &stable {
                    for kind in [markers::MarkerKind::Intro, markers::MarkerKind::Credits] {
                        if markers::marker_fingerprints(&db, &media.id, kind)
                            .ok()
                            .flatten()
                            .is_none()
                        {
                            continue;
                        }
                        fingerprints.insert(
                            kind.as_str().to_owned(),
                            markers::MarkerFingerprint {
                                media: media_fingerprint.clone(),
                                group: group_fingerprint.clone(),
                            },
                        );
                        if let Err(error) = markers::update_detected_marker_fingerprints(
                            &db,
                            &media.id,
                            kind,
                            media_fingerprint,
                            group_fingerprint,
                        ) {
                            warn!(
                                path = %locations.primary.display(),
                                %error,
                                "could not update detected marker fingerprints"
                            );
                        }
                    }
                }
                dirty.insert(
                    locations.primary.clone(),
                    markers::MarkerRecord {
                        version: markers::MARKER_RECORD_VERSION,
                        markers: database_markers,
                        fingerprints,
                    },
                );
            }
        }
    }

    drop(db);

    let mut failed_writes = HashSet::new();
    for (path, record) in &dirty {
        if let Err(error) = markers::write_marker_record(path, record) {
            warn!(
                path = %path.display(),
                %error,
                "could not save marker record"
            );
            failed_writes.insert(path.clone());
        }
    }
    let mut updated_stamps = Vec::new();
    for (path, stamp) in current_stamps {
        if failed_writes.contains(&path) {
            continue;
        }
        let stamp = if dirty.contains_key(&path) {
            current_sidecar_stamp(&path)
        } else {
            stamp
        };
        if stored_stamps
            .get(&path)
            .copied()
            .unwrap_or(SidecarStamp::Missing)
            == stamp
        {
            continue;
        }
        updated_stamps.push((path, stamp));
    }
    if !updated_stamps.is_empty() {
        let Ok(db) = state.db.lock() else {
            return;
        };
        for (path, stamp) in updated_stamps {
            set_stored_sidecar_stamp(&db, &path, stamp);
        }
    }
    info!(
        items = items.len(),
        changed_items = prepared.len(),
        imported = imported_count,
        exported = exported_count,
        records = dirty.len(),
        "skip marker record sync completed"
    );
}

/// Legacy global config-mode sidecar path. The path-keyed `skip_markers.json`
/// layout is gone; this location is only read by the one-time migration.
fn legacy_config_marker_sidecar_path(state: &AppState) -> PathBuf {
    state
        .config_path
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."))
        .join("data")
        .join("skip_markers.json")
}

/// One-time migration: move entries from the legacy path-keyed
/// `skip_markers.json` files into per-item `markers.json` records inside the
/// items' id-keyed object directories, then remove the legacy files. Config
/// mode had one global file (flag `"config"`); media mode had one file per
/// directory (flag per library, since a scan only sees its own items).
/// Entries that match no current media item belong to deleted media and are
/// dropped with the legacy file.
pub(crate) fn migrate_legacy_marker_sidecars(
    state: &AppState,
    library_key: usize,
    items: &[Media],
) {
    let config_mode = metadata_records::config_mode(state);
    let flag_key = if config_mode {
        "config".to_owned()
    } else {
        format!("library:{library_key}")
    };
    {
        let Ok(db) = state.db.lock() else {
            return;
        };
        let done = db
            .query_row(
                "SELECT 1 FROM marker_migration WHERE key = ?1",
                [&flag_key],
                |_| Ok(true),
            )
            .unwrap_or(false);
        if done {
            return;
        }
    }
    let mut moved = 0usize;
    let mut flag_done = true;
    if config_mode {
        let legacy_path = legacy_config_marker_sidecar_path(state);
        if legacy_path.exists() {
            if let Some(sidecar) = markers::read_marker_sidecar(&legacy_path) {
                let snapshot = media_snapshot(state);
                for (key, entry) in &sidecar.items {
                    let Some((library_key, relative)) = key.split_once('/') else {
                        continue;
                    };
                    let Ok(library_key) = library_key.parse::<usize>() else {
                        continue;
                    };
                    let Some(media) = legacy_key_media(state, &snapshot, library_key, relative, items)
                    else {
                        continue;
                    };
                    if drop_legacy_marker_entry(state, media, entry) {
                        moved += 1;
                    }
                }
            }
            // The global file is only removed once every library has been
            // scanned at least once, so entries of not-yet-scanned libraries
            // survive into a later migration pass.
            let all_scanned = state.db.lock().is_ok_and(|db| {
                db.query_row(
                    "SELECT COUNT(*) = 0 FROM library_groups WHERE scanned_at = 0",
                    [],
                    |row| row.get::<_, bool>(0),
                )
                .unwrap_or(false)
            });
            if all_scanned {
                let _ = std::fs::remove_file(&legacy_path);
            }
        }
        flag_done = !legacy_path.exists();
    } else {
        moved = migrate_legacy_media_sidecars(state, library_key, items, &mut flag_done);
    }
    if !flag_done {
        return;
    }
    if moved > 0 {
        info!(moved, "migrated legacy skip marker sidecars into per-item marker records");
    }
    if let Ok(db) = state.db.lock() {
        let _ = db.execute(
            "INSERT OR IGNORE INTO marker_migration (key, completed_at) VALUES (?1, ?2)",
            params![flag_key, crate::clock::now_seconds()],
        );
    }
}

/// The current media item a legacy path-keyed sidecar entry refers to, found
/// through the media index plus the items of the scan being migrated.
fn legacy_key_media<'a>(
    state: &AppState,
    snapshot: &'a Arc<Vec<Media>>,
    library_key: usize,
    relative: &str,
    scanned: &'a [Media],
) -> Option<&'a Media> {
    snapshot
        .iter()
        .chain(scanned.iter())
        .find(|media| {
            media_library(state, media).is_some_and(|(section, library)| {
                section == library_key
                    && library.folders.iter().any(|root| {
                        media.path.starts_with(root)
                            && portable_relative_path(
                                media.path.strip_prefix(root).unwrap_or(&media.path),
                            ) == relative
                    })
            })
        })
}

/// Move one legacy sidecar entry into the item's marker record. Returns
/// `true` when the entry is handled (written, empty, or superseded by an
/// existing record) and may be dropped from the legacy file.
fn drop_legacy_marker_entry(state: &AppState, media: &Media, entry: &markers::MarkerSidecarEntry) -> bool {
    let Some(locations) = marker_record_locations(state, media) else {
        return false;
    };
    if entry.markers.is_empty() && entry.fingerprints.is_empty() {
        return true;
    }
    if locations.primary.exists() {
        // A current record already owns these markers.
        return true;
    }
    let record = markers::MarkerRecord {
        version: markers::MARKER_RECORD_VERSION,
        markers: entry.markers.clone(),
        fingerprints: entry.fingerprints.clone(),
    };
    markers::write_marker_record(&locations.primary, &record).is_ok()
}

fn migrate_legacy_media_sidecars(
    state: &AppState,
    library_key: usize,
    items: &[Media],
    flag_done: &mut bool,
) -> usize {
    let mut legacy_files: HashMap<PathBuf, markers::MarkerSidecar> = HashMap::new();
    let mut handled: HashMap<PathBuf, Vec<String>> = HashMap::new();
    let mut moved = 0usize;
    for media in items {
        let Some((section, library)) = media_library(state, media) else {
            continue;
        };
        if section != library_key {
            continue;
        }
        let Some(root) = library
            .folders
            .iter()
            .find(|folder| media.path.starts_with(folder))
        else {
            continue;
        };
        let Some((path, key)) = legacy_marker_sidecar_target(&library.kind, root, media) else {
            continue;
        };
        let sidecar = legacy_files
            .entry(path.clone())
            .or_insert_with(|| markers::read_marker_sidecar(&path).unwrap_or_default());
        let Some(entry) = sidecar.items.get(&key).cloned() else {
            continue;
        };
        if drop_legacy_marker_entry(state, media, &entry) {
            moved += 1;
            handled.entry(path.clone()).or_default().push(key);
        } else {
            // The record could not be written; keep the legacy entry and
            // retry on a later scan instead of flagging this library done.
            *flag_done = false;
        }
    }
    for (path, keys) in &handled {
        let Some(mut sidecar) = legacy_files.get(path).cloned() else {
            continue;
        };
        for key in keys {
            sidecar.items.remove(key);
        }
        if sidecar.items.is_empty() {
            if std::fs::remove_file(path).is_err() {
                *flag_done = false;
            }
        } else if markers::write_marker_sidecar_snapshot(path, &sidecar).is_err() {
            *flag_done = false;
        }
    }
    moved
}

#[derive(Default)]
struct MarkerRecordBatch {
    records: HashMap<PathBuf, markers::MarkerRecord>,
    dirty: HashSet<PathBuf>,
}

impl MarkerRecordBatch {
    fn stage(
        &mut self,
        state: &AppState,
        media: &Media,
        database_markers: &[markers::PortableMarker],
        fingerprint: Option<(markers::MarkerKind, &str, &str)>,
    ) -> Result<(), String> {
        let locations = marker_record_locations(state, media)
            .ok_or_else(|| "marker record location was not found".to_owned())?;
        let record = self
            .records
            .entry(locations.primary.clone())
            .or_insert_with(|| {
                markers::read_marker_record(&locations.primary).unwrap_or_default()
            });
        record.markers = database_markers.to_vec();
        if let Some((kind, media_fingerprint, group_fingerprint)) = fingerprint {
            record.fingerprints.insert(
                kind.as_str().to_owned(),
                markers::MarkerFingerprint {
                    media: media_fingerprint.to_owned(),
                    group: group_fingerprint.to_owned(),
                },
            );
        }
        self.dirty.insert(locations.primary);
        Ok(())
    }

    fn flush(&self) -> Result<(), String> {
        for path in &self.dirty {
            let Some(record) = self.records.get(path) else {
                continue;
            };
            markers::write_marker_record(path, record)
                .map_err(|error| format!("could not write marker record: {error}"))?;
        }
        Ok(())
    }
}

pub(crate) fn export_marker_record(
    state: &AppState,
    media: &Media,
    db: &Connection,
    fingerprint: Option<(markers::MarkerKind, &str, &str)>,
) -> Result<(), String> {
    let locations = marker_record_locations(state, media)
        .ok_or_else(|| "marker record location was not found".to_owned())?;
    let database_markers = markers::database_markers_for_sidecar(db, &media.id)
        .map_err(|error| format!("could not read markers from database: {error}"))?;
    let mut record =
        markers::read_marker_record(&locations.primary).unwrap_or_default();
    record.markers = database_markers;
    if let Some((kind, media_fingerprint, group_fingerprint)) = fingerprint {
        record.fingerprints.insert(
            kind.as_str().to_owned(),
            markers::MarkerFingerprint {
                media: media_fingerprint.to_owned(),
                group: group_fingerprint.to_owned(),
            },
        );
    }
    markers::write_marker_record(&locations.primary, &record)
        .map_err(|error| format!("could not write marker record: {error}"))
}

fn season_episode_candidates_by_number(
    state: &AppState,
    library: &ConfigLibrary,
    root: &PathBuf,
    show_title: &str,
    season: u32,
) -> BTreeMap<u32, Vec<Media>> {
    let mut episodes = BTreeMap::<u32, Vec<Media>>::new();
    for candidate in media_snapshot(state).iter() {
        let Some(candidate_root) = library
            .folders
            .iter()
            .find(|folder| candidate.path.starts_with(folder))
        else {
            continue;
        };
        if candidate_root != root || !media_in_library(candidate, library) {
            continue;
        }
        let Some(info) = tv_episode_info(candidate_root, &candidate.path) else {
            continue;
        };
        if info.season != season || tv_show_title(candidate_root, &candidate.path) != show_title {
            continue;
        }
        let in_season_directory = media_has_season_directory(candidate_root, &candidate.path);
        let files = episodes.entry(info.episode).or_default();
        let preferred_in_season_directory = files
            .first()
            .is_some_and(|existing| media_has_season_directory(candidate_root, &existing.path));
        if in_season_directory && !preferred_in_season_directory {
            files.insert(0, (*candidate).clone());
        } else {
            files.push((*candidate).clone());
        }
    }
    episodes
}

fn media_tmdb_id(state: &AppState, media: &Media) -> Option<i64> {
    let (section, library) = media_library(state, media)?;
    let root = library
        .folders
        .iter()
        .find(|folder| media.path.starts_with(folder))?;
    if library.kind == "tv" {
        // TV's TMDB identity lives in the show record; the old per-group
        // metadata sidecar is no longer written for shows.
        let show_directory = metadata_records::show_directory_for_media(root, &media.path)?;
        return metadata_records::read_show_record(state, section, root, &show_directory)
            .and_then(|record| record.tmdb_id)
            .filter(|id| *id > 0);
    }
    let media_key = database_media_key(section, &media.id);
    let group_path = metadata_group_path(root, &media.path, &library.kind);
    read_metadata_sidecar(state, &media_key, &group_path)?
        .get("id")
        .and_then(serde_json::Value::as_i64)
        .filter(|id| *id > 0)
}

fn markers_present(state: &AppState, media: &Media, kind: markers::MarkerKind) -> bool {
    if let Ok(db) = state.db.lock() {
        if markers::markers_for_media(&db, &media.id)
            .is_ok_and(|markers| markers.iter().any(|marker| marker.kind == kind))
        {
            return true;
        }
    }
    let Some(locations) = marker_record_locations(state, media) else {
        return false;
    };
    std::iter::once(locations.primary)
        .chain(locations.fallback)
        .any(|path| markers::marker_record_has_kind(&path, kind))
}

fn lookup_state_current(
    state: &AppState,
    media: &Media,
    kind: markers::MarkerKind,
    media_fingerprint: &str,
    group_fingerprint: &str,
) -> bool {
    let Ok(db) = state.db.lock() else {
        return false;
    };
    markers::marker_lookup_is_current(&db, &media.id, kind, media_fingerprint, group_fingerprint)
        .unwrap_or(false)
}

fn introdb_lookup_needed(
    state: &AppState,
    files: &[Media],
    fingerprints: &[String],
    group_fingerprint: &str,
    kind: markers::MarkerKind,
    force: bool,
) -> bool {
    if force {
        return true;
    }
    !files.iter().zip(fingerprints).all(|(file, fingerprint)| {
        // Existing markers, whatever their source, are authoritative for the
        // fallback: if the episode or movie already has this marker type there
        // is nothing to fetch. The local lookup state additionally remembers
        // negative results so a scan does not repeat a request that had no
        // data. Requiring only the lookup state would also repeat requests
        // solely because a fresh host has an empty SQLite database.
        markers_present(state, file, kind)
            || lookup_state_current(state, file, kind, fingerprint, group_fingerprint)
    })
}

fn movie_introdb_lookup_needed(
    state: &AppState,
    media: &Media,
    root: &std::path::Path,
    force: bool,
) -> bool {
    let fingerprint = media_fingerprint(root, media);
    let fingerprints = std::slice::from_ref(&fingerprint);
    let group = group_fingerprint(root, std::slice::from_ref(media));
    let stale = [markers::MarkerKind::Intro, markers::MarkerKind::Credits]
        .into_iter()
        .any(|kind| {
            introdb_lookup_needed(
                state,
                std::slice::from_ref(media),
                fingerprints,
                &group,
                kind,
                force,
            )
        });
    // Unmatched media has no TMDB identity to query. Skipping it here keeps it
    // from consuming the per-pass lookup budget.
    stale && media_tmdb_id(state, media).is_some()
}

fn episode_introdb_lookup_needed(
    state: &AppState,
    root: &std::path::Path,
    files: &[Media],
    force: bool,
) -> bool {
    let Some(representative) = files.first() else {
        return false;
    };
    let fingerprints = files
        .iter()
        .map(|file| media_fingerprint(root, file))
        .collect::<Vec<_>>();
    let group = group_fingerprint(root, std::slice::from_ref(representative));
    let stale = [markers::MarkerKind::Intro, markers::MarkerKind::Credits]
        .into_iter()
        .any(|kind| introdb_lookup_needed(state, files, &fingerprints, &group, kind, force));
    stale && media_tmdb_id(state, representative).is_some()
}

async fn store_introdb_segments(
    state: &AppState,
    files: &[Media],
    fingerprints: &[String],
    group_fingerprint: &str,
    segments: introdb::Segments,
    kinds: &[markers::MarkerKind],
    duration_ms: i64,
) -> Result<usize, String> {
    let db = state
        .db
        .lock()
        .map_err(|_| "marker database is unavailable".to_owned())?;
    let mut updated = 0usize;
    let mut records = MarkerRecordBatch::default();
    let mut exports = Vec::<(
        markers::MarkerKind,
        Media,
        Vec<markers::PortableMarker>,
        String,
    )>::new();
    for &kind in kinds {
        let range = match kind {
            markers::MarkerKind::Intro => segments.intro,
            markers::MarkerKind::Credits => segments.credits,
        };
        for (file, fingerprint) in files.iter().zip(fingerprints) {
            if let Some(range) = range {
                let detected = markers::DetectedRange {
                    start_ms: range.start_ms,
                    end_ms: range.end_ms,
                };
                markers::replace_introdb_markers(
                    &db,
                    &file.id,
                    kind,
                    Some(&detected),
                    fingerprint,
                    group_fingerprint,
                    duration_ms,
                )
                .map_err(|error| format!("could not persist detected marker: {error}"))?;
                updated += 1;
                let database_markers = markers::database_markers_for_sidecar(&db, &file.id)
                    .map_err(|error| format!("could not read markers from database: {error}"))?;
                exports.push((kind, (*file).clone(), database_markers, fingerprint.clone()));
            }
            // Record the lookup even when TheIntroDB had nothing, so the next
            // scan does not repeat the request for the same file and group.
            markers::record_marker_lookup(
                &db,
                &file.id,
                kind,
                fingerprint,
                group_fingerprint,
                range.is_some(),
            )
            .map_err(|error| format!("could not record marker lookup: {error}"))?;
        }
    }
    drop(db);
    for (kind, file, database_markers, fingerprint) in &exports {
        records.stage(
            state,
            file,
            database_markers,
            Some((*kind, fingerprint, group_fingerprint)),
        )?;
    }
    records.flush()?;
    Ok(updated)
}

fn store_missing_introdb_lookup(
    state: &AppState,
    files: &[Media],
    fingerprints: &[String],
    group_fingerprint: &str,
    kinds: &[markers::MarkerKind],
) -> Result<(), String> {
    let db = state
        .db
        .lock()
        .map_err(|_| "marker database is unavailable".to_owned())?;
    for &kind in kinds {
        for (file, fingerprint) in files.iter().zip(fingerprints) {
            markers::record_marker_lookup(
                &db,
                &file.id,
                kind,
                fingerprint,
                group_fingerprint,
                false,
            )
            .map_err(|error| format!("could not record marker lookup: {error}"))?;
        }
    }
    Ok(())
}

async fn media_duration_from_cache(state: &AppState, media: &Media) -> Option<i64> {
    ensure_media_info(state, media)
        .await
        .as_ref()
        .and_then(technical_duration_ms)
}

/// Single-episode seasons cannot be correlated with another episode, so use
/// the public TheIntroDB timestamps instead. Both intro and credits come from
/// one request.
async fn detect_introdb_markers_for_episode(
    state: &AppState,
    root: &std::path::Path,
    files: &[Media],
    season: u32,
    episode: u32,
    kinds: &[markers::MarkerKind],
    force: bool,
) -> Result<(usize, bool), String> {
    let Some(representative) = files.first() else {
        return Ok((0, false));
    };
    let fingerprints = files
        .iter()
        .map(|file| media_fingerprint(root, file))
        .collect::<Vec<_>>();
    let group_fingerprint = group_fingerprint(root, std::slice::from_ref(representative));
    let needed = kinds
        .iter()
        .copied()
        .filter(|kind| {
            introdb_lookup_needed(
                state,
                files,
                &fingerprints,
                &group_fingerprint,
                *kind,
                force,
            )
        })
        .collect::<Vec<_>>();
    if needed.is_empty() {
        return Ok((0, false));
    }
    let Some(tmdb_id) = media_tmdb_id(state, representative) else {
        debug!(tag = "mark",
            path = %representative.path.display(),
            "TheIntroDB fallback skipped because the episode has no TMDB show match"
        );
        return Ok((0, false));
    };
    let duration = media_duration_from_cache(state, representative).await;
    let started = Instant::now();
    match introdb::lookup(tmdb_id, Some((season, episode)), duration).await {
        Ok(segments) => {
            let updated = store_introdb_segments(
                state,
                files,
                &fingerprints,
                &group_fingerprint,
                segments,
                &needed,
                duration.unwrap_or(i64::MAX),
            )
            .await?;
            info!(tag = "mark",
                show_episode = ?(season, episode),
                tmdb_id,
                force,
                rows_updated = updated,
                intro = segments.intro.is_some(),
                credits = segments.credits.is_some(),
                elapsed_ms = started.elapsed().as_millis(),
                "TheIntroDB single-episode marker lookup finished"
            );
            Ok((updated, true))
        }
        Err(introdb::LookupError::Missing) => {
            store_missing_introdb_lookup(state, files, &fingerprints, &group_fingerprint, &needed)?;
            debug!(tag = "mark",
                show_episode = ?(season, episode),
                tmdb_id,
                elapsed_ms = started.elapsed().as_millis(),
                "TheIntroDB has no timestamps for this episode"
            );
            Ok((0, true))
        }
        Err(error) => Err(error.to_string()),
    }
}

pub(crate) async fn detect_markers_for_movie(
    state: AppState,
    media: Media,
    kind: markers::MarkerKind,
    force: bool,
) -> Result<usize, String> {
    detect_markers_for_movie_kinds(state, media, &[kind], force).await
}

async fn detect_markers_for_movie_kinds(
    state: AppState,
    media: Media,
    kinds: &[markers::MarkerKind],
    force: bool,
) -> Result<usize, String> {
    let kind = kinds.first().copied().unwrap_or(markers::MarkerKind::Intro);
    let (_, library) = media_library(&state, &media)
        .ok_or_else(|| "media item is not in a configured library".to_owned())?;
    if library.kind != "movie" {
        return Err("movie marker detection requires a movie library".to_owned());
    }
    let root = library
        .folders
        .iter()
        .find(|folder| media.path.starts_with(folder))
        .cloned()
        .ok_or_else(|| "movie library folder was not found".to_owned())?;
    let Some(tmdb_id) = media_tmdb_id(&state, &media) else {
        debug!(tag = "mark",
            path = %media.path.display(),
            "TheIntroDB fallback skipped because the movie has no TMDB match"
        );
        return Ok(0);
    };
    let fingerprint = media_fingerprint(&root, &media);
    let group_fingerprint = group_fingerprint(&root, std::slice::from_ref(&media));
    let files = std::slice::from_ref(&media);
    let fingerprints = [fingerprint];
    let needed = kinds
        .iter()
        .copied()
        .filter(|kind| {
            introdb_lookup_needed(
                &state,
                files,
                &fingerprints,
                &group_fingerprint,
                *kind,
                force,
            )
        })
        .collect::<Vec<_>>();
    if needed.is_empty() {
        return Ok(0);
    }
    let duration = media_duration_from_cache(&state, &media).await;
    let started = Instant::now();
    match introdb::lookup(tmdb_id, None, duration).await {
        Ok(segments) => {
            let updated = store_introdb_segments(
                &state,
                files,
                &fingerprints,
                &group_fingerprint,
                segments,
                &needed,
                duration.unwrap_or(i64::MAX),
            )
            .await?;
            info!(tag = "mark",
                title = %media.title,
                marker_type = kind.as_str(),
                tmdb_id,
                force,
                rows_updated = updated,
                intro = segments.intro.is_some(),
                credits = segments.credits.is_some(),
                elapsed_ms = started.elapsed().as_millis(),
                "TheIntroDB movie marker lookup finished"
            );
            Ok(updated)
        }
        Err(introdb::LookupError::Missing) => {
            store_missing_introdb_lookup(
                &state,
                files,
                &fingerprints,
                &group_fingerprint,
                &needed,
            )?;
            debug!(tag = "mark",
                title = %media.title,
                tmdb_id,
                elapsed_ms = started.elapsed().as_millis(),
                "TheIntroDB has no timestamps for this movie"
            );
            Ok(0)
        }
        Err(error) => Err(error.to_string()),
    }
}

pub(crate) async fn detect_markers_for_media(
    state: AppState,
    media: Media,
    kind: markers::MarkerKind,
    force: bool,
    threshold: f64,
) -> Result<usize, String> {
    let library_kind = media_library(&state, &media)
        .map(|(_, library)| library.kind)
        .ok_or_else(|| "media item is not in a configured library".to_owned())?;
    if library_kind == "movie" {
        detect_markers_for_movie(state, media, kind, force).await
    } else {
        detect_markers_for_episode(state, media, kind, force, threshold).await
    }
}

pub(crate) async fn detect_markers_for_episode(
    state: AppState,
    media: Media,
    kind: markers::MarkerKind,
    force: bool,
    threshold: f64,
) -> Result<usize, String> {
    detect_markers_for_episode_with_budget(state, media, kind, force, threshold, None).await
}

async fn detect_markers_for_episode_with_budget(
    state: AppState,
    media: Media,
    kind: markers::MarkerKind,
    force: bool,
    threshold: f64,
    introdb_budget: Option<&mut usize>,
) -> Result<usize, String> {
    detect_markers_for_episode_kinds(state, media, &[kind], force, threshold, introdb_budget).await
}

struct SeasonDetection<'a> {
    state: &'a AppState,
    section: usize,
    root: PathBuf,
    show_directory: PathBuf,
    show_title: String,
    season: u32,
    episode_groups: BTreeMap<u32, Vec<Media>>,
    record: Option<markers::SeasonFingerprint>,
    windows: HashMap<u32, Option<markers::WindowFingerprint>>,
    kinds: &'a [markers::MarkerKind],
    force: bool,
    max_distance: f64,
    kind: markers::MarkerKind,
    introdb_budget: Option<&'a mut usize>,
}

impl SeasonDetection<'_> {
    fn episode_label(&self, episode: u32) -> String {
        format!("S{:02}E{:02}", self.season, episode)
    }

    fn ensure_record(&mut self) {
        if self.record.is_none() {
            self.record = Some(markers::SeasonFingerprint::new());
        }
    }

    fn save_record(&mut self) -> Result<Option<String>, String> {
        let Some(record) = self.record.as_mut() else {
            return Ok(None);
        };
        if !record.has_slots() {
            return Ok(None);
        }
        let config = markers::fingerprint_config();
        record.version = markers::SEASON_FINGERPRINT_VERSION;
        record.config_id = config.id();
        record.sample_rate = config.sample_rate();
        record.item_ms = f64::from(config.item_duration_in_seconds()) * 1000.0;
        record.updated_at = crate::clock::now_seconds();
        let id = markers::season_fingerprint_id(record);
        let title = self.show_title.clone();
        metadata_records::write_season_fingerprint(
            self.state,
            self.section,
            &self.root,
            &self.show_directory,
            &title,
            self.season,
            record,
        )
        .map_err(|error| format!("could not write season fingerprint: {error}"))?;
        Ok(Some(id))
    }

    async fn window_for(&mut self, episode: u32) -> Option<markers::WindowFingerprint> {
        if let Some(cached) = self.windows.get(&episode) {
            return cached.clone();
        }
        let files = self.episode_groups.get(&episode).cloned().unwrap_or_default();
        let mut window = None;
        for file in files {
            let duration = media_duration_from_cache(self.state, &file).await;
            if self.kind == markers::MarkerKind::Credits && duration.is_none() {
                warn!(
                    tag = "mark",
                    path = %file.path.display(),
                    "skipping credits fingerprint: duration is unknown"
                );
                continue;
            }
            match markers::fingerprint_audio_window(&file.path, self.kind, duration).await {
                Ok(result) => {
                    window = Some(result);
                    break;
                }
                Err(error) => warn!(
                    tag = "mark",
                    path = %file.path.display(),
                    %error,
                    "skipping episode in marker detection"
                ),
            }
        }
        self.windows.insert(episode, window.clone());
        window
    }

    fn templates(&self, kind: markers::MarkerKind) -> Vec<(u32, markers::FingerprintSlot)> {
        metadata_records::season_fingerprints(self.state, self.section, &self.root, &self.show_directory)
            .into_iter()
            .filter(|(season, _)| *season != self.season)
            .filter_map(|(season, record)| {
                let slot = record.slot(kind)?;
                (slot.state == markers::SlotState::Built && slot.frames.is_some())
                    .then(|| (season, slot.clone()))
            })
            .collect()
    }

    fn best_template_match(
        &self,
        templates: &[(u32, markers::FingerprintSlot)],
        window: &markers::WindowFingerprint,
    ) -> Option<(u32, markers::FingerprintSlot)> {
        let mut best: Option<(u32, markers::FingerprintSlot, f64)> = None;
        for (season, slot) in templates {
            let Some(matched) =
                markers::match_slot_against_window(slot, window, markers::TEMPLATE_DISTANCE)
            else {
                continue;
            };
            let better = match &best {
                None => true,
                Some((best_season, _, best_score)) => {
                    if matched.score != *best_score {
                        matched.score < *best_score
                    } else {
                        let earlier = *season < self.season && *best_season >= self.season;
                        let both_earlier = *season < self.season && *best_season < self.season;
                        let both_later = *season > self.season && *best_season > self.season;
                        earlier
                            || (both_earlier
                                && season.abs_diff(self.season)
                                    < best_season.abs_diff(self.season))
                            || (both_later
                                && season.abs_diff(self.season)
                                    < best_season.abs_diff(self.season))
                    }
                }
            };
            if better {
                best = Some((*season, slot.clone(), matched.score));
            }
        }
        best.map(|(season, slot, _)| (season, slot))
    }

    fn marker_fingerprint_current(
        &self,
        file: &Media,
        kind: markers::MarkerKind,
        group_id: &str,
    ) -> bool {
        let expected_media = media_fingerprint(&self.root, file);
        let locations = marker_record_locations(self.state, file);
        let from_record = locations.as_ref().and_then(|locations| {
            std::iter::once(locations.primary.clone())
                .chain(locations.fallback.clone())
                .find_map(|path| markers::marker_fingerprint_from_record(&path, kind))
        });
        let from_database = self
            .state
            .db
            .lock()
            .ok()
            .and_then(|db| markers::marker_fingerprints(&db, &file.id, kind).ok().flatten());
        [from_record, from_database]
            .into_iter()
            .flatten()
            .any(|(media, group)| media == expected_media && group == group_id)
    }

    async fn introdb_fallback_for_episode(
        &mut self,
        files: &[Media],
        episode: u32,
        kinds: &[markers::MarkerKind],
    ) -> Result<(usize, bool), String> {
        detect_introdb_markers_for_episode(
            self.state,
            &self.root,
            files,
            self.season,
            episode,
            kinds,
            self.force,
        )
        .await
    }

    /// Attempt to inherit this season's slice from another season's built
    /// slice. Pure verdict pass: persists inheritance, pending counters, or
    /// refutation and never calls TheIntroDB. `detect_kind` runs the
    /// per-episode fallback afterwards whenever the slot is still not built,
    /// so a failed lookup is retried on the next scan without special-casing
    /// failed episodes here.
    async fn attempt_template_pass(&mut self, kind: markers::MarkerKind) -> Result<(), String> {
        let templates = self.templates(kind);
        if templates.is_empty() {
            self.try_build(kind).await?;
            return Ok(());
        }
        let episode_numbers: Vec<u32> = self.episode_groups.keys().copied().collect();
        for episode in episode_numbers {
            let label = self.episode_label(episode);
            let (failures, failed_episodes) = match self.record.as_ref().and_then(|r| r.slot(kind)) {
                Some(slot) => match slot.state {
                    markers::SlotState::Built | markers::SlotState::Refuted => return Ok(()),
                    markers::SlotState::Pending => (slot.failures, slot.failed_episodes.clone()),
                },
                None => (0, Vec::new()),
            };
            if failed_episodes.contains(&label) && !self.force {
                continue;
            }
            let Some(window) = self.window_for(episode).await else {
                continue;
            };
            if let Some((source_season, template_slot)) = self.best_template_match(&templates, &window) {
                self.ensure_record();
                let inherited = markers::FingerprintSlot::inherited(&template_slot, source_season);
                if let Some(record) = self.record.as_mut() {
                    record.set_slot(kind, Some(inherited));
                }
                self.save_record()?;
                info!(tag = "mark",
                    marker_type = kind.as_str(),
                    show = %self.show_title,
                    season = self.season,
                    episode = %label,
                    source_season,
                    "season fingerprint inherited from another season"
                );
                return Ok(());
            }
            let mut failed = failed_episodes;
            if !failed.contains(&label) {
                failed.push(label.clone());
            }
            let failures = failures + 1;
            self.ensure_record();
            if failures >= markers::TEMPLATE_MAX_FAILURES {
                if let Some(record) = self.record.as_mut() {
                    record.set_slot(kind, Some(markers::FingerprintSlot::refuted(failures, failed)));
                }
                self.save_record()?;
                info!(tag = "mark",
                    marker_type = kind.as_str(),
                    show = %self.show_title,
                    season = self.season,
                    failures,
                    "season fingerprint template refuted"
                );
                self.try_build(kind).await?;
                return Ok(());
            }
            if let Some(record) = self.record.as_mut() {
                record.set_slot(kind, Some(markers::FingerprintSlot::pending(failures, failed)));
            }
            self.save_record()?;
            info!(tag = "mark",
                marker_type = kind.as_str(),
                show = %self.show_title,
                season = self.season,
                episode = %label,
                failures,
                "season fingerprint template did not match; keeping pending state"
            );
        }
        Ok(())
    }

    /// Build this season's slice from two or more episodes on disk, if
    /// possible. Returns whether a built slot now exists.
    async fn try_build(&mut self, kind: markers::MarkerKind) -> Result<bool, String> {
        if self.episode_groups.len() < 2 {
            return Ok(false);
        }
        let episode_numbers: Vec<u32> = self.episode_groups.keys().copied().collect();
        let mut episodes = Vec::new();
        for episode in &episode_numbers {
            let Some(window) = self.window_for(*episode).await else {
                continue;
            };
            episodes.push(markers::EpisodeAudioWindow {
                episode_label: self.episode_label(*episode),
                window,
            });
        }
        if episodes.len() >= 2 {
            if let Some((frames, source_episode, score)) =
                markers::build_slot_frames(&episodes, kind, self.max_distance)
            {
                let ms = markers::frames_duration_ms(frames.len());
                let built_from = episodes
                    .iter()
                    .map(|episode| episode.episode_label.clone())
                    .collect::<Vec<_>>();
                self.ensure_record();
                if let Some(record) = self.record.as_mut() {
                    record.set_slot(
                        kind,
                        Some(markers::FingerprintSlot::built(
                            frames,
                            ms,
                            source_episode,
                            score,
                            built_from,
                        )),
                    );
                }
                self.save_record()?;
                info!(tag = "mark",
                    marker_type = kind.as_str(),
                    show = %self.show_title,
                    season = self.season,
                    score,
                    episodes = episodes.len(),
                    "season fingerprint built"
                );
                return Ok(true);
            }
        }
        // Fail closed. Remember the attempted episodes on a refuted slot so a
        // later scan does not rebuild on every pass; a new episode retries.
        // Only episodes that produced a window are recorded: one whose decode
        // failed stays eligible for the next scan's retry.
        let attempted = episodes
            .iter()
            .map(|episode| episode.episode_label.clone())
            .collect::<Vec<_>>();
        if !attempted.is_empty() {
            info!(tag = "mark",
                marker_type = kind.as_str(),
                show = %self.show_title,
                season = self.season,
                episodes = attempted.len(),
                "season fingerprint build failed; the slot is refuted so later scans skip the rebuild"
            );
            // A first failed build must record the refutation even when the
            // season record does not exist yet: create it, so the detection
            // gate skips rebuilds instead of re-decoding every window on
            // every scan.
            self.ensure_record();
            if let Some(record) = self.record.as_mut() {
                match record.slot(kind).cloned() {
                    Some(mut slot) if slot.state == markers::SlotState::Refuted => {
                        for label in &attempted {
                            if !slot.failed_episodes.contains(label) {
                                slot.failed_episodes.push(label.clone());
                            }
                        }
                        record.set_slot(kind, Some(slot));
                    }
                    Some(slot) if slot.state == markers::SlotState::Pending => {
                        record.set_slot(
                            kind,
                            Some(markers::FingerprintSlot::refuted(
                                slot.failures.saturating_add(1),
                                attempted,
                            )),
                        );
                    }
                    // A Built slot never reaches the fail path; leave it alone.
                    Some(_) => {}
                    None => {
                        record.set_slot(
                            kind,
                            Some(markers::FingerprintSlot::refuted(1, attempted)),
                        );
                    }
                }
            }
        }
        self.save_record()?;
        Ok(false)
    }

    fn fallback_lookup_needed(&self, files: &[Media], kind: markers::MarkerKind) -> bool {
        let Some(representative) = files.first() else {
            return false;
        };
        let fingerprints = files
            .iter()
            .map(|file| media_fingerprint(&self.root, file))
            .collect::<Vec<_>>();
        let group = group_fingerprint(&self.root, std::slice::from_ref(representative));
        introdb_lookup_needed(
            self.state,
            files,
            &fingerprints,
            &group,
            kind,
            self.force,
        )
    }

    /// Key a recorded fingerprint miss to the episode's exact file set and
    /// the threshold it was matched with: changing either must retry the
    /// window instead of trusting the old miss.
    fn unmatched_key(&self, files: &[Media]) -> String {
        format!(
            "{}:{:x}",
            group_fingerprint(&self.root, files),
            self.max_distance.to_bits()
        )
    }

    /// Mark every episode whose audio window matches the season fingerprint,
    /// returning the episodes that produced a window but did not match (the
    /// candidates for TheIntroDB fallback).
    async fn mark_episodes(
        &mut self,
        kind: markers::MarkerKind,
        slot: &markers::FingerprintSlot,
        group_id: &str,
    ) -> Result<(usize, Vec<u32>, Vec<u32>), String> {
        let mut updated = 0usize;
        let mut missed = Vec::new();
        let mut matched = Vec::new();
        let episode_numbers: Vec<u32> = self.episode_groups.keys().copied().collect();
        let mut records = MarkerRecordBatch::default();
        for episode in episode_numbers {
            let files = self.episode_groups.get(&episode).cloned().unwrap_or_default();
            let needs_work = self.force
                || files
                    .iter()
                    .any(|file| !self.marker_fingerprint_current(file, kind, group_id));
            if !needs_work {
                continue;
            }
            // A miss recorded against this exact episode file set and
            // threshold is settled: do not decode the same window again on
            // every scan.
            if !self.force
                && slot.unmatched_episodes.get(&self.episode_label(episode))
                    == Some(&self.unmatched_key(&files))
            {
                continue;
            }
            let Some(window) = self.window_for(episode).await else {
                continue;
            };
            let range = markers::match_slot_against_window(slot, &window, self.max_distance)
                .map(|matched| markers::DetectedRange {
                    start_ms: matched.start_ms,
                    end_ms: matched.end_ms,
                });
            if range.is_none() {
                missed.push(episode);
            } else {
                matched.push(episode);
            }
            let duration_ms = window.duration_ms;
            let mut exports = Vec::new();
            {
                let db = self
                    .state
                    .db
                    .lock()
                    .map_err(|_| "marker database is unavailable".to_owned())?;
                for file in &files {
                    if range.is_none()
                        && !self.force
                        && markers::marker_fingerprints(&db, &file.id, kind)
                            .ok()
                            .flatten()
                            .is_none()
                    {
                        // No theme match and the episode has no detected markers
                        // to clear: keep any user/TheIntroDB marker rather than
                        // treating a missed fingerprint as a deletion.
                        continue;
                    }
                    let file_fingerprint = media_fingerprint(&self.root, file);
                    match markers::replace_detected_markers(
                        &db,
                        &file.id,
                        kind,
                        range.as_ref(),
                        &file_fingerprint,
                        group_id,
                        duration_ms,
                    ) {
                        Ok(()) => {
                            updated += 1;
                            let database_markers =
                                markers::database_markers_for_sidecar(&db, &file.id).map_err(
                                    |error| format!("could not read markers from database: {error}"),
                                )?;
                            exports.push((file.clone(), database_markers, file_fingerprint));
                        }
                        Err(error) => warn!(tag = "mark",
                            path = %file.path.display(),
                            %error,
                            "could not persist detected marker"
                        ),
                    }
                }
            }
            for (file, database_markers, file_fingerprint) in &exports {
                records.stage(
                    self.state,
                    file,
                    database_markers,
                    Some((kind, file_fingerprint, group_id)),
                )?;
            }
        }
        records.flush()?;
        Ok((updated, missed, matched))
    }

    async fn detect_kind(&mut self, kind: markers::MarkerKind) -> Result<usize, String> {
        let mut updated = 0usize;
        let slot_state = self
            .record
            .as_ref()
            .and_then(|record| record.slot(kind))
            .map(|slot| slot.state);
        match slot_state {
            Some(markers::SlotState::Built) => {}
            Some(markers::SlotState::Pending) | None => {
                self.attempt_template_pass(kind).await?;
            }
            Some(markers::SlotState::Refuted) => {
                let has_new_episode = self.force
                    || self
                        .record
                        .as_ref()
                        .and_then(|record| record.slot(kind))
                        .is_some_and(|slot| {
                            self.episode_groups.keys().any(|episode| {
                                !slot.failed_episodes.contains(&self.episode_label(*episode))
                            })
                        });
                if has_new_episode {
                    self.try_build(kind).await?;
                }
            }
        }
        let slot_state = self
            .record
            .as_ref()
            .and_then(|record| record.slot(kind))
            .map(|slot| slot.state);
        if slot_state != Some(markers::SlotState::Built) {
            // Any season without a built fingerprint (pending, refuted, or
            // absent) resolves its episodes from TheIntroDB: a refuted season
            // whose episodes share no detectable theme still deserves the
            // published timestamps instead of no markers at all.
            let fallback_kinds: Vec<markers::MarkerKind> = self
                .kinds
                .iter()
                .copied()
                .filter(|candidate| {
                    self.record
                        .as_ref()
                        .and_then(|record| record.slot(*candidate))
                        .map(|slot| slot.state)
                        != Some(markers::SlotState::Built)
                })
                .collect();
            if fallback_kinds.contains(&kind) {
                let episode_numbers: Vec<u32> = self.episode_groups.keys().copied().collect();
                for episode in episode_numbers {
                    if self.introdb_budget.as_deref() == Some(&0) {
                        debug!(tag = "mark",
                            marker_type = kind.as_str(),
                            "TheIntroDB lookup budget for this pass is exhausted; remaining episodes resume on the next scan"
                        );
                        break;
                    }
                    let files = self.episode_groups.get(&episode).cloned().unwrap_or_default();
                    match self
                        .introdb_fallback_for_episode(&files, episode, &fallback_kinds)
                        .await
                    {
                        Ok((count, lookup_attempted)) => {
                            updated += count;
                            if lookup_attempted {
                                if let Some(remaining) = self.introdb_budget.as_deref_mut() {
                                    *remaining = remaining.saturating_sub(1);
                                }
                            }
                        }
                        Err(error) => {
                            // The lookup request was attempted before failing;
                            // count it against the pass budget.
                            if let Some(remaining) = self.introdb_budget.as_deref_mut() {
                                *remaining = remaining.saturating_sub(1);
                            }
                            warn!(tag = "mark",
                                marker_type = kind.as_str(),
                                episode = %self.episode_label(episode),
                                %error,
                                "TheIntroDB fallback failed; a later scan retries it"
                            );
                            // A transport or rate-limit failure would repeat
                            // for the remaining episodes, so stop this season
                            // instead of hammering.
                            break;
                        }
                    }
                }
            }
            return Ok(updated);
        }
        let Some(record) = self.record.as_ref() else {
            return Ok(updated);
        };
        let Some(slot) = record.slot(kind) else {
            return Ok(updated);
        };
        let slot = slot.clone();
        let group_id = markers::season_fingerprint_id(record);
        let (marked, missed, matched) = self.mark_episodes(kind, &slot, &group_id).await?;
        updated += marked;

        // Episodes whose audio did not match the season fingerprint fall back
        // to TheIntroDB: the fingerprint is authoritative for what it matches,
        // not a veto over an episode with a different theme (for example a
        // special opening). An episode this fingerprint already missed is
        // revisited only while its fallback lookup is still outstanding, so
        // steady-state scans neither re-decode nor re-query.
        let mut candidates = missed;
        for episode in self.episode_groups.keys() {
            if candidates.contains(episode) {
                continue;
            }
            let label = self.episode_label(*episode);
            let files = self.episode_groups.get(episode).cloned().unwrap_or_default();
            let unmatched_current = slot.unmatched_episodes.get(&label)
                == Some(&self.unmatched_key(&files));
            if unmatched_current && self.fallback_lookup_needed(&files, kind) {
                candidates.push(*episode);
            }
        }
        candidates.sort_unstable();
        candidates.dedup();
        let mut newly_unmatched = Vec::new();
        for episode in candidates {
            let files = self.episode_groups.get(&episode).cloned().unwrap_or_default();
            let episode_key = self.unmatched_key(&files);
            if self.introdb_budget.as_deref() == Some(&0) {
                debug!(tag = "mark",
                    marker_type = kind.as_str(),
                    "TheIntroDB lookup budget for this pass is exhausted; remaining episodes resume on the next scan"
                );
                newly_unmatched.push((self.episode_label(episode), episode_key));
                break;
            }
            match self.introdb_fallback_for_episode(&files, episode, &[kind]).await {
                Ok((count, lookup_attempted)) => {
                    updated += count;
                    if lookup_attempted {
                        if let Some(remaining) = self.introdb_budget.as_deref_mut() {
                            *remaining = remaining.saturating_sub(1);
                        }
                    }
                    newly_unmatched.push((self.episode_label(episode), episode_key));
                }
                Err(error) => {
                    if let Some(remaining) = self.introdb_budget.as_deref_mut() {
                        *remaining = remaining.saturating_sub(1);
                    }
                    warn!(tag = "mark",
                        marker_type = kind.as_str(),
                        episode = %self.episode_label(episode),
                        %error,
                        "TheIntroDB fallback failed for an episode that missed the season fingerprint; a later scan retries it"
                    );
                    // Still record the miss so later scans skip the expensive
                    // window decode and only retry the lookup.
                    newly_unmatched.push((self.episode_label(episode), episode_key));
                    break;
                }
            }
        }
        let matched_labels: Vec<String> = matched
            .into_iter()
            .map(|episode| self.episode_label(episode))
            .collect();
        if !newly_unmatched.is_empty() || !matched_labels.is_empty() {
            let mut dirty = false;
            if let Some(record) = self.record.as_mut() {
                if let Some(mut updated_slot) = record.slot(kind).cloned() {
                    for label in matched_labels {
                        if updated_slot.unmatched_episodes.remove(&label).is_some() {
                            dirty = true;
                        }
                    }
                    for (label, fingerprint) in newly_unmatched {
                        if updated_slot.unmatched_episodes.get(&label) != Some(&fingerprint) {
                            updated_slot.unmatched_episodes.insert(label, fingerprint);
                            dirty = true;
                        }
                    }
                    record.set_slot(kind, Some(updated_slot));
                }
            }
            if dirty {
                self.save_record()?;
            }
        }
        Ok(updated)
    }
}

async fn detect_markers_for_episode_kinds(
    state: AppState,
    media: Media,
    kinds: &[markers::MarkerKind],
    force: bool,
    threshold: f64,
    introdb_budget: Option<&mut usize>,
) -> Result<usize, String> {
    let detection_started = Instant::now();
    let (section, library) = media_library(&state, &media)
        .ok_or_else(|| "media item is not in a configured library".to_owned())?;
    if library.kind != "tv" {
        return Err("marker detection is only available for TV episodes".to_owned());
    }
    let root = library
        .folders
        .iter()
        .find(|folder| media.path.starts_with(folder))
        .cloned()
        .ok_or_else(|| "episode library folder was not found".to_owned())?;
    let episode_info = tv_episode_info(&root, &media.path)
        .ok_or_else(|| "media item is not a recognizable TV episode".to_owned())?;
    let show_title = tv_show_title(&root, &media.path);
    let show_directory = metadata_records::show_directory_for_media(&root, &media.path)
        .unwrap_or_else(|| root.clone());
    let episode_groups = season_episode_candidates_by_number(
        &state,
        &library,
        &root,
        &show_title,
        episode_info.season,
    );
    if episode_groups.is_empty() {
        return Ok(0);
    }
    let record = metadata_records::read_season_fingerprint(
        &state,
        section,
        &root,
        &show_directory,
        episode_info.season,
    )
    .filter(markers::SeasonFingerprint::is_compatible);
    let mut detection = SeasonDetection {
        state: &state,
        section,
        root,
        show_directory,
        show_title: show_title.clone(),
        season: episode_info.season,
        episode_groups,
        record,
        windows: HashMap::new(),
        kinds,
        force,
        max_distance: threshold,
        kind: kinds.first().copied().unwrap_or(markers::MarkerKind::Intro),
        introdb_budget,
    };
    info!(tag = "mark",
        marker_type = ?kinds,
        show = %show_title,
        season = episode_info.season,
        episodes = detection.episode_groups.len(),
        force,
        threshold,
        "marker detection started"
    );
    let mut updated = 0usize;
    for &kind in kinds {
        detection.kind = kind;
        detection.windows.clear();
        updated += detection.detect_kind(kind).await?;
    }
    info!(tag = "mark",
        show = %show_title,
        season = episode_info.season,
        rows_updated = updated,
        elapsed_ms = detection_started.elapsed().as_millis(),
        "marker detection finished"
    );
    Ok(updated)
}

pub(crate) fn marker_detection_allowed(enabled: bool, manual: bool) -> bool {
    enabled || manual
}

pub(crate) async fn detect_markers_for_library(
    state: AppState,
    library_id: usize,
    force: bool,
    threshold: f64,
    manual: bool,
) -> Result<usize, String> {
    let (marker_detection_enabled, library) = {
        let config = state
            .config
            .lock()
            .map_err(|_| "server configuration is unavailable".to_owned())?;
        (
            config.marker_detection_enabled,
            config.libraries.get(library_id - 1).cloned(),
        )
    };
    let library = library.ok_or_else(|| "library was not found".to_owned())?;
    if !marker_detection_allowed(marker_detection_enabled, manual) {
        info!(
            tag = "mark",
            library_id, "automatic marker detection is disabled in settings"
        );
        return Ok(0);
    }
    // A first scan of a large library must not turn into thousands of
    // TheIntroDB calls. Each pass resolves a bounded batch; recorded lookups
    // make later passes continue with the remaining items.
    const INTRODB_LOOKUPS_PER_PASS: usize = 25;
    let mut introdb_lookups_remaining = INTRODB_LOOKUPS_PER_PASS;
    if library.kind == "movie" {
        let mut updated = 0usize;
        for media in media_snapshot(&state)
            .iter()
            .filter(|media| media_in_library(media, &library))
            .filter(|media| {
                library
                    .folders
                    .iter()
                    .any(|folder| media.path.starts_with(folder))
            })
        {
            let Some(root) = library
                .folders
                .iter()
                .find(|folder| media.path.starts_with(folder))
            else {
                continue;
            };
            if !movie_introdb_lookup_needed(&state, media, root, force) {
                continue;
            }
            if introdb_lookups_remaining == 0 {
                debug!(tag = "mark",
                    library_id,
                    "TheIntroDB lookup budget for this pass is exhausted; remaining items resume on the next scan"
                );
                break;
            }
            introdb_lookups_remaining -= 1;
            let key = format!("{}|movie|{}", library_id, media.id);
            let Some(_detection_activity) = begin_movie_marker_detection(
                &state,
                key.clone(),
                library.name.clone(),
                &media.title,
            ) else {
                continue;
            };
            match detect_markers_for_movie_kinds(
                state.clone(),
                (*media).clone(),
                &[markers::MarkerKind::Intro, markers::MarkerKind::Credits],
                force,
            )
            .await
            {
                Ok(count) => updated += count,
                Err(error) => {
                    warn!(
                        library_id,
                        title = %media.title,
                        %error,
                        "automatic TheIntroDB marker lookup failed"
                    );
                    end_marker_detection_group(&key);
                    // A transport or rate-limit failure would repeat for every
                    // remaining movie, so stop this pass instead of hammering.
                    break;
                }
            }
            end_marker_detection_group(&key);
        }
        return Ok(updated);
    }
    if library.kind != "tv" {
        return Ok(0);
    }

    let mut groups = BTreeMap::<(String, u32), (Media, HashSet<u32>, Vec<Media>)>::new();
    for media in media_snapshot(&state).iter() {
        let Some(root) = library
            .folders
            .iter()
            .find(|folder| media.path.starts_with(folder))
        else {
            continue;
        };
        let Some(info) = tv_episode_info(root, &media.path) else {
            continue;
        };
        let group = groups
            .entry((tv_show_title(root, &media.path), info.season))
            .or_insert_with(|| ((*media).clone(), HashSet::new(), Vec::new()));
        group.1.insert(info.episode);
        group.2.push((*media).clone());
    }

    let mut updated = 0usize;
    for ((show, season), (media, episodes, files)) in groups {
        if episodes.len() < 2 {
            // A single episode cannot be correlated with another episode, so
            // use TheIntroDB instead. One lookup resolves both intro and
            // credits.
            let Some(root) = library
                .folders
                .iter()
                .find(|folder| media.path.starts_with(folder))
            else {
                continue;
            };
            let show_directory = metadata_records::show_directory_for_media(root, &media.path)
                .unwrap_or_else(|| root.clone());
            let season_record = metadata_records::read_season_fingerprint(
                &state,
                library_id,
                root,
                &show_directory,
                season,
            )
            .filter(markers::SeasonFingerprint::is_compatible);
            let template_available =
                metadata_records::season_fingerprints(&state, library_id, root, &show_directory)
                    .iter()
                    .any(|(other, record)| {
                        *other != season
                            && [markers::MarkerKind::Intro, markers::MarkerKind::Credits]
                                .iter()
                                .any(|kind| {
                                    record.slot(*kind).is_some_and(|slot| {
                                        slot.state == markers::SlotState::Built
                                            && slot.frames.is_some()
                                    })
                                })
                    });
            let fingerprint_work = season_record.is_some() || template_available;
            let needs_introdb = episode_introdb_lookup_needed(&state, root, &files, force)
                || season_record.as_ref().is_some_and(|record| {
                    [markers::MarkerKind::Intro, markers::MarkerKind::Credits]
                        .iter()
                        .any(|kind| {
                            record
                                .slot(*kind)
                                .map_or(true, |slot| slot.state != markers::SlotState::Built)
                        })
                })
                || (season_record.is_none() && template_available);
            if !fingerprint_work && !needs_introdb {
                continue;
            }
            if needs_introdb && introdb_lookups_remaining == 0 {
                debug!(tag = "mark",
                    library_id,
                    "TheIntroDB lookup budget for this pass is exhausted; remaining items resume on the next scan"
                );
                break;
            }
            let key = format!("{}|{}|{}|intro", library_id, show, season);
            let Some(_detection_activity) = begin_marker_detection_group(
                &state,
                key.clone(),
                library.name.clone(),
                &show,
                season,
                markers::MarkerKind::Intro,
            ) else {
                continue;
            };
            match detect_markers_for_episode_kinds(
                state.clone(),
                media.clone(),
                &[markers::MarkerKind::Intro, markers::MarkerKind::Credits],
                force,
                threshold,
                Some(&mut introdb_lookups_remaining),
            )
            .await
            {
                Ok(count) => updated += count,
                Err(error) => warn!(
                    library_id,
                    %show,
                    season,
                    %error,
                    "automatic TheIntroDB marker lookup failed"
                ),
            }
            end_marker_detection_group(&key);
            continue;
        }
        for kind in [markers::MarkerKind::Intro, markers::MarkerKind::Credits] {
            let key = format!("{}|{}|{}|{}", library_id, show, season, kind.as_str());
            let Some(_detection_activity) = begin_marker_detection_group(
                &state,
                key.clone(),
                library.name.clone(),
                &show,
                season,
                kind,
            ) else {
                continue;
            };
            match detect_markers_for_episode_with_budget(
                state.clone(),
                media.clone(),
                kind,
                force,
                threshold,
                Some(&mut introdb_lookups_remaining),
            )
            .await
            {
                Ok(count) => updated += count,
                Err(error) => warn!(tag = "mark",
                    library_id,
                    %show,
                    season,
                    marker_type = kind.as_str(),
                    %error,
                    "automatic marker detection failed"
                ),
            }
            end_marker_detection_group(&key);
        }
    }
    Ok(updated)
}

pub(crate) fn find_plex_tv_location<'a>(
    state: &AppState,
    media_items: &'a [Media],
    rating_key: &str,
) -> Option<(usize, ConfigLibrary, PlexTvShowGroup<'a>, Option<u32>)> {
    let libraries = state.config.lock().ok()?.libraries.clone();
    for (index, library) in libraries.into_iter().enumerate() {
        if library.kind != "tv" {
            continue;
        }
        let section = index + 1;
        let shows = plex_tv_show_groups(
            section,
            &library.folders,
            media_items
                .iter()
                .filter(|media| media_in_library(media, &library)),
        );
        for show in shows {
            if show.rating_key == rating_key {
                return Some((section, library, show, None));
            }
            for season in plex_tv_season_groups(&show, &library.folders)
                .keys()
                .copied()
            {
                if plex_tv_season_key(&show.rating_key, season) == rating_key {
                    return Some((section, library, show, Some(season)));
                }
            }
        }
    }
    None
}

pub(crate) fn external_subtitle_content(
    contents: &str,
    source_format: &str,
    requested_format: &str,
) -> Option<(&'static str, String)> {
    match requested_format {
        "srt" => Some((
            "text/srt; charset=utf-8",
            match source_format {
                "srt" => contents.to_owned(),
                "vtt" => vtt_to_srt(contents),
                "ass" => vtt_to_srt(&ass_to_vtt(contents)),
                _ => return None,
            },
        )),
        "vtt" | "webvtt" => Some((
            "text/vtt; charset=utf-8",
            match source_format {
                "srt" => srt_to_vtt(contents),
                "ass" => ass_to_vtt(contents),
                "vtt" => contents.to_owned(),
                _ => return None,
            },
        )),
        "ass" | "ssa" if source_format == "ass" => {
            Some(("text/x-ssa; charset=utf-8", contents.to_owned()))
        }
        _ => None,
    }
}

fn vtt_to_srt(contents: &str) -> String {
    let mut output = String::new();
    let mut cue = 0;
    for block in contents.replace("\r\n", "\n").split("\n\n") {
        let mut lines = block.lines();
        let first = lines.next().unwrap_or_default();
        if first.trim_start().starts_with("WEBVTT") {
            continue;
        }
        let (identifier, timing) = if first.contains(" --> ") {
            (None, first)
        } else {
            let second = lines.next().unwrap_or_default();
            (Some(first), second)
        };
        if !timing.contains(" --> ") {
            continue;
        }
        cue += 1;
        output.push_str(
            identifier
                .map(str::to_owned)
                .unwrap_or_else(|| cue.to_string())
                .as_str(),
        );
        output.push('\n');
        output.push_str(&timing.replace('.', ","));
        output.push('\n');
        for line in lines {
            output.push_str(line);
            output.push('\n');
        }
        output.push('\n');
    }
    output
}

pub(crate) fn media_in_library(media: &Media, library: &ConfigLibrary) -> bool {
    library
        .folders
        .iter()
        .any(|folder| media.path.starts_with(folder))
}

pub(crate) fn media_library(state: &AppState, media: &Media) -> Option<(usize, ConfigLibrary)> {
    state
        .config
        .lock()
        .ok()?
        .libraries
        .iter()
        .enumerate()
        .find(|(_, library)| media_in_library(media, library))
        .map(|(index, library)| (index + 1, library.clone()))
}

pub(crate) fn title_year(title: &str) -> Option<u32> {
    title
        .split(|character: char| !character.is_ascii_digit())
        .find_map(|part| {
            (part.len() == 4)
                .then(|| part.parse::<u32>().ok())
                .flatten()
                .filter(|year| (1888..=2100).contains(year))
        })
}

pub(crate) fn tmdb_genre_name(media_type: &str, id: i64) -> Option<&'static str> {
    let name = match id {
        12 => "Adventure",
        14 => "Fantasy",
        16 => "Animation",
        18 => "Drama",
        27 => "Horror",
        28 => "Action",
        35 => "Comedy",
        36 => "History",
        37 => "Western",
        53 => "Thriller",
        80 => "Crime",
        99 => "Documentary",
        878 => "Science Fiction",
        9648 => "Mystery",
        10402 => "Music",
        10749 => "Romance",
        10751 => "Family",
        10752 => "War",
        10759 if media_type == "show" => "Action & Adventure",
        10762 if media_type == "show" => "Kids",
        10763 if media_type == "show" => "News",
        10764 if media_type == "show" => "Reality",
        10765 if media_type == "show" => "Sci-Fi & Fantasy",
        10766 if media_type == "show" => "Soap",
        10767 if media_type == "show" => "Talk",
        10768 if media_type == "show" => "War & Politics",
        10770 => "TV Movie",
        _ => return None,
    };
    Some(name)
}

pub(crate) async fn stream_media(
    State(s): State<AppState>,
    Path(id): Path<String>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    stream_for_id(s, id, method, headers).await
}

pub(crate) async fn stream_file(
    media: &Media,
    method: Method,
    headers: HeaderMap,
    download: bool,
) -> Response {
    let range = headers.get(header::RANGE).and_then(|v| v.to_str().ok());
    let (start, end) = match parse_range(range, media.size) {
        Ok(value) => value,
        Err(()) => {
            return (
                StatusCode::RANGE_NOT_SATISFIABLE,
                [(header::CONTENT_RANGE, format!("bytes */{}", media.size))],
                Body::empty(),
            )
                .into_response()
        }
    };
    let length = end - start + 1;
    let mut response_headers = HeaderMap::new();
    response_headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(&media.mime).unwrap(),
    );
    response_headers.insert(
        header::CONTENT_LENGTH,
        HeaderValue::from_str(&length.to_string()).unwrap(),
    );
    response_headers.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    if download {
        let filename = media
            .path
            .file_name()
            .map(|name| name.to_string_lossy())
            .unwrap_or_else(|| std::borrow::Cow::Borrowed("media"));
        let fallback = filename
            .chars()
            .map(|character| {
                if character.is_ascii_alphanumeric() || matches!(character, ' ' | '.' | '-' | '_') {
                    character
                } else {
                    '_'
                }
            })
            .collect::<String>();
        let encoded = filename
            .as_bytes()
            .iter()
            .map(|byte| {
                if byte.is_ascii_alphanumeric() || matches!(*byte, b'-' | b'.' | b'_') {
                    char::from(*byte).to_string()
                } else {
                    format!("%{byte:02X}")
                }
            })
            .collect::<String>();
        let value = format!("attachment; filename=\"{fallback}\"; filename*=UTF-8''{encoded}");
        response_headers.insert(
            header::CONTENT_DISPOSITION,
            HeaderValue::from_str(&value).unwrap(),
        );
    }
    if range.is_some() {
        response_headers.insert(
            header::CONTENT_RANGE,
            HeaderValue::from_str(&format!("bytes {}-{}/{}", start, end, media.size)).unwrap(),
        );
    }
    if method == Method::HEAD {
        return (
            if range.is_some() {
                StatusCode::PARTIAL_CONTENT
            } else {
                StatusCode::OK
            },
            response_headers,
            Body::empty(),
        )
            .into_response();
    }
    let mut file = match File::open(&media.path).await {
        Ok(file) => file,
        Err(_) => return StatusCode::NOT_FOUND.into_response(),
    };
    if file.seek(SeekFrom::Start(start)).await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let stream = ReaderStream::new(file.take(length));
    (
        if range.is_some() {
            StatusCode::PARTIAL_CONTENT
        } else {
            StatusCode::OK
        },
        response_headers,
        Body::from_stream(stream),
    )
        .into_response()
}

fn parse_range(value: Option<&str>, size: u64) -> Result<(u64, u64), ()> {
    if size == 0 {
        return Err(());
    }
    let Some(value) = value else {
        return Ok((0, size - 1));
    };
    let value = value.strip_prefix("bytes=").ok_or(())?;
    if value.contains(',') {
        return Err(());
    }
    let (left, right) = value.split_once('-').ok_or(())?;
    let (start, end) = if left.is_empty() {
        let suffix: u64 = right.parse().map_err(|_| ())?;
        if suffix == 0 {
            return Err(());
        }
        (size.saturating_sub(suffix), size - 1)
    } else {
        let start: u64 = left.parse().map_err(|_| ())?;
        if start >= size {
            return Err(());
        }
        let end = if right.is_empty() {
            size - 1
        } else {
            right.parse::<u64>().map_err(|_| ())?.min(size - 1)
        };
        if end < start {
            return Err(());
        }
        (start, end)
    };
    Ok((start, end))
}

fn add_build_info_footer(mut document: String) -> String {
    let footer = format!(
        r#"<aside class="harbinger-build-info" aria-label="Harbinger version and commit">Harbinger v{} · commit {}</aside><style>.harbinger-build-info{{position:fixed;left:.75rem;bottom:.65rem;z-index:30;padding:.35rem .55rem;border:1px solid rgba(148,163,184,.18);border-radius:.45rem;color:#9ca3af;background:rgba(11,16,32,.88);backdrop-filter:blur(8px);font:500 .68rem/1.2 ui-monospace,SFMono-Regular,Menlo,monospace;pointer-events:none;white-space:nowrap}}html{{scrollbar-gutter:stable}}.media-card-cover{{display:block;box-sizing:border-box;width:100%;aspect-ratio:2/3}}.media-card-cover img{{display:block;box-sizing:border-box;width:100%;height:100%;object-fit:cover;border-radius:.35rem;background:#111827}}.media-card-book .media-card-cover{{aspect-ratio:1/1}}.media-card-ebook .media-card-cover{{aspect-ratio:2/3}}.media-cover-placeholder{{display:grid;box-sizing:border-box;width:100%;height:100%;place-items:center;border-radius:.35rem;color:#bfdbfe;background:linear-gradient(135deg,#1e3a8a,#312e81 55%,#111827);font-size:.9rem;padding:.7rem;text-align:center;overflow-wrap:anywhere}}@media(max-width:700px){{.harbinger-build-info{{display:none}}}}</style>"#,
        env!("CARGO_PKG_VERSION"),
        env!("HARBINGER_GIT_COMMIT"),
    );
    if let Some(position) = document.rfind("</body>") {
        document.insert_str(position, &footer);
    } else if let Some(position) = document.rfind("</html>") {
        document.insert_str(position, &footer);
    }
    document
}

#[cfg(test)]
mod marker_record_batch_tests {
    use super::{markers, MarkerRecordBatch};

    #[test]
    fn flushes_one_record_per_item() {
        let directory =
            std::env::temp_dir().join(format!("harbinger-marker-batch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let marker = markers::PortableMarker {
            kind: markers::MarkerKind::Intro,
            start_ms: 1_000,
            end_ms: 2_000,
            final_marker: false,
            source: "detected".to_owned(),
            media_fingerprint: "media".to_owned(),
            group_fingerprint: "group".to_owned(),
        };
        let mut batch = MarkerRecordBatch::default();
        // Each item owns its own markers.json inside its object directory;
        // the batch never merges two items into one shared file.
        for name in ["one", "two"] {
            let path = directory.join(name).join("markers.json");
            let record = batch
                .records
                .entry(path.clone())
                .or_insert_with(markers::MarkerRecord::default);
            record.markers = vec![marker.clone()];
            batch.dirty.insert(path);
        }
        assert_eq!(batch.dirty.len(), 2);
        batch.flush().unwrap();
        for name in ["one", "two"] {
            let record =
                markers::read_marker_record(&directory.join(name).join("markers.json")).unwrap();
            assert_eq!(record.markers.len(), 1);
        }
        let _ = std::fs::remove_dir_all(&directory);
    }
}

#[cfg(test)]
#[path = "../../tests/unit/plex_helpers.rs"]
mod tests;

#[cfg(test)]
#[path = "../../tests/unit/plex_endpoints.rs"]
pub(crate) mod plex_endpoint_tests;
