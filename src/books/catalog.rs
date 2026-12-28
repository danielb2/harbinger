use crate::catalog_cache::CatalogCache;
use crate::harbinger::{AppState, Config};
use ebook_rs::Book as EbookBook;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
    time::{Duration, Instant, UNIX_EPOCH},
};

const CATALOG_TTL: Duration = Duration::from_secs(300);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Chapter {
    pub(crate) title: String,
}

#[derive(Clone, Debug)]
pub(crate) struct Book {
    pub(crate) id: String,
    pub(crate) key: String,
    pub(crate) content_hash: String,
    pub(crate) library_index: usize,
    pub(crate) library_name: String,
    pub(crate) rel_path: String,
    pub(crate) path: PathBuf,
    pub(crate) format: String,
    pub(crate) work_group: usize,
    pub(crate) title: String,
    pub(crate) author: Option<String>,
    pub(crate) chapters: Vec<Chapter>,
    pub(crate) cover_path: Option<PathBuf>,
    pub(crate) modified: u64,
    pub(crate) size: u64,
    pub(crate) description: Option<String>,
    pub(crate) series: Option<String>,
    pub(crate) genres: Vec<String>,
    pub(crate) tags: Vec<String>,
    pub(crate) published_year: Option<String>,
    pub(crate) publisher: Option<String>,
    pub(crate) rating: Option<f64>,
    pub(crate) ratings_count: Option<u64>,
    pub(crate) provider: Option<String>,
    pub(crate) provider_id: Option<String>,
    pub(crate) matched_title: Option<String>,
    pub(crate) manual_match: bool,
    pub(crate) cover_kept: bool,
    pub(crate) isbn: Option<String>,
    pub(crate) cover_modified: u64,
    pub(crate) error: Option<String>,
    /// The book has no stored record yet: the catalog published a
    /// filename-derived entry and the extraction sweep owes this file one
    /// parse (@rules.bookorbit.book_metadata_extraction).
    pub(crate) needs_extraction: bool,
}

impl Book {
    pub(crate) fn content_id(&self) -> String {
        content_book_id(self.library_index, &self.content_hash)
    }

    pub(crate) fn href(&self, chapter: Option<usize>) -> String {
        // @rules.harbinger.library_context_nav — item links are id-only; the
        // SPA preserves the clicked-from library context in the URL.
        let mut href = format!("/?id={}", self.id);
        if let Some(chapter) = chapter {
            href.push_str(&format!("&chapter={chapter}"));
        }
        href
    }

    pub(crate) fn overview_href(&self) -> String {
        format!("{}&view=overview", self.href(None))
    }

    pub(crate) fn download_href(&self) -> String {
        format!("/web/book-download?id={}", self.id)
    }

    pub(crate) fn href_char(&self, chapter: Option<usize>, char_offset: Option<usize>) -> String {
        let mut href = self.href(chapter);
        if let Some(char_offset) = char_offset.filter(|offset| *offset > 0) {
            href.push_str(&format!("&char={char_offset}"));
        }
        href
    }

    pub(crate) fn href_at(&self, chapter: Option<usize>, offset: Option<f64>) -> String {
        let mut href = self.href(chapter);
        if let Some(offset) = offset {
            href.push_str(&format!("&at={:.4}", offset.clamp(0.0, 1.0)));
        }
        href
    }

    /// Cover URL through the uniform, id-addressed artwork route
    /// (@rules.harbinger.media_artwork_ids); the book id is already a MID, so
    /// the shared builder emits it unchanged
    /// (`@rules.harbinger.media_id_format`).
    pub(crate) fn cover_url(&self) -> Option<String> {
        self.cover_path.as_ref().map(|_| {
            crate::harbinger::item_artwork_url_with_version(
                &self.id,
                "cover",
                Some(self.cover_modified as i64),
            )
        })
    }

    /// Cover URL for the opened overview page: the full-size cover. Grid and
    /// shelf cards use [`Self::cover_url`], which serves the small AVIF
    /// thumbnail while it is ready
    /// (`@rules.harbinger.grid_artwork_small_avif`).
    pub(crate) fn cover_url_full(&self) -> Option<String> {
        self.cover_url()
            .map(|url| crate::harbinger::with_full_query(&url))
    }

