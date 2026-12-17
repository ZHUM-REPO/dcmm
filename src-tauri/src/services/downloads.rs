//! Download queue: fetches mod archives from GameBanana, reports progress to
//! the UI and installs each file into the library when it has arrived.
//!
//! A download can be paused and resumed. Its bytes stay in a part file
//! (`downloads/parts/<file id>.part`, with a small record of what the server
//! said about the file), and the rest is asked for with an HTTP Range request
//! whose answer `dcmm_core::resume` checks before a byte of it is kept. The
//! file is compared with GameBanana's MD5 checksum when it is complete.
//! Downloads that are not finished are written to `downloads/queue.json` and
//! come back paused after a restart.
//!
//! While Deadlock is running (and the setting for it is on) nothing that
//! arrives reaches the game folder: a new mod is added switched off, and an
//! update waits here until the game has been closed.

use crate::services::hold::{self, WAITING_NOTE};
use crate::services::http::{describe, is_allowed_host};
use crate::state::{apply_if_auto, lock, snapshot, AppState};
use dcmm_core::gamebanana;
use dcmm_core::model::{ModMeta, ModSource};
use dcmm_core::resume::{self, Answer, PartRecord};
use dcmm_core::util;
use futures_util::StreamExt;
use reqwest::header::{ACCEPT_ENCODING, CONTENT_RANGE, CONTENT_TYPE, ETAG, IF_RANGE, LAST_MODIFIED, RANGE};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::AsyncWriteExt;

pub const EVENT_DOWNLOADS: &str = "downloads://changed";
pub const EVENT_LIBRARY: &str = "library://changed";

/// Finished entries beyond this many are forgotten.
const HISTORY: usize = 60;
/// Archives larger than this are refused (GameBanana's own limit is lower).
const MAX_DOWNLOAD_BYTES: u64 = 8 * 1024 * 1024 * 1024;
/// Shown on a download that was still running (or waiting for a slot) when
/// DCMM closed.
const INTERRUPTED_NOTE: &str = "Stopped when DCMM closed. Resume continues where it stopped.";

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
    pub error: Option<String>,
    /// Something worth knowing that is not an error, e.g. why a mod was
    /// added switched off.
    pub note: Option<String>,
    /// Library id of the mod once it is installed.
    pub mod_id: Option<String>,
    pub is_update: bool,
    pub started_at: i64,
    pub finished_at: Option<i64>,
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
    /// `<data>/downloads`: archives on their way, part files, the saved queue.
    dir: PathBuf,
}

impl Downloads {
    pub fn new(dir: PathBuf) -> Self {
        Downloads {
            entries: Mutex::new(Vec::new()),
            limit: AtomicUsize::new(2),
            dir,
        }
    }

    fn parts_dir(&self) -> PathBuf {
        self.dir.join("parts")
    }

