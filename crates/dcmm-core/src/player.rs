//! The player profile: which Steam account is the user's, and what the
//! community Deadlock API knows about it.
//!
//! An account is found in three ways: signing in through Steam (OpenID 2.0,
//! which tells DCMM the account's id and nothing else), the accounts Steam
//! remembers on this PC, or a search by name, id or profile link. DCMM never
//! sees a password, and everything it shows is what the API publishes for
//! the account's id.

use crate::vdf;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

use crate::deadlock_api::API_BASE;

/// SteamID64 of the individual account with account id 0.
const STEAM_ID_BASE: u64 = 76_561_197_960_265_728;

/// The account id (SteamID3) in a SteamID64, if it is a person's account.
pub fn account_of(steam_id: u64) -> Option<u32> {
    steam_id.checked_sub(STEAM_ID_BASE).and_then(|id| u32::try_from(id).ok()).filter(|id| *id != 0)
}

pub(crate) fn steam_id_of(account_id: u32) -> u64 {
    STEAM_ID_BASE + u64::from(account_id)
}

/// Where a Steam profile is on the web.
pub fn profile_url(account_id: u32) -> String {
    format!("https://steamcommunity.com/profiles/{}", steam_id_of(account_id))
}

/// How the account was connected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectedBy {
    /// Signed in on Steam's own page: it is the user's account.
    SignIn,
    /// Picked from the accounts Steam remembers on this PC.
    ThisPc,
    /// Found by name, id or link.
    Search,
}

/// The connected account, as DCMM remembers it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Player {
    pub account_id: u32,
    pub name: String,
    #[serde(default)]
    pub avatar: Option<String>,
    pub connected_by: ConnectedBy,
    #[serde(default)]
    pub connected_at: i64,
}

/// An id for the log: enough to tell two accounts apart, not the account.
pub fn masked(account_id: u32) -> String {
    let text = account_id.to_string();
    format!("…{}", &text[text.len().saturating_sub(3)..])
}

// -- accounts on this PC -------------------------------------------------------

/// A Steam account that has been signed in on this PC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalAccount {
    pub account_id: u32,
    /// The profile name (not the login name, which is private).
    pub name: String,
    /// The account Steam used last.
    pub most_recent: bool,
    pub last_login: i64,
}

/// Reads Steam's `config/loginusers.vdf`, the account used last first.
pub(crate) fn parse_login_users(text: &str) -> Vec<LocalAccount> {
    let Ok(root) = vdf::parse_root(text) else { return Vec::new() };
    let mut out: Vec<LocalAccount> = root
        .get("users")
        .and_then(vdf::Value::as_obj)
        .unwrap_or_default()
        .iter()
        .filter_map(|(id, user)| {
            let account_id = account_of(id.parse().ok()?)?;
            Some(LocalAccount {
                account_id,
                name: user.get_str("PersonaName").filter(|n| !n.trim().is_empty()).unwrap_or("Steam account").to_string(),
                most_recent: user.get_str("MostRecent") == Some("1"),
                last_login: user.get_str("Timestamp").and_then(|t| t.parse().ok()).unwrap_or(0),
            })
        })
        .collect();
    out.sort_by_key(|a| (!a.most_recent, std::cmp::Reverse(a.last_login)));
    out
}

/// The accounts Steam remembers under its folder.
pub fn local_accounts(steam_root: &Path) -> Vec<LocalAccount> {
    let file = steam_root.join("config").join("loginusers.vdf");
    match std::fs::read(&file) {
        Ok(bytes) => parse_login_users(&String::from_utf8_lossy(&bytes)),
        Err(e) => {
            log::info!("the accounts on this PC cannot be read from {}: {e}", file.display());
            Vec::new()
        }
    }
}

// -- finding an account ----------------------------------------------------------

/// What the user typed to find an account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayerQuery {
    Account(u32),
    Name(String),
}

