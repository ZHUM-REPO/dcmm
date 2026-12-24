//! Finding the GameBanana page of a mod that was added from a file.
//!
//! GameBanana cannot be asked "which submission is this file?", so the page
//! is found in two steps:
//!
//! 1. *Suggest*: search words are derived from the file's name and the hero
//!    its contents belong to ([`search_terms`]); the user picks a candidate
//!    from the results, or pastes the page's address.
//! 2. *Confirm*: the candidate's downloads are fetched and what is packed
//!    inside them is compared with the local files ([`compare`]). Every packed
//!    file has a checksum in the VPK's own directory, so two VPKs with the same
//!    contents are recognised whatever they are called.
//!
//! Nothing here touches the network; the desktop shell does the downloading.

use crate::archive::{self, Limits};
use crate::conflicts::IndexEntry;
use crate::error::Result;
use crate::manager::stage_units;
use crate::updates::{normalized_name, RemoteFile};
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

/// At most this many downloads of one submission are fetched for a comparison.
pub(crate) const MAX_COMPARE_FILES: usize = 6;
/// A single download larger than this is not fetched for a comparison.
pub const MAX_COMPARE_FILE_BYTES: u64 = 768 * 1024 * 1024;
/// All downloads of one comparison together stay below this.
pub(crate) const MAX_COMPARE_TOTAL_BYTES: u64 = 1536 * 1024 * 1024;

/// What is packed in one VPK of a download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteUnit {
    /// Path of the VPK inside the download, e.g. `Red/pak01_dir.vpk`.
    pub label: String,
    pub entries: Vec<IndexEntry>,
}

/// Reads what the VPKs of a downloaded archive (or bare `.vpk`) contain.
/// `tmp` is used for the extracted files; the caller removes it.
pub fn read_units(source: &Path, tmp: &Path) -> Result<Vec<RemoteUnit>> {
    let extracted = archive::extract_vpks(source, tmp, Limits::default())?;
    let staged = stage_units(extracted, source)?;
    Ok(staged
        .into_iter()
        .map(|unit| RemoteUnit {
            label: unit.label,
            entries: unit.entries,
        })
        .collect())
}

/// How a local mod relates to one download.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Verdict {
    /// Hardly any packed file in common.
    Different,
    /// The same game files are replaced, but with other contents: another mod
    /// for the same thing, or a heavily changed version.
    SamePaths,
    /// At least half of the packed files are identical: another version of
    /// the same mod.
    MostlySame,
    /// Every local VPK has an identical VPK in the download.
    Identical,
}

/// The numbers behind a [`Verdict`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub verdict: Verdict,
    /// Packed files in the local mod.
    pub local_files: u32,
    /// Of those, how many exist in the download with the same contents.
    pub same_files: u32,
    /// Of those, how many exist in the download under the same path.
    pub shared_paths: u32,
    /// The VPK in the download that fits best.
    pub matched_unit: Option<String>,
}

impl Comparison {
    fn nothing(local_files: u32) -> Comparison {
        Comparison {
            verdict: Verdict::Different,
            local_files,
            same_files: 0,
            shared_paths: 0,
            matched_unit: None,
        }
    }

    /// Orders comparisons from worst to best.
    pub fn score(&self) -> (Verdict, u32, u32) {
        (self.verdict, self.same_files, self.shared_paths)
    }
}

/// `(same contents, same path)` counts of `local` against `remote`.
fn overlap(local: &[IndexEntry], remote: &HashMap<&str, (u32, u64)>) -> (u32, u32) {
    let mut same = 0;
    let mut shared = 0;
    for IndexEntry(path, crc, size) in local {
        if let Some((remote_crc, remote_size)) = remote.get(path.as_str()) {
            shared += 1;
            if remote_crc == crc && remote_size == size {
                same += 1;
            }
        }
    }
    (same, shared)
}

