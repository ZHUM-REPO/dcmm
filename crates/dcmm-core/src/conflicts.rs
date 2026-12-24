//! Detecting mods that replace the same game files.
//!
//! When two enabled mods contain the same path, the game uses the one with
//! the lower `pakNN` number, i.e. the one higher up in the load order.

use crate::vpk::VpkEntry;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// `(path, crc, size)` of one file inside a VPK. Serialised as a three-element
/// array to keep the per-mod index files small.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IndexEntry(pub String, pub u32, pub u64);

impl From<&VpkEntry> for IndexEntry {
    fn from(e: &VpkEntry) -> Self {
        IndexEntry(e.path.clone(), e.crc, e.size)
    }
}

/// The list of files provided by each VPK unit of a mod (`index.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModIndex {
    pub units: Vec<Vec<IndexEntry>>,
}

impl ModIndex {
    /// Do two or more units of this mod contain the same path? That is the
    /// signature of "pick one" variants shipped in a single archive.
    pub fn units_overlap(&self) -> bool {
        let mut seen: HashMap<&str, usize> = HashMap::new();
        for (unit, entries) in self.units.iter().enumerate() {
            for IndexEntry(path, _, _) in entries {
                match seen.get(path.as_str()) {
                    Some(other) if *other != unit => return true,
                    Some(_) => {}
                    None => {
                        seen.insert(path, unit);
                    }
                }
            }
        }
        false
    }
}

/// Two enabled mods that both replace at least one file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    /// Mod higher in the load order: its files are the ones the game uses.
    pub winner: String,
    /// Mod lower in the load order: its versions of the shared files are hidden.
    pub loser: String,
    /// Number of files both mods provide with different contents.
    pub files: u32,
    /// A few of the shared paths.
    pub examples: Vec<String>,
    /// The game's tables among them of which the loser changes something the
    /// winner does not: DCMM can put both together.
    pub tables: Vec<String>,
    /// DCMM does put them together.
    pub combined: bool,
}

impl Conflict {
    /// Nothing of the losing mod is lost.
    pub fn is_resolved(&self) -> bool {
        self.combined && self.files as usize == self.tables.len()
    }
}

const MAX_EXAMPLES: usize = 8;

/// What a skin that is about to be switched on shares with one of the same
/// hero that is on already.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overlap {
    /// The skin that is on.
    pub mod_id: String,
    /// Files both change, each in its own way. The game takes one of them.
    pub files: u32,
    /// A few of these paths.
    pub examples: Vec<String>,
    /// The 3D models among them, by name (`haze`).
    pub models: Vec<String>,
    /// Files only the new one has: with none, nothing of it is seen where the
    /// other one counts.
    pub own: u32,
    /// Files only the one that is on has.
    pub theirs: u32,
    /// The one that is on stands higher in the load order as it is now.
    pub above: bool,
}

/// Compares the files of a mod with those of one that is on. The same bytes
/// in both are no matter: whichever is taken, the game sees the same.
pub fn overlap(mod_id: &str, new: &[&IndexEntry], on: &[&IndexEntry], above: bool) -> Overlap {
    let mine: BTreeMap<&str, u32> = new.iter().map(|e| (e.0.as_str(), e.1)).collect();
    let others: BTreeMap<&str, u32> = on.iter().map(|e| (e.0.as_str(), e.1)).collect();
    let shared: Vec<&str> = mine.iter().filter(|(path, crc)| others.get(*path).is_some_and(|other| other != *crc)).map(|(path, _)| *path).collect();
    let models = shared
        .iter()
        .filter_map(|path| path.strip_suffix(".vmdl_c"))
        .map(|path| path.rsplit('/').next().unwrap_or(path).to_string())
        .collect::<std::collections::BTreeSet<_>>();
    Overlap {
        mod_id: mod_id.to_string(),
        files: shared.len() as u32,
        examples: shared.iter().take(MAX_EXAMPLES).map(|path| path.to_string()).collect(),
        models: models.into_iter().take(MAX_EXAMPLES).collect(),
        own: mine.keys().filter(|path| !others.contains_key(*path)).count() as u32,
        theirs: others.keys().filter(|path| !mine.contains_key(*path)).count() as u32,
        above,
    }
}

