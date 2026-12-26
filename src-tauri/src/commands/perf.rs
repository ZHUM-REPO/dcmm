//! The Performance page: configs for `gameinfo.gi`, read from what players
//! share, kept, and put into the game.

use crate::error::{CmdError, CmdResult};
use crate::services::{hold, scans};
use crate::state::AppState;
use dcmm_core::perf::{self, Change, Config, Found, Rows, Setting, Step, View};
use dcmm_core::perf_files::{self, File};
use dcmm_core::{gamebanana, util, video, Manager};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, State};

/// A download that is only looked at for a config may be this large. Some
/// come with mods in the same archive.
const MAX_LOOK_BYTES: u64 = 512 * 1024 * 1024;

/// Config files that were seen in a download while it was installed, by
/// GameBanana's id of the file, so that it need not be downloaded again.
#[derive(Default)]
pub struct Seen(Mutex<Vec<(u64, Vec<File>)>>);

impl Seen {
    pub fn remember(&self, file_id: u64, files: Vec<File>) {
        if let Ok(mut seen) = self.0.lock() {
            seen.retain(|(id, _)| *id != file_id);
            seen.push((file_id, files));
            let over = seen.len().saturating_sub(6);
            seen.drain(..over);
        }
    }

    fn of(&self, file_id: u64) -> Option<Vec<File>> {
        self.0.lock().ok()?.iter().find(|(id, _)| *id == file_id).map(|(_, files)| files.clone())
    }
}

/// A shared text, read and compared with the game before anything is kept.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    found: Found,
    /// The same settings next to the game's own values.
    rows: Rows,
}

/// One of the configs in a file, and where it stands in it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileReview {
    file: String,
    video_file: Option<String>,
    same_as: Option<String>,
    #[serde(flatten)]
    review: Review,
}

/// The game's own file. Without the game a config can still be read; it is
/// compared later.
fn game_text(m: &mut Manager) -> Option<String> {
    m.perf_game_text().map_err(|e| log::info!("performance config read without the game's file: {e}")).ok()
}

fn review(m: &mut Manager, text: &str) -> dcmm_core::Result<Review> {
    let game = game_text(m);
    compared(m, perf::read(text, game.as_deref())?, game.as_deref())
}

/// The configs of a file or an archive.
fn reviews(m: &mut Manager, files: &[File]) -> dcmm_core::Result<Vec<FileReview>> {
    let game = game_text(m);
    let choices = perf_files::choices(files, game.as_deref())?;
    log::info!("performance configs: {} in {} file(s): {}", choices.len(), files.len(), choices.iter().take(10).map(|c| c.file.as_str()).collect::<Vec<_>>().join(", "));
    choices.into_iter().map(|c| Ok(FileReview { review: compared(m, c.found, game.as_deref())?, file: c.file, video_file: c.video_file, same_as: c.same_as })).collect()
}

fn compared(m: &mut Manager, found: Found, game: Option<&str>) -> dcmm_core::Result<Review> {
    let as_config = Config { settings: found.settings.clone(), engine: found.engine.clone(), video: found.video.clone(), ..Config::default() };
    let rows = perf::compare(&as_config, game.unwrap_or(""), &video::current(m.video_file().as_deref()))?;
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

/// Reads a `gameinfo.gi`, a `video.txt`, a `.cfg`, or an archive with some.
#[tauri::command]
pub async fn perf_read_file(state: State<'_, AppState>, path: String) -> CmdResult<Vec<FileReview>> {
    log::info!("performance config: reading {path}");
    let files = tauri::async_runtime::spawn_blocking(move || perf_files::files_in(&PathBuf::from(path))).await.map_err(CmdError::internal)??;
    state.run(move |m| reviews(m, &files)).await
}

/// Reads the configs in a file of a GameBanana page. It is downloaded for
/// that and deleted again, unless DCMM has just seen it while installing.
#[tauri::command]
pub async fn perf_read_gb(state: State<'_, AppState>, page: String, file_id: u64, file_name: String, unscanned: bool) -> CmdResult<Vec<FileReview>> {
    if file_id == 0 {
        return Err(CmdError::invalid("This page has no file to look at."));
    }
    let files = match state.seen_configs.of(file_id) {
        Some(files) => files,
        None => {
            let (model, item) = gamebanana::parse_item_url(&page).ok_or_else(|| CmdError::invalid("It is not known which page this file is from."))?;
            let scan = scans::of_file(&state, model, item, file_id).await.scan;
            if let Some(why) = scans::refusal(&scan, &file_name, unscanned) {
                return Err(CmdError::new("scan", why));
            }
            let dir = state.run(|m| Ok(m.paths().tmp_dir())).await?.join(util::new_id("config"));
            let archive = dir.join(util::sanitize_file_name(&file_name));
            // The address is made from the file's id; nothing else is trusted
            // as a download location.
            let fetched = state.http.download_to(&gamebanana::download_url(file_id), &archive, MAX_LOOK_BYTES, &|| false, &|_, _| {}).await;
            let read = match fetched {
                Ok(_) => tauri::async_runtime::spawn_blocking(move || perf_files::files_in(&archive)).await.map_err(CmdError::internal),
                Err(e) => Err(e),
            };
            if let Err(e) = util::remove_dir_if_exists(&dir) {
                log::warn!("a download that was looked at could not be deleted: {e}");
            }
            let files = read??;
            log::info!("performance config: looked into {file_name} (file {file_id}): {} config file(s)", files.len());
            state.seen_configs.remember(file_id, files.clone());
            files
        }
    };
    state.run(move |m| reviews(m, &files)).await
}

/// Puts the chosen config into the game, unless Deadlock runs: it reads the
/// file when it starts, and DCMM writes it before the next launch anyway.
async fn sync(app: &AppHandle, state: &AppState) -> CmdResult<View> {
    let running = hold::game_process_async(&state.manager).await.is_some();
    if running {
        log::info!("performance config: Deadlock is running, gameinfo.gi is written when it closes");
        hold::settings_wait(app);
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

/// What was changed in gameinfo.gi outside DCMM becomes a config (`keep`), or
/// is taken as it is.
#[tauri::command]
pub async fn perf_outside(app: AppHandle, state: State<'_, AppState>, keep: bool) -> CmdResult<View> {
    state.run(move |m| if keep { m.perf_outside_keep().map(|_| ()) } else { m.perf_outside_accept() }).await?;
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
    fn the_last_few_downloads_with_a_config_are_remembered() {
        let seen = Seen::default();
        for id in 1..=9 {
            seen.remember(id, vec![(format!("{id}.gi"), Vec::new())]);
        }
        seen.remember(5, vec![("again.gi".into(), Vec::new())]);
        assert!(seen.of(3).is_none() && seen.of(9).is_some());
        assert_eq!(seen.of(5).unwrap()[0].0, "again.gi");
    }
}
