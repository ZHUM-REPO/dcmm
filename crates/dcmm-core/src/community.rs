//! The public list of community servers.
//!
//! Nearly all of them run Deadworks, and that project publishes two lists:
//! the servers Steam knows that carry its mark, and those that registered
//! themselves with it, which adds their country. Steam's list says who is up;
//! without the other one only the countries are missing. The names and maps in
//! both are written by whoever runs a server, so nothing in them is believed.
//!
//! Most entries are no servers to play on: whoever starts a game of their own
//! with the Deadworks launcher is on Steam's list as well, under the name every
//! game has until somebody gives it another. On an evening in December 2026
//! those were 44 of 48, and none of them answered from outside.
//!
//! How a server is found and what its marks mean is described at
//! <https://docs.deadworks.net/guides/content-discovery/>.

use crate::util;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::net::SocketAddr;

pub const STEAM_URL: &str = "https://api.deadworks.net/api/steam/servers?deadworks=1";
pub const REGISTERED_URL: &str = "https://api.deadworks.net/api/servers";

/// Far more than there are; a longer list is cut.
const MOST: usize = 500;

/// Every such server has this mark.
const MARK: &str = "dw1";
/// Its host does not want it to be listed.
const UNLISTED: &str = "dwu";
/// Followed by a number for its set of addons.
const ADDONS: &str = "dwa";
/// What a server is called until its host gives it a name.
const UNNAMED: &str = "Deadlock";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunityServer {
    /// Where it is joined.
    pub address: String,
    /// Where it is asked what goes on there; nearly always the same.
    pub asked_at: String,
    pub name: String,
    pub map: String,
    pub players: u32,
    pub max_players: u32,
    /// Besides the players.
    pub bots: u32,
    /// Two letters, when it registered itself.
    pub country: Option<String>,
    /// Players need files of the server's own, besides the map.
    pub addons: bool,
    /// A game somebody started on their own PC: it has no name of its own, and
    /// nobody registered it.
    pub at_home: bool,
}

