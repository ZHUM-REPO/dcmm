//! Download queue and update checks.

use crate::error::{CmdError, CmdResult};
use crate::services::downloads::{DownloadItem, DownloadRequest};
use crate::state::{snapshot, AppState, LibraryState};
use dcmm_core::gamebanana;
use crate::services::sites;
use dcmm_core::model::{InstalledMod, ModSource, UpdateInfo};
use dcmm_core::updates::{pick_updates, RemoteFile};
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

// What waits here is written down in the folder the mod files are in, and that
// can be on a disk that sleeps: so none of these run on the window's thread.

#[tauri::command(async)]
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

#[tauri::command(async)]
pub fn cancel_download(app: AppHandle, state: State<'_, AppState>, id: String) -> Vec<DownloadItem> {
    state.downloads.cancel(&app, &id);
    state.downloads.list()
}

#[tauri::command(async)]
pub fn pause_download(app: AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<Vec<DownloadItem>> {
    state.downloads.pause(&app, &id).map_err(CmdError::invalid)?;
    Ok(state.downloads.list())
}

#[tauri::command(async)]
pub fn resume_download(app: AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<Vec<DownloadItem>> {
    state.downloads.resume(&app, &id).map_err(CmdError::invalid)?;
    Ok(state.downloads.list())
}

#[tauri::command(async)]
pub fn retry_download(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    unscanned: bool,
) -> CmdResult<Vec<DownloadItem>> {
    state.downloads.retry(&app, &id, unscanned).map_err(CmdError::invalid)?;
    Ok(state.downloads.list())
}

#[tauri::command(async)]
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
        remote: None,
    }
}

/// A list of a site that is not older than this many seconds will do.
const FRESH_LIST: i64 = 5 * 60;

