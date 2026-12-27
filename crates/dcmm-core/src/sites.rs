//! Mods from other sites than GameBanana.
//!
//! A site describes itself in a JSON document that names its list of mods and
//! the web addresses it uses. The format ("dmm-source", version 1.0) was made
//! and documented by Deadlock Mod Manager for any site to publish and any
//! program to read. This module reads the documents and says what may be
//! fetched from where; it does not talk to the network itself.
//!
//! Nobody checks what such a site offers. So it is only asked after somebody
//! added it, only at the addresses that person saw when adding it, and its
//! files go the way of every other mod: into the library, never to a place the
//! site chooses.

use crate::error::{Error, Result as Done};
use crate::heroes::{hero_key, HeroTable};
use crate::model::{InstalledMod, ModFile, ModKind, Remote, UpdateInfo, VpkUnit};
use crate::updates::normalized_name;
use crate::{keeping, util};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use url::{Host, Url};

/// Longest document that describes a site, and one page of its list.
pub const MOST_DESCRIPTION_BYTES: u64 = 256 * 1024;
pub const MOST_PAGE_BYTES: u64 = 10 * 1024 * 1024;
/// What one refresh reads at most. The format has its sites made for a
/// thousand documents; a site with more mods puts all of each into its list.
pub const MOST_PAGES: usize = 200;
pub const MOST_MODS: usize = 10_000;
pub const MOST_DOCUMENTS: usize = 1_000;

/// What an address is asked for; a site names the hosts of each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Use {
    /// Lists and descriptions.
    Data,
    /// The mods' files.
    Files,
    /// Pictures.
    Pictures,
}

/// The hosts a site uses, as `https://mods.example.org`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Hosts {
    pub data: Vec<String>,
    pub files: Vec<String>,
    pub pictures: Vec<String>,
}

impl Hosts {
    /// The address as it may be asked, or why not.
    pub fn check(&self, what: Use, url: &Url) -> Result<(), String> {
        let (list, name) = match what {
            Use::Data => (&self.data, "lists"),
            Use::Files => (&self.files, "files"),
            Use::Pictures => (&self.pictures, "pictures"),
        };
        let host = host_of(url)?;
        if list.contains(&host) {
            Ok(())
        } else {
            Err(format!("{host} is not one of the addresses the site named for its {name}"))
        }
    }

    /// All of them, each once.
    pub fn all(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for host in self.data.iter().chain(&self.files).chain(&self.pictures) {
            if !out.contains(host) {
                out.push(host.clone());
            }
        }
        out
    }
}

/// Where a site's list begins, and how it goes on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ListPlace {
    /// Files on a web server; a page names the next one.
    Files { url: String },
    /// A program answers; the next page is asked for with a mark.
    #[serde(rename_all = "camelCase")]
    Program {
        url: String,
        detail_url: Option<String>,
        /// Where the earlier versions of a mod are.
        #[serde(default)]
        history_url: Option<String>,
    },
}

impl ListPlace {
    pub fn first(&self) -> &str {
        match self {
            ListPlace::Files { url } | ListPlace::Program { url, .. } => url,
        }
    }
}

/// A site somebody added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Site {
    /// The host of `url` and `id` together: the same name on another host is
    /// another site.
    pub key: String,
    /// The document that describes it.
    pub url: String,
    /// What the site calls itself in its documents; never changes.
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    pub list: ListPlace,
    pub hosts: Hosts,
    #[serde(default = "yes")]
    pub enabled: bool,
    /// It tells about earlier versions of its mods.
    #[serde(default)]
    pub history: bool,
    /// No question before each of its mods any more.
    #[serde(default)]
    pub trusted: bool,
    #[serde(default)]
    pub added_at: i64,
    /// When its list was last read in whole.
    #[serde(default)]
    pub read_at: Option<i64>,
    /// Why the last look at it failed.
    #[serde(default)]
    pub problem: Option<String>,
    /// How many mods its list has.
    #[serde(default)]
    pub mods: usize,
}

fn yes() -> bool {
    true
}

/// A file of a mod on a site.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteFile {
    pub id: String,
    pub name: String,
    pub place: FilePlace,
    #[serde(default)]
    pub size: Option<u64>,
    #[serde(default)]
    pub sha256: Option<String>,
    #[serde(default)]
    pub md5: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FilePlace {
    Url(String),
    /// The site is asked for the address when the file is wanted.
    Ask(String),
}

/// What a mod has to be put together from, if its author says so.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Choices {
    pub parts: Vec<Part>,
    /// Parts that always belong to it.
    pub always: Vec<String>,
    pub groups: Vec<Group>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub id: String,
    pub label: String,
    /// The file it is in, and the VPK in there.
    pub vpks: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub id: String,
    pub label: String,
    pub least: usize,
    pub most: usize,
    pub parts: Vec<String>,
    pub usual: Vec<String>,
}

impl Choices {
    /// The VPKs for these parts, by the file they are in: what always belongs
    /// to the mod and what was chosen. Refused if the author does not allow it.
    pub fn vpks(&self, chosen: &[String]) -> Result<Vec<(String, String)>, String> {
        let mut left: Vec<&String> = chosen.iter().filter(|id| !self.always.contains(id)).collect();
        for group in &self.groups {
            let of_it = left.len();
            left.retain(|id| !group.parts.contains(id));
            let count = of_it - left.len();
            if !(group.least..=group.most).contains(&count) {
                let wants = if group.least == group.most { group.least.to_string() } else { format!("{} to {}", group.least, group.most) };
                return Err(format!("\"{}\" needs {wants} of its parts, not {count}", group.label));
            }
        }
        if let Some(id) = left.first() {
            return Err(format!("the mod has no part \"{}\" any more", short(id)));
        }
        let wanted = |part: &&Part| self.always.contains(&part.id) || chosen.contains(&part.id);
        Ok(self.parts.iter().filter(wanted).flat_map(|p| p.vpks.clone()).collect())
    }

