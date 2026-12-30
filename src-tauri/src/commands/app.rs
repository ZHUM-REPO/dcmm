//! Start-up data, settings, small JSON stores and "open this for me" helpers.

use crate::commands::library::TakingStep;
use crate::error::{CmdError, CmdResult};
use crate::services::links::{self, Link};
use crate::services::opening::{self, Thing};
use crate::services::{system_notice, vanilla};
use crate::services::updater::UpdateStatus;
use crate::state::{self, apply_if_auto, lock, look_first, snapshot, AppState, FilesComing, LibraryState};
use dcmm_core::interchange::Import;
use dcmm_core::keeping::{self, Damage};
use dcmm_core::manager::GameStatus;
use dcmm_core::model::Settings;
use dcmm_core::presence::{self, Facts, Phase, Preset, Shown, Usual};
use dcmm_core::vpk::{self, Joined};
use dcmm_core::util;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter as _, Manager, State};

/// Everything the UI needs to draw its first frame.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bootstrap {
    pub version: String,
    pub platform: &'static str,
    pub data_dir: String,
    pub log_dir: String,
    pub rar_supported: bool,
    pub settings: Settings,
    pub game: GameStatus,
    pub library: LibraryState,
    /// Known hero names (for assigning a hero to a mod by hand).
    pub hero_names: Vec<String>,
    /// Files of DCMM's own that could not be read at this start.
    pub damaged: Vec<Damage>,
    /// Somebody started DCMM as an administrator.
    pub elevated: bool,
}

#[tauri::command]
pub async fn bootstrap(state: State<'_, AppState>) -> CmdResult<Bootstrap> {
    let data_dir = state.data_dir.display().to_string();
    let log_dir = state.log_dir.display().to_string();
    state
        .run(move |m| {
            // After an update of the game all mods are held against its files
            // again. The window does not wait for that.
            m.await_first_look();
            Ok(Bootstrap {
                version: env!("DCMM_VERSION").to_string(),
                platform: std::env::consts::OS,
                data_dir,
                log_dir,
                rar_supported: cfg!(feature = "rar"),
                settings: m.settings().clone(),
                game: m.game_status(),
                hero_names: m.heroes().names(),
                damaged: m.damaged().to_vec(),
                elevated: crate::services::pc::is_elevated(),
                library: snapshot(m, None),
            })
        })
        .await
}

/// Settings plus everything that can change as a side effect of saving them.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsSaved {
    pub settings: Settings,
    pub game: GameStatus,
    pub library: LibraryState,
}

pub fn apply_log_level(level: &str) {
    let filter = match level {
        "error" => log::LevelFilter::Error,
        "warn" => log::LevelFilter::Warn,
        "debug" => log::LevelFilter::Debug,
        "trace" => log::LevelFilter::Trace,
        _ => log::LevelFilter::Info,
    };
    log::set_max_level(filter);
}

