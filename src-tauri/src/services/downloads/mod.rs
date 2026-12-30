//! Download queue: fetches mod archives from GameBanana, reports progress to
//! the UI and installs each file into the library when it has arrived.
//!
//! A download can be paused and resumed. Its bytes stay in a part file
//! (`downloads/parts/<file id>.part`, with a small record of what the server
//! said about the file), and the rest is asked for with an HTTP Range request
//! whose answer `dcmm_core::resume` checks before a byte of it is kept. The
//! file is compared with GameBanana's MD5 checksum when it is complete. How
//! one file is fetched (other servers when one fails, pieces with "faster
//! downloads") is in `transfer.rs`. Downloads that are not finished are
//! written to `downloads/queue.json` and come back paused after a restart.
//!
//! While Deadlock is running (and the setting for it is on) nothing that
//! arrives reaches the game folder: a new mod is added switched off, and an
//! update waits here until the game has been closed.

mod fetch;
mod run;
mod saved;
#[cfg(test)]
mod tests;

use fetch::*;
use run::*;
use saved::*;

use crate::services::hold::{self, WAITING_NOTE};
use crate::services::http::{is_allowed_host, Http};
use crate::services::transfer::{failed, transfer, Mirrors, Stop, Transfer};
use crate::state::{apply_if_auto, ask, lock, look_first, snapshot, AppState, FilesComing};
use dcmm_core::archive::Unpacked;
use dcmm_core::fileservers::{self, FileServer};
use dcmm_core::gamebanana::{self, Scan};
use dcmm_core::manager::InstallPlan;
use dcmm_core::model::{ModMeta, ModSource, NeededMod, Remote};
use dcmm_core::perf_files;
use dcmm_core::resume::{self, PartRecord};
use dcmm_core::util;
use futures_util::future::BoxFuture;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

pub const EVENT_DOWNLOADS: &str = "downloads://changed";
pub const EVENT_LIBRARY: &str = "library://changed";

/// Finished entries beyond this many are forgotten.
const HISTORY: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Queued,
    Downloading,
    /// Stopped on purpose (or by closing DCMM); its bytes are kept.
    Paused,
    /// Downloaded; the update is installed once Deadlock has been closed.
    Waiting,
    Installing,
    Done,
    Failed,
    Cancelled,
}

impl Status {
    fn is_active(self) -> bool {
        matches!(
            self,
            Status::Queued | Status::Downloading | Status::Paused | Status::Waiting | Status::Installing
        )
    }

    /// Not downloaded yet: what is saved for the next start.
    fn is_unfinished_transfer(self) -> bool {
        matches!(self, Status::Queued | Status::Downloading | Status::Paused)
    }
}

/// What the UI asks for when the user clicks "Install" on a file.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadRequest {
    pub model: String,
    pub item_id: u64,
    pub file_id: u64,
    pub file_name: String,
    #[serde(default)]
    pub file_size: u64,
    #[serde(default)]
    pub file_added: i64,
    pub name: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub hero: Option<String>,
    #[serde(default)]
    pub thumbnail: Option<String>,
    #[serde(default)]
    pub images: Vec<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub nsfw: bool,
    /// Update this installed mod in place instead of adding a new one.
    #[serde(default)]
    pub replace_mod_id: Option<String>,
    /// With `replace_mod_id`: the file of that mod (its key) this download
    /// replaces. Without it the same download is found by its name.
    #[serde(default)]
    pub replaces_file: Option<String>,
    /// What the author calls the file ("Winter Frontier color scheme"): it
    /// names the file among the mod's files.
    #[serde(default)]
    pub file_label: Option<String>,
    /// Put the file in use once it has arrived: its VPKs are switched on
    /// and the mod's files it replaces are switched off ("Use this one" on
    /// a file that is not downloaded yet).
    #[serde(default)]
    pub use_after: bool,
    /// GameBanana's MD5 checksum of the file, compared once it has arrived.
    #[serde(default)]
    pub md5: Option<String>,
    /// GameBanana has no scan result for the file, and somebody who was told
    /// so wants it all the same.
    #[serde(default)]
    pub unscanned: bool,
    /// The file is not GameBanana's but of a mod on another site. `model`,
    /// `item_id` and `file_id` are made from its names then.
    #[serde(default)]
    pub site: Option<FromSite>,
}

