//! The files a mod needs: what its own files name, and whether anybody has it.
//!
//! A compiled model names its materials, a material its textures, an effect
//! its parts and theirs. The game looks for each in the mods that are on and
//! then in its own archives. When an update takes a file out of the game that
//! a mod counts on, part of the mod is not there or looks plain.

use crate::preview::{compiled, references};
use crate::vpk;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

/// Files larger than this are not read.
const MAX_BYTES: u64 = 96 << 20;

/// Files that name others in a list of their own.
const NAMING: [&str; 3] = [".vmdl_c", ".vmat_c", ".vpcf_c"];

/// Others that a model or a material can be named by.
const NAMING_TOO: [&str; 3] = [".vdata_c", ".vmap_c", ".vxml_c"];

/// What moves a model is looked at together with the model's own animations.
const MOVING: [&str; 4] = [".vanmgrph_c", ".vnmgraph_c", ".vnmskel_c", ".vnmclip_c"];

/// A file that is not in the VPK where it is named.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Need {
    /// Its path in a VPK.
    pub file: String,
    /// One of the files that name it.
    pub by: String,
}

pub(crate) fn names_others(path: &str) -> bool {
    NAMING.iter().any(|kind| path.ends_with(kind))
}

/// Which files of a VPK name which.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Names {
    /// Files that are not in it, with those that name them.
    pub lacks: BTreeMap<String, BTreeSet<String>>,
    /// Its own models and materials, with the others that name them.
    pub own: BTreeMap<String, BTreeSet<String>>,
}

fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// What the game has no other way to than by its name in another file.
fn is_named(path: &str) -> bool {
    path.ends_with(".vmdl_c") || path.ends_with(".vmat_c")
}

/// Reads what the files of a VPK name.
pub fn of(dir: &Path, chunks: &[PathBuf]) -> Result<Names, String> {
    let all: HashSet<String> = vpk::list_in(dir, |_, _| true).map_err(|e| e.to_string())?.into_iter().map(|e| e.path).collect();
    let naming = |path: &str| names_others(path) || NAMING_TOO.iter().any(|kind| path.ends_with(kind));
    let mut names = Names { own: all.iter().filter(|p| is_named(p)).map(|p| (p.clone(), BTreeSet::new())).collect(), ..Names::default() };
    for (path, bytes) in vpk::read_files(dir, chunks, naming, MAX_BYTES).map_err(|e| e.to_string())? {
        for file in references(&bytes).iter().map(|name| compiled(name)) {
            if let Some(by) = names.own.get_mut(&file) {
                by.insert(path.clone());
            } else if names_others(&path) && !all.contains(&file) && !MOVING.iter().any(|kind| file.ends_with(kind)) {
                names.lacks.entry(file).or_default().insert(path.clone());
            }
        }
        // A file that names itself says nothing about its use.
        if let Some(by) = names.own.get_mut(&path) {
            by.remove(&path);
        }
    }
    Ok(names)
}

impl Names {
    /// Whether nothing leads the game to this model or material, such as a
    /// copy its author kept beside the one in use: `there` says what the game
    /// has itself (or knows as the place of a hero's model), and no file that
    /// is used names it. Other kinds of files can be reached in ways that are
    /// not looked at.
    pub fn is_left_over(&self, path: &str, there: &dyn Fn(&str) -> bool) -> bool {
        let mut seen = HashSet::new();
        self.leads_nowhere(path, there, &mut seen)
    }

