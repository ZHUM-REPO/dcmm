//! DCMM updating itself: the part with side effects.
//!
//! * In the background (shortly after start, then every few hours) the signed
//!   version file is fetched. A newer version's installer is downloaded,
//!   checked and kept in `<data>/updates`.
//! * At the next start, before the window is created, the installer is run
//!   silently; it replaces the program and starts it again.
//!
//! The rules (signature, checksum, where files may come from, when to give
//! up) are in `dcmm_core::selfupdate`. Only a copy that was installed with
//! the setup program on Windows installs updates; every other copy just says
//! that a newer version exists.

use crate::services::net::with_proxy;
use dcmm_core::proxy::Proxy;
use dcmm_core::selfupdate::{self, Manifest, Pending, StartAction, Version};
use dcmm_core::util;
use futures_util::StreamExt;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, RwLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager as _};
use tokio::io::AsyncWriteExt;

use crate::state::{lock, AppState};

pub const EVENT_APP_UPDATE: &str = "app-update";

/// First check after start; the UI and the mod update check go first.
const FIRST_CHECK_AFTER: Duration = Duration::from_secs(20);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const UPDATES_DIR: &str = "updates";

const USER_AGENT: &str = concat!("DCMM/", env!("CARGO_PKG_VERSION"), " (self-update)");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    /// Not checked yet in this run.
    Idle,
    Checking,
    UpToDate,
    /// A newer version exists; this copy does not install it by itself.
    Available,
    Downloading,
    /// Downloaded and verified; installed at the next start.
    Ready,
    Failed,
}

/// What the UI shows about DCMM's own updates.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    pub current: String,
    /// This copy installs updates by itself.
    pub can_install: bool,
    /// Why it does not, in words for the user.
    pub cannot_install_reason: Option<String>,
    pub phase: Phase,
    /// The newest version known.
    pub version: Option<String>,
    pub notes: Option<String>,
    pub error: Option<String>,
    pub checked_at: Option<i64>,
    /// Set once per run when this start finished an update ("0.2.0").
    pub updated_from: Option<String>,
    /// Set when a downloaded update had to be dropped at start.
    pub start_problem: Option<String>,
}

pub struct Updater {
    status: Mutex<UpdateStatus>,
    /// Replaced when the proxy settings change.
    client: RwLock<reqwest::Client>,
    dir: PathBuf,
    busy: AtomicBool,
}

/// How this copy of the program was put on the machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallKind {
    /// Installed by the setup program: updates are installed.
    Installed,
    /// Anything else, with the reason shown to the user.
    Other(String),
}

impl InstallKind {
    pub fn can_install(&self) -> bool {
        matches!(self, InstallKind::Installed)
    }
}

/// Decides whether this copy may run an installer over itself.
pub fn install_kind(portable: bool) -> InstallKind {
    if portable {
        return InstallKind::Other(
            "This is a portable copy (a dcmm-data folder lies next to the program), so new versions are announced but not installed."
                .into(),
        );
    }
    installed_by_setup()
}

#[cfg(windows)]
fn installed_by_setup() -> InstallKind {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let other = |why: &str| {
        InstallKind::Other(format!(
            "This copy was not installed with the DCMM setup program ({why}), so new versions are announced but not installed."
        ))
    };
    let Ok(exe) = std::env::current_exe() else {
        return other("its own location is unknown");
    };
    let Some(exe_dir) = exe.parent() else {
        return other("its own location is unknown");
    };
    // Written by the setup program (packaging/windows/installer.nsi).
    let registered: String = match RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey("Software\\DCMM")
        .and_then(|key| key.get_value("InstallDir"))
    {
        Ok(dir) => dir,
        Err(_) => return other("no installation is registered"),
    };
    let same = util::real_path(Path::new(&registered))
        .to_string_lossy()
        .eq_ignore_ascii_case(&util::real_path(exe_dir).to_string_lossy());
    if same {
        InstallKind::Installed
    } else {
        log::debug!(
            "selfupdate: registered installation {registered:?} is not this copy ({})",
            exe_dir.display()
        );
        other("the registered installation is another copy")
    }
}

