//! Transfers against small file servers on this machine.

use super::*;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use tokio::io::AsyncReadExt;
use tokio::net::TcpListener;

/// How a test server answers the requests it gets.
#[derive(Clone)]
struct Behaviour {
    body: Arc<Vec<u8>>,
    etag: &'static str,
    /// Honours Range requests (otherwise always sends the whole file).
    ranges: bool,
    /// Honours only ranges that start at byte 0.
    ranges_from_zero_only: bool,
    /// Claims to send the asked-for range but starts at byte 0.
    wrong_start: bool,
    /// Closes the connection after this many bytes of the body.
    cut_after: Option<usize>,
    /// Stops for three seconds after this many bytes of the body, so a pause
    /// in the test lands exactly there however slow the machine is.
    hold_after: Option<usize>,
    /// Goes quiet for good after this many bytes of an answer whose range
    /// starts at or after `hang_from`.
    hang_after: Option<usize>,
    hang_from: usize,
    /// Answers every request with this status and no body...
    status: Option<u16>,
    /// ...and this `Retry-After`.
    retry_after: Option<u64>,
}

fn body(n: usize, seed: usize) -> Arc<Vec<u8>> {
    Arc::new((0..n).map(|i| ((i * 31 + seed) % 251) as u8).collect())
}

fn behaviour(body: Arc<Vec<u8>>) -> Behaviour {
    Behaviour {
        body,
        etag: "\"v1\"",
        ranges: true,
        ranges_from_zero_only: false,
        wrong_start: false,
        cut_after: None,
        hold_after: None,
        hang_after: None,
        hang_from: 0,
        status: None,
        retry_after: None,
    }
}

/// A test server.
struct Server {
    url: String,
    behaviour: Arc<Mutex<Behaviour>>,
    heads: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn heads(&self) -> Vec<String> {
        self.heads.lock().unwrap().clone()
    }

    fn host(&self) -> String {
        host_of(&self.url)
    }
}

/// A small HTTP/1.1 file server: answers `Range` (`bytes=a-` and
/// `bytes=a-b`) and `If-Range` like a real one, sends the body in pieces (so
/// a transfer can be paused halfway) and keeps every request's head.
async fn serve(b: Behaviour) -> Server {
    let behaviour = Arc::new(Mutex::new(b));
    let heads = Arc::new(Mutex::new(Vec::new()));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (shared, recorded) = (behaviour.clone(), heads.clone());
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let b = shared.lock().unwrap().clone();
            let heads = recorded.clone();
            tokio::spawn(async move {
                let mut head = Vec::new();
                let mut buffer = [0u8; 1024];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") {
                    match socket.read(&mut buffer).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => head.extend_from_slice(&buffer[..n]),
                    }
                }
                let head = String::from_utf8_lossy(&head).to_ascii_lowercase();
                heads.lock().unwrap().push(head.clone());
                let header = |name: &str| {
                    head.lines().find_map(|line| {
                        let (key, value) = line.split_once(':')?;
                        (key.trim() == name).then(|| value.trim().to_string())
                    })
                };
                if let Some(code) = b.status {
                    let wait = b.retry_after.map_or(String::new(), |s| format!("Retry-After: {s}\r\n"));
                    let answer = format!("HTTP/1.1 {code} Test\r\nContent-Length: 0\r\n{wait}Connection: close\r\n\r\n");
                    let _ = socket.write_all(answer.as_bytes()).await;
                    let _ = socket.shutdown().await;
                    return;
                }
                let asked = header("range").and_then(|r| {
                    let (a, z) = r.strip_prefix("bytes=")?.split_once('-')?;
                    let a: usize = a.trim().parse().ok()?;
                    let z: Option<usize> = if z.trim().is_empty() { None } else { Some(z.trim().parse().ok()?) };
                    Some((a, z))
                });
                let same_file = header("if-range").is_none_or(|v| v == b.etag.to_ascii_lowercase());
                let total = b.body.len();
                let (from, last, mut response) = match asked {
                    Some((start, end)) if b.ranges && same_file && start < total && (!b.ranges_from_zero_only || start == 0) => {
                        let last = end.unwrap_or(total - 1).min(total - 1);
                        let claimed = if b.wrong_start { 0 } else { start };
                        let response = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {claimed}-{last}/{total}\r\nContent-Length: {}\r\n",
                            last + 1 - claimed
                        );
                        (claimed, last, response)
                    }
                    _ => (0, total - 1, format!("HTTP/1.1 200 OK\r\nContent-Length: {total}\r\n")),
                };
                response += &format!(
                    "ETag: {}\r\nLast-Modified: Sun, 09 Aug 2026 00:45:35 GMT\r\nConnection: close\r\n\r\n",
                    b.etag
                );
                if socket.write_all(response.as_bytes()).await.is_err() {
                    return;
                }
                let end = b.cut_after.map_or(last + 1, |n| (from + n).min(last + 1));
                let hold_at = b.hold_after.map(|n| from + n);
                let hang_at = b.hang_after.filter(|_| from >= b.hang_from).map(|n| from + n);
                let mut at = from;
                while at < end {
                    let mut next = (at + 8 * 1024).min(end);
                    for mark in [hold_at, hang_at].into_iter().flatten() {
                        if mark > at {
                            next = next.min(mark);
                        }
                    }
                    if socket.write_all(&b.body[at..next]).await.is_err() {
                        return;
                    }
                    at = next;
                    if Some(at) == hang_at {
                        tokio::time::sleep(Duration::from_secs(60)).await;
                        return;
                    }
                    if Some(at) == hold_at {
                        tokio::time::sleep(Duration::from_secs(3)).await;
                    }
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
                let _ = socket.shutdown().await;
            });
        }
    });
    Server {
        url: format!("http://{address}/file.zip"),
        behaviour,
        heads,
    }
}

