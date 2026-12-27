//! Data that is persisted to disk and sent to the UI (camelCase JSON).

use crate::proxy::Proxy;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Where a mod came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ModSource {
    /// Downloaded from GameBanana.
    #[serde(rename_all = "camelCase")]
    GameBanana {
        /// GameBanana section: `Mod` or `Sound`.
        model: String,
        item_id: u64,
        file_id: u64,
        file_name: String,
        /// Upload time of the installed file (Unix seconds).
        file_added: i64,
        profile_url: String,
    },
    /// Downloaded from another site somebody added ([`crate::sites`]).
    #[serde(rename_all = "camelCase")]
    Site {
        /// The site's key, and what it was called then.
        site: String,
        site_name: String,
        /// What the site's list calls the mod.
        listing: String,
        /// Made from the names ([`crate::sites::number`]), for everything
        /// that goes by number.
        item_id: u64,
        file_id: u64,
        file_name: String,
        file_added: i64,
        file: Remote,
        /// The mod's page on the site, if it has one.
        #[serde(default)]
        page: Option<String>,
    },
    /// Imported from a file on disk.
    #[serde(rename_all = "camelCase")]
    Local { original_path: String },
}

/// Which file of a mod on a site it is, and in which state: another state
/// means other contents.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Remote {
    pub id: String,
    pub revision: String,
}

impl ModSource {
    pub fn gamebanana_item(&self) -> Option<(&str, u64)> {
        match self {
            ModSource::GameBanana { model, item_id, .. } => Some((model.as_str(), *item_id)),
            ModSource::Site { .. } | ModSource::Local { .. } => None,
        }
    }

    /// The page it is from, on GameBanana or on a site: a page is one entry
    /// in the library, and its files are the entry's.
    pub fn page(&self) -> Option<(&str, u64)> {
        match self {
            ModSource::GameBanana { model, item_id, .. } => Some((model.as_str(), *item_id)),
            ModSource::Site { site, item_id, .. } => Some((site.as_str(), *item_id)),
            ModSource::Local { .. } => None,
        }
    }

    /// The file of that page: its number, name and date.
    pub fn file(&self) -> Option<(u64, &str, i64)> {
        match self {
            ModSource::GameBanana { file_id, file_name, file_added, .. } | ModSource::Site { file_id, file_name, file_added, .. } => Some((*file_id, file_name.as_str(), *file_added)),
            ModSource::Local { .. } => None,
        }
    }

    pub fn remote(&self) -> Option<&Remote> {
        if let ModSource::Site { file, .. } = self { Some(file) } else { None }
    }

    /// The source repeats the first of a mod's files.
    fn repeat(&mut self, first: &ModFile) {
        match self {
            ModSource::GameBanana { file_id, file_name, file_added, .. } => (*file_id, *file_name, *file_added) = (first.file_id, first.file_name.clone(), first.file_added),
            ModSource::Site { file_id, file_name, file_added, file, .. } => {
                (*file_id, *file_name, *file_added) = (first.file_id, first.file_name.clone(), first.file_added);
                if let Some(remote) = &first.remote {
                    *file = remote.clone();
                }
            }
            ModSource::Local { .. } => {}
        }
    }
}

/// How a mod that was added from a file got its GameBanana page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LinkKind {
    /// Its files are identical to one of the submission's downloads, so the
    /// exact file (and its upload date) is known.
    Identical,
    /// Most packed files match: another version of the same submission.
    OtherVersion,
    /// Linked by the user without a successful comparison.
    Unverified,
}

/// What a selection of files for "Add local mod" holds, read before it is
/// added.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalPreview {
    /// The archive chosen, when it is one: its VPKs are read when it is added.
    pub archive: Option<String>,
    /// Otherwise the VPKs chosen, in order.
    pub parts: Vec<LocalPart>,
    /// A name to start from: the folder's, the archive's or the file's.
    pub name: String,
    /// What the files look like together, and their hero.
    pub kind: Option<ModKind>,
    pub hero: Option<String>,
    /// Font files in the chosen folders.
    pub fonts: Vec<String>,
}

