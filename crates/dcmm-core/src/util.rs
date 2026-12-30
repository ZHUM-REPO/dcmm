//! Small filesystem and time helpers shared by the rest of the crate.

use crate::error::{Error, IoContext, Result};
use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::Timestamp;
use serde::{de::DeserializeOwned, Serialize};
use std::fs;
use std::io::{Read, Write};
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Seconds since the Unix epoch.
pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// An address on the internet: never one of the home network or this PC.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            !(ip.is_private() || ip.is_loopback() || ip.is_link_local() || a == 0 || a >= 224 || (a == 100 && (64..128).contains(&b)))
        }
        IpAddr::V6(ip) => ip.segments()[0] & 0xe000 == 0x2000,
    }
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// Process-unique id such as `local-18c2f0a1b3e-0003`.
pub fn new_id(prefix: &str) -> String {
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{:x}-{:04x}", now_millis(), n & 0xffff)
}

/// The start of a year on this PC's clock.
pub fn year_start(year: i32) -> i64 {
    let first = i16::try_from(year).ok().and_then(|y| Date::new(y, 1, 1).ok());
    first.and_then(|day| day.to_zoned(TimeZone::system()).ok()).map_or(0, |t| t.timestamp().as_second())
}

/// Seconds the local time zone is ahead of UTC at the given moment
/// (daylight saving included); 0 when the system cannot tell.
pub fn local_offset_seconds(unix: i64) -> i64 {
    Timestamp::from_second(unix).map_or(0, |t| i64::from(TimeZone::system().to_offset(t).seconds()))
}

/// `YYYY-MM-DD HH:MM:SS` on this computer's clock, the way Steam writes its
/// logs.
pub fn local_stamp(unix: i64) -> String {
    let (y, mo, d, h, mi, s) = civil_from_unix(unix + local_offset_seconds(unix));
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}:{s:02}")
}

/// The moment such a stamp stands for.
pub fn from_local_stamp(stamp: &str) -> Option<i64> {
    let written = DateTime::strptime("%Y-%m-%d %H:%M:%S", stamp).ok()?;
    // An hour that happens twice when the clocks change: the first one.
    written.to_zoned(TimeZone::system()).ok().map(|t| t.timestamp().as_second())
}

/// Keeps a copy of a text file in a folder of copies, as
/// `<name>_<time>.<ext>`; the newest `most` stay. Nothing is written when
/// the newest one holds the same already.
pub fn keep_copy(dir: &Path, name: &str, ext: &str, text: &str, most: usize) -> Result<PathBuf> {
    fs::create_dir_all(dir).ctx("create folder", dir)?;
    let is_one = |p: &PathBuf| p.extension().is_some_and(|e| e == ext) && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(name));
    let mut copies: Vec<PathBuf> = fs::read_dir(dir).ctx("list", dir)?.flatten().map(|e| e.path()).filter(is_one).collect();
    copies.sort();
    let same = copies.last().filter(|p| bytes_of(p).is_some_and(|b| b == text.as_bytes())).cloned();
    let copy = match same {
        Some(latest) => latest,
        None => {
            let stamp = timestamp_for_filename(now_unix());
            let mut target = dir.join(format!("{name}_{stamp}.{ext}"));
            let mut n = 1;
            while target.exists() {
                n += 1;
                target = dir.join(format!("{name}_{stamp}_{n}.{ext}"));
            }
            atomic_write(&target, text.as_bytes())?;
            copies.push(target.clone());
            target
        }
    };
    for old in copies.iter().rev().skip(most) {
        discard_file(old);
    }
    Ok(copy)
}

/// `2026-12-14_21-30-05` in the user's local time. Used for the names of
/// backups and snapshots, so they match the clock the user was looking at.
pub fn timestamp_for_filename(unix: i64) -> String {
    filename_stamp(unix + local_offset_seconds(unix))
}

fn filename_stamp(local_unix: i64) -> String {
    let (y, mo, d, h, mi, s) = civil_from_unix(local_unix);
    format!("{y:04}-{mo:02}-{d:02}_{h:02}-{mi:02}-{s:02}")
}

