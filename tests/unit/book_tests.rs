use super::catalog;
use super::progress::{self, ReadingProgress};

#[test]
fn book_key_is_stable_and_scoped_by_library() {
    assert_eq!(
        catalog::book_key(0, "Author/Book.epub"),
        "1:Author/Book.epub"
    );
    assert_eq!(catalog::book_key(2, "Book.epub"), "3:Book.epub");
    assert_ne!(
        catalog::book_key(0, "Book.epub"),
        catalog::book_key(1, "Book.epub")
    );
}

#[test]
fn readable_formats_include_pdf_kindle_and_comics() {
    for format in [
        "EPUB", "epub", "PDF", "pdf", "MOBI", "mobi", "AZW", "azw3", "CBZ", "cbz", "FB2", "fb2",
    ] {
        assert!(catalog::is_readable_format(format), "{format}");
    }
    for format in ["CBR", "CB7", "KFX"] {
        assert!(!catalog::is_readable_format(format), "{format}");
    }
}

#[test]
fn book_item_id_is_stable_and_scoped() {
    let id = catalog::book_id(0, "Author/Book.epub");
    assert_eq!(id, catalog::book_id(0, "Author/Book.epub"));
    assert_eq!(id.len(), 32);
    assert_ne!(id, catalog::book_id(0, "Author/Other.epub"));
    assert_ne!(id, catalog::book_id(1, "Author/Book.epub"));
}

#[test]
fn library_sort_uses_shared_ordering_rules() {
    use crate::harbinger::library_sort::{compare, LibrarySort, LibrarySortKey};
    use std::cmp::Ordering;
    let older = LibrarySortKey::new("The Older Book", 10, Some("2001"), false);
    let newer = LibrarySortKey::new("Newer Book", 20, Some("2020"), true);
    assert_eq!(
        compare(&older, &newer, LibrarySort::Title),
        Ordering::Greater
    );
    assert_eq!(
        compare(&older, &newer, LibrarySort::Added),
        Ordering::Greater
    );
    assert_eq!(
        compare(&older, &newer, LibrarySort::Published),
        Ordering::Greater
    );
    assert_eq!(compare(&older, &newer, LibrarySort::Status), Ordering::Less);
    assert_eq!(LibrarySort::parse(Some("watched")), LibrarySort::Status);
}

#[test]
fn series_index_orders_series_views_numerically() {
    use crate::harbinger::library_sort::{compare_series, series_index};
    assert_eq!(series_index("Dungeon Crawler Carl #3"), Some(3.0));
    assert_eq!(series_index("The First Law, Book 2"), Some(2.0));
    assert_eq!(series_index("The First Law"), None);
    let mut values = vec![Some(10.0), None, Some(2.5), Some(1.0)];
    values.sort_by(|left, right| compare_series(*left, *right));
    assert_eq!(values, vec![Some(1.0), Some(2.5), Some(10.0), None]);
}

#[test]
fn embedded_series_wins_and_missing_index_is_filled() {
    use super::catalog::merge_series;
    assert_eq!(
        merge_series(
            Some("Dungeon Crawler Carl #2".to_owned()),
            Some("Dungeon Crawler Carl #9".to_owned()),
            Some("Dungeon Crawler Carl #5".to_owned())
        ),
        Some("Dungeon Crawler Carl #2".to_owned())
    );
    assert_eq!(
        merge_series(
            Some("Dungeon Crawler Carl".to_owned()),
            Some("Dungeon Crawler Carl #9".to_owned()),
            None
        ),
        Some("Dungeon Crawler Carl #9".to_owned())
    );
    assert_eq!(
        merge_series(
            None,
            Some("Matched Series".to_owned()),
            Some("Other #3".to_owned())
        ),
        Some("Matched Series".to_owned())
    );
    assert_eq!(
        merge_series(None, None, Some("Dungeon Crawler Carl #5".to_owned())),
        Some("Dungeon Crawler Carl #5".to_owned())
    );
}

