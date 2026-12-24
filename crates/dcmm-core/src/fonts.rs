//! Fonts that come with a mod.
//!
//! The game's interface takes its fonts from the folder `panorama/fonts`, and
//! of those only the ones that the list `fonts.conf` there names. It reads
//! both from the disk and not out of VPKs, so a font in a mod does nothing by
//! itself. DCMM puts the fonts of the mods that are on into that folder, and
//! their names on the list, and takes them out again with the mod. A font that
//! is called like one of the game's own takes its place; the game's is kept
//! beside the folder and comes back.

use crate::error::{Error, IoContext, Result};
use crate::game::GamePaths;
use crate::manager::Manager;
use crate::model::LooseFont;
use crate::{archive, gameinfo, util, vpk};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

/// A font has at most this many bytes. The largest of the game's has 11 MB.
const MOST_BYTES: u64 = 32 << 20;
/// A mod brings at most this many.
const MOST_FONTS: usize = 64;
/// Where the game looks for them, in a VPK and on the disk.
const FOLDER: &str = "panorama/fonts/";
/// The folder of a mod for those that lay beside its VPKs.
pub(crate) const LOOSE_DIR: &str = "fonts";
const LIST: &str = "fonts.conf";
/// Beside the game's folder of fonts: what was put there, and the game's own
/// fonts that had to make way.
const KEPT_DIR: &str = ".dcmm-fonts";
const RECORD: &str = "placed.json";

const BEGIN: &str = "<!-- DCMM: the fonts of your mods -->";
const END: &str = "<!-- DCMM: end of the fonts of your mods -->";

/// What a font calls itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Names {
    pub family: String,
    /// `Bold`, `Regular`, and the like.
    pub style: String,
}

/// The names in a TrueType or OpenType font; `None` when it is not one.
pub fn names(bytes: &[u8]) -> Option<Names> {
    let u16_at = |at: usize| Some(usize::from(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?)));
    let u32_at = |at: usize| Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?) as usize);
    let kind = bytes.get(..4)?;
    if kind != [0, 1, 0, 0] && kind != b"OTTO" && kind != b"true" {
        return None;
    }
    let mut out = Names::default();
    let table = (0..u16_at(4)?).map(|i| 12 + 16 * i).find(|at| bytes.get(*at..*at + 4) == Some(b"name"));
    let Some(table) = table.and_then(|at| u32_at(at + 8)) else { return Some(out) };
    let (Some(count), Some(texts)) = (u16_at(table + 2), u16_at(table + 4)) else { return Some(out) };
    // The best of each name: in English and for Windows, for Windows, any.
    let mut best = [(0, String::new()), (0, String::new()), (0, String::new()), (0, String::new())];
    for at in (0..count).map(|i| table + 6 + 12 * i) {
        let (Some(platform), Some(language), Some(id), Some(size), Some(place)) = (u16_at(at), u16_at(at + 4), u16_at(at + 6), u16_at(at + 8), u16_at(at + 10)) else { break };
        // The family and the style as designers name them, else as Windows does.
        let Some(slot) = [16, 17, 1, 2].iter().position(|wanted| *wanted == id) else { continue };
        let worth = match (platform, language) {
            (3, 0x409) => 3,
            (3, _) | (0, _) => 2,
            _ => 1,
        };
        let Some(text) = bytes.get(table + texts + place..table + texts + place + size) else { continue };
        if worth <= best[slot].0 {
            continue;
        }
        let text = if platform == 1 { text.iter().map(|b| char::from(*b)).collect() } else { String::from_utf16_lossy(&text.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect::<Vec<_>>()) };
        let text: String = text.chars().filter(|c| !c.is_control()).take(80).collect::<String>().trim().to_string();
        if !text.is_empty() {
            best[slot] = (worth, text);
        }
    }
    let [family, style, plain_family, plain_style] = best.map(|b| b.1);
    out.family = if family.is_empty() { plain_family } else { family };
    out.style = if style.is_empty() { plain_style } else { style };
    Some(out)
}

/// The name of a font's file, from a path in a VPK or an archive, when it is
/// one that can be put into a folder.
fn file_of(path: &str) -> Option<&str> {
    let file = path.rsplit(['/', '\\']).next()?;
    let lower = file.to_ascii_lowercase();
    let stem = lower.strip_suffix(".ttf").or_else(|| lower.strip_suffix(".otf"))?;
    let plain = !stem.is_empty() && file.len() <= 120 && !stem.starts_with('.') && file.chars().all(|c| c.is_alphanumeric() || " ._-+()[]&'!,".contains(c));
    let device = ["con", "prn", "aux", "nul"].contains(&stem) || (stem.len() == 4 && (stem.starts_with("com") || stem.starts_with("lpt")));
    (plain && !device).then_some(file)
}

/// The font that a path in a VPK is for the game's interface.
fn packed(path: &str) -> Option<&str> {
    path.starts_with(FOLDER).then(|| file_of(path)).flatten()
}

/// The names by which the list lets a font in: that of its file, as the game's
/// own list has it, and the font's own.
fn patterns(file: &str, names: &Names) -> Vec<String> {
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    let mut out = vec![stem.to_string()];
    if !names.family.is_empty() && !names.family.eq_ignore_ascii_case(stem) {
        out.push(names.family.clone());
    }
    out
}

