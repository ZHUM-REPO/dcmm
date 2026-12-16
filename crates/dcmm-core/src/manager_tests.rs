//! End-to-end scenarios for the library: install -> enable -> order -> deploy,
//! against a fake Deadlock install in a temp folder.

use crate::deploy::MANIFEST_NAME;
use crate::manager::{Manager, ModPatch};
use crate::model::{InstalledMod, ModKind, ModMeta, ModSource, Settings};
use crate::testutil::{build_vpk, build_vpk_with, fake_game, write_zip};
use crate::GamePaths;
use std::fs;
use std::path::{Path, PathBuf};

struct World {
    dir: tempfile::TempDir,
    game: GamePaths,
    manager: Manager,
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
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

    // A different file of the same submission is a separate mod.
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
    assert_eq!(other.id, "gb-500-222");
    assert_eq!(w.manager.mods().len(), 2);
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
    assert_eq!(updated.source.file_id(), Some(333));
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
    assert_eq!(restored.source.file_id(), Some(111));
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

    w.manager.rename_profile(&ranked, "Comp").unwrap();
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
    assert!(!addons.join("pak05_dir.vpk").exists(), "original was taken over");
    w.manager.deploy().unwrap();
    assert_eq!(
        w.deployed(),
        pairs(&[("pak01_dir.vpk", "manual"), ("pak02_dir.vpk", "AAA")])
    );
    assert!(w.manager.deploy_status().unwrap().unmanaged.is_empty());
    assert!(w.manager.import_unmanaged(&["pak01_dir.vpk".to_string()]).is_err(), "managed file");
    assert!(w.manager.import_unmanaged(&["../x.vpk".to_string()]).is_err());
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

    // Someone deletes a mod's folder behind our back.
    fs::remove_dir_all(w.manager.paths().mod_dir(&b.id)).unwrap();
    w.reopen();
    assert_eq!(w.manager.mods().len(), 1);
    assert!(w.manager.profiles().active().position(&b.id).is_none());
    assert!(w.manager.profiles().get(&ranked).unwrap().position(&b.id).is_none());
    w.manager.deploy().unwrap();
    assert!(w.deployed().is_empty(), "A is disabled, B is gone");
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
        fs::read_dir(w.game.addons()).unwrap().next().is_none(),
        "no VPK and no manifest are left in the addons folder"
    );
    w.manager.disable_mods().unwrap();

    assert_eq!(game_tree(&w.game), stock, "same files, same bytes as before DCMM was used");
}
