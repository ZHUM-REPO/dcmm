//! Where a server is joined, as somebody types it, or pastes it from a chat.

use crate::a2s;
use crate::error::{Error, Result};
use std::fmt;

/// What a server's Steam address looks like, for messages.
pub const EXAMPLE: &str = "[A:1:3481551874:53236]";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// A name or an IP, and the port.
    Host { host: String, port: u16 },
    /// What Steam calls the server. The way there goes through Valve's
    /// relays: nobody learns where it stands, it needs no open port, and it
    /// answers no question from outside the game.
    Steam(String),
}

impl Place {
    /// Reads an address. The command for the game's console with one in it
    /// (`connect ...`) will do, too: that is what people send each other.
    pub fn parse(text: &str) -> Result<Place> {
        Place::read(text).map(|(_, place)| place)
    }

    /// The same, with the address as it was typed.
    pub fn read(text: &str) -> Result<(&str, Place)> {
        let text = text.trim();
        let address = match text.split_once(char::is_whitespace) {
            Some((command, rest)) if command.eq_ignore_ascii_case("connect") => rest.trim(),
            _ => text,
        };
        if is_steam_address(address) {
            return Ok((address, Place::Steam(address.to_string())));
        }
        let (host, port) = a2s::parse_address(address).map_err(|e| looks_like_steam(address).unwrap_or(e))?;
        Ok((address, Place::Host { host, port }))
    }

    /// The ways in which the game writes it into its console log.
    pub fn in_the_log(&self) -> Vec<String> {
        let address = self.to_string();
        match self {
            Place::Host { .. } => vec![address],
            Place::Steam(_) => vec![format!("{address}:1"), format!("={address}:1"), format!("={address}"), address],
        }
    }
}

/// As the game's `connect` takes it.
impl fmt::Display for Place {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Place::Host { host, port } => write!(f, "{host}:{port}"),
            Place::Steam(address) => f.write_str(address),
        }
    }
}

/// `[A:1:3481551874:53236]`, a server without an account of its own, which
/// gets another one at every start; or `[G:1:12345678]`, one with an account,
/// which keeps it. Nothing else passes: this ends up on a command line.
pub fn is_steam_address(text: &str) -> bool {
    let Some(inside) = text.strip_prefix('[').and_then(|t| t.strip_suffix(']')) else { return false };
    let mut parts = inside.split(':');
    let numbers = match parts.next() {
        Some("A") => 3,
        Some("G") => 2,
        _ => return false,
    };
    let rest: Vec<&str> = parts.collect();
    rest.len() == numbers && rest.iter().all(|p| (1..=10).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
}

/// Why something that begins like a Steam address is none of a server.
fn looks_like_steam(address: &str) -> Option<Error> {
    let kind = address.strip_prefix('[')?.split(':').next()?;
    let shown = a2s::shown(address);
    Some(Error::invalid(match kind {
        "A" | "G" => format!("\"{shown}\" is not a server's Steam address. One looks like {EXAMPLE}, with nothing before or after it."),
        "U" => format!("\"{shown}\" is the Steam ID of a player, not the address of a server. A server's looks like {EXAMPLE}."),
        _ => return None,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_servers_steam_address_is_told_from_everything_else() {
        for right in ["[A:1:3481551874:53236]", "[A:1:1:1]", "[G:1:12345678]", " [A:1:2122990594:53237]\n", "connect [A:1:1:1]", "Connect  [G:1:12345678] "] {
            let Ok(Place::Steam(address)) = Place::parse(right) else { panic!("{right}") };
            assert!(is_steam_address(&address) && right.contains(&address), "{right}");
        }
        for wrong in [
            "[A:1:1:1] +exec x", "[A:1:1]", "[U:1:1]", "[A:1:1:1", "A:1:1:1]", "[A:1:1:1]:1", "=[A:1:1:1]", "[A:1:1:1:1]", "[A:1:1:]", "[A:1:1:-1]", "[A:1:1:0x1]", "[a:1:1:1]", "[A:1:12345678901:1]",
            "[G:1:1:1]", "[G:1]", "[g:1:1]", "[A]", "[]", "[", "", "[A:1:1:1]\" +quit \"", "[A:1:1:1];quit", "[A:1:1:1]\nquit", "[A: 1:1:1]", "[A:1:1:\u{0661}]", "connect [A:1:1]",
        ] {
            let read = Place::parse(wrong);
            assert!(read.is_err(), "{wrong:?}: {read:?}");
        }
    }

    #[test]
    fn the_reason_says_what_is_wrong() {
        let why = |text: &str| Place::parse(text).unwrap_err().to_string();
        assert!(why("[A:1:1]").contains("\"[A:1:1]\" is not a server's Steam address") && why("[A:1:1]").contains(EXAMPLE));
        assert!(why("[A:1:1:1] +exec x").contains("nothing before or after it"));
        assert!(why("[U:1:1]").contains("the Steam ID of a player"));
        assert!(why("a b").contains("is not the address of a server"));
    }

    #[test]
    fn other_addresses_are_read_as_before() {
        let host = |text: &str| match Place::parse(text) {
            Ok(Place::Host { host, port }) => (host, port),
            other => panic!("{text}: {other:?}"),
        };
        assert_eq!(host("203.0.113.9"), ("203.0.113.9".into(), 27015));
        assert_eq!(host("connect Play.Example.com:27016"), ("play.example.com".into(), 27016));
        assert_eq!(host("[2001:db8::1]:27020"), ("[2001:db8::1]".into(), 27020));
        // Hexadecimal digits do not make it a Steam address.
        assert_eq!(host("[A::1]").0, "[A::1]");
        assert_eq!(Place::parse("[2001:db8::1]").unwrap().to_string(), "[2001:db8::1]:27015");
    }

    #[test]
    fn the_game_writes_a_steam_address_in_its_own_way() {
        let place = Place::parse("[A:1:2122990594:53237]").unwrap();
        assert_eq!(place.to_string(), "[A:1:2122990594:53237]");
        assert!(place.in_the_log().contains(&"[A:1:2122990594:53237]:1".to_string()));
        assert_eq!(Place::parse("203.0.113.9").unwrap().in_the_log(), ["203.0.113.9:27015"]);
    }
}
