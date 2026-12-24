//! Following a mod while it is made. A modder's tools write a VPK, or compile
//! into a folder; DCMM looks at it every few seconds, and when something has
//! changed and is no longer being written to, the new state becomes the mod in
//! the library. This part looks, decides what goes into the mod, and keeps
//! the list of what is followed; the waiting is done by the shell.

use crate::error::{Error, Result};
use crate::{util, vpk};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// More files than this are not a mod but a wrong folder.
const MOST_FILES: usize = 100_000;
/// Folders in folders beyond this are not looked into.
const DEEPEST: usize = 24;
/// All files of a mod are read into memory to be packed.
const MOST_BYTES: u64 = 1536 << 20;
/// How many builds are listed.
const BUILDS: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    /// A `.vpk` that another program writes.
    Vpk,
    /// A folder with compiled files, as the game's tools fill one.
    Folder,
}

/// One state of what is followed, told from others by the names, sizes and
/// times of its files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mark {
    pub files: usize,
    pub bytes: u64,
    /// Files in the folder that the game does not read, such as the sources.
    pub left_out: usize,
    pub hash: u64,
}

/// A file of a folder that goes into the mod.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Its path in the VPK.
    pub name: String,
    pub path: PathBuf,
    pub bytes: u64,
    time: i64,
}

/// Whether the game reads a file from a mod, by its path in it. That are
/// compiled ones, some texts, fonts, and maps, which are VPKs themselves.
fn is_read(name: &str) -> bool {
    let Some((_, kind)) = name.rsplit_once('.') else { return false };
    let top = name.split('/').next().unwrap_or_default();
    match kind {
        _ if kind.ends_with("_c") => true,
        "txt" | "res" | "cfg" | "gameevents" | "kv3" | "lst" | "json" => matches!(top, "resource" | "scripts" | "cfg" | "soundstacks") && name.contains('/'),
        "vfont" | "ttf" | "otf" | "uifont" => matches!(top, "panorama" | "resource"),
        "vpk" => top == "maps",
        _ => false,
    }
}

/// The files of a folder that go into the mod, by name, and how many others
/// there are.
pub fn look(folder: &Path) -> Result<(Vec<Found>, usize)> {
    let mut found = Vec::new();
    let mut left_out = 0;
    let mut open = vec![(folder.to_path_buf(), String::new(), 0)];
    while let Some((dir, before, depth)) = open.pop() {
        for entry in fs::read_dir(&dir).map_err(|e| Error::io("read folder", &dir, e))? {
            let entry = entry.map_err(|e| Error::io("read folder", &dir, e))?;
            let file_name = entry.file_name().to_string_lossy().into_owned();
            let kind = entry.file_type().map_err(|e| Error::io("read", entry.path(), e))?;
            // Hidden ones belong to other programs, and a link could lead anywhere.
            if file_name.starts_with('.') || kind.is_symlink() {
                continue;
            }
            let name = format!("{before}{}", file_name.to_lowercase());
            if kind.is_dir() {
                if depth < DEEPEST {
                    open.push((entry.path(), format!("{name}/"), depth + 1));
                }
                continue;
            }
            if !is_read(&name) {
                left_out += 1;
                continue;
            }
            // Gone since the folder was listed: the next look will tell.
            let Ok(meta) = entry.metadata() else { continue };
            found.push(Found { name, path: entry.path(), bytes: meta.len(), time: util::mtime_millis(&meta) });
        }
        if found.len() + left_out > MOST_FILES {
            return Err(Error::invalid(format!("{} holds more than {MOST_FILES} files; choose the folder of the mod itself", folder.display())));
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name));
    Ok((found, left_out))
}

/// The files a VPK is made of: itself and its numbered parts.
fn parts_of(path: &Path) -> Vec<Found> {
    let part = |path: PathBuf| {
        let meta = fs::metadata(&path).ok().filter(|m| m.is_file())?;
        Some(Found { name: path.file_name()?.to_string_lossy().into_owned(), bytes: meta.len(), time: util::mtime_millis(&meta), path })
    };
    let first = part(path.to_path_buf());
    let more = (0..=999).map_while(|i| part(vpk::chunk_beside(path, i)?));
    first.into_iter().chain(more).collect()
}

