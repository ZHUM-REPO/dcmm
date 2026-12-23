//! Editing `game/citadel/cfg/autoexec.cfg`.
//!
//! Deadlock runs this file on every launch. DCMM keeps its own commands
//! (currently the crosshair) in clearly marked blocks at the end of the file
//! and never changes anything outside them, so the user's own binds and
//! settings are safe:
//!
//! ```text
//! // >>> DCMM:crosshair (managed by Deadlock Custom Mod Manager; edits here are overwritten)
//! citadel_crosshair_pip_gap 2
//! // <<< DCMM:crosshair
//! ```

use crate::error::{Error, IoContext, Result};
use crate::game::GamePaths;
use crate::util;
use serde::Serialize;
use std::fs;
use std::path::Path;

const BEGIN: &str = "// >>> DCMM:";
const END: &str = "// <<< DCMM:";
const BEGIN_NOTE: &str = " (managed by Deadlock Custom Mod Manager; edits here are overwritten)";
const MAX_BACKUPS: usize = 10;
/// Refuse to load absurdly large files into the editor.
const MAX_SIZE: u64 = 2 * 1024 * 1024;

/// A managed block: its id and the command lines inside it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    pub id: String,
    pub lines: Vec<String>,
}

/// `autoexec.cfg` split into the user's part and DCMM's blocks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Autoexec {
    pub path: String,
    pub exists: bool,
    /// Everything outside managed blocks, exactly as written by the user.
    pub user_content: String,
    pub blocks: Vec<Block>,
}

fn block_id(id: &str) -> Result<&str> {
    let ok = !id.is_empty()
        && id.len() <= 32
        && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok {
        Ok(id)
    } else {
        Err(Error::invalid(format!("invalid autoexec block id: {id}")))
    }
}

/// Splits file text into user content and managed blocks.
pub fn split(text: &str) -> (String, Vec<Block>) {
    let mut user = String::new();
    let mut blocks: Vec<Block> = Vec::new();
    let mut open: Option<Block> = None;

    for line in text.split_inclusive('\n') {
        let trimmed = line.trim();
        match &mut open {
            None => {
                if let Some(rest) = trimmed.strip_prefix(BEGIN) {
                    let id = rest
                        .split(|c: char| c.is_whitespace() || c == '(')
                        .next()
                        .unwrap_or("");
                    if block_id(id).is_ok() {
                        open = Some(Block {
                            id: id.to_string(),
                            lines: Vec::new(),
                        });
                        continue;
                    }
                }
                if trimmed.starts_with(END) {
                    continue; // stray end marker
                }
                user.push_str(line);
            }
            Some(block) => {
                if trimmed.starts_with(END) {
                    let done = open.take().unwrap();
                    // A later block with the same id replaces an earlier one.
                    blocks.retain(|b| b.id != done.id);
                    blocks.push(done);
                } else if !trimmed.is_empty() {
                    block.lines.push(trimmed.to_string());
                }
            }
        }
    }
    // An unterminated block is still ours: keep it as a block.
    if let Some(block) = open {
        blocks.retain(|b| b.id != block.id);
        blocks.push(block);
    }
    // Drop the blank lines we add in front of our blocks.
    let user = user.trim_end_matches(['\n', '\r', ' ', '\t']).to_string();
    (user, blocks)
}

/// Builds the file text from user content and managed blocks.
pub fn join(user_content: &str, blocks: &[Block]) -> String {
    let eol = if user_content.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out = user_content
        .trim_end_matches(['\n', '\r', ' ', '\t'])
        .to_string();
    if !out.is_empty() {
        out.push_str(eol);
    }
    for block in blocks.iter().filter(|b| !b.lines.is_empty()) {
        if !out.is_empty() {
            out.push_str(eol);
        }
        out.push_str(&format!("{BEGIN}{}{BEGIN_NOTE}{eol}", block.id));
        for line in &block.lines {
            out.push_str(line);
            out.push_str(eol);
        }
        out.push_str(&format!("{END}{}{eol}", block.id));
    }
    out
}

/// A line of a config file taken apart: its commands (split at `;`, except
/// inside quotes) and the comment that follows them.
fn parts(line: &str) -> (Vec<&str>, &str) {
    let mut commands = Vec::new();
    let (mut quoted, mut from) = (false, 0);
    let bytes = line.as_bytes();
    for i in 0..bytes.len() {
        match bytes[i] {
            b'"' => quoted = !quoted,
            b';' if !quoted => {
                commands.push(&line[from..i]);
                from = i + 1;
            }
            b'/' if !quoted && bytes.get(i + 1) == Some(&b'/') => {
                commands.push(&line[from..i]);
                return (commands, &line[i..]);
            }
            _ => {}
        }
    }
    commands.push(&line[from..]);
    (commands, "")
}

