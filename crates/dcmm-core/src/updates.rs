//! Deciding whether a newer file exists on GameBanana for an installed mod.

use crate::gamebanana::Scan;
use serde::{Deserialize, Serialize};

/// A downloadable file of a GameBanana submission.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RemoteFile {
    pub id: u64,
    pub name: String,
    pub size: u64,
    /// Upload time (Unix seconds).
    pub date_added: i64,
    pub download_url: String,
    pub downloads: u64,
    pub description: Option<String>,
    pub md5: Option<String>,
    /// The author replaced this file with a newer upload.
    pub archived: bool,
    /// What GameBanana's scan says about it.
    pub scan: Scan,
}

/// Reduces a file name to what identifies "the same download" across
/// versions: `Cool_Skin_v2_3f2a1.zip` and `cool-skin-v3_9b7c2.zip` both
/// become `coolskin`.
pub fn normalized_name(file_name: &str) -> String {
    let lower = file_name.trim().to_lowercase();
    let stem = ["zip", "7z", "rar", "vpk"]
        .iter()
        .find_map(|ext| lower.strip_suffix(&format!(".{ext}")))
        .unwrap_or(&lower);

    let mut tokens: Vec<&str> = stem
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();

    // GameBanana appends a short random suffix to uploaded file names.
    if tokens.len() > 1 {
        if let Some(last) = tokens.last() {
            let hexish = last.len() == 5
                && last.chars().all(|c| c.is_ascii_hexdigit())
                && last.chars().any(|c| c.is_ascii_digit());
            if hexish {
                tokens.pop();
            }
        }
    }

    let is_version = |t: &str| {
        t.chars().all(|c| c.is_ascii_digit())
            || (t.starts_with('v')
                && t.len() > 1
                && t[1..].chars().all(|c| c.is_ascii_digit()))
            || matches!(
                t,
                "final" | "fix" | "fixed" | "hotfix" | "update" | "updated" | "new" | "latest"
            )
    };
    let kept: Vec<&str> = tokens.iter().copied().filter(|t| !is_version(t)).collect();
    // A name made only of version tokens ("v2.zip") still needs an identity.
    let chosen = if kept.is_empty() { tokens } else { kept };
    chosen.concat()
}

/// Picks the file an installed download should be updated to, if any.
///
/// * A newer live file with the same normalised name is an update.
/// * If the installed file is still offered and nothing newer shares its
///   name, it is up to date (other files are separate downloads).
/// * If the installed file was archived or removed, the newest live file that
///   is newer than it is the update.
/// * A file GameBanana has not finished scanning is no update yet, and one
///   its virus scan objected to never is.
pub fn pick_update<'a>(
    installed_file_id: u64,
    installed_name: &str,
    installed_added: i64,
    files: &'a [RemoteFile],
) -> Option<&'a RemoteFile> {
    let live: Vec<&RemoteFile> = files.iter().filter(|f| !f.archived).collect();
    let wanted = normalized_name(installed_name);

    let same_name_newer = live
        .iter()
        .copied()
        .filter(|f| {
            f.id != installed_file_id
                && f.date_added > installed_added
                && f.scan.may_be_offered()
                && normalized_name(&f.name) == wanted
        })
        .max_by_key(|f| f.date_added);
    if same_name_newer.is_some() {
        return same_name_newer;
    }

    if live.iter().any(|f| f.id == installed_file_id) {
        return None;
    }

    live.into_iter()
        .filter(|f| f.date_added > installed_added && f.scan.may_be_offered())
        .max_by_key(|f| f.date_added)
}

