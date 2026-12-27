//! The player's own Steam login, for the keys of their own matches: signing in
//! with a QR code, keeping the login, and asking Deadlock's servers
//! (`dcmm_core::steamnet`). It is used for nothing else.
//!
//! Deadlock's servers answer only somebody who plays. So Steam is told that
//! Deadlock is played, for the seconds it takes and never while the player
//! plays anything: an account can play in one place at a time only.

use crate::error::{CmdError, CmdResult};
use crate::services::game_process;
use crate::services::match_data;
use crate::services::steam_line::Line;
use crate::state::{lock, AppState};
use dcmm_core::deadlock_api::API_BASE;
use dcmm_core::match_keys::{MatchKey, Shared};
use dcmm_core::player::account_of;
use dcmm_core::steamnet::messages::{self, Login, Progress, Refusal, Said};
use dcmm_core::steamnet::wire::Packet;
use dcmm_core::util;
use qrcodegen::{QrCode, QrCodeEcc};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter as _, Manager as _};
use tokio::sync::Notify;
use tokio::time::timeout;

/// Something about the login has changed.
pub const EVENT: &str = "steam-account://state";
/// Steam forgets a code after a while; nobody waits longer for a phone.
const CODE_LASTS: Duration = Duration::from_secs(5 * 60);
/// Signing out does not keep anybody waiting for longer.
const END_WITHIN: Duration = Duration::from_secs(15);
const GREETINGS: usize = 6;
/// Pages of the list of matches in one round.
const PAGES: usize = 5;
/// Between two questions to the game's servers.
const PAUSE: Duration = Duration::from_millis(1500);
/// So many matches the service is asked about at once.
const AT_ONCE: usize = 100;

/// A QR code: each text a row, `1` for a dark square.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Code {
    rows: Vec<String>,
    /// It was read; the question is on the phone.
    scanned: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountState {
    /// The name of the account DCMM is signed in to.
    account: Option<String>,
    /// Until when the login holds, in seconds since 1970.
    until: Option<i64>,
    /// While signing in.
    code: Option<Code>,
    signing_in: bool,
    /// Matches are being asked for.
    asking: bool,
    /// How many more may be asked for today.
    left: usize,
    /// What became of the last try, when it did not work.
    problem: Option<String>,
}

#[derive(Default)]
pub struct SteamAccount {
    shown: Mutex<AccountState>,
    stop: Notify,
}

fn change(app: &AppHandle, with: impl FnOnce(&mut AccountState)) {
    let state = app.state::<AppState>();
    let now = {
        let mut shown = state.steam_account.shown.lock().unwrap_or_else(|e| e.into_inner());
        with(&mut shown);
        shown.clone()
    };
    if let Err(e) = app.emit(EVENT, now) {
        log::debug!("steam account: the window could not be told: {e}");
    }
}

fn file(state: &AppState) -> PathBuf {
    state.data_dir.join("store").join("steam-login.bin")
}

/// Locks the login away. On Windows only the account that is signed in there
/// can open it again; elsewhere only the owner of the file can read it.
fn keep(state: &AppState, login: &Login) -> CmdResult<()> {
    let bytes = serde_json::to_vec(login).map_err(CmdError::internal)?;
    #[cfg(windows)]
    let bytes = crate::services::windows::lock_away(&bytes, true).map_err(CmdError::internal)?;
    let file = file(state);
    util::atomic_write(&file, &bytes)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).map_err(CmdError::internal)?;
    }
    Ok(())
}

fn kept(state: &AppState) -> Option<Login> {
    let bytes = util::bytes_of(&file(state))?;
    #[cfg(windows)]
    let bytes = match crate::services::windows::lock_away(&bytes, false) {
        Ok(bytes) => bytes,
        Err(e) => {
            log::warn!("steam account: the login was made by another Windows account or on another PC, and cannot be opened: {e}");
            return None;
        }
    };
    serde_json::from_slice(&bytes).inspect_err(|e| log::warn!("steam account: the login could not be read: {e}")).ok()
}