/// Reads a SteamID64, an account id, a `[U:1:…]` id, a `STEAM_…` id, a
/// profile link or a name. The name in a custom link (`/id/name`) is searched for.
pub fn parse_query(text: &str) -> Option<PlayerQuery> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let after = |marker: &str| {
        text.to_ascii_lowercase()
            .find(marker)
            .map(|at| text[at + marker.len()..].split(['/', '?', '#']).next().unwrap_or_default().to_string())
            .filter(|part| !part.is_empty())
    };
    if let Some(id) = after("steamcommunity.com/profiles/") {
        return parse_query(&id).filter(|q| matches!(q, PlayerQuery::Account(_)));
    }
    if let Some(name) = after("steamcommunity.com/id/") {
        return Some(PlayerQuery::Name(name));
    }
    if let Some(id) = text.strip_prefix("[U:1:").and_then(|t| t.strip_suffix(']')).and_then(|t| t.parse().ok()) {
        return Some(PlayerQuery::Account(id));
    }
    if let Some((y, z)) = text.strip_prefix("STEAM_").and_then(|t| t.split_once(':')).and_then(|(_, t)| t.split_once(':')) {
        if let (Ok(y @ 0..=1), Ok(z)) = (y.parse::<u64>(), z.parse::<u64>()) {
            return u32::try_from(z * 2 + y).ok().map(PlayerQuery::Account);
        }
    }
    if text.chars().all(|c| c.is_ascii_digit()) {
        let number: u64 = text.parse().ok()?;
        if number > STEAM_ID_BASE {
            return account_of(number).map(PlayerQuery::Account);
        }
        // A short number is as likely a name ("1337"); an account id has more digits.
        if text.len() >= 6 {
            if let Ok(id) = u32::try_from(number) {
                return Some(PlayerQuery::Account(id));
            }
        }
    }
    Some(PlayerQuery::Name(text.chars().take(64).collect()))
}

// -- signing in through Steam (OpenID 2.0) ------------------------------------------

pub mod openid {
    //! The parts of "Sign in through Steam" that need no network. DCMM opens
    //! Steam's page in the browser with an address on this PC to come back
    //! to; Steam sends the browser there with the account's id, signed, and
    //! DCMM asks Steam whether that signature is its own.

    pub const ENDPOINT: &str = "https://steamcommunity.com/openid/login";
    const NS: &str = "http://specs.openid.net/auth/2.0";
    const SELECT: &str = "http://specs.openid.net/auth/2.0/identifier_select";
    const CLAIMED: &str = "https://steamcommunity.com/openid/id/";

