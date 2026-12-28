# Changelog

Notable changes are summarized by release. Versions match the repository tags.

## 0.12.0 - 2026-12-28

### Features
- Audiobookshelf Home now offers Continue Series shelves, bringing readers to the next unstarted book in each series.
- Artwork uses universal blur-up loading with cached placeholders across library cards and detail surfaces.
- Image libraries gained an immersive photo viewer with full-viewport presentation, filmstrip navigation, preloading, blur-up transitions, and image-library video playback.

### Fixes
- Unified media information and keyboard shortcuts across library types, with readable file paths, EXIF/GPS details, and grouped technical metadata.
- Restored GPS maps for image-library videos and corrected photo viewer rendering, controls, navigation, and preload behavior.
- Shared cached artwork across Home and repaired blur-up cache and loading behavior.
- Search now closes cleanly and switches result-library context correctly.

### Docs
- Made the quick start Docker-first and refreshed client links and confirmed compatibility documentation.

### Tooling
- Removed unused skills and commands.

## 0.11.1 - 2026-12-24

### Fixes
- Plex for Android no longer jumps back, replays, or freezes during HLS remux playback: segments use continuous keyframe-aligned timestamps and match the playlist durations.
- Windows release builds compile again by limiting the `lsof` listener diagnostic to Unix platforms.

## 0.11.0 - 2026-12-24

### Features
- Plex video playback runs through a shared FFmpeg transcode core: clients that cannot play an item directly get HLS or DASH (fMP4) streams, including pure remuxes, so Plex Web and other Plex clients work alongside Plezy.
- Legacy video containers (AVI, FLV, WMV) stream in the built-in web player with on-the-fly HLS transcoding, and video libraries accept `.avi`, `.flv`, and `.wmv` files for direct play.
- Embedded subtitle tracks with no language tag are detected during scans from their script and language statistics, so clients see real languages instead of "Unknown".
- The OPDS catalog browses a library first (All, Recent, Random, Authors, Series, Genres scoped to that library), adds pagination and filtered feeds, and normalizes series labels so readers see real series names.
- Audiobook scanners recognize flat `Author - Title` folders, and the README documents the audiobook naming guide.
- The web video player moves controls into a translucent overlay and tucks detailed options behind CC, Settings, and info dialogs with skip markers.
- Compatibility services (Plex, Audiobookshelf, Immich) can be toggled off and have their ports moved in `config.toml`.
- Book cards render at 2:3 poster proportions while audiobooks stay square.

### Fixes
- Plex DASH remux segments align with the manifest timeline, long remux passes survive client timeouts and retries, and audio/video initialization returns immediately instead of stalling.
- Plex `/hubs/items` honors container pagination.
- Book metadata restores genres, links provider match entries, allows re-extracting embedded metadata, and OPDS feeds declare `charset=utf-8`.
- TV metadata fetches newly aired episodes, IntroDB skip-marker fallback covers episode specials and refuted seasons, and diagnostics expose stored records, markers, and fingerprints.
- The web player closes media info on backdrop click and hides player controls on leave.
- Startup bind errors name the busy address and the process holding it.

### Performance
- The release binary is about half its previous size through a size-focused release profile and dependency cleanup.

### Tooling
- OPDS traffic is tagged as its own surface in logs and traces, and MCP tool proposals are ruled.
- Release CI checks out the repository so the release job can see `CHANGELOG.md`.

## 0.10.0 - 2026-12-18

