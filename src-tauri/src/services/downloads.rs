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

use crate::services::hold::{self, WAITING_NOTE};
use crate::services::http::{is_allowed_host, Http};
use crate::services::transfer::{failed, transfer, Mirrors, Stop, Transfer};
use crate::state::{apply_if_auto, lock, snapshot, AppState};
use dcmm_core::fileservers::{self, FileServer};
use dcmm_core::gamebanana;
use dcmm_core::manager::InstallPlan;
use dcmm_core::model::{ModMeta, ModSource};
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
/// Shown on a download that was still running (or waiting for a slot) when
/// DCMM closed.
const INTERRUPTED_NOTE: &str = "Stopped when DCMM closed. Resume continues where it stopped.";
/// With "faster downloads", no piece is smaller than this, so files from
/// 8 MB on are split (into four pieces from 16 MB on).
const MIN_PIECE: u64 = 4 * 1024 * 1024;
/// On a new mod that "Switch new mods on" left switched off.
const KEPT_OFF_NOTE: &str = "Added switched off, as Settings > Mods > Switch new mods on is off. Switch it on in the Mods Library.";
/// Shown with a download that became another file of a mod in the library.
const JOINED_NOTE: &str = "Added to the mod you already have from this page, as another of its files.";
const JOINED_OFF_NOTE: &str = "Added to the mod you already have from this page, not in use yet: it changes the same things as the file in use. Open the mod and choose \"Use this one\" to switch.";
const JOINED_USED_NOTE: &str = "Added to the mod you already have from this page and put in use. A file that changes the same things stays in the mod, switched off.";
const ONLY_CONFIG_NOTE: &str = "This is a performance config, not a mod: nothing was added to your library.";
/// A server that sends nothing for this long is left for another one.
const STALL: Duration = Duration::from_secs(20);
/// GameBanana's list of file servers is read at most this often.
const SERVER_LIST_TTL: Duration = Duration::from_secs(60 * 60);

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
    /// Something worth knowing that is not an error, e.g. why a mod was
    /// added switched off.
    pub note: Option<String>,
    /// Library id of the mod once it is installed.
    pub mod_id: Option<String>,
    /// The file holds a performance config (as well).
    pub config: Option<ConfigIn>,
    pub is_update: bool,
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

/// A download written to `queue.json` for the next start.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedDownload {
    request: DownloadRequest,
    started_at: i64,
    /// Paused on purpose (otherwise it was running or waiting for a slot).
    #[serde(default)]
    paused: bool,
}

pub struct Downloads {
    entries: Mutex<Vec<Entry>>,
    /// How many downloads may run at once (mirrors the user setting).
    limit: AtomicUsize,
    /// Archives on their way, part files, the saved queue. Changes when the
    /// mod files are moved to another folder.
    dir: Mutex<PathBuf>,
}

