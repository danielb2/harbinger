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
    let Some(client) = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent(format!("harbinger/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .ok()
    else {
        return 0;
    };
    let mut matched_count = 0usize;
    let books = catalog.for_library(library_index).collect::<Vec<_>>();
    let total = books.len() as u64;
    let scan_key = format!("library-{library_index}");
    state
        .metrics
        .begin_scan(&scan_key, &library.name, "Matching books", total);
    for (index, book) in books.iter().enumerate() {
        state
            .metrics
            .update_scan(&scan_key, "Matching books", index as u64, total);
        if book.error.is_some() {
            continue;
        }
        let dir = metadata::sidecar_dir(state, book);
        let stored = metadata::read(&dir);
        let already_matched = stored.as_ref().is_some_and(|metadata| {
            metadata
                .get("title")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|title| !title.trim().is_empty())
                || metadata.get("matchProvider").is_some()
        });
        if already_matched {
            continue;
        }
        if !manual && metadata::recently_attempted(&dir) {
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
    let mut candidate = results.into_iter().find(|candidate| {
        crate::books::api::related_title(title, &candidate.title)
            && crate::books::api::related_author(
                author.is_empty().then_some("").as_deref(),
                candidate.authors.first().map(String::as_str),
            )
    })?;
    if candidate.provider == Provider::OpenLibrary.key()
        && candidate.series.iter().all(|series| {
            crate::audiobookshelf::scanner::split_series_label(series)
                .1
                .is_none()
        })
    {
        if let Some(enriched) =
            providers::lookup(Provider::OpenLibrary, client, &candidate.provider_id).await
        {
            if !enriched.series.is_empty() {
                candidate.series = enriched.series;
            }
        }
    }
    Some(candidate)
}
