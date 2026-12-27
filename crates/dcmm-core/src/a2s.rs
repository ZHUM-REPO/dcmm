//! Source engine server queries (A2S_INFO, A2S_PLAYER and A2S_RULES) for the
//! server browser.
//!
//! Protocol: the client sends `FF FF FF FF 54 "Source Engine Query\0"`. The
//! server either answers with an info packet (`0x49`) or with a challenge
//! (`0x41` + 4 bytes), in which case the request is repeated with the
//! challenge appended. The players are asked for the same way with `0x55` and
//! a challenge, `FF FF FF FF` the first time, and answered with `0x44`; its
//! rules with `0x56`, answered with `0x45`. Only packet building and parsing
//! live here; the GUI layer does the UDP I/O.

use crate::error::{Error, Result};
use serde::Serialize;

const PREFIX: [u8; 4] = [0xff, 0xff, 0xff, 0xff];
const REQUEST_PAYLOAD: &[u8] = b"Source Engine Query\0";
pub(crate) const DEFAULT_PORT: u16 = 27015;

/// Builds an A2S_INFO request, optionally answering a challenge.
pub fn info_request(challenge: Option<[u8; 4]>) -> Vec<u8> {
    let mut packet = Vec::with_capacity(4 + 1 + REQUEST_PAYLOAD.len() + 4);
    packet.extend_from_slice(&PREFIX);
    packet.push(0x54);
    packet.extend_from_slice(REQUEST_PAYLOAD);
    if let Some(c) = challenge {
        packet.extend_from_slice(&c);
    }
    packet
}

/// Builds an A2S_PLAYER request, optionally answering a challenge.
pub fn players_request(challenge: Option<[u8; 4]>) -> Vec<u8> {
    let mut packet = PREFIX.to_vec();
    packet.push(0x55);
    packet.extend_from_slice(&challenge.unwrap_or(PREFIX));
    packet
}

/// Builds an A2S_RULES request, optionally answering a challenge.
pub fn rules_request(challenge: Option<[u8; 4]>) -> Vec<u8> {
    let mut packet = PREFIX.to_vec();
    packet.push(0x56);
    packet.extend_from_slice(&challenge.unwrap_or(PREFIX));
    packet
}

