//! What a player tends to do, as the community Deadlock API counts it: the
//! numbers per hero that a match history lacks, how matches with an item
//! ended, and whom the player meets again.

use crate::deadlock_api::API_BASE;
use crate::matches::ShopItem;
use crate::player::MatchKind;
use serde::Serialize;
use serde_json::Value;
use std::cmp::Reverse;
use std::collections::HashSet;

/// The part of an address that picks a kind of match, or all of them.
/// Without it the API leaves Street Brawl out.
fn of_kind(kind: Option<MatchKind>) -> &'static str {
    match kind {
        None => "game_mode=normal,street_brawl&match_mode=unranked,ranked",
        Some(MatchKind::Standard) => "game_mode=normal&match_mode=unranked",
        Some(MatchKind::Ranked) => "game_mode=normal&match_mode=ranked",
        Some(MatchKind::StreetBrawl) => "game_mode=street_brawl&match_mode=unranked,ranked",
    }
}

pub fn heroes_url(account_id: u32, kind: Option<MatchKind>) -> String {
    format!("{API_BASE}/v1/players/hero-stats?account_ids={account_id}&{}", of_kind(kind))
}

/// From the first match on: left alone, the API counts the last 30 days.
pub fn items_url(account_id: u32, kind: Option<MatchKind>, hero: Option<u32>) -> String {
    let hero = hero.map_or_else(String::new, |h| format!("&hero_ids={h}"));
    format!("{API_BASE}/v1/analytics/item-stats?account_ids={account_id}&min_matches=1&min_unix_timestamp=0&{}{hero}", of_kind(kind))
}

/// Who was on the player's team, at least twice; `friends` counts only the
/// matches with Steam friends.
pub fn mates_url(account_id: u32, kind: Option<MatchKind>, friends: bool) -> String {
    let friends = if friends { "&same_party=true" } else { "" };
    format!("{API_BASE}/v1/players/{account_id}/mate-stats?min_matches_played=2&{}{friends}", of_kind(kind))
}

pub fn opponents_url(account_id: u32, kind: Option<MatchKind>) -> String {
    format!("{API_BASE}/v1/players/{account_id}/enemy-stats?min_matches_played=2&{}", of_kind(kind))
}

/// What the match history does not say about a player's matches on a hero.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeroNumbers {
    pub hero_id: u32,
    /// Matches these numbers come from.
    pub matches: u32,
    pub damage_per_min: f64,
    pub objective_damage_per_min: f64,
    /// Shares from 0 to 1.
    pub accuracy: f64,
    pub headshots: f64,
    /// Matches as the most valuable player, out of `rated`.
    pub mvp: u32,
    pub rated: u32,
}

pub fn parse_heroes(v: &Value) -> Vec<HeroNumbers> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|h| {
            let int = |k: &str| h.get(k).and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok());
            let real = |k: &str| h.get(k).and_then(Value::as_f64).filter(|n| n.is_finite() && *n >= 0.0).unwrap_or(0.0);
            Some(HeroNumbers {
                hero_id: int("hero_id")?,
                matches: int("matches_played").filter(|n| *n > 0)?,
                damage_per_min: real("damage_per_min"),
                objective_damage_per_min: real("obj_damage_per_min"),
                accuracy: real("accuracy").min(1.0),
                headshots: real("crit_shot_rate").min(1.0),
                mvp: h.get("mvp_rank_counts").and_then(|c| c.get(0)).and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).unwrap_or(0),
                rated: int("mvp_rated_matches").unwrap_or(0),
            })
        })
        .collect()
}

/// How the matches went in which the player bought an item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemRecord {
    pub item: u32,
    pub matches: u32,
    pub wins: u32,
    /// Seconds into the match, on average.
    pub bought_at: u32,
}

/// Items of the shop only, most bought first.
pub fn parse_items(v: &Value, shop: &[ShopItem]) -> Vec<ItemRecord> {
    let known: HashSet<u32> = shop.iter().map(|i| i.id).collect();
    let mut out: Vec<ItemRecord> = v
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|i| {
            let int = |k: &str| i.get(k).and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok());
            let matches = int("matches").filter(|n| *n > 0)?;
            Some(ItemRecord {
                item: int("item_id").filter(|id| known.contains(id))?,
                matches,
                wins: int("wins")?.min(matches),
                bought_at: i.get("avg_buy_time_s").and_then(Value::as_f64).unwrap_or(0.0).clamp(0.0, 1e6) as u32,
            })
        })
        .collect();
    out.sort_by_key(|i| (Reverse((i.matches, i.wins)), i.item));
    out
}

/// Another player and the matches both were in. `wins` are the player's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Met {
    pub account_id: u32,
    pub matches: u32,
    pub wins: u32,
}

