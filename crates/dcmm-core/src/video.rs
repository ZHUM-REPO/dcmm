//! Deadlock's video settings, as a part of performance configs.
//!
//! The game keeps them in `video.txt`: lines such as
//! `"setting.r_citadel_shadow_quality"  "3"` below a header that names the
//! graphics card. Since the update of 29 September 2026 it reads the copy in
//! the Steam account's folder; the one in its own folder counts only until
//! that exists. The game writes the file anew when a setting is changed in
//! its menu and keeps no comments, so what DCMM wrote is remembered next to
//! it: for every setting the value it had before. Taking a config out gives
//! those back, except where the player has chosen something else since.

use crate::error::{Error, IoContext, Result};
use crate::game::GamePaths;
use crate::perf::{is_name, is_value, Setting};
use crate::{player, steam, util, DEADLOCK_APP_ID};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// In front of every setting's name in the file.
const PREFIX: &str = "setting.";

/// Settings that describe the screen, the window and the graphics card of
/// the PC the file is from. They are never taken over from another one.
const OF_THE_PC: [&str; 18] = [
    "aspectratiomode",
    "coop_fullscreen",
    "cpu_level",
    "defaultres",
    "defaultresheight",
    "fullscreen",
    "fullscreen_min_on_focus_loss",
    "gpu_level",
    "gpu_mem_level",
    "high_dpi",
    "knowndevice",
    "mem_level",
    "monitor_index",
    "nowindowborder",
    "recommendedheight",
    "refreshrate_denominator",
    "refreshrate_numerator",
    "useadvanced",
];

/// The switch "Advanced settings" of the game's menu. While it is off, the
/// game puts the values of its quality preset back at every start.
const ADVANCED: &str = "useadvanced";

/// What has to stand in the file for these settings to count.
fn needed(wanted: &[Setting]) -> Vec<Setting> {
    let switch = (!wanted.is_empty()).then(|| Setting { name: ADVANCED.into(), value: "1".into(), more: Vec::new() });
    switch.into_iter().chain(wanted.iter().cloned()).collect()
}

/// The name can stand in the file and is about the picture, not the PC.
pub(crate) fn is_shared(name: &str) -> bool {
    !OF_THE_PC.iter().any(|o| o.eq_ignore_ascii_case(name))
}

/// Two values that mean the same to the game: `0.5` and `0.500000`, `1` and
/// `true`.
pub fn same(a: &str, b: &str) -> bool {
    let plain = |v: &str| match v.trim().to_ascii_lowercase().as_str() {
        "true" => "1".to_string(),
        "false" => "0".to_string(),
        other => other.to_string(),
    };
    let (a, b) = (plain(a), plain(b));
    a == b || matches!((a.parse::<f64>(), b.parse::<f64>()), (Ok(x), Ok(y)) if (x - y).abs() < 1e-6)
}

// ---------------------------------------------------------------------------
// The file
// ---------------------------------------------------------------------------

/// The `video.txt` the game reads, if it has written one.
pub fn locate(game: &GamePaths, steam_root: Option<&Path>) -> Option<PathBuf> {
    let account = steam_root.and_then(|root| {
        let used = player::local_accounts(root).first().map(|a| root.join("userdata").join(a.account_id.to_string()));
        used.or_else(|| steam::userdata_dirs(root).into_iter().next())
    });
    let of_account = account.map(|dir| dir.join(DEADLOCK_APP_ID.to_string()).join("local").join("cfg").join("video.txt"));
    of_account.into_iter().chain([game.citadel().join("cfg").join("video.txt")]).find(|p| p.is_file())
}

/// A word of a line: its text and where that stands, without the quotes.
struct Word<'a> {
    text: &'a str,
    start: usize,
}

/// The words of a line, up to a comment.
fn words(line: &str) -> Vec<Word<'_>> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(c) = line[at..].chars().next() {
        if c == '"' {
            let start = at + 1;
            let end = line[start..].find('"').map_or(line.len(), |n| start + n);
            out.push(Word { text: &line[start..end], start });
            at = (end + 1).min(line.len());
        } else if c.is_whitespace() {
            at += c.len_utf8();
        } else if line[at..].starts_with("//") {
            break;
        } else {
            let end = line[at..].find(|c: char| c.is_whitespace() || c == '"').map_or(line.len(), |n| at + n);
            out.push(Word { text: &line[at..end], start: at });
            at = end;
        }
    }
    out
}

