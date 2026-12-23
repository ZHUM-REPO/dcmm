//! Settings > Storage: what takes up space, clearing it, moving the mod files
//! to another folder or drive, and placing every mod into the game again.

use crate::error::{CmdError, CmdResult};
use crate::state::{apply_if_auto, running_game_of, snapshot, AppState, LibraryState};
use dcmm_core::storage::{self, Moved, Place, Progress, Usage};
use dcmm_core::util;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use sysinfo::{DiskRefreshKind, Disks};
use tauri::{AppHandle, Emitter, Manager as _, State};

/// How far a move is, for the window that shows it.
const EVENT_PROGRESS: &str = "storage://progress";
/// In the store folder: the picture cache is cleared at the next start, when
/// no web view has it open.
const CLEAR_CACHE: &str = "clear-web-cache";

/// "Cancel" was pressed for the move in progress.
static CANCEL: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageState {
    pub place: Place,
    /// The mod files are on Deadlock's drive, so the game folder can use
    /// links instead of copies. `None`: not known.
    pub with_game: Option<bool>,
    pub usage: Vec<Usage>,
    /// Free bytes on the drive the mod files are on.
    pub free: Option<u64>,
    /// The picture cache is cleared at the next start.
    pub cache_waits: bool,
}

/// What moving to a folder would mean.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveCheck {
    /// The folder DCMM would make or use.
    pub folder: String,
    /// Bytes that would move.
    pub bytes: u64,
    /// On the drive the files are on now: nothing is copied.
    pub same_drive: bool,
    pub with_game: Option<bool>,
    pub free: Option<u64>,
}

/// The drive a path is on: its mount point and free bytes.
fn drive_of(path: &Path) -> Option<(PathBuf, u64)> {
    let path = util::real_path(path);
    let disks = Disks::new_with_refreshed_list_specifics(DiskRefreshKind::nothing().with_storage())
        .inspect_err(|e| log::debug!("could not list the drives: {e}"))
        .ok()?;
    disks
        .iter()
        .filter(|d| on_drive(&path, d.mount_point()))
        .max_by_key(|d| d.mount_point().components().count())
        .map(|d| (d.mount_point().to_path_buf(), d.available_space()))
}

/// Whether a path is below a mount point. Windows writes drive letters in
/// both cases.
fn on_drive(path: &Path, mount: &Path) -> bool {
    if cfg!(windows) {
        let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
        return lower(path).starts_with(lower(mount));
    }
    path.starts_with(mount)
}

/// Two paths on one drive. `None` when a drive is not known.
fn one_drive(a: &Path, b: &Path) -> Option<bool> {
    Some(drive_of(a)?.0 == drive_of(b)?.0)
}

/// Where the web view keeps pictures it loaded. Windows only: elsewhere the
/// system manages that cache.
fn web_cache_dirs(app: &AppHandle) -> Vec<PathBuf> {
    if !cfg!(windows) {
        return Vec::new();
    }
    let base = match crate::portable_dir() {
        Some(dir) => Some(dir.join("webview")),
        None => app.path().app_local_data_dir().ok(),
    };
    base.map(|dir| {
        let profile = dir.join("EBWebView").join("Default");
        vec![profile.join("Cache"), profile.join("Code Cache")]
    })
    .unwrap_or_default()
}

fn cache_flag(state: &AppState) -> PathBuf {
    state.data_dir.join("store").join(CLEAR_CACHE)
}

/// At start, before the window exists: clears the picture cache if that was
/// asked for in the last run.
pub fn clear_web_cache_if_asked(app: &AppHandle, state: &AppState) {
    let flag = cache_flag(state);
    if !flag.exists() {
        return;
    }
    let gone: usize = web_cache_dirs(app).iter().map(|dir| storage::empty_folder(dir)).sum();
    log::info!("cleared the picture cache ({gone} entries)");
    if let Err(e) = std::fs::remove_file(&flag) {
        log::warn!("could not delete {}: {e}", flag.display());
    }
}

