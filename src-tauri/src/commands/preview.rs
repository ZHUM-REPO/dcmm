//! The 3D preview: which models a mod changes, and one of them with
//! everything on it, ready to be drawn. And what is made here: skins with
//! other colors or fewer parts, and pictures of a hero for the game's interface.

use crate::error::{CmdError, CmdResult};
use crate::services::downloads::EVENT_LIBRARY;
use crate::services::hold;
use crate::state::{apply_if_auto, lock, snapshot, AppState, SharedManager};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use dcmm_core::covers::{self, Cover};
use dcmm_core::heroplay::{self, Choices};
use dcmm_core::heropics::{self, PicturesRequest};
use dcmm_core::model::InstalledMod;
use dcmm_core::moves::{self, Moves};
use dcmm_core::particles::{self, Named};
use dcmm_core::preview::{self, Shown, With};
use dcmm_core::recolored::{self, PaintFrom, PaintRequest};
use dcmm_core::{util, vpk};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use tauri::ipc::Response;
use tauri::{AppHandle, Emitter, Manager, State};

/// How far the painting of a skin is.
pub const EVENT_PAINT: &str = "preview://painting";

/// The models there is something to see of in a mod.
#[tauri::command]
pub async fn preview_models(state: State<'_, AppState>, id: String) -> CmdResult<Vec<Shown>> {
    let about = id.clone();
    let (units, game, heroes) = state.run(move |m| Ok((m.preview_units(&id)?, m.preview_game(), m.heroes().clone()))).await?;
    let look = move || {
        let mut models = preview::models(&units, &game);
        heroplay::add_heroes(&mut models, &units, &game, &heroes);
        models
    };
    let models = tauri::async_runtime::spawn_blocking(look).await.map_err(CmdError::internal)?;
    log::debug!("preview: mod {about} changes {} model(s)", models.len());
    Ok(models)
}

/// A picture DCMM made of a mod that has none.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverView {
    mod_id: String,
    mark: String,
    picture: String,
}

fn covers_dir(state: &AppState) -> std::path::PathBuf {
    state.data_dir.join("cache").join("covers")
}

/// The pictures DCMM made of mods without one.
#[tauri::command]
pub async fn covers(state: State<'_, AppState>) -> CmdResult<Vec<CoverView>> {
    let folder = covers_dir(&state);
    let mods: HashSet<String> = state.run(|m| Ok(m.mods().iter().map(|m| m.id.clone()).collect())).await?;
    let found = tauri::async_runtime::spawn_blocking(move || covers::read(&folder, &mods)).await.map_err(CmdError::internal)?;
    log::debug!("covers: {} picture(s) of mods without one of their own", found.len());
    Ok(found.into_iter().map(|c| CoverView { mod_id: c.mod_id, mark: c.mark, picture: format!("data:image/jpeg;base64,{}", STANDARD.encode(c.jpeg)) }).collect())
}

