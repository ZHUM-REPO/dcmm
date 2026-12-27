//! Custom maps: which maps a mod brings, opening one when the game starts,
//! and the address friends join it by.

use crate::error::{IoContext, Result};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// A name the console's `map` command takes: letters, digits, `_` and `-`.
/// Anything else would end the command or start another one.
pub fn is_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 64 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The maps among a mod's files (`maps/<name>.vpk`), by name.
pub fn names<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut found: Vec<String> = paths
        .into_iter()
        .filter_map(|path| path.strip_prefix("maps/")?.strip_suffix(".vpk"))
        .filter(|name| is_name(name))
        .map(str::to_string)
        .collect();
    found.sort();
    found.dedup();
    found
}

/// The maps Deadlock itself has: the VPKs in its `maps` folder.
pub fn stock(citadel: &Path) -> Vec<String> {
    let mut found: Vec<String> = crate::util::entries(&citadel.join("maps"))
        .into_iter()
        .filter_map(|f| f.file_name().to_str().and_then(|n| n.strip_suffix(".vpk")).map(str::to_string))
        .filter(|name| is_name(name))
        .collect();
    found.sort();
    found
}

/// The launch arguments with `map` opened at the end. The game has to write
/// its console log: that is where the address for friends comes from.
pub fn with_map(mut args: Vec<String>, map: &str) -> Vec<String> {
    if !args.iter().any(|a| a.eq_ignore_ascii_case("-condebug")) {
        args.insert(0, "-condebug".into());
    }
    args.extend(["+map".into(), map.into()]);
    args
}

/// Most of the log that is read at once.
const CHUNK: u64 = 4 * 1024 * 1024;
/// Enough of the log's beginning to tell one session's log from the next.
const HEAD: usize = 512;

/// The game's console log from the start of a session on. What was in the
/// file before belongs to an earlier one.
#[derive(Debug, Clone)]
pub struct ConsoleLog {
    path: PathBuf,
    /// Read up to here.
    from: u64,
    /// How the file began when this was made.
    head: Vec<u8>,
    server: Option<String>,
}

impl ConsoleLog {
    /// To be made right before the game is started. `citadel` is the game's
    /// folder of that name.
    pub fn now(citadel: &Path) -> Self {
        let path = citadel.join("console.log");
        let from = path.metadata().map(|m| m.len()).unwrap_or(0);
        // quiet: the game has not written one yet, or it is read as a new one.
        let head = File::open(&path).map(|f| head_of(&f)).unwrap_or_default();
        ConsoleLog { path, from, head, server: None }
    }

    /// The address found so far.
    pub fn known(&self) -> Option<&str> {
        self.server.as_deref()
    }

    /// The address of the server the game runs for its map, such as
    /// `[A:1:3695290372:49365]`, once the game has written it. The newest
    /// one counts: loading another map starts another server.
    pub fn server(&mut self) -> Result<Option<String>> {
        let mut found = None;
        self.news(|lines| found = last_server(lines).or(found.take()))?;
        if found.is_some() {
            self.server = found;
        }
        Ok(self.server.clone())
    }

    /// Goes through the whole lines that were written since the last time.
    pub fn news(&mut self, mut read: impl FnMut(&[u8])) -> Result<()> {
        let mut file = match File::open(&self.path) {
            Ok(file) => file,
            // The game has not written anything yet.
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            other => other.ctx("open", &self.path)?,
        };
        let length = file.metadata().ctx("read", &self.path)?.len();
        let head = head_of(&file);
        // A game that starts its log anew: all of it is this session's.
        if length < self.from || !head.starts_with(&self.head) {
            self.from = 0;
        }
        self.head = head;
        while self.from < length {
            let mut chunk = Vec::new();
            file.seek(SeekFrom::Start(self.from)).ctx("read", &self.path)?;
            (&mut file).take(CHUNK).read_to_end(&mut chunk).ctx("read", &self.path)?;
            // Only whole lines, unless one line fills it all.
            let whole = match chunk.iter().rposition(|b| *b == b'\n') {
                Some(end) => end + 1,
                None if chunk.len() as u64 == CHUNK => chunk.len(),
                None => break,
            };
            read(&chunk[..whole]);
            self.from += whole as u64;
        }
        Ok(())
    }
}

fn head_of(mut file: &File) -> Vec<u8> {
    let mut head = Vec::with_capacity(HEAD);
    let read = file.seek(SeekFrom::Start(0)).and_then(|_| file.take(HEAD as u64).read_to_end(&mut head));
    if let Err(e) = read {
        log::warn!("the beginning of the game's console log could not be read: {e}");
    }
    head
}