impl Downloads {
    pub fn new(dir: PathBuf) -> Self {
        Downloads {
            entries: Mutex::new(Vec::new()),
            limit: AtomicUsize::new(2),
            dir: Mutex::new(dir),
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

    /// At start: brings back the downloads the last run had not finished,
    /// paused and with the bytes they had, and removes everything else in the
    /// downloads folder (archives of an interrupted install, parts that no
    /// download continues).
    pub fn restore(&self) -> usize {
        let saved: Vec<SavedDownload> = match util::read_json(&self.queue_file()) {
            Ok(list) => list.unwrap_or_default(),
            Err(e) => {
                log::warn!("the saved download queue could not be read: {e}");
                Vec::new()
            }
        };
        let parts = self.parts_dir();
        let mut keep = HashSet::new();
        let mut restored = Vec::new();
        for s in saved {
            let r = &s.request;
            if gamebanana::check_model(&r.model).is_err() || r.file_id == 0 || r.item_id == 0 {
                log::warn!("dropping a saved download that names no valid file");
                continue;
            }
            if !keep.insert(r.file_id) || restored.len() >= HISTORY {
                continue;
            }
            let (received, total) = part_progress(&parts, r.file_id, r.file_size);
            log::info!(
                "restored download \"{}\" (file {}), paused at {received} of {total} bytes",
                r.name,
                r.file_id
            );
            restored.push(Entry {
                item: DownloadItem {
                    id: util::new_id("dl"),
                    name: r.name.clone(),
                    file_id: r.file_id,
                    file_name: r.file_name.clone(),
                    thumbnail: r.thumbnail.clone(),
                    status: Status::Paused,
                    received,
                    total,
                    speed: 0,
                    server: None,
                    pieces: 1,
                    switched: None,
                    quiet: 0,
                    slow: false,
                    error: None,
                    note: (!s.paused).then(|| INTERRUPTED_NOTE.to_string()),
                    mod_id: None,
                    config: None,
                    is_update: r.replace_mod_id.is_some(),
                    started_at: s.started_at,
                    finished_at: None,
                },
                request: s.request,
                cancel: Arc::new(AtomicBool::new(false)),
                pause: Arc::new(AtomicBool::new(false)),
            });
        }
        clean_downloads_dir(&self.dir(), &keep);
        let count = restored.len();
        self.entries().extend(restored);
        self.save();
        if count > 0 {
            log::info!("{count} unfinished download(s) from the last run are listed as paused");
        }
        count
    }

    /// Writes the downloads that have not arrived yet, so the next start can
    /// list them (paused) and continue them.
    fn save(&self) {
        let saved: Vec<SavedDownload> = self
            .entries()
            .iter()
            .filter(|e| e.item.status.is_unfinished_transfer())
            .map(|e| SavedDownload {
                request: e.request.clone(),
                started_at: e.item.started_at,
                paused: e.item.status == Status::Paused && e.item.note.is_none(),
            })
            .collect();
        let path = self.queue_file();
        let result = if saved.is_empty() {
            match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            }
        } else {
            std::fs::create_dir_all(self.dir())
                .map_err(|e| e.to_string())
                .and_then(|()| util::write_json(&path, &saved).map_err(|e| e.to_string()))
        };
        if let Err(e) = result {
            log::warn!("could not save the download queue to {}: {e}", path.display());
        }
    }

    /// Deletes a file's part unless another listed download still needs it.
    fn discard_part(&self, file_id: u64) {
        let in_use = self
            .entries()
            .iter()
            .any(|e| e.request.file_id == file_id && e.item.status.is_active());
        if in_use {
            return;
        }
        let parts = self.parts_dir();
        let (part, record) = resume::part_paths(&parts, file_id);
        let pieces = (0..resume::MAX_PIECES).map(|index| resume::piece_path(&parts, file_id, index));
        for path in [part, record].into_iter().chain(pieces) {
            match std::fs::remove_file(&path) {
                Ok(()) => log::debug!("removed {}", path.display()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => log::warn!("could not remove {}: {e}", path.display()),
            }
        }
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
        gamebanana::check_model(&request.model).map_err(|e| e.to_string())?;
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
                    note: None,
                    mod_id: None,
                    config: None,
                    is_update: request.replace_mod_id.is_some(),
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
    pub fn retry(&self, app: &AppHandle, id: &str) -> Result<(), String> {
        let request = {
            let mut entries = self.entries();
            let index = entries
                .iter()
                .position(|e| e.item.id == id && !e.item.status.is_active())
                .ok_or("that download cannot be retried")?;
            entries.remove(index).request
        };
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

/// How far a file's part got, and the file's size (the request's size when
/// the part's record does not know it).
fn part_progress(parts: &Path, file_id: u64, size_hint: u64) -> (u64, u64) {
    let (part, record) = resume::part_paths(parts, file_id);
    let size = |path: &Path| std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    match util::read_json::<PartRecord>(&record) {
        Ok(Some(r)) if r.file_id == file_id => {
            // A file fetched in pieces has what its piece files hold.
            let received = if r.pieces.is_empty() {
                size(&part)
            } else {
                r.pieces
                    .iter()
                    .enumerate()
                    .map(|(index, piece)| size(&resume::piece_path(parts, file_id, index)).min(piece.size()))
                    .sum()
            };
            let total = if r.total > 0 { r.total } else { size_hint };
            (received, total.max(received))
        }
        _ => (0, size_hint),
    }
}

/// Removes everything in the downloads folder except the saved queue and the
/// parts of the files in `keep`.
fn clean_downloads_dir(dir: &Path, keep: &HashSet<u64>) {
    let Ok(items) = std::fs::read_dir(dir) else {
        return;
    };
    let mut removed = 0usize;
    let mut remove = |path: &Path| {
        let result = if path.is_dir() {
            util::remove_dir_if_exists(path).map_err(|e| e.to_string())
        } else {
            std::fs::remove_file(path).map_err(|e| e.to_string())
        };
        match result {
            Ok(_) => removed += 1,
            Err(e) => log::warn!("could not remove {}: {e}", path.display()),
        }
    };
    for item in items.flatten() {
        let path = item.path();
        let name = item.file_name().to_string_lossy().to_string();
        if name == "queue.json" {
            continue;
        }
        if name == "parts" && path.is_dir() {
            for part in std::fs::read_dir(&path).into_iter().flatten().flatten() {
                let id = resume::part_file_id(&part.file_name().to_string_lossy());
                if !id.is_some_and(|id| keep.contains(&id)) {
                    remove(&part.path());
                }
            }
            continue;
        }
        remove(&path);
    }
    if removed > 0 {
        log::info!("removed {removed} leftover item(s) from {}", dir.display());
    }
}

fn finish(app: &AppHandle, id: &str, status: Status, error: Option<String>, mod_id: Option<String>) {
    let state = app.state::<AppState>();
    state.downloads.update(id, |item| {
        item.status = status;
        item.error = error;
        item.mod_id = mod_id;
        item.speed = 0;
        // Notices belong to a running download.
        item.quiet = 0;
        item.slow = false;
        item.finished_at = Some(util::now_unix());
    });
    state.downloads.save();
    state.downloads.emit(app);
    state.downloads.pump(app);
}

async fn run(
    app: AppHandle,
    id: String,
    request: DownloadRequest,
    cancel: Arc<AtomicBool>,
    pause: Arc<AtomicBool>,
) {
    let state = app.state::<AppState>();
    let path = state
        .downloads
        .dir()
        .join(format!("{id}_{}", util::sanitize_file_name(&request.file_name)));

    match fetch(&app, &id, &request, &cancel, &pause, &path).await {
        Ok(()) => {}
        Err(Stop::Cancelled) => {
            log::info!("download \"{}\" cancelled", request.name);
            finish(&app, &id, Status::Cancelled, None, None);
            state.downloads.discard_part(request.file_id);
            return;
        }
        Err(Stop::Paused) => {
            log::info!("download \"{}\" paused", request.name);
            state.downloads.update(&id, |item| {
                item.status = Status::Paused;
                item.speed = 0;
                item.quiet = 0;
                item.slow = false;
            });
            state.downloads.save();
            state.downloads.emit(&app);
            // A paused download does not hold a slot.
            state.downloads.pump(&app);
            return;
        }
        Err(Stop::Failed { message, keep_part }) => {
            log::error!("download \"{}\" failed: {message}", request.name);
            finish(&app, &id, Status::Failed, Some(message), None);
            if !keep_part {
                state.downloads.discard_part(request.file_id);
            }
            return;
        }
    }

    // While Deadlock is running, nothing that arrives reaches the game.
    let manager = state.manager.clone();
    let mut held = hold::must_hold_async(&manager).await;
    if let Some(process) = &held {
        // An update would replace files the game may be using, so it waits
        // until the game has been closed. A new mod has no such files; it is
        // installed right away, switched off (below).
        // (Another file for a mod that is there joins it without replacing
        // anything, so it does not wait either.)
        let replaces = {
            let m = lock(&manager);
            let source = gamebanana_source(&request);
            let plan = m.install_plan(Some(&source), request.replace_mod_id.as_deref(), request.replaces_file.as_deref());
            plan.mod_id()
                .filter(|_| plan.replaces_files())
                .and_then(|id| m.get_mod(id).ok())
                .map(|existing| existing.name.clone())
        };
        if let Some(existing) = replaces {
            log::info!(
                "Deadlock is running as {process}: the update for \"{existing}\" waits until the game is closed"
            );
            state.downloads.update(&id, |item| {
                item.status = Status::Waiting;
                item.speed = 0;
                item.note = Some(WAITING_NOTE.into());
            });
            state.downloads.emit(&app);
            // A waiting update does not occupy a download slot.
            state.downloads.pump(&app);
            match wait_for_game_to_close(&manager, &cancel).await {
                Waited::Closed => {
                    log::info!("Deadlock is closed; installing the update for \"{existing}\" now");
                    state.downloads.update(&id, |item| item.note = None);
                    held = None;
                }
                Waited::Cancelled => {
                    let _ = tokio::fs::remove_file(&path).await;
                    log::info!("waiting update for \"{existing}\" cancelled");
                    state.downloads.update(&id, |item| item.note = None);
                    finish(&app, &id, Status::Cancelled, None, None);
                    return;
                }
            }
        }
    }

    state.downloads.update(&id, |item| {
        item.status = Status::Installing;
        item.speed = 0;
    });
    state.downloads.emit(&app);

    let meta = ModMeta {
        name: request.name.clone(),
        author: request.author.clone(),
        category: request.category.clone(),
        hero: request.hero.clone(),
        thumbnail: request.thumbnail.clone(),
        images: request.images.clone(),
        description: request.description.clone(),
        version: request.version.clone(),
        nsfw: request.nsfw,
        source: Some(gamebanana_source(&request)),
        file_label: request.file_label.clone(),
    };
    let archive = path.clone();
    let replace = request.replace_mod_id.clone();
    let replaces_file = request.replaces_file.clone();
    let file_id = request.file_id;
    let use_after = request.use_after;
    let hold = held.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        // Some mods bring a performance config along, and some downloads are
        // nothing else. An archive that cannot be read says so below.
        let files = perf_files::files_in(&archive).unwrap_or_default();
        let mut m = lock(&manager);
        let game = if files.is_empty() { None } else { m.perf_game_text().ok() };
        // The mod being updated may have been removed in the meantime.
        let replace = replace.filter(|id| m.get_mod(id).is_ok());
        let plan = m.install_plan(meta.source.as_ref(), replace.as_deref(), replaces_file.as_deref());
        let is_new = plan == InstallPlan::New;
        let joins = matches!(plan, InstallPlan::AddFile { .. });
        log::info!("download \"{}\": {}", meta.name, match &plan {
            InstallPlan::New => "a new mod".to_string(),
            InstallPlan::ReplaceMod { id } => format!("replaces the mod {id}"),
            InstallPlan::ReplaceFile { id, key } => format!("replaces file {key} of the mod {id}"),
            InstallPlan::AddFile { id } => format!("joins the mod {id} of the same page as another file"),
        });
        // "Switch new mods on" can be off: then a new mod simply stays off,
        // unless a profile that was just imported waits for it.
        let wanted_on = m.settings().enable_new_mods || m.share_plan_awaits(meta.source.as_ref());
        // Only a new mod is ever held here; updates waited above.
        let held_off = hold.is_some() && is_new && wanted_on;
        let installed = match m.install_download(&archive, meta, replace.as_deref(), replaces_file.as_deref(), wanted_on && !held_off) {
            Err(dcmm_core::Error::NoVpkFound(_)) if is_new && perf_files::choices(&files, game.as_deref()).is_ok() => return Ok(Installed::Config(files)),
            other => other?,
        };
        let config = perf_files::come_with_config(&files, game.as_deref()).then_some(files);
        if held_off {
            m.mark_held(&installed.id)?;
        }
        // "Use this one" on a file that had to be downloaded first.
        let mut used = false;
        let installed = match installed.file_by_id(file_id).map(|f| f.key.clone()).filter(|_| use_after) {
            Some(key) => match m.use_file(&installed.id, &key) {
                Ok(switched) => {
                    used = true;
                    switched
                }
                Err(e) => {
                    log::warn!("\"{}\": the downloaded file could not be put in use: {e}", installed.name);
                    installed
                }
            },
            None => installed,
        };
        // A file that joined its mod says so, and whether it is in use.
        let joined = joins.then(|| {
            let units = installed.file_by_id(file_id).map(|f| installed.units_of(&f.key)).unwrap_or_default();
            let off = !units.is_empty() && units.iter().all(|i| !installed.units[*i].enabled);
            if off {
                JOINED_OFF_NOTE
            } else if used {
                JOINED_USED_NOTE
            } else {
                JOINED_NOTE
            }
        });
        let release = m.settings().release_held_mods;
        let kept_off = is_new && !wanted_on;
        let apply_error = if hold.is_some() {
            // The game is running: the game folder is not touched at all.
            log::info!(
                "Deadlock is running as {}: \"{}\" was added {}; the game folder was left alone",
                hold.as_deref().unwrap_or_default(),
                installed.name,
                if held_off { "switched off" } else { "without applying it" }
            );
            None
        } else {
            apply_if_auto(&mut m)
        };
        let library = snapshot(&mut m, apply_error);
        Ok::<_, dcmm_core::Error>(Installed::Mod { id: installed.id, held_off: held_off.then_some(release), kept_off, joined, library: Box::new(library), config })
    })
    .await;
    let _ = tokio::fs::remove_file(&path).await;

    // A config in the file is kept in mind, for when the player looks at it.
    let has_config = |files: Vec<perf_files::File>, only: bool| {
        log::info!("download \"{}\": {}performance config in it ({} file(s))", request.name, if only { "no mod, but a " } else { "a " }, files.len());
        state.seen_configs.remember(file_id, files);
        let config = ConfigIn { author: request.author.clone(), page: gamebanana::profile_url(&request.model, request.item_id), only };
        state.downloads.update(&id, |item| item.config = Some(config));
    };
    match outcome {
        Ok(Ok(Installed::Config(files))) => {
            has_config(files, true);
            state.downloads.update(&id, |item| item.note = Some(ONLY_CONFIG_NOTE.into()));
            finish(&app, &id, Status::Done, None, None);
        }
        Ok(Ok(Installed::Mod { id: mod_id, held_off, kept_off, joined, library, config })) => {
            if let Some(files) = config {
                has_config(files, false);
            }
            if let Err(e) = app.emit(EVENT_LIBRARY, &library) {
                log::warn!("could not notify the UI about the new mod: {e}");
            }
            if let Some(release) = held_off {
                // The UI shows this note in place of the usual "Installed".
                state.downloads.update(&id, |item| item.note = Some(hold::held_note(release).into()));
                hold::watch_for_release(&app);
            } else if kept_off {
                state.downloads.update(&id, |item| item.note = Some(KEPT_OFF_NOTE.into()));
            } else if let Some(note) = joined {
                state.downloads.update(&id, |item| item.note = Some(note.into()));
            }
            finish(&app, &id, Status::Done, None, Some(mod_id));
        }
        Ok(Err(e)) => finish(&app, &id, Status::Failed, Some(e.to_string()), None),
        Err(e) => {
            log::error!("install task for \"{}\" crashed: {e}", request.name);
            finish(
                &app,
                &id,
                Status::Failed,
                Some("installing crashed unexpectedly; see the log file".into()),
                None,
            );
        }
    }
}

/// What became of a finished download.
enum Installed {
    Mod {
        id: String,
        /// Kept off because the game runs; whether it is switched on later.
        held_off: Option<bool>,
        kept_off: bool,
        joined: Option<&'static str>,
        library: Box<crate::state::LibraryState>,
        /// The config files that came with it, if they change settings.
        config: Option<Vec<perf_files::File>>,
    },
    /// No mod, only a performance config.
    Config(Vec<perf_files::File>),
}

fn gamebanana_source(request: &DownloadRequest) -> ModSource {
    ModSource::GameBanana {
        model: request.model.clone(),
        item_id: request.item_id,
        file_id: request.file_id,
        file_name: request.file_name.clone(),
        file_added: request.file_added,
        profile_url: gamebanana::profile_url(&request.model, request.item_id),
    }
}

enum Waited {
    Closed,
    Cancelled,
}

/// Returns once Deadlock is no longer running (or the setting was switched
/// off), or the download was cancelled.
async fn wait_for_game_to_close(manager: &crate::state::SharedManager, cancel: &AtomicBool) -> Waited {
    // Cancelling should feel immediate; the process list is read less often.
    const TICK: Duration = Duration::from_millis(400);
    const TICKS_PER_LOOK: u32 = 10;
    let mut ticks = 0;
    loop {
        tokio::time::sleep(TICK).await;
        if cancel.load(Ordering::SeqCst) {
            return Waited::Cancelled;
        }
        ticks += 1;
        if ticks % TICKS_PER_LOOK == 0 && hold::must_hold_async(manager).await.is_none() {
            return Waited::Closed;
        }
    }
}

/// GameBanana's other file servers, looked up (and cached for an hour) the
/// first time a download needs one.
struct GameBananaMirrors<'a> {
    http: &'a Http,
    model: &'a str,
    file_name: &'a str,
    /// GameBanana's own link, when another server was tried first.
    usual: Option<String>,
}

impl Mirrors for GameBananaMirrors<'_> {
    fn find<'a>(&'a self, skip: &'a [String]) -> BoxFuture<'a, Vec<String>> {
        Box::pin(async move {
            let most = crate::services::transfer::MAX_SOURCES - 1;
            match self.http.json(fileservers::LIST_URL, SERVER_LIST_TTL).await {
                Ok(list) => {
                    let servers = fileservers::parse(&list);
                    let mut urls: Vec<String> = self.usual.iter().cloned().collect();
                    urls.extend(fileservers::mirrors(&servers, self.model, self.file_name, skip, most - urls.len()));
                    log::info!(
                        "GameBanana lists {} file server(s) that are up; {} to try for {}",
                        servers.len(),
                        urls.len(),
                        self.file_name
                    );
                    urls
                }
                Err(e) => {
                    log::warn!("GameBanana's list of file servers could not be read ({}); no other server to try", e.message);
                    self.usual.iter().cloned().collect()
                }
            }
        })
    }
}

/// Fetches the archive into the file's part (continuing a part that is
/// already there) and moves it to `path` once it is complete and checked.
async fn fetch(
    app: &AppHandle,
    id: &str,
    request: &DownloadRequest,
    cancel: &AtomicBool,
    pause: &AtomicBool,
    path: &Path,
) -> Result<(), Stop> {
    let state = app.state::<AppState>();
    // The URL is always rebuilt from the file id; nothing from the UI or the
    // API response is trusted as a download location.
    let usual = gamebanana::download_url(request.file_id);
    let parts = state.downloads.parts_dir();
    let (faster, chosen) = {
        let manager = lock(&state.manager);
        (manager.settings().faster_downloads, manager.settings().file_server.clone())
    };
    // The server chosen in Settings first; GameBanana's own pick if it fails.
    let first = fileservers::file_url(&FileServer { name: chosen, rate: 0.0 }, &request.model, &request.file_name);
    if let Some(first) = &first {
        log::info!("trying the chosen file server first: {first}");
    }
    let url = first.clone().unwrap_or_else(|| usual.clone());
    let mirrors = GameBananaMirrors {
        http: &state.http,
        model: &request.model,
        file_name: &request.file_name,
        usual: first.is_some().then_some(usual),
    };
    let client = state.http.client();
    let job = Transfer {
        client: &client,
        url: &url,
        mirrors: &mirrors,
        file_id: request.file_id,
        size_hint: request.file_size,
        md5: request.md5.as_deref().filter(|m| resume::is_md5(m)),
        parts: &parts,
        cancel,
        pause,
        allowed: is_allowed_host,
        pieces: if faster { resume::MAX_PIECES } else { 1 },
        min_piece: MIN_PIECE,
        stall: STALL,
    };
    let mut last_emit: Option<Instant> = None;
    let size = transfer(&job, |p| {
        if last_emit.is_none_or(|t| t.elapsed() >= Duration::from_millis(250)) {
            last_emit = Some(Instant::now());
            state.downloads.update(id, |item| {
                item.received = p.received;
                item.total = p.total;
                item.speed = p.speed;
                item.server = p.server.clone();
                item.pieces = p.pieces.max(1) as u32;
                item.switched = p.switched.clone();
                item.quiet = p.quiet;
                item.slow = p.slow;
            });
            state.downloads.emit(app);
        }
    })
    .await?;

    // The finished part becomes the archive the installer reads.
    let (part, record) = resume::part_paths(&parts, request.file_id);
    tokio::fs::rename(&part, path)
        .await
        .map_err(|e| failed(format!("could not move the download into place: {e}"), true))?;
    let _ = tokio::fs::remove_file(&record).await;
    state.downloads.update(id, |item| {
        item.received = size;
        item.total = size;
        item.speed = 0;
        item.switched = None;
        item.quiet = 0;
        item.slow = false;
    });
    log::info!("downloaded \"{}\" ({size} bytes)", request.name);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_up_cleanup_keeps_only_the_saved_parts() {
        let dir = tempfile::tempdir().unwrap();
        let parts = dir.path().join("parts");
        std::fs::create_dir_all(&parts).unwrap();
        for name in ["5.part", "5.part.json", "5.part.0", "5.part.3", "6.part", "6.part.json", "6.part.1", "junk.tmp", "5.part.9"] {
            std::fs::write(parts.join(name), b"x").unwrap();
        }
        std::fs::write(dir.path().join("queue.json"), b"[]").unwrap();
        std::fs::write(dir.path().join("dl_abc_mod.zip"), b"zip").unwrap();
        std::fs::create_dir_all(dir.path().join("stale")).unwrap();
        clean_downloads_dir(dir.path(), &HashSet::from([5]));
        let mut left: Vec<String> = std::fs::read_dir(&parts)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        left.sort();
        assert_eq!(left, ["5.part", "5.part.0", "5.part.3", "5.part.json"]);
        assert!(dir.path().join("queue.json").exists());
        assert!(!dir.path().join("dl_abc_mod.zip").exists());
        assert!(!dir.path().join("stale").exists());
    }

    fn request(file_id: u64, name: &str) -> DownloadRequest {
        DownloadRequest {
            model: "Mod".into(),
            item_id: 1000 + file_id,
            file_id,
            file_name: format!("{name}.zip"),
            file_size: 1000,
            file_added: 0,
            name: name.into(),
            author: None,
            category: None,
            hero: None,
            thumbnail: None,
            images: Vec::new(),
            description: None,
            version: None,
            nsfw: false,
            replace_mod_id: None,
            replaces_file: None,
            file_label: None,
            use_after: false,
            md5: None,
        }
    }

    #[test]
    fn a_saved_queue_comes_back_paused_with_its_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let downloads = Downloads::new(dir.path().to_path_buf());
        let saved = vec![
            SavedDownload { request: request(5, "Paused one"), started_at: 10, paused: true },
            SavedDownload { request: request(6, "Running one"), started_at: 20, paused: false },
            SavedDownload { request: request(5, "Same file again"), started_at: 30, paused: true },
            SavedDownload { request: DownloadRequest { model: "Bogus".into(), ..request(7, "Bad") }, started_at: 40, paused: true },
        ];
        util::write_json(&dir.path().join("queue.json"), &saved).unwrap();
        let parts = dir.path().join("parts");
        std::fs::create_dir_all(&parts).unwrap();
        std::fs::write(parts.join("5.part"), vec![1u8; 400]).unwrap();
        let record = PartRecord { file_id: 5, total: 900, etag: Some("\"e\"".into()), ..PartRecord::default() };
        util::write_json(&parts.join("5.part.json"), &record).unwrap();

        assert_eq!(downloads.restore(), 2);
        let list = downloads.list();
        let one = list.iter().find(|d| d.file_id == 5).unwrap();
        assert_eq!((one.status, one.received, one.total, one.note.is_none()), (Status::Paused, 400, 900, true));
        let two = list.iter().find(|d| d.file_id == 6).unwrap();
        assert_eq!((two.status, two.received, two.total), (Status::Paused, 0, 1000));
        assert_eq!(two.note.as_deref(), Some(INTERRUPTED_NOTE));
        // The queue file now lists the two that came back.
        let again: Vec<SavedDownload> = util::read_json(&dir.path().join("queue.json")).unwrap().unwrap();
        assert_eq!(again.len(), 2);
        assert!(parts.join("5.part").exists());
    }

