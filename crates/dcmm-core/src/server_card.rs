//! A server card: a small file on the web that says where a server is right
//! now. A server behind Valve's relays has another address after every start.
//! Its host keeps the newest one in such a card, and the lists of friends
//! hold the address of the card.
//!
//! The card is somebody else's word. Everything in it is checked, and nothing
//! is started or fetched because of what it says.

use crate::a2s;
use crate::error::{Error, Result};
use crate::place::Place;
use serde::Serialize;
use serde_json::Value;
use url::Url;

/// No card needs more.
pub const MOST_BYTES: u64 = 64 << 10;
/// What the card is called in a repository, when only that is given.
const NAME: &str = "server.json";
/// The kind of card that is understood here.
const FORMAT: u64 = 1;
const MOST_NAME: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    pub name: String,
    /// `None`: the server is closed.
    pub address: Option<String>,
    /// When the server started, in Unix seconds.
    pub started: Option<i64>,
    pub map: Option<String>,
    pub password: bool,
    /// What a server with an open port would say when it is asked: see
    /// [`crate::server_files::read`].
    #[serde(skip)]
    pub rules: Vec<(String, String)>,
}

fn no_card(why: &str) -> Error {
    Error::invalid(format!("The file at this address is not a server card: {why}."))
}

/// At most `most` characters on one line.
fn line(text: &str, most: usize) -> String {
    text.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ").chars().take(most).collect()
}

pub fn read(bytes: &[u8]) -> Result<Card> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    if bytes.trim_ascii_start().starts_with(b"<") {
        return Err(no_card("it is a web page. On GitHub, open the file itself and copy the address of that page"));
    }
    let card: Value = serde_json::from_slice(bytes).map_err(|e| no_card(&format!("it cannot be read ({e})")))?;
    match card.get("format").and_then(Value::as_u64) {
        Some(FORMAT) => {}
        Some(newer) if newer > FORMAT => return Err(Error::invalid("This server card is for a newer DCMM than yours. Update DCMM, then try again.")),
        _ => return Err(no_card("it does not say which format it has")),
    }
    let name = line(card["name"].as_str().unwrap_or_default(), MOST_NAME);
    if name.is_empty() {
        return Err(no_card("it has no name"));
    }
    let address = match card.get("address") {
        Some(Value::Null) => None,
        Some(Value::String(text)) => match Place::read(text)? {
            (bare, place) if bare == text => Some(place.to_string()),
            _ => return Err(no_card("there is more than an address where the server's address should be")),
        },
        _ => return Err(no_card("it does not say where the server is")),
    };
    let started = card.get("started").and_then(Value::as_str).and_then(|text| match text.parse::<jiff::Timestamp>() {
        Ok(at) => Some(at.as_second()),
        Err(e) => {
            log::info!("a server card has a start time that cannot be read: {e}");
            None
        }
    });
    let map = card.get("map").and_then(Value::as_str).map(|m| line(m, 64)).filter(|m| !m.is_empty());
    let rules = card.get("rules").and_then(Value::as_object).into_iter().flatten();
    let rules = rules.filter_map(|(name, value)| match value {
        Value::String(text) => Some((name.clone(), text.clone())),
        Value::Number(_) | Value::Bool(_) => Some((name.clone(), value.to_string())),
        _ => None,
    });
    Ok(Card { name, address, started, map, password: card["password"].as_bool().unwrap_or(false), rules: rules.collect() })
}

/// Where a card is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub url: Url,
    /// `url` is GitHub's API, which knows of a change at once, but answers
    /// only sixty times an hour. After that, the file is read here, where it
    /// can be five minutes old.
    pub instead: Option<Url>,
}

/// Whether an address is one of a card, not of a server.
pub fn is_card(address: &str) -> bool {
    let address = address.trim_start().as_bytes();
    [&b"https://"[..], b"http://"].iter().any(|s| address.len() >= s.len() && address[..s.len()].eq_ignore_ascii_case(s))
}

/// The address as a log may have it: what stands behind the file can be a key.
pub fn for_log(address: &str) -> String {
    if is_card(address) { address.trim().split(['?', '#']).next().unwrap_or_default().to_string() } else { address.to_string() }
}