/// Text that somebody else wrote, for one line.
fn line(value: &Value, longest: usize) -> String {
    let text: String = value.as_str().unwrap_or_default().chars().filter(|c| !c.is_control()).take(longest).collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn number(value: &Value) -> u32 {
    value.as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or(0)
}

fn country(value: &Value) -> Option<String> {
    value.as_str().map(str::trim).filter(|c| c.len() == 2 && c.bytes().all(|b| b.is_ascii_alphabetic())).map(str::to_ascii_uppercase)
}

/// Where a server is asked and where it is joined, which can be another port.
/// Steam knows a server by its number; one in somebody's home network is not
/// on the internet.
fn places(at: &Value, game_port: &Value) -> Option<(String, String)> {
    let asked: SocketAddr = at.as_str()?.trim().parse().ok()?;
    if asked.port() == 0 || !util::is_public(asked.ip()) {
        return None;
    }
    let port = game_port.as_u64().and_then(|p| u16::try_from(p).ok()).filter(|p| *p > 0).unwrap_or(asked.port());
    Some((asked.to_string(), SocketAddr::new(asked.ip(), port).to_string()))
}

/// Both lists as one, those with most players first.
pub fn list(steam: &Value, registered: Option<&Value>) -> Vec<CommunityServer> {
    let servers = |v: &Value| v.get("servers").and_then(Value::as_array).cloned().unwrap_or_default();
    let countries: HashMap<String, String> = registered
        .map(servers)
        .unwrap_or_default()
        .iter()
        .filter_map(|s| {
            let country = country(&s["country"])?;
            let at = [&s["raw_address"], &s["address"]].into_iter().find_map(|a| a.as_str().filter(|a| !a.is_empty()))?;
            Some((at.to_string(), country))
        })
        .collect();
    let mut seen = std::collections::HashSet::new();
    let mut all: Vec<CommunityServer> = servers(steam)
        .iter()
        .filter_map(|s| {
            let marks: Vec<&str> = s["gametype"].as_str()?.split(',').map(str::trim).collect();
            if !marks.contains(&MARK) || marks.contains(&UNLISTED) {
                return None;
            }
            let (asked_at, address) = places(&s["addr"], &s["gameport"])?;
            if !seen.insert(address.clone()) {
                return None;
            }
            let name = line(&s["name"], 120);
            let country = countries.get(&asked_at).cloned();
            Some(CommunityServer {
                at_home: country.is_none() && name.eq_ignore_ascii_case(UNNAMED),
                name: if name.is_empty() { address.clone() } else { name },
                map: line(&s["map"], 80),
                players: number(&s["players"]),
                max_players: number(&s["max_players"]),
                bots: number(&s["bots"]),
                country,
                addons: marks.iter().any(|m| m.strip_prefix(ADDONS).is_some_and(|digest| !digest.is_empty())),
                address,
                asked_at,
            })
        })
        .collect();
    all.sort_by(|a, b| a.at_home.cmp(&b.at_home).then(b.players.cmp(&a.players)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    all.truncate(MOST);
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn steam() -> Value {
        json!({ "total": 7, "servers": [
            { "addr": "203.0.113.5:27015", "gameport": 27015, "steamid": "9001", "name": "Climb  \u{1}Tower", "players": 3, "max_players": 16, "bots": 1, "map": "climb_a", "gametype": "dw1,insecure" },
            { "addr": "203.0.113.6:27016", "gameport": 27015, "steamid": "9002", "name": "Arena", "players": 9, "max_players": 31, "bots": 0, "map": "dl_midtown", "gametype": "empty,dw1,dwa57d9ffc1,insecure" },
            { "addr": "203.0.113.7:27015", "gameport": 27015, "name": "Not on any list, please", "players": 1, "max_players": 2, "map": "x", "gametype": "dw1,dwu" },
            { "addr": "203.0.113.8:27015", "gameport": 27015, "name": "Another kind", "players": 1, "max_players": 2, "map": "x", "gametype": "xdw1" },
            { "addr": "somewhere", "name": "No address", "gametype": "dw1" },
            { "addr": "192.168.1.20:27015", "gameport": 27015, "name": "At home", "gametype": "dw1" },
            { "addr": "203.0.113.5:27015", "gameport": 27015, "name": "Twice", "gametype": "dw1" }
        ] })
    }

    #[test]
    fn both_lists_become_one() {
        let registered = json!({ "servers": [
            { "raw_address": "203.0.113.5:27015", "address": "climb.example.com:27015", "country": "lt" },
            { "raw_address": "", "address": "203.0.113.6:27016", "country": "Germany" },
            { "raw_address": "198.51.100.1:1", "country": "US", "name": "Only registered" }
        ] });
        let all = list(&steam(), Some(&registered));
        assert_eq!(all.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["Arena", "Climb Tower"], "marked, listed, with an address, once, and most players first");
        assert_eq!((all[0].address.as_str(), all[0].asked_at.as_str(), all[0].addons), ("203.0.113.6:27015", "203.0.113.6:27016", true));
        assert_eq!(all[0].country, None, "what is no code of a country is none");
        assert_eq!((all[1].players, all[1].bots, all[1].addons, all[1].country.as_deref()), (3, 1, false, Some("LT")));
    }

    #[test]
    fn games_people_host_at_home_are_told_apart() {
        let game = |addr: &str, name: &str, players: u32| json!({ "addr": addr, "name": name, "players": players, "max_players": 16, "map": "dl_midtown", "gametype": "dw1,insecure" });
        let steam = json!({ "servers": [
            game("203.0.113.40:27311", "Deadlock", 1),
            game("203.0.113.41:27015", "Puddle Tag", 0),
            game("203.0.113.42:27015", "Deadlock", 4),
            game("203.0.113.43:27015", "Deadlock for friends", 0)
        ] });
        let registered = json!({ "servers": [{ "raw_address": "203.0.113.42:27015", "country": "SE" }] });
        let all = list(&steam, Some(&registered));
        let seen: Vec<(&str, bool)> = all.iter().map(|s| (s.address.as_str(), s.at_home)).collect();
        assert_eq!(seen, [("203.0.113.42:27015", false), ("203.0.113.43:27015", false), ("203.0.113.41:27015", false), ("203.0.113.40:27311", true)], "they come last, whoever plays there");
    }

    #[test]
    fn nonsense_makes_no_list() {
        assert!(list(&json!(null), None).is_empty());
        assert!(list(&json!({ "servers": {} }), Some(&json!([1]))).is_empty());
        let many: Vec<Value> = (0..700).map(|i| json!({ "addr": format!("203.0.113.9:{}", 1000 + i), "name": i.to_string(), "gametype": "dw1" })).collect();
        assert_eq!(list(&json!({ "servers": many }), None).len(), MOST);
    }
}
