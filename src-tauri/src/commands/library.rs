//! Installed mods: enabling, ordering, editing, importing and profiles.

use crate::error::{CmdError, CmdResult};
use crate::services::links::{self, ImportOutcome};
use crate::state::{snapshot, AppState, FilesComing, LibraryState};
use dcmm_core::conflicts::Overlap;
use dcmm_core::fonts::ModFont;
use dcmm_core::heroes;
use dcmm_core::manager::{ModPatch, UnitFiles};
use dcmm_core::model::{LocalModRequest, LocalPreview, ModKind, ReplaceRequest, UnmanagedFile};
use dcmm_core::{vpk, Manager};
use serde::Serialize;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub async fn get_library(state: State<'_, AppState>) -> CmdResult<LibraryState> {
    state.run(|m| Ok(snapshot(m, None))).await
}

/// Holds the mods that changed, or all of them after an update of the game,
/// against the game's files. Gives the library as it is after that; it is free
/// for others meanwhile.
#[tauri::command]
pub async fn look_at_mods(state: State<'_, AppState>) -> CmdResult<LibraryState> {
    let find = |m: &mut Manager| {
        m.await_first_look();
        Ok(m.unseen())
    };
    let waiting = state.run(find).await?;
    if !waiting.is_empty() {
        state.look_first(waiting, |_| ()).await;
    }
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

/// The fonts a mod brings, and whether the game has them.
#[tauri::command]
pub async fn mod_fonts(state: State<'_, AppState>, id: String) -> CmdResult<Vec<ModFont>> {
    state.run(move |m| m.mod_fonts(&id)).await
}

/// One of them, to show what it looks like.
#[tauri::command]
pub async fn mod_font_bytes(state: State<'_, AppState>, id: String, file: String) -> CmdResult<tauri::ipc::Response> {
    state.run(move |m| Ok(tauri::ipc::Response::new(m.mod_font_bytes(&id, &file)?))).await
}

/// Puts a mod's fonts into the game with it, or keeps them out.
#[tauri::command]
pub async fn set_mod_fonts(state: State<'_, AppState>, id: String, on: bool) -> CmdResult<LibraryState> {
    state.change(move |m| m.set_mod_fonts(&id, on)).await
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
pub async fn remove_mods(app: AppHandle, state: State<'_, AppState>, ids: Vec<String>) -> CmdResult<LibraryState> {
    let removed = ids.clone();
    let library = state.change(move |m| m.remove_many(&ids).map(|_| ())).await?;
    state.downloads.cancel_updates_of(&app, &removed);
    Ok(library)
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
pub async fn remove_mod(app: AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<LibraryState> {
    let removed = [id.clone()];
    let library = state.change(move |m| m.remove_mod(&id)).await?;
    state.downloads.cancel_updates_of(&app, &removed);
    Ok(library)
}

#[tauri::command]
pub async fn remove_all_mods(app: AppHandle, state: State<'_, AppState>) -> CmdResult<LibraryState> {
    let removed: Vec<String> = state.run(|m| Ok(m.mods().iter().map(|m| m.id.clone()).collect())).await?;
    let library = state.change(|m| m.clear_all().map(|_| ())).await?;
    state.downloads.cancel_updates_of(&app, &removed);
    Ok(library)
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

/// What a skin would share with the hero's skins that are on. Asked before it
/// is switched on beside them.
#[tauri::command]
pub async fn skin_overlaps(state: State<'_, AppState>, id: String) -> CmdResult<Vec<Overlap>> {
    state.run(move |m| m.skin_overlaps(&id)).await
}

/// Switches a skin on beside the hero's others, above or below them in the
/// load order (`on_top`), or where it stands.
#[tauri::command]
pub async fn add_skin(state: State<'_, AppState>, id: String, on_top: Option<bool>) -> CmdResult<LibraryState> {
    state.change(move |m| m.add_skin(&id, on_top)).await
}

/// Files packed inside an installed mod (up to 5000 per VPK).
/// The maps a mod brings, for opening one of them.
#[tauri::command]
pub async fn mod_maps(state: State<'_, AppState>, id: String) -> CmdResult<Vec<String>> {
    state.run(move |m| m.mod_maps(&id)).await
}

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

/// Tells the window how far the files of the game's folder are.
pub const EVENT_TAKING: &str = "library://taking";
/// It hears that no more often than this.
const TELL_EVERY: Duration = Duration::from_millis(150);

/// How far mods are on their way into the library: VPKs of the game's folder,
/// or those of another mod manager.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TakingStep {
    /// They are brought (`files`), or held against the game's own (`look`).
    pub step: &'static str,
    /// How many of them are done, and of how many.
    pub done: usize,
    pub of: usize,
    /// The bytes that are there, and all of them.
    pub bytes: u64,
    pub total: u64,
}

impl TakingStep {
    pub fn tell(self, app: &AppHandle) {
        if let Err(e) = app.emit(EVENT_TAKING, self) {
            log::warn!("the window does not hear how far the mods are: {e}");
        }
    }
}

/// What became of the VPKs.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TakenOver {
    pub library: LibraryState,
    pub taken: usize,
    /// The name of a file, and why it stays what it was.
    pub failed: Vec<(String, String)>,
}

/// Turns VPKs that were copied into the addons folder by hand into regular
/// library mods. That can take a while, with big mods on a slow drive: the
/// library is free for others meanwhile, and the window hears how far it is.
#[tauri::command]
pub async fn import_unmanaged(app: AppHandle, state: State<'_, AppState>, files: Vec<String>) -> CmdResult<TakenOver> {
    refuse_while_game_runs(&state, "take files from the game folder").await?;
    let _coming = FilesComing::begin();
    let waiting = state.run(move |m| m.taking(&files)).await?;
    let (of, total) = (waiting.len(), waiting.iter().map(|one| one.size).sum::<u64>());
    log::info!("taking {of} file(s) of the game's folder into the library, {total} bytes");
    let (mut taken, mut failed, mut before) = (Vec::new(), Vec::new(), 0);
    for (done, one) in waiting.into_iter().enumerate() {
        let (name, size, began) = (one.name.clone(), one.size, Instant::now());
        let at = move |bytes| TakingStep { step: "files", done, of, bytes: before + bytes, total };
        at(0).tell(&app);
        let teller = app.clone();
        let brought = tauri::async_runtime::spawn_blocking(move || {
            let mut last = Instant::now();
            let result = one.bring(&mut |bytes| {
                if last.elapsed() >= TELL_EVERY {
                    last = Instant::now();
                    at(bytes).tell(&teller);
                }
            });
            result.map(|()| one.clone()).inspect_err(|_| one.done())
        });
        let added = match brought.await {
            Ok(Ok(one)) => {
                log::debug!("{name}: {size} bytes are there after {} ms", began.elapsed().as_millis());
                let take = move |m: &mut Manager| {
                    let added = m.take_over(&one);
                    one.done();
                    added
                };
                state.run(take).await
            }
            Ok(Err(e)) => Err(e.into()),
            Err(e) => Err(CmdError::internal(e)),
        };
        match added {
            Ok(installed) => taken.push(installed.id),
            Err(e) => {
                log::warn!("{name} stays what it was: {}", e.message);
                failed.push((name, e));
            }
        }
        before += size;
    }
    let first = failed.first().map(|(_, e)| e.clone());
    if let (true, Some(e)) = (taken.is_empty(), first) {
        return Err(e);
    }
    let of = taken.len();
    let look = move |done| TakingStep { step: "look", done, of, bytes: total, total };
    look(0).tell(&app);
    state.look_first(taken, move |done| look(done).tell(&app)).await;
    let library = state.change(|_| Ok(())).await?;
    Ok(TakenOver { library, taken: of, failed: failed.into_iter().map(|(name, e)| (name, e.message)).collect() })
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
    if !state.run(|m| Ok(m.settings().wait_while_game_runs)).await? {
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
                kind: heroes::kind_of(paths()),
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

/// Sets the groups of mods of the active profile, all at once.
#[tauri::command]
pub async fn groups_set(state: State<'_, AppState>, groups: Vec<dcmm_core::groups::Group>) -> CmdResult<LibraryState> {
    state.change(move |m| m.set_groups(groups)).await
}

/// Gives another profile the groups of the active one.
#[tauri::command]
pub async fn groups_copy(state: State<'_, AppState>, to: String) -> CmdResult<LibraryState> {
    state.change(move |m| m.copy_groups(&to)).await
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

/// Lets the skins of every hero take turns, or ends all shuffles.
#[tauri::command]
pub async fn shuffle_all(state: State<'_, AppState>, on: bool, own_look: bool) -> CmdResult<dcmm_core::shuffle::Shuffle> {
    state.run(move |m| m.shuffle_all(on, own_look)).await
}

// -- sharing a profile --------------------------------------------------------

/// A profile ready to be shared.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shared {
    pub name: String,
    /// To paste somewhere.
    pub code: String,
    pub mods: usize,
    /// Mods that are on but were added from the player's own files.
    pub left_out: usize,
}

/// The code of a profile: its mods that are on, in load order.
#[tauri::command]
pub async fn share_profile(state: State<'_, AppState>, id: String) -> CmdResult<Shared> {
    state
        .run(move |m| {
            let (shared, left_out) = m.share_profile(&id)?;
            Ok(Shared { code: dcmm_core::share::encode(&shared)?, name: shared.name, mods: shared.mods.len(), left_out })
        })
        .await
}

/// Writes a profile as a file into `folder` and returns its path.
#[tauri::command]
pub async fn share_save(state: State<'_, AppState>, id: String, folder: String) -> CmdResult<String> {
    state
        .run(move |m| {
            let (shared, _) = m.share_profile(&id)?;
            let folder = std::path::PathBuf::from(folder);
            if !folder.is_dir() {
                return Err(dcmm_core::Error::invalid(format!("{} is not a folder", folder.display())));
            }
            let path = folder.join(format!("{}.dcmm-profile.json", dcmm_core::util::sanitize_file_name(&shared.name)));
            dcmm_core::util::write_json(&path, &shared)?;
            log::info!("profile \"{}\" written to {}", shared.name, path.display());
            Ok(path.display().to_string())
        })
        .await
}

/// A shared profile that was read, with its text for the import.
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    pub preview: dcmm_core::share::Preview,
    /// The profile as text: what `share_import` takes.
    pub text: String,
}

/// Reads a shared profile from a pasted code or from a file.
#[tauri::command]
pub async fn share_open(state: State<'_, AppState>, text: Option<String>, path: Option<String>) -> CmdResult<Opened> {
    let text = match (text, path) {
        (Some(text), _) => text,
        (None, Some(path)) => {
            let path = std::path::PathBuf::from(path);
            let size = std::fs::metadata(&path).map(|m| m.len()).map_err(|e| CmdError::new("io", format!("could not read {}: {e}", path.display())))?;
            if size > 1024 * 1024 {
                return Err(CmdError::invalid("this file is too large to be a shared profile"));
            }
            std::fs::read_to_string(&path).map_err(|e| CmdError::new("io", format!("could not read {}: {e}", path.display())))?
        }
        (None, None) => return Err(CmdError::invalid("paste a profile code or choose a file")),
    };
    state
        .run(move |m| {
            let shared = dcmm_core::share::decode(&text)?;
            let text = serde_json::to_string(&shared).map_err(|e| dcmm_core::Error::invalid(e.to_string()))?;
            Ok(Opened { preview: m.preview_share(&shared), text })
        })
        .await
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShareImported {
    pub imported: dcmm_core::share::Imported,
    pub library: LibraryState,
}

/// Makes a new profile from a shared one and switches to it.
#[tauri::command]
pub async fn share_import(state: State<'_, AppState>, text: String, name: String) -> CmdResult<ShareImported> {
    state
        .run(move |m| {
            let shared = dcmm_core::share::decode(&text)?;
            let imported = m.import_share(&shared, &name)?;
            let apply_error = crate::state::apply_if_auto(m);
            Ok(ShareImported { imported, library: crate::state::snapshot(m, apply_error) })
        })
        .await
}
