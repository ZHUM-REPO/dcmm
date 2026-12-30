//! End-to-end scenarios for the library: install -> enable -> order -> deploy,
//! against a fake Deadlock install in a temp folder.

use crate::deploy::{self, MANIFEST_NAME};
use crate::linking::{self, Verdict};
use crate::manager::{InstallPlan, LinkRequest, Manager, ModPatch};
use crate::model::{
    InstalledMod, LinkKind, LocalModRequest, LocalPartRef, ModKind, ModMeta, NeededMod, ModSource, ReplaceRequest, Settings,
    UpdateInfo, VpkUnit,
};
use crate::recolored::{PaintFrom, PaintRequest};
use crate::testutil::{build_vpk, build_vpk_with, fake_game, write_zip};
use crate::health::FixChoice;
use crate::{util, GamePaths};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

struct World {
    dir: tempfile::TempDir,
    game: GamePaths,
    manager: Manager,
}

impl World {
    fn new() -> World {
        World::within(tempfile::tempdir().unwrap())
    }

    fn within(dir: tempfile::TempDir) -> World {
        let game = fake_game(dir.path());
        let mut manager = Manager::open(dir.path().join("data")).unwrap();
        manager
            .update_settings(Settings {
                game_path: Some(game.root().display().to_string()),
                ..Settings::default()
            })
            .unwrap();
        World { dir, game, manager }
    }

    fn reopen(&mut self) {
        self.manager = Manager::open(self.dir.path().join("data")).unwrap();
    }

    fn downloads(&self) -> PathBuf {
        let d = self.dir.path().join("downloads");
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// Writes `<name>.zip` containing one VPK with the given files.
    fn zip_with(&self, name: &str, files: &[(&str, &[u8])]) -> PathBuf {
        let path = self.downloads().join(format!("{name}.zip"));
        write_zip(&path, &[("pak01_dir.vpk", &build_vpk(files))]);
        path
    }

    fn install(&mut self, name: &str, files: &[(&str, &[u8])]) -> InstalledMod {
        let zip = self.zip_with(name, files);
        self.manager
            .install(
                &zip,
                ModMeta {
                    name: name.to_string(),
                    ..ModMeta::default()
                },
                None,
            )
            .unwrap()
    }

    /// `pakNN_dir.vpk` -> marker content of the first file inside, per slot.
    fn deployed(&self) -> Vec<(String, String)> {
        let addons = self.game.addons();
        let mut out: Vec<(String, String)> = fs::read_dir(&addons)
            .map(|r| r.flatten().collect::<Vec<_>>())
            .unwrap_or_default()
            .into_iter()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| crate::deploy::slot_of(n).is_some())
            .map(|n| {
                let bytes = fs::read(addons.join(&n)).unwrap();
                let dir = crate::vpk::read_directory(&addons.join(&n)).unwrap();
                let total: usize = dir.entries.iter().map(|e| e.size as usize).sum();
                let first = dir.entries[0].size as usize;
                let start = bytes.len() - total;
                (n, String::from_utf8_lossy(&bytes[start..start + first]).into_owned())
            })
            .collect();
        out.sort();
        out
    }

    fn active_order(&self) -> Vec<(String, bool)> {
        self.manager
            .profiles()
            .active()
            .entries
            .iter()
            .map(|e| {
                (
                    self.manager.get_mod(&e.mod_id).unwrap().name.clone(),
                    e.enabled,
                )
            })
            .collect()
    }
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

fn gb_source(item: u64, file: u64, name: &str, added: i64) -> ModSource {
    ModSource::GameBanana {
        model: "Mod".into(),
        item_id: item,
        file_id: file,
        file_name: name.into(),
        file_added: added,
        profile_url: format!("https://gamebanana.com/mods/{item}"),
    }
}

fn dir_entries(path: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(path)
        .map(|r| {
            r.flatten()
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

#[test]
fn install_describes_the_mod_and_enables_it_on_top() {
    let mut w = World::new();
    let m = w.install(
        "Neon Infernus",
        &[
            ("models/heroes_staging/inferno_v4/inferno.vmdl_c", b"neon"),
            ("materials/models/heroes_staging/inferno_v4/body.vmat_c", b"mat"),
        ],
    );
    assert_eq!(m.name, "Neon Infernus");
    assert_eq!(m.kind, ModKind::Skin);
    assert_eq!(m.hero.as_deref(), Some("Infernus"));
    assert!(m.is_skin());
    assert_eq!(m.units.len(), 1);
    assert_eq!(m.units[0].label, "pak01_dir.vpk");
    assert_eq!(m.units[0].entry_count, 2);
    assert_eq!(m.units[0].folders.get("models"), Some(&1));
    assert!(m.units[0].enabled && !m.has_variants);
    assert!(m.size > 0);
    assert!(matches!(m.source, ModSource::Local { .. }));
    assert!(m.id.starts_with("local-"));

    assert_eq!(w.active_order(), vec![("Neon Infernus".to_string(), true)]);
    // Stored under the mod's own folder, with a file index next to it.
    let stored = dir_entries(&w.manager.paths().mod_dir(&m.id));
    assert_eq!(stored, vec!["index.json", "u00_pak01_dir.vpk"]);
    // Nothing is left behind in temp or staging folders.
    assert!(dir_entries(&w.manager.paths().tmp_dir()).is_empty());
    assert_eq!(dir_entries(&w.manager.paths().mods_dir()).len(), 1);
}

#[test]
fn deploy_follows_load_order_and_toggles() {
    let mut w = World::new();
    let a = w.install("A", &[("x/a.txt", b"AAA")]);
    let b = w.install("B", &[("x/b.txt", b"BBB")]);
    let c = w.install("C", &[("x/c.txt", b"CCC")]);
    // Newest install has the highest priority.
    assert_eq!(
        w.active_order(),
        vec![("C".into(), true), ("B".into(), true), ("A".into(), true)]
    );
    assert!(!w.manager.deploy_status().unwrap().in_sync);

    let report = w.manager.deploy().unwrap();
    assert_eq!(report.deployed, 3);
    assert_eq!(
        w.deployed(),
        pairs(&[("pak01_dir.vpk", "CCC"), ("pak02_dir.vpk", "BBB"), ("pak03_dir.vpk", "AAA")])
    );
    assert!(w.manager.deploy_status().unwrap().in_sync);
    assert!(w.game.addons().join(MANIFEST_NAME).is_file());

    // Reorder: A first.
    w.manager
        .reorder(&[a.id.clone(), c.id.clone(), b.id.clone()])
        .unwrap();
    let report = w.manager.deploy().unwrap();
    assert_eq!(report.renamed, 3);
    assert_eq!(
        w.deployed(),
        pairs(&[("pak01_dir.vpk", "AAA"), ("pak02_dir.vpk", "CCC"), ("pak03_dir.vpk", "BBB")])
    );

    // Disable C: B moves up.
    w.manager.set_enabled(&c.id, false).unwrap();
    assert_eq!(w.manager.deploy_status().unwrap().pending, 2);
    w.manager.deploy().unwrap();
    assert_eq!(
        w.deployed(),
        pairs(&[("pak01_dir.vpk", "AAA"), ("pak02_dir.vpk", "BBB")])
    );

    w.manager.set_all_enabled(false).unwrap();
    w.manager.deploy().unwrap();
    assert!(w.deployed().is_empty());
    w.manager.set_all_enabled(true).unwrap();
    assert_eq!(w.manager.deploy().unwrap().deployed, 3);
}

#[test]
fn removing_a_mod_deletes_its_files_everywhere() {
    let mut w = World::new();
    let a = w.install("A", &[("x/a.txt", b"AAA")]);
    let b = w.install("B", &[("x/b.txt", b"BBB")]);
    w.manager.create_profile("Other", Some("default")).unwrap();
    w.manager.deploy().unwrap();

    w.manager.remove_mod(&a.id).unwrap();
    assert!(!w.manager.paths().mod_dir(&a.id).exists());
    assert!(w.manager.get_mod(&a.id).is_err());
    for profile in &w.manager.profiles().profiles {
        assert!(profile.position(&a.id).is_none());
        assert!(profile.position(&b.id).is_some());
    }
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "BBB")]));
    assert_eq!(w.manager.remove_mod("nope").unwrap_err().code(), "mod_not_found");

    assert_eq!(w.manager.clear_all().unwrap(), 1);
    assert!(w.manager.mods().is_empty());
    assert!(dir_entries(&w.manager.paths().mods_dir()).is_empty());
}

#[test]
fn variants_in_one_archive_enable_only_the_first() {
    let mut w = World::new();
    let red = build_vpk(&[("materials/skin.vmat_c", b"red")]);
    let blue = build_vpk(&[("materials/skin.vmat_c", b"blue")]);
    let zip = w.downloads().join("variants.zip");
    write_zip(
        &zip,
        &[("Red/pak01_dir.vpk", &red), ("Blue/pak01_dir.vpk", &blue), ("readme.txt", b"pick one")],
    );
    let m = w.manager.install(&zip, ModMeta::default(), None).unwrap();
    assert_eq!(m.name, "variants", "falls back to the file name");
    assert!(m.has_variants);
    assert_eq!(
        m.units.iter().map(|u| (u.label.as_str(), u.enabled)).collect::<Vec<_>>(),
        vec![("Red/pak01_dir.vpk", true), ("Blue/pak01_dir.vpk", false)]
    );
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "red")]));

    // Switch to the blue variant.
    w.manager.set_unit_enabled(&m.id, 1, true).unwrap();
    w.manager.set_unit_enabled(&m.id, 0, false).unwrap();
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "blue")]));

    // The last selected file cannot be switched off, and the state is intact.
    assert!(w.manager.set_unit_enabled(&m.id, 1, false).is_err());
    assert!(w.manager.get_mod(&m.id).unwrap().units[1].enabled);
    assert!(w.manager.set_unit_enabled(&m.id, 7, true).is_err());
}

#[test]
fn a_whole_selection_of_files_is_set_at_once() {
    let mut w = World::new();
    let red = build_vpk(&[("materials/skin.vmat_c", b"red")]);
    let blue = build_vpk(&[("materials/skin.vmat_c", b"blue")]);
    let gold = build_vpk(&[("materials/skin.vmat_c", b"gold")]);
    let zip = w.downloads().join("colors.zip");
    write_zip(
        &zip,
        &[("Red/pak01_dir.vpk", &red), ("Blue/pak01_dir.vpk", &blue), ("Gold/pak01_dir.vpk", &gold)],
    );
    let m = w.manager.install(&zip, ModMeta::default(), None).unwrap();
    assert_eq!(m.units.iter().map(|u| u.enabled).collect::<Vec<_>>(), [true, false, false]);

    // The picker's answer replaces the whole selection in one step.
    let chosen = w.manager.set_units(&m.id, &[false, false, true]).unwrap();
    assert_eq!(chosen.units.iter().map(|u| u.enabled).collect::<Vec<_>>(), [false, false, true]);
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "gold")]));

    // Nothing selected, or a list of the wrong length, changes nothing.
    assert!(w.manager.set_units(&m.id, &[false, false, false]).is_err());
    assert!(w.manager.set_units(&m.id, &[true, true]).is_err());
    assert!(w.manager.set_units("no-such-mod", &[true]).is_err());
    let kept = w.manager.get_mod(&m.id).unwrap();
    assert_eq!(kept.units.iter().map(|u| u.enabled).collect::<Vec<_>>(), [false, false, true]);
}

#[test]
fn the_vpks_inside_a_mod_can_be_put_in_another_order() {
    let mut w = World::new();
    let red = build_vpk(&[("materials/skin.vmat_c", b"red")]);
    let blue = build_vpk(&[("materials/skin.vmat_c", b"blue")]);
    let gold = build_vpk(&[("materials/other.vmat_c", b"gold")]);
    let zip = w.downloads().join("order.zip");
    write_zip(
        &zip,
        &[("Red/pak01_dir.vpk", &red), ("Blue/pak01_dir.vpk", &blue), ("Gold/pak01_dir.vpk", &gold)],
    );
    let m = w.manager.install(&zip, ModMeta::default(), None).unwrap();
    w.manager.set_units(&m.id, &[true, true, true]).unwrap();
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "red"), ("pak02_dir.vpk", "blue"), ("pak03_dir.vpk", "gold")]));
    // Red wins over blue where both change the same file.
    let wins = |w: &mut World| w.manager.conflicts().unwrap().len();
    assert_eq!(wins(&mut w), 0, "VPKs of one mod are not conflicts between mods");

    // Blue to the top: placed first, so blue wins now.
    let moved = w.manager.move_unit(&m.id, 1, 0).unwrap();
    assert_eq!(
        moved.units.iter().map(|u| u.label.as_str()).collect::<Vec<_>>(),
        ["Blue/pak01_dir.vpk", "Red/pak01_dir.vpk", "Gold/pak01_dir.vpk"]
    );
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "blue"), ("pak02_dir.vpk", "red"), ("pak03_dir.vpk", "gold")]));
    // The file list follows the new order, and so does a reopened library.
    let listed = w.manager.mod_files(&m.id, 10).unwrap();
    assert_eq!(listed.iter().map(|u| u.label.as_str()).collect::<Vec<_>>(), ["Blue/pak01_dir.vpk", "Red/pak01_dir.vpk", "Gold/pak01_dir.vpk"]);
    // ...with each VPK's own files: "blue" is 4 bytes, "red" 3.
    assert_eq!((listed[0].files[0].1, listed[1].files[0].1), (4, 3), "the file index moved along");
    w.reopen();
    assert_eq!(w.manager.get_mod(&m.id).unwrap().units[0].label, "Blue/pak01_dir.vpk");
    assert!(w.manager.move_unit(&m.id, 0, 3).is_err());
    assert!(w.manager.move_unit("no-such-mod", 0, 1).is_err());
}

#[test]
fn independent_vpks_in_one_archive_are_all_enabled() {
    let mut w = World::new();
    let model = build_vpk(&[("models/a.vmdl_c", b"model")]);
    let sound = build_vpk(&[("sounds/a.vsnd_c", b"sound")]);
    let zip = w.downloads().join("bundle.zip");
    write_zip(&zip, &[("pak01_dir.vpk", &model), ("pak02_dir.vpk", &sound)]);
    let m = w.manager.install(&zip, ModMeta::default(), None).unwrap();
    assert!(!m.has_variants);
    assert!(m.units.iter().all(|u| u.enabled));
    let report = w.manager.deploy().unwrap();
    assert_eq!(report.deployed, 2, "each VPK takes one slot");
    assert_eq!(
        w.deployed(),
        pairs(&[("pak01_dir.vpk", "model"), ("pak02_dir.vpk", "sound")])
    );
}

#[test]
fn conflicts_name_the_winner_by_load_order() {
    let mut w = World::new();
    let old = w.install("Old skin", &[("models/hero.vmdl_c", b"old"), ("a.txt", b"same")]);
    let new = w.install("New skin", &[("models/hero.vmdl_c", b"new"), ("a.txt", b"same")]);
    w.install("Unrelated", &[("sounds/x.vsnd_c", b"s")]);

    let conflicts = w.manager.conflicts().unwrap();
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].winner, new.id);
    assert_eq!(conflicts[0].loser, old.id);
    assert_eq!(conflicts[0].files, 1, "the byte-identical a.txt is not a conflict");
    assert_eq!(conflicts[0].examples, vec!["models/hero.vmdl_c"]);

    w.manager.reorder(&[old.id.clone(), new.id.clone()]).unwrap();
    assert_eq!(w.manager.conflicts().unwrap()[0].winner, old.id);

    w.manager.set_enabled(&old.id, false).unwrap();
    assert!(w.manager.conflicts().unwrap().is_empty(), "disabled mods cannot conflict");
}

#[test]
fn reinstalling_the_same_gamebanana_file_replaces_it() {
    let mut w = World::new();
    let zip = w.zip_with("skin_v1", &[("models/a.vmdl_c", b"v1")]);
    let meta = ModMeta {
        name: "Skin".into(),
        author: Some("modder".into()),
        hero: Some("Wraith".into()),
        source: Some(gb_source(500, 111, "skin_v1.zip", 100)),
        ..ModMeta::default()
    };
    let first = w.manager.install(&zip, meta.clone(), None).unwrap();
    assert_eq!(first.id, "gb-500-111");
    assert_eq!(first.hero.as_deref(), Some("Wraith"), "category hero beats detection");

    let again = w.manager.install(&zip, meta, None).unwrap();
    assert_eq!(again.id, first.id);
    assert_eq!(w.manager.mods().len(), 1);
    assert_eq!(w.manager.profiles().active().entries.len(), 1);

    // A different file of the same submission joins the entry of its page.
    let other_zip = w.zip_with("skin_alt", &[("models/b.vmdl_c", b"alt")]);
    let other = w
        .manager
        .install(
            &other_zip,
            ModMeta {
                name: "Skin".into(),
                source: Some(gb_source(500, 222, "skin_alt.zip", 150)),
                ..ModMeta::default()
            },
            None,
        )
        .unwrap();
    assert_eq!(other.id, "gb-500-111");
    assert_eq!(w.manager.mods().len(), 1);
    assert_eq!(other.files.iter().map(|f| f.file_id).collect::<Vec<_>>(), [111, 222]);
    assert_eq!(other.author.as_deref(), Some("modder"), "what is known about the page stays");
}

#[test]
fn updating_keeps_a_name_and_hero_the_user_chose() {
    let mut w = World::new();
    let v1 = w.zip_with("skin_v1", &[("models/heroes_staging/haze/a.vmdl_c", b"v1")]);
    let gb = |name: &str, file: u64| ModMeta {
        name: name.into(),
        hero: Some("Haze".into()),
        source: Some(gb_source(700, file, "skin.zip", 100)),
        ..ModMeta::default()
    };
    let edited = w.manager.install(&v1, gb("Noir Haze", 7001), None).unwrap();
    let untouched = w
        .manager
        .install(
            &w.zip_with("other_v1", &[("models/heroes_staging/haze/b.vmdl_c", b"o1")]),
            ModMeta {
                name: "Other skin".into(),
                hero: Some("Haze".into()),
                source: Some(gb_source(701, 7101, "other.zip", 100)),
                ..ModMeta::default()
            },
            None,
        )
        .unwrap();
    assert_ne!(edited.id, untouched.id);
    assert!(!edited.name_edited && !edited.hero_edited);

    // Saving the same values again is not an edit.
    let same = w
        .manager
        .patch_mod(
            &edited.id,
            ModPatch {
                name: Some("Noir Haze".into()),
                hero: Some("Haze".into()),
                ..ModPatch::default()
            },
        )
        .unwrap();
    assert!(!same.name_edited && !same.hero_edited);

    let patched = w
        .manager
        .patch_mod(
            &edited.id,
            ModPatch {
                name: Some("  My detective  ".into()),
                hero: Some(String::new()), // "not hero specific"
                ..ModPatch::default()
            },
        )
        .unwrap();
    assert_eq!(patched.name, "My detective");
    assert_eq!(patched.hero, None);
    assert!(patched.name_edited && patched.hero_edited);

    // The author publishes a new file under a new title.
    let v2 = w.zip_with("skin_v2", &[("models/heroes_staging/haze/a.vmdl_c", b"v2")]);
    let updated = w
        .manager
        .install(&v2, gb("Noir Haze REMASTERED", 7002), Some(&edited.id))
        .unwrap();
    assert_eq!(updated.name, "My detective", "the user's name survives the update");
    assert_eq!(updated.hero, None, "and so does the hero they chose");
    assert!(updated.name_edited && updated.hero_edited);

    // A mod the user never touched follows the new title.
    let other_v2 = w.zip_with("other_v2", &[("models/heroes_staging/haze/b.vmdl_c", b"o2")]);
    let followed = w
        .manager
        .install(
            &other_v2,
            ModMeta {
                name: "Other skin 2.0".into(),
                hero: Some("Haze".into()),
                source: Some(gb_source(701, 7102, "other.zip", 100)),
                ..ModMeta::default()
            },
            Some(&untouched.id),
        )
        .unwrap();
    assert_eq!(followed.name, "Other skin 2.0");
    assert_eq!(followed.hero.as_deref(), Some("Haze"));

    // The flags are saved with the library.
    w.reopen();
    let reloaded = w.manager.get_mod(&edited.id).unwrap();
    assert!(reloaded.name_edited && reloaded.hero_edited);
    assert_eq!(reloaded.name, "My detective");
}

#[test]
fn updating_keeps_position_selection_and_a_restorable_backup() {
    let mut w = World::new();
    let v1 = w.zip_with("skin_v1", &[("models/a.vmdl_c", b"version-1")]);
    let m = w
        .manager
        .install(
            &v1,
            ModMeta {
                name: "Skin".into(),
                version: Some("1.0".into()),
                source: Some(gb_source(500, 111, "skin_v1.zip", 100)),
                ..ModMeta::default()
            },
            None,
        )
        .unwrap();
    let other = w.install("Other", &[("x.txt", b"other")]);
    w.manager
        .patch_mod(
            &m.id,
            ModPatch {
                notes: Some("my favourite".into()),
                ..ModPatch::default()
            },
        )
        .unwrap();
    w.manager.deploy().unwrap();
    assert_eq!(
        w.deployed(),
        pairs(&[("pak01_dir.vpk", "other"), ("pak02_dir.vpk", "version-1")])
    );

    // Update in place.
    let v2 = w.zip_with("skin_v2", &[("models/a.vmdl_c", b"version-2!")]);
    let updated = w
        .manager
        .install(
            &v2,
            ModMeta {
                version: Some("2.0".into()),
                source: Some(gb_source(500, 333, "skin_v2.zip", 200)),
                ..ModMeta::default()
            },
            Some(&m.id),
        )
        .unwrap();
    assert_eq!(updated.id, m.id);
    assert_eq!(updated.name, "Skin", "name carried over");
    assert_eq!(updated.notes.as_deref(), Some("my favourite"));
    assert_eq!(updated.version.as_deref(), Some("2.0"));
    assert_eq!(updated.installed_at, m.installed_at);
    assert_eq!(updated.source.file().map(|f| f.0), Some(333));
    assert_eq!(
        w.active_order(),
        vec![("Other".into(), true), ("Skin".into(), true)],
        "position and enabled state are unchanged"
    );
    w.manager.deploy().unwrap();
    assert_eq!(
        w.deployed(),
        pairs(&[("pak01_dir.vpk", "other"), ("pak02_dir.vpk", "version-2!")])
    );

    // The old version is kept and can be restored (and that can be undone).
    let backups = w.manager.list_mod_backups();
    assert_eq!(backups.len(), 1);
    assert_eq!(backups[0].mod_id, m.id);
    assert_eq!(backups[0].version.as_deref(), Some("1.0"));
    assert!(backups[0].installed);

    let restored = w.manager.restore_mod_backup(&backups[0].id).unwrap();
    assert_eq!(restored.version.as_deref(), Some("1.0"));
    assert_eq!(restored.source.file().map(|f| f.0), Some(111));
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed()[1], ("pak02_dir.vpk".to_string(), "version-1".to_string()));
    let backups = w.manager.list_mod_backups();
    assert_eq!(backups.len(), 1, "v2 became the backup");
    assert_eq!(backups[0].version.as_deref(), Some("2.0"));

    w.manager.delete_mod_backup(&backups[0].id).unwrap();
    assert!(w.manager.list_mod_backups().is_empty());
    assert!(w.manager.restore_mod_backup("../../etc/x").is_err());
    let _ = other;
}

#[test]
fn what_a_write_that_was_cut_off_left_in_the_game_folder_goes() {
    let mut w = World::new();
    w.install("One", &[("a.txt", b"1")]);
    let left = [".gameinfo.gi.4000000001-7.tmp", "cfg/.autoexec.cfg.4000000001-1.tmp", "addons/..dcmm-deploy.json.4000000001-2.tmp"];
    let theirs = ["gameinfo.gi.tmp", ".gameinfo.gi.tmp", "cfg/.4000000001-1.txt"];
    for file in left.iter().chain(&theirs) {
        let file = w.game.citadel().join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, b"").unwrap();
    }
    w.manager.deploy().unwrap();
    assert!(left.iter().all(|file| !w.game.citadel().join(file).exists()));
    assert!(theirs.iter().all(|file| w.game.citadel().join(file).exists()), "what is not DCMM's stays");
}

#[test]
fn an_update_that_was_cut_off_is_put_right_at_the_next_start() {
    let mut w = World::new();
    let m = w.install("Skin", &[("a.txt", b"v1")]);
    let folder = w.manager.paths().mod_dir(&m.id);
    let name = folder.file_name().unwrap().to_string_lossy().into_owned();
    let aside = folder.with_file_name(format!(".replaced-{name}"));
    let entries = |w: &World| {
        let mut all: Vec<String> = fs::read_dir(w.manager.paths().mods_dir()).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        all.sort();
        all
    };
    let is_whole = |w: &World| w.manager.mods()[0].units.iter().all(|u| folder.join(&u.file).is_file());

    // Between the two moves: no files in the mod's place, half a new version beside it.
    fs::rename(&folder, &aside).unwrap();
    fs::create_dir_all(folder.with_file_name(".staging-s1")).unwrap();
    fs::write(folder.with_file_name(".staging-s1").join("u01_pak01_dir.vpk"), b"half").unwrap();
    w.reopen();
    assert_eq!(entries(&w), [name.as_str()]);
    assert!(is_whole(&w));

    // The new files were in place, but not yet in the library. Those of two
    // versions often have the same names.
    for new in ["u07_pak01_dir.vpk", "u00_pak01_dir.vpk"] {
        fs::rename(&folder, &aside).unwrap();
        fs::write(aside.join(".mod.json.4000000001-1.tmp"), b"half").unwrap();
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(new), b"new").unwrap();
        w.reopen();
        assert_eq!(entries(&w), [name.as_str()]);
        assert!(is_whole(&w) && !folder.join("u07_pak01_dir.vpk").exists() && !folder.join(".mod.json.4000000001-1.tmp").exists());
        assert_ne!(fs::read(folder.join("u00_pak01_dir.vpk")).unwrap(), b"new", "the version the library speaks of");
    }
    // Even of the same size. DCMM wrote down what the library had.
    for record in ["mod.json", "was.json"] {
        let old = fs::read(folder.join("u00_pak01_dir.vpk")).unwrap();
        fs::rename(&folder, &aside).unwrap();
        fs::write(aside.join(record), serde_json::to_vec(&w.manager.mods()[0]).unwrap()).unwrap();
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("u00_pak01_dir.vpk"), vec![7; old.len()]).unwrap();
        w.reopen();
        assert_eq!(entries(&w), [name.as_str()]);
        assert_eq!(fs::read(folder.join("u00_pak01_dir.vpk")).unwrap(), old);
        assert!(!folder.join(record).exists() && w.manager.list_mod_backups().is_empty());
    }

    // The library had them as well: the version before becomes a backup, which it was meant to be.
    fs::create_dir_all(&aside).unwrap();
    fs::write(aside.join("u00_pak01_dir.vpk"), b"old").unwrap();
    fs::write(aside.join("mod.json"), serde_json::to_vec(&InstalledMod { version: Some("0.9".into()), ..m.clone() }).unwrap()).unwrap();
    w.reopen();
    assert_eq!(entries(&w), [name.as_str()]);
    assert!(is_whole(&w));
    let backups = w.manager.list_mod_backups();
    assert_eq!((backups.len(), backups[0].version.as_deref()), (1, Some("0.9")));

    // A backup on its way back into the library is one again.
    let kept = w.manager.paths().backups_dir().join("mods").join(&backups[0].id);
    fs::rename(&kept, folder.with_file_name(".restoring-r1")).unwrap();
    w.reopen();
    assert_eq!(entries(&w), [name.as_str()]);
    assert_eq!(w.manager.list_mod_backups().len(), 1);
}

#[test]
fn what_is_half_deleted_or_half_made_is_not_put_back() {
    let mut w = World::new();
    let m = w.install("Skin", &[("a.txt", b"v1")]);
    w.manager.deploy().unwrap();
    let snapshot = w.manager.create_snapshot("whole").unwrap();
    let zip = w.zip_with("new", &[("a.txt", b"v2")]);
    w.manager.install(&zip, ModMeta { name: "Skin".into(), ..ModMeta::default() }, Some(&m.id)).unwrap();
    w.manager.deploy().unwrap();
    let (before, now) = (w.deployed(), w.manager.mods()[0].clone());
    let backups = w.manager.paths().backups_dir();

    // Their files are gone, the records are not: DCMM before 1.1.0.6 deleted in that order.
    let kept = w.manager.list_mod_backups()[0].id.clone();
    let hidden = |file: &Path| file.with_extension("away");
    let (a, b) = (backups.join("mods").join(&kept).join("u00_pak01_dir.vpk"), backups.join("snapshots").join(&snapshot.id).join("pak01_dir.vpk"));
    for file in [&a, &b] {
        fs::rename(file, hidden(file)).unwrap();
    }
    for error in [w.manager.restore_mod_backup(&kept).map(|_| ()), w.manager.restore_snapshot(&snapshot.id).map(|_| ())] {
        assert!(error.unwrap_err().to_string().contains("not whole any more"));
    }
    assert_eq!((w.deployed(), &w.manager.mods()[0]), (before, &now), "nothing was changed for them");
    for file in [&a, &b] {
        fs::rename(hidden(file), file).unwrap();
    }

    // Without its record a snapshot was never finished, or is being deleted.
    let half = backups.join("snapshots/half");
    fs::create_dir_all(&half).unwrap();
    fs::write(half.join("pak01_dir.vpk"), b"half").unwrap();
    // And the list of a mod's files was damaged.
    let list = w.manager.paths().mod_dir(&m.id).join("index.json");
    fs::write(&list, b"{ not whole").unwrap();
    w.reopen();
    assert!(!half.exists() && w.manager.list_snapshots().len() == 1);
    assert_eq!(w.manager.mod_files(&m.id, 10).unwrap()[0].files.len(), 1);
    assert!(fs::read_to_string(&list).unwrap().contains("a.txt"));
    w.manager.restore_mod_backup(&kept).unwrap();
    w.manager.restore_snapshot(&snapshot.id).unwrap();
}

/// The names of all files in a folder and in the folders in it, with what is in them.
fn everything_in(folder: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    for entry in util::entries(folder) {
        let (name, path) = (entry.file_name().to_string_lossy().into_owned(), entry.path());
        if path.is_dir() {
            out.extend(everything_in(&path).into_iter().map(|(inner, bytes)| (format!("{name}/{inner}"), bytes)));
        } else {
            out.insert(name, fs::read(path).unwrap());
        }
    }
    out
}

