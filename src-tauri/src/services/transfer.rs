//! Fetching one file from GameBanana into its part in the parts folder.
//!
//! [`transfer`] returns once the part is the whole file and matches
//! GameBanana's checksum. Everything that arrives is written to disk as it
//! comes, so a pause, a cut connection or closing DCMM loses nothing: the
//! next transfer asks for exactly what is missing, with HTTP `Range`, and
//! `dcmm_core::resume` checks each answer before a byte of it is kept.
//!
//! **Servers.** A file's standard link is GameBanana's `/dl/<id>`, which
//! passes the request on to one of GameBanana's file servers. When that
//! server cannot be reached, answers with an error, sends nothing for
//! [`Transfer::stall`] or ends the connection early, the rest of the file
//! comes from another of GameBanana's file servers (`dcmm_core::fileservers`),
//! continuing from the last byte that arrived. Up to [`MAX_SOURCES`] servers
//! are tried for a file (and for each piece) before the download fails with
//! its bytes kept. A file that GameBanana itself refuses (an error from
//! gamebanana.com, not from a file server) is not looked for elsewhere: it is
//! no longer offered.
//!
//! **Pieces.** With "faster downloads", a large file is fetched in up to
//! [`resume::MAX_PIECES`] pieces at once. The first request asks for the
//! first piece only. If the server sends it as a piece, the other pieces are
//! asked for from the same server right away, each over a connection of its
//! own and into a file of its own, and the pieces are joined into the part
//! once all of them are complete. A server that sends the whole file instead
//! gets an ordinary download; so does a piece that comes back as the whole
//! file later (the file changed meanwhile).
//!
//! **Notices.** The progress says how long the server has sent nothing
//! ([`Progress::quiet`]) and whether the download is slow
//! ([`Progress::slow`]: under 150 KB/s over ten seconds, until it is over
//! 300 KB/s again). When GameBanana says it is limiting downloads (HTTP 429,
//! or 503 with a `Retry-After` from gamebanana.com), the download stops and
//! says when to try again; other servers are not tried around the limit.

use dcmm_core::fileservers::host_of;
use dcmm_core::resume::{self, Answer, FirstAnswer, PartRecord, Piece, PieceAnswer};
use dcmm_core::util;
use futures_util::future::{join_all, BoxFuture};
use futures_util::{Stream, StreamExt};
use reqwest::header::{HeaderName, ACCEPT_ENCODING, CONTENT_RANGE, CONTENT_TYPE, ETAG, IF_RANGE, LAST_MODIFIED, RANGE, RETRY_AFTER};
use std::collections::VecDeque;
use std::io::Write as _;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

/// Archives larger than this are refused (GameBanana's own limit is lower).
pub(crate) const MAX_DOWNLOAD_BYTES: u64 = 8 * 1024 * 1024 * 1024;
/// Servers tried for one file (or one piece) in one go: the one the
/// download started with and up to three others.
pub(crate) const MAX_SOURCES: usize = 4;
/// How often a connection that is waiting for data looks at the pause and
/// cancel buttons.
const LOOK: Duration = Duration::from_millis(200);
/// How often a download in pieces reports its progress.
const REPORT: Duration = Duration::from_millis(250);
const RETRY_HINT: &str = "Retry continues where it stopped.";
/// A download is slow below this many bytes per second over [`SLOW_WINDOW`]...
const SLOW_BELOW: f64 = 150.0 * 1024.0;
/// ...and not slow any more above this many.
const SLOW_ABOVE: f64 = 300.0 * 1024.0;
const SLOW_WINDOW: Duration = Duration::from_secs(10);

pub(crate) enum Stop {
    Cancelled,
    Paused,
    /// `keep_part`: what arrived is kept, so a retry continues from there.
    Failed { message: String, keep_part: bool },
}

pub(crate) fn failed(message: impl Into<String>, keep_part: bool) -> Stop {
    Stop::Failed {
        message: message.into(),
        keep_part,
    }
}

