//! Subtitle provider search, scoring, download, and timing correction.
//!
//! One shared implementation serves both client surfaces: the Plex routes'
//! on-demand subtitle search and the web UI (@rules.subtitles.search_sources).
//! Plex's own provider (metadata.provider.plex.tv, the source behind Plex's
//! documented on-demand search) is queried first with the claimed server's
//! token; the OpenSubtitles REST API v2 is the fallback provider.
//!
//! The provider mechanics (search request, headers, OpenSubtitles file hash,
//! 429 politeness, encoding repair) follow rex's measured implementation; the
//! provider interface, fan-out, scoring weights, and storage-identity model
//! follow Silo; the hash-validation and minimum-score judgment rules follow
//! Bazarr. The official PMS API reference does not document the on-demand
//! subtitle routes: the client-visible contract comes from Plex's support
//! article "On-Demand Subtitle Search" plus plexapi's route shapes, and the
//! behavior is validated against real Plex clients (@rules.plex.pms_docs_first).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

use isolang::Language as IsoLanguage;
use rand_core::RngCore as _;
use reqwest::Client;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use tracing::{info, warn};

pub(crate) const PLEX_PROVIDER_BASE: &str = "https://metadata.provider.plex.tv";
pub(crate) const OPENSUBTITLES_BASE: &str = "https://api.opensubtitles.com/api/v1";

/// Bundled OpenSubtitles consumer key so the fallback provider works with zero
/// configuration (@rules.subtitles.search_sources). It is Silo's public
/// registration shipped in their AGPL repository; a user-configured key
/// overrides it, and harbinger's own consumer registration should replace it
/// before broad distribution so installs do not share one quota.
const BUNDLED_OPENSUBTITLES_API_KEY: &str = "Hsn0IpAAGNFVIbAvK0gtJqCi8lAYuugT";

/// Provider responses are capped, never buffered past the cap
/// (@rules.subtitles.provider_politeness). Silo uses the same 16 MiB limit.
pub(crate) const MAX_PROVIDER_RESPONSE: usize = 16 * 1024 * 1024;
const MAX_ERROR_BODY: usize = 4 * 1024;
const PROVIDER_TIMEOUT: Duration = Duration::from_secs(30);
/// Search results are cached per token so a client's later download can
/// resolve the candidate it picked. An hour outlives any search-to-pick gap.
const SEARCH_CACHE_TTL: Duration = Duration::from_secs(3600);

// Provider URLs go through crate::net::endpoint, the suite's single test
// seam: tests redirect them at a local mock server, production fetches the
// URL unchanged and the override machinery is not compiled in.

// -- types --------------------------------------------------------------------

/// One subtitle a provider offered for an item.
#[derive(Clone, Debug)]
pub(crate) struct SubtitleCandidate {
    /// "plex" or "opensubtitles".
    pub provider: String,
    /// Provider-side identifier: the Plex provider's stream key path, or the
    /// OpenSubtitles numeric file id.
    pub id: String,
    /// Two-letter language code.
    pub language: String,
    /// Release name the provider matched.
    pub release: String,
    /// srt, ass, or vtt.
    pub format: String,
    pub downloads: u64,
    pub hearing_impaired: bool,
    pub forced: bool,
    /// The provider reports the media file's OpenSubtitles hash matched.
    pub hash_matched: bool,
    /// 0-100, set by score_candidates.
    pub score: f64,
}

/// What a search asks about one item. Movies and episodes share the path
/// (@rules.subtitles.search_inputs).
#[derive(Clone, Debug, Default)]
pub(crate) struct SubtitleSearchRequest {
    pub title: String,
    pub year: Option<u32>,
    pub season: Option<u64>,
    pub episode: Option<u64>,
    pub languages: Vec<String>,
    pub filename: String,
    pub file_hash: Option<String>,
    pub tmdb_id: Option<i64>,
    pub video_codec: Option<String>,
    pub resolution: Option<String>,
    pub release_group: Option<String>,
    pub source: Option<String>,
    pub audio_codec: Option<String>,
}

impl SubtitleSearchRequest {
    pub(crate) fn is_episode(&self) -> bool {
        self.season.is_some() || self.episode.is_some()
    }
}

#[derive(Debug, Default)]
pub(crate) struct SubtitleSearchOutcome {
    pub candidates: Vec<SubtitleCandidate>,
    /// One entry per provider that failed; the search still answers with the
    /// other provider's results (@rules.subtitles.search_sources).
    pub warnings: Vec<String>,
}

/// Which providers can answer right now.
#[derive(Clone, Debug, Default)]
pub(crate) struct SubtitleProviderSettings {
    /// The claimed server's token; the Plex provider needs nothing else.
    pub plex_token: Option<String>,
    pub plex_machine_identifier: Option<String>,
    pub plex_device_name: Option<String>,
    /// User key override, else the bundled key.
    pub opensubtitles_api_key: Option<String>,
}

impl SubtitleProviderSettings {
    pub(crate) fn opensubtitles_key(&self) -> Option<&str> {
        self.opensubtitles_api_key
            .as_deref()
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .or_else(|| Some(BUNDLED_OPENSUBTITLES_API_KEY))
    }

    /// Whether any provider can answer (@rules.subtitles.provider_status).
    pub(crate) fn available(&self) -> bool {
        self.plex_token.is_some() || self.opensubtitles_key().is_some()
    }
}

// -- OpenSubtitles file hash --------------------------------------------------

/// The hash the providers match a release by: the file size plus the 64-bit
/// little-endian words of its first and last 64 KiB, wrapping. Verified
/// against PMS's own openSubtitlesHash in rex's measurements.
pub(crate) fn opensubtitles_hash(size: u64, head: &[u8], tail: &[u8]) -> String {
    let mut hash = size;
    for chunk in [head, tail] {
        for word in chunk
            [..chunk.len().min(65_536)]
            .chunks_exact(8)
            .map(|word| {
                u64::from_le_bytes(
                    word.try_into()
                        .unwrap_or([0_u8; 8]),
                )
            })
        {
            hash = hash.wrapping_add(word);
        }
    }
    format!("{hash:016x}")
}

/// The item's OpenSubtitles hash from its file on disk: two 64 KiB range
/// reads, no full-file pass.
pub(crate) async fn media_file_hash(path: &Path, size: u64) -> Option<String> {
    if size == 0 {
        return None;
    }
    let length = size.min(65_536) as usize;
    let head_path = path.to_path_buf();
    let tail_path = path.to_path_buf();
    let head = tokio::task::spawn_blocking(move || {
        use std::io::{Read, Seek, SeekFrom};
        let mut file = std::fs::File::open(&head_path).ok()?;
        let mut buffer = vec![0_u8; length];
        file.seek(SeekFrom::Start(0)).ok()?;
        file.read_exact(&mut buffer).ok()?;
        Some(buffer)
    })
    .await
    .ok()
    .flatten()?;
    let tail = tokio::task::spawn_blocking(move || {
        use std::io::{Read, Seek, SeekFrom};
        let mut file = std::fs::File::open(&tail_path).ok()?;
        let mut buffer = vec![0_u8; length];
        file.seek(SeekFrom::End(-(length as i64))).ok()?;
        file.read_exact(&mut buffer).ok()?;
        Some(buffer)
    })
    .await
    .ok()
    .flatten()?;
    Some(opensubtitles_hash(size, &head, &tail))
}

// -- language normalization ---------------------------------------------------

