//! A bundle for troubleshooting: what DCMM knows about itself, the library
//! and the game folder, together with its logs, as one zip. It is made to be
//! read before it is sent to anyone: text only (unless the game's crash
//! report is asked for), the home folder's name replaced, and nothing in it
//! that identifies an account.
//!
//! ```text
//! problem.txt        what went wrong, when it is about a problem (`report.rs`)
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
//!
//! It is also made when the library cannot be had: DCMM did not start, or a
//! job does not end. Then it has the logs and what is known without it.

use crate::deploy::{self, MANIFEST_NAME};
use crate::error::{Error, IoContext, Result};
use crate::manager::Manager;
use crate::model::InstalledMod;
use crate::report::{self, Private, Problem, Short};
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
    let mut found: Vec<Dump> = util::entries(&folder)
        .into_iter()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let meta = entry.metadata().ok()?;
            (meta.is_file() && name.to_ascii_lowercase().ends_with(".mdmp")).then_some(Dump { name, modified: util::mtime_millis(&meta) / 1000, size: meta.len() })
        })
        .collect();
    found.sort_by(|a, b| b.modified.cmp(&a.modified).then(b.name.cmp(&a.name)));
    (folder, found)
}

/// What the bundle is made from, besides the library itself.
pub struct Request<'a> {
    pub version: &'a str,
    /// "windows x86_64, portable".
    pub platform: &'a str,
    /// More about the PC, a line each.
    pub about: &'a [String],
    pub data_dir: &'a Path,
    pub log_dir: &'a Path,
    /// What is replaced in every text.
    pub private: Private,
    /// Also the game's newest crash report.
    pub with_dump: bool,
    /// What the bundle is about, if something went wrong.
    pub problem: Option<&'a Problem>,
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
    /// For a problem: what goes on the page for reports, or into a chat.
    pub short: Option<Short>,
}

impl Bundle {
    /// Whether a file is called what DCMM calls its bundles.
    pub fn is_one(name: &str) -> bool {
        [PLAIN, REPORT].iter().any(|kind| name.starts_with(kind)) && name.ends_with(".zip")
    }
}

/// How the bundles are called: one for looking into, and one about a problem.
const PLAIN: &str = "dcmm-troubleshooting-";
const REPORT: &str = "dcmm-report-";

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
        request.about.iter().for_each(|about| line(about.clone()));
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
            let mut files: Vec<(String, u64, i64)> = util::entries(addons)
                .into_iter()
                .filter_map(|e| {
                    let meta = e.metadata().ok()?;
                    Some((e.file_name().to_string_lossy().into_owned(), meta.len(), util::mtime_millis(&meta) / 1000))
                })
                .collect();
            files.sort();
            if files.is_empty() {
                out.push_str("(empty, or not there)\n");
            }
            for (name, size, modified) in files {
                out.push_str(&format!("{size:>12}  {}  {name}\n", util::local_stamp(modified)));
            }
            out.push_str("\nDCMM's record:\n");
            out.push_str(&util::text_of(&addons.join(MANIFEST_NAME)).unwrap_or_else(|| "(none)".into()));
            out.push('\n');
            let manifest = deploy::load_manifest(addons);
            let unmanaged = deploy::unmanaged_files(addons, &manifest);
            if !unmanaged.is_empty() {
                out.push_str(&format!("\nNot placed by DCMM: {}\n", unmanaged.join(", ")));
            }
        }
        out
    }

    /// The bundle's texts that are about the library and the game.
    fn support_texts(&mut self, request: &Request<'_>) -> Vec<(String, String)> {
        let json = |text: serde_json::Result<String>| text.unwrap_or_else(|e| format!("could not be written down: {e}"));
        let mut texts = vec![
            ("summary.txt".to_string(), self.support_summary(request)),
            ("library.json".into(), json(serde_json::to_string_pretty(&self.mods.iter().map(listed).collect::<Vec<_>>()))),
            ("profiles.json".into(), json(serde_json::to_string_pretty(&self.profiles))),
            ("addons.txt".into(), self.support_addons()),
        ];
        if let Some(text) = self.game().ok().and_then(|game| util::text_of(&game.gameinfo())) {
            texts.push(("gameinfo.gi".into(), text));
        }
        texts
    }
}

/// The game's newest crash report, or why there is none in the bundle.
fn newest_dump(game_root: Option<PathBuf>) -> std::result::Result<(PathBuf, Dump), String> {
    let (folder, found) = game_root.map(|root| dumps(&root)).ok_or("Deadlock was not found")?;
    let newest = found.into_iter().next().ok_or("Deadlock has written no crash report")?;
    if newest.size > MAX_DUMP {
        return Err(format!("{} is too large for the bundle ({})", newest.name, util::human_size(newest.size)));
    }
    Ok((folder.join(&newest.name), newest))
}

