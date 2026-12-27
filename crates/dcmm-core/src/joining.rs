//! What became of joining a server. The game knows it and writes it into its
//! console log; without that a server that turns somebody away looks as if
//! nothing had happened, because the game opens the hideout.

use crate::error::{Error, Result};

/// How it went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The game is on the server.
    There,
    /// The game was turned away, or could not stay.
    Away(Why),
    /// The player went somewhere else before that was known.
    Left,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// The server runs another version of the game.
    Version,
    /// The map there is not the one that is here.
    Map,
    Password,
    Full,
    /// It does not want this player.
    Unwanted,
    /// No answer, or not in time.
    Silence,
    /// The game's own word for it.
    Other(String),
}

impl Why {
    /// From the game's word, such as `DIFFERENTCLASSTABLES`. `None`: nobody
    /// was turned away, the player or the game itself ended it.
    fn read(word: &str) -> Option<Why> {
        let any = |words: &[&str]| words.iter().any(|w| word.contains(w));
        Some(if any(&["DIFFERENTCLASSTABLES", "OLDPROTOCOL", "NEWPROTOCOL", "SERVER_INCOMPATIBLE"]) {
            Why::Version
        } else if any(&["NO_MAP", "DIFFERENT_MAP", "CRC_MAP", "CONSISTENCY", "PURESERVER"]) {
            Why::Map
        } else if any(&["PASSWORD"]) {
            Why::Password
        } else if any(&["SERVERFULL"]) {
            Why::Full
        } else if any(&["KICK", "BAN", "REJECTED_BY_GAME", "DISCONNECT_BY_SERVER"]) {
            Why::Unwanted
        } else if any(&["TIMEDOUT", "TIMEOUT", "LOST", "CONNECTION_FAILURE"]) {
            Why::Silence
        } else if any(&["BY_USER", "EXITING", "LOOP", "REQUEST_HOSTSTATE", "HOST_ENDGAME", "RECONNECTION"]) {
            return None;
        } else {
            Why::Other(word.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').take(60).collect())
        })
    }

    /// A sentence for the player. `relayed`: the server is behind Valve's
    /// relays, where most get another address at every start.
    pub fn say(&self, name: &str, relayed: bool) -> String {
        match self {
            Why::Silence if relayed => format!("\"{name}\" did not answer. Either it is off, or it was started again and has another address now."),
            Why::Version => format!("\"{name}\" runs another version of Deadlock than you do, so your game could not stay on it. It works again when both have the same version: look for an update of the game, or wait until the server has it."),
            Why::Map => format!("The map on \"{name}\" is not the one you have, so your game could not stay on it."),
            Why::Password => format!("\"{name}\" wants another password."),
            Why::Full => format!("\"{name}\" is full."),
            Why::Unwanted => format!("\"{name}\" did not let you in."),
            Why::Silence => format!("\"{name}\" did not answer the game in time."),
            Why::Other(word) => format!("Your game could not stay on \"{name}\". The game's word for it: {word}."),
        }
    }
}

/// Reads the console log for one server, piece by piece.
#[derive(Debug, Clone)]
pub struct Joining {
    /// As the game may write it: a name is looked up by then.
    addresses: Vec<String>,
    /// The game has begun to connect to it.
    begun: bool,
}

impl Joining {
    /// `addresses` the game may write for it, such as `203.0.113.9:27015`.
    pub fn new(addresses: impl IntoIterator<Item = String>) -> Self {
        Joining { addresses: addresses.into_iter().collect(), begun: false }
    }

