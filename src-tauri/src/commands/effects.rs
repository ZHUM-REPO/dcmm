//! The effects of a hero's abilities and weapon: finding their colors, and a
//! mod with others.

use super::preview::{add_made, Made, EVENT_PAINT};
use crate::error::{CmdError, CmdResult};
use crate::state::{lock, AppState};
use dcmm_core::herofx::{EffectsRequest, Group};
use dcmm_core::{util, vpk};
use tauri::{AppHandle, Emitter, State};

/// The effects of a hero with their colors, by ability.
#[tauri::command]
pub async fn hero_effects(state: State<'_, AppState>, hero: String) -> CmdResult<Vec<Group>> {
    let about = hero.clone();
    let place = state.run(move |m| m.effects_place(&hero)).await?;
    let listed = tauri::async_runtime::spawn_blocking(move || place.list()).await.map_err(CmdError::internal)?;
    listed.map_err(|e| {
        log::warn!("effects: those of {about} could not be found: {e}");
        CmdError::new("effects", e)
    })
}

/// Makes a mod out of colors the player chose, or gives one made this way others.
#[tauri::command]
pub async fn save_hero_effects(app: AppHandle, request: EffectsRequest) -> CmdResult<Made> {
    add_made(app, request.replace.is_some(), move |app, manager, on| {
        let (place, folder) = {
            let mut m = lock(manager);
            (m.effects_place(&request.hero)?, m.paths().tmp_dir().join(util::new_id("effects")))
        };
        let step = |done: usize, of: usize| {
            if let Err(e) = app.emit(EVENT_PAINT, [done, of]) {
                log::warn!("could not report how far the painting is: {e}");
            }
        };
        let files = place.build(&request.colors, &step).map_err(|e| {
            log::warn!("effects: a mod for {} could not be made: {e}", request.hero);
            CmdError::invalid(e)
        })?;
        let count = files.len();
        let file = folder.join("effects.vpk");
        let result = vpk::write_vpk(&file, &files).and_then(|()| {
            drop(files);
            lock(manager).add_hero_effects(&request, &file, count, on)
        });
        if let Err(e) = util::remove_dir_if_exists(&folder) {
            log::warn!("could not clean up {}: {e}", folder.display());
        }
        result.map_err(CmdError::from)
    })
    .await
}
