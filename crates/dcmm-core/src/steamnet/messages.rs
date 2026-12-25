//! The messages of a session, each as a function that makes or reads it.
//! Numbers of kinds and fields are those of Valve's definitions
//! (<https://github.com/SteamDatabase/Protobufs>).

use super::wire::{Fields, Message, Packet};
use crate::match_keys::MatchKey;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde_json::Value;

const HELLO: u32 = 9805;
/// A function called before anybody is signed in or in a session, and the
/// answer to both.
const CALL: u32 = 9804;
const CALL_IN_SESSION: u32 = 151;
const CALLED: u32 = 147;
const LOG_ON: u32 = 5514;
const LOGGED_ON: u32 = 751;
const LOG_OFF: u32 = 706;
const LOGGED_OFF: u32 = 757;
const HEARTBEAT: u32 = 703;
const PLAYING: u32 = 5410;
const PLAYING_STATE: u32 = 9600;
const TO_GAME: u32 = 5452;
const FROM_GAME: u32 = 5453;

const GAME_HELLO: u32 = 4006;
const GAME_WELCOME: u32 = 4004;
const ASK_HISTORY: u32 = 9112;
const HISTORY: u32 = 9113;
const ASK_KEYS: u32 = 9167;
const KEYS: u32 = 9168;

const DEADLOCK: u32 = 1_422_450;
const PROTOCOL: u64 = 65580;
const PACKAGE: u64 = 1771;
/// A person's account before its number is known.
const NOBODY: u64 = 0x0110_0001_0000_0000;
/// "DCMM". Steam keeps two sessions of an account on one PC apart by this
/// number; without one of its own, DCMM's would end that of the Steam client.
const SESSION: u32 = 0x4d4d_4344;
/// Signs in like the Steam client; a token for the web would not do.
const LIKE_CLIENT: u64 = 1;

/// Windows 11, and "some Linux".
#[cfg(windows)]
const SYSTEM: i64 = 20;
#[cfg(not(windows))]
const SYSTEM: i64 = -203;

/// `EResult`, as far as DCMM treats an answer differently.
pub mod result {
    pub const OK: u32 = 1;
    /// Nothing is known (any more) under that number.
    pub const FILE_NOT_FOUND: u32 = 9;
    pub const LOGGED_IN_ELSEWHERE: u32 = 6;
    pub const EXPIRED: u32 = 27;
    pub const TRY_ANOTHER: u32 = 48;
    pub const RATE_LIMIT: u32 = 84;
    /// The token was withdrawn, or is not (any longer) one.
    pub const NO_LOGIN: [u32; 6] = [5, 15, 26, 63, 65, 118];
}

/// Where the list of Steam's servers is, for a WebSocket.
pub const SERVERS: &str = "https://api.steampowered.com/ISteamDirectory/GetCMListForConnect/v1/?cellid=0&cmtype=websockets&realm=steamglobal";

/// The addresses in that list, in the order Steam wants them tried.
pub fn servers(json: &Value) -> Vec<String> {
    let list = json["response"]["serverlist"].as_array().map(Vec::as_slice).unwrap_or_default();
    let ours = |host: &str| host.split(':').next().is_some_and(|name| name.ends_with(".steamserver.net") || name.ends_with(".steampowered.com"));
    list.iter().filter(|s| s["type"] == "websockets").filter_map(|s| s["endpoint"].as_str()).filter(|host| ours(host) && !host.contains('/')).map(str::to_string).collect()
}

pub fn hello() -> Packet {
    Packet::new(HELLO, Message::default().number(1, PROTOCOL))
}

fn call(kind: u32, function: &str, job: u64, body: Message) -> Packet {
    let mut packet = Packet::new(kind, body);
    packet.header.call = Some(function.to_string());
    packet.header.job_from = Some(job);
    packet
}

/// Whether a packet is the answer to a job.
pub fn answers(packet: &Packet, job: u64) -> bool {
    packet.kind == CALLED && packet.header.job_to == Some(job)
}

/// Asks for a login that is allowed on the phone. `device` is the name the
/// player reads there.
pub fn start_login(job: u64, device: &str) -> Packet {
    let details = Message::default().text(1, device).number(2, LIKE_CLIENT).number(3, SYSTEM as u64);
    call(CALL, "Authentication.BeginAuthSessionViaQR#1", job, Message::default().text(1, device).number(2, LIKE_CLIENT).message(3, details))
}

/// A login that waits for the phone.
#[derive(Debug, Clone, PartialEq)]
pub struct Waiting {
    id: u64,
    secret: Vec<u8>,
    /// What the QR code says. Steam changes it every half minute or so.
    pub link: String,
    /// Seconds between two questions.
    pub every: f32,
}

