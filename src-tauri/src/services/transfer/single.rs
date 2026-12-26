//! A file over one connection.

use super::*;

/// Fetches the file as one stream, moving to another server when one fails.
pub(super) async fn single(
    job: &Transfer<'_>,
    progress: &mut impl FnMut(&Progress),
    state: &mut Progress,
    slow: &mut SlowWatch,
) -> Result<u64, Stop> {
    let mut sources = Sources::new(job.mirrors, vec![job.url.to_string()]);
    let mut url = sources.first(job.url);
    loop {
        match single_try(job, &url, progress, state, slow).await {
            Ok(size) => return Ok(size),
            Err(Problem::Stop(stop)) => return Err(stop),
            Err(Problem::Server { host, why }) => match sources.next_after(&host).await {
                Some(next) => {
                    state.switched = Some(switch_note(job.file_id, None, &host, &why, &next));
                    url = next;
                }
                None => {
                    let keep = part_has_bytes(job).await;
                    return Err(out_of_servers(job, &host, &why, sources.tried(), keep));
                }
            },
        }
    }
}

/// Whether the part holds bytes that a retry can continue.
async fn part_has_bytes(job: &Transfer<'_>) -> bool {
    let (part, record) = resume::part_paths(job.parts, job.file_id);
    let has_record = read_record(&record).await.is_some_and(|r| r.file_id == job.file_id);
    has_record && tokio::fs::metadata(&part).await.is_ok_and(|m| m.len() > 0)
}