#[cfg(not(windows))]
fn installed_by_setup() -> InstallKind {
    InstallKind::Other("Updates install themselves on Windows only; here a new version is announced.".into())
}

/// Starts the installer so that it survives this process: silent, in update
/// mode (it waits for DCMM to close, keeps the shortcuts as they are and
/// starts DCMM again).
#[cfg(windows)]
fn launch_installer(installer: &Path) -> std::io::Result<()> {
    use std::os::windows::process::CommandExt;
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
    std::process::Command::new(installer)
        .args(["/S", "/UPDATE"])
        .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
        .spawn()
        .map(|child| log::info!("selfupdate: installer started (process {})", child.id()))
}

#[cfg(not(windows))]
fn launch_installer(installer: &Path) -> std::io::Result<()> {
    Err(std::io::Error::other(format!(
        "{} can only be run on Windows",
        installer.display()
    )))
}

/// What the start-up check found; the caller exits when `exit` is set.
#[derive(Debug, Default)]
pub struct StartOutcome {
    /// The installer is running: leave so it can replace the program.
    pub exit: bool,
    pub updated_from: Option<String>,
    pub problem: Option<String>,
}

/// Runs before the window exists. Installs a waiting update, or tidies up
/// after one.
pub fn at_start(data_dir: &Path, kind: &InstallKind, enabled: bool) -> StartOutcome {
    let dir = data_dir.join(UPDATES_DIR);
    let current = env!("CARGO_PKG_VERSION");
    if !enabled || !kind.can_install() {
        // Nothing is installed by this copy, but a finished update is still
        // worth reporting and leftovers must not pile up.
        let outcome = match Pending::load(&dir) {
            Ok(Some(pending)) => match (Version::parse(current), Version::parse(&pending.version)) {
                (Some(running), Some(target)) if running >= target && !pending.from_version.is_empty() => StartOutcome {
                    updated_from: Some(pending.from_version),
                    ..StartOutcome::default()
                },
                _ => StartOutcome::default(),
            },
            _ => StartOutcome::default(),
        };
        if dir.is_dir() {
            log::info!(
                "selfupdate: clearing {} ({})",
                dir.display(),
                if enabled { "this copy does not install updates" } else { "automatic updates are off" }
            );
            if let Err(e) = selfupdate::clear(&dir) {
                log::warn!("selfupdate: could not clear {}: {e}", dir.display());
            }
        }
        return outcome;
    }
    match selfupdate::on_start(&dir, current, selfupdate::PUBLIC_KEY) {
        StartAction::Nothing => StartOutcome::default(),
        StartAction::Finished { version, from_version } => {
            log::info!("selfupdate: update to {version} finished");
            StartOutcome {
                updated_from: (!from_version.is_empty()).then_some(from_version),
                ..StartOutcome::default()
            }
        }
        StartAction::GaveUp { version, reason } => StartOutcome {
            problem: Some(format!("DCMM {version} could not be installed: {reason}")),
            ..StartOutcome::default()
        },
        StartAction::Install { version, installer } => {
            log::info!("selfupdate: installing {version} from {}", installer.display());
            match launch_installer(&installer) {
                Ok(()) => StartOutcome {
                    exit: true,
                    ..StartOutcome::default()
                },
                Err(e) => {
                    // The attempt is counted; after the limit the download is dropped.
                    log::error!("selfupdate: could not start {}: {e}", installer.display());
                    StartOutcome {
                        problem: Some(format!("DCMM {version} could not be installed: the installer did not start ({e})")),
                        ..StartOutcome::default()
                    }
                }
            }
        }
    }
}

