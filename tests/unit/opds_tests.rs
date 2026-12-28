//! OPDS surface tests: the Basic-auth gate, the root navigation document,
//! the books and audiobooks feeds, search, and the cover/acquisition routes.
//! These run against the real OPDS router the way a reader app uses it.

use crate::{
    harbinger::{AppState, Config, ConfigLibrary, PlexTls, metrics, open_database},
    opds::{auth, router, web},
};
use argon2::{
    Argon2,
    password_hash::{PasswordHasher, SaltString, rand_core::OsRng},
};
use axum::{
    body::Body,
    http::{HeaderValue, Request, StatusCode, header},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use http_body_util::BodyExt as _;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Mutex, RwLock},
};
use tower::ServiceExt as _;

const TEST_PASSWORD: &str = "opds-test-password";

/// The catalog caches hold a single entry per process (one production
/// config), so parallel fixtures would overwrite each other's slot. Every
/// test that seeds a catalog takes this lock for its whole body.
static CATALOG_GATE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

struct Fixture {
    state: AppState,
    root: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn fixture() -> Fixture {
    let root = std::env::temp_dir().join(format!("harbinger-opds-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(root.join("config")).unwrap();
    let config_path = root.join("config/config.toml");
    let (db, machine_identifier) = open_database(&config_path).unwrap();
    let config = Config {
        bind: "127.0.0.1:0".to_owned(),
        libraries: vec![
            ConfigLibrary {
                name: "Books".to_owned(),
                kind: "books".to_owned(),
                enabled: true,
                folders: vec![root.join("media/books")],
                show_recently_added: true,
                show_continue_watching: true,
                scan_enabled: true,
                scan_interval_value: 5,
                scan_interval_unit: "minutes".to_owned(),
                plex_agent: None,
                plex_scanner: None,
                plex_language: None,
                metadata_agent_provider_group_id: None,
                plex_preferences: None,
            },
            ConfigLibrary {
                name: "Audiobooks".to_owned(),
                kind: "audiobooks".to_owned(),
                enabled: true,
                folders: vec![root.join("media/audiobooks")],
                show_recently_added: true,
                show_continue_watching: true,
                scan_enabled: true,
                scan_interval_value: 5,
                scan_interval_unit: "minutes".to_owned(),
                plex_agent: None,
                plex_scanner: None,
                plex_language: None,
                metadata_agent_provider_group_id: None,
                plex_preferences: None,
            },
            ConfigLibrary {
                name: "Movies".to_owned(),
                kind: "movie".to_owned(),
                enabled: true,
                folders: vec![root.join("media/movies")],
                show_recently_added: true,
                show_continue_watching: true,
                scan_enabled: true,
                scan_interval_value: 5,
                scan_interval_unit: "minutes".to_owned(),
                plex_agent: None,
                plex_scanner: None,
                plex_language: None,
                metadata_agent_provider_group_id: None,
                plex_preferences: None,
            },
        ],
        metadata_storage: "config".to_owned(),
        tmdb_bearer_token: None,
        audio_language_primary: "en".to_owned(),
        audio_language_secondary: None,
        subtitle_language_primary: "en".to_owned(),
        subtitle_language_secondary: "vi".to_owned(),
        bilingual_subtitles_enabled: true,
        subtitle_provider_api_key: None,
        subtitle_automatic_download: false,
        subtitle_minimum_score: 60,
        skip_intro_mode: crate::harbinger::SkipMode::Manual,
        skip_credits_mode: crate::harbinger::SkipMode::Manual,
        marker_detection_enabled: true,
        mcp_enabled: true,
        mcp_allowed_hosts: Vec::new(),
        opds_enabled: true,
        plex_enabled: true,
        audiobookshelf_enabled: true,
        immich_enabled: true,
        web_port: 4826,
        audiobookshelf_port: 13378,
        immich_port: 2283,
        plex_account_preferences: BTreeMap::new(),
    };
    let state = AppState {
        config: Arc::new(Mutex::new(config)),
        config_path: Arc::new(config_path),
        db: Arc::new(Mutex::new(db)),
        server_name: Arc::new(RwLock::new("harbinger".to_owned())),
        machine_identifier: Arc::from(machine_identifier),
        root: Arc::new(root.join("media")),
        media: Arc::new(RwLock::new(Arc::new(Vec::new()))),
        inventory_scan_lock: Arc::new(tokio::sync::Mutex::new(())),
        scan_locks: Arc::new(Default::default()),
        plex_notifications: {
            let (sender, _) = tokio::sync::broadcast::channel(64);
            sender
        },
        media_info: Arc::new(Mutex::new(HashMap::new())),
        media_info_pending: Arc::new(Mutex::new(HashSet::new())),
        media_info_inspection_lock: Arc::new(tokio::sync::Mutex::new(())),
        plex_stream_selections: Arc::new(Mutex::new(HashMap::new())),
        plex_play_queues: Arc::new(Mutex::new(HashMap::new())),
        next_plex_play_queue_id: Arc::new(std::sync::atomic::AtomicU64::new(1)),
        plex_playback_states: Arc::new(Mutex::new(HashMap::new())),
        plex_remux_sessions: Arc::new(Mutex::new(HashMap::new())),
        plex_scrobbled_sessions: Arc::new(Mutex::new(HashSet::new())),
        plex_webhook_delivery_lock: Arc::new(tokio::sync::Mutex::new(())),
        metrics: metrics::Metrics::new(),
        updates: crate::harbinger::update::UpdateManager::new(),
        web_port: Arc::new(std::sync::atomic::AtomicU16::new(
            crate::harbinger::WEB_UI_PORT,
        )),
        plex_tls: PlexTls::load(root.join("config/certs")).unwrap(),
    };
    // One web account, the way Settings → Users creates it: OPDS Basic auth
    // verifies against these rows.
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(TEST_PASSWORD.as_bytes(), &salt)
        .unwrap()
        .to_string();
    state
        .db
        .lock()
        .unwrap()
        .execute(
            "INSERT INTO users (id, name, username, password_hash, user_type, is_active)
             VALUES ('admin', 'Administrator', 'admin', ?1, 'admin', 1)",
            [hash],
        )
        .unwrap();
    Fixture { state, root }
}

/// A dummy ebook and a dummy audiobook track, laid out like real folders.
/// Returns the ebook MID and the audiobook MID (the canonical client-visible
/// ids the acquisition links carry).
async fn seed_library_files(fixture: &Fixture) -> (String, String) {
    let book_dir = fixture.root.join("media/books/Some Author");
    std::fs::create_dir_all(&book_dir).unwrap();
    std::fs::write(book_dir.join("Dune.epub"), b"not a real epub").unwrap();
    let album_dir = fixture.root.join("media/audiobooks/Some Author/Dune");
    std::fs::create_dir_all(&album_dir).unwrap();
    std::fs::write(album_dir.join("Track 01.mp3"), b"not a real track").unwrap();
    // Warm both catalogs so the feeds answer from the cache like a running
    // server's prewarmed catalogs.
    let book_catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let book = book_catalog
        .books
        .iter()
        .find(|book| book.title.contains("Dune"))
        .expect("book catalog lists the seeded epub");
    let book_mid = book.id.clone();
    let audiobook_catalog = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);
    let item = audiobook_catalog
        .libraries
        .iter()
        .flat_map(|library| &library.items)
        .find(|item| item.title.contains("Dune"))
        .expect("audiobook catalog lists the seeded album");
    let audiobook_mid = crate::media_store::short_id(&item.id);
    (book_mid, audiobook_mid)
}

fn basic_header(username: &str, password: &str) -> HeaderValue {
    HeaderValue::from_str(&format!(
        "Basic {}",
        STANDARD.encode(format!("{username}:{password}"))
    ))
    .unwrap()
}

fn get(uri: &str, authorization: Option<HeaderValue>) -> Request<Body> {
    let mut builder = Request::builder().uri(uri);
    if let Some(authorization) = authorization {
        builder = builder.header(header::AUTHORIZATION, authorization);
    }
    builder.body(Body::empty()).unwrap()
}

async fn body_text(response: axum::response::Response) -> String {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    String::from_utf8_lossy(&bytes).into_owned()
}

fn authed() -> HeaderValue {
    basic_header("admin", TEST_PASSWORD)
}

#[tokio::test]
async fn unauthenticated_opds_is_challenged_with_basic_auth() {
    let fixture = fixture();
    let response = router(fixture.state.clone())
        .oneshot(get("/opds", None))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        response.headers().get(header::WWW_AUTHENTICATE).unwrap(),
        "Basic realm=\"harbinger\""
    );
}

#[tokio::test]
async fn wrong_credentials_are_rejected() {
    let fixture = fixture();
    let response = router(fixture.state.clone())
        .oneshot(get("/opds", Some(basic_header("admin", "wrong"))))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn disabled_catalog_answers_404_even_with_valid_credentials() {
    let fixture = fixture();
    {
        let mut config = fixture.state.config.lock().unwrap();
        config.opds_enabled = false;
    }
    let response = router(fixture.state.clone())
        .oneshot(get("/opds", Some(authed())))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn root_document_lists_only_enabled_books_and_audiobook_libraries() {
    let fixture = fixture();
    let response = router(fixture.state.clone())
        .oneshot(get("/opds", Some(authed())))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers().get(header::CONTENT_TYPE).unwrap(),
        "application/atom+xml;profile=opds-catalog;kind=navigation;charset=utf-8"
    );
    let body = body_text(response).await;
    assert!(body.contains("<title>harbinger</title>"));
    assert!(body.contains("Books"));
    assert!(body.contains("Audiobooks"));
    assert!(body.contains("href=\"/opds/library/0\""));
    assert!(body.contains("href=\"/opds/library/1\""));
    // The movies library is not OPDS-servable.
    assert!(!body.contains("Movies"));
    assert!(!body.contains("/opds/library/2"));
    // Readers get a search template.
    assert!(body.contains("href=\"/opds/search?q={searchTerms}\""));
    // The charset parameter belongs on the response header only: the link
    // `type` attributes keep the exact OPDS 1.2 media types (§7.1.3), which
    // readers match as strings.
    assert!(body.contains(r#"type="application/atom+xml;profile=opds-catalog;kind=acquisition""#));
    assert!(!body.contains("charset=utf-8"));
}

#[tokio::test]
async fn book_feed_lists_works_with_epub_acquisition_links() {
    let _gate = CATALOG_GATE.lock().await;
    let fixture = fixture();
    let (book_mid, _) = seed_library_files(&fixture).await;
    let response = router(fixture.state.clone())
        .oneshot(get("/opds/library/0/all", Some(authed())))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_text(response).await;
    assert!(body.contains("Dune"));
    assert!(body.contains(&format!("href=\"/opds/acquire/{book_mid}\"")));
    assert!(body.contains("application/epub+zip"));
}

#[tokio::test]
async fn audiobook_feed_lists_tracks_as_acquisition_links() {
    let _gate = CATALOG_GATE.lock().await;
    // The audiobook catalog cache is one process-wide slot: a parallel web
    // test's fixture can replace its entry mid-test, and the feed answers an
    // empty page for a cold key. Serialize on the shared audiobook lock.
    let _audiobook_gate =
        crate::harbinger::plex_endpoint_tests::AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let (_, audiobook_mid) = seed_library_files(&fixture).await;
    let response = router(fixture.state.clone())
        .oneshot(get("/opds/library/1/all", Some(authed())))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_text(response).await;
    assert!(body.contains("Dune"));
    assert!(body.contains(&format!("href=\"/opds/acquire/{audiobook_mid}/1\"")));
}

#[tokio::test]
async fn acquisition_feeds_paginate_for_low_memory_readers() {
    let _gate = CATALOG_GATE.lock().await;
    let fixture = fixture();
    let book_dir = fixture.root.join("media/books/Pagination Author");
    std::fs::create_dir_all(&book_dir).unwrap();
    let words = [
        "Alpha", "Bravo", "Charlie", "Delta", "India", "Lima", "Oscar", "Papa", "Sierra",
        "Tango", "Xray", "Yankee", "Amber", "Cedar", "Dahlia", "Fable", "Garden", "Harbor",
        "Island", "Jasper", "Karma", "Maple", "Peach", "Quartz", "Raven", "Saffron", "Umbra",
        "Yarrow", "Acorn", "Bamboo",
    ];
    for word in words {
        let title = format!("Zed {word}");
        std::fs::write(
            book_dir.join(format!("{title}.epub")),
            format!("not a real epub {word}"),
        )
        .unwrap();
    }
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    assert_eq!(catalog.works_for_library(0).len(), 30);

    let response = router(fixture.state.clone())
        .oneshot(get("/opds/library/0/all", Some(authed())))
        .await
        .unwrap();
    assert_eq!(
        response.headers().get(header::CONTENT_TYPE).unwrap(),
        "application/atom+xml;profile=opds-catalog;kind=acquisition;charset=utf-8"
    );
    let first_page = body_text(response).await;
    assert_eq!(first_page.matches("<entry>").count(), 25);
    assert!(first_page.contains("rel=\"next\""));
    assert!(first_page.contains("href=\"/opds/library/0/all?page=2\""));
    assert!(!first_page.contains("rel=\"previous\""));

    let response = router(fixture.state.clone())
        .oneshot(get("/opds/library/0/all?page=2", Some(authed())))
        .await
        .unwrap();
    let second_page = body_text(response).await;
    assert_eq!(second_page.matches("<entry>").count(), 5);
    assert!(second_page.contains("rel=\"previous\""));
    assert!(second_page.contains("href=\"/opds/library/0/all\""));
    assert!(!second_page.contains("rel=\"next\""));

    // Search pagination keeps the query in its page links.
    let response = router(fixture.state.clone())
        .oneshot(get("/opds/search?q=a", Some(authed())))
        .await
        .unwrap();
    let search_first = body_text(response).await;
    assert_eq!(search_first.matches("<entry>").count(), 25);
    assert!(search_first.contains("href=\"/opds/search?q=a&amp;page=2\""));
    let response = router(fixture.state.clone())
        .oneshot(get("/opds/search?q=a&page=2", Some(authed())))
        .await
        .unwrap();
    let search_second = body_text(response).await;
    assert_eq!(search_second.matches("<entry>").count(), 5);
    assert!(search_second.contains("href=\"/opds/search?q=a\""));
}

#[tokio::test]
async fn search_feed_matches_titles_and_stays_empty_without_hits() {
    let _gate = CATALOG_GATE.lock().await;
    let fixture = fixture();
    seed_library_files(&fixture).await;
    let response = router(fixture.state.clone())
        .oneshot(get("/opds/search?q=dune", Some(authed())))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_text(response).await;
    assert!(body.contains("Dune"));

    let response = router(fixture.state.clone())
        .oneshot(get("/opds/search?q=nothing-matches-this", Some(authed())))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_text(response).await;
    assert!(!body.contains("<entry>"));
}

#[tokio::test]
async fn acquire_and_cover_routes_resolve_items_and_reject_unknown_ids() {
    let _gate = CATALOG_GATE.lock().await;
    let fixture = fixture();
    let (book_mid, audiobook_mid) = seed_library_files(&fixture).await;

    let response = router(fixture.state.clone())
        .oneshot(get(&format!("/opds/acquire/{book_mid}"), Some(authed())))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers().get(header::CONTENT_TYPE).unwrap(),
        "application/epub+zip"
    );
    assert!(response
        .headers()
        .get(header::CONTENT_DISPOSITION)
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("attachment;"));

    let response = router(fixture.state.clone())
        .oneshot(get(&format!("/opds/acquire/{audiobook_mid}/1"), Some(authed())))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);

    // Unknown ids are 404s on every item route.
    for uri in [
        "/opds/acquire/unknown",
        "/opds/acquire/unknown/1",
        "/opds/cover/unknown",
    ] {
        let response = router(fixture.state.clone())
            .oneshot(get(uri, Some(authed())))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND, "{uri}");
    }
}

#[test]
fn xml_escape_drops_characters_invalid_in_xml() {
    assert_eq!(
        crate::harbinger::xml_escape("A\u{0001}B & < > \" ' \u{FFFE}"),
        "AB &amp; &lt; &gt; &quot; &apos; "
    );
}

#[tokio::test]
async fn management_routes_report_and_toggle_the_live_gate() {
    let fixture = fixture();
    assert!(web::panel_value(&fixture.state)["enabled"].as_bool().unwrap());
    {
        let mut config = fixture.state.config.lock().unwrap();
        config.opds_enabled = false;
    }
    assert!(!web::panel_value(&fixture.state)["enabled"].as_bool().unwrap());
    assert!(!auth::enabled(&fixture.state));
}

struct SeedBook {
    file: String,
    title: String,
    authors: Vec<String>,
    series: Option<String>,
    genres: Vec<String>,
    mtime: Option<u64>,
}

fn set_mtime(path: &std::path::Path, seconds: u64) {
    let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds))
        .unwrap();
}

