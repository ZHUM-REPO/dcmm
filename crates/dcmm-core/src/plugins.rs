//! Plugins: small programs by other people that add a page to DCMM.
//!
//! A plugin is a `.zip` with a `manifest.json`, a script and what that needs.
//! The script runs in a worker, closed off from everything: no page, no files,
//! no network, none of DCMM's commands. It talks to DCMM through messages, and
//! what it may ask for stands in its manifest, which somebody saw and agreed
//! to when adding it.
//!
//! This module reads the packages and keeps them. It runs nothing. The
//! messages are answered in the window (`src/lib/plugins`), and the hosts a
//! plugin may ask are checked once more in the shell.

use crate::error::{Error, Result};
use crate::{keeping, util};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use url::Url;

/// The version of what a plugin can ask DCMM for.
pub const API: u64 = 1;

const MOST_FILES: usize = 2_000;
const MOST_FILE: u64 = 20 * 1024 * 1024;
const MOST_BYTES: u64 = 50 * 1024 * 1024;
const MOST_PLUGINS: usize = 50;
const MOST_HOSTS: usize = 16;
const MOST_KINDS: usize = 20;
/// What a plugin may keep for itself.
pub const MOST_KEPT: usize = 1024 * 1024;

/// Something a plugin may do besides showing its page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum May {
    /// See the mods, the profiles, and what is on.
    #[serde(rename = "library.read")]
    ReadLibrary,
    /// Switch mods on and off, and change the profile.
    #[serde(rename = "library.change")]
    ChangeLibrary,
    /// Hand over mods it made. DCMM asks each time.
    #[serde(rename = "mods.add")]
    AddMods,
    /// See what is downloaded, and how far it is.
    #[serde(rename = "downloads")]
    Downloads,
    /// Know whether Deadlock runs.
    #[serde(rename = "game")]
    Game,
    /// Go on while its page is closed.
    #[serde(rename = "background")]
    Background,
}

/// What a plugin says about itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub homepage: Option<String>,
    /// A picture in the package.
    #[serde(default)]
    pub icon: Option<String>,
    /// The script in the package that runs.
    pub script: String,
    /// A stylesheet in the package for what it shows.
    #[serde(default)]
    pub style: Option<String>,
    #[serde(default)]
    pub may: Vec<May>,
    /// The hosts it may ask, as `https://api.example.org`.
    #[serde(default)]
    pub hosts: Vec<String>,
    /// The kinds of the game's own files it may read, as `vdata_c`.
    #[serde(default)]
    pub game_files: Vec<String>,
}

impl Manifest {
    /// Whether the plugin may ask this address, or why not.
    pub fn may_ask(&self, url: &Url) -> std::result::Result<(), String> {
        let host = url.origin().ascii_serialization();
        if self.hosts.contains(&host) { Ok(()) } else { Err(format!("{host} is not one of the hosts the plugin named")) }
    }

    /// Whether the plugin may read the game's own files of a kind.
    pub fn may_read(&self, kind: &str) -> std::result::Result<(), String> {
        if self.game_files.iter().any(|k| k == kind) { Ok(()) } else { Err(format!(".{kind} is not one of the kinds of game files the plugin named")) }
    }
}

/// A plugin somebody added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plugin {
    #[serde(flatten)]
    pub manifest: Manifest,
    pub enabled: bool,
    pub added_at: i64,
    /// Bytes of its files.
    pub size: u64,
}

/// A package that was read and not added yet.
#[derive(Debug)]
pub struct Package {
    pub manifest: Manifest,
    pub size: u64,
    /// By their paths in it.
    files: BTreeMap<String, Vec<u8>>,
}

fn wrong(why: impl Into<String>) -> Error {
    Error::invalid(why)
}

/// The kinds of files a plugin can have, and how the window is told about
/// them. Pages are not among them: the only page is DCMM's.
fn mime(path: &str) -> Option<&'static str> {
    let (_, ending) = path.rsplit_once('.')?;
    Some(match ending.to_ascii_lowercase().as_str() {
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "txt" | "md" | "csv" => "text/plain; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "wasm" => "application/wasm",
        "bin" | "vpk" => "application/octet-stream",
        _ => return None,
    })
}

/// A path inside a package as it may be written to the disk.
fn inside(path: &str) -> bool {
    let part = |p: &str| !p.is_empty() && p != "." && p != ".." && util::sanitize_file_name(p) == p;
    path.len() <= 240 && path.split('/').count() <= 12 && path.split('/').all(part)
}

