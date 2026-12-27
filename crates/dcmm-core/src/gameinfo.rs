//! Patching `game/citadel/gameinfo.gi`.
//!
//! Deadlock only loads `citadel/addons` when the `SearchPaths` block lists it.
//! The stock block is
//!
//! ```text
//! SearchPaths
//! {
//!     Game    citadel
//!     Game    core
//! }
//! ```
//!
//! and DCMM turns it into
//!
//! ```text
//! SearchPaths
//! {
//!     // >>> DCMM ...
//!     Game    citadel/addons
//!     Mod     citadel
//!     Write   citadel
//!     // <<< DCMM
//!     Game    citadel
//!     Game    core
//! }
//! ```
//!
//! With more than 99 VPKs on, `citadel/addons_dcmm2` and so on follow below
//! `citadel/addons`: one line for each of DCMM's further folders that has
//! something in it.
//!
//! While somebody plays on a community server, `citadel/deadworks_mods` stands
//! above all of them and `addonroot citadel/deadworks_addons` below: there are
//! the files such servers need ([`crate::server_files`]).
//!
//! `Mod` and `Write` are made explicit because the engine otherwise uses the
//! *first* `Game` path (now the addons folder) as its mod and write path.
//!
//! Everything DCMM adds sits between two marker comments, so "launch vanilla"
//! can remove exactly those lines and restore the file byte for byte. The rest
//! of the file (comments, indentation, line endings) is never touched, nor are
//! lines that another tool writes between the markers. Game updates overwrite
//! the file, so the patch is re-applied before every modded launch.

use crate::error::{Error, IoContext, Result};
use crate::game::{GamePaths, MORE_ADDONS};
use crate::server_files::{ADDONS_FOLDER, INTERFACE_FOLDER};
use crate::util;
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

pub(crate) const MARK_BEGIN: &str =
    "// >>> DCMM (Deadlock Custom Mod Manager): managed lines, removed again by \"Launch vanilla\"";
pub(crate) const MARK_END: &str = "// <<< DCMM";
const MARK_BEGIN_PREFIX: &str = "// >>> DCMM";
const MARK_END_PREFIX: &str = "// <<< DCMM";
const DISABLED_PREFIX: &str = "// DCMM-DISABLED ";

const ADDONS_VALUE: &str = "citadel/addons";
const MAX_BACKUPS: usize = 10;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchPath {
    pub key: String,
    pub value: String,
}

/// What the `SearchPaths` block currently looks like.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameInfoStatus {
    /// The game will load `citadel/addons`.
    pub patched: bool,
    /// DCMM's marker block is present.
    pub managed: bool,
    /// `citadel/addons` is listed, but by hand or by another tool.
    pub manual: bool,
    /// Active entries, in file order.
    pub search_paths: Vec<SearchPath>,
}

// ---------------------------------------------------------------------------
// Locating the SearchPaths block
// ---------------------------------------------------------------------------

/// Byte range of the text between `SearchPaths {` and its closing `}`.
struct Block {
    start: usize,
    end: usize,
}

fn find_search_paths(text: &str) -> Result<Block> {
    let bytes = text.as_bytes();
    let mut i = 0;
    let mut last_word: Option<&str> = None;
    // (body start, depth) once we are inside the block we want.
    let mut inside: Option<(usize, usize)> = None;

    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c == b'/' && bytes.get(i + 1) == Some(&b'/') {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else if c == b'"' {
            let start = i + 1;
            i += 1;
            while i < bytes.len() && bytes[i] != b'"' {
                if bytes[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            let end = i.min(bytes.len());
            last_word = text.get(start..end);
            i = end + 1;
        } else if c == b'{' {
            match &mut inside {
                Some((_, depth)) => *depth += 1,
                None => {
                    if last_word.is_some_and(|w| w.eq_ignore_ascii_case("SearchPaths")) {
                        inside = Some((i + 1, 1));
                    }
                }
            }
            last_word = None;
            i += 1;
        } else if c == b'}' {
            if let Some((start, depth)) = &mut inside {
                *depth -= 1;
                if *depth == 0 {
                    return Ok(Block {
                        start: *start,
                        end: i,
                    });
                }
            }
            last_word = None;
            i += 1;
        } else {
            let start = i;
            while i < bytes.len()
                && !bytes[i].is_ascii_whitespace()
                && !matches!(bytes[i], b'{' | b'}' | b'"')
            {
                i += 1;
            }
            last_word = text.get(start..i);
        }
    }

    Err(Error::GameInfo(if inside.is_some() {
        "the SearchPaths block is never closed".into()
    } else {
        "no SearchPaths block was found; verify the game files in Steam".into()
    }))
}

// ---------------------------------------------------------------------------
// Line model
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Entry { key: String, value: String },
    MarkBegin,
    MarkEnd,
    Disabled,
    Other,
}

#[derive(Debug, Clone)]
struct Line {
    raw: String,
    kind: Kind,
}

impl Line {
    fn parse(raw: &str) -> Line {
        let trimmed = raw.trim();
        let kind = if trimmed.starts_with(MARK_BEGIN_PREFIX) {
            Kind::MarkBegin
        } else if trimmed.starts_with(MARK_END_PREFIX) {
            Kind::MarkEnd
        } else if trimmed.starts_with(DISABLED_PREFIX) {
            Kind::Disabled
        } else {
            match parse_entry(trimmed) {
                Some((key, value)) => Kind::Entry { key, value },
                None => Kind::Other,
            }
        };
        Line {
            raw: raw.to_string(),
            kind,
        }
    }

    fn is_game(&self, wanted: &str) -> bool {
        matches!(&self.kind, Kind::Entry { key, value }
            if key.eq_ignore_ascii_case("game") && normalize(value) == wanted)
    }

    fn is_addons_game(&self) -> bool {
        matches!(&self.kind, Kind::Entry { key, value }
            if key.eq_ignore_ascii_case("game") && normalize(value).starts_with(ADDONS_VALUE))
    }

    /// One of the lines DCMM writes.
    fn is_ours(&self) -> bool {
        self.is_game(ADDONS_VALUE)
            || matches!(&self.kind, Kind::Entry { key, value }
                if key.eq_ignore_ascii_case("game") && normalize(value).starts_with(&format!("citadel/{MORE_ADDONS}")))
            || self.has("game", INTERFACE_FOLDER)
            || self.has("addonroot", ADDONS_FOLDER)
            || self.has("mod", "citadel")
            || self.has("write", "citadel")
    }

    fn is_comment(&self) -> bool {
        self.kind == Kind::Other && !self.raw.trim().is_empty()
    }

    /// The game asks one folder alone for the addons of a server.
    fn is_another_addon_root(&self) -> bool {
        matches!(&self.kind, Kind::Entry { key, value }
            if key.eq_ignore_ascii_case("addonroot") && normalize(value) != ADDONS_FOLDER)
    }

    fn has(&self, wanted_key: &str, wanted_value: &str) -> bool {
        matches!(&self.kind, Kind::Entry { key, value }
            if key.eq_ignore_ascii_case(wanted_key) && normalize(value) == wanted_value)
    }

    fn indent(&self) -> &str {
        let end = self
            .raw
            .find(|c: char| c != ' ' && c != '\t')
            .unwrap_or(self.raw.len());
        &self.raw[..end]
    }

    fn eol(&self) -> &str {
        if self.raw.ends_with("\r\n") {
            "\r\n"
        } else if self.raw.ends_with('\n') {
            "\n"
        } else {
            ""
        }
    }

    /// Whitespace between key and value, so added lines line up with stock ones.
    fn separator(&self) -> Option<&str> {
        let body = self.raw.trim_start();
        let key_end = if let Some(rest) = body.strip_prefix('"') {
            rest.find('"')? + 2
        } else {
            body.find([' ', '\t'])?
        };
        let rest = &body[key_end..];
        let sep_end = rest.find(|c: char| c != ' ' && c != '\t')?;
        (sep_end > 0).then(|| &rest[..sep_end])
    }
}

fn normalize(value: &str) -> String {
    value
        .trim()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase()
}

/// Parses `Key value`, `"Key" "value"` (optionally followed by a comment).
fn parse_entry(line: &str) -> Option<(String, String)> {
    let mut tokens: Vec<String> = Vec::with_capacity(2);
    let mut chars = line.char_indices().peekable();
    while let Some(&(i, c)) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '/' && line[i..].starts_with("//") {
            break;
        } else if c == '"' {
            chars.next();
            let mut token = String::new();
            for (_, c) in chars.by_ref() {
                if c == '"' {
                    break;
                }
                token.push(c);
            }
            tokens.push(token);
        } else if c == '{' || c == '}' {
            return None;
        } else {
            let mut token = String::new();
            while let Some(&(_, c)) = chars.peek() {
                if c.is_whitespace() || c == '"' {
                    break;
                }
                token.push(c);
                chars.next();
            }
            tokens.push(token);
        }
    }
    if tokens.len() == 2 {
        let mut it = tokens.into_iter();
        Some((it.next()?, it.next()?))
    } else {
        None
    }
}