    pub(crate) fn can_read(&self) -> bool {
        self.error.is_none() && is_readable_format(&self.format)
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Catalog {
    pub(crate) books: Vec<Book>,
}

/// The one cache-policy instance (@rules.harbinger.dry): the
/// stale-while-revalidate machinery is the shared
/// `crate::catalog_cache::CatalogCache`; the books-specific part is only the
/// build closure.
static CATALOG_CACHE: OnceLock<Arc<CatalogCache<Catalog>>> = OnceLock::new();

fn cache() -> Arc<CatalogCache<Catalog>> {
    CATALOG_CACHE
        .get_or_init(|| CatalogCache::new(CATALOG_TTL, crate::catalog_cache::REQUEST_BUDGET))
        .clone()
}
/// Build and cache the catalog synchronously for a test that wants items on
/// the first request. Production never does this: a request must not wait on a
/// cold build (@rules.harbinger.interactive_priority).
#[cfg(test)]
pub(crate) fn prime(state: &AppState) -> Arc<Catalog> {
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return Arc::new(Catalog::default());
    };
    let key = cache_key(&config);
    let config_dir = state
        .config_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let catalog = Arc::new(Catalog::build(&config, &config_dir));
    cache().store(&key, catalog.clone());
    catalog
}

#[cfg(test)]
pub(crate) fn clear_cache() {
    cache().clear();
}

pub(crate) fn invalidate_cache() {
    // Keep the last built catalog as a stale-while-revalidate fallback; only
    // expire it, never drop it.
    cache().invalidate();
}

/// One off-worker build pass: the fast folder scan plus the progress-home
/// reconciliation it carries (@rules.harbinger.media_progress_portable). A
/// build never parses a book file; books without a stored record are
/// published from their filename and flagged for the extraction sweep.
async fn build_catalog_sync(config: Config, config_dir: PathBuf, state: AppState) -> Arc<Catalog> {
    let sync_state = state;
    tokio::task::spawn_blocking(move || {
        let catalog = Catalog::build(&config, &config_dir);
        // Reconcile every book's two progress homes while this build-style
        // pass is already off the async workers
        // (@rules.harbinger.media_progress_portable).
        for book in catalog.books.iter() {
            let dir =
                super::metadata::sidecar_dir_for(&config_dir, &config.metadata_storage, &book.path, &book.id);
            crate::progress::sync_item(&sync_state, &dir, &book.key);
        }
        catalog
    })
    .await
    .unwrap_or_else(|error| {
        tracing::warn!(%error, "book catalog build task failed");
        Catalog::default()
    })
    .into()
}

fn build_inputs(state: &AppState) -> Option<(Config, PathBuf)> {
    let config = state.config.lock().ok()?.clone();
    let config_dir = state
        .config_path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    Some((config, config_dir))
}

/// The cache primitive's build closure: a fast folder scan that never parses
/// a book file, so the grid is never gated on metadata extraction
/// (@rules.harbinger.interactive_priority). Books without a stored record are
/// published from their filename and flagged; the detached sweep parses each
/// one exactly once and writes its record
/// (@rules.bookorbit.book_metadata_extraction), then expires this entry so the
/// next build reads the stored records instead of the filename placeholders.
async fn build_catalog(state: AppState) -> Arc<Catalog> {
    let Some((config, config_dir)) = build_inputs(&state) else {
        return Arc::new(Catalog::default());
    };
    let catalog = build_catalog_sync(config, config_dir, state.clone()).await;
    if catalog.books.iter().any(|book| book.needs_extraction) {
        let sweep_state = state.clone();
        let sweep_catalog = Arc::clone(&catalog);
        tokio::spawn(async move {
            extract_pending_books(&sweep_state, &sweep_catalog).await;
            // The sweep's records are on disk: expire the filename-only entry
            // so the next build reads them.
            invalidate_cache();
        });
    }
    catalog
}

pub(crate) async fn load_async_catalog(state: &AppState) -> Arc<Catalog> {
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return Arc::new(Catalog::default());
    };
    let key = cache_key(&config);
    // A stale entry answers immediately even when it still owes extraction:
    // the background refresh it schedules enriches it, and a request must
    // never block on catalog work (@rules.harbinger.interactive_priority).
    if let Some((catalog, true)) = cache().lookup(&key) {
        refresh_in_background(state.clone());
        return catalog;
    }
    let load_state = state.clone();
    let catalog = cache()
        .load(key.clone(), move || {
            let state = load_state.clone();
            build_catalog(state)
        })
        .await;
    if !catalog.books.iter().any(|book| book.needs_extraction) {
        return catalog;
    }
    // A cold or fresh-but-pending entry is filename-only (the grid's fast
    // build). `load` callers — the reader, matching, progress — wait for a
    // real catalog, so extract the owed books now and rebuild from the
    // records that landed.
    extract_pending_books(state, &catalog).await;
    let Some((config, config_dir)) = build_inputs(state) else {
        return catalog;
    };
    let rebuilt = build_catalog_sync(config, config_dir, state.clone()).await;
    cache().store(&key, Arc::clone(&rebuilt));
    rebuilt
}

/// How many books the extraction sweep parses at once. Parsing is CPU- and
/// IO-heavy, so a cold start with hundreds of books stays bounded instead of
/// saturating the workers and the disk (@rules.harbinger.no_request_storms).
const EXTRACTION_CONCURRENCY: usize = 4;

/// One book owed a first parse by the extraction sweep.
struct ExtractionTarget {
    path: PathBuf,
    rel_path: String,
    format: String,
    id: String,
}

/// Parse every book the catalog flagged as owed a first record, exactly once
/// each (@rules.bookorbit.book_metadata_extraction), with bounded concurrency.
/// A book that gained a record while the sweep was queued (a concurrent sweep,
/// a match, a user edit) is skipped without parsing: the stored record stays
/// the single source of truth.
pub(crate) async fn extract_pending_books(state: &AppState, catalog: &Catalog) {
    let Some((config, config_dir)) = build_inputs(state) else {
        return;
    };
    let storage = config.metadata_storage.clone();
    let pending = catalog
        .books
        .iter()
        .filter(|book| book.needs_extraction)
        .map(|book| ExtractionTarget {
            path: book.path.clone(),
            rel_path: book.rel_path.clone(),
            format: book.format.clone(),
            // The sidecar record lives under the content-derived id even when
            // a colliding copy's published id is the path-derived duplicate
            // id — the same id `load_book` reads the stored record with.
            id: book.content_id(),
        })
        .collect::<Vec<_>>();
    if pending.is_empty() {
        return;
    }
    let semaphore = Arc::new(tokio::sync::Semaphore::new(EXTRACTION_CONCURRENCY));
    let mut sweep = tokio::task::JoinSet::new();
    for target in pending {
        let Ok(permit) = semaphore.clone().acquire_owned().await else {
            break;
        };
        let config_dir = config_dir.clone();
        let storage = storage.clone();
        sweep.spawn(async move {
            let _permit = permit;
            let _ = tokio::task::spawn_blocking(move || {
                // A catalog snapshot can go stale between the folder scan and
                // this queued extraction (a rename or move). Never parse the
                // missing old path or write its I/O failure into the
                // content-keyed sidecar: the next catalog build finds the file
                // at its current path.
                if !target.path.is_file() {
                    return;
                }
                let sidecar =
                    super::metadata::sidecar_dir_for(&config_dir, &storage, &target.path, &target.id);
                let stored = super::metadata::read(&sidecar);
                if stored
                    .as_ref()
                    .is_some_and(|record| record.get("chapters").is_some())
                {
                    // Extracted while this sweep was queued: never re-parse.
                    return;
                }
                let content_hash = file_content_hash(&target.path)
                    .unwrap_or_else(|| fallback_content_hash(&target.rel_path));
                let extract_cover = super::metadata::cover(&sidecar).is_none();
                let parsed =
                    parse_book_file(&target.path, &target.format, &sidecar, extract_cover);
                if parsed.embedded.error.is_some() && !target.path.is_file() {
                    return;
                }
                write_extracted_record(
                    &sidecar,
                    &parsed.embedded,
                    stored.as_ref(),
                    &target.id,
                    &content_hash,
                );
            })
            .await;
        });
    }
    while sweep.join_next().await.is_some() {}
}

