//! Profiles: named sets of enabled mods with their own load order.

use crate::error::{Error, Result};
use crate::groups::Group;
use crate::util;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileEntry {
    pub mod_id: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    /// What the profile is for, in the player's words.
    #[serde(default)]
    pub description: String,
    /// Load order. Index 0 has the highest priority: it is deployed as the
    /// lowest `pakNN` number, which wins when two mods replace the same file.
    pub entries: Vec<ProfileEntry>,
    /// Mods that belong together, in the order the library lists the groups.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<Group>,
}

impl Profile {
    pub fn new(name: &str) -> Self {
        Profile {
            id: util::new_id("profile"),
            name: clean_name(name),
            created_at: util::now_unix(),
            description: String::new(),
            entries: Vec::new(),
            groups: Vec::new(),
        }
    }

    pub fn is_enabled(&self, mod_id: &str) -> bool {
        self.entries
            .iter()
            .any(|e| e.mod_id == mod_id && e.enabled)
    }

    pub fn position(&self, mod_id: &str) -> Option<usize> {
        self.entries.iter().position(|e| e.mod_id == mod_id)
    }

    pub fn enabled_count(&self) -> usize {
        self.entries.iter().filter(|e| e.enabled).count()
    }

    /// Adds a mod at the top of the load order (or updates its flag).
    pub fn add_top(&mut self, mod_id: &str, enabled: bool) {
        match self.position(mod_id) {
            Some(i) => self.entries[i].enabled = enabled,
            None => self.entries.insert(
                0,
                ProfileEntry {
                    mod_id: mod_id.to_string(),
                    enabled,
                },
            ),
        }
    }

    pub fn set_enabled(&mut self, mod_id: &str, enabled: bool) {
        match self.position(mod_id) {
            Some(i) => self.entries[i].enabled = enabled,
            None => self.entries.push(ProfileEntry {
                mod_id: mod_id.to_string(),
                enabled,
            }),
        }
    }

    pub fn remove(&mut self, mod_id: &str) {
        self.entries.retain(|e| e.mod_id != mod_id);
        for group in &mut self.groups {
            group.mods.retain(|id| id != mod_id);
        }
    }

    /// Several entries became one: it goes where the highest of them was, is
    /// on if any of them was, and is in the first group that had one of them.
    pub fn joined(&mut self, ids: &[String], into: &str) {
        let Some(at) = self.entries.iter().position(|e| ids.contains(&e.mod_id)) else { return };
        let enabled = self.entries.iter().any(|e| ids.contains(&e.mod_id) && e.enabled);
        self.entries.retain(|e| !ids.contains(&e.mod_id));
        self.entries.insert(at.min(self.entries.len()), ProfileEntry { mod_id: into.to_string(), enabled });
        let mut placed = false;
        for group in &mut self.groups {
            if let Some(at) = group.mods.iter().position(|id| ids.contains(id)) {
                group.mods.retain(|id| !ids.contains(id));
                if !placed {
                    group.mods.insert(at.min(group.mods.len()), into.to_string());
                    placed = true;
                }
            }
        }
    }

    /// Reorders entries to follow `order`. Ids missing from `order` keep their
    /// relative order and go last; unknown ids in `order` are ignored.
    pub fn reorder(&mut self, order: &[String]) {
        let mut rest = std::mem::take(&mut self.entries);
        let mut sorted = Vec::with_capacity(rest.len());
        for id in order {
            if let Some(i) = rest.iter().position(|e| &e.mod_id == id) {
                sorted.push(rest.remove(i));
            }
        }
        sorted.extend(rest);
        self.entries = sorted;
    }

    /// Drops entries for mods that no longer exist (and duplicates) and
    /// appends disabled entries for mods the profile has never seen.
    /// Returns `true` if anything changed.
    pub fn reconcile(&mut self, existing_ids: &[String]) -> bool {
        let before = self.entries.clone();
        let grouped: usize = self.groups.iter().map(|g| g.mods.len()).sum();
        for group in &mut self.groups {
            group.mods.retain(|id| existing_ids.contains(id));
        }
        let mut unique: Vec<ProfileEntry> = Vec::with_capacity(before.len());
        for entry in self.entries.drain(..) {
            let known = existing_ids.contains(&entry.mod_id);
            if known && !unique.iter().any(|u| u.mod_id == entry.mod_id) {
                unique.push(entry);
            }
        }
        self.entries = unique;
        for id in existing_ids {
            if self.position(id).is_none() {
                self.entries.push(ProfileEntry {
                    mod_id: id.clone(),
                    enabled: false,
                });
            }
        }
        self.entries != before || self.groups.iter().map(|g| g.mods.len()).sum::<usize>() != grouped
    }
}

