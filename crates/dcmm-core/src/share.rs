//! Sharing a profile without a server: the mods that are on, in load order,
//! as a code to paste or a file to send. Whoever receives it gets a new
//! profile with the same mods; the ones they lack are downloaded from
//! GameBanana.
//!
//! ```text
//! code = "DCMM1." + base64url( deflate( JSON document ) )
//! file = the JSON document itself (.dcmm-profile.json)
//! ```
//!
//! Only mods from GameBanana can be shared: a mod added from one's own files
//! has nowhere to be fetched from, so it is left out and counted.
//!
//! After an import the new profile's order is kept as a plan
//! (`store/share-plan.json`): each mod that arrives is switched on and put in
//! its place, until all of them are there. A mod that arrives while Deadlock
//! runs is held back like any other: it takes its place switched off.

use crate::error::{Error, Result};
use crate::gamebanana;
use crate::manager::Manager;
use crate::model::{InstalledMod, ModSource};
use crate::profiles::{clean_description, ProfileEntry};
use crate::util;
use base64::Engine;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};

const PREFIX: &str = "DCMM1.";
/// More than this is not a profile somebody made by hand.
const MAX_MODS: usize = 400;
const MAX_BYTES: u64 = 512 * 1024;
/// A plan that was not finished after this long is given up.
const PLAN_DAYS: i64 = 14;

/// One mod of a shared profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedMod {
    /// GameBanana section: `Mod`, `Sound` or `Wip`.
    #[serde(rename = "m")]
    pub model: String,
    #[serde(rename = "i")]
    pub item: u64,
    /// The files of its page that are in use.
    #[serde(rename = "f", default)]
    pub files: Vec<u64>,
    #[serde(rename = "n", default)]
    pub name: String,
}

/// A shared profile: its mods in load order, the one that wins first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedProfile {
    /// The version of this format.
    pub dcmm: u32,
    pub name: String,
    #[serde(default)]
    pub about: String,
    pub mods: Vec<SharedMod>,
}

/// A shared profile next to the library it would go into.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub name: String,
    pub about: String,
    pub mods: Vec<PreviewMod>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewMod {
    pub model: String,
    pub item: u64,
    pub files: Vec<u64>,
    pub name: String,
    /// The library has this mod already.
    pub installed: bool,
}

/// What an import made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    pub profile_id: String,
    pub profile_name: String,
    /// The mods the library lacks: to be downloaded.
    pub missing: Vec<PreviewMod>,
}

/// The order an imported profile is to have once its mods are there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Plan {
    profile_id: String,
    /// `(section, item)` in load order.
    mods: Vec<(String, u64)>,
    made_at: i64,
}

fn page_of(m: &InstalledMod) -> Option<(String, u64)> {
    match &m.source {
        ModSource::GameBanana { model, item_id, .. } if *item_id != 0 => Some((model.to_ascii_lowercase(), *item_id)),
        _ => None,
    }
}

