//! HTTP access: one shared client, friendly errors, a small response cache.

use crate::error::{CmdError, CmdResult};
use crate::services::net::with_proxy;
use dcmm_core::gamebanana::https_host;
use dcmm_core::proxy::Proxy;
use dcmm_core::util::{self, is_public};
use futures_util::StreamExt;
use serde_json::Value;
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;

const USER_AGENT: &str = concat!(
    "DCMM/",
    env!("DCMM_VERSION"),
    " (Deadlock Custom Mod Manager; desktop app)"
);
/// JSON responses larger than this are refused.
const MAX_JSON_BYTES: usize = 24 * 1024 * 1024;
const CACHE_ENTRIES: usize = 120;

/// The only hosts DCMM ever talks to (redirects elsewhere are refused).
pub fn is_allowed_host(url: &str) -> bool {
    https_host(url).is_some_and(|host| {
        // Valve's, for the Server Picker's list of places.
        host == "api.steampowered.com"
            // Deadworks has the public list of community servers.
            || ["gamebanana.com", "deadlock-api.com", "deadworks.net"].iter().any(|allowed| host == *allowed || host.ends_with(&format!(".{allowed}")))
    })
}

/// Whether files for a community server may come from here. Names are looked
/// at again when they have been looked up ([`PublicNames`]).
pub fn may_fetch(url: &reqwest::Url, at_home: bool) -> Result<(), String> {
    if !matches!(url.scheme(), "http" | "https") || !url.username().is_empty() || url.password().is_some() {
        return Err(format!("{} is no address DCMM fetches files from", url.scheme()));
    }
    let ip = match url.host() {
        None => return Err("the address has no host".into()),
        Some(url::Host::Domain(name)) if name.eq_ignore_ascii_case("localhost") => Some(IpAddr::from([127, 0, 0, 1])),
        Some(url::Host::Domain(_)) => None,
        Some(url::Host::Ipv4(ip)) => Some(IpAddr::V4(ip)),
        Some(url::Host::Ipv6(ip)) => Some(IpAddr::V6(ip)),
    };
    match ip {
        Some(ip) if !at_home && !is_public(ip) => Err(format!("{ip} is an address in your own network, and the server is not")),
        _ => Ok(()),
    }
}

/// Whether a server card may be read here: like a file for a server that is
/// not at home, and over a connection nobody can change it on.
pub fn may_read_card(url: &reqwest::Url) -> Result<(), String> {
    if url.scheme() != "https" {
        return Err(format!("A server card is only read over https, and this leads to {}://{}.", url.scheme(), url.host_str().unwrap_or_default()));
    }
    may_fetch(url, false)
}

/// Looks names up and keeps only addresses on the internet.
struct PublicNames;

impl reqwest::dns::Resolve for PublicNames {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        Box::pin(async move {
            let found: Vec<SocketAddr> = tokio::net::lookup_host((name.as_str(), 0)).await?.filter(|a| is_public(a.ip())).collect();
            if found.is_empty() {
                return Err(format!("{} has no address on the internet", name.as_str()).into());
            }
            Ok(Box::new(found.into_iter()) as reqwest::dns::Addrs)
        })
    }
}

/// Answers by address, with when they arrived.
type Cache = HashMap<String, (Instant, Arc<Value>)>;

#[derive(Clone)]
pub struct Http {
    /// Replaced when the proxy settings change.
    client: Arc<RwLock<reqwest::Client>>,
    cache: Arc<Mutex<Cache>>,
}