/// Picks updates for the files a mod holds from one page: `installed` is
/// `(file id, file name, upload time)` per file, and the result is in the
/// same order. Each file is judged like a single download
/// ([`pick_update`]), except that a file the mod already holds is never an
/// update for another one (nor is anything, for a file whose newer upload
/// the mod holds too), and one upload is offered for one file only.
pub fn pick_updates<'a>(installed: &[(u64, &str, i64)], files: &'a [RemoteFile]) -> Vec<Option<&'a RemoteFile>> {
    let held: Vec<u64> = installed.iter().map(|f| f.0).filter(|id| *id != 0).collect();
    let mut offered: Vec<u64> = Vec::new();
    installed
        .iter()
        .map(|(id, name, added)| {
            // A newer upload of this download that the mod holds as well
            // has taken its place: there is nothing to update to.
            let wanted = normalized_name(name);
            if installed.iter().any(|(other, other_name, other_added)| other != id && other_added > added && normalized_name(other_name) == wanted) {
                return None;
            }
            let others: Vec<RemoteFile> = files.iter().filter(|f| f.id == *id || !held.contains(&f.id)).cloned().collect();
            let pick = pick_update(*id, name, *added, &others).map(|f| f.id)?;
            if offered.contains(&pick) {
                return None;
            }
            offered.push(pick);
            files.iter().find(|f| f.id == pick)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(id: u64, name: &str, added: i64, archived: bool) -> RemoteFile {
        RemoteFile {
            id,
            name: name.into(),
            date_added: added,
            archived,
            ..RemoteFile::default()
        }
    }

    #[test]
    fn names_are_normalised_across_versions() {
        assert_eq!(normalized_name("Cool_Skin_v2_3f2a1.zip"), "coolskin");
        assert_eq!(normalized_name("cool-skin-v3_9b7c2.zip"), "coolskin");
        assert_eq!(normalized_name("cool skin (final).7z"), "coolskin");
        assert_eq!(normalized_name("pak01_dir.vpk"), "pak01dir");
        assert_eq!(normalized_name("v2.zip"), "v2");
        assert_ne!(normalized_name("skin_red.zip"), normalized_name("skin_blue.zip"));
        // "faded" is five hex letters but has no digit, so it is kept.
        assert_eq!(normalized_name("skin_faded.zip"), "skinfaded");
    }

    #[test]
    fn each_file_of_a_mod_gets_its_own_update() {
        let files = [
            file(1, "skin_classic_a1b2c.zip", 100, true),
            file(2, "skin_winter_d4e5f.zip", 100, false),
            file(3, "skin_classic_v2_0a1b2.zip", 200, false),
            file(4, "skin_sounds_9z9z9.zip", 150, false),
        ];
        let ids = |picked: Vec<Option<&RemoteFile>>| picked.into_iter().map(|f| f.map(|f| f.id)).collect::<Vec<_>>();
        // Classic has a newer upload; winter is current; sounds is not held.
        let held = [(1, "skin_classic_a1b2c.zip", 100), (2, "skin_winter_d4e5f.zip", 100)];
        assert_eq!(ids(pick_updates(&held, &files)), [Some(3), None]);
        // A file the mod already holds is never offered as another's update.
        let both = [(1, "skin_classic_a1b2c.zip", 100), (3, "skin_classic_v2_0a1b2.zip", 200)];
        assert_eq!(ids(pick_updates(&both, &files)), [None, None]);
        // Two files that are both gone from the page: the newest upload is
        // offered once, not for each of them.
        let gone = [(8, "old_one.zip", 10), (9, "old_two.zip", 20)];
        assert_eq!(ids(pick_updates(&gone, &files)), [Some(3), None]);
        // A single file is judged as before.
        assert_eq!(ids(pick_updates(&[(2, "skin_winter_d4e5f.zip", 100)], &files)), [None]);
        assert!(pick_updates(&[], &files).is_empty());
    }

    #[test]
    fn up_to_date_when_installed_file_is_still_the_newest() {
        let files = [file(1, "skin_a1b2c.zip", 100, false)];
        assert_eq!(pick_update(1, "skin_a1b2c.zip", 100, &files), None);
    }

    #[test]
    fn newer_file_with_same_name_is_an_update_even_if_old_one_is_still_listed() {
        let files = [
            file(1, "skin_v1_a1b2c.zip", 100, false),
            file(2, "skin_v2_d4e5f.zip", 200, false),
        ];
        assert_eq!(pick_update(1, "skin_v1_a1b2c.zip", 100, &files).unwrap().id, 2);
    }

    #[test]
    fn other_downloads_of_the_same_submission_are_not_updates() {
        let files = [
            file(1, "skin_red.zip", 100, false),
            file(2, "skin_blue.zip", 200, false),
            file(3, "voice_pack.zip", 300, false),
        ];
        assert_eq!(pick_update(1, "skin_red.zip", 100, &files), None);
    }

    #[test]
    fn archived_or_removed_file_updates_to_the_newest_live_one() {
        let files = [
            file(1, "old.zip", 100, true),
            file(2, "remake.zip", 200, false),
            file(3, "remake_hotfix.zip", 300, false),
        ];
        assert_eq!(pick_update(1, "old.zip", 100, &files).unwrap().id, 3);
        // Installed file no longer listed at all.
        assert_eq!(pick_update(9, "gone.zip", 150, &files).unwrap().id, 3);
        // Nothing newer than what is installed.
        assert_eq!(pick_update(9, "gone.zip", 999, &files), None);
    }

    #[test]
    fn what_the_scan_has_not_passed_is_no_update() {
        use crate::gamebanana::ScanState::*;
        for (state, offered) in [(Clean, true), (Unscanned, true), (Waiting, false), (Found, false)] {
            let mut newer = file(2, "skin_v2.zip", 200, false);
            newer.scan.state = state;
            // Also when the installed one is not offered any more.
            for archived in [false, true] {
                let files = [file(1, "skin_v1.zip", 100, archived), newer.clone()];
                assert_eq!(pick_update(1, "skin_v1.zip", 100, &files).is_some(), offered, "{state:?} {archived}");
            }
        }
    }

    #[test]
    fn archived_candidates_are_ignored() {
        let files = [
            file(1, "skin.zip", 100, false),
            file(2, "skin.zip", 200, true),
        ];
        assert_eq!(pick_update(1, "skin.zip", 100, &files), None);
        assert_eq!(pick_update(1, "skin.zip", 100, &[]), None);
    }
}
