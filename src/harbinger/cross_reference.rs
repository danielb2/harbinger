//! One shared, cached resolver for "the same work in another place".
//!
//! Every web surface asks this module instead of matching per page. The index
//! is built from the already-cached book/audiobook catalogs plus the in-memory
//! media snapshot, so resolving links performs no per-item file reads and no
//! provider requests.

use crate::audiobookshelf::catalog::Catalog as AudiobookCatalog;
use crate::books::catalog::Catalog as BookCatalog;
use crate::harbinger::{
    media_in_library, media_snapshot, plex_tv_show_groups, title_year, url_encode, AppState,
    Config, Media,
};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const CACHE_TTL: Duration = Duration::from_secs(15);
const MAX_DETAIL_LINKS: usize = 8;
const MAX_CARD_LINKS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RelatedKind {
    Movie,
    Tv,
    Book,
    Audiobook,
}

impl RelatedKind {
    fn label(self) -> &'static str {
        match self {
            Self::Movie => "Movie",
            Self::Tv => "TV",
            Self::Book => "Book",
            Self::Audiobook => "Audiobook",
        }
    }

    fn is_text(self) -> bool {
        matches!(self, Self::Book | Self::Audiobook)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RelatedLink {
    pub(crate) kind: RelatedKind,
    pub(crate) title: String,
    pub(crate) library: String,
    pub(crate) href: String,
    pub(crate) cover: Option<String>,
}

pub(crate) struct Identity<'a> {
    pub(crate) kind: RelatedKind,
    pub(crate) title: &'a str,
    pub(crate) author: Option<&'a str>,
    pub(crate) year: Option<u32>,
    pub(crate) isbn: Option<&'a str>,
    pub(crate) asin: Option<&'a str>,
    pub(crate) series: Option<&'a str>,
    pub(crate) content_hash: Option<&'a str>,
    pub(crate) library_index: usize,
    pub(crate) self_key: String,
}

#[derive(Clone)]
struct Entry {
    kind: RelatedKind,
    title: String,
    norm_title: String,
    author: Option<String>,
    year: Option<u32>,
    isbn: Option<String>,
    asin: Option<String>,
    series: Vec<String>,
    content_hash: Option<String>,
    library_index: usize,
    library: String,
    href: String,
    cover: Option<String>,
    self_key: String,
}

#[derive(Default)]
struct Index {
    entries: Vec<Entry>,
    by_title: HashMap<String, Vec<usize>>,
    by_isbn: HashMap<String, Vec<usize>>,
    by_asin: HashMap<String, Vec<usize>>,
}

impl Index {
    fn new(entries: Vec<Entry>) -> Self {
        let mut by_title = HashMap::<String, Vec<usize>>::new();
        let mut by_isbn = HashMap::<String, Vec<usize>>::new();
        let mut by_asin = HashMap::<String, Vec<usize>>::new();
        for (index, entry) in entries.iter().enumerate() {
            by_title
                .entry(entry.norm_title.clone())
                .or_default()
                .push(index);
            if let Some(isbn) = entry.isbn.as_ref() {
                by_isbn.entry(isbn.clone()).or_default().push(index);
            }
            if let Some(asin) = entry.asin.as_ref() {
                by_asin.entry(asin.clone()).or_default().push(index);
            }
        }
        Self {
            entries,
            by_title,
            by_isbn,
            by_asin,
        }
    }

