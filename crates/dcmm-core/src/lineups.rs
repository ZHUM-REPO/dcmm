//! How the heroes of a party do together: every line-up the queue can make of
//! what each player offers, and the share of matches such a one wins.
//!
//! The community Deadlock API has the record of every two heroes on one team.
//! For a party of two that is the answer. Larger line-ups were hardly ever
//! seen twice, so they are estimated: what each hero wins by itself, and what
//! each two of them win more or less than they would apart, added up in
//! log-odds. A pair that was seen rarely is drawn towards what its heroes do
//! apart.

use crate::deadlock_api::{HeroStat, API_BASE};
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;

/// The players of a party, and the heroes one of them offers.
pub const MOST_PLAYERS: usize = 6;
pub const MOST_OFFERED: usize = 3;
/// So many matches of a pair weigh as much as what is expected of it.
const EXPECTED_WEIGHS: f64 = 200.0;
/// A change that adds less than this is not worth naming.
const WORTH_NAMING: f64 = 0.005;

/// The record of every two heroes on one team, since a moment and optionally
/// from a rank on.
pub fn pairs_url(min_unix: i64, min_badge: Option<u32>) -> String {
    let badge = min_badge.map_or_else(String::new, |b| format!("&min_average_badge={}", b.min(116)));
    format!("{API_BASE}/v1/analytics/hero-comb-stats?comb_size=2&game_mode=normal&min_unix_timestamp={min_unix}{badge}")
}

/// Two heroes on one team, the lower id first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pair {
    pub heroes: (u32, u32),
    pub wins: u64,
    pub matches: u64,
}

pub fn parse_pairs(v: &Value) -> Vec<Pair> {
    let read = |row: &Value| {
        let [a, b] = row.get("hero_ids")?.as_array()?.as_slice() else { return None };
        let (a, b) = (u32::try_from(a.as_u64()?).ok()?, u32::try_from(b.as_u64()?).ok()?);
        let (wins, matches) = (row.get("wins")?.as_u64()?, row.get("matches")?.as_u64()?);
        (a != b && matches > 0 && wins <= matches).then_some(Pair { heroes: (a.min(b), a.max(b)), wins, matches })
    };
    v.as_array().into_iter().flatten().filter_map(read).collect()
}

fn log_odds(share: f64) -> f64 {
    let share = share.clamp(0.01, 0.99);
    (share / (1.0 - share)).ln()
}

fn share_of(log_odds: f64) -> f64 {
    1.0 / (1.0 + (-log_odds).exp())
}

/// What is known about the heroes, by their place in `ids`.
pub struct Book {
    ids: Vec<u32>,
    /// Log-odds of each hero alone.
    alone: Vec<f64>,
    /// What each two add to that together, row by row.
    together: Vec<f64>,
    /// How often each two were seen.
    seen: Vec<u64>,
}

impl Book {
    pub fn new(heroes: &[HeroStat], pairs: &[Pair]) -> Book {
        let known: Vec<&HeroStat> = heroes.iter().filter(|h| h.matches > 0).collect();
        let ids: Vec<u32> = known.iter().map(|h| h.hero_id).collect();
        let alone: Vec<f64> = known.iter().map(|h| log_odds(h.win_rate)).collect();
        let n = ids.len();
        let place: HashMap<u32, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
        let (mut together, mut seen) = (vec![0.0; n * n], vec![0; n * n]);
        for pair in pairs {
            let (Some(&a), Some(&b)) = (place.get(&pair.heroes.0), place.get(&pair.heroes.1)) else { continue };
            let apart = alone[a] + alone[b];
            let share = (pair.wins as f64 + EXPECTED_WEIGHS * share_of(apart)) / (pair.matches as f64 + EXPECTED_WEIGHS);
            for at in [a * n + b, b * n + a] {
                together[at] = log_odds(share) - apart;
                seen[at] = pair.matches;
            }
        }
        Book { ids, alone, together, seen }
    }

    fn place(&self, hero: u32) -> Option<usize> {
        self.ids.iter().position(|id| *id == hero)
    }

    /// The share of matches heroes win together, by their places.
    fn share(&self, lineup: &[usize]) -> f64 {
        let n = self.ids.len();
        let mut sum = 0.0;
        for (i, a) in lineup.iter().enumerate() {
            sum += self.alone[*a];
            sum += lineup[i + 1..].iter().map(|b| self.together[a * n + b]).sum::<f64>();
        }
        share_of(sum)
    }
}

