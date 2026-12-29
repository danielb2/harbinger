// Normalized metadata records for TV libraries.
//
// One `ShowRecord` per show folder is the single source of truth for the
// series: identity, overall info, per-season descriptions, and the canonical
// episode list (title, overview, air date, runtime). One `EpisodeRecord` per
// indexed episode holds only file-scoped facts: probe `technical` data, user
// overrides of canonical fields, and the episode-level match confirmation.
// Episodes reference their show through `show_id`.
//
// The same record types are serialized in both storage modes
// (@rules.harbinger.media_sidecars_portable / config_storage_read_only):
//
// - media mode: `<show dir>/.hbgr/show.json` and the existing per-episode
//   `.hbgr/episodes/sXXEYY.json` beside the media;
// - config mode: the sharded config data tree (`config/data/<shard>/<id>/`),
//   reusing the `media_store` object machinery.
//
// Old-format sidecars are never read (re-scan repopulates records;
// @rules.harbinger.no_legacy_without_confirmation).

use std::{
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

use serde::{Deserialize, Serialize};

use super::{database_media_key, markers, tv_episode_info, AppState, Media};
use crate::media_store::{object_dir, short_id};

/// Schema version written into every record. A file without a matching
/// version is not a record and is ignored (never migrated in place).
pub(crate) const RECORD_VERSION: u32 = 1;

/// A genre as TMDB identifies it: both the id (related-hub genre tokens and
/// Plex Genre-tag fallbacks read it) and the display name.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub(crate) struct ShowGenre {
    pub id: Option<i64>,
    pub name: String,
}

/// A season's own info, carried by the show record so a season description
/// never needs a sidecar of its own.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub(crate) struct SeasonRecord {
    pub number: u32,
    #[serde(default)]
    pub overview: String,
    #[serde(default)]
    pub air_date: Option<String>,
    #[serde(default)]
    pub episode_count: u32,
    /// The season poster TMDB returned; the media-mode cover download uses it
    /// without a second request.
    #[serde(default)]
    pub poster_path: Option<String>,
    /// The season details were requested from TMDB. A requested-but-empty
    /// season still counts as fetched so routine scans stop retrying it.
    #[serde(default)]
    pub fetched: bool,
    /// The season response's complete episode list is stored on the show
    /// record, so it is never re-requested only to fill episode facts. Older
    /// records without this flag get one backfill request per season.
    #[serde(default)]
    pub episodes_complete: bool,
    /// Skip-detection theme fingerprints for this season (intro and credits
    /// music). Lives in the show record so the season's fingerprints travel
    /// with the show, survive scan/refresh read-modify-write cycles, and stay
    /// portable in both storage modes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<markers::SeasonFingerprint>,
}

/// One canonical episode of the series, stored once in the show record no
/// matter how many files represent it (@rules.harbinger.no_doubles).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub(crate) struct EpisodeFact {
    pub season: u32,
    pub number: u32,
    #[serde(default)]
    pub number_end: Option<u32>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub overview: Option<String>,
    #[serde(default)]
    pub air_date: Option<String>,
    #[serde(default)]
    pub runtime: Option<u64>,
    /// The episode details were requested from TMDB.
    #[serde(default)]
    pub fetched: bool,
    /// TMDB answered 404 for this episode; the lookup is not repeated.
    #[serde(default)]
    pub not_found: bool,
    /// The still TMDB returned for this episode. `None` after a fetch means
    /// TMDB has no still, so a scan never re-requests it for the artwork.
    #[serde(default)]
    pub still_path: Option<String>,
    /// Ids of the media files representing this episode.
    #[serde(default)]
    pub files: Vec<String>,
}