    /// The parts somebody chose for a mod they have: those whose VPKs are all
    /// in use.
    pub fn chosen(&self, m: &InstalledMod) -> Vec<String> {
        let used = |(file, path): &(String, String)| m.units.iter().any(|u| u.enabled && is_at(m, u, file, path));
        self.parts.iter().filter(|p| !self.always.contains(&p.id) && p.vpks.iter().all(used)).map(|p| p.id.clone()).collect()
    }
}

/// Whether a VPK of a mod is the one at `path` in the site's file `file`.
pub fn is_at(m: &InstalledMod, unit: &VpkUnit, file: &str, path: &str) -> bool {
    let from = unit.part.as_ref().and_then(|key| m.files.iter().find(|f| f.key == *key)).and_then(|f| f.remote.as_ref());
    from.is_some_and(|r| r.id == file) && unit.label.eq_ignore_ascii_case(path)
}

/// The version of a mod that can be had now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub id: String,
    /// Another one when the files changed; not when only the texts did.
    pub revision: String,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub published_at: Option<i64>,
    #[serde(default)]
    pub changelog: Option<String>,
    pub files: Vec<SiteFile>,
    #[serde(default)]
    pub choices: Option<Choices>,
}

/// A mod in a site's list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteMod {
    pub id: String,
    pub title: String,
    /// It can be had. Others are listed and cannot be installed.
    pub available: bool,
    #[serde(default)]
    pub description: Option<String>,
    /// The description has Markdown in it.
    #[serde(default)]
    pub markdown: bool,
    #[serde(default)]
    pub author: Option<String>,
    /// The hero by the name the game has for it.
    #[serde(default)]
    pub hero: Option<String>,
    /// What the site files it under ("Voice Lines").
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub kind: ModKind,
    /// `None`: the site does not say.
    #[serde(default)]
    pub nsfw: Option<bool>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub images: Vec<String>,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub updated_at: Option<i64>,
    #[serde(default)]
    pub release: Option<Release>,
    /// The document with its earlier versions.
    #[serde(default)]
    pub history: Option<String>,
}

/// The library shows this much of a description.
const ABOUT: usize = 240;

impl SiteMod {
    /// The beginning of its description as plain text.
    pub fn about(&self) -> Option<String> {
        let text = self.description.as_deref()?;
        let text = if self.markdown { without_marks(text) } else { text.to_string() };
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut short: String = text.chars().take(ABOUT).collect();
        if short.len() < text.len() {
            short.pop();
            short.push('…');
        }
        Some(short).filter(|t| !t.is_empty())
    }
}

/// Markdown without the signs that only format: links by their text, pictures
/// left out.
fn without_marks(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let line = line.trim_start().trim_start_matches(['#', '>']).trim_start();
        let line = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")).unwrap_or(line);
        let mut rest = line;
        while let Some(at) = rest.find('[') {
            let picture = rest[..at].ends_with('!');
            out.push_str(&rest[..at - usize::from(picture)]);
            // [text](address)
            let Some((label, after)) = rest[at + 1..].split_once("](") else {
                rest = &rest[at..];
                break;
            };
            if !picture {
                out.push_str(label);
            }
            rest = after.split_once(')').map_or("", |(_, after)| after);
        }
        out.push_str(rest);
        out.push('\n');
    }
    out.replace(['*', '`', '~'], "").replace("__", "")
}

/// A mod as its list has it; there may be more to ask for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub entry: SiteMod,
    /// The document that has all of it, to read instead.
    detail: Option<String>,
    /// The document of its release.
    release: Option<String>,
}

impl Listed {
    /// What to fetch next to know all of it.
    pub fn wants(&self) -> Option<&str> {
        self.detail.as_deref().or(self.release.as_deref())
    }

    /// Takes in what [`wants`](Self::wants) asked for. `url` is where the
    /// answer came from.
    pub fn take(self, site: &Site, heroes: &HeroTable, bytes: &[u8], url: &Url) -> Result<Listed, String> {
        let value = json(bytes)?;
        if self.detail.is_some() {
            let full = listed(site, heroes, &value, url)?.ok_or("its own page says the mod was removed")?;
            if full.entry.id != self.entry.id {
                return Err(format!("the page of \"{}\" is about \"{}\"", self.entry.id, full.entry.id));
            }
            return Ok(Listed { detail: None, ..full });
        }
        let mut now = self;
        now.entry.release = Some(release(site, &value, url)?);
        now.release = None;
        Ok(now)
    }

    /// The mod once nothing is missing. One that can be had needs a release.
    pub fn done(self) -> Result<SiteMod, String> {
        let mut entry = self.entry;
        if entry.available && entry.release.is_none() {
            return Err("it says it can be had and names no file".into());
        }
        if !entry.available {
            entry.release = None;
        }
        Ok(entry)
    }
}

// ---- addresses ---------------------------------------------------------------------

