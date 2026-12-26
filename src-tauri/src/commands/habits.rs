//! The tabs of the player page: numbers per hero and per item, and whom the
//! player meets again.

use crate::commands::{matches, player as profile};
use crate::error::CmdResult;
use crate::state::AppState;
use dcmm_core::habits::{self, HeroNumbers, ItemRecord, Met, Season, Which};
use dcmm_core::matches::ShopItem;
use dcmm_core::player::{self, FoundPlayer};
use dcmm_core::util;
use serde::Serialize;
use std::time::Duration;
use tauri::State;

/// The API itself keeps these answers for an hour.
const TTL: Duration = Duration::from_secs(10 * 60);
const NAMES_TTL: Duration = Duration::from_secs(30 * 60);
const SEASONS_TTL: Duration = Duration::from_secs(6 * 60 * 60);
/// People listed on each side.
const PEOPLE: usize = 20;

/// The ranked seasons there have been, the newest first.
#[tauri::command]
pub async fn player_seasons(state: State<'_, AppState>) -> CmdResult<Vec<Season>> {
    let seasons = habits::parse_seasons(&*state.http.json(&habits::seasons_url(), SEASONS_TTL).await?, util::now_unix());
    log::info!("player page: {} ranked season(s)", seasons.len());
    Ok(seasons)
}

/// Damage, accuracy and awards per hero, in the matches that count.
#[tauri::command]
pub async fn player_heroes(state: State<'_, AppState>, which: Which) -> CmdResult<Vec<HeroNumbers>> {
    let id = profile::connected_account(&state)?;
    let heroes = habits::parse_heroes(&*state.http.json(&habits::heroes_url(id, &which), TTL).await?);
    log::info!("player page: numbers for {} hero(es) of account {}", heroes.len(), player::masked(id));
    Ok(heroes)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemsView {
    items: Vec<ItemRecord>,
    /// The shop's entries of these items.
    shop: Vec<ShopItem>,
}

/// How the matches with each item went, on one hero or all.
#[tauri::command]
pub async fn player_items(state: State<'_, AppState>, which: Which, hero: Option<u32>) -> CmdResult<ItemsView> {
    let id = profile::connected_account(&state)?;
    let url = habits::items_url(id, &which, hero);
    let (answer, shop) = futures_util::join!(state.http.json(&url, TTL), matches::shop(&state));
    let mut shop = shop?;
    let items = habits::parse_items(&*answer?, &shop);
    shop.retain(|s| items.iter().any(|i| i.item == s.id));
    log::info!("player page: {} item(s) of account {}", items.len(), player::masked(id));
    Ok(ItemsView { items, shop })
}

/// Somebody the player met more than once.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Person {
    #[serde(flatten)]
    met: Met,
    /// `None` when Steam shows none.
    name: Option<String>,
    avatar: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeopleView {
    mates: Vec<Person>,
    opponents: Vec<Person>,
}

fn named(met: Vec<Met>, names: &[FoundPlayer]) -> Vec<Person> {
    met.into_iter()
        .map(|m| {
            let who = names.iter().find(|p| p.account_id == m.account_id);
            Person { met: m, name: who.map(|p| p.name.clone()), avatar: who.and_then(|p| p.avatar.clone()) }
        })
        .collect()
}

/// The players most often on the same team and on the other one. `friends`
/// counts only matches played together with Steam friends.
#[tauri::command]
pub async fn player_people(state: State<'_, AppState>, which: Which, friends: bool) -> CmdResult<PeopleView> {
    let id = profile::connected_account(&state)?;
    let (mates_url, opponents_url) = (habits::mates_url(id, &which, friends), habits::opponents_url(id, &which));
    let (mates, opponents) = futures_util::join!(state.http.json(&mates_url, TTL), state.http.json(&opponents_url, TTL));
    let mates = habits::met(&*mates?, "mate_id", id, 2, PEOPLE);
    let opponents = habits::met(&*opponents?, "enemy_id", id, 2, PEOPLE);
    let mut ids: Vec<u32> = mates.iter().chain(&opponents).map(|m| m.account_id).collect();
    ids.sort_unstable();
    ids.dedup();
    let names = if ids.is_empty() {
        Vec::new()
    } else {
        let list = ids.iter().map(u32::to_string).collect::<Vec<_>>().join(",");
        match state.http.json(&player::steam_profiles_url(&list), NAMES_TTL).await {
            Ok(json) => player::parse_players(&json),
            Err(e) => {
                log::warn!("player page: shown without names: {}", e.message);
                Vec::new()
            }
        }
    };
    log::info!("player page: {} teammate(s), {} opponent(s), {} name(s) of account {}", mates.len(), opponents.len(), names.len(), player::masked(id));
    Ok(PeopleView { mates: named(mates, &names), opponents: named(opponents, &names) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn people_without_a_name_stay_in_the_list() {
        let met = vec![Met { account_id: 5, matches: 9, wins: 4 }, Met { account_id: 6, matches: 3, wins: 3 }];
        let names = [FoundPlayer { account_id: 6, name: "Six".into(), avatar: Some("https://avatars.steamstatic.com/a.jpg".into()), recent_matches: 0 }];
        let json = serde_json::to_value(named(met, &names)).unwrap();
        assert_eq!(json[0], serde_json::json!({ "accountId": 5, "matches": 9, "wins": 4, "name": null, "avatar": null }));
        assert_eq!((json[1]["name"].as_str(), json[1]["accountId"].as_u64()), (Some("Six"), Some(6)));
    }
}
