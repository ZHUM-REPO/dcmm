//! Which console commands the installed game knows.
//!
//! DCMM's command library names console variables. Game updates add and
//! remove them, so before the library offers one, DCMM looks for its name in
//! the game's own program files: a name those files do not contain is a
//! command this version of the game ignores.
//!
//! A console name is stored in a program file as plain text between two zero
//! bytes. One pass over each file finds every wanted name. The answer is kept
//! with the files' sizes and dates (`store/console-names.json`) and worked
//! out again only when the game was updated or other names are asked for.
//!
//! Being named in the files is not the same as being allowed: the game may
//! still refuse a command in a match. It is the check that can be made
//! without running the game.

use crate::game::GamePaths;
use crate::util;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::path::Path;

/// The game's program files that register console names, below `game/`.
/// The first two must be readable, or no answer is given.
const MODULES: [&str; 20] = [
    "citadel/bin/win64/client.dll",
    "bin/win64/engine2.dll",
    "citadel/bin/win64/host.dll",
    "bin/win64/animationsystem.dll",
    "bin/win64/filesystem_stdio.dll",
    "bin/win64/inputsystem.dll",
    "bin/win64/localize.dll",
    "bin/win64/materialsystem2.dll",
    "bin/win64/networksystem.dll",
    "bin/win64/panorama.dll",
    "bin/win64/panoramauiclient.dll",
    "bin/win64/particles.dll",
    "bin/win64/rendersystemdx11.dll",
    "bin/win64/rendersystemvulkan.dll",
    "bin/win64/resourcesystem.dll",
    "bin/win64/scenesystem.dll",
    "bin/win64/soundsystem.dll",
    "bin/win64/tier0.dll",
    "bin/win64/vphysics2.dll",
    "bin/win64/worldrenderer.dll",
];
const NEEDED: usize = 2;
/// Names that a line in `gameinfo.gi` does not change, and why. The game's
/// files hold names without such marks, so this is a list of its own, from
/// the public record of what the game's console prints about each setting.
const RULES: &str = include_str!("data/setting-rules.txt");
/// A program file larger than this is not one of the game's.
const MAX_FILE: u64 = 512 * 1024 * 1024;
/// More names than this are not asked about in one go (a performance config
/// can have hundreds).
pub const MAX_NAMES: usize = 4000;
const MAX_NAME: usize = 80;

/// What the installed game knows of the names it was asked about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Known {
    /// `false`: the game's program files could not be read, so nothing is
    /// known and `missing` is empty.
    pub checked: bool,
    /// The game's version (`ClientVersion` in `steam.inf`), if it says.
    pub build: Option<String>,
    /// The date of that version as the game writes it (`Dec 22 2026`).
    pub build_date: Option<String>,
    /// The names the game's files do not contain, in the order asked.
    pub missing: Vec<String>,
    /// Those the game does not take from `gameinfo.gi`: it keeps its own value.
    pub refused: Vec<String>,
    /// Those the game saves with the player's own settings: that value counts.
    pub saved: Vec<String>,
}

/// The names among `names` with a mark in [`RULES`].
fn ruled(names: &[String], mark: &str) -> Vec<String> {
    let marked: HashSet<String> = RULES.lines().filter_map(|line| line.strip_prefix(mark)?.strip_prefix(' ')).map(str::to_ascii_lowercase).collect();
    names.iter().filter(|n| marked.contains(&n.to_ascii_lowercase())).cloned().collect()
}

/// One program file as it was when it was read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Seen {
    file: String,
    size: u64,
    modified: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Cache {
    files: Vec<Seen>,
    /// Every name asked about so far, and the ones of them that were found.
    asked: BTreeSet<String>,
    found: BTreeSet<String>,
}

/// A name that can be a console command: letters, digits, `_`, `.`, `+`, `-`,
/// and `@`, which some of the interface's settings start with.
pub fn is_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_NAME && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'+' | b'-' | b'@'))
}

/// Adds to `found` every wanted name that `bytes` holds as text between two
/// zero bytes (or at the very start or end).
fn scan(bytes: &[u8], wanted: &HashSet<&[u8]>, shortest: usize, longest: usize, found: &mut BTreeSet<String>) {
    for piece in bytes.split(|b| *b == 0) {
        if piece.len() >= shortest && piece.len() <= longest && wanted.contains(piece) {
            // Wanted names are ASCII (see `is_name`).
            found.insert(String::from_utf8_lossy(piece).into_owned());
        }
    }
}

