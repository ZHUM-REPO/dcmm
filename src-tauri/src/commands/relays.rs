//! The Server Picker: where Deadlock may look for servers.

use super::player::connected_account;
use crate::error::{CmdError, CmdResult};
use crate::services::firewall::{self, Refused};
use crate::state::{lock, running_game_of, AppState};
use dcmm_core::relays::{self, Block, Location, Plan, Region, Relays, Rule};
use dcmm_core::{player, util};
use futures_util::StreamExt;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::time::Duration;
use tauri::{AppHandle, Emitter as _, Manager as _, State};

/// Valve changes its list every few weeks.
const FRESH_S: i64 = 6 * 3600;
const PLAYED_TTL: Duration = Duration::from_secs(60 * 60);
/// How far back "where you played" looks.
const PLAYED_S: i64 = 92 * 24 * 3600;
/// A ping that has come back, one event per place.
const EVENT_PING: &str = "relays://ping";
/// Pings at once, relays asked per place, and tries per relay.
const PINGS_AT_ONCE: usize = 12;
const RELAYS_ASKED: usize = 3;
const PING_TRIES: usize = 2;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    code: String,
    name: String,
    region: Region,
    relays: usize,
    block: Block,
}

/// The page's state, read anew every time it is asked for.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Places {
    /// Whether this PC has the firewall DCMM can set.
    supported: bool,
    places: Vec<Place>,
    /// When Valve's list was fetched (seconds since 1970).
    fetched: i64,
    /// Why the list is the kept one although a new one was asked for.
    old_because: Option<String>,
    /// Networks Windows' firewall is off for.
    firewall_off: Vec<&'static str>,
    /// Deadlock's program, which the blocks are for.
    program: Option<String>,
    /// Deadlock runs right now.
    running: bool,
    /// Blocks of DCMM's for places that Valve does not list any more.
    left_over: usize,
}

fn list_file(state: &AppState) -> PathBuf {
    state.data_dir.join("cache").join("relays.json")
}

fn kept_list(state: &AppState) -> Option<Relays> {
    util::read_json::<Relays>(&list_file(state)).unwrap_or_else(|e| {
        log::warn!("relays: the kept list could not be read: {e}");
        None
    })
}

/// Valve's list: the kept one while it is fresh, or while Valve cannot be
/// asked (then with the reason).
async fn list(state: &AppState, refresh: bool) -> CmdResult<(Relays, Option<String>)> {
    let kept = kept_list(state);
    let now = util::now_unix();
    let kept = match kept {
        Some(list) if !refresh && (0..FRESH_S).contains(&(now - list.fetched)) => return Ok((list, None)),
        other => other,
    };
    let mut problem = String::new();
    for app in relays::APPS {
        let found = match state.http.json_once(&relays::list_url(app)).await {
            Ok(json) => relays::parse(&json, now).map_err(|e| e.to_string()),
            Err(e) => Err(e.message),
        };
        match found {
            Ok(list) => {
                log::info!("relays: {} place(s) in the list of app {app}, revision {}", list.locations.len(), list.revision);
                if let Err(e) = util::write_json(&list_file(state), &list) {
                    log::warn!("relays: the list could not be kept: {e}");
                }
                return Ok((list, None));
            }
            Err(e) => {
                log::warn!("relays: no list for app {app}: {e}");
                problem = e;
            }
        }
    }
    kept.map(|list| (list, Some(problem.clone()))).ok_or_else(|| CmdError::new("network", problem))
}

/// Deadlock's program and whether it runs.
fn game(app: &AppHandle) -> (Option<String>, bool) {
    let state = app.state::<AppState>();
    let mut m = lock(&state.manager);
    let program = m.game().ok().and_then(|game| game.program()).map(|p| p.display().to_string());
    (program, running_game_of(&mut m).is_some())
}

/// Reads the rules and the game; blocks for a moment.
fn look(app: &AppHandle, list: &Relays, old_because: Option<String>) -> Places {
    let rules = firewall::rules();
    let (program, running) = game(app);
    let at = program.as_deref().unwrap_or_default();
    let place = |l: &Location| Place { code: l.code.clone(), name: l.name.clone(), region: l.region, relays: l.relays.len(), block: relays::block_of(l, &rules, at) };
    let gone = |rule: &&Rule| rule.active && !rule.blockers && !list.locations.iter().any(|l| l.code == rule.code);
    Places {
        supported: firewall::SUPPORTED,
        places: list.locations.iter().map(place).collect(),
        fetched: list.fetched,
        old_because,
        firewall_off: firewall::off(),
        program,
        running,
        left_over: rules.iter().filter(gone).count(),
    }
}

async fn looked(app: AppHandle, list: Relays, old_because: Option<String>) -> CmdResult<Places> {
    tauri::async_runtime::spawn_blocking(move || look(&app, &list, old_because)).await.map_err(CmdError::internal)
}

/// Every place, and how it stands. `refresh` asks Valve again.
#[tauri::command]
pub async fn relay_places(app: AppHandle, state: State<'_, AppState>, refresh: bool) -> CmdResult<Places> {
    let (list, old_because) = list(&state, refresh).await?;
    looked(app, list, old_because).await
}