    /// Percent-encodes a query value.
    pub fn encode(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        for b in text.bytes() {
            match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
                _ => out.push_str(&format!("%{b:02X}")),
            }
        }
        out
    }

    fn decode(text: &str) -> Option<String> {
        let bytes = text.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            match bytes[i] {
                b'+' => out.push(b' '),
                b'%' => {
                    let hex = bytes.get(i + 1..i + 3)?;
                    out.push(u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?);
                    i += 2;
                }
                b => out.push(b),
            }
            i += 1;
        }
        String::from_utf8(out).ok()
    }

    /// `a=1&b=2` as pairs; `None` when it is not valid.
    pub(crate) fn parse_pairs(query: &str) -> Option<Vec<(String, String)>> {
        query
            .split('&')
            .filter(|p| !p.is_empty())
            .map(|p| {
                let (k, v) = p.split_once('=').unwrap_or((p, ""));
                Some((decode(k)?, decode(v)?))
            })
            .collect()
    }

    fn form(pairs: &[(String, String)]) -> String {
        pairs.iter().map(|(k, v)| format!("{}={}", encode(k), encode(v))).collect::<Vec<_>>().join("&")
    }

    /// The address on this PC Steam sends the browser back to. `state` is a
    /// random value only this sign-in knows.
    pub fn return_to(port: u16, state: &str) -> String {
        format!("http://127.0.0.1:{port}/steam?state={state}")
    }

    /// Steam's sign-in page for this sign-in.
    pub fn login_url(port: u16, state: &str) -> String {
        let pairs: Vec<(String, String)> = [
            ("openid.ns", NS.to_string()),
            ("openid.mode", "checkid_setup".into()),
            ("openid.return_to", return_to(port, state)),
            ("openid.realm", format!("http://127.0.0.1:{port}/")),
            ("openid.identity", SELECT.into()),
            ("openid.claimed_id", SELECT.into()),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        format!("{ENDPOINT}?{}", form(&pairs))
    }

    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum Answer {
        /// The account Steam names. Not proven until [`is_valid`] says so
        /// for Steam's answer to `check`, the form to post to [`ENDPOINT`].
        Account { account_id: u32, check: String },
        /// The user closed Steam's page with Cancel.
        Cancelled,
        /// Not an answer to this sign-in.
        Refused(&'static str),
    }

    /// Reads what the browser brought back to `/steam?<query>`.
    pub fn read_answer(query: &str, port: u16, state: &str) -> Answer {
        let Some(pairs) = parse_pairs(query) else { return Answer::Refused("the answer cannot be read") };
        // A name given twice could mean one thing here and another to Steam.
        let mut names: Vec<&str> = pairs.iter().map(|(k, _)| k.as_str()).collect();
        names.sort_unstable();
        if names.windows(2).any(|w| w[0] == w[1]) {
            return Answer::Refused("the answer names a value twice");
        }
        let get = |name: &str| pairs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str()).unwrap_or_default();
        if get("state") != state {
            return Answer::Refused("the answer belongs to another sign-in");
        }
        match get("openid.mode") {
            "id_res" => {}
            "cancel" => return Answer::Cancelled,
            _ => return Answer::Refused("Steam reported an error"),
        }
        if get("openid.op_endpoint") != ENDPOINT || get("openid.return_to") != return_to(port, state) {
            return Answer::Refused("the answer is not from Steam's sign-in page");
        }
        let signed: Vec<&str> = get("openid.signed").split(',').collect();
        if !["op_endpoint", "claimed_id", "identity", "return_to", "response_nonce"].iter().all(|f| signed.contains(f)) {
            return Answer::Refused("the answer is not fully signed");
        }
        let claimed = get("openid.claimed_id");
        if claimed != get("openid.identity") {
            return Answer::Refused("the answer names two accounts");
        }
        let id = claimed.strip_prefix(CLAIMED).filter(|id| id.len() == 17 && id.bytes().all(|b| b.is_ascii_digit()));
        let Some(account_id) = id.and_then(|id| id.parse().ok()).and_then(super::account_of) else {
            return Answer::Refused("the answer names no Steam account");
        };
        let check: Vec<(String, String)> = pairs
            .iter()
            .filter(|(k, _)| k.starts_with("openid."))
            .map(|(k, v)| (k.clone(), if k == "openid.mode" { "check_authentication".to_string() } else { v.clone() }))
            .collect();
        Answer::Account { account_id, check: form(&check) }
    }

    /// Whether Steam confirmed the signature (its answer to the check).
    pub fn is_valid(body: &str) -> bool {
        body.lines().any(|l| l.trim() == "is_valid:true")
    }
}

// -- what the Deadlock API says ------------------------------------------------------

pub fn steam_profile_url(account_id: u32) -> String {
    steam_profiles_url(&account_id.to_string())
}

/// Several accounts at once: their ids with commas between them.
pub fn steam_profiles_url(account_ids: &str) -> String {
    format!("{API_BASE}/v1/players/steam?account_ids={account_ids}")
}

pub fn search_url(name: &str) -> String {
    // Players with few recent matches are found too.
    format!("{API_BASE}/v1/players/steam-search?search_query={}&limit=12&min_matches_played_last_30d=0", openid::encode(name))
}

