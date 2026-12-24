//! The Deadlock Mod Interchange format: an open format for moving a mod
//! library from one mod manager to another (Deadlock Mod Manager and
//! Grimoire read and write it).
//!
//! A bundle is a folder with `mod-interchange.json` and the mods' VPKs under
//! `files/`. The document lists every mod once (key, name, enabled state and
//! load order of the active profile, where it came from, its files), and
//! optionally the profiles, which refer to mods by key, and crosshairs as
//! the game's `citadel_crosshair_*` convars. Unknown fields are ignored;
//! data of one manager goes under `extensions`.

use crate::error::{Error, IoContext, Result};
use crate::manager::Manager;
use crate::model::{InstalledMod, ModFile, ModMeta, ModSource};
use crate::util;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// The `format` of every interchange document.
pub const FORMAT: &str = "deadlock-mod-interchange";
/// The major version DCMM writes and reads.
pub(crate) const VERSION: u32 = 1;
/// The document's file name inside a bundle.
pub const MANIFEST: &str = "mod-interchange.json";
/// DCMM's own id in `source.manager` and `extensions`.
pub const MANAGER_ID: &str = "deadlock-custom-mod-manager";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub format: String,
    pub version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<Source>,
    /// The sections the producer included ("mods", "profiles", "crosshairs").
    #[serde(default)]
    pub contents: Vec<String>,
    #[serde(default)]
    pub mods: Vec<IxMod>,
    #[serde(default)]
    pub profiles: Vec<IxProfile>,
    #[serde(default)]
    pub crosshairs: Vec<IxCrosshair>,
    /// Notes from the producer for the person importing.
    #[serde(default)]
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub manager: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manager_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IxMod {
    /// Unique in the document and the same in every export:
    /// `gamebanana:mod:<id>`, `gamebanana:sound:<id>` or `local:<id>`.
    pub key: String,
    /// When a document leaves it out, the source file's name is used.
    #[serde(default)]
    pub name: String,
    /// On or off in the active profile.
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Load order, lowest first (it gets the lowest `pakNN`).
    #[serde(default)]
    pub order: i64,
    pub origin: Origin,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub hero: Option<String>,
    #[serde(default)]
    pub thumbnail_url: Option<String>,
    #[serde(default)]
    pub link: Option<String>,
    #[serde(default)]
    pub nsfw: bool,
    /// Every VPK of the mod, variants that are not loaded included.
    #[serde(default)]
    pub files: Vec<IxFile>,
    #[serde(default, skip_serializing_if = "Map::is_empty")]
    pub extensions: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "provider")]
pub enum Origin {
    #[serde(rename = "gamebanana", rename_all = "camelCase")]
    GameBanana {
        /// "mod" or "sound".
        #[serde(default = "mod_type")]
        submission_type: String,
        /// The submission id, as a decimal string (a number is taken too).
        #[serde(deserialize_with = "id_string")]
        submission_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file_id: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file_name: Option<String>,
    },
    #[serde(rename = "local", rename_all = "camelCase")]
    Local {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        local_id: Option<String>,
    },
    /// A provider this version does not know: imported like a local mod, as
    /// its files are in the bundle all the same. Never written.
    #[serde(other, rename = "other")]
    Other,
}

fn yes() -> bool {
    true
}

fn mod_type() -> String {
    "mod".to_string()
}

/// An id written as a string, or as a number by a less careful producer.
fn id_string<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<String, D::Error> {
    match Value::deserialize(d)? {
        Value::String(s) => Ok(s),
        Value::Number(n) => Ok(n.to_string()),
        other => Err(serde::de::Error::custom(format!("expected an id, found {other}"))),
    }
}

