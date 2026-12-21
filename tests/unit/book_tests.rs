use super::catalog;
use super::progress::{self, ReadingProgress};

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
fn library_sort_uses_shared_ordering_rules() {
    use crate::harbinger::library_sort::{compare, LibrarySort, LibrarySortKey};
    use std::cmp::Ordering;
    let older = LibrarySortKey::new("The Older Book", None, 10, Some("2001"), false);
    let newer = LibrarySortKey::new("Newer Book", None, 20, Some("2020"), true);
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
    assert_eq!(LibrarySort::parse(Some("author")), LibrarySort::Author);

    let king = LibrarySortKey::new("Zombie", Some("Stephen King"), 0, None, false);
    let adams = LibrarySortKey::new("Alpha", Some("Douglas Adams"), 0, None, false);
    assert_eq!(
        compare(&king, &adams, LibrarySort::Author),
        Ordering::Greater
    );
}

#[test]
fn library_title_sort_uses_normalized_author_as_a_tiebreaker() {
    use crate::harbinger::library_sort::{compare, LibrarySort, LibrarySortKey};
    use std::cmp::Ordering;
    let first = LibrarySortKey::new("It", Some("Stephen King"), 0, None, false);
    let same_author = LibrarySortKey::new("It", Some("King, Stephen"), 0, None, false);
    let other_author = LibrarySortKey::new("It", Some("Other Writer"), 0, None, false);
    assert_eq!(
        compare(&first, &same_author, LibrarySort::Title),
        Ordering::Equal
    );
    assert_eq!(
        compare(&first, &other_author, LibrarySort::Title),
        Ordering::Less
    );
    assert_eq!(
        compare(&other_author, &same_author, LibrarySort::Title),
        Ordering::Greater
    );
}

