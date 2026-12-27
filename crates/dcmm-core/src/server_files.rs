//! Maps and addons that a community server needs its players to have.
//!
//! A server that runs Deadworks says in its rules what it uses and where its
//! host keeps the files; the format is described at
//! <https://docs.deadworks.net/guides/content-discovery/>. All of it is
//! written by whoever runs the server. So a name, which becomes the name of a
//! file, may have nothing but small letters, digits and `_`; a size is a limit
//! and no promise; and a file counts only when its content has the checksum
//! that the server named.
//!
//! The files lie where every launcher for these servers puts them: maps in the
//! game's `maps`, addons in a folder of their own that the game looks into when
//! a server asks for one. Neither has anything to do with the mods.

use crate::error::{Error, IoContext, Result};
use crate::game::GamePaths;
use crate::util;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use url::Url;

/// No file may be larger than this, packed or unpacked.
pub const MOST_BYTES: u64 = 4 << 30;
/// And all that a server needs together.
pub const MOST_TOGETHER: u64 = 16 << 30;
/// How far back a packed file may point; more would need as much memory.
const MOST_WINDOW: u64 = 128 << 20;
const VPK_START: [u8; 4] = [0x34, 0x12, 0xaa, 0x55];
/// Ends of an address, in the order in which they are asked for.
pub const PACKED: [&str; 2] = [".vpk.zst", ".vpk.bz2"];

/// The folders in `gameinfo.gi`, as they stand there.
pub const INTERFACE_FOLDER: &str = "citadel/deadworks_mods";
pub const ADDONS_FOLDER: &str = "citadel/deadworks_addons";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Map,
    Addon,
    /// Deadworks' own additions to the game's interface, the same for all servers.
    Interface,
}

/// One file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Piece {
    pub kind: Kind,
    /// Without its ending.
    pub name: String,
    /// How the SHA-256 of the VPK begins: 16 digits, or all 64.
    pub hash: String,
    /// Of the VPK; a server need not say it.
    pub size: Option<u64>,
}

/// What a server says it needs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Needs {
    /// The map that is played first, then other maps, then the addons.
    pub pieces: Vec<Piece>,
    /// Where the host keeps the files, without a `/` at the end.
    pub from: Option<Url>,
    /// The server uses more than it could name, or something without a checksum.
    pub incomplete: bool,
}

fn is_name(name: &str) -> bool {
    let device = |n: &str| matches!(n, "con" | "prn" | "aux" | "nul") || n.strip_prefix("com").or_else(|| n.strip_prefix("lpt")).is_some_and(|d| d.len() == 1 && d != "0" && d.bytes().all(|b| b.is_ascii_digit()));
    (1..=64).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') && !device(name)
}

fn is_hash(hash: &str, digits: usize) -> bool {
    hash.len() == digits && hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `name:hash:size`; `None` for one that is not as it should be.
fn piece(kind: Kind, entry: &str) -> Option<Piece> {
    let mut parts = entry.trim().split(':');
    let (name, hash) = (parts.next()?, parts.next()?);
    let size = match parts.next() {
        Some(size) => Some(size.parse::<u64>().ok().filter(|n| (1..=MOST_BYTES).contains(n) && size.bytes().all(|b| b.is_ascii_digit()))?),
        None => None,
    };
    (parts.next().is_none() && is_name(name) && is_hash(hash, 16)).then(|| Piece { kind, name: name.into(), hash: hash.into(), size })
}

/// Where the files are, if it is an address that can be asked.
fn host(text: &str) -> Option<Url> {
    let url = Url::parse(text.trim().trim_end_matches('/')).ok()?;
    let plain = matches!(url.scheme(), "http" | "https") && url.host().is_some() && url.username().is_empty() && url.password().is_none() && url.query().is_none() && url.fragment().is_none();
    (plain && text.len() <= 128).then_some(url)
}

/// Reads a server's rules. `None`: it does not say what it needs, because it
/// is of another kind.
pub fn read(rules: &[(String, String)]) -> Option<Needs> {
    let rule = |name: &str| rules.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str());
    if rule("dw_ver") != Some("1") {
        return None;
    }
    let mut needs = Needs { from: rule("dw_fastdl").and_then(host), ..Needs::default() };
    for (kind, list, count) in [(Kind::Map, "dw_maps", "dw_maps_n"), (Kind::Addon, "dw_addons", "dw_addons_n")] {
        let entries: Vec<&str> = rule(list).unwrap_or_default().split(',').filter(|e| !e.trim().is_empty()).collect();
        let said = rule(count).and_then(|n| n.parse::<usize>().ok()).unwrap_or(entries.len());
        let mut known = 0;
        for piece in entries.iter().filter_map(|e| piece(kind, e)) {
            known += 1;
            if !needs.pieces.iter().any(|p| p.kind == kind && p.name == piece.name) {
                needs.pieces.push(piece);
            }
        }
        needs.incomplete |= known < said.max(entries.len());
    }
    Some(needs)
}