/// Convar values as strings; numbers and true/false are taken too, anything
/// else is left out.
fn convar_values<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<BTreeMap<String, String>, D::Error> {
    let raw = BTreeMap::<String, Value>::deserialize(d)?;
    Ok(raw
        .into_iter()
        .filter_map(|(k, v)| match v {
            Value::String(s) => Some((k, s)),
            Value::Number(n) => Some((k, n.to_string())),
            Value::Bool(b) => Some((k, if b { "1" } else { "0" }.to_string())),
            _ => None,
        })
        .collect())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IxFile {
    /// The VPK's file name (`pak01_dir.vpk`).
    pub name: String,
    /// Relative to the bundle folder, with forward slashes.
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// `false` for a variant that is kept but not loaded; missing means true.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected: Option<bool>,
}

impl IxFile {
    pub fn is_selected(&self) -> bool {
        self.selected.unwrap_or(true)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IxProfile {
    pub key: String,
    /// When a document leaves it out, the key is used.
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub mods: Vec<IxProfileMod>,
    #[serde(default)]
    pub crosshair_key: Option<String>,
    #[serde(default)]
    pub autoexec: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IxProfileMod {
    pub mod_key: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub order: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IxCrosshair {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub active: bool,
    /// `citadel_crosshair_*` convars, every value as a string.
    #[serde(default, deserialize_with = "convar_values")]
    pub convars: BTreeMap<String, String>,
}

/// A lower-case, file-name-safe form of a mod's name for its folder in the
/// bundle (`Haze: Noir!` -> `haze_noir`).
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    let out = out.trim_end_matches('_');
    let out: String = out.chars().take(40).collect();
    if out.is_empty() { "mod".to_string() } else { out }
}

/// What goes into a bundle besides the mods.
#[derive(Debug, Clone, Default)]
pub struct ExportOptions {
    pub profiles: bool,
    /// The crosshairs to include; `None` leaves the section out.
    pub crosshairs: Option<Vec<IxCrosshair>>,
    pub manager_version: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportSummary {
    /// The bundle folder that was written.
    pub folder: String,
    pub mods: usize,
    pub profiles: usize,
    pub crosshairs: usize,
    /// Mods left out, with why.
    pub skipped: Vec<String>,
}

/// Writes the library as a bundle in a new `deadlock-mods-export-<time>`
/// folder inside `destination`: the mods in the active profile's order with
/// their on/off state, every VPK (switched-off ones as unselected variants),
/// optionally the profiles and crosshairs. The document is written last, and
/// a bundle that fails halfway is deleted.
pub fn export(manager: &Manager, destination: &Path, options: &ExportOptions) -> Result<ExportSummary> {
    let now = chrono::Local::now();
    let folder = destination.join(format!("deadlock-mods-export-{}", now.format("%Y%m%d-%H%M%S")));
    if folder.exists() {
        return Err(Error::invalid(format!("{} already exists", folder.display())));
    }
    fs::create_dir_all(folder.join("files")).ctx("create folder", &folder)?;
    log::info!("interchange: exporting to {}", folder.display());
    let result = write_bundle(manager, &folder, options, now.with_timezone(&chrono::Utc));
    match &result {
        Ok(summary) => log::info!(
            "interchange: exported {} mod(s), {} profile(s), {} crosshair(s); {} left out",
            summary.mods,
            summary.profiles,
            summary.crosshairs,
            summary.skipped.len()
        ),
        Err(e) => {
            log::warn!("interchange: the export failed, removing {}: {e}", folder.display());
            let _ = util::remove_dir_if_exists(&folder);
        }
    }
    result
}

fn write_bundle(
    manager: &Manager,
    folder: &Path,
    options: &ExportOptions,
    now: chrono::DateTime<chrono::Utc>,
) -> Result<ExportSummary> {
    let profiles = manager.profiles();
    let active = profiles.active();
    let missing: BTreeSet<String> = manager.missing_files().into_iter().collect();
    // The library in the active profile's order, then mods it does not hold.
    let mut ordered: Vec<(&InstalledMod, bool)> = active
        .entries
        .iter()
        .filter_map(|e| manager.mods().iter().find(|m| m.id == e.mod_id).map(|m| (m, e.enabled)))
        .collect();
    for m in manager.mods() {
        if !ordered.iter().any(|(o, _)| o.id == m.id) {
            ordered.push((m, false));
        }
    }

    let mut keys: BTreeMap<String, String> = BTreeMap::new();
    let mut mods: Vec<IxMod> = Vec::new();
    let mut skipped = Vec::new();
    for (m, enabled) in ordered {
        if missing.contains(&m.id) {
            skipped.push(format!("{}: its files are missing", m.name));
            continue;
        }
        let key = key_for(m, &keys);
        let dir = manager.paths().mod_dir(&m.id);
        let base = format!("files/{:04}-{}", mods.len(), slug(&m.name));
        let mut files = Vec::new();
        for (u, unit) in m.units.iter().enumerate() {
            let name = unit.label.rsplit('/').next().unwrap_or(&unit.label).to_string();
            // Variants often share a name (`pak01_dir.vpk`): each gets a folder.
            let place = if m.units.len() > 1 { format!("{base}/{u:02}") } else { base.clone() };
            files.push(copy_file(&dir.join(&unit.file), folder, &format!("{place}/{name}"), &name, unit.enabled)?);
            let stem = name.get(..name.len().saturating_sub("_dir.vpk".len())).unwrap_or(&name);
            for (c, chunk) in unit.chunks.iter().enumerate() {
                let chunk_name = format!("{stem}_{c:03}.vpk");
                files.push(copy_file(&dir.join(chunk), folder, &format!("{place}/{chunk_name}"), &chunk_name, unit.enabled)?);
            }
        }
        let mut extensions = Map::new();
        let labels: Vec<&str> = m.units.iter().map(|u| u.label.as_str()).collect();
        let mut own = serde_json::json!({ "modId": m.id, "labels": labels });
        if !m.files.is_empty() {
            // Which GameBanana file each VPK came with (a page's files are
            // one entry in DCMM); the format itself knows one file per mod.
            let files: Vec<OwnFile> = m.files.iter().map(OwnFile::from).collect();
            let parts: Vec<Option<&str>> = m.units.iter().map(|u| u.part.as_deref()).collect();
            own["files"] = serde_json::json!(files);
            own["parts"] = serde_json::json!(parts);
        }
        extensions.insert(MANAGER_ID.into(), own);
        let (origin, link) = match &m.source {
            ModSource::GameBanana { model, item_id, file_id, file_name, profile_url, .. } => (
                Origin::GameBanana {
                    submission_type: if model.eq_ignore_ascii_case("sound") { "sound" } else { "mod" }.into(),
                    submission_id: item_id.to_string(),
                    file_id: (*file_id != 0).then_some(*file_id),
                    file_name: (!file_name.is_empty()).then(|| file_name.clone()),
                },
                Some(profile_url.clone()),
            ),
            _ => (Origin::Local { local_id: Some(m.id.clone()) }, None),
        };
        keys.insert(m.id.clone(), key.clone());
        mods.push(IxMod {
            key,
            name: m.name.clone(),
            enabled,
            order: mods.len() as i64,
            origin,
            author: m.author.clone(),
            description: m.description.clone(),
            category: m.category.clone(),
            hero: m.hero.clone(),
            // A cover made in DCMM is a data URL; only web addresses go out.
            thumbnail_url: m.thumbnail.clone().filter(|t| t.starts_with("https://") || t.starts_with("http://")),
            link,
            nsfw: m.nsfw,
            files,
            extensions,
        });
    }

    let exported_profiles: Vec<IxProfile> = if options.profiles {
        profiles
            .profiles
            .iter()
            .map(|p| IxProfile {
                key: format!("profile:{}", p.id),
                name: p.name.clone(),
                active: p.id == profiles.active,
                description: Some(p.description.clone()).filter(|d| !d.is_empty()),
                mods: p
                    .entries
                    .iter()
                    .filter_map(|e| keys.get(&e.mod_id).map(|key| (key, e.enabled)))
                    .enumerate()
                    .map(|(order, (key, enabled))| IxProfileMod { mod_key: key.clone(), enabled, order: order as i64 })
                    .collect(),
                crosshair_key: None,
                autoexec: None,
            })
            .collect()
    } else {
        Vec::new()
    };
    let crosshairs = options.crosshairs.clone().unwrap_or_default();
    let mut contents = vec!["mods".to_string()];
    if options.profiles {
        contents.push("profiles".into());
    }
    if options.crosshairs.is_some() {
        contents.push("crosshairs".into());
    }
    let warnings = if skipped.is_empty() {
        Vec::new()
    } else {
        vec![format!("{} mod(s) were left out because their files are missing: {}", skipped.len(), skipped.join("; "))]
    };
    let document = Document {
        format: FORMAT.into(),
        version: VERSION,
        created_at: Some(now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)),
        source: Some(Source {
            manager: MANAGER_ID.into(),
            manager_version: Some(options.manager_version.clone()),
            profile_name: Some(active.name.clone()),
        }),
        contents,
        mods,
        profiles: exported_profiles,
        crosshairs,
        warnings,
    };
    // Last, so a folder with a document is always complete.
    util::write_json(&folder.join(MANIFEST), &document)?;
    Ok(ExportSummary {
        folder: folder.display().to_string(),
        mods: document.mods.len(),
        profiles: document.profiles.len(),
        crosshairs: document.crosshairs.len(),
        skipped,
    })
}

/// One GameBanana file of a mod, as DCMM's extension carries it.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OwnFile {
    key: String,
    #[serde(default)]
    file_id: u64,
    #[serde(default)]
    file_name: String,
    #[serde(default)]
    file_added: i64,
    #[serde(default)]
    label: Option<String>,
}

impl From<&ModFile> for OwnFile {
    fn from(f: &ModFile) -> Self {
        OwnFile { key: f.key.clone(), file_id: f.file_id, file_name: f.file_name.clone(), file_added: f.file_added, label: f.label.clone() }
    }
}

/// The files and, per VPK, the file it came with, from DCMM's extension of
/// a bundle mod: only when they fit together and the mod has `units` VPKs.
fn own_files(m: &IxMod, units: usize) -> Option<(Vec<ModFile>, Vec<String>)> {
    let own = m.extensions.get(MANAGER_ID)?;
    let files: Vec<OwnFile> = serde_json::from_value(own.get("files")?.clone()).ok()?;
    let parts: Vec<Option<String>> = serde_json::from_value(own.get("parts")?.clone()).ok()?;
    let parts: Vec<String> = parts.into_iter().collect::<Option<_>>()?;
    let tidy = |text: &str| !text.is_empty() && text.len() <= 260 && !text.chars().any(char::is_control);
    let fits = parts.len() == units
        && (1..=64).contains(&files.len())
        && files.iter().all(|f| tidy(&f.key) && f.file_name.len() <= 260 && !f.file_name.chars().any(char::is_control))
        && files.iter().all(|f| f.label.as_deref().is_none_or(tidy));
    if !fits {
        return None;
    }
    let files = files
        .into_iter()
        .map(|f| ModFile {
            key: f.key,
            file_id: f.file_id,
            file_name: f.file_name,
            file_added: f.file_added,
            label: f.label,
            installed_at: 0,
            update: None,
            skipped_update: None,
        })
        .collect();
    Some((files, parts))
}

/// The mod's key: its GameBanana submission, or a local key with DCMM's id
/// (also for a second library entry of the same submission, which a library
/// has only where merging its entries failed).
fn key_for(m: &InstalledMod, taken: &BTreeMap<String, String>) -> String {
    if let ModSource::GameBanana { model, item_id, .. } = &m.source {
        let kind = if model.eq_ignore_ascii_case("sound") { "sound" } else { "mod" };
        let key = format!("gamebanana:{kind}:{item_id}");
        if !taken.values().any(|k| *k == key) {
            return key;
        }
    }
    format!("local:{}", m.id)
}

/// Copies one file into the bundle, with its SHA-256 and size.
fn copy_file(source: &Path, folder: &Path, relative: &str, name: &str, selected: bool) -> Result<IxFile> {
    let mut target = PathBuf::from(folder);
    for part in relative.split('/') {
        target.push(part);
    }
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).ctx("create folder", parent)?;
    }
    let mut input = File::open(source).ctx("open", source)?;
    let mut output = File::create(&target).ctx("create", &target)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    let mut size = 0u64;
    loop {
        let read = input.read(&mut buffer).ctx("read", source)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        output.write_all(&buffer[..read]).ctx("write", &target)?;
        size += read as u64;
    }
    output.flush().ctx("write", &target)?;
    let sha256 = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok(IxFile { name: name.to_string(), path: relative.to_string(), sha256: Some(sha256), size: Some(size), selected: Some(selected) })
}

// -- reading a bundle -------------------------------------------------------

/// A bundle read for importing.
#[derive(Debug, Clone)]
pub struct Bundle {
    /// The folder the document's file paths are relative to.
    pub folder: PathBuf,
    /// The document, without the entries that could not be read.
    pub document: Document,
    /// What could not be read, and the producer's own warnings.
    pub notes: Vec<String>,
}

/// A file path from a bundle, if it stays inside the bundle's folder: no
/// absolute paths, drive letters, backslashes, `.` or `..`.
pub fn safe_path(folder: &Path, relative: &str) -> Option<PathBuf> {
    if relative.is_empty() || relative.starts_with('/') || relative.contains('\\') {
        return None;
    }
    let mut out = folder.to_path_buf();
    for part in relative.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.contains(':') {
            return None;
        }
        out.push(part);
    }
    Some(out)
}

