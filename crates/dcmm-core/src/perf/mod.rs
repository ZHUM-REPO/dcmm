//! Performance configs: tunings of `gameinfo.gi` that players share. They
//! change values in its `ConVars` block and, if wanted, in some engine
//! sections.
//!
//! The game's own file is edited in place, next to the search paths that
//! [`crate::gameinfo`] takes care of: a line whose value changes is turned
//! into a comment, and the new values stand between two marker comments at
//! the end of the block they belong to. Taking a config out again gives back
//! the file byte for byte. A game update replaces the file and the config
//! with it, so it is put in again before every launch.
//!
//! A config can carry video settings along as well; [`crate::video`] puts
//! those into the game's `video.txt`.

mod former;
mod outside;
mod read;
mod saved;
#[cfg(test)]
mod tests;
mod text;

pub use outside::Outside;
pub use read::*;
pub use saved::*;
use text::*;

use crate::error::{Error, Result};
use crate::gameinfo;
use crate::manager::Manager;
use crate::util;
use crate::video::{self, Keeper, VideoView};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The first of DCMM's lines in a block; the config's name follows.
const BEGIN: &str = "// >>> Performance config (DCMM): ";
const END: &str = "// <<< Performance config (DCMM)";
/// In front of a line of the game's that is switched off.
const OFF: &str = "// DCMM-PERF-OFF ";

/// The sections outside `ConVars` a config may change. Everything else in
/// the file (search paths, languages, tools) is none of its business.
pub const ENGINE_SECTIONS: [&str; 7] = ["Engine2", "MaterialSystem2", "NetworkSystem", "Particles", "RenderSystem", "SceneSystem", "WorldRenderer"];

/// More than any config has; a text beyond this is something else.
const MAX_SETTINGS: usize = 4000;
const MAX_TEXT: usize = 2 * 1024 * 1024;

// ---------------------------------------------------------------------------
// Configs
// ---------------------------------------------------------------------------

/// A console variable and its value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Setting {
    pub name: String,
    pub value: String,
    /// Written as a block with these besides `default`, such as `min`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<(String, String)>,
}

impl Setting {
    /// Its name as a video setting of a config, where a setting for
    /// `gameinfo.gi` can have the same one: `video/fps_max`.
    pub(crate) fn video_name(&self) -> String {
        format!("video/{}", self.name)
    }
}

/// A value outside `ConVars`: the names of the blocks around it and its own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineSetting {
    pub path: Vec<String>,
    pub value: String,
}

impl EngineSetting {
    /// `RenderSystem/SwapChainSampleableDepth`
    pub fn name(&self) -> String {
        self.path.join("/")
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub id: String,
    pub name: String,
    pub author: Option<String>,
    /// Where it comes from.
    pub page: Option<String>,
    pub added_at: i64,
    pub settings: Vec<Setting>,
    pub engine: Vec<EngineSetting>,
    /// The engine sections are written as well.
    pub engine_on: bool,
    /// Settings for the game's `video.txt`.
    pub video: Vec<Setting>,
    /// They are written as well.
    pub video_on: bool,
    /// Names of settings (and of engine settings) that are left out.
    pub off: Vec<String>,
    /// What the settings that were given another value came with, by their
    /// names.
    pub came: BTreeMap<String, String>,
}

impl Config {
    fn is_on(&self, name: &str) -> bool {
        !self.off.iter().any(|o| o.eq_ignore_ascii_case(name))
    }

    /// The video settings that are written.
    fn video_wanted(&self) -> Vec<Setting> {
        self.video.iter().filter(|s| self.video_on && self.is_on(&s.video_name())).cloned().collect()
    }

