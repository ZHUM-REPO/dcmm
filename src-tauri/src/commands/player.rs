//! The player profile: connecting a Steam account and what the Deadlock API
//! knows about it.

use crate::error::{CmdError, CmdResult};
use crate::services::opening::{self, Thing};
use crate::services::{links, steam_login};
use crate::state::AppState;
use dcmm_core::habits::Which;
use dcmm_core::player::{self, ConnectedBy, FoundPlayer, LocalAccount, Match, MatchKind, Player, PlayerQuery, RankBadge, Record};
use dcmm_core::util::{self, year_start};
use dcmm_core::wrapped;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{AppHandle, State};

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

/// The connected account.
pub(crate) fn connected(state: &AppState) -> Option<Player> {
    read_player(&player_file(state))
}

/// The connected account's id, for what the player page asks about it.
pub(crate) fn connected_account(state: &AppState) -> CmdResult<u32> {
    connected(state).map(|p| p.account_id).ok_or_else(|| CmdError::invalid("no Steam account is connected"))
}

/// The connected account, if there is one.
#[tauri::command]
pub fn player_get(state: State<'_, AppState>) -> Option<Player> {
    connected(&state)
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
    let open = |url| async { opening::open(Thing::Link(url)).await.map_err(|e| CmdError::new("launch", format!("your browser could not be opened: {e}"))) };
    let account_id = steam_login::sign_in(&state.steam_login, state.http.clone(), open).await?;
    let player = connect(&state, account_id, ConnectedBy::SignIn, None).await?;
    // The browser is in front now; the profile is in DCMM.
    links::focus_main_window(&app);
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
    /// Start of the oldest match that is known, whatever time was asked for.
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

/// Everything the profile page shows about the connected account. The records
/// and the matches are those of the time in `which`; the page has every kind.
#[tauri::command]
pub async fn player_overview(state: State<'_, AppState>, refresh: bool, which: Which) -> CmdResult<PlayerOverview> {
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
                    // It may have been disconnected while that was asked.
                    if read_player(&file).is_some_and(|now| now.account_id == id) {
                        util::write_json(&file, &connected)?;
                    }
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
    let (since, activity) = (matches.last().map(|m| m.start), activity(&matches, util::now_unix()));
    let known = matches.len();
    let matches: Vec<Match> = matches.into_iter().filter(|m| which.in_time(m.start)).collect();
    log::info!("player profile: {} of {known} match(es) of account {}", matches.len(), player::masked(id));
    Ok(PlayerOverview {
        player: connected,
        rank,
        records: records(&matches),
        since,
        activity,
        matches: matches.into_iter().take(MATCHES_SHOWN).collect(),
        notes,
    })
}

// -- Deadlock Wrapped -------------------------------------------------------------

/// A teammate with the name and picture Steam shows.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Teammate {
    account_id: u32,
    name: String,
    avatar: Option<String>,
    matches: u32,
    wins: u32,
}

/// The ranks the year's rank journey names.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JourneyRanks {
    first: Option<RankBadge>,
    peak: Option<RankBadge>,
    last: Option<RankBadge>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Story {
    player: Player,
    /// The years there is a story for, newest first.
    years: Vec<i32>,
    /// `None` when no match of the year is known.
    year: Option<wrapped::Year>,
    /// The year is over; until then it is "so far".
    complete: bool,
    ranks: Option<JourneyRanks>,
    /// Strongest first; empty with too few matches.
    strengths: Vec<wrapped::Strength>,
    main_trait: Option<wrapped::Trait>,
    medals: wrapped::Medals,
    teammates: Vec<Teammate>,
}

