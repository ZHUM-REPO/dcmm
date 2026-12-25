//! Which version of the game's own file a shared `gameinfo.gi` started from.
//!
//! Whoever shares a whole file made it from the game's file of that day. What
//! an update of the game changed since then looks like a change of theirs, and
//! with it a config would bring old values of the game back. A skin that comes
//! with a `gameinfo.gi` for its search paths would even count as a config.
//!
//! `data/former-settings.txt` holds what the game's file has said since August
//! 2024, as changes from one version to the next. The version that a shared
//! file differs least from is the one it was made from, and only what differs
//! from that one is the author's.

use super::*;
use std::collections::HashMap;

const DATA: &str = include_str!("../data/former-settings.txt");

/// Settings by their names in lower case.
type Values = HashMap<String, String>;

/// Every setting of a text that was read without the game's file next to it.
fn values(found: &Found) -> Values {
    let settings = found.settings.iter().map(|s| (s.name.to_ascii_lowercase(), s.value.clone()));
    settings.chain(found.engine.iter().map(|e| (e.name().to_ascii_lowercase(), e.value.clone()))).collect()
}

/// How many settings of `theirs` are not so in `version`. What they took out
/// does not count.
fn apart(theirs: &Values, version: &Values) -> usize {
    theirs.iter().filter(|(name, value)| version.get(*name) != Some(*value)).count()
}

/// The versions of the game's file, the oldest first: the day and what it said.
fn versions() -> Vec<(&'static str, Values)> {
    let days = DATA.lines().filter_map(|l| l.strip_prefix('@')).map(|l| l.split('\t').next().unwrap_or(l));
    let mut out: Vec<(&str, Values)> = days.map(|day| (day, Values::new())).collect();
    for line in DATA.lines().filter(|l| !l.starts_with(['@', '#'])) {
        let mut parts = line.split('\t');
        let Some(name) = parts.next() else { continue };
        // From which version on it had which value; `-`: it was gone.
        let steps: Vec<(usize, Option<&str>)> = parts
            .filter_map(|p| match p.split_once('=') {
                Some((from, value)) => Some((from.parse().ok()?, Some(value))),
                None => Some((p.strip_suffix('-')?.parse().ok()?, None)),
            })
            .collect();
        for (i, (from, value)) in steps.iter().enumerate() {
            let to = steps.get(i + 1).map_or(out.len(), |(next, _)| *next);
            let Some(value) = value else { continue };
            for (_, values) in out.iter_mut().take(to).skip(*from) {
                values.insert(name.to_ascii_lowercase(), value.to_string());
            }
        }
    }
    out
}

/// Marks what in `found` is not the author's but the game's own from before
/// an update. `all` and `game` are the shared file and the installed game's
/// with every setting.
pub(super) fn mark(found: &mut Found, all: &Found, game: &Found) {
    let (theirs, now) = (values(all), values(game));
    let Some((day, then)) = versions().into_iter().rev().min_by_key(|(_, v)| apart(&theirs, v)) else { return };
    // Made from the file of the installed game, or as near to it.
    if apart(&theirs, &now) <= apart(&theirs, &then) {
        return;
    }
    let is_former = |name: &str, value: &str| then.get(&name.to_ascii_lowercase()).is_some_and(|v| v == value);
    found.former = found.settings.iter().filter(|s| is_former(&s.name, &s.value)).map(|s| s.name.clone()).collect();
    found.former.extend(found.engine.iter().filter(|e| is_former(&e.name(), &e.value)).map(EngineSetting::name));
    if !found.former.is_empty() {
        found.made_from = Some(day.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The game's file of a version, as far as its settings go.
    fn file(values: &Values) -> String {
        let mut text = String::from("\"GameInfo\"\n{\n\tConVars\n\t{\n");
        for (name, value) in values.iter().filter(|(n, _)| !n.contains('/')) {
            text += &format!("\t\t\"{name}\" \"{value}\"\n");
        }
        text += "\t}\n";
        // Those that stand by themselves in a section are enough here.
        for section in ENGINE_SECTIONS {
            let start = format!("{}/", section.to_ascii_lowercase());
            let list = values.iter().filter_map(|(n, v)| Some((n.strip_prefix(&start)?, v))).filter(|(n, _)| !n.contains('/'));
            text += &format!("\t{section}\n\t{{\n{}\t}}\n", list.map(|(n, v)| format!("\t\t\"{n}\" \"{v}\"\n")).collect::<String>());
        }
        text + "}\n"
    }

    fn version(day: &str) -> Values {
        versions().into_iter().find(|(d, _)| *d == day).unwrap_or_else(|| panic!("there is a version of {day}")).1
    }

    #[test]
    fn the_versions_of_the_games_file_are_known() {
        let all = versions();
        assert!(all.len() > 30 && all.windows(2).all(|w| w[0].0 <= w[1].0), "{} versions in their order", all.len());
        assert!(all.iter().all(|(_, v)| v.len() > 90), "each has its settings");
        // What the game changed in between.
        assert_eq!(version("2026-10-20").get("sv_minrate").map(String::as_str), Some("98304"));
        assert_eq!(version("2026-11-18").get("sv_minrate").map(String::as_str), Some("133120"));
        assert_eq!([apart(&version("2026-10-20"), &version("2026-11-18")), apart(&version("2026-11-18"), &version("2026-11-18"))], [1, 0]);
    }

    #[test]
    fn a_file_from_before_an_update_changes_only_what_its_author_did() {
        let game = file(&version("2026-12-10"));
        let mut old = version("2026-09-29");
        // The game's own file of that day is no config.
        let e = read(&file(&old), Some(&game)).unwrap_err().to_string();
        assert!(e.contains("29 September 2026") && e.contains("no settings of its own"), "{e}");

        old.insert("r_shadows_of_mine".into(), "0".into());
        old.insert("fps_max".into(), "240".into());
        let found = read(&file(&old), Some(&game)).unwrap();
        assert_eq!(found.made_from.as_deref(), Some("2026-09-29"));
        let own: Vec<&str> = found.own().map(|s| s.name.as_str()).collect();
        assert!(own.len() == 2 && own.contains(&"r_shadows_of_mine") && own.contains(&"fps_max"), "{own:?}");
        assert!(found.former.iter().any(|n| n == "sv_minrate"), "{:?}", found.former);

        // From the game's present file, and from one of a version to come.
        let mut present = version("2026-12-10");
        present.insert("sv_minrate".into(), "98304".into());
        let found = read(&file(&present), Some(&game)).unwrap();
        assert_eq!((found.former.len(), found.made_from.clone(), found.settings.len()), (0, None, 1), "an old value that somebody chose is theirs");
        let mut next = version("2026-12-10");
        next.insert("sv_minrate".into(), "200000".into());
        next.insert("new_one".into(), "1".into());
        let found = read(&file(&next), Some(&file(&next).replace("\"new_one\" \"1\"", "\"new_one\" \"2\""))).unwrap();
        assert_eq!((found.former.len(), found.settings.len()), (0, 1));
    }
}
