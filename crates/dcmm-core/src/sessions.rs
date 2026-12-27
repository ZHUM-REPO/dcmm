//! Did Deadlock crash, and what changed since it last ran well?
//!
//! While the game runs, DCMM keeps a note of how it was set up. When the
//! game is closed, two signs tell a crash from an ordinary end: a crash
//! report the game wrote next to its program
//! (`game/bin/win64/deadlock_….mdmp`), and the exit code in Steam's own log
//! (`logs/gameprocess_log.txt`). Without either sign nothing is claimed.
//!
//! The setup of the last session that ended well is what a crash is compared
//! with. The crash report is searched for the names of files; one that
//! belongs to a mod names a suspect.

use crate::DEADLOCK_APP_ID;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// Sessions shorter than this prove nothing about a setup.
pub(crate) const GOOD_AFTER_S: i64 = 60;
/// Crashes later than this are not brought up: a setup that ran this long is
/// rarely what crashed it.
pub(crate) const ASK_WITHIN_S: i64 = 10 * 60;
/// Crash reports are a few megabytes; more than this is not read.
const MAX_DUMP: u64 = 256 * 1024 * 1024;
/// Only the end of Steam's log is read.
const LOG_TAIL: usize = 512 * 1024;
const MAX_SUSPECTS: usize = 3;

/// A mod that was switched on, and which of its files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModMark {
    pub id: String,
    pub name: String,
    /// Changes when the mod is updated or other files of it are used.
    pub files: String,
}

/// How the game was set up when it started.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Setup {
    /// Steam's number of the installed version.
    pub build: Option<u64>,
    /// gameinfo.gi loaded the addons folder.
    pub modded: bool,
    /// The mods that were on, in load order.
    pub mods: Vec<ModMark>,
    /// A fingerprint of autoexec.cfg; empty without the file.
    pub autoexec: String,
    /// The performance config in gameinfo.gi: its name, and a fingerprint of
    /// what it writes.
    pub performance: Option<(String, String)>,
    /// What DCMM started the game with; `None` when it was started elsewhere.
    pub launch: Option<Vec<String>>,
    /// VPKs in the addons folder that are not DCMM's.
    pub others: Vec<String>,
}

/// The game is running, or was when DCMM was last open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub pid: u32,
    pub started: i64,
    pub setup: Setup,
}

/// One thing that is different from the last session that ended well.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Change {
    ModsAdded { mods: Vec<ModMark> },
    ModsUpdated { mods: Vec<ModMark> },
    /// The same mods in another order: other files win now.
    ModOrder,
    Autoexec,
    /// Another performance config, or other settings of it.
    Performance { name: String },
    LaunchOptions { added: Vec<String>, removed: Vec<String> },
    OtherFiles { names: Vec<String> },
    GameUpdated,
}

/// A crash to tell the player about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// How long the game had been open.
    pub seconds: i64,
    /// The crash report's file, if the game wrote one.
    pub dump: Option<String>,
    pub modded: bool,
    /// There was an earlier session to compare with.
    pub compared: bool,
    pub changes: Vec<Change>,
    /// Mods whose files the crash report names.
    pub suspects: Vec<ModMark>,
    /// The setup it crashed with: good after all if the player closed it.
    pub setup: Setup,
}

/// What is kept in `store/sessions.json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Sessions {
    pub running: Option<Session>,
    /// The last setups that ended well, with and without mods.
    pub good: Option<Setup>,
    pub good_plain: Option<Setup>,
    /// A crash the player has not answered yet.
    pub report: Option<Report>,
}

/// What is known about the end of a session.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct End {
    /// How long the game was open; `None` if nobody saw it end.
    pub seconds: Option<i64>,
    /// DCMM ended it itself ("Stop game").
    pub stopped: bool,
    pub dump: Option<String>,
    pub exit: Option<u32>,
}

impl End {
    pub fn is_crash(&self) -> bool {
        !self.stopped && (self.dump.is_some() || self.exit.is_some_and(is_crash))
    }

    /// Whether the setup ran well. One that somebody ended through the Task
    /// Manager may have been frozen, so it does not count.
    pub(crate) fn is_good(&self) -> bool {
        !self.is_crash() && (self.stopped || matches!(self.exit, None | Some(0))) && self.seconds.is_some_and(|s| s >= GOOD_AFTER_S)
    }