/// One VPK of a selection for "Add local mod" (with its chunk files).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalPart {
    /// Its name in the mod (`Red/pak01_dir.vpk` for one inside a chosen folder).
    pub label: String,
    pub path: String,
    /// How many chunk files come with it.
    pub chunks: usize,
    pub size: u64,
    pub kind: Option<ModKind>,
    pub hero: Option<String>,
    pub entries: Option<usize>,
    /// Why it could not be read.
    pub problem: Option<String>,
}

/// "Add local mod": what to add, and the details to give it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LocalModRequest {
    /// An archive to add (always on its own).
    pub archive: Option<String>,
    /// Or VPKs to add, in this order (the first wins where two change the
    /// same file), each with its name in the mod.
    pub parts: Vec<LocalPartRef>,
    pub name: String,
    /// Shown like a GameBanana category ("Skins", "HUD", ...).
    pub category: Option<String>,
    pub hero: Option<String>,
    /// A cover picture as a `data:image/...` URL, made by the interface.
    pub thumbnail: Option<String>,
    pub description: Option<String>,
    /// Each VPK becomes a mod of its own, named after its file.
    pub separate: bool,
    /// Font files that go with one mod of VPKs.
    pub fonts: Vec<String>,
}

/// "Replace files" on a mod added from files: the new files, given the way
/// "Add local mod" takes them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ReplaceRequest {
    pub id: String,
    pub archive: Option<String>,
    /// In this order: the first wins where two change the same file.
    pub parts: Vec<LocalPartRef>,
    pub fonts: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalPartRef {
    pub label: String,
    pub path: String,
}

/// A VPK in the game's addons folder that DCMM did not put there (placed by
/// hand or by another tool), as shown when reviewing such files.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnmanagedFile {
    /// `pak05_dir.vpk`
    pub name: String,
    /// Where it is, for "Show in folder".
    pub path: String,
    /// Its chunk files (`pak05_000.vpk`, ...), which go with it.
    pub chunks: Vec<String>,
    /// The directory file and its chunks together, in bytes.
    pub size: u64,
    /// Last change, in seconds since 1970 (0 when unknown), like the other
    /// times DCMM keeps.
    pub modified: i64,
    /// What its files look like (skin, HUD, sounds...); `None` when it could
    /// not be read.
    pub kind: Option<ModKind>,
    pub hero: Option<String>,
    /// How many files it holds.
    pub entries: Option<usize>,
    /// Why it could not be read.
    pub problem: Option<String>,
}

/// Rough classification derived from the paths inside the mod's VPKs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum ModKind {
    Skin,
    Sound,
    Hud,
    Map,
    Effects,
    Gameplay,
    #[default]
    Other,
}

/// One `*_dir.vpk` (plus optional numbered chunk files) belonging to a mod.
/// Each enabled unit occupies one `pakNN` slot when deployed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VpkUnit {
    /// Human readable origin, e.g. `Red variant/pak01_dir.vpk`.
    pub label: String,
    /// File name of the directory VPK inside the mod's storage folder.
    pub file: String,
    /// Chunk files (`_000`, `_001`, ...) in order, inside the storage folder.
    #[serde(default)]
    pub chunks: Vec<String>,
    /// Whether this unit is deployed when the mod is enabled.
    pub enabled: bool,
    /// Bytes on disk (directory file + chunks).
    pub size: u64,
    /// Number of files packed inside.
    pub entry_count: u32,
    /// Top-level folder -> number of files (`models`, `sounds`, ...).
    #[serde(default)]
    pub folders: BTreeMap<String, u32>,
    /// The download this VPK came with: the key of one of the mod's
    /// [`ModFile`]s. `None` for a mod added from files on disk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
}