### Features
- The web UI is now a single-page app: home, libraries, show and season pages, the movie/episode watch page, the book reader, the audiobook player, the photo viewer, search, and settings all render client-side from JSON with in-page navigation, so no action triggers a full-page reload. Login is a standalone static page.
- Intro and credits are detected per season with audio fingerprints and become skip markers; detection is bounded, stores fingerprints with the show, and remembers refuted seasons so scans don't redo them.
- Subtitle search and download for movies and TV: results are ranked, downloads land in the item's object directory, and downloads follow the metadata storage setting.
- The server updates itself from the UI with operator approval, listeners take CLI-specified addresses, and first run is gated behind a setup screen.
- The OPDS catalog is served on the web surface, with feeds paginated for low-memory readers.
- Settings were rebuilt on a shared page chrome — Dashboard, Integrations (now with an OPDS section, accordions collapsed by default), Users, and Logs.
- TV shows store their own artwork and full season episode lists; show surfaces on web and Plex serve the show's poster instead of an episode still, and Home shows series posters.

### Fixes
- The audiobook detail page shows the cover that exists: a cover extracted into the item's sidecar is served and advertised, matching the grid instead of "No cover available".
- Watched episodes stay watched, and the flat TV player is restored.
- Bilingual subtitles lead the subtitle list on both the web player and Plex stream lists.
- Resetting an item's progress deletes it from both the database and the sidecar, so a catalog rebuild can't resurrect it.
- Opening an item resolves its view with a single request instead of probing every media kind, and dead path-based URLs are gone, so item URLs are strictly id-addressed.
- The login page shows exactly one form — sign-in or create-administrator — never both.
- Log-file rotation stays on a UTF-8 boundary, so multi-byte characters no longer panic rotation or silently drop later lines.
- Every stored subtitle — generated, merged, and downloaded — lives in the item's object directory.
- Episode cover art serves the episode's own still; photo media info reports the complete EXIF record; the photo view is decluttered and keeps the library active while stepping.
- Audiobookshelf include patterns expand only on exact tokens.

### Tooling
- Bumped kindling-mobi to clear zip security advisories.
- Release CI grants discussions write so each release links its announcement discussion.
- Shared the duplicated grid, search, reader, and Plex logic behind one implementation so the web and Plex surfaces stay consistent.

## 0.9.0 - 2026-12-12

### Features
- Added a Model Context Protocol surface on the web listener so AI clients can inspect and operate the running server: status with uptime, recent scan history, and datastore facts; logs and request traces including in-flight requests and the slowest retained; media search; item and library diagnosis; scan triggering; operator-confirmed item updates; and subtitle generation. Integrations is now a top-level sidebar entry with named scoped tokens, a one-time readable token reveal, revoke/reinstate/delete, a host allowlist, and in-place scope changes. A request still in flight past 15 seconds is logged once with its full context.
- Subtitle translation now produces bilingual or single-language output: the web player lists single-language tracks as "Translated: <language>", and in media mode they are ordinary external subtitles Plex clients can select. Embedded tracks win as sources, a generated translation is never reused as one, and the language pair defaults to Settings.
- Library metadata refresh and provider re-match now work for audiobook and book libraries, refreshes report visible progress, and scans that need operator approval say so instead of silently doing nothing.
- Background work is visible everywhere: progress bars, work ordering, cover status, and toasts signal scans, matches, and extraction instead of leaving covers to appear with nothing behind them.
- The books grid publishes immediately from filenames while a background sweep extracts metadata and covers, so a cold library no longer shows "Preparing" for the whole first build.
- The photo view page carries an ID chip.

### Fixes
- Cold book and audiobook catalog builds never block a request: pages answer while the build continues in the background, so a books grid opens in well under a second after a restart instead of hanging for the full scan.
- Audiobook matching searches scene-style folder names as readable words, so dot- and underscore-named rips (e.g. "Brent.Weeks-Lightbringer.Bk.1-The.Black.Prism.(NMR") match on Audible and gain their real title, author, and cover instead of staying coverless.
- The web UI no longer freezes on a wedged request: view fetches are bounded with a short auto-retry and a visible banner.
- Movies no longer open parked about ten minutes into the film from the poster-capture fallback seek.
- TV show and season pages always request their cover instead of rendering "No cover available".
- Artwork is addressed by item id and served from /api; covers arrive on the first scan instead of after a visit, and grids serve small AVIF thumbnails rather than multi-megabyte originals.
- Wiped metadata is recovered on visit, and a real poster beats a cached frame grab.
- Subtitle translations are keyed by item id and renamed when storage is copied.
- Sort no longer leaks into id-addressed item URLs; folder picker rows stay left-justified; http_response log lines identify their request.
- Marker sync never holds the database lock across filesystem work.