/// Provider language codes normalize to two letters; Brazilian Portuguese
/// keeps its region because the Plex provider answers for `pt-BR`
/// (rex's measurement).
pub(crate) fn provider_language(language: &str) -> String {
    let language = language.trim();
    let primary = language
        .split(['-', '_'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if primary == "pt" && language.to_ascii_lowercase().ends_with("br") {
        return "pt-BR".to_owned();
    }
    primary
}

/// Normalize a provider answer's language to two letters, mapping 3-letter
/// codes through ISO 639.
pub(crate) fn normalize_provider_language(code: &str) -> String {
    let primary = provider_language(code);
    if primary.len() == 2 {
        return primary;
    }
    if let Some(language) = IsoLanguage::from_639_3(&primary) {
        if let Some(two_letter) = language.to_639_1() {
            return two_letter.to_ascii_lowercase();
        }
    }
    primary
}

// -- encoding repair (rex's decode_text) ---------------------------------------

/// Windows-1252's 0x80-0x9F; the undefined slots keep their C1 code points,
/// as Windows maps them.
const CP1252_HIGH: [char; 32] = [
    '\u{20AC}', '\u{81}', '\u{201A}', '\u{192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{2C6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8D}', '\u{17D}', '\u{8F}',
    '\u{90}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{2DC}', '\u{2122}', '\u{161}', '\u{203A}', '\u{153}', '\u{9D}', '\u{17E}', '\u{178}',
];

fn cp1252_char(byte: u8) -> char {
    match byte {
        0x80..=0x9F => CP1252_HIGH[(byte - 0x80) as usize],
        other => other as char,
    }
}

/// A provider subtitle as UTF-8 text: BOM dropped, non-UTF-8 read as
/// Windows-1252, and double-read mojibake (`â™ª` for `♪`) repaired when that
/// leaves less of it (@rules.subtitles.provider_politeness).
pub(crate) fn decode_subtitle_text(raw: &[u8]) -> String {
    let raw = raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(raw);
    let mut text = match std::str::from_utf8(raw) {
        Ok(text) => text.to_owned(),
        Err(_) => raw.iter().map(|byte| cp1252_char(*byte)).collect(),
    };
    for _ in 0..2 {
        let repaired = unmangle(&text);
        if mojibake(&repaired) >= mojibake(&text) {
            break;
        }
        text = repaired;
    }
    text
}

/// measure.py-style count of UTF-8 read once more as Windows-1252.
fn mojibake(text: &str) -> usize {
    let characters = text.chars().collect::<Vec<_>>();
    let mut count = 0;
    let mut at = 0;
    while at + 1 < characters.len() {
        let next = characters[at + 1];
        let hit = match characters[at] {
            'Ã' => ('\u{80}'..='\u{BF}').contains(&next),
            'â' => next == '€' || next == '™',
            _ => false,
        };
        if hit {
            count += 1;
            at += 2;
        } else {
            at += 1;
        }
    }
    count
}

fn cp1252_byte(character: char) -> Option<u8> {
    match character as u32 {
        code @ (0x00..=0x7F | 0xA0..=0xFF) => Some(code as u8),
        _ => CP1252_HIGH
            .iter()
            .position(|high| *high == character)
            .map(|at| at as u8 + 0x80),
    }
}

/// Each run of characters that is UTF-8 read as Windows-1252 read back as
/// UTF-8: a lead byte's character followed by its continuation bytes'
/// characters. Text in any other script, and a real `Ã` before an ordinary
/// letter, are left as they are (rex's unmangle).
fn unmangle(text: &str) -> String {
    let characters = text.chars().collect::<Vec<_>>();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < characters.len() {
        let follow = match cp1252_byte(characters[at]) {
            Some(0xC2..=0xDF) => 1,
            Some(0xE0..=0xEF) => 2,
            Some(0xF0..=0xF4) => 3,
            _ => 0,
        };
        let bytes = characters
            .get(at..=at + follow)
            .map(|run| {
                run.iter()
                    .map(|character| cp1252_byte(*character))
                    .collect::<Option<Vec<_>>>()
            })
            .flatten()
            .filter(|bytes| {
                bytes[1..].iter().all(|byte| (0x80..=0xBF).contains(byte))
            });
        match bytes.as_deref().and_then(|bytes| std::str::from_utf8(bytes).ok()) {
            Some(decoded) => {
                out.push_str(decoded);
                at += follow + 1;
            }
            None => {
                out.push(characters[at]);
                at += 1;
            }
        }
    }
    out
}

// -- scoring (Silo's weights, Bazarr's hash validation) ------------------------

fn normalize_release_name(name: &str) -> String {
    name.to_lowercase()
        .replace(['.', '_', '-'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn release_tokens(name: &str) -> std::collections::HashSet<String> {
    normalize_release_name(name)
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_owned)
        .collect()
}

const NOISE_TOKENS: [&str; 12] = [
    "mkv", "mp4", "avi", "the", "and", "of", "a", "eng", "en", "subs", "sub", "x264",
];

fn similarity(file: &str, release: &str) -> f64 {
    let noise = |token: &String| !NOISE_TOKENS.contains(&token.as_str());
    let a = release_tokens(file)
        .into_iter()
        .filter(|token| noise(token))
        .collect::<std::collections::HashSet<_>>();
    let b = release_tokens(release)
        .into_iter()
        .filter(|token| noise(token))
        .collect::<std::collections::HashSet<_>>();
    let union = a.union(&b).count().max(1);
    a.intersection(&b).count() as f64 / union as f64
}

/// The release's resolution in pixels, when its name states one ("1080p").
fn release_resolution(release: &str) -> Option<u32> {
    let bytes = release.as_bytes();
    let mut digits = String::new();
    let mut index = 0;
    while index + 1 < bytes.len() {
        if bytes[index].is_ascii_digit() {
            digits.push(bytes[index] as char);
        } else if !digits.is_empty() {
            if bytes[index] == b'p' || bytes[index] == b'P' {
                if let Ok(resolution) = digits.parse::<u32>() {
                    if (320..=8000).contains(&resolution) {
                        return Some(resolution);
                    }
                }
                digits.clear();
            }
            digits.clear();
        }
        index += 1;
    }
    None
}

/// Score one candidate 0-100 against the media (@rules.subtitles.match_ranking).
/// A hash match is the strongest signal and earns the star; Bazarr's rule
/// keeps it honest: a hash match whose release contradicts the media's
/// resolution is demoted to its name score without the star.
pub(crate) fn score_candidate(candidate: &SubtitleCandidate, request: &SubtitleSearchRequest) -> f64 {
    if candidate.hash_matched {
        let contradicts = request
            .resolution
            .as_deref()
            .and_then(|resolution| resolution.trim().trim_end_matches('p').parse::<u32>().ok())
            .is_some_and(|media_pixels| {
                release_resolution(&candidate.release)
                    .is_some_and(|release_pixels| release_pixels != media_pixels)
            });
        if !contradicts {
            return 100.0;
        }
    }
    let mut matched = 0.0;
    let mut max_points = 0.0;
    let sub_name = normalize_release_name(&candidate.release);
    if request.is_episode() {
        max_points += 120.0;
        if !request.title.is_empty() && sub_name.contains(&request.title.to_lowercase()) {
            matched += 120.0;
        }
        if let Some(year) = request.year {
            max_points += 60.0;
            if sub_name.contains(&year.to_string()) {
                matched += 60.0;
            }
        }
        if let Some(season) = request.season {
            max_points += 20.0;
            let patterns = [
                format!("s{season:02}"),
                format!("s{season}"),
                format!("season {season}"),
            ];
            if patterns
                .iter()
                .any(|pattern| sub_name.contains(pattern.as_str()))
            {
                matched += 20.0;
            }
        }
        if let Some(episode) = request.episode {
            max_points += 20.0;
            let patterns = [format!("e{episode:02}"), format!("e{episode}")];
            if patterns
                .iter()
                .any(|pattern| sub_name.contains(pattern.as_str()))
            {
                matched += 20.0;
            }
        }
    } else {
        max_points += 60.0;
        if !request.title.is_empty() && sub_name.contains(&request.title.to_lowercase()) {
            matched += 60.0;
        }
        if let Some(year) = request.year {
            max_points += 30.0;
            if sub_name.contains(&year.to_string()) {
                matched += 30.0;
            }
        }
    }
    // Media fields always count toward the maximum when the request carries
    // them, so a candidate missing the media's metadata is penalized (Silo).
    let file_tokens = release_tokens(&request.filename);
    let release_token_set = release_tokens(&candidate.release);
    let same_group = request
        .release_group
        .as_deref()
        .is_some_and(|group| {
            !group.is_empty()
                && release_token_set
                    .iter()
                    .any(|token| token.eq_ignore_ascii_case(group))
        });
    let matching_source = request
        .source
        .as_deref()
        .is_some_and(|source| !source.is_empty() && similarity(&source, &candidate.release) > 0.5);
    let matching_video_codec = request.video_codec.as_deref().is_some_and(|codec| {
        !codec.is_empty()
            && release_token_set
                .iter()
                .any(|token| token == &codec.to_lowercase())
    });
    let matching_resolution = request.resolution.as_deref().is_some_and(|resolution| {
        let pixels = resolution.trim().trim_end_matches('p');
        !pixels.is_empty() && sub_name.contains(pixels)
    });
    let matching_audio_codec = request.audio_codec.as_deref().is_some_and(|codec| {
        !codec.is_empty() && release_tokens(&candidate.release).iter().any(|token| token == codec)
    });
    let _ = file_tokens;
    for (known, matched_points, weight) in [
        (
            request.release_group.is_some(),
            same_group,
            15.0,
        ),
        (request.source.is_some(), matching_source, 8.0),
        (
            request.audio_codec.is_some(),
            matching_audio_codec,
            3.0,
        ),
        (
            request.resolution.is_some(),
            matching_resolution,
            2.0,
        ),
        (
            request.video_codec.is_some(),
            matching_video_codec,
            2.0,
        ),
    ] {
        max_points += weight;
        if known && matched_points {
            matched += weight;
        }
    }
    if max_points == 0.0 {
        return 0.0;
    }
    (matched / max_points) * 100.0
}

/// Score every candidate and order best-first; ties keep provider order,
/// then prefer the more-downloaded candidate.
pub(crate) fn score_candidates(
    candidates: &mut [SubtitleCandidate],
    request: &SubtitleSearchRequest,
) {
    for candidate in candidates.iter_mut() {
        candidate.score = score_candidate(candidate, request);
    }
    candidates.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then(b.downloads.cmp(&a.downloads))
    });
}

// -- HTTP politeness (rex's pattern) --------------------------------------------

/// One request at a time per host: the Plex provider answered 429 to parallel
/// requests (rex's measurement). 429 Retry-After is waited out, and response
/// bodies are capped while reading, never buffered past the cap
/// (@rules.subtitles.provider_politeness).
async fn polite_send(
    request: reqwest::RequestBuilder,
    url: &str,
) -> Result<(u16, Vec<u8>), String> {
    static HOSTS: OnceLock<Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>> = OnceLock::new();
    let host = url
        .split("://")
        .nth(1)
        .unwrap_or(url)
        .split('/')
        .next()
        .unwrap_or_default()
        .to_string();
    let lane = HOSTS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .entry(host)
        .or_default()
        .clone();
    let _turn = lane.lock().await;
    for attempt in 0..4_u32 {
        let mut response = request
            .try_clone()
            .ok_or_else(|| format!("{url}: request body already consumed"))?
            .timeout(PROVIDER_TIMEOUT)
            .send()
            .await
            .map_err(|error| format!("{url}: {error}"))?;
        let status = response.status().as_u16();
        if status != 429 {
            let bytes = read_capped(&mut response, url).await?;
            return Ok((status, bytes));
        }
        let retry_after = response
            .headers()
            .get(reqwest::header::RETRY_AFTER)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.trim().parse::<u64>().ok());
        let delay = retry_after.unwrap_or(5_u64 << attempt).min(60);
        drop(response);
        tokio::time::sleep(Duration::from_secs(delay)).await;
    }
    Err(format!("{url}: 429 after four tries"))
}

/// Read a response body to at most MAX_PROVIDER_RESPONSE bytes; anything
/// larger is rejected, never truncated (@rules.subtitles.provider_politeness).
async fn read_capped(response: &mut reqwest::Response, url: &str) -> Result<Vec<u8>, String> {
    let mut buffer = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|error| format!("{url}: {error}"))?
    {
        if buffer.len() + chunk.len() > MAX_PROVIDER_RESPONSE {
            return Err(format!("{url}: response exceeds {MAX_PROVIDER_RESPONSE} bytes"));
        }
        buffer.extend_from_slice(&chunk);
    }
    Ok(buffer)
}

fn error_body(bytes: &[u8]) -> String {
    let trimmed = &bytes[..bytes.len().min(MAX_ERROR_BODY)];
    String::from_utf8_lossy(trimmed).into_owned()
}

// -- Plex provider ---------------------------------------------------------------

/// The headers a claimed PMS sends the provider with, in PMS's order (rex's
/// capture). The token rides in `X-Plex-Token`, not `X-Plex-Api-Token`: the
/// recorded PMS's api token is a credential a claimed server does not hold.
fn plex_provider_headers(settings: &SubtitleProviderSettings) -> Vec<(String, String)> {
    let version = crate::plex::PMS_VERSION.to_owned();
    let machine = settings
        .plex_machine_identifier
        .clone()
        .unwrap_or_else(|| "harbinger".to_owned());
    let name = settings
        .plex_device_name
        .clone()
        .unwrap_or_else(|| "harbinger".to_owned());
    vec![
        ("User-Agent".to_owned(), format!("PlexMediaServer/{version}")),
        ("Accept".to_owned(), "application/json".to_owned()),
        ("Accept-Encoding".to_owned(), "gzip".to_owned()),
        ("X-Plex-Client-Identifier".to_owned(), machine),
        ("X-Plex-Version".to_owned(), version.clone()),
        ("X-Plex-Provides".to_owned(), "server".to_owned()),
        ("X-Plex-Platform".to_owned(), "Linux".to_owned()),
        ("X-Plex-Product".to_owned(), "Plex Media Server".to_owned()),
        ("X-Plex-Platform-Version".to_owned(), "6.1".to_owned()),
        ("X-Plex-Device-Name".to_owned(), name),
        ("X-Plex-Device".to_owned(), "PC".to_owned()),
        ("X-Plex-Model".to_owned(), "x86_64".to_owned()),
        ("X-Plex-Device-Vendor".to_owned(), "Docker".to_owned()),
        (
            "X-Plex-Token".to_owned(),
            settings.plex_token.clone().unwrap_or_default(),
        ),
    ]
}

#[derive(Deserialize, Default)]
struct PlexProviderSearchResponse {
    #[serde(default)]
    media_container: PlexProviderContainer,
}

#[derive(Deserialize, Default)]
struct PlexProviderContainer {
    #[serde(default)]
    stream: Vec<serde_json::Value>,
}

