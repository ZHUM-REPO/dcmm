//! Where DCMM keeps its own data (never inside the game folder, except for the
//! deployed `pakNN_dir.vpk` files and their manifest).

use std::path::{Path, PathBuf};

/// Marks a folder outside the data folder as the one DCMM keeps its big
/// files in. Without it the folder is not used: another drive can have got
/// the letter of the one that was unplugged.
pub const FILES_MARKER: &str = "dcmm-files.json";

#[derive(Debug, Clone)]
pub struct AppPaths {
    /// Settings, library list, profiles, caches.
    root: PathBuf,
    /// The big files: mods, backups, unfinished downloads. The data folder
    /// itself unless the player moved them.
    files: PathBuf,
}

impl AppPaths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        AppPaths { files: root.clone(), root }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The folder with the mods, backups and unfinished downloads.
    pub fn files(&self) -> &Path {
        &self.files
    }

    pub fn set_files(&mut self, folder: Option<&Path>) {
        self.files = folder.unwrap_or(&self.root).to_path_buf();
    }

    /// The big files are in DCMM's own data folder.
    pub fn files_at_home(&self) -> bool {
        self.files == self.root
    }

    /// Whether the folder with the big files is there. One the player moved
    /// them to can be on a drive that is not connected.
    pub fn files_ready(&self) -> bool {
        self.files_at_home() || self.files.join(FILES_MARKER).is_file()
    }

    pub fn settings_file(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    pub fn library_file(&self) -> PathBuf {
        self.root.join("library.json")
    }

    pub fn profiles_file(&self) -> PathBuf {
        self.root.join("profiles.json")
    }

    /// One sub-folder per installed mod, holding its `.vpk` files.
    pub fn mods_dir(&self) -> PathBuf {
        self.files.join("mods")
    }

    pub fn mod_dir(&self, mod_id: &str) -> PathBuf {
        self.mods_dir().join(crate::util::sanitize_file_name(mod_id))
    }

    pub fn downloads_dir(&self) -> PathBuf {
        self.files.join("downloads")
    }

    /// Next to the mods, so that an unpacked mod is only renamed into place.
    pub fn tmp_dir(&self) -> PathBuf {
        self.files.join("tmp")
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.files.join("backups")
    }

    /// The password of the player's proxy. Never exported or put into a
    /// bundle.
    pub fn secrets_file(&self) -> PathBuf {
        self.root.join("secrets.json")
    }

    /// Folders that still have to be deleted after the files were moved.
    /// There while the big files are being moved.
    pub fn moving_file(&self) -> PathBuf {
        self.store_dir().join("moving-files.json")
    }

    pub fn cleanup_file(&self) -> PathBuf {
        self.store_dir().join("moved-files.json")
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.root.join("cache")
    }

    /// Small JSON documents owned by the UI (custom themes, crosshair presets,
    /// favourite servers).
    pub fn store_dir(&self) -> PathBuf {
        self.root.join("store")
    }

    /// What was said in the lists on DCMM's server, and the secret of its
    /// marks ([`crate::commons`]).
    pub fn commons_file(&self) -> PathBuf {
        self.root.join("commons.json")
    }

    /// The mod sites somebody added, and what they list ([`crate::sites`]).
    pub fn sites_dir(&self) -> PathBuf {
        self.root.join("sites")
    }

    /// The plugins somebody added ([`crate::plugins`]).
    pub fn plugins_dir(&self) -> PathBuf {
        self.root.join("plugins")
    }

    /// A search for a broken mod that is going on.
    pub fn search_file(&self) -> PathBuf {
        self.store_dir().join("search.json")
    }

    /// The user's choices about fixing outdated mods, and what the fixes VPK
    /// was built from.
    pub fn fixes_file(&self) -> PathBuf {
        self.root.join("fixes.json")
    }

    /// What was found out about the mods' files ([`crate::health`]).
    pub fn health_file(&self) -> PathBuf {
        self.cache_dir().join("health.json")
    }

    /// The game's tables as DCMM last saw them, and how they changed.
    pub fn tables_dir(&self) -> PathBuf {
        self.root.join("tables")
    }

    /// The VPK of fixes DCMM deploys ahead of every mod.
    pub fn fixes_vpk(&self) -> PathBuf {
        self.root.join("fixes").join("dcmm_fixes.vpk")
    }

    /// Where the VPK for the live view of a match is made. Its name says what
    /// it was made of.
    pub fn live_dir(&self) -> PathBuf {
        self.root.join("live")
    }
}
