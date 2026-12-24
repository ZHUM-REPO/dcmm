//! Layouts of the game's interface in mods.
//!
//! A mod for the HUD replaces whole layouts (`panorama/layout/hud.vxml_c`).
//! The game's program asks them for parts by name, so a layout from before an
//! update of the game lacks those that came since: what they show is missing,
//! or the game stumbles over it. To see that, the names in the mod's layout
//! are held against those in the game's.
//!
//! A part that is not in the mod's layout may also have been left out by its
//! author. A list of when each part came to the game tells the two apart: what
//! is newer than all that the mod's layout has, its author cannot have known.
//! The list (`data/old-layouts.bin`) holds no names, only their fingerprints.
//! It is made by `examples/old_layouts.rs` from the public record of the
//! game's files that SteamDatabase keeps.

use crate::kv3::{self, Node};
use crate::resource::Resource;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::sync::OnceLock;

const MAGIC: &[u8; 8] = b"DCMMOL01";

/// Layouts are nested this deep at most, and have at most this many nodes.
const DEEPEST: usize = 200;
const MOST: usize = 200_000;

/// A layout that has less than this share of the parts it could have had is
/// one that its author cleared out: what else it lacks says nothing.
const KEPT: f64 = 0.5;

/// Whether a file in a VPK is a layout that DCMM can look at.
pub fn is_layout(path: &str) -> bool {
    path.starts_with("panorama/layout/") && path.ends_with(".vxml_c")
}

/// The names of the parts of a compiled layout: `Name` of a panel, `~Name` of
/// a snippet, and `~Snippet#Name` of a panel in one.
pub fn parts(bytes: &[u8]) -> Result<BTreeSet<String>, String> {
    let resource = Resource::parse(bytes)?;
    let block = resource.block("LaCo").ok_or("it has no layout in it")?;
    let tree = kv3::read(&block.data)?;
    let root = tree.at("m_AST").at("m_pRoot");
    if root.at("eType").text().is_empty() {
        return Err("its layout has a form DCMM does not know".into());
    }
    let mut out = BTreeSet::new();
    let mut open: Vec<(&Node, String, usize)> = vec![(root, String::new(), 0)];
    let mut seen = 0;
    while let Some((node, within, depth)) = open.pop() {
        seen += 1;
        if depth > DEEPEST || seen > MOST {
            return Err("its layout is larger than any of the game's".into());
        }
        let name = node.at("name").text();
        let mut within = within;
        match node.at("eType").text() {
            "PANEL_ATTRIBUTE" => {
                let value = node.at("child").at("name").text();
                if name == "id" && !value.is_empty() {
                    out.insert(format!("{within}{value}"));
                }
                continue;
            }
            "SNIPPET" => {
                out.insert(format!("~{name}"));
                within = format!("~{name}#");
            }
            _ => {}
        }
        for child in std::iter::once(node.at("child")).chain(node.at("vecChildren").list()) {
            if matches!(child, Node::Object(_)) {
                open.push((child, within.clone(), depth + 1));
            }
        }
    }
    Ok(out)
}

/// FNV-1a, folded.
fn print(text: &str) -> u32 {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
    (hash >> 32) as u32 ^ hash as u32
}

/// When the parts of the game's layouts came to them, in days since 1970.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct History {
    /// The day of the newest version that was looked at.
    until: u16,
    layouts: HashMap<u32, HashMap<u32, u16>>,
}