    /// Its name as it can stand in a comment.
    fn label(&self) -> String {
        let label: String = self.name.chars().filter(|c| !c.is_control()).take(80).collect();
        if label.trim().is_empty() { "unnamed".into() } else { label.trim().to_string() }
    }
}

/// `name value` lines, as in autoexec.cfg.
fn read_lines(text: &str) -> Found {
    let mut found = Found::default();
    for line in text.lines() {
        for command in commands_of(line) {
            match &command[..] {
                [name, value] if is_name(name) && is_value(value) && !COMMANDS.contains(&name.to_ascii_lowercase().as_str()) => {
                    put(&mut found.settings, Setting { name: name.clone(), value: value.clone(), more: Vec::new() });
                }
                [] => {}
                words => found.left_out.push(words.join(" ").chars().take(80).collect()),
            }
        }
    }
    found
}

/// The commands of a line (`;` separates them), each split into its words.
fn commands_of(line: &str) -> Vec<Vec<String>> {
    let mut commands = vec![Vec::new()];
    let mut word: Option<String> = None;
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        let last = commands.last_mut().expect("there is always one");
        match c {
            '"' => {
                if quoted || word.is_some() {
                    last.extend(word.take());
                }
                quoted = !quoted;
                if quoted {
                    word = Some(String::new());
                }
            }
            _ if quoted => word.get_or_insert_with(String::new).push(c),
            '/' if chars.peek() == Some(&'/') => break,
            ';' => {
                last.extend(word.take());
                commands.push(Vec::new());
            }
            c if c.is_whitespace() => last.extend(word.take()),
            c => word.get_or_insert_with(String::new).push(c),
        }
    }
    if let Some(last) = commands.last_mut() {
        last.extend(word.take());
    }
    commands.retain(|c| !c.is_empty());
    commands
}

// ---------------------------------------------------------------------------
// Into the game's file and out of it
// ---------------------------------------------------------------------------

/// The game's file with a config in it.
#[derive(Debug, Clone, PartialEq)]
pub struct Applied {
    pub text: String,
    /// Settings that were written; the others had their value already.
    pub written: usize,
    /// Settings there is no place for in this version of the file.
    pub skipped: Vec<String>,
}

/// The name of the config that is in the file.
pub fn applied(text: &str) -> Option<&str> {
    text.lines().find_map(|l| l.trim_start().strip_prefix(BEGIN)).map(str::trim)
}

/// The file without any config of DCMM's.
pub fn remove(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut ours = false;
    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        if ours {
            ours = trimmed != END;
        } else if trimmed.starts_with(BEGIN.trim_end()) {
            // Without its end the block is damaged: only this line goes.
            let from = line.as_ptr() as usize - text.as_ptr() as usize + line.len();
            ours = text[from..].lines().any(|l| l.trim() == END);
        } else if trimmed != END {
            out.push_str(line.strip_prefix(OFF).unwrap_or(line));
        }
    }
    out
}

/// Where the line with this byte starts.
fn line_start(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |n| n + 1)
}

/// The starts of the lines an entry stands on, if nothing else does.
fn own_lines(text: &str, node: &Node) -> Option<Vec<usize>> {
    let first = line_start(text, node.start);
    let after = &text[node.end..text[node.end..].find('\n').map_or(text.len(), |n| node.end + n)];
    let after = after.trim();
    let alone = text[first..node.start].trim().is_empty() && (after.is_empty() || after.starts_with("//") || after.starts_with("[$") || after.starts_with("[!$"));
    alone.then(|| std::iter::once(first).chain(text[first..node.end].match_indices('\n').map(|(n, _)| first + n + 1)).collect())
}

