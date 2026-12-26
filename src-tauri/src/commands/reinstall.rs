//! Downloading and installing every mod again, for when mod files are damaged
//! or no longer what GameBanana has. Each mod is replaced only when its
//! download has arrived and was checked, so nothing is lost on the way.

use crate::error::{CmdError, CmdResult};
use crate::services::downloads::{DownloadItem, DownloadRequest};
use crate::state::AppState;
use dcmm_core::gamebanana;
use dcmm_core::model::InstalledMod;
use dcmm_core::updates::RemoteFile;
use futures_util::StreamExt;
use serde::Serialize;
use std::time::Duration;
use tauri::{AppHandle, State};

/// What can be downloaded for a mod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Available {
    /// All of its files.
    Again,
    /// Some of its files are gone from GameBanana; those stay as they are.
    Partly,
    /// Its only file is gone, the newest one of its page comes instead.
    Newest,
    /// Nothing: the page or all of its files are gone.
    Gone,
    /// GameBanana did not answer for it.
    Unknown,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub mod_id: String,
    pub available: Available,
    /// Names of the files that would be downloaded.
    pub files: Vec<String>,
    pub bytes: u64,
}

/// The downloads that replace a mod's files with fresh copies of the same
/// ones, given what its page has now.
fn plan(m: &InstalledMod, remote: &[RemoteFile], version: Option<&str>) -> (Available, Vec<DownloadRequest>) {
    let Some((model, item_id)) = m.source.gamebanana_item() else {
        return (Available::Gone, Vec::new());
    };
    let request = |file: &RemoteFile, key: &str, label: Option<String>| DownloadRequest {
        model: model.to_string(),
        item_id,
        file_id: file.id,
        file_name: file.name.clone(),
        file_size: file.size,
        file_added: file.date_added,
        name: m.name.clone(),
        author: m.author.clone(),
        category: m.category.clone(),
        hero: m.hero.clone(),
        thumbnail: m.thumbnail.clone(),
        images: m.images.clone(),
        description: m.description.clone(),
        version: version.map(str::to_string).or_else(|| m.version.clone()),
        nsfw: m.nsfw,
        replace_mod_id: Some(m.id.clone()),
        replaces_file: Some(key.to_string()),
        file_label: label,
        unscanned: false,
        use_after: false,
        md5: file.md5.clone(),
        site: None,
    };
    let same: Vec<DownloadRequest> = m
        .files
        .iter()
        .filter_map(|held| {
            let file = remote.iter().find(|r| r.id == held.file_id)?;
            Some(request(file, &held.key, held.label.clone()))
        })
        .collect();
    if !same.is_empty() {
        let state = if same.len() == m.files.len() { Available::Again } else { Available::Partly };
        return (state, same);
    }
    let newest = remote.iter().filter(|r| !r.archived).max_by_key(|r| r.date_added).or_else(|| remote.iter().max_by_key(|r| r.date_added));
    match (m.files.as_slice(), newest) {
        ([only], Some(file)) => (Available::Newest, vec![request(file, &only.key, None)]),
        _ => (Available::Gone, Vec::new()),
    }
}

/// Asks GameBanana for the files of each mod and plans its downloads.
async fn plans(state: &AppState, ids: Option<Vec<String>>) -> CmdResult<Vec<(InstalledMod, Available, Vec<DownloadRequest>)>> {
    let mods: Vec<InstalledMod> = state.run(|m| Ok(m.mods().to_vec())).await?;
    let http = &state.http;
    let wanted = mods
        .into_iter()
        .filter(|m| m.source.gamebanana_item().is_some() && ids.as_ref().is_none_or(|ids| ids.contains(&m.id)));
    Ok(futures_util::stream::iter(wanted)
        .map(|m| async move {
            let Some((model, item)) = m.source.gamebanana_item().map(|(model, item)| (model.to_string(), item)) else {
                return (m, Available::Gone, Vec::new());
            };
            // The answer is remembered for a while: planning again when the
            // player has chosen asks for nothing new.
            let answer = match gamebanana::files_url(&model, item) {
                Ok(url) => http.json(&url, Duration::from_secs(600)).await,
                Err(e) => Err(CmdError::from(e)),
            };
            let Ok(json) = answer else {
                return (m, Available::Unknown, Vec::new());
            };
            if json.get("_sErrorCode").is_some() || gamebanana::is_removed(&json) {
                return (m, Available::Gone, Vec::new());
            }
            let version = json.get("_sVersion").and_then(|v| v.as_str()).filter(|v| !v.is_empty());
            let (available, requests) = plan(&m, &gamebanana::parse_files(&json), version);
            (m, available, requests)
        })
        .buffered(4)
        .collect()
        .await)
}

