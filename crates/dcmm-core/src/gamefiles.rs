//! The game's own files by their names, for plugins: what the game's archives
//! hold, never anything of a mod, of the player, or of this PC.

use crate::error::{Error, Result};
use crate::game::GamePaths;
use crate::vpk;
use serde::Serialize;
use std::path::PathBuf;

/// The largest file that is handed over, and the most names at once.
pub const MOST_BYTES: u64 = 64 * 1024 * 1024;
const MOST_NAMES: usize = 50_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GameFile {
    pub path: String,
    pub size: u64,
}

/// Deadlock's archive, and the engine's own, which is asked second.
fn archives(game: &GamePaths) -> Vec<PathBuf> {
    let base = game.root().join("game");
    [base.join("citadel/pak01_dir.vpk"), base.join("core/pak01_dir.vpk")].into_iter().filter(|p| p.is_file()).collect()
}

fn found(game: &GamePaths) -> Result<Vec<PathBuf>> {
    let archives = archives(game);
    if archives.is_empty() { Err(Error::invalid("Deadlock's own files were not found.")) } else { Ok(archives) }
}

/// The files of a kind (`vdata_c`) in a folder and those below it; every one
/// of the kind for an empty folder. In the order of their names.
pub fn names(game: &GamePaths, kind: &str, folder: &str) -> Result<Vec<GameFile>> {
    let folder = folder.trim_matches('/').to_ascii_lowercase();
    let below = |dir: &str| folder.is_empty() || dir.strip_prefix(folder.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    let mut files: Vec<GameFile> = Vec::new();
    for archive in found(game)? {
        for entry in vpk::list_in(&archive, |dir, ending| ending == kind && below(dir))? {
            files.push(GameFile { size: entry.size, path: entry.path });
        }
        if files.len() > MOST_NAMES {
            return Err(Error::invalid("There are more than 50,000 files of this kind. Name a folder."));
        }
    }
    // Deadlock's own come first, and the engine's of the same name go.
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files.dedup_by(|later, first| later.path == first.path);
    Ok(files)
}

/// The bytes of one file, or `None` if the game has none of this name.
pub fn read(game: &GamePaths, path: &str) -> Result<Option<Vec<u8>>> {
    let name = [path.trim_start_matches('/').to_ascii_lowercase()];
    for archive in found(game)? {
        let mut read = vpk::read_named(&archive, |index| vpk::chunk_beside(&archive, index), &name, MOST_BYTES)?;
        if let Some((_, bytes)) = read.pop() {
            return Ok(Some(bytes));
        }
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{build_vpk, fake_game};

    #[test]
    fn the_games_files_are_listed_by_kind_and_folder() {
        let dir = tempfile::tempdir().unwrap();
        let game = fake_game(dir.path());
        assert!(names(&game, "vdata_c", "").unwrap_err().to_string().contains("not found"));
        let base = game.root().join("game");
        std::fs::create_dir_all(base.join("core")).unwrap();
        std::fs::write(base.join("citadel/pak01_dir.vpk"), build_vpk(&[("scripts/heroes.vdata_c", b"heroes"), ("scripts/more/items.vdata_c", b"items!"), ("scripts/heroes.txt", b"x"), ("scriptsold/a.vdata_c", b"a")])).unwrap();
        std::fs::write(base.join("core/pak01_dir.vpk"), build_vpk(&[("scripts/heroes.vdata_c", b"the engine's"), ("scripts/core.vdata_c", b"c")])).unwrap();
        let list = |kind: &str, folder: &str| names(&game, kind, folder).unwrap().into_iter().map(|f| format!("{} {}", f.path, f.size)).collect::<Vec<_>>();
        assert_eq!(list("vdata_c", "/Scripts/"), ["scripts/core.vdata_c 1", "scripts/heroes.vdata_c 6", "scripts/more/items.vdata_c 6"]);
        assert_eq!(list("vdata_c", "").len(), 4);
        assert!(list("vsnd_c", "").is_empty() && list("vdata_c", "script").is_empty());
        assert_eq!(read(&game, "Scripts/heroes.vdata_c").unwrap().as_deref(), Some(&b"heroes"[..]), "Deadlock's before the engine's");
        assert_eq!(read(&game, "scripts/core.vdata_c").unwrap().as_deref(), Some(&b"c"[..]));
        assert_eq!(read(&game, "../../secret.txt").unwrap(), None, "only what is in the archives");
    }
}
