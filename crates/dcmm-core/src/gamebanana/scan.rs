//! What GameBanana's own scan says about the files people upload.
//!
//! GameBanana looks into every upload twice: whether the archive can be read
//! and is what its name says, and what a virus scanner makes of it. Both
//! results come with the list of a mod's files (seen on 26 December 2026; all
//! of 804 files of Deadlock mods had "ok" and "clean").

use super::read::{flag, items, text, uint};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How far the scan of a file is, from good to bad.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScanState {
    /// Looked through, and nothing was found.
    Clean,
    /// GameBanana is not done with it yet.
    Waiting,
    /// It could not be scanned, or nobody says whether it was.
    #[default]
    Unscanned,
    /// The virus scanner objected.
    Found,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Scan {
    pub state: ScanState,
    /// Why it was not scanned, or what was found.
    pub note: Option<String>,
}

impl Scan {
    pub fn unscanned(why: impl Into<String>) -> Scan {
        Scan { state: ScanState::Unscanned, note: Some(why.into()) }
    }

    /// Whether the file can be an update: not before GameBanana is done with
    /// it, and not if something was found.
    pub fn may_be_offered(&self) -> bool {
        !matches!(self.state, ScanState::Waiting | ScanState::Found)
    }

    /// Reads the results that come with a file.
    pub(super) fn of(file: &Value) -> Scan {
        let word = |key| text(file, key).unwrap_or_default().to_lowercase();
        let (read, readable) = (word("_sAnalysisState"), word("_sAnalysisResult"));
        let (looked, verdict) = (word("_sAvState"), word("_sAvResult"));
        let silent = verdict.is_empty() || verdict == "unknown";
        if [&read, &readable, &looked, &verdict].iter().all(|w| w.is_empty()) {
            return Scan::unscanned("GameBanana does not say whether it was scanned");
        }
        // A word nobody has seen yet is no reason to call a file clean.
        if verdict == "infected" || looked == "done" && verdict != "clean" && !silent {
            return Scan { state: ScanState::Found, note: Some(verdict) };
        }
        if read == "done" && readable != "ok" {
            return Scan::unscanned(text(file, "_sAnalysisResultVerbose").unwrap_or(readable));
        }
        match (read.as_str(), looked.as_str()) {
            ("done" | "", "done") if !silent => Scan { state: ScanState::Clean, note: None },
            ("done" | "", "done" | "skipped") => Scan::unscanned("The virus scan came to no result"),
            _ => Scan { state: ScanState::Waiting, note: None },
        }
    }
}

/// What the store shows of a mod besides its list entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Facts {
    pub downloads: u64,
    /// The worst result among its files, without those that newer ones have
    /// replaced; `None` when it has no file.
    pub scan: Option<Scan>,
}

/// Parses the answer to [`super::facts_url`], by the mods' numbers.
pub fn parse_facts(v: &Value) -> Vec<(u64, Facts)> {
    items(v)
        .into_iter()
        .filter(|r| uint(r, "_idRow") > 0 && r.get("_nDownloadCount").is_some())
        .map(|r| {
            let files = r.get("_aFiles").map(items).unwrap_or_default();
            let scans = files.into_iter().filter(|f| !flag(f, "_bIsArchived")).map(Scan::of);
            (uint(r, "_idRow"), Facts { downloads: uint(r, "_nDownloadCount"), scan: scans.max_by_key(|s| s.state) })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn file(read: &str, readable: &str, looked: &str, verdict: &str) -> Value {
        json!({ "_idRow": 7, "_sAnalysisState": read, "_sAnalysisResult": readable, "_sAnalysisResultVerbose": "What was wrong", "_sAvState": looked, "_sAvResult": verdict })
    }

    #[test]
    fn a_scan_is_clean_only_when_both_looks_say_so() {
        use ScanState::*;
        for (read, readable, looked, verdict, state, note) in [
            ("done", "ok", "done", "clean", Clean, None),
            // The others GameBanana was seen to give.
            ("done", "ok", "done", "infected", Found, Some("infected")),
            ("done", "extraction_error", "pending", "unknown", Unscanned, Some("What was wrong")),
            ("done", "mime_mismatch", "skipped", "unknown", Unscanned, Some("What was wrong")),
            // What waits.
            ("done", "ok", "pending", "unknown", Waiting, None),
            ("pending", "", "pending", "", Waiting, None),
            ("pending", "", "done", "clean", Waiting, None),
            // Words nobody has seen, and none at all.
            ("done", "ok", "done", "suspicious", Found, Some("suspicious")),
            ("done", "ok", "done", "unknown", Unscanned, Some("The virus scan came to no result")),
            ("done", "ok", "skipped", "", Unscanned, Some("The virus scan came to no result")),
            ("", "", "", "", Unscanned, Some("GameBanana does not say whether it was scanned")),
        ] {
            let scan = Scan::of(&file(read, readable, looked, verdict));
            assert_eq!((scan.state, scan.note.as_deref()), (state, note), "{read} {readable} {looked} {verdict}");
            assert_eq!(scan.may_be_offered(), matches!(state, Clean | Unscanned));
        }
    }

    #[test]
    fn a_mod_is_as_good_as_its_worst_file() {
        let clean = file("done", "ok", "done", "clean");
        let old = { let mut f = file("done", "ok", "done", "infected"); f["_bIsArchived"] = json!(true); f };
        let facts = parse_facts(&json!([
            { "_idRow": 1, "_nDownloadCount": 5, "_aFiles": [clean, old] },
            { "_idRow": 2, "_nDownloadCount": 0, "_aFiles": [clean, file("done", "ok", "pending", "unknown")] },
            { "_idRow": 3, "_nDownloadCount": 9, "_aFiles": [file("done", "ok", "done", "infected"), clean] },
            { "_idRow": 4, "_nDownloadCount": 1 },
            { "_idRow": 5 },
            { "_nDownloadCount": 9 }
        ]));
        let states: Vec<_> = facts.iter().map(|(id, f)| (*id, f.downloads, f.scan.as_ref().map(|s| s.state))).collect();
        assert_eq!(states, [(1, 5, Some(ScanState::Clean)), (2, 0, Some(ScanState::Waiting)), (3, 9, Some(ScanState::Found)), (4, 1, None)]);
        assert!(parse_facts(&json!({ "_sErrorCode": "INPUT_ERRORS" })).is_empty());
    }
}