/// Compares the VPKs of a local mod with the VPKs of one download.
///
/// Each local VPK is paired with the VPK of the download it has most in
/// common with. A download that ships several variants is therefore still
/// "identical" when the local mod is one of them.
pub fn compare(local_units: &[Vec<IndexEntry>], remote_units: &[RemoteUnit]) -> Comparison {
    let local_files: u32 = local_units.iter().map(|u| u.len() as u32).sum();
    if local_files == 0 || remote_units.is_empty() {
        return Comparison::nothing(local_files);
    }
    let remote_maps: Vec<HashMap<&str, (u32, u64)>> = remote_units
        .iter()
        .map(|unit| {
            unit.entries
                .iter()
                .map(|IndexEntry(path, crc, size)| (path.as_str(), (*crc, *size)))
                .collect()
        })
        .collect();

    let mut same_files = 0;
    let mut shared_paths = 0;
    let mut all_identical = true;
    let mut best_unit: Option<(u32, u32, &str)> = None;
    for local in local_units {
        let mut best: Option<(u32, u32, usize)> = None;
        for (index, remote) in remote_maps.iter().enumerate() {
            let (same, shared) = overlap(local, remote);
            if best.is_none_or(|(best_same, best_shared, _)| (same, shared) > (best_same, best_shared)) {
                best = Some((same, shared, index));
            }
        }
        let Some((same, shared, index)) = best else {
            all_identical = false;
            continue;
        };
        same_files += same;
        shared_paths += shared;
        // Identical: every local file is there with the same contents, and
        // the download's VPK has nothing beyond them.
        let identical = same as usize == local.len() && remote_maps[index].len() == local.len();
        all_identical &= identical;
        let label = remote_units[index].label.as_str();
        if best_unit.is_none_or(|(best_same, best_shared, _)| (same, shared) > (best_same, best_shared)) {
            best_unit = Some((same, shared, label));
        }
    }

    let verdict = if all_identical {
        Verdict::Identical
    } else if same_files * 2 >= local_files {
        Verdict::MostlySame
    } else if shared_paths * 2 >= local_files {
        Verdict::SamePaths
    } else {
        Verdict::Different
    };
    Comparison {
        verdict,
        local_files,
        same_files,
        shared_paths,
        matched_unit: best_unit
            .filter(|(same, shared, _)| *same > 0 || *shared > 0)
            .map(|(_, _, label)| label.to_string()),
    }
}

/// Words that say nothing about which mod a file is.
const NOISE: [&str; 22] = [
    "pak", "dir", "vpk", "zip", "rar", "mod", "mods", "deadlock", "addon", "addons", "final", "fixed", "fix",
    "new", "copy", "update", "updated", "latest", "version", "the", "for", "and",
];

fn is_noise(token: &str) -> bool {
    NOISE.contains(&token)
        || token.chars().all(|c| c.is_ascii_digit())
        // pak01, pak88, v2, v10
        || (token.starts_with("pak") && token[3..].chars().all(|c| c.is_ascii_digit()))
        || (token.starts_with('v') && token.len() > 1 && token[1..].chars().all(|c| c.is_ascii_digit()))
}

/// Turns a file or mod name into search words: `Cool_Haze-Skin_v2_dir.vpk`
/// becomes `cool haze skin`. Returns `None` when nothing telling is left
/// (`pak01_dir.vpk`).
pub(crate) fn search_words(name: &str) -> Option<String> {
    let lower = name.to_lowercase();
    let stem = lower.rsplit(['/', '\\']).next().unwrap_or(&lower);
    // camelCase and letters followed by digits are left as they are; the
    // usual separators are enough for file names.
    let words: Vec<&str> = stem
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty() && !is_noise(token))
        .collect();
    let letters: usize = words.iter().map(|w| w.chars().filter(|c| c.is_alphabetic()).count()).sum();
    if words.is_empty() || letters < 3 {
        return None;
    }
    Some(words.join(" "))
}

