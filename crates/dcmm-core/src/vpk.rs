//! Reading Valve VPK archives, and writing small ones.
//!
//! Deadlock mods ship as VPK v2 files. Most of DCMM needs only the list of
//! paths a mod provides (conflict detection, hero detection, the file
//! browser), so [`read_directory`] reads just the header and the tree.
//! Checking a mod against the game reads a few files' contents
//! ([`read_files`]), and the layer of fixes is written with [`write_vpk`].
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
use crate::util;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const SIGNATURE: u32 = 0x55aa_1234;
/// Archive index meaning "data is stored inside the directory file itself".
pub(crate) const EMBEDDED_ARCHIVE: u16 = 0x7fff;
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
    // quiet: this only asks what kind of file it is. Who reads it hears more.
    File::open(path)
        .and_then(|mut f| f.read_exact(&mut magic))
        .map(|_| u32::from_le_bytes(magic) == SIGNATURE)
        .unwrap_or(false)
}

/// Where one file's bytes are: a few "preload" bytes inside the tree, then
/// `length` bytes at `offset` in the data part of the directory file
/// (`EMBEDDED_ARCHIVE`) or in chunk archive number `archive_index`.
#[derive(Debug, Clone)]
struct Location {
    entry: VpkEntry,
    preload: Vec<u8>,
    offset: u32,
    length: u32,
}

/// Reads the header and tree; returns where the embedded data starts.
fn read_tree(path: &Path) -> Result<(u32, u64, Vec<u8>)> {
    let file = File::open(path).ctx("open", path)?;
    let file_len = file.metadata().ctx("inspect", path)?.len();
    tree_of(file, file_len).map_err(|reason| Error::Vpk { path: path.to_path_buf(), reason })
}

/// The directory of a VPK that is not on a disk, or why it is none.
pub fn directory_of(bytes: &[u8]) -> std::result::Result<VpkDirectory, String> {
    let (version, _, tree) = tree_of(bytes, bytes.len() as u64)?;
    let entries = parse_tree(&tree)?.into_iter().map(|l| l.entry).collect();
    Ok(VpkDirectory { version, entries })
}

fn tree_of(mut file: impl Read, file_len: u64) -> std::result::Result<(u32, u64, Vec<u8>), String> {
    let bad = |reason: &str| reason.to_string();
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
    Ok((version, header_len + tree_size, tree))
}

/// Reads and parses the directory of a VPK file.
pub fn read_directory(path: &Path) -> Result<VpkDirectory> {
    let (version, _, tree) = read_tree(path)?;
    let entries = parse_tree(&tree)
        .map(|locations| locations.into_iter().map(|l| l.entry).collect())
        .map_err(|reason| Error::Vpk {
            path: path.to_path_buf(),
            reason,
        })?;
    Ok(VpkDirectory { version, entries })
}

/// Reads the contents of the files in a VPK whose path `wanted` accepts.
/// `chunks` are the numbered chunk archives in index order (`_000`, `_001`,
/// ...), empty for a single-file VPK. Files larger than `max_file_bytes` are
/// refused, so a hostile archive cannot make DCMM allocate without limit.
pub fn read_files(
    dir: &Path,
    chunks: &[PathBuf],
    wanted: impl Fn(&str) -> bool,
    max_file_bytes: u64,
) -> Result<Vec<(String, Vec<u8>)>> {
    let bad = |reason: String| Error::Vpk {
        path: dir.to_path_buf(),
        reason,
    };
    let (_, data_start, tree) = read_tree(dir)?;
    let mut locations = parse_tree(&tree).map_err(bad)?;
    locations.retain(|l| wanted(&l.entry.path));
    read_locations(dir, data_start, locations, |i| chunks.get(i as usize).cloned(), max_file_bytes)
}

