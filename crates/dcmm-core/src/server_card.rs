//! A server card: a small file on the web that says where a server is right
//! now. A server behind Valve's relays has another address after every start.
//! Its host keeps the newest one in such a card, and the lists of friends
//! hold the address of the card.
//!
//! The card is somebody else's word. Everything in it is checked, and nothing
//! is started or fetched because of what it says.
//!
//! It can lie on a secret page of GitHub, a gist that only those find who have
//! its address. So the address of a gist stands in no message and no log.

use crate::a2s;
use crate::error::{Error, Result};
use crate::place::Place;
use crate::util;
use crate::vpk;
use base64::prelude::{Engine as _, BASE64_STANDARD};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use url::Url;

/// A card can have files inside. Five of one megabyte, written in letters,
/// are 6.7.
pub const MOST_BYTES: u64 = 7 << 20;
const MOST_FILES: usize = 5;
const MOST_FILE_BYTES: u64 = 1 << 20;
/// What the card is called in a repository or on a gist, when only that is given.
const NAME: &str = "server.json";
/// All that is said about where a gist is.
const GIST: &str = "gist.github.com";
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
    /// Small mods that the players of this server should have.
    #[serde(skip)]
    pub files: Vec<CardFile>,
    /// Files in the card that are not as they should be, and why.
    #[serde(skip)]
    pub left_out: Vec<String>,
}

/// A small mod, as it lies in a card: a whole VPK, checked.
#[derive(Clone, PartialEq, Eq)]
pub struct CardFile {
    pub name: String,
    /// Its SHA-256, in small letters.
    pub hash: String,
    pub bytes: Vec<u8>,
}

impl std::fmt::Debug for CardFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({} bytes, {})", self.name, self.bytes.len(), self.hash)
    }
}

/// One file of a card, or why it cannot be used.
fn file(entry: &Value) -> std::result::Result<CardFile, String> {
    let hash = entry["sha256"].as_str().unwrap_or_default().to_ascii_lowercase();
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("the card does not name its checksum".into());
    }
    let size = entry["size"].as_u64().ok_or("the card does not say how large it is")?;
    if size > MOST_FILE_BYTES {
        return Err("it is larger than 1 MB".into());
    }
    // Some programs write it on several lines.
    let data: String = entry["data"].as_str().ok_or("it is not in the card")?.split_ascii_whitespace().collect();
    let bytes = BASE64_STANDARD.decode(data).map_err(|e| format!("it cannot be read ({e})"))?;
    if bytes.len() as u64 != size || util::hex(&Sha256::digest(&bytes)) != hash {
        return Err("it is not the file that the card names".into());
    }
    match vpk::directory_of(&bytes) {
        Ok(directory) if directory.max_chunk_index().is_none() => Ok(CardFile { name: String::new(), hash, bytes }),
        Ok(_) => Err("it is only a part of a mod".into()),
        Err(why) => Err(format!("it is no mod: {why}")),
    }
}

/// The files of a card, and what is wrong with the others.
fn files(card: &Value) -> (Vec<CardFile>, Vec<String>) {
    let (mut good, mut left_out): (Vec<CardFile>, Vec<String>) = Default::default();
    let entries = card.get("files").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    for entry in entries.iter().take(MOST_FILES) {
        let name = Some(line(entry["name"].as_str().unwrap_or_default(), MOST_NAME)).filter(|n| !n.is_empty()).unwrap_or_else(|| "a file without a name".into());
        match file(entry) {
            Ok(file) if good.iter().any(|g| g.hash == file.hash) => {}
            Ok(file) => good.push(CardFile { name, ..file }),
            Err(why) => left_out.push(format!("{name}: {why}")),
        }
    }
    if entries.len() > MOST_FILES {
        left_out.push(format!("{} more: a card can bring {MOST_FILES}", entries.len() - MOST_FILES));
    }
    (good, left_out)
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
    let (files, left_out) = files(&card);
    for why in &left_out {
        log::warn!("the card of \"{name}\" brings a file that is left out: {why}");
    }
    Ok(Card { name, address, started, map, password: card["password"].as_bool().unwrap_or(false), rules: rules.collect(), files, left_out })
}

/// Where a card is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub url: Url,
    /// `url` is GitHub's API, which knows of a change at once, but answers
    /// only sixty times an hour. After that, the file is read here, where it
    /// can be five minutes old.
    pub instead: Option<Url>,
    /// `url` answers with all that is on a gist: see [`in_gist`].
    pub gist: bool,
}

