//! The skin shuffle: for a hero, a set of skins of which another one is put
//! on at every "Launch modded". A group of mods can do the same with what is
//! in it (see [`crate::groups`]).
//!
//! Kept in `store/shuffle.json` by hero. The hero's own look can take turns with
//! the skins ([`OWN_LOOK`]). A shuffle needs two to choose from, mods that are
//! still installed with their files; with fewer everything stays as it is.
//! While a search for a broken mod is going on nothing is shuffled: its
//! rounds decide what is on.

use crate::error::{Error, Result};
use crate::heroes::hero_key;
use crate::manager::Manager;
use crate::model::InstalledMod;
use crate::util;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Stands among a hero's skins for the way Deadlock itself shows the hero.
pub const OWN_LOOK: &str = "own-look";

/// The skins that take part, by hero (see [`hero_key`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Shuffle {
    pub heroes: BTreeMap<String, Vec<String>>,
}

/// A mod the shuffle put on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pick {
    /// The hero, or the name of the group.
    pub of: String,
    pub mod_id: String,
    pub name: String,
}

impl Manager {
    fn shuffle_file(&self) -> std::path::PathBuf {
        self.paths.store_dir().join("shuffle.json")
    }

    /// The shuffles as saved. Mods that were removed since are left out.
    pub fn shuffle(&self) -> Shuffle {
        let mut saved: Shuffle = util::read_json(&self.shuffle_file())
            .unwrap_or_else(|e| {
                log::warn!("the saved skin shuffle could not be read: {e}");
                None
            })
            .unwrap_or_default();
        for mods in saved.heroes.values_mut() {
            mods.retain(|id| id == OWN_LOOK || self.mods.iter().any(|m| &m.id == id));
        }
        saved.heroes.retain(|_, mods| mods.len() >= 2);
        saved
    }

    /// Sets which skins of a hero take part. Fewer than two ends the shuffle
    /// for that hero.
    pub fn set_shuffle(&mut self, hero: &str, mods: Vec<String>) -> Result<Shuffle> {
        let key = hero_key(hero);
        let mut wanted: Vec<String> = Vec::new();
        for id in mods {
            if id != OWN_LOOK {
                let m = self.get_mod(&id)?;
                if !m.is_skin() || m.hero.as_deref().map(hero_key).as_deref() != Some(key.as_str()) {
                    return Err(Error::invalid(format!("\"{}\" is not a skin for {hero}", m.name)));
                }
            }
            if !wanted.contains(&id) {
                wanted.push(id);
            }
        }
        let mut shuffle = self.shuffle();
        if wanted.len() >= 2 {
            log::info!("skin shuffle for {hero}: {} skin(s)", wanted.len());
            shuffle.heroes.insert(key, wanted);
        } else if shuffle.heroes.remove(&key).is_some() {
            log::info!("skin shuffle for {hero}: off");
        }
        self.save_shuffle(shuffle)
    }

    fn save_shuffle(&self, shuffle: Shuffle) -> Result<Shuffle> {
        if shuffle.heroes.is_empty() {
            util::remove_file_if_exists(&self.shuffle_file())?;
        } else {
            util::write_json(&self.shuffle_file(), &shuffle)?;
        }
        Ok(shuffle)
    }

    /// Lets every hero's skins take turns, with their own look among them if
    /// that is wanted, or ends all shuffles. A hero with nothing to choose
    /// from has none.
    pub fn shuffle_all(&mut self, on: bool, own_look: bool) -> Result<Shuffle> {
        let mut shuffle = Shuffle::default();
        if on {
            for m in self.mods.iter().filter(|m| m.is_skin()) {
                let Some(key) = m.hero.as_deref().map(hero_key) else { continue };
                shuffle.heroes.entry(key).or_default().push(m.id.clone());
            }
            if own_look {
                shuffle.heroes.values_mut().for_each(|mods| mods.push(OWN_LOOK.into()));
            }
            shuffle.heroes.retain(|_, mods| mods.len() >= 2);
        }
        log::info!("skin shuffle: {} hero(es) take part{}", shuffle.heroes.len(), if own_look && on { ", with their own look" } else { "" });
        self.save_shuffle(shuffle)
    }

