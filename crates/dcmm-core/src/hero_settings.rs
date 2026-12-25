//! The game's settings for all heroes and for single ones, where it also
//! keeps the crosshair: `citadel_hero_settings.lst`, a text like
//!
//! ```text
//! <!-- kv3 encoding:text:... -->
//! {
//!     base =
//!     {
//!         crosshair_color_r = "255"
//!     }
//!     heroes =
//!     {
//!         hero_bebop =
//!         {
//!             mouse_sensitivity = "6.65"
//!         }
//!     }
//! }
//! ```
//!
//! It is in the Steam account's folder, from where Steam Cloud takes it to
//! other PCs, and a second time in the game's own `cfg` folder. Only the
//! values that are to change are touched, all the rest stays letter for
//! letter. The game writes the file while it runs, so nobody else should.

use crate::game::GamePaths;
use crate::kv3text::{self, Member, Object};
use crate::player;
use crate::steam;
use crate::DEADLOCK_APP_ID;
use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

const FILE: &str = "citadel_hero_settings.lst";
/// What goes for every hero that has nothing of its own.
const ALL: &str = "base";

/// The files there are: of the account that was used last, and of the game.
pub fn files(game: &GamePaths, steam_root: Option<&Path>) -> Vec<PathBuf> {
    let account = steam_root.and_then(|root| {
        let used = player::local_accounts(root).first().map(|a| root.join("userdata").join(a.account_id.to_string()));
        used.or_else(|| steam::userdata_dirs(root).into_iter().next())
    });
    let of_account = account.map(|dir| dir.join(DEADLOCK_APP_ID.to_string()).join("remote").join("cfg").join(FILE));
    of_account.into_iter().chain([game.citadel().join("cfg").join(FILE)]).filter(|p| p.is_file()).collect()
}

fn inside<'a>(text: &'a str, member: &Member<'_>) -> Option<Object<'a>> {
    kv3text::object(&text[member.value.clone()])
}

/// The settings for all heroes; `None` when the text is not understood.
pub fn for_all(text: &str) -> Option<BTreeMap<String, String>> {
    let whole = kv3text::object(text)?;
    let Some(all) = whole.get(ALL) else { return Some(BTreeMap::new()) };
    Some(inside(text, all)?.members.iter().filter_map(|m| Some((m.name.to_string(), m.text()?.to_string()))).collect())
}

/// The heroes that have settings of their own that begin like this.
pub fn heroes_with(text: &str, begin: &str) -> Vec<String> {
    let of = || {
        let whole = kv3text::object(text)?;
        let heroes = whole.get("heroes")?;
        let all = &text[heroes.value.clone()];
        let own = |m: &Member<'_>| inside(all, m).is_some_and(|o| o.members.iter().any(|m| m.name.starts_with(begin)));
        Some(kv3text::object(all)?.members.iter().filter(|m| own(m)).map(|m| m.name.to_string()).collect())
    };
    of().unwrap_or_default()
}

/// The text with other settings for all heroes; `None` takes one out. All
/// the rest stays letter for letter. `None` when the text is not understood.
pub fn with(text: &str, changes: &BTreeMap<String, Option<String>>) -> Option<String> {
    let whole = kv3text::object(text)?;
    let line_end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let quoted = |value: &str| format!("\"{}\"", value.replace(['"', '\\', '\n', '\r'], ""));
    let Some(all) = whole.get(ALL) else {
        let lines: String = changes.iter().filter_map(|(name, value)| Some(format!("\t\t{name} = {}{line_end}", quoted(value.as_ref()?)))).collect();
        let mut out = text.to_string();
        out.insert_str(whole.end, &format!("\t{ALL} = {line_end}\t{{{line_end}{lines}\t}}{line_end}"));
        return Some(out);
    };
    let at = all.value.start;
    let object = inside(text, all)?;
    let mut edits: Vec<(Range<usize>, String)> = Vec::new();
    let mut new = String::new();
    // As the others are set in.
    let pad = object.members.first().map_or("\t\t", |m| before_on_line(text, at + m.key.start));
    for (name, value) in changes {
        match (object.get(name), value) {
            (Some(member), Some(value)) => edits.push((at + member.value.start..at + member.value.end, quoted(value))),
            (Some(member), None) => edits.push((whole_lines(text, at + member.key.start..at + member.value.end), String::new())),
            (None, Some(value)) => new.push_str(&format!("{pad}{name} = {}{line_end}", quoted(value))),
            (None, None) => {}
        }
    }
    if !new.is_empty() {
        // Before the line of the closing bracket, which may stand on the one of the last setting.
        let end = at + object.end;
        let line = end - before_on_line(text, end).len();
        let on_its_own = text[..line].ends_with('\n') || line == 0;
        edits.push(if on_its_own { (line..line, new) } else { (end..end, format!("{line_end}{new}")) });
    }
    edits.sort_by_key(|(range, _)| std::cmp::Reverse((range.start, range.end)));
    let mut out = text.to_string();
    for (range, value) in edits {
        out.replace_range(range, &value);
    }
    Some(out)
}

