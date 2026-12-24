//! Working out what a mod contains from the paths inside its VPKs:
//! which kind of mod it is and which hero it belongs to.

use crate::heromodels;
use crate::model::ModKind;
use std::collections::BTreeMap;

/// Internal hero codenames used in game file paths -> display names.
///
/// Deadlock stores hero assets under their development codenames
/// (`models/heroes_staging/inferno_v4/...` is Infernus). This built-in table is
/// only a fallback; the app extends it at runtime from the Deadlock API hero
/// list (`class_name` = `hero_<codename>`), so new heroes are picked up
/// without an app update.
const BUILTIN: &[(&str, &str)] = &[
    ("inferno", "Infernus"),
    ("gigawatt", "Seven"),
    ("hornet", "Vindicta"),
    ("ghost", "Lady Geist"),
    ("atlas", "Abrams"),
    ("wraith", "Wraith"),
    ("forge", "McGinnis"),
    ("chrono", "Paradox"),
    ("dynamo", "Dynamo"),
    ("kelvin", "Kelvin"),
    ("haze", "Haze"),
    ("astro", "Holliday"),
    ("bebop", "Bebop"),
    ("nano", "Calico"),
    ("orion", "Grey Talon"),
    ("krill", "Mo & Krill"),
    ("shiv", "Shiv"),
    ("tengu", "Ivy"),
    ("warden", "Warden"),
    ("yamato", "Yamato"),
    ("lash", "Lash"),
    ("viscous", "Viscous"),
    ("synth", "Pocket"),
    ("mirage", "Mirage"),
    ("viper", "Vyper"),
    ("magician", "Sinclair"),
    ("drifter", "Drifter"),
    ("doorman", "Doorman"),
    ("bookworm", "Paige"),
    ("punkgoat", "Billy"),
    ("vampirebat", "Mina"),
    ("frank", "Victor"),
    ("unicorn", "Celeste"),
    ("fencer", "Apollo"),
    ("necro", "Graves"),
    ("werewolf", "Silver"),
    ("priest", "Venator"),
    ("deadpack", "Deadman Danny"),
    ("familiar", "Rem"),
    ("ratking", "Rat King"),
    ("chessmaster", "Solomon"),
    ("artist", "Violet"),
    ("nurse", "Nurse Harrow"),
    ("baba", "Baba"),
];

/// Folder names that are directly followed by a hero codename.
const HERO_PARENTS: &[&str] = &["heroes_staging", "heroes_wip", "heroes"];

#[derive(Debug, Clone)]
pub struct HeroTable {
    by_code: BTreeMap<String, String>,
}

impl Default for HeroTable {
    fn default() -> Self {
        Self::builtin()
    }
}

impl HeroTable {
    pub fn builtin() -> Self {
        HeroTable {
            by_code: BUILTIN
                .iter()
                .map(|(c, n)| (c.to_string(), n.to_string()))
                .collect(),
        }
    }

    /// Adds or replaces entries. `class_name` may be `hero_inferno` or `inferno`.
    pub fn extend<I, A, B>(&mut self, heroes: I)
    where
        I: IntoIterator<Item = (A, B)>,
        A: AsRef<str>,
        B: AsRef<str>,
    {
        for (class_name, name) in heroes {
            let code = class_name
                .as_ref()
                .trim()
                .to_ascii_lowercase()
                .trim_start_matches("hero_")
                .to_string();
            let name = name.as_ref().trim();
            if !code.is_empty() && !name.is_empty() {
                self.by_code.insert(code, name.to_string());
            }
        }
    }

    /// `(codename, display name)` pairs, sorted by display name.
    pub fn entries(&self) -> Vec<(String, String)> {
        let mut entries: Vec<(String, String)> = self
            .by_code
            .iter()
            .map(|(code, name)| (code.clone(), name.clone()))
            .collect();
        entries.sort_by_key(|(_, name)| name.to_lowercase());
        entries.dedup_by(|a, b| a.1 == b.1);
        entries
    }

    /// The display name for a codename (`astro`), exactly this one.
    pub fn name(&self, code: &str) -> Option<&str> {
        self.by_code.get(code).map(String::as_str)
    }

