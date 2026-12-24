//! The Performance page: configs for `gameinfo.gi`, read from what players
//! share, kept, and put into the game.

use crate::error::{CmdError, CmdResult};
use crate::services::hold;
use crate::state::AppState;
use dcmm_core::perf::{self, Change, Config, Found, Rows, Setting, Step, View};
use dcmm_core::{video, Manager};
use serde::Serialize;
use std::path::Path;
use tauri::{AppHandle, State};

/// A shared text, read and compared with the game before anything is kept.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    found: Found,
    /// The same settings next to the game's own values.
    rows: Rows,
}

fn review(m: &mut Manager, text: &str) -> dcmm_core::Result<Review> {
    // Without the game a config can still be read; it is compared later.
    let game = m.perf_game_text().map_err(|e| log::info!("performance config read without the game's file: {e}")).ok();
    let found = perf::read(text, game.as_deref())?;
    let as_config = Config { settings: found.settings.clone(), engine: found.engine.clone(), video: found.video.clone(), ..Config::default() };
    let rows = perf::compare(&as_config, game.as_deref().unwrap_or(""), &video::current(m.video_file().as_deref()))?;
    log::info!(
        "performance config read: {} setting(s), {} engine setting(s), {} video setting(s), {} line(s) left out{}",
        found.settings.len(),
        found.engine.len(),
        found.video.len(),
        found.left_out.len(),
        if found.whole_file { ", from a whole gameinfo.gi" } else { "" }
    );
    Ok(Review { found, rows })
}

#[tauri::command]
pub async fn perf_state(state: State<'_, AppState>) -> CmdResult<View> {
    state.run(|m| Ok(m.perf_view())).await
}

/// Reads a pasted text.
#[tauri::command]
pub async fn perf_read(state: State<'_, AppState>, text: String) -> CmdResult<Review> {
    state.run(move |m| review(m, &text)).await
}

/// Reads a `gameinfo.gi`, `.cfg` or text file.
#[tauri::command]
pub async fn perf_read_file(state: State<'_, AppState>, path: String) -> CmdResult<Review> {
    let text = tauri::async_runtime::spawn_blocking(move || read_text_file(Path::new(&path))).await.map_err(CmdError::internal)??;
    state.run(move |m| review(m, &text)).await
}

