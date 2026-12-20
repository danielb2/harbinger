//! Self-upgrade: check GitHub releases, download the platform binary, verify
//! its published checksum, stage it beside the running executable, replace the
//! installed binary atomically, and re-exec the new image in place.
//!
//! The update itself is never automatic. The server only *suggests* it: the
//! web UI shows a topbar pill, and the MCP tool needs an operator-approved
//! confirmation token. Installation always runs through the same code path.
//!
//! On Unix the restart is `execve` (via `CommandExt::exec`): the new binary
//! replaces the process image, the PID and controlling terminal stay, and no
//! supervisor is involved. Windows cannot replace a running `.exe`, so the old
//! binary is renamed aside, the new one moved into place, a fresh process
//! spawned, and the old process exits (see `restart_process`).
//!
//! Application state needs no serialization across the exec: everything
//! durable lives in `config/config.toml` and `state.sqlite` (WAL, crash-safe),
//! and in-memory caches (media inventory, catalogs, scan progress) are rebuilt
//! at startup. The only upgrade state on disk is the staged download, which is
//! removed on failure and swept at startup. The previous binary is kept as a
//! hard link (`<exe>.previous`) for recovery where the filesystem allows it.

use crate::harbinger::AppState;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};
use tracing::{info, warn};

pub(crate) const RELEASES_API: &str =
    "https://api.github.com/repos/danielb2/harbinger/releases/latest";
pub(crate) const RELEASES_PAGE: &str = "https://github.com/danielb2/harbinger/releases";

/// The background checker runs this often. Updates are a suggestion, not a
/// priority, so a slow cadence keeps GitHub's anonymous rate limit irrelevant.
const CHECK_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
/// Delay the first check so a cold start is never competing with a network
/// round-trip (@rules.harbinger.interactive_priority).
const STARTUP_DELAY: Duration = Duration::from_secs(45);
/// Give the HTTP response that reported "restarting" time to leave the socket.
const RESTART_DELAY: Duration = Duration::from_millis(750);
/// A manual/MCP check reuses a result this fresh instead of calling GitHub again.
const CHECK_THROTTLE: Duration = Duration::from_secs(60);
const NOTES_LIMIT: usize = 4000;
const STAGING_PREFIX: &str = ".harbinger-upgrade-";

// ---------------------------------------------------------------------------
// Versions
// ---------------------------------------------------------------------------

/// Release tags are plain `vMAJOR.MINOR.PATCH`; compare numerically, never as
/// strings (`0.10.0` is newer than `0.9.9`). A pre-release suffix is ignored:
/// this project does not publish pre-releases.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct Version {
    major: u64,
    minor: u64,
    patch: u64,
}

impl Version {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let core = text
            .trim()
            .trim_start_matches(['v', 'V'])
            .split(['-', '+'])
            .next()?;
        let mut parts = core.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let patch = parts.next()?.parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
        })
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

fn current_version() -> Option<Version> {
    Version::parse(env!("CARGO_PKG_VERSION"))
}

fn is_newer(current: Option<Version>, latest: Version) -> bool {
    current.is_none_or(|current| latest > current)
}

// ---------------------------------------------------------------------------
// Release lookup
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

#[derive(Clone, Debug)]
pub(crate) struct LatestRelease {
    tag: String,
    version: Version,
    page_url: String,
    notes: String,
    asset_name: Option<String>,
    download_url: Option<String>,
    checksum_url: Option<String>,
    size: u64,
}

/// The release asset suffix for the platform this build runs on. `None` means
/// no binary is published for it, and the installer refuses rather than
/// downloading something that cannot run.
fn platform_name() -> Option<&'static str> {
    if cfg!(all(
        target_os = "linux",
        target_arch = "x86_64",
        target_env = "musl"
    )) {
        Some("linux-x86_64-musl")
    } else if cfg!(all(
        target_os = "linux",
        target_arch = "aarch64",
        target_env = "musl"
    )) {
        Some("linux-aarch64-musl")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("linux-x86_64")
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        Some("linux-aarch64")
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("macos-aarch64")
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some("macos-x86_64")
    } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some("windows-x86_64")
    } else {
        None
    }
}

