//! The proxy for every request, and the check that says which of the services
//! DCMM uses can be reached and what may be in the way.

use crate::services::http::is_allowed_host;
use dcmm_core::fileservers::{FileServer, LIST_URL};
use dcmm_core::proxy::{Proxy, ProxyMode};
use dcmm_core::selfupdate;
use futures_util::StreamExt;
use serde::Serialize;
use std::error::Error as _;
use std::time::{Duration, Instant};

/// Sets a client up to connect as the player chose.
pub fn with_proxy(builder: reqwest::ClientBuilder, proxy: &Proxy, password: Option<&str>) -> Result<reqwest::ClientBuilder, reqwest::Error> {
    match (proxy.mode, proxy.url()) {
        (ProxyMode::Direct, _) => Ok(builder.no_proxy()),
        (ProxyMode::Own, Some(url)) => {
            let mut own = reqwest::Proxy::all(url)?;
            if !proxy.user.is_empty() {
                own = own.basic_auth(&proxy.user, password.unwrap_or_default());
            }
            let bypass = proxy.bypass_hosts();
            if !bypass.is_empty() {
                own = own.no_proxy(reqwest::NoProxy::from_string(&bypass.join(",")));
            }
            Ok(builder.no_proxy().proxy(own))
        }
        // As Windows is set up; also for a proxy that is not complete.
        _ => Ok(builder),
    }
}

/// How a service answered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    /// Which check: `names`, `gamebanana`, `pictures`, `files`, `stats`,
    /// `updates`, `windows`.
    pub id: String,
    /// `ok`, `slow`, `timeout`, `names`, `connect`, `tls`, `login` (of the
    /// proxy), `blocked`, `limited`, `server`, `http`, `restricted`.
    pub result: String,
    pub ms: Option<u64>,
    /// The host or value it is about.
    pub about: String,
    /// The HTTP status, when it is part of the result.
    pub status: Option<u16>,
    /// What the system or library said, for the copied report.
    pub detail: Option<String>,
}

impl Finding {
    fn new(id: &str, result: &str, about: impl Into<String>) -> Self {
        Finding { id: id.into(), result: result.into(), ms: None, about: about.into(), status: None, detail: None }
    }
}

const SLOW: Duration = Duration::from_millis(3000);
const PATIENCE: Duration = Duration::from_secs(12);

/// The innermost reason of a failed request, in words.
fn reason(error: &reqwest::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(inner) = source {
        text = inner.to_string();
        source = inner.source();
    }
    text
}

/// The proxy wants a name and a password, or refused the ones it got. It says
/// so before there is a connection to the service, so no HTTP status tells it.
pub fn is_proxy_login(error: &reqwest::Error) -> bool {
    let said = reason(error).to_lowercase();
    ["proxy authorization required", "credentials not accepted", "does not support user/pass"].iter().any(|part| said.contains(part))
}

/// The other side is there, but no secure connection to it came about: its
/// certificate is refused, which it always is on a PC whose date is wrong.
pub fn is_tls(error: &reqwest::Error) -> bool {
    classify(error) == "tls"
}

/// The number the system gave with its reason. Windows' words for it come in
/// the language of the PC, the number does not.
fn os_code(said: &str) -> Option<i32> {
    said.rsplit_once("os error ")?.1.split(')').next()?.trim().parse().ok()
}

/// Windows' own numbers for trouble with a certificate or with agreeing on a
/// secure connection.
fn is_tls_code(code: i32) -> bool {
    matches!(code as u32 >> 16, 0x8009 | 0x800B)
}

fn classify(error: &reqwest::Error) -> &'static str {
    let said = format!("{} {}", error, reason(error)).to_lowercase();
    let code = os_code(&said);
    if error.is_timeout() {
        "timeout"
    } else if is_proxy_login(error) {
        "login"
    } else if said.contains("tunnel error") || said.contains("socks error") {
        // The proxy is there, and did not get any further.
        "connect"
    } else if code.is_some_and(is_tls_code) || ["certificate", "ssl", "tls", "handshake"].iter().any(|part| said.contains(part)) {
        "tls"
    } else if matches!(code, Some(11001..=11004)) || ["dns", "resolve", "name or service", "no such host"].iter().any(|part| said.contains(part)) {
        "names"
    } else {
        "connect"
    }
}

/// What an HTTP status says about a service whose address was asked for
/// something harmless.
fn judge_status(status: u16, took: Duration, any_answer: bool) -> &'static str {
    match status {
        429 => "limited",
        500..=599 => "server",
        403 | 407 | 451 if !any_answer => "blocked",
        200..=399 => if took > SLOW { "slow" } else { "ok" },
        // A server of files or pictures answers its bare address with an
        // error page: it is there, which is all that was asked.
        _ if any_answer => if took > SLOW { "slow" } else { "ok" },
        _ => "http",
    }
}

