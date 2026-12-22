//! The player profile: connecting a Steam account and what the Deadlock API
//! knows about it.

use crate::error::{CmdError, CmdResult};
use crate::services::steam_login;
use crate::state::AppState;
use dcmm_core::player::{self, ConnectedBy, FoundPlayer, LocalAccount, Match, MatchKind, Player, PlayerQuery, RankBadge, Record};
use dcmm_core::util;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, Manager as _, State};
use tauri_plugin_opener::OpenerExt;

const PROFILE_TTL: Duration = Duration::from_secs(10 * 60);
const HISTORY_TTL: Duration = Duration::from_secs(5 * 60);
/// The newest matches sent to the interface; the records count all of them.
const MATCHES_SHOWN: usize = 100;

fn player_file(state: &AppState) -> PathBuf {
    state.data_dir.join("store").join("player.json")
}

fn read_player(file: &Path) -> Option<Player> {
    match util::read_json::<Player>(file) {
        Ok(player) => player,
        Err(e) => {
            log::warn!("the connected Steam account could not be read: {e}");
            None
        }
    }
}

/// The connected account, if there is one.
#[tauri::command]
pub fn player_get(state: State<'_, AppState>) -> Option<Player> {
    read_player(&player_file(&state))
}

/// The accounts Steam remembers on this PC.
#[tauri::command]
pub async fn player_accounts(state: State<'_, AppState>) -> CmdResult<Vec<LocalAccount>> {
    let root = state.run(|m| Ok(m.game_status().steam_path)).await?;
    let found = root.map(|root| player::local_accounts(Path::new(&root))).unwrap_or_default();
    log::info!("{} Steam account(s) found on this PC", found.len());
    Ok(found)
}

/// Finds players by name, id or profile link.
#[tauri::command]
pub async fn player_search(state: State<'_, AppState>, query: String) -> CmdResult<Vec<FoundPlayer>> {
    let url = match player::parse_query(&query) {
        None => return Err(CmdError::invalid("Type a name, a Steam ID or a link to a Steam profile.")),
        Some(PlayerQuery::Account(id)) => player::steam_profile_url(id),
        Some(PlayerQuery::Name(name)) => player::search_url(&name),
    };
    let json = state.http.json(&url, PROFILE_TTL).await?;
    Ok(player::parse_players(&json))
}

/// Remembers an account, with the name and picture Steam shows for it.
/// `known_as` is used while the Deadlock API does not know the account.
async fn connect(state: &AppState, account_id: u32, by: ConnectedBy, known_as: Option<String>) -> CmdResult<Player> {
    let found = match state.http.json(&player::steam_profile_url(account_id), PROFILE_TTL).await {
        Ok(json) => player::parse_players(&json).into_iter().find(|p| p.account_id == account_id),
        Err(e) => {
            log::warn!("the name of the Steam account could not be loaded: {}", e.message);
            None
        }
    };
    let (name, avatar) = match found {
        Some(p) => (p.name, p.avatar),
        None => (known_as.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "Steam account".into()), None),
    };
    let player = Player { account_id, name, avatar, connected_by: by, connected_at: util::now_unix() };
    util::write_json(&player_file(state), &player)?;
    log::info!("Steam account {} connected ({by:?})", player::masked(account_id));
    Ok(player)
}

/// Signs in on Steam's own page and connects the account Steam names.
#[tauri::command]
pub async fn player_sign_in(app: AppHandle, state: State<'_, AppState>) -> CmdResult<Player> {
    let opener = app.clone();
    let account_id = steam_login::sign_in(&state.steam_login, state.http.clone(), move |url| {
        opener
            .opener()
            .open_url(url, None::<&str>)
            .map_err(|e| CmdError::new("launch", format!("your browser could not be opened: {e}")))
    })
    .await?;
    let player = connect(&state, account_id, ConnectedBy::SignIn, None).await?;
    // The browser is in front now; the profile is in DCMM.
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    Ok(player)
}

#[tauri::command]
pub fn player_sign_in_cancel(state: State<'_, AppState>) {
    state.steam_login.cancel();
}

/// Connects an account picked from this PC's accounts or from a search.
#[tauri::command]
pub async fn player_connect(state: State<'_, AppState>, account_id: u32, name: Option<String>, from_this_pc: bool) -> CmdResult<Player> {
    let by = if from_this_pc { ConnectedBy::ThisPc } else { ConnectedBy::Search };
    connect(&state, account_id, by, name).await
}

#[tauri::command]
pub fn player_disconnect(state: State<'_, AppState>) -> CmdResult<()> {
    util::remove_file_if_exists(&player_file(&state))?;
    log::info!("the Steam account was disconnected");
    Ok(())
}

/// The record of each kind of match and of all of them together.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Records {
    all: Record,
    standard: Record,
    ranked: Record,
    street_brawl: Record,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlayerOverview {
    player: Player,
    rank: Option<RankBadge>,
    records: Records,
    /// The newest matches, newest first.
    matches: Vec<Match>,
    /// Start of the oldest match that is known.
    since: Option<i64>,
    /// Matches started per day of the last 13 weeks, oldest day first, in
    /// the PC's time zone; the last one is today.
    activity: Vec<u32>,
    /// What could not be loaded.
    notes: Vec<String>,
}