/// One hero for each player, in the players' order.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Lineup {
    pub heroes: Vec<u32>,
    /// The share of matches it wins, from 0 to 1.
    pub share: f64,
    /// How often these two were seen together; `None`: it is an estimate.
    pub matches: Option<u64>,
}

/// The one change to what a player offers that helps the party most.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Advice {
    pub player: usize,
    /// The hero to give up; `None` while the player can offer one more.
    pub instead_of: Option<u32>,
    pub hero: u32,
    /// How much is added to the share of matches won.
    pub adds: f64,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Party {
    /// Best first.
    pub lineups: Vec<Lineup>,
    /// The mean of them: which one it will be is not known before.
    pub usual: Option<f64>,
    pub advice: Vec<Advice>,
}

/// Every way to give each player one of the heroes they offer, none twice.
fn lineups(offers: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = vec![Vec::new()];
    for offered in offers {
        let mut longer = Vec::with_capacity(out.len() * offered.len());
        for lineup in &out {
            for hero in offered.iter().filter(|h| !lineup.contains(h)) {
                let mut next = lineup.clone();
                next.push(*hero);
                longer.push(next);
            }
        }
        out = longer;
    }
    out
}

fn mean(book: &Book, offers: &[Vec<usize>]) -> Option<f64> {
    let all = lineups(offers);
    (!all.is_empty()).then(|| all.iter().map(|l| book.share(l)).sum::<f64>() / all.len() as f64)
}