/// Re-read one book's embedded metadata into its sidecar at the user's
/// request (the card's Refresh metadata action). This is the same parse the
/// first build performs, applied again explicitly: embedded fields replace
/// fetched or filename values unless the user manually matched the book, a
/// previously recorded parse error is cleared when the file now parses, and
/// fields the file does not provide stay as stored
/// (`@rules.harbinger.embedded_metadata_first`,
/// `@rules.bookorbit.book_metadata_extraction`).
pub(crate) async fn rescan_book(
    state: &AppState,
    library_index: usize,
    relative_path: &str,
) -> Result<(), String> {
    let catalog = load_async_catalog(state).await;
    let Some(book) = catalog.find(library_index, relative_path).cloned() else {
        return Err("Book not found in the library".to_owned());
    };
    let Some((config, config_dir)) = build_inputs(state) else {
        return Err("Configuration is unavailable".to_owned());
    };
    let storage = config.metadata_storage.clone();
    let path = book.path.clone();
    let format = book.format.clone();
    let id = book.content_id();
    let rel_path = book.rel_path.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        if !path.is_file() {
            return Err("The book file is missing".to_owned());
        }
        let sidecar = super::metadata::sidecar_dir_for(&config_dir, &storage, &path, &id);
        let stored = super::metadata::read(&sidecar);
        let content_hash =
            file_content_hash(&path).unwrap_or_else(|| fallback_content_hash(&rel_path));
        let extract_cover = super::metadata::cover(&sidecar).is_none();
        let parsed = parse_book_file(&path, &format, &sidecar, extract_cover);
        if let Some(error) = &parsed.embedded.error {
            return Err(error.clone());
        }
        write_extracted_record(
            &sidecar,
            &parsed.embedded,
            stored.as_ref(),
            &id,
            &content_hash,
        );
        Ok(())
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Rebuild the catalog off the request path so the next request hits a fresh
/// cache; the primitive coalesces so at most one refresh runs at a time. Call
/// this right after a user-initiated change (cover upload, match save, scan)
/// invalidates the cache, so follow-up requests aren't still serving the stale
/// catalog.
pub(crate) fn refresh_in_background(state: AppState) {
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return;
    };
    let key = cache_key(&config);
    cache().refresh_in_background(key, move || {
        let state = state.clone();
        let catalog = build_catalog(state.clone());
        if let Ok(connection) = state.db.lock() {
            let _ = crate::harbinger::update_library_catalog_timestamp(&connection);
        }
        catalog
    });
}

fn cache_key(config: &Config) -> String {
    let mut key = String::new();
    for (index, library) in config.libraries.iter().enumerate() {
        if library.kind != "books" {
            continue;
        }
        key.push_str(&format!(
            "{index}|{}|{}|",
            library.name, library.enabled
        ));
        for folder in &library.folders {
            key.push_str(&folder.to_string_lossy());
            key.push('|');
        }
    }
    key
}

impl Catalog {
    pub(crate) fn cached(state: &AppState) -> Option<Arc<Self>> {
        let config = state.config.lock().ok()?;
        cache().fresh(&cache_key(&config))
    }

    /// Serve the built catalog for a request, waiting at most
    /// `REQUEST_BUDGET` for one to be built. A cold build of a large library
    /// takes tens of seconds, so the request must not wait it out: after the
    /// budget the caller answers with a preparing grid and the build continues
    /// in the background (@rules.harbinger.interactive_priority). `None` means
    /// the grid should report the catalog as still warming.
    pub(crate) async fn cached_or_refresh(state: &AppState) -> Option<Arc<Self>> {
        let Ok(config) = state.config.lock().map(|config| config.clone()) else {
            return None;
        };
        let key = cache_key(&config);
        let state = state.clone();
        cache()
            .serve(key, move || {
                let state = state.clone();
                build_catalog(state)
            })
            .await
    }

    pub(crate) async fn load_async(state: &AppState) -> Arc<Self> {
        load_async_catalog(state).await
    }

    fn build(config: &Config, config_dir: &Path) -> Self {
        let started = Instant::now();
        let mut books = Vec::new();
        for (library_index, library) in config.libraries.iter().enumerate() {
            // A disabled book library is not published anywhere; keeping it
            // out of the catalog keeps search, recently added, and
            // cross-reference surfaces in sync with the web shell.
            if library.kind != "books" || !library.enabled {
                continue;
            }
            let mut seen = HashSet::new();
            for root in &library.folders {
                let mut files = Vec::new();
                collect_books(root, &mut files);
                files.sort();
                for path in files {
                    let canonical = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
                    if !seen.insert(canonical) {
                        continue;
                    }
                    let Ok(rel_path) = path.strip_prefix(root) else {
                        continue;
                    };
                    let rel_path = rel_path.to_string_lossy().into_owned();
                    books.push(load_book(
                        library_index,
                        &library.name,
                        &rel_path,
                        &path,
                        config_dir,
                        &config.metadata_storage,
                    ));
                }
            }
        }
        // Identical files legitimately exist in separate paths. A content ID
        // cannot tell them apart, so give the colliding copies a path-derived
        // duplicate ID. Unique books keep the rename-stable content ID.
        let mut id_counts = HashMap::<String, usize>::new();
        for book in &books {
            *id_counts.entry(book.id.clone()).or_default() += 1;
        }
        for book in &mut books {
            if id_counts.get(&book.id).copied().unwrap_or_default() > 1 {
                let path_id = duplicate_book_id(book.library_index, &book.rel_path);
                book.id = path_id.clone();
                book.key = path_id;
            }
        }
        books.sort_by(|left, right| {
            crate::harbinger::web_title_sort_key(&left.title)
                .cmp(&crate::harbinger::web_title_sort_key(&right.title))
                .then_with(|| left.path.cmp(&right.path))
        });
        assign_work_groups(&mut books);
        tracing::info!(
            books = books.len(),
            elapsed_ms = started.elapsed().as_millis(),
            "book catalog scanned"
        );
        Self { books }
    }

    pub(crate) fn for_library(&self, library_index: usize) -> impl Iterator<Item = &Book> {
        self.books
            .iter()
            .filter(move |book| book.library_index == library_index)
    }

    pub(crate) fn editions_of(&self, book: &Book) -> Vec<&Book> {
        self.books
            .iter()
            .filter(|candidate| candidate.work_group == book.work_group)
            .collect()
    }

    pub(crate) fn works_for_library(&self, library_index: usize) -> Vec<Vec<&Book>> {
        self.works(self.for_library(library_index))
    }

    pub(crate) fn works<'a>(&'a self, books: impl Iterator<Item = &'a Book>) -> Vec<Vec<&'a Book>> {
        let mut groups: Vec<Vec<&Book>> = Vec::new();
        let mut indexes = HashMap::<usize, usize>::new();
        for book in books {
            if let Some(index) = indexes.get(&book.work_group).copied() {
                groups[index].push(book);
            } else {
                indexes.insert(book.work_group, groups.len());
                groups.push(vec![book]);
            }
        }
        groups
    }

    pub(crate) fn find(&self, library_index: usize, rel_path: &str) -> Option<&Book> {
        self.books
            .iter()
            .find(|book| book.library_index == library_index && book.rel_path == rel_path)
    }

    pub(crate) fn find_id(&self, id: &str) -> Option<&Book> {
        self.books.iter().find(|book| book.id == id)
    }
}

fn collect_books(directory: &Path, output: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            collect_books(&entry.path(), output);
        } else if file_type.is_file() && is_book_file(&entry.path()) {
            output.push(entry.path());
        }
    }
}