/// Does something again and again while the disk runs full at every write it
/// makes in turn, until it gets through. Whatever happened, DCMM shows what a new
/// start finds, and every mod in the library has its files.
fn on_a_disk_that_runs_full(what: &str, act: impl Fn(&mut World, &InstalledMod) -> crate::error::Result<()>) {
    for fine in 0.. {
        let mut w = World::new();
        let old = w.zip_with("first", &[("models/heroes_staging/haze/a.vmdl_c", b"1")]);
        let source = gb_source(7, 70, "first.zip", 1);
        let meta = ModMeta { name: "First".into(), source: Some(source), ..Default::default() };
        w.manager.install(&old, meta, None).unwrap();
        // Another file of its page, and a mod with two VPKs.
        let other = w.zip_with("first b", &[("models/heroes_staging/haze/b.vmdl_c", b"1b")]);
        let first = w.manager.install(&other, ModMeta { name: "First".into(), source: Some(gb_source(7, 72, "first b.zip", 1)), ..Default::default() }, None).unwrap();
        assert_eq!(first.files.len(), 2);
        let two = w.downloads().join("second.zip");
        write_zip(&two, &[("one_dir.vpk", &build_vpk(&[("models/b.vmdl_c", b"2")])), ("two_dir.vpk", &build_vpk(&[("models/b2.vmdl_c", b"2b")]))]);
        w.manager.install(&two, ModMeta { name: "Second".into(), ..Default::default() }, None).unwrap();
        w.manager.deploy().unwrap();
        fs::remove_file(w.dir.path().join("data/reserve.bin")).unwrap();
        util::full_disk::set(fine, 100);
        let result = act(&mut w, &first);
        let through = util::full_disk::set(0, 0) == 100;
        if let Err(e) = &result {
            assert_eq!(e.code(), "disk_full", "{what}, write {fine}: {e}");
            w.manager.take_back();
        }
        let mods = w.dir.path().join("data/mods");
        let state = |w: &World| {
            // A version that was replaced goes among the backups at the next start.
            let files: BTreeMap<_, _> = everything_in(&mods).into_iter().filter(|(name, _)| !name.starts_with(".replaced-")).collect();
            (w.manager.mods().to_vec(), w.manager.profiles().clone(), w.manager.settings().clone(), w.manager.fixes.clone(), files)
        };
        let seen = state(&w);
        w.reopen();
        let found = state(&w);
        // The list of what is in the VPKs is made again when it is not there.
        let vpks = |files: &BTreeMap<String, Vec<u8>>| files.iter().filter(|(name, _)| !name.ends_with("/index.json")).map(|(name, bytes)| (name.clone(), util::hex(&bytes[bytes.len().saturating_sub(4)..]))).collect::<Vec<_>>();
        assert_eq!(vpks(&seen.4), vpks(&found.4), "{what}, write {fine}: files");
        assert!(seen.4.iter().all(|(name, bytes)| found.4.get(name) == Some(bytes)), "{what}, write {fine}: a list of the files is wrong");
        assert_eq!((&seen.1, &seen.2, &seen.3), (&found.1, &found.2, &found.3), "{what}, write {fine}: profiles and settings");
        assert_eq!(seen.0, found.0, "{what}, write {fine}: mods");
        assert!(w.manager.mods().iter().all(|m| !w.manager.files_missing(m)), "{what}, write {fine}");
        let known: Vec<&str> = w.manager.mods().iter().map(|m| m.id.as_str()).collect();
        assert!(dir_entries(&mods).iter().all(|name| known.contains(&name.as_str())), "{what}, write {fine}: {:?}", dir_entries(&mods));
        if through {
            assert!(fine > 0 && result.is_ok(), "{what}: {result:?} after {fine} writes");
            return;
        }
        assert!(fine < 40, "{what} never gets through");
    }
}

/// With a small disk, real or virtual: DCMM_SMALL_DISK=V:\ cargo test -p dcmm-core really_full -- --ignored
#[test]
#[ignore = "fills up the disk that DCMM_SMALL_DISK names"]
fn a_disk_that_is_really_full() {
    let disk = std::env::var_os("DCMM_SMALL_DISK").expect("DCMM_SMALL_DISK is a folder on a small disk");
    let elsewhere = tempfile::tempdir().unwrap();
    let mut w = World::within(tempfile::tempdir_in(disk).unwrap());
    let mut noise = 1u32;
    let mut a_mod = |n: usize| {
        let bytes: Vec<u8> = (0..5_000_000).map(|_| { noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (noise >> 24) as u8 }).collect();
        let zip = elsewhere.path().join(format!("mod {n}.zip"));
        write_zip(&zip, &[("pak01_dir.vpk", &build_vpk(&[(&format!("sounds/s{n}.vsnd_c"), &bytes)]))]);
        zip
    };
    let mut installed = Vec::new();
    let refused = loop {
        let zip = a_mod(installed.len());
        match w.manager.install(&zip, ModMeta { name: format!("Mod {}", installed.len()), ..Default::default() }, None) {
            Ok(m) => installed.push(m.id),
            Err(e) => break e,
        }
        w.manager.deploy().unwrap();
        assert!(installed.len() < 60, "that disk is not small");
    };
    assert_eq!(refused.code(), "disk_full", "{refused}");
    assert_eq!(w.manager.mods().len(), installed.len());
    // Now to the last byte.
    let mut filler = fs::File::create(w.dir.path().join("filler")).unwrap();
    for size in [1 << 20, 1 << 16, 1 << 12, 1 << 9, 1] {
        while std::io::Write::write_all(&mut filler, &vec![7; size]).and_then(|()| filler.sync_all()).is_ok() {}
    }
    println!("{} mods, then full; {refused}", installed.len());
    let in_game = |w: &mut World| w.manager.deploy_status().map(|s| (s.in_sync, s.deployed));
    // DCMM still saves, and what goes out of the game makes room.
    w.manager.set_enabled(&installed[0], false).unwrap();
    w.manager.deploy().unwrap();
    assert_eq!(in_game(&mut w), Some((true, installed.len() - 1)));
    w.manager.remove_mod(&installed[1]).unwrap();
    w.manager.deploy().unwrap();
    w.manager.patch_mod(&installed[2], ModPatch { name: Some("Still here".into()), ..Default::default() }).unwrap();
    let state = (w.manager.mods().to_vec(), w.manager.profiles().clone());
    w.reopen();
    assert_eq!(state, (w.manager.mods().to_vec(), w.manager.profiles().clone()));
    assert_eq!(in_game(&mut w), Some((true, installed.len() - 2)));
    // There is room again: for the reserve, and for a mod.
    w.manager.remove_mod(&installed[3]).unwrap();
    w.manager.deploy().unwrap();
    let zip = a_mod(99);
    w.manager.install(&zip, ModMeta { name: "One more".into(), ..Default::default() }, None).unwrap();
}

#[test]
fn a_change_that_cannot_be_saved_is_taken_back() {
    on_a_disk_that_runs_full("switching a mod off", |w, m| w.manager.set_enabled(&m.id, false));
    on_a_disk_that_runs_full("switching all off", |w, _| w.manager.set_all_enabled(false));
    on_a_disk_that_runs_full("another order", |w, m| w.manager.reorder(&[w.manager.mods()[1].id.clone(), m.id.clone()]));
    on_a_disk_that_runs_full("a new profile", |w, _| w.manager.create_profile("Other", None).and_then(|id| w.manager.set_active_profile(&id)));
    on_a_disk_that_runs_full("a new name", |w, m| w.manager.patch_mod(&m.id, ModPatch { name: Some("Other".into()), ..Default::default() }).map(drop));
    on_a_disk_that_runs_full("a setting", |w, _| w.manager.update_settings(Settings { launch_options: "-novid".into(), ..w.manager.settings().clone() }));
    on_a_disk_that_runs_full("a choice about fixes", |w, m| w.manager.set_fix_choice(std::slice::from_ref(&m.id), FixChoice::Original));
    on_a_disk_that_runs_full("a mod that waits for the game", |w, m| w.manager.mark_held(&m.id).and_then(|()| w.manager.release_held().map(drop)));
    on_a_disk_that_runs_full("a group", |w, m| w.manager.set_groups(vec![crate::groups::Group { name: "Mine".into(), mods: vec![m.id.clone()], ..Default::default() }]));
    on_a_disk_that_runs_full("another order of the VPKs in a mod", |w, _| {
        let id = w.manager.mods()[1].id.clone();
        w.manager.move_unit(&id, 1, 0).map(drop)
    });
    on_a_disk_that_runs_full("the other file of a mod", |w, m| w.manager.use_file(&m.id, "70").map(drop));
    on_a_disk_that_runs_full("a page for a mod from disk that is there already", |w, _| {
        let id = w.manager.mods()[1].id.clone();
        let link = LinkRequest { source: gb_source(7, 0, "", 0), kind: LinkKind::Unverified, meta: ModMeta { name: "First".into(), ..Default::default() } };
        let merged = w.manager.link_mod(&id, link).and_then(|_| w.manager.merge_page_of(&id));
        if merged.is_err() {
            // Two entries of one page become one at the next start, if not now.
            util::full_disk::set(0, 0);
            w.reopen();
        }
        merged.map(drop)
    });
    on_a_disk_that_runs_full("a profile somebody shared", |w, _| {
        let shared = crate::share::SharedProfile { dcmm: 1, name: "Theirs".into(), about: String::new(), mods: vec![crate::share::SharedMod { model: "Mod".into(), item: 7, files: vec![70], name: "First".into() }] };
        w.manager.import_share(&shared, "").map(drop)
    });
    on_a_disk_that_runs_full("other files for a mod from disk", |w, _| {
        let path = w.downloads().join("other_dir.vpk");
        fs::write(&path, build_vpk(&[("models/b3.vmdl_c", b"3")])).unwrap();
        let part = LocalPartRef { label: "other_dir.vpk".into(), path: path.display().to_string() };
        w.manager.replace_local(&ReplaceRequest { id: w.manager.mods()[1].id.clone(), parts: vec![part], ..Default::default() }).map(drop)
    });
    on_a_disk_that_runs_full("taking a file of a mod away", |w, m| w.manager.remove_file(&m.id, "70").map(drop));
    on_a_disk_that_runs_full("taking a mod away", |w, m| w.manager.remove_mod(&m.id));
    on_a_disk_that_runs_full("taking all away", |w, _| w.manager.clear_all().map(drop));
    on_a_disk_that_runs_full("a new mod", |w, _| {
        let zip = w.zip_with("third", &[("models/c.vmdl_c", b"3")]);
        w.manager.install(&zip, ModMeta { name: "Third".into(), ..Default::default() }, None).map(drop)
    });
    on_a_disk_that_runs_full("a new version of a mod, and the old one back", |w, m| {
        let zip = w.zip_with("newer", &[("models/heroes_staging/haze/a.vmdl_c", b"newer"), ("models/more.vmdl_c", b"4")]);
        let meta = ModMeta { name: "First".into(), source: Some(gb_source(7, 71, "newer.zip", 2)), ..Default::default() };
        w.manager.install_download(&zip, meta, Some(&m.id), Some("72"), true)?;
        // The old version is kept as soon as it can be written down.
        let kept = w.manager.list_mod_backups().into_iter().next().ok_or(crate::error::Error::DiskFull { place: String::new() })?;
        w.manager.restore_mod_backup(&kept.id).map(drop)
    });
}

#[test]
fn a_damaged_list_of_mods_does_not_cost_the_library() {
    let mut w = World::new();
    w.install("One", &[("a.txt", b"1")]);
    w.install("Two", &[("b.txt", b"2")]);
    w.reopen();
    assert!(w.manager.damaged().is_empty());
    let file = w.manager.paths().library_file();
    fs::write(&file, b"[{\"id\": \"loc").unwrap();
    w.reopen();
    assert_eq!(w.manager.mods().len(), 2);
    assert_eq!(w.active_order().len(), 2, "the profile still has them");
    let damage = &w.manager.damaged()[0];
    assert!(damage.what == "mods" && damage.copy.is_some() && Path::new(&damage.kept).is_file());
    w.reopen();
    assert!(w.manager.damaged().is_empty(), "it is whole again");
}

#[test]
fn updates_without_backup_setting_keep_nothing() {
    let mut w = World::new();
    let mut settings = w.manager.settings().clone();
    settings.backup_before_update = false;
    w.manager.update_settings(settings).unwrap();
    let m = w.install("Skin", &[("a.txt", b"v1")]);
    let v2 = w.zip_with("v2", &[("a.txt", b"v2")]);
    w.manager.install(&v2, ModMeta::default(), Some(&m.id)).unwrap();
    assert!(w.manager.list_mod_backups().is_empty());
    assert!(w.manager.install(&v2, ModMeta::default(), Some("missing")).is_err());
}

#[test]
fn profiles_have_independent_selections() {
    let mut w = World::new();
    let a = w.install("A", &[("a.txt", b"AAA")]);
    w.install("B", &[("b.txt", b"BBB")]);
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed().len(), 2);

    let ranked = w.manager.create_profile("Ranked", None).unwrap();
    w.manager.set_active_profile(&ranked).unwrap();
    assert_eq!(w.manager.profiles().active().enabled_count(), 0);
    w.manager.deploy().unwrap();
    assert!(w.deployed().is_empty());

    w.manager.set_enabled(&a.id, true).unwrap();
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "AAA")]));

    // Mods installed while another profile is active arrive disabled elsewhere.
    let c = w.install("C", &[("c.txt", b"CCC")]);
    assert!(w.manager.profiles().active().is_enabled(&c.id));
    assert!(!w.manager.profiles().get("default").unwrap().is_enabled(&c.id));

    w.manager.set_active_profile("default").unwrap();
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed().len(), 2);

    w.manager.edit_profile(&ranked, "Comp", "").unwrap();
    w.manager.delete_profile(&ranked).unwrap();
    assert_eq!(w.manager.profiles().profiles.len(), 1);
}

#[test]
fn choosing_a_hero_skin_disables_the_others() {
    let mut w = World::new();
    let skin = |w: &mut World, name: &str, marker: &[u8]| {
        w.install(name, &[("models/heroes_staging/haze/haze.vmdl_c", marker)])
    };
    let one = skin(&mut w, "Haze One", b"one");
    let two = skin(&mut w, "Haze Two", b"two");
    let sound = w.install("Haze voice", &[("sounds/vo/haze/a.vsnd_c", b"vo")]);
    w.manager
        .patch_mod(&sound.id, ModPatch { hero: Some("Haze".into()), ..ModPatch::default() })
        .unwrap();
    let other_hero = w.install("Bebop", &[("models/heroes_staging/bebop/b.vmdl_c", b"bb")]);

    w.manager.select_hero_skin("haze", Some(&one.id)).unwrap();
    let active = w.manager.profiles().active();
    assert!(active.is_enabled(&one.id) && !active.is_enabled(&two.id));
    assert!(active.is_enabled(&sound.id), "non-skin mods for the hero are untouched");
    assert!(active.is_enabled(&other_hero.id));

    w.manager.select_hero_skin("Haze", Some(&two.id)).unwrap();
    let active = w.manager.profiles().active();
    assert!(!active.is_enabled(&one.id) && active.is_enabled(&two.id));

    w.manager.select_hero_skin("Haze", None).unwrap();
    let active = w.manager.profiles().active();
    assert!(!active.is_enabled(&one.id) && !active.is_enabled(&two.id));
    assert!(w.manager.select_hero_skin("Haze", Some("missing")).is_err());
}

#[test]
fn a_second_skin_can_be_on_and_says_what_both_change() {
    let mut w = World::new();
    let model = "models/heroes_staging/haze/haze.vmdl_c";
    let one = w.install("Haze One", &[(model, b"one"), ("materials/haze/coat.vtex_c", b"blue"), ("materials/haze/hat.vtex_c", b"hat")]);
    let two = w.install("Haze Two", &[(model, b"two"), ("materials/haze/coat.vtex_c", b"red")]);
    let gun = w.install("Haze Gun", &[("models/heroes_staging/haze/gun.vmdl_c", b"gun")]);
    let bebop = w.install("Bebop", &[("models/heroes_staging/bebop/b.vmdl_c", b"bb")]);
    let order = |w: &World| -> Vec<String> {
        w.manager.profiles().active().entries.iter().filter(|e| e.enabled).map(|e| w.manager.get_mod(&e.mod_id).unwrap().name.clone()).collect()
    };
    w.manager.reorder(&[bebop.id.clone(), one.id.clone(), gun.id.clone(), two.id.clone()]).unwrap();
    w.manager.select_hero_skin("Haze", None).unwrap();
    assert!(w.manager.skin_overlaps(&two.id).unwrap().is_empty(), "no other skin of the hero is on");

    w.manager.select_hero_skin("Haze", Some(&one.id)).unwrap();
    let found = w.manager.skin_overlaps(&two.id).unwrap();
    assert_eq!(found.len(), 1);
    let shared = &found[0];
    assert_eq!((shared.mod_id.as_str(), shared.files, shared.own, shared.theirs, shared.above), (one.id.as_str(), 2, 0, 1, true), "{shared:?}");
    assert_eq!(shared.models, ["haze"]);
    assert_eq!(w.manager.skin_overlaps(&gun.id).unwrap()[0].files, 0, "a weapon beside an outfit");
    assert!(w.manager.skin_overlaps(&bebop.id).unwrap().is_empty(), "another hero");

    // On top of the one that is on: it moves right above it, not to the top of all.
    w.manager.add_skin(&two.id, Some(true)).unwrap();
    assert_eq!(order(&w), ["Bebop", "Haze Two", "Haze One"]);
    let found = w.manager.conflicts().unwrap();
    assert_eq!((found[0].winner.as_str(), found[0].files), (two.id.as_str(), 2));
    // Below both, for one that stands between them.
    w.manager.add_skin(&gun.id, Some(false)).unwrap();
    assert_eq!(order(&w), ["Bebop", "Haze Two", "Haze One", "Haze Gun"]);
    // The other way round again, and without a word on the order.
    w.manager.add_skin(&two.id, Some(false)).unwrap();
    assert_eq!(order(&w), ["Bebop", "Haze One", "Haze Gun", "Haze Two"]);
    w.manager.set_enabled(&one.id, false).unwrap();
    w.manager.add_skin(&one.id, None).unwrap();
    assert_eq!(order(&w), ["Bebop", "Haze One", "Haze Gun", "Haze Two"], "the order is left alone");
    assert!(w.manager.add_skin("missing", None).is_err());
}

#[test]
fn unmanaged_vpks_are_respected_and_can_be_imported() {
    let mut w = World::new();
    let addons = w.game.addons();
    fs::create_dir_all(&addons).unwrap();
    fs::write(addons.join("pak05_dir.vpk"), build_vpk(&[("m.txt", b"manual")])).unwrap();

    w.install("A", &[("a.txt", b"AAA")]);
    let report = w.manager.deploy().unwrap();
    assert_eq!(report.unmanaged, vec!["pak05_dir.vpk"]);
    assert_eq!(
        w.deployed(),
        pairs(&[("pak01_dir.vpk", "AAA"), ("pak05_dir.vpk", "manual")])
    );

    let imported = w.manager.import_unmanaged(&["pak05_dir.vpk".to_string()]).unwrap();
    assert_eq!(imported[0].name, "Imported pak05");
    // The game has the same files in the same places, and now they are DCMM's.
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "AAA"), ("pak05_dir.vpk", "manual")]));
    let status = w.manager.deploy_status().unwrap();
    assert!(status.unmanaged.is_empty() && status.deployed == 2, "{status:?}");
    // What it had before the other still comes first.
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "AAA"), ("pak02_dir.vpk", "manual")]));
    assert!(w.manager.deploy_status().unwrap().in_sync);
    assert!(w.manager.import_unmanaged(&["pak01_dir.vpk".to_string()]).is_err(), "managed file");
    assert!(w.manager.import_unmanaged(&["../x.vpk".to_string()]).is_err());
}

/// A VPK in the game's folder whose file is in a numbered file beside it.
fn put_by_hand(w: &World, slot: u8, content: &str, chunk: bool) -> String {
    let addons = w.game.addons();
    fs::create_dir_all(&addons).unwrap();
    let whole = build_vpk(&[("same.txt", content.as_bytes())]);
    let name = format!("pak{slot:02}_dir.vpk");
    if chunk {
        // The content moves out: the entry names file 0 instead of the VPK itself.
        let end = whole.len() - content.len();
        let mut dir = whole[..end].to_vec();
        let at = dir.windows(2).rposition(|w| w == [0xff, 0x7f]).unwrap();
        dir[at..at + 2].copy_from_slice(&0u16.to_le_bytes());
        fs::write(addons.join(&name), dir).unwrap();
        fs::write(addons.join(format!("pak{slot:02}_000.vpk")), content).unwrap();
    } else {
        fs::write(addons.join(&name), whole).unwrap();
    }
    name
}

#[test]
fn mods_taken_over_stay_in_place_and_in_the_order_the_game_had() {
    let mut w = World::new();
    // Two that are on already, at 1 and 2; one is off.
    let one = w.install("One", &[("one.txt", b"1")]);
    let off = w.install("Off", &[("off.txt", b"0")]);
    let two = w.install("Two", &[("two.txt", b"2")]);
    w.manager.set_enabled(&off.id, false).unwrap();
    w.manager.reorder(&[one.id.clone(), off.id.clone(), two.id.clone()]).unwrap();
    w.manager.deploy().unwrap();
    // By hand: at 4, 7 (with a numbered file) and 9, all with the same file in them.
    let names: Vec<String> = [(4, "four", false), (7, "seven", true), (9, "nine", false)].iter().map(|(slot, what, chunk)| put_by_hand(&w, *slot, what, *chunk)).collect();
    let places = |w: &World| {
        let mut all: Vec<(String, Vec<u8>)> = util::entries(&w.game.addons()).into_iter().filter(|e| e.path().extension().is_some_and(|x| x == "vpk")).map(|e| (e.file_name().to_string_lossy().into_owned(), fs::read(e.path()).unwrap())).collect();
        all.sort();
        all
    };
    let before = places(&w);

    // Whichever is asked for first.
    let taken = w.manager.import_unmanaged(&[names[2].clone(), names[0].clone(), names[1].clone()]).unwrap();
    let id = |slot: &str| taken.iter().find(|m| m.name.ends_with(slot)).unwrap().id.clone();
    let order: Vec<String> = w.manager.profiles().active().entries.iter().map(|e| e.mod_id.clone()).collect();
    assert_eq!(order, [one.id.clone(), off.id, two.id, id("04"), id("07"), id("09")]);
    assert_eq!(places(&w), before, "nothing changed for the game");
    assert_eq!(taken.iter().find(|m| m.name.ends_with("07")).unwrap().units[0].chunks.len(), 1);
    assert!(w.manager.deploy_status().unwrap().unmanaged.is_empty());

    // "Apply" moves them up; the first of the three still wins.
    let report = w.manager.deploy().unwrap();
    assert_eq!((report.renamed, report.linked, report.copied, report.removed), (3, 0, 0, 0), "nothing is written again: {report:?}");
    let conflicts = w.manager.conflicts().unwrap();
    assert!(!conflicts.is_empty() && conflicts.iter().all(|c| c.winner == id("04") || c.winner == id("07")), "{conflicts:?}");
    // Off: its files leave the game, also the numbered one.
    w.manager.set_enabled(&id("07"), false).unwrap();
    w.manager.deploy().unwrap();
    assert_eq!(places(&w).len(), 4);
    assert!(util::entries(&w.manager.paths.tmp_dir()).is_empty(), "nothing is left behind");
}

#[test]
fn a_file_that_changes_or_is_no_vpk_is_not_taken_over() {
    let mut w = World::new();
    let addons = w.game.addons();
    let good = put_by_hand(&w, 3, "good", false);
    fs::write(addons.join("pak05_dir.vpk"), b"not a vpk").unwrap();

    // Somebody writes another one there while DCMM reads it.
    let one = w.manager.taking(std::slice::from_ref(&good)).unwrap().remove(0);
    assert_eq!((one.name.as_str(), one.size), ("pak03_dir.vpk", fs::metadata(addons.join(&good)).unwrap().len()));
    let mut said = 0;
    one.bring(&mut |bytes| said = bytes).unwrap();
    assert_eq!(said, one.size);
    fs::write(addons.join(&good), build_vpk(&[("same.txt", b"another, longer one")])).unwrap();
    let e = w.manager.take_over(&one).unwrap_err().to_string();
    assert!(e.contains("was changed or taken away"), "{e}");
    one.done();
    assert!(w.manager.mods().is_empty());

    // What is no VPK stays where it is, and nothing of it is in the library.
    assert!(w.manager.import_unmanaged(&["pak05_dir.vpk".into()]).is_err());
    assert!(addons.join("pak05_dir.vpk").is_file() && w.manager.mods().is_empty());
    let mut left = w.manager.deploy_status().unwrap().unmanaged;
    left.sort();
    assert_eq!(left, ["pak03_dir.vpk", "pak05_dir.vpk"]);

    // The one that changed can be taken over now, also as a copy of its own.
    let copies = Settings { deploy_method: crate::model::DeployMethod::Copy, ..w.manager.settings().clone() };
    w.manager.update_settings(copies).unwrap();
    let taken = w.manager.import_unmanaged(std::slice::from_ref(&good)).unwrap().remove(0);
    let own = w.manager.paths.mod_dir(&taken.id).join(&taken.units[0].file);
    let bytes = fs::read(addons.join(&good)).unwrap();
    assert_eq!(fs::read(&own).unwrap(), bytes);
    fs::write(addons.join(&good), b"somebody else's").unwrap();
    assert_eq!(fs::read(&own).unwrap(), bytes, "two files, not two names of one");
}

#[test]
fn a_numbered_file_that_does_not_belong_goes_with_the_rest() {
    let mut w = World::new();
    let addons = w.game.addons();
    // The VPK needs no numbered file, but there is one.
    let name = put_by_hand(&w, 6, "six", false);
    fs::write(addons.join("pak06_000.vpk"), b"left over").unwrap();
    let taken = w.manager.import_unmanaged(std::slice::from_ref(&name)).unwrap().remove(0);
    assert!(taken.units[0].chunks.is_empty());
    assert!(!addons.join("pak06_000.vpk").exists() && !addons.join(&name).exists());
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "six")]));
}

#[test]
fn unmanaged_vpks_can_be_reviewed_and_deleted_with_their_chunks() {
    let mut w = World::new();
    let addons = w.game.addons();
    fs::create_dir_all(&addons).unwrap();
    // A Haze skin placed by hand with a chunk file, and a file that is no VPK.
    let skin = build_vpk(&[("models/heroes_staging/haze/haze.vmdl_c", b"skin")]);
    fs::write(addons.join("pak05_dir.vpk"), &skin).unwrap();
    fs::write(addons.join("pak05_000.vpk"), b"chunk data").unwrap();
    fs::write(addons.join("pak07_dir.vpk"), b"not a vpk").unwrap();
    w.install("A", &[("a.txt", b"AAA")]);
    w.manager.deploy().unwrap();

    let found = w.manager.unmanaged_details().unwrap();
    assert_eq!(found.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["pak05_dir.vpk", "pak07_dir.vpk"]);
    let haze = &found[0];
    assert_eq!(haze.chunks, ["pak05_000.vpk"]);
    assert_eq!(haze.size, skin.len() as u64 + 10, "the directory file and its chunk");
    assert_eq!((haze.entries, haze.kind, haze.hero.as_deref()), (Some(1), Some(ModKind::Skin), Some("Haze")));
    assert!(haze.modified > 0 && haze.problem.is_none());
    assert!(haze.path.ends_with("pak05_dir.vpk"));
    let broken = &found[1];
    assert!(broken.problem.is_some() && broken.kind.is_none() && broken.entries.is_none());

    // A name that is not unmanaged is refused and nothing is deleted.
    assert!(w.manager.delete_unmanaged(&["pak05_dir.vpk".into(), "pak01_dir.vpk".into()]).is_err());
    assert!(w.manager.delete_unmanaged(&["../a.vpk".into()]).is_err());
    assert!(addons.join("pak05_dir.vpk").exists());
    assert_eq!(w.manager.delete_unmanaged(&["pak05_dir.vpk".into()]).unwrap(), 1);
    assert!(!addons.join("pak05_dir.vpk").exists() && !addons.join("pak05_000.vpk").exists());
    assert!(addons.join("pak07_dir.vpk").exists() && addons.join("pak01_dir.vpk").exists(), "the rest stays");
    assert_eq!(w.manager.deploy_status().unwrap().unmanaged, vec!["pak07_dir.vpk"]);
}

#[test]
fn a_chunk_file_the_manifest_owns_is_not_counted_as_part_of_an_unmanaged_vpk() {
    let mut w = World::new();
    let addons = w.game.addons();
    fs::create_dir_all(&addons).unwrap();
    w.install("A", &[("a.txt", b"AAA")]);
    w.manager.deploy().unwrap();
    // pak01 is DCMM's; a stray pak01_000.vpk next to a hand-placed pak01... cannot
    // happen (slot taken), so check the rule directly with the manifest.
    let mut manifest = deploy::load_manifest(&addons);
    manifest.units[0].files.push("pak09_000.vpk".into());
    fs::write(addons.join("pak09_000.vpk"), b"owned").unwrap();
    fs::write(addons.join("pak09_001.vpk"), b"stray").unwrap();
    assert_eq!(deploy::unmanaged_chunks(&addons, &manifest, 9), ["pak09_001.vpk"]);
    assert!(deploy::unmanaged_chunks(&addons, &manifest, 3).is_empty());
}

#[test]
fn local_vpks_are_previewed_then_added_as_one_mod_in_the_order_chosen() {
    let mut w = World::new();
    let folder = w.downloads().join("Haze Miku");
    fs::create_dir_all(folder.join("Red")).unwrap();
    fs::create_dir_all(folder.join("Blue")).unwrap();
    fs::write(folder.join("Red/pak01_dir.vpk"), build_vpk(&[("models/heroes_staging/haze/haze.vmdl_c", b"red")])).unwrap();
    fs::write(folder.join("Blue/pak01_dir.vpk"), build_vpk(&[("models/heroes_staging/haze/haze.vmdl_c", b"blue")])).unwrap();

    let preview = w.manager.preview_local(std::slice::from_ref(&folder)).unwrap();
    assert_eq!(preview.name, "Haze Miku");
    assert!(preview.archive.is_none());
    assert_eq!(preview.parts.iter().map(|p| p.label.as_str()).collect::<Vec<_>>(), ["Blue/pak01_dir.vpk", "Red/pak01_dir.vpk"]);
    assert_eq!((preview.kind, preview.hero.as_deref()), (Some(ModKind::Skin), Some("Haze")));
    assert_eq!((preview.parts[0].entries, preview.parts[0].chunks), (Some(1), 0));

    // Red first: it wins, and both stay on (chosen by hand, not alternatives).
    let red = &preview.parts[1];
    let blue = &preview.parts[0];
    let request = LocalModRequest {
        parts: vec![
            LocalPartRef { label: red.label.clone(), path: red.path.clone() },
            LocalPartRef { label: blue.label.clone(), path: blue.path.clone() },
        ],
        name: "  Miku pack ".into(),
        category: Some("Skins".into()),
        thumbnail: Some("data:image/jpeg;base64,AAAA".into()),
        description: Some(" ".into()),
        ..LocalModRequest::default()
    };
    let added = w.manager.add_local(&request, true).unwrap();
    assert!(added.failed.is_empty());
    let m = &added.mods[0];
    assert_eq!(m.name, "Miku pack");
    assert_eq!(m.units.iter().map(|u| (u.label.as_str(), u.enabled)).collect::<Vec<_>>(), [("Red/pak01_dir.vpk", true), ("Blue/pak01_dir.vpk", true)]);
    assert_eq!((m.category.as_deref(), m.hero.as_deref()), (Some("Skins"), Some("Haze")), "the hero is found when none is given");
    assert_eq!(m.thumbnail.as_deref(), Some("data:image/jpeg;base64,AAAA"));
    assert_eq!(m.description, None, "blank details are left out");
    assert!(matches!(&m.source, ModSource::Local { original_path } if original_path.ends_with("Red")));
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "red"), ("pak02_dir.vpk", "blue")]));
    assert!(folder.join("Red/pak01_dir.vpk").exists(), "the chosen files stay where they are");
}

