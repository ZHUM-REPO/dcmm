use super::*;

const MINE: &str = "\"video.cfg\"\r\n{\r\n\t\"Version\"\t\t\"20\"\r\n\t\"VendorID\"\t\t\"4318\"\r\n\t\"setting.defaultres\"\t\t\"2560\"\r\n\t\"setting.r_citadel_shadow_quality\"\t\t\"3\"\r\n\t\"setting.mat_viewportscale\"\t\t\"1.000000\"\r\n\t\"setting.r_post_bloom\"\t\t\"true\"\r\n\t\"setting.useadvanced\"\t\t\"0\"\r\n}\r\n";

fn set(name: &str, value: &str) -> Setting {
    Setting { name: name.into(), value: value.into(), more: Vec::new() }
}

/// A `video.txt` in a folder of its own, and a keeper with its data next to it.
struct Desk {
    dir: tempfile::TempDir,
    file: PathBuf,
    keeper: Keeper,
}

impl Desk {
    fn new(text: &str) -> Desk {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("video.txt");
        fs::write(&file, text).unwrap();
        let keeper = Keeper { record: dir.path().join("video.json"), copies: dir.path().join("copies") };
        Desk { dir, file, keeper }
    }
    fn text(&self) -> String {
        fs::read_to_string(&self.file).unwrap()
    }
    fn value(&self, name: &str) -> Option<String> {
        value_of(&settings(&self.text()), name).map(str::to_string)
    }
    fn sync(&self, wanted: &[Setting]) -> bool {
        self.keeper.sync(Some(&self.file), wanted).unwrap()
    }
    fn view(&self, wanted: &[Setting]) -> VideoView {
        self.keeper.view(Some(&self.file), wanted)
    }
    /// What the game does when a setting is changed in its menu.
    fn in_game(&self, name: &str, value: &str) {
        fs::write(&self.file, edit(&self.text(), &[(name.into(), Some(value.into()))]).unwrap()).unwrap();
    }
}

#[test]
fn shared_files_are_read_in_every_form() {
    let whole = take(MINE);
    assert_eq!(whole.settings, [set("r_citadel_shadow_quality", "3"), set("mat_viewportscale", "1.000000"), set("r_post_bloom", "true")]);
    assert_eq!((whole.of_the_pc, whole.rest.as_str()), (vec!["defaultres 2560".to_string(), "useadvanced 0".to_string()], ""));
    // Without its first lines, with only the bracket at the end.
    let part = take("\t\"setting.fps_max\"\t\t\"0\"\n\t\"SETTING.r_shadows\" \"1\"\n\t\"setting.R_Shadows\" \"0\" // off\n}\n");
    assert_eq!((part.settings, part.rest.as_str()), (vec![set("fps_max", "0"), set("R_Shadows", "0")], ""));
    // Below a config for gameinfo.gi, whose brackets stay.
    let both = take("ConVars\n{\n\"fps_max\" \"240\"\n}\n\"video.cfg\" {\n\"setting.r_shadows\" \"0\"\n}\n// the end\n");
    assert_eq!((both.settings, both.rest.as_str()), (vec![set("r_shadows", "0")], "ConVars\n{\n\"fps_max\" \"240\"\n}\n// the end\n"));
    // A text without any is left as it is; a value that cannot be written is not taken.
    assert_eq!(take("fps_max 240\n}").rest, "fps_max 240\n}");
    assert_eq!(take("setting.x\\y 1\nsetting. 2\nsetting.ok a\\b\nsetting.é 1").settings, []);
    // What is exported reads back.
    let list = [set("r_shadows", "0"), set("mat_viewportscale", "0.6")];
    assert_eq!(take(&export(list.iter())).settings, list);
    assert_eq!(export([].iter()), "");
}

#[test]
fn values_mean_the_same_however_they_are_written() {
    assert!(same("0.5", "0.500000") && same("1", "true") && same("FALSE", "0") && same(" 3 ", "3") && same("auto", "Auto"));
    assert!(!same("0.5", "0.51") && !same("", "0") && !same("low", "high"));
}

