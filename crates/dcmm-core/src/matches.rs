//! One match in detail: the scoreboard, how far ahead each team was, what
//! every player bought and when, and which objectives fell.
//!
//! The community Deadlock API publishes the record Valve keeps of a match,
//! once somebody has asked for it. It is a large document (about 600 KB);
//! this module takes out what the match window shows.

use crate::deadlock_api::API_BASE;
use crate::player::MatchKind;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};

/// The record of a match. `disable_steam`: the API may otherwise ask Steam
/// for a match it does not have, which it can do only a few times an hour
/// for everybody who asks it; without that it says "not found".
pub fn details_url(match_id: u64) -> String {
    format!("{API_BASE}/v1/matches/{match_id}/metadata?disable_steam=true")
}

/// Everything the shop sells or has sold.
pub fn items_url() -> String {
    format!("{API_BASE}/v1/assets/items/by-type/upgrade?language=english")
}

/// The three kinds of shop items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Slot {
    Weapon,
    Vitality,
    Spirit,
}

/// An item of the shop.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShopItem {
    pub id: u32,
    pub name: String,
    pub image: Option<String>,
    pub slot: Slot,
    pub tier: u8,
    /// Its price in souls.
    pub cost: u32,
}

/// Reads the shop's items. Entries without a name or a kind are left out.
pub fn parse_items(v: &Value) -> Vec<ShopItem> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let slot = match item.get("item_slot_type")?.as_str()? {
                "weapon" => Slot::Weapon,
                "vitality" => Slot::Vitality,
                "spirit" => Slot::Spirit,
                _ => return None,
            };
            let name = item.get("name")?.as_str()?.trim();
            if name.is_empty() {
                return None;
            }
            let picture = |key: &str| item.get(key).and_then(Value::as_str).filter(|url| url.starts_with("https://")).map(str::to_string);
            let number = |key: &str| item.get(key).and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).unwrap_or(0);
            Some(ShopItem {
                id: u32::try_from(item.get("id")?.as_u64()?).ok()?,
                name: name.chars().take(80).collect(),
                image: picture("shop_image_webp").or_else(|| picture("shop_image")),
                slot,
                tier: u8::try_from(number("item_tier")).unwrap_or(0),
                cost: number("cost"),
            })
        })
        .collect()
}

/// How a bought item left the player's hands before the match ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Gone {
    Sold,
    /// It became part of a bigger item.
    UsedUp,
}

/// Something a player bought. Times are seconds of the match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Purchase {
    pub item: u32,
    pub at: u32,
    /// When it was gone again, and why; `None`: kept to the end.
    pub until: Option<u32>,
    pub gone: Option<Gone>,
}

/// Souls (net worth) at a moment of the match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SoulsAt {
    pub at: u32,
    pub souls: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchPlayer {
    pub account_id: u32,
    pub hero_id: u32,
    /// 0 or 1.
    pub team: u8,
    pub level: u32,
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub souls: u32,
    pub last_hits: u32,
    pub denies: u32,
    /// Damage to heroes, and to objectives.
    pub hero_damage: u32,
    pub objective_damage: u32,
    pub healing: u32,
    pub damage_taken: u32,
    /// Share of shots that hit something, and of hero hits that were
    /// headshots; `None` without any.
    pub accuracy: Option<f64>,
    pub headshots: Option<f64>,
    /// Valve's ranking of the best players of the match: 1 is the MVP.
    pub mvp: Option<u32>,
    /// The second at which the player was gone for good.
    pub left_at: Option<u32>,
    /// What was bought in the shop, in order.
    pub purchases: Vec<Purchase>,
    pub curve: Vec<SoulsAt>,
}

/// Both teams' souls at a moment of the match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TeamSouls {
    pub at: u32,
    pub teams: [u32; 2],
}