/// The list without what DCMM added; `None` when that cannot be told.
fn unlisted(text: &str) -> Option<String> {
    let Some(begin) = text.find(BEGIN) else { return Some(text.to_string()) };
    let end = begin + text[begin..].find(END)? + END.len();
    let from = text[..begin].rfind('\n').map_or(0, |i| i + 1);
    let to = text[end..].find('\n').map_or(text.len(), |i| end + i + 1);
    Some(format!("{}{}", &text[..from], &text[to..]))
}

/// The list with these names on it, and with nothing else of DCMM.
fn listed(text: &str, patterns: &[String]) -> Option<String> {
    let text = unlisted(text)?;
    let lower = text.to_lowercase();
    let escaped = |p: &String| p.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let mut seen = HashSet::new();
    let new: Vec<String> = patterns.iter().map(escaped).filter(|p| !lower.contains(&format!("<fontpattern>{}</fontpattern>", p.to_lowercase())) && seen.insert(p.to_lowercase())).collect();
    if new.is_empty() {
        return Some(text);
    }
    const LAST: &str = "</fontpattern>";
    let at = match text.rfind(LAST) {
        Some(i) => text[i..].find('\n').map_or(i + LAST.len(), |n| i + n + 1),
        None => text.rfind("</fontconfig>")?,
    };
    let line = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut section = if text[..at].ends_with('\n') { String::new() } else { line.to_string() };
    for part in std::iter::once(BEGIN.to_string()).chain(new.iter().map(|p| format!("<fontpattern>{p}</fontpattern>"))).chain([END.to_string()]) {
        section.push('\t');
        section.push_str(&part);
        section.push_str(line);
    }
    Some(format!("{}{section}{}", &text[..at], &text[at..]))
}

/// Where a font of a mod lies.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Lies {
    File(PathBuf),
    In { dir: PathBuf, chunks: Vec<PathBuf>, path: String },
}

impl Lies {
    fn read(&self) -> Result<Vec<u8>> {
        match self {
            Lies::File(path) => fs::read(path).ctx("read", path),
            Lies::In { dir, chunks, path } => {
                let found = vpk::read_files(dir, chunks, |p| p == path, MOST_BYTES)?;
                found.into_iter().next().map(|f| f.1).ok_or_else(|| Error::invalid(format!("{path} is not in {}", dir.display())))
            }
        }
    }
}

/// A font that belongs into the game's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Wanted {
    file: String,
    /// Tells one version of the font from another: the sum of its bytes, as
    /// the mod has it.
    mark: u32,
    size: u64,
    mod_id: String,
    lies: Lies,
}

