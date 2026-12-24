//! The page for making mods: what is followed, and what is done with it.

use crate::error::{CmdError, CmdResult};
use crate::services::follow::{self, FollowView};
use crate::state::{apply_if_auto, lock, snapshot, AppState, LibraryState};
use dcmm_core::follow::{self as core, Follow, Kind};
use dcmm_core::util;
use serde::{Deserialize, Serialize};
use std::path::Path;
use tauri::{AppHandle, State};
use tauri_plugin_opener::OpenerExt;

#[tauri::command]
pub async fn follows(state: State<'_, AppState>) -> CmdResult<Vec<FollowView>> {
    Ok(follow::view(&state))
}

/// What to follow: for a mod that is in the library, or a new one with a name.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FollowRequest {
    path: String,
    kind: Kind,
    mod_id: Option<String>,
    name: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Followed {
    follows: Vec<FollowView>,
    library: LibraryState,
}

/// Follows a VPK or a folder. A new mod is made of what is there now.
#[tauri::command]
pub async fn follow_add(app: AppHandle, state: State<'_, AppState>, request: FollowRequest) -> CmdResult<Followed> {
    log::info!("follow: {} ({:?}) for {}", request.path, request.kind, request.mod_id.as_deref().unwrap_or("a new mod"));
    let known = follow::view(&state).into_iter().find(|f| Path::new(&f.follow.path) == Path::new(&request.path) && request.mod_id.as_deref() != Some(f.follow.mod_id.as_str()));
    if known.is_some() {
        return Err(CmdError::invalid("That is followed already, for another mod."));
    }
    let (manager, data) = (state.manager.clone(), state.data_dir.clone());
    let made = tauri::async_runtime::spawn_blocking(move || -> dcmm_core::Result<(Follow, LibraryState)> {
        let path = Path::new(&request.path);
        let mark = core::mark(request.kind, path)?;
        if let Some(id) = &request.mod_id {
            // The watch takes the first build.
            let mut m = lock(&manager);
            m.can_take_builds(id)?;
            return Ok((Follow::new(id, &request.path, request.kind), snapshot(&mut m, None)));
        }
        let work = data.join("tmp").join(util::new_id("follow"));
        let made = core::pack(request.kind, path, &work).and_then(|vpk| {
            let mut m = lock(&manager);
            let made = m.take_build(None, &request.name, &vpk, path)?;
            let apply_error = apply_if_auto(&mut m);
            Ok((made.id, snapshot(&mut m, apply_error)))
        });
        let _ = util::remove_dir_if_exists(&work);
        let (id, library) = made?;
        let mut follow = Follow::new(&id, &request.path, request.kind);
        follow.note(mark, util::now_unix(), None);
        Ok((follow, library))
    });
    let (new, library) = made.await.map_err(CmdError::internal)??;
    follow::change(&state, |all| all.put(new));
    follow::watch(&app);
    Ok(Followed { follows: follow::view(&state), library })
}

/// Goes on looking, or stops for now.
#[tauri::command]
pub async fn follow_set(app: AppHandle, state: State<'_, AppState>, mod_id: String, on: bool) -> CmdResult<Vec<FollowView>> {
    log::info!("follow: mod {mod_id} is {}", if on { "looked at again" } else { "no longer looked at" });
    follow::change(&state, |all| all.get(&mod_id).map(|f| f.on = on)).ok_or_else(|| CmdError::invalid("This mod is not followed."))?;
    follow::watch(&app);
    Ok(follow::view(&state))
}

/// Takes the present state once more, changed or not.
#[tauri::command]
pub async fn follow_again(app: AppHandle, state: State<'_, AppState>, mod_id: String) -> CmdResult<Vec<FollowView>> {
    log::info!("follow: mod {mod_id} is to be taken over again");
    let again = |f: &mut Follow| {
        f.taken = None;
        f.on = true;
    };
    follow::change(&state, |all| all.get(&mod_id).map(again)).ok_or_else(|| CmdError::invalid("This mod is not followed."))?;
    follow::watch(&app);
    Ok(follow::view(&state))
}

/// Shows what is followed for a mod in the file manager.
#[tauri::command]
pub async fn follow_show(app: AppHandle, state: State<'_, AppState>, mod_id: String) -> CmdResult<()> {
    let found = follow::change(&state, |all| all.get(&mod_id).cloned()).ok_or_else(|| CmdError::invalid("This mod is not followed."))?;
    let path = Path::new(&found.path);
    let shown = match found.kind {
        // While it is away, the folder it is to be in.
        Kind::Vpk if path.is_file() => app.opener().reveal_item_in_dir(path),
        Kind::Vpk => app.opener().open_path(path.parent().unwrap_or(path).display().to_string(), None::<&str>),
        Kind::Folder => app.opener().open_path(&found.path, None::<&str>),
    };
    shown.map_err(|e| CmdError::new("open", format!("{} could not be shown: {e}", found.path)))
}

/// Forgets what was followed for a mod. The mod stays as it is.
#[tauri::command]
pub async fn follow_end(state: State<'_, AppState>, mod_id: String) -> CmdResult<Vec<FollowView>> {
    log::info!("follow: mod {mod_id} is no longer followed");
    follow::change(&state, |all| all.list.retain(|f| f.mod_id != mod_id));
    Ok(follow::view(&state))
}
