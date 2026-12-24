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
// Reading the format
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
struct Node {
    key: String,
    /// From the first byte of the key to the last one of the value.
    start: usize,
    end: usize,
    value: Value,
}

#[derive(Debug, Clone, PartialEq)]
enum Value {
    Text(String),
    /// `close` is where the block's `}` stands.
    Block { nodes: Vec<Node>, close: usize },
}

enum Token {
    Word { text: String, start: usize, end: usize },
    Open,
    Close(usize),
}

struct Tokens<'a> {
    text: &'a str,
    pos: usize,
}

impl Tokens<'_> {
    fn next(&mut self) -> Result<Option<Token>> {
        let bytes = self.text.as_bytes();
        loop {
            let Some(&c) = bytes.get(self.pos) else { return Ok(None) };
            let start = self.pos;
            match c {
                c if c.is_ascii_whitespace() => self.pos += 1,
                b'/' if bytes.get(start + 1) == Some(&b'/') => {
                    self.pos = self.text[start..].find('\n').map_or(bytes.len(), |n| start + n);
                }
                b'{' => {
                    self.pos += 1;
                    return Ok(Some(Token::Open));
                }
                b'}' => {
                    self.pos += 1;
                    return Ok(Some(Token::Close(start)));
                }
                b'"' => {
                    let mut end = start + 1;
                    while let Some(&b) = bytes.get(end) {
                        match b {
                            b'"' => break,
                            b'\\' if matches!(bytes.get(end + 1), Some(b'"' | b'\\')) => end += 2,
                            b'\n' => return Err(self.broken(start, "a quote is not closed on its line")),
                            _ => end += 1,
                        }
                    }
                    if end >= bytes.len() {
                        return Err(self.broken(start, "a quote is never closed"));
                    }
                    self.pos = end + 1;
                    return Ok(Some(Token::Word { text: self.text[start + 1..end].to_string(), start, end: end + 1 }));
                }
                _ => {
                    let mut end = start;
                    while let Some(&b) = bytes.get(end) {
                        if b.is_ascii_whitespace() || matches!(b, b'{' | b'}' | b'"') || (b == b'/' && bytes.get(end + 1) == Some(&b'/')) {
                            break;
                        }
                        end += 1;
                    }
                    self.pos = end;
                    let word = &self.text[start..end];
                    // `[$WIN32]` after a value: for which system it counts.
                    if word.starts_with("[$") || word.starts_with("[!$") {
                        continue;
                    }
                    return Ok(Some(Token::Word { text: word.to_string(), start, end }));
                }
            }
        }
    }

    fn broken(&self, at: usize, what: &str) -> Error {
        Error::GameInfo(format!("line {}: {what}", self.text[..at.min(self.text.len())].matches('\n').count() + 1))
    }
}

/// Reads a whole text: its keys with their values and blocks.
fn parse(text: &str) -> Result<Vec<Node>> {
    let mut tokens = Tokens { text, pos: 0 };
    let (nodes, close) = parse_block(&mut tokens, 0)?;
    match close {
        Some(at) => Err(tokens.broken(at, "a } too many")),
        None => Ok(nodes),
    }
}

/// The nodes up to the block's `}` (and where that is), or to the end.
fn parse_block(tokens: &mut Tokens, depth: usize) -> Result<(Vec<Node>, Option<usize>)> {
    if depth > 32 {
        return Err(tokens.broken(tokens.pos, "blocks inside blocks without end"));
    }
    let mut nodes = Vec::new();
    loop {
        let (key, start, key_end) = match tokens.next()? {
            None => return Ok((nodes, None)),
            Some(Token::Close(at)) => return Ok((nodes, Some(at))),
            Some(Token::Open) => return Err(tokens.broken(tokens.pos - 1, "a { without a name in front")),
            Some(Token::Word { text, start, end }) => (text, start, end),
        };
        match tokens.next()? {
            Some(Token::Word { text, end, .. }) => nodes.push(Node { key, start, end, value: Value::Text(text) }),
            Some(Token::Open) => {
                let (inner, close) = parse_block(tokens, depth + 1)?;
                let Some(close) = close else { return Err(tokens.broken(start, &format!("the block {key} is never closed"))) };
                nodes.push(Node { key, start, end: close + 1, value: Value::Block { nodes: inner, close } });
            }
            Some(Token::Close(_)) | None => return Err(tokens.broken(key_end, &format!("{key} has no value"))),
        }
    }
}