/// The show-level record: one per show folder.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub(crate) struct ShowRecord {
    pub version: u32,
    pub show_id: String,
    #[serde(default)]
    pub tmdb_id: Option<i64>,
    pub title: String,
    #[serde(default)]
    pub original_title: Option<String>,
    #[serde(default)]
    pub overview: String,
    #[serde(default)]
    pub genres: Vec<ShowGenre>,
    #[serde(default)]
    pub networks: Vec<String>,
    #[serde(default)]
    pub first_air_date: Option<String>,
    #[serde(default)]
    pub last_air_date: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub rating: Option<f64>,
    /// The US (or first) TMDB content rating, as the details panel shows it.
    #[serde(default)]
    pub content_rating: Option<String>,
    #[serde(default)]
    pub number_of_seasons: Option<i64>,
    #[serde(default)]
    pub number_of_episodes: Option<i64>,
    /// TMDB image paths for the show artwork; the record owns them so the
    /// artwork refresh never needs the original provider payload.
    #[serde(default)]
    pub poster_path: Option<String>,
    #[serde(default)]
    pub backdrop_path: Option<String>,
    #[serde(default)]
    pub seasons: Vec<SeasonRecord>,
    #[serde(default)]
    pub episodes: Vec<EpisodeFact>,
}

/// User-edited deviations from the canonical episode facts. Absent fields
/// keep the show record's canonical value.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub(crate) struct EpisodeOverrides {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overview: Option<String>,
}

/// The file-scoped record: one per indexed episode.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub(crate) struct EpisodeRecord {
    pub version: u32,
    pub show_id: String,
    pub season: u32,
    pub number: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub overrides: Option<EpisodeOverrides>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub technical: Option<serde_json::Value>,
}

impl ShowRecord {
    /// A record is only a record when it declares the current schema
    /// version; anything else is ignored rather than migrated.
    pub(crate) fn parse(contents: &[u8]) -> Option<ShowRecord> {
        let record: ShowRecord = serde_json::from_slice(contents).ok()?;
        (record.version == RECORD_VERSION).then_some(record)
    }
}

impl EpisodeRecord {
    pub(crate) fn parse(contents: &[u8]) -> Option<EpisodeRecord> {
        let record: EpisodeRecord = serde_json::from_slice(contents).ok()?;
        (record.version == RECORD_VERSION).then_some(record)
    }
}

impl ShowRecord {
    /// A fresh, unmatched record for one show folder.
    pub(crate) fn new(show_id: String, title: String) -> ShowRecord {
        ShowRecord {
            version: RECORD_VERSION,
            show_id,
            tmdb_id: None,
            title,
            original_title: None,
            overview: String::new(),
            genres: Vec::new(),
            networks: Vec::new(),
            first_air_date: None,
            last_air_date: None,
            status: None,
            rating: None,
            content_rating: None,
            number_of_seasons: None,
            number_of_episodes: None,
            poster_path: None,
            backdrop_path: None,
            seasons: Vec::new(),
            episodes: Vec::new(),
        }
    }

    pub(crate) fn episode(&self, season: u32, number: u32) -> Option<&EpisodeFact> {
        self.episodes
            .iter()
            .find(|fact| fact.season == season && fact.number == number)
    }

    /// The canonical fact for one episode, created when the scan first sees
    /// the file so facts never disappear on a re-scan.
    pub(crate) fn ensure_episode(&mut self, season: u32, number: u32) -> &mut EpisodeFact {
        if let Some(index) = self
            .episodes
            .iter()
            .position(|fact| fact.season == season && fact.number == number)
        {
            return &mut self.episodes[index];
        }
        self.episodes.push(EpisodeFact {
            season,
            number,
            number_end: None,
            title: None,
            overview: None,
            air_date: None,
            runtime: None,
            fetched: false,
            not_found: false,
            still_path: None,
            files: Vec::new(),
        });
        self.episodes
            .last_mut()
            .expect("episode fact was just pushed")
    }

    pub(crate) fn season_record(&self, number: u32) -> Option<&SeasonRecord> {
        self.seasons.iter().find(|season| season.number == number)
    }

