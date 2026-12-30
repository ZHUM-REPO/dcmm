//! Pulling `.vpk` files out of downloaded mod archives.
//!
//! Only `.vpk` members are ever written to disk, each under a name we choose
//! ourselves, so path traversal ("zip slip") is impossible by construction and
//! nothing executable from an archive can land on the user's machine. Small
//! text files can be read as well ([`read_small`]), but only into memory.

use crate::error::{Error, IoContext, Result};
use crate::util::sanitize_file_name;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveKind {
    Vpk,
    Zip,
    SevenZ,
    Rar,
}

impl ArchiveKind {
    pub fn label(self) -> &'static str {
        match self {
            ArchiveKind::Vpk => "vpk",
            ArchiveKind::Zip => "zip",
            ArchiveKind::SevenZ => "7z",
            ArchiveKind::Rar => "rar",
        }
    }
}

/// Guards against archive bombs.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Maximum total size of all extracted VPK files.
    pub max_total_bytes: u64,
    /// Maximum number of VPK files taken from one archive.
    pub max_files: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_total_bytes: 16 * 1024 * 1024 * 1024,
            max_files: 512,
        }
    }
}

/// One `.vpk` extracted from an archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractedVpk {
    /// Path of the member inside the archive, with forward slashes.
    pub archive_path: String,
    /// Where it was written.
    pub file: PathBuf,
    pub size: u64,
}

/// Identifies a file by its magic bytes (the extension is only a fallback,
/// because GameBanana uploads are sometimes mislabelled).
pub fn sniff(path: &Path) -> Result<ArchiveKind> {
    let mut magic = [0u8; 8];
    let mut file = File::open(path).ctx("open", path)?;
    let n = file.read(&mut magic).ctx("read", path)?;
    let magic = &magic[..n];

    if magic.starts_with(&[0x34, 0x12, 0xaa, 0x55]) {
        return Ok(ArchiveKind::Vpk);
    }
    if magic.starts_with(b"PK\x03\x04") || magic.starts_with(b"PK\x05\x06") {
        return Ok(ArchiveKind::Zip);
    }
    if magic.starts_with(&[0x37, 0x7a, 0xbc, 0xaf, 0x27, 0x1c]) {
        return Ok(ArchiveKind::SevenZ);
    }
    if magic.starts_with(b"Rar!\x1a\x07") {
        return Ok(ArchiveKind::Rar);
    }
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "zip" => Ok(ArchiveKind::Zip),
        "7z" => Ok(ArchiveKind::SevenZ),
        "rar" => Ok(ArchiveKind::Rar),
        _ => Err(Error::UnsupportedFile(
            path.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string()),
        )),
    }
}

fn has_ending(name: &str, endings: &[&str]) -> bool {
    let lower = name.to_ascii_lowercase();
    if !endings.iter().any(|end| lower.ends_with(end)) {
        return false;
    }
    // macOS resource forks and metadata folders.
    let normalized = lower.replace('\\', "/");
    let base = normalized.rsplit('/').next().unwrap_or("");
    !(normalized.starts_with("__macosx/") || normalized.contains("/__macosx/") || base.starts_with("._"))
}

fn is_vpk_name(name: &str) -> bool {
    has_ending(name, &[".vpk"])
}

fn is_archive_name(name: &str) -> bool {
    has_ending(name, &[".zip", ".7z", ".rar"])
}

fn normalize_member(name: &str) -> String {
    name.replace('\\', "/").trim_start_matches('/').to_string()
}

/// Tracks output names and limits while extracting.
struct Sink<'a> {
    /// Which members are taken, by their names.
    wanted: fn(&str) -> bool,
    dest: &'a Path,
    limits: Limits,
    archive: &'a Path,
    total: u64,
    out: Vec<ExtractedVpk>,
}

impl<'a> Sink<'a> {
    fn new(archive: &'a Path, dest: &'a Path, limits: Limits) -> Result<Self> {
        fs::create_dir_all(dest).ctx("create folder", dest)?;
        Ok(Sink {
            wanted: is_vpk_name,
            dest,
            limits,
            archive,
            total: 0,
            out: Vec::new(),
        })
    }

    fn err(&self, reason: impl Into<String>) -> Error {
        Error::Archive {
            path: self.archive.to_path_buf(),
            reason: reason.into(),
        }
    }

    /// File name for the next member: `<index>_<sanitised base name>`.
    fn next_path(&self, member: &str) -> Result<PathBuf> {
        if self.out.len() >= self.limits.max_files {
            return Err(self.err(format!(
                "more than {} .vpk files in one archive",
                self.limits.max_files
            )));
        }
        let base = member.rsplit('/').next().unwrap_or(member);
        Ok(self
            .dest
            .join(format!("{:03}_{}", self.out.len(), sanitize_file_name(base))))
    }

    /// Streams one member to disk while enforcing the size limit.
    fn write(&mut self, member: &str, reader: &mut dyn Read) -> Result<()> {
        let path = self.next_path(member)?;
        let remaining = self.limits.max_total_bytes.saturating_sub(self.total);
        let mut file = File::create(&path).ctx("create", &path)?;
        let written = io::copy(&mut reader.take(remaining.saturating_add(1)), &mut file).map_err(|e| {
            if crate::error::is_full(&e) {
                return Error::io("write", &path, e);
            }
            let said = e.to_string();
            // A zip archive says so only when the member is read.
            self.err(match said.strip_prefix("compression method not supported: ") {
                Some(number) => packed_oddly(&format!("way {number} of zip files")),
                None => format!("could not extract {member}: {said}"),
            })
        })?;
        if written > remaining {
            drop(file);
            crate::util::discard_file(&path);
            return Err(self.err("the archive expands beyond the size limit"));
        }
        self.record(member, path, written);
        Ok(())
    }

    fn record(&mut self, member: &str, file: PathBuf, size: u64) {
        self.total += size;
        self.out.push(ExtractedVpk {
            archive_path: member.to_string(),
            file,
            size,
        });
    }
}

/// Extracts every `.vpk` found in `source` into `dest` (created if missing).
///
/// `source` may be a zip, 7z or rar archive, or a bare `.vpk` (in which case
/// numbered chunk files next to a `*_dir.vpk` are picked up as well).
pub fn extract_vpks(source: &Path, dest: &Path, limits: Limits) -> Result<Vec<ExtractedVpk>> {
    let kind = sniff(source)?;
    log::info!(
        "extracting .vpk files from {} ({})",
        source.display(),
        kind.label()
    );
    let mut out = match kind {
        ArchiveKind::Vpk => {
            let mut sink = Sink::new(source, dest, limits)?;
            take_bare_vpk(source, &mut sink)?;
            sink.out
        }
        _ => take_out(source, kind, dest, limits, is_vpk_name)?,
    };
    if out.is_empty() && kind != ArchiveKind::Vpk {
        out = from_archives_inside(source, kind, dest, limits)?;
    }
    if out.is_empty() {
        return Err(Error::NoVpkFound(
            source
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| source.display().to_string()),
        ));
    }
    log::info!(
        "extracted {} .vpk file(s), {} bytes",
        out.len(),
        out.iter().map(|vpk| vpk.size).sum::<u64>()
    );
    Ok(out)
}

