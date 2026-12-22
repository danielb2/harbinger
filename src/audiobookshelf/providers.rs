use crate::net::endpoint;
use super::audible;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct MatchedBook {
    pub(crate) provider: String,
    pub(crate) provider_id: String,
    pub(crate) title: String,
    pub(crate) subtitle: Option<String>,
    pub(crate) authors: Vec<String>,
    pub(crate) narrators: Vec<String>,
    pub(crate) series: Vec<String>,
    pub(crate) genres: Vec<String>,
    pub(crate) tags: Vec<String>,
    pub(crate) published_year: Option<String>,
    pub(crate) published_date: Option<String>,
    pub(crate) publisher: Option<String>,
    pub(crate) description: Option<String>,
    pub(crate) isbn: Option<String>,
    pub(crate) asin: Option<String>,
    pub(crate) language: Option<String>,
    pub(crate) explicit: bool,
    pub(crate) abridged: bool,
    pub(crate) cover_url: Option<String>,
    pub(crate) duration_minutes: Option<u64>,
    pub(crate) rating: Option<f64>,
    pub(crate) ratings_count: Option<u64>,
}

impl MatchedBook {
    pub(crate) fn metadata_json(&self) -> serde_json::Value {
        serde_json::json!({
            "title": self.title,
            "subtitle": self.subtitle,
            "authors": self.authors,
            "narrators": self.narrators,
            "series": self.series,
            "genres": self.genres,
            "tags": self.tags,
            "publishedYear": self.published_year,
            "publishedDate": self.published_date,
            "publisher": self.publisher,
            "description": self.description,
            "isbn": self.isbn,
            "asin": self.asin,
            "language": self.language,
            "explicit": self.explicit,
            "abridged": self.abridged,
            "rating": self.rating,
            "ratingsCount": self.ratings_count,
            "matchProvider": (!self.provider.trim().is_empty()).then_some(self.provider.as_str()),
            "matchProviderId": (!self.provider_id.trim().is_empty()).then_some(self.provider_id.as_str())
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Provider {
    Audible,
    ITunes,
    GoogleBooks,
    OpenLibrary,
    FantLab,
}

impl Provider {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Audible => "audible",
            Self::ITunes => "itunes",
            Self::GoogleBooks => "google",
            Self::OpenLibrary => "openlibrary",
            Self::FantLab => "fantlab",
        }
    }

    pub(crate) fn from_key(value: &str) -> Option<Self> {
        match value {
            "audible" => Some(Self::Audible),
            "itunes" => Some(Self::ITunes),
            "google" => Some(Self::GoogleBooks),
            "openlibrary" => Some(Self::OpenLibrary),
            "fantlab" => Some(Self::FantLab),
            _ => None,
        }
    }

    pub(crate) fn display_name(self) -> &'static str {
        match self {
            Self::Audible => "Audible",
            Self::ITunes => "iTunes",
            Self::GoogleBooks => "Google Books",
            Self::OpenLibrary => "Open Library",
            Self::FantLab => "FantLab",
        }
    }
}

/// The public web page for a matched provider entry, or `None` when the
/// provider or its id is unknown. Shared by the overview JSON and the match
/// search results so every surface links to the same entry.
pub(crate) fn provider_entry_url(provider: &str, provider_id: &str) -> Option<String> {
    let id = provider_id.trim();
    if id.is_empty() {
        return None;
    }
    let encode = |value: &str| crate::harbinger::url_encode(value);
    match provider.trim() {
        "openlibrary" => {
            if id.starts_with("http://") || id.starts_with("https://") {
                Some(id.to_owned())
            } else if id.starts_with('/') {
                Some(format!("https://openlibrary.org{id}"))
            } else {
                Some(format!("https://openlibrary.org/works/{}", encode(id)))
            }
        }
        "google" => Some(format!("https://books.google.com/books?id={}", encode(id))),
        "audible" => Some(format!("https://www.audible.com/pd/{}", encode(id))),
        "itunes" => Some(format!(
            "https://books.apple.com/us/audiobook/id{}",
            encode(id)
        )),
        "fantlab" => Some(format!("https://fantlab.ru/work{}", encode(id))),
        _ => None,
    }
}

/// Match search results as JSON, with the provider entry URL attached to
/// each result so the match dialog can link out to the candidate's entry.
pub(crate) fn match_results_json(results: &[MatchedBook]) -> Vec<serde_json::Value> {
    results
        .iter()
        .filter_map(|result| {
            let mut value = serde_json::to_value(result).ok()?;
            if let Some(url) = provider_entry_url(&result.provider, &result.provider_id) {
                value["provider_url"] = serde_json::Value::String(url);
            }
            Some(value)
        })
        .collect()
}

pub(crate) async fn search(
    provider: Provider,
    client: &reqwest::Client,
    title: &str,
    author: &str,
) -> Vec<MatchedBook> {
    for (title, author) in query_terms(title, author) {
        let results = search_once(provider, client, &title, &author).await;
        if !results.is_empty() {
            return results;
        }
    }
    Vec::new()
}

async fn search_once(
    provider: Provider,
    client: &reqwest::Client,
    title: &str,
    author: &str,
) -> Vec<MatchedBook> {
    match provider {
        Provider::Audible => {
            audible::search_books(client, title, author, audible::DEFAULT_REGION).await
        }
        Provider::ITunes => itunes_search(client, title, author).await,
        Provider::GoogleBooks => google_books_search(client, title, author).await,
        Provider::OpenLibrary => open_library_search(client, title, author).await,
        Provider::FantLab => fantlab_search(client, title, author).await,
    }
}

pub(crate) fn query_terms(title: &str, author: &str) -> Vec<(String, String)> {
    let title = title.trim();
    let author = author.trim();
    let mut terms = vec![(title.to_owned(), author.to_owned())];
    let mut push = |candidate_title: &str, candidate_author: &str| {
        let candidate_title = candidate_title.trim();
        if candidate_title.is_empty()
            || terms
                .iter()
                .any(|(existing, _)| existing.eq_ignore_ascii_case(candidate_title))
        {
            return;
        }
        terms.push((
            candidate_title.to_owned(),
            candidate_author.trim().to_owned(),
        ));
    };
    if let Some((main, _subtitle)) = title.split_once(':') {
        push(main, author);
    }
    if title.contains(['(', '[', '{']) {
        let stripped = without_bracket_tags(title);
        let stripped = stripped.split_whitespace().collect::<Vec<_>>().join(" ");
        push(&stripped, author);
    }
    if !author.is_empty() {
        if let Some((main, _subtitle)) = title.split_once(" - ") {
            push(main, author);
        }
    }
    if author.is_empty() {
        if let Some((candidate_author, candidate_title)) = title.split_once(" - ") {
            let candidate_author = candidate_author.trim();
            if plausible_author(candidate_author) {
                push(candidate_title, candidate_author);
            }
        }
    }
    if let Some((cleaned_title, cleaned_author)) = cleaned_scene_spelling(title, author) {
        push(&cleaned_title, &cleaned_author);
    }
    terms
}

/// Format markers and release boilerplate that carry no title meaning in
/// scene-style release names. Bare numbers (sequence positions, years) are
/// dropped separately.
const SCENE_NOISE_WORDS: &[&str] = &[
    "bk", "book", "books", "vol", "vols", "volume", "part", "disc", "cd", "disk", "audio",
    "audiobook", "audiobooks", "unabridged", "abridged", "complete", "unlocked", "retail",
];

/// Drop `(...)`, `[...]`, and `{...}` spans, including a trailing span that
/// never closes (`The.Black.Prism.(NMR`): release-group tags never hold
/// title words.
fn without_bracket_tags(value: &str) -> String {
    let mut result = String::with_capacity(value.len());
    let mut depth = 0usize;
    for character in value.chars() {
        match character {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ => {
                if depth == 0 {
                    result.push(character);
                }
            }
        }
    }
    result
}

/// Scene-style release names pack their words behind punctuation
/// (`Brent.Weeks-Lightbringer.Bk.1-The.Black.Prism.(NMR`): searched verbatim
/// they are one unbreakable token, every provider returns nothing, and the
/// item never matches and never gains a cover. This spelling replaces the
/// punctuation with spaces, drops bracketed release tags, format noise, and
/// bare numbers, and removes the leading author tokens — a relevance search
/// only gets stricter with them — so the same item is searched again as
/// readable words. The raw spelling stays tried first, so anything that
/// matches today is unchanged.
fn cleaned_scene_spelling(title: &str, author: &str) -> Option<(String, String)> {
    if !title.contains(['.', '_']) {
        return None;
    }
    let mut words = without_bracket_tags(title)
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .filter(|word| {
            let lower = word.to_lowercase();
            !SCENE_NOISE_WORDS.contains(&lower.as_str())
                && !word.chars().all(|character| character.is_ascii_digit())
        })
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let author_tokens = author
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| word.to_lowercase())
        .collect::<Vec<_>>();
    if !author_tokens.is_empty() {
        let mut start = 0;
        while start < words.len() && author_tokens.contains(&words[start].to_lowercase()) {
            start += 1;
        }
        words.drain(..start);
    }
    if words.is_empty() {
        return None;
    }
    let cleaned_author = author_tokens.join(" ");
    Some((words.join(" "), cleaned_author))
}