#[tauri::command]
pub async fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> CmdResult<SettingsSaved> {
    let before = state.run(|m| Ok(m.settings().clone())).await?;
    let mut saved = state
        .run(move |m| {
            // Switched off again: a start from Steam has the mods at once.
            let with_mods_again = m.settings().vanilla_from_steam && !settings.vanilla_from_steam;
            let before = m.settings();
            let placed_changes = before.auto_fix_mods != settings.auto_fix_mods || before.combine_tables != settings.combine_tables || before.live_view != settings.live_view;
            m.update_settings(settings)?;
            if with_mods_again {
                if let Err(e) = m.enable_mods() {
                    log::warn!("mods could not be switched on for a start from Steam: {e}");
                }
            }
            // Fixing outdated mods by itself, putting the changes of several
            // together and the live view change what goes into the game.
            let apply_error = if placed_changes { apply_if_auto(m) } else { None };
            Ok(SettingsSaved {
                settings: m.settings().clone(),
                game: m.game_status(),
                library: snapshot(m, apply_error),
            })
        })
        .await?;
    apply_log_level(&saved.settings.log_level);
    if saved.settings.vanilla_from_steam && !before.vanilla_from_steam {
        let app = app.clone();
        if let Err(e) = tauri::async_runtime::spawn_blocking(move || vanilla::settle(&app, "switched on in the settings")).await {
            log::error!("setting gameinfo.gi back crashed: {e}");
        }
        saved.game = state.run(|m| Ok(m.game_status())).await?;
    }
    if saved.settings.zoom != before.zoom {
        if let Some(window) = app.get_webview_window(crate::MAIN_WINDOW) {
            super::appearance::apply_zoom(&window, saved.settings.zoom);
        }
    }
    state.downloads.set_limit(saved.settings.concurrent_downloads);
    if saved.settings.discord != before.discord || saved.settings.only_mods != before.only_mods {
        state.discord.wake();
    }
    if before.notifications && !saved.settings.notifications {
        system_notice::forget(&app);
    }
    // "Switch held mods on" may just have been turned on.
    crate::services::hold::watch_for_release(&app);
    if saved.settings.update_channel != before.update_channel {
        log::info!("selfupdate: new versions come from {} now (so far from {})", saved.settings.update_channel, before.update_channel);
        let (app, download) = (app.clone(), saved.settings.auto_update_app);
        tauri::async_runtime::spawn(async move { app.state::<AppState>().updater.check(&app, download).await });
    }
    Ok(saved)
}

/// Shows a notification of the system. `true`: it only goes to Windows'
/// notification center. An error says why it stays unseen.
#[tauri::command]
pub async fn notify(app: AppHandle, state: State<'_, AppState>, title: String, body: String) -> CmdResult<bool> {
    let paths = state.run(|m| Ok(m.paths().clone())).await?;
    log::info!("notifications: \"{title}\"");
    let shown = tauri::async_runtime::spawn_blocking(move || system_notice::show(&app, &paths, &title, &body)).await.map_err(CmdError::internal)?;
    shown.map_err(|e| CmdError::new("notifications", e))
}

/// Something broke before the window's page could draw anything
/// (`src/lib/early.ts`). With this the page has asked for something, so
/// `window_thread` knows that it is not simply empty.
#[tauri::command]
pub fn ui_broken(why: String) {
    let why: String = why.chars().take(3000).collect();
    log::error!("DCMM's window could not be drawn: {}", why.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" | "));
}

/// Called once the UI has subscribed to events. Returns links that
/// arrived earlier and starts installing files passed on the command line.
/// It waits for the library, so not on the thread that draws the window.
#[tauri::command(async)]
pub fn ui_ready(app: AppHandle) -> Vec<Link> {
    log::debug!("UI is ready");
    links::install_startup_files(&app);
    // Mods held back in an earlier run are switched on now, or once the game
    // is closed.
    crate::services::hold::watch_for_release(&app);
    crate::services::follow::watch(&app);
    links::take_pending(&app)
}

/// The links that were clicked since the UI asked last.
#[tauri::command]
pub fn take_links(app: AppHandle) -> Vec<Link> {
    links::take_pending(&app)
}

/// Opens one of DCMM's or the game's folders in the file manager.
#[tauri::command]
pub async fn open_folder(
    state: State<'_, AppState>,
    kind: String,
) -> CmdResult<()> {
    let data_dir = state.data_dir.clone();
    let log_dir = state.log_dir.clone();
    let path: PathBuf = state
        .run(move |m| {
            Ok(match kind.as_str() {
                "data" => data_dir,
                "logs" => log_dir,
                "mods" => m.paths().mods_dir(),
                "backups" => m.paths().backups_dir(),
                "game" => m.game()?.root().to_path_buf(),
                "addons" => m.game()?.addons(),
                "cfg" => m.game()?.cfg_dir(),
                other => match other.strip_prefix("mod:") {
                    Some(id) => {
                        let id = m.get_mod(id)?.id.clone();
                        m.paths().mod_dir(&id)
                    }
                    None => return Err(dcmm_core::Error::invalid(format!("unknown folder: {other}"))),
                },
            })
        })
        .await?;
    if !path.exists() {
        std::fs::create_dir_all(&path)
            .map_err(|e| CmdError::new("io", format!("could not create {}: {e}", path.display())))?;
    }
    log::info!("opening folder {}", path.display());
    let failed = format!("could not open {}", path.display());
    opening::open(Thing::Folder(path)).await.map_err(|e| CmdError::new("io", format!("{failed}: {e}")))
}