impl Node {
    fn block(&self) -> Option<(&[Node], usize)> {
        match &self.value {
            Value::Block { nodes, close } => Some((nodes, *close)),
            Value::Text(_) => None,
        }
    }

    /// The value a console variable has with this entry: its text, or the
    /// `default` of its block.
    fn setting(&self) -> Option<&str> {
        match &self.value {
            Value::Text(text) => Some(text),
            Value::Block { nodes, .. } => nodes.iter().rev().find(|n| n.key.eq_ignore_ascii_case("default")).and_then(|n| match &n.value {
                Value::Text(text) => Some(text.as_str()),
                Value::Block { .. } => None,
            }),
        }
    }
}

fn find<'a>(nodes: &'a [Node], key: &str) -> Option<&'a Node> {
    nodes.iter().rev().find(|n| n.key.eq_ignore_ascii_case(key))
}

/// The contents of the `GameInfo` block, or the nodes themselves when a text
/// starts further inside.
fn inside(nodes: &[Node]) -> &[Node] {
    match nodes {
        [only] if only.key.eq_ignore_ascii_case("GameInfo") => only.block().map_or(nodes, |(inner, _)| inner),
        _ => nodes,
    }
}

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

/// What was found in a text somebody shared.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Found {
    pub settings: Vec<Setting>,
    pub engine: Vec<EngineSetting>,
    /// From a `video.txt`.
    pub video: Vec<Setting>,
    /// Lines that are no settings, such as key binds, and the lines of a
    /// `video.txt` that are about the author's screen and graphics card.
    pub left_out: Vec<String>,
    /// It was a whole gameinfo.gi: only what differs from the game's file
    /// was taken.
    pub whole_file: bool,
}

/// Console commands, which `gameinfo.gi` has no place for.
const COMMANDS: [&str; 34] = [
    "alias", "bind", "bindtoggle", "changelevel", "clear", "con_logfile", "connect", "disconnect", "echo", "exec", "exec_async", "execifexists", "execwithwhitelist", "exit", "gamemenucommand", "hideconsole", "host_writeconfig",
    "incrementvar", "kill", "map", "mm_dota_say", "multvar", "play", "playvol", "quit", "record", "retry", "say", "say_team", "showconsole", "sizeup", "toggle", "unbind", "unbindall",
];

/// A console variable's name, as the engine allows them.
pub fn is_name(name: &str) -> bool {
    (2..=128).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'@' | b'-')) && name.bytes().any(|b| b.is_ascii_alphabetic()) && !name.starts_with('-')
}

/// A value that can be written between quotes on one line.
pub fn is_value(value: &str) -> bool {
    value.len() <= 256 && !value.chars().any(|c| c == '"' || c == '\\' || c.is_control())
}

/// Reads settings from anything players share: a whole `gameinfo.gi`, its
/// `ConVars` block, or the lines of a `.cfg` file. `game` is the game's own
/// file, for telling what a whole file changes.
pub fn read(text: &str, game: Option<&str>) -> Result<Found> {
    if text.len() > MAX_TEXT {
        return Err(Error::invalid("This text is too long for a performance config."));
    }
    let shared = video::take(&remove(text.trim_start_matches('\u{feff}')));
    let mut found = if shared.rest.contains('{') { read_blocks(&shared.rest, game)? } else { read_lines(&shared.rest) };
    found.video = shared.settings;
    found.left_out.extend(shared.of_the_pc);
    if found.settings.is_empty() && found.engine.is_empty() && found.video.is_empty() {
        return Err(Error::invalid(if found.whole_file {
            "This gameinfo.gi changes no settings compared with your game's file."
        } else {
            "No settings were found. Paste a gameinfo.gi, its ConVars block, a video.txt, or lines such as \"fps_max 240\"."
        }));
    }
    if found.settings.len() + found.engine.len() + found.video.len() > MAX_SETTINGS {
        return Err(Error::invalid("This text has more settings than a performance config can have."));
    }
    Ok(found)
}