pub fn read_login(packet: &Packet) -> Option<Waiting> {
    let fields = packet.fields()?;
    let link = fields.text(2).filter(|link| link.starts_with("https://s.team/"))?;
    let every = fields.small(4).map(f32::from_bits).filter(|s| s.is_finite()).unwrap_or(5.0).clamp(1.0, 30.0);
    Some(Waiting { id: fields.number(1)?, secret: fields.bytes(3)?.to_vec(), link, every })
}

/// Asks what became of it.
pub fn ask_login(job: u64, login: &Waiting) -> Packet {
    call(CALL, "Authentication.PollAuthSessionStatus#1", job, Message::default().number(1, login.id).bytes(2, &login.secret))
}

/// A login as it is kept: with the token a session can be opened again and
/// again, until it expires or the player ends it.
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Login {
    pub account: String,
    pub token: String,
}

/// The token is a key to the account: it never gets into a log.
impl std::fmt::Debug for Login {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Login").field("account", &self.account).finish_non_exhaustive()
    }
}

impl Login {
    /// Whose it is (the Steam ID) and until when (seconds since 1970), as the
    /// token itself says.
    pub fn owner(&self) -> Option<(u64, i64)> {
        let body = URL_SAFE_NO_PAD.decode(self.token.split('.').nth(1)?.trim_end_matches('=')).ok()?;
        let claims: Value = serde_json::from_slice(&body).ok()?;
        Some((claims["sub"].as_str()?.parse().ok()?, claims["exp"].as_i64()?))
    }
}

/// How a login goes.
#[derive(Debug, Clone, PartialEq)]
pub enum Progress {
    /// `scanned`: the code was read, and the question is on the phone.
    Waiting { scanned: bool },
    Done(Login),
    /// Refused on the phone, or too late.
    Over,
}

/// Takes the answer in: `login` goes on with the new link, if there is one.
pub fn read_progress(packet: &Packet, login: &mut Waiting) -> Progress {
    if packet.header.result.is_some_and(|r| [result::FILE_NOT_FOUND, result::EXPIRED].contains(&r) || result::NO_LOGIN.contains(&r)) {
        return Progress::Over;
    }
    let Some(fields) = packet.fields() else { return Progress::Waiting { scanned: false } };
    if let Some(id) = fields.number(1).filter(|id| *id != 0) {
        login.id = id;
    }
    if let Some(link) = fields.text(2).filter(|link| link.starts_with("https://s.team/")) {
        login.link = link;
    }
    match (fields.text(3), fields.text(6)) {
        (Some(token), Some(account)) => Progress::Done(Login { account, token }),
        _ => Progress::Waiting { scanned: fields.flag(5) },
    }
}

/// Opens a session with a token.
pub fn log_on(login: &Login, machine: &str) -> Packet {
    let here = Message::default().word(1, SESSION);
    let body = Message::default()
        .number(1, PROTOCOL)
        .number(2, SESSION.into())
        .number(5, PACKAGE)
        .text(6, "english")
        .number(7, SYSTEM as u32 as u64)
        .message(11, here)
        .text(50, &login.account)
        .text(96, machine)
        .number(102, 1)
        .text(108, &login.token);
    let mut packet = Packet::new(LOG_ON, body);
    packet.header.steam_id = login.owner().map_or(NOBODY, |(id, _)| id);
    packet
}

/// Ends a login for good, from a session that was opened with it: Steam takes
/// the token no more, and DCMM leaves the player's list of devices.
pub fn end_login(job: u64, login: &Login) -> Packet {
    const FOR_GOOD: u64 = 1;
    call(CALL_IN_SESSION, "Authentication.RevokeToken#1", job, Message::default().text(1, &login.token).number(2, FOR_GOOD))
}

/// Who one is in a session; every later packet says it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Session {
    pub steam_id: u64,
    pub number: u32,
}

impl Session {
    pub fn sign(self, mut packet: Packet) -> Packet {
        packet.header.steam_id = self.steam_id;
        packet.header.session = self.number;
        packet
    }
}

/// What Steam says during a session, as far as it matters here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    /// The session is open; a sign of life is expected every so many seconds.
    LoggedOn(Session, u32),
    /// It was not opened, or it has ended; the number says why (`result`).
    LoggedOff(u32),
    /// Another session of the account plays something, so nothing can be
    /// asked without getting in its way.
    PlaysElsewhere(bool),
    /// From the game's servers.
    Game(Packet),
}