/// Other servers that hold the file.
struct Fixed(Vec<String>);

impl Mirrors for Fixed {
    fn find<'a>(&'a self, skip: &'a [String]) -> BoxFuture<'a, Vec<String>> {
        Box::pin(async move { self.0.iter().filter(|url| !skip.contains(&host_of(url))).cloned().collect() })
    }
}

struct Setup {
    server: Server,
    mirrors: Fixed,
    client: reqwest::Client,
    parts: tempfile::TempDir,
    cancel: AtomicBool,
    pause: AtomicBool,
    pieces: usize,
    size_hint: u64,
    stall: Duration,
    /// The last progress report of the last run.
    last: Mutex<Progress>,
}

async fn setup(b: Behaviour) -> Setup {
    Setup {
        server: serve(b).await,
        mirrors: Fixed(Vec::new()),
        // The machine's proxy settings must not catch 127.0.0.1.
        client: reqwest::Client::builder().no_proxy().build().unwrap(),
        parts: tempfile::tempdir().unwrap(),
        cancel: AtomicBool::new(false),
        pause: AtomicBool::new(false),
        pieces: 1,
        size_hint: 0,
        stall: Duration::from_secs(20),
        last: Mutex::new(Progress::default()),
    }
}

/// Pieces are at least this large in the tests.
const MIN_PIECE: u64 = 50_000;

impl Setup {
    fn job<'a>(&'a self, md5: Option<&'a str>) -> Transfer<'a> {
        Transfer {
            client: &self.client,
            url: &self.server.url,
            mirrors: &self.mirrors,
            file_id: 77,
            size_hint: self.size_hint,
            md5,
            sha256: None,
            exact: None,
            site: None,
            parts: self.parts.path(),
            cancel: &self.cancel,
            pause: &self.pause,
            allowed: &|_| true,
            pieces: self.pieces,
            min_piece: MIN_PIECE,
            stall: self.stall,
        }
    }

    /// Runs one transfer; with `pause_at`, pauses once that many bytes have
    /// arrived.
    async fn run(&self, md5: Option<&str>, pause_at: Option<u64>) -> Result<u64, Stop> {
        transfer(&self.job(md5), |p| {
            *self.last.lock().unwrap() = p.clone();
            if pause_at.is_some_and(|at| p.received >= at) {
                self.pause.store(true, Ordering::SeqCst);
            }
        })
        .await
    }

    fn part(&self) -> Vec<u8> {
        std::fs::read(resume::part_paths(self.parts.path(), 77).0).unwrap_or_default()
    }

