use super::*;
use crate::testutil::{MODERN_GAMEINFO, STOCK_GAMEINFO};

/// Laid out like the game's file: comments, blocks for limits, a variable
/// that is there twice, engine sections, Windows line ends.
fn game() -> String {
    "\"GameInfo\"\r\n{\r\n\tgame\t\"citadel\"\r\n\r\n\tRenderSystem\r\n\t{\r\n\t\t\"LowLatency\"\t\"1\"\r\n\t\tVulkan\r\n\t\t{\r\n\t\t\t\"Mips\" \"4\" // of a texture\r\n\t\t}\r\n\t\tModes\r\n\t\t{\r\n\t\t\tgame A\r\n\t\t\tgame B\r\n\t\t}\r\n\t}\r\n\r\n\tConVars\r\n\t{ \r\n\t\t\"rate\"\r\n\t\t{\r\n\t\t\t\"min\"\t\t\"133120\"\r\n\t\t\t\"default\"\t\"786432\"\r\n\t\t\t\"max\"\t\t\"1000000\"\r\n\t\t}\r\n\t\t// Networking\r\n\t\t\"cl_interp_ratio\" \"0\"\r\n\t\t\"fps_max\"\t\t\"400\"\t\t// a comment\r\n\t\t\"snd_twice\" \"0\"\r\n\t\t\"snd_other\" \"3\"\r\n\t\t\"snd_twice\" \"0\"\r\n\t\t\"a_one\" \"1\" \"b_two\" \"2\"\r\n\t}\r\n\r\n\tMemory\r\n\t{\r\n\t\t\"X\" \"1\"\r\n\t}\r\n}\r\n".into()
}

fn set(name: &str, value: &str) -> Setting {
    Setting { name: name.into(), value: value.into(), more: Vec::new() }
}

fn engine(path: &[&str], value: &str) -> EngineSetting {
    EngineSetting { path: path.iter().map(|p| p.to_string()).collect(), value: value.into() }
}

fn config(settings: Vec<Setting>) -> Config {
    Config { id: "c1".into(), name: "Fast".into(), settings, engine_on: true, ..Config::default() }
}

/// The value a variable has in a file, as the game would read it.
fn value_in(text: &str, name: &str) -> Option<String> {
    let nodes = parse(text).unwrap();
    let convars = find(inside(&nodes), "ConVars").unwrap().block().unwrap().0;
    find(convars, name).and_then(Node::setting).map(str::to_string)
}

#[test]
fn a_config_goes_in_and_comes_out_without_a_trace() {
    let game = game();
    let c = config(vec![set("fps_max", "240"), set("r_shadows", "0"), set("snd_twice", "1"), set("cl_interp_ratio", "0"), set("rate", "500000")]);
    let done = apply(&game, &c).unwrap();
    assert_eq!((done.written, done.skipped.len()), (4, 0), "cl_interp_ratio has that value already");
    for (name, value) in [("fps_max", "240"), ("r_shadows", "0"), ("snd_twice", "1"), ("cl_interp_ratio", "0"), ("rate", "500000"), ("snd_other", "3")] {
        assert_eq!(value_in(&done.text, name).as_deref(), Some(value), "{name}");
    }
    // The variable's limits stay, and the comments and line ends do too.
    assert!(done.text.contains("\t\t\"rate\"\r\n\t\t{\r\n\t\t\t\"default\"\t\"500000\"\r\n\t\t\t\"min\"\t\"133120\"\r\n\t\t\t\"max\"\t\"1000000\"\r\n\t\t}\r\n"), "{}", done.text);
    assert!(done.text.contains("// DCMM-PERF-OFF \t\t\"fps_max\"\t\t\"400\"\t\t// a comment\r\n"));
    assert!(!done.text.replace("\r\n", "").contains('\n'));
    assert_eq!(applied(&done.text), Some("Fast"));
    assert_eq!(applied(&game), None);
    assert_eq!(remove(&done.text), game);
    // Once more, and another one in its place: the first one leaves nothing.
    assert_eq!(apply(&done.text, &c).unwrap(), done);
    let other = apply(&done.text, &Config { name: "Slow".into(), ..config(vec![set("fps_max", "60")]) }).unwrap();
    assert_eq!((applied(&other.text), value_in(&other.text, "r_shadows"), value_in(&other.text, "rate").as_deref()), (Some("Slow"), None, Some("786432")));
    assert_eq!(remove(&other.text), game);
}

