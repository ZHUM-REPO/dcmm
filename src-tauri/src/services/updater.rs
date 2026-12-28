//! DCMM updating itself: the part with side effects.
//!
//! * In the background (shortly after start, then every few hours) the signed
//!   version file of the chosen channel is fetched: Stable or Experimental. A newer
//!   version's installer is downloaded, checked and kept in `<data>/updates`.
//! * At the next start, before the window is created, the installer is run
//!   silently; it replaces the program and starts it again.
//!
//! The rules (signature, checksum, where files may come from, when to give
//! up) are in `dcmm_core::selfupdate`. Only a copy that was installed with
//! the setup program on Windows installs updates; every other copy just says
//! that a newer version exists.

use crate::services::net::with_proxy;
use dcmm_core::proxy::Proxy;
use dcmm_core::selfupdate::{self, Channel, Manifest, Pending, StartAction, Version};
use dcmm_core::util;
use futures_util::StreamExt;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, RwLock};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager as _};
use tokio::io::AsyncWriteExt;

use crate::state::{ask, lock, AppState};

pub const EVENT_APP_UPDATE: &str = "app-update";
/// DCMM learned where its own small server is, or that there is none any more.
const EVENT_SERVER: &str = "commons://server";

// When DCMM looks for a new version of itself, as its player wants it: when
// DCMM is opened, when Deadlock is opened, when Deadlock is closed and when
// DCMM is closed. There is no timer. (And whenever it is asked to, in
// Settings, or when another channel is chosen.)

/// After DCMM was opened: the window comes first.
const AFTER_OPENING: Duration = Duration::from_secs(2);
/// How long closing DCMM may take, with its window gone already. Enough for a
/// slow connection to fetch an installer.
const CLOSING_MAX: Duration = Duration::from_secs(120);
const UPDATES_DIR: &str = "updates";

/// The version file does not exist.
const NOTHING_THERE: &str = "no version has been published yet (HTTP 404)";

const USER_AGENT: &str = concat!("DCMM/", env!("DCMM_VERSION"), " (self-update)");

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
    /// The channel the last check looked at.
    pub channel: Channel,
    /// This copy installs updates by itself.
    pub can_install: bool,
    /// Why it does not, in words for the user.
    pub cannot_install_reason: Option<String>,
    pub phase: Phase,
    /// The newest version of the channel; with `UpToDate` it can be older
    /// than the running one (Stable), or missing (nothing is Stable yet).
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
    /// The window was closed, and DCMM ends once the last look is done.
    closing: AtomicBool,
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

/// Whether the update in this folder is newer than the running version.
fn waits_for(dir: &Path, current: &str) -> bool {
    matches!(Pending::load(dir), Ok(Some(pending)) if pending.target() > Version::parse(current))
}