#[test]
fn local_vpks_can_be_added_as_separate_mods_and_bad_requests_are_refused() {
    let mut w = World::new();
    let dir = w.downloads().join("loose");
    fs::create_dir_all(dir.join("Gold")).unwrap();
    fs::write(dir.join("haze_skin.vpk"), build_vpk(&[("models/heroes_staging/haze/a.vmdl_c", b"h")])).unwrap();
    fs::write(dir.join("Gold/pak03_dir.vpk"), build_vpk(&[("sounds/a.vsnd_c", b"g")])).unwrap();
    fs::write(dir.join("broken.vpk"), b"not a vpk").unwrap();
    let part = |label: &str, path: PathBuf| LocalPartRef { label: label.into(), path: path.display().to_string() };
    let request = LocalModRequest {
        parts: vec![
            part("haze_skin.vpk", dir.join("haze_skin.vpk")),
            part("Gold/pak03_dir.vpk", dir.join("Gold/pak03_dir.vpk")),
            part("broken.vpk", dir.join("broken.vpk")),
        ],
        hero: Some("Haze".into()),
        separate: true,
        ..LocalModRequest::default()
    };
    let added = w.manager.add_local(&request, false).unwrap();
    assert_eq!(added.mods.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["haze_skin", "Gold"]);
    assert!(added.mods.iter().all(|m| m.hero.as_deref() == Some("Haze")), "the details apply to every mod");
    assert_eq!(added.failed.len(), 1);
    assert_eq!(added.failed[0].0, "broken.vpk");
    assert!(w.manager.profiles().active().entries.iter().all(|e| !e.enabled), "added switched off when asked");

    let named = |name: &str| LocalModRequest { name: name.into(), parts: request.parts[..1].to_vec(), ..LocalModRequest::default() };
    assert!(w.manager.add_local(&named(" "), true).is_err(), "one mod needs a name");
    let with_archive = LocalModRequest { archive: Some("x.zip".into()), ..named("A") };
    assert!(w.manager.add_local(&with_archive, true).is_err(), "an archive goes alone");
    let bad_cover = LocalModRequest { thumbnail: Some("https://example.com/a.png".into()), ..named("A") };
    assert!(w.manager.add_local(&bad_cover, true).is_err(), "only a picture made by the interface");
    assert!(w.manager.add_local(&LocalModRequest { name: "A".into(), ..LocalModRequest::default() }, true).is_err());

    // An archive is shown as one and added on its own.
    let zip = w.zip_with("Neon Infernus", &[("models/heroes_staging/inferno_v4/inferno.vmdl_c", b"n")]);
    let preview = w.manager.preview_local(std::slice::from_ref(&zip)).unwrap();
    assert_eq!((preview.archive.is_some(), preview.parts.len(), preview.name.as_str()), (true, 0, "Neon Infernus"));
    let added = w.manager.add_local(&LocalModRequest { archive: preview.archive, name: "Neon".into(), ..LocalModRequest::default() }, true).unwrap();
    assert_eq!((added.mods[0].name.as_str(), added.mods[0].hero.as_deref()), ("Neon", Some("Infernus")));
}

#[test]
fn a_local_mods_files_can_be_replaced_and_it_keeps_its_details_place_and_state() {
    let mut w = World::new();
    let local = w.install("Old skin", &[("models/heroes_staging/haze/a.vmdl_c", b"old")]);
    let other = w.install("Other", &[("b.txt", b"other")]);
    w.manager.patch_mod(&local.id, ModPatch { name: Some("My Haze".into()), notes: Some("keep me".into()), ..ModPatch::default() }).unwrap();
    w.manager.set_enabled(&local.id, false).unwrap();
    let order = |w: &World| w.manager.profiles().active().entries.iter().map(|e| e.mod_id.clone()).collect::<Vec<_>>();
    let before = order(&w);

    let dir = w.downloads().join("new files");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("v2_dir.vpk"), build_vpk(&[("models/heroes_staging/haze/a.vmdl_c", b"new")])).unwrap();
    fs::write(dir.join("extra.vpk"), build_vpk(&[("c.txt", b"extra")])).unwrap();
    let part = |label: &str| LocalPartRef { label: label.into(), path: dir.join(label).display().to_string() };
    let request = ReplaceRequest { id: local.id.clone(), parts: vec![part("v2_dir.vpk"), part("extra.vpk")], ..ReplaceRequest::default() };
    let replaced = w.manager.replace_local(&request).unwrap();
    assert_eq!(replaced.id, local.id);
    assert_eq!((replaced.name.as_str(), replaced.notes.as_deref()), ("My Haze", Some("keep me")));
    assert_eq!(replaced.units.iter().map(|u| u.label.as_str()).collect::<Vec<_>>(), ["v2_dir.vpk", "extra.vpk"]);
    assert!(matches!(&replaced.source, ModSource::Local { original_path } if original_path.ends_with("new files")));
    assert_eq!(order(&w), before, "same place in the load order");
    assert!(!w.manager.profiles().active().entries.iter().find(|e| e.mod_id == local.id).unwrap().enabled, "still off");
    assert_eq!(w.manager.list_mod_backups().len(), 1, "the old files are kept as a backup");
    w.manager.set_enabled(&local.id, true).unwrap();
    w.manager.deploy().unwrap();
    let shown: Vec<String> = w.deployed().into_iter().map(|(_, marker)| marker).collect();
    assert!(shown.contains(&"new".to_string()) && !shown.contains(&"old".to_string()), "{shown:?}");

    // A GameBanana mod changes with its updates; bad requests are refused.
    let gb = w
        .manager
        .install(&w.zip_with("Store mod", &[("d.txt", b"gb")]), ModMeta { name: "Store mod".into(), source: Some(gb_source(5, 6, "store.zip", 1)), ..ModMeta::default() }, None)
        .unwrap();
    let to = |id: &str| ReplaceRequest { id: id.into(), parts: request.parts[..1].to_vec(), ..ReplaceRequest::default() };
    assert!(w.manager.replace_local(&to(&gb.id)).unwrap_err().to_string().contains("comes from GameBanana"));
    assert!(w.manager.replace_local(&to("missing")).is_err());
    assert!(w.manager.replace_local(&ReplaceRequest { id: other.id.clone(), ..ReplaceRequest::default() }).is_err());
    let both = ReplaceRequest { archive: Some("x.zip".into()), ..to(&other.id) };
    assert!(w.manager.replace_local(&both).is_err());
    // An archive replaces the files on its own.
    let zip = w.zip_with("Other v2", &[("b.txt", b"other v2")]);
    let replaced = w.manager.replace_local(&ReplaceRequest { id: other.id.clone(), archive: Some(zip.display().to_string()), ..ReplaceRequest::default() }).unwrap();
    assert_eq!((replaced.name.as_str(), replaced.units.len()), ("Other", 1));
}

#[test]
fn a_skipped_update_is_not_offered_again_but_a_newer_file_is() {
    let mut w = World::new();
    let zip = w.zip_with("Skin", &[("a.txt", b"v1")]);
    let m = w.manager.install(&zip, ModMeta { name: "Skin".into(), source: Some(gb_source(40, 1, "skin.zip", 1)), ..ModMeta::default() }, None).unwrap();
    let update = |file_id: u64| UpdateInfo {
        file_id,
        file_name: format!("skin_{file_id}.zip"),
        file_added: 100 + file_id as i64,
        file_size: 10,
        download_url: format!("https://gamebanana.com/dl/{file_id}"),
        version: None,
        checked_at: 1,
        md5: None,
        remote: None,
    };
    assert!(w.manager.skip_update(&m.id).is_err(), "nothing to skip yet");
    w.manager.set_update(&m.id, Some(update(7))).unwrap();
    assert_eq!(w.manager.get_mod(&m.id).unwrap().update.as_ref().map(|u| u.file_id), Some(7), "the mod shows its file's update");
    w.manager.skip_update(&m.id).unwrap();
    let get = |w: &World| w.manager.get_mod(&m.id).unwrap().clone();
    assert_eq!((get(&w).update, get(&w).files[0].update.clone(), get(&w).files[0].skipped_update), (None, None, Some(7)));
    // The next check finds the same file: still skipped, also after a restart.
    w.manager.set_update(&m.id, Some(update(7))).unwrap();
    assert_eq!(get(&w).update, None);
    w.reopen();
    w.manager.set_update(&m.id, Some(update(7))).unwrap();
    assert_eq!(get(&w).update, None, "the skip is saved");
    // A newer file is offered.
    w.manager.set_update(&m.id, Some(update(8))).unwrap();
    assert_eq!(get(&w).update.map(|u| u.file_id), Some(8));
    // Installing the file ends the skip.
    let zip = w.zip_with("Skin v2", &[("a.txt", b"v2")]);
    w.manager.install(&zip, ModMeta { source: Some(gb_source(40, 8, "skin_8.zip", 108)), ..ModMeta::default() }, Some(&m.id)).unwrap();
    assert_eq!((get(&w).files[0].file_id, get(&w).files[0].skipped_update, get(&w).update), (8, None, None));
    // A mod from disk has no page to update from: nothing is recorded.
    let local = w.install("Local", &[("b.txt", b"x")]);
    w.manager.set_update(&local.id, Some(update(9))).unwrap();
    assert_eq!(w.manager.get_mod(&local.id).unwrap().update, None);
    assert!(w.manager.skip_update(&local.id).is_err());
}

#[test]
fn a_mods_files_in_the_game_folder_can_be_found() {
    let mut w = World::new();
    let a = w.install("A", &[("a.txt", b"a")]);
    let b = w.install("B", &[("b.txt", b"b")]);
    w.manager.deploy().unwrap();
    let found = w.manager.deployed_paths(&b.id).unwrap();
    assert_eq!(found.len(), 1);
    assert!(found[0].starts_with(w.game.addons()) && found[0].is_file());
    assert_ne!(found, w.manager.deployed_paths(&a.id).unwrap());
    w.manager.set_enabled(&b.id, false).unwrap();
    w.manager.deploy().unwrap();
    assert!(w.manager.deployed_paths(&b.id).unwrap().is_empty(), "switched off: not in the game folder");
    assert!(w.manager.deployed_paths("missing").is_err());
}

#[test]
fn the_library_is_exported_as_an_interchange_bundle() {
    use crate::interchange::{self, Document, ExportOptions, IxCrosshair, Origin};
    let mut w = World::new();
    let store = w
        .manager
        .install(&w.zip_with("Store skin", &[("a.txt", b"store")]), ModMeta { name: "Store skin".into(), source: Some(gb_source(5, 6, "store.zip", 1)), ..ModMeta::default() }, None)
        .unwrap();
    let red = build_vpk(&[("materials/skin.vmat_c", b"red")]);
    let blue = build_vpk(&[("materials/skin.vmat_c", b"blue")]);
    let zip = w.downloads().join("variants.zip");
    write_zip(&zip, &[("Red/pak01_dir.vpk", &red), ("Blue/pak01_dir.vpk", &blue)]);
    let variants = w.manager.install(&zip, ModMeta { name: "Haze: Variants!".into(), ..ModMeta::default() }, None).unwrap();
    let off = w.install("Switched off", &[("c.txt", b"off")]);
    w.manager.set_enabled(&off.id, false).unwrap();
    let gone = w.install("Gone", &[("d.txt", b"gone")]);
    fs::remove_dir_all(w.manager.paths().mod_dir(&gone.id)).unwrap();
    w.manager.create_profile("Ranked", None).unwrap();

    let out = w.dir.path().join("exports");
    fs::create_dir_all(&out).unwrap();
    let crosshair = IxCrosshair { key: "crosshair:dot".into(), name: "Dot".into(), active: false, convars: [("citadel_crosshair_pip_gap".to_string(), "4".to_string())].into() };
    let options = ExportOptions { profiles: true, crosshairs: Some(vec![crosshair]), manager_version: "0.44.0".into() };
    let summary = interchange::export(&w.manager, &out, &options).unwrap();
    assert_eq!((summary.mods, summary.profiles, summary.crosshairs), (3, 2, 1));
    assert_eq!(summary.skipped, ["Gone: its files are missing"]);
    let folder = PathBuf::from(&summary.folder);
    assert!(folder.file_name().unwrap().to_string_lossy().starts_with("deadlock-mods-export-"));

    let doc: Document = serde_json::from_slice(&fs::read(folder.join(interchange::MANIFEST)).unwrap()).unwrap();
    assert_eq!((doc.format.as_str(), doc.version), (interchange::FORMAT, 1));
    assert_eq!(doc.contents, ["mods", "profiles", "crosshairs"]);
    assert_eq!(doc.source.as_ref().unwrap().profile_name.as_deref(), Some("Default"));
    assert_eq!(doc.warnings.len(), 1);
    // The active profile's order: newest installs first in DCMM.
    let names: Vec<&str> = doc.mods.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["Switched off", "Haze: Variants!", "Store skin"]);
    let by_name = |n: &str| doc.mods.iter().find(|m| m.name == n).unwrap();
    assert_eq!(by_name("Store skin").key, "gamebanana:mod:5");
    assert!(matches!(&by_name("Store skin").origin, Origin::GameBanana { submission_id, file_id: Some(6), .. } if submission_id == "5"));
    assert_eq!(by_name("Store skin").link.as_deref(), Some("https://gamebanana.com/mods/5"));
    assert_eq!(by_name("Switched off").key, format!("local:{}", off.id));
    assert!(!by_name("Switched off").enabled && by_name("Store skin").enabled);
    assert_eq!(by_name("Store skin").extensions[interchange::MANAGER_ID]["modId"], store.id.as_str());
    // Variants: one folder each, the one not in use unselected.
    let files = &by_name("Haze: Variants!").files;
    assert_eq!(files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>(), ["files/0001-haze_variants/00/pak01_dir.vpk", "files/0001-haze_variants/01/pak01_dir.vpk"]);
    assert_eq!(files.iter().map(|f| f.is_selected()).collect::<Vec<_>>(), [true, false]);
    for f in files {
        let bytes = fs::read(folder.join(&f.path)).unwrap();
        let hash: String = <sha2::Sha256 as sha2::Digest>::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!((f.sha256.as_deref(), f.size), (Some(hash.as_str()), Some(bytes.len() as u64)));
    }
    let _ = variants;
    // Profiles refer to mods by key; the missing mod is in none of them.
    assert_eq!(doc.profiles.len(), 2);
    let default = doc.profiles.iter().find(|p| p.active).unwrap();
    assert_eq!(default.mods.len(), 3);
    assert!(default.mods.iter().any(|e| e.mod_key == format!("local:{}", off.id) && !e.enabled));
    assert_eq!(doc.crosshairs[0].convars["citadel_crosshair_pip_gap"], "4");

    // Without profiles and crosshairs the sections are left out.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let plain = interchange::export(&w.manager, &out, &ExportOptions { manager_version: "x".into(), ..ExportOptions::default() }).unwrap();
    let doc: Document = serde_json::from_slice(&fs::read(PathBuf::from(&plain.folder).join(interchange::MANIFEST)).unwrap()).unwrap();
    assert_eq!((doc.contents.as_slice(), doc.profiles.len()), (&["mods".to_string()][..], 0));
}

#[test]
fn an_exported_bundle_imports_into_another_library_and_importing_again_adds_nothing() {
    use crate::interchange::{self, ExportOptions, ImportOptions, ImportStatus};
    // The library to move.
    let mut from = World::new();
    from.manager
        .install(&from.zip_with("Store skin", &[("a.txt", b"store")]), ModMeta { name: "Store skin".into(), hero: Some("Haze".into()), source: Some(gb_source(5, 6, "store.zip", 1)), ..ModMeta::default() }, None)
        .unwrap();
    // Another file of the same submission is a second file of its entry.
    from.manager
        .install(
            &from.zip_with("Store skin alt", &[("b.txt", b"alt")]),
            ModMeta { name: "Store skin".into(), source: Some(gb_source(5, 8, "alt.zip", 2)), file_label: Some("Alt colors".into()), ..ModMeta::default() },
            None,
        )
        .unwrap();
    let zip = from.downloads().join("variants.zip");
    write_zip(&zip, &[("Red/pak01_dir.vpk", &build_vpk(&[("materials/s.vmat_c", b"red")])), ("Blue/pak01_dir.vpk", &build_vpk(&[("materials/s.vmat_c", b"blue")]))]);
    from.manager.install(&zip, ModMeta { name: "Variants".into(), ..ModMeta::default() }, None).unwrap();
    let off = from.install("Switched off", &[("c.txt", b"off")]);
    from.manager.set_enabled(&off.id, false).unwrap();
    let ranked = from.manager.create_profile("Ranked", None).unwrap();
    from.manager.set_active_profile(&ranked).unwrap();
    from.manager.set_enabled(&off.id, true).unwrap();
    from.manager.set_active_profile("default").unwrap();
    let out = from.dir.path().join("exports");
    fs::create_dir_all(&out).unwrap();
    let summary = interchange::export(&from.manager, &out, &ExportOptions { profiles: true, manager_version: "t".into(), ..ExportOptions::default() }).unwrap();

    // Another library that already has a mod of its own, and in its game
    // folder a copy of one of the bundle's VPKs that another manager left.
    let mut to = World::new();
    let mine = to.install("Mine", &[("m.txt", b"mine")]);
    let bundle = interchange::read_bundle(Path::new(&summary.folder)).unwrap();
    let red = bundle.document.mods.iter().find(|m| m.name == "Variants").unwrap().files[0].clone();
    fs::create_dir_all(to.game.addons()).unwrap();
    fs::copy(Path::new(&summary.folder).join(&red.path), to.game.addons().join("pak90_dir.vpk")).unwrap();
    fs::write(to.game.addons().join("pak91_dir.vpk"), b"same size?").unwrap();
    assert!(bundle.notes.is_empty(), "{:?}", bundle.notes);
    let preview = interchange::preview_import(&to.manager, &bundle);
    let listed: Vec<(&str, ImportStatus)> = preview.mods.iter().map(|m| (m.name.as_str(), m.status)).collect();
    assert_eq!(listed.len(), 3, "{listed:?}");
    assert!(listed.iter().all(|(_, s)| *s == ImportStatus::New), "{listed:?}");
    assert_eq!(preview.profiles.iter().map(|p| (p.name.as_str(), p.into.as_deref())).collect::<Vec<_>>(), [("Default", Some("Default")), ("Ranked", None)]);
    let keys: Vec<String> = preview.mods.iter().map(|m| m.key.clone()).collect();
    let result = interchange::import(&mut to.manager, &bundle, &ImportOptions { keys: keys.clone(), profiles: true, crosshairs: false }).unwrap();
    let get = |w: &World, name: &str| w.manager.mods().iter().find(|m| m.name == name).unwrap().clone();
    assert_eq!(result.imported.len(), 3, "{result:?}");
    assert!(result.skipped.is_empty() && result.failed.is_empty());
    assert_eq!((result.profiles_created.as_slice(), result.profiles_updated.as_slice()), (&["Ranked".to_string()][..], &["Default".to_string()][..]));
    assert_eq!(result.strays, ["pak90_dir.vpk"], "the leftover copy is found, the other unmanaged file is not");
    assert_eq!(result.local, 2);

    // Its own mod first, then the bundle's in the bundle's order and states.
    let order = to.active_order();
    assert_eq!(order[0], ("Mine".into(), true));
    assert_eq!(order[1..], from.active_order()[..], "the exported order and states");
    let store = get(&to, "Store skin");
    assert!(matches!(&store.source, ModSource::GameBanana { item_id: 5, file_id: 6, profile_url, .. } if profile_url == "https://gamebanana.com/mods/5"));
    assert_eq!(store.hero.as_deref(), Some("Haze"));
    // Both files of the page are there, each with its VPK, as in the library it came from.
    assert_eq!(
        store.files.iter().map(|f| (f.key.as_str(), f.file_id, f.file_name.as_str(), f.label.as_deref())).collect::<Vec<_>>(),
        [("6", 6, "store.zip", None), ("8", 8, "alt.zip", Some("Alt colors"))]
    );
    assert_eq!(store.units.iter().map(|u| (u.part.as_deref(), u.enabled)).collect::<Vec<_>>(), [(Some("6"), true), (Some("8"), true)]);
    let variants = get(&to, "Variants");
    assert_eq!(variants.units.iter().map(|u| u.enabled).collect::<Vec<_>>(), [true, false], "the unused variant stays off");
    assert_eq!(variants.units.iter().map(|u| u.label.as_str()).collect::<Vec<_>>(), ["Red/pak01_dir.vpk", "Blue/pak01_dir.vpk"], "DCMM's own export keeps the parts' names");
    let ranked_to = to.manager.profiles().profiles.iter().find(|p| p.name == "Ranked").unwrap().clone();
    let switched = get(&to, "Switched off");
    assert!(ranked_to.is_enabled(&switched.id), "on in Ranked as in the bundle");
    assert!(get(&to, "Mine").id == mine.id);
    to.manager.deploy().unwrap();

    // Importing the same bundle again adds nothing.
    let preview = interchange::preview_import(&to.manager, &bundle);
    assert!(preview.mods.iter().all(|m| m.status == ImportStatus::InLibrary), "{:?}", preview.mods);
    let again = interchange::import(&mut to.manager, &bundle, &ImportOptions { keys, profiles: true, crosshairs: false }).unwrap();
    assert!(again.imported.is_empty() && again.profiles_created.is_empty());
    assert_eq!(again.skipped.len(), 3);
    assert_eq!(to.manager.mods().len(), 4);
    assert_eq!(to.manager.profiles().profiles.len(), 2);
}

#[test]
fn a_bundle_that_lists_a_pages_files_as_separate_mods_imports_them_as_one_entry() {
    use crate::interchange::{self, ExportOptions, ImportOptions, ImportStatus};
    // What DCMM before 0.49.0 exported: two entries of one GameBanana page,
    // the second with a local key. Made here from two pages by rewriting
    // the second's submission in the document.
    let mut from = World::new();
    let first = from
        .manager
        .install(&from.zip_with("classic", &[("models/a.vmdl_c", b"classic")]), ModMeta { name: "Skin (Classic)".into(), source: Some(gb_source(5, 6, "classic.zip", 1)), ..ModMeta::default() }, None)
        .unwrap();
    let second = from
        .manager
        .install(&from.zip_with("winter", &[("models/a.vmdl_c", b"winter")]), ModMeta { name: "Skin (Winter)".into(), source: Some(gb_source(77, 8, "winter.zip", 2)), ..ModMeta::default() }, None)
        .unwrap();
    // The first is switched off, the second is the one in use.
    from.manager.set_enabled(&first.id, false).unwrap();
    let out = from.dir.path().join("exports");
    fs::create_dir_all(&out).unwrap();
    let summary = interchange::export(&from.manager, &out, &ExportOptions { profiles: true, manager_version: "0.48.0".into(), ..ExportOptions::default() }).unwrap();
    let manifest = Path::new(&summary.folder).join(interchange::MANIFEST);
    let mut doc: serde_json::Value = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    let local_key = format!("local:{}", second.id);
    for m in doc["mods"].as_array_mut().unwrap() {
        if m["origin"]["submissionId"] == "77" {
            m["origin"]["submissionId"] = "5".into();
            m["link"] = "https://gamebanana.com/mods/5".into();
            m["key"] = local_key.clone().into();
            m["extensions"] = serde_json::json!({});
        } else {
            m["extensions"] = serde_json::json!({});
        }
    }
    for p in doc["profiles"].as_array_mut().unwrap() {
        for e in p["mods"].as_array_mut().unwrap() {
            if e["modKey"] == "gamebanana:mod:77" {
                e["modKey"] = local_key.clone().into();
            }
        }
    }
    fs::write(&manifest, serde_json::to_vec_pretty(&doc).unwrap()).unwrap();

    let mut to = World::new();
    let bundle = interchange::read_bundle(Path::new(&summary.folder)).unwrap();
    let preview = interchange::preview_import(&to.manager, &bundle);
    assert!(preview.mods.iter().all(|m| m.status == ImportStatus::New), "{:?}", preview.mods);
    let keys: Vec<String> = preview.mods.iter().map(|m| m.key.clone()).collect();
    assert_eq!(keys.len(), 2);
    let result = interchange::import(&mut to.manager, &bundle, &ImportOptions { keys: keys.clone(), profiles: true, crosshairs: false }).unwrap();
    assert_eq!(result.imported.len(), 2, "{result:?}");
    assert!(result.failed.is_empty() && result.skipped.is_empty(), "{result:?}");
    // One entry with both files; the one that was in use is, the other is not.
    assert_eq!(to.manager.mods().len(), 1);
    let m = to.manager.mods()[0].clone();
    assert_eq!(m.files.iter().map(|f| f.file_id).collect::<Vec<_>>(), [8, 6]);
    assert_eq!(m.units.iter().map(|u| (u.part.as_deref(), u.enabled)).collect::<Vec<_>>(), [(Some("8"), true), (Some("6"), false)]);
    assert_eq!(to.active_order().len(), 1);
    assert!(to.active_order()[0].1, "the entry is on because one of its files was");
    to.manager.deploy().unwrap();
    assert_eq!(to.deployed(), pairs(&[("pak01_dir.vpk", "winter")]));
    // Importing again adds nothing.
    let again = interchange::import(&mut to.manager, &bundle, &ImportOptions { keys, profiles: true, crosshairs: false }).unwrap();
    assert!(again.imported.is_empty(), "{again:?}");
    assert_eq!(to.manager.mods().len(), 1);
    assert_eq!(to.manager.mods()[0].units.len(), 2);
}

#[test]
fn a_steam_folder_chosen_by_hand_finds_the_game_and_is_shown() {
    let dir = tempfile::tempdir().unwrap();
    let mut manager = Manager::open(dir.path().join("data")).unwrap();
    let steam = dir.path().join("Games").join("Steam");
    crate::testutil::fake_game_at(&steam.join("steamapps/common/Deadlock"), crate::testutil::STOCK_GAMEINFO);

    let mut settings = manager.settings().clone();
    settings.steam_path = Some(dir.path().join("Games").display().to_string());
    let refused = manager.update_settings(settings.clone()).unwrap_err().to_string();
    assert!(refused.contains("not a Steam folder"), "{refused}");
    assert!(manager.settings().steam_path.is_none(), "nothing was saved");

    settings.steam_path = Some(steam.display().to_string());
    manager.update_settings(settings).unwrap();
    let game = manager.game().expect("found through the chosen Steam folder");
    assert!(game.root().starts_with(crate::util::real_path(&steam)));
    let status = manager.game_status();
    assert!(status.found && status.steam_manual);
    assert_eq!(status.steam_path, Some(crate::util::real_path(&steam).display().to_string()));

    // Back to automatic: the chosen folder is no longer used.
    let mut settings = manager.settings().clone();
    settings.steam_path = Some("  ".into());
    manager.update_settings(settings).unwrap();
    assert!(manager.settings().steam_path.is_none());
    assert!(!manager.game_status().steam_manual);
}

#[test]
fn a_gamebanana_mod_with_no_known_file_replaces_nothing() {
    let mut w = World::new();
    let one = w.manager.install(&w.zip_with("One", &[("a.txt", b"1")]), ModMeta { name: "One".into(), source: Some(gb_source(1, 0, "", 0)), ..ModMeta::default() }, None).unwrap();
    let two = w.manager.install(&w.zip_with("Two", &[("b.txt", b"2")]), ModMeta { name: "Two".into(), source: Some(gb_source(2, 0, "", 0)), ..ModMeta::default() }, None).unwrap();
    assert_ne!(one.id, two.id);
    assert_eq!(w.manager.mods().iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["One", "Two"]);
}

#[test]
fn a_bundle_from_elsewhere_is_read_with_care() {
    use crate::interchange::{self, ImportOptions, ImportStatus};
    let mut w = World::new();
    let folder = w.dir.path().join("bundle");
    fs::create_dir_all(folder.join("files/0000-good")).unwrap();
    fs::write(folder.join("files/0000-good/pak01_dir.vpk"), build_vpk(&[("a.txt", b"good")])).unwrap();
    let write = |doc: serde_json::Value| fs::write(folder.join(interchange::MANIFEST), serde_json::to_vec(&doc).unwrap()).unwrap();
    let good = serde_json::json!({ "key": "local:good", "name": "Good", "enabled": true, "order": 0, "origin": { "provider": "local" },
        "files": [{ "name": "pak01_dir.vpk", "path": "files/0000-good/pak01_dir.vpk" }] });
    write(serde_json::json!({
        "format": interchange::FORMAT, "version": 1, "contents": ["mods", "profiles"],
        "mods": [
            good,
            { "key": "local:escape", "name": "Escape", "enabled": true, "order": 1, "origin": { "provider": "local" },
              "files": [{ "name": "x.vpk", "path": "../outside.vpk" }, { "name": "y.vpk", "path": "C:/Windows/y.vpk" }] },
            { "key": "steam:1", "name": "Elsewhere", "order": 2, "origin": { "provider": "steam" }, "files": [] },
            { "key": "local:good", "name": "Twice", "enabled": true, "order": 3, "origin": { "provider": "local" }, "files": [] },
            { "name": "Keyless", "origin": { "provider": "local" } },
            { "key": "gamebanana:mod:7", "origin": { "provider": "gamebanana", "submissionId": 7, "fileName": "unnamed_skin.zip" }, "order": 4 }
        ],
        "profiles": [{ "key": "profile:p", "name": "P", "mods": [{ "modKey": "local:good", "enabled": true, "order": 0 }, { "modKey": "local:nowhere", "enabled": true, "order": 1 }] }],
        "warnings": ["made by hand"]
    }));
    let bundle = interchange::read_bundle(&folder.join(interchange::MANIFEST)).unwrap();
    assert_eq!(bundle.document.mods.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["Good", "Escape", "Elsewhere", "unnamed_skin"]);
    assert!(bundle.document.mods[2].enabled, "enabled defaults to on");
    assert!(matches!(&bundle.document.mods[3].origin, interchange::Origin::GameBanana { submission_id, submission_type, .. } if submission_id == "7" && submission_type == "mod"));
    assert!(bundle.document.mods[1].files.is_empty(), "paths outside the bundle are dropped");
    let notes = bundle.notes.join(" | ");
    for expected in ["pointed outside the bundle", "Keyless could not be read", "is used twice", "named no mod", "From the exporting manager: made by hand"] {
        assert!(notes.contains(expected), "{expected}: {notes}");
    }
    assert_eq!(bundle.document.profiles[0].mods.len(), 1);
    let preview = interchange::preview_import(&w.manager, &bundle);
    assert_eq!(preview.mods.iter().map(|m| m.status).collect::<Vec<_>>(), [ImportStatus::New, ImportStatus::Missing, ImportStatus::Missing, ImportStatus::Missing]);
    assert_eq!(preview.mods[2].origin, "Other source");
    let keys: Vec<String> = preview.mods.iter().map(|m| m.key.clone()).collect();
    let result = interchange::import(&mut w.manager, &bundle, &ImportOptions { keys, profiles: false, crosshairs: false }).unwrap();
    assert_eq!(result.imported, ["Good"]);
    assert_eq!(result.skipped, ["Escape: its files are not all in the bundle", "Elsewhere: its files are not all in the bundle", "unnamed_skin: its files are not all in the bundle"]);
    assert!(folder.join("files/0000-good/pak01_dir.vpk").is_file(), "the bundle is left as it is");

    // Another format or version is refused; so is a folder without a document.
    write(serde_json::json!({ "format": "something-else", "version": 1, "mods": [] }));
    assert!(interchange::read_bundle(&folder).unwrap_err().to_string().contains("not a Mod Interchange document"));
    write(serde_json::json!({ "format": interchange::FORMAT, "version": 2, "mods": [] }));
    assert!(interchange::read_bundle(&folder).unwrap_err().to_string().contains("version 2"));
    assert!(interchange::read_bundle(&w.dir.path().join("nothing")).is_err());
    assert!(interchange::safe_path(&folder, "files/a.vpk").is_some());
    for bad in ["", "/abs.vpk", "a/../b.vpk", "a\\b.vpk", "C:/x.vpk", "a//b.vpk", "./a.vpk"] {
        assert!(interchange::safe_path(&folder, bad).is_none(), "{bad}");
    }
}