/// Puts a config into the game's file (taking another one out first).
pub fn apply(text: &str, config: &Config) -> Result<Applied> {
    let base = remove(text);
    let nodes = parse(&base)?;
    let game = inside(&nodes);
    let (convars, convars_close) = find(game, "ConVars").and_then(Node::block).ok_or_else(|| Error::GameInfo("no ConVars block was found; verify the game files in Steam".into()))?;
    let eol = if base.contains("\r\n") { "\r\n" } else { "\n" };

    let mut skipped = Vec::new();
    let mut written = 0;
    // Starts of the game's lines that are switched off.
    let mut off: Vec<usize> = Vec::new();
    // New lines by the `}` they go in front of.
    let mut added: Vec<(usize, Vec<String>)> = vec![(convars_close, Vec::new())];

    // A name that is there twice counts once, with its last value.
    let last = |s: &Setting| config.settings.iter().rev().find(|o| o.name.eq_ignore_ascii_case(&s.name)).is_some_and(|o| std::ptr::eq(o, s));
    for setting in config.settings.iter().filter(|s| config.is_on(&s.name) && last(s)) {
        if !is_name(&setting.name) || !is_value(&setting.value) {
            skipped.push(setting.name.clone());
            continue;
        }
        let theirs: Vec<&Node> = convars.iter().filter(|n| n.key.eq_ignore_ascii_case(&setting.name)).collect();
        if setting.more.is_empty() && theirs.last().and_then(|n| n.setting()) == Some(setting.value.as_str()) {
            continue;
        }
        let Some(lines) = theirs.iter().map(|n| own_lines(&base, n)).collect::<Option<Vec<_>>>() else {
            skipped.push(setting.name.clone());
            continue;
        };
        off.extend(lines.into_iter().flatten());
        // A variable with limits keeps them; the config's own come first.
        let mut more = setting.more.clone();
        if more.is_empty() {
            more = theirs.last().and_then(|n| n.block()).map_or_else(Vec::new, |(parts, _)| {
                parts.iter().filter(|p| !p.key.eq_ignore_ascii_case("default")).filter_map(|p| match &p.value { Value::Text(text) => Some((p.key.clone(), text.clone())), Value::Block { .. } => None }).collect()
            });
        }
        let lines = &mut added[0].1;
        if more.is_empty() {
            lines.push(format!("\"{}\"\t\"{}\"", setting.name, setting.value));
        } else {
            lines.push(format!("\"{}\"", setting.name));
            lines.push("{".into());
            lines.push(format!("\t\"default\"\t\"{}\"", setting.value));
            lines.extend(more.iter().filter(|(k, v)| is_name_of_part(k) && is_value(v)).map(|(k, v)| format!("\t\"{k}\"\t\"{v}\"")));
            lines.push("}".into());
        }
        written += 1;
    }

    for setting in config.engine.iter().filter(|s| config.engine_on && config.is_on(&s.name())) {
        let known = setting.path.first().is_some_and(|s| ENGINE_SECTIONS.iter().any(|e| e.eq_ignore_ascii_case(s)));
        let (Some((key, blocks)), true) = (setting.path.split_last(), known && is_value(&setting.value) && setting.path.iter().all(|p| is_name_of_part(p))) else {
            skipped.push(setting.name());
            continue;
        };
        // Down to the block it belongs into.
        let place = blocks.iter().try_fold((game, 0usize), |(nodes, _), name| find(nodes, name).and_then(Node::block));
        let Some((nodes, close)) = place.filter(|_| !blocks.is_empty()) else {
            skipped.push(setting.name());
            continue;
        };
        let theirs: Vec<&Node> = nodes.iter().filter(|n| n.key.eq_ignore_ascii_case(key)).collect();
        match &theirs[..] {
            [] => {}
            [one] if one.block().is_none() => {
                if one.setting() == Some(setting.value.as_str()) {
                    continue;
                }
                let Some(lines) = own_lines(&base, one) else {
                    skipped.push(setting.name());
                    continue;
                };
                off.extend(lines);
            }
            _ => {
                skipped.push(setting.name());
                continue;
            }
        }
        let line = format!("\"{key}\"\t\"{}\"", setting.value);
        match added.iter_mut().find(|(at, _)| *at == close) {
            Some((_, lines)) => lines.push(line),
            None => added.push((close, vec![line])),
        }
        written += 1;
    }

    // From the end of the file to its start, so every place stays valid.
    off.sort_unstable();
    off.dedup();
    let mut edits: Vec<(usize, String)> = off.into_iter().map(|at| (at, OFF.to_string())).collect();
    for (close, lines) in added.into_iter().filter(|(_, lines)| !lines.is_empty()) {
        let start = line_start(&base, close);
        let before = &base[start..close];
        let alone = before.trim().is_empty();
        let indent = format!("{}\t", if alone { before } else { "" });
        let mut block = String::new();
        if !alone {
            block.push_str(eol);
        }
        for line in std::iter::once(format!("{BEGIN}{}", config.label())).chain(lines).chain([END.to_string()]) {
            block.push_str(&indent);
            block.push_str(&line);
            block.push_str(eol);
        }
        edits.push((if alone { start } else { close }, block));
    }
    edits.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    let mut out = base.clone();
    for (at, edit) in edits {
        out.insert_str(at, &edit);
    }
    check(&base, &out, config, &skipped)?;
    Ok(Applied { text: out, written, skipped })
}

/// Nothing is written that does not read back as meant.
fn check(base: &str, edited: &str, config: &Config, skipped: &[String]) -> Result<()> {
    let failed = || Error::GameInfo("internal check failed after editing; the file was left untouched".into());
    let nodes = parse(edited).map_err(|_| failed())?;
    let convars = find(inside(&nodes), "ConVars").and_then(Node::block).ok_or_else(failed)?.0;
    let wanted = |name: &str| config.settings.iter().rev().find(|s| s.name.eq_ignore_ascii_case(name)).map(|s| s.value.as_str());
    let holds = config.settings.iter().filter(|s| config.is_on(&s.name) && !skipped.contains(&s.name)).all(|s| find(convars, &s.name).and_then(Node::setting) == wanted(&s.name));
    if !holds || (remove(edited) != base && !base_without_line_end(base, edited)) {
        return Err(failed());
    }
    Ok(())
}