/// Shows a VPK that DCMM did not put in the addons folder in the file
/// manager, selected. Only such files can be shown this way.
#[tauri::command]
pub async fn reveal_unmanaged(state: State<'_, AppState>, file: String) -> CmdResult<()> {
    let path: PathBuf = state
        .run(move |m| {
            let found = m.unmanaged_details()?.into_iter().find(|f| f.name == file);
            match found {
                Some(f) => Ok(PathBuf::from(f.path)),
                None => Err(dcmm_core::Error::invalid(format!("{file} is not an unmanaged VPK in the addons folder"))),
            }
        })
        .await?;
    log::info!("showing {} in the file manager", path.display());
    let failed = format!("could not show {}", path.display());
    opening::open(Thing::Shown(path)).await.map_err(|e| CmdError::new("io", format!("{failed}: {e}")))
}

/// Shows a mod's VPK in the game's addons folder in the file manager.
#[tauri::command]
pub async fn reveal_deployed(state: State<'_, AppState>, id: String) -> CmdResult<()> {
    let paths = state.run(move |m| m.deployed_paths(&id)).await?;
    let Some(first) = paths.first() else {
        return Err(CmdError::invalid(
            "this mod is not in the game folder now: switch it on (and apply the change) first",
        ));
    };
    log::info!("showing {} in the file manager", first.display());
    opening::open(Thing::Shown(first.clone())).await.map_err(|e| CmdError::new("io", format!("could not show {}: {e}", first.display())))
}

/// Saves a mod as one VPK where the user chose to, for a friend or another
/// mod manager.
#[tauri::command]
pub async fn save_vpk(state: State<'_, AppState>, id: String, path: String) -> CmdResult<Joined> {
    let (parts, own) = state.run(move |m| Ok((m.vpks_to_join(&id)?, m.paths().mods_dir()))).await?;
    let path = vpk_path(&path, &own)?;
    let shown = path.display().to_string();
    let joined = tauri::async_runtime::spawn_blocking(move || vpk::join(&parts, &path)).await.map_err(CmdError::internal)?.map_err(CmdError::from)?;
    log::info!("a mod was saved as one VPK to {shown}: {} file(s), {} bytes, {} left out because an earlier VPK has them", joined.files, joined.size, joined.covered);
    Ok(joined)
}

/// Only under a `.vpk` name, only by its full path, and not among the files
/// DCMM keeps itself.
fn vpk_path(path: &str, own: &Path) -> CmdResult<PathBuf> {
    let mut path = PathBuf::from(path);
    if !path.is_absolute() || path.file_name().is_none() || path.starts_with(own) {
        return Err(CmdError::invalid("choose another place to save the VPK"));
    }
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("vpk")) {
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        name.push(".vpk");
        path.set_file_name(name);
    }
    Ok(path)
}

/// Opens a web page in the default browser. Only `https://` is accepted.
#[tauri::command]
pub async fn open_external(url: String) -> CmdResult<()> {
    if dcmm_core::gamebanana::https_host(&url).is_none() {
        return Err(CmdError::invalid("only https:// links can be opened"));
    }
    log::info!("opening {url}");
    opening::open(Thing::Link(url.clone())).await.map_err(|e| CmdError::new("io", format!("could not open {url}: {e}")))
}