fn binary_suffix() -> &'static str {
    if cfg!(target_os = "windows") {
        ".exe"
    } else {
        ""
    }
}

/// The published raw-binary asset name for a release tag, for example
/// `harbinger-v0.9.1-macos-aarch64`.
fn asset_name(tag: &str) -> Option<String> {
    platform_name().map(|platform| format!("harbinger-{tag}-{platform}{}", binary_suffix()))
}

fn truncate_notes(notes: String) -> String {
    if notes.chars().count() <= NOTES_LIMIT {
        return notes;
    }
    let mut truncated = notes.chars().take(NOTES_LIMIT).collect::<String>();
    truncated.push_str("\n…");
    truncated
}

impl LatestRelease {
    /// Turn the API payload into the facts the installer needs, matching this
    /// platform's binary and checksum assets by name.
    fn from_github_release(release: GithubRelease) -> Result<Self, String> {
        let version = Version::parse(&release.tag_name).ok_or_else(|| {
            format!(
                "GitHub release tag {:?} is not a version.",
                release.tag_name
            )
        })?;
        let asset_name = asset_name(&release.tag_name);
        let asset = asset_name
            .as_ref()
            .and_then(|name| release.assets.iter().find(|asset| &asset.name == name));
        let checksum_name = asset_name.as_ref().map(|name| format!("{name}.sha256"));
        let checksum = checksum_name.and_then(|name| {
            release
                .assets
                .iter()
                .find(|asset| asset.name == name)
                .map(|asset| asset.browser_download_url.clone())
        });
        Ok(Self {
            tag: release.tag_name,
            version,
            page_url: if release.html_url.is_empty() {
                RELEASES_PAGE.to_owned()
            } else {
                release.html_url
            },
            notes: truncate_notes(release.body.unwrap_or_default()),
            download_url: asset.map(|asset| asset.browser_download_url.clone()),
            size: asset.map(|asset| asset.size).unwrap_or(0),
            asset_name,
            checksum_url: checksum,
        })
    }
}

fn http_client() -> reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT
        .get_or_init(|| {
            crate::http::client_builder()
                .user_agent(format!("harbinger/{}", env!("CARGO_PKG_VERSION")))
                .timeout(Duration::from_secs(60))
                .build()
                .unwrap_or_else(|_| crate::http::client())
        })
        .clone()
}

/// The release lookup endpoint. `HARBINGER_UPDATE_API` points it at a local
/// fixture (a static `releases/latest` JSON plus binary and checksum files) so
/// the download → verify → replace → exec path can be exercised without
/// publishing a GitHub release.
fn releases_api_url() -> String {
    std::env::var("HARBINGER_UPDATE_API").unwrap_or_else(|_| RELEASES_API.to_owned())
}

async fn fetch_latest(client: &reqwest::Client) -> Result<LatestRelease, String> {
    let response = client
        .get(releases_api_url())
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .send()
        .await
        .map_err(|error| format!("Could not reach GitHub: {error}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(match status.as_u16() {
            403 | 429 => "GitHub rate-limited the update check; try again later.".to_owned(),
            404 => "No Harbinger release was found on GitHub.".to_owned(),
            _ => format!("GitHub answered HTTP {status} for the release lookup."),
        });
    }
    let release = response
        .json::<GithubRelease>()
        .await
        .map_err(|error| format!("Could not read the GitHub release: {error}"))?;
    LatestRelease::from_github_release(release)
}

// ---------------------------------------------------------------------------
// Update state
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum InstallState {
    #[default]
    Idle,
    Downloading,
    Installing,
    Restarting,
    Failed(String),
}