    /// Whether the player is told: only about a crash soon after the start.
    pub fn is_told(&self) -> bool {
        self.is_crash() && self.seconds.is_some_and(|s| s <= ASK_WITHIN_S)
    }
}

impl Sessions {
    /// Files away how a session ended: as a crash to tell about, as a setup
    /// that ran well, or as neither (too short, or a late crash).
    pub fn end(&mut self, session: &Session, end: &End, suspects: Vec<ModMark>) {
        self.running = None;
        let setup = &session.setup;
        if end.is_told() {
            let good = self.baseline(setup);
            self.report = Some(Report {
                seconds: end.seconds.unwrap_or_default(),
                dump: end.dump.clone(),
                modded: setup.modded,
                compared: good.is_some(),
                changes: good.map(|good| changes(good, setup)).unwrap_or_default(),
                suspects,
                setup: setup.clone(),
            });
        } else if end.is_good() {
            self.ended_well(setup.clone());
        }
    }

    /// What a session with this setup is compared with.
    pub(crate) fn baseline(&self, setup: &Setup) -> Option<&Setup> {
        if setup.modded {
            self.good.as_ref().or(self.good_plain.as_ref())
        } else {
            self.good_plain.as_ref().or(self.good.as_ref())
        }
    }

    /// Remembers a setup that ended well.
    pub fn ended_well(&mut self, setup: Setup) {
        if setup.modded {
            self.good = Some(setup);
        } else {
            self.good_plain = Some(setup);
        }
    }
}

/// What is different in `now` compared with `good`. Without mods in the
/// session the mods are left out: they cannot have been the cause.
pub fn changes(good: &Setup, now: &Setup) -> Vec<Change> {
    let mut out = Vec::new();
    if now.modded {
        let before: HashMap<&str, &ModMark> = if good.modded {
            good.mods.iter().map(|m| (m.id.as_str(), m)).collect()
        } else {
            HashMap::new()
        };
        let added: Vec<ModMark> = now.mods.iter().filter(|m| !before.contains_key(m.id.as_str())).cloned().collect();
        let updated: Vec<ModMark> = now
            .mods
            .iter()
            .filter(|m| before.get(m.id.as_str()).is_some_and(|b| b.files != m.files))
            .cloned()
            .collect();
        // The order counts among the mods that were there both times.
        let both: HashSet<&str> = now.mods.iter().map(|m| m.id.as_str()).filter(|id| before.contains_key(id)).collect();
        let order = |setup: &Setup| -> Vec<String> {
            setup.mods.iter().map(|m| m.id.clone()).filter(|id| both.contains(id.as_str())).collect()
        };
        let reordered = good.modded && order(good) != order(now);
        if !added.is_empty() {
            out.push(Change::ModsAdded { mods: added });
        }
        if !updated.is_empty() {
            out.push(Change::ModsUpdated { mods: updated });
        }
        if reordered {
            out.push(Change::ModOrder);
        }
        let names: Vec<String> = now.others.iter().filter(|n| !good.modded || !good.others.contains(n)).cloned().collect();
        if !names.is_empty() {
            out.push(Change::OtherFiles { names });
        }
    }
    if good.autoexec != now.autoexec {
        out.push(Change::Autoexec);
    }
    // Without a config the game has its own settings, which are no suspect.
    if let Some((name, _)) = now.performance.as_ref().filter(|_| now.performance != good.performance) {
        out.push(Change::Performance { name: name.clone() });
    }
    if let (Some(before), Some(after)) = (&good.launch, &now.launch) {
        let without = |a: &[String], b: &[String]| -> Vec<String> { a.iter().filter(|x| !b.contains(x)).cloned().collect() };
        let (added, removed) = (without(after, before), without(before, after));
        if !added.is_empty() || !removed.is_empty() {
            out.push(Change::LaunchOptions { added, removed });
        }
    }
    if let (Some(before), Some(after)) = (good.build, now.build) {
        if before != after {
            out.push(Change::GameUpdated);
        }
    }
    out
}

/// How a process ended, from Steam's log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exit {
    pub code: u32,
    /// `YYYY-MM-DD HH:MM:SS`, on this computer's clock.
    pub at: String,
}