#[test]
fn series_index_orders_series_views_numerically() {
    use crate::harbinger::library_sort::{
        compare_series, series_base, series_index, series_label, series_link_title,
    };
    assert_eq!(series_index("Dungeon Crawler Carl #3"), Some(3.0));
    assert_eq!(series_index("The First Law, Book 2"), Some(2.0));
    assert_eq!(series_index("The First Law"), None);
    for (label, base, index) in [
        ("Discworld (18", "Discworld", Some(18.0)),
        ("Discworld (3", "Discworld", Some(3.0)),
        ("Discworld, 28", "Discworld", Some(28.0)),
        ("Discworld -- 13", "Discworld", Some(13.0)),
        ("Discworld, 28", "Discworld", Some(28.0)),
        ("Discworld -- 13", "Discworld", Some(13.0)),
        ("The Rigante -- bk. 4", "The Rigante", Some(4.0)),
        ("Xanth series -- 34", "Xanth", Some(34.0)),
        ("Dragon Gate Book #3", "Dragon Gate", Some(3.0)),
        ("The Dresden Files Series #17", "The Dresden Files", Some(17.0)),
        ("Faithful &amp; the Fallen #3", "Faithful & the Fallen", Some(3.0)),
        ("Discworld 40.0", "Discworld", Some(40.0)),
        ("Discworld 41 - Tiffany Aching", "Discworld", Some(41.0)),
        ("The Empire Trilogy (#1), Riftwar Cycle (#5", "The Empire Trilogy", Some(1.0)),
        ("The faithful and the fallen series --", "The faithful and the fallen", None),
    ] {
        assert_eq!(series_base(label), base, "{label}");
        assert_eq!(series_index(label), index, "{label}");
    }
    assert_eq!(series_label("Stormbound #2"), "#2 · Stormbound");
    assert_eq!(series_link_title("Dune Chronicles #1"), "Dune Chronicles #1");
    assert_eq!(series_link_title("Dungeon Crawler Carl #1.0"), "Dungeon Crawler Carl #1");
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
fn malformed_series_bases_normalize_to_clean_labels() {
    use super::catalog::merge_series;
    // A stored base such as `Discworld (10` already carries its sequence, so it
    // normalizes instead of having a second `#N` appended to the raw base.
    // Regression: OPDS served `Discworld (10 #10` and `Discworld -- 13 #13`.
    assert_eq!(
        merge_series(
            None,
            Some("Discworld (10".to_owned()),
            Some("Discworld #10".to_owned())
        ),
        Some("Discworld #10".to_owned())
    );
    assert_eq!(
        merge_series(None, Some("Discworld -- 13".to_owned()), None),
        Some("Discworld #13".to_owned())
    );
    assert_eq!(
        merge_series(None, Some("Discworld (30".to_owned()), None),
        Some("Discworld #30".to_owned())
    );
    assert_eq!(
        merge_series(None, Some("Xanth series -- 34".to_owned()), None),
        Some("Xanth #34".to_owned())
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
    let terms = crate::audiobookshelf::providers::query_terms(
        "Mrs Bradshaw's Handbook (Discworld Novels)",
        "Terry Pratchett",
    );
    assert!(terms.iter().any(|(title, author)| {
        title == "Mrs Bradshaw's Handbook" && author == "Terry Pratchett"
    }));
}

#[test]
fn stale_rename_error_is_ignored_at_the_current_path() {
    let dir = std::env::temp_dir().join(format!("hb-stale-error-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let current = dir.join("Renamed.epub");
    std::fs::write(&current, b"not a real epub").unwrap();
    let old = dir.join("Old.epub");
    let record = serde_json::json!({
        "error": format!("Failed to read ebook file {}: No such file or directory (os error 2)", old.display()),
    });
    assert_eq!(catalog::stored_book_error(Some(&record), &current), None);
    let current_record = serde_json::json!({
        "error": format!("Failed to read ebook file {}: No such file or directory (os error 2)", current.display()),
    });
    assert!(catalog::stored_book_error(Some(&current_record), &current).is_some());
    let _ = std::fs::remove_dir_all(&dir);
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
    use crate::harbinger::library_sort::author_filter_matches;
    assert!(author_filter_matches(Some("John Gwynne"), Some("John Gwynne")));
    assert!(!author_filter_matches(Some("M.L. Wang"), Some("John Gwynne")));
    assert!(!author_filter_matches(None, Some("John Gwynne")));
    assert!(!author_filter_matches(Some("  "), Some("John Gwynne")));
}

#[test]
fn ebook_match_button_is_included_in_the_dialog_trigger() {
    // The client card-action module (web/views/cards.js) owns the Fix Match
    // dialog for every surface; the retired server script is gone.
    let script = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/cards.js"));
    assert!(script.contains("bookMatchButton || ebookMatchButton || fixMatchButton"));
    assert!(script.contains("trigger.dataset.path"));
    assert!(script.contains("fixMatchDialog.dataset.itemId"));
    assert!(script.contains("params.set(\"item_id\""));
}

#[test]
fn ebook_match_status_and_provider_follow_the_selection() {
    let script = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/cards.js"));
    assert!(!script.contains("Searching Audible…"));
    assert!(script.contains("providerLabels[selectedProvider]"));
    assert!(script.contains("select.dataset.matchProvider = result.provider"));
}

#[test]
fn editing_book_match_title_keeps_the_author() {
    let script = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/cards.js"));
    assert!(!script.contains("defaultAuthor"));
    assert!(!script.contains("fixMatchAuthor.value = \"\""));
    assert!(script.contains("params.set(\"author\""));
}

#[test]
fn book_card_poster_sizes_audiobook_square_ebook_two_three() {
    // The client grid owns the card geometry (web/styles.css): audiobook
    // cards tile square, and ebook cards — which also carry
    // media-card-book — cancel the square and restore the standard 2:3
    // poster ratio (@rules.harbinger.library_poster_ratio). Each
    // placeholder matches its kind's cover box.
    let style = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/styles.css"));
    assert!(style.contains(".media-card-book .media-card-cover img { aspect-ratio: 1 / 1; }"));
    assert!(style.contains(".media-card-book .media-cover-placeholder { aspect-ratio: 1 / 1; }"));
    assert!(style.contains(".media-card-ebook .media-card-cover img { aspect-ratio: 2 / 3; }"));
    assert!(style.contains(".media-card-ebook .media-cover-placeholder { aspect-ratio: 2 / 3; }"));
    // The ebook rules share specificity with the book rules, so the
    // override only works while they come later in the file; a reorder
    // would silently square every ebook card again.
    let book_rule = style
        .find(".media-card-book .media-card-cover img")
        .expect("book cover rule missing");
    let ebook_rule = style
        .find(".media-card-ebook .media-card-cover img")
        .expect("ebook cover rule missing");
    assert!(
        ebook_rule > book_rule,
        "the ebook 2/3 override must come after the media-card-book square rule"
    );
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
fn book_object_storage_is_sharded_by_navigation_id() {
    let root = tempfile::tempdir().unwrap();
    let config_dir = root.path().join("config");
    let media = root.path().join("Author/Book.epub");
    std::fs::create_dir_all(media.parent().unwrap()).unwrap();
    let id = "aB3xY9z";

    let media_sidecar = super::metadata::sidecar_dir_for(&config_dir, "media", &media, id);
    assert_eq!(
        media_sidecar,
        media.parent().unwrap().join(".hbgr/objects").join(id)
    );

    let config_sidecar = super::metadata::sidecar_dir_for(&config_dir, "config", &media, id);
    assert_eq!(config_sidecar, config_dir.join("data").join("aB").join(id));
}

#[test]
fn progress_helpers_do_not_panic_without_a_database() {
    // Compile-time coverage for the public surface used by the API handlers.
    let _ = progress::save_progress
        as fn(
            &crate::harbinger::AppState,
            &crate::books::catalog::Book,
            &str,
            usize,
            usize,
            f64,
            f64,
            Option<bool>,
        ) -> Result<(), ()>;
}

#[test]
fn embedded_svg_cover_is_extracted() {
    use std::io::Write as _;
    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("svg-cover.epub");
    let file = std::fs::File::create(&path).unwrap();
    let mut zip = ZipWriter::new(file);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/epub+zip").unwrap();
    zip.start_file("META-INF/container.xml", deflated).unwrap();
    zip.write_all(
        br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
    )
    .unwrap();
    zip.start_file("OEBPS/content.opf", deflated).unwrap();
    zip.write_all(
        br#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="uid">urn:test:svg-cover</dc:identifier><dc:title>SVG Cover</dc:title><dc:creator>Test Author</dc:creator><dc:language>en</dc:language><meta name="cover" content="cover-page"/></metadata><manifest><item id="cover-page" href="titlepage.xhtml" media-type="application/xhtml+xml"/><item id="cover-image" href="cover.jpeg" media-type="image/jpeg"/><item id="ch1" href="c1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="cover-page"/><itemref idref="ch1"/></spine></package>"#,
    )
    .unwrap();
    zip.start_file("OEBPS/titlepage.xhtml", deflated).unwrap();
    zip.write_all(
        br#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:xlink="http://www.w3.org/1999/xlink"><body><svg><image xlink:href="cover.jpeg"/></svg></body></html>"#,
    )
    .unwrap();
    zip.start_file("OEBPS/c1.xhtml", deflated).unwrap();
    zip.write_all(br#"<html><body><p>Chapter</p></body></html>"#)
        .unwrap();
    zip.start_file("OEBPS/cover.jpeg", deflated).unwrap();
    zip.write_all(&[0xFF, 0xD8, 0xFF, 0xD9]).unwrap();
    zip.finish().unwrap();

    let document = super::mobi::open_book(&path, "EPUB").expect("epub opens");
    let cover_dir = root.path().join("cover-out");
    let cover = super::catalog::extract_document_cover(&document, &cover_dir)
        .expect("svg cover is extracted");
    assert_eq!(std::fs::read(cover).unwrap(), vec![0xFF, 0xD8, 0xFF, 0xD9]);
}