/// Asks GameBanana, and the other sites that mods came from, whether newer
/// files exist for the installed mods.
#[tauri::command]
pub async fn check_updates(app: AppHandle, state: State<'_, AppState>) -> CmdResult<UpdateCheck> {
    // One request per submission, however many of its files are installed.
    let installed: Vec<InstalledMod> = state.run(|m| Ok(m.mods().to_vec())).await?;
    let mut submissions: BTreeMap<(String, u64), Vec<InstalledMod>> = BTreeMap::new();
    let mut of_sites: BTreeMap<String, Vec<InstalledMod>> = BTreeMap::new();
    for m in installed.iter().cloned() {
        if let Some((model, item)) = m.source.gamebanana_item() {
            submissions
                .entry((model.to_string(), item))
                .or_default()
                .push(m);
        } else if let ModSource::Site { site, .. } = &m.source {
            // One that was removed or switched off is not asked.
            if state.sites().get(site).is_ok_and(|s| s.enabled) {
                of_sites.entry(site.clone()).or_default().push(m);
            }
        }
    }
    let checked = submissions.len() + of_sites.values().map(Vec::len).sum::<usize>();
    log::info!("checking {} GameBanana submission(s) and {} other site(s) for updates", submissions.len(), of_sites.len());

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
    // Per mod: what was found for each of its files (by key).
    type FileUpdates = Vec<(String, Option<UpdateInfo>)>;
    let mut found: Vec<(String, FileUpdates)> = Vec::new();
    let mut needs = Vec::new();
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
                let none = m.files.iter().map(|f| (f.key.clone(), None)).collect();
                found.push((m.id, none));
            }
            continue;
        }
        let files = gamebanana::parse_files(&json);
        let requires = gamebanana::needed_mods(&gamebanana::parse_requirements(&json));
        needs.extend(mods.iter().map(|m| (m.id.clone(), requires.clone())));
        let version = json
            .get("_sVersion")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .filter(|v| !v.is_empty());
        for m in mods {
            // Each file the mod holds from the page is checked by itself.
            let held: Vec<(u64, &str, i64)> = m.files.iter().map(|f| (f.file_id, f.file_name.as_str(), f.file_added)).collect();
            let picked = pick_updates(&held, &files);
            let updates: FileUpdates = m
                .files
                .iter()
                .zip(picked)
                .map(|(file, update)| (file.key.clone(), update.map(|f| update_info(f, version.clone(), now))))
                .collect();
            found.push((m.id, updates));
        }
    }

    for (site, mods) in of_sites {
        // Why it failed is logged and kept with the site.
        if sites::refresh_when_old(&app, &site, FRESH_LIST).await.is_err() {
            failed += mods.len();
            continue;
        }
        let list = state.sites().mods(&site);
        for m in mods {
            let ModSource::Site { listing, .. } = &m.source else { continue };
            let updates = dcmm_core::sites::updates(&site, list.iter().find(|e| e.id == *listing), &m, now);
            found.push((m.id, updates));
        }
    }

    let nsfw = super::gamebanana::marked_nsfw(&state, &installed).await;
    let updates = found.iter().filter(|(_, files)| files.iter().any(|(_, u)| u.is_some())).count();
    log::info!("update check finished: {updates} mod(s) with an update, {failed} failed lookup(s)");
    let library = state
        .run(move |m| {
            for (id, updates) in found {
                // The mod may have been removed while we were checking.
                if m.get_mod(&id).is_ok() {
                    m.set_file_updates(&id, updates)?;
                }
            }
            for (id, requires) in needs {
                if m.get_mod(&id).is_ok() {
                    m.set_requires(&id, requires)?;
                }
            }
            m.mark_nsfw(&nsfw)?;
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

/// The downloads that bring a mod up to date: one for each of its files
/// with a newer upload (only the file `file`, by key, when one is named).
fn update_requests(m: &InstalledMod, file: Option<&str>) -> Vec<DownloadRequest> {
    let Some((model, item_id)) = m.source.gamebanana_item() else {
        return Vec::new();
    };
    m.files
        .iter()
        .filter(|f| file.is_none_or(|key| f.key == key))
        .filter_map(|f| f.update.as_ref().map(|update| (f, update)))
        .map(|(f, update)| DownloadRequest {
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
            replaces_file: Some(f.key.clone()),
            file_label: f.label.clone(),
            unscanned: false,
            use_after: false,
            md5: update.md5.clone(),
            site: None,
        })
        .collect()
}

/// Whether `update_mods` looks at this mod: the one asked for, one of the
/// selected ones, or every mod.
fn wanted_for_update(m: &InstalledMod, id: Option<&str>, ids: Option<&[String]>) -> bool {
    match (id, ids) {
        (Some(wanted), _) => m.id == wanted,
        (None, Some(selected)) => selected.contains(&m.id),
        (None, None) => true,
    }
}

/// Downloads the newer files found by the last update check: for the mod
/// `id` (all of its files, or only `file`, named by its key), for the
/// selected mods `ids`, or with neither for every mod that has an update.
#[tauri::command]
pub async fn update_mods(
    app: AppHandle,
    state: State<'_, AppState>,
    id: Option<String>,
    ids: Option<Vec<String>>,
    file: Option<String>,
) -> CmdResult<Vec<DownloadItem>> {
    let mods: Vec<InstalledMod> = state.run(|m| Ok(m.mods().to_vec())).await?;
    let file = file.filter(|_| id.is_some());
    let mut requests: Vec<DownloadRequest> = Vec::new();
    let mut refused = None;
    for m in mods.iter().filter(|m| wanted_for_update(m, id.as_deref(), ids.as_deref())) {
        requests.extend(update_requests(m, file.as_deref()));
        match crate::commands::sites::update_requests(&state, m, file.as_deref()) {
            Ok(more) => requests.extend(more),
            Err(e) => {
                log::warn!("\"{}\" is not updated: {}", m.name, e.message);
                refused = Some(e);
            }
        }
    }
    // What can be updated is; with nothing left, the reason is said.
    if let Some(e) = refused.filter(|_| requests.is_empty()) {
        return Err(e);
    }
    if let Some(ids) = &ids {
        log::info!("updating {} of {} selected mod(s)", requests.len(), ids.len());
    }
    if requests.is_empty() {
        return Err(CmdError::invalid(
            "there is no update to install; run \"Check for updates\" first",
        ));
    }
    // Without the snapshot that was asked for nothing is updated.
    let names: Vec<String> = mods
        .iter()
        .filter(|m| requests.iter().any(|r| r.replace_mod_id.as_deref() == Some(m.id.as_str())))
        .map(|m| m.name.clone())
        .collect();
    state
        .run(move |m| m.snapshot_before_update(&names))
        .await
        .map_err(|e| CmdError::new("snapshot", format!("The snapshot before the update could not be taken, so nothing was updated: {}", e.message)))?;
    for request in requests {
        state
            .downloads
            .enqueue(&app, request)
            .map_err(CmdError::invalid)?;
    }
    Ok(state.downloads.list())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_mod(id: &str) -> InstalledMod {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "name": id,
            "source": { "type": "local", "originalPath": "C:\\mods\\a.zip" },
            "installedAt": 1,
            "updatedAt": 1,
            "size": 1,
            "units": [],
        }))
        .unwrap()
    }

    #[test]
    fn an_update_goes_to_the_mod_asked_for_the_selection_or_every_mod() {
        let (a, b) = (a_mod("a"), a_mod("b"));
        assert!(wanted_for_update(&a, Some("a"), None));
        assert!(!wanted_for_update(&b, Some("a"), None));
        let selected = vec!["b".to_string()];
        assert!(!wanted_for_update(&a, None, Some(&selected)));
        assert!(wanted_for_update(&b, None, Some(&selected)));
        assert!(wanted_for_update(&a, None, None) && wanted_for_update(&b, None, None));
        // One mod asked for wins over a selection.
        assert!(wanted_for_update(&a, Some("a"), Some(&selected)));
        assert!(!wanted_for_update(&a, None, Some(&[])));
    }

    #[test]
    fn each_file_with_a_newer_upload_is_downloaded_in_its_own_place() {
        let update = |id: u64| serde_json::json!({ "fileId": id, "fileName": format!("f{id}.zip"), "fileAdded": 9, "fileSize": 5, "downloadUrl": "https://gamebanana.com/dl/1", "checkedAt": 1 });
        let file = |key: &str, label: &str, update: serde_json::Value| serde_json::json!({ "key": key, "fileId": 1, "fileName": "a.zip", "fileAdded": 1, "label": label, "update": update });
        let mut m = a_mod("gb");
        assert!(update_requests(&m, None).is_empty(), "a mod from disk has no page");
        m.source = serde_json::from_value(serde_json::json!({ "type": "gameBanana", "model": "Mod", "itemId": 7, "fileId": 1, "fileName": "a.zip", "fileAdded": 1, "profileUrl": "https://gamebanana.com/mods/7" })).unwrap();
        m.files = serde_json::from_value(serde_json::json!([file("1", "Classic", update(11)), file("2", "Winter", serde_json::Value::Null), file("3", "Voice", update(33))])).unwrap();
        let named = |requests: Vec<DownloadRequest>| -> Vec<(u64, Option<String>, Option<String>)> {
            assert!(requests.iter().all(|r| r.replace_mod_id.as_deref() == Some("gb") && r.item_id == 7 && !r.use_after));
            requests.into_iter().map(|r| (r.file_id, r.replaces_file, r.file_label)).collect()
        };
        let some = |text: &str| Some(text.to_string());
        assert_eq!(named(update_requests(&m, None)), [(11, some("1"), some("Classic")), (33, some("3"), some("Voice"))]);
        assert_eq!(named(update_requests(&m, Some("3"))), [(33, some("3"), some("Voice"))]);
        assert!(update_requests(&m, Some("2")).is_empty());
    }
}