    fn piece(&self, index: usize) -> Vec<u8> {
        std::fs::read(resume::piece_path(self.parts.path(), 77, index)).unwrap_or_default()
    }

    fn record(&self) -> Option<PartRecord> {
        util::read_json(&resume::part_paths(self.parts.path(), 77).1).ok().flatten()
    }

    fn md5_of(&self, data: &[u8]) -> String {
        let path = self.parts.path().join("expected");
        std::fs::write(&path, data).unwrap();
        resume::md5_file(&path).unwrap()
    }

    fn last(&self) -> Progress {
        self.last.lock().unwrap().clone()
    }
}

/// Lets the next request through without stopping halfway.
fn open_gate(s: &Setup) {
    s.server.behaviour.lock().unwrap().hold_after = None;
    s.pause.store(false, Ordering::SeqCst);
}

fn outcome(result: &Result<u64, Stop>) -> String {
    match result {
        Ok(n) => format!("ok {n}"),
        Err(Stop::Paused) => "paused".into(),
        Err(Stop::Cancelled) => "cancelled".into(),
        Err(Stop::Failed { message, keep_part }) => format!("failed (keep {keep_part}): {message}"),
    }
}

/// The range a request asked for: "bytes=..." or "".
fn range_of(head: &str) -> String {
    head.lines()
        .find_map(|line| line.strip_prefix("range: "))
        .unwrap_or("")
        .trim()
        .to_string()
}

// -- one stream ---------------------------------------------------------------

#[tokio::test]
async fn a_paused_download_continues_where_it_stopped() {
    let data = body(300_000, 1);
    let mut b = behaviour(data.clone());
    b.hold_after = Some(100_000);
    let s = setup(b).await;
    let md5 = s.md5_of(&data);

    let first = s.run(Some(&md5), Some(100_000)).await;
    assert_eq!(outcome(&first), "paused");
    let kept = s.part();
    assert_eq!(kept.len(), 100_000);
    assert_eq!(kept[..], data[..kept.len()]);

    open_gate(&s);
    let second = s.run(Some(&md5), None).await;
    assert_eq!(outcome(&second), format!("ok {}", data.len()));
    assert_eq!(s.part(), *data);

    let heads = s.server.heads();
    assert_eq!(heads.len(), 2, "one request each time");
    assert!(!heads[0].contains("\r\nrange:"));
    assert!(heads[1].contains(&format!("\r\nrange: bytes={}-", kept.len())), "{}", heads[1]);
    assert!(heads[1].contains("\r\nif-range: \"v1\""));
    assert!(heads[1].contains("\r\naccept-encoding: identity"));
    let last = s.last();
    assert_eq!((last.pieces, last.server.as_deref()), (1, Some(s.server.host().as_str())));
}

#[tokio::test]
async fn a_server_that_ignores_ranges_sends_the_whole_file_again() {
    let data = body(200_000, 2);
    let mut b = behaviour(data.clone());
    b.ranges = false;
    b.hold_after = Some(50_000);
    let s = setup(b).await;
    assert_eq!(outcome(&s.run(None, Some(50_000)).await), "paused");
    open_gate(&s);
    assert_eq!(outcome(&s.run(None, None).await), format!("ok {}", data.len()));
    assert_eq!(s.part(), *data, "the old bytes were replaced, not added to");
}

#[tokio::test]
async fn a_changed_file_is_not_spliced_onto_the_old_part() {
    let old = body(200_000, 3);
    let mut b = behaviour(old);
    b.hold_after = Some(60_000);
    let s = setup(b).await;
    assert_eq!(outcome(&s.run(None, Some(60_000)).await), "paused");
    // The file changed on the server: If-Range no longer matches.
    let new = body(150_000, 4);
    {
        let mut b = s.server.behaviour.lock().unwrap();
        b.body = new.clone();
        b.etag = "\"v2\"";
    }
    open_gate(&s);
    assert_eq!(outcome(&s.run(None, None).await), format!("ok {}", new.len()));
    assert_eq!(s.part(), *new);
}