    /// Display names, sorted and de-duplicated.
    pub fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.by_code.values().cloned().collect();
        names.sort_by_key(|n| n.to_lowercase());
        names.dedup();
        names
    }

    fn lookup(&self, segment: &str) -> Option<&str> {
        // Longest codename first so `vampirebat` wins over a shorter prefix.
        let mut best: Option<(&str, &str)> = None;
        for (code, name) in &self.by_code {
            let matches = segment == code
                || segment
                    .strip_prefix(code.as_str())
                    .and_then(|rest| rest.chars().next())
                    .is_some_and(|c| !c.is_ascii_alphabetic());
            if matches && best.is_none_or(|(b, _)| code.len() > b.len()) {
                best = Some((code, name));
            }
        }
        best.map(|(_, name)| name)
    }

    /// The hero whose models lie in a folder: `abrams`, `inferno_v4`.
    pub fn hero_in(&self, folder: &str) -> Option<String> {
        let known = HERO_PARENTS.iter().find_map(|parent| heromodels::hero_of_folder(parent, folder)).and_then(|code| self.name(code));
        known.or_else(|| self.lookup(folder)).map(str::to_string)
    }

    /// Guesses the hero a set of VPK paths belongs to. Returns `None` when no
    /// hero folder is referenced or the files are spread over several heroes.
    pub fn detect<'a>(&self, paths: impl IntoIterator<Item = &'a str>) -> Option<String> {
        let mut votes: BTreeMap<&str, u32> = BTreeMap::new();
        let mut total = 0u32;
        for path in paths {
            let mut segments = path.split('/').peekable();
            while let Some(segment) = segments.next() {
                if !HERO_PARENTS.contains(&segment) {
                    continue;
                }
                if let Some(next) = segments.peek() {
                    // Newer models lie in folders with a name of their own
                    // (`heroes_wip/abrams`; the codename is `atlas`).
                    let known = heromodels::hero_of_folder(segment, next).and_then(|code| self.name(code));
                    if let Some(name) = known.or_else(|| self.lookup(next)) {
                        *votes.entry(name).or_default() += 1;
                        total += 1;
                    }
                }
                break;
            }
        }
        let (name, count) = votes.into_iter().max_by_key(|(_, c)| *c)?;
        // A pack touching many heroes is not "a skin for hero X".
        (count * 10 >= total * 6).then(|| name.to_string())
    }
}

/// Comparison key for hero names coming from different sources
/// (`The Doorman` on the Deadlock API, `Doorman` on GameBanana).
pub fn hero_key(name: &str) -> String {
    let lower = name.trim().to_lowercase();
    let lower = lower.strip_prefix("the ").unwrap_or(&lower);
    lower.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Counts files per top-level folder (`models`, `sounds`, ...).
pub fn folder_counts<'a>(paths: impl IntoIterator<Item = &'a str>) -> BTreeMap<String, u32> {
    let mut counts = BTreeMap::new();
    for path in paths {
        let top = match path.split_once('/') {
            Some((top, _)) => top,
            None => "(root)",
        };
        *counts.entry(top.to_string()).or_insert(0) += 1;
    }
    counts
}

/// The kind of a mod with these files: [`classify`], but the files of a
/// hero's model make it a skin, however many pictures for the interface or
/// sounds come along.
pub fn kind_of<'a>(paths: impl IntoIterator<Item = &'a str>) -> ModKind {
    let mut of_a_hero = false;
    let folders = folder_counts(paths.into_iter().inspect(|path| {
        let mut parts = path.split('/');
        of_a_hero |= parts.next() == Some("models") && parts.next().is_some_and(|p| HERO_PARENTS.contains(&p));
    }));
    match classify(&folders) {
        ModKind::Map => ModKind::Map,
        _ if of_a_hero => ModKind::Skin,
        kind => kind,
    }
}