fn read_locations(
    dir: &Path,
    data_start: u64,
    locations: Vec<Location>,
    chunk: impl Fn(u16) -> Option<PathBuf>,
    max_file_bytes: u64,
) -> Result<Vec<(String, Vec<u8>)>> {
    let bad = |reason: String| Error::Vpk {
        path: dir.to_path_buf(),
        reason,
    };
    let mut out = Vec::new();
    let mut open: BTreeMap<u16, (PathBuf, File)> = BTreeMap::new();
    for location in locations {
        let total = location.preload.len() as u64 + location.length as u64;
        if total > max_file_bytes {
            return Err(bad(format!(
                "{} is {total} bytes, more than the {max_file_bytes} allowed",
                location.entry.path
            )));
        }
        let mut data = location.preload;
        if location.length > 0 {
            let index = location.entry.archive_index;
            let (source, start) = if index == EMBEDDED_ARCHIVE {
                (dir.to_path_buf(), data_start + location.offset as u64)
            } else {
                let chunk = chunk(index).ok_or_else(|| {
                    bad(format!("{} is in chunk {index}, which is missing", location.entry.path))
                })?;
                (chunk, location.offset as u64)
            };
            if let std::collections::btree_map::Entry::Vacant(slot) = open.entry(index) {
                let file = File::open(&source).ctx("open", &source)?;
                slot.insert((source.clone(), file));
            }
            let (source, file) = open.get_mut(&index).expect("opened above");
            let source: &Path = source.as_path();
            let len = file.metadata().ctx("inspect", source)?.len();
            if start + location.length as u64 > len {
                return Err(bad(format!("{} runs past the end of {}", location.entry.path, source.display())));
            }
            file.seek(SeekFrom::Start(start)).ctx("read", source)?;
            let at = data.len();
            data.resize(at + location.length as usize, 0);
            file.read_exact(&mut data[at..]).ctx("read", source)?;
        }
        out.push((location.entry.path, data));
    }
    Ok(out)
}

/// The files of one extension in a VPK tree: folder -> [(name, data)].
type Folders<'a> = BTreeMap<String, Vec<(String, &'a [u8])>>;

/// Writes a single-file VPK v2 holding `files` (`path`, contents): every
/// file's data embedded after the tree, with its CRC32. Paths are stored as
/// given (forward slashes); the file is written next to `path` first and then
/// moved into place, so a failed write leaves no half file behind.
pub fn write_vpk(path: &Path, files: &[(String, Vec<u8>)]) -> Result<()> {
    // extension -> folder -> [(name, data)]
    let mut tree: BTreeMap<String, Folders> = BTreeMap::new();
    for (file_path, data) in files {
        let file_path = file_path.replace('\\', "/");
        let (folder, file) = match file_path.rfind('/') {
            Some(i) => (file_path[..i].to_string(), file_path[i + 1..].to_string()),
            None => (" ".to_string(), file_path.clone()),
        };
        let (name, ext) = match file.rfind('.') {
            Some(i) => (file[..i].to_string(), file[i + 1..].to_string()),
            None => (file.clone(), " ".to_string()),
        };
        if name.is_empty() || data.len() > u32::MAX as usize {
            return Err(Error::Vpk {
                path: path.to_path_buf(),
                reason: format!("{file_path} cannot be stored in a VPK"),
            });
        }
        tree.entry(ext).or_default().entry(folder).or_default().push((name, data.as_slice()));
    }
    let mut tree_bytes = Vec::new();
    let mut data_bytes: Vec<u8> = Vec::new();
    for (ext, folders) in &tree {
        tree_bytes.extend_from_slice(ext.as_bytes());
        tree_bytes.push(0);
        for (folder, entries) in folders {
            tree_bytes.extend_from_slice(folder.as_bytes());
            tree_bytes.push(0);
            for (name, data) in entries {
                tree_bytes.extend_from_slice(name.as_bytes());
                tree_bytes.push(0);
                tree_bytes.extend_from_slice(&crc32fast::hash(data).to_le_bytes());
                tree_bytes.extend_from_slice(&0u16.to_le_bytes()); // no preload bytes
                tree_bytes.extend_from_slice(&EMBEDDED_ARCHIVE.to_le_bytes());
                tree_bytes.extend_from_slice(&(data_bytes.len() as u32).to_le_bytes());
                tree_bytes.extend_from_slice(&(data.len() as u32).to_le_bytes());
                tree_bytes.extend_from_slice(&0xffffu16.to_le_bytes());
                data_bytes.extend_from_slice(data);
            }
            tree_bytes.push(0);
        }
        tree_bytes.push(0);
    }
    tree_bytes.push(0);

    let mut out = Vec::with_capacity(28 + tree_bytes.len() + data_bytes.len());
    out.extend_from_slice(&SIGNATURE.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(tree_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&(data_bytes.len() as u32).to_le_bytes()); // file data section
    out.extend_from_slice(&0u32.to_le_bytes()); // archive MD5 section
    out.extend_from_slice(&0u32.to_le_bytes()); // other MD5 section
    out.extend_from_slice(&0u32.to_le_bytes()); // signature section
    out.extend_from_slice(&tree_bytes);
    out.extend_from_slice(&data_bytes);

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).ctx("create", parent)?;
    }
    let temp = path.with_extension(format!("vpk.tmp-{}", std::process::id()));
    let written = std::fs::write(&temp, &out).ctx("write", &temp).and_then(|()| util::patiently(|| std::fs::rename(&temp, path)).ctx("rename", path));
    if written.is_err() {
        util::discard_file(&temp);
    }
    written
}