/// File-derived metadata for one ebook, extracted from the file exactly once
/// and stored in the sidecar record (@rules.bookorbit.book_metadata_extraction).
/// Later builds read the stored record and never parse the file.
#[derive(Clone, Debug)]
struct EmbeddedMetadata {
    title: Option<String>,
    author: Option<String>,
    description: Option<String>,
    publisher: Option<String>,
    isbn: Option<String>,
    year: Option<String>,
    series: Option<String>,
    genres: Vec<String>,
    chapters: Vec<Chapter>,
    error: Option<String>,
}

/// Embedded subject metadata becomes genres, skipping raw BISAC trade codes
/// (e.g. `FIC009000`) which are codes rather than genre names.
fn embedded_genres(subjects: &[String]) -> Vec<String> {
    crate::harbinger::library_sort::genre_terms(
        subjects
            .iter()
            .map(String::as_str)
            .filter(|subject| !is_bisac_code(subject)),
    )
}

fn is_bisac_code(value: &str) -> bool {
    let value = value.trim();
    let prefix_len = value.chars().take_while(|c| c.is_ascii_uppercase()).count();
    let rest = &value[prefix_len..];
    (2..=4).contains(&prefix_len)
        && rest.len() == 6
        && rest.chars().all(|c| c.is_ascii_digit())
}

/// The result of one parse: the embedded metadata. Any cover extracted
/// during the parse is already persisted into the sidecar directory, so the
/// next build reads it from there like every other stored field.
struct ParsedBook {
    embedded: EmbeddedMetadata,
}

/// Parse an ebook file into its embedded metadata, extracting an embedded
/// cover into the sidecar directory when `extract_cover` is set. This is the
/// expensive part of a build, and it runs at most once per file identity:
/// the record it produces is the book's durable metadata store.
fn parse_book_file(path: &Path, format: &str, sidecar: &Path, extract_cover: bool) -> ParsedBook {
    let mobi_info = if super::mobi::is_mobi_family(format) {
        super::mobi::read_info(path)
    } else {
        None
    };
    // Embedded file metadata is the highest-trust source; the mobi header is
    // the fallback when the container parse does not provide a field.
    let embedded_of = |title: Option<String>,
                       authors: Option<String>,
                       description: Option<String>,
                       publisher: Option<String>| {
        let non_empty = |value: Option<String>| value.filter(|text| !text.trim().is_empty());
        (
            non_empty(title).or_else(|| mobi_info.as_ref().and_then(|info| info.title.clone())),
            non_empty(authors).or_else(|| mobi_info.as_ref().and_then(|info| info.author.clone())),
            non_empty(description)
                .or_else(|| mobi_info.as_ref().and_then(|info| info.description.clone())),
            non_empty(publisher)
                .or_else(|| mobi_info.as_ref().and_then(|info| info.publisher.clone())),
        )
    };
    match super::mobi::open_book(path, format) {
        Ok(document) => {
            let metadata = document.metadata();
            let (embedded_title, embedded_author, embedded_description, embedded_publisher) =
                embedded_of(
                    Some(metadata.title.clone()),
                    metadata.creators.first().cloned(),
                    metadata.description.clone(),
                    metadata.publisher().map(str::to_owned),
                );
            let embedded_series = if format.eq_ignore_ascii_case("EPUB") {
                super::reader::document_series(&document)
            } else {
                None
            };
            let embedded_genres = embedded_genres(&metadata.subjects);
            let chapters = document_chapters(&document, format);
            // The extracted cover is persisted into the sidecar directory as a
            // side effect; the next build reads it from there.
            if extract_cover {
                let _ = extract_document_cover(&document, sidecar).or_else(|| {
                    mobi_info
                        .as_ref()
                        .and_then(|info| info.cover.as_deref())
                        .and_then(|bytes| store_cover(bytes, sidecar))
                });
            }
            ParsedBook {
                embedded: EmbeddedMetadata {
                    title: embedded_title,
                    author: embedded_author,
                    description: embedded_description,
                    publisher: embedded_publisher,
                    isbn: mobi_info.as_ref().and_then(|info| info.isbn.clone()),
                    year: mobi_info
                        .as_ref()
                        .and_then(|info| info.published_year.clone()),
                    series: embedded_series,
                    genres: embedded_genres,
                    chapters,
                    error: None,
                },
            }
        }
        Err(error) => {
            let info = mobi_info.as_ref();
            if extract_cover {
                let _ = info
                    .and_then(|info| info.cover.as_deref())
                    .and_then(|bytes| store_cover(bytes, sidecar));
            }
            ParsedBook {
                embedded: EmbeddedMetadata {
                    title: info.and_then(|info| info.title.clone()),
                    author: info.and_then(|info| info.author.clone()),
                    description: info.and_then(|info| info.description.clone()),
                    publisher: info.and_then(|info| info.publisher.clone()),
                    isbn: info.and_then(|info| info.isbn.clone()),
                    year: info.and_then(|info| info.published_year.clone()),
                    series: None,
                    genres: Vec::new(),
                    chapters: Vec::new(),
                    error: Some(error),
                },
            }
        }
    }
}

/// Persist the extracted record after a one-time parse. A legacy record
/// (written by a match action before extraction existed) is merged, not
/// replaced: chapters are added, match evidence is kept, and embedded fields
/// follow the precedence rules — embedded metadata wins unless the stored
/// match was manually confirmed (@rules.harbinger.embedded_metadata_first).
fn write_extracted_record(
    sidecar: &Path,
    embedded: &EmbeddedMetadata,
    stored: Option<&serde_json::Value>,
    id: &str,
    content_hash: &str,
) {
    let mut record = stored.cloned().unwrap_or_else(|| serde_json::json!({}));
    let Some(object) = record.as_object_mut() else {
        return;
    };
    let manual = object
        .get("matchManual")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let overwrite = !manual;
    let set = |object: &mut serde_json::Map<String, serde_json::Value>,
              key: &str,
              value: Option<serde_json::Value>,
              overwrite: bool| {
        let Some(value) = value else {
            return;
        };
        let missing = object.get(key).map_or(true, |current| {
            current.is_null()
                || current
                    .as_str()
                    .is_some_and(|text| text.trim().is_empty())
        });
        if overwrite || missing {
            object.insert(key.to_owned(), value);
        }
    };
    set(object, "title", embedded.title.clone().map(|value| serde_json::json!(value)), overwrite);
    set(
        object,
        "authors",
        embedded
            .author
            .as_ref()
            .map(|author| serde_json::json!([author])),
        overwrite,
    );
    set(
        object,
        "description",
        embedded.description.clone().map(|value| serde_json::json!(value)),
        overwrite,
    );
    set(
        object,
        "publisher",
        embedded.publisher.clone().map(|value| serde_json::json!(value)),
        overwrite,
    );
    set(object, "isbn", embedded.isbn.clone().map(|value| serde_json::json!(value)), overwrite);
    set(
        object,
        "publishedYear",
        embedded.year.clone().map(|value| serde_json::json!(value)),
        overwrite,
    );
    set(
        object,
        "series",
        embedded.series.as_ref().map(|series| serde_json::json!([series])),
        overwrite,
    );
    set(
        object,
        "genres",
        (!embedded.genres.is_empty()).then(|| serde_json::json!(embedded.genres)),
        overwrite,
    );
    if let Some(error) = &embedded.error {
        object.insert("error".to_owned(), serde_json::json!(error));
    } else {
        object.remove("error");
    }
    if let Ok(chapters) = serde_json::to_value(&embedded.chapters) {
        object.insert("chapters".to_owned(), chapters);
    }
    object.insert("id".to_owned(), serde_json::json!(id));
    object.insert("contentHash".to_owned(), serde_json::json!(content_hash));
    let source = if manual {
        "manual"
    } else if object
        .get("matchProvider")
        .and_then(serde_json::Value::as_str)
        .is_some()
    {
        "matched"
    } else {
        "extracted"
    };
    object.insert("source".to_owned(), serde_json::json!(source));
    let _ = super::metadata::write(sidecar, &record);
}

