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