impl History {
    /// The list that comes with DCMM.
    pub fn known() -> &'static History {
        static KNOWN: OnceLock<History> = OnceLock::new();
        KNOWN.get_or_init(|| {
            History::read(include_bytes!("data/old-layouts.bin")).unwrap_or_else(|e| {
                log::error!("the list of the game's older layouts cannot be read: {e}");
                History::default()
            })
        })
    }

    /// Adds a version of a layout, the older ones first. A part that went and
    /// came again counts as new.
    pub fn add(&mut self, day: u16, path: &str, before: &BTreeSet<String>, now: &BTreeSet<String>) {
        self.until = self.until.max(day);
        let layout = self.layouts.entry(print(path)).or_default();
        for part in now.difference(before) {
            layout.insert(print(part), day);
        }
    }

    pub fn write(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        out.extend(self.until.to_le_bytes());
        out.extend((self.layouts.len() as u16).to_le_bytes());
        let mut layouts: Vec<_> = self.layouts.iter().collect();
        layouts.sort_by_key(|(path, _)| **path);
        for (path, parts) in layouts {
            out.extend(path.to_le_bytes());
            out.extend((parts.len() as u16).to_le_bytes());
            let mut parts: Vec<_> = parts.iter().collect();
            parts.sort();
            for (part, day) in parts {
                out.extend(part.to_le_bytes());
                out.extend(day.to_le_bytes());
            }
        }
        out
    }

    pub fn read(bytes: &[u8]) -> Result<History, String> {
        let mut rest = bytes.strip_prefix(MAGIC).ok_or("it does not start like one")?;
        let mut take = |n: usize| -> Result<u32, String> {
            let (now, then) = rest.split_at_checked(n).ok_or("it ends too early")?;
            rest = then;
            Ok(now.iter().rev().fold(0, |sum, b| sum << 8 | u32::from(*b)))
        };
        let mut out = History { until: take(2)? as u16, layouts: HashMap::new() };
        for _ in 0..take(2)? {
            let path = take(4)?;
            let mut parts = HashMap::new();
            for _ in 0..take(2)? {
                let part = take(4)?;
                parts.insert(part, take(2)? as u16);
            }
            out.layouts.insert(path, parts);
        }
        Ok(out)
    }

    pub fn until(&self) -> u16 {
        self.until
    }

    /// How many layouts it has, and how many parts.
    pub fn len(&self) -> (usize, usize) {
        (self.layouts.len(), self.layouts.values().map(HashMap::len).sum())
    }

    pub fn is_empty(&self) -> bool {
        self.layouts.is_empty()
    }
}

/// A layout in a mod that lacks what came to the game's since it was made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutdatedLayout {
    pub path: String,
    /// The parts it lacks, as [`parts`] names them.
    pub lacks: Vec<String>,
    /// When the first of them came to the game (seconds since 1970), if that
    /// is on the list.
    pub since: Option<i64>,
}

/// Holds the parts of a mod's layout against those of the game's.
pub fn compare(path: &str, mods: &BTreeSet<String>, games: &BTreeSet<String>, history: &History) -> Option<OutdatedLayout> {
    let known = history.layouts.get(&print(path));
    // What is not on the list came after it was made.
    let after = history.until.saturating_add(1);
    let came = |part: &String| known.and_then(|k| k.get(&print(part)).copied()).unwrap_or(after);
    // The author had a version with these, so at least of that day. Names that
    // the game never had are the mod's own.
    let newest = mods.iter().filter(|p| games.contains(*p) || known.is_some_and(|k| k.contains_key(&print(p)))).map(came).max()?;
    let could: Vec<&String> = games.iter().filter(|p| came(p) <= newest).collect();
    let kept = could.iter().filter(|p| mods.contains(**p)).count();
    if (kept as f64) < KEPT * could.len() as f64 {
        return None;
    }
    // Of a snippet that is not there, its panels are not named as well.
    let whole = |part: &str| part.split_once('#').is_none_or(|(snippet, _)| mods.contains(snippet));
    let lacks: Vec<String> = games.iter().filter(|p| !mods.contains(*p) && came(p) > newest && whole(p)).cloned().collect();
    let first = lacks.iter().map(came).min()?;
    Some(OutdatedLayout { path: path.to_string(), lacks, since: (first < after).then(|| i64::from(first) * 86_400) })
}

#[cfg(test)]
pub(crate) mod testing {
    use crate::kv3::testing::{encode, T};
    use crate::resource::{Resource, ResourceBlock};

    fn panel<'a>(id: Option<&'a str>, children: Vec<T<'a>>) -> T<'a> {
        let value = |name| T::Obj(vec![("eType", T::S("PANEL_ATTRIBUTE_VALUE")), ("name", T::S(name))]);
        let id = id.map(|id| T::Obj(vec![("eType", T::S("PANEL_ATTRIBUTE")), ("name", T::S("id")), ("child", value(id))]));
        T::Obj(vec![("eType", T::S("PANEL")), ("name", T::S("Panel")), ("vecChildren", T::List(id.into_iter().chain(children).collect()))])
    }