#[test]
fn chunked_vpks_install_and_deploy_with_their_chunks() {
    let mut w = World::new();
    let dir_vpk = build_vpk_with(&[("sounds/big.vsnd_c", b"0123456789")], 0);
    let zip = w.downloads().join("chunked.zip");
    write_zip(
        &zip,
        &[("big_dir.vpk", &dir_vpk), ("big_000.vpk", b"0123456789"), ("big_001.vpk", b"unused")],
    );
    let m = w.manager.install(&zip, ModMeta::default(), None).unwrap();
    assert_eq!(m.units.len(), 1, "chunks are not units of their own");
    assert_eq!(m.units[0].chunks.len(), 1, "only the referenced chunk is kept");
    assert_eq!(m.kind, ModKind::Sound);
    w.manager.deploy().unwrap();
    let addons = w.game.addons();
    assert!(addons.join("pak01_dir.vpk").is_file());
    assert_eq!(fs::read(addons.join("pak01_000.vpk")).unwrap(), b"0123456789");
    assert!(!addons.join("pak01_001.vpk").exists());

    // The same directory file without its chunk cannot work in game.
    let broken = w.downloads().join("broken.zip");
    write_zip(&broken, &[("big_dir.vpk", &dir_vpk)]);
    let err = w.manager.install(&broken, ModMeta::default(), None).unwrap_err();
    assert_eq!(err.code(), "invalid_vpk");
    assert!(err.to_string().contains("chunk"));
}

#[test]
fn failed_installs_leave_no_trace() {
    let mut w = World::new();
    let existing = w.install("Keep", &[("a.txt", b"keep")]);

    let no_vpk = w.downloads().join("nothing.zip");
    write_zip(&no_vpk, &[("readme.txt", b"hello")]);
    assert_eq!(
        w.manager.install(&no_vpk, ModMeta::default(), None).unwrap_err().code(),
        "no_vpk_found"
    );

    let fake = w.downloads().join("fake.zip");
    write_zip(&fake, &[("pak01_dir.vpk", b"definitely not a vpk")]);
    assert_eq!(
        w.manager.install(&fake, ModMeta::default(), None).unwrap_err().code(),
        "invalid_vpk"
    );

    let text = w.downloads().join("notes.txt");
    fs::write(&text, b"just text").unwrap();
    assert_eq!(
        w.manager.install(&text, ModMeta::default(), None).unwrap_err().code(),
        "unsupported_file"
    );

    // A failed update must not damage the installed version.
    assert!(w.manager.install(&fake, ModMeta::default(), Some(&existing.id)).is_err());
    assert_eq!(w.manager.mods().len(), 1);
    assert_eq!(
        dir_entries(&w.manager.paths().mods_dir()),
        vec![w.manager.paths().mod_dir(&existing.id).file_name().unwrap().to_string_lossy().into_owned()]
    );
    assert!(dir_entries(&w.manager.paths().tmp_dir()).is_empty());
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "keep")]));
}

#[test]
fn bare_vpk_files_can_be_installed_directly() {
    let mut w = World::new();
    let vpk = w.downloads().join("My Cool HUD.vpk");
    fs::write(&vpk, build_vpk(&[("panorama/layout/hud.xml", b"<hud/>")])).unwrap();
    let m = w.manager.install(&vpk, ModMeta::default(), None).unwrap();
    assert_eq!(m.name, "My Cool HUD");
    assert_eq!(m.kind, ModKind::Hud);
    assert!(vpk.exists(), "the user's file is copied, not moved");
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "<hud/>")]));
}

#[test]
fn state_survives_a_restart_and_missing_files_are_repaired() {
    let mut w = World::new();
    let a = w.install("A", &[("a.txt", b"AAA")]);
    let b = w.install("B", &[("b.txt", b"BBB")]);
    w.manager.set_enabled(&a.id, false).unwrap();
    let ranked = w.manager.create_profile("Ranked", None).unwrap();
    w.manager.deploy().unwrap();

    w.reopen();
    assert_eq!(w.manager.mods().len(), 2);
    assert_eq!(w.manager.profiles().profiles.len(), 2);
    assert_eq!(
        w.active_order(),
        vec![("B".into(), true), ("A".into(), false)]
    );
    assert!(w.manager.deploy_status().unwrap().in_sync);
    assert_eq!(
        w.manager.settings().game_path.as_deref(),
        Some(w.game.root().display().to_string().as_str())
    );

    // Someone deletes a mod's folder behind our back: the mod stays, marked,
    // in every profile, and is left out of the game folder.
    fs::remove_dir_all(w.manager.paths().mod_dir(&b.id)).unwrap();
    w.reopen();
    assert_eq!(w.manager.mods().len(), 2);
    assert_eq!(w.manager.missing_files(), vec![b.id.clone()]);
    assert!(w.manager.profiles().active().position(&b.id).is_some());
    assert!(w.manager.profiles().get(&ranked).unwrap().position(&b.id).is_some());
    w.manager.deploy().unwrap();
    assert!(w.deployed().is_empty(), "A is disabled, B's files are gone");
    assert!(w.manager.conflicts().is_ok() && w.manager.mod_health().iter().all(|h| h.mod_id != b.id));
    // Removed, it is gone everywhere.
    w.manager.remove_mod(&b.id).unwrap();
    assert!(w.manager.missing_files().is_empty());
    assert!(w.manager.profiles().get(&ranked).unwrap().position(&b.id).is_none());
}

#[test]
fn a_mod_with_files_missing_comes_back_when_downloaded_again() {
    let mut w = World::new();
    let m = w.install("Skin", &[("a.txt", b"v1")]);
    w.manager.deploy().unwrap();
    // One VPK file deleted by hand from DCMM's storage.
    let unit = w.manager.get_mod(&m.id).unwrap().units[0].file.clone();
    fs::remove_file(w.manager.paths().mod_dir(&m.id).join(unit)).unwrap();
    assert_eq!(w.manager.missing_files(), vec![m.id.clone()]);
    w.manager.deploy().unwrap();
    assert!(w.deployed().is_empty(), "left out while its files are missing");
    // Installed again in place (what Reinstall does).
    let zip = w.zip_with("Skin again", &[("a.txt", b"v1")]);
    w.manager.install(&zip, ModMeta::default(), Some(&m.id)).unwrap();
    assert!(w.manager.missing_files().is_empty());
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed().len(), 1);
}

#[test]
fn a_mods_maps_come_from_the_vpks_that_are_on() {
    let mut w = World::new();
    let day = build_vpk(&[("maps/arena_day.vpk", b"map"), ("materials/a.vmat_c", b"a")]);
    let night = build_vpk(&[("maps/arena_night.vpk", b"map"), ("maps/arena_night/notes.txt", b"n")]);
    let zip = w.downloads().join("arena.zip");
    write_zip(&zip, &[("Day/pak01_dir.vpk", &day), ("Night/pak02_dir.vpk", &night)]);
    let m = w.manager.install(&zip, ModMeta::default(), None).unwrap();
    w.manager.set_units(&m.id, &[true, true]).unwrap();
    assert_eq!(w.manager.mod_maps(&m.id).unwrap(), ["arena_day", "arena_night"]);
    w.manager.set_units(&m.id, &[false, true]).unwrap();
    assert_eq!(w.manager.mod_maps(&m.id).unwrap(), ["arena_night"], "a VPK that is off is not in the game");
    assert!(w.manager.mod_maps("no-such-mod").is_err());

    // Next to the game's own maps in what can be played.
    w.manager.set_units(&m.id, &[true, true]).unwrap();
    let maps = w.game.citadel().join("maps");
    fs::create_dir_all(&maps).unwrap();
    fs::write(maps.join("dl_midtown.vpk"), b"x").unwrap();
    let playable = w.manager.playable_maps().unwrap();
    assert_eq!(playable.stock, ["dl_midtown"]);
    assert_eq!(playable.mods.iter().map(|m| m.map.as_str()).collect::<Vec<_>>(), ["arena_day", "arena_night"]);
}

#[test]
fn a_preview_takes_its_files_from_the_vpks_that_belong_together() {
    use crate::preview::With;
    let mut w = World::new();
    let red = build_vpk(&[("models/heroes_staging/haze/haze.vmdl_c", b"red"), ("sounds/a.vsnd_c", b"s")]);
    let blue = build_vpk(&[("models/heroes_staging/haze/haze.vmdl_c", b"blue")]);
    let extra = build_vpk(&[("materials/extra.vtex_c", b"e")]);
    let zip = w.downloads().join("haze.zip");
    write_zip(&zip, &[("Red/pak01_dir.vpk", &red), ("Blue/pak02_dir.vpk", &blue), ("Extra/pak03_dir.vpk", &extra)]);
    let m = w.manager.install(&zip, ModMeta::default(), None).unwrap();
    let other = w.install("Other", &[("models/heroes_staging/haze/haze.vmdl_c", b"other")]);
    w.manager.set_units(&m.id, &[true, false, true]).unwrap();

    let units = w.manager.preview_units(&m.id).unwrap();
    assert_eq!(units.iter().map(|u| (u.number, u.files.join(" "))).collect::<Vec<_>>(), [
        (0, "models/heroes_staging/haze/haze.vmdl_c".to_string()),
        (1, "models/heroes_staging/haze/haze.vmdl_c".to_string()),
        (2, "materials/extra.vtex_c".to_string()),
    ]);
    // The world's game has no archives of its own yet.
    assert!(w.manager.preview_game().archives.is_empty());
    let pak = w.game.citadel().join("pak01_dir.vpk");
    fs::write(&pak, build_vpk(&[("a.txt", b"a")])).unwrap();

    let at = |unit: usize| PaintFrom::Mod { id: m.id.clone(), unit };
    let mut from = |unit: usize, with: With| {
        let (sources, own) = w.manager.preview_sources(&at(unit), with, false).unwrap();
        let dirs: Vec<PathBuf> = sources.archives.into_iter().map(|a| a.dir).collect();
        assert_eq!(dirs.last(), Some(&pak), "the game comes last");
        assert_eq!(own + 1, dirs.len());
        dirs[..own].to_vec()
    };
    let archive = |i: usize| units[i].archive.dir.clone();
    // Blue is off and can be looked at all the same: with the extra, without red.
    assert_eq!(from(0, With::Mod), [archive(0), archive(2)]);
    assert_eq!(from(1, With::Mod), [archive(1), archive(2)]);
    assert!(from(0, With::Game).is_empty());
    // Everything that is on, in load order.
    let all = from(1, With::All);
    assert_eq!((all.len(), all.contains(&archive(0)), all.contains(&archive(1)), all.contains(&archive(2))), (3, true, false, true));
    assert!(w.manager.preview_sources(&at(9), With::Mod, false).is_err() && w.manager.preview_units("no-such-mod").is_err());
    w.manager.set_enabled(&other.id, false).unwrap();
    assert_eq!(w.manager.preview_sources(&at(0), With::All, false).unwrap().1, 2);
    // With both on, each can still be looked at: the one asked for lies on top.
    w.manager.set_units(&m.id, &[true, true, true]).unwrap();
    let both = w.manager.preview_sources(&at(1), With::Mod, false).unwrap().0.archives;
    assert_eq!(both[..3].iter().map(|a| a.dir.clone()).collect::<Vec<_>>(), [archive(1), archive(0), archive(2)]);
    // A hero without a mod: the game alone, or with everything that is on.
    let hero = PaintFrom::Hero { hero: "Haze".into() };
    assert_eq!((w.manager.preview_sources(&hero, With::Mod, false).unwrap().1, w.manager.preview_sources(&hero, With::All, false).unwrap().1), (0, 3));
}

#[test]
fn pictures_of_a_hero_become_a_mod_that_can_be_changed() {
    use crate::heropics::{Kind, PicturesRequest, LIST};
    use crate::kv3::testing::{encode, T};
    use crate::resource::{Resource, ResourceBlock};
    use crate::texture::{self, testing};
    let mut w = World::new();
    let hero = T::Obj(vec![("m_strIconHeroCard", T::S("file://{images}/heroes/haze_card.psd")), ("m_strMinimapImage", T::S("file://{images}/heroes/haze_mm.psd"))]);
    let list = Resource { header_version: 12, type_version: 1, blocks: vec![ResourceBlock { kind: *b"DATA", data: encode(&T::Obj(vec![("hero_haze", hero)])) }] }.to_bytes();
    let (card, icon) = ("panorama/images/heroes/haze_card_psd.vtex_c", "panorama/images/heroes/haze_mm_psd.vtex_c");
    let picture = |v: u8, w: u16, h: u16| testing::file(w, h, 28, &[vec![v; w as usize * h as usize * 4]], false);
    fs::write(w.game.citadel().join("pak01_dir.vpk"), build_vpk(&[(LIST, &list), (card, &picture(10, 4, 2)), (icon, &picture(20, 2, 2))])).unwrap();

    let own = w.manager.read_hero_pictures("Haze", None).unwrap();
    assert_eq!(own.iter().map(|p| (p.kind, p.width, p.height, p.own, p.pixels[0])).collect::<Vec<_>>(), [(Kind::Card, 4, 2, false, 10), (Kind::Minimap, 2, 2, false, 20)]);
    assert!(w.manager.read_hero_pictures("Nobody", None).unwrap_err().to_string().contains("not a hero"));

    let mut request = PicturesRequest { hero: "Haze".into(), name: "My Haze".into(), pictures: vec![(Kind::Card, vec![200; 32])], ..PicturesRequest::default() };
    let made = w.manager.save_hero_pictures(&request, true).unwrap();
    assert_eq!((made.name.as_str(), made.hero.as_deref(), made.kind, made.units.len()), ("My Haze", Some("Haze"), ModKind::Hud, 1));
    assert_eq!(made.pictures.as_ref().map(|p| (p.hero.as_str(), p.kinds.clone())), Some(("Haze", vec![Kind::Card])));
    let look = |w: &mut World, id: &str| w.manager.read_hero_pictures("Haze", Some(id)).unwrap().iter().map(|p| (p.own, p.pixels[0])).collect::<Vec<_>>();
    assert_eq!(look(&mut w, &made.id), [(true, 200), (false, 20)]);

    // Another one joins it, the first stays; then the first goes.
    request.replace = Some(made.id.clone());
    request.name = "Our Haze".into();
    request.pictures = vec![(Kind::Minimap, vec![90; 16])];
    let two = w.manager.save_hero_pictures(&request, true).unwrap();
    assert_eq!((two.id.as_str(), two.name.as_str(), two.pictures.as_ref().map(|p| p.kinds.len())), (made.id.as_str(), "Our Haze", Some(2)));
    assert_eq!(look(&mut w, &made.id), [(true, 200), (true, 90)]);
    request.pictures.clear();
    request.drop = vec![Kind::Card];
    w.manager.save_hero_pictures(&request, true).unwrap();
    w.reopen();
    assert_eq!(look(&mut w, &made.id), [(false, 10), (true, 90)]);
    let stored = w.manager.paths().mod_dir(&made.id).join(&w.manager.get_mod(&made.id).unwrap().units[0].file);
    assert_eq!(crate::vpk::read_directory(&stored).unwrap().entries.iter().map(|e| e.path.as_str()).collect::<Vec<_>>(), [icon]);
    assert_eq!(texture::size(&crate::vpk::read_named(&stored, |_| None, &[icon.to_string()], 1 << 20).unwrap()[0].1), Some((2, 2)));

    // Nothing left, a wrong size, another hero, a mod made elsewhere: refused.
    request.drop = vec![Kind::Card, Kind::Minimap];
    assert!(w.manager.save_hero_pictures(&request, true).unwrap_err().to_string().contains("no picture"));
    request.drop.clear();
    request.pictures = vec![(Kind::Card, vec![1; 31])];
    assert!(w.manager.save_hero_pictures(&request, true).unwrap_err().to_string().contains("4 x 2"));
    request.pictures = vec![(Kind::Weapon, vec![1; 32])];
    assert!(w.manager.save_hero_pictures(&request, true).unwrap_err().to_string().contains("no such picture"));
    let other = w.install("Other", &[("panorama/a.vtex_c", b"a")]);
    request.replace = Some(other.id);
    assert!(w.manager.save_hero_pictures(&request, true).unwrap_err().to_string().contains("does not hold"));
}

#[test]
fn sounds_of_a_hero_become_a_mod_that_can_be_changed() {
    use crate::herosounds::{tests, Chosen, SoundsRequest};
    use crate::sounds::{tests::stock, Own};
    let mut w = World::new();
    let game = tests::game(&stock(1, false));
    let files: Vec<(&str, &[u8])> = game.iter().map(|(path, bytes)| (path.as_str(), bytes.as_slice())).collect();
    fs::write(w.game.citadel().join("pak01_dir.vpk"), build_vpk(&files)).unwrap();
    // The way the app does it: find, build, add.
    fn save(w: &mut World, request: &SoundsRequest) -> crate::error::Result<InstalledMod> {
        let built = w.manager.sound_place(&request.hero, request.replace.as_deref())?.build(request).map_err(crate::error::Error::invalid)?;
        let file = w.dir.path().join("tmp").join("sounds.vpk");
        crate::vpk::write_vpk(&file, &built)?;
        w.manager.add_hero_sounds(request, &file, built.len(), true)
    }
    let (cast, one, two) = ("sounds/abilities/haze/cast.vsnd_c", "sounds/weapons/haze/fire_01.vsnd_c", "sounds/weapons/haze/fire_02.vsnd_c");
    let chosen = |files: &[&str], own: Option<Own>| Chosen { files: files.iter().map(|f| f.to_string()).collect(), own };
    let own = |v: i16| Some(Own { channels: 1, samples: vec![v; 4410], mp3: None });
    let state = |w: &mut World, id: &str| w.manager.sound_place("Haze", Some(id)).unwrap().list().unwrap().own.into_iter().map(|s| (s.path, s.seconds, s.muted)).collect::<Vec<_>>();

    let place = w.manager.sound_place("Haze", None).unwrap();
    let listed = place.list().unwrap();
    assert!(listed.own.is_empty() && listed.groups[0].name == "Ability 1" && listed.groups.iter().any(|g| g.events.iter().any(|e| e.files == [one, two])));
    assert_eq!(place.sound(cast).unwrap().seconds, 0.5);
    assert!(place.sound("sounds/none.vsnd_c").is_err() && place.sound("cfg/x").is_err());
    assert!(w.manager.sound_place("Nobody", None).is_err());

    let mut request = SoundsRequest { hero: "Haze".into(), name: " Loud Haze ".into(), sounds: vec![chosen(&[one, two], own(100)), chosen(&[cast], None)], ..SoundsRequest::default() };
    let made = save(&mut w, &request).unwrap();
    assert_eq!((made.name.as_str(), made.hero.as_deref(), made.kind, made.units.len()), ("Loud Haze", Some("Haze"), ModKind::Sound, 1));
    assert_eq!(made.sounds.as_ref().map(|s| (s.hero.as_str(), s.count)), Some(("Haze", 3)));
    let muted = |path: &str| (path.to_string(), 0.5, true);
    let mine = |path: &str| (path.to_string(), f64::from(0.1f32), false);
    assert_eq!(state(&mut w, &made.id), [muted(cast), mine(one), mine(two)]);
    assert_eq!(&w.manager.sound_place("Haze", Some(&made.id)).unwrap().sound(one).unwrap().playable[44..46], &100i16.to_le_bytes());

    // One changes, one goes back to the game's own, one stays.
    request = SoundsRequest { hero: "Haze".into(), name: "Loud Haze".into(), sounds: vec![chosen(&[two], None)], replace: Some(made.id.clone()), drop: vec![cast.into()], ..SoundsRequest::default() };
    let again = save(&mut w, &request).unwrap();
    assert_eq!((again.id.as_str(), again.sounds.as_ref().map(|s| s.count)), (made.id.as_str(), Some(2)));
    w.reopen();
    assert_eq!(state(&mut w, &made.id), [mine(one), muted(two)]);

    // Nothing left, another path, another hero, a mod made elsewhere: refused.
    request.sounds.clear();
    request.drop = vec![one.into(), two.into()];
    assert!(save(&mut w, &request).unwrap_err().to_string().contains("no sound was chosen"));
    request.sounds = vec![chosen(&["scripts/heroes.vdata_c"], None)];
    assert!(save(&mut w, &request).unwrap_err().to_string().contains("not a sound"));
    let other = w.install("Other", &[("panorama/a.vtex_c", b"a")]);
    for (hero, id) in [("Haze", &other.id), ("Shiv", &made.id)] {
        assert!(w.manager.sound_place(hero, Some(id)).unwrap_err().to_string().contains("does not hold"));
    }
}

#[test]
fn a_heros_effects_get_other_colors_as_a_mod() {
    use crate::herofx::{tests::game, EffectsRequest, ALL};
    use crate::recolor::{Recolor, Shift};
    let mut w = World::new();
    let game = game();
    let files: Vec<(&str, &[u8])> = game.iter().map(|(path, bytes)| (path.as_str(), bytes.as_slice())).collect();
    fs::write(w.game.citadel().join("pak01_dir.vpk"), build_vpk(&files)).unwrap();
    // The way the app does it: find, build, add.
    fn save(w: &mut World, request: &EffectsRequest) -> crate::error::Result<InstalledMod> {
        let built = w.manager.effects_place(&request.hero)?.build(&request.colors, &|_, _| {}).map_err(crate::error::Error::invalid)?;
        let file = w.dir.path().join("tmp").join("effects.vpk");
        crate::vpk::write_vpk(&file, &built)?;
        w.manager.add_hero_effects(request, &file, built.len(), true)
    }
    let turned = |hue: f32| Recolor { all: Shift { hue, one: true, ..Shift::default() }, ..Recolor::default() };
    let mut request = EffectsRequest { hero: "Haze".into(), name: " Green Haze ".into(), colors: [("weapon".to_string(), turned(145.0))].into(), ..EffectsRequest::default() };
    let made = save(&mut w, &request).unwrap();
    assert_eq!((made.name.as_str(), made.hero.as_deref(), made.units.len(), made.units[0].label.as_str()), ("Green Haze", Some("Haze"), 1, "Effect colors.vpk"));
    assert!(made.effects.as_ref().is_some_and(|e| e.hero == "Haze" && e.count == 3 && e.colors == request.colors));

    // More of it, in the same mod.
    request.colors.insert(ALL.into(), turned(260.0));
    request.replace = Some(made.id.clone());
    let again = save(&mut w, &request).unwrap();
    assert!(again.id == made.id && again.effects.as_ref().is_some_and(|e| e.count > 3 && e.colors.len() == 2));
    w.reopen();
    assert_eq!(w.manager.get_mod(&made.id).unwrap().effects, again.effects);

    let other = w.install("Other", &[("panorama/a.vtex_c", b"a")]);
    request.replace = Some(other.id);
    assert!(save(&mut w, &request).unwrap_err().to_string().contains("does not hold"));
    request.replace = None;
    request.name = " ".into();
    assert!(save(&mut w, &request).unwrap_err().to_string().contains("name"));
    assert!(w.manager.effects_place("Nobody").is_err());
}

/// Makes the changed skin the way the app does: collect, change, add.
fn paint(w: &mut World, request: &PaintRequest, on: bool) -> crate::error::Result<InstalledMod> {
    let job = w.manager.paint_job(&request.from)?;
    let changed = crate::recolored::change(&job.sources, job.own, &request.model, &request.recolor, &request.hidden, &|_, _| {}).map_err(crate::error::Error::invalid)?;
    let file = w.dir.path().join("tmp").join("changes.vpk");
    crate::vpk::write_vpk(&file, &changed)?;
    w.manager.add_painted(&job, &file, request, on)
}

#[test]
fn a_skin_gets_other_colors_as_a_mod_of_its_own() {
    use crate::preview::testing::{color, haze, heroes, material, HAZE};
    use crate::preview::With;
    use crate::recolor::{Change, Recolor};
    let mut w = World::new();
    let skin = "models/heroes_staging/haze/skin.vtex_c";
    let game = [
        ("scripts/heroes.vdata_c", heroes("haze", "models/heroes_staging/haze/haze.vmdl")),
        (HAZE, haze(1.0)),
        ("models/heroes_staging/haze/materials/skin.vmat_c", material("models/heroes_staging/haze/skin.vtex", "")),
        (skin, color([200, 40, 40])),
    ];
    fs::write(w.game.citadel().join("pak01_dir.vpk"), build_vpk(&game.iter().map(|(p, b)| (*p, b.as_slice())).collect::<Vec<_>>())).unwrap();
    // A skin in two VPKs, an unused variant beside them, and mods around it.
    let main = build_vpk(&[(HAZE, &haze(5.0)), (skin, &color([0xd9, 0x82, 0x2b]))]);
    let zip = w.downloads().join("suit.zip");
    write_zip(&zip, &[("pak01_dir.vpk", &main), ("Sounds/pak01_dir.vpk", &build_vpk(&[("sounds/a.vsnd_c", b"a")])), ("Red/pak01_dir.vpk", &main)]);
    w.install("Below", &[("panorama/a.vtex_c", b"a")]);
    let suit = w.manager.install(&zip, ModMeta { name: "Suit".into(), hero: Some("Haze".into()), nsfw: true, ..ModMeta::default() }, None).unwrap();
    w.manager.set_units(&suit.id, &[true, true, false]).unwrap();
    w.install("Above", &[("panorama/b.vtex_c", b"b")]);

    let change = |to: &str| Recolor { changes: vec![Change { from: "#d9822b".into(), to: to.into(), reach: 0.15, only: None, pattern: None }], ..Recolor::default() };
    let mut request = PaintRequest {
        from: PaintFrom::Mod { id: suit.id.clone(), unit: 0 },
        model: "models/heroes_staging/haze/haze.vmdl".into(),
        recolor: change("#2b6fd9"),
        hidden: Vec::new(),
        name: " Blue suit ".into(),
        cover: Some("data:image/webp;base64,AA==".into()),
        replace: None,
        instead: true,
        pictures: true,
    };
    let blue = paint(&mut w, &request, true).unwrap();
    assert_eq!((blue.name.as_str(), blue.hero.as_deref(), blue.kind, blue.nsfw, blue.category.as_deref()), ("Blue suit", Some("Haze"), ModKind::Skin, true, Some("Skins")));
    assert_eq!(blue.units.iter().map(|u| (u.label.as_str(), u.enabled)).collect::<Vec<_>>(), [("Changed colors.vpk", true), ("pak01_dir.vpk", true), ("Sounds/pak01_dir.vpk", true)]);
    assert!(blue.recolored.as_ref().is_some_and(|r| r.from.as_deref() == Some(suit.id.as_str()) && r.from_name == "Suit" && r.recolor == request.recolor));
    // It took the place of the skin it was made from, which is off now.
    assert_eq!(w.active_order(), [("Above".into(), true), ("Blue suit".into(), true), ("Suit".into(), false), ("Below".into(), true)]);
    // All of its VPKs belong together: one thing to look at, painted or not.
    assert_eq!(w.manager.preview_units(&blue.id).unwrap().len(), 1);
    let from = PaintFrom::Mod { id: blue.id.clone(), unit: 0 };
    assert_eq!((w.manager.preview_sources(&from, With::Mod, false).unwrap().1, w.manager.preview_sources(&from, With::Mod, true).unwrap().1), (3, 2));
    let top = |w: &mut World, id: &str| {
        let (sources, _) = w.manager.preview_sources(&PaintFrom::Mod { id: id.into(), unit: 0 }, With::Mod, false).unwrap();
        let file = sources.get(&std::collections::BTreeSet::from([skin.to_string()])).remove(skin).unwrap().1;
        crate::texture::read(&file, 4, crate::texture::Keep::Color).unwrap().pixels[..3].to_vec()
    };
    let near = |a: &[u8], b: [u8; 3]| a.iter().zip(b).all(|(x, y)| x.abs_diff(y) < 6);
    assert!(near(&top(&mut w, &blue.id), [0x2b, 0x6f, 0xd9]), "{:?}", top(&mut w, &blue.id));
    assert_eq!(top(&mut w, &suit.id), [0xd9, 0x82, 0x2b], "the first skin is as it was");

    // It works without the skin it was made from, and after a restart.
    w.manager.remove_mod(&suit.id).unwrap();
    w.reopen();
    assert!(near(&top(&mut w, &blue.id), [0x2b, 0x6f, 0xd9]));

    // Other colors on it: again from the first ones, in the same place.
    request.from = from.clone();
    request.recolor = change("#30a040");
    request.name = "Green suit".into();
    request.replace = Some(blue.id.clone());
    let green = paint(&mut w, &request, true).unwrap();
    assert_eq!((green.id.as_str(), green.name.as_str(), green.units.len()), (blue.id.as_str(), "Green suit", 3));
    assert!(green.recolored.as_ref().is_some_and(|r| r.from_name == "Suit" && r.recolor == request.recolor));
    assert!(near(&top(&mut w, &blue.id), [0x30, 0xa0, 0x40]), "{:?}", top(&mut w, &blue.id));
    assert_eq!(w.active_order(), [("Above".into(), true), ("Green suit".into(), true), ("Below".into(), true)]);
    // Or as one more skin, whose origin is still the first one.
    request.replace = None;
    request.instead = false;
    request.name = "Second".into();
    let second = paint(&mut w, &request, false).unwrap();
    assert_eq!(second.recolored.as_ref().map(|r| r.from_name.as_str()), Some("Suit"));
    assert_eq!(w.active_order(), [("Above".into(), true), ("Second".into(), false), ("Green suit".into(), true), ("Below".into(), true)]);

    // The game's own look of a hero.
    request.from = PaintFrom::Hero { hero: "Haze".into() };
    request.recolor.changes[0].from = "#c82828".into();
    request.name = "Haze in green".into();
    let own = paint(&mut w, &request, true).unwrap();
    assert_eq!((own.units.len(), own.hero.as_deref(), own.recolored.as_ref().and_then(|r| r.from.clone())), (1, Some("Haze"), None));
    assert!(near(&top(&mut w, &own.id), [0x30, 0xa0, 0x40]));
    assert_eq!(crate::preview::models(&w.manager.preview_units(&own.id).unwrap(), &w.manager.preview_game()).iter().map(|m| m.path.as_str()).collect::<Vec<_>>(), ["models/heroes_staging/haze/haze.vmdl"]);

    // Without the gun, in the same colors: both are in the VPK on top.
    let drawn = |w: &mut World, id: &str, plain: bool| {
        let (sources, _) = w.manager.preview_sources(&PaintFrom::Mod { id: id.into(), unit: 0 }, With::Mod, plain).unwrap();
        let file = sources.get(&std::collections::BTreeSet::from([HAZE.to_string()])).remove(HAZE).unwrap().1;
        crate::mesh::read(&file, |_| None).unwrap().meshes.iter().map(|m| m.parts.len()).sum::<usize>()
    };
    let gun = "models/heroes_staging/haze/materials/gun.vmat".to_string();
    request.replace = Some(own.id.clone());
    request.from = PaintFrom::Mod { id: own.id.clone(), unit: 0 };
    request.hidden = vec![gun.to_uppercase(), gun.clone()];
    let bare = paint(&mut w, &request, true).unwrap();
    let state = |m: &InstalledMod| (m.units.iter().map(|u| u.label.clone()).collect::<Vec<_>>().join("+"), m.recolored.as_ref().map(|r| (r.hidden.clone(), r.pictures)), m.description.clone().unwrap_or_default());
    assert_eq!(state(&bare), ("Changed colors and parts.vpk".into(), Some((vec![gun.clone()], true)), "Haze with other colors and without some of its parts, made with DCMM.".into()));
    assert_eq!((drawn(&mut w, &own.id, false), drawn(&mut w, &own.id, true)), (1, 3));
    // Only the gun is gone: nothing is painted, not even the pictures.
    request.recolor = Recolor::default();
    let bare = paint(&mut w, &request, true).unwrap();
    assert_eq!(state(&bare), ("Hidden parts.vpk".into(), Some((vec![gun.clone()], false)), "Haze without some of its parts, made with DCMM.".into()));
    w.reopen();
    assert_eq!((drawn(&mut w, &own.id, false), w.manager.preview_units(&own.id).unwrap().len()), (1, 1));
    // It is there again.
    request.recolor = change("#30a040");
    request.recolor.changes[0].from = "#c82828".into();
    request.hidden.clear();
    let whole = paint(&mut w, &request, true).unwrap();
    assert_eq!(state(&whole), ("Changed colors.vpk".into(), Some((Vec::new(), true)), "Haze with other colors, made with DCMM.".into()));
    assert!(near(&top(&mut w, &own.id), [0x30, 0xa0, 0x40]));

    // What cannot be done is refused and leaves no mod behind.
    let count = w.manager.mods().len();
    request.replace = None;
    request.name = "  ".into();
    assert!(paint(&mut w, &request, true).unwrap_err().to_string().contains("name"));
    request.name = "x".into();
    request.cover = Some("https://example.org/a.png".into());
    assert!(paint(&mut w, &request, true).is_err());
    request.cover = None;
    request.replace = Some(w.manager.mods().iter().find(|m| m.name == "Above").unwrap().id.clone());
    assert!(paint(&mut w, &request, true).unwrap_err().to_string().contains("changed with DCMM"));
    assert_eq!(w.manager.mods().len(), count);
}