    /// The next whole lines of the log. The first outcome is the one that counts.
    pub fn read(&mut self, log: &str) -> Option<Outcome> {
        for line in log.lines() {
            let said = |what: &str| line.find(what).map(|at| line[at + what.len()..].trim());
            // The game sets out. It may never get to sending anything: a
            // server behind relays that is gone cannot even be connected to.
            if let Some(to) = said("QueueNewRequest( Remote Connect (").and_then(|to| to.split(')').next()) {
                if self.addresses.iter().any(|a| a.eq_ignore_ascii_case(to)) {
                    self.begun = true;
                } else if self.begun {
                    return Some(Outcome::Left);
                }
            }
            if let Some(to) = said("Sending connect to ").or_else(|| said("CL:  Connected to ").map(|to| to.trim_matches('\''))) {
                if self.addresses.iter().any(|a| a.eq_ignore_ascii_case(to)) {
                    self.begun = true;
                } else if self.begun {
                    return Some(Outcome::Left);
                }
            } else if self.begun && line.contains("Signon traffic \"server\"") {
                return Some(Outcome::There);
            } else if let Some(word) = said("Disconnected from server: ").filter(|_| self.begun) {
                // Some have the address and a sentence behind them.
                let word = word.split_whitespace().next().unwrap_or(word);
                let word = word.strip_prefix("NETWORK_DISCONNECT_").unwrap_or(word);
                return Some(Why::read(word).map_or(Outcome::Left, Outcome::Away));
            }
        }
        None
    }
}

/// The arguments for a game that opens on a server. A map that would be
/// opened as well goes, and the game has to write its console log: that is
/// where [`Joining`] looks. `password` has to be one that [`password_fits`].
pub fn arguments(options: Vec<String>, address: &str, password: Option<&str>) -> Vec<String> {
    let mut args: Vec<String> = Vec::with_capacity(options.len() + 5);
    let mut skip = false;
    for option in options {
        if std::mem::take(&mut skip) {
            continue;
        }
        if ["+map", "+connect", "+changelevel"].iter().any(|o| option.eq_ignore_ascii_case(o)) || (password.is_some() && option.eq_ignore_ascii_case("+password")) {
            skip = true;
            continue;
        }
        args.push(option);
    }
    if !args.iter().any(|a| a.eq_ignore_ascii_case("-condebug")) {
        args.insert(0, "-condebug".into());
    }
    // The password first, or the game goes there without it.
    if let Some(password) = password {
        args.extend(["+password".into(), password.into()]);
    }
    args.extend(["+connect".into(), address.into()]);
    args
}

/// Whether the game can be started with a password: it stands on a command
/// line then, where some characters mean something else.
pub fn password_fits(password: &str) -> Result<()> {
    if password.contains(|c: char| c.is_whitespace() || c.is_control() || matches!(c, '"' | '\'' | ';')) || password.starts_with(['+', '-']) {
        return Err(Error::invalid(
            "DCMM cannot hand this password to Deadlock: no spaces, quotes or semicolons may be in it, and no + or - at its beginning. Type it into the game's console instead (F7), or ask the host for another one.",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SERVER: &str = "203.0.113.9:27015";

    /// As the game wrote it when a server had another version (27 December 2026).
    const TURNED_AWAY: &str = "\
12/27 15:38:49 [CommandLine] -steam -console -condebug +connect 203.0.113.9:27015
12/27 15:38:52 [HostStateManager] CHostStateMgr::QueueNewRequest( Remote Connect (203.0.113.9:27015), 2 )
12/27 15:38:52 [Client] Sending connect to 203.0.113.9:27015
12/27 15:38:53 [Client] CL:  Connected to '203.0.113.9:27015'
12/27 15:38:54 [Client] mismatched serializer on CCitadelPlayerPawn
12/27 15:38:54 [Client] Disconnection during connection phase. Sign-on state: 3 (SIGNONSTATE_NEW). Disconnect reason: NETWORK_DISCONNECT_HOST_ENDGAME.
12/27 15:38:54 [Client] Disconnecting from server: NETWORK_DISCONNECT_HOST_ENDGAME
12/27 15:38:56 [Client] Disconnected from server: NETWORK_DISCONNECT_DIFFERENTCLASSTABLES
12/27 15:38:56 [Networking] Error processing network message CSVCMsg_ClassInfo [42]! Channel is closing!
12/27 15:39:04 [Client] CL:  Connected to '127.0.0.1:27015'
12/27 15:39:05 [Client] CL:  Signon traffic \"server\":  incoming 57.039 KB [16 netframes], outgoing 1.524 KB [16 netframes]
";

    fn to_server() -> Joining {
        Joining::new(["play.example.com:27015".to_string(), SERVER.to_string()])
    }

    #[test]
    fn a_server_with_another_version_turns_the_game_away() {
        assert_eq!(to_server().read(TURNED_AWAY), Some(Outcome::Away(Why::Version)));
        assert!(Why::Version.say("Arena", false).starts_with("\"Arena\" runs another version of Deadlock"));
        // Piece by piece, as the game writes it.
        let mut joining = to_server();
        let found: Vec<Outcome> = TURNED_AWAY.lines().filter_map(|line| joining.read(line)).collect();
        assert_eq!(found[0], Outcome::Away(Why::Version));
        assert!(Why::Silence.say("Arena", true).contains("another address") && !Why::Silence.say("Arena", false).contains("address"));
        // The log of another server says nothing about this one.
        assert_eq!(Joining::new(["198.51.100.7:27015".to_string()]).read(TURNED_AWAY), None);
    }

    #[test]
    fn the_first_thing_that_happens_counts() {
        let log = |rest: &str| format!("12/27 15:38:52 [Client] Sending connect to {SERVER}\n{rest}\n");
        let read = |rest: &str| to_server().read(&log(rest));
        assert_eq!(read(""), None);
        assert_eq!(read("[Client] CL:  Signon traffic \"server\":  incoming 1 KB"), Some(Outcome::There));
        assert_eq!(read("[Client] CL:  Connected to '127.0.0.1:27015'"), Some(Outcome::Left));
        assert_eq!(read("[Client] Disconnected from server: NETWORK_DISCONNECT_DISCONNECT_BY_USER"), Some(Outcome::Left));
        for (word, why) in [
            ("REJECT_BADPASSWORD", Why::Password),
            ("BAD_SERVER_PASSWORD", Why::Password),
            ("REJECT_SERVERFULL", Why::Full),
            ("REJECT_BANNED", Why::Unwanted),
            ("KICKED_IDLE", Why::Unwanted),
            ("CLIENT_DIFFERENT_MAP", Why::Map),
            ("CONNECT_REQUEST_TIMEDOUT", Why::Silence),
            ("REMOTE_TIMEOUT_CONNECTING", Why::Silence),
            ("REJECT_NEWPROTOCOL", Why::Version),
            ("USERCMD", Why::Other("USERCMD".into())),
        ] {
            assert_eq!(read(&format!("[Client] Disconnected from server: NETWORK_DISCONNECT_{word}")), Some(Outcome::Away(why)), "{word}");
        }
        // Before the game went to the server, nothing in the log is about it.
        assert_eq!(to_server().read("[Client] Disconnected from server: NETWORK_DISCONNECT_REJECT_SERVERFULL"), None);
    }

    #[test]
    fn a_game_that_opens_on_a_server_opens_no_map() {
        let args = |list: &[&str]| list.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        assert_eq!(arguments(args(&["-novid", "+map", "hero_testing", "-high"]), SERVER, None), ["-condebug", "-novid", "-high", "+connect", SERVER]);
        assert_eq!(arguments(args(&["-Condebug", "+connect", "198.51.100.7:27015"]), SERVER, None), ["-Condebug", "+connect", SERVER]);
        assert_eq!(arguments(args(&["+map"]), SERVER, None), ["-condebug", "+connect", SERVER]);
        // The password goes before the server, and an own one makes room.
        assert_eq!(arguments(args(&["-condebug", "+password", "old", "-high"]), "[A:1:1:1]", Some("new")), ["-condebug", "-high", "+password", "new", "+connect", "[A:1:1:1]"]);
        assert_eq!(arguments(args(&["-condebug", "+password", "own"]), SERVER, None), ["-condebug", "+password", "own", "+connect", SERVER]);
    }

    #[test]
    fn a_password_cannot_be_more_than_a_password() {
        for fine in ["secret", "Blue-lane_9!", "p%40ss", "\u{e9}t\u{e9}", "a+b"] {
            assert!(password_fits(fine).is_ok(), "{fine}");
        }
        for not in ["two words", "a\"b", "it's", "x;quit", "tab\there", "line\nbreak", "+exec", "-insecure", "\u{a0}"] {
            assert!(password_fits(not).is_err(), "{not:?}");
        }
    }

    #[test]
    fn a_server_behind_relays_is_followed_in_the_log() {
        // As the game wrote it on 27 December 2026.
        let log = "\
12/27 16:12:26 [HostStateManager] CHostStateMgr::QueueNewRequest( Remote Connect ([A:1:2122990594:53237]), 2 )
12/27 16:12:28 [Client] Sending connect to [A:1:2122990594:53237]:1
12/27 16:12:28 [Client] CL:  Connected to '[A:1:2122990594:53237]:1'
12/27 16:12:37 [Client] CL:  Signon traffic \"server\":  incoming 139.956 KB [19 netframes], outgoing 6.975 KB [576 netframes]
";
        let to = |address: &str| Joining::new(crate::place::Place::parse(address).unwrap().in_the_log());
        assert_eq!(to("[A:1:2122990594:53237]").read(log), Some(Outcome::There));
        // One that was there before, with the same numbers in another place.
        assert_eq!(to("[A:1:53237:2122990594]").read(log), None);
        // Its address after it was started again: the game never gets to sending anything.
        let gone = "\
12/27 18:24:41 [HostStateManager] CHostStateMgr::QueueNewRequest( Remote Connect ([A:1:2122990594:53237]), 2 )
12/27 18:24:41 [HostStateManager] HostStateRequest::Start(HSR_GAME):  loop(remoteconnect) id(2) addons() desc(Remote Connect ([A:1:2122990594:53237]))
12/27 18:24:41 [NetSteamConn] Opened Steam Net Connection on socket 'client' to [A:1:2122990594:53237]:1, connection #3622032273 P2P steamid:90300645844337666 vport 0
12/27 18:24:51 [Client] Disconnected from server: NETWORK_DISCONNECT_CONNECT_REQUEST_TIMEDOUT (Failed to connect to [A:1:2122990594:53237]:1. (5003) Timed out attempting to connect)
12/27 18:24:51 [HostStateManager] Discarding pending request 'Remote Connect ([A:1:2122990594:53237]), 2'
12/27 18:24:51 [Client] CL:  Connected to 'loopback:1'
12/27 18:24:52 [Client] CL:  Signon traffic \"server\":  incoming 7.819 KB [6 netframes], outgoing 1.318 KB [6 netframes]
";
        assert_eq!(to("[A:1:2122990594:53237]").read(gone), Some(Outcome::Away(Why::Silence)));
        assert_eq!(to("[A:1:293819394:53238]").read(gone), None);
    }
}