/// Adds a setting; the last one of a name counts, as in the game.
fn put(list: &mut Vec<Setting>, setting: Setting) {
    list.retain(|s| !s.name.eq_ignore_ascii_case(&setting.name));
    list.push(setting);
}

fn read_blocks(text: &str, game: Option<&str>) -> Result<Found> {
    // A block copied without its name.
    let body = text.trim();
    let nodes = match body.strip_prefix('{').and_then(|b| b.strip_suffix('}')) {
        Some(inner) => parse(inner)?,
        None => parse(text)?,
    };
    let whole_file = matches!(&nodes[..], [only] if only.key.eq_ignore_ascii_case("GameInfo"));
    let nodes = inside(&nodes);
    let game_nodes = game.map(|g| parse(&remove(g))).transpose()?;
    let game_nodes: &[Node] = game_nodes.as_deref().map(inside).unwrap_or(&[]);

    let mut found = Found { whole_file, ..Found::default() };
    let sections = nodes.iter().any(|n| n.key.eq_ignore_ascii_case("ConVars") || ENGINE_SECTIONS.iter().any(|s| s.eq_ignore_ascii_case(&n.key)));
    let convars: Vec<&Node> = if sections { nodes.iter().filter(|n| n.key.eq_ignore_ascii_case("ConVars")).filter_map(Node::block).flat_map(|(inner, _)| inner).collect() } else { nodes.iter().collect() };
    let stock = find(game_nodes, "ConVars").and_then(Node::block).map_or(&[][..], |(inner, _)| inner);
    for node in convars {
        let value = node.setting().filter(|v| is_value(v));
        let (Some(value), true) = (value, is_name(&node.key)) else {
            found.left_out.push(node.key.chars().take(80).collect());
            continue;
        };
        if whole_file && find(stock, &node.key).and_then(Node::setting) == Some(value) {
            continue;
        }
        let more = node.block().map_or_else(Vec::new, |(inner, _)| {
            inner
                .iter()
                .filter(|n| !n.key.eq_ignore_ascii_case("default") && is_name_of_part(&n.key))
                .filter_map(|n| match &n.value {
                    Value::Text(text) if is_value(text) => Some((n.key.clone(), text.clone())),
                    _ => None,
                })
                .collect()
        });
        put(&mut found.settings, Setting { name: node.key.clone(), value: value.to_string(), more });
    }
    for section in ENGINE_SECTIONS {
        if let Some(node) = nodes.iter().rev().find(|n| n.key.eq_ignore_ascii_case(section)) {
            read_engine(node, &mut vec![section.to_string()], find(game_nodes, section), &mut found.engine);
        }
    }
    Ok(found)
}

