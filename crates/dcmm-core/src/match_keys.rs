//! The keys to the data of matches.
//!
//! Valve keeps a file about every match, and its address holds a number that
//! only the game is told: the salt. Whoever knows it can read the match; so
//! deadlock-api.com, where the Stats pages get their numbers from, collects
//! them. When the game shows the details of a match or fetches a replay,
//! Steam keeps what it loaded in its download cache, with the address near the
//! start of each file:
//!
//! ```text
//! replay404.valve.net … /1422450/37959196_937530290.meta.bz2   the details
//! replay183.valve.net … /1422450/42476710_428480166.dem.bz2    the replay
//! ```
//!
//! Only these are looked for. A key says which match it was and where its data
//! is, and nothing about who played it or whose PC it comes from.
//!
//! There is a second way, without a key: the service looks for a match itself
//! when it is asked for one it does not know. Which matches ended is in the
//! game's console log ([`ended`]).

use crate::logtail::{Step, Tail};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::Path;
use std::time::SystemTime;

const HOST_END: &[u8] = b".valve.net";
const FOLDER: &str = "/1422450/";
/// The address is within the first 200 bytes.
const HEAD: u64 = 1024;
/// Steam sorts its cache into folders by the first letters of the names.
const MAX_DEPTH: usize = 3;
/// So many matches are remembered as given on.
const MAX_REMEMBERED: usize = 5000;
/// The log only holds the matches of one evening.
const MAX_ASKED: usize = 200;
/// As many as one would look at oneself in a day, and as DMM allows itself.
const MAX_QUESTIONS: usize = 40;
const DAY_S: i64 = 24 * 3600;

/// Where a match's data is. The names are those of the service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatchKey {
    pub match_id: u64,
    pub cluster_id: u32,
    /// For the details of the match.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub metadata_salt: Option<u32>,
    /// For its replay.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replay_salt: Option<u32>,
}

impl MatchKey {
    fn add(&mut self, other: &MatchKey) {
        self.metadata_salt = self.metadata_salt.or(other.metadata_salt);
        self.replay_salt = self.replay_salt.or(other.replay_salt);
    }
}

/// `replay404` → 404.
fn cluster(host: &[u8]) -> Option<u32> {
    let start = host.iter().rposition(|b| !b.is_ascii_alphanumeric()).map_or(0, |at| at + 1);
    std::str::from_utf8(&host[start..]).ok()?.strip_prefix("replay")?.parse().ok()
}

/// The key in the start of a file of the cache.
fn read_head(head: &[u8]) -> Option<MatchKey> {
    let hosts = head.windows(HOST_END.len()).enumerate().filter(|(_, window)| *window == HOST_END);
    hosts.into_iter().find_map(|(at, _)| {
        let cluster_id = cluster(&head[..at])?;
        // The host and the path are two texts with something between them.
        let rest = &head[at + HOST_END.len()..];
        let path = &rest[rest.iter().position(|b| *b == b'/')?..];
        let end = path.iter().position(|b| !(b.is_ascii_alphanumeric() || b"/_.".contains(b)))?;
        let name = std::str::from_utf8(&path[..end]).ok()?.strip_prefix(FOLDER)?;
        let (numbers, details) = name.strip_suffix(".meta.bz2").map(|n| (n, true)).or_else(|| name.strip_suffix(".dem.bz2").map(|n| (n, false)))?;
        let (match_id, salt) = numbers.split_once('_')?;
        let (match_id, salt) = (match_id.parse().ok().filter(|id| *id > 0)?, salt.parse().ok()?);
        Some(MatchKey { match_id, cluster_id, metadata_salt: details.then_some(salt), replay_salt: (!details).then_some(salt) })
    })
}

/// What a look at the cache found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    /// By match, each once.
    pub keys: Vec<MatchKey>,
    /// Files that were looked at.
    pub files: usize,
}

