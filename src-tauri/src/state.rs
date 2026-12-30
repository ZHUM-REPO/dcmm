//! Shared application state and the snapshot of the library sent to the UI.

use crate::commands::linking::Comparisons;
use crate::commands::perf::Seen;
use crate::error::{CmdError, CmdResult};
use crate::services::downloads::Downloads;
use crate::services::follow::FollowWatch;
use crate::services::http::Http;
use crate::services::links::Link;
use crate::services::sessions::SessionWatch;
use crate::services::steam_login::SteamLogin;
use crate::services::updater::Updater;
use crate::services::window_thread;
use dcmm_core::conflicts::Conflict;
use dcmm_core::deadlock_api::Hero;
use dcmm_core::deploy::DeployStatus;
use dcmm_core::health::ModHealth;
use dcmm_core::maps::ConsoleLog;
use dcmm_core::model::InstalledMod;
use dcmm_core::profiles::ProfilesState;
use dcmm_core::Manager;
use serde::Serialize;
use std::collections::BTreeSet;
use std::future::Future;
use std::ops::{Deref, DerefMut};
use std::panic::Location;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use tauri::AppHandle;

pub type SharedManager = Arc<Mutex<Manager>>;

/// The running application, for work that starts where no handle is passed
/// (a change that has to wait for the game to close). Set once at start.
pub static APP: OnceLock<AppHandle> = OnceLock::new();

/// A change was saved but not applied because Deadlock is running; it goes
/// into the game folder when the game closes.
static WAITING: AtomicBool = AtomicBool::new(false);

/// Whether a saved change waits for Deadlock to close.
pub fn waiting_for_game() -> bool {
    WAITING.load(Ordering::SeqCst)
}

/// The running Deadlock process (`name (pid)`) for code that already holds
/// the manager's lock. Reads the process list.
pub fn running_game_of(m: &mut Manager) -> Option<String> {
    let root = m.game().ok().map(|game| game.root().to_path_buf());
    crate::services::game_process::running_game(root.as_deref())
}

pub struct AppState {
    pub manager: SharedManager,
    pub http: Http,
    pub downloads: Arc<Downloads>,
    /// Links that arrived before the UI was ready to show them.
    pub pending_links: Mutex<Vec<Link>>,
    /// Mod files passed on the command line, installed once the UI is ready.
    pub startup_files: Mutex<Vec<PathBuf>>,
    /// Hero list from the Deadlock API (empty until fetched).
    pub heroes: Mutex<Vec<Hero>>,
    /// DCMM's own updates.
    pub updater: Updater,
    /// Signing in through Steam for the player profile.
    pub steam_login: SteamLogin,
    /// Comparing local mods with GameBanana downloads.
    pub comparisons: Comparisons,
    /// The watch that switches held mods on when Deadlock closes is running.
    pub release_watch: std::sync::atomic::AtomicBool,
    /// The watch over the running game, for the crash check.
    pub sessions: SessionWatch,
    /// The mods that are being made.
    pub follow: FollowWatch,
    /// A launch with mods that has not opened the game yet.
    pub launching: crate::services::vanilla::Launching,
    /// What community servers said they need.
    pub visits: crate::commands::servers::Visits,
    pub cards: crate::services::cards::Cards,
    /// "Cancel" was pressed for the launch in progress.
    pub launch_cancel: std::sync::atomic::AtomicBool,
    /// The console log of the session that was started with a map.
    pub map_log: Mutex<Option<ConsoleLog>>,
    /// Steam's own log since the last launch.
    pub steam_log: Mutex<Option<dcmm_core::steamlog::LaunchLog>>,
    /// What Discord shows, and whether it does.
    pub discord: crate::services::discord::Discord,
    /// The match that is going on, for the live view.
    pub live: Mutex<crate::commands::live::Watched>,
    /// DCMM's own login to the player's Steam account, for match data.
    pub steam_account: crate::services::steam_account::SteamAccount,
    /// Documents of the window that could not be read. They are not written
    /// either: what is in them would be lost.
    pub unread: Mutex<BTreeSet<&'static str>>,
    /// Held while match data is looked for and given on.
    pub match_data: tokio::sync::Mutex<()>,
    /// Performance configs seen in downloads while they were installed.
    pub seen_configs: Seen,
    /// The plugins somebody added.
    pub plugins: Mutex<dcmm_core::plugins::Shelf>,
    /// The other sites somebody added, and what they list.
    pub sites: Mutex<dcmm_core::sites::Book>,
    /// The lists on DCMM's own server.
    pub commons: crate::services::commons::Commons,
    pub data_dir: PathBuf,
    pub log_dir: PathBuf,
}