/// `[2026-12-14][21:30:05]` in local time: the prefix of every log line.
pub fn log_stamp() -> String {
    let now = now_unix();
    let (y, mo, d, h, mi, s) = civil_from_unix(now + local_offset_seconds(now));
    format!("[{y:04}-{mo:02}-{d:02}][{h:02}:{mi:02}:{s:02}]")
}

/// The path as it is really spelled on disk, with links resolved.
///
/// Steam's registry entry is all lower case (`c:/program files (x86)/steam`);
/// this turns it back into `C:\Program Files (x86)\Steam`. A path that does
/// not exist is returned unchanged.
pub fn real_path(path: &Path) -> PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Converts Unix seconds to a UTC calendar date/time
/// (Howard Hinnant's `civil_from_days` algorithm).
pub(crate) fn civil_from_unix(unix: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = unix.div_euclid(86_400);
    let secs = unix.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = if m <= 2 { y + 1 } else { y };
    (
        y,
        m,
        d,
        (secs / 3600) as u32,
        ((secs % 3600) / 60) as u32,
        (secs % 60) as u32,
    )
}

/// Bytes in small hexadecimal digits, as checksums are written.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Modification time of a file in milliseconds since the epoch (0 if unknown).
pub fn mtime_millis(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Writes a file by first writing a sibling temp file and renaming it over the
/// target, so a crash can never leave a half-written JSON or config file.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).ctx("create folder", parent)?;
    }
    let tmp = tmp_sibling(path);
    let mut written = write_through(&tmp, bytes);
    if written.as_ref().is_err_and(crate::error::is_full) && use_reserve(path) {
        written = write_through(&tmp, bytes);
    }
    if let Err(e) = written {
        discard_file(&tmp);
        return Err(Error::io("write", path, e));
    }
    if let Err(e) = patiently(|| fs::rename(&tmp, path)) {
        discard_file(&tmp);
        // Some players protect autoexec.cfg like that.
        if fs::metadata(path).is_ok_and(|m| m.permissions().readonly()) {
            return Err(Error::invalid(format!("{} is write-protected. Take \"Read-only\" off in the file's properties and try again.", path.display())));
        }
        return Err(Error::io("replace", path, e));
    }
    Ok(())
}

fn write_through(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut f = fs::File::create(path)?;
    #[cfg(test)]
    full_disk::look()?;
    f.write_all(bytes)?;
    f.sync_all()
}

/// A disk without room, for tests: writes of this thread fail.
#[cfg(test)]
pub(crate) mod full_disk {
    use std::cell::Cell;
    thread_local! { static WRITES: Cell<(u32, u32)> = const { Cell::new((0, 0)) } }

    /// After `fine` more writes, `fail` of them do not work. Returns how many
    /// of the last time are left.
    pub fn set(fine: u32, fail: u32) -> u32 {
        WRITES.replace((fine, fail)).1
    }

    pub fn look() -> std::io::Result<()> {
        let (fine, fail) = WRITES.get();
        match (fine, fail) {
            (0, 0) => Ok(()),
            (0, _) => {
                WRITES.set((0, fail - 1));
                Err(std::io::ErrorKind::StorageFull.into())
            }
            _ => {
                WRITES.set((fine - 1, fail));
                Ok(())
            }
        }
    }
}

/// The room DCMM keeps for itself in its data folder. When the disk is full, it
/// can still save what somebody changes, and above all take mods away.
const RESERVE: &str = "reserve.bin";
const RESERVE_BYTES: usize = 4 * 1024 * 1024;

/// Hundreds of tests open a library each; only one of them needs all of it.
fn reserve_bytes() -> usize {
    if cfg!(test) && std::env::var_os("DCMM_SMALL_DISK").is_none() { 4096 } else { RESERVE_BYTES }
}