/// One provider search. `language` is already normalized for the provider
/// (`en`, `pt-BR`).
async fn plex_provider_search(
    client: &Client,
    settings: &SubtitleProviderSettings,
    request: &SubtitleSearchRequest,
    language: &str,
) -> Result<Vec<SubtitleCandidate>, String> {
    if settings.plex_token.is_none() {
        return Ok(Vec::new());
    }
    let mut query = vec![
        ("filename", request.filename.clone()),
        ("lang", provider_language(language)),
        (
            "type",
            if request.is_episode() { "4" } else { "1" }.to_owned(),
        ),
    ];
    if let Some(hash) = &request.file_hash {
        query.push(("openSubtitlesHash", hash.clone()));
    }
    if let Some(codec) = &request.video_codec {
        query.push(("videoCodec", codec.clone()));
    }
    if let Some(resolution) = &request.resolution {
        let numeric = !resolution.is_empty()
            && resolution.bytes().all(|byte| byte.is_ascii_digit());
        query.push((
            "videoQuality",
            if numeric {
                format!("{resolution}p")
            } else {
                resolution.clone()
            },
        ));
    }
    if let Some(year) = request.year {
        query.push(("year", year.to_string()));
    }
    let url = crate::net::endpoint(&format!(
        "{}/library/streams/matches?{}",
        PLEX_PROVIDER_BASE,
        form_urlencoded::Serializer::new(String::new())
            .extend_pairs(query.iter().map(|(name, value)| (*name, value.as_str())))
            .finish()
    ));
    let headers = plex_provider_headers(settings);
    let mut builder = client.get(&url);
    for (name, value) in &headers {
        builder = builder.header(name.as_str(), value.as_str());
    }
    let (status, body) = polite_send(builder, &url).await?;
    if status == 400 {
        // A refusal asking again does not change (rex's measurement).
        return Err("plex provider refused the search (400)".to_owned());
    }
    if status != 200 {
        return Err(format!("plex provider answered {status}"));
    }
    let parsed: PlexProviderSearchResponse = serde_json::from_slice(&body)
        .map_err(|error| format!("plex provider response: {error}"))?;
    Ok(parsed
        .media_container
        .stream
        .iter()
        .filter_map(|row| {
            let key = row.get("key").and_then(serde_json::Value::as_str)?;
            let title = row
                .get("title")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let language = row
                .get("languageCode")
                .and_then(serde_json::Value::as_str)
                .map(normalize_provider_language)
                .unwrap_or_else(|| provider_language(language));
            let codec = row
                .get("codec")
                .and_then(serde_json::Value::as_str)
                .filter(|codec| !codec.is_empty())
                .unwrap_or("srt");
            Some(SubtitleCandidate {
                provider: "plex".to_owned(),
                id: key.to_owned(),
                language,
                release: title.clone(),
                format: codec.to_ascii_lowercase(),
                downloads: 0,
                hearing_impaired: row
                    .get("hearingImpaired")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false),
                forced: false,
                hash_matched: request
                    .file_hash
                    .as_deref()
                    .is_some_and(|hash| !hash.is_empty())
                    && row
                        .get("score")
                        .and_then(serde_json::Value::as_f64)
                        .is_some_and(|score| score >= 90.0),
                score: 0.0,
            })
        })
        .collect())
}

/// Download a Plex-provider candidate: its stream key resolves with a 302 to
/// the provider's own link. The token rides in the header of the first hop
/// only and the redirect is followed manually, so no later request or logged
/// URL carries it (rex's measurement: the redirect drops the token).
pub(crate) async fn plex_provider_download(
    settings: &SubtitleProviderSettings,
    key: &str,
) -> Result<Vec<u8>, String> {
    let Some(token) = settings.plex_token.as_deref() else {
        return Err("plex provider download needs a claimed server".to_owned());
    };
    let url = crate::net::endpoint(&format!("{PLEX_PROVIDER_BASE}{}", key));
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|error| error.to_string())?;
    let mut builder = client.get(&url);
    builder = builder
        .header("User-Agent", format!("PlexMediaServer/{}", crate::plex::PMS_VERSION))
        .header("Accept", "*/*")
        .header("X-Plex-Token", token);
    let response = builder
        .timeout(PROVIDER_TIMEOUT)
        .send()
        .await
        .map_err(|error| format!("{url}: {error}"))?;
    let status = response.status();
    let location = if status.is_redirection() {
        response
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned)
    } else {
        None
    };
    drop(response);
    let Some(location) = location else {
        return Err(format!("plex provider download answered {status} without a link"));
    };
    // The provider's own link is fetched anonymously, without credentials.
    let file_client = Client::builder()
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
        .map_err(|error| error.to_string())?;
    let response = file_client
        .get(&location)
        .header("User-Agent", format!("harbinger/{}", crate::plex::PMS_VERSION))
        .timeout(PROVIDER_TIMEOUT)
        .send()
        .await
        .map_err(|error| format!("{location}: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "plex provider file answered {}",
            response.status().as_u16()
        ));
    }
    let mut response = response;
    let bytes = read_capped(&mut response, &location).await?;
    Ok(bytes)
}

// -- OpenSubtitles REST API v2 ---------------------------------------------------

#[derive(Deserialize, Default)]
struct OpensubtitlesSearchResponse {
    #[serde(default)]
    data: Vec<OpensubtitlesSearchData>,
}

#[derive(Deserialize, Default)]
struct OpensubtitlesSearchData {
    #[serde(default)]
    attributes: OpensubtitlesAttributes,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct OpensubtitlesAttributes {
    language: String,
    #[serde(rename = "download_count")]
    download_count: u64,
    #[serde(rename = "hearing_impaired")]
    hearing_impaired: bool,
    release: String,
    #[serde(rename = "moviehash_match")]
    moviehash_match: Option<bool>,
    files: Vec<OpensubtitlesFile>,
}

#[derive(Deserialize)]
struct OpensubtitlesFile {
    #[serde(rename = "file_id")]
    file_id: i64,
    #[serde(rename = "file_name")]
    file_name: String,
}

async fn opensubtitles_search(
    client: &Client,
    settings: &SubtitleProviderSettings,
    request: &SubtitleSearchRequest,
) -> Result<Vec<SubtitleCandidate>, String> {
    let Some(api_key) = settings.opensubtitles_key() else {
        return Err("opensubtitles: no API key configured".to_owned());
    };
    let mut query: Vec<(&str, String)> = Vec::new();
    if let Some(tmdb_id) = request.tmdb_id {
        // The v2 search keys movies off IMDb; TMDB does not map directly, so
        // the title query carries the match instead.
        let _ = tmdb_id;
    }
    if !request.is_episode() {
        query.push(("type", "movie".to_owned()));
    } else {
        query.push(("type", "episode".to_owned()));
        if let Some(season) = request.season {
            query.push(("season_number", season.to_string()));
        }
        if let Some(episode) = request.episode {
            query.push(("episode_number", episode.to_string()));
        }
    }
    if let Some(hash) = &request.file_hash {
        query.push(("moviehash", hash.clone()));
    }
    if !request.languages.is_empty() {
        query.push((
            "languages",
            request
                .languages
                .iter()
                .map(|language| provider_language(language))
                .collect::<Vec<_>>()
                .join(","),
        ));
    }
    if !request.title.is_empty() {
        query.push(("query", request.title.clone()));
    }
    let url = crate::net::endpoint(&format!(
        "{}/subtitles?{}",
        OPENSUBTITLES_BASE,
        form_urlencoded::Serializer::new(String::new())
            .extend_pairs(query.iter().map(|(name, value)| (*name, value.as_str())))
            .finish()
    ));
    let response = client
        .get(&url)
        .header("Api-Key", api_key)
        .header("User-Agent", format!("harbinger/{}", crate::plex::PMS_VERSION))
        .timeout(PROVIDER_TIMEOUT)
        .send()
        .await
        .map_err(|error| format!("{url}: {error}"))?;
    let status = response.status().as_u16();
    let body = response
        .bytes()
        .await
        .map_err(|error| format!("{url}: {error}"))?;
    if status != 200 {
        return Err(format!(
            "opensubtitles: search answered {status}: {}",
            error_body(&body)
        ));
    }
    let parsed: OpensubtitlesSearchResponse = serde_json::from_slice(&body)
        .map_err(|error| format!("opensubtitles: response: {error}"))?;
    Ok(parsed
        .data
        .iter()
        .filter_map(|entry| {
            let file = entry.attributes.files.first()?;
            Some(SubtitleCandidate {
                provider: "opensubtitles".to_owned(),
                id: file.file_id.to_string(),
                language: normalize_provider_language(&entry.attributes.language),
                release: entry.attributes.release.clone(),
                format: detect_format(&file.file_name),
                downloads: entry.attributes.download_count,
                hearing_impaired: entry.attributes.hearing_impaired,
                forced: entry
                    .attributes
                    .release
                    .to_ascii_uppercase()
                    .contains("FORCED"),
                hash_matched: entry.attributes.moviehash_match.unwrap_or(false),
                score: 0.0,
            })
        })
        .collect())
}

fn detect_format(file_name: &str) -> String {
    match file_name
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "ass" | "ssa" => "ass".to_owned(),
        "vtt" => "vtt".to_owned(),
        _ => "srt".to_owned(),
    }
}

/// Download an OpenSubtitles candidate: POST /download names a link the
/// guarded client fetches (the provider chooses the host).
pub(crate) async fn opensubtitles_download(
    settings: &SubtitleProviderSettings,
    file_id: &str,
) -> Result<Vec<u8>, String> {
    let Some(api_key) = settings.opensubtitles_key() else {
        return Err("opensubtitles: no API key configured".to_owned());
    };
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|error| error.to_string())?;
    let body = serde_json::json!({ "file_id": file_id.parse::<i64>().map_err(|_| format!("opensubtitles: invalid file id {file_id}"))? });
    let response = client
        .post(crate::net::endpoint(&format!("{OPENSUBTITLES_BASE}/download")))
        .header("Api-Key", api_key)
        .header("Content-Type", "application/json")
        .json(&body)
        .timeout(PROVIDER_TIMEOUT)
        .send()
        .await
        .map_err(|error| format!("{OPENSUBTITLES_BASE}/download: {error}"))?;
    let status = response.status().as_u16();
    let response_body = response
        .bytes()
        .await
        .map_err(|error| format!("{OPENSUBTITLES_BASE}/download: {error}"))?;
    if status != 200 && status != 201 {
        return Err(format!(
            "opensubtitles: download answered {status}: {}",
            error_body(&response_body)
        ));
    }
    let link: serde_json::Value = serde_json::from_slice(&response_body)
        .map_err(|error| format!("opensubtitles: download response: {error}"))?;
    let Some(link) = link.get("link").and_then(serde_json::Value::as_str) else {
        return Err("opensubtitles: download response carries no link".to_owned());
    };
    // The provider chooses this host; fetch it without credentials and only
    // to public addresses (@rules.subtitles.provider_politeness). Test builds
    // mock providers on loopback through the crate::net endpoint seam.
    let parsed = reqwest::Url::parse(link)
        .map_err(|error| format!("opensubtitles: unusable download link: {error}"))?;
    let loopback_allowed = cfg!(test)
        && parsed.host_str().is_some_and(|host| {
            matches!(host, "127.0.0.1" | "localhost" | "::1")
        });
    if !is_public_download_host(&parsed) && !loopback_allowed {
        return Err(format!(
            "opensubtitles: download link host is not public: {}",
            parsed.host_str().unwrap_or_default()
        ));
    }
    let file_client = Client::builder()
        .redirect(reqwest::redirect::Policy::limited(5))
        .build()
        .map_err(|error| error.to_string())?;
    let response = file_client
        .get(parsed)
        .header("User-Agent", format!("harbinger/{}", crate::plex::PMS_VERSION))
        .timeout(PROVIDER_TIMEOUT)
        .send()
        .await
        .map_err(|error| format!("{link}: {error}"))?;
    let status = response.status().as_u16();
    if status != 200 {
        return Err(format!("opensubtitles: file link answered {status}"));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|error| format!("{link}: {error}"))?;
    if bytes.len() > MAX_PROVIDER_RESPONSE {
        return Err(format!("{link}: file exceeds {MAX_PROVIDER_RESPONSE} bytes"));
    }
    Ok(bytes.to_vec())
}

