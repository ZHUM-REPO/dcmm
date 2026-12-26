//! A file in several pieces at once ("faster downloads").

use super::*;

/// How a download in pieces ended.
pub(super) enum Pieces {
    Finished(Result<u64, Stop>),
    /// Pieces cannot be used for this file; `why` is for the log.
    Ordinary(String),
}

/// A record's pieces cover the file exactly, in order.
fn is_plan(pieces: &[Piece], total: u64) -> bool {
    !pieces.is_empty()
        && pieces.len() <= resume::MAX_PIECES
        && pieces[0].start == 0
        && pieces.windows(2).all(|w| w[0].end + 1 == w[1].start)
        && pieces.iter().all(|p| p.start <= p.end)
        && pieces.last().is_some_and(|p| p.end + 1 == total)
}

pub(super) async fn pieces(
    job: &Transfer<'_>,
    record: Option<PartRecord>,
    progress: &mut impl FnMut(&Progress),
    state: &mut Progress,
    slow: &mut SlowWatch,
) -> Pieces {
    let (part_path, record_path) = resume::part_paths(job.parts, job.file_id);
    // Pieces that were started continue if they can still be checked.
    let record = record.filter(|r| {
        let usable = is_plan(&r.pieces, r.total) && r.total <= MAX_DOWNLOAD_BYTES;
        let checkable = r.if_range().is_some() || job.md5.is_some();
        if !r.pieces.is_empty() && !(usable && checkable) {
            log::info!("the pieces of file {} cannot be continued; starting over", job.file_id);
        }
        !r.pieces.is_empty() && usable && checkable
    });
    let (record, first) = match record {
        Some(record) => {
            log::info!("continuing file {} in {} pieces", job.file_id, record.pieces.len());
            (record, None)
        }
        None => {
            remove_part(&part_path, &record_path).await;
            remove_pieces(job.parts, job.file_id).await;
            match first_piece(job, state).await {
                Err(stop) => return Pieces::Finished(Err(stop)),
                Ok(First::Ordinary(why)) => return Pieces::Ordinary(why),
                Ok(First::Pieces { record, response }) => {
                    write_record(&record_path, &record).await;
                    (record, Some(response))
                }
            }
        }
    };

    // What the piece files hold already counts as received.
    let received = AtomicU64::new(0);
    for (index, piece) in record.pieces.iter().enumerate() {
        let have = tokio::fs::metadata(resume::piece_path(job.parts, job.file_id, index))
            .await
            .map(|m| m.len())
            .unwrap_or(0);
        received.fetch_add(have.min(piece.size()), Ordering::SeqCst);
    }
    let news = Mutex::new(News {
        server: state.server.clone(),
        switched: state.switched.clone(),
        last_data: Instant::now(),
    });
    state.pieces = record.pieces.len();
    state.total = record.total;

    let mut first = first;
    let tasks = record.pieces.iter().enumerate().map(|(index, piece)| {
        let open = if index == 0 { first.take() } else { None };
        fetch_piece(job, &record, index, *piece, open, &received, &news)
    });
    let all = join_all(tasks);
    tokio::pin!(all);
    let mut ticker = tokio::time::interval(REPORT);
    let mut meter = Meter::new(received.load(Ordering::SeqCst));
    let ends = loop {
        tokio::select! {
            ends = &mut all => break ends,
            _ = ticker.tick() => {
                let now = received.load(Ordering::SeqCst);
                state.received = now;
                state.speed = meter.speed(now);
                state.slow = slow.update(now);
                {
                    let news = news.lock().unwrap_or_else(|p| p.into_inner());
                    state.server = news.server.clone();
                    state.switched = news.switched.clone();
                    state.quiet = news.last_data.elapsed().as_secs();
                }
                progress(state);
            }
        }
    };
    {
        let news = news.lock().unwrap_or_else(|p| p.into_inner());
        state.server = news.server.clone();
        state.switched = news.switched.clone();
    }

    // The most serious ending decides.
    let mut paused = false;
    let mut restart = None;
    let mut gave_up = None;
    for end in ends {
        match end {
            PieceEnd::Done => {}
            PieceEnd::Stop(Stop::Cancelled) => return Pieces::Finished(Err(Stop::Cancelled)),
            PieceEnd::Stop(Stop::Paused) => paused = true,
            PieceEnd::Stop(stop @ Stop::Failed { .. }) => return Pieces::Finished(Err(stop)),
            PieceEnd::Restart(why) => restart = Some(why),
            PieceEnd::GaveUp { host, why, tried } => gave_up = Some((host, why, tried)),
        }
    }
    if let Some(why) = restart {
        return Pieces::Ordinary(why);
    }
    if paused {
        return Pieces::Finished(Err(Stop::Paused));
    }
    if let Some((host, why, tried)) = gave_up {
        return Pieces::Finished(Err(out_of_servers(job, &host, &why, tried, true)));
    }

    let now = received.load(Ordering::SeqCst);
    state.received = now;
    state.speed = 0;
    state.quiet = 0;
    progress(state);
    if let Err(stop) = join_pieces(job, &record).await {
        return Pieces::Finished(Err(stop));
    }
    Pieces::Finished(verify(job, &part_path, Some(record.total)).await)
}