fn read_text_file(path: &Path) -> CmdResult<String> {
    let known = path.extension().and_then(|e| e.to_str()).is_some_and(|e| ["gi", "cfg", "txt", "vcfg", "kv"].iter().any(|k| e.eq_ignore_ascii_case(k)));
    if !known {
        return Err(CmdError::invalid("Choose a gameinfo.gi, a video.txt, a .cfg or another .txt file."));
    }
    let shown = path.file_name().unwrap_or_default().to_string_lossy();
    let size = std::fs::metadata(path).map_err(|e| CmdError::new("io", format!("{shown} could not be read: {e}")))?.len();
    if size > 2 * 1024 * 1024 {
        return Err(CmdError::invalid(format!("{shown} is too large for a performance config.")));
    }
    let bytes = std::fs::read(path).map_err(|e| CmdError::new("io", format!("{shown} could not be read: {e}")))?;
    log::info!("performance config: reading {} ({size} bytes)", path.display());
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Puts the chosen config into the game, unless Deadlock runs: it reads the
/// file when it starts, and DCMM writes it before the next launch anyway.
async fn sync(app: &AppHandle, state: &AppState) -> CmdResult<View> {
    let running = hold::game_process_async(&state.manager).await.is_some();
    if running {
        log::info!("performance config: Deadlock is running, gameinfo.gi is written when it closes");
        hold::config_waits(app);
    }
    state
        .run(move |m| {
            if !running {
                m.perf_sync()?;
            }
            Ok(m.perf_view())
        })
        .await
}

/// Keeps a config that was read, and returns it with its id.
#[tauri::command]
pub async fn perf_add(state: State<'_, AppState>, config: Config) -> CmdResult<Config> {
    state.run(move |m| m.perf_add(config)).await
}

/// Changes a kept config. The one in use is written again.
#[tauri::command]
pub async fn perf_change(app: AppHandle, state: State<'_, AppState>, id: String, change: Change) -> CmdResult<View> {
    state.run(move |m| m.perf_change(&id, change)).await?;
    sync(&app, &state).await
}

#[tauri::command]
pub async fn perf_remove(app: AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<View> {
    state.run(move |m| m.perf_remove(&id)).await?;
    sync(&app, &state).await
}

/// Uses a config, or none.
#[tauri::command]
pub async fn perf_use(app: AppHandle, state: State<'_, AppState>, id: Option<String>) -> CmdResult<View> {
    state.run(move |m| m.perf_choose(id.as_deref())).await?;
    sync(&app, &state).await
}

/// What was done with the configs, newest first.
#[tauri::command]
pub async fn perf_history(state: State<'_, AppState>) -> CmdResult<Vec<Step>> {
    state.run(|m| Ok(m.perf_history())).await
}

/// Takes the last step of the history back.
#[tauri::command]
pub async fn perf_undo(app: AppHandle, state: State<'_, AppState>) -> CmdResult<View> {
    state.run(|m| m.perf_undo()).await?;
    sync(&app, &state).await
}

/// A config as it was before a step of the history.
#[tauri::command]
pub async fn perf_back(app: AppHandle, state: State<'_, AppState>, step: String) -> CmdResult<View> {
    state.run(move |m| m.perf_back(&step)).await?;
    sync(&app, &state).await
}

/// The video settings the game has now, for a config that has none.
#[tauri::command]
pub async fn perf_video_own(state: State<'_, AppState>) -> CmdResult<Vec<Setting>> {
    state
        .run(|m| {
            let own = m.video_own();
            log::info!("performance config: {} video setting(s) read from the game", own.len());
            Ok(own)
        })
        .await
}

/// Video settings of the config that were changed in the game since: keep
/// what the player chose, or use the config's again.
#[tauri::command]
pub async fn perf_video_answer(app: AppHandle, state: State<'_, AppState>, names: Vec<String>, keep: bool) -> CmdResult<View> {
    state.run(move |m| m.video_answer(&names, keep)).await?;
    sync(&app, &state).await
}

/// Puts the player's own video.txt back.
#[tauri::command]
pub async fn perf_video_restore(app: AppHandle, state: State<'_, AppState>) -> CmdResult<View> {
    if hold::game_process_async(&state.manager).await.is_some() {
        return Err(CmdError::invalid("Close Deadlock first: it writes its video settings itself while it runs."));
    }
    state.run(|m| m.video_restore()).await?;
    sync(&app, &state).await
}

/// Writes the chosen config again, for example after a game update.
#[tauri::command]
pub async fn perf_again(app: AppHandle, state: State<'_, AppState>) -> CmdResult<View> {
    sync(&app, &state).await
}

/// A kept config's settings next to the game's own values.
#[tauri::command]
pub async fn perf_rows(state: State<'_, AppState>, id: String) -> CmdResult<Rows> {
    state
        .run(move |m| {
            let config = m.perf_view().configs.into_iter().find(|c| c.id == id).ok_or_else(|| dcmm_core::Error::invalid("This performance config is no longer there."))?;
            let game = m.perf_game_text().unwrap_or_default();
            perf::compare(&config, &game, &video::current(m.video_file().as_deref()))
        })
        .await
}

/// A kept config as text to share.
#[tauri::command]
pub async fn perf_text(state: State<'_, AppState>, id: String) -> CmdResult<String> {
    state
        .run(move |m| {
            let config = m.perf_view().configs.into_iter().find(|c| c.id == id).ok_or_else(|| dcmm_core::Error::invalid("This performance config is no longer there."))?;
            Ok(perf::export(&config))
        })
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_text_files_are_read_as_a_config() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str, bytes: &[u8]| {
            let path = dir.path().join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        assert_eq!(read_text_file(&file("gameinfo.GI", b"fps_max 240\xff")).unwrap(), "fps_max 240\u{fffd}");
        assert!(read_text_file(&file("mod.vpk", b"x")).unwrap_err().message.contains("gameinfo.gi"));
        assert!(read_text_file(&file("big.cfg", &vec![b' '; 2 * 1024 * 1024 + 1])).unwrap_err().message.contains("too large"));
        assert!(read_text_file(&dir.path().join("none.cfg")).unwrap_err().message.contains("none.cfg could not be read"));
    }
}