/// One download of a GameBanana page that is part of a mod. Since 0.49.0 a
/// library entry holds every file downloaded from its page (color schemes,
/// optional extras), each with the VPKs it brought and its own update.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModFile {
    /// Names the file inside its mod; its VPKs point at it (`VpkUnit::part`).
    pub key: String,
    /// GameBanana's id of the file; 0 when it is not known (a page linked
    /// by hand).
    pub file_id: u64,
    pub file_name: String,
    /// Upload time of the file (Unix seconds).
    pub file_added: i64,
    /// What the author calls the file ("Winter Frontier color scheme").
    #[serde(default)]
    pub label: Option<String>,
    /// When it was downloaded, or last updated, here.
    #[serde(default)]
    pub installed_at: i64,
    /// A newer upload of this file found by the last update check.
    #[serde(default)]
    pub update: Option<UpdateInfo>,
    /// The GameBanana file whose update the user skipped: it is not offered
    /// again, a newer file is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skipped_update: Option<u64>,
    /// Which file of its site's release it is, for one that is not from
    /// GameBanana.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<Remote>,
}

impl ModFile {
    /// The key a file gets in a mod whose other keys are `taken`: its
    /// GameBanana id, or a made-up one where that is unknown or used.
    pub fn key_for<'a>(file_id: u64, taken: impl IntoIterator<Item = &'a str>) -> String {
        let taken: Vec<&str> = taken.into_iter().collect();
        if file_id != 0 && !taken.contains(&file_id.to_string().as_str()) {
            return file_id.to_string();
        }
        (1..).map(|n| format!("x{n}")).find(|k| !taken.contains(&k.as_str())).unwrap_or_default()
    }
}

/// A newer file found on GameBanana for an installed mod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub file_id: u64,
    pub file_name: String,
    pub file_added: i64,
    pub file_size: u64,
    pub download_url: String,
    #[serde(default)]
    pub version: Option<String>,
    pub checked_at: i64,
    /// GameBanana's MD5 checksum of the file (checked after downloading it).
    #[serde(default)]
    pub md5: Option<String>,
    /// For a mod of another site: the file as that site names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<Remote>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledMod {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub author: Option<String>,
    /// GameBanana category, e.g. `Skins`.
    #[serde(default)]
    pub category: Option<String>,
    /// Hero this mod belongs to (from the GameBanana category, the VPK
    /// contents or set by hand).
    #[serde(default)]
    pub hero: Option<String>,
    #[serde(default)]
    pub kind: ModKind,
    #[serde(default)]
    pub thumbnail: Option<String>,
    #[serde(default)]
    pub images: Vec<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    #[serde(default)]
    pub nsfw: bool,
    pub source: ModSource,
    pub installed_at: i64,
    pub updated_at: i64,
    /// Total bytes on disk.
    pub size: u64,
    pub units: Vec<VpkUnit>,
    /// The archive contained VPKs that replace the same files (color
    /// variants and the like); only the first one was enabled.
    #[serde(default)]
    pub has_variants: bool,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub update: Option<UpdateInfo>,
    /// The user renamed the mod; an update keeps that name.
    #[serde(default)]
    pub name_edited: bool,
    /// The user set (or cleared) the hero by hand; an update keeps that choice.
    #[serde(default)]
    pub hero_edited: bool,
    /// Where the files came from when the mod was added from disk. Kept when
    /// the user links the mod to a GameBanana page, so the link can be undone.
    #[serde(default)]
    pub local_origin: Option<String>,
    /// Set while `source` is a GameBanana page the user attached by hand.
    #[serde(default)]
    pub link_kind: Option<LinkKind>,
    /// The mod was added switched off because Deadlock was running, and is
    /// switched on when the game has been closed. Cleared as soon as the user
    /// switches the mod on or off themselves.
    #[serde(default)]
    pub held: bool,
    /// Before 0.49.0: the GameBanana file whose update the user skipped. Now
    /// kept per file (`ModFile::skipped_update`); read only to carry it over.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skipped_update: Option<u64>,
    /// The downloads of the mod's GameBanana page that it holds, in the
    /// order they arrived. Empty for a mod added from files on disk. The
    /// first one is repeated in `source`, and the first pending update in
    /// `update`, for code that only cares whether there is one.
    #[serde(default)]
    pub files: Vec<ModFile>,
    /// Other mods it needs, by what its page on GameBanana says.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<NeededMod>,
    /// Set for a skin DCMM made from another one by changing its colors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recolored: Option<Recolored>,
    /// Set for a mod DCMM made of pictures the player chose for a hero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pictures: Option<HeroPictures>,
    /// Set for a mod DCMM made of sounds the player chose for a hero.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sounds: Option<HeroSounds>,
    /// Set for a mod DCMM made of colors the player chose for a hero's effects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effects: Option<HeroEffects>,
    /// Fonts that lay beside the VPKs in the download; those in the VPKs are
    /// not listed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fonts: Vec<LooseFont>,
    /// The mod's fonts, also those in its VPKs, are kept out of the game.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fonts_off: bool,
}