/// The map a single command loads: `map dl_midtown` or `changelevel …`.
fn loads_map(command: &str) -> Option<&str> {
    let mut words = command.split_whitespace();
    let first = words.next()?.trim_matches('"');
    if !first.eq_ignore_ascii_case("map") && !first.eq_ignore_ascii_case("changelevel") {
        return None;
    }
    words.next().map(|w| w.trim_matches('"')).filter(|w| !w.is_empty())
}

/// The maps the user's part of autoexec.cfg loads. With one of these in the
/// file Deadlock opens that map at every start instead of its menu. A key
/// bound to such a command is not one: it does nothing by itself.
pub fn maps(user_content: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for line in user_content.lines() {
        for map in parts(line).0.into_iter().filter_map(loads_map) {
            if !found.iter().any(|f| f == map) {
                found.push(map.to_string());
            }
        }
    }
    found
}

/// The same text with the commands of [`maps`] turned into comments.
/// Everything else, other commands on the same line included, stays.
pub fn without_maps(user_content: &str) -> String {
    let mut out = String::with_capacity(user_content.len() + 40);
    for whole in user_content.split_inclusive('\n') {
        let line = whole.trim_end_matches(['\n', '\r']);
        let (commands, comment) = parts(line);
        let (off, kept): (Vec<&str>, Vec<&str>) = commands.into_iter().partition(|c| loads_map(c).is_some());
        if off.is_empty() {
            out.push_str(whole);
            continue;
        }
        let kept = kept.join(";");
        if !kept.trim().is_empty() {
            out.push_str(kept.trim_end());
            out.push(' ');
        }
        let off: Vec<&str> = off.into_iter().map(str::trim).collect();
        out.push_str(&format!("// {} (switched off by DCMM)", off.join("; ")));
        if !comment.is_empty() {
            out.push(' ');
            out.push_str(comment);
        }
        out.push_str(&whole[line.len()..]);
    }
    out
}

/// Commands must be single lines and may not close the block themselves.
fn clean_lines(lines: &[String]) -> Vec<String> {
    lines
        .iter()
        .flat_map(|l| l.lines())
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with(BEGIN) && !l.starts_with(END))
        .map(str::to_string)
        .collect()
}

fn read_text(path: &Path) -> Result<Option<String>> {
    match fs::metadata(path) {
        Ok(meta) if meta.len() > MAX_SIZE => {
            return Err(Error::invalid(format!(
                "{} is unexpectedly large ({} bytes)",
                path.display(),
                meta.len()
            )))
        }
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::io("inspect", path, e)),
    }
    let bytes = fs::read(path).ctx("read", path)?;
    Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
}

/// Reads the game's autoexec.cfg (a missing file is not an error).
pub fn read(game: &GamePaths) -> Result<Autoexec> {
    let path = game.autoexec();
    let text = read_text(&path)?;
    let (user_content, blocks) = split(text.as_deref().unwrap_or(""));
    Ok(Autoexec {
        path: path.display().to_string(),
        exists: text.is_some(),
        user_content,
        blocks,
    })
}

fn write(game: &GamePaths, backup_dir: &Path, text: &str) -> Result<()> {
    let path = game.autoexec();
    let previous = read_text(&path)?;
    if let Some(previous) = &previous {
        if previous == text {
            return Ok(());
        }
        backup(previous, backup_dir);
    }
    if text.is_empty() {
        // Nothing is left to keep. To the game an empty autoexec.cfg is the
        // same as none, so DCMM does not leave one behind: taking the
        // crosshair off again puts the cfg folder back the way it was found.
        // (A file that was already empty compared equal above and stays.)
        if previous.is_some() {
            util::remove_file_if_exists(&path)?;
            log::info!("removed {} (nothing left in it)", path.display());
        }
        return Ok(());
    }
    util::atomic_write(&path, text.as_bytes())?;
    log::info!("wrote {}", path.display());
    Ok(())
}

/// Replaces the user's part of the file; DCMM's blocks are preserved.
pub fn save_user_content(game: &GamePaths, backup_dir: &Path, content: &str) -> Result<Autoexec> {
    let current = read(game)?;
    // Marker lines typed into the editor would be taken for our blocks.
    let (user, _) = split(content);
    write(game, backup_dir, &join(&user, &current.blocks))?;
    read(game)
}

