//! Reading the directory ("tree") of Valve VPK archives.
//!
//! Deadlock mods ship as VPK v2 files. We never need the file contents, only
//! the list of paths a mod provides (for conflict detection, hero detection
//! and the file browser), so only the header and the tree are read.
//!
//! Layout (little endian):
//!
//! ```text
//! u32 signature = 0x55AA1234
//! u32 version   = 1 | 2
//! u32 tree_size
//! (v2 only) u32 file_data_size, u32 archive_md5_size, u32 other_md5_size, u32 signature_size
//! tree: for each extension / directory / file name (NUL terminated, " " = empty):
//!     u32 crc, u16 preload_bytes, u16 archive_index, u32 offset, u32 length, u16 0xFFFF
//!     preload data
//! ```

use crate::error::{Error, IoContext, Result};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::Read;
use std::path::Path;

const SIGNATURE: u32 = 0x55aa_1234;
/// Archive index meaning "data is stored inside the directory file itself".
pub const EMBEDDED_ARCHIVE: u16 = 0x7fff;
/// Sanity limits so a corrupt or hostile file cannot exhaust memory.
const MAX_TREE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_ENTRIES: usize = 2_000_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VpkEntry {
    /// Lower-case path with forward slashes, e.g. `models/heroes_staging/x/y.vmdl_c`.
    pub path: String,
    pub crc: u32,
    /// Uncompressed size in bytes (preload + archived part).
    pub size: u64,
    pub archive_index: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VpkDirectory {
    pub version: u32,
    pub entries: Vec<VpkEntry>,
}

impl VpkDirectory {
    /// Highest numbered chunk archive (`_000.vpk`, `_001.vpk`, ...) referenced,
    /// or `None` when all data is embedded in the directory file.
    pub fn max_chunk_index(&self) -> Option<u16> {
        self.entries
            .iter()
            .map(|e| e.archive_index)
            .filter(|i| *i != EMBEDDED_ARCHIVE)
            .max()
    }

    pub fn total_size(&self) -> u64 {
        self.entries.iter().map(|e| e.size).sum()
    }
}

/// Cheap check: does the file start with the VPK signature?
pub fn is_vpk(path: &Path) -> bool {
    let mut magic = [0u8; 4];
    File::open(path)
        .and_then(|mut f| f.read_exact(&mut magic))
        .map(|_| u32::from_le_bytes(magic) == SIGNATURE)
        .unwrap_or(false)
}

/// Reads and parses the directory of a VPK file.
pub fn read_directory(path: &Path) -> Result<VpkDirectory> {
    let bad = |reason: &str| Error::Vpk {
        path: path.to_path_buf(),
        reason: reason.to_string(),
    };

    let mut file = File::open(path).ctx("open", path)?;
    let file_len = file.metadata().ctx("inspect", path)?.len();

    let mut header = [0u8; 12];
    file.read_exact(&mut header)
        .map_err(|_| bad("the file is too small to be a VPK"))?;
    let signature = u32::from_le_bytes(header[0..4].try_into().unwrap());
    let version = u32::from_le_bytes(header[4..8].try_into().unwrap());
    let tree_size = u32::from_le_bytes(header[8..12].try_into().unwrap()) as u64;

    if signature != SIGNATURE {
        return Err(bad("missing VPK signature (is this really a .vpk?)"));
    }
    let header_len: u64 = match version {
        1 => 12,
        2 => {
            let mut rest = [0u8; 16];
            file.read_exact(&mut rest)
                .map_err(|_| bad("truncated VPK v2 header"))?;
            28
        }
        other => return Err(bad(&format!("unsupported VPK version {other}"))),
    };
    if tree_size > MAX_TREE_BYTES || header_len + tree_size > file_len {
        return Err(bad("the directory tree is larger than the file"));
    }

    let mut tree = vec![0u8; tree_size as usize];
    file.read_exact(&mut tree)
        .map_err(|_| bad("truncated directory tree"))?;

    let entries = parse_tree(&tree).map_err(|reason| bad(&reason))?;
    Ok(VpkDirectory { version, entries })
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn string(&mut self) -> std::result::Result<&'a [u8], String> {
        let rest = &self.data[self.pos..];
        let len = rest
            .iter()
            .position(|b| *b == 0)
            .ok_or("unterminated string in directory tree")?;
        self.pos += len + 1;
        Ok(&rest[..len])
    }

    fn take(&mut self, n: usize) -> std::result::Result<&'a [u8], String> {
        let end = self
            .pos
            .checked_add(n)
            .filter(|e| *e <= self.data.len())
            .ok_or("directory tree ends unexpectedly")?;
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn u16(&mut self) -> std::result::Result<u16, String> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }

    fn u32(&mut self) -> std::result::Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
}

fn component(bytes: &[u8]) -> String {
    let s = String::from_utf8_lossy(bytes);
    if s == " " {
        String::new()
    } else {
        s.replace('\\', "/").to_lowercase()
    }
}