/// A file of a mod on a site somebody added. Where it is fetched from is
/// looked up in the site's list when it is fetched, not taken from here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FromSite {
    pub site: String,
    pub site_name: String,
    pub listing: String,
    pub file: Remote,
    /// The mod's page on the site.
    #[serde(default)]
    pub page: Option<String>,
    /// Its author offers parts to choose from, and these VPKs were chosen: by
    /// the site's file and the path in it, for the whole mod.
    #[serde(default)]
    pub vpks: Option<Vec<(String, String)>>,
}

impl DownloadRequest {
    /// What the library keeps about where it came from.
    pub(super) fn source(&self) -> ModSource {
        match &self.site {
            Some(from) => ModSource::Site {
                site: from.site.clone(),
                site_name: from.site_name.clone(),
                listing: from.listing.clone(),
                item_id: self.item_id,
                file_id: self.file_id,
                file_name: self.file_name.clone(),
                file_added: self.file_added,
                file: from.file.clone(),
                page: from.page.clone(),
            },
            None => ModSource::GameBanana {
                model: self.model.clone(),
                item_id: self.item_id,
                file_id: self.file_id,
                file_name: self.file_name.clone(),
                file_added: self.file_added,
                profile_url: gamebanana::profile_url(&self.model, self.item_id),
            },
        }
    }