/// One try on one server: asks for the rest of the part (or the whole file)
/// and writes what comes.
async fn single_try(
    job: &Transfer<'_>,
    url: &str,
    progress: &mut impl FnMut(&Progress),
    state: &mut Progress,
    slow: &mut SlowWatch,
) -> Result<u64, Problem> {
    let (part_path, record_path) = resume::part_paths(job.parts, job.file_id);

    // What is there already, if it belongs to this file and can be checked:
    // by the server (If-Range) or by the checksum at the end.
    let mut record = read_record(&record_path)
        .await
        .filter(|r| r.file_id == job.file_id && r.pieces.is_empty());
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
        log::info!("continuing file {} from byte {offset} ({})", job.file_id, host_of(url));
    }

    // At most two requests: the rest of the part, then (if the server's
    // answer cannot continue it) the whole file.
    let (response, mut received, binding_total, append) = loop {
        let mut request = job.client.get(url).header(ACCEPT_ENCODING, "identity");
        if offset > 0 {
            request = request.header(RANGE, resume::range_header(offset));
            if let Some(validator) = record.as_ref().and_then(|r| r.if_range()) {
                request = request.header(IF_RANGE, validator);
            }
        }
        let response = request.send().await.map_err(|e| Problem::Server {
            host: error_host(&e, url),
            why: request_problem(job, &e),
        })?;
        if !(job.allowed)(response.url().as_str()) {
            remove_part(&part_path, &record_path).await;
            return Err(Problem::Stop(failed("the download was redirected to an unexpected host", false)));
        }
        let host = host_of(response.url().as_str());
        state.server = Some(host.clone());
        let status = response.status().as_u16();
        let length = response.content_length();
        if offset == 0 {
            if status != 200 {
                return Err(status_problem(job.by(), &host, status, retry_after(&response)));
            }
            log::info!("fetching file {} from {host}", job.file_id);
            // Only a Content-Length header is binding; the API's size is a hint.
            break (response, 0, length, false);
        }
        let content_range = header(&response, CONTENT_RANGE);
        let known = record.as_ref().map_or(0, |r| r.total);
        match resume::judge(offset, known, status, content_range.as_deref(), length, is_multipart(&response)) {
            Ok(Answer::Append { total }) => break (response, offset, Some(total), true),
            Ok(Answer::Whole) => {
                log::info!("{host} sent file {} whole; starting over", job.file_id);
                break (response, 0, length, false);
            }
            Ok(Answer::Complete) => {
                drop(response);
                log::info!("the part of file {} already is the whole file", job.file_id);
                state.received = offset;
                state.total = known;
                state.speed = 0;
                progress(state);
                return verify(job, &part_path, Some(known)).await.map_err(Problem::Stop);
            }
            Ok(Answer::Restart(reason)) => {
                log::warn!("cannot continue file {} at {host}: {reason}; starting over", job.file_id);
                drop(response);
                remove_part(&part_path, &record_path).await;
                record = None;
                offset = 0;
            }
            Err(_) => return Err(status_problem(job.by(), &host, status, retry_after(&response))),
        }
    };
    let host = host_of(response.url().as_str());
    if binding_total.is_some_and(|n| n > MAX_DOWNLOAD_BYTES) {
        remove_part(&part_path, &record_path).await;
        return Err(Problem::Stop(failed("the file is larger than DCMM's download limit", false)));
    }

    // What the server said about the file, for continuing after a pause.
    let new_record = match (&record, append) {
        (Some(old), true) => PartRecord {
            total: binding_total.unwrap_or(old.total),
            ..old.clone()
        },
        _ => PartRecord {
            file_id: job.file_id,
            total: binding_total.unwrap_or(0),
            etag: header(&response, ETAG),
            last_modified: header(&response, LAST_MODIFIED),
            ..PartRecord::default()
        },
    };
    write_record(&record_path, &new_record).await;

    let disk = |e: std::io::Error| Problem::Stop(failed(format!("could not write the download to disk: {e}"), false));
    let file = if append {
        tokio::fs::OpenOptions::new().append(true).open(&part_path).await
    } else {
        tokio::fs::File::create(&part_path).await
    };
    let mut file = file.map_err(|e| Problem::Stop(failed(format!("could not create {}: {e}", part_path.display()), false)))?;

    let shown_total = binding_total.unwrap_or(job.size_hint);
    state.received = received;
    state.total = shown_total.max(received);
    state.speed = 0;
    state.pieces = 1;
    progress(state);
    let mut meter = Meter::new(received);
    let mut stream = response.bytes_stream();
    let mut since = Instant::now();
    loop {
        match next_chunk(&mut stream, job, since).await {
            Next::Bytes(chunk) => {
                file.write_all(&chunk).await.map_err(disk)?;
                received += chunk.len() as u64;
                since = Instant::now();
                if received > MAX_DOWNLOAD_BYTES || binding_total.is_some_and(|n| received > n) {
                    drop(file);
                    remove_part(&part_path, &record_path).await;
                    return Err(Problem::Stop(failed(format!("{} sent more than the file's size", job.by()), false)));
                }
                state.received = received;
                state.total = shown_total.max(received);
                state.speed = meter.speed(received);
                state.quiet = 0;
                state.slow = slow.update(received);
                progress(state);
            }
            Next::Waiting(silent) => {
                state.speed = meter.speed(received);
                state.quiet = silent.as_secs();
                state.slow = slow.update(received);
                progress(state);
            }
            Next::End => break,
            Next::Broken(e) => {
                file.flush().await.map_err(disk)?;
                return Err(Problem::Server {
                    host,
                    why: format!("ended the connection early ({e})"),
                });
            }
            Next::Quiet => {
                file.flush().await.map_err(disk)?;
                return Err(Problem::Server {
                    host,
                    why: quiet_why(job.stall),
                });
            }
            Next::Stop(stop) => {
                // What arrived stays: the next transfer continues from it.
                file.flush().await.map_err(disk)?;
                return Err(Problem::Stop(stop));
            }
        }
    }
    file.flush().await.map_err(disk)?;
    drop(file);
    if binding_total.is_some_and(|total| received < total) {
        return Err(Problem::Server {
            host,
            why: "ended the connection early".into(),
        });
    }
    verify(job, &part_path, binding_total).await.map_err(Problem::Stop)
}