pub fn rank_url(account_id: u32) -> String {
    format!("{API_BASE}/v1/players/{account_id}/rank")
}

pub fn ranks_url() -> String {
    format!("{API_BASE}/v1/assets/ranks?language=english")
}

/// Where the player's matches were, month by month.
pub fn region_url(account_id: u32) -> String {
    format!("{API_BASE}/v1/players/{account_id}/region")
}

pub fn matches_url(account_id: u32) -> String {
    format!("{API_BASE}/v1/players/{account_id}/match-history")
}

/// A Steam profile as the API knows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundPlayer {
    pub account_id: u32,
    pub name: String,
    pub avatar: Option<String>,
    pub recent_matches: u32,
}

pub fn parse_players(v: &Value) -> Vec<FoundPlayer> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            Some(FoundPlayer {
                account_id: u32::try_from(p.get("account_id")?.as_u64()?).ok()?,
                name: p.get("personaname").and_then(Value::as_str).unwrap_or("Unknown player").to_string(),
                avatar: ["avatarfull", "avatarmedium", "avatar"]
                    .iter()
                    .find_map(|k| p.get(*k).and_then(Value::as_str))
                    .filter(|u| u.starts_with("https://"))
                    .map(str::to_string),
                recent_matches: p.get("matches_played_last_30d").and_then(Value::as_u64).unwrap_or(0).min(u64::from(u32::MAX)) as u32,
            })
        })
        .collect()
}

/// A rank with its name, color and picture ("Oracle 4").
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RankBadge {
    /// `tier * 10 + subrank`.
    pub badge: u32,
    pub name: String,
    pub color: String,
    pub image: Option<String>,
}

/// The rank a badge stands for; `None` for 0 (unranked) or an unknown one.
pub fn rank_badge(ranks: &Value, badge: u32) -> Option<RankBadge> {
    let (tier, sub) = (badge / 10, badge % 10);
    if tier == 0 {
        return None;
    }
    let rank = ranks.as_array()?.iter().find(|r| r.get("tier").and_then(Value::as_u64) == Some(u64::from(tier)))?;
    let images = rank.get("images");
    let image = |k: String| images.and_then(|i| i.get(&k)).and_then(Value::as_str).filter(|u| u.starts_with("https://")).map(str::to_string);
    Some(RankBadge {
        badge,
        name: format!("{} {sub}", rank.get("name").and_then(Value::as_str).unwrap_or("Rank")).trim_end_matches(" 0").to_string(),
        color: rank
            .get("color")
            .and_then(Value::as_str)
            .filter(|c| c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit()))
            .unwrap_or("#9ca3af")
            .to_string(),
        image: image(format!("small_subrank{sub}")).or_else(|| image(format!("large_subrank{sub}"))).or_else(|| image("large".into())),
    })
}

/// The kind of a match, as the profile groups them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MatchKind {
    Standard,
    Ranked,
    StreetBrawl,
}

/// One match of the player.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Match {
    pub id: u64,
    pub start: i64,
    pub duration_s: u32,
    pub hero_id: u32,
    pub kind: MatchKind,
    pub won: bool,
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub souls: u32,
    pub last_hits: u32,
    pub denies: u32,
    pub hero_level: u32,
    /// The rank shown after a ranked match (`tier * 10 + subrank`).
    pub badge: Option<u32>,
}

/// When a match can have been: from 1970 to 2100, in seconds.
const POSSIBLE: std::ops::Range<i64> = 0..4_102_444_800;