impl Updater {
    fn build(proxy: &Proxy, password: Option<&str>) -> Result<reqwest::Client, reqwest::Error> {
        // No redirects at all: the version file and the installer are served
        // directly, and nothing may send the updater to another host.
        let builder = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(12))
            .read_timeout(Duration::from_secs(45))
            .redirect(reqwest::redirect::Policy::none());
        with_proxy(builder, proxy, password)?.build()
    }

    /// Requests from now on use this proxy.
    pub fn set_proxy(&self, proxy: &Proxy, password: Option<&str>) -> Result<(), reqwest::Error> {
        let client = Self::build(proxy, password)?;
        *self.client.write().unwrap_or_else(|e| e.into_inner()) = client;
        Ok(())
    }

    pub fn new(data_dir: &Path, kind: &InstallKind, start: &StartOutcome, proxy: &Proxy, password: Option<&str>) -> Result<Updater, reqwest::Error> {
        let client = Self::build(proxy, password)?;
        let (can_install, reason) = match kind {
            InstallKind::Installed => (true, None),
            InstallKind::Other(reason) => (false, Some(reason.clone())),
        };
        Ok(Updater {
            status: Mutex::new(UpdateStatus {
                current: env!("CARGO_PKG_VERSION").to_string(),
                can_install,
                cannot_install_reason: reason,
                phase: Phase::Idle,
                version: None,
                notes: None,
                error: None,
                checked_at: None,
                updated_from: start.updated_from.clone(),
                start_problem: start.problem.clone(),
            }),
            client: RwLock::new(client),
            dir: data_dir.join(UPDATES_DIR),
            busy: AtomicBool::new(false),
        })
    }

    pub fn status(&self) -> UpdateStatus {
        self.status.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    fn set(&self, app: &AppHandle, change: impl FnOnce(&mut UpdateStatus)) {
        let snapshot = {
            let mut status = self.status.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            change(&mut status);
            status.clone()
        };
        if let Err(e) = app.emit(EVENT_APP_UPDATE, &snapshot) {
            log::warn!("selfupdate: could not tell the window about the update state: {e}");
        }
    }

    fn fail(&self, app: &AppHandle, message: String) {
        log::warn!("selfupdate: {message}");
        self.set(app, |s| {
            s.phase = Phase::Failed;
            s.error = Some(message);
            s.checked_at = Some(util::now_unix());
        });
    }

    async fn get(&self, url: &str) -> Result<reqwest::Response, String> {
        if dcmm_core::gamebanana::https_host(url).as_deref() != Some(selfupdate::UPDATE_HOST) {
            return Err(format!("blocked request to {url}"));
        }
        let client = self.client.read().unwrap_or_else(|e| e.into_inner()).clone();
        let response = client.get(url).send().await.map_err(|e| {
            if e.is_timeout() {
                "the update server took too long to answer".to_string()
            } else if e.is_connect() {
                "the update server could not be reached; check your internet connection".to_string()
            } else {
                format!("the request to the update server failed ({e})")
            }
        })?;
        let status = response.status();
        if status.is_success() {
            Ok(response)
        } else if status.is_redirection() {
            Err("the update server redirected elsewhere; that is not allowed".into())
        } else if status.as_u16() == 404 {
            Err("no version has been published yet (HTTP 404)".into())
        } else {
            Err(format!("the update server answered with HTTP {}", status.as_u16()))
        }
    }

    async fn fetch_manifest(&self) -> Result<(Manifest, Version), String> {
        let response = self.get(selfupdate::MANIFEST_URL).await?;
        if response.content_length().is_some_and(|n| n > selfupdate::MAX_MANIFEST_BYTES as u64) {
            return Err("the version file is unexpectedly large".into());
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|e| format!("the version file could not be downloaded ({e})"))?;
        let manifest = Manifest::parse(&bytes).map_err(|e| e.to_string())?;
        let version = manifest.verify(selfupdate::PUBLIC_KEY).map_err(|e| e.to_string())?;
        Ok((manifest, version))
    }

    /// Downloads the installer next to its final name, checks it, then moves
    /// it into place and records it as pending.
    async fn download(&self, manifest: &Manifest, version: &Version) -> Result<(), String> {
        let pending = Pending::from_manifest(manifest, version);
        let target = pending.installer_path(&self.dir);
        let part = target.with_extension("exe.part");
        tokio::fs::create_dir_all(&self.dir)
            .await
            .map_err(|e| format!("could not create {} ({e})", self.dir.display()))?;
        let response = self.get(&manifest.installer.url).await?;
        let expected = manifest.installer.size;
        let mut file = tokio::fs::File::create(&part)
            .await
            .map_err(|e| format!("could not create {} ({e})", part.display()))?;
        let mut received = 0u64;
        let mut stream = response.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let chunk = chunk.map_err(|e| format!("the download was interrupted ({e})"))?;
            received += chunk.len() as u64;
            if received > expected {
                drop(file);
                let _ = tokio::fs::remove_file(&part).await;
                return Err(format!("the server sent more than the announced {expected} bytes"));
            }
            file.write_all(&chunk)
                .await
                .map_err(|e| format!("could not write {} ({e})", part.display()))?;
        }
        file.sync_all()
            .await
            .map_err(|e| format!("could not finish {} ({e})", part.display()))?;
        drop(file);

        let dir = self.dir.clone();
        let (check_part, check_target) = (part.clone(), target.clone());
        let record = pending.clone();
        tokio::task::spawn_blocking(move || -> Result<(), String> {
            let checked = selfupdate::check_file(&check_part, &record.sha256, record.size);
            if let Err(e) = checked {
                let _ = std::fs::remove_file(&check_part);
                return Err(e.to_string());
            }
            util::remove_file_if_exists(&check_target).map_err(|e| e.to_string())?;
            std::fs::rename(&check_part, &check_target)
                .map_err(|e| format!("could not move the download into place ({e})"))?;
            record.save(&dir).map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| format!("the download check stopped unexpectedly ({e})"))?
    }

    /// Whether this exact version is already downloaded and intact.
    fn already_downloaded(&self, manifest: &Manifest, version: &Version) -> bool {
        match Pending::load(&self.dir) {
            Ok(Some(pending)) => {
                pending.version == version.to_string()
                    && pending.sha256 == manifest.installer.sha256
                    && pending.attempts < selfupdate::MAX_INSTALL_ATTEMPTS
                    && pending.verify(&self.dir, selfupdate::PUBLIC_KEY).is_ok()
            }
            _ => false,
        }
    }

    /// One full round: look for a newer version and, where this copy installs
    /// updates, fetch it. Rounds never overlap.
    pub async fn check(&self, app: &AppHandle, download: bool) {
        if self.busy.swap(true, Ordering::SeqCst) {
            log::debug!("selfupdate: a check is already running");
            return;
        }
        self.round(app, download).await;
        self.busy.store(false, Ordering::SeqCst);
    }

    async fn round(&self, app: &AppHandle, download: bool) {
        let current = env!("CARGO_PKG_VERSION");
        log::info!("selfupdate: checking for a version newer than {current}");
        self.set(app, |s| {
            s.phase = Phase::Checking;
            s.error = None;
        });
        let (manifest, version) = match self.fetch_manifest().await {
            Ok(found) => found,
            Err(message) => return self.fail(app, format!("check failed: {message}")),
        };
        let Some(running) = Version::parse(current) else {
            return self.fail(app, format!("the running version {current:?} is unreadable"));
        };
        if version <= running {
            log::info!("selfupdate: {running} is up to date (published: {version})");
            return self.set(app, |s| {
                s.phase = Phase::UpToDate;
                s.version = Some(version.to_string());
                s.notes = None;
                s.checked_at = Some(util::now_unix());
            });
        }
        log::info!("selfupdate: version {version} is available");
        let notes = (!manifest.notes.trim().is_empty()).then(|| manifest.notes.trim().to_string());
        let can_install = self.status().can_install;
        if !(can_install && download) && !force_download() {
            return self.set(app, |s| {
                s.phase = Phase::Available;
                s.version = Some(version.to_string());
                s.notes = notes;
                s.checked_at = Some(util::now_unix());
            });
        }
        if !self.already_downloaded(&manifest, &version) {
            self.set(app, |s| {
                s.phase = Phase::Downloading;
                s.version = Some(version.to_string());
                s.notes = notes.clone();
            });
            let started = std::time::Instant::now();
            if let Err(message) = self.download(&manifest, &version).await {
                return self.fail(app, format!("download of {version} failed: {message}"));
            }
            log::info!(
                "selfupdate: {} downloaded and verified ({} bytes in {} ms); it is installed at the next start",
                manifest.installer.name,
                manifest.installer.size,
                started.elapsed().as_millis()
            );
        } else {
            log::info!("selfupdate: {version} is already downloaded");
        }
        self.set(app, |s| {
            s.phase = Phase::Ready;
            s.version = Some(version.to_string());
            s.notes = notes;
            s.checked_at = Some(util::now_unix());
        });
    }

    /// "Restart and install now": the same step the next start would take.
    pub fn install_now(&self, app: &AppHandle) -> Result<(), String> {
        if !self.status().can_install {
            return Err("This copy of DCMM does not install updates by itself.".into());
        }
        let data_dir = self.dir.parent().map(Path::to_path_buf).unwrap_or_default();
        let outcome = at_start(&data_dir, &InstallKind::Installed, true);
        if outcome.exit {
            log::info!("selfupdate: closing so the installer can replace the program");
            app.exit(0);
            return Ok(());
        }
        Err(outcome
            .problem
            .unwrap_or_else(|| "No downloaded update is waiting.".into()))
    }
}