/// Rates what the players offer. Players who offer nothing, or no hero that
/// is known, are left out; it takes two others.
pub fn rate(book: &Book, offers: &[Vec<u32>]) -> Party {
    let known = |offered: &Vec<u32>| {
        let mut places: Vec<usize> = Vec::new();
        for place in offered.iter().filter_map(|id| book.place(*id)) {
            if !places.contains(&place) && places.len() < MOST_OFFERED {
                places.push(place);
            }
        }
        places
    };
    let players: Vec<(usize, Vec<usize>)> = offers.iter().take(MOST_PLAYERS).map(known).enumerate().filter(|(_, places)| !places.is_empty()).collect();
    let places: Vec<Vec<usize>> = players.iter().map(|(_, places)| places.clone()).collect();
    if places.len() < 2 {
        return Party::default();
    }
    let n = book.ids.len();
    let mut found: Vec<Lineup> = lineups(&places)
        .iter()
        .map(|l| Lineup {
            heroes: l.iter().map(|p| book.ids[*p]).collect(),
            share: book.share(l),
            matches: match l.as_slice() {
                [a, b] => Some(book.seen[a * n + b]),
                _ => None,
            },
        })
        .collect();
    found.sort_by(|a, b| b.share.total_cmp(&a.share));
    let usual = mean(book, &places);

    let mut advice = Vec::new();
    for (at, (player, offered)) in players.iter().enumerate() {
        // Every free place, or else every hero in turn, with every other hero.
        let slots: Vec<Option<usize>> = if offered.len() < MOST_OFFERED { vec![None] } else { (0..offered.len()).map(Some).collect() };
        let mut best: Option<(f64, Option<usize>, usize)> = None;
        for slot in slots {
            for hero in (0..n).filter(|h| !offered.contains(h)) {
                let mut changed = places.clone();
                match slot {
                    Some(slot) => changed[at][slot] = hero,
                    None => changed[at].push(hero),
                }
                let Some(share) = mean(book, &changed) else { continue };
                if best.is_none_or(|(most, ..)| share > most) {
                    best = Some((share, slot, hero));
                }
            }
        }
        if let (Some((share, slot, hero)), Some(usual)) = (best, usual) {
            if share - usual >= WORTH_NAMING {
                advice.push(Advice { player: *player, instead_of: slot.map(|s| book.ids[offered[s]]), hero: book.ids[hero], adds: share - usual });
            }
        }
    }
    Party { lineups: found, usual, advice }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn hero(hero_id: u32, win_rate: f64) -> HeroStat {
        let row = json!({ "hero_id": hero_id, "matches": 10_000, "wins": (win_rate * 10_000.0) as u64, "losses": 10_000 - (win_rate * 10_000.0) as u64, "total_kills": 1, "total_deaths": 1, "total_assists": 1 });
        crate::deadlock_api::parse_hero_stats(&json!([row])).remove(0)
    }

    fn pair(a: u32, b: u32, wins: u64, matches: u64) -> Pair {
        Pair { heroes: (a, b), wins, matches }
    }

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 0.002
    }

    #[test]
    fn pairs_are_read_and_odd_rows_left_out() {
        let row = |ids: Value, wins: u64, matches: u64| json!({ "hero_ids": ids, "wins": wins, "matches": matches, "losses": 3 });
        let read = parse_pairs(&json!([row(json!([7, 2]), 5, 9), row(json!([1]), 5, 9), row(json!([1, 1]), 5, 9), row(json!([1, 2, 3]), 5, 9), row(json!([1, 3]), 9, 5), row(json!([1, 4]), 0, 0), json!("no")]));
        assert_eq!(read, [pair(2, 7, 5, 9)]);
        assert!(parse_pairs(&json!({ "error": "no" })).is_empty());
        assert!(pairs_url(5, Some(300)).ends_with("comb_size=2&game_mode=normal&min_unix_timestamp=5&min_average_badge=116"));
        assert!(pairs_url(5, None).ends_with("min_unix_timestamp=5"));
    }

    #[test]
    fn two_heroes_have_their_own_record_and_a_rare_one_is_drawn_to_the_middle() {
        let heroes = [hero(1, 0.50), hero(2, 0.50), hero(3, 0.55)];
        let book = Book::new(&heroes, &[pair(1, 2, 5_600, 10_000), pair(1, 3, 10, 10)]);
        let party = rate(&book, &[vec![1], vec![2, 3]]);
        assert_eq!(party.lineups.iter().map(|l| (l.heroes.clone(), l.matches)).collect::<Vec<_>>(), [(vec![1, 3], Some(10)), (vec![1, 2], Some(10_000))]);
        assert!(near(party.lineups[1].share, 0.559), "{party:?}");
        // Ten matches, all won: a little better than the 55 % they would have apart.
        assert!(near(party.lineups[0].share, 0.571), "{party:?}");
        assert!(near(party.usual.unwrap(), 0.565));
        // Two that were never seen together are taken as they do apart.
        let never = rate(&book, &[vec![2], vec![3]]);
        assert!(near(never.lineups[0].share, 0.55) && never.lineups[0].matches == Some(0));
    }

    #[test]
    fn larger_parties_add_up_and_nobody_gets_the_same_hero() {
        let heroes = [hero(1, 0.52), hero(2, 0.52), hero(3, 0.48), hero(4, 0.50)];
        // One and two do much better together than apart.
        let book = Book::new(&heroes, &[pair(1, 2, 60_000, 100_000)]);
        let party = rate(&book, &[vec![1, 3], vec![1, 2], vec![4]]);
        assert_eq!(party.lineups.len(), 3, "both of the first two cannot have hero 1");
        assert_eq!((party.lineups[0].heroes.clone(), party.lineups[0].matches), (vec![1, 2, 4], None));
        assert!(near(party.lineups[0].share, 0.60), "{party:?}");
        assert!(party.lineups.windows(2).all(|w| w[0].share >= w[1].share));
        // Who offers nothing known is left out, and one player is no party.
        assert_eq!(rate(&book, &[vec![1], vec![], vec![99], vec![4]]).lineups[0].heroes, [1, 4]);
        assert_eq!(rate(&book, &[vec![1], vec![99]]), Party::default());
        assert_eq!(rate(&book, &[vec![1], vec![1]]), Party::default(), "two players who both want the same hero only");
        // More players and heroes than there can be are not looked at.
        assert_eq!(rate(&book, &vec![vec![1, 2, 3, 4]; 9]).lineups.len(), 0, "six players cannot share three heroes");
    }

    #[test]
    fn the_best_change_is_named_for_each_player() {
        let heroes = [hero(1, 0.50), hero(2, 0.50), hero(3, 0.40), hero(4, 0.50), hero(5, 0.50)];
        let book = Book::new(&heroes, &[pair(1, 2, 60_000, 100_000)]);
        // The second player's weakest hero makes way for the partner of the first one's.
        let party = rate(&book, &[vec![1], vec![3, 4, 5]]);
        let theirs = party.advice.iter().find(|a| a.player == 1).unwrap();
        assert_eq!((theirs.instead_of, theirs.hero), (Some(3), 2));
        assert!(near(theirs.adds, 0.2 / 3.0), "{party:?}");
        // With a place left, nothing has to go.
        let party = rate(&book, &[vec![1], vec![4]]);
        let theirs = party.advice.iter().find(|a| a.player == 1).unwrap();
        assert_eq!((theirs.instead_of, theirs.hero), (None, 2));
        // Where nothing helps, nothing is said.
        assert!(rate(&book, &[vec![1], vec![2]]).advice.is_empty());
    }
}