/// Finds conflicts between mods. `mods` must be in load order (highest
/// priority first) and contain only the files of enabled units.
pub fn find_conflicts(mods: &[(&str, Vec<&IndexEntry>)]) -> Vec<Conflict> {
    // path -> [(mod index, crc)], in load order
    let mut owners: HashMap<&str, Vec<(usize, u32)>> = HashMap::new();
    for (index, (_, entries)) in mods.iter().enumerate() {
        for IndexEntry(path, crc, _) in entries.iter().copied() {
            let list = owners.entry(path.as_str()).or_default();
            // The same path twice within one mod is not a conflict.
            if !list.iter().any(|(i, _)| *i == index) {
                list.push((index, *crc));
            }
        }
    }

    let mut pairs: BTreeMap<(usize, usize), (u32, Vec<&str>)> = BTreeMap::new();
    for (path, list) in &owners {
        if list.len() < 2 {
            continue;
        }
        for (a, (first, crc_a)) in list.iter().enumerate() {
            for (second, crc_b) in &list[a + 1..] {
                if crc_a == crc_b {
                    continue; // byte-identical file: order does not matter
                }
                let entry = pairs.entry((*first, *second)).or_default();
                entry.0 += 1;
                entry.1.push(*path);
            }
        }
    }

    pairs
        .into_iter()
        .map(|((winner, loser), (files, mut paths))| {
            paths.sort_unstable();
            paths.truncate(MAX_EXAMPLES);
            Conflict {
                winner: mods[winner].0.to_string(),
                loser: mods[loser].0.to_string(),
                files,
                examples: paths.into_iter().map(str::to_string).collect(),
                tables: Vec::new(),
                combined: false,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(list: &[(&str, u32)]) -> Vec<IndexEntry> {
        list.iter()
            .map(|(p, c)| IndexEntry(p.to_string(), *c, 1))
            .collect()
    }

    #[test]
    fn what_a_second_skin_shares_with_the_first() {
        let on = entries(&[("models/heroes_staging/haze/haze.vmdl_c", 1), ("materials/haze/coat.vtex_c", 2), ("materials/haze/hat.vtex_c", 3), ("same.txt", 9)]);
        let new = entries(&[("models/heroes_staging/haze/haze.vmdl_c", 5), ("materials/haze/coat.vtex_c", 6), ("same.txt", 9)]);
        let found = overlap("one", &new.iter().collect::<Vec<_>>(), &on.iter().collect::<Vec<_>>(), true);
        assert_eq!((found.files, found.own, found.theirs, found.above), (2, 0, 1, true), "{found:?}");
        assert_eq!(found.models, ["haze"]);
        assert_eq!(found.examples, ["materials/haze/coat.vtex_c", "models/heroes_staging/haze/haze.vmdl_c"]);
        // A weapon beside an outfit: nothing is shared.
        let gun = entries(&[("models/heroes_staging/haze/gun.vmdl_c", 7)]);
        let found = overlap("one", &gun.iter().collect::<Vec<_>>(), &on.iter().collect::<Vec<_>>(), false);
        assert_eq!((found.files, found.own, found.theirs), (0, 1, 4), "{found:?}");
        assert!(found.examples.is_empty() && found.models.is_empty());
    }

    #[test]
    fn reports_pairs_in_load_order() {
        let a = entries(&[("models/x.vmdl_c", 1), ("models/y.vmdl_c", 2), ("a/only.txt", 9)]);
        let b = entries(&[("models/x.vmdl_c", 5), ("models/y.vmdl_c", 6)]);
        let c = entries(&[("models/y.vmdl_c", 7), ("c/only.txt", 3)]);
        let mods = vec![
            ("a", a.iter().collect::<Vec<_>>()),
            ("b", b.iter().collect()),
            ("c", c.iter().collect()),
        ];
        let conflicts = find_conflicts(&mods);
        assert_eq!(conflicts.len(), 3);
        assert_eq!(
            conflicts[0],
            Conflict {
                winner: "a".into(),
                loser: "b".into(),
                files: 2,
                examples: vec!["models/x.vmdl_c".into(), "models/y.vmdl_c".into()],
                tables: Vec::new(),
                combined: false,
            }
        );
        assert_eq!((conflicts[1].winner.as_str(), conflicts[1].loser.as_str()), ("a", "c"));
        assert_eq!(conflicts[1].files, 1);
        assert_eq!((conflicts[2].winner.as_str(), conflicts[2].loser.as_str()), ("b", "c"));
    }

    #[test]
    fn identical_files_and_disjoint_mods_do_not_conflict() {
        let a = entries(&[("shared/readme.txt", 42), ("a.txt", 1)]);
        let b = entries(&[("shared/readme.txt", 42), ("b.txt", 2)]);
        let mods = vec![("a", a.iter().collect::<Vec<_>>()), ("b", b.iter().collect())];
        assert!(find_conflicts(&mods).is_empty());
        assert!(find_conflicts(&[]).is_empty());
    }

    #[test]
    fn duplicate_paths_inside_one_mod_are_ignored() {
        let a = entries(&[("x.txt", 1), ("x.txt", 2)]);
        let mods = vec![("a", a.iter().collect::<Vec<_>>())];
        assert!(find_conflicts(&mods).is_empty());
    }

    #[test]
    fn examples_are_capped() {
        let many: Vec<(String, u32)> = (0..50).map(|i| (format!("f/{i:02}.txt"), 1)).collect();
        let a: Vec<IndexEntry> = many.iter().map(|(p, c)| IndexEntry(p.clone(), *c, 1)).collect();
        let b: Vec<IndexEntry> = many.iter().map(|(p, _)| IndexEntry(p.clone(), 2, 1)).collect();
        let mods = vec![("a", a.iter().collect::<Vec<_>>()), ("b", b.iter().collect())];
        let conflicts = find_conflicts(&mods);
        assert_eq!(conflicts[0].files, 50);
        assert_eq!(conflicts[0].examples.len(), MAX_EXAMPLES);
        assert_eq!(conflicts[0].examples[0], "f/00.txt");
    }

    #[test]
    fn variant_detection() {
        let variants = ModIndex {
            units: vec![entries(&[("m/skin.vmat_c", 1)]), entries(&[("m/skin.vmat_c", 2)])],
        };
        assert!(variants.units_overlap());
        let parts = ModIndex {
            units: vec![entries(&[("m/a.vmat_c", 1), ("m/a.vmat_c", 1)]), entries(&[("m/b.vmat_c", 2)])],
        };
        assert!(!parts.units_overlap());
    }

    #[test]
    fn index_serialises_compactly() {
        let index = ModIndex {
            units: vec![entries(&[("a/b.txt", 7)])],
        };
        let json = serde_json::to_string(&index).unwrap();
        assert_eq!(json, r#"{"units":[[["a/b.txt",7,1]]]}"#);
        assert_eq!(serde_json::from_str::<ModIndex>(&json).unwrap(), index);
    }
}
