//! "Deadlock Wrapped": a player's year, worked out from the matches the
//! Deadlock API knows. Everything here is arithmetic on data that was
//! already loaded; the shell fetches it and the interface tells the story.

use crate::deadlock_api::API_BASE;
use crate::player::{self, HeroRecord, Match, MatchKind};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// Fewer matches than this say little about how someone plays.
pub const TYPE_NEEDS: u32 = 5;

/// A moment as the player's clock showed it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub year: i32,
    /// 1..=12
    pub month: u32,
    /// 0 is Monday.
    pub weekday: u32,
    pub hour: u32,
    /// Days since 1970 in local time.
    pub day: i64,
}

/// Splits a Unix time for a clock `offset` seconds ahead of UTC.
pub fn local_time(unix: i64, offset: i64) -> LocalTime {
    let local = unix + offset;
    let day = local.div_euclid(86_400);
    let (year, month) = civil(day);
    // 1 January 1970 was a Thursday.
    LocalTime { year, month, weekday: (day + 3).rem_euclid(7) as u32, hour: (local.rem_euclid(86_400) / 3600) as u32, day }
}

/// Year and month of a day counted from 1 January 1970.
fn civil(day: i64) -> (i32, u32) {
    let z = day + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    ((yoe + era * 400 + i64::from(month <= 2)) as i32, month as u32)
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Month {
    pub matches: u32,
    pub wins: u32,
    pub time_s: u64,
}

/// Matches won or lost in a row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub length: u32,
    pub from: i64,
    pub to: i64,
    /// Different days it was played on.
    pub days: u32,
    /// The heroes played, in order.
    pub heroes: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RankPoint {
    pub at: i64,
    pub badge: u32,
}

/// The rank over the year, from the matches that show one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RankJourney {
    pub matches: u32,
    pub wins: u32,
    pub first: u32,
    pub peak: u32,
    pub peak_at: i64,
    pub last: u32,
    /// At most 60 points, oldest first, the peak among them.
    pub points: Vec<RankPoint>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Day {
    /// The start of a match of that day.
    pub at: i64,
    pub matches: u32,
}

/// A year of Standard and Ranked matches. Street Brawl, a different and
/// much shorter game, is counted on its own.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Year {
    pub year: i32,
    pub matches: u32,
    pub wins: u32,
    pub ranked: u32,
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub souls: u64,
    pub time_s: u64,
    pub days_played: u32,
    pub months: [Month; 12],
    /// Matches started in each hour of the day.
    pub hours: [u32; 24],
    /// Matches on each day of the week, Monday first.
    pub weekdays: [u32; 7],
    pub busiest_day: Day,
    /// Most played first.
    pub heroes: Vec<HeroRecord>,
    pub best: Option<Match>,
    pub win_run: Option<Run>,
    pub loss_run: Option<Run>,
    pub rank: Option<RankJourney>,
    pub brawl: Month,
}

/// The years with at least one Standard or Ranked match, newest first.
/// `offset` says how far the player's clock is ahead of UTC at a moment.
pub fn years(matches: &[Match], offset: impl Fn(i64) -> i64) -> Vec<i32> {
    let mut out: Vec<i32> = matches.iter().filter(|m| m.kind != MatchKind::StreetBrawl).map(|m| local_time(m.start, offset(m.start)).year).collect();
    out.sort_unstable_by(|a, b| b.cmp(a));
    out.dedup();
    out
}

/// How good a match was, to pick the year's best: kills without dying,
/// souls for the time it took, and winning. Assists count less than half a
/// kill: there are about twice as many of them, and with more weight a match
/// full of deaths beside a winning team came out ahead of a great one.
fn quality(m: &Match) -> f64 {
    let minutes = f64::from(m.duration_s.max(60)) / 60.0;
    let fights = f64::from(m.kills) + 0.4 * f64::from(m.assists) - f64::from(m.deaths);
    // Long matches have more of everything: measured at 35 minutes.
    fights * (35.0 / minutes.max(20.0)) + f64::from(m.souls) / minutes / 120.0 + if m.won { 6.0 } else { 0.0 }
}