/// Reads a bundle from its folder or its `mod-interchange.json`. A document
/// of another format, or of a major version DCMM does not know, is refused;
/// otherwise an entry that cannot be read costs only itself, with a note, as
/// do file paths that would leave the bundle folder and profile entries that
/// name no mod. A bundle is outside input: nothing in it is trusted.
pub fn read_bundle(path: &Path) -> Result<Bundle> {
    let manifest = if path.is_dir() { path.join(MANIFEST) } else { path.to_path_buf() };
    let folder = manifest.parent().map(Path::to_path_buf).unwrap_or_default();
    let bytes = fs::read(&manifest).ctx("read", &manifest)?;
    let value: Value = serde_json::from_slice(&bytes)
        .map_err(|e| Error::invalid(format!("{} is not a JSON document: {e}", manifest.display())))?;
    match value.get("format").and_then(Value::as_str) {
        Some(FORMAT) => {}
        other => {
            return Err(Error::invalid(format!(
                "this is not a Mod Interchange document (its format is {})",
                other.map(|f| format!("\"{f}\"")).unwrap_or_else(|| "not given".into())
            )))
        }
    }
    let version = value.get("version").and_then(Value::as_u64).unwrap_or(0);
    if version != u64::from(VERSION) {
        return Err(Error::invalid(format!("this document is version {version}; DCMM reads version {VERSION}")));
    }
    let mut notes: Vec<String> = Vec::new();
    let list = |name: &str| value.get(name).and_then(Value::as_array).cloned().unwrap_or_default();

    let mut mods: Vec<IxMod> = Vec::new();
    for (index, entry) in list("mods").into_iter().enumerate() {
        let label = entry.get("name").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| format!("mod {}", index + 1));
        let mut m: IxMod = match serde_json::from_value(entry) {
            Ok(m) => m,
            Err(e) => {
                notes.push(format!("{label} could not be read and is left out: {e}"));
                continue;
            }
        };
        if mods.iter().any(|o| o.key == m.key) {
            notes.push(format!("{label}: its key {} is used twice; the second one is left out", m.key));
            continue;
        }
        if m.name.trim().is_empty() {
            m.name = fallback_name(&m);
        }
        let before = m.files.len();
        m.files.retain(|f| safe_path(&folder, &f.path).is_some());
        if m.files.len() < before {
            notes.push(format!("{label}: {} file path(s) pointed outside the bundle and were left out", before - m.files.len()));
        }
        mods.push(m);
    }
    let keys: BTreeSet<String> = mods.iter().map(|m| m.key.clone()).collect();
    let mut profiles: Vec<IxProfile> = Vec::new();
    for (index, entry) in list("profiles").into_iter().enumerate() {
        match serde_json::from_value::<IxProfile>(entry) {
            Ok(mut p) => {
                if p.name.trim().is_empty() {
                    p.name = p.key.clone();
                }
                if p.autoexec.as_ref().is_some_and(|lines| lines.iter().any(|l| !l.trim().is_empty())) {
                    notes.push(format!(
                        "Profile {} has console commands of its own: DCMM keeps one autoexec for every profile, so they are not imported (you can add them under Settings, Autoexec.cfg)",
                        p.name
                    ));
                }
                let before = p.mods.len();
                p.mods.retain(|e| keys.contains(&e.mod_key));
                if p.mods.len() < before {
                    notes.push(format!("profile {}: {} entr(ies) named no mod in the bundle and were left out", p.name, before - p.mods.len()));
                }
                profiles.push(p);
            }
            Err(e) => notes.push(format!("profile {} could not be read: {e}", index + 1)),
        }
    }
    let crosshairs: Vec<IxCrosshair> = list("crosshairs")
        .into_iter()
        .filter_map(|c| serde_json::from_value::<IxCrosshair>(c).map_err(|e| notes.push(format!("a crosshair could not be read: {e}"))).ok())
        .enumerate()
        .map(|(index, mut c)| {
            if c.name.trim().is_empty() {
                c.name = format!("Imported crosshair {}", index + 1);
            }
            c
        })
        .collect();
    let warnings: Vec<String> = list("warnings").into_iter().filter_map(|w| w.as_str().map(str::to_string)).collect();
    notes.extend(warnings.iter().map(|w| format!("From the exporting manager: {w}")));
    let contents: Vec<String> = list("contents").into_iter().filter_map(|c| c.as_str().map(str::to_string)).collect();
    let document = Document {
        format: FORMAT.into(),
        version: VERSION,
        created_at: value.get("createdAt").and_then(Value::as_str).map(str::to_string),
        source: value.get("source").cloned().and_then(|s| serde_json::from_value(s).ok()),
        contents,
        mods,
        profiles,
        crosshairs,
        warnings,
    };
    log::info!(
        "interchange: read {} with {} mod(s), {} profile(s), {} crosshair(s), {} note(s)",
        manifest.display(),
        document.mods.len(),
        document.profiles.len(),
        document.crosshairs.len(),
        notes.len()
    );
    Ok(Bundle { folder, document, notes })
}