/// Who has the library, and since when.
static HELD: Mutex<Option<(&'static Location<'static>, Instant)>> = Mutex::new(None);
/// Whoever has it for longer than this is named in the log.
const LONG: Duration = Duration::from_secs(5);

fn held() -> MutexGuard<'static, Option<(&'static Location<'static>, Instant)>> {
    HELD.lock().unwrap_or_else(|e| e.into_inner())
}

/// Who has had the library for so long that others notice, and since when.
pub fn busy_since() -> Option<(&'static Location<'static>, Instant)> {
    held().filter(|(_, since)| since.elapsed() > LONG)
}

/// The library, for as long as somebody works with it.
pub struct Library<'a>(MutexGuard<'a, Manager>);

impl Deref for Library<'_> {
    type Target = Manager;
    fn deref(&self) -> &Manager {
        &self.0
    }
}

impl DerefMut for Library<'_> {
    fn deref_mut(&mut self) -> &mut Manager {
        &mut self.0
    }
}

impl Drop for Library<'_> {
    fn drop(&mut self) {
        let had = held().take();
        if let Some((who, since)) = had.filter(|(_, since)| since.elapsed() > LONG) {
            log::info!("the library was busy for {} s, with {who}", since.elapsed().as_secs());
        }
    }
}

/// Locks the manager. A panic while the lock was held must not make every
/// later command fail, so a poisoned lock is recovered (and logged).
///
/// The library can be busy for as long as a big mod is unpacked. So neither
/// the thread that draws the window waits for it, nor a task (they share a few
/// threads, and with them the network): those use [`AppState::run`] or [`ask`].
#[track_caller]
pub fn lock(manager: &SharedManager) -> Library<'_> {
    lock_for(manager, Location::caller())
}

/// [`lock`], for `who`.
fn lock_for<'a>(manager: &'a SharedManager, who: &'static Location<'static>) -> Library<'a> {
    if window_thread::is_here() {
        log::warn!("the window waits for the library, and stands still while it is busy");
        debug_assert!(false, "asked on the window's thread");
    }
    let guard = manager.lock().unwrap_or_else(|poisoned| {
        log::error!("library lock was poisoned by an earlier panic; continuing");
        poisoned.into_inner()
    });
    *held() = Some((who, Instant::now()));
    Library(guard)
}

/// How many jobs put files into the folder of the mods beside the library.
static COMING: AtomicUsize = AtomicUsize::new(0);

/// There while files are on their way into the folder of the mods, and the
/// library is free. That folder cannot be moved then ([`FilesComing::none_or_wait`]).
/// To be made before the library is asked for a place in it.
pub struct FilesComing(());

impl FilesComing {
    pub fn begin() -> FilesComing {
        COMING.fetch_add(1, Ordering::SeqCst);
        FilesComing(())
    }

    /// For somebody who has the library and wants to change where the files are.
    pub fn none_or_wait() -> dcmm_core::Result<()> {
        match COMING.load(Ordering::SeqCst) {
            0 => Ok(()),
            _ => Err(dcmm_core::Error::invalid("Mods are on their way into your library. Let that finish first.")),
        }
    }
}

impl Drop for FilesComing {
    fn drop(&mut self) {
        COMING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Changes something in the library, in a job of several steps with others in
/// between. What a step that failed had begun is taken back.
#[track_caller]
pub fn step<T>(manager: &SharedManager, f: impl FnOnce(&mut Manager) -> dcmm_core::Result<T>) -> dcmm_core::Result<T> {
    let mut library = lock_for(manager, Location::caller());
    f(&mut library).inspect_err(|_| library.take_back())
}

/// Asks the library something from a task. `None`: that crashed, and the log
/// says where.
#[track_caller]
pub fn ask<T: Send + 'static>(manager: &SharedManager, f: impl FnOnce(&mut Manager) -> T + Send + 'static) -> impl Future<Output = Option<T>> + Send + 'static {
    let (manager, who) = (manager.clone(), Location::caller());
    async move {
        let asked = tauri::async_runtime::spawn_blocking(move || f(&mut lock_for(&manager, who))).await;
        asked.inspect_err(|e| log::error!("a question to the library crashed: {e}")).ok()
    }
}