    /// The page a person can open.
    fn page(&self) -> String {
        match &self.site {
            Some(from) => from.page.clone().unwrap_or_default(),
            None => gamebanana::profile_url(&self.model, self.item_id),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadItem {
    pub id: String,
    pub name: String,
    /// GameBanana id of the file being fetched.
    pub file_id: u64,
    pub file_name: String,
    pub thumbnail: Option<String>,
    pub nsfw: bool,
    /// Not marked, but its name says so.
    pub nsfw_likely: bool,
    pub status: Status,
    pub received: u64,
    pub total: u64,
    /// Bytes per second, averaged over the last moments.
    pub speed: u64,
    /// The server sending the file (its host), while it downloads.
    pub server: Option<String>,
    /// Connections the file comes over: more than 1 with "faster downloads".
    pub pieces: u32,
    /// The last move to another server, in words.
    pub switched: Option<String>,
    /// Seconds the server has sent nothing, while it downloads.
    pub quiet: u64,
    /// The download is slow right now.
    pub slow: bool,
    pub error: Option<String>,
    /// The error may be a fault of DCMM's: it can be reported.
    pub fault: bool,
    /// What GameBanana's scan says about the file, when that is why it was
    /// not fetched.
    pub scan: Option<Scan>,
    /// Other mods it needs, as its page said when the file was looked up.
    #[serde(skip)]
    pub requires: Option<Vec<NeededMod>>,
    /// Something worth knowing that is not an error, e.g. why a mod was
    /// added switched off.
    pub note: Option<String>,
    /// Library id of the mod once it is installed.
    pub mod_id: Option<String>,
    /// The file holds a performance config (as well).
    pub config: Option<ConfigIn>,
    pub is_update: bool,
    /// The site it comes from; `None`: GameBanana.
    pub site: Option<String>,
    /// Which of its VPKs are used was said before: nobody has to be asked.
    pub chosen: bool,
    pub started_at: i64,
    pub finished_at: Option<i64>,
}

/// Where a performance config that came with a download is from.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigIn {
    pub author: Option<String>,
    pub page: String,
    /// There is no mod in the file.
    pub only: bool,
}

struct Entry {
    item: DownloadItem,
    request: DownloadRequest,
    cancel: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
}

pub struct Downloads {
    entries: Mutex<Vec<Entry>>,
    /// How many downloads may run at once (mirrors the user setting).
    limit: AtomicUsize,
    /// Archives on their way, part files, the saved queue. Changes when the
    /// mod files are moved to another folder.
    dir: Mutex<PathBuf>,
    /// Held while the queue is written, so that the newest state is written last.
    saving: Mutex<()>,
}

impl Downloads {
    pub fn new(dir: PathBuf) -> Self {
        Downloads {
            entries: Mutex::new(Vec::new()),
            limit: AtomicUsize::new(2),
            dir: Mutex::new(dir),
            saving: Mutex::new(()),
        }
    }

    fn dir(&self) -> PathBuf {
        self.dir.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The downloads folder was moved.
    pub fn set_dir(&self, dir: PathBuf) {
        *self.dir.lock().unwrap_or_else(|e| e.into_inner()) = dir;
    }

    /// A download is waiting, running or being installed (not only paused).
    pub fn is_busy(&self) -> bool {
        self.entries().iter().any(|e| e.item.status.is_active() && e.item.status != Status::Paused)
    }

    fn parts_dir(&self) -> PathBuf {
        self.dir().join("parts")
    }

    fn queue_file(&self) -> PathBuf {
        self.dir().join("queue.json")
    }

    pub fn set_limit(&self, limit: u32) {
        self.limit.store(limit.clamp(1, 4) as usize, Ordering::SeqCst);
    }

    fn entries(&self) -> std::sync::MutexGuard<'_, Vec<Entry>> {
        self.entries.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Newest first.
    pub fn list(&self) -> Vec<DownloadItem> {
        self.entries().iter().rev().map(|e| e.item.clone()).collect()
    }

    fn update(&self, id: &str, f: impl FnOnce(&mut DownloadItem)) {
        if let Some(entry) = self.entries().iter_mut().find(|e| e.item.id == id) {
            f(&mut entry.item);
        }
    }

    fn emit(&self, app: &AppHandle) {
        if let Err(e) = app.emit(EVENT_DOWNLOADS, self.list()) {
            log::warn!("could not send download progress to the UI: {e}");
        }
    }

    /// Adds a download unless the same file is already on its way (a paused
    /// download of the same file is resumed instead).
    pub fn enqueue(&self, app: &AppHandle, request: DownloadRequest) -> Result<(), String> {
        if request.site.is_none() {
            gamebanana::check_model(&request.model).map_err(|e| e.to_string())?;
        }
        if request.file_id == 0 || request.item_id == 0 {
            return Err("the download request is missing its file".into());
        }
        let mut forgotten = Vec::new();
        {
            let mut entries = self.entries();
            let duplicate = entries
                .iter()
                .find(|e| e.item.status.is_active() && e.request.file_id == request.file_id)
                .map(|e| (e.item.id.clone(), e.item.status));
            match duplicate {
                Some((id, Status::Paused)) => {
                    drop(entries);
                    log::info!("file {} is paused; resuming it instead of queueing it again", request.file_id);
                    return self.resume(app, &id);
                }
                Some(_) => {
                    log::info!("file {} is already queued; ignoring", request.file_id);
                    return Ok(());
                }
                None => {}
            }
            // Forget old finished entries.
            while entries.len() >= HISTORY {
                match entries.iter().position(|e| !e.item.status.is_active()) {
                    Some(index) => {
                        forgotten.push(entries.remove(index).request.file_id);
                    }
                    None => break,
                }
            }
            log::info!(
                "queued download: \"{}\" file {} ({} bytes){}",
                request.name,
                request.file_id,
                request.file_size,
                if request.replace_mod_id.is_some() { " [update]" } else { "" }
            );
            entries.push(Entry {
                item: DownloadItem {
                    id: util::new_id("dl"),
                    name: request.name.clone(),
                    file_id: request.file_id,
                    file_name: request.file_name.clone(),
                    thumbnail: request.thumbnail.clone(),
                    nsfw: request.nsfw,
                    nsfw_likely: !request.nsfw && gamebanana::looks_mature(&request.name),
                    status: Status::Queued,
                    received: 0,
                    total: request.file_size,
                    speed: 0,
                    server: None,
                    pieces: 1,
                    switched: None,
                    quiet: 0,
                    slow: false,
                    error: None,
                    fault: false,
                    scan: None,
                    requires: None,
                    note: None,
                    mod_id: None,
                    config: None,
                    is_update: request.replace_mod_id.is_some(),
                    site: request.site.as_ref().map(|s| s.site_name.clone()),
                    chosen: request.site.as_ref().is_some_and(|s| s.vpks.is_some()),
                    started_at: util::now_unix(),
                    finished_at: None,
                },
                request,
                cancel: Arc::new(AtomicBool::new(false)),
                pause: Arc::new(AtomicBool::new(false)),
            });
        }
        for file_id in forgotten {
            self.discard_part(file_id);
        }
        self.save();
        self.pump(app);
        self.emit(app);
        Ok(())
    }

    /// Starts queued downloads while there is a free slot.
    fn pump(&self, app: &AppHandle) {
        let limit = self.limit.load(Ordering::SeqCst).clamp(1, 4);
        let mut to_start = Vec::new();
        {
            let mut entries = self.entries();
            let mut running = entries
                .iter()
                .filter(|e| matches!(e.item.status, Status::Downloading | Status::Installing))
                .count();
            for entry in entries.iter_mut() {
                if running >= limit {
                    break;
                }
                if entry.item.status == Status::Queued {
                    entry.item.status = Status::Downloading;
                    running += 1;
                    to_start.push((
                        entry.item.id.clone(),
                        entry.request.clone(),
                        entry.cancel.clone(),
                        entry.pause.clone(),
                    ));
                }
            }
        }
        for (id, request, cancel, pause) in to_start {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                run(app, id, request, cancel, pause).await;
            });
        }
    }

    /// Stops a download and keeps what it has received. A download waiting
    /// for a slot is paused at once; a running one stops at its next chunk.
    pub fn pause(&self, app: &AppHandle, id: &str) -> Result<(), String> {
        {
            let mut entries = self.entries();
            let entry = entries
                .iter_mut()
                .find(|e| e.item.id == id)
                .ok_or("that download is no longer listed")?;
            match entry.item.status {
                Status::Queued => {
                    entry.item.status = Status::Paused;
                    entry.item.speed = 0;
                    entry.item.note = None;
                }
                Status::Downloading => entry.pause.store(true, Ordering::SeqCst),
                Status::Paused => return Ok(()),
                _ => return Err("only a download that has not arrived yet can be paused".into()),
            }
            log::info!("pause requested for download \"{}\"", entry.item.name);
        }
        self.save();
        self.emit(app);
        Ok(())
    }

    /// Queues a paused download again; it continues where it stopped.
    pub fn resume(&self, app: &AppHandle, id: &str) -> Result<(), String> {
        {
            let mut entries = self.entries();
            let entry = entries
                .iter_mut()
                .find(|e| e.item.id == id)
                .ok_or("that download is no longer listed")?;
            if entry.item.status != Status::Paused {
                return Err("that download is not paused".into());
            }
            // The paused transfer has ended, so fresh flags are safe.
            entry.item.status = Status::Queued;
            entry.item.note = None;
            entry.item.error = None;
            entry.item.quiet = 0;
            entry.item.slow = false;
            entry.cancel = Arc::new(AtomicBool::new(false));
            entry.pause = Arc::new(AtomicBool::new(false));
            log::info!(
                "resuming download \"{}\" from {} bytes",
                entry.item.name,
                entry.item.received
            );
        }
        self.save();
        self.pump(app);
        self.emit(app);
        Ok(())
    }

    pub fn cancel(&self, app: &AppHandle, id: &str) {
        let mut drop_part = None;
        {
            let mut entries = self.entries();
            if let Some(entry) = entries.iter_mut().find(|e| e.item.id == id) {
                entry.cancel.store(true, Ordering::SeqCst);
                // Nothing runs for these; the others stop in their own task.
                if matches!(entry.item.status, Status::Queued | Status::Paused) {
                    entry.item.status = Status::Cancelled;
                    entry.item.finished_at = Some(util::now_unix());
                    entry.item.speed = 0;
                    entry.item.note = None;
                    drop_part = Some(entry.request.file_id);
                }
                log::info!("cancel requested for download \"{}\"", entry.item.name);
            }
        }
        if let Some(file_id) = drop_part {
            self.discard_part(file_id);
        }
        self.save();
        self.emit(app);
    }

    /// Queues a failed or cancelled download again.
    /// Mods were removed: their updates are not wanted any more.
    pub fn cancel_updates_of(&self, app: &AppHandle, removed: &[String]) {
        let on_the_way = |e: &&Entry| matches!(e.item.status, Status::Queued | Status::Paused | Status::Downloading | Status::Waiting);
        let ids: Vec<String> = self
            .entries()
            .iter()
            .filter(on_the_way)
            .filter(|e| e.request.replace_mod_id.as_ref().is_some_and(|id| removed.contains(id)))
            .map(|e| e.item.id.clone())
            .collect();
        for id in ids {
            self.cancel(app, &id);
        }
    }

    /// Tries a download once more; `unscanned`: also without a scan result.
    pub fn retry(&self, app: &AppHandle, id: &str, unscanned: bool) -> Result<(), String> {
        let mut request = {
            let mut entries = self.entries();
            let index = entries
                .iter()
                .position(|e| e.item.id == id && !e.item.status.is_active())
                .ok_or("that download cannot be retried")?;
            entries.remove(index).request
        };
        request.unscanned |= unscanned;
        self.enqueue(app, request)
    }

    pub fn clear_finished(&self, app: &AppHandle) {
        let mut cleared = Vec::new();
        self.entries().retain(|e| {
            let keep = e.item.status.is_active();
            if !keep {
                cleared.push(e.request.file_id);
            }
            keep
        });
        // A failed download may have left a part for its retry.
        for file_id in cleared {
            self.discard_part(file_id);
        }
        self.emit(app);
    }
}
