//! One in-process catalog cache for every library kind whose catalog is
//! derived from a folder scan plus sidecar reads rather than a persisted
//! inventory (books, audiobooks).
//!
//! Before this module, `src/books/catalog.rs` and `src/audiobookshelf/catalog.rs`
//! each carried a private, near-identical copy of the same policy: a
//! `CacheEntry { key, created, catalog, stale }`, a config-keyed lookup, a TTL,
//! stale-while-revalidate, a coalesced background refresh, a double-checked
//! build lock, and a bounded request budget. The copies drifted — a request
//! budget added to one was missing from the other, so one catalog kept blocking
//! requests on cold builds while the other did not.
//!
//! This is that one policy (@rules.harbinger.dry), and the single place that
//! enforces @rules.harbinger.interactive_priority: a request never waits out a
//! cold full-library scan. A fresh entry is served; a stale entry is served
//! immediately while a coalesced background rebuild runs; a cold entry waits at
//! most `budget` and then answers "still warming" while the build continues in
//! the background.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex,
};
use std::time::{Duration, Instant};

/// How long a cold request waits for a build before answering "still warming".
/// One budget for every derived catalog so the request-path contract cannot
/// drift between library kinds (@rules.harbinger.dry).
pub(crate) const REQUEST_BUDGET: Duration = Duration::from_millis(250);

struct Entry<T> {
    key: String,
    created: Instant,
    catalog: Arc<T>,
    /// Set by [`CatalogCache::invalidate`]: the catalog is known-stale (a scan,
    /// match, or edit changed the library) but is still served immediately while
    /// a background rebuild runs. Wiping the entry instead would leave a window
    /// where every request blocks on the in-flight build.
    stale: bool,
}

/// A stale-while-revalidate cache for one derived catalog.
///
/// `T` is the catalog type. The cache is created once and shared through an
/// `Arc`; the building blocks that spawn detached work clone the `Arc` so the
/// spawned task owns what it touches.
pub(crate) struct CatalogCache<T> {
    /// How long a stored entry stays fresh before a request must schedule a
    /// background rebuild and serve the stale copy.
    ttl: Duration,
    /// How long a cold request waits for its build's result before answering
    /// "still warming". Kept small so a request never blocks on a
    /// full-library scan.
    budget: Duration,
    entry: Mutex<Option<Entry<T>>>,
    /// One build lock per cache key. Builds for the same catalog serialize (a
    /// cold stampede builds once), while builds for different catalogs run in
    /// parallel — so one library's slow scan can never starve another
    /// library's refresh the way a single global lock would.
    key_locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// Invalidations advance this epoch so an older build cannot overwrite a
    /// newer invalidated entry when it finishes.
    epoch: AtomicU64,
}

impl<T> CatalogCache<T> {
    pub(crate) fn new(ttl: Duration, budget: Duration) -> Arc<Self> {
        Arc::new(Self {
            ttl,
            budget,
            entry: Mutex::new(None),
            key_locks: Mutex::new(HashMap::new()),
            epoch: AtomicU64::new(0),
        })
    }
}