#[tokio::test]
async fn a_wrong_range_is_dropped_and_the_file_fetched_whole() {
    let data = body(200_000, 5);
    let mut b = behaviour(data.clone());
    b.hold_after = Some(70_000);
    let s = setup(b).await;
    assert_eq!(outcome(&s.run(None, Some(70_000)).await), "paused");
    s.server.behaviour.lock().unwrap().wrong_start = true;
    open_gate(&s);
    assert_eq!(outcome(&s.run(None, None).await), format!("ok {}", data.len()));
    assert_eq!(s.part(), *data);
    let heads = s.server.heads();
    assert_eq!(heads.len(), 3, "paused, refused range, whole file");
    assert!(!heads[2].contains("\r\nrange:"));
}

#[tokio::test]
async fn a_cut_connection_keeps_the_part_for_the_retry() {
    let data = body(250_000, 6);
    let mut b = behaviour(data.clone());
    b.cut_after = Some(90_000);
    let s = setup(b).await;
    let md5 = s.md5_of(&data);
    let first = s.run(Some(&md5), None).await;
    let text = outcome(&first);
    assert!(text.starts_with("failed (keep true)"), "{text}");
    assert!(text.contains("ended the connection early"), "{text}");
    assert!(text.contains("Retry continues where it stopped"), "{text}");
    assert_eq!(s.part().len(), 90_000);

    s.server.behaviour.lock().unwrap().cut_after = None;
    assert_eq!(outcome(&s.run(Some(&md5), None).await), format!("ok {}", data.len()));
    assert_eq!(s.part(), *data);
}

#[tokio::test]
async fn a_wrong_checksum_fails_and_the_part_is_not_kept() {
    let data = body(120_000, 7);
    let s = setup(behaviour(data)).await;
    let result = s.run(Some("00000000000000000000000000000000"), None).await;
    let text = outcome(&result);
    assert!(text.starts_with("failed (keep false)") && text.contains("checksum"), "{text}");
}

#[tokio::test]
async fn a_part_with_no_way_to_check_it_starts_over() {
    let data = body(100_000, 8);
    let mut b = behaviour(data.clone());
    b.etag = "W/\"weak\"";
    b.hold_after = Some(30_000);
    let s = setup(b).await;
    assert_eq!(outcome(&s.run(None, Some(30_000)).await), "paused");
    // A weak ETag cannot go into If-Range, and there is no checksum. (The
    // test server's Last-Modified would do, so it is taken out first.)
    let (_, record_path) = resume::part_paths(s.parts.path(), 77);
    let record = PartRecord { last_modified: None, ..s.record().unwrap() };
    util::write_json(&record_path, &record).unwrap();
    open_gate(&s);
    assert_eq!(outcome(&s.run(None, None).await), format!("ok {}", data.len()));
    let heads = s.server.heads();
    assert!(!heads[1].contains("\r\nrange:"), "{}", heads[1]);
    assert_eq!(s.part(), *data);
}

#[tokio::test]
async fn cancelling_stops_before_anything_is_asked() {
    let s = setup(behaviour(body(10_000, 9))).await;
    s.cancel.store(true, Ordering::SeqCst);
    assert_eq!(outcome(&s.run(None, None).await), "cancelled");
    assert!(s.server.heads().is_empty());
}

// -- other servers --------------------------------------------------------------

#[tokio::test]
async fn a_failing_server_is_left_for_another() {
    let data = body(150_000, 10);
    let mut b = behaviour(data.clone());
    b.status = Some(503);
    let mut s = setup(b).await;
    let mirror = serve(behaviour(data.clone())).await;
    s.mirrors = Fixed(vec![mirror.url.clone()]);
    let md5 = s.md5_of(&data);
    assert_eq!(outcome(&s.run(Some(&md5), None).await), format!("ok {}", data.len()));
    assert_eq!(s.part(), *data);
    assert_eq!((s.server.heads().len(), mirror.heads().len()), (1, 1));
    let last = s.last();
    assert_eq!(last.server.as_deref(), Some(mirror.host().as_str()));
    let note = last.switched.unwrap();
    assert!(note.contains(&s.server.host()) && note.contains("answered with HTTP 503") && note.contains(&mirror.host()), "{note}");
}