/// The setting on a line: its name without the prefix, and its value.
fn setting_on(line: &str) -> Option<(&str, Word<'_>)> {
    let mut words = words(line).into_iter();
    let (name, value) = (words.next()?, words.next()?);
    let bare = name.text.get(..PREFIX.len()).filter(|p| p.eq_ignore_ascii_case(PREFIX)).map(|_| &name.text[PREFIX.len()..])?;
    (!bare.is_empty()).then_some((bare, value))
}

/// Every setting of the file; the last one of a name counts.
pub fn settings(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        if let Some((name, value)) = setting_on(line) {
            out.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
            out.push((name.to_string(), value.text.to_string()));
        }
    }
    out
}

pub(crate) fn value_of<'a>(settings: &'a [(String, String)], name: &str) -> Option<&'a str> {
    settings.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
}

/// The file with some settings changed, added (`Some`) or taken out (`None`).
/// Every other byte stays.
fn edit(text: &str, changes: &[(String, Option<String>)]) -> Result<String> {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let wanted = |name: &str| changes.iter().rev().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_deref());
    let mut out = String::with_capacity(text.len() + 256);
    let mut close = None;
    for line in text.split_inclusive('\n') {
        if line.trim() == "}" {
            close = Some(out.len());
        }
        match setting_on(line) {
            Some((name, value)) => match wanted(name) {
                None => out.push_str(line),
                Some(None) => {}
                Some(Some(new)) => {
                    out.push_str(&line[..value.start]);
                    out.push_str(new);
                    out.push_str(&line[value.start + value.text.len()..]);
                }
            },
            None => out.push_str(line),
        }
    }
    let have = settings(text);
    let new: String = changes
        .iter()
        .filter_map(|(name, value)| Some((name, value.as_ref()?)))
        .filter(|(name, _)| value_of(&have, name).is_none())
        .map(|(name, value)| format!("\t\"{PREFIX}{name}\"\t\t\"{value}\"{eol}"))
        .collect();
    if !new.is_empty() {
        let at = close.ok_or_else(|| Error::invalid("video.txt is not as Deadlock writes it: its closing bracket is missing. Change any video setting in the game and it is written anew."))?;
        out.insert_str(at, &new);
    }
    // Nothing is written that does not read back as meant.
    let now = settings(&out);
    let good = changes.iter().all(|(name, _)| value_of(&now, name) == wanted(name).flatten()) && have.iter().all(|(name, value)| wanted(name).is_some() || value_of(&now, name) == Some(value));
    good.then_some(out).ok_or_else(|| Error::invalid("Internal check failed after editing video.txt; the file was left untouched."))
}

// ---------------------------------------------------------------------------
// In what players share
// ---------------------------------------------------------------------------

/// The video settings of a shared text.
#[derive(Debug, Default, PartialEq)]
pub struct Shared {
    pub settings: Vec<Setting>,
    /// Lines that are about the PC they come from.
    pub of_the_pc: Vec<String>,
    /// The text without them.
    pub rest: String,
}

/// Takes the video settings out of a text: a whole `video.txt`, a part of
/// one (authors share them without the first lines), or one that stands
/// below a `ConVars` block, as [`crate::perf::export`] writes it.
pub fn take(text: &str) -> Shared {
    let mut found = Shared::default();
    // How deep inside the block of a video.txt the line is.
    let mut depth: Option<usize> = None;
    let mut any = false;
    for line in text.split_inclusive('\n') {
        let parts = words(line);
        let first = parts.first().map_or("", |w| w.text);
        if let Some((name, value)) = setting_on(line) {
            any = true;
            if !is_shared(name) {
                found.of_the_pc.push(format!("{name} {}", value.text));
            } else if is_name(name) && is_value(value.text) {
                found.settings.retain(|s| !s.name.eq_ignore_ascii_case(name));
                found.settings.push(Setting { name: name.to_string(), value: value.text.to_string(), more: Vec::new() });
            }
            continue;
        }
        if depth.is_none() && first.eq_ignore_ascii_case("video.cfg") {
            any = true;
            depth = Some(usize::from(parts.iter().any(|w| w.text == "{")));
            continue;
        }
        if let Some(d) = depth {
            match first {
                "{" => depth = Some(d + 1),
                "}" => depth = (d > 1).then(|| d - 1),
                // Version, VendorID, DeviceID, Autoconfig.
                _ => {}
            }
            continue;
        }
        found.rest.push_str(line);
    }
    // Of a video.txt without its first lines only a bracket is left.
    if any && found.rest.lines().all(|l| words(l).iter().all(|w| w.text == "{" || w.text == "}")) {
        found.rest.clear();
    }
    found
}

