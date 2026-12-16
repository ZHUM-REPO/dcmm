//! Keeping mods out of a running game.
//!
//! While Deadlock is open (and the setting for it is on) DCMM leaves the
//! game folder alone: a mod that arrives is added to the library switched
//! off, and an update waits until the game has been closed.

use crate::services::game_process::running_game;
use crate::state::{lock, SharedManager};
use std::path::PathBuf;

/// Shown where a new mod was added switched off.
pub const HELD_NOTE: &str = "Added switched off because Deadlock is running. Switch it on after you close the game.";
/// Shown while an update waits for the game to close.
pub const WAITING_NOTE: &str = "Waiting for Deadlock to close. The update is installed right after.";

/// Whether mods have to stay out of the game right now: the setting is on
/// and Deadlock is running. Returns the game's process for the log.
///
/// Reads the process list, so call it from a blocking task.
pub fn must_hold(manager: &SharedManager) -> Option<String> {
    let (enabled, root): (bool, Option<PathBuf>) = {
        let mut m = lock(manager);
        (
            m.settings().hold_while_game_runs,
            m.game().ok().map(|game| game.root().to_path_buf()),
        )
    };
    if !enabled {
        return None;
    }
    running_game(root.as_deref())
}

/// [`must_hold`] for async code.
pub async fn must_hold_async(manager: &SharedManager) -> Option<String> {
    let manager = manager.clone();
    match tauri::async_runtime::spawn_blocking(move || must_hold(&manager)).await {
        Ok(answer) => answer,
        Err(e) => {
            log::error!("checking for the running game crashed ({e}); assuming Deadlock is closed");
            None
        }
    }
}