/// Other places a file can be fetched from. Asked only once the first place
/// failed, so an ordinary download never waits for the lookup.
pub(crate) trait Mirrors: Sync {
    /// Addresses of the file on other servers, leaving out the hosts in
    /// `skip` (those already failed).
    fn find<'a>(&'a self, skip: &'a [String]) -> BoxFuture<'a, Vec<String>>;
}

/// What one transfer needs. Nothing here refers to the app, so the tests run
/// it against servers on this machine.
pub(crate) struct Transfer<'a> {
    pub client: &'a reqwest::Client,
    /// The file's standard link.
    pub url: &'a str,
    /// GameBanana's other file servers, for when the first one fails.
    pub mirrors: &'a dyn Mirrors,
    pub file_id: u64,
    /// The size GameBanana's API gave: shown while the server has not said,
    /// and used to split the file into pieces.
    pub size_hint: u64,
    /// GameBanana's MD5 checksum, compared at the end.
    pub md5: Option<&'a str>,
    /// Folder of the part files.
    pub parts: &'a Path,
    pub cancel: &'a AtomicBool,
    pub pause: &'a AtomicBool,
    /// Whether the address an answer finally came from may be used.
    pub allowed: fn(&str) -> bool,
    /// Pieces a large file may be fetched in at once (1: one connection).
    pub pieces: usize,
    /// No piece is made smaller than this; a file smaller than two of them
    /// always comes in one piece.
    pub min_piece: u64,
    /// A server that sends nothing for this long is given up on.
    pub stall: Duration,
}

/// What the Downloads page shows about a running transfer.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Progress {
    pub received: u64,
    /// The file's size (the API's until a server has said).
    pub total: u64,
    /// Bytes per second over the last second or so.
    pub speed: u64,
    /// The server sending right now (its host).
    pub server: Option<String>,
    /// Connections in use: 1 for an ordinary download.
    pub pieces: usize,
    /// The last move to another server, in words.
    pub switched: Option<String>,
    /// Seconds the server has sent nothing (0 while data flows).
    pub quiet: u64,
    /// The download has been slow for a while (see [`SlowWatch`]).
    pub slow: bool,
}

/// Decides whether a download is slow: under [`SLOW_BELOW`] over the last
/// [`SLOW_WINDOW`], and slow until it is over [`SLOW_ABOVE`] again, so the
/// notice does not flicker.
pub(crate) struct SlowWatch {
    started: Instant,
    /// (time since the start, bytes received) of the last moments.
    samples: VecDeque<(Duration, u64)>,
    slow: bool,
}

impl SlowWatch {
    pub(crate) fn new() -> Self {
        SlowWatch {
            started: Instant::now(),
            samples: VecDeque::new(),
            slow: false,
        }
    }

    fn update(&mut self, received: u64) -> bool {
        let at = self.started.elapsed();
        self.update_at(at, received)
    }

    /// `at`: time since the download started.
    fn update_at(&mut self, at: Duration, received: u64) -> bool {
        // Bytes counted again from 0 (a download that starts over) start over.
        if self.samples.back().is_some_and(|&(_, before)| received < before) {
            self.samples.clear();
        }
        self.samples.push_back((at, received));
        // Keep the newest sample that is at least a window old, and the rest.
        while self.samples.len() >= 2 && at.saturating_sub(self.samples[1].0) >= SLOW_WINDOW {
            self.samples.pop_front();
        }
        let (since, from) = self.samples[0];
        let span = at.saturating_sub(since);
        if span < SLOW_WINDOW {
            return self.slow;
        }
        let rate = received.saturating_sub(from) as f64 / span.as_secs_f64();
        if self.slow {
            self.slow = rate <= SLOW_ABOVE;
        } else {
            self.slow = rate < SLOW_BELOW;
        }
        self.slow
    }
}

