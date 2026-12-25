//! Crosshair and autoexec.cfg.

use crate::error::{CmdError, CmdResult};
use crate::services::hold;
use crate::state::AppState;
use dcmm_core::autoexec::{self, Autoexec};
use dcmm_core::console::{self, Known};
use dcmm_core::crosshair::Crosshair;
use dcmm_core::reticle;
use tauri::{AppHandle, State};

fn backup_dir(m: &dcmm_core::Manager) -> std::path::PathBuf {
    m.paths().backups_dir().join("autoexec")
}

#[tauri::command]
pub async fn read_autoexec(state: State<'_, AppState>) -> CmdResult<Autoexec> {
    state.run(|m| autoexec::read(&m.game()?)).await
}

/// Saves the user's part of autoexec.cfg (managed blocks are kept).
#[tauri::command]
pub async fn save_autoexec(state: State<'_, AppState>, content: String) -> CmdResult<Autoexec> {
    state
        .run(move |m| {
            let game = m.game()?;
            autoexec::save_user_content(&game, &backup_dir(m), &content)
        })
        .await
}

/// The maps autoexec.cfg loads at every start of the game; asked before a
/// launch. None without the game or the file.
#[tauri::command]
pub async fn autoexec_maps(state: State<'_, AppState>) -> CmdResult<Vec<String>> {
    state
        .run(|m| {
            let Ok(game) = m.game() else { return Ok(Vec::new()) };
            Ok(autoexec::maps(&autoexec::read(&game)?.user_content))
        })
        .await
}

/// Which of these console names the installed game's program files contain
/// (for the command library). The files are read outside the library's
/// lock: the first look after a game update takes a moment.
#[tauri::command]
pub async fn console_known(state: State<'_, AppState>, names: Vec<String>) -> CmdResult<Known> {
    if names.len() > console::MAX_NAMES {
        return Err(CmdError::invalid("too many names at once"));
    }
    let (game, cache) = state.run(|m| Ok((m.game()?, m.paths().store_dir().join("console-names.json")))).await?;
    tauri::async_runtime::spawn_blocking(move || console::known(&game, &cache, &names)).await.map_err(CmdError::internal)
}

/// Turns the commands that load a map at the start into comments.
#[tauri::command]
pub async fn autoexec_maps_off(state: State<'_, AppState>) -> CmdResult<Autoexec> {
    state
        .run(|m| {
            let game = m.game()?;
            let current = autoexec::read(&game)?;
            let maps = autoexec::maps(&current.user_content);
            log::info!("autoexec.cfg: switching off the start of {}", maps.join(", "));
            autoexec::save_user_content(&game, &backup_dir(m), &autoexec::without_maps(&current.user_content))
        })
        .await
}

/// How the crosshair in the game's settings stands.
#[tauri::command]
pub async fn crosshair_view(state: State<'_, AppState>) -> CmdResult<reticle::View> {
    state.run(|m| m.crosshair_view()).await
}

/// Puts a crosshair into the game's settings.
#[tauri::command]
pub async fn apply_crosshair(app: AppHandle, state: State<'_, AppState>, crosshair: Crosshair) -> CmdResult<reticle::View> {
    choose_crosshair(&app, &state, Some(crosshair)).await
}

/// Gives back the crosshair the game had before DCMM's.
#[tauri::command]
pub async fn remove_crosshair(app: AppHandle, state: State<'_, AppState>) -> CmdResult<reticle::View> {
    choose_crosshair(&app, &state, None).await
}

/// The game writes its settings itself while it runs, so a change waits
/// until it is closed.
async fn choose_crosshair(app: &AppHandle, state: &AppState, crosshair: Option<Crosshair>) -> CmdResult<reticle::View> {
    let running = hold::game_process_async(&state.manager).await.is_some();
    let view = state
        .run(move |m| {
            m.crosshair_choose(crosshair)?;
            if !running {
                m.crosshair_sync()?;
            }
            m.crosshair_view()
        })
        .await?;
    if running && view.waiting {
        log::info!("crosshair: Deadlock is running, its settings are written when it closes");
        hold::settings_wait(app);
    }
    Ok(view)
}

/// The code of a crosshair, for sharing: the game's settings menu takes it too.
#[tauri::command]
pub fn crosshair_code(crosshair: Crosshair) -> String {
    crosshair.to_code()
}

/// Parses a crosshair code pasted by the user.
#[tauri::command]
pub fn parse_crosshair(code: String) -> CmdResult<Crosshair> {
    Ok(Crosshair::parse(&code)?)
}
