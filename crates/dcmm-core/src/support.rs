//! A bundle for troubleshooting: what DCMM knows about itself, the library
//! and the game folder, together with its logs, as one zip. It is made to be
//! read before it is sent to anyone: text only (unless the game's crash
//! report is asked for), the home folder's name replaced, and nothing in it
//! that identifies an account.
//!
//! ```text
//! summary.txt        version, game, state of the game folder, settings
//! library.json       mods and their files, without pictures, texts and notes
//! profiles.json      profiles and what is on in each
//! addons.txt         what is in the game's addons folder, and DCMM's record of it
//! gameinfo.gi        the game's file as it is now
//! logs/              the end of each log file
//! state/             DCMM's notes on sessions, a search, the game's version
//! crash/             the game's newest crash report (only when asked for)
//! ```
//!
//! Left out on purpose: the connected Steam account, the proxy's host, user
//! and password, favorites and themes.

use crate::deploy::{self, MANIFEST_NAME};
use crate::error::{Error, IoContext, Result};
use crate::manager::Manager;
use crate::model::InstalledMod;
use crate::util;
use serde::Serialize;
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// How much of the end of a log file goes into the bundle.
const LOG_TAIL: u64 = 4 * 1024 * 1024;
const MAX_LOGS: usize = 6;
/// A crash report larger than this is left out.
pub const MAX_DUMP: u64 = 400 * 1024 * 1024;
/// DCMM's own notes that help with a problem. Nothing else of the store
/// folder is taken: it also holds the connected account.
const STATE_FILES: [&str; 4] = ["sessions.json", "search.json", "game-build.json", "moved-files.json"];

/// One of the game's crash reports.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Dump {
    pub name: String,
    pub modified: i64,
    pub size: u64,
}

/// The crash reports Deadlock has written, the newest first.
pub fn dumps(game_root: &Path) -> (PathBuf, Vec<Dump>) {
    let folder = game_root.join("game").join("bin").join("win64");
    let mut found: Vec<Dump> = fs::read_dir(&folder)
        .map(|read| {
            read.flatten()
                .filter_map(|entry| {
                    let name = entry.file_name().to_string_lossy().into_owned();
                    let meta = entry.metadata().ok()?;
                    (meta.is_file() && name.to_ascii_lowercase().ends_with(".mdmp")).then_some(Dump { name, modified: util::mtime_millis(&meta) / 1000, size: meta.len() })
                })
                .collect()
        })
        .unwrap_or_default();
    found.sort_by(|a, b| b.modified.cmp(&a.modified).then(b.name.cmp(&a.name)));
    (folder, found)
}

/// Replaces the home folder in a text by `~`, however it is written there:
/// as it is, with forward slashes, or escaped as in JSON, in any case.
pub(crate) fn without_home(text: &str, home: Option<&Path>) -> String {
    let Some(home) = home.map(|h| h.display().to_string()).filter(|h| h.trim_matches(['/', '\\']).len() > 2) else {
        return text.to_string();
    };
    let mut out = text.to_string();
    for form in [home.replace('\\', "\\\\"), home.replace('\\', "/"), home] {
        let (lower, needle) = (out.to_ascii_lowercase(), form.to_ascii_lowercase());
        let mut next = String::with_capacity(out.len());
        let mut at = 0;
        while let Some(found) = lower[at..].find(&needle) {
            next.push_str(&out[at..at + found]);
            next.push('~');
            at += found + needle.len();
        }
        next.push_str(&out[at..]);
        out = next;
    }
    out
}

/// What the bundle is made from, besides the library itself.
pub struct Request<'a> {
    pub version: &'a str,
    /// "windows x86_64, portable".
    pub platform: &'a str,
    pub log_dir: &'a Path,
    pub home: Option<&'a Path>,
    /// Also the game's newest crash report.
    pub with_dump: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub name: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bundle {
    pub path: String,
    /// Size of the zip.
    pub bytes: u64,
    pub entries: Vec<Entry>,
    /// A crash report was asked for but is not in the bundle, and why.
    pub dump_note: Option<String>,
}

