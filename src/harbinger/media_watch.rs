use super::{
    is_audiobook_library, is_book_library, is_hidden_path, queue_library_inventory_scan, AppState,
    ConfigLibrary,
};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::{mpsc, watch};
use tracing::warn;

// Match Audiobookshelf's watcher behavior: wait for a quiet period after a
// burst of events, then check that newly added files have stopped changing.
const DEBOUNCE: Duration = Duration::from_secs(10);
const STABILITY_INTERVAL: Duration = Duration::from_secs(3);
const STABILITY_ATTEMPTS: usize = 200;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum WatchEventKind {
    Added,
    Changed,
    Removed,
    Renamed,
    Stable,
    Error,
}

#[derive(Clone, Debug)]
struct WatchEvent {
    library: String,
    path: PathBuf,
    kind: WatchEventKind,
}

#[derive(Default, Debug)]
pub(crate) struct WatchSyncResult {
    pub(crate) added: HashSet<usize>,
    pub(crate) failed: HashSet<usize>,
    pub(crate) recovered: HashSet<usize>,
}

type WatchRoots = HashMap<PathBuf, HashMap<usize, String>>;

/// Owns the filesystem watcher and turns its events into the same inventory
/// queue used by manual and automatic scans. The scheduler reconciles roots
/// and retries failed watches; it does not need a routine full-library scan.
pub(crate) struct MediaWatch {
    watcher: Arc<Mutex<RecommendedWatcher>>,
    roots: Arc<Mutex<WatchRoots>>,
    failed_roots: Arc<Mutex<HashSet<PathBuf>>>,
    shutdown: watch::Sender<bool>,
}

impl MediaWatch {
    pub(crate) fn new(state: AppState) -> Self {
        Self::with_timing(state, DEBOUNCE, STABILITY_INTERVAL, STABILITY_ATTEMPTS)
    }

    pub(crate) fn with_timing(
        state: AppState,
        debounce: Duration,
        stability_interval: Duration,
        stability_attempts: usize,
    ) -> Self {
        let roots = Arc::new(Mutex::new(WatchRoots::new()));
        let failed_roots = Arc::new(Mutex::new(HashSet::new()));
        let files_being_added = Arc::new(Mutex::new(HashSet::new()));
        let (sender, receiver) = mpsc::unbounded_channel();
        let (shutdown, shutdown_receiver) = watch::channel(false);
        let callback_roots = roots.clone();
        let callback_sender = sender.clone();
        let watcher = RecommendedWatcher::new(
            move |result| match result {
                Ok(event) => handle_notify_event(event, &callback_roots, &callback_sender),
                Err(error) => {
                    warn!(%error, "filesystem watcher error");
                    let _ = callback_sender.send(WatchEvent {
                        library: String::new(),
                        path: PathBuf::new(),
                        kind: WatchEventKind::Error,
                    });
                }
            },
            notify::Config::default(),
        )
        .expect("could not initialize filesystem watcher");

        let event_state = state.clone();
        let event_files = files_being_added.clone();
        let event_sender = sender.clone();
        tokio::spawn(event_loop(
            event_state,
            receiver,
            event_sender,
            event_files,
            shutdown_receiver,
            debounce,
            stability_interval,
            stability_attempts,
        ));

        Self {
            watcher: Arc::new(Mutex::new(watcher)),
            roots,
            failed_roots,
            shutdown,
        }
    }