#[test]
fn rebuilt_index_matches_after_index_file_is_lost() {
    let mut w = World::new();
    let m = w.install("A", &[("models/a.vmdl_c", b"AAA"), ("models/b.vmdl_c", b"B")]);
    fs::remove_file(w.manager.paths().mod_dir(&m.id).join("index.json")).unwrap();
    w.reopen();
    let files = w.manager.mod_files(&m.id, 100).unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].total, 2);
    assert_eq!(
        files[0].files,
        vec![("models/a.vmdl_c".to_string(), 3), ("models/b.vmdl_c".to_string(), 1)]
    );
    assert_eq!(w.manager.mod_files(&m.id, 1).unwrap()[0].files.len(), 1, "limit applies");
    assert!(w.manager.paths().mod_dir(&m.id).join("index.json").is_file());
}

#[test]
fn snapshots_capture_and_restore_the_addons_folder() {
    let mut w = World::new();
    let a = w.install("A", &[("a.txt", b"AAA")]);
    w.install("B", &[("b.txt", b"BBB")]);
    w.manager.deploy().unwrap();
    let before = w.deployed();

    let snapshot = w.manager.create_snapshot("before tournament!").unwrap();
    assert!(snapshot.id.ends_with("_before-tournament"));
    assert_eq!(snapshot.files.len(), 3, "two VPKs and the manifest");
    assert_eq!(snapshot.vpk_count(), 2);
    let vpk_bytes: u64 = before
        .iter()
        .map(|(name, _)| fs::metadata(w.game.addons().join(name)).unwrap().len())
        .sum();
    assert_eq!(snapshot.size, vpk_bytes, "the size counts the VPKs, not the manifest");
    assert_eq!(w.manager.list_snapshots().len(), 1);

    w.manager.remove_mod(&a.id).unwrap();
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed().len(), 1);

    w.manager.restore_snapshot(&snapshot.id).unwrap();
    assert_eq!(w.deployed(), before);
    // The profile no longer contains A, so DCMM reports pending changes...
    assert!(!w.manager.deploy_status().unwrap().in_sync);
    // ...and a deploy brings the folder back in line with the profile.
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "BBB")]));

    w.manager.delete_snapshot(&snapshot.id).unwrap();
    assert!(w.manager.list_snapshots().is_empty());
    assert!(w.manager.restore_snapshot(&snapshot.id).is_err());
    assert!(w.manager.restore_snapshot("..").is_err());
}

#[test]
fn restoring_a_snapshot_keeps_the_players_own_files_first() {
    let mut w = World::new();
    w.install("A", &[("a.txt", b"AAA")]);
    w.manager.deploy().unwrap();
    let settings = Settings { max_snapshots: 1, ..w.manager.settings().clone() };
    w.manager.update_settings(settings).unwrap();
    let first = w.manager.snapshot_before("an old one").unwrap().unwrap();
    let before = w.deployed();
    // Nothing of the player's own is there: DCMM can place all of it again.
    w.manager.restore_snapshot(&first.id).unwrap();
    assert_eq!(w.manager.list_snapshots().len(), 1);
    // A VPK somebody put there by hand, in two parts.
    fs::write(w.game.addons().join("pak40_dir.vpk"), build_vpk(&[("mine.txt", b"MINE")])).unwrap();
    fs::write(w.game.addons().join("pak40_000.vpk"), b"more of it").unwrap();
    w.manager.restore_snapshot(&first.id).unwrap();
    assert_eq!(w.deployed(), before);
    // Both were taken within a second here, so their order says nothing.
    let mut kept = w.manager.list_snapshots();
    kept.sort_by_key(|s| s.id != first.id);
    assert_eq!(kept.iter().map(|s| (s.label.as_str(), s.auto)).collect::<Vec<_>>(), [("an old one", true), ("Before restoring a snapshot", true)], "the one being restored stays, too");
    // It has everything, and brings it back without another one.
    w.manager.restore_snapshot(&kept[1].id).unwrap();
    assert_eq!(fs::read(w.game.addons().join("pak40_000.vpk")).unwrap(), b"more of it");
    assert!(w.game.addons().join("pak40_dir.vpk").is_file());
    w.manager.restore_snapshot(&kept[1].id).unwrap();
    assert_eq!(w.manager.list_snapshots().len(), 2);
}

#[test]
fn a_snapshot_with_the_only_copy_of_somebodys_file_does_not_go_with_age() {
    let mut w = World::new();
    let a = w.install("A", &[("a.txt", b"AAA")]);
    w.manager.deploy().unwrap();
    w.manager.update_settings(Settings { max_snapshots: 1, ..w.manager.settings().clone() }).unwrap();
    let first = w.manager.create_snapshot("before").unwrap();
    let mine = w.game.addons().join("pak40_dir.vpk");
    fs::write(&mine, build_vpk_with(&[("mine.txt", b"more of it")], 0)).unwrap();
    fs::write(w.game.addons().join("pak40_000.vpk"), b"more of it").unwrap();
    let labels = |w: &World| w.manager.list_snapshots().into_iter().filter(|s| s.auto).map(|s| (s.label, s.taken_out)).collect::<Vec<_>>();
    let both = || vec!["pak40_dir.vpk".to_string(), "pak40_000.vpk".into()];
    w.manager.restore_snapshot(&first.id).unwrap();
    assert!(!mine.exists());
    assert_eq!(labels(&w), [("Before restoring \"before\"".into(), both())]);

    // Only one automatic snapshot is kept. This one stays beside it.
    for n in 1..=3 {
        w.manager.snapshot_before(&format!("update {n}")).unwrap().unwrap();
        assert_eq!(labels(&w), [(format!("update {n}"), Vec::new()), ("Before restoring \"before\"".into(), both())]);
    }
    // The same for one that 1.1.1 made, whose record does not say it.
    let kept = w.manager.list_snapshots().into_iter().find(|s| !s.taken_out.is_empty()).unwrap();
    let record = w.manager.paths().backups_dir().join("snapshots").join(&kept.id).join("snapshot.json");
    let mut old: serde_json::Value = util::read_json(&record).unwrap().unwrap();
    assert_eq!(old.as_object_mut().unwrap().remove("takenOut").unwrap().as_array().unwrap().len(), 2);
    util::write_json(&record, &old).unwrap();
    w.manager.snapshot_before("update 4").unwrap().unwrap();
    assert_eq!(labels(&w)[1..], [("Before restoring \"before\"".into(), both())]);

    // The files are back in the game's folder: it goes like any other.
    w.manager.restore_snapshot(&kept.id).unwrap();
    assert_eq!(fs::read(w.game.addons().join("pak40_000.vpk")).unwrap(), b"more of it");
    w.manager.snapshot_before("update 5").unwrap().unwrap();
    assert_eq!(labels(&w), [("update 5".into(), Vec::new())]);

    // The one that is restored has them already. Ended in the middle, before
    // they are back, it has the only copy.
    let last = w.manager.list_snapshots().into_iter().find(|s| s.auto).unwrap();
    w.manager.restore_snapshot(&last.id).unwrap();
    fs::remove_file(&mine).unwrap();
    w.manager.snapshot_before("update 6").unwrap().unwrap();
    assert_eq!(labels(&w), [("update 6".into(), Vec::new()), ("update 5".into(), both())]);

    // In the library as a mod is as good as in the game's folder.
    w.manager.restore_snapshot(&last.id).unwrap();
    w.manager.import_unmanaged(&["pak40_dir.vpk".into()]).unwrap();
    w.manager.remove_mod(&a.id).unwrap();
    w.manager.deploy().unwrap();
    w.manager.snapshot_before("update 7").unwrap().unwrap();
    assert_eq!(labels(&w), [("update 7".into(), Vec::new())]);
}

#[test]
fn more_than_99_vpks_go_into_a_second_folder_that_gameinfo_lists() {
    let mut w = World::new();
    let last = w.install("Last", &[("last.txt", b"LAST")]);
    let vpks: Vec<(String, Vec<u8>)> = (0..110).map(|n| (format!("{n:03}/pak01_dir.vpk"), build_vpk(&[(&format!("{n}.txt"), format!("part {n}").as_bytes())]))).collect();
    let zip = w.downloads().join("many.zip");
    write_zip(&zip, &vpks.iter().map(|(name, bytes)| (name.as_str(), bytes.as_slice())).collect::<Vec<_>>());
    let many = w.manager.install(&zip, ModMeta { name: "Many".into(), ..ModMeta::default() }, None).unwrap();
    w.manager.set_units(&many.id, &[true; 110]).unwrap();
    let second = w.game.citadel().join("addons_dcmm2");
    let listed = |w: &World| fs::read_to_string(w.game.gameinfo()).unwrap().contains("citadel/addons_dcmm2");

    // Loaded with what fits into one folder, then with more.
    w.manager.set_enabled(&many.id, false).unwrap();
    w.manager.enable_mods().unwrap();
    w.manager.deploy().unwrap();
    assert!(!second.exists() && !listed(&w));
    w.manager.set_enabled(&many.id, true).unwrap();
    assert!(!w.manager.deploy_status().unwrap().in_sync);
    assert_eq!(w.manager.deploy().unwrap().deployed, 111);
    let status = w.manager.deploy_status().unwrap();
    assert_eq!((status.in_sync, status.deployed, w.deployed().len()), (true, 111, 99));
    assert!(listed(&w));
    // "Last" is the lowest: its file is the last one of the second folder.
    assert_eq!(w.manager.deployed_paths(&last.id).unwrap(), [second.join("pak12_dir.vpk")]);
    assert_eq!(w.manager.deployed_paths(&many.id).unwrap().len(), 110);

    // A snapshot has both folders, and restoring it brings both back.
    let snapshot = w.manager.create_snapshot("all of it").unwrap();
    assert_eq!(snapshot.vpk_count(), 111);
    w.manager.set_enabled(&many.id, false).unwrap();
    w.manager.deploy().unwrap();
    assert!(!second.exists() && !listed(&w), "the second folder goes with its last file, and so does its line");
    w.manager.restore_snapshot(&snapshot.id).unwrap();
    assert!(second.join("pak12_dir.vpk").is_file() && listed(&w));
    // Without mods nothing of it is listed; placed from scratch, all is there.
    w.manager.disable_mods().unwrap();
    assert!(!listed(&w));
    w.manager.set_enabled(&many.id, true).unwrap();
    assert_eq!(w.manager.redeploy().unwrap().deployed, 111);
    assert!(!listed(&w), "mods stay out of the game until they are loaded again");
    w.manager.enable_mods().unwrap();
    assert!(listed(&w));
}

#[test]
fn snapshots_before_updates_are_kept_apart_from_the_players_own() {
    use crate::model::AutoSnapshot;
    let mut w = World::new();
    let names = |n: usize| -> Vec<String> { (0..n).map(|i| format!("Mod {i}")).collect() };
    assert!(w.manager.snapshot_before_update(&names(3)).unwrap().is_none(), "nothing is in the game folder yet");
    let a = w.install("A", &[("a.txt", b"AAA")]);
    w.manager.deploy().unwrap();
    // The default: only when several mods are updated together.
    assert!(w.manager.snapshot_before_update(&names(1)).unwrap().is_none());
    let taken = w.manager.snapshot_before_update(&names(3)).unwrap().unwrap();
    assert_eq!((taken.label.as_str(), taken.auto, taken.vpk_count()), ("Before updating 3 mods", true, 1));
    let mut set = |auto_snapshot, max_snapshots| {
        let settings = Settings { auto_snapshot, max_snapshots, ..w.manager.settings().clone() };
        w.manager.update_settings(settings).unwrap();
    };
    set(AutoSnapshot::Always, 2);
    w.manager.create_snapshot("mine").unwrap();
    for name in ["x", "y", "z"] {
        w.manager.snapshot_before_update(&[name.to_string()]).unwrap().unwrap();
    }
    let all = w.manager.list_snapshots();
    assert_eq!(all.iter().filter(|s| s.auto).count(), 2);
    assert_eq!(all.iter().filter(|s| !s.auto).map(|s| s.label.as_str()).collect::<Vec<_>>(), ["mine"], "automatic ones do not push it out");
    let settings = Settings { auto_snapshot: AutoSnapshot::Never, ..w.manager.settings().clone() };
    w.manager.update_settings(settings).unwrap();
    assert!(w.manager.snapshot_before_update(&names(9)).unwrap().is_none());

    // A snapshot outlives the mod: it can be put back after the mod is gone.
    let mine = w.manager.list_snapshots().into_iter().find(|s| !s.auto).unwrap();
    let before = w.deployed();
    w.manager.remove_mod(&a.id).unwrap();
    w.manager.deploy().unwrap();
    w.manager.restore_snapshot(&mine.id).unwrap();
    assert_eq!(w.deployed(), before);
}

#[test]
fn old_snapshots_are_pruned() {
    let mut w = World::new();
    let mut settings = w.manager.settings().clone();
    settings.max_snapshots = 2;
    w.manager.update_settings(settings).unwrap();
    w.install("A", &[("a.txt", b"AAA")]);
    w.manager.deploy().unwrap();
    for label in ["one", "two", "three"] {
        w.manager.create_snapshot(label).unwrap();
    }
    let labels: Vec<String> = w.manager.list_snapshots().into_iter().map(|s| s.label).collect();
    assert_eq!(labels.len(), 2);
    assert!(!labels.contains(&"one".to_string()));
}

#[test]
fn gameinfo_is_patched_and_restored_through_the_manager() {
    let mut w = World::new();
    let status = w.manager.game_status();
    assert!(status.found && status.manual);
    assert!(!status.gameinfo.as_ref().unwrap().patched);

    assert!(w.manager.enable_mods().unwrap());
    assert!(w.manager.game_status().gameinfo.unwrap().patched);
    assert!(!w.manager.enable_mods().unwrap());
    assert!(w.manager.disable_mods().unwrap());
    assert!(!w.manager.game_status().gameinfo.unwrap().patched);
    let kept = dir_entries(&w.manager.paths().backups_dir().join("gameinfo"));
    assert!(!kept.is_empty(), "the original gameinfo.gi was backed up");
}

#[test]
fn game_path_is_validated_and_normalised() {
    let mut w = World::new();
    // Picking an inner folder is fine; the install root is stored.
    w.manager
        .update_settings(Settings {
            game_path: Some(w.game.citadel().display().to_string()),
            ..Settings::default()
        })
        .unwrap();
    assert_eq!(
        w.manager.settings().game_path.as_deref(),
        Some(w.game.root().display().to_string().as_str())
    );
    // A wrong folder is rejected and the old setting stays.
    let err = w
        .manager
        .update_settings(Settings {
            game_path: Some(w.dir.path().display().to_string()),
            ..Settings::default()
        })
        .unwrap_err();
    assert_eq!(err.code(), "invalid_game_path");
    assert!(w.manager.game().is_ok());

    // A stored path that later disappears is reported, not ignored.
    fs::remove_dir_all(w.game.root()).unwrap();
    let status = w.manager.game_status();
    assert!(!status.found);
    assert!(status.problem.is_some());
    assert_eq!(w.manager.deploy().unwrap_err().code(), "invalid_game_path");
}

#[test]
fn editing_mod_details() {
    let mut w = World::new();
    let m = w.install("A", &[("a.txt", b"AAA")]);
    let patched = w
        .manager
        .patch_mod(
            &m.id,
            ModPatch {
                name: Some("  Renamed  ".into()),
                hero: Some("Lash".into()),
                notes: Some("note".into()),
            },
        )
        .unwrap();
    assert_eq!(
        (patched.name.as_str(), patched.hero.as_deref(), patched.notes.as_deref()),
        ("Renamed", Some("Lash"), Some("note"))
    );
    let cleared = w
        .manager
        .patch_mod(&m.id, ModPatch { hero: Some("".into()), notes: Some(" ".into()), name: None })
        .unwrap();
    assert_eq!((cleared.hero, cleared.notes), (None, None));
    assert!(w
        .manager
        .patch_mod(&m.id, ModPatch { name: Some("  ".into()), ..ModPatch::default() })
        .is_err());
    w.reopen();
    assert_eq!(w.manager.get_mod(&m.id).unwrap().name, "Renamed");
}

#[test]
fn corrupt_library_file_does_not_brick_the_app() {
    let mut w = World::new();
    w.install("A", &[("a.txt", b"AAA")]);
    fs::write(w.manager.paths().library_file(), b"{{{ not json").unwrap();
    w.reopen();
    assert!(w.manager.mods().is_empty());
    assert!(w.manager.profiles().active().entries.is_empty());
    let aside = dir_entries(w.manager.paths().root())
        .into_iter()
        .any(|n| n.starts_with("library.corrupt-"));
    assert!(aside, "the unreadable file is kept for inspection");
}

/// Every file below the game folder with its contents.
fn game_tree(game: &GamePaths) -> Vec<(String, Vec<u8>)> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        let mut entries: Vec<_> = fs::read_dir(dir).unwrap().flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            let rel = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            if path.is_dir() {
                out.push((format!("{rel}/"), Vec::new()));
                walk(&path, root, out);
            } else {
                out.push((rel, fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(game.root(), game.root(), &mut out);
    out
}

#[test]
fn undoing_everything_leaves_the_game_folder_exactly_as_it_was() {
    let mut w = World::new();
    let stock = game_tree(&w.game);
    assert!(!w.game.addons().exists(), "a stock install has no addons folder");

    // Nothing installed: applying the (empty) profile must not create anything.
    w.manager.deploy().unwrap();
    assert_eq!(game_tree(&w.game), stock);

    // Use the app the way a player would: mods on, two mods, a crosshair,
    // a line of their own in autoexec.cfg.
    w.manager.enable_mods().unwrap();
    let a = w.install("A", &[("models/a.vmdl_c", b"AAA")]);
    let b = w.install("B", &[("models/b.vmdl_c", b"BBB")]);
    w.manager.deploy().unwrap();
    let backups = w.dir.path().join("data").join("backups").join("autoexec");
    let lines = vec!["citadel_crosshair_pip_gap 2".to_string()];
    crate::autoexec::set_block(&w.game, &backups, "crosshair", Some(&lines)).unwrap();
    crate::autoexec::save_user_content(&w.game, &backups, "fps_max 240\n").unwrap();
    assert_ne!(game_tree(&w.game), stock);
    assert_eq!(w.deployed().len(), 2);
    assert!(w.game.addons().join(MANIFEST_NAME).is_file());
    assert!(w.game.autoexec().is_file());

    // ...and take it all back.
    crate::autoexec::save_user_content(&w.game, &backups, "").unwrap();
    crate::autoexec::set_block(&w.game, &backups, "crosshair", None).unwrap();
    w.manager.remove_mod(&a.id).unwrap();
    w.manager.remove_mod(&b.id).unwrap();
    w.manager.deploy().unwrap();
    assert!(
        !w.game.addons().exists(),
        "no VPK, no manifest and no empty addons folder are left"
    );
    w.manager.disable_mods().unwrap();

    assert_eq!(game_tree(&w.game), stock, "same files, same bytes as before DCMM was used");
}

// -- adding mods while the game runs ------------------------------------------

#[test]
fn a_new_mod_can_be_added_switched_off_and_leaves_the_game_folder_alone() {
    let mut w = World::new();
    w.install("first", &[("models/a.vmdl_c", b"first")]);
    w.manager.deploy().unwrap();
    let before = game_tree(&w.game);

    // What happens while Deadlock is running: the new mod is not enabled.
    let zip = w.zip_with("second", &[("models/b.vmdl_c", b"second")]);
    let held = w
        .manager
        .install_as(&zip, ModMeta { name: "second".into(), ..ModMeta::default() }, None, false)
        .unwrap();
    assert_eq!(w.active_order(), vec![("second".to_string(), false), ("first".to_string(), true)]);
    w.manager.deploy().unwrap();
    assert_eq!(game_tree(&w.game), before, "nothing changes in the game folder");
    assert!(w.manager.deploy_status().unwrap().in_sync);

    // Switching it on later deploys it like any other mod.
    w.manager.set_enabled(&held.id, true).unwrap();
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "second"), ("pak02_dir.vpk", "first")]));
}

#[test]
fn replacing_a_mod_keeps_its_state_even_when_new_mods_start_switched_off() {
    let mut w = World::new();
    let zip = w.zip_with("skin", &[("models/a.vmdl_c", b"v1")]);
    let meta = |file: u64, added: i64| ModMeta {
        name: "skin".into(),
        source: Some(gb_source(10, file, "skin.zip", added)),
        ..ModMeta::default()
    };
    let first = w.manager.install(&zip, meta(100, 1), None).unwrap();
    assert_eq!(w.active_order(), vec![("skin".to_string(), true)]);
    // An update that arrives while the game runs.
    let zip2 = w.zip_with("skin2", &[("models/a.vmdl_c", b"v2")]);
    let updated = w.manager.install_as(&zip2, meta(101, 2), Some(&first.id), false).unwrap();
    assert_eq!(updated.id, first.id);
    assert_eq!(w.active_order(), vec![("skin".to_string(), true)], "an enabled mod stays enabled");
    // A switched-off mod stays off when it is replaced with the usual call.
    w.manager.set_enabled(&first.id, false).unwrap();
    let zip3 = w.zip_with("skin3", &[("models/a.vmdl_c", b"v3")]);
    w.manager.install(&zip3, meta(102, 3), Some(&first.id)).unwrap();
    assert_eq!(w.active_order(), vec![("skin".to_string(), false)]);
}

// -- finding the GameBanana page of a local mod --------------------------------

/// A mod added from a bare VPK, as someone would who installed mods by hand.
fn local_mod(w: &mut World, file_name: &str, files: &[(&str, &[u8])]) -> InstalledMod {
    let vpk = w.downloads().join(file_name);
    fs::write(&vpk, build_vpk(files)).unwrap();
    w.manager.install(&vpk, ModMeta::default(), None).unwrap()
}

fn link_request(item: u64, file: u64, kind: LinkKind) -> LinkRequest {
    LinkRequest {
        source: gb_source(item, file, if file == 0 { "haze_miku_dir.vpk" } else { "haze_miku_9f8e7.zip" }, if file == 0 { 0 } else { 500 }),
        kind,
        meta: ModMeta {
            name: "Miku Haze".into(),
            author: Some("someone".into()),
            category: Some("Skins".into()),
            hero: Some("Haze".into()),
            thumbnail: Some("https://images.gamebanana.com/img/ss/mods/1.jpg".into()),
            images: vec!["https://images.gamebanana.com/img/ss/mods/1.jpg".into()],
            description: Some("A skin.".into()),
            version: Some("1.2".into()),
            nsfw: false,
            source: None,
            file_label: None,
            requires: None,
        },
    }
}

#[test]
fn a_download_is_compared_with_a_local_mod_by_what_is_packed_inside() {
    let mut w = World::new();
    let files: [(&str, &[u8]); 3] = [
        ("models/heroes/haze/haze.vmdl_c", b"model"),
        ("materials/haze/body.vtex_c", b"texture"),
        ("materials/haze/hair.vtex_c", b"hair"),
    ];
    let m = local_mod(&mut w, "haze_miku_dir.vpk", &files);
    let index = w.manager.mod_index(&m.id).unwrap();
    assert_eq!(index.units.len(), 1);
    assert_eq!(index.units[0].len(), 3);

    // The same VPK inside an archive, under another name and in a folder.
    let same = w.downloads().join("miku_haze_9f8e7.zip");
    write_zip(&same, &[("Miku/pak77_dir.vpk", &build_vpk(&files))]);
    let units = linking::read_units(&same, &w.dir.path().join("cmp1")).unwrap();
    assert_eq!(units.len(), 1);
    assert_eq!(units[0].label, "Miku/pak77_dir.vpk");
    let result = linking::compare(&index.units, &units);
    assert_eq!(result.verdict, Verdict::Identical);
    assert_eq!((result.local_files, result.same_files), (3, 3));

    // A newer version: one file changed.
    let mut changed = files;
    changed[2].1 = b"new hair";
    let newer = w.downloads().join("miku_haze_v2.zip");
    write_zip(&newer, &[("pak77_dir.vpk", &build_vpk(&changed))]);
    let units = linking::read_units(&newer, &w.dir.path().join("cmp2")).unwrap();
    let result = linking::compare(&index.units, &units);
    assert_eq!(result.verdict, Verdict::MostlySame);
    assert_eq!((result.same_files, result.shared_paths), (2, 3));

    // Another skin for the same hero: same paths, other contents.
    let other: [(&str, &[u8]); 3] = [
        ("models/heroes/haze/haze.vmdl_c", b"other model"),
        ("materials/haze/body.vtex_c", b"other texture"),
        ("materials/haze/hair.vtex_c", b"other hair"),
    ];
    let other_zip = w.downloads().join("goth_haze.zip");
    write_zip(&other_zip, &[("pak01_dir.vpk", &build_vpk(&other))]);
    let units = linking::read_units(&other_zip, &w.dir.path().join("cmp3")).unwrap();
    assert_eq!(linking::compare(&index.units, &units).verdict, Verdict::SamePaths);

    // A download without any VPK cannot be compared.
    let junk = w.downloads().join("readme.zip");
    write_zip(&junk, &[("readme.txt", b"hello")]);
    assert!(linking::read_units(&junk, &w.dir.path().join("cmp4")).is_err());
}

#[test]
fn linking_gives_a_local_mod_its_gamebanana_page() {
    let mut w = World::new();
    let m = local_mod(&mut w, "haze_miku_dir.vpk", &[("models/heroes/haze/haze.vmdl_c", b"model")]);
    assert!(matches!(m.source, ModSource::Local { .. }));
    assert_eq!(m.name, "haze_miku");
    w.manager.deploy().unwrap();
    let deployed = w.deployed();

    let linked = w.manager.link_mod(&m.id, link_request(900, 7001, LinkKind::Identical)).unwrap();
    assert_eq!(linked.id, m.id, "the library entry stays the same");
    assert_eq!(linked.name, "Miku Haze");
    assert_eq!(linked.author.as_deref(), Some("someone"));
    assert_eq!(linked.category.as_deref(), Some("Skins"));
    assert_eq!(linked.version.as_deref(), Some("1.2"));
    assert!(linked.thumbnail.is_some());
    assert_eq!(linked.link_kind, Some(LinkKind::Identical));
    assert_eq!(linked.source.gamebanana_item(), Some(("Mod", 900)));
    assert_eq!(linked.source.file().map(|f| f.0), Some(7001));
    assert!(linked.local_origin.as_deref().is_some_and(|p| p.ends_with("haze_miku_dir.vpk")));
    assert_eq!(linked.files.iter().map(|f| (f.key.as_str(), f.file_id)).collect::<Vec<_>>(), [("7001", 7001)], "the page's file it is");
    let unnamed: Vec<VpkUnit> = linked.units.iter().map(|u| VpkUnit { part: None, ..u.clone() }).collect();
    assert_eq!(unnamed, m.units, "the files are untouched");
    assert_eq!(linked.units[0].part.as_deref(), Some("7001"));
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), deployed, "and so is the game folder");

    // It survives a restart.
    w.reopen();
    let again = w.manager.get_mod(&m.id).unwrap().clone();
    assert_eq!(again, linked);

    // Linking again (a correction) keeps where the file came from.
    let relinked = w.manager.link_mod(&m.id, link_request(901, 0, LinkKind::Unverified)).unwrap();
    assert_eq!(relinked.source.gamebanana_item(), Some(("Mod", 901)));
    assert_eq!(relinked.source.file().map(|f| f.0), Some(0));
    assert_eq!(relinked.files.iter().map(|f| (f.key.as_str(), f.file_id)).collect::<Vec<_>>(), [("x1", 0)], "a file that is not known yet");
    assert_eq!(relinked.units[0].part.as_deref(), Some("x1"));
    assert_eq!(relinked.link_kind, Some(LinkKind::Unverified));
    assert_eq!(relinked.local_origin, linked.local_origin);
}

#[test]
fn linking_respects_a_name_and_hero_the_user_chose() {
    let mut w = World::new();
    let m = local_mod(&mut w, "pak01_dir.vpk", &[("models/heroes/haze/haze.vmdl_c", b"model")]);
    w.manager
        .patch_mod(&m.id, ModPatch { name: Some("My favourite".into()), hero: Some("Wraith".into()), notes: None })
        .unwrap();
    let linked = w.manager.link_mod(&m.id, link_request(900, 7001, LinkKind::Identical)).unwrap();
    assert_eq!(linked.name, "My favourite");
    assert_eq!(linked.hero.as_deref(), Some("Wraith"));
    assert_eq!(linked.author.as_deref(), Some("someone"));
}

