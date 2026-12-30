//! What of the queue outlives DCMM: the list of downloads that are not
//! finished, and the parts of their files.

use super::*;

/// Shown on a download that was still running (or waiting for a slot) when
/// DCMM closed.
pub(super) const INTERRUPTED_NOTE: &str = "Stopped when DCMM closed. Resume continues where it stopped.";

/// With "faster downloads", no piece is smaller than this, so files from
/// 8 MB on are split (into four pieces from 16 MB on).
pub(super) const MIN_PIECE: u64 = 4 * 1024 * 1024;

/// A download written to `queue.json` for the next start.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct SavedDownload {
    pub(super) request: DownloadRequest,
    pub(super) started_at: i64,
    /// Paused on purpose (otherwise it was running or waiting for a slot).
    #[serde(default)]
    pub(super) paused: bool,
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
pub(super) fn clean_downloads_dir(dir: &Path, keep: &HashSet<u64>) {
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
    for item in util::entries(dir) {
        let path = item.path();
        let name = item.file_name().to_string_lossy().to_string();
        if name == "queue.json" {
            continue;
        }
        if name == "parts" && path.is_dir() {
            for part in util::entries(&path) {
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

impl Downloads {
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
            if (r.site.is_none() && gamebanana::check_model(&r.model).is_err()) || r.file_id == 0 || r.item_id == 0 {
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
                    nsfw: r.nsfw,
                    nsfw_likely: !r.nsfw && dcmm_core::gamebanana::looks_mature(&r.name),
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
                    fault: false,
                    scan: None,
                    requires: None,
                    note: (!s.paused).then(|| INTERRUPTED_NOTE.to_string()),
                    mod_id: None,
                    config: None,
                    is_update: r.replace_mod_id.is_some(),
                    site: r.site.as_ref().map(|s| s.site_name.clone()),
                    chosen: r.site.as_ref().is_some_and(|s| s.vpks.is_some()),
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
    pub(super) fn save(&self) {
        let _turn = self.saving.lock().unwrap_or_else(|e| e.into_inner());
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
    pub(super) fn discard_part(&self, file_id: u64) {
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
}