/// Looks through Steam's cache (`appcache/httpcache`), at files written since
/// `since`. What cannot be read is passed over: Steam may be writing it.
pub fn scan(cache: &Path, since: Option<SystemTime>) -> Found {
    let mut keys: BTreeMap<u64, MatchKey> = BTreeMap::new();
    let mut files = 0;
    let mut folders = vec![(cache.to_path_buf(), 0)];
    while let Some((folder, depth)) = folders.pop() {
        for entry in crate::util::entries(&folder) {
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() && depth < MAX_DEPTH {
                folders.push((entry.path(), depth + 1));
            }
            let fresh = || since.is_none_or(|since| entry.metadata().and_then(|m| m.modified()).is_ok_and(|written| written >= since));
            if !kind.is_file() || !fresh() {
                continue;
            }
            files += 1;
            let mut head = Vec::new();
            let read = fs::File::open(entry.path()).and_then(|file| file.take(HEAD).read_to_end(&mut head));
            let read = read.inspect_err(|e| log::debug!("match data: {} was not read: {e}", entry.path().display()));
            if let Some(key) = read.ok().and_then(|_| read_head(&head)) {
                keys.entry(key.match_id).and_modify(|known| known.add(&key)).or_insert(key);
            }
        }
    }
    Found { keys: keys.into_values().collect(), files }
}

/// The matches that ended while the game wrote its present log.
pub fn ended(citadel: &Path) -> Vec<u64> {
    let mut matches = BTreeSet::new();
    // quiet: without a log there are no matches in it.
    let _ = Tail::new(citadel.join("console.log")).read(0, |step| {
        if let Step::Line(line) = step {
            matches.extend(ended_in(line));
        }
    });
    matches.into_iter().collect()
}

/// `Lobby 101893467646487792 for Match 81374442 destroyed` → 81374442.
fn ended_in(line: &str) -> Option<u64> {
    let (_, rest) = line.split_once("Lobby ")?.1.split_once(" for Match ")?;
    let mut words = rest.split_whitespace();
    let id = words.next()?.parse().ok().filter(|id| *id > 0)?;
    (words.next() == Some("destroyed")).then_some(id)
}

/// Which of the two were given on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Given {
    details: bool,
    replay: bool,
}

/// What was given on so far, as kept on disk.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Shared {
    matches: BTreeMap<u64, Given>,
    /// Matches the service was asked for after they ended.
    asked: BTreeSet<u64>,
    /// When the game's servers were asked for a key in the last 24 hours.
    questions: Vec<i64>,
    /// They had enough: nothing is asked until then.
    rest_until: Option<i64>,
    /// How many matches in all, also those no longer remembered one by one.
    pub total: u64,
    /// When something was given on last, and when the cache was looked at last
    /// (seconds since 1970).
    pub sent: Option<i64>,
    pub looked: Option<i64>,
}

impl Shared {
    /// Those that hold something new.
    pub fn fresh(&self, keys: &[MatchKey]) -> Vec<MatchKey> {
        let new = |key: &&MatchKey| {
            let given = self.matches.get(&key.match_id).copied().unwrap_or_default();
            key.metadata_salt.is_some() && !given.details || key.replay_salt.is_some() && !given.replay
        };
        keys.iter().filter(new).cloned().collect()
    }

    /// `taken`: the service has them now. One it refused is not offered again.
    pub fn done(&mut self, keys: &[MatchKey], taken: bool, now: i64) {
        for key in keys {
            let before = self.matches.get(&key.match_id).copied();
            let given = self.matches.entry(key.match_id).or_default();
            given.details |= key.metadata_salt.is_some();
            given.replay |= key.replay_salt.is_some();
            self.total += u64::from(taken && before.is_none());
        }
        if taken && !keys.is_empty() {
            self.sent = Some(now);
        }
        // The oldest go first; Steam has long emptied them out of its cache.
        while self.matches.len() > MAX_REMEMBERED {
            self.matches.pop_first();
        }
    }

    /// Whether there is nothing left to give on about a match.
    pub fn has(&self, match_id: u64) -> bool {
        self.matches.get(&match_id).is_some_and(|given| given.details)
    }

    /// The service has the key already, from somebody else.
    pub fn is_there(&mut self, match_id: u64) {
        self.matches.entry(match_id).or_default().details = true;
    }