/// What is on a gist.
#[derive(Debug, PartialEq, Eq)]
pub enum InGist {
    Card(Vec<u8>),
    /// It is larger than what GitHub says at once. This address is the one of
    /// this very version.
    At(Url),
}

/// Finds the card in GitHub's answer about a gist.
pub fn in_gist(answer: &[u8]) -> Result<InGist> {
    let gist: Value = serde_json::from_slice(answer).map_err(|e| no_card(&format!("GitHub's answer cannot be read ({e})")))?;
    let files = gist["files"].as_object();
    let only = |f: &'_ serde_json::Map<String, Value>| if f.len() == 1 { f.values().next().cloned() } else { None };
    let file = files.and_then(|f| f.get(NAME).cloned().or_else(|| only(f))).ok_or_else(|| Error::invalid(format!("There is no {NAME} on this page of GitHub, so there is no server card. Ask whoever runs the server for the right address.")))?;
    if file["truncated"].as_bool() == Some(true) {
        let whole = file["raw_url"].as_str().and_then(|u| Url::parse(u).ok()).filter(|u| u.scheme() == "https" && u.host_str() == Some("gist.githubusercontent.com"));
        return whole.map(InGist::At).ok_or_else(|| no_card("GitHub does not say where all of it is"));
    }
    file["content"].as_str().map(|text| InGist::Card(text.as_bytes().to_vec())).ok_or_else(|| no_card("there is nothing in it"))
}

/// The number of a gist in one of its addresses, and whose it is, if that is said.
fn gist(url: &Url) -> Option<(Option<&str>, String)> {
    // The page can be had with an ending, too, such as `.git`.
    let number = |part: &str| part.split('.').next().filter(|n| n.len() >= 20 && n.bytes().all(|b| b.is_ascii_hexdigit())).map(str::to_ascii_lowercase);
    let path: Vec<&str> = url.path_segments()?.filter(|p| !p.is_empty()).collect();
    match (url.host_str()?, path.as_slice()) {
        ("api.github.com", ["gists", id, ..]) => Some((None, number(id)?)),
        ("gist.github.com" | "gist.githubusercontent.com", [first, rest @ ..]) => match number(first) {
            Some(id) => Some((None, id)),
            None => Some((Some(*first), number(rest.first()?)?)),
        },
        _ => None,
    }
}

/// The address of a card in what somebody typed or pasted; `None`: it is
/// something else. A gist has many addresses, and some lead to an old version
/// of it for ever, so it gets the one of its page.
pub fn typed(text: &str) -> Option<String> {
    let text = text.trim().trim_matches(['<', '>', '"', '\'']);
    let begins = |with: &&str| text.get(..with.len()).is_some_and(|start| start.eq_ignore_ascii_case(with));
    let address = match is_card(text) {
        true => text.to_string(),
        false if ["gist.github.com/", "github.com/", "www.github.com/"].iter().any(begins) => format!("https://{text}"),
        false => return None,
    };
    // quiet: what is no address is refused by `source`, with the reason.
    let url = Url::parse(&address).ok();
    let page = url.as_ref().and_then(gist).map(|(owner, id)| owner.map_or_else(|| format!("https://{GIST}/{id}"), |owner| format!("https://{GIST}/{owner}/{id}")));
    Some(page.unwrap_or(address))
}

/// Whether an address is one of a card, not of a server.
pub fn is_card(address: &str) -> bool {
    let address = address.trim_start().as_bytes();
    [&b"https://"[..], b"http://"].iter().any(|s| address.len() >= s.len() && address[..s.len()].eq_ignore_ascii_case(s))
}

/// The address as messages and the log may have it. What stands behind the
/// file can be a key, and whoever has the address of a secret gist has what is
/// on it.
pub fn for_log(address: &str) -> String {
    if !is_card(address) {
        return address.to_string();
    }
    let short = address.trim().split(['?', '#']).next().unwrap_or_default();
    if is_secret(short) { GIST.to_string() } else { short.to_string() }
}

/// Whether this has to do with a gist, whole or not.
pub fn is_secret(text: &str) -> bool {
    let small = text.to_ascii_lowercase();
    ["gist.github", "api.github.com/gists"].iter().any(|g| small.contains(g))
}

