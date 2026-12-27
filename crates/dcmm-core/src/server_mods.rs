//! Small mods that the card of a server brings along for its players
//! ([`crate::server_card`]).
//!
//! Somebody says yes to each before it is used, and is asked again when it is
//! another one. The game has them only at the server they came from: DCMM puts
//! them into the folder with Deadworks' own additions right before it starts
//! the game for that server, and takes them out when the game was closed.
//! What else lies in that folder is not touched.

use crate::error::{IoContext, Result};
use crate::game::GamePaths;
use crate::server_card::CardFile;
use crate::server_files::State;
use crate::util;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// The first and the last name for them. `pak01` is the one of Deadworks' own
/// additions.
const NAMES: std::ops::RangeInclusive<u8> = 2..=99;

/// A file in the game's folder, as DCMM left it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Placed {
    hash: String,
    size: u64,
    mtime: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ServerMods {
    /// What somebody said yes to: the checksum by the file's name, for each server.
    agreed: BTreeMap<String, BTreeMap<String, String>>,
    /// What lies in the game's folder now, by the number in its name.
    placed: BTreeMap<u8, Placed>,
}

/// What a server is called in the record. The address of its card can be a
/// secret, so it is not written there.
fn key(card: &str) -> String {
    util::hex(&Sha256::digest(card.as_bytes()))[..16].to_string()
}

fn folder(game: &GamePaths) -> PathBuf {
    game.citadel().join("deadworks_mods")
}

fn place(game: &GamePaths, number: u8) -> PathBuf {
    folder(game).join(format!("pak{number:02}_dir.vpk"))
}

impl Placed {
    fn of(path: &Path, hash: &str) -> Result<Placed> {
        let meta = fs::metadata(path).ctx("inspect", path)?;
        Ok(Placed { hash: hash.into(), size: meta.len(), mtime: util::mtime_millis(&meta) })
    }

    /// Whether the file is still as DCMM left it.
    fn is_at(&self, path: &Path) -> bool {
        // quiet: one that is gone is not there.
        Placed::of(path, &self.hash).is_ok_and(|now| now == *self)
    }
}

impl ServerMods {
    pub fn load(path: &Path) -> ServerMods {
        util::read_json(path)
            .unwrap_or_else(|e| {
                log::warn!("the record of small mods from servers could not be read, so it begins anew: {e}");
                None
            })
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        util::write_json(path, self)
    }

    /// Whether somebody said yes to this very file from this server.
    pub fn state(&self, card: &str, file: &CardFile) -> State {
        match self.agreed.get(&key(card)).and_then(|files| files.get(&file.name)) {
            Some(hash) if *hash == file.hash => State::Here,
            Some(_) => State::Older,
            None => State::Missing,
        }
    }

    /// Somebody said yes to these. What the card had before is of no use any more.
    pub fn agree(&mut self, card: &str, files: &[CardFile]) {
        self.agreed.insert(key(card), files.iter().map(|f| (f.name.clone(), f.hash.clone())).collect());
    }

    /// The server left the list.
    pub fn forget(&mut self, card: &str) -> bool {
        self.agreed.remove(&key(card)).is_some()
    }

