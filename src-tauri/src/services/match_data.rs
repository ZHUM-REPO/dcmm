//! Giving on the keys to the data of matches, when the player switched it on:
//! what Steam's download cache holds goes to deadlock-api.com, which reads the
//! matches with it, and it is asked for the matches that just ended. With the
//! player's own login (`steam_account`) their other matches follow. That is
//! done when DCMM opens, when Deadlock closes, and when the player wants it.

use crate::error::{CmdError, CmdResult};
use crate::services::steam_account;
use crate::state::{ask, lock, AppState};
use dcmm_core::deadlock_api::API_BASE;
use dcmm_core::match_keys::{self, MatchKey, Shared};
use dcmm_core::{util, Manager};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use tauri::{AppHandle, Manager as _};

/// How the service is told where a key comes from.
const FROM: &str = "DCMM";
const AT_ONCE: usize = 100;
/// Files written shortly before the last look may not have been complete.
const OVERLAP: Duration = Duration::from_secs(600);
/// Other things go first when DCMM opens, and after a game Steam needs a
/// moment until the account counts as free.
const A_LITTLE: Duration = Duration::from_secs(25);

/// What Settings shows.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchData {
    /// There is a download cache of Steam on this PC.
    cache: bool,
    total: u64,
    sent: Option<i64>,
    looked: Option<i64>,
}

fn file(state: &AppState) -> PathBuf {
    state.data_dir.join("store").join("shared-matches.json")
}

/// What was given on so far.
pub fn read(state: &AppState) -> Shared {
    read_file(&file(state))
}

fn read_file(file: &Path) -> Shared {
    let kept = util::read_json(file).unwrap_or_else(|e| {
        log::warn!("match data: what was given on so far could not be read ({e}); it starts anew");
        None
    });
    kept.unwrap_or_default()
}

fn cache_of(m: &mut Manager) -> Option<PathBuf> {
    m.steam_root().map(|steam| steam.join("appcache").join("httpcache")).filter(|dir| dir.is_dir())
}

/// How it stands. Waits for the library.
pub fn state(state: &AppState) -> MatchData {
    let shared = read(state);
    let cache = cache_of(&mut lock(&state.manager)).is_some();
    MatchData { cache, total: shared.total, sent: shared.sent, looked: shared.looked }
}

/// The same, for a task.
async fn now(app: &AppHandle) -> CmdResult<MatchData> {
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || state(&app.state::<AppState>())).await.map_err(CmdError::internal)
}

/// What the service made of some keys.
enum Answer {
    Taken,
    /// One of them does not open anything.
    Refused(String),
}

async fn send(state: &AppState, keys: &[MatchKey]) -> CmdResult<Answer> {
    #[derive(Serialize)]
    struct Sent<'a> {
        #[serde(flatten)]
        key: &'a MatchKey,
        username: &'static str,
    }
    let body: Vec<Sent> = keys.iter().map(|key| Sent { key, username: FROM }).collect();
    let (status, text) = state.http.post_json(&format!("{API_BASE}/v1/matches/salts"), &body).await?;
    match status {
        200..=299 => Ok(Answer::Taken),
        400 => Ok(Answer::Refused(text)),
        _ => Err(CmdError::new("network", format!("deadlock-api.com answered with HTTP {status}. DCMM tries again later."))),
    }
}

/// Asks the service for every match that ended since the game was started
/// last. One it does not know it looks for itself; that it has none yet is the
/// usual answer.
async fn ask_for_ended(state: &AppState, shared: &mut Shared) -> CmdResult<()> {
    let citadel = ask(&state.manager, |m| m.game().ok().map(|game| game.citadel())).await.flatten();
    let Some(citadel) = citadel else { return Ok(()) };
    let ended = tauri::async_runtime::spawn_blocking(move || match_keys::ended(&citadel)).await.map_err(CmdError::internal)?;
    for id in ended.into_iter().filter(|id| shared.is_news(*id)).collect::<Vec<_>>() {
        let status = state.http.ask(&format!("{API_BASE}/v1/matches/metadata?match_ids={id}")).await?;
        log::info!("match data: asked for match {id}, which ended: HTTP {status}");
        if status >= 500 || status == 429 {
            break;
        }
        shared.asked_for(id);
    }
    Ok(())
}

/// Looks for new keys and gives them on. Nothing happens while it is off.
pub async fn look(app: &AppHandle, why: &str) -> CmdResult<MatchData> {
    let state = app.state::<AppState>();
    if !state.run(|m| Ok(m.settings().share_matches && !m.settings().only_mods)).await? {
        return now(app).await;
    }
    // One look at a time: two would give on the same.
    let _turn = state.match_data.lock().await;
    let Some(cache) = ask(&state.manager, cache_of).await.flatten() else {
        log::info!("match data: Steam has no download cache here");
        return now(app).await;
    };
    let file = file(&state);
    let mut shared = read_file(&file);
    ask_for_ended(&state, &mut shared).await?;
    let started = util::now_unix();
    let since = shared.looked.and_then(|t| u64::try_from(t).ok()).map(|t| SystemTime::UNIX_EPOCH + Duration::from_secs(t) - OVERLAP);
    let found = tauri::async_runtime::spawn_blocking(move || match_keys::scan(&cache, since)).await.map_err(CmdError::internal)?;
    let fresh = shared.fresh(&found.keys);
    log::info!("match data: {why}; {} files of Steam's cache looked at, keys of {} match(es), {} new", found.files, found.keys.len(), fresh.len());
    give(&state, &file, &mut shared, &fresh).await?;
    // Only now: what could not be sent is found again on the next look.
    shared.looked = Some(started);
    util::write_json(&file, &shared)?;

    // What became of it is told beside the login.
    let own = steam_account::round(app, &mut shared).await;
    util::write_json(&file, &shared)?;
    match own {
        Ok(keys) => give(&state, &file, &mut shared, &keys).await?,
        Err(e) => log::info!("match data: own matches were not asked for: {}", e.message),
    }
    now(app).await
}

/// Sends keys, a package at a time, and notes each that arrived.
async fn give(state: &AppState, file: &Path, shared: &mut Shared, keys: &[MatchKey]) -> CmdResult<()> {
    let mut packages: Vec<&[MatchKey]> = keys.chunks(AT_ONCE).collect();
    while let Some(keys) = packages.pop() {
        match send(state, keys).await? {
            Answer::Taken => shared.done(keys, true, util::now_unix()),
            // All of a package is refused for one key that is wrong.
            Answer::Refused(_) if keys.len() > 1 => {
                packages.extend(keys.chunks(1));
                continue;
            }
            Answer::Refused(text) => {
                log::info!("match data: the key of match {} was refused: {}", keys[0].match_id, text.chars().take(200).collect::<String>());
                shared.done(keys, false, util::now_unix());
            }
        }
        util::write_json(file, shared)?;
    }
    Ok(())
}

/// In the background, a little later: a failure is only noted, and it is
/// tried again the next time.
pub fn look_soon(app: &AppHandle, why: &'static str) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(A_LITTLE).await;
        if let Err(e) = look(&app, why).await {
            log::warn!("match data: {}", e.message);
        }
    });
}