#[tokio::test]
async fn a_server_that_goes_quiet_is_left_and_the_rest_comes_from_another() {
    let data = body(200_000, 11);
    let mut b = behaviour(data.clone());
    b.hang_after = Some(60_000);
    let mut s = setup(b).await;
    s.stall = Duration::from_millis(500);
    let mirror = serve(behaviour(data.clone())).await;
    s.mirrors = Fixed(vec![mirror.url.clone()]);
    let md5 = s.md5_of(&data);
    let started = Instant::now();
    assert_eq!(outcome(&s.run(Some(&md5), None).await), format!("ok {}", data.len()));
    assert!(started.elapsed() < Duration::from_secs(20), "the quiet server was not waited out");
    assert_eq!(s.part(), *data);
    let heads = mirror.heads();
    assert_eq!(heads.len(), 1);
    assert_eq!(range_of(&heads[0]), "bytes=60000-", "the rest, not the whole file");
    assert!(heads[0].contains("\r\nif-range: \"v1\""));
    assert!(s.last().switched.unwrap().contains("sent nothing for 500 ms"));
}

#[tokio::test]
async fn a_server_without_the_file_is_skipped() {
    let data = body(120_000, 12);
    let mut b = behaviour(data.clone());
    b.status = Some(502);
    let mut s = setup(b).await;
    let mut lacking = behaviour(data.clone());
    lacking.status = Some(404);
    let lacking = serve(lacking).await;
    let holding = serve(behaviour(data.clone())).await;
    s.mirrors = Fixed(vec![lacking.url.clone(), holding.url.clone()]);
    assert_eq!(outcome(&s.run(None, None).await), format!("ok {}", data.len()));
    assert_eq!(s.part(), *data);
    assert_eq!((lacking.heads().len(), holding.heads().len()), (1, 1));
}

#[tokio::test]
async fn with_no_server_left_the_download_fails_and_keeps_its_bytes() {
    let data = body(200_000, 13);
    let mut b = behaviour(data.clone());
    b.cut_after = Some(40_000);
    let mut s = setup(b).await;
    let mut broken = behaviour(data.clone());
    broken.status = Some(500);
    let broken = serve(broken).await;
    s.mirrors = Fixed(vec![broken.url.clone()]);
    let text = outcome(&s.run(None, None).await);
    assert!(text.starts_with("failed (keep true)"), "{text}");
    assert!(text.contains("2 GameBanana servers were tried") && text.contains(&broken.host()), "{text}");
    assert!(text.contains("Retry continues where it stopped"), "{text}");
    assert_eq!(s.part().len(), 40_000);
}

#[tokio::test]
async fn gamebanana_limiting_downloads_stops_and_says_when_to_try_again() {
    let data = body(100_000, 14);
    let mut b = behaviour(data.clone());
    b.status = Some(429);
    b.retry_after = Some(150);
    let mut s = setup(b).await;
    let mirror = serve(behaviour(data.clone())).await;
    s.mirrors = Fixed(vec![mirror.url.clone()]);
    let text = outcome(&s.run(None, None).await);
    assert!(text.starts_with("failed (keep true)"), "{text}");
    assert!(text.contains("limiting downloads") && text.contains("about 3 minutes"), "{text}");
    assert!(mirror.heads().is_empty(), "the limit is not gone around through another server");
}

#[tokio::test]
async fn a_silent_server_is_reported_while_it_is_waited_for() {
    let data = body(150_000, 15);
    let mut b = behaviour(data.clone());
    // Three seconds of silence, well under the stall.
    b.hold_after = Some(50_000);
    let s = setup(b).await;
    let quietest = Mutex::new(0u64);
    let job = Transfer {
        client: &s.client,
        url: &s.server.url,
        mirrors: &s.mirrors,
        file_id: 77,
        size_hint: 0,
        md5: None,
        sha256: None,
        exact: None,
        site: None,
        parts: s.parts.path(),
        cancel: &s.cancel,
        pause: &s.pause,
        allowed: &|_| true,
        pieces: 1,
        min_piece: MIN_PIECE,
        stall: s.stall,
    };
    let result = transfer(&job, |p| {
        let mut q = quietest.lock().unwrap();
        *q = (*q).max(p.quiet);
    })
    .await;
    assert_eq!(outcome(&result), format!("ok {}", data.len()));
    let quiet = *quietest.lock().unwrap();
    assert!((2..=3).contains(&quiet), "the silence was reported as {quiet} s");
    assert_eq!(s.server.heads().len(), 1, "no other server for a short silence");
}