/// What Steam wrote down when the process `pid` of Deadlock ended, at or
/// after `since` (written like the times in the log). Process numbers are
/// used again and again, so the time matters.
pub(crate) fn exit_code(log: &str, pid: u32, since: &str) -> Option<Exit> {
    let wanted = format!("AppID {DEADLOCK_APP_ID} no longer tracking PID {pid}, exit code ");
    log.lines().rev().find_map(|line| {
        let (stamp, rest) = line.strip_prefix('[')?.split_once(']')?;
        let code = rest.trim().strip_prefix(wanted.as_str())?;
        if stamp < since {
            return None;
        }
        // Written as a signed or an unsigned number.
        let code = code.trim().parse::<i64>().ok()? as u32;
        Some(Exit { code, at: stamp.to_string() })
    })
}

/// Reads the end of Steam's log and looks the exit code up.
pub fn exit_code_in(steam_root: &Path, pid: u32, since: &str) -> Option<Exit> {
    let bytes = crate::util::bytes_of(&steam_root.join("logs").join("gameprocess_log.txt"))?;
    let tail = &bytes[bytes.len().saturating_sub(LOG_TAIL)..];
    exit_code(&String::from_utf8_lossy(tail), pid, since)
}

/// Whether an exit code means that the program broke. Windows ends a program
/// after an access violation and the like with a code from 0xC0000000 on, and
/// `abort` uses 3. The Task Manager uses 1: somebody closed it.
pub fn is_crash(code: u32) -> bool {
    code >= 0xC000_0000 || code == 3
}

/// The newest crash report the game wrote since `started`.
pub fn find_dump(game_root: &Path, started: i64) -> Option<PathBuf> {
    let folder = game_root.join("game").join("bin").join("win64");
    let mut newest: Option<(i64, PathBuf)> = None;
    for entry in crate::util::entries(&folder) {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if !name.starts_with("deadlock_") || !name.ends_with(".mdmp") {
            continue;
        }
        let Ok(meta) = entry.metadata() else { continue };
        let written = crate::util::mtime_millis(&meta) / 1000;
        // Clocks of files and processes are rounded differently.
        if written + 5 >= started && newest.as_ref().is_none_or(|(at, _)| written > *at) {
            newest = Some((written, entry.path()));
        }
    }
    newest.map(|(_, path)| path)
}

/// Kinds of files that mods replace, as they are written in the game's code
/// and in its messages.
const KINDS: [&str; 14] = [
    ".vmdl", ".vmat", ".vtex", ".vsnd", ".vpcf", ".vsndevts", ".vanim", ".vanmgrph", ".vagrp", ".vseq", ".vxml", ".vcss", ".vjs", ".vsvg",
];

fn path_in(text: &str, found: &mut HashSet<String>) {
    let lower = text.to_ascii_lowercase().replace('\\', "/");
    for kind in KINDS {
        let mut from = 0;
        while let Some(at) = lower[from..].find(kind) {
            let end = from + at + kind.len();
            from = end;
            // ".vsnd" also begins ".vsndevts": take the whole ending.
            let rest = &lower[end..];
            if rest.starts_with(|c: char| c.is_ascii_alphanumeric()) {
                continue;
            }
            let start = lower[..end - kind.len()]
                .rfind(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '.')))
                .map_or(0, |i| i + 1);
            let path = lower[start..end].trim_start_matches(['/', '.']);
            if path.contains('/') {
                found.insert(path.to_string());
            }
        }
    }
}

/// Every path of a model, texture, sound and so on that a crash report
/// mentions, in lower case and without the `_c` of compiled files.
pub(crate) fn paths_in_dump(bytes: &[u8]) -> HashSet<String> {
    let mut found = HashSet::new();
    let printable = |b: u8| (0x20..0x7f).contains(&b);
    // Plain text.
    let mut i = 0;
    while i < bytes.len() {
        if !printable(bytes[i]) {
            i += 1;
            continue;
        }
        let from = i;
        while i < bytes.len() && printable(bytes[i]) {
            i += 1;
        }
        if i - from >= 8 {
            path_in(std::str::from_utf8(&bytes[from..i]).unwrap_or_default(), &mut found);
        }
    }
    // Windows' wide text: every other byte is zero.
    for offset in 0..2 {
        let mut run = String::new();
        for pair in bytes.get(offset..).unwrap_or_default().chunks(2) {
            if pair.len() == 2 && pair[1] == 0 && printable(pair[0]) {
                run.push(char::from(pair[0]));
                continue;
            }
            if run.len() >= 8 {
                path_in(&run, &mut found);
            }
            run.clear();
        }
        if run.len() >= 8 {
            path_in(&run, &mut found);
        }
    }
    found
}