/// A line to show, or why it cannot be one.
fn line(value: &Value, name: &str, most: usize) -> Result<Option<String>> {
    match value.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => {
            let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if text.chars().count() > most || text.chars().any(char::is_control) {
                return Err(wrong(format!("\"{name}\" in its manifest.json is longer than {most} characters")));
            }
            Ok(Some(text).filter(|t| !t.is_empty()))
        }
        Some(_) => Err(wrong(format!("\"{name}\" in its manifest.json is not a text"))),
    }
}

/// `https://api.example.org`: a host with a name, and nothing behind it.
fn host(text: &str) -> Option<String> {
    let url = crate::sites::address(text, None).ok()?;
    (url.path() == "/" && url.query().is_none() && url.fragment().is_none()).then(|| url.origin().ascii_serialization())
}

/// Reads a manifest; `has` says whether the package has a file.
fn manifest(bytes: &[u8], has: impl Fn(&str) -> bool) -> Result<Manifest> {
    let value: Value = serde_json::from_slice(bytes).map_err(|e| wrong(format!("its manifest.json is not JSON: {e}")))?;
    if value.get("format").and_then(Value::as_str) != Some("dcmm-plugin") {
        return Err(wrong("this is not a plugin for DCMM (\"format\" in its manifest.json has to be \"dcmm-plugin\")"));
    }
    match value.get("api").and_then(Value::as_u64) {
        Some(api) if (1..=API).contains(&api) => {}
        Some(api) => return Err(wrong(format!("it is made for a newer DCMM (it wants version {api} of what plugins can use, this DCMM has {API})"))),
        None => return Err(wrong("its manifest.json does not say for which version of DCMM's plugins it is (\"api\")")),
    }
    let need = |name: &str, most: usize| line(&value, name, most)?.ok_or_else(|| wrong(format!("\"{name}\" is missing in its manifest.json")));
    let id = need("id", 64)?;
    let letters = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if id.len() < 3 || !id.chars().all(letters) || id.starts_with('-') || id.ends_with('-') || util::sanitize_file_name(&id) != id {
        return Err(wrong("\"id\" in its manifest.json has to be 3 to 64 small letters, digits and dashes"));
    }
    let list = |name: &str| -> Result<Vec<String>> {
        let entries = match value.get(name) {
            None | Some(Value::Null) => return Ok(Vec::new()),
            Some(Value::Array(entries)) => entries,
            Some(_) => return Err(wrong(format!("\"{name}\" in its manifest.json is not a list"))),
        };
        entries.iter().map(|e| e.as_str().map(String::from).ok_or_else(|| wrong(format!("\"{name}\" in its manifest.json has something else than texts in it")))).collect()
    };
    let mut may: Vec<May> = Vec::new();
    for name in list("may")? {
        let one = serde_json::from_value(Value::String(name.clone())).map_err(|_| wrong(format!("it asks for \"{name}\", which this DCMM does not know")))?;
        if !may.contains(&one) {
            may.push(one);
        }
    }
    may.sort();
    let mut hosts: Vec<String> = Vec::new();
    for text in list("hosts")? {
        let host = host(&text).ok_or_else(|| wrong(format!("\"{}\" in its manifest.json has to be https:// and a host, without a path", text.chars().take(80).collect::<String>())))?;
        if !hosts.contains(&host) {
            hosts.push(host);
        }
    }
    if hosts.len() > MOST_HOSTS {
        return Err(wrong(format!("it wants to ask more than {MOST_HOSTS} hosts")));
    }
    let mut game_files: Vec<String> = Vec::new();
    for text in list("gameFiles")? {
        let kind = text.trim_start_matches('.').to_ascii_lowercase();
        if kind.is_empty() || kind.len() > 16 || !kind.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return Err(wrong(format!("\"{}\" in its manifest.json is no kind of file (\"gameFiles\")", text.chars().take(80).collect::<String>())));
        }
        if !game_files.contains(&kind) {
            game_files.push(kind);
        }
    }
    game_files.sort();
    if game_files.len() > MOST_KINDS {
        return Err(wrong(format!("it wants to read more than {MOST_KINDS} kinds of the game's files")));
    }
    // A file it names has to be there, and of the right kind.
    let file = |name: &str, kind: &str| -> Result<Option<String>> {
        let path = line(&value, name, 240)?;
        match path.as_ref().filter(|p| !has(p) || !mime(p).is_some_and(|m| m.starts_with(kind))) {
            Some(path) => Err(wrong(format!("its {name} \"{path}\" is not in it"))),
            None => Ok(path),
        }
    };
    let script = match file("script", "text/javascript")? {
        Some(script) => script,
        None if has("plugin.js") => "plugin.js".into(),
        None => return Err(wrong("there is no script in it (\"script\" in its manifest.json, or a plugin.js)")),
    };
    Ok(Manifest {
        name: need("name", 60)?,
        version: need("version", 30)?,
        author: line(&value, "author", 80)?,
        description: line(&value, "description", 400)?,
        homepage: line(&value, "homepage", 400)?.filter(|h| crate::sites::address(h, None).is_ok()),
        id,
        icon: file("icon", "image/")?,
        script,
        style: file("style", "text/css")?,
        may,
        hosts,
        game_files,
    })
}