/// Last lines of the newest log file, for the log viewer in Settings.
#[tauri::command]
pub async fn read_log(state: State<'_, AppState>, lines: Option<usize>) -> CmdResult<String> {
    const MAX_BYTES: u64 = 512 * 1024;
    let wanted = lines.unwrap_or(400).clamp(1, 5000);
    let dir = state.log_dir.clone();
    tauri::async_runtime::spawn_blocking(move || {
        use std::io::{Read, Seek, SeekFrom};
        let newest = std::fs::read_dir(&dir)
            .map_err(|e| CmdError::new("io", format!("could not list {}: {e}", dir.display())))?
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "log"))
            .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok());
        let Some(entry) = newest else {
            return Ok(String::new());
        };
        let mut file = std::fs::File::open(entry.path())
            .map_err(|e| CmdError::new("io", format!("could not open the log file: {e}")))?;
        let len = file.metadata().map(|m| m.len()).unwrap_or(0);
        if len > MAX_BYTES {
            file.seek(SeekFrom::Start(len - MAX_BYTES)).map_err(|e| CmdError::new("io", format!("could not read the log file: {e}")))?;
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes)
            .map_err(|e| CmdError::new("io", format!("could not read the log file: {e}")))?;
        let text = String::from_utf8_lossy(&bytes);
        let all: Vec<&str> = text.lines().collect();
        let start = all.len().saturating_sub(wanted);
        Ok(all[start..].join("\n"))
    })
    .await
    .map_err(CmdError::internal)?
}

/// The small documents the interface may keep. A name that is not here is
/// refused, so a new store has to be added (a test compares this list with
/// what the interface asks for).
const STORES: [&str; 9] = ["themes", "crosshairs", "servers", "ui", "favorites", "counts", "nsfw-choices", "shortcuts", "player-pages"];
const MAX_STORE_BYTES: usize = 1024 * 1024;

/// A document that was damaged when the window asked for it.
const DAMAGED: &str = "store://damaged";

fn store_path(state: &AppState, name: &str) -> CmdResult<PathBuf> {
    Ok(state.data_dir.join("store").join(format!("{}.json", store_name(name)?)))
}

fn store_name(name: &str) -> CmdResult<&'static str> {
    STORES.into_iter().find(|known| *known == name).ok_or_else(|| CmdError::invalid(format!("unknown store: {name}")))
}

/// Reads one of the small JSON documents owned by the UI.
#[tauri::command]
pub fn store_get(app: AppHandle, state: State<'_, AppState>, name: String) -> CmdResult<Option<Value>> {
    let what = store_name(&name)?;
    let read = keeping::read_document(&store_path(&state, what)?, what);
    let mut unread = state.unread.lock().unwrap_or_else(|e| e.into_inner());
    match read {
        Ok((value, damage)) => {
            unread.remove(what);
            if let Some(damage) = damage {
                app.emit(DAMAGED, damage).map_err(CmdError::internal)?;
            }
            Ok(value)
        }
        Err(e) => {
            log::error!("{what}: could not be read, so nothing is saved over it: {e}");
            unread.insert(what);
            Err(e.into())
        }
    }
}

#[tauri::command]
pub fn store_set(state: State<'_, AppState>, name: String, value: Value) -> CmdResult<()> {
    let what = store_name(&name)?;
    if state.unread.lock().unwrap_or_else(|e| e.into_inner()).contains(what) {
        return Err(CmdError::new("unread", "This was not saved: what was there before could not be read, and saving would replace it. Close DCMM, open it again and try once more."));
    }
    let size = serde_json::to_vec(&value).map(|v| v.len()).unwrap_or(usize::MAX);
    if size > MAX_STORE_BYTES {
        return Err(CmdError::invalid("that is too much data to save"));
    }
    util::write_json(&store_path(&state, what)?, &value).map_err(CmdError::from)
}

/// Exports the library as a Mod Interchange bundle, which other mod managers
/// (Deadlock Mod Manager, Grimoire) can import, in a new folder inside
/// `destination`. Crosshairs are DCMM's saved crosshair presets.
#[tauri::command]
pub async fn export_interchange(
    state: State<'_, AppState>,
    destination: String,
    profiles: bool,
    crosshairs: bool,
) -> CmdResult<dcmm_core::interchange::ExportSummary> {
    let presets = if crosshairs { Some(crosshair_presets(&state)?) } else { None };
    let options = dcmm_core::interchange::ExportOptions {
        profiles,
        crosshairs: presets,
        manager_version: env!("DCMM_VERSION").to_string(),
    };
    let destination = PathBuf::from(destination);
    state.run(move |m| dcmm_core::interchange::export(m, &destination, &options)).await
}