/// Makes the reserve, unless it is there or the disk has no room for it. The
/// bytes are of no pattern: a compressed folder would keep no room with others.
pub fn keep_reserve(root: &Path) {
    let file = root.join(RESERVE);
    let size = reserve_bytes();
    if fs::metadata(&file).is_ok_and(|m| m.len() == size as u64) {
        return;
    }
    let mut state = 0x2545_f491_4f6c_dd1d_u64;
    let bytes: Vec<u8> = (0..size / 8)
        .flat_map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state.to_le_bytes()
        })
        .collect();
    if let Err(e) = write_through(&file, &bytes) {
        log::warn!("no room is kept for a full disk: {e}");
        discard_file(&file);
    }
}

/// Gives up the reserve of the data folder that a file is in. False if there
/// is none (any more).
fn use_reserve(path: &Path) -> bool {
    let Some(file) = path.ancestors().skip(1).map(|dir| dir.join(RESERVE)).find(|file| file.is_file()) else { return false };
    let gone = fs::remove_file(&file);
    match &gone {
        Ok(()) => log::warn!("the disk is full: DCMM uses the {} KB it had kept for this", reserve_bytes() / 1024),
        Err(e) => log::warn!("the disk is full, and {} could not be removed: {e}", file.display()),
    }
    gone.is_ok()
}

/// What an empty file is called that only tries something out in a folder.
pub const PROBE: &str = ".dcmm-probe-";

/// Removes what a write left behind that was cut off: `.library.json.123-4.tmp`,
/// or a try ([`PROBE`]).
pub fn tidy_temp_files(folder: &Path) {
    for entry in entries(folder) {
        let name = entry.file_name().to_string_lossy().into_owned();
        let is_number = |x: &str| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit());
        let is_ours = name.starts_with(PROBE)
            || name
                .strip_prefix('.')
                .and_then(|n| n.strip_suffix(".tmp"))
                .and_then(|n| n.rsplit_once('.'))
                .and_then(|(_, number)| number.split_once('-'))
                .is_some_and(|(process, n)| is_number(process) && is_number(n) && process != std::process::id().to_string());
        if is_ours {
            log::info!("removing {name}, left from a write that was cut off");
            discard_file(entry.path());
        }
    }
}

/// Windows does not rename or delete a file while another program has it open,
/// and virus scanners and the search index do that for a moment with every
/// file that is new. So this tries again for a quarter of a second.
pub fn patiently<T>(mut act: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let mut wait = 8;
    loop {
        match act() {
            Err(e) if wait <= 128 && is_held(&e) => {
                log::debug!("another program has a file open ({e}); trying again in {wait} ms");
                std::thread::sleep(std::time::Duration::from_millis(wait));
                wait *= 2;
            }
            other => return other,
        }
    }
}

/// "Access denied", "used by another process", "locked" and "folder not empty"
/// (a file in it is gone as soon as the other program lets go) in Windows'
/// numbers.
fn is_held(e: &std::io::Error) -> bool {
    cfg!(any(windows, test)) && matches!(e.raw_os_error(), Some(5 | 32 | 33 | 145))
}

fn tmp_sibling(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    // Unique per write, not only per process: two threads saving the same
    // file at once must not share a temp file (the slower one would find it
    // already renamed away).
    static WRITES: AtomicU32 = AtomicU32::new(0);
    let n = WRITES.fetch_add(1, Ordering::Relaxed);
    path.with_file_name(format!(".{name}.{}-{n}.tmp", std::process::id()))
}

/// Reads a JSON file. A missing file yields `None`. A corrupt file is moved
/// aside (`name.corrupt-<time>`) and also yields `None`, so one bad write can
/// never make the app unusable; the event is logged.
pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::io("read", path, e)),
    };
    match serde_json::from_slice::<T>(&bytes) {
        Ok(v) => Ok(Some(v)),
        Err(err) => {
            let aside = path.with_extension(format!("corrupt-{}", now_unix()));
            log::error!(
                "{} could not be parsed ({err}); moving it to {} and starting fresh",
                path.display(),
                aside.display()
            );
            if let Err(e) = fs::rename(path, &aside) {
                log::error!("could not move corrupt file aside: {e}");
            }
            Ok(None)
        }
    }
}