/// A font in the folder of a mod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LooseFont {
    pub file: String,
    pub crc: u32,
    pub size: u64,
}

/// The colors a mod made by DCMM gives a hero's abilities and weapon.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeroEffects {
    pub hero: String,
    /// How many of the game's files.
    pub count: usize,
    /// By ability (see `herofx.rs`), so that they can be changed again.
    pub colors: BTreeMap<String, crate::recolor::Recolor>,
}

/// The sounds of a hero a mod made by DCMM replaces.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeroSounds {
    pub hero: String,
    /// How many of the game's sounds.
    pub count: usize,
}

/// The pictures of a hero a mod made by DCMM replaces.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HeroPictures {
    pub hero: String,
    pub kinds: Vec<crate::heropics::Kind>,
}

/// What a skin with other colors, or without some of its parts, was made
/// from, so that it can be changed again. What was changed is a VPK of its own
/// (see [`changes_label`]); its other VPKs are those of the skin it was made
/// from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recolored {
    /// The mod it was made from; `None`: the game's own look of the hero.
    #[serde(default)]
    pub from: Option<String>,
    pub from_name: String,
    /// The model it was done on (`models/heroes_staging/haze/haze.vmdl`).
    pub model: String,
    pub recolor: crate::recolor::Recolor,
    /// The hero's pictures (card, icons) got these colors, too.
    #[serde(default)]
    pub pictures: bool,
    /// The parts of the model that are not shown, by the materials they wear
    /// (`models/heroes_staging/haze/materials/haze_backpack.vmat`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<String>,
}

/// The names of the VPK with what was changed on a skin: its colors, its
/// parts, or both.
const CHANGES_LABELS: [&str; 3] = ["Changed colors.vpk", "Hidden parts.vpk", "Changed colors and parts.vpk"];

pub fn changes_label(colors: bool, parts: bool) -> &'static str {
    CHANGES_LABELS[if !parts { 0 } else if !colors { 1 } else { 2 }]
}

/// The name of the VPK with pictures the player chose.
pub const PICTURES_LABEL: &str = "Hero pictures.vpk";
/// The name of the VPK with sounds the player chose.
pub const SOUNDS_LABEL: &str = "Hero sounds.vpk";
/// The name of the VPK with effects in other colors.
pub const EFFECTS_LABEL: &str = "Effect colors.vpk";

impl InstalledMod {
    /// The number of the VPK with what DCMM changed on the skin.
    pub fn changes_unit(&self) -> Option<usize> {
        self.recolored.as_ref()?;
        self.units.iter().position(|u| CHANGES_LABELS.contains(&u.label.as_str()))
    }

    pub fn enabled_units(&self) -> impl Iterator<Item = (usize, &VpkUnit)> {
        self.units.iter().enumerate().filter(|(_, u)| u.enabled)
    }

    /// Whether the mod is the library's entry of this page ([`ModSource::page`]).
    pub fn is_page(&self, model: &str, item_id: u64) -> bool {
        self.source.page().is_some_and(|(m, i)| item_id != 0 && i == item_id && m.eq_ignore_ascii_case(model))
    }

    /// The file of the mod with this key.
    pub fn file(&self, key: &str) -> Option<&ModFile> {
        self.files.iter().find(|f| f.key == key)
    }

    /// The mod's file with this GameBanana id (never for the unknown id 0).
    pub fn file_by_id(&self, file_id: u64) -> Option<&ModFile> {
        self.files.iter().find(|f| file_id != 0 && f.file_id == file_id)
    }

    /// Positions of the VPKs that came with the file `key`.
    pub fn units_of(&self, key: &str) -> Vec<usize> {
        self.units
            .iter()
            .enumerate()
            .filter(|(_, u)| u.part.as_deref() == Some(key))
            .map(|(i, _)| i)
            .collect()
    }