impl InstallState {
    fn label(&self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Downloading => "downloading",
            Self::Installing => "installing",
            Self::Restarting => "restarting",
            Self::Failed(_) => "failed",
        }
    }

    fn error(&self) -> Option<&str> {
        match self {
            Self::Failed(error) => Some(error),
            _ => None,
        }
    }

    fn in_progress(&self) -> bool {
        matches!(
            self,
            Self::Downloading | Self::Installing | Self::Restarting
        )
    }
}

#[derive(Clone, Debug, Default)]
struct UpdateSnapshot {
    checked_at: Option<i64>,
    error: Option<String>,
    latest: Option<LatestRelease>,
    install: InstallState,
    downloaded_bytes: u64,
    total_bytes: u64,
}

/// The process-wide update state. A lock is held only long enough to read or
/// patch a small struct; no await happens under it.
#[derive(Debug, Default)]
pub(crate) struct UpdateManager {
    inner: Mutex<UpdateSnapshot>,
}

impl UpdateManager {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn snapshot(&self) -> UpdateSnapshot {
        self.inner
            .lock()
            .map(|snapshot| snapshot.clone())
            .unwrap_or_default()
    }

    fn set(&self, update: impl FnOnce(&mut UpdateSnapshot)) {
        if let Ok(mut snapshot) = self.inner.lock() {
            update(&mut snapshot);
        }
    }

    /// Test seam: pretend a check found `version`. The download URL is
    /// deliberately caller-supplied so a test never depends on GitHub.
    #[cfg(test)]
    pub(crate) fn seed_for_test(&self, version: &str, download_url: &str) {
        let Some(version) = Version::parse(version) else {
            return;
        };
        let tag = format!("v{version}");
        self.set(|snapshot| {
            snapshot.checked_at = Some(crate::clock::now_seconds());
            snapshot.latest = Some(LatestRelease {
                tag: tag.clone(),
                version,
                page_url: RELEASES_PAGE.to_owned(),
                notes: "Test release notes.".to_owned(),
                asset_name: asset_name(&tag),
                download_url: Some(download_url.to_owned()),
                checksum_url: Some(format!("{download_url}.sha256")),
                size: 1,
            });
        });
    }
}

/// Why this build cannot install its own update, or `Ok(())` when it can.
/// Development builds, containers, and unsupported architectures get a plain
/// reason instead of a download that would be lost or would not run.
pub(crate) fn upgrade_support() -> Result<(), String> {
    if cfg!(debug_assertions) {
        return Err(
            "Development builds do not self-upgrade. Install a release build to use this."
                .to_owned(),
        );
    }
    if std::env::var_os("HARBINGER_NO_SELF_UPDATE")
        .is_some_and(|value| !value.is_empty() && value != "0")
    {
        return Err("Self-update is disabled by HARBINGER_NO_SELF_UPDATE.".to_owned());
    }
    if Path::new("/.dockerenv").exists() || Path::new("/run/.containerenv").exists() {
        return Err(
            "This server runs in a container. Update the image and recreate the container instead."
                .to_owned(),
        );
    }
    if platform_name().is_none() {
        return Err(format!(
            "No release binary is published for {} {}.",
            std::env::consts::OS,
            std::env::consts::ARCH
        ));
    }
    Ok(())
}

pub(crate) fn status_value(state: &AppState) -> Value {
    let snapshot = state.updates.snapshot();
    let available = snapshot
        .latest
        .as_ref()
        .is_some_and(|latest| is_newer(current_version(), latest.version));
    let support = upgrade_support();
    json!({
        "currentVersion": env!("CARGO_PKG_VERSION"),
        "available": available,
        "latestVersion": snapshot.latest.as_ref().map(|latest| latest.version.to_string()),
        "latestTag": snapshot.latest.as_ref().map(|latest| latest.tag.clone()),
        "releaseUrl": snapshot.latest.as_ref().map(|latest| latest.page_url.clone()),
        "notes": snapshot.latest.as_ref().map(|latest| latest.notes.clone()),
        "asset": snapshot.latest.as_ref().and_then(|latest| latest.asset_name.clone()),
        "publishedBytes": snapshot.latest.as_ref().map(|latest| latest.size).unwrap_or(0),
        "checkedAt": snapshot.checked_at,
        "error": snapshot.error,
        "canSelfUpgrade": support.is_ok(),
        "selfUpgradeReason": support.err(),
        "install": {
            "state": snapshot.install.label(),
            "downloadedBytes": snapshot.downloaded_bytes,
            "totalBytes": snapshot.total_bytes,
            "error": snapshot.install.error(),
        },
    })
}