fn clean_name(name: &str) -> String {
    let name = name.trim();
    let name: String = name.chars().filter(|c| !c.is_control()).take(48).collect();
    if name.is_empty() {
        "Profile".to_string()
    } else {
        name
    }
}

/// A description as it is kept: one line, without control characters.
pub fn clean_description(text: &str) -> String {
    let words: Vec<&str> = text.split(|c: char| c.is_whitespace() || c.is_control()).filter(|w| !w.is_empty()).collect();
    words.join(" ").chars().take(200).collect::<String>().trim_end().to_string()
}

/// Contents of `profiles.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfilesState {
    pub active: String,
    pub profiles: Vec<Profile>,
}

impl Default for ProfilesState {
    fn default() -> Self {
        let profile = Profile {
            id: "default".into(),
            name: "Default".into(),
            created_at: util::now_unix(),
            description: String::new(),
            entries: Vec::new(),
            groups: Vec::new(),
        };
        ProfilesState {
            active: profile.id.clone(),
            profiles: vec![profile],
        }
    }
}

impl ProfilesState {
    /// Repairs a state loaded from disk: there is always at least one profile
    /// and `active` always points at an existing one.
    pub fn normalized(mut self) -> Self {
        if self.profiles.is_empty() {
            return ProfilesState::default();
        }
        if !self.profiles.iter().any(|p| p.id == self.active) {
            self.active = self.profiles[0].id.clone();
        }
        self
    }

    pub fn active(&self) -> &Profile {
        self.profiles
            .iter()
            .find(|p| p.id == self.active)
            .unwrap_or(&self.profiles[0])
    }

    pub fn active_mut(&mut self) -> &mut Profile {
        let index = self
            .profiles
            .iter()
            .position(|p| p.id == self.active)
            .unwrap_or(0);
        &mut self.profiles[index]
    }