/// A name for a mod the document left unnamed: its source file's name.
fn fallback_name(m: &IxMod) -> String {
    let from_origin = match &m.origin {
        Origin::GameBanana { file_name: Some(f), .. } => Some(f.as_str()),
        _ => None,
    };
    from_origin
        .or_else(|| m.files.first().map(|f| f.name.as_str()))
        .map(|f| Path::new(f).file_stem().map_or_else(|| f.to_string(), |s| s.to_string_lossy().into_owned()))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| m.key.clone())
}

// -- importing ----------------------------------------------------------------

/// Which bundle key became which library entry, and which bundle profile
/// went into which DCMM profile, so importing the same bundle again
/// duplicates nothing. Kept in DCMM's data folder.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Ledger {
    pub mods: BTreeMap<String, String>,
    pub profiles: BTreeMap<String, String>,
}

/// The ledger's file in DCMM's data folder.
pub(crate) fn ledger_path(manager: &Manager) -> PathBuf {
    manager.paths().root().join("interchange-ledger.json")
}

fn load_ledger(path: &Path) -> Ledger {
    util::read_json::<Ledger>(path).ok().flatten().unwrap_or_default()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ImportStatus {
    /// Not in the library yet.
    New,
    /// Already in the library (imported before, the same GameBanana file, or
    /// DCMM's own export of this library).
    InLibrary,
    /// Some of its files are not in the bundle.
    Missing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportMod {
    pub key: String,
    pub name: String,
    pub enabled: bool,
    /// "GameBanana" or "Local file".
    pub origin: String,
    pub link: Option<String>,
    pub hero: Option<String>,
    pub files: usize,
    pub size: u64,
    pub status: ImportStatus,
    /// Why it cannot be imported, or the library entry it is.
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportProfile {
    pub key: String,
    pub name: String,
    pub active: bool,
    pub mods: usize,
    /// The DCMM profile it goes into, or `None` for a new one.
    pub into: Option<String>,
}

/// What a bundle holds and what importing it would do.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportPreview {
    pub path: String,
    /// "deadlock-mod-manager 2.0.0, profile Default".
    pub source: Option<String>,
    pub mods: Vec<ImportMod>,
    pub profiles: Vec<ImportProfile>,
    pub crosshairs: usize,
    pub notes: Vec<String>,
}

/// The library entry a bundle mod already is, if any. `before` holds the
/// library's mods from before the import: only those count as the same
/// GameBanana submission, so two mods of one submission in a bundle (DCMM
/// before 0.49.0 kept each GameBanana file as an entry of its own) both come
/// in; the second joins the first's entry as another file.
fn existing_entry(manager: &Manager, ledger: &Ledger, m: &IxMod, before: &BTreeSet<String>) -> Option<String> {
    let mods = manager.mods();
    if let Some(id) = ledger.mods.get(&m.key).filter(|id| mods.iter().any(|x| &x.id == *id)) {
        return Some(id.clone());
    }
    if let Some(id) = m.extensions.get(MANAGER_ID).and_then(|e| e.get("modId")).and_then(Value::as_str) {
        if mods.iter().any(|x| x.id == id) {
            return Some(id.to_string());
        }
    }
    // A GameBanana file belongs to one submission, so the same file is the
    // same mod whatever the document says the submission is (installing it
    // would otherwise replace that entry).
    if let Origin::GameBanana { file_id: Some(file), .. } = &m.origin {
        if let Some(x) = mods.iter().find(|x| x.file_by_id(*file).is_some()) {
            return Some(x.id.clone());
        }
    }
    // The same GameBanana submission is the same mod, whichever file.
    if let Origin::GameBanana { submission_type, submission_id, .. } = &m.origin {
        let item: u64 = submission_id.parse().ok()?;
        return mods
            .iter()
            .filter(|x| before.contains(&x.id))
            .find(|x| match &x.source {
                ModSource::GameBanana { item_id, model, .. } => *item_id == item && model.eq_ignore_ascii_case(submission_type),
                _ => false,
            })
            .map(|x| x.id.clone());
    }
    None
}

/// What a bundle holds, mod by mod, and what importing it would do.
pub fn preview_import(manager: &Manager, bundle: &Bundle) -> ImportPreview {
    let ledger = load_ledger(&ledger_path(manager));
    let doc = &bundle.document;
    let mut mods: Vec<&IxMod> = doc.mods.iter().collect();
    mods.sort_by_key(|m| m.order);
    let names: BTreeMap<&str, &str> = manager.mods().iter().map(|m| (m.id.as_str(), m.name.as_str())).collect();
    let before: BTreeSet<String> = manager.mods().iter().map(|m| m.id.clone()).collect();
    let listed = mods
        .into_iter()
        .map(|m| {
            let missing = m.files.iter().filter(|f| !safe_path(&bundle.folder, &f.path).is_some_and(|p| p.is_file())).count();
            let existing = existing_entry(manager, &ledger, m, &before);
            let (status, reason) = match (&existing, missing) {
                (Some(id), _) => (ImportStatus::InLibrary, Some(format!("In your library as \"{}\"", names.get(id.as_str()).unwrap_or(&id.as_str())))),
                (None, 0) if m.files.is_empty() => (ImportStatus::Missing, Some("It has no files in the bundle".to_string())),
                (None, 0) => (ImportStatus::New, None),
                (None, 1) => (ImportStatus::Missing, Some("1 of its files is not in the bundle".to_string())),
                (None, n) => (ImportStatus::Missing, Some(format!("{n} of its files are not in the bundle"))),
            };
            ImportMod {
                key: m.key.clone(),
                name: m.name.clone(),
                enabled: m.enabled,
                origin: match m.origin {
                    Origin::GameBanana { .. } => "GameBanana",
                    Origin::Local { .. } => "Local file",
                    Origin::Other => "Other source",
                }
                .to_string(),
                link: m.link.clone(),
                hero: m.hero.clone(),
                files: m.files.len(),
                size: m.files.iter().filter_map(|f| f.size).sum(),
                status,
                reason,
            }
        })
        .collect();
    let profiles = doc
        .profiles
        .iter()
        .map(|p| ImportProfile {
            key: p.key.clone(),
            name: p.name.clone(),
            active: p.active,
            mods: p.mods.len(),
            into: target_profile(manager, &ledger, p).map(|id| {
                manager.profiles().profiles.iter().find(|x| x.id == id).map(|x| x.name.clone()).unwrap_or(id)
            }),
        })
        .collect();
    let source = doc.source.as_ref().map(|s| {
        let mut text = s.manager.clone();
        if let Some(v) = &s.manager_version {
            text.push_str(&format!(" {v}"));
        }
        if let Some(p) = &s.profile_name {
            text.push_str(&format!(", profile {p}"));
        }
        text
    });
    ImportPreview {
        path: bundle.folder.display().to_string(),
        source,
        mods: listed,
        profiles,
        crosshairs: doc.crosshairs.len(),
        notes: bundle.notes.clone(),
    }
}

/// The DCMM profile a bundle profile goes into: the one it went into last
/// time, else one of the same name.
fn target_profile(manager: &Manager, ledger: &Ledger, p: &IxProfile) -> Option<String> {
    let profiles = &manager.profiles().profiles;
    ledger
        .profiles
        .get(&p.key)
        .filter(|id| profiles.iter().any(|x| &x.id == *id))
        .cloned()
        .or_else(|| profiles.iter().find(|x| x.name.eq_ignore_ascii_case(p.name.trim())).map(|x| x.id.clone()))
}

/// What to bring over from a bundle.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ImportOptions {
    /// The mods to import, by key (others are left alone).
    pub keys: Vec<String>,
    pub profiles: bool,
    pub crosshairs: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub imported: Vec<String>,
    /// Mods not imported, with why.
    pub skipped: Vec<String>,
    pub failed: Vec<String>,
    pub profiles_created: Vec<String>,
    pub profiles_updated: Vec<String>,
    /// Crosshairs to add to the saved presets (the interface keeps those).
    pub crosshairs: Vec<IxCrosshair>,
    /// How many of the imported mods are local files, which can be linked to
    /// their GameBanana pages afterwards.
    pub local: usize,
    /// VPKs in the game's addons folder that DCMM did not put there and that
    /// are the same files as imported ones: copies the other mod manager left,
    /// which the game would load besides DCMM's.
    pub strays: Vec<String>,
}

/// A bundle mod's VPKs as parts to install: each directory file (with the
/// chunk files beside it) or VPK on its own, named by its file name, with
/// the folder in front when two share a name; and whether each is used.
fn parts_of(bundle: &Bundle, m: &IxMod) -> Vec<(String, PathBuf, bool)> {
    let lower: Vec<String> = m.files.iter().map(|f| f.name.to_ascii_lowercase()).collect();
    let mut heads: Vec<(&IxFile, PathBuf)> = Vec::new();
    for (index, file) in m.files.iter().enumerate() {
        let Some(path) = safe_path(&bundle.folder, &file.path) else { continue };
        let name = &lower[index];
        // `x_000.vpk` next to `x_dir.vpk` comes with that file.
        let carried = name
            .strip_suffix(".vpk")
            .and_then(|base| base.rsplit_once('_'))
            .is_some_and(|(stem, n)| {
                n.len() == 3 && n.chars().all(|c| c.is_ascii_digit()) && path.with_file_name(format!("{stem}_dir.vpk")).is_file()
            });
        if !carried && name.ends_with(".vpk") {
            heads.push((file, path));
        }
    }
    // DCMM's own export names each part as it was in DCMM (`Red/pak01_dir.vpk`).
    let own: Vec<String> = m
        .extensions
        .get(MANAGER_ID)
        .and_then(|e| e.get("labels"))
        .and_then(Value::as_array)
        .map(|labels| labels.iter().filter_map(|l| l.as_str().map(str::to_string)).collect())
        .unwrap_or_default();
    let own_fits = own.len() == heads.len()
        && own.iter().collect::<BTreeSet<_>>().len() == own.len()
        && own.iter().zip(&heads).all(|(label, (file, _))| tidy_label(label, &file.name));
    let mut out: Vec<(String, PathBuf, bool)> = Vec::new();
    for (index, (file, path)) in heads.iter().enumerate() {
        if own_fits {
            out.push((own[index].clone(), path.clone(), file.is_selected()));
            continue;
        }
        let twice = heads.iter().filter(|(o, _)| o.name.eq_ignore_ascii_case(&file.name)).count() > 1;
        let label = if twice {
            let folder = path.parent().and_then(Path::file_name).map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            format!("{folder}/{}", file.name)
        } else {
            file.name.clone()
        };
        out.push((label, path.clone(), file.is_selected()));
    }
    out
}

/// A part's name from DCMM's own export is used when it ends in the file's
/// own name and is a plain relative name (it is shown, never used as a path).
fn tidy_label(label: &str, file_name: &str) -> bool {
    label.len() <= 260
        && !label.chars().any(char::is_control)
        && !label.contains('\\')
        && label.rsplit('/').next().is_some_and(|last| last.eq_ignore_ascii_case(file_name))
        && label.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

/// Imports the chosen mods of a bundle (and, if asked, its profiles): each
/// new mod is installed from the bundle's files with its details, origin and
/// on/off state, the VPKs that were unused switched off, after the mods
/// already in the active profile, keeping the bundle's order. Mods already in
/// the library or with files missing are skipped with the reason, a mod that
/// fails costs only itself, and the ledger remembers what became what. The
/// bundle itself is never changed.
pub fn import(manager: &mut Manager, bundle: &Bundle, options: &ImportOptions) -> Result<ImportResult> {
    let ledger_file = ledger_path(manager);
    let mut ledger = load_ledger(&ledger_file);
    let mut result = ImportResult::default();
    let mut placed: BTreeMap<String, String> = BTreeMap::new();
    let mut new_ids: Vec<String> = Vec::new();
    let mut imported_files: Vec<PathBuf> = Vec::new();
    let before: BTreeSet<String> = manager.mods().iter().map(|m| m.id.clone()).collect();
    let mut mods: Vec<&IxMod> = bundle.document.mods.iter().collect();
    mods.sort_by_key(|m| m.order);
    let source_path = bundle.folder.display().to_string();
    for m in mods {
        if let Some(id) = existing_entry(manager, &ledger, m, &before) {
            placed.insert(m.key.clone(), id);
            if options.keys.contains(&m.key) {
                result.skipped.push(format!("{}: already in your library", m.name));
            }
            continue;
        }
        if !options.keys.contains(&m.key) {
            continue;
        }
        let parts = parts_of(bundle, m);
        let missing = m.files.iter().any(|f| !safe_path(&bundle.folder, &f.path).is_some_and(|p| p.is_file()));
        if parts.is_empty() || missing {
            result.skipped.push(format!("{}: its files are not all in the bundle", m.name));
            continue;
        }
        let source = match &m.origin {
            Origin::GameBanana { submission_type, submission_id, file_id, file_name } => match submission_id.parse::<u64>() {
                Ok(item_id) => {
                    let section = if submission_type.eq_ignore_ascii_case("sound") { "sounds" } else { "mods" };
                    ModSource::GameBanana {
                        model: if submission_type.eq_ignore_ascii_case("sound") { "Sound" } else { "Mod" }.into(),
                        item_id,
                        file_id: file_id.unwrap_or(0),
                        file_name: file_name.clone().unwrap_or_default(),
                        file_added: 0,
                        profile_url: m.link.clone().filter(|l| l.starts_with("https://")).unwrap_or_else(|| format!("https://gamebanana.com/{section}/{item_id}")),
                    }
                }
                Err(_) => ModSource::Local { original_path: source_path.clone() },
            },
            Origin::Local { .. } | Origin::Other => ModSource::Local { original_path: source_path.clone() },
        };
        let meta = ModMeta {
            name: m.name.clone(),
            author: m.author.clone(),
            category: m.category.clone(),
            hero: m.hero.clone(),
            thumbnail: m.thumbnail_url.clone().filter(|t| t.starts_with("https://") || t.starts_with("http://")),
            images: Vec::new(),
            description: m.description.clone(),
            version: None,
            nsfw: m.nsfw,
            source: Some(source),
            file_label: None,
        };
        let files: Vec<(String, PathBuf)> = parts.iter().map(|(label, path, _)| (label.clone(), path.clone())).collect();
        let had: BTreeSet<String> = manager.mods().iter().map(|x| x.id.clone()).collect();
        let installed = match manager.install_parts(&files, meta, false) {
            Ok(installed) => installed,
            Err(e) => {
                log::warn!("interchange: {} could not be imported: {e}", m.name);
                result.failed.push(format!("{}: {e}", m.name));
                continue;
            }
        };
        let used: Vec<bool> = parts.iter().map(|(_, _, used)| *used).collect();
        let this_on = m.enabled && used.iter().any(|u| *u);
        if had.contains(&installed.id) {
            // Another mod of the same GameBanana page came in before it (a
            // bundle that lists a page's files as separate mods): this one
            // joined that entry as another file. Its VPKs are in use as the
            // bundle says, and the entry is on if either of them was.
            let mine: Vec<usize> = installed.files.last().map(|f| installed.units_of(&f.key)).unwrap_or_default();
            let entry_on = manager.profiles().active().is_enabled(&installed.id);
            let current: Vec<bool> = installed.units.iter().map(|u| u.enabled).collect();
            let mut flags = current.clone();
            for (n, i) in mine.iter().enumerate() {
                let wanted = used.get(n).copied().unwrap_or(true);
                flags[*i] = match (entry_on, this_on) {
                    (true, false) => false,
                    (false, true) => wanted,
                    _ => flags[*i] && wanted,
                };
            }
            if !entry_on && this_on {
                // The files that came first belonged to a mod that was off.
                for (i, flag) in flags.iter_mut().enumerate() {
                    *flag = *flag && mine.contains(&i);
                }
            }
            if flags != current && flags.iter().any(|f| *f) {
                manager.set_units(&installed.id, &flags)?;
            }
            if this_on && !entry_on {
                manager.set_enabled(&installed.id, true)?;
            }
            log::info!("interchange: {} is another file of a page already imported: it joined \"{}\"", m.name, installed.name);
        } else {
            if used.iter().any(|u| *u) && used.iter().any(|u| !*u) {
                manager.set_units(&installed.id, &used)?;
            }
            manager.set_enabled(&installed.id, this_on)?;
            // DCMM's own export says which GameBanana file each VPK came with.
            if let Some((own, of)) = own_files(m, installed.units.len()) {
                if let Err(e) = manager.restore_files(&installed.id, own, of) {
                    log::warn!("interchange: {} keeps one file, its files could not be told apart: {e}", m.name);
                }
            }
            new_ids.push(installed.id.clone());
        }
        if matches!(installed.source, ModSource::Local { .. }) {
            result.local += 1;
        }
        imported_files.extend(parts.iter().map(|(_, path, _)| path.clone()));
        ledger.mods.insert(m.key.clone(), installed.id.clone());
        placed.insert(m.key.clone(), installed.id.clone());
        result.imported.push(m.name.clone());
    }

    // The new mods go after the ones the active profile already had.
    if !new_ids.is_empty() {
        let mut order: Vec<String> = manager
            .profiles()
            .active()
            .entries
            .iter()
            .map(|e| e.mod_id.clone())
            .filter(|id| !new_ids.contains(id))
            .collect();
        order.extend(new_ids.iter().cloned());
        manager.reorder(&order)?;
    }

    if options.profiles {
        for p in &bundle.document.profiles {
            let mut entries: Vec<&IxProfileMod> = p.mods.iter().collect();
            entries.sort_by_key(|e| e.order);
            // Two mods of the bundle can be one entry here (files of one
            // GameBanana page): it is listed once, on if either was.
            let mut wanted: Vec<(String, bool)> = Vec::new();
            for (id, enabled) in entries.iter().filter_map(|e| placed.get(&e.mod_key).map(|id| (id.clone(), e.enabled))) {
                match wanted.iter_mut().find(|(known, _)| *known == id) {
                    Some(entry) => entry.1 |= enabled,
                    None => wanted.push((id, enabled)),
                }
            }
            let (target, created) = match target_profile(manager, &ledger, p) {
                Some(id) => (id, false),
                None => (manager.create_profile(&p.name, None)?, true),
            };
            // Only mods of this import move; the profile's own mods stay first.
            let moving: Vec<(String, bool)> = wanted.into_iter().filter(|(id, _)| new_ids.contains(id) || created).collect();
            manager.place_in_profile(&target, &moving)?;
            ledger.profiles.insert(p.key.clone(), target.clone());
            if created {
                // A new profile brings what it is for; one of the player's own keeps its words.
                if let Some(about) = p.description.as_deref().filter(|d| !d.trim().is_empty()) {
                    manager.edit_profile(&target, &p.name, about)?;
                }
                result.profiles_created.push(p.name.clone());
            } else {
                result.profiles_updated.push(p.name.clone());
            }
        }
    }
    if options.crosshairs {
        result.crosshairs = bundle.document.crosshairs.clone();
    }
    util::write_json(&ledger_file, &ledger)?;
    result.strays = unmanaged_copies(manager, &imported_files);
    if !result.strays.is_empty() {
        log::info!("interchange: {} unmanaged VPK(s) in the addons folder are copies of imported files: {}", result.strays.len(), result.strays.join(", "));
    }
    log::info!(
        "interchange: imported {} mod(s) from {}; {} skipped, {} failed, {} profile(s) created, {} updated",
        result.imported.len(),
        bundle.folder.display(),
        result.skipped.len(),
        result.failed.len(),
        result.profiles_created.len(),
        result.profiles_updated.len()
    );
    Ok(result)
}

/// The VPKs in the addons folder that DCMM did not put there and that are
/// byte for byte the same as one of `files`. Sizes are compared first, so
/// only likely matches are read. Nothing is found when the game has not been
/// located.
pub(crate) fn unmanaged_copies(manager: &mut Manager, files: &[PathBuf]) -> Vec<String> {
    if files.is_empty() {
        return Vec::new();
    }
    let Ok(game) = manager.game() else { return Vec::new() };
    let addons = game.addons();
    let manifest = crate::deploy::load_manifest(&addons);
    let sizes: Vec<(PathBuf, u64)> = files.iter().filter_map(|f| fs::metadata(f).ok().map(|m| (f.clone(), m.len()))).collect();
    let mut hashes: BTreeMap<PathBuf, Option<String>> = BTreeMap::new();
    let mut hash = |path: &Path| hashes.entry(path.to_path_buf()).or_insert_with(|| crate::selfupdate::hash_file(path).ok().map(|(h, _)| h)).clone();
    let mut found = Vec::new();
    for name in crate::deploy::unmanaged_files(&addons, &manifest) {
        let path = addons.join(&name);
        let Ok(size) = fs::metadata(&path).map(|m| m.len()) else { continue };
        let candidates: Vec<PathBuf> = sizes.iter().filter(|(_, s)| *s == size).map(|(f, _)| f.clone()).collect();
        if candidates.is_empty() {
            continue;
        }
        let Some(theirs) = hash(&path) else { continue };
        if candidates.iter().any(|c| hash(c).as_deref() == Some(theirs.as_str())) {
            found.push(name);
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_document_reads_and_writes_the_shape_of_the_format() {
        let text = r#"{
          "format": "deadlock-mod-interchange",
          "version": 1,
          "createdAt": "2026-10-07T12:25:01.000Z",
          "source": { "manager": "some-manager", "managerVersion": "2.0.0", "profileName": "Default" },
          "contents": ["mods", "profiles", "crosshairs"],
          "mods": [{
            "key": "gamebanana:mod:650634", "name": "QOL", "enabled": true, "order": 0,
            "origin": { "provider": "gamebanana", "submissionType": "mod", "submissionId": "650634", "fileId": 1720039, "fileName": "qol.zip" },
            "author": "someone", "description": null, "category": "Fixes", "hero": null,
            "thumbnailUrl": null, "link": "https://gamebanana.com/mods/650634", "nsfw": false,
            "files": [{ "name": "qol_dir.vpk", "path": "files/0000-qol/qol_dir.vpk", "sha256": "ab", "size": 3, "selected": true }],
            "extensions": { "some-manager": { "modId": "650634" } },
            "unknownField": 1
          }, {
            "key": "local:abc", "name": "Mine", "enabled": false, "order": 1,
            "origin": { "provider": "local" },
            "files": [{ "name": "a.vpk", "path": "files/0001-mine/a.vpk", "selected": false }]
          }],
          "profiles": [{ "key": "profile:default", "name": "Default", "active": true,
            "mods": [{ "modKey": "gamebanana:mod:650634", "enabled": true, "order": 0 }] }],
          "crosshairs": [{ "key": "crosshair:1", "name": "Dot", "convars": { "citadel_crosshair_pip_gap": "4" } }]
        }"#;
        let doc: Document = serde_json::from_str(text).unwrap();
        assert_eq!(doc.format, FORMAT);
        assert_eq!(doc.mods.len(), 2);
        assert!(matches!(&doc.mods[0].origin, Origin::GameBanana { submission_id, file_id: Some(1720039), .. } if submission_id == "650634"));
        assert!(matches!(&doc.mods[1].origin, Origin::Local { local_id: None }));
        assert!(!doc.mods[1].files[0].is_selected());
        assert_eq!(doc.crosshairs[0].convars["citadel_crosshair_pip_gap"], "4");
        // Written again, the same names come out.
        let back = serde_json::to_value(&doc).unwrap();
        assert_eq!(back["mods"][0]["origin"]["provider"], "gamebanana");
        assert_eq!(back["mods"][0]["origin"]["submissionId"], "650634");
        assert_eq!(back["mods"][0]["thumbnailUrl"], Value::Null);
        assert_eq!(back["profiles"][0]["mods"][0]["modKey"], "gamebanana:mod:650634");
        assert_eq!(back["mods"][1]["origin"], serde_json::json!({ "provider": "local" }));
        // The smallest valid document.
        let small: Document = serde_json::from_str(r#"{ "format": "deadlock-mod-interchange", "version": 1, "mods": [] }"#).unwrap();
        assert!(small.mods.is_empty() && small.profiles.is_empty());
    }

    #[test]
    fn slugs_are_short_and_safe() {
        assert_eq!(slug("Haze: Noir Detective!"), "haze_noir_detective");
        assert_eq!(slug("  ---  "), "mod");
        assert_eq!(slug("Ünïcode Skin"), "n_code_skin");
        assert_eq!(slug(&"x".repeat(80)).len(), 40);
    }
}