/// The state of what is followed right now.
pub fn mark(kind: Kind, path: &Path) -> Result<Mark> {
    let (files, left_out) = match kind {
        Kind::Vpk => (parts_of(path), 0),
        Kind::Folder => look(path)?,
    };
    if files.is_empty() {
        return Err(Error::invalid(match kind {
            Kind::Vpk => format!("{} is not there", path.display()),
            Kind::Folder if left_out > 0 => format!("none of the {left_out} files in {} is one that the game reads; they have to be compiled first", path.display()),
            Kind::Folder => format!("{} is empty", path.display()),
        }));
    }
    // FNV-1a: it has to come out the same after an update of DCMM.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut add = |bytes: &[u8]| bytes.iter().for_each(|b| hash = (hash ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3));
    for file in &files {
        add(file.name.as_bytes());
        add(&[0]);
        add(&file.bytes.to_le_bytes());
        add(&file.time.to_le_bytes());
    }
    Ok(Mark { files: files.len(), bytes: files.iter().map(|f| f.bytes).sum(), left_out, hash })
}

/// The VPK for the library: the one that is followed, or the folder's files
/// packed into `work`. With the name it has in the mod.
pub fn pack(kind: Kind, path: &Path, work: &Path) -> Result<(String, PathBuf)> {
    let name = path.file_name().map_or_else(|| "mod".into(), |n| n.to_string_lossy().into_owned());
    match kind {
        Kind::Vpk => {
            // Half a file reads as a broken one.
            vpk::list_in(path, |_, _| false)?;
            Ok((name, path.to_path_buf()))
        }
        Kind::Folder => {
            let (files, _) = look(path)?;
            let bytes: u64 = files.iter().map(|f| f.bytes).sum();
            if bytes > MOST_BYTES {
                return Err(Error::invalid(format!("the files in {} are {} together; DCMM packs at most {}", path.display(), util::human_size(bytes), util::human_size(MOST_BYTES))));
            }
            let read: Vec<(String, Vec<u8>)> = files.into_iter().map(|f| Ok((f.name, fs::read(&f.path).map_err(|e| Error::io("read", &f.path, e))?))).collect::<Result<_>>()?;
            let name = format!("{}_dir.vpk", util::sanitize_file_name(&name));
            let out = work.join(&name);
            fs::create_dir_all(work).map_err(|e| Error::io("create folder", work, e))?;
            vpk::write_vpk(&out, &read)?;
            Ok((name, out))
        }
    }
}

/// A state that was taken over, or could not be.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Build {
    pub number: u32,
    pub at: i64,
    pub files: usize,
    pub bytes: u64,
    pub problem: Option<String>,
}

/// A mod that is being made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Follow {
    pub mod_id: String,
    pub path: String,
    pub kind: Kind,
    pub on: bool,
    /// The state DCMM has looked at last, whether it could be taken or not.
    pub taken: Option<Mark>,
    /// Newest first.
    pub builds: Vec<Build>,
}

impl Follow {
    pub fn new(mod_id: &str, path: &str, kind: Kind) -> Follow {
        Follow { mod_id: mod_id.to_string(), path: path.to_string(), kind, on: true, taken: None, builds: Vec::new() }
    }

    /// Notes what became of a state.
    pub fn note(&mut self, mark: Mark, at: i64, problem: Option<String>) {
        // One that failed gets no number of its own.
        let last = self.builds.iter().find(|b| b.problem.is_none()).map_or(0, |b| b.number);
        let number = if problem.is_none() { last + 1 } else { last };
        self.taken = Some(mark);
        // Of several failures in a row only the last one is of interest.
        if self.builds.first().is_some_and(|b| b.problem.is_some()) {
            self.builds.remove(0);
        }
        self.builds.insert(0, Build { number, at, files: mark.files, bytes: mark.bytes, problem });
        self.builds.truncate(BUILDS);
    }
}

/// What is followed, as it is kept in a file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Follows {
    pub list: Vec<Follow>,
}

impl Follows {
    pub fn read(file: &Path) -> Follows {
        util::read_json(file)
            .unwrap_or_else(|e| {
                log::warn!("follow: the list of followed mods could not be read: {e}");
                None
            })
            .unwrap_or_default()
    }

    pub fn write(&self, file: &Path) -> Result<()> {
        util::write_json(file, self)
    }

    pub fn get(&mut self, mod_id: &str) -> Option<&mut Follow> {
        self.list.iter_mut().find(|f| f.mod_id == mod_id)
    }

    /// Follows something for a mod, instead of what was followed for it.
    pub fn put(&mut self, follow: Follow) {
        self.list.retain(|f| f.mod_id != follow.mod_id);
        self.list.push(follow);
    }