/// The saved crosshair presets as interchange crosshairs (their convars).
fn crosshair_presets(state: &AppState) -> CmdResult<Vec<dcmm_core::interchange::IxCrosshair>> {
    let saved = util::read_json::<Vec<Value>>(&store_path(state, "crosshairs")?)
        .map_err(CmdError::from)?
        .unwrap_or_default();
    let mut out = Vec::new();
    for (index, preset) in saved.iter().enumerate() {
        let name = preset.get("name").and_then(Value::as_str).unwrap_or("Crosshair").to_string();
        let id = preset.get("id").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| index.to_string());
        let Some(crosshair) = preset.get("crosshair").cloned().and_then(|c| serde_json::from_value::<dcmm_core::crosshair::Crosshair>(c).ok()) else {
            log::warn!("interchange: the crosshair preset \"{name}\" could not be read and is left out");
            continue;
        };
        let convars = crosshair
            .commands()
            .iter()
            .filter_map(|line| line.split_once(' ').map(|(k, v)| (k.to_string(), v.to_string())))
            .collect();
        out.push(dcmm_core::interchange::IxCrosshair { key: format!("crosshair:{id}"), name, active: false, convars });
    }
    Ok(out)
}

/// What a Mod Interchange bundle (its folder or its mod-interchange.json)
/// holds, and what importing it would do.
#[tauri::command]
pub async fn preview_interchange(state: State<'_, AppState>, path: String) -> CmdResult<dcmm_core::interchange::ImportPreview> {
    let path = PathBuf::from(path);
    state
        .run(move |m| {
            let bundle = dcmm_core::interchange::read_bundle(&path)?;
            Ok(dcmm_core::interchange::preview_import(m, &bundle))
        })
        .await
}

/// The result of an import, with the library after it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportDone {
    pub result: dcmm_core::interchange::ImportResult,
    pub library: LibraryState,
}

/// Imports the chosen mods (and profiles and crosshairs) of a Mod
/// Interchange bundle. Refused while Deadlock runs, as the game folder may
/// change. Crosshairs are added to the saved crosshair presets.
#[tauri::command]
pub async fn import_interchange(
    app: AppHandle,
    state: State<'_, AppState>,
    path: String,
    options: dcmm_core::interchange::ImportOptions,
) -> CmdResult<ImportDone> {
    if let Some(process) = crate::services::hold::game_process_async(&state.manager).await {
        log::info!("import refused: Deadlock is running as {process}");
        return Err(CmdError::invalid("Deadlock is running: close it, then import"));
    }
    let path = PathBuf::from(path);
    let manager = state.manager.clone();
    // Dozens of mods take a while. Others get the library in between.
    let work = move || -> dcmm_core::Result<_> {
        let _coming = FilesComing::begin();
        let bundle = dcmm_core::interchange::read_bundle(&path)?;
        let mut import = Import::begin(&lock(&manager), &bundle, &options);
        let (of, total) = import.all();
        let tell = |step, done, bytes| TakingStep { step, done, of, bytes, total }.tell(&app);
        tell("files", 0, 0);
        while state::step(&manager, |m| import.bring_next(m))? {
            let (done, bytes) = import.done();
            tell("files", done, bytes);
        }
        let ids = import.new_ids().to_vec();
        look_first(&manager, &ids, &mut |done| TakingStep { step: "look", done, of: ids.len(), bytes: total, total }.tell(&app));
        state::step(&manager, |m| {
            let result = import.finish(m)?;
            let apply_error = if result.imported.is_empty() { None } else { apply_if_auto(m) };
            Ok((result, snapshot(m, apply_error)))
        })
    };
    let (result, library) = tauri::async_runtime::spawn_blocking(work).await.map_err(CmdError::internal)??;
    if !result.crosshairs.is_empty() {
        add_crosshair_presets(&state, &result.crosshairs)?;
    }
    Ok(ImportDone { result, library })
}

