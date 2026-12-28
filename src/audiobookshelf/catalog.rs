use super::scanner::{self, BookFiles, ParsedBookPath};
use crate::catalog_cache::CatalogCache;
use crate::harbinger::{is_audiobook_library, is_hidden_path, AppState};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock,
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub(crate) const SERVER_VERSION: &str = "2.35.0";
const CATALOG_TTL: Duration = Duration::from_secs(60);

#[derive(Clone, Debug)]
pub(crate) struct AudioFile {
    pub(crate) index: usize,
    pub(crate) path: PathBuf,
    pub(crate) rel_path: String,
    pub(crate) title: String,
    pub(crate) mime: String,
    pub(crate) size: u64,
    pub(crate) modified_ms: i64,
    pub(crate) duration: f64,
    pub(crate) track_number: Option<u32>,
    pub(crate) disc_number: Option<u32>,
    /// Chapters embedded in this exact audio file, before any offsets for
    /// multi-file books are applied.
    pub(crate) chapters: Vec<BookChapter>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub(crate) struct BookChapter {
    pub(crate) id: usize,
    pub(crate) title: String,
    pub(crate) start: f64,
    pub(crate) end: f64,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct BookMetadata {
    pub(crate) title: Option<String>,
    pub(crate) subtitle: String,
    pub(crate) authors: Vec<String>,
    pub(crate) narrators: Vec<String>,
    pub(crate) series: Vec<String>,
    pub(crate) genres: Vec<String>,
    pub(crate) tags: Vec<String>,
    pub(crate) published_year: String,
    pub(crate) published_date: String,
    pub(crate) publisher: String,
    pub(crate) description: String,
    pub(crate) isbn: String,
    pub(crate) asin: String,
    pub(crate) language: String,
    pub(crate) explicit: bool,
    pub(crate) abridged: bool,
    pub(crate) cover: Option<String>,
    pub(crate) match_provider: Option<String>,
    pub(crate) match_provider_id: Option<String>,
    pub(crate) match_manual: bool,
    pub(crate) cover_kept: bool,
    pub(crate) chapters: Vec<BookChapter>,
}

#[derive(Clone, Debug)]
pub(crate) struct Item {
    pub(crate) id: String,
    pub(crate) library_id: String,
    pub(crate) folder_id: String,
    pub(crate) path: PathBuf,
    pub(crate) rel_path: String,
    pub(crate) is_file: bool,
    pub(crate) title: String,
    pub(crate) author: String,
    pub(crate) description: String,
    pub(crate) cover_path: Option<PathBuf>,
    pub(crate) cover_version: Option<i64>,
    pub(crate) audio_files: Vec<AudioFile>,
    pub(crate) duration: f64,
    pub(crate) size: u64,
    pub(crate) added_ms: i64,
    pub(crate) updated_ms: i64,
    pub(crate) metadata: BookMetadata,
    pub(crate) metadata_present: bool,
}

impl Item {
    pub(crate) fn chapters(&self) -> Vec<BookChapter> {
        if !self.metadata.chapters.is_empty() {
            return self.metadata.chapters.clone();
        }
        let mut start = 0.0;
        self.audio_files
            .iter()
            .enumerate()
            .map(|(id, file)| {
                let chapter = BookChapter {
                    id,
                    title: file.title.clone(),
                    start,
                    end: start + file.duration,
                };
                start += file.duration;
                chapter
            })
            .collect()
    }
}

#[derive(Clone, Debug)]
struct CoverSettings {
    config_mode: bool,
    config_dir: PathBuf,
}

#[derive(Clone, Debug)]
pub(crate) struct Folder {
    pub(crate) id: String,
    pub(crate) full_path: String,
}

#[derive(Clone, Debug)]
pub(crate) struct Library {
    pub(crate) id: String,
    pub(crate) source_index: usize,
    pub(crate) name: String,
    pub(crate) folders: Vec<Folder>,
    pub(crate) items: Vec<Item>,
}

#[derive(Clone, Debug)]
pub(crate) struct Catalog {
    pub(crate) libraries: Vec<Library>,
    /// Navigation id (seven base62 chars, the same id that names the item's
    /// `data/<shard>/<id>` object directory) to stable item id, so
    /// `/?id=<nav>` links line up with what is stored on disk
    /// (@rules.harbinger.media_artwork_ids).
    pub(crate) nav_ids: HashMap<String, String>,
}

/// The one cache-policy instance (@rules.harbinger.dry): the
/// stale-while-revalidate machinery is the shared
/// `crate::catalog_cache::CatalogCache`; the audiobook-specific part is only
/// the build closure.
static CATALOG_CACHE: OnceLock<Arc<CatalogCache<Catalog>>> = OnceLock::new();

fn cache() -> Arc<CatalogCache<Catalog>> {
    // Budget ZERO, not the shared REQUEST_BUDGET: the audiobook grid's
    // contract is that a cold catalog answers `preparing` immediately and
    // never waits, because an audio-library scan probes files and can run for
    // minutes (see the preparing-grid regression test). Books use the shared
    // bounded budget because their builds are cheap enough to finish inside
    // it for small libraries. The mechanism is shared; the tuning is per-kind.
    CATALOG_CACHE
        .get_or_init(|| CatalogCache::new(CATALOG_TTL, Duration::ZERO))
        .clone()
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct AudioProbe {
    duration: Option<f64>,
    /// `None` means embedded chapters have not been probed yet; `Some(vec![])`
    /// means the file was probed and has no chapters.
    chapters: Option<Vec<BookChapter>>,
}

type AudioDurationCache = Mutex<HashMap<PathBuf, (u64, i64, AudioProbe)>>;
static AUDIO_DURATION_CACHE: OnceLock<AudioDurationCache> = OnceLock::new();
static AUDIO_DURATION_CACHE_LOADED: AtomicBool = AtomicBool::new(false);
static AUDIO_DURATION_CACHE_DIRTY: AtomicBool = AtomicBool::new(false);

fn load_audio_duration_cache(state: &AppState) {
    if AUDIO_DURATION_CACHE_LOADED.swap(true, Ordering::AcqRel) {
        return;
    }
    let Ok(db) = state.db.lock() else {
        return;
    };
    let Ok(mut statement) =
        db.prepare("SELECT path, size, modified, payload FROM media_facts WHERE kind = 'audiobook'")
    else {
        return;
    };
    let Ok(rows) = statement.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, u64>(1)?,
            row.get::<_, i64>(2)?,
            row.get::<_, String>(3)?,
        ))
    }) else {
        return;
    };
    let cache = AUDIO_DURATION_CACHE.get_or_init(Default::default);
    if let Ok(mut guard) = cache.lock() {
        for row in rows.flatten() {
            // A payload that no longer deserializes is a stale cache row; skip
            // it so the file is re-probed rather than poisoning the catalog.
            let Ok(probe) = serde_json::from_str::<AudioProbe>(&row.3) else {
                continue;
            };
            guard.insert(PathBuf::from(row.0), (row.1, row.2, probe));
        }
    }
}

fn save_audio_duration_cache(state: &AppState) {
    if !AUDIO_DURATION_CACHE_DIRTY.swap(false, Ordering::AcqRel) {
        return;
    }
    let cache = AUDIO_DURATION_CACHE.get_or_init(Default::default);
    let snapshot = match cache.lock() {
        Ok(guard) => guard
            .iter()
            .filter_map(|(path, (size, modified, probe))| {
                let payload = serde_json::to_string(probe).ok()?;
                Some((
                    path.to_string_lossy().into_owned(),
                    *size,
                    *modified,
                    payload,
                ))
            })
            .collect::<Vec<_>>(),
        Err(_) => return,
    };
    let Ok(mut db) = state.db.lock() else {
        return;
    };
    let Ok(transaction) = db.transaction() else {
        return;
    };
    for (path, size, modified, payload) in snapshot {
        let _ = transaction.execute(
            "INSERT INTO media_facts (path, size, modified, kind, payload)
             VALUES (?1, ?2, ?3, 'audiobook', ?4)
             ON CONFLICT(path) DO UPDATE SET
                 size = excluded.size,
                 modified = excluded.modified,
                 payload = excluded.payload",
            rusqlite::params![path, size, modified, payload],
        );
    }
    let _ = transaction.commit();
}

/// The cache primitive's build closure: the blocking library walk stays off
/// the async runtime's workers.
async fn build_task(state: AppState) -> Arc<Catalog> {
    match tokio::task::spawn_blocking(move || build_uncached(&state)).await {
        Ok(catalog) => catalog,
        Err(error) => {
            tracing::error!(error = %error, "audiobook catalog build task failed");
            Arc::new(Catalog::empty())
        }
    }
}