/// An address of a site: `https`, a host with a name, nobody's password in it.
/// For the tests and for somebody who makes a site, `http://localhost` is fine
/// in a program that is not a release.
pub fn address(text: &str, base: Option<&Url>) -> Result<Url, String> {
    let text = text.trim();
    let url = match base {
        Some(base) => base.join(text),
        None => Url::parse(text),
    }
    .map_err(|e| format!("\"{}\" is not a web address ({e})", short(text)))?;
    let here = cfg!(debug_assertions) && matches!(url.host_str(), Some("localhost" | "127.0.0.1"));
    if url.scheme() != "https" && !(here && url.scheme() == "http") {
        return Err(format!("\"{}\" does not start with https://", short(text)));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("an address with a user name or a password in it is not used".into());
    }
    match url.host() {
        Some(Host::Domain(name)) if here || name.trim_end_matches('.').contains('.') => Ok(url),
        Some(_) if here => Ok(url),
        _ => Err(format!("\"{}\" is not the address of a site on the internet", short(text))),
    }
}

/// `https://mods.example.org` of an address on that site.
fn host_of(url: &Url) -> Result<String, String> {
    let origin = url.origin();
    if origin.is_tuple() { Ok(origin.ascii_serialization()) } else { Err("not a web address".into()) }
}

fn short(text: &str) -> String {
    let mut out: String = text.chars().filter(|c| !c.is_control()).take(120).collect();
    if out.len() < text.len() {
        out.push('…');
    }
    out
}

// ---- documents ---------------------------------------------------------------------

fn json(bytes: &[u8]) -> Result<Value, String> {
    serde_json::from_slice(bytes).map_err(|e| format!("it is not JSON ({e})"))
}

/// A text that may be missing; `most` in bytes.
fn may<'a>(value: &'a Value, name: &str, most: usize) -> Result<Option<&'a str>, String> {
    match value.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) if text.len() <= most => Ok(Some(text.trim()).filter(|t| !t.is_empty())),
        Some(Value::String(_)) => Err(format!("\"{name}\" is longer than {most} bytes")),
        Some(_) => Err(format!("\"{name}\" is not a text")),
    }
}

fn need<'a>(value: &'a Value, name: &str, most: usize) -> Result<&'a str, String> {
    may(value, name, most)?.ok_or_else(|| format!("\"{name}\" is missing"))
}

/// A name for programs: kept as it is.
fn id(value: &Value, name: &str) -> Result<String, String> {
    let text = value.get(name).and_then(Value::as_str).ok_or_else(|| format!("\"{name}\" is missing"))?;
    if text.is_empty() || text.len() > 256 || text.chars().any(char::is_control) {
        return Err(format!("\"{name}\" has to be 1 to 256 characters"));
    }
    Ok(text.to_string())
}

/// A line to show: without breaks and other control characters.
fn line(text: &str) -> String {
    text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string()
}

fn time(text: Option<&str>) -> Option<i64> {
    text?.parse::<jiff::Timestamp>().ok().map(|t| t.as_second())
}

fn list<'a>(value: &'a Value, name: &str) -> &'a [Value] {
    value.get(name).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// Reads the document a site describes itself with; `url` is where it came from.
pub fn describe(bytes: &[u8], url: &Url) -> Result<Site, String> {
    let value = json(bytes)?;
    if value.get("format").and_then(Value::as_str) != Some("dmm-source") {
        return Err("this is not the description of a mod source (\"format\" has to be \"dmm-source\")".into());
    }
    match value.get("protocolVersion").and_then(Value::as_str) {
        Some("1.0") => {}
        other => return Err(format!("the site uses version {} of the format; DCMM reads 1.0", other.map_or("?".into(), short))),
    }
    if value.get("gameId").and_then(Value::as_str) != Some("deadlock") {
        return Err("the site is for another game".into());
    }
    let named = value.get("networkOrigins").ok_or("\"networkOrigins\" is missing")?;
    let hosts = |name: &str| -> Result<Vec<String>, String> {
        let all = list(named, name);
        if all.len() > 16 {
            return Err(format!("the site names more than 16 addresses under \"{name}\""));
        }
        let mut out = Vec::new();
        for entry in all {
            let text = entry.as_str().ok_or_else(|| format!("\"{name}\" has something in it that is not an address"))?;
            let url = address(text, None)?;
            if url.path() != "/" || url.query().is_some() || url.fragment().is_some() {
                return Err(format!("\"{}\" has to be only https:// and the host", short(text)));
            }
            let host = host_of(&url)?;
            if !out.contains(&host) {
                out.push(host);
            }
        }
        Ok(out)
    };
    let hosts = Hosts { data: hosts("api")?, files: hosts("downloads")?, pictures: hosts("media")? };
    if hosts.data.is_empty() || hosts.files.is_empty() {
        return Err("the site does not say which addresses its lists and files come from".into());
    }
    let place = value.get("catalog").ok_or("\"catalog\" is missing")?;
    let first = |name: &str| -> Result<String, String> {
        let first = address(need(place, name, 4096)?, Some(url))?;
        hosts.check(Use::Data, &first)?;
        Ok(first.to_string())
    };
    let list = match place.get("kind").and_then(Value::as_str) {
        Some("static") => ListPlace::Files { url: first("indexUrl")? },
        Some("api") => ListPlace::Program {
            url: first("listUrl")?,
            detail_url: may(place, "detailUrlTemplate", 4096)?.map(String::from),
            history_url: may(place, "releaseHistoryUrlTemplate", 4096)?.map(String::from),
        },
        _ => return Err("the site does not say what kind of list it has".into()),
    };
    let id = id(&value, "sourceId")?;
    let link = |name: &str| may(&value, name, 4096).ok().flatten().and_then(|t| address(t, Some(url)).ok());
    Ok(Site {
        key: key(&host_of(url)?, &id),
        url: url.to_string(),
        name: line(need(&value, "name", 256)?),
        description: may(&value, "description", 2048)?.map(line),
        homepage: link("homepageUrl").map(String::from),
        icon: link("iconUrl").filter(|u| hosts.check(Use::Pictures, u).is_ok()).map(String::from),
        id,
        list,
        hosts,
        enabled: true,
        history: value.get("capabilities").and_then(|c| c.get("releaseHistory")).and_then(Value::as_bool) == Some(true),
        trusted: false,
        added_at: 0,
        read_at: None,
        problem: None,
        mods: 0,
    })
}

