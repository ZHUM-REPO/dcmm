//! The game's own tables, as they are now and as they were: read from its
//! archive, kept while the archive stays the same, and noted whenever a new
//! version of the game brings other ones.

use crate::kv3::Node;
use crate::oldtables::{OldTables, Seen, Table, Version};
use crate::tables;
use crate::{console, util, vpk};
use jiff::civil::Date;
use jiff::tz::TimeZone;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Seconds of a day.
const DAY: i64 = 86_400;

/// A table of the game.
pub struct Current {
    pub bytes: Vec<u8>,
    pub values: Node,
    /// Its earlier versions, if DCMM knows any.
    pub known: Option<Table>,
}

/// Size and modification time of the archive.
type Sig = (u64, i64);

/// The archive that something was read from. `None`: nothing was read yet.
pub type ReadFrom = Option<(PathBuf, Sig)>;

/// Size and checksum of a table.
pub type Mark = (u64, u32);

#[derive(Clone, Default)]
pub struct GameTables {
    seen: Seen,
    old: Option<Arc<OldTables>>,
    /// The archive what is below was read from.
    of: ReadFrom,
    tables: HashMap<String, Option<Arc<Current>>>,
    marks: HashMap<String, Option<Mark>>,
    /// Whether a file is in the game.
    files: HashMap<String, bool>,
}

/// A day in words that sort: `2026-10-14`.
pub fn day_text(day: u16) -> String {
    let (y, m, d, ..) = util::civil_from_unix(i64::from(day) * DAY);
    format!("{y:04}-{m:02}-{d:02}")
}

/// The archive with the files that all games of this engine share, where the
/// game looks after its own.
pub fn engine(citadel: &Path) -> Option<PathBuf> {
    let pak = citadel.parent()?.join("core").join("pak01_dir.vpk");
    pak.is_file().then_some(pak)
}

/// The game's version and the day it came out, from its `steam.inf`.
pub fn version(citadel: &Path) -> Option<Version> {
    let (build, date) = console::version(citadel);
    let day = Date::strptime("%b %d %Y", date?.trim()).ok()?.to_zoned(TimeZone::UTC).ok()?.timestamp().as_second() / DAY;
    Some(Version { build: build?.parse().ok()?, day: u16::try_from(day).ok()? })
}

impl GameTables {
    /// `folder`: where DCMM keeps what it saw.
    pub fn new(folder: &Path) -> GameTables {
        GameTables { seen: Seen::open(folder), ..GameTables::default() }
    }

    /// Knows only these earlier versions.
    #[cfg(test)]
    pub fn knowing(old: OldTables, folder: &Path) -> GameTables {
        GameTables { old: Some(Arc::new(old)), ..GameTables::new(folder) }
    }

    /// The game's archive, when it is there. Forgets what was read from
    /// another one, and notes the tables of a new version of the game.
    fn archive(&mut self, citadel: &Path) -> Option<PathBuf> {
        let pak = citadel.join("pak01_dir.vpk");
        let meta = std::fs::metadata(&pak).ok()?;
        let of = (pak.clone(), (meta.len(), util::mtime_millis(&meta)));
        if self.of.as_ref() != Some(&of) {
            self.of = Some(of);
            self.tables.clear();
            self.marks.clear();
            self.files.clear();
            self.note(citadel, &pak);
        }
        Some(pak)
    }

    /// Whether what is known is of the game's archive as it is now.
    pub fn is_of(&self, citadel: &Path) -> bool {
        let pak = citadel.join("pak01_dir.vpk");
        // quiet: without it nothing is known of it.
        let now = std::fs::metadata(&pak).ok().map(|meta| (pak, (meta.len(), util::mtime_millis(&meta))));
        self.of.is_some() && self.of == now
    }

    /// Notes the tables when there is a new version of the game.
    pub fn note_new(&mut self, citadel: &Path) {
        self.archive(citadel);
    }