    fn leads_nowhere<'a>(&'a self, path: &'a str, there: &dyn Fn(&str) -> bool, seen: &mut HashSet<&'a str>) -> bool {
        if !is_named(path) || there(path) {
            return false;
        }
        // A model with none in use beside it: more likely its place is not known here.
        if path.ends_with(".vmdl_c") && !self.own.keys().any(|p| p.ends_with(".vmdl_c") && folder(p) == folder(path) && there(p)) {
            return false;
        }
        // In a circle nobody is the first to be used.
        !seen.insert(path) || self.own.get(path).is_some_and(|by| by.iter().all(|by| self.leads_nowhere(by, there, seen)))
    }

    /// The files it lacks, each with one of those that name it and are used.
    pub fn needs(&self, there: &dyn Fn(&str) -> bool) -> Vec<Need> {
        let used = |by: &BTreeSet<String>| by.iter().find(|by| !self.is_left_over(by, there)).cloned();
        self.lacks.iter().filter_map(|(file, by)| Some(Need { file: file.clone(), by: used(by)? })).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview::testing::file;

    #[test]
    fn what_a_vpk_names_and_does_not_have_is_listed_once() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("skin_dir.vpk");
        let model = file(&["models/haze/skin.vmat", "models/haze/haze.vanmgrph", "Materials\\Steel.vmat"], vec![]);
        let skin = file(&["models/haze/skin.vtex", "materials/noise.vtex"], vec![]);
        let files = [("models/haze/haze.vmdl_c", model), ("models/haze/skin.vmat_c", skin.clone()), ("models/haze/z.vmat_c", skin), ("models/haze/skin.vtex_c", b"no list".to_vec()), ("scripts/x.txt", b"x".to_vec())];
        vpk::write_vpk(&path, &files.map(|(name, bytes)| (name.to_string(), bytes))).unwrap();
        let need = |file: &str, by: &str| Need { file: file.into(), by: by.into() };
        let names = of(&path, &[]).unwrap();
        assert_eq!(names.needs(&|p| p.contains("haze")), [need("materials/noise.vtex_c", "models/haze/skin.vmat_c"), need("materials/steel.vmat_c", "models/haze/haze.vmdl_c")]);
        assert_eq!(names.own["models/haze/skin.vmat_c"], BTreeSet::from(["models/haze/haze.vmdl_c".to_string()]));
        assert!(of(&dir.path().join("none_dir.vpk"), &[]).is_err());
    }

    #[test]
    fn a_copy_that_nothing_leads_to_is_left_over() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("skin_dir.vpk");
        let files = [
            // The model in use, and what it names.
            ("models/haze/haze.vmdl_c", file(&["models/haze/new.vmat", "models/haze/both.vmat"], vec![])),
            ("models/haze/new.vmat_c", file(&["models/haze/lost_new.vtex"], vec![])),
            ("models/haze/both.vmat_c", file(&["models/haze/lost_both.vtex"], vec![])),
            // A copy of the former one, with a material of its own.
            ("models/haze/haze_backup.vmdl_c", file(&["models/haze/old.vmat", "models/haze/both.vmat", "models/haze/haze_backup.vmdl"], vec![])),
            ("models/haze/old.vmat_c", file(&["models/haze/lost_old.vtex", "models/haze/lost_both.vtex"], vec![])),
            // A sword that the mod's own table gives the hero.
            ("models/haze/sword.vmdl_c", file(&["models/haze/lost_sword.vmat"], vec![])),
            ("scripts/heroes.vdata_c", file(&["models/haze/sword.vmdl", "models/gone/gone.vmdl"], vec![])),
        ];
        vpk::write_vpk(&path, &files.map(|(name, bytes)| (name.to_string(), bytes))).unwrap();
        let names = of(&path, &[]).unwrap();
        let game = |p: &str| p == "models/haze/haze.vmdl_c";
        let left: Vec<&str> = files_of(&names).into_iter().filter(|p| names.is_left_over(p, &game)).collect();
        assert_eq!(left, ["models/haze/haze_backup.vmdl_c", "models/haze/old.vmat_c"]);
        let lost: Vec<(String, String)> = names.needs(&game).into_iter().map(|n| (n.file.replace("models/haze/", ""), n.by.replace("models/haze/", ""))).collect();
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(lost, [pair("lost_both.vtex_c", "both.vmat_c"), pair("lost_new.vtex_c", "new.vmat_c"), pair("lost_sword.vmat_c", "sword.vmdl_c")], "a table names much that is not the mod's concern");
        // Two that only name each other are not in use, either.
        let own = |all: &[(&str, &[&str])]| Names { own: all.iter().map(|(p, by)| (p.to_string(), by.iter().map(|b| b.to_string()).collect())).collect(), ..Names::default() };
        let circle = own(&[("a.vmat_c", &["b.vmdl_c"]), ("b.vmdl_c", &["a.vmat_c"]), ("used.vmdl_c", &[])]);
        let used = |p: &str| p == "used.vmdl_c";
        assert!(circle.is_left_over("a.vmat_c", &used) && circle.is_left_over("b.vmdl_c", &used) && !circle.is_left_over("a.vpcf_c", &used));
        // Where no model is known to be in use, none is called left over.
        assert!(!circle.is_left_over("b.vmdl_c", &|_| false) && !circle.is_left_over("a.vmat_c", &|_| false));
    }

    fn files_of(names: &Names) -> Vec<&str> {
        names.own.keys().map(String::as_str).collect()
    }
}