    pub fn get(&self, id: &str) -> Result<&Profile> {
        self.profiles
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| Error::ProfileNotFound(id.to_string()))
    }

    pub fn get_mut(&mut self, id: &str) -> Result<&mut Profile> {
        self.profiles
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| Error::ProfileNotFound(id.to_string()))
    }

    /// Creates a profile, optionally copying the mods of another one.
    pub fn create(&mut self, name: &str, copy_from: Option<&str>) -> Result<String> {
        let mut profile = Profile::new(name);
        profile.name = self.unique_name(&profile.name, None);
        if let Some(source) = copy_from {
            let source = self.get(source)?;
            profile.entries = source.entries.clone();
            profile.groups = source.groups.clone();
        } else {
            // A fresh profile knows every mod but enables none.
            profile.entries = self
                .active()
                .entries
                .iter()
                .map(|e| ProfileEntry {
                    mod_id: e.mod_id.clone(),
                    enabled: false,
                })
                .collect();
        }
        let id = profile.id.clone();
        self.profiles.push(profile);
        Ok(id)
    }

    pub fn rename(&mut self, id: &str, name: &str) -> Result<()> {
        let name = self.unique_name(&clean_name(name), Some(id));
        self.get_mut(id)?.name = name;
        Ok(())
    }

    /// Sets what a profile is for: one paragraph of at most 200 characters.
    pub fn describe(&mut self, id: &str, text: &str) -> Result<()> {
        self.get_mut(id)?.description = clean_description(text);
        Ok(())
    }

    pub fn delete(&mut self, id: &str) -> Result<()> {
        self.get(id)?;
        if self.profiles.len() == 1 {
            return Err(Error::invalid("the last profile cannot be deleted"));
        }
        self.profiles.retain(|p| p.id != id);
        if self.active == id {
            self.active = self.profiles[0].id.clone();
        }
        Ok(())
    }

    pub fn set_active(&mut self, id: &str) -> Result<()> {
        self.get(id)?;
        self.active = id.to_string();
        Ok(())
    }

    fn unique_name(&self, wanted: &str, ignore_id: Option<&str>) -> String {
        let taken = |name: &str| {
            self.profiles
                .iter()
                .any(|p| Some(p.id.as_str()) != ignore_id && p.name.eq_ignore_ascii_case(name))
        };
        if !taken(wanted) {
            return wanted.to_string();
        }
        (2..)
            .map(|n| format!("{wanted} ({n})"))
            .find(|candidate| !taken(candidate))
            .unwrap_or_else(|| wanted.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(profile: &Profile) -> Vec<&str> {
        profile.entries.iter().map(|e| e.mod_id.as_str()).collect()
    }

    fn strings(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn new_mods_go_on_top_and_toggle() {
        let mut p = Profile::new("Test");
        p.add_top("a", true);
        p.add_top("b", false);
        p.add_top("c", true);
        assert_eq!(ids(&p), vec!["c", "b", "a"]);
        assert!(p.is_enabled("a") && !p.is_enabled("b"));
        p.set_enabled("b", true);
        p.add_top("a", false); // already known: only the flag changes
        assert_eq!(ids(&p), vec!["c", "b", "a"]);
        assert!(!p.is_enabled("a"));
        assert_eq!(p.enabled_count(), 2);
    }

    #[test]
    fn reorder_follows_the_given_order_and_keeps_the_rest() {
        let mut p = Profile::new("Test");
        for id in ["a", "b", "c", "d"] {
            p.set_enabled(id, true);
        }
        p.reorder(&strings(&["c", "ghost", "a"]));
        assert_eq!(ids(&p), vec!["c", "a", "b", "d"]);
    }

    #[test]
    fn reconcile_drops_removed_mods_duplicates_and_adds_new_ones() {
        let mut p = Profile::new("Test");
        p.set_enabled("a", true);
        p.set_enabled("gone", true);
        p.entries.push(ProfileEntry {
            mod_id: "a".into(),
            enabled: false,
        });
        assert!(p.reconcile(&strings(&["a", "new"])));
        assert_eq!(ids(&p), vec!["a", "new"]);
        assert!(p.is_enabled("a") && !p.is_enabled("new"));
        assert!(!p.reconcile(&strings(&["a", "new"])), "second pass changes nothing");
    }

    #[test]
    fn profile_lifecycle() {
        let mut state = ProfilesState::default();
        state.active_mut().set_enabled("a", true);
        state.active_mut().set_enabled("b", false);

        let copy = state.create("Ranked", Some("default")).unwrap();
        assert!(state.get(&copy).unwrap().is_enabled("a"));

        let fresh = state.create("Ranked", None).unwrap();
        let fresh_profile = state.get(&fresh).unwrap();
        assert_eq!(fresh_profile.name, "Ranked (2)", "names are kept unique");
        assert_eq!(ids(fresh_profile), vec!["a", "b"]);
        assert_eq!(fresh_profile.enabled_count(), 0);

        state.set_active(&fresh).unwrap();
        state.rename(&fresh, "  Fun  ").unwrap();
        assert_eq!(state.active().name, "Fun");
        assert!(state.set_active("nope").is_err());

        state.delete(&fresh).unwrap();
        assert_eq!(state.active, "default", "deleting the active profile falls back");
        state.delete(&copy).unwrap();
        assert_eq!(state.delete("default").unwrap_err().code(), "invalid");
    }

    #[test]
    fn normalized_repairs_broken_state() {
        let empty = ProfilesState {
            active: "x".into(),
            profiles: vec![],
        }
        .normalized();
        assert_eq!(empty.profiles.len(), 1);

        let dangling = ProfilesState {
            active: "missing".into(),
            ..ProfilesState::default()
        };
        assert_eq!(dangling.normalized().active, "default");
    }

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean_description("  For ranked:\n\tno   sounds \u{7} "), "For ranked: no sounds");
        assert_eq!(clean_description(&"word ".repeat(100)).chars().count(), 199);
        let old: Profile = serde_json::from_str(r#"{"id":"p","name":"Old","createdAt":1,"entries":[]}"#).unwrap();
        assert_eq!(old.description, "", "a profile saved before 0.67.0");
        assert_eq!(Profile::new("   ").name, "Profile");
        assert_eq!(Profile::new("a\u{7}b").name, "ab");
        assert_eq!(Profile::new(&"x".repeat(100)).name.len(), 48);
    }
}