#[test]
fn what_is_switched_off_or_cannot_be_written_stays_out() {
    let game = game();
    let mut c = config(vec![set("fps_max", "240"), set("r_shadows", "0"), set("a_one", "5"), set("bad\"name", "1"), set("r_x", "a\"b")]);
    c.off = vec!["R_Shadows".into()];
    let done = apply(&game, &c).unwrap();
    assert_eq!(done.written, 1);
    assert_eq!(done.skipped, ["a_one", "bad\"name", "r_x"], "a_one shares its line with another variable");
    assert_eq!((value_in(&done.text, "r_shadows"), value_in(&done.text, "b_two").as_deref()), (None, Some("2")));
    // A name that is there twice counts once.
    let twice = apply(&game, &config(vec![set("fps_max", "1"), set("snd_other", "4"), set("FPS_max", "2")])).unwrap();
    assert_eq!((twice.written, value_in(&twice.text, "fps_max").as_deref()), (2, Some("2")));
    assert_eq!(remove(&twice.text), game);
    // Nothing to write: the file is as it was.
    let none = apply(&game, &config(vec![set("cl_interp_ratio", "0")])).unwrap();
    assert_eq!((none.text, none.written), (game.clone(), 0));
    // A name cannot break out of its comment.
    let named = apply(&game, &Config { name: "x\n\"evil\" \"1\"".into(), ..config(vec![set("r_y", "1")]) }).unwrap();
    assert_eq!(value_in(&named.text, "evil"), None);
    assert_eq!(remove(&named.text), game);
}

#[test]
fn engine_sections_are_changed_only_when_wanted() {
    let game = game();
    let mut c = config(vec![set("r_shadows", "0")]);
    c.engine = vec![
        engine(&["RenderSystem", "LowLatency"], "0"),
        engine(&["RenderSystem", "Vulkan", "Mips"], "8"),
        engine(&["RenderSystem", "New"], "1"),
        engine(&["RenderSystem", "Modes", "game"], "C"),
        engine(&["SceneSystem", "X"], "1"),
        engine(&["FileSystem", "SearchPaths"], "evil"),
        engine(&["Memory", "X"], "2"),
    ];
    let done = apply(&game, &c).unwrap();
    assert_eq!(done.written, 4);
    assert_eq!(done.skipped, ["RenderSystem/Modes/game", "SceneSystem/X", "FileSystem/SearchPaths", "Memory/X"]);
    let nodes = parse(&done.text).unwrap();
    let render = find(inside(&nodes), "RenderSystem").unwrap().block().unwrap().0;
    let vulkan = find(render, "Vulkan").unwrap().block().unwrap().0;
    assert_eq!((find(render, "LowLatency").unwrap().setting(), find(render, "New").unwrap().setting(), find(vulkan, "Mips").unwrap().setting()), (Some("0"), Some("1"), Some("8")));
    assert_eq!(remove(&done.text), game);
    c.engine_on = false;
    assert_eq!(apply(&game, &c).unwrap().written, 1);
    let rows = compare(&c, &done.text, &[]).unwrap();
    assert_eq!(rows.engine[..3].iter().map(|r| r.game.as_deref()).collect::<Vec<_>>(), [Some("1"), Some("4"), None], "the game's own values, not the config's");
}

#[test]
fn the_search_paths_patch_and_a_config_do_not_get_in_each_others_way() {
    for stock in [STOCK_GAMEINFO, MODERN_GAMEINFO] {
        let c = config(vec![set("rate", "5"), set("r_shadows", "0")]);
        let Ok(tuned) = apply(stock, &c) else {
            assert!(!stock.contains("ConVars"), "only a file without that block is refused");
            continue;
        };
        let both = crate::gameinfo::patch(&tuned.text, &[]).unwrap().unwrap();
        assert_eq!(applied(&both), Some("Fast"));
        assert_eq!(apply(&both, &c).unwrap().text, both, "nothing to do when it is in already");
        // Either order of taking them out ends at the stock file.
        assert_eq!(remove(&crate::gameinfo::unpatch(&both).unwrap().unwrap()), stock);
        assert_eq!(crate::gameinfo::unpatch(&remove(&both)).unwrap().unwrap(), stock);
        assert!(crate::gameinfo::validate(&both).len() <= crate::gameinfo::validate(&crate::gameinfo::patch(stock, &[]).unwrap().unwrap()).len());
    }
}

#[test]
fn a_block_on_one_line_still_gets_its_lines() {
    let text = "GameInfo { ConVars { \"a_b\" \"1\" } }";
    let done = apply(text, &config(vec![set("c_d", "2")])).unwrap();
    assert_eq!((value_in(&done.text, "c_d").as_deref(), value_in(&done.text, "a_b").as_deref()), (Some("2"), Some("1")));
    let back = remove(&done.text);
    assert_eq!(parse(&back).unwrap().len(), 1);
    assert_eq!(value_in(&back, "c_d"), None);
}