/// Write dummy ebooks and give each a stored sidecar record with taxonomy
/// metadata, the way a match or user edit would.
async fn seed_books(fixture: &Fixture, specs: &[SeedBook]) {
    for spec in specs {
        let path = fixture.root.join("media/books").join(&spec.file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, format!("not a real epub {}", spec.file)).unwrap();
        if let Some(mtime) = spec.mtime {
            set_mtime(&path, mtime);
        }
    }
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    let config_dir = fixture
        .state
        .config_path
        .parent()
        .unwrap()
        .to_path_buf();
    let storage = fixture
        .state
        .config
        .lock()
        .unwrap()
        .metadata_storage
        .clone();
    for spec in specs {
        let book = catalog
            .find(0, &spec.file)
            .unwrap_or_else(|| panic!("book {} missing", spec.file));
        let sidecar = crate::books::metadata::sidecar_dir_for(
            &config_dir,
            &storage,
            &book.path,
            &book.content_id(),
        );
        let record = serde_json::json!({
            "id": book.content_id(),
            "contentHash": book.content_hash,
            "title": spec.title,
            "authors": spec.authors,
            "series": spec.series.iter().cloned().collect::<Vec<_>>(),
            "genres": spec.genres,
            "source": "extracted",
            "chapters": [],
        });
        crate::books::metadata::write(&sidecar, &record).unwrap();
    }
    crate::books::catalog::clear_cache();
    let catalog = crate::books::catalog::Catalog::load_async(&fixture.state).await;
    for spec in specs {
        let book = catalog
            .find(0, &spec.file)
            .unwrap_or_else(|| panic!("book {} missing after reload", spec.file));
        assert_eq!(book.title, spec.title);
    }
}