/// The members of an archive whose names are `wanted`.
fn take_out(source: &Path, kind: ArchiveKind, dest: &Path, limits: Limits, wanted: fn(&str) -> bool) -> Result<Vec<ExtractedVpk>> {
    let mut sink = Sink { wanted, ..Sink::new(source, dest, limits)? };
    match kind {
        ArchiveKind::Vpk => {}
        ArchiveKind::Zip => extract_zip(source, &mut sink)?,
        ArchiveKind::SevenZ => extract_7z(source, &mut sink)?,
        ArchiveKind::Rar => extract_rar(source, &mut sink)?,
    }
    Ok(sink.out)
}

/// Some authors pack each version of a mod by itself, and all of them once
/// more. Each archive inside counts as a folder. Only looked for when there is
/// no VPK outside of them, and not in the archives inside those.
fn from_archives_inside(source: &Path, kind: ArchiveKind, dest: &Path, limits: Limits) -> Result<Vec<ExtractedVpk>> {
    let archives = take_out(source, kind, &dest.join("inside"), Limits { max_files: 64, ..limits }, is_archive_name)?;
    let (mut out, mut left, mut failure) = (Vec::new(), limits, None);
    for (n, archive) in archives.iter().enumerate() {
        log::info!("looking into {}, an archive inside", archive.archive_path);
        let found = sniff(&archive.file).and_then(|kind| take_out(&archive.file, kind, &dest.join(format!("inside_{n}")), left, is_vpk_name));
        crate::util::discard_file(&archive.file);
        match found {
            Ok(vpks) => {
                let folder = archive.archive_path.rsplit_once('.').map_or(archive.archive_path.as_str(), |(name, _)| name);
                for mut vpk in vpks {
                    left.max_total_bytes = left.max_total_bytes.saturating_sub(vpk.size);
                    left.max_files = left.max_files.saturating_sub(1);
                    vpk.archive_path = format!("{folder}/{}", vpk.archive_path);
                    out.push(vpk);
                }
            }
            Err(e) => {
                let e = match e {
                    // Its place in a folder of DCMM's says nothing to anybody.
                    Error::Archive { reason, .. } => Error::Archive { path: archive.archive_path.clone().into(), reason },
                    other => other,
                };
                log::warn!("skipping {}: {e}", archive.archive_path);
                failure.get_or_insert(e);
            }
        }
    }
    match failure {
        Some(e) if out.is_empty() => Err(e),
        _ => Ok(out),
    }
}

fn take_bare_vpk(source: &Path, sink: &mut Sink<'_>) -> Result<()> {
    for (member, path) in bare_vpk_members(source) {
        copy_member(sink, &member, &path)?;
    }
    Ok(())
}

/// A bare `.vpk` and, for a `*_dir.vpk`, the numbered chunk files next to it.
fn bare_vpk_members(source: &Path) -> Vec<(String, PathBuf)> {
    let name = source
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "mod.vpk".into());
    let mut members = vec![(name.clone(), source.to_path_buf())];

    // `foo_dir.vpk` may come with `foo_000.vpk`, `foo_001.vpk`, ...
    let lower = name.to_ascii_lowercase();
    if let (Some(stem), Some(parent)) = (lower.strip_suffix("_dir.vpk"), source.parent()) {
        let mut chunks: Vec<(String, PathBuf)> = crate::util::entries(parent)
            .into_iter()
            .filter_map(|e| {
                let file_name = e.file_name().to_string_lossy().into_owned();
                let l = file_name.to_ascii_lowercase();
                let number = l.strip_prefix(stem)?.strip_prefix('_')?.strip_suffix(".vpk")?;
                (number.len() == 3 && number.chars().all(|c| c.is_ascii_digit())).then(|| (file_name, e.path()))
            })
            .collect();
        chunks.sort();
        members.extend(chunks);
    }
    members
}

fn copy_member(sink: &mut Sink<'_>, member: &str, path: &Path) -> Result<()> {
    let target = sink.next_path(member)?;
    let size = fs::copy(path, &target).ctx("copy", &target)?;
    if sink.total + size > sink.limits.max_total_bytes {
        crate::util::discard_file(&target);
        return Err(sink.err("the files are larger than the size limit"));
    }
    sink.record(member, target, size);
    Ok(())
}

/// `pak01_000.vpk` -> `pak01` (a chunk file's stem); `None` for other names.
fn chunk_stem(lower_name: &str) -> Option<&str> {
    let (stem, number) = lower_name.strip_suffix(".vpk")?.rsplit_once('_')?;
    (number.len() == 3 && number.chars().all(|c| c.is_ascii_digit())).then_some(stem)
}

/// Whether two paths name the same file, ignoring letter case and the kind of
/// slash as Windows does.
fn same_path(a: &Path, b: &Path) -> bool {
    let parts = |path: &Path| path.components().map(|part| part.as_os_str().to_string_lossy().to_lowercase()).collect::<Vec<_>>();
    parts(a) == parts(b)
}

/// One VPK of a selection made by hand: a `*_dir.vpk` with its numbered
/// chunk files, or a VPK on its own.
#[derive(Debug, Clone, PartialEq)]
pub struct VpkPart {
    /// How it is named in the mod: its file name, with its folder inside a
    /// chosen folder in front (`Red/pak01_dir.vpk`).
    pub label: String,
    pub path: PathBuf,
    pub chunks: Vec<PathBuf>,
    /// The file and its chunks together.
    pub size: u64,
}