    /// Brings the mod's files into the shape everything else relies on:
    /// a GameBanana mod has at least one file (made from `source` for a
    /// library written before 0.49.0, with the update and the skipped update
    /// it had), every VPK names its file, a file without VPKs is dropped,
    /// and `source` and `update` repeat the first file and the first pending
    /// update. A mod from disk has no files. Returns whether anything changed.
    pub fn sync_files(&mut self) -> bool {
        let before = (self.files.clone(), self.source.clone(), self.update.clone(), self.skipped_update, self.units.clone());
        match self.source.file() {
            None => {
                self.files.clear();
                for unit in &mut self.units {
                    unit.part = None;
                }
            }
            Some((file_id, file_name, file_added)) => {
                if self.files.is_empty() {
                    self.files.push(ModFile {
                        key: ModFile::key_for(file_id, []),
                        file_id,
                        file_name: file_name.to_string(),
                        file_added,
                        label: None,
                        installed_at: self.updated_at,
                        update: self.update.take(),
                        skipped_update: self.skipped_update.take(),
                        remote: self.source.remote().cloned(),
                    });
                }
                self.skipped_update = None;
                let first = self.files[0].key.clone();
                for unit in &mut self.units {
                    let known = unit.part.as_deref().is_some_and(|k| self.files.iter().any(|f| f.key == k));
                    if !known {
                        unit.part = Some(first.clone());
                    }
                }
                // A file whose VPKs are all gone is no longer part of the mod
                // (the last file stays, so the page is not forgotten).
                let used: Vec<String> = self.units.iter().filter_map(|u| u.part.clone()).collect();
                if self.files.len() > 1 && !used.is_empty() {
                    self.files.retain(|f| used.contains(&f.key));
                }
                self.source.repeat(&self.files[0]);
                self.update = self.files.iter().find_map(|f| f.update.clone());
            }
        }
        before != (self.files.clone(), self.source.clone(), self.update.clone(), self.skipped_update, self.units.clone())
    }

    /// A hero skin: classified as one from its contents, or filed under a
    /// "Skins" category on GameBanana.
    pub fn is_skin(&self) -> bool {
        self.kind == ModKind::Skin
            || self
                .category
                .as_deref()
                .is_some_and(|c| c.to_ascii_lowercase().contains("skin"))
    }
}

/// Another submission on GameBanana that a mod needs, by what its author says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NeededMod {
    pub model: String,
    pub item_id: u64,
    pub name: String,
}

/// Descriptive data supplied when installing a mod.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ModMeta {
    pub name: String,
    pub author: Option<String>,
    pub category: Option<String>,
    pub hero: Option<String>,
    pub thumbnail: Option<String>,
    pub images: Vec<String>,
    pub description: Option<String>,
    pub version: Option<String>,
    pub nsfw: bool,
    pub source: Option<ModSource>,
    /// What the author calls the downloaded file, when `source` is one.
    pub file_label: Option<String>,
    /// What its page says it needs; `None` when nobody looked.
    pub requires: Option<Vec<NeededMod>>,
}

/// How mods are placed into the addons folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum DeployMethod {
    /// Hard link when possible (instant, no extra disk space), copy otherwise.
    #[default]
    Auto,
    /// Always copy.
    Copy,
}

/// When a snapshot of the addons folder is taken by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum AutoSnapshot {
    Never,
    /// Before several mods are updated together.
    #[default]
    Several,
    /// Before every update.
    Always,
}

/// How mature content from GameBanana is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum NsfwMode {
    Hide,
    #[default]
    Blur,
    Show,
}

/// Places Deadlock is kept away from, under a name of the player's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerPreset {
    pub name: String,
    /// Codes of places (`fra`).
    pub blocked: Vec<String>,
}