    pub fn forget_all(&mut self) -> usize {
        std::mem::take(&mut self.agreed).values().map(BTreeMap::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.placed.is_empty()
    }

    /// Whether the game's folder holds all of these files that somebody said yes to.
    pub fn are_placed(&self, game: &GamePaths, card: &str, files: &[CardFile]) -> bool {
        files.iter().filter(|f| self.state(card, f) == State::Here).all(|f| self.placed.iter().any(|(n, p)| p.hash == f.hash && p.is_at(&place(game, *n))))
    }

    /// Before the game is started for a server: what somebody said yes to of
    /// its card's files is there then, and nothing of another server.
    pub fn lay_out(&mut self, game: &GamePaths, card: &str, files: &[CardFile]) -> Result<usize> {
        let wanted: Vec<&CardFile> = files.iter().filter(|f| self.state(card, f) == State::Here).collect();
        self.take_out(game, |hash| wanted.iter().any(|f| f.hash == hash))?;
        for file in &wanted {
            if self.placed.values().any(|p| p.hash == file.hash) {
                continue;
            }
            let folder = folder(game);
            fs::create_dir_all(&folder).ctx("create folder", &folder)?;
            let Some(number) = free(&folder)? else {
                log::warn!("{}: there is no name left for {}", folder.display(), file.name);
                continue;
            };
            let path = place(game, number);
            util::atomic_write(&path, &file.bytes)?;
            self.placed.insert(number, Placed::of(&path, &file.hash)?);
            log::info!("{} from the server's card is in place as {}", file.name, path.display());
        }
        Ok(wanted.len())
    }

    /// After the game was closed.
    pub fn put_away(&mut self, game: &GamePaths) -> Result<usize> {
        self.take_out(game, |_| false)
    }

    fn take_out(&mut self, game: &GamePaths, stays: impl Fn(&str) -> bool) -> Result<usize> {
        let mut gone = 0;
        for (number, placed) in self.placed.clone() {
            let path = place(game, number);
            let is_ours = placed.is_at(&path);
            if is_ours && stays(&placed.hash) {
                continue;
            }
            if is_ours {
                util::remove_file_if_exists(&path)?;
                gone += 1;
                log::info!("{} from a server's card was taken away again", path.display());
            } else if path.exists() {
                log::info!("{} is not what DCMM put there any more, so it stays", path.display());
            }
            self.placed.remove(&number);
        }
        util::remove_if_empty(&folder(game));
        Ok(gone)
    }
}

/// The first number of which no file is there, not even a part.
fn free(folder: &Path) -> Result<Option<u8>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(folder).ctx("read", folder)? {
        names.push(entry.ctx("read", folder)?.file_name().to_string_lossy().to_ascii_lowercase());
    }
    Ok(NAMES.into_iter().find(|n| !names.iter().any(|name| name.starts_with(&format!("pak{n:02}_")))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{build_vpk, fake_game};

    fn file(name: &str, content: &[u8]) -> CardFile {
        let bytes = build_vpk(&[("panorama/x.vxml_c", content)]);
        CardFile { name: name.into(), hash: util::hex(&Sha256::digest(&bytes)), bytes }
    }

    const CARD: &str = "https://gist.github.com/some-one/0123456789abcdef0123456789abcdef";

    #[test]
    fn the_game_has_them_only_at_their_server() {
        let dir = tempfile::tempdir().unwrap();
        let game = fake_game(dir.path());
        let kept = dir.path().join("server-mods.json");
        let folder = folder(&game);
        let there = || {
            let mut names: Vec<String> = fs::read_dir(&folder).map(|d| d.map(|e| e.unwrap().file_name().into_string().unwrap()).collect()).unwrap_or_default();
            names.sort();
            names
        };
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("pak01_dir.vpk"), b"Deadworks' own").unwrap();
        fs::write(folder.join("PAK03_dir.vpk"), b"somebody's").unwrap();
        let (targets, sounds) = (file("mvm_targets.vpk", b"1"), file("sounds.vpk", b"2"));
        let both = [targets.clone(), sounds.clone()];

        // Nothing is there without a yes.
        let mut mods = ServerMods::load(&kept);
        assert_eq!(mods.state(CARD, &targets), State::Missing);
        assert_eq!(mods.lay_out(&game, CARD, &both).unwrap(), 0);
        assert_eq!(there(), ["PAK03_dir.vpk", "pak01_dir.vpk"]);
        mods.agree(CARD, &both);
        assert!(!mods.are_placed(&game, CARD, &both));
        assert_eq!(mods.lay_out(&game, CARD, &both).unwrap(), 2);
        assert_eq!(there(), ["PAK03_dir.vpk", "pak01_dir.vpk", "pak02_dir.vpk", "pak04_dir.vpk"]);
        assert_eq!(fs::read(folder.join("pak02_dir.vpk")).unwrap(), targets.bytes);
        mods.save(&kept).unwrap();
        assert!(!fs::read_to_string(&kept).unwrap().contains("gist"), "the address is a secret");

        // The host has a new one: somebody is asked again, and it takes the place of the old one.
        let mut mods = ServerMods::load(&kept);
        assert!(mods.are_placed(&game, CARD, &both));
        let newer = [file("mvm_targets.vpk", b"3"), sounds.clone()];
        assert_eq!((mods.state(CARD, &newer[0]), mods.state(CARD, &sounds)), (State::Older, State::Here));
        assert_eq!(mods.lay_out(&game, CARD, &newer).unwrap(), 1, "until then without it");
        assert_eq!(there(), ["PAK03_dir.vpk", "pak01_dir.vpk", "pak04_dir.vpk"]);
        mods.agree(CARD, &newer);
        mods.lay_out(&game, CARD, &newer).unwrap();
        assert_eq!(fs::read(folder.join("pak02_dir.vpk")).unwrap(), newer[0].bytes);

        // Another server's players do not get them, and nobody does after the game was closed.
        let other = [file("hats.vpk", b"4")];
        mods.agree("https://cards.example.com/other.json", &other);
        mods.lay_out(&game, "https://cards.example.com/other.json", &other).unwrap();
        assert_eq!(there(), ["PAK03_dir.vpk", "pak01_dir.vpk", "pak02_dir.vpk"]);
        assert_eq!(fs::read(folder.join("pak02_dir.vpk")).unwrap(), other[0].bytes);
        assert_eq!(mods.put_away(&game).unwrap(), 1);
        assert_eq!(there(), ["PAK03_dir.vpk", "pak01_dir.vpk"]);
        // The yes still counts, until the server leaves the list.
        assert_eq!(mods.state(CARD, &newer[0]), State::Here);
        assert!(mods.forget(CARD) && !mods.forget(CARD));
        assert_eq!((mods.state(CARD, &newer[0]), mods.forget_all()), (State::Missing, 1));
        assert_eq!(fs::read(folder.join("pak01_dir.vpk")).unwrap(), b"Deadworks' own");
    }

    #[test]
    fn a_file_somebody_changed_since_stays() {
        let dir = tempfile::tempdir().unwrap();
        let game = fake_game(dir.path());
        let mut mods = ServerMods::default();
        let targets = [file("mvm_targets.vpk", b"1")];
        mods.agree(CARD, &targets);
        mods.lay_out(&game, CARD, &targets).unwrap();
        let path = place(&game, 2);
        fs::write(&path, b"a player's own, of another size").unwrap();
        assert!(!mods.are_placed(&game, CARD, &targets));
        assert_eq!(mods.put_away(&game).unwrap(), 0);
        assert!(path.exists() && mods.is_empty());
        // DCMM's own folder goes when nothing is left in it.
        fs::remove_file(&path).unwrap();
        mods.lay_out(&game, CARD, &targets).unwrap();
        assert_eq!(mods.put_away(&game).unwrap(), 1);
        assert!(!folder(&game).exists());
    }
}