    fn note(&mut self, citadel: &Path, pak: &Path) {
        let Some(version) = version(citadel) else {
            log::debug!("tables: the game does not say which version it is");
            return;
        };
        if self.seen.build() == version.build {
            return;
        }
        let old = self.old.get_or_insert_with(|| Arc::new(OldTables::shipped()));
        let paths: Vec<String> = old.paths().map(str::to_string).collect();
        let started = std::time::Instant::now();
        let read = vpk::read_named(pak, |i| vpk::chunk_beside(pak, i), &paths, tables::MAX_TABLE_BYTES);
        let now = match read {
            Ok(now) if !now.is_empty() => now,
            Ok(_) => return log::warn!("tables: none was found in {}", pak.display()),
            Err(e) => return log::warn!("tables: {} could not be read: {e}", pak.display()),
        };
        match self.seen.look(old, version, &now) {
            Ok(changed) => log::info!("tables: noted {} table(s) of the game's version {}, {changed} of them new or changed ({} ms)", now.len(), version.build, started.elapsed().as_millis()),
            Err(e) => log::warn!("tables: what was seen could not be kept: {e}"),
        }
    }

    /// A table of the game as it is now.
    pub fn current(&mut self, citadel: &Path, path: &str) -> Option<Arc<Current>> {
        let pak = self.archive(citadel)?;
        if let Some(known) = self.tables.get(path) {
            return known.clone();
        }
        let names = [path.to_string()];
        let read = vpk::read_named(&pak, |i| vpk::chunk_beside(&pak, i), &names, tables::MAX_TABLE_BYTES);
        let table = match read.map_err(|e| e.to_string()).map(|mut files| files.pop()) {
            Ok(Some((_, bytes))) => match tables::values(&bytes) {
                Ok(values) => {
                    let known = self.seen.table(self.old.get_or_insert_with(|| Arc::new(OldTables::shipped())), path);
                    Some(Arc::new(Current { bytes, values, known }))
                }
                Err(e) => {
                    log::warn!("tables: the game's {path} could not be read ({e}); mods are not compared with it");
                    None
                }
            },
            Ok(None) => None,
            Err(e) => {
                log::warn!("tables: the game's {path} could not be read: {e}");
                None
            }
        };
        self.tables.insert(path.to_string(), table.clone());
        table
    }

    /// Size and checksum of a table of the game, to see whether it is still
    /// the same one. `None`: the game has no such table.
    pub fn mark(&mut self, citadel: &Path, path: &str) -> Option<Mark> {
        self.archive(citadel)?;
        if let Some(mark) = self.marks.get(path) {
            return *mark;
        }
        let mark = self.current(citadel, path).map(|t| (t.bytes.len() as u64, crc32fast::hash(&t.bytes)));
        self.marks.insert(path.to_string(), mark);
        mark
    }

    pub fn read_from(&self) -> &ReadFrom {
        &self.of
    }

    /// Takes over what a copy of this one read since. `then`: what this one had
    /// been read from when the copy was made.
    pub fn learn(&mut self, copy: GameTables, then: &ReadFrom) {
        // This one has gone on by itself meanwhile, with another archive.
        if copy.of.is_none() || self.of != *then && self.of != copy.of {
            return;
        }
        let mine = std::mem::replace(self, copy);
        if mine.of == self.of {
            self.marks.extend(mine.marks);
            self.files.extend(mine.files);
        }
    }

    /// Lets go of the tables themselves, which take a lot of room.
    pub fn rest(&mut self) {
        self.tables.clear();
    }

    /// Which of these files are not in the game.
    pub fn missing(&mut self, citadel: &Path, files: Vec<String>) -> Vec<String> {
        if files.is_empty() {
            return files;
        }
        // With another archive, what is known of the last one is dropped.
        let Some(pak) = self.archive(citadel) else { return Vec::new() };
        let new: Vec<String> = files.iter().filter(|f| !self.files.contains_key(*f)).cloned().collect();
        if !new.is_empty() {
            match vpk::which_are_in(&pak, &new) {
                Ok(there) => {
                    let mut there: HashSet<String> = there.into_iter().collect();
                    let left: Vec<String> = new.iter().filter(|f| !there.contains(*f)).cloned().collect();
                    if let (Some(core), false) = (engine(citadel), left.is_empty()) {
                        there.extend(vpk::which_are_in(&core, &left).inspect_err(|e| log::warn!("tables: {} could not be searched: {e}", core.display())).unwrap_or_default());
                    }
                    self.files.extend(new.into_iter().map(|f| (f.clone(), there.contains(&f))));
                }
                Err(e) => log::warn!("tables: {} could not be searched: {e}", pak.display()),
            }
        }
        files.into_iter().filter(|f| self.files.get(f) == Some(&false)).collect()
    }
}
