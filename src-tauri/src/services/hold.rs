//! Keeping mods out of a running game.
//!
//! While Deadlock is open (and the setting for it is on) DCMM leaves the
//! game folder alone: a mod that arrives is added to the library switched
//! off, and an update waits until the game has been closed. Mods that were
//! held back are switched on again once the game is closed (second setting).

use crate::services::downloads::EVENT_LIBRARY;
use crate::services::game_process::running_game;
use crate::services::links::toast;
use crate::state::{apply_if_auto, lock, snapshot, AppState, SharedManager};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager as _};

/// Shown where a new mod was added switched off and stays so.
pub const HELD_NOTE: &str = "Added switched off because Deadlock is running. Switch it on after you close the game.";
/// Shown where a new mod was added switched off and DCMM switches it on later.
pub const HELD_RELEASE_NOTE: &str =
    "Added switched off because Deadlock is running. It is switched on when you close the game.";
/// Shown while an update waits for the game to close.
pub const WAITING_NOTE: &str = "Waiting for Deadlock to close. The update is installed right after.";
/// How often the release watch looks for the game.
const LOOK_EVERY: Duration = Duration::from_secs(4);

/// The running Deadlock process (`name (pid)`), whatever the settings say.
///
/// Reads the process list, so call it from a blocking task.
pub fn game_process(manager: &SharedManager) -> Option<String> {
    let root: Option<PathBuf> = {
        let mut m = lock(manager);
        m.game().ok().map(|game| game.root().to_path_buf())
    };
    running_game(root.as_deref())
}

/// [`game_process`] for async code. A check that crashes counts as "closed".
pub async fn game_process_async(manager: &SharedManager) -> Option<String> {
    let manager = manager.clone();
    match tauri::async_runtime::spawn_blocking(move || game_process(&manager)).await {
        Ok(answer) => answer,
        Err(e) => {
            log::error!("checking for the running game crashed ({e}); assuming Deadlock is closed");
            None
        }
    }
}

/// Whether mods have to stay out of the game right now: the setting is on
/// and Deadlock is running. Returns the game's process for the log.
pub async fn must_hold_async(manager: &SharedManager) -> Option<String> {
    if !lock(manager).settings().hold_while_game_runs {
        return None;
    }
    game_process_async(manager).await
}

/// The note for a mod that was just added switched off.
pub fn held_note(release: bool) -> &'static str {
    if release {
        HELD_RELEASE_NOTE
    } else {
        HELD_NOTE
    }
}

/// Starts the watch that switches held mods on once Deadlock is closed.
/// Does nothing if the watch already runs, nothing is held, or the setting
/// is off. Safe to call often: after a held install, at start, after a
/// settings change.
pub fn watch_for_release(app: &AppHandle) {
    let state = app.state::<AppState>();
    {
        let m = lock(&state.manager);
        if !m.settings().release_held_mods || !m.has_held() {
            return;
        }
    }
    if state.release_watch.swap(true, Ordering::SeqCst) {
        return;
    }
    log::info!("held mods wait for Deadlock to close; looking every {} s", LOOK_EVERY.as_secs());
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let manager = state.manager.clone();
        loop {
            let (wanted, waiting) = {
                let m = lock(&manager);
                (m.settings().release_held_mods, m.has_held())
            };
            if !wanted || !waiting {
                log::info!("release watch ends: {}", if wanted { "nothing is held any more" } else { "the setting was switched off" });
                break;
            }
            if game_process_async(&manager).await.is_none() {
                release(&app, &manager).await;
                break;
            }
            tokio::time::sleep(LOOK_EVERY).await;
        }
        state.release_watch.store(false, Ordering::SeqCst);
        // A mod may have been held while this watch was ending.
        watch_for_release(&app);
    });
}

/// Switches the held mods on, applies them and tells the UI.
async fn release(app: &AppHandle, manager: &SharedManager) {
    let manager = manager.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let mut m = lock(&manager);
        let names = m.release_held()?;
        let apply_error = if names.is_empty() { None } else { apply_if_auto(&mut m) };
        Ok::<_, dcmm_core::Error>((names, snapshot(&mut m, apply_error)))
    })
    .await;
    match outcome {
        Ok(Ok((names, library))) => {
            if names.is_empty() {
                return;
            }
            if let Err(e) = app.emit(EVENT_LIBRARY, &library) {
                log::warn!("could not notify the UI about released mods: {e}");
            }
            let message = match names.as_slice() {
                [one] => format!("Deadlock is closed: \"{one}\" is switched on now."),
                many => format!("Deadlock is closed: {} mods that were waiting are switched on now.", many.len()),
            };
            toast(app, "success", message);
        }
        Ok(Err(e)) => {
            log::error!("held mods could not be switched on: {e}");
            toast(app, "error", format!("The mods that waited for Deadlock to close could not be switched on: {e}"));
        }
        Err(e) => log::error!("switching held mods on crashed: {e}"),
    }
}