/// What is in a folder. One that is not there is empty; why another cannot be
/// read goes to the log, or "nothing there" would be all anybody ever hears.
pub fn entries(folder: &Path) -> Vec<fs::DirEntry> {
    let read = match fs::read_dir(folder) {
        Ok(read) => read,
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                log::warn!("{} could not be listed: {e}", folder.display());
            }
            return Vec::new();
        }
    };
    let part = |e: std::io::Error| log::warn!("a part of {} could not be listed: {e}", folder.display());
    read.filter_map(|entry| entry.map_err(part).ok()).collect()
}

/// A file's bytes if they can be had; the log says why not, unless there is no
/// such file.
pub fn bytes_of(path: &Path) -> Option<Vec<u8>> {
    match fs::read(path) {
        Ok(bytes) => Some(bytes),
        Err(e) => {
            if e.kind() != std::io::ErrorKind::NotFound {
                log::warn!("{} could not be read: {e}", path.display());
            }
            None
        }
    }
}

/// [`bytes_of`] as text. What is no text in it is replaced.
pub fn text_of(path: &Path) -> Option<String> {
    bytes_of(path).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// A file DCMM can write anew at any time: one that cannot be read counts as
/// not there, and the log says so.
pub fn read_json_or_new<T: DeserializeOwned + Default>(path: &Path) -> T {
    read_json(path)
        .unwrap_or_else(|e| {
            log::warn!("{e}; it is made anew");
            None
        })
        .unwrap_or_default()
}

/// Like [`read_json`] but a parse failure is an error (used for user-supplied files).
pub fn read_json_strict<T: DeserializeOwned>(path: &Path) -> Result<T> {
    let bytes = fs::read(path).ctx("read", path)?;
    serde_json::from_slice(&bytes).map_err(|source| Error::Json {
        path: path.to_path_buf(),
        source,
    })
}

/// Why nothing may be written into a folder. `None`: it may be. A full disk is
/// no such reason: DCMM has ways to go on with one.
///
/// It tries a folder with a file in it. Windows' protection against ransomware
/// lets an empty file through, which nobody can delete then.
pub fn kept_out_of(dir: &Path) -> Option<std::io::Error> {
    use std::io::ErrorKind::{NotFound, PermissionDenied, ReadOnlyFilesystem};
    let trial = dir.join(format!(".try-{}", std::process::id()));
    let tried = fs::create_dir_all(dir).and_then(|()| fs::create_dir(&trial)).and_then(|()| {
        let written = fs::write(trial.join("x"), b"x");
        discard_dir(&trial);
        written
    });
    tried.err().filter(|e| matches!(e.kind(), PermissionDenied | NotFound | ReadOnlyFilesystem))
}

/// Writes one of DCMM's own files. "Read-only" is taken off it: it comes along
/// when somebody protects a whole folder of the game, or copies DCMM's data back
/// from a backup, and means nothing for these files.
pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|source| Error::Json {
        path: path.to_path_buf(),
        source,
    })?;
    #[cfg(windows)]
    unprotect(path);
    atomic_write(path, &bytes)
}

#[cfg(windows)]
fn unprotect(path: &Path) {
    let Some(mut rights) = fs::metadata(path).ok().map(|meta| meta.permissions()).filter(|rights| rights.readonly()) else { return };
    rights.set_readonly(false);
    match fs::set_permissions(path, rights) {
        Ok(()) => log::info!("{} was write-protected; it is DCMM's own, so that is taken off", path.display()),
        Err(e) => log::warn!("{} stays write-protected: {e}", path.display()),
    }
}

/// Makes a string safe to use as a single file name on Windows and Linux.
pub fn sanitize_file_name(name: &str) -> String {
    let mut out: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    out = out.trim().trim_matches('.').to_string();
    if out.is_empty() {
        out = "file".into();
    }
    // Windows reserved device names.
    let stem = out.split('.').next().unwrap_or("").to_ascii_uppercase();
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7",
        "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED.contains(&stem.as_str()) {
        out.insert(0, '_');
    }
    if out.len() > 120 {
        let mut cut = 120;
        while !out.is_char_boundary(cut) {
            cut -= 1;
        }
        out.truncate(cut);
    }
    out
}