fn key(host: &str, id: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(format!("{host}\n{id}")).iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// A number for names (a mod of a site, one of its files), the same every
/// time. Larger than any of GameBanana's, and small enough for the window,
/// whose numbers are exact up to 2^53.
pub fn number(names: &[&str]) -> u64 {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(names.join("\n"));
    digest.iter().take(6).fold(0, |n, b| (n << 8) | u64::from(*b)) | 1 << 48
}

/// Reads a site's list page after page.
pub struct Reader<'a> {
    site: &'a Site,
    heroes: &'a HeroTable,
    /// Which state of the list the pages are of; all have to be of the same.
    state: Option<String>,
    seen: HashSet<String>,
    ids: HashSet<String>,
    pages: usize,
    pub mods: Vec<Listed>,
    /// Entries that could not be read, and why the first could not.
    pub skipped: usize,
    pub why: Option<String>,
}

impl<'a> Reader<'a> {
    pub fn new(site: &'a Site, heroes: &'a HeroTable) -> Reader<'a> {
        Reader { site, heroes, state: None, seen: HashSet::new(), ids: HashSet::new(), pages: 0, mods: Vec::new(), skipped: 0, why: None }
    }

    /// Takes a page in. The address of the next, or `None` after the last.
    pub fn page(&mut self, bytes: &[u8], url: &Url) -> Result<Option<Url>, String> {
        let value = json(bytes)?;
        self.pages += 1;
        if self.pages > MOST_PAGES {
            return Err(format!("the list has more than {MOST_PAGES} pages"));
        }
        let items = value.get("items").and_then(Value::as_array).ok_or("a page of the list has no \"items\"")?;
        for item in items {
            match listed(self.site, self.heroes, item, url) {
                Ok(None) => {}
                Ok(Some(entry)) => {
                    if !self.ids.insert(entry.entry.id.clone()) {
                        return Err(format!("the list names \"{}\" twice", short(&entry.entry.id)));
                    }
                    self.mods.push(entry);
                }
                Err(e) => {
                    self.skipped += 1;
                    let who = item.get("id").and_then(Value::as_str).map_or("?".into(), short);
                    self.why.get_or_insert(format!("\"{who}\": {e}"));
                }
            }
        }
        if self.mods.len() > MOST_MODS {
            return Err(format!("the list has more than {MOST_MODS} mods"));
        }
        let next = match &self.site.list {
            ListPlace::Files { .. } => {
                let state = need(&value, "snapshotId", 1024)?;
                if self.state.get_or_insert_with(|| state.to_string()) != state {
                    return Err("the list changed while it was read".into());
                }
                match may(&value, "nextUrl", 4096)? {
                    Some(next) => address(next, Some(url))?,
                    None => return Ok(None),
                }
            }
            ListPlace::Program { url: first, .. } => match value.get("nextCursor") {
                Some(Value::Null) => return Ok(None),
                Some(Value::String(mark)) if !mark.is_empty() && mark.len() <= 8192 => {
                    let mut next = address(first, None)?;
                    next.query_pairs_mut().append_pair("cursor", mark).append_pair("limit", "100");
                    next
                }
                _ => return Err("a page of the list does not say whether another one follows".into()),
            },
        };
        self.site.hosts.check(Use::Data, &next)?;
        if !self.seen.insert(next.to_string()) {
            return Err("the list goes round in a circle".into());
        }
        Ok(Some(next))
    }
}

/// The mod an entry is about; `None`: it was taken out of the list.
fn listed(site: &Site, heroes: &HeroTable, value: &Value, url: &Url) -> Result<Option<Listed>, String> {
    let id = id(value, "id")?;
    let available = match value.get("availability").and_then(Value::as_str) {
        Some("available") => true,
        Some("unavailable") => false,
        Some("removed") => return Ok(None),
        _ => return Err("it does not say whether it can be had".into()),
    };
    let document = |name: &str| -> Result<Option<String>, String> {
        let Some(text) = may(value, name, 4096)? else { return Ok(None) };
        let at = address(text, Some(url))?;
        site.hosts.check(Use::Data, &at)?;
        Ok(Some(at.to_string()))
    };
    let detail = match (document("detailUrl")?, &site.list) {
        (None, ListPlace::Program { detail_url: Some(pattern), .. }) => {
            let at = address(&pattern.replace("{listingId}", &percent(&id)), Some(url))?;
            site.hosts.check(Use::Data, &at)?;
            Some(at.to_string())
        }
        (given, _) => given,
    };
    let history = match (site.history, document("releaseHistoryUrl")?, &site.list) {
        (false, ..) => None,
        (true, None, ListPlace::Program { history_url: Some(pattern), .. }) => {
            let at = address(&pattern.replace("{listingId}", &percent(&id)), Some(url))?;
            site.hosts.check(Use::Data, &at)?;
            Some(at.to_string())
        }
        (true, given, _) => given,
    };
    let (category, kind) = kind_of(may(value, "contentType", 256)?);
    let given = value.get("release").filter(|r| !r.is_null());
    let entry = SiteMod {
        title: line(need(value, "title", 1024)?),
        description: may(value, "description", 512 * 1024)?.map(String::from),
        markdown: value.get("descriptionFormat").and_then(Value::as_str) == Some("markdown"),
        author: may(value, "author", 1024)?.map(line),
        hero: may(value, "hero", 256)?.and_then(|h| hero_name(heroes, h)),
        category: category.map(String::from),
        kind,
        nsfw: value.get("isNsfw").and_then(Value::as_bool),
        tags: list(value, "tags").iter().take(100).filter_map(Value::as_str).map(|t| line(&short(t))).filter(|t| !t.is_empty()).collect(),
        images: list(value, "images")
            .iter()
            .take(32)
            .filter_map(Value::as_str)
            .filter_map(|t| address(t, Some(url)).ok())
            .filter(|u| site.hosts.check(Use::Pictures, u).is_ok())
            .map(String::from)
            .collect(),
        homepage: may(value, "homepageUrl", 4096)?.and_then(|t| address(t, Some(url)).ok()).map(String::from),
        updated_at: time(may(value, "updatedAt", 64)?),
        release: if available { given.map(|r| release(site, r, url)).transpose()? } else { None },
        history,
        available,
        id,
    };
    let release = if available && entry.release.is_none() { document("releaseUrl")? } else { None };
    Ok(Some(Listed { entry, detail, release }))
}

