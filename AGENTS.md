# harbinger

Project guidance for `harbinger`: the target is a 100% drop-in replacement for Plex's official Media Server. This includes documented PMS APIs and matching behavior in official Plex clients, including every client-visible capability and item menu. This is past the MVP stage; treat full compatibility as the goal, not a single-route or single-action milestone.

## Essential rules

Each rule follows the standard format: a `- name: requirement` bullet with an indented `Verify:` line; names are stable `snake_case` identifiers and must not collide with names in `rules/`.

- dry: follow DRY principles across every layer — UI components, markup, styles, route behavior, data transformations, validation, media logic, file and protocol handling, code architecture, and code-reuse — and data persistence: storage schemas, tables, caches, indexes, and inventories. A behavior served from two or more surfaces, media kinds, or types (SPA view and server-rendered page; Home and Library presentation; movies and books and audiobooks) must share one implementation where sensible — one well-tested code path, not copies. A second implementation of existing behavior is a defect, not convenience; so is a per-type table, cache, or code path that duplicates a mechanism another kind already has. "Smaller", "safer", or "less risky" is never a valid reason to add or keep a second implementation: when removing duplication requires refactoring working code or a larger change, that larger change IS the DRY fix, not scope creep.
  - Verify: new code reuses existing shared components, helpers, scripts, routes, schemas, and caches; before adding logic, search for an existing implementation of the same behavior across every media kind, not only the one being changed; a diff for a second surface or kind points at the shared implementation instead of duplicating markup, scripts, handlers, tables, or caches; a proposal that introduces a per-type duplicate of an existing mechanism is rejected in favor of the shared mechanism even when the shared mechanism is larger.

- progress_checklist: use the `progress-checklist` skill for any multi-step task. Start with a Markdown checklist where every item is unchecked (`[ ]`), keep it visible as work proceeds, tick each item off (`[x]`) in the next progress update after it is completed, and explicitly state what is being worked on now. Do not pre-check items, and do not only show a fully checked list at the end.
  - Verify: progress responses show the checklist evolving from unchecked to checked; each completed item is ticked in the update after completion; the final response has the fully checked list.

- no_scope_creep: never expand scope beyond what the user requested. Make only changes needed to fulfill the request; do not add adjacent features, cleanup, or speculative improvements. If broader work seems necessary, explain why and ask before proceeding.
  - Verify: a diff for a request contains only the changes that request needs; any extra change is absent or preceded by an explicit user request in the conversation.

- rules_are_contracts: read the named rules for a user-facing feature before changing it. Treat their requirements and `Verify:` checks as contracts; tests and implementation details verify those requirements but do not redefine them. If a proposed implementation conflicts with a rule, preserve the rule and find another implementation. Record regressions as regressions, naming the violated rule.
  - Verify: a plan names the rules it touches before code changes; an implementation that conflicts with a rule changes the implementation, not the rule; a regression is reported as a regression with the rule it violates named.

- read_before_change: read the relevant code and current Plex request traces before changing behavior.
  - Verify: a behavior change is preceded by reading the relevant code paths and the current client trace; the change cites what was read instead of guessing.

- match_log_to_client: match log sources to the client the user is currently using. If a needed trace requires the user to reproduce an action or switch clients, state the exact action and why before asking; never assume a stale client log represents the current behavior.
  - Verify: a diagnosis cites traces from the client under test; when a fresh trace is needed, the reply names the exact client and action to reproduce.

- regression_via_git: when investigating a regression, inspect Git history before changing behavior. Find the commit that introduced the failure and the last known-good behavior, compare their code and tests with current logs/traces, and preserve the previously working contract. Do not change tests merely to make a regression pass.
  - Verify: a regression fix names the commit that introduced the failure (from `git log`/`git blame`) and the last known-good behavior; the diff does not edit a previously passing test to make a failing one pass.

- protocol_isolation: each client protocol (Plex, Jellyfin, Audiobookshelf) is its own service on its own listener with its own route tree and DTOs. Never serve one protocol's routes or response shapes on another protocol's listener, and never branch Plex behavior on Jellyfin requests. Jellyfin support is additional, not a modification of the Plex surface.
  - Verify: the Plex listener serves only Plex routes and Plex response shapes; each other protocol has its own listener and route tree; a Jellyfin request never changes a Plex response.

- pms_docs_first: before implementing or changing any Plex API behavior, consult the official PMS API documentation at https://developer.plex.tv/pms and verify the operation, parameters, response formats, and status codes — check the official API for a solution rather than guessing from logs. Do not rely on request traces or assumptions in place of the documentation; where the documentation does not specify a detail or is unavailable, state that clearly and use current request traces plus reference implementations (https://github.com/debridmediamanager/rex, https://github.com/braedonsaunders/ether/, https://github.com/edde746/plezy) without presenting an inference as documented behavior. Validate client-visible behavior, including the full item menus, against Plex clients; do not infer parity from route tests alone.
  - Verify: a Plex API change cites the PMS operation, parameters, and status codes; where the docs are silent the reply says so and names the trace or reference implementation used; client-visible behavior, including item menus, is validated against a Plex client rather than route tests alone.

