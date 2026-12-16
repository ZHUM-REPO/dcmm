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
//! `Mod` and `Write` are made explicit because the engine otherwise uses the
//! *first* `Game` path (now the addons folder) as its mod and write path.
//!
//! Everything DCMM adds sits between two marker comments, so "launch vanilla"
//! can remove exactly those lines and restore the file byte for byte. The rest
//! of the file (comments, indentation, line endings) is never touched. Game
//! updates overwrite the file, so the patch is re-applied before every modded
//! launch.

use crate::error::{Error, IoContext, Result};
use crate::game::GamePaths;
use crate::util;
use serde::Serialize;
use std::fs;
use std::path::Path;

pub const MARK_BEGIN: &str =
    "// >>> DCMM (Deadlock Custom Mod Manager): managed lines, removed again by \"Launch vanilla\"";
pub const MARK_END: &str = "// <<< DCMM";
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

/// Removes every `// >>> DCMM` .. `// <<< DCMM` section.
fn drop_managed(lines: Vec<Line>) -> Vec<Line> {
    let mut out = Vec::with_capacity(lines.len());
    let mut i = 0;
    while i < lines.len() {
        if lines[i].kind == Kind::MarkBegin {
            match lines[i..].iter().position(|l| l.kind == Kind::MarkEnd) {
                Some(len) => {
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

/// Returns the document with `citadel/addons` enabled, or `None` if it already is.
pub fn patch(text: &str) -> Result<Option<String>> {
    let block = find_search_paths(text)?;
    let mut lines = drop_managed(split_lines(&text[block.start..block.end]));

    // Bring back anything a previous "launch vanilla" switched off.
    for line in &mut lines {
        if line.kind == Kind::Disabled {
            let indent = line.indent().to_string();
            let eol = line.eol().to_string();
            let original = line
                .raw
                .trim()
                .strip_prefix(DISABLED_PREFIX)
                .unwrap_or("")
                .trim();
            *line = Line::parse(&format!("{indent}{original}{eol}"));
        }
    }

    let has_addons = lines.iter().any(|l| l.is_game(ADDONS_VALUE));
    let has_mod = lines.iter().any(|l| l.has("mod", "citadel"));
    let has_write = lines.iter().any(|l| l.has("write", "citadel"));

    let mut additions: Vec<(&str, &str)> = Vec::new();
    if !has_addons {
        additions.push(("Game", ADDONS_VALUE));
    }
    if !has_mod {
        additions.push(("Mod", "citadel"));
    }
    if !has_write {
        additions.push(("Write", "citadel"));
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

/// Returns the document with every `citadel/addons*` search path switched off,
/// or `None` if there is nothing to switch off.
pub fn unpatch(text: &str) -> Result<Option<String>> {
    let block = find_search_paths(text)?;
    let mut lines = drop_managed(split_lines(&text[block.start..block.end]));
    for line in &mut lines {
        if line.is_addons_game() {
            // Added by hand or by another tool: comment it out instead of
            // deleting it so the next modded launch can bring it back.
            let indent = line.indent().to_string();
            let eol = line.eol().to_string();
            let body = line.raw.trim().to_string();
            *line = Line::parse(&format!("{indent}{DISABLED_PREFIX}{body}{eol}"));
        }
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

/// Reads the current status of the game's `gameinfo.gi`.
pub fn read_status(game: &GamePaths) -> Result<GameInfoStatus> {
    inspect(&read_text(&game.gameinfo())?)
}

/// Makes sure the game loads `citadel/addons`. Returns `true` if the file changed.
pub fn ensure_patched(game: &GamePaths, backup_dir: &Path) -> Result<bool> {
    let path = game.gameinfo();
    let text = read_text(&path)?;
    let Some(updated) = patch(&text)? else {
        log::debug!("gameinfo.gi already enables citadel/addons");
        fs::create_dir_all(game.addons()).ctx("create folder", game.addons())?;
        return Ok(false);
    };
    verify(&text, &updated, true)?;
    backup(&path, &text, backup_dir);
    write_file(&path, &updated)?;
    fs::create_dir_all(game.addons()).ctx("create folder", game.addons())?;
    log::info!("gameinfo.gi patched: citadel/addons is now a search path");
    Ok(true)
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
            let _ = fs::set_permissions(path, perms);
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
            if fs::read_to_string(latest).is_ok_and(|t| t == original) {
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
            let _ = fs::remove_file(oldest);
        }
        Ok(())
    };
    if let Err(e) = run() {
        log::warn!("could not back up {}: {e}", path.display());
    }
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
        let patched = patch(STOCK_GAMEINFO).unwrap().expect("should change");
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
    fn patch_is_idempotent_and_unpatch_restores_the_exact_original() {
        let patched = patch(STOCK_GAMEINFO).unwrap().unwrap();
        assert_eq!(patch(&patched).unwrap(), None);
        let restored = unpatch(&patched).unwrap().unwrap();
        assert_eq!(restored, STOCK_GAMEINFO);
        assert_eq!(unpatch(&restored).unwrap(), None);
    }

    #[test]
    fn crlf_line_endings_are_preserved() {
        let crlf = STOCK_GAMEINFO.replace('\n', "\r\n");
        let patched = patch(&crlf).unwrap().unwrap();
        assert!(!patched.replace("\r\n", "").contains('\n'), "no bare LF");
        assert!(patched.contains("citadel/addons\r\n"));
        assert_eq!(unpatch(&patched).unwrap().unwrap(), crlf);
    }

    #[test]
    fn modern_file_with_explicit_mod_and_write_gets_a_single_line() {
        let patched = patch(MODERN_GAMEINFO).unwrap().unwrap();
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
        assert_eq!(patch(&manual).unwrap(), None, "already working: leave it alone");

        let vanilla = unpatch(&manual).unwrap().unwrap();
        assert!(!inspect(&vanilla).unwrap().patched);
        assert!(vanilla.contains("// DCMM-DISABLED Game\t\t\t\tcitadel/addons"));
        assert_eq!(patch(&vanilla).unwrap().unwrap(), manual);
    }

    #[test]
    fn other_managers_profile_paths_are_disabled_for_vanilla() {
        let other = STOCK_GAMEINFO.replace(
            "\t\t\tGame\t\t\t\tcitadel\n",
            "\t\t\tGame\t\t\t\tcitadel/addons/profile_default\n\t\t\tMod\t\t\t\tcitadel\n\t\t\tGame\t\t\t\tcitadel\n",
        );
        assert!(!inspect(&other).unwrap().patched, "only citadel/addons itself counts");
        let patched = patch(&other).unwrap().unwrap();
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
        let patched = patch(&quoted).unwrap().unwrap();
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
        let patched = patch(&tricky).unwrap().unwrap();
        assert!(inspect(&patched).unwrap().patched);
        assert_eq!(unpatch(&patched).unwrap().unwrap(), tricky);
    }

    #[test]
    fn damaged_marker_block_is_repaired() {
        let patched = patch(STOCK_GAMEINFO).unwrap().unwrap();
        // Simulate a user deleting the end marker.
        let damaged: String = patched
            .lines()
            .filter(|l| !l.trim().starts_with("// <<< DCMM"))
            .map(|l| format!("{l}\n"))
            .collect();
        let repaired = patch(&damaged).unwrap().unwrap();
        // The orphaned begin marker is dropped; the entries themselves stay and
        // keep working (they are now treated like hand-written ones).
        let status = inspect(&repaired).unwrap();
        assert!(status.patched && status.manual && !status.managed);
        assert_eq!(repaired.matches("// >>> DCMM").count(), 0);
        assert_eq!(patch(&repaired).unwrap(), None);
        assert!(!inspect(&unpatch(&repaired).unwrap().unwrap()).unwrap().patched);
    }

    #[test]
    fn missing_or_unclosed_block_is_an_error() {
        assert_eq!(patch("\"GameInfo\"\n{\n}\n").unwrap_err().code(), "gameinfo");
        assert!(patch("FileSystem { SearchPaths { Game citadel ").is_err());
    }

    #[test]
    fn empty_block_still_gets_patched() {
        let text = "GameInfo\n{\n\tFileSystem\n\t{\n\t\tSearchPaths\n\t\t{\n\t\t}\n\t}\n}\n";
        let patched = patch(text).unwrap().unwrap();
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
}