#[test]
fn unlinking_makes_it_a_plain_local_file_again() {
    let mut w = World::new();
    let m = local_mod(&mut w, "haze_miku_dir.vpk", &[("models/heroes/haze/haze.vmdl_c", b"model")]);
    w.manager.link_mod(&m.id, link_request(900, 7001, LinkKind::Identical)).unwrap();
    let unlinked = w.manager.unlink_mod(&m.id).unwrap();
    assert!(matches!(&unlinked.source, ModSource::Local { original_path } if original_path.ends_with("haze_miku_dir.vpk")));
    assert_eq!(unlinked.link_kind, None);
    assert_eq!(unlinked.local_origin, None);
    assert_eq!((&unlinked.author, &unlinked.thumbnail, &unlinked.version), (&None, &None, &None));
    assert_eq!(unlinked.units, m.units);
    // Name and hero are what a fresh import of the file gives.
    assert_eq!((unlinked.name.as_str(), &unlinked.hero), (m.name.as_str(), &m.hero));
    assert_eq!(unlinked, m, "exactly as before the link");

    // A name or hero the user chose stays through linking and unlinking.
    w.manager
        .patch_mod(&m.id, ModPatch { name: Some("Mine".into()), hero: Some("Wraith".into()), notes: None })
        .unwrap();
    w.manager.link_mod(&m.id, link_request(900, 7001, LinkKind::Identical)).unwrap();
    let unlinked = w.manager.unlink_mod(&m.id).unwrap();
    assert_eq!((unlinked.name.as_str(), unlinked.hero.as_deref()), ("Mine", Some("Wraith")));
    // There is nothing left to undo.
    assert!(w.manager.unlink_mod(&m.id).is_err());
}

#[test]
fn links_that_make_no_sense_are_refused() {
    let mut w = World::new();
    // A mod DCMM installed from GameBanana already has its page.
    let zip = w.zip_with("skin", &[("models/a.vmdl_c", b"v1")]);
    let from_gb = w
        .manager
        .install(&zip, ModMeta { name: "skin".into(), source: Some(gb_source(10, 100, "skin.zip", 1)), ..ModMeta::default() }, None)
        .unwrap();
    assert!(w.manager.link_mod(&from_gb.id, link_request(900, 7001, LinkKind::Identical)).is_err());
    assert!(w.manager.unlink_mod(&from_gb.id).is_err());

    // A file that is already in the library cannot be claimed twice.
    let local = local_mod(&mut w, "copy_dir.vpk", &[("models/a.vmdl_c", b"v1")]);
    let error = w.manager.link_mod(&local.id, link_request(10, 100, LinkKind::Identical)).unwrap_err();
    assert!(error.to_string().contains("already installed"), "{error}");
    // Without a known file there is nothing to clash with.
    w.manager.link_mod(&local.id, link_request(10, 0, LinkKind::Unverified)).unwrap();

    // The request has to carry a GameBanana page.
    let other = local_mod(&mut w, "other_dir.vpk", &[("models/b.vmdl_c", b"x")]);
    let bad = LinkRequest {
        source: ModSource::Local { original_path: "x".into() },
        ..link_request(1, 1, LinkKind::Unverified)
    };
    assert!(w.manager.link_mod(&other.id, bad).is_err());
    assert!(w.manager.link_mod("no-such-mod", link_request(1, 1, LinkKind::Unverified)).is_err());
}

#[test]
fn an_update_turns_a_linked_mod_into_a_regular_gamebanana_mod() {
    let mut w = World::new();
    let m = local_mod(&mut w, "haze_miku_dir.vpk", &[("models/heroes/haze/haze.vmdl_c", b"old")]);
    w.manager.link_mod(&m.id, link_request(900, 0, LinkKind::OtherVersion)).unwrap();
    // The update check offers the newest file; installing it replaces the mod in place.
    let zip = w.downloads().join("haze_miku_9f8e7.zip");
    write_zip(&zip, &[("pak01_dir.vpk", &build_vpk(&[("models/heroes/haze/haze.vmdl_c", b"new")]))]);
    let updated = w
        .manager
        .install(
            &zip,
            ModMeta { name: "Miku Haze".into(), source: Some(gb_source(900, 7002, "haze_miku_9f8e7.zip", 600)), ..ModMeta::default() },
            Some(&m.id),
        )
        .unwrap();
    assert_eq!(updated.id, m.id);
    assert_eq!(updated.source.file().map(|f| f.0), Some(7002));
    assert_eq!(updated.link_kind, None, "the exact file is known now");
    assert_eq!(updated.local_origin, None, "it is a regular GameBanana mod from here on");
    assert!(w.manager.unlink_mod(&m.id).is_err());
    assert!(w.manager.link_mod(&m.id, link_request(901, 7003, LinkKind::Identical)).is_err());
}

#[test]
fn the_entry_an_install_would_replace_is_known_beforehand() {
    let mut w = World::new();
    let zip = w.zip_with("skin", &[("models/a.vmdl_c", b"v1")]);
    let first = w
        .manager
        .install(&zip, ModMeta { name: "skin".into(), source: Some(gb_source(10, 100, "skin.zip", 1)), ..ModMeta::default() }, None)
        .unwrap();
    let local = local_mod(&mut w, "other_dir.vpk", &[("models/b.vmdl_c", b"x")]);
    w.manager.link_mod(&local.id, link_request(20, 0, LinkKind::Unverified)).unwrap();
    let m = &w.manager;
    let key = first.files[0].key.clone();
    assert_eq!(key, "100");
    // An update names its mod: a download replaces the file it updates...
    assert_eq!(
        m.install_plan(Some(&gb_source(10, 150, "skin.zip", 2)), Some(&first.id), None),
        InstallPlan::ReplaceFile { id: first.id.clone(), key: key.clone() }
    );
    // ...and files chosen from disk replace the whole entry.
    assert_eq!(m.install_plan(None, Some(&first.id), None), InstallPlan::ReplaceMod { id: first.id.clone() });
    // The same GameBanana file again replaces the copy that is there.
    assert_eq!(
        m.install_plan(Some(&gb_source(10, 100, "skin.zip", 1)), None, None),
        InstallPlan::ReplaceFile { id: first.id.clone(), key: key.clone() }
    );
    // Another file of the same page joins the page's entry.
    assert_eq!(m.install_plan(Some(&gb_source(10, 101, "skin2.zip", 2)), None, None), InstallPlan::AddFile { id: first.id.clone() });
    // A local file and an unknown id are new mods.
    assert_eq!(m.install_plan(None, None, None), InstallPlan::New);
    assert_eq!(m.install_plan(None, Some("gone"), None), InstallPlan::New);
    // A page linked by hand without a known file: a download of that page
    // joins its entry; it never counts as "the same file".
    assert_eq!(m.install_plan(Some(&gb_source(20, 0, "x.zip", 0)), None, None), InstallPlan::AddFile { id: local.id.clone() });
    assert_eq!(m.install_plan(Some(&gb_source(30, 0, "x.zip", 0)), None, None), InstallPlan::New);
    // A plan says whether files the game may have open are replaced.
    assert!(InstallPlan::ReplaceFile { id: "a".into(), key: "b".into() }.replaces_files());
    assert!(!InstallPlan::AddFile { id: "a".into() }.replaces_files());
    assert!(!InstallPlan::New.replaces_files());
}

// -- a GameBanana page is one entry; its files are the entry's variants --------

fn page_file(item: u64, file: u64, name: &str, added: i64, label: &str) -> ModMeta {
    ModMeta {
        name: "Holliday Remodel".into(),
        author: Some("modder".into()),
        source: Some(gb_source(item, file, name, added)),
        file_label: Some(label.into()),
        ..ModMeta::default()
    }
}

/// What another mod is needed for is what its page said last.
#[test]
fn a_mod_knows_which_others_it_needs() {
    let mut w = World::new();
    let need = |id: u64| NeededMod { model: "Mod".into(), item_id: id, name: format!("Mod {id}") };
    let meta = |file: u64, requires: Option<Vec<NeededMod>>| ModMeta { requires, ..page_file(701217, file, "a.zip", file as i64, "A") };
    let first = w.zip_with("a", &[("x.txt", b"1")]);
    let made = w.manager.install(&first, meta(1, Some(vec![need(709133)])), None).unwrap();
    assert_eq!(made.requires, [need(709133)]);
    // An update for which it could not be looked up keeps it, and it is saved.
    let again = w.zip_with("a2", &[("x.txt", b"2")]);
    assert_eq!(w.manager.install(&again, meta(2, None), Some(&made.id)).unwrap().requires, [need(709133)]);
    w.manager.set_requires(&made.id, vec![need(5), need(6)]).unwrap();
    w.reopen();
    assert_eq!(w.manager.get_mod(&made.id).unwrap().requires, [need(5), need(6)]);
    // The author took the list away.
    w.manager.set_requires(&made.id, Vec::new()).unwrap();
    w.reopen();
    assert!(w.manager.get_mod(&made.id).unwrap().requires.is_empty());
    assert!(w.manager.set_requires("nothing", Vec::new()).is_err());
}

fn parts_in_use(m: &InstalledMod) -> Vec<(&str, bool)> {
    m.units.iter().map(|u| (u.part.as_deref().unwrap_or("-"), u.enabled)).collect()
}

#[test]
fn another_file_of_a_page_joins_its_entry_as_a_variant() {
    let mut w = World::new();
    let body = "models/heroes/holliday/body.vmdl_c";
    let classic = w.zip_with("classic", &[(body, b"classic")]);
    let first = w.manager.install(&classic, page_file(656006, 1, "classic.zip", 10, "Classic"), None).unwrap();
    assert_eq!(first.files.iter().map(|f| (f.key.as_str(), f.label.as_deref())).collect::<Vec<_>>(), [("1", Some("Classic"))]);
    assert_eq!(parts_in_use(&first), [("1", true)]);
    w.install("Other", &[("x.txt", b"other")]);

    // A second file that changes the same game files: the same entry, in
    // its place, and the new file is off so the game keeps what was chosen.
    let winter = w.zip_with("winter", &[(body, b"winter")]);
    let joined = w.manager.install(&winter, page_file(656006, 2, "winter.zip", 20, "Winter"), None).unwrap();
    assert_eq!(joined.id, first.id);
    assert_eq!(w.manager.mods().len(), 2);
    assert_eq!(w.active_order(), vec![("Other".into(), true), ("Holliday Remodel".into(), true)]);
    assert_eq!(joined.files.iter().map(|f| (f.key.as_str(), f.label.as_deref())).collect::<Vec<_>>(), [("1", Some("Classic")), ("2", Some("Winter"))]);
    assert_eq!(parts_in_use(&joined), [("1", true), ("2", false)]);
    assert!(joined.has_variants);
    assert_eq!(joined.source.file().map(|f| f.0), Some(1), "the entry keeps describing its first file");
    assert_eq!(joined.installed_at, first.installed_at);
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "other"), ("pak02_dir.vpk", "classic")]));

    // "Use this one" switches to the other file.
    let used = w.manager.use_file(&first.id, "2").unwrap();
    assert_eq!(parts_in_use(&used), [("1", false), ("2", true)]);
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "other"), ("pak02_dir.vpk", "winter")]));
    assert!(w.manager.use_file(&first.id, "nope").is_err());

    // A file that changes other game files (optional sounds) joins switched on.
    let sounds = w.zip_with("sounds", &[("sounds/holliday/a.vsnd_c", b"sounds")]);
    let third = w.manager.install(&sounds, page_file(656006, 3, "sounds.zip", 30, "Sounds"), None).unwrap();
    assert_eq!(parts_in_use(&third), [("1", false), ("2", true), ("3", true)]);
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "other"), ("pak02_dir.vpk", "winter"), ("pak03_dir.vpk", "sounds")]));
    // Every VPK has a name of its own in the mod's folder.
    let dir = w.manager.paths().mod_dir(&first.id);
    assert_eq!(dir_entries(&dir), ["index.json", "u00_pak01_dir.vpk", "u01_pak01_dir.vpk", "u02_pak01_dir.vpk"]);
    // Using a file leaves files that change other things alone.
    let used = w.manager.use_file(&first.id, "1").unwrap();
    assert_eq!(parts_in_use(&used), [("1", true), ("2", false), ("3", true)]);
    w.manager.use_file(&first.id, "2").unwrap();

    // The same file again replaces only that file, in its place.
    let winter2 = w.zip_with("winter-again", &[(body, b"winter-2")]);
    let again = w.manager.install(&winter2, page_file(656006, 2, "winter.zip", 20, "Winter"), None).unwrap();
    assert_eq!(again.files.len(), 3);
    assert_eq!(parts_in_use(&again), [("1", false), ("2", true), ("3", true)]);
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed()[1], ("pak02_dir.vpk".to_string(), "winter-2".to_string()));
    assert_eq!(dir_entries(&dir), ["index.json", "u00_pak01_dir.vpk", "u02_pak01_dir.vpk", "u03_pak01_dir.vpk"]);

    // An update of one file (named by its key) leaves the others alone. The
    // file was not in use, so its new version is not either.
    let classic2 = w.zip_with("classic-2", &[(body, b"classic-2")]);
    let plan = w.manager.install_plan(Some(&gb_source(656006, 11, "classic.zip", 40)), Some(&first.id), Some("1"));
    assert_eq!(plan, InstallPlan::ReplaceFile { id: first.id.clone(), key: "1".into() });
    let updated = w.manager.install_download(&classic2, page_file(656006, 11, "classic.zip", 40, "Classic"), Some(&first.id), Some("1"), true).unwrap();
    assert_eq!(updated.files.iter().map(|f| (f.key.as_str(), f.file_id, f.file_added)).collect::<Vec<_>>(), [("11", 11, 40), ("2", 2, 20), ("3", 3, 30)]);
    assert_eq!(parts_in_use(&updated), [("11", false), ("2", true), ("3", true)]);
    assert_eq!(updated.source.file().map(|f| f.0), Some(11));
    // Without a key, an update finds the file by its name.
    assert_eq!(
        w.manager.install_plan(Some(&gb_source(656006, 12, "winter.zip", 50)), Some(&first.id), None),
        InstallPlan::ReplaceFile { id: first.id.clone(), key: "2".into() }
    );
    // A file of the page it does not hold yet joins it, also from the mod's own Update button.
    assert_eq!(w.manager.install_plan(Some(&gb_source(656006, 99, "brand_new.zip", 60)), Some(&first.id), None), InstallPlan::AddFile { id: first.id.clone() });

    // Updates are tracked file by file; the entry shows the first one pending.
    let update = |file_id: u64, name: &str| UpdateInfo { file_id, file_name: name.into(), file_added: 100, file_size: 10, download_url: format!("https://gamebanana.com/dl/{file_id}"), version: None, checked_at: 1, md5: None, remote: None };
    w.manager.set_file_updates(&first.id, vec![("2".into(), Some(update(22, "winter.zip"))), ("3".into(), Some(update(33, "sounds.zip"))), ("gone".into(), Some(update(1, "x.zip")))]).unwrap();
    let m = w.manager.get_mod(&first.id).unwrap().clone();
    assert_eq!(m.files.iter().map(|f| f.update.as_ref().map(|u| u.file_id)).collect::<Vec<_>>(), [None, Some(22), Some(33)]);
    assert_eq!(m.update.as_ref().map(|u| u.file_id), Some(22));
    w.manager.set_file_updates(&first.id, vec![("2".into(), None)]).unwrap();
    assert_eq!(w.manager.get_mod(&first.id).unwrap().update.as_ref().map(|u| u.file_id), Some(33));
    w.manager.skip_update(&first.id).unwrap();
    let m = w.manager.get_mod(&first.id).unwrap().clone();
    assert_eq!((m.update.clone(), m.files[2].skipped_update), (None, Some(33)));

    // A file can be taken out of use, but one stays in use.
    let rested = w.manager.rest_file(&first.id, "3").unwrap();
    assert_eq!(parts_in_use(&rested), [("11", false), ("2", true), ("3", false)]);
    assert!(w.manager.rest_file(&first.id, "2").is_err());
    assert!(w.manager.rest_file(&first.id, "nope").is_err());

    // Removing the file in use hands over to the first one left.
    let removed = w.manager.remove_file(&first.id, "2").unwrap();
    assert_eq!(removed.files.iter().map(|f| f.key.as_str()).collect::<Vec<_>>(), ["11", "3"]);
    assert_eq!(parts_in_use(&removed), [("11", true), ("3", false)]);
    assert!(!removed.has_variants, "the files left change different things");
    assert_eq!(dir_entries(&dir).len(), 3, "its VPK is gone: {:?}", dir_entries(&dir));
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "other"), ("pak02_dir.vpk", "classic-2")]));
    // It all survives a restart, and the file index still matches the VPKs.
    w.reopen();
    assert_eq!(w.manager.get_mod(&first.id).unwrap(), &removed);
    assert_eq!(w.manager.mod_files(&first.id, 10).unwrap().len(), 2);
    let last = w.manager.remove_file(&first.id, "3").unwrap();
    assert_eq!(last.files.len(), 1);
    assert_eq!(last.size, last.units[0].size);
    assert!(w.manager.remove_file(&first.id, "11").is_err(), "the only file: remove the mod instead");
    assert!(w.manager.conflicts().unwrap().is_empty());
}

#[test]
fn a_failed_download_of_another_file_leaves_the_entry_as_it_was() {
    let mut w = World::new();
    let classic = w.zip_with("classic", &[("models/a.vmdl_c", b"classic")]);
    let first = w.manager.install(&classic, page_file(9, 1, "classic.zip", 10, "Classic"), None).unwrap();
    let broken = w.downloads().join("broken.zip");
    write_zip(&broken, &[("readme.txt", b"no vpk in here")]);
    assert!(w.manager.install(&broken, page_file(9, 2, "broken.zip", 20, "Broken"), None).is_err());
    assert_eq!(w.manager.get_mod(&first.id).unwrap(), &first);
    assert_eq!(dir_entries(&w.manager.paths().mod_dir(&first.id)), ["index.json", "u00_pak01_dir.vpk"]);
    assert_eq!(dir_entries(&w.manager.paths().mods_dir()), std::slice::from_ref(&first.id), "no staging folder is left");
}

#[test]
fn entries_of_one_page_from_an_older_library_are_merged_when_it_opens() {
    let mut w = World::new();
    let body = "models/heroes/holliday/body.vmdl_c";
    // Installed as three pages, then rewritten below into what 0.48.0 kept:
    // three entries of ONE page, each named after its file, no `files`.
    let install = |w: &mut World, item: u64, file: u64, zip: &str, name: &str, files: &[(&str, &[u8])]| {
        let path = w.zip_with(zip, files);
        w.manager.install(&path, ModMeta { name: name.into(), author: Some("modder".into()), source: Some(gb_source(item, file, &format!("{zip}.zip"), file as i64)), ..ModMeta::default() }, None).unwrap()
    };
    let classic = install(&mut w, 7001, 1, "classic", "Holliday Remodel", &[(body, b"classic")]);
    let winter = install(&mut w, 7002, 2, "winter", "Holliday Remodel (Winter Frontier)", &[(body, b"winter")]);
    let hat = install(&mut w, 7003, 3, "hat", "Holliday Remodel (No hat)", &[(body, b"nohat")]);
    let sounds = install(&mut w, 7004, 4, "sounds", "Holliday Remodel (Voice lines)", &[("sounds/holliday/a.vsnd_c", b"sounds")]);
    let other = w.install("Other", &[("x.txt", b"other")]);
    // Top to bottom: Other, sounds, hat, winter, classic. Winter is switched
    // off; hat and classic are both on, so hat (higher) is what the game shows.
    w.manager.set_enabled(&winter.id, false).unwrap();
    w.manager.patch_mod(&winter.id, ModPatch { notes: Some("the snowy one".into()), ..ModPatch::default() }).unwrap();
    let ranked = w.manager.create_profile("Ranked", Some("default")).unwrap();
    w.manager.set_active_profile(&ranked).unwrap();
    for id in [&classic.id, &hat.id, &sounds.id, &other.id] {
        w.manager.set_enabled(id, false).unwrap();
    }
    w.manager.set_enabled(&winter.id, true).unwrap();
    w.manager.set_active_profile("default").unwrap();
    w.manager.deploy().unwrap();
    let before = w.deployed();
    assert_eq!(before, pairs(&[("pak01_dir.vpk", "other"), ("pak02_dir.vpk", "sounds"), ("pak03_dir.vpk", "nohat"), ("pak04_dir.vpk", "classic")]));

    let library = w.manager.paths().library_file();
    let mut mods: serde_json::Value = serde_json::from_slice(&fs::read(&library).unwrap()).unwrap();
    for m in mods.as_array_mut().unwrap() {
        if m["source"]["itemId"].as_u64().is_some_and(|i| i > 7000) {
            m["source"]["itemId"] = 700.into();
            m["source"]["profileUrl"] = "https://gamebanana.com/mods/700".into();
            m.as_object_mut().unwrap().remove("files");
            for u in m["units"].as_array_mut().unwrap() {
                u.as_object_mut().unwrap().remove("part");
            }
            // 0.48.0 kept a pending and a skipped update on the entry itself.
            if m["source"]["fileId"] == 1 {
                m["update"] = serde_json::json!({ "fileId": 10, "fileName": "classic.zip", "fileAdded": 99, "fileSize": 5, "downloadUrl": "https://gamebanana.com/dl/10", "checkedAt": 1 });
            }
            if m["source"]["fileId"] == 3 {
                m["skippedUpdate"] = 30.into();
            }
        }
    }
    fs::write(&library, serde_json::to_vec_pretty(&mods).unwrap()).unwrap();
    w.reopen();

    // One entry for the page, where the highest of them was.
    assert_eq!(w.manager.mods().len(), 2);
    let m = w.manager.mods().iter().find(|m| m.name != "Other").unwrap().clone();
    assert_eq!(m.id, sounds.id, "the entry highest in the active profile stays");
    assert_eq!(m.name, "Holliday Remodel", "the page's name, without a file's name in brackets");
    assert_eq!(w.active_order(), vec![("Other".into(), true), ("Holliday Remodel".into(), true)]);
    assert_eq!(
        m.files.iter().map(|f| (f.key.as_str(), f.label.as_deref())).collect::<Vec<_>>(),
        [("4", Some("Voice lines")), ("3", Some("No hat")), ("2", Some("Winter Frontier")), ("1", None)],
        "each file keeps the name its entry carried"
    );
    // In use: what the game showed. Winter's entry was off, and classic was
    // wholly overridden by the hat variant above it.
    assert_eq!(parts_in_use(&m), [("4", true), ("3", true), ("2", false), ("1", false)]);
    assert!(m.has_variants);
    assert_eq!(m.notes.as_deref(), Some("the snowy one"));
    assert_eq!(m.files[3].update.as_ref().map(|u| u.file_id), Some(10), "the pending update belongs to its file");
    assert_eq!(m.update.as_ref().map(|u| u.file_id), Some(10));
    assert_eq!(m.files[1].skipped_update, Some(30));
    assert_eq!(m.source.file().map(|f| f.0), Some(4));
    assert_eq!(m.size, m.units.iter().map(|u| u.size).sum::<u64>());
    assert_eq!(w.manager.merged_on_open(), 3);
    // The VPKs are together in one folder and the others' folders are gone.
    let mods_dir = w.manager.paths().mods_dir();
    assert_eq!(dir_entries(&mods_dir).len(), 2, "{:?}", dir_entries(&mods_dir));
    assert_eq!(dir_entries(&w.manager.paths().mod_dir(&m.id)), ["index.json", "u00_pak01_dir.vpk", "u01_pak01_dir.vpk", "u02_pak01_dir.vpk", "u03_pak01_dir.vpk"]);
    // In the other profile it is on, because one of its entries was.
    let ranked_profile = w.manager.profiles().profiles.iter().find(|p| p.id == ranked).unwrap().clone();
    assert_eq!(ranked_profile.entries.iter().filter(|e| e.mod_id == m.id).count(), 1);
    assert!(ranked_profile.is_enabled(&m.id));
    assert_eq!(ranked_profile.entries.len(), 2);
    // The game folder needs the same files as before.
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "other"), ("pak02_dir.vpk", "sounds"), ("pak03_dir.vpk", "nohat")]));
    // The library and profiles from before are kept beside the new ones.
    assert!(library.with_extension("before-merge.json").is_file());
    assert!(w.manager.paths().profiles_file().with_extension("before-merge.json").is_file());
    // The other variants are one click away.
    let used = w.manager.use_file(&m.id, "2").unwrap();
    assert_eq!(parts_in_use(&used), [("4", true), ("3", false), ("2", true), ("1", false)]);
    // Opening again changes nothing.
    w.reopen();
    assert_eq!(w.manager.merged_on_open(), 0);
    assert_eq!(w.manager.mods().iter().find(|x| x.id == m.id).unwrap(), &used);
    assert_eq!(w.manager.mods().len(), 2);
    assert!(w.manager.conflicts().unwrap().is_empty());
    let _ = (classic, hat, other);
}

#[test]
fn entries_that_were_all_switched_off_merge_with_the_first_ones_choice() {
    let mut w = World::new();
    let a = w.manager.install(&w.zip_with("a", &[("models/a.vmdl_c", b"a")]), ModMeta { name: "Skin".into(), source: Some(gb_source(61, 1, "a.zip", 1)), ..ModMeta::default() }, None).unwrap();
    let b = w.manager.install(&w.zip_with("b", &[("models/a.vmdl_c", b"b")]), ModMeta { name: "My own name".into(), source: Some(gb_source(62, 2, "b.zip", 2)), ..ModMeta::default() }, None).unwrap();
    w.manager.patch_mod(&b.id, ModPatch { name: Some("My own name".into()), ..ModPatch::default() }).unwrap();
    w.manager.set_enabled(&a.id, false).unwrap();
    w.manager.set_enabled(&b.id, false).unwrap();
    let library = w.manager.paths().library_file();
    let text = fs::read_to_string(&library).unwrap().replace("\"itemId\": 62", "\"itemId\": 61");
    assert!(text.matches("\"itemId\": 61").count() == 2, "{text}");
    fs::write(&library, text).unwrap();
    w.reopen();
    assert_eq!(w.manager.mods().len(), 1);
    let m = w.manager.mods()[0].clone();
    assert_eq!(m.id, b.id);
    assert_eq!(m.name, "My own name", "a name the user chose stays");
    assert_eq!(parts_in_use(&m), [("2", true), ("1", false)]);
    assert_eq!(w.active_order(), vec![("My own name".into(), false)], "still switched off");
}

#[test]
fn linking_a_file_from_disk_to_a_page_that_has_an_entry_merges_the_two() {
    let mut w = World::new();
    let zip = w.zip_with("skin", &[("models/heroes/haze/haze.vmdl_c", b"store")]);
    let store = w.manager.install(&zip, ModMeta { name: "Miku Haze".into(), source: Some(gb_source(900, 7001, "haze_miku.zip", 1)), ..ModMeta::default() }, None).unwrap();
    let local = local_mod(&mut w, "haze_miku_alt_dir.vpk", &[("models/heroes/haze/haze.vmdl_c", b"alt")]);
    // The local file is on top, so it is the one the game shows.
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "alt"), ("pak02_dir.vpk", "store")]));
    w.manager.link_mod(&local.id, link_request(900, 7002, LinkKind::Identical)).unwrap();
    assert_eq!(w.manager.mods().len(), 2, "linking alone changes one entry");
    let merged = w.manager.merge_page_of(&local.id).unwrap();
    assert_eq!(w.manager.mods().len(), 1);
    assert_eq!(merged.id, local.id);
    assert_eq!(merged.files.iter().map(|f| f.file_id).collect::<Vec<_>>(), [7002, 7001]);
    assert_eq!(parts_in_use(&merged), [("7002", true), ("7001", false)]);
    assert_eq!((merged.link_kind, merged.local_origin.clone()), (None, None), "a regular entry of the page now");
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "alt")]));
    // A mod alone on its page is left as it is.
    let single = w.manager.merge_page_of(&merged.id).unwrap();
    assert_eq!(single, merged);
    let _ = store;
}

#[test]
fn removing_the_last_mod_leaves_no_empty_addons_folder() {
    let mut w = World::new();
    assert!(!w.game.addons().exists(), "a fresh game has no addons folder");
    let m = w.install("only", &[("models/a.vmdl_c", b"x")]);
    w.manager.deploy().unwrap();
    assert!(w.game.addons().join("pak01_dir.vpk").is_file());
    // Switching the mod off empties the folder, and the folder goes with it.
    w.manager.set_enabled(&m.id, false).unwrap();
    w.manager.deploy().unwrap();
    assert!(!w.game.addons().exists(), "nothing of DCMM is left, not even the folder");
    // It comes back when needed.
    w.manager.set_enabled(&m.id, true).unwrap();
    w.manager.deploy().unwrap();
    assert!(w.game.addons().join("pak01_dir.vpk").is_file());
    w.manager.remove_mod(&m.id).unwrap();
    w.manager.deploy().unwrap();
    assert!(!w.game.addons().exists());

    // A folder that holds something DCMM did not put there stays.
    let m = w.install("again", &[("models/a.vmdl_c", b"x")]);
    w.manager.deploy().unwrap();
    fs::write(w.game.addons().join("notes.txt"), b"mine").unwrap();
    w.manager.remove_mod(&m.id).unwrap();
    w.manager.deploy().unwrap();
    assert_eq!(dir_entries(&w.game.addons()), vec!["notes.txt"]);
}

#[test]
fn held_mods_are_switched_on_when_released_unless_the_user_decided_first() {
    let mut w = World::new();
    w.install("first", &[("models/a.vmdl_c", b"first")]);
    let add_held = |w: &mut World, name: &str, file: &str| {
        let zip = w.zip_with(name, &[(file, name.as_bytes())]);
        let m = w
            .manager
            .install_as(&zip, ModMeta { name: name.into(), ..ModMeta::default() }, None, false)
            .unwrap();
        w.manager.mark_held(&m.id).unwrap();
        m.id
    };
    let second = add_held(&mut w, "second", "models/b.vmdl_c");
    let third = add_held(&mut w, "third", "models/c.vmdl_c");
    let fourth = add_held(&mut w, "fourth", "models/d.vmdl_c");
    assert!(w.manager.has_held());
    assert!(w.manager.get_mod(&second).unwrap().held);

    // Switching one off again by hand and one on by hand: both stop waiting.
    w.manager.set_enabled(&third, false).unwrap();
    w.manager.set_many_enabled(std::slice::from_ref(&fourth), true).unwrap();
    assert!(!w.manager.get_mod(&third).unwrap().held);
    assert!(!w.manager.get_mod(&fourth).unwrap().held);

    // The held state survives a restart of the program.
    w.reopen();
    assert!(w.manager.get_mod(&second).unwrap().held, "held is saved with the library");
    let released = w.manager.release_held().unwrap();
    assert_eq!(released, vec!["second".to_string()]);
    assert!(!w.manager.has_held());
    assert_eq!(
        w.active_order(),
        vec![
            ("fourth".to_string(), true),
            ("third".to_string(), false),
            ("second".to_string(), true),
            ("first".to_string(), true)
        ]
    );
    // Nothing waits any more: a second release changes nothing.
    assert!(w.manager.release_held().unwrap().is_empty());
}