/// `min`, `max`, `version`: what stands in a variable's block.
fn is_name_of_part(key: &str) -> bool {
    !key.is_empty() && key.len() <= 40 && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// The values of a section that differ from the game's. Keys that are there
/// more than once are lists, which cannot be told apart, and are left alone.
fn read_engine(node: &Node, path: &mut Vec<String>, game: Option<&Node>, out: &mut Vec<EngineSetting>) {
    let Some((nodes, _)) = node.block() else { return };
    let game_nodes = game.and_then(Node::block).map_or(&[][..], |(inner, _)| inner);
    for inner in nodes {
        let same = |n: &&Node| n.key.eq_ignore_ascii_case(&inner.key);
        if !is_name_of_part(&inner.key) || nodes.iter().filter(same).count() > 1 || game_nodes.iter().filter(same).count() > 1 {
            continue;
        }
        let theirs = find(game_nodes, &inner.key);
        path.push(inner.key.clone());
        match &inner.value {
            Value::Text(value) if is_value(value) => {
                if theirs.and_then(|n| if n.block().is_none() { n.setting() } else { None }) != Some(value.as_str()) {
                    out.push(EngineSetting { path: path.clone(), value: value.clone() });
                }
            }
            Value::Text(_) => {}
            Value::Block { .. } => read_engine(inner, path, theirs, out),
        }
        path.pop();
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

// ---------------------------------------------------------------------------
// The player's configs
// ---------------------------------------------------------------------------

/// Kept in `store/performance.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Saved {
    configs: Vec<Config>,
    /// The one that belongs into the game's file.
    active: Option<String>,
}

/// Whether the chosen config is in the game's file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum InGame {
    /// No config is chosen and none is in the file.
    None,
    Yes,
    /// The file is not as it should be: it was just chosen, or the game was
    /// updated since.
    No,
}

/// What the Performance page shows.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// Newest first.
    pub configs: Vec<Config>,
    pub active: Option<String>,
    pub in_game: InGame,
    /// Settings the active config changes in this version of the game.
    pub written: usize,
    /// Settings it has that the file has no place for.
    pub skipped: Vec<String>,
    /// Why the game's file could not be looked at.
    pub problem: Option<String>,
    /// How its video settings stand.
    pub video: VideoView,
}

/// A change to a kept config; what is `None` stays.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Change {
    pub name: Option<String>,
    pub author: Option<String>,
    pub engine_on: Option<bool>,
    pub off: Option<Vec<String>>,
    pub settings: Option<Vec<Setting>>,
    pub engine: Option<Vec<EngineSetting>>,
    pub video: Option<Vec<Setting>>,
    pub video_on: Option<bool>,
}

/// How many steps the history goes back.
const HISTORY: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Done {
    Added,
    Used,
    TurnedOff,
    Changed,
    Removed,
}

/// Something that was done with the configs, kept so it can be undone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Past {
    id: String,
    at: i64,
    done: Done,
    /// The config it was done with, as it was before.
    config: Config,
    /// Where that one stood in the list.
    place: usize,
    /// The config that was in use before.
    active: Option<String>,
    /// For a change: what it did to the settings.
    #[serde(default)]
    diffs: Vec<Diff>,
}

/// A setting that a change gave another value; `None` is a setting that is
/// not there, or left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Diff {
    pub name: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

/// A step of the history as the page shows it, newest first.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub id: String,
    pub at: i64,
    pub done: Done,
    pub name: String,
    pub diffs: Vec<Diff>,
    /// The config is still among the kept ones.
    pub kept: bool,
    /// The config is as it was before this step, so there is nothing to
    /// bring back.
    pub same: bool,
}

/// What a config writes: the settings that are on, by name.
fn in_force(config: &Config) -> BTreeMap<String, (String, String)> {
    let settings = config.settings.iter().filter(|s| config.is_on(&s.name)).map(|s| (s.name.clone(), s.value.clone()));
    let engine = config.engine.iter().filter(|s| config.engine_on && config.is_on(&s.name())).map(|s| (s.name(), s.value.clone()));
    let video = config.video_wanted().into_iter().map(|s| (s.video_name(), s.value));
    settings.chain(engine).chain(video).map(|(name, value)| (name.to_ascii_lowercase(), (name, value))).collect()
}

fn diffs(before: &Config, after: &Config) -> Vec<Diff> {
    let (old, new) = (in_force(before), in_force(after));
    let names: std::collections::BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    names
        .into_iter()
        .filter(|n| old.get(*n).map(|v| &v.1) != new.get(*n).map(|v| &v.1))
        .map(|n| Diff { name: new.get(n).or(old.get(n)).expect("it is in one of them").0.clone(), before: old.get(n).map(|v| v.1.clone()), after: new.get(n).map(|v| v.1.clone()) })
        .collect()
}