/// Adds up the matches of one year (`matches` newest first, as
/// [`player::parse_matches`] returns them). `None` without any.
pub fn year(matches: &[Match], year: i32, offset: impl Fn(i64) -> i64) -> Option<Year> {
    let at = |m: &Match| local_time(m.start, offset(m.start));
    let of_year: Vec<&Match> = matches.iter().filter(|m| at(m).year == year).collect();
    let mut brawl = Month::default();
    for m in of_year.iter().filter(|m| m.kind == MatchKind::StreetBrawl) {
        brawl.matches += 1;
        brawl.wins += u32::from(m.won);
        brawl.time_s += u64::from(m.duration_s);
    }
    let main: Vec<&Match> = of_year.into_iter().filter(|m| m.kind != MatchKind::StreetBrawl).collect();
    if main.is_empty() {
        return None;
    }
    let record = player::record(main.iter().copied());
    let mut months = [Month::default(); 12];
    let mut hours = [0u32; 24];
    let mut weekdays = [0u32; 7];
    let mut days: BTreeMap<i64, Day> = BTreeMap::new();
    for m in &main {
        let t = at(m);
        let month = &mut months[t.month as usize - 1];
        month.matches += 1;
        month.wins += u32::from(m.won);
        month.time_s += u64::from(m.duration_s);
        hours[t.hour as usize] += 1;
        weekdays[t.weekday as usize] += 1;
        let day = days.entry(t.day).or_default();
        day.at = m.start;
        day.matches += 1;
    }
    let busiest_day = days.values().rev().max_by_key(|d| d.matches).cloned().unwrap_or_default();
    let best = main
        .iter()
        .filter(|m| m.duration_s >= 10 * 60)
        .max_by(|a, b| quality(a).total_cmp(&quality(b)))
        .or(main.first())
        .map(|m| (*m).clone());
    let run = |won: bool| longest_run(&main, won, |m| at(m).day);
    Some(Year {
        year,
        matches: record.matches,
        wins: record.wins,
        ranked: main.iter().filter(|m| m.kind == MatchKind::Ranked).count() as u32,
        kills: record.kills,
        deaths: record.deaths,
        assists: record.assists,
        souls: main.iter().map(|m| u64::from(m.souls)).sum(),
        time_s: record.time_s,
        days_played: days.len() as u32,
        months,
        hours,
        weekdays,
        busiest_day,
        heroes: record.heroes,
        best,
        win_run: run(true),
        loss_run: run(false),
        rank: rank_journey(&main),
        brawl,
    })
}

/// The longest run of wins or losses; the later one of two equal ones.
fn longest_run(matches: &[&Match], won: bool, day: impl Fn(&Match) -> i64) -> Option<Run> {
    let mut best: &[&Match] = &[];
    let mut from = 0;
    for (i, m) in matches.iter().enumerate() {
        if m.won != won {
            from = i + 1;
        } else if i + 1 - from > best.len() {
            best = &matches[from..=i];
        }
    }
    // Newest first, so the run starts at its end.
    let (last, first) = (best.first()?, best.last()?);
    let mut days: Vec<i64> = best.iter().map(|m| day(m)).collect();
    days.dedup();
    Some(Run { length: best.len() as u32, from: first.start, to: last.start, days: days.len() as u32, heroes: best.iter().rev().map(|m| m.hero_id).collect() })
}

const RANK_POINTS: usize = 60;

fn rank_journey(matches: &[&Match]) -> Option<RankJourney> {
    let ranked: Vec<&&Match> = matches.iter().filter(|m| m.kind == MatchKind::Ranked).collect();
    let all: Vec<RankPoint> = ranked.iter().rev().filter_map(|m| m.badge.map(|badge| RankPoint { at: m.start, badge })).collect();
    let (first, last) = (all.first()?, all.last()?);
    // The first time the peak was reached.
    let peak = all.iter().rev().max_by_key(|p| p.badge)?.clone();
    let peak = all.iter().find(|p| p.badge == peak.badge).cloned().unwrap_or(peak);
    let mut points: Vec<RankPoint> = if all.len() <= RANK_POINTS {
        all.clone()
    } else {
        (0..RANK_POINTS).map(|i| all[i * (all.len() - 1) / (RANK_POINTS - 1)].clone()).collect()
    };
    if !points.contains(&peak) {
        points.push(peak.clone());
        points.sort_by_key(|p| p.at);
    }
    Some(RankJourney { matches: ranked.len() as u32, wins: ranked.iter().filter(|m| m.won).count() as u32, first: first.badge, peak: peak.badge, peak_at: peak.at, last: last.badge, points })
}

// -- how the player plays -----------------------------------------------------------

/// What the player does better than others, and what DCMM calls that.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Trait {
    Accuracy,
    Headshots,
    Damage,
    Toughness,
    Objectives,
    Souls,
    Jungle,
    Denies,
    Kills,
    Assists,
    Survival,
    Support,
    Sustain,
}

