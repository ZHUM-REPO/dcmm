//! The parts of files on the disk: checked when they are whole, and cleared
//! away.

use super::*;

/// The part is the whole file: its size matches what the server said and
/// its checksum what GameBanana publishes.
pub(super) async fn verify(job: &Transfer<'_>, part_path: &Path, total: Option<u64>) -> Result<u64, Stop> {
    let size = tokio::fs::metadata(part_path)
        .await
        .map(|m| m.len())
        .map_err(|e| failed(format!("the download is gone from disk: {e}"), false))?;
    if let Some(total) = total.filter(|n| *n > 0) {
        if size < total {
            log::warn!("file {} was cut off: {size} of {total} bytes", job.file_id);
            return Err(failed(
                format!(
                    "the download was cut off ({} of {}). {RETRY_HINT}",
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

pub(super) async fn read_record(path: &Path) -> Option<PartRecord> {
    let bytes = tokio::fs::read(path).await.ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub(super) async fn write_record(path: &Path, record: &PartRecord) {
    let path = path.to_path_buf();
    let record = record.clone();
    let result = tokio::task::spawn_blocking(move || util::write_json(&path, &record)).await;
    match result {
        Ok(Ok(())) => {}
        Ok(Err(e)) => log::warn!("could not save the download's record (a pause will start over): {e}"),
        Err(e) => log::warn!("could not save the download's record: {e}"),
    }
}

pub(super) async fn remove_part(part: &Path, record: &Path) {
    for path in [part, record] {
        if let Err(e) = tokio::fs::remove_file(path).await {
            if e.kind() != std::io::ErrorKind::NotFound {
                log::warn!("could not remove {}: {e}", path.display());
            }
        }
    }
}

/// Removes the piece files of a file.
pub(super) async fn remove_pieces(dir: &Path, file_id: u64) {
    for index in 0..resume::MAX_PIECES {
        let path = resume::piece_path(dir, file_id, index);
        if let Err(e) = tokio::fs::remove_file(&path).await {
            if e.kind() != std::io::ErrorKind::NotFound {
                log::warn!("could not remove {}: {e}", path.display());
            }
        }
    }
}