fn plausible_author(value: &str) -> bool {
    let words = value.split_whitespace().count();
    (2..=4).contains(&words) && !value.chars().any(|character| character.is_ascii_digit())
}

pub(crate) async fn lookup(
    provider: Provider,
    client: &reqwest::Client,
    id: &str,
) -> Option<MatchedBook> {
    match provider {
        Provider::Audible => audible::book_by_asin(client, id, audible::DEFAULT_REGION).await,
        Provider::ITunes => itunes_lookup(client, id).await,
        Provider::GoogleBooks => google_books_lookup(client, id).await,
        Provider::OpenLibrary => open_library_lookup(client, id).await,
        Provider::FantLab => fantlab_lookup(client, id).await,
    }
}

const MATCH_STOPWORDS: &[&str] = &[
    "the",
    "a",
    "an",
    "and",
    "or",
    "of",
    "to",
    "in",
    "on",
    "for",
    "with",
    "by",
    "from",
    "at",
    "as",
    "is",
    "it",
    "this",
    "that",
    "book",
    "books",
    "audiobook",
    "audiobooks",
    "novel",
    "unabridged",
    "abridged",
    "complete",
    "edition",
    "series",
    "volume",
    "vol",
    "part",
    "cd",
    "disc",
    "disk",
];

fn match_tokens(value: &str) -> Vec<String> {
    value
        .split(|character: char| !character.is_alphanumeric())
        .map(str::to_lowercase)
        .filter(|token| {
            token.chars().count() >= 3
                && !token.chars().all(|character| character.is_ascii_digit())
                && !MATCH_STOPWORDS.contains(&token.as_str())
        })
        .collect()
}

fn tokens_related(left: &str, right: &str) -> bool {
    if left == right {
        return true;
    }
    let shortest = left.chars().count().min(right.chars().count());
    if shortest >= 4 && (left.starts_with(right) || right.starts_with(left)) {
        return true;
    }
    shortest >= 5
        && crate::plex::api::plex_edit_distance(left, right).is_some_and(|distance| distance <= 1)
}

fn tokens_overlap(query_tokens: &[String], candidate_tokens: &[String]) -> usize {
    query_tokens
        .iter()
        .filter(|query| {
            candidate_tokens
                .iter()
                .any(|candidate| tokens_related(query, candidate))
        })
        .count()
}

/// Automatic matching must not accept a provider result that shares none of
/// the meaningful title, author, or series words with the scanned item.
pub(crate) fn acceptable_match_parts(
    query_title: &str,
    query_author: &str,
    candidate_title: &str,
    candidate_authors: &[String],
    candidate_series: &[String],
) -> bool {
    let title_tokens = match_tokens(query_title);
    let author_tokens = match_tokens(query_author);
    if title_tokens.is_empty() && author_tokens.is_empty() {
        return false;
    }
    let mut candidate_title_tokens = match_tokens(candidate_title);
    let mut candidate_author_tokens = Vec::new();
    for author in candidate_authors {
        candidate_author_tokens.extend(match_tokens(author));
    }
    for series in candidate_series {
        candidate_title_tokens.extend(match_tokens(series));
    }
    if tokens_overlap(&title_tokens, &candidate_title_tokens) > 0 {
        return true;
    }
    !author_tokens.is_empty()
        && tokens_overlap(&author_tokens, &candidate_author_tokens) == author_tokens.len()
}

