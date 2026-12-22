use super::catalog::{Book, Catalog};
use super::metadata;
use crate::audiobookshelf::providers::{self, MatchedBook, Provider};
use crate::harbinger::AppState;

pub(crate) async fn match_library(
    state: &AppState,
    library_index: usize,
    library: &crate::harbinger::ConfigLibrary,
    manual: bool,
) -> usize {
    let catalog = Catalog::load_async(state).await;
    let Some(client) = crate::http::client_builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent(format!("harbinger/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .ok()
    else {
        return 0;
    };
    let mut matched_count = 0usize;
    let books = catalog.for_library(library_index).collect::<Vec<_>>();
    // Pre-filter from the catalog (it already carries the sidecar's stored
    // provider): books already matched with a provider and recently attempted
    // failures need no work. Extracted records are still eligible; the fresh
    // sidecar read below suppresses books whose record already carries a
    // match. The "Matching books" phase is started — and the progress
    // bar sized — only for the books that will actually be matched, so a
    // fully matched library finishes this phase instantly instead of looking
    // like it is re-scanning (and re-matching) every book.
    let pending: Vec<&Book> = books
        .iter()
        .copied()
        .filter(|book| book.error.is_none())
        .filter(|book| book.provider.is_none())
        .filter(|book| {
            manual || !metadata::recently_attempted(&metadata::sidecar_dir(state, book))
        })
        .collect();
    let total = pending.len() as u64;
    if total == 0 {
        return 0;
    }
    let scan_key = format!("library-{library_index}");
    state
        .metrics
        .begin_scan(&scan_key, &library.name, "Matching books", total);
    for (index, book) in pending.iter().enumerate() {
        state
            .metrics
            .update_scan(&scan_key, "Matching books", index as u64, total);
        let dir = metadata::sidecar_dir(state, book);
        // A fresh sidecar read guards against a concurrent manual match that
        // landed after this scan's catalog snapshot.
        let stored = metadata::read(&dir);
        // Only a stored *match* suppresses automatic matching; an extracted
        // record is still eligible, and automatic matching never overwrites
        // stored or user-chosen metadata
        // (@rules.bookorbit.automatic_book_matching).
        if stored.as_ref().is_some_and(|metadata| {
            metadata
                .get("matchManual")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false)
                || metadata
                    .get("matchProvider")
                    .and_then(serde_json::Value::as_str)
                    .is_some()
                || metadata.get("source").and_then(serde_json::Value::as_str) == Some("matched")
        }) {
            continue;
        }
        let matched = match_book(&client, book).await;
        match matched {
            Some(matched) => {
                if metadata::persist_match(
                    state,
                    book,
                    &matched,
                    &client,
                    book.cover_path.is_none(),
                    false,
                    true,
                )
                .await
                {
                    matched_count += 1;
                    metadata::record_attempt(&dir);
                    tracing::info!(tag = "match",
                        library = %library.name,
                        title = %book.title,
                        provider = %matched.provider,
                        "Book metadata automatically matched"
                    );
                }
            }
            None => metadata::record_attempt(&dir),
        }
    }
    state
        .metrics
        .update_scan(&scan_key, "Matching books", total, total);
    state.metrics.finish_scan(&scan_key);
    matched_count
}

async fn match_book(client: &reqwest::Client, book: &Book) -> Option<MatchedBook> {
    let title = book.title.as_str();
    let author = book.author.as_deref().unwrap_or_default();
    let mut results = providers::search(Provider::GoogleBooks, client, title, author).await;
    if results.is_empty() {
        results = providers::search(Provider::OpenLibrary, client, title, author).await;
    }
    accept_book_candidate(client, book, results).await
}

/// Re-match a whole book library against one chosen provider, so items
/// previously matched elsewhere can be switched wholesale. Manually matched
/// books keep their explicit choice, and books already matched with the
/// chosen provider are left alone. Runs as its own progress phase
/// ("Re-matching with Audible") and refreshes covers from the new record.
pub(crate) async fn rematch_library(
    state: &AppState,
    library_index: usize,
    library: &crate::harbinger::ConfigLibrary,
    provider: Provider,
) -> usize {
    let catalog = Catalog::load_async(state).await;
    let Some(client) = crate::http::client_builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent(format!("harbinger/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .ok()
    else {
        return 0;
    };
    let wanted = provider.key();
    // Re-match is an explicit user action driven by the catalog's title and
    // author: format-parse errors (an unreadable container, say) must not
    // silence it, so unlike the automatic pass there is no error filter.
    let pending: Vec<&Book> = catalog
        .for_library(library_index)
        .filter(|book| !book.manual_match)
        .filter(|book| book.provider.as_deref() != Some(wanted))
        .collect();
    let total = pending.len() as u64;
    if total == 0 {
        return 0;
    }
    let mut matched_count = 0usize;
    let scan_key = format!("library-{library_index}");
    let phase = format!("Re-matching with {}", provider.display_name());
    state
        .metrics
        .begin_scan(&scan_key, &library.name, &phase, total);
    for (index, book) in pending.iter().enumerate() {
        state
            .metrics
            .update_scan(&scan_key, &phase, index as u64, total);
        let dir = metadata::sidecar_dir(state, book);
        let matched = match_book_with(&client, book, provider).await;
        match matched {
            Some(matched) => {
                if metadata::persist_match(state, book, &matched, &client, true, false, false)
                    .await
                {
                    matched_count += 1;
                    metadata::record_attempt(&dir);
                    tracing::info!(tag = "match",
                        library = %library.name,
                        title = %book.title,
                        provider = %matched.provider,
                        "Book metadata re-matched"
                    );
                }
            }
            None => metadata::record_attempt(&dir),
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
    state
        .metrics
        .update_scan(&scan_key, &phase, total, total);
    state.metrics.finish_scan(&scan_key);
    matched_count
}

async fn match_book_with(
    client: &reqwest::Client,
    book: &Book,
    provider: Provider,
) -> Option<MatchedBook> {
    let results = providers::search(
        provider,
        client,
        book.title.as_str(),
        book.author.as_deref().unwrap_or_default(),
    )
    .await;
    accept_book_candidate(client, book, results).await
}

async fn accept_book_candidate(
    client: &reqwest::Client,
    book: &Book,
    results: Vec<MatchedBook>,
) -> Option<MatchedBook> {
    let title = book.title.as_str();
    let author = book.author.as_deref().unwrap_or_default();
    let mut candidate = results.into_iter().find(|candidate| {
        crate::books::api::related_title(title, &candidate.title)
            && crate::books::api::related_author(
                author.is_empty().then_some("").as_deref(),
                candidate.authors.first().map(String::as_str),
            )
    })?;
    let open_library_enrichment = candidate.provider == Provider::OpenLibrary.key()
        && (candidate.genres.is_empty()
            || candidate.series.iter().all(|series| {
                crate::audiobookshelf::scanner::split_series_label(series)
                    .1
                    .is_none()
            }));
    if open_library_enrichment {
        if let Some(enriched) =
            providers::lookup(Provider::OpenLibrary, client, &candidate.provider_id).await
        {
            if !enriched.series.is_empty()
                && candidate.series.iter().all(|series| {
                    crate::audiobookshelf::scanner::split_series_label(series)
                        .1
                        .is_none()
                })
            {
                candidate.series = enriched.series;
            }
            if candidate.genres.is_empty() && !enriched.genres.is_empty() {
                candidate.genres = enriched.genres;
            }
        }
    }
    Some(candidate)
}