    /// Reconcile watched roots with the current configuration. Failures and
    /// recoveries are returned so the scheduler can retry only when needed.
    pub(crate) async fn sync_libraries(&self, libraries: &[ConfigLibrary]) -> WatchSyncResult {
        let mut desired = WatchRoots::new();
        let mut configured_roots = HashMap::<PathBuf, PathBuf>::new();
        let mut result = WatchSyncResult::default();

        for (library_id, library) in libraries
            .iter()
            .enumerate()
            .filter(|(_, library)| library.enabled && library.scan_enabled)
        {
            for folder in &library.folders {
                match tokio::fs::canonicalize(folder).await {
                    Ok(root) => {
                        desired
                            .entry(root.clone())
                            .or_default()
                            .insert(library_id, library.name.clone());
                        configured_roots.insert(root, folder.clone());
                    }
                    Err(error) => {
                        result.failed.insert(library_id);
                        if let Ok(mut failed) = self.failed_roots.lock() {
                            failed.insert(folder.clone());
                        }
                        warn!(
                            library = %library.name,
                            path = %folder.display(),
                            %error,
                            "could not watch library folder"
                        );
                    }
                }
            }
        }

        let current = self
            .roots
            .lock()
            .map(|roots| roots.clone())
            .unwrap_or_default();
        let to_unwatch = current
            .keys()
            .filter(|root| !desired.contains_key(*root))
            .cloned()
            .collect::<Vec<_>>();
        let to_watch = desired
            .keys()
            .filter(|root| !current.contains_key(*root))
            .cloned()
            .collect::<Vec<_>>();
        let watcher = self.watcher.clone();
        let errors = match tokio::task::spawn_blocking(move || {
            let mut watcher = watcher.lock().expect("filesystem watcher mutex poisoned");
            for root in to_unwatch {
                if let Err(error) = watcher.unwatch(&root) {
                    warn!(path = %root.display(), %error, "could not unwatch library folder");
                }
            }
            let mut errors = HashMap::new();
            for root in to_watch {
                if let Err(error) = watcher.watch(&root, RecursiveMode::Recursive) {
                    errors.insert(root, error.to_string());
                }
            }
            errors
        })
        .await
        {
            Ok(errors) => errors,
            Err(error) => {
                warn!(%error, "filesystem watcher update failed");
                result.failed.extend(0..libraries.len());
                return result;
            }
        };

        let mut next_roots = WatchRoots::new();
        let mut failed_roots = self
            .failed_roots
            .lock()
            .expect("failed roots mutex poisoned");
        for (root, libraries) in desired {
            let configured = configured_roots
                .get(&root)
                .cloned()
                .unwrap_or_else(|| root.clone());
            if let Some(error) = errors.get(&root) {
                for library_id in libraries.keys() {
                    result.failed.insert(*library_id);
                }
                failed_roots.insert(configured);
                warn!(path = %root.display(), %error, "could not watch library folder");
                continue;
            }
            next_roots.insert(root.clone(), libraries.clone());
            if let Some(current_libraries) = current.get(&root) {
                result.added.extend(
                    libraries
                        .keys()
                        .copied()
                        .filter(|library_id| !current_libraries.contains_key(library_id)),
                );
            } else {
                result.added.extend(libraries.keys().copied());
            }
            if failed_roots.remove(&configured) {
                result.recovered.extend(libraries.keys().copied());
            }
        }
        *self.roots.lock().expect("watched roots mutex poisoned") = next_roots;
        result
    }
}

impl Drop for MediaWatch {
    fn drop(&mut self) {
        let _ = self.shutdown.send(true);
    }
}

fn handle_notify_event(
    event: Event,
    roots: &Arc<Mutex<WatchRoots>>,
    sender: &mpsc::UnboundedSender<WatchEvent>,
) {
    if !matches!(
        event.kind,
        EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
    ) {
        return;
    }
    let kind = match event.kind {
        EventKind::Create(_) => WatchEventKind::Added,
        EventKind::Remove(_) => WatchEventKind::Removed,
        EventKind::Modify(notify::event::ModifyKind::Name(_)) => WatchEventKind::Renamed,
        _ => WatchEventKind::Changed,
    };
    let Ok(roots) = roots.lock() else {
        return;
    };
    for path in event.paths {
        if is_hidden_path(&path) {
            continue;
        }
        for (root, libraries) in roots.iter() {
            let event_path = if path.is_absolute() {
                path.clone()
            } else {
                root.join(&path)
            };
            if !event_path.starts_with(root) {
                continue;
            }
            for library in libraries.values() {
                let _ = sender.send(WatchEvent {
                    library: library.clone(),
                    path: event_path.clone(),
                    kind,
                });
            }
        }
    }
}