fn load_book(
    library_index: usize,
    library_name: &str,
    rel_path: &str,
    path: &Path,
    config_dir: &Path,
    storage: &str,
) -> Book {
    // Identity is content-derived: the file is read to hash it, which is what
    // locates the sidecar. A book with a stored record is never parsed
    // (@rules.bookorbit.book_metadata_extraction).
    let stat = std::fs::metadata(path).ok();
    let modified = stat
        .as_ref()
        .and_then(|metadata| metadata.modified().ok())
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
        .unwrap_or_default();
    let size = stat
        .as_ref()
        .map(|metadata| metadata.len())
        .unwrap_or(0);
    let content_hash = file_content_hash(path).unwrap_or_else(|| fallback_content_hash(rel_path));
    let id = content_book_id(library_index, &content_hash);
    let sidecar = super::metadata::sidecar_dir_for(config_dir, storage, path, &id);
    let stored = super::metadata::read(&sidecar);
    let stored_title = super::metadata::title(stored.as_ref());
    let stored_author = super::metadata::authors(stored.as_ref());
    let description = super::metadata::text(stored.as_ref(), "description");
    let stored_series = {
        let parts = super::metadata::strings(stored.as_ref(), "series");
        (!parts.is_empty()).then(|| parts.join(" · "))
    };
    let filename_series = series_from_filename(path);
    let genres = super::metadata::strings(stored.as_ref(), "genres");
    let tags = super::metadata::strings(stored.as_ref(), "tags");
    let published_year = super::metadata::text(stored.as_ref(), "publishedYear");
    let publisher = super::metadata::text(stored.as_ref(), "publisher");
    let rating = super::metadata::number(stored.as_ref(), "rating");
    let ratings_count = super::metadata::count(stored.as_ref(), "ratingsCount");
    let provider = super::metadata::text(stored.as_ref(), "matchProvider");
    let provider_id = super::metadata::text(stored.as_ref(), "matchProviderId");
    let manual_match = stored
        .as_ref()
        .and_then(|metadata| metadata.get("matchManual"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let cover_kept = stored
        .as_ref()
        .and_then(|metadata| metadata.get("coverKept"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    // Only match evidence marks a record as matched; an extracted record's
    // title is file-derived, so unmatched books stay badge-free
    // (@rules.bookorbit.book_match_source).
    let source = super::metadata::text(stored.as_ref(), "source");
    let is_matched = manual_match || provider.is_some() || source.as_deref() == Some("matched");
    // The matched title is the provider's own title, which merge-mode
    // matching keeps alongside an embedded display title; a record without
    // the field falls back to its stored title.
    let matched_title_field = super::metadata::text(stored.as_ref(), "matchedTitle");
    let matched_title = is_matched
        .then(|| matched_title_field.or_else(|| stored_title.clone()))
        .flatten();
    let stored_isbn = super::metadata::text(stored.as_ref(), "isbn");
    let format = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("ebook")
        .to_ascii_uppercase();
    let key = id.clone();
    let fallback_title = stored_title.clone().unwrap_or_else(|| {
        path.file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or(rel_path)
            .to_owned()
    });
    let mut book = Book {
        id: id.clone(),
        key,
        content_hash: content_hash.clone(),
        library_index,
        library_name: library_name.to_owned(),
        rel_path: rel_path.to_owned(),
        path: path.to_path_buf(),
        format: format.clone(),
        work_group: 0,
        title: fallback_title.clone(),
        author: stored_author.clone(),
        chapters: Vec::new(),
        cover_path: super::metadata::cover(&sidecar),
        modified,
        size,
        description: description.clone(),
        series: merge_series(
            None,
            stored_series.clone(),
            filename_series
                .clone()
                .or_else(|| series_with_index_from_title(&fallback_title)),
        ),
        genres,
        tags,
        published_year,
        publisher: publisher.clone(),
        rating,
        ratings_count,
        provider,
        provider_id,
        matched_title,
        manual_match,
        cover_kept,
        isbn: stored_isbn.clone(),
        cover_modified: 0,
        error: None,
        needs_extraction: false,
    };
    if !is_readable_format(&format) {
        book.error = Some("This format is not supported yet.".to_owned());
    } else if let Some(record) = stored
        .as_ref()
        .filter(|record| record.get("chapters").is_some())
    {
        // The stored record is the single source of truth: the catalog reads
        // it and never opens the book file beyond the identity hash.
        book.title = stored_title.unwrap_or(fallback_title);
        book.author = stored_author;
        book.description = description;
        book.publisher = publisher;
        book.isbn = stored_isbn;
        book.chapters = serde_json::from_value(
            record.get("chapters").cloned().unwrap_or_default(),
        )
        .unwrap_or_default();
        let title_series = series_with_index_from_title(&book.title);
        book.series = merge_series(None, stored_series, filename_series.or(title_series))
            .map(|series| crate::harbinger::library_sort::series_link_title(&series));
        book.error = stored_book_error(Some(record), path);
    } else {
        // First build, or a legacy record written before extraction existed:
        // publish the filename-derived entry above immediately and let the
        // background extraction sweep parse the file exactly once and write
        // the record (@rules.bookorbit.book_metadata_extraction,
        // @rules.harbinger.interactive_priority). The sweep's record is what
        // upgrades this book on a later build; this branch never parses.
        book.needs_extraction = true;
    }
    book.cover_modified = cover_version(book.cover_path.as_ref());
    book
}

/// Ignore an extraction error that names a different filesystem path when the
/// book exists at its current path: a rename leaves the content-derived record
/// and its old path error behind.
pub(crate) fn stored_book_error(
    record: Option<&serde_json::Value>,
    current_path: &Path,
) -> Option<String> {
    let error = super::metadata::text(record, "error")?;
    if let Some(rest) = error.strip_prefix("Failed to read ebook file ") {
        if let Some((recorded_path, _)) = rest.split_once(": ") {
            if Path::new(recorded_path) != current_path && current_path.is_file() {
                return None;
            }
        }
    }
    Some(error)
}

pub(crate) fn extract_document_cover(document: &EbookBook, directory: &Path) -> Option<PathBuf> {
    let bytes = document
        .cover_image()
        .map(|(bytes, _)| bytes)
        .or_else(|| embedded_cover_bytes(document))?;
    store_cover(&bytes, directory)
}

fn embedded_cover_bytes(document: &EbookBook) -> Option<Vec<u8>> {
    let opf = document.opf();
    let mut candidates = Vec::new();
    if let Some(href) = opf.metadata.cover_href.as_deref() {
        candidates.push(href.to_owned());
    }
    if let Some(id) = opf.metadata.cover_id.as_deref() {
        if let Some(item) = opf.manifest.get(id) {
            candidates.push(item.full_path.clone());
        }
    }
    for item in opf.manifest.values() {
        if item
            .properties
            .iter()
            .any(|property| property == "cover-image")
        {
            candidates.push(item.full_path.clone());
        }
    }
    for href in candidates {
        if let Some(bytes) = read_cover_resource(document, &href) {
            return Some(bytes);
        }
    }
    // Last resort for EPUBs whose cover page is not linked from metadata: pick a
    // manifest image whose id or path clearly says "cover".
    opf.manifest.values().find_map(|item| {
        let name = format!("{} {}", item.id, item.href).to_ascii_lowercase();
        (item.media_type.starts_with("image/") && name.contains("cover"))
            .then(|| document.archive().read_bytes(&item.full_path).ok())
            .flatten()
    })
}

fn read_cover_resource(document: &EbookBook, href: &str) -> Option<Vec<u8>> {
    let mime = ebook_rs::archive::EpubArchive::get_mime_type(href);
    if mime.starts_with("image/") {
        return document.archive().read_bytes(href).ok();
    }
    if !mime.contains("html") && !href.to_ascii_lowercase().ends_with(".xhtml") {
        return None;
    }
    let html = document.archive().read_string(href).ok()?;
    let source = first_html_image_source(&html)?;
    let base = href.rsplit_once('/').map_or("", |(base, _)| base);
    let path = ebook_rs::archive::resolve_relative_path(base, &source);
    document.archive().read_bytes(&path).ok()
}

fn first_html_image_source(html: &str) -> Option<String> {
    let mut offset = 0;
    while let Some(index) = html[offset..].find('<') {
        let start = offset + index;
        let rest = &html[start..];
        if rest.starts_with("<img") || rest.starts_with("<image") {
            let end = rest.find('>')?;
            let tag = &rest[..end];
            for attribute in ["src", "xlink:href", "href"] {
                if let Some(value) = html_attribute(tag, attribute) {
                    return Some(value.to_owned());
                }
            }
        }
        offset = start + 1;
    }
    None
}

fn html_attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!("{name}=");
    let start = tag.find(&needle)? + needle.len();
    let quote = tag[start..].chars().next()?;
    if quote != '"' && quote != '\'' {
        return None;
    }
    let value = &tag[start + quote.len_utf8()..];
    let end = value.find(quote)?;
    Some(&value[..end])
}

fn store_cover(bytes: &[u8], directory: &Path) -> Option<PathBuf> {
    let extension = crate::audiobookshelf::scanner::image_extension(bytes)?;
    std::fs::create_dir_all(directory).ok()?;
    let path = directory.join(format!("cover.{extension}"));
    if !path.is_file() {
        std::fs::write(&path, bytes).ok()?;
        // A freshly extracted embedded cover gets its small AVIF in the
        // background (@rules.harbinger.grid_artwork_small_avif).
        crate::harbinger::cover_thumb::refresh_cover_thumb(path.clone());
    }
    Some(path)
}

fn document_chapters(document: &EbookBook, format: &str) -> Vec<Chapter> {
    let mut labels = HashMap::new();
    collect_toc_labels(document.toc(), &mut labels);
    document
        .sections()
        .iter()
        .enumerate()
        .map(|(index, section)| {
            let title = labels
                .get(&section.full_path)
                .or_else(|| labels.get(&section.href))
                .cloned()
                .or_else(|| {
                    labels
                        .iter()
                        .find(|(href, _)| {
                            href.ends_with(&section.href) || section.href.ends_with(href.as_str())
                        })
                        .map(|(_, label)| label.clone())
                })
                .unwrap_or_else(|| {
                    if format.eq_ignore_ascii_case("PDF") {
                        format!("Page {}", index + 1)
                    } else {
                        format!("Chapter {}", index + 1)
                    }
                });
            // MOBI parsers emit generic "Section N" labels; present them the
            // same way as EPUB spine chapters.
            let title = title
                .strip_prefix("Section ")
                .filter(|_| !format.eq_ignore_ascii_case("PDF"))
                .map(|number| format!("Chapter {number}"))
                .unwrap_or(title);
            Chapter { title }
        })
        .collect()
}

fn collect_toc_labels(points: &[ebook_rs::NavPoint], labels: &mut HashMap<String, String>) {
    for point in points {
        labels
            .entry(point.full_path.clone())
            .or_insert_with(|| point.label.clone());
        labels
            .entry(point.href.clone())
            .or_insert_with(|| point.label.clone());
        collect_toc_labels(&point.subitems, labels);
    }
}

/// Disambiguates identical content files stored at different paths.
fn duplicate_book_id(library_index: usize, rel_path: &str) -> String {
    crate::media_store::short_id(&format!("book-duplicate\n{library_index}\n{rel_path}"))
}

/// Streaming XXH3-128 of the book file. The sidecar directory uses the first
/// seven hex characters, so renaming the file keeps the stored metadata.
pub(crate) fn file_content_hash(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = xxhash_rust::xxh3::Xxh3::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).ok()?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Some(format!("{:032x}", hasher.digest128()))
}

fn fallback_content_hash(rel_path: &str) -> String {
    format!("{:032x}", xxhash_rust::xxh3::xxh3_128(rel_path.as_bytes()))
}

pub(crate) fn content_book_id(library_index: usize, content_hash: &str) -> String {
    crate::media_store::short_id(&format!("book-content\n{library_index}\n{content_hash}"))
}

fn cover_version(path: Option<&PathBuf>) -> u64 {
    path.and_then(|path| std::fs::metadata(path).ok())
        .and_then(|metadata| metadata.modified().ok())
        .and_then(|modified| modified.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}

pub(crate) fn work_key(title: &str, author: Option<&str>) -> String {
    format!(
        "{}|{}",
        normalize_work_text(title),
        author_key(author.unwrap_or(""))
    )
}

pub(crate) fn author_key(value: &str) -> String {
    let mut names = crate::audiobookshelf::scanner::parse_names(value)
        .into_iter()
        .map(|name| {
            let mut tokens = name
                .split(|character: char| !character.is_alphanumeric())
                .filter(|token| !token.is_empty())
                .map(str::to_lowercase)
                .collect::<Vec<_>>();
            tokens.sort_unstable();
            tokens.dedup();
            tokens.join(" ")
        })
        .filter(|key| !key.is_empty())
        .collect::<Vec<_>>();
    if names.is_empty() {
        names.push(normalize_work_text(value));
    }
    names.sort_unstable();
    names.dedup();
    names.join("|")
}

pub(crate) fn authors_compatible(left: Option<&str>, right: Option<&str>) -> bool {
    let left = left.map(author_key).unwrap_or_default();
    let right = right.map(author_key).unwrap_or_default();
    left.is_empty()
        || right.is_empty()
        || left == right
        || left.contains(&right)
        || right.contains(&left)
}

pub(crate) fn related_title(left: &str, right: &str) -> bool {
    let left_tokens = title_tokens(left);
    let right_tokens = title_tokens(right);
    let left = normalize_work_text(left);
    let right = normalize_work_text(right);
    if left.is_empty() || right.is_empty() {
        return false;
    }
    if left == right {
        return true;
    }
    let shorter = left.len().min(right.len());
    let longer = left.len().max(right.len());
    if shorter >= 8 && longer >= 12 && (left.contains(&right) || right.contains(&left)) {
        return true;
    }
    if left_tokens.is_empty() || right_tokens.is_empty() {
        return false;
    }
    let intersection = left_tokens
        .iter()
        .filter(|token| right_tokens.contains(token))
        .count();
    let union = left_tokens.len() + right_tokens.len() - intersection;
    intersection >= 2 && union > 0 && (intersection as f64 / union as f64) >= 0.6
}

fn title_tokens(value: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    for character in value.to_lowercase().chars() {
        if character.is_alphanumeric() {
            current.push(character);
        } else if !current.is_empty() {
            if current.len() > 2 && !matches!(current.as_str(), "the" | "and" | "for") {
                tokens.push(std::mem::take(&mut current));
            } else {
                current.clear();
            }
        }
    }
    if current.len() > 2 && !matches!(current.as_str(), "the" | "and" | "for") {
        tokens.push(current);
    }
    tokens
}

fn work_base_key(value: &str) -> String {
    let lower = value.to_lowercase();
    let cut = lower
        .find(": ")
        .or_else(|| lower.find(" - "))
        .or_else(|| lower.find(" ("))
        .or_else(|| lower.find(" ["))
        .unwrap_or(lower.len());
    let base = normalize_work_text(&lower[..cut]);
    if base.is_empty() {
        normalize_work_text(value)
    } else {
        base
    }
}

fn generic_edition_suffix(value: &str) -> bool {
    let lower = value.to_lowercase();
    if let Some((_, suffix)) = lower.split_once(": ") {
        let suffix = suffix.trim();
        if [
            "a novel",
            "a memoir",
            "a story",
            "a thriller",
            "a mystery",
            "a romance",
            "an autobiography",
            "a biography",
            "a history",
            "a guide",
        ]
        .iter()
        .any(|prefix| suffix.starts_with(prefix))
        {
            return true;
        }
    }
    for marker in [" (", " ["] {
        if let Some(start) = lower.rfind(marker) {
            let suffix = &lower[start + marker.len()..];
            if suffix.contains('#')
                || suffix.contains("book ")
                || suffix.contains("volume ")
                || suffix.contains("vol. ")
            {
                return true;
            }
        }
    }
    false
}

fn assign_work_groups(books: &mut [Book]) {
    let mut primary = HashMap::<String, Vec<usize>>::new();
    for (index, book) in books.iter().enumerate() {
        primary
            .entry(work_key(&book.title, book.author.as_deref()))
            .or_default()
            .push(index);
    }
    let groups = primary.into_values().collect::<Vec<_>>();
    if groups.is_empty() {
        return;
    }
    fn find(parent: &mut [usize], mut index: usize) -> usize {
        while parent[index] != index {
            parent[index] = parent[parent[index]];
            index = parent[index];
        }
        index
    }
    fn union(parent: &mut [usize], left: usize, right: usize) {
        let left = find(parent, left);
        let right = find(parent, right);
        if left != right {
            parent[right] = left;
        }
    }
    let mut parent = (0..groups.len()).collect::<Vec<_>>();
    let mut buckets = HashMap::<String, Vec<usize>>::new();
    for (group_index, group) in groups.iter().enumerate() {
        let representative = &books[group[0]];
        buckets
            .entry(work_base_key(&representative.title))
            .or_default()
            .push(group_index);
    }
    for bucket in buckets.values() {
        if bucket.len() < 2 || bucket.len() > 64 {
            continue;
        }
        for left in 0..bucket.len() {
            for right in left + 1..bucket.len() {
                let left_book = &books[groups[bucket[left]][0]];
                let right_book = &books[groups[bucket[right]][0]];
                let left_base = work_base_key(&left_book.title);
                let right_base = work_base_key(&right_book.title);
                let left_is_base = normalize_work_text(&left_book.title) == left_base;
                let right_is_base = normalize_work_text(&right_book.title) == right_base;
                let edition_variant = left_base == right_base
                    && ((generic_edition_suffix(&left_book.title) && right_is_base)
                        || (generic_edition_suffix(&right_book.title) && left_is_base));
                if (related_title(&left_book.title, &right_book.title) || edition_variant)
                    && authors_compatible(left_book.author.as_deref(), right_book.author.as_deref())
                {
                    union(&mut parent, bucket[left], bucket[right]);
                }
            }
        }
    }
    let mut roots = HashMap::<usize, usize>::new();
    for (group_index, group) in groups.iter().enumerate() {
        let root = find(&mut parent, group_index);
        let next = roots.len();
        let work_group = *roots.entry(root).or_insert(next);
        for &book_index in group {
            books[book_index].work_group = work_group;
        }
    }
}

pub(crate) fn preferred_edition<'a>(editions: &[&'a Book]) -> &'a Book {
    editions
        .iter()
        .copied()
        .find(|book| book.format.eq_ignore_ascii_case("EPUB") && book.error.is_none())
        .unwrap_or(editions[0])
}

