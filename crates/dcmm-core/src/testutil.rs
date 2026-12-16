//! Fixtures shared by the unit tests: a fake Deadlock install, realistic
//! `gameinfo.gi` contents and a writer for small but valid VPK files.

use crate::game::GamePaths;
use std::fs;
use std::io::Write;
use std::path::Path;

/// Same structure as the stock file (two `Game` entries, tab indented); the
/// comments are placeholders.
pub const STOCK_GAMEINFO: &str = "\"GameInfo\"\n{\n\t//\n\t// Shared settings for every branch of the game.\n\t//\n\n\tgame \t\t\"citadel\"\n\ttitle \t\t\"Citadel\"\n\ttype\t\tmultiplayer_only\n\thidden_maps\n\t{\n\t\t\"test_speakers\"\t\t\t1\n\t}\n\tGameData\t\"citadel.fgd\"\n\n\tFileSystem\n\t{\n\t\t//\n\t\t// The loader derives extra paths from every \"Game\" entry (a GameBin path in <dir>\\bin\n\t\t// and a per-language variant). Without explicit \"Mod\" / \"Write\" keys the first\n\t\t// \"Game\" entry also becomes the mod path and the default write path.\n\t\t//\n\n\t\t//\n\t\t// Paths are relative to the exe directory\\..\\\n\t\t//\n\t\tSearchPaths\n\t\t{\n\t\t\tGame\t\t\t\tcitadel\n\t\t\tGame\t\t\t\tcore\n\t\t}\n\t}\n\n\tMaterialSystem2\n\t{\n\t\tRenderModes\n\t\t{\n\t\t\tgame Default\n\t\t\tgame Forward\n\t\t}\n\t}\n\n\tConVars\n\t{\n\t\t\"rate\"\n\t\t{\n\t\t\t\"min\"\t\t\"98304\"\n\t\t\t\"default\"\t\"786432\"\n\t\t}\n\t}\n}\n";

/// A newer layout that already spells out Mod/Write and the addon roots.
pub const MODERN_GAMEINFO: &str = "\"GameInfo\"\n{\n\tgame \t\t\"citadel\"\n\n\tFileSystem\n\t{\n\t\tSearchPaths\n\t\t{\n\t\t\tGame_Language\t\tcitadel_*LANGUAGE*\n\t\t\tGame_LowViolence\tcitadel_lv\n\t\t\tMod\t\t\t\t\tcitadel\n\t\t\tWrite\t\t\t\tcitadel\n\t\t\tGame\t\t\t\tcitadel\n\t\t\tMod\t\t\t\t\tcore\n\t\t\tWrite\t\t\t\tcore\n\t\t\tGame\t\t\t\tcore\n\t\t\tAddonRoot\t\t\tcitadel_addons\n\t\t\tOfficialAddonRoot\tcitadel_community_addons\n\t\t}\n\t\tAddonConfig\n\t\t{\n\t\t\t\"UseOfficialAddons\" \"1\"\n\t\t}\n\t}\n}\n";

/// Creates `<dir>/game/citadel/gameinfo.gi` (+ cfg folder) with the given text.
pub fn fake_game_at(root: &Path, gameinfo: &str) -> GamePaths {
    let citadel = root.join("game").join("citadel");
    fs::create_dir_all(citadel.join("cfg")).unwrap();
    fs::write(citadel.join("gameinfo.gi"), gameinfo).unwrap();
    GamePaths::new(root).unwrap()
}

/// A stock install below `<dir>/Deadlock`.
pub fn fake_game(dir: &Path) -> GamePaths {
    fake_game_at(&dir.join("Deadlock"), STOCK_GAMEINFO)
}

/// Builds a valid single-file VPK v2 (all data embedded after the tree).
/// `files` are `(path, contents)` pairs such as `("models/a/b.vmdl_c", b"..")`.
pub fn build_vpk(files: &[(&str, &[u8])]) -> Vec<u8> {
    build_vpk_with(files, 0x7fff)
}