/// Runs before the window exists. Installs a waiting update, or tidies up
/// after one. A start that brings a link or a mod file (`errand`) leaves the
/// update for the next one: the installer could not hand them on.
pub fn at_start(data_dir: &Path, kind: &InstallKind, enabled: bool, channel: Channel, errand: bool) -> StartOutcome {
    let dir = data_dir.join(UPDATES_DIR);
    let current = env!("DCMM_VERSION");
    if !enabled || !kind.can_install() {
        // Nothing is installed by this copy, but a finished update is still
        // worth reporting and leftovers must not pile up.
        let outcome = match Pending::load(&dir) {
            Ok(Some(pending)) => match (Version::parse(current), pending.target()) {
                (Some(running), Some(target)) if running >= target => StartOutcome { updated_from: pending.came_from(), ..StartOutcome::default() },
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
    if errand && waits_for(&dir, current) {
        log::info!("selfupdate: an update waits for the next start; this one was for a link or a file");
        return StartOutcome::default();
    }
    match selfupdate::on_start(&dir, current, selfupdate::PUBLIC_KEY, channel) {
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
                current: env!("DCMM_VERSION").to_string(),
                channel: Channel::default(),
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
            closing: AtomicBool::new(false),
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
            } else if crate::services::net::is_tls(&e) {
                "the secure connection to the update server failed; is this PC's date right?".to_string()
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
            Err(NOTHING_THERE.into())
        } else {
            Err(format!("the update server answered with HTTP {}", status.as_u16()))
        }
    }

    async fn fetch_manifest(&self, channel: Channel) -> Result<(Manifest, Version), String> {
        let response = self.get(channel.url()).await?;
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
    async fn download(&self, manifest: &Manifest, version: &Version, channel: Channel) -> Result<(), String> {
        let pending = Pending::from_manifest(manifest, version, channel);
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
                crate::services::discard_file(&part).await;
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
                util::discard_file(&check_part);
                return Err(e.to_string());
            }
            util::remove_file_if_exists(&check_target).map_err(|e| e.to_string())?;
            util::patiently(|| std::fs::rename(&check_part, &check_target))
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

    /// Looks for a newer version in the chosen channel and, where this copy
    /// installs updates, fetches it. Checks never overlap; when another
    /// channel is chosen during one, it is looked at as well.
    pub async fn check(&self, app: &AppHandle, download: bool) {
        loop {
            if self.busy.swap(true, Ordering::SeqCst) {
                log::debug!("selfupdate: a check is already running");
                return;
            }
            let channel = chosen_channel(app).await;
            self.round(app, download, channel).await;
            self.busy.store(false, Ordering::SeqCst);
            // Whoever changes the channel from now on starts a check of their own.
            if chosen_channel(app).await == channel {
                return;
            }
        }
    }

    /// Waits for a check that is running, or makes one.
    async fn check_through(&self, app: &AppHandle) {
        if !self.busy.load(Ordering::SeqCst) {
            return self.check(app, true).await;
        }
        while self.busy.load(Ordering::SeqCst) {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// The version file also says where DCMM's own small server is.
    fn learn_server(app: &AppHandle, manifest: &Manifest) {
        let learned = match manifest.server(selfupdate::PUBLIC_KEY) {
            Ok(None) => return,
            Ok(Some(url)) => app.state::<AppState>().commons.learn_address(&url).map_err(|e| e.message),
            Err(e) => Err(e.to_string()),
        };
        match learned {
            Ok(false) => {}
            Ok(true) => {
                if let Err(e) = app.emit(EVENT_SERVER, ()) {
                    log::warn!("the window was not told where DCMM's server is: {e}");
                }
            }
            Err(e) => log::warn!("selfupdate: where DCMM's server is was not taken over: {e}"),
        }
    }

    async fn round(&self, app: &AppHandle, download: bool, channel: Channel) {
        let current = env!("DCMM_VERSION");
        log::info!("selfupdate: checking {channel} for a version newer than {current}");
        selfupdate::drop_foreign(&self.dir, channel);
        // A version that is downloaded goes on being offered while DCMM looks
        // for a newer one, and also when that fails.
        let before = self.status();
        let waits = before.phase == Phase::Ready && before.channel == channel;
        if !waits {
            self.set(app, |s| {
                if s.channel != channel {
                    s.version = None;
                    s.notes = None;
                }
                s.channel = channel;
                s.phase = Phase::Checking;
                s.error = None;
            });
        }
        let (manifest, version) = match self.fetch_manifest(channel).await {
            Ok(found) => found,
            Err(message) if waits => {
                return log::warn!("selfupdate: check failed: {message}; {} still waits for a restart", before.version.unwrap_or_default());
            }
            Err(message) if channel == Channel::Stable && message == NOTHING_THERE => {
                log::info!("selfupdate: no version is Stable yet");
                return self.set(app, |s| {
                    s.phase = Phase::UpToDate;
                    s.version = None;
                    s.notes = None;
                    s.checked_at = Some(util::now_unix());
                });
            }
            Err(message) => return self.fail(app, format!("check failed: {message}")),
        };
        Self::learn_server(app, &manifest);
        let Some(running) = Version::parse(current) else {
            return self.fail(app, format!("the running version {current:?} is unreadable"));
        };
        if version <= running {
            log::info!("selfupdate: {running} is up to date (newest in {channel}: {version})");
            return self.set(app, |s| {
                s.phase = Phase::UpToDate;
                s.version = Some(version.to_string());
                s.notes = None;
                s.checked_at = Some(util::now_unix());
            });
        }
        log::info!("selfupdate: version {version} is available in {channel}");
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
            if let Err(message) = self.download(&manifest, &version, channel).await {
                if waits {
                    log::warn!("selfupdate: download of {version} failed: {message}; {} still waits for a restart", before.version.as_deref().unwrap_or("the one before"));
                    return self.set(app, |s| *s = before);
                }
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
    /// Waits for the library.
    pub fn install_now(&self, app: &AppHandle) -> Result<(), String> {
        if !self.status().can_install {
            return Err("This copy of DCMM does not install updates by itself.".into());
        }
        let data_dir = self.dir.parent().map(Path::to_path_buf).unwrap_or_default();
        let outcome = at_start(&data_dir, &InstallKind::Installed, true, lock(&app.state::<AppState>().manager).settings().update_channel, false);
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

/// The channel in the settings.
async fn chosen_channel(app: &AppHandle) -> Channel {
    ask(&app.state::<AppState>().manager, |m| m.settings().update_channel).await.unwrap_or_default()
}

/// Looks for a new version because of `why`, unless automatic updates are off.
pub fn look(app: &AppHandle, why: &str) {
    let (app, why) = (app.clone(), why.to_string());
    tauri::async_runtime::spawn(async move {
        if wanted(&app).await {
            log::info!("selfupdate: {why}");
            app.state::<AppState>().updater.check(&app, true).await;
        } else {
            log::debug!("selfupdate: {why}, but automatic updates are off");
        }
    });
}

/// Whether automatic updates are on. The manager can be busy for a moment.
async fn wanted(app: &AppHandle) -> bool {
    ask(&app.state::<AppState>().manager, |m| m.settings().auto_update_app).await.unwrap_or(false)
}

/// DCMM was opened.
pub fn opened(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(AFTER_OPENING).await;
        look(&app, "DCMM was opened");
    });
}

/// DCMM's window is being closed. A copy that installs its updates looks for a
/// new version then, so that the next start has it: the window disappears at
/// once and DCMM ends when that is done. Says whether the closing waits for
/// this; `false` means it goes on as usual.
pub fn before_closing(window: &tauri::Window) -> bool {
    let app = window.app_handle().clone();
    let Some(state) = app.try_state::<AppState>() else { return false };
    if !state.updater.status().can_install && !force_download() {
        return false;
    }
    if state.updater.closing.swap(true, Ordering::SeqCst) {
        return true;
    }
    log::info!("DCMM is closed: looking for a new version first, without a window");
    if let Err(e) = window.hide() {
        log::warn!("the window could not be hidden: {e}");
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let started = std::time::Instant::now();
        let work = async {
            if wanted(&app).await {
                app.state::<AppState>().updater.check_through(&app).await;
            }
        };
        if tokio::time::timeout(CLOSING_MAX, work).await.is_err() {
            log::warn!("selfupdate: not done after {} s; closing anyway", CLOSING_MAX.as_secs());
        }
        if app.state::<AppState>().updater.closing.load(Ordering::SeqCst) {
            log::info!("closing after {} ms", started.elapsed().as_millis());
            app.exit(0);
        }
    });
    true
}

/// DCMM was started again while it was closing: it stays.
pub fn opened_again(app: &AppHandle) {
    if app.try_state::<AppState>().is_some_and(|state| state.updater.closing.swap(false, Ordering::SeqCst)) {
        log::info!("opened again while closing: staying open");
    }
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
        let outcome = at_start(tmp.path(), &InstallKind::Other("test".into()), true, Channel::Stable, false);
        assert!(!outcome.exit);
        assert!(outcome.problem.is_none());
        assert!(!dir.exists());
        // Switched off: the same, even for an installed copy.
        std::fs::create_dir_all(&dir).unwrap();
        let outcome = at_start(tmp.path(), &InstallKind::Installed, false, Channel::Experimental, false);
        assert!(!outcome.exit);
        assert!(!dir.exists());
    }

    #[test]
    fn a_start_for_a_link_or_a_file_leaves_the_update_to_the_next_one() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(UPDATES_DIR);
        std::fs::create_dir_all(&dir).unwrap();
        // Not a real update: whoever looks closer throws it away.
        let pending = r#"{ "version": "9.9.9", "file": "DCMM-9.9.9-setup.exe", "size": 4, "sha256": "", "signature": "" }"#;
        std::fs::write(dir.join("pending.json"), pending).unwrap();
        std::fs::write(dir.join("DCMM-9.9.9-setup.exe"), b"none").unwrap();
        let args = |list: &[&str]| list.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        for (given, errand) in [(args(&["dcmm:install?id=5"]), true), (args(&["--quiet", "nothing.vpk"]), false), (args(&[]), false)] {
            assert_eq!(crate::services::links::brings_something(&given, Some(tmp.path())), errand, "{given:?}");
        }
        std::fs::write(tmp.path().join("skin.vpk"), b"vpk").unwrap();
        assert!(crate::services::links::brings_something(&args(&["skin.vpk"]), Some(tmp.path())));

        let outcome = at_start(tmp.path(), &InstallKind::Installed, true, Channel::Experimental, true);
        assert!(!outcome.exit && outcome.problem.is_none());
        assert!(dir.join("DCMM-9.9.9-setup.exe").is_file(), "it waits");
        let outcome = at_start(tmp.path(), &InstallKind::Installed, true, Channel::Experimental, false);
        assert!(!outcome.exit && outcome.problem.is_some(), "the next plain start looks at it");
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
        let (manifest, version) = updater.fetch_manifest(Channel::Experimental).await.expect("the version file is fetched and verified");
        println!("published: {version} ({} bytes)", manifest.installer.size);
        updater.download(&manifest, &version, Channel::Experimental).await.expect("the installer is downloaded and verified");
        assert!(updater.already_downloaded(&manifest, &version));
        let dir = tmp.path().join(UPDATES_DIR);
        let action = selfupdate::on_start(&dir, "0.0.1", selfupdate::PUBLIC_KEY, Channel::Experimental);
        assert!(
            matches!(action, StartAction::Install { ref installer, .. } if installer.is_file()),
            "an older version should install it: {action:?}"
        );
        // A second round finds it already there.
        assert!(updater.already_downloaded(&manifest, &version));
        // What is Stable is one of those versions, or nothing yet.
        match updater.fetch_manifest(Channel::Stable).await {
            Ok((_, stable)) => {
                println!("stable: {stable}");
                assert!(stable <= version, "Stable is ahead of Experimental");
            }
            Err(e) => assert_eq!(e, NOTHING_THERE),
        }
    }

    #[test]
    fn an_installed_copy_with_nothing_waiting_starts_normally() {
        let tmp = tempfile::tempdir().unwrap();
        let outcome = at_start(tmp.path(), &InstallKind::Installed, true, Channel::Experimental, false);
        assert!(!outcome.exit && outcome.problem.is_none() && outcome.updated_from.is_none());
    }
}