- plex_webhooks_reference: for Plex webhooks, also consult the official support article at https://support.plex.tv/articles/115002267687-webhooks/ and inspect current Plex client traces before implementation. Webhook destination management is account-level; verify the account API behavior against traces and a compatible implementation when the PMS API reference does not document it. Do not replace existing Plex webhook destinations with an unrelated local URL list.
  - Verify: webhook work cites the support article and current client traces; account-level destination behavior is verified against traces; existing destinations are preserved, not swapped for a local URL list.

- playback_core: playback is a core requirement: support direct play, direct stream/remux, and transcoding when a Plex client requires it, selecting the mode from client capabilities and media metadata — transcoding is never a blanket path. Preserve original-file serving and seeking when a client can play the source directly.
  - Verify: direct play, direct stream/remux, and transcode each work for a client that requests them; a directly playable source is served and seeked from the original file without re-encoding; a change that removes or degrades a mode is called out explicitly.

- portable_media_libs: prefer portable in-process Rust libraries for media work where practical. FFmpeg-backed libraries and bundled `ffmpeg`/`ffprobe` binaries are acceptable for now; Docker and other supported distributions must provide the versions Harbinger uses.
  - Verify: a new media dependency is an in-process Rust crate or the bundled `ffmpeg`/`ffprobe`; the Docker and distribution story provides the required version; no external service is made a hard dependency.

- cross_platform_decoding: keep platform support in mind when selecting media libraries and features. Do not make one operating system's hardware decoder mandatory.
  - Verify: a new decode or feature path has a fallback for the other supported platforms or documents its platform constraint; no hot path requires one OS's hardware decoder.

- no_request_storms: one page render, API request, or background pass must not fan out into hundreds of blocking operations or follow-up requests. Large libraries are the normal case. Batch database reads, cache or key per-request lookups instead of canonicalizing or reading files per item, return catalog data without waiting for a cold rebuild on hot paths, keep synchronous filesystem, FFmpeg, DNS, and network work off Tokio workers (`tokio::fs`/`tokio::process` or `spawn_blocking`), and bound concurrency for expensive work. Never make an unrelated endpoint (such as the dashboard metrics feed) wait on library-size work.
  - Verify: open a library with hundreds of items and confirm the page, the metrics feed, and unrelated pages stay responsive; confirm a cold restart stays responsive while catalog and artwork work runs in the background; profile a render to show it does not perform O(items) sidecar reads, per-item `canonicalize` calls, whole-catalog clones, or unbounded child requests.

- tests_for_behavior_changes: add or update tests for behavior changes, including success and failure paths. Keep the Plex endpoint inventory and route tests in sync with the official API documentation.
  - Verify: a behavior change ships with new or updated tests covering success and failure paths; after any route change the Plex endpoint inventory and route tests still match the official API documentation.