// ---------------------------------------------------------------------------
// Checking
// ---------------------------------------------------------------------------

/// Refresh the cached release state. Network and parsing failures are recorded
/// for the UI; they never abort the server or clear a previously found update.
pub(crate) async fn check(state: &AppState) {
    let checked_at = crate::clock::now_seconds();
    match fetch_latest(&http_client()).await {
        Ok(latest) => {
            if is_newer(current_version(), latest.version) {
                info!(version = %latest.version, "a newer Harbinger release is available");
            }
            state.updates.set(|snapshot| {
                snapshot.checked_at = Some(checked_at);
                snapshot.error = None;
                snapshot.latest = Some(latest);
            });
        }
        Err(error) => {
            warn!(%error, "update check failed");
            state.updates.set(|snapshot| {
                snapshot.checked_at = Some(checked_at);
                snapshot.error = Some(error);
            });
        }
    }
}

/// Check unless a check completed within the throttle window. Manual and MCP
/// checks share it so an agent retrying cannot hammer GitHub.
pub(crate) async fn check_throttled(state: &AppState) {
    let now = crate::clock::now_seconds();
    let recent = state
        .updates
        .snapshot()
        .checked_at
        .is_some_and(|checked_at| now.saturating_sub(checked_at) < CHECK_THROTTLE.as_secs() as i64);
    if !recent {
        check(state).await;
    }
}

/// Background checker. The first pass is delayed so startup stays fast; every
/// later pass is six hours apart.
pub(crate) async fn run_checker(state: AppState) {
    tokio::time::sleep(STARTUP_DELAY).await;
    loop {
        check(&state).await;
        tokio::time::sleep(CHECK_INTERVAL).await;
    }
}

// ---------------------------------------------------------------------------
// Installing
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct UpgradeJob {
    version: Version,
    download_url: String,
    checksum_url: String,
    total_bytes: u64,
}

/// Begin an approved upgrade. This only records intent and spawns the download,
/// so the HTTP/MCP answer returns before a large transfer starts.
pub(crate) fn start_install(state: &AppState) -> Result<Value, String> {
    upgrade_support()?;
    // Check and claim the install in one lock so two concurrent approvals
    // cannot start two downloads.
    let job = {
        let mut snapshot = state
            .updates
            .inner
            .lock()
            .map_err(|_| "Server is busy; try again.".to_owned())?;
        let Some(latest) = snapshot.latest.clone() else {
            return Err("No update has been checked yet. Check for updates first.".to_owned());
        };
        if !is_newer(current_version(), latest.version) {
            return Err("Harbinger is already up to date.".to_owned());
        }
        if snapshot.install.in_progress() {
            return Err("An update is already in progress.".to_owned());
        }
        let (Some(download_url), Some(checksum_url)) =
            (latest.download_url.clone(), latest.checksum_url.clone())
        else {
            return Err(format!(
                "The {} release does not publish a binary for this platform yet.",
                latest.tag
            ));
        };
        snapshot.install = InstallState::Downloading;
        snapshot.downloaded_bytes = 0;
        snapshot.total_bytes = latest.size;
        UpgradeJob {
            version: latest.version,
            download_url,
            checksum_url,
            total_bytes: latest.size,
        }
    };
    let version = job.version.to_string();
    let task_state = state.clone();
    tokio::spawn(async move {
        run_install(task_state, job).await;
    });
    Ok(json!({
        "accepted": true,
        "version": version,
        "restarting": true,
    }))
}