    fn lookup(&self, identity: &Identity<'_>) -> Vec<RelatedLink> {
        let norm_title = normalize_title(identity.title);
        if norm_title.is_empty() {
            return Vec::new();
        }
        let mut candidates = HashSet::<usize>::new();
        if let Some(indexes) = self.by_title.get(&norm_title) {
            candidates.extend(indexes.iter().copied());
        }
        if let Some(isbn) = normalize_isbn(identity.isbn) {
            if let Some(indexes) = self.by_isbn.get(&isbn) {
                candidates.extend(indexes.iter().copied());
            }
        }
        if let Some(asin) = normalize_asin(identity.asin) {
            if let Some(indexes) = self.by_asin.get(&asin) {
                candidates.extend(indexes.iter().copied());
            }
        }
        let mut seen_hashes = HashSet::new();
        let mut links = Vec::new();
        for index in candidates {
            let Some(entry) = self.entries.get(index) else {
                continue;
            };
            if entry.self_key == identity.self_key {
                continue;
            }
            if entry.kind == identity.kind && entry.library_index == identity.library_index {
                continue;
            }
            if identity.content_hash.is_some()
                && identity.content_hash == entry.content_hash.as_deref()
            {
                continue;
            }
            if !corroborated(identity, entry) {
                continue;
            }
            if let Some(content_hash) = entry.content_hash.as_ref() {
                if !seen_hashes.insert(content_hash.clone()) {
                    continue;
                }
            }
            links.push(RelatedLink {
                kind: entry.kind,
                title: entry.title.clone(),
                library: entry.library.clone(),
                href: entry.href.clone(),
                cover: entry.cover.clone(),
            });
        }
        links.sort_by(|left, right| left.href.cmp(&right.href));
        links.dedup_by(|left, right| left.href == right.href);
        links.truncate(MAX_DETAIL_LINKS);
        links
    }
}

struct CacheEntry {
    signature: String,
    created: Instant,
    index: Arc<Index>,
}

static INDEX_CACHE: OnceLock<Mutex<Option<CacheEntry>>> = OnceLock::new();
static BOOKS_REFRESH: AtomicBool = AtomicBool::new(false);

pub(crate) fn links_for(state: &AppState, identity: &Identity<'_>) -> Vec<RelatedLink> {
    index_for(state).lookup(identity)
}

fn index_for(state: &AppState) -> Arc<Index> {
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return Arc::new(Index::default());
    };
    let media = media_snapshot(state);
    let books = crate::books::catalog::Catalog::cached(state);
    if books.is_none() {
        refresh_books_in_background(state);
    }
    let audiobooks = crate::audiobookshelf::catalog::Catalog::cached(state);
    let signature = signature(&config, &media, books.as_deref(), audiobooks.as_deref());
    let cache = INDEX_CACHE.get_or_init(Default::default);
    if let Ok(guard) = cache.lock() {
        if let Some(entry) = guard.as_ref() {
            if entry.signature == signature && entry.created.elapsed() < CACHE_TTL {
                return entry.index.clone();
            }
        }
    }
    let index = Arc::new(build_index(
        &config,
        &media,
        books.as_deref(),
        audiobooks.as_deref(),
    ));
    if let Ok(mut guard) = cache.lock() {
        *guard = Some(CacheEntry {
            signature,
            created: Instant::now(),
            index: index.clone(),
        });
    }
    index
}

/// The book catalog expires after its TTL. A page that is not itself a book
/// page must still be able to link to books, so nudge one background rebuild
/// instead of doing the scan on the request path.
fn refresh_books_in_background(state: &AppState) {
    if BOOKS_REFRESH.swap(true, Ordering::AcqRel) {
        return;
    }
    let Ok(handle) = tokio::runtime::Handle::try_current() else {
        BOOKS_REFRESH.store(false, Ordering::Release);
        return;
    };
    let state = state.clone();
    handle.spawn(async move {
        let _ = crate::books::catalog::Catalog::load_async(&state).await;
        BOOKS_REFRESH.store(false, Ordering::Release);
    });
}

fn signature(
    config: &Config,
    media: &[Media],
    books: Option<&BookCatalog>,
    audiobooks: Option<&AudiobookCatalog>,
) -> String {
    let mut signature = format!("{}|{}|", config.libraries.len(), media.len());
    for library in &config.libraries {
        signature.push_str(&library.name);
        signature.push(':');
        signature.push_str(&library.kind);
        signature.push(':');
        signature.push_str(&library.folders.len().to_string());
        signature.push(';');
    }
    if let Some(books) = books {
        signature.push_str(&format!("b{};", books.books.len()));
    }
    if let Some(audiobooks) = audiobooks {
        for library in &audiobooks.libraries {
            signature.push_str(&format!("a{};", library.items.len()));
        }
    }
    signature
}