fn split_lines(body: &str) -> Vec<Line> {
    body.split_inclusive('\n').map(Line::parse).collect()
}

/// Which lines between DCMM's markers are somebody else's. The Deadworks
/// launcher writes above the first `Game` line, and with mods on that one is
/// DCMM's. DCMM writes no comments there, so a comment is not its own, nor is
/// what stands between two of them, nor a folder it does not list.
fn of_others(section: &[Line]) -> Vec<bool> {
    let comments = section.iter().position(Line::is_comment).zip(section.iter().rposition(Line::is_comment));
    let between = |i: usize| comments.is_some_and(|(first, last)| (first..=last).contains(&i));
    section.iter().enumerate().map(|(i, line)| between(i) || !(line.is_ours() || line.raw.trim().is_empty())).collect()
}

/// Whether another tool's lines stand in DCMM's block, and DCMM's own there are
/// exactly these, above the game's folder.
fn shared_block_has(lines: &[Line], wanted: &[(&str, &str)]) -> bool {
    let places = |kind: Kind| lines.iter().enumerate().filter(|(_, l)| l.kind == kind).map(|(i, _)| i).collect::<Vec<_>>();
    let (&[begin], &[end]) = (&places(Kind::MarkBegin)[..], &places(Kind::MarkEnd)[..]) else { return false };
    if begin > end || lines.iter().position(|l| l.is_game("citadel")).is_none_or(|game| game < end) {
        return false;
    }
    let section = &lines[begin + 1..end];
    let theirs = of_others(section);
    let ours: Vec<&Line> = section.iter().zip(&theirs).filter(|(line, theirs)| !**theirs && matches!(line.kind, Kind::Entry { .. })).map(|(line, _)| line).collect();
    theirs.contains(&true) && ours.len() == wanted.len() && ours.iter().zip(wanted).all(|(line, (key, value))| line.has(key, value))
}

/// Removes DCMM's markers and its lines between them. What others wrote there
/// stays where it was.
fn drop_managed(lines: Vec<Line>) -> Vec<Line> {
    let mut out = Vec::with_capacity(lines.len());
    let mut i = 0;
    while i < lines.len() {
        if lines[i].kind == Kind::MarkBegin {
            match lines[i..].iter().position(|l| l.kind == Kind::MarkEnd) {
                Some(len) => {
                    let section = &lines[i + 1..i + len];
                    let theirs = of_others(section);
                    if theirs.contains(&true) {
                        log::debug!("gameinfo.gi: {} line(s) of another tool stand between DCMM's; they stay", theirs.iter().filter(|t| **t).count());
                    }
                    out.extend(section.iter().zip(theirs).filter(|(_, theirs)| *theirs).map(|(line, _)| line.clone()));
                    i += len + 1;
                    continue;
                }
                None => {
                    // Damaged block: drop only the opening marker.
                    log::warn!("gameinfo.gi: DCMM begin marker without end marker; removing it");
                    i += 1;
                    continue;
                }
            }
        }
        if lines[i].kind == Kind::MarkEnd {
            i += 1; // stray end marker
            continue;
        }
        out.push(lines[i].clone());
        i += 1;
    }
    out
}

// ---------------------------------------------------------------------------
// Pure text transformations
// ---------------------------------------------------------------------------

/// Describes the `SearchPaths` block of a `gameinfo.gi` document.
pub fn inspect(text: &str) -> Result<GameInfoStatus> {
    let block = find_search_paths(text)?;
    let lines = split_lines(&text[block.start..block.end]);

    let mut search_paths = Vec::new();
    let mut managed = false;
    let mut in_managed = false;
    let mut patched = false;
    let mut manual = false;
    for line in &lines {
        match &line.kind {
            Kind::MarkBegin => {
                managed = true;
                in_managed = true;
            }
            Kind::MarkEnd => in_managed = false,
            Kind::Entry { key, value } => {
                if line.is_game(ADDONS_VALUE) {
                    patched = true;
                    if !in_managed {
                        manual = true;
                    }
                }
                search_paths.push(SearchPath {
                    key: key.clone(),
                    value: value.clone(),
                });
            }
            Kind::Disabled | Kind::Other => {}
        }
    }
    Ok(GameInfoStatus {
        patched,
        managed,
        manual,
        search_paths,
    })
}

/// Which folders the game is to look into, besides its own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Folders {
    /// `citadel/addons`, and after it these, as they stand in the file.
    /// `None`: no mods.
    pub mods: Option<Vec<String>>,
    /// Those with the files of community servers.
    pub servers: bool,
}

/// Returns the document with `citadel/addons` enabled, or `None` if it already is.
/// `more`: the folders to list after it, as they stand in the file.
pub fn patch(text: &str, more: &[String]) -> Result<Option<String>> {
    set(text, &Folders { mods: Some(more.to_vec()), servers: false })
}

/// Returns the document with every `citadel/addons*` search path switched off,
/// or `None` if there is nothing to switch off.
pub fn unpatch(text: &str) -> Result<Option<String>> {
    set(text, &Folders::default())
}