async fn run_install(state: AppState, job: UpgradeJob) {
    match install(&state, &job).await {
        Ok(()) => {
            info!(version = %job.version, "update installed; restarting into the new binary");
            state
                .updates
                .set(|snapshot| snapshot.install = InstallState::Restarting);
            tokio::spawn(async move {
                tokio::time::sleep(RESTART_DELAY).await;
                // `restart_process` only returns when the process could not be
                // replaced (for example `exec` was denied); the old image is
                // still serving requests, so record the failure instead of
                // pretending the upgrade completed.
                if let Err(error) = crate::harbinger::restart_process() {
                    let message = format!(
                        "The update was installed but the server could not restart: {error}. Restart it to run the new version."
                    );
                    warn!(%error, "self-upgrade restart failed");
                    state
                        .updates
                        .set(|snapshot| snapshot.install = InstallState::Failed(message));
                }
            });
        }
        Err(error) => {
            warn!(%error, "self-upgrade failed");
            state
                .updates
                .set(|snapshot| snapshot.install = InstallState::Failed(error));
        }
    }
}

async fn install(state: &AppState, job: &UpgradeJob) -> Result<(), String> {
    let executable = std::env::current_exe()
        .map_err(|error| format!("Could not locate the running binary: {error}"))?;
    let directory = executable
        .parent()
        .ok_or_else(|| "The running binary has no parent directory.".to_owned())?
        .to_path_buf();
    // Staging beside the executable guarantees the final rename cannot cross a
    // filesystem boundary (and therefore stays atomic).
    let staged = directory.join(format!("{STAGING_PREFIX}{}.bin", uuid::Uuid::new_v4()));
    let actual = match download_to(state, job, &staged).await {
        Ok(hash) => hash,
        Err(error) => {
            let _ = tokio::fs::remove_file(&staged).await;
            return Err(error);
        }
    };
    let expected = match fetch_checksum(&job.checksum_url).await {
        Ok(expected) => expected,
        Err(error) => {
            let _ = tokio::fs::remove_file(&staged).await;
            return Err(error);
        }
    };
    if !actual.eq_ignore_ascii_case(&expected) {
        let _ = tokio::fs::remove_file(&staged).await;
        return Err(
            "The downloaded binary failed checksum verification. Nothing was installed.".to_owned(),
        );
    }
    state
        .updates
        .set(|snapshot| snapshot.install = InstallState::Installing);
    stage_and_replace(&staged, &executable)
}

async fn download_to(state: &AppState, job: &UpgradeJob, path: &Path) -> Result<String, String> {
    use tokio::io::AsyncWriteExt;

    let mut response = http_client()
        .get(&job.download_url)
        .send()
        .await
        .map_err(|error| format!("Could not download the update: {error}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!(
            "GitHub answered HTTP {status} for the update download."
        ));
    }
    let total = response.content_length().unwrap_or(job.total_bytes);
    state.updates.set(|snapshot| {
        snapshot.total_bytes = total;
        snapshot.downloaded_bytes = 0;
    });
    let mut file = tokio::fs::File::create(path)
        .await
        .map_err(|error| format!("Could not stage the update next to the binary: {error}"))?;
    let mut hasher = Sha256::new();
    let mut downloaded = 0u64;
    loop {
        let chunk = response
            .chunk()
            .await
            .map_err(|error| format!("The update download was interrupted: {error}"))?;
        let Some(chunk) = chunk else {
            break;
        };
        hasher.update(&chunk);
        file.write_all(&chunk)
            .await
            .map_err(|error| format!("Could not write the staged update: {error}"))?;
        downloaded += chunk.len() as u64;
        state
            .updates
            .set(|snapshot| snapshot.downloaded_bytes = downloaded);
    }
    file.flush()
        .await
        .map_err(|error| format!("Could not finish the staged update: {error}"))?;
    file.sync_all()
        .await
        .map_err(|error| format!("Could not flush the staged update to disk: {error}"))?;
    Ok(format!("{:x}", hasher.finalize()))
}