/// What the account is called with which somebody signed in here.
pub fn name(state: &AppState) -> Option<String> {
    kept(state).map(|login| login.account)
}

/// How it stands, for Settings.
pub fn state(state: &AppState) -> AccountState {
    let mut now = state.steam_account.shown.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(login) = kept(state) {
        now.until = login.owner().map(|(_, until)| until);
        now.account = Some(login.account);
    }
    now.left = match_data::read(state).questions_left(util::now_unix());
    now
}

/// The name of this PC, as the player finds it in the list of their devices.
fn machine() -> String {
    let name = std::env::var(if cfg!(windows) { "COMPUTERNAME" } else { "HOSTNAME" }).unwrap_or_default();
    if name.is_empty() { "DCMM".into() } else { format!("DCMM on {name}") }
}

fn draw(link: &str, scanned: bool) -> CmdResult<Code> {
    let code = QrCode::encode_text(link, QrCodeEcc::Medium).map_err(CmdError::internal)?;
    let row = |y| (0..code.size()).map(|x| if code.get_module(x, y) { '1' } else { '0' }).collect();
    Ok(Code { rows: (0..code.size()).map(row).collect(), scanned })
}

/// Signs in: shows a code, and waits until it was allowed on the phone.
pub async fn sign_in(app: &AppHandle) -> CmdResult<AccountState> {
    let state = app.state::<AppState>();
    {
        let mut shown = state.steam_account.shown.lock().unwrap_or_else(|e| e.into_inner());
        if shown.signing_in {
            return Err(CmdError::new("busy", "DCMM is signing in already."));
        }
        (shown.signing_in, shown.problem, shown.code) = (true, None, None);
    }
    log::info!("steam account: signing in with a code");
    let result = tokio::select! {
        result = wait_for_phone(app, &state) => result,
        () = state.steam_account.stop.notified() => Err(CmdError::new("cancelled", "Signing in was cancelled.")),
    };
    let result = result.and_then(|login| keep(&state, &login).map(|()| login));
    match &result {
        Ok(login) => log::info!("steam account: signed in; the login holds until {}", login.owner().map_or(0, |(_, until)| until)),
        Err(e) => log::info!("steam account: not signed in: {}", e.message),
    }
    change(app, |shown| (shown.signing_in, shown.code) = (false, None));
    result.map(|_| self::state(&state))
}

/// Stops signing in.
pub fn cancel(state: &AppState) {
    state.steam_account.stop.notify_waiters();
}

fn answer(packet: &Packet, job: u64) -> Option<Packet> {
    messages::answers(packet, job).then(|| packet.clone())
}

async fn wait_for_phone(app: &AppHandle, state: &AppState) -> CmdResult<Login> {
    let mut line = Line::open(state).await?;
    let device = machine();
    let started = line.ask(|job| messages::start_login(job, &device), answer).await?;
    let mut login = messages::read_login(&started).ok_or_else(|| CmdError::new("network", format!("Steam gave no code (result {}).", started.header.result.unwrap_or(0))))?;
    let since = Instant::now();
    let mut scanned = false;
    let result = loop {
        let code = draw(&login.link, scanned)?;
        change(app, |shown| shown.code = Some(code));
        tokio::time::sleep(Duration::from_secs_f32(login.every)).await;
        let said = line.ask(|job| messages::ask_login(job, &login), answer).await?;
        match messages::read_progress(&said, &mut login) {
            Progress::Done(done) => break Ok(done),
            Progress::Over => break Err(CmdError::new("steam_refused", "It was not allowed on the phone, or the code was too old.")),
            Progress::Waiting { .. } if since.elapsed() > CODE_LASTS => break Err(CmdError::new("steam_refused", "Nobody scanned the code. Try again when you have your phone at hand.")),
            Progress::Waiting { scanned: now } => {
                if now && !scanned {
                    log::info!("steam account: the code was scanned");
                }
                scanned |= now;
            }
        }
    };
    line.close().await;
    result
}

