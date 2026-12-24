//! Pictures of skins that came without one. The window draws them from the
//! skin's 3D model; here they are kept in the cache, one file for each state
//! of a mod. What a state is, the window says with a short mark.

use crate::error::{Error, IoContext, Result};
use crate::util;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

/// A picture has at most this many bytes; those the window makes have a tenth.
const MOST_BYTES: usize = 512 * 1024;
/// Pictures of other states of a mod that stay, for its variants.
const STATES: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cover {
    pub mod_id: String,
    pub mark: String,
    pub jpeg: Vec<u8>,
}

/// Ids and marks become names of files.
fn is_plain(text: &str) -> bool {
    !text.is_empty() && text.len() <= 80 && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// All pictures of these mods. Those of mods that are gone are deleted, and so
/// are the oldest of a mod that has many.
pub fn read(folder: &Path, mods: &HashSet<String>) -> Vec<Cover> {
    let Ok(entries) = fs::read_dir(folder) else { return Vec::new() };
    let mut found: HashMap<String, Vec<(i64, String, std::path::PathBuf)>> = HashMap::new();
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some((id, mark)) = name.strip_suffix(".jpg").and_then(|n| n.split_once('@')) else { continue };
        let time = entry.metadata().map_or(0, |m| util::mtime_millis(&m));
        found.entry(id.to_string()).or_default().push((time, mark.to_string(), entry.path()));
    }
    let mut out = Vec::new();
    for (mod_id, mut states) in found {
        states.sort_by_key(|s| std::cmp::Reverse(s.0));
        let keep = if mods.contains(&mod_id) { STATES } else { 0 };
        for (i, (_, mark, path)) in states.into_iter().enumerate() {
            if i >= keep {
                let _ = fs::remove_file(&path);
            } else if let Ok(jpeg) = fs::read(&path) {
                out.push(Cover { mod_id: mod_id.clone(), mark, jpeg });
            }
        }
    }
    out.sort_by(|a, b| (&a.mod_id, &a.mark).cmp(&(&b.mod_id, &b.mark)));
    out
}

/// Keeps a picture of a mod.
pub fn write(folder: &Path, cover: &Cover) -> Result<()> {
    if !is_plain(&cover.mod_id) || !is_plain(&cover.mark) {
        return Err(Error::invalid("this is not the name of a picture"));
    }
    if cover.jpeg.len() > MOST_BYTES || !cover.jpeg.starts_with(&[0xff, 0xd8, 0xff]) {
        return Err(Error::invalid("the picture must be a JPEG of at most 512 KB"));
    }
    fs::create_dir_all(folder).ctx("create folder", folder)?;
    util::atomic_write(&folder.join(format!("{}@{}.jpg", cover.mod_id, cover.mark)), &cover.jpeg)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_kept_for_mods_that_are_there() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("covers");
        let mods = HashSet::from(["gb-1-2".to_string(), "local-a".to_string()]);
        assert!(read(&folder, &mods).is_empty());
        let cover = |id: &str, mark: &str, byte: u8| Cover { mod_id: id.into(), mark: mark.into(), jpeg: vec![0xff, 0xd8, 0xff, byte] };
        for c in [cover("local-a", "1f", 1), cover("gb-1-2", "2f", 2), cover("gone", "3f", 3)] {
            write(&folder, &c).unwrap();
        }
        fs::write(folder.join("other.txt"), b"x").unwrap();
        assert_eq!(read(&folder, &mods), [cover("gb-1-2", "2f", 2), cover("local-a", "1f", 1)]);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 3, "the one of a mod that is gone is deleted");
        // The same state again takes the place of the first.
        write(&folder, &cover("local-a", "1f", 9)).unwrap();
        assert_eq!(read(&folder, &mods)[1].jpeg[3], 9);
        for i in 0..10u8 {
            write(&folder, &cover("local-a", &format!("s{i}"), i)).unwrap();
        }
        assert_eq!(read(&folder, &mods).iter().filter(|c| c.mod_id == "local-a").count(), STATES);
        // Nothing else is written.
        for wrong in [cover("../x", "1", 1), cover("a", "b/c", 1), Cover { jpeg: b"GIF89a".to_vec(), ..cover("a", "b", 1) }, Cover { jpeg: [vec![0xff, 0xd8, 0xff], vec![0; MOST_BYTES]].concat(), ..cover("a", "b", 1) }] {
            assert!(write(&folder, &wrong).is_err());
        }
    }
}
