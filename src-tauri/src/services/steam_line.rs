//! The line to Steam: a WebSocket to one of its servers, over which packets go
//! back and forth (`dcmm_core::steamnet`).

use crate::error::{CmdError, CmdResult};
use crate::services::http::Http;
use crate::state::{lock, AppState};
use dcmm_core::steamnet::messages::{self, result, Login, Said, Session};
use dcmm_core::steamnet::wire::Packet;
use futures_util::{SinkExt as _, StreamExt as _};
use std::collections::VecDeque;
use std::time::Duration;
use tokio::time::{timeout, timeout_at, Instant};
use tokio_tungstenite::tungstenite::handshake::client::generate_key;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::Role;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::WebSocketStream;

/// So many servers of the list are tried.
const TRIES: usize = 5;
const PATIENCE: Duration = Duration::from_secs(20);

pub struct Line {
    socket: WebSocketStream<reqwest::Upgraded>,
    session: Session,
    /// Steam ends a session without a sign of life every so often.
    beat: Option<(Duration, Instant)>,
    /// Several packets can arrive at once.
    heard: VecDeque<Packet>,
    job: u64,
    /// Another session of the account plays something.
    pub plays_elsewhere: bool,
}

/// Why Steam ended a session, or did not open one.
fn refused(why: u32) -> CmdError {
    match why {
        why if result::NO_LOGIN.contains(&why) => CmdError::new("steam_login", "Steam does not accept DCMM's login any more. Sign in again."),
        result::LOGGED_IN_ELSEWHERE => CmdError::new("steam_busy", "Your Steam account was just used for a game. DCMM tries again later."),
        result::RATE_LIMIT => CmdError::new("steam_busy", "Steam has had enough logins of this account for now. DCMM tries again later."),
        result::TRY_ANOTHER => CmdError::new("network", "Steam's server is being closed. Try again."),
        other => CmdError::new("network", format!("Steam ended the connection (result {other}).")),
    }
}

fn broken(e: impl std::fmt::Display) -> CmdError {
    CmdError::new("network", format!("The connection to Steam broke off: {e}"))
}

async fn connect(client: &reqwest::Client, server: &str) -> CmdResult<WebSocketStream<reqwest::Upgraded>> {
    let key = generate_key();
    let response = client
        .get(format!("https://{server}/cmsocket/"))
        .header("Connection", "Upgrade")
        .header("Upgrade", "websocket")
        .header("Sec-WebSocket-Version", "13")
        .header("Sec-WebSocket-Key", &key)
        .timeout(PATIENCE)
        .send()
        .await
        .map_err(broken)?;
    let accepted = response.headers().get("Sec-WebSocket-Accept").is_some_and(|v| v.as_bytes() == derive_accept_key(key.as_bytes()).as_bytes());
    if response.status() != reqwest::StatusCode::SWITCHING_PROTOCOLS || !accepted {
        return Err(broken(format!("{server} opened no WebSocket (HTTP {})", response.status().as_u16())));
    }
    let raw = response.upgrade().await.map_err(broken)?;
    Ok(WebSocketStream::from_raw_socket(raw, Role::Client, None).await)
}

impl Line {
    /// Finds a server and says hello.
    pub async fn open(state: &AppState) -> CmdResult<Line> {
        let list = state.http.json_once(messages::SERVERS).await?;
        let servers = messages::servers(&list);
        let (proxy, password) = {
            let m = lock(&state.manager);
            (m.settings().proxy.clone(), m.proxy_password())
        };
        let client = Http::for_websocket(&proxy, password.as_deref()).map_err(CmdError::internal)?;
        let mut last = None;
        for server in servers.iter().take(TRIES) {
            match connect(&client, server).await {
                Ok(socket) => {
                    log::info!("steam: connected to {server}");
                    let mut line = Line { socket, session: Session::default(), beat: None, heard: VecDeque::new(), job: 0, plays_elsewhere: false };
                    line.send(messages::hello()).await?;
                    return Ok(line);
                }
                Err(e) => {
                    log::info!("steam: {server}: {}", e.message);
                    last = Some(e);
                }
            }
        }
        Err(last.unwrap_or_else(|| CmdError::new("network", "Steam named no server to connect to.")))
    }