/// Forgets the login on this PC.
fn forget(app: &AppHandle) -> CmdResult<()> {
    util::remove_file_if_exists(&file(&app.state::<AppState>()))?;
    log::info!("steam account: the login is forgotten");
    change(app, |shown| *shown = AccountState::default());
    Ok(())
}

/// What became of signing out.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SignedOut {
    state: AccountState,
    /// Steam has ended the login, too. Without that it stays in the player's
    /// list of devices until it runs out, though DCMM has it no more.
    ended: bool,
}

/// Forgets the login, whatever comes, and then asks Steam to end it.
pub async fn sign_out(app: &AppHandle) -> CmdResult<SignedOut> {
    let state = app.state::<AppState>();
    let login = kept(&state);
    forget(app)?;
    let ended = match &login {
        Some(login) => match timeout(END_WITHIN, end_at_steam(&state, login)).await {
            Ok(Ok(())) => true,
            // It was not valid any more.
            Ok(Err(e)) if e.code == "steam_login" => true,
            Ok(Err(e)) => {
                log::warn!("steam account: Steam did not end the login: {}", e.message);
                false
            }
            Err(_) => {
                log::warn!("steam account: Steam did not answer in time, so the login was not ended there");
                false
            }
        },
        None => false,
    };
    if ended {
        log::info!("steam account: the login was ended at Steam");
    }
    Ok(SignedOut { state: self::state(&state), ended })
}

async fn end_at_steam(state: &AppState, login: &Login) -> CmdResult<()> {
    let mut line = Line::open(state).await?;
    let result = async {
        line.log_on(login, &machine()).await?;
        let said = line.ask(|job| messages::end_login(job, login), answer).await?;
        match said.header.result {
            None | Some(messages::result::OK) => Ok(()),
            Some(why) => Err(CmdError::new("steam_refused", format!("result {why}"))),
        }
    }
    .await;
    line.close().await;
    result
}

/// Whether the player plays, or is about to.
fn plays(state: &AppState) -> bool {
    let root = lock(&state.manager).game().ok().map(|game| game.root().to_path_buf());
    game_process::running(root.as_deref()).is_some()
}

/// Asks for the keys of matches that are missing, and gives them on. The
/// caller holds the turn (`match_data`); `shared` is written by it.
pub async fn round(app: &AppHandle, shared: &mut Shared) -> CmdResult<Vec<MatchKey>> {
    let state = app.state::<AppState>();
    let Some(login) = kept(&state) else { return Ok(Vec::new()) };
    let now = util::now_unix();
    if login.owner().is_some_and(|(_, until)| until < now) {
        forget(app)?;
        return Err(CmdError::new("steam_login", "DCMM's Steam login has run out. Sign in again."));
    }
    if shared.questions_left(now) == 0 || plays(&state) {
        log::info!("steam account: nothing is asked now ({} question(s) left)", shared.questions_left(now));
        return Ok(Vec::new());
    }
    change(app, |shown| (shown.asking, shown.problem) = (true, None));
    let mut line = Line::open(&state).await;
    let result = match &mut line {
        Ok(line) => ask(app, line, &login, shared).await,
        Err(e) => Err(e.clone()),
    };
    if let Ok(mut line) = line {
        // quiet: a goodbye. Steam notices by itself when the line is gone.
        let _ = line.say(messages::playing(false)).await;
        line.close().await;
    }
    // Signed out in the meantime: that ends the session as well, and is no problem.
    if kept(&state).is_none() {
        change(app, |shown| *shown = AccountState::default());
        return Ok(result.unwrap_or_default());
    }
    if result.as_ref().is_err_and(|e| e.code == "steam_login") {
        forget(app)?;
    }
    change(app, |shown| (shown.asking, shown.problem) = (false, result.as_ref().err().map(|e| e.message.clone())));
    result
}

fn game(packet: &Packet) -> Option<Packet> {
    match messages::read(packet) {
        Some(Said::Game(packet)) => Some(packet),
        _ => None,
    }
}