#[test]
fn damaged_markers_are_cleaned_up() {
    let game = game();
    let done = apply(&game, &config(vec![set("fps_max", "240")])).unwrap().text;
    // Without its end marker only the first line can go: what follows may be the player's own.
    let cut = done.replace(&format!("\t\t{END}\r\n"), "");
    let left = remove(&cut);
    assert!(!left.contains(BEGIN) && left.contains("\"fps_max\"\t\"240\"") && left.contains("\t\t\"fps_max\"\t\t\"400\"\t\t// a comment"));
    assert_eq!(remove(&format!("{END}\n{game}")), game, "an end without a beginning");
}

#[test]
fn a_whole_file_is_reduced_to_what_it_changes() {
    let shared = game()
        .replace("\"400\"", "\"0\"")
        .replace("\t\t// Networking\r\n", "\t\t\"r_shadows\" \"0\"\r\n\t\t\"r_fancy\"\r\n\t\t{\r\n\t\t\t\"default\" \"2\"\r\n\t\t\t\"max\" \"9\"\r\n\t\t}\r\n")
        .replace("\"LowLatency\"\t\"1\"", "\"LowLatency\"\t\"2\"\r\n\t\t\"Extra\" \"7\"")
        .replace("\"X\" \"1\"", "\"X\" \"99\"");
    let found = read(&shared, Some(&game())).unwrap();
    assert!(found.whole_file);
    assert_eq!(found.settings, [set("r_shadows", "0"), Setting { name: "r_fancy".into(), value: "2".into(), more: vec![("max".into(), "9".into())] }, set("fps_max", "0")]);
    assert_eq!(found.engine, [engine(&["RenderSystem", "LowLatency"], "2"), engine(&["RenderSystem", "Extra"], "7")], "Memory is not one of the sections");
    // The game's own file changes nothing.
    let same = read(&game(), Some(&game())).unwrap_err().to_string();
    assert!(same.contains("changes no settings"), "{same}");
    // One that came out of DCMM is compared without DCMM's comments.
    let ours = apply(&game(), &config(vec![set("fps_max", "240")])).unwrap().text;
    assert!(read(&ours, Some(&game())).is_err());
}

#[test]
fn conditions_after_a_value_are_no_settings() {
    // As the game's own file had them until March 2026.
    let text = "ConVars\n{\n\t\"a_b\" \"1\"\t[ !$OSX ]\n\t\"c_d\" \"2\" [ $LINUX || $OSX ] // only there\n\t\"e_f\" \"3\" [$WIN32]\n\t\"g_h\" \"4\"\n}";
    let found = read(text, None).unwrap();
    assert_eq!(found.settings, [set("a_b", "1"), set("c_d", "2"), set("e_f", "3"), set("g_h", "4")]);
    // Brackets that are something else stay a word.
    assert_eq!(read("ConVars\n{\n\"a_b\" [1\n}", None).unwrap().settings, [set("a_b", "[1")]);
}

#[test]
fn blocks_and_lines_are_read_in_every_form() {
    let names = |t: &str| read(t, Some(&game())).unwrap().settings.into_iter().map(|s| (s.name, s.value)).collect::<Vec<_>>();
    let expected = vec![("fps_max".to_string(), "400".to_string()), ("r_shadows".to_string(), "0".to_string())];
    assert_eq!(names("ConVars\n{\n\"fps_max\" \"400\"\n\"r_shadows\" \"0\"\n}"), expected, "a value like the game's is kept: it was meant");
    assert_eq!(names("{\n\"fps_max\" \"400\"\n\"r_shadows\" \"0\"\n}"), expected);
    assert_eq!(names("\"fps_max\" \"400\"\n\"r_shadows\"\n{\n\"default\" \"0\"\n}"), expected);
    assert_eq!(names("// my config\nfps_max 400 // smooth\nr_shadows \"0\""), expected);
    assert_eq!(names("r_shadows 1; fps_max 400;r_shadows 0"), expected, "the last value counts");
    let found = read("bind \"F5\" \"jpeg\"\nexec more\nfps_max 240\nr_a b c\n+attack\nsay \"hi; there\"", None).unwrap();
    assert_eq!(found.settings, [set("fps_max", "240")]);
    assert_eq!(found.left_out, ["bind F5 jpeg", "exec more", "r_a b c", "+attack", "say hi; there"]);
    assert_eq!(read("\"r_empty\" \"\"", None).unwrap().settings, [set("r_empty", "")]);
}

#[test]
fn texts_that_are_no_config_are_refused_with_a_reason() {
    for (text, reason) in [("", "No settings"), ("hello", "No settings"), ("ConVars { \"a_b\" }", "has no value"), ("ConVars { \"a_b\" \"1\"", "never closed"), ("a { b \"x\n\" }", "line 1"), ("ConVars\n{\n}\n}", "too many")] {
        let error = read(text, None).unwrap_err().to_string();
        assert!(error.contains(reason), "{text:?}: {error}");
    }
    assert!(read(&"{ a ".repeat(100), None).is_err());
    assert!(read(&"x".repeat(MAX_TEXT + 1), None).is_err());
    assert!(is_name("@panorama_x") && is_name("r_a.b") && !is_name("-novid") && !is_name("12") && !is_name("a b") && !is_name("a"));
}

