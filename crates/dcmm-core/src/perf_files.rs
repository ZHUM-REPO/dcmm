//! Performance configs in files: a `gameinfo.gi`, a `.cfg` or a `video.txt`
//! on its own, or an archive that holds some, as GameBanana has them. One
//! archive often has several, a folder for each, with the `video.txt` that
//! belongs to it next to it or in a `cfg` folder.

use crate::archive;
use crate::error::{Error, IoContext, Result};
use crate::perf::{self, Found};
use serde::Serialize;
use std::fs;
use std::path::Path;

/// A file by its path in the archive (or its name), and what it holds.
pub type File = (String, Vec<u8>);

/// More than any config has.
const MAX_FILE: u64 = 4 * 1024 * 1024;

/// A config among the files, read and ready to be looked at.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    /// Its path in the archive.
    pub file: String,
    /// The `video.txt` whose settings came along.
    pub video_file: Option<String>,
    /// An earlier choice with the same settings, such as a translated copy.
    pub same_as: Option<String>,
    pub found: Found,
}

fn name_of(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The folder a file is in, without a slash at the end; empty at the top.
fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

fn is_video(path: &str) -> bool {
    let name = name_of(path).to_ascii_lowercase();
    name.ends_with(".txt") && name.contains("video")
}

fn is_main(path: &str) -> bool {
    let name = name_of(path).to_ascii_lowercase();
    name.ends_with(".gi") || name.ends_with(".cfg")
}

/// The config files of an archive, or the file itself.
pub fn files_in(source: &Path) -> Result<Vec<File>> {
    let name = source.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let text = source.extension().and_then(|e| e.to_str()).is_some_and(|e| ["gi", "cfg", "txt", "vcfg", "kv"].iter().any(|k| e.eq_ignore_ascii_case(k)));
    if text {
        if fs::metadata(source).ctx("read", source)?.len() > MAX_FILE {
            return Err(Error::invalid(format!("{name} is too large for a performance config.")));
        }
        return Ok(vec![(name, fs::read(source).ctx("read", source)?)]);
    }
    archive::read_small(source, &|path| is_main(path) || is_video(path))
}

/// Which of the choices of an archive to show first.
fn order(path: &str) -> (bool, bool, usize, bool, String) {
    let lower = path.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    (has(&["backup", "original", "default", "vanilla", "stock"]), !has(&["recommend"]), lower.matches('/').count(), !lower.ends_with(".gi"), lower)
}

/// The `video.txt` that belongs to a config: in its folder or the `cfg`
/// folder there, else further up.
fn video_for<'a>(config: &str, files: &'a [File]) -> Option<&'a File> {
    let mut folder = folder_of(config);
    loop {
        let here = files.iter().filter(|(p, _)| is_video(p)).find(|(p, _)| {
            let theirs = folder_of(p);
            let cfg = if folder.is_empty() { "cfg".to_string() } else { format!("{folder}/cfg") };
            theirs == folder || theirs.eq_ignore_ascii_case(&cfg)
        });
        if here.is_some() || folder.is_empty() {
            return here;
        }
        folder = folder_of(folder);
    }
}

fn text_of(file: &File) -> String {
    String::from_utf8_lossy(&file.1).into_owned()
}

/// Reads every config of the files. `game` is the game's own `gameinfo.gi`.
/// With a single file its problem is the answer; of several, those that
/// change nothing are left out.
pub fn choices(files: &[File], game: Option<&str>) -> Result<Vec<Choice>> {
    if let [only] = files {
        return Ok(vec![Choice { file: only.0.clone(), video_file: None, same_as: None, found: perf::read(&text_of(only), game)? }]);
    }
    let mut mains: Vec<&File> = files.iter().filter(|(p, _)| is_main(p)).collect();
    mains.sort_by_key(|(p, _)| order(p));
    let mut out: Vec<Choice> = Vec::new();
    for main in mains {
        let mut found = match perf::read(&text_of(main), game) {
            Ok(found) => found,
            Err(e) => {
                log::info!("{} is no performance config: {e}", main.0);
                continue;
            }
        };
        let mut video_file = None;
        if found.video.is_empty() {
            if let Some((path, video)) = video_for(&main.0, files).and_then(|v| Some((&v.0, perf::read(&text_of(v), None).ok()?))) {
                found.video = video.video;
                found.left_out.extend(video.left_out);
                video_file = Some(path.clone());
            }
        }
        out.push(choice(main.0.clone(), video_file, found, &out));
    }
    if out.is_empty() {
        let mut videos: Vec<&File> = files.iter().filter(|(p, _)| is_video(p)).collect();
        videos.sort_by_key(|(p, _)| order(p));
        for video in videos {
            if let Ok(found) = perf::read(&text_of(video), None) {
                out.push(choice(video.0.clone(), None, found, &out));
            }
        }
    }
    if out.is_empty() {
        return Err(Error::invalid(if files.is_empty() {
            "There is no performance config in it: no gameinfo.gi, .cfg or video.txt."
        } else {
            "The files in it change no settings compared with your game's own."
        }));
    }
    Ok(out)
}

fn choice(file: String, video_file: Option<String>, found: Found, before: &[Choice]) -> Choice {
    let same_as = before.iter().find(|c| c.found.settings == found.settings && c.found.engine == found.engine && c.found.video == found.video).map(|c| c.file.clone());
    Choice { file, video_file, same_as, found }
}