pub(crate) fn normalize_work_text(value: &str) -> String {
    let lower = value.trim().to_lowercase();
    let lower = lower.strip_prefix("the ").unwrap_or(&lower);
    lower
        .chars()
        .filter(|character| character.is_alphanumeric())
        .collect()
}

pub(crate) fn count_books(library: &crate::harbinger::ConfigLibrary) -> usize {
    let mut files = HashSet::new();
    for root in &library.folders {
        let mut collected = Vec::new();
        collect_books(root, &mut collected);
        for path in collected {
            files.insert(std::fs::canonicalize(&path).unwrap_or(path));
        }
    }
    files.len()
}

fn series_from_filename(path: &Path) -> Option<String> {
    let stem = path.file_stem().and_then(|stem| stem.to_str())?;
    if let Some(start) = stem.find('[') {
        if let Some(end) = stem[start + 1..].find(']') {
            let bracket = stem[start + 1..start + 1 + end].trim();
            let sequence = bracket.trim_start_matches('#');
            if !sequence.is_empty()
                && sequence
                    .chars()
                    .all(|character| character.is_ascii_digit() || character == '.')
            {
                let prefix = stem[..start]
                    .trim()
                    .trim_end_matches(['-', '_', ',', ':', ' ']);
                if !prefix.is_empty() {
                    return Some(format!(
                        "{prefix} #{}",
                        normalize_series_number(sequence)
                    ));
                }
            }
            if let Some(series) = parse_series_text(bracket) {
                return Some(series);
            }
        }
    }
    let folder = path.parent()?.file_name()?.to_str()?;
    if folder.contains('#') || folder.to_ascii_lowercase().contains(" book ") {
        if let Some(series) = parse_series_text(folder) {
            return Some(series);
        }
    }
    let title = stem
        .split_once(" - ")
        .map(|(_, title)| title)
        .unwrap_or(stem);
    series_with_index_from_title(title)
}

