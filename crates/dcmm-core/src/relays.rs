//! Choosing where Deadlock may look for servers.
//!
//! Matches of Valve's games run through relays in many cities. A game measures
//! the way to each of them and is put where the way is short. With the relays
//! of a city blocked, that city drops out. Valve publishes the list
//! (`ISteamApps/GetSDRConfig`); the blocks are rules of Windows' firewall, one
//! per city, for Deadlock's program only. This is the player's Deadlock Server
//! Blocker, brought into DCMM.
//!
//! This module reads the list, sorts the cities into regions, reads the rules
//! that are there, and says which commands bring them to what the player
//! chose. Changing them needs an administrator, which is the shell's part.

use crate::error::{Error, Result};
use crate::game::GAME_EXECUTABLES;
use crate::util::is_public;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, Ipv4Addr};

/// Deadlock's list first; the one of CS2 names the same relays.
pub const APPS: [u32; 2] = [crate::DEADLOCK_APP_ID, 730];
/// How DCMM's rules begin. Nothing else is ever changed or deleted.
pub(crate) const RULE_PREFIX: &str = "DCMM Server Picker - ";
/// The rules of the Deadlock Server Blocker, for all programs.
pub(crate) const BLOCKER_PREFIX: &str = "Deadlock Server Blocker - ";
/// No city has anywhere near as many relays.
const MAX_RELAYS: usize = 400;

pub fn list_url(app: u32) -> String {
    format!("https://api.steampowered.com/ISteamApps/GetSDRConfig/v1/?appid={app}")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Region {
    Europe,
    MiddleEast,
    Africa,
    Asia,
    China,
    Oceania,
    NorthAmerica,
    SouthAmerica,
    Other,
}

use Region::*;

/// Names in Valve's descriptions ("Frankfurt (Germany)"), as whole words. The
/// first region that has one counts: the Gulf before Europe and Asia, and
/// Asia before China so that Hong Kong stays there.
const PLACES: &[(Region, &[&str])] = &[
    (MiddleEast, &["united arab emirates", "uae", "dubai", "abu dhabi", "bahrain", "manama", "saudi arabia", "riyadh", "jeddah", "dammam", "qatar", "doha", "kuwait", "oman", "muscat", "israel", "tel aviv", "jordan", "amman", "iraq", "baghdad"]),
    (Europe, &[
        "netherlands", "amsterdam", "germany", "frankfurt", "falkenstein", "berlin", "munich", "united kingdom", "uk", "england", "london", "france", "paris", "marseille", "spain", "madrid", "barcelona", "sweden", "stockholm", "finland", "helsinki", "austria", "vienna",
        "poland", "warsaw", "luxembourg", "italy", "milan", "rome", "romania", "bucharest", "belgium", "brussels", "denmark", "copenhagen", "norway", "oslo", "ireland", "dublin", "portugal", "lisbon", "czech republic", "czechia", "prague", "switzerland", "zurich",
        "hungary", "budapest", "bulgaria", "sofia", "greece", "athens", "turkey", "istanbul", "ukraine", "kyiv", "russia", "moscow", "st petersburg",
    ]),
    (Africa, &["south africa", "johannesburg", "cape town", "egypt", "cairo", "nigeria", "lagos", "kenya", "nairobi", "morocco"]),
    (Oceania, &["australia", "sydney", "melbourne", "perth", "brisbane", "new zealand", "auckland"]),
    (SouthAmerica, &["brazil", "sao paulo", "rio de janeiro", "chile", "santiago", "peru", "lima", "argentina", "buenos aires", "colombia", "bogota"]),
    (NorthAmerica, &[
        "united states", "usa", "canada", "toronto", "montreal", "mexico", "virginia", "sterling", "ashburn", "california", "los angeles", "washington", "seattle", "moses lake", "georgia", "atlanta", "texas", "dallas", "illinois", "chicago", "oklahoma", "new york",
        "new jersey", "florida", "miami", "oregon", "arizona", "nevada", "colorado", "denver", "utah", "ohio",
    ]),
    (Asia, &[
        "hong kong", "singapore", "japan", "tokyo", "osaka", "korea", "seoul", "philippines", "manila", "taiwan", "taipei", "thailand", "bangkok", "malaysia", "kuala lumpur", "indonesia", "jakarta", "vietnam", "india", "mumbai", "chennai", "delhi", "bangalore",
        "hyderabad", "pune", "pakistan", "karachi", "kazakhstan", "almaty",
    ]),
    (China, &["china", "guangzhou", "shanghai", "tianjin", "chengdu", "wuhan", "beijing", "shenzhen", "hangzhou", "zhejiang", "guangdong", "perfect world"]),
];

/// The first three letters of a code, where the description says nothing.
const CODES: &[(Region, &[&str])] = &[
    (Europe, &["ams", "fra", "fsn", "hel", "lhr", "lux", "mad", "par", "sto", "vie", "waw", "ist"]),
    (MiddleEast, &["dxb", "auh", "bah", "ruh", "jed", "doh"]),
    (Africa, &["jnb", "cpt"]),
    (Asia, &["hkg", "sgp", "tyo", "seo", "icn", "bom", "bom2", "maa", "del"]),
    (China, &["can", "ctu", "sha", "tsn", "pek"]),
    (Oceania, &["syd", "mel"]),
    (NorthAmerica, &["atl", "dfw", "eat", "iad", "lax", "okc", "ord", "sea", "mia", "yyz"]),
    (SouthAmerica, &["gru", "lim", "scl", "eze", "bog"]),
];

/// "São Paulo (Brazil)" → " sao paulo brazil "
fn words(text: &str) -> String {
    let plain: String = text
        .chars()
        .map(|c| match c.to_lowercase().next().unwrap_or(c) {
            'ã' | 'á' | 'à' | 'â' | 'ä' | 'å' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c if c.is_alphabetic() => c,
            _ => ' ',
        })
        .collect();
    format!(" {} ", plain.split_whitespace().collect::<Vec<_>>().join(" "))
}

fn region_of(code: &str, name: &str) -> Region {
    let words = words(name);
    if let Some((region, _)) = PLACES.iter().find(|(_, names)| names.iter().any(|place| words.contains(&format!(" {place} ")))) {
        return *region;
    }
    if code.starts_with("pw") {
        return China;
    }
    let start = code.get(..3).unwrap_or(code);
    CODES.iter().find(|(_, codes)| codes.contains(&start)).map_or(Other, |(region, _)| *region)
}

/// By Valve's position on the map (length and width in degrees), for a place
/// nobody has a name for yet. Rough boxes; the Gulf first.
fn region_at(longitude: f64, latitude: f64) -> Option<Region> {
    const BOXES: [(Region, [f64; 4]); 7] = [
        (MiddleEast, [12.0, 38.0, 34.0, 63.0]),
        (Europe, [34.0, 72.0, -25.0, 45.0]),
        (Africa, [-36.0, 38.0, -20.0, 52.0]),
        (Oceania, [-50.0, -10.0, 110.0, 180.0]),
        (Asia, [-11.0, 60.0, 60.0, 150.0]),
        (SouthAmerica, [-56.0, 13.0, -92.0, -30.0]),
        (NorthAmerica, [7.0, 72.0, -170.0, -50.0]),
    ];
    if latitude == 0.0 && longitude == 0.0 {
        return None;
    }
    BOXES.iter().find(|(_, [south, north, west, east])| (*south..=*north).contains(&latitude) && (*west..=*east).contains(&longitude)).map(|(region, _)| *region)
}

/// A city with relays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Location {
    /// Valve's code: `fra`.
    pub code: String,
    pub name: String,
    pub region: Region,
    pub relays: Vec<IpAddr>,
}

