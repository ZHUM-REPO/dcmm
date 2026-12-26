//! What GameBanana's scan says about a file, looked up right before DCMM
//! fetches it. Nothing its virus scan objected to is downloaded, and nothing
//! that was not scanned unless somebody was told and wants it all the same.
//! The same answer says which other mods the submission needs.

use crate::error::CmdError;
use crate::state::AppState;
use dcmm_core::gamebanana::{self, Scan, ScanState};
use dcmm_core::model::NeededMod;
use std::time::Duration;

/// How long an answer counts: a file can be waiting for its scan.
const FRESH: Duration = Duration::from_secs(60);

/// What GameBanana says about a file before it is fetched.
pub struct Looked {
    pub scan: Scan,
    /// Other mods that are needed with it; `None`: that could not be found out.
    pub requires: Option<Vec<NeededMod>>,
}

/// The result for one file as GameBanana has it now.
pub async fn of_file(state: &AppState, model: &str, item: u64, file: u64) -> Looked {
    let answer = match gamebanana::files_url(model, item) {
        Ok(url) => state.http.json(&url, FRESH).await,
        Err(e) => Err(CmdError::from(e)),
    };
    match answer {
        Ok(json) => {
            let files = gamebanana::parse_files(&json);
            let scan = files.into_iter().find(|f| f.id == file).map_or_else(|| Scan::unscanned("GameBanana does not list this file any more"), |f| f.scan);
            Looked { scan, requires: Some(gamebanana::needed_mods(&gamebanana::parse_requirements(&json))) }
        }
        Err(e) => Looked { scan: Scan::unscanned(format!("The result could not be looked up: {}", e.message)), requires: None },
    }
}

/// Why this file is not fetched; `None`: nothing speaks against it.
/// `anyway`: somebody knows that it was not scanned.
pub fn refusal(scan: &Scan, file_name: &str, anyway: bool) -> Option<String> {
    let note = scan.note.as_deref().unwrap_or_default().trim_end_matches('.');
    let why = match scan.state {
        ScanState::Clean => return None,
        ScanState::Found => return Some(format!("GameBanana's virus scan found something in \"{file_name}\" (\"{note}\"). DCMM does not download it.")),
        ScanState::Waiting => format!("GameBanana has not finished scanning \"{file_name}\". Try again in a few minutes, or download it anyway."),
        ScanState::Unscanned => format!("GameBanana's scan says nothing good or bad about \"{file_name}\": {note}. You can download it anyway."),
    };
    if anyway {
        log::warn!("\"{file_name}\" is fetched without a scan result, as wanted: {:?}, {note}", scan.state);
        return None;
    }
    Some(why)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_not_scanned_can_be_wanted_and_what_was_found_cannot() {
        let scan = |state, note: Option<&str>| Scan { state, note: note.map(String::from) };
        assert_eq!(refusal(&scan(ScanState::Clean, None), "a.zip", false), None);
        for (state, note) in [(ScanState::Waiting, None), (ScanState::Unscanned, Some("Archive extraction failed."))] {
            assert!(refusal(&scan(state, note), "a.zip", false).unwrap().contains("anyway"));
            assert_eq!(refusal(&scan(state, note), "a.zip", true), None);
        }
        for anyway in [false, true] {
            assert!(refusal(&scan(ScanState::Found, Some("infected")), "a.zip", anyway).unwrap().contains("(\"infected\"). DCMM does not"));
        }
    }
}
