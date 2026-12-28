//! Locating Steam and the Deadlock install on Windows and Linux.

use crate::game::GamePaths;
use crate::util;
use crate::vdf;
use crate::DEADLOCK_APP_ID;
use serde::Serialize;
use std::path::{Path, PathBuf};

/// Result of a successful auto-detection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetectedGame {
    pub game: GamePaths,
    /// Steam library that contains the game (has a `steamapps` folder).
    pub library: PathBuf,
    /// Steam root the library was discovered through.
    pub steam_root: PathBuf,
}

/// Whether a folder is a Steam installation (or a copy of one): it has a
/// `steamapps` folder.
pub fn is_steam_root(path: &Path) -> bool {
    path.join("steamapps").is_dir() || path.join("SteamApps").is_dir()
}

/// Finds Deadlock by walking every Steam library we can discover, first those
/// of a Steam folder chosen by hand.
pub fn detect_deadlock_with(custom: Option<&Path>) -> Option<DetectedGame> {
    let mut roots = candidate_steam_roots();
    if let Some(custom) = custom.filter(|p| p.is_dir()) {
        let custom = util::real_path(custom);
        roots.retain(|r| r != &custom);
        roots.insert(0, custom);
    }
    log::debug!("Steam root candidates: {roots:?}");
    let mut found = detect_deadlock_in(&roots);
    if found.is_none() {
        // Last resort. Kept apart because probing every drive can be slow
        // (a disconnected network drive takes seconds to answer).
        let extra = fallback_steam_roots();
        if !extra.is_empty() {
            log::debug!("fallback Steam root candidates: {extra:?}");
            found = detect_deadlock_in(&extra);
        }
    }
    match &found {
        Some(d) => log::info!("Deadlock detected at {}", d.game.root().display()),
        None => log::warn!("Deadlock was not found in any Steam library"),
    }
    found
}

/// Testable core of [`detect_deadlock_with`].
pub(crate) fn detect_deadlock_in(steam_roots: &[PathBuf]) -> Option<DetectedGame> {
    for root in steam_roots {
        for library in library_folders(root) {
            if let Some(game) = deadlock_in_library(&library) {
                return Some(DetectedGame {
                    game,
                    library,
                    steam_root: root.clone(),
                });
            }
        }
    }
    None
}

/// All existing folders that might be a Steam installation, most likely first.
pub fn candidate_steam_roots() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    // The real spelling serves two purposes: the same folder reached through
    // different names (a symlink on Linux, upper and lower case in the Windows
    // registry) is walked only once, and the path shown to the user reads
    // `C:\Program Files (x86)\Steam` instead of the registry's lower case.
    let mut push = |p: PathBuf| {
        if !p.is_dir() {
            return;
        }
        let p = util::real_path(&p);
        if !out.contains(&p) {
            out.push(p);
        }
    };

    #[cfg(windows)]
    {
        for p in windows_registry_roots() {
            push(p);
        }
        for base in ["ProgramFiles(x86)", "ProgramFiles", "ProgramW6432"] {
            if let Some(dir) = std::env::var_os(base) {
                push(PathBuf::from(dir).join("Steam"));
            }
        }
    }

    #[cfg(not(windows))]
    {
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            for rel in [
                ".steam/steam",
                ".steam/root",
                ".local/share/Steam",
                ".var/app/com.valvesoftware.Steam/.local/share/Steam",
                ".var/app/com.valvesoftware.Steam/data/Steam",
                "snap/steam/common/.local/share/Steam",
                "Library/Application Support/Steam",
            ] {
                push(home.join(rel));
            }
        }
    }

    out
}

/// Conventional Steam library folders on every drive (Windows only). Used
/// when Steam's own records (registry, `libraryfolders.vdf`) did not lead to
/// the game, for example after Windows was reinstalled.
pub(crate) fn fallback_steam_roots() -> Vec<PathBuf> {
    #[allow(unused_mut)]
    let mut out: Vec<PathBuf> = Vec::new();
    #[cfg(windows)]
    {
        for letter in b'C'..=b'Z' {
            let drive = format!("{}:\\", letter as char);
            for name in ["SteamLibrary", "Steam", "Games\\Steam", "Games\\SteamLibrary"] {
                let candidate = PathBuf::from(&drive).join(name);
                if candidate.is_dir() {
                    out.push(candidate);
                }
            }
        }
    }
    out
}

