//! The file servers a file can come from, and what to do when one of them
//! gives nothing.

use super::*;

/// The servers to try, in order: the addresses a download starts with, then
/// (looked up once they are needed) GameBanana's other file servers. Hosts
/// that failed are not tried again.
pub(super) struct Sources<'a> {
    pub(super) mirrors: &'a dyn Mirrors,
    pub(super) queue: VecDeque<String>,
    pub(super) looked_up: bool,
    pub(super) failed: Vec<String>,
    pub(super) tried: usize,
}

impl<'a> Sources<'a> {
    pub(super) fn new(mirrors: &'a dyn Mirrors, start: Vec<String>) -> Self {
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
    pub(super) fn first(&mut self, fallback: &str) -> String {
        self.tried = 1;
        self.queue.pop_front().unwrap_or_else(|| fallback.to_string())
    }

    /// The next address to try now that `host` failed, or `None` once
    /// [`MAX_SOURCES`] servers were tried or no other one is known.
    pub(super) async fn next_after(&mut self, host: &str) -> Option<String> {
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
    pub(super) fn tried(&self) -> usize {
        self.tried
    }
}

/// Why trying one server ended, when it did not end the transfer.
pub(super) enum Problem {
    /// The server failed; another may do better. `why` reads after the host:
    /// "filecache39.gamebanana.com sent nothing for 20 seconds".
    Server { host: String, why: String },
    /// The transfer stops: pause, cancel, a refused file, a disk error...
    Stop(Stop),
}

/// The host an error came from: after redirects, the server that failed.
pub(super) fn error_host(error: &reqwest::Error, url: &str) -> String {
    error.url().map_or_else(|| host_of(url), |u| host_of(u.as_str()))
}

pub(super) fn request_problem(job: &Transfer<'_>, error: &reqwest::Error) -> String {
    if error.is_timeout() {
        "took too long to answer".into()
    } else if crate::services::net::is_tls(error) {
        "could not be reached, as the secure connection failed (is this PC's date right?)".into()
    } else if error.is_connect() {
        "could not be reached".into()
    } else if error.is_redirect() {
        if job.site.is_some() { "sends the download to an address the site did not name" } else { "sent the download somewhere DCMM does not go" }.into()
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
pub(super) fn status_problem(by: &str, host: &str, status: u16, retry_after: Option<u64>) -> Problem {
    if status == 429 || (status == 503 && retry_after.is_some() && is_gamebanana_itself(host)) {
        log::warn!("{host} is limiting downloads (HTTP {status}, Retry-After {retry_after:?})");
        return Problem::Stop(failed(limited_message(by, retry_after), true));
    }
    if is_gamebanana_itself(host) && (400..500).contains(&status) && !resume::keep_part_after(status) {
        return Problem::Stop(failed(format!("GameBanana answered with HTTP {status} for this file"), false));
    }
    Problem::Server {
        host: host.to_string(),
        why: format!("answered with HTTP {status}"),
    }
}

/// The failure when GameBanana (or a site) limits downloads.
fn limited_message(by: &str, retry_after: Option<u64>) -> String {
    let when = match retry_after {
        // Less than a minute: "a minute" reads better than "0 minutes".
        Some(seconds) if seconds <= 60 => "Try again in about a minute".to_string(),
        Some(seconds) if seconds <= 6 * 60 * 60 => format!("Try again in about {} minutes", seconds.div_ceil(60)),
        _ => "Wait a few minutes, then press Retry".to_string(),
    };
    format!("{by} is limiting downloads right now; that is on {by}'s side. {when}; Retry continues where it stopped.")
}

/// `Retry-After` in seconds (a date there is not used).
pub(super) fn retry_after(response: &reqwest::Response) -> Option<u64> {
    header(response, RETRY_AFTER).and_then(|v| v.trim().parse().ok())
}

pub(super) fn quiet_why(stall: Duration) -> String {
    if stall >= Duration::from_secs(1) {
        format!("sent nothing for {} seconds", stall.as_secs())
    } else {
        format!("sent nothing for {} ms", stall.as_millis())
    }
}

/// The note for the Downloads page (and the log line) when a download moves
/// on from `host` to `next`.
pub(super) fn switch_note(file_id: u64, piece: Option<usize>, host: &str, why: &str, next: &str) -> String {
    let next_host = host_of(next);
    let what = piece.map_or("the rest".to_string(), |i| format!("the rest of part {}", i + 1));
    log::warn!("file {file_id}: {host} {why}; {what} comes from {next_host}");
    format!("{host} {why}, so {what} comes from {next_host}.")
}

/// The failure once no server is left to try; `tried` servers were.
pub(super) fn out_of_servers(job: &Transfer<'_>, host: &str, why: &str, tried: usize, keep: bool) -> Stop {
    log::warn!("{host} {why}; {tried} server(s) tried, none left");
    let mut message = if job.site.is_some() {
        format!("{host} {why}.")
    } else if tried > 1 {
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