/// `ClientVersion` and `VersionDate` of the game's `steam.inf`.
pub(crate) fn version(citadel: &std::path::Path) -> (Option<String>, Option<String>) {
    let Ok(text) = std::fs::read_to_string(citadel.join("steam.inf")) else {
        return (None, None);
    };
    let field = |key: &str| {
        text.lines()
            .filter_map(|line| line.split_once('='))
            .find(|(k, _)| k.trim() == key)
            .map(|(_, v)| v.trim().chars().filter(|c| !c.is_control()).take(40).collect::<String>())
            .filter(|v| !v.is_empty())
    };
    (field("ClientVersion"), field("VersionDate"))
}

/// The program files that are there, as they are now. `None` if one of the
/// needed ones is missing.
fn modules(game: &GamePaths) -> Option<Vec<Seen>> {
    let base = game.root().join("game");
    let mut seen = Vec::new();
    for (index, file) in MODULES.iter().enumerate() {
        match std::fs::metadata(base.join(file)) {
            Ok(meta) if meta.is_file() && meta.len() <= MAX_FILE => {
                seen.push(Seen { file: (*file).to_string(), size: meta.len(), modified: util::mtime_millis(&meta) });
            }
            _ if index < NEEDED => return None,
            _ => {}
        }
    }
    Some(seen)
}