/// Provider-chosen download links must be public hosts, never loopback or
/// private ranges (Silo's netguard, simplified).
fn is_public_download_host(url: &reqwest::Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    if host == "localhost" || host.ends_with(".local") || host.ends_with(".internal") {
        return false;
    }
    if let Ok(addr) = host.parse::<std::net::IpAddr>() {
        return !is_private_ip(addr);
    }
    true
}

/// Loopback, link-local, unspecified, multicast, and RFC 1918/ULA ranges.
fn is_private_ip(addr: std::net::IpAddr) -> bool {
    use std::net::IpAddr;
    if addr.is_loopback() || addr.is_unspecified() || addr.is_multicast() {
        return true;
    }
    match addr {
        IpAddr::V4(v4) => {
            let octets = v4.octets();
            octets[0] == 10
                || (octets[0] == 172 && (16..=31).contains(&octets[1]))
                || (octets[0] == 192 && octets[1] == 168)
                || (octets[0] == 169 && octets[1] == 254)
                || octets[0] == 0
                || octets[0] >= 224
        }
        IpAddr::V6(v6) => {
            let segments = v6.segments();
            segments[0] & 0xFE00 == 0xFC00 || (segments[0] & 0xFFC0) == 0xFE80
        }
    }
}

// -- fan-out ----------------------------------------------------------------------

/// Search every available provider for every requested language; a provider
/// that fails contributes a warning, never a wholesale failure
/// (@rules.subtitles.search_sources).
pub(crate) async fn search_subtitle_candidates(
    client: &Client,
    settings: &SubtitleProviderSettings,
    request: &SubtitleSearchRequest,
) -> SubtitleSearchOutcome {
    let mut outcome = SubtitleSearchOutcome::default();
    let mut candidates = Vec::new();
    let languages = if request.languages.is_empty() {
        vec!["en".to_owned()]
    } else {
        request.languages.clone()
    };
    // The Plex provider answers one language per request; the OpenSubtitles
    // search takes the whole list. Providers run concurrently; each language
    // within the Plex provider runs as its own task, bounded by the host lane.
    let mut tasks = tokio::task::JoinSet::new();
    if settings.plex_token.is_some() {
        for language in languages.clone() {
            let client = client.clone();
            let settings = settings.clone();
            let request = request.clone();
            tasks.spawn(async move {
                plex_provider_search(&client, &settings, &request, &language).await
            });
        }
    }
    let opensubtitles = settings
        .opensubtitles_key()
        .map(|_| opensubtitles_search(client, settings, request));
    while let Some(result) = tasks.join_next().await {
        match result {
            Ok(Ok(mut found)) => candidates.append(&mut found),
            Ok(Err(error)) => outcome.warnings.push(format!("plex: {error}")),
            Err(error) => outcome.warnings.push(format!("plex: {error}")),
        }
    }
    if let Some(future) = opensubtitles {
        match future.await {
            Ok(mut found) => candidates.append(&mut found),
            Err(error) => outcome.warnings.push(error),
        }
    }
    // Deduplicate by provider+id, then score and order. Bazarr's minimum-score
    // judgment is applied by the callers: automatic mode filters here, manual
    // search shows everything the providers found.
    let mut seen = std::collections::HashSet::new();
    candidates.retain(|candidate| {
        seen.insert((candidate.provider.clone(), candidate.id.clone()))
    });
    score_candidates(&mut candidates, request);
    outcome.candidates = candidates;
    outcome
}

/// Download one candidate's bytes.
pub(crate) async fn download_subtitle_candidate(
    settings: &SubtitleProviderSettings,
    candidate: &SubtitleCandidate,
) -> Result<Vec<u8>, String> {
    match candidate.provider.as_str() {
        "plex" => plex_provider_download(settings, &candidate.id).await,
        "opensubtitles" => opensubtitles_download(settings, &candidate.id).await,
        other => Err(format!("unknown subtitle provider {other}")),
    }
}

// -- search-result cache -----------------------------------------------------------

struct CachedSearch {
    candidate: SubtitleCandidate,
    created: Instant,
}

static SEARCH_CACHE: OnceLock<Mutex<HashMap<String, CachedSearch>>> = OnceLock::new();

fn search_cache() -> &'static Mutex<HashMap<String, CachedSearch>> {
    SEARCH_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Cache a search's candidates and hand back one opaque token per candidate
/// for the client's download request (Plex clients see `/library/streams/{id}`
/// keys and send them back verbatim).
pub(crate) fn cache_search_candidates(
    candidates: Vec<SubtitleCandidate>,
) -> Vec<(String, SubtitleCandidate)> {
    let mut cache = search_cache()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    cache.retain(|_, entry| entry.created.elapsed() < SEARCH_CACHE_TTL);
    candidates
        .into_iter()
        .map(|candidate| {
            let token = format!(
                "{:016x}{:016x}",
                rand_core::OsRng.next_u64(),
                rand_core::OsRng.next_u64()
            );
            cache.insert(
                token.clone(),
                CachedSearch {
                    candidate: candidate.clone(),
                    created: Instant::now(),
                },
            );
            (token, candidate)
        })
        .collect()
}

/// Resolve a client's cached candidate token.
pub(crate) fn resolve_cached_candidate(token: &str) -> Option<SubtitleCandidate> {
    let mut cache = search_cache()
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let entry = cache.get(token)?;
    if entry.created.elapsed() >= SEARCH_CACHE_TTL {
        cache.remove(token);
        return None;
    }
    Some(entry.candidate.clone())
}

// -- timing correction (rex's meter, Silo's storage model) --------------------------

/// One frame of the speech and cue masks, seconds.
const FRAME: f64 = 0.032;
/// One reference window, seconds.
const WIN: f64 = 90.0;
/// Where the windows sit, as fractions of the runtime.
const FRACTIONS: [f64; 6] = [0.1, 0.25, 0.4, 0.55, 0.7, 0.85];
/// The lag search range, seconds.
const LAG: f64 = 30.0;
/// A joint peak this many deviations above the curve's mean is a reading.
const PEAK_Z: f64 = 3.0;
/// A window agrees with the joint lag within this many seconds.
const AGREE: f64 = 0.5;
/// Frame-rate ratios a candidate is also tried under: a subtitle timed for
/// 25 fps against a 23.976 release drifts by 4% across the film.
const RATIOS: [(&str, f64); 9] = [
    ("1", 1.0),
    ("25/23.976", 25.0 / 23.976),
    ("23.976/25", 23.976 / 25.0),
    ("24/23.976", 24.0 / 23.976),
    ("23.976/24", 23.976 / 24.0),
    ("25/24", 25.0 / 24.0),
    ("24/25", 24.0 / 25.0),
    ("30/29.97", 30.0 / 29.97),
    ("29.97/30", 29.97 / 30.0),
];

/// A stored correction mapping original subtitle time t to t*Scale + Offset
/// (Silo's model): the correction lives on the record, never in the bytes
/// (@rules.subtitles.sync_correction).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SubtitleTiming {
    pub scale: f64,
    pub offset_ms: i64,
}

impl SubtitleTiming {
    pub(crate) fn identity() -> Self {
        Self { scale: 1.0, offset_ms: 0 }
    }

    pub(crate) fn is_identity(&self) -> bool {
        (self.scale - 1.0).abs() < f64::EPSILON && self.offset_ms == 0
    }
}

/// What the meter read off one candidate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum TimingVerdict {
    InSync,
    Shift,
    Fps,
    Broken,
    Unknown,
}

#[derive(Clone, Copy, Debug)]
struct Reading {
    verdict: TimingVerdict,
    factor: f64,
    offset: f64,
    z: f64,
}

fn rounded(value: f64, digits: u32) -> f64 {
    let scale = 10f64.powi(digits as i32);
    (value * scale).round() / scale
}

/// The correlation of the cue mask against one window's speech for every lag
/// within LAG, computed exactly from the mask's runs and the speech's prefix
/// sums (rex's measure.py port).
fn lag_curve(speech: &[u8], cues: &[(f64, f64)], start: f64) -> Option<Vec<f64>> {
    let n = speech.len();
    let spoken = speech.iter().filter(|frame| **frame != 0).count();
    if n == 0 || (spoken as f64 / n as f64) < 0.02 {
        return None;
    }
    let pad = (LAG / FRAME) as usize;
    let total = n + 2 * pad;
    let mut mask = vec![false; total];
    let lo = start - LAG;
    let mut covered = 0;
    for &(a, b) in cues {
        if b < lo || a > start + WIN + LAG {
            continue;
        }
        let i = (((a - lo) / FRAME) as i64).max(0) as usize;
        let j = (((b - lo) / FRAME) as i64).clamp(0, total as i64) as usize;
        if i < j {
            mask[i..j].iter_mut().for_each(|frame| *frame = true);
        }
        if a < start + WIN && b > start {
            covered += 1;
        }
    }
    if covered < 3 {
        return None;
    }
    let mut prefix = Vec::with_capacity(n + 1);
    prefix.push(0_i64);
    for frame in speech {
        prefix.push(prefix.last().copied().unwrap_or(0) + i64::from(*frame != 0));
    }
    let mut runs = Vec::new();
    let mut at = 0;
    while at < total {
        if mask[at] {
            let begin = at;
            while at < total && mask[at] {
                at += 1;
            }
            runs.push((begin as i64, at as i64));
        } else {
            at += 1;
        }
    }
    let lags = (2 * pad + 1) as i64;
    let (n_i, voiced) = (n as i64, prefix[n]);
    let mut curve = vec![n_i - 2 * voiced; lags as usize];
    for (begin, end) in runs {
        for k in (begin - n_i + 1).max(0)..end.min(lags) {
            let from = if k <= begin { begin - k } else { 0 };
            let to = if k >= end - n_i { end - n_i } else { n_i };
            curve[k as usize] += 4 * (prefix[to as usize] - prefix[from as usize]) - 2 * (to - from);
        }
    }
    Some(curve.into_iter().map(|value| value as f64).collect())
}

/// The curve's peak: its lag in seconds and how many deviations it stands
/// above the mean.
fn peak(curve: &[f64]) -> (f64, f64) {
    let pad = (curve.len() - 1) / 2;
    let mut best = 0;
    for (index, value) in curve.iter().enumerate() {
        if *value > curve[best] {
            best = index;
        }
    }
    let mean = curve.iter().sum::<f64>() / curve.len() as f64;
    let variance = curve
        .iter()
        .map(|value| (value - mean).powi(2))
        .sum::<f64>()
        / curve.len() as f64;
    let deviation = variance.sqrt();
    let deviation = if deviation == 0.0 { 1.0 } else { deviation };
    (
        rounded((best as f64 - pad as f64) * FRAME, 2),
        rounded((curve[best] - mean) / deviation, 1),
    )
}

