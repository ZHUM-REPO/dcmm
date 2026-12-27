//! The lists everybody who uses DCMM can fill together, on DCMM's own small
//! server (`server/` in the repository). The first of them: what people say
//! about the files of mods, such as "crashes the game".
//!
//! Nobody signs in for them. What is sent carries a mark, made of a secret
//! that never leaves this PC and of the thing it is about. By it the server
//! knows a second answer about the same thing from the same copy of DCMM, and
//! nothing else: the marks of two things cannot be connected.

use crate::error::{Error, Result};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

/// So many files the server is asked about at a time.
pub const MOST_FILES: usize = 100;
/// So many people have to say that a file is broken before DCMM warns.
pub const ENOUGH: u32 = 2;

/// Which of the lists are used. Nothing is, before somebody was asked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    /// Somebody decided, one way or the other.
    pub asked: bool,
    /// What people say about the files of mods is shown, and can be added to.
    pub reports: bool,
}

/// How a file of a mod works for somebody.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// The game crashes with it.
    Crash,
    /// It looks wrong: pink squares, a hero that is not there.
    Looks,
    /// It sounds wrong, or nothing is heard.
    Sound,
    /// Nothing changes in the game.
    Nothing,
    /// It works.
    Works,
}

/// How many people said what about one file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Votes {
    pub crash: u32,
    pub looks: u32,
    pub sound: u32,
    pub nothing: u32,
    pub works: u32,
}

impl Votes {
    pub fn broken(&self) -> u32 {
        self.crash.saturating_add(self.looks).saturating_add(self.sound).saturating_add(self.nothing)
    }

    /// Enough people say that it is broken, and more than say that it works.
    pub fn warns(&self) -> bool {
        self.broken() >= ENOUGH && self.broken() > self.works
    }
}

/// What this copy of DCMM said about a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Said {
    pub kind: Kind,
    /// The section of GameBanana the mod is in (`Mod`, `Sound` or `Wip`), and
    /// its number there.
    pub model: String,
    pub item_id: u64,
    /// Kept for the list of what was said; not sent.
    pub mod_name: String,
    pub file_name: String,
    /// The game's version it was said about.
    pub build: u64,
    /// When, in seconds since 1970. Not sent.
    pub at: i64,
}

/// What stays on this PC (`commons.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Own {
    /// Where the server is, as DCMM's version files said last. Empty: there
    /// is none.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub server: String,
    /// Hexadecimal. The marks are made with it; without it, nothing that was
    /// said can be changed or taken back.
    secret: String,
    /// By the number of the file.
    pub said: BTreeMap<u64, Said>,
}

impl Own {
    /// Whether there is a secret. A damaged one counts as none.
    pub fn has_secret(&self) -> bool {
        self.secret.len() == 64 && self.secret.bytes().all(|b| b.is_ascii_hexdigit())
    }

    /// Whoever has a new secret is somebody else for the server, so what was
    /// said with the old one cannot be changed any more and is forgotten.
    pub fn set_secret(&mut self, random: [u8; 32]) {
        self.secret = random.iter().map(|b| format!("{b:02x}")).collect();
        self.said.clear();
    }

    /// The mark for one thing: 22 letters.
    pub fn mark(&self, thing: &str) -> Result<String> {
        if !self.has_secret() {
            return Err(Error::invalid("DCMM has no secret for its marks yet"));
        }
        let digest = Sha256::new().chain_update(self.secret.as_bytes()).chain_update([0]).chain_update(thing.as_bytes()).finalize();
        Ok(URL_SAFE_NO_PAD.encode(&digest[..16]))
    }

    /// What is sent to say something about a file (`said`), or to take back
    /// what was said (`None`).
    pub fn answer_about(&self, file: u64, said: Option<&Said>, build: u64) -> Result<Value> {
        let by = self.mark(&format!("file {file}"))?;
        Ok(match said {
            None => json!({ "file": file, "by": by, "kind": null, "build": build.max(1) }),
            Some(said) => json!({ "file": file, "by": by, "kind": said.kind, "model": said.model, "mod": said.item_id, "build": build.max(1) }),
        })
    }
}