/// Keeps one, given as a `data:` address.
#[tauri::command]
pub async fn cover_save(state: State<'_, AppState>, mod_id: String, mark: String, picture: String) -> CmdResult<()> {
    let folder = covers_dir(&state);
    let jpeg = picture.strip_prefix("data:image/jpeg;base64,").and_then(|text| STANDARD.decode(text).ok()).ok_or_else(|| CmdError::invalid("this is not a JPEG picture"))?;
    tauri::async_runtime::spawn_blocking(move || covers::write(&folder, &Cover { mod_id, mark, jpeg })).await.map_err(CmdError::internal)??;
    Ok(())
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
/// from. `plain`: a skin changed with DCMM as it was before.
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

/// The animations a model can be shown in, or of these names which it has.
#[tauri::command]
pub async fn preview_moves(state: State<'_, AppState>, from: PaintFrom, path: String, with: With, plain: Option<bool>, only: Option<Vec<String>>) -> CmdResult<Moves> {
    let shelf = state.run(move |m| m.preview_shelf(&from, with, plain.unwrap_or(false))).await?;
    let about = path.clone();
    let look = move || {
        let only = only.unwrap_or_default();
        let mut moves = moves::list(&shelf.sources, &path, &only)?;
        if only.is_empty() && !moves.list.is_empty() {
            heroplay::name_moves(&shelf, &path, &mut moves.list);
        }
        Ok::<Moves, String>(moves)
    };
    let moves = tauri::async_runtime::spawn_blocking(look).await.map_err(CmdError::internal)?;
    moves.map_err(|e| {
        log::warn!("preview: the animations of {about} could not be listed: {e}");
        CmdError::new("preview", e)
    })
}

/// One of them, as the matrices the window moves the model with.
#[tauri::command]
pub async fn preview_move(state: State<'_, AppState>, from: PaintFrom, path: String, with: With, plain: Option<bool>, clip: String) -> CmdResult<Response> {
    let (sources, _) = state.run(move |m| m.preview_sources(&from, with, plain.unwrap_or(false))).await?;
    let about = clip.clone();
    let poses = tauri::async_runtime::spawn_blocking(move || moves::poses(&sources, &path, &clip)).await.map_err(CmdError::internal)?;
    poses.map(Response::new).map_err(|e| {
        log::warn!("preview: {about} could not be shown: {e}");
        CmdError::new("preview", e)
    })
}

/// Effects on a model, as the bytes the window plays them from: those it
/// shows by itself, those that go with an animation (`clip`), or a chosen one.
#[tauri::command]
pub async fn preview_effects(state: State<'_, AppState>, from: PaintFrom, path: String, with: With, plain: Option<bool>, clip: Option<String>, effect: Option<String>) -> CmdResult<Response> {
    let shelf = state.run(move |m| m.preview_shelf(&from, with, plain.unwrap_or(false))).await?;
    let about = effect.as_ref().or(clip.as_ref()).unwrap_or(&path).clone();
    let read = move || {
        let named = match (effect, clip) {
            (Some(effect), _) => Some(vec![Named::set_up(&effect, "")]),
            (None, Some(clip)) => Some(heroplay::with_move(&shelf, &path, &clip)?),
            (None, None) => None,
        };
        particles::these(&shelf.sources, shelf.own, &path, named.as_deref())
    };
    let effects = tauri::async_runtime::spawn_blocking(read).await.map_err(CmdError::internal)?;
    effects.map(Response::new).map_err(|e| {
        log::warn!("preview: the effects of {about} could not be read: {e}");
        CmdError::new("preview", e)
    })
}

/// The effects a hero can be shown with, ability by ability.
#[tauri::command]
pub async fn preview_choices(state: State<'_, AppState>, from: PaintFrom, path: String, with: With, plain: Option<bool>) -> CmdResult<Vec<Choices>> {
    let shelf = state.run(move |m| m.preview_shelf(&from, with, plain.unwrap_or(false))).await?;
    let about = path.clone();
    let choices = tauri::async_runtime::spawn_blocking(move || heroplay::choices(&shelf, &path)).await.map_err(CmdError::internal)?;
    choices.map_err(|e| {
        log::warn!("preview: the effects of the hero with {about} could not be listed: {e}");
        CmdError::new("preview", e)
    })
}

/// A mod that was made here, or changed again.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Made {
    pub id: String,
    pub name: String,
    /// It waits for Deadlock to close before it is switched on.
    pub held: bool,
    pub on: bool,
}