/// Reads the web address of a card. The page GitHub shows for a file will do,
/// because that is what people copy, and so will the page of a repository or
/// of a folder in it: the card is the `server.json` there.
pub fn source(address: &str) -> Result<Source> {
    let refuse = |why: String| Error::invalid(format!("\"{}\" cannot be the address of a server card: {why}.", a2s::shown(&for_log(address))));
    let mut url = Url::parse(address.trim()).map_err(|e| refuse(e.to_string()))?;
    if url.scheme() != "https" {
        return Err(refuse("it has to begin with https://".into()));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(refuse("there is a login in it".into()));
    }
    url.set_fragment(None);
    if let Some((owner, id)) = gist(&url) {
        let page = |address: String| Url::parse(&address).map_err(|e| refuse(e.to_string()));
        let plain = owner.map_or_else(|| format!("https://{GIST}/{id}/raw/{NAME}"), |owner| format!("https://gist.githubusercontent.com/{owner}/{id}/raw/{NAME}"));
        return Ok(Source { url: page(format!("https://api.github.com/gists/{id}"))?, instead: Some(page(plain)?), gist: true });
    }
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
            card("api.github.com/repos/", "contents").ok().map(|url| Source { url, instead: card("raw.githubusercontent.com/", "HEAD").ok(), gist: false })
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
            Some(Source { url: url.clone(), instead: Url::parse(&plain).ok(), gist: false })
        }
        _ => None,
    };
    Ok(on_github.unwrap_or(Source { url, instead: None, gist: false }))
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
    Some(Source { url: api, instead: Some(Url::parse(&format!("https://raw.githubusercontent.com/{owner}/{repository}/{branch}/{file}")).ok()?), gist: false })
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
        assert_eq!(bare, Card { name: "A".into(), address: Some("play.example.com:27015".into()), started: None, map: None, password: false, rules: vec![], files: vec![], left_out: vec![] });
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

    const ID: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn a_card_on_a_secret_page_is_found_and_its_address_stays_secret() {
        let older = "0".repeat(40);
        let with_owner = [
            format!("https://gist.github.com/ZHUM-REPO/{ID}"),
            format!("https://gist.github.com/ZHUM-REPO/{}#file-server-json", ID.to_uppercase()),
            format!(" http://gist.github.com/ZHUM-REPO/{ID}/{older}?permalink_comment_id=5 "),
            format!("gist.github.com/ZHUM-REPO/{ID}.git"),
            // What the button "Raw" leads to is this very version for ever.
            format!("https://gist.githubusercontent.com/ZHUM-REPO/{ID}/raw/{older}/server.json"),
        ];
        for address in &with_owner {
            let page = typed(address).unwrap();
            assert_eq!(page, format!("https://gist.github.com/ZHUM-REPO/{ID}"), "{address}");
            let source = source(&page).unwrap();
            assert_eq!(source.url.as_str(), format!("https://api.github.com/gists/{ID}"));
            assert_eq!(source.instead.unwrap().as_str(), format!("https://gist.githubusercontent.com/ZHUM-REPO/{ID}/raw/server.json"));
            assert!(source.gist);
        }
        for address in [format!("https://gist.github.com/{ID}"), format!("https://api.github.com/gists/{ID}"), format!("https://gist.github.com/{ID}/{older}")] {
            let page = typed(&address).unwrap();
            assert_eq!(page, format!("https://gist.github.com/{ID}"), "{address}");
            assert_eq!(source(&page).unwrap().instead.unwrap().as_str(), format!("https://gist.github.com/{ID}/raw/server.json"));
        }
        // Nobody reads the address in a message or in the log, whatever it looks like.
        let odd = [format!("http://gist.github.com/ZHUM-REPO/{ID}"), format!("https://me@gist.github.com/ZHUM-REPO/{ID}"), format!("HTTPS://GIST.GITHUB.COM/ZHUM-REPO/{ID}")];
        for address in with_owner.iter().chain(&odd).filter(|a| is_card(a)) {
            assert_eq!(for_log(address), "gist.github.com", "{address}");
        }
        assert_eq!(for_log(&format!("https://api.github.com/gists/{ID}")), "gist.github.com");
        let refused = source(&odd[0]).unwrap_err().to_string();
        assert!(refused.contains("\"gist.github.com\"") && !refused.contains(ID), "{refused}");
        assert!(is_secret(&format!("htps:/gist.github.com/ZHUM-REPO/{ID}")) && !is_secret("https://github.com/some-one/pve"));
        // A page of somebody who has gists is none.
        assert!(!source("https://gist.github.com/ZHUM-REPO").unwrap().gist);
    }

    #[test]
    fn the_card_is_found_among_the_files_of_a_page() {
        let answer = |files: Value| in_gist(serde_json::json!({ "id": ID, "public": false, "files": files }).to_string().as_bytes());
        let card = InGist::Card(CARD.as_bytes().to_vec());
        assert_eq!(answer(serde_json::json!({ "README.md": { "content": "Hello" }, "server.json": { "content": CARD, "truncated": false } })).unwrap(), card);
        assert_eq!(answer(serde_json::json!({ "gistfile1.txt": { "content": CARD } })).unwrap(), card);
        let why = |files: Value| answer(files).unwrap_err().to_string();
        assert!(why(serde_json::json!({ "a.json": { "content": "" }, "b.json": { "content": "" } })).contains("no server.json"));
        assert!(why(serde_json::json!({})).contains("no server.json"));
        // A large one is read where all of it is, and nowhere else.
        let raw = format!("https://gist.githubusercontent.com/ZHUM-REPO/{ID}/raw/{}/server.json", "0".repeat(40));
        let large = |raw: &str| serde_json::json!({ "server.json": { "content": "{", "truncated": true, "raw_url": raw } });
        assert_eq!(answer(large(&raw)).unwrap(), InGist::At(Url::parse(&raw).unwrap()));
        assert!(answer(large("https://example.com/server.json")).is_err());
        assert!(in_gist(b"<html>").is_err() && in_gist(b"[]").is_err());
    }

    fn enclosed(name: &str, bytes: &[u8]) -> Value {
        serde_json::json!({ "name": name, "sha256": util::hex(&Sha256::digest(bytes)), "size": bytes.len(), "data": BASE64_STANDARD.encode(bytes) })
    }

    #[test]
    fn the_files_in_a_card_are_checked() {
        let vpk = crate::testutil::build_vpk(&[("panorama/targets.vxml_c", b"nothing")]);
        let good = enclosed("mvm_targets.vpk", &vpk);
        let card = with(|c| c["files"] = Value::Array(vec![good.clone()])).unwrap();
        assert_eq!((card.files.len(), card.files[0].name.as_str(), card.left_out.len()), (1, "mvm_targets.vpk", 0));
        assert_eq!(card.files[0].bytes, vpk);
        // On several lines, in large letters, and twice.
        let mut lines = good.clone();
        let data = good["data"].as_str().unwrap();
        lines["data"] = format!("{}\r\n{}\n", &data[..20], &data[20..]).into();
        lines["sha256"] = good["sha256"].as_str().unwrap().to_uppercase().into();
        assert_eq!(with(|c| c["files"] = Value::Array(vec![lines, good.clone()])).unwrap().files, card.files);

        let changed = |key: &str, value: Value| {
            let mut file = good.clone();
            file[key] = value;
            file
        };
        let parts = crate::testutil::build_vpk(&[("a/b.txt", b"x")]);
        for (file, why) in [
            (changed("sha256", "0".repeat(64).into()), "not the file that the card names"),
            (changed("sha256", "abc".into()), "does not name its checksum"),
            (changed("size", 5.into()), "not the file that the card names"),
            (changed("size", Value::Null), "how large"),
            (changed("size", ((1 << 20) + 1).into()), "larger than 1 MB"),
            (changed("data", "%%%".into()), "cannot be read"),
            (changed("data", Value::Null), "not in the card"),
            (enclosed("program.exe", b"MZ and much more than that, for sure"), "no mod"),
            (enclosed("half.vpk", &parts[..parts.len() / 2]), "no mod"),
        ] {
            let card = with(|c| c["files"] = Value::Array(vec![file])).unwrap();
            assert_eq!(card.files, [], "{why}");
            assert!(card.left_out[0].contains(why), "{:?}", card.left_out);
        }
        // So many are enough.
        let many = with(|c| c["files"] = (0..7).map(|n| enclosed(&format!("{n}.vpk"), &crate::testutil::build_vpk(&[("a/b.txt", &[n])]))).collect()).unwrap();
        assert_eq!((many.files.len(), many.left_out.as_slice()), (5, &["2 more: a card can bring 5".to_string()][..]));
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
        assert_eq!(typed(" github.com/some-one/pve ").unwrap(), "https://github.com/some-one/pve");
        assert_eq!(typed("<https://github.com/some-one/pve>").unwrap(), "https://github.com/some-one/pve", "as some chats hand it on");
        assert_eq!(typed("https://example.com/a.json?token=abc").unwrap(), "https://example.com/a.json?token=abc");
        assert!(typed("example.com:27015").is_none() && typed("[A:1:1:1]").is_none() && typed("").is_none() && typed("ünïcödé/").is_none());
        assert_eq!(for_log("https://example.com/a.json?token=abc#x"), "https://example.com/a.json");
        assert_eq!(for_log("[A:1:1:1]"), "[A:1:1:1]");
        assert!(is_card("https://example.com/a") && is_card(" HTTP://example.com") && !is_card("https.example.com") && !is_card("[A:1:1:1]"));
    }
}