- protected_regressions_suite: treat `tests/unit/plex_regressions.rs` as an append-only protected suite. Never edit, reformat, rename, or remove an existing test or expectation there unless the user explicitly authorizes it. Add new cases only; ask before changing an existing case.
  - Verify: a diff leaves existing cases in `tests/unit/plex_regressions.rs` untouched (the file's diff shows only appended tests); any change to an existing case has explicit user authorization in the conversation.

- commit_only_when_asked: do not commit, tag, or push changes unless explicitly asked in the current message; never commit secrets or generated artifacts. An approval of an agent-authored proposal is not a request: if the agent proposes "work, committed separately" and the user replies "yes"/"ok", only the work is authorized — the commit still requires the user's own message to ask for it. Never bundle commit authorization into a work proposal.
  - Verify: `git log` shows no new commits in any session where the user did not ask to commit in the message that triggered the work; a "yes"/"ok"/"do it" replying to an agent proposal that mentions committing does not count as the ask; diffs contain no secrets or generated artifacts.

- commit_message_convention: when asked to commit, use the commit subject as a concise summary and carry the detail in the body — the subject is not a substitute for the body. For fixes and regressions the body must record the observed symptoms/errors, the root cause with relevant history or traces, what changed, regression coverage, and validation performed, specific enough that a future agent can find and understand the fix from `git log` without chat history.
  - Verify: a fix or regression commit's body contains symptoms, root cause, the change, coverage, and validation; the subject alone never carries that detail.

- version_tags: whenever the project version is bumped, create a Git tag for that version after the version bump commit, using the `v` prefix (for example, `v0.1.1`).
  - Verify: `git tag` shows a `v<version>` tag matching every version-bump commit.

## Definitions

These id terms have one meaning across the code and docs; do not use them interchangeably.

- internal media id: the persisted library-scoped media key `<library-section>-<sequence>` (for example `3-5`). It is a database and routing detail, the basis of the Plex rating key, and must never appear in a client-visible URL, JSON field, or DOM id.
- MID (media object id): the 7-character base62 `short_id` of an item's internal id. This is the one canonical item id: `/?id=<mid>`, `/api/artwork/media/<mid>/<kind>`, `/api/artwork/episode/<mid>`, `/web/stream?id=<mid>`, `data-media-id`, JSON `key`/`mediaId`/`cover`/`artwork`, card DOM ids, and the object directory name (`data/<shard>/<mid>` in config storage, `.hbgr/objects/<mid>` in media storage).
- Plex rating key: the numeric key Plex clients send (`plex_rating_key`), derived from the internal media id. It exists only on the Plex surface and never addresses a web or API URL.
- audiobook item id: an Audiobookshelf `li_<24 hex>` content id. It is internal; its MID is `short_id(item id)`, and the catalog resolves a MID back to the item.
- book id: already a MID (`short_id` of the book content key), so it is used directly in book URLs.

## @rules/
Named rules in `rules/*.md` are mandatory requirements, not suggestions.

- Each rule is one bullet formatted `name: requirement`. Rules added or changed from now on must also include an indented `Verify:` line describing the observable evidence that proves them; migrate older rules when touching them. Names are stable `snake_case` identifiers, unique across the whole `rules/` folder.
- Refer to a rule by its bare name inside its own file, and canonically from anywhere else as `@rules.<file>.<name>` using the file stem without `.md`. For example: `@rules.plex.skip_playback_modes`, `@rules.harbinger.spa`, `@rules.audiobookshelf.cover_precedence`.
- Before changing code, read every rule file that applies to the feature you are touching, and all relevant files when a change spans features. Not having read a rule is not an excuse for breaking it.
- Follow every applicable rule. If a rule conflicts with the request or with `AGENTS.md`, stop and ask instead of silently bypassing it.
- Refer to affected rules in plans, progress updates, and handoffs using the canonical form, for example `@rules.harbinger.spa`, `@rules.harbinger.dashboard_has_next`, `@rules.audiobookshelf.directory_structure`, `@rules.audiobookshelf.cover_precedence`. When the user names a rule, treat that name as the requirement and verify it before replying.
- Do not take a shortcut that a rule forbids just because it is simpler, such as forcing a full-page reload when `@rules.harbinger.spa` requires in-page navigation.
- If a rule is unclear, incomplete, or missing, ask before implementing, then add or update it under a `snake_case` name.
- If you find that a rule was violated, say so explicitly, correct the behavior, and add or strengthen a test or rule so it does not regress.
- Add new feature rules to the matching domain file in `rules/` under a `## section` heading, not to `AGENTS.md`. For example, skipping rules belong under `## skipping` in `rules/plex.md`. Do not create a standalone rule file for a single cross-cutting topic. Keep rule wording concrete enough to verify.

## Commands

- Build: `cargo build`
- Test: `cargo test` for the full suite.
- Dev server: the user runs the dev server with `just dev` — cargo-watch over `src`, `Cargo.toml`, `Cargo.lock`, `config/config.toml`, and `web`, with all output tee'd to `output.log`. Any edit to a watched path (including `web/` assets, which are embedded at compile time) rebuilds and restarts the server automatically, so the server briefly disappearing or restarting in `output.log` is expected behavior — do not treat it as a fault or try to "fix" it. Never start, stop, restart, or signal the dev server yourself. If your own `cargo build`/`cargo test` contends with a dev rebuild for the build lock, let the dev server finish first and re-run your check afterwards.
- After every code change, run an appropriate build, test, or lint check and inspect its complete output for errors and warnings; fix new diagnostics instead of overlooking them.
- Before every code handoff, run the full `cargo test` suite. If it cannot run or fails, report that clearly and do not claim verification is complete.
- Run: `cargo run`
- Do not send `SIGHUP` or other process signals to the running server.

## Structure

- `src/main.rs`: configuration, media/library state, Plex routes, shared media serving, playback, and the built-in web client.
- `src/plex_tls.rs`: Plex discovery, TLS, and HTTP/WebSocket serving.
- `README.md`: user-facing project overview, setup, connection, playback, and current limitations.
- `CHANGELOG.md`: features and fixes from release to releast. shouldn't mirror a git commit history

## Documentation and UI rules
- Keep `README.md` user-focused. Put detailed implementation notes, technical compatibility status, and technical reflections in commit messages and code comments.

- Update `README.md` only when preparing a requested commit. Do not update `CHANGELOG.md` unless explicitly requested.
- Dialog close controls must stay fixed at the dialog's top-right corner, have an accessible label and tooltip, and close on Escape.