/// Seed one audiobook with stored taxonomy metadata and return its MID.
async fn seed_taxonomy_audiobook(fixture: &Fixture) -> String {
    let album_dir = fixture
        .root
        .join("media/audiobooks/Frank Herbert/Dune Messiah");
    std::fs::create_dir_all(&album_dir).unwrap();
    std::fs::write(album_dir.join("Track 01.mp3"), b"not a real track").unwrap();
    let catalog = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);
    let item = catalog
        .libraries
        .iter()
        .flat_map(|library| &library.items)
        .find(|item| item.title.contains("Dune Messiah"))
        .expect("audiobook seeded");
    let sidecar = crate::audiobookshelf::catalog::item_sidecar_dir(&fixture.state, 1, item);
    std::fs::create_dir_all(&sidecar).unwrap();
    let record = serde_json::json!({
        "title": "Dune Messiah",
        "authors": ["Frank Herbert"],
        "description": "A harsh desert world.",
        "series": ["Dune Chronicles #3"],
        "genres": ["Science Fiction"],
        "tags": ["Space Opera"],
    });
    std::fs::write(
        sidecar.join("metadata.json"),
        serde_json::to_vec_pretty(&record).unwrap(),
    )
    .unwrap();
    crate::audiobookshelf::catalog::Catalog::clear_cache();
    let catalog = crate::audiobookshelf::catalog::Catalog::load(&fixture.state);
    let item = catalog.find_item(&item.id).expect("audiobook reloaded");
    assert_eq!(item.title, "Dune Messiah");
    crate::media_store::short_id(&item.id)
}