/// Settings as a `video.txt` block somebody else can paste.
pub fn export<'a>(settings: impl Iterator<Item = &'a Setting>) -> String {
    let lines: String = settings.map(|s| format!("\t\"{PREFIX}{}\"\t\t\"{}\"\n", s.name, s.value)).collect();
    if lines.is_empty() { lines } else { format!("\"video.cfg\"\n{{\n{lines}}}\n") }
}

// ---------------------------------------------------------------------------
// What DCMM wrote
// ---------------------------------------------------------------------------

/// A setting DCMM wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Written {
    name: String,
    value: String,
    /// What it was before; `None`: the file did not have it.
    before: Option<String>,
    /// The player keeps what they chose in the game since.
    #[serde(default)]
    kept: bool,
}

/// Kept in `store/video.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Record {
    /// The file they were written to.
    path: Option<PathBuf>,
    written: Vec<Written>,
    saved: Option<Saved>,
}

/// The player's file as it was before the first setting was written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Saved {
    path: PathBuf,
    copy: PathBuf,
    at: i64,
}

/// A setting that has another value in the game's file than DCMM wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Changed {
    pub name: String,
    pub ours: String,
    pub now: Option<String>,
}

/// How the video settings of the config in use stand.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoView {
    /// Deadlock has written its file, so settings can go in.
    pub file: bool,
    /// Settings that are in it as the config has them.
    pub written: usize,
    /// Settings that wait to be written (or taken back).
    pub waiting: bool,
    /// Settings the player changed in the game since.
    pub changed: Vec<Changed>,
    /// When the copy of the player's own file was made.
    pub saved_at: Option<i64>,
    /// Why the file could not be read or written.
    pub problem: Option<String>,
}

type Edits = Vec<(String, Option<String>)>;

/// What has to change in a file with these settings so that it has the
/// wanted ones, and what is ours in it then.
fn plan(have: &[(String, String)], ours: &[Written], wanted: &[Setting]) -> (Edits, Vec<Written>) {
    let mut edits = Edits::new();
    let mut now = Vec::new();
    for (n, setting) in wanted.iter().enumerate() {
        if wanted[n + 1..].iter().any(|s| s.name.eq_ignore_ascii_case(&setting.name)) {
            continue; // the last one of a name counts
        }
        let current = value_of(have, &setting.name);
        let old = ours.iter().find(|w| w.name.eq_ignore_ascii_case(&setting.name));
        if let Some(old) = old.filter(|o| same(&o.value, &setting.value) && !current.is_some_and(|c| same(c, &o.value))) {
            // Chosen in the game since it was written: the player's.
            now.push(old.clone());
            continue;
        }
        now.push(Written { name: setting.name.clone(), value: setting.value.clone(), before: old.map_or_else(|| current.map(str::to_string), |o| o.before.clone()), kept: false });
        if !current.is_some_and(|c| same(c, &setting.value)) {
            edits.push((setting.name.clone(), Some(setting.value.clone())));
        }
    }
    for old in ours.iter().filter(|o| !wanted.iter().any(|s| s.name.eq_ignore_ascii_case(&o.name))) {
        if value_of(have, &old.name).is_some_and(|c| same(c, &old.value)) && old.before.as_deref() != value_of(have, &old.name) {
            edits.push((old.name.clone(), old.before.clone()));
        }
    }
    (edits, now)
}