#[cfg(windows)]
fn windows_registry_roots() -> Vec<PathBuf> {
    use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
    use winreg::RegKey;

    let mut out = Vec::new();
    let lookups = [
        (HKEY_CURRENT_USER, "Software\\Valve\\Steam", "SteamPath"),
        (
            HKEY_LOCAL_MACHINE,
            "SOFTWARE\\WOW6432Node\\Valve\\Steam",
            "InstallPath",
        ),
        (HKEY_LOCAL_MACHINE, "SOFTWARE\\Valve\\Steam", "InstallPath"),
    ];
    for (hive, key, value) in lookups {
        match RegKey::predef(hive)
            .open_subkey(key)
            .and_then(|k| k.get_value::<String, _>(value))
        {
            Ok(path) if !path.trim().is_empty() => {
                // The registry stores forward slashes for SteamPath.
                out.push(PathBuf::from(path.replace('/', "\\")));
            }
            Ok(_) => {}
            Err(e) => log::debug!("registry lookup {key}\\{value} failed: {e}"),
        }
    }
    out
}

/// Whether a program on this PC takes `steam://` links. Without one, Windows
/// asks which app should open the link and has none to offer. Steam writes
/// this down when it is installed, and again when it is started.
#[cfg(windows)]
pub fn takes_links() -> bool {
    use winreg::{enums::HKEY_CLASSES_ROOT, RegKey};
    let command = RegKey::predef(HKEY_CLASSES_ROOT).open_subkey(r"steam\shell\open\command").and_then(|key| key.get_value::<String, _>(""));
    match command {
        Ok(command) if !command.trim().is_empty() => true,
        Ok(_) => false,
        Err(e) => {
            log::info!("no program takes steam:// links: {e}");
            false
        }
    }
}

/// Elsewhere the system says at once when it has none.
#[cfg(not(windows))]
pub fn takes_links() -> bool {
    true
}

/// Steam libraries known to a Steam root: the root itself plus everything
/// listed in `steamapps/libraryfolders.vdf`.
pub(crate) fn library_folders(steam_root: &Path) -> Vec<PathBuf> {
    let steam_root = util::real_path(steam_root);
    let steam_root = steam_root.as_path();
    let mut libs = vec![steam_root.to_path_buf()];
    for apps in ["steamapps", "SteamApps"] {
        let file = steam_root.join(apps).join("libraryfolders.vdf");
        let Some(text) = util::text_of(&file) else {
            continue;
        };
        match vdf::parse_root(&text) {
            Ok(root) => {
                let Some(folders) = root.get("libraryfolders").and_then(|v| v.as_obj()) else {
                    continue;
                };
                // Libraries that list Deadlock go first.
                let mut with_game = Vec::new();
                let mut others = Vec::new();
                for (_, entry) in folders {
                    let Some(path) = entry.get_str("path") else {
                        continue;
                    };
                    let has_game = entry
                        .get("apps")
                        .map(|apps| apps.get(&DEADLOCK_APP_ID.to_string()).is_some())
                        .unwrap_or(false);
                    let path = util::real_path(Path::new(path));
                    if has_game {
                        with_game.push(path);
                    } else {
                        others.push(path);
                    }
                }
                for p in with_game.into_iter().chain(others) {
                    if !libs.contains(&p) {
                        libs.push(p);
                    }
                }
            }
            Err(e) => log::warn!("could not parse {}: {e}", file.display()),
        }
        break;
    }
    libs
}