/// Adds imported crosshairs to the saved presets, leaving out ones that are
/// there already (same name and values) and ones that cannot be read.
fn add_crosshair_presets(state: &AppState, crosshairs: &[dcmm_core::interchange::IxCrosshair]) -> CmdResult<()> {
    let path = store_path(state, "crosshairs")?;
    let mut saved = util::read_json::<Vec<Value>>(&path).map_err(CmdError::from)?.unwrap_or_default();
    let mut added = 0;
    for crosshair in crosshairs {
        let code: Vec<String> = crosshair.convars.iter().map(|(k, v)| format!("{k} {v}")).collect();
        let Ok(parsed) = dcmm_core::crosshair::Crosshair::parse(&code.join("; ")) else {
            log::warn!("interchange: the crosshair \"{}\" has no settings DCMM knows and is left out", crosshair.name);
            continue;
        };
        let value = serde_json::to_value(parsed).map_err(CmdError::internal)?;
        if saved.iter().any(|p| p.get("name").and_then(Value::as_str) == Some(&crosshair.name) && p.get("crosshair") == Some(&value)) {
            continue;
        }
        saved.push(serde_json::json!({ "id": util::new_id("crosshair"), "name": crosshair.name, "crosshair": value }));
        added += 1;
    }
    if added > 0 {
        util::write_json(&path, &saved).map_err(CmdError::from)?;
        log::info!("interchange: added {added} crosshair preset(s)");
    }
    Ok(())
}

/// Opens a bundle folder that DCMM exported (and nothing else).
#[tauri::command]
pub async fn open_export_folder(path: String) -> CmdResult<()> {
    let folder = PathBuf::from(&path);
    let exported = folder
        .file_name()
        .is_some_and(|n| n.to_string_lossy().starts_with("deadlock-mods-export-"));
    if !exported || !folder.is_dir() {
        return Err(CmdError::invalid("that is not a folder DCMM exported"));
    }
    log::info!("opening folder {}", folder.display());
    let failed = format!("could not open {}", folder.display());
    opening::open(Thing::Folder(folder)).await.map_err(|e| CmdError::new("io", format!("{failed}: {e}")))
}

/// What is known about DCMM's own updates.
#[tauri::command]
pub fn app_update_status(state: State<'_, AppState>) -> UpdateStatus {
    state.updater.status()
}

/// Looks for a newer DCMM now. With automatic updates on, a newer version is
/// also downloaded; it is installed at the next start.
#[tauri::command]
pub async fn app_update_check(app: AppHandle, state: State<'_, AppState>) -> CmdResult<UpdateStatus> {
    let download = state.run(|m| Ok(m.settings().auto_update_app)).await?;
    log::info!("selfupdate: check requested from the window (download: {download})");
    state.updater.check(&app, download).await;
    Ok(state.updater.status())
}

/// Closes DCMM and installs the downloaded update right away.
#[tauri::command(async)]
pub fn app_update_install_now(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    state
        .updater
        .install_now(&app)
        .map_err(|message| CmdError::new("update", message))
}

#[cfg(test)]
mod tests {
    use super::{vpk_path, STORES};
    use std::path::Path;

    #[test]
    fn a_vpk_is_saved_where_the_user_chose_to_and_nowhere_else() {
        let root = if cfg!(windows) { "C:\\" } else { "/" };
        let own = Path::new(root).join("dcmm").join("mods");
        let at = |parts: &[&str]| parts.iter().fold(Path::new(root).to_path_buf(), |p, part| p.join(part)).display().to_string();
        assert!(vpk_path(&at(&["x", "Blue suit"]), &own).unwrap().ends_with("Blue suit.vpk"));
        assert!(vpk_path(&at(&["x", "v1.2"]), &own).unwrap().ends_with("v1.2.vpk"));
        assert!(vpk_path(&at(&["x", "a.VPK"]), &own).unwrap().ends_with("a.VPK"));
        assert!(vpk_path("a.vpk", &own).is_err() && vpk_path("", &own).is_err());
        assert!(vpk_path(&at(&["dcmm", "mods", "a", "u00.vpk"]), &own).is_err());
    }