/// Valve's list as DCMM keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Relays {
    pub revision: u64,
    /// When it was fetched (seconds since 1970).
    pub fetched: i64,
    pub locations: Vec<Location>,
}

/// A code becomes part of a rule's name and of a command.
fn is_code(code: &str) -> bool {
    !code.is_empty() && code.len() <= 16 && code.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// Reads Valve's list. An entry that is not as expected is left out; the
/// others still count.
pub fn parse(root: &Value, fetched: i64) -> Result<Relays> {
    struct Found {
        location: Location,
        at: Option<(f64, f64)>,
    }
    let pops = root["pops"].as_object().ok_or_else(|| Error::invalid("Valve's answer has no list of relays in it"))?;
    let mut found: Vec<Found> = Vec::new();
    for (code, pop) in pops {
        if !is_code(code) {
            log::warn!("relays: an entry with an unusual code is left out");
            continue;
        }
        let list = |key: &str| pop[key].as_array().map_or(&[][..], Vec::as_slice);
        let relays: BTreeSet<IpAddr> = list("relays")
            .iter()
            .flat_map(|relay| [&relay["ipv4"], &relay["ipv6"]])
            .filter_map(|ip| ip.as_str()?.trim().parse().ok())
            .filter(|ip| is_public(*ip))
            .take(MAX_RELAYS)
            .collect();
        if relays.is_empty() {
            log::debug!("relays: {code} has no relay to block");
            continue;
        }
        let name: String = pop["desc"].as_str().unwrap_or_default().trim().chars().filter(|c| !c.is_control()).take(80).collect();
        let name = if name.is_empty() { code.to_uppercase() } else { name };
        let other_codes = list("aliases").iter().filter_map(Value::as_str);
        let region = std::iter::once(code.as_str()).chain(other_codes).map(|code| region_of(code, &name)).find(|r| *r != Other).unwrap_or(Other);
        let at = list("geo").first().and_then(Value::as_f64).zip(list("geo").get(1).and_then(Value::as_f64));
        found.push(Found { location: Location { code: code.clone(), name, region, relays: relays.into_iter().collect() }, at });
    }
    if found.is_empty() {
        return Err(Error::invalid("Valve's list of relays has no relay in it"));
    }
    // Some positions are known to be wrong. They count only for places that
    // nothing else is known of, and only while most of the others are right.
    let known: Vec<bool> = found
        .iter()
        .filter(|f| f.location.region != Other)
        .filter_map(|f| f.at.map(|(x, y)| region_at(x, y) == Some(if f.location.region == China { Asia } else { f.location.region })))
        .collect();
    let right = known.iter().filter(|right| **right).count();
    if known.len() >= 5 && right * 10 >= known.len() * 7 {
        for f in found.iter_mut().filter(|f| f.location.region == Other) {
            if let Some(region) = f.at.and_then(|(x, y)| region_at(x, y)) {
                log::info!("relays: {} ({}) is sorted by its position", f.location.code, f.location.name);
                f.location.region = region;
            }
        }
    }
    let mut locations: Vec<Location> = found.into_iter().map(|f| f.location).collect();
    locations.sort_by(|a, b| (a.region, &a.name, &a.code).cmp(&(b.region, &b.name, &b.code)));
    Ok(Relays { revision: root["revision"].as_u64().unwrap_or_default(), fetched, locations })
}

/// The matches a player had in each place, from the Deadlock API's months
/// (`/v1/players/<id>/region`). It names data centers (`fra2`, `hel-hetz`):
/// what comes after the city's code is left away.
pub fn played(answer: &Value, relays: &Relays, since: i64) -> BTreeMap<String, u64> {
    let place = |center: &str| {
        let city = center.trim().split('-').next().unwrap_or_default().to_ascii_lowercase();
        let short = city.trim_end_matches(|c: char| c.is_ascii_digit()).to_string();
        [city, short].into_iter().find(|code| relays.locations.iter().any(|l| l.code == *code))
    };
    let mut out = BTreeMap::new();
    for month in answer["history"].as_array().into_iter().flatten() {
        if month["month"].as_i64().unwrap_or_default() < since {
            continue;
        }
        if let Some(code) = month["datacenter"].as_str().and_then(|centers| centers.split(',').find_map(place)) {
            *out.entry(code).or_default() += month["matches"].as_u64().unwrap_or_default();
        }
    }
    out
}

/// From one address to another, as rules name them.
type Span = (IpAddr, IpAddr);

/// `1.2.3.4`, `1.2.3.4-1.2.3.9`, `1.2.3.0/255.255.255.0` or `2a01::/32`.
fn read_span(text: &str) -> Option<Span> {
    if let Some((from, to)) = text.split_once('-') {
        return Some((from.parse().ok()?, to.parse().ok()?));
    }
    let Some((ip, mask)) = text.split_once('/') else {
        let ip = text.parse().ok()?;
        return Some((ip, ip));
    };
    match ip.parse().ok()? {
        IpAddr::V4(ip) => {
            let bits = match mask.parse::<u32>() {
                Ok(length) => u32::MAX.checked_shl(32u32.checked_sub(length)?).unwrap_or(0),
                Err(_) => u32::from(mask.parse::<Ipv4Addr>().ok()?),
            };
            let first = u32::from(ip) & bits;
            Some((IpAddr::V4(first.into()), IpAddr::V4((first | !bits).into())))
        }
        IpAddr::V6(ip) => {
            let bits = u128::MAX.checked_shl(128u32.checked_sub(mask.parse().ok()?)?).unwrap_or(0);
            let first = u128::from(ip) & bits;
            Some((IpAddr::V6(first.into()), IpAddr::V6((first | !bits).into())))
        }
    }
}

/// A rule of the firewall that blocks a city.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub code: String,
    /// One of the Deadlock Server Blocker, for every program.
    pub blockers: bool,
    pub active: bool,
    pub program: Option<String>,
    addresses: Vec<Span>,
}

