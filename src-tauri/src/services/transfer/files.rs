//! The parts of files on the disk: checked when they are whole, and cleared
//! away.

use super::*;

/// How the checksum of a file is worked out.
type Sum = fn(&Path) -> dcmm_core::error::Result<String>;

/// The part is the whole file: its size matches what the server said and
/// its checksum what GameBanana or the site published.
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
            return Err(failed(format!("the download is larger than the file on {}", job.by()), false));
        }
    }
    if size == 0 {
        return Err(failed(format!("{} sent an empty file", job.by()), false));
    }
    if let Some(said) = job.exact.filter(|said| *said != size) {
        log::warn!("file {} has {size} bytes, {} says {said}", job.file_id, job.by());
        return Err(failed(format!("the downloaded file does not have the size {} says it has. Retry downloads it again.", job.by()), false));
    }
    let sha256: Sum = |path| dcmm_core::selfupdate::hash_file(path).map(|(sum, _)| sum);
    for (kind, expected, sum) in [("MD5", job.md5, resume::md5_file as Sum), ("SHA-256", job.sha256, sha256)] {
        let Some(expected) = expected else { continue };
        let path = part_path.to_path_buf();
        let actual = tokio::task::spawn_blocking(move || sum(&path))
            .await
            .map_err(|e| failed(format!("could not check the download: {e}"), true))?
            .map_err(|e| failed(format!("could not check the download: {e}"), true))?;
        if !actual.eq_ignore_ascii_case(expected) {
            log::warn!("file {} has {kind} {actual}, {} says {expected}", job.file_id, job.by());
            return Err(failed(format!("the downloaded file does not match {}'s checksum. Retry downloads it again.", job.by()), false));
        }
        log::debug!("file {} matches the {kind} of {}", job.file_id, job.by());
    }
    Ok(size)
}

pub(super) async fn read_record(path: &Path) -> Option<PartRecord> {
    let bytes = match tokio::fs::read(path).await {
        Ok(bytes) => bytes,
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                log::warn!("a download's record could not be read, so it begins anew: {e}");
            }
            return None;
        }
    };
    serde_json::from_slice(&bytes).inspect_err(|e| log::warn!("a download's record is damaged, so it begins anew: {e}")).ok()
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