#[test]
fn settings_go_in_and_the_file_comes_back_as_it_was() {
    let d = Desk::new(MINE);
    let wanted = [set("r_citadel_shadow_quality", "0"), set("r_post_bloom", "1"), set("r_texture_stream_mip_bias", "4")];
    assert!(d.view(&wanted).waiting && d.view(&wanted).file && d.view(&wanted).saved_at.is_none());
    assert!(d.sync(&wanted));
    let want = MINE.replace("quality\"\t\t\"3\"", "quality\"\t\t\"0\"").replace("advanced\"\t\t\"0\"", "advanced\"\t\t\"1\"").replace("}\r\n", "\t\"setting.r_texture_stream_mip_bias\"\t\t\"4\"\r\n}\r\n");
    assert_eq!(d.text(), want, "one value changed, one added, one meant the same already, and the switch for all of them");
    let view = d.view(&wanted);
    assert!(view.written == 3 && !view.waiting && view.changed.is_empty() && view.saved_at.is_some() && view.problem.is_none());
    assert!(!d.sync(&wanted), "nothing more to do");
    // Another config: what only the first one had goes back.
    assert!(d.sync(&[set("mat_viewportscale", "0.6"), set("r_citadel_shadow_quality", "1")]));
    assert_eq!([d.value("mat_viewportscale"), d.value("r_citadel_shadow_quality"), d.value("r_texture_stream_mip_bias")], [Some("0.6".into()), Some("1".into()), None]);
    // None: the player's own file, byte for byte.
    assert!(d.sync(&[]));
    assert_eq!(d.text(), MINE);
    assert!(!d.sync(&[]) && !d.view(&[]).waiting);
}

#[test]
fn what_the_player_changes_in_the_game_is_theirs() {
    let d = Desk::new(MINE);
    let wanted = [set("r_citadel_shadow_quality", "0"), set("mat_viewportscale", "0.6"), set("fps_max", "240")];
    d.sync(&wanted);
    d.in_game("r_citadel_shadow_quality", "2");
    d.in_game("mat_viewportscale", "0.600000"); // written anew by the game
    let view = d.view(&wanted);
    assert_eq!(view.changed, [Changed { name: "r_citadel_shadow_quality".into(), ours: "0".into(), now: Some("2".into()) }]);
    assert!(view.written == 2 && !view.waiting && !d.sync(&wanted), "it is left alone");

    // Kept: no longer mentioned. The config's again: written by the next sync.
    let have = || settings(&d.text());
    let names = ["R_citadel_shadow_quality".to_string()];
    d.keeper.answer(&names, true, &have()).unwrap();
    assert!(d.view(&wanted).changed.is_empty() && !d.sync(&wanted));
    assert_eq!(d.value("r_citadel_shadow_quality").as_deref(), Some("2"));
    d.keeper.answer(&names, false, &have()).unwrap();
    assert!(d.view(&wanted).waiting && d.sync(&wanted));
    assert_eq!(d.value("r_citadel_shadow_quality").as_deref(), Some("0"));

    // Another value in the config is written over the player's.
    d.in_game("fps_max", "144");
    assert!(d.sync(&[set("r_citadel_shadow_quality", "0"), set("mat_viewportscale", "0.6"), set("fps_max", "120")]));
    assert_eq!(d.value("fps_max").as_deref(), Some("120"));
    // Taking it out gives back what was before the first config, but not where the player chose since.
    d.in_game("mat_viewportscale", "0.8");
    d.sync(&[]);
    assert_eq!([d.value("r_citadel_shadow_quality"), d.value("mat_viewportscale"), d.value("fps_max")], [Some("3".into()), Some("0.8".into()), None]);
}