    pub(crate) fn ensure_season(&mut self, number: u32) -> &mut SeasonRecord {
        if let Some(index) = self
            .seasons
            .iter()
            .position(|season| season.number == number)
        {
            return &mut self.seasons[index];
        }
        self.seasons.push(SeasonRecord {
            number,
            ..SeasonRecord::default()
        });
        self.seasons.last_mut().expect("season was just pushed")
    }

    /// Apply a TMDB show-details payload to the record. Canonical provider
    /// facts land here once; episode/season files never carry echo copies.
    pub(crate) fn apply_tmdb_show(&mut self, metadata: &serde_json::Value) {
        if let Some(id) = metadata.get("id").and_then(serde_json::Value::as_i64) {
            self.tmdb_id = Some(id);
        }
        if let Some(name) = metadata.get("name").and_then(serde_json::Value::as_str) {
            if !name.is_empty() {
                self.title = name.to_owned();
            }
        }
        self.original_title = metadata
            .get("original_name")
            .and_then(serde_json::Value::as_str)
            .filter(|name| !name.is_empty())
            .map(str::to_owned);
        if let Some(overview) = metadata.get("overview").and_then(serde_json::Value::as_str) {
            if !overview.is_empty() {
                self.overview = overview.to_owned();
            }
        }
        if let Some(genres) = metadata.get("genres").and_then(serde_json::Value::as_array) {
            let genres = genres
                .iter()
                .filter_map(|genre| {
                    let name = genre.get("name").and_then(serde_json::Value::as_str)?;
                    Some(ShowGenre {
                        id: genre.get("id").and_then(serde_json::Value::as_i64),
                        name: name.to_owned(),
                    })
                })
                .collect::<Vec<_>>();
            if !genres.is_empty() {
                self.genres = genres;
            }
        }
        if let Some(networks) = metadata
            .get("networks")
            .and_then(serde_json::Value::as_array)
        {
            let networks = networks
                .iter()
                .filter_map(|network| {
                    network
                        .get("name")
                        .and_then(serde_json::Value::as_str)
                        .filter(|name| !name.is_empty())
                        .map(str::to_owned)
                })
                .collect::<Vec<_>>();
            if !networks.is_empty() {
                self.networks = networks;
            }
        }
        self.first_air_date = metadata
            .get("first_air_date")
            .and_then(serde_json::Value::as_str)
            .filter(|date| !date.is_empty())
            .map(str::to_owned);
        self.last_air_date = metadata
            .get("last_air_date")
            .and_then(serde_json::Value::as_str)
            .filter(|date| !date.is_empty())
            .map(str::to_owned);
        self.status = metadata
            .get("status")
            .and_then(serde_json::Value::as_str)
            .filter(|status| !status.is_empty())
            .map(str::to_owned);
        self.rating = metadata
            .get("vote_average")
            .and_then(serde_json::Value::as_f64)
            .filter(|rating| *rating > 0.0);
        self.number_of_seasons = metadata
            .get("number_of_seasons")
            .and_then(serde_json::Value::as_i64);
        self.number_of_episodes = metadata
            .get("number_of_episodes")
            .and_then(serde_json::Value::as_i64);
        self.poster_path = metadata
            .get("poster_path")
            .and_then(serde_json::Value::as_str)
            .filter(|path| !path.is_empty())
            .map(str::to_owned);
        self.backdrop_path = metadata
            .get("backdrop_path")
            .and_then(serde_json::Value::as_str)
            .filter(|path| !path.is_empty())
            .map(str::to_owned);
        if let Some(ratings) = metadata
            .get("content_ratings")
            .and_then(|ratings| ratings.get("results"))
            .and_then(serde_json::Value::as_array)
        {
            let rating = ratings
                .iter()
                .find(|rating| {
                    rating.get("iso_3166_1").and_then(serde_json::Value::as_str) == Some("US")
                })
                .or_else(|| ratings.first())
                .and_then(|rating| rating.get("rating"))
                .and_then(serde_json::Value::as_str)
                .filter(|rating| !rating.is_empty());
            if let Some(rating) = rating {
                self.content_rating = Some(rating.to_owned());
            }
        }
        // TMDB season summaries refresh the per-season facts without touching
        // the fetch state the scan tracks.
        if let Some(seasons) = metadata
            .get("seasons")
            .and_then(serde_json::Value::as_array)
        {
            for season in seasons {
                let Some(number) = season
                    .get("season_number")
                    .and_then(serde_json::Value::as_u64)
                    .map(|number| number as u32)
                else {
                    continue;
                };
                let record = self.ensure_season(number);
                if let Some(overview) = season.get("overview").and_then(serde_json::Value::as_str) {
                    record.overview = overview.to_owned();
                }
                if let Some(air_date) = season.get("air_date").and_then(serde_json::Value::as_str) {
                    record.air_date = Some(air_date.to_owned());
                }
                if let Some(count) = season
                    .get("episode_count")
                    .and_then(serde_json::Value::as_u64)
                {
                    record.episode_count = count as u32;
                }
            }
        }
    }