/// Whether a mod that comes with these files brings a performance config
/// along: a `gameinfo.gi` that changes settings. One that only names other
/// folders for mods, or a lone `video.txt`, does not count, and neither do
/// the game's own values from before an update.
pub fn come_with_config(files: &[File], game: Option<&str>) -> bool {
    files.iter().filter(|(p, _)| p.to_ascii_lowercase().ends_with(".gi")).any(|f| perf::read(&text_of(f), game).is_ok_and(|found| found.has_own()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{write_zip, STOCK_GAMEINFO};

    fn tuned(line: &str) -> Vec<u8> {
        STOCK_GAMEINFO.replace("\tConVars\n\t{\n", &format!("\tConVars\n\t{{\n\t\t{line}\n")).into_bytes()
    }
    fn file(path: &str, bytes: &[u8]) -> File {
        (path.to_string(), bytes.to_vec())
    }
    fn names(list: &[Choice]) -> Vec<(&str, Option<&str>)> {
        list.iter().map(|c| (c.file.as_str(), c.video_file.as_deref())).collect()
    }

    #[test]
    fn every_variant_of_an_archive_is_a_choice_with_its_video_settings() {
        let dir = tempfile::tempdir().unwrap();
        let zip = dir.path().join("configs.zip");
        let video = |v: &str| format!("\"setting.defaultres\" \"800\"\n\"setting.r_shadows\" \"{v}\"\n}}\n").into_bytes();
        write_zip(
            &zip,
            &[
                ("Potato/gameinfo.gi", &tuned("\"fps_max\" \"60\"")),
                ("Potato/readme.md", b"\"fps_max\" \"1\""),
                ("Potato/cfg/video.txt", &video("0")),
                ("Best (Recommended)/gameinfo.gi", &tuned("\"fps_max\" \"240\"")),
                ("Best (Recommended)/video.txt", &video("1")),
                ("Best (Recommended)/ru/gameinfo.gi", &tuned("\"fps_max\" \"240\" // russian")),
                ("backup/gameinfo.gi", &tuned("\"fps_max\" \"9\"")),
                ("loader/gameinfo.gi", STOCK_GAMEINFO.as_bytes()),
                ("pak01_dir.vpk", b"vpk"),
            ],
        );
        let files = files_in(&zip).unwrap();
        assert_eq!(files.len(), 7);
        let list = choices(&files, Some(STOCK_GAMEINFO)).unwrap();
        let best = "Best (Recommended)/video.txt";
        assert_eq!(
            names(&list),
            [("Best (Recommended)/gameinfo.gi", Some(best)), ("Best (Recommended)/ru/gameinfo.gi", Some(best)), ("Potato/gameinfo.gi", Some("Potato/cfg/video.txt")), ("backup/gameinfo.gi", None)],
            "recommended first, backups last, the one that changes nothing not at all"
        );
        assert_eq!((list[0].same_as.as_deref(), list[1].same_as.as_deref()), (None, Some("Best (Recommended)/gameinfo.gi")));
        assert_eq!((list[2].found.settings[0].value.as_str(), list[2].found.video[0].value.as_str(), list[2].found.left_out.last().unwrap().as_str()), ("60", "0", "defaultres 800"));
        assert!(come_with_config(&files, Some(STOCK_GAMEINFO)));
    }

    #[test]
    fn single_files_say_what_is_wrong_with_them() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("auto.cfg");
        fs::write(&path, "fps_max 240").unwrap();
        let list = choices(&files_in(&path).unwrap(), None).unwrap();
        assert_eq!((names(&list), list[0].found.settings.len()), (vec![("auto.cfg", None)], 1));
        assert!(choices(&[file("gameinfo.gi", STOCK_GAMEINFO.as_bytes())], Some(STOCK_GAMEINFO)).unwrap_err().to_string().contains("changes no settings"));
        fs::write(&path, vec![b' '; MAX_FILE as usize + 1]).unwrap();
        assert!(files_in(&path).unwrap_err().to_string().contains("too large"));
        fs::write(dir.path().join("photo.png"), b"\x89PNG").unwrap();
        assert_eq!(files_in(&dir.path().join("photo.png")).unwrap_err().code(), "unsupported_file");
    }

    #[test]
    fn archives_without_a_config_say_so() {
        assert!(choices(&[], None).unwrap_err().to_string().contains("no gameinfo.gi"));
        let stock = file("a/gameinfo.gi", STOCK_GAMEINFO.as_bytes());
        assert!(choices(&[stock.clone(), stock.clone()], Some(STOCK_GAMEINFO)).unwrap_err().to_string().contains("change no settings"));
        assert!(!come_with_config(&[stock], Some(STOCK_GAMEINFO)));
        // Nothing but video settings: each file is a choice.
        let videos = [file("low/video.txt", b"\"setting.r_shadows\" \"0\""), file("high/video.txt", b"\"setting.r_shadows\" \"1\""), file("pc/video.txt", b"\"setting.defaultres\" \"1\"")];
        assert_eq!(names(&choices(&videos, None).unwrap()), [("high/video.txt", None), ("low/video.txt", None)]);
        assert!(!come_with_config(&videos, None), "a mod with a video.txt is no config");
        // An autoexec.cfg next to a gameinfo.gi is a choice of its own.
        let both = [file("autoexec.cfg", b"fps_max 1\nbind F5 jpeg"), file("gameinfo.gi", &tuned("\"fps_max\" \"60\"")), file("video.txt", b"\"setting.r_shadows\" \"0\"")];
        assert_eq!(names(&choices(&both, Some(STOCK_GAMEINFO)).unwrap()), [("gameinfo.gi", Some("video.txt")), ("autoexec.cfg", Some("video.txt"))]);
    }
}