impl Piece {
    /// Where the game looks for it.
    pub fn place(&self, game: &GamePaths) -> PathBuf {
        let citadel = game.citadel();
        match self.kind {
            Kind::Map => citadel.join("maps").join(format!("{}.vpk", self.name)),
            Kind::Addon => citadel.join("deadworks_addons").join("vpks").join(format!("{}.vpk", self.name)),
            Kind::Interface => citadel.join("deadworks_mods").join("pak01_dir.vpk"),
        }
    }

    /// Where the host has it, packed in the way that `ending` says.
    pub fn address(&self, from: &Url, ending: &str) -> String {
        let folder = if self.kind == Kind::Map { "maps" } else { "addons" };
        format!("{}/{folder}/{}_{}{ending}", from.as_str().trim_end_matches('/'), self.name, self.hash)
    }

    /// Its line in the record.
    fn key(&self) -> String {
        match self.kind {
            Kind::Map => format!("maps/{}.vpk", self.name),
            Kind::Addon => format!("addons/{}.vpk", self.name),
            Kind::Interface => "interface".into(),
        }
    }
}

/// Deadworks' own files for the game's interface, from its answer about them.
/// The packed file's address comes with it.
pub fn interface(answer: &serde_json::Value) -> Option<(Piece, String)> {
    let hash = answer["sha256"].as_str()?.to_ascii_lowercase();
    let address = answer["download_url"].as_str()?.to_string();
    is_hash(&hash, 64).then(|| (Piece { kind: Kind::Interface, name: "interface".into(), hash, size: None }, address))
}

/// A file DCMM has seen in one of these places.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Known {
    /// SHA-256 of the whole file.
    hash: String,
    size: u64,
    mtime: i64,
    /// DCMM put it there, and from where; `None` for somebody else's.
    from: Option<String>,
}

/// What DCMM knows about the files, kept beside its other documents.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    files: BTreeMap<String, Known>,
}

/// How things stand with one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    /// The very file the server uses.
    Here,
    Missing,
    /// Another version of it.
    Older,
    /// A map of that name that DCMM did not put there. It is left alone.
    Yours,
    /// One of the game's own maps, and not the one the server has: it runs
    /// another version of the game.
    OtherGame,
}

/// Whether this is one of the maps that come with the game.
pub fn is_the_games(piece: &Piece) -> bool {
    piece.kind == Kind::Map && GAMES_OWN.contains(&piece.name.as_str())
}

/// The maps that come with Deadlock. The game's folder can hold others.
const GAMES_OWN: [&str; 5] = ["dl_midtown", "dl_hideout", "hero_testing", "new_player_basics", "start"];