    /// The TMDB-shaped view of the record: the single conversion every
    /// metadata consumer (Plex responses, the details panel, the show page)
    /// reads through, so no consumer depends on storage layout (@rules.dry).
    pub(crate) fn to_metadata_json(&self) -> serde_json::Value {
        let mut json = serde_json::Map::new();
        if let Some(id) = self.tmdb_id {
            json.insert("id".to_owned(), serde_json::json!(id));
        }
        json.insert("name".to_owned(), serde_json::json!(self.title));
        if let Some(original) = &self.original_title {
            json.insert("original_name".to_owned(), serde_json::json!(original));
        }
        if !self.overview.is_empty() {
            json.insert("overview".to_owned(), serde_json::json!(self.overview));
        }
        if !self.genres.is_empty() {
            json.insert(
                "genres".to_owned(),
                serde_json::Value::Array(
                    self.genres
                        .iter()
                        .map(|genre| {
                            let mut entry = serde_json::Map::new();
                            if let Some(id) = genre.id {
                                entry.insert("id".to_owned(), serde_json::json!(id));
                            }
                            entry.insert("name".to_owned(), serde_json::json!(genre.name));
                            serde_json::Value::Object(entry)
                        })
                        .collect(),
                ),
            );
        }
        if !self.networks.is_empty() {
            json.insert(
                "networks".to_owned(),
                serde_json::Value::Array(
                    self.networks
                        .iter()
                        .map(|network| serde_json::json!({ "name": network }))
                        .collect(),
                ),
            );
        }
        if let Some(date) = &self.first_air_date {
            json.insert("first_air_date".to_owned(), serde_json::json!(date));
        }
        if let Some(date) = &self.last_air_date {
            json.insert("last_air_date".to_owned(), serde_json::json!(date));
            json.insert(
                "last_episode_to_air".to_owned(),
                serde_json::json!({ "air_date": date }),
            );
        }
        if let Some(status) = &self.status {
            json.insert("status".to_owned(), serde_json::json!(status));
        }
        if let Some(rating) = self.rating {
            json.insert("vote_average".to_owned(), serde_json::json!(rating));
        }
        if let Some(rating) = &self.content_rating {
            json.insert(
                "content_ratings".to_owned(),
                serde_json::json!({ "results": [{ "iso_3166_1": "US", "rating": rating }] }),
            );
        }
        if let Some(count) = self.number_of_seasons {
            json.insert("number_of_seasons".to_owned(), serde_json::json!(count));
        }
        if let Some(count) = self.number_of_episodes {
            json.insert("number_of_episodes".to_owned(), serde_json::json!(count));
        }
        if !self.seasons.is_empty() {
            json.insert(
                "seasons".to_owned(),
                serde_json::Value::Array(
                    self.seasons
                        .iter()
                        .map(|season| {
                            let mut entry = serde_json::Map::new();
                            entry.insert(
                                "season_number".to_owned(),
                                serde_json::json!(season.number),
                            );
                            if !season.overview.is_empty() {
                                entry.insert(
                                    "overview".to_owned(),
                                    serde_json::json!(season.overview),
                                );
                            }
                            if let Some(air_date) = &season.air_date {
                                entry.insert("air_date".to_owned(), serde_json::json!(air_date));
                            }
                            entry.insert(
                                "episode_count".to_owned(),
                                serde_json::json!(season.episode_count),
                            );
                            serde_json::Value::Object(entry)
                        })
                        .collect(),
                ),
            );
        }
        serde_json::Value::Object(json)
    }
}