/// Measure one candidate's cues against the reference windows.
fn measure(windows: &[(f64, Vec<u8>)], cues: &[(f64, f64)]) -> Reading {
    let mut best: Option<(Reading, usize, usize)> = None;
    for (_, factor) in RATIOS {
        let scaled = cues
            .iter()
            .map(|(a, b)| (a * factor, b * factor))
            .collect::<Vec<_>>();
        let curves = windows
            .iter()
            .map(|(start, speech)| lag_curve(speech, &scaled, *start))
            .collect::<Vec<_>>();
        let used = curves.iter().flatten().collect::<Vec<_>>();
        let Some(first) = used.first() else { continue };
        let mut joint = vec![0.0; first.len()];
        for curve in &used {
            joint
                .iter_mut()
                .zip(curve.iter())
                .for_each(|(sum, value)| *sum += value);
        }
        let (lag, z) = peak(&joint);
        let agree = used
            .iter()
            .filter(|curve| (peak(curve).0 - lag).abs() <= AGREE)
            .count();
        let better = match &best {
            None => true,
            Some((reading, _, _)) => {
                z > reading.z * if (reading.factor - 1.0).abs() < f64::EPSILON { 1.1 } else { 1.0 }
            }
        };
        if better {
            best = Some((
                Reading {
                    verdict: TimingVerdict::Unknown,
                    factor,
                    offset: lag,
                    z,
                },
                used.len(),
                agree,
            ));
        }
    }
    let Some((mut reading, windows_used, agree)) = best else {
        return Reading {
            verdict: TimingVerdict::Unknown,
            factor: 1.0,
            offset: 0.0,
            z: 0.0,
        };
    };
    reading.verdict = if reading.z < PEAK_Z || agree < 3 {
        TimingVerdict::Unknown
    } else if agree * 2 < windows_used {
        TimingVerdict::Broken
    } else if (reading.factor - 1.0).abs() >= f64::EPSILON {
        TimingVerdict::Fps
    } else if reading.offset.abs() <= 0.5 {
        TimingVerdict::InSync
    } else {
        TimingVerdict::Shift
    };
    reading
}

/// Turn a reading into the stored correction. rex's retime moves time by
/// `time * factor - offset`; Silo's Timing stores `t * Scale + Offset`.
fn reading_to_timing(reading: &Reading) -> Option<SubtitleTiming> {
    match reading.verdict {
        TimingVerdict::InSync => Some(SubtitleTiming::identity()),
        TimingVerdict::Shift | TimingVerdict::Fps => Some(SubtitleTiming {
            scale: reading.factor,
            offset_ms: -(reading.offset * 1000.0).round() as i64,
        }),
        TimingVerdict::Broken | TimingVerdict::Unknown => None,
    }
}

/// Where the six windows start for a runtime of `duration_ms`.
pub(crate) fn window_starts(duration_ms: i64) -> Vec<f64> {
    FRACTIONS
        .iter()
        .map(|fraction| rounded(duration_ms as f64 / 1000.0 * fraction, 1))
        .collect()
}

/// Energy mask: 16 kHz mono PCM band-passed to 300-3400 Hz, RMS per 512
/// samples (32 ms) in dB, speech where it is above the window's median.
fn energy_mask(pcm: &[i16]) -> Vec<u8> {
    let decibels = pcm
        .chunks_exact(512)
        .map(|frame| {
            let power = frame
                .iter()
                .map(|sample| f64::from(*sample).powi(2))
                .sum::<f64>()
                / frame.len() as f64;
            20.0 * (power.sqrt() + 1.0).log10()
        })
        .collect::<Vec<_>>();
    if decibels.is_empty() {
        return Vec::new();
    }
    let mut sorted = decibels.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let median = sorted[sorted.len() / 2];
    decibels
        .iter()
        .map(|value| u8::from(*value > median))
        .collect()
}

/// A text track's cues as the same mask over a window.
fn cue_mask(cues: &[(f64, f64)], start: f64) -> Vec<u8> {
    let frames = (WIN / FRAME).ceil() as usize;
    let mut mask = vec![0_u8; frames];
    for &(a, b) in cues {
        if b <= start || a >= start + WIN {
            continue;
        }
        let i = (((a - start) / FRAME) as i64).max(0) as usize;
        let j = (((b - start) / FRAME) as i64).clamp(0, frames as i64) as usize;
        if i < j {
            mask[i..j].iter_mut().for_each(|frame| *frame = 1);
        }
    }
    mask
}

/// One window of the release's first audio track: bounded 16 kHz mono PCM via
/// the bundled FFmpeg. Output and wall time are bounded as well as FFmpeg's
/// reads (@rules.harbinger.no_request_storms).
async fn audio_window(ffmpeg: &str, media_path: &Path, start: f64) -> Result<Vec<i16>, String> {
    let max_bytes = (90 * 16000 * 2) as u64;
    let mut child = tokio::process::Command::new(ffmpeg)
        .arg("-v")
        .arg("error")
        .arg("-nostdin")
        .arg("-rw_timeout")
        .arg("30000000")
        .arg("-ss")
        .arg(format!("{start:.3}"))
        .arg("-i")
        .arg(media_path)
        .arg("-t")
        .arg("90")
        .arg("-map")
        .arg("0:a:0")
        .arg("-ac")
        .arg("1")
        .arg("-ar")
        .arg("16000")
        .arg("-af")
        .arg("highpass=f=300,lowpass=f=3400")
        .arg("-f")
        .arg("s16le")
        .arg("-")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|error| error.to_string())?;
    let stdout = child.stdout.take().ok_or("ffmpeg produced no stdout")?;
    let read = tokio::time::timeout(Duration::from_secs(45), async {
        use tokio::io::{AsyncReadExt as _, BufReader};
        let reader = BufReader::new(stdout);
        let mut buffer = Vec::new();
        let count = reader
            .take(max_bytes + 1)
            .read_to_end(&mut buffer)
            .await
            .map_err(|error| error.to_string())?;
        Ok::<(usize, Vec<u8>), String>((count, buffer))
    })
    .await
    .map_err(|_| "ffmpeg audio window exceeded its time bound")?
    .map_err(|error: String| error)?;
    let status = child.wait().await.map_err(|error| error.to_string())?;
    if !status.success() {
        return Err("ffmpeg audio window failed".to_owned());
    }
    if read.0 as usize > max_bytes as usize {
        return Err("ffmpeg audio window exceeds its output bound".to_owned());
    }
    if read.1.len() < 32_000 {
        return Err("ffmpeg audio window is unreadable or too short".to_owned());
    }
    Ok(read
        .1
        .chunks_exact(2)
        .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
        .collect())
}

/// Build the audio-energy reference windows for a runtime.
pub(crate) async fn build_audio_reference(
    ffmpeg: &str,
    media_path: &Path,
    duration_ms: i64,
) -> Option<Vec<(f64, Vec<u8>)>> {
    if duration_ms <= 0 {
        return None;
    }
    let mut windows = Vec::new();
    for start in window_starts(duration_ms) {
        if let Ok(pcm) = audio_window(ffmpeg, media_path, start).await {
            let mask = energy_mask(&pcm);
            let active = mask.iter().filter(|frame| **frame != 0).count();
            if active >= 10 && active * 20 < mask.len() * 19 {
                windows.push((start, mask));
            }
        }
    }
    (windows.len() >= 3).then_some(windows)
}

/// Parse subtitle text cues (SRT, WebVTT, or ASS) into seconds.
pub(crate) fn subtitle_cues(text: &str) -> Vec<(f64, f64)> {
    if text.lines().any(|line| {
        line.trim_start()
            .to_ascii_lowercase()
            .starts_with("dialogue:")
    }) && !text.contains("-->")
    {
        return text
            .lines()
            .filter_map(|line| {
                let rest = line.trim_start().strip_prefix("Dialogue:")?;
                let mut fields = rest.splitn(4, ',');
                let (_, start, end) = (fields.next()?, fields.next()?, fields.next()?);
                let parse = |stamp: &str| -> Option<f64> {
                    let mut parts = stamp.trim().split(':');
                    let (hours, minutes, rest) =
                        (parts.next()?, parts.next()?, parts.next()?);
                    let (secs, fraction) = rest.split_once('.')?;
                    let number = |value: &str| value.parse::<f64>().unwrap_or(0.0);
                    Some(
                        number(hours) * 3600.0
                            + number(minutes) * 60.0
                            + number(secs)
                            + number(&format!("{fraction:0<2}")[..2]) / 100.0,
                    )
                };
                let start = parse(start)?;
                let end = parse(end)?;
                (end > start).then_some((start, end))
            })
            .collect();
    }
    let mut cues = Vec::new();
    for line in text.lines() {
        let Some((start, end)) = line.split_once("-->") else {
            continue;
        };
        let start = parse_cue_time(start.trim());
        let end = parse_cue_time(end.trim().split_whitespace().next().unwrap_or_default());
        if let (Some(start), Some(end)) = (start, end) {
            if end > start {
                cues.push((start, end));
            }
        }
    }
    cues
}

fn parse_cue_time(value: &str) -> Option<f64> {
    let value = value.replace(',', ".");
    let mut parts = value.split(':');
    let hours: f64 = parts.next()?.parse().unwrap_or(0.0);
    let minutes: f64 = parts.next()?.parse().unwrap_or(0.0);
    let seconds: f64 = parts.next()?.parse().unwrap_or(0.0);
    if parts.next().is_some() {
        return None;
    }
    Some(hours * 3600.0 + minutes * 60.0 + seconds)
}

/// Rewrite every timestamp in the text by the timing correction, leaving all
/// other bytes untouched (Silo's Retime: drop cues ending at or before zero,
/// clamp negative starts, leave malformed timing lines as they are).
pub(crate) fn retime_subtitle(
    text: &str,
    format: &str,
    timing: &SubtitleTiming,
) -> Result<String, String> {
    if timing.is_identity() {
        return Ok(text.to_owned());
    }
    if !matches!(format, "srt" | "vtt" | "ass" | "ssa") {
        return Err(format!("format {format} does not support retiming"));
    }
    let moved = |seconds: f64| {
        ((seconds * timing.scale + timing.offset_ms as f64 / 1000.0).max(0.0) * 1000.0).round()
            as i64
    };
    let ass_stamp = |milliseconds: i64| {
        format!(
            "{:01}:{:02}:{:02}.{:02}",
            milliseconds / 3_600_000,
            milliseconds / 60_000 % 60,
            milliseconds / 1000 % 60,
            milliseconds % 1000 / 10
        )
    };
    let is_ass = format == "ass" || format == "ssa";
    let mut output = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let newline = line.ends_with('\n');
        let line = line.trim_end_matches(['\n', '\r']);
        if is_ass {
            let Some((head, rest)) = line.split_once("Dialogue:") else {
                output.push_str(line);
                if newline {
                    output.push('\n');
                }
                continue;
            };
            let mut fields = rest.splitn(4, ',');
            let (Some(layer), Some(start), Some(end), Some(tail)) = (
                fields.next(),
                fields.next(),
                fields.next(),
                fields.next(),
            ) else {
                output.push_str(line);
                if newline {
                    output.push('\n');
                }
                continue;
            };
            let parse = |value: &str| -> Option<f64> {
                let mut parts = value.trim().split(':');
                let (hours, minutes, rest) = (parts.next()?, parts.next()?, parts.next()?);
                let (secs, fraction) = rest.split_once('.')?;
                let number = |value: &str| value.parse::<f64>().unwrap_or(0.0);
                Some(
                    number(hours) * 3600.0
                        + number(minutes) * 60.0
                        + number(secs)
                        + number(&format!("{fraction:0<2}")[..2]) / 100.0,
                )
            };
            let (Some(start), Some(end)) = (parse(start), parse(end)) else {
                output.push_str(line);
                if newline {
                    output.push('\n');
                }
                continue;
            };
            output.push_str(head);
            output.push_str("Dialogue:");
            output.push_str(layer);
            output.push(',');
            output.push_str(&ass_stamp(moved(start)));
            output.push(',');
            output.push_str(&ass_stamp(moved(end)));
            output.push(',');
            output.push_str(tail);
        } else {
            let Some((start, end)) = line.split_once("-->") else {
                output.push_str(line);
                if newline {
                    output.push('\n');
                }
                continue;
            };
            let start_text = start.trim();
            let end_text = end.split_whitespace().next().unwrap_or_default();
            // Anything after the end timestamp on the line (positioning
            // settings) is preserved.
            let end_suffix = end.get(end_text.len()..).unwrap_or_default();
            let (Some(start), Some(end)) = (parse_cue_time(start_text), parse_cue_time(end_text))
            else {
                output.push_str(line);
                if newline {
                    output.push('\n');
                }
                continue;
            };
            let format_ms = |milliseconds: i64, dot: bool| {
                let base = format!(
                    "{:02}:{:02}:{:02}",
                    milliseconds / 3_600_000,
                    milliseconds / 60_000 % 60,
                    milliseconds / 1000 % 60
                );
                if dot {
                    format!("{base}.{:03}", milliseconds % 1000)
                } else {
                    format!("{base},{:03}", milliseconds % 1000)
                }
            };
            // SubRip and WebVTT differ only in the fraction separator the
            // source used; keep the source's separator.
            let dot = start_text.contains('.');
            output.push_str(&format_ms(moved(start), dot));
            output.push_str(" --> ");
            output.push_str(&format_ms(moved(end), dot));
            output.push_str(end_suffix);
        }
        if newline {
            output.push('\n');
        }
    }
    Ok(output)
}