/// "lady-geist" is Lady Geist, "mo-and-krill" Mo & Krill.
fn hero_name(heroes: &HeroTable, id: &str) -> Option<String> {
    let wanted = hero_key(&id.replace("-and-", " ").replace('-', " "));
    heroes.names().into_iter().find(|name| hero_key(name) == wanted)
}

/// What the format calls the kinds of mods, and what they are here.
fn kind_of(id: Option<&str>) -> (Option<&'static str>, ModKind) {
    match id {
        Some("skins") => (Some("Skins"), ModKind::Skin),
        Some("models") => (Some("Models"), ModKind::Skin),
        Some("gameplay") => (Some("Gameplay"), ModKind::Gameplay),
        Some("hud") => (Some("HUD"), ModKind::Hud),
        Some("maps") => (Some("Maps"), ModKind::Map),
        Some("music") => (Some("Music"), ModKind::Sound),
        Some("ability-sounds") => (Some("Ability Sounds"), ModKind::Sound),
        Some("weapon-sounds") => (Some("Weapon Sounds"), ModKind::Sound),
        Some("voice-lines") => (Some("Voice Lines"), ModKind::Sound),
        Some("kill-sounds") => (Some("Kill Sounds"), ModKind::Sound),
        Some("killstreak-music") => (Some("Killstreak Music"), ModKind::Sound),
        Some("other") => (Some("Other"), ModKind::Other),
        _ => (None, ModKind::Other),
    }
}