/// The connected account's year: the newest one with matches, or `year`.
/// The matches are needed; every other part is left out when it cannot be
/// loaded, so the story is told without it.
#[tauri::command]
pub async fn player_wrapped(state: State<'_, AppState>, year: Option<i32>) -> CmdResult<Story> {
    let connected = read_player(&player_file(&state)).ok_or_else(|| CmdError::invalid("no Steam account is connected"))?;
    let id = connected.account_id;
    let history = state.http.json(&player::matches_url(id), HISTORY_TTL).await?;
    let matches = player::parse_matches(&history);
    let years = wrapped::years(&matches, util::local_offset_seconds);
    let now = util::now_unix();
    let wanted = year.or(years.first().copied()).unwrap_or_else(|| wrapped::local_time(now, util::local_offset_seconds(now)).year);
    let found = wrapped::year(&matches, wanted, util::local_offset_seconds);
    let mut story = Story {
        player: connected,
        years,
        complete: now >= year_start(wanted + 1),
        ranks: None,
        strengths: Vec::new(),
        main_trait: None,
        medals: wrapped::Medals::default(),
        teammates: Vec::new(),
        year: found,
    };
    let Some(year) = &story.year else { return Ok(story) };

    let (from, to) = (year_start(wanted), year_start(wanted + 1) - 1);
    // A quarter of an hour is soon enough for new matches to count.
    let ttl = Duration::from_secs(15 * 60);
    let (stats_url, mates_url, mine_url, everyone_url, ranks_url) =
        (wrapped::hero_stats_url(id, from, to), wrapped::mates_url(id, from, to), wrapped::metrics_url(id, from, to), wrapped::everyone_url(), player::ranks_url());
    let (stats, mates, mine, everyone, ranks) = futures_util::join!(
        state.http.json(&stats_url, ttl),
        state.http.json(&mates_url, ttl),
        state.http.json(&mine_url, ttl),
        state.http.json(&everyone_url, Duration::from_secs(3600)),
        state.http.json(&ranks_url, Duration::from_secs(24 * 3600)),
    );
    let left_out = |what: &str, e: &CmdError| log::warn!("wrapped: told without {what}: {}", e.message);
    match stats {
        Ok(json) => story.medals = wrapped::medals(&json),
        Err(e) => left_out("the medals", &e),
    }
    match (mine, everyone) {
        (Ok(mine), Ok(everyone)) if year.matches >= wrapped::TYPE_NEEDS => {
            story.strengths = wrapped::strengths(&mine, &everyone);
            story.main_trait = wrapped::main_trait(&story.strengths);
        }
        (Ok(_), Ok(_)) => log::info!("wrapped: {} match(es) are too few for a player type", year.matches),
        (Err(e), _) | (_, Err(e)) => left_out("the player type", &e),
    }
    match (&year.rank, ranks) {
        (Some(rank), Ok(json)) => {
            let badge = |b: u32| player::rank_badge(&json, b);
            story.ranks = Some(JourneyRanks { first: badge(rank.first), peak: badge(rank.peak), last: badge(rank.last) });
        }
        (Some(_), Err(e)) => left_out("the names of the ranks", &e),
        (None, _) => {}
    }
    let mates = match mates {
        Ok(json) => wrapped::mates(&json, id, 5),
        Err(e) => {
            left_out("the teammates", &e);
            Vec::new()
        }
    };
    if !mates.is_empty() {
        let ids: Vec<String> = mates.iter().map(|m| m.account_id.to_string()).collect();
        match state.http.json(&player::steam_profiles_url(&ids.join(",")), PROFILE_TTL).await {
            Ok(json) => {
                let names = player::parse_players(&json);
                // Someone Steam shows no name for is left out.
                story.teammates = mates
                    .iter()
                    .filter_map(|m| {
                        let who = names.iter().find(|p| p.account_id == m.account_id)?;
                        Some(Teammate { account_id: m.account_id, name: who.name.clone(), avatar: who.avatar.clone(), matches: m.matches, wins: m.wins })
                    })
                    .collect();
            }
            Err(e) => left_out("the teammates' names", &e),
        }
    }
    log::info!("wrapped: {wanted} of account {}: {} match(es), {} strength(s), {} teammate(s)", player::masked(id), year.matches, story.strengths.len(), story.teammates.len());
    Ok(story)
}

/// The largest picture that is saved.
const MAX_PICTURE: usize = 20 * 1024 * 1024;

/// Saves the picture of the year where the user chose to (a PNG).
#[tauri::command]
pub async fn save_picture(path: String, data: Vec<u8>) -> CmdResult<String> {
    let path = picture_path(&path, &data)?;
    let shown = path.display().to_string();
    tauri::async_runtime::spawn_blocking(move || std::fs::write(&path, &data))
        .await
        .map_err(|e| CmdError::new("internal", format!("the picture could not be saved: {e}")))?
        .map_err(|e| CmdError::new("io", format!("the picture could not be saved: {e}")))?;
    log::info!("a picture was saved to {shown}");
    Ok(shown)
}

/// Only a PNG, only under a `.png` name, only by its full path.
fn picture_path(path: &str, data: &[u8]) -> CmdResult<PathBuf> {
    if !data.starts_with(b"\x89PNG\r\n\x1a\n") || data.len() > MAX_PICTURE {
        return Err(CmdError::invalid("that is not a picture DCMM made"));
    }
    let mut path = PathBuf::from(path);
    if !path.is_absolute() || path.file_name().is_none() {
        return Err(CmdError::invalid("choose where to save the picture"));
    }
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) {
        let mut name = path.file_name().unwrap_or_default().to_os_string();
        name.push(".png");
        path.set_file_name(name);
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pictures_are_saved_and_always_as_png() {
        let png = b"\x89PNG\r\n\x1a\nrest";
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str| dir.path().join(name).display().to_string();
        assert_eq!(picture_path(&at("a.png"), png).unwrap(), dir.path().join("a.png"));
        assert_eq!(picture_path(&at("my.year"), png).unwrap(), dir.path().join("my.year.png"));
        assert!(picture_path("a.png", png).is_err(), "no full path");
        assert!(picture_path(&at("a.png"), b"MZ").is_err(), "no picture");
    }

    #[test]
    fn a_year_starts_at_new_year() {
        let start = year_start(2026);
        let t = wrapped::local_time(start, util::local_offset_seconds(start));
        assert_eq!((t.year, t.month, t.hour), (2026, 1, 0));
        let before = start - 1;
        assert_eq!(wrapped::local_time(before, util::local_offset_seconds(before)).year, 2025);
    }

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