#[test]
fn the_games_preset_does_not_take_the_settings_back() {
    let d = Desk::new(MINE);
    let wanted = [set("mat_viewportscale", "0.6"), set("r_citadel_shadow_quality", "0")];
    d.sync(&wanted);
    assert_eq!(d.value("useadvanced").as_deref(), Some("1"));
    // The player chooses a preset in the game: the switch is off, and the
    // preset has values of its own.
    d.in_game("useadvanced", "0");
    d.in_game("mat_viewportscale", "0.5");
    let view = d.view(&wanted);
    assert_eq!(view.changed.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["useadvanced", "mat_viewportscale"]);
    assert!(view.written == 1 && !d.sync(&wanted));
    let names: Vec<String> = view.changed.into_iter().map(|c| c.name).collect();
    d.keeper.answer(&names, false, &settings(&d.text())).unwrap();
    assert!(d.sync(&wanted));
    assert_eq!((d.value("useadvanced").as_deref(), d.value("mat_viewportscale").as_deref()), (Some("1"), Some("0.6")));
    d.sync(&[]);
    assert_eq!(d.text(), MINE);
}

#[test]
fn settings_written_without_the_switch_are_written_again() {
    // As DCMM before 0.117.0 left it: the game put its preset's value back.
    let d = Desk::new(MINE);
    let wanted = [set("mat_viewportscale", "0.6")];
    d.sync(&wanted);
    let mut record = d.keeper.load();
    record.written.retain(|w| w.name != ADVANCED);
    d.keeper.save(&record).unwrap();
    d.in_game("useadvanced", "0");
    d.in_game("mat_viewportscale", "0.5");
    assert!(d.view(&wanted).waiting && d.sync(&wanted));
    assert_eq!(d.value("mat_viewportscale").as_deref(), Some("0.6"));
    d.sync(&[]);
    assert_eq!(d.value("mat_viewportscale").as_deref(), Some("1.000000"), "what was there before the config");

    // With the switch on, a changed value is the player's.
    d.sync(&wanted);
    let mut record = d.keeper.load();
    record.written.retain(|w| w.name != ADVANCED);
    d.keeper.save(&record).unwrap();
    d.in_game("mat_viewportscale", "0.9");
    d.sync(&wanted);
    assert_eq!(d.value("mat_viewportscale").as_deref(), Some("0.9"));
}

#[test]
fn the_players_own_file_can_be_put_back() {
    let d = Desk::new(MINE);
    assert!(d.keeper.restore().is_err());
    d.sync(&[set("r_post_bloom", "false")]);
    d.in_game("mat_viewportscale", "0.8");
    d.keeper.restore().unwrap();
    assert_eq!(d.text(), MINE);
    let view = d.view(&[]);
    assert!(!view.waiting && view.saved_at.is_none() && view.changed.is_empty());
    // The copy is always of the file as it was before the settings that are in it.
    let other = MINE.replace("\"3\"", "\"2\"");
    fs::write(&d.file, &other).unwrap();
    d.sync(&[set("r_post_bloom", "false")]);
    fs::remove_file(&d.file).unwrap();
    d.keeper.restore().unwrap();
    assert_eq!(d.text(), other);
    // Only a few copies stay.
    for n in 0..8 {
        fs::write(d.dir.path().join("copies").join(format!("video_2026-01-0{n}.txt")), "old").unwrap();
    }
    d.sync(&[set("r_post_bloom", "false")]);
    assert_eq!(fs::read_dir(d.dir.path().join("copies")).unwrap().count(), COPIES);
    assert!(d.view(&[]).saved_at.is_some(), "the newest one is among them");
}

#[test]
fn a_file_that_cannot_be_written_says_why() {
    let d = Desk::new(MINE);
    let wanted = [set("r_post_bloom", "false")];
    let mut rights = fs::metadata(&d.file).unwrap().permissions();
    rights.set_readonly(true);
    fs::set_permissions(&d.file, rights.clone()).unwrap();
    assert!(d.keeper.sync(Some(&d.file), &wanted).unwrap_err().to_string().contains("Read-only"));
    let view = d.view(&wanted);
    assert!(view.waiting && view.problem.unwrap().contains("Read-only") && d.text() == MINE);
    #[allow(clippy::permissions_set_readonly_false)]
    rights.set_readonly(false);
    fs::set_permissions(&d.file, rights).unwrap();
    // Without its last bracket there is no place for a new one.
    fs::write(&d.file, MINE.trim_end().trim_end_matches('}')).unwrap();
    assert!(d.keeper.sync(Some(&d.file), &[set("new_one", "1")]).unwrap_err().to_string().contains("bracket"));
    assert!(d.sync(&wanted), "an existing one can still be changed");
    fs::write(&d.file, [0xff, 0xfe, 0x00]).unwrap();
    assert!(d.view(&wanted).problem.unwrap().contains("not a text file"));
    // Without a file the settings wait for the game to write one.
    let none = d.keeper.view(None, &wanted);
    assert!(!none.file && none.waiting && none.problem.is_none());
}