/// Somebody playing on a server.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerPlayer {
    /// Empty while they are still joining.
    pub name: String,
    pub score: i32,
    /// How long they have been there.
    pub seconds: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerInfo {
    pub name: String,
    pub map: String,
    pub folder: String,
    pub game: String,
    pub players: u8,
    pub max_players: u8,
    pub bots: u8,
    pub password: bool,
    pub vac: bool,
    pub version: String,
    pub keywords: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Response {
    /// Repeat the request with this challenge.
    Challenge([u8; 4]),
    Info(ServerInfo),
    Players(Vec<ServerPlayer>),
    /// Names and values, as the server's host set them.
    Rules(Vec<(String, String)>),
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn byte(&mut self) -> Result<u8> {
        let b = *self
            .data
            .get(self.pos)
            .ok_or_else(|| Error::invalid("server reply is truncated"))?;
        self.pos += 1;
        Ok(b)
    }

    fn skip(&mut self, n: usize) -> Result<()> {
        if self.pos + n > self.data.len() {
            return Err(Error::invalid("server reply is truncated"));
        }
        self.pos += n;
        Ok(())
    }

    fn four(&mut self) -> Result<[u8; 4]> {
        let bytes = self.data.get(self.pos..self.pos + 4).and_then(|b| b.try_into().ok());
        self.pos += 4;
        bytes.ok_or_else(|| Error::invalid("server reply is truncated"))
    }

    fn string(&mut self) -> Result<String> {
        let rest = &self.data[self.pos..];
        let len = rest
            .iter()
            .position(|b| *b == 0)
            .ok_or_else(|| Error::invalid("server reply is truncated"))?;
        self.pos += len + 1;
        Ok(String::from_utf8_lossy(&rest[..len]).trim().to_string())
    }
}

/// The players of a `0x44` reply. A list that is cut off (a full server's
/// answer can be longer than one packet) keeps the players it has.
fn players(r: &mut Reader) -> Result<Vec<ServerPlayer>> {
    let count = r.byte()?;
    let mut list = Vec::new();
    for _ in 0..count {
        let mut one = || -> Result<ServerPlayer> {
            r.byte()?; // index, 0 for everybody
            let name = r.string()?;
            let score = i32::from_le_bytes(r.four()?);
            let seconds = f32::from_le_bytes(r.four()?);
            // (`as` turns a number that is none, or too large, into the nearest one.)
            Ok(ServerPlayer { name, score, seconds: seconds.max(0.0) as u32 })
        };
        match one() {
            Ok(player) => list.push(player),
            Err(_) => break,
        }
    }
    list.sort_by(|a, b| b.score.cmp(&a.score).then(b.seconds.cmp(&a.seconds)));
    Ok(list)
}

/// The rules of a `0x45` reply. A list that is cut off keeps what it has.
fn rules(r: &mut Reader) -> Result<Vec<(String, String)>> {
    let count = u16::from_le_bytes([r.byte()?, r.byte()?]);
    let mut list = Vec::new();
    for _ in 0..count {
        match (r.string(), r.string()) {
            (Ok(name), Ok(value)) => list.push((name, value)),
            _ => break,
        }
    }
    Ok(list)
}

/// Parses a reply to [`info_request`], [`players_request`] or [`rules_request`].
pub fn parse_response(packet: &[u8]) -> Result<Response> {
    if packet.len() < 5 || packet[..4] != PREFIX {
        return Err(Error::invalid("not a Source engine query reply"));
    }
    match packet[4] {
        0x41 => {
            let challenge: [u8; 4] = packet
                .get(5..9)
                .and_then(|c| c.try_into().ok())
                .ok_or_else(|| Error::invalid("server reply is truncated"))?;
            Ok(Response::Challenge(challenge))
        }
        0x49 => {
            let mut r = Reader {
                data: packet,
                pos: 5,
            };
            r.byte()?; // protocol version
            let name = r.string()?;
            let map = r.string()?;
            let folder = r.string()?;
            let game = r.string()?;
            r.skip(2)?; // app id (short)
            let players = r.byte()?;
            let max_players = r.byte()?;
            let bots = r.byte()?;
            r.skip(2)?; // server type, environment
            let password = r.byte()? != 0;
            let vac = r.byte()? != 0;
            let version = r.string()?;
            // Optional extra data; a missing or cut-off tail is fine.
            let mut keywords = None;
            if let Ok(flags) = r.byte() {
                let mut tail = || -> Result<()> {
                    if flags & 0x80 != 0 {
                        r.skip(2)?; // game port
                    }
                    if flags & 0x10 != 0 {
                        r.skip(8)?; // steam id
                    }
                    if flags & 0x40 != 0 {
                        r.skip(2)?; // spectator port
                        r.string()?; // spectator name
                    }
                    if flags & 0x20 != 0 {
                        keywords = Some(r.string()?).filter(|k| !k.is_empty());
                    }
                    Ok(())
                };
                let _ = tail(); // quiet: some servers leave the rest out
            }
            Ok(Response::Info(ServerInfo {
                name,
                map,
                folder,
                game,
                players,
                max_players,
                bots,
                password,
                vac,
                version,
                keywords,
            }))
        }
        0x44 => Ok(Response::Players(players(&mut Reader { data: packet, pos: 5 })?)),
        0x45 => Ok(Response::Rules(rules(&mut Reader { data: packet, pos: 5 })?)),
        other => Err(Error::invalid(format!(
            "unexpected server reply type 0x{other:02x}"
        ))),
    }
}

/// What somebody typed, short enough for a message.
pub(crate) fn shown(address: &str) -> String {
    if address.chars().count() <= 80 {
        return address.to_string();
    }
    address.chars().take(79).chain(['\u{2026}']).collect()
}

/// Splits `host[:port]` (IPv4, hostname or `[IPv6]:port`), defaulting the port
/// to 27015. Only characters valid in host names are accepted so the result
/// is safe to embed in a `steam://connect/` link.
pub fn parse_address(address: &str) -> Result<(String, u16)> {
    let address = address.trim();
    let bad = || Error::invalid(format!("\"{}\" is not the address of a server. One looks like 203.0.113.10:27015 or play.example.com.", shown(address)));
    let (host, port) = if let Some(rest) = address.strip_prefix('[') {
        let (host, tail) = rest.split_once(']').ok_or_else(bad)?;
        let port = match tail.strip_prefix(':') {
            Some(p) => p.parse::<u16>().map_err(|_| bad())?,
            None if tail.is_empty() => DEFAULT_PORT,
            None => return Err(bad()),
        };
        // quiet: the reason is the message above.
        if host.parse::<std::net::Ipv6Addr>().is_err() {
            return Err(bad());
        }
        (format!("[{host}]"), port)
    } else {
        let (host, port) = match address.rsplit_once(':') {
            Some((h, p)) => (h, p.parse::<u16>().map_err(|_| bad())?),
            None => (address, DEFAULT_PORT),
        };
        let valid = !host.is_empty()
            && host.len() <= 253
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
            && !host.starts_with(['-', '.']);
        if !valid {
            return Err(bad());
        }
        (host.to_ascii_lowercase(), port)
    };
    if port == 0 {
        return Err(bad());
    }
    Ok((host, port))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn players_are_read_with_the_best_first() {
        assert_eq!(players_request(None), [0xff, 0xff, 0xff, 0xff, 0x55, 0xff, 0xff, 0xff, 0xff]);
        assert_eq!(players_request(Some([1, 2, 3, 4]))[5..], [1, 2, 3, 4]);
        let mut p = vec![0xff, 0xff, 0xff, 0xff, 0x44, 3];
        for (name, score, time) in [("Ada", 3i32, 61.5f32), ("Émile", 12, 7.0), ("", -1, f32::NAN)] {
            p.push(0);
            p.extend_from_slice(name.as_bytes());
            p.push(0);
            p.extend_from_slice(&score.to_le_bytes());
            p.extend_from_slice(&time.to_le_bytes());
        }
        let Ok(Response::Players(list)) = parse_response(&p) else { panic!("no players") };
        assert_eq!(list.iter().map(|p| (p.name.as_str(), p.score, p.seconds)).collect::<Vec<_>>(), [("Émile", 12, 7), ("Ada", 3, 61), ("", -1, 0)]);
        // Cut off inside the last player: the others stay.
        let Ok(Response::Players(cut)) = parse_response(&p[..p.len() - 3]) else { panic!("no players") };
        assert_eq!(cut.len(), 2);
        let Ok(Response::Players(none)) = parse_response(&[0xff, 0xff, 0xff, 0xff, 0x44, 0]) else { panic!("no list") };
        assert!(none.is_empty());
        assert!(parse_response(&[0xff, 0xff, 0xff, 0xff, 0x44]).is_err());
    }

    fn info_packet(edf: Option<(u8, &[u8])>) -> Vec<u8> {
        let mut p = vec![0xff, 0xff, 0xff, 0xff, 0x49, 17];
        for s in ["Friday Night Lobby", "dl_midtown", "citadel", "Deadlock"] {
            p.extend_from_slice(s.as_bytes());
            p.push(0);
        }
        p.extend_from_slice(&[0, 0]); // app id
        p.extend_from_slice(&[7, 12, 1]); // players, max, bots
        p.extend_from_slice(b"dw"); // dedicated, windows
        p.extend_from_slice(&[1, 0]); // password, vac
        p.extend_from_slice(b"6.7.1.1\0");
        if let Some((flags, tail)) = edf {
            p.push(flags);
            p.extend_from_slice(tail);
        }
        p
    }

    #[test]
    fn rules_are_names_and_values() {
        assert_eq!(rules_request(None), [0xff, 0xff, 0xff, 0xff, 0x56, 0xff, 0xff, 0xff, 0xff]);
        let mut p = vec![0xff, 0xff, 0xff, 0xff, 0x45, 2, 0];
        p.extend_from_slice(b"dw_ver\x001\0dw_maps\0climb_a:0123456789abcdef:12\0");
        let Ok(Response::Rules(list)) = parse_response(&p) else { panic!("no rules") };
        assert_eq!(list, [("dw_ver".into(), "1".into()), ("dw_maps".into(), "climb_a:0123456789abcdef:12".into())]);
        let Ok(Response::Rules(cut)) = parse_response(&p[..p.len() - 2]) else { panic!("no rules") };
        assert_eq!(cut.len(), 1, "one that is cut off counts for nothing");
        assert!(parse_response(&p[..6]).is_err());
    }

    #[test]
    fn builds_requests() {
        let plain = info_request(None);
        assert_eq!(&plain[..5], &[0xff, 0xff, 0xff, 0xff, 0x54]);
        assert_eq!(&plain[5..], b"Source Engine Query\0");
        let with = info_request(Some([1, 2, 3, 4]));
        assert_eq!(with.len(), plain.len() + 4);
        assert_eq!(&with[with.len() - 4..], &[1, 2, 3, 4]);
    }

    #[test]
    fn parses_info_reply() {
        let mut tail = vec![0x87, 0x69]; // port 27015
        tail.extend_from_slice(b"custom,modded\0");
        let Response::Info(info) = parse_response(&info_packet(Some((0x80 | 0x20, &tail)))).unwrap()
        else {
            panic!("expected info");
        };
        assert_eq!(info.name, "Friday Night Lobby");
        assert_eq!(info.map, "dl_midtown");
        assert_eq!((info.players, info.max_players, info.bots), (7, 12, 1));
        assert!(info.password && !info.vac);
        assert_eq!(info.version, "6.7.1.1");
        assert_eq!(info.keywords.as_deref(), Some("custom,modded"));
    }

    #[test]
    fn tolerates_missing_or_cut_off_extra_data() {
        let Response::Info(info) = parse_response(&info_packet(None)).unwrap() else {
            panic!()
        };
        assert_eq!(info.keywords, None);
        // Flags promise keywords that never arrive.
        let Response::Info(info) = parse_response(&info_packet(Some((0x20, b"abc")))).unwrap() else {
            panic!()
        };
        assert_eq!(info.keywords, None);
    }

    #[test]
    fn parses_challenge_and_rejects_garbage() {
        let challenge = [0xff, 0xff, 0xff, 0xff, 0x41, 9, 8, 7, 6];
        assert_eq!(parse_response(&challenge).unwrap(), Response::Challenge([9, 8, 7, 6]));
        assert!(parse_response(&challenge[..7]).is_err());
        assert!(parse_response(b"hello").is_err());
        assert!(parse_response(&[0xff, 0xff, 0xff, 0xff, 0x99]).is_err());
        let truncated = &info_packet(None)[..20];
        assert!(parse_response(truncated).is_err());
        assert!(parse_response(&[]).is_err());
    }

    #[test]
    fn parses_addresses() {
        assert_eq!(parse_address("203.0.113.9:27016").unwrap(), ("203.0.113.9".into(), 27016));
        assert_eq!(parse_address(" Play.Example.com ").unwrap(), ("play.example.com".into(), 27015));
        assert_eq!(parse_address("[2001:db8::1]:27020").unwrap(), ("[2001:db8::1]".into(), 27020));
        assert_eq!(parse_address("[2001:db8::1]").unwrap().1, 27015);
        for bad in ["", "host:port", "host:0", "a b:1", "host/path:1", "host:1 +exec x", "-x.com", "[::1", "[zz]:1", "[A:1:3481551874:53236]", "[a:b]:1"] {
            assert!(parse_address(bad).is_err(), "{bad}");
        }
    }
}