/// Fetches the file into its part (continuing what is there) and returns
/// its size once it is complete and checked. `progress` is called whenever
/// something arrived (a few times a second for a download in pieces).
pub(crate) async fn transfer(job: &Transfer<'_>, mut progress: impl FnMut(&Progress)) -> Result<u64, Stop> {
    if let Some(stop) = stop_requested(job) {
        return Err(stop);
    }
    tokio::fs::create_dir_all(job.parts)
        .await
        .map_err(|e| failed(format!("could not create the downloads folder: {e}"), false))?;
    let (part_path, record_path) = resume::part_paths(job.parts, job.file_id);
    let record = read_record(&record_path).await.filter(|r| r.file_id == job.file_id);
    let part_bytes = tokio::fs::metadata(&part_path).await.map(|m| m.len()).unwrap_or(0);
    // A download goes on the way it began: in pieces, or as one stream.
    let in_pieces = match &record {
        Some(r) if !r.pieces.is_empty() => true,
        Some(_) if part_bytes > 0 => false,
        _ => job.pieces > 1 && job.size_hint >= 2 * job.min_piece.max(1),
    };
    let mut state = Progress {
        total: job.size_hint,
        pieces: 1,
        ..Progress::default()
    };
    let mut slow = SlowWatch::new();
    if in_pieces {
        match pieces(job, record, &mut progress, &mut state, &mut slow).await {
            Pieces::Finished(result) => return result,
            Pieces::Ordinary(why) => {
                log::info!("file {}: {why}; fetching it in one piece", job.file_id);
                remove_part(&part_path, &record_path).await;
                remove_pieces(job.parts, job.file_id).await;
                state.pieces = 1;
            }
        }
    }
    single(job, &mut progress, &mut state, &mut slow).await
}

// ---------------------------------------------------------------------------
// Servers

/// The servers to try, in order: the addresses a download starts with, then
/// (looked up once they are needed) GameBanana's other file servers. Hosts
/// that failed are not tried again.
struct Sources<'a> {
    mirrors: &'a dyn Mirrors,
    queue: VecDeque<String>,
    looked_up: bool,
    failed: Vec<String>,
    tried: usize,
}

impl<'a> Sources<'a> {
    fn new(mirrors: &'a dyn Mirrors, start: Vec<String>) -> Self {
        let mut queue = VecDeque::new();
        for url in start {
            if !queue.contains(&url) {
                queue.push_back(url);
            }
        }
        Sources {
            mirrors,
            queue,
            looked_up: false,
            failed: Vec::new(),
            tried: 0,
        }
    }

    /// The first address to try.
    fn first(&mut self, fallback: &str) -> String {
        self.tried = 1;
        self.queue.pop_front().unwrap_or_else(|| fallback.to_string())
    }

    /// The next address to try now that `host` failed, or `None` once
    /// [`MAX_SOURCES`] servers were tried or no other one is known.
    async fn next_after(&mut self, host: &str) -> Option<String> {
        self.failed.push(host.to_string());
        if self.tried >= MAX_SOURCES {
            return None;
        }
        loop {
            if let Some(url) = self.queue.pop_front() {
                let next = host_of(&url);
                if self.failed.iter().any(|h| h.eq_ignore_ascii_case(&next)) {
                    continue;
                }
                self.tried += 1;
                return Some(url);
            }
            if self.looked_up {
                return None;
            }
            self.looked_up = true;
            let skip = self.failed.clone();
            self.queue.extend(self.mirrors.find(&skip).await);
        }
    }
}

impl Sources<'_> {
    /// How many servers were tried so far.
    fn tried(&self) -> usize {
        self.tried
    }
}

/// Why trying one server ended, when it did not end the transfer.
enum Problem {
    /// The server failed; another may do better. `why` reads after the host:
    /// "filecache39.gamebanana.com sent nothing for 20 seconds".
    Server { host: String, why: String },
    /// The transfer stops: pause, cancel, a refused file, a disk error...
    Stop(Stop),
}

/// The host an error came from: after redirects, the server that failed.
fn error_host(error: &reqwest::Error, url: &str) -> String {
    error.url().map_or_else(|| host_of(url), |u| host_of(u.as_str()))
}

fn request_problem(error: &reqwest::Error) -> String {
    if error.is_timeout() {
        "took too long to answer".into()
    } else if error.is_connect() {
        "could not be reached".into()
    } else if error.is_redirect() {
        "sent the download somewhere DCMM does not go".into()
    } else {
        format!("failed ({error})")
    }
}

