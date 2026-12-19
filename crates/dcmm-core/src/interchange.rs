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
use crate::model::{InstalledMod, ModSource};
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
pub const VERSION: u32 = 1;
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
    pub name: String,
    /// On or off in the active profile.
    pub enabled: bool,
    /// Load order, lowest first (it gets the lowest `pakNN`).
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
        submission_type: String,
        /// The submission id, as a decimal string.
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
    pub enabled: bool,
    pub order: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IxCrosshair {
    pub key: String,
    pub name: String,
    #[serde(default)]
    pub active: bool,
    /// `citadel_crosshair_*` convars, every value as a string.
    #[serde(default)]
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
        extensions.insert(MANAGER_ID.into(), serde_json::json!({ "modId": m.id }));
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
                description: None,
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

/// The mod's key: its GameBanana submission, or a local key with DCMM's id
/// (also for a second library entry made from the same submission).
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