/// Every name and value of a config can stand in the game's file.
fn writable(config: &Config) -> Result<()> {
    let bad = config
        .settings
        .iter()
        .chain(&config.video)
        .find(|s| !is_name(&s.name) || !is_value(&s.value))
        .map(|s| s.name.clone())
        .or_else(|| config.engine.iter().find(|s| s.path.len() < 2 || !s.path.iter().all(|p| is_name_of_part(p)) || !is_value(&s.value)).map(EngineSetting::name));
    match bad {
        Some(name) => Err(Error::invalid(format!("\"{name}\" cannot be written into the game's file with that value."))),
        None if config.settings.len() + config.engine.len() + config.video.len() > MAX_SETTINGS => Err(Error::invalid("A performance config cannot have that many settings.")),
        None => Ok(()),
    }
}

/// What the changed settings of a config came with: known from before, or
/// the value they had until this change.
fn came(before: &Config, now: &Config) -> BTreeMap<String, String> {
    let values = |c: &Config| -> BTreeMap<String, String> { c.settings.iter().map(|s| (s.name.clone(), s.value.clone())).chain(c.engine.iter().map(|s| (s.name(), s.value.clone()))).chain(c.video.iter().map(|s| (s.video_name(), s.value.clone()))).collect() };
    let old = values(before);
    values(now)
        .into_iter()
        .filter_map(|(name, value)| {
            let first = before.came.get(&name).or_else(|| old.get(&name))?;
            (*first != value).then(|| (name, first.clone()))
        })
        .collect()
}

impl Manager {
    fn perf_file(&self) -> std::path::PathBuf {
        self.paths.store_dir().join("performance.json")
    }

    fn perf_saved(&self) -> Saved {
        util::read_json(&self.perf_file())
            .unwrap_or_else(|e| {
                log::warn!("the saved performance configs could not be read: {e}");
                None
            })
            .unwrap_or_default()
    }

    fn perf_save(&self, saved: &Saved) -> Result<()> {
        util::write_json(&self.perf_file(), saved)
    }

    fn perf_history_file(&self) -> std::path::PathBuf {
        self.paths.store_dir().join("performance-history.json")
    }

    /// Oldest first.
    fn perf_past(&self) -> Vec<Past> {
        util::read_json(&self.perf_history_file())
            .unwrap_or_else(|e| {
                log::warn!("the history of the performance configs could not be read: {e}");
                None
            })
            .unwrap_or_default()
    }

    /// Notes what is about to be done with a config. Without the note there
    /// is no undo, but that is no reason to stop.
    fn perf_note(&self, done: Done, config: &Config, place: usize, active: Option<&str>, diffs: Vec<Diff>) {
        let mut past = self.perf_past();
        past.push(Past { id: util::new_id("step"), at: util::now_unix(), done, config: config.clone(), place, active: active.map(str::to_string), diffs });
        let over = past.len().saturating_sub(HISTORY);
        past.drain(..over);
        if let Err(e) = util::write_json(&self.perf_history_file(), &past) {
            log::warn!("the history of the performance configs could not be written: {e}");
        }
    }

    /// What was done with the configs, newest first.
    pub fn perf_history(&self) -> Vec<Step> {
        let saved = self.perf_saved();
        self.perf_past()
            .into_iter()
            .rev()
            .map(|p| {
                let now = saved.configs.iter().find(|c| c.id == p.config.id);
                Step { kept: now.is_some(), same: now.is_some_and(|c| c.settings == p.config.settings && diffs(c, &p.config).is_empty()), id: p.id, at: p.at, done: p.done, name: p.config.name, diffs: p.diffs }
            })
            .collect()
    }