fn series_with_index_from_title(value: &str) -> Option<String> {
    let value = value.split(':').next()?.trim();
    let value = value
        .rsplit_once(" (")
        .filter(|(_, suffix)| suffix.ends_with(')'))
        .map(|(title, _)| title)
        .unwrap_or(value);
    let mut parts = value.rsplitn(2, char::is_whitespace);
    let last = parts.next().unwrap_or_default();
    let name = parts
        .next()
        .unwrap_or_default()
        .trim_end_matches([',', ' ']);
    let sequence = last.trim_start_matches('#');
    if name.split_whitespace().count() >= 2 && is_series_number(sequence) {
        return Some(format!("{name} #{}", normalize_series_number(sequence)));
    }
    None
}

fn is_series_number(value: &str) -> bool {
    !value.is_empty()
        && value.chars().any(|character| character.is_ascii_digit())
        && value
            .chars()
            .all(|character| character.is_ascii_digit() || character == '.')
        && value.matches('.').count() <= 1
}

fn parse_series_text(value: &str) -> Option<String> {
    let value = value.trim().trim_matches(['[', ']', '(', ')']);
    if value.is_empty() {
        return None;
    }
    // `[Discworld 30 - Tiffany Aching 01]`: the leading label carries the
    // primary series and number; the trailing part names a subseries.
    if let Some((primary, _subseries)) = value.split_once(" - ") {
        let primary = primary.trim();
        if let Some(series) = parse_series_with_sequence(primary) {
            return Some(series);
        }
    }
    if let Some(series) = parse_series_with_sequence(value) {
        return Some(series);
    }
    Some(value.to_owned())
}