/// Returns the document with exactly these folders of DCMM's, or `None` if
/// it is like that already.
pub fn set(text: &str, want: &Folders) -> Result<Option<String>> {
    let block = find_search_paths(text)?;
    let written = split_lines(&text[block.start..block.end]);
    let had_ours = written.iter().any(|l| l.kind == Kind::MarkBegin);
    let mut lines = drop_managed(written.clone());

    // Lines by hand or of another tool are never deleted: what is in the way
    // is commented out, and comes back when it is not any more.
    let mut switched = false;
    for line in &mut lines {
        let (indent, eol, body) = (line.indent().to_string(), line.eol().to_string(), line.raw.trim().to_string());
        let before = body.strip_prefix(DISABLED_PREFIX).filter(|_| line.kind == Kind::Disabled).map(|old| Line::parse(&format!("{indent}{}{eol}", old.trim())));
        let meant = before.as_ref().unwrap_or(line);
        let on = if meant.is_addons_game() { want.mods.is_some() } else { !(want.servers && meant.is_another_addon_root()) };
        match before {
            Some(old) if on => *line = old,
            None if !on => *line = Line::parse(&format!("{indent}{DISABLED_PREFIX}{body}{eol}")),
            _ => continue,
        }
        switched = true;
    }

    let mut additions: Vec<(&str, &str)> = Vec::new();
    if want.servers {
        additions.push(("Game", INTERFACE_FOLDER));
    }
    if let Some(more) = &want.mods {
        additions.push(("Game", ADDONS_VALUE));
        additions.extend(more.iter().map(|value| ("Game", value.as_str())));
    }
    if want.servers {
        additions.push(("addonroot", ADDONS_FOLDER));
    }
    // The game takes the first `Game` folder for its own, and writes there,
    // unless these two say otherwise. With DCMM's folders gone another tool's
    // can be the first, and that tool left them out because DCMM had them.
    let first = lines.iter().find(|l| matches!(&l.kind, Kind::Entry { key, .. } if key.eq_ignore_ascii_case("game")));
    let another_first = had_ours && first.is_some_and(|l| !l.is_game("citadel"));
    if !additions.is_empty() || another_first {
        additions.extend([("Mod", "citadel"), ("Write", "citadel")]);
    }
    // What somebody else wrote there need not stand there twice.
    additions.retain(|(key, value)| !lines.iter().any(|l| l.has(key, value)));
    // Another tool puts its lines above the first `Game` line before each of
    // its launches. Moving them out of DCMM's block after each of them would
    // have both rewrite the file for ever.
    if !switched && shared_block_has(&written, &additions) {
        return Ok(None);
    }

    if !additions.is_empty() {
        // Insert right above `Game citadel` (or the first entry as a fallback).
        let anchor = lines
            .iter()
            .position(|l| l.is_game("citadel"))
            .or_else(|| {
                lines
                    .iter()
                    .position(|l| matches!(l.kind, Kind::Entry { .. }))
            });
        let (index, indent, sep, eol) = match anchor {
            Some(i) => {
                let l = &lines[i];
                let eol = if l.eol().is_empty() { "\n" } else { l.eol() };
                (
                    i,
                    l.indent().to_string(),
                    l.separator().unwrap_or("\t\t\t\t").to_string(),
                    eol.to_string(),
                )
            }
            None => {
                // Empty block: put our lines right after the opening brace.
                let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
                (
                    lines.len().min(1),
                    "\t\t\t".to_string(),
                    "\t\t\t\t".to_string(),
                    eol.to_string(),
                )
            }
        };

        let mut new_lines = Vec::with_capacity(additions.len() + 2);
        new_lines.push(Line::parse(&format!("{indent}{MARK_BEGIN}{eol}")));
        for (key, value) in additions {
            new_lines.push(Line::parse(&format!("{indent}{key}{sep}{value}{eol}")));
        }
        new_lines.push(Line::parse(&format!("{indent}{MARK_END}{eol}")));
        // If the block was `{ }` on one line make sure we start on a fresh line.
        if anchor.is_none() && lines.first().is_some_and(|l| l.eol().is_empty()) {
            lines[0].raw.push_str(&eol);
        }
        lines.splice(index..index, new_lines);
    }

    Ok(rebuild(text, &block, &lines))
}

fn rebuild(text: &str, block: &Block, lines: &[Line]) -> Option<String> {
    let mut out = String::with_capacity(text.len() + 256);
    out.push_str(&text[..block.start]);
    for line in lines {
        out.push_str(&line.raw);
    }
    out.push_str(&text[block.end..]);
    (out != text).then_some(out)
}

// ---------------------------------------------------------------------------
// File operations
// ---------------------------------------------------------------------------

fn read_text(path: &Path) -> Result<String> {
    let bytes = fs::read(path).ctx("read", path)?;
    String::from_utf8(bytes)
        .map_err(|_| Error::GameInfo("the file is not valid UTF-8; verify the game files".into()))
}

/// The file as text, for the performance configs.
pub(crate) fn text_of(game: &GamePaths) -> Result<String> {
    read_text(&game.gameinfo())
}

/// Writes an edited file: the one before is kept, and nothing is written that
/// a check finds more wrong with than before.
pub(crate) fn replace_text(game: &GamePaths, before: &str, after: &str, backup_dir: &Path) -> Result<()> {
    let problems = |text: &str| validate(text).iter().filter(|f| f.level == "problem").count();
    if problems(after) > problems(before) {
        return Err(Error::GameInfo("the edited file would not be valid; it was left untouched".into()));
    }
    let path = game.gameinfo();
    backup(&path, before, backup_dir);
    write_file(&path, after)
}

/// Reads the current status of the game's `gameinfo.gi`.
pub fn read_status(game: &GamePaths) -> Result<GameInfoStatus> {
    inspect(&read_text(&game.gameinfo())?)
}

/// DCMM's further folders with VPKs in them, as gameinfo.gi names them.
fn more_folders(game: &GamePaths) -> Vec<String> {
    let has_vpk = |folder: &Path| util::entries(folder).iter().any(|e| crate::deploy::slot_of(&e.file_name().to_string_lossy()).is_some());
    let folders = game.addon_folders().into_iter().skip(1).filter(|f| has_vpk(f));
    folders.filter_map(|f| Some(format!("citadel/{}", f.file_name()?.to_str()?))).collect()
}

/// Makes sure the game loads `citadel/addons`. Returns `true` if the file changed.
pub fn ensure_patched(game: &GamePaths, backup_dir: &Path) -> Result<bool> {
    ensure_mods(game, backup_dir, false)
}

fn ensure_mods(game: &GamePaths, backup_dir: &Path, servers: bool) -> Result<bool> {
    let path = game.gameinfo();
    let text = read_text(&path)?;
    let more = more_folders(game);
    let Some(updated) = set(&text, &Folders { mods: Some(more.clone()), servers })? else {
        log::debug!("gameinfo.gi already enables citadel/addons");
        fs::create_dir_all(game.addons()).ctx("create folder", game.addons())?;
        return Ok(false);
    };
    verify(&text, &updated, true)?;
    backup(&path, &text, backup_dir);
    write_file(&path, &updated)?;
    fs::create_dir_all(game.addons()).ctx("create folder", game.addons())?;
    let others = more.iter().map(String::as_str).chain(servers.then_some("the folders for community servers")).map(|m| format!(", and {m}")).collect::<String>();
    log::info!("gameinfo.gi patched: citadel/addons is a search path now{others}");
    Ok(true)
}

/// For playing on a community server: the game looks into the folders with the
/// files of servers, and loads the mods as well or leaves them out.
pub fn ensure_for_server(game: &GamePaths, backup_dir: &Path, with_mods: bool) -> Result<bool> {
    if with_mods {
        return ensure_mods(game, backup_dir, true);
    }
    let path = game.gameinfo();
    let text = read_text(&path)?;
    let Some(updated) = set(&text, &Folders { mods: None, servers: true })? else { return Ok(false) };
    verify(&text, &updated, false)?;
    backup(&path, &text, backup_dir);
    write_file(&path, &updated)?;
    log::info!("gameinfo.gi: the folders for community servers are search paths now, without the mods");
    Ok(true)
}

/// Whether DCMM's own lines are those for a community server.
pub fn is_for_server(text: &str) -> bool {
    let Ok(block) = find_search_paths(text) else { return false };
    let lines = split_lines(&text[block.start..block.end]);
    let Some(begin) = lines.iter().position(|l| l.kind == Kind::MarkBegin) else { return false };
    let section = &lines[begin + 1..];
    let section = &section[..section.iter().position(|l| l.kind == Kind::MarkEnd).unwrap_or(section.len())];
    section.iter().zip(of_others(section)).any(|(line, theirs)| !theirs && line.has("game", INTERFACE_FOLDER))
}

