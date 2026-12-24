//! The 3D preview: which models a mod changes, and one of them with
//! everything on it, ready to be drawn. And skins with other colors, which
//! are made in it.

use crate::error::{CmdError, CmdResult};
use crate::services::downloads::EVENT_LIBRARY;
use crate::services::hold;
use crate::state::{apply_if_auto, lock, snapshot, AppState};
use dcmm_core::preview::{self, Shown, With};
use dcmm_core::recolored::{self, PaintFrom, PaintRequest};
use dcmm_core::{util, vpk};
use serde::Serialize;
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager, State};

/// How far the painting of a skin is.
pub const EVENT_PAINT: &str = "preview://painting";

/// The models there is something to see of in a mod.
#[tauri::command]
pub async fn preview_models(state: State<'_, AppState>, id: String) -> CmdResult<Vec<Shown>> {
    let about = id.clone();
    let (units, game) = state.run(move |m| Ok((m.preview_units(&id)?, m.preview_game()))).await?;
    let models = tauri::async_runtime::spawn_blocking(move || preview::models(&units, &game)).await.map_err(CmdError::internal)?;
    log::debug!("preview: mod {about} changes {} model(s)", models.len());
    Ok(models)
}

/// The model of a hero as the game has it.
#[tauri::command]
pub async fn preview_hero(state: State<'_, AppState>, hero: String) -> CmdResult<Vec<Shown>> {
    let name = hero.clone();
    let (code, game) = state.run(move |m| Ok((m.hero_code(&hero), m.preview_game()))).await?;
    let code = code.ok_or_else(|| CmdError::new("preview", format!("{name} is not a hero DCMM knows")))?;
    let model = tauri::async_runtime::spawn_blocking(move || preview::hero_model(&game, &code)).await.map_err(CmdError::internal)?;
    model.map(|m| vec![m]).map_err(|e| {
        log::warn!("preview: the model of {name} could not be found: {e}");
        CmdError::new("preview", e)
    })
}

/// A model with its materials and textures, as the bytes the window draws
/// from. `plain`: a skin with changed colors as it was before.
#[tauri::command]
pub async fn preview_scene(state: State<'_, AppState>, from: PaintFrom, path: String, look: usize, with: With, plain: Option<bool>) -> CmdResult<Response> {
    let (sources, own) = state.run(move |m| m.preview_sources(&from, with, plain.unwrap_or(false))).await?;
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

/// A skin that was made or got other colors.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Painted {
    pub id: String,
    pub name: String,
    /// It waits for Deadlock to close before it is switched on.
    pub held: bool,
    pub on: bool,
}

/// Makes a skin with other colors, or gives one made this way new colors.
#[tauri::command]
pub async fn paint_skin(app: AppHandle, request: PaintRequest) -> CmdResult<Painted> {
    let state = app.state::<AppState>();
    let running = hold::must_hold_async(&state.manager).await;
    if request.replace.is_some() {
        if let Some(process) = hold::game_process_async(&state.manager).await {
            log::info!("changing the colors of a skin refused: Deadlock is running as {process}");
            return Err(CmdError::invalid("Deadlock is running: close it, then save these colors, or save them as another skin"));
        }
    }
    let manager = state.manager.clone();
    let teller = app.clone();
    let done = tauri::async_runtime::spawn_blocking(move || -> Result<Painted, CmdError> {
        let (job, folder) = {
            let mut m = lock(&manager);
            (m.paint_job(&request.from)?, m.paths().tmp_dir().join(util::new_id("colors")))
        };
        let step = |done: usize, of: usize| {
            if let Err(e) = teller.emit(EVENT_PAINT, [done, of]) {
                log::warn!("could not report how far the painting is: {e}");
            }
        };
        let painted = recolored::paint(&job.sources, job.own, &request.model, &request.recolor, &step).map_err(|e| CmdError::new("colors", e))?;
        let file = folder.join("colors.vpk");
        let result = vpk::write_vpk(&file, &painted).and_then(|()| {
            drop(painted);
            let mut m = lock(&manager);
            let wanted_on = m.settings().enable_new_mods;
            let on = wanted_on && running.is_none();
            let made = m.add_painted(&job, &file, &request, on)?;
            let new = request.replace.is_none();
            let held = new && wanted_on && running.is_some();
            if held {
                m.mark_held(&made.id)?;
            }
            let apply_error = if running.is_some() { None } else { apply_if_auto(&mut m) };
            let library = snapshot(&mut m, apply_error);
            let on = library.profiles.active().entries.iter().any(|e| e.mod_id == made.id && e.enabled);
            if let Err(e) = teller.emit(EVENT_LIBRARY, &library) {
                log::warn!("could not notify the UI about the new skin: {e}");
            }
            Ok(Painted { id: made.id, name: made.name, held, on })
        });
        if let Err(e) = util::remove_dir_if_exists(&folder) {
            log::warn!("could not clean up {}: {e}", folder.display());
        }
        result.map_err(CmdError::from)
    })
    .await
    .map_err(CmdError::internal)??;
    if done.held {
        hold::watch_for_release(&app);
    }
    Ok(done)
}
