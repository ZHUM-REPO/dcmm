//! Installed mods: enabling, ordering, editing, importing and profiles.

use crate::error::{CmdError, CmdResult};
use crate::services::links::{self, ImportOutcome};
use crate::state::{lock, snapshot, AppState, LibraryState};
use dcmm_core::heroes;
use dcmm_core::manager::{ModPatch, UnitFiles};
use dcmm_core::model::{LocalModRequest, LocalPreview, ModKind, ReplaceRequest, UnmanagedFile};
use dcmm_core::vpk;
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, State};

#[tauri::command]
pub async fn get_library(state: State<'_, AppState>) -> CmdResult<LibraryState> {
    state.run(|m| Ok(snapshot(m, None))).await
}

#[tauri::command]
pub async fn set_mod_enabled(
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> CmdResult<LibraryState> {
    state.change(move |m| m.set_enabled(&id, enabled)).await
}

/// Skips a mod's pending update until the author publishes a newer file.
#[tauri::command]
pub async fn skip_update(state: State<'_, AppState>, id: String) -> CmdResult<LibraryState> {
    state.change(move |m| m.skip_update(&id)).await
}

/// Puts one of a mod's files (a variant from its GameBanana page) in use:
/// its VPKs are switched on and those of the files it replaces are
/// switched off.
#[tauri::command]
pub async fn use_mod_file(state: State<'_, AppState>, id: String, file: String) -> CmdResult<LibraryState> {
    state.change(move |m| m.use_file(&id, &file).map(|_| ())).await
}

/// Takes one of a mod's files out of use; another one stays in use.
#[tauri::command]
pub async fn rest_mod_file(state: State<'_, AppState>, id: String, file: String) -> CmdResult<LibraryState> {
    state.change(move |m| m.rest_file(&id, &file).map(|_| ())).await
}

/// Removes one of a mod's files with its VPKs (not its only one).
#[tauri::command]
pub async fn remove_mod_file(state: State<'_, AppState>, id: String, file: String) -> CmdResult<LibraryState> {
    state.change(move |m| m.remove_file(&id, &file).map(|_| ())).await
}

/// Switches the selected mods on or off together.
#[tauri::command]
pub async fn set_mods_enabled_many(
    state: State<'_, AppState>,
    ids: Vec<String>,
    enabled: bool,
) -> CmdResult<LibraryState> {
    state.change(move |m| m.set_many_enabled(&ids, enabled)).await
}

/// Removes the selected mods together.
#[tauri::command]
pub async fn remove_mods(state: State<'_, AppState>, ids: Vec<String>) -> CmdResult<LibraryState> {
    state.change(move |m| m.remove_many(&ids).map(|_| ())).await
}

#[tauri::command]
pub async fn set_all_enabled(state: State<'_, AppState>, enabled: bool) -> CmdResult<LibraryState> {
    state.change(move |m| m.set_all_enabled(enabled)).await
}

/// Moves one of a mod's VPKs to another place in the mod's own order.
#[tauri::command]
pub async fn move_unit(state: State<'_, AppState>, id: String, from: usize, to: usize) -> CmdResult<LibraryState> {
    state.change(move |m| m.move_unit(&id, from, to).map(|_| ())).await
}

#[tauri::command]
pub async fn set_unit_enabled(
    state: State<'_, AppState>,
    id: String,
    unit: usize,
    enabled: bool,
) -> CmdResult<LibraryState> {
    state
        .change(move |m| m.set_unit_enabled(&id, unit, enabled).map(|_| ()))
        .await
}

/// Sets which of a mod's VPKs are used, all at once (the file picker).
#[tauri::command]
pub async fn set_unit_selection(state: State<'_, AppState>, id: String, enabled: Vec<bool>) -> CmdResult<LibraryState> {
    state.change(move |m| m.set_units(&id, &enabled).map(|_| ())).await
}

/// What to do with outdated mods: `fix`, `original` (keep the mod's own
/// files) or `ask`. Applied to the game folder at once when auto-apply is on.
#[tauri::command]
pub async fn set_fix_choice(
    state: State<'_, AppState>,
    ids: Vec<String>,
    choice: dcmm_core::health::FixChoice,
) -> CmdResult<LibraryState> {
    state.change(move |m| m.set_fix_choice(&ids, choice)).await
}

/// Sets the load order of the active profile (first id = highest priority).
#[tauri::command]
pub async fn reorder_mods(state: State<'_, AppState>, order: Vec<String>) -> CmdResult<LibraryState> {
    state.change(move |m| m.reorder(&order)).await
}

#[tauri::command]
pub async fn remove_mod(state: State<'_, AppState>, id: String) -> CmdResult<LibraryState> {
    state.change(move |m| m.remove_mod(&id)).await
}

#[tauri::command]
pub async fn remove_all_mods(state: State<'_, AppState>) -> CmdResult<LibraryState> {
    state.change(|m| m.clear_all().map(|_| ())).await
}

#[tauri::command]
pub async fn patch_mod(
    state: State<'_, AppState>,
    id: String,
    patch: ModPatch,
) -> CmdResult<LibraryState> {
    state
        .change(move |m| m.patch_mod(&id, patch).map(|_| ()))
        .await
}

/// Uses `mod_id` as the skin for `hero` (or the default look for `None`).
#[tauri::command]
pub async fn select_hero_skin(
    state: State<'_, AppState>,
    hero: String,
    mod_id: Option<String>,
) -> CmdResult<LibraryState> {
    state
        .change(move |m| m.select_hero_skin(&hero, mod_id.as_deref()))
        .await
}

/// Files packed inside an installed mod (up to 5000 per VPK).
#[tauri::command]
pub async fn mod_files(state: State<'_, AppState>, id: String) -> CmdResult<Vec<UnitFiles>> {
    state.run(move |m| m.mod_files(&id, 5000)).await
}

/// Installs mod files from disk (file picker or drag and drop).
#[tauri::command]
pub async fn import_files(app: AppHandle, paths: Vec<String>) -> CmdResult<ImportOutcome> {
    if paths.is_empty() {
        return Err(CmdError::invalid("no files were selected"));
    }
    let files: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    Ok(links::install_files(&app, files).await)
}

/// "Add local mod": what the chosen files and folders hold, before adding.
#[tauri::command]
pub async fn preview_local_mod(state: State<'_, AppState>, paths: Vec<String>) -> CmdResult<LocalPreview> {
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    state.run(move |m| m.preview_local(&paths)).await
}

/// "Add local mod": adds the chosen files with the details from the form.
#[tauri::command]
pub async fn add_local_mod(app: AppHandle, request: LocalModRequest) -> CmdResult<ImportOutcome> {
    Ok(links::add_local(&app, request).await)
}

/// "Replace files" on a mod added from files. Refused while Deadlock runs:
/// the game holds the files that would change.
#[tauri::command]
pub async fn replace_local_mod(state: State<'_, AppState>, request: ReplaceRequest) -> CmdResult<LibraryState> {
    if let Some(process) = crate::services::hold::game_process_async(&state.manager).await {
        log::info!("replacing files refused: Deadlock is running as {process}");
        return Err(CmdError::invalid("Deadlock is running: close it, then replace the files"));
    }
    state.change(move |m| m.replace_local(&request).map(|_| ())).await
}

/// Turns VPKs that were copied into the addons folder by hand into regular
/// library mods.
#[tauri::command]
pub async fn import_unmanaged(
    state: State<'_, AppState>,
    files: Vec<String>,
) -> CmdResult<LibraryState> {
    refuse_while_game_runs(&state, "take files from the game folder").await?;
    state
        .change(move |m| m.import_unmanaged(&files).map(|_| ()))
        .await
}

/// The VPKs in the addons folder that DCMM did not put there, with what can
/// be told about each, for reviewing them.
#[tauri::command]
pub async fn list_unmanaged(state: State<'_, AppState>) -> CmdResult<Vec<UnmanagedFile>> {
    state.run(|m| m.unmanaged_details()).await
}

/// Deletes VPKs that DCMM did not put in the addons folder, with their chunk
/// files. The interface asks first: this cannot be undone.
#[tauri::command]
pub async fn delete_unmanaged(state: State<'_, AppState>, files: Vec<String>) -> CmdResult<LibraryState> {
    refuse_while_game_runs(&state, "delete files in the game folder").await?;
    state.change(move |m| m.delete_unmanaged(&files).map(|_| ())).await
}

/// With "Wait for Deadlock to close" on, files in the addons folder are not
/// moved or deleted while the game runs: it keeps them open.
async fn refuse_while_game_runs(state: &State<'_, AppState>, what: &str) -> CmdResult<()> {
    if !lock(&state.manager).settings().wait_while_game_runs {
        return Ok(());
    }
    if let Some(process) = crate::services::hold::game_process_async(&state.manager).await {
        log::info!("refused to {what}: Deadlock is running as {process}");
        return Err(CmdError::new("game_running", format!("Deadlock is running and keeps these files open: close the game, then {what}.")));
    }
    Ok(())
}

/// What a `.vpk` on disk contains (the VPK inspector).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VpkReport {
    pub file_name: String,
    pub version: u32,
    pub entries: usize,
    pub total_size: u64,
    pub chunked: bool,
    pub kind: ModKind,
    pub hero: Option<String>,
    pub folders: Vec<(String, u32)>,
    /// First 5000 files as `(path, size)`.
    pub files: Vec<(String, u64)>,
}