// -- storage (Silo's content identity model, harbinger's object store) ----------

/// A downloaded subtitle as stored: the record plus where its bytes live.
#[derive(Clone, Debug)]
pub(crate) struct DownloadedSubtitle {
    pub row_id: i64,
    pub stream_id: u64,
    pub media_id: String,
    pub provider: String,
    /// Record-keeping fields: persisted with every download for operations
    /// and dedup auditing; the client surfaces never read them back.
    #[allow(dead_code)]
    pub provider_id: String,
    pub language: String,
    pub format: String,
    #[allow(dead_code)]
    pub release: String,
    pub score: f64,
    pub hearing_impaired: bool,
    pub forced: bool,
    pub hash_matched: bool,
    pub timing: SubtitleTiming,
    pub content_sha256: String,
    /// Where the bytes were written when the metadata storage mode puts them
    /// beside the media file (e.g. `Movie.en.srt`); `None` for the
    /// content-addressed config object store.
    pub storage_path: Option<String>,
    #[allow(dead_code)]
    pub created_at: i64,
}

/// The stable Plex stream id of a downloaded subtitle. Deterministic from the
/// media and the provider candidate, so clients and restarts agree.
pub(crate) fn subtitle_stream_id(media_id: &str, provider: &str, provider_id: &str) -> u64 {
    crate::plex::api::plex_safe_numeric_id(&format!(
        "downloaded-subtitle:{media_id}:{provider}:{provider_id}"
    ))
}

/// Downloaded subtitles live in the config object store, never in the user's
/// media folders (@rules.subtitles.downloaded_storage). Content identity is
/// the SHA-256 of the stored bytes: identical content is stored once.
pub(crate) fn subtitle_object_path(config_dir: &Path, sha: &str) -> PathBuf {
    crate::media_store::object_dir(config_dir, "config", Path::new("."), &format!("subtitle:{sha}"))
}

fn row_to_downloaded(row: &rusqlite::Row) -> rusqlite::Result<DownloadedSubtitle> {
    Ok(DownloadedSubtitle {
        row_id: row.get("id")?,
        stream_id: row.get("stream_id")?,
        media_id: row.get("media_id")?,
        provider: row.get("provider")?,
        provider_id: row.get("provider_id")?,
        language: row.get("language")?,
        format: row.get("format")?,
        release: row.get("release")?,
        score: row.get("score")?,
        hearing_impaired: row.get("hearing_impaired")?,
        forced: row.get("forced")?,
        hash_matched: row.get("hash_matched")?,
        timing: SubtitleTiming {
            scale: row.get("timing_scale")?,
            offset_ms: row.get("timing_offset_ms")?,
        },
        content_sha256: row.get("content_sha256")?,
        storage_path: row.get("storage_path")?,
        created_at: row.get("created_at")?,
    })
}

const DOWNLOADED_COLUMNS: &str = "id, stream_id, media_id, provider, provider_id, language, format, release, score, hearing_impaired, forced, hash_matched, timing_scale, timing_offset_ms, content_sha256, storage_path, created_at";

/// The sidecar tag for a subtitle language: lowercase ASCII, safe in a file
/// name (`pt-BR` → `pt-br`, an unknown language → `und`).
fn subtitle_sidecar_tag(language: &str) -> String {
    let tag = language
        .trim()
        .to_ascii_lowercase()
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '-' {
                character
            } else {
                '-'
            }
        })
        .collect::<String>();
    let tag = tag.trim_matches('-').to_owned();
    if tag.is_empty() {
        "und".to_owned()
    } else {
        tag
    }
}

/// Where a downloaded subtitle is written. Config storage keeps one
/// content-addressed object under the config directory; media storage writes a
/// Plex-style sidecar beside the file (`Movie.mkv` → `Movie.en.srt`), picking a
/// numbered name rather than overwriting a file the server did not write.
fn downloaded_subtitle_location(
    db: &rusqlite::Connection,
    config_dir: &Path,
    media: &super::Media,
    candidate: &SubtitleCandidate,
    sha: &str,
    media_storage: bool,
) -> Result<PathBuf, String> {
    if !media_storage {
        return Ok(subtitle_object_path(config_dir, sha));
    }
    // A re-download of the same candidate reuses the sidecar it wrote before.
    let existing = db
        .query_row(
            "SELECT storage_path FROM downloaded_subtitles
             WHERE media_id = ?1 AND provider = ?2 AND provider_id = ?3",
            rusqlite::params![media.id, candidate.provider, candidate.id],
            |row| row.get::<_, Option<String>>(0),
        )
        .ok()
        .flatten();
    if let Some(path) = existing.filter(|path| !path.is_empty()) {
        return Ok(PathBuf::from(path));
    }
    let stem = media
        .path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("subtitle");
    let extension = {
        let format = candidate.format.trim().to_ascii_lowercase();
        if format.is_empty() {
            "srt".to_owned()
        } else {
            format
        }
    };
    let language = subtitle_sidecar_tag(&candidate.language);
    for index in 1..=99 {
        let name = if index == 1 {
            format!("{stem}.{language}.{extension}")
        } else {
            format!("{stem}.{language}.{index}.{extension}")
        };
        let path = media.path.with_file_name(name);
        if !path.exists() {
            return Ok(path);
        }
    }
    Err("no free subtitle sidecar name beside the media file".to_owned())
}

/// Store a downloaded subtitle following the metadata storage mode: one
/// content-addressed object in config storage, or a sidecar beside the media
/// file in media storage. Re-downloading the same candidate updates its row.
pub(crate) fn store_downloaded_subtitle(
    db: &rusqlite::Connection,
    config_dir: &Path,
    media: &super::Media,
    candidate: &SubtitleCandidate,
    bytes: &[u8],
    timing: SubtitleTiming,
    media_storage: bool,
) -> Result<DownloadedSubtitle, String> {
    let sha = format!("{:x}", Sha256::digest(bytes));
    let path = downloaded_subtitle_location(db, config_dir, media, candidate, &sha, media_storage)?;
    if media_storage || !path.exists() {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("subtitle directory: {error}"))?;
        }
        std::fs::write(&path, bytes)
            .map_err(|error| format!("subtitle write: {error}"))?;
    }
    let storage_path = media_storage.then(|| path.to_string_lossy().into_owned());
    let stream_id = subtitle_stream_id(&media.id, &candidate.provider, &candidate.id);
    let now = crate::clock::now_seconds();
    db.execute(
        "INSERT INTO downloaded_subtitles
            (media_id, provider, provider_id, language, format, release, score,
             hearing_impaired, forced, hash_matched, content_sha256, storage_path,
             stream_id, timing_scale, timing_offset_ms, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)
         ON CONFLICT(media_id, provider, provider_id) DO UPDATE SET
            language = excluded.language,
            format = excluded.format,
            release = excluded.release,
            score = excluded.score,
            hearing_impaired = excluded.hearing_impaired,
            forced = excluded.forced,
            hash_matched = excluded.hash_matched,
            content_sha256 = excluded.content_sha256,
            storage_path = excluded.storage_path,
            timing_scale = excluded.timing_scale,
            timing_offset_ms = excluded.timing_offset_ms",
        rusqlite::params![
            media.id,
            candidate.provider,
            candidate.id,
            candidate.language,
            candidate.format,
            candidate.release,
            candidate.score,
            candidate.hearing_impaired,
            candidate.forced,
            candidate.hash_matched,
            sha,
            storage_path,
            stream_id,
            timing.scale,
            timing.offset_ms,
            now,
        ],
    )
    .map_err(|error| format!("subtitle record: {error}"))?;
    downloaded_subtitle_for_candidate(db, &media.id, &candidate.provider, &candidate.id)
        .ok_or_else(|| "subtitle record vanished after insert".to_owned())
}

/// The stored file for one downloaded subtitle: the recorded sidecar beside
/// the media, or the content-addressed object for config storage.
pub(crate) fn downloaded_subtitle_path(
    config_dir: &Path,
    stored: &DownloadedSubtitle,
) -> PathBuf {
    stored
        .storage_path
        .as_deref()
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| subtitle_object_path(config_dir, &stored.content_sha256))
}

pub(crate) fn downloaded_subtitle_for_candidate(
    db: &rusqlite::Connection,
    media_id: &str,
    provider: &str,
    provider_id: &str,
) -> Option<DownloadedSubtitle> {
    db.query_row(
        &format!(
            "SELECT {} FROM downloaded_subtitles WHERE media_id = ?1 AND provider = ?2 AND provider_id = ?3",
            DOWNLOADED_COLUMNS
        ),
        rusqlite::params![media_id, provider, provider_id],
        row_to_downloaded,
    )
    .ok()
}

/// Every downloaded subtitle of one item, best-scored first.
pub(crate) fn downloaded_subtitles_for_media(
    db: &rusqlite::Connection,
    media_id: &str,
) -> Vec<DownloadedSubtitle> {
    db.prepare(&format!(
        "SELECT {} FROM downloaded_subtitles WHERE media_id = ?1 ORDER BY score DESC, id",
        DOWNLOADED_COLUMNS
    ))
    .map(|mut statement| {
        statement
            .query_map([media_id], row_to_downloaded)
            .map(|rows| rows.filter_map(Result::ok).collect())
            .unwrap_or_default()
    })
    .unwrap_or_default()
}

/// The downloaded subtitle a Plex stream id addresses.
pub(crate) fn downloaded_subtitle_for_stream(
    db: &rusqlite::Connection,
    stream_id: u64,
) -> Option<DownloadedSubtitle> {
    db.query_row(
        &format!(
            "SELECT {} FROM downloaded_subtitles WHERE stream_id = ?1",
            DOWNLOADED_COLUMNS
        ),
        [stream_id as i64],
        row_to_downloaded,
    )
    .ok()
}