/// Asks one address. `any_answer`: whatever it answers shows that it is there.
async fn reach(client: &reqwest::Client, id: &str, url: &str, any_answer: bool) -> Finding {
    let host = dcmm_core::gamebanana::https_host(url).unwrap_or_default();
    let started = Instant::now();
    match client.get(url).timeout(PATIENCE).send().await {
        Ok(response) => {
            let took = started.elapsed();
            let status = response.status().as_u16();
            let result = judge_status(status, took, any_answer);
            Finding {
                ms: Some(took.as_millis() as u64),
                status: (!matches!(result, "ok" | "slow")).then_some(status),
                ..Finding::new(id, result, host)
            }
        }
        Err(e) => Finding { detail: Some(reason(&e)), ..Finding::new(id, classify(&e), host) },
    }
}

/// Whether names can be turned into addresses on this PC.
async fn names() -> Finding {
    const HOST: &str = "gamebanana.com";
    let started = Instant::now();
    let looked_up = tokio::time::timeout(PATIENCE, tokio::net::lookup_host((HOST, 443))).await;
    match looked_up.map(|found| found.map(|addresses| addresses.count())) {
        Ok(Ok(0)) => Finding::new("names", "names", HOST),
        Ok(Ok(_)) => Finding { ms: Some(started.elapsed().as_millis() as u64), ..Finding::new("names", "ok", HOST) },
        Ok(Err(e)) => Finding { detail: Some(e.to_string()), ..Finding::new("names", "names", HOST) },
        Err(_) => Finding::new("names", "timeout", HOST),
    }
}

/// How long each file server takes to answer, the fastest first. Servers
/// that do not answer come last, without a time.
pub async fn time_servers(client: &reqwest::Client, servers: Vec<FileServer>) -> Vec<(String, Option<u64>)> {
    let mut timed: Vec<(String, Option<u64>)> = futures_util::stream::iter(servers)
        .map(|server| async move {
            let url = format!("https://{}/", server.host());
            if !is_allowed_host(&url) {
                return (server.name, None);
            }
            // The first request also opens the connection; the second shows
            // how far away the server is.
            let ask = || client.head(&url).timeout(Duration::from_secs(6)).send();
            if ask().await.is_err() {
                return (server.name, None);
            }
            let started = Instant::now();
            let ms = ask().await.ok().map(|_| started.elapsed().as_millis() as u64);
            (server.name, ms)
        })
        .buffer_unordered(6)
        .collect()
        .await;
    timed.sort_by_key(|(name, ms)| (ms.unwrap_or(u64::MAX), name.clone()));
    timed
}

/// Windows' level of "receive window auto-tuning" in the output of
/// `netsh interface tcp show global`. The labels are translated, the values
/// are not; the wanted one is the second of the list.
fn tuning_level(output: &str) -> Option<String> {
    let pairs: Vec<(String, String)> = output
        .lines()
        .filter_map(|line| line.rsplit_once(':'))
        .map(|(label, value)| (label.trim().to_lowercase(), value.trim().to_lowercase()))
        .filter(|(label, value)| !label.is_empty() && !value.is_empty())
        .collect();
    let known = |value: &str| ["normal", "disabled", "restricted", "highlyrestricted", "experimental"].contains(&value);
    pairs
        .iter()
        .find(|(label, value)| label.contains("auto") && known(value))
        .or_else(|| pairs.get(1).filter(|(_, value)| known(value)))
        .map(|(_, value)| value.clone())
}