#[tauri::command]
pub async fn inspect_vpk(state: State<'_, AppState>, path: String) -> CmdResult<VpkReport> {
    state
        .run(move |m| {
            let path = PathBuf::from(path);
            let directory = vpk::read_directory(&path)?;
            let paths = || directory.entries.iter().map(|e| e.path.as_str());
            let folders = heroes::folder_counts(paths());
            let mut files: Vec<(String, u64)> = directory
                .entries
                .iter()
                .map(|e| (e.path.clone(), e.size))
                .collect();
            files.sort();
            files.truncate(5000);
            let mut folder_list: Vec<(String, u32)> = folders.clone().into_iter().collect();
            folder_list.sort_by_key(|f| std::cmp::Reverse(f.1));
            Ok(VpkReport {
                file_name: path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                version: directory.version,
                entries: directory.entries.len(),
                total_size: directory.total_size(),
                chunked: directory.max_chunk_index().is_some(),
                kind: heroes::classify(&folders),
                hero: m.heroes().detect(paths()),
                folders: folder_list,
                files,
            })
        })
        .await
}

// -- profiles ---------------------------------------------------------------

#[tauri::command]
pub async fn create_profile(
    state: State<'_, AppState>,
    name: String,
    copy_from: Option<String>,
    activate: bool,
    description: Option<String>,
) -> CmdResult<LibraryState> {
    state
        .change(move |m| {
            let id = m.create_profile(&name, copy_from.as_deref())?;
            if let Some(description) = description.filter(|d| !d.trim().is_empty()) {
                m.edit_profile(&id, &name, &description)?;
            }
            if activate {
                m.set_active_profile(&id)?;
            }
            Ok(())
        })
        .await
}