#[test]
fn a_slow_download_is_noticed_and_the_notice_does_not_flicker() {
    let mut w = SlowWatch::new();
    let kb = 1024u64;
    let mut received = 0;
    let mut slow_at = None;
    // 100 KB/s, sampled four times a second.
    for tick in 0..60u64 {
        received += 25 * kb;
        if w.update_at(Duration::from_millis(250 * tick), received) && slow_at.is_none() {
            slow_at = Some(tick);
        }
    }
    let slow_at = slow_at.expect("100 KB/s counts as slow");
    assert!((40..=41).contains(&slow_at), "noticed after ten seconds, at tick {slow_at}");
    // 200 KB/s is between the two limits: still slow.
    for tick in 60..120u64 {
        received += 50 * kb;
        assert!(w.update_at(Duration::from_millis(250 * tick), received), "no flicker at tick {tick}");
    }
    // 400 KB/s: no longer slow once ten seconds of it are in.
    let mut fast_at = None;
    for tick in 120..180u64 {
        received += 100 * kb;
        if !w.update_at(Duration::from_millis(250 * tick), received) && fast_at.is_none() {
            fast_at = Some(tick);
        }
    }
    assert!(fast_at.is_some_and(|t| t <= 161), "no longer slow: {fast_at:?}");
    // A download that starts over is measured afresh.
    let mut again = SlowWatch::new();
    assert!(!again.update_at(Duration::from_secs(1), 10 * kb));
    assert!(!again.update_at(Duration::from_secs(2), 0));
}

#[test]
fn gamebanana_refusing_a_file_ends_the_download_but_a_file_server_does_not() {
    let stops = |p: Problem| matches!(p, Problem::Stop(Stop::Failed { keep_part: false, .. }));
    assert!(stops(status_problem("GameBanana", "gamebanana.com", 404, None)));
    assert!(stops(status_problem("GameBanana", "gamebanana.com", 403, None)));
    let server = |p: Problem| matches!(p, Problem::Server { .. });
    assert!(server(status_problem("GameBanana", "gamebanana.com", 503, None)));
    assert!(server(status_problem("GameBanana", "filecache39.gamebanana.com", 404, None)));
    assert!(server(status_problem("GameBanana", "filecache39.gamebanana.com", 500, None)));
    assert!(server(status_problem("GameBanana", "filecache39.gamebanana.com", 503, Some(60))), "a busy file server is left for another");
    // GameBanana limiting downloads stops them, keeping what arrived.
    let limited = |p: Problem| match p {
        Problem::Stop(Stop::Failed { message, keep_part: true }) => message,
        _ => String::new(),
    };
    assert!(limited(status_problem("GameBanana", "gamebanana.com", 429, None)).contains("Wait a few minutes"));
    assert!(limited(status_problem("GameBanana", "filecache39.gamebanana.com", 429, Some(30))).contains("about a minute"));
    assert!(limited(status_problem("GameBanana", "gamebanana.com", 503, Some(600))).contains("about 10 minutes"));
}

#[tokio::test]
async fn servers_are_tried_once_each_and_only_so_many() {
    let mirrors = Fixed((1..=6).map(|n| format!("https://filecache{n}.gamebanana.com/mods/f.zip")).collect());
    let mut sources = Sources::new(&mirrors, vec!["https://gamebanana.com/dl/1".into()]);
    assert_eq!(sources.first("x"), "https://gamebanana.com/dl/1");
    // The standard link led to filecache1, which failed: it is not tried again.
    let next = sources.next_after("filecache1.gamebanana.com").await.unwrap();
    assert_eq!(next, "https://filecache2.gamebanana.com/mods/f.zip");
    assert!(sources.next_after("filecache2.gamebanana.com").await.is_some());
    assert!(sources.next_after("filecache3.gamebanana.com").await.is_some());
    assert_eq!(sources.next_after("filecache4.gamebanana.com").await, None, "four servers per go");
}

// -- pieces ------------------------------------------------------------------------

fn in_pieces(s: &mut Setup, data: &[u8]) {
    s.pieces = 4;
    s.size_hint = data.len() as u64;
}

