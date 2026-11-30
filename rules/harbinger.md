# harbinger rules

- dashboard_has_next: when I've watched an episode, the dashboard in plex etc must show the next episode to watch.
  - Verify: finish an episode and confirm the dashboard and Plex next-up surface show the following episode, not the finished one.

## harbinger web
- web_admin_auth: Harbinger's browser UI requires an admin login so an unauthenticated visitor cannot manage or delete media. First run creates the admin password, and the operator can reset it with the SQLite command documented in `README.md`. Plex clients keep Plex authentication and must not be redirected through the web-admin login.
  - Verify: first-run setup creates a usable admin session; protected UI routes reject unauthenticated requests; destructive UI actions require the session; Plex API routes stay available to Plex clients; the documented reset restores access.
- ui_failure_feedback: when Harbinger or a requested service is unavailable, the UI must clearly report the lost connection or failed operation. Do not leave silent actions, uncaught browser-console errors, or repeated requests that only produce 404s. Actions such as Fix Match must complete and show success or a useful failure.
  - Verify: disconnect the server during an action and confirm a clear message and bounded retries; exercise Fix Match success and failure in a browser; tests cover missing elements and rejected requests.
- no_the: don't sort using "the" when showing a library.
  - Verify: a title such as "The Matrix" sorts under M, not T, in every library listing.
- search_media: the navbar search is omnipresent and searches all media. Search results must display as the user types.
  - Verify: the search control is present on every web page, typing updates results without submitting, and results include every library.
- no_doubles: don't show double episodes.
  - Verify: an episode represented by multiple files or metadata records appears only once in cards and episode lists.
- cross_reference: when the same work appears in more than one place, the item must cross-reference every other copy across libraries and media types. This covers the same movie in two libraries, the same audiobook in two libraries, and a movie with its source book/audiobook in either direction. Show the links on the item wherever Harbinger's web UI presents it (library grid, home shelf, search result) without adding a duplicate card to the list; each link names the other medium and library and opens that item in its own library in-page. Resolve identities from stored metadata through one shared, cached resolver, not per-page checks: works that carry an author require a normalized title plus a corroborating signal such as author, year, ISBN/ASIN, or series; video works have no author, so a movie or TV show matches on its exact normalized title (ignoring a year suffix and release tags) and same-title video copies with different known years stay unlinked. Never link on fuzzy title similarity alone. Plex and future clients use the same resolver wherever the surface can represent the other medium.
  - Verify: a movie and an audiobook of the same work in separate libraries link to each other from their cards and search results, and each link opens the other item in its own library without a full-page reload; a movie duplicated in two movie libraries cross-references both copies; two unrelated textual works sharing a title but no author/year/identity match are not linked; rendering a library with hundreds of items performs no per-item file reads or provider requests and leaves unrelated pages responsive.
- spa: the webpage must be a single-page app driven by JavaScript to prevent load time. In-page actions must not trigger full-page reloads or full document navigation.
  - Verify: exercising library navigation, playback actions, cover upload, watch-state changes, and dialogs does not call `window.location.reload()` or navigate the full document; history/back-forward behavior still works.
- modal_escape: every popup modal must close when the Escape key is pressed, including while focus is inside embedded content such as an iframe. Keep the visible close control, but a user must never have to find it to dismiss a modal.
  - Verify: open the folder picker, metadata storage confirmation, technical information, Fix Match, and cover picker dialogs and press Escape; click into the folder picker's iframe and press Escape; every modal closes.
- unwatched_badge: tv-series covers show the number of unwatched episodes in the top-right corner in white font on an 80% opaque background, layered on the cover; when there are no unwatched episodes show a checkmark instead of a 0.
  - Verify: a series with unwatched episodes renders the count badge, and a fully watched series renders `✓`; both are positioned over the cover with the specified background.
- visual_element_ids: every new or modified visual element in Harbinger's web UI must carry a stable `id` attribute so it can be referenced directly. Repeated elements must use unique ids that include the item key; classes alone are not sufficient.
  - Verify: new or changed cards, covers, titles, headings, dialogs, info rows, buttons, and badges render with an `id`; repeated instances have distinct ids; tests assert the ids where practical.

## responsiveness