const ACTIVITY_DAYS: i64 = 91;

fn day_of(unix: i64) -> i64 {
    (unix + util::local_offset_seconds(unix)).div_euclid(86_400)
}

/// Matches per day of the `ACTIVITY_DAYS` days up to `now`.
fn activity(matches: &[Match], now: i64) -> Vec<u32> {
    let mut days = vec![0u32; ACTIVITY_DAYS as usize];
    let first = day_of(now) - ACTIVITY_DAYS + 1;
    for m in matches {
        let at = day_of(m.start) - first;
        if (0..ACTIVITY_DAYS).contains(&at) {
            days[at as usize] += 1;
        }
    }
    days
}

fn records(matches: &[Match]) -> Records {
    let of = |kind: MatchKind| player::record(matches.iter().filter(move |m| m.kind == kind));
    Records { all: player::record(matches), standard: of(MatchKind::Standard), ranked: of(MatchKind::Ranked), street_brawl: of(MatchKind::StreetBrawl) }
}

/// Everything the profile page shows about the connected account.
#[tauri::command]
pub async fn player_overview(state: State<'_, AppState>, refresh: bool) -> CmdResult<PlayerOverview> {
    let file = player_file(&state);
    let mut connected = read_player(&file).ok_or_else(|| CmdError::invalid("no Steam account is connected"))?;
    let id = connected.account_id;
    let ttl = |usual: Duration| if refresh { Duration::from_secs(20) } else { usual };
    let (profile_url, rank_url, ranks_url, matches_url) = (player::steam_profile_url(id), player::rank_url(id), player::ranks_url(), player::matches_url(id));
    let (profile, rank, ranks, history) = futures_util::join!(
        state.http.json(&profile_url, ttl(PROFILE_TTL)),
        state.http.json(&rank_url, ttl(PROFILE_TTL)),
        state.http.json(&ranks_url, Duration::from_secs(24 * 3600)),
        state.http.json(&matches_url, ttl(HISTORY_TTL)),
    );
    // Without the matches there is nothing to show.
    let matches = player::parse_matches(&*history?);
    let mut notes = Vec::new();
    match profile {
        Ok(json) => {
            if let Some(p) = player::parse_players(&json).into_iter().find(|p| p.account_id == id) {
                if p.name != connected.name || p.avatar != connected.avatar {
                    connected.name = p.name;
                    connected.avatar = p.avatar;
                    util::write_json(&file, &connected)?;
                }
            }
        }
        Err(e) => notes.push(format!("The name and picture could not be refreshed: {}", e.message)),
    }
    let rank = match (rank, ranks) {
        (Ok(rank), Ok(ranks)) => {
            let badge = rank.get("badge").and_then(serde_json::Value::as_u64).unwrap_or(0);
            player::rank_badge(&ranks, u32::try_from(badge).unwrap_or(0))
        }
        (Err(e), _) | (_, Err(e)) => {
            notes.push(format!("The rank could not be loaded: {}", e.message));
            None
        }
    };
    log::info!("player profile: {} match(es) of account {}", matches.len(), player::masked(id));
    Ok(PlayerOverview {
        player: connected,
        rank,
        records: records(&matches),
        since: matches.last().map(|m| m.start),
        activity: activity(&matches, util::now_unix()),
        matches: matches.into_iter().take(MATCHES_SHOWN).collect(),
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn played(start: i64, kind: MatchKind) -> Match {
        Match { id: start as u64, start, duration_s: 60, hero_id: 1, kind, won: true, kills: 1, deaths: 1, assists: 1, souls: 1, last_hits: 1, denies: 0, hero_level: 1, badge: None }
    }

    #[test]
    fn activity_counts_the_last_thirteen_weeks_by_day() {
        let now = 1_797_982_000;
        let matches = [played(now - 60, MatchKind::Standard), played(now - 120, MatchKind::Ranked), played(now - 90 * 86_400, MatchKind::Standard), played(now - 200 * 86_400, MatchKind::Standard)];
        let days = activity(&matches, now);
        assert_eq!(days.len(), 91);
        assert_eq!(days.iter().sum::<u32>(), 3, "the oldest match is outside");
        assert_eq!(days[0], 1);
        assert!(days[89] + days[90] == 2);
    }

    #[test]
    fn each_kind_of_match_has_its_own_record() {
        let r = records(&[played(3, MatchKind::Ranked), played(2, MatchKind::StreetBrawl), played(1, MatchKind::Standard), played(0, MatchKind::Standard)]);
        assert_eq!((r.all.matches, r.standard.matches, r.ranked.matches, r.street_brawl.matches), (4, 2, 1, 1));
    }

    #[test]
    fn a_connected_account_is_read_back_and_a_broken_file_is_not_fatal() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("player.json");
        assert_eq!(read_player(&file), None);
        let p = Player { account_id: 5, name: "Someone".into(), avatar: None, connected_by: ConnectedBy::SignIn, connected_at: 1 };
        util::write_json(&file, &p).unwrap();
        assert_eq!(read_player(&file), Some(p));
        std::fs::write(&file, "{").unwrap();
        assert_eq!(read_player(&file), None);
    }
}