/// The pure build: duration-cache read, library walk, sidecar reads, cover
/// resolution. Filesystem and process work — callers run it on a blocking
/// thread, never on a request.
fn build_uncached(state: &AppState) -> Arc<Catalog> {
    let config = state
        .config
        .lock()
        .map(|config| (*config).clone())
        .unwrap_or_else(|poison| (*poison.into_inner()).clone());
    let cover_settings = CoverSettings {
        config_mode: config.metadata_storage == "config",
        config_dir: state
            .config_path
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .to_path_buf(),
    };
    load_audio_duration_cache(state);
    let abs_ids = library_abs_ids(state, &config.libraries);
    let catalog = Arc::new(build_catalog(&config.libraries, &abs_ids, &cover_settings));
    save_audio_duration_cache(state);
    sync_progress_sidecars(state, &catalog);
    catalog
}

/// Reconcile every item's two progress homes during the build
/// (`@rules.harbinger.media_progress_portable`): a fresh host seeds missing
/// index rows from copied `progress.json` sidecars; an upgrade backfills a
/// missing sidecar from an existing index row.
fn sync_progress_sidecars(state: &AppState, catalog: &Catalog) {
    for library in &catalog.libraries {
        for item in &library.items {
            let dir = item_sidecar_dir(state, library.source_index, item);
            crate::progress::sync_item(state, &dir, &item.id);
        }
    }
}

pub(crate) fn refresh_catalog_in_background(state: AppState) {
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return;
    };
    let key = catalog_cache_key(&config);
    cache().refresh_in_background(key, move || {
        let state = state.clone();
        let catalog = build_task(state.clone());
        if let Ok(connection) = state.db.lock() {
            let _ = crate::harbinger::update_library_catalog_timestamp(&connection);
        }
        catalog
    });
}

fn catalog_cache_key(config: &crate::harbinger::Config) -> String {
    // Use the configured paths rather than canonicalizing them. This runs on
    // every catalog read, including each cover request, and canonicalizing a
    // network-mounted folder per request can stall the runtime.
    config
        .libraries
        .iter()
        .filter(|library| is_audiobook_library(&library.kind))
        .map(|library| {
            let folders = library
                .folders
                .iter()
                .map(|folder| folder.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(",");
            format!(
                "{}|{}|{}|{}",
                library.name, library.kind, library.enabled, folders
            )
        })
        .collect::<Vec<_>>()
        .join(";")
}

impl Catalog {
    /// Load the catalog without blocking the async runtime. Catalog construction
    /// walks media folders and probes files; doing that on a Tokio worker can
    /// starve the entire server for a large library.
    /// Find an item by its library-relative path without canonicalizing every
    /// item in the catalog. Direct path comparison is enough for the normal
    /// case; fall back to the relative path and one canonicalized root.
    pub(crate) fn find_item_path(
        &self,
        source_index: usize,
        relative: &Path,
        root: &Path,
        requested: &Path,
    ) -> Option<&Item> {
        let library = self
            .libraries
            .iter()
            .find(|library| library.source_index == source_index)?;
        let relative_string = relative.to_string_lossy();
        // The request path is usually already canonical (web_path canonicalizes
        // it), so try the lexical comparison first. Canonicalizing here on
        // every request added two blocking filesystem calls to opening an
        // audiobook page, which is costly on a network-mounted library.
        if let Some(item) = library.items.iter().find(|item| {
            item.path == requested
                || (item.rel_path == relative_string && item.path.starts_with(root))
        }) {
            return Some(item);
        }
        let requested_canonical =
            fs::canonicalize(requested).unwrap_or_else(|_| requested.to_path_buf());
        let root_canonical = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        library.items.iter().find(|item| {
            item.path == requested_canonical
                || (item.rel_path == relative_string && item.path.starts_with(&root_canonical))
        })
    }

    /// Return the cached catalog without starting a build. Use this on hot
    /// paths such as artwork and dashboard counters, where waiting for a cold
    /// catalog build would stall the request for minutes. Any stored entry
    /// matches, even a stale one: these callers take what exists rather than
    /// fall back mid-rebuild.
    pub(crate) fn cached(state: &AppState) -> Option<Arc<Catalog>> {
        let config = state.config.lock().ok()?.clone();
        let key = catalog_cache_key(&config);
        cache().lookup(&key).map(|(catalog, _)| catalog)
    }

    /// Request-path read: hand back the last built catalog immediately and
    /// schedule a coalesced background rebuild when the cache is missing or
    /// stale. Never awaits a cold full-library scan, so a web request cannot
    /// block behind startup or scan catalog work
    /// (@rules.harbinger.interactive_priority).
    pub(crate) async fn cached_or_refresh(state: &AppState) -> Option<Arc<Catalog>> {
        let config = state.config.lock().ok()?.clone();
        let key = catalog_cache_key(&config);
        let state = state.clone();
        cache()
            .serve(key, move || {
                let state = state.clone();
                build_task(state)
            })
            .await
    }

    pub(crate) async fn load_async(state: &AppState) -> Arc<Catalog> {
        let config = state
            .config
            .lock()
            .map(|config| (*config).clone())
            .unwrap_or_else(|poison| (*poison.into_inner()).clone());
        let key = catalog_cache_key(&config);
        let state = state.clone();
        cache()
            .load(key, move || {
                let state = state.clone();
                build_task(state)
            })
            .await
    }

    /// Synchronous build-and-store, for the callers that are already on a
    /// blocking thread and want a real catalog now: startup warm-up and tests.
    /// Request paths use [`Self::load_async`] or [`Self::cached_or_refresh`].
    pub(crate) fn load(state: &AppState) -> Arc<Catalog> {
        let config = state
            .config
            .lock()
            .map(|config| (*config).clone())
            .unwrap_or_else(|poison| (*poison.into_inner()).clone());
        let key = catalog_cache_key(&config);
        if let Some(catalog) = cache().fresh(&key) {
            return catalog;
        }
        let catalog = build_uncached(state);
        cache().store(&key, catalog.clone());
        catalog
    }

    pub(crate) fn default_library_id(&self) -> String {
        self.libraries
            .first()
            .map(|library| library.id.clone())
            .unwrap_or_else(|| "lib_harbinger".to_owned())
    }

    pub(crate) fn find_library(&self, id: &str) -> Option<&Library> {
        self.libraries.iter().find(|library| library.id == id)
    }

    /// Resolve a library id from a request. Clients such as Storii persist the
    /// id returned by `/api/libraries` and keep using it after a library is
    /// renamed. Older Harbinger builds derived that id from the library name,
    /// so a rename can leave a client holding an id that no longer exists. When
    /// the id has the legacy `lib_<24 hex>` shape and there is exactly one
    /// library, return it so the client can refresh its stored library instead
    /// of being stuck on a 404.
    pub(crate) fn resolve_library(&self, id: &str) -> Option<&Library> {
        self.find_library(id).or_else(|| {
            let legacy_shaped = id.strip_prefix("lib_").is_some_and(|digest| {
                digest.len() == 24 && digest.chars().all(|character| character.is_ascii_hexdigit())
            });
            (legacy_shaped && self.libraries.len() == 1).then(|| &self.libraries[0])
        })
    }

    pub(crate) fn empty() -> Self {
        Catalog {
            libraries: Vec::new(),
            nav_ids: HashMap::new(),
        }
    }

    /// Look up an item by its stable id or its navigation id (the short id
    /// used in `/?id=` links and the `data` object tree).
    pub(crate) fn find_item(&self, id: &str) -> Option<&Item> {
        let full_id = self
            .nav_ids
            .get(id)
            .map(|full| full.as_str())
            .unwrap_or(id);
        self.libraries
            .iter()
            .flat_map(|library| library.items.iter())
            .find(|item| item.id == full_id)
    }

    pub(crate) fn item_library(&self, item: &Item) -> Option<&Library> {
        self.libraries
            .iter()
            .find(|library| library.id == item.library_id)
    }

    #[cfg(test)]
    pub(crate) fn clear_cache() {
        cache().clear();
    }
}

pub(crate) fn invalidate_cache() {
    // Keep the last built catalog as a stale-while-revalidate fallback;
    // only expire it, never drop it, so requests never block on the
    // in-flight rebuild (@rules.harbinger.interactive_priority).
    cache().invalidate();
}

pub(crate) fn count_audio_files(library: &crate::harbinger::ConfigLibrary) -> usize {
    let mut files = BTreeSet::new();
    for root in &library.folders {
        let root = canonical_or_absolute(root);
        let mut directories = Vec::new();
        collect_directories(&root, &mut directories);
        directories.insert(0, root);
        for directory in directories {
            let Ok(entries) = fs::read_dir(directory) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() && audio_mime(&path).is_some() {
                    files.insert(path);
                }
            }
        }
    }
    files.len()
}