impl Http {
    pub fn new(proxy: &Proxy, password: Option<&str>) -> Result<Self, reqwest::Error> {
        Ok(Http {
            client: Arc::new(RwLock::new(Self::build(proxy, password)?)),
            cache: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    /// Requests from now on use this proxy.
    pub fn set_proxy(&self, proxy: &Proxy, password: Option<&str>) -> Result<(), reqwest::Error> {
        let client = Self::build(proxy, password)?;
        *self.client.write().unwrap_or_else(|e| e.into_inner()) = client;
        Ok(())
    }

    /// A client of its own for a WebSocket, which begins as a request of
    /// HTTP/1.1; the proxy is the same.
    pub fn for_websocket(proxy: &Proxy, password: Option<&str>) -> Result<reqwest::Client, reqwest::Error> {
        let builder = reqwest::Client::builder().user_agent(USER_AGENT).connect_timeout(Duration::from_secs(12)).http1_only().redirect(reqwest::redirect::Policy::none());
        with_proxy(builder, proxy, password)?.build()
    }

    /// A client for a site somebody added. Where an answer redirects to has to
    /// pass `may` like the first address did.
    pub fn for_site(proxy: &Proxy, password: Option<&str>, may: impl Fn(&reqwest::Url) -> Result<(), String> + Send + Sync + 'static) -> Result<reqwest::Client, reqwest::Error> {
        let redirects = reqwest::redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() >= 5 {
                return attempt.error("too many redirects");
            }
            match may(attempt.url()) {
                Ok(()) => attempt.follow(),
                Err(why) => attempt.error(why),
            }
        });
        let builder = reqwest::Client::builder().user_agent(USER_AGENT).connect_timeout(Duration::from_secs(12)).read_timeout(Duration::from_secs(45)).redirect(redirects);
        with_proxy(builder, proxy, password)?.build()
    }

    /// A client for the files of a community server, whose address the server
    /// named. It goes to nothing in the home network, whatever a name turns
    /// out to be there, unless the server itself is `at_home`. (With a proxy
    /// it is the proxy that looks names up.)
    pub fn for_servers(proxy: &Proxy, password: Option<&str>, at_home: bool) -> Result<reqwest::Client, reqwest::Error> {
        Self::careful(proxy, password, at_home, move |url| may_fetch(url, at_home))
    }

    /// The same for the card of a server.
    pub fn for_cards(proxy: &Proxy, password: Option<&str>) -> Result<reqwest::Client, reqwest::Error> {
        Self::careful(proxy, password, false, may_read_card)
    }

    fn careful(proxy: &Proxy, password: Option<&str>, at_home: bool, may: impl Fn(&reqwest::Url) -> Result<(), String> + Send + Sync + 'static) -> Result<reqwest::Client, reqwest::Error> {
        let redirects = reqwest::redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() >= 5 {
                return attempt.error("too many redirects");
            }
            match may(attempt.url()) {
                Ok(()) => attempt.follow(),
                Err(why) => attempt.error(why),
            }
        });
        let mut builder = reqwest::Client::builder().user_agent(USER_AGENT).connect_timeout(Duration::from_secs(12)).read_timeout(Duration::from_secs(45)).redirect(redirects);
        if proxy.url().is_none() && !at_home {
            builder = builder.dns_resolver(Arc::new(PublicNames));
        }
        with_proxy(builder, proxy, password)?.build()
    }

    fn build(proxy: &Proxy, password: Option<&str>) -> Result<reqwest::Client, reqwest::Error> {
        let redirects = reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 8 {
                attempt.error("too many redirects")
            } else if is_allowed_host(attempt.url().as_str()) {
                attempt.follow()
            } else {
                let target = attempt.url().to_string();
                attempt.error(format!("refusing redirect to {target}"))
            }
        });
        let builder = reqwest::Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(12))
            .read_timeout(Duration::from_secs(45))
            .redirect(redirects);
        with_proxy(builder, proxy, password)?.build()
    }

    /// The client as it is set up now. Cheap: clones share one pool.
    pub fn client(&self) -> reqwest::Client {
        self.client.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn cached(&self, url: &str, ttl: Duration) -> Option<Arc<Value>> {
        let cache = self.cache.lock().ok()?;
        let (stored, value) = cache.get(url)?;
        (stored.elapsed() < ttl).then(|| value.clone())
    }

    fn store(&self, url: &str, value: Arc<Value>) {
        if let Ok(mut cache) = self.cache.lock() {
            if cache.len() >= CACHE_ENTRIES {
                // Drop the oldest half; simple and good enough for a UI cache.
                let mut ages: Vec<(Instant, String)> =
                    cache.iter().map(|(k, (t, _))| (*t, k.clone())).collect();
                ages.sort();
                for (_, key) in ages.into_iter().take(CACHE_ENTRIES / 2) {
                    cache.remove(&key);
                }
            }
            cache.insert(url.to_string(), (Instant::now(), value));
        }
    }

    /// GETs a JSON document. Responses are cached for `ttl`; transient
    /// failures are retried once.
    pub async fn json(&self, url: &str, ttl: Duration) -> CmdResult<Arc<Value>> {
        if !is_allowed_host(url) {
            return Err(CmdError::new("network", format!("blocked request to {url}")));
        }
        if let Some(hit) = self.cached(url, ttl) {
            log::debug!("GET {url} (cached)");
            return Ok(hit);
        }
        let started = Instant::now();
        let mut last_error = None;
        for attempt in 0..2 {
            if attempt > 0 {
                tokio::time::sleep(Duration::from_millis(700)).await;
            }
            match self.fetch_json(url).await {
                Ok(value) => {
                    log::debug!("GET {url} ok in {} ms", started.elapsed().as_millis());
                    let value = Arc::new(value);
                    self.store(url, value.clone());
                    return Ok(value);
                }
                Err((retry, error)) => {
                    log::warn!("GET {url} failed (attempt {}): {}", attempt + 1, error.message);
                    last_error = Some(error);
                    if !retry {
                        break;
                    }
                }
            }
        }
        Err(last_error.unwrap_or_else(|| CmdError::new("network", "request failed")))
    }

    /// GETs a large JSON document that the caller boils down and keeps by
    /// itself: it is not put into the cache. One more try after a failure
    /// that may pass. A missing document has the code `not_found`.
    pub async fn json_once(&self, url: &str) -> CmdResult<Value> {
        if !is_allowed_host(url) {
            return Err(CmdError::new("network", format!("blocked request to {url}")));
        }
        let started = Instant::now();
        let mut answer = self.fetch_json(url).await;
        if matches!(answer, Err((true, _))) {
            tokio::time::sleep(Duration::from_millis(700)).await;
            answer = self.fetch_json(url).await;
        }
        match answer {
            Ok(value) => {
                log::debug!("GET {url} ok in {} ms (not kept)", started.elapsed().as_millis());
                Ok(value)
            }
            Err((_, error)) => {
                log::warn!("GET {url} failed: {}", error.message);
                Err(error)
            }
        }
    }

    /// Returns `(retryable, error)` on failure.
    async fn fetch_json(&self, url: &str) -> Result<Value, (bool, CmdError)> {
        let response = self
            .client()
            .get(url)
            .header("Accept", "application/json")
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|e| (e.is_timeout() || e.is_connect(), describe(&e, url)))?;
        let status = response.status();
        if !status.is_success() {
            let retry = status.is_server_error() || status.as_u16() == 429;
            let host = https_host(url).unwrap_or_default();
            let message = match status.as_u16() {
                429 => format!("{host} is rate limiting requests. Wait a moment and try again."),
                404 => format!("{host} could not find that item (HTTP 404)."),
                code => format!("{host} answered with HTTP {code}."),
            };
            return Err((retry, CmdError::new(if status.as_u16() == 404 { "not_found" } else { "network" }, message)));
        }
        let bytes = response
            .bytes()
            .await
            .map_err(|e| (true, describe(&e, url)))?;
        if bytes.len() > MAX_JSON_BYTES {
            return Err((
                false,
                CmdError::new("network", "the server sent an unexpectedly large response"),
            ));
        }
        serde_json::from_slice(&bytes).map_err(|e| {
            (
                false,
                CmdError::new(
                    "network",
                    format!("the server sent a response that could not be read ({e})"),
                ),
            )
        })
    }
}