pub fn remove_file_if_exists(path: &Path) -> Result<()> {
    match patiently(|| fs::remove_file(path)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Error::io("delete", path, e)),
    }
}

pub fn remove_dir_if_exists(path: &Path) -> Result<()> {
    match patiently(|| fs::remove_dir_all(path)) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(Error::io("delete folder", path, e)),
    }
}

/// Removes a file nobody needs any more. When that does not work nothing is
/// lost, and the log says so.
pub fn discard_file(path: impl AsRef<Path>) {
    if let Err(e) = remove_file_if_exists(path.as_ref()) {
        log::warn!("left behind: {e}");
    }
}

/// The same for a folder.
pub fn discard_dir(path: impl AsRef<Path>) {
    if let Err(e) = remove_dir_if_exists(path.as_ref()) {
        log::warn!("left behind: {e}");
    }
}

/// Takes a folder away if nothing is in it. One with something in it stays,
/// and that is no fault.
pub fn remove_if_empty(folder: &Path) -> bool {
    match fs::remove_dir(folder) {
        Ok(()) => true,
        Err(e) => {
            if folder.exists() && entries(folder).is_empty() {
                log::warn!("the empty folder {} could not be deleted: {e}", folder.display());
            }
            false
        }
    }
}

/// Gives a file or folder its name back after the next step went wrong.
pub fn put_back(moved: &Path, original: &Path) {
    match patiently(|| fs::rename(moved, original)) {
        Ok(()) => log::info!("put back: {}", original.display()),
        Err(e) => log::error!("{} could not be put back; it is still called {}: {e}", original.display(), moved.display()),
    }
}

/// Total size in bytes of all files below `path` (0 if it does not exist).
pub fn dir_size(path: &Path) -> u64 {
    let mut total = 0;
    for entry in entries(path) {
        match entry.metadata() {
            Ok(m) if m.is_dir() => total += dir_size(&entry.path()),
            Ok(m) => total += m.len(),
            Err(_) => {}
        }
    }
    total
}

/// How a file ended up at its destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placed {
    Linked,
    Copied,
}

/// Places `src` at `dst`. With `prefer_link` a hard link is tried first (free
/// and instant when both are on the same drive) and a copy is the fallback.
pub fn link_or_copy(src: &Path, dst: &Path, prefer_link: bool) -> Result<Placed> {
    remove_file_if_exists(dst)?;
    if prefer_link {
        match fs::hard_link(src, dst) {
            Ok(()) => return Ok(Placed::Linked),
            Err(e) => log::debug!(
                "hard link {} -> {} not possible ({e}); copying instead",
                src.display(),
                dst.display()
            ),
        }
    }
    copy_whole(src, dst)?;
    Ok(Placed::Copied)
}

/// Whether both are there and hold the same.
pub fn same_content(a: &Path, b: &Path) -> bool {
    let size = |p: &Path| fs::metadata(p).ok().filter(fs::Metadata::is_file).map(|m| m.len());
    if size(a).is_none() || size(a) != size(b) {
        return false;
    }
    let compare = || -> std::io::Result<bool> {
        let (mut one, mut two) = (fs::File::open(a)?, fs::File::open(b)?);
        let (mut here, mut there) = (vec![0; 1 << 18], vec![0; 1 << 18]);
        loop {
            let read = one.read(&mut here)?;
            if read == 0 {
                return Ok(two.read(&mut there)? == 0);
            }
            two.read_exact(&mut there[..read])?;
            if here[..read] != there[..read] {
                return Ok(false);
            }
        }
    };
    compare().unwrap_or_else(|e| {
        log::warn!("could not compare {} with {}: {e}", a.display(), b.display());
        false
    })
}

/// Copies a file. Half of one does not stay.
fn copy_whole(src: &Path, dst: &Path) -> Result<()> {
    if let Err(e) = fs::copy(src, dst) {
        discard_file(dst);
        // "Not found" can be the source, or that nothing may be made there.
        let action = if e.kind() == std::io::ErrorKind::NotFound && src.is_file() { "write" } else { "copy" };
        return Err(Error::io(action, dst, e));
    }
    Ok(())
}