async fn ask(app: &AppHandle, line: &mut Line, login: &Login, shared: &mut Shared) -> CmdResult<Vec<MatchKey>> {
    let state = app.state::<AppState>();
    let session = line.log_on(login, &machine()).await?;
    let account = account_of(session.steam_id).ok_or_else(|| CmdError::new("network", "Steam did not say whose session this is."))?;
    // Steam says so right after the login.
    let elsewhere = |packet: &Packet| match messages::read(packet) {
        Some(Said::PlaysElsewhere(blocked)) => Some(blocked),
        _ => None,
    };
    if line.wait_for(Duration::from_secs(4), elsewhere).await?.unwrap_or(line.plays_elsewhere) {
        return Err(CmdError::new("steam_busy", "Your Steam account plays something right now. DCMM asks for your matches later."));
    }
    line.say(messages::playing(true)).await?;
    let mut welcome = false;
    for _ in 0..GREETINGS {
        line.say(messages::greet_game()).await?;
        welcome = line.wait_for(Duration::from_secs(5), |packet| game(packet).filter(messages::is_welcome)).await?.is_some();
        if welcome {
            break;
        }
    }
    if !welcome {
        return Err(CmdError::new("network", "Deadlock's servers did not answer. Valve may be working on them; DCMM tries again later."));
    }
    let missing = missing(&state, line, account, shared).await?;
    let mut keys = Vec::new();
    for match_id in missing {
        // The player comes first.
        if plays(&state) || line.plays_elsewhere {
            log::info!("steam account: stopped, because a game was started");
            break;
        }
        shared.asked_game(util::now_unix());
        match line.ask(|job| messages::ask_keys(job, match_id), |packet, job| game(packet).and_then(|g| messages::read_keys(&g, job, match_id))).await? {
            Ok(key) => keys.push(key),
            Err(Refusal::NotYet) => {}
            Err(Refusal::NotThis) => shared.is_there(match_id),
            Err(Refusal::TooMany) => {
                log::info!("steam account: the game's servers have had enough questions for today");
                shared.rest(util::now_unix());
                break;
            }
            Err(Refusal::Closed(why)) => {
                log::info!("steam account: the game's servers do not answer this now (result {why})");
                break;
            }
        }
        tokio::time::sleep(PAUSE).await;
    }
    log::info!("steam account: {} key(s) of own matches, {} question(s) left today", keys.len(), shared.questions_left(util::now_unix()));
    Ok(keys)
}

/// The player's matches whose keys the service does not have, the newest
/// first, as many as may be asked for.
async fn missing(state: &AppState, line: &mut Line, account: u32, shared: &mut Shared) -> CmdResult<Vec<u64>> {
    let most = shared.questions_left(util::now_unix());
    let mut missing = Vec::new();
    let mut before = None;
    let mut seen = 0;
    for _ in 0..PAGES {
        let page = line.ask(|job| messages::ask_history(job, account, before), |packet, job| game(packet).and_then(|g| messages::read_history(&g, job))).await?;
        let messages::Page { matches, next } = match page {
            Ok(page) => page,
            Err(why) if missing.is_empty() => {
                if why == Refusal::TooMany {
                    shared.rest(util::now_unix());
                }
                return Err(CmdError::new("steam_busy", "Deadlock's servers did not give the list of your matches. DCMM tries again later."));
            }
            Err(_) => break,
        };
        seen += matches.len();
        let unknown: Vec<u64> = matches.iter().map(|m| m.match_id).filter(|id| !shared.has(*id)).collect();
        for ids in unknown.chunks(AT_ONCE) {
            let list = ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
            let stored = state.http.json_once(&format!("{API_BASE}/v1/matches/salts/stored?match_ids={list}")).await?;
            let stored: Vec<u64> = stored.as_array().map(|ids| ids.iter().filter_map(serde_json::Value::as_u64).collect()).unwrap_or_default();
            for id in ids {
                if stored.contains(id) {
                    shared.is_there(*id);
                } else {
                    missing.push(*id);
                }
            }
        }
        before = next;
        if missing.len() >= most || before.is_none() || matches.is_empty() {
            break;
        }
    }
    log::info!("steam account: {seen} match(es) in the list, {} without a key", missing.len());
    missing.truncate(most);
    Ok(missing)
}