fn sha256_of(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path).ctx("open", path)?;
    let mut hasher = Sha256::new();
    std::io::copy(&mut file, &mut hasher).ctx("read", path)?;
    Ok(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

impl Record {
    pub fn load(path: &Path) -> Record {
        util::read_json(path).unwrap_or_else(|e| {
            log::warn!("the record of files for servers could not be read, so it begins anew: {e}");
            None
        }).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        util::write_json(path, self)
    }

    /// How things stand with a file. A large one is read once, and again only
    /// after it has changed.
    pub fn state(&mut self, game: &GamePaths, piece: &Piece) -> Result<State> {
        let place = piece.place(game);
        let Ok(meta) = fs::metadata(&place) else {
            self.files.remove(&piece.key());
            return Ok(State::Missing);
        };
        let (size, mtime) = (meta.len(), util::mtime_millis(&meta));
        let known = match self.files.get(&piece.key()) {
            Some(k) if (k.size, k.mtime) == (size, mtime) => k.clone(),
            // Changed since, or never seen: it is nobody's work of DCMM any more.
            _ => {
                let fresh = Known { hash: sha256_of(&place)?, size, mtime, from: None };
                self.files.insert(piece.key(), fresh.clone());
                fresh
            }
        };
        Ok(if known.hash.starts_with(&piece.hash) && piece.size.is_none_or(|s| s == size) {
            State::Here
        } else if piece.kind == Kind::Map && known.from.is_none() {
            if is_the_games(piece) { State::OtherGame } else { State::Yours }
        } else {
            State::Older
        })
    }

    /// Notes a file that DCMM just put in its place.
    fn note(&mut self, game: &GamePaths, piece: &Piece, hash: String, from: &str) -> Result<()> {
        let place = piece.place(game);
        let meta = fs::metadata(&place).ctx("inspect", &place)?;
        self.files.insert(piece.key(), Known { hash, size: meta.len(), mtime: util::mtime_millis(&meta), from: Some(from.into()) });
        Ok(())
    }

    /// Files DCMM put there that are still as it left them: how many, and how large.
    pub fn ours(&self, game: &GamePaths) -> (usize, u64) {
        let ours: Vec<u64> = self.places(game).into_iter().map(|(_, k)| k.size).collect();
        (ours.len(), ours.iter().sum())
    }

    fn places<'a>(&'a self, game: &GamePaths) -> Vec<(PathBuf, &'a Known)> {
        let place = |key: &str| {
            let (kind, name) = match key.split_once('/') {
                Some(("maps", name)) => (Kind::Map, name),
                Some((_, name)) => (Kind::Addon, name),
                None => (Kind::Interface, ""),
            };
            Piece { kind, name: name.trim_end_matches(".vpk").into(), hash: String::new(), size: None }.place(game)
        };
        let same = |path: &Path, k: &Known| fs::metadata(path).is_ok_and(|m| (m.len(), util::mtime_millis(&m)) == (k.size, k.mtime));
        self.files.iter().filter(|(_, k)| k.from.is_some()).map(|(key, k)| (place(key), k)).filter(|(path, k)| same(path, k)).collect()
    }

    /// Takes away what DCMM put there, and folders that are empty then.
    pub fn clear(&mut self, game: &GamePaths) -> Result<usize> {
        let places: Vec<PathBuf> = self.places(game).into_iter().map(|(path, _)| path).collect();
        for path in &places {
            util::remove_file_if_exists(path)?;
        }
        self.files.retain(|_, k| k.from.is_none());
        let citadel = game.citadel();
        for folder in ["deadworks_addons/vpks", "deadworks_addons", "deadworks_mods"] {
            util::remove_if_empty(&citadel.join(folder));
        }
        Ok(places.len())
    }
}

/// Whether a file is what it is said to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trust {
    /// Only with the checksum and the size that the server named.
    Checked,
    /// Somebody said that another build will do.
    Whatever,
}

/// Reads all that is packed in a file, whichever way, one part after another.
struct Unpacker {
    file: BufReader<fs::File>,
}

impl Unpacker {
    fn peek(&mut self) -> std::io::Result<Vec<u8>> {
        let at = self.file.stream_position()?;
        let mut start = Vec::new();
        (&mut self.file).take(4).read_to_end(&mut start)?;
        self.file.seek(SeekFrom::Start(at))?;
        Ok(start)
    }

    /// Hands every piece of the unpacked file to `take`.
    fn run(mut self, mut take: impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
        let broken = |e: &dyn std::fmt::Display| Error::invalid(format!("the file could not be unpacked: {e}"));
        let mut buffer = vec![0u8; 256 * 1024];
        let mut drain = |from: &mut dyn Read| -> Result<()> {
            loop {
                let n = from.read(&mut buffer).map_err(|e| broken(&e))?;
                if n == 0 {
                    return Ok(());
                }
                take(&buffer[..n])?;
            }
        };
        let start = self.peek().map_err(|e| broken(&e))?;
        if start.starts_with(b"BZh") {
            return drain(&mut bzip2::read::MultiBzDecoder::new(self.file));
        }
        let mut parts = 0;
        loop {
            let start = self.peek().map_err(|e| broken(&e))?;
            match start[..] {
                [0x28, 0xb5, 0x2f, 0xfd] => {
                    let mut part = ruzstd::decoding::StreamingDecoder::new_with_max_window_size(&mut self.file, MOST_WINDOW).map_err(|e| broken(&e))?;
                    drain(&mut part)?;
                    parts += 1;
                }
                // Something that is no part of the file, with its length before it.
                [0x50..=0x5f, 0x2a, 0x4d, 0x18] => {
                    let mut head = [0u8; 8];
                    self.file.read_exact(&mut head).map_err(|e| broken(&e))?;
                    let length = u32::from_le_bytes([head[4], head[5], head[6], head[7]]);
                    self.file.seek_relative(i64::from(length)).map_err(|e| broken(&e))?;
                }
                [] if parts > 0 => return Ok(()),
                _ => return Err(Error::invalid("the file is packed in a way DCMM does not know")),
            }
        }
    }
}