impl Rule {
    fn covers(&self, ip: IpAddr) -> bool {
        self.addresses.iter().any(|(from, to)| from.is_ipv4() == ip.is_ipv4() && (*from..=*to).contains(&ip))
    }
}

/// Reads a rule as Windows keeps it in the registry:
/// `v2.32|Action=Block|Active=TRUE|Dir=Out|RA4=1.2.3.4|App=C:\…|Name=…|`.
/// `None`: another program's rule.
pub fn read_rule(text: &str) -> Option<Rule> {
    let mut rule = Rule { code: String::new(), blockers: false, active: false, program: None, addresses: Vec::new() };
    let mut blocks = false;
    for (key, value) in text.split('|').filter_map(|part| part.split_once('=')) {
        match key {
            "Name" => {
                let (code, blockers) = match (value.strip_prefix(RULE_PREFIX), value.strip_prefix(BLOCKER_PREFIX)) {
                    (Some(code), _) => (code, false),
                    (_, Some(code)) => (code, true),
                    _ => return None,
                };
                if !is_code(code) {
                    return None;
                }
                (rule.code, rule.blockers) = (code.to_string(), blockers);
            }
            "Action" => blocks = value.eq_ignore_ascii_case("block"),
            "Active" => rule.active = value.eq_ignore_ascii_case("true"),
            "App" => rule.program = Some(value.to_string()),
            "RA4" | "RA6" => rule.addresses.extend(read_span(value)),
            _ => {}
        }
    }
    (blocks && !rule.code.is_empty()).then_some(rule)
}