#[test]
fn an_export_reads_back_as_the_same_config() {
    let mut c = config(vec![set("fps_max", "240"), Setting { name: "rate".into(), value: "5".into(), more: vec![("min".into(), "1".into())] }, set("r_off", "1")]);
    c.author = Some("somebody".into());
    c.off = vec!["r_off".into()];
    c.engine = vec![engine(&["SceneSystem", "A", "B", "x"], "1"), engine(&["RenderSystem", "y"], "2"), engine(&["SceneSystem", "z"], "3"), engine(&["SceneSystem", "A", "w"], "4")];
    let text = export(&c);
    let found = read(&text, None).unwrap();
    assert_eq!(found.settings, c.settings[..2]);
    let sorted = |mut list: Vec<EngineSetting>| {
        list.sort_by_key(EngineSetting::name);
        list
    };
    assert_eq!(sorted(found.engine), sorted(c.engine.clone()), "{text}");
    c.engine_on = false;
    assert!(read(&export(&c), None).unwrap().engine.is_empty());
}

/// Run by hand with the path of a real gameinfo.gi in DCMM_GAMEINFO.
#[test]
#[ignore = "needs a real gameinfo.gi"]
fn a_real_file_takes_every_kind_of_change() {
    let text = std::fs::read_to_string(std::env::var("DCMM_GAMEINFO").unwrap()).unwrap();
    let base = remove(&text);
    let nodes = parse(&base).unwrap();
    let convars = find(inside(&nodes), "ConVars").unwrap().block().unwrap().0;
    // Every variable of the file gets another value, and some new ones come.
    let mut settings: Vec<Setting> = convars.iter().map(|n| set(&n.key, "77")).collect();
    settings.dedup_by(|a, b| a.name == b.name);
    settings.push(set("r_brand_new", "1"));
    let mut c = config(settings.clone());
    for section in ENGINE_SECTIONS {
        fn walk(node: &Node, path: &mut Vec<String>, out: &mut Vec<EngineSetting>) {
            for inner in node.block().map_or(&[][..], |(n, _)| n) {
                path.push(inner.key.clone());
                match inner.value {
                    Value::Text(_) => out.push(EngineSetting { path: path.clone(), value: "78".into() }),
                    Value::Block { .. } => walk(inner, path, out),
                }
                path.pop();
            }
        }
        walk(find(inside(&nodes), section).unwrap(), &mut vec![section.to_string()], &mut c.engine);
    }
    let done = apply(&text, &c).unwrap();
    println!("{} variables, {} engine values, {} written, skipped: {:?}", settings.len(), c.engine.len(), done.written, done.skipped);
    assert_eq!(remove(&done.text), base);
    assert!(value_in(&done.text, "fps_max").as_deref() == Some("77") && value_in(&done.text, "r_brand_new").as_deref() == Some("1"));
    // The shared file is reduced to exactly these changes.
    let found = read(&done.text, Some(&text)).map(|f| f.settings.len()).unwrap_or(0);
    assert_eq!(found, 0, "DCMM's own lines are not taken for the author's");
}

/// A manager with a game whose gameinfo.gi can be tuned.
fn world() -> (tempfile::TempDir, crate::game::GamePaths, Manager) {
    let dir = tempfile::tempdir().unwrap();
    let game = crate::testutil::fake_game_at(&dir.path().join("Deadlock"), STOCK_GAMEINFO);
    let mut manager = Manager::open(dir.path().join("data")).unwrap();
    let path = Some(game.root().display().to_string());
    manager.update_settings(crate::model::Settings { game_path: path, ..Default::default() }).unwrap();
    (dir, game, manager)
}