/// Reads a package. Nothing is kept: somebody has to look at it first.
pub fn read(source: impl Read + Seek) -> Result<Package> {
    let mut zip = zip::ZipArchive::new(source).map_err(|e| wrong(format!("this is not a .zip file: {e}")))?;
    if zip.len() > MOST_FILES {
        return Err(wrong(format!("it has more than {MOST_FILES} files")));
    }
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut size = 0;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| wrong(format!("it is damaged: {e}")))?;
        if entry.is_dir() {
            continue;
        }
        let path = entry.name().map_err(|e| wrong(format!("a file in it has a name that cannot be read: {e}")))?.replace('\\', "/");
        // What macOS and git leave in archives.
        if path.starts_with("__MACOSX/") || path.rsplit('/').next().is_some_and(|name| name.starts_with('.')) {
            continue;
        }
        if !inside(&path) {
            return Err(wrong(format!("a file in it has a name that cannot be used: \"{}\"", path.chars().take(80).collect::<String>())));
        }
        if mime(&path).is_none() {
            return Err(wrong(format!("\"{path}\" is no kind of file a plugin needs")));
        }
        let mut bytes = Vec::new();
        // What the archive says about sizes is not trusted.
        entry.by_ref().take(MOST_FILE + 1).read_to_end(&mut bytes).map_err(|e| wrong(format!("it is damaged: {e}")))?;
        size += bytes.len() as u64;
        if bytes.len() as u64 > MOST_FILE || size > MOST_BYTES {
            return Err(wrong(format!("it is larger than plugins may be ({} in one file, {} together)", util::human_size(MOST_FILE), util::human_size(MOST_BYTES))));
        }
        if files.insert(path.clone(), bytes).is_some() {
            return Err(wrong(format!("\"{path}\" is in it twice")));
        }
    }
    // An archive of a folder: everything is one level deeper.
    if !files.contains_key("manifest.json") {
        let mut tops: Vec<&str> = files.keys().map(|p| p.split_once('/').map_or("", |(top, _)| top)).collect();
        tops.dedup();
        match tops[..] {
            [top] if !top.is_empty() && files.contains_key(&format!("{top}/manifest.json")) => {
                let cut = top.len() + 1;
                files = files.into_iter().map(|(path, bytes)| (path[cut..].to_string(), bytes)).collect();
            }
            _ => return Err(wrong("there is no manifest.json in it, so this is not a plugin")),
        }
    }
    // Windows does not tell "A.js" from "a.js".
    let mut names: Vec<String> = files.keys().map(|p| p.to_lowercase()).collect();
    names.sort();
    if names.windows(2).any(|w| w[0] == w[1]) {
        return Err(wrong("two of its files have the same name in small and capital letters"));
    }
    let manifest = manifest(&files["manifest.json"], |path| files.contains_key(path))?;
    Ok(Package { manifest, size, files })
}

pub fn read_file(path: &Path) -> Result<Package> {
    read(std::fs::File::open(path).map_err(|e| Error::io("open", path, e))?)
}

/// The plugins somebody added.
pub struct Shelf {
    dir: PathBuf,
    plugins: Vec<Plugin>,
    /// The plugins as they are in their file.
    saved: Vec<Plugin>,
}

impl Shelf {
    pub fn open(dir: PathBuf) -> Shelf {
        let mut damages = Vec::new();
        let list = keeping::read_list(&dir.join("plugins.json"), "plugins", &mut damages).unwrap_or_else(|e| {
            log::error!("plugins: the list could not be read: {e}");
            None
        });
        for damage in damages {
            log::warn!("plugins: the list was damaged; the file is kept as {}", damage.kept);
        }
        let plugins = list.unwrap_or_default();
        Shelf { dir, saved: plugins.clone(), plugins }
    }