/// What went into a VPK made out of several.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Joined {
    pub files: usize,
    pub size: u64,
    /// Files that were left out, because an earlier VPK has them, too.
    pub covered: usize,
}

/// Makes one VPK of several, each with its numbered chunk archives. Where two
/// have the same file the first one's is taken, as the game does. The files
/// are copied piece by piece, so that a large mod needs little memory.
pub fn join(parts: &[(PathBuf, Vec<PathBuf>)], out: &Path) -> Result<Joined> {
    let bad = |path: &Path, reason: String| Error::Vpk { path: path.to_path_buf(), reason };
    // Extension, folder and name of each file, and where its bytes are.
    let mut tree: BTreeMap<(String, String), BTreeMap<String, (usize, Location)>> = BTreeMap::new();
    let mut starts = Vec::with_capacity(parts.len());
    let mut done = Joined::default();
    for (i, (dir, _)) in parts.iter().enumerate() {
        let (_, start, bytes) = read_tree(dir)?;
        starts.push(start);
        for location in parse_tree(&bytes).map_err(|e| bad(dir, e))? {
            let path = &location.entry.path;
            let (folder, file) = path.rsplit_once('/').unwrap_or((" ", path));
            let (name, ext) = file.rsplit_once('.').unwrap_or((file, " "));
            let slot = tree.entry((ext.to_string(), folder.to_string())).or_default().entry(name.to_string());
            match slot {
                std::collections::btree_map::Entry::Occupied(_) => done.covered += 1,
                std::collections::btree_map::Entry::Vacant(slot) => {
                    slot.insert((i, location));
                }
            }
        }
    }
    let mut head = Vec::new();
    let mut order: Vec<&(usize, Location)> = Vec::new();
    let mut size: u64 = 0;
    let mut last_ext: Option<&str> = None;
    for ((ext, folder), files) in &tree {
        if last_ext != Some(ext) {
            if last_ext.is_some() {
                head.push(0);
            }
            head.extend_from_slice(ext.as_bytes());
            head.push(0);
            last_ext = Some(ext);
        }
        head.extend_from_slice(folder.as_bytes());
        head.push(0);
        for (name, file) in files {
            let entry = &file.1.entry;
            let at = u32::try_from(size).ok().filter(|at| u64::from(*at) + entry.size <= u64::from(u32::MAX));
            let at = at.ok_or_else(|| bad(out, "more than 4 GB do not fit into one VPK".into()))?;
            head.extend_from_slice(name.as_bytes());
            head.push(0);
            head.extend_from_slice(&entry.crc.to_le_bytes());
            head.extend_from_slice(&0u16.to_le_bytes()); // no preload bytes
            head.extend_from_slice(&EMBEDDED_ARCHIVE.to_le_bytes());
            head.extend_from_slice(&at.to_le_bytes());
            head.extend_from_slice(&(entry.size as u32).to_le_bytes());
            head.extend_from_slice(&0xffffu16.to_le_bytes());
            size += entry.size;
            order.push(file);
        }
        head.push(0);
    }
    if last_ext.is_some() {
        head.push(0);
    }
    head.push(0);
    done.files = order.len();
    if done.files == 0 {
        return Err(bad(out, "there is no file to put into it".into()));
    }

    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).ctx("create", parent)?;
    }
    let temp = out.with_extension(format!("vpk.tmp-{}", std::process::id()));
    let write = || -> Result<()> {
        let mut file = std::io::BufWriter::with_capacity(1 << 20, File::create(&temp).ctx("create", &temp)?);
        for word in [SIGNATURE, 2, head.len() as u32, size as u32, 0, 0, 0] {
            file.write_all(&word.to_le_bytes()).ctx("write", &temp)?;
        }
        file.write_all(&head).ctx("write", &temp)?;
        let mut open: BTreeMap<(usize, u16), (PathBuf, File)> = BTreeMap::new();
        for (i, location) in &order {
            file.write_all(&location.preload).ctx("write", &temp)?;
            if location.length == 0 {
                continue;
            }
            let (dir, chunks) = &parts[*i];
            let index = location.entry.archive_index;
            let embedded = index == EMBEDDED_ARCHIVE;
            let slot = match open.entry((*i, index)) {
                std::collections::btree_map::Entry::Occupied(slot) => slot.into_mut(),
                std::collections::btree_map::Entry::Vacant(slot) => {
                    let source = if embedded { Some(dir) } else { chunks.get(usize::from(index)) };
                    let source = source.ok_or_else(|| bad(dir, format!("{} is in chunk {index}, which is missing", location.entry.path)))?;
                    slot.insert((source.clone(), File::open(source).ctx("open", source)?))
                }
            };
            let (source, from) = (&slot.0, &mut slot.1);
            let start = u64::from(location.offset) + if embedded { starts[*i] } else { 0 };
            from.seek(SeekFrom::Start(start)).ctx("read", source)?;
            let length = u64::from(location.length);
            let copied = std::io::copy(&mut from.take(length), &mut file);
            if copied.map_err(|e| Error::io("copy", if crate::error::is_full(&e) { &temp } else { source }, e))? != length {
                return Err(bad(source, format!("{} runs past its end", location.entry.path)));
            }
        }
        file.flush().ctx("write", &temp)
    };
    if let Err(e) = write().and_then(|()| util::patiently(|| std::fs::rename(&temp, out)).ctx("rename", out)) {
        util::discard_file(&temp);
        return Err(e);
    }
    done.size = size + 28 + head.len() as u64;
    Ok(done)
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

