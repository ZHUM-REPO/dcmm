//! "Sign in through Steam": opens Steam's own page in the browser and waits
//! on this PC (127.0.0.1, a free port) for the browser to come back with the
//! account Steam names. The password is typed on Steam's page and never
//! reaches DCMM; Steam confirms the answer before it is believed.

use crate::error::{CmdError, CmdResult};
use crate::services::http::{Http, CANCELLED};
use dcmm_core::player::{self, openid};
use std::future::Future;
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long the user has to finish on Steam's page.
const PATIENCE: Duration = Duration::from_secs(5 * 60);
/// The longest request that is read (Steam's answer is about 1 KB).
const MAX_REQUEST: usize = 16 * 1024;

/// The sign-in under way, if any: setting its flag ends it.
#[derive(Default)]
pub struct SteamLogin {
    current: Mutex<Option<Arc<AtomicBool>>>,
}

impl SteamLogin {
    /// Starts a sign-in and ends the one before it.
    fn begin(&self) -> Arc<AtomicBool> {
        let flag = Arc::new(AtomicBool::new(false));
        if let Ok(mut current) = self.current.lock() {
            if let Some(before) = current.replace(flag.clone()) {
                before.store(true, Ordering::SeqCst);
            }
        }
        flag
    }

    pub fn cancel(&self) {
        if let Ok(mut current) = self.current.lock() {
            if let Some(flag) = current.take() {
                flag.store(true, Ordering::SeqCst);
            }
        }
    }
}

/// A value nobody else can guess: the standard library seeds each hasher
/// from the system's random source.
fn random_state() -> String {
    use std::hash::{BuildHasher, Hasher};
    (0..2)
        .map(|_| {
            let mut h = std::collections::hash_map::RandomState::new().build_hasher();
            h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos()));
            format!("{:016x}", h.finish())
        })
        .collect()
}

/// Runs a sign-in: `open` shows Steam's page, and the result is the account
/// id Steam confirmed.
pub async fn sign_in<F: Future<Output = CmdResult<()>>>(login: &SteamLogin, http: Http, open: impl FnOnce(String) -> F) -> CmdResult<u32> {
    let failed = |e: std::io::Error| CmdError::new("network", format!("DCMM could not wait for Steam's answer on this PC: {e}"));
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(failed)?;
    listener.set_nonblocking(true).map_err(failed)?;
    let port = listener.local_addr().map_err(failed)?.port();
    let state = random_state();
    let cancelled = login.begin();
    log::info!("steam sign-in: opening Steam's page, waiting on 127.0.0.1:{port}");
    if let Err(e) = open(openid::login_url(port, &state)).await {
        login.cancel();
        return Err(e);
    }
    let flag = cancelled.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let confirm = |form: String| tauri::async_runtime::block_on(http.steam_confirms(form));
        wait(&listener, port, &state, &flag, PATIENCE, &confirm)
    })
    .await
    .unwrap_or_else(|e| Err(CmdError::new("internal", format!("the sign-in stopped unexpectedly: {e}"))));
    match &result {
        Ok(id) => log::info!("steam sign-in: Steam confirmed account {}", player::masked(*id)),
        Err(e) => log::info!("steam sign-in ended: {}", e.message),
    }
    result
}