async fn fetch_checksum(url: &str) -> Result<String, String> {
    let response = http_client()
        .get(url)
        .send()
        .await
        .map_err(|error| format!("Could not download the release checksum: {error}"))?;
    let status = response.status();
    if !status.is_success() {
        return Err(format!(
            "GitHub answered HTTP {status} for the release checksum."
        ));
    }
    let text = response
        .text()
        .await
        .map_err(|error| format!("Could not read the release checksum: {error}"))?;
    parse_checksum(&text)
        .ok_or_else(|| "The release checksum file is malformed. Nothing was installed.".to_owned())
}

/// `shasum -a 256` writes `<hex>  <name>`; accept just the hex token too.
fn parse_checksum(text: &str) -> Option<String> {
    let expected = text.split_whitespace().next()?;
    if expected.len() != 64
        || !expected
            .chars()
            .all(|character| character.is_ascii_hexdigit())
    {
        return None;
    }
    Some(expected.to_ascii_lowercase())
}

fn previous_path(executable: &Path) -> PathBuf {
    let mut name = executable.file_name().unwrap_or_default().to_os_string();
    name.push(".previous");
    executable.with_file_name(name)
}

/// Keep the old image reachable at `<exe>.previous` without spending a second
/// copy of the binary: a hard link shares the inode that the running process
/// already has open. Best effort — some filesystems (and Windows) refuse it.
#[cfg(unix)]
fn keep_previous(executable: &Path) {
    let previous = previous_path(executable);
    let _ = std::fs::remove_file(&previous);
    if let Err(error) = std::fs::hard_link(executable, &previous) {
        tracing::debug!(%error, "could not keep the previous binary for recovery");
    }
}

#[cfg(unix)]
fn stage_and_replace(staged: &Path, executable: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;

    std::fs::set_permissions(staged, std::fs::Permissions::from_mode(0o755))
        .map_err(|error| format!("Could not mark the staged update executable: {error}"))?;
    keep_previous(executable);
    // Replacing a running executable this way is safe on Unix: the process
    // keeps its open inode, and the rename is atomic for every new exec.
    std::fs::rename(staged, executable).map_err(|error| {
        let _ = std::fs::remove_file(staged);
        format!("Could not replace the installed binary: {error}")
    })?;
    Ok(())
}

/// Windows cannot replace (or delete) a running image, but it can rename it.
/// Move the old file aside, put the staged binary in place, and on failure put
/// the old one back so the installation stays usable.
#[cfg(not(unix))]
fn stage_and_replace(staged: &Path, executable: &Path) -> Result<(), String> {
    let previous = previous_path(executable);
    let _ = std::fs::remove_file(&previous);
    std::fs::rename(executable, &previous).map_err(|error| {
        let _ = std::fs::remove_file(staged);
        format!("Could not move the running binary aside: {error}")
    })?;
    if let Err(error) = std::fs::rename(staged, executable) {
        let _ = std::fs::rename(&previous, executable);
        let _ = std::fs::remove_file(staged);
        return Err(format!("Could not put the new binary in place: {error}"));
    }
    Ok(())
}