    /// Drops those of mods that are gone; says whether there were any.
    pub fn retain(&mut self, mods: &HashSet<String>) -> bool {
        let before = self.list.len();
        self.list.retain(|f| mods.contains(&f.mod_id));
        self.list.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, bytes: &[u8]) {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    #[test]
    fn a_folder_gives_what_the_game_reads() {
        let dir = tempfile::tempdir().unwrap();
        let addon = dir.path().join("My Addon!");
        fs::create_dir_all(&addon).unwrap();
        assert!(mark(Kind::Folder, &addon).unwrap_err().to_string().contains("is empty"));
        write(&addon, "models/Haze/haze.vmdl", b"source");
        assert!(mark(Kind::Folder, &addon).unwrap_err().to_string().contains("compiled first"));
        for (name, bytes) in [("models/Haze/Haze.vmdl_c", "model"), ("resource/localization/x_english.txt", "text"), ("maps/arena.vpk", "map"), ("readme.txt", "no"), ("tools_asset_info.bin", "no"), (".git/x.vmdl_c", "no"), ("notes/x.txt", "no"), ("panorama/fonts/a.ttf", "font")] {
            write(&addon, name, bytes.as_bytes());
        }
        let now = mark(Kind::Folder, &addon).unwrap();
        assert_eq!((now.files, now.bytes, now.left_out), (4, 16, 4));
        assert_eq!(mark(Kind::Folder, &addon).unwrap(), now, "nothing changed");

        let work = dir.path().join("work");
        let (name, vpk) = pack(Kind::Folder, &addon, &work).unwrap();
        assert_eq!(name, "My Addon!_dir.vpk");
        let mut files: Vec<(String, Vec<u8>)> = vpk::read_files(&vpk, &[], |_| true, 1 << 20).unwrap();
        files.sort();
        let names: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
        assert_eq!(names, ["maps/arena.vpk", "models/haze/haze.vmdl_c", "panorama/fonts/a.ttf", "resource/localization/x_english.txt"]);
        assert_eq!(files[1].1, b"model");

        // Another size, another file, and one that the game does not read.
        write(&addon, "models/Haze/Haze.vmdl_c", b"longer model");
        let changed = mark(Kind::Folder, &addon).unwrap();
        assert!(changed != now && changed.files == 4);
        write(&addon, "models/Haze/x.vmat_c", b"x");
        assert_eq!(mark(Kind::Folder, &addon).unwrap().files, 5);
        assert!(look(&dir.path().join("none")).is_err());
    }

    #[test]
    fn a_vpk_is_followed_with_its_parts() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("skin_dir.vpk");
        assert!(mark(Kind::Vpk, &path).unwrap_err().to_string().contains("is not there"));
        vpk::write_vpk(&path, &[("a.vmdl_c".into(), b"a".to_vec())]).unwrap();
        let one = mark(Kind::Vpk, &path).unwrap();
        assert_eq!((one.files, one.left_out), (1, 0));
        fs::write(dir.path().join("skin_000.vpk"), b"part").unwrap();
        fs::write(dir.path().join("skin_002.vpk"), b"no part of it").unwrap();
        let two = mark(Kind::Vpk, &path).unwrap();
        assert_eq!((two.files, two.bytes), (2, one.bytes + 4));
        assert_eq!(pack(Kind::Vpk, &path, dir.path()).unwrap(), ("skin_dir.vpk".into(), path.clone()));
        // Only half written yet.
        fs::write(&path, b"\x34\x12\xaa\x55\x02\0").unwrap();
        assert!(pack(Kind::Vpk, &path, dir.path()).is_err());
    }

    #[test]
    fn builds_are_counted_and_the_list_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("follows.json");
        assert_eq!(Follows::read(&file), Follows::default());
        let mut all = Follows::default();
        all.put(Follow::new("a", "C:/x", Kind::Folder));
        let mark = |hash| Mark { files: 1, bytes: 2, left_out: 0, hash };
        let follow = all.get("a").unwrap();
        follow.note(mark(1), 10, None);
        follow.note(mark(2), 20, Some("broken".into()));
        follow.note(mark(3), 30, Some("still broken".into()));
        assert_eq!(follow.builds.iter().map(|b| (b.number, b.at)).collect::<Vec<_>>(), [(1, 30), (1, 10)]);
        follow.note(mark(4), 40, None);
        assert_eq!(follow.builds.iter().map(|b| (b.number, b.at, b.problem.is_some())).collect::<Vec<_>>(), [(2, 40, false), (1, 10, false)]);
        for i in 0..40 {
            follow.note(mark(i), 50, None);
        }
        assert_eq!((follow.builds.len(), follow.builds[0].number, follow.taken), (BUILDS, 42, Some(mark(39))));
        all.write(&file).unwrap();
        assert_eq!(Follows::read(&file), all);
        // Another source for the same mod takes the place of the first.
        all.put(Follow::new("a", "C:/y", Kind::Vpk));
        all.put(Follow::new("b", "C:/z", Kind::Vpk));
        assert_eq!(all.list.len(), 2);
        assert!(all.retain(&HashSet::from(["b".to_string()])) && all.list[0].mod_id == "b");
        assert!(!all.retain(&HashSet::from(["b".to_string()])));
    }
}