/// The last `ServerSteamID=[A:…]` in a piece of the log, without the name.
fn last_server(log: &[u8]) -> Option<String> {
    const MARK: &[u8] = b"ServerSteamID=";
    let mut end = log.len();
    while let Some(at) = log[..end].windows(MARK.len()).rposition(|w| w == MARK) {
        let rest = &log[at + MARK.len()..];
        let address = rest.iter().take(48).position(|b| *b == b']').map(|close| &rest[..=close]);
        if let Some(text) = address.and_then(|a| std::str::from_utf8(a).ok()).filter(|a| is_address(a)) {
            return Some(text.to_string());
        }
        end = at;
    }
    None
}

/// `[A:<number>:<number>:<number>]`, the way Steam writes a game server
/// without an account of its own.
fn is_address(text: &str) -> bool {
    let Some(inner) = text.strip_prefix("[A:").and_then(|t| t.strip_suffix(']')) else { return false };
    let parts: Vec<&str> = inner.split(':').collect();
    parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// What friends type into their console to join.
pub fn connect_command(address: &str) -> String {
    format!("connect {address}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_mods_maps_are_named_after_their_files() {
        let paths = ["maps/street_test.vpk", "maps/street_test.vpk", "maps/jump-school.vpk", "maps/street_test/world.vwrld_c", "maps/two words.vpk", "maps/sub/x.vpk", "panorama/maps/y.vpk", "maps/.vpk"];
        assert_eq!(names(paths), ["jump-school", "street_test"]);
        assert!(is_name("dl_midtown") && !is_name("x;quit") && !is_name("") && !is_name(&"a".repeat(65)) && !is_name("a b") && !is_name("+x"));
    }

    #[test]
    fn the_games_own_maps_are_the_files_of_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        assert!(stock(dir.path()).is_empty());
        fs::create_dir_all(dir.path().join("maps/ui")).unwrap();
        for file in ["dl_midtown.vpk", "start.vpk", "notes.txt", "ui/hero_select.vpk"] {
            fs::write(dir.path().join("maps").join(file), "x").unwrap();
        }
        assert_eq!(stock(dir.path()), ["dl_midtown", "start"]);
    }

    #[test]
    fn a_map_is_opened_last_and_the_console_is_logged_once() {
        let args = |list: &[&str]| list.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        assert_eq!(with_map(args(&["-novid", "+exec", "autoexec"]), "street_test"), ["-condebug", "-novid", "+exec", "autoexec", "+map", "street_test"]);
        assert_eq!(with_map(args(&["-Condebug"]), "a"), ["-Condebug", "+map", "a"]);
    }

    #[test]
    fn the_address_comes_from_this_session_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("console.log");
        let mut nothing = ConsoleLog::now(dir.path());
        assert_eq!(nothing.server().unwrap(), None, "there is no log yet");

        let old = "Log opened 1\nServerSteamID=[A:1:111:1]\n";
        fs::write(&path, old).unwrap();
        // The game goes on in the same file.
        let mut log = ConsoleLog::now(dir.path());
        assert_eq!(log.server().unwrap(), None, "the earlier session's address does not count");
        fs::write(&path, format!("{old}Loading map\n[Server] SV: ServerSteamID=[A:1:222")).unwrap();
        assert_eq!(log.server().unwrap(), None, "the line is not finished");
        fs::write(&path, format!("{old}Loading map\n[Server] SV: ServerSteamID=[A:1:222:9] ready\n")).unwrap();
        assert_eq!(log.server().unwrap().as_deref(), Some("[A:1:222:9]"));
        // Another map: another server.
        fs::write(&path, format!("{old}Loading map\n[Server] SV: ServerSteamID=[A:1:222:9] ready\nServerSteamID=[A:1:333:4]\n")).unwrap();
        assert_eq!(log.server().unwrap().as_deref(), Some("[A:1:333:4]"));
        assert_eq!(connect_command("[A:1:333:4]"), "connect [A:1:333:4]");
    }

    #[test]
    fn a_log_that_starts_anew_is_read_from_its_beginning() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("console.log");
        fs::write(&path, "Log opened 1\nshort\n").unwrap();
        let mut log = ConsoleLog::now(dir.path());
        // Longer than the old one, and with the address at its start.
        fs::write(&path, format!("Log opened 2\nServerSteamID=[A:1:5:6]\n{}", "noise\n".repeat(200))).unwrap();
        assert_eq!(log.server().unwrap().as_deref(), Some("[A:1:5:6]"));
        // Shorter than what was read.
        let mut log = ConsoleLog::now(dir.path());
        fs::write(&path, "ServerSteamID=[A:1:7:8]\n").unwrap();
        assert_eq!(log.server().unwrap().as_deref(), Some("[A:1:7:8]"));
    }

    #[test]
    fn only_a_servers_own_address_is_taken() {
        let last = |text: &str| last_server(text.as_bytes());
        assert_eq!(last("ServerSteamID=[U:1:42]\n"), None, "a player is no server");
        assert_eq!(last("ServerSteamID=[A:1:2:3]; quit]\nServerSteamID=[A:1:2;x:3]"), Some("[A:1:2:3]".into()));
        assert_eq!(last("ServerSteamID="), None);
        assert_eq!(last(""), None);
    }
}