impl AppState {
    pub fn plugins(&self) -> MutexGuard<'_, dcmm_core::plugins::Shelf> {
        self.plugins.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn sites(&self) -> MutexGuard<'_, dcmm_core::sites::Book> {
        self.sites.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Runs a (blocking) library operation off the async runtime.
    #[track_caller]
    pub fn run<T, F>(&self, f: F) -> impl Future<Output = CmdResult<T>> + Send + 'static
    where
        T: Send + 'static,
        F: FnOnce(&mut Manager) -> dcmm_core::Result<T> + Send + 'static,
    {
        self.run_for(Location::caller(), f)
    }

    fn run_for<T, F>(&self, who: &'static Location<'static>, f: F) -> impl Future<Output = CmdResult<T>> + Send + 'static
    where
        T: Send + 'static,
        F: FnOnce(&mut Manager) -> dcmm_core::Result<T> + Send + 'static,
    {
        let manager = self.manager.clone();
        async move {
            tauri::async_runtime::spawn_blocking(move || {
                let mut library = lock_for(&manager, who);
                f(&mut library).inspect_err(|_| library.take_back())
            })
            .await
            .map_err(CmdError::internal)?
            .map_err(CmdError::from)
        }
    }

    /// Runs a library change, applies it to the game folder when auto-apply
    /// is on, and returns the fresh library snapshot.
    #[track_caller]
    pub fn change<F>(&self, f: F) -> impl Future<Output = CmdResult<LibraryState>> + Send + 'static
    where
        F: FnOnce(&mut Manager) -> dcmm_core::Result<()> + Send + 'static,
    {
        self.run_for(Location::caller(), move |m| {
            let done = f(m);
            if done.is_err() {
                // It may have got half way: the game gets what was done.
                m.take_back();
            }
            let apply_error = apply_if_auto(m);
            done.map(|()| snapshot(m, apply_error))
        })
    }

    /// [`look_first`] from a task.
    pub async fn look_first(&self, ids: Vec<String>, mut said: impl FnMut(usize) + Send + 'static) {
        let manager = self.manager.clone();
        if let Err(e) = tauri::async_runtime::spawn_blocking(move || look_first(&manager, &ids, &mut said)).await {
            log::error!("the first look at mods could not be taken: {e}");
        }
    }
}

/// A first look at these mods, and at the tables of a new version of the game.
/// It reads a lot, and leaves the library to others meanwhile; what is asked
/// about the mods after that takes no time. `said` hears how many are done.
/// Never call it while holding the library.
pub fn look_first(manager: &SharedManager, ids: &[String], said: &mut dyn FnMut(usize)) {
    // One look at a time: the next one finds what this one has learned.
    static LOOKING: Mutex<()> = Mutex::new(());
    let _alone = LOOKING.lock().unwrap_or_else(|e| e.into_inner());
    let asked = lock(manager).first_look(ids);
    let Some(mut look) = asked else {
        return lock(manager).no_longer_unseen(ids);
    };
    let looked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| look.look(said)));
    let mut m = lock(manager);
    if looked.is_ok() {
        m.learn(look);
    } else {
        log::error!("the first look at {} mod(s) crashed", ids.len());
        m.no_longer_unseen(ids);
    }
}

/// Everything the UI shows about installed mods, sent after every change.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryState {
    /// Grows with every snapshot. Snapshots are taken while the manager is
    /// locked, so a higher number always means a newer state; the UI uses it
    /// to ignore an answer that arrives after a more recent one.
    pub revision: u64,
    pub mods: Vec<InstalledMod>,
    pub profiles: ProfilesState,
    /// `None` while the game folder is unknown.
    pub deploy: Option<DeployStatus>,
    pub conflicts: Vec<Conflict>,
    /// Every installed mod checked against the current game.
    pub health: Vec<ModHealth>,
    /// Mods whose files were deleted outside DCMM.
    pub missing: Vec<String>,
    /// Mods that are not marked NSFW, but whose name says so.
    pub nsfw_by_name: Vec<String>,
    /// How many mods wait for a first look: nothing is said about them yet.
    pub looking: usize,
    /// Where the mod files are, and whether that folder can be reached.
    pub place: dcmm_core::storage::Place,
    /// Set when the change was saved but could not be applied to the game
    /// folder (for example because Deadlock is running).
    pub apply_error: Option<String>,
    /// Saved changes wait for Deadlock to close before they go into the game
    /// folder ("Wait for Deadlock to close" in Settings).
    pub waiting_for_game: bool,
}