/// What downloading every GameBanana mod again would fetch, in the order of
/// the library.
#[tauri::command]
pub async fn reinstall_plan(state: State<'_, AppState>) -> CmdResult<Vec<Row>> {
    let rows: Vec<Row> = plans(&state, None)
        .await?
        .into_iter()
        .map(|(m, available, requests)| Row {
            mod_id: m.id,
            available,
            files: requests.iter().map(|r| r.file_name.clone()).collect(),
            bytes: requests.iter().map(|r| r.file_size).sum(),
        })
        .collect();
    let of = |available| rows.iter().filter(|r| r.available == available).count();
    log::info!(
        "reinstall: {} mod(s) from GameBanana: {} as they are, {} partly, {} only in a newer file, {} gone, {} unknown",
        rows.len(),
        of(Available::Again),
        of(Available::Partly),
        of(Available::Newest),
        of(Available::Gone),
        of(Available::Unknown)
    );
    Ok(rows)
}

/// Queues the downloads for the chosen mods, after a snapshot of the game's
/// addons folder.
#[tauri::command]
pub async fn reinstall_mods(app: AppHandle, state: State<'_, AppState>, ids: Vec<String>) -> CmdResult<Vec<DownloadItem>> {
    let requests: Vec<DownloadRequest> = plans(&state, Some(ids)).await?.into_iter().flat_map(|(_, _, requests)| requests).collect();
    if requests.is_empty() {
        return Err(CmdError::invalid("GameBanana has nothing to download for these mods"));
    }
    let mut mods: Vec<&str> = requests.iter().filter_map(|r| r.replace_mod_id.as_deref()).collect();
    mods.dedup();
    let label = format!("Before reinstalling {}", if mods.len() == 1 { requests[0].name.clone() } else { format!("{} mods", mods.len()) });
    state
        .run(move |m| m.snapshot_before(&label))
        .await
        .map_err(|e| CmdError::new("snapshot", format!("The snapshot could not be taken, so nothing was changed: {}", e.message)))?;
    log::info!("reinstall: queueing {} file(s)", requests.len());
    for request in requests {
        state.downloads.enqueue(&app, request).map_err(CmdError::invalid)?;
    }
    Ok(state.downloads.list())
}

#[cfg(test)]
mod tests {
    use super::*;
    use dcmm_core::model::{ModFile, ModSource};

    fn held(id: u64) -> ModFile {
        ModFile {
            key: id.to_string(),
            file_id: id,
            file_name: format!("{id}.zip"),
            file_added: 0,
            label: Some(format!("Color {id}")),
            installed_at: 0,
            update: None,
            skipped_update: None,
            remote: None,
        }
    }

    fn remote(id: u64, added: i64, archived: bool) -> RemoteFile {
        RemoteFile {
            id,
            name: format!("{id}.zip"),
            size: id * 10,
            date_added: added,
            download_url: String::new(),
            downloads: 0,
            description: None,
            md5: Some(format!("{id:032x}")),
            archived,
            ..RemoteFile::default()
        }
    }

    fn installed(files: &[u64]) -> InstalledMod {
        let json = serde_json::json!({
            "id": "gb-7", "name": "Seven", "source": { "type": "local", "originalPath": "" }, "units": [], "size": 0, "installedAt": 0, "updatedAt": 0
        });
        let mut m: InstalledMod = serde_json::from_value(json).unwrap();
        m.source = ModSource::GameBanana { model: "Mod".into(), item_id: 7, file_id: files[0], file_name: String::new(), file_added: 0, profile_url: String::new() };
        m.files = files.iter().map(|id| held(*id)).collect();
        m
    }

    #[test]
    fn a_mod_gets_its_own_files_again_or_the_newest_one() {
        let page = [remote(1, 100, true), remote(2, 200, false), remote(3, 300, false)];
        let (state, requests) = plan(&installed(&[1, 2]), &page, Some("2.0"));
        assert_eq!(state, Available::Again);
        assert_eq!(requests.iter().map(|r| (r.file_id, r.replaces_file.as_deref())).collect::<Vec<_>>(), [(1, Some("1")), (2, Some("2"))]);
        assert!(requests.iter().all(|r| r.replace_mod_id.as_deref() == Some("gb-7") && r.md5.is_some()));
        assert_eq!(requests[0].file_label.as_deref(), Some("Color 1"), "its name in the mod stays");

        let (state, requests) = plan(&installed(&[1, 9]), &page, None);
        assert_eq!((state, requests.len()), (Available::Partly, 1), "the file that is gone stays as it is");
        let (state, requests) = plan(&installed(&[9]), &page, None);
        assert_eq!((state, requests[0].file_id), (Available::Newest, 3));
        assert_eq!(plan(&installed(&[8, 9]), &page, None).0, Available::Gone, "which file would replace which is not known");
        assert_eq!(plan(&installed(&[9]), &[], None).0, Available::Gone);
        assert_eq!(plan(&installed(&[9]), &[remote(1, 5, true)], None).0, Available::Newest, "only archived files are left");
    }
}