/// Search texts to try for a mod, most specific first, without repeats.
///
/// * the mod's name and the names of its files, cleaned up;
/// * the hero its contents belong to, as a last resort.
pub fn search_terms(name: &str, file_names: &[String], hero: Option<&str>) -> Vec<String> {
    let mut terms: Vec<String> = Vec::new();
    let mut add = |term: Option<String>| {
        if let Some(term) = term {
            if !terms.iter().any(|t| t == &term) {
                terms.push(term);
            }
        }
    };
    add(search_words(name));
    for file in file_names {
        add(search_words(file));
    }
    let hero = hero.map(str::trim).filter(|h| !h.is_empty());
    // A name that already contains the hero needs no second, broader search
    // in front of it; the hero alone still goes last.
    add(hero.map(str::to_lowercase));
    terms.truncate(4);
    terms
}

/// Why a download is left out of a comparison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Skip {
    /// Larger than [`MAX_COMPARE_FILE_BYTES`].
    TooLarge,
    /// The comparison already reached its file or size limit.
    Limit,
}

/// Which downloads of a submission to fetch for a comparison, in order.
#[derive(Debug, Default)]
pub struct ComparePlan<'a> {
    pub fetch: Vec<&'a RemoteFile>,
    pub skipped: Vec<(&'a RemoteFile, Skip)>,
}