async fn read_state(app: &AppHandle, state: &AppState) -> CmdResult<StorageState> {
    let mut more: Vec<(&'static str, PathBuf)> = web_cache_dirs(app).into_iter().map(|dir| ("cache", dir)).collect();
    more.push(("logs", state.log_dir.clone()));
    more.push(("updates", state.data_dir.join("updates")));
    let cache_waits = cache_flag(state).exists();
    state
        .run(move |m| {
            let place = m.files_place();
            let folder = m.paths().files().to_path_buf();
            let game = m.game().ok().map(|g| g.root().to_path_buf());
            Ok(StorageState {
                with_game: game.filter(|_| place.ready).and_then(|g| one_drive(&folder, &g)),
                usage: storage::usage(m.paths(), &more),
                free: if place.ready { drive_of(&folder).map(|(_, free)| free) } else { None },
                place,
                cache_waits,
            })
        })
        .await
}

#[tauri::command]
pub async fn storage_state(app: AppHandle, state: State<'_, AppState>) -> CmdResult<StorageState> {
    read_state(&app, &state).await
}

/// What moving the files into `folder` would mean, or why it cannot be done.
#[tauri::command]
pub async fn storage_check(state: State<'_, AppState>, folder: String) -> CmdResult<MoveCheck> {
    state
        .run(move |m| {
            let picked = PathBuf::from(folder);
            let game = m.game().ok().map(|g| g.root().to_path_buf());
            let target = storage::target_for(m.paths(), game.as_deref(), &picked)?;
            let files = m.paths().files().to_path_buf();
            let bytes = storage::usage(m.paths(), &[])
                .iter()
                .filter(|u| u.kind != "cache")
                .map(|u| u.bytes)
                .sum();
            Ok(MoveCheck {
                folder: target.display().to_string(),
                bytes,
                same_drive: one_drive(&picked, &files).unwrap_or(false),
                with_game: game.and_then(|g| one_drive(&picked, &g)),
                free: drive_of(&picked).map(|(_, free)| free),
            })
        })
        .await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveResult {
    /// `None`: stopped with Cancel, nothing changed.
    pub moved: Option<Moved>,
    pub library: LibraryState,
}

/// Moves mods, backups and unfinished downloads into `folder`, or back into
/// DCMM's data folder. Refused while Deadlock runs or a download goes on.
#[tauri::command]
pub async fn storage_move(app: AppHandle, state: State<'_, AppState>, folder: Option<String>) -> CmdResult<MoveResult> {
    if state.downloads.is_busy() {
        return Err(CmdError::invalid("Downloads are running. Let them finish or pause them first."));
    }
    CANCEL.store(false, Ordering::SeqCst);
    let handle = app.clone();
    let result = state
        .run(move |m| {
            if running_game_of(m).is_some() {
                return Err(dcmm_core::Error::invalid("Close Deadlock first: it has the mod files open."));
            }
            let in_sync = m.deploy_status().is_some_and(|d| d.in_sync);
            let mut last = Instant::now() - Duration::from_secs(1);
            let mut report = |p: Progress| {
                if last.elapsed() >= Duration::from_millis(120) || p.done == p.total {
                    last = Instant::now();
                    if let Err(e) = handle.emit(EVENT_PROGRESS, &p) {
                        log::debug!("could not report the move's progress: {e}");
                    }
                }
                !CANCEL.load(Ordering::SeqCst)
            };
            let moved = m.move_files(folder.as_deref().map(Path::new), &mut report)?;
            let mut apply_error = None;
            if moved.as_ref().is_some_and(|moved| moved.copied) && in_sync && m.settings().auto_apply {
                let game = m.game().ok().map(|g| g.root().to_path_buf());
                if game.is_some_and(|g| one_drive(m.paths().files(), &g) == Some(true)) {
                    // The game folder can use links to the files now.
                    apply_error = m.redeploy().err().map(|e| e.to_string());
                }
            }
            Ok((moved, m.paths().downloads_dir(), snapshot(m, apply_error)))
        })
        .await;
    let (moved, downloads, library) = result?;
    state.downloads.set_dir(downloads);
    Ok(MoveResult { moved, library })
}

#[tauri::command]
pub fn storage_move_cancel() {
    log::info!("moving the mod files: Cancel was pressed");
    CANCEL.store(true, Ordering::SeqCst);
}

/// The folder could not be reached. Without `folder` it is looked for in its
/// old place again (the drive is connected now); with one, that is (or holds)
/// the folder DCMM marked. The answer says whether the files are there.
#[tauri::command]
pub async fn storage_find(state: State<'_, AppState>, folder: Option<String>) -> CmdResult<LibraryState> {
    let (downloads, library) = state
        .run(move |m| {
            if let Some(folder) = folder {
                m.find_files(Path::new(&folder))?;
            }
            let ready = m.paths().files_ready();
            log::info!("the folder with the mod files {}", if ready { "is there again" } else { "is still not there" });
            let apply_error = if ready { apply_if_auto(m) } else { None };
            Ok((ready.then(|| m.paths().downloads_dir()), snapshot(m, apply_error)))
        })
        .await?;
    if let Some(downloads) = downloads {
        state.downloads.set_dir(downloads);
    }
    Ok(library)
}

/// Gives up a folder that cannot be reached; the mods have to be downloaded
/// again.
#[tauri::command]
pub async fn storage_forget(state: State<'_, AppState>) -> CmdResult<LibraryState> {
    let (downloads, library) = state
        .run(|m| {
            m.forget_files()?;
            Ok((m.paths().downloads_dir(), snapshot(m, None)))
        })
        .await?;
    state.downloads.set_dir(downloads);
    Ok(library)
}

/// Deletes one kind of files: "versions", "snapshots", "cache" or "logs".
#[tauri::command]
pub async fn storage_clear(app: AppHandle, state: State<'_, AppState>, kind: String) -> CmdResult<StorageState> {
    match kind.as_str() {
        "versions" | "snapshots" => {
            let snapshots = kind == "snapshots";
            state.run(move |m| m.delete_backups(snapshots)).await?;
        }
        "cache" => {
            let gone = storage::empty_folder(&state.data_dir.join("cache"));
            log::info!("cleared DCMM's cache ({gone} files); the picture cache follows at the next start");
            if !web_cache_dirs(&app).is_empty() {
                let flag = cache_flag(&state);
                std::fs::write(&flag, b"").map_err(|e| CmdError::new("io", format!("could not write {}: {e}", flag.display())))?;
            }
        }
        "logs" => {
            let gone = delete_old_logs(&state.log_dir);
            log::info!("deleted {gone} old log file(s)");
        }
        other => return Err(CmdError::invalid(format!("unknown kind of files: {other}"))),
    }
    read_state(&app, &state).await
}

/// Every log file but the one being written.
fn delete_old_logs(dir: &Path) -> usize {
    let Ok(read) = std::fs::read_dir(dir) else { return 0 };
    let mut gone = 0;
    for entry in read.flatten() {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if !name.ends_with(".log") || name == "dcmm.log" {
            continue;
        }
        match std::fs::remove_file(entry.path()) {
            Ok(()) => gone += 1,
            Err(e) => log::warn!("could not delete {}: {e}", entry.path().display()),
        }
    }
    gone
}

/// Takes DCMM's files out of the game folder and places them again.
#[tauri::command]
pub async fn redeploy(state: State<'_, AppState>) -> CmdResult<LibraryState> {
    state
        .run(|m| {
            if running_game_of(m).is_some() {
                return Err(dcmm_core::Error::invalid("Close Deadlock first: it has the mod files open."));
            }
            m.redeploy()?;
            Ok(snapshot(m, None))
        })
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_belongs_to_the_drive_it_is_mounted_on() {
        assert!(on_drive(Path::new("/mnt/games/Deadlock"), Path::new("/mnt/games")));
        assert!(on_drive(Path::new("/mnt/games"), Path::new("/")));
        assert!(!on_drive(Path::new("/mnt/games2/x"), Path::new("/mnt/games")));
        let dir = tempfile::tempdir().unwrap();
        // Containers can hide their mounts, so only a known answer is checked.
        if let Some(same) = one_drive(dir.path(), dir.path()) {
            assert!(same);
        }
    }

    #[test]
    fn only_old_log_files_are_deleted() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["dcmm.log", "dcmm_2026-12-01.log", "notes.txt"] {
            std::fs::write(dir.path().join(name), "x").unwrap();
        }
        assert_eq!(delete_old_logs(dir.path()), 1);
        assert!(dir.path().join("dcmm.log").exists() && dir.path().join("notes.txt").exists());
        assert_eq!(delete_old_logs(&dir.path().join("none")), 0);
    }
}
