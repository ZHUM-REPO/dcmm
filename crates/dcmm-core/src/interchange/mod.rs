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

mod export;
mod import;
#[cfg(test)]
mod tests;

pub use export::*;
pub use import::*;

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