/// The white space right before a place in its line.
fn before_on_line(text: &str, at: usize) -> &str {
    let start = text[..at].rfind(|c: char| c != ' ' && c != '\t').map_or(0, |i| i + text[i..].chars().next().map_or(1, char::len_utf8));
    &text[start..at]
}

/// The lines something stands on, when it stands there alone.
fn whole_lines(text: &str, range: Range<usize>) -> Range<usize> {
    let start = range.start - before_on_line(text, range.start).len();
    let rest = &text[range.end..];
    let gap = rest.len() - rest.trim_start_matches([' ', '\t', '\r']).len();
    let alone = (start == 0 || text[..start].ends_with('\n')) && rest[gap..].starts_with('\n');
    if alone { start..range.end + gap + 1 } else { range }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "<!-- kv3 encoding:text:version{e21c7f3c-8a33-41c5-9977-a76d3a32aa0d} format:generic:version{7412167c-06e9-4698-aff2-e63eb59037e7} -->\n{\n\tbase = \n\t{\n\t\tcrosshair_themed = \"true\"\n\t\tcrosshair_color_r = \"255\"\n\t\tmouse_sensitivity = \"2\"\n\t}\n\theroes = \n\t{\n\t\thero_bebop = \n\t\t{\n\t\t\tmouse_sensitivity = \"6.6499996\"\n\t\t}\n\t\thero_haze = \n\t\t{\n\t\t\tcrosshair_color_r = \"9\"\n\t\t}\n\t}\n}\n";

    fn changes(list: &[(&str, Option<&str>)]) -> BTreeMap<String, Option<String>> {
        list.iter().map(|(name, value)| (name.to_string(), value.map(str::to_string))).collect()
    }

    #[test]
    fn settings_for_all_heroes_are_read_and_changed_in_place() {
        for text in [TEXT.to_string(), TEXT.replace('\n', "\r\n")] {
            let now = for_all(&text).unwrap();
            assert_eq!((now.len(), now["crosshair_color_r"].as_str()), (3, "255"));
            assert_eq!(heroes_with(&text, "crosshair_"), ["hero_haze"]);

            let new = with(&text, &changes(&[("crosshair_color_r", Some("7")), ("crosshair_dot_size", Some("4")), ("crosshair_themed", None)])).unwrap();
            let expected = text
                .replacen("\t\tcrosshair_themed = \"true\"\r\n", "", 1)
                .replacen("\t\tcrosshair_themed = \"true\"\n", "", 1)
                .replacen("\"255\"", "\"7\"", 1);
            let end = if text.contains('\r') { "\r\n" } else { "\n" };
            let expected = expected.replacen(&format!("\t\tmouse_sensitivity = \"2\"{end}"), &format!("\t\tmouse_sensitivity = \"2\"{end}\t\tcrosshair_dot_size = \"4\"{end}"), 1);
            assert_eq!(new, expected);
            // And back.
            let back = with(&new, &changes(&[("crosshair_color_r", Some("255")), ("crosshair_dot_size", None)])).unwrap();
            assert_eq!(for_all(&back).unwrap().get("crosshair_themed"), None);
            assert_eq!(back, text.replacen(&format!("\t\tcrosshair_themed = \"true\"{end}"), "", 1));
            assert_eq!(with(&text, &BTreeMap::new()).unwrap(), text);
        }
    }

    #[test]
    fn other_shapes_of_the_file_are_managed_or_left_alone() {
        let bare = "<!-- kv3 encoding:text:version{0} format:generic:version{0} -->\n{\n}\n";
        let new = with(bare, &changes(&[("crosshair_color_r", Some("1")), ("x", None)])).unwrap();
        assert_eq!(for_all(&new).unwrap(), BTreeMap::from([("crosshair_color_r".to_string(), "1".to_string())]), "{new}");
        assert_eq!(for_all(bare).unwrap(), BTreeMap::new());

        let one_line = "{ base = { a = \"1\" } }";
        let new = with(one_line, &changes(&[("a", None), ("b", Some("2\"; quit"))])).unwrap();
        assert_eq!(for_all(&new).unwrap(), BTreeMap::from([("b".to_string(), "2; quit".to_string())]), "{new}");

        for broken in ["", "{ base = { a = \"1\" }", "nothing of the kind"] {
            assert!(with(broken, &changes(&[("a", Some("1"))])).is_none(), "{broken}");
        }
    }
}