static REVISION: AtomicU64 = AtomicU64::new(0);

pub fn snapshot(m: &mut Manager, apply_error: Option<String>) -> LibraryState {
    let conflicts = m.conflicts().unwrap_or_else(|e| {
        log::warn!("could not compute conflicts: {e}");
        Vec::new()
    });
    let deploy = m.deploy_status();
    // Once the game folder matches the library (applied, or the change was
    // undone) nothing waits any more.
    let in_sync = deploy.as_ref().is_none_or(|d| d.in_sync);
    if in_sync && WAITING.swap(false, Ordering::SeqCst) {
        log::info!("nothing waits for Deadlock to close any more");
    }
    LibraryState {
        revision: REVISION.fetch_add(1, Ordering::Relaxed) + 1,
        mods: m.mods().to_vec(),
        profiles: m.profiles().clone(),
        deploy,
        conflicts,
        health: m.mod_health(),
        missing: m.missing_files(),
        nsfw_by_name: m.nsfw_by_name(),
        looking: m.unseen().len(),
        place: m.files_place(),
        apply_error,
        waiting_for_game: !in_sync && WAITING.load(Ordering::SeqCst),
    }
}

/// Brings what the game reads at its start in line with the choices in DCMM:
/// the performance config, which a game update takes out with the file, and
/// the crosshair. Says what was written. Not while Deadlock runs.
pub fn write_game_settings(m: &mut Manager) -> Vec<&'static str> {
    let mut written = Vec::new();
    // Before anything is written: the file as the game has it is noted here,
    // so that what somebody changes in it later can be told apart.
    match m.perf_outside() {
        Ok(Some(outside)) => log::info!("gameinfo.gi: {} setting(s) were changed outside DCMM", outside.settings.len() + outside.engine.len()),
        Ok(None) => {}
        Err(e) => log::info!("gameinfo.gi: whether somebody changed it could not be seen: {e}"),
    }
    match m.perf_sync() {
        Ok(true) => written.push("your change of the performance config is in gameinfo.gi"),
        Ok(false) => {}
        Err(e) => log::warn!("the performance config could not be put into gameinfo.gi: {e}"),
    }
    match m.crosshair_sync() {
        Ok(true) => written.push("your change of the crosshair is in the game"),
        Ok(false) => {}
        Err(e) => log::warn!("the crosshair could not be put into the game's settings: {e}"),
    }
    written
}

/// Deploys to the addons folder if the user enabled auto-apply. A missing
/// game is not an error here (there is simply nothing to apply to); any other
/// failure is reported so the UI can show "changes pending".
pub fn apply_if_auto(m: &mut Manager) -> Option<String> {
    if !m.settings().auto_apply {
        return None;
    }
    // While Deadlock runs the change waits: the game has the VPKs open.
    if m.settings().wait_while_game_runs {
        if let Some(process) = running_game_of(m) {
            if m.deploy_status().is_some_and(|d| !d.in_sync) && !WAITING.swap(true, Ordering::SeqCst) {
                log::info!("Deadlock is running as {process}: changes are saved and go into the game folder when it closes");
                // The watch takes the manager's lock, which the caller holds.
                if let Some(app) = APP.get() {
                    let app = app.clone();
                    tauri::async_runtime::spawn_blocking(move || crate::services::hold::watch_for_release(&app));
                }
            }
            return None;
        }
    }
    match m.deploy() {
        Ok(_) => None,
        Err(dcmm_core::Error::GameNotFound) | Err(dcmm_core::Error::InvalidGamePath(_)) => None,
        Err(e) => {
            log::warn!("auto-apply failed: {e}");
            Some(e.to_string())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::FilesComing;

    #[test]
    fn the_folder_of_the_mods_stays_while_files_come_in() {
        let one = FilesComing::begin();
        let two = FilesComing::begin();
        assert!(FilesComing::none_or_wait().is_err());
        drop(one);
        assert!(FilesComing::none_or_wait().unwrap_err().to_string().contains("on their way"));
        drop(two);
        // Nobody else in these tests brings files in.
        assert!(FilesComing::none_or_wait().is_ok());
    }
}