/// For a place in an address.
fn percent(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

fn release(site: &Site, value: &Value, url: &Url) -> Result<Release, String> {
    if !list(value, "dependencies").is_empty() {
        return Err("it needs other mods, which a site cannot ask for yet".into());
    }
    let all = list(value, "artifacts");
    if all.is_empty() || all.len() > 100 {
        return Err("its release has to have 1 to 100 files".into());
    }
    let mut files: Vec<SiteFile> = Vec::with_capacity(all.len());
    for entry in all {
        let next = file(site, entry, url)?;
        if files.iter().any(|f| f.id == next.id || f.name.eq_ignore_ascii_case(&next.name)) {
            return Err(format!("it names the file \"{}\" twice", next.name));
        }
        files.push(next);
    }
    let plan = value.get("installation").ok_or("it does not say how it is installed")?;
    let choices = match plan.get("mode").and_then(Value::as_str) {
        Some("manual") => None,
        Some("components") => Some(choices(plan, &files)?),
        _ => return Err("it is installed in a way DCMM does not know".into()),
    };
    Ok(Release {
        id: id(value, "id")?,
        revision: id(value, "contentRevision")?,
        version: may(value, "version", 256)?.map(line),
        published_at: time(may(value, "publishedAt", 64)?),
        changelog: may(value, "changelog", 64 * 1024)?.map(String::from),
        files,
        choices,
    })
}

fn file(site: &Site, value: &Value, url: &Url) -> Result<SiteFile, String> {
    let name = need(value, "filename", 255)?.to_string();
    let format = value.get("format").and_then(Value::as_str).filter(|f| ["vpk", "zip", "rar", "7z"].contains(f)).ok_or_else(|| format!("\"{}\" is not a .vpk, .zip, .7z or .rar file", short(&name)))?;
    if crate::util::sanitize_file_name(&name) != name || !name.ends_with(&format!(".{format}")) {
        return Err(format!("\"{}\" is not a name for a .{format} file", short(&name)));
    }
    let download = value.get("download").ok_or("a file has no address")?;
    let place = match (may(download, "url", 8192)?, may(download, "resolverUrl", 8192)?) {
        (Some(at), None) => {
            let at = address(at, Some(url))?;
            site.hosts.check(Use::Files, &at)?;
            FilePlace::Url(at.to_string())
        }
        (None, Some(at)) => {
            let at = address(at, Some(url))?;
            site.hosts.check(Use::Data, &at)?;
            FilePlace::Ask(at.to_string())
        }
        _ => return Err(format!("\"{}\" has to have one address", short(&name))),
    };
    let sums = value.get("hashes").filter(|h| !h.is_null());
    let sum = |name: &str, digits: usize| -> Result<Option<String>, String> {
        let Some(sums) = sums else { return Ok(None) };
        match may(sums, name, 256)? {
            None => Ok(None),
            Some(sum) if sum.len() == digits && sum.bytes().all(|b| b.is_ascii_hexdigit()) => Ok(Some(sum.to_ascii_lowercase())),
            Some(_) => Err(format!("the {name} checksum of a file is not one")),
        }
    };
    let (sha256, md5) = (sum("sha256", 64)?, sum("md5", 32)?);
    if sums.is_some() && sha256.is_none() && md5.is_none() {
        return Err("the checksum of a file is of a kind DCMM does not know".into());
    }
    Ok(SiteFile { id: id(value, "id")?, name, place, size: value.get("size").and_then(Value::as_u64), sha256, md5 })
}

fn choices(plan: &Value, files: &[SiteFile]) -> Result<Choices, String> {
    let wrong = |what: &str| format!("its choices do not fit together: {what}");
    let ids = |value: &Value, name: &str| -> Result<Vec<String>, String> {
        let mut out: Vec<String> = Vec::new();
        for entry in list(value, name) {
            let text = entry.as_str().ok_or_else(|| wrong(name))?.to_string();
            if out.contains(&text) {
                return Err(wrong(&format!("\"{}\" is named twice", short(&text))));
            }
            out.push(text);
        }
        Ok(out)
    };
    let all = list(plan, "components");
    if all.is_empty() || all.len() > 500 {
        return Err(wrong("there have to be 1 to 500 parts"));
    }
    let mut parts: Vec<Part> = Vec::new();
    for entry in all {
        let id = id(entry, "id")?;
        let named = list(entry, "files");
        if named.is_empty() || named.len() > 500 || parts.iter().any(|p| p.id == id) {
            return Err(wrong(&format!("the part \"{}\"", short(&id))));
        }
        let mut vpks = Vec::new();
        for f in named {
            let (file, path) = (need(f, "artifactId", 256)?, need(f, "path", 4096)?);
            let inside = path.to_ascii_lowercase().ends_with(".vpk") && !path.contains(['\\', ':']) && !path.chars().any(char::is_control) && path.split('/').all(|p| !matches!(p, "" | "." | ".."));
            if !inside || !files.iter().any(|x| x.id == file) {
                return Err(wrong(&format!("\"{}\" is not in one of its files", short(path))));
            }
            vpks.push((file.to_string(), path.to_string()));
        }
        parts.push(Part { label: line(need(entry, "label", 1024)?), id, vpks });
    }
    let always = ids(plan, "requiredComponents")?;
    let mut groups: Vec<Group> = Vec::new();
    for entry in list(plan, "choiceGroups").iter().take(101) {
        let count = |name: &str| entry.get(name).and_then(Value::as_u64).map(|n| n as usize).ok_or_else(|| wrong(name));
        let group = Group {
            id: id(entry, "id")?,
            label: line(need(entry, "label", 1024)?),
            least: count("minSelections")?,
            most: count("maxSelections")?,
            parts: ids(entry, "componentIds")?,
            usual: ids(entry, "defaultComponentIds")?,
        };
        let fits = group.least <= group.most && group.most <= group.parts.len() && group.usual.iter().all(|p| group.parts.contains(p));
        // Nothing preselected is fine: then somebody has to choose.
        let usual = group.usual.is_empty() || (group.least..=group.most).contains(&group.usual.len());
        if !fits || !usual || groups.iter().any(|g| g.id == group.id) {
            return Err(wrong(&format!("the choice \"{}\"", short(&group.label))));
        }
        groups.push(group);
    }
    if groups.len() > 100 {
        return Err(wrong("there are more than 100 choices"));
    }
    // Every part is in one place, and every name is a part's.
    let mut placed: HashSet<&str> = HashSet::new();
    for id in always.iter().chain(groups.iter().flat_map(|g| &g.parts)) {
        if !placed.insert(id) || !parts.iter().any(|p| p.id == *id) {
            return Err(wrong(&format!("the part \"{}\"", short(id))));
        }
    }
    if placed.len() != parts.len() {
        return Err(wrong("a part belongs nowhere"));
    }
    Ok(Choices { parts, always, groups })
}

/// An earlier version of a mod, to read about. A site need not have its files
/// any more, so there is nothing to install here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Past {
    pub id: String,
    pub revision: Option<String>,
    pub version: Option<String>,
    pub published_at: Option<i64>,
    pub changelog: Option<String>,
    /// Bytes of its files, if the site says so of all of them.
    pub size: Option<u64>,
}

/// A page of earlier versions, newest first, and the mark of the next one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Versions {
    pub items: Vec<Past>,
    pub next: Option<String>,
}

/// So many versions of one page are read.
const MOST_VERSIONS: usize = 200;

pub fn versions(bytes: &[u8]) -> Result<Versions, String> {
    let value = json(bytes)?;
    let past = |entry: &Value| -> Result<Past, String> {
        let sizes: Vec<Option<u64>> = list(entry, "artifacts").iter().map(|f| f.get("size").and_then(Value::as_u64)).collect();
        Ok(Past {
            id: id(entry, "id")?,
            revision: may(entry, "contentRevision", 256)?.map(String::from),
            version: may(entry, "version", 256)?.map(line),
            published_at: time(may(entry, "publishedAt", 64)?),
            changelog: may(entry, "changelog", 64 * 1024)?.map(String::from),
            size: if sizes.is_empty() { None } else { sizes.into_iter().sum::<Option<u64>>() },
        })
    };
    if !value.get("items").is_some_and(Value::is_array) {
        return Err("this is not a list of versions (\"items\" is missing)".into());
    }
    // One that cannot be read is no reason to hide the others.
    let mut items: Vec<Past> = Vec::new();
    for entry in list(&value, "items").iter().take(MOST_VERSIONS) {
        match past(entry) {
            Ok(one) if !items.iter().any(|p| p.id == one.id) => items.push(one),
            Ok(_) => {}
            Err(why) => log::info!("sites: a version is left out: {why}"),
        }
    }
    let next = value.get("nextCursor").and_then(Value::as_str).filter(|mark| !mark.is_empty() && mark.len() <= 8192).map(String::from);
    Ok(Versions { items, next })
}