/// Fallback ABS id for a library that has no persisted `abs_id` (tests and
/// freshly seen configs before their `library_groups` row exists). Derive it
/// from the configured kind and folders instead of the mutable display name or
/// position, so a rename cannot change it. Item ids include this id, so they
/// stay stable too.
fn library_stable_id(kind: &str, roots: &[PathBuf]) -> String {
    let mut identity = roots
        .iter()
        .map(|root| root.to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    identity.sort();
    stable_id("lib", &format!("{}|{}", kind, identity.join("|")))
}

/// The pre-persistence id formula. On the first build after upgrading, this
/// value is stored in `library_groups.abs_id` so existing clients keep the id
/// they already cached, then all later builds read the stored value.
fn legacy_library_id(index: usize, name: &str) -> String {
    stable_id("lib", &format!("{index}|{name}"))
}

/// Read (and, for databases created before `abs_id`, seed) the persisted ABS
/// library id for each audiobook library. Seeding with the legacy value means
/// upgrading does not invalidate the id a client already stored.
fn library_abs_ids(
    state: &AppState,
    config_libraries: &[crate::harbinger::ConfigLibrary],
) -> HashMap<String, String> {
    let Ok(db) = state.db.lock() else {
        return HashMap::new();
    };
    library_abs_ids_from_db(&db, config_libraries)
}

fn library_abs_ids_from_db(
    db: &rusqlite::Connection,
    config_libraries: &[crate::harbinger::ConfigLibrary],
) -> HashMap<String, String> {
    let mut ids = HashMap::new();
    for (index, library) in config_libraries.iter().enumerate() {
        if !is_audiobook_library(&library.kind) {
            continue;
        }
        let legacy = legacy_library_id(index, &library.name);
        let _ = db.execute(
            "UPDATE library_groups SET abs_id = ?1 \
             WHERE name = ?2 AND (abs_id IS NULL OR abs_id = '')",
            (&legacy, &library.name),
        );
        if let Ok(id) = db.query_row(
            "SELECT abs_id FROM library_groups \
             WHERE name = ?1 AND abs_id IS NOT NULL AND abs_id != ''",
            [&library.name],
            |row| row.get::<_, String>(0),
        ) {
            ids.insert(library.name.clone(), id);
        }
    }
    ids
}

fn build_catalog(
    config_libraries: &[crate::harbinger::ConfigLibrary],
    abs_ids: &HashMap<String, String>,
    cover_settings: &CoverSettings,
) -> Catalog {
    let started = Instant::now();
    let audiobook_libraries = config_libraries
        .iter()
        .filter(|library| is_audiobook_library(&library.kind))
        .count();
    tracing::info!(
        libraries = audiobook_libraries,
        "audiobook catalog build started"
    );
    let libraries: Vec<Library> = config_libraries
        .iter()
        .enumerate()
        .filter(|(_, configured)| {
            is_audiobook_library(&configured.kind) && configured.enabled
        })
        .map(|(index, configured)| {
            let roots = configured
                .folders
                .iter()
                .map(|folder| canonical_or_absolute(folder))
                .collect::<Vec<_>>();
            let id = abs_ids
                .get(&configured.name)
                .cloned()
                .unwrap_or_else(|| library_stable_id(&configured.kind, &roots));
            let folders = roots
                .iter()
                .enumerate()
                .map(|(folder_index, root)| Folder {
                    id: stable_id("fol", &format!("{id}|{folder_index}|{}", root.display())),
                    full_path: root.to_string_lossy().into_owned(),
                })
                .collect::<Vec<_>>();
            let folder_id = folders
                .first()
                .map(|folder| folder.id.clone())
                .unwrap_or_else(|| stable_id("fol", &id));
            let mut items = Vec::new();
            for (folder_index, root) in roots.iter().enumerate() {
                for book in scanner::scan_library(root) {
                    if let Some(item) = build_item(
                        book,
                        &id,
                        folders
                            .get(folder_index)
                            .map(|folder| folder.id.as_str())
                            .unwrap_or(&folder_id),
                        index,
                        cover_settings,
                    ) {
                        items.push(item);
                    }
                }
            }
            let mut seen_paths = BTreeSet::new();
            items.retain(|item| seen_paths.insert(item.path.clone()));
            items.sort_by(|left, right| {
                left.title
                    .cmp(&right.title)
                    .then_with(|| left.id.cmp(&right.id))
            });
            Library {
                id,
                source_index: index,
                name: configured.name.clone(),
                folders,
                items,
            }
        })
        .collect();
    let items = libraries
        .iter()
        .map(|library| library.items.len())
        .sum::<usize>();
    tracing::info!(
        items,
        elapsed_ms = started.elapsed().as_millis(),
        "audiobook catalog build finished"
    );
    let mut nav_ids = HashMap::new();
    for library in libraries.iter() {
        for item in library.items.iter() {
            nav_ids.insert(crate::media_store::short_id(&item.id), item.id.clone());
        }
    }
    Catalog { libraries, nav_ids }
}

fn build_item(
    book: BookFiles,
    library_id: &str,
    folder_id: &str,
    source_index: usize,
    cover_settings: &CoverSettings,
) -> Option<Item> {
    if book.audio_files.is_empty() {
        return None;
    }
    let id = stable_id("li", &format!("{}|{}", library_id, book.path.display()));
    let parsed = if book.is_file {
        ParsedBookPath {
            title: Some(scanner::file_stem(&book.path)),
            ..Default::default()
        }
    } else {
        scanner::parse_book_path(&book.rel_path, false)
    };
    let mut audio_files = book
        .audio_files
        .iter()
        .map(|file| {
            let mime = audio_mime(&file.path)?;
            let metadata = fs::metadata(&file.path).ok()?;
            let modified = timestamp_ms(metadata.modified().ok());
            let probe = audio_probe(&file.path, metadata.len(), modified);
            let (track_number, disc_number) = scanner::filename_track_numbers(&parsed, file);
            Some(AudioFile {
                index: 0,
                path: file.path.clone(),
                rel_path: file.rel_path.clone(),
                title: scanner::file_stem(&file.path),
                mime: mime.to_owned(),
                size: metadata.len(),
                modified_ms: modified,
                duration: probe.duration.unwrap_or(0.0),
                track_number,
                disc_number,
                chapters: probe.chapters.unwrap_or_default(),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    sort_audio_files(&mut audio_files);

    let metadata_path = stored_metadata_path(&book, &id, source_index, cover_settings);
    let mut metadata = metadata_path
        .as_deref()
        .map(read_book_metadata)
        .unwrap_or_default();
    let metadata_present = metadata_has_content(&metadata);
    // Stored chapters only come from a user edit (automatic matching never
    // writes them), so keep those. Otherwise use the file's embedded markers
    // rather than inventing one chapter per audio file.
    if metadata.chapters.is_empty() {
        metadata.chapters = book_chapters_from_audio_files(&audio_files);
    }
    let fallback_title = if book.is_file {
        scanner::file_stem(&book.path)
    } else {
        book.path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("Audiobook")
            .to_owned()
    };
    let folder_title = parsed.title.clone().unwrap_or(fallback_title);
    if metadata
        .title
        .as_deref()
        .is_some_and(|title| title.trim().is_empty())
    {
        metadata.title = None;
    }
    if metadata.authors.is_empty() {
        metadata.authors = parsed.authors.clone();
    }
    if metadata.narrators.is_empty() && !book.is_file {
        metadata.narrators = read_reader_txt(&book.path);
    }
    if metadata.narrators.is_empty() {
        metadata.narrators = parsed.narrators.clone();
    }
    if metadata.series.is_empty() {
        if let Some(series) = parsed.series.as_deref() {
            metadata.series = vec![scanner::series_label(series, parsed.sequence.as_deref())];
        }
    }
    if metadata.published_year.is_empty() {
        metadata.published_year = parsed.published_year.clone().unwrap_or_default();
    }
    if metadata.asin.is_empty() {
        metadata.asin = parsed.asin.clone().unwrap_or_default();
    }
    if metadata.description.is_empty() && !book.is_file {
        metadata.description = read_desc_txt(&book.path);
    }
    let title = metadata.title.clone().unwrap_or(folder_title);
    let author = if metadata.authors.is_empty() {
        "Unknown".to_owned()
    } else {
        metadata.authors.join(", ")
    };
    let cover_path = resolve_cover(
        &book,
        &id,
        source_index,
        cover_settings,
        metadata_path.as_deref(),
        metadata.cover.as_deref(),
    );
    let cover_version = cover_path
        .as_deref()
        .and_then(|path| fs::metadata(path).ok())
        .and_then(|metadata| metadata.modified().ok())
        .map(|modified| timestamp_ms(Some(modified)));
    let duration = audio_files.iter().map(|file| file.duration).sum();
    let size = audio_files.iter().map(|file| file.size).sum();
    let added_ms = audio_files
        .iter()
        .map(|file| file.modified_ms)
        .min()
        .unwrap_or_default();
    let updated_ms = audio_files
        .iter()
        .map(|file| file.modified_ms)
        .max()
        .unwrap_or_default();
    Some(Item {
        id,
        library_id: library_id.to_owned(),
        folder_id: folder_id.to_owned(),
        path: book.path,
        rel_path: book.rel_path,
        is_file: book.is_file,
        title,
        author,
        description: metadata.description.clone(),
        cover_path,
        cover_version,
        audio_files,
        duration,
        size,
        added_ms,
        updated_ms,
        metadata,
        metadata_present,
    })
}

fn resolve_cover(
    book: &BookFiles,
    item_id: &str,
    source_index: usize,
    settings: &CoverSettings,
    metadata_path: Option<&Path>,
    metadata_cover: Option<&str>,
) -> Option<PathBuf> {
    if let (Some(metadata_path), Some(metadata_cover)) = (metadata_path, metadata_cover) {
        let declared = Path::new(metadata_cover);
        let candidate = if declared.is_absolute() {
            declared.to_path_buf()
        } else {
            metadata_path
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .join(declared)
        };
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let store = sidecar_dir(settings, source_index, item_id, &book.path, book.is_file);
    if let Some(cover) = scanner::stored_cover(&store) {
        return Some(cover);
    }
    let fallback_store = sidecar_dir(
        &CoverSettings {
            config_mode: !settings.config_mode,
            config_dir: settings.config_dir.clone(),
        },
        source_index,
        item_id,
        &book.path,
        book.is_file,
    );
    if let Some(cover) = scanner::stored_cover(&fallback_store) {
        return Some(cover);
    }
    let directory = if book.is_file {
        book.path.parent()?
    } else {
        book.path.as_path()
    };
    if let Some(cover) = scanner::cover_image(directory, "cover") {
        return Some(cover);
    }
    let filename_stem = if book.is_file {
        scanner::file_stem(&book.path)
    } else {
        book.path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_owned()
    };
    if let Some(cover) = scanner::cover_image(directory, &filename_stem) {
        return Some(cover);
    }
    if !book.is_file {
        if let Some(title) = scanner::parse_book_path(&book.rel_path, false).title {
            if title != filename_stem {
                if let Some(cover) = scanner::cover_image(directory, &title) {
                    return Some(cover);
                }
            }
        }
    }
    scanner::first_image(directory)
}

/// Every place an item's stored `metadata.json` may live, in lookup order:
/// the configured sidecar, the other storage mode's sidecar, and the
/// in-place file for folder items.
fn metadata_candidates(
    settings: &CoverSettings,
    source_index: usize,
    item_id: &str,
    item_path: &Path,
    is_file: bool,
) -> Vec<PathBuf> {
    let mut paths = vec![
        sidecar_dir(settings, source_index, item_id, item_path, is_file).join("metadata.json"),
        sidecar_dir(
            &CoverSettings {
                config_mode: !settings.config_mode,
                config_dir: settings.config_dir.clone(),
            },
            source_index,
            item_id,
            item_path,
            is_file,
        )
        .join("metadata.json"),
    ];
    if !is_file {
        paths.push(item_path.join("metadata.json"));
    }
    paths
}

fn stored_metadata_path(
    book: &BookFiles,
    item_id: &str,
    source_index: usize,
    settings: &CoverSettings,
) -> Option<PathBuf> {
    metadata_candidates(settings, source_index, item_id, &book.path, book.is_file)
        .into_iter()
        .find(|path| path.is_file())
}

/// Re-read the item's stored `metadata.json` so a user's edits show up the
/// moment the item page is opened, without waiting for a catalog rebuild or
/// a server restart. Only one small file is read, on the click itself.
pub(crate) fn refresh_item_metadata(state: &AppState, source_index: usize, item: &mut Item) {
    let config_mode = match state.config.lock() {
        Ok(config) => config.metadata_storage == "config",
        Err(poisoned) => poisoned.into_inner().metadata_storage == "config",
    };
    let settings = CoverSettings {
        config_mode,
        config_dir: state
            .config_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .to_path_buf(),
    };
    let Some(path) =
        metadata_candidates(&settings, source_index, &item.id, &item.path, item.is_file)
            .into_iter()
            .find(|path| path.is_file())
    else {
        return;
    };
    let fresh = read_book_metadata(&path);
    if !metadata_has_content(&fresh) {
        return;
    }
    merge_metadata(&mut item.metadata, &fresh);
    item.metadata_present = true;
    if let Some(title) = item.metadata.title.clone() {
        item.title = title;
    }
    item.author = if item.metadata.authors.is_empty() {
        "Unknown".to_owned()
    } else {
        item.metadata.authors.join(", ")
    };
    item.description = item.metadata.description.clone();
}

/// Merge freshly parsed stored metadata over the values the catalog build
/// already merged from the file, parsed paths, and `desc.txt`: non-empty
/// file values win, empty ones keep the previous value.
fn merge_metadata(current: &mut BookMetadata, fresh: &BookMetadata) {
    let replace_string = |slot: &mut String, new: &str| {
        if !new.trim().is_empty() {
            *slot = new.to_owned();
        }
    };
    if let Some(title) = fresh.title.as_deref() {
        if !title.trim().is_empty() {
            current.title = Some(title.to_owned());
        }
    }
    if !fresh.authors.is_empty() {
        current.authors = fresh.authors.clone();
    }
    if !fresh.narrators.is_empty() {
        current.narrators = fresh.narrators.clone();
    }
    if !fresh.series.is_empty() {
        current.series = fresh.series.clone();
    }
    if !fresh.genres.is_empty() {
        current.genres = fresh.genres.clone();
    }
    if !fresh.tags.is_empty() {
        current.tags = fresh.tags.clone();
    }
    replace_string(&mut current.subtitle, &fresh.subtitle);
    replace_string(&mut current.published_year, &fresh.published_year);
    replace_string(&mut current.published_date, &fresh.published_date);
    replace_string(&mut current.publisher, &fresh.publisher);
    replace_string(&mut current.description, &fresh.description);
    replace_string(&mut current.isbn, &fresh.isbn);
    replace_string(&mut current.asin, &fresh.asin);
    replace_string(&mut current.language, &fresh.language);
    if let Some(cover) = fresh.cover.as_deref() {
        if !cover.trim().is_empty() {
            current.cover = Some(cover.to_owned());
        }
    }
    if !fresh.chapters.is_empty() {
        current.chapters = fresh.chapters.clone();
    }
    if let Some(provider) = fresh.match_provider.as_deref() {
        if !provider.trim().is_empty() {
            current.match_provider = Some(provider.to_owned());
        }
    }
    if let Some(provider_id) = fresh.match_provider_id.as_deref() {
        if !provider_id.trim().is_empty() {
            current.match_provider_id = Some(provider_id.to_owned());
        }
    }
    if fresh.match_manual {
        current.match_manual = true;
    }
    if fresh.cover_kept {
        current.cover_kept = true;
    }
    if fresh.explicit {
        current.explicit = true;
    }
    if fresh.abridged {
        current.abridged = true;
    }
}

fn sidecar_dir(
    settings: &CoverSettings,
    _source_index: usize,
    item_id: &str,
    item_path: &Path,
    is_file: bool,
) -> PathBuf {
    if settings.config_mode {
        crate::media_store::object_dir(
            &settings.config_dir,
            "config",
            std::path::Path::new(""),
            item_id,
        )
    } else if is_file {
        item_path
            .parent()
            .unwrap_or(item_path)
            .join(".hbgr")
            .join("objects")
            .join(crate::media_store::short_id(item_id))
    } else {
        item_path.join(".hbgr")
    }
}

pub(crate) fn item_sidecar_dir(state: &AppState, source_index: usize, item: &Item) -> PathBuf {
    let config_mode = state
        .config
        .lock()
        .is_ok_and(|config| config.metadata_storage == "config");
    sidecar_dir(
        &CoverSettings {
            config_mode,
            config_dir: state
                .config_path
                .parent()
                .unwrap_or_else(|| std::path::Path::new("."))
                .to_path_buf(),
        },
        source_index,
        &item.id,
        &item.path,
        item.is_file,
    )
}

/// The item's cover file when one exists right now: the catalog's resolved
/// cover path while that file is present, else the cover stored in the
/// item's sidecar directory (extracted embedded art or a kept cover). One
/// implementation so every surface that serves or advertises a cover
/// resolves it identically (@rules.dry, @rules.audiobookshelf.cover_precedence).
pub(crate) fn existing_cover(item: &Item, sidecar: &Path) -> Option<PathBuf> {
    item.cover_path
        .clone()
        .filter(|path| path.is_file())
        .or_else(|| scanner::stored_cover(sidecar))
}

pub(crate) fn write_cover_file(directory: &Path, bytes: &[u8], extension: &str) -> Option<PathBuf> {
    fs::create_dir_all(directory).ok()?;
    for existing in ["jpg", "jpeg", "png", "webp"] {
        let path = directory.join(format!("cover.{existing}"));
        if path.is_file() {
            fs::remove_file(path).ok();
        }
    }
    let path = directory.join(format!("cover.{extension}"));
    fs::write(&path, bytes).ok()?;
    // The replaced cover must not keep its stale small AVIF
    // (@rules.harbinger.grid_artwork_small_avif); regeneration is background
    // and never blocks the write.
    crate::harbinger::cover_thumb::refresh_cover_thumb(path.clone());
    Some(path)
}

/// Extract an embedded cover on demand and cache it in the item sidecar. This
/// deliberately stays out of catalog construction so browsing a large library
/// never starts one FFmpeg process per book.
pub(crate) fn ensure_embedded_cover(
    state: &AppState,
    source_index: usize,
    item: &Item,
) -> Option<PathBuf> {
    let sidecar = item_sidecar_dir(state, source_index, item);
    if let Some(cover) = scanner::stored_cover(&sidecar) {
        return Some(cover);
    }
    let file = item.audio_files.first()?;
    let (bytes, extension) = scanner::embedded_cover(&file.path)?;
    let cover = write_cover_file(&sidecar, &bytes, extension)?;
    store_cover_reference(&sidecar, &cover);
    Some(cover)
}

static EMBEDDED_COVER_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
static EMBEDDED_COVER_IN_FLIGHT: OnceLock<Mutex<HashSet<PathBuf>>> = OnceLock::new();
static EMBEDDED_COVER_LIMIT: OnceLock<tokio::sync::Semaphore> = OnceLock::new();

/// Extract a missing cover in the background and return immediately. The
/// artwork response can then fail fast so the browser shows the no-cover
/// placeholder instead of leaving the image request pending behind FFmpeg.
pub(crate) fn spawn_embedded_cover_extraction(state: AppState, source_index: usize, item: Item) {
    let key = item.path.clone();
    {
        let in_flight = EMBEDDED_COVER_IN_FLIGHT.get_or_init(Default::default);
        let Ok(mut in_flight) = in_flight.lock() else {
            return;
        };
        if !in_flight.insert(key.clone()) {
            return;
        }
    }
    tokio::spawn(async move {
        let limit = EMBEDDED_COVER_LIMIT.get_or_init(|| tokio::sync::Semaphore::new(2));
        let Ok(_permit) = limit.acquire().await else {
            if let Some(in_flight) = EMBEDDED_COVER_IN_FLIGHT.get() {
                if let Ok(mut in_flight) = in_flight.lock() {
                    in_flight.remove(&key);
                }
            }
            return;
        };
        let _ =
            tokio::task::spawn_blocking(move || ensure_embedded_cover(&state, source_index, &item))
                .await;
        if let Some(in_flight) = EMBEDDED_COVER_IN_FLIGHT.get() {
            if let Ok(mut in_flight) = in_flight.lock() {
                in_flight.remove(&key);
            }
        }
    });
}

/// Serialize embedded-cover extraction and keep the synchronous FFmpeg work off
/// the async runtime. Opening a large audiobook library requests hundreds of
/// covers at once, so doing this inline can stall the whole server.
pub(crate) async fn ensure_embedded_cover_async(
    state: AppState,
    source_index: usize,
    item: Item,
) -> Option<PathBuf> {
    let lock = EMBEDDED_COVER_LOCK.get_or_init(|| tokio::sync::Mutex::new(()));
    let _guard = lock.lock().await;
    tokio::task::spawn_blocking(move || ensure_embedded_cover(&state, source_index, &item))
        .await
        .ok()
        .flatten()
}

pub(crate) fn store_cover_reference(directory: &Path, cover: &Path) -> bool {
    let Some(name) = cover.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    let path = directory.join("metadata.json");
    let mut metadata = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| Value::Object(Default::default()));
    let Some(object) = metadata.as_object_mut() else {
        return false;
    };
    object.insert("cover".to_owned(), Value::String(name.to_owned()));
    serde_json::to_vec_pretty(&metadata)
        .ok()
        .and_then(|bytes| fs::write(&path, bytes).ok())
        .is_some()
}

fn sort_audio_files(audio_files: &mut [AudioFile]) {
    let all_discs =
        !audio_files.is_empty() && audio_files.iter().all(|file| file.disc_number.is_some());
    let disc_order = if all_discs {
        let mut discs = audio_files
            .iter()
            .filter_map(|file| file.disc_number)
            .collect::<Vec<_>>();
        discs.sort_unstable();
        discs.windows(2).all(|window| window[1] - window[0] <= 1)
    } else {
        false
    };
    if disc_order {
        audio_files.sort_by(|left, right| {
            left.disc_number
                .unwrap_or_default()
                .cmp(&right.disc_number.unwrap_or_default())
                .then_with(|| {
                    left.track_number
                        .unwrap_or_default()
                        .cmp(&right.track_number.unwrap_or_default())
                })
                .then_with(|| left.rel_path.cmp(&right.rel_path))
        });
    } else {
        audio_files.sort_by(|left, right| {
            left.track_number
                .unwrap_or_default()
                .cmp(&right.track_number.unwrap_or_default())
                .then_with(|| left.rel_path.cmp(&right.rel_path))
        });
    }
    for (index, file) in audio_files.iter_mut().enumerate() {
        file.index = index + 1;
    }
}

fn read_desc_txt(directory: &Path) -> String {
    fs::read_to_string(directory.join("desc.txt"))
        .map(|description| description.trim().to_owned())
        .unwrap_or_default()
}

fn read_reader_txt(directory: &Path) -> Vec<String> {
    let Ok(raw) = fs::read_to_string(directory.join("reader.txt")) else {
        return Vec::new();
    };
    raw.lines()
        .next()
        .map(scanner::parse_names)
        .unwrap_or_default()
}

fn read_book_metadata(path: &Path) -> BookMetadata {
    let Ok(raw) = fs::read_to_string(path) else {
        return BookMetadata::default();
    };
    let Ok(parsed) = serde_json::from_str::<Value>(&raw) else {
        return BookMetadata::default();
    };
    let merged = parsed;
    let string = |key: &str| -> String {
        match merged.get(key) {
            Some(Value::String(value)) => value.clone(),
            Some(Value::Number(value)) => value.to_string(),
            _ => String::new(),
        }
    };
    let string_array = |key: &str| -> Vec<String> {
        merged
            .get(key)
            .and_then(Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .filter_map(Value::as_str)
                    .filter(|value| !value.trim().is_empty())
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    let boolean = |key: &str| -> bool {
        merged
            .get(key)
            .and_then(|value| match value {
                Value::Bool(value) => Some(*value),
                Value::String(value) => match value.to_ascii_lowercase().as_str() {
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => None,
                },
                _ => None,
            })
            .unwrap_or(false)
    };
    let chapters = merged
        .get("chapters")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .enumerate()
                .filter_map(|(index, value)| {
                    let title = value.get("title")?.as_str()?.to_owned();
                    let start = number_value(value.get("start"))?;
                    let end = number_value(value.get("end"))?;
                    let id = number_value(value.get("id"))
                        .map(|id| id.round().max(0.0) as usize)
                        .unwrap_or(index);
                    Some(BookChapter {
                        id,
                        title,
                        start,
                        end,
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    BookMetadata {
        title: {
            let title = string("title");
            (!title.trim().is_empty()).then_some(title)
        },
        subtitle: string("subtitle"),
        authors: string_array("authors"),
        narrators: string_array("narrators"),
        series: string_array("series")
            .iter()
            .map(|series| crate::harbinger::library_sort::series_link_title(series))
            .filter(|series| !series.trim().is_empty())
            .collect(),
        genres: string_array("genres"),
        tags: string_array("tags"),
        published_year: string("publishedYear"),
        published_date: string("publishedDate"),
        publisher: string("publisher"),
        description: string("description"),
        isbn: string("isbn"),
        asin: string("asin"),
        language: string("language"),
        explicit: boolean("explicit"),
        abridged: boolean("abridged"),
        cover: {
            let cover = string("cover");
            (!cover.trim().is_empty()).then_some(cover)
        },
        match_provider: {
            let provider = string("matchProvider");
            (!provider.trim().is_empty()).then_some(provider)
        },
        match_provider_id: {
            let provider_id = string("matchProviderId");
            (!provider_id.trim().is_empty()).then_some(provider_id)
        },
        match_manual: boolean("matchManual"),
        cover_kept: boolean("coverKept"),
        chapters,
    }
}

fn metadata_has_content(metadata: &BookMetadata) -> bool {
    metadata.title.is_some()
        || !metadata.authors.is_empty()
        || !metadata.narrators.is_empty()
        || !metadata.series.is_empty()
        || !metadata.genres.is_empty()
        || !metadata.tags.is_empty()
        || !metadata.published_year.is_empty()
        || !metadata.published_date.is_empty()
        || !metadata.publisher.is_empty()
        || !metadata.description.is_empty()
        || !metadata.isbn.is_empty()
        || !metadata.asin.is_empty()
        || !metadata.language.is_empty()
        || !metadata.chapters.is_empty()
}

fn number_value(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.parse::<f64>().ok(),
        _ => None,
    }
}

fn collect_directories(root: &Path, result: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() || is_hidden_path(&entry.path()) {
            continue;
        }
        if file_type.is_dir() {
            result.push(entry.path());
            collect_directories(&entry.path(), result);
        }
    }
}

fn canonical_or_absolute(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join(path)
        }
    })
}

pub(crate) fn audio_mime(path: &Path) -> Option<&'static str> {
    let extension = path
        .extension()
        .and_then(|value| value.to_str())?
        .to_ascii_lowercase();
    match extension.as_str() {
        "mp3" => Some("audio/mpeg"),
        "m4a" | "m4b" | "mp4" | "aac" => Some("audio/mp4"),
        "flac" => Some("audio/flac"),
        "ogg" | "oga" => Some("audio/ogg"),
        "opus" => Some("audio/opus"),
        "wav" => Some("audio/wav"),
        "wma" => Some("audio/x-ms-wma"),
        "aif" | "aiff" => Some("audio/aiff"),
        _ => None,
    }
}

pub(crate) fn image_content_type(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "webp" => "image/webp",
        _ => "image/jpeg",
    }
}

fn audio_probe(path: &Path, size: u64, modified: i64) -> AudioProbe {
    // The in-memory/persisted cache is checked before probing so routine
    // catalog refreshes do not stat or read one sidecar per audio file.
    let cache = AUDIO_DURATION_CACHE.get_or_init(Default::default);
    let cached = cache.lock().ok().and_then(|guard| {
        guard
            .get(path)
            .filter(|(cached_size, cached_modified, _)| {
                *cached_size == size && *cached_modified == modified
            })
            .map(|(_, _, probe)| probe.clone())
    });
    let cache_hit = cached.is_some();
    let mut probe = cached.unwrap_or_default();
    let mut changed = !cache_hit;
    if !cache_hit {
        probe.duration = probed_duration(path);
    }
    if probe.chapters.is_none() {
        // Invalid or unreadable audio has no duration and cannot carry usable
        // chapter markers; skip spawning ffprobe for it.
        probe.chapters = Some(if probe.duration.is_some() {
            embedded_chapters(path)
        } else {
            Vec::new()
        });
        changed = true;
    }
    if changed {
        if let Ok(mut guard) = cache.lock() {
            guard.insert(path.to_path_buf(), (size, modified, probe.clone()));
        }
        AUDIO_DURATION_CACHE_DIRTY.store(true, Ordering::Release);
    }
    probe
}

fn probed_duration(path: &Path) -> Option<f64> {
    if let Some(duration) = sidecar_duration(path).filter(|duration| *duration > 0.0) {
        return Some(duration);
    }
    vuio_media_info::inspect(path)
        .ok()
        .and_then(|report| {
            report
                .general
                .duration_ms
                .or_else(|| report.audios.iter().find_map(|audio| audio.duration_ms))
        })
        .map(|milliseconds| milliseconds / 1000.0)
        .filter(|duration| duration.is_finite() && *duration > 0.0)
}

/// Probe embedded chapter markers the same way Audiobookshelf does
/// (`ffprobe -show_chapters`), because the native metadata reader used for
/// duration does not expose MP4/M4B chapters.
fn embedded_chapters(path: &Path) -> Vec<BookChapter> {
    let output = Command::new(ffprobe_binary())
        .args(["-v", "error", "-show_chapters", "-of", "json"])
        .arg(path)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    output
        .ok()
        .filter(|output| output.status.success())
        .and_then(|output| serde_json::from_slice::<Value>(&output.stdout).ok())
        .map(|value| parse_ffprobe_chapters(&value))
        .unwrap_or_default()
}

fn ffprobe_binary() -> String {
    if let Ok(ffprobe) = std::env::var("HARBINGER_FFPROBE") {
        return ffprobe;
    }
    if let Ok(ffmpeg) = std::env::var("HARBINGER_FFMPEG") {
        let ffmpeg = Path::new(&ffmpeg);
        if let Some(parent) = ffmpeg
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            let sibling = parent.join(if cfg!(windows) {
                "ffprobe.exe"
            } else {
                "ffprobe"
            });
            if sibling.is_file() {
                return sibling.to_string_lossy().into_owned();
            }
        }
    }
    "ffprobe".to_owned()
}

fn parse_ffprobe_chapters(value: &Value) -> Vec<BookChapter> {
    let Some(values) = value.get("chapters").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut chapters = values
        .iter()
        .filter_map(|value| {
            let time_base = value
                .get("time_base")
                .and_then(Value::as_str)
                .and_then(|time_base| time_base.split('/').nth(1))
                .and_then(|denominator| denominator.parse::<f64>().ok())
                .filter(|denominator| *denominator > 0.0)
                .unwrap_or(1.0);
            let start = number_value(value.get("start_time"))
                .or_else(|| number_value(value.get("start")).map(|start| start / time_base))
                .unwrap_or(0.0);
            let end = number_value(value.get("end_time"))
                .or_else(|| number_value(value.get("end")).map(|end| end / time_base))
                .unwrap_or(start);
            let title = value
                .get("tags")
                .and_then(|tags| tags.get("title"))
                .or_else(|| value.get("TAG:title"))
                .or_else(|| value.get("title"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_owned();
            (start.is_finite() && end.is_finite()).then_some(BookChapter {
                id: 0,
                title,
                start,
                end,
            })
        })
        .collect::<Vec<_>>();
    chapters.sort_by(|left, right| left.start.total_cmp(&right.start));
    for (index, chapter) in chapters.iter_mut().enumerate() {
        chapter.id = index;
        if chapter.title.is_empty() {
            chapter.title = format!("Chapter {}", index + 1);
        }
    }
    chapters
}

/// Build book chapters from embedded markers, following Audiobookshelf's
/// multi-file rules: reuse the first file's chapters when every file repeats
/// the same list, otherwise concatenate each file's chapters with its offset.
fn book_chapters_from_audio_files(files: &[AudioFile]) -> Vec<BookChapter> {
    let Some(first) = files.first() else {
        return Vec::new();
    };
    if first.chapters.is_empty() {
        return Vec::new();
    }
    let same_chapters = files.len() == 1
        || files.get(1).is_some_and(|second| {
            first.chapters.len() == second.chapters.len()
                && first
                    .chapters
                    .iter()
                    .zip(&second.chapters)
                    .all(|(left, right)| left.title == right.title && left.start == right.start)
        });
    if same_chapters {
        return first.chapters.clone();
    }
    let mut chapters = Vec::new();
    let mut offset = 0.0;
    for file in files {
        if file.duration > 0.0 {
            for chapter in file
                .chapters
                .iter()
                .filter(|chapter| chapter.end - chapter.start >= 0.1)
            {
                let id = chapters.len();
                chapters.push(BookChapter {
                    id,
                    title: chapter.title.clone(),
                    start: chapter.start + offset,
                    end: chapter.end + offset,
                });
            }
            offset += file.duration;
        }
    }
    chapters
}

fn sidecar_duration(path: &Path) -> Option<f64> {
    let sidecar = path.parent()?.join(".hbgr/data.json");
    let raw = fs::read_to_string(sidecar).ok()?;
    let value: Value = serde_json::from_str(&raw).ok()?;
    let tracks = value["technical"]["media"]["track"].as_array()?;
    tracks.iter().find_map(|track| {
        let duration = track["Duration"].as_str()?;
        parse_duration(duration)
    })
}

fn parse_duration(value: &str) -> Option<f64> {
    if let Ok(milliseconds) = value.parse::<f64>() {
        return Some(milliseconds / 1000.0);
    }
    let parts = value.split(':').collect::<Vec<_>>();
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    let mut seconds = 0.0;
    for part in parts {
        seconds = seconds * 60.0 + part.parse::<f64>().ok()?;
    }
    Some(seconds)
}

fn timestamp_ms(time: Option<SystemTime>) -> i64 {
    time.and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}

fn stable_id(prefix: &str, value: &str) -> String {
    let digest = Sha256::digest(value.as_bytes());
    let encoded = format!("{digest:x}");
    format!("{prefix}_{}", &encoded[..24])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_metadata_json_falls_back_to_defaults() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "mplex-invalid-book-metadata-{}-{nonce}.json",
            std::process::id()
        ));
        fs::write(&path, "{ not valid json").unwrap();
        let metadata = read_book_metadata(&path);
        fs::remove_file(&path).unwrap();

        assert!(metadata.title.is_none());
        assert!(metadata.authors.is_empty());
        assert!(metadata.narrators.is_empty());
        assert!(metadata.chapters.is_empty());
        assert!(metadata.description.is_empty());
    }

    #[test]
    fn stored_series_labels_are_normalized_on_every_read() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "mplex-series-normalize-{}-{nonce}.json",
            std::process::id()
        ));
        fs::write(
            &path,
            serde_json::json!({
                "title": "Monstrous Regiment",
                "series": ["Discworld (30", "The Dresden Files Series #17"],
            })
            .to_string(),
        )
        .unwrap();
        let metadata = read_book_metadata(&path);
        fs::remove_file(&path).unwrap();
        assert_eq!(
            metadata.series,
            vec!["Discworld #30".to_owned(), "The Dresden Files #17".to_owned()]
        );
    }

    #[test]
    fn metadata_reads_match_source_and_cover_choice() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "mplex-book-match-metadata-{}-{nonce}.json",
            std::process::id()
        ));
        fs::write(
            &path,
            serde_json::json!({
                "title": "Matched",
                "matchProvider": "audible",
                "matchProviderId": "B002V0QK4C",
                "matchManual": true,
                "coverKept": true
            })
            .to_string(),
        )
        .unwrap();
        let metadata = read_book_metadata(&path);
        fs::remove_file(&path).unwrap();

        assert_eq!(metadata.match_provider.as_deref(), Some("audible"));
        assert_eq!(metadata.match_provider_id.as_deref(), Some("B002V0QK4C"));
        assert!(metadata.match_manual);
        assert!(metadata.cover_kept);
    }

    const EMBEDDED_COVER_MP3: &str = "SUQzAwAAAAACLFRTU0UAAAAPAAAATGF2ZjYzLjE2LjEwMABBUElDAAAA/wAAAGltYWdlL2pwZWcAA0FsYnVtIGNvdmVyAP/Y/+AAEEpGSUYAAQIAAAEAAQAA//4AEExhdmM2My4yNC4xMDAA/9sAQwAIBAQEBAQFBQUFBQUGBgYGBgYGBgYGBgYGBwcHCAgIBwcHBgYHBwgICAgJCQkICAgICQkKCgoMDAsLDg4OEREU/8QATQABAQAAAAAAAAAAAAAAAAAAAAYBAQEBAAAAAAAAAAAAAAAAAAAGBxABAAAAAAAAAAAAAAAAAAAAABEBAAAAAAAAAAAAAAAAAAAAAP/AABEIACAAIAMBIgACEQADEQD/2gAMAwEAAhEDEQA/AIsBJt/AAAAAAf/ZAAAAAAAAAAAAAP/jOMQAAAAAAAAAAABJbmZvAAAADwAAAAQAAAH4AJKSkpKSkpKSkpKSkpKSkpKSkpKSkpKSkra2tra2tra2tra2tra2tra2tra2tra2trbb29vb29vb29vb29vb29vb29vb29vb29vb/////////////////////////////////wAAAABMYXZjNjMuMjQAAAAAAAAAAAAAAAAC86AAAAAAAAAB+KYmbGoAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAP/jGMQACviOxblDAAKqBSi20B3d3dz+IiIn7u7v/9cDAwNzUEDiIPg+/BB13+GOA36Qxy7+c6fd0iaHOFnEN/xlRCUcoQt/g//jGMQPEJlCkAGUUABvB+oHuQAZcRJwD4mA5kdYHeph74BoAkAqKwiguv/yEeiqRD4fGm//+QoDQlCQNf+JToNV5Xt8lMtmpf/jGMQHDnkKoAGZQAA///T29xuWx59Yr//8+/5w9MEX0IAzIJBwOv/2DgyEoBITg6LWT//CVCejWSxVn/OlZ1ZMQU1FNC4wqv/jGMQIAAADSAHAAACqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqqg==";

    fn catalog_temp_dir(label: &str) -> PathBuf {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "mplex-book-catalog-{label}-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn cover_settings(root: &Path) -> CoverSettings {
        CoverSettings {
            config_mode: false,
            config_dir: root.join("config"),
        }
    }

    fn test_audiobook_library(
        name: &str,
        folders: &[PathBuf],
    ) -> crate::harbinger::ConfigLibrary {
        serde_json::from_value(serde_json::json!({
            "name": name,
            "kind": "audiobooks",
            "folders": folders,
        }))
        .unwrap()
    }

    #[test]
    fn library_ids_stay_stable_when_a_library_is_renamed_or_reordered() {
        let root = catalog_temp_dir("stable-library-id");
        let first = root.join("first");
        let second = root.join("second");
        let other = root.join("other");
        for folder in [&first, &second, &other] {
            fs::create_dir_all(folder).unwrap();
        }
        let settings = cover_settings(&root);

        let before = build_catalog(
            &[
                test_audiobook_library("audio books", &[first.clone(), second.clone()]),
                test_audiobook_library("Other", &[other.clone()]),
            ],
            &HashMap::new(),
            &settings,
        );
        let after = build_catalog(
            &[
                test_audiobook_library("Other", &[other]),
                test_audiobook_library("audiobooks", &[second.clone(), first.clone()]),
            ],
            &HashMap::new(),
            &settings,
        );

        let before_id = before
            .libraries
            .iter()
            .find(|library| library.name == "audio books")
            .unwrap()
            .id
            .clone();
        let after_id = after
            .libraries
            .iter()
            .find(|library| library.name == "audiobooks")
            .unwrap()
            .id
            .clone();

        assert_eq!(before_id, after_id);
        assert_eq!(
            after_id,
            library_stable_id(
                "audiobooks",
                &[
                    std::fs::canonicalize(&first).unwrap(),
                    std::fs::canonicalize(&second).unwrap()
                ]
            )
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn persisted_library_id_survives_a_library_rename() {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE library_groups (name TEXT PRIMARY KEY, abs_id TEXT);
             INSERT INTO library_groups (name, abs_id) VALUES ('audiobooks', NULL);",
        )
        .unwrap();
        let mut library =
            test_audiobook_library("audiobooks", &[PathBuf::from("/media/audiobooks")]);

        let before = library_abs_ids_from_db(&db, std::slice::from_ref(&library));
        let before_id = before.get("audiobooks").unwrap().clone();
        assert_eq!(before_id, legacy_library_id(0, "audiobooks"));

        db.execute("UPDATE library_groups SET name = 'Renamed'", [])
            .unwrap();
        library.name = "Renamed".to_owned();
        let after = library_abs_ids_from_db(&db, &[library]);
        assert_eq!(after.get("Renamed"), Some(&before_id));
    }

    fn ffmpeg_binary() -> String {
        std::env::var("HARBINGER_FFMPEG").unwrap_or_else(|_| "ffmpeg".to_owned())
    }

    fn ffmpeg_available() -> bool {
        std::process::Command::new(ffmpeg_binary())
            .arg("-version")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    fn ffprobe_available() -> bool {
        std::process::Command::new(ffprobe_binary())
            .arg("-version")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
    }

    #[test]
    fn config_metadata_lives_under_the_config_hbgr_directory() {
        let root = catalog_temp_dir("config-metadata");
        let book_dir = root.join("Author").join("Book");
        let id = crate::media_store::short_id("li_config_metadata");
        let sidecar = root.join("config").join("data").join(&id[..2]).join(&id);
        fs::create_dir_all(&book_dir).unwrap();
        fs::create_dir_all(&sidecar).unwrap();
        fs::write(book_dir.join("Chapter 01.mp3"), b"not real audio").unwrap();
        fs::write(
            sidecar.join("metadata.json"),
            r#"{"title":"Config Sidecar"}"#,
        )
        .unwrap();

        let books = scanner::scan_library(&root);
        let settings = CoverSettings {
            config_mode: true,
            config_dir: root.join("config"),
        };
        let path = stored_metadata_path(&books[0], "li_config_metadata", 0, &settings)
            .expect("config metadata is found");
        assert_eq!(path, sidecar.join("metadata.json"));
        assert_eq!(
            read_book_metadata(&path).title.as_deref(),
            Some("Config Sidecar")
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn audio_duration_is_probed_when_no_sidecar_exists() {
        use base64::{engine::general_purpose::STANDARD, Engine as _};

        let root = catalog_temp_dir("audio-duration");
        let path = root.join("track.mp3");
        fs::write(&path, STANDARD.decode(EMBEDDED_COVER_MP3).unwrap()).unwrap();
        let metadata = fs::metadata(&path).unwrap();
        let probe = audio_probe(
            &path,
            metadata.len(),
            timestamp_ms(metadata.modified().ok()),
        );
        let duration = probe.duration.expect("duration is probed");
        assert!(duration > 0.0, "duration {duration}");
        fs::remove_dir_all(root).unwrap();
    }

    fn audio_file_with_chapters(
        index: usize,
        duration: f64,
        chapters: Vec<BookChapter>,
    ) -> AudioFile {
        AudioFile {
            index,
            path: PathBuf::from(format!("/tmp/{index}.m4b")),
            rel_path: format!("Book/{index}.m4b"),
            title: format!("Track {index}"),
            mime: "audio/mp4".to_owned(),
            size: 0,
            modified_ms: 0,
            duration,
            track_number: None,
            disc_number: None,
            chapters,
        }
    }

    fn chapter(title: &str, start: f64, end: f64) -> BookChapter {
        BookChapter {
            id: 0,
            title: title.to_owned(),
            start,
            end,
        }
    }

    #[test]
    fn embedded_chapters_are_parsed_from_ffprobe_json() {
        let value = serde_json::json!({
            "chapters": [
                {"start_time": "12.5", "end_time": "20.0", "tags": {"title": " Second "}},
                {"start_time": "0.0", "end_time": "12.5", "tags": {"title": "First"}},
                {"start_time": "20.0", "end_time": "25.0"}
            ]
        });
        let chapters = parse_ffprobe_chapters(&value);
        assert_eq!(chapters.len(), 3);
        assert_eq!(chapters[0].id, 0);
        assert_eq!(chapters[0].title, "First");
        assert_eq!(chapters[0].start, 0.0);
        assert_eq!(chapters[1].title, "Second");
        assert_eq!(chapters[1].start, 12.5);
        assert_eq!(chapters[2].title, "Chapter 3");
    }

    #[test]
    fn embedded_chapters_are_read_from_a_real_m4b() {
        if !ffmpeg_available() || !ffprobe_available() {
            eprintln!("skipping embedded chapter test because ffmpeg/ffprobe is unavailable");
            return;
        }
        let root = catalog_temp_dir("embedded-chapters");
        let base = root.join("base.m4a");
        let metadata = root.join("chapters.txt");
        let book = root.join("book.m4b");
        let ffmpeg = ffmpeg_binary();
        assert!(
            Command::new(&ffmpeg)
                .args([
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=440:duration=3",
                    "-c:a",
                    "aac",
                ])
                .arg(&base)
                .status()
                .is_ok_and(|status| status.success())
        );
        fs::write(
            &metadata,
            ";FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=1000\ntitle=One\n\
             [CHAPTER]\nTIMEBASE=1/1000\nSTART=1000\nEND=3000\ntitle=Two\n",
        )
        .unwrap();
        assert!(
            Command::new(&ffmpeg)
                .args(["-v", "error", "-i"])
                .arg(&base)
                .args(["-i"])
                .arg(&metadata)
                .args([
                    "-map",
                    "0",
                    "-map_metadata",
                    "1",
                    "-map_chapters",
                    "1",
                    "-c",
                    "copy",
                ])
                .arg(&book)
                .status()
                .is_ok_and(|status| status.success())
        );

        let chapters = embedded_chapters(&book);
        assert_eq!(chapters.len(), 2, "chapters: {chapters:?}");
        assert_eq!(chapters[0].title, "One");
        assert_eq!(chapters[0].start, 0.0);
        assert_eq!(chapters[1].title, "Two");
        assert_eq!(chapters[1].start, 1.0);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn embedded_chapters_from_multiple_files_get_file_offsets() {
        let files = vec![
            audio_file_with_chapters(0, 100.0, vec![chapter("One", 0.0, 100.0)]),
            audio_file_with_chapters(1, 50.0, vec![chapter("Two", 0.0, 50.0)]),
        ];
        let chapters = book_chapters_from_audio_files(&files);
        assert_eq!(chapters.len(), 2);
        assert_eq!(chapters[0].start, 0.0);
        assert_eq!(chapters[1].start, 100.0);
        assert_eq!(chapters[1].end, 150.0);
        assert_eq!(chapters[1].id, 1);
    }

    #[test]
    fn repeated_embedded_chapters_use_the_first_file_only() {
        let repeated = vec![chapter("One", 0.0, 100.0)];
        let files = vec![
            audio_file_with_chapters(0, 100.0, repeated.clone()),
            audio_file_with_chapters(1, 100.0, repeated),
        ];
        let chapters = book_chapters_from_audio_files(&files);
        assert_eq!(chapters.len(), 1);
        assert_eq!(chapters[0].end, 100.0);
    }

    #[test]
    fn folder_cover_is_used_and_embedded_cover_is_a_choice() {
        use base64::{engine::general_purpose::STANDARD, Engine as _};

        if !ffmpeg_available() {
            eprintln!("skipping embedded cover test because ffmpeg is unavailable");
            return;
        }
        let root = catalog_temp_dir("embedded-cover");
        let book_dir = root.join("Author").join("Book");
        fs::create_dir_all(&book_dir).unwrap();
        fs::write(
            book_dir.join("Chapter 01.mp3"),
            STANDARD.decode(EMBEDDED_COVER_MP3).unwrap(),
        )
        .unwrap();
        fs::write(book_dir.join("cover.jpg"), b"folder-cover").unwrap();

        let books = scanner::scan_library(&root);
        assert_eq!(books.len(), 1);
        let cover = resolve_cover(
            &books[0],
            "li_embedded",
            0,
            &cover_settings(&root),
            None,
            None,
        )
        .expect("folder cover is used");
        assert_eq!(cover, book_dir.join("cover.jpg"));
        let embedded = scanner::embedded_cover(&book_dir.join("Chapter 01.mp3"))
            .expect("embedded cover can still be extracted as a choice");
        assert!(embedded.0.starts_with(&[0xFF, 0xD8, 0xFF]));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn cover_images_fall_back_from_cover_stem_to_filename_stem_and_any_image() {
        let root = catalog_temp_dir("cover-order");
        let book_dir = root.join("Author").join("Named Book");
        fs::create_dir_all(&book_dir).unwrap();
        fs::write(book_dir.join("Chapter 01.mp3"), b"not real audio").unwrap();
        fs::write(book_dir.join("zzz.jpg"), b"any-image").unwrap();
        fs::write(book_dir.join("Named Book.jpg"), b"filename-image").unwrap();

        let books = scanner::scan_library(&root);
        let settings = cover_settings(&root);
        let cover = resolve_cover(&books[0], "li_named", 0, &settings, None, None).unwrap();
        assert_eq!(cover, book_dir.join("Named Book.jpg"));

        fs::write(book_dir.join("cover.png"), b"cover-image").unwrap();
        let cover = resolve_cover(&books[0], "li_named", 0, &settings, None, None).unwrap();
        assert_eq!(cover, book_dir.join("cover.png"));

        fs::remove_file(book_dir.join("cover.png")).unwrap();
        fs::remove_file(book_dir.join("Named Book.jpg")).unwrap();
        let cover = resolve_cover(&books[0], "li_named", 0, &settings, None, None).unwrap();
        assert_eq!(cover, book_dir.join("zzz.jpg"));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn stored_cover_overrides_automatic_cover_sources() {
        let root = catalog_temp_dir("stored-cover");
        let book_dir = root.join("Author").join("Book");
        fs::create_dir_all(&book_dir).unwrap();
        fs::write(book_dir.join("Chapter 01.mp3"), b"not real audio").unwrap();
        fs::write(book_dir.join("cover.jpg"), b"folder-cover").unwrap();
        let store = book_dir.join(".hbgr");
        write_cover_file(&store, b"custom-cover", "png").unwrap();

        let books = scanner::scan_library(&root);
        let cover = resolve_cover(
            &books[0],
            "li_stored",
            0,
            &cover_settings(&root),
            None,
            None,
        )
        .unwrap();
        assert_eq!(cover, store.join("cover.png"));
        fs::remove_dir_all(root).unwrap();
    }
}