#[tokio::test]
async fn a_large_file_comes_in_four_pieces_from_one_server() {
    let data = body(400_000, 20);
    let mut s = setup(behaviour(data.clone())).await;
    in_pieces(&mut s, &data);
    let md5 = s.md5_of(&data);
    assert_eq!(outcome(&s.run(Some(&md5), None).await), format!("ok {}", data.len()));
    assert_eq!(s.part(), *data);
    let mut ranges: Vec<String> = s.server.heads().iter().map(|h| range_of(h)).collect();
    assert_eq!(ranges[0], "bytes=0-99999", "the first request asks for the first piece");
    ranges.sort();
    assert_eq!(ranges, ["bytes=0-99999", "bytes=100000-199999", "bytes=200000-299999", "bytes=300000-399999"]);
    // Joined: no piece files and no plan of pieces are left.
    assert!((0..4).all(|i| s.piece(i).is_empty()));
    assert!(s.record().unwrap().pieces.is_empty());
    assert_eq!(s.last().pieces, 4);
}

#[tokio::test]
async fn pieces_pause_and_continue_where_each_stopped() {
    let data = body(400_000, 21);
    let mut b = behaviour(data.clone());
    b.hold_after = Some(30_000);
    let mut s = setup(b).await;
    in_pieces(&mut s, &data);
    let md5 = s.md5_of(&data);
    assert_eq!(outcome(&s.run(Some(&md5), Some(120_000)).await), "paused");
    let record = s.record().unwrap();
    assert_eq!(record.pieces.len(), 4);
    assert_eq!(record.total, 400_000);
    for (index, piece) in record.pieces.iter().enumerate() {
        let kept = s.piece(index);
        assert_eq!(kept.len(), 30_000, "piece {index}");
        assert_eq!(kept[..], data[piece.start as usize..piece.start as usize + 30_000]);
    }

    open_gate(&s);
    assert_eq!(outcome(&s.run(Some(&md5), None).await), format!("ok {}", data.len()));
    assert_eq!(s.part(), *data);
    let heads = s.server.heads();
    let mut again: Vec<String> = heads[4..].iter().map(|h| range_of(h)).collect();
    again.sort();
    assert_eq!(again, ["bytes=130000-199999", "bytes=230000-299999", "bytes=30000-99999", "bytes=330000-399999"]);
    assert!(heads[4..].iter().all(|h| h.contains("\r\nif-range: \"v1\"")));
}

#[tokio::test]
async fn a_server_that_sends_no_pieces_gets_an_ordinary_download() {
    let data = body(300_000, 22);
    let mut b = behaviour(data.clone());
    b.ranges = false;
    let mut s = setup(b).await;
    in_pieces(&mut s, &data);
    assert_eq!(outcome(&s.run(None, None).await), format!("ok {}", data.len()));
    assert_eq!(s.part(), *data);
    let heads = s.server.heads();
    assert_eq!(heads.len(), 2);
    assert_eq!(range_of(&heads[0]), "bytes=0-74999");
    assert_eq!(range_of(&heads[1]), "");
    assert_eq!(s.last().pieces, 1);
}

#[tokio::test]
async fn a_small_file_is_not_split() {
    let data = body(90_000, 23);
    let mut s = setup(behaviour(data.clone())).await;
    in_pieces(&mut s, &data);
    assert_eq!(outcome(&s.run(None, None).await), format!("ok {}", data.len()));
    let heads = s.server.heads();
    assert_eq!(heads.len(), 1);
    assert_eq!(range_of(&heads[0]), "", "below two pieces' worth: one plain request");
}

#[tokio::test]
async fn a_quiet_piece_moves_to_another_server() {
    let data = body(400_000, 24);
    let mut b = behaviour(data.clone());
    // Every piece but the first goes quiet after 10 000 bytes.
    b.hang_after = Some(10_000);
    b.hang_from = 1;
    let mut s = setup(b).await;
    in_pieces(&mut s, &data);
    s.stall = Duration::from_millis(500);
    let mirror = serve(behaviour(data.clone())).await;
    s.mirrors = Fixed(vec![mirror.url.clone()]);
    let md5 = s.md5_of(&data);
    assert_eq!(outcome(&s.run(Some(&md5), None).await), format!("ok {}", data.len()));
    assert_eq!(s.part(), *data);
    let mut ranges: Vec<String> = mirror.heads().iter().map(|h| range_of(h)).collect();
    ranges.sort();
    assert_eq!(ranges, ["bytes=110000-199999", "bytes=210000-299999", "bytes=310000-399999"]);
    assert!(s.last().switched.unwrap().contains("the rest of part"));
}

