//! Core logic for Deadlock Custom Mod Manager (DCMM).
//!
//! This crate has no GUI or network dependencies so that everything that
//! touches the game folder can be unit tested:
//!
//! * [`steam`] / [`game`]  - locating Steam and the Deadlock install
//! * [`gameinfo`]          - patching `gameinfo.gi` so the game reads `citadel/addons`
//! * [`vpk`]               - reading the directory of Source 2 `.vpk` files
//! * [`archive`]           - pulling `.vpk` files out of zip / 7z / rar downloads
//! * [`manager`]           - the mod library, profiles, load order and deployment
//! * [`deploy`]            - syncing enabled mods into the addons folder as `pakNN_dir.vpk`
//! * [`gamebanana`], [`deadlock_api`], [`a2s`] - pure parsers for the online services
//! * [`crosshair`], [`autoexec`] - crosshair commands and `autoexec.cfg` editing
//! * [`linking`]           - finding the GameBanana page of a mod that was added from a file
//! * [`selfupdate`]        - the rules for DCMM updating itself (signed version file, pending installer)

pub mod a2s;
mod acts;
pub mod anim;
pub mod archive;
pub mod autoexec;
pub mod backup;
pub mod bc7;
pub mod cloth;
pub mod codes;
pub mod commons;
pub mod community;
pub mod conflicts;
pub mod console;
pub mod covers;
pub mod crosshair;
pub mod deadlock_api;
pub mod deploy;
pub mod error;
pub mod fileservers;
pub mod follow;
pub mod fonts;
pub mod game;
pub mod gamebanana;
pub mod gamecode;
pub mod gamefiles;
pub mod gameinfo;
pub mod gametables;
pub mod ground;
pub mod groups;
pub mod habits;
pub mod health;
pub mod heromodels;
pub mod heroes;
pub mod hero_settings;
pub mod herofx;
pub mod heroplay;
pub mod heropics;
pub mod herosounds;
pub mod hide;
pub mod interchange;
pub mod joining;
pub mod launch;
pub mod linking;
pub mod lineups;
pub mod live;
pub mod logtail;
pub mod manager;
pub mod maps;
pub mod matches;
pub mod material;
pub mod mesh;
pub mod meshopt;
pub mod match_keys;
pub mod model;
pub mod modelfix;
pub mod oldtables;
pub mod moves;
pub mod needs;
pub mod particles;
pub mod paths;
pub mod pattern;
pub mod perf;
pub mod perf_files;
pub mod place;
pub mod player;
pub mod plugins;
pub mod presence;
pub mod preview;
pub mod profiles;
pub mod proxy;
pub mod recolor;
pub mod recolored;
pub mod relays;
pub mod repaint;
pub mod report;
pub mod resource;
pub mod resume;
pub mod reticle;
pub mod revive;
pub mod rig;
pub mod keeping;
pub mod kv3;
pub mod kv3doc;
pub mod kv3text;
pub mod langfile;
pub mod layouts;
pub mod mp3;
pub mod search;
pub mod selfupdate;
pub mod share;
pub mod shuffle;
pub mod sites;
pub mod sounds;
pub mod server_card;
pub mod server_files;
pub mod server_mods;
pub mod sessions;
pub mod steam;
pub mod steamlog;
pub mod steamnet;
pub mod storage;
pub mod support;
pub mod tables;
pub mod texture;
pub mod updates;
pub mod util;
pub mod vdf;
pub mod video;
pub mod vpk;
pub mod wrapped;

#[cfg(test)]
mod manager_tests;
#[cfg(test)]
pub(crate) mod testutil;

pub use error::{Error, Result};
pub use game::GamePaths;
pub use manager::Manager;
pub use paths::AppPaths;

/// Steam application id of Deadlock.
pub const DEADLOCK_APP_ID: u32 = 1_422_450;
/// GameBanana game id of Deadlock.
pub const GAMEBANANA_GAME_ID: u32 = 20_948;
/// The engine only mounts `pak01_dir.vpk` .. `pak99_dir.vpk` from a search path.
pub const MAX_ADDON_SLOTS: usize = 99;

/// How many such folders are used at most.
pub const MAX_ADDON_FOLDERS: usize = 10;