/// Reads a crash report's paths; none if it is missing or absurdly large.
pub fn read_dump(file: &Path) -> HashSet<String> {
    match fs::metadata(file) {
        Ok(meta) if meta.len() <= MAX_DUMP => crate::util::bytes_of(file).map(|b| paths_in_dump(&b)).unwrap_or_default(),
        Ok(meta) => {
            log::info!("the game's crash report is too large to be looked through ({})", crate::util::human_size(meta.len()));
            HashSet::new()
        }
        Err(e) => {
            log::warn!("the game's crash report {} could not be looked at: {e}", file.display());
            HashSet::new()
        }
    }
}

/// The mods that hold files the crash report names: the one with the most
/// first, three at most. `files` is each mod with the paths it replaces.
pub fn suspects<'a>(named: &HashSet<String>, files: impl IntoIterator<Item = (ModMark, Vec<&'a str>)>) -> Vec<ModMark> {
    let mut hits: Vec<(usize, ModMark)> = files
        .into_iter()
        .filter_map(|(mark, paths)| {
            let n = paths
                .iter()
                .filter(|p| {
                    let path = p.to_ascii_lowercase();
                    named.contains(path.strip_suffix("_c").unwrap_or(&path))
                })
                .count();
            (n > 0).then_some((n, mark))
        })
        .collect();
    hits.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    hits.into_iter().map(|(_, mark)| mark).take(MAX_SUSPECTS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(id: &str, files: &str) -> ModMark {
        ModMark { id: id.into(), name: format!("Mod {id}"), files: files.into() }
    }

    fn setup(mods: &[(&str, &str)]) -> Setup {
        Setup {
            build: Some(1),
            modded: true,
            mods: mods.iter().map(|(id, files)| mark(id, files)).collect(),
            autoexec: "aa".into(),
            launch: Some(vec!["-novid".into()]),
            others: vec!["pak90_dir.vpk (12 KB)".into()],
            performance: None,
        }
    }

    #[test]
    fn the_same_setup_has_no_changes() {
        let s = setup(&[("a", "1"), ("b", "1")]);
        assert!(changes(&s, &s).is_empty());
    }

    #[test]
    fn everything_that_is_different_is_listed() {
        let good = setup(&[("a", "1"), ("b", "1"), ("gone", "1")]);
        let mut now = setup(&[("b", "2"), ("new", "1"), ("a", "1")]);
        now.build = Some(2);
        now.autoexec = "bb".into();
        now.performance = Some(("Potato".into(), "1f".into()));
        now.launch = Some(vec!["-dx11".into()]);
        now.others.push("pak91_dir.vpk (1 MB)".into());
        assert_eq!(
            changes(&good, &now),
            [
                Change::ModsAdded { mods: vec![mark("new", "1")] },
                Change::ModsUpdated { mods: vec![mark("b", "2")] },
                Change::ModOrder,
                Change::OtherFiles { names: vec!["pak91_dir.vpk (1 MB)".into()] },
                Change::Autoexec,
                Change::Performance { name: "Potato".into() },
                Change::LaunchOptions { added: vec!["-dx11".into()], removed: vec!["-novid".into()] },
                Change::GameUpdated,
            ]
        );
        // The same config with other settings counts; none at all does not.
        let config = |print: Option<&str>| Setup { performance: print.map(|p| ("Potato".into(), p.into())), ..setup(&[]) };
        assert_eq!(changes(&config(Some("1f")), &config(Some("2e"))), [Change::Performance { name: "Potato".into() }]);
        assert!(changes(&config(Some("1f")), &config(None)).is_empty() && changes(&config(Some("1f")), &config(Some("1f"))).is_empty());
        // A mod that was switched off is no reason for a crash.
        assert!(changes(&good, &setup(&[("a", "1"), ("b", "1")])).is_empty());
    }

    #[test]
    fn a_session_without_mods_leaves_them_out() {
        let good = setup(&[("a", "1")]);
        let mut now = setup(&[("b", "1")]);
        now.modded = false;
        now.launch = None; // started from Steam: nothing is known about it
        assert!(changes(&good, &now).is_empty());
        // After a good session without mods, every mod is new.
        let mut plain = setup(&[("a", "1")]);
        plain.modded = false;
        assert!(matches!(&changes(&plain, &good)[0], Change::ModsAdded { mods } if mods.len() == 1));
        let mut sessions = Sessions::default();
        assert!(sessions.baseline(&good).is_none());
        sessions.ended_well(plain.clone());
        assert_eq!(sessions.baseline(&good), Some(&plain));
        sessions.ended_well(good.clone());
        assert_eq!(sessions.baseline(&good), Some(&good));
        assert_eq!(sessions.baseline(&plain), Some(&plain));
    }

    #[test]
    fn a_session_is_filed_away_by_how_it_ended() {
        let first = Session { pid: 1, started: 0, setup: setup(&[("a", "1")]) };
        let second = Session { pid: 2, started: 0, setup: setup(&[("a", "1"), ("b", "1")]) };
        let mut s = Sessions { running: Some(first.clone()), ..Sessions::default() };
        // Closed after a few seconds: proves nothing.
        s.end(&first, &End { seconds: Some(20), exit: Some(0), ..End::default() }, vec![]);
        assert_eq!(s, Sessions::default());
        s.end(&first, &End { seconds: Some(900), exit: Some(0), ..End::default() }, vec![]);
        assert_eq!(s.good.as_ref(), Some(&first.setup));
        // A crash right after a mod was added.
        s.end(&second, &End { seconds: Some(40), exit: Some(0xC000_0005), ..End::default() }, vec![mark("b", "1")]);
        let report = s.report.take().unwrap();
        assert_eq!(report.changes, [Change::ModsAdded { mods: vec![mark("b", "1")] }]);
        assert!(report.compared && report.suspects.len() == 1 && report.seconds == 40);
        assert_eq!(s.good.as_ref(), Some(&first.setup), "a crash does not make a setup good");
        // Not told: ended by DCMM, by the Task Manager, long after the
        // start, or at a time nobody knows.
        for end in [
            End { seconds: Some(30), stopped: true, dump: Some("x.mdmp".into()), exit: Some(1) },
            End { seconds: Some(3000), exit: Some(1), ..End::default() },
            End { seconds: Some(3000), dump: Some("x.mdmp".into()), ..End::default() },
            End { exit: Some(0xC000_0005), ..End::default() },
        ] {
            s.end(&second, &end, vec![]);
            assert!(s.report.is_none(), "{end:?}");
            assert_eq!(s.good.as_ref(), Some(&first.setup), "{end:?}");
        }
        // The first crash ever has nothing to be compared with.
        let mut fresh = Sessions::default();
        fresh.end(&first, &End { seconds: Some(5), dump: Some("x.mdmp".into()), ..End::default() }, vec![]);
        assert!(!fresh.report.unwrap().compared);
    }

    #[test]
    fn steams_log_tells_the_exit_code() {
        let log = "[2026-12-01 10:00:00] AppID 1422450 no longer tracking PID 500, exit code 0\r\n\
            [2026-12-23 04:10:00] AppID 1422450 adding PID 500 as a tracked process \"C:\\deadlock.exe\"\r\n\
            [2026-12-23 04:12:11] AppID 730 no longer tracking PID 500, exit code 7\r\n\
            [2026-12-23 04:12:12] AppID 1422450 no longer tracking PID 500, exit code -1073741819\r\n\
            [2026-12-23 04:12:13] AppID 1422450 no longer tracking PID 5001, exit code 1\r\n";
        let exit = exit_code(log, 500, "2026-12-23 04:09:58").unwrap();
        assert_eq!((exit.code, exit.at.as_str()), (0xC000_0005, "2026-12-23 04:12:12"));
        assert!(is_crash(exit.code));
        assert_eq!(exit_code(log, 5001, "2026-12-23 04:09:58").unwrap().code, 1);
        // An older session with the same process number is not this one.
        assert_eq!(exit_code(log, 500, "2026-12-23 05:00:00"), None);
        assert_eq!(exit_code("", 500, ""), None);
        assert_eq!(exit_code("[2026-12-23 04:12:12] AppID 1422450 no longer tracking PID 7, exit code 3221225477", 7, "").map(|e| is_crash(e.code)), Some(true));
        // The stamps are this computer's time and can be read back.
        assert_eq!(crate::util::from_local_stamp(&crate::util::local_stamp(1_797_987_670)), Some(1_797_987_670));
        assert_eq!(crate::util::from_local_stamp("soon"), None);
        assert!(!is_crash(0) && !is_crash(1) && is_crash(3) && is_crash(u32::MAX));
    }

    #[test]
    fn the_crash_report_is_found_by_its_name_and_time() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("game/bin/win64");
        fs::create_dir_all(&folder).unwrap();
        assert!(find_dump(dir.path(), 0).is_none());
        fs::write(folder.join("deadlock.exe"), "x").unwrap();
        fs::write(folder.join("steam_1.mdmp"), "x").unwrap();
        assert!(find_dump(dir.path(), 0).is_none());
        let dump = folder.join("deadlock_2026_1223_041211_0_accessviolation.mdmp");
        fs::write(&dump, "x").unwrap();
        let now = crate::util::now_unix();
        assert_eq!(find_dump(dir.path(), now - 60), Some(dump));
        assert!(find_dump(dir.path(), now + 60).is_none(), "written before the session began");
    }

    #[test]
    fn a_crash_report_names_the_mod_whose_file_it_mentions() {
        let mut dump = b"MDMP\x93\xa7\0\0\0\0junk\x01\x02".to_vec();
        dump.extend(b"Failed loading resource \"models/heroes_staging/haze/Haze.vmdl_c\" (ERROR)\0");
        dump.extend(b"\\sounds\\ui\\click.vsndevts and x.vmdl and panorama/images/hud.vsvg_c,1\0\xff");
        dump.extend("materials/models/wraith/coat.vmat".encode_utf16().flat_map(u16::to_le_bytes));
        dump.extend([0, 0, 1]);
        let named = paths_in_dump(&dump);
        let mut list: Vec<&str> = named.iter().map(String::as_str).collect();
        list.sort_unstable();
        assert_eq!(
            list,
            ["materials/models/wraith/coat.vmat", "models/heroes_staging/haze/haze.vmdl", "panorama/images/hud.vsvg", "sounds/ui/click.vsndevts"]
        );
        let found = suspects(
            &named,
            [
                (mark("sky", "1"), vec!["materials/sky.vmat_c"]),
                (mark("haze", "1"), vec!["models/heroes_staging/haze/haze.vmdl_c", "models/heroes_staging/haze/gun.vmdl_c"]),
                (mark("pack", "1"), vec!["Materials/Models/wraith/coat.vmat_c", "sounds/ui/click.vsndevts_c"]),
            ],
        );
        assert_eq!(found.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["pack", "haze"]);
        assert!(suspects(&HashSet::new(), [(mark("a", "1"), vec!["materials/sky.vmat_c"])]).is_empty());
        assert!(paths_in_dump(&[]).is_empty() && paths_in_dump(&[0]).is_empty());
    }

    #[test]
    fn what_is_kept_can_be_read_again() {
        let sessions = Sessions {
            running: Some(Session { pid: 5, started: 10, setup: setup(&[("a", "1")]) }),
            good: Some(setup(&[])),
            good_plain: None,
            report: Some(Report {
                seconds: 5,
                dump: None,
                modded: true,
                compared: true,
                changes: vec![Change::LaunchOptions { added: vec!["-high".into()], removed: vec![] }, Change::GameUpdated],
                suspects: vec![mark("a", "1")],
                setup: setup(&[("a", "1")]),
            }),
        };
        let text = serde_json::to_string(&sessions).unwrap();
        assert!(text.contains(r#""type":"launchOptions","added":["-high"]"#), "{text}");
        assert_eq!(serde_json::from_str::<Sessions>(&text).unwrap(), sessions);
        assert_eq!(serde_json::from_str::<Sessions>("{}").unwrap(), Sessions::default());
    }
}