/// The buildings of a team, as many as fell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Building {
    Guardian,
    Walker,
    BaseGuardian,
    Shrine,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Fallen {
    /// The team that lost it.
    pub team: u8,
    pub building: Building,
    pub at: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchDetails {
    pub id: u64,
    pub start: i64,
    pub duration_s: u32,
    /// `None` for a kind of match the profile does not list.
    pub kind: Option<MatchKind>,
    /// The team that won; `None` when nobody did (a draw, an aborted match).
    pub winner: Option<u8>,
    /// The average rank of each team, where the match has one.
    pub badges: [Option<u32>; 2],
    pub players: Vec<MatchPlayer>,
    pub souls: Vec<TeamSouls>,
    /// Buildings that fell, first one first.
    pub fallen: Vec<Fallen>,
    /// How often each team got the Mid Boss's Rejuvenator.
    pub rejuvenators: [u32; 2],
}

fn number(v: &Value, key: &str) -> u32 {
    v.get(key).and_then(Value::as_i64).unwrap_or(0).clamp(0, i64::from(u32::MAX)) as u32
}

fn team_of(v: &Value, key: &str) -> Option<u8> {
    match v.get(key)?.as_u64()? {
        0 => Some(0),
        1 => Some(1),
        _ => None,
    }
}

fn share(part: u32, rest: u32) -> Option<f64> {
    let whole = u64::from(part) + u64::from(rest);
    (whole > 0).then(|| f64::from(part) / whole as f64)
}

/// The most entries of each kind that are read: far more than a match has.
const MAX_PLAYERS: usize = 24;
const MAX_ENTRIES: usize = 600;

fn parse_player(p: &Value, shop: &HashSet<u32>) -> Option<MatchPlayer> {
    let samples: Vec<&Value> = p.get("stats").and_then(Value::as_array).into_iter().flatten().take(MAX_ENTRIES).collect();
    let mut curve: Vec<SoulsAt> = samples.iter().map(|s| SoulsAt { at: number(s, "time_stamp_s"), souls: number(s, "net_worth") }).collect();
    curve.sort_by_key(|s| s.at);
    curve.dedup_by_key(|s| s.at);
    // The samples count up: the last one holds the totals of the match.
    let last = samples.iter().max_by_key(|s| number(s, "time_stamp_s")).copied().unwrap_or(&Value::Null);
    let mut purchases: Vec<Purchase> = p
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_ENTRIES)
        // Abilities are in the same list: only the shop's items count here.
        .filter(|i| shop.contains(&number(i, "item_id")))
        .map(|i| {
            let until = Some(number(i, "sold_time_s")).filter(|t| *t > 0);
            Purchase { item: number(i, "item_id"), at: number(i, "game_time_s"), until, gone: until.map(|_| if number(i, "flags") & 1 == 1 { Gone::UsedUp } else { Gone::Sold }) }
        })
        .collect();
    purchases.sort_by_key(|b| b.at);
    Some(MatchPlayer {
        account_id: number(p, "account_id"),
        hero_id: number(p, "hero_id"),
        team: team_of(p, "team")?,
        level: number(p, "level"),
        kills: number(p, "kills"),
        deaths: number(p, "deaths"),
        assists: number(p, "assists"),
        souls: number(p, "net_worth"),
        last_hits: number(p, "last_hits"),
        denies: number(p, "denies"),
        hero_damage: number(last, "player_damage"),
        objective_damage: number(last, "boss_damage"),
        healing: number(last, "player_healing"),
        damage_taken: number(last, "player_damage_taken"),
        accuracy: share(number(last, "shots_hit"), number(last, "shots_missed")),
        headshots: Some(number(last, "hero_bullets_hit")).filter(|n| *n > 0).map(|n| (f64::from(number(last, "hero_bullets_hit_crit")) / f64::from(n)).min(1.0)),
        mvp: Some(number(p, "mvp_rank")).filter(|n| *n > 0),
        left_at: Some(number(p, "abandon_match_time_s")).filter(|n| *n > 0),
        purchases,
        curve,
    })
}

/// Both teams' souls at every moment any player was measured. A player who
/// was not measured at one of them (someone who left) counts with the last
/// number known.
fn team_souls(players: &[MatchPlayer]) -> Vec<TeamSouls> {
    let mut times: Vec<u32> = players.iter().flat_map(|p| p.curve.iter().map(|s| s.at)).collect();
    times.sort_unstable();
    times.dedup();
    times
        .into_iter()
        .map(|at| {
            let mut teams = [0u32; 2];
            for p in players {
                let souls = p.curve.iter().rev().find(|s| s.at <= at).map_or(0, |s| s.souls);
                let team = &mut teams[usize::from(p.team)];
                *team = team.saturating_add(souls);
            }
            TeamSouls { at, teams }
        })
        .collect()
}