/// Reads the web address of a card. The page GitHub shows for a file will do,
/// because that is what people copy, and so will the page of a repository or
/// of a folder in it: the card is the `server.json` there.
pub fn source(address: &str) -> Result<Source> {
    let refuse = |why: String| Error::invalid(format!("\"{}\" cannot be the address of a server card: {why}.", a2s::shown(address.trim())));
    let mut url = Url::parse(address.trim()).map_err(|e| refuse(e.to_string()))?;
    if url.scheme() != "https" {
        return Err(refuse("it has to begin with https://".into()));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(refuse("there is a login in it".into()));
    }
    url.set_fragment(None);
    let path: Vec<&str> = url.path_segments().map(Iterator::collect).unwrap_or_default();
    // One with a key of its own is for a private file: only that address opens it.
    let open = !url.query_pairs().any(|(name, _)| name == "token");
    let on_github = match (url.host_str().unwrap_or_default(), path.as_slice()) {
        ("github.com" | "www.github.com", [owner, repository, "blob" | "raw", rest @ ..]) if open => github(owner, repository, rest),
        // Without a branch it is the repository's main one, whatever that is called.
        ("github.com" | "www.github.com", [owner, repository] | [owner, repository, ""]) if !repository.is_empty() => {
            let repository = repository.strip_suffix(".git").unwrap_or(repository);
            let card = |of: &str, before: &str| Url::parse(&format!("https://{of}{owner}/{repository}/{before}/{NAME}"));
            // quiet: an address made of parts of one.
            card("api.github.com/repos/", "contents").ok().map(|url| Source { url, instead: card("raw.githubusercontent.com/", "HEAD").ok() })
        }
        ("github.com" | "www.github.com", [owner, repository, "tree", rest @ ..]) => {
            let folder: Vec<&str> = rest.iter().copied().filter(|p| !p.is_empty()).chain([NAME]).collect();
            github(owner, repository, &folder)
        }
        ("raw.githubusercontent.com", [owner, repository, rest @ ..]) if open => github(owner, repository, rest),
        ("api.github.com", ["repos", owner, repository, "contents", file @ ..]) if open => {
            let branch = url.query_pairs().find(|(name, _)| name == "ref").map_or_else(|| "HEAD".to_string(), |(_, branch)| branch.into_owned());
            let plain = format!("https://raw.githubusercontent.com/{owner}/{repository}/{branch}/{}", file.join("/"));
            // quiet: without it there is only the API.
            Some(Source { url: url.clone(), instead: Url::parse(&plain).ok() })
        }
        _ => None,
    };
    Ok(on_github.unwrap_or(Source { url, instead: None }))
}