/// Classifies a mod from its per-folder file counts.
pub fn classify(folders: &BTreeMap<String, u32>) -> ModKind {
    let get = |names: &[&str]| -> u32 {
        names
            .iter()
            .map(|n| folders.get(*n).copied().unwrap_or(0))
            .sum()
    };
    let groups = [
        (ModKind::Map, get(&["maps"]) * 50), // a single map file defines the mod
        (ModKind::Skin, get(&["models", "materials"])),
        (ModKind::Sound, get(&["sounds", "soundevents"])),
        (ModKind::Hud, get(&["panorama", "resource"])),
        (ModKind::Effects, get(&["particles"])),
        (ModKind::Gameplay, get(&["scripts", "cfg"])),
    ];
    groups
        .into_iter()
        .filter(|(_, n)| *n > 0)
        .max_by_key(|(_, n)| *n)
        .map(|(kind, _)| kind)
        .unwrap_or(ModKind::Other)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_hero_from_model_paths() {
        let table = HeroTable::builtin();
        let paths = [
            "models/heroes_staging/inferno_v4/inferno.vmdl_c",
            "models/heroes_staging/inferno_v4/materials/body.vmat_c",
            "materials/models/heroes_staging/inferno_v4/body_color.vtex_c",
            "panorama/images/hud/icon.png",
        ];
        assert_eq!(table.detect(paths), Some("Infernus".to_string()));
        assert_eq!(
            table.detect(["models/heroes_wip/vampirebat/model.vmdl_c"]),
            Some("Mina".to_string())
        );
        assert_eq!(
            table.detect(["models/heroes/gigawatt2/a.vmdl_c"]),
            Some("Seven".to_string())
        );
    }

    #[test]
    fn the_folders_of_newer_and_former_models_are_known() {
        let table = HeroTable::builtin();
        for (path, hero) in [
            ("models/heroes_wip/abrams/abrams.vmdl_c", "Abrams"),
            ("models/heroes_wip/abrams/materials/coat_color.vtex_c", "Abrams"),
            ("models/heroes_staging/atlas_detective_v2/atlas_detective.vmdl_c", "Abrams"),
            ("models/heroes_wip/mcginnis/mcginnis.vmdl_c", "McGinnis"),
            ("models/heroes_staging/engineer/engineer.vmdl_c", "McGinnis"),
            ("models/heroes_staging/prof_dynamo/prof_dynamo.vmdl_c", "Dynamo"),
            ("models/heroes_wip/geist/geist.vmdl_c", "Lady Geist"),
            ("models/heroes_wip/ivy/ivy.vmdl_c", "Ivy"),
            ("models/heroes_wip/pocket/pocket.vmdl_c", "Pocket"),
        ] {
            assert_eq!(table.detect([path]).as_deref(), Some(hero), "{path}");
        }
        assert_eq!(table.detect(["models/heroes_wip/shared/weapon.vmdl_c"]), None);
    }

    #[test]
    fn a_heros_files_make_a_skin_whatever_comes_along() {
        let skin = ["models/heroes_staging/haze/haze.vmdl_c", "models/heroes_staging/haze/materials/a.vtex_c"];
        let pictures = ["panorama/images/heroes/haze_card_psd.vtex_c", "panorama/images/heroes/haze_sm_psd.vtex_c", "panorama/images/heroes/haze_mm_psd.vtex_c"];
        assert_eq!(kind_of(pictures), ModKind::Hud);
        assert_eq!(kind_of(skin.into_iter().chain(pictures)), ModKind::Skin);
        assert_eq!(kind_of(["maps/arena.vpk"].into_iter().chain(skin)), ModKind::Map);
        assert_eq!(kind_of(["models/props/crate.vmdl_c", "sounds/a.vsnd_c", "sounds/b.vsnd_c"]), ModKind::Sound, "a crate is no hero");
    }

    #[test]
    fn does_not_guess_for_packs_or_unknown_folders() {
        let table = HeroTable::builtin();
        assert_eq!(table.detect(["sounds/music/menu.vsnd_c"]), None);
        assert_eq!(table.detect(["models/heroes_staging/newhero/a.vmdl_c"]), None);
        // `hazel` must not match `haze`.
        assert_eq!(table.detect(["models/heroes_staging/hazel/a.vmdl_c"]), None);
        let pack = [
            "models/heroes_staging/inferno_v4/a.vmdl_c",
            "models/heroes_staging/haze/a.vmdl_c",
            "models/heroes_staging/bebop/a.vmdl_c",
        ];
        assert_eq!(table.detect(pack), None);
    }

    #[test]
    fn runtime_table_extends_and_overrides_builtin() {
        let mut table = HeroTable::builtin();
        table.extend([("hero_newhero", "Brand New"), ("hero_doorman", "The Doorman")]);
        assert_eq!(
            table.detect(["models/heroes_staging/newhero_v1/a.vmdl_c"]),
            Some("Brand New".to_string())
        );
        assert!(table.names().contains(&"The Doorman".to_string()));
        assert!(!table.names().contains(&"Doorman".to_string()));
    }

    #[test]
    fn hero_keys_match_across_sources() {
        assert_eq!(hero_key("The Doorman"), hero_key("Doorman"));
        assert_eq!(hero_key("Mo & Krill"), "mokrill");
        assert_eq!(hero_key(" Lady Geist "), "ladygeist");
    }

    #[test]
    fn classifies_by_dominant_folder() {
        let skin = folder_counts([
            "models/a.vmdl_c",
            "models/b.vmdl_c",
            "materials/c.vmat_c",
            "panorama/images/x.png",
        ]);
        assert_eq!(classify(&skin), ModKind::Skin);
        assert_eq!(classify(&folder_counts(["sounds/a.vsnd_c"])), ModKind::Sound);
        assert_eq!(
            classify(&folder_counts(["panorama/layout/hud.xml", "panorama/styles/a.css"])),
            ModKind::Hud
        );
        assert_eq!(
            classify(&folder_counts(["maps/custom.vpk", "materials/a.vmat_c", "materials/b.vmat_c"])),
            ModKind::Map
        );
        assert_eq!(classify(&folder_counts(["particles/a.vpcf_c"])), ModKind::Effects);
        assert_eq!(classify(&folder_counts(["scripts/heroes.vdata_c"])), ModKind::Gameplay);
        assert_eq!(classify(&folder_counts(["readme.txt"])), ModKind::Other);
        assert_eq!(classify(&BTreeMap::new()), ModKind::Other);
    }
}