/// User settings (`settings.json`). Unknown or missing fields fall back to
/// their defaults so old and new versions can share a file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Manually chosen game folder; `None` means auto-detect through Steam.
    pub game_path: Option<String>,
    /// Steam folder chosen by hand, looked at first when the game is
    /// detected; `None` means Steam is found through the registry and the
    /// usual places.
    pub steam_path: Option<String>,
    /// The folder mods, backups and unfinished downloads were moved to.
    /// `None`: DCMM's data folder. Set by moving the files, not by the UI.
    pub files_folder: Option<String>,
    /// Mods whose name says they are NSFW are treated like marked ones.
    pub nsfw_likely: bool,
    /// How strongly hidden pictures are blurred, in pixels.
    pub nsfw_blur: u32,
    /// "Show" and "Hide" on single mods are kept across restarts.
    pub nsfw_remember: bool,
    /// The size everything in the window is drawn at, in percent.
    pub zoom: u32,
    /// How DCMM reaches the internet.
    pub proxy: Proxy,
    /// The name of the GameBanana file server downloads are tried from first
    /// (`filecache39`). Empty: the one GameBanana picks.
    pub file_server: String,
    /// What Deadlock is started with.
    pub launch: crate::launch::LaunchOptions,
    /// What friends see in Discord.
    pub discord: crate::presence::Settings,
    /// The game's top bar writes what it shows into the console log, for the
    /// live view of a match.
    pub live_view: bool,
    /// The keys to the data of matches go to deadlock-api.com.
    pub share_matches: bool,
    /// The lists on DCMM's own server.
    pub commons: crate::commons::Settings,
    /// Messages of DCMM while another window is in front are shown by the
    /// system as well.
    pub notifications: bool,
    /// Choices of places for the Server Picker, saved under a name.
    pub server_presets: Vec<ServerPreset>,
    /// The one line of text versions before 0.52.0 kept instead; taken over
    /// into `launch` when it is read, and never written again.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub launch_options: String,
    /// Apply changes to the addons folder immediately.
    pub auto_apply: bool,
    pub check_updates_on_start: bool,
    /// Mods with a newer file say so on their cards and in the list.
    pub update_badges: bool,
    /// Keep the previous files of a mod when updating it.
    pub backup_before_update: bool,
    /// How many addons snapshots to keep: of the player's own, and of the
    /// ones taken automatically.
    pub max_snapshots: u32,
    pub auto_snapshot: AutoSnapshot,
    /// How many previous versions of a mod are kept.
    pub kept_versions: u32,
    pub deploy_method: DeployMethod,
    pub nsfw_mode: NsfwMode,
    /// Id of the active UI theme.
    pub theme: String,
    /// `error`, `warn`, `info`, `debug` or `trace`.
    pub log_level: String,
    /// Simultaneous downloads (1-4).
    pub concurrent_downloads: u32,
    /// Large files are fetched in several pieces at once, each over a
    /// connection of its own to the same server.
    pub faster_downloads: bool,
    /// The first-run welcome has been dismissed.
    pub onboarded: bool,
    /// Fetch new versions of DCMM in the background and install them at the
    /// next start.
    pub auto_update_app: bool,
    /// Which versions of DCMM are fetched. Every copy starts with all of them.
    pub update_channel: crate::selfupdate::Channel,
    /// While Deadlock is running, add new mods switched off and leave the
    /// game folder alone.
    pub hold_while_game_runs: bool,
    /// Switch the mods that were held back on once Deadlock has been closed.
    pub release_held_mods: bool,
    /// While Deadlock is running, changes are saved in the library but the
    /// game folder is left alone until the game closes: the game keeps its
    /// VPKs open, and a half-done change can break the load order.
    pub wait_while_game_runs: bool,
    /// gameinfo.gi names DCMM's folders only while the game was started from
    /// DCMM: started from Steam, it has no mods.
    pub vanilla_from_steam: bool,
    /// A newly installed mod is switched on. Off: it stays switched off in
    /// the library until the user enables it.
    pub enable_new_mods: bool,
    /// Plugins, small programs by other people, may run in the window.
    pub plugins_on: bool,
    /// DCMM for mods and nothing else: the extras are not in its menu, and
    /// what runs beside the mods pauses.
    pub only_mods: bool,
    /// Extras that somebody put away one by one, by the window's names.
    pub extras_off: Vec<String>,
    /// Skins without a picture get one of their 3D model.
    pub make_covers: bool,
    /// Switching on a skin while another skin for the same hero is on says
    /// what both change, and asks whether to use both or only the new one.
    pub hero_conflict_warning: bool,
    /// A hero may have several skins on: the Hero Skins page switches each
    /// one by itself. On since 0.101.0, under another name in the file: what
    /// older versions wrote there was their "off", not a choice.
    #[serde(rename = "skinsTogether")]
    pub several_skins: bool,
    /// Launching with a map mod switched on asks first.
    pub map_mod_warning: bool,
    /// Say so when a mod that is switched on needs another one that is not.
    pub needs_warning: bool,
    /// Notice when Deadlock crashes soon after its start, and say what
    /// changed since it last ran well.
    pub crash_check: bool,
    /// The Mods Store shows a tab of its own for custom maps.
    pub store_maps_tab: bool,
    /// "Hide outdated mods" in the store leaves out what was not updated
    /// since this day (YYYY-MM-DD): the day of the last big game update.
    pub outdated_before: String,
    /// The Mods Store adds the next mods when its end is reached, in place
    /// of page numbers.
    pub store_scrolling: bool,
    /// The order the Mods Store uses until another one is chosen, and the
    /// one its Reset button goes back to.
    pub store_default_sort: crate::gamebanana::Sort,
    /// Cards show how often a mod was downloaded. GameBanana's lists do not
    /// carry that number, so it is asked for separately.
    pub store_download_counts: bool,
    /// Mods that a game update left out of date are fixed without asking
    /// (unless the user chose their original files).
    pub auto_fix_mods: bool,
    /// Where several mods change the same table of the game (its list of
    /// heroes, say), DCMM puts their changes together.
    pub combine_tables: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            game_path: None,
            steam_path: None,
            files_folder: None,
            nsfw_likely: true,
            nsfw_blur: 18,
            nsfw_remember: true,
            zoom: 100,
            proxy: Proxy::default(),
            file_server: String::new(),
            launch: crate::launch::LaunchOptions::default(),
            discord: Default::default(),
            live_view: false,
            share_matches: false,
            commons: Default::default(),
            notifications: false,
            server_presets: Vec::new(),
            launch_options: String::new(),
            auto_apply: true,
            check_updates_on_start: true,
            update_badges: true,
            backup_before_update: true,
            max_snapshots: 5,
            auto_snapshot: AutoSnapshot::Several,
            kept_versions: 2,
            deploy_method: DeployMethod::Auto,
            nsfw_mode: NsfwMode::Blur,
            theme: "nocturne".into(),
            log_level: "info".into(),
            concurrent_downloads: 2,
            faster_downloads: false,
            onboarded: false,
            auto_update_app: true,
            update_channel: Default::default(),
            hold_while_game_runs: true,
            release_held_mods: true,
            wait_while_game_runs: true,
            vanilla_from_steam: false,
            enable_new_mods: true,
            plugins_on: false,
            only_mods: false,
            extras_off: Vec::new(),
            make_covers: true,
            hero_conflict_warning: true,
            several_skins: true,
            map_mod_warning: true,
            needs_warning: true,
            crash_check: true,
            store_maps_tab: false,
            // The "Paint the Town" update of 16 October 2026.
            outdated_before: "2026-10-16".into(),
            store_scrolling: false,
            store_default_sort: crate::gamebanana::Sort::Default,
            store_download_counts: true,
            auto_fix_mods: false,
            combine_tables: false,
        }
    }
}

