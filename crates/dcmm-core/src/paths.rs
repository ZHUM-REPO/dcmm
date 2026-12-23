//! Where DCMM keeps its own data (never inside the game folder, except for the
//! deployed `pakNN_dir.vpk` files and their manifest).

use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct AppPaths {
    root: PathBuf,
}

impl AppPaths {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        AppPaths { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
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
        self.root.join("mods")
    }

    pub fn mod_dir(&self, mod_id: &str) -> PathBuf {
        self.mods_dir().join(crate::util::sanitize_file_name(mod_id))
    }

    pub fn downloads_dir(&self) -> PathBuf {
        self.root.join("downloads")
    }

    pub fn tmp_dir(&self) -> PathBuf {
        self.root.join("tmp")
    }

    pub fn backups_dir(&self) -> PathBuf {
        self.root.join("backups")
    }

    pub fn cache_dir(&self) -> PathBuf {
        self.root.join("cache")
    }

    /// Small JSON documents owned by the UI (custom themes, crosshair presets,
    /// favourite servers).
    pub fn store_dir(&self) -> PathBuf {
        self.root.join("store")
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

    /// The VPK of fixes DCMM deploys ahead of every mod.
    pub fn fixes_vpk(&self) -> PathBuf {
        self.root.join("fixes").join("dcmm_fixes.vpk")
    }
}