    /// How many keys the game's servers may be asked for now.
    pub fn questions_left(&self, now: i64) -> usize {
        if self.rest_until.is_some_and(|until| now < until) {
            return 0;
        }
        MAX_QUESTIONS.saturating_sub(self.questions.iter().filter(|t| (now - DAY_S..=now).contains(*t)).count())
    }

    pub fn asked_game(&mut self, now: i64) {
        self.questions.retain(|t| (now - DAY_S..=now).contains(t));
        self.questions.push(now);
    }

    /// No more questions for a day.
    pub fn rest(&mut self, now: i64) {
        self.rest_until = Some(now + DAY_S);
    }

    /// Whether the service still has to be asked for a match that ended.
    pub fn is_news(&self, ended: u64) -> bool {
        !self.asked.contains(&ended)
    }

    pub fn asked_for(&mut self, ended: u64) {
        self.asked.insert(ended);
        while self.asked.len() > MAX_ASKED {
            self.asked.pop_first();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn file(host: &str, path: &str) -> Vec<u8> {
        let mut bytes = vec![1, 0, 0, 0, 27];
        bytes.extend(host.as_bytes());
        bytes.extend([0, 3, 9]);
        bytes.extend(path.as_bytes());
        bytes.extend([0, 200, 0, 0]);
        bytes.extend(b"BZh91AY&SY\x00\xff");
        bytes
    }

    fn key(match_id: u64, cluster_id: u32, metadata_salt: Option<u32>, replay_salt: Option<u32>) -> MatchKey {
        MatchKey { match_id, cluster_id, metadata_salt, replay_salt }
    }

    #[test]
    fn a_key_is_read_from_the_start_of_a_file() {
        assert_eq!(read_head(&file("replay404.valve.net", "/1422450/37959196_937530290.meta.bz2")), Some(key(37_959_196, 404, Some(937_530_290), None)));
        assert_eq!(read_head(&file("replay183.valve.net", "/1422450/42476710_428480166.dem.bz2")), Some(key(42_476_710, 183, None, Some(428_480_166))));
        // In one piece, and after something else from Valve.
        let whole = b"see cdn.valve.net/a; http://replay7.valve.net/1422450/9_8.meta.bz2?x=1";
        assert_eq!(read_head(whole), Some(key(9, 7, Some(8), None)));
        for (host, path) in [
            ("replay404.valve.net", "/570/37959196_937530290.meta.bz2"),
            ("replay404.valve.net", "/1422450/37959196_937530290.exe"),
            ("replay404.valve.net", "/1422450/37959196.meta.bz2"),
            ("replay404.valve.net", "/1422450/0_5.meta.bz2"),
            ("replay404.valve.net", "/1422450/-4_5.meta.bz2"),
            ("replay404.valve.net", "/1422450/4_99999999999.meta.bz2"),
            ("replay.valve.net", "/1422450/4_5.meta.bz2"),
            ("myreplay4.valve.net", "/1422450/4_5.meta.bz2"),
            ("replay4.valve.com", "/1422450/4_5.meta.bz2"),
        ] {
            assert_eq!(read_head(&file(host, path)), None, "{host}{path}");
        }
        assert_eq!(read_head(b"replay4.valve.net/1422450/4_5.meta.bz2"), None, "where it ends cannot be seen");
        assert_eq!(read_head(b""), None);
    }

    #[test]
    fn the_cache_is_looked_through_and_each_match_found_once() {
        let dir = tempfile::tempdir().unwrap();
        let put = |name: &str, bytes: &[u8]| {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        };
        put("ab/one", &file("replay4.valve.net", "/1422450/100_5.meta.bz2"));
        put("cd/two", &file("replay4.valve.net", "/1422450/100_6.dem.bz2"));
        put("cd/three", &file("replay9.valve.net", "/1422450/99_7.meta.bz2"));
        put("cd/avatar", b"avatars.steamstatic.com/x.jpg");
        let found = scan(dir.path(), None);
        assert_eq!(found, Found { keys: vec![key(99, 9, Some(7), None), key(100, 4, Some(5), Some(6))], files: 4 });
        assert_eq!(scan(dir.path(), Some(SystemTime::now() + Duration::from_secs(60))), Found::default(), "nothing since then");
        assert_eq!(scan(&dir.path().join("nothing"), None), Found::default());
    }

    #[test]
    fn a_match_is_given_on_once() {
        let mut shared = Shared::default();
        let details = key(5, 1, Some(2), None);
        assert_eq!(shared.fresh(std::slice::from_ref(&details)), std::slice::from_ref(&details));
        shared.done(std::slice::from_ref(&details), true, 1000);
        assert!(shared.fresh(std::slice::from_ref(&details)).is_empty());
        // Its replay is news.
        let both = key(5, 1, Some(2), Some(3));
        assert_eq!(shared.fresh(std::slice::from_ref(&both)), std::slice::from_ref(&both));
        shared.done(&[both], true, 2000);
        shared.done(&[key(6, 1, Some(9), None)], false, 3000);
        assert!(shared.fresh(&[key(6, 1, Some(9), None)]).is_empty(), "refused once, not offered again");
        assert_eq!((shared.total, shared.sent), (1, Some(2000)));
        let kept: Shared = serde_json::from_str(&serde_json::to_string(&shared).unwrap()).unwrap();
        assert_eq!(kept, shared);
        let many: Vec<MatchKey> = (10..6010).map(|id| key(id, 1, Some(1), None)).collect();
        shared.done(&many, true, 4000);
        assert_eq!((shared.matches.len(), shared.total), (MAX_REMEMBERED, 6001));
        assert!(shared.fresh(&many[5999..]).is_empty(), "the newest are remembered");
    }

    #[test]
    fn matches_that_ended_are_read_from_the_log() {
        let dir = tempfile::tempdir().unwrap();
        assert!(ended(dir.path()).is_empty(), "no log");
        let log = "12/25 21:00:00 [GCClient] Lobby 101893467646487792 for Match 81374442 created\r\n\
                   12/25 21:30:00 [GCClient] Lobby 101893467646487792 for Match 81374442 destroyed\r\n\
                   12/25 21:31:00 [GCClient] Lobby 101893467646487793 for Match 0 destroyed\r\n\
                   12/25 21:40:00 Lobby 9 for Match 81374500 destroyed\n\
                   12/25 21:41:00 chat: Lobby for Match 5 destroyed\n";
        fs::write(dir.path().join("console.log"), log).unwrap();
        assert_eq!(ended(dir.path()), [81_374_442, 81_374_500]);
        let mut shared = Shared::default();
        shared.asked_for(81_374_442);
        assert!(!shared.is_news(81_374_442) && shared.is_news(81_374_500));
        (1..=300).for_each(|id| shared.asked_for(id));
        assert_eq!((shared.asked.len(), shared.is_news(300)), (MAX_ASKED, false));
    }

    #[test]
    fn the_games_servers_are_not_asked_too_often() {
        let mut shared = Shared::default();
        let now = 1_800_000_000;
        assert_eq!(shared.questions_left(now), MAX_QUESTIONS);
        (0..MAX_QUESTIONS as i64).for_each(|n| shared.asked_game(now + n));
        assert_eq!((shared.questions_left(now + 100), shared.questions_left(now + DAY_S + 9)), (0, 9), "each comes back after a day");
        shared.asked_game(now + 2 * DAY_S);
        assert_eq!((shared.questions.len(), shared.questions_left(now + 2 * DAY_S)), (1, MAX_QUESTIONS - 1));
        shared.rest(now + 2 * DAY_S);
        assert_eq!((shared.questions_left(now + 2 * DAY_S + 5), shared.questions_left(now + 3 * DAY_S + 1)), (0, MAX_QUESTIONS));
        // A clock that was set back does not lock DCMM out for years.
        shared.asked_game(now - 400 * DAY_S);
        assert_eq!(shared.questions.len(), 1);
        assert!(!shared.has(7));
        shared.is_there(7);
        assert!(shared.has(7) && shared.total == 0, "it was not DCMM that gave it on");
    }

    #[test]
    fn a_key_has_the_names_of_the_service() {
        assert_eq!(serde_json::to_string(&key(5, 1, Some(2), None)).unwrap(), r#"{"match_id":5,"cluster_id":1,"metadata_salt":2}"#);
    }
}