/// The players met most often, at least `least` times. `who` is the key of
/// the other player: `mate_id` or `enemy_id`.
pub fn met(v: &Value, who: &str, me: u32, least: u32, limit: usize) -> Vec<Met> {
    let mut out: Vec<Met> = v
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let int = |k: &str| m.get(k).and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok());
            let matches = int("matches_played")?;
            Some(Met { account_id: int(who)?, matches, wins: int("wins")?.min(matches) })
        })
        .filter(|m| m.account_id != me && m.account_id != 0 && m.matches >= least)
        .collect();
    out.sort_by_key(|m| (Reverse((m.matches, m.wins)), m.account_id));
    out.truncate(limit);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::matches::Slot;
    use serde_json::json;

    #[test]
    fn addresses_name_the_kind_of_match() {
        assert_eq!(heroes_url(7, Some(MatchKind::Ranked)), format!("{API_BASE}/v1/players/hero-stats?account_ids=7&game_mode=normal&match_mode=ranked"));
        let all = items_url(7, None, None);
        assert!(all.contains("min_unix_timestamp=0") && all.contains("game_mode=normal,street_brawl") && !all.contains("hero_ids"), "{all}");
        assert!(items_url(7, Some(MatchKind::StreetBrawl), Some(13)).ends_with("game_mode=street_brawl&match_mode=unranked,ranked&hero_ids=13"));
        assert!(mates_url(7, Some(MatchKind::Standard), true).ends_with("game_mode=normal&match_mode=unranked&same_party=true"));
        assert!(!mates_url(7, None, false).contains("same_party") && opponents_url(7, None).contains("/v1/players/7/enemy-stats?"));
    }

    #[test]
    fn hero_numbers_are_read_and_empty_rows_left_out() {
        let v = json!([
            { "hero_id": 13, "matches_played": 4, "damage_per_min": 812.5, "obj_damage_per_min": 90.0, "accuracy": 0.51, "crit_shot_rate": 0.12, "mvp_rank_counts": [2, 1, 0], "mvp_rated_matches": 3 },
            { "hero_id": 14, "matches_played": 0, "damage_per_min": null },
            { "hero_id": 15, "matches_played": 1, "damage_per_min": null, "accuracy": 7.0 },
            { "matches_played": 1 },
        ]);
        let heroes = parse_heroes(&v);
        assert_eq!(heroes.iter().map(|h| h.hero_id).collect::<Vec<_>>(), [13, 15]);
        assert_eq!((heroes[0].mvp, heroes[0].rated, heroes[0].matches), (2, 3, 4));
        assert_eq!((heroes[1].damage_per_min, heroes[1].accuracy, heroes[1].rated), (0.0, 1.0, 0));
        assert!(parse_heroes(&json!({ "error": "x" })).is_empty());
    }

    #[test]
    fn items_of_the_shop_are_kept_most_bought_first() {
        let item = |id: u32| ShopItem { id, name: format!("Item {id}"), image: None, slot: Slot::Weapon, tier: 1, cost: 800 };
        let v = json!([
            { "item_id": 1, "wins": 1, "losses": 1, "matches": 2, "avg_buy_time_s": 61.9 },
            { "item_id": 2, "wins": 5, "losses": 4, "matches": 9, "avg_buy_time_s": 1200.0 },
            { "item_id": 99, "wins": 9, "losses": 0, "matches": 9 },
            { "item_id": 3, "wins": 0, "matches": 0 },
        ]);
        let items = parse_items(&v, &[item(1), item(2), item(3)]);
        assert_eq!(items, [ItemRecord { item: 2, matches: 9, wins: 5, bought_at: 1200 }, ItemRecord { item: 1, matches: 2, wins: 1, bought_at: 61 }], "an item that is not in the shop (99) is left out");
    }

    #[test]
    fn people_are_sorted_by_how_often_they_were_met() {
        let v = json!([
            { "enemy_id": 5, "matches_played": 2, "wins": 0 },
            { "enemy_id": 6, "matches_played": 7, "wins": 3 },
            { "enemy_id": 9, "matches_played": 50, "wins": 3 },
            { "enemy_id": 0, "matches_played": 50, "wins": 3 },
            { "enemy_id": 7, "matches_played": 1, "wins": 1 },
            { "enemy_id": 8, "matches_played": 2, "wins": 2 },
        ]);
        let ids = |least, limit| met(&v, "enemy_id", 9, least, limit).iter().map(|m| m.account_id).collect::<Vec<_>>();
        assert_eq!(ids(2, 10), [6, 8, 5]);
        assert_eq!(ids(1, 2), [6, 8]);
        assert!(met(&v, "mate_id", 9, 1, 10).is_empty());
    }
}