    /// A number for the next question.
    pub fn next_job(&mut self) -> u64 {
        self.job += 1;
        self.job
    }

    async fn send(&mut self, packet: Packet) -> CmdResult<()> {
        let bytes = packet.encode();
        timeout(PATIENCE, self.socket.send(Message::binary(bytes))).await.map_err(broken)?.map_err(broken)
    }

    /// Says something in this session.
    pub async fn say(&mut self, packet: Packet) -> CmdResult<()> {
        let packet = if self.session == Session::default() { packet } else { self.session.sign(packet) };
        self.send(packet).await
    }

    /// The next packet, or `None` when `until` has come.
    async fn next(&mut self, until: Instant) -> CmdResult<Option<Packet>> {
        loop {
            if let Some(packet) = self.heard.pop_front() {
                return Ok(Some(packet));
            }
            let wake = self.beat.map_or(until, |(_, due)| due.min(until));
            match timeout_at(wake, self.socket.next()).await {
                Ok(Some(Ok(Message::Binary(bytes)))) => self.heard.extend(Packet::unpack(&bytes)),
                // The library answers a ping by itself.
                Ok(Some(Ok(Message::Close(_))) | None) => return Err(broken("Steam closed it")),
                Ok(Some(Ok(_))) => {}
                Ok(Some(Err(e))) => return Err(broken(e)),
                Err(_) if Instant::now() >= until => return Ok(None),
                Err(_) => {
                    if let Some((every, due)) = &mut self.beat {
                        *due = Instant::now() + *every;
                    }
                    self.say(messages::heartbeat()).await?;
                }
            }
        }
    }

    /// Listens until `find` takes a packet. What Steam says on its own in the
    /// meantime is noted.
    pub async fn wait_for<T>(&mut self, patience: Duration, mut find: impl FnMut(&Packet) -> Option<T>) -> CmdResult<Option<T>> {
        let until = Instant::now() + patience;
        while let Some(packet) = self.next(until).await? {
            if let Some(found) = find(&packet) {
                return Ok(Some(found));
            }
            match messages::read(&packet) {
                Some(Said::PlaysElsewhere(blocked)) => self.plays_elsewhere = blocked,
                Some(Said::LoggedOff(why)) => return Err(refused(why)),
                _ => {}
            }
        }
        Ok(None)
    }

    /// The answer to a question, which is asked with a number of its own.
    pub async fn ask<T>(&mut self, question: impl FnOnce(u64) -> Packet, find: impl Fn(&Packet, u64) -> Option<T>) -> CmdResult<T> {
        let job = self.next_job();
        self.say(question(job)).await?;
        self.wait_for(PATIENCE, |packet| find(packet, job)).await?.ok_or_else(|| CmdError::new("network", "Steam did not answer."))
    }

    /// Opens a session with the player's login.
    pub async fn log_on(&mut self, login: &Login, machine: &str) -> CmdResult<Session> {
        self.send(messages::log_on(login, machine)).await?;
        let opened = self.wait_for(PATIENCE, |packet| match messages::read(packet) {
            Some(Said::LoggedOn(session, every)) => Some((session, every)),
            _ => None,
        });
        let (session, every) = opened.await?.ok_or_else(|| CmdError::new("network", "Steam did not answer the login."))?;
        self.session = session;
        let every = Duration::from_secs(every.into());
        self.beat = Some((every, Instant::now() + every));
        Ok(session)
    }

    /// Ends the session, if there is one. Whether Steam hears it does not
    /// matter: it ends without a sign of life, too.
    pub async fn close(mut self) {
        if self.session != Session::default() {
            let _ = self.say(messages::log_off()).await; // quiet: a goodbye
        }
        let _ = timeout(Duration::from_secs(3), self.socket.close(None)).await; // quiet: a goodbye
    }
}