/// Plans a comparison: downloads whose name resembles a local file first,
/// then the other current ones (newest first), then replaced ones (an older
/// local copy may be identical to one of those).
pub fn plan_compare<'a>(files: &'a [RemoteFile], local_names: &[String]) -> ComparePlan<'a> {
    let wanted: Vec<String> = local_names
        .iter()
        .map(|n| normalized_name(n))
        .filter(|n| !n.is_empty())
        .collect();
    let resembles = |file: &RemoteFile| {
        let name = normalized_name(&file.name);
        // Short names would be "contained" in almost anything.
        let long_enough = |a: &str, b: &str| a.len() >= 4 && b.len() >= 4;
        !name.is_empty()
            && wanted.iter().any(|w| {
                w == &name || (long_enough(w, &name) && (name.contains(w.as_str()) || w.contains(name.as_str())))
            })
    };
    let mut ordered: Vec<&RemoteFile> = files.iter().collect();
    ordered.sort_by_key(|f| (f.archived, !resembles(f), std::cmp::Reverse(f.date_added)));

    let mut plan = ComparePlan::default();
    let mut total = 0u64;
    for file in ordered {
        if file.size > MAX_COMPARE_FILE_BYTES {
            plan.skipped.push((file, Skip::TooLarge));
        } else if plan.fetch.len() >= MAX_COMPARE_FILES || total + file.size > MAX_COMPARE_TOTAL_BYTES {
            plan.skipped.push((file, Skip::Limit));
        } else {
            total += file.size;
            plan.fetch.push(file);
        }
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, crc: u32) -> IndexEntry {
        IndexEntry(path.to_string(), crc, 100)
    }

    fn unit(label: &str, entries: &[(&str, u32)]) -> RemoteUnit {
        RemoteUnit {
            label: label.into(),
            entries: entries.iter().map(|(p, c)| entry(p, *c)).collect(),
        }
    }

    fn local(entries: &[(&str, u32)]) -> Vec<IndexEntry> {
        entries.iter().map(|(p, c)| entry(p, *c)).collect()
    }

    const SKIN: [(&str, u32); 4] = [
        ("models/heroes/haze/haze.vmdl_c", 1),
        ("materials/haze/body.vmat_c", 2),
        ("materials/haze/body_color.vtex_c", 3),
        ("materials/haze/hair.vtex_c", 4),
    ];

    #[test]
    fn the_same_contents_are_identical_whatever_the_file_is_called() {
        let result = compare(&[local(&SKIN)], &[unit("some/other name_dir.vpk", &SKIN)]);
        assert_eq!(result.verdict, Verdict::Identical);
        assert_eq!((result.local_files, result.same_files, result.shared_paths), (4, 4, 4));
        assert_eq!(result.matched_unit.as_deref(), Some("some/other name_dir.vpk"));
    }

    #[test]
    fn one_variant_of_a_download_with_several_is_identical() {
        let mut blue = SKIN;
        blue[2].1 = 30;
        let result = compare(&[local(&blue)], &[unit("red_dir.vpk", &SKIN), unit("blue_dir.vpk", &blue)]);
        assert_eq!(result.verdict, Verdict::Identical);
        assert_eq!(result.matched_unit.as_deref(), Some("blue_dir.vpk"));
    }

    #[test]
    fn a_download_with_extra_files_is_not_identical() {
        let mut more = SKIN.to_vec();
        more.push(("sounds/haze/laugh.vsnd_c", 9));
        let result = compare(&[local(&SKIN)], &[unit("pak_dir.vpk", &more)]);
        assert_eq!(result.verdict, Verdict::MostlySame, "the local copy lacks a file: another version");
        assert_eq!(result.same_files, 4);
    }

    #[test]
    fn mostly_identical_files_mean_another_version() {
        let mut newer = SKIN;
        newer[3].1 = 40;
        let result = compare(&[local(&SKIN)], &[unit("pak_dir.vpk", &newer)]);
        assert_eq!(result.verdict, Verdict::MostlySame);
        assert_eq!((result.same_files, result.shared_paths), (3, 4));
    }

    #[test]
    fn the_same_paths_with_other_contents_are_not_the_same_mod() {
        let other: Vec<(&str, u32)> = SKIN.iter().map(|(p, c)| (*p, c + 100)).collect();
        let result = compare(&[local(&SKIN)], &[unit("pak_dir.vpk", &other)]);
        assert_eq!(result.verdict, Verdict::SamePaths);
        assert_eq!((result.same_files, result.shared_paths), (0, 4));
    }

    #[test]
    fn a_checksum_match_with_another_size_does_not_count() {
        let mut remote = unit("pak_dir.vpk", &SKIN);
        for entry in &mut remote.entries {
            entry.2 = 999;
        }
        let result = compare(&[local(&SKIN)], &[remote]);
        assert_eq!(result.verdict, Verdict::SamePaths);
    }

    #[test]
    fn unrelated_files_are_different() {
        let other = [("sounds/abrams/a.vsnd_c", 1), ("sounds/abrams/b.vsnd_c", 2)];
        let result = compare(&[local(&SKIN)], &[unit("pak_dir.vpk", &other)]);
        assert_eq!(result.verdict, Verdict::Different);
        assert_eq!(result.matched_unit, None);
        assert_eq!(compare(&[], &[unit("a", &SKIN)]).verdict, Verdict::Different);
        assert_eq!(compare(&[local(&SKIN)], &[]).verdict, Verdict::Different);
    }

    #[test]
    fn every_local_vpk_must_be_found_for_identical() {
        let sounds = [("sounds/haze/a.vsnd_c", 7), ("sounds/haze/b.vsnd_c", 8)];
        // Both local VPKs are in the download.
        let both = compare(
            &[local(&SKIN), local(&sounds)],
            &[unit("skin_dir.vpk", &SKIN), unit("sounds_dir.vpk", &sounds)],
        );
        assert_eq!(both.verdict, Verdict::Identical);
        assert_eq!(both.local_files, 6);
        // Only one of them is.
        let one = compare(&[local(&SKIN), local(&sounds)], &[unit("skin_dir.vpk", &SKIN)]);
        assert_eq!(one.verdict, Verdict::MostlySame);
        assert_eq!(one.same_files, 4);
    }

    #[test]
    fn verdicts_order_from_worst_to_best() {
        assert!(Verdict::Identical > Verdict::MostlySame);
        assert!(Verdict::MostlySame > Verdict::SamePaths);
        assert!(Verdict::SamePaths > Verdict::Different);
    }

    #[test]
    fn file_names_become_search_words() {
        assert_eq!(search_words("Cool_Haze-Skin_v2_dir.vpk").as_deref(), Some("cool haze skin"));
        assert_eq!(search_words("C:\\mods\\Abrams Hellboy.vpk").as_deref(), Some("abrams hellboy"));
        assert_eq!(search_words("variants/Red/miku_infernus_final_3.vpk").as_deref(), Some("miku infernus"));
        assert_eq!(search_words("pak01_dir.vpk"), None);
        assert_eq!(search_words("pak88_dir"), None);
        assert_eq!(search_words("v2.zip"), None);
        assert_eq!(search_words("a1"), None, "too little to search for");
        assert_eq!(search_words(""), None);
    }

    #[test]
    fn search_terms_go_from_specific_to_broad_without_repeats() {
        let terms = search_terms(
            "haze_miku_dir",
            &["haze_miku_dir.vpk".into(), "extras/haze_miku_sounds_dir.vpk".into()],
            Some("Haze"),
        );
        assert_eq!(terms, vec!["haze miku", "haze miku sounds", "haze"]);
        // Nothing telling in the names: the hero is all there is.
        assert_eq!(search_terms("pak03_dir", &["pak03_dir.vpk".into()], Some("Lady Geist")), vec!["lady geist"]);
        assert!(search_terms("pak03_dir", &["pak03_dir.vpk".into()], None).is_empty());
    }

    fn remote(id: u64, name: &str, size: u64, added: i64, archived: bool) -> RemoteFile {
        RemoteFile {
            id,
            name: name.into(),
            size,
            date_added: added,
            archived,
            ..RemoteFile::default()
        }
    }

    #[test]
    fn a_comparison_starts_with_the_download_that_resembles_the_local_file() {
        let files = vec![
            remote(1, "other_pack_1a2b3.zip", 10, 300, false),
            remote(2, "haze_miku_9f8e7.zip", 10, 100, false),
            remote(3, "haze_miku_old_0a0a0.zip", 10, 50, true),
            remote(4, "newest_thing.zip", 10, 400, false),
        ];
        let plan = plan_compare(&files, &["Haze_Miku_dir.vpk".to_string()]);
        let order: Vec<u64> = plan.fetch.iter().map(|f| f.id).collect();
        // resembling and current, other current ones newest first, replaced ones last
        assert_eq!(order, vec![2, 4, 1, 3]);
        assert!(plan.skipped.is_empty());
    }

    #[test]
    fn a_comparison_stays_within_its_limits() {
        let mut files: Vec<RemoteFile> = (1..=8).map(|n| remote(n, &format!("f{n}.zip"), 10, n as i64, false)).collect();
        files.push(remote(9, "huge.zip", MAX_COMPARE_FILE_BYTES + 1, 100, false));
        let plan = plan_compare(&files, &[]);
        assert_eq!(plan.fetch.len(), MAX_COMPARE_FILES);
        assert!(plan.skipped.iter().any(|(f, why)| f.id == 9 && *why == Skip::TooLarge));
        assert_eq!(plan.skipped.iter().filter(|(_, why)| *why == Skip::Limit).count(), 2);

        // The total size is limited as well.
        let big = MAX_COMPARE_TOTAL_BYTES / 2 - 1;
        let files = vec![
            remote(1, "a.zip", big, 3, false),
            remote(2, "b.zip", big, 2, false),
            remote(3, "c.zip", big, 1, false),
        ];
        let plan = plan_compare(&files, &[]);
        assert_eq!(plan.fetch.iter().map(|f| f.id).collect::<Vec<_>>(), vec![1, 2]);
        assert_eq!(plan.skipped.len(), 1);
    }
}