/// The end of a file as text.
fn tail(path: &Path, most: u64) -> Result<String> {
    let mut file = fs::File::open(path).ctx("open", path)?;
    let len = file.metadata().ctx("inspect", path)?.len();
    if len > most {
        file.seek(SeekFrom::Start(len - most)).ctx("read", path)?;
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ctx("read", path)?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    // A cut usually lands inside a line: start at the next one.
    Ok(if len > most { text.split_once('\n').map(|(_, rest)| rest.to_string()).unwrap_or(text) } else { text })
}

/// A mod as it is listed in the bundle: what it is and which files it has,
/// without its pictures, description and the player's notes.
fn listed(m: &InstalledMod) -> InstalledMod {
    InstalledMod {
        thumbnail: None,
        images: Vec::new(),
        description: None,
        notes: None,
        ..m.clone()
    }
}

impl Manager {
    /// The first file of the bundle: the state in words and numbers.
    fn support_summary(&mut self, request: &Request<'_>) -> String {
        let json = |value: serde_json::Value| serde_json::to_string_pretty(&value).unwrap_or_default();
        let mut settings = serde_json::to_value(&self.settings).unwrap_or_default();
        if let Some(proxy) = settings.get_mut("proxy").and_then(|p| p.as_object_mut()) {
            for key in ["host", "user", "bypass"] {
                if proxy.get(key).and_then(|v| v.as_str()).is_some_and(|v| !v.is_empty()) {
                    proxy.insert(key.into(), "(left out)".into());
                }
            }
        }
        let game = self.game_status();
        let deploy = self.deploy_status();
        let place = self.files_place();
        let on = self.profiles.active().entries.iter().filter(|e| e.enabled).count();
        let missing = self.missing_files();
        let mut out = String::new();
        let mut line = |text: String| {
            out.push_str(&text);
            out.push('\n');
        };
        line("DCMM troubleshooting bundle".into());
        line(format!("Written: {} (local time)", util::local_stamp(util::now_unix())));
        line(format!("DCMM {} on {}", request.version, request.platform));
        line(format!("Data folder: {}", self.paths.root().display()));
        line(format!(
            "Mod files: {} ({}, {})",
            place.folder,
            if place.standard { "the data folder" } else { "chosen by the player" },
            if place.ready { "reachable" } else { "NOT reachable" }
        ));
        line(format!(
            "Library: {} mod(s), {} on in the active profile \"{}\", {} profile(s)",
            self.mods.len(),
            on,
            self.profiles.active().name,
            self.profiles.profiles.len()
        ));
        if !missing.is_empty() {
            line(format!("Files missing for: {}", missing.join(", ")));
        }
        if let Some(search) = &self.search {
            line(format!("A search for a broken mod is going on ({} mod(s), {} answer(s))", search.mods.len(), search.answers.len()));
        }
        line(String::new());
        line(format!("Game:\n{}", json(serde_json::to_value(&game).unwrap_or_default())));
        line(format!("Game folder:\n{}", json(serde_json::to_value(&deploy).unwrap_or_default())));
        line(format!("Settings:\n{}", json(settings)));
        out
    }

    /// What is in the addons folder, and DCMM's record of what it put there.
    fn support_addons(&mut self) -> String {
        let Ok(game) = self.game() else {
            return "Deadlock was not found.\n".into();
        };
        let mut out = String::new();
        for (n, addons) in game.addon_folders().iter().enumerate().filter(|(n, folder)| *n == 0 || folder.is_dir()) {
            if n > 0 {
                out.push('\n');
            }
            out.push_str(&format!("{}\n\n", addons.display()));
            let mut files: Vec<(String, u64, i64)> = fs::read_dir(addons)
                .map(|read| {
                    read.flatten()
                        .filter_map(|e| {
                            let meta = e.metadata().ok()?;
                            Some((e.file_name().to_string_lossy().into_owned(), meta.len(), util::mtime_millis(&meta) / 1000))
                        })
                        .collect()
                })
                .unwrap_or_default();
            files.sort();
            if files.is_empty() {
                out.push_str("(empty, or not there)\n");
            }
            for (name, size, modified) in files {
                out.push_str(&format!("{size:>12}  {}  {name}\n", util::local_stamp(modified)));
            }
            out.push_str("\nDCMM's record:\n");
            out.push_str(&fs::read_to_string(addons.join(MANIFEST_NAME)).unwrap_or_else(|_| "(none)".into()));
            out.push('\n');
            let manifest = deploy::load_manifest(addons);
            let unmanaged = deploy::unmanaged_files(addons, &manifest);
            if !unmanaged.is_empty() {
                out.push_str(&format!("\nNot placed by DCMM: {}\n", unmanaged.join(", ")));
            }
        }
        out
    }

    /// Writes the bundle into `folder` and says what is in it.
    pub fn write_support_bundle(&mut self, folder: &Path, request: &Request<'_>) -> Result<Bundle> {
        if !folder.is_dir() {
            return Err(Error::invalid(format!("{} is not a folder", folder.display())));
        }
        let path = folder.join(format!("dcmm-troubleshooting-{}.zip", util::timestamp_for_filename(util::now_unix())));
        let clean = |text: String| without_home(&text, request.home);
        let mut texts: Vec<(String, String)> = vec![
            ("summary.txt".into(), clean(self.support_summary(request))),
            (
                "library.json".into(),
                clean(serde_json::to_string_pretty(&self.mods.iter().map(listed).collect::<Vec<_>>()).unwrap_or_default()),
            ),
            ("profiles.json".into(), clean(serde_json::to_string_pretty(&self.profiles).unwrap_or_default())),
            ("addons.txt".into(), clean(self.support_addons())),
        ];
        if let Ok(text) = self.game().and_then(|game| fs::read_to_string(game.gameinfo()).ctx("read", game.gameinfo())) {
            texts.push(("gameinfo.gi".into(), text));
        }
        let mut logs: Vec<PathBuf> = fs::read_dir(request.log_dir)
            .map(|read| read.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "log")).collect())
            .unwrap_or_default();
        logs.sort_by_key(|p| std::cmp::Reverse(fs::metadata(p).map(|m| util::mtime_millis(&m)).unwrap_or(0)));
        for log in logs.into_iter().take(MAX_LOGS) {
            match tail(&log, LOG_TAIL) {
                Ok(text) => texts.push((format!("logs/{}", log.file_name().unwrap_or_default().to_string_lossy()), clean(text))),
                Err(e) => log::warn!("a log file is left out of the bundle: {e}"),
            }
        }
        for name in STATE_FILES {
            if let Ok(text) = fs::read_to_string(self.paths.store_dir().join(name)) {
                texts.push((format!("state/{name}"), clean(text)));
            }
        }
        let mut dump_note = None;
        let dump = if request.with_dump {
            match self.game().ok().map(|game| dumps(game.root())) {
                Some((folder, found)) => match found.into_iter().next() {
                    Some(newest) if newest.size <= MAX_DUMP => Some((folder.join(&newest.name), newest)),
                    Some(newest) => {
                        dump_note = Some(format!("{} is too large for the bundle ({})", newest.name, util::human_size(newest.size)));
                        None
                    }
                    None => {
                        dump_note = Some("Deadlock has written no crash report".into());
                        None
                    }
                },
                None => {
                    dump_note = Some("Deadlock was not found".into());
                    None
                }
            }
        } else {
            None
        };

        let write = || -> std::result::Result<Vec<Entry>, String> {
            let file = fs::File::create(&path).map_err(|e| e.to_string())?;
            let mut zip = zip::ZipWriter::new(file);
            let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true);
            let mut entries = Vec::new();
            for (name, text) in &texts {
                zip.start_file(name.as_str(), options).map_err(|e| e.to_string())?;
                zip.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
                entries.push(Entry { name: name.clone(), bytes: text.len() as u64 });
            }
            if let Some((source, newest)) = &dump {
                let name = format!("crash/{}", newest.name);
                zip.start_file(name.as_str(), options).map_err(|e| e.to_string())?;
                let mut from = fs::File::open(source).map_err(|e| format!("{}: {e}", source.display()))?;
                let copied = std::io::copy(&mut from, &mut zip).map_err(|e| e.to_string())?;
                entries.push(Entry { name, bytes: copied });
            }
            zip.finish().map_err(|e| e.to_string())?;
            Ok(entries)
        };
        let entries = write().map_err(|reason| {
            util::discard_file(&path);
            Error::invalid(format!("the bundle could not be written to {}: {reason}", path.display()))
        })?;
        let bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        log::info!("troubleshooting bundle written to {} ({} file(s), {})", path.display(), entries.len(), util::human_size(bytes));
        Ok(Bundle { path: path.display().to_string(), bytes, entries, dump_note })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ModMeta, Settings};
    use crate::proxy::{Proxy, ProxyMode};
    use crate::testutil::{build_vpk, fake_game};

    #[test]
    fn the_home_folder_is_replaced_however_it_is_written() {
        let home = Path::new("C:\\Users\\Zed");
        let text = r#"C:\Users\Zed\AppData c:/users/zed/x "C:\\Users\\Zed\\mods" D:\Users\Zedekiah"#;
        assert_eq!(without_home(text, Some(home)), r#"~\AppData ~/x "~\\mods" D:\Users\Zedekiah"#);
        assert_eq!(without_home("/home/zed/a /home/zed", Some(Path::new("/home/zed"))), "~/a ~");
        assert_eq!(without_home("C:\\x", Some(Path::new("C:\\"))), "C:\\x", "a drive is not a home folder");
        assert_eq!(without_home("abc", None), "abc");
    }

    #[test]
    fn the_bundle_holds_the_state_and_the_logs_but_nothing_private() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("home").join("zed");
        let game = fake_game(&dir.path().join("steam"));
        let data = home.join("dcmm");
        let logs = data.join("logs");
        fs::create_dir_all(&logs).unwrap();
        let mut manager = Manager::open(&data).unwrap();
        let proxy = Proxy { mode: ProxyMode::Own, host: "proxy.secret-host.example".into(), port: 8080, user: "zed-user".into(), ..Proxy::default() };
        manager.update_settings(Settings { game_path: Some(game.root().display().to_string()), proxy, ..Settings::default() }).unwrap();
        manager.set_proxy_password(Some("hunter2".into())).unwrap();
        let vpk = home.join("Downloads").join("One.vpk");
        fs::create_dir_all(vpk.parent().unwrap()).unwrap();
        fs::write(&vpk, build_vpk(&[("a.txt", b"1")])).unwrap();
        let meta = ModMeta { name: "One".into(), description: Some("a long text".into()), thumbnail: Some("data:image/png;base64,AAAA".into()), ..Default::default() };
        let one = manager.install(&vpk, meta, None).unwrap();
        manager.patch_mod(&one.id, crate::manager::ModPatch { notes: Some("my private note".into()), ..Default::default() }).unwrap();
        manager.deploy().unwrap();
        fs::write(logs.join("dcmm.log"), format!("[INFO] data folder: {}\n[INFO] ready\n", data.display())).unwrap();
        fs::write(data.join("store").join("player.json"), r#"{"accountId":123456789}"#).unwrap();
        fs::write(data.join("store").join("sessions.json"), r#"{"last":null}"#).unwrap();
        let dumps_dir = game.root().join("game").join("bin").join("win64");
        fs::create_dir_all(&dumps_dir).unwrap();
        fs::write(dumps_dir.join("deadlock_2026_1223_101500_0_accessviolation.mdmp"), b"MDMP-bytes").unwrap();
        assert_eq!(dumps(game.root()).1.len(), 1);

        let out = dir.path().join("out");
        fs::create_dir_all(&out).unwrap();
        let request = |with_dump| Request { version: "9.9.9", platform: "test", log_dir: &logs, home: Some(&home), with_dump };
        let bundle = manager.write_support_bundle(&out, &request(false)).unwrap();
        let names: Vec<&str> = bundle.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["summary.txt", "library.json", "profiles.json", "addons.txt", "gameinfo.gi", "logs/dcmm.log", "state/sessions.json"]);

        let mut zip = zip::ZipArchive::new(fs::File::open(&bundle.path).unwrap()).unwrap();
        let mut all = String::new();
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i).unwrap();
            let mut text = String::new();
            entry.read_to_string(&mut text).unwrap();
            all.push_str(&text);
        }
        for private in ["hunter2", "secret-host", "zed-user", "123456789", "my private note", "a long text", "base64", home.to_str().unwrap()] {
            assert!(!all.contains(private), "{private} is in the bundle");
        }
        for wanted in ["DCMM 9.9.9 on test", "\"One\"", "pak01_dir.vpk", "[INFO] data folder: ~", "(left out)", "SearchPaths", "One.vpk"] {
            assert!(all.contains(wanted), "{wanted} is missing");
        }

        let with = manager.write_support_bundle(&out, &request(true)).unwrap();
        assert!(with.entries.iter().any(|e| e.name == "crash/deadlock_2026_1223_101500_0_accessviolation.mdmp" && e.bytes == 10));
        assert!(with.dump_note.is_none());
        fs::remove_dir_all(&dumps_dir).unwrap();
        let without = manager.write_support_bundle(&out, &request(true)).unwrap();
        assert_eq!(without.dump_note.as_deref(), Some("Deadlock has written no crash report"));
        assert!(manager.write_support_bundle(&out.join("missing"), &request(false)).is_err());
    }
}
