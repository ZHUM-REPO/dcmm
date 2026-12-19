//! Data that is persisted to disk and sent to the UI (camelCase JSON).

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
    /// Imported from a file on disk.
    #[serde(rename_all = "camelCase")]
    Local { original_path: String },
}

impl ModSource {
    pub fn gamebanana_item(&self) -> Option<(&str, u64)> {
        match self {
            ModSource::GameBanana { model, item_id, .. } => Some((model.as_str(), *item_id)),
            ModSource::Local { .. } => None,
        }
    }

    pub fn file_id(&self) -> Option<u64> {
        match self {
            ModSource::GameBanana { file_id, .. } => Some(*file_id),
            ModSource::Local { .. } => None,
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
    /// The archive contained VPKs that replace the same files (colour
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
    /// The GameBanana file whose update the user skipped: it is not offered
    /// again, a newer file is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skipped_update: Option<u64>,
}

impl InstalledMod {
    pub fn enabled_units(&self) -> impl Iterator<Item = (usize, &VpkUnit)> {
        self.units.iter().enumerate().filter(|(_, u)| u.enabled)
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

/// How mature content from GameBanana is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum NsfwMode {
    Hide,
    #[default]
    Blur,
    Show,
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
    /// Extra launch arguments, e.g. `-novid -high`.
    pub launch_options: String,
    /// Apply changes to the addons folder immediately.
    pub auto_apply: bool,
    pub check_updates_on_start: bool,
    /// Keep the previous files of a mod when updating it.
    pub backup_before_update: bool,
    /// How many addons snapshots to keep.
    pub max_snapshots: u32,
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
    /// While Deadlock is running, add new mods switched off and leave the
    /// game folder alone.
    pub hold_while_game_runs: bool,
    /// Switch the mods that were held back on once Deadlock has been closed.
    pub release_held_mods: bool,
    /// While Deadlock is running, changes are saved in the library but the
    /// game folder is left alone until the game closes: the game keeps its
    /// VPKs open, and a half-done change can break the load order.
    pub wait_while_game_runs: bool,
    /// A newly installed mod is switched on. Off: it stays switched off in
    /// the library until the user enables it.
    pub enable_new_mods: bool,
    /// Switching on a skin while another skin for the same hero is on asks
    /// whether to swap them or keep both.
    pub hero_conflict_warning: bool,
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
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            game_path: None,
            steam_path: None,
            launch_options: String::new(),
            auto_apply: true,
            check_updates_on_start: true,
            backup_before_update: true,
            max_snapshots: 5,
            deploy_method: DeployMethod::Auto,
            nsfw_mode: NsfwMode::Blur,
            theme: "nocturne".into(),
            log_level: "info".into(),
            concurrent_downloads: 2,
            faster_downloads: false,
            onboarded: false,
            auto_update_app: true,
            hold_while_game_runs: true,
            release_held_mods: true,
            wait_while_game_runs: true,
            enable_new_mods: true,
            hero_conflict_warning: true,
            store_maps_tab: false,
            // The "Paint the Town" update of 16 October 2026.
            outdated_before: "2026-10-16".into(),
            store_scrolling: false,
            store_default_sort: crate::gamebanana::Sort::Default,
            store_download_counts: true,
            auto_fix_mods: false,
        }
    }
}

impl Settings {
    /// Clamps values that came from a hand-edited file or the UI.
    pub fn sanitized(mut self) -> Self {
        self.concurrent_downloads = self.concurrent_downloads.clamp(1, 4);
        self.max_snapshots = self.max_snapshots.clamp(1, 50);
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
        self.launch_options = self.launch_options.trim().to_string();
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_tolerate_missing_and_unknown_fields() {
        let s: Settings =
            serde_json::from_str(r#"{"launchOptions":" -novid ","somethingNew":1}"#).unwrap();
        let s = s.sanitized();
        assert_eq!(s.launch_options, "-novid");
        assert!(s.auto_apply);
        assert_eq!(s.theme, "nocturne");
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
