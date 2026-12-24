//! Which model each hero has, and which it had.
//!
//! The game's list of heroes names the model of each. When Valve makes a hero
//! anew, the new model usually gets a place of its own, and the game no longer
//! looks at the old one: Abrams was `heroes_staging/atlas_detective_v2` until
//! February 2025 and is `heroes_wip/abrams` since. A skin made for the former
//! model then changes a file that nobody reads, and does not show at all.
//!
//! Such a skin is recognized by its place, and the list in the installed game
//! says where the hero's model is now. The mod's model is put there, in DCMM's
//! own VPK ([`crate::health`]), and as it is from before the game's present
//! animations, it gets those ([`crate::revive`]).

use crate::kv3::Node;
use serde::{Deserialize, Serialize};

/// The game's list of heroes.
pub const LIST: &str = "scripts/heroes.vdata_c";

/// The hero's name in the game's files, and a place its model is or was at,
/// without `models/` and `.vmdl`. From all versions of the list since August
/// 2024. The present places are here as well, so that a skin for one of them
/// is recognized when that hero gets another model, too. Heroes that were not
/// finished yet had the model of another one; that is left out.
const PLACES: &[(&str, &str)] = &[
    ("artist", "heroes_wip/artist/artist"),
    ("astro", "heroes_staging/astro/astro"),
    ("atlas", "heroes_staging/atlas_detective_v2/atlas_detective"),
    ("atlas", "heroes_wip/abrams/abrams"),
    ("baba", "heroes_wip/baba/baba"),
    ("bebop", "heroes_staging/bebop/bebop"),
    ("bookworm", "heroes_wip/bookworm/bookworm"),
    ("chessmaster", "heroes_wip/chessmaster/chessmaster"),
    ("chrono", "heroes_staging/chrono/chrono"),
    ("deadpack", "heroes_wip/deadpack/deadpack"),
    ("doorman", "heroes_wip/doorman/doorman"),
    ("doorman", "heroes_wip/doorman_v2/doorman"),
    ("drifter", "heroes_wip/drifter/drifter"),
    ("dynamo", "heroes_staging/prof_dynamo/prof_dynamo"),
    ("dynamo", "heroes_wip/dynamo/dynamo"),
    ("familiar", "heroes_wip/familiar/familiar_wip"),
    ("fencer", "heroes_wip/fencer/fencer"),
    ("forge", "heroes_staging/engineer/engineer"),
    ("forge", "heroes_wip/mcginnis/mcginnis"),
    ("frank", "heroes_wip/frank/frank"),
    ("ghost", "heroes_staging/ghost/ghost"),
    ("ghost", "heroes_wip/geist/geist"),
    ("gigawatt", "heroes_staging/gigawatt_prisoner/gigawatt_prisoner"),
    ("haze", "heroes_staging/haze/haze"),
    ("hornet", "heroes_staging/hornet_v3/hornet"),
    ("inferno", "heroes_staging/inferno_v4/inferno"),
    ("inferno", "heroes_wip/inferno/inferno"),
    ("kelvin", "heroes_staging/kelvin_v2/kelvin"),
    ("krill", "heroes_staging/digger/digger"),
    ("lash", "heroes_staging/lash_v2/lash"),
    ("lash", "heroes_wip/lash/lash"),
    ("magician", "heroes_staging/magician/magician"),
    ("magician", "heroes_staging/magician_v2/magician"),
    ("mirage", "heroes_staging/mirage/mirage"),
    ("mirage", "heroes_staging/mirage/mirage_gen_man"),
    ("mirage", "heroes_staging/mirage_v2/mirage"),
    ("nano", "heroes_staging/nano/nano_v2/nano"),
    ("necro", "heroes_wip/necro/necro"),
    ("nurse", "heroes_wip/nurse/nurse"),
    ("orion", "heroes_staging/archer/archer"),
    ("priest", "heroes_wip/priest/priest"),
    ("punkgoat", "heroes_wip/punkgoat/punkgoat"),
    ("ratking", "heroes_wip/ratking/ratking"),
    ("shiv", "heroes_staging/shiv/shiv"),
    ("synth", "heroes_staging/synth/synth"),
    ("synth", "heroes_wip/pocket/pocket"),
    ("tengu", "heroes_staging/tengu/tengu_v2/tengu"),
    ("tengu", "heroes_wip/ivy/ivy"),
    ("unicorn", "heroes_wip/unicorn/unicorn"),
    ("vampirebat", "heroes_wip/vampirebat/vampirebat"),
    ("viper", "heroes_staging/viper/viper"),
    ("viscous", "heroes_staging/viscous/viscous"),
    ("warden", "heroes_staging/warden/warden"),
    ("werewolf", "heroes_wip/werewolf/werewolf"),
    ("wraith", "heroes_staging/wraith_gen_man/wraith_gen_man"),
    ("wraith", "heroes_wip/wraith/wraith"),
    ("yamato", "heroes_staging/yamato_v2/yamato"),
];