/// The address a site answers with when it is asked for a file.
pub fn answered(site: &Site, bytes: &[u8], url: &Url) -> Result<Url, String> {
    let at = address(need(&json(bytes)?, "url", 8192)?, Some(url))?;
    site.hosts.check(Use::Files, &at)?;
    Ok(at)
}

// ---- buttons on websites -----------------------------------------------------------

/// What a button on a website asks DCMM to show: a source to add, or a mod of
/// one. It only names things; what is fetched, and from where, stands in the
/// site's own documents, and somebody still has to agree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Button {
    /// The document that describes the site.
    pub url: String,
    pub wanted: Option<Wanted>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Wanted {
    /// The site by [`Site::key`].
    pub site: String,
    pub listing: String,
    /// One file of it.
    pub file: Option<String>,
}

/// Reads `dcmm://sources/add?url=…` and
/// `dcmm://sources/install?url=…&source=…&listing=…[&artifact=…]`: the same
/// addresses Deadlock Mod Manager has, with DCMM's scheme, so that a website
/// can offer both. `None`: it is another kind of link.
pub fn button(link: &str) -> Option<Result<Button, String>> {
    let link = link.trim();
    let rest = link.get(..5).filter(|s| s.eq_ignore_ascii_case("dcmm:")).map(|_| link[5..].trim_start_matches('/'))?;
    let (action, query) = rest.strip_prefix("sources/")?.split_once('?').unwrap_or((rest, ""));
    // A plus is a plus here, not a space.
    let query = query.split('#').next().unwrap_or_default().replace('+', "%2B");
    let values: Vec<(String, String)> = url::form_urlencoded::parse(query.as_bytes()).into_owned().collect();
    let value = |name: &str| values.iter().find(|(key, _)| key == name).map(|(_, v)| v.as_str()).filter(|v| !v.trim().is_empty() && v.len() <= 8192);
    let read = || {
        let missing = |what: &str| format!("The link says no {what}.");
        let url = address(value("url").ok_or_else(|| missing("address of a mod source"))?, None).map_err(|e| format!("The link names no mod source: {e}"))?;
        let wanted = match action.trim_end_matches('/') {
            "add" => None,
            "install" => Some(Wanted {
                site: key(&host_of(&url)?, value("source").ok_or_else(|| missing("name of the mod source"))?),
                listing: value("listing").ok_or_else(|| missing("mod"))?.to_string(),
                file: value("artifact").map(String::from),
            }),
            _ => return Err("DCMM does not know what this link is for.".to_string()),
        };
        Ok(Button { url: url.into(), wanted })
    };
    Some(read())
}

// ---- the sites somebody added ------------------------------------------------------

/// More than anybody has; a list this long takes a moment to go through.
const MOST_SITES: usize = 40;

/// The sites, and what each of them lists, in files of their own.
pub struct Book {
    dir: PathBuf,
    sites: Vec<Site>,
    /// The sites as they are in their file.
    saved: Vec<Site>,
    /// The list that was asked for last: a page of the store asks often.
    open: Option<(String, Arc<Vec<SiteMod>>)>,
}

impl Book {
    pub fn open(dir: PathBuf) -> Book {
        let mut damages = Vec::new();
        let file = dir.join("sites.json");
        let sites = keeping::read_list(&file, "mod sources", &mut damages).unwrap_or_else(|e| {
            log::error!("sites: {} could not be read: {e}", file.display());
            None
        });
        for damage in damages {
            log::warn!("sites: the list of mod sources was damaged; the file is kept as {}", damage.kept);
        }
        let sites = sites.unwrap_or_default();
        Book { dir, saved: sites.clone(), sites, open: None }
    }

    pub fn all(&self) -> &[Site] {
        &self.sites
    }

    pub fn get(&self, key: &str) -> Done<&Site> {
        self.sites.iter().find(|s| s.key == key).ok_or_else(|| Error::invalid("This mod source is not there any more."))
    }

    /// A change that cannot be saved is taken back.
    fn save(&mut self) -> Done<()> {
        util::write_json(&self.dir.join("sites.json"), &self.sites).inspect_err(|_| self.sites.clone_from(&self.saved))?;
        self.saved.clone_from(&self.sites);
        Ok(())
    }

    /// Where its list is. The key is made of digits and letters here.
    fn list_file(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{}.json", util::sanitize_file_name(key)))
    }

    /// Adds a site somebody has looked at. One that is there already takes
    /// over what is new and keeps what was set for it.
    pub fn add(&mut self, mut site: Site, now: i64) -> Done<()> {
        let full = self.sites.len() >= MOST_SITES;
        match self.sites.iter_mut().find(|s| s.key == site.key) {
            Some(old) => {
                (site.added_at, site.read_at, site.mods) = (old.added_at, old.read_at, old.mods);
                // Other addresses are another question of trust.
                site.trusted = old.trusted && old.hosts == site.hosts;
                *old = site;
            }
            None if full => return Err(Error::invalid(format!("There are {MOST_SITES} mod sources already; remove one first."))),
            None => {
                site.added_at = now;
                self.sites.push(site);
            }
        }
        self.save()
    }