fn parse_series_with_sequence(value: &str) -> Option<String> {
    let lower = value.to_ascii_lowercase();
    if let Some(index) = lower.rfind(" book ") {
        let name = value[..index].trim_end_matches([',', ' ']);
        let sequence = value[index + 6..].trim().trim_start_matches('#');
        if !name.is_empty() && is_series_number(sequence) {
            return Some(format!("{name} #{}", normalize_series_number(sequence)));
        }
    }
    let mut parts = value.rsplitn(2, char::is_whitespace);
    let last = parts.next().unwrap_or_default();
    let name = parts
        .next()
        .unwrap_or_default()
        .trim_end_matches([',', ' ']);
    let sequence = last.trim_start_matches('#');
    if !name.is_empty() && is_series_number(sequence) {
        return Some(format!("{name} #{}", normalize_series_number(sequence)));
    }
    None
}

fn normalize_series_number(value: &str) -> String {
    let value = value.trim().trim_start_matches('#');
    if let Ok(number) = value.parse::<f64>() {
        if number.fract() == 0.0 {
            return format!("{}", number as i64);
        }
    }
    value.to_owned()
}

pub(crate) fn merge_series(
    embedded: Option<String>,
    stored: Option<String>,
    filename: Option<String>,
) -> Option<String> {
    let with_missing_index = |base: String, extra: Option<String>| {
        // Normalize with the shared parser (@rules.dry): a malformed base such
        // as `Discworld (10` or `Discworld -- 13` already carries its sequence,
        // so it is normalized directly instead of being treated as index-less
        // and given a second `#N` suffix appended to the raw base.
        let (clean_base, existing) = crate::harbinger::library_sort::series_parts(&base);
        if existing.is_some() {
            return crate::harbinger::library_sort::series_link_title(&base);
        }
        let Some(extra) = extra else {
            return base;
        };
        let (extra_name, extra_index) = crate::harbinger::library_sort::series_parts(&extra);
        let Some(extra_index) = extra_index else {
            return base;
        };
        if !same_series_name(&clean_base, &extra_name) {
            return base;
        }
        format!(
            "{} #{}",
            clean_base,
            crate::harbinger::library_sort::format_series_number(extra_index)
        )
    };
    if let Some(embedded) = embedded {
        return Some(with_missing_index(embedded, stored.or(filename)));
    }
    if let Some(stored) = stored {
        return Some(with_missing_index(stored, filename));
    }
    filename
}

fn same_series_name(left: &str, right: &str) -> bool {
    let left = normalize_series_name(left);
    let right = normalize_series_name(right);
    !left.is_empty() && !right.is_empty() && (left.contains(&right) || right.contains(&left))
}

fn normalize_series_name(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .filter(|character| character.is_alphanumeric())
        .collect()
}

pub(crate) fn is_readable_format(format: &str) -> bool {
    ["EPUB", "PDF", "MOBI", "AZW", "AZW3", "CBZ", "FB2"]
        .iter()
        .any(|candidate| format.eq_ignore_ascii_case(candidate))
}

fn is_book_file(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "epub" | "pdf" | "cbz" | "cbr" | "cb7" | "mobi" | "azw" | "azw3" | "fb2"
            )
        })
}
