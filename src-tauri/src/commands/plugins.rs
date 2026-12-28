//! Adding plugins, and what the window needs to answer them.

use crate::error::{CmdError, CmdResult};
use crate::services::links::{self, ImportOutcome};
use crate::services::plugins::{self, Asked};
use crate::state::AppState;
use dcmm_core::game::GamePaths;
use dcmm_core::gamefiles::{self, GameFile};
use dcmm_core::model::{LocalModRequest, LocalPartRef};
use dcmm_core::plugins::{read_file, Manifest, Plugin};
use dcmm_core::util;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::borrow::Cow;
use std::path::PathBuf;
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, Manager, State};

/// The largest VPK a plugin can hand over.
const MOST_MOD: usize = 200 * 1024 * 1024;

#[tauri::command(async)]
pub fn plugins_list(state: State<'_, AppState>) -> Vec<Plugin> {
    state.plugins().all().to_vec()
}

/// What is in a package, for somebody to look at before adding it.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Looked {
    #[serde(flatten)]
    manifest: Manifest,
    size: u64,
    /// The version that is there already.
    before: Option<Plugin>,
}

#[tauri::command]
pub async fn plugin_look(state: State<'_, AppState>, path: String) -> CmdResult<Looked> {
    let package = read(path).await?;
    let before = state.plugins().get(&package.manifest.id).ok().cloned();
    Ok(Looked { size: package.size, manifest: package.manifest, before })
}

async fn read(path: String) -> CmdResult<dcmm_core::plugins::Package> {
    let package = tauri::async_runtime::spawn_blocking(move || read_file(&PathBuf::from(path))).await.map_err(CmdError::internal)?;
    package.map_err(|e| CmdError::new("plugin", e.to_string()))
}

/// Adds the plugin somebody has looked at: `seen` is what they were shown.
#[tauri::command]
pub async fn plugin_add(state: State<'_, AppState>, path: String, seen: Manifest) -> CmdResult<Vec<Plugin>> {
    let package = read(path).await?;
    if package.manifest != seen {
        return Err(CmdError::new("plugin", "The file has changed since you looked at it. Look at it again before you add it."));
    }
    log::info!("plugins: adding \"{}\" {} ({}), which may {:?} and ask {:?}", seen.name, seen.version, seen.id, seen.may, seen.hosts);
    let mut shelf = state.plugins();
    shelf.add(package, util::now_unix())?;
    Ok(shelf.all().to_vec())
}

#[tauri::command(async)]
pub fn plugin_enable(state: State<'_, AppState>, id: String, on: bool) -> CmdResult<Vec<Plugin>> {
    let mut shelf = state.plugins();
    shelf.enable(&id, on)?;
    log::info!("plugins: {id} switched {}", if on { "on" } else { "off" });
    Ok(shelf.all().to_vec())
}

#[tauri::command(async)]
pub fn plugin_remove(state: State<'_, AppState>, id: String) -> CmdResult<Vec<Plugin>> {
    let mut shelf = state.plugins();
    shelf.remove(&id)?;
    log::info!("plugins: {id} removed");
    Ok(shelf.all().to_vec())
}

/// What a plugin kept for itself.
#[tauri::command]
pub fn plugin_kept(state: State<'_, AppState>, id: String) -> CmdResult<Value> {
    Ok(state.plugins().kept_of(&id)?)
}

#[tauri::command]
pub fn plugin_keep(state: State<'_, AppState>, id: String, value: Value) -> CmdResult<()> {
    Ok(state.plugins().keep(&id, &value)?)
}

/// The length of a line of JSON, the line, and bytes.
fn pack(about: &Value, bytes: &[u8]) -> Vec<u8> {
    let about = about.to_string();
    [&(about.len() as u32).to_le_bytes()[..], about.as_bytes(), bytes].concat()
}

fn unpack(packed: &[u8]) -> Option<(Value, &[u8])> {
    let (length, rest) = packed.split_first_chunk::<4>()?;
    let (about, bytes) = rest.split_at_checked(u32::from_le_bytes(*length) as usize)?;
    Some((serde_json::from_slice(about).ok()?, bytes))
}

/// Asks one of the hosts a plugin named.
#[tauri::command]
pub async fn plugin_fetch(state: State<'_, AppState>, id: String, asked: Asked) -> CmdResult<Response> {
    let plugin = state.plugins().get(&id)?.clone();
    if !plugin.enabled {
        return Err(CmdError::new("plugin", "The plugin is switched off."));
    }
    let answer = plugins::ask(&state, &plugin, asked).await?;
    Ok(Response::new(pack(&json!({ "status": answer.status, "type": answer.kind }), &answer.bytes)))
}