/// How a city stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Block {
    Open,
    /// By DCMM, for Deadlock.
    Dcmm,
    /// By the Deadlock Server Blocker, for every program.
    Blocker,
    /// By DCMM, but Valve has added relays since, or the game has moved.
    Outdated,
}

/// Whether two Windows paths name one file.
fn same_path(a: &str, b: &str) -> bool {
    let plain = |p: &str| p.replace('/', "\\").to_lowercase();
    plain(a) == plain(b)
}

pub fn block_of(location: &Location, rules: &[Rule], program: &str) -> Block {
    let mut own = rules.iter().filter(|r| r.code == location.code && r.active && !r.blockers);
    if let Some(rule) = own.next() {
        let whole = location.relays.iter().all(|ip| rule.covers(*ip));
        return if whole && rule.program.as_deref().is_some_and(|p| same_path(p, program)) { Block::Dcmm } else { Block::Outdated };
    }
    if rules.iter().any(|r| r.code == location.code && r.active && r.blockers) {
        return Block::Blocker;
    }
    Block::Open
}

/// What an administrator is asked to do. DCMM starts itself again for that,
/// with the plan in a file; the helper reads it with [`Plan::read`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Plan {
    /// Deadlock's own program: the rules are for it alone.
    pub program: String,
    /// The rules to write, by code.
    pub block: BTreeMap<String, BTreeSet<IpAddr>>,
    /// Rules of DCMM to delete first: of places to open, and those that are
    /// written anew.
    pub delete: BTreeSet<String>,
    /// Rules of the Deadlock Server Blocker to delete.
    pub delete_blockers: BTreeSet<String>,
}

impl Plan {
    /// The way from the rules that are there to `wanted`. What is right
    /// already is left alone, and so is a block of the Deadlock Server
    /// Blocker unless DCMM is to `take_over`. `None`: nothing to do.
    pub fn new(relays: &Relays, rules: &[Rule], program: &str, wanted: &BTreeSet<String>, take_over: bool) -> Result<Option<Plan>> {
        if relays.locations.iter().all(|l| wanted.contains(&l.code)) {
            return Err(Error::invalid("Leave at least one place open: Deadlock needs a relay to connect through."));
        }
        let mut plan = Plan { program: program.to_string(), ..Plan::default() };
        for location in relays.locations.iter().filter(|l| wanted.contains(&l.code)) {
            let anew = match block_of(location, rules, program) {
                Block::Dcmm => false,
                Block::Blocker => take_over,
                Block::Open | Block::Outdated => true,
            };
            if anew {
                plan.block.insert(location.code.clone(), location.relays.iter().copied().collect());
            }
        }
        for rule in rules {
            let goes = !wanted.contains(&rule.code) || (plan.block.contains_key(&rule.code) && (!rule.blockers || take_over));
            if goes {
                if rule.blockers { &mut plan.delete_blockers } else { &mut plan.delete }.insert(rule.code.clone());
            }
        }
        plan.done()
    }

    /// No rule of DCMM's any more, for taking DCMM off the PC. `None`: there
    /// is none.
    pub fn nothing_blocked(rules: &[Rule]) -> Result<Option<Plan>> {
        Plan { delete: rules.iter().filter(|r| !r.blockers).map(|r| r.code.clone()).collect(), ..Plan::default() }.done()
    }