/// `rest`: the branch and the file, as they stand in GitHub's addresses.
fn github(owner: &str, repository: &str, rest: &[&str]) -> Option<Source> {
    let rest = rest.strip_prefix(&["refs", "heads"]).unwrap_or(rest);
    let (branch, file) = rest.split_first()?;
    if file.last().is_none_or(|name| name.is_empty()) {
        return None;
    }
    let file = file.join("/");
    let mut api = Url::parse(&format!("https://api.github.com/repos/{owner}/{repository}/contents/{file}")).ok()?;
    // In an address of a page the branch is written as one in a path is.
    api.set_query(Some(&format!("ref={}", branch.replace('&', "%26").replace('+', "%2B"))));
    Some(Source { url: api, instead: Some(Url::parse(&format!("https://raw.githubusercontent.com/{owner}/{repository}/{branch}/{file}")).ok()?) })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARD: &str = r#"{
  "format": 1,
  "name": "ZZ's Deadlock PvE",
  "address": "[A:1:3481551874:53236]",
  "started": "2026-12-27T13:20:05Z",
  "map": "dl_midtown",
  "password": false,
  "rules": { "dw_ver": "1" }
}"#;

    fn with(change: impl FnOnce(&mut Value)) -> Result<Card> {
        let mut card: Value = serde_json::from_str(CARD).unwrap();
        change(&mut card);
        read(card.to_string().as_bytes())
    }

    #[test]
    fn a_card_says_where_its_server_is() {
        let card = read(CARD.as_bytes()).unwrap();
        assert_eq!((card.name.as_str(), card.address.as_deref(), card.map.as_deref()), ("ZZ's Deadlock PvE", Some("[A:1:3481551874:53236]"), Some("dl_midtown")));
        assert_eq!((card.started, card.password), (Some(1_798_377_605), false));
        // What the rules say is read as if the server had said it.
        assert!(crate::server_files::read(&card.rules).unwrap().pieces.is_empty());
        // Windows' editor writes a mark in front of the text.
        assert_eq!(read(format!("\u{feff}{CARD}\r\n").as_bytes()).unwrap(), card);
        // Only three things have to be there.
        let bare = read(br#"{"format":1,"name":"A","address":"play.example.com"}"#).unwrap();
        assert_eq!(bare, Card { name: "A".into(), address: Some("play.example.com:27015".into()), started: None, map: None, password: false, rules: vec![] });
        // A server that is closed says so.
        assert_eq!(with(|c| c["address"] = Value::Null).unwrap().address, None);
    }

    #[test]
    fn what_a_card_should_not_have_is_refused_or_left_out() {
        let why = |card: Result<Card>| card.unwrap_err().to_string();
        assert!(why(with(|c| c["format"] = 2.into())).contains("for a newer DCMM"));
        for format in [Value::Null, 0.into(), "1".into()] {
            assert!(why(with(|c| c["format"] = format)).contains("not a server card"));
        }
        assert!(why(with(|c| drop(c.as_object_mut().unwrap().remove("address")))).contains("where the server is"));
        for address in ["[A:1:1]", "[A:1:1:1] +exec x", "connect [A:1:1:1]", " [A:1:1:1]", "host/path", "", "https://example.com"] {
            assert!(with(|c| c["address"] = address.into()).is_err(), "{address}");
        }
        assert!(with(|c| c["address"] = 5.into()).is_err());
        assert!(why(with(|c| c["name"] = " \n ".into())).contains("no name"));
        assert_eq!(with(|c| c["name"] = "a\u{7}\nb".into()).unwrap().name, "a b");
        assert_eq!(with(|c| c["name"] = "x".repeat(200).into()).unwrap().name.len(), 64);
        // What it need not have does not spoil it.
        let odd = with(|c| {
            c["started"] = "yesterday".into();
            c["map"] = 7.into();
            c["password"] = "yes".into();
            c["rules"] = serde_json::json!({ "dw_ver": 1, "x": null });
        });
        let odd = odd.unwrap();
        assert_eq!((odd.started, odd.map, odd.password, odd.rules), (None, None, false, vec![("dw_ver".to_string(), "1".to_string())]));
        assert!(why(read(b"{ \"format\": 1,")).contains("cannot be read"));
        assert!(why(read(b"\n<!DOCTYPE html><html>")).contains("a web page"));
        assert!(why(read(b"[]")).contains("not a server card") && read(b"").is_err());
    }

    #[test]
    fn the_page_github_shows_leads_to_the_file() {
        let to = |address: &str| {
            let source = source(address).unwrap();
            (source.url.to_string(), source.instead.map(|u| u.to_string()).unwrap_or_default())
        };
        let api = "https://api.github.com/repos/some-one/cards/contents/pve/server.json?ref=main".to_string();
        let plain = "https://raw.githubusercontent.com/some-one/cards/main/pve/server.json".to_string();
        for address in [
            "https://github.com/some-one/cards/blob/main/pve/server.json",
            " https://github.com/some-one/cards/blob/main/pve/server.json?plain=1#L3 ",
            "https://github.com/some-one/cards/raw/refs/heads/main/pve/server.json",
            "https://raw.githubusercontent.com/some-one/cards/main/pve/server.json",
            "https://raw.githubusercontent.com/some-one/cards/refs/heads/main/pve/server.json",
        ] {
            assert_eq!(to(address), (api.clone(), plain.clone()), "{address}");
        }
        assert_eq!(to(&api), (api.clone(), plain));
        assert_eq!(to("https://api.github.com/repos/a/b/contents/c.json").1, "https://raw.githubusercontent.com/a/b/HEAD/c.json");
        // The page of the repository: what a host gives to friends.
        for address in ["https://github.com/some-one/pve", "https://github.com/some-one/pve/", "https://www.github.com/some-one/pve.git", "https://github.com/some-one/pve?tab=readme-ov-file#join"] {
            assert_eq!(to(address), ("https://api.github.com/repos/some-one/pve/contents/server.json".into(), "https://raw.githubusercontent.com/some-one/pve/HEAD/server.json".into()), "{address}");
        }
        assert_eq!(to("https://github.com/some-one/pve/tree/main/cards/").0, "https://api.github.com/repos/some-one/pve/contents/cards/server.json?ref=main");
        assert_eq!(to("https://github.com/some-one/pve/tree/main").0, "https://api.github.com/repos/some-one/pve/contents/server.json?ref=main");
        // Anything else is read where it is.
        for address in ["https://example.com/server.json", "https://github.com/some-one", "https://github.com/some-one/cards/blob/main", "https://raw.githubusercontent.com/a/b/main/c.json?token=abc"] {
            assert_eq!(to(address), (address.to_string(), String::new()), "{address}");
        }
        for address in ["http://example.com/server.json", "https://me:secret@example.com/x", "ftp://example.com/x", "https://", "example.com/server.json"] {
            assert!(source(address).is_err(), "{address}");
        }
        assert_eq!(for_log("https://example.com/a.json?token=abc#x"), "https://example.com/a.json");
        assert_eq!(for_log("[A:1:1:1]"), "[A:1:1:1]");
        assert!(is_card("https://example.com/a") && is_card(" HTTP://example.com") && !is_card("https.example.com") && !is_card("[A:1:1:1]"));
    }
}