/// Debug builds only: `DCMM_UPDATE_FORCE_DOWNLOAD=1` makes a copy that cannot
/// install (a Linux build, a portable copy) still download and verify, so the
/// whole path up to the installer can be exercised.
fn force_download() -> bool {
    cfg!(debug_assertions) && std::env::var_os("DCMM_UPDATE_FORCE_DOWNLOAD").is_some_and(|v| v == "1")
}

/// Checks in the background for as long as the program runs.
pub fn spawn_background(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_CHECK_AFTER).await;
        loop {
            let state = app.state::<AppState>();
            let enabled = lock(&state.manager).settings().auto_update_app;
            if enabled {
                state.updater.check(&app, true).await;
            } else {
                log::debug!("selfupdate: automatic updates are off; no check");
            }
            tokio::time::sleep(CHECK_EVERY).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_portable_copy_never_installs() {
        let kind = install_kind(true);
        assert!(!kind.can_install());
        assert!(matches!(kind, InstallKind::Other(ref why) if why.contains("portable")));
    }

    #[test]
    fn a_copy_that_does_not_install_only_tidies_up() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(UPDATES_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("DCMM-9.9.9-setup.exe.part"), b"half").unwrap();
        let outcome = at_start(tmp.path(), &InstallKind::Other("test".into()), true);
        assert!(!outcome.exit);
        assert!(outcome.problem.is_none());
        assert!(!dir.exists());
        // Switched off: the same, even for an installed copy.
        std::fs::create_dir_all(&dir).unwrap();
        let outcome = at_start(tmp.path(), &InstallKind::Installed, false);
        assert!(!outcome.exit);
        assert!(!dir.exists());
    }

    /// Talks to the real update location: fetches the published version
    /// file, downloads the installer and checks that the next start of an
    /// older version would install it. Run by hand:
    /// `cargo test -p dcmm live_update -- --ignored --nocapture`.
    #[tokio::test]
    #[ignore = "needs the network and a published release"]
    async fn live_update_round_against_the_published_release() {
        let tmp = tempfile::tempdir().unwrap();
        let kind = InstallKind::Other("test".into());
        let updater = Updater::new(tmp.path(), &kind, &StartOutcome::default(), &Proxy::default(), None).unwrap();
        let (manifest, version) = updater.fetch_manifest().await.expect("the version file is fetched and verified");
        println!("published: {version} ({} bytes)", manifest.installer.size);
        updater.download(&manifest, &version).await.expect("the installer is downloaded and verified");
        assert!(updater.already_downloaded(&manifest, &version));
        let dir = tmp.path().join(UPDATES_DIR);
        let action = selfupdate::on_start(&dir, "0.0.1", selfupdate::PUBLIC_KEY);
        assert!(
            matches!(action, StartAction::Install { ref installer, .. } if installer.is_file()),
            "an older version should install it: {action:?}"
        );
        // A second round finds it already there.
        assert!(updater.already_downloaded(&manifest, &version));
    }

    #[test]
    fn an_installed_copy_with_nothing_waiting_starts_normally() {
        let tmp = tempfile::tempdir().unwrap();
        let outcome = at_start(tmp.path(), &InstallKind::Installed, true);
        assert!(!outcome.exit && outcome.problem.is_none() && outcome.updated_from.is_none());
    }
}