/// Reads the match history, newest first. Matches against bots, private
/// lobbies, tutorials and matches that were not scored are left out.
pub fn parse_matches(v: &Value) -> Vec<Match> {
    let mut out: Vec<Match> = v
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| {
            let int = |k: &str| m.get(k).and_then(Value::as_i64);
            let count = |k: &str| int(k).unwrap_or(0).clamp(0, i64::from(u32::MAX)) as u32;
            let kind = match (int("game_mode")?, int("match_mode")?) {
                (4, 1 | 4) => MatchKind::StreetBrawl,
                (1, 1) => MatchKind::Standard,
                (1, 4) => MatchKind::Ranked,
                _ => return None,
            };
            // 0 invalid (also: not recorded), 1 win, 2 loss, 3 and 4 penalized, 5 not scored.
            if int("player_match_outcome") == Some(5) {
                return None;
            }
            Some(Match {
                id: m.get("match_id")?.as_u64()?,
                start: int("start_time").filter(|t| POSSIBLE.contains(t))?,
                duration_s: count("match_duration_s"),
                hero_id: count("hero_id"),
                kind,
                won: int("match_result")? == int("player_team")?,
                kills: count("player_kills"),
                deaths: count("player_deaths"),
                assists: count("player_assists"),
                souls: count("net_worth"),
                last_hits: count("last_hits"),
                denies: count("denies"),
                hero_level: count("hero_level"),
                badge: int("ranked_display_badge").filter(|b| *b > 0).and_then(|b| u32::try_from(b).ok()),
            })
        })
        .collect();
    out.sort_by_key(|m| std::cmp::Reverse((m.start, m.id)));
    out.dedup_by_key(|m| m.id);
    out
}

/// A player's record on one hero.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeroRecord {
    pub hero_id: u32,
    pub matches: u32,
    pub wins: u32,
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub souls: u64,
    pub last_hits: u64,
    pub denies: u64,
    pub time_s: u64,
}

/// What a set of matches adds up to.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Record {
    pub matches: u32,
    pub wins: u32,
    pub kills: u32,
    pub deaths: u32,
    pub assists: u32,
    pub souls: u64,
    pub time_s: u64,
    /// Matches won (positive) or lost (negative) in a row up to the newest.
    pub streak: i32,
    pub longest_wins: u32,
    pub longest_losses: u32,
    /// Most played first; more wins, then the lower id, on a tie.
    pub heroes: Vec<HeroRecord>,
}