/// GameBanana itself, as opposed to one of its file servers.
fn is_gamebanana_itself(host: &str) -> bool {
    host == "gamebanana.com" || host == "www.gamebanana.com"
}

/// An HTTP error from `host`. GameBanana limiting downloads (429, or 503
/// with `Retry-After` from gamebanana.com) stops the download until later:
/// trying other servers would only go around the limit. GameBanana itself
/// refusing the file ends the download: the file is no longer offered (or
/// not to DCMM), so it is not looked for on other servers. Anything else is
/// the server's problem.
fn status_problem(host: &str, status: u16, retry_after: Option<u64>) -> Problem {
    if status == 429 || (status == 503 && retry_after.is_some() && is_gamebanana_itself(host)) {
        log::warn!("{host} is limiting downloads (HTTP {status}, Retry-After {retry_after:?})");
        return Problem::Stop(failed(limited_message(retry_after), true));
    }
    if is_gamebanana_itself(host) && (400..500).contains(&status) && !resume::keep_part_after(status) {
        return Problem::Stop(failed(format!("GameBanana answered with HTTP {status} for this file"), false));
    }
    Problem::Server {
        host: host.to_string(),
        why: format!("answered with HTTP {status}"),
    }
}

/// The failure when GameBanana limits downloads.
fn limited_message(retry_after: Option<u64>) -> String {
    let when = match retry_after {
        // Less than a minute: "a minute" reads better than "0 minutes".
        Some(seconds) if seconds <= 60 => "Try again in about a minute".to_string(),
        Some(seconds) if seconds <= 6 * 60 * 60 => format!("Try again in about {} minutes", seconds.div_ceil(60)),
        _ => "Wait a few minutes, then press Retry".to_string(),
    };
    format!("GameBanana is limiting downloads right now; that is on GameBanana's side. {when}; Retry continues where it stopped.")
}

/// `Retry-After` in seconds (a date there is not used).
fn retry_after(response: &reqwest::Response) -> Option<u64> {
    header(response, RETRY_AFTER).and_then(|v| v.trim().parse().ok())
}

fn quiet_why(stall: Duration) -> String {
    if stall >= Duration::from_secs(1) {
        format!("sent nothing for {} seconds", stall.as_secs())
    } else {
        format!("sent nothing for {} ms", stall.as_millis())
    }
}

/// The note for the Downloads page (and the log line) when a download moves
/// on from `host` to `next`.
fn switch_note(file_id: u64, piece: Option<usize>, host: &str, why: &str, next: &str) -> String {
    let next_host = host_of(next);
    let what = piece.map_or("the rest".to_string(), |i| format!("the rest of part {}", i + 1));
    log::warn!("file {file_id}: {host} {why}; {what} comes from {next_host}");
    format!("{host} {why}, so {what} comes from {next_host}.")
}

/// The failure once no server is left to try; `tried` servers were.
fn out_of_servers(host: &str, why: &str, tried: usize, keep: bool) -> Stop {
    log::warn!("{host} {why}; {tried} server(s) tried, none left");
    let mut message = if tried > 1 {
        format!(
            "{tried} GameBanana servers were tried and none could send the file (the last, {host}, {why}). They may be busy: wait a few minutes, then press Retry."
        )
    } else {
        format!("{host} {why}, and no other GameBanana server could be found. Wait a few minutes, then press Retry.")
    };
    if keep {
        message.push(' ');
        message.push_str(RETRY_HINT);
    }
    failed(message, keep)
}

fn stop_requested(job: &Transfer<'_>) -> Option<Stop> {
    if job.cancel.load(Ordering::SeqCst) {
        Some(Stop::Cancelled)
    } else if job.pause.load(Ordering::SeqCst) {
        Some(Stop::Paused)
    } else {
        None
    }
}

fn header(response: &reqwest::Response, name: HeaderName) -> Option<String> {
    response
        .headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
}

fn is_multipart(response: &reqwest::Response) -> bool {
    header(response, CONTENT_TYPE).is_some_and(|t| t.trim_start().to_ascii_lowercase().starts_with("multipart/"))
}