#[test]
fn changes_made_outside_can_be_kept_as_a_config() {
    let (_dir, game, mut m) = world();
    let text = || std::fs::read_to_string(game.gameinfo()).unwrap();
    let edit = |from: &str, to: &str| {
        assert!(text().contains(from), "{from}");
        std::fs::write(game.gameinfo(), text().replace(from, to)).unwrap();
    };
    let names = |m: &mut Manager| m.perf_view().outside.map(|o| o.settings.iter().map(|s| format!("{} {}", s.name, s.value)).collect::<Vec<_>>());
    std::fs::write(game.citadel().join("steam.inf"), "ClientVersion=6942\r\nVersionDate=Dec 22 2026\r\n").unwrap();
    assert_eq!(names(&mut m), None, "the first look only takes note");

    // Nothing that DCMM does is a change from outside.
    let fast = m.perf_add(config(vec![set("r_shadows", "0")])).unwrap();
    m.perf_choose(Some(&fast.id)).unwrap();
    m.perf_sync().unwrap();
    m.enable_mods().unwrap();
    assert_eq!(names(&mut m), None);
    // Nor is a comment.
    std::fs::write(game.gameinfo(), format!("{}// mine\n", text())).unwrap();
    assert_eq!(names(&mut m), None);

    // A value changed by hand is, with the mods and a config in the same file.
    edit("786432", "500000");
    assert_eq!(names(&mut m), Some(vec!["rate 500000".to_string()]));
    // Left as it is, it is not asked about again, and going back is no change either.
    m.perf_outside_accept().unwrap();
    assert_eq!(names(&mut m), None);
    edit("500000", "786432");
    assert_eq!(names(&mut m), None);

    // Kept, it is one more config. The one in use stays.
    edit("786432", "400000");
    let kept = m.perf_outside_keep().unwrap();
    assert!(kept.name.starts_with("My changes of ") && kept.settings.len() == 1 && kept.settings[0].name == "rate" && kept.settings[0].value == "400000", "{kept:?}");
    assert_eq!((names(&mut m), m.perf_view().active), (None, Some(fast.id.clone())));
    assert!(m.perf_outside_keep().unwrap_err().to_string().contains("no changes"));

    // A game update brings another file: that is nobody's change.
    std::fs::write(game.citadel().join("steam.inf"), "ClientVersion=6943\r\nVersionDate=Dec 23 2026\r\n").unwrap();
    std::fs::write(game.gameinfo(), STOCK_GAMEINFO.replace("786432", "900000")).unwrap();
    assert_eq!(names(&mut m), None);
    // With no config in use, the kept one is used at once, and written after an update.
    m.perf_choose(None).unwrap();
    m.perf_sync().unwrap();
    edit("900000", "300000");
    let mine = m.perf_outside_keep().unwrap();
    assert_eq!(m.perf_view().active, Some(mine.id));
    std::fs::write(game.citadel().join("steam.inf"), "ClientVersion=6944\r\nVersionDate=Dec 24 2026\r\n").unwrap();
    std::fs::write(game.gameinfo(), STOCK_GAMEINFO).unwrap();
    m.perf_sync().unwrap();
    assert_eq!(value_in(&text(), "rate").as_deref(), Some("300000"));
    assert_eq!(names(&mut m), None);
}

#[test]
fn the_chosen_config_is_kept_in_the_game_through_updates_and_mod_switches() {
    let (_dir, game, mut m) = world();
    let text = || std::fs::read_to_string(game.gameinfo()).unwrap();
    assert_eq!(m.perf_view().in_game, InGame::None);
    let fast = m.perf_add(config(vec![set("r_shadows", "0"), set("rate", "500000")])).unwrap();
    let slow = m.perf_add(Config { name: "  ".into(), ..config(vec![set("fps_max", "30")]) }).unwrap();
    assert_eq!(slow.name, "unnamed");
    assert!(m.perf_add(config(vec![set("two words", "1")])).unwrap_err().to_string().contains("two words"));
    assert_eq!(m.perf_view().configs.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["unnamed", "Fast"], "newest first");
    assert!(!m.perf_sync().unwrap() && text() == STOCK_GAMEINFO, "keeping one changes nothing");

    m.perf_choose(Some(&fast.id)).unwrap();
    assert_eq!((m.perf_view().in_game, m.perf_view().written), (InGame::No, 2), "chosen, not written yet");
    assert!(m.perf_sync().unwrap());
    assert_eq!(m.perf_view().in_game, InGame::Yes);
    assert!(!m.perf_sync().unwrap(), "nothing more to do");
    // The crash check sees it, and sees when its settings change.
    let mark = m.setup().unwrap().performance.unwrap();
    assert_eq!(mark.0, "Fast");
    // Switching mods on and off leaves it in.
    m.enable_mods().unwrap();
    assert_eq!(m.setup().unwrap().performance, Some(mark.clone()));
    assert_eq!(m.perf_view().in_game, InGame::Yes);
    m.disable_mods().unwrap();
    assert_eq!((m.perf_view().in_game, applied(&text())), (InGame::Yes, Some("Fast")));

    // An update of the game replaces the file: the config goes in again.
    std::fs::write(game.gameinfo(), STOCK_GAMEINFO.replace("786432", "900000")).unwrap();
    assert_eq!(m.perf_view().in_game, InGame::No);
    assert!(m.perf_sync().unwrap());
    assert_eq!(value_in(&text(), "rate").as_deref(), Some("500000"));

    // A setting switched off, and another config: always from the game's own values.
    m.perf_change(&fast.id, Change { off: Some(vec!["rate".into()]), name: Some("Faster\n".into()), ..Change::default() }).unwrap();
    assert!(m.perf_sync().unwrap());
    assert_eq!((value_in(&text(), "rate").as_deref(), applied(&text())), (Some("900000"), Some("Faster")));
    assert_ne!(m.setup().unwrap().performance.unwrap().1, mark.1);
    m.perf_choose(Some(&slow.id)).unwrap();
    m.perf_sync().unwrap();
    assert_eq!((value_in(&text(), "r_shadows"), value_in(&text(), "fps_max").as_deref()), (None, Some("30")));

    // Removing the one in use, or choosing none, gives the game's file back.
    m.perf_remove(&slow.id).unwrap();
    assert!(m.perf_sync().unwrap());
    assert_eq!(text(), STOCK_GAMEINFO.replace("786432", "900000"));
    assert_eq!((m.perf_view().in_game, m.perf_view().active, m.setup().unwrap().performance), (InGame::None, None, None));
    assert!(m.perf_choose(Some("gone")).is_err() && m.perf_change("gone", Change::default()).is_err());
    let bad = Change { settings: Some(vec![set("r_x", "a\"b")]), ..Change::default() };
    assert!(m.perf_change(&fast.id, bad).unwrap_err().to_string().contains("r_x"));
}