/// Which of `names` the installed game's program files contain. `cache` is
/// where the last answer is kept. Reads up to a few hundred megabytes the
/// first time after a game update, so call it off the main thread.
pub fn known(game: &GamePaths, cache: &Path, names: &[String]) -> Known {
    let (build, build_date) = version(&game.citadel());
    let (refused, saved) = (ruled(names, "!"), ruled(names, "="));
    let nothing = |build, build_date| Known { checked: false, build, build_date, missing: Vec::new(), refused: refused.clone(), saved: saved.clone() };
    let Some(files) = modules(game) else {
        log::info!("console names: the game's program files were not found, nothing is checked");
        return nothing(build, build_date);
    };
    let asked: Vec<&String> = names.iter().take(MAX_NAMES).collect();
    let answer = |found: &BTreeSet<String>| Known {
        checked: true,
        build: build.clone(),
        build_date: build_date.clone(),
        missing: asked.iter().filter(|n| !found.contains(n.as_str())).map(|n| (*n).clone()).collect(),
        refused: refused.clone(),
        saved: saved.clone(),
    };

    let old: Cache = util::read_json(cache).ok().flatten().unwrap_or_default();
    let same_game = old.files == files;
    if same_game && asked.iter().all(|n| old.asked.contains(n.as_str()) || !is_name(n)) {
        return answer(&old.found);
    }

    // Look for the new names together with the ones asked before, so the
    // next question about either is answered from the cache.
    let mut wanted_names: BTreeSet<String> = asked.iter().filter(|n| is_name(n)).map(|n| (*n).clone()).collect();
    if same_game || old.asked.len() + wanted_names.len() <= MAX_NAMES * 2 {
        wanted_names.extend(old.asked.iter().filter(|n| is_name(n)).cloned());
    }
    let wanted: HashSet<&[u8]> = wanted_names.iter().map(|n| n.as_bytes()).collect();
    let shortest = wanted_names.iter().map(String::len).min().unwrap_or(0);
    let longest = wanted_names.iter().map(String::len).max().unwrap_or(0);
    let started = std::time::Instant::now();
    let base = game.root().join("game");
    let mut found = BTreeSet::new();
    let mut read = 0u64;
    for (index, seen) in files.iter().enumerate() {
        match std::fs::read(base.join(&seen.file)) {
            Ok(bytes) => {
                read += bytes.len() as u64;
                scan(&bytes, &wanted, shortest, longest, &mut found);
            }
            Err(e) if index < NEEDED => {
                log::warn!("console names: {} could not be read ({e}), nothing is checked", seen.file);
                return nothing(build, build_date);
            }
            Err(e) => log::warn!("console names: {} could not be read ({e}), it is left out", seen.file),
        }
    }
    log::info!(
        "console names: looked for {} name(s) in {} program file(s) of game version {} ({} MB, {} ms): {} not found",
        wanted_names.len(),
        files.len(),
        build.as_deref().unwrap_or("unknown"),
        read / (1024 * 1024),
        started.elapsed().as_millis(),
        wanted_names.len() - found.len()
    );
    let fresh = Cache { files, asked: wanted_names, found };
    if let Err(e) = util::write_json(cache, &fresh) {
        log::warn!("console names: the answer could not be kept ({e})");
    }
    answer(&fresh.found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::fake_game;

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_string()).collect()
    }

    /// Writes a program file that holds these names the way the game's do.
    fn module(game: &GamePaths, file: &str, holds: &[&str]) {
        let path = game.root().join("game").join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut bytes = vec![0x4d, 0x5a, 0x90, 0, 3, 0, 0, 0];
        for name in holds {
            bytes.extend_from_slice(b"Some help text.\0\0\0");
            bytes.extend_from_slice(name.as_bytes());
            bytes.push(0);
        }
        std::fs::write(path, bytes).unwrap();
    }

    #[test]
    fn settings_that_gameinfo_does_not_change_are_told_apart() {
        let names = ["r_shadows", "FPS_MAX", "cl_ragdoll_limit", "cl_disable_ragdolls", "my_own"].map(String::from);
        assert_eq!(ruled(&names, "!"), ["r_shadows"]);
        assert_eq!(ruled(&names, "="), ["FPS_MAX", "cl_ragdoll_limit"], "as they were asked, whatever the case");
        // Every line is a comment or a mark and one name, and no name has both.
        let mut seen = HashSet::new();
        for line in RULES.lines().filter(|l| !l.starts_with('#')) {
            let (mark, name) = line.split_once(' ').unwrap();
            assert!(matches!(mark, "!" | "=") && is_name(name), "{line}");
            assert!(seen.insert(name.to_ascii_lowercase()), "{name} twice");
        }
        assert!(seen.len() > 500, "{}", seen.len());
        // Known even where the game's program files cannot be read.
        let tmp = tempfile::tempdir().unwrap();
        let game = crate::testutil::fake_game(tmp.path());
        let answer = known(&game, &tmp.path().join("names.json"), &names);
        assert!(!answer.checked && answer.refused == ["r_shadows"], "{answer:?}");
    }

    #[test]
    fn names_are_found_only_as_whole_texts() {
        let mut found = BTreeSet::new();
        let wanted: HashSet<&[u8]> = [b"fps_max".as_slice(), b"rate", b"sensitivity", b"m_yaw"].into_iter().collect();
        scan(b"fps_max_ui\0x\0fps_max\0\0operate\0rate \0sensitivity_y_scale\0m_yaw", &wanted, 4, 11, &mut found);
        assert_eq!(found.into_iter().collect::<Vec<_>>(), ["fps_max", "m_yaw"], "not as a part of a longer text; the end of the file counts");
        assert!(is_name("cl_hud_telemetry_ping_show") && is_name("+attack") && is_name("r_low_latency"));
        assert!(!is_name("") && !is_name("fps max") && !is_name("a;b") && !is_name(&"x".repeat(81)));
    }

    #[test]
    fn the_installed_game_says_which_names_it_knows() {
        let dir = tempfile::tempdir().unwrap();
        let game = fake_game(&dir.path().join("steam"));
        let cache = dir.path().join("console-names.json");
        let asked = names(&["fps_max", "rate", "snd_gamevolume", "gone_with_an_update", "not a name"]);

        // Without the game's program files nothing is claimed.
        let blind = known(&game, &cache, &asked);
        assert!(!blind.checked && blind.missing.is_empty() && !cache.exists());

        module(&game, "citadel/bin/win64/client.dll", &["fps_max_ui", "citadel_hud_visible"]);
        module(&game, "bin/win64/engine2.dll", &["fps_max", "rate"]);
        module(&game, "bin/win64/soundsystem.dll", &["snd_gamevolume"]);
        std::fs::write(game.citadel().join("steam.inf"), "ClientVersion=6942\r\nServerVersion=6942\r\nVersionDate=Dec 22 2026\r\n").unwrap();
        let first = known(&game, &cache, &asked);
        assert!(first.checked);
        assert_eq!((first.build.as_deref(), first.build_date.as_deref()), (Some("6942"), Some("Dec 22 2026")));
        assert_eq!(first.missing, ["gone_with_an_update", "not a name"]);

        // The same question is answered from what was kept: the files are not read again.
        let mut kept: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&cache).unwrap()).unwrap();
        kept["found"].as_array_mut().unwrap().push("gone_with_an_update".into());
        std::fs::write(&cache, kept.to_string()).unwrap();
        assert_eq!(known(&game, &cache, &asked).missing, ["not a name"], "answered from the kept answer");

        // Another name, or an updated game, is looked up again.
        let more = known(&game, &cache, &names(&["citadel_hud_visible", "gone_with_an_update"]));
        assert_eq!(more.missing, ["gone_with_an_update"]);
        module(&game, "bin/win64/engine2.dll", &["fps_max", "a_new_name_that_makes_the_file_longer"]);
        assert_eq!(known(&game, &cache, &asked).missing, ["rate", "gone_with_an_update", "not a name"], "the update removed rate");

        // A needed file that is gone: no answer rather than a wrong one.
        std::fs::remove_file(game.root().join("game/citadel/bin/win64/client.dll")).unwrap();
        assert!(!known(&game, &cache, &asked).checked);
    }
}