fn acceptable_match(query_title: &str, query_author: &str, book: &MatchedBook) -> bool {
    acceptable_match_parts(
        query_title,
        query_author,
        &book.title,
        &book.authors,
        &book.series,
    )
}

pub(crate) async fn automatic_match(
    client: &reqwest::Client,
    title: &str,
    author: &str,
    asin: Option<&str>,
    duration_minutes: Option<f64>,
) -> Option<MatchedBook> {
    let terms = query_terms(title, author);
    for (query_title, query_author) in &terms {
        if let Some(book) = audible::find_book(
            client,
            query_title,
            query_author,
            asin,
            audible::DEFAULT_REGION,
            duration_minutes,
        )
        .await
        {
            if acceptable_match(query_title, query_author, &book) {
                return Some(add_cover_fallback(client, book).await);
            }
            tracing::debug!(
                tag = "match",
                query_title = %query_title,
                query_author = %query_author,
                candidate = %book.title,
                "Audible candidate rejected for no title or author overlap"
            );
        }
    }
    for (query_title, query_author) in &terms {
        for provider in [
            Provider::ITunes,
            Provider::GoogleBooks,
            Provider::OpenLibrary,
            Provider::FantLab,
        ] {
            if let Some(book) = match_single_query(provider, client, query_title, query_author).await
            {
                return Some(book);
            }
        }
    }
    tracing::info!(
        tag = "match",
        title = %title,
        author = %author,
        "Audiobook metadata matching found no verified candidate"
    );
    None
}

/// Search and lookup one provider for one query spelling. Only candidates
/// with meaningful title/author/series overlap are accepted, and the chosen
/// candidate is looked up for its full record before being returned.
async fn match_single_query(
    provider: Provider,
    client: &reqwest::Client,
    query_title: &str,
    query_author: &str,
) -> Option<MatchedBook> {
    for candidate in search(provider, client, query_title, query_author).await {
        if !acceptable_match(query_title, query_author, &candidate) {
            tracing::debug!(
                tag = "match",
                provider = provider.key(),
                query_title = %query_title,
                query_author = %query_author,
                candidate = %candidate.title,
                "Audiobook candidate rejected for no title or author overlap"
            );
            continue;
        }
        let book = lookup(provider, client, &candidate.provider_id)
            .await
            .filter(|book| !book.title.trim().is_empty())
            .unwrap_or(candidate);
        if acceptable_match(query_title, query_author, &book) {
            return Some(add_cover_fallback(client, book).await);
        }
        tracing::debug!(
            tag = "match",
            provider = provider.key(),
            query_title = %query_title,
            query_author = %query_author,
            candidate = %book.title,
            "Audiobook lookup rejected for no title or author overlap"
        );
    }
    None
}

/// Match one item against one chosen provider only — no fallback chain.
/// Used by the library re-match action so switching a library to a provider
/// (for example from iTunes matches to Audible) is an explicit choice.
pub(crate) async fn match_with_provider(
    client: &reqwest::Client,
    provider: Provider,
    title: &str,
    author: &str,
    asin: Option<&str>,
    duration_minutes: Option<f64>,
) -> Option<MatchedBook> {
    for (query_title, query_author) in query_terms(title, author) {
        let book = if provider == Provider::Audible {
            audible::find_book(
                client,
                &query_title,
                &query_author,
                asin,
                audible::DEFAULT_REGION,
                duration_minutes,
            )
            .await
        } else {
            match_single_query(provider, client, &query_title, &query_author).await
        };
        let Some(book) = book else { continue };
        if acceptable_match(&query_title, &query_author, &book) {
            return Some(add_cover_fallback(client, book).await);
        }
    }
    None
}

async fn add_cover_fallback(client: &reqwest::Client, mut book: MatchedBook) -> MatchedBook {
    if book.cover_url.is_none() {
        book.cover_url = audiobook_covers(client, &book.title).await;
    }
    book
}

async fn audiobook_covers(client: &reqwest::Client, title: &str) -> Option<String> {
    let response = client
        .get(endpoint("https://api.audiobookcovers.com/cover/bytext/").as_str())
        .query(&[("q", title)])
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    response
        .json::<Vec<AudiobookCover>>()
        .await
        .ok()?
        .into_iter()
        .next()
        .and_then(|cover| cover.versions.png.original)
}

#[derive(Deserialize)]
struct AudiobookCover {
    versions: AudiobookCoverVersions,
}

#[derive(Deserialize)]
struct AudiobookCoverVersions {
    png: AudiobookCoverImage,
}

#[derive(Deserialize)]
struct AudiobookCoverImage {
    original: Option<String>,
}

// ---- iTunes ----