#[tokio::test]
async fn root_lists_only_libraries_and_each_landing_offers_the_browse_options() {
    let fixture = fixture();
    // Level 1: the root groups by library; the global feeds are no longer
    // linked from the root.
    let response = router(fixture.state.clone())
        .oneshot(get("/opds", Some(authed())))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_text(response).await;
    assert!(body.contains("Books"));
    assert!(body.contains("Audiobooks"));
    assert!(body.contains("href=\"/opds/library/0\""));
    assert!(body.contains("href=\"/opds/library/1\""));
    for title in ["All Books", "Recent Books", "Random Books", "Authors", "Series", "Genres"] {
        assert!(!body.contains(&format!("<title>{title}</title>")), "{title}");
    }
    for href in [
        "/opds/catalog",
        "/opds/recent",
        "/opds/random",
        "/opds/authors",
        "/opds/series",
        "/opds/genres",
    ] {
        assert!(!body.contains(&format!("href=\"{href}\"")), "{href}");
    }
    // Level 2: each library landing offers the six browse options scoped to
    // that library.
    let response = router(fixture.state.clone())
        .oneshot(get("/opds/library/0", Some(authed())))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_text(response).await;
    for title in ["All", "Recent", "Random", "Authors", "Series", "Genres"] {
        assert!(body.contains(&format!("<title>{title}</title>")), "{title}");
    }
    for suffix in ["all", "recent", "random", "authors", "series", "genres"] {
        assert!(
            body.contains(&format!("href=\"/opds/library/0/{suffix}\"")),
            "{suffix}"
        );
    }
    // A non-OPDS library (movies) is not servable.
    let response = router(fixture.state.clone())
        .oneshot(get("/opds/library/2", Some(authed())))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn library_scoped_recent_and_random_stay_inside_the_library() {
    let _gate = CATALOG_GATE.lock().await;
    let _audiobook_gate =
        crate::harbinger::plex_endpoint_tests::AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let specs = vec![
        SeedBook {
            file: "Scoped/Older.epub".to_owned(),
            title: "Older".to_owned(),
            authors: vec!["Scoped Author".to_owned()],
            series: None,
            genres: Vec::new(),
            mtime: Some(1_700_000_010),
        },
        SeedBook {
            file: "Scoped/Newer.epub".to_owned(),
            title: "Newer".to_owned(),
            authors: vec!["Scoped Author".to_owned()],
            series: None,
            genres: Vec::new(),
            mtime: Some(1_700_000_020),
        },
    ];
    seed_books(&fixture, &specs).await;
    seed_taxonomy_audiobook(&fixture).await;

    // The library's recent feed lists only that library, newest first.
    let response = router(fixture.state.clone())
        .oneshot(get("/opds/library/0/recent", Some(authed())))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_text(response).await;
    assert_eq!(body.matches("<entry>").count(), 2);
    let newer = body.find("<title>Newer</title>").unwrap();
    let older = body.find("<title>Older</title>").unwrap();
    assert!(newer < older);
    assert!(!body.contains("Dune Messiah"));

    // The other library's recent feed sees only its own audiobook.
    let response = router(fixture.state.clone())
        .oneshot(get("/opds/library/1/recent", Some(authed())))
        .await
        .unwrap();
    let body = body_text(response).await;
    assert_eq!(body.matches("<entry>").count(), 1);
    assert!(body.contains("<title>Dune Messiah</title>"));

    // Random is bounded and scoped to the library.
    let response = router(fixture.state.clone())
        .oneshot(get("/opds/library/0/random", Some(authed())))
        .await
        .unwrap();
    let body = body_text(response).await;
    assert_eq!(body.matches("<entry>").count(), 2);
    assert!(body.contains("<title>Older</title>"));
    assert!(body.contains("<title>Newer</title>"));
}

#[tokio::test]
async fn empty_catalog_still_answers_every_opds_browse_feed() {
    let _gate = CATALOG_GATE.lock().await;
    let _audiobook_gate =
        crate::harbinger::plex_endpoint_tests::AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    for uri in [
        "/opds/catalog",
        "/opds/authors",
        "/opds/series",
        "/opds/genres",
        "/opds/recent",
        "/opds/random",
        "/opds/library/0",
        "/opds/library/0/all",
        "/opds/library/0/recent",
        "/opds/library/0/random",
        "/opds/library/0/authors",
        "/opds/library/0/series",
        "/opds/library/0/genres",
    ] {
        let response = router(fixture.state.clone())
            .oneshot(get(uri, Some(authed())))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
        assert!(
            response
                .headers()
                .get(header::CONTENT_TYPE)
                .unwrap()
                .to_str()
                .unwrap()
                .ends_with(";charset=utf-8"),
            "{uri}"
        );
        let body = body_text(response).await;
        if uri == "/opds/library/0" {
            // The landing is pure navigation: it always lists its six
            // options even while the catalogs are cold.
            for title in ["All", "Recent", "Random", "Authors", "Series", "Genres"] {
                assert!(body.contains(&format!("<title>{title}</title>")), "{uri}");
            }
        } else {
            assert!(!body.contains("<entry>"), "{uri} should be empty");
        }
    }
}

#[tokio::test]
async fn taxonomy_feeds_and_catalog_filters_cover_books_and_audiobooks() {
    let _gate = CATALOG_GATE.lock().await;
    let _audiobook_gate =
        crate::harbinger::plex_endpoint_tests::AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let specs = vec![
        SeedBook {
            file: "Taxonomy/Alpha.epub".to_owned(),
            title: "Alpha".to_owned(),
            authors: vec!["Frank Herbert".to_owned()],
            series: Some("Dune Chronicles #1".to_owned()),
            genres: vec!["Science Fiction".to_owned(), "Adventure".to_owned()],
            mtime: Some(1_700_000_001),
        },
        SeedBook {
            file: "Taxonomy/Beta.epub".to_owned(),
            title: "Beta".to_owned(),
            authors: vec!["Frank Herbert".to_owned()],
            series: Some("Dune Chronicles #2".to_owned()),
            genres: vec!["Science Fiction".to_owned()],
            mtime: Some(1_700_000_002),
        },
        SeedBook {
            file: "Taxonomy/Gamma.epub".to_owned(),
            title: "Gamma".to_owned(),
            authors: vec!["Ursula K. Le Guin".to_owned()],
            series: Some("Earthsea #1".to_owned()),
            genres: vec!["Fantasy".to_owned()],
            mtime: Some(1_700_000_003),
        },
        SeedBook {
            file: "Taxonomy/Delta.epub".to_owned(),
            title: "Delta".to_owned(),
            authors: vec!["Frank Herbert".to_owned()],
            series: None,
            genres: vec!["Science Fiction".to_owned()],
            mtime: Some(1_700_000_004),
        },
    ];
    seed_books(&fixture, &specs).await;
    let audiobook_mid = seed_taxonomy_audiobook(&fixture).await;

    // Authors navigation: every author with its catalog count and filter link.
    let response = router(fixture.state.clone())
        .oneshot(get("/opds/authors", Some(authed())))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_text(response).await;
    assert!(body.contains("<title>Frank Herbert</title>"));
    assert!(body.contains("<content type=\"text\">4 books</content>"));
    assert!(body.contains("href=\"/opds/catalog?author=Frank%20Herbert\""));
    assert!(body.contains("<title>Ursula K. Le Guin</title>"));
    assert!(body.contains("<content type=\"text\">1 book</content>"));
    assert!(body.contains("href=\"/opds/catalog?author=Ursula%20K.%20Le%20Guin\""));

    // Series navigation groups numbered volumes under the normalized base.
    let response = router(fixture.state.clone())
        .oneshot(get("/opds/series", Some(authed())))
        .await
        .unwrap();
    let body = body_text(response).await;
    assert!(body.contains("<title>Dune Chronicles</title>"));
    assert!(body.contains("<content type=\"text\">3 books</content>"));
    assert!(body.contains("href=\"/opds/catalog?series=Dune%20Chronicles\""));
    assert!(body.contains("<title>Earthsea</title>"));
    assert!(body.contains("href=\"/opds/catalog?series=Earthsea\""));
    assert!(!body.contains("#1</title>"));

    // Genres navigation lists each genre with its count.
    let response = router(fixture.state.clone())
        .oneshot(get("/opds/genres", Some(authed())))
        .await
        .unwrap();
    let body = body_text(response).await;
    assert!(body.contains("<title>Science Fiction</title>"));
    assert!(body.contains("<content type=\"text\">4 books</content>"));
    assert!(body.contains("href=\"/opds/catalog?genre=Science%20Fiction\""));
    assert!(body.contains("<title>Adventure</title>"));
    assert!(body.contains("<title>Fantasy</title>"));

    // A series filter returns its works in series order, with series links
    // on both the ebook and audiobook entries.
    let response = router(fixture.state.clone())
        .oneshot(get("/opds/catalog?series=Dune%20Chronicles", Some(authed())))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_text(response).await;
    assert_eq!(body.matches("<entry>").count(), 3);
    let alpha = body.find("<title>Alpha</title>").unwrap();
    let beta = body.find("<title>Beta</title>").unwrap();
    let messiah = body.find("<title>Dune Messiah</title>").unwrap();
    assert!(alpha < beta && beta < messiah, "series order wrong: {body}");
    assert!(!body.contains("<title>Gamma</title>"));
    assert!(body.contains("rel=\"http://opds-spec.org/sort/series\""));
    assert!(body.contains("href=\"/opds/catalog?series=Dune%20Chronicles\""));
    assert!(body.contains("title=\"Dune Chronicles #1\""));
    assert!(body.contains("title=\"Dune Chronicles #3\""));
    assert!(body.contains(&format!("href=\"/opds/acquire/{audiobook_mid}/1\"")));
    // List views get the series as a summary line and an Atom category as
    // well as the sort link, so every reader has a displayable series field.
    assert!(body.contains("<summary type=\"text\">Series: Dune Chronicles #1</summary>"));
    assert!(body.contains("<summary type=\"text\">Series: Dune Chronicles #3</summary>"));
    assert!(body.contains(
        "<content type=\"text\">Series: Dune Chronicles #3\n\nA harsh desert world.</content>"
    ));
    assert!(body.contains(
        "<category term=\"Dune Chronicles\" label=\"Dune Chronicles #1\" scheme=\"http://opds-spec.org/sort/series\"/>"
    ));
    assert!(body.contains("<category term=\"Science Fiction\" label=\"Science Fiction\"/>"));

    // Author and genre filters narrow the same catalog.
    let response = router(fixture.state.clone())
        .oneshot(get("/opds/catalog?author=Frank%20Herbert", Some(authed())))
        .await
        .unwrap();
    let body = body_text(response).await;
    assert_eq!(body.matches("<entry>").count(), 4);
    assert!(body.contains("<title>Alpha</title>"));
    assert!(body.contains("<title>Dune Messiah</title>"));
    assert!(!body.contains("<title>Gamma</title>"));

    let response = router(fixture.state.clone())
        .oneshot(get("/opds/catalog?genre=Fantasy", Some(authed())))
        .await
        .unwrap();
    let body = body_text(response).await;
    assert_eq!(body.matches("<entry>").count(), 1);
    assert!(body.contains("<title>Gamma</title>"));

    let response = router(fixture.state.clone())
        .oneshot(get("/opds/catalog?series=No%20Such%20Series", Some(authed())))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(!body_text(response).await.contains("<entry>"));

    // The library feed carries the series sort link too, scoped to the
    // library so browsing never jumps to the global catalog.
    let response = router(fixture.state.clone())
        .oneshot(get("/opds/library/0/all", Some(authed())))
        .await
        .unwrap();
    let body = body_text(response).await;
    assert!(body.contains("rel=\"http://opds-spec.org/sort/series\""));
    assert!(
        body.contains("href=\"/opds/library/0/all?series=Dune%20Chronicles\""),
        "{body}"
    );
    assert!(body.contains("title=\"Dune Chronicles #1\""));

    // Taxonomy counts stay inside each library: the books library counts
    // only its own entries, and its filter links address its own feed.
    let response = router(fixture.state.clone())
        .oneshot(get("/opds/library/0/authors", Some(authed())))
        .await
        .unwrap();
    let body = body_text(response).await;
    assert!(body.contains("<title>Frank Herbert</title>"));
    assert!(body.contains("<content type=\"text\">3 books</content>"));
    assert!(body.contains("href=\"/opds/library/0/all?author=Frank%20Herbert\""));
    assert!(body.contains("<title>Ursula K. Le Guin</title>"));
    assert!(!body.contains("Dune Messiah"));
    let response = router(fixture.state.clone())
        .oneshot(get("/opds/library/1/authors", Some(authed())))
        .await
        .unwrap();
    let body = body_text(response).await;
    assert!(body.contains("<title>Frank Herbert</title>"));
    assert!(body.contains("<content type=\"text\">1 book</content>"));
    assert!(body.contains("href=\"/opds/library/1/all?author=Frank%20Herbert\""));

    // A filtered library feed stays inside the library as well.
    let response = router(fixture.state.clone())
        .oneshot(get("/opds/library/0/all?author=Frank%20Herbert", Some(authed())))
        .await
        .unwrap();
    let body = body_text(response).await;
    assert_eq!(body.matches("<entry>").count(), 3);
    assert!(body.contains("<title>Alpha</title>"));
    assert!(!body.contains("<title>Dune Messiah</title>"));

    // Audiobook tags are exposed as genres too, and filtering one never
    // yields an empty feed.
    let response = router(fixture.state.clone())
        .oneshot(get("/opds/catalog?genre=Space%20Opera", Some(authed())))
        .await
        .unwrap();
    let body = body_text(response).await;
    assert_eq!(body.matches("<entry>").count(), 1);
    assert!(body.contains("<title>Dune Messiah</title>"));
}

#[tokio::test]
async fn genre_and_series_taxonomy_normalize_messy_labels() {
    let _gate = CATALOG_GATE.lock().await;
    let _audiobook_gate =
        crate::harbinger::plex_endpoint_tests::AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let specs = vec![
        SeedBook {
            file: "MythAdventures/MythAdventures [04] Hit Or Myth.epub".to_owned(),
            title: "Hit Or Myth".to_owned(),
            authors: vec!["Robert Asprin".to_owned()],
            series: None,
            genres: vec!["Science Fiction & Fantasy".to_owned()],
            mtime: Some(1_700_000_001),
        },
        SeedBook {
            file: "Discworld/Guards! Guards!.epub".to_owned(),
            title: "Guards! Guards!".to_owned(),
            authors: vec!["Terry Pratchett".to_owned()],
            series: Some("Discworld (18".to_owned()),
            genres: vec![],
            mtime: Some(1_700_000_002),
        },
        SeedBook {
            file: "Discworld/Mort.epub".to_owned(),
            title: "Mort".to_owned(),
            authors: vec!["Terry Pratchett".to_owned()],
            series: Some("Discworld #4".to_owned()),
            genres: vec![],
            mtime: Some(1_700_000_003),
        },
        SeedBook {
            file: "Discworld/Mrs Bradshaw's Handbook [Discworld 40.5].epub".to_owned(),
            title: "Mrs Bradshaw's Handbook".to_owned(),
            authors: vec!["Terry Pratchett".to_owned()],
            series: None,
            genres: vec![],
            mtime: Some(1_700_000_004),
        },
        SeedBook {
            file: "Discworld/The Wee Free Men [Discworld 30 - Tiffany Aching 01].epub".to_owned(),
            title: "The Wee Free Men".to_owned(),
            authors: vec!["Terry Pratchett".to_owned()],
            series: None,
            genres: vec![],
            mtime: Some(1_700_000_005),
        },
    ];
    seed_books(&fixture, &specs).await;

    let response = router(fixture.state.clone())
        .oneshot(get("/opds/series", Some(authed())))
        .await
        .unwrap();
    let body = body_text(response).await;
    assert!(body.contains("<title>Discworld</title>"));
    assert!(body.contains("<content type=\"text\">4 books</content>"));
    assert!(body.contains("<title>MythAdventures</title>"));
    assert!(!body.contains("<title>04</title>"));
    assert!(!body.contains("<title>18</title>"));
    assert!(!body.contains("Discworld (18"));

    let response = router(fixture.state.clone())
        .oneshot(get("/opds/catalog?series=Discworld", Some(authed())))
        .await
        .unwrap();
    let body = body_text(response).await;
    assert_eq!(body.matches("<entry>").count(), 4);
    let mort = body.find("<title>Mort</title>").unwrap();
    let guards = body.find("<title>Guards! Guards!</title>").unwrap();
    let wee = body.find("The Wee Free Men").unwrap();
    let bradshaw = body.find("Bradshaw").unwrap();
    assert!(
        mort < guards && guards < wee && wee < bradshaw,
        "series order wrong: {body}"
    );
    assert!(body.contains("title=\"Discworld #4\""));
    assert!(body.contains("title=\"Discworld #18\""));
    assert!(body.contains("title=\"Discworld #30\""));
    assert!(body.contains("title=\"Discworld #40.5\""));
    assert!(!body.contains("Tiffany Aching"));
    assert!(body.contains("<summary type=\"text\">Series: Discworld #40.5</summary>"));
    assert!(body.contains(
        "<category term=\"Discworld\" label=\"Discworld #40.5\" scheme=\"http://opds-spec.org/sort/series\"/>"
    ));

    let response = router(fixture.state.clone())
        .oneshot(get(
            "/opds/catalog?series=MythAdventures",
            Some(authed()),
        ))
        .await
        .unwrap();
    let body = body_text(response).await;
    assert_eq!(body.matches("<entry>").count(), 1);
    assert!(body.contains("<title>Hit Or Myth</title>"));
    assert!(body.contains("title=\"MythAdventures #4\""));

    let response = router(fixture.state.clone())
        .oneshot(get("/opds/genres", Some(authed())))
        .await
        .unwrap();
    let body = body_text(response).await;
    assert!(body.contains("<title>Science Fiction &amp; Fantasy</title>"));
    let response = router(fixture.state.clone())
        .oneshot(get(
            "/opds/catalog?genre=Science%20Fiction%20%26%20Fantasy",
            Some(authed()),
        ))
        .await
        .unwrap();
    let body = body_text(response).await;
    assert_eq!(body.matches("<entry>").count(), 1);
    assert!(body.contains("<title>Hit Or Myth</title>"));
}

#[tokio::test]
async fn recent_orders_newest_first_and_catalog_pagination_keeps_filters() {
    let _gate = CATALOG_GATE.lock().await;
    let _audiobook_gate =
        crate::harbinger::plex_endpoint_tests::AUDIOBOOK_TEST_LOCK.lock().await;
    let fixture = fixture();
    let mut specs = Vec::new();
    for index in 1..=27 {
        specs.push(SeedBook {
            file: format!("Pagination/Book {index:02}.epub"),
            title: format!("Book {index:02}"),
            authors: vec!["Pagination Author".to_owned()],
            series: None,
            genres: vec!["Test Genre".to_owned()],
            mtime: Some(1_700_000_000 + index as u64),
        });
    }
    seed_books(&fixture, &specs).await;

    // Recent: newest mtime first.
    let response = router(fixture.state.clone())
        .oneshot(get("/opds/recent", Some(authed())))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_text(response).await;
    assert_eq!(body.matches("<entry>").count(), 25);
    let newest = body.find("<title>Book 27</title>").unwrap();
    let second = body.find("<title>Book 26</title>").unwrap();
    assert!(newest < second);
    assert!(body.contains("rel=\"next\""));
    assert!(body.contains("href=\"/opds/recent?page=2\""));
    let response = router(fixture.state.clone())
        .oneshot(get("/opds/recent?page=2", Some(authed())))
        .await
        .unwrap();
    let second_page = body_text(response).await;
    assert_eq!(second_page.matches("<entry>").count(), 2);
    assert!(second_page.contains("rel=\"previous\""));
    assert!(second_page.contains("href=\"/opds/recent\""));

    // Filtered catalog pagination keeps the filter in its page links.
    let response = router(fixture.state.clone())
        .oneshot(get(
            "/opds/catalog?author=Pagination%20Author",
            Some(authed()),
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_text(response).await;
    assert_eq!(body.matches("<entry>").count(), 25);
    assert!(body.contains("href=\"/opds/catalog?author=Pagination%20Author&amp;page=2\""));
    let response = router(fixture.state.clone())
        .oneshot(get(
            "/opds/catalog?author=Pagination%20Author&page=2",
            Some(authed()),
        ))
        .await
        .unwrap();
    let second_page = body_text(response).await;
    assert_eq!(second_page.matches("<entry>").count(), 2);
    assert!(second_page.contains("href=\"/opds/catalog?author=Pagination%20Author\""));

    // Random returns at most one bounded sample of unique entries.
    let response = router(fixture.state.clone())
        .oneshot(get("/opds/random", Some(authed())))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    let body = body_text(response).await;
    assert_eq!(body.matches("<entry>").count(), 25);
    assert_eq!(body.matches("<id>urn:uuid:").count(), 26);
    assert!(body.contains("href=\"/opds/acquire/"));
}