/// The API's name for each measure, and whether less of it is better.
const MEASURES: [(Trait, &str, bool); 13] = [
    (Trait::Accuracy, "accuracy", false),
    (Trait::Headshots, "crit_shot_rate", false),
    (Trait::Damage, "player_damage_per_min", false),
    (Trait::Toughness, "player_damage_taken_per_min", false),
    (Trait::Objectives, "boss_damage_per_min", false),
    (Trait::Souls, "net_worth_per_min", false),
    (Trait::Jungle, "neutral_damage_per_min", false),
    (Trait::Denies, "denies", false),
    (Trait::Kills, "kills", false),
    (Trait::Assists, "assists", false),
    (Trait::Survival, "deaths", true),
    (Trait::Support, "teammate_healing", false),
    (Trait::Sustain, "self_healing_per_min", false),
];

/// One measure of the player's typical (median) match.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Strength {
    pub of: Trait,
    pub value: f64,
    /// The share of all players' matches it beats, 0..=99.
    pub beats: f64,
}

/// Where `value` stands among the values the API's percentiles describe.
fn standing(values: &Value, value: f64) -> Option<f64> {
    let mut before = (0.0, f64::NEG_INFINITY);
    for p in [1u32, 5, 10, 25, 50, 75, 90, 95, 99] {
        let edge = values.get(format!("percentile{p}"))?.as_f64()?;
        let p = f64::from(p);
        if value < edge {
            let (low, from) = before;
            return Some(if from.is_finite() && edge > from { low + (p - low) * (value - from) / (edge - from) } else { low });
        }
        before = (p, edge);
    }
    Some(99.0)
}

/// The player's strengths, strongest first. `mine` and `everyone` are the
/// API's distributions over single matches, so a typical match is compared
/// with every match, not a player with players.
pub fn strengths(mine: &Value, everyone: &Value) -> Vec<Strength> {
    let mut out: Vec<Strength> = MEASURES
        .iter()
        .filter_map(|(of, name, less)| {
            let value = mine.get(*name)?.get("percentile50")?.as_f64()?;
            let beats = standing(everyone.get(*name)?, value)?;
            // Nothing done (no healing for others) is no strength, however many do none.
            if value <= 0.0 && !less {
                return None;
            }
            Some(Strength { of: *of, value, beats: if *less { (100.0 - beats).clamp(0.0, 99.0) } else { beats } })
        })
        .collect();
    out.sort_by(|a, b| b.beats.total_cmp(&a.beats));
    out
}

/// The trait that names the player's type; `None` for an all-rounder, whose
/// best measure is not far from everybody's middle.
pub fn main_trait(strengths: &[Strength]) -> Option<Trait> {
    strengths.first().filter(|s| s.beats >= 65.0).map(|s| s.of)
}

/// How often Valve ranked the player first, second and third of a match,
/// and in how many matches it gave ranks at all.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Medals {
    pub first: u64,
    pub second: u64,
    pub third: u64,
    pub matches: u64,
}

/// Adds the medals of the hero statistics up.
pub fn medals(hero_stats: &Value) -> Medals {
    let mut out = Medals::default();
    for row in hero_stats.as_array().into_iter().flatten() {
        let count = |i: usize| row.get("mvp_rank_counts").and_then(|c| c.get(i)).and_then(Value::as_u64).unwrap_or(0);
        out.first += count(0);
        out.second += count(1);
        out.third += count(2);
        out.matches += row.get("mvp_rated_matches").and_then(Value::as_u64).unwrap_or(0);
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mate {
    pub account_id: u32,
    pub matches: u32,
    pub wins: u32,
}

/// The players most often on the same team, at least twice.
pub fn mates(v: &Value, me: u32, limit: usize) -> Vec<Mate> {
    let mut out: Vec<Mate> = v
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let int = |k: &str| m.get(k).and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok());
            Some(Mate { account_id: int("mate_id")?, matches: int("matches_played")?, wins: int("wins")? })
        })
        .filter(|m| m.account_id != me && m.account_id != 0 && m.matches >= 2)
        .collect();
    out.sort_by_key(|m| (std::cmp::Reverse((m.matches, m.wins)), m.account_id));
    out.truncate(limit);
    out
}

// -- addresses -----------------------------------------------------------------------

pub fn hero_stats_url(account_id: u32, from: i64, to: i64) -> String {
    format!("{API_BASE}/v1/players/hero-stats?account_ids={account_id}&min_unix_timestamp={from}&max_unix_timestamp={to}")
}

pub fn mates_url(account_id: u32, from: i64, to: i64) -> String {
    format!("{API_BASE}/v1/players/{account_id}/mate-stats?min_unix_timestamp={from}&max_unix_timestamp={to}&min_matches_played=2")
}