/// Windows limits how much of a download can be on its way at once when its
/// auto-tuning is switched off, which slows down distant servers a lot.
fn windows_tuning() -> Option<Finding> {
    if !cfg!(windows) {
        return None;
    }
    let mut command = std::process::Command::new("netsh");
    command.args(["interface", "tcp", "show", "global"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let output = match command.output() {
        Ok(output) => String::from_utf8_lossy(&output.stdout).into_owned(),
        Err(e) => {
            log::warn!("could not ask Windows for its network settings: {e}");
            return None;
        }
    };
    let level = tuning_level(&output)?;
    let result = if matches!(level.as_str(), "normal" | "experimental") { "ok" } else { "restricted" };
    Some(Finding::new("windows", result, level))
}

/// Checks one service after another and reports each as it is known.
pub async fn check(client: &reqwest::Client, proxy: &Proxy, report: &(dyn Fn(&Finding) + Sync)) -> Vec<Finding> {
    let mut found = Vec::new();
    let mut add = |finding: Finding| {
        log::info!(
            "connection check: {} {}{}{} {}",
            finding.id,
            finding.result,
            finding.ms.map(|ms| format!(" in {ms} ms")).unwrap_or_default(),
            finding.status.map(|s| format!(" (HTTP {s})")).unwrap_or_default(),
            finding.detail.as_deref().unwrap_or(&finding.about)
        );
        report(&finding);
        found.push(finding);
    };
    // With a proxy of one's own the names are looked up by the proxy.
    if proxy.url().is_none() {
        add(names().await);
    }
    add(reach(client, "gamebanana", LIST_URL, false).await);
    add(reach(client, "pictures", "https://images.gamebanana.com/", true).await);
    add(reach(client, "files", "https://files.gamebanana.com/", true).await);
    add(reach(client, "stats", "https://api.deadlock-api.com/", true).await);
    add(reach(client, "servers", "https://api.deadworks.net/", true).await);
    add(reach(client, "updates", selfupdate::EXPERIMENTAL_URL, false).await);
    if let Ok(Some(finding)) = tauri::async_runtime::spawn_blocking(windows_tuning).await {
        add(finding);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use dcmm_core::proxy::ProxyKind;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn windows_tuning_is_read_in_other_languages_too() {
        let english = "Querying active state...\r\n\r\nTCP Global Parameters\r\n----------------------------------------------\r\nReceive-Side Scaling State          : enabled \r\nReceive Window Auto-Tuning Level    : normal \r\nAdd-On Congestion Control Provider  : default \r\nECN Capability                      : disabled \r\n";
        assert_eq!(tuning_level(english).as_deref(), Some("normal"));
        assert_eq!(tuning_level(&english.replace(": normal", ": highlyrestricted")).as_deref(), Some("highlyrestricted"));
        let translated = "Globale TCP-Parameter\r\n---\r\nZustand der empfangsseitigen Skalierung : enabled\r\nEmpfangsfenster                 : disabled\r\nECN-Funktion : disabled\r\n";
        assert_eq!(tuning_level(translated).as_deref(), Some("disabled"), "the second value");
        assert_eq!(tuning_level("nothing here"), None);
        assert_eq!(tuning_level("a : enabled\nb : allowed\n"), None);
    }

    #[test]
    fn answers_are_judged() {
        let quick = Duration::from_millis(90);
        assert_eq!(judge_status(200, quick, false), "ok");
        assert_eq!(judge_status(200, Duration::from_secs(5), false), "slow");
        assert_eq!(judge_status(403, quick, false), "blocked");
        assert_eq!(judge_status(403, quick, true), "ok", "a server of pictures refuses its bare address");
        assert_eq!(judge_status(429, quick, true), "limited");
        assert_eq!(judge_status(503, quick, true), "server");
        assert_eq!(judge_status(404, quick, false), "http");
    }

    #[test]
    fn the_systems_numbers_tell_in_every_language() {
        assert_eq!(os_code("Das empfangene Zertifikat ist abgelaufen. (os error -2146762495)"), Some(-2146762495));
        assert_eq!(os_code("connection refused (os error 111)"), Some(111));
        assert_eq!(os_code("no number here"), None);
        // Expired; not trusted; for another name; no common way to encrypt.
        for code in [-2146762495, -2146762487, -2146762481, -2146893018, -2146893007] {
            assert!(is_tls_code(code), "{code}");
        }
        // Refused; timed out; host not found; access denied.
        for code in [10061, 10060, 11001, 5, -2147024891] {
            assert!(!is_tls_code(code), "{code}");
        }
    }

    #[tokio::test]
    async fn a_connection_that_is_not_secure_is_told_from_none() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("https://{}/", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            socket.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").await.unwrap();
        });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let error = client.get(&url).send().await.unwrap_err();
        server.await.unwrap();
        assert!(error.is_connect() && is_tls(&error), "{error:?}");
        let said = crate::services::http::describe(&error, "https://gamebanana.com/x").message;
        assert!(said.starts_with("The secure connection to gamebanana.com failed. This PC's date is 20"), "{said}");
        // Now nobody is there any more.
        let error = client.get(&url).send().await.unwrap_err();
        assert!(error.is_connect() && !is_tls(&error), "{error:?}");
    }

    /// A proxy that answers every request itself and returns what it was sent.
    async fn pretend_proxy() -> (u16, tokio::task::JoinHandle<String>) {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let task = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = vec![0; 4096];
            let n = socket.read(&mut buffer).await.unwrap();
            socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok").await.unwrap();
            String::from_utf8_lossy(&buffer[..n]).into_owned()
        });
        (port, task)
    }

    #[tokio::test]
    async fn requests_go_through_the_proxy_of_the_players_own() {
        let (port, task) = pretend_proxy().await;
        let proxy = Proxy { mode: ProxyMode::Own, kind: ProxyKind::Http, host: "127.0.0.1".into(), port, user: "zz".into(), bypass: "direct.example".into() };
        let client = with_proxy(reqwest::Client::builder(), &proxy, Some("secret")).unwrap().build().unwrap();
        let answer = client.get("http://somewhere.example/x").send().await.unwrap();
        assert_eq!(answer.text().await.unwrap(), "ok");
        let sent = task.await.unwrap();
        assert!(sent.starts_with("GET http://somewhere.example/x"), "{sent}");
        // "zz:secret" in base64.
        assert!(sent.to_lowercase().contains("proxy-authorization: basic eno6c2vjcmv0"), "{sent}");
    }

    /// A SOCKS proxy that wants "me" and "secret", and answers the request
    /// itself. What it was asked to connect to comes back.
    async fn pretend_socks() -> (u16, tokio::task::JoinHandle<String>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let task = tokio::spawn(async move {
            async fn take(s: &mut tokio::net::TcpStream, n: usize) -> Vec<u8> {
                let mut bytes = vec![0; n];
                s.read_exact(&mut bytes).await.unwrap();
                bytes
            }
            let (mut s, _) = listener.accept().await.unwrap();
            let ways = take(&mut s, 2).await;
            assert_eq!(ways[0], 5, "it speaks SOCKS5");
            assert!(take(&mut s, ways[1].into()).await.contains(&2), "it offers a name and a password");
            s.write_all(&[5, 2]).await.unwrap();
            let length = take(&mut s, 2).await[1];
            let name = take(&mut s, length.into()).await;
            let length = take(&mut s, 1).await[0];
            let password = take(&mut s, length.into()).await;
            if (name.as_slice(), password.as_slice()) != (b"me".as_slice(), b"secret".as_slice()) {
                s.write_all(&[1, 1]).await.unwrap();
                return "refused".into();
            }
            s.write_all(&[1, 0]).await.unwrap();
            assert_eq!(take(&mut s, 4).await, [5, 1, 0, 3], "the proxy looks up the name");
            let length = take(&mut s, 1).await[0];
            let host = String::from_utf8(take(&mut s, length.into()).await).unwrap();
            let to = s.read_u16().await.unwrap();
            s.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await.unwrap();
            let mut request = [0u8; 1024];
            let _ = s.read(&mut request).await.unwrap();
            s.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nok").await.unwrap();
            format!("{host}:{to}")
        });
        (port, task)
    }

    fn through(kind: ProxyKind, port: u16, password: &str) -> reqwest::Client {
        let proxy = Proxy { mode: ProxyMode::Own, kind, host: "127.0.0.1".into(), port, user: "me".into(), ..Proxy::default() };
        with_proxy(reqwest::Client::builder(), &proxy, Some(password)).unwrap().build().unwrap()
    }

    #[tokio::test]
    async fn a_socks_proxy_is_spoken_to_as_one() {
        let (port, asked) = pretend_socks().await;
        let answer = through(ProxyKind::Socks5, port, "secret").get("http://gamebanana.test/list").send().await.unwrap();
        assert_eq!(answer.text().await.unwrap(), "ok");
        assert_eq!(asked.await.unwrap(), "gamebanana.test:80");
        let (port, asked) = pretend_socks().await;
        let refused = through(ProxyKind::Socks5, port, "wrong").get("http://gamebanana.test/list").send().await.unwrap_err();
        assert_eq!((asked.await.unwrap().as_str(), classify(&refused)), ("refused", "login"), "{}", reason(&refused));
    }

    #[tokio::test]
    async fn a_proxy_that_refuses_the_password_is_told_apart_from_no_connection() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            let mut request = [0u8; 1024];
            let _ = s.read(&mut request).await.unwrap();
            s.write_all(b"HTTP/1.1 407 Proxy Authentication Required\r\nproxy-authenticate: Basic\r\ncontent-length: 0\r\n\r\n").await.unwrap();
        });
        let refused = through(ProxyKind::Http, port, "wrong").get("https://gamebanana.test/list").send().await.unwrap_err();
        assert_eq!(classify(&refused), "login", "{}", reason(&refused));
        let said = crate::services::http::describe(&refused, "https://gamebanana.test/list");
        assert!(said.message.contains("refused the ones entered"), "{}", said.message);
    }

    #[tokio::test]
    async fn a_proxy_that_is_not_there_is_a_connection_problem() {
        // A port that was free a moment ago.
        let port = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.unwrap().local_addr().unwrap().port();
        let proxy = Proxy { mode: ProxyMode::Own, host: "127.0.0.1".into(), port, ..Proxy::default() };
        let client = with_proxy(reqwest::Client::builder(), &proxy, None).unwrap().build().unwrap();
        let finding = reach(&client, "gamebanana", LIST_URL, false).await;
        assert_eq!(finding.result, "connect", "{finding:?}");
        assert!(finding.detail.is_some() && finding.about == "gamebanana.com");
    }
}