impl Http {
    /// Sends a JSON document to one of DCMM's known hosts. The status and the
    /// text of the answer are for the caller to judge.
    pub async fn post_json(&self, url: &str, body: &impl serde::Serialize) -> CmdResult<(u16, String)> {
        if !is_allowed_host(url) {
            return Err(CmdError::new("invalid", format!("{url} is not an address DCMM talks to")));
        }
        let response = self.client().post(url).timeout(Duration::from_secs(30)).json(body).send().await.map_err(|e| describe(&e, url))?;
        let status = response.status().as_u16();
        Ok((status, response.text().await.map_err(|e| describe(&e, url))?))
    }

    /// Whether an address of a known host is there; what it holds is not read.
    pub async fn ask(&self, url: &str) -> CmdResult<u16> {
        if !is_allowed_host(url) {
            return Err(CmdError::new("invalid", format!("{url} is not an address DCMM talks to")));
        }
        let response = self.client().get(url).timeout(Duration::from_secs(30)).send().await.map_err(|e| describe(&e, url))?;
        Ok(response.status().as_u16())
    }

    /// Asks Steam whether a sign-in answer is its own (`form` is what
    /// `openid::read_answer` made of it). Steam is contacted for nothing
    /// else, so its address is not one of the allowed hosts; it is fixed here.
    pub async fn steam_confirms(&self, form: String) -> CmdResult<bool> {
        let url = dcmm_core::player::openid::ENDPOINT;
        let response = self
            .client()
            .post(url)
            .header("Content-Type", "application/x-www-form-urlencoded")
            .timeout(Duration::from_secs(20))
            .body(form)
            .send()
            .await
            .map_err(|e| describe(&e, url))?;
        let status = response.status();
        if !status.is_success() {
            return Err(CmdError::new("network", format!("Steam answered with HTTP {}.", status.as_u16())));
        }
        let body = response.text().await.map_err(|e| describe(&e, url))?;
        Ok(dcmm_core::player::openid::is_valid(&body))
    }
}