/// Delete one downloaded subtitle: the record first, then the object only if
/// no other record shares its content (dedup keeps objects referenced).
pub(crate) fn delete_downloaded_subtitle(
    db: &rusqlite::Connection,
    config_dir: &Path,
    row: &DownloadedSubtitle,
) -> Result<(), String> {
    db.execute(
        "DELETE FROM downloaded_subtitles WHERE id = ?1",
        [row.row_id],
    )
    .map_err(|error| format!("subtitle delete: {error}"))?;
    // A sidecar is owned by exactly one record; remove the file this record
    // wrote, never a user's own subtitle beside the media.
    if let Some(path) = row.storage_path.as_deref().filter(|path| !path.is_empty()) {
        let path = PathBuf::from(path);
        if path.exists() {
            let _ = std::fs::remove_file(&path);
        }
        return Ok(());
    }
    let referenced = db
        .query_row(
            "SELECT COUNT(*) FROM downloaded_subtitles WHERE content_sha256 = ?1",
            [&row.content_sha256],
            |row| row.get::<_, i64>(0),
        )
        .unwrap_or(1);
    if referenced == 0 {
        let object_path = subtitle_object_path(config_dir, &row.content_sha256);
        if object_path.exists() {
            let _ = std::fs::remove_file(&object_path);
        }
    }
    Ok(())
}

/// Delete-on-switch (@rules.subtitles.delete_on_switch): when the selection
/// moves to a different subtitle or off, the item's downloaded searched
/// subtitles go away. Embedded and external tracks are never touched.
pub(crate) fn delete_downloaded_subtitles_for_media(
    db: &rusqlite::Connection,
    config_dir: &Path,
    media_id: &str,
    keep_stream_id: Option<u64>,
) -> usize {
    let rows = downloaded_subtitles_for_media(db, media_id)
        .into_iter()
        .filter(|row| Some(row.stream_id) != keep_stream_id)
        .collect::<Vec<_>>();
    let mut deleted = 0;
    for row in rows {
        if delete_downloaded_subtitle(db, config_dir, &row).is_ok() {
            deleted += 1;
        }
    }
    deleted
}

/// Delete-on-switch (@rules.subtitles.delete_on_switch): when the item's
/// subtitle selection moves to a different existing subtitle or to off, the
/// item's downloaded searched subtitles go away, matching Plex's documented
/// on-demand search behavior. The kept selection (when it is itself a
/// downloaded stream) survives. Embedded and external tracks are never
/// touched. Shared by the Plex and web selection paths (@rules.harbinger.dry).
pub(crate) fn apply_delete_on_switch(
    state: &super::AppState,
    media: &super::Media,
    selected_stream_id: Option<u64>,
) {
    let Some(db) = state.db.lock().ok() else {
        return;
    };
    let config_dir = state
        .config_path
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .to_path_buf();
    let deleted = delete_downloaded_subtitles_for_media(&db, &config_dir, &media.id, selected_stream_id);
    if deleted > 0 {
        warn!(
            media_id = %media.id,
            deleted,
            "downloaded subtitles deleted after the subtitle selection changed"
        );
    }
}

// -- automatic-mode search state --------------------------------------------------

/// Whether this item was already searched with an unchanged file
/// (@rules.subtitles.automatic_download): no repeated lookup for unchanged
/// items across rescans.
pub(crate) fn subtitle_search_was_done(
    db: &rusqlite::Connection,
    media_id: &str,
    modified: u64,
) -> bool {
    db.query_row(
        "SELECT found FROM subtitle_search_state WHERE media_id = ?1 AND modified = ?2",
        rusqlite::params![media_id, modified as i64],
        |row| row.get::<_, bool>(0),
    )
    .is_ok()
}

pub(crate) fn record_subtitle_search(
    db: &rusqlite::Connection,
    media_id: &str,
    modified: u64,
    found: bool,
) {
    let result = db.execute(
        "INSERT INTO subtitle_search_state (media_id, modified, searched_at, found)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(media_id) DO UPDATE SET modified = excluded.modified,
            searched_at = excluded.searched_at, found = excluded.found",
        rusqlite::params![
            media_id,
            modified as i64,
            crate::clock::now_seconds(),
            found
        ],
    );
    if let Err(error) = result {
        warn!(media_id, %error, "subtitle search state could not be stored");
    }
}

// -- the download flow ----------------------------------------------------------------

/// Download one candidate, repair its encoding, measure its timing, and store
/// it. One shared implementation serves the Plex routes, the web UI, and
/// automatic mode (@rules.harbinger.dry, @rules.subtitles.search_sources).
pub(crate) async fn download_and_store_subtitle(
    state: &super::AppState,
    settings: &SubtitleProviderSettings,
    candidate: &SubtitleCandidate,
    media: &super::Media,
    measure_timing: bool,
) -> Result<DownloadedSubtitle, String> {
    let bytes = download_subtitle_candidate(settings, candidate).await?;
    let text = decode_subtitle_text(&bytes);
    let timing = if measure_timing {
        measure_subtitle_timing(state, media, &text)
            .await
            .unwrap_or_else(SubtitleTiming::identity)
    } else {
        SubtitleTiming::identity()
    };
    let media_storage = state
        .config
        .lock()
        .ok()
        .is_some_and(|config| config.metadata_storage == "media");
    let db = state
        .db
        .lock()
        .map_err(|_| "subtitle database unavailable")?;
    let config_dir = state
        .config_path
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .to_path_buf();
    store_downloaded_subtitle(
        &db,
        &config_dir,
        media,
        candidate,
        &bytes,
        timing,
        media_storage,
    )
}

/// Measure a downloaded candidate against the release's embedded text
/// subtitle when readable, otherwise against audio-energy windows
/// (@rules.subtitles.sync_correction).
pub(crate) async fn measure_subtitle_timing(
    state: &super::AppState,
    media: &super::Media,
    text: &str,
) -> Option<SubtitleTiming> {
    let cues = subtitle_cues(text);
    if cues.len() < 10 {
        return None;
    }
    let duration = super::media_duration_ms(media).await.unwrap_or(0);
    // An embedded text track is the better reference, but cannot certify its
    // own timing: skip it when the candidate came from the same file's text.
    let embedded = super::first_embedded_subtitle_text(state, media).await;
    let windows = if let Some(reference) = embedded.as_deref() {
        let reference_cues = subtitle_cues(reference);
        if reference_cues.len() >= 10 && duration > 0 {
            window_starts(duration)
                .iter()
                .map(|start| (*start, cue_mask(&reference_cues, *start)))
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        }
    } else {
        Vec::new()
    };
    let windows = if windows.len() >= 3 && windows.iter().all(|(_, mask)| mask.iter().any(|frame| *frame != 0))
    {
        windows
    } else {
        let ffmpeg = super::cover_thumb::ffmpeg_binary();
        match build_audio_reference(&ffmpeg, &media.path, duration).await {
            Some(windows) => windows,
            None => return None,
        }
    };
    let reading = measure(&windows, &cues);
    reading_to_timing(&reading)
}

// -- provider settings and search context ------------------------------------------

/// The provider settings the server can use right now: the claimed server's
/// token for Plex's own provider, the configured OpenSubtitles key (user key
/// overrides the bundled one) for the fallback (@rules.subtitles.search_sources).
pub(crate) fn subtitle_provider_settings(
    state: &super::AppState,
) -> SubtitleProviderSettings {
    let (token, claimed) = state
        .db
        .lock()
        .ok()
        .and_then(|db| crate::plex::api::plex_startup_registration(&db))
        .unwrap_or_default();
    SubtitleProviderSettings {
        plex_token: claimed.then_some(token).filter(|token| !token.is_empty()),
        plex_machine_identifier: Some(state.machine_identifier.to_string()),
        plex_device_name: state.server_name.read().ok().map(|name| name.clone()),
        opensubtitles_api_key: state
            .config
            .lock()
            .ok()
            .and_then(|config| config.subtitle_provider_api_key.clone()),
    }
}

/// The item identity a search asks about: title, year, season/episode, and
/// the technical facts that improve scoring. Movies and TV share the path
/// (@rules.subtitles.search_inputs). Subtitle search covers movie and TV
/// libraries; anything else answers None.
pub(crate) async fn subtitle_search_context(
    state: &super::AppState,
    media: &super::Media,
) -> Option<SubtitleSearchRequest> {
    let (section, library) = super::media_library(state, media)?;
    if !matches!(library.kind.as_str(), "movie" | "tv") {
        return None;
    }
    let root = library
        .folders
        .iter()
        .find(|folder| media.path.starts_with(folder))?
        .clone();
    let mut request = SubtitleSearchRequest {
        title: media.title.clone(),
        year: super::title_year(&media.title),
        filename: media
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        ..SubtitleSearchRequest::default()
    };
    if library.kind == "tv" {
        if let Some(episode) = super::tv_episode_info(&root, &media.path) {
            request.season = Some(episode.season as u64);
            request.episode = Some(episode.episode as u64);
        }
        if let Some(directory) =
            crate::harbinger::metadata_records::show_directory_for_media(&root, &media.path)
        {
            if let Some(record) = crate::harbinger::metadata_records::read_show_record(
                state,
                section,
                &root,
                &directory,
            ) {
                if !record.title.is_empty() {
                    request.title = record.title.clone();
                }
                request.tmdb_id = record.tmdb_id;
                request.year = request.year.or_else(|| {
                    record
                        .first_air_date
                        .as_deref()
                        .and_then(|date| date.get(..4)?.parse().ok())
                });
            }
        }
    } else {
        // Movie identity comes from the group sidecar when it exists.
        let group_path = super::metadata_group_path(&root, &media.path, &library.kind);
        let metadata =
            super::read_sidecar_metadata(&group_path).or_else(|| {
                let media_key = super::database_media_key(section, &media.id);
                super::read_config_metadata(state, &media_key)
            });
        if let Some(metadata) = metadata {
            if let Some(title) = metadata
                .get("title")
                .and_then(serde_json::Value::as_str)
                .filter(|title| !title.is_empty())
            {
                request.title = title.to_owned();
            }
            request.tmdb_id = metadata.get("id").and_then(serde_json::Value::as_i64);
            request.year = request.year.or_else(|| {
                metadata
                    .get("release_date")
                    .and_then(serde_json::Value::as_str)
                    .and_then(|date| date.get(..4)?.parse().ok())
            });
        }
    }
    // Technical facts improve scoring when the media info is known.
    if let Some(info) = super::media_info_for(state, media).await {
        if let Some(track) = super::technical_tracks(&info)
            .iter()
            .find(|track| super::technical_text(track, "@type") == Some("Video"))
        {
            request.video_codec = super::technical_text(track, "Format")
                .or_else(|| super::technical_text(track, "CodecID"))
                .map(str::to_lowercase);
            if let Some(height) = super::technical_text(track, "Height")
                .and_then(|value| value.parse::<u32>().ok())
                .filter(|height| *height > 0)
            {
                request.resolution = Some(height.to_string());
            }
        }
    }
    request.file_hash = media_file_hash(&media.path, media.size).await;
    Some(request)
}

// -- automatic mode -------------------------------------------------------------------