#[test]
fn without_a_game_configs_can_still_be_kept() {
    let (_dir, game, mut m) = world();
    // The drive it is on is gone.
    std::fs::remove_dir_all(game.root()).unwrap();
    let kept = m.perf_add(config(vec![set("fps_max", "240")])).unwrap();
    assert!(!m.perf_sync().unwrap());
    m.perf_choose(Some(&kept.id)).unwrap();
    let view = m.perf_view();
    assert!(view.in_game == InGame::No && view.problem.is_some());
    assert!(m.perf_sync().is_err());
}

#[test]
fn a_changed_value_is_remembered_with_the_one_it_came_with() {
    let (_dir, game, mut m) = world();
    let mut shared = config(vec![set("r_shadows", "0"), set("fps_max", "240")]);
    shared.engine = vec![EngineSetting { path: vec!["RenderSystem".into(), "MinStreamingPoolSizeMB".into()], value: "1024".into() }];
    shared.engine_on = true;
    let id = m.perf_add(shared).unwrap().id;
    m.perf_choose(Some(&id)).unwrap();
    m.perf_sync().unwrap();
    let now = |m: &mut Manager| m.perf_view().configs[0].clone();

    // Another value, a setting of one's own, and an engine setting.
    let engine = vec![EngineSetting { path: vec!["RenderSystem".into(), "MinStreamingPoolSizeMB".into()], value: "2048".into() }];
    m.perf_change(&id, Change { settings: Some(vec![set("r_shadows", "0"), set("fps_max", "165"), set("cl_mine", "1")]), engine: Some(engine), ..Change::default() }).unwrap();
    let came = now(&mut m).came;
    assert_eq!(came.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect::<Vec<_>>(), [("RenderSystem/MinStreamingPoolSizeMB", "1024"), ("fps_max", "240")]);
    assert!(m.perf_sync().unwrap());
    let text = std::fs::read_to_string(game.gameinfo()).unwrap();
    assert_eq!((value_in(&text, "fps_max").as_deref(), value_in(&text, "cl_mine").as_deref()), (Some("165"), Some("1")));

    // Changed again it still knows the first value; put back it forgets it.
    m.perf_change(&id, Change { settings: Some(vec![set("r_shadows", "0"), set("fps_max", "144")]), ..Change::default() }).unwrap();
    assert_eq!(now(&mut m).came["fps_max"], "240");
    m.perf_change(&id, Change { settings: Some(vec![set("r_shadows", "0"), set("fps_max", "240")]), ..Change::default() }).unwrap();
    assert!(!now(&mut m).came.contains_key("fps_max"));
    // What cannot be written is refused, and changes nothing.
    let bad = |engine: &str| Change { engine: Some(vec![EngineSetting { path: vec![engine.into()], value: "1".into() }]), ..Change::default() };
    assert!(m.perf_change(&id, bad("RenderSystem")).is_err());
    assert_eq!(now(&mut m).engine[0].value, "2048");
}