/// The effective episode-facts object consumers read as
/// `mplex_episode_metadata`: the canonical fact with the file's user
/// overrides applied. One implementation for the Plex composite, the web
/// cards, the details panel, and the show page (@rules.dry).
pub(crate) fn episode_metadata_json(
    fact: &EpisodeFact,
    overrides: Option<&EpisodeOverrides>,
) -> serde_json::Value {
    let mut json = serde_json::Map::new();
    let title = overrides
        .and_then(|overrides| overrides.title.as_deref())
        .filter(|title| !title.is_empty())
        .map(str::to_owned)
        .or_else(|| fact.title.clone());
    if let Some(title) = title {
        json.insert("name".to_owned(), serde_json::json!(title));
    }
    let overview = overrides
        .and_then(|overrides| overrides.overview.as_deref())
        .filter(|overview| !overview.is_empty())
        .map(str::to_owned)
        .or_else(|| fact.overview.clone());
    if let Some(overview) = overview {
        json.insert("overview".to_owned(), serde_json::json!(overview));
    }
    if let Some(air_date) = &fact.air_date {
        json.insert("air_date".to_owned(), serde_json::json!(air_date));
    }
    if let Some(runtime) = fact.runtime {
        json.insert("runtime".to_owned(), serde_json::json!(runtime));
    }
    json.insert("episode_number".to_owned(), serde_json::json!(fact.number));
    json.insert("season_number".to_owned(), serde_json::json!(fact.season));
    if let Some(end) = fact.number_end {
        json.insert("episode_end".to_owned(), serde_json::json!(end));
    }
    serde_json::Value::Object(json)
}

/// The stable identity of a show: library section plus its folder relative to
/// the library root. The 7-char navigation id is derived from this key, so
/// the show page, cards, and records all agree on one id.
pub(crate) fn show_key(section: usize, show_relative: &Path) -> String {
    format!("{section}-{}", show_relative.to_string_lossy())
}

pub(crate) fn show_id_for(section: usize, show_relative: &Path) -> String {
    short_id(&show_key(section, show_relative))
}

/// The show folder owning an indexed episode: its top-level directory below
/// the library root, or the root itself for a flat TV library.
pub(crate) fn show_directory_for_media(root: &Path, media_path: &Path) -> Option<PathBuf> {
    super::tv_episode_show_directory(&root.to_path_buf(), media_path)
}

/// Read the show record for a show directory, given its library section and
/// the library root the show folder hangs off.
pub(crate) fn read_show_record(
    state: &AppState,
    section: usize,
    root: &Path,
    show_directory: &Path,
) -> Option<ShowRecord> {
    if !config_mode(state) {
        return read_media_show_record(show_directory);
    }
    let show_relative = show_directory.strip_prefix(root).ok()?;
    let record = show_record_path(state, section, root, show_directory)
        .and_then(|path| ShowRecord::parse(&std::fs::read(path).ok()?))?;
    debug_assert_eq!(record.show_id, show_id_for(section, show_relative));
    Some(record)
}