    pub fn all(&self) -> &[Plugin] {
        &self.plugins
    }

    pub fn get(&self, id: &str) -> Result<&Plugin> {
        self.plugins.iter().find(|p| p.manifest.id == id).ok_or_else(|| wrong("This plugin is not there any more."))
    }

    /// A change that cannot be saved is taken back.
    fn save(&mut self) -> Result<()> {
        util::write_json(&self.dir.join("plugins.json"), &self.plugins).inspect_err(|_| self.plugins.clone_from(&self.saved))?;
        self.saved.clone_from(&self.plugins);
        Ok(())
    }

    fn folder(&self, id: &str) -> PathBuf {
        self.dir.join("files").join(id)
    }

    fn kept(&self, id: &str) -> PathBuf {
        self.dir.join("kept").join(format!("{id}.json"))
    }

    /// Adds a package, or puts it in the place of the version that is there.
    /// What the plugin keeps for itself stays.
    pub fn add(&mut self, package: Package, now: i64) -> Result<()> {
        let id = package.manifest.id.clone();
        let old = self.plugins.iter().position(|p| p.manifest.id == id);
        if old.is_none() && self.plugins.len() >= MOST_PLUGINS {
            return Err(wrong(format!("There are {MOST_PLUGINS} plugins already; remove one first.")));
        }
        let (folder, coming, going) = (self.folder(&id), self.dir.join("files").join(format!("{id}.new")), self.dir.join("files").join(format!("{id}.old")));
        util::remove_dir_if_exists(&coming)?;
        util::remove_dir_if_exists(&going)?;
        for (path, bytes) in &package.files {
            util::atomic_write(&coming.join(path), bytes)?;
        }
        if folder.exists() {
            util::patiently(|| std::fs::rename(&folder, &going)).map_err(|e| Error::io("move", &folder, e))?;
        }
        if let Err(e) = util::patiently(|| std::fs::rename(&coming, &folder)) {
            util::put_back(&going, &folder);
            return Err(Error::io("move", &coming, e));
        }
        util::discard_dir(&going);
        let plugin = Plugin { manifest: package.manifest, enabled: true, added_at: old.map_or(now, |i| self.plugins[i].added_at), size: package.size };
        match old {
            Some(i) => self.plugins[i] = plugin,
            None => self.plugins.push(plugin),
        }
        self.save()
    }

    pub fn enable(&mut self, id: &str, enabled: bool) -> Result<()> {
        let plugin = self.plugins.iter_mut().find(|p| p.manifest.id == id).ok_or_else(|| wrong("This plugin is not there any more."))?;
        plugin.enabled = enabled;
        self.save()
    }

    /// Removes a plugin with its files and what it kept.
    pub fn remove(&mut self, id: &str) -> Result<()> {
        self.get(id)?;
        self.plugins.retain(|p| p.manifest.id != id);
        self.save()?;
        util::discard_dir(self.folder(id));
        util::discard_file(self.kept(id));
        Ok(())
    }

    /// A file of a plugin that is on, and its kind.
    pub fn file(&self, id: &str, path: &str) -> Option<(Vec<u8>, &'static str)> {
        self.plugins.iter().find(|p| p.manifest.id == id && p.enabled)?;
        let kind = mime(path).filter(|_| inside(path))?;
        util::bytes_of(&self.folder(id).join(path)).map(|bytes| (bytes, kind))
    }

    /// What a plugin kept: one JSON object.
    pub fn kept_of(&self, id: &str) -> Result<Value> {
        self.get(id)?;
        Ok(util::read_json(&self.kept(id))?.unwrap_or_else(|| Value::Object(Default::default())))
    }

    pub fn keep(&self, id: &str, value: &Value) -> Result<()> {
        self.get(id)?;
        let bytes = serde_json::to_vec(value).map_err(|e| wrong(e.to_string()))?;
        if !value.is_object() || bytes.len() > MOST_KEPT {
            return Err(wrong(format!("A plugin can keep one object of at most {}.", util::human_size(MOST_KEPT as u64))));
        }
        util::atomic_write(&self.kept(id), &bytes)
    }
}

#[cfg(test)]
#[path = "plugins_tests.rs"]
mod tests;