#[test]
fn the_settings_move_on_to_the_file_the_game_reads_now() {
    let d = Desk::new(MINE);
    let wanted = [set("r_citadel_shadow_quality", "0"), set("fps_max", "240")];
    d.sync(&wanted);
    // The game wrote the account's copy from the old file, and the player
    // chose a limit of their own there.
    let account = d.dir.path().join("account.txt");
    fs::write(&account, d.text().replace("\"240\"", "\"144\"")).unwrap();
    let view = d.keeper.view(Some(&account), &wanted);
    assert!(view.waiting);
    assert!(d.keeper.sync(Some(&account), &wanted).unwrap());
    assert_eq!(d.text(), MINE, "the file that is no longer read has its own values back");
    let now = settings(&fs::read_to_string(&account).unwrap());
    assert_eq!((value_of(&now, "r_citadel_shadow_quality"), value_of(&now, "fps_max")), (Some("0"), Some("240")));
    // Taken out: the shadows as they were in the old file, the limit as in the new one.
    assert!(d.keeper.sync(Some(&account), &[]).unwrap());
    let now = settings(&fs::read_to_string(&account).unwrap());
    assert_eq!((value_of(&now, "r_citadel_shadow_quality"), value_of(&now, "fps_max")), (Some("3"), Some("144")));
}

#[test]
fn the_account_that_is_signed_in_comes_first() {
    let dir = tempfile::tempdir().unwrap();
    let game = crate::testutil::fake_game_at(&dir.path().join("Deadlock"), crate::testutil::STOCK_GAMEINFO);
    let steam = dir.path().join("Steam");
    fs::create_dir_all(steam.join("config")).unwrap();
    fs::write(steam.join("config/loginusers.vdf"), "\"users\" { \"76561197960265729\" { \"MostRecent\" \"0\" } \"76561198000000000\" { \"MostRecent\" \"1\" } }").unwrap();
    assert_eq!(locate(&game, Some(&steam)), None);
    let of_game = game.citadel().join("cfg/video.txt");
    fs::create_dir_all(of_game.parent().unwrap()).unwrap();
    fs::write(&of_game, MINE).unwrap();
    assert_eq!(locate(&game, Some(&steam)), Some(of_game.clone()));
    assert_eq!(locate(&game, None), Some(of_game));
    let of = |account: &str| {
        let cfg = steam.join("userdata").join(account).join("1422450/local/cfg");
        fs::create_dir_all(&cfg).unwrap();
        fs::write(cfg.join("video.txt"), MINE).unwrap();
        cfg.join("video.txt")
    };
    of("1");
    assert!(locate(&game, Some(&steam)).unwrap().starts_with(game.citadel()), "another account's file is not this one's");
    let mine = of("39734272");
    assert_eq!(locate(&game, Some(&steam)), Some(mine));
}

#[test]
fn an_edit_changes_nothing_else() {
    let text = "\"video.cfg\"\n{\n\t\"Version\"  \"20\"\n\t// \"setting.a_b\" \"1\"\n\tsetting.a_b 2 // mine\n\t\"setting.c_d\"\t\"x\"\n}";
    let done = edit(text, &[("A_B".into(), Some("5".into())), ("c_d".into(), None), ("e_f".into(), Some("7".into())), ("gone".into(), None)]).unwrap();
    assert_eq!(done, "\"video.cfg\"\n{\n\t\"Version\"  \"20\"\n\t// \"setting.a_b\" \"1\"\n\tsetting.a_b 5 // mine\n\t\"setting.e_f\"\t\t\"7\"\n}");
}
