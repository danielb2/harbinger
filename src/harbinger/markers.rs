use std::{
    collections::BTreeMap,
    io::Read as _,
    path::Path,
    process::Stdio,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use rusqlite::{params, Connection, OptionalExtension};
use rusty_chromaprint::{match_fingerprints, Configuration, Fingerprinter};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const SEARCH_WINDOW: Duration = Duration::from_secs(600);
/// Maximum average Hamming bit distance (0–32, lower is stronger similarity)
/// accepted between an episode window and its own season's fingerprint slice.
/// `match_fingerprints` only emits segments below its built-in 10.0 cap, and
/// the crate's own comparison example prints 0.69 for a real 14 s match;
/// chromaprint documents no recommended cutoff, so this is a named constant
/// rather than a magic number.
pub(crate) const MATCH_DISTANCE: f64 = 8.0;
/// Stricter bar for adopting another season's fingerprint as this season's
/// template: inheriting the wrong theme would misplace markers on every later
/// episode, while a missed template only costs one season build.
pub(crate) const TEMPLATE_DISTANCE: f64 = 5.0;
pub(crate) const TEMPLATE_MAX_FAILURES: u32 = 3;
const DEFAULT_THRESHOLD: f64 = MATCH_DISTANCE;
const MAX_DISTANCE: f64 = 10.0;
/// Shared audio shorter than this is not treated as a recurring theme.
const MIN_SEGMENT_MS: i64 = 15_000;
/// A window match must cover most of the stored season slice; matching a
/// couple of stray frames is not the theme.
const MIN_SLICE_COVERAGE: f64 = 0.8;
pub(crate) const SEASON_FINGERPRINT_VERSION: u32 = 1;
const DETECTION_NICE: i32 = 19;
const DETECTION_WORK_SLICE: Duration = Duration::from_millis(4);
const DETECTION_PAUSE: Duration = Duration::from_millis(4);

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum MarkerKind {
    Intro,
    Credits,
}

impl MarkerKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Intro => "intro",
            Self::Credits => "credits",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct SkipMarker {
    pub(crate) id: i64,
    #[serde(rename = "type")]
    pub(crate) kind: MarkerKind,
    #[serde(rename = "startTimeOffset")]
    pub(crate) start_ms: i64,
    #[serde(rename = "endTimeOffset")]
    pub(crate) end_ms: i64,
    #[serde(rename = "final", skip_serializing_if = "is_false")]
    pub(crate) final_marker: bool,
    #[serde(skip)]
    pub(crate) source: String,
}

fn is_false(value: &bool) -> bool {
    !*value
}

impl MarkerKind {
    /// Plex documents this request field only as an integer. Values 1/2 match
    /// the marker type IDs used by Plex-compatible implementations; the string
    /// forms are accepted for robustness.
    pub(crate) fn from_marker_input(value: &str) -> Option<Self> {
        match value.trim() {
            "1" | "intro" => Some(Self::Intro),
            "2" | "credits" | "credit" => Some(Self::Credits),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MarkerSource {
    Detected,
    IntroDb,
    User,
}

impl MarkerSource {
    fn as_str(self) -> &'static str {
        match self {
            Self::Detected => "detected",
            Self::IntroDb => "introdb",
            Self::User => "user",
        }
    }

    fn from_str(value: &str) -> Self {
        match value {
            "user" => Self::User,
            "introdb" => Self::IntroDb,
            _ => Self::Detected,
        }
    }
}

pub(crate) fn ensure_marker_schema(connection: &Connection) -> Result<(), rusqlite::Error> {
    connection.execute_batch(
        "CREATE TABLE IF NOT EXISTS media_markers (
             marker_id INTEGER PRIMARY KEY AUTOINCREMENT,
             media_key TEXT NOT NULL,
             marker_type TEXT NOT NULL CHECK(marker_type IN ('intro', 'credits')),
             start_ms INTEGER NOT NULL,
             end_ms INTEGER NOT NULL,
             final_marker INTEGER NOT NULL DEFAULT 0,
             source TEXT NOT NULL,
             media_fingerprint TEXT NOT NULL DEFAULT '',
             group_fingerprint TEXT NOT NULL DEFAULT '',
             created_at INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS media_markers_lookup
             ON media_markers(media_key, marker_type, start_ms);
         CREATE TABLE IF NOT EXISTS marker_lookup_state (
             media_key TEXT NOT NULL,
             marker_type TEXT NOT NULL CHECK(marker_type IN ('intro', 'credits')),
             media_fingerprint TEXT NOT NULL,
             group_fingerprint TEXT NOT NULL,
             found INTEGER NOT NULL,
             checked_at INTEGER NOT NULL,
             PRIMARY KEY (media_key, marker_type)
         );",
    )
}

pub(crate) fn markers_for_media(
    connection: &Connection,
    media_key: &str,
) -> Result<Vec<SkipMarker>, rusqlite::Error> {
    let mut statement = connection.prepare(
        "SELECT marker_id, marker_type, start_ms, end_ms, final_marker, source
           FROM media_markers m
          WHERE media_key = ?1
            AND (m.source != 'introdb' OR NOT EXISTS (
                SELECT 1 FROM media_markers d
                 WHERE d.media_key = m.media_key
                   AND d.marker_type = m.marker_type
                   AND d.source = 'detected'))
          ORDER BY start_ms, marker_id",
    )?;
    let rows = statement.query_map([media_key], |row| {
        Ok(SkipMarker {
            id: row.get(0)?,
            kind: parse_marker_kind(&row.get::<_, String>(1)?),
            start_ms: row.get(2)?,
            end_ms: row.get(3)?,
            final_marker: row.get::<_, i64>(4)? != 0,
            source: row.get(5)?,
        })
    })?;
    rows.collect()
}

fn parse_marker_kind(value: &str) -> MarkerKind {
    if value == "credits" {
        MarkerKind::Credits
    } else {
        MarkerKind::Intro
    }
}

pub(crate) fn replace_introdb_markers(
    connection: &Connection,
    media_key: &str,
    kind: MarkerKind,
    range: Option<&DetectedRange>,
    media_fingerprint: &str,
    group_fingerprint: &str,
    duration_ms: i64,
) -> Result<(), rusqlite::Error> {
    let transaction = connection.unchecked_transaction()?;
    let detected_exists: bool = transaction.query_row(
        "SELECT EXISTS(SELECT 1 FROM media_markers
          WHERE media_key = ?1 AND marker_type = ?2 AND source = 'detected')",
        params![media_key, kind.as_str()],
        |row| row.get(0),
    )?;
    transaction.execute(
        "DELETE FROM media_markers
          WHERE media_key = ?1 AND marker_type = ?2 AND source = 'introdb'",
        params![media_key, kind.as_str()],
    )?;
    if !detected_exists {
        if let Some(range) = range {
            insert_marker(
                &transaction,
                media_key,
                kind,
                range.start_ms,
                range.end_ms,
                MarkerSource::IntroDb,
                media_fingerprint,
                group_fingerprint,
                duration_ms,
            )?;
        }
    }
    transaction.commit()
}

pub(crate) fn marker_fingerprints(
    connection: &Connection,
    media_key: &str,
    kind: MarkerKind,
) -> Result<Option<(String, String)>, rusqlite::Error> {
    connection
        .query_row(
            "SELECT media_fingerprint, group_fingerprint
               FROM media_markers
              WHERE media_key = ?1 AND marker_type = ?2 AND source = 'detected'
              LIMIT 1",
            params![media_key, kind.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
}

pub(crate) fn replace_detected_markers(
    connection: &Connection,
    media_key: &str,
    kind: MarkerKind,
    range: Option<&DetectedRange>,
    media_fingerprint: &str,
    group_fingerprint: &str,
    duration_ms: i64,
) -> Result<(), rusqlite::Error> {
    let transaction = connection.unchecked_transaction()?;
    transaction.execute(
        "DELETE FROM media_markers
          WHERE media_key = ?1 AND marker_type = ?2 AND source IN ('detected', 'introdb')",
        params![media_key, kind.as_str()],
    )?;
    if let Some(range) = range {
        insert_marker(
            &transaction,
            media_key,
            kind,
            range.start_ms,
            range.end_ms,
            MarkerSource::Detected,
            media_fingerprint,
            group_fingerprint,
            duration_ms,
        )?;
    }
    transaction.commit()
}

pub(crate) fn create_user_marker(
    connection: &Connection,
    media_key: &str,
    kind: MarkerKind,
    start_ms: i64,
    end_ms: i64,
    duration_ms: i64,
) -> Result<SkipMarker, rusqlite::Error> {
    let marker_id = insert_marker(
        connection,
        media_key,
        kind,
        start_ms,
        end_ms,
        MarkerSource::User,
        "",
        "",
        duration_ms,
    )?;
    Ok(SkipMarker {
        id: marker_id,
        kind,
        start_ms,
        end_ms,
        final_marker: is_final(kind, end_ms, duration_ms),
        source: MarkerSource::User.as_str().to_owned(),
    })
}

pub(crate) fn update_marker(
    connection: &Connection,
    marker_id: i64,
    kind: MarkerKind,
    start_ms: i64,
    end_ms: i64,
    duration_ms: i64,
) -> Result<Option<SkipMarker>, rusqlite::Error> {
    let final_marker = is_final(kind, end_ms, duration_ms);
    let updated = connection.execute(
        "UPDATE media_markers
            SET marker_type = ?1, start_ms = ?2, end_ms = ?3, final_marker = ?4
          WHERE marker_id = ?5",
        params![
            kind.as_str(),
            start_ms,
            end_ms,
            i64::from(final_marker),
            marker_id
        ],
    )?;
    if updated == 0 {
        return Ok(None);
    }
    Ok(Some(SkipMarker {
        id: marker_id,
        kind,
        start_ms,
        end_ms,
        final_marker,
        source: MarkerSource::User.as_str().to_owned(),
    }))
}

pub(crate) fn delete_marker(
    connection: &Connection,
    media_key: &str,
    marker_id: i64,
) -> Result<bool, rusqlite::Error> {
    Ok(connection.execute(
        "DELETE FROM media_markers WHERE media_key = ?1 AND marker_id = ?2",
        params![media_key, marker_id],
    )? > 0)
}

pub(crate) fn delete_section_markers(
    connection: &Connection,
    section_id: u64,
) -> Result<usize, rusqlite::Error> {
    let marker_rows = connection.execute(
        "DELETE FROM media_markers WHERE media_key LIKE ?1",
        [format!("{section_id}-%")],
    )?;
    connection.execute(
        "DELETE FROM marker_lookup_state WHERE media_key LIKE ?1",
        [format!("{section_id}-%")],
    )?;
    Ok(marker_rows)
}

/// Whether a remote lookup (TheIntroDB) was already recorded for this media,
/// marker type, and fingerprint pair. Recording negative results too keeps a
/// scan pass from re-querying every movie or single episode that has no data.
pub(crate) fn marker_lookup_is_current(
    connection: &Connection,
    media_key: &str,
    kind: MarkerKind,
    media_fingerprint: &str,
    group_fingerprint: &str,
) -> Result<bool, rusqlite::Error> {
    Ok(connection
        .query_row(
            "SELECT 1 FROM marker_lookup_state
              WHERE media_key = ?1 AND marker_type = ?2
                AND media_fingerprint = ?3 AND group_fingerprint = ?4",
            params![
                media_key,
                kind.as_str(),
                media_fingerprint,
                group_fingerprint
            ],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

pub(crate) fn record_marker_lookup(
    connection: &Connection,
    media_key: &str,
    kind: MarkerKind,
    media_fingerprint: &str,
    group_fingerprint: &str,
    found: bool,
) -> Result<(), rusqlite::Error> {
    connection.execute(
        "INSERT INTO marker_lookup_state
             (media_key, marker_type, media_fingerprint, group_fingerprint, found, checked_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(media_key, marker_type) DO UPDATE SET
             media_fingerprint = excluded.media_fingerprint,
             group_fingerprint = excluded.group_fingerprint,
             found = excluded.found,
             checked_at = excluded.checked_at",
        params![
            media_key,
            kind.as_str(),
            media_fingerprint,
            group_fingerprint,
            i64::from(found),
            crate::clock::now_seconds()
        ],
    )?;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn insert_marker(
    connection: &Connection,
    media_key: &str,
    kind: MarkerKind,
    start_ms: i64,
    end_ms: i64,
    source: MarkerSource,
    media_fingerprint: &str,
    group_fingerprint: &str,
    duration_ms: i64,
) -> Result<i64, rusqlite::Error> {
    let created_at = crate::clock::now_seconds();
    connection.execute(
        "INSERT INTO media_markers
             (media_key, marker_type, start_ms, end_ms, final_marker, source,
              media_fingerprint, group_fingerprint, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            media_key,
            kind.as_str(),
            start_ms,
            end_ms,
            i64::from(is_final(kind, end_ms, duration_ms)),
            source.as_str(),
            media_fingerprint,
            group_fingerprint,
            created_at
        ],
    )?;
    Ok(connection.last_insert_rowid())
}

pub(crate) const MARKER_SIDECAR_VERSION: u32 = 1;

/// The per-item marker record: `markers.json` inside the item's id-keyed
/// object directory. Markers are metadata of one item, addressed by the item
/// id, never by a filesystem path in a shared file.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct MarkerRecord {
    pub(crate) version: u32,
    #[serde(default)]
    pub(crate) markers: Vec<PortableMarker>,
    #[serde(default)]
    pub(crate) fingerprints: BTreeMap<String, MarkerFingerprint>,
}

impl Default for MarkerRecord {
    fn default() -> Self {
        Self {
            version: MARKER_RECORD_VERSION,
            markers: Vec::new(),
            fingerprints: BTreeMap::new(),
        }
    }
}

pub(crate) const MARKER_RECORD_VERSION: u32 = 1;

pub(crate) fn read_marker_record(path: &Path) -> Option<MarkerRecord> {
    let contents = std::fs::read_to_string(path).ok()?;
    let record: MarkerRecord = serde_json::from_str(&contents).ok()?;
    (record.version == MARKER_RECORD_VERSION).then_some(record)
}

pub(crate) fn write_marker_record(path: &Path, record: &MarkerRecord) -> Result<(), std::io::Error> {
    let _guard = marker_sidecar_lock();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let contents = serde_json::to_string_pretty(record).map_err(std::io::Error::other)?;
    let mut temporary = path.as_os_str().to_os_string();
    temporary.push(".tmp");
    std::fs::write(Path::new(&temporary), contents)?;
    std::fs::rename(Path::new(&temporary), path)
}

pub(crate) fn marker_fingerprint_from_record(
    path: &Path,
    kind: MarkerKind,
) -> Option<(String, String)> {
    let record = read_marker_record(path)?;
    record
        .fingerprints
        .get(kind.as_str())
        .map(|fingerprint| (fingerprint.media.clone(), fingerprint.group.clone()))
}

pub(crate) fn marker_record_has_kind(path: &Path, kind: MarkerKind) -> bool {
    read_marker_record(path).is_some_and(|record| {
        record
            .markers
            .iter()
            .any(|marker| marker.kind == kind)
    })
}

static MARKER_SIDECAR_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn marker_sidecar_lock() -> std::sync::MutexGuard<'static, ()> {
    MARKER_SIDECAR_LOCK
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct PortableMarker {
    #[serde(rename = "type")]
    pub(crate) kind: MarkerKind,
    #[serde(rename = "startTimeOffset")]
    pub(crate) start_ms: i64,
    #[serde(rename = "endTimeOffset")]
    pub(crate) end_ms: i64,
    #[serde(rename = "final", default, skip_serializing_if = "is_false")]
    pub(crate) final_marker: bool,
    #[serde(default = "detected_source")]
    pub(crate) source: String,
    #[serde(default, rename = "mediaFingerprint")]
    pub(crate) media_fingerprint: String,
    #[serde(default, rename = "groupFingerprint")]
    pub(crate) group_fingerprint: String,
}

fn detected_source() -> String {
    MarkerSource::Detected.as_str().to_owned()
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct MarkerFingerprint {
    #[serde(default, rename = "mediaFingerprint")]
    pub(crate) media: String,
    #[serde(default, rename = "groupFingerprint")]
    pub(crate) group: String,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct MarkerSidecarEntry {
    #[serde(default)]
    pub(crate) markers: Vec<PortableMarker>,
    #[serde(default)]
    pub(crate) fingerprints: BTreeMap<String, MarkerFingerprint>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct MarkerSidecar {
    pub(crate) version: u32,
    #[serde(default)]
    pub(crate) items: BTreeMap<String, MarkerSidecarEntry>,
}

impl Default for MarkerSidecar {
    fn default() -> Self {
        Self {
            version: MARKER_SIDECAR_VERSION,
            items: BTreeMap::new(),
        }
    }
}

pub(crate) fn read_marker_sidecar(path: &Path) -> Option<MarkerSidecar> {
    let contents = std::fs::read_to_string(path).ok()?;
    let sidecar: MarkerSidecar = serde_json::from_str(&contents).ok()?;
    (sidecar.version == MARKER_SIDECAR_VERSION).then_some(sidecar)
}

pub(crate) fn database_markers_for_sidecar(
    connection: &Connection,
    media_key: &str,
) -> Result<Vec<PortableMarker>, rusqlite::Error> {
    let mut statement = connection.prepare(
        "SELECT marker_type, start_ms, end_ms, final_marker, source,
                media_fingerprint, group_fingerprint
           FROM media_markers m
          WHERE media_key = ?1
            AND (m.source != 'introdb' OR NOT EXISTS (
                SELECT 1 FROM media_markers d
                 WHERE d.media_key = m.media_key
                   AND d.marker_type = m.marker_type
                   AND d.source = 'detected'))
          ORDER BY start_ms, marker_id",
    )?;
    let rows = statement.query_map([media_key], |row| {
        Ok(PortableMarker {
            kind: parse_marker_kind(&row.get::<_, String>(0)?),
            start_ms: row.get(1)?,
            end_ms: row.get(2)?,
            final_marker: row.get::<_, i64>(3)? != 0,
            source: row.get(4)?,
            media_fingerprint: row.get(5)?,
            group_fingerprint: row.get(6)?,
        })
    })?;
    rows.collect()
}

pub(crate) fn marker_fingerprint_map(
    connection: &Connection,
    media_key: &str,
) -> Result<BTreeMap<String, MarkerFingerprint>, rusqlite::Error> {
    let mut fingerprints = BTreeMap::new();
    for kind in [MarkerKind::Intro, MarkerKind::Credits] {
        if let Some((media, group)) = marker_fingerprints(connection, media_key, kind)? {
            fingerprints.insert(kind.as_str().to_owned(), MarkerFingerprint { media, group });
        }
    }
    Ok(fingerprints)
}

pub(crate) fn update_detected_marker_fingerprints(
    connection: &Connection,
    media_key: &str,
    kind: MarkerKind,
    media_fingerprint: &str,
    group_fingerprint: &str,
) -> Result<(), rusqlite::Error> {
    connection.execute(
        "UPDATE media_markers
            SET media_fingerprint = ?1, group_fingerprint = ?2
          WHERE media_key = ?3 AND marker_type = ?4 AND source = 'detected'",
        params![
            media_fingerprint,
            group_fingerprint,
            media_key,
            kind.as_str()
        ],
    )?;
    Ok(())
}

pub(crate) fn replace_markers_from_sidecar(
    connection: &Connection,
    media_key: &str,
    markers: &[PortableMarker],
) -> Result<(), rusqlite::Error> {
    let transaction = connection.unchecked_transaction()?;
    transaction.execute(
        "DELETE FROM media_markers WHERE media_key = ?1",
        [media_key],
    )?;
    for marker in markers {
        let created_at = crate::clock::now_seconds();
        transaction.execute(
            "INSERT INTO media_markers
                 (media_key, marker_type, start_ms, end_ms, final_marker, source,
                  media_fingerprint, group_fingerprint, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                media_key,
                marker.kind.as_str(),
                marker.start_ms,
                marker.end_ms,
                i64::from(marker.final_marker),
                MarkerSource::from_str(&marker.source).as_str(),
                marker.media_fingerprint,
                marker.group_fingerprint,
                created_at
            ],
        )?;
    }
    transaction.commit()
}

pub(crate) fn write_marker_sidecar_snapshot(
    path: &Path,
    sidecar: &MarkerSidecar,
) -> Result<(), std::io::Error> {
    let _guard = marker_sidecar_lock();
    write_marker_sidecar(path, sidecar)
}

fn write_marker_sidecar(path: &Path, sidecar: &MarkerSidecar) -> Result<(), std::io::Error> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let contents = serde_json::to_string_pretty(sidecar).map_err(std::io::Error::other)?;
    let mut temporary = path.as_os_str().to_os_string();
    temporary.push(".tmp");
    std::fs::write(Path::new(&temporary), contents)?;
    std::fs::rename(Path::new(&temporary), path)
}

fn is_final(kind: MarkerKind, end_ms: i64, duration_ms: i64) -> bool {
    kind == MarkerKind::Credits && duration_ms > 0 && end_ms >= duration_ms.saturating_sub(1_000)
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct DetectedRange {
    pub(crate) start_ms: i64,
    pub(crate) end_ms: i64,
}

pub(crate) fn detection_threshold(value: Option<f64>) -> f64 {
    value
        .filter(|value| value.is_finite() && *value > 0.0)
        .unwrap_or(DEFAULT_THRESHOLD)
        .clamp(0.001, MAX_DISTANCE)
}

#[derive(Clone, Debug)]
pub(crate) struct WindowFingerprint {
    pub(crate) frames: Vec<u32>,
    pub(crate) window_start_ms: i64,
    pub(crate) duration_ms: i64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FingerprintMatch {
    pub(crate) start_ms: i64,
    pub(crate) end_ms: i64,
    pub(crate) score: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct EpisodeAudioWindow {
    pub(crate) episode_label: String,
    pub(crate) window: WindowFingerprint,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum SlotState {
    Built,
    Pending,
    Refuted,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct FingerprintSlot {
    pub(crate) state: SlotState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) frames: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) source_episode: Option<String>,
    #[serde(default)]
    pub(crate) score: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) inherited_from: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) built_from: Vec<String>,
    #[serde(default)]
    pub(crate) failures: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) failed_episodes: Vec<String>,
    /// Episodes this built fingerprint did not match, keyed by episode label
    /// with the episode's media group fingerprint. A later scan skips
    /// re-decoding the window while the file is unchanged; the episode falls
    /// back to TheIntroDB instead.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) unmatched_episodes: BTreeMap<String, String>,
}

impl FingerprintSlot {
    pub(crate) fn built(frames: Vec<u32>, ms: i64, source_episode: String, score: f64, built_from: Vec<String>) -> Self {
        Self {
            state: SlotState::Built,
            frames: Some(encode_frames(&frames)),
            ms: Some(ms),
            source_episode: Some(source_episode),
            score,
            inherited_from: None,
            built_from,
            failures: 0,
            failed_episodes: Vec::new(),
            unmatched_episodes: BTreeMap::new(),
        }
    }

    pub(crate) fn inherited(slot: &FingerprintSlot, source_season: u32) -> Self {
        Self {
            state: SlotState::Built,
            frames: slot.frames.clone(),
            ms: slot.ms,
            source_episode: slot.source_episode.clone(),
            score: slot.score,
            inherited_from: Some(source_season),
            built_from: Vec::new(),
            failures: 0,
            failed_episodes: Vec::new(),
            unmatched_episodes: BTreeMap::new(),
        }
    }

    pub(crate) fn pending(failures: u32, failed_episodes: Vec<String>) -> Self {
        Self {
            state: SlotState::Pending,
            frames: None,
            ms: None,
            source_episode: None,
            score: 0.0,
            inherited_from: None,
            built_from: Vec::new(),
            failures,
            failed_episodes,
            unmatched_episodes: BTreeMap::new(),
        }
    }

    pub(crate) fn refuted(failures: u32, failed_episodes: Vec<String>) -> Self {
        Self {
            state: SlotState::Refuted,
            frames: None,
            ms: None,
            source_episode: None,
            score: 0.0,
            inherited_from: None,
            built_from: Vec::new(),
            failures,
            failed_episodes,
            unmatched_episodes: BTreeMap::new(),
        }
    }

    pub(crate) fn decoded_frames(&self) -> Option<Vec<u32>> {
        if self.state != SlotState::Built {
            return None;
        }
        decode_frames(self.frames.as_deref()?)
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct SeasonFingerprint {
    pub(crate) version: u32,
    pub(crate) config_id: u8,
    pub(crate) sample_rate: u32,
    pub(crate) item_ms: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) intro: Option<FingerprintSlot>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) credits: Option<FingerprintSlot>,
    #[serde(default)]
    pub(crate) updated_at: i64,
}

impl SeasonFingerprint {
    pub(crate) fn new() -> Self {
        let config = fingerprint_config();
        Self {
            version: SEASON_FINGERPRINT_VERSION,
            config_id: config.id(),
            sample_rate: config.sample_rate(),
            item_ms: f64::from(config.item_duration_in_seconds()) * 1000.0,
            intro: None,
            credits: None,
            updated_at: 0,
        }
    }

    pub(crate) fn is_compatible(&self) -> bool {
        self.version == SEASON_FINGERPRINT_VERSION
            && self.config_id == fingerprint_config_id()
            && self.sample_rate == fingerprint_config().sample_rate()
    }

    pub(crate) fn slot(&self, kind: MarkerKind) -> Option<&FingerprintSlot> {
        match kind {
            MarkerKind::Intro => self.intro.as_ref(),
            MarkerKind::Credits => self.credits.as_ref(),
        }
    }

    pub(crate) fn set_slot(&mut self, kind: MarkerKind, slot: Option<FingerprintSlot>) {
        match kind {
            MarkerKind::Intro => self.intro = slot,
            MarkerKind::Credits => self.credits = slot,
        }
    }

    pub(crate) fn has_slots(&self) -> bool {
        self.intro.is_some() || self.credits.is_some()
    }
}

pub(crate) fn season_fingerprint_id(record: &SeasonFingerprint) -> String {
    let mut stable = record.clone();
    stable.updated_at = 0;
    // Bookkeeping of episodes the fingerprint did not match is not part of
    // the fingerprint's identity: recording a miss must not invalidate every
    // other episode's detected markers.
    for slot in [stable.intro.as_mut(), stable.credits.as_mut()]
        .into_iter()
        .flatten()
    {
        slot.unmatched_episodes.clear();
    }
    let bytes = serde_json::to_vec(&stable).unwrap_or_default();
    format!("{:x}", Sha256::digest(&bytes))
}

pub(crate) fn fingerprint_config() -> Configuration {
    Configuration::preset_test2()
}

pub(crate) fn fingerprint_config_id() -> u8 {
    fingerprint_config().id()
}

pub(crate) fn encode_frames(frames: &[u32]) -> String {
    let mut bytes = Vec::with_capacity(frames.len() * 4);
    for frame in frames {
        bytes.extend_from_slice(&frame.to_le_bytes());
    }
    BASE64.encode(bytes)
}

pub(crate) fn decode_frames(encoded: &str) -> Option<Vec<u32>> {
    let bytes = BASE64.decode(encoded).ok()?;
    if bytes.len() % 4 != 0 {
        return None;
    }
    Some(
        bytes
            .chunks_exact(4)
            .map(|chunk| u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
            .collect(),
    )
}

fn frames_to_ms(index: usize, config: &Configuration) -> i64 {
    (index as f64 * f64::from(config.item_duration_in_seconds()) * 1000.0).round() as i64
}

pub(crate) fn frames_duration_ms(frames: usize) -> i64 {
    frames_to_ms(frames, &fingerprint_config())
}

/// Fingerprint a window of PCM samples (mono, at the config's sample rate)
/// directly, bypassing ffmpeg. Used by tests and by callers that already hold
/// decoded samples.
#[cfg(test)]
pub(crate) fn fingerprint_pcm(samples: &[i16]) -> Vec<u32> {
    let config = fingerprint_config();
    let mut printer = Fingerprinter::new(&config);
    if printer.start(config.sample_rate(), 1).is_err() {
        return Vec::new();
    }
    printer.consume(samples);
    printer.finish();
    printer.fingerprint().to_vec()
}

/// Match a built season slice against a full window fingerprint, returning the
/// time range of the recurring theme inside the window.
pub(crate) fn match_slot_against_window(
    slot: &FingerprintSlot,
    window: &WindowFingerprint,
    max_distance: f64,
) -> Option<FingerprintMatch> {
    let slice_frames = slot.decoded_frames()?;
    if slice_frames.len() < 2 || window.frames.len() < 2 {
        return None;
    }
    let config = fingerprint_config();
    let item_seconds = f64::from(config.item_duration_in_seconds());
    let slice_len = slice_frames.len();
    let segments = match_fingerprints(&slice_frames, &window.frames, &config).ok()?;
    let mut best: Option<FingerprintMatch> = None;
    for segment in segments {
        if segment.score > max_distance {
            continue;
        }
        let duration_ms = (segment.items_count as f64 * item_seconds * 1000.0).round() as i64;
        if duration_ms < MIN_SEGMENT_MS {
            continue;
        }
        let matched_start = segment.offset1;
        let matched_end = (segment.offset1 + segment.items_count).min(slice_len);
        if matched_end <= matched_start {
            continue;
        }
        let coverage = (matched_end - matched_start) as f64 / slice_len as f64;
        if coverage < MIN_SLICE_COVERAGE {
            continue;
        }
        let start_ms = window
            .window_start_ms
            .saturating_add(frames_to_ms(segment.offset2, &config));
        let end_ms = window
            .window_start_ms
            .saturating_add(frames_to_ms(segment.offset2 + segment.items_count, &config))
            .min(window.duration_ms);
        if end_ms <= start_ms || end_ms - start_ms < MIN_SEGMENT_MS {
            continue;
        }
        let candidate = FingerprintMatch {
            start_ms,
            end_ms,
            score: segment.score,
        };
        let better = match &best {
            None => true,
            Some(current) => {
                candidate.score < current.score
                    || (candidate.score == current.score
                        && (candidate.end_ms - candidate.start_ms)
                            > (current.end_ms - current.start_ms))
            }
        };
        if better {
            best = Some(candidate);
        }
    }
    best
}

/// Pick the best recurring segment shared by at least two episode windows and
/// slice it out of the source window's fingerprint.
pub(crate) fn build_slot_frames(
    episodes: &[EpisodeAudioWindow],
    kind: MarkerKind,
    max_distance: f64,
) -> Option<(Vec<u32>, String, f64)> {
    if episodes.len() < 2 {
        return None;
    }
    let config = fingerprint_config();
    let item_seconds = f64::from(config.item_duration_in_seconds());
    let mut budget = DetectionBudget::new();
    // (score, items_count, position, source index, slice offset, slice len, label)
    let mut best: Option<(f64, usize, usize, usize, usize, usize, String)> = None;
    for first in 0..episodes.len() {
        for second in (first + 1)..episodes.len() {
            budget.check();
            let Ok(segments) = match_fingerprints(
                &episodes[first].window.frames,
                &episodes[second].window.frames,
                &config,
            ) else {
                continue;
            };
            for segment in segments {
                if segment.score > max_distance {
                    continue;
                }
                let duration_ms = (segment.items_count as f64 * item_seconds * 1000.0).round() as i64;
                if duration_ms < MIN_SEGMENT_MS {
                    continue;
                }
                let position = match kind {
                    MarkerKind::Intro => segment.offset2,
                    MarkerKind::Credits => usize::MAX - (segment.offset2 + segment.items_count),
                };
                let better = match &best {
                    None => true,
                    Some((score, best_count, best_position, _, _, _, _)) => {
                        segment.score < *score
                            || (segment.score == *score && segment.items_count > *best_count)
                            || (segment.score == *score
                                && segment.items_count == *best_count
                                && position < *best_position)
                    }
                };
                if better {
                    best = Some((
                        segment.score,
                        segment.items_count,
                        position,
                        first,
                        segment.offset1,
                        segment.items_count,
                        episodes[first].episode_label.clone(),
                    ));
                }
            }
        }
    }
    let (score, _, _, index, offset1, items_count, label) = best?;
    let frames = &episodes[index].window.frames;
    let end = (offset1 + items_count).min(frames.len());
    if end <= offset1 {
        return None;
    }
    Some((frames[offset1..end].to_vec(), label, score))
}

struct LowPriorityGuard {
    restore: Box<dyn Fn()>,
}

impl Drop for LowPriorityGuard {
    fn drop(&mut self) {
        (self.restore)();
    }
}

/// Lower the current thread's scheduling priority for the duration of a
/// CPU-bound marker-detection step. macOS can mark a single thread as
/// background work; Linux `nice`s the calling thread by its TID so detection
/// does not lower the priority of playback or other server threads. The guard
/// restores the prior priority before a pooled blocking thread is reused.
fn lower_current_thread_priority() -> LowPriorityGuard {
    #[cfg(target_os = "macos")]
    let restore: Box<dyn Fn()> = {
        unsafe {
            libc::setpriority(libc::PRIO_DARWIN_THREAD, 0, libc::PRIO_DARWIN_BG);
        }
        Box::new(|| unsafe {
            libc::setpriority(libc::PRIO_DARWIN_THREAD, 0, 0);
        })
    };
    #[cfg(target_os = "linux")]
    let restore: Box<dyn Fn()> = {
        let thread_id = unsafe { libc::syscall(libc::SYS_gettid) };
        if thread_id < 0 {
            Box::new(|| {})
        } else {
            let thread_id = thread_id as libc::id_t;
            let previous = unsafe { libc::getpriority(libc::PRIO_PROCESS, thread_id) };
            unsafe {
                libc::setpriority(libc::PRIO_PROCESS, thread_id, DETECTION_NICE);
            }
            let previous = if previous >= 0 { previous } else { 0 };
            Box::new(move || unsafe {
                libc::setpriority(libc::PRIO_PROCESS, thread_id, previous);
            })
        }
    };
    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "linux")))]
    let restore: Box<dyn Fn()> = {
        let previous = unsafe { libc::getpriority(libc::PRIO_PROCESS, 0) };
        unsafe {
            libc::setpriority(libc::PRIO_PROCESS, 0, DETECTION_NICE);
        }
        let previous = if previous >= 0 { previous } else { 0 };
        Box::new(move || unsafe {
            libc::setpriority(libc::PRIO_PROCESS, 0, previous);
        })
    };
    #[cfg(not(unix))]
    let restore: Box<dyn Fn()> = Box::new(|| {});
    LowPriorityGuard { restore }
}

/// Cooperatively gives the scheduler a break during long correlation loops.
/// Scheduling priority alone still lets an isolated detection task occupy a
/// whole core, so these pauses bound its duty cycle without changing results.
#[derive(Debug)]
struct DetectionBudget {
    last_pause: Instant,
}

impl DetectionBudget {
    fn new() -> Self {
        Self {
            last_pause: Instant::now(),
        }
    }

    fn check(&mut self) {
        if self.last_pause.elapsed() < DETECTION_WORK_SLICE {
            return;
        }
        std::thread::sleep(DETECTION_PAUSE);
        self.last_pause = Instant::now();
    }
}

pub(crate) async fn run_low_priority<F, T>(task: F) -> Result<T, String>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    tokio::task::spawn_blocking(move || {
        let _guard = lower_current_thread_priority();
        task()
    })
    .await
    .map_err(|error| format!("marker detection task failed: {error}"))
}

pub(crate) async fn fingerprint_audio_window(
    path: &std::path::Path,
    kind: MarkerKind,
    duration_ms: Option<i64>,
) -> Result<WindowFingerprint, String> {
    let path = path.to_path_buf();
    run_low_priority(move || fingerprint_audio_window_blocking(&path, kind, duration_ms)).await?
}

fn fingerprint_audio_window_blocking(
    path: &std::path::Path,
    kind: MarkerKind,
    duration_ms: Option<i64>,
) -> Result<WindowFingerprint, String> {
    let started = Instant::now();
    let config = fingerprint_config();
    let sample_rate = config.sample_rate();
    let window_ms = SEARCH_WINDOW.as_millis() as i64;
    let window_start_ms = match kind {
        MarkerKind::Intro => 0,
        MarkerKind::Credits => duration_ms
            .unwrap_or(window_ms)
            .saturating_sub(window_ms)
            .max(0),
    };
    let window_seconds = (window_ms as f64) / 1000.0;
    let start_seconds = (window_start_ms as f64) / 1000.0;
    let ffmpeg = std::env::var("HARBINGER_FFMPEG").unwrap_or_else(|_| "ffmpeg".to_owned());
    tracing::info!(tag = "mark",
        marker_type = kind.as_str(),
        path = %path.display(),
        ffmpeg = %ffmpeg,
        threads = 1,
        nice = DETECTION_NICE,
        window_ms,
        window_start_ms,
        duration_ms = duration_ms.unwrap_or(-1),
        "starting ffmpeg audio window decode for fingerprinting"
    );

    let mut command = std::process::Command::new(&ffmpeg);
    command
        .arg("-nostdin")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-threads")
        .arg("1")
        .arg("-ss")
        .arg(start_seconds.to_string())
        .arg("-i")
        .arg(path)
        .arg("-t")
        .arg(window_seconds.to_string())
        .arg("-map")
        .arg("0:a:0")
        .arg("-vn")
        .arg("-ac")
        .arg("1")
        .arg("-ar")
        .arg(sample_rate.to_string())
        .arg("-f")
        .arg("s16le")
        .arg("-c:a")
        .arg("pcm_s16le")
        .arg("pipe:1")
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .stdout(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            command.pre_exec(|| {
                libc::setpriority(libc::PRIO_PROCESS, 0, DETECTION_NICE);
                Ok(())
            });
        }
    }
    let mut child = command
        .spawn()
        .map_err(|error| format!("could not start ffmpeg audio decoder: {error}"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "ffmpeg audio stdout was not piped".to_owned())?;
    let stderr = child.stderr.take();
    let stderr_reader = std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(mut stderr) = stderr {
            let _ = stderr.read_to_string(&mut text);
        }
        text
    });
    let mut printer = Fingerprinter::new(&config);
    printer
        .start(sample_rate, 1)
        .map_err(|error| format!("could not start chromaprint fingerprinter: {error:?}"))?;
    let mut reader = std::io::BufReader::new(stdout);
    let mut buffer = vec![0u8; 64 * 1024];
    let mut carry: Option<u8> = None;
    let mut budget = DetectionBudget::new();
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|error| format!("could not read ffmpeg audio output: {error}"))?;
        if read == 0 {
            break;
        }
        budget.check();
        let mut bytes = &buffer[..read];
        let mut samples: Vec<i16> = Vec::with_capacity(bytes.len() / 2 + 1);
        if let Some(previous) = carry.take() {
            samples.push(i16::from_le_bytes([previous, bytes[0]]));
            bytes = &bytes[1..];
        }
        let mut pairs = bytes.chunks_exact(2);
        for pair in &mut pairs {
            samples.push(i16::from_le_bytes([pair[0], pair[1]]));
        }
        if let Some(&last) = pairs.remainder().first() {
            carry = Some(last);
        }
        printer.consume(&samples);
    }
    printer.finish();
    let frames = printer.fingerprint().to_vec();
    let status = child
        .wait()
        .map_err(|error| format!("could not wait for ffmpeg audio decoder: {error}"))?;
    let stderr_text = stderr_reader.join().unwrap_or_default().trim().to_owned();
    if !status.success() {
        return Err(if stderr_text.is_empty() {
            "ffmpeg could not decode the audio stream".to_owned()
        } else {
            format!("ffmpeg could not decode the audio stream: {stderr_text}")
        });
    }
    if frames.is_empty() {
        return Err("audio window is too short for marker detection".to_owned());
    }
    tracing::info!(tag = "mark",
        marker_type = kind.as_str(),
        path = %path.display(),
        elapsed_ms = started.elapsed().as_millis(),
        frames = frames.len(),
        "ffmpeg audio window fingerprint finished"
    );
    Ok(WindowFingerprint {
        frames,
        window_start_ms,
        duration_ms: duration_ms.unwrap_or(i64::MAX),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detected_markers_take_priority_over_introdb_fallback() {
        let db = Connection::open_in_memory().unwrap();
        ensure_marker_schema(&db).unwrap();
        let fallback = DetectedRange {
            start_ms: 1_000,
            end_ms: 20_000,
        };
        replace_introdb_markers(
            &db,
            "media",
            MarkerKind::Intro,
            Some(&fallback),
            "media-fp",
            "group-fp",
            60_000,
        )
        .unwrap();
        let markers = markers_for_media(&db, "media").unwrap();
        assert_eq!(markers.len(), 1);
        assert_eq!(markers[0].start_ms, 1_000);

        let detected = DetectedRange {
            start_ms: 2_000,
            end_ms: 19_000,
        };
        replace_detected_markers(
            &db,
            "media",
            MarkerKind::Intro,
            Some(&detected),
            "media-fp",
            "group-fp",
            60_000,
        )
        .unwrap();
        let markers = markers_for_media(&db, "media").unwrap();
        assert_eq!(markers.len(), 1);
        assert_eq!(markers[0].start_ms, 2_000);
    }

    #[test]
    fn marker_json_uses_plex_field_names() {
        let marker = SkipMarker {
            id: 7,
            kind: MarkerKind::Credits,
            start_ms: 1_000,
            end_ms: 2_000,
            final_marker: true,
            source: MarkerSource::IntroDb.as_str().to_owned(),
        };
        let json = serde_json::to_value(&marker).unwrap();
        assert_eq!(json["type"], "credits");
        assert_eq!(json["startTimeOffset"], 1_000);
        assert_eq!(json["endTimeOffset"], 2_000);
        assert_eq!(json["final"], true);
        assert!(json.get("source").is_none());
    }

    #[tokio::test]
    async fn low_priority_detection_task_returns_its_result() {
        assert_eq!(run_low_priority(|| 6 * 7).await.unwrap(), 42);
    }

    #[test]
    fn detection_budget_pauses_after_a_work_slice() {
        let mut budget = DetectionBudget {
            last_pause: Instant::now() - DETECTION_WORK_SLICE,
        };
        let started = Instant::now();
        budget.check();
        assert!(started.elapsed() >= DETECTION_PAUSE.saturating_sub(Duration::from_millis(1)));
    }

    #[test]
    fn threshold_is_clamped() {
        assert_eq!(detection_threshold(None), MATCH_DISTANCE);
        assert_eq!(detection_threshold(Some(-1.0)), MATCH_DISTANCE);
        assert_eq!(detection_threshold(Some(10.0)), MAX_DISTANCE);
        assert_eq!(detection_threshold(Some(99.0)), MAX_DISTANCE);
        assert_eq!(detection_threshold(Some(4.0)), 4.0);
    }

    #[test]
    fn frames_round_trip_through_base64() {
        let frames = vec![0u32, 3_125_461_905, u32::MAX, 1];
        let encoded = encode_frames(&frames);
        assert_eq!(decode_frames(&encoded), Some(frames));
        assert_eq!(decode_frames(""), Some(Vec::new()));
        assert_eq!(decode_frames("%%%"), None);
    }

    #[test]
    fn season_fingerprint_slots_round_trip_and_identify_contents() {
        let mut record = SeasonFingerprint::new();
        assert!(record.is_compatible());
        assert!(!record.has_slots());
        record.set_slot(
            MarkerKind::Intro,
            Some(FingerprintSlot::built(
                vec![1, 2, 3],
                18_000,
                "S01E02".to_owned(),
                1.5,
                vec!["S01E01".to_owned(), "S01E02".to_owned()],
            )),
        );
        record.set_slot(
            MarkerKind::Credits,
            Some(FingerprintSlot::pending(1, vec!["S02E01".to_owned()])),
        );
        let encoded = serde_json::to_string(&record).unwrap();
        let decoded: SeasonFingerprint = serde_json::from_str(&encoded).unwrap();
        assert!(decoded.is_compatible());
        let intro = decoded.slot(MarkerKind::Intro).unwrap();
        assert_eq!(intro.state, SlotState::Built);
        assert_eq!(intro.decoded_frames(), Some(vec![1, 2, 3]));
        assert_eq!(intro.built_from.len(), 2);
        let credits = decoded.slot(MarkerKind::Credits).unwrap();
        assert_eq!(credits.state, SlotState::Pending);
        assert_eq!(credits.failures, 1);
        assert_eq!(credits.failed_episodes, vec!["S02E01"]);
        assert_eq!(credits.decoded_frames(), None);

        let mut inherited = SeasonFingerprint::new();
        inherited.set_slot(
            MarkerKind::Intro,
            Some(FingerprintSlot::inherited(intro, 4)),
        );
        let inherited_intro = inherited.slot(MarkerKind::Intro).unwrap();
        assert_eq!(inherited_intro.inherited_from, Some(4));
        assert_eq!(inherited_intro.decoded_frames(), Some(vec![1, 2, 3]));

        let id_one = season_fingerprint_id(&record);
        record.updated_at = 123;
        assert_eq!(season_fingerprint_id(&record), id_one);
        // Recording a missed episode is bookkeeping, not fingerprint identity:
        // it must not invalidate every matched episode's markers.
        record
            .intro
            .as_mut()
            .unwrap()
            .unmatched_episodes
            .insert("S01E03".to_owned(), "episode-group".to_owned());
        assert_eq!(season_fingerprint_id(&record), id_one);
        record.set_slot(
            MarkerKind::Credits,
            Some(FingerprintSlot::refuted(3, vec!["S02E01".to_owned()])),
        );
        assert_ne!(season_fingerprint_id(&record), id_one);
    }

    /// Deterministic synthetic melody: a sequence of short sine notes. It has
    /// enough harmonic variation for chromaprint to fingerprint, and it is
    /// fully reproducible so tests never depend on external audio files.
    fn melody(seed: u64, milliseconds: usize) -> Vec<i16> {
        let config = fingerprint_config();
        let rate = config.sample_rate() as usize;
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
            let sample = (phase.sin() * 9_000.0 + (phase * 2.0).sin() * 1_500.0) as i16;
            out.push(sample);
            remaining -= 1;
        }
        out
    }

    fn window_from_samples(samples: &[i16], window_start_ms: i64, duration_ms: i64) -> WindowFingerprint {
        WindowFingerprint {
            frames: fingerprint_pcm(samples),
            window_start_ms,
            duration_ms,
        }
    }

    #[test]
    fn builds_a_theme_slice_and_matches_it_in_another_episode() {
        let intro = melody(11, 18_000);
        let mut first = melody(1, 4_000);
        first.extend_from_slice(&intro);
        first.extend_from_slice(&melody(2, 4_000));
        let mut second = melody(3, 7_000);
        second.extend_from_slice(&intro);
        second.extend_from_slice(&melody(4, 3_000));

        let episodes = vec![
            EpisodeAudioWindow {
                episode_label: "S01E01".to_owned(),
                window: window_from_samples(&first, 0, 26_000),
            },
            EpisodeAudioWindow {
                episode_label: "S01E02".to_owned(),
                window: window_from_samples(&second, 0, 28_000),
            },
        ];
        let (frames, source, score) =
            build_slot_frames(&episodes, MarkerKind::Intro, MATCH_DISTANCE).unwrap();
        assert!(!frames.is_empty());
        assert_eq!(source, "S01E01");
        assert!(score <= MATCH_DISTANCE, "shared theme score {score}");
        let ms = (frames.len() as f64 * f64::from(fingerprint_config().item_duration_in_seconds()) * 1000.0).round() as i64;
        let slot = FingerprintSlot::built(frames, ms, source, score, vec!["S01E01".to_owned(), "S01E02".to_owned()]);

        let mut third = melody(5, 9_000);
        third.extend_from_slice(&intro);
        third.extend_from_slice(&melody(6, 5_000));
        let third_window = window_from_samples(&third, 0, 32_000);
        let found = match_slot_against_window(&slot, &third_window, MATCH_DISTANCE)
            .expect("theme was not found in the third episode");
        // Chromaprint aligns on smoothed item windows, so the segment starts a
        // few items (well under a second) before the exact audio boundary.
        assert!(
            (found.start_ms - 9_000).abs() <= 1_000,
            "intro started at {} instead of ~9000",
            found.start_ms
        );
        assert!(
            (found.end_ms - 27_000).abs() <= 2_000,
            "intro ended at {} instead of ~27000",
            found.end_ms
        );
        assert!(found.end_ms - found.start_ms >= 15_000);
    }

    #[test]
    fn unrelated_windows_do_not_produce_a_theme() {
        let first = window_from_samples(&melody(21, 22_000), 0, 22_000);
        let second = window_from_samples(&melody(22, 22_000), 0, 22_000);
        let episodes = vec![
            EpisodeAudioWindow {
                episode_label: "S01E01".to_owned(),
                window: first,
            },
            EpisodeAudioWindow {
                episode_label: "S01E02".to_owned(),
                window: second,
            },
        ];
        assert!(build_slot_frames(&episodes, MarkerKind::Intro, MATCH_DISTANCE).is_none());
    }

    #[test]
    fn short_shared_runs_are_not_a_theme() {
        let intro = melody(31, 5_000);
        let mut first = melody(32, 6_000);
        first.extend_from_slice(&intro);
        first.extend_from_slice(&melody(33, 6_000));
        let mut second = melody(34, 8_000);
        second.extend_from_slice(&intro);
        second.extend_from_slice(&melody(35, 4_000));
        let episodes = vec![
            EpisodeAudioWindow {
                episode_label: "S01E01".to_owned(),
                window: window_from_samples(&first, 0, 17_000),
            },
            EpisodeAudioWindow {
                episode_label: "S01E02".to_owned(),
                window: window_from_samples(&second, 0, 17_000),
            },
        ];
        assert!(build_slot_frames(&episodes, MarkerKind::Intro, MATCH_DISTANCE).is_none());
    }

    #[test]
    fn marker_record_round_trips_portable_markers() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!("hbgr-marker-record-{unique}"));
        // The record lives inside the item's id-keyed object directory, the
        // same layout media_store::object_dir produces.
        let path = directory.join("objects").join("AbC123X").join("markers.json");
        let markers = vec![
            PortableMarker {
                kind: MarkerKind::Intro,
                start_ms: 5_000,
                end_ms: 45_000,
                final_marker: false,
                source: MarkerSource::Detected.as_str().to_owned(),
                media_fingerprint: "media".to_owned(),
                group_fingerprint: "group".to_owned(),
            },
            PortableMarker {
                kind: MarkerKind::Credits,
                start_ms: 300_000,
                end_ms: 345_000,
                final_marker: true,
                source: MarkerSource::User.as_str().to_owned(),
                media_fingerprint: String::new(),
                group_fingerprint: String::new(),
            },
        ];
        let mut fingerprints = BTreeMap::new();
        fingerprints.insert(
            MarkerKind::Intro.as_str().to_owned(),
            MarkerFingerprint {
                media: "media".to_owned(),
                group: "group".to_owned(),
            },
        );
        fingerprints.insert(
            MarkerKind::Credits.as_str().to_owned(),
            MarkerFingerprint {
                media: "media-2".to_owned(),
                group: "group-2".to_owned(),
            },
        );
        let record = MarkerRecord {
            version: MARKER_RECORD_VERSION,
            markers: markers.clone(),
            fingerprints,
        };

        write_marker_record(&path, &record).unwrap();
        assert_eq!(read_marker_record(&path).unwrap(), record);
        assert!(marker_record_has_kind(&path, MarkerKind::Intro));
        assert!(marker_record_has_kind(&path, MarkerKind::Credits));
        assert_eq!(
            marker_fingerprint_from_record(&path, MarkerKind::Credits),
            Some(("media-2".to_owned(), "group-2".to_owned()))
        );

        let connection = Connection::open_in_memory().unwrap();
        ensure_marker_schema(&connection).unwrap();
        replace_markers_from_sidecar(&connection, "1-1", &markers).unwrap();
        assert_eq!(
            database_markers_for_sidecar(&connection, "1-1").unwrap(),
            markers
        );
        assert_eq!(markers_for_media(&connection, "1-1").unwrap().len(), 2);
        assert_eq!(
            marker_fingerprint_map(&connection, "1-1")
                .unwrap()
                .get(MarkerKind::Intro.as_str())
                .map(|fingerprint| fingerprint.media.as_str()),
            Some("media")
        );

        std::fs::remove_dir_all(directory).unwrap();
    }
}