/// The `.vpk` files in a folder and its subfolders (four levels at most),
/// with their paths inside it, sorted; chunk files next to their
/// `*_dir.vpk` are left to that file.
fn folder_vpks(root: &Path) -> Result<Vec<(String, PathBuf)>> {
    fn walk(dir: &Path, prefix: &str, depth: usize, out: &mut Vec<(String, PathBuf)>) -> Result<()> {
        let mut entries: Vec<fs::DirEntry> = fs::read_dir(dir).ctx("list", dir)?.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else { continue };
            let lower = name.to_ascii_lowercase();
            if kind.is_dir() && depth < 4 {
                walk(&entry.path(), &format!("{prefix}{name}/"), depth + 1, out)?;
            } else if kind.is_file() && lower.ends_with(".vpk") {
                let carried = chunk_stem(&lower).is_some_and(|stem| dir.join(format!("{stem}_dir.vpk")).is_file());
                if !carried {
                    out.push((format!("{prefix}{name}"), entry.path()));
                }
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(root, "", 0, &mut out)?;
    Ok(out)
}

/// What a selection of `.vpk` files and folders made by hand holds, in the
/// order chosen: each VPK once (a folder's VPKs sorted, with their paths
/// inside it), its chunk files with it. Where two places hold a VPK of the
/// same name, the later one gets its folder's name in front, so the two stay
/// apart in one mod. Archives are added on their own, so one in the
/// selection is refused, and so is a chunk file chosen without its
/// directory file.
pub fn plan_vpk_parts(sources: &[PathBuf]) -> Result<Vec<VpkPart>> {
    if sources.is_empty() {
        return Err(Error::invalid("no files were chosen"));
    }
    let file_name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut parts: Vec<VpkPart> = Vec::new();
    let mut taken: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for (index, source) in sources.iter().enumerate() {
        let heads: Vec<(String, PathBuf)> = if source.is_dir() {
            let found = folder_vpks(source)?;
            if found.is_empty() {
                log::warn!("no .vpk files in the folder {}", source.display());
            }
            found
        } else {
            let lower = file_name(source).to_ascii_lowercase();
            if let Some(stem) = chunk_stem(&lower) {
                // A part of a `*_dir.vpk`, which brings its parts along.
                let dir_file = source.with_file_name(format!("{stem}_dir.vpk"));
                if sources.iter().any(|s| same_path(s, &dir_file)) {
                    continue;
                }
                if dir_file.is_file() {
                    return Err(Error::invalid(format!(
                        "{} is a part of {stem}_dir.vpk: choose that file instead",
                        file_name(source)
                    )));
                }
            }
            if sniff(source)? != ArchiveKind::Vpk {
                return Err(Error::invalid(format!(
                    "{} is an archive: add an archive on its own, not together with other files",
                    file_name(source)
                )));
            }
            vec![(file_name(source), source.clone())]
        };
        if heads.is_empty() {
            continue;
        }
        // Same names as an earlier place: put this place's folder name in front.
        let clash = heads.iter().any(|(label, _)| taken.contains(&label.to_ascii_lowercase()));
        let prefix = if clash {
            let folder = if source.is_dir() { file_name(source) } else { source.parent().map(file_name).unwrap_or_default() };
            let folder = if folder.is_empty() { format!("part {}", index + 1) } else { folder };
            let mut candidate = format!("{folder}/");
            let mut n = 2;
            while heads.iter().any(|(label, _)| taken.contains(&format!("{candidate}{label}").to_ascii_lowercase())) {
                candidate = format!("{folder} ({n})/");
                n += 1;
            }
            candidate
        } else {
            String::new()
        };
        for (label, path) in heads {
            if parts.iter().any(|p| same_path(&p.path, &path)) {
                continue;
            }
            let members = bare_vpk_members(&path);
            let size = members.iter().map(|(_, p)| fs::metadata(p).map_or(0, |m| m.len())).sum();
            let chunks = members.into_iter().skip(1).map(|(_, p)| p).collect();
            let label = format!("{prefix}{label}");
            taken.insert(label.to_ascii_lowercase());
            parts.push(VpkPart { label, path, chunks, size });
        }
    }
    if parts.is_empty() {
        return Err(Error::NoVpkFound(file_name(&sources[0])));
    }
    Ok(parts)
}

/// Copies the parts of a mod made by hand into `dest`, in the order given,
/// each `(label, path)` with the chunk files next to it (named after the
/// label's folder), for installing them as one mod.
pub fn copy_vpk_parts(parts: &[(String, PathBuf)], dest: &Path, limits: Limits) -> Result<Vec<ExtractedVpk>> {
    let first = parts.first().ok_or_else(|| Error::invalid("no files were chosen"))?;
    let mut sink = Sink::new(&first.1, dest, limits)?;
    for (label, path) in parts {
        if sniff(path)? != ArchiveKind::Vpk {
            return Err(Error::invalid(format!("{} is not a VPK file", path.display())));
        }
        let folder = label.rsplit_once('/').map(|(f, _)| format!("{f}/")).unwrap_or_default();
        for (index, (member, member_path)) in bare_vpk_members(path).into_iter().enumerate() {
            let name = if index == 0 { label.clone() } else { format!("{folder}{member}") };
            copy_member(&mut sink, &name, &member_path)?;
        }
    }
    log::info!("copied {} chosen VPK(s) with their chunks: {} file(s), {} bytes", parts.len(), sink.out.len(), sink.total);
    Ok(sink.out)
}

/// The VPKs of a download or a chosen file, unpacked into a folder of their
/// own, with the fonts that lie beside them. That takes a while for a big one,
/// and needs nothing of the library: others can use it meanwhile. What the
/// library does not take is deleted at the end.
#[derive(Debug)]
pub struct Unpacked {
    /// The file they are from.
    pub(crate) origin: PathBuf,
    pub(crate) vpks: Vec<ExtractedVpk>,
    pub(crate) fonts: Vec<(String, Vec<u8>)>,
    dir: PathBuf,
}

impl Unpacked {
    /// `dir`: a new folder, see [`crate::Manager::place_to_unpack`].
    pub fn of(source: &Path, dir: PathBuf) -> Result<Unpacked> {
        // The folder goes also when this fails half way.
        let mut unpacked = Unpacked { origin: source.to_path_buf(), vpks: Vec::new(), fonts: Vec::new(), dir };
        unpacked.vpks = extract_vpks(source, &unpacked.dir, Limits::default()).inspect_err(|e| log::info!("{} was not unpacked: {e}", source.display()))?;
        unpacked.fonts = crate::fonts::beside(source);
        Ok(unpacked)
    }
}

impl Drop for Unpacked {
    fn drop(&mut self) {
        crate::util::discard_dir(&self.dir);
    }
}

/// A bare VPK in a folder of DCMM's own, with the chunks beside it, linked into
/// `dest`: it takes no more space, and no time.
pub fn link_vpk(path: &Path, dest: &Path, limits: Limits) -> Result<Vec<ExtractedVpk>> {
    let mut sink = Sink::new(path, dest, limits)?;
    for (member, member_path) in bare_vpk_members(path) {
        let target = sink.next_path(&member)?;
        crate::util::link_or_copy(&member_path, &target, true)?;
        let size = fs::metadata(&target).ctx("inspect", &target)?.len();
        sink.record(&member, target, size);
    }
    Ok(sink.out)
}

/// Takes VPKs out of DCMM's own storage into `dest`, linked where that is
/// possible so that they take no more space. DCMM never changes a stored VPK,
/// it only puts another one in its place.
pub fn link_vpk_parts(parts: &[VpkPart], dest: &Path, limits: Limits) -> Result<Vec<ExtractedVpk>> {
    let first = parts.first().ok_or_else(|| Error::invalid("no files were chosen"))?;
    let mut sink = Sink::new(&first.path, dest, limits)?;
    let mut link = |member: &str, path: &Path| -> Result<()> {
        let target = sink.next_path(member)?;
        crate::util::link_or_copy(path, &target, true)?;
        let size = fs::metadata(&target).ctx("inspect", &target)?.len();
        sink.record(member, target, size);
        Ok(())
    };
    for part in parts {
        link(&part.label, &part.path)?;
        // The numbered files are found again by their names.
        let stem = part.label.strip_suffix("_dir.vpk").unwrap_or(&part.label);
        for (i, chunk) in part.chunks.iter().enumerate() {
            link(&format!("{stem}_{i:03}.vpk"), chunk)?;
        }
    }
    Ok(sink.out)
}

/// DCMM asks for no passwords: whoever has one can unpack the archive.
const LOCKED: &str = "it is protected with a password. Unpack it yourself and add the .vpk files";

fn packed_oddly(how: &str) -> String {
    format!("it is packed in a way DCMM cannot read ({how}). Unpack it yourself and add the .vpk files")
}

fn damaged(detail: &str) -> String {
    format!("it is incomplete or damaged ({detail}). Download it again")
}

fn why_zip(e: zip::result::ZipError) -> String {
    use zip::result::ZipError;
    match e {
        ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED) => LOCKED.into(),
        ZipError::CompressionMethodNotSupported(id) => packed_oddly(&format!("way {id} of zip files")),
        ZipError::InvalidArchive(detail) => damaged(&detail),
        other => other.to_string(),
    }
}

fn why_7z(e: sevenz_rust2::Error) -> String {
    match e {
        sevenz_rust2::Error::PasswordRequired | sevenz_rust2::Error::MaybeBadPassword(_) => LOCKED.into(),
        // Without a password it does not get far enough to ask for one.
        sevenz_rust2::Error::UnsupportedCompressionMethod(how) if how.contains("AES") => LOCKED.into(),
        sevenz_rust2::Error::UnsupportedCompressionMethod(how) => packed_oddly(&how),
        sevenz_rust2::Error::Other(detail) => damaged(&detail),
        sevenz_rust2::Error::ChecksumVerificationFailed | sevenz_rust2::Error::NextHeaderCrcMismatch => damaged("a checksum is wrong"),
        sevenz_rust2::Error::Io(e, _) if e.kind() == io::ErrorKind::UnexpectedEof => damaged("it ends too early"),
        sevenz_rust2::Error::Io(e, about) if about.is_empty() => e.to_string(),
        other => other.to_string(),
    }
}

/// The name of a file in a zip archive, and whether it can be read. Files
/// nobody wants are not opened: one that is packed oddly must not be in the
/// way of the others.
fn zip_member(zip: &mut zip::ZipArchive<File>, index: usize) -> std::result::Result<Option<(String, u64)>, String> {
    let entry = zip.by_index_raw(index).map_err(why_zip)?;
    if !entry.is_file() {
        return Ok(None);
    }
    // Macs and some other programs write UTF-8 and do not say so. Taken for the
    // old letters of DOS, "Grün" would be "Gr├╝n".
    if let Some(name) = std::str::from_utf8(entry.name_raw()).ok().filter(|name| !name.is_ascii()) {
        return Ok(Some((normalize_member(name), entry.size())));
    }
    match entry.name() {
        Ok(name) => Ok(Some((normalize_member(&name), entry.size()))),
        Err(e) => {
            log::warn!("skipping zip member with unreadable name: {e}");
            Ok(None)
        }
    }
}

fn extract_zip(source: &Path, sink: &mut Sink<'_>) -> Result<()> {
    let file = File::open(source).ctx("open", source)?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| sink.err(why_zip(e)))?;
    for index in 0..zip.len() {
        let Some((member, _)) = zip_member(&mut zip, index).map_err(|why| sink.err(why))? else { continue };
        if !(sink.wanted)(&member) {
            continue;
        }
        let mut entry = zip.by_index(index).map_err(|e| sink.err(why_zip(e)))?;
        sink.write(&member, &mut entry)?;
    }
    Ok(())
}