    /// Takes the last step back. What it was, for the message.
    pub fn perf_undo(&mut self) -> Result<Step> {
        let step = self.perf_history().into_iter().next().ok_or_else(|| Error::invalid("There is nothing to undo."))?;
        let mut past = self.perf_past();
        let last = past.pop().ok_or_else(|| Error::invalid("There is nothing to undo."))?;
        let mut saved = self.perf_saved();
        let at = saved.configs.iter().position(|c| c.id == last.config.id);
        match (last.done, at) {
            (Done::Added, Some(at)) => {
                saved.configs.remove(at);
            }
            (Done::Changed, Some(at)) => saved.configs[at] = last.config.clone(),
            (Done::Changed | Done::Removed, None) => saved.configs.insert(last.place.min(saved.configs.len()), last.config.clone()),
            _ => {}
        }
        // A change does not touch which one is in use.
        if last.done != Done::Changed {
            saved.active = last.active.clone();
        }
        saved.active = saved.active.filter(|id| saved.configs.iter().any(|c| &c.id == id));
        log::info!("performance configs: took back that \"{}\" was {:?}", last.config.name, last.done);
        self.perf_save(&saved)?;
        util::write_json(&self.perf_history_file(), &past)?;
        Ok(step)
    }

    /// Gives a config the settings it had before a step of the history, or
    /// brings a deleted one back. This is a step of its own.
    pub fn perf_back(&mut self, step: &str) -> Result<Config> {
        let past = self.perf_past().into_iter().find(|p| p.id == step).ok_or_else(|| Error::invalid("This step is no longer in the history."))?;
        let mut saved = self.perf_saved();
        let config = match saved.configs.iter_mut().find(|c| c.id == past.config.id) {
            Some(now) => {
                let before = now.clone();
                // Its name and author stay as they are today.
                *now = Config { name: now.name.clone(), author: now.author.clone(), ..past.config };
                let now = now.clone();
                let place = saved.configs.iter().position(|c| c.id == now.id).unwrap_or(0);
                self.perf_note(Done::Changed, &before, place, saved.active.as_deref(), diffs(&before, &now));
                now
            }
            None => {
                self.perf_note(Done::Added, &past.config, 0, saved.active.as_deref(), Vec::new());
                saved.configs.insert(past.place.min(saved.configs.len()), past.config.clone());
                past.config
            }
        };
        log::info!("performance config \"{}\" is back as it was: {} setting(s)", config.name, config.settings.len());
        self.perf_save(&saved)?;
        Ok(config)
    }

    /// The configs, and how the chosen one stands in the game's file.
    pub fn perf_view(&mut self) -> View {
        let saved = self.perf_saved();
        let chosen = saved.active.as_ref().and_then(|id| saved.configs.iter().find(|c| &c.id == id));
        let looked = self.game().and_then(|game| gameinfo::text_of(&game)).and_then(|text| match chosen {
            Some(config) => apply(&text, config).map(|done| (done.text == text, done.written, done.skipped)),
            None => Ok((applied(&text).is_none(), 0, Vec::new())),
        });
        let (in_game, written, skipped, problem) = match looked {
            Ok((true, written, skipped)) => (if chosen.is_some() { InGame::Yes } else { InGame::None }, written, skipped, None),
            Ok((false, written, skipped)) => (InGame::No, written, skipped, None),
            Err(e) => (if chosen.is_some() { InGame::No } else { InGame::None }, 0, Vec::new(), Some(e.to_string())),
        };
        let file = self.video_file();
        let video = self.video_keeper().view(file.as_deref(), &chosen.map(Config::video_wanted).unwrap_or_default());
        // Without a video.txt there is nothing to wait for but the game.
        let in_game = if video.waiting && video.file { InGame::No } else { in_game };
        View { active: chosen.map(|c| c.id.clone()), configs: saved.configs, in_game, written, skipped, problem, video }
    }

    /// The `video.txt` the game reads.
    pub fn video_file(&mut self) -> Option<std::path::PathBuf> {
        let game = self.game().ok()?;
        // A game chosen by hand can lie in a library of a Steam whose folder
        // was never looked for. Never in tests: that would be the real one.
        let in_library = game.root().ancestors().any(|a| a.file_name().is_some_and(|n| n.eq_ignore_ascii_case("steamapps")));
        let steam = self.steam_root().or_else(|| (in_library && !cfg!(test)).then(|| crate::steam::candidate_steam_roots().into_iter().next()).flatten());
        video::locate(&game, steam.as_deref())
    }

    fn video_keeper(&self) -> Keeper {
        Keeper { record: self.paths.store_dir().join("video.json"), copies: self.paths.backups_dir().join("video") }
    }

