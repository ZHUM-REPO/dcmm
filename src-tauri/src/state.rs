//! Shared application state and the snapshot of the library sent to the UI.

use crate::commands::linking::Comparisons;
use crate::error::{CmdError, CmdResult};
use crate::services::downloads::Downloads;
use crate::services::http::Http;
use crate::services::updater::Updater;
use dcmm_core::conflicts::Conflict;
use dcmm_core::deadlock_api::Hero;
use dcmm_core::deploy::DeployStatus;
use dcmm_core::gamebanana::OneClick;
use dcmm_core::health::ModHealth;
use dcmm_core::model::InstalledMod;
use dcmm_core::profiles::ProfilesState;
use dcmm_core::Manager;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

pub type SharedManager = Arc<Mutex<Manager>>;

pub struct AppState {
    pub manager: SharedManager,
    pub http: Http,
    pub downloads: Arc<Downloads>,
    /// Install links that arrived before the UI was ready to show them.
    pub pending_links: Mutex<Vec<OneClick>>,
    /// Mod files passed on the command line, installed once the UI is ready.
    pub startup_files: Mutex<Vec<PathBuf>>,
    /// Hero list from the Deadlock API (empty until fetched).
    pub heroes: Mutex<Vec<Hero>>,
    /// DCMM's own updates.
    pub updater: Updater,
    /// Comparing local mods with GameBanana downloads.
    pub comparisons: Comparisons,
    /// The watch that switches held mods on when Deadlock closes is running.
    pub release_watch: std::sync::atomic::AtomicBool,
    /// "Cancel" was pressed for the launch in progress.
    pub launch_cancel: std::sync::atomic::AtomicBool,
    pub data_dir: PathBuf,
    pub log_dir: PathBuf,
}

/// Locks the manager. A panic while the lock was held must not make every
/// later command fail, so a poisoned lock is recovered (and logged).
pub fn lock(manager: &SharedManager) -> MutexGuard<'_, Manager> {
    manager.lock().unwrap_or_else(|poisoned| {
        log::error!("library lock was poisoned by an earlier panic; continuing");
        poisoned.into_inner()
    })
}

impl AppState {
    /// Runs a (blocking) library operation off the async runtime.
    pub async fn run<T, F>(&self, f: F) -> CmdResult<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Manager) -> dcmm_core::Result<T> + Send + 'static,
    {
        let manager = self.manager.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let mut guard = lock(&manager);
            f(&mut guard)
        })
        .await
        .map_err(CmdError::internal)?
        .map_err(CmdError::from)
    }

    /// Runs a library change, applies it to the game folder when auto-apply
    /// is on, and returns the fresh library snapshot.
    pub async fn change<F>(&self, f: F) -> CmdResult<LibraryState>
    where
        F: FnOnce(&mut Manager) -> dcmm_core::Result<()> + Send + 'static,
    {
        self.run(move |m| {
            f(m)?;
            let apply_error = apply_if_auto(m);
            Ok(snapshot(m, apply_error))
        })
        .await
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
    /// Set when the change was saved but could not be applied to the game
    /// folder (for example because Deadlock is running).
    pub apply_error: Option<String>,
}

static REVISION: AtomicU64 = AtomicU64::new(0);

pub fn snapshot(m: &mut Manager, apply_error: Option<String>) -> LibraryState {
    let conflicts = m.conflicts().unwrap_or_else(|e| {
        log::warn!("could not compute conflicts: {e}");
        Vec::new()
    });
    LibraryState {
        revision: REVISION.fetch_add(1, Ordering::Relaxed) + 1,
        mods: m.mods().to_vec(),
        profiles: m.profiles().clone(),
        deploy: m.deploy_status(),
        conflicts,
        health: m.mod_health(),
        missing: m.missing_files(),
        apply_error,
    }
}

/// Deploys to the addons folder if the user enabled auto-apply. A missing
/// game is not an error here (there is simply nothing to apply to); any other
/// failure is reported so the UI can show "changes pending".
pub fn apply_if_auto(m: &mut Manager) -> Option<String> {
    if !m.settings().auto_apply {
        return None;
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
