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

fn is_vpk_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    if !lower.ends_with(".vpk") {
        return false;
    }
    // macOS resource forks and metadata folders.
    let normalized = lower.replace('\\', "/");
    let base = normalized.rsplit('/').next().unwrap_or("");
    !(normalized.starts_with("__macosx/") || normalized.contains("/__macosx/") || base.starts_with("._"))
}

fn normalize_member(name: &str) -> String {
    name.replace('\\', "/").trim_start_matches('/').to_string()
}

/// Tracks output names and limits while extracting.
struct Sink<'a> {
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
        let written = io::copy(&mut reader.take(remaining.saturating_add(1)), &mut file)
            .map_err(|e| self.err(format!("could not extract {member}: {e}")))?;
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
    let mut sink = Sink::new(source, dest, limits)?;
    match kind {
        ArchiveKind::Vpk => take_bare_vpk(source, &mut sink)?,
        ArchiveKind::Zip => extract_zip(source, &mut sink)?,
        ArchiveKind::SevenZ => extract_7z(source, &mut sink)?,
        ArchiveKind::Rar => extract_rar(source, &mut sink)?,
    }
    if sink.out.is_empty() {
        return Err(Error::NoVpkFound(
            source
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| source.display().to_string()),
        ));
    }
    log::info!(
        "extracted {} .vpk file(s), {} bytes",
        sink.out.len(),
        sink.total
    );
    Ok(sink.out)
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
        if let Ok(read) = fs::read_dir(parent) {
            let mut chunks: Vec<(String, PathBuf)> = read
                .flatten()
                .filter_map(|e| {
                    let file_name = e.file_name().to_string_lossy().into_owned();
                    let l = file_name.to_ascii_lowercase();
                    let number = l.strip_prefix(stem)?.strip_prefix('_')?.strip_suffix(".vpk")?;
                    (number.len() == 3 && number.chars().all(|c| c.is_ascii_digit()))
                        .then(|| (file_name, e.path()))
                })
                .collect();
            chunks.sort();
            members.extend(chunks);
        }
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

/// Whether two paths name the same file, ignoring letter case as Windows does.
fn same_path(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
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

fn extract_zip(source: &Path, sink: &mut Sink<'_>) -> Result<()> {
    let file = File::open(source).ctx("open", source)?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| sink.err(e.to_string()))?;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|e| sink.err(e.to_string()))?;
        if !entry.is_file() {
            continue;
        }
        let member = match entry.name() {
            Ok(name) => normalize_member(&name),
            Err(e) => {
                log::warn!("skipping zip member with unreadable name: {e}");
                continue;
            }
        };
        if !is_vpk_name(&member) {
            continue;
        }
        if entry.encrypted() {
            return Err(sink.err("password-protected archives are not supported"));
        }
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
            if entry.is_directory() || !is_vpk_name(&member) {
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
    result.map_err(|e| match e {
        sevenz_rust2::Error::PasswordRequired | sevenz_rust2::Error::MaybeBadPassword(_) => {
            sink.err("password-protected archives are not supported")
        }
        other => sink.err(other.to_string()),
    })
}

#[cfg(feature = "rar")]
fn extract_rar(source: &Path, sink: &mut Sink<'_>) -> Result<()> {
    let mut archive = unrar::Archive::new(source)
        .open_for_processing()
        .map_err(|e| sink.err(e.to_string()))?;
    loop {
        let header = match archive.read_header().map_err(|e| sink.err(e.to_string()))? {
            Some(h) => h,
            None => break,
        };
        let entry = header.entry();
        let member = normalize_member(&entry.filename.to_string_lossy());
        let size = entry.unpacked_size;
        archive = if entry.is_file() && is_vpk_name(&member) {
            if sink.total.saturating_add(size) > sink.limits.max_total_bytes {
                return Err(sink.err("the archive expands beyond the size limit"));
            }
            let target = sink.next_path(&member)?;
            let next = header
                .extract_to(&target)
                .map_err(|e| sink.err(format!("could not extract {member}: {e}")))?;
            let written = fs::metadata(&target).map(|m| m.len()).unwrap_or(size);
            sink.record(&member, target, written);
            next
        } else {
            header.skip().map_err(|e| sink.err(e.to_string()))?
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
    let locked = || err("password-protected archives are not supported".into());
    let mut small = Small { wanted, most, total: 0, out: Vec::new() };
    match sniff(source)? {
        ArchiveKind::Vpk => {}
        ArchiveKind::Zip => {
            let mut zip = zip::ZipArchive::new(File::open(source).ctx("open", source)?).map_err(|e| err(e.to_string()))?;
            for index in 0..zip.len() {
                let mut entry = zip.by_index(index).map_err(|e| err(e.to_string()))?;
                let Some(member) = entry.name().ok().map(|n| normalize_member(&n)) else { continue };
                if !entry.is_file() || !small.takes(&member, entry.size()) {
                    continue;
                }
                if entry.encrypted() {
                    return Err(locked());
                }
                small.read(member, &mut entry).map_err(|e| err(e.to_string()))?;
            }
        }
        ArchiveKind::SevenZ => {
            let failed = |e: sevenz_rust2::Error| match e {
                sevenz_rust2::Error::PasswordRequired | sevenz_rust2::Error::MaybeBadPassword(_) => locked(),
                other => err(other.to_string()),
            };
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
    let text = |e: unrar::error::UnrarError| e.to_string();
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