/// Error code of a transfer the user stopped.
pub const CANCELLED: &str = "cancelled";

impl Http {
    /// Streams `url` into the file `path`, for downloads that are not part of
    /// the download queue (the queue has its own, with progress per item).
    ///
    /// * Only DCMM's known hosts are contacted, also after redirects.
    /// * More than `max_bytes` is refused, whatever the server announces.
    /// * `cancelled` is asked between chunks; `progress` gets `(received,
    ///   announced total)` a few times a second.
    ///
    /// On any failure the partial file is removed.
    pub async fn download_to(
        &self,
        url: &str,
        path: &Path,
        max_bytes: u64,
        cancelled: &(dyn Fn() -> bool + Sync),
        progress: &(dyn Fn(u64, Option<u64>) + Sync),
    ) -> CmdResult<u64> {
        if !is_allowed_host(url) {
            return Err(CmdError::new("network", format!("blocked request to {url}")));
        }
        if cancelled() {
            return Err(CmdError::new(CANCELLED, "Cancelled."));
        }
        let started = Instant::now();
        let response = self.client().get(url).send().await.map_err(|e| describe(&e, url))?;
        if !is_allowed_host(response.url().as_str()) {
            return Err(CmdError::new(
                "network",
                "the download was redirected to an unexpected host",
            ));
        }
        let received = save_response(response, path, max_bytes, cancelled, progress).await?;
        log::debug!(
            "GET {url} -> {} ({received} bytes in {} ms)",
            path.display(),
            started.elapsed().as_millis()
        );
        Ok(received)
    }
}

/// Writes a response body to `path` within `max_bytes`. A failed or cancelled
/// transfer leaves no file behind.
pub async fn save_response(
    response: reqwest::Response,
    path: &Path,
    max_bytes: u64,
    cancelled: &(dyn Fn() -> bool + Sync),
    progress: &(dyn Fn(u64, Option<u64>) + Sync),
) -> CmdResult<u64> {
    let result = write_body(response, path, max_bytes, cancelled, progress).await;
    if result.is_err() {
        crate::services::discard_file(path).await;
    }
    result
}