/// Moves a file, falling back to copy + delete across drives.
pub fn move_file(src: &Path, dst: &Path) -> Result<()> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).ctx("create folder", parent)?;
    }
    remove_file_if_exists(dst)?;
    // quiet: on another drive it is copied, and that says what is wrong.
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    copy_whole(src, dst)?;
    patiently(|| fs::remove_file(src)).ctx("delete", src)?;
    Ok(())
}

/// Recursively copies a directory.
pub fn copy_dir(src: &Path, dst: &Path) -> Result<()> {
    fs::create_dir_all(dst).ctx("create folder", dst)?;
    for entry in fs::read_dir(src).ctx("list", src)? {
        let entry = entry.ctx("list", src)?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if entry.file_type().ctx("inspect", &from)?.is_dir() {
            copy_dir(&from, &to)?;
        } else {
            fs::copy(&from, &to).ctx("copy", &to)?;
        }
    }
    Ok(())
}

/// A byte count for messages people read: `1.5 MB`, `812 KB`, `37 bytes`.
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} bytes");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if value >= 100.0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

/// Percent-encodes everything except unreserved URL characters and the
/// characters listed in `keep`.
pub fn percent_encode(value: &str, keep: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        let c = byte as char;
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~') || keep.contains(c) {
            out.push(c);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_disk_costs_no_file_and_leaves_none_behind() {
        let dir = tempfile::tempdir().unwrap();
        let (file, reserve) = (dir.path().join("store/a.json"), dir.path().join(RESERVE));
        keep_reserve(dir.path());
        assert_eq!(fs::metadata(&reserve).unwrap().len(), reserve_bytes() as u64);
        atomic_write(&file, b"one").unwrap();
        // The room that was kept is enough for this once...
        full_disk::set(0, 1);
        atomic_write(&file, b"two").unwrap();
        assert_eq!((fs::read(&file).unwrap().as_slice(), reserve.exists()), (&b"two"[..], false));
        // ...and then it is said what is wrong. What was there stays.
        full_disk::set(0, 1);
        let e = atomic_write(&file, b"three").unwrap_err();
        assert_eq!(e.code(), "disk_full");
        assert_eq!((fs::read(&file).unwrap().as_slice(), entries(file.parent().unwrap()).len()), (&b"two"[..], 1));
        // It comes back when there is room again, and only then.
        full_disk::set(0, 1);
        keep_reserve(dir.path());
        assert!(!reserve.exists());
        keep_reserve(dir.path());
        assert!(reserve.exists());
    }

    #[test]
    fn only_temp_files_of_a_write_that_was_cut_off_go() {
        let dir = tempfile::tempdir().unwrap();
        let own = format!(".library.json.{}-7.tmp", std::process::id());
        for name in [".library.json.1234567-12.tmp", ".dcmm-probe-p-1a2c45a3c66-0013", &own, ".a.tmp", "library.json", "library.json.12-1.tmp", ".x.1-.tmp", ".x.12.tmp"] {
            fs::write(dir.path().join(name), b"x").unwrap();
        }
        tidy_temp_files(dir.path());
        let mut left: Vec<String> = entries(dir.path()).iter().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        let mut wanted = vec![own, ".a.tmp".into(), ".x.1-.tmp".into(), ".x.12.tmp".into(), "library.json".into(), "library.json.12-1.tmp".into()];
        wanted.sort();
        assert_eq!(left, wanted);
    }

    #[test]
    fn what_is_not_there_is_empty_and_no_fault() {
        let dir = tempfile::tempdir().unwrap();
        let there = dir.path().join("a.txt");
        fs::write(&there, b"one").unwrap();
        assert_eq!(entries(dir.path()).len(), 1);
        assert!(entries(&dir.path().join("none")).is_empty() && entries(&there).is_empty(), "a file has no entries");
        assert_eq!((bytes_of(&there).as_deref(), text_of(&there).as_deref()), (Some(&b"one"[..]), Some("one")));
        assert!(bytes_of(&dir.path().join("none")).is_none() && bytes_of(dir.path()).is_none(), "a folder has no bytes");
        assert_eq!(read_json_or_new::<Vec<u32>>(&there), Vec::<u32>::new());
        assert!(!remove_if_empty(&dir.path().join("none")));
        let folder = dir.path().join("folder");
        fs::create_dir_all(folder.join("inner")).unwrap();
        assert!(!remove_if_empty(&folder) && folder.is_dir());
        assert!(remove_if_empty(&folder.join("inner")) && remove_if_empty(&folder) && !folder.exists());
    }

    #[test]
    fn a_file_another_program_holds_for_a_moment_is_tried_again() {
        let held = || std::io::Error::from_raw_os_error(32);
        let mut tries = 0;
        let done = patiently(|| {
            tries += 1;
            if tries < 3 { Err(held()) } else { Ok(tries) }
        });
        assert_eq!(done.unwrap(), 3);
        // Not for ever, and not for what waiting does not help.
        assert_eq!(patiently(|| Err::<(), _>(held())).unwrap_err().raw_os_error(), Some(32));
        let mut tries = 0;
        assert!(patiently(|| {
            tries += 1;
            Err::<(), _>(std::io::Error::from(std::io::ErrorKind::NotFound))
        })
        .is_err());
        assert_eq!(tries, 1);
    }

    #[test]
    fn concurrent_atomic_writes_to_one_file_all_succeed() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("cache").join("heroes.json");
        let threads: Vec<_> = (0..8)
            .map(|i| {
                let path = path.clone();
                std::thread::spawn(move || {
                    for round in 0..40 {
                        atomic_write(&path, format!("{{\"writer\":{i},\"round\":{round}}}").as_bytes())
                            .expect("every write succeeds");
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        // The file holds one complete document and no temp file is left behind.
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("{\"writer\":") && text.ends_with('}'), "{text}");
        let leftovers: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    #[test]
    fn human_size_picks_a_readable_unit() {
        assert_eq!(human_size(0), "0 bytes");
        assert_eq!(human_size(1023), "1023 bytes");
        assert_eq!(human_size(1024), "1.0 KB");
        assert_eq!(human_size(41_000_000), "39.1 MB");
        assert_eq!(human_size(150 * 1024 * 1024), "150 MB");
        assert_eq!(human_size(3 * 1024 * 1024 * 1024), "3.0 GB");
        assert_eq!(human_size(u64::MAX), "16777216 TB");
    }

    #[test]
    fn civil_conversion_matches_known_dates() {
        assert_eq!(civil_from_unix(0), (1970, 1, 1, 0, 0, 0));
        // 2026-12-14 10:30:05 UTC
        assert_eq!(civil_from_unix(1_797_244_205), (2026, 12, 14, 10, 30, 5));
        // leap day
        assert_eq!(civil_from_unix(1_709_208_000), (2024, 2, 29, 12, 0, 0));
        assert_eq!(filename_stamp(1_797_244_205), "2026-12-14_10-30-05");
    }

    #[test]
    fn file_and_log_stamps_use_local_time() {
        let unix = 1_797_244_205; // 2026-12-14 10:30:05 UTC
        let offset = local_offset_seconds(unix);
        assert!(offset.abs() <= 14 * 3600, "a real UTC offset, got {offset}");
        assert_eq!(timestamp_for_filename(unix), filename_stamp(unix + offset));
        // Three hours east of UTC the name reads 13:30, not 10:30.
        assert_eq!(filename_stamp(unix + 3 * 3600), "2026-12-14_13-30-05");
        // A zone behind UTC can land on the previous day.
        assert_eq!(filename_stamp(unix - 11 * 3600), "2026-12-13_23-30-05");

        let stamp = log_stamp();
        assert_eq!(stamp.len(), "[2026-12-14][21:30:05]".len());
        assert!(stamp.starts_with('[') && stamp.ends_with(']') && stamp.contains("]["));
    }

    #[test]
    fn real_path_resolves_spelling_and_tolerates_missing_paths() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("Steam Library").join("steamapps");
        fs::create_dir_all(&nested).unwrap();
        // `..` segments are resolved, and the result never carries the
        // Windows verbatim prefix.
        let roundabout = nested.join("..").join("steamapps");
        let real = real_path(&roundabout);
        assert_eq!(real, real_path(&nested));
        assert!(real.ends_with("Steam Library/steamapps"));
        assert!(!real.to_string_lossy().starts_with(r"\\?\"));
        // On a case-insensitive file system the stored spelling comes back.
        let shouting = dir.path().join("STEAM LIBRARY");
        if shouting.is_dir() {
            assert!(real_path(&shouting).ends_with("Steam Library"));
        }
        let missing = dir.path().join("nope").join("x");
        assert_eq!(real_path(&missing), missing);
    }

    #[test]
    fn sanitizes_awkward_names() {
        assert_eq!(sanitize_file_name("a/b\\c:d*e?.vpk"), "a_b_c_d_e_.vpk");
        assert_eq!(sanitize_file_name("  ..  "), "file");
        assert_eq!(sanitize_file_name("CON.vpk"), "_CON.vpk");
        assert_eq!(sanitize_file_name("pak01_dir.vpk"), "pak01_dir.vpk");
    }

    #[test]
    fn json_round_trip_and_corrupt_recovery() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("nested/data.json");
        write_json(&file, &vec![1, 2, 3]).unwrap();
        assert_eq!(read_json::<Vec<i32>>(&file).unwrap(), Some(vec![1, 2, 3]));

        fs::write(&file, b"{ not json").unwrap();
        assert_eq!(read_json::<Vec<i32>>(&file).unwrap(), None);
        assert!(!file.exists(), "corrupt file should have been moved aside");
        assert_eq!(read_json::<Vec<i32>>(&file).unwrap(), None);
    }

    #[test]
    fn a_folder_that_may_not_be_written_to_is_noticed() {
        let dir = tempfile::tempdir().unwrap();
        assert!(kept_out_of(&dir.path().join("new/one")).is_none());
        assert_eq!(fs::read_dir(dir.path().join("new/one")).unwrap().count(), 0, "nothing is left behind");
        // A file stands where the folder should be: another problem, told by whoever meets it.
        fs::write(dir.path().join("file"), b"x").unwrap();
        assert!(kept_out_of(&dir.path().join("file")).is_none());
        #[cfg(target_os = "linux")]
        assert!(kept_out_of(Path::new("/proc/dcmm")).is_some());
    }

    #[test]
    #[cfg(windows)]
    fn read_only_is_taken_off_our_own_files() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.json");
        write_json(&file, &1).unwrap();
        let mut rights = fs::metadata(&file).unwrap().permissions();
        rights.set_readonly(true);
        fs::set_permissions(&file, rights).unwrap();
        write_json(&file, &2).unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"2");
        assert!(!fs::metadata(&file).unwrap().permissions().readonly());
    }

    #[test]
    fn link_or_copy_places_identical_content() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("a.bin");
        fs::write(&src, b"hello").unwrap();
        let dst = dir.path().join("b.bin");
        link_or_copy(&src, &dst, true).unwrap();
        assert_eq!(fs::read(&dst).unwrap(), b"hello");
        let dst2 = dir.path().join("c.bin");
        assert_eq!(link_or_copy(&src, &dst2, false).unwrap(), Placed::Copied);
        assert_eq!(fs::read(&dst2).unwrap(), b"hello");
    }

    #[test]
    fn percent_encoding() {
        assert_eq!(percent_encode("a b&c/d", ""), "a%20b%26c%2Fd");
        assert_eq!(percent_encode("-novid +exec x", "+"), "-novid%20+exec%20x");
        assert_eq!(percent_encode("\u{e9}", ""), "%C3%A9");
    }

    #[test]
    fn ids_are_unique() {
        let a = new_id("local");
        let b = new_id("local");
        assert_ne!(a, b);
        assert!(a.starts_with("local-"));
    }
}