/// What the pieces tell the Downloads page.
struct News {
    server: Option<String>,
    switched: Option<String>,
    /// When the last bytes arrived on any connection.
    last_data: Instant,
}

enum First {
    /// The server sends pieces: the record of the plan, and the answer that
    /// holds the first piece.
    Pieces { record: PartRecord, response: reqwest::Response },
    Ordinary(String),
}

/// Asks for the first piece, which tells whether the server sends pieces and
/// how large the file is.
async fn first_piece(job: &Transfer<'_>, state: &mut Progress) -> Result<First, Stop> {
    let plan = resume::split(job.size_hint, job.pieces, job.min_piece);
    let Some(first) = plan.first().copied().filter(|_| plan.len() > 1) else {
        return Ok(First::Ordinary("the file is too small for pieces".into()));
    };
    let mut sources = Sources::new(job.mirrors, vec![job.url.to_string()]);
    let mut url = sources.first(job.url);
    loop {
        if let Some(stop) = stop_requested(job) {
            return Err(stop);
        }
        let request = job
            .client
            .get(&url)
            .header(ACCEPT_ENCODING, "identity")
            .header(RANGE, first.range_header(0));
        let (host, why) = match request.send().await {
            Err(e) => (error_host(&e, &url), request_problem(job, &e)),
            Ok(response) => {
                if !(job.allowed)(response.url().as_str()) {
                    return Err(failed("the download was redirected to an unexpected host", false));
                }
                let host = host_of(response.url().as_str());
                state.server = Some(host.clone());
                let status = response.status().as_u16();
                match status {
                    200 | 206 => {
                        let content_range = header(&response, CONTENT_RANGE);
                        let answer = resume::judge_first(
                            first.end,
                            status,
                            content_range.as_deref(),
                            response.content_length(),
                            is_multipart(&response),
                        );
                        return match answer {
                            Ok(FirstAnswer::Whole) => Ok(First::Ordinary(format!("{host} does not send files in pieces"))),
                            Err(why) => Ok(First::Ordinary(format!("{host}'s answer to the first piece cannot be used ({why})"))),
                            Ok(FirstAnswer::Pieces { total, .. }) if total > MAX_DOWNLOAD_BYTES => {
                                Err(failed("the file is larger than DCMM's download limit", false))
                            }
                            Ok(FirstAnswer::Pieces { total, end }) => {
                                let pieces = resume::split_after(Piece { start: 0, end }, total, job.pieces, job.min_piece);
                                log::info!(
                                    "file {}: {host} sends pieces; fetching {total} bytes in {} pieces",
                                    job.file_id,
                                    pieces.len()
                                );
                                let record = PartRecord {
                                    file_id: job.file_id,
                                    total,
                                    etag: header(&response, ETAG),
                                    last_modified: header(&response, LAST_MODIFIED),
                                    pieces,
                                    source: Some(response.url().to_string()),
                                };
                                Ok(First::Pieces { record, response })
                            }
                        };
                    }
                    // Some servers refuse a range they could send whole.
                    416 => return Ok(First::Ordinary(format!("{host} refused the first piece (HTTP 416)"))),
                    _ => match status_problem(job.by(), &host, status, retry_after(&response)) {
                        Problem::Stop(stop) => return Err(stop),
                        Problem::Server { host, why } => (host, why),
                    },
                }
            }
        };
        match sources.next_after(&host).await {
            Some(next) => {
                state.switched = Some(switch_note(job.file_id, None, &host, &why, &next));
                url = next;
            }
            None => return Err(out_of_servers(job, &host, &why, sources.tried(), false)),
        }
    }
}