    /// A compiled layout with panels of these names in one, and snippets with
    /// panels in them.
    pub fn layout(ids: &[&str], snippets: &[(&str, &[&str])]) -> Vec<u8> {
        let snippets = snippets.iter().map(|(name, ids)| T::Obj(vec![("eType", T::S("SNIPPET")), ("name", T::S(name)), ("child", panel(None, ids.iter().map(|id| panel(Some(id), vec![])).collect()))])).collect();
        let root = T::Obj(vec![
            ("eType", T::S("ROOT")),
            ("vecChildren", T::List(vec![T::Obj(vec![("eType", T::S("SNIPPETS")), ("vecChildren", T::List(snippets))]), panel(None, ids.iter().map(|id| panel(Some(id), vec![panel(None, vec![])])).collect())])),
        ]);
        let tree = T::Obj(vec![("m_AST", T::Obj(vec![("m_pRoot", root)]))]);
        Resource { header_version: 12, type_version: 0, blocks: vec![ResourceBlock { kind: *b"LaCo", data: encode(&tree) }] }.to_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::testing::layout;
    use super::*;

    fn set(names: &[&str]) -> BTreeSet<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn a_layout_says_what_its_parts_are_called() {
        let bytes = layout(&["Hud", "HealthBar"], &[("KillLine", &["Icon", "Name"])]);
        assert_eq!(parts(&bytes).unwrap(), set(&["Hud", "HealthBar", "~KillLine", "~KillLine#Icon", "~KillLine#Name"]));
        assert_eq!(parts(&layout(&[], &[])).unwrap(), set(&[]));
        assert!(parts(b"no file").is_err());
        assert!(parts(&crate::preview::testing::file(&[], vec![])).unwrap_err().contains("no layout"));
        for n in (0..bytes.len()).step_by(7) {
            let _ = parts(&bytes[..n]);
        }
        assert!(is_layout("panorama/layout/hud.vxml_c") && !is_layout("panorama/styles/hud.vcss_c") && !is_layout("panorama/layout/hud.xml"));
    }

    fn history() -> History {
        let mut out = History::default();
        let (one, two, three) = (set(&["Hud", "Health", "Ammo"]), set(&["Hud", "Health", "Souls", "~Kill", "~Kill#Icon"]), set(&["Hud", "Health", "Souls", "~Kill", "~Kill#Icon", "Draft", "~Toast", "~Toast#Text", "~Kill#Name"]));
        out.add(100, "panorama/layout/hud.vxml_c", &set(&[]), &one);
        out.add(200, "panorama/layout/hud.vxml_c", &one, &two);
        out.add(300, "panorama/layout/hud.vxml_c", &two, &three);
        out.add(310, "panorama/layout/shop.vxml_c", &set(&[]), &set(&["Shop"]));
        out
    }

    #[test]
    fn the_list_is_read_as_it_was_written() {
        let list = history();
        let bytes = list.write();
        assert_eq!((History::read(&bytes).unwrap(), list.len()), (list, (2, 11)));
        for n in 0..bytes.len() {
            assert!(History::read(&bytes[..n]).is_err());
        }
        // The one that comes with DCMM.
        let known = History::known();
        assert!(!known.is_empty() && known.until > 20_000, "{:?}", known.len());
    }

    #[test]
    fn what_came_later_is_told_from_what_was_left_out() {
        const HUD: &str = "panorama/layout/hud.vxml_c";
        let games = set(&["Hud", "Health", "Souls", "~Kill", "~Kill#Icon", "Draft", "~Toast", "~Toast#Text", "~Kill#Name"]);
        let of = |mods: &[&str]| compare(HUD, &set(mods), &games, &history());
        // As new as the game's, with parts of its own.
        assert_eq!(of(&["Hud", "Health", "Souls", "~Kill", "~Kill#Icon", "Draft", "~Toast", "~Toast#Text", "~Kill#Name", "Mine"]), None);
        // Made for the second version: the rest is news. Of the snippet that
        // is not there, the panels are not named.
        let old = of(&["Hud", "Health", "Souls", "~Kill", "~Kill#Icon", "Mine"]).unwrap();
        assert_eq!((old.lacks, old.since), (vec!["Draft".to_string(), "~Kill#Name".to_string(), "~Toast".to_string()], Some(300 * 86_400)));
        // The author left out what was there, and what came since is still told.
        assert_eq!(of(&["Hud", "Souls", "~Kill", "~Kill#Icon"]).unwrap().lacks.len(), 3);
        // Made for the third, and parts left out.
        assert_eq!(of(&["Hud", "Health", "Souls", "~Kill", "~Kill#Icon", "~Toast", "~Toast#Text"]), None);
        // Cleared out on purpose, or a layout of another kind.
        assert_eq!(of(&["Souls"]), None);
        assert_eq!(of(&[]), None);
        assert_eq!(of(&["Mine"]), None);
        // A part that went since tells how old the mod is, too.
        assert_eq!(of(&["Hud", "Health", "Ammo"]).unwrap().since, Some(200 * 86_400));

        // The game is newer than the list.
        let mut newer = games.clone();
        newer.insert("New".into());
        let all: Vec<&str> = games.iter().map(String::as_str).collect();
        let old = compare(HUD, &set(&all), &newer, &history()).unwrap();
        assert_eq!((old.lacks, old.since), (vec!["New".to_string()], None));
        // A layout the list does not know.
        assert_eq!(compare("panorama/layout/other.vxml_c", &set(&["A"]), &set(&["A", "B"]), &history()), None);
    }
}