/// Adds up matches (newest first, as [`parse_matches`] returns them).
pub fn record<'a>(matches: impl IntoIterator<Item = &'a Match>) -> Record {
    let mut r = Record::default();
    let mut heroes: BTreeMap<u32, HeroRecord> = BTreeMap::new();
    let mut run: i32 = 0;
    let mut newest_run_ended = false;
    for m in matches {
        r.matches += 1;
        r.wins += u32::from(m.won);
        r.kills = r.kills.saturating_add(m.kills);
        r.deaths = r.deaths.saturating_add(m.deaths);
        r.assists = r.assists.saturating_add(m.assists);
        r.souls += u64::from(m.souls);
        r.time_s += u64::from(m.duration_s);
        run = match (m.won, run) {
            (true, n) if n >= 0 => n + 1,
            (false, n) if n <= 0 => n - 1,
            (won, _) => {
                newest_run_ended = true;
                if won { 1 } else { -1 }
            }
        };
        if !newest_run_ended {
            r.streak = run;
        }
        r.longest_wins = r.longest_wins.max(run.max(0) as u32);
        r.longest_losses = r.longest_losses.max((-run).max(0) as u32);
        let h = heroes.entry(m.hero_id).or_insert_with(|| HeroRecord { hero_id: m.hero_id, ..HeroRecord::default() });
        h.matches += 1;
        h.wins += u32::from(m.won);
        h.kills = h.kills.saturating_add(m.kills);
        h.deaths = h.deaths.saturating_add(m.deaths);
        h.assists = h.assists.saturating_add(m.assists);
        h.souls += u64::from(m.souls);
        h.last_hits += u64::from(m.last_hits);
        h.denies += u64::from(m.denies);
        h.time_s += u64::from(m.duration_s);
    }
    r.heroes = heroes.into_values().collect();
    r.heroes.sort_by_key(|h| (std::cmp::Reverse((h.matches, h.wins)), h.hero_id));
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ids_are_converted_and_masked() {
        assert_eq!(account_of(76_561_197_960_265_729), Some(1));
        assert_eq!(account_of(76_561_198_000_000_000), Some(39_734_272));
        assert_eq!(steam_id_of(39_734_272), 76_561_198_000_000_000);
        assert_eq!((account_of(12), account_of(STEAM_ID_BASE), account_of(u64::MAX)), (None, None, None));
        assert_eq!(profile_url(1), "https://steamcommunity.com/profiles/76561197960265729");
        assert_eq!((masked(39_734_272), masked(7)), ("…272".to_string(), "…7".to_string()));
    }

    #[test]
    fn the_accounts_on_this_pc_are_read_without_their_login_names() {
        let text = r#""users"
{
	"76561197960265729" { "AccountName" "secret_login" "PersonaName" "Older" "MostRecent" "0" "Timestamp" "200" }
	"76561198000000000" { "AccountName" "other_login" "PersonaName" "Newest" "MostRecent" "1" "Timestamp" "100" }
	"76561197960265731" { "AccountName" "x" "PersonaName" "" "Timestamp" "300" }
	"not-an-id" { "PersonaName" "nobody" }
}"#;
        let found = parse_login_users(text);
        assert_eq!(found.iter().map(|a| (a.account_id, a.name.as_str(), a.most_recent)).collect::<Vec<_>>(), [(39_734_272, "Newest", true), (3, "Steam account", false), (1, "Older", false)]);
        assert!(!serde_json::to_string(&found).unwrap().contains("login\":\"") && !serde_json::to_string(&found).unwrap().contains("secret"));
        assert!(parse_login_users("").is_empty() && parse_login_users("\"users\" {").is_empty());
        assert!(local_accounts(Path::new("/nowhere")).is_empty());
    }

    #[test]
    fn an_account_is_recognised_however_it_is_written() {
        let account = |t: &str| parse_query(t);
        let id = Some(PlayerQuery::Account(39_734_272));
        for text in ["76561198000000000", " 39734272 ", "[U:1:39734272]", "STEAM_0:0:19867136", "STEAM_1:0:19867136", "https://steamcommunity.com/profiles/76561198000000000/", "steamcommunity.com/profiles/76561198000000000?xml=1", "https://steamcommunity.com/profiles/[U:1:39734272]"] {
            assert_eq!(account(text), id, "{text}");
        }
        let name = |n: &str| Some(PlayerQuery::Name(n.into()));
        assert_eq!(account("https://steamcommunity.com/id/SomeOne/"), name("SomeOne"));
        assert_eq!(account("1337"), name("1337"), "a short number is a name");
        assert_eq!(account("some one"), name("some one"));
        assert_eq!(account("https://steamcommunity.com/profiles/abc"), None);
        assert_eq!((account(""), account("  ")), (None, None));
    }

    const STATE: &str = "s3cret";
    fn answer(change: &[(&str, &str)]) -> String {
        let id = "https://steamcommunity.com/openid/id/76561198000000000";
        let mut pairs: Vec<(String, String)> = [
            ("state", STATE.to_string()),
            ("openid.ns", "http://specs.openid.net/auth/2.0".into()),
            ("openid.mode", "id_res".into()),
            ("openid.op_endpoint", openid::ENDPOINT.into()),
            ("openid.claimed_id", id.into()),
            ("openid.identity", id.into()),
            ("openid.return_to", openid::return_to(5123, STATE)),
            ("openid.response_nonce", "2026-12-23T00:00:00Zabc+/=".into()),
            ("openid.assoc_handle", "1234567890".into()),
            ("openid.signed", "signed,op_endpoint,claimed_id,identity,return_to,response_nonce,assoc_handle".into()),
            ("openid.sig", "W0u5DRbtHE1GG0ZKXjerUZDUGmc=".into()),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_string(), v))
        .collect();
        for (name, value) in change {
            if let Some(p) = pairs.iter_mut().find(|(k, _)| k == name) {
                p.1 = value.to_string();
            }
        }
        pairs.iter().map(|(k, v)| format!("{k}={}", openid::encode(v))).collect::<Vec<_>>().join("&")
    }

    #[test]
    fn steams_page_is_asked_to_come_back_to_this_pc() {
        let url = openid::login_url(5123, STATE);
        let (page, query) = url.split_once('?').unwrap();
        assert_eq!(page, "https://steamcommunity.com/openid/login");
        let pairs = openid::parse_pairs(query).unwrap();
        let get = |n: &str| pairs.iter().find(|(k, _)| k == n).unwrap().1.clone();
        assert_eq!(get("openid.mode"), "checkid_setup");
        assert_eq!(get("openid.return_to"), "http://127.0.0.1:5123/steam?state=s3cret");
        assert_eq!(get("openid.realm"), "http://127.0.0.1:5123/");
    }

    #[test]
    fn only_steams_answer_to_this_sign_in_names_an_account() {
        use openid::Answer;
        let Answer::Account { account_id, check } = openid::read_answer(&answer(&[]), 5123, STATE) else { panic!("accepted") };
        assert_eq!(account_id, 39_734_272);
        // Everything Steam signed goes back to it unchanged, only the mode differs.
        let sent = openid::parse_pairs(&check).unwrap();
        assert!(sent.contains(&("openid.mode".into(), "check_authentication".into())));
        assert!(sent.contains(&("openid.sig".into(), "W0u5DRbtHE1GG0ZKXjerUZDUGmc=".into())));
        assert!(sent.contains(&("openid.response_nonce".into(), "2026-12-23T00:00:00Zabc+/=".into())));
        assert!(sent.iter().all(|(k, _)| k.starts_with("openid.")));

        let refused = |change: &[(&str, &str)]| matches!(openid::read_answer(&answer(change), 5123, STATE), Answer::Refused(_));
        assert!(refused(&[("state", "guess")]));
        assert!(refused(&[("openid.op_endpoint", "https://example.com/openid/login")]));
        assert!(refused(&[("openid.return_to", "http://127.0.0.1:9/steam?state=s3cret")]));
        assert!(refused(&[("openid.claimed_id", "https://steamcommunity.com/openid/id/76561198000000001")]), "two accounts");
        assert!(refused(&[("openid.signed", "signed,op_endpoint")]), "the account is not signed");
        assert!(refused(&[("openid.mode", "error")]));
        for id in ["https://steamcommunity.com.example.com/openid/id/76561198000000000", "https://steamcommunity.com/openid/id/7656119800000000x", "http://steamcommunity.com/openid/id/76561198000000000", "https://steamcommunity.com/openid/id/00000000000000001"] {
            assert!(refused(&[("openid.claimed_id", id), ("openid.identity", id)]), "{id}");
        }
        assert!(matches!(openid::read_answer(&format!("{}&openid.mode=id_res", answer(&[])), 5123, STATE), Answer::Refused(_)), "a value given twice");
        assert!(matches!(openid::read_answer("state=%zz", 5123, STATE), Answer::Refused(_)));
        assert_eq!(openid::read_answer(&answer(&[("openid.mode", "cancel")]), 5123, STATE), Answer::Cancelled);
        assert!(openid::is_valid("ns:http://specs.openid.net/auth/2.0\nis_valid:true\n"));
        assert!(!openid::is_valid("ns:http://specs.openid.net/auth/2.0\nis_valid:false\n") && !openid::is_valid("x is_valid:true y"));
    }

    fn entry(id: u64, hero: u32, won: bool, extra: Value) -> Value {
        let mut m = json!({
            "match_id": id, "start_time": 1000 + id as i64, "match_duration_s": 1800, "hero_id": hero, "hero_level": 30,
            "game_mode": 1, "match_mode": 1, "player_team": 1, "match_result": u8::from(won), "player_match_outcome": 0,
            "player_kills": 6, "player_deaths": 3, "player_assists": 9, "net_worth": 40000, "last_hits": 100, "denies": 2,
            "ranked_display_badge": null
        });
        for (k, v) in extra.as_object().unwrap() {
            m[k] = v.clone();
        }
        m
    }

    #[test]
    fn matches_are_read_newest_first_and_what_is_no_match_is_left_out() {
        let v = json!([
            entry(1, 7, true, json!({})),
            entry(3, 7, false, json!({ "match_mode": 4, "ranked_display_badge": 84 })),
            entry(2, 5, true, json!({ "game_mode": 4 })),
            entry(3, 7, false, json!({ "match_mode": 4 })),
            entry(4, 7, true, json!({ "match_mode": 3 })),
            entry(5, 7, true, json!({ "player_match_outcome": 5 })),
            { "match_id": 6 }
        ]);
        let found = parse_matches(&v);
        assert_eq!(found.iter().map(|m| (m.id, m.kind, m.won, m.badge)).collect::<Vec<_>>(), [(3, MatchKind::Ranked, false, Some(84)), (2, MatchKind::StreetBrawl, true, None), (1, MatchKind::Standard, true, None)]);
        assert!(parse_matches(&json!({ "error": "x" })).is_empty());
    }

    #[test]
    fn a_record_counts_streaks_and_heroes() {
        // Oldest to newest: W W W L L W W
        let wins = [true, true, true, false, false, true, true];
        let v: Vec<Value> = wins.iter().enumerate().map(|(i, w)| entry(i as u64 + 1, if i < 4 { 7 } else { 5 }, *w, json!({}))).collect();
        let r = record(&parse_matches(&json!(v)));
        assert_eq!((r.matches, r.wins, r.streak, r.longest_wins, r.longest_losses), (7, 5, 2, 3, 2));
        assert_eq!((r.kills, r.deaths, r.assists, r.time_s), (42, 21, 63, 12_600));
        assert_eq!(r.heroes.iter().map(|h| (h.hero_id, h.matches, h.wins)).collect::<Vec<_>>(), [(7, 4, 3), (5, 3, 2)]);
        let lost: Vec<Value> = (1..4).map(|i| entry(i, 7, false, json!({}))).collect();
        assert_eq!(record(&parse_matches(&json!(lost))).streak, -3);
        assert_eq!(record(&[]), Record::default());
    }

    #[test]
    fn profiles_and_ranks_are_read() {
        let v = json!([{ "account_id": 5, "personaname": "Someone", "avatar": "https://a/s.jpg", "avatarfull": "https://a/f.jpg", "matches_played_last_30d": 4 }, { "account_id": 6, "avatarfull": "http://plain" }, {}]);
        let found = parse_players(&v);
        assert_eq!(found.len(), 2);
        assert_eq!((found[0].name.as_str(), found[0].avatar.as_deref(), found[0].recent_matches), ("Someone", Some("https://a/f.jpg"), 4));
        assert_eq!(found[1].avatar, None);
        let ranks = json!([{ "tier": 0, "name": "Obscurus", "color": "#333333", "images": {} }, { "tier": 8, "name": "Oracle", "color": "#955138", "images": { "large": "https://r/8.png", "large_subrank4": "https://r/84.png" } }]);
        let r = rank_badge(&ranks, 84).unwrap();
        assert_eq!((r.name.as_str(), r.color.as_str(), r.image.as_deref()), ("Oracle 4", "#955138", Some("https://r/84.png")));
        assert_eq!((rank_badge(&ranks, 0), rank_badge(&ranks, 51)), (None, None));
        assert!(search_url("a b&c").contains("search_query=a%20b%26c&"));
    }
}