/// Lists the further folders that have VPKs in them now, and no others. Does
/// nothing while mods are not loaded, or when the file says so already.
pub fn follow_folders(game: &GamePaths, backup_dir: &Path) -> Result<()> {
    let Ok(text) = read_text(&game.gameinfo()) else { return Ok(()) };
    let listed = inspect(&text).is_ok_and(|status| status.patched);
    let servers = is_for_server(&text);
    if listed && set(&text, &Folders { mods: Some(more_folders(game)), servers })?.is_some() {
        ensure_mods(game, backup_dir, servers)?;
    }
    Ok(())
}

/// Switches mods off for a vanilla launch. Returns `true` if the file changed.
///
/// An addons folder with nothing in it is removed as well (the stock game
/// has none; [`ensure_patched`] creates it again), so with no mods deployed
/// the game folder ends up exactly as Steam installed it.
pub fn ensure_unpatched(game: &GamePaths, backup_dir: &Path) -> Result<bool> {
    let path = game.gameinfo();
    let text = read_text(&path)?;
    let Some(updated) = unpatch(&text)? else {
        log::debug!("gameinfo.gi is already vanilla");
        remove_addons_if_empty(game);
        return Ok(false);
    };
    verify(&text, &updated, false)?;
    backup(&path, &text, backup_dir);
    write_file(&path, &updated)?;
    log::info!("gameinfo.gi restored to vanilla search paths");
    remove_addons_if_empty(game);
    Ok(true)
}

/// Removes the addons folder if it holds nothing at all. Anything inside it,
/// whether DCMM's or the user's, keeps it in place.
fn remove_addons_if_empty(game: &GamePaths) {
    let addons = game.addons();
    // quiet: a folder that cannot be read stays where it is.
    let is_empty = fs::read_dir(&addons)
        .map(|mut entries| entries.next().is_none())
        .unwrap_or(false);
    if !is_empty {
        return;
    }
    // `remove_dir` only ever removes an empty folder.
    match fs::remove_dir(&addons) {
        Ok(()) => log::info!("removed the empty addons folder {}", addons.display()),
        Err(e) => log::debug!("left the empty addons folder in place: {e}"),
    }
}

/// Refuses to write anything that does not parse back to the expected state.
fn verify(original: &str, updated: &str, expect_patched: bool) -> Result<()> {
    let status = inspect(updated)?;
    if status.patched != expect_patched {
        return Err(Error::GameInfo(
            "internal check failed after editing; the file was left untouched".into(),
        ));
    }
    // We only ever add or remove whole lines without braces, so the brace
    // balance must be exactly what it was before.
    let balance = |t: &str| t.matches('{').count() as i64 - t.matches('}').count() as i64;
    if balance(original) != balance(updated) {
        return Err(Error::GameInfo(
            "braces would be unbalanced after editing; the file was left untouched".into(),
        ));
    }
    Ok(())
}

fn write_file(path: &Path, text: &str) -> Result<()> {
    // Some players mark gameinfo.gi read-only so updates cannot reset it.
    let meta = fs::metadata(path).ctx("inspect", path)?;
    let readonly = meta.permissions().readonly();
    if readonly {
        let mut perms = meta.permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        perms.set_readonly(false);
        fs::set_permissions(path, perms).ctx("make writable", path)?;
    }
    let result = util::atomic_write(path, text.as_bytes());
    if readonly {
        if let Ok(meta) = fs::metadata(path) {
            let mut perms = meta.permissions();
            perms.set_readonly(true);
            if let Err(e) = fs::set_permissions(path, perms) {
                log::warn!("{} is not write-protected any more: {e}", path.display());
            }
        }
    }
    result
}

/// Keeps a copy of the file as it was before we edited it (best effort).
fn backup(path: &Path, original: &str, backup_dir: &Path) {
    let run = || -> Result<()> {
        fs::create_dir_all(backup_dir).ctx("create folder", backup_dir)?;
        let mut existing: Vec<_> = fs::read_dir(backup_dir)
            .ctx("list", backup_dir)?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "gi"))
            .collect();
        existing.sort();
        if let Some(latest) = existing.last() {
            if util::text_of(latest).is_some_and(|t| t == original) {
                return Ok(()); // identical to the newest backup
            }
        }
        let target = backup_dir.join(format!(
            "gameinfo_{}.gi",
            util::timestamp_for_filename(util::now_unix())
        ));
        fs::write(&target, original).ctx("write", &target)?;
        existing.push(target);
        while existing.len() > MAX_BACKUPS {
            let oldest = existing.remove(0);
            util::discard_file(oldest);
        }
        Ok(())
    };
    if let Err(e) = run() {
        log::warn!("could not back up {}: {e}", path.display());
    }
}

// ---------------------------------------------------------------------------
// Checking the file, and its backups
// ---------------------------------------------------------------------------

/// One thing a check of gameinfo.gi found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    /// `ok`, `info`, `warning` or `problem`.
    pub level: &'static str,
    pub message: String,
}

/// `{` minus `}` outside comments and quoted strings.
fn brace_balance(text: &str) -> i64 {
    let bytes = text.as_bytes();
    let (mut i, mut balance) = (0, 0i64);
    while i < bytes.len() {
        match bytes[i] {
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'"' => {
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    if bytes[i] == b'\\' {
                        i += 1;
                    }
                    i += 1;
                }
            }
            b'{' => balance += 1,
            b'}' => balance -= 1,
            _ => {}
        }
        i += 1;
    }
    balance
}