/// Puts a mod made here into the library, the way added mods are: switched
/// off while Deadlock runs or when "Switch new mods on" is off. One that
/// exists (`again`) keeps its state, and is not touched while the game holds
/// its files.
pub(crate) async fn add_made(app: AppHandle, again: bool, make: impl FnOnce(&AppHandle, &SharedManager, bool) -> CmdResult<InstalledMod> + Send + 'static) -> CmdResult<Made> {
    let state = app.state::<AppState>();
    if again {
        if let Some(process) = hold::game_process_async(&state.manager).await {
            log::info!("changing a mod made here refused: Deadlock is running as {process}");
            return Err(CmdError::invalid("Deadlock is running: close it, then save, or save it as another one"));
        }
    }
    let running = hold::must_hold_async(&state.manager).await.is_some();
    let manager = state.manager.clone();
    let teller = app.clone();
    let made = tauri::async_runtime::spawn_blocking(move || -> CmdResult<Made> {
        let wanted_on = lock(&manager).settings().enable_new_mods;
        let made = make(&teller, &manager, wanted_on && !running)?;
        let mut m = lock(&manager);
        let held = !again && wanted_on && running;
        if held {
            m.mark_held(&made.id)?;
        }
        let apply_error = if running { None } else { apply_if_auto(&mut m) };
        let library = snapshot(&mut m, apply_error);
        let on = library.profiles.active().entries.iter().any(|e| e.mod_id == made.id && e.enabled);
        if let Err(e) = teller.emit(EVENT_LIBRARY, &library) {
            log::warn!("could not notify the UI about \"{}\": {e}", made.name);
        }
        Ok(Made { id: made.id, name: made.name, held, on })
    })
    .await
    .map_err(CmdError::internal)??;
    if made.held {
        hold::watch_for_release(&app);
    }
    Ok(made)
}

/// Makes a skin with other colors or without some of its parts, or changes one
/// made this way again.
#[tauri::command]
pub async fn paint_skin(app: AppHandle, request: PaintRequest) -> CmdResult<Made> {
    add_made(app, request.replace.is_some(), move |app, manager, on| {
        let (job, folder) = {
            let mut m = lock(manager);
            (m.paint_job(&request.from)?, m.paths().tmp_dir().join(util::new_id("colors")))
        };
        let step = |done: usize, of: usize| {
            if let Err(e) = app.emit(EVENT_PAINT, [done, of]) {
                log::warn!("could not report how far the painting is: {e}");
            }
        };
        let mut changed = recolored::change(&job.sources, job.own, &request.model, &request.recolor, &request.hidden, &step).map_err(|e| CmdError::new("colors", e))?;
        if request.pictures {
            changed.extend(recolored::paint_pictures(&job.sources, &job.pictures, &request.recolor));
        }
        let file = folder.join("changes.vpk");
        let result = vpk::write_vpk(&file, &changed).and_then(|()| {
            drop(changed);
            lock(manager).add_painted(&job, &file, &request, on)
        });
        if let Err(e) = util::remove_dir_if_exists(&folder) {
            log::warn!("could not clean up {}: {e}", folder.display());
        }
        result.map_err(CmdError::from)
    })
    .await
}

/// The pictures of a hero, as the game has them or as a mod shows them.
#[tauri::command]
pub async fn hero_pictures(state: State<'_, AppState>, hero: String, id: Option<String>) -> CmdResult<Response> {
    let pictures = state.run(move |m| m.read_hero_pictures(&hero, id.as_deref())).await?;
    Ok(Response::new(heropics::pack(&pictures)))
}

/// Pictures a player chose for a hero.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChosenPictures {
    hero: String,
    name: String,
    pictures: Vec<ChosenPicture>,
    cover: Option<String>,
    replace: Option<String>,
    drop: Vec<heropics::Kind>,
}

#[derive(Debug, Deserialize)]
pub struct ChosenPicture {
    kind: heropics::Kind,
    /// Red, green, blue and opacity of every pixel, as base64.
    pixels: String,
}

/// Makes a mod out of them, or puts them into one made this way.
#[tauri::command]
pub async fn save_hero_pictures(app: AppHandle, request: ChosenPictures) -> CmdResult<Made> {
    let pictures = request
        .pictures
        .into_iter()
        .map(|p| Ok((p.kind, STANDARD.decode(p.pixels.as_bytes()).map_err(|_| CmdError::invalid("a picture did not arrive whole"))?)))
        .collect::<CmdResult<Vec<_>>>()?;
    let request = PicturesRequest { hero: request.hero, name: request.name, pictures, cover: request.cover, replace: request.replace, drop: request.drop };
    add_made(app, request.replace.is_some(), move |_, manager, on| Ok(lock(manager).save_hero_pictures(&request, on)?)).await
}