/// Where the votes about these files are asked for, up to [`MOST_FILES`] in
/// each address. Sorted, so the same files are the same address.
pub fn questions(files: &[u64], build: u64) -> Vec<String> {
    let mut files: Vec<u64> = files.iter().copied().filter(|f| *f > 0).collect();
    files.sort_unstable();
    files.dedup();
    files
        .chunks(MOST_FILES)
        .map(|some| format!("/v1/broken?build={}&files={}", build.max(1), some.iter().map(u64::to_string).collect::<Vec<_>>().join(",")))
        .collect()
}

/// The votes in an answer, by the number of the file. What is not a file with
/// votes is left out.
pub fn votes(answer: &Value) -> BTreeMap<u64, Votes> {
    let Some(files) = answer.get("files").and_then(Value::as_object) else {
        log::warn!("shared lists: an answer without votes: {}", answer.to_string().chars().take(200).collect::<String>());
        return BTreeMap::new();
    };
    files
        .iter()
        .filter_map(|(file, votes)| {
            let read = file.parse::<u64>().ok().zip(serde_json::from_value::<Votes>(votes.clone()).ok());
            if read.is_none() {
                log::warn!("shared lists: these are no votes about a file: {file}: {votes}");
            }
            read
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own() -> Own {
        let mut own = Own::default();
        own.set_secret([7; 32]);
        own
    }

    #[test]
    fn a_mark_is_the_same_for_the_same_thing_and_says_nothing_else() {
        let own = own();
        let mark = own.mark("file 1").unwrap();
        assert_eq!(mark, own.mark("file 1").unwrap());
        assert_eq!(mark.len(), 22);
        assert!(mark.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'), "{mark}");
        assert_ne!(mark, own.mark("file 2").unwrap());
        let mut other = Own::default();
        assert!(other.mark("file 1").is_err(), "without a secret there is none");
        other.set_secret([8; 32]);
        assert_ne!(mark, other.mark("file 1").unwrap());
        // It can be read again, and a damaged one is none.
        let read: Own = serde_json::from_str(&serde_json::to_string(&own).unwrap()).unwrap();
        assert_eq!(read, own);
        let damaged: Own = serde_json::from_str(r#"{"secret": "07", "said": {}}"#).unwrap();
        assert!(!damaged.has_secret());
    }

    #[test]
    fn what_is_sent_names_the_file_and_nobody() {
        let own = own();
        let said = Said { kind: Kind::Crash, model: "Mod".into(), item_id: 77, mod_name: "Pink Seven".into(), file_name: "pink_seven.zip".into(), build: 27_611_886, at: 1_700_000_000 };
        let sent = own.answer_about(1234, Some(&said), 27_611_886).unwrap();
        assert_eq!(sent, json!({ "file": 1234, "by": own.mark("file 1234").unwrap(), "kind": "crash", "model": "Mod", "mod": 77, "build": 27_611_886 }));
        assert_eq!(own.answer_about(1234, None, 5).unwrap()["kind"], Value::Null);
    }

    #[test]
    fn files_are_asked_about_in_portions() {
        assert!(questions(&[], 5).is_empty());
        assert_eq!(questions(&[3, 1, 0, 3], 5), ["/v1/broken?build=5&files=1,3"]);
        let many: Vec<u64> = (1..=201).collect();
        let asked = questions(&many, 0);
        assert_eq!(asked.len(), 3);
        assert_eq!(asked[2], "/v1/broken?build=1&files=201");
    }

    #[test]
    fn votes_are_read_and_nonsense_is_left_out() {
        let answer = json!({ "files": { "10": { "crash": 2, "works": 1 }, "x": { "crash": 1 }, "11": { "crash": -1 }, "12": 5, "13": { "looks": 1, "new": 3 } } });
        let read = votes(&answer);
        assert_eq!(read.keys().copied().collect::<Vec<_>>(), [10, 13]);
        assert_eq!(read[&10], Votes { crash: 2, works: 1, ..Votes::default() });
        assert!(read[&10].warns());
        assert!(!read[&13].warns(), "one is not enough");
        assert!(!Votes { crash: 2, works: 2, ..Votes::default() }.warns(), "as many say that it works");
        assert!(votes(&json!([])).is_empty());
    }
}