/// Answers the browser until Steam's answer arrives, the user cancels or
/// the time is up. `confirm` asks Steam whether an answer is its own.
fn wait(
    listener: &TcpListener,
    port: u16,
    state: &str,
    cancelled: &AtomicBool,
    patience: Duration,
    confirm: &dyn Fn(String) -> CmdResult<bool>,
) -> CmdResult<u32> {
    let deadline = Instant::now() + patience;
    loop {
        if cancelled.load(Ordering::SeqCst) {
            return Err(CmdError::new(CANCELLED, "The sign-in was cancelled."));
        }
        if Instant::now() > deadline {
            return Err(CmdError::new("timeout", "Nothing came back from Steam's page within 5 minutes. Try again when you are ready to sign in."));
        }
        let mut stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(120));
                continue;
            }
            Err(e) => {
                log::warn!("steam sign-in: a connection failed: {e}");
                std::thread::sleep(Duration::from_millis(120));
                continue;
            }
        };
        let Some(target) = read_target(&mut stream, port) else {
            respond(&mut stream, 400, "Not understood", "This address only waits for Steam's answer.");
            continue;
        };
        let Some(query) = target.strip_prefix("/steam?") else {
            respond(&mut stream, 404, "Nothing here", "This address only waits for Steam's answer.");
            continue;
        };
        match openid::read_answer(query, port, state) {
            openid::Answer::Account { account_id, check } => match confirm(check) {
                Ok(true) => {
                    respond(&mut stream, 200, "You are signed in", "DCMM knows your Steam account now. You can close this tab and go back to DCMM.");
                    return Ok(account_id);
                }
                Ok(false) => {
                    log::warn!("steam sign-in: Steam did not confirm the answer");
                    respond(&mut stream, 403, "Not confirmed", "Steam did not confirm this sign-in. Go back to DCMM and try again.");
                    return Err(CmdError::new("steam", "Steam did not confirm the sign-in. Try again."));
                }
                Err(e) => {
                    respond(&mut stream, 502, "Steam cannot be reached", "DCMM could not ask Steam to confirm this sign-in. Go back to DCMM and try again.");
                    return Err(e);
                }
            },
            openid::Answer::Cancelled => {
                respond(&mut stream, 200, "Sign-in cancelled", "Nothing was connected. You can close this tab.");
                return Err(CmdError::new(CANCELLED, "The sign-in was cancelled on Steam's page."));
            }
            openid::Answer::Refused(why) => {
                // Not Steam's answer to this sign-in: keep waiting for it.
                log::warn!("steam sign-in: an answer was refused: {why}");
                respond(&mut stream, 400, "Not accepted", "This is not the answer DCMM is waiting for. Go back to DCMM and try again.");
            }
        }
    }
}

/// The path and query of a GET request addressed to this PC and port.
fn read_target(stream: &mut TcpStream, port: u16) -> Option<String> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(3))).ok()?;
    stream.set_write_timeout(Some(Duration::from_secs(3))).ok()?;
    let until = Instant::now() + Duration::from_secs(5);
    let mut data = Vec::new();
    let mut buffer = [0u8; 2048];
    while !data.windows(4).any(|w| w == b"\r\n\r\n") {
        if data.len() > MAX_REQUEST || Instant::now() > until {
            return None;
        }
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => return None,
            Ok(n) => data.extend_from_slice(&buffer[..n]),
        }
    }
    let text = String::from_utf8(data).ok()?;
    let mut lines = text.split("\r\n");
    let mut request = lines.next()?.split(' ');
    let (method, target) = (request.next()?, request.next()?);
    // A page elsewhere that points its own name at 127.0.0.1 is turned away.
    let host = format!("127.0.0.1:{port}");
    let addressed = lines.take_while(|l| !l.is_empty()).any(|l| l.split_once(':').is_some_and(|(k, v)| k.eq_ignore_ascii_case("host") && v.trim() == host));
    (method == "GET" && addressed && target.starts_with('/')).then(|| target.to_string())
}

