//! Backups: addons snapshots and previous versions of updated mods.

use crate::error::CmdResult;
use crate::state::{apply_if_auto, snapshot, AppState, LibraryState};
use dcmm_core::backup::{ModBackup, Snapshot};
use serde::Serialize;
use tauri::State;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Backups {
    pub snapshots: Vec<Snapshot>,
    pub mod_backups: Vec<ModBackup>,
}

fn collect(m: &dcmm_core::Manager) -> Backups {
    Backups {
        snapshots: m.list_snapshots(),
        mod_backups: m.list_mod_backups(),
    }
}

#[tauri::command]
pub async fn list_backups(state: State<'_, AppState>) -> CmdResult<Backups> {
    state.run(|m| Ok(collect(m))).await
}

#[tauri::command]
pub async fn create_snapshot(state: State<'_, AppState>, label: String) -> CmdResult<Backups> {
    state
        .run(move |m| {
            m.create_snapshot(&label)?;
            Ok(collect(m))
        })
        .await
}

/// Puts a snapshot back into the addons folder. The library itself is not
/// changed, so the UI may report pending changes afterwards.
#[tauri::command]
pub async fn restore_snapshot(state: State<'_, AppState>, id: String) -> CmdResult<LibraryState> {
    state
        .run(move |m| {
            m.restore_snapshot(&id)?;
            Ok(snapshot(m, None))
        })
        .await
}

#[tauri::command]
pub async fn delete_snapshot(state: State<'_, AppState>, id: String) -> CmdResult<Backups> {
    state
        .run(move |m| {
            m.delete_snapshot(&id)?;
            Ok(collect(m))
        })
        .await
}

/// Brings back the version of a mod that was installed before its last update.
#[tauri::command]
pub async fn restore_mod_backup(state: State<'_, AppState>, id: String) -> CmdResult<LibraryState> {
    state
        .run(move |m| {
            m.restore_mod_backup(&id)?;
            let apply_error = apply_if_auto(m);
            Ok(snapshot(m, apply_error))
        })
        .await
}

#[tauri::command]
pub async fn delete_mod_backup(state: State<'_, AppState>, id: String) -> CmdResult<Backups> {
    state
        .run(move |m| {
            m.delete_mod_backup(&id)?;
            Ok(collect(m))
        })
        .await
}
