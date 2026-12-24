//! The 3D preview: which models a mod changes, and one of them with
//! everything on it, ready to be drawn.

use crate::error::{CmdError, CmdResult};
use crate::state::AppState;
use dcmm_core::preview::{self, Shown, With};
use tauri::ipc::Response;
use tauri::State;

/// The models there is something to see of in a mod.
#[tauri::command]
pub async fn preview_models(state: State<'_, AppState>, id: String) -> CmdResult<Vec<Shown>> {
    let about = id.clone();
    let (units, game) = state.run(move |m| Ok((m.preview_units(&id)?, m.preview_game()))).await?;
    let models = tauri::async_runtime::spawn_blocking(move || preview::models(&units, &game)).await.map_err(CmdError::internal)?;
    log::debug!("preview: mod {about} changes {} model(s)", models.len());
    Ok(models)
}

/// A model with its materials and textures, as the bytes the window draws from.
#[tauri::command]
pub async fn preview_scene(state: State<'_, AppState>, id: String, unit: usize, path: String, look: usize, with: With) -> CmdResult<Response> {
    let (sources, own) = state.run(move |m| m.preview_sources(&id, unit, with)).await?;
    let about = path.clone();
    let scene = tauri::async_runtime::spawn_blocking(move || preview::scene(&sources, own, &path, look)).await.map_err(CmdError::internal)?;
    match scene {
        Ok(bytes) => Ok(Response::new(bytes)),
        Err(e) => {
            log::warn!("preview: {about} ({with:?}) could not be shown: {e}");
            Err(CmdError::new("preview", e))
        }
    }
}