/// The game's own files of a kind that the plugin named in its manifest.
#[tauri::command]
pub async fn plugin_game_files(state: State<'_, AppState>, id: String, kind: String, folder: String) -> CmdResult<Vec<GameFile>> {
    let kind = kind.trim_start_matches('.').to_ascii_lowercase();
    let game = game_for(&state, &id, &kind).await?;
    let found = tauri::async_runtime::spawn_blocking(move || gamefiles::names(&game, &kind, &folder)).await.map_err(CmdError::internal)??;
    log::info!("plugins: {id} was given the names of {} file(s) of the game", found.len());
    Ok(found)
}

/// One of them.
#[tauri::command]
pub async fn plugin_game_file(state: State<'_, AppState>, id: String, path: String) -> CmdResult<Response> {
    let kind = path.rsplit_once('.').map(|(_, kind)| kind.to_ascii_lowercase()).unwrap_or_default();
    let game = game_for(&state, &id, &kind).await?;
    let wanted = path.clone();
    let bytes = tauri::async_runtime::spawn_blocking(move || gamefiles::read(&game, &wanted)).await.map_err(CmdError::internal)??;
    let bytes = bytes.ok_or_else(|| CmdError::new("plugin", format!("The game has no file \"{}\".", path.chars().take(200).collect::<String>())))?;
    log::debug!("plugins: {id} read {path} of the game ({} bytes)", bytes.len());
    Ok(Response::new(bytes))
}

/// The game, for a plugin that is on and may read files of this kind.
async fn game_for(state: &AppState, id: &str, kind: &str) -> CmdResult<GamePaths> {
    let plugin = state.plugins().get(id)?.clone();
    if !plugin.enabled {
        return Err(CmdError::new("plugin", "The plugin is switched off."));
    }
    plugin.manifest.may_read(kind).map_err(|why| CmdError::new("plugin", why))?;
    state.run(|m| m.game()).await
}

#[derive(Debug, Deserialize)]
struct Handed {
    id: String,
    name: String,
}

/// A mod a plugin made. The window has asked by then.
#[tauri::command]
pub async fn plugin_add_mod(app: AppHandle, request: Request<'_>) -> CmdResult<ImportOutcome> {
    let packed = match request.body() {
        InvokeBody::Raw(bytes) => Cow::Borrowed(bytes.as_slice()),
        // How they arrive when the window has to take the slower way.
        InvokeBody::Json(value) => Cow::Owned(value.as_array().map(|a| a.iter().filter_map(|v| Some(v.as_u64()? as u8)).collect()).unwrap_or_default()),
    };
    let wrong = || CmdError::invalid("the plugin's mod did not arrive whole");
    let (about, bytes) = unpack(&packed).ok_or_else(wrong)?;
    let Handed { id, name } = serde_json::from_value(about).map_err(|_| wrong())?;
    if bytes.len() > MOST_MOD || !bytes.starts_with(&[0x34, 0x12, 0xaa, 0x55]) {
        return Err(CmdError::new("plugin", format!("What the plugin made is not a .vpk file of at most {}.", util::human_size(MOST_MOD as u64))));
    }
    let state = app.state::<AppState>();
    let plugin = state.plugins().get(&id)?.manifest.name.clone();
    let folder = state.run(|m| Ok(m.paths().tmp_dir().join(util::new_id("plugin")))).await?;
    let file = folder.join(format!("{}.vpk", util::sanitize_file_name(&name)));
    let (written, bytes) = (file.clone(), bytes.to_vec());
    drop(packed);
    tauri::async_runtime::spawn_blocking(move || util::atomic_write(&written, &bytes)).await.map_err(CmdError::internal)??;
    log::info!("plugins: {id} adds the mod \"{name}\"");
    let part = LocalPartRef { label: file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), path: file.display().to_string() };
    let request = LocalModRequest { parts: vec![part], name, description: Some(format!("Made by the plugin \"{plugin}\".")), ..LocalModRequest::default() };
    let outcome = links::add_local(&app, request).await;
    tauri::async_runtime::spawn_blocking(move || util::discard_dir(folder)).await.map_err(CmdError::internal)?;
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_and_bytes_travel_together() {
        let packed = pack(&json!({ "status": 200 }), b"\0abc");
        assert_eq!(unpack(&packed), Some((json!({ "status": 200 }), &b"\0abc"[..])));
        for broken in [&packed[..3], &packed[..9], b"\xff\xff\xff\xff{}", b"\x02\0\0\0{["] {
            assert_eq!(unpack(broken), None);
        }
    }
}