fn parse_tree(data: &[u8]) -> std::result::Result<Vec<VpkEntry>, String> {
    let mut cur = Cursor { data, pos: 0 };
    let mut entries = Vec::new();

    loop {
        let ext = cur.string()?;
        if ext.is_empty() {
            break;
        }
        let ext = component(ext);
        loop {
            let dir = cur.string()?;
            if dir.is_empty() {
                break;
            }
            let dir = component(dir);
            loop {
                let name = cur.string()?;
                if name.is_empty() {
                    break;
                }
                let name = component(name);

                let crc = cur.u32()?;
                let preload = cur.u16()?;
                let archive_index = cur.u16()?;
                let _offset = cur.u32()?;
                let length = cur.u32()?;
                let terminator = cur.u16()?;
                if terminator != 0xffff {
                    return Err("corrupt directory entry (bad terminator)".into());
                }
                cur.take(preload as usize)?;

                let mut path = String::with_capacity(dir.len() + name.len() + ext.len() + 2);
                if !dir.is_empty() {
                    path.push_str(&dir);
                    path.push('/');
                }
                path.push_str(&name);
                if !ext.is_empty() {
                    path.push('.');
                    path.push_str(&ext);
                }
                entries.push(VpkEntry {
                    path,
                    crc,
                    size: length as u64 + preload as u64,
                    archive_index,
                });
                if entries.len() > MAX_ENTRIES {
                    return Err("too many files in directory tree".into());
                }
            }
        }
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{build_vpk, build_vpk_with};
    use std::fs;

    #[test]
    fn reads_entries_of_a_v2_vpk() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pak01_dir.vpk");
        fs::write(
            &path,
            build_vpk(&[
                ("models/heroes_staging/inferno_v4/inferno.vmdl_c", b"model-data"),
                ("materials/Models/Heroes_Staging/inferno_v4/body.vmat_c", b"mat"),
                ("readme", b"x"),
                ("root.txt", b"hello"),
            ]),
        )
        .unwrap();

        assert!(is_vpk(&path));
        let vpk = read_directory(&path).unwrap();
        assert_eq!(vpk.version, 2);
        let mut paths: Vec<_> = vpk.entries.iter().map(|e| e.path.as_str()).collect();
        paths.sort();
        assert_eq!(
            paths,
            vec![
                "materials/models/heroes_staging/inferno_v4/body.vmat_c",
                "models/heroes_staging/inferno_v4/inferno.vmdl_c",
                "readme",
                "root.txt",
            ]
        );
        let model = vpk
            .entries
            .iter()
            .find(|e| e.path.ends_with("inferno.vmdl_c"))
            .unwrap();
        assert_eq!(model.size, 10);
        assert_eq!(model.archive_index, EMBEDDED_ARCHIVE);
        assert_eq!(vpk.max_chunk_index(), None);
        assert_eq!(vpk.total_size(), 10 + 3 + 1 + 5);
    }

    #[test]
    fn reports_chunk_archives() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big_dir.vpk");
        fs::write(&path, build_vpk_with(&[("sounds/a.vsnd_c", b"abc")], 3)).unwrap();
        assert_eq!(read_directory(&path).unwrap().max_chunk_index(), Some(3));
    }

    #[test]
    fn rejects_files_that_are_not_vpks() {
        let dir = tempfile::tempdir().unwrap();
        let txt = dir.path().join("notes.vpk");
        fs::write(&txt, b"this is just text, not a vpk at all").unwrap();
        assert!(!is_vpk(&txt));
        assert_eq!(read_directory(&txt).unwrap_err().code(), "invalid_vpk");

        let tiny = dir.path().join("tiny.vpk");
        fs::write(&tiny, b"\x34\x12").unwrap();
        assert!(!is_vpk(&tiny));
        assert!(read_directory(&tiny).is_err());
    }

    #[test]
    fn truncated_and_corrupt_trees_fail_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let good = build_vpk(&[("a/b.txt", b"1234"), ("c/d.txt", b"5678")]);

        // Cut the file in the middle of the tree.
        let cut = dir.path().join("cut.vpk");
        fs::write(&cut, &good[..40]).unwrap();
        assert!(read_directory(&cut).is_err());

        // Claim a tree far larger than the file.
        let mut lying = good.clone();
        lying[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
        let lying_path = dir.path().join("lying.vpk");
        fs::write(&lying_path, &lying).unwrap();
        assert!(read_directory(&lying_path).is_err());

        // Break an entry terminator.
        let mut broken = good.clone();
        let pos = broken.windows(2).position(|w| w == [0xff, 0xff]).unwrap();
        broken[pos] = 0;
        let broken_path = dir.path().join("broken.vpk");
        fs::write(&broken_path, &broken).unwrap();
        assert!(read_directory(&broken_path).is_err());

        // Unknown version.
        let mut v9 = good;
        v9[4..8].copy_from_slice(&9u32.to_le_bytes());
        let v9_path = dir.path().join("v9.vpk");
        fs::write(&v9_path, &v9).unwrap();
        assert!(read_directory(&v9_path).is_err());
    }

    #[test]
    fn empty_vpk_has_no_entries() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("empty.vpk");
        fs::write(&path, build_vpk(&[])).unwrap();
        assert!(read_directory(&path).unwrap().entries.is_empty());
    }
}
