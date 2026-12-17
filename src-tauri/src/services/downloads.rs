//! Download queue: fetches mod archives from GameBanana, reports progress to
//! the UI and installs each file into the library when it has arrived.
//!
//! While Deadlock is running (and the setting for it is on) nothing that
//! arrives reaches the game folder: a new mod is added switched off, and an
//! update waits here until the game has been closed.

use crate::services::hold::{self, WAITING_NOTE};
use crate::services::http::{describe, is_allowed_host};
use crate::state::{apply_if_auto, lock, snapshot, AppState};
use dcmm_core::gamebanana;
use dcmm_core::model::{ModMeta, ModSource};
use dcmm_core::util;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Queued,
    Downloading,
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
            Status::Queued | Status::Downloading | Status::Waiting | Status::Installing
        )
    }
}

/// What the UI asks for when the user clicks "Install" on a file.
#[derive(Debug, Clone, Deserialize)]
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
}

pub struct Downloads {
    entries: Mutex<Vec<Entry>>,
    /// How many downloads may run at once (mirrors the user setting).
    limit: AtomicUsize,
}

impl Default for Downloads {
    fn default() -> Self {
        Downloads {
            entries: Mutex::new(Vec::new()),
            limit: AtomicUsize::new(2),
        }
    }
}

impl Downloads {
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

    /// Adds a download unless the same file is already on its way.
    pub fn enqueue(&self, app: &AppHandle, request: DownloadRequest) -> Result<(), String> {
        gamebanana::check_model(&request.model).map_err(|e| e.to_string())?;
        if request.file_id == 0 || request.item_id == 0 {
            return Err("the download request is missing its file".into());
        }
        {
            let mut entries = self.entries();
            let duplicate = entries
                .iter()
                .any(|e| e.item.status.is_active() && e.request.file_id == request.file_id);
            if duplicate {
                log::info!("file {} is already queued; ignoring", request.file_id);
                return Ok(());
            }
            // Forget old finished entries.
            while entries.len() >= HISTORY {
                match entries.iter().position(|e| !e.item.status.is_active()) {
                    Some(index) => {
                        entries.remove(index);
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
            });
        }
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
                    to_start.push((entry.item.id.clone(), entry.request.clone(), entry.cancel.clone()));
                }
            }
        }
        for (id, request, cancel) in to_start {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                run(app, id, request, cancel).await;
            });
        }
    }

    pub fn cancel(&self, app: &AppHandle, id: &str) {
        {
            let mut entries = self.entries();
            if let Some(entry) = entries.iter_mut().find(|e| e.item.id == id) {
                entry.cancel.store(true, Ordering::SeqCst);
                if entry.item.status == Status::Queued {
                    entry.item.status = Status::Cancelled;
                    entry.item.finished_at = Some(util::now_unix());
                }
                log::info!("cancel requested for download \"{}\"", entry.item.name);
            }
        }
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
        self.entries().retain(|e| e.item.status.is_active());
        self.emit(app);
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
    state.downloads.emit(app);
    state.downloads.pump(app);
}

async fn run(app: AppHandle, id: String, request: DownloadRequest, cancel: Arc<AtomicBool>) {
    let state = app.state::<AppState>();
    let path = state.data_dir.join("downloads").join(format!(
        "{id}_{}",
        util::sanitize_file_name(&request.file_name)
    ));

    match fetch(&app, &id, &request, &cancel, &path).await {
        Ok(()) => {}
        Err(Stop::Cancelled) => {
            let _ = tokio::fs::remove_file(&path).await;
            log::info!("download \"{}\" cancelled", request.name);
            finish(&app, &id, Status::Cancelled, None, None);
            return;
        }
        Err(Stop::Failed(message)) => {
            let _ = tokio::fs::remove_file(&path).await;
            log::error!("download \"{}\" failed: {message}", request.name);
            finish(&app, &id, Status::Failed, Some(message), None);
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

enum Stop {
    Cancelled,
    Failed(String),
}

/// Streams the archive to `path`, publishing progress a few times a second.
async fn fetch(
    app: &AppHandle,
    id: &str,
    request: &DownloadRequest,
    cancel: &AtomicBool,
    path: &PathBuf,
) -> Result<(), Stop> {
    let state = app.state::<AppState>();
    let fail = |message: String| Stop::Failed(message);
    if cancel.load(Ordering::SeqCst) {
        return Err(Stop::Cancelled);
    }

    // The URL is always rebuilt from the file id; nothing from the UI or the
    // API response is trusted as a download location.
    let url = gamebanana::download_url(request.file_id);
    let response = state
        .http
        .client()
        .get(&url)
        .send()
        .await
        .map_err(|e| fail(describe(&e, &url).message))?;
    if !is_allowed_host(response.url().as_str()) {
        return Err(fail("the download was redirected to an unexpected host".into()));
    }
    if !response.status().is_success() {
        return Err(fail(format!(
            "GameBanana answered with HTTP {} for this file",
            response.status().as_u16()
        )));
    }
    // Only a Content-Length header is binding; the size from the API is a hint.
    let expected = response.content_length();
    let total = expected.unwrap_or(request.file_size);
    if total > MAX_DOWNLOAD_BYTES {
        return Err(fail("the file is larger than DCMM's download limit".into()));
    }
    state.downloads.update(id, |item| item.total = total);

    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| fail(format!("could not create the downloads folder: {e}")))?;
    }
    let mut file = tokio::fs::File::create(path)
        .await
        .map_err(|e| fail(format!("could not create {}: {e}", path.display())))?;

    let mut stream = response.bytes_stream();
    let mut received: u64 = 0;
    let mut last_emit = Instant::now();
    let mut window_start = Instant::now();
    let mut window_bytes: u64 = 0;
    let mut speed: u64 = 0;

    while let Some(chunk) = stream.next().await {
        if cancel.load(Ordering::SeqCst) {
            return Err(Stop::Cancelled);
        }
        let chunk = chunk.map_err(|e| fail(describe(&e, &url).message))?;
        received += chunk.len() as u64;
        window_bytes += chunk.len() as u64;
        if received > MAX_DOWNLOAD_BYTES {
            return Err(fail("the file is larger than DCMM's download limit".into()));
        }
        file.write_all(&chunk)
            .await
            .map_err(|e| fail(format!("could not write the download to disk: {e}")))?;

        let elapsed = window_start.elapsed();
        if elapsed >= Duration::from_millis(1000) {
            speed = (window_bytes as f64 / elapsed.as_secs_f64()) as u64;
            window_start = Instant::now();
            window_bytes = 0;
        }
        if last_emit.elapsed() >= Duration::from_millis(250) {
            last_emit = Instant::now();
            state.downloads.update(id, |item| {
                item.received = received;
                item.speed = speed;
            });
            state.downloads.emit(app);
        }
    }
    file.flush()
        .await
        .map_err(|e| fail(format!("could not write the download to disk: {e}")))?;
    drop(file);

    if let Some(expected) = expected.filter(|n| *n != received) {
        log::warn!(
            "download {id} was cut off: received {received} of {expected} bytes"
        );
        return Err(fail(format!(
            "the download was cut off ({} of {}). Try again.",
            dcmm_core::util::human_size(received),
            dcmm_core::util::human_size(expected)
        )));
    }
    state.downloads.update(id, |item| {
        item.received = received;
        item.total = received.max(total);
    });
    log::info!("downloaded \"{}\" ({received} bytes)", request.name);
    Ok(())
}
