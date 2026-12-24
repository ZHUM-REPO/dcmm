//! The sounds of a hero: finding them, hearing them, and a mod with others
//! in their place.

use super::preview::{add_made, Made};
use crate::error::{CmdError, CmdResult};
use crate::state::{lock, AppState};
use dcmm_core::herosounds::{Listed, SoundsRequest};
use dcmm_core::{util, vpk};
use std::borrow::Cow;
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, State};

/// The sounds of a hero in groups. `id`: a mod with sounds of this hero that
/// is to be changed.
#[tauri::command]
pub async fn hero_sounds(state: State<'_, AppState>, hero: String, id: Option<String>) -> CmdResult<Listed> {
    let about = hero.clone();
    let place = state.run(move |m| m.sound_place(&hero, id.as_deref())).await?;
    let listed = tauri::async_runtime::spawn_blocking(move || place.list()).await.map_err(CmdError::internal)?;
    match listed {
        Ok(listed) => {
            log::debug!("sounds: {about} has {} in {} group(s), {} replaced by the mod", listed.groups.iter().map(|g| g.events.len()).sum::<usize>(), listed.groups.len(), listed.own.len());
            Ok(listed)
        }
        Err(e) => {
            log::warn!("sounds: those of {about} could not be found: {e}");
            Err(CmdError::new("sounds", e))
        }
    }
}

/// One sound to play. The first byte says whether it repeats, the second
/// how many channels it has, two are nothing; an MP3 or a WAV follows.
#[tauri::command]
pub async fn hero_sound(state: State<'_, AppState>, hero: String, id: Option<String>, path: String) -> CmdResult<Response> {
    let about = path.clone();
    let place = state.run(move |m| m.sound_place(&hero, id.as_deref())).await?;
    let sound = tauri::async_runtime::spawn_blocking(move || place.sound(&path)).await.map_err(CmdError::internal)?;
    match sound {
        Ok(s) => Ok(Response::new([&[u8::from(s.looped), s.channels as u8, 0, 0][..], &s.playable].concat())),
        Err(e) => {
            log::warn!("sounds: {about} cannot be played: {e}");
            Err(CmdError::new("sounds", e))
        }
    }
}

/// Makes a mod out of sounds the player chose, or puts them into one made
/// this way. The request is one block of bytes ([`SoundsRequest::unpack`]).
#[tauri::command]
pub async fn save_hero_sounds(app: AppHandle, request: Request<'_>) -> CmdResult<Made> {
    let bytes = match request.body() {
        InvokeBody::Raw(bytes) => Cow::Borrowed(bytes.as_slice()),
        // How they arrive when the window has to take the slower way.
        InvokeBody::Json(value) => Cow::Owned(value.as_array().map(|a| a.iter().filter_map(|v| Some(v.as_u64()? as u8)).collect()).unwrap_or_default()),
    };
    let request = SoundsRequest::unpack(&bytes).map_err(CmdError::invalid)?;
    drop(bytes);
    add_made(app, request.replace.is_some(), move |_, manager, on| {
        let (place, folder) = {
            let mut m = lock(manager);
            (m.sound_place(&request.hero, request.replace.as_deref())?, m.paths().tmp_dir().join(util::new_id("sounds")))
        };
        let files = place.build(&request).map_err(|e| {
            log::warn!("sounds: a mod for {} could not be made: {e}", request.hero);
            CmdError::invalid(e)
        })?;
        let count = files.len();
        let file = folder.join("sounds.vpk");
        let result = vpk::write_vpk(&file, &files).and_then(|()| {
            drop(files);
            lock(manager).add_hero_sounds(&request, &file, count, on)
        });
        if let Err(e) = util::remove_dir_if_exists(&folder) {
            log::warn!("could not clean up {}: {e}", folder.display());
        }
        result.map_err(CmdError::from)
    })
    .await
}