async fn event_loop(
    state: AppState,
    mut receiver: mpsc::UnboundedReceiver<WatchEvent>,
    sender: mpsc::UnboundedSender<WatchEvent>,
    files_being_added: Arc<Mutex<HashSet<(String, PathBuf)>>>,
    mut shutdown: watch::Receiver<bool>,
    debounce: Duration,
    stability_interval: Duration,
    stability_attempts: usize,
) {
    let mut pending = HashMap::<String, tokio::time::Instant>::new();
    loop {
        let next_deadline = pending.values().min().copied();
        tokio::select! {
            _ = shutdown.changed() => break,
            event = receiver.recv() => {
                let Some(event) = event else { break; };
                match event.kind {
                    WatchEventKind::Added => {
                        let file_key = (event.library.clone(), event.path.clone());
                        let should_wait = files_being_added
                            .lock()
                            .map(|mut files| files.insert(file_key))
                            .unwrap_or(false);
                        if should_wait {
                            tokio::spawn(wait_for_file_stable(
                                event.path,
                                event.library,
                                sender.clone(),
                                files_being_added.clone(),
                                shutdown.clone(),
                                stability_interval,
                                stability_attempts,
                            ));
                        }
                    }
                    WatchEventKind::Stable
                    | WatchEventKind::Changed
                    | WatchEventKind::Removed
                    | WatchEventKind::Renamed => {
                        let still_being_added = event.kind == WatchEventKind::Changed
                            && files_being_added
                                .lock()
                                .map(|files| files.contains(&(event.library.clone(), event.path.clone())))
                                .unwrap_or(false);
                        if !still_being_added {
                            pending
                                .entry(event.library)
                                .and_modify(|deadline| {
                                    *deadline = tokio::time::Instant::now() + debounce
                                })
                                .or_insert_with(|| tokio::time::Instant::now() + debounce);
                        }
                    }
                    WatchEventKind::Error => queue_all_libraries(&state).await,
                }
            }
            _ = async {
                if let Some(deadline) = next_deadline {
                    tokio::time::sleep_until(deadline).await;
                } else {
                    std::future::pending::<()>().await;
                }
            } => {
                let now = tokio::time::Instant::now();
                let due = pending
                    .iter()
                    .filter(|(_, deadline)| **deadline <= now)
                    .map(|(library, _)| library.clone())
                    .collect::<Vec<_>>();
                for library in due {
                    pending.remove(&library);
                    queue_library_by_name(&state, &library).await;
                }
            }
        }
    }
}

async fn wait_for_file_stable(
    path: PathBuf,
    library: String,
    sender: mpsc::UnboundedSender<WatchEvent>,
    files_being_added: Arc<Mutex<HashSet<(String, PathBuf)>>>,
    mut shutdown: watch::Receiver<bool>,
    stability_interval: Duration,
    stability_attempts: usize,
) {
    let file_key = (library.clone(), path.clone());
    let mut last_mtime = 0_u64;
    for _ in 0..stability_attempts {
        let metadata = match tokio::fs::metadata(&path).await {
            Ok(metadata) => metadata,
            Err(_) => {
                if let Ok(mut files) = files_being_added.lock() {
                    files.remove(&file_key);
                }
                return;
            }
        };
        let mtime = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|duration| duration.as_millis() as u64)
            .unwrap_or_default();
        if mtime == last_mtime && last_mtime != 0 {
            if let Ok(mut files) = files_being_added.lock() {
                files.remove(&file_key);
            }
            let _ = sender.send(WatchEvent {
                library,
                path,
                kind: WatchEventKind::Stable,
            });
            return;
        }
        last_mtime = mtime;
        tokio::select! {
            _ = shutdown.changed() => return,
            _ = tokio::time::sleep(stability_interval) => {}
        }
    }
    if let Ok(mut files) = files_being_added.lock() {
        files.remove(&file_key);
    }
    warn!(path = %path.display(), "timed out waiting for file to stabilize");
    let _ = sender.send(WatchEvent {
        library,
        path,
        kind: WatchEventKind::Stable,
    });
}

async fn queue_library_by_name(state: &AppState, library_name: &str) {
    let library = state.config.lock().ok().and_then(|config| {
        config
            .libraries
            .iter()
            .enumerate()
            .find(|(_, library)| {
                library.name == library_name && library.enabled && library.scan_enabled
            })
            .map(|(library_id, library)| (library_id, library.clone()))
    });
    if let Some((library_id, library)) = library {
        queue_library_inventory_scan(
            state.clone(),
            library_id,
            false,
            is_audiobook_library(&library.kind) || is_book_library(&library.kind),
            false,
        );
    }
}

async fn queue_all_libraries(state: &AppState) {
    let libraries = state
        .config
        .lock()
        .map(|config| config.libraries.clone())
        .unwrap_or_default();
    for (library_id, library) in libraries.iter().enumerate() {
        if !library.enabled || !library.scan_enabled {
            continue;
        }
        queue_library_inventory_scan(
            state.clone(),
            library_id,
            false,
            is_audiobook_library(&library.kind) || is_book_library(&library.kind),
            false,
        );
    }
}
