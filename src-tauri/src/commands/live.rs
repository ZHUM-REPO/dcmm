//! The live view of a match, for the Stats page.

use crate::error::{CmdError, CmdResult};
use crate::services::game_process::{self, Running};
use crate::state::{lock, AppState};
use dcmm_core::live::{Follower, Live};
use serde::Serialize;
use tauri::{AppHandle, Manager as _};

/// The game that is followed, and what its log has said so far.
#[derive(Default)]
pub struct Watched {
    game: Option<Running>,
    follower: Option<Follower>,
    /// How it was at last, for when the game has been closed.
    last: Option<Live>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveView {
    /// The switch is on.
    on: bool,
    /// The game is started with its log switched on.
    logging: bool,
    /// The bar with the script is in the game folder.
    applied: bool,
    /// Deadlock runs.
    running: bool,
    /// Deadlock loads mods (`gameinfo.gi`).
    modded: bool,
    /// `None`: the game writes no log, or it has not run since DCMM was opened.
    live: Option<Live>,
}

/// How the match is going. The page asks every few seconds while it is open;
/// the log is read on from where it was left.
#[tauri::command]
pub async fn live_view(app: AppHandle) -> CmdResult<LiveView> {
    tauri::async_runtime::spawn_blocking(move || look(&app)).await.map_err(CmdError::internal)
}

fn look(app: &AppHandle) -> LiveView {
    let state = app.state::<AppState>();
    let (on, logging, applied, modded, citadel, root, heroes) = {
        let mut m = lock(&state.manager);
        let on = m.settings().live_view;
        let logging = m.settings().launch.console_log;
        let applied = on && m.deploy_status().is_some_and(|d| d.in_sync);
        let modded = m.game_status().gameinfo.is_some_and(|g| g.patched);
        let game = m.game().ok();
        (on, logging, applied, modded, game.as_ref().map(|g| g.citadel()), game.map(|g| g.root().to_path_buf()), m.heroes().clone())
    };
    let mut watched = state.live.lock().unwrap_or_else(|e| e.into_inner());
    if !watched.game.as_ref().is_some_and(|game| game_process::is_alive(game.pid, game.started)) {
        watched.game = game_process::running(root.as_deref());
        watched.follower = None;
    }
    let mut out = LiveView { on, logging, applied, running: watched.game.is_some(), modded, live: None };
    match (watched.game.as_ref().map(|g| g.started), citadel) {
        _ if !on => watched.last = None,
        (Some(started), Some(citadel)) => {
            out.live = watched.follower.get_or_insert_with(|| Follower::new(&citadel)).look(&heroes, started);
            watched.last = out.live.clone();
        }
        // Closed in the middle of a match or after it: the match stays.
        _ => {
            if let Some(game) = watched.last.as_mut().and_then(|live| live.game.as_mut()) {
                game.over = true;
            }
            out.live = watched.last.clone();
        }
    }
    out
}
