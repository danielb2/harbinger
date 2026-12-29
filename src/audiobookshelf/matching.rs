use super::{
    catalog::{Catalog, Item},
    providers::{self, MatchedBook},
    scanner,
};
use crate::harbinger::{is_audiobook_library, AppState, ConfigLibrary};
use std::{
    fs,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const REQUEST_SPACING: Duration = Duration::from_millis(250);
const RETRY_AFTER: Duration = Duration::from_secs(24 * 60 * 60);

pub(crate) async fn match_library(
    state: &AppState,
    library_index: usize,
    library: &ConfigLibrary,
    force: bool,
) -> usize {
    if !is_audiobook_library(&library.kind) {
        return 0;
    }
    super::catalog::invalidate_cache();
    let catalog = Catalog::load_async(state).await;
    let Some(catalog_library) = catalog
        .libraries
        .iter()
        .find(|candidate| candidate.source_index == library_index)
    else {
        return 0;
    };
    // Routine scans enrich only items without stored metadata. A manual or
    // forced scan also retries automatic fallback-provider matches so Audible
    // can replace them; explicit manual matches always remain untouched.
    let pending = catalog_library
        .items
        .iter()
        .filter(|item| {
            !item.metadata_present
                || (force
                    && !item.metadata.match_manual
                    && item
                        .metadata
                        .match_provider
                        .as_deref()
                        .is_some_and(|provider| provider != providers::Provider::Audible.key()))
        })
        .cloned()
        .collect::<Vec<_>>();
    if pending.is_empty() {
        return 0;
    }
    let Ok(client) = crate::http::client_builder()
        .timeout(REQUEST_TIMEOUT)
        .user_agent(format!("harbinger/{}", env!("CARGO_PKG_VERSION")))
        .build()
    else {
        tracing::warn!(library = %library.name, "Audible matching client could not be built");
        return 0;
    };
    let mut matched = 0;
    let total = pending.len() as u64;
    let scan_key = format!("library-{library_index}");
    state
        .metrics
        .begin_scan(&scan_key, &library.name, "Matching audiobooks", total);
    for (index, item) in pending.iter().enumerate() {
        state
            .metrics
            .update_scan(&scan_key, "Matching audiobooks", index as u64, total);
        let sidecar = super::catalog::item_sidecar_dir(state, library_index, item);
        if !force && recently_attempted(&sidecar) {
            continue;
        }
        if let Some(book) = find_match(&client, item).await {
            // Automatic matches fill in missing artwork without replacing a
            // folder cover or a cover already stored in the item sidecar.
            // Manual matches and wholesale re-matches keep their explicit
            // overwrite behavior in `persist_match`.
            let overwrite_cover =
                item.cover_path.is_none() && scanner::stored_cover(&sidecar).is_none();
            if persist_match(
                &client,
                state,
                library_index,
                item,
                &book,
                overwrite_cover,
                false,
            )
            .await
            {
                matched += 1;
                tracing::info!(tag = "match",
                    library = %library.name,
                    title = %item.title,
                    matched_title = %book.title,
                    asin = ?book.asin,
                    duration_minutes = ?book.duration_minutes,
                    "Audiobook metadata matched"
                );
            }
        }
        record_attempt(&sidecar);
        tokio::time::sleep(REQUEST_SPACING).await;
    }
    if matched > 0 {
        super::catalog::invalidate_cache();
    }
    state
        .metrics
        .update_scan(&scan_key, "Matching audiobooks", total, total);
    state.metrics.finish_scan(&scan_key);
    matched
}

async fn find_match(client: &reqwest::Client, item: &Item) -> Option<MatchedBook> {
    find_match_with(client, item, None).await
}

async fn find_match_with(
    client: &reqwest::Client,
    item: &Item,
    provider: Option<providers::Provider>,
) -> Option<MatchedBook> {
    let title = item
        .metadata
        .title
        .as_deref()
        .unwrap_or(item.title.as_str());
    let author = item.metadata.authors.join(", ");
    let asin = (!item.metadata.asin.trim().is_empty()).then_some(item.metadata.asin.as_str());
    let duration_minutes = (item.duration > 0.0).then_some(item.duration / 60.0);
    match provider {
        Some(provider) => {
            providers::match_with_provider(client, provider, title, &author, asin, duration_minutes)
                .await
        }
        None => providers::automatic_match(client, title, &author, asin, duration_minutes).await,
    }
}

/// Re-match a whole audiobook library against one chosen provider, so items
/// previously matched elsewhere (for example by iTunes) can be switched
/// wholesale to Audible or any other provider. Manually matched items keep
/// their explicit choice, and items already matched with the chosen provider
/// are left alone. Runs as its own progress phase ("Re-matching with
/// Audible") and refreshes covers from the new provider's record.
pub(crate) async fn rematch_library(
    state: &AppState,
    library_index: usize,
    library: &ConfigLibrary,
    provider: providers::Provider,
) -> usize {
    if !is_audiobook_library(&library.kind) {
        return 0;
    }
    super::catalog::invalidate_cache();
    let catalog = Catalog::load_async(state).await;
    let Some(catalog_library) = catalog
        .libraries
        .iter()
        .find(|candidate| candidate.source_index == library_index)
    else {
        return 0;
    };
    let wanted = provider.key();
    let pending = catalog_library
        .items
        .iter()
        .filter(|item| {
            !item.metadata.match_manual
                && item.metadata.match_provider.as_deref() != Some(wanted)
        })
        .cloned()
        .collect::<Vec<_>>();
    if pending.is_empty() {
        return 0;
    }
    let Ok(client) = crate::http::client_builder()
        .timeout(REQUEST_TIMEOUT)
        .user_agent(format!("harbinger/{}", env!("CARGO_PKG_VERSION")))
        .build()
    else {
        tracing::warn!(library = %library.name, "Audiobook re-match client could not be built");
        return 0;
    };
    let mut matched = 0;
    let total = pending.len() as u64;
    let scan_key = format!("library-{library_index}");
    let phase = format!("Re-matching with {}", provider.display_name());
    state
        .metrics
        .begin_scan(&scan_key, &library.name, &phase, total);
    for (index, item) in pending.iter().enumerate() {
        state
            .metrics
            .update_scan(&scan_key, &phase, index as u64, total);
        let sidecar = super::catalog::item_sidecar_dir(state, library_index, item);
        if let Some(book) = find_match_with(&client, item, Some(provider)).await {
            if persist_match(&client, state, library_index, item, &book, true, false).await {
                matched += 1;
                tracing::info!(tag = "match",
                    library = %library.name,
                    title = %item.title,
                    provider = provider.key(),
                    matched_title = %book.title,
                    "Audiobook re-matched"
                );
            }
        }
        record_attempt(&sidecar);
        tokio::time::sleep(REQUEST_SPACING).await;
    }
    if matched > 0 {
        super::catalog::invalidate_cache();
    }
    state
        .metrics
        .update_scan(&scan_key, &phase, total, total);
    state.metrics.finish_scan(&scan_key);
    matched
}

pub(crate) async fn persist_match(
    client: &reqwest::Client,
    state: &AppState,
    library_index: usize,
    item: &Item,
    book: &MatchedBook,
    overwrite_cover: bool,
    manual: bool,
) -> bool {
    let sidecar = super::catalog::item_sidecar_dir(state, library_index, item);
    if fs::create_dir_all(&sidecar).is_err() {
        tracing::warn!(path = %sidecar.display(), "Audiobook metadata folder could not be created");
        return false;
    }
    let existing_cover = fs::read_to_string(sidecar.join("metadata.json"))
        .ok()
        .and_then(|metadata| serde_json::from_str::<serde_json::Value>(&metadata).ok())
        .and_then(|metadata| metadata.get("cover").cloned());
    let mut matched_metadata = book.metadata_json();
    if let Some(object) = matched_metadata.as_object_mut() {
        object.insert("matchManual".to_owned(), serde_json::json!(manual));
        object.insert("coverKept".to_owned(), serde_json::json!(!overwrite_cover));
        if let Some(cover) = existing_cover {
            object.insert("cover".to_owned(), cover);
        }
    }
    let metadata = match serde_json::to_vec_pretty(&matched_metadata) {
        Ok(metadata) => metadata,
        Err(error) => {
            tracing::warn!(title = %item.title, error = %error, "Audiobook metadata could not be serialized");
            return false;
        }
    };
    if let Err(error) = fs::write(sidecar.join("metadata.json"), metadata) {
        tracing::warn!(path = %sidecar.display(), error = %error, "Audiobook metadata could not be saved");
        return false;
    }
    if overwrite_cover {
        if let Some(url) = book.cover_url.as_deref() {
            if let Some(bytes) = download_image(client, url).await {
                if let Some(extension) = scanner::image_extension(&bytes) {
                    super::catalog::write_cover_file(&sidecar, &bytes, extension);
                }
            }
        }
    }
    if let Some(cover) = scanner::stored_cover(&sidecar) {
        super::catalog::store_cover_reference(&sidecar, &cover);
    }
    true
}

fn recently_attempted(sidecar: &std::path::Path) -> bool {
    fs::metadata(sidecar.join("match.json"))
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|modified| modified.elapsed().ok())
        .is_some_and(|elapsed| elapsed < RETRY_AFTER)
}

fn record_attempt(sidecar: &std::path::Path) {
    if fs::create_dir_all(sidecar).is_err() {
        return;
    }
    let attempted_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default();
    let _ = fs::write(
        sidecar.join("match.json"),
        serde_json::json!({ "attemptedAt": attempted_at }).to_string(),
    );
}

pub(crate) async fn download_image(client: &reqwest::Client, url: &str) -> Option<Vec<u8>> {
    let response = client.get(url).send().await.ok()?;
    if !response.status().is_success() {
        tracing::debug!(
            url,
            status = response.status().as_u16(),
            "Audiobook cover download failed"
        );
        return None;
    }
    let bytes = response.bytes().await.ok()?.to_vec();
    if bytes.is_empty() {
        tracing::debug!(url, "Audiobook cover download returned no data");
        return None;
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_match_attempts_are_throttled_for_a_day() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let sidecar = std::env::temp_dir().join(format!(
            "mplex-matching-throttle-{}-{nonce}",
            std::process::id()
        ));
        fs::create_dir_all(&sidecar).unwrap();
        assert!(!recently_attempted(&sidecar));
        record_attempt(&sidecar);
        assert!(recently_attempted(&sidecar));
        fs::remove_dir_all(sidecar).unwrap();
    }
}