/// Adds, replaces (`Some`) or removes (`None`) a managed block.
pub fn set_block(
    game: &GamePaths,
    backup_dir: &Path,
    id: &str,
    lines: Option<&[String]>,
) -> Result<Autoexec> {
    let id = block_id(id)?;
    let current = read(game)?;
    let mut blocks: Vec<Block> = current.blocks.into_iter().filter(|b| b.id != id).collect();
    if let Some(lines) = lines {
        let lines = clean_lines(lines);
        if !lines.is_empty() {
            blocks.push(Block {
                id: id.to_string(),
                lines,
            });
        }
    }
    let text = join(&current.user_content, &blocks);
    if text.is_empty() && !current.exists {
        return read(game); // nothing to write and no file to clean up
    }
    write(game, backup_dir, &text)?;
    read(game)
}

fn backup(previous: &str, backup_dir: &Path) {
    let run = || -> Result<()> {
        fs::create_dir_all(backup_dir).ctx("create folder", backup_dir)?;
        let target = backup_dir.join(format!(
            "autoexec_{}.cfg",
            util::timestamp_for_filename(util::now_unix())
        ));
        if !target.exists() {
            fs::write(&target, previous).ctx("write", &target)?;
        }
        let mut existing: Vec<_> = fs::read_dir(backup_dir)
            .ctx("list", backup_dir)?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "cfg"))
            .collect();
        existing.sort();
        while existing.len() > MAX_BACKUPS {
            let _ = fs::remove_file(existing.remove(0));
        }
        Ok(())
    };
    if let Err(e) = run() {
        log::warn!("could not back up autoexec.cfg: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::fake_game;

    fn lines(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn split_and_join_round_trip() {
        let user = "// my binds\nbind f1 \"say hi\"\nfps_max 240";
        let blocks = vec![Block {
            id: "crosshair".into(),
            lines: lines(&["citadel_crosshair_pip_gap 2", "citadel_crosshair_pip_width 3"]),
        }];
        let text = join(user, &blocks);
        assert!(text.starts_with("// my binds\n"));
        assert!(text.contains("\n\n// >>> DCMM:crosshair (managed"));
        assert!(text.ends_with("// <<< DCMM:crosshair\n"));
        let (user2, blocks2) = split(&text);
        assert_eq!(user2, user);
        assert_eq!(blocks2, blocks);
        // Stable: joining what we split gives the same text.
        assert_eq!(join(&user2, &blocks2), text);
    }

    #[test]
    fn a_map_loaded_at_the_start_is_found_and_can_be_switched_off() {
        let text = "fps_max 240\r\nmap dl_midtown // testing\r\n// map dl_old\r\nbind f5 \"map dl_hideout\"\r\n  volume 0.4; MAP \"my_map\" ;say hi\r\nmapcycle x\r\nmap\r\n";
        assert_eq!(maps(text), ["dl_midtown", "my_map"]);
        let off = without_maps(text);
        assert_eq!(
            off,
            "fps_max 240\r\n// map dl_midtown (switched off by DCMM) // testing\r\n// map dl_old\r\nbind f5 \"map dl_hideout\"\r\n  volume 0.4;say hi // MAP \"my_map\" (switched off by DCMM)\r\nmapcycle x\r\nmap\r\n"
        );
        assert!(maps(&off).is_empty());
        assert_eq!(without_maps(&off), off, "nothing is left to switch off");
        assert_eq!(maps("changelevel dl_streets"), ["dl_streets"]);
        // A web address in quotes is not a comment, and odd text does no harm.
        assert_eq!(maps("say \"see https://example.org; map x\"; map dl_y"), ["dl_y"]);
        assert!(maps("\"\" ;; // ;map z\n;\"").is_empty());
        assert_eq!(without_maps(""), "");
    }

    #[test]
    fn crlf_files_stay_crlf() {
        let user = "bind f1 jump\r\nfps_max 240\r\n";
        let text = join(
            user,
            &[Block {
                id: "x".into(),
                lines: lines(&["a 1"]),
            }],
        );
        assert!(!text.replace("\r\n", "").contains('\n'));
        let (user2, blocks) = split(&text);
        assert_eq!(user2, "bind f1 jump\r\nfps_max 240");
        assert_eq!(blocks[0].lines, lines(&["a 1"]));
    }

    #[test]
    fn set_block_creates_updates_and_removes_without_touching_user_lines() {
        let dir = tempfile::tempdir().unwrap();
        let game = fake_game(dir.path());
        let backups = dir.path().join("backups");

        // No file yet: removing a block does not create one.
        let state = set_block(&game, &backups, "crosshair", None).unwrap();
        assert!(!state.exists);
        assert!(!game.autoexec().exists());

        fs::write(game.autoexec(), "bind f1 jump\n").unwrap();
        let state = set_block(&game, &backups, "crosshair", Some(&lines(&["gap 1"]))).unwrap();
        assert_eq!(state.user_content, "bind f1 jump");
        assert_eq!(state.blocks.len(), 1);

        let state = set_block(&game, &backups, "crosshair", Some(&lines(&["gap 2", "  ", "width 3"])))
            .unwrap();
        assert_eq!(state.blocks[0].lines, lines(&["gap 2", "width 3"]));
        let text = fs::read_to_string(game.autoexec()).unwrap();
        assert_eq!(text.matches(">>> DCMM:crosshair").count(), 1);

        let state = set_block(&game, &backups, "crosshair", None).unwrap();
        assert!(state.blocks.is_empty());
        assert_eq!(fs::read_to_string(game.autoexec()).unwrap(), "bind f1 jump\n");
        assert!(fs::read_dir(&backups).unwrap().count() >= 1, "previous versions are kept");
    }

    #[test]
    fn an_emptied_file_is_removed_instead_of_left_empty() {
        let dir = tempfile::tempdir().unwrap();
        let game = fake_game(dir.path());
        let backups = dir.path().join("backups");

        // DCMM created the file for its block; removing the block removes it.
        let state = set_block(&game, &backups, "crosshair", Some(&lines(&["gap 1"]))).unwrap();
        assert!(state.exists);
        let state = set_block(&game, &backups, "crosshair", None).unwrap();
        assert!(!state.exists && state.blocks.is_empty());
        assert!(!game.autoexec().exists(), "no empty autoexec.cfg is left behind");
        assert!(fs::read_dir(&backups).unwrap().count() >= 1, "the last version is still backed up");

        // The same when the user clears the editor and there is no block.
        save_user_content(&game, &backups, "fps_max 120\n").unwrap();
        assert!(game.autoexec().exists());
        let state = save_user_content(&game, &backups, "  \n").unwrap();
        assert!(!state.exists);
        assert!(!game.autoexec().exists());

        // A file that was already empty is the user's and is left alone.
        fs::write(game.autoexec(), "").unwrap();
        let state = set_block(&game, &backups, "crosshair", None).unwrap();
        assert!(state.exists);
        assert!(game.autoexec().exists());
    }

    #[test]
    fn saving_user_content_keeps_managed_blocks() {
        let dir = tempfile::tempdir().unwrap();
        let game = fake_game(dir.path());
        let backups = dir.path().join("backups");
        set_block(&game, &backups, "crosshair", Some(&lines(&["gap 1"]))).unwrap();

        let state = save_user_content(&game, &backups, "fps_max 120\nbind f2 use\n").unwrap();
        assert_eq!(state.user_content, "fps_max 120\nbind f2 use");
        assert_eq!(state.blocks[0].lines, lines(&["gap 1"]));

        // Markers pasted into the editor cannot inject or break a block.
        let sneaky = "echo hi\n// >>> DCMM:crosshair\nevil 1\n// <<< DCMM:crosshair\n";
        let state = save_user_content(&game, &backups, sneaky).unwrap();
        assert_eq!(state.user_content, "echo hi");
        assert_eq!(state.blocks[0].lines, lines(&["gap 1"]));
    }

    #[test]
    fn block_lines_are_sanitised() {
        let dir = tempfile::tempdir().unwrap();
        let game = fake_game(dir.path());
        let state = set_block(
            &game,
            &dir.path().join("b"),
            "crosshair",
            Some(&lines(&["a 1\nb 2", "// <<< DCMM:crosshair", "c 3"])),
        )
        .unwrap();
        assert_eq!(state.blocks[0].lines, lines(&["a 1", "b 2", "c 3"]));
        assert!(set_block(&game, &dir.path().join("b"), "bad id!", None).is_err());
    }

    #[test]
    fn damaged_markers_are_tolerated() {
        // Unterminated block and a stray end marker.
        let text = "bind f1 jump\n// <<< DCMM:old\n// >>> DCMM:crosshair\ngap 1\n";
        let (user, blocks) = split(text);
        assert_eq!(user, "bind f1 jump");
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].lines, lines(&["gap 1"]));
        // Duplicate blocks: the last one wins.
        let dup = "// >>> DCMM:x\na 1\n// <<< DCMM:x\n// >>> DCMM:x\na 2\n// <<< DCMM:x\n";
        let (_, blocks) = split(dup);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].lines, lines(&["a 2"]));
    }

    #[test]
    fn missing_file_reads_as_empty() {
        let dir = tempfile::tempdir().unwrap();
        let game = fake_game(dir.path());
        let state = read(&game).unwrap();
        assert!(!state.exists);
        assert!(state.user_content.is_empty() && state.blocks.is_empty());
    }
}