async fn write_body(
    response: reqwest::Response,
    path: &Path,
    max_bytes: u64,
    cancelled: &(dyn Fn() -> bool + Sync),
    progress: &(dyn Fn(u64, Option<u64>) + Sync),
) -> CmdResult<u64> {
    let fail = |message: String| CmdError::new("network", message);
    let too_large = || fail("the file is larger than the limit for this step".into());
    let url = response.url().to_string();
    if !response.status().is_success() {
        let host = https_host(&url).unwrap_or_else(|| "the server".into());
        return Err(fail(format!(
            "{host} answered with HTTP {} for this file",
            response.status().as_u16()
        )));
    }
    // Only a Content-Length header is binding.
    let expected = response.content_length();
    if expected.is_some_and(|n| n > max_bytes) {
        return Err(too_large());
    }
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| dcmm_core::Error::io("create folder", parent, e))?;
    }
    let unwritable = |e: std::io::Error| dcmm_core::Error::io("write", path, e);
    let mut file = tokio::fs::File::create(path).await.map_err(unwritable)?;
    let mut stream = response.bytes_stream();
    let mut received: u64 = 0;
    let mut last_report = Instant::now();
    progress(0, expected);
    while let Some(chunk) = stream.next().await {
        if cancelled() {
            return Err(CmdError::new(CANCELLED, "Cancelled."));
        }
        let chunk = chunk.map_err(|e| describe(&e, &url))?;
        received += chunk.len() as u64;
        if received > max_bytes {
            return Err(too_large());
        }
        file.write_all(&chunk).await.map_err(unwritable)?;
        if last_report.elapsed() >= Duration::from_millis(250) {
            last_report = Instant::now();
            progress(received, expected);
        }
    }
    file.flush().await.map_err(unwritable)?;
    drop(file);
    if let Some(expected) = expected.filter(|n| *n != received) {
        return Err(fail(format!(
            "the download was cut off ({received} of {expected} bytes). Try again."
        )));
    }
    progress(received, expected);
    Ok(received)
}