#[tokio::test]
async fn a_piece_answered_with_the_whole_file_starts_an_ordinary_download() {
    let data = body(300_000, 25);
    let mut b = behaviour(data.clone());
    b.ranges_from_zero_only = true;
    let mut s = setup(b).await;
    in_pieces(&mut s, &data);
    let md5 = s.md5_of(&data);
    assert_eq!(outcome(&s.run(Some(&md5), None).await), format!("ok {}", data.len()));
    assert_eq!(s.part(), *data);
    assert!((0..4).all(|i| s.piece(i).is_empty()), "no piece files are left");
    let last = s.server.heads().last().cloned().unwrap();
    assert_eq!(range_of(&last), "", "the file came whole in the end");
}

#[tokio::test]
async fn cancelling_pieces_stops_them_all() {
    let data = body(400_000, 26);
    let mut b = behaviour(data.clone());
    b.hold_after = Some(20_000);
    let mut s = setup(b).await;
    in_pieces(&mut s, &data);
    let cancel_at = 80_000;
    let job_result = {
        let job = Transfer {
            client: &s.client,
            url: &s.server.url,
            mirrors: &s.mirrors,
            file_id: 77,
            size_hint: s.size_hint,
            md5: None,
            sha256: None,
            exact: None,
            site: None,
            parts: s.parts.path(),
            cancel: &s.cancel,
            pause: &s.pause,
            allowed: &|_| true,
            pieces: 4,
            min_piece: MIN_PIECE,
            stall: s.stall,
        };
        let started = Instant::now();
        let result = transfer(&job, |p| {
            if p.received >= cancel_at {
                s.cancel.store(true, Ordering::SeqCst);
            }
        })
        .await;
        assert!(started.elapsed() < Duration::from_secs(3), "cancel did not wait for the held answers");
        result
    };
    assert_eq!(outcome(&job_result), "cancelled");
}

#[tokio::test]
async fn a_file_of_a_site_is_the_one_the_site_describes() {
    let data = body(60_000, 9);
    let s = setup(behaviour(data.clone())).await;
    let path = s.parts.path().join("expected");
    std::fs::write(&path, data.as_slice()).unwrap();
    let (sum, _) = dcmm_core::selfupdate::hash_file(&path).unwrap();
    let other = "0".repeat(64);
    let get = |sha256: Option<&'static str>, exact: Option<u64>| {
        let s = &s;
        async move { outcome(&transfer(&Transfer { site: Some("Night Market"), sha256, exact, ..s.job(None) }, |_| {}).await) }
    };
    let leak = |text: String| -> &'static str { Box::leak(text.into_boxed_str()) };
    assert_eq!(get(Some(leak(sum.to_uppercase())), Some(60_000)).await, "ok 60000");
    assert_eq!(get(Some(leak(other)), None).await, "failed (keep false): the downloaded file does not match Night Market's checksum. Retry downloads it again.");
    assert_eq!(get(None, Some(59_999)).await, "failed (keep false): the downloaded file does not have the size Night Market says it has. Retry downloads it again.");
}

#[tokio::test]
async fn a_site_that_fails_is_named_and_no_other_server_is_promised() {
    let mut b = behaviour(body(1_000, 3));
    b.status = Some(404);
    let s = setup(b).await;
    let said = outcome(&transfer(&Transfer { site: Some("Night Market"), ..s.job(None) }, |_| {}).await);
    assert!(said.contains("127.0.0.1") && said.contains("answered with HTTP 404.") && !said.contains("GameBanana"), "{said}");
    s.server.behaviour.lock().unwrap().status = Some(429);
    let said = outcome(&transfer(&Transfer { site: Some("Night Market"), ..s.job(None) }, |_| {}).await);
    assert!(said.contains("Night Market is limiting downloads right now; that is on Night Market's side."), "{said}");
}