impl<T: Send + Sync + 'static> CatalogCache<T> {
    /// `(catalog, needs_refresh)` for the entry matching `key`, if one exists.
    /// `needs_refresh` is true when the entry was invalidated or has aged past
    /// the TTL.
    pub(crate) fn lookup(&self, key: &str) -> Option<(Arc<T>, bool)> {
        let guard = self.entry.lock().ok()?;
        let entry = guard.as_ref()?;
        (entry.key == key).then(|| {
            (
                entry.catalog.clone(),
                entry.stale || entry.created.elapsed() >= self.ttl,
            )
        })
    }

    /// The fresh entry for `key`, without starting any work. For hot paths —
    /// artwork, dashboard counters — where waiting on a build would stall the
    /// request.
    pub(crate) fn fresh(&self, key: &str) -> Option<Arc<T>> {
        self.lookup(key)
            .and_then(|(catalog, needs_refresh)| (!needs_refresh).then_some(catalog))
    }

    pub(crate) fn store(&self, key: &str, catalog: Arc<T>) {
        if let Ok(mut slot) = self.entry.lock() {
            *slot = Some(Entry {
                key: key.to_owned(),
                created: Instant::now(),
                catalog,
                stale: false,
            });
        }
    }

    /// Mark the stored entry stale without dropping it, so the next request is
    /// served the old catalog immediately while a rebuild runs.
    pub(crate) fn invalidate(&self) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut slot) = self.entry.lock() {
            if let Some(entry) = slot.as_mut() {
                entry.stale = true;
            }
        }
    }

    /// Drop the entry entirely. Only fixtures and tests need this: production
    /// invalidation keeps the stale copy so no request ever blocks on the
    /// in-flight rebuild.
    #[cfg(test)]
    pub(crate) fn clear(&self) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut slot) = self.entry.lock() {
            *slot = None;
        }
    }

    /// Build under this key's lock with a double-checked fresh lookup, then
    /// store. The per-key lock serializes concurrent builds of the same
    /// catalog (a cold stampede builds once) while letting different catalogs
    /// build in parallel.
    async fn run_build<B, Fut>(&self, key: String, build: B) -> Arc<T>
    where
        B: FnOnce() -> Fut,
        Fut: Future<Output = Arc<T>>,
    {
        let key_lock = {
            let mut locks = self.key_locks.lock().unwrap_or_else(|e| e.into_inner());
            locks
                .entry(key.clone())
                .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
                .clone()
        };
        let _guard = key_lock.lock().await;
        if let Some((catalog, false)) = self.lookup(&key) {
            return catalog;
        }
        let epoch = self.epoch.load(Ordering::SeqCst);
        let catalog = build().await;
        if self.epoch.load(Ordering::SeqCst) == epoch {
            self.store(&key, catalog.clone());
        }
        catalog
    }

    /// Schedule a detached build for `key`. The per-key lock plus the
    /// double-check inside [`Self::run_build`] coalesce concurrent builds of
    /// the same catalog, so this is safe to call repeatedly; the task owns the
    /// result and the store, so a caller that stops waiting never orphans a
    /// half-built catalog.
    fn spawn_build<B, Fut>(self: Arc<Self>, key: String, build: B)
    where
        B: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = Arc<T>> + Send,
    {
        let cache = self.clone();
        tokio::spawn(async move {
            cache.run_build(key, build).await;
        });
    }

    /// Request path that must never block on a cold scan.
    ///
    /// Fresh → serve. Stale → serve the stale copy and schedule a background
    /// rebuild. Cold → schedule a build for this exact key and wait for its
    /// result at most `budget`; on timeout return `None` so the caller answers
    /// "still warming" (@rules.harbinger.interactive_priority). The cold build
    /// is never skipped by coalescing: a request must always have a build
    /// working toward its key, or its wait would depend on someone else's. The
    /// per-key lock and the double-check inside [`Self::run_build`] keep
    /// concurrent builds of the same catalog from duplicating work while letting
    /// different catalogs build in parallel, and the build task always stores
    /// its result even if this request stopped waiting, so the next request is
    /// warm.
    pub(crate) async fn serve<B, Fut>(self: Arc<Self>, key: String, build: B) -> Option<Arc<T>>
    where
        B: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = Arc<T>> + Send,
    {
        match self.lookup(&key) {
            Some((catalog, false)) => return Some(catalog),
            Some((catalog, true)) => {
                self.spawn_build(key, build);
                return Some(catalog);
            }
            None => {}
        }
        if self.budget.is_zero() {
            // Explicit "never wait" contract. Do not route this through
            // `timeout(ZERO, rx)`: a zero-duration sleep yields to the
            // scheduler at least once, the spawned build can land before the
            // re-poll, and the request would then serve a cold-catalog build
            // it promised never to wait for. Schedule the build and answer
            // cold now, deterministically.
            let cache = self.clone();
            tokio::spawn(async move {
                cache.run_build(key, build).await;
            });
            return None;
        }
        let (tx, rx) = tokio::sync::oneshot::channel();
        let cache = self.clone();
        tokio::spawn(async move {
            let catalog = cache.run_build(key, build).await;
            // The receiver may be gone (budget expired); the store inside
            // run_build already happened, so a late send is harmless.
            let _ = tx.send(catalog);
        });
        match tokio::time::timeout(self.budget, rx).await {
            Ok(Ok(catalog)) => Some(catalog),
            _ => None,
        }
    }

    /// Blocking build for prewarm, scan-driven refresh, and the many request
    /// paths that accept a stale-but-present catalog.
    ///
    /// Fresh → serve. Stale → serve the stale copy and schedule a coalesced
    /// background rebuild. Cold → build to completion (no budget), because these
    /// callers have already decided they will wait for a real catalog.
    pub(crate) async fn load<B, Fut>(self: Arc<Self>, key: String, build: B) -> Arc<T>
    where
        B: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = Arc<T>> + Send,
    {
        if let Some((catalog, false)) = self.lookup(&key) {
            return catalog;
        }
        if let Some((catalog, true)) = self.lookup(&key) {
            self.refresh_in_background(key, build);
            return catalog;
        }
        self.run_build(key, build).await
    }

    /// Detached rebuild for `key`. The per-key lock and the double-check in
    /// [`Self::run_build`] coalesce concurrent rebuilds of the same catalog.
    /// Used right after a user-initiated change (cover upload, match save,
    /// scan) so follow-up requests are not still served the stale catalog.
    pub(crate) fn refresh_in_background<B, Fut>(self: Arc<Self>, key: String, build: B)
    where
        B: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = Arc<T>> + Send,
    {
        self.spawn_build(key, build);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cache(budget_ms: u64) -> Arc<CatalogCache<u32>> {
        CatalogCache::new(Duration::from_secs(300), Duration::from_millis(budget_ms))
    }

    #[tokio::test]
    async fn fresh_entry_is_served_without_building() {
        let cache = cache(10);
        let key = "k".to_owned();
        cache.store(&key, Arc::new(7));
        // The build would be obvious if it ran: it returns a different value.
        let served = cache
            .clone()
            .serve(key.clone(), || std::future::ready(Arc::new(999u32)))
            .await;
        assert_eq!(served.map(|c| *c), Some(7));
    }

    #[tokio::test]
    async fn cold_entry_times_out_to_none_then_detached_build_stores() {
        let cache = cache(20);
        let key = "k".to_owned();
        let slow = || async {
            tokio::time::sleep(Duration::from_millis(120)).await;
            Arc::new(42u32)
        };
        let first = cache.clone().serve(key.clone(), slow).await;
        assert_eq!(first, None, "cold request must not wait out the build");
        // Give the detached rebuild time to finish and store.
        tokio::time::sleep(Duration::from_millis(200)).await;
        let second = cache.clone().serve(key.clone(), slow).await;
        assert_eq!(second.map(|c| *c), Some(42));
    }

    #[tokio::test]
    async fn invalidate_serves_stale_and_rebuilds_in_background() {
        let cache = cache(10);
        let key = "k".to_owned();
        cache.store(&key, Arc::new(1));
        cache.invalidate();
        let served = cache
            .clone()
            .serve(key.clone(), || std::future::ready(Arc::new(2u32)))
            .await;
        // Stale copy served immediately, not the rebuilt one.
        assert_eq!(served.map(|c| *c), Some(1));
        tokio::time::sleep(Duration::from_millis(50)).await;
        let after = cache.clone().serve(key.clone(), || std::future::ready(Arc::new(999u32))).await;
        assert_eq!(after.map(|c| *c), Some(2));
    }

    #[tokio::test]
    async fn invalidation_during_build_prevents_stale_store() {
        let cache = cache(10);
        let key = "k".to_owned();
        cache.store(&key, Arc::new(1));
        cache.invalidate();

        let started = Arc::new(tokio::sync::Notify::new());
        let release = Arc::new(tokio::sync::Notify::new());
        let build_started = started.clone();
        let build_release = release.clone();
        cache.clone().refresh_in_background(key.clone(), move || async move {
            build_started.notify_one();
            build_release.notified().await;
            Arc::new(2u32)
        });
        started.notified().await;

        // A newer invalidation lands while the first build is still reading.
        cache.invalidate();
        release.notify_one();
        tokio::time::sleep(Duration::from_millis(50)).await;

        let (catalog, needs_refresh) = cache.lookup(&key).expect("stale entry remains");
        assert_eq!(*catalog, 1, "the older build overwrote a newer invalidation");
        assert!(needs_refresh, "the invalidated entry must be rebuilt");
    }

    #[tokio::test]
    async fn load_builds_to_completion_on_cold() {
        let cache = cache(10);
        let key = "k".to_owned();
        let built = cache
            .clone()
            .load(key.clone(), || async { Arc::new(5u32) })
            .await;
        assert_eq!(*built, 5);
        // Second load hits the fresh entry without rebuilding.
        let again = cache
            .clone()
            .load(key, || std::future::ready(Arc::new(999u32)))
            .await;
        assert_eq!(*again, 5);
    }

    #[tokio::test]
    async fn mismatched_key_is_treated_as_cold() {
        let cache = cache(10);
        cache.store("other", Arc::new(1));
        let served = cache
            .clone()
            .serve("wanted".to_owned(), || std::future::ready(Arc::new(2u32)))
            .await;
        assert_eq!(served.map(|c| *c), Some(2));
    }

    #[tokio::test]
    async fn zero_budget_cold_returns_none_deterministically() {
        // A zero budget means "never wait": the cold path must return None even
        // though a build task was spawned, so an expensive catalog can never
        // stall the request (@rules.harbinger.interactive_priority).
        let cache: Arc<CatalogCache<u32>> = CatalogCache::new(Duration::from_secs(300), Duration::ZERO);
        let mut misses = 0;
        for _ in 0..200 {
            cache.clear();
            let served = cache
                .clone()
                .serve("k".to_owned(), || async {
                    tokio::task::yield_now().await;
                    Arc::new(1u32)
                })
                .await;
            if served.is_none() {
                misses += 1;
            }
        }
        assert_eq!(misses, 200, "zero budget must always answer cold as None");
    }

    #[tokio::test]
    async fn repro_refresh_after_invalidate_converges() {
        // Mimic the failing tests: seed an entry, invalidate it, schedule a
        // background refresh, then poll `load` until the rebuild lands. The
        // refresh must not be starved by coalescing.
        let cache = cache(10);
        let key = "k".to_owned();
        cache.store(&key, Arc::new(1u32));
        cache.invalidate();
        // A "scan" schedules the refresh.
        cache.clone().refresh_in_background(key.clone(), || async {
            tokio::task::yield_now().await;
            Arc::new(2u32)
        });
        let mut seen_fresh = false;
        for _ in 0..400 {
            let got = cache
                .clone()
                .load(key.clone(), || async { Arc::new(2u32) })
                .await;
            if *got == 2 {
                seen_fresh = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert!(seen_fresh, "refresh after invalidate never converged");
    }

    #[tokio::test]
    async fn repro_cross_key_starvation() {
        // Two keys share one cache. Key "slow" has a long build; key "fast"
        // is invalidated and polled. If a global build lock serializes both,
        // "fast" starves behind "slow" and never converges.
        let cache = cache(10);
        let slow = "slow".to_owned();
        let fast = "fast".to_owned();

        // Kick off a slow build for "slow" via serve (cold, holds the lock).
        let slow_cache = cache.clone();
        let slow_key = slow.clone();
        tokio::spawn(async move {
            let _ = slow_cache
                .serve(slow_key, || async {
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    Arc::new(100u32)
                })
                .await;
        });

        // Give the slow build a moment to grab the lock, then seed+invalidate
        // "fast" and poll it.
        tokio::time::sleep(Duration::from_millis(20)).await;
        cache.store(&fast, Arc::new(1u32));
        cache.invalidate();

        let mut converged = false;
        for _ in 0..200 {
            let got = cache
                .clone()
                .load(fast.clone(), || async { Arc::new(2u32) })
                .await;
            if *got == 2 {
                converged = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert!(converged, "fast key starved behind a slow key's build");
    }

    #[tokio::test]
    async fn clear_drops_the_entry() {
        let cache = cache(10);
        cache.store("k", Arc::new(1));
        cache.clear();
        let served = cache
            .clone()
            .serve("k".to_owned(), || std::future::ready(Arc::new(3u32)))
            .await;
        assert_eq!(served.map(|c| *c), Some(3));
    }
}