/// Location of a show's record in the active storage mode.
pub(crate) fn show_record_path(
    state: &AppState,
    section: usize,
    root: &Path,
    show_directory: &Path,
) -> Option<PathBuf> {
    if !config_mode(state) {
        return Some(media_show_record_path(show_directory));
    }
    let show_relative = show_directory.strip_prefix(root).ok()?;
    let config_dir = state.config_path.parent()?;
    Some(
        object_dir(
            config_dir,
            "config",
            Path::new(""),
            &show_key(section, show_relative),
        )
        .join("show.json"),
    )
}

static SHOW_RECORD_LOCK: OnceLock<Mutex<()>> = OnceLock::new();

fn show_record_lock() -> std::sync::MutexGuard<'static, ()> {
    SHOW_RECORD_LOCK
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn write_show_record_unlocked(path: &Path, record: &ShowRecord) -> std::io::Result<()> {
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory)?;
    }
    let contents = serde_json::to_vec_pretty(record).map_err(std::io::Error::other)?;
    let mut temporary = path.as_os_str().to_os_string();
    temporary.push(".tmp");
    std::fs::write(Path::new(&temporary), contents)?;
    std::fs::rename(Path::new(&temporary), path)
}

/// Media-mode location of the show record inside a show directory.
pub(crate) fn media_show_record_path(show_directory: &Path) -> PathBuf {
    show_directory.join(".hbgr").join("show.json")
}

pub(crate) fn read_media_show_record(show_directory: &Path) -> Option<ShowRecord> {
    ShowRecord::parse(&std::fs::read(media_show_record_path(show_directory)).ok()?)
}

/// Storage mode: config mode keeps every record in the config tree and must
/// never write into media folders (@rules.harbinger.config_storage_read_only).
pub(crate) fn config_mode(state: &AppState) -> bool {
    state
        .config
        .lock()
        .is_ok_and(|config| config.metadata_storage == "config")
}

/// Episode-record location for one media file, per storage mode. Media mode
/// keeps the existing per-episode `.hbgr/episodes/sXXEYY.json` beside the
/// media; config mode keeps the per-file record in the sharded config tree.
pub(crate) fn episode_record_path(
    state: &AppState,
    section: usize,
    root: &Path,
    media: &Media,
) -> Option<PathBuf> {
    let episode = tv_episode_info(&root.to_path_buf(), &media.path)?;
    if config_mode(state) {
        let media_key = database_media_key(section, &media.id);
        Some(super::config_metadata_sidecar_path(state, &media_key))
    } else {
        Some(media.path.parent()?.join(".hbgr/episodes").join(format!(
            "s{:02}e{:02}.json",
            episode.season, episode.episode
        )))
    }
}

pub(crate) fn read_episode_record(
    state: &AppState,
    section: usize,
    root: &Path,
    media: &Media,
) -> Option<EpisodeRecord> {
    let path = episode_record_path(state, section, root, media)?;
    EpisodeRecord::parse(&std::fs::read(path).ok()?)
}

pub(crate) fn write_show_record(
    state: &AppState,
    section: usize,
    root: &Path,
    show_directory: &Path,
    record: &ShowRecord,
) -> std::io::Result<()> {
    let path = show_record_path(state, section, root, show_directory)
        .ok_or_else(|| std::io::Error::other("missing show record path"))?;
    let _guard = show_record_lock();
    // Metadata writers never own skip-detection fingerprints, but they build
    // their copy of the show record from an earlier read. Merge the stored
    // fingerprints back under the lock so a scan or metadata refresh that
    // raced detection cannot erase them.
    let mut record = record.clone();
    if let Ok(bytes) = std::fs::read(&path) {
        if let Some(existing) = ShowRecord::parse(&bytes) {
            for season in &mut record.seasons {
                if let Some(stored) = existing
                    .season_record(season.number)
                    .and_then(|stored| stored.fingerprint.as_ref())
                {
                    season.fingerprint = Some(stored.clone());
                }
            }
            // A stale metadata copy that never saw a season detection created
            // must not drop that season's fingerprint (or entry) either.
            for stored in &existing.seasons {
                if stored.fingerprint.is_none() || record.season_record(stored.number).is_some() {
                    continue;
                }
                record.seasons.push(stored.clone());
            }
        }
    }
    let result = write_show_record_unlocked(&path, &record);
    if result.is_ok() {
        crate::plex::api::invalidate_section_metadata(state, section);
    }
    result
}