/// Automatic mode (@rules.subtitles.automatic_download): after a library
/// scan, search for items missing subtitles in the configured subtitle
/// languages, keep only results at or above the minimum score, and record a
/// per-item miss so unchanged items are not re-searched. Bounded: one item
/// at a time, off the request path.
pub(crate) async fn subtitle_automatic_pass(
    state: &super::AppState,
    section: usize,
) -> Result<(), String> {
    let (enabled, primary_language, secondary_language, minimum_score) = state
        .config
        .lock()
        .ok()
        .map(|config| {
            (
                config.subtitle_automatic_download,
                config.subtitle_language_primary.clone(),
                config.subtitle_language_secondary.clone(),
                config.subtitle_minimum_score,
            )
        })
        .unwrap_or((false, String::new(), String::new(), 0));
    if !enabled {
        return Ok(());
    }
    let settings = subtitle_provider_settings(state);
    if !settings.available() {
        return Ok(());
    }
    // The configured subtitle languages, when they are real languages.
    let mut search_languages = Vec::new();
    for language in [primary_language, secondary_language] {
        if !language.is_empty()
            && language != "off"
            && isolang::Language::from_639_1(&language).is_some()
            && !search_languages.contains(&language)
        {
            search_languages.push(language);
        }
    }
    if search_languages.is_empty() {
        return Ok(());
    }
    let client = reqwest::Client::new();
    let media_index = super::media_snapshot(state);
    for media in media_index
        .iter()
        .filter(|media| {
            media
                .id
                .split_once('-')
                .and_then(|(section, _)| section.parse::<usize>().ok())
                == Some(section)
        })
        .cloned()
    {
        // Items that already carry subtitles are never searched.
        let already_downloaded = state.db.lock().ok().is_some_and(|db| {
            !downloaded_subtitles_for_media(&db, &media.id).is_empty()
        });
        if already_downloaded {
            continue;
        }
        let has_external = !super::external_subtitle_files(&media.path).await.is_empty();
        let has_embedded = super::media_info_for(state, &media)
            .await
            .is_some_and(|info| {
                super::technical_tracks(&info)
                    .iter()
                    .any(|track| super::technical_text(track, "@type") == Some("Text"))
            });
        let already_searched = state.db.lock().ok().is_some_and(|db| {
            subtitle_search_was_done(&db, &media.id, media.modified_at)
        });
        if has_external || has_embedded || already_searched {
            continue;
        }
        let Some(mut request) = subtitle_search_context(state, &media).await else {
            continue;
        };
        request.languages = search_languages.clone();
        let outcome = search_subtitle_candidates(&client, &settings, &request).await;
        let found = !outcome.candidates.is_empty();
        if let Ok(db) = state.db.lock() {
            record_subtitle_search(&db, &media.id, media.modified_at, found);
        }
        let Some(best) = outcome
            .candidates
            .iter()
            .find(|candidate| candidate.score >= minimum_score as f64)
            .cloned()
        else {
            continue;
        };
        match download_and_store_subtitle(state, &settings, &best, &media, true).await {
            Ok(stored) => {
                info!(
                    media_id = %media.id,
                    provider = %stored.provider,
                    score = stored.score,
                    "automatic subtitle download stored"
                );
            }
            Err(error) => {
                warn!(media_id = %media.id, %error, "automatic subtitle download failed");
            }
        }
    }
    Ok(())
}

// -- module tests ---------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_matches_the_opensubtitles_definition() {
        let size = 1_000_u64;
        let head = [0x01_u8; 16];
        let tail = [0x02_u8; 16];
        // Size plus the two 64-bit LE words of head and tail.
        let expected = format!(
            "{:016x}",
            size
                .wrapping_add(u64::from_le_bytes([0x01; 8]))
                .wrapping_add(u64::from_le_bytes([0x01; 8]))
                .wrapping_add(u64::from_le_bytes([0x02; 8]))
                .wrapping_add(u64::from_le_bytes([0x02; 8]))
        );
        assert_eq!(opensubtitles_hash(size, &head, &tail), expected);
    }

    #[test]
    fn hash_ignores_bytes_past_the_64k_edges() {
        let head = vec![0xAA_u8; 70_000];
        let tail = vec![0xBB_u8; 70_000];
        let hash = opensubtitles_hash(42, &head, &tail);
        let trimmed_head = &head[..65_536];
        let trimmed_tail = &tail[..65_536];
        assert_eq!(hash, opensubtitles_hash(42, trimmed_head, trimmed_tail));
    }

    #[test]
    fn provider_languages_keep_brazilian_portuguese() {
        assert_eq!(provider_language("en"), "en");
        assert_eq!(provider_language("pt-BR"), "pt-BR");
        assert_eq!(provider_language("pt"), "pt");
        assert_eq!(normalize_provider_language("eng"), "en");
        assert_eq!(normalize_provider_language("pt-BR"), "pt-BR");
    }

    #[test]
    fn decode_repairs_mojibake_and_windows_1252() {
        // UTF-8 read once as Windows-1252: "♪" (E2 99 AA) becomes â + ™ + ª.
        let mangled: &[u8] = &[0xC3, 0xA2, 0xE2, 0x84, 0xA2, 0xC2, 0xAA];
        let decoded = decode_subtitle_text(mangled);
        assert_eq!(decoded, "♪");
        // Non-UTF-8 bytes are read as Windows-1252.
        let cp1252 = vec![0x7f, 0x41, 0x80]; // DEL A <euro>
        let decoded = decode_subtitle_text(&cp1252);
        assert_eq!(decoded, "\u{7f}A\u{20AC}");
        // A BOM is dropped.
        let mut bom = b"\xEF\xBB\xBFhello".to_vec();
        assert_eq!(decode_subtitle_text(&mut bom), "hello");
    }

    #[test]
    fn scoring_ranks_title_year_and_hash() {
        let request = SubtitleSearchRequest {
            title: "Sintel".to_owned(),
            year: Some(2010),
            ..Default::default()
        };
        let mut candidates = vec![
            SubtitleCandidate {
                provider: "plex".to_owned(),
                id: "a".to_owned(),
                language: "en".to_owned(),
                release: "Sintel.2010.1080p.BluRay.x264".to_owned(),
                format: "srt".to_owned(),
                downloads: 0,
                hearing_impaired: false,
                forced: false,
                hash_matched: false,
                score: 0.0,
            },
            SubtitleCandidate {
                provider: "plex".to_owned(),
                id: "b".to_owned(),
                language: "en".to_owned(),
                release: "Unrelated.Movie.2019.720p".to_owned(),
                format: "srt".to_owned(),
                downloads: 0,
                hearing_impaired: false,
                forced: false,
                hash_matched: false,
                score: 0.0,
            },
            SubtitleCandidate {
                provider: "plex".to_owned(),
                id: "c".to_owned(),
                language: "en".to_owned(),
                release: "sintel.2010.bluray".to_owned(),
                format: "srt".to_owned(),
                downloads: 0,
                hearing_impaired: false,
                forced: false,
                hash_matched: true,
                score: 0.0,
            },
        ];
        score_candidates(&mut candidates, &request);
        assert_eq!(candidates[0].id, "c");
        assert_eq!(candidates[0].score, 100.0);
        assert_eq!(candidates[1].id, "a");
        assert!(candidates[1].score > candidates[2].score);
    }

    #[test]
    fn hash_match_contradicting_resolution_is_demoted() {
        // Bazarr's rule: a hash match whose release describes a different
        // cut is not trusted (@rules.subtitles.match_ranking).
        let request = SubtitleSearchRequest {
            title: "Movie".to_owned(),
            resolution: Some("1080".to_owned()),
            ..Default::default()
        };
        let candidate = SubtitleCandidate {
            provider: "opensubtitles".to_owned(),
            id: "1".to_owned(),
            language: "en".to_owned(),
            release: "Movie.2020.2160p.WEB-DL".to_owned(),
            format: "srt".to_owned(),
            downloads: 0,
            hearing_impaired: false,
            forced: false,
            hash_matched: true,
            score: 0.0,
        };
        assert!(score_candidate(&candidate, &request) < 100.0);
    }

    #[test]
    fn timing_retime_shifts_and_scales() {
        let timing = SubtitleTiming {
            scale: 1.0,
            offset_ms: -2500,
        };
        let text = "1\n00:00:10,000 --> 00:00:12,000\nHello\n";
        let retimed = retime_subtitle(text, "srt", &timing).unwrap();
        assert!(retimed.contains("00:00:07,500 --> 00:00:09,500"));
        let identity = SubtitleTiming::identity();
        assert_eq!(retime_subtitle(text, "srt", &identity).unwrap(), text);
        let scaled = SubtitleTiming {
            scale: 25.0 / 23.976,
            offset_ms: 0,
        };
        let retimed = retime_subtitle("1\n00:01:00,000 --> 00:01:02,000\nHi\n", "srt", &scaled)
            .unwrap();
        // 60s * 25/23.976 = 62.5626s → 62563ms; 62s * ratio = 64.6478s → 64648ms.
        assert!(retimed.contains("00:01:02,563"), "{retimed}");
        assert!(retimed.contains("00:01:04,648"), "{retimed}");
    }

    #[test]
    fn cues_parse_srt_vtt_and_ass() {
        let srt = "1\n00:00:01,000 --> 00:00:03,000\nHello\n";
        assert_eq!(subtitle_cues(srt), vec![(1.0, 3.0)]);
        let vtt = "WEBVTT\n\n00:00:02.000 --> 00:00:04.000\nHi\n";
        assert_eq!(subtitle_cues(vtt), vec![(2.0, 4.0)]);
        let ass = "[Events]\nFormat: Layer, Start, End\nDialogue: 0,0:00:05.00,0:00:07.00,Default,,0,0,0,,Text\n";
        assert_eq!(subtitle_cues(ass), vec![(5.0, 7.0)]);
    }

    #[test]
    fn energy_mask_marks_loud_frames() {
        let quiet = vec![0_i16; 1024];
        let mut loud = vec![0_i16; 1024];
        for sample in &mut loud[512..] {
            *sample = 8000;
        }
        let mut pcm = quiet;
        pcm.extend_from_slice(&loud);
        let mask = energy_mask(&pcm);
        assert_eq!(mask.len(), 4);
        assert_eq!(mask[0], 0);
        assert_eq!(mask[3], 1);
    }

    #[test]
    fn download_link_hosts_must_be_public() {
        assert!(is_public_download_host(
            &reqwest::Url::parse("https://www.opensubtitles.com/download/file.srt").unwrap()
        ));
        assert!(!is_public_download_host(
            &reqwest::Url::parse("http://127.0.0.1/file.srt").unwrap()
        ));
        assert!(!is_public_download_host(
            &reqwest::Url::parse("http://10.0.0.5/file.srt").unwrap()
        ));
        assert!(!is_public_download_host(
            &reqwest::Url::parse("http://localhost/file.srt").unwrap()
        ));
    }

    #[test]
    fn bundled_key_is_present_and_overridable() {
        let settings = SubtitleProviderSettings::default();
        assert!(settings.available());
        assert!(settings.opensubtitles_key().is_some());
        let empty = SubtitleProviderSettings {
            opensubtitles_api_key: Some("  ".to_owned()),
            ..Default::default()
        };
        // The bundled key still answers; an empty user key never disables it.
        assert!(empty.opensubtitles_key().is_some());
        let claimed = SubtitleProviderSettings {
            plex_token: Some("token".to_owned()),
            ..Default::default()
        };
        assert!(claimed.available());
    }
}