    /// Changes what is kept about a site.
    pub fn change(&mut self, key: &str, change: impl FnOnce(&mut Site)) -> Done<Site> {
        let site = self.sites.iter_mut().find(|s| s.key == key).ok_or_else(|| Error::invalid("This mod source is not there any more."))?;
        change(site);
        let site = site.clone();
        self.save()?;
        Ok(site)
    }

    /// Forgets a site and its list. Its mods stay in the library.
    pub fn remove(&mut self, key: &str) -> Done<()> {
        self.sites.retain(|s| s.key != key);
        self.save()?;
        util::discard_file(self.list_file(key));
        self.open = None;
        Ok(())
    }

    /// Keeps a list that was read in whole.
    pub fn keep(&mut self, key: &str, mods: &[SiteMod], now: i64) -> Done<Site> {
        self.get(key)?;
        util::write_json(&self.list_file(key), &mods)?;
        self.open = None;
        self.change(key, |site| {
            site.read_at = Some(now);
            site.problem = None;
            site.mods = mods.len();
        })
    }

    /// The list as it was read last.
    pub fn mods(&mut self, key: &str) -> Arc<Vec<SiteMod>> {
        if let Some((_, mods)) = self.open.as_ref().filter(|(of, _)| of == key) {
            return mods.clone();
        }
        let read = util::read_json(&self.list_file(key)).unwrap_or_else(|e| {
            log::warn!("sites: a list could not be read: {e}");
            None
        });
        let mods: Arc<Vec<SiteMod>> = Arc::new(read.unwrap_or_default());
        self.open = Some((key.to_string(), mods.clone()));
        mods
    }
}

// ---- looking through a list --------------------------------------------------------

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Nsfw {
    /// Everything.
    #[default]
    Shown,
    /// Only what the site calls harmless: what it says nothing about is out.
    Hidden,
    Only,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Order {
    #[default]
    Newest,
    Name,
}

/// What somebody looks for in a list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Search {
    /// In names, authors and tags; every word has to be there.
    pub text: String,
    pub hero: Option<String>,
    pub category: Option<String>,
    pub nsfw: Nsfw,
    pub order: Order,
}

/// The mods that fit, in order.
pub fn find<'a>(mods: &'a [SiteMod], search: &Search) -> Vec<&'a SiteMod> {
    let words: Vec<String> = search.text.split_whitespace().map(str::to_lowercase).collect();
    let mut found: Vec<&SiteMod> = mods
        .iter()
        .filter(|m| search.hero.as_ref().is_none_or(|h| m.hero.as_ref() == Some(h)))
        .filter(|m| search.category.as_ref().is_none_or(|c| m.category.as_ref() == Some(c)))
        .filter(|m| match search.nsfw {
            Nsfw::Shown => true,
            Nsfw::Hidden => m.nsfw == Some(false),
            Nsfw::Only => m.nsfw == Some(true),
        })
        .filter(|m| {
            words.is_empty() || {
                let text = [&m.title, m.author.as_ref().unwrap_or(&String::new()), &m.tags.join(" ")].map(|t| t.to_lowercase()).join(" ");
                words.iter().all(|w| text.contains(w))
            }
        })
        .collect();
    match search.order {
        // The site's own order where it gives no dates.
        Order::Newest => found.sort_by_key(|m| std::cmp::Reverse(m.updated_at.or(m.release.as_ref().and_then(|r| r.published_at)).unwrap_or(i64::MIN))),
        Order::Name => found.sort_by_cached_key(|m| m.title.to_lowercase()),
    }
    found
}

// ---- updates for mods of the library ----------------------------------------------

/// The number of a file in one version of it.
pub fn file_number(key: &str, listing: &str, file: &str, revision: &str) -> u64 {
    number(&[key, listing, file, revision])
}

/// What the site has now for each file a mod of the library holds, by the
/// file's key; `None`: the one it holds, or nothing.
///
/// A site says itself when the files changed: it gives them another revision.
/// Most keep a file's name for programs through all versions. Where they do
/// not, the file goes by its name for people, and an only one by being that.
pub fn updates(key: &str, entry: Option<&SiteMod>, held: &InstalledMod, now: i64) -> Vec<(String, Option<UpdateInfo>)> {
    let release = entry.filter(|e| e.available).and_then(|e| e.release.as_ref());
    let has = |id: &str| held.files.iter().any(|f| f.remote.as_ref().is_some_and(|r| r.id == id));
    let mut taken: HashSet<&str> = HashSet::new();
    let mut find = |file: &ModFile| -> Option<UpdateInfo> {
        let (release, remote) = (release?, file.remote.as_ref()?);
        if remote.revision == release.revision {
            return None;
        }
        let same = release.files.iter().find(|f| f.id == remote.id);
        let renamed = || {
            let free = |f: &&SiteFile| !has(&f.id) && !taken.contains(f.id.as_str());
            let wanted = normalized_name(&file.file_name);
            let only = held.files.len() == 1 && release.files.len() == 1;
            release.files.iter().filter(free).find(|f| only || normalized_name(&f.name) == wanted)
        };
        let next = same.or_else(renamed)?;
        taken.insert(&next.id);
        Some(UpdateInfo {
            file_id: file_number(key, &entry?.id, &next.id, &release.revision),
            file_name: next.name.clone(),
            file_added: release.published_at.or(entry?.updated_at).unwrap_or(0),
            file_size: next.size.unwrap_or(0),
            download_url: String::new(),
            version: release.version.clone(),
            checked_at: now,
            md5: next.md5.clone(),
            remote: Some(Remote { id: next.id.clone(), revision: release.revision.clone() }),
        })
    };
    held.files.iter().map(|file| (file.key.clone(), find(file))).collect()
}

#[cfg(test)]
#[path = "sites_tests.rs"]
mod tests;