/// How a font got into the game's folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum How {
    /// The game has none of that name.
    Added,
    /// The game's own is kept.
    Replaced,
    /// It is the game's own.
    Same,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Placed {
    file: String,
    mark: u32,
    /// The sum of the bytes that were written.
    crc: u32,
    size: u64,
    /// When the file in the game's folder was last changed.
    time: i64,
    mod_id: String,
    patterns: Vec<String>,
    how: How,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Record {
    fonts: Vec<Placed>,
}

/// The game's folder of fonts.
struct Folder {
    fonts: PathBuf,
    kept: PathBuf,
}

fn stamp(path: &Path) -> Option<(u64, i64)> {
    fs::metadata(path).ok().filter(fs::Metadata::is_file).map(|m| (m.len(), util::mtime_millis(&m)))
}

fn same_name(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

impl Folder {
    /// `None` when the game does not have one with a list in it.
    fn of(game: &GamePaths) -> Option<Folder> {
        let panorama = game.citadel().join("panorama");
        let folder = Folder { fonts: panorama.join("fonts"), kept: panorama.join(KEPT_DIR) };
        folder.fonts.join(LIST).is_file().then_some(folder)
    }

    fn record(&self) -> Record {
        util::read_json(&self.kept.join(RECORD)).ok().flatten().unwrap_or_default()
    }

    fn save(&self, record: &Record) -> Result<()> {
        if record.fonts.is_empty() {
            util::remove_file_if_exists(&self.kept.join(RECORD))?;
            // Stays when a font of the game is still in there.
            let _ = fs::remove_dir(self.kept.join("originals"));
            let _ = fs::remove_dir(&self.kept);
            return Ok(());
        }
        fs::create_dir_all(&self.kept).ctx("create folder", &self.kept)?;
        util::write_json(&self.kept.join(RECORD), record)
    }

    fn original(&self, file: &str) -> PathBuf {
        self.kept.join("originals").join(file.to_ascii_lowercase())
    }

    /// Whether the folder and its list are as they should be, as far as that
    /// can be told without reading fonts.
    fn is_right(&self, wanted: &[Wanted]) -> bool {
        let record = self.record();
        let same = record.fonts.len() == wanted.len() && record.fonts.iter().zip(wanted).all(|(p, w)| p.file == w.file && p.mark == w.mark && p.size == w.size && stamp(&self.fonts.join(&p.file)) == Some((p.size, p.time)));
        if !same {
            return false;
        }
        let all: Vec<String> = record.fonts.iter().flat_map(|p| p.patterns.clone()).collect();
        match fs::read_to_string(self.fonts.join(LIST)) {
            // One that cannot be changed is as right as it gets.
            Ok(text) => listed(&text, &all).is_none_or(|right| right == text),
            Err(_) => true,
        }
    }

    /// Takes a font out that DCMM put in, and gives the game its own back.
    fn take_out(&self, placed: &Placed) -> Result<()> {
        let path = self.fonts.join(&placed.file);
        let original = self.original(&placed.file);
        if placed.how == How::Same {
            return Ok(());
        }
        let ours = match fs::read(&path) {
            Ok(bytes) => crc32fast::hash(&bytes) == placed.crc,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
            Err(e) => return Err(Error::io("read", &path, e)),
        };
        if !ours {
            // An update or a repair of the game put its own there.
            log::info!("fonts: {} was changed since DCMM put it there, so it stays", path.display());
            return util::remove_file_if_exists(&original);
        }
        if placed.how == How::Replaced {
            if !original.is_file() {
                // Better a font of a mod than none.
                log::warn!("fonts: the game's own {} is not kept any more; it comes back when Steam verifies the game's files", placed.file);
                return Ok(());
            }
            util::atomic_write(&path, &fs::read(&original).ctx("read", &original)?)?;
            return util::remove_file_if_exists(&original);
        }
        util::remove_file_if_exists(&path)
    }

    /// Puts a font in. What is there under its name and is not of DCMM is kept.
    fn put_in(&self, wanted: &Wanted, before: Option<&Placed>) -> Result<Placed> {
        let path = self.fonts.join(&wanted.file);
        let bytes = wanted.lies.read()?;
        let names = names(&bytes).ok_or_else(|| Error::invalid(format!("{} is not a font", wanted.file)))?;
        let there = match fs::read(&path) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(Error::io("read", &path, e)),
        };
        let crc = |b: &[u8]| crc32fast::hash(b);
        let how = match (&there, before) {
            (Some(there), Some(before)) if before.how != How::Same && crc(there) == before.crc => before.how,
            (Some(there), _) if *there == bytes => How::Same,
            (Some(there), _) => {
                let original = self.original(&wanted.file);
                let folder = self.kept.join("originals");
                fs::create_dir_all(&folder).ctx("create folder", &folder)?;
                util::atomic_write(&original, there)?;
                log::info!("fonts: the game's own {} is kept in {}", wanted.file, original.display());
                How::Replaced
            }
            (None, _) => How::Added,
        };
        if there.as_deref() != Some(&bytes) {
            util::atomic_write(&path, &bytes)?;
        }
        let (size, time) = stamp(&path).ok_or_else(|| Error::invalid(format!("{} is not there after it was written", path.display())))?;
        Ok(Placed { file: wanted.file.clone(), mark: wanted.mark, crc: crc(&bytes), size, time, mod_id: wanted.mod_id.clone(), patterns: patterns(&wanted.file, &names), how })
    }

    /// Puts these fonts into the game and takes out the others that DCMM put
    /// there. What could not be done is told by the names of the files.
    fn set(&self, wanted: &[Wanted]) -> Result<Vec<(String, String)>> {
        let mut record = self.record();
        let mut problems = Vec::new();
        let (mut taken, mut put) = (0, 0);
        for old in std::mem::take(&mut record.fonts) {
            if wanted.iter().any(|w| same_name(&w.file, &old.file)) {
                record.fonts.push(old);
            } else if let Err(e) = self.take_out(&old) {
                problems.push((old.file.clone(), e.to_string()));
                record.fonts.push(old);
            } else {
                taken += 1;
            }
        }
        self.save(&record)?;
        for font in wanted {
            let at = record.fonts.iter().position(|p| same_name(&p.file, &font.file));
            match self.put_in(font, at.map(|i| &record.fonts[i])) {
                Ok(placed) => {
                    put += usize::from(at.is_none_or(|i| record.fonts[i].crc != placed.crc));
                    match at {
                        Some(i) => record.fonts[i] = placed,
                        None => record.fonts.push(placed),
                    }
                    // Saved each time: a font of the game must not be lost
                    // when something stops this halfway.
                    self.save(&record)?;
                }
                Err(e) => problems.push((font.file.clone(), e.to_string())),
            }
        }
        // In the order they are wanted in, to see whether all is right.
        let place = |p: &Placed| wanted.iter().position(|w| same_name(&w.file, &p.file)).unwrap_or(usize::MAX);
        record.fonts.sort_by_key(place);
        self.save(&record)?;

        let list = self.fonts.join(LIST);
        let text = fs::read_to_string(&list).ctx("read", &list)?;
        let all: Vec<String> = record.fonts.iter().flat_map(|p| p.patterns.clone()).collect();
        match listed(&text, &all) {
            Some(right) if right != text => {
                util::atomic_write(&list, right.as_bytes())?;
                log::info!("fonts: {} names {} font(s) of mods now", list.display(), record.fonts.len());
            }
            Some(_) => {}
            None => problems.push((LIST.to_string(), "the game's list of fonts has a form DCMM does not know".to_string())),
        }
        if put + taken > 0 {
            log::info!("fonts: {put} put into {}, {taken} taken out", self.fonts.display());
        }
        for (file, why) in &problems {
            log::warn!("fonts: {file}: {why}");
        }
        Ok(problems)
    }
}

/// A font of a mod, as its page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModFont {
    pub file: String,
    #[serde(flatten)]
    pub names: Names,
    pub size: u64,
    /// The game has one of this name, which it takes the place of.
    pub replaces: bool,
    /// It is the game's own font.
    pub same: bool,
    /// The mod above whose font of the same name is used instead.
    pub beaten_by: Option<String>,
    /// It is in the game's folder now.
    pub in_game: bool,
    /// Why it could not be put there.
    pub problem: Option<String>,
}