    fn done(self) -> Result<Option<Plan>> {
        self.check()?;
        Ok((!self.block.is_empty() || !self.delete.is_empty() || !self.delete_blockers.is_empty()).then_some(self))
    }

    /// The plan as text, and its fingerprint for the helper's command line:
    /// what the player said Yes to is what is read.
    pub fn write(&self) -> (String, String) {
        let text = serde_json::to_string(self).expect("a plan is plain data");
        let print = fingerprint(&text);
        (text, print)
    }

    /// What the helper reads, with an administrator's rights: everything is
    /// looked at again, whoever wrote it.
    pub fn read(text: &str, print: &str) -> Result<Plan> {
        if fingerprint(text) != print {
            return Err(Error::invalid("the plan for the firewall was changed on its way"));
        }
        let plan: Plan = serde_json::from_str(text).map_err(|e| Error::invalid(format!("the plan for the firewall could not be read: {e}")))?;
        plan.check()?;
        Ok(plan)
    }

    fn check(&self) -> Result<()> {
        let codes = self.block.keys().chain(&self.delete).chain(&self.delete_blockers);
        if let Some(code) = codes.into_iter().find(|code| !is_code(code)) {
            return Err(Error::invalid(format!("{code:?} is no code of a place")));
        }
        if self.block.values().any(|ips| ips.is_empty() || ips.len() > MAX_RELAYS || ips.iter().any(|ip| !is_public(*ip))) {
            return Err(Error::invalid("an address in the plan is not one of a relay"));
        }
        // Windows reads it as the start of a variable's name and refuses the rule.
        if !self.block.is_empty() && self.program.contains('%') {
            return Err(Error::invalid(format!("Windows' firewall takes no rule for a program in a folder with a % in its name: {}", self.program)));
        }
        if !self.block.is_empty() && !is_deadlock(&self.program) {
            return Err(Error::invalid(format!("{} is not Deadlock's program", self.program)));
        }
        Ok(())
    }

    /// The calls of `netsh`, in order: a rule is deleted before it is written
    /// anew. It is switched off first: Windows can fail to delete a rule until
    /// the PC restarts, and one that is off blocks nothing.
    pub fn commands(&self) -> Vec<Command> {
        let command = |may_fail, args: &[&str]| Command { may_fail, args: ["advfirewall", "firewall"].iter().chain(args).map(|a| a.to_string()).collect() };
        let mut out = Vec::new();
        for (prefix, codes) in [(RULE_PREFIX, &self.delete), (BLOCKER_PREFIX, &self.delete_blockers)] {
            for code in codes {
                let name = format!("name={prefix}{code}");
                out.push(command(true, &["set", "rule", &name, "new", "enable=no"]));
                out.push(command(true, &["delete", "rule", &name]));
            }
        }
        for (code, addresses) in &self.block {
            let name = format!("name={RULE_PREFIX}{code}");
            let program = format!("program={}", self.program);
            let ips = format!("remoteip={}", addresses.iter().map(IpAddr::to_string).collect::<Vec<_>>().join(","));
            out.push(command(false, &["add", "rule", &name, "dir=out", "action=block", "enable=yes", "profile=any", &program, &ips, "description=Keeps Deadlock away from these relays. Made by DCMM (Server Picker)."]));
        }
        out
    }
}