/// Unpacks a download, looks whether it is the right file, and puts it where
/// the game finds it. An old one of that name is replaced at the end, in one
/// step; until then nothing is changed.
pub fn install(game: &GamePaths, record: &mut Record, piece: &Piece, packed: &Path, from: &str, trust: Trust) -> Result<()> {
    if matches!(record.state(game, piece)?, State::Yours | State::OtherGame) {
        return Err(Error::invalid(format!("the map {} is already there and does not come from DCMM, so it is left alone", piece.name)));
    }
    let place = piece.place(game);
    let folder = place.parent().unwrap_or(Path::new("."));
    fs::create_dir_all(folder).ctx("create folder", folder)?;
    let part = place.with_extension("dcmm-part");
    let result = unpack(packed, &part, piece, trust).and_then(|hash| {
        util::patiently(|| fs::rename(&part, &place)).ctx("replace", &place)?;
        Ok(hash)
    });
    let hash = result.inspect_err(|_| util::discard_file(&part))?;
    record.note(game, piece, hash, from)?;
    log::info!("server file {} is in place ({}, from {from})", place.display(), if trust == Trust::Checked { "checked" } else { "another build than the server's" });
    Ok(())
}

/// Returns the SHA-256 of what came out.
fn unpack(packed: &Path, part: &Path, piece: &Piece, trust: Trust) -> Result<String> {
    let file = fs::File::open(packed).ctx("open", packed)?;
    let mut out = std::io::BufWriter::new(fs::File::create(part).ctx("create", part)?);
    let (mut hasher, mut size, mut start) = (Sha256::new(), 0u64, Vec::new());
    let most = piece.size.filter(|_| trust == Trust::Checked).unwrap_or(MOST_BYTES).min(MOST_BYTES);
    let mismatch = || Error::Mismatch(piece.name.clone());
    Unpacker { file: BufReader::new(file) }.run(|bytes| {
        size += bytes.len() as u64;
        if size > most {
            return Err(if trust == Trust::Checked && piece.size.is_some() { mismatch() } else { Error::invalid("the file is larger than 4 GB") });
        }
        if start.len() < 4 {
            start.extend_from_slice(&bytes[..bytes.len().min(4 - start.len())]);
            if start.len() == 4 && start != VPK_START {
                return Err(Error::invalid("the file is no VPK"));
            }
        }
        hasher.update(bytes);
        out.write_all(bytes).ctx("write", part)
    })?;
    if start != VPK_START {
        return Err(Error::invalid("the file is no VPK"));
    }
    out.into_inner().map_err(|e| e.into_error()).and_then(|f| f.sync_all()).ctx("write", part)?;
    let hash = hex(&hasher.finalize());
    if trust == Trust::Checked && !(hash.starts_with(&piece.hash) && piece.size.is_none_or(|s| s == size)) {
        return Err(mismatch());
    }
    Ok(hash)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{build_vpk, fake_game};
    use serde_json::json;

    fn rules(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect()
    }

    const HASH: &str = "0123456789abcdef";

    #[test]
    fn a_servers_words_are_checked() {
        assert_eq!(read(&rules(&[("dw_maps", "a:0123456789abcdef")])), None, "a server of another kind");
        assert_eq!(read(&rules(&[("dw_ver", "2"), ("dw_maps", "a:0123456789abcdef")])), None, "a format of later days");
        let needs = read(&rules(&[
            ("dw_ver", "1"),
            ("dw_maps", &format!("climb_a:{HASH}:1200,climb_a:{HASH}:1200,dl_midtown:{HASH}")),
            ("dw_maps_n", "3"),
            ("dw_addons", &format!("hats:{HASH}:5")),
            ("dw_addons_n", "1"),
            ("dw_fastdl", " https://dl.example.com/deadworks/ "),
        ]))
        .unwrap();
        assert_eq!(needs.pieces.iter().map(|p| (p.kind, p.name.as_str(), p.size)).collect::<Vec<_>>(), [(Kind::Map, "climb_a", Some(1200)), (Kind::Map, "dl_midtown", None), (Kind::Addon, "hats", Some(5))]);
        assert!(!needs.incomplete);
        let from = needs.from.unwrap();
        assert_eq!(needs.pieces[0].address(&from, PACKED[0]), format!("https://dl.example.com/deadworks/maps/climb_a_{HASH}.vpk.zst"));
        assert_eq!(needs.pieces[2].address(&from, PACKED[1]), format!("https://dl.example.com/deadworks/addons/hats_{HASH}.vpk.bz2"));

        for bad in ["../evil", "Upper", "con", "com1", "lpt9", "", "a b", "a.vpk", &"x".repeat(65)] {
            let needs = read(&rules(&[("dw_ver", "1"), ("dw_addons", &format!("{bad}:{HASH}:5,good:{HASH}:5"))])).unwrap();
            assert_eq!((needs.pieces.len(), needs.incomplete), (1, true), "{bad:?}");
        }
        for bad in ["good", "good:", "good:0123456789ABCDEF", "good:0123", &format!("good:{HASH}:0"), &format!("good:{HASH}:+5"), &format!("good:{HASH}:5000000000"), &format!("good:{HASH}:5:6")] {
            let needs = read(&rules(&[("dw_ver", "1"), ("dw_maps", bad)])).unwrap();
            assert_eq!((needs.pieces.len(), needs.incomplete), (0, true), "{bad:?}");
        }
        assert!(read(&rules(&[("dw_ver", "1"), ("dw_addons", &format!("a:{HASH}")), ("dw_addons_n", "4")])).unwrap().incomplete, "more than it could name");
        for bad in ["ftp://x.example/", "https://user@x.example/a", "https://x.example/a?b=c", "https://x.example/#a", "nonsense", &format!("https://x.example/{}", "a".repeat(120))] {
            assert_eq!(read(&rules(&[("dw_ver", "1"), ("dw_fastdl", bad)])).unwrap().from, None, "{bad:?}");
        }
        assert!(is_name("com0") && is_name("console") && is_name("lpt10"));
    }

    /// The parts of a file, packed one by one as programs with several threads do.
    fn zst(parts: &[&[u8]]) -> Vec<u8> {
        let mut out = vec![0x5a, 0x2a, 0x4d, 0x18, 3, 0, 0, 0, 1, 2, 3];
        for part in parts {
            out.extend(ruzstd::encoding::compress_to_vec(*part, ruzstd::encoding::CompressionLevel::Fastest));
        }
        out
    }

    fn bz2(parts: &[&[u8]]) -> Vec<u8> {
        let mut out = Vec::new();
        for part in parts {
            let mut packer = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast());
            packer.write_all(part).unwrap();
            out.extend(packer.finish().unwrap());
        }
        out
    }

    fn sum(bytes: &[u8]) -> String {
        hex(&Sha256::digest(bytes))
    }

    fn piece_of(kind: Kind, name: &str, vpk: &[u8]) -> Piece {
        Piece { kind, name: name.into(), hash: sum(vpk)[..16].into(), size: Some(vpk.len() as u64) }
    }

    #[test]
    fn files_are_unpacked_checked_put_in_place_and_taken_away() {
        let dir = tempfile::tempdir().unwrap();
        let game = fake_game(dir.path());
        let kept = dir.path().join("server-files.json");
        let packed = dir.path().join("packed");
        let mut record = Record::load(&kept);
        let first = build_vpk(&[("maps/climb_a.vmap_c", &[7; 90_000])]);
        let second = build_vpk(&[("models/hat.vmdl_c", b"hat")]);
        let (map, hats) = (piece_of(Kind::Map, "climb_a", &first), piece_of(Kind::Addon, "hats", &second));
        assert_eq!((record.state(&game, &map).unwrap(), record.state(&game, &hats).unwrap()), (State::Missing, State::Missing));

        fs::write(&packed, zst(&[&first[..1000], &first[1000..]])).unwrap();
        install(&game, &mut record, &map, &packed, "dl.example.com", Trust::Checked).unwrap();
        fs::write(&packed, bz2(&[&second[..3], &second[3..]])).unwrap();
        install(&game, &mut record, &hats, &packed, "dl.example.com", Trust::Checked).unwrap();
        assert_eq!(fs::read(map.place(&game)).unwrap(), first);
        assert_eq!(fs::read(game.citadel().join("deadworks_addons/vpks/hats.vpk")).unwrap(), second);
        record.save(&kept).unwrap();
        let mut record = Record::load(&kept);
        assert_eq!((record.state(&game, &map).unwrap(), record.state(&game, &hats).unwrap()), (State::Here, State::Here));
        assert_eq!(record.ours(&game), (2, (first.len() + second.len()) as u64));

        // The server has a new version of the map; what its host has is another file.
        let newer = build_vpk(&[("maps/climb_a.vmap_c", b"newer")]);
        let wanted = piece_of(Kind::Map, "climb_a", &newer);
        assert_eq!(record.state(&game, &wanted).unwrap(), State::Older);
        for other in [&second, &first] {
            fs::write(&packed, zst(&[other])).unwrap();
            assert!(matches!(install(&game, &mut record, &wanted, &packed, "x", Trust::Checked), Err(Error::Mismatch(name)) if name == "climb_a"));
        }
        assert_eq!(fs::read(map.place(&game)).unwrap(), first, "nothing was changed by it");
        // Somebody wants it all the same: it is there, and still not the server's.
        fs::write(&packed, zst(&[&second])).unwrap();
        install(&game, &mut record, &wanted, &packed, "x", Trust::Whatever).unwrap();
        assert_eq!(record.state(&game, &wanted).unwrap(), State::Older);

        // What is no VPK, or no packed file, gets nowhere.
        for bad in [zst(&[b"MZ this is a program"]), bz2(&[b"abc"]), b"PK\x03\x04 a zip".to_vec(), Vec::new(), zst(&[]), zst(&[&newer])[..30].to_vec()] {
            fs::write(&packed, bad).unwrap();
            assert!(install(&game, &mut record, &wanted, &packed, "x", Trust::Whatever).is_err());
        }
        assert_eq!(fs::read_dir(game.citadel().join("maps")).unwrap().count(), 1, "no leftovers");

        // A map somebody put there by hand is left alone, and so is one of DCMM's that was changed since.
        let by_hand = piece_of(Kind::Map, "climb_b", &newer);
        fs::write(by_hand.place(&game), b"a player's own").unwrap();
        assert_eq!(record.state(&game, &by_hand).unwrap(), State::Yours);
        fs::write(&packed, zst(&[&newer])).unwrap();
        assert!(install(&game, &mut record, &by_hand, &packed, "x", Trust::Checked).is_err());
        // The game's own map in another version says that the server runs another game.
        let midtown = piece_of(Kind::Map, "dl_midtown", &newer);
        fs::write(midtown.place(&game), b"the game's own").unwrap();
        assert_eq!(record.state(&game, &midtown).unwrap(), State::OtherGame);
        assert!(install(&game, &mut record, &midtown, &packed, "x", Trust::Whatever).is_err());
        fs::write(midtown.place(&game), &newer).unwrap();
        assert_eq!(record.state(&game, &midtown).unwrap(), State::Here);
        fs::remove_file(midtown.place(&game)).unwrap();
        assert_eq!(record.clear(&game).unwrap(), 2);
        assert_eq!(fs::read(by_hand.place(&game)).unwrap(), b"a player's own");
        assert!(!map.place(&game).exists() && !game.citadel().join("deadworks_addons").exists());
        assert_eq!((record.ours(&game), record.state(&game, &hats).unwrap()), ((0, 0), State::Missing));
    }

    #[test]
    fn deadworks_names_its_own_file() {
        let full = sum(b"x");
        let answer = json!({ "version": 9, "compressed_size": 299797, "sha256": full.to_uppercase(), "download_url": "https://api.deadworks.net/api/bootstrap/v/9.vpk.bz2", "min_version": 0 });
        let (piece, address) = interface(&answer).unwrap();
        assert_eq!((piece.kind, piece.hash, address.as_str()), (Kind::Interface, full, "https://api.deadworks.net/api/bootstrap/v/9.vpk.bz2"));
        assert_eq!(interface(&json!({ "sha256": "short", "download_url": "https://x" })), None);
        assert_eq!(interface(&json!([])), None);
    }
}