/// Looks for Deadlock inside one Steam library.
pub(crate) fn deadlock_in_library(library: &Path) -> Option<GamePaths> {
    for apps in ["steamapps", "SteamApps"] {
        let steamapps = library.join(apps);
        if !steamapps.is_dir() {
            continue;
        }
        let mut install_dirs: Vec<String> = Vec::new();
        let manifest = steamapps.join(format!("appmanifest_{DEADLOCK_APP_ID}.acf"));
        if let Some(text) = util::text_of(&manifest) {
            match vdf::parse_root(&text) {
                Ok(root) => {
                    if let Some(dir) = root
                        .get("AppState")
                        .and_then(|s| s.get_str("installdir"))
                    {
                        install_dirs.push(dir.to_string());
                    }
                }
                Err(e) => log::warn!("could not parse {}: {e}", manifest.display()),
            }
        }
        // Fall back to the well-known folder names.
        for known in ["Deadlock", "Project8Staging"] {
            if !install_dirs.iter().any(|d| d == known) {
                install_dirs.push(known.to_string());
            }
        }
        for dir in install_dirs {
            let candidate = steamapps.join("common").join(dir);
            if let Ok(game) = GamePaths::new(&candidate) {
                // GamePaths::new also walks up; make sure we did not escape.
                if game.root() == candidate {
                    return Some(game);
                }
            }
        }
    }
    None
}

/// What Steam still has to do with the game's files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UpdateState {
    /// Nothing: the game is up to date as far as Steam knows.
    #[default]
    None,
    /// There is an update that has not begun.
    Waiting,
    Running,
    Paused,
}

/// Steam's own record of the installed game (`appmanifest_1422450.acf`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GameManifest {
    pub update: UpdateState,
    /// How far the download is, once Steam has written that down.
    pub percent: Option<u8>,
    /// Steam's number for the installed version.
    pub build: Option<u64>,
}

/// Bits of `StateFlags` that matter here.
mod app_state {
    pub(crate) const UPDATE_REQUIRED: u64 = 2;
    pub(crate) const UPDATE_PAUSED: u64 = 512;
    pub(crate) const UPDATE_STARTED: u64 = 1024;
    /// Running, reconfiguring, validating, adding files, preallocating,
    /// downloading, staging, committing.
    pub(crate) const AT_WORK: u64 = 256 | 65_536 | 131_072 | 262_144 | 524_288 | 1_048_576 | 2_097_152 | 4_194_304;
}

/// Reads the manifest's text; `None` if it is not one.
pub(crate) fn parse_manifest(text: &str) -> Option<GameManifest> {
    let root = vdf::parse_root(text).ok()?;
    let app = root.get("AppState")?;
    let number = |key: &str| app.get_str(key).and_then(|v| v.trim().parse::<u64>().ok());
    let flags = number("StateFlags")?;
    let update = if flags & app_state::UPDATE_PAUSED != 0 {
        UpdateState::Paused
    } else if flags & (app_state::AT_WORK | app_state::UPDATE_STARTED) != 0 {
        UpdateState::Running
    } else if flags & app_state::UPDATE_REQUIRED != 0 {
        UpdateState::Waiting
    } else {
        UpdateState::None
    };
    // Between updates both numbers stay at the size of the last one.
    let percent = match (update, number("BytesDownloaded"), number("BytesToDownload")) {
        (UpdateState::Running | UpdateState::Paused, Some(done), Some(all)) if done > 0 && all > 0 => {
            Some((done.min(all) as f64 / all as f64 * 100.0) as u8)
        }
        _ => None,
    };
    Some(GameManifest {
        update,
        percent,
        build: number("buildid"),
    })
}

/// The manifest of the game in `game`. `None` when its folder is not part of
/// a Steam library (a copy, for example) or the file cannot be read.
pub fn read_manifest(game: &GamePaths) -> Option<GameManifest> {
    // <library>/steamapps/common/Deadlock
    let steamapps = game.root().parent()?.parent()?;
    let file = steamapps.join(format!("appmanifest_{DEADLOCK_APP_ID}.acf"));
    parse_manifest(&util::text_of(&file)?)
}

/// Per-user Steam data folders (`<steam>/userdata/<id>`), newest first.
pub fn userdata_dirs(steam_root: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    for entry in util::entries(&steam_root.join("userdata")) {
        let path = entry.path();
        let numeric = entry.file_name().to_string_lossy().chars().all(|c| c.is_ascii_digit());
        if numeric && path.is_dir() {
            let modified = entry.metadata().and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
            dirs.push((modified, path));
        }
    }
    dirs.sort_by_key(|d| std::cmp::Reverse(d.0));
    dirs.into_iter().map(|(_, p)| p).collect()
}