#[derive(Deserialize)]
struct ITunesResponse {
    #[serde(default)]
    results: Vec<ITunesResult>,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct ITunesResult {
    collection_id: Option<u64>,
    collection_name: Option<String>,
    artist_name: Option<String>,
    description: Option<String>,
    release_date: Option<String>,
    primary_genre_name: Option<String>,
    artwork_url_600: Option<String>,
    artwork_url_100: Option<String>,
    artwork_url_30: Option<String>,
}

async fn itunes_search(client: &reqwest::Client, title: &str, author: &str) -> Vec<MatchedBook> {
    let term = if author.trim().is_empty() {
        title.to_owned()
    } else {
        format!("{title} {author}")
    };
    let response = match client
        .get(endpoint("https://itunes.apple.com/search").as_str())
        .query(&[
            ("term", term),
            ("entity", "audiobook".to_owned()),
            ("media", "audiobook".to_owned()),
            ("limit", "10".to_owned()),
        ])
        .send()
        .await
    {
        Ok(response) => response,
        Err(_) => return Vec::new(),
    };
    if !response.status().is_success() {
        return Vec::new();
    }
    response
        .json::<ITunesResponse>()
        .await
        .map(|response| {
            response
                .results
                .into_iter()
                .filter_map(itunes_book)
                .collect()
        })
        .unwrap_or_default()
}

async fn itunes_lookup(client: &reqwest::Client, id: &str) -> Option<MatchedBook> {
    let response = client
        .get(endpoint("https://itunes.apple.com/lookup").as_str())
        .query(&[("id", id), ("entity", "audiobook")])
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    response
        .json::<ITunesResponse>()
        .await
        .ok()?
        .results
        .into_iter()
        .find_map(itunes_book)
}

fn itunes_book(item: ITunesResult) -> Option<MatchedBook> {
    let provider_id = item.collection_id?.to_string();
    let title = item.collection_name?;
    let author = item.artist_name.unwrap_or_default();
    let cover_url = item
        .artwork_url_600
        .or(item.artwork_url_100)
        .or(item.artwork_url_30);
    Some(MatchedBook {
        provider: Provider::ITunes.key().to_owned(),
        provider_id,
        title,
        authors: split_author_names(&author),
        genres: item.primary_genre_name.into_iter().collect(),
        description: item.description,
        published_year: item
            .release_date
            .as_deref()
            .and_then(|date| date.get(..4))
            .map(str::to_owned),
        published_date: item.release_date,
        cover_url,
        ..Default::default()
    })
}

fn split_author_names(value: &str) -> Vec<String> {
    value
        .split([',', '&'])
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

// ---- Google Books ----

#[derive(Deserialize)]
struct GoogleBooksResponse {
    #[serde(default)]
    items: Vec<GoogleVolume>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoogleVolume {
    id: String,
    #[serde(default)]
    volume_info: GoogleVolumeInfo,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
struct GoogleVolumeInfo {
    title: Option<String>,
    subtitle: Option<String>,
    authors: Option<Vec<String>>,
    publisher: Option<String>,
    published_date: Option<String>,
    description: Option<String>,
    industry_identifiers: Option<Vec<GoogleIdentifier>>,
    categories: Option<Vec<String>>,
    average_rating: Option<f64>,
    ratings_count: Option<u64>,
    image_links: Option<GoogleImageLinks>,
}

#[derive(Clone, Debug, Deserialize)]
struct GoogleIdentifier {
    #[serde(rename = "type")]
    kind: String,
    identifier: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GoogleImageLinks {
    thumbnail: Option<String>,
    small_thumbnail: Option<String>,
    medium: Option<String>,
    large: Option<String>,
    extra_large: Option<String>,
}

async fn google_books_search(
    client: &reqwest::Client,
    title: &str,
    author: &str,
) -> Vec<MatchedBook> {
    let mut query = format!("intitle:{title}");
    if !author.trim().is_empty() {
        query.push_str(&format!(" inauthor:{author}"));
    }
    let mut request = client
        .get(endpoint("https://www.googleapis.com/books/v1/volumes").as_str())
        .query(&[("q", query), ("maxResults", "10".to_owned())]);
    if let Ok(key) = std::env::var("GOOGLE_BOOKS_API_KEY") {
        if !key.trim().is_empty() {
            request = request.query(&[("key", key.trim())]);
        }
    }
    let response = match request.send().await {
        Ok(response) => response,
        Err(_) => return Vec::new(),
    };
    if !response.status().is_success() {
        return Vec::new();
    }
    response
        .json::<GoogleBooksResponse>()
        .await
        .map(|response| response.items.into_iter().filter_map(google_book).collect())
        .unwrap_or_default()
}

async fn google_books_lookup(client: &reqwest::Client, id: &str) -> Option<MatchedBook> {
    let response = client
        .get(endpoint(&format!("https://www.googleapis.com/books/v1/volumes/{id}")).as_str())
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let volume = response.json::<GoogleVolume>().await.ok()?;
    google_book(volume)
}

fn google_book(volume: GoogleVolume) -> Option<MatchedBook> {
    let info = volume.volume_info;
    let title = info.title?;
    let cover_url = info.image_links.and_then(|links| {
        [
            links.extra_large,
            links.large,
            links.medium,
            links.thumbnail,
            links.small_thumbnail,
        ]
        .into_iter()
        .flatten()
        .next()
        .map(|url| url.replace("http://", "https://"))
    });
    Some(MatchedBook {
        provider: Provider::GoogleBooks.key().to_owned(),
        provider_id: volume.id,
        title,
        subtitle: info.subtitle,
        authors: info.authors.unwrap_or_default(),
        genres: info.categories.unwrap_or_default(),
        publisher: info.publisher,
        published_date: info.published_date.clone(),
        published_year: info
            .published_date
            .as_deref()
            .and_then(|date| date.get(..4))
            .map(str::to_owned),
        description: info.description,
        isbn: info.industry_identifiers.and_then(|identifiers| {
            identifiers
                .iter()
                .find(|identifier| identifier.kind == "ISBN_13")
                .or_else(|| {
                    identifiers
                        .iter()
                        .find(|identifier| identifier.kind == "ISBN_10")
                })
                .map(|identifier| identifier.identifier.clone())
        }),
        cover_url,
        rating: info.average_rating,
        ratings_count: info.ratings_count,
        ..Default::default()
    })
}

// ---- OpenLibrary ----

#[derive(Deserialize)]
struct OpenLibrarySearchResponse {
    #[serde(default)]
    docs: Vec<OpenLibraryDoc>,
}

#[derive(Deserialize, Default)]
struct OpenLibraryEditionsResponse {
    #[serde(default)]
    entries: Vec<OpenLibraryEdition>,
}

#[derive(Deserialize, Default)]
struct OpenLibraryEdition {
    #[serde(default)]
    series: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Default)]
struct OpenLibraryDoc {
    key: Option<String>,
    title: Option<String>,
    author_name: Option<Vec<String>>,
    first_publish_year: Option<u32>,
    cover_edition_key: Option<String>,
    cover_i: Option<u64>,
    isbn: Option<Vec<String>>,
    publisher: Option<Vec<String>>,
    #[serde(default)]
    subject: Vec<String>,
    #[serde(default)]
    series: Vec<String>,
}

async fn open_library_search(
    client: &reqwest::Client,
    title: &str,
    author: &str,
) -> Vec<MatchedBook> {
    let query = {
        let mut query = vec![
            ("title", title.to_owned()),
            ("limit", "10".to_owned()),
            (
                "fields",
                "key,title,author_name,first_publish_year,cover_edition_key,cover_i,isbn,publisher,subject,series"
                    .to_owned(),
            ),
        ];
        if !author.trim().is_empty() {
            query.push(("author", author.to_owned()));
        }
        query
    };
    let response = match client
        .get(endpoint("https://openlibrary.org/search.json").as_str())
        .query(&query)
        .send()
        .await
    {
        Ok(response) => response,
        Err(_) => return Vec::new(),
    };
    if !response.status().is_success() {
        return Vec::new();
    }
    response
        .json::<OpenLibrarySearchResponse>()
        .await
        .map(|response| {
            response
                .docs
                .into_iter()
                .filter_map(open_library_book)
                .collect()
        })
        .unwrap_or_default()
}

/// OpenLibrary `subjects` as genre names: trimmed, non-empty, and dropping
/// the `series:<name>` entries OpenLibrary mixes into the subject list.
fn open_library_genres(subjects: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut genres = Vec::new();
    for subject in subjects {
        let subject = subject.trim();
        if subject.is_empty()
            || subject.to_ascii_lowercase().starts_with("series:")
            || !seen.insert(subject.to_ascii_lowercase())
        {
            continue;
        }
        genres.push(subject.to_owned());
    }
    genres
}

async fn open_library_lookup(client: &reqwest::Client, id: &str) -> Option<MatchedBook> {
    let key = if id.starts_with('/') {
        id.to_owned()
    } else {
        format!("/works/{id}")
    };
    let response = client
        .get(endpoint(&format!("https://openlibrary.org{key}.json")).as_str())
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let value = response.json::<serde_json::Value>().await.ok()?;
    let title = value.get("title")?.as_str()?.to_owned();
    let description = match value.get("description") {
        Some(serde_json::Value::String(description)) => Some(description.clone()),
        Some(serde_json::Value::Object(description)) => description
            .get("value")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned),
        _ => None,
    };
    let cover_url = value
        .get("covers")
        .and_then(serde_json::Value::as_array)
        .and_then(|covers| covers.iter().find_map(serde_json::Value::as_u64))
        .map(|cover| format!("https://covers.openlibrary.org/b/id/{cover}-L.jpg"));
    let published_year = value
        .get("first_publish_date")
        .and_then(serde_json::Value::as_str)
        .and_then(|date| date.get(..4))
        .map(str::to_owned);
    let strings = |key: &str| {
        value
            .get(key)
            .and_then(serde_json::Value::as_array)
            .map(|values| {
                values
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default()
    };
    let mut series_labels = open_library_edition_series(client, &key).await;
    series_labels.extend(strings("series"));
    // A work record references its authors by key; resolve their names so a
    // manual Open Library match doesn't save an empty author. Bound the
    // lookups so a work with many contributors stays cheap.
    let author_keys = value
        .get("authors")
        .and_then(serde_json::Value::as_array)
        .map(|authors| {
            authors
                .iter()
                .filter_map(|entry| {
                    entry
                        .get("author")
                        .and_then(|author| author.get("key"))
                        .and_then(serde_json::Value::as_str)
                        .map(str::to_owned)
                })
                .take(5)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let mut authors = Vec::new();
    for author_key in author_keys {
        if let Some(name) = open_library_author_name(client, &author_key).await {
            authors.push(name);
        }
    }
    Some(MatchedBook {
        provider: Provider::OpenLibrary.key().to_owned(),
        provider_id: key,
        title,
        description,
        authors,
        genres: open_library_genres(strings("subjects")),
        series: consensus_series_labels(&series_labels),
        published_year,
        cover_url,
        ..Default::default()
    })
}

async fn open_library_author_name(client: &reqwest::Client, key: &str) -> Option<String> {
    let key = if key.starts_with('/') {
        key.to_owned()
    } else {
        format!("/authors/{key}")
    };
    let response = client
        .get(endpoint(&format!("https://openlibrary.org{key}.json")).as_str())
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let value = response.json::<serde_json::Value>().await.ok()?;
    value
        .get("name")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
}

async fn open_library_edition_series(client: &reqwest::Client, work_key: &str) -> Vec<String> {
    let response = match client
        .get(format!(
            "https://openlibrary.org{work_key}/editions.json?limit=100"
        ))
        .send()
        .await
    {
        Ok(response) if response.status().is_success() => response,
        _ => return Vec::new(),
    };
    response
        .json::<OpenLibraryEditionsResponse>()
        .await
        .map(|response| {
            response
                .entries
                .into_iter()
                .flat_map(|edition| edition.series)
                .collect()
        })
        .unwrap_or_default()
}

/// Pick one OpenLibrary series label from the edition records.
///
/// Editions disagree with each other and translations use different series
/// names. A single edition's position is not trusted: the position is emitted
/// only when at least two records agree. The most strongly corroborated series
/// group wins, so a book does not end up with every translated series name.
pub(crate) fn consensus_series_labels(labels: &[String]) -> Vec<String> {
    use std::collections::{BTreeMap, HashMap};

    struct Group {
        name: String,
        labels: usize,
        positions: HashMap<String, usize>,
    }

    let mut groups: BTreeMap<String, Group> = BTreeMap::new();
    for label in labels {
        let Some((name, position)) = parse_series_label_value(label) else {
            continue;
        };
        let key = series_name_key(&name);
        if key.is_empty() {
            continue;
        }
        let entry = groups.entry(key).or_insert_with(|| Group {
            name: name.clone(),
            labels: 0,
            positions: HashMap::new(),
        });
        entry.labels += 1;
        if let Some(position) = position {
            *entry.positions.entry(position).or_default() += 1;
        }
    }
    let mut scored = groups
        .into_values()
        .map(|group| {
            let Some((position, count)) = group.positions.iter().max_by_key(|(_, count)| **count)
            else {
                return (false, group.labels, 0, group.name, None);
            };
            let tied = group
                .positions
                .values()
                .filter(|candidate| *candidate == count)
                .count()
                > 1;
            (
                *count >= 2 && !tied,
                group.labels,
                *count,
                group.name,
                Some(position.clone()),
            )
        })
        .collect::<Vec<_>>();
    scored.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| right.1.cmp(&left.1))
            .then_with(|| right.2.cmp(&left.2))
            .then_with(|| left.3.cmp(&right.3))
    });
    scored
        .into_iter()
        .take(1)
        .map(
            |(consensus, _, _, name, position)| match (consensus, position) {
                (true, Some(position)) => format!("{name} #{position}"),
                _ => name,
            },
        )
        .collect()
}

fn parse_series_label_value(value: &str) -> Option<(String, Option<String>)> {
    let value = value.trim().trim_matches(['[', ']', '(', ')']);
    if value.is_empty() {
        return None;
    }
    let lower = value.to_ascii_lowercase();
    for marker in [": book ", ", book ", " book "] {
        if let Some(index) = lower.find(marker) {
            let name = clean_series_name(&value[..index]);
            if !name.is_empty() {
                let position = value[index + marker.len()..]
                    .split([',', ';'])
                    .next()
                    .and_then(parse_series_position);
                return Some((name, position));
            }
        }
    }
    if let Some(index) = value.find(" #") {
        let name = clean_series_name(&value[..index]);
        if !name.is_empty() {
            let position = value[index + 2..]
                .split([',', ';'])
                .next()
                .and_then(parse_series_position);
            return Some((name, position));
        }
    }
    Some((clean_series_name(value), None))
}

fn parse_series_position(value: &str) -> Option<String> {
    let value = value.trim().trim_start_matches('#').trim();
    if value.is_empty() {
        return None;
    }
    if let Ok(number) = value.parse::<f64>() {
        if number.is_finite() && number >= 0.0 {
            if number.fract() == 0.0 {
                return Some((number as u64).to_string());
            }
            return Some(number.to_string());
        }
    }
    let lower = value.to_ascii_lowercase();
    let number = match lower.as_str() {
        "one" | "first" => "1",
        "two" | "second" => "2",
        "three" | "third" => "3",
        "four" | "fourth" => "4",
        "five" | "fifth" => "5",
        "six" | "sixth" => "6",
        "seven" | "seventh" => "7",
        "eight" | "eighth" => "8",
        "nine" | "ninth" => "9",
        "ten" | "tenth" => "10",
        "eleven" | "eleventh" => "11",
        "twelve" | "twelfth" => "12",
        "thirteen" | "thirteenth" => "13",
        "fourteen" | "fourteenth" => "14",
        "fifteen" | "fifteenth" => "15",
        "sixteen" | "sixteenth" => "16",
        "seventeen" | "seventeenth" => "17",
        "eighteen" | "eighteenth" => "18",
        "nineteen" | "nineteenth" => "19",
        "twenty" | "twentieth" => "20",
        _ => return None,
    };
    Some(number.to_owned())
}

fn clean_series_name(value: &str) -> String {
    value
        .trim()
        .trim_end_matches([':', ',', ';', ' '])
        .trim()
        .to_owned()
}

fn series_name_key(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .filter(|character| character.is_alphanumeric())
        .collect()
}

fn open_library_book(doc: OpenLibraryDoc) -> Option<MatchedBook> {
    let key = doc.key?;
    let title = doc.title?;
    let cover_url = doc
        .cover_i
        .map(|cover| format!("https://covers.openlibrary.org/b/id/{cover}-L.jpg"))
        .or_else(|| {
            doc.cover_edition_key
                .map(|cover| format!("https://covers.openlibrary.org/b/OLID/{cover}-L.jpg"))
        });
    Some(MatchedBook {
        provider: Provider::OpenLibrary.key().to_owned(),
        provider_id: key,
        title,
        authors: doc.author_name.unwrap_or_default(),
        genres: open_library_genres(doc.subject),
        series: consensus_series_labels(&doc.series),
        published_year: doc.first_publish_year.map(|year| year.to_string()),
        isbn: doc.isbn.and_then(|isbn| isbn.into_iter().next()),
        publisher: doc
            .publisher
            .and_then(|publishers| publishers.into_iter().next()),
        cover_url,
        ..Default::default()
    })
}

// ---- FantLab ----

#[derive(Clone, Debug, Deserialize, Default)]
struct FantLabSearchItem {
    work_id: Option<u64>,
    work_type_id: Option<u64>,
}

#[derive(Clone, Debug, Deserialize, Default)]
struct FantLabWork {
    work_id: Option<u64>,
    work_name: Option<String>,
    work_name_alts: Option<Vec<String>>,
    work_year: Option<u32>,
    work_description: Option<String>,
    image: Option<String>,
    authors: Option<Vec<FantLabAuthor>>,
    classificatory: Option<FantLabClassificatory>,
}

#[derive(Clone, Debug, Deserialize, Default)]
struct FantLabAuthor {
    name: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Default)]
struct FantLabClassificatory {
    genre_group: Option<Vec<FantLabGenreGroup>>,
}

#[derive(Clone, Debug, Deserialize, Default)]
struct FantLabGenreGroup {
    genre_group_id: Option<u64>,
    genre: Option<Vec<FantLabGenre>>,
}

#[derive(Clone, Debug, Deserialize, Default)]
struct FantLabGenre {
    label: Option<String>,
    genre: Option<Vec<FantLabGenre>>,
}

async fn fantlab_search(client: &reqwest::Client, title: &str, author: &str) -> Vec<MatchedBook> {
    let query = if author.trim().is_empty() {
        title.to_owned()
    } else {
        format!("{title} {author}")
    };
    let response = match client
        .get(endpoint("https://api.fantlab.ru/search-works").as_str())
        .query(&[
            ("q", query),
            ("page", "1".to_owned()),
            ("onlymatches", "1".to_owned()),
        ])
        .send()
        .await
    {
        Ok(response) => response,
        Err(_) => return Vec::new(),
    };
    if !response.status().is_success() {
        return Vec::new();
    }
    let items = match response.json::<Vec<FantLabSearchItem>>().await {
        Ok(items) => items,
        Err(_) => return Vec::new(),
    };
    let mut books = Vec::new();
    for item in items.into_iter().take(10) {
        let Some(work_id) = item.work_id else {
            continue;
        };
        if matches!(
            item.work_type_id,
            Some(7 | 11 | 12 | 22 | 23 | 24 | 25 | 26 | 46 | 47 | 49 | 51 | 52 | 55 | 56 | 57)
        ) {
            continue;
        }
        if let Some(book) = fantlab_work(client, work_id).await {
            books.push(book);
        }
    }
    books
}

async fn fantlab_lookup(client: &reqwest::Client, id: &str) -> Option<MatchedBook> {
    let work_id = id.parse::<u64>().ok()?;
    fantlab_work(client, work_id).await
}

async fn fantlab_work(client: &reqwest::Client, work_id: u64) -> Option<MatchedBook> {
    let response = client
        .get(endpoint(&format!("https://api.fantlab.ru/work/{work_id}/extended")).as_str())
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let work = response.json::<FantLabWork>().await.ok()?;
    fantlab_book(work)
}

fn fantlab_book(work: FantLabWork) -> Option<MatchedBook> {
    let title = work.work_name?;
    let authors = work
        .authors
        .unwrap_or_default()
        .into_iter()
        .filter_map(|author| author.name)
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .collect::<Vec<_>>();
    Some(MatchedBook {
        provider: Provider::FantLab.key().to_owned(),
        provider_id: work.work_id?.to_string(),
        title,
        subtitle: work
            .work_name_alts
            .and_then(|names| names.into_iter().next()),
        authors,
        genres: fantlab_genres(work.classificatory),
        published_year: work.work_year.map(|year| year.to_string()),
        description: work.work_description,
        cover_url: work.image.map(|image| format!("https://fantlab.ru{image}")),
        ..Default::default()
    })
}

fn fantlab_genres(classificatory: Option<FantLabClassificatory>) -> Vec<String> {
    let Some(mut group) = classificatory
        .and_then(|classificatory| classificatory.genre_group)
        .and_then(|groups| {
            groups
                .into_iter()
                .find(|group| group.genre_group_id == Some(1))
        })
    else {
        return Vec::new();
    };
    let Some(root) = group.genre.as_mut().and_then(|genres| genres.first_mut()) else {
        return Vec::new();
    };
    let mut genres = Vec::new();
    if let Some(label) = root.label.take() {
        genres.push(label);
    }
    fn push_subgenres(genre: &FantLabGenre, genres: &mut Vec<String>) {
        for subgenre in genre.genre.iter().flatten() {
            if let Some(label) = subgenre.label.as_deref() {
                genres.push(label.to_owned());
            }
        }
    }
    push_subgenres(root, &mut genres);
    genres
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_keys_round_trip() {
        for provider in [
            Provider::Audible,
            Provider::ITunes,
            Provider::GoogleBooks,
            Provider::OpenLibrary,
            Provider::FantLab,
        ] {
            assert_eq!(Provider::from_key(provider.key()), Some(provider));
        }
    }

    #[test]
    fn open_library_subjects_become_genres_without_series_pseudo_entries() {
        let matched = open_library_book(OpenLibraryDoc {
            key: Some("/works/OL24243445W".to_owned()),
            title: Some("The Shadow of the Gods".to_owned()),
            subject: vec![
                "Fantasy".to_owned(),
                "series:The Bloodsworn Saga".to_owned(),
                "fantasy".to_owned(),
                "  Epic Fantasy  ".to_owned(),
            ],
            ..Default::default()
        })
        .expect("matched book");
        assert_eq!(
            matched.genres,
            vec!["Fantasy".to_owned(), "Epic Fantasy".to_owned()]
        );
    }

    #[test]
    fn query_terms_split_an_author_from_a_root_folder_title() {
        let terms = query_terms("Noam Chomsky - Necessary Illusions", "");
        assert_eq!(
            terms,
            vec![
                (
                    "Noam Chomsky - Necessary Illusions".to_owned(),
                    String::new()
                ),
                ("Necessary Illusions".to_owned(), "Noam Chomsky".to_owned())
            ]
        );
        assert_eq!(
            query_terms("Hackers - Heroes of the Computer Revolution", "").len(),
            1
        );
        assert_eq!(query_terms("1945 - Animal Farm", "").len(), 1);
    }

    #[test]
    fn scene_style_names_are_searched_as_readable_words() {
        let terms = query_terms(
            "Brent.Weeks-Lightbringer.Bk.1-The.Black.Prism.(NMR",
            "brent_weeks",
        );
        // The raw spelling stays first and unchanged.
        assert_eq!(
            terms.first().map(|term| term.0.as_str()),
            Some("Brent.Weeks-Lightbringer.Bk.1-The.Black.Prism.(NMR")
        );
        // The cleaned spelling drops the release tag, the sequence noise,
        // and the leading author tokens — the spelling Audible's relevance
        // search actually answers for this item (verified against the live
        // API: the raw name returns zero products, the cleaned one returns
        // the book).
        assert!(terms.contains(&(
            "Lightbringer The Black Prism".to_owned(),
            "brent weeks".to_owned(),
        )));
    }

    #[test]
    fn ordinary_titles_do_not_gain_a_scene_spelling() {
        // A title without scene punctuation keeps exactly its existing
        // spellings: the cleaned variant is only for dot/underscore names.
        assert_eq!(query_terms("The Hobbit", "J.R.R. Tolkien").len(), 1);
        assert_eq!(query_terms("Project Hail Mary", "Andy Weir").len(), 1);
    }

    #[test]
    fn google_volume_maps_to_book() {
        let volume: GoogleVolume = serde_json::from_value(serde_json::json!({
            "id": "abc",
            "volumeInfo": {
                "title": "Wizards First Rule",
                "authors": ["Terry Goodkind"],
                "publisher": "Tor",
                "publishedDate": "1994-10-01",
                "description": "A summary",
                "categories": ["Fantasy"],
                "industryIdentifiers": [
                    {"type": "ISBN_10", "identifier": "0000000000"},
                    {"type": "ISBN_13", "identifier": "9780000000000"}
                ],
                "imageLinks": {"thumbnail": "http://example.com/cover.jpg"}
            }
        }))
        .unwrap();
        let book = google_book(volume).unwrap();
        assert_eq!(book.provider, "google");
        assert_eq!(book.provider_id, "abc");
        assert_eq!(book.authors, vec!["Terry Goodkind"]);
        assert_eq!(book.published_year.as_deref(), Some("1994"));
        assert_eq!(book.isbn.as_deref(), Some("9780000000000"));
        assert_eq!(
            book.cover_url.as_deref(),
            Some("https://example.com/cover.jpg")
        );
    }

    #[test]
    fn open_library_series_requires_edition_consensus() {
        let labels = vec![
            "The First Law: Book One".to_owned(),
            "The First Law: Book 2".to_owned(),
            "The First Law #2, The First Law World #2".to_owned(),
            "The First Law".to_owned(),
        ];
        assert_eq!(
            consensus_series_labels(&labels),
            vec!["The First Law #2".to_owned()]
        );
    }

    #[test]
    fn open_library_series_selects_one_series_group() {
        let labels = vec![
            "La primera Ley. Libro III".to_owned(),
            "Pervyĭ zakon -- Kniga 3".to_owned(),
            "Pierwsze prawo / Joe Abercrombie -- ks. 3".to_owned(),
            "The First Law #3".to_owned(),
            "The first law. Book 3".to_owned(),
            "The first law -- bk. 3".to_owned(),
        ];
        assert_eq!(
            consensus_series_labels(&labels),
            vec!["The First Law #3".to_owned()]
        );
    }

    #[test]
    fn open_library_single_edition_index_is_not_trusted() {
        assert_eq!(
            consensus_series_labels(&["Dungeon Crawler Carl, Book 5".to_owned()]),
            vec!["Dungeon Crawler Carl".to_owned()]
        );
        assert_eq!(
            consensus_series_labels(&["The First Law: Book One".to_owned()]),
            vec!["The First Law".to_owned()]
        );
    }

    #[test]
    fn open_library_conflicting_positions_are_not_trusted() {
        assert_eq!(
            consensus_series_labels(&[
                "The First Law: Book One".to_owned(),
                "The First Law: Book 2".to_owned(),
            ]),
            vec!["The First Law".to_owned()]
        );
    }

    #[test]
    fn itunes_result_maps_to_book() {
        let item: ITunesResult = serde_json::from_value(serde_json::json!({
            "collectionId": 1234,
            "collectionName": "Wizards First Rule",
            "artistName": "Terry Goodkind",
            "description": "A summary",
            "releaseDate": "1994-10-01T07:00:00Z",
            "primaryGenreName": "Fantasy",
            "artworkUrl600": "https://example.com/cover.jpg"
        }))
        .unwrap();
        let book = itunes_book(item).unwrap();
        assert_eq!(book.provider, "itunes");
        assert_eq!(book.provider_id, "1234");
        assert_eq!(book.authors, vec!["Terry Goodkind"]);
        assert_eq!(book.published_year.as_deref(), Some("1994"));
    }

    #[test]
    fn rejects_matches_with_no_title_author_or_series_overlap() {
        assert!(!acceptable_match_parts(
            "Piers Anthony - Xanth - 05 - Ogre Ogre",
            "",
            "Aladdin Relighted: Aladdin Trilogy, Book 1",
            &["J. R. Rain".to_owned()],
            &[],
        ));
    }

    #[test]
    fn accepts_title_or_author_overlap() {
        assert!(acceptable_match_parts(
            "Ogre Ogre",
            "Piers Anthony",
            "Ogre Ogre",
            &["Piers Anthony".to_owned()],
            &[],
        ));
        assert!(acceptable_match_parts(
            "Unknown folder name",
            "Piers Anthony",
            "Ogre Ogre",
            &["Piers Anthony".to_owned()],
            &[],
        ));
        assert!(acceptable_match_parts(
            "Xanth",
            "",
            "Ogre Ogre",
            &["Piers Anthony".to_owned()],
            &["Xanth #5".to_owned()],
        ));
        assert!(acceptable_match_parts(
            "Wizards First Rule",
            "",
            "Wizard's First Rule",
            &["Terry Goodkind".to_owned()],
            &[],
        ));
    }

    #[test]
    fn empty_queries_never_match() {
        assert!(!acceptable_match_parts(
            "The Book",
            "",
            "Ogre Ogre",
            &["Piers Anthony".to_owned()],
            &[],
        ));
    }

    #[test]
    fn provider_entry_urls_point_at_each_provider_entry() {
        assert_eq!(
            provider_entry_url("openlibrary", "/works/OL24243445W").as_deref(),
            Some("https://openlibrary.org/works/OL24243445W")
        );
        assert_eq!(
            provider_entry_url("openlibrary", "OL1W").as_deref(),
            Some("https://openlibrary.org/works/OL1W")
        );
        assert_eq!(
            provider_entry_url("google", "abc 1").as_deref(),
            Some("https://books.google.com/books?id=abc%201")
        );
        assert_eq!(
            provider_entry_url("audible", "B002V0QK4C").as_deref(),
            Some("https://www.audible.com/pd/B002V0QK4C")
        );
        assert_eq!(
            provider_entry_url("itunes", "1442046673").as_deref(),
            Some("https://books.apple.com/us/audiobook/id1442046673")
        );
        assert_eq!(
            provider_entry_url("fantlab", "1234").as_deref(),
            Some("https://fantlab.ru/work1234")
        );
        assert_eq!(provider_entry_url("openlibrary", "  "), None);
        assert_eq!(provider_entry_url("unknown", "1"), None);
    }

    #[test]
    fn match_results_carry_the_provider_entry_url() {
        let results = vec![MatchedBook {
            provider: "openlibrary".to_owned(),
            provider_id: "/works/OL1W".to_owned(),
            ..Default::default()
        }];
        let json = match_results_json(&results);
        assert_eq!(
            json[0]["provider_url"],
            "https://openlibrary.org/works/OL1W"
        );
    }
}