#[test]
fn several_mods_can_be_switched_and_removed_together() {
    let mut w = World::new();
    let a = w.install("a", &[("models/a.vmdl_c", b"a")]).id;
    let b = w.install("b", &[("models/b.vmdl_c", b"b")]).id;
    let c = w.install("c", &[("models/c.vmdl_c", b"c")]).id;
    w.manager.set_many_enabled(&[a.clone(), c.clone()], false).unwrap();
    assert_eq!(
        w.active_order(),
        vec![("c".to_string(), false), ("b".to_string(), true), ("a".to_string(), false)]
    );
    // An id that does not exist stops the whole change.
    assert!(w.manager.set_many_enabled(&[b.clone(), "nope".into()], false).is_err());
    assert!(w.manager.remove_many(&[b.clone(), "nope".into()]).is_err());
    assert_eq!(w.manager.mods().len(), 3, "nothing was removed");
    assert_eq!(w.manager.remove_many(&[a, b]).unwrap(), 2);
    assert_eq!(w.active_order(), vec![("c".to_string(), false)]);
}

/// A game text file with the given lines.
fn lang(lines: &[(&str, &str)]) -> Vec<u8> {
    let mut s = String::from("\u{feff}\"lang\"\r\n{\r\n\t\"Language\"\t\t\"english\"\r\n\t\"Tokens\"\r\n\t{\r\n");
    for (k, v) in lines {
        s.push_str(&format!("\t\t\"{k}\"\t\t\"{v}\"\r\n"));
    }
    s.push_str("\t}\r\n}\r\n");
    s.into_bytes()
}

/// The lines of a text file inside a deployed VPK.
/// A first look, the way the shell does it. Returns what was said meanwhile.
fn look_first(w: &mut World, ids: &[String]) -> Vec<usize> {
    let mut said = Vec::new();
    let mut look = w.manager.first_look(ids).unwrap();
    look.look(&mut |i| said.push(i));
    w.manager.learn(look);
    said
}

fn deployed_lines(vpk: &Path, path: &str) -> Vec<(String, String)> {
    let files = crate::vpk::read_files(vpk, &[], |p| p == path, 1 << 20).unwrap();
    let parsed = crate::langfile::parse(&files[0].1).unwrap();
    parsed.tokens.iter().map(|t| (t.key.clone(), t.raw_value.trim_matches('"').to_string())).collect()
}

#[test]
fn an_outdated_table_gets_the_games_new_rows_and_keeps_the_mods_changes() {
    use crate::health::{FixChoice, HealthStatus};
    use crate::kv3::Node;
    use crate::tables::{self, tests::compiled};
    const HEROES: &str = "scripts/heroes.vdata_c";
    let object = |members: &[(&str, Node)]| Node::Object(members.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect());
    let row = |speed: i64, model: &str, effect: &str| object(&[("speed", Node::Int(speed)), ("model", Node::Text(model.into())), ("effect", Node::Text(effect.into()))]);
    let update = |w: &World, build: u32, table: &Node| {
        let citadel = w.game.citadel();
        let files = [(HEROES.to_string(), compiled(table)), ("particles/now.vpcf_c".to_string(), b"effect".to_vec())];
        crate::vpk::write_vpk(&citadel.join("pak01_dir.vpk"), &files).unwrap();
        fs::write(citadel.join("steam.inf"), format!("ClientVersion={build}\r\nVersionDate=Jan 0{} 2027\r\n", build % 10)).unwrap();
    };
    let mut w = World::new();
    let first = object(&[("test_a", row(6, "a.vmdl", "particles/old.vpcf")), ("test_b", row(6, "b.vmdl", "particles/old.vpcf"))]);
    update(&w, 9001, &first);
    // DCMM looks at each version, also before there is a mod with a table.
    look_first(&mut w, &[]);
    assert!(w.manager.paths.tables_dir().join("scripts+heroes.vdata_c").is_file());

    // A mod for this version: another model for A, which it brings along, and
    // for B another effect of the game.
    let mine = object(&[("test_a", row(6, "models/mine.vmdl", "particles/old.vpcf")), ("test_b", row(6, "b.vmdl", "particles/other.vpcf"))]);
    let skin = w.install("Skin", &[(HEROES, &compiled(&mine)), ("models/mine.vmdl_c", b"model")]);
    let health = |w: &mut World| w.manager.mod_health().remove(0);
    assert_eq!(health(&mut w).status, HealthStatus::Works);

    // The game gets another hero, and A becomes faster.
    let second = object(&[("test_a", row(7, "a.vmdl", "particles/now.vpcf")), ("test_b", row(6, "b.vmdl", "particles/now.vpcf")), ("test_c", row(5, "c.vmdl", "particles/now.vpcf"))]);
    update(&w, 9002, &second);
    let found = health(&mut w);
    assert_eq!(found.status, HealthStatus::Fixable);
    let table = &found.outdated_tables[0];
    assert_eq!((table.path.as_str(), table.missing, &table.examples, table.old), (HEROES, 1, &vec!["test_c".to_string()], 2));
    assert_eq!((table.from.as_deref(), table.own, &table.own_rows, table.lost), (Some("2027-01-01"), 2, &vec!["test_a".to_string(), "test_b".to_string()], 1));

    w.manager.set_fix_choice(std::slice::from_ref(&skin.id), FixChoice::Fix).unwrap();
    w.manager.deploy().unwrap();
    assert!(w.manager.deploy_status().unwrap().in_sync);
    let in_game = |w: &World| tables::values(&crate::vpk::read_files(&w.game.addons().join("pak01_dir.vpk"), &[], |p| p == HEROES, 1 << 20).unwrap()[0].1).unwrap();
    let fixed = in_game(&w);
    assert_eq!((fixed.at("test_a").at("speed").number(), fixed.at("test_a").at("model").text()), (Some(7.0), "models/mine.vmdl"));
    assert!(fixed.has("test_c"));
    assert_eq!(fixed.at("test_b").at("effect").text(), "particles/now.vpcf", "the effect the mod chose is not in the game any more");

    // Another mod has that effect: then the change stays.
    let effect = w.install("Effect", &[("particles/other.vpcf_c", b"effect")]);
    assert!(!w.manager.deploy_status().unwrap().in_sync);
    w.manager.deploy().unwrap();
    assert_eq!(in_game(&w).at("test_b").at("effect").text(), "particles/other.vpcf");
    w.manager.remove_mod(&effect.id).unwrap();

    // The original files again: no fix.
    w.manager.set_fix_choice(std::slice::from_ref(&skin.id), FixChoice::Original).unwrap();
    w.manager.deploy().unwrap();
    assert!(!in_game(&w).has("test_c"));
}

#[test]
fn the_changes_of_several_mods_to_a_table_are_put_together() {
    use crate::health::FixChoice;
    use crate::kv3::Node;
    use crate::tables::{self, tests::compiled};
    const HEROES: &str = "scripts/heroes.vdata_c";
    let object = |members: &[(&str, Node)]| Node::Object(members.iter().map(|(k, v)| ((*k).to_string(), v.clone())).collect());
    let table = |a: [i64; 2], b: [i64; 2]| {
        let row = |v: [i64; 2]| object(&[("speed", Node::Int(v[0])), ("health", Node::Int(v[1]))]);
        object(&[("test_a", row(a)), ("test_b", row(b))])
    };
    let mut w = World::new();
    let update = |w: &World, build: u32, t: &Node| {
        crate::vpk::write_vpk(&w.game.citadel().join("pak01_dir.vpk"), &[(HEROES.to_string(), compiled(t))]).unwrap();
        fs::write(w.game.citadel().join("steam.inf"), format!("ClientVersion={build}\r\nVersionDate=Jan 01 2027\r\n")).unwrap();
    };
    update(&w, 9001, &table([1, 1], [1, 1]));
    look_first(&mut w, &[]);
    // Both change A's speed, and each something else. The first also has a
    // file of its own that both have.
    let one = w.install("One", &[(HEROES, &compiled(&table([5, 5], [1, 1])))]);
    let two = w.install("Two", &[(HEROES, &compiled(&table([7, 1], [1, 7]))), ("models/x.vmdl_c", b"two")]);
    let three = w.install("Three", &[(HEROES, &compiled(&table([9, 1], [1, 1])))]);
    let combine = |w: &mut World, on: bool| w.manager.update_settings(Settings { combine_tables: on, ..w.manager.settings().clone() }).unwrap();
    let in_game = |w: &mut World| {
        w.manager.deploy().unwrap();
        let read = crate::vpk::read_files(&w.game.addons().join("pak01_dir.vpk"), &[], |p| p == HEROES, 1 << 20).unwrap();
        let t = tables::values(&read[0].1).unwrap();
        ["test_a", "test_b"].map(|row| [t.at(row).at("speed").number().unwrap() as i64, t.at(row).at("health").number().unwrap() as i64])
    };
    let conflict = |w: &mut World, winner: &str, loser: &str| w.manager.conflicts().unwrap().into_iter().find(|c| c.winner == winner && c.loser == loser).unwrap();

    // The newest mod is first in the order: make it One, Two, Three.
    let order: Vec<String> = [&one, &two, &three].iter().map(|m| m.id.clone()).collect();
    w.manager.reorder(&order).unwrap();
    assert_eq!(in_game(&mut w), [[5, 5], [1, 1]], "only the first one counts");
    let c = conflict(&mut w, &one.id, &two.id);
    assert_eq!((c.tables, c.combined), (vec![HEROES.to_string()], false));

    combine(&mut w, true);
    assert!(!w.manager.deploy_status().unwrap().in_sync);
    assert_eq!(in_game(&mut w), [[5, 5], [1, 7]], "where both change the same, the first counts");
    let c = conflict(&mut w, &one.id, &two.id);
    assert!(c.combined && c.is_resolved());
    // The third only changes what the first changes, too.
    let c = conflict(&mut w, &one.id, &three.id);
    assert_eq!((c.tables.len(), c.combined, c.is_resolved()), (0, false, false));

    // A mod whose original files the user wants takes no part; the first
    // one then has the table for itself.
    w.manager.set_fix_choice(std::slice::from_ref(&two.id), FixChoice::Original).unwrap();
    assert_eq!(in_game(&mut w), [[5, 5], [1, 1]]);
    assert!(!conflict(&mut w, &one.id, &two.id).combined);
    w.manager.set_fix_choice(std::slice::from_ref(&two.id), FixChoice::Ask).unwrap();
    w.manager.set_fix_choice(std::slice::from_ref(&one.id), FixChoice::Original).unwrap();
    assert_eq!(in_game(&mut w), [[5, 5], [1, 1]]);
    w.manager.set_fix_choice(std::slice::from_ref(&one.id), FixChoice::Ask).unwrap();

    // The game changes: the copies are old, and wait for the user's word.
    update(&w, 9002, &table([1, 2], [2, 1]));
    assert_eq!(in_game(&mut w), [[5, 5], [1, 1]]);
    let both = [one.id.clone(), two.id.clone()];
    w.manager.set_fix_choice(&both, FixChoice::Fix).unwrap();
    assert_eq!(in_game(&mut w), [[5, 5], [2, 7]]);
    combine(&mut w, false);
    assert_eq!(in_game(&mut w), [[5, 5], [2, 1]]);
}

#[test]
fn nothing_is_said_about_a_mod_from_the_games_folder_before_its_first_look() {
    use crate::health::HealthStatus;
    let mut w = World::new();
    let names = "resource/localization/citadel_gc_hero_names/citadel_gc_hero_names_english.txt";
    let game_file = w.game.citadel().join(names);
    fs::create_dir_all(game_file.parent().unwrap()).unwrap();
    fs::write(&game_file, lang(&[("hero_a:n", "A"), ("hero_new:n", "New")])).unwrap();
    let skin = w.install("Skin", &[("models/x.vmdl_c", b"skin")]);
    let addons = w.game.addons();
    fs::create_dir_all(&addons).unwrap();
    fs::write(addons.join("pak04_dir.vpk"), build_vpk(&[(names, &lang(&[("hero_a:n", "Renamed")]))])).unwrap();
    let one = w.manager.taking(&["pak04_dir.vpk".into()]).unwrap().remove(0);
    one.bring(&mut |_| ()).unwrap();
    let old = w.manager.take_over(&one).unwrap();
    one.done();
    let said = |w: &mut World| -> Vec<(String, HealthStatus)> { w.manager.mod_health().into_iter().map(|h| (h.mod_id, h.status)).collect() };

    // Somebody else asks while it is not looked at yet, or while it is.
    assert_eq!(said(&mut w), [(skin.id.clone(), HealthStatus::Works)]);
    let mut look = w.manager.first_look(std::slice::from_ref(&old.id)).unwrap();
    let mut steps = Vec::new();
    look.look(&mut |i| steps.push(i));
    assert_eq!(steps, [0, 1]);
    assert_eq!(said(&mut w).len(), 1);
    // Then the library knows what was found, without a look of its own.
    w.manager.learn(look);
    let mut all = said(&mut w);
    all.sort_by_key(|(id, _)| *id == skin.id);
    assert_eq!(all, [(old.id.clone(), HealthStatus::Fixable), (skin.id, HealthStatus::Works)]);

    // One that did not get to its end: it is looked at like any other.
    fs::write(addons.join("pak09_dir.vpk"), build_vpk(&[("y.txt", b"y")])).unwrap();
    let one = w.manager.taking(&["pak09_dir.vpk".into()]).unwrap().remove(0);
    one.bring(&mut |_| ()).unwrap();
    let new = w.manager.take_over(&one).unwrap();
    assert_eq!(said(&mut w).len(), 2);
    w.manager.no_longer_unseen(std::slice::from_ref(&new.id));
    assert_eq!(said(&mut w).len(), 3);
}

#[test]
fn after_a_start_or_an_update_of_the_game_the_fixes_stay_until_the_mods_were_looked_at() {
    use crate::health::{FixChoice, HealthStatus};
    let mut w = World::new();
    let names = "resource/localization/citadel_gc_hero_names/citadel_gc_hero_names_english.txt";
    let game_file = w.game.citadel().join(names);
    fs::create_dir_all(game_file.parent().unwrap()).unwrap();
    fs::write(&game_file, lang(&[("hero_a:n", "A"), ("hero_new:n", "New")])).unwrap();
    let old = w.install("Old names", &[(names, &lang(&[("hero_a:n", "Renamed")]))]);
    let skin = w.install("Skin", &[("models/x.vmdl_c", b"skin")]);
    w.manager.set_fix_choice(std::slice::from_ref(&old.id), FixChoice::Fix).unwrap();
    w.manager.deploy().unwrap();
    let said = |w: &mut World| -> Vec<(String, HealthStatus)> { w.manager.mod_health().into_iter().map(|h| (h.mod_id, h.status)).collect() };
    let fixed = |w: &World| deployed_lines(&w.game.addons().join("pak01_dir.vpk"), names).len();
    w.manager.await_first_look();
    assert!(w.manager.unseen().is_empty(), "all is known, so nobody waits");

    // Texts are read anew after each start. Until then nothing is said about
    // that mod, and its fix is in the game as it should be.
    w.reopen();
    w.manager.await_first_look();
    assert_eq!(w.manager.unseen(), std::slice::from_ref(&old.id));
    assert_eq!(said(&mut w), [(skin.id.clone(), HealthStatus::Works)]);
    let status = w.manager.deploy_status().unwrap();
    assert!(status.in_sync && status.deployed == 3, "{status:?}");
    // Whoever applies something meanwhile does not lose it.
    w.manager.set_enabled(&skin.id, false).unwrap();
    assert!(!w.manager.deploy_status().unwrap().in_sync);
    w.manager.deploy().unwrap();
    assert_eq!((fixed(&w), w.manager.deploy_status().unwrap().deployed), (2, 2));
    look_first(&mut w, std::slice::from_ref(&old.id));
    assert!(w.manager.unseen().is_empty() && said(&mut w).contains(&(old.id.clone(), HealthStatus::Fixed)));
    assert!(w.manager.deploy_status().unwrap().in_sync);

    // The game is updated while DCMM is closed: with the look comes that the
    // fix has to be made again.
    fs::write(&game_file, lang(&[("hero_a:n", "A"), ("hero_new:n", "New"), ("hero_newer:n", "Newer")])).unwrap();
    w.reopen();
    w.manager.await_first_look();
    assert!(w.manager.deploy_status().unwrap().in_sync);
    let ids = w.manager.unseen();
    look_first(&mut w, &ids);
    assert!(!w.manager.deploy_status().unwrap().in_sync);
    w.manager.deploy().unwrap();
    assert_eq!(fixed(&w), 3);
}

#[test]
fn a_file_is_unpacked_before_the_library_takes_it() {
    use crate::archive::Unpacked;
    let mut w = World::new();
    let zip = w.zip_with("Two", &[("a.txt", b"AAA")]);
    let place = w.manager.place_to_unpack().unwrap();
    let unpacked = Unpacked::of(&zip, place.clone()).unwrap();
    assert!(place.is_dir() && w.manager.mods().is_empty());
    let installed = w.manager.install_unpacked(&unpacked, ModMeta { name: "Two".into(), ..ModMeta::default() }, None, None, true).unwrap();
    assert_eq!((installed.name.as_str(), installed.units.len()), ("Two", 1));
    drop(unpacked);
    assert!(!place.exists(), "nothing is left of it");
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "AAA")]));

    // One that holds no mod says so, and leaves nothing either.
    let empty = w.dir.path().join("empty.zip");
    write_zip(&empty, &[("readme.txt", b"hello")]);
    let place = w.manager.place_to_unpack().unwrap();
    assert!(matches!(Unpacked::of(&empty, place.clone()), Err(crate::Error::NoVpkFound(_))));
    assert!(!place.exists());
}

#[test]
fn outdated_text_is_fixed_in_a_vpk_of_its_own_ahead_of_every_mod() {
    use crate::health::{FixChoice, HealthStatus};
    let mut w = World::new();
    let names = "resource/localization/citadel_gc_hero_names/citadel_gc_hero_names_english.txt";
    let game_file = w.game.citadel().join(names);
    fs::create_dir_all(game_file.parent().unwrap()).unwrap();
    fs::write(&game_file, lang(&[("hero_a:n", "A"), ("hero_new:n", "New")])).unwrap();
    let old_copy = lang(&[("hero_a:n", "Renamed")]);
    let old = w.install("Old names", &[(names, &old_copy)]);
    let skin = w.install("Skin", &[("models/x.vmdl_c", b"skin")]);
    let status = |w: &mut World, id: &str| {
        w.manager.mod_health().into_iter().find(|h| h.mod_id == id).unwrap()
    };

    let found = status(&mut w, &old.id);
    assert_eq!(found.status, HealthStatus::Fixable);
    assert_eq!(found.outdated_text[0].missing, 1);
    assert_eq!(status(&mut w, &skin.id).status, HealthStatus::Works);

    // Until the user decides, the mod goes into the game as it is.
    w.manager.deploy().unwrap();
    let addons = w.game.addons();
    assert_eq!(dir_entries(&addons).iter().filter(|n| n.ends_with("_dir.vpk")).count(), 2);

    w.manager.set_fix_choice(std::slice::from_ref(&old.id), FixChoice::Fix).unwrap();
    assert!(!w.manager.deploy_status().unwrap().in_sync, "the fix is pending");
    w.manager.deploy().unwrap();
    assert!(w.manager.deploy_status().unwrap().in_sync);
    assert_eq!(status(&mut w, &old.id).status, HealthStatus::Fixed);
    // The fix wins over every mod (pak01); the mods follow in load order and
    // the mod's own copy is untouched.
    assert_eq!(
        deployed_lines(&addons.join("pak01_dir.vpk"), names),
        pairs(&[("hero_a:n", "Renamed"), ("hero_new:n", "New")])
    );
    assert_eq!(deployed_lines(&addons.join("pak03_dir.vpk"), names), pairs(&[("hero_a:n", "Renamed")]));
    // Deploying again with nothing changed keeps the fix as it is.
    let before = fs::metadata(w.manager.paths.fixes_vpk()).unwrap().modified().unwrap();
    w.manager.deploy().unwrap();
    assert_eq!(fs::metadata(w.manager.paths.fixes_vpk()).unwrap().modified().unwrap(), before);

    // A game update adds a line: the fix is out of date and is built again.
    fs::write(&game_file, lang(&[("hero_a:n", "A"), ("hero_new:n", "New"), ("hero_newer:n", "Newer")])).unwrap();
    assert!(!w.manager.deploy_status().unwrap().in_sync);
    w.manager.deploy().unwrap();
    assert_eq!(
        deployed_lines(&addons.join("pak01_dir.vpk"), names),
        pairs(&[("hero_a:n", "Renamed"), ("hero_new:n", "New"), ("hero_newer:n", "Newer")])
    );

    // The choice survives a restart.
    w.reopen();
    assert_eq!(status(&mut w, &old.id).status, HealthStatus::Fixed);

    // "Use original files" takes the fix out of the game again.
    w.manager.set_fix_choice(std::slice::from_ref(&old.id), FixChoice::Original).unwrap();
    w.manager.deploy().unwrap();
    assert_eq!(status(&mut w, &old.id).status, HealthStatus::OriginalFiles);
    assert_eq!(dir_entries(&addons).iter().filter(|n| n.ends_with("_dir.vpk")).count(), 2);
    assert_eq!(deployed_lines(&addons.join("pak02_dir.vpk"), names), pairs(&[("hero_a:n", "Renamed")]));

    // Unknown ids change nothing; removing the mod forgets its choice.
    assert!(w.manager.set_fix_choice(&["nope".to_string()], FixChoice::Fix).is_err());
    w.manager.remove_mod(&old.id).unwrap();
    w.manager.deploy().unwrap();
    let saved = fs::read_to_string(w.manager.paths.fixes_file()).unwrap();
    assert!(!saved.contains(&old.id), "{saved}");
    assert!(!w.manager.paths.fixes_vpk().exists(), "no fix is needed, so its VPK is gone");
}

#[test]
fn fixing_automatically_needs_no_choice_but_respects_original_files() {
    use crate::health::{FixChoice, HealthStatus};
    let mut w = World::new();
    let items = "resource/localization/citadel_mods/citadel_mods_english.txt";
    let game_file = w.game.citadel().join(items);
    fs::create_dir_all(game_file.parent().unwrap()).unwrap();
    fs::write(&game_file, lang(&[("item", "Item"), ("item_new", "New")])).unwrap();
    let a = w.install("A", &[(items, &lang(&[("item", "Renamed by A")]))]);
    let settings = Settings { auto_fix_mods: true, ..w.manager.settings().clone() };
    w.manager.update_settings(settings).unwrap();

    assert_eq!(w.manager.mod_health()[0].status, HealthStatus::Fixed);
    w.manager.deploy().unwrap();
    let addons = w.game.addons();
    assert_eq!(deployed_lines(&addons.join("pak01_dir.vpk"), items).len(), 2);

    w.manager.set_fix_choice(std::slice::from_ref(&a.id), FixChoice::Original).unwrap();
    w.manager.deploy().unwrap();
    assert_eq!(w.manager.mod_health()[0].status, HealthStatus::OriginalFiles);
    assert_eq!(deployed_lines(&addons.join("pak01_dir.vpk"), items), pairs(&[("item", "Renamed by A")]));

    // A mod that is switched off gets no fix, and the fixes VPK goes away.
    w.manager.set_fix_choice(std::slice::from_ref(&a.id), FixChoice::Ask).unwrap();
    w.manager.set_enabled(&a.id, false).unwrap();
    w.manager.deploy().unwrap();
    assert!(!addons.exists() || dir_entries(&addons).iter().all(|n| !n.ends_with(".vpk")));
}

/// A hero model with nothing but its metadata text.
fn hero_model(metadata: &str) -> Vec<u8> {
    use crate::kv3::testing::{encode, T};
    use crate::resource::{Resource, ResourceBlock};
    let data = encode(&T::Obj(vec![
        ("m_name", T::S("models/heroes_staging/haze/haze.vmdl")),
        ("m_modelInfo", T::Obj(vec![("m_keyValueText", T::S(metadata))])),
    ]));
    Resource { header_version: 12, type_version: 1, blocks: vec![ResourceBlock { kind: *b"DATA", data }] }.to_bytes()
}

#[test]
fn a_skin_from_before_the_update_gets_its_footsteps_back() {
    use crate::health::{FixChoice, HealthStatus};
    let mut w = World::new();
    let path = "models/heroes_staging/haze/haze.vmdl_c";
    let old = "{\n\tCitadelTaggedSoundSettings_t = \n\t{\n\t\tm_taggedSounds = \n\t\t[\n\t\t\tresource:\"scripts/tagged_sounds/haze_anim_sounds.vdata\",\n\t\t]\n\t}\n}\n";
    let skin = w.install("Old Haze", &[(path, &hero_model(old))]);
    let current = w.install("New Haze", &[(path, &hero_model(&old.replace("Citadel", "")))]);
    let health = |w: &mut World, id: &str| w.manager.mod_health().into_iter().find(|h| h.mod_id == id).unwrap();

    let found = health(&mut w, &skin.id);
    assert_eq!(found.status, HealthStatus::Fixable);
    assert_eq!(found.outdated_models.len(), 1);
    assert!(found.outdated_models[0].footsteps && !found.outdated_models[0].camera);
    assert_eq!(health(&mut w, &current.id).status, HealthStatus::Works);

    // The newer skin is on top and wins the model: nothing to fix in the game.
    w.manager.set_fix_choice(std::slice::from_ref(&skin.id), FixChoice::Fix).unwrap();
    w.manager.deploy().unwrap();
    assert!(!w.manager.paths.fixes_vpk().exists());

    // With the old skin alone, its model is fixed in DCMM's own VPK.
    w.manager.set_enabled(&current.id, false).unwrap();
    w.manager.deploy().unwrap();
    let addons = w.game.addons();
    let fixed = crate::vpk::read_files(&addons.join("pak01_dir.vpk"), &[], |p| p == path, 1 << 20).unwrap();
    assert_eq!(fixed.len(), 1, "the fix is the first VPK");
    let report = crate::modelfix::check(&fixed[0].1).unwrap();
    assert!(!report.legacy_footsteps, "the block was renamed");
    assert_eq!(health(&mut w, &skin.id).status, HealthStatus::Fixed);
    // The mod's own file is unchanged.
    let original = crate::vpk::read_files(&addons.join("pak02_dir.vpk"), &[], |p| p == path, 1 << 20).unwrap();
    assert!(crate::modelfix::check(&original[0].1).unwrap().legacy_footsteps);
}

#[test]
fn a_copy_that_an_author_kept_beside_the_model_in_use_is_left_alone() {
    use crate::health::HealthStatus;
    let mut w = World::new();
    let (path, backup) = ("models/heroes_staging/haze/haze.vmdl_c", "models/heroes_staging/haze/haze_backup.vmdl_c");
    let old = hero_model("{\n\tCitadelTaggedSoundSettings_t = \n\t{\n\t\tm_taggedSounds = [ ]\n\t}\n}\n");
    let present = hero_model("{\n\tTaggedSoundSettings_t = \n\t{\n\t\tm_taggedSounds = [ ]\n\t}\n}\n");
    fs::write(w.game.citadel().join("pak01_dir.vpk"), crate::testutil::build_vpk(&[(path, &present)])).unwrap();
    let both = w.install("With a copy", &[(path, &present), (backup, &old)]);
    let used = w.install("The old one in use", &[(path, &old), (backup, &old)]);
    let alone = w.install("Only that", &[(backup, &old)]);
    let health = w.manager.mod_health();
    let of = |id: &str| health.iter().find(|h| h.mod_id == id).unwrap();
    assert_eq!(of(&both.id).status, HealthStatus::Works, "{:?}", of(&both.id));
    let models: Vec<&str> = of(&used.id).outdated_models.iter().map(|m| m.path.as_str()).collect();
    assert_eq!((of(&used.id).status, models), (HealthStatus::Fixable, vec![path]));
    // With none in use beside it, DCMM may just not know the place.
    assert_eq!(of(&alone.id).status, HealthStatus::Fixable);
}

#[test]
fn a_skin_that_nothing_moves_gets_the_games_animations() {
    use crate::health::{FixChoice, HealthStatus};
    use crate::revive::testing as hero;
    let mut w = World::new();
    let (path, skeleton) = ("models/heroes_staging/haze/haze.vmdl_c", format!("{}_c", hero::SKELETON));
    let pak = w.game.citadel().join("pak01_dir.vpk");
    let write = |files: &[(&str, &[u8])]| fs::write(&pak, crate::testutil::build_vpk(files)).unwrap();
    let (today, bones, graph) = (hero::today(), hero::skeleton(), format!("{}_c", hero::GRAPH));
    write(&[(path, &today), (&skeleton, &bones), (&graph, b"graph")]);
    let old = w.install("Old Haze", &[(path, &hero::yesterday())]);
    let other = w.install("Other hero", &[("models/heroes_wip/new/new.vmdl_c", &hero::yesterday())]);
    let health = |w: &mut World, id: &str| w.manager.mod_health().into_iter().find(|h| h.mod_id == id).unwrap();

    let found = health(&mut w, &old.id);
    assert_eq!(found.status, HealthStatus::Fixable);
    let model = &found.outdated_models[0];
    // With the animations comes all else it lacks, so nothing more is said.
    assert!(model.animations && model.misfit.is_none() && !model.footsteps && !model.camera, "{model:?}");
    // The game has no model there to take anything from.
    assert_eq!(health(&mut w, &other.id).status, HealthStatus::Works);

    w.manager.set_fix_choice(std::slice::from_ref(&old.id), FixChoice::Fix).unwrap();
    w.manager.deploy().unwrap();
    let deployed = |w: &World| crate::vpk::read_files(&w.game.addons().join("pak01_dir.vpk"), &[], |p| p == path, 1 << 20).unwrap().pop().unwrap().1;
    let fixed = deployed(&w);
    assert_eq!(crate::revive::moved_by(&fixed).unwrap(), [graph.clone(), skeleton.clone()]);
    assert_eq!(health(&mut w, &old.id).status, HealthStatus::Fixed);
    let in_sync = |w: &mut World| w.manager.deploy_status().unwrap().in_sync;
    assert!(in_sync(&mut w));

    // The game's model changes: the fix is made again, with its new parts.
    let mut points = hero::POINTS_TODAY.to_vec();
    points[1].2 = [0.0, 0.0, 99.0];
    write(&[(path, &hero::hero(&hero::BONES, true, hero::TODAY, &points)), (&skeleton, &bones), (&graph, b"graph")]);
    assert!(!in_sync(&mut w));
    w.manager.deploy().unwrap();
    assert!(deployed(&w) != fixed && in_sync(&mut w));

    // The game's hero has another body: no fix, and why.
    let body = [("torso", -1, [0.0; 3]), ("weapon", 0, [0.0; 3])];
    let points = [("aim", "torso", [0.0, 0.0, 60.0], hero::STRAIGHT)];
    write(&[(path, &hero::hero(&body, true, hero::TODAY, &points)), (&skeleton, &bones), (&graph, b"graph")]);
    let found = health(&mut w, &old.id);
    assert_eq!(found.status, HealthStatus::NeedsUpdate);
    assert_eq!(found.outdated_models[0].misfit.as_deref(), Some("its bones have other names than those of the game"));
    w.manager.deploy().unwrap();
    assert!(!w.manager.paths.fixes_vpk().exists());
}