fn extract_7z(source: &Path, sink: &mut Sink<'_>) -> Result<()> {
    // The closure cannot return our error type, so remember it on the side.
    let mut failure: Option<Error> = None;
    let result = sevenz_rust2::decompress_file_with_extract_fn(
        source,
        sink.dest,
        |entry, reader, _suggested| {
            let member = normalize_member(entry.name());
            if entry.is_directory() || !(sink.wanted)(&member) {
                // Solid archives need skipped members to be read through.
                io::copy(reader, &mut io::sink())?;
                return Ok(true);
            }
            match sink.write(&member, reader) {
                Ok(()) => Ok(true),
                Err(e) => {
                    failure = Some(e);
                    Err(sevenz_rust2::Error::Other("extraction aborted".into()))
                }
            }
        },
    );
    if let Some(e) = failure {
        return Err(e);
    }
    result.map_err(|e| sink.err(why_7z(e)))
}

// What the RAR library asks of Windows. The whole program has these anyway;
// the tests of this crate alone do not.
#[cfg(all(windows, feature = "rar"))]
#[link(name = "user32")]
#[link(name = "advapi32")]
#[link(name = "shell32")]
extern "C" {}

#[cfg(feature = "rar")]
fn why_rar(e: unrar::error::UnrarError) -> String {
    match e.code {
        unrar::error::Code::MissingPassword | unrar::error::Code::BadPassword => LOCKED.into(),
        unrar::error::Code::BadData | unrar::error::Code::BadArchive => damaged(&e.to_string()),
        // The library does not say why; a full disk is the likely reason.
        unrar::error::Code::EWrite => "its files could not be written. Is the disk full?".into(),
        _ => e.to_string(),
    }
}

#[cfg(feature = "rar")]
fn extract_rar(source: &Path, sink: &mut Sink<'_>) -> Result<()> {
    let mut archive = unrar::Archive::new(source)
        .open_for_processing()
        .map_err(|e| sink.err(why_rar(e)))?;
    loop {
        let header = match archive.read_header().map_err(|e| sink.err(why_rar(e)))? {
            Some(h) => h,
            None => break,
        };
        let entry = header.entry();
        let member = normalize_member(&entry.filename.to_string_lossy());
        let size = entry.unpacked_size;
        archive = if entry.is_file() && (sink.wanted)(&member) {
            if sink.total.saturating_add(size) > sink.limits.max_total_bytes {
                return Err(sink.err("the archive expands beyond the size limit"));
            }
            let target = sink.next_path(&member)?;
            let next = header
                .extract_to(&target)
                .map_err(|e| sink.err(why_rar(e)))?;
            let written = fs::metadata(&target).map(|m| m.len()).unwrap_or(size);
            sink.record(&member, target, written);
            next
        } else {
            header.skip().map_err(|e| sink.err(why_rar(e)))?
        };
    }
    Ok(())
}

#[cfg(not(feature = "rar"))]
fn extract_rar(_source: &Path, sink: &mut Sink<'_>) -> Result<()> {
    Err(sink.err(
        "this build was compiled without RAR support; extract the .vpk manually and import it",
    ))
}

// ---------------------------------------------------------------------------
// Small files, read into memory
// ---------------------------------------------------------------------------

/// Limits of [`read_small`]: a file, and how many. All of them together may
/// have eight times as many bytes as one.
const SMALL_FILE: u64 = 4 * 1024 * 1024;
const SMALL_COUNT: usize = 100;

/// Collects what [`read_small`] takes.
struct Small<'a> {
    wanted: &'a dyn Fn(&str) -> bool,
    most: u64,
    total: u64,
    out: Vec<(String, Vec<u8>)>,
}

impl Small<'_> {
    /// Whether a member is to be read, by its name and size.
    fn takes(&self, member: &str, size: u64) -> bool {
        let lower = member.to_ascii_lowercase();
        let of_macos = lower.starts_with("__macosx/") || lower.contains("/__macosx/") || lower.rsplit('/').next().is_some_and(|n| n.starts_with("._"));
        !of_macos && size <= self.most && self.total + size <= 8 * self.most && self.out.len() < SMALL_COUNT && (self.wanted)(member)
    }

    /// The size an archive names is not trusted.
    fn read(&mut self, member: String, reader: &mut dyn Read) -> io::Result<()> {
        let mut bytes = Vec::new();
        reader.take(self.most + 1).read_to_end(&mut bytes)?;
        self.put(member, bytes);
        Ok(())
    }

    fn put(&mut self, member: String, bytes: Vec<u8>) {
        if bytes.len() as u64 <= self.most {
            self.total += bytes.len() as u64;
            self.out.push((member, bytes));
        }
    }
}

/// The small files of an archive that `wanted` says yes to, by their paths
/// inside it. They are read into memory; nothing is written to disk.
pub fn read_small(source: &Path, wanted: &dyn Fn(&str) -> bool) -> Result<Vec<(String, Vec<u8>)>> {
    read_some(source, SMALL_FILE, wanted)
}