/// What the next wait for data brought.
enum Next<B> {
    Bytes(B),
    /// The answer is complete.
    End,
    /// The connection broke.
    Broken(String),
    /// Nothing arrived yet; the server has been silent this long.
    Waiting(Duration),
    /// Nothing arrived for [`Transfer::stall`].
    Quiet,
    Stop(Stop),
}

/// Waits for the next chunk of an answer (silent since `since`), looking at
/// the pause and cancel buttons meanwhile: a short wait that brings nothing
/// says how long the server has been silent, and [`Transfer::stall`] of
/// silence gives the server up.
async fn next_chunk<S, B>(stream: &mut S, job: &Transfer<'_>, since: Instant) -> Next<B>
where
    S: Stream<Item = reqwest::Result<B>> + Unpin,
{
    if let Some(stop) = stop_requested(job) {
        return Next::Stop(stop);
    }
    // Dropping `next()` when the timer wins loses nothing.
    match tokio::time::timeout(LOOK.min(job.stall), stream.next()).await {
        Ok(Some(Ok(bytes))) => Next::Bytes(bytes),
        Ok(Some(Err(e))) => Next::Broken(e.to_string()),
        Ok(None) => Next::End,
        Err(_) if since.elapsed() >= job.stall => Next::Quiet,
        Err(_) => Next::Waiting(since.elapsed()),
    }
}

/// Bytes per second, measured over about a second.
struct Meter {
    since: Instant,
    at: u64,
    speed: u64,
}

impl Meter {
    fn new(at: u64) -> Self {
        Meter {
            since: Instant::now(),
            at,
            speed: 0,
        }
    }

    fn speed(&mut self, now: u64) -> u64 {
        let elapsed = self.since.elapsed();
        if elapsed >= Duration::from_secs(1) {
            self.speed = (now.saturating_sub(self.at) as f64 / elapsed.as_secs_f64()) as u64;
            self.since = Instant::now();
            self.at = now;
        }
        self.speed
    }
}

// ---------------------------------------------------------------------------
// One stream

/// Fetches the file as one stream, moving to another server when one fails.
async fn single(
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
                    return Err(out_of_servers(&host, &why, sources.tried(), keep));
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
            why: request_problem(&e),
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
                return Err(status_problem(&host, status, retry_after(&response)));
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
            Err(_) => return Err(status_problem(&host, status, retry_after(&response))),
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
                    return Err(Problem::Stop(failed("GameBanana sent more than the file's size", false)));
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

// ---------------------------------------------------------------------------
// Pieces

/// How a download in pieces ended.
enum Pieces {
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

async fn pieces(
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
        return Pieces::Finished(Err(out_of_servers(&host, &why, tried, true)));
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
            Err(e) => (error_host(&e, &url), request_problem(&e)),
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
                    _ => match status_problem(&host, status, retry_after(&response)) {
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
            None => return Err(out_of_servers(&host, &why, sources.tried(), false)),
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
        let _ = tokio::fs::remove_file(&path).await;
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
                why: request_problem(&e),
            })?;
            if !(job.allowed)(response.url().as_str()) {
                return Err(PieceProblem::Stop(failed("the download was redirected to an unexpected host", false)));
            }
            let host = host_of(response.url().as_str());
            let status = response.status().as_u16();
            if status != 200 && status != 206 {
                return Err(match status_problem(&host, status, retry_after(&response)) {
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
                    let _ = tokio::fs::remove_file(&path).await;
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

// ---------------------------------------------------------------------------
// Checking and bookkeeping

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

/// Removes the piece files of a file.
async fn remove_pieces(dir: &Path, file_id: u64) {
    for index in 0..resume::MAX_PIECES {
        let path = resume::piece_path(dir, file_id, index);
        if let Err(e) = tokio::fs::remove_file(&path).await {
            if e.kind() != std::io::ErrorKind::NotFound {
                log::warn!("could not remove {}: {e}", path.display());
            }
        }
    }
}

#[cfg(test)]
#[path = "transfer_tests.rs"]
mod tests;
