//! Game detection, gameinfo.gi patching, applying mods and launching.

use crate::commands::app::SettingsSaved;
use crate::error::{CmdError, CmdResult};
use crate::state::{snapshot, AppState, LibraryState};
use dcmm_core::manager::GameStatus;
use dcmm_core::steam;
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

#[tauri::command]
pub async fn game_status(state: State<'_, AppState>) -> CmdResult<GameStatus> {
    state.run(|m| Ok(m.game_status())).await
}

/// Forgets a manually chosen folder and searches Steam again.
#[tauri::command]
pub async fn detect_game(state: State<'_, AppState>) -> CmdResult<SettingsSaved> {
    state
        .run(|m| {
            let mut settings = m.settings().clone();
            settings.game_path = None;
            m.update_settings(settings)?;
            m.redetect();
            Ok(SettingsSaved {
                settings: m.settings().clone(),
                game: m.game_status(),
                library: snapshot(m, None),
            })
        })
        .await
}

/// Patches (`true`) or restores (`false`) gameinfo.gi.
#[tauri::command]
pub async fn set_mods_enabled(state: State<'_, AppState>, enabled: bool) -> CmdResult<GameStatus> {
    state
        .run(move |m| {
            if enabled {
                m.enable_mods()?;
            } else {
                m.disable_mods()?;
            }
            Ok(m.game_status())
        })
        .await
}

/// Syncs the addons folder with the active profile right now.
#[tauri::command]
pub async fn apply_mods(state: State<'_, AppState>) -> CmdResult<LibraryState> {
    state
        .run(|m| {
            m.deploy()?;
            Ok(snapshot(m, None))
        })
        .await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Launched {
    pub game: GameStatus,
    pub library: LibraryState,
}

/// Starts Deadlock through Steam.
///
/// * modded: makes sure gameinfo.gi is patched and the addons folder matches
///   the active profile first.
/// * vanilla: restores the stock search paths so no addon is loaded (the mods
///   stay installed).
#[tauri::command]
pub async fn launch_game(
    app: AppHandle,
    state: State<'_, AppState>,
    modded: bool,
) -> CmdResult<Launched> {
    let (launched, options) = state
        .run(move |m| {
            if modded {
                m.enable_mods()?;
                m.deploy()?;
            } else {
                m.disable_mods()?;
            }
            Ok((
                Launched {
                    game: m.game_status(),
                    library: snapshot(m, None),
                },
                m.settings().launch_options.clone(),
            ))
        })
        .await?;

    let url = steam::launch_url(&options);
    log::info!(
        "launching Deadlock ({}) via {url}",
        if modded { "modded" } else { "vanilla" }
    );
    app.opener().open_url(url, None::<&str>).map_err(|e| {
        CmdError::new(
            "launch",
            format!("Steam could not be started ({e}). Is Steam installed?"),
        )
    })?;
    Ok(launched)
}