    /// One of these mods, but not the one that is on alone already. `None`:
    /// there are no two to choose from.
    fn another(&self, candidates: &[String], roll: &mut dyn FnMut(usize) -> usize) -> Option<String> {
        if candidates.len() < 2 {
            return None;
        }
        let profile = self.profiles.active();
        let mut on_now: Vec<&String> = candidates.iter().filter(|id| profile.is_enabled(id)).collect();
        if on_now.is_empty() {
            // Then it is the hero's own look.
            on_now.extend(candidates.iter().filter(|id| *id == OWN_LOOK));
        }
        let pool: Vec<&String> = match on_now.as_slice() {
            [only] => candidates.iter().filter(|id| id != only).collect(),
            _ => candidates.iter().collect(),
        };
        Some(pool[roll(pool.len()).min(pool.len() - 1)].clone())
    }

    /// The other skins of the hero this one is for; none for other mods.
    fn rivals(&self, chosen: &str) -> Vec<String> {
        let hero = |m: &InstalledMod| if m.is_skin() { m.hero.as_deref().map(hero_key) } else { None };
        let Some(key) = self.mods.iter().find(|m| m.id == chosen).and_then(hero) else { return Vec::new() };
        self.mods.iter().filter(|m| m.id != chosen && hero(m).as_ref() == Some(&key)).map(|m| m.id.clone()).collect()
    }