/// How one piece ended.
enum PieceEnd {
    Done,
    Stop(Stop),
    /// The pieces cannot be used (the file changed, or the server stopped
    /// sending pieces): fetch the file in one piece.
    Restart(String),
    /// No server could send the rest of this piece; `tried` servers were.
    GaveUp { host: String, why: String, tried: usize },
}

enum PieceProblem {
    Server { host: String, why: String },
    Restart(String),
    Stop(Stop),
}

/// Fetches the rest of one piece into its file, moving to another server
/// when one fails. `open` is the answer that already holds the first piece.
async fn fetch_piece(
    job: &Transfer<'_>,
    record: &PartRecord,
    index: usize,
    piece: Piece,
    mut open: Option<reqwest::Response>,
    received: &AtomicU64,
    news: &Mutex<News>,
) -> PieceEnd {
    let path = resume::piece_path(job.parts, job.file_id, index);
    let mut have = tokio::fs::metadata(&path).await.map(|m| m.len()).unwrap_or(0);
    if have > piece.size() {
        // Longer than the piece: not to be trusted. It counted as complete.
        log::warn!("piece {} of file {} is too long; fetching it again", index + 1, job.file_id);
        received.fetch_sub(piece.size(), Ordering::SeqCst);
        crate::services::discard_file(&path).await;
        have = 0;
    }
    if have == piece.size() && open.is_none() {
        return PieceEnd::Done;
    }
    // The server the pieces came from first, then the standard link.
    let start = record
        .source
        .iter()
        .filter(|url| (job.allowed)(url))
        .cloned()
        .chain([job.url.to_string()])
        .collect();
    let mut sources = Sources::new(job.mirrors, start);
    let mut url = sources.first(job.url);
    loop {
        if let Some(stop) = stop_requested(job) {
            return PieceEnd::Stop(stop);
        }
        match piece_try(job, record, index, piece, &url, &mut have, open.take(), received, news).await {
            Ok(()) => return PieceEnd::Done,
            Err(PieceProblem::Stop(stop)) => return PieceEnd::Stop(stop),
            Err(PieceProblem::Restart(why)) => return PieceEnd::Restart(why),
            Err(PieceProblem::Server { host, why }) => match sources.next_after(&host).await {
                Some(next) => {
                    let note = switch_note(job.file_id, Some(index), &host, &why, &next);
                    news.lock().unwrap_or_else(|p| p.into_inner()).switched = Some(note);
                    url = next;
                }
                None => {
                    let tried = sources.tried();
                    return PieceEnd::GaveUp { host, why, tried };
                }
            },
        }
    }
}