- interactive_priority: web and Plex requests must never wait on library scans, metadata or artwork refresh, marker detection, or other background work. Missing artwork or metadata returns a fallback immediately, while refresh work is scheduled, coalesced, and bounded. Background jobs must not hold the shared SQLite connection or configuration lock across filesystem, process, or network I/O.
  - Verify: hold a background scan lock during an artwork request and confirm it still returns promptly; run a large-library scan while browsing and confirm the logs do not show repeated per-page scan starts, dashboard phases advance separately, and requests stay responsive; code review shows no request handler awaits a scan lock or starts full-library matching from a render path, and no database guard spans file, FFmpeg, or network work.

## metadata

- embedded_metadata_first: when a media file carries embedded metadata, that metadata outranks automatically discovered or provider metadata and filename/folder guesses for the same field. This applies across ebooks, audiobooks, and other embedded-metadata media. A user-confirmed manual match is the only thing that may override embedded values, because the user explicitly selected it. Discovered metadata fills fields the file does not provide, and a missing embedded series sequence may be completed from matched or filename evidence without replacing the embedded series name.
  - Verify: an automatically matched title, author, series, publisher, or description never replaces an embedded value; a manual match can; missing embedded fields are filled from the match; filename data supplies a field only when embedded and matched data are absent.

## discovery

- automatic_media_discovery: adding, changing, moving, or deleting media in a configured library folder must be discovered automatically within that library's scan interval, without requiring a manual Scan files action. File inventory refresh must not wait on provider metadata matching or another library's scan; metadata enrichment runs in the background, and a slow or unavailable provider must not delay discovery. Manual scan remains an immediate override.
  - Verify: add a book, audiobook, or movie to its folder and it appears by the next configured interval without a manual scan; a long audiobook match or unavailable metadata provider does not delay another library's file inventory; deleting a file removes it by the next interval.

## home visibility

- library_home_visibility: a library's "Show on Home" settings in Harbinger's web UI are server-wide policy, not web-only preferences. When `show_recently_added` is off, the library must not contribute items to recently added home surfaces in any client. When `show_continue_watching` is off, the library must not contribute items to continue watching or next-up surfaces in any client. Apply the flags in Plex and in every future client from the same library configuration; do not keep separate client-specific visibility lists.
  - Verify: turn off recently added for a library and confirm the web home and Plex `/hubs`, `/hubs/sections/{id}`, `/hubs/sections/{id}/recentlyAdded`, and `/hubs/items?identifier=...recentlyadded...` show no recently added shelf or items for it; turn off continue watching and confirm the web home and Plex `/hubs/continueWatching` and `/hubs/sections/{id}/continueWatching/items` return nothing from it while other libraries still appear.

## storage

- media_sidecars_portable: with `metadata_storage = "media"`, media-folder sidecars are the portable metadata record for the media beside them, not a disposable cache. Copying a media directory to a fresh Harbinger host must restore the same match, posters, covers, and per-episode skip markers without refetching artwork or repeating expensive work such as intro/credit detection. Detected and user-edited skip markers are metadata per episode and must round-trip through the sidecar. SQLite may be a local index or cache, but it must not be the only durable home for sidecar-owned metadata.
  - Verify: copy a populated media directory to a fresh host and confirm artwork, match metadata, and per-episode markers appear without external fetches or re-running detection solely because the local database is empty.
- config_storage_read_only: with `metadata_storage = "config"`, Harbinger must not create, modify, or delete any file in a media folder, including `.hbgr` sidecars, skip markers, artwork, and metadata. Sidecar-format files belong under the config directory only. Existing media-folder sidecars may be read as a fallback, but must never be written in config mode. Do not describe marker persistence as complete when it survives only in a host-local database unless config mode was deliberately chosen. The only exception is the explicit per-book manual embed action in `@rules.bookorbit.embed_metadata`, which writes the selected book file and nothing else.
  - Verify: scans, detection, metadata refresh, and cover uploads leave the media directory byte-for-byte unchanged, except that a manual embed changes only the selected book file; markers and metadata persist under the config directory.

## compatibility

- no_legacy_without_confirmation: do not implement legacy or backward-compatibility behavior unless you first ask the user and receive explicit confirmation. This includes old ID schemes, old sidecar layouts, old route aliases, migration shims, compatibility fallbacks, and retaining deprecated formats "just in case". Build the current contract by default. If legacy support appears necessary, stop and ask, naming the legacy behavior, what it would preserve, and the migration cost.
  - Verify: a change that introduces a legacy alias, old-ID fallback, migration shim, or compatibility reader is preceded by an explicit user confirmation; without that confirmation the diff contains no new legacy or backward-compatibility path.