pub(crate) fn write_episode_record(
    state: &AppState,
    section: usize,
    root: &Path,
    media: &Media,
    record: &EpisodeRecord,
) -> std::io::Result<()> {
    let path = episode_record_path(state, section, root, media)
        .ok_or_else(|| std::io::Error::other("missing episode record path"))?;
    if let Some(directory) = path.parent() {
        std::fs::create_dir_all(directory)?;
    }
    let result = std::fs::write(path, serde_json::to_vec_pretty(record)?);
    if result.is_ok() {
        crate::plex::api::invalidate_section_metadata(state, section);
    }
    result
}

/// The season's skip-detection fingerprint from the show record. Reading the
/// record is the only way in: fingerprints live in `SeasonRecord.fingerprint`
/// so they travel with the show and survive scan/refresh read-modify-write
/// cycles (@rules.harbinger.media_sidecars_portable / config_storage_read_only,
/// which `write_show_record` already honors per storage mode).
pub(crate) fn read_season_fingerprint(
    state: &AppState,
    section: usize,
    root: &Path,
    show_directory: &Path,
    season: u32,
) -> Option<markers::SeasonFingerprint> {
    read_show_record(state, section, root, show_directory)
        .and_then(|record| {
            record
                .season_record(season)
                .and_then(|season| season.fingerprint.clone())
        })
        .filter(|fingerprint| fingerprint.is_compatible())
}

/// Write one season's fingerprint into the show record. The update runs under
/// the show-record lock against a fresh read so concurrent fingerprint writes
/// for different seasons of the same show cannot lose each other. A missing
/// record is created; an existing record that cannot be parsed is never
/// clobbered — the write fails instead so metadata is not silently discarded.
pub(crate) fn write_season_fingerprint(
    state: &AppState,
    section: usize,
    root: &Path,
    show_directory: &Path,
    show_title: &str,
    season: u32,
    fingerprint: &markers::SeasonFingerprint,
) -> std::io::Result<()> {
    let show_relative = show_directory
        .strip_prefix(root)
        .map_err(std::io::Error::other)?;
    let path = show_record_path(state, section, root, show_directory)
        .ok_or_else(|| std::io::Error::other("missing show record path"))?;
    let _guard = show_record_lock();
    let mut record = if path.exists() {
        let bytes = std::fs::read(&path)?;
        ShowRecord::parse(&bytes).ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "show record is unreadable; refusing to overwrite it",
            )
        })?
    } else {
        ShowRecord::new(show_id_for(section, show_relative), show_title.to_owned())
    };
    record.ensure_season(season).fingerprint = Some(fingerprint.clone());
    let result = write_show_record_unlocked(&path, &record);
    if result.is_ok() {
        crate::plex::api::invalidate_section_metadata(state, section);
    }
    result
}

/// Every season fingerprint stored for a show, ordered by season number, for
/// template matching. Seasons whose files are not on disk still contribute:
/// the show record outlives individual episodes.
pub(crate) fn season_fingerprints(
    state: &AppState,
    section: usize,
    root: &Path,
    show_directory: &Path,
) -> Vec<(u32, markers::SeasonFingerprint)> {
    let mut fingerprints = read_show_record(state, section, root, show_directory)
        .map(|record| {
            record
                .seasons
                .iter()
                .filter_map(|season| {
                    season
                        .fingerprint
                        .clone()
                        .filter(|fingerprint| fingerprint.is_compatible())
                        .map(|fingerprint| (season.number, fingerprint))
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    fingerprints.sort_by_key(|(season, _)| *season);
    fingerprints
}
