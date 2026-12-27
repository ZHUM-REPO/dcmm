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

mod files;
mod pieces;
mod servers;
mod single;
mod stream;
#[cfg(test)]
mod tests;

use files::*;
use pieces::*;
use servers::*;
use single::*;
use stream::*;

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

/// What stops a download that cannot be written to `path`. The part goes: on a
/// full disk it is in the way.
pub(crate) fn unwritable(path: &Path, e: std::io::Error) -> Stop {
    failed(dcmm_core::Error::io("write", path, e).to_string(), false)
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
    /// The checksums GameBanana or the site published, compared at the end.
    pub md5: Option<&'a str>,
    pub sha256: Option<&'a str>,
    /// The size a site says the file has; another one is not that file.
    pub exact: Option<u64>,
    /// The site that offers the file; `None`: GameBanana.
    pub site: Option<&'a str>,
    /// Folder of the part files.
    pub parts: &'a Path,
    pub cancel: &'a AtomicBool,
    pub pause: &'a AtomicBool,
    /// Whether the address an answer finally came from may be used.
    pub allowed: &'a (dyn Fn(&str) -> bool + Sync),
    /// Pieces a large file may be fetched in at once (1: one connection).
    pub pieces: usize,
    /// No piece is made smaller than this; a file smaller than two of them
    /// always comes in one piece.
    pub min_piece: u64,
    /// A server that sends nothing for this long is given up on.
    pub stall: Duration,
}

impl Transfer<'_> {
    /// Who offers the file, for the messages.
    fn by(&self) -> &str {
        self.site.unwrap_or("GameBanana")
    }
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
