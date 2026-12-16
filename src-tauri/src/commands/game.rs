//! Game detection, gameinfo.gi patching, applying mods and launching.

use crate::commands::app::SettingsSaved;
use crate::error::{CmdError, CmdResult};
use crate::services::game_process::running_game;
use crate::state::{lock, snapshot, AppState, LibraryState, SharedManager};
use dcmm_core::manager::GameStatus;
use dcmm_core::steam;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_opener::OpenerExt;

pub const EVENT_LAUNCH: &str = "launch://progress";
/// Error code of a launch that was not started because the game is open.
pub const ALREADY_RUNNING: &str = "already_running";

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

/// One step of a launch, for the launch dialog.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchProgress {
    /// `check`, `gameinfo`, `apply` or `steam`.
    pub step: &'static str,
    /// `active`, `done` or `failed`.
    pub state: &'static str,
    /// A few words about what happened, e.g. how many mods were put in place.
    pub detail: Option<String>,
}

fn report(app: &AppHandle, step: &'static str, state: &'static str, detail: Option<String>) {
    let progress = LaunchProgress { step, state, detail };
    if let Err(e) = app.emit(EVENT_LAUNCH, &progress) {
        log::debug!("could not send launch progress to the UI: {e}");
    }
}

/// The running Deadlock process (`name (pid)`), found in the process list.
async fn find_running_game(manager: &SharedManager) -> CmdResult<Option<String>> {
    let manager = manager.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let root = {
            let mut m = lock(&manager);
            m.game().ok().map(|game| game.root().to_path_buf())
        };
        running_game(root.as_deref())
    })
    .await
    .map_err(CmdError::internal)
}

/// Whether Deadlock is running right now. The launch dialog asks this while
/// it waits for the game to open.
#[tauri::command]
pub async fn game_running(state: State<'_, AppState>) -> CmdResult<bool> {
    Ok(find_running_game(&state.manager).await?.is_some())
}

/// Starts Deadlock through Steam and reports each step as `launch://progress`.
///
/// * If Deadlock is already running nothing is changed and the launch is
///   refused: the game has its mod files open.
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
    let kind = if modded { "modded" } else { "vanilla" };
    log::info!("launch ({kind}) requested");

    report(&app, "check", "active", None);
    if let Some(process) = find_running_game(&state.manager).await? {
        log::info!("launch ({kind}) not started: Deadlock is already running as {process}");
        report(&app, "check", "failed", Some("Deadlock is already running".into()));
        return Err(CmdError::new(
            ALREADY_RUNNING,
            "Deadlock is already running, so nothing was changed. Close the game first, then launch again.",
        ));
    }
    report(&app, "check", "done", None);

    // Each step reports before and after, so the dialog can show where a
    // failure happened.
    let fail = |step: &'static str, error: CmdError| {
        log::error!("launch ({kind}) failed at step \"{step}\": {}", error.message);
        report(&app, step, "failed", Some(error.message.clone()));
        error
    };

    report(&app, "gameinfo", "active", None);
    state
        .run(move |m| {
            if modded {
                m.enable_mods()?;
            } else {
                m.disable_mods()?;
            }
            Ok(())
        })
        .await
        .map_err(|e| fail("gameinfo", e))?;
    report(&app, "gameinfo", "done", None);

    if modded {
        report(&app, "apply", "active", None);
        let deployed = state
            .run(|m| Ok(m.deploy()?.deployed))
            .await
            .map_err(|e| fail("apply", e))?;
        let detail = match deployed {
            0 => "no mods are switched on".to_string(),
            1 => "1 mod file in place".to_string(),
            n => format!("{n} mod files in place"),
        };
        report(&app, "apply", "done", Some(detail));
    }

    let (launched, options) = state
        .run(|m| {
            Ok((
                Launched {
                    game: m.game_status(),
                    library: snapshot(m, None),
                },
                m.settings().launch_options.clone(),
            ))
        })
        .await?;

    report(&app, "steam", "active", None);
    let url = steam::launch_url(&options);
    log::info!("launching Deadlock ({kind}) via {url}");
    app.opener().open_url(url, None::<&str>).map_err(|e| {
        fail(
            "steam",
            CmdError::new(
                "launch",
                format!("Steam could not be started ({e}). Is Steam installed?"),
            ),
        )
    })?;
    report(&app, "steam", "done", None);
    Ok(launched)
}
