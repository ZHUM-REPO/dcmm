//! Groups of mods in a profile: a name for mods that belong together, so that
//! the library can list them together and switch them all at once.
//!
//! A mod is in one group of a profile at most. A group says nothing about the
//! load order, which stays one list for the whole profile. With `shuffle` on,
//! "Launch modded" puts one mod of the group on, another than last time, and
//! the rest of it off (see [`crate::shuffle`]).

use crate::error::{Error, Result};
use crate::manager::Manager;
use crate::util;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// More than anybody can look through.
pub const MOST: usize = 100;
/// The longest name, in characters.
const LONGEST_NAME: usize = 48;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Group {
    /// Empty for one that was just made up.
    pub id: String,
    pub name: String,
    /// The mods in it. The library lists them in load order.
    pub mods: Vec<String>,
    /// One of them, another each time, is on at every "Launch modded".
    pub shuffle: bool,
}

/// Groups as they are kept: each with a name and an id of its own, and each
/// mod that is `known` only in the first group that has it.
fn tidied(groups: Vec<Group>, known: &BTreeSet<String>) -> Result<Vec<Group>> {
    if groups.len() > MOST {
        return Err(Error::invalid(format!("a profile holds {MOST} groups at most")));
    }
    let mut placed: BTreeSet<String> = BTreeSet::new();
    let mut ids: BTreeSet<String> = BTreeSet::new();
    let mut kept = Vec::with_capacity(groups.len());
    for mut group in groups {
        let name: String = group.name.chars().filter(|c| !c.is_control()).collect();
        group.name = name.trim().chars().take(LONGEST_NAME).collect::<String>().trim_end().to_string();
        if group.name.is_empty() {
            return Err(Error::invalid("a group needs a name"));
        }
        if group.id.is_empty() || ids.contains(&group.id) {
            group.id = util::new_id("group");
        }
        ids.insert(group.id.clone());
        group.mods.retain(|id| known.contains(id) && placed.insert(id.clone()));
        kept.push(group);
    }
    Ok(kept)
}

impl Manager {
    /// Sets the groups of the active profile, in the order they are listed.
    pub fn set_groups(&mut self, groups: Vec<Group>) -> Result<()> {
        let known: BTreeSet<String> = self.mods.iter().map(|m| m.id.clone()).collect();
        let groups = tidied(groups, &known)?;
        let profile = self.profiles.active_mut();
        let said: Vec<String> = groups.iter().map(|g| format!("\"{}\" ({}{})", g.name, g.mods.len(), if g.shuffle { ", one at random" } else { "" })).collect();
        log::info!("groups of the profile \"{}\": {}", profile.name, if said.is_empty() { "none".to_string() } else { said.join(", ") });
        profile.groups = groups;
        self.save_profiles()
    }

    /// Gives another profile the groups of the active one in place of its own.
    /// Which of its mods are on, and their order, stays as it is.
    pub fn copy_groups(&mut self, to: &str) -> Result<()> {
        let from = self.profiles.active();
        if from.id == to {
            return Err(Error::invalid("the profile has these groups already"));
        }
        let (name, mut groups) = (from.name.clone(), from.groups.clone());
        for group in &mut groups {
            group.id = util::new_id("group");
        }
        let target = self.profiles.get_mut(to)?;
        log::info!("the {} group(s) of the profile \"{name}\" are copied to \"{}\", which had {}", groups.len(), target.name, target.groups.len());
        target.groups = groups;
        self.save_profiles()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ModMeta;
    use crate::testutil::build_vpk;

    fn world() -> (tempfile::TempDir, Manager, Vec<String>) {
        let dir = tempfile::tempdir().unwrap();
        let mut manager = Manager::open(dir.path().join("data")).unwrap();
        let ids = ["Horn", "Bell", "Drum", "Coat"]
            .iter()
            .map(|name| {
                let file = dir.path().join(format!("{name}.vpk"));
                std::fs::write(&file, build_vpk(&[("x.txt", name.as_bytes())])).unwrap();
                manager.install(&file, ModMeta { name: name.to_string(), ..Default::default() }, None).unwrap().id
            })
            .collect();
        (dir, manager, ids)
    }

    fn group(name: &str, mods: &[&String]) -> Group {
        Group { name: name.into(), mods: mods.iter().map(|id| id.to_string()).collect(), ..Default::default() }
    }

    /// Each group's name and how many mods it has.
    fn listed(groups: &[Group]) -> Vec<(&str, usize)> {
        groups.iter().map(|g| (g.name.as_str(), g.mods.len())).collect()
    }

    #[test]
    fn a_mod_is_in_one_group_and_every_group_has_a_name() {
        let (dir, mut m, ids) = world();
        m.set_groups(vec![group("  Sounds\u{7} ", &[&ids[0], &ids[1], &"gone".to_string()]), group("Loud", &[&ids[1], &ids[2]])]).unwrap();
        let groups = m.profiles().active().groups.clone();
        assert_eq!(listed(&groups), [("Sounds", 2), ("Loud", 1)]);
        assert!(!groups[0].id.is_empty() && groups[0].id != groups[1].id);
        // A name is needed, and with one bad group nothing is changed.
        assert!(m.set_groups(vec![group("Fine", &[]), group(" \n", &[&ids[0]])]).is_err());
        assert!(m.set_groups(vec![group("x", &[]); MOST + 1]).is_err());
        assert_eq!(m.profiles().active().groups, groups);
        // Kept over a restart, with the same ids.
        drop(m);
        let mut m = Manager::open(dir.path().join("data")).unwrap();
        assert_eq!(m.profiles().active().groups, groups);
        // A removed mod leaves its group, which stays.
        m.remove_mod(&ids[2]).unwrap();
        assert_eq!(listed(&m.profiles().active().groups), [("Sounds", 2), ("Loud", 0)]);
        m.set_groups(Vec::new()).unwrap();
        assert!(m.profiles().active().groups.is_empty());
    }

    #[test]
    fn a_profile_can_get_the_groups_of_another() {
        let (_dir, mut m, ids) = world();
        m.set_groups(vec![group("Sounds", &[&ids[0], &ids[1]])]).unwrap();
        let first = m.profiles().active.clone();
        let plain = m.create_profile("Plain", None).unwrap();
        let copy = m.create_profile("Copy", Some(&first)).unwrap();
        let of = |m: &Manager, id: &str| m.profiles().get(id).unwrap().clone();
        assert!(of(&m, &plain).groups.is_empty(), "a new profile starts without groups");
        assert_eq!(listed(&of(&m, &copy).groups), [("Sounds", 2)], "a copy has them");
        let before = of(&m, &plain).entries;
        m.set_active_profile(&first).unwrap();
        m.copy_groups(&plain).unwrap();
        let now = of(&m, &plain);
        assert_eq!((listed(&now.groups), &now.entries), (vec![("Sounds", 2)], &before), "what is on stays");
        assert_ne!(now.groups[0].id, of(&m, &first).groups[0].id);
        assert!(m.copy_groups(&first).is_err());
        assert!(m.copy_groups("nothing").is_err());
    }
}