fn build_index(
    config: &Config,
    media: &[Media],
    books: Option<&BookCatalog>,
    audiobooks: Option<&AudiobookCatalog>,
) -> Index {
    let mut entries = Vec::new();
    if let Some(books) = books {
        for editions in books.works(books.books.iter()) {
            let mut per_library = BTreeMap::<usize, &crate::books::catalog::Book>::new();
            for edition in editions.iter() {
                per_library.entry(edition.library_index).or_insert(edition);
            }
            for (library_index, book) in per_library {
                if !config
                    .libraries
                    .get(library_index)
                    .is_some_and(|library| library.enabled)
                {
                    continue;
                }
                entries.push(Entry {
                    kind: RelatedKind::Book,
                    title: book.title.clone(),
                    norm_title: normalize_title(&book.title),
                    author: non_empty(book.author.clone()),
                    year: book.published_year.as_deref().and_then(parse_year),
                    isbn: normalize_isbn(book.isbn.as_deref()),
                    asin: None,
                    series: book.series.as_deref().map(series_key).into_iter().collect(),
                    content_hash: Some(book.content_hash.clone()),
                    library_index,
                    library: book.library_name.clone(),
                    href: book.overview_href(),
                    cover: book.cover_url(),
                    self_key: book_self_key(library_index, &book.rel_path),
                });
            }
        }
    }
    if let Some(audiobooks) = audiobooks {
        for library in &audiobooks.libraries {
            if !config
                .libraries
                .get(library.source_index)
                .is_some_and(|library| library.enabled)
            {
                continue;
            }
            for item in &library.items {
                let (folder_index, relative) = audiobook_location(library, item);
                let cover = item.cover_path.as_ref().map(|_| {
                    crate::harbinger::artwork_url_with_version(
                        &relative,
                        Some(library.source_index),
                        (folder_index > 0).then_some(folder_index),
                        "cover",
                        item.cover_version,
                    )
                });
                entries.push(Entry {
                    kind: RelatedKind::Audiobook,
                    title: item.title.clone(),
                    norm_title: normalize_title(&item.title),
                    author: non_empty(Some(item.author.clone())),
                    year: parse_year(&item.metadata.published_year)
                        .or_else(|| parse_year(&item.metadata.published_date)),
                    isbn: normalize_isbn(Some(item.metadata.isbn.as_str())),
                    asin: normalize_asin(Some(item.metadata.asin.as_str())),
                    series: item
                        .metadata
                        .series
                        .iter()
                        .map(|value| series_key(value))
                        .collect(),
                    content_hash: None,
                    library_index: library.source_index,
                    library: library.name.clone(),
                    href: audiobook_href(library.source_index, folder_index, &relative),
                    cover,
                    self_key: audiobook_self_key(library.source_index, &item.rel_path),
                });
            }
        }
    }
    for (library_index, library) in config.libraries.iter().enumerate() {
        if !library.enabled || library.kind != "movie" {
            continue;
        }
        for item in media.iter().filter(|item| media_in_library(item, library)) {
            let Some(root) = library
                .folders
                .iter()
                .find(|root| item.path.starts_with(root))
            else {
                continue;
            };
            let Ok(relative) = item.path.strip_prefix(root) else {
                continue;
            };
            let relative = relative.to_string_lossy().into_owned();
            entries.push(Entry {
                kind: RelatedKind::Movie,
                title: item.title.clone(),
                norm_title: normalize_title(&item.title),
                author: None,
                year: title_year(&item.title),
                isbn: None,
                asin: None,
                series: Vec::new(),
                content_hash: None,
                library_index,
                library: library.name.clone(),
                href: format!("/?library={library_index}&path={}", url_encode(&relative)),
                cover: None,
                self_key: movie_self_key(library_index, &relative),
            });
        }
    }
    for (library_index, library) in config.libraries.iter().enumerate() {
        if !library.enabled || library.kind != "tv" {
            continue;
        }
        let shows = plex_tv_show_groups(
            library_index + 1,
            &library.folders,
            media.iter().filter(|item| media_in_library(item, library)),
        );
        for show in shows {
            let Some(representative) = show.episodes.first() else {
                continue;
            };
            let Some(root) = library
                .folders
                .iter()
                .find(|root| representative.path.starts_with(root))
            else {
                continue;
            };
            let Ok(relative) = representative.path.strip_prefix(root) else {
                continue;
            };
            let Some(show_component) = relative.components().next() else {
                continue;
            };
            let show_path = show_component.as_os_str().to_string_lossy().into_owned();
            entries.push(Entry {
                kind: RelatedKind::Tv,
                title: show.title.clone(),
                norm_title: normalize_title(&show.title),
                author: None,
                year: title_year(&show.title),
                isbn: None,
                asin: None,
                series: Vec::new(),
                content_hash: None,
                library_index,
                library: library.name.clone(),
                href: format!("/?library={library_index}&path={}", url_encode(&show_path)),
                cover: None,
                self_key: tv_self_key(library_index, &show_path),
            });
        }
    }
    Index::new(entries)
}