#[test]
fn steps_can_be_undone_and_older_versions_brought_back() {
    let (_dir, _game, mut m) = world();
    assert!(m.perf_undo().is_err() && m.perf_history().is_empty());
    let a = m.perf_add(config(vec![set("fps_max", "240"), set("r_shadows", "0")])).unwrap();
    let b = m.perf_add(Config { name: "Other".into(), ..config(vec![set("fps_max", "60")]) }).unwrap();
    m.perf_choose(Some(&a.id)).unwrap();
    m.perf_choose(Some(&a.id)).unwrap();
    m.perf_change(&a.id, Change { settings: Some(vec![set("fps_max", "165"), set("r_shadows", "0")]), off: Some(vec!["R_Shadows".into()]), ..Change::default() }).unwrap();
    m.perf_change(&a.id, Change::default()).unwrap();
    m.perf_choose(Some(&b.id)).unwrap();
    m.perf_remove(&b.id).unwrap();
    m.perf_remove("gone").unwrap();
    let done = |m: &Manager| m.perf_history().into_iter().map(|s| (s.done, s.name)).collect::<Vec<_>>();
    let step = |d: Done, n: &str| (d, n.to_string());
    let all = [step(Done::Removed, "Other"), step(Done::Used, "Other"), step(Done::Changed, "Fast"), step(Done::Used, "Fast"), step(Done::Added, "Other"), step(Done::Added, "Fast")];
    assert_eq!(done(&m), all, "newest first; choosing the same again or changing nothing is no step");
    let history = m.perf_history();
    let diff = |n: &str, b: Option<&str>, a: Option<&str>| Diff { name: n.into(), before: b.map(str::to_string), after: a.map(str::to_string) };
    assert_eq!(history[2].diffs, [diff("fps_max", Some("240"), Some("165")), diff("r_shadows", Some("0"), None)]);
    assert_eq!(history.iter().map(|s| (s.kept, s.same)).collect::<Vec<_>>(), [(false, false), (false, false), (true, false), (true, false), (false, false), (true, false)]);

    // An older version of a kept config comes back under today's name.
    m.perf_change(&a.id, Change { name: Some("Mine".into()), ..Change::default() }).unwrap();
    let back = m.perf_back(&history[2].id).unwrap();
    assert_eq!((back.name.as_str(), back.settings.clone(), back.off.len()), ("Mine", a.settings.clone(), 0));
    assert!(m.perf_history()[0].done == Done::Changed && m.perf_history()[0].diffs.len() == 2);
    m.perf_undo().unwrap();
    m.perf_undo().unwrap();
    assert_eq!((m.perf_view().configs[0].name.as_str(), m.perf_view().configs[0].settings[0].value.as_str()), ("Fast", "165"));
    assert!(m.perf_back("gone").is_err());

    // Undone step by step: the deleted one is back, in use and in its place…
    assert_eq!(m.perf_undo().unwrap().done, Done::Removed);
    let view = m.perf_view();
    assert_eq!((view.active.as_deref(), view.configs[0].name.as_str()), (Some(b.id.as_str()), "Other"));
    assert_eq!(m.perf_undo().unwrap().done, Done::Used);
    assert_eq!(m.perf_view().active.as_deref(), Some(a.id.as_str()));
    // …then the values, then that it was used, then that it was added.
    m.perf_undo().unwrap();
    assert_eq!(m.perf_view().configs.iter().find(|c| c.id == a.id).unwrap().settings, a.settings);
    m.perf_undo().unwrap();
    assert_eq!(m.perf_view().active, None);
    m.perf_undo().unwrap();
    m.perf_undo().unwrap();
    assert!(m.perf_view().configs.is_empty() && m.perf_history().is_empty());

    // It does not grow without end.
    for n in 0..HISTORY + 5 {
        m.perf_add(config(vec![set("fps_max", &n.to_string())])).unwrap();
    }
    assert_eq!(m.perf_history().len(), HISTORY);
    // A deleted config comes back from any of its steps.
    let id = m.perf_view().configs[0].id.clone();
    m.perf_remove(&id).unwrap();
    let step = m.perf_history()[0].id.clone();
    assert_eq!(m.perf_back(&step).unwrap().id, id);
    assert_eq!((m.perf_view().configs[0].id.clone(), m.perf_history()[0].done), (id, Done::Added));
}

