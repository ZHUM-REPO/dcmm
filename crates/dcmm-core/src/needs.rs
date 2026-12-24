//! The files a mod needs: what its own files name, and whether anybody has it.
//!
//! A compiled model names its materials, a material its textures, an effect
//! its parts and theirs. The game looks for each in the mods that are on and
//! then in its own archives. When an update takes a file out of the game that
//! a mod counts on, part of the mod is not there or looks plain.

use crate::preview::{compiled, references};
use crate::vpk;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

/// Files larger than this are not read.
const MAX_BYTES: u64 = 96 << 20;

/// Files that name others in a list of their own.
const NAMING: [&str; 3] = [".vmdl_c", ".vmat_c", ".vpcf_c"];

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

/// What the files of a VPK name that is not in it, each file once.
pub fn of(dir: &Path, chunks: &[PathBuf]) -> Result<Vec<Need>, String> {
    let own: HashSet<String> = vpk::list_in(dir, |_, _| true).map_err(|e| e.to_string())?.into_iter().map(|e| e.path).collect();
    let files = vpk::read_files(dir, chunks, names_others, MAX_BYTES).map_err(|e| e.to_string())?;
    let mut needs: BTreeMap<String, String> = BTreeMap::new();
    for (path, bytes) in &files {
        for file in references(bytes).iter().map(|name| compiled(name)) {
            if !own.contains(&file) && !MOVING.iter().any(|kind| file.ends_with(kind)) {
                needs.entry(file).or_insert_with(|| path.clone());
            }
        }
    }
    Ok(needs.into_iter().map(|(file, by)| Need { file, by }).collect())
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
        assert_eq!(of(&path, &[]).unwrap(), [need("materials/noise.vtex_c", "models/haze/skin.vmat_c"), need("materials/steel.vmat_c", "models/haze/haze.vmdl_c")]);
        assert!(of(&dir.path().join("none_dir.vpk"), &[]).is_err());
    }
}