/// One file's entry in the tree, not copied.
struct Record<'a> {
    name: &'a [u8],
    crc: u32,
    archive_index: u16,
    offset: u32,
    length: u32,
    preload: &'a [u8],
}

/// Goes through the tree. `folder` is asked for every folder of every
/// extension, with both in lower case, and says whether `each` gets its files.
fn walk<'a>(
    data: &'a [u8],
    mut folder: impl FnMut(&str, &str) -> bool,
    mut each: impl FnMut(&str, &str, Record<'a>),
) -> std::result::Result<(), String> {
    let mut cur = Cursor { data, pos: 0 };
    let mut count = 0;
    loop {
        let ext = cur.string()?;
        if ext.is_empty() {
            return Ok(());
        }
        let ext = component(ext);
        loop {
            let dir = cur.string()?;
            if dir.is_empty() {
                break;
            }
            let dir = component(dir);
            let wanted = folder(&dir, &ext);
            loop {
                let name = cur.string()?;
                if name.is_empty() {
                    break;
                }
                let crc = cur.u32()?;
                let preload = cur.u16()?;
                let archive_index = cur.u16()?;
                let offset = cur.u32()?;
                let length = cur.u32()?;
                if cur.u16()? != 0xffff {
                    return Err("corrupt directory entry (bad terminator)".into());
                }
                let preload = cur.take(preload as usize)?;
                count += 1;
                if count > MAX_ENTRIES {
                    return Err("too many files in directory tree".into());
                }
                if wanted {
                    each(&dir, &ext, Record { name, crc, archive_index, offset, length, preload });
                }
            }
        }
    }
}

fn joined(dir: &str, name: &str, ext: &str) -> String {
    let mut path = String::with_capacity(dir.len() + name.len() + ext.len() + 2);
    if !dir.is_empty() {
        path.push_str(dir);
        path.push('/');
    }
    path.push_str(name);
    if !ext.is_empty() {
        path.push('.');
        path.push_str(ext);
    }
    path
}

fn location(dir: &str, ext: &str, r: Record) -> Location {
    Location {
        entry: VpkEntry {
            path: joined(dir, &component(r.name), ext),
            crc: r.crc,
            size: r.length as u64 + r.preload.len() as u64,
            archive_index: r.archive_index,
        },
        // Only kept for the files read later; most trees have none.
        preload: r.preload.to_vec(),
        offset: r.offset,
        length: r.length,
    }
}