/// Some guides tell players to write-protect the file so that the game
/// leaves it alone.
const LOCKED: &str = "video.txt is write-protected, so its settings cannot be changed. Take \"Read-only\" off in the file's properties and try again.";

fn is_locked(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.permissions().readonly())
}

fn read_file(path: &Path) -> Result<String> {
    String::from_utf8(fs::read(path).ctx("read", path)?).map_err(|_| Error::invalid("video.txt is not a text file."))
}

fn write_file(path: &Path, before: &str, after: &str) -> Result<()> {
    if is_locked(path) {
        return Err(Error::invalid(LOCKED));
    }
    if read_file(path)? != before {
        return Err(Error::invalid("video.txt was changed by another program just now. Try again."));
    }
    util::atomic_write(path, after.as_bytes())
}

/// The part that lives next to DCMM's data: the record and the copies.
pub(crate) struct Keeper {
    /// `store/video.json`
    pub record: PathBuf,
    /// Where copies of the player's file go.
    pub copies: PathBuf,
}

/// How many copies of the player's file are kept.
const COPIES: usize = 5;

impl Keeper {
    fn load(&self) -> Record {
        util::read_json(&self.record)
            .unwrap_or_else(|e| {
                log::warn!("the record of video settings could not be read: {e}");
                None
            })
            .unwrap_or_default()
    }

    fn save(&self, record: &Record) -> Result<()> {
        util::write_json(&self.record, record)
    }

    /// What DCMM wrote, as text to compare two starts of the game by.
    pub fn lines(&self) -> String {
        self.load().written.iter().map(|w| format!("{}={}\n", w.name, w.value)).collect()
    }

    /// How the wanted settings stand in the game's file.
    pub fn view(&self, file: Option<&Path>, wanted: &[Setting]) -> VideoView {
        let wanted = &needed(wanted)[..];
        let record = self.load();
        let mut view = VideoView { file: file.is_some(), saved_at: record.saved.as_ref().filter(|s| s.copy.is_file()).map(|s| s.at), ..VideoView::default() };
        let Some(path) = file else {
            view.waiting = !wanted.is_empty();
            return view;
        };
        let have = match read_file(path) {
            Ok(text) => settings(&text),
            Err(e) => {
                log::warn!("video.txt could not be read: {e}");
                return VideoView { problem: Some(e.to_string()), waiting: !wanted.is_empty(), ..view };
            }
        };
        let elsewhere = record.path.as_deref().is_some_and(|p| p != path);
        let ours = if elsewhere { &[][..] } else { &record.written[..] };
        let (edits, now) = plan(&have, ours, wanted);
        view.waiting = !edits.is_empty() || (elsewhere && !record.written.is_empty());
        if view.waiting && is_locked(path) {
            view.problem = Some(LOCKED.into());
        }
        for w in &now {
            let current = value_of(&have, &w.name);
            if current.is_some_and(|c| same(c, &w.value)) {
                view.written += usize::from(w.name != ADVANCED);
            } else if !w.kept && !edits.iter().any(|(n, _)| n.eq_ignore_ascii_case(&w.name)) {
                view.changed.push(Changed { name: w.name.clone(), ours: w.value.clone(), now: current.map(str::to_string) });
            }
        }
        view
    }