/// The smallest and largest size the window's content can be drawn at, in percent.
pub(crate) const ZOOM_MIN: u32 = 70;
pub(crate) const ZOOM_MAX: u32 = 160;

impl Settings {
    /// Clamps values that came from a hand-edited file or the UI.
    pub fn sanitized(mut self) -> Self {
        self.concurrent_downloads = self.concurrent_downloads.clamp(1, 4);
        self.proxy = self.proxy.sanitized();
        self.nsfw_blur = self.nsfw_blur.clamp(4, 32);
        self.zoom = self.zoom.clamp(ZOOM_MIN, ZOOM_MAX);
        self.file_server = self.file_server.trim().to_ascii_lowercase().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(63).collect();
        self.max_snapshots = self.max_snapshots.clamp(1, 50);
        self.kept_versions = self.kept_versions.clamp(1, 20);
        if !matches!(
            self.log_level.as_str(),
            "error" | "warn" | "info" | "debug" | "trace"
        ) {
            self.log_level = "info".into();
        }
        if let Some(path) = &self.game_path {
            if path.trim().is_empty() {
                self.game_path = None;
            }
        }
        if self.steam_path.as_ref().is_some_and(|p| p.trim().is_empty()) {
            self.steam_path = None;
        }
        self.launch.take_over(&std::mem::take(&mut self.launch_options));
        self.launch = self.launch.sanitized();
        self.discord = self.discord.sanitized();
        self.extras_off.retain(|e| !e.is_empty() && e.len() <= 40);
        self.extras_off.sort();
        self.extras_off.dedup();
        self.extras_off.truncate(40);
        self.server_presets.retain_mut(|preset| {
            preset.name = preset.name.trim().chars().take(40).collect();
            preset.blocked.truncate(200);
            !preset.name.is_empty()
        });
        self.server_presets.truncate(20);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::selfupdate::Channel;

    #[test]
    fn settings_tolerate_missing_and_unknown_fields() {
        let s: Settings =
            serde_json::from_str(r#"{"launchOptions":" -novid +fps_max 240 ","somethingNew":1}"#).unwrap();
        let s = s.sanitized();
        assert_eq!(s.launch.line(true), "-novid +fps_max 240", "taken over from the old field");
        // The old field is gone from what is saved; reading it again changes nothing.
        let saved = serde_json::to_string(&s).unwrap();
        assert!(!saved.contains("launchOptions"), "{saved}");
        assert_eq!(serde_json::from_str::<Settings>(&saved).unwrap().sanitized(), s);
        assert!(s.auto_apply);
        assert_eq!(s.theme, "nocturne");
        // Every copy gets every version until its player chooses Stable: new
        // ones, and those from before there were channels.
        assert_eq!(s.update_channel, Channel::Experimental);
        assert_eq!(Settings::default().update_channel, Channel::Experimental);
        assert_eq!(serde_json::from_str::<Settings>(r#"{"updateChannel":"stable"}"#).unwrap().update_channel, Channel::Stable);
        // What older versions saved about a second skin was their default.
        assert!(serde_json::from_str::<Settings>(r#"{"severalSkins":false}"#).unwrap().several_skins);
        assert!(!serde_json::from_str::<Settings>(r#"{"skinsTogether":false}"#).unwrap().several_skins);
    }

    #[test]
    fn settings_are_clamped() {
        let s = Settings {
            concurrent_downloads: 99,
            max_snapshots: 0,
            log_level: "loud".into(),
            game_path: Some("  ".into()),
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(s.concurrent_downloads, 4);
        assert_eq!(s.max_snapshots, 1);
        assert_eq!(s.log_level, "info");
        assert_eq!(s.game_path, None);
        // The zoom stays where the window can still be used, and a settings
        // file from before it existed means the normal size.
        assert_eq!(Settings { zoom: 5, ..Settings::default() }.sanitized().zoom, ZOOM_MIN);
        assert_eq!(Settings { zoom: 4000, ..Settings::default() }.sanitized().zoom, ZOOM_MAX);
        assert_eq!(serde_json::from_str::<Settings>("{}").unwrap().sanitized().zoom, 100);
    }

    #[test]
    fn mod_source_serialises_with_a_type_tag() {
        let src = ModSource::GameBanana {
            model: "Mod".into(),
            item_id: 12,
            file_id: 34,
            file_name: "a.zip".into(),
            file_added: 5,
            profile_url: "https://gamebanana.com/mods/12".into(),
        };
        let json = serde_json::to_value(&src).unwrap();
        assert_eq!(json["type"], "gameBanana");
        assert_eq!(json["itemId"], 12);
        assert_eq!(serde_json::from_value::<ModSource>(json).unwrap(), src);

        let local = serde_json::to_value(ModSource::Local {
            original_path: "x".into(),
        })
        .unwrap();
        assert_eq!(local["type"], "local");
    }
}