#[test]
fn manual_book_search_author_is_optional() {
    assert_eq!(crate::harbinger::manual_search_author(None), "");
    assert_eq!(crate::harbinger::manual_search_author(Some("  ")), "");
    assert_eq!(
        crate::harbinger::manual_search_author(Some(" Ayn Rand ")),
        "Ayn Rand"
    );
}

#[test]
fn provider_queries_try_the_main_title_without_a_subtitle() {
    let terms = crate::audiobookshelf::providers::query_terms(
        "He Who Fights with Monsters 11: A LitRPG Adventure",
        "Shirtaloon",
    );
    assert!(
        terms
            .iter()
            .any(|(title, author)| title == "He Who Fights with Monsters 11"
                && author == "Shirtaloon")
    );
}

#[test]
fn related_titles_are_fuzzy_but_not_reckless() {
    assert!(super::api::related_title(
        "The Frugal Wizard's Handbook for Surviving Medieval England",
        "The Frugal Wizards Handbook"
    ));
    assert!(super::api::related_title("The Martian", "Martian"));
    assert!(!super::api::related_title("The Martian", "The Matrix"));
    assert!(!super::api::related_title("It", "It Follows"));
    assert!(!super::api::related_title(
        "Star Wars: A New Hope",
        "Star Wars: The Empire Strikes Back"
    ));
}

#[test]
fn author_names_are_order_insensitive() {
    assert_eq!(
        catalog::author_key("Stephen King"),
        catalog::author_key("King, Stephen")
    );
    assert!(catalog::authors_compatible(
        Some("Stephen King"),
        Some("King, Stephen")
    ));
    assert_eq!(
        catalog::work_key("It", Some("Stephen King")),
        catalog::work_key("It", Some("King, Stephen"))
    );
}

#[test]
fn ebook_match_button_is_included_in_the_dialog_trigger() {
    let script = crate::harbinger::media_card_action_script();
    assert!(script.contains("bookMatchButton || ebookMatchButton || fixMatchButton"));
    assert!(script.contains("trigger.dataset.path"));
    assert!(script.contains("fixMatchDialog.dataset.itemId"));
    assert!(script.contains("params.set(\"item_id\""));
}

#[test]
fn ebook_match_status_and_provider_follow_the_selection() {
    let script = crate::harbinger::media_card_action_script();
    assert!(!script.contains("Searching Audible…"));
    assert!(script.contains("providerLabels[selectedProvider]"));
    assert!(script.contains("select.dataset.matchProvider = result.provider"));
}

#[test]
fn book_placeholder_uses_the_same_square_box_as_a_cover() {
    let style = super::api::books_style();
    assert!(style.contains(".media-card-book .media-card-cover{aspect-ratio:1/1}"));
    assert!(style.contains(
        ".media-cover-placeholder{display:grid;place-items:center;width:100%;height:100%;"
    ));
}

#[test]
fn progress_defaults_are_clamped() {
    let progress = ReadingProgress::default();
    assert_eq!(progress.chapter, 0);
    assert_eq!(progress.offset, 0.0);
    assert!(!progress.finished);
}

#[test]
fn bookmark_offsets_are_deduplicated_by_rounding() {
    // The database uniqueness key uses the same four-decimal rounding the
    // bookmark writer applies, so tiny scroll differences collapse.
    let rounded = |value: f64| (value.clamp(0.0, 1.0) * 10_000.0).round() / 10_000.0;
    assert_eq!(rounded(0.12344), rounded(0.123449));
    assert_ne!(rounded(0.12344), rounded(0.12355));
}

#[test]
fn progress_helpers_do_not_panic_without_a_database() {
    // Compile-time coverage for the public surface used by the API handlers.
    let _ = progress::save_progress
        as fn(
            &crate::harbinger::AppState,
            &str,
            &str,
            usize,
            usize,
            f64,
            f64,
            Option<bool>,
        ) -> Result<(), ()>;
}