    /// Brings the game's file in line with the wanted settings: writes them,
    /// and gives back what a config before had changed. `true` when a file
    /// was changed. Not while Deadlock runs.
    pub fn sync(&self, file: Option<&Path>, wanted: &[Setting]) -> Result<bool> {
        let wanted = &needed(wanted)[..];
        let mut record = self.load();
        let old = record.clone();
        let mut changed = false;
        // The game reads another file now: the old one gets its values back.
        if let Some(before) = record.path.clone().filter(|p| Some(p.as_path()) != file) {
            if before.is_file() && !record.written.is_empty() {
                let text = read_file(&before)?;
                let (edits, _) = plan(&settings(&text), &record.written, &[]);
                if !edits.is_empty() {
                    write_file(&before, &text, &edit(&text, &edits)?)?;
                    log::info!("video settings: {} value(s) given back in {}, which the game no longer reads", edits.len(), before.display());
                    changed = true;
                }
            }
            // The game copies the old file into the new one, with our values:
            // those keep what they were before. Others are the new file's own.
            let have = file.map(read_file).transpose()?.map(|t| settings(&t)).unwrap_or_default();
            record.written.retain(|w| value_of(&have, &w.name).is_some_and(|c| same(c, &w.value)));
            record.path = file.map(Path::to_path_buf);
        }
        let Some(path) = file else {
            if record != old {
                self.save(&record)?;
            }
            return Ok(changed);
        };
        if wanted.is_empty() && record.written.is_empty() {
            if record != old {
                self.save(&record)?;
            }
            return Ok(changed);
        }
        let text = read_file(path)?;
        let have = settings(&text);
        let off = !value_of(&have, ADVANCED).is_some_and(|v| same(v, "1"));
        if off && !wanted.is_empty() && !record.written.iter().any(|w| w.name == ADVANCED) {
            // Written by DCMM before 0.117.0, without the switch: where the
            // file has another value now, the game put its preset's there.
            for w in record.written.iter_mut().filter(|w| !w.kept) {
                w.value = value_of(&have, &w.name).unwrap_or_default().to_string();
            }
        }
        let (edits, now) = plan(&have, &record.written, wanted);
        if !edits.is_empty() {
            let after = edit(&text, &edits)?;
            if record.written.is_empty() {
                record.saved = Some(self.copy(path, &text)?);
            }
            write_file(path, &text, &after)?;
            log::info!("video settings: {} value(s) changed in {}: {}", edits.len(), path.display(), edits.iter().take(12).map(|(n, v)| format!("{n}={}", v.as_deref().unwrap_or("-"))).collect::<Vec<_>>().join(", "));
            changed = true;
        }
        record.path = Some(path.to_path_buf());
        record.written = now;
        if record != old {
            self.save(&record)?;
        }
        Ok(changed)
    }

    /// Keeps the file as it is before DCMM's first setting goes in.
    fn copy(&self, path: &Path, text: &str) -> Result<Saved> {
        let at = util::now_unix();
        let copy = util::keep_copy(&self.copies, "video", "txt", text, COPIES)?;
        Ok(Saved { path: path.to_path_buf(), copy, at })
    }

    /// Settings the player changed in the game: `keep` leaves them for good,
    /// otherwise the next [`Keeper::sync`] writes the config's again.
    pub fn answer(&self, names: &[String], keep: bool, have: &[(String, String)]) -> Result<()> {
        let mut record = self.load();
        for w in record.written.iter_mut().filter(|w| names.iter().any(|n| n.eq_ignore_ascii_case(&w.name))) {
            w.kept = keep;
            if !keep {
                // As if DCMM had written what is there now.
                w.value = value_of(have, &w.name).unwrap_or_default().to_string();
            }
        }
        log::info!("video settings changed in the game: {} of {}", if keep { "the player's are kept" } else { "the config's are used" }, names.len());
        self.save(&record)
    }

    /// Puts the copy of the player's own file back.
    pub fn restore(&self) -> Result<()> {
        let mut record = self.load();
        let saved = record.saved.take().filter(|s| s.copy.is_file()).ok_or_else(|| Error::invalid("There is no copy of your video settings to put back."))?;
        let text = read_file(&saved.copy)?;
        if saved.path.is_file() {
            write_file(&saved.path, &read_file(&saved.path)?, &text)?;
        } else {
            util::atomic_write(&saved.path, text.as_bytes())?;
        }
        log::info!("video settings: the player's own file of {} is back", util::local_stamp(saved.at));
        self.save(&Record::default())
    }
}

/// What the file holds, for showing it next to a config.
pub fn current(file: Option<&Path>) -> Vec<(String, String)> {
    file.and_then(|p| read_file(p).map_err(|e| log::info!("video.txt was not read: {e}")).ok()).map(|t| settings(&t)).unwrap_or_default()
}

/// The player's own settings as a part of a config.
pub fn own(have: &[(String, String)]) -> Vec<Setting> {
    have.iter().filter(|(n, v)| is_shared(n) && is_name(n) && is_value(v)).map(|(n, v)| Setting { name: n.clone(), value: v.clone(), more: Vec::new() }).collect()
}

#[cfg(test)]
#[path = "video_tests.rs"]
mod tests;
