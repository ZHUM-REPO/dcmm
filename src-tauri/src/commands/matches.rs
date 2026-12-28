//! One match in detail, for the match window.

use crate::error::{CmdError, CmdResult};
use crate::services::match_data::{self, MatchData};
use crate::services::steam_account::{self, AccountState, SignedOut};
use crate::state::AppState;
use dcmm_core::matches::{self, MatchDetails, ShopItem};
use dcmm_core::player::{self, RankBadge};
use dcmm_core::util;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, State};

/// The shop changes with game updates: its list is asked for once a day.
const SHOP_FRESH_S: i64 = 24 * 3600;
const NAMES_TTL: Duration = Duration::from_secs(30 * 60);
const RANKS_TTL: Duration = Duration::from_secs(24 * 3600);
/// Matches kept ready while DCMM runs.
const KEPT: usize = 40;

/// A player's name and picture, as Steam shows them.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    account_id: u32,
    name: String,
    avatar: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchView {
    details: MatchDetails,
    /// The shop's items somebody bought in this match.
    items: Vec<ShopItem>,
    /// Whom Steam shows a name for.
    people: Vec<Person>,
    /// The average rank of both teams, where the match has one.
    ranks: [Option<RankBadge>; 2],
}

/// The matches looked at since DCMM started: a finished match stays as it is.
static SEEN: Mutex<Vec<MatchView>> = Mutex::new(Vec::new());

#[derive(Serialize, Deserialize)]
struct ShopFile {
    fetched_at: i64,
    items: Vec<ShopItem>,
}

/// The shop's items: from the kept list while it is fresh, or when the
/// Deadlock API cannot be asked.
pub(crate) async fn shop(state: &AppState) -> CmdResult<Vec<ShopItem>> {
    let file = state.data_dir.join("cache").join("shop-items.json");
    let kept = match util::read_json::<ShopFile>(&file) {
        Ok(kept) => kept.filter(|k| !k.items.is_empty()),
        Err(e) => {
            log::warn!("the kept list of shop items could not be read: {e}");
            None
        }
    };
    let now = util::now_unix();
    let kept = match kept {
        Some(k) if (0..SHOP_FRESH_S).contains(&(now - k.fetched_at)) => return Ok(k.items),
        other => other,
    };
    let fetched = state.http.json_once(&matches::items_url()).await.map(|v| matches::parse_items(&v));
    match (fetched, kept) {
        (Ok(items), _) if !items.is_empty() => {
            log::info!("shop items: {} loaded", items.len());
            if let Err(e) = util::write_json(&file, &ShopFile { fetched_at: now, items: items.clone() }) {
                log::warn!("the list of shop items could not be kept: {e}");
            }
            Ok(items)
        }
        (problem, Some(k)) => {
            log::warn!("shop items: using the list from {} hour(s) ago ({})", (now - k.fetched_at) / 3600, problem.err().map_or_else(|| "the new one is empty".to_string(), |e| e.message));
            Ok(k.items)
        }
        (Err(e), None) => Err(e),
        (Ok(_), None) => Err(CmdError::new("network", "The Deadlock API sent no shop items.")),
    }
}

fn seen(id: u64) -> Option<MatchView> {
    SEEN.lock().ok()?.iter().find(|m| m.details.id == id).cloned()
}

/// One match in detail. The code of the error is `not_found` when the
/// Deadlock API does not have the match.
#[tauri::command]
pub async fn match_details(state: State<'_, AppState>, id: u64) -> CmdResult<MatchView> {
    if let Some(view) = seen(id) {
        log::debug!("match {id}: shown again");
        return Ok(view);
    }
    let started = Instant::now();
    let details_url = matches::details_url(id);
    let (record, shop) = futures_util::join!(state.http.json_once(&details_url), shop(&state));
    let record = record?;
    // Without the shop the match is told without purchases.
    let (shop, complete) = match shop {
        Ok(items) => (items, true),
        Err(e) => {
            log::warn!("match {id}: told without purchases: {}", e.message);
            (Vec::new(), false)
        }
    };
    let details = matches::parse_details(&record, &shop).ok_or_else(|| CmdError::new("network", "The Deadlock API sent a match that could not be read."))?;
    drop(record);

    let bought: HashSet<u32> = details.players.iter().flat_map(|p| p.purchases.iter().map(|b| b.item)).collect();
    let items: Vec<ShopItem> = shop.into_iter().filter(|i| bought.contains(&i.id)).collect();
    let accounts: Vec<String> = details.players.iter().map(|p| p.account_id).filter(|a| *a > 0).map(|a| a.to_string()).collect();
    let (names_url, ranks_url) = (player::steam_profiles_url(&accounts.join(",")), player::ranks_url());
    let (names, ranks) = futures_util::join!(state.http.json(&names_url, NAMES_TTL), state.http.json(&ranks_url, RANKS_TTL));
    let people = match names {
        Ok(json) => player::parse_players(&json).into_iter().map(|p| Person { account_id: p.account_id, name: p.name, avatar: p.avatar }).collect(),
        Err(e) => {
            log::warn!("match {id}: shown without the players' names: {}", e.message);
            Vec::new()
        }
    };
    let ranks = match ranks {
        Ok(json) => details.badges.map(|badge| badge.and_then(|b| player::rank_badge(&json, b))),
        Err(e) => {
            log::warn!("match {id}: shown without ranks: {}", e.message);
            [None, None]
        }
    };
    log::info!(
        "match {id}: {} player(s), {} name(s), {} item(s), {} objective(s) in {} ms",
        details.players.len(),
        people.len(),
        items.len(),
        details.fallen.len(),
        started.elapsed().as_millis()
    );
    let view = MatchView { details, items, people, ranks };
    // Only a complete one is kept: the rest may work next time.
    if complete && !view.people.is_empty() {
        if let Ok(mut kept) = SEEN.lock() {
            if kept.len() >= KEPT {
                kept.remove(0);
            }
            kept.push(view.clone());
        }
    }
    Ok(view)
}

/// How many matches' keys were given on so far, for Settings.
#[tauri::command(async)]
pub fn match_data_state(state: State<'_, AppState>) -> MatchData {
    match_data::state(&state)
}

/// Looks for keys right now.
#[tauri::command]
pub async fn match_data_look(app: AppHandle) -> CmdResult<MatchData> {
    match_data::look(&app, "asked for in Settings").await
}

/// DCMM's own login to the player's Steam account.
#[tauri::command]
pub fn steam_account_state(state: State<'_, AppState>) -> AccountState {
    steam_account::state(&state)
}

/// Shows a QR code, and answers when it was allowed on the phone.
#[tauri::command]
pub async fn steam_account_sign_in(app: AppHandle) -> CmdResult<AccountState> {
    steam_account::sign_in(&app).await
}

#[tauri::command]
pub fn steam_account_cancel(state: State<'_, AppState>) {
    steam_account::cancel(&state);
}

/// Forgets the login, and has Steam end it.
#[tauri::command]
pub async fn steam_account_sign_out(app: AppHandle) -> CmdResult<SignedOut> {
    steam_account::sign_out(&app).await
}