/// Sends a small page. `title` and `text` are DCMM's own words.
fn respond(stream: &mut TcpStream, status: u16, title: &str, text: &str) {
    let body = format!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\"><title>{title} - DCMM</title>\
<style>body{{margin:0;min-height:100vh;display:grid;place-items:center;background:#14151f;color:#e8e9f3;font:16px/1.5 system-ui,sans-serif}}\
main{{max-width:26rem;padding:2rem;text-align:center}}h1{{font-size:1.5rem;margin:0 0 .5rem}}p{{margin:0;color:#a9abc0}}</style>\
<main><h1>{title}</h1><p>{text}</p></main></html>"
    );
    let head = format!(
        "HTTP/1.1 {status} DCMM\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'\r\n\r\n",
        body.len()
    );
    if let Err(e) = stream.write_all(head.as_bytes()).and_then(|()| stream.write_all(body.as_bytes())).and_then(|()| stream.flush()) {
        log::debug!("steam sign-in: the browser did not take the answer: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "https://steamcommunity.com/openid/id/76561198000000000";

    fn answer(port: u16, state: &str) -> String {
        let pairs = [
            ("state", state.to_string()),
            ("openid.mode", "id_res".into()),
            ("openid.op_endpoint", openid::ENDPOINT.into()),
            ("openid.claimed_id", ID.into()),
            ("openid.identity", ID.into()),
            ("openid.return_to", openid::return_to(port, state)),
            ("openid.response_nonce", "n".into()),
            ("openid.signed", "signed,op_endpoint,claimed_id,identity,return_to,response_nonce,assoc_handle".into()),
            ("openid.sig", "abc=".into()),
        ];
        pairs.iter().map(|(k, v)| format!("{k}={}", openid::encode(v))).collect::<Vec<_>>().join("&")
    }

    /// Sends a request and returns the status and the page.
    fn get(port: u16, target: &str, host: &str) -> (u16, String) {
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        s.write_all(format!("GET {target} HTTP/1.1\r\nHost: {host}\r\nAccept: */*\r\n\r\n").as_bytes()).unwrap();
        let mut text = String::new();
        s.read_to_string(&mut text).unwrap();
        (text.split(' ').nth(1).unwrap().parse().unwrap(), text)
    }

    /// A waiting sign-in on its own thread, and what it ends with.
    fn waiting(confirmed: bool, patience: Duration) -> (u16, Arc<AtomicBool>, std::thread::JoinHandle<CmdResult<u32>>) {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let cancelled = Arc::new(AtomicBool::new(false));
        let flag = cancelled.clone();
        let thread = std::thread::spawn(move || {
            let confirm = move |form: String| {
                assert!(form.contains("openid.mode=check_authentication") && form.contains("openid.sig=abc%3D"));
                Ok(confirmed)
            };
            wait(&listener, port, "right", &flag, patience, &confirm)
        });
        (port, cancelled, thread)
    }

    #[test]
    fn the_account_steam_confirms_is_the_result() {
        let (port, _, thread) = waiting(true, Duration::from_secs(20));
        let host = format!("127.0.0.1:{port}");
        // What a browser and strangers ask for on the way does not end it.
        assert_eq!(get(port, "/favicon.ico", &host).0, 404);
        assert_eq!(get(port, &format!("/steam?{}", answer(port, "wrong")), &host).0, 400, "another sign-in's answer");
        assert_eq!(get(port, &format!("/steam?{}", answer(port, "right")), "evil.example").0, 400, "another site's name for this PC");
        let (status, page) = get(port, &format!("/steam?{}", answer(port, "right")), &host);
        assert_eq!(status, 200);
        assert!(page.contains("You are signed in") && page.contains("default-src 'none'"));
        assert_eq!(thread.join().unwrap().unwrap(), 39_734_272);
    }

    #[test]
    fn an_answer_steam_does_not_confirm_connects_nothing() {
        let (port, _, thread) = waiting(false, Duration::from_secs(20));
        assert_eq!(get(port, &format!("/steam?{}", answer(port, "right")), &format!("127.0.0.1:{port}")).0, 403);
        assert_eq!(thread.join().unwrap().unwrap_err().code, "steam");
    }

    #[test]
    fn waiting_ends_when_cancelled_or_when_time_is_up() {
        let (port, cancelled, thread) = waiting(true, Duration::from_secs(20));
        cancelled.store(true, Ordering::SeqCst);
        assert_eq!(thread.join().unwrap().unwrap_err().code, CANCELLED);
        assert!(TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err(), "nothing listens afterwards");
        let (port, _, thread) = waiting(true, Duration::from_secs(20));
        let page = get(port, "/steam?state=right&openid.mode=cancel", &format!("127.0.0.1:{port}"));
        assert!(page.1.contains("Sign-in cancelled"));
        assert_eq!(thread.join().unwrap().unwrap_err().code, CANCELLED);
        assert_eq!(waiting(true, Duration::ZERO).2.join().unwrap().unwrap_err().code, "timeout");
    }

    #[test]
    fn a_new_sign_in_ends_the_one_before() {
        let login = SteamLogin::default();
        let first = login.begin();
        let second = login.begin();
        assert!(first.load(Ordering::SeqCst) && !second.load(Ordering::SeqCst));
        login.cancel();
        assert!(second.load(Ordering::SeqCst));
        let (a, b) = (random_state(), random_state());
        assert!(a.len() == 32 && a != b);
    }
}