/// Writes the bundle into `folder` and says what is in it. `library`: nothing
/// when it cannot be had, and why.
pub fn write(library: std::result::Result<&mut Manager, String>, folder: &Path, request: &Request<'_>) -> Result<Bundle> {
    if !folder.is_dir() {
        return Err(Error::invalid(format!("{} is not a folder", folder.display())));
    }
    let now = util::now_unix();
    let kind = if request.problem.is_some() { REPORT } else { PLAIN };
    let path = folder.join(format!("{kind}{}.zip", util::timestamp_for_filename(now)));
    let mut private = request.private.clone();
    let (mut texts, game_root) = match library {
        Ok(manager) => {
            let proxy = &manager.settings.proxy;
            private = private.hide(&proxy.host, "(proxy)").hide(&proxy.user, "(proxy user)");
            let root = manager.game().ok().map(|game| game.root().to_path_buf());
            (manager.support_texts(request), root)
        }
        Err(why) => {
            let about = request.about.join("\n");
            (vec![("summary.txt".into(), format!("DCMM {} on {}\n{about}\nThe library is not in this bundle: {why}\n", request.version, request.platform))], None)
        }
    };

    let mut logs: Vec<PathBuf> = util::entries(request.log_dir).into_iter().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "log")).collect();
    logs.sort_by_key(|p| std::cmp::Reverse(fs::metadata(p).map_or(0, |m| util::mtime_millis(&m))));
    let mut newest_log = None;
    for log in logs.into_iter().take(MAX_LOGS) {
        match tail(&log, LOG_TAIL) {
            Ok(text) => {
                newest_log.get_or_insert_with(|| text.clone());
                texts.push((format!("logs/{}", log.file_name().unwrap_or_default().to_string_lossy()), text));
            }
            Err(e) => log::warn!("a log file is left out of the bundle: {e}"),
        }
    }
    for name in STATE_FILES {
        if let Some(text) = util::text_of(&request.data_dir.join("store").join(name)) {
            texts.push((format!("state/{name}"), text));
        }
    }
    let about = format!("DCMM {} on {}", request.version, request.platform);
    if let Some(problem) = request.problem {
        let all: Vec<String> = std::iter::once(about.clone()).chain(request.about.iter().cloned()).collect();
        texts.insert(0, ("problem.txt".into(), report::text(problem, &all, newest_log.as_deref().unwrap_or_default(), now)));
    }
    for (_, text) in &mut texts {
        *text = private.clean(text);
    }
    let (dump, dump_note) = match request.with_dump.then(|| newest_dump(game_root)) {
        Some(Ok(dump)) => (Some(dump), None),
        Some(Err(why)) => (None, Some(why)),
        None => (None, None),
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
        Error::invalid(format!("the file could not be written to {}: {reason}", path.display()))
    })?;
    let bytes = fs::metadata(&path).ctx("inspect", &path)?.len();
    log::info!("{} written to {} ({} file(s), {})", if request.problem.is_some() { "a report" } else { "troubleshooting bundle" }, path.display(), entries.len(), util::human_size(bytes));
    let short = request.problem.map(|problem| {
        // The short form is made of what is clean already.
        let error = problem.error.clone().map(|f| report::Fault { message: private.clean(&f.message), ..f });
        let clean = Problem { wrote: private.clean(&problem.wrote), error, ..Problem::default() };
        let pc = request.about.first().map(|line| format!(", {line}")).unwrap_or_default();
        report::short(&clean, &format!("{about}{}", private.clean(&pc)), Some(&path.file_name().unwrap_or_default().to_string_lossy()))
    });
    Ok(Bundle { path: path.display().to_string(), bytes, entries, dump_note, short })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_of_bare(bundle: &Bundle) -> String {
        let mut zip = zip::ZipArchive::new(fs::File::open(&bundle.path).unwrap()).unwrap();
        let mut all = String::new();
        zip.by_name("summary.txt").unwrap().read_to_string(&mut all).unwrap();
        all
    }
    use crate::model::{ModMeta, Settings};
    use crate::proxy::{Proxy, ProxyMode};
    use crate::testutil::{build_vpk, fake_game};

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
        let stamp = util::log_stamp();
        let steam = "C:\\Steam\\userdata\\736054056\\1422450";
        fs::write(
            logs.join("dcmm.log"),
            format!("{stamp}[INFO][dcmm] data folder: {}\n{stamp}[WARN][dcmm] {steam} is full, says Zed Zedson of zed-user at proxy.secret-host.example\n{stamp}[INFO][dcmm] ready\n", data.display()),
        )
        .unwrap();
        fs::write(data.join("store").join("player.json"), r#"{"accountId":123456789}"#).unwrap();
        fs::write(data.join("store").join("sessions.json"), r#"{"last":null}"#).unwrap();
        let dumps_dir = game.root().join("game").join("bin").join("win64");
        fs::create_dir_all(&dumps_dir).unwrap();
        fs::write(dumps_dir.join("deadlock_2026_1223_101500_0_accessviolation.mdmp"), b"MDMP-bytes").unwrap();
        assert_eq!(dumps(game.root()).1.len(), 1);

        let out = dir.path().join("out");
        fs::create_dir_all(&out).unwrap();
        let private = Private::new(Some(&home)).hide("Zed Zedson", "(player)");
        let about = ["Windows 11 (test)".to_string()];
        let request = |with_dump, problem| Request { version: "9.9.9", platform: "test", about: &about, data_dir: &data, log_dir: &logs, private: private.clone(), with_dump, problem };
        let bundle = write(Ok(&mut manager), &out, &request(false, None)).unwrap();
        assert!(bundle.short.is_none() && Bundle::is_one(Path::new(&bundle.path).file_name().unwrap().to_str().unwrap()));
        let names: Vec<&str> = bundle.entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["summary.txt", "library.json", "profiles.json", "addons.txt", "gameinfo.gi", "logs/dcmm.log", "state/sessions.json"]);

        let all_of = |bundle: &Bundle| {
            let mut zip = zip::ZipArchive::new(fs::File::open(&bundle.path).unwrap()).unwrap();
            let mut all = String::new();
            for i in 0..zip.len() {
                zip.by_index(i).unwrap().read_to_string(&mut all).unwrap();
            }
            for private in ["hunter2", "secret-host", "zed-user", "123456789", "736054056", "Zedson", "my private note", "a long text", "base64", home.to_str().unwrap()] {
                assert!(!all.contains(private), "{private} is in the bundle");
            }
            all
        };
        let all = all_of(&bundle);
        for wanted in ["DCMM 9.9.9 on test", "Windows 11 (test)", "\"One\"", "pak01_dir.vpk", "[INFO][dcmm] data folder: ~", "userdata\\(account)\\1422450 is full, says (player) of (proxy user) at (proxy)", "(left out)", "SearchPaths", "One.vpk"] {
            assert!(all.contains(wanted), "{wanted} is missing");
        }

        // About a problem: that comes first, and the short form for the page.
        let error = report::Fault { message: format!("{}\\One.vpk is full, Zed Zedson.", home.display()), code: "io".into(), at: util::now_unix(), page: "Mods Library".into(), detail: String::new() };
        let problem = Problem { wrote: "I, Zed Zedson, added a mod.".into(), error: Some(error), steps: vec!["Signed in as \"Zed Zedson\"".into()], ..Problem::default() };
        let about_it = write(Ok(&mut manager), &out, &request(false, Some(&problem))).unwrap();
        let name = Path::new(&about_it.path).file_name().unwrap().to_str().unwrap().to_string();
        assert!(name.starts_with("dcmm-report-") && Bundle::is_one(&name) && about_it.entries[0].name == "problem.txt" && about_it.entries.len() == names.len() + 1);
        let all = all_of(&about_it);
        for wanted in ["I, (player), added a mod.", "~\\One.vpk is full, (player).", "Signed in as \"(player)\"", "---- What the rest of DCMM wrote then"] {
            assert!(all.contains(wanted), "{wanted} is missing");
        }
        let short = about_it.short.unwrap();
        assert!(short.text.contains("I, (player), added a mod.") && short.text.contains("DCMM 9.9.9 on test, Windows 11 (test)") && short.text.contains(&name));
        assert!(short.link.contains("%28player%29") && !short.link.contains("Zedson") && short.link.contains(&name));

        // The library cannot be had: the logs and the rest are in it all the same.
        let bare = write(Err("DCMM did not start".into()), &out, &request(true, Some(&problem))).unwrap();
        assert_eq!(bare.entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["problem.txt", "summary.txt", "logs/dcmm.log", "state/sessions.json"]);
        assert_eq!(bare.dump_note.as_deref(), Some("Deadlock was not found"));
        assert!(all_of_bare(&bare).contains("The library is not in this bundle: DCMM did not start"));

        let with = write(Ok(&mut manager), &out, &request(true, None)).unwrap();
        assert!(with.entries.iter().any(|e| e.name == "crash/deadlock_2026_1223_101500_0_accessviolation.mdmp" && e.bytes == 10));
        assert!(with.dump_note.is_none());
        fs::remove_dir_all(&dumps_dir).unwrap();
        let without = write(Ok(&mut manager), &out, &request(true, None)).unwrap();
        assert_eq!(without.dump_note.as_deref(), Some("Deadlock has written no crash report"));
        assert!(write(Ok(&mut manager), &out.join("missing"), &request(false, None)).is_err());
    }
}