/// Steam's own program inside its folder, if it is there. Only Windows keeps
/// it in that place; elsewhere the `steam://` links do the work.
pub fn program(steam_root: &Path) -> Option<PathBuf> {
    let exe = steam_root.join("steam.exe");
    (cfg!(windows) && exe.is_file()).then_some(exe)
}

/// What Steam's program is called with to start Deadlock with options. A
/// `steam://run` link that carries options makes Steam ask for confirmation
/// at every start; this does not.
pub fn start_args(options: &[String]) -> Vec<String> {
    let mut args = vec!["-applaunch".to_string(), DEADLOCK_APP_ID.to_string()];
    args.extend(options.iter().cloned());
    args
}

/// Steam URL that starts Deadlock: `steam://run/<appid>` or, with extra
/// launch arguments, `steam://run/<appid>//<args>/`.
pub fn launch_url(args: &str) -> String {
    let args: Vec<&str> = args.split_whitespace().collect();
    if args.is_empty() {
        return format!("steam://run/{DEADLOCK_APP_ID}");
    }
    let encoded = crate::util::percent_encode(&args.join(" "), "+=:,");
    format!("steam://run/{DEADLOCK_APP_ID}//{encoded}/")
}

/// Steam URL that joins a game server (`steam://connect/<host>:<port>[/<password>]`).
/// `host` must come from [`crate::a2s::parse_address`].
pub fn connect_url(host: &str, port: u16, password: Option<&str>) -> String {
    let mut url = format!("steam://connect/{host}:{port}");
    if let Some(password) = password.map(str::trim).filter(|p| !p.is_empty()) {
        url.push('/');
        url.push_str(&crate::util::percent_encode(password, ""));
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use crate::testutil::{fake_game_at, STOCK_GAMEINFO};

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn vdf_path(p: &Path) -> String {
        p.display().to_string().replace('\\', "\\\\")
    }

    #[test]
    fn finds_game_in_secondary_library_via_libraryfolders() {
        let dir = tempfile::tempdir().unwrap();
        let steam = dir.path().join("Steam");
        let lib2 = dir.path().join("SteamLibrary");
        write(
            &steam.join("steamapps/libraryfolders.vdf"),
            &format!(
                "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t\t\"apps\"\n\t\t{{\n\t\t\t\"730\"\t\"1\"\n\t\t}}\n\t}}\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t\t\"apps\"\n\t\t{{\n\t\t\t\"1422450\"\t\"1\"\n\t\t}}\n\t}}\n}}\n",
                vdf_path(&steam),
                vdf_path(&lib2)
            ),
        );
        write(
            &lib2.join("steamapps/appmanifest_1422450.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\t\"1422450\"\n\t\"name\"\t\t\"Deadlock\"\n\t\"installdir\"\t\t\"Deadlock\"\n}\n",
        );
        fake_game_at(&lib2.join("steamapps/common/Deadlock"), STOCK_GAMEINFO);

        let found = detect_deadlock_in(std::slice::from_ref(&steam)).expect("game should be found");
        // GitHub's Windows has a short name (RUNNER~1) in the path of its temp folder.
        let real = |path: &Path| crate::util::real_path(path);
        assert_eq!(found.game.root(), real(&lib2.join("steamapps/common/Deadlock")));
        assert_eq!((real(&found.library), real(&found.steam_root)), (real(&lib2), real(&steam)));
    }

    #[test]
    fn honours_custom_installdir_and_falls_back_to_default_name() {
        let dir = tempfile::tempdir().unwrap();
        let steam = dir.path().join("Steam");
        write(
            &steam.join("steamapps/appmanifest_1422450.acf"),
            "\"AppState\"\n{\n\t\"installdir\"\t\"DeadlockCustom\"\n}\n",
        );
        fake_game_at(&steam.join("steamapps/common/DeadlockCustom"), STOCK_GAMEINFO);
        let found = detect_deadlock_in(std::slice::from_ref(&steam)).unwrap();
        assert!(found.game.root().ends_with("DeadlockCustom"));

        // No manifest at all: the default folder name is still found.
        let steam2 = dir.path().join("Steam2");
        fake_game_at(&steam2.join("steamapps/common/Deadlock"), STOCK_GAMEINFO);
        let found = detect_deadlock_in(&[steam2]).unwrap();
        assert!(found.game.root().ends_with("Deadlock"));
    }

    #[test]
    fn a_steam_folder_chosen_by_hand_is_looked_at_first() {
        let dir = tempfile::tempdir().unwrap();
        let steam = dir.path().join("D-drive").join("Steam");
        fake_game_at(&steam.join("steamapps/common/Deadlock"), STOCK_GAMEINFO);
        assert!(is_steam_root(&steam));
        assert!(!is_steam_root(dir.path()));
        let found = detect_deadlock_with(Some(&steam)).expect("found through the chosen folder");
        assert_eq!(found.steam_root, util::real_path(&steam));
        assert!(found.game.root().ends_with("steamapps/common/Deadlock"));
        // A chosen folder that is gone is simply skipped.
        assert_eq!(detect_deadlock_with(Some(&dir.path().join("gone"))).map(|d| d.steam_root), detect_deadlock_with(None).map(|d| d.steam_root));
    }

    #[test]
    fn the_manifest_says_what_steam_is_doing() {
        let with = |flags: &str, done: &str, all: &str| {
            parse_manifest(&format!(
                "\"AppState\"\n{{\n\t\"appid\"\t\"1422450\"\n\t\"StateFlags\"\t\"{flags}\"\n\t\"buildid\"\t\"27611886\"\n\t\"BytesToDownload\"\t\"{all}\"\n\t\"BytesDownloaded\"\t\"{done}\"\n}}\n"
            ))
            .unwrap()
        };
        // Installed: the numbers are left from the last update.
        assert_eq!(with("4", "940", "940"), GameManifest { update: UpdateState::None, percent: None, build: Some(27_611_886) });
        assert_eq!(with("6", "0", "0").update, UpdateState::Waiting);
        assert_eq!((with("1026", "0", "1000").update, with("1026", "0", "1000").percent), (UpdateState::Running, None));
        assert_eq!(with("1030", "437", "1000").percent, Some(43));
        assert_eq!(with("1048838", "2000", "1000").percent, Some(100), "never more than everything");
        assert_eq!((with("1542", "500", "1000").update, with("1542", "500", "1000").percent), (UpdateState::Paused, Some(50)));
        // The game running (64) is not an update.
        assert_eq!(with("68", "1", "1").update, UpdateState::None);
        assert!(parse_manifest("not a manifest").is_none());
        assert!(parse_manifest("\"AppState\" { \"appid\" \"1\" }").is_none());
    }

    #[test]
    fn returns_none_when_not_installed() {
        let dir = tempfile::tempdir().unwrap();
        let steam = dir.path().join("Steam");
        fs::create_dir_all(steam.join("steamapps/common")).unwrap();
        assert!(detect_deadlock_in(&[steam]).is_none());
        assert!(detect_deadlock_in(&[]).is_none());
    }

    #[test]
    fn lists_numeric_userdata_dirs_only() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("userdata/123456")).unwrap();
        fs::create_dir_all(dir.path().join("userdata/anonymous")).unwrap();
        let dirs = userdata_dirs(dir.path());
        assert_eq!(dirs.len(), 1);
        assert!(dirs[0].ends_with("123456"));
    }

    #[test]
    fn builds_steam_urls() {
        assert_eq!(launch_url(""), "steam://run/1422450");
        assert_eq!(launch_url("  \t "), "steam://run/1422450");
        assert_eq!(
            launch_url("  -novid   +exec practice -w 1920 "),
            "steam://run/1422450//-novid%20+exec%20practice%20-w%201920/"
        );
        assert_eq!(launch_url("\"quoted path\""), "steam://run/1422450//%22quoted%20path%22/");
        assert_eq!(connect_url("203.0.113.9", 27015, None), "steam://connect/203.0.113.9:27015");
        assert_eq!(start_args(&["-novid".into(), "good luck".into()]), ["-applaunch", "1422450", "-novid", "good luck"]);
        assert_eq!(
            connect_url("play.example.com", 27016, Some(" p@ss/word ")),
            "steam://connect/play.example.com:27016/p%40ss%2Fword"
        );
        assert_eq!(connect_url("h", 1, Some("  ")), "steam://connect/h:1");
    }
}
