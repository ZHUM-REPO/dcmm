//! Reading the files DCMM cannot do without: the list of mods, the profiles
//! and the settings, and what the window keeps (favorites, servers…). Each
//! time one of them has been read, a copy is kept.
//!
//! When a file cannot be read any more, that copy takes its place. When only
//! some entries of a list cannot, the others stay. The damaged file is kept
//! beside it either way, and the window says what happened.

use crate::error::{Error, Result};
use crate::util;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

/// A file that could not be read as it should.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Damage {
    /// "mods", "profiles", "settings", or the name of one of the window's documents.
    pub what: &'static str,
    /// When the copy that took the file's place was made.
    pub copy: Option<i64>,
    /// So many entries were left out. With neither this nor a copy, DCMM
    /// started with nothing.
    pub lost: usize,
    /// Where the damaged file is now.
    pub kept: String,
}

/// `library.json` has its copy in `library.last.json`.
fn copy_of(path: &Path) -> PathBuf {
    path.with_extension("last.json")
}

/// The settings or the profiles: all of the file or nothing.
pub(crate) fn read<T: DeserializeOwned>(path: &Path, what: &'static str, damages: &mut Vec<Damage>) -> Result<Option<T>> {
    read_by(path, what, damages, |bytes| serde_json::from_slice(bytes).map(|v| (v, 0)))
}

/// One of the window's own documents (favorites, servers…), whatever is in it.
pub fn read_document(path: &Path, what: &'static str) -> Result<(Option<Value>, Option<Damage>)> {
    let mut damages = Vec::new();
    let value = read(path, what, &mut damages)?;
    Ok((value, damages.pop()))
}

/// A list: the entries that can be read.
pub(crate) fn read_list<T: DeserializeOwned>(path: &Path, what: &'static str, damages: &mut Vec<Damage>) -> Result<Option<Vec<T>>> {
    read_by(path, what, damages, |bytes| {
        if let Ok(all) = serde_json::from_slice(bytes) {
            return Ok((all, 0));
        }
        let entries: Vec<Value> = serde_json::from_slice(bytes)?;
        let count = entries.len();
        let good: Vec<T> = entries
            .into_iter()
            .filter_map(|entry| {
                let name = entry.get("id").or(entry.get("name")).map(Value::to_string).unwrap_or_default();
                serde_json::from_value(entry).map_err(|e| log::error!("{what}: the entry {name} cannot be read and is left out: {e}")).ok()
            })
            .collect();
        let lost = count - good.len();
        Ok((good, lost))
    })
}

fn read_by<T>(path: &Path, what: &'static str, damages: &mut Vec<Damage>, parse: impl Fn(&[u8]) -> serde_json::Result<(T, usize)>) -> Result<Option<T>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(Error::io("read", path, e)),
    };
    let copy = copy_of(path);
    let problem = match parse(&bytes) {
        Ok((value, 0)) => {
            // The copy only has to be there; a full disk is no reason not to start.
            if util::bytes_of(&copy).as_deref() != Some(&bytes) {
                if let Err(e) = util::atomic_write(&copy, &bytes) {
                    log::warn!("{what}: no copy of {} could be made: {e}", path.display());
                }
            }
            return Ok(Some(value));
        }
        Ok((value, lost)) => {
            let kept = set_aside(path, &bytes);
            log::error!("{what}: {lost} of the entries in {} could not be read; the file is kept as {kept}", path.display());
            damages.push(Damage { what, copy: None, lost, kept });
            return Ok(Some(value));
        }
        Err(e) => e,
    };
    let kept = set_aside(path, &bytes);
    log::error!("{what}: {} cannot be read ({problem}); the file is kept as {kept}", path.display());
    let made = fs::metadata(&copy).map(|m| util::mtime_millis(&m) / 1000).ok();
    let from_copy = util::bytes_of(&copy).and_then(|bytes| {
        let read = parse(&bytes).inspect_err(|e| log::error!("{what}: the copy {} cannot be read either: {e}", copy.display()));
        read.ok().map(|(value, lost)| (value, lost, bytes))
    });
    let Some((value, lost, bytes)) = from_copy else {
        // Nothing to go by: out of the way with it, so that a new one can be made.
        util::remove_file_if_exists(path)?;
        damages.push(Damage { what, copy: None, lost: 0, kept });
        return Ok(None);
    };
    util::atomic_write(path, &bytes)?;
    log::warn!("{what}: the copy in {} takes its place", copy.display());
    damages.push(Damage { what, copy: made, lost, kept });
    Ok(Some(value))
}

/// Keeps the damaged file under another name, and says which.
fn set_aside(path: &Path, bytes: &[u8]) -> String {
    let aside = path.with_extension(format!("corrupt-{}", util::now_unix()));
    if let Err(e) = util::atomic_write(&aside, bytes) {
        log::error!("the damaged {} could not be kept: {e}", path.display());
    }
    aside.display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    #[derive(Debug, PartialEq, Deserialize)]
    struct Entry {
        id: String,
        size: u32,
    }

    fn entries(ids: &[&str]) -> Vec<Entry> {
        ids.iter().map(|id| Entry { id: id.to_string(), size: 1 }).collect()
    }

    #[test]
    fn a_damaged_file_gives_way_to_its_copy_and_a_damaged_entry_to_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("library.json");
        let list = |damages: &mut Vec<Damage>| read_list::<Entry>(&path, "mods", damages).unwrap();
        let mut damages = Vec::new();
        assert_eq!(list(&mut damages), None, "a first start");
        let whole = r#"[{"id":"a","size":1},{"id":"b","size":1}]"#;
        fs::write(&path, whole).unwrap();
        assert_eq!(list(&mut damages), Some(entries(&["a", "b"])));
        assert!(damages.is_empty());

        // An entry this version does not understand.
        let odd = r#"[{"id":"a","size":1},{"id":"b","size":"large"}]"#;
        fs::write(&path, odd).unwrap();
        assert_eq!(list(&mut damages), Some(entries(&["a"])));
        let one = damages.remove(0);
        assert_eq!((one.what, one.copy, one.lost), ("mods", None, 1));
        assert_eq!(fs::read_to_string(&one.kept).unwrap(), odd);
        assert_eq!(fs::read_to_string(copy_of(&path)).unwrap(), whole, "the copy is of the last that was whole");

        // Half a file.
        fs::write(&path, &whole[..20]).unwrap();
        assert_eq!(list(&mut damages), Some(entries(&["a", "b"])));
        assert!(damages[0].copy.is_some_and(|t| t > 0) && damages[0].lost == 0);
        assert_eq!(fs::read_to_string(&path).unwrap(), whole);

        // Without a copy there is nothing left to start with.
        fs::remove_file(copy_of(&path)).unwrap();
        fs::write(&path, "\0\0\0").unwrap();
        damages.clear();
        assert_eq!(list(&mut damages), None);
        assert_eq!((damages[0].copy, damages[0].lost, path.exists()), (None, 0, false));
    }
}