fn audiobook_location<'a>(
    library: &'a crate::audiobookshelf::catalog::Library,
    item: &crate::audiobookshelf::catalog::Item,
) -> (usize, std::path::PathBuf) {
    library
        .folders
        .iter()
        .enumerate()
        .find_map(|(index, folder)| {
            item.path
                .strip_prefix(std::path::Path::new(&folder.full_path))
                .ok()
                .map(|relative| (index, relative.to_path_buf()))
        })
        .unwrap_or_else(|| (0, std::path::PathBuf::from(&item.rel_path)))
}

fn audiobook_href(library: usize, folder_index: usize, relative: &std::path::Path) -> String {
    let folder_query = (folder_index > 0)
        .then(|| format!("folder={folder_index}&"))
        .unwrap_or_default();
    format!(
        "/?library={library}&{folder_query}path={}",
        url_encode(&relative.to_string_lossy())
    )
}

pub(crate) fn book_identity(book: &crate::books::catalog::Book) -> Identity<'_> {
    Identity {
        kind: RelatedKind::Book,
        title: &book.title,
        author: book.author.as_deref(),
        year: book.published_year.as_deref().and_then(parse_year),
        isbn: book.isbn.as_deref(),
        asin: None,
        series: book.series.as_deref(),
        content_hash: Some(&book.content_hash),
        library_index: book.library_index,
        self_key: book_self_key(book.library_index, &book.rel_path),
    }
}

pub(crate) fn audiobook_identity(
    library_index: usize,
    item: &crate::audiobookshelf::catalog::Item,
) -> Identity<'_> {
    Identity {
        kind: RelatedKind::Audiobook,
        title: &item.title,
        author: Some(item.author.as_str()),
        year: parse_year(&item.metadata.published_year)
            .or_else(|| parse_year(&item.metadata.published_date)),
        isbn: Some(item.metadata.isbn.as_str()),
        asin: Some(item.metadata.asin.as_str()),
        series: item.metadata.series.first().map(String::as_str),
        content_hash: None,
        library_index,
        self_key: audiobook_self_key(library_index, &item.rel_path),
    }
}

pub(crate) fn movie_identity<'a>(
    library_index: usize,
    relative: &str,
    title: &'a str,
    year: Option<u32>,
) -> Identity<'a> {
    Identity {
        kind: RelatedKind::Movie,
        title,
        author: None,
        year,
        isbn: None,
        asin: None,
        series: None,
        content_hash: None,
        library_index,
        self_key: movie_self_key(library_index, relative),
    }
}

pub(crate) fn tv_identity<'a>(
    library_index: usize,
    show_path: &str,
    title: &'a str,
    year: Option<u32>,
) -> Identity<'a> {
    Identity {
        kind: RelatedKind::Tv,
        title,
        author: None,
        year,
        isbn: None,
        asin: None,
        series: None,
        content_hash: None,
        library_index,
        self_key: tv_self_key(library_index, show_path),
    }
}

fn book_self_key(library_index: usize, rel_path: &str) -> String {
    format!("book:{library_index}:{rel_path}")
}

fn audiobook_self_key(library_index: usize, rel_path: &str) -> String {
    format!("audiobook:{library_index}:{rel_path}")
}

fn movie_self_key(library_index: usize, relative: &str) -> String {
    format!("movie:{library_index}:{relative}")
}

fn tv_self_key(library_index: usize, show_path: &str) -> String {
    format!("tv:{library_index}:{show_path}")
}

