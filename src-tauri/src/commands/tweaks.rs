//! Crosshair and autoexec.cfg.

use crate::error::{CmdError, CmdResult};
use crate::state::AppState;
use dcmm_core::autoexec::{self, Autoexec};
use dcmm_core::console::{self, Known};
use dcmm_core::crosshair::Crosshair;
use tauri::State;

const CROSSHAIR_BLOCK: &str = "crosshair";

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

/// Writes the crosshair commands into DCMM's block of autoexec.cfg so the
/// game applies them on every launch.
#[tauri::command]
pub async fn apply_crosshair(state: State<'_, AppState>, crosshair: Crosshair) -> CmdResult<Autoexec> {
    state
        .run(move |m| {
            let game = m.game()?;
            let commands = crosshair.commands();
            log::info!("applying crosshair: {}", crosshair.to_code());
            autoexec::set_block(&game, &backup_dir(m), CROSSHAIR_BLOCK, Some(&commands))
        })
        .await
}

#[tauri::command]
pub async fn remove_crosshair(state: State<'_, AppState>) -> CmdResult<Autoexec> {
    state
        .run(|m| {
            let game = m.game()?;
            autoexec::set_block(&game, &backup_dir(m), CROSSHAIR_BLOCK, None)
        })
        .await
}

/// The one-line console form of a crosshair, for sharing.
#[tauri::command]
pub fn crosshair_code(crosshair: Crosshair) -> String {
    crosshair.to_code()
}

/// Parses a crosshair code pasted by the user.
#[tauri::command]
pub fn parse_crosshair(code: String) -> CmdResult<Crosshair> {
    Ok(Crosshair::parse(&code)?)
}