/// Blocks these places for Deadlock and opens all others. Windows asks the
/// player for permission; the code of the error is `said_no` after a No.
#[tauri::command]
pub async fn relay_apply(app: AppHandle, state: State<'_, AppState>, blocked: Vec<String>, take_over: bool) -> CmdResult<Places> {
    if !firewall::SUPPORTED {
        return Err(CmdError::invalid("The Server Picker sets Windows' firewall, which this PC does not have."));
    }
    let list = kept_list(&state).ok_or_else(|| CmdError::invalid("Valve's list of places is not there yet."))?;
    let wanted: BTreeSet<String> = blocked.into_iter().collect();
    let dir = state.data_dir.join("cache");
    let window = window_of(&app);
    let work = move || {
        let (program, _) = game(&app);
        let program = program.ok_or_else(|| CmdError::invalid("Deadlock's program (deadlock.exe) was not found, so there is nothing to set a block for."))?;
        let plan = Plan::new(&list, &firewall::rules(), &program, &wanted, take_over)?;
        let Some(plan) = plan else {
            log::info!("relays: everything is as wanted already");
            return Ok(look(&app, &list, None));
        };
        match firewall::change(&plan, &dir, window) {
            Err(Refused::SaidNo) => return Err(CmdError::new("said_no", "Nothing was changed: Windows was told No.")),
            // What did work counts all the same: the page shows what is there now.
            Err(Refused::Failed(why)) if !settled(&list, &program, &wanted) => return Err(CmdError::new("firewall", format!("The blocks could not be set: {why}."))),
            Err(Refused::Failed(_)) | Ok(()) => {}
        }
        if !settled(&list, &program, &wanted) {
            log::error!("relays: the rules are not as planned: {:?}", firewall::rules().iter().map(|r| (&r.code, r.active, r.blockers)).collect::<Vec<_>>());
            return Err(CmdError::new("firewall", "Windows took the change but did not carry all of it out. Restart the PC and try again."));
        }
        log::info!("relays: {} place(s) are blocked for {program}: {}", wanted.len(), wanted.iter().cloned().collect::<Vec<_>>().join(" "));
        Ok(look(&app, &list, None))
    };
    tauri::async_runtime::spawn_blocking(work).await.map_err(CmdError::internal)?
}

/// Whether the rules are as wanted; Windows can take a moment to write them.
fn settled(list: &Relays, program: &str, wanted: &BTreeSet<String>) -> bool {
    for turn in 0..10 {
        if turn > 0 {
            std::thread::sleep(Duration::from_millis(300));
        }
        let rules = firewall::rules();
        let blocked = |l: &&Location| matches!(relays::block_of(l, &rules, program), Block::Dcmm | Block::Blocker);
        let right = list.locations.iter().all(|l| blocked(&l) == wanted.contains(&l.code));
        if right && rules.iter().all(|r| !r.active || wanted.contains(&r.code)) {
            return true;
        }
    }
    false
}

/// DCMM's window, so that Windows' question comes up in front of it.
#[cfg(windows)]
fn window_of(app: &AppHandle) -> isize {
    app.get_webview_window(crate::MAIN_WINDOW).and_then(|w| w.hwnd().ok()).map_or(0, |h| h.0 as isize)
}

#[cfg(not(windows))]
fn window_of(_: &AppHandle) -> isize {
    0
}

#[derive(Debug, Clone, Serialize)]
struct Ping {
    code: String,
    /// Milliseconds; `None`: no answer.
    ms: Option<u32>,
}

/// The best of a few tries.
#[cfg(windows)]
fn measure(place: &Location) -> Option<u32> {
    use std::net::IpAddr;
    let relays = place.relays.iter().filter_map(|ip| if let IpAddr::V4(ip) = ip { Some(*ip) } else { None });
    let mut best = None;
    for ip in relays.take(RELAYS_ASKED) {
        for _ in 0..PING_TRIES {
            let ms = crate::services::windows::ping(ip, Duration::from_millis(900));
            best = match (best, ms) {
                (Some(best), Some(ms)) => Some(std::cmp::min::<u32>(best, ms)),
                (best, ms) => best.or(ms),
            };
            if ms.is_none() {
                break;
            }
        }
    }
    best
}

#[cfg(not(windows))]
fn measure(place: &Location) -> Option<u32> {
    log::trace!("relays: no ping to {} here ({RELAYS_ASKED} relays, {PING_TRIES} tries)", place.code);
    None
}

/// Measures the way to every place. Each result comes as an event; the
/// command ends with the last one.
#[tauri::command]
pub async fn relay_ping(app: AppHandle, state: State<'_, AppState>) -> CmdResult<()> {
    let Some(list) = kept_list(&state) else {
        return Ok(());
    };
    let count = list.locations.len();
    let answers: Vec<bool> = futures_util::stream::iter(list.locations)
        .map(|place| {
            let app = app.clone();
            async move {
                let code = place.code.clone();
                let ms = tauri::async_runtime::spawn_blocking(move || measure(&place)).await.unwrap_or(None);
                if let Err(e) = app.emit(EVENT_PING, &Ping { code, ms }) {
                    log::warn!("relays: a ping could not be shown: {e}");
                }
                ms.is_some()
            }
        })
        .buffer_unordered(PINGS_AT_ONCE)
        .collect()
        .await;
    log::info!("relays: {} of {count} place(s) answered a ping", answers.iter().filter(|a| **a).count());
    Ok(())
}

/// How many matches of the last three months the connected player had in each
/// place, by code. Empty without a connected account.
#[tauri::command]
pub async fn relay_played(state: State<'_, AppState>) -> CmdResult<BTreeMap<String, u64>> {
    let (Ok(account), Some(list)) = (connected_account(&state), kept_list(&state)) else {
        return Ok(BTreeMap::new());
    };
    let answer = state.http.json(&player::region_url(account), PLAYED_TTL).await?;
    let found = relays::played(&answer, &list, util::now_unix() - PLAYED_S);
    log::info!("relays: matches of the last three months in {} place(s)", found.len());
    Ok(found)
}