    #[test]
    fn a_download_in_pieces_comes_back_with_what_its_pieces_hold() {
        let dir = tempfile::tempdir().unwrap();
        let downloads = Downloads::new(dir.path().to_path_buf());
        let saved = vec![SavedDownload { request: request(8, "In pieces"), started_at: 10, paused: true }];
        util::write_json(&dir.path().join("queue.json"), &saved).unwrap();
        let parts = dir.path().join("parts");
        std::fs::create_dir_all(&parts).unwrap();
        let pieces = resume::split(1000, 4, 1);
        std::fs::write(resume::piece_path(&parts, 8, 0), vec![1u8; 250]).unwrap();
        std::fs::write(resume::piece_path(&parts, 8, 2), vec![1u8; 100]).unwrap();
        // Longer than its piece: only the piece's size counts.
        std::fs::write(resume::piece_path(&parts, 8, 3), vec![1u8; 300]).unwrap();
        let record = PartRecord { file_id: 8, total: 1000, pieces, ..PartRecord::default() };
        util::write_json(&parts.join("8.part.json"), &record).unwrap();

        assert_eq!(downloads.restore(), 1);
        let item = &downloads.list()[0];
        assert_eq!((item.received, item.total), (250 + 100 + 250, 1000));
        assert!(resume::piece_path(&parts, 8, 2).exists(), "the cleanup keeps the pieces");
        // A listed download keeps its pieces; a file nothing needs loses them.
        downloads.discard_part(8);
        assert!(resume::piece_path(&parts, 8, 0).exists());
        for index in 0..2 {
            std::fs::write(resume::piece_path(&parts, 9, index), b"x").unwrap();
        }
        std::fs::write(parts.join("9.part.json"), b"{}").unwrap();
        downloads.discard_part(9);
        assert!((0..4).all(|i| !resume::piece_path(&parts, 9, i).exists()));
        assert!(!parts.join("9.part.json").exists());
    }
}