/// Turns a transport error into something a person can act on.
pub fn describe(error: &reqwest::Error, url: &str) -> CmdError {
    let host = https_host(url).unwrap_or_else(|| "the server".into());
    let message = if error.is_timeout() {
        format!("{host} took too long to answer. Check your connection and try again.")
    } else if crate::services::net::is_proxy_login(error) {
        "The proxy wants a user name and password, or refused the ones entered. They are in Settings > Network.".into()
    } else if crate::services::net::is_tls(error) {
        let now = util::local_stamp(util::now_unix());
        let today = now.split(' ').next().unwrap_or(&now);
        format!("The secure connection to {host} failed. This PC's date is {today}. If that is wrong, set it right. If not, try again; an antivirus or a company network that reads along can be the reason, too.")
    } else if error.is_connect() {
        format!("Could not connect to {host}. Check your internet connection.")
    } else if error.is_redirect() {
        format!("{host} redirected to a location that is not allowed.")
    } else {
        format!("Request to {host} failed: {error}")
    };
    CmdError::new("network", message)
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use tokio::io::AsyncReadExt;
    use tokio::net::TcpListener;

    /// A one-request HTTP server on this machine that answers with `head`
    /// and then `body` in `pieces` parts, pausing between them.
    async fn serve(head: String, body: Vec<u8>, pieces: usize) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let Ok((mut socket, _)) = listener.accept().await else { return };
            let mut request = [0u8; 2048];
            let _ = socket.read(&mut request).await;
            let _ = socket.write_all(head.as_bytes()).await;
            let size = body.len().div_ceil(pieces.max(1)).max(1);
            for part in body.chunks(size) {
                if socket.write_all(part).await.is_err() {
                    return;
                }
                let _ = socket.flush().await;
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
            let _ = socket.shutdown().await;
        });
        format!("http://{address}/file.zip")
    }

    fn ok_head(length: usize) -> String {
        format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n")
    }

    async fn get(url: &str) -> reqwest::Response {
        // The machine's proxy settings do not apply to a local test server.
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        client.get(url).send().await.unwrap()
    }

    const NEVER: &(dyn Fn() -> bool + Sync) = &|| false;
    const QUIET: &(dyn Fn(u64, Option<u64>) + Sync) = &|_, _| {};

    #[tokio::test]
    async fn a_body_is_saved_and_progress_reaches_the_end() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join("a.zip");
        let body: Vec<u8> = (0..50_000u32).map(|n| (n % 251) as u8).collect();
        let url = serve(ok_head(body.len()), body.clone(), 5).await;
        let last = AtomicU64::new(0);
        let total = AtomicU64::new(0);
        let progress = |received: u64, announced: Option<u64>| {
            last.store(received, Ordering::SeqCst);
            total.store(announced.unwrap_or(0), Ordering::SeqCst);
        };
        let received = save_response(get(&url).await, &path, 1 << 20, NEVER, &progress).await.unwrap();
        assert_eq!(received, 50_000);
        assert_eq!(std::fs::read(&path).unwrap(), body);
        assert_eq!(last.load(Ordering::SeqCst), 50_000);
        assert_eq!(total.load(Ordering::SeqCst), 50_000);
    }

    #[tokio::test]
    async fn too_much_is_refused_whether_announced_or_not() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.zip");
        // Announced: refused before anything is written.
        let url = serve(ok_head(5000), vec![7; 5000], 1).await;
        let error = save_response(get(&url).await, &path, 4999, NEVER, QUIET).await.unwrap_err();
        assert!(error.message.contains("larger than the limit"), "{}", error.message);
        assert!(!path.exists());
        // Not announced: refused once the limit is passed; nothing is left behind.
        let head = "HTTP/1.1 200 OK\r\nConnection: close\r\n\r\n".to_string();
        let url = serve(head, vec![7; 5000], 4).await;
        let error = save_response(get(&url).await, &path, 3000, NEVER, QUIET).await.unwrap_err();
        assert!(error.message.contains("larger than the limit"), "{}", error.message);
        assert!(!path.exists());
        // Exactly the limit is fine.
        let url = serve(ok_head(3000), vec![7; 3000], 2).await;
        assert_eq!(save_response(get(&url).await, &path, 3000, NEVER, QUIET).await.unwrap(), 3000);
    }

    #[tokio::test]
    async fn a_cut_off_or_failed_transfer_leaves_no_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.zip");
        // The server promises 9000 bytes and hangs up after 4000.
        let url = serve(ok_head(9000), vec![1; 4000], 2).await;
        let error = save_response(get(&url).await, &path, 1 << 20, NEVER, QUIET).await.unwrap_err();
        assert_eq!(error.code, "network");
        assert!(!path.exists());
        // An error status is reported as such.
        let head = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string();
        let url = serve(head, Vec::new(), 1).await;
        let error = save_response(get(&url).await, &path, 1 << 20, NEVER, QUIET).await.unwrap_err();
        assert!(error.message.contains("HTTP 404"), "{}", error.message);
        assert!(!path.exists());
    }

    #[tokio::test]
    async fn cancelling_stops_the_transfer_and_removes_the_part() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.zip");
        let url = serve(ok_head(40_000), vec![3; 40_000], 8).await;
        let stop = AtomicBool::new(false);
        let cancelled = || stop.load(Ordering::SeqCst);
        // Cancel as soon as the first progress report arrives.
        let progress = |_: u64, _: Option<u64>| stop.store(true, Ordering::SeqCst);
        let error = save_response(get(&url).await, &path, 1 << 20, &cancelled, &progress).await.unwrap_err();
        assert_eq!(error.code, CANCELLED);
        assert!(!path.exists());
    }

    #[tokio::test]
    async fn other_hosts_are_never_contacted() {
        let http = Http::new(&Proxy::default(), None).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.zip");
        for url in ["http://127.0.0.1:9/a.zip", "https://example.com/a.zip", "https://gamebanana.com.evil.test/dl/1"] {
            let error = http.download_to(url, &path, 100, NEVER, QUIET).await.unwrap_err();
            assert!(error.message.contains("blocked request"), "{}", error.message);
        }
        assert!(!path.exists());
    }

    #[test]
    fn only_known_hosts_are_allowed() {
        assert!(is_allowed_host("https://gamebanana.com/apiv11/Mod/Index"));
        assert!(is_allowed_host("https://files.gamebanana.com/mods/a.zip"));
        assert!(is_allowed_host("https://api.deadlock-api.com/v1/patches"));
        assert!(is_allowed_host(dcmm_core::community::STEAM_URL) && is_allowed_host(dcmm_core::community::REGISTERED_URL));
        assert!(is_allowed_host("https://api.steampowered.com/ISteamApps/GetSDRConfig/v1/?appid=1422450"));
        assert!(!is_allowed_host("https://store.steampowered.com/") && !is_allowed_host("https://api.steampowered.com.example.org/"));
        assert!(!is_allowed_host("http://gamebanana.com/"));
        assert!(!is_allowed_host("https://gamebanana.com.evil.test/"));
        assert!(!is_allowed_host("https://example.com/"));
        assert!(!is_allowed_host("file:///etc/passwd"));
    }
}