/// Remove half-written downloads left by an interrupted upgrade. Runs at
/// startup; only files this module created are touched.
pub(crate) fn cleanup_stale_staging() {
    let Ok(executable) = std::env::current_exe() else {
        return;
    };
    let Some(directory) = executable.parent() else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if name.starts_with(STAGING_PREFIX) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_numerically_not_lexically() {
        assert!(Version::parse("0.10.0") > Version::parse("0.9.9"));
        assert!(Version::parse("v1.0.0") > Version::parse("0.99.99"));
        assert_eq!(Version::parse("v0.9.0"), Version::parse("0.9.0"));
        assert_eq!(Version::parse("1.2.3-rc.1"), Version::parse("1.2.3"));
    }

    #[test]
    fn version_parser_rejects_non_versions() {
        assert_eq!(Version::parse("latest"), None);
        assert_eq!(Version::parse("0.9"), None);
        assert_eq!(Version::parse("0.9.0.1"), None);
        assert_eq!(Version::parse("v0.9.x"), None);
    }

    #[test]
    fn update_available_only_when_latest_is_newer() {
        let current = Version::parse(env!("CARGO_PKG_VERSION"));
        assert!(!is_newer(
            current,
            current.expect("the crate version parses")
        ));
        assert!(is_newer(
            current,
            Version::parse("999.0.0").expect("test version parses")
        ));
    }

    #[test]
    fn asset_name_matches_the_release_workflow() {
        let Some(name) = asset_name("v1.2.3") else {
            // Some development hosts (for example BSD) have no published
            // binary; there is nothing to assert about asset naming there.
            return;
        };
        assert!(name.starts_with("harbinger-v1.2.3-"), "{name}");
        assert!(name.ends_with(binary_suffix()), "{name}");
    }

    #[test]
    fn release_matches_the_platform_assets() {
        let Some(name) = asset_name("v9.9.9") else {
            return;
        };
        let release = GithubRelease {
            tag_name: "v9.9.9".to_owned(),
            html_url: "https://example.invalid/release".to_owned(),
            body: Some("notes".to_owned()),
            assets: vec![
                GithubAsset {
                    name: name.clone(),
                    browser_download_url: "https://example.invalid/bin".to_owned(),
                    size: 42,
                },
                GithubAsset {
                    name: format!("{name}.sha256"),
                    browser_download_url: "https://example.invalid/bin.sha256".to_owned(),
                    size: 65,
                },
                GithubAsset {
                    name: "harbinger-v9.9.9-some-other-platform".to_owned(),
                    browser_download_url: "https://example.invalid/other".to_owned(),
                    size: 7,
                },
            ],
        };
        let latest = LatestRelease::from_github_release(release).expect("the tag parses");
        assert_eq!(latest.version.to_string(), "9.9.9");
        assert_eq!(
            latest.download_url.as_deref(),
            Some("https://example.invalid/bin")
        );
        assert_eq!(
            latest.checksum_url.as_deref(),
            Some("https://example.invalid/bin.sha256")
        );
        assert_eq!(latest.size, 42);
    }

    #[test]
    fn a_release_without_this_platform_reports_no_download() {
        let release = GithubRelease {
            tag_name: "v9.9.9".to_owned(),
            html_url: String::new(),
            body: None,
            assets: vec![GithubAsset {
                name: "harbinger-v9.9.9-unknown-platform".to_owned(),
                browser_download_url: "https://example.invalid/other".to_owned(),
                size: 7,
            }],
        };
        let latest = LatestRelease::from_github_release(release).expect("the tag parses");
        assert!(latest.download_url.is_none());
        assert!(latest.checksum_url.is_none());
        assert_eq!(latest.page_url, RELEASES_PAGE);
    }

    #[test]
    fn checksums_accept_shasum_output_and_bare_hex() {
        let hash = "a".repeat(64);
        assert_eq!(parse_checksum(&hash), Some(hash.clone()));
        assert_eq!(
            parse_checksum(&format!("{hash}  harbinger-v0.9.1-linux-x86_64")),
            Some(hash.clone())
        );
        assert_eq!(
            parse_checksum(&format!("{}  file\n", hash.to_uppercase())),
            Some(hash)
        );
        assert_eq!(parse_checksum("not-a-hash"), None);
    }

    #[test]
    fn development_builds_never_install_their_own_update() {
        assert!(upgrade_support().is_err());
    }
}
