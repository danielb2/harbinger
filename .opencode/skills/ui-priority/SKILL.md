---
name: UI Priority
description: Protect web and Plex responsiveness when changing scans, metadata or artwork refresh, marker detection, dashboards, schedulers, or other background work that shares locks with request handlers.
---

# UI Priority

Use this skill whenever a change touches library scans, metadata or artwork
refresh, marker detection, dashboard progress, schedulers, shared caches, or any
background job that can contend with a web or Plex request.

The contract is `@rules.harbinger.interactive_priority`: **request paths return
fallbacks, background paths do the work, and shared locks never span slow I/O.**

## Audit before changing code

1. **Classify every touched path.** Is it a request handler or a background
   job? Mark where the two meet through locks, shared state, or sidecars.
2. **Find the long operations.** Search for:
   ```sh
   rg -n 'inventory_scan_lock|metadata_scan_lock|state\.db\.lock\(\)|inspect_media\(|Command::new|reqwest::Client|scan_library_metadata\(|scan_media\(' src
   ```
3. **Check request handlers for forbidden work:** full-library scans,
   `await` on scan locks, media inspection, FFmpeg, provider requests, and
   per-item fan-out. Missing data must return a placeholder, frame, or 404.
4. **Check lock lifetimes.** No `state.db` or `state.config` guard may span a
   file read/write, FFmpeg or provider call, or a loop that can grow with the
   library. Read what is needed, drop the guard, then do slow work.
5. **Check fan-out.** Per-card requests must not each start a library scan.
   Background refreshes need a cooldown or a single queued job.
6. **Check progress.** Indexing, metadata matching, technical details, and
   marker detection are separate phases. Do not leave one bar at 100% while a
   different phase is still running.

## Required patterns

- Use `try_lock` for opportunistic refresh from a request path. If the lock is
  busy, return the fallback and let the running job finish.
- Schedule refresh work with `tokio::spawn` after releasing request state.
  Coalesce it per library (or per group) with a cooldown.
- Serialize mutating scan pipelines with one dedicated lock instead of letting
  overlapping scans duplicate work.
- Put timeouts on provider requests, media inspection, and child processes.
- Batch database writes, collect sidecar changes in memory, drop the database
  guard, then flush each sidecar once.
- Bound background concurrency and lower CPU/FFmpeg priority. Do not let a
  background pass occupy every core or the blocking pool.
- Update dashboard phases and active-work entries around each stage.

## Verification

- Hold the relevant background lock and assert the request route still returns
  within a short timeout. The regression for this is
  `missing_artwork_does_not_wait_for_a_running_inventory_scan`.
- Run a library scan while loading the UI and confirm the log does not show
  repeated scan starts per artwork request or duplicate inspections of one file.
- Confirm scan phases advance through indexing, matching, technical details,
  and marker detection.
- Check that marker sidecar writes happen once per sidecar, after the database
  lock is released.
- Run `cargo fmt --check`, `cargo build`, `cargo test`, and `git diff --check`.

## Red flags

- `state.db.lock()` followed by `std::fs`, `tokio::fs`, `Command`, or `reqwest`.
- `lock().await` on a scan mutex inside an artwork, metadata, or page handler.
- A loop over `media_snapshot()` that starts a full scan or inspects every item.
- Several scans starting within seconds of each other in the logs.
- A progress bar at 100% while active work names a different stage.
- Marker code rewriting the same shared sidecar JSON once per episode.