#[test]
fn a_config_brings_its_video_settings_along() {
    const VIDEO: &str = "\"video.cfg\"\n{\n\t\"Version\"\t\t\"20\"\n\t\"setting.defaultres\"\t\t\"2560\"\n\t\"setting.fps_max\"\t\t\"400\"\n\t\"setting.useadvanced\"\t\t\"0\"\n\t\"setting.r_shadows\"\t\t\"1\"\n}\n";
    let (_dir, game, mut m) = world();
    let video = game.citadel().join("cfg").join("video.txt");
    let now = || std::fs::read_to_string(&video).unwrap();
    // Without the game's own preset, which would put its values back.
    let advanced = VIDEO.replace("advanced\"\t\t\"0\"", "advanced\"\t\t\"1\"");

    // Shared as one text: lines for gameinfo.gi and a video.txt.
    let text = "fps_max 240\n\"video.cfg\"\n{\n\"VendorID\" \"1\"\n\"setting.defaultres\" \"800\"\n\"setting.fps_max\" \"0\"\n\"setting.r_shadows\" \"0\"\n}\n";
    let found = read(text, None).unwrap();
    assert_eq!((found.settings.clone(), found.video.clone(), found.left_out.clone()), (vec![set("fps_max", "240")], vec![set("fps_max", "0"), set("r_shadows", "0")], vec!["defaultres 800".to_string()]));
    assert!(read("\"setting.defaultres\" \"800\"", None).is_err(), "nothing but somebody's screen");
    let id = m.perf_add(Config { name: "Both".into(), settings: found.settings, video: found.video, video_on: true, ..Config::default() }).unwrap().id;
    m.perf_choose(Some(&id)).unwrap();

    // The game has not written its file yet: the rest goes in, these wait.
    m.perf_sync().unwrap();
    let view = m.perf_view();
    assert!(view.in_game == InGame::Yes && view.written == 1 && !view.video.file && view.video.waiting);
    std::fs::create_dir_all(video.parent().unwrap()).unwrap();
    std::fs::write(&video, VIDEO).unwrap();
    assert!(m.perf_view().in_game == InGame::No && m.perf_sync().unwrap());
    assert_eq!(now(), advanced.replace("\"400\"", "\"0\"").replace("\"1\"\n}", "\"0\"\n}"));
    let view = m.perf_view();
    assert!(view.in_game == InGame::Yes && view.video.written == 2 && view.video.saved_at.is_some());
    let mark = m.setup().unwrap().performance.unwrap();

    // Next to each other, by their own names; one of them left out.
    let config = view.configs[0].clone();
    let rows = compare(&config, STOCK_GAMEINFO, &video::settings(VIDEO)).unwrap();
    assert_eq!(rows.video, [Row { name: "fps_max".into(), value: "0".into(), game: Some("400".into()), on: true }, Row { name: "r_shadows".into(), value: "0".into(), game: Some("1".into()), on: true }]);
    m.perf_change(&id, Change { off: Some(vec!["video/fps_max".into()]), ..Change::default() }).unwrap();
    m.perf_sync().unwrap();
    assert_eq!((now(), value_in(&std::fs::read_to_string(game.gameinfo()).unwrap(), "fps_max").as_deref()), (advanced.replace("\"1\"\n}", "\"0\"\n}"), Some("240")), "only the one in video.txt");
    assert_ne!(m.setup().unwrap().performance.unwrap(), mark, "the crash check sees it");
    assert_eq!(m.perf_history()[0].diffs, [Diff { name: "video/fps_max".into(), before: Some("0".into()), after: None }]);
    // Shared again, without the one that is off.
    assert_eq!(read(&export(&m.perf_view().configs[0]), None).unwrap().video, [set("r_shadows", "0")]);

    // The player's own settings for another config, without the screen's.
    assert_eq!(m.video_own(), [set("fps_max", "400"), set("r_shadows", "0")]);
    // Put back: the file as it was, and the config leaves it alone from now on.
    m.video_restore().unwrap();
    m.perf_sync().unwrap();
    let view = m.perf_view();
    assert!(now() == VIDEO && !view.configs[0].video_on && view.in_game == InGame::Yes && view.video == VideoView { file: true, ..VideoView::default() });
    // On again, and out with the whole config.
    m.perf_change(&id, Change { video_on: Some(true), ..Change::default() }).unwrap();
    m.perf_sync().unwrap();
    assert_ne!(now(), VIDEO);
    m.perf_choose(None).unwrap();
    assert!(m.perf_sync().unwrap() && now() == VIDEO);

    // One with nothing but video settings; what cannot be written is refused.
    let only = m.perf_add(Config { name: "Only video".into(), video: vec![set("r_shadows", "0")], video_on: true, ..Config::default() }).unwrap();
    m.perf_choose(Some(&only.id)).unwrap();
    assert!(m.perf_sync().unwrap());
    assert_eq!((m.perf_view().in_game, m.setup().unwrap().performance.unwrap().0.as_str()), (InGame::Yes, "Only video"));
    let bad = Change { video: Some(vec![set("r_shadows", "\"")]), ..Change::default() };
    assert!(m.perf_change(&only.id, bad).unwrap_err().to_string().contains("r_shadows"));
    // Changed in the game: named, and left or taken back.
    std::fs::write(&video, VIDEO).unwrap();
    let changed: Vec<String> = m.perf_view().video.changed.into_iter().map(|c| c.name).collect();
    assert_eq!(changed, ["useadvanced", "r_shadows"]);
    m.video_answer(&changed, false).unwrap();
    assert!(m.perf_sync().unwrap() && m.perf_view().video.changed.is_empty() && now() != VIDEO);
}