/// A block whose `}` shares its line got a line break of its own; taking the
/// config out leaves that break behind, which changes nothing for the game.
fn base_without_line_end(base: &str, edited: &str) -> bool {
    let bare = |t: &str| t.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    bare(&remove(edited)) == bare(base)
}

/// One setting of a config next to the game's own value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    pub name: String,
    pub value: String,
    /// What the game's file says; `None`: it does not mention it.
    pub game: Option<String>,
    pub on: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rows {
    pub settings: Vec<Row>,
    pub engine: Vec<Row>,
    /// By their bare names, next to the values of the game's `video.txt`.
    pub video: Vec<Row>,
}

/// A config's settings next to the values of the game's own files: its
/// `gameinfo.gi` and what its `video.txt` holds.
pub fn compare(config: &Config, game: &str, video: &[(String, String)]) -> Result<Rows> {
    let nodes = parse(&remove(game))?;
    let nodes = inside(&nodes);
    let convars = find(nodes, "ConVars").and_then(Node::block).map_or(&[][..], |(inner, _)| inner);
    let settings = config
        .settings
        .iter()
        .map(|s| Row { name: s.name.clone(), value: s.value.clone(), game: find(convars, &s.name).and_then(Node::setting).map(str::to_string), on: config.is_on(&s.name) })
        .collect();
    let engine = config
        .engine
        .iter()
        .map(|s| {
            let theirs = s.path.split_last().and_then(|(key, blocks)| {
                let (inner, _) = blocks.iter().try_fold((nodes, 0usize), |(nodes, _), name| find(nodes, name).and_then(Node::block))?;
                find(inner, key).filter(|n| n.block().is_none())?.setting().map(str::to_string)
            });
            Row { name: s.name(), value: s.value.clone(), game: theirs, on: config.is_on(&s.name()) }
        })
        .collect();
    let video = config.video.iter().map(|s| Row { name: s.name.clone(), value: s.value.clone(), game: video::value_of(video, &s.name).map(str::to_string), on: config.is_on(&s.video_name()) }).collect();
    Ok(Rows { settings, engine, video })
}

/// A config as a `ConVars` block (and what belongs to it) somebody else can
/// paste, with only what is switched on.
pub fn export(config: &Config) -> String {
    let mut out = format!("// {}\n", config.label());
    if let Some(author) = config.author.as_deref().filter(|a| is_value(a)) {
        out.push_str(&format!("// by {author}\n"));
    }
    out.push_str("ConVars\n{\n");
    for s in config.settings.iter().filter(|s| config.is_on(&s.name)) {
        if s.more.is_empty() {
            out.push_str(&format!("\t\"{}\"\t\"{}\"\n", s.name, s.value));
        } else {
            out.push_str(&format!("\t\"{}\"\n\t{{\n\t\t\"default\"\t\"{}\"\n", s.name, s.value));
            for (key, value) in &s.more {
                out.push_str(&format!("\t\t\"{key}\"\t\"{value}\"\n"));
            }
            out.push_str("\t}\n");
        }
    }
    out.push_str("}\n");
    let engine: Vec<&EngineSetting> = config.engine.iter().filter(|s| config.engine_on && config.is_on(&s.name())).collect();
    for section in ENGINE_SECTIONS {
        let mut mine: Vec<&EngineSetting> = engine.iter().copied().filter(|s| s.path[0].eq_ignore_ascii_case(section)).collect();
        if mine.is_empty() {
            continue;
        }
        mine.sort_by(|a, b| a.path[..a.path.len() - 1].cmp(&b.path[..b.path.len() - 1]));
        // Blocks are opened and closed as the paths change.
        let mut open: Vec<String> = Vec::new();
        for s in mine {
            let (key, blocks) = s.path.split_last().expect("a path has a key");
            let shared = open.iter().zip(blocks).take_while(|(a, b)| a == b).count();
            while open.len() > shared {
                open.pop();
                out.push_str(&format!("{}}}\n", "\t".repeat(open.len())));
            }
            for name in &blocks[shared..] {
                let indent = "\t".repeat(open.len());
                out.push_str(&format!("{indent}{name}\n{indent}{{\n"));
                open.push(name.clone());
            }
            out.push_str(&format!("{}\"{key}\"\t\"{}\"\n", "\t".repeat(open.len()), s.value));
        }
        while open.pop().is_some() {
            out.push_str(&format!("{}}}\n", "\t".repeat(open.len())));
        }
    }
    out.push_str(&video::export(config.video_wanted().iter()));
    out
}
