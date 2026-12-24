//! The skin shuffle: for a hero, a set of skins of which another one is put
//! on at every "Launch modded".
//!
//! Kept in `store/shuffle.json` by hero. A shuffle needs two skins that are
//! still installed with their files; with fewer the hero keeps what it has.
//! While a search for a broken mod is going on nothing is shuffled: its
//! rounds decide what is on.

use crate::error::{Error, Result};
use crate::heroes::hero_key;
use crate::manager::Manager;
use crate::util;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The skins that take part, by hero (see [`hero_key`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Shuffle {
    pub heroes: BTreeMap<String, Vec<String>>,
}

/// A skin the shuffle put on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pick {
    pub hero: String,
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
            mods.retain(|id| self.mods.iter().any(|m| &m.id == id));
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
            let m = self.get_mod(&id)?;
            if !m.is_skin() || m.hero.as_deref().map(hero_key).as_deref() != Some(key.as_str()) {
                return Err(Error::invalid(format!("\"{}\" is not a skin for {hero}", m.name)));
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
        if shuffle.heroes.is_empty() {
            util::remove_file_if_exists(&self.shuffle_file())?;
        } else {
            util::write_json(&self.shuffle_file(), &shuffle)?;
        }
        Ok(shuffle)
    }

    /// Puts another skin on for every hero with a shuffle. `roll(n)` gives a
    /// number below `n`. Returns what was put on.
    pub fn shuffle_now(&mut self, roll: &mut dyn FnMut(usize) -> usize) -> Result<Vec<Pick>> {
        if self.search.is_some() {
            log::info!("skin shuffle: skipped, a search for a broken mod is going on");
            return Ok(Vec::new());
        }
        let missing = self.missing_files();
        let several = self.settings.several_skins;
        let mut picks = Vec::new();
        for (key, mods) in self.shuffle().heroes {
            let candidates: Vec<String> = mods.into_iter().filter(|id| !missing.contains(id)).collect();
            if candidates.len() < 2 {
                continue;
            }
            let on_now: Vec<&String> = {
                let profile = self.profiles.active();
                candidates.iter().filter(|id| profile.entries.iter().any(|e| &e.mod_id == *id && e.enabled)).collect()
            };
            // Another one than last time, where one of them is on alone.
            let pool: Vec<&String> = match on_now.as_slice() {
                [only] => candidates.iter().filter(|id| id != only).collect(),
                _ => candidates.iter().collect(),
            };
            let chosen = pool[roll(pool.len()).min(pool.len() - 1)].clone();
            // The hero's other skins go off; with several skins per hero
            // allowed, only the others of the shuffle.
            let off: Vec<String> = self
                .mods
                .iter()
                .filter(|m| m.id != chosen && m.is_skin() && m.hero.as_deref().map(hero_key).as_deref() == Some(key.as_str()))
                .filter(|m| !several || candidates.contains(&m.id))
                .map(|m| m.id.clone())
                .collect();
            let profile = self.profiles.active_mut();
            for id in &off {
                profile.set_enabled(id, false);
            }
            profile.set_enabled(&chosen, true);
            let m = self.get_mod(&chosen)?;
            picks.push(Pick { hero: m.hero.clone().unwrap_or_default(), mod_id: chosen.clone(), name: m.name.clone() });
        }
        if !picks.is_empty() {
            self.save_profiles()?;
            log::info!("skin shuffle: {}", picks.iter().map(|p| format!("{} gets \"{}\"", p.hero, p.name)).collect::<Vec<_>>().join(", "));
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
        assert_eq!(picks, [Pick { hero: "Haze".into(), mod_id: ids[1].clone(), name: "Haze B".into() }]);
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