    /// The player's own video settings, for a config that has none.
    pub fn video_own(&mut self) -> Vec<Setting> {
        video::own(&video::current(self.video_file().as_deref()))
    }

    /// Settings of the config that the player changed in the game: keep
    /// those, or have the config's written again by the next sync.
    pub fn video_answer(&mut self, names: &[String], keep: bool) -> Result<()> {
        let have = video::current(self.video_file().as_deref());
        self.video_keeper().answer(names, keep, &have)
    }

    /// Puts the player's own `video.txt` back as it was before the first
    /// config, and stops the config in use from writing its settings again.
    pub fn video_restore(&mut self) -> Result<()> {
        if let Some(id) = self.perf_saved().active {
            self.perf_change(&id, Change { video_on: Some(false), ..Change::default() })?;
        }
        self.video_keeper().restore()
    }

    /// The config that is in the game's file and a fingerprint of its lines,
    /// for the crash check.
    pub(crate) fn perf_mark(&mut self) -> Option<(String, String)> {
        let text = gameinfo::text_of(&self.game().ok()?).ok()?;
        let video = self.video_keeper().lines();
        let name = match applied(&text) {
            Some(name) => name.to_string(),
            // One that has nothing but video settings.
            None if !video.is_empty() => self.perf_active_name()?,
            None => return None,
        };
        let ours: Vec<&str> = text.split(BEGIN).skip(1).filter_map(|part| part.split(END).next()).collect();
        Some((name, format!("{:08x}", crc32fast::hash((ours.concat() + &video).as_bytes()))))
    }

    fn perf_active_name(&self) -> Option<String> {
        let saved = self.perf_saved();
        saved.configs.into_iter().find(|c| Some(&c.id) == saved.active.as_ref()).map(|c| c.name)
    }

    /// The game's own file without a config, for reviewing one.
    pub fn perf_game_text(&mut self) -> Result<String> {
        let game = self.game()?;
        Ok(remove(&gameinfo::text_of(&game)?))
    }

    /// Keeps a new config; it is not used before it is chosen. One without
    /// settings is somebody's own, to be filled.
    pub fn perf_add(&mut self, mut config: Config) -> Result<Config> {
        writable(&config)?;
        let mut saved = self.perf_saved();
        config.id = util::new_id("perf");
        config.added_at = util::now_unix();
        config.name = config.label();
        log::info!("performance config \"{}\" kept: {} setting(s), {} engine setting(s)", config.name, config.settings.len(), config.engine.len());
        self.perf_note(Done::Added, &config, 0, saved.active.as_deref(), Vec::new());
        saved.configs.insert(0, config.clone());
        self.perf_save(&saved)?;
        Ok(config)
    }

    pub fn perf_change(&mut self, id: &str, change: Change) -> Result<()> {
        let mut saved = self.perf_saved();
        let place = saved.configs.iter().position(|c| c.id == id).ok_or_else(|| Error::invalid("This performance config is no longer there."))?;
        let before = saved.configs[place].clone();
        let config = &mut saved.configs[place];
        if let Some(name) = change.name {
            config.name = name;
            config.name = config.label();
        }
        if let Some(author) = change.author {
            config.author = Some(author.trim().chars().take(80).collect()).filter(|a: &String| !a.is_empty());
        }
        if let Some(on) = change.engine_on {
            config.engine_on = on;
        }
        if let Some(off) = change.off {
            config.off = off;
        }
        if let Some(settings) = change.settings {
            config.settings = settings;
        }
        if let Some(engine) = change.engine {
            config.engine = engine;
        }
        if let Some(video) = change.video {
            config.video = video;
        }
        if let Some(on) = change.video_on {
            config.video_on = on;
        }
        writable(config)?;
        config.came = came(&before, config);
        if *config == before {
            return Ok(());
        }
        let changed = diffs(&before, config);
        log::info!(
            "performance config \"{}\" changed: {} setting(s) differ now{}, {} left out, engine sections {}",
            config.name,
            changed.len(),
            changed.iter().take(12).map(|d| format!("; {} {} -> {}", d.name, d.before.as_deref().unwrap_or("-"), d.after.as_deref().unwrap_or("-"))).collect::<String>(),
            config.off.len(),
            if config.engine_on { "on" } else { "off" }
        );
        self.perf_note(Done::Changed, &before, place, saved.active.as_deref(), changed);
        self.perf_save(&saved)
    }