fn corroborated(identity: &Identity<'_>, entry: &Entry) -> bool {
    let isbn_matches = match (normalize_isbn(identity.isbn), entry.isbn.as_ref()) {
        (Some(left), Some(right)) => &left == right,
        _ => false,
    };
    let asin_matches = match (normalize_asin(identity.asin), entry.asin.as_ref()) {
        (Some(left), Some(right)) => &left == right,
        _ => false,
    };
    if isbn_matches || asin_matches {
        return true;
    }
    let norm_title = normalize_title(identity.title);
    if norm_title.is_empty() || norm_title != entry.norm_title {
        return false;
    }
    if identity.kind.is_text() && entry.kind.is_text() {
        if author_compatible(identity.author, entry.author.as_deref()) {
            return true;
        }
        if identity.year.is_some() && identity.year == entry.year {
            return true;
        }
        return series_compatible(identity.series, &entry.series);
    }
    if !identity.kind.is_text() && !entry.kind.is_text() {
        return match (identity.year, entry.year) {
            (Some(left), Some(right)) => left == right,
            _ => true,
        };
    }
    // A video work has no author. An exact normalized title is the identity
    // signal for the movie/TV side of an adaptation.
    true
}

fn author_compatible(left: Option<&str>, right: Option<&str>) -> bool {
    let (Some(left), Some(right)) = (left, right) else {
        return false;
    };
    let left = author_tokens(left);
    let right = author_tokens(right);
    if left.is_empty() || right.is_empty() {
        return false;
    }
    if left == right || left.is_subset(&right) || right.is_subset(&left) {
        return true;
    }
    left.intersection(&right).count() >= 2
}

fn author_tokens(value: &str) -> HashSet<String> {
    value
        .split(|character: char| !character.is_alphanumeric() && character != '\'')
        .filter(|token| token.chars().count() > 1)
        .map(|token| token.trim_matches('\'').to_lowercase())
        .filter(|token| !token.is_empty())
        .collect()
}

fn series_compatible(left: Option<&str>, right: &[String]) -> bool {
    let Some(left) = left else {
        return false;
    };
    let left = series_key(left);
    !left.is_empty() && right.iter().any(|right| &left == right)
}

fn series_key(value: &str) -> String {
    crate::books::catalog::normalize_work_text(&crate::books::api::series_base(value))
}

fn parse_year(value: &str) -> Option<u32> {
    title_year(value)
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|value| !value.trim().is_empty())
}