/// Checks a gameinfo.gi document the way the game and DCMM need it: the
/// `SearchPaths` block is there and closed, the braces match, the stock
/// paths are listed, DCMM's lines are whole, and the addons folder is
/// listed once, with `Mod` and `Write` lines when it comes first.
pub fn validate(text: &str) -> Vec<Finding> {
    let mut out: Vec<Finding> = Vec::new();
    let mut say = |level: &'static str, message: String| out.push(Finding { level, message });
    let balance = brace_balance(text);
    if balance != 0 {
        say(
            "problem",
            format!(
                "The braces do not match up ({} more {} than {}): the file is damaged. Verify the game files in Steam to get the original back.",
                balance.abs(),
                if balance > 0 { "{" } else { "}" },
                if balance > 0 { "}" } else { "{" }
            ),
        );
    }
    let block = match find_search_paths(text) {
        Ok(block) => block,
        Err(e) => {
            say("problem", format!("{e}. Without it the game cannot load mods, or start at all."));
            return out;
        }
    };
    let lines = split_lines(&text[block.start..block.end]);
    let begins = lines.iter().filter(|l| l.kind == Kind::MarkBegin).count();
    let ends = lines.iter().filter(|l| l.kind == Kind::MarkEnd).count();
    if begins != ends || begins > 1 {
        say(
            "problem",
            "DCMM's lines are damaged (a marker comment is missing or there twice). Switching Load mods off and on again writes them anew.".into(),
        );
    }
    for stock in ["citadel", "core"] {
        if !lines.iter().any(|l| l.is_game(stock)) {
            say(
                "warning",
                format!("The stock search path \"Game {stock}\" is missing. Verify the game files in Steam if the game does not start."),
            );
        }
    }
    let mut in_managed = false;
    let mut addons: BTreeMap<String, usize> = BTreeMap::new();
    let mut manual = 0;
    for line in &lines {
        match line.kind {
            Kind::MarkBegin => in_managed = true,
            Kind::MarkEnd => in_managed = false,
            _ if line.is_addons_game() => {
                // DCMM's further folders are others, each with a line of its own.
                if let Kind::Entry { value, .. } = &line.kind {
                    *addons.entry(normalize(value)).or_insert(0) += 1;
                }
                if !in_managed {
                    manual += 1;
                }
            }
            _ => {}
        }
    }
    for (folder, times) in addons.iter().filter(|(_, times)| **times > 1) {
        say("warning", format!("{folder} is listed {times} times; once is enough."));
    }
    if manual > 0 {
        say(
            "info",
            "citadel/addons is listed outside DCMM's lines, by hand or by another mod manager. DCMM leaves that line alone, and comments it out while mods are switched off.".into(),
        );
    }
    let first_game = lines.iter().find(|l| matches!(&l.kind, Kind::Entry { key, .. } if key.eq_ignore_ascii_case("game")));
    let has_key = |wanted: &str| lines.iter().any(|l| matches!(&l.kind, Kind::Entry { key, .. } if key.eq_ignore_ascii_case(wanted)));
    if first_game.is_some_and(Line::is_addons_game) && !has_key("mod") && !has_key("write") {
        say(
            "warning",
            "The addons folder is the first Game path but there are no Mod and Write lines, so the game takes the addons folder as its own folder. Switching Load mods off and on again adds them.".into(),
        );
    }
    let disabled = lines.iter().filter(|l| l.kind == Kind::Disabled).count();
    if disabled > 0 {
        say(
            "info",
            format!(
                "{disabled} line{} that DCMM switched off {} kept as a comment; {} back when mods are switched on.",
                if disabled == 1 { "" } else { "s" },
                if disabled == 1 { "is" } else { "are" },
                if disabled == 1 { "it comes" } else { "they come" }
            ),
        );
    }
    if !out.iter().any(|f| f.level == "warning" || f.level == "problem") {
        let patched = lines.iter().any(Line::is_addons_game);
        out.insert(
            0,
            Finding {
                level: "ok",
                message: format!("gameinfo.gi looks right: {}.", if patched { "the game loads the addons folder" } else { "mods are switched off" }),
            },
        );
    }
    out
}

/// Checks the game's gameinfo.gi; a file that cannot be read is a finding.
pub fn check(game: &GamePaths) -> Vec<Finding> {
    match read_text(&game.gameinfo()) {
        Ok(text) => validate(&text),
        Err(e) => vec![Finding { level: "problem", message: format!("gameinfo.gi could not be read: {e}") }],
    }
}

/// A copy of gameinfo.gi that DCMM kept.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Backup {
    /// The file's name in the backup folder (`gameinfo_20261219-201500.gi`).
    pub name: String,
    /// Seconds since 1970.
    pub created: i64,
    pub size: u64,
    /// Whether that copy loads the addons folder; `None` if it cannot be read.
    pub patched: Option<bool>,
}

/// The kept copies, newest first.
pub fn backups(backup_dir: &Path) -> Vec<Backup> {
    let mut list: Vec<Backup> = util::entries(backup_dir)
        .into_iter()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "gi"))
        .filter_map(|path| {
            let meta = fs::metadata(&path).ok()?;
            let created = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs() as i64);
            let patched = read_text(&path).ok().and_then(|t| inspect(&t).ok()).map(|s| s.patched);
            Some(Backup { name: path.file_name()?.to_string_lossy().into_owned(), created, size: meta.len(), patched })
        })
        .collect();
    list.sort_by(|a, b| b.name.cmp(&a.name));
    list
}

/// Keeps a copy of the game's gameinfo.gi now. Returns the backup that holds
/// it: a new one, or the newest one when that is the same already.
pub fn back_up_now(game: &GamePaths, backup_dir: &Path) -> Result<Backup> {
    let path = game.gameinfo();
    let text = read_text(&path)?;
    backup(&path, &text, backup_dir);
    let newest = backups(backup_dir).into_iter().find(|b| util::text_of(&backup_dir.join(&b.name)).is_some_and(|t| t == text));
    let kept = newest.ok_or_else(|| Error::GameInfo("the copy could not be written to the backup folder".into()))?;
    log::info!("gameinfo.gi is backed up as {}", kept.name);
    Ok(kept)
}