#[tauri::command]
pub async fn rename_profile(
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> CmdResult<LibraryState> {
    state.change(move |m| m.rename_profile(&id, &name)).await
}

/// Sets a profile's name and its description.
#[tauri::command]
pub async fn edit_profile(state: State<'_, AppState>, id: String, name: String, description: String) -> CmdResult<LibraryState> {
    state.change(move |m| m.edit_profile(&id, &name, &description)).await
}

#[tauri::command]
pub async fn delete_profile(state: State<'_, AppState>, id: String) -> CmdResult<LibraryState> {
    state.change(move |m| m.delete_profile(&id)).await
}

#[tauri::command]
pub async fn set_active_profile(state: State<'_, AppState>, id: String) -> CmdResult<LibraryState> {
    state.change(move |m| m.set_active_profile(&id)).await
}

/// The skins that are shuffled at every modded launch, by hero.
#[tauri::command]
pub async fn shuffle_get(state: State<'_, AppState>) -> CmdResult<dcmm_core::shuffle::Shuffle> {
    state.run(|m| Ok(m.shuffle())).await
}

/// Sets which skins of a hero take part in the shuffle; fewer than two ends it.
#[tauri::command]
pub async fn shuffle_set(state: State<'_, AppState>, hero: String, mods: Vec<String>) -> CmdResult<dcmm_core::shuffle::Shuffle> {
    state.run(move |m| m.set_shuffle(&hero, mods)).await
}