/// The fonts that lie beside the VPKs in an archive.
pub(crate) fn beside(archive: &Path) -> Vec<(String, Vec<u8>)> {
    let found = archive::read_some(archive, MOST_BYTES, &|name| file_of(name).is_some()).unwrap_or_else(|e| {
        log::warn!("fonts: {} could not be looked through: {e}", archive.display());
        Vec::new()
    });
    found.into_iter().filter_map(|(path, bytes)| Some((file_of(&path)?.to_string(), bytes))).collect()
}

/// Font files in these folders, four levels deep at most. What is chosen as a
/// file is left out: a font is no mod.
pub(crate) fn in_folders(paths: &[PathBuf]) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        let mut entries: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
        entries.sort();
        for path in entries {
            if path.is_dir() && depth < 4 {
                walk(&path, depth + 1, out);
            } else if out.len() < MOST_FONTS && path.is_file() && path.file_name().is_some_and(|n| file_of(&n.to_string_lossy()).is_some()) {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    for path in paths.iter().filter(|p| p.is_dir()) {
        walk(path, 0, &mut out);
    }
    out
}

/// Fonts chosen by hand, with the names of their files.
pub(crate) fn read(files: &[PathBuf]) -> Vec<(String, Vec<u8>)> {
    files
        .iter()
        .filter_map(|path| {
            let name = path.file_name()?.to_string_lossy().into_owned();
            let file = file_of(&name)?.to_string();
            let small = fs::metadata(path).is_ok_and(|m| m.len() <= MOST_BYTES);
            match small.then(|| fs::read(path)) {
                Some(Ok(bytes)) => Some((file, bytes)),
                Some(Err(e)) => {
                    log::warn!("fonts: {} could not be read: {e}", path.display());
                    None
                }
                None => None,
            }
        })
        .collect()
}

/// Links the fonts of a mod into another folder for it; those that are not
/// there any more are left out.
pub(crate) fn carry(from: &Path, to: &Path, fonts: Vec<LooseFont>) -> Vec<LooseFont> {
    let (from, to) = (from.join(LOOSE_DIR), to.join(LOOSE_DIR));
    fonts
        .into_iter()
        .filter(|f| {
            let carried = fs::create_dir_all(&to).map_err(|e| Error::io("create folder", &to, e)).and_then(|()| util::link_or_copy(&from.join(&f.file), &to.join(&f.file), true));
            carried.map_err(|e| log::warn!("fonts: {} was not carried over: {e}", f.file)).is_ok()
        })
        .collect()
}

/// Keeps fonts in the folder of a mod. Of two with the same name the first
/// counts; what is not a font is left out.
/// `before` are those that are in the folder already.
pub(crate) fn keep(found: Vec<(String, Vec<u8>)>, mod_dir: &Path, before: Vec<LooseFont>) -> Result<Vec<LooseFont>> {
    let mut fonts: Vec<LooseFont> = Vec::new();
    let folder = mod_dir.join(LOOSE_DIR);
    for (file, bytes) in found {
        if fonts.len() == MOST_FONTS || fonts.iter().any(|f| same_name(&f.file, &file)) {
            continue;
        }
        if names(&bytes).is_none() {
            log::info!("fonts: {file} is not a font DCMM knows, so it is left out");
            continue;
        }
        fs::create_dir_all(&folder).ctx("create folder", &folder)?;
        util::atomic_write(&folder.join(&file), &bytes)?;
        fonts.push(LooseFont { crc: crc32fast::hash(&bytes), size: bytes.len() as u64, file });
    }
    let still: Vec<LooseFont> = before.into_iter().filter(|old| !fonts.iter().any(|f| same_name(&f.file, &old.file))).collect();
    fonts.extend(still);
    if !fonts.is_empty() {
        log::info!("fonts: {} beside the VPKs: {}", fonts.len(), fonts.iter().map(|f| f.file.as_str()).collect::<Vec<_>>().join(", "));
    }
    Ok(fonts)
}

impl Manager {
    /// The fonts a mod brings, each file once: those beside its VPKs, then
    /// those in its VPKs that are in use.
    fn fonts_in(&mut self, id: &str) -> Result<Vec<Wanted>> {
        let m = self.get_mod(id)?.clone();
        let dir = self.paths().mod_dir(id);
        let mut out: Vec<Wanted> = m.fonts.iter().map(|f| Wanted { file: f.file.clone(), mark: f.crc, size: f.size, mod_id: id.to_string(), lies: Lies::File(dir.join(LOOSE_DIR).join(&f.file)) }).collect();
        if m.enabled_units().any(|(_, u)| u.folders.contains_key("panorama")) {
            let index = self.index(id)?;
            for (i, unit) in m.enabled_units() {
                for entry in index.units.get(i).into_iter().flatten() {
                    let Some(file) = packed(&entry.0).filter(|file| entry.2 <= MOST_BYTES && !out.iter().any(|w| same_name(&w.file, file))) else { continue };
                    let lies = Lies::In { dir: dir.join(&unit.file), chunks: unit.chunks.iter().map(|c| dir.join(c)).collect(), path: entry.0.clone() };
                    // Some tools leave the sum out; then the VPK as a whole says.
                    let mark = match entry.1 {
                        0 => stamp(&dir.join(&unit.file)).map_or(0, |(size, time)| crc32fast::hash(format!("{size} {time}").as_bytes())),
                        sum => sum,
                    };
                    out.push(Wanted { file: file.to_string(), mark, size: entry.2, mod_id: id.to_string(), lies });
                }
            }
        }
        out.truncate(MOST_FONTS);
        Ok(out)
    }

    /// The fonts that belong into the game: of the mods that are on, in load
    /// order, while the game loads mods at all.
    fn wanted_fonts(&mut self, game: &GamePaths) -> Vec<Wanted> {
        if !gameinfo::read_status(game).is_ok_and(|s| s.patched) {
            return Vec::new();
        }
        let ids: Vec<String> = self.profiles().active().entries.iter().filter(|e| e.enabled).map(|e| e.mod_id.clone()).collect();
        let mut out: Vec<Wanted> = Vec::new();
        for id in ids {
            if self.get_mod(&id).is_ok_and(|m| m.fonts_off || self.files_missing(m)) {
                continue;
            }
            match self.fonts_in(&id) {
                Ok(fonts) => {
                    let new: Vec<Wanted> = fonts.into_iter().filter(|f| !out.iter().any(|w| same_name(&w.file, &f.file))).collect();
                    out.extend(new);
                }
                Err(e) => log::warn!("fonts: those of mod {id} could not be looked up: {e}"),
            }
        }
        out
    }

    /// Whether the game has the fonts it should have.
    pub(crate) fn fonts_right(&mut self, game: &GamePaths) -> bool {
        let Some(folder) = Folder::of(game) else { return true };
        let wanted = self.wanted_fonts(game);
        let known: Vec<Wanted> = wanted.into_iter().filter(|w| !self.font_problems.iter().any(|p| p.0 == w.file)).collect();
        folder.is_right(&known)
    }

    /// Puts the fonts of the mods that are on into the game, and takes out
    /// those of others. The mods work without them, so nothing fails here.
    pub(crate) fn sync_fonts(&mut self, game: &GamePaths) {
        let Some(folder) = Folder::of(game) else {
            log::debug!("fonts: {} has no list of fonts", game.citadel().display());
            return;
        };
        let wanted = self.wanted_fonts(game);
        if wanted.is_empty() && !folder.kept.exists() {
            return;
        }
        self.font_problems.clear();
        if folder.is_right(&wanted) {
            return;
        }
        match folder.set(&wanted) {
            Ok(problems) => self.font_problems = problems,
            Err(e) => {
                log::warn!("fonts: they could not be put into the game: {e}");
                self.font_problems = wanted.iter().map(|w| (w.file.clone(), e.to_string())).collect();
            }
        }
    }

    /// The fonts of a mod, for its page.
    pub fn mod_fonts(&mut self, id: &str) -> Result<Vec<ModFont>> {
        let fonts = self.fonts_in(id)?;
        if fonts.is_empty() {
            return Ok(Vec::new());
        }
        let game = self.game().ok();
        let folder = game.as_ref().and_then(Folder::of);
        let record = folder.as_ref().map(Folder::record).unwrap_or_default();
        let used = game.map(|g| self.wanted_fonts(&g)).unwrap_or_default();
        let mut out = Vec::new();
        for font in fonts {
            let bytes = match font.lies.read() {
                Ok(bytes) => bytes,
                Err(e) => {
                    log::warn!("fonts: {} of mod {id}: {e}", font.file);
                    continue;
                }
            };
            let Some(names) = names(&bytes) else { continue };
            let placed = record.fonts.iter().find(|p| same_name(&p.file, &font.file));
            let there = folder.as_ref().map(|f| f.fonts.join(&font.file)).filter(|p| p.is_file());
            let same = placed.map_or_else(|| there.as_ref().and_then(|p| fs::read(p).ok()).is_some_and(|b| b == bytes), |p| p.how == How::Same && p.mark == font.mark);
            let winner = used.iter().find(|w| same_name(&w.file, &font.file)).filter(|w| w.mod_id != id);
            out.push(ModFont {
                size: font.size,
                replaces: !same && placed.map_or(there.is_some(), |p| p.how != How::Added),
                same,
                beaten_by: winner.and_then(|w| self.get_mod(&w.mod_id).ok()).map(|m| m.name.clone()),
                in_game: placed.is_some_and(|p| p.mod_id == id && p.mark == font.mark),
                problem: self.font_problems.iter().find(|p| p.0 == font.file).map(|p| p.1.clone()),
                file: font.file,
                names,
            });
        }
        Ok(out)
    }

    /// One of them, to show what it looks like.
    pub fn mod_font_bytes(&mut self, id: &str, file: &str) -> Result<Vec<u8>> {
        let font = self.fonts_in(id)?.into_iter().find(|f| f.file == file).ok_or_else(|| Error::invalid(format!("the mod has no font {file}")))?;
        font.lies.read()
    }

    /// Whether a mod's fonts go into the game with it.
    pub fn set_mod_fonts(&mut self, id: &str, on: bool) -> Result<()> {
        self.not_while_searching()?;
        let m = self.get_mod_mut(id)?;
        if m.fonts_off == on {
            m.fonts_off = !on;
            log::info!("fonts: those of \"{}\" ({id}) are {} the game", m.name, if on { "put into" } else { "kept out of" });
            self.save_library()?;
        }
        Ok(())
    }
}

#[cfg(test)]
pub mod testing {
    /// A font with nothing but names: `(platform, language, id, text)`.
    pub(crate) fn font_of(names: &[(u16, u16, u16, &str)]) -> Vec<u8> {
        let mut table: Vec<u8> = Vec::new();
        let mut texts: Vec<u8> = Vec::new();
        for n in [0, names.len() as u16, 6 + 12 * names.len() as u16] {
            table.extend(n.to_be_bytes());
        }
        for (platform, language, id, text) in names {
            let bytes: Vec<u8> = if *platform == 1 { text.bytes().collect() } else { text.encode_utf16().flat_map(u16::to_be_bytes).collect() };
            for n in [*platform, 1, *language, *id, bytes.len() as u16, texts.len() as u16] {
                table.extend(n.to_be_bytes());
            }
            texts.extend(bytes);
        }
        table.extend(texts);
        let mut out = vec![0, 1, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0];
        for (tag, at, size) in [(b"glyf", 0u32, 0u32), (b"name", 44, table.len() as u32)] {
            out.extend(tag);
            for n in [0, at, size] {
                out.extend(n.to_be_bytes());
            }
        }
        out.extend(table);
        out
    }

    pub fn font(family: &str, style: &str) -> Vec<u8> {
        font_of(&[(3, 0x409, 1, family), (3, 0x409, 2, style)])
    }
}

#[cfg(test)]
mod tests {
    use super::testing::{font, font_of};
    use super::*;
    use crate::model::{ModMeta, Settings};
    use crate::testutil::{build_vpk, fake_game, write_zip};

    const GAMES: &str = "<?xml version='1.0'?>\r\n<fontconfig>\r\n\t<dir>WINDOWSFONTDIR</dir>\r\n\t<fontpattern>Arial</fontpattern>\r\n\t<fontpattern>RetailDemo-Bold</fontpattern>\r\n\r\n\t<cachedir>TEMP</cachedir>\r\n</fontconfig>\r\n";

    #[test]
    fn a_font_says_what_it_is_called() {
        let both = |family: &str, style: &str| Some(Names { family: family.into(), style: style.into() });
        assert_eq!(names(&font("Gothic", "Bold")), both("Gothic", "Bold"));
        // The designer's names before those for Windows, English before others.
        let long = font_of(&[(1, 0, 1, "Mac"), (3, 0x407, 1, "Deutsch"), (3, 0x409, 1, "Gothic Black"), (3, 0x409, 16, "Gothic"), (3, 0x409, 17, "Black"), (3, 0x409, 2, "Regular"), (3, 0x409, 4, "Gothic Black Regular")]);
        assert_eq!(names(&long), both("Gothic", "Black"));
        assert_eq!(names(&font_of(&[(1, 0, 1, "Old Mac"), (1, 0, 2, "Plain")])), both("Old Mac", "Plain"));
        assert_eq!(names(&font_of(&[])), both("", ""));
        for no in [&b""[..], b"GIF89a", b"ttcf\0\0\0\0", b"wOFF1234"] {
            assert_eq!(names(no), None);
        }
        // A cut one is no reason to fall over.
        let whole = font("Gothic", "Bold");
        for n in 0..whole.len() {
            let _ = names(&whole[..n]);
        }
    }

    #[test]
    fn only_plain_names_of_fonts_become_files() {
        assert_eq!(file_of("Fonts/My Font-Bold (1).TTF"), Some("My Font-Bold (1).TTF"));
        assert_eq!(file_of("a\\b\\Schrift.otf"), Some("Schrift.otf"));
        assert_eq!(packed("panorama/fonts/x.ttf"), Some("x.ttf"));
        for no in ["font.woff", "x.ttf/", ".ttf", "con.ttf", "COM1.otf", "a:b.ttf", "..ttf", "x.ttf.exe", "readme.txt", "a\u{0}.ttf"] {
            assert_eq!(file_of(no), None, "{no}");
        }
        assert_eq!(packed("models/fonts/x.ttf"), None);
        assert_eq!(patterns("gothic-bold.ttf", &Names { family: "Gothic".into(), style: "Bold".into() }), ["gothic-bold", "Gothic"]);
        assert_eq!(patterns("Gothic.otf", &Names { family: "gothic".into(), style: String::new() }), ["Gothic"]);
    }

    #[test]
    fn the_games_list_gets_a_section_and_loses_it_again() {
        let with = listed(GAMES, &["My Font".into(), "retaildemo-bold".into(), "A & B".into(), "my font".into()]).unwrap();
        let section = format!("\t{BEGIN}\r\n\t<fontpattern>My Font</fontpattern>\r\n\t<fontpattern>A &amp; B</fontpattern>\r\n\t{END}\r\n");
        assert!(with.contains(&format!("\t<fontpattern>RetailDemo-Bold</fontpattern>\r\n{section}\r\n\t<cachedir>")), "{with}");
        assert_eq!(listed(&with, &["My Font".into(), "A & B".into()]).unwrap(), with, "nothing changes twice");
        assert_eq!(listed(&with, &["Other".into()]).unwrap().matches(BEGIN).count(), 1);
        assert_eq!(listed(&with, &[]).unwrap(), GAMES, "the game's list is as it was");
        assert_eq!(listed(GAMES, &["Arial".into()]).unwrap(), GAMES, "what is on it already needs nothing");
        // Other forms of the list.
        let bare = "<fontconfig>\n</fontconfig>";
        assert_eq!(listed(bare, &["X".into()]).unwrap(), format!("<fontconfig>\n\t{BEGIN}\n\t<fontpattern>X</fontpattern>\n\t{END}\n</fontconfig>"));
        assert_eq!(listed(&listed(bare, &["X".into()]).unwrap(), &[]).unwrap(), bare);
        assert_eq!(listed("nothing", &["X".into()]), None);
        assert_eq!(listed(&with.replace(END, ""), &["X".into()]), None, "a section without its end is not guessed at");
    }

    struct World {
        dir: tempfile::TempDir,
        fonts: PathBuf,
        manager: Manager,
    }

    impl World {
        fn new() -> World {
            let dir = tempfile::tempdir().unwrap();
            let game = fake_game(dir.path());
            let fonts = game.citadel().join("panorama/fonts");
            fs::create_dir_all(&fonts).unwrap();
            fs::write(fonts.join(LIST), GAMES).unwrap();
            fs::write(fonts.join("retaildemo-bold.otf"), font("RetailDemo", "Bold")).unwrap();
            let mut manager = Manager::open(dir.path().join("data")).unwrap();
            manager.update_settings(Settings { game_path: Some(game.root().display().to_string()), ..Settings::default() }).unwrap();
            manager.enable_mods().unwrap();
            World { dir, fonts, manager }
        }

        fn install(&mut self, name: &str, packed: &[(&str, &[u8])], beside: &[(&str, &[u8])], replace: Option<&str>) -> String {
            let zip = self.dir.path().join(format!("{name}.zip"));
            let vpk = build_vpk(packed);
            write_zip(&zip, &[&[("pak01_dir.vpk", &vpk[..])], beside].concat());
            let id = self.manager.install(&zip, ModMeta { name: name.into(), ..Default::default() }, replace).unwrap().id;
            self.manager.deploy().unwrap();
            assert!(self.manager.deploy_status().unwrap().in_sync, "all is applied");
            id
        }

        fn there(&self) -> Vec<String> {
            let mut names: Vec<String> = fs::read_dir(&self.fonts).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n != LIST).collect();
            names.sort();
            names
        }

        fn family(&self, file: &str) -> String {
            names(&fs::read(self.fonts.join(file)).unwrap()).unwrap().family
        }

        fn list(&self) -> String {
            fs::read_to_string(self.fonts.join(LIST)).unwrap()
        }

        fn switch(&mut self, id: &str, on: bool) {
            self.manager.set_enabled(id, on).unwrap();
            assert!(!self.manager.deploy_status().unwrap().in_sync);
            self.manager.deploy().unwrap();
            assert!(self.manager.deploy_status().unwrap().in_sync);
        }
    }

    #[test]
    fn the_fonts_of_a_mod_come_and_go_with_it() {
        let mut w = World::new();
        let id = w.install("hud", &[("panorama/fonts/gothic.ttf", &font("Gothic", "Bold")), ("panorama/styles/hud.vcss_c", b"x")], &[("Fonts/Loose One.otf", &font("Loose", "Regular")), ("Fonts/readme.txt", b"x"), ("Fonts/broken.ttf", b"x")], None);
        assert_eq!(w.there(), ["Loose One.otf", "gothic.ttf", "retaildemo-bold.otf"]);
        for name in ["gothic", "Loose One", "Loose"] {
            assert!(w.list().contains(&format!("<fontpattern>{name}</fontpattern>")), "{name} is on the list");
        }
        let shown = w.manager.mod_fonts(&id).unwrap();
        assert_eq!(shown.iter().map(|f| (f.file.as_str(), f.names.family.as_str(), f.in_game, f.replaces)).collect::<Vec<_>>(), [("Loose One.otf", "Loose", true, false), ("gothic.ttf", "Gothic", true, false)]);
        assert_eq!(names(&w.manager.mod_font_bytes(&id, "gothic.ttf").unwrap()).unwrap().family, "Gothic");
        assert!(w.manager.mod_font_bytes(&id, "../x.ttf").is_err());

        // Off, and the game is as it was; on again; and without mods.
        w.switch(&id, false);
        assert_eq!((w.there(), w.list()), (vec!["retaildemo-bold.otf".to_string()], GAMES.to_string()));
        assert!(!w.fonts.with_file_name(KEPT_DIR).exists(), "nothing is left behind");
        w.switch(&id, true);
        w.manager.disable_mods().unwrap();
        assert_eq!((w.there().len(), w.list()), (1, GAMES.to_string()));
        assert!(w.manager.deploy_status().unwrap().in_sync, "without mods there is nothing to do");
        w.manager.enable_mods().unwrap();
        assert_eq!(w.there().len(), 3);

        // The user can keep them out.
        w.manager.set_mod_fonts(&id, false).unwrap();
        w.manager.deploy().unwrap();
        assert_eq!(w.there().len(), 1);
        w.manager.set_mod_fonts(&id, true).unwrap();
        assert!(!w.manager.deploy_status().unwrap().in_sync);
        w.manager.deploy().unwrap();

        // An update of the game puts its own list there: it is seen, and mended.
        fs::write(w.fonts.join(LIST), GAMES).unwrap();
        assert!(!w.manager.deploy_status().unwrap().in_sync);
        w.manager.deploy().unwrap();
        assert!(w.list().contains("<fontpattern>gothic</fontpattern>"));

        // A new version brings other fonts.
        w.install("hud", &[("panorama/fonts/gothic.ttf", &font("Gothic Two", "Bold"))], &[], Some(&id));
        assert_eq!((w.there(), w.family("gothic.ttf")), (vec!["gothic.ttf".to_string(), "retaildemo-bold.otf".to_string()], "Gothic Two".to_string()));
        w.manager.remove_mod(&id).unwrap();
        w.manager.deploy().unwrap();
        assert_eq!((w.there().len(), w.list()), (1, GAMES.to_string()));
    }

    #[test]
    fn a_font_of_the_game_makes_way_and_comes_back() {
        let mut w = World::new();
        let (own, ours) = (font("RetailDemo", "Bold"), font("Gothic", "Bold"));
        let id = w.install("timer", &[("panorama/fonts/retaildemo-bold.otf", &ours)], &[], None);
        assert_eq!(w.family("retaildemo-bold.otf"), "Gothic");
        assert!(w.manager.mod_fonts(&id).unwrap()[0].replaces);
        // A second mod with the same: the upper one counts.
        let upper = w.install("upper", &[("panorama/fonts/RetailDemo-Bold.otf", &font("Upper", "Bold"))], &[], None);
        assert_eq!(w.family("retaildemo-bold.otf"), "Upper");
        assert_eq!(w.manager.mod_fonts(&id).unwrap()[0].beaten_by.as_deref(), Some("upper"));
        w.switch(&upper, false);
        assert_eq!(w.family("retaildemo-bold.otf"), "Gothic");
        w.switch(&id, false);
        assert_eq!(fs::read(w.fonts.join("retaildemo-bold.otf")).unwrap(), own, "the game's own is back");
        assert!(!w.fonts.with_file_name(KEPT_DIR).exists());

        // An update of the game while it is replaced: the new one is the game's.
        w.switch(&id, true);
        let newer = font("RetailDemo 2", "Bold");
        fs::write(w.fonts.join("retaildemo-bold.otf"), &newer).unwrap();
        w.manager.deploy().unwrap();
        assert_eq!(w.family("retaildemo-bold.otf"), "Gothic");
        w.switch(&id, false);
        assert_eq!(fs::read(w.fonts.join("retaildemo-bold.otf")).unwrap(), newer);

        // Changed after that, and then switched off: it stays as it is.
        w.switch(&id, true);
        fs::write(w.fonts.join("retaildemo-bold.otf"), &own).unwrap();
        w.manager.set_enabled(&id, false).unwrap();
        w.manager.deploy().unwrap();
        assert_eq!(fs::read(w.fonts.join("retaildemo-bold.otf")).unwrap(), own);

        // The very font of the game in a mod changes nothing.
        let same = w.install("same", &[("panorama/fonts/retaildemo-bold.otf", &own)], &[], None);
        let shown = w.manager.mod_fonts(&same).unwrap();
        assert!(shown[0].same && !shown[0].replaces && shown[0].in_game);
        w.switch(&same, false);
        assert_eq!(fs::read(w.fonts.join("retaildemo-bold.otf")).unwrap(), own);
    }

    #[test]
    fn fonts_in_a_chosen_folder_go_with_the_mod() {
        let mut w = World::new();
        let folder = w.dir.path().join("My HUD");
        fs::create_dir_all(folder.join("for the game/fonts")).unwrap();
        fs::write(folder.join("hud.vpk"), build_vpk(&[("panorama/styles/hud.vcss_c", b"x")])).unwrap();
        fs::write(folder.join("for the game/fonts/gothic.ttf"), font("Gothic", "Bold")).unwrap();
        let preview = w.manager.preview_local(std::slice::from_ref(&folder)).unwrap();
        assert_eq!(preview.fonts.len(), 1);
        let part = |p: &crate::model::LocalPart| crate::model::LocalPartRef { label: p.label.clone(), path: p.path.clone() };
        let request = crate::model::LocalModRequest { name: "HUD".into(), parts: preview.parts.iter().map(part).collect(), fonts: preview.fonts.clone(), ..Default::default() };
        let id = w.manager.add_local(&request, true).unwrap().mods[0].id.clone();
        w.manager.deploy().unwrap();
        assert_eq!(w.family("gothic.ttf"), "Gothic");
        // Other VPKs in place of the mod's: its fonts stay until others come.
        let replace = crate::model::ReplaceRequest { id: id.clone(), parts: request.parts.clone(), ..Default::default() };
        w.manager.replace_local(&replace).unwrap();
        w.manager.deploy().unwrap();
        assert_eq!((w.manager.get_mod(&id).unwrap().fonts.len(), w.family("gothic.ttf")), (1, "Gothic".to_string()));
        // The earlier version of a mod comes back with its fonts.
        let backup = w.manager.list_mod_backups()[0].id.clone();
        w.manager.restore_mod_backup(&backup).unwrap();
        w.manager.deploy().unwrap();
        assert_eq!(w.family("gothic.ttf"), "Gothic");
    }

    #[test]
    fn a_game_without_a_list_of_fonts_is_left_alone() {
        let mut w = World::new();
        fs::remove_file(w.fonts.join(LIST)).unwrap();
        w.install("hud", &[("panorama/fonts/gothic.ttf", &font("Gothic", "Bold"))], &[], None);
        assert_eq!(w.there(), ["retaildemo-bold.otf"]);
    }
}
