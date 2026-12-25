//! Reading an answer piece by piece, with an eye on pausing, on silence and
//! on the speed.

use super::*;

pub(super) fn stop_requested(job: &Transfer<'_>) -> Option<Stop> {
    if job.cancel.load(Ordering::SeqCst) {
        Some(Stop::Cancelled)
    } else if job.pause.load(Ordering::SeqCst) {
        Some(Stop::Paused)
    } else {
        None
    }
}

pub(super) fn header(response: &reqwest::Response, name: HeaderName) -> Option<String> {
    response
        .headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
}

pub(super) fn is_multipart(response: &reqwest::Response) -> bool {
    header(response, CONTENT_TYPE).is_some_and(|t| t.trim_start().to_ascii_lowercase().starts_with("multipart/"))
}

/// What the next wait for data brought.
pub(super) enum Next<B> {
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
pub(super) async fn next_chunk<S, B>(stream: &mut S, job: &Transfer<'_>, since: Instant) -> Next<B>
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
pub(super) struct Meter {
    pub(super) since: Instant,
    pub(super) at: u64,
    pub(super) speed: u64,
}

impl Meter {
    pub(super) fn new(at: u64) -> Self {
        Meter {
            since: Instant::now(),
            at,
            speed: 0,
        }
    }

    pub(super) fn speed(&mut self, now: u64) -> u64 {
        let elapsed = self.since.elapsed();
        if elapsed >= Duration::from_secs(1) {
            self.speed = (now.saturating_sub(self.at) as f64 / elapsed.as_secs_f64()) as u64;
            self.since = Instant::now();
            self.at = now;
        }
        self.speed
    }
}
