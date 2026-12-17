//! Download queue and update checks.

use crate::error::{CmdError, CmdResult};
use crate::services::downloads::{DownloadItem, DownloadRequest};
use crate::state::{snapshot, AppState, LibraryState};
use dcmm_core::gamebanana;
use dcmm_core::model::{InstalledMod, ModSource, UpdateInfo};
use dcmm_core::updates::{pick_update, RemoteFile};
use dcmm_core::util;
use futures_util::StreamExt;
use serde::Serialize;
use std::collections::BTreeMap;
use std::time::Duration;
use tauri::{AppHandle, State};

#[tauri::command]
pub fn list_downloads(state: State<'_, AppState>) -> Vec<DownloadItem> {
    state.downloads.list()
}

#[tauri::command]
pub fn download_mod(
    app: AppHandle,
    state: State<'_, AppState>,
    request: DownloadRequest,
) -> CmdResult<Vec<DownloadItem>> {
    state
        .downloads
        .enqueue(&app, request)
        .map_err(CmdError::invalid)?;
    Ok(state.downloads.list())
}

#[tauri::command]
pub fn cancel_download(app: AppHandle, state: State<'_, AppState>, id: String) -> Vec<DownloadItem> {
    state.downloads.cancel(&app, &id);
    state.downloads.list()
}

#[tauri::command]
pub fn pause_download(app: AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<Vec<DownloadItem>> {
    state.downloads.pause(&app, &id).map_err(CmdError::invalid)?;
    Ok(state.downloads.list())
}

#[tauri::command]
pub fn resume_download(app: AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<Vec<DownloadItem>> {
    state.downloads.resume(&app, &id).map_err(CmdError::invalid)?;
    Ok(state.downloads.list())
}

#[tauri::command]
pub fn retry_download(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> CmdResult<Vec<DownloadItem>> {
    state.downloads.retry(&app, &id).map_err(CmdError::invalid)?;
    Ok(state.downloads.list())
}

#[tauri::command]
pub fn clear_downloads(app: AppHandle, state: State<'_, AppState>) -> Vec<DownloadItem> {
    state.downloads.clear_finished(&app);
    state.downloads.list()
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheck {
    pub library: LibraryState,
    /// Submissions that were looked up.
    pub checked: usize,
    /// Mods with a newer file available.
    pub updates: usize,
    /// Submissions that could not be checked (offline, removed, ...).
    pub failed: usize,
}

/// A file on GameBanana, noted as the update for an installed mod.
pub(crate) fn update_info(file: &RemoteFile, version: Option<String>, checked_at: i64) -> UpdateInfo {
    UpdateInfo {
        file_id: file.id,
        file_name: file.name.clone(),
        file_added: file.date_added,
        file_size: file.size,
        download_url: file.download_url.clone(),
        version,
        checked_at,
        md5: file.md5.clone(),
    }
}

/// Asks GameBanana whether newer files exist for the installed mods.
#[tauri::command]
pub async fn check_updates(state: State<'_, AppState>) -> CmdResult<UpdateCheck> {
    // One request per submission, however many of its files are installed.
    let installed: Vec<InstalledMod> = state.run(|m| Ok(m.mods().to_vec())).await?;
    let mut submissions: BTreeMap<(String, u64), Vec<InstalledMod>> = BTreeMap::new();
    for m in installed {
        if let Some((model, item)) = m.source.gamebanana_item() {
            submissions
                .entry((model.to_string(), item))
                .or_default()
                .push(m);
        }
    }
    let checked = submissions.len();
    log::info!("checking {checked} GameBanana submission(s) for updates");

    let http = &state.http;
    let results: Vec<(Vec<InstalledMod>, CmdResult<std::sync::Arc<serde_json::Value>>)> =
        futures_util::stream::iter(submissions)
            .map(|((model, item), mods)| async move {
                let result = match gamebanana::files_url(&model, item) {
                    Ok(url) => http.json(&url, Duration::from_secs(120)).await,
                    Err(e) => Err(CmdError::from(e)),
                };
                (mods, result)
            })
            .buffer_unordered(4)
            .collect()
            .await;

    let now = util::now_unix();
    let mut failed = 0;
    let mut found: Vec<(String, Option<UpdateInfo>)> = Vec::new();
    for (mods, result) in results {
        let json = match result {
            Ok(json) => json,
            Err(_) => {
                failed += 1;
                continue;
            }
        };
        if json.get("_sErrorCode").is_some() || gamebanana::is_removed(&json) {
            // Gone from GameBanana: nothing to update to.
            failed += 1;
            for m in mods {
                found.push((m.id, None));
            }
            continue;
        }
        let files = gamebanana::parse_files(&json);
        let version = json
            .get("_sVersion")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .filter(|v| !v.is_empty());
        for m in mods {
            let ModSource::GameBanana {
                file_id,
                file_name,
                file_added,
                ..
            } = &m.source
            else {
                continue;
            };
            let update = pick_update(*file_id, file_name, *file_added, &files)
                .map(|f| update_info(f, version.clone(), now));
            found.push((m.id, update));
        }
    }

    let updates = found.iter().filter(|(_, u)| u.is_some()).count();
    log::info!("update check finished: {updates} update(s), {failed} failed lookup(s)");
    let library = state
        .run(move |m| {
            for (id, update) in found {
                // The mod may have been removed while we were checking.
                if m.get_mod(&id).is_ok() {
                    m.set_update(&id, update)?;
                }
            }
            Ok(snapshot(m, None))
        })
        .await?;
    Ok(UpdateCheck {
        library,
        checked,
        updates,
        failed,
    })
}

fn update_request(m: &InstalledMod) -> Option<DownloadRequest> {
    let update = m.update.as_ref()?;
    let (model, item_id) = m.source.gamebanana_item()?;
    Some(DownloadRequest {
        model: model.to_string(),
        item_id,
        file_id: update.file_id,
        file_name: update.file_name.clone(),
        file_size: update.file_size,
        file_added: update.file_added,
        name: m.name.clone(),
        author: m.author.clone(),
        category: m.category.clone(),
        hero: m.hero.clone(),
        thumbnail: m.thumbnail.clone(),
        images: m.images.clone(),
        description: m.description.clone(),
        version: update.version.clone(),
        nsfw: m.nsfw,
        replace_mod_id: Some(m.id.clone()),
        md5: update.md5.clone(),
    })
}

/// Downloads the newer file found by the last update check. With no `id`,
/// every mod that has an update is updated.
#[tauri::command]
pub async fn update_mods(
    app: AppHandle,
    state: State<'_, AppState>,
    id: Option<String>,
) -> CmdResult<Vec<DownloadItem>> {
    let mods: Vec<InstalledMod> = state.run(|m| Ok(m.mods().to_vec())).await?;
    let requests: Vec<DownloadRequest> = mods
        .iter()
        .filter(|m| id.as_deref().is_none_or(|wanted| m.id == wanted))
        .filter_map(update_request)
        .collect();
    if requests.is_empty() {
        return Err(CmdError::invalid(
            "there is no update to install; run \"Check for updates\" first",
        ));
    }
    for request in requests {
        state
            .downloads
            .enqueue(&app, request)
            .map_err(CmdError::invalid)?;
    }
    Ok(state.downloads.list())
}