fn parse_tree(data: &[u8]) -> std::result::Result<Vec<Location>, String> {
    let mut entries = Vec::new();
    walk(data, |_, _| true, |dir, ext, record| entries.push(location(dir, ext, record)))?;
    Ok(entries)
}

/// The files of a VPK in folders that `folder` accepts (folder, extension),
/// without going over the names of all others: the game's own archive lists
/// 160,000 files.
pub fn list_in(path: &Path, folder: impl Fn(&str, &str) -> bool) -> Result<Vec<VpkEntry>> {
    let (_, _, tree) = read_tree(path)?;
    let mut entries = Vec::new();
    walk(&tree, folder, |dir, ext, record| entries.push(location(dir, ext, record).entry))
        .map_err(|reason| Error::Vpk { path: path.to_path_buf(), reason })?;
    Ok(entries)
}

/// The chunk archives beside a directory file of the usual name:
/// `pak01_dir.vpk` has `pak01_000.vpk`, `pak01_001.vpk`, ...
pub fn chunk_beside(dir: &Path, index: u16) -> Option<PathBuf> {
    let name = dir.file_name()?.to_str()?;
    let stem = name.to_ascii_lowercase().strip_suffix("_dir.vpk")?.len();
    Some(dir.with_file_name(format!("{}_{index:03}.vpk", &name[..stem])))
}

/// Reads these files (lower case, forward slashes) out of a VPK. Those it
/// does not have, and those that cannot be read (a missing part of the
/// archive), are left out of the answer; the others come in its order.
pub fn read_named(
    dir: &Path,
    chunk: impl Fn(u16) -> Option<PathBuf>,
    names: &[String],
    max_file_bytes: u64,
) -> Result<Vec<(String, Vec<u8>)>> {
    let mut wanted: HashMap<(&str, &str), Vec<&str>> = HashMap::new();
    for name in names {
        let (folder, file) = name.rsplit_once('/').unwrap_or(("", name));
        let (stem, ext) = file.rsplit_once('.').unwrap_or((file, ""));
        wanted.entry((folder, ext)).or_default().push(stem);
    }
    let (_, data_start, tree) = read_tree(dir)?;
    let mut found = Vec::new();
    walk(
        &tree,
        |folder, ext| wanted.contains_key(&(folder, ext)),
        |folder, ext, record| {
            if wanted[&(folder, ext)].iter().any(|stem| stem.as_bytes().eq_ignore_ascii_case(record.name)) {
                found.push(location(folder, ext, record));
            }
        },
    )
    .map_err(|reason| Error::Vpk { path: dir.to_path_buf(), reason })?;
    let mut out = Vec::with_capacity(found.len());
    for file in found {
        match read_locations(dir, data_start, vec![file], &chunk, max_file_bytes) {
            Ok(read) => out.extend(read),
            Err(e) => log::warn!("a file was passed over: {e}"),
        }
    }
    Ok(out)
}