    /// The names the interface passes to `storeGet` and `storeSet`.
    fn stores_in(text: &str, names: &mut std::collections::BTreeSet<String>) {
        for call in ["storeGet", "storeSet"] {
            for part in text.split(call).skip(1) {
                // storeGet<Type>("name") or storeSet("name", value)
                let after = if part.starts_with('<') { part.split_once(">(").map_or("", |(_, rest)| rest) } else { part.strip_prefix('(').unwrap_or("") };
                if let Some(name) = after.trim_start().strip_prefix('"').and_then(|rest| rest.split('"').next()) {
                    names.insert(name.to_string());
                }
            }
        }
    }

    /// The preview backend takes any name, so a store that is missing from
    /// the list only fails in the real app: this test fails first.
    #[test]
    fn every_store_the_interface_uses_is_allowed() {
        let mut found = std::collections::BTreeSet::new();
        stores_in(r#"api.storeGet<unknown[]>("themes"); void api.storeSet("ui", x); storeGet: <T>(name: string) => call("store_get")"#, &mut found);
        assert_eq!(found.iter().map(String::as_str).collect::<Vec<_>>(), ["themes", "ui"], "the test reads the calls");

        let mut names = std::collections::BTreeSet::new();
        let mut folders = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src")];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                } else if matches!(path.extension().and_then(|e| e.to_str()), Some("ts" | "tsx")) {
                    stores_in(&std::fs::read_to_string(&path).unwrap(), &mut names);
                }
            }
        }
        assert!(names.len() >= 5, "the interface's store calls were not found: {names:?}");
        for name in &names {
            assert!(STORES.contains(&name.as_str()), "the interface uses the store \"{name}\", which store_get and store_set refuse");
        }

        // The preview backend refuses the same names, so the interface
        // checks meet the same rule: its list has to be this one.
        let mock = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/lib/mock.ts")).unwrap();
        let list = mock.split_once("const STORES = [").and_then(|(_, rest)| rest.split_once(']')).map(|(list, _)| list).expect("the preview backend's list of stores");
        let preview: Vec<&str> = list.split(',').map(|s| s.trim().trim_matches('"')).filter(|s| !s.is_empty()).collect();
        assert_eq!(preview, STORES, "the preview backend's stores differ from the app's");
    }
}

/// What Discord shows right now, for Settings.
#[tauri::command]
pub fn discord_status(state: State<'_, AppState>) -> crate::services::discord::DiscordStatus {
    state.discord.status()
}

/// The texts for Discord: the usual ones, and how these settings would look.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscordTexts {
    usual: BTreeMap<Phase, Usual>,
    examples: BTreeMap<Phase, Shown>,
    game_picture: &'static str,
}

/// `hero` is the one the examples are played with.
#[tauri::command]
pub async fn discord_texts(state: State<'_, AppState>, settings: presence::Settings, hero: String) -> CmdResult<DiscordTexts> {
    state
        .run(move |m| {
            let modded = m.game_status().gameinfo.is_some_and(|g| g.patched);
            let profile = m.profiles().active();
            let facts = Facts { mods_on: modded.then(|| profile.enabled_count()), profile: profile.name.clone(), portrait: true, since: 0 };
            Ok(DiscordTexts { usual: presence::usual(), examples: presence::examples(&settings.sanitized(), &hero, &facts), game_picture: crate::services::discord::GAME })
        })
        .await
}

/// A preset for Discord as a code to give away.
#[tauri::command]
pub fn discord_preset_code(preset: Preset) -> CmdResult<String> {
    Ok(preset.code()?)
}

/// What is in a code somebody gave the player; nothing is kept yet.
#[tauri::command]
pub fn discord_preset_read(code: String) -> CmdResult<Preset> {
    Ok(Preset::from_code(&code)?)
}