#[test]
fn a_skin_for_a_heros_former_model_takes_the_place_of_the_present_one() {
    use crate::health::{FixChoice, HealthStatus};
    use crate::preview::testing::heroes;
    use crate::revive::testing as hero;
    let mut w = World::new();
    let (was, now) = ("models/heroes_staging/atlas_detective_v2/atlas_detective.vmdl_c", "models/heroes_wip/abrams/abrams.vmdl_c");
    let (skeleton, graph) = (format!("{}_c", hero::SKELETON), format!("{}_c", hero::GRAPH));
    let list = heroes("atlas", "models/heroes_wip/abrams/abrams.vmdl");
    // The former model and what moved it are still in the game.
    let (today, bones, former) = (hero::today(), hero::skeleton(), hero::yesterday());
    let pak = w.game.citadel().join("pak01_dir.vpk");
    let write = |list: &[u8], today: &[u8]| {
        let files: [(&str, &[u8]); 5] = [("scripts/heroes.vdata_c", list), (now, today), (was, &former), (&skeleton, &bones), (&graph, b"graph")];
        fs::write(&pak, crate::testutil::build_vpk(&files)).unwrap();
    };
    write(&list, &today);
    let old = w.install("Old Abrams", &[(was, &former), ("models/heroes_staging/atlas_detective_v2/coat.vmat_c", b"coat")]);
    let both = w.install("For both", &[(was, &former), (now, &today)]);
    let health = |w: &mut World, id: &str| w.manager.mod_health().into_iter().find(|h| h.mod_id == id).unwrap();

    let found = health(&mut w, &old.id);
    assert_eq!((found.status, found.outdated_models.len()), (HealthStatus::Fixable, 1));
    let model = &found.outdated_models[0];
    assert_eq!((model.path.as_str(), model.former.as_deref(), &model.misfit), (was, Some("Abrams"), &None));
    // One that has the present model as well needs nothing.
    assert_eq!(health(&mut w, &both.id).status, HealthStatus::Works);

    // Fixed, it is where the game looks, with the animations of the present one.
    w.manager.set_enabled(&both.id, false).unwrap();
    w.manager.set_fix_choice(std::slice::from_ref(&old.id), FixChoice::Fix).unwrap();
    w.manager.deploy().unwrap();
    let fixes = |w: &World| crate::vpk::read_files(&w.manager.paths.fixes_vpk(), &[], |_| true, 1 << 20).unwrap();
    let files = fixes(&w);
    assert_eq!(files.iter().map(|f| f.0.as_str()).collect::<Vec<_>>(), [now]);
    assert_eq!(crate::revive::moved_by(&files[0].1).unwrap(), [graph.clone(), skeleton.clone()]);
    assert_eq!(health(&mut w, &old.id).status, HealthStatus::Fixed);
    assert!(w.manager.deploy_status().unwrap().in_sync && w.manager.conflicts().unwrap().is_empty());

    // Another skin for the present model: the one higher in the order shows.
    w.manager.set_enabled(&both.id, true).unwrap();
    let order = |w: &mut World, first: &str, second: &str| {
        w.manager.reorder(&[first.to_string(), second.to_string()]).unwrap();
        w.manager.deploy().unwrap();
        let found = w.manager.conflicts().unwrap();
        assert_eq!((found.len(), found[0].winner.as_str(), found[0].files), (1, first, 1), "{found:?}");
        found[0].examples.clone()
    };
    assert_eq!(order(&mut w, &old.id, &both.id), [now]);
    assert_eq!(fixes(&w)[0].0, now);
    assert_eq!(order(&mut w, &both.id, &old.id), [now]);
    assert!(!w.manager.paths.fixes_vpk().exists());

    // A crash report that names the present model points at the skin put there.
    w.manager.set_enabled(&both.id, false).unwrap();
    w.manager.deploy().unwrap();
    let setup = w.manager.setup().unwrap();
    let dump = w.dir.path().join("deadlock_2026_1224_041211_0_crash.mdmp");
    fs::write(&dump, format!("MDMP\x01\x02\0\0error loading {now}\0")).unwrap();
    assert_eq!(w.manager.crash_suspects(&setup, &dump).iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), [old.id.as_str()]);

    // The hero has its former model again, or the new body is another one.
    write(&heroes("atlas", was.trim_end_matches("_c")), &today);
    assert!(health(&mut w, &old.id).outdated_models.iter().all(|m| m.former.is_none()));
    let body = [("torso", -1, [0.0; 3]), ("weapon", 0, [0.0; 3])];
    write(&list, &hero::hero(&body, true, hero::TODAY, &[("aim", "torso", [0.0, 0.0, 60.0], hero::STRAIGHT)]));
    let found = health(&mut w, &old.id);
    assert_eq!((found.status, found.outdated_models[0].former.as_deref()), (HealthStatus::NeedsUpdate, Some("Abrams")));
    assert_eq!(found.outdated_models[0].misfit.as_deref(), Some("its bones have other names than those of the game"));
    // Nor is there a fix when the present model cannot be read.
    write(&list, b"broken");
    assert!(health(&mut w, &old.id).outdated_models[0].misfit.as_deref().unwrap().contains("could not be read"));
}

#[test]
fn an_old_copy_of_a_skeleton_makes_way_for_the_games_own() {
    use crate::anim::testing::{clip, skeleton as bones_file};
    use crate::health::{FixChoice, HealthStatus, OutdatedSkeleton};
    use crate::revive::testing as hero;
    let mut w = World::new();
    let (path, skeleton, graph) = ("models/heroes_staging/haze/haze.vmdl_c", format!("{}_c", hero::SKELETON), format!("{}_c", hero::GRAPH));
    let (today, bones) = (hero::today(), hero::skeleton());
    fs::write(w.game.citadel().join("pak01_dir.vpk"), crate::testutil::build_vpk(&[(path, &today), (&skeleton, &bones), (&graph, b"graph")])).unwrap();

    // When the skin was made, the head hung on the first bone, and there was no bone for the weapon.
    let mut then = hero::BONES;
    then[2] = ("head", 0, [0.0, 0.0, 70.0]);
    let (skin, old) = (hero::hero(&then, true, hero::TODAY, &hero::POINTS_TODAY), bones_file(&then));
    let bent = w.install("Bent", &[(path, &skin), (&skeleton, &old)]);
    // The same skin without the skeleton: other bones may be what its author wanted.
    let alone = w.install("Alone", &[(path, &skin)]);
    let same = w.install("Same", &[(path, &today), (&skeleton, &bones)]);
    // Two animations of its own, for two bones each: with an old copy, without one, and for a skeleton only the mod has.
    let two = bones_file(&[("root_motion", -1, [0.0; 3]), ("pelvis", 0, [0.0, 0.0, 40.0])]);
    let dance = "models/heroes_staging/haze/clips/dance.vnmclip_c";
    let dances = w.install("Dances", &[(&skeleton, &two), (dance, &clip(hero::SKELETON, false))]);
    let dances_alone = w.install("Dances alone", &[(dance, &clip(hero::SKELETON, false)), ("models/heroes_staging/haze/clips/wave.vnmclip_c", &clip("Models/Heroes_Staging/Haze/haze.vnmskel", true))]);
    let puppet = w.install("Puppet", &[("models/puppet/puppet.vnmskel_c", &two), ("models/puppet/dance.vnmclip_c", &clip("models/puppet/puppet.vnmskel", false))]);

    let health = |w: &mut World, id: &str| w.manager.mod_health().into_iter().find(|h| h.mod_id == id).unwrap();
    for id in [&alone.id, &same.id, &puppet.id] {
        assert_eq!(health(&mut w, id).status, HealthStatus::Works, "{id}");
    }
    let found = health(&mut w, &bent.id);
    assert_eq!(found.status, HealthStatus::Fixable);
    let outdated = |copy: bool, lacks: usize, stuck: usize, own: &[&str]| OutdatedSkeleton { path: skeleton.clone(), copy, lacks, clips: own.len(), stuck, own: own.iter().map(|p| (0, p.to_string())).collect() };
    assert_eq!(found.outdated_skeletons, [outdated(true, 1, 0, &[])]);
    assert!(found.outdated_models.len() == 1 && found.outdated_models[0].bones && !found.outdated_models[0].animations, "{found:?}");
    // Only with the old copy it is known which bones the animations are for.
    let wave = "models/heroes_staging/haze/clips/wave.vnmclip_c";
    for (id, status, want) in [(&dances.id, HealthStatus::Fixable, outdated(true, 4, 0, &[dance])), (&dances_alone.id, HealthStatus::NeedsUpdate, outdated(false, 0, 2, &[dance, wave]))] {
        let found = health(&mut w, id);
        assert_eq!((found.status, &found.outdated_skeletons[..]), (status, &[want][..]));
    }

    // Fixed, the game reads its own skeleton, and the skin's bones hang where that says.
    for id in [&alone.id, &same.id, &dances.id, &dances_alone.id] {
        w.manager.set_enabled(id, false).unwrap();
    }
    w.manager.set_fix_choice(&[bent.id.clone(), dances.id.clone()], FixChoice::Fix).unwrap();
    w.manager.deploy().unwrap();
    let fixes = crate::vpk::read_files(&w.manager.paths.fixes_vpk(), &[], |_| true, 1 << 20).unwrap();
    let file = |name: &str| &fixes.iter().find(|f| f.0 == name).unwrap_or_else(|| panic!("no {name}")).1;
    assert_eq!((fixes.len(), file(&skeleton)), (2, &bones));
    let made = crate::mesh::bones_of(file(path)).unwrap();
    let head = made.iter().find(|b| b.name == "head").unwrap();
    assert_eq!((made[head.on.unwrap()].name.as_str(), head.rest.place), ("pelvis", [0.0, 0.0, 30.0]));
    assert_eq!(health(&mut w, &bent.id).status, HealthStatus::Fixed);
    assert!(w.manager.deploy_status().unwrap().in_sync);

    // The copy of the mod higher in the order is the one that counts.
    w.manager.set_enabled(&dances.id, true).unwrap();
    w.manager.reorder(&[dances.id.clone(), bent.id.clone()]).unwrap();
    w.manager.deploy().unwrap();
    let left = crate::vpk::read_files(&w.manager.paths.fixes_vpk(), &[], |_| true, 1 << 20).unwrap();
    let names: std::collections::BTreeSet<&str> = left.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(names, [path, &skeleton, dance].into());
    // Its animation goes along: a track for each of the game's bones, which are one more than the model's.
    let carried = crate::anim::clip(&left.iter().find(|f| f.0 == dance).unwrap().1).unwrap();
    assert_eq!((carried.bones(), carried.frames), (hero::BONES.len() + 1, 2));
}

#[test]
fn files_a_mod_needs_are_looked_for() {
    use crate::health::HealthStatus;
    use crate::preview::testing::file;
    let mut w = World::new();
    let pak = w.game.citadel().join("pak01_dir.vpk");
    let effect = file(&["dev/gone.vtex"], vec![]);
    let model = file(&["m/skin.vmat", "materials/steel.vmat", "materials/default/white.vtex", "materials/gone.vmat", "particles/spark.vpcf"], vec![]);
    fs::write(&pak, crate::testutil::build_vpk(&[("materials/steel.vmat_c", b"steel"), ("particles/old.vpcf_c", &effect)])).unwrap();
    let skin = w.install("Skin", &[("models/props/chair.vmdl_c", &model), ("m/skin.vmat_c", b"skin"), ("particles/old.vpcf_c", &effect)]);
    let base = w.install("Base", &[("particles/spark.vpcf_c", b"spark")]);
    let health = |w: &mut World| w.manager.mod_health().into_iter().find(|h| h.mod_id == skin.id).unwrap();
    let lost = |w: &mut World| health(w).lost_files.into_iter().map(|f| (f.path, f.held_by)).collect::<Vec<_>>();
    // What the engine itself brings is not known without its archive.
    assert_eq!(health(&mut w).status, HealthStatus::Works);

    let core = w.game.citadel().parent().unwrap().join("core");
    fs::create_dir_all(&core).unwrap();
    fs::write(core.join("pak01_dir.vpk"), crate::testutil::build_vpk(&[("materials/default/white.vtex_c", b"white")])).unwrap();
    w.reopen();
    // The other mod is on. That the effect names a file that is gone is the same in the game.
    let gone = ("materials/gone.vmat_c".to_string(), None);
    assert_eq!(lost(&mut w), std::slice::from_ref(&gone));
    let found = health(&mut w);
    assert_eq!((found.status, found.lost_files[0].by.as_str()), (HealthStatus::NeedsUpdate, "models/props/chair.vmdl_c"));
    w.manager.set_enabled(&base.id, false).unwrap();
    assert_eq!(lost(&mut w), [gone.clone(), ("particles/spark.vpcf_c".into(), Some(base.id.clone()))]);
    // An update of the game takes another file out.
    fs::write(&pak, crate::testutil::build_vpk(&[("particles/old.vpcf_c", &effect)])).unwrap();
    assert_eq!(lost(&mut w).len(), 3);
}

#[test]
fn what_was_found_out_about_mods_is_kept_for_the_next_start() {
    use crate::health::HealthStatus;
    use crate::revive::testing as hero;
    let mut w = World::new();
    let (path, skeleton) = ("models/heroes_staging/haze/haze.vmdl_c", format!("{}_c", hero::SKELETON));
    let pak = w.game.citadel().join("pak01_dir.vpk");
    fs::write(&pak, crate::testutil::build_vpk(&[(path, &hero::today()), (&skeleton, &hero::skeleton()), (&format!("{}_c", hero::GRAPH), b"graph")])).unwrap();
    let skin = w.install("Skin", &[(path, &hero::today())]);
    let status = |w: &mut World| w.manager.mod_health()[0].status;
    assert_eq!(status(&mut w), HealthStatus::Works);

    // Whatever is written there counts at the next start, without another look at the mod.
    let kept = w.manager.paths.health_file();
    let change = |from: &str, to: &str| {
        let text = fs::read_to_string(&kept).unwrap();
        assert!(text.contains(from), "{from} is not in {text}");
        fs::write(&kept, text.replace(from, to)).unwrap();
    };
    change("\"legacy_footsteps\":false", "\"legacy_footsteps\":true");
    w.reopen();
    assert_eq!(status(&mut w), HealthStatus::Fixable);
    // Not when it was found by other rules, when the file is broken, or when the game is another one.
    change(&format!("\"rules\":{}", crate::health::RULES_VERSION), "\"rules\":1");
    w.reopen();
    assert_eq!(status(&mut w), HealthStatus::Works);
    change("\"legacy_footsteps\":false", "\"legacy_footsteps\":true");
    fs::write(&pak, crate::testutil::build_vpk(&[(path, &hero::today()), (&skeleton, &hero::skeleton()), (&format!("{}_c", hero::GRAPH), b"another graph")])).unwrap();
    w.reopen();
    assert_eq!(status(&mut w), HealthStatus::Works);
    fs::write(&kept, "{ broken").unwrap();
    w.reopen();
    assert_eq!(status(&mut w), HealthStatus::Works);
    // Of a mod that is gone nothing is kept.
    assert!(fs::read_to_string(&kept).unwrap().contains(&skin.id));
    w.manager.remove_mod(&skin.id).unwrap();
    w.install("Other", &[(path, &hero::yesterday())]);
    w.manager.mod_health();
    assert!(!fs::read_to_string(&kept).unwrap().contains(&skin.id));
}

#[test]
fn builds_of_a_mod_in_the_making_take_its_place_in_the_library() {
    let mut w = World::new();
    assert!(w.manager.settings().backup_before_update);
    let build = |text: &str| {
        let path = w.dir.path().join("work").join("my_skin_dir.vpk");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, crate::testutil::build_vpk(&[("models/heroes_staging/haze/haze.vmdl_c", text.as_bytes())])).unwrap();
        ("my_skin_dir.vpk".to_string(), path)
    };
    let origin = Path::new("C:/tools/addons/my_skin");
    let first = build("one");
    let made = w.manager.take_build(None, " My skin ", &first, origin).unwrap();
    assert_eq!((made.name.as_str(), made.hero.as_deref(), &made.source), ("My skin", Some("Haze"), &ModSource::Local { original_path: "C:/tools/addons/my_skin".into() }));
    assert_eq!(w.active_order(), [("My skin".to_string(), true)]);
    w.manager.patch_mod(&made.id, ModPatch { name: Some("Winter Haze".into()), ..ModPatch::default() }).unwrap();
    w.manager.set_enabled(&made.id, false).unwrap();

    // The next one: its name and being off stay, and nothing is kept of the last one.
    let next = build("two, longer");
    let made = w.manager.take_build(Some(&made.id), "", &next, origin).unwrap();
    assert_eq!((made.name.as_str(), w.manager.mods().len()), ("Winter Haze", 1));
    assert_eq!(w.active_order(), [("Winter Haze".to_string(), false)]);
    let file = w.manager.paths.mod_dir(&made.id).join(&made.units[0].file);
    let files = crate::vpk::read_files(&file, &[], |_| true, 1 << 20).unwrap();
    assert_eq!(files[0].1, b"two, longer");
    assert!(w.manager.list_mod_backups().is_empty(), "a build is no version to go back to");

    // A broken one leaves the last one in place; a mod of GameBanana gets no builds.
    fs::write(&next.1, b"not a VPK").unwrap();
    assert!(w.manager.take_build(Some(&made.id), "", &next, origin).is_err());
    assert_eq!(crate::vpk::read_files(&file, &[], |_| true, 1 << 20).unwrap()[0].1, b"two, longer");
    let zip = w.zip_with("theirs", &[("models/x.vmdl_c", b"x")]);
    let theirs = w.manager.install(&zip, ModMeta { source: Some(gb_source(5, 50, "theirs.zip", 1)), ..ModMeta::default() }, None).unwrap();
    assert!(w.manager.can_take_builds(&theirs.id).unwrap_err().to_string().contains("comes from GameBanana") && w.manager.can_take_builds(&made.id).is_ok());
}

#[test]
fn a_skin_may_bring_its_own_animations() {
    use crate::health::HealthStatus;
    use crate::revive::testing as hero;
    let mut w = World::new();
    let (path, skeleton, graph) = ("models/heroes_staging/haze/haze.vmdl_c", format!("{}_c", hero::SKELETON), format!("{}_c", hero::GRAPH));
    // The game moves the hero by other files than the skin names.
    let elsewhere = hero::today();
    fs::write(w.game.citadel().join("pak01_dir.vpk"), crate::testutil::build_vpk(&[(path, &elsewhere), (&skeleton, &hero::skeleton())])).unwrap();
    let whole = w.install("With its own", &[(path, &hero::today()), (&graph, b"graph")]);
    let without = w.install("Without", &[(path, &hero::today())]);
    let health = |w: &mut World, id: &str| w.manager.mod_health().into_iter().find(|h| h.mod_id == id).unwrap();
    assert_eq!(health(&mut w, &whole.id).status, HealthStatus::Works);
    let found = health(&mut w, &without.id);
    assert!(found.status == HealthStatus::Fixable && found.outdated_models[0].animations, "{found:?}");
}

#[test]
fn the_setup_of_a_session_names_the_mods_and_what_a_crash_report_points_at() {
    let mut w = World::new();
    let haze = w.install("haze", &[("models/heroes_staging/haze/haze.vmdl_c", b"h")]);
    let sky = w.install("sky", &[("materials/sky.vmat_c", b"s")]);
    let off = w.install("off", &[("models/heroes_staging/haze/haze.vmdl_c", b"o")]);
    w.manager.set_enabled(&off.id, false).unwrap();
    w.manager.enable_mods().unwrap();
    w.manager.deploy().unwrap();
    fs::write(w.game.addons().join("pak77_dir.vpk"), b"not ours").unwrap();
    fs::create_dir_all(w.game.cfg_dir()).unwrap();
    fs::write(w.game.autoexec(), "fps_max 240").unwrap();

    let before = w.manager.setup().unwrap();
    assert!(before.modded);
    let mut names: Vec<&str> = before.mods.iter().map(|m| m.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["haze", "sky"], "a mod that is off is not part of it");
    assert_eq!(before.others.len(), 1);
    assert!(before.others[0].starts_with("pak77_dir.vpk ("));
    assert_eq!(w.manager.setup().unwrap(), before, "nothing changed");

    // The crash report names a file of one of the mods that were on.
    let dump = w.dir.path().join("deadlock_2026_1223_041211_0_crash.mdmp");
    fs::write(&dump, b"MDMP\x01\x02\0\0error loading models/heroes_staging/haze/haze.vmdl_c\0\xff").unwrap();
    let suspects = w.manager.crash_suspects(&before, &dump);
    assert_eq!(suspects.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), [haze.id.as_str()]);
    assert!(w.manager.crash_suspects(&before, &w.dir.path().join("none.mdmp")).is_empty());

    // Another mod, another autoexec.cfg.
    fs::write(w.game.autoexec(), "fps_max 60").unwrap();
    w.manager.set_enabled(&off.id, true).unwrap();
    w.manager.set_enabled(&sky.id, false).unwrap();
    let after = w.manager.setup().unwrap();
    let changes = crate::sessions::changes(&before, &after);
    assert_eq!(changes.len(), 2, "{changes:?}");
    assert!(matches!(&changes[0], crate::sessions::Change::ModsAdded { mods } if mods[0].id == off.id));
    assert_eq!(changes[1], crate::sessions::Change::Autoexec);
    w.manager.disable_mods().unwrap();
    assert!(!w.manager.setup().unwrap().modded);
}

#[test]
fn a_broken_mod_is_found_and_everything_else_comes_back() {
    let mut w = World::new();
    let ids: Vec<String> = ["a", "b", "c", "d", "e"].iter().map(|n| w.install(n, &[(&format!("materials/{n}.vmat_c"), b"x")]).id).collect();
    w.manager.set_enabled(&ids[4], false).unwrap();
    let on = |w: &World| -> Vec<bool> { ids.iter().map(|id| w.manager.profiles().active().is_enabled(id)).collect() };
    let before = on(&w);
    let order: Vec<String> = w.manager.profiles().active().entries.iter().map(|e| e.mod_id.clone()).collect();

    // "e" is off and cannot be searched; "d" is left out and stays on.
    assert!(w.manager.start_search(&[ids[4].clone()]).is_err());
    w.manager.start_search(&[ids[2].clone(), ids[4].clone(), ids[0].clone(), ids[1].clone()]).unwrap();
    let view = w.manager.search().unwrap();
    assert_eq!((view.mods.len(), view.answers, view.on.len(), view.culprits), (3, 0, 0, None));
    assert_eq!(on(&w), [false, false, false, true, false], "the first round is without all of them");
    // Nothing that would confuse the search is possible meanwhile.
    assert!(w.manager.start_search(&ids).is_err());
    assert!(w.manager.remove_mod(&ids[1]).is_err());
    let other = w.manager.create_profile("Other", None).unwrap();
    assert!(w.manager.set_active_profile(&other).is_err());

    // It goes on after a restart. The problem is mod "b".
    assert!(w.manager.answer_search(false).unwrap());
    w.reopen();
    let broken = |w: &World| w.manager.profiles().active().is_enabled(&ids[1]);
    // Switched by hand: the round is set up again and the answer not counted.
    let set_up = on(&w);
    w.manager.set_enabled(&ids[0], !set_up[0]).unwrap();
    assert!(!w.manager.answer_search(true).unwrap());
    assert_eq!((on(&w), w.manager.search().unwrap().answers), (set_up, 1));
    for _ in 0..10 {
        if w.manager.search().unwrap().culprits.is_some() {
            break;
        }
        let answer = broken(&w);
        // Taking an answer back sets the same round up again.
        let round = on(&w);
        w.manager.answer_search(!answer).unwrap();
        w.manager.undo_search().unwrap();
        assert_eq!(on(&w), round);
        assert!(w.manager.answer_search(answer).unwrap());
    }
    let culprits = w.manager.search().unwrap().culprits.unwrap();
    assert_eq!(culprits.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), ["b"]);
    assert!(w.manager.answer_search(true).is_err(), "the search is over");

    // Everything comes back, without the culprit; the order was never touched.
    w.manager.end_search(true).unwrap();
    assert_eq!(on(&w), [true, false, true, true, false]);
    assert!(w.manager.search().is_none() && w.manager.end_search(false).is_err());
    assert_eq!(w.manager.profiles().active().entries.iter().map(|e| e.mod_id.clone()).collect::<Vec<_>>(), order);
    w.manager.set_enabled(&ids[1], true).unwrap();
    assert_eq!(on(&w), before);
    w.reopen();
    assert!(w.manager.search().is_none(), "nothing is left of it");

    // Stopped early: as it was.
    w.manager.start_search(&ids).unwrap();
    w.manager.end_search(false).unwrap();
    assert_eq!(on(&w), before);
    // A problem without the mods.
    w.manager.start_search(&ids).unwrap();
    w.manager.answer_search(true).unwrap();
    assert_eq!(w.manager.search().unwrap().culprits, Some(vec![]));
    w.manager.end_search(true).unwrap();
    assert_eq!(on(&w), before);
}

#[test]
fn mods_from_before_are_looked_at_again() {
    let mut world = World::new();
    let coat = world.install("Coat", &[("models/heroes_wip/abrams/abrams.vmdl_c", b"model"), ("panorama/images/a.vtex_c", b"1"), ("panorama/images/b.vtex_c", b"2")]);
    let hud = world.install("Clean HUD", &[("panorama/layout/hud.vxml_c", b"layout")]);
    let mine = world.install("Mine", &[("models/heroes_wip/ivy/ivy.vmdl_c", b"model")]);
    assert_eq!((coat.hero.as_deref(), coat.kind), (Some("Abrams"), ModKind::Skin));
    assert_eq!((hud.hero.as_deref(), hud.kind), (None, ModKind::Hud));
    // As an older DCMM saved them; for the last one the player chose no hero.
    let path = world.dir.path().join("data/library.json");
    let mut saved: Vec<serde_json::Value> = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    for m in &mut saved {
        let id = m["id"].as_str().unwrap().to_string();
        m["hero"] = serde_json::Value::Null;
        if id == coat.id {
            m["kind"] = "hud".into();
        }
        m["heroEdited"] = (id == mine.id).into();
    }
    fs::write(&path, serde_json::to_string(&saved).unwrap()).unwrap();
    for _ in 0..2 {
        world.reopen();
        let find = |id: &str| world.manager.mods().iter().find(|m| m.id == id).cloned().unwrap();
        assert_eq!((find(&coat.id).hero.as_deref(), find(&coat.id).kind), (Some("Abrams"), ModKind::Skin));
        assert_eq!((find(&hud.id).hero.as_deref(), find(&hud.id).kind), (None, ModKind::Hud));
        assert_eq!(find(&mine.id).hero, None, "chosen by the player");
    }
}

#[test]
fn a_vpk_gives_its_name_without_the_ending_for_its_parts() {
    let mut world = World::new();
    let path = world.downloads().join("neon_haze_dir.vpk");
    fs::write(&path, build_vpk(&[("models/heroes_staging/haze/haze.vmdl_c", b"model")])).unwrap();
    let added = world.manager.install(&path, ModMeta::default(), None).unwrap();
    assert_eq!(added.name, "neon_haze");
}

#[test]
fn the_live_view_is_made_of_the_top_bar_in_use() {
    use crate::layouts::{parts, testing::layout};
    use crate::live;
    let mut w = World::new();
    let pak = w.game.citadel().join("pak01_dir.vpk");
    fs::write(&pak, build_vpk(&[(live::LAYOUT, &layout(&["OfTheGame"], &[])), ("readme.txt", b"x")])).unwrap();
    w.install("plain", &[("a/a.txt", b"PLAIN")]);
    let set = |w: &mut World, live_view: bool| {
        let settings = Settings { live_view, ..w.manager.settings().clone() };
        w.manager.update_settings(settings).unwrap();
    };
    /// The parts of the bar in the first VPK of the game folder, with how many VPKs there are.
    fn bar(w: &mut World) -> (usize, Vec<String>, bool) {
        assert!(!w.manager.deploy_status().unwrap().in_sync, "there is something to apply");
        w.manager.deploy().unwrap();
        assert!(w.manager.deploy_status().unwrap().in_sync);
        let first = w.game.addons().join("pak01_dir.vpk");
        let found = crate::preview::Sources { archives: vec![crate::preview::Archive::at(first)] };
        let bar = found.one(live::LAYOUT).map(|bytes| parts(&bytes).unwrap().into_iter().collect()).unwrap_or_default();
        (dir_entries(&w.game.addons()).iter().filter(|n| n.ends_with(".vpk")).count(), bar, found.one(live::SCRIPT_FILE).is_some())
    }
    set(&mut w, true);
    assert_eq!(bar(&mut w), (2, vec!["OfTheGame".to_string()], true));
    assert!(w.manager.conflicts().unwrap().is_empty(), "it is no mod that could be in another's way");

    // A HUD mod with a bar of its own: that is what is seen in the game.
    let hud = w.install("hud", &[(live::LAYOUT, &layout(&["OfTheMod"], &[]))]);
    assert_eq!(bar(&mut w), (3, vec!["OfTheMod".to_string()], true));
    w.manager.set_enabled(&hud.id, false).unwrap();
    assert_eq!(bar(&mut w).1, ["OfTheGame"]);
    // The game was updated.
    fs::write(&pak, build_vpk(&[(live::LAYOUT, &layout(&["OfTheGame", "New"], &[])), ("readme.txt", b"xyz")])).unwrap();
    assert_eq!(bar(&mut w).1, ["New", "OfTheGame"]);
    assert_eq!(dir_entries(&w.dir.path().join("data").join("live")).len(), 1, "only the present one is kept");
    set(&mut w, false);
    assert_eq!(bar(&mut w), (1, vec![], false));
    assert!(dir_entries(&w.dir.path().join("data").join("live")).is_empty());

    // Without the bar the mods still get into the game.
    fs::write(&pak, build_vpk(&[("readme.txt", b"1")])).unwrap();
    set(&mut w, true);
    w.manager.deploy().unwrap();
    assert_eq!(w.deployed(), pairs(&[("pak01_dir.vpk", "PLAIN")]));
}

#[test]
fn an_installed_mod_can_be_nsfw_by_its_name() {
    let mut w = World::new();
    let plain = w.install("Noir Haze", &[("a.txt", b"a")]);
    let named = w.install("Nude Haze (18+)", &[("b.txt", b"b")]);
    let zip = w.zip_with("Lewd Lash", &[("c.txt", b"c")]);
    let marked = w.manager.install(&zip, ModMeta { name: "Lewd Lash".into(), nsfw: true, ..ModMeta::default() }, None).unwrap();
    assert!(!plain.nsfw && !named.nsfw && marked.nsfw);
    assert_eq!(w.manager.nsfw_by_name(), vec![named.id.clone()], "the marked one needs no name for it");
    // Somebody who names a mod anew says so as well.
    w.manager.patch_mod(&plain.id, ModPatch { name: Some("Noir Haze NSFW".into()), ..ModPatch::default() }).unwrap();
    w.manager.patch_mod(&named.id, ModPatch { name: Some("Haze".into()), ..ModPatch::default() }).unwrap();
    assert_eq!(w.manager.nsfw_by_name(), vec![plain.id]);
}

#[test]
fn marks_from_a_page_reach_mods_that_were_installed_without_one() {
    let mut w = World::new();
    let a = w.install("One", &[("a.txt", b"a")]);
    let b = w.install("Two", &[("b.txt", b"b")]);
    assert_eq!(w.manager.mark_nsfw(&[a.id.clone(), "gone".into()]).unwrap(), 1);
    assert_eq!(w.manager.mark_nsfw(std::slice::from_ref(&a.id)).unwrap(), 0, "nothing new");
    w.reopen();
    assert!(w.manager.get_mod(&a.id).unwrap().nsfw && !w.manager.get_mod(&b.id).unwrap().nsfw, "it is kept");
}