/// How the player's matches of a time went, measure by measure.
pub fn metrics_url(account_id: u32, from: i64, to: i64) -> String {
    format!("{API_BASE}/v1/analytics/player-stats/metrics?account_ids={account_id}&min_unix_timestamp={from}&max_unix_timestamp={to}")
}

/// The same for everybody's matches of the last 30 days. Without filters, so
/// the API answers from its cache instead of reading gigabytes again.
pub fn everyone_url() -> String {
    format!("{API_BASE}/v1/analytics/player-stats/metrics")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// 1 January 2026, 00:00 UTC (a Thursday).
    const JAN: i64 = 1_767_225_600;
    const DAY: i64 = 86_400;

    fn m(id: u64, start: i64, won: bool) -> Match {
        Match { id, start, duration_s: 2100, hero_id: 7, kind: MatchKind::Standard, won, kills: 5, deaths: 5, assists: 5, souls: 40_000, last_hits: 100, denies: 1, hero_level: 30, badge: None }
    }

    /// Newest first, as the history arrives.
    fn newest_first(mut list: Vec<Match>) -> Vec<Match> {
        list.sort_by_key(|m| std::cmp::Reverse(m.start));
        list
    }

    #[test]
    fn moments_are_read_on_the_players_clock() {
        assert_eq!(local_time(JAN, 0), LocalTime { year: 2026, month: 1, weekday: 3, hour: 0, day: 20_454 });
        // An hour earlier it is still 2025 in London, already 2026 in Riyadh.
        assert_eq!((local_time(JAN - 3600, 0).year, local_time(JAN - 3600, 0).month, local_time(JAN - 3600, 0).hour), (2025, 12, 23));
        assert_eq!((local_time(JAN - 3600, 3 * 3600).year, local_time(JAN - 3600, 3 * 3600).hour), (2026, 2));
        assert_eq!(local_time(1_709_164_800, 0).month, 2, "29 February 2024");
        assert_eq!(local_time(1_709_164_800 + DAY, 0).month, 3);
        assert_eq!((local_time(0, 0).weekday, local_time(-1, 0).year), (3, 1969));
    }

    #[test]
    fn a_year_adds_up_its_months_hours_and_days() {
        let list = newest_first(vec![
            m(1, JAN - DAY, true), // 2025
            m(2, JAN + 3600, true),
            m(3, JAN + 2 * 3600, false),
            m(4, JAN + 40 * DAY + 20 * 3600, true), // 10 February, 20:00
            m(5, JAN + 41 * DAY + 20 * 3600, true),
            m(6, JAN + 41 * DAY + 21 * 3600, true),
            m(7, JAN + 41 * DAY + 22 * 3600, false),
            Match { kind: MatchKind::StreetBrawl, duration_s: 600, ..m(8, JAN + 42 * DAY, true) },
        ]);
        assert_eq!(years(&list, |_| 0), [2026, 2025]);
        let y = year(&list, 2026, |_| 0).unwrap();
        assert_eq!((y.matches, y.wins, y.ranked, y.days_played, y.time_s), (6, 4, 0, 3, 12_600));
        assert_eq!((y.months[0].matches, y.months[1].matches, y.months[1].wins, y.months[2].matches), (2, 4, 3, 0));
        assert_eq!((y.hours[20], y.hours[1], y.hours.iter().sum::<u32>(), y.weekdays.iter().sum::<u32>()), (2, 1, 6, 6));
        assert_eq!((y.busiest_day.matches, local_time(y.busiest_day.at, 0).day), (3, 20_454 + 41));
        assert_eq!((y.brawl.matches, y.brawl.wins, y.brawl.time_s), (1, 1, 600));
        assert!(y.rank.is_none());
        // Three wins in a row over two days; the later of two single losses.
        let run = y.win_run.unwrap();
        assert_eq!((run.length, run.days, run.from, run.to), (3, 2, JAN + 40 * DAY + 20 * 3600, JAN + 41 * DAY + 21 * 3600));
        assert_eq!(y.loss_run.unwrap().from, JAN + 41 * DAY + 22 * 3600);
        assert!(year(&list, 2024, |_| 0).is_none());
        let only_brawl = [Match { kind: MatchKind::StreetBrawl, ..m(1, JAN, true) }];
        assert!(year(&only_brawl, 2026, |_| 0).is_none() && years(&only_brawl, |_| 0).is_empty());
    }

    #[test]
    fn the_best_match_is_strong_not_just_long_or_short() {
        let great = Match { kills: 19, deaths: 2, assists: 9, souls: 70_000, duration_s: 3000, ..m(1, JAN, true) };
        let long_and_even = Match { kills: 14, deaths: 14, assists: 20, souls: 80_000, duration_s: 4200, ..m(2, JAN + 1, true) };
        let left_early = Match { kills: 3, deaths: 0, assists: 1, souls: 3000, duration_s: 240, ..m(3, JAN + 2, true) };
        // Beside a winning team: many assists, but as many deaths as kills.
        let carried = Match { kills: 14, deaths: 11, assists: 30, souls: 70_000, duration_s: 2700, ..m(4, JAN + 3, true) };
        let y = year(&newest_first(vec![great, long_and_even, left_early.clone(), carried]), 2026, |_| 0).unwrap();
        assert_eq!(y.best.unwrap().id, 1);
        assert_eq!(year(&[left_early], 2026, |_| 0).unwrap().best.unwrap().id, 3, "the only match there is");
    }

    #[test]
    fn the_rank_journey_keeps_its_peak() {
        let ranked = |i: i64, badge: Option<u32>| Match { kind: MatchKind::Ranked, badge, ..m(i as u64, JAN + i * 3600, true) };
        let mut list: Vec<Match> = (0..200).map(|i| ranked(i, Some(71 + (i / 50) as u32))).collect();
        list[133].badge = Some(96);
        list[150].badge = Some(96);
        list.push(ranked(201, None));
        let r = year(&newest_first(list), 2026, |_| 0).unwrap().rank.unwrap();
        assert_eq!((r.matches, r.first, r.peak, r.last), (201, 71, 96, 74));
        assert_eq!(r.peak_at, JAN + 133 * 3600, "when it was reached first");
        assert!(r.points.len() <= 61 && r.points.iter().any(|p| p.badge == 96));
        assert!(r.points.windows(2).all(|w| w[0].at <= w[1].at));
    }

    fn spread(edges: [f64; 9]) -> Value {
        let names = ["1", "5", "10", "25", "50", "75", "90", "95", "99"];
        Value::Object(names.iter().zip(edges).map(|(n, e)| (format!("percentile{n}"), json!(e))).collect())
    }

    #[test]
    fn a_typical_match_is_placed_among_everyones() {
        let edges = spread([1.0, 5.0, 10.0, 25.0, 50.0, 75.0, 90.0, 95.0, 99.0]);
        for (value, beats) in [(50.0, 50.0), (60.0, 60.0), (97.0, 97.0), (99.5, 99.0), (0.5, 0.0)] {
            assert!((standing(&edges, value).unwrap() - beats).abs() < 1e-9, "{value}");
        }
        assert_eq!(standing(&json!({}), 1.0), None);
        // Most players heal nobody: a little healing already beats them all.
        let healing = spread([0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1096.0, 7744.0]);
        assert!(standing(&healing, 10.0).unwrap() >= 90.0);

        let mine = json!({ "accuracy": { "percentile50": 60.0 }, "deaths": { "percentile50": 5.0 }, "teammate_healing": { "percentile50": 0.0 }, "kills": { "percentile50": null } });
        let everyone = json!({ "accuracy": edges, "deaths": spread([1.0, 5.0, 10.0, 25.0, 50.0, 75.0, 90.0, 95.0, 99.0]), "teammate_healing": healing, "kills": edges });
        let found = strengths(&mine, &everyone);
        assert_eq!(found.iter().map(|s| (s.of, s.beats.round() as u32)).collect::<Vec<_>>(), [(Trait::Survival, 95), (Trait::Accuracy, 60)], "few deaths count as good, no healing as nothing");
        assert_eq!(main_trait(&found), Some(Trait::Survival));
        assert_eq!(main_trait(&found[1..]), None, "an all-rounder");
        assert!(strengths(&json!({}), &everyone).is_empty());
    }

    #[test]
    fn medals_and_mates_are_added_up() {
        let stats = json!([{ "mvp_rank_counts": [2, 1, 0], "mvp_rated_matches": 9 }, { "mvp_rank_counts": [1, 0, 3], "mvp_rated_matches": 4 }, {}]);
        assert_eq!(medals(&stats), Medals { first: 3, second: 1, third: 3, matches: 13 });
        let v = json!([{ "mate_id": 1, "matches_played": 2, "wins": 1 }, { "mate_id": 2, "matches_played": 9, "wins": 4 }, { "mate_id": 5, "matches_played": 99, "wins": 1 }, { "mate_id": 3, "matches_played": 1, "wins": 1 }, { "mate_id": 4, "matches_played": 2, "wins": 2 }]);
        assert_eq!(mates(&v, 5, 2).iter().map(|m| m.account_id).collect::<Vec<_>>(), [2, 4]);
        assert!(everyone_url().ends_with("/metrics"));
    }
}