    fn queue_file(&self) -> PathBuf {
        self.dir.join("queue.json")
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
                    error: None,
                    note: (!s.paused).then(|| INTERRUPTED_NOTE.to_string()),
                    mod_id: None,
                    is_update: r.replace_mod_id.is_some(),
                    started_at: s.started_at,
                    finished_at: None,
                },
                request: s.request,
                cancel: Arc::new(AtomicBool::new(false)),
                pause: Arc::new(AtomicBool::new(false)),
            });
        }
        clean_downloads_dir(&self.dir, &keep);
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
            std::fs::create_dir_all(&self.dir)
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
        let (part, record) = resume::part_paths(&self.parts_dir(), file_id);
        for path in [part, record] {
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
                    error: None,
                    note: None,
                    mod_id: None,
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
    match util::read_json::<PartRecord>(&record) {
        Ok(Some(r)) if r.file_id == file_id => {
            let received = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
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
                let part_name = part.file_name().to_string_lossy().to_string();
                let id = part_name
                    .strip_suffix(".part")
                    .or_else(|| part_name.strip_suffix(".part.json"))
                    .and_then(|stem| stem.parse::<u64>().ok());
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
        .dir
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
        let replaces = {
            let m = lock(&manager);
            let source = gamebanana_source(&request);
            m.install_target(Some(&source), request.replace_mod_id.as_deref())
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
    };
    let archive = path.clone();
    let replace = request.replace_mod_id.clone();
    let hold = held.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let mut m = lock(&manager);
        // The mod being updated may have been removed in the meantime.
        let replace = replace.filter(|id| m.get_mod(id).is_ok());
        let is_new = m.install_target(meta.source.as_ref(), replace.as_deref()).is_none();
        // "Switch new mods on" can be off: then a new mod simply stays off.
        let wanted_on = m.settings().enable_new_mods;
        // Only a new mod is ever held here; updates waited above.
        let held_off = hold.is_some() && is_new && wanted_on;
        let installed = m.install_as(&archive, meta, replace.as_deref(), wanted_on && !held_off)?;
        if held_off {
            m.mark_held(&installed.id)?;
        }
        let release = m.settings().release_held_mods;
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
        Ok::<_, dcmm_core::Error>((installed.id, held_off.then_some(release), snapshot(&mut m, apply_error)))
    })
    .await;
    let _ = tokio::fs::remove_file(&path).await;

    match outcome {
        Ok(Ok((mod_id, held_off, library))) => {
            if let Err(e) = app.emit(EVENT_LIBRARY, &library) {
                log::warn!("could not notify the UI about the new mod: {e}");
            }
            if let Some(release) = held_off {
                // The UI shows this note in place of the usual "Installed".
                state.downloads.update(&id, |item| item.note = Some(hold::held_note(release).into()));
                hold::watch_for_release(&app);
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

pub(crate) enum Stop {
    Cancelled,
    Paused,
    /// `keep_part`: what arrived is kept, so a retry continues from there.
    Failed { message: String, keep_part: bool },
}

fn failed(message: impl Into<String>, keep_part: bool) -> Stop {
    Stop::Failed {
        message: message.into(),
        keep_part,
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
    let url = gamebanana::download_url(request.file_id);
    let parts = state.downloads.parts_dir();
    let job = Transfer {
        client: state.http.client(),
        url: &url,
        file_id: request.file_id,
        size_hint: request.file_size,
        md5: request.md5.as_deref().filter(|m| resume::is_md5(m)),
        parts: &parts,
        cancel,
        pause,
        allowed: is_allowed_host,
    };
    let mut last_emit: Option<Instant> = None;
    let size = transfer(&job, |received, total, speed| {
        if last_emit.is_none_or(|t| t.elapsed() >= Duration::from_millis(250)) {
            last_emit = Some(Instant::now());
            state.downloads.update(id, |item| {
                item.received = received;
                item.total = total;
                item.speed = speed;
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
    });
    log::info!("downloaded \"{}\" ({size} bytes)", request.name);
    Ok(())
}

/// What one transfer needs. Nothing here refers to the app, so the tests run
/// it against a local server.
pub(crate) struct Transfer<'a> {
    pub client: &'a reqwest::Client,
    pub url: &'a str,
    pub file_id: u64,
    /// The size GameBanana's API gave: shown while the server has not said.
    pub size_hint: u64,
    /// GameBanana's MD5 checksum, compared at the end.
    pub md5: Option<&'a str>,
    /// Folder of the part files.
    pub parts: &'a Path,
    pub cancel: &'a AtomicBool,
    pub pause: &'a AtomicBool,
    /// Whether the address the answer finally came from may be used.
    pub allowed: fn(&str) -> bool,
}

/// Downloads `job.url` into the file's part, continuing a part that is
/// already there, and returns the file's size once it is complete (and its
/// checksum matches). `progress` gets the bytes received, the expected total
/// and the speed; it is called for every chunk.
pub(crate) async fn transfer(job: &Transfer<'_>, mut progress: impl FnMut(u64, u64, u64)) -> Result<u64, Stop> {
    let stop = || {
        if job.cancel.load(Ordering::SeqCst) {
            Some(Stop::Cancelled)
        } else if job.pause.load(Ordering::SeqCst) {
            Some(Stop::Paused)
        } else {
            None
        }
    };
    if let Some(s) = stop() {
        return Err(s);
    }
    tokio::fs::create_dir_all(job.parts)
        .await
        .map_err(|e| failed(format!("could not create the downloads folder: {e}"), false))?;
    let (part_path, record_path) = resume::part_paths(job.parts, job.file_id);

    // What is there already, if it belongs to this file and can be checked:
    // by the server (If-Range) or by the checksum at the end.
    let mut record = read_record(&record_path)
        .await
        .filter(|r| r.file_id == job.file_id);
    let mut offset = match (&record, tokio::fs::metadata(&part_path).await) {
        (Some(_), Ok(meta)) => meta.len(),
        _ => 0,
    };
    if offset > 0 && record.as_ref().and_then(|r| r.if_range()).is_none() && job.md5.is_none() {
        log::info!("the part of file {} cannot be checked; starting over", job.file_id);
        offset = 0;
    }
    if offset == 0 {
        remove_part(&part_path, &record_path).await;
        record = None;
    } else {
        log::info!("continuing file {} from byte {offset}", job.file_id);
    }

    // At most two requests: the rest of the part, then (if the server's
    // answer cannot continue it) the whole file.
    let (response, mut received, binding_total, append) = loop {
        let mut request = job.client.get(job.url).header(ACCEPT_ENCODING, "identity");
        if offset > 0 {
            request = request.header(RANGE, resume::range_header(offset));
            if let Some(validator) = record.as_ref().and_then(|r| r.if_range()) {
                request = request.header(IF_RANGE, validator);
            }
        }
        let response = request.send().await.map_err(|e| {
            let message = describe(&e, job.url).message;
            if offset > 0 {
                failed(format!("{message} Retry continues where it stopped."), true)
            } else {
                failed(message, false)
            }
        })?;
        if !(job.allowed)(response.url().as_str()) {
            remove_part(&part_path, &record_path).await;
            return Err(failed("the download was redirected to an unexpected host", false));
        }
        let status = response.status().as_u16();
        let length = response.content_length();
        if offset == 0 {
            if status != 200 {
                return Err(failed(format!("GameBanana answered with HTTP {status} for this file"), false));
            }
            // Only a Content-Length header is binding; the API's size is a hint.
            break (response, 0, length, false);
        }
        let header = |name| {
            response
                .headers()
                .get(name)
                .and_then(|v: &reqwest::header::HeaderValue| v.to_str().ok())
                .map(str::to_string)
        };
        let content_range = header(CONTENT_RANGE);
        let multipart = header(CONTENT_TYPE)
            .is_some_and(|t| t.trim_start().to_ascii_lowercase().starts_with("multipart/"));
        let known = record.as_ref().map_or(0, |r| r.total);
        match resume::judge(offset, known, status, content_range.as_deref(), length, multipart) {
            Ok(Answer::Append { total }) => break (response, offset, Some(total), true),
            Ok(Answer::Whole) => {
                log::info!("the server sent file {} whole; starting over", job.file_id);
                break (response, 0, length, false);
            }
            Ok(Answer::Complete) => {
                drop(response);
                log::info!("the part of file {} already is the whole file", job.file_id);
                progress(offset, known, 0);
                return verify(job, &part_path, Some(known)).await;
            }
            Ok(Answer::Restart(reason)) => {
                log::warn!("cannot continue file {}: {reason}; starting over", job.file_id);
                drop(response);
                remove_part(&part_path, &record_path).await;
                record = None;
                offset = 0;
            }
            Err(message) => {
                let keep = resume::keep_part_after(status);
                let message = if keep { format!("{message} Retry continues where it stopped.") } else { message };
                return Err(failed(message, keep));
            }
        }
    };
    if binding_total.is_some_and(|n| n > MAX_DOWNLOAD_BYTES) {
        remove_part(&part_path, &record_path).await;
        return Err(failed("the file is larger than DCMM's download limit", false));
    }

    // What the server said about the file, for continuing after a pause.
    let validator = |name| {
        response
            .headers()
            .get(name)
            .and_then(|v: &reqwest::header::HeaderValue| v.to_str().ok())
            .map(str::to_string)
    };
    let new_record = match (&record, append) {
        (Some(old), true) => PartRecord {
            total: binding_total.unwrap_or(old.total),
            ..old.clone()
        },
        _ => PartRecord {
            file_id: job.file_id,
            total: binding_total.unwrap_or(0),
            etag: validator(ETAG),
            last_modified: validator(LAST_MODIFIED),
        },
    };
    write_record(&record_path, &new_record).await;

    let file = if append {
        tokio::fs::OpenOptions::new().append(true).open(&part_path).await
    } else {
        tokio::fs::File::create(&part_path).await
    };
    let mut file = file.map_err(|e| failed(format!("could not create {}: {e}", part_path.display()), false))?;

    let shown_total = binding_total.unwrap_or(job.size_hint);
    progress(received, shown_total, 0);
    let mut stream = response.bytes_stream();
    let mut window_start = Instant::now();
    let mut window_bytes: u64 = 0;
    let mut speed: u64 = 0;
    while let Some(chunk) = stream.next().await {
        let chunk = match chunk {
            Ok(chunk) => chunk,
            Err(e) => {
                let _ = file.flush().await;
                let message = describe(&e, job.url).message;
                return Err(failed(format!("{message} Retry continues where it stopped."), true));
            }
        };
        file.write_all(&chunk)
            .await
            .map_err(|e| failed(format!("could not write the download to disk: {e}"), false))?;
        received += chunk.len() as u64;
        window_bytes += chunk.len() as u64;
        if received > MAX_DOWNLOAD_BYTES || binding_total.is_some_and(|n| received > n) {
            drop(file);
            remove_part(&part_path, &record_path).await;
            return Err(failed("GameBanana sent more than the file's size", false));
        }
        let elapsed = window_start.elapsed();
        if elapsed >= Duration::from_millis(1000) {
            speed = (window_bytes as f64 / elapsed.as_secs_f64()) as u64;
            window_start = Instant::now();
            window_bytes = 0;
        }
        progress(received, shown_total.max(received), speed);
        // Checked after the chunk is on disk, so a pause keeps it.
        if let Some(s) = stop() {
            file.flush()
                .await
                .map_err(|e| failed(format!("could not write the download to disk: {e}"), false))?;
            return Err(s);
        }
    }
    file.flush()
        .await
        .map_err(|e| failed(format!("could not write the download to disk: {e}"), false))?;
    drop(file);
    verify(job, &part_path, binding_total).await
}

/// The part is the whole file: its size matches what the server said and
/// its checksum what GameBanana publishes.
async fn verify(job: &Transfer<'_>, part_path: &Path, total: Option<u64>) -> Result<u64, Stop> {
    let size = tokio::fs::metadata(part_path)
        .await
        .map(|m| m.len())
        .map_err(|e| failed(format!("the download is gone from disk: {e}"), false))?;
    if let Some(total) = total.filter(|n| *n > 0) {
        if size < total {
            log::warn!("file {} was cut off: {size} of {total} bytes", job.file_id);
            return Err(failed(
                format!(
                    "the download was cut off ({} of {}). Retry continues where it stopped.",
                    util::human_size(size),
                    util::human_size(total)
                ),
                true,
            ));
        }
        if size > total {
            return Err(failed("the download is larger than the file on GameBanana", false));
        }
    }
    if size == 0 {
        return Err(failed("GameBanana sent an empty file", false));
    }
    if let Some(expected) = job.md5 {
        let path = part_path.to_path_buf();
        let actual = tokio::task::spawn_blocking(move || resume::md5_file(&path))
            .await
            .map_err(|e| failed(format!("could not check the download: {e}"), true))?
            .map_err(|e| failed(format!("could not check the download: {e}"), true))?;
        if !actual.eq_ignore_ascii_case(expected) {
            log::warn!("file {} has MD5 {actual}, GameBanana says {expected}", job.file_id);
            return Err(failed(
                "the downloaded file does not match GameBanana's checksum. Retry downloads it again.",
                false,
            ));
        }
        log::debug!("file {} matches GameBanana's checksum", job.file_id);
    }
    Ok(size)
}

async fn read_record(path: &Path) -> Option<PartRecord> {
    let bytes = tokio::fs::read(path).await.ok()?;
    serde_json::from_slice(&bytes).ok()
}

async fn write_record(path: &Path, record: &PartRecord) {
    let path = path.to_path_buf();
    let record = record.clone();
    let result = tokio::task::spawn_blocking(move || util::write_json(&path, &record)).await;
    match result {
        Ok(Ok(())) => {}
        Ok(Err(e)) => log::warn!("could not save the download's record (a pause will start over): {e}"),
        Err(e) => log::warn!("could not save the download's record: {e}"),
    }
}

async fn remove_part(part: &Path, record: &Path) {
    for path in [part, record] {
        if let Err(e) = tokio::fs::remove_file(path).await {
            if e.kind() != std::io::ErrorKind::NotFound {
                log::warn!("could not remove {}: {e}", path.display());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;
    use tokio::net::TcpListener;

    /// How the test server answers the next request.
    #[derive(Clone)]
    struct Behaviour {
        body: Arc<Vec<u8>>,
        etag: &'static str,
        /// Honours Range requests (otherwise always sends the whole file).
        ranges: bool,
        /// Claims to send the asked-for range but starts at byte 0.
        wrong_start: bool,
        /// Closes the connection after this many bytes of the body.
        cut_after: Option<usize>,
        /// Stops for a long while after this many bytes of the body, so a
        /// pause in the test lands exactly there however slow the machine is.
        hold_after: Option<usize>,
    }

    fn body(n: usize, seed: usize) -> Arc<Vec<u8>> {
        Arc::new((0..n).map(|i| ((i * 31 + seed) % 251) as u8).collect())
    }

    /// A small HTTP/1.1 file server: answers Range and If-Range like a real
    /// one, sends the body in pieces (so a transfer can be paused halfway)
    /// and keeps every request's head for the test to look at.
    async fn serve(behaviour: Arc<Mutex<Behaviour>>, heads: Arc<Mutex<Vec<String>>>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let b = behaviour.lock().unwrap().clone();
                let heads = heads.clone();
                tokio::spawn(async move {
                    let mut head = Vec::new();
                    let mut buffer = [0u8; 1024];
                    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                        match socket.read(&mut buffer).await {
                            Ok(0) | Err(_) => return,
                            Ok(n) => head.extend_from_slice(&buffer[..n]),
                        }
                    }
                    let head = String::from_utf8_lossy(&head).to_ascii_lowercase();
                    heads.lock().unwrap().push(head.clone());
                    let header = |name: &str| {
                        head.lines().find_map(|line| {
                            let (key, value) = line.split_once(':')?;
                            (key.trim() == name).then(|| value.trim().to_string())
                        })
                    };
                    let asked = header("range")
                        .and_then(|r| r.strip_prefix("bytes=")?.strip_suffix('-')?.parse::<usize>().ok());
                    let same_file = header("if-range").is_none_or(|v| v == b.etag.to_ascii_lowercase());
                    let total = b.body.len();
                    let mut response;
                    let from = match asked {
                        Some(start) if b.ranges && same_file && start < total => {
                            let claimed = if b.wrong_start { 0 } else { start };
                            response = format!(
                                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {claimed}-{}/{total}\r\nContent-Length: {}\r\n",
                                total - 1,
                                total - claimed
                            );
                            claimed
                        }
                        _ => {
                            response = format!("HTTP/1.1 200 OK\r\nContent-Length: {total}\r\n");
                            0
                        }
                    };
                    response += &format!("ETag: {}\r\nConnection: close\r\n\r\n", b.etag);
                    if socket.write_all(response.as_bytes()).await.is_err() {
                        return;
                    }
                    let end = b.cut_after.map_or(total, |n| (from + n).min(total));
                    let gate = b.hold_after.map_or(end, |n| (from + n).min(end));
                    for (part, pace) in [(&b.body[from..gate], true), (&b.body[gate..end], false)] {
                        if !pace && gate < end {
                            tokio::time::sleep(Duration::from_secs(3)).await;
                        }
                        for piece in part.chunks(8 * 1024) {
                            if socket.write_all(piece).await.is_err() {
                                return;
                            }
                            tokio::time::sleep(Duration::from_millis(1)).await;
                        }
                    }
                    let _ = socket.shutdown().await;
                });
            }
        });
        format!("http://{address}/file.zip")
    }

    struct Setup {
        url: String,
        behaviour: Arc<Mutex<Behaviour>>,
        heads: Arc<Mutex<Vec<String>>>,
        client: reqwest::Client,
        parts: tempfile::TempDir,
        cancel: AtomicBool,
        pause: AtomicBool,
    }

    async fn setup(behaviour: Behaviour) -> Setup {
        let behaviour = Arc::new(Mutex::new(behaviour));
        let heads = Arc::new(Mutex::new(Vec::new()));
        let url = serve(behaviour.clone(), heads.clone()).await;
        Setup {
            url,
            behaviour,
            heads,
            // The machine's proxy settings must not catch 127.0.0.1.
            client: reqwest::Client::builder().no_proxy().build().unwrap(),
            parts: tempfile::tempdir().unwrap(),
            cancel: AtomicBool::new(false),
            pause: AtomicBool::new(false),
        }
    }

    impl Setup {
        /// Runs one transfer; with `pause_at`, pauses once that many bytes
        /// have arrived.
        async fn run(&self, md5: Option<&str>, pause_at: Option<u64>) -> Result<u64, Stop> {
            let job = Transfer {
                client: &self.client,
                url: &self.url,
                file_id: 77,
                size_hint: 0,
                md5,
                parts: self.parts.path(),
                cancel: &self.cancel,
                pause: &self.pause,
                allowed: |_| true,
            };
            transfer(&job, |received, _, _| {
                if pause_at.is_some_and(|at| received >= at) {
                    self.pause.store(true, Ordering::SeqCst);
                }
            })
            .await
        }

        fn part(&self) -> Vec<u8> {
            std::fs::read(resume::part_paths(self.parts.path(), 77).0).unwrap_or_default()
        }

        fn md5_of(&self, data: &[u8]) -> String {
            let path = self.parts.path().join("expected");
            std::fs::write(&path, data).unwrap();
            resume::md5_file(&path).unwrap()
        }
    }

    fn behaviour(body: Arc<Vec<u8>>) -> Behaviour {
        Behaviour {
            body,
            etag: "\"v1\"",
            ranges: true,
            wrong_start: false,
            cut_after: None,
            hold_after: None,
        }
    }

    /// Lets the next request through without stopping halfway.
    fn open_gate(s: &Setup) {
        s.behaviour.lock().unwrap().hold_after = None;
        s.pause.store(false, Ordering::SeqCst);
    }

    fn outcome(result: &Result<u64, Stop>) -> String {
        match result {
            Ok(n) => format!("ok {n}"),
            Err(Stop::Paused) => "paused".into(),
            Err(Stop::Cancelled) => "cancelled".into(),
            Err(Stop::Failed { message, keep_part }) => format!("failed (keep {keep_part}): {message}"),
        }
    }

    #[tokio::test]
    async fn a_paused_download_continues_where_it_stopped() {
        let data = body(300_000, 1);
        let mut b = behaviour(data.clone());
        b.hold_after = Some(100_000);
        let s = setup(b).await;
        let md5 = s.md5_of(&data);

        let first = s.run(Some(&md5), Some(100_000)).await;
        assert_eq!(outcome(&first), "paused");
        let kept = s.part();
        assert_eq!(kept.len(), 100_000);
        assert_eq!(kept[..], data[..kept.len()]);

        open_gate(&s);
        let second = s.run(Some(&md5), None).await;
        assert_eq!(outcome(&second), format!("ok {}", data.len()));
        assert_eq!(s.part(), *data);

        let heads = s.heads.lock().unwrap().clone();
        assert_eq!(heads.len(), 2, "one request each time");
        assert!(!heads[0].contains("\r\nrange:"));
        assert!(heads[1].contains(&format!("\r\nrange: bytes={}-", kept.len())), "{}", heads[1]);
        assert!(heads[1].contains("\r\nif-range: \"v1\""));
        assert!(heads[1].contains("\r\naccept-encoding: identity"));
    }

    #[tokio::test]
    async fn a_server_that_ignores_ranges_sends_the_whole_file_again() {
        let data = body(200_000, 2);
        let mut b = behaviour(data.clone());
        b.ranges = false;
        b.hold_after = Some(50_000);
        let s = setup(b).await;
        assert_eq!(outcome(&s.run(None, Some(50_000)).await), "paused");
        open_gate(&s);
        assert_eq!(outcome(&s.run(None, None).await), format!("ok {}", data.len()));
        assert_eq!(s.part(), *data, "the old bytes were replaced, not added to");
    }

    #[tokio::test]
    async fn a_changed_file_is_not_spliced_onto_the_old_part() {
        let old = body(200_000, 3);
        let mut b = behaviour(old);
        b.hold_after = Some(60_000);
        let s = setup(b).await;
        assert_eq!(outcome(&s.run(None, Some(60_000)).await), "paused");
        // The file changed on the server: If-Range no longer matches.
        let new = body(150_000, 4);
        {
            let mut b = s.behaviour.lock().unwrap();
            b.body = new.clone();
            b.etag = "\"v2\"";
        }
        open_gate(&s);
        assert_eq!(outcome(&s.run(None, None).await), format!("ok {}", new.len()));
        assert_eq!(s.part(), *new);
    }

    #[tokio::test]
    async fn a_wrong_range_is_dropped_and_the_file_fetched_whole() {
        let data = body(200_000, 5);
        let mut b = behaviour(data.clone());
        b.hold_after = Some(70_000);
        let s = setup(b).await;
        assert_eq!(outcome(&s.run(None, Some(70_000)).await), "paused");
        s.behaviour.lock().unwrap().wrong_start = true;
        open_gate(&s);
        assert_eq!(outcome(&s.run(None, None).await), format!("ok {}", data.len()));
        assert_eq!(s.part(), *data);
        let heads = s.heads.lock().unwrap().clone();
        assert_eq!(heads.len(), 3, "paused, refused range, whole file");
        assert!(!heads[2].contains("\r\nrange:"));
    }

    #[tokio::test]
    async fn a_cut_connection_keeps_the_part_for_the_retry() {
        let data = body(250_000, 6);
        let mut b = behaviour(data.clone());
        b.cut_after = Some(90_000);
        let s = setup(b).await;
        let md5 = s.md5_of(&data);
        let first = s.run(Some(&md5), None).await;
        let text = outcome(&first);
        assert!(text.starts_with("failed (keep true)"), "{text}");
        assert!(text.contains("Retry continues where it stopped"), "{text}");
        assert_eq!(s.part().len(), 90_000);

        s.behaviour.lock().unwrap().cut_after = None;
        assert_eq!(outcome(&s.run(Some(&md5), None).await), format!("ok {}", data.len()));
        assert_eq!(s.part(), *data);
    }

    #[tokio::test]
    async fn a_wrong_checksum_fails_and_the_part_is_not_kept() {
        let data = body(120_000, 7);
        let s = setup(behaviour(data)).await;
        let result = s.run(Some("00000000000000000000000000000000"), None).await;
        let text = outcome(&result);
        assert!(text.starts_with("failed (keep false)") && text.contains("checksum"), "{text}");
    }

    #[tokio::test]
    async fn a_part_with_no_way_to_check_it_starts_over() {
        let data = body(100_000, 8);
        let mut b = behaviour(data.clone());
        b.etag = "W/\"weak\"";
        b.hold_after = Some(30_000);
        let s = setup(b).await;
        assert_eq!(outcome(&s.run(None, Some(30_000)).await), "paused");
        open_gate(&s);
        // A weak ETag cannot go into If-Range and there is no checksum.
        assert_eq!(outcome(&s.run(None, None).await), format!("ok {}", data.len()));
        let heads = s.heads.lock().unwrap().clone();
        assert!(!heads[1].contains("\r\nrange:"), "{}", heads[1]);
        assert_eq!(s.part(), *data);
    }

    #[tokio::test]
    async fn cancelling_stops_before_anything_is_asked() {
        let s = setup(behaviour(body(10_000, 9))).await;
        s.cancel.store(true, Ordering::SeqCst);
        assert_eq!(outcome(&s.run(None, None).await), "cancelled");
        assert!(s.heads.lock().unwrap().is_empty());
    }

    #[test]
    fn the_start_up_cleanup_keeps_only_the_saved_parts() {
        let dir = tempfile::tempdir().unwrap();
        let parts = dir.path().join("parts");
        std::fs::create_dir_all(&parts).unwrap();
        for name in ["5.part", "5.part.json", "6.part", "6.part.json", "junk.tmp"] {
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
        assert_eq!(left, ["5.part", "5.part.json"]);
        assert!(dir.path().join("queue.json").exists());
        assert!(!dir.path().join("dl_abc_mod.zip").exists());
        assert!(!dir.path().join("stale").exists());
    }

    #[test]
    fn a_saved_queue_comes_back_paused_with_its_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let downloads = Downloads::new(dir.path().to_path_buf());
        let request = |file_id: u64, name: &str| DownloadRequest {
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
            md5: None,
        };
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
        util::write_json(&parts.join("5.part.json"), &PartRecord { file_id: 5, total: 900, etag: Some("\"e\"".into()), last_modified: None }).unwrap();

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
}