/// Like [`build_vpk`] but lets tests reference numbered chunk archives.
#[allow(clippy::type_complexity)]
pub fn build_vpk_with(files: &[(&str, &[u8])], archive_index: u16) -> Vec<u8> {
    use std::collections::BTreeMap;

    // ext -> dir -> [(name, data)]
    let mut tree: BTreeMap<String, BTreeMap<String, Vec<(String, &[u8])>>> = BTreeMap::new();
    for (path, data) in files {
        let (dir, file) = match path.rfind('/') {
            Some(i) => (&path[..i], &path[i + 1..]),
            None => (" ", *path),
        };
        let (name, ext) = match file.rfind('.') {
            Some(i) => (&file[..i], &file[i + 1..]),
            None => (file, " "),
        };
        tree.entry(ext.to_string())
            .or_default()
            .entry(dir.to_string())
            .or_default()
            .push((name.to_string(), data));
    }

    let mut tree_bytes = Vec::new();
    let mut data_bytes: Vec<u8> = Vec::new();
    for (ext, dirs) in &tree {
        tree_bytes.extend_from_slice(ext.as_bytes());
        tree_bytes.push(0);
        for (dir, entries) in dirs {
            tree_bytes.extend_from_slice(dir.as_bytes());
            tree_bytes.push(0);
            for (name, data) in entries {
                tree_bytes.extend_from_slice(name.as_bytes());
                tree_bytes.push(0);
                let crc = simple_crc(data);
                tree_bytes.extend_from_slice(&crc.to_le_bytes());
                tree_bytes.extend_from_slice(&0u16.to_le_bytes()); // preload bytes
                tree_bytes.extend_from_slice(&archive_index.to_le_bytes());
                tree_bytes.extend_from_slice(&(data_bytes.len() as u32).to_le_bytes());
                tree_bytes.extend_from_slice(&(data.len() as u32).to_le_bytes());
                tree_bytes.extend_from_slice(&0xffffu16.to_le_bytes());
                if archive_index == 0x7fff {
                    data_bytes.extend_from_slice(data);
                }
            }
            tree_bytes.push(0);
        }
        tree_bytes.push(0);
    }
    tree_bytes.push(0);

    let mut out = Vec::new();
    out.extend_from_slice(&0x55aa_1234u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(tree_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&(data_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // archive md5 section
    out.extend_from_slice(&0u32.to_le_bytes()); // other md5 section
    out.extend_from_slice(&0u32.to_le_bytes()); // signature section
    out.extend_from_slice(&tree_bytes);
    out.extend_from_slice(&data_bytes);
    out
}

/// Not a real CRC32, just a stable per-content number for tests.
fn simple_crc(data: &[u8]) -> u32 {
    data.iter()
        .fold(0x811c_9dc5u32, |h, b| (h ^ *b as u32).wrapping_mul(0x0100_0193))
}

/// Writes a zip archive containing the given `(name, bytes)` members.
pub fn write_zip(path: &Path, members: &[(&str, &[u8])]) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    let file = fs::File::create(path).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in members {
        if name.ends_with('/') {
            zip.add_directory(name.trim_end_matches('/'), options).unwrap();
        } else {
            zip.start_file(*name, options).unwrap();
            zip.write_all(bytes).unwrap();
        }
    }
    zip.finish().unwrap();
}

#[cfg(feature = "rar")]
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in data {
        crc ^= *byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

#[cfg(feature = "rar")]
fn vint(mut value: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return out;
        }
        out.push(byte | 0x80);
    }
}

/// Builds a RAR 5 archive whose members are stored without compression.
/// (There is no free RAR writer, so the few headers are assembled by hand.)
#[cfg(feature = "rar")]
pub fn build_rar(members: &[(&str, &[u8])]) -> Vec<u8> {
    // header = crc32 | vint(size) | body ; crc covers size + body
    fn header(body: &[u8]) -> Vec<u8> {
        let mut sized = vint(body.len() as u64);
        sized.extend_from_slice(body);
        let mut out = crc32(&sized).to_le_bytes().to_vec();
        out.extend_from_slice(&sized);
        out
    }

    let mut out = vec![0x52, 0x61, 0x72, 0x21, 0x1a, 0x07, 0x01, 0x00];
    // Main archive header: type 1, header flags 0, archive flags 0.
    out.extend(header(&[1, 0, 0]));
    for (name, data) in members {
        let mut body = Vec::new();
        body.extend(vint(2)); // type: file
        body.extend(vint(0x02)); // header flags: data area present
        body.extend(vint(data.len() as u64)); // packed size
        body.extend(vint(0x04)); // file flags: CRC32 present
        body.extend(vint(data.len() as u64)); // unpacked size
        body.extend(vint(0x20)); // attributes: archive
        body.extend_from_slice(&crc32(data).to_le_bytes());
        body.extend(vint(0)); // compression: stored
        body.extend(vint(0)); // host OS: Windows
        body.extend(vint(name.len() as u64));
        body.extend_from_slice(name.as_bytes());
        out.extend(header(&body));
        out.extend_from_slice(data);
    }
    // End of archive header: type 5, header flags 0, end flags 0.
    out.extend(header(&[5, 0, 0]));
    out
}