fn fingerprint(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// `D:\…\game\bin\win64\deadlock.exe`, on a drive of this PC and with nothing
/// in it that a command could take for more than a path.
fn is_deadlock(program: &str) -> bool {
    let bytes = program.as_bytes();
    let on_a_drive = bytes.len() > 3 && bytes[0].is_ascii_alphabetic() && &bytes[1..3] == b":\\";
    let path = program.to_ascii_lowercase();
    let named = GAME_EXECUTABLES.iter().any(|exe| path.ends_with(&format!("\\game\\bin\\win64\\{exe}")));
    on_a_drive && named && program.len() <= 400 && !program.contains(|c: char| c.is_control() || "\"|*?<>".contains(c))
}

/// One call of `netsh`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub args: Vec<String>,
    /// Without effect when there is nothing to switch off or delete.
    pub may_fail: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const GAME: &str = r"D:\SteamLibrary\steamapps\common\Deadlock\game\bin\win64\deadlock.exe";

    /// Shaped like Valve's answer; the addresses belong to no relay.
    fn list() -> Relays {
        let json = json!({"revision": 1731500000, "success": true, "pops": {
            "ams": {"desc": "Amsterdam (Netherlands)", "geo": [4.9, 52.37], "relays": [{"ipv4": "9.9.9.1", "port_range": [27015, 27060]}, {"ipv4": "9.9.9.2", "ipv6": "2620:fe::9"}, {"ipv4": "9.9.9.1"}]},
            "sto2": {"desc": "Stockholm (Bromma)", "geo": [37.6, 55.7], "relays": [{"ipv4": "9.9.9.3"}]},
            "dxb": {"desc": "Dubai (United Arab Emirates)", "geo": [55.3, 25.2], "relays": [{"ipv4": "9.9.9.4"}]},
            "gru": {"desc": "São Paulo (Brazil)", "geo": [-46.6, -23.5], "relays": [{"ipv4": "9.9.9.5"}]},
            "pwg": {"desc": "", "geo": [113.3, 23.1], "relays": [{"ipv4": "9.9.9.6"}]},
            "zzz": {"desc": "Newtown", "geo": [55, 25], "relays": [{"ipv4": "9.9.9.7"}]},
            "qqq": {"desc": "Oldtown", "geo": "nowhere", "aliases": ["xxx", "syd"], "relays": [{"ipv4": "9.9.9.9"}]},
            "lan": {"desc": "Somebody's cellar", "relays": [{"ipv4": "192.168.1.5"}, {"ipv4": "100.64.0.1"}, {"ipv4": "nonsense"}, {"ipv6": "fe80::1"}, 7]},
            "Bad Code!": {"desc": "x", "relays": [{"ipv4": "9.9.9.8"}]},
            "iad": {"desc": "Sterling (Virginia)", "geo": [-77.4, 39.0]},
            "odd": 5
        }});
        parse(&json, 1_798_000_000).unwrap()
    }

    fn place(list: &Relays, code: &str) -> Location {
        list.locations.iter().find(|l| l.code == code).unwrap().clone()
    }

    fn codes(codes: &[&str]) -> BTreeSet<String> {
        codes.iter().map(|c| c.to_string()).collect()
    }

    #[test]
    fn valves_list_is_read_and_sorted_into_regions() {
        let list = list();
        let found: Vec<(&str, Region, usize)> = list.locations.iter().map(|l| (l.code.as_str(), l.region, l.relays.len())).collect();
        assert_eq!(
            found,
            [("ams", Europe, 3), ("sto2", Europe, 1), ("dxb", MiddleEast, 1), ("zzz", MiddleEast, 1), ("pwg", China, 1), ("qqq", Oceania, 1), ("gru", SouthAmerica, 1)],
            "no relay, no public address or no proper code: left out"
        );
        assert_eq!((place(&list, "pwg").name.as_str(), list.revision), ("PWG", 1731500000));
        assert_eq!(region_of("sto", "Stockholm (Kista)"), Europe);
        assert_eq!(region_of("hkg", "Hong Kong (China)"), Asia, "Hong Kong stays in Asia");
        assert_eq!(region_of("xyz", "Ukulele Town"), Other, "a part of a word is no place");
        for broken in [json!({"pops": {}}), json!({}), json!([]), json!("x"), json!({"pops": {"ams": {"relays": 5}}})] {
            assert!(parse(&broken, 0).is_err(), "{broken}");
        }
        let kept = serde_json::to_string(&list).unwrap();
        assert_eq!(serde_json::from_str::<Relays>(&kept).unwrap(), list);
    }

    #[test]
    fn positions_count_only_while_most_are_right() {
        let city = |x: f64, y: f64, name: &str, ip: u8| json!({"desc": name, "geo": [x, y], "relays": [{"ipv4": format!("9.9.8.{ip}")}]});
        // Every position with length and width the wrong way round.
        let turned = json!({"pops": {
            "ams": city(52.37, 4.9, "Amsterdam", 1), "fra": city(50.1, 8.7, "Frankfurt", 2), "lax": city(34.0, -118.2, "Los Angeles", 3),
            "syd": city(-33.9, 151.2, "Sydney", 4), "gru": city(-23.5, -46.6, "Brazil", 5), "new": city(25.2, 55.3, "Newtown", 6),
        }});
        let list = parse(&turned, 0).unwrap();
        assert_eq!(place(&list, "new").region, Other);
    }

    #[test]
    fn matches_are_counted_for_the_places_they_were_in() {
        let answer = json!({"region": "Europe", "history": [
            {"cluster_id": 1, "datacenter": "ams2", "matches": 5, "month": 1_796_000_000, "region": "eu_west"},
            {"cluster_id": 2, "datacenter": "xxx,ams-hetz", "matches": 2, "month": 1_798_000_000},
            {"cluster_id": 3, "datacenter": "sto2", "matches": 1, "month": 1_798_000_000},
            {"cluster_id": 4, "datacenter": null, "matches": 9, "month": 1_798_000_000},
            {"cluster_id": 5, "datacenter": "gru", "matches": 40, "month": 1_700_000_000},
        ]});
        let found = played(&answer, &list(), 1_790_000_000);
        assert_eq!(found.into_iter().collect::<Vec<_>>(), [("ams".to_string(), 7), ("sto2".to_string(), 1)]);
        assert!(played(&json!({"error": "x"}), &list(), 0).is_empty());
    }

    fn rule(prefix: &str, code: &str, ips: &str, active: &str) -> String {
        let addresses: String = ips.split(' ').map(|ip| format!("{}={ip}|", if ip.contains(':') { "RA6" } else { "RA4" })).collect();
        format!("v2.32|Action=Block|Active={active}|Dir=Out|{addresses}App={GAME}|Name={prefix}{code}|Desc=Keeps|")
    }

    fn rules(texts: &[String]) -> Vec<Rule> {
        texts.iter().filter_map(|t| read_rule(t)).collect()
    }

    #[test]
    fn only_our_rules_are_read() {
        let own = read_rule(&rule(RULE_PREFIX, "ams", "9.9.9.1 9.9.9.2/255.255.255.255 LocalSubnet", "TRUE")).unwrap();
        assert_eq!((own.code.as_str(), own.blockers, own.active, own.addresses.len()), ("ams", false, true, 2), "{own:?}");
        assert!(read_rule(&rule(BLOCKER_PREFIX, "ams", "9.9.9.1", "TRUE")).unwrap().blockers);
        assert_eq!(read_rule("v2.32|Action=Block|Active=TRUE|Dir=Out|Name=Some game|"), None);
        assert_eq!(read_rule(&rule(RULE_PREFIX, "x\"; del", "9.9.9.1", "TRUE")), None);
        assert_eq!(read_rule("v2.32|Action=Allow|Active=TRUE|Name=DCMM Server Picker - ams|"), None, "this one blocks nothing");
        assert_eq!(read_rule(""), None);
    }

    #[test]
    fn addresses_can_be_written_as_ranges() {
        let covers = |text: &str, ip: &str| Rule { addresses: read_span(text).into_iter().collect(), ..read_rule(&rule(RULE_PREFIX, "ams", "9.9.9.1", "TRUE")).unwrap() }.covers(ip.parse().unwrap());
        for text in ["9.9.9.1-9.9.9.3", "9.9.9.0/255.255.255.0", "9.9.9.0/24", "0.0.0.0/0"] {
            assert!(covers(text, "9.9.9.2") && !covers(text, "2620:fe::9"), "{text}");
        }
        assert!(!covers("9.9.9.0/30", "9.9.9.4") && !covers("9.9.9.2", "9.9.9.1") && !covers("9.9.9.0/33", "9.9.9.0"));
        assert!(covers("2620:fe::/48", "2620:fe::9") && covers("2620:fe::9/128", "2620:fe::9") && !covers("2620:fe::/48", "2620:ff::9"));
    }

    #[test]
    fn a_plan_changes_only_what_is_not_right_yet() {
        let list = list();
        let there = rules(&[rule(RULE_PREFIX, "ams", "9.9.9.1-9.9.9.2 2620:fe::9", "TRUE"), rule(RULE_PREFIX, "gru", "9.9.9.5", "TRUE"), rule(BLOCKER_PREFIX, "dxb", "9.9.9.4", "TRUE"), rule(RULE_PREFIX, "old", "9.9.9.77", "TRUE")]);
        let block = |code: &str| block_of(&place(&list, code), &there, GAME);
        assert_eq!((block("ams"), block("dxb"), block("sto2")), (Block::Dcmm, Block::Blocker, Block::Open));
        assert_eq!(block_of(&place(&list, "ams"), &there, r"E:\Deadlock\game\bin\win64\deadlock.exe"), Block::Outdated, "the game has moved");

        // As it is, apart from a place that Valve does not have any more.
        let plan = Plan::new(&list, &there, GAME, &codes(&["ams", "gru", "dxb"]), false).unwrap().unwrap();
        assert!(plan.block.is_empty() && plan.delete_blockers.is_empty() && plan.delete == codes(&["old"]), "{plan:?}");
        assert_eq!(Plan::new(&list, &there[..3], GAME, &codes(&["ams", "gru", "dxb"]), false).unwrap(), None, "nothing to ask an administrator for");

        let plan = Plan::new(&list, &there[..3], GAME, &codes(&["ams", "sto2"]), false).unwrap().unwrap();
        assert_eq!(plan.block.keys().map(String::as_str).collect::<Vec<_>>(), ["sto2"]);
        assert_eq!((&plan.delete, &plan.delete_blockers), (&codes(&["gru"]), &codes(&["dxb"])));
        let commands = plan.commands();
        assert_eq!(commands.len(), 5);
        assert!(commands[..4].iter().all(|c| c.may_fail) && !commands[4].may_fail);
        assert_eq!(commands[0].args, ["advfirewall", "firewall", "set", "rule", "name=DCMM Server Picker - gru", "new", "enable=no"]);
        assert_eq!(commands[3].args, ["advfirewall", "firewall", "delete", "rule", "name=Deadlock Server Blocker - dxb"]);
        let add = &commands[4].args;
        assert!(add.contains(&"remoteip=9.9.9.3".to_string()) && add.contains(&format!("program={GAME}")) && add.contains(&"dir=out".to_string()), "{add:?}");

        // Taken over from the Server Blocker: its rule goes, DCMM's comes.
        let plan = Plan::new(&list, &there[..3], GAME, &codes(&["ams", "gru", "dxb"]), true).unwrap().unwrap();
        assert!(plan.block.contains_key("dxb") && plan.block.len() == 1 && plan.delete.is_empty() && plan.delete_blockers == codes(&["dxb"]), "{plan:?}");

        // A relay that Valve added since: the old rule is replaced.
        let old = rules(&[rule(RULE_PREFIX, "ams", "9.9.9.1", "TRUE")]);
        assert_eq!(block_of(&place(&list, "ams"), &old, GAME), Block::Outdated);
        let plan = Plan::new(&list, &old, GAME, &codes(&["ams"]), false).unwrap().unwrap();
        assert!(plan.block["ams"].len() == 3 && plan.delete == codes(&["ams"]));
        // One that is switched off blocks nothing and is written anew.
        let off = rules(&[rule(RULE_PREFIX, "ams", "9.9.9.1 9.9.9.2 2620:fe::9", "FALSE")]);
        assert_eq!(block_of(&place(&list, "ams"), &off, GAME), Block::Open);
        assert_eq!(Plan::new(&list, &off, GAME, &codes(&["ams"]), false).unwrap().unwrap().delete, codes(&["ams"]));
        // Everything closed is no choice.
        let all: BTreeSet<String> = list.locations.iter().map(|l| l.code.clone()).collect();
        assert!(Plan::new(&list, &[], GAME, &all, false).unwrap_err().to_string().contains("at least one"));
        // Tried on a real Windows: it takes any other folder, "Ünï & Co's (x86)" too.
        let percent = r"D:\100% x\game\bin\win64\deadlock.exe";
        assert!(Plan::new(&list, &[], percent, &codes(&["ams"]), false).unwrap_err().to_string().contains("a % in its name"));

        // Taking DCMM off the PC: its rules go, the Blocker's are not DCMM's.
        let plan = Plan::nothing_blocked(&there).unwrap().unwrap();
        assert!(plan.delete == codes(&["ams", "gru", "old"]) && plan.delete_blockers.is_empty() && plan.block.is_empty());
        let (text, print) = plan.write();
        assert_eq!(Plan::read(&text, &print).unwrap(), plan, "no game is needed for that");
        assert_eq!(Plan::nothing_blocked(&there[2..3]).unwrap(), None);
    }

    #[test]
    fn the_helper_believes_nothing() {
        let list = list();
        let plan = Plan::new(&list, &[], GAME, &codes(&["ams"]), false).unwrap().unwrap();
        let (text, print) = plan.write();
        assert_eq!(Plan::read(&text, &print).unwrap(), plan);
        assert!(Plan::read(&text.replace("9.9.9.1", "9.9.9.7"), &print).unwrap_err().to_string().contains("changed on its way"));
        let changed = |from: &str, to: &str| {
            let other = text.replace(from, to);
            assert_ne!(other, text, "{from}");
            Plan::read(&other, &fingerprint(&other))
        };
        assert!(changed("9.9.9.1", "192.168.0.1").is_err(), "the home network");
        assert!(changed("9.9.9.1", "127.0.0.1").is_err());
        assert!(changed("2620:fe::9", "fe80::1").is_err());
        assert!(changed("deadlock.exe", "steam.exe").is_err(), "another program");
        assert!(changed("win64", "win32").is_err(), "a program of that name somewhere else");
        assert!(changed("D:", "\\\\\\\\server").is_err(), "not on this PC");
        assert!(changed("D:", "D:\\\" enable=no \\\"").is_err());
        assert!(changed("\"ams\"", "\"ams dir=in\"").is_err());
        assert!(changed("\"delete\"", "\"more\":1,\"delete\"").is_err(), "nothing it does not know");
        assert!(Plan::read("", &fingerprint("")).is_err());
    }
}