pub fn read(packet: &Packet) -> Option<Said> {
    match packet.kind {
        LOGGED_ON => {
            let fields = packet.fields()?;
            match fields.small(1).unwrap_or(2) {
                result::OK => Some(Said::LoggedOn(Session { steam_id: packet.header.steam_id, number: packet.header.session }, fields.small(3).or(fields.small(2)).unwrap_or(9).clamp(3, 120))),
                why => Some(Said::LoggedOff(why)),
            }
        }
        LOGGED_OFF => Some(Said::LoggedOff(packet.fields()?.small(1).unwrap_or(2))),
        PLAYING_STATE => Some(Said::PlaysElsewhere(packet.fields()?.flag(2))),
        FROM_GAME => {
            let fields = packet.fields().filter(|f| f.small(1) == Some(DEADLOCK))?;
            Packet::decode(fields.bytes(3)?).map(Said::Game)
        }
        _ => None,
    }
}

pub fn heartbeat() -> Packet {
    Packet::new(HEARTBEAT, Message::default())
}

pub fn log_off() -> Packet {
    Packet::new(LOG_OFF, Message::default())
}

/// Tells Steam that Deadlock is played, or that it is not any more.
pub fn playing(on: bool) -> Packet {
    let game = Message::default().fixed(2, DEADLOCK.into());
    Packet::new(PLAYING, if on { Message::default().message(1, game) } else { Message::default() })
}

fn to_game(kind: u32, job: Option<u64>, body: Message) -> Packet {
    let mut inner = Packet::new(kind, body);
    inner.header.job_from = job;
    // The highest bit says that it is a protocol buffer, here as well.
    let outer = Message::default().number(1, DEADLOCK.into()).number(2, u64::from(kind | 0x8000_0000)).bytes(3, &inner.encode());
    let mut packet = Packet::new(TO_GAME, outer);
    packet.header.app = Some(DEADLOCK);
    packet
}

/// Greets the game's servers; to be repeated until [`is_welcome`].
pub fn greet_game() -> Packet {
    to_game(GAME_HELLO, None, Message::default())
}

pub fn is_welcome(from_game: &Packet) -> bool {
    from_game.kind == GAME_WELCOME
}

/// A match of the player's own list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Played {
    pub match_id: u64,
    /// Seconds since 1970, and how long it went.
    pub start: u32,
    pub length_s: u32,
}

/// Why the game's servers did not answer a question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// They have had enough for now.
    TooMany,
    /// The match goes on still.
    NotYet,
    /// There is no such match, or it is not to be seen.
    NotThis,
    /// Closed at the moment.
    Closed(u32),
}

fn refusal(number: u32) -> Option<Refusal> {
    match number {
        1 => None,
        5 => Some(Refusal::TooMany),
        7 => Some(Refusal::NotYet),
        2 | 6 => Some(Refusal::NotThis),
        other => Some(Refusal::Closed(other)),
    }
}

/// Asks for the player's matches, the newest first; `before` goes on from the
/// end of the last answer.
pub fn ask_history(job: u64, account: u32, before: Option<u64>) -> Packet {
    let body = Message::default().number(1, account.into());
    to_game(ASK_HISTORY, Some(job), before.map_or(body.clone(), |cursor| body.number(2, cursor)))
}

/// A page of the player's matches, and where the list goes on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub matches: Vec<Played>,
    pub next: Option<u64>,
}

/// `None` when it is the answer to something else.
pub fn read_history(from_game: &Packet, job: u64) -> Option<Result<Page, Refusal>> {
    if from_game.kind != HISTORY || from_game.header.job_to != Some(job) {
        return None;
    }
    let fields = from_game.fields()?;
    if let Some(why) = refusal(fields.small(1).unwrap_or(0)) {
        return Some(Err(why));
    }
    let matches = fields.all(3).filter_map(|m| Some(Played { match_id: m.number(1).filter(|id| *id > 0)?, start: m.small(4).unwrap_or(0), length_s: m.small(3).unwrap_or(0) })).collect();
    Some(Ok(Page { matches, next: fields.number(2).filter(|cursor| *cursor > 0) }))
}

/// Asks for the keys to a match's data.
pub fn ask_keys(job: u64, match_id: u64) -> Packet {
    to_game(ASK_KEYS, Some(job), Message::default().number(1, match_id))
}

pub fn read_keys(from_game: &Packet, job: u64, match_id: u64) -> Option<Result<MatchKey, Refusal>> {
    if from_game.kind != KEYS || from_game.header.job_to != Some(job) {
        return None;
    }
    let fields: Fields = from_game.fields()?;
    if let Some(why) = refusal(fields.small(1).unwrap_or(0)) {
        return Some(Err(why));
    }
    let salt = |field| fields.small(field).filter(|salt| *salt > 0);
    let key = MatchKey { match_id, cluster_id: fields.small(5).unwrap_or(0), metadata_salt: salt(3), replay_salt: salt(2) };
    // Without a place or a number there is nothing to open.
    Some(if key.cluster_id > 0 && (key.metadata_salt.is_some() || key.replay_salt.is_some()) { Ok(key) } else { Err(Refusal::NotThis) })
}

#[cfg(test)]
mod tests;