/// The same for files of at most `most` bytes.
pub fn read_some(source: &Path, most: u64, wanted: &dyn Fn(&str) -> bool) -> Result<Vec<(String, Vec<u8>)>> {
    let err = |reason: String| Error::Archive { path: source.to_path_buf(), reason };
    let mut small = Small { wanted, most, total: 0, out: Vec::new() };
    match sniff(source)? {
        ArchiveKind::Vpk => {}
        ArchiveKind::Zip => {
            let mut zip = zip::ZipArchive::new(File::open(source).ctx("open", source)?).map_err(|e| err(why_zip(e)))?;
            for index in 0..zip.len() {
                let Some((member, size)) = zip_member(&mut zip, index).map_err(err)? else { continue };
                if !small.takes(&member, size) {
                    continue;
                }
                let mut entry = zip.by_index(index).map_err(|e| err(why_zip(e)))?;
                small.read(member, &mut entry).map_err(|e| err(e.to_string()))?;
            }
        }
        ArchiveKind::SevenZ => {
            let failed = |e: sevenz_rust2::Error| err(why_7z(e));
            let mut seven = sevenz_rust2::ArchiveReader::open(source, sevenz_rust2::Password::empty()).map_err(failed)?;
            // Unpacking a large mod for nothing is spared by its list.
            if !seven.archive().files.iter().any(|f| !f.is_directory() && small.takes(&normalize_member(f.name()), f.size())) {
                return Ok(Vec::new());
            }
            seven
                .for_each_entries(|entry, reader| {
                    let member = normalize_member(entry.name());
                    if entry.is_directory() || !small.takes(&member, entry.size()) {
                        // Solid archives need skipped members to be read through.
                        io::copy(reader, &mut io::sink())?;
                    } else {
                        small.read(member, reader)?;
                    }
                    Ok(true)
                })
                .map_err(failed)?;
        }
        ArchiveKind::Rar => read_small_rar(source, &mut small).map_err(err)?,
    }
    Ok(small.out)
}

#[cfg(feature = "rar")]
fn read_small_rar(source: &Path, small: &mut Small<'_>) -> std::result::Result<(), String> {
    let text = why_rar;
    let listed = unrar::Archive::new(source).open_for_listing().map_err(text)?;
    let mut any = false;
    for entry in listed {
        let entry = entry.map_err(text)?;
        any |= entry.is_file() && small.takes(&normalize_member(&entry.filename.to_string_lossy()), entry.unpacked_size);
    }
    if !any {
        return Ok(());
    }
    let mut archive = unrar::Archive::new(source).open_for_processing().map_err(text)?;
    while let Some(header) = archive.read_header().map_err(text)? {
        let entry = header.entry();
        let member = normalize_member(&entry.filename.to_string_lossy());
        archive = if entry.is_file() && small.takes(&member, entry.unpacked_size) {
            let (bytes, next) = header.read().map_err(text)?;
            small.put(member, bytes);
            next
        } else {
            header.skip().map_err(text)?
        };
    }
    Ok(())
}