/// Puts a kept copy back in place of the game's gameinfo.gi, after keeping
/// a copy of the current file. Only a copy whose SearchPaths block can be
/// read is used, and only by its name in the backup folder.
pub fn restore(game: &GamePaths, backup_dir: &Path, name: &str) -> Result<()> {
    if name.is_empty() || name.contains(['/', '\\']) || name.contains("..") || !name.ends_with(".gi") {
        return Err(Error::invalid(format!("{name} is not a gameinfo.gi backup")));
    }
    let source = backup_dir.join(name);
    let wanted = read_text(&source)?;
    inspect(&wanted).map_err(|e| Error::GameInfo(format!("the backup {name} cannot be used: {e}")))?;
    if brace_balance(&wanted) != 0 {
        return Err(Error::GameInfo(format!("the backup {name} cannot be used: its braces do not match up")));
    }
    let path = game.gameinfo();
    if let Ok(current) = read_text(&path) {
        if current == wanted {
            log::info!("gameinfo.gi already is the backup {name}");
            return Ok(());
        }
        backup(&path, &current, backup_dir);
    }
    write_file(&path, &wanted)?;
    log::info!("gameinfo.gi restored from the backup {name}");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{fake_game_at, MODERN_GAMEINFO, STOCK_GAMEINFO};

    fn entries(text: &str) -> Vec<(String, String)> {
        inspect(text)
            .unwrap()
            .search_paths
            .into_iter()
            .map(|p| (p.key, p.value))
            .collect()
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn stock_file_is_reported_as_vanilla() {
        let status = inspect(STOCK_GAMEINFO).unwrap();
        assert!(!status.patched && !status.managed && !status.manual);
        assert_eq!(
            entries(STOCK_GAMEINFO),
            pairs(&[("Game", "citadel"), ("Game", "core")])
        );
    }

    #[test]
    fn patch_adds_addons_mod_and_write_above_game_citadel() {
        let patched = patch(STOCK_GAMEINFO, &[]).unwrap().expect("should change");
        assert_eq!(
            entries(&patched),
            pairs(&[
                ("Game", "citadel/addons"),
                ("Mod", "citadel"),
                ("Write", "citadel"),
                ("Game", "citadel"),
                ("Game", "core"),
            ])
        );
        let status = inspect(&patched).unwrap();
        assert!(status.patched && status.managed && !status.manual);
        // Added lines use the indentation and separator of the stock lines.
        assert!(patched.contains("\t\t\tGame\t\t\t\tcitadel/addons\n"));
        // Nothing outside the block changed.
        assert!(patched.starts_with(&STOCK_GAMEINFO[..STOCK_GAMEINFO.find("SearchPaths").unwrap()]));
        assert!(patched.ends_with(&STOCK_GAMEINFO[STOCK_GAMEINFO.find("MaterialSystem2").unwrap()..]));
    }

    #[test]
    fn a_visit_to_a_server_lists_its_folders_and_leaves_no_trace() {
        let paths = |text: &str| inspect(text).unwrap().search_paths.into_iter().filter(|p| !p.key.starts_with("Game_")).map(|p| format!("{} {}", p.key, p.value)).collect::<Vec<_>>();
        let visit = set(STOCK_GAMEINFO, &Folders { mods: None, servers: true }).unwrap().unwrap();
        assert_eq!(paths(&visit)[..5], ["Game citadel/deadworks_mods", "addonroot citadel/deadworks_addons", "Mod citadel", "Write citadel", "Game citadel"]);
        assert!(is_for_server(&visit) && !inspect(&visit).unwrap().patched);
        assert_eq!(set(&visit, &Folders { mods: None, servers: true }).unwrap(), None);
        assert_eq!(unpatch(&visit).unwrap().unwrap(), STOCK_GAMEINFO);
        // With the mods: theirs above, so that a server can show its own things.
        let both = set(STOCK_GAMEINFO, &Folders { mods: Some(vec!["citadel/addons_dcmm2".into()]), servers: true }).unwrap().unwrap();
        assert_eq!(paths(&both)[..4], ["Game citadel/deadworks_mods", "Game citadel/addons", "Game citadel/addons_dcmm2", "addonroot citadel/deadworks_addons"]);
        assert_eq!(patch(&both, &[]).unwrap(), patch(STOCK_GAMEINFO, &[]).unwrap(), "a launch from DCMM has the mods alone");
        assert!(validate(&both).iter().all(|f| f.level != "problem"), "{:?}", validate(&both));
        // Another launcher wrote the same lines: they stay its own.
        let theirs = STOCK_GAMEINFO.replacen("\t\t\tGame\t\t\t\tcitadel\n", "\t\t\tGame\t\t\t\tcitadel/deadworks_mods\n\t\t\taddonroot\t\t\tcitadel/deadworks_addons\n\t\t\tGame\t\t\t\tcitadel\n", 1);
        assert!(theirs != STOCK_GAMEINFO && !is_for_server(&theirs));
        let more = set(&theirs, &Folders { mods: None, servers: true }).unwrap().unwrap();
        assert_eq!((more.matches("deadworks_mods").count(), more.matches("deadworks_addons").count()), (1, 1));
        assert_eq!(unpatch(&more).unwrap(), None, "without Mod and Write the game would take their folder for its own");
        let whole = theirs.replacen("\t\t\tGame\t\t\t\tcitadel\n", "\t\t\tMod\t\t\t\tcitadel\n\t\t\tWrite\t\t\t\tcitadel\n\t\t\tGame\t\t\t\tcitadel\n", 1);
        assert_eq!(set(&whole, &Folders { mods: None, servers: true }).unwrap(), None, "nothing is missing");
        assert_eq!(unpatch(&patch(&whole, &[]).unwrap().unwrap()).unwrap().unwrap(), whole);
        // Another folder for addons makes room for the time of the visit.
        let visit = set(MODERN_GAMEINFO, &Folders { mods: None, servers: true }).unwrap().unwrap();
        assert!(!paths(&visit).contains(&"AddonRoot citadel_addons".to_string()) && paths(&visit).contains(&"OfficialAddonRoot citadel_community_addons".to_string()));
        assert_eq!(unpatch(&visit).unwrap().unwrap(), MODERN_GAMEINFO);
        assert_eq!(patch(&visit, &[]).unwrap(), patch(MODERN_GAMEINFO, &[]).unwrap());
    }

    /// As the Deadworks launcher leaves it when DCMM's lines are there: its own
    /// above the first `Game` line, which is DCMM's, so between DCMM's markers.
    #[test]
    fn lines_of_another_tool_between_the_markers_stay() {
        let theirs = "\t\t\t// Deadworks Launcher - Start\n\t\t\tGame                citadel/deadworks_mods\n\t\t\taddonroot           citadel/deadworks_addons\n\t\t\t// Deadworks Launcher - End\n";
        for eol in ["\n", "\r\n"] {
            let [stock, theirs] = [STOCK_GAMEINFO, theirs].map(|text| text.replace('\n', eol));
            let ours = patch(&stock, &[]).unwrap().unwrap();
            let first = ours.find("\t\t\tGame\t\t\t\tcitadel/addons").unwrap();
            let inside = format!("{}{theirs}{}", &ours[..first], &ours[first..]);
            assert!(ours.find(MARK_BEGIN).unwrap() < first && !is_for_server(&inside));

            // As long as DCMM needs nothing else the file stays as it is: the
            // launcher would only move its lines back again.
            assert_eq!(patch(&inside, &[]).unwrap(), None);
            assert!(validate(&inside).iter().all(|f| f.level != "problem" && f.level != "warning"), "{:?}", validate(&inside));

            // When it writes, theirs come out whole and above, and its own block is as always.
            let more = ["citadel/addons_dcmm2".to_string()];
            let with = patch(&patch(&inside, &more).unwrap().unwrap(), &[]).unwrap().unwrap();
            assert_eq!(with, ours.replacen(&format!("\t\t\t{MARK_BEGIN}"), &format!("{theirs}\t\t\t{MARK_BEGIN}"), 1));
            assert_eq!(patch(&with, &[]).unwrap(), None);
            assert!(!is_for_server(&with) && validate(&with).iter().all(|f| f.level != "problem" && f.level != "warning"), "{:?}", validate(&with));

            // Without: theirs stays, and the game's own folder stays the one it writes to.
            for from in [&inside, &with] {
                let without = unpatch(from).unwrap().unwrap();
                assert!(without.contains(&theirs) && !inspect(&without).unwrap().patched);
                let paths = entries(&without);
                assert_eq!(paths[..4], pairs(&[("Game", "citadel/deadworks_mods"), ("addonroot", "citadel/deadworks_addons"), ("Mod", "citadel"), ("Write", "citadel")]));
                assert_eq!(unpatch(&without).unwrap(), None);
                assert_eq!(patch(&without, &[]).unwrap().unwrap(), with);
                // The other tool takes its lines out again, and nothing is left.
                assert_eq!(unpatch(&without.replace(&theirs, "")).unwrap().unwrap(), stock);
            }
            // A visit to a server needs nothing more, and its end takes nothing of theirs.
            assert_eq!(set(&inside, &Folders { mods: Some(Vec::new()), servers: true }).unwrap(), None);
            assert!(unpatch(&set(&inside, &Folders { mods: None, servers: true }).unwrap().unwrap()).unwrap().is_none_or(|end| end.contains(&theirs)));
        }
        // A line without comments around it, a remark, and a folder of another mod manager.
        let ours = patch(STOCK_GAMEINFO, &[]).unwrap().unwrap();
        for line in ["\t\t\tGame citadel/other_tool\n", "\t\t\t// my own remark\n", "\t\t\tGame citadel/addons/profile_main\n"] {
            let inside = ours.replacen("\t\t\tMod", &format!("{line}\t\t\tMod"), 1);
            assert_eq!(patch(&inside, &[]).unwrap(), None, "{line}");
            let without = unpatch(&inside).unwrap().unwrap();
            assert!(without.contains(line.trim()) && !inspect(&without).unwrap().patched, "{line}");
        }
    }

    #[test]
    fn further_folders_are_listed_below_the_first() {
        let more = ["citadel/addons_dcmm2".to_string(), "citadel/addons_dcmm3".to_string()];
        let both = patch(STOCK_GAMEINFO, &more).unwrap().unwrap();
        let values: Vec<String> = inspect(&both).unwrap().search_paths.into_iter().filter(|p| p.key.eq_ignore_ascii_case("game")).map(|p| p.value).take(4).collect();
        assert_eq!(values, ["citadel/addons", "citadel/addons_dcmm2", "citadel/addons_dcmm3", "citadel"]);
        assert_eq!(patch(&both, &more).unwrap(), None);
        assert!(validate(&both).iter().all(|f| !f.message.contains("times")), "each of them is a folder of its own: {:?}", validate(&both));
        // One of them is empty now, then the other; without mods all lines go.
        let one = patch(&both, &more[..1]).unwrap().unwrap();
        assert!(one.contains("addons_dcmm2") && !one.contains("addons_dcmm3"));
        assert_eq!(patch(&one, &[]).unwrap(), patch(STOCK_GAMEINFO, &[]).unwrap());
        assert_eq!(unpatch(&both).unwrap().unwrap(), STOCK_GAMEINFO);
        // Where the first is listed by hand, they follow it all the same.
        let stock = "Game\t\t\t\tcitadel\n";
        let by_hand = STOCK_GAMEINFO.replacen(stock, &format!("Game\t\t\t\tcitadel/addons\n\t\t\t{stock}"), 1);
        let values: Vec<String> = inspect(&patch(&by_hand, &more[..1]).unwrap().unwrap()).unwrap().search_paths.into_iter().map(|p| p.value).collect();
        let place = |v: &str| values.iter().position(|x| x == v).unwrap();
        assert!(place("citadel/addons") < place("citadel/addons_dcmm2") && place("citadel/addons_dcmm2") < values.iter().rposition(|x| x == "citadel").unwrap());
    }

    #[test]
    fn patch_is_idempotent_and_unpatch_restores_the_exact_original() {
        let patched = patch(STOCK_GAMEINFO, &[]).unwrap().unwrap();
        assert_eq!(patch(&patched, &[]).unwrap(), None);
        let restored = unpatch(&patched).unwrap().unwrap();
        assert_eq!(restored, STOCK_GAMEINFO);
        assert_eq!(unpatch(&restored).unwrap(), None);
    }

    #[test]
    fn crlf_line_endings_are_preserved() {
        let crlf = STOCK_GAMEINFO.replace('\n', "\r\n");
        let patched = patch(&crlf, &[]).unwrap().unwrap();
        assert!(!patched.replace("\r\n", "").contains('\n'), "no bare LF");
        assert!(patched.contains("citadel/addons\r\n"));
        assert_eq!(unpatch(&patched).unwrap().unwrap(), crlf);
    }

    #[test]
    fn modern_file_with_explicit_mod_and_write_gets_a_single_line() {
        let patched = patch(MODERN_GAMEINFO, &[]).unwrap().unwrap();
        let added: Vec<&str> = patched
            .lines()
            .filter(|l| !MODERN_GAMEINFO.lines().any(|o| o == *l))
            .map(str::trim)
            .collect();
        assert_eq!(added.len(), 3, "begin marker, one entry, end marker: {added:?}");
        assert!(added[1].starts_with("Game") && added[1].ends_with("citadel/addons"));
        // The new line sits directly above `Game citadel`.
        let e = entries(&patched);
        let addons = e.iter().position(|(_, v)| v == "citadel/addons").unwrap();
        assert_eq!(e[addons + 1], ("Game".to_string(), "citadel".to_string()));
        assert_eq!(unpatch(&patched).unwrap().unwrap(), MODERN_GAMEINFO);
    }

    #[test]
    fn manual_community_block_is_respected_and_toggled_reversibly() {
        let manual = STOCK_GAMEINFO.replace(
            "\t\t\tGame\t\t\t\tcitadel\n",
            "\t\t\tGame\t\t\t\tcitadel/addons\n\t\t\tMod\t\t\t\tcitadel\n\t\t\tWrite\t\t\t\tcitadel\n\t\t\tGame\t\t\t\tcitadel\n",
        );
        let status = inspect(&manual).unwrap();
        assert!(status.patched && status.manual && !status.managed);
        assert_eq!(patch(&manual, &[]).unwrap(), None, "already working: leave it alone");

        let vanilla = unpatch(&manual).unwrap().unwrap();
        assert!(!inspect(&vanilla).unwrap().patched);
        assert!(vanilla.contains("// DCMM-DISABLED Game\t\t\t\tcitadel/addons"));
        assert_eq!(patch(&vanilla, &[]).unwrap().unwrap(), manual);
    }

    #[test]
    fn other_managers_profile_paths_are_disabled_for_vanilla() {
        let other = STOCK_GAMEINFO.replace(
            "\t\t\tGame\t\t\t\tcitadel\n",
            "\t\t\tGame\t\t\t\tcitadel/addons/profile_default\n\t\t\tMod\t\t\t\tcitadel\n\t\t\tGame\t\t\t\tcitadel\n",
        );
        assert!(!inspect(&other).unwrap().patched, "only citadel/addons itself counts");
        let patched = patch(&other, &[]).unwrap().unwrap();
        assert!(inspect(&patched).unwrap().patched);
        let vanilla = unpatch(&patched).unwrap().unwrap();
        assert!(entries(&vanilla)
            .iter()
            .all(|(_, v)| !v.starts_with("citadel/addons")));
    }

    #[test]
    fn handles_quoted_tokens_trailing_comments_and_case() {
        let quoted = STOCK_GAMEINFO
            .replace("\t\t\tGame\t\t\t\tcitadel\n", "\t\t\t\"game\"\t\"Citadel\" // base\n")
            .replace("\t\t\tGame\t\t\t\tcore\n", "\t\t\t\"game\"\t\"core\"\n");
        let patched = patch(&quoted, &[]).unwrap().unwrap();
        let e = entries(&patched);
        assert_eq!(e[0], ("Game".to_string(), "citadel/addons".to_string()));
        assert_eq!(e[3], ("game".to_string(), "Citadel".to_string()));
        assert_eq!(unpatch(&patched).unwrap().unwrap(), quoted);
    }

    #[test]
    fn braces_inside_comments_and_strings_do_not_confuse_the_parser() {
        let tricky = STOCK_GAMEINFO.replace(
            "\t\tSearchPaths\n",
            "\t\t// SearchPaths { not this one }\n\t\tNote \"} {\"\n\t\tSearchPaths\n",
        );
        let patched = patch(&tricky, &[]).unwrap().unwrap();
        assert!(inspect(&patched).unwrap().patched);
        assert_eq!(unpatch(&patched).unwrap().unwrap(), tricky);
    }

    #[test]
    fn damaged_marker_block_is_repaired() {
        let patched = patch(STOCK_GAMEINFO, &[]).unwrap().unwrap();
        // Simulate a user deleting the end marker.
        let damaged: String = patched
            .lines()
            .filter(|l| !l.trim().starts_with("// <<< DCMM"))
            .map(|l| format!("{l}\n"))
            .collect();
        let repaired = patch(&damaged, &[]).unwrap().unwrap();
        // The orphaned begin marker is dropped; the entries themselves stay and
        // keep working (they are now treated like hand-written ones).
        let status = inspect(&repaired).unwrap();
        assert!(status.patched && status.manual && !status.managed);
        assert_eq!(repaired.matches("// >>> DCMM").count(), 0);
        assert_eq!(patch(&repaired, &[]).unwrap(), None);
        assert!(!inspect(&unpatch(&repaired).unwrap().unwrap()).unwrap().patched);
    }

    #[test]
    fn missing_or_unclosed_block_is_an_error() {
        assert_eq!(patch("\"GameInfo\"\n{\n}\n", &[]).unwrap_err().code(), "gameinfo");
        assert!(patch("FileSystem { SearchPaths { Game citadel ", &[]).is_err());
    }

    #[test]
    fn empty_block_still_gets_patched() {
        let text = "GameInfo\n{\n\tFileSystem\n\t{\n\t\tSearchPaths\n\t\t{\n\t\t}\n\t}\n}\n";
        let patched = patch(text, &[]).unwrap().unwrap();
        assert!(inspect(&patched).unwrap().patched);
        assert_eq!(patched.matches('{').count(), patched.matches('}').count());
    }

    #[test]
    fn file_operations_patch_backup_and_restore() {
        let dir = tempfile::tempdir().unwrap();
        let game = fake_game_at(&dir.path().join("Deadlock"), STOCK_GAMEINFO);
        let backups = dir.path().join("backups");

        assert!(!read_status(&game).unwrap().patched);
        assert!(ensure_patched(&game, &backups).unwrap());
        assert!(!ensure_patched(&game, &backups).unwrap(), "second call is a no-op");
        assert!(read_status(&game).unwrap().patched);
        assert!(game.addons().is_dir(), "addons folder is created");

        let saved: Vec<_> = fs::read_dir(&backups).unwrap().flatten().collect();
        assert_eq!(saved.len(), 1);
        assert_eq!(fs::read_to_string(saved[0].path()).unwrap(), STOCK_GAMEINFO);

        assert!(ensure_unpatched(&game, &backups).unwrap());
        assert_eq!(fs::read_to_string(game.gameinfo()).unwrap(), STOCK_GAMEINFO);
        assert!(!game.addons().exists(), "the empty addons folder is removed again");
    }

    #[test]
    fn an_addons_folder_with_anything_in_it_survives_going_vanilla() {
        let dir = tempfile::tempdir().unwrap();
        let game = fake_game_at(&dir.path().join("Deadlock"), STOCK_GAMEINFO);
        let backups = dir.path().join("backups");
        ensure_patched(&game, &backups).unwrap();
        fs::write(game.addons().join("notes.txt"), "mine").unwrap();

        assert!(ensure_unpatched(&game, &backups).unwrap());
        assert_eq!(fs::read_to_string(game.addons().join("notes.txt")).unwrap(), "mine");

        // Already vanilla: an emptied folder is still tidied up, and a missing
        // one is not a problem.
        fs::remove_file(game.addons().join("notes.txt")).unwrap();
        assert!(!ensure_unpatched(&game, &backups).unwrap());
        assert!(!game.addons().exists());
        assert!(!ensure_unpatched(&game, &backups).unwrap());
    }

    #[test]
    fn read_only_file_is_patched_and_stays_read_only() {
        let dir = tempfile::tempdir().unwrap();
        let game = fake_game_at(&dir.path().join("Deadlock"), STOCK_GAMEINFO);
        let path = game.gameinfo();
        let mut perms = fs::metadata(&path).unwrap().permissions();
        perms.set_readonly(true);
        fs::set_permissions(&path, perms).unwrap();

        assert!(ensure_patched(&game, &dir.path().join("b")).unwrap());
        assert!(read_status(&game).unwrap().patched);
        assert!(fs::metadata(&path).unwrap().permissions().readonly());
    }

    fn levels(findings: &[Finding]) -> Vec<&'static str> {
        findings.iter().map(|f| f.level).collect()
    }

    #[test]
    fn a_stock_or_patched_file_checks_out() {
        let stock = validate(STOCK_GAMEINFO);
        assert_eq!(levels(&stock), ["ok"], "{stock:?}");
        assert!(stock[0].message.contains("mods are switched off"));
        let patched = patch(STOCK_GAMEINFO, &[]).unwrap().unwrap();
        let found = validate(&patched);
        assert_eq!(levels(&found), ["ok"], "{found:?}");
        assert!(found[0].message.contains("loads the addons folder"));
        let modern = patch(MODERN_GAMEINFO, &[]).unwrap().unwrap();
        assert_eq!(levels(&validate(&modern)), ["ok"], "explicit Mod and Write lines need nothing more");
    }

    #[test]
    fn the_check_names_what_is_wrong() {
        let patched = patch(STOCK_GAMEINFO, &[]).unwrap().unwrap();
        // A marker comment lost.
        let damaged = patched.replace(MARK_END, "");
        let found = validate(&damaged);
        assert!(found.iter().any(|f| f.level == "problem" && f.message.contains("marker")), "{found:?}");
        // No SearchPaths block, and braces that do not match.
        let found = validate("\"GameInfo\"\n{\n\tFileSystem\n\t{\n\t}\n}\n");
        assert_eq!(levels(&found), ["problem"], "{found:?}");
        let found = validate(&STOCK_GAMEINFO.replacen("}\n", "\n", 1));
        assert!(found.iter().any(|f| f.level == "problem" && f.message.contains("braces")), "{found:?}");
        // A stock path gone.
        let found = validate(&STOCK_GAMEINFO.replace("\t\t\tGame\t\t\t\tcore\n", ""));
        assert!(found.iter().any(|f| f.level == "warning" && f.message.contains("Game core")), "{found:?}");
        // Listed by another tool, twice, and first without Mod and Write.
        let by_hand = STOCK_GAMEINFO.replace("\t\t\tGame\t\t\t\tcitadel\n", "\t\t\tGame\t\t\t\tcitadel/addons\n\t\t\tGame\t\t\t\tcitadel/addons\n\t\t\tGame\t\t\t\tcitadel\n");
        let found = validate(&by_hand);
        for (level, words) in [("warning", "listed 2 times"), ("info", "outside DCMM's lines"), ("warning", "no Mod and Write lines")] {
            assert!(found.iter().any(|f| f.level == level && f.message.contains(words)), "{words}: {found:?}");
        }
        assert!(!found.iter().any(|f| f.level == "ok"));
        // Lines DCMM switched off are mentioned.
        let off = unpatch(&patch(&by_hand, &[]).unwrap().unwrap_or(by_hand.clone())).unwrap().unwrap();
        let found = validate(&off);
        assert!(found.iter().any(|f| f.level == "info" && f.message.contains("2 lines that DCMM switched off")), "{found:?}");
    }

    #[test]
    fn backups_are_listed_made_and_restored() {
        let dir = tempfile::tempdir().unwrap();
        let game = fake_game_at(&dir.path().join("Deadlock"), STOCK_GAMEINFO);
        let backups_dir = dir.path().join("backups");
        assert!(backups(&backups_dir).is_empty());
        let first = back_up_now(&game, &backups_dir).unwrap();
        assert_eq!(first.patched, Some(false));
        assert_eq!(back_up_now(&game, &backups_dir).unwrap(), first, "the same file is not kept twice");
        ensure_patched(&game, &backups_dir).unwrap();
        assert_eq!(backups(&backups_dir).len(), 1, "patching keeps the stock file, which is there already");

        // Back to the stock file: the patched one is kept first.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        restore(&game, &backups_dir, &first.name).unwrap();
        assert_eq!(fs::read_to_string(game.gameinfo()).unwrap(), STOCK_GAMEINFO);
        let listed = backups(&backups_dir);
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].patched, Some(true), "newest first: the patched file kept before restoring");
        restore(&game, &backups_dir, &first.name).unwrap();
        assert_eq!(backups(&backups_dir).len(), 2, "restoring what is there already changes nothing");

        for bad in ["", "../gameinfo.gi", "a/b.gi", "gameinfo.txt", "missing.gi"] {
            assert!(restore(&game, &backups_dir, bad).is_err(), "{bad}");
        }
        fs::write(backups_dir.join("gameinfo_broken.gi"), "\"GameInfo\" { FileSystem { } }").unwrap();
        assert!(restore(&game, &backups_dir, "gameinfo_broken.gi").is_err(), "a copy without SearchPaths is refused");
        assert_eq!(fs::read_to_string(game.gameinfo()).unwrap(), STOCK_GAMEINFO);
        assert_eq!(levels(&check(&game)), ["ok"]);
    }
}