/// Which building an objective's number means (`ECitadelTeamObjective`).
/// The Patron itself is left out: its fall is the end of the match.
fn building(id: u32) -> Option<Building> {
    match id {
        1..=4 => Some(Building::Guardian),
        5..=8 => Some(Building::Walker),
        10 | 11 => Some(Building::Shrine),
        12..=15 => Some(Building::BaseGuardian),
        _ => None,
    }
}

/// Reads the record of a match. `items` is the shop: it tells purchases from
/// abilities, which the record lists together. `None` when the document is
/// not the record of a match with players.
pub fn parse_details(v: &Value, items: &[ShopItem]) -> Option<MatchDetails> {
    let info = v.get("match_info")?;
    let shop: HashSet<u32> = items.iter().map(|i| i.id).collect();
    let mut players: Vec<MatchPlayer> = info.get("players")?.as_array()?.iter().take(MAX_PLAYERS).filter_map(|p| parse_player(p, &shop)).collect();
    if players.is_empty() {
        return None;
    }
    // The richest first, as in the game's own table.
    players.sort_by_key(|p| (p.team, std::cmp::Reverse(p.souls)));
    let souls = team_souls(&players);
    let mut fallen: Vec<Fallen> = info
        .get("objectives")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_ENTRIES)
        .filter_map(|o| {
            let at = Some(number(o, "destroyed_time_s")).filter(|t| *t > 0)?;
            Some(Fallen { team: team_of(o, "team")?, building: building(number(o, "team_objective_id"))?, at })
        })
        .collect();
    fallen.sort_by_key(|f| (f.at, f.team, f.building));
    let mut rejuvenators = [0u32; 2];
    for boss in info.get("mid_boss").and_then(Value::as_array).into_iter().flatten().take(MAX_ENTRIES) {
        if let Some(team) = team_of(boss, "team_claimed") {
            rejuvenators[usize::from(team)] += 1;
        }
    }
    let kind = match (number(info, "game_mode"), number(info, "match_mode")) {
        (4, _) => Some(MatchKind::StreetBrawl),
        (1, 1) => Some(MatchKind::Standard),
        (1, 4) => Some(MatchKind::Ranked),
        _ => None,
    };
    Some(MatchDetails {
        id: info.get("match_id")?.as_u64()?,
        start: info.get("start_time").and_then(Value::as_i64).unwrap_or(0),
        duration_s: number(info, "duration_s"),
        kind,
        // 0 is a win; 1 an error, 2 a draw.
        winner: if number(info, "match_outcome") == 0 { team_of(info, "winning_team") } else { None },
        badges: ["average_badge_team0", "average_badge_team1"].map(|key| Some(number(info, key)).filter(|b| *b > 0)),
        players,
        souls,
        fallen,
        rejuvenators,
    })
}