### Performance
- Media carries its file mtime instead of stat-ing per request, and Plex hub requests stat each file once rather than once per comparison.

### Docs
- Refreshed the README and documented the Windows release archive.

### Tooling
- Release builds now include Windows binaries, and release notes are sourced from the curated CHANGELOG instead of auto-generated commit lists; every release also opens an announcements discussion.
- macOS arm64 release builds use the supported runner label, and the Docker workflows moved off the deprecated Node.js 20 action runtime.

## 0.8.0 - 2026-12-08

### Features
- Skip markers now live as per-item records inside each item's object directory, with a one-time migration of the legacy path-keyed files; removing a media item deletes its stored marker record with it.
- Series views always list books in series order (#1 first, unnumbered last) across the web grids and server-rendered pages, so the remembered sort can no longer reorder a series.
- Media is addressed strictly by id: cover choice, cover options, cover upload, and photo selection no longer use library/folder/path addresses.
- TV show and episode metadata is normalized into one record per show.
- Added a Discord contact link beside Sign out in the sidebar.
- Polished the settings experience: the Plex claim form gained a claimed state, libraries are collapsible, and settings start collapsed with animated disclosures instead of +/- section markers.

### Fixes
- Fix Match on an audiobook detail page prefills the clean title instead of the combined "Author - Title" page heading.
- Audible series info carrying its own sequence ("Series #2") is split into series name and index instead of duplicating the position number.
- Stopped /auth request-log spam; request logs now identify the calling client.
- Completed the Plex server claim flow and fixed the web-app claim banner.
- Deleted show records are recovered via the ledger and show-page visits.

### Tooling
- Release tags now publish standalone binaries and a multi-arch Docker image (version tag plus latest) to GHCR, linked to this repository.
- Removed the redundant /web/ping connection probe.

## 0.7.0 - 2026-12-07

### Web and navigation
- Unified TV show and season pages into one client-side view, kept the active library in the navbar, and restored the next-to-watch pill after unwatching.
- Restored reader back navigation and page scrolling, and added formatted paragraph rendering for PDF books.
- Improved photo browsing with a timeline rail, image navigation, mobile fullscreen, and back-navigation state.
- Linked the matched-show chip to the show's TMDB page.

### Libraries and metadata
- Added images libraries with photo views, EXIF details, maps, video items, and background thumbnail generation.
- Rebuilt the General settings tab and consolidated library scanning with clearer manual scan status.
- Added absolute episode-number mapping from matched TMDB season counts, so flat anime-style files get the correct episode names, overviews, and stills.
- Preserved user-selected video covers across TMDB matches and metadata refreshes, and kept TMDB artwork ahead of generated frame thumbnails.
- Added end-to-end mocks for Plex registration and metadata provider matching.

### Books and audiobooks
- Redesigned the audiobook detail page and added embedded chapter-marker detection.
- Made audiobook playback and match search id-addressed, with stable library IDs and file downloads.
- Fixed unread/reset progress so ebook and audiobook cards return to 0%, leave Continue Reading/Listening, and can be removed from continue shelves.
- Made continue-card removal apply across every edition of a book work and persist until the work is opened again.

### Reliability and performance
- Consolidated duplicated listener and web helpers.
- Fixed orphaned refresh timers and context-less fetches.
- Kept book and audiobook grids responsive during catalog rebuilds and sped up image grid thumbnails.

## 0.6.0 - 2026-11-30

### Storage and navigation
- Unified media objects and file parts, with 7-character base62 navigation IDs used across movies, TV, books, and audiobooks.
- Moved config-mode metadata and artwork into sharded `data/<shard>/<id>` object directories and media-mode objects into `.hbgr/objects`.
- Moved audio durations into SQLite and translated subtitle checkpoints under `data`.
- Removed legacy migration paths and added a project rule requiring confirmation before compatibility work.

### Libraries and browsing
- Added animated library enable/disable controls that stop scans and hide disabled libraries from web and Plex surfaces.
- Added dashboard scan progress for inventory, metadata, and matching work.
- Added Author A–Z sorting for books and audiobooks.
- Added cross-library references, image resolution labels, an info dialog with proper info icons, cover upload and composite artwork, and home visibility controls.
- Fixed the Settings → Libraries anchor and TV Fix Match handling for episode paths.

### Books and audiobooks
- Added full books library support with MOBI, AZW3, PDF, CBZ, and FB2 reading.
- Added ebook metadata, downloads, matching, cover handling, bookmarks, reader font and chapter controls, and character-offset pagination.
- Improved OpenLibrary series and edition selection, author handling, and book grouping.
- Improved Audiobookshelf matching and added collections, playlists, bookmarks, listening statistics, and Matroska language recovery.

### Playback, metadata, and artwork
- Made generated video frames a fallback after poster/banner lookup and capture them 10% into the media.
- Fixed TV artwork lookup so downloaded show posters are used instead of generated frames.
- Added TheIntroDB fallback for intro and credits markers and fixed the bilingual subtitle track URL and duplicate listing.
- Added SVG embedded-cover extraction.

### Reliability and tooling
- Captured panics in the log stream.
- Capped Docker build jobs by builder memory and documented the progress checklist workflow.
- Removed the dated roadmap and refreshed documentation.

## 0.5.0 - 2026-11-27
- Added the release recipe and bumped the package version. No functional changes from 0.4.0.

## 0.4.0 - 2026-11-27

### Audiobooks
- Added Audiobookshelf scanning from folder structures, metadata matching, cover selection and management, audiobook cards, and Socket.IO support.
- Cached durations and built tracks without blocking large libraries.

### Performance and UI
- Paginated libraries, removed full-page polling, restored placeholders, cached covers, and stopped cold catalog stalls and per-item scans.
- Kept large audiobook libraries responsive.
- Added responsive sidebar navigation and moved settings navigation into the sidebar.
- Improved log level and tag separation.

### Build and documentation
- Cached Rust dependencies between Docker image builds.
- Added verifiable product rules and clarified rule requirements.

## 0.3.0 - 2026-11-24

### Audiobookshelf
- Added the Audiobookshelf compatibility API server.

### Playback and subtitles
- Added preferred audio track selection and continuous queues that include following episodes.
- Added pending bilingual subtitle generation, preferred subtitle languages, batched cue translation, and rate-limit handling.
- Persisted episode markers in sidecars and yielded during background marker detection.

### Operations and UI
- Added the system dashboard and activity metrics.
- Served the favicon across web surfaces.

## 0.2.0 - 2026-11-17

### Plex compatibility
- Split the Plex API into modules and renamed the project to Harbinger.
- Added marker detection and Plex marker APIs.
- Fixed Plex server registration identity and format handling.
- Preserved sidecar files during copies and migrated legacy metadata storage.
- Added episode artwork to the web UI.

### Subtitles
- Added subtitle WebSocket sync, MP4 subtitle tracks, native TLS for Google Translate, manual generation before serving, and translation rate-limit responses.

### Web and tests
- Redirected legacy web routes to the UI.
- Expanded endpoint, registration, and translation coverage.

## 0.1.1 - 2026-11-14
- Initial tagged release: Plex-compatible libraries, scheduled scanning, TMDB metadata, portable sidecar storage, direct original-file playback, a built-in web client, and source-aware bilingual subtitles.
