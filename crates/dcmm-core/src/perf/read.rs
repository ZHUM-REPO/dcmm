//! Reading what somebody shares: a whole `gameinfo.gi`, a part of one, or a
//! list of console commands.

use super::*;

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
    /// Names of settings (and of engine settings) that are not the author's:
    /// the game's own values from before an update.
    pub former: Vec<String>,
    /// The day of the game's file that it was made from, when that is not
    /// the installed one: `2026-10-13`.
    pub made_from: Option<String>,
}

impl Found {
    fn is_own(&self, name: &str) -> bool {
        !self.former.iter().any(|f| f.eq_ignore_ascii_case(name))
    }

    /// The settings that are the author's.
    pub fn own(&self) -> impl Iterator<Item = &Setting> {
        self.settings.iter().filter(|s| self.is_own(&s.name))
    }

    /// Whether anything for `gameinfo.gi` in it is the author's.
    pub fn has_own(&self) -> bool {
        self.own().next().is_some() || self.engine.iter().any(|e| self.is_own(&e.name()))
    }
}

/// Console commands, which `gameinfo.gi` has no place for.
pub(super) const COMMANDS: [&str; 34] = [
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
    if let (true, Some(game)) = (found.whole_file, game) {
        former::mark(&mut found, &read_blocks(&shared.rest, None)?, &read_blocks(&remove(game), None)?);
    }
    found.video = shared.settings;
    found.left_out.extend(shared.of_the_pc);
    if found.settings.is_empty() && found.engine.is_empty() && found.video.is_empty() {
        return Err(Error::invalid(if found.whole_file {
            "This gameinfo.gi changes no settings compared with your game's file."
        } else {
            "No settings were found. Paste a gameinfo.gi, its ConVars block, a video.txt, or lines such as \"fps_max 240\"."
        }));
    }
    if let (Some(day), true) = (&found.made_from, !found.has_own() && found.video.is_empty()) {
        return Err(Error::invalid(format!("This is the game's own gameinfo.gi of {}, from before an update. It has no settings of its own.", in_words(day))));
    }
    if found.settings.len() + found.engine.len() + found.video.len() > MAX_SETTINGS {
        return Err(Error::invalid("This text has more settings than a performance config can have."));
    }
    Ok(found)
}

/// `2026-10-13`: 13 October 2026.
fn in_words(day: &str) -> String {
    chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").map_or_else(|_| day.to_string(), |d| d.format("%-d %B %Y").to_string())
}

/// Adds a setting; the last one of a name counts, as in the game.
pub(super) fn put(list: &mut Vec<Setting>, setting: Setting) {
    list.retain(|s| !s.name.eq_ignore_ascii_case(&setting.name));
    list.push(setting);
}

pub(super) fn read_blocks(text: &str, game: Option<&str>) -> Result<Found> {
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
pub(super) fn is_name_of_part(key: &str) -> bool {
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