/// What a shop's price list says these purchases cost, by kind of item. An
/// item that became part of a bigger one is not counted: the bigger one's
/// price includes it.
pub fn spent(purchases: &[Purchase], items: &[ShopItem]) -> BTreeMap<&'static str, u64> {
    let mut out = BTreeMap::from([("weapon", 0), ("vitality", 0), ("spirit", 0)]);
    for bought in purchases.iter().filter(|b| b.gone != Some(Gone::UsedUp)) {
        if let Some(item) = items.iter().find(|i| i.id == bought.item) {
            let key = match item.slot {
                Slot::Weapon => "weapon",
                Slot::Vitality => "vitality",
                Slot::Spirit => "spirit",
            };
            *out.entry(key).or_default() += u64::from(item.cost);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn shop() -> Vec<ShopItem> {
        parse_items(&json!([
            { "id": 1, "name": "Small Gun", "item_slot_type": "weapon", "item_tier": 1, "cost": 800, "shop_image_webp": "https://assets.example.org/gun.webp", "shop_image": "https://assets.example.org/gun.png" },
            { "id": 2, "name": "Big Gun", "item_slot_type": "weapon", "item_tier": 3, "cost": 3200, "shop_image": "https://assets.example.org/big.png" },
            { "id": 3, "name": " Vest ", "item_slot_type": "vitality", "item_tier": 2, "cost": 1600, "shop_image": "http://not-secure.example.org/vest.png" },
            { "id": 4, "name": "Nothing", "item_tier": 1, "cost": 800 },
            { "id": 5, "name": "", "item_slot_type": "spirit", "item_tier": 1, "cost": 800 },
        ]))
    }

    fn sample(at: u32, souls: u32, more: Value) -> Value {
        let mut s = json!({ "time_stamp_s": at, "net_worth": souls });
        for (k, v) in more.as_object().unwrap() {
            s[k] = v.clone();
        }
        s
    }

    fn record() -> Value {
        json!({ "match_info": {
            "match_id": 159_000_001_u64, "start_time": 1_798_000_000, "duration_s": 500, "match_outcome": 0, "winning_team": 1,
            "game_mode": 1, "match_mode": 4, "average_badge_team0": 74, "average_badge_team1": 0,
            "players": [
                { "account_id": 11, "hero_id": 6, "team": 0, "level": 20, "kills": 4, "deaths": 5, "assists": 2, "net_worth": 9000, "last_hits": 80, "denies": 3,
                  "mvp_rank": null, "abandon_match_time_s": 0,
                  "stats": [ sample(180, 2000, json!({})), sample(360, 5000, json!({})),
                             sample(500, 9000, json!({ "player_damage": 12000, "boss_damage": 900, "player_healing": 700, "player_damage_taken": 15000, "shots_hit": 300, "shots_missed": 100, "hero_bullets_hit": 200, "hero_bullets_hit_crit": 50 })) ],
                  "items": [
                      { "game_time_s": 390, "item_id": 2, "sold_time_s": 0, "flags": 0, "upgrade_info": 65536 },
                      { "game_time_s": 90, "item_id": 1, "sold_time_s": 390, "flags": 1, "upgrade_info": 65536 },
                      { "game_time_s": 200, "item_id": 3, "sold_time_s": 450, "flags": 0, "upgrade_info": 65536 },
                      { "game_time_s": 10, "item_id": 777, "sold_time_s": 0, "flags": 0, "upgrade_info": 196_608 },
                  ] },
                { "account_id": 12, "hero_id": 1, "team": 0, "net_worth": 12000, "abandon_match_time_s": 300, "stats": [ sample(180, 3000, json!({})) ], "items": [] },
                { "account_id": 21, "hero_id": 7, "team": 1, "net_worth": 15000, "mvp_rank": 1,
                  "stats": [ sample(180, 4000, json!({})), sample(360, 9000, json!({})), sample(500, 15000, json!({})) ], "items": [] },
                { "account_id": 99, "hero_id": 7, "team": 16, "net_worth": 1, "stats": [], "items": [] },
            ],
            "objectives": [
                { "team": 0, "team_objective_id": 5, "destroyed_time_s": 420 },
                { "team": 0, "team_objective_id": 1, "destroyed_time_s": 300 },
                { "team": 1, "team_objective_id": 3, "destroyed_time_s": 350 },
                { "team": 1, "team_objective_id": 8, "destroyed_time_s": 0 },
                { "team": 0, "team_objective_id": 0, "destroyed_time_s": 500 },
                { "team": 0, "team_objective_id": 12, "destroyed_time_s": 430 },
                { "team": 0, "team_objective_id": 10, "destroyed_time_s": 470 },
            ],
            "mid_boss": [ { "team_killed": 0, "team_claimed": 1, "destroyed_time_s": 440 } ],
        } })
    }

    #[test]
    fn the_shop_is_read_with_safe_pictures_only() {
        let items = shop();
        assert_eq!(items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["Small Gun", "Big Gun", "Vest"]);
        assert_eq!(items[0].image.as_deref(), Some("https://assets.example.org/gun.webp"), "the smaller picture first");
        assert_eq!(items[1].image.as_deref(), Some("https://assets.example.org/big.png"));
        assert_eq!((items[2].image.as_deref(), items[2].slot, items[2].tier, items[2].cost), (None, Slot::Vitality, 2, 1600));
        assert!(parse_items(&json!({ "error": "nothing" })).is_empty());
    }

    #[test]
    fn a_record_becomes_a_scoreboard() {
        let m = parse_details(&record(), &shop()).unwrap();
        assert_eq!((m.id, m.duration_s, m.kind, m.winner), (159_000_001, 500, Some(MatchKind::Ranked), Some(1)));
        assert_eq!(m.badges, [Some(74), None]);
        // By team, the richest first; a player of no team is left out.
        assert_eq!(m.players.iter().map(|p| (p.team, p.account_id)).collect::<Vec<_>>(), [(0, 12), (0, 11), (1, 21)]);
        let me = &m.players[1];
        assert_eq!((me.kills, me.deaths, me.assists, me.souls, me.level, me.last_hits, me.denies), (4, 5, 2, 9000, 20, 80, 3));
        assert_eq!((me.hero_damage, me.objective_damage, me.healing, me.damage_taken), (12000, 900, 700, 15000), "the totals are the last sample's");
        assert_eq!((me.accuracy, me.headshots, me.mvp, me.left_at), (Some(0.75), Some(0.25), None, None));
        assert_eq!((m.players[0].left_at, m.players[0].accuracy, m.players[2].mvp), (Some(300), None, Some(1)));
        // Purchases in order; the ability is not one of them.
        assert_eq!(
            me.purchases,
            [
                Purchase { item: 1, at: 90, until: Some(390), gone: Some(Gone::UsedUp) },
                Purchase { item: 3, at: 200, until: Some(450), gone: Some(Gone::Sold) },
                Purchase { item: 2, at: 390, until: None, gone: None },
            ]
        );
        assert_eq!(spent(&me.purchases, &shop()), BTreeMap::from([("weapon", 3200), ("vitality", 1600), ("spirit", 0)]), "a used-up item is part of the bigger one's price");
    }

    #[test]
    fn souls_objectives_and_the_rejuvenator() {
        let m = parse_details(&record(), &shop()).unwrap();
        // The player who left after the first sample keeps those souls.
        assert_eq!(m.souls.iter().map(|s| (s.at, s.teams)).collect::<Vec<_>>(), [(180, [5000, 4000]), (360, [8000, 9000]), (500, [12000, 15000])]);
        assert_eq!(
            m.fallen.iter().map(|f| (f.at, f.team, f.building)).collect::<Vec<_>>(),
            [(300, 0, Building::Guardian), (350, 1, Building::Guardian), (420, 0, Building::Walker), (430, 0, Building::BaseGuardian), (470, 0, Building::Shrine)],
            "in the order they fell, without what still stands and without the Patron"
        );
        assert_eq!(m.rejuvenators, [0, 1]);
    }

    #[test]
    fn matches_nobody_won_and_foreign_documents() {
        let mut draw = record();
        draw["match_info"]["match_outcome"] = json!(2);
        draw["match_info"]["match_mode"] = json!(3);
        let m = parse_details(&draw, &shop()).unwrap();
        assert_eq!((m.winner, m.kind), (None, None));
        let mut brawl = record();
        brawl["match_info"]["game_mode"] = json!(4);
        assert_eq!(parse_details(&brawl, &[]).unwrap().kind, Some(MatchKind::StreetBrawl));
        assert!(parse_details(&brawl, &[]).unwrap().players.iter().all(|p| p.purchases.is_empty()), "without the shop nothing is called a purchase");

        assert!(parse_details(&json!({ "status": 404, "error": "Match salts not found" }), &shop()).is_none());
        assert!(parse_details(&json!({ "match_info": { "match_id": 1, "players": [] } }), &shop()).is_none());
        assert!(parse_details(&json!([1, 2, 3]), &shop()).is_none());
        assert!(details_url(159).ends_with("/v1/matches/159/metadata?disable_steam=true"));
        assert!(items_url().contains("/v1/assets/items/by-type/upgrade"));
    }
}