fn normalize_title(value: &str) -> String {
    let value = strip_year_suffix(value);
    let mut tokens = value
        .split(|character: char| !character.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(|token| token.to_lowercase())
        .collect::<Vec<_>>();
    if tokens.first().is_some_and(|token| token == "the") {
        tokens.remove(0);
    }
    let kept = tokens
        .iter()
        .enumerate()
        .filter(|(index, token)| !(*index > 0 && is_year(token)))
        .filter(|(_, token)| !is_release_noise(token))
        .map(|(_, token)| token.as_str())
        .collect::<Vec<_>>();
    if kept.is_empty() {
        return crate::books::catalog::normalize_work_text(value);
    }
    kept.join("")
}

fn is_release_noise(token: &str) -> bool {
    matches!(
        token,
        "480p"
            | "720p"
            | "1080p"
            | "2160p"
            | "4k"
            | "bluray"
            | "blu"
            | "ray"
            | "webrip"
            | "web"
            | "hdtv"
            | "dvdrip"
            | "brrip"
            | "hdrip"
            | "x264"
            | "x265"
            | "h264"
            | "h265"
            | "hevc"
            | "avc"
            | "aac"
            | "ac3"
            | "dts"
            | "truehd"
            | "atmos"
            | "remux"
            | "proper"
            | "repack"
    )
}

fn strip_year_suffix(value: &str) -> &str {
    let mut value = value.trim();
    for _ in 0..2 {
        let stripped = value
            .strip_suffix(')')
            .and_then(|head| head.rsplit_once('('))
            .or_else(|| {
                value
                    .strip_suffix(']')
                    .and_then(|head| head.rsplit_once('['))
            });
        if let Some((head, year)) = stripped {
            if is_year(year.trim()) {
                value = head.trim_end_matches([' ', '-', ':']);
                continue;
            }
        }
        let trimmed = value.trim_end();
        // Only split when the final four bytes are ASCII digits. Slicing at
        // `len - 4` blindly panics on titles whose last four bytes start in the
        // middle of a multi-byte character (for example "Sä 12").
        if trimmed.len() >= 5
            && trimmed.as_bytes()[trimmed.len() - 4..]
                .iter()
                .all(u8::is_ascii_digit)
        {
            let (head, year) = trimmed.split_at(trimmed.len() - 4);
            if is_year(year) && head.ends_with([' ', '-', ':']) {
                value = head.trim_end_matches([' ', '-', ':']);
                continue;
            }
        }
        break;
    }
    value
}

fn is_year(value: &str) -> bool {
    value.len() == 4
        && value.chars().all(|character| character.is_ascii_digit())
        && value
            .parse::<u32>()
            .is_ok_and(|year| (1888..=2100).contains(&year))
}

fn normalize_isbn(value: Option<&str>) -> Option<String> {
    let value = value?;
    let normalized = value
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_uppercase();
    (!normalized.is_empty()).then_some(normalized)
}

fn normalize_asin(value: Option<&str>) -> Option<String> {
    let value = value?;
    let normalized = value
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_uppercase();
    (!normalized.is_empty()).then_some(normalized)
}

pub(crate) fn detail_section(links: &[RelatedLink]) -> String {
    if links.is_empty() {
        return String::new();
    }
    let items = links
        .iter()
        .take(MAX_DETAIL_LINKS)
        .map(|link| {
            let cover = link
                .cover
                .as_deref()
                .map(|url| {
                    format!(
                        r#"<img class="related-cover" src="{}" alt="" loading="lazy">"#,
                        crate::harbinger::html(url)
                    )
                })
                .unwrap_or_default();
            format!(
                r#"<a class="related-link" data-spa-link href="{}" title="{} in {}">{}{} · {}</a>"#,
                crate::harbinger::html(&link.href),
                crate::harbinger::html(&link.title),
                crate::harbinger::html(&link.library),
                cover,
                crate::harbinger::html(link.kind.label()),
                crate::harbinger::html(&link.library)
            )
        })
        .collect::<String>();
    format!(
        r#"<section class="related-section"><h2>Also available as</h2><div class="related-links">{items}</div></section>"#
    )
}

pub(crate) fn card_links(links: &[RelatedLink]) -> String {
    if links.is_empty() {
        return String::new();
    }
    let items = links
        .iter()
        .take(MAX_CARD_LINKS)
        .map(|link| {
            format!(
                r#"<a class="media-card-related-link" data-spa-link href="{}" title="{} in {}">{} · {}</a>"#,
                crate::harbinger::html(&link.href),
                crate::harbinger::html(&link.title),
                crate::harbinger::html(&link.library),
                crate::harbinger::html(link.kind.label()),
                crate::harbinger::html(&link.library)
            )
        })
        .collect::<String>();
    format!(r#"<div class="media-card-related">{items}</div>"#)
}

/// JSON form of the card links, for the client-side SPA renderers.
pub(crate) fn links_json(links: &[RelatedLink]) -> serde_json::Value {
    let items = links
        .iter()
        .map(|link| {
            let kind = match link.kind {
                RelatedKind::Movie => "movie",
                RelatedKind::Tv => "tv",
                RelatedKind::Book => "book",
                RelatedKind::Audiobook => "audiobook",
            };
            serde_json::json!({
                "kind": kind,
                "title": link.title,
                "library": link.library,
                "href": link.href,
                "cover": link.cover,
            })
        })
        .collect::<Vec<_>>();
    serde_json::Value::Array(items)
}

pub(crate) fn style() -> &'static str {
    r#".related-section{grid-column:1/-1;margin-top:2rem}.related-section h2{margin:0 0 .7rem;font-size:1.15rem}.related-links{display:flex;flex-wrap:wrap;gap:.5rem}.related-link{display:inline-flex;align-items:center;gap:.6rem;padding:.55rem .75rem;border:1px solid #374151;border-radius:.45rem;background:#111827;color:#93c5fd;text-decoration:none}.related-cover{width:2.4rem;height:3.4rem;object-fit:cover;border-radius:.25rem;background:#0b1020}.media-card-related{display:flex;flex-direction:column;align-items:center;gap:.1rem;margin-top:.2rem}.media-card-related-link{display:block;max-width:100%;overflow:hidden;color:#93c5fd;font-size:.68rem;line-height:1.2;text-decoration:none;text-overflow:ellipsis;white-space:nowrap}.media-card-related-link:hover{text-decoration:underline}"#
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity<'a>(title: &'a str, author: Option<&'a str>, year: Option<u32>) -> Identity<'a> {
        Identity {
            kind: RelatedKind::Book,
            title,
            author,
            year,
            isbn: None,
            asin: None,
            series: None,
            content_hash: None,
            library_index: 0,
            self_key: "book:0:self".to_owned(),
        }
    }

    fn entry(kind: RelatedKind, title: &str, author: Option<&str>, year: Option<u32>) -> Entry {
        Entry {
            kind,
            title: title.to_owned(),
            norm_title: normalize_title(title),
            author: author.map(str::to_owned),
            year,
            isbn: None,
            asin: None,
            series: Vec::new(),
            content_hash: None,
            library_index: 1,
            library: "Other".to_owned(),
            href: "/?library=1&path=x".to_owned(),
            cover: None,
            self_key: "other".to_owned(),
        }
    }

    #[test]
    fn textual_works_need_corroboration() {
        let book = identity("Ender's Game", Some("Orson Scott Card"), Some(1985));
        let same_author = entry(
            RelatedKind::Audiobook,
            "Ender's Game",
            Some("Orson Scott Card"),
            Some(2004),
        );
        assert!(corroborated(&book, &same_author));
        let unrelated = entry(
            RelatedKind::Audiobook,
            "Ender's Game",
            Some("Someone Else"),
            Some(2004),
        );
        assert!(!corroborated(&book, &unrelated));
        let same_year = entry(
            RelatedKind::Audiobook,
            "Ender's Game",
            Some("Someone Else"),
            Some(1985),
        );
        assert!(corroborated(&book, &same_year));
    }

    #[test]
    fn video_work_matches_on_title_without_author() {
        let movie = movie_identity(0, "Ender's Game.mkv", "Ender's Game (2013)", Some(2013));
        let book = entry(
            RelatedKind::Book,
            "Ender's Game",
            Some("Orson Scott Card"),
            Some(1985),
        );
        assert!(corroborated(&movie, &book));
    }

    #[test]
    fn same_title_different_video_years_do_not_link() {
        let movie = movie_identity(0, "Dune.mkv", "Dune (1984)", Some(1984));
        let remake = entry(RelatedKind::Movie, "Dune (2021)", None, Some(2021));
        assert!(!corroborated(&movie, &remake));
    }

    #[test]
    fn identical_content_is_not_cross_referenced() {
        let mut one = entry(
            RelatedKind::Book,
            "Ender's Game",
            Some("Orson Scott Card"),
            Some(1985),
        );
        one.content_hash = Some("same-content".to_owned());
        one.library_index = 1;
        let mut two = one.clone();
        two.library_index = 2;
        two.href = "/?library=2&path=y".to_owned();
        let index = Index::new(vec![one, two]);
        let mut book = identity("Ender's Game", Some("Orson Scott Card"), Some(1985));
        book.content_hash = Some("same-content");
        assert!(index.lookup(&book).is_empty());
    }

    #[test]
    fn title_normalization_ignores_the_and_year() {
        assert_eq!(normalize_title("The Ender's Game (2013)"), "endersgame");
        assert_eq!(normalize_title("Ender's Game [1985]"), "endersgame");
        assert_eq!(
            normalize_title("The.Silent.Harbor.2024.1080p.BluRay.x264"),
            "silentharbor"
        );
        assert_eq!(normalize_title("1917"), "1917");
    }

    #[test]
    fn title_normalization_handles_multibyte_before_year_suffix() {
        assert_eq!(strip_year_suffix("Sä 12"), "Sä 12");
        assert_eq!(strip_year_suffix("Å 12"), "Å 12");
        assert_eq!(strip_year_suffix("Sä 2024"), "Sä");
        assert_eq!(normalize_title("Sä 12"), "sä12");
    }
}