/// Which of these files (lower case, forward slashes) are in a VPK.
pub fn which_are_in(dir: &Path, names: &[String]) -> Result<Vec<String>> {
    let mut wanted: HashMap<(&str, &str), Vec<&str>> = HashMap::new();
    for name in names {
        let (folder, file) = name.rsplit_once('/').unwrap_or(("", name));
        let (stem, ext) = file.rsplit_once('.').unwrap_or((file, ""));
        wanted.entry((folder, ext)).or_default().push(stem);
    }
    let (_, _, tree) = read_tree(dir)?;
    let mut found = Vec::new();
    walk(
        &tree,
        |folder, ext| wanted.contains_key(&(folder, ext)),
        |folder, ext, record| {
            if let Some(stem) = wanted[&(folder, ext)].iter().find(|stem| stem.as_bytes().eq_ignore_ascii_case(record.name)) {
                let name = if ext.is_empty() { (*stem).to_string() } else { format!("{stem}.{ext}") };
                found.push(if folder.is_empty() { name } else { format!("{folder}/{name}") });
            }
        },
    )
    .map_err(|reason| Error::Vpk { path: dir.to_path_buf(), reason })?;
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{build_vpk, build_vpk_with};
    use std::fs;

    #[test]
    fn a_written_vpk_reads_back_byte_for_byte() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fixes").join("pak01_dir.vpk");
        let text = "\u{feff}\"lang\"\r\n{\r\n}\r\n".as_bytes().to_vec();
        let files = vec![
            ("resource/localization/citadel_main/citadel_main_english.txt".to_string(), text.clone()),
            ("models/heroes_staging/haze/haze.vmdl_c".to_string(), vec![7u8; 70_000]),
            ("readme".to_string(), b"no extension".to_vec()),
            ("top.txt".to_string(), b"no folder".to_vec()),
        ];
        write_vpk(&path, &files).unwrap();
        // Nothing half-written is left next to it.
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);

        let listed = read_directory(&path).unwrap();
        assert_eq!(listed.version, 2);
        assert_eq!(listed.entries.len(), 4);
        let model = listed.entries.iter().find(|e| e.path.ends_with("haze.vmdl_c")).unwrap();
        assert_eq!((model.size, model.crc), (70_000, crc32fast::hash(&[7u8; 70_000])));

        let mut read = read_files(&path, &[], |_| true, 1 << 20).unwrap();
        read.sort();
        let mut expected = files.clone();
        expected.sort();
        assert_eq!(read, expected);

        let ask = ["readme", "models/heroes_staging/haze/haze.vmdl_c", "top.txt", "models/haze.vmdl_c", "top.md"].map(str::to_string);
        let mut there = which_are_in(&path, &ask).unwrap();
        there.sort();
        assert_eq!(there, ["models/heroes_staging/haze/haze.vmdl_c", "readme", "top.txt"]);

        // Only what is asked for, and nothing over the size limit.
        let texts = read_files(&path, &[], |p| p.ends_with(".txt"), 1 << 20).unwrap();
        assert_eq!(texts.len(), 2);
        assert!(read_files(&path, &[], |p| p.ends_with(".vmdl_c"), 1000).is_err());
    }

    #[test]
    fn several_become_one_and_the_first_counts() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str, bytes: Vec<u8>| {
            let path = dir.path().join(name);
            fs::write(&path, bytes).unwrap();
            path
        };
        let top = dir.path().join("top.vpk");
        write_vpk(&top, &[("models/a.vmdl_c".into(), b"mine".to_vec()), ("readme".into(), b"no extension".to_vec())]).unwrap();
        // The next one keeps its file in a part beside it.
        let below = (file("pak01_dir.vpk", build_vpk_with(&[("models/b.vmdl_c", &[7u8; 5000])], 0)), vec![file("pak01_000.vpk", vec![7u8; 5000])]);
        let last = dir.path().join("last.vpk");
        write_vpk(&last, &[("models/a.vmdl_c".into(), b"theirs".to_vec()), ("top.txt".into(), b"no folder".to_vec()), ("materials/c.vtex_c".into(), Vec::new())]).unwrap();
        let out = dir.path().join("new").join("one.vpk");
        let made = join(&[(top.clone(), Vec::new()), below.clone(), (last.clone(), Vec::new())], &out).unwrap();
        assert_eq!((made.files, made.covered, made.size), (5, 1, fs::metadata(&out).unwrap().len()));
        let mut read = read_files(&out, &[], |_| true, 1 << 20).unwrap();
        read.sort();
        let expected = [("materials/c.vtex_c", &b""[..]), ("models/a.vmdl_c", b"mine"), ("models/b.vmdl_c", &[7u8; 5000]), ("readme", b"no extension"), ("top.txt", b"no folder")];
        assert_eq!(read.iter().map(|(p, b)| (p.as_str(), b.as_slice())).collect::<Vec<_>>(), expected);
        // The checksums came along.
        let crc = |path: &Path, name: &str| read_directory(path).unwrap().entries.iter().find(|e| e.path == name).unwrap().crc;
        assert_eq!((crc(&out, "models/a.vmdl_c"), crc(&out, "models/b.vmdl_c"), crc(&out, "top.txt")), (crc(&top, "models/a.vmdl_c"), crc(&below.0, "models/b.vmdl_c"), crc(&last, "top.txt")));

        // A part that is gone, or no file at all: nothing is left behind.
        fs::remove_file(&below.1[0]).unwrap();
        let other = dir.path().join("new").join("two.vpk");
        assert!(join(&[(below.0, Vec::new())], &other).unwrap_err().to_string().contains("chunk 0"));
        assert!(join(&[], &other).is_err());
        assert_eq!(fs::read_dir(out.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn a_few_named_files_are_fetched() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("pak01_dir.vpk");
        let file = |p: &str, d: &[u8]| (p.to_string(), d.to_vec());
        write_vpk(&path, &[file("models/heroes/Haze/haze.vmdl_c", b"model"), file("models/heroes/haze/gun.vmdl_c", b"gun"), file("models/heroes/haze/haze.vtex_c", b"picture"), file("readme", b"top")]).unwrap();
        let names = ["models/heroes/haze/haze.vmdl_c", "readme", "models/heroes/haze/none.vmdl_c", "x/haze.vmdl_c"].map(String::from);
        let mut read = read_named(&path, |_| None, &names, 1 << 20).unwrap();
        read.sort();
        assert_eq!(read, [file("models/heroes/haze/haze.vmdl_c", b"model"), file("readme", b"top")]);
        // One that is too large is passed over, the others still come.
        assert_eq!(read_named(&path, |_| None, &names, 4).unwrap(), [file("readme", b"top")]);
        let mut listed: Vec<String> = list_in(&path, |folder, ext| folder.starts_with("models/") && ext == "vmdl_c").unwrap().into_iter().map(|e| e.path).collect();
        listed.sort();
        assert_eq!(listed, ["models/heroes/haze/gun.vmdl_c", "models/heroes/haze/haze.vmdl_c"]);
        assert_eq!(chunk_beside(Path::new("/g/pak01_dir.vpk"), 7), Some(PathBuf::from("/g/pak01_007.vpk")));
        assert_eq!(chunk_beside(Path::new("/g/pak01_DIR.vpk"), 312), Some(PathBuf::from("/g/pak01_312.vpk")));
        assert_eq!(chunk_beside(Path::new("/g/skin.vpk"), 0), None);
    }

    #[test]
    fn files_in_chunk_archives_and_preload_bytes_are_read() {
        let dir = tempfile::tempdir().unwrap();
        // One file in chunk 0, at offset 0.
        let path = dir.path().join("pak01_dir.vpk");
        fs::write(&path, build_vpk_with(&[("scripts/heroes.vdata_c", b"chunked data")], 0)).unwrap();
        let chunk = dir.path().join("pak01_000.vpk");
        fs::write(&chunk, b"chunked data").unwrap();
        let read = read_files(&path, std::slice::from_ref(&chunk), |_| true, 1 << 20).unwrap();
        assert_eq!(read, vec![("scripts/heroes.vdata_c".to_string(), b"chunked data".to_vec())]);
        // The chunk is missing, or too short: an error, not garbage.
        assert!(read_files(&path, &[], |_| true, 1 << 20).is_err());
        fs::write(&chunk, b"short").unwrap();
        assert!(read_files(&path, &[chunk], |_| true, 1 << 20).is_err());

        // A file whose first bytes sit in the tree ("preload").
        let mut tree = Vec::new();
        tree.extend_from_slice(b"txt\0folder\0name\0");
        tree.extend_from_slice(&0u32.to_le_bytes()); // crc
        tree.extend_from_slice(&3u16.to_le_bytes()); // preload bytes
        tree.extend_from_slice(&EMBEDDED_ARCHIVE.to_le_bytes());
        tree.extend_from_slice(&0u32.to_le_bytes()); // offset
        tree.extend_from_slice(&4u32.to_le_bytes()); // length after the preload
        tree.extend_from_slice(&0xffffu16.to_le_bytes());
        tree.extend_from_slice(b"pre");
        tree.extend_from_slice(b"\0\0\0");
        let mut vpk = Vec::new();
        vpk.extend_from_slice(&SIGNATURE.to_le_bytes());
        vpk.extend_from_slice(&1u32.to_le_bytes());
        vpk.extend_from_slice(&(tree.len() as u32).to_le_bytes());
        vpk.extend_from_slice(&tree);
        vpk.extend_from_slice(b"load");
        let preloaded = dir.path().join("preload_dir.vpk");
        fs::write(&preloaded, vpk).unwrap();
        let read = read_files(&preloaded, &[], |_| true, 1 << 20).unwrap();
        assert_eq!(read, vec![("folder/name.txt".to_string(), b"preload".to_vec())]);
    }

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