/// A model that a hero no longer has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Former {
    /// The hero's name in the game's files (`atlas`).
    pub hero: String,
    /// Where its present model is, as a path in a VPK.
    pub now: String,
}

/// The hero whose model is or was at a path in a VPK (`models/….vmdl_c`).
pub fn hero_of(path: &str) -> Option<&'static str> {
    let path = path.to_ascii_lowercase();
    let place = path.strip_prefix("models/")?.strip_suffix(".vmdl_c")?;
    PLACES.iter().find(|(_, p)| *p == place).map(|(hero, _)| *hero)
}

/// The hero whose model is or was in a folder: `heroes_wip`, `abrams`.
pub fn hero_of_folder(parent: &str, folder: &str) -> Option<&'static str> {
    PLACES
        .iter()
        .find(|(_, place)| {
            let mut parts = place.split('/');
            parts.next().is_some_and(|p| p.eq_ignore_ascii_case(parent)) && parts.next().is_some_and(|p| p.eq_ignore_ascii_case(folder))
        })
        .map(|(hero, _)| *hero)
}

/// The model of a hero in the list, as the game's files name it
/// (`models/….vmdl`).
pub fn model_of(list: &Node, hero: &str) -> Option<String> {
    let path = list.at(&format!("hero_{hero}")).at("m_strModelName").text().replace('\\', "/").to_ascii_lowercase();
    (path.starts_with("models/") && path.ends_with(".vmdl")).then_some(path)
}

/// Whether the model at `path` is one that its hero had before; `list` is
/// that of the installed game.
pub fn former(path: &str, list: &Node) -> Option<Former> {
    let hero = hero_of(path)?;
    let now = format!("{}_c", model_of(list, hero)?);
    (!now.eq_ignore_ascii_case(path)).then(|| Former { hero: hero.to_string(), now })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::heroes::HeroTable;
    use crate::preview::testing::heroes;
    use crate::tables;
    use std::collections::HashSet;

    #[test]
    fn a_former_model_is_told_from_the_present_one() {
        let list = tables::values(&heroes("atlas", "models\\heroes_wip\\Abrams\\abrams.vmdl")).unwrap();
        let old = "models/heroes_staging/atlas_detective_v2/atlas_detective.vmdl_c";
        assert_eq!(former(old, &list), Some(Former { hero: "atlas".into(), now: "models/heroes_wip/abrams/abrams.vmdl_c".into() }));
        assert_eq!(former("models/heroes_wip/abrams/abrams.vmdl_c", &list), None);
        // Another model of the hero's folder, another hero, and one the list does not have.
        for other in ["models/heroes_staging/atlas_detective_v2/book.vmdl_c", "models/heroes_staging/haze/haze.vmdl_c", "models/props/crate.vmdl_c", "atlas"] {
            assert_eq!(former(other, &list), None, "{other}");
        }
        // It is the hero's model still, or again.
        let list = tables::values(&heroes("atlas", &old[..old.len() - 2])).unwrap();
        assert_eq!(former(old, &list), None);
        assert_eq!(former("models/heroes_wip/abrams/abrams.vmdl_c", &list).unwrap().now, old);
        // A list that names no model.
        assert_eq!(former(old, &tables::values(&heroes("atlas", "")).unwrap()), None);
    }

    #[test]
    fn every_place_belongs_to_one_hero_with_a_name() {
        let (names, mut seen) = (HeroTable::builtin(), HashSet::new());
        for (hero, place) in PLACES {
            assert!(names.name(hero).is_some(), "{hero}");
            assert!(seen.insert(*place) && place.to_ascii_lowercase() == *place && place.starts_with("heroes_"), "{place}");
        }
        let listed: HashSet<&str> = PLACES.iter().map(|(hero, _)| *hero).collect();
        assert_eq!(listed.len(), names.entries().len());
    }
}