/// One try at the rest of a piece on one server.
#[allow(clippy::too_many_arguments)]
async fn piece_try(
    job: &Transfer<'_>,
    record: &PartRecord,
    index: usize,
    piece: Piece,
    url: &str,
    have: &mut u64,
    open: Option<reqwest::Response>,
    received: &AtomicU64,
    news: &Mutex<News>,
) -> Result<(), PieceProblem> {
    let response = match open {
        Some(response) => response,
        None => {
            let mut request = job
                .client
                .get(url)
                .header(ACCEPT_ENCODING, "identity")
                .header(RANGE, piece.range_header(*have));
            if let Some(validator) = record.if_range() {
                request = request.header(IF_RANGE, validator);
            }
            let response = request.send().await.map_err(|e| PieceProblem::Server {
                host: error_host(&e, url),
                why: request_problem(job, &e),
            })?;
            if !(job.allowed)(response.url().as_str()) {
                return Err(PieceProblem::Stop(failed("the download was redirected to an unexpected host", false)));
            }
            let host = host_of(response.url().as_str());
            let status = response.status().as_u16();
            if status != 200 && status != 206 {
                return Err(match status_problem(job.by(), &host, status, retry_after(&response)) {
                    Problem::Stop(stop) => PieceProblem::Stop(stop),
                    Problem::Server { host, why } => PieceProblem::Server { host, why },
                });
            }
            let content_range = header(&response, CONTENT_RANGE);
            let answer = resume::judge_piece(
                piece.start + *have,
                piece.end,
                record.total,
                status,
                content_range.as_deref(),
                response.content_length(),
                is_multipart(&response),
            );
            match answer {
                PieceAnswer::Bytes => {}
                PieceAnswer::Whole => {
                    return Err(PieceProblem::Restart(format!(
                        "{host} sent the whole file when asked for piece {}",
                        index + 1
                    )))
                }
                PieceAnswer::Odd(why) => return Err(PieceProblem::Server { host, why }),
            }
            response
        }
    };
    let host = host_of(response.url().as_str());
    news.lock().unwrap_or_else(|p| p.into_inner()).server = Some(host.clone());
    let path = resume::piece_path(job.parts, job.file_id, index);
    let disk = |e: std::io::Error| PieceProblem::Stop(failed(format!("could not write the download to disk: {e}"), false));
    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .await
        .map_err(|e| PieceProblem::Stop(failed(format!("could not create {}: {e}", path.display()), false)))?;
    let mut stream = response.bytes_stream();
    let mut since = Instant::now();
    loop {
        match next_chunk(&mut stream, job, since).await {
            Next::Waiting(_) => {}
            Next::Bytes(chunk) => {
                since = Instant::now();
                news.lock().unwrap_or_else(|p| p.into_inner()).last_data = since;
                let n = chunk.len() as u64;
                if *have + n > piece.size() {
                    drop(file);
                    crate::services::discard_file(&path).await;
                    received.fetch_sub(*have, Ordering::SeqCst);
                    *have = 0;
                    return Err(PieceProblem::Server {
                        host,
                        why: "sent more than the piece asked for".into(),
                    });
                }
                file.write_all(&chunk).await.map_err(disk)?;
                *have += n;
                received.fetch_add(n, Ordering::SeqCst);
            }
            Next::End => {
                file.flush().await.map_err(disk)?;
                return if *have == piece.size() {
                    Ok(())
                } else {
                    Err(PieceProblem::Server {
                        host,
                        why: "ended the connection early".into(),
                    })
                };
            }
            Next::Broken(e) => {
                file.flush().await.map_err(disk)?;
                return Err(PieceProblem::Server {
                    host,
                    why: format!("ended the connection early ({e})"),
                });
            }
            Next::Quiet => {
                file.flush().await.map_err(disk)?;
                return Err(PieceProblem::Server {
                    host,
                    why: quiet_why(job.stall),
                });
            }
            Next::Stop(stop) => {
                file.flush().await.map_err(disk)?;
                return Err(PieceProblem::Stop(stop));
            }
        }
    }
}

/// Joins the complete pieces into the file's part and forgets them.
async fn join_pieces(job: &Transfer<'_>, record: &PartRecord) -> Result<(), Stop> {
    let parts = job.parts.to_path_buf();
    let (file_id, count) = (job.file_id, record.pieces.len());
    let joined = tokio::task::spawn_blocking(move || -> std::io::Result<u64> {
        let (part, _) = resume::part_paths(&parts, file_id);
        let mut out = std::io::BufWriter::new(std::fs::File::create(&part)?);
        let mut size = 0;
        for index in 0..count {
            let mut piece = std::fs::File::open(resume::piece_path(&parts, file_id, index))?;
            size += std::io::copy(&mut piece, &mut out)?;
        }
        out.flush()?;
        Ok(size)
    })
    .await;
    match joined {
        Ok(Ok(size)) => log::info!("joined {count} pieces of file {file_id} ({size} bytes)"),
        // The pieces stay, so a retry joins them again.
        Ok(Err(e)) => return Err(failed(format!("could not join the pieces of the download: {e}. {RETRY_HINT}"), true)),
        Err(e) => return Err(failed(format!("could not join the pieces of the download: {e}"), true)),
    }
    let (_, record_path) = resume::part_paths(job.parts, job.file_id);
    write_record(
        &record_path,
        &PartRecord {
            pieces: Vec::new(),
            source: None,
            ..record.clone()
        },
    )
    .await;
    remove_pieces(job.parts, job.file_id).await;
    Ok(())
}