/// The code for a shared profile.
pub fn encode(profile: &SharedProfile) -> Result<String> {
    let json = serde_json::to_vec(profile).map_err(|e| Error::invalid(format!("the profile could not be written: {e}")))?;
    let mut deflate = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    let packed = deflate.write_all(&json).and_then(|()| deflate.finish()).map_err(|e| Error::invalid(format!("the profile could not be packed: {e}")))?;
    Ok(format!("{PREFIX}{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(packed)))
}

/// Reads a shared profile from its code or from the text of its file, and
/// checks that it is one.
pub fn decode(text: &str) -> Result<SharedProfile> {
    let text = text.trim().trim_matches('`').trim();
    let json: Vec<u8> = if let Some(code) = text.strip_prefix(PREFIX) {
        let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
        let packed = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(code.trim_end_matches('='))
            .map_err(|_| Error::invalid("this profile code is not complete: copy all of it"))?;
        let mut json = Vec::new();
        flate2::read::DeflateDecoder::new(packed.as_slice())
            .take(MAX_BYTES + 1)
            .read_to_end(&mut json)
            .map_err(|_| Error::invalid("this profile code is damaged"))?;
        json
    } else if text.starts_with('{') {
        text.as_bytes().to_vec()
    } else {
        return Err(Error::invalid("this is not a profile code: one starts with DCMM1."));
    };
    if json.len() as u64 > MAX_BYTES {
        return Err(Error::invalid("this profile is too large"));
    }
    let mut profile: SharedProfile = serde_json::from_slice(&json).map_err(|e| Error::invalid(format!("this is not a shared profile ({e})")))?;
    if profile.dcmm != 1 {
        return Err(Error::invalid("this profile was made by a newer DCMM: update DCMM to import it"));
    }
    if profile.mods.is_empty() || profile.mods.len() > MAX_MODS {
        return Err(Error::invalid(format!("a shared profile has 1 to {MAX_MODS} mods; this one has {}", profile.mods.len())));
    }
    profile.name = profile.name.chars().filter(|c| !c.is_control()).take(48).collect::<String>().trim().to_string();
    profile.about = clean_description(&profile.about);
    let mut seen = std::collections::HashSet::new();
    for m in &mut profile.mods {
        m.model = gamebanana::check_model(&m.model)?.to_string();
        if m.item == 0 {
            return Err(Error::invalid("this profile names a mod without a page"));
        }
        m.name = m.name.chars().filter(|c| !c.is_control()).take(80).collect();
        m.files.retain(|f| *f != 0);
        m.files.truncate(16);
    }
    profile.mods.retain(|m| seen.insert((m.model.to_ascii_lowercase(), m.item)));
    Ok(profile)
}

impl Manager {
    fn plan_file(&self) -> std::path::PathBuf {
        self.paths.store_dir().join("share-plan.json")
    }

    /// A profile as it is shared: the mods that are on, in load order.
    /// Returns it with the number of mods that are on but cannot be shared.
    pub fn share_profile(&self, profile_id: &str) -> Result<(SharedProfile, usize)> {
        let profile = self.profiles.profiles.iter().find(|p| p.id == profile_id).ok_or_else(|| Error::ProfileNotFound(profile_id.to_string()))?;
        let mut mods = Vec::new();
        let mut left_out = 0;
        for entry in profile.entries.iter().filter(|e| e.enabled) {
            let Some(m) = self.mods.iter().find(|m| m.id == entry.mod_id) else { continue };
            let Some((_, item)) = page_of(m) else {
                left_out += 1;
                continue;
            };
            let ModSource::GameBanana { model, file_id, .. } = &m.source else { continue };
            // The files whose VPKs are switched on; a mod from before files
            // were kept apart has the one of its source.
            let mut files: Vec<u64> = m
                .files
                .iter()
                .filter(|f| f.file_id != 0 && m.units.iter().any(|u| u.enabled && u.part.as_deref() == Some(f.key.as_str())))
                .map(|f| f.file_id)
                .collect();
            if files.is_empty() && *file_id != 0 {
                files.push(*file_id);
            }
            mods.push(SharedMod { model: model.clone(), item, files, name: m.name.chars().take(80).collect() });
        }
        if mods.is_empty() {
            return Err(Error::invalid(if left_out > 0 {
                "the mods that are on in this profile were all added from your own files, which cannot be shared"
            } else {
                "no mod is on in this profile, so there is nothing to share"
            }));
        }
        Ok((SharedProfile { dcmm: 1, name: profile.name.clone(), about: profile.description.clone(), mods }, left_out))
    }

    fn preview_mod(&self, m: &SharedMod) -> PreviewMod {
        let page = (m.model.to_ascii_lowercase(), m.item);
        let installed = self.mods.iter().find(|x| page_of(x).as_ref() == Some(&page));
        PreviewMod {
            model: m.model.clone(),
            item: m.item,
            files: m.files.clone(),
            name: installed.map(|x| x.name.clone()).filter(|_| m.name.is_empty()).unwrap_or_else(|| if m.name.is_empty() { format!("{} {}", m.model, m.item) } else { m.name.clone() }),
            installed: installed.is_some(),
        }
    }

    /// What importing a shared profile would bring.
    pub fn preview_share(&self, shared: &SharedProfile) -> Preview {
        Preview { name: shared.name.clone(), about: shared.about.clone(), mods: shared.mods.iter().map(|m| self.preview_mod(m)).collect() }
    }

    /// Makes a new profile from a shared one and switches to it. The mods the
    /// library has are on and in order at once; the others follow as they
    /// are downloaded (see [`Manager::apply_share_plan`]).
    pub fn import_share(&mut self, shared: &SharedProfile, name: &str) -> Result<Imported> {
        self.not_while_searching()?;
        let wanted = if name.trim().is_empty() { shared.name.as_str() } else { name };
        let profile_id = self.profiles.create(if wanted.trim().is_empty() { "Shared profile" } else { wanted }, None)?;
        self.profiles.describe(&profile_id, &shared.about)?;
        self.profiles.set_active(&profile_id)?;
        self.save_profiles()?;
        let plan = Plan { profile_id: profile_id.clone(), mods: shared.mods.iter().map(|m| (m.model.to_ascii_lowercase(), m.item)).collect(), made_at: util::now_unix() };
        util::write_json(&self.plan_file(), &plan)?;
        // What the library has already is switched on at once.
        let there: Vec<String> = plan.mods.iter().filter_map(|page| self.mods.iter().find(|m| page_of(m).as_ref() == Some(page)).map(|m| m.id.clone())).collect();
        self.apply_share_plan(&there);
        let missing: Vec<PreviewMod> = shared.mods.iter().map(|m| self.preview_mod(m)).filter(|m| !m.installed).collect();
        let profile_name = self.profiles.active().name.clone();
        log::info!("imported the shared profile \"{profile_name}\": {} mod(s), {} to download", shared.mods.len(), missing.len());
        Ok(Imported { profile_id, profile_name, missing })
    }

    /// The plan of an imported profile while it is open. One that is too old
    /// or whose profile was deleted is given up here.
    fn share_plan(&self) -> Option<Plan> {
        let file = self.plan_file();
        let plan = util::read_json::<Plan>(&file).ok().flatten()?;
        let expired = util::now_unix() - plan.made_at > PLAN_DAYS * 86_400;
        if expired || !self.profiles.profiles.iter().any(|p| p.id == plan.profile_id) {
            log::info!("the plan of an imported profile is given up ({})", if expired { "too old" } else { "its profile is gone" });
            let _ = util::remove_file_if_exists(&file);
            return None;
        }
        Some(plan)
    }

    /// Whether an imported profile still waits for the mod of this source.
    /// Such a mod is switched on when it arrives, whatever "Switch new mods
    /// on" says: the profile was asked for with it on.
    pub fn share_plan_awaits(&self, source: Option<&ModSource>) -> bool {
        let Some(ModSource::GameBanana { model, item_id, .. }) = source else { return false };
        let page = (model.to_ascii_lowercase(), *item_id);
        self.share_plan().is_some_and(|plan| plan.mods.contains(&page) && !self.mods.iter().any(|m| page_of(m).as_ref() == Some(&page)))
    }

    /// Brings an imported profile in line with what was shared, as far as its
    /// mods are there: they are put first, in the shared order. `turn_on`
    /// names the ones to switch on there as well: at the import all that the
    /// library has, afterwards the mod that just arrived (unless it is held
    /// back). The others keep their switch, so a mod the user switched off
    /// in the meantime stays off. Called after an import and after every
    /// install.
    pub fn apply_share_plan(&mut self, turn_on: &[String]) {
        let Some(plan) = self.share_plan() else { return };
        let file = self.plan_file();
        // The installed mod of each planned page, in the plan's order.
        let placed: Vec<Option<String>> = plan.mods.iter().map(|page| self.mods.iter().find(|m| page_of(m).as_ref() == Some(page)).map(|m| m.id.clone())).collect();
        let there: Vec<String> = placed.iter().flatten().cloned().collect();
        let Some(profile) = self.profiles.profiles.iter_mut().find(|p| p.id == plan.profile_id) else { return };
        let before = profile.entries.clone();
        let rest: Vec<ProfileEntry> = profile.entries.iter().filter(|e| !there.contains(&e.mod_id)).cloned().collect();
        let first: Vec<ProfileEntry> = there
            .iter()
            .map(|id| ProfileEntry { mod_id: id.clone(), enabled: turn_on.contains(id) || before.iter().any(|e| e.mod_id == *id && e.enabled) })
            .collect();
        profile.entries = first.into_iter().chain(rest).collect();
        if profile.entries != before {
            if let Err(e) = self.save_profiles() {
                log::warn!("the imported profile could not be saved: {e}");
                return;
            }
            log::info!("imported profile: {} of {} mod(s) are in place", there.len(), plan.mods.len());
        }
        if placed.iter().all(Option::is_some) {
            log::info!("imported profile: complete");
            let _ = util::remove_file_if_exists(&file);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ModMeta, Settings};
    use crate::testutil::{build_vpk, fake_game};

    struct World {
        dir: tempfile::TempDir,
        manager: Manager,
    }

    impl World {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let game = fake_game(&dir.path().join("steam"));
            let mut manager = Manager::open(dir.path().join("data")).unwrap();
            manager.update_settings(Settings { game_path: Some(game.root().display().to_string()), ..Settings::default() }).unwrap();
            World { dir, manager }
        }

        /// Installs a mod as if downloaded from the page `item`, or from a file with 0.
        fn add(&mut self, name: &str, item: u64) -> String {
            let file = self.dir.path().join(format!("{name}.vpk"));
            std::fs::write(&file, build_vpk(&[("x.txt", name.as_bytes())])).unwrap();
            let source = (item != 0).then(|| ModSource::GameBanana { model: "Mod".into(), item_id: item, file_id: item * 10, file_name: format!("{name}.zip"), file_added: 1, profile_url: String::new() });
            let meta = ModMeta { name: name.into(), source, ..Default::default() };
            self.manager.install_download(&file, meta, None, None, true).unwrap().id
        }

        fn order(&self) -> Vec<(String, bool)> {
            self.manager.profiles().active().entries.iter().map(|e| (self.manager.get_mod(&e.mod_id).unwrap().name.clone(), e.enabled)).collect()
        }
    }

    #[test]
    fn a_profile_survives_the_trip_through_a_code() {
        let mut w = World::new();
        let a = w.add("Alpha", 11);
        w.add("Local", 0);
        w.add("Beta", 22);
        let off = w.add("Off", 33);
        w.manager.set_enabled(&off, false).unwrap();
        let active = w.manager.profiles().active().id.clone();
        w.manager.edit_profile(&active, "Ranked", "No sounds").unwrap();
        let (shared, left_out) = w.manager.share_profile(&active).unwrap();
        assert_eq!(left_out, 1, "the mod from a file cannot be shared");
        assert_eq!(shared.mods.iter().map(|m| (m.name.as_str(), m.item, m.files.clone())).collect::<Vec<_>>(), [("Beta", 22, vec![220]), ("Alpha", 11, vec![110])], "on, in load order");
        let code = encode(&shared).unwrap();
        assert!(code.starts_with("DCMM1.") && code.len() < 300, "{code}");
        assert_eq!(decode(&code).unwrap(), shared);
        // Pasted with line breaks, in a code block, or as the file's text.
        let broken = format!("```{}\n{}```", &code[..40], &code[40..]);
        assert_eq!(decode(&broken).unwrap(), shared);
        assert_eq!(decode(&serde_json::to_string_pretty(&shared).unwrap()).unwrap(), shared);
        for bad in ["hello", "DCMM1.@@@", &code[..code.len() - 9], "{}", r#"{"dcmm":2,"name":"x","mods":[{"m":"Mod","i":1}]}"#, r#"{"dcmm":1,"name":"x","mods":[]}"#, r#"{"dcmm":1,"name":"x","mods":[{"m":"Evil","i":1}]}"#, r#"{"dcmm":1,"name":"x","mods":[{"m":"Mod","i":0}]}"#] {
            assert!(decode(bad).is_err(), "{bad}");
        }
        let twice = decode(r#"{"dcmm":1,"name":" A\u0007 ","about":"x\ny","mods":[{"m":"mod","i":5,"f":[0,7]},{"m":"Mod","i":5}]}"#).unwrap();
        assert_eq!((twice.name.as_str(), twice.about.as_str(), twice.mods.len(), twice.mods[0].model.as_str(), twice.mods[0].files.clone()), ("A", "x y", 1, "Mod", vec![7]));
        // Nothing to share.
        w.manager.set_enabled(&a, false).unwrap();
        let beta = w.manager.mods().iter().find(|m| m.name == "Beta").unwrap().id.clone();
        w.manager.set_enabled(&beta, false).unwrap();
        assert!(w.manager.share_profile(&active).unwrap_err().to_string().contains("your own files"));
    }

    #[test]
    fn an_import_makes_a_profile_and_puts_arriving_mods_in_their_place() {
        let mut w = World::new();
        w.add("Mine", 0);
        w.add("Beta", 22);
        let shared = SharedProfile {
            dcmm: 1,
            name: "Ranked".into(),
            about: "No sounds".into(),
            mods: [("Gamma", 33), ("Beta", 22), ("Alpha", 11)].iter().map(|(n, i)| SharedMod { model: "Mod".into(), item: *i, files: vec![i * 10], name: (*n).into() }).collect(),
        };
        let preview = w.manager.preview_share(&shared);
        assert_eq!(preview.mods.iter().map(|m| (m.name.as_str(), m.installed)).collect::<Vec<_>>(), [("Gamma", false), ("Beta", true), ("Alpha", false)]);

        let imported = w.manager.import_share(&shared, "").unwrap();
        assert_eq!(imported.profile_name, "Ranked");
        assert_eq!(imported.missing.iter().map(|m| m.item).collect::<Vec<_>>(), [33, 11]);
        assert_eq!(w.manager.profiles().active().id, imported.profile_id);
        assert_eq!(w.manager.profiles().active().description, "No sounds");
        assert_eq!(w.order(), [("Beta".into(), true), ("Mine".into(), false)], "what is there is on and first");

        // The others arrive in any order and land where the profile had them.
        let gamma = ModSource::GameBanana { model: "mod".into(), item_id: 33, file_id: 330, file_name: "g.zip".into(), file_added: 1, profile_url: String::new() };
        let stranger = ModSource::GameBanana { model: "Mod".into(), item_id: 99, file_id: 990, file_name: "s.zip".into(), file_added: 1, profile_url: String::new() };
        assert!(w.manager.share_plan_awaits(Some(&gamma)) && !w.manager.share_plan_awaits(Some(&stranger)) && !w.manager.share_plan_awaits(None));
        w.add("Alpha", 11);
        assert_eq!(w.order(), [("Beta".into(), true), ("Alpha".into(), true), ("Mine".into(), false)]);
        assert!(w.manager.plan_file().exists(), "one is still to come");
        // What the user switched off meanwhile stays off when the next one arrives.
        let beta = w.manager.mods().iter().find(|m| m.name == "Beta").unwrap().id.clone();
        w.manager.set_enabled(&beta, false).unwrap();
        w.add("Stranger", 99);
        w.add("Gamma", 33);
        assert_eq!(w.order()[..3], [("Gamma".into(), true), ("Beta".into(), false), ("Alpha".into(), true)]);
        assert!(!w.manager.plan_file().exists(), "complete");
        assert!(!w.manager.share_plan_awaits(Some(&gamma)), "it is there");
        // The same name again gets a number, and the old profile is as it was.
        let again = w.manager.import_share(&shared, "Ranked").unwrap();
        assert_eq!(again.profile_name, "Ranked (2)");
        assert!(again.missing.is_empty() && !w.manager.plan_file().exists());
        // A plan whose profile was deleted is given up.
        w.manager.import_share(&SharedProfile { mods: vec![SharedMod { model: "Mod".into(), item: 77, files: vec![], name: String::new() }], ..shared.clone() }, "Lost").unwrap();
        assert!(w.manager.plan_file().exists());
        let lost = w.manager.profiles().active().id.clone();
        w.manager.set_active_profile(&again.profile_id).unwrap();
        w.manager.delete_profile(&lost).unwrap();
        w.manager.apply_share_plan(&[]);
        assert!(!w.manager.plan_file().exists());
    }

    #[test]
    fn a_mod_that_arrives_held_back_takes_its_place_switched_off() {
        let mut w = World::new();
        let shared = SharedProfile {
            dcmm: 1,
            name: "Ranked".into(),
            about: String::new(),
            mods: [("Alpha", 11), ("Beta", 22)].iter().map(|(n, i)| SharedMod { model: "Mod".into(), item: *i, files: vec![], name: (*n).into() }).collect(),
        };
        w.manager.import_share(&shared, "").unwrap();
        // Deadlock runs: the app adds the mod switched off and marks it.
        let file = w.dir.path().join("Beta.vpk");
        std::fs::write(&file, build_vpk(&[("x.txt", b"beta")])).unwrap();
        let source = ModSource::GameBanana { model: "Mod".into(), item_id: 22, file_id: 220, file_name: "Beta.zip".into(), file_added: 1, profile_url: String::new() };
        let held = w.manager.install_download(&file, ModMeta { name: "Beta".into(), source: Some(source), ..Default::default() }, None, None, false).unwrap().id;
        w.manager.mark_held(&held).unwrap();
        assert_eq!(w.order(), [("Beta".into(), false)]);
        // The next arrival does not switch it on either.
        w.add("Alpha", 11);
        assert_eq!(w.order(), [("Alpha".into(), true), ("Beta".into(), false)]);
        // Deadlock is closed.
        assert_eq!(w.manager.release_held().unwrap(), ["Beta"]);
        assert_eq!(w.order(), [("Alpha".into(), true), ("Beta".into(), true)]);
    }
}