#[cfg(not(feature = "rar"))]
fn read_small_rar(_source: &Path, _small: &mut Small<'_>) -> std::result::Result<(), String> {
    Err("this build was compiled without RAR support; unpack the archive and open its files".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{build_vpk, write_zip};

    #[test]
    fn small_files_are_read_into_memory_only() {
        let dir = tempfile::tempdir().unwrap();
        let wanted = |name: &str| name.ends_with(".gi") || name.ends_with(".txt");
        let zip = dir.path().join("config.zip");
        let large = vec![b'x'; SMALL_FILE as usize + 1];
        write_zip(&zip, &[("Low/gameinfo.gi", b"one"), ("Low\\video.txt", b"two"), ("__MACOSX/Low/._gameinfo.gi", b"junk"), ("large.txt", &large), ("pak01_dir.vpk", b"vpk"), ("folder.gi/", b"")]);
        let found = read_small(&zip, &wanted).unwrap();
        assert_eq!(found, [("Low/gameinfo.gi".to_string(), b"one".to_vec()), ("Low/video.txt".to_string(), b"two".to_vec())]);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "nothing is written");

        let payload = dir.path().join("payload");
        fs::create_dir_all(payload.join("Low")).unwrap();
        fs::write(payload.join("Low/gameinfo.gi"), b"one").unwrap();
        fs::write(payload.join("readme.md"), b"no").unwrap();
        let seven = dir.path().join("config.7z");
        sevenz_rust2::compress_to_path(&payload, &seven).unwrap();
        let found = read_small(&seven, &wanted).unwrap();
        assert!(found.len() == 1 && found[0].0.ends_with("Low/gameinfo.gi") && found[0].1 == b"one", "{found:?}");
        assert!(read_small(&seven, &|n: &str| n.ends_with(".cfg")).unwrap().is_empty());

        #[cfg(feature = "rar")]
        {
            let rar = dir.path().join("config.rar");
            fs::write(&rar, crate::testutil::build_rar(&[("readme.md", b"no"), ("Low/gameinfo.gi", b"one"), ("Low/video.txt", b"two")])).unwrap();
            let found = read_small(&rar, &wanted).unwrap();
            assert_eq!(found, [("Low/gameinfo.gi".to_string(), b"one".to_vec()), ("Low/video.txt".to_string(), b"two".to_vec())]);
            assert!(read_small(&rar, &|n: &str| n.ends_with(".cfg")).unwrap().is_empty());
        }

        // A bare VPK has none, and what is no archive says so.
        let vpk = dir.path().join("a.vpk");
        fs::write(&vpk, build_vpk(&[("a.txt", b"x")])).unwrap();
        assert!(read_small(&vpk, &wanted).unwrap().is_empty());
        fs::write(dir.path().join("bad.zip"), b"PK\x03\x04junk").unwrap();
        assert_eq!(read_small(&dir.path().join("bad.zip"), &wanted).unwrap_err().code(), "archive");
    }

    fn names(list: &[ExtractedVpk]) -> Vec<&str> {
        list.iter().map(|e| e.archive_path.as_str()).collect()
    }

    #[test]
    fn chosen_files_and_folders_are_planned_as_parts_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        // A folder with two variants, each a pak01_dir.vpk; a chunked VPK and a loose one.
        fs::create_dir_all(root.join("Skin/Red")).unwrap();
        fs::create_dir_all(root.join("Skin/Blue")).unwrap();
        fs::write(root.join("Skin/Red/pak01_dir.vpk"), build_vpk(&[("a.txt", b"r")])).unwrap();
        fs::write(root.join("Skin/Blue/pak01_dir.vpk"), build_vpk(&[("a.txt", b"b")])).unwrap();
        fs::write(root.join("Skin/Blue/pak01_000.vpk"), b"blue chunk").unwrap();
        fs::write(root.join("Skin/readme.txt"), b"not a vpk").unwrap();
        fs::create_dir_all(root.join("Loose")).unwrap();
        fs::write(root.join("Loose/big_dir.vpk"), build_vpk(&[("b.txt", b"x")])).unwrap();
        fs::write(root.join("Loose/big_000.vpk"), b"chunk").unwrap();
        fs::write(root.join("Loose/hud.vpk"), build_vpk(&[("c.txt", b"y")])).unwrap();

        let chosen = vec![
            root.join("Loose/hud.vpk"),
            root.join("Skin"),
            // The chunk comes with its directory file and is not taken twice.
            root.join("Loose/big_000.vpk"),
            root.join("Loose/big_dir.vpk"),
        ];
        let parts = plan_vpk_parts(&chosen).unwrap();
        let labels: Vec<&str> = parts.iter().map(|p| p.label.as_str()).collect();
        assert_eq!(labels, ["hud.vpk", "Blue/pak01_dir.vpk", "Red/pak01_dir.vpk", "big_dir.vpk"]);
        assert_eq!(parts[1].chunks, [root.join("Skin/Blue/pak01_000.vpk")]);
        assert_eq!(parts[3].chunks, [root.join("Loose/big_000.vpk")]);
        let big = fs::metadata(root.join("Loose/big_dir.vpk")).unwrap().len();
        assert_eq!(parts[3].size, big + 5, "a part's size counts its chunks");

        // Copied in another order, with the chunks named after the label's folder.
        let picked: Vec<(String, PathBuf)> = [2, 1, 0].iter().map(|&i| (parts[i].label.clone(), parts[i].path.clone())).collect();
        let out = root.join("out");
        let copied = copy_vpk_parts(&picked, &out, Limits::default()).unwrap();
        assert_eq!(names(&copied), ["Red/pak01_dir.vpk", "Blue/pak01_dir.vpk", "Blue/pak01_000.vpk", "hud.vpk"]);
        assert!(copied.iter().all(|e| e.file.starts_with(&out) && e.file.is_file()));

        // Two places with the same names: the later one gets its folder's name.
        fs::create_dir_all(root.join("Other")).unwrap();
        fs::write(root.join("Other/hud.vpk"), build_vpk(&[("c.txt", b"z")])).unwrap();
        let parts = plan_vpk_parts(&[root.join("Loose/hud.vpk"), root.join("Other/hud.vpk")]).unwrap();
        assert_eq!(parts.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(), ["hud.vpk", "Other/hud.vpk"]);
    }

    #[test]
    fn a_plan_refuses_archives_lone_chunks_and_empty_choices() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let zip = root.join("mod.zip");
        write_zip(&zip, &[("a/pak01_dir.vpk", &build_vpk(&[("a.txt", b"x")]))]);
        let vpk = root.join("one.vpk");
        fs::write(&vpk, build_vpk(&[("a.txt", b"x")])).unwrap();
        let err = plan_vpk_parts(&[vpk, zip]).unwrap_err();
        assert!(err.to_string().contains("is an archive"), "{err}");

        fs::write(root.join("x_dir.vpk"), build_vpk(&[("a.txt", b"x")])).unwrap();
        fs::write(root.join("x_000.vpk"), b"chunk").unwrap();
        let err = plan_vpk_parts(&[root.join("x_000.vpk")]).unwrap_err();
        assert!(err.to_string().contains("choose that file instead"), "{err}");

        fs::create_dir_all(root.join("empty")).unwrap();
        assert_eq!(plan_vpk_parts(&[root.join("empty")]).unwrap_err().code(), "no_vpk_found");
        assert!(plan_vpk_parts(&[]).is_err());
        assert!(copy_vpk_parts(&[("x.vpk".into(), root.join("x_000.vpk"))], &root.join("o"), Limits::default()).is_err());
    }

    #[test]
    fn sniffs_by_magic_then_extension() {
        let dir = tempfile::tempdir().unwrap();
        let vpk = dir.path().join("mod.bin");
        fs::write(&vpk, build_vpk(&[("a.txt", b"x")])).unwrap();
        assert_eq!(sniff(&vpk).unwrap(), ArchiveKind::Vpk);

        let zip = dir.path().join("mislabelled.rar");
        write_zip(&zip, &[("a.txt", b"x")]);
        assert_eq!(sniff(&zip).unwrap(), ArchiveKind::Zip, "magic beats extension");

        let seven = dir.path().join("x.dat");
        fs::write(&seven, [0x37, 0x7a, 0xbc, 0xaf, 0x27, 0x1c, 0, 4]).unwrap();
        assert_eq!(sniff(&seven).unwrap(), ArchiveKind::SevenZ);

        let rar = dir.path().join("y.dat");
        fs::write(&rar, b"Rar!\x1a\x07\x01\x00").unwrap();
        assert_eq!(sniff(&rar).unwrap(), ArchiveKind::Rar);

        let txt = dir.path().join("readme.txt");
        fs::write(&txt, b"hello world").unwrap();
        assert_eq!(sniff(&txt).unwrap_err().code(), "unsupported_file");
    }

    #[test]
    fn zip_extraction_takes_only_vpks_and_ignores_traversal() {
        let dir = tempfile::tempdir().unwrap();
        let vpk_a = build_vpk(&[("models/a.vmdl_c", b"aaaa")]);
        let vpk_b = build_vpk(&[("sounds/b.vsnd_c", b"bb")]);
        let zip = dir.path().join("mod.zip");
        write_zip(
            &zip,
            &[
                ("readme.txt", b"install me"),
                ("Option A/pak01_dir.vpk", &vpk_a),
                ("Option B/PAK01_DIR.VPK", &vpk_b),
                ("../../evil.vpk", &vpk_a),
                ("__MACOSX/Option A/._pak01_dir.vpk", b"junk"),
                ("tools/run.exe", b"MZ"),
                ("folder/", b""),
            ],
        );
        let dest = dir.path().join("out");
        let found = extract_vpks(&zip, &dest, Limits::default()).unwrap();
        assert_eq!(
            names(&found),
            vec!["Option A/pak01_dir.vpk", "Option B/PAK01_DIR.VPK", "../../evil.vpk"]
        );
        // Everything landed directly inside `dest`, under names we chose.
        for item in &found {
            assert_eq!(item.file.parent().unwrap(), dest);
            assert!(crate::vpk::is_vpk(&item.file));
        }
        assert_eq!(fs::read(&found[0].file).unwrap(), vpk_a);
        assert_eq!(found[1].size, vpk_b.len() as u64);
        let written: Vec<_> = fs::read_dir(&dest).unwrap().flatten().collect();
        assert_eq!(written.len(), 3, "no exe, readme or junk extracted");
        assert!(!dir.path().join("evil.vpk").exists());
    }

    #[test]
    fn archive_without_vpks_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("nothing.zip");
        write_zip(&zip, &[("readme.txt", b"hi"), ("img.png", b"png")]);
        let err = extract_vpks(&zip, &dir.path().join("out"), Limits::default()).unwrap_err();
        assert_eq!(err.code(), "no_vpk_found");
    }

    #[test]
    fn size_and_count_limits_are_enforced() {
        let dir = tempfile::tempdir().unwrap();
        let vpk = build_vpk(&[("a.bin", &[7u8; 4096])]);
        let zip = dir.path().join("big.zip");
        write_zip(&zip, &[("one.vpk", &vpk), ("two.vpk", &vpk)]);

        let tight = Limits {
            max_total_bytes: vpk.len() as u64 + 10,
            max_files: 10,
        };
        let err = extract_vpks(&zip, &dir.path().join("o1"), tight).unwrap_err();
        assert_eq!(err.code(), "archive");

        let one_file = Limits {
            max_total_bytes: u64::MAX,
            max_files: 1,
        };
        assert!(extract_vpks(&zip, &dir.path().join("o2"), one_file).is_err());
    }

    #[test]
    fn bare_vpk_brings_its_chunk_files_along() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("src");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("skin_dir.vpk"), build_vpk(&[("a.txt", b"x")])).unwrap();
        fs::write(src.join("skin_000.vpk"), b"chunk0").unwrap();
        fs::write(src.join("skin_001.vpk"), b"chunk1").unwrap();
        fs::write(src.join("other_000.vpk"), b"unrelated").unwrap();
        fs::write(src.join("skin_notes.vpk"), b"unrelated").unwrap();

        let found = extract_vpks(&src.join("skin_dir.vpk"), &dir.path().join("out"), Limits::default())
            .unwrap();
        assert_eq!(names(&found), vec!["skin_dir.vpk", "skin_000.vpk", "skin_001.vpk"]);
        assert_eq!(fs::read(&found[2].file).unwrap(), b"chunk1");
    }

    #[test]
    fn corrupt_archives_fail_with_archive_error() {
        let dir = tempfile::tempdir().unwrap();
        let bad_zip = dir.path().join("bad.zip");
        fs::write(&bad_zip, b"PK\x03\x04 this is not really a zip").unwrap();
        assert_eq!(
            extract_vpks(&bad_zip, &dir.path().join("o"), Limits::default())
                .unwrap_err()
                .code(),
            "archive"
        );
        let bad_7z = dir.path().join("bad.7z");
        fs::write(&bad_7z, [0x37, 0x7a, 0xbc, 0xaf, 0x27, 0x1c, 0, 4, 1, 2, 3]).unwrap();
        assert_eq!(
            extract_vpks(&bad_7z, &dir.path().join("o"), Limits::default())
                .unwrap_err()
                .code(),
            "archive"
        );
    }

    /// Made with 7-Zip: one `skin_dir.vpk`, whose content does not matter here.
    fn made_with_7_zip(name: &str, base64: &str) -> (tempfile::TempDir, PathBuf) {
        use base64::Engine;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name);
        fs::write(&path, base64::engine::general_purpose::STANDARD.decode(base64).unwrap()).unwrap();
        (dir, path)
    }

    #[test]
    fn a_password_or_an_odd_way_of_packing_is_said_and_what_to_do() {
        let why = |name: &str, base64: &str| {
            let (dir, path) = made_with_7_zip(name, base64);
            let some = read_some(&path, 4096, &|_| true).unwrap_err().to_string();
            let all = extract_vpks(&path, &dir.path().join("out"), Limits::default()).unwrap_err().to_string();
            assert_eq!(some, all);
            all
        };
        let locked_7z = "N3q8ryccAAQAcWiQMAAAAAAAAAByAAAAAAAAAP7ShYL53jB5GcK9iEtapKrPLbbiwmONbCXtYD5lBPYrU1mqCYUYXajnEByIH47iL4FiKwwBBAYAAQkwAAcLAQACJAbxBwESUw/qaoxzvU1AQLV9REkiXhu7ISEBAAEADC6DAAAICgH2vBWEAAAFARkAERsAcwBrAGkAbgBfAGQAaQByAC4AdgBwAGsAAAAZABQKAQCimmibL5bdARUGAQAggKSBAAA=";
        let locked_zip = "UEsDBBQAAQAIACaTm132vBWEOgAAAAADAAAMAAAAc2tpbl9kaXIudnBryvh/EacUJNkGt6NARgcPWGd684Z0T5LsoNMfzazkFCDNXia9G92A9DGvbHZ2BysTJ6dL8/mAaj+a6lBLAQI/AxQAAQAIACaTm132vBWEOgAAAAADAAAMACQAAAAAAAAAIICkgQAAAABza2luX2Rpci52cGsKACAAAAAAAAEAGACimmibL5bdAQAAAAAAAAAAAAAAAAAAAABQSwUGAAAAAAEAAQBeAAAAZAAAAAAA";
        for (name, base64) in [("mod.7z", locked_7z), ("mod.zip", locked_zip)] {
            let said = why(name, base64);
            assert!(said.contains("protected with a password. Unpack it yourself"), "{name}: {said}");
        }
        // Deflate64 in a 7z archive.
        let odd = "N3q8ryccAASH6wtJLwAAAAAAAABiAAAAAAAAAJN0lzDlybEJACAMBMBVfgJ3ekhQCyMYwfUtskXSHdwdCudSvH3Ewc5poEmoofyX/9z/AQEEBgABCS8ABwsBAAEDBAEJDIMAAAgKAfa8FYQAAAUBGQsAAAAAAAAAAAAAABEbAHMAawBpAG4AXwBkAGkAcgAuAHYAcABrAAAAGQAUCgEAoppomy+W3QEVBgEAIICkgQAA";
        let said = why("mod.7z", odd);
        assert!(said.contains("cannot read (DEFLATE64). Unpack it yourself"), "{said}");
    }

    #[test]
    fn the_rarer_ways_of_packing_a_zip_file_are_read() {
        let ppmd = "UEsDBD8AAABiACaTm132vBWEJwAAAAADAAAMAAAAc2tpbl9kaXIudnBrBwBz8m8s6JzziDuM0g0Yi641gYI9pFgjGNhv4/2QAAAAAMS2t/YAUEsBAj8DPwAAAGIAJpObXfa8FYQnAAAAAAMAAAwAJAAAAAAAAAAggKSBAAAAAHNraW5fZGlyLnZwawoAIAAAAAAAAQAYAKKaaJsvlt0BAAAAAAAAAAAAAAAAAAAAAFBLBQYAAAAAAQABAF4AAABRAAAAAAA=";
        let lzma = "UEsDBD8AAgAOACaTm132vBWENQAAAAADAAAMAAAAc2tpbl9kaXIudnBrFwEFAF0AEAAAADoaCM522XbTk87gbFx15AYKDfYR6Yf2VoDzP7WHA+ysge2aW2IFf/ytiABQSwECPwM/AAIADgAmk5td9rwVhDUAAAAAAwAADAAkAAAAAAAAACCApIEAAAAAc2tpbl9kaXIudnBrCgAgAAAAAAABABgAoppomy+W3QEAAAAAAAAAAAAAAAAAAAAAUEsFBgAAAAABAAEAXgAAAF8AAAAAAA==";
        for base64 in [ppmd, lzma] {
            let (dir, path) = made_with_7_zip("mod.zip", base64);
            let found = extract_vpks(&path, &dir.path().join("out"), Limits::default()).unwrap();
            assert_eq!(fs::read(&found[0].file).unwrap(), b"the same words again and again. ".repeat(24));
        }
    }

    #[test]
    fn archives_in_an_archive_are_opened_when_there_is_nothing_else() {
        let dir = tempfile::tempdir().unwrap();
        let (red, blue) = (build_vpk(&[("models/x.vmdl_c", b"red")]), build_vpk(&[("models/x.vmdl_c", b"blue")]));
        let packed = |name: &str, members: &[(&str, &[u8])]| {
            let path = dir.path().join(name);
            write_zip(&path, members);
            fs::read(path).unwrap()
        };
        let (one, two) = (packed("1", &[("skin_dir.vpk", &red)]), packed("2", &[("pak01/skin_dir.vpk", &blue), ("readme.txt", b"hi")]));
        let labels = |name: &str, members: &[(&str, &[u8])]| {
            packed(name, members);
            let out = dir.path().join(format!("{name} out"));
            extract_vpks(&dir.path().join(name), &out, Limits::default()).map(|found| found.into_iter().map(|f| (f.archive_path, fs::read(f.file).unwrap())).collect::<Vec<_>>())
        };
        let mac = b"no archive at all".as_slice();
        let both = labels("both.zip", &[("Red v1.2.zip", &one), ("Blue.zip", &two), ("__MACOSX/._Blue.zip", mac)]).unwrap();
        assert_eq!(both, [("Red v1.2/skin_dir.vpk".to_string(), red.clone()), ("Blue/pak01/skin_dir.vpk".to_string(), blue.clone())]);
        // A VPK outside is what the author means; the rest are extras.
        let outside = labels("outside.zip", &[("skin_dir.vpk", &blue), ("old/Red.zip", &one)]).unwrap();
        assert_eq!(outside, [("skin_dir.vpk".to_string(), blue)]);
        // A broken one among them is left out; alone, it is said which.
        let some = labels("some.zip", &[("Broken.zip", mac), ("Red.zip", &one)]).unwrap();
        assert_eq!(some, [("Red/skin_dir.vpk".to_string(), red)]);
        let none = labels("none.zip", &[("Broken.zip", mac)]).unwrap_err().to_string();
        assert!(none.starts_with("could not read archive Broken.zip: it is incomplete or damaged"), "{none}");
        // Not any deeper than that.
        let deep = packed("deep", &[("inner.zip", &one)]);
        assert!(matches!(labels("deeper.zip", &[("Deep.zip", &deep)]).unwrap_err(), Error::NoVpkFound(name) if name == "deeper.zip"));
    }

    #[test]
    fn half_a_download_is_called_that() {
        let dir = tempfile::tempdir().unwrap();
        for (name, whole) in [("mod.7z", "N3q8ryccAASH6wtJLwAAAAAAAABiAAAAAAAAAJN0lzDlybEJACAMBMBVfgJ3ekhQCyMYwfUtskXSHdwdCudSvH3Ewc5poEmoofyX/9z/AQEEBgABCS8ABwsBAAEDBAEJDIMAAAgKAfa8FYQAAAUBGQsAAAAAAAAAAAAAABEbAHMAawBpAG4AXwBkAGkAcgAuAHYAcABrAAAAGQAUCgEAoppomy+W3QEVBgEAIICkgQAA"), ("mod.zip", "UEsDBD8AAABiACaTm132vBWEJwAAAAADAAAMAAAAc2tpbl9kaXIudnBrBwBz8m8s6JzziDuM0g0Yi641gYI9pFgjGNhv4/2QAAAAAMS2t/YAUEsBAj8DPwAAAGIAJpObXfa8FYQnAAAAAAMAAAwAJAAAAAAAAAAggKSBAAAAAHNraW5fZGlyLnZwawoAIAAAAAAAAQAYAKKaaJsvlt0BAAAAAAAAAAAAAAAAAAAAAFBLBQYAAAAAAQABAF4AAABRAAAAAAA=")] {
            let (_dir, path) = made_with_7_zip(name, whole);
            let bytes = fs::read(&path).unwrap();
            fs::write(&path, &bytes[..bytes.len() / 2]).unwrap();
            let said = extract_vpks(&path, &dir.path().join("out"), Limits::default()).unwrap_err().to_string();
            assert!(said.contains("incomplete or damaged") && said.ends_with("Download it again"), "{said}");
        }
    }

    #[test]
    fn names_in_a_zip_are_right_even_if_it_does_not_say_how_they_are_written() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mod.zip");
        write_zip(&path, &[("Grün/ぶき_dir.vpk", b"x")]);
        let mut bytes = fs::read(&path).unwrap();
        // The flag that says "UTF-8" (0x0800), before the file and in the list at the end.
        let flags: Vec<usize> = [(&b"PK\x03\x04"[..], 7), (&b"PK\x01\x02"[..], 9)].into_iter().map(|(mark, at)| bytes.windows(4).position(|w| w == mark).unwrap() + at).collect();
        for at in flags {
            assert_eq!(bytes[at] & 8, 8);
            bytes[at] &= !8;
        }
        fs::write(&path, bytes).unwrap();
        let found = extract_vpks(&path, &dir.path().join("out"), Limits::default()).unwrap();
        assert_eq!(found[0].archive_path, "Grün/ぶき_dir.vpk");
    }

    #[test]
    fn a_file_nobody_wants_is_not_in_the_way() {
        // The way the readme is packed says 6 ("imploded"), which nothing here reads.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mod.zip");
        let vpk = build_vpk(&[("models/x.vmdl_c", b"data")]);
        write_zip(&path, &[("readme.txt", b"hello".as_slice()), ("skin_dir.vpk", &vpk)]);
        let mut bytes = fs::read(&path).unwrap();
        for (start, field) in [(b"PK\x03\x04", 8), (b"PK\x01\x02", 10)] {
            let at = bytes.windows(4).position(|w| w == start).unwrap();
            bytes[at + field..at + field + 2].copy_from_slice(&[6, 0]);
        }
        fs::write(&path, bytes).unwrap();
        let found = extract_vpks(&path, &dir.path().join("out"), Limits::default()).unwrap();
        assert_eq!(found.iter().map(|f| f.archive_path.as_str()).collect::<Vec<_>>(), ["skin_dir.vpk"]);
    }

    #[test]
    fn seven_zip_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let payload = dir.path().join("payload");
        fs::create_dir_all(payload.join("variant")).unwrap();
        let vpk = build_vpk(&[("models/x.vmdl_c", b"data-data-data")]);
        fs::write(payload.join("variant/pak07_dir.vpk"), &vpk).unwrap();
        fs::write(payload.join("readme.txt"), b"read me").unwrap();

        let archive = dir.path().join("mod.7z");
        sevenz_rust2::compress_to_path(&payload, &archive).unwrap();

        let found = extract_vpks(&archive, &dir.path().join("out"), Limits::default()).unwrap();
        assert_eq!(found.len(), 1);
        assert!(found[0].archive_path.ends_with("variant/pak07_dir.vpk"));
        assert_eq!(fs::read(&found[0].file).unwrap(), vpk);
    }

    #[cfg(feature = "rar")]
    #[test]
    fn rar_extraction_takes_only_vpks() {
        use crate::testutil::build_rar;
        let dir = tempfile::tempdir().unwrap();
        let vpk = build_vpk(&[("models/x.vmdl_c", b"rar-packed-model")]);
        let archive = dir.path().join("mod.rar");
        fs::write(
            &archive,
            build_rar(&[
                ("readme.txt", b"hello"),
                ("Skin/pak03_dir.vpk", &vpk),
                ("tools/setup.exe", b"MZ"),
            ]),
        )
        .unwrap();
        assert_eq!(sniff(&archive).unwrap(), ArchiveKind::Rar);

        let dest = dir.path().join("out");
        let found = extract_vpks(&archive, &dest, Limits::default()).unwrap();
        assert_eq!(names(&found), vec!["Skin/pak03_dir.vpk"]);
        assert_eq!(fs::read(&found[0].file).unwrap(), vpk);
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 1, "nothing else was written");

        let empty = dir.path().join("docs.rar");
        fs::write(&empty, build_rar(&[("readme.txt", b"hello")])).unwrap();
        assert_eq!(
            extract_vpks(&empty, &dir.path().join("o2"), Limits::default())
                .unwrap_err()
                .code(),
            "no_vpk_found"
        );

        let corrupt = dir.path().join("corrupt.rar");
        fs::write(&corrupt, b"Rar!\x1a\x07\x01\x00 garbage garbage garbage").unwrap();
        // UnRAR stops quietly at unreadable headers, so damage shows up either
        // as an archive error or as "nothing usable inside".
        let code = extract_vpks(&corrupt, &dir.path().join("o3"), Limits::default())
            .unwrap_err()
            .code();
        assert!(matches!(code, "archive" | "no_vpk_found"), "{code}");
    }
}