    /// Forgets a config. The one in use is taken out of the game first.
    pub fn perf_remove(&mut self, id: &str) -> Result<()> {
        let mut saved = self.perf_saved();
        let Some(place) = saved.configs.iter().position(|c| c.id == id) else { return Ok(()) };
        self.perf_note(Done::Removed, &saved.configs[place], place, saved.active.as_deref(), Vec::new());
        log::info!("performance config \"{}\" deleted", saved.configs[place].name);
        saved.configs.remove(place);
        if saved.active.as_deref() == Some(id) {
            saved.active = None;
        }
        self.perf_save(&saved)
    }

    /// Chooses the config for the game, or none. [`Manager::perf_sync`]
    /// writes it.
    pub fn perf_choose(&mut self, id: Option<&str>) -> Result<()> {
        let mut saved = self.perf_saved();
        if saved.active.as_deref() == id {
            return Ok(());
        }
        let place_of = |id: &str| saved.configs.iter().position(|c| c.id == id);
        if let Some(id) = id {
            let place = place_of(id).ok_or_else(|| Error::invalid("This performance config is no longer there."))?;
            log::info!("performance config \"{}\" chosen", saved.configs[place].name);
            self.perf_note(Done::Used, &saved.configs[place], place, saved.active.as_deref(), Vec::new());
        } else {
            log::info!("performance config: none any more");
            if let Some(place) = saved.active.as_deref().and_then(place_of) {
                self.perf_note(Done::TurnedOff, &saved.configs[place], place, saved.active.as_deref(), Vec::new());
            }
        }
        saved.active = id.map(str::to_string);
        self.perf_save(&saved)
    }

    /// Brings the game's file in line with the chosen config: puts it in
    /// (again, after a game update), or takes the last one out. `true` when
    /// the file changed. Not while Deadlock runs.
    pub fn perf_sync(&mut self) -> Result<bool> {
        let saved = self.perf_saved();
        let chosen = saved.active.as_ref().and_then(|id| saved.configs.iter().find(|c| &c.id == id));
        let game = match self.game() {
            Ok(game) => game,
            // Without the game there is nothing to keep in line.
            Err(_) if chosen.is_none() => return Ok(false),
            Err(e) => return Err(e),
        };
        let text = gameinfo::text_of(&game)?;
        let (wanted, written, skipped) = match chosen {
            Some(config) => {
                let done = apply(&text, config)?;
                (done.text, done.written, done.skipped)
            }
            None => (remove(&text), 0, Vec::new()),
        };
        let changed = wanted != text;
        if changed {
            gameinfo::replace_text(&game, &text, &wanted, &self.gameinfo_backup_dir())?;
            match chosen {
                Some(config) => log::info!(
                    "performance config \"{}\" is in gameinfo.gi: {written} setting(s){}",
                    config.name,
                    if skipped.is_empty() { String::new() } else { format!(", {} without a place: {}", skipped.len(), skipped.iter().take(10).cloned().collect::<Vec<_>>().join(", ")) }
                ),
                None => log::info!("performance config taken out of gameinfo.gi"),
            }
        }
        // The two files are independent: what one refuses goes into the
        // other all the same, and the page says what is missing.
        let file = self.video_file();
        let video = self.video_keeper().sync(file.as_deref(), &chosen.map(Config::video_wanted).unwrap_or_default()).unwrap_or_else(|e| {
            log::warn!("the video settings of the performance config could not be written: {e}");
            false
        });
        Ok(changed || video)
    }
}

#[cfg(test)]
#[path = "perf_tests.rs"]
mod tests;