    /// Puts another skin on for every hero with a shuffle, and another mod of
    /// every group that wants one at random. `roll(n)` gives a number below
    /// `n`. Returns what was put on.
    pub fn shuffle_now(&mut self, roll: &mut dyn FnMut(usize) -> usize) -> Result<Vec<Pick>> {
        if self.search.is_some() {
            log::info!("skin shuffle: skipped, a search for a broken mod is going on");
            return Ok(Vec::new());
        }
        let missing = self.missing_files();
        let several = self.settings.several_skins;
        let heroes = self.shuffle().heroes;
        let by_hero: Vec<String> = heroes.values().flatten().cloned().collect();
        // Each with what it is for (nothing: the hero of its skins) and its
        // mods. A skin of a hero's own shuffle is left to that.
        let mut pools: Vec<(Option<String>, Vec<String>)> = heroes.into_values().map(|mods| (None, mods)).collect();
        for group in self.profiles.active().groups.iter().filter(|g| g.shuffle) {
            pools.push((Some(group.name.clone()), group.mods.iter().filter(|id| !by_hero.contains(id)).cloned().collect()));
        }
        let mut picks = Vec::new();
        for (group, mut candidates) in pools {
            candidates.retain(|id| !missing.contains(id));
            let Some(chosen) = self.another(&candidates, roll) else { continue };
            // The rest goes off, and so do the hero's other skins, unless
            // several skins per hero are allowed.
            let mut off = candidates;
            let skin = if chosen == OWN_LOOK { off.iter().find(|id| *id != OWN_LOOK).cloned() } else { Some(chosen.clone()) };
            let Some(skin) = skin else { continue };
            if !several {
                off.extend(self.rivals(&skin));
            }
            let profile = self.profiles.active_mut();
            for id in off.iter().filter(|id| **id != chosen && *id != OWN_LOOK) {
                profile.set_enabled(id, false);
            }
            if chosen != OWN_LOOK {
                profile.set_enabled(&chosen, true);
            }
            let m = self.get_mod(&skin)?;
            let name = if chosen == OWN_LOOK { "Deadlock's own look".to_string() } else { m.name.clone() };
            picks.push(Pick { of: group.or_else(|| m.hero.clone()).unwrap_or_default(), mod_id: chosen, name });
        }
        if !picks.is_empty() {
            self.save_profiles()?;
            log::info!("skin shuffle: {}", picks.iter().map(|p| format!("{} gets \"{}\"", p.of, p.name)).collect::<Vec<_>>().join(", "));
        }
        Ok(picks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ModMeta, Settings};
    use crate::testutil::{build_vpk, fake_game};

    struct World {
        _dir: tempfile::TempDir,
        manager: Manager,
    }

    fn world() -> (World, Vec<String>) {
        let dir = tempfile::tempdir().unwrap();
        let game = fake_game(&dir.path().join("steam"));
        let mut manager = Manager::open(dir.path().join("data")).unwrap();
        manager.update_settings(Settings { game_path: Some(game.root().display().to_string()), ..Settings::default() }).unwrap();
        let mut ids = Vec::new();
        for (name, hero, category) in [("Haze A", "Haze", "Skins"), ("Haze B", "Haze", "Skins"), ("Haze C", "Haze", "Skins"), ("Lash A", "Lash", "Skins"), ("Haze Voice", "Haze", "Sounds")] {
            let file = dir.path().join(format!("{name}.vpk"));
            std::fs::write(&file, build_vpk(&[("x.txt", name.as_bytes())])).unwrap();
            let meta = ModMeta { name: name.into(), hero: Some(hero.into()), category: Some(category.into()), ..Default::default() };
            ids.push(manager.install(&file, meta, None).unwrap().id);
        }
        (World { _dir: dir, manager }, ids)
    }

    /// The names of the mods that are on, sorted.
    fn on(manager: &Manager) -> Vec<String> {
        let mut names: Vec<String> = manager.profiles().active().entries.iter().filter(|e| e.enabled).map(|e| manager.get_mod(&e.mod_id).unwrap().name.clone()).collect();
        names.sort();
        names
    }

    /// Haze's skins that are on.
    fn haze_skins(manager: &Manager) -> Vec<String> {
        on(manager).into_iter().filter(|n| n.starts_with("Haze ") && n != "Haze Voice").collect()
    }

    #[test]
    fn a_shuffle_holds_skins_of_one_hero() {
        let (mut w, ids) = world();
        assert!(w.manager.shuffle().heroes.is_empty());
        assert!(w.manager.set_shuffle("Haze", vec![ids[0].clone(), ids[3].clone()]).is_err(), "a skin of another hero");
        assert!(w.manager.set_shuffle("Haze", vec![ids[0].clone(), ids[4].clone()]).is_err(), "not a skin");
        assert!(w.manager.set_shuffle("Haze", vec!["nothing".into()]).is_err());
        let set = w.manager.set_shuffle("Haze", vec![ids[0].clone(), ids[1].clone(), ids[0].clone()]).unwrap();
        assert_eq!(set.heroes["haze"], [ids[0].clone(), ids[1].clone()], "each skin once");
        assert_eq!(w.manager.shuffle(), set, "saved");
        // A removed skin leaves; with one left there is no shuffle.
        w.manager.remove_mod(&ids[1]).unwrap();
        assert!(w.manager.shuffle().heroes.is_empty());
        w.manager.set_shuffle("Haze", vec![ids[0].clone(), ids[2].clone()]).unwrap();
        assert!(w.manager.set_shuffle("Haze", vec![ids[0].clone()]).unwrap().heroes.is_empty(), "one skin ends it");
        assert!(!w.manager.shuffle_file().exists());
    }

    #[test]
    fn every_launch_puts_another_skin_on() {
        let (mut w, ids) = world();
        // One skin per hero.
        let one = Settings { several_skins: false, ..w.manager.settings().clone() };
        w.manager.update_settings(one).unwrap();
        w.manager.set_shuffle("Haze", ids[..3].to_vec()).unwrap();
        // Everything is on at first, so any of the three can come.
        let picks = w.manager.shuffle_now(&mut |n| {
            assert_eq!(n, 3);
            1
        })
        .unwrap();
        assert_eq!(picks, [Pick { of: "Haze".into(), mod_id: ids[1].clone(), name: "Haze B".into() }]);
        assert_eq!(on(&w.manager), ["Haze B", "Haze Voice", "Lash A"], "other heroes and other mods stay");
        // The next one is never the one that is on.
        for _ in 0..6 {
            let before = haze_skins(&w.manager)[0].clone();
            let picks = w.manager.shuffle_now(&mut |n| {
                assert_eq!(n, 2);
                0
            })
            .unwrap();
            assert_ne!(picks[0].name, before);
            assert_eq!(haze_skins(&w.manager).len(), 1);
        }
        // A roll that is too high is not trusted.
        assert_eq!(w.manager.shuffle_now(&mut |_| 99).unwrap().len(), 1);
        // With several skins allowed, a skin outside the shuffle stays on.
        w.manager.set_shuffle("Haze", ids[..2].to_vec()).unwrap();
        let settings = Settings { several_skins: true, ..w.manager.settings().clone() };
        w.manager.update_settings(settings).unwrap();
        w.manager.set_enabled(&ids[2], true).unwrap();
        w.manager.shuffle_now(&mut |_| 0).unwrap();
        assert!(on(&w.manager).contains(&"Haze C".to_string()));
        assert_eq!(on(&w.manager).iter().filter(|n| *n == "Haze A" || *n == "Haze B").count(), 1);
    }

    #[test]
    fn the_own_look_of_a_hero_takes_its_turn() {
        let (mut w, ids) = world();
        let one = Settings { several_skins: false, ..w.manager.settings().clone() };
        w.manager.update_settings(one).unwrap();
        w.manager.set_shuffle("Haze", vec![ids[0].clone(), OWN_LOOK.into()]).unwrap();
        let picks = w.manager.shuffle_now(&mut |n| {
            assert_eq!(n, 1, "the skin is on, so only the own look is another one");
            0
        });
        assert_eq!(picks.unwrap(), [Pick { of: "Haze".into(), mod_id: OWN_LOOK.into(), name: "Deadlock's own look".into() }]);
        assert!(haze_skins(&w.manager).is_empty(), "the hero's other skins go off as well");
        assert_eq!(w.manager.shuffle_now(&mut |_| 0).unwrap()[0].name, "Haze A");
        assert_eq!(haze_skins(&w.manager), ["Haze A"]);
        // The skin was removed: nothing is left to choose from.
        w.manager.remove_mod(&ids[0]).unwrap();
        assert!(w.manager.shuffle().heroes.is_empty());
    }

    #[test]
    fn all_heroes_take_part_at_once() {
        let (mut w, ids) = world();
        let all = w.manager.shuffle_all(true, false).unwrap();
        assert_eq!(all.heroes.keys().collect::<Vec<_>>(), ["haze"], "one skin alone has nothing to take turns with");
        assert_eq!(all.heroes["haze"], ids[..3], "and a voice is no skin");
        let all = w.manager.shuffle_all(true, true).unwrap();
        assert_eq!(all.heroes["lash"], [ids[3].clone(), OWN_LOOK.into()]);
        assert_eq!(w.manager.shuffle(), all, "saved");
        assert!(w.manager.shuffle_all(false, true).unwrap().heroes.is_empty() && !w.manager.shuffle_file().exists());
    }

    #[test]
    fn a_group_puts_one_of_its_mods_on() {
        use crate::groups::Group;
        let (mut w, ids) = world();
        let group = |shuffle: bool, mods: &[&String]| Group { name: "Mixed".into(), shuffle, mods: mods.iter().map(|id| id.to_string()).collect(), ..Default::default() };
        w.manager.set_groups(vec![group(false, &[&ids[3], &ids[4]])]).unwrap();
        assert!(w.manager.shuffle_now(&mut |_| 0).unwrap().is_empty(), "only where it is wanted");
        w.manager.set_groups(vec![group(true, &[&ids[3], &ids[4]])]).unwrap();
        let picks = w.manager.shuffle_now(&mut |_| 0).unwrap();
        assert_eq!(picks, [Pick { of: "Mixed".into(), mod_id: ids[3].clone(), name: "Lash A".into() }]);
        assert_eq!(on(&w.manager), ["Haze A", "Haze B", "Haze C", "Lash A"], "the others of the group go off, everything else stays");
        assert_eq!(w.manager.shuffle_now(&mut |_| 0).unwrap()[0].name, "Haze Voice", "never the same twice");
        // One skin per hero: a skin put on by a group takes the others' place.
        let one = Settings { several_skins: false, ..w.manager.settings().clone() };
        w.manager.update_settings(one).unwrap();
        w.manager.set_groups(vec![group(true, &[&ids[0], &ids[3]])]).unwrap();
        w.manager.shuffle_now(&mut |_| 0).unwrap();
        assert_eq!(on(&w.manager), ["Haze B", "Haze C", "Haze Voice", "Lash A"]);
        w.manager.shuffle_now(&mut |_| 0).unwrap();
        assert_eq!(on(&w.manager), ["Haze A", "Haze Voice"]);
        // A hero's own shuffle comes before the group's.
        w.manager.set_shuffle("Haze", ids[..2].to_vec()).unwrap();
        w.manager.set_groups(vec![group(true, &[&ids[0], &ids[3]])]).unwrap();
        let picks = w.manager.shuffle_now(&mut |_| 0).unwrap();
        assert_eq!(picks.iter().map(|p| p.of.as_str()).collect::<Vec<_>>(), ["Haze"], "one mod is left in the group, so it rests");
    }

    #[test]
    fn nothing_is_shuffled_during_a_search_or_without_a_choice() {
        let (mut w, ids) = world();
        assert!(w.manager.shuffle_now(&mut |_| 0).unwrap().is_empty(), "no shuffle set");
        w.manager.set_shuffle("Haze", ids[..2].to_vec()).unwrap();
        w.manager.deploy().unwrap();
        w.manager.start_search(&ids[..2]).unwrap();
        let before = on(&w.manager);
        assert!(w.manager.shuffle_now(&mut |_| 0).unwrap().is_empty());
        assert_eq!(on(&w.manager), before);
    }
}
