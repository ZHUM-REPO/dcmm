use super::*;

/// A game text file with the given lines.
pub(crate) fn text(lines: &[(&str, &str)]) -> String {
    let mut s = String::from("\u{feff}\"lang\"\r\n{\r\n\t\"Language\"\t\t\"english\"\r\n\t\"Tokens\"\r\n\t{\r\n");
    for (k, v) in lines {
        s.push_str(&format!("\t\t\"{k}\"\t\t\"{v}\"\r\n"));
    }
    s.push_str("\t}\r\n}\r\n");
    s
}

const NAMES: &str = "resource/localization/citadel_gc_hero_names/citadel_gc_hero_names_english.txt";
const MODS: &str = "resource/localization/citadel_mods/citadel_mods_english.txt";

struct World {
    _tmp: tempfile::TempDir,
    citadel: PathBuf,
    store: PathBuf,
}

impl World {
    fn new() -> World {
        let tmp = tempfile::tempdir().unwrap();
        let citadel = tmp.path().join("game/citadel");
        let store = tmp.path().join("store");
        fs::create_dir_all(&store).unwrap();
        World { _tmp: tmp, citadel, store }
    }

    fn game(&self, path: &str, lines: &[(&str, &str)]) {
        let file = self.citadel.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text(lines)).unwrap();
    }

    /// A mod with one VPK holding the given text files.
    fn vpk(&self, name: &str, files: &[(&str, &[(&str, &str)])]) -> CheckUnit {
        let dir_file = self.store.join(format!("{name}.vpk"));
        let contents: Vec<(String, Vec<u8>)> = files
            .iter()
            .map(|(p, lines)| (p.to_string(), text(lines).into_bytes()))
            .collect();
        vpk::write_vpk(&dir_file, &contents).unwrap();
        CheckUnit {
            unit: 0,
            dir_file,
            chunk_files: Vec::new(),
            text_paths: files.iter().map(|(p, _)| p.to_string()).collect(),
            model_paths: Vec::new(),
            table_paths: Vec::new(),
            skeleton_paths: Vec::new(),
            clip_paths: Vec::new(),
            layout_paths: Vec::new(),
        }
    }
}

fn one(id: &str, unit: CheckUnit) -> CheckMod {
    CheckMod { id: id.into(), units: vec![unit], files: HashSet::new() }
}

#[test]
fn an_old_copy_of_a_text_file_is_found_and_a_current_one_is_not() {
    let w = World::new();
    w.game(NAMES, &[("hero_a:n", "A"), ("hero_b:n", "B"), ("hero_new:n", "New")]);
    let old = one("old", w.vpk("old", &[(NAMES, &[("hero_a:n", "Renamed"), ("hero_b:n", "B")])]));
    let current = one("current", w.vpk("current", &[(NAMES, &[("hero_a:n", "X"), ("hero_b:n", "B"), ("HERO_NEW:n", "N")])]));
    let other = one("skin", CheckUnit { text_paths: Vec::new(), ..w.vpk("skin", &[]) });
    let mut checker = Checker::default();
    let state = FixesState::default();
    let health = checker.check(Some(&w.citadel), &[old, current, other], &state, false);

    assert_eq!(health[0].status, HealthStatus::Fixable);
    assert_eq!(health[0].outdated_text, vec![OutdatedText {
        path: NAMES.into(),
        missing: 1,
        examples: vec!["hero_new:n".into()],
    }]);
    // Keys are compared without regard to case, as the game does.
    assert_eq!(health[1].status, HealthStatus::Works);
    assert_eq!(health[2].status, HealthStatus::Works);
    // Without the game folder a mod with text cannot be compared.
    let unknown = checker.check(None, &[one("old", w.vpk("old2", &[(NAMES, &[("a", "b")])]))], &state, false);
    assert_eq!(unknown[0].status, HealthStatus::Unchecked);
    assert!(unknown[0].note.as_deref().unwrap().contains("folder is not known"));
}

#[test]
fn the_choice_decides_between_fixable_fixed_and_original_files() {
    let w = World::new();
    w.game(MODS, &[("a", "1"), ("b", "2")]);
    let m = one("m", w.vpk("m", &[(MODS, &[("a", "x")])]));
    let mut checker = Checker::default();
    let mut state = FixesState::default();
    let status = |c: &mut Checker, s: &FixesState, auto| c.check(Some(&w.citadel), std::slice::from_ref(&m), s, auto)[0].status;

    assert_eq!(status(&mut checker, &state, false), HealthStatus::Fixable);
    assert_eq!(status(&mut checker, &state, true), HealthStatus::Fixed);
    state.set("m", FixChoice::Fix);
    assert_eq!(status(&mut checker, &state, false), HealthStatus::Fixed);
    state.set("m", FixChoice::Original);
    assert_eq!(status(&mut checker, &state, true), HealthStatus::OriginalFiles);
    state.set("m", FixChoice::Ask);
    assert!(state.choices.is_empty(), "\"ask\" is not stored");
}

#[test]
fn a_layout_from_before_an_update_of_the_game_is_found() {
    use crate::layouts::testing::layout;
    const HUD: &str = "panorama/layout/hud.vxml_c";
    const TOP: &str = "panorama/layout/hud_perfstats_basics.vxml_c";
    let w = World::new();
    let pack = |path: &Path, files: &[(&str, Vec<u8>)]| vpk::write_vpk(path, &files.iter().map(|(p, b)| (p.to_string(), b.clone())).collect::<Vec<_>>()).unwrap();
    let game = |ids: &[&str]| pack(&w.citadel.join(PAK), &[(HUD, layout(ids, &[]))]);
    // Two parts that the list of DCMM knows, and one that came after it.
    game(&["PingIndicator", "ModifierMessages", "NewOfTomorrow"]);
    let core = w.citadel.with_file_name("core");
    fs::create_dir_all(&core).unwrap();
    pack(&core.join(PAK), &[(TOP, layout(&["Fps"], &[]))]);
    let hud = |name: &str, files: &[(&str, Vec<u8>)]| {
        let unit = w.vpk(name, &[]);
        pack(&unit.dir_file, files);
        one(name, CheckUnit { text_paths: Vec::new(), layout_paths: files.iter().map(|(p, _)| p.to_string()).collect(), ..unit })
    };
    let old = hud("old", &[(HUD, layout(&["PingIndicator", "ModifierMessages", "Mine"], &[])), ("panorama/layout/mine.vxml_c", layout(&["A"], &[])), (TOP, layout(&["Fps", "Mine"], &[]))]);
    let present = hud("present", &[(HUD, layout(&["PingIndicator", "ModifierMessages", "NewOfTomorrow"], &[]))]);
    let bare = hud("bare", &[(HUD, layout(&[], &[]))]);
    let broken = hud("broken", &[(HUD, b"no layout".to_vec())]);
    let file = w.store.join("health.json");
    let mods = [old, present, bare, broken];
    let check = |checker: &mut Checker| checker.check(Some(&w.citadel), &mods, &FixesState::default(), true);
    let mut checker = Checker::new(&w.store.join("tables"), &file);
    let found = check(&mut checker);
    assert_eq!(found.iter().map(|h| h.status).collect::<Vec<_>>(), [HealthStatus::NeedsUpdate, HealthStatus::Works, HealthStatus::Works, HealthStatus::Works]);
    assert_eq!(found[0].outdated_layouts, [OutdatedLayout { path: HUD.into(), lacks: vec!["NewOfTomorrow".into()], since: None }]);
    // Kept for the next start, until the game changes.
    checker.keep(&HashSet::from(["old", "present", "bare", "broken"]));
    assert!(fs::read_to_string(&file).unwrap().contains("NewOfTomorrow"));
    let mut next = Checker::new(&w.store.join("tables"), &file);
    assert_eq!(check(&mut next), found);
    game(&["PingIndicator", "ModifierMessages"]);
    assert_eq!(check(&mut next)[0].status, HealthStatus::Works);
}

#[test]
fn a_game_update_is_noticed_without_being_told() {
    let w = World::new();
    w.game(MODS, &[("a", "1")]);
    let m = one("m", w.vpk("m", &[(MODS, &[("a", "x")])]));
    let mut checker = Checker::default();
    let state = FixesState::default();
    assert_eq!(checker.check(Some(&w.citadel), std::slice::from_ref(&m), &state, false)[0].status, HealthStatus::Works);
    // The game adds a line: the file grows, so the cached copy is stale.
    w.game(MODS, &[("a", "1"), ("b_added_by_valve", "2")]);
    let after = checker.check(Some(&w.citadel), &[m], &state, false);
    assert_eq!(after[0].status, HealthStatus::Fixable);
    assert_eq!(after[0].outdated_text[0].examples, vec!["b_added_by_valve".to_string()]);
}

#[test]
fn only_the_winning_copy_is_fixed_and_only_when_its_mod_is_to_be_fixed() {
    let w = World::new();
    w.game(NAMES, &[("hero_a:n", "A"), ("hero_new:n", "New")]);
    w.game(MODS, &[("item", "Item"), ("item_new", "New item")]);
    let first = one("first", w.vpk("first", &[(NAMES, &[("hero_a:n", "First")])]));
    let second = one("second", w.vpk("second", &[(NAMES, &[("hero_a:n", "Second")]), (MODS, &[("item", "Renamed")])]));
    let mut checker = Checker::default();
    let mut state = FixesState::default();
    state.set("second", FixChoice::Fix);

    // "first" wins the names file but is not to be fixed: its copy stays
    // as it is, and "second" only gets its items file fixed.
    let plan = checker.plan(&w.citadel, &[first.clone(), second.clone()], &state, false, false);
    let paths: Vec<(&str, &str)> = plan.iter().map(|p| (p.path.as_str(), p.mod_id.as_str())).collect();
    assert_eq!(paths, vec![(MODS, "second")]);

    state.set("first", FixChoice::Fix);
    let plan = checker.plan(&w.citadel, &[first.clone(), second.clone()], &state, false, false);
    let paths: Vec<(&str, &str)> = plan.iter().map(|p| (p.path.as_str(), p.mod_id.as_str())).collect();
    assert_eq!(paths, vec![(NAMES, "first"), (MODS, "second")]);

    // "Original files" on the winner keeps the fix out of the names file.
    state.set("first", FixChoice::Original);
    let plan = checker.plan(&w.citadel, &[first, second], &state, true, false);
    assert_eq!(plan.iter().map(|p| p.path.as_str()).collect::<Vec<_>>(), vec![MODS]);
}

#[test]
fn the_fixed_file_has_the_mods_text_and_the_games_new_lines() {
    let w = World::new();
    w.game(NAMES, &[("hero_a:n", "A"), ("hero_new:n", "New")]);
    let m = one("m", w.vpk("m", &[(NAMES, &[("hero_a:n", "Renamed"), ("mod_only", "Mine")])]));
    let mut checker = Checker::default();
    let mut state = FixesState::default();
    state.set("m", FixChoice::Fix);
    let plan = checker.plan(&w.citadel, &[m], &state, false, false);
    let files = build(&plan);
    assert_eq!(files.len(), 1);
    let fixed = langfile::parse(&files[0].1).unwrap();
    let lines: Vec<(String, String)> = fixed.tokens.iter().map(|t| (t.key.clone(), t.raw_value.clone())).collect();
    assert_eq!(lines, vec![
        ("hero_a:n".to_string(), "\"Renamed\"".to_string()),
        ("hero_new:n".to_string(), "\"New\"".to_string()),
        ("mod_only".to_string(), "\"Mine\"".to_string()),
    ]);
    assert_eq!(fixed.language.as_deref(), Some("english"));
}

#[test]
fn the_plan_key_changes_with_the_game_and_with_the_mod() {
    let w = World::new();
    w.game(MODS, &[("a", "1"), ("b", "2")]);
    let m = one("m", w.vpk("m", &[(MODS, &[("a", "x")])]));
    let mut checker = Checker::default();
    let mut state = FixesState::default();
    state.set("m", FixChoice::Fix);
    let key = plan_key(&checker.plan(&w.citadel, std::slice::from_ref(&m), &state, false, false));
    assert_eq!(key, plan_key(&checker.plan(&w.citadel, std::slice::from_ref(&m), &state, false, false)));
    w.game(MODS, &[("a", "1"), ("b", "2"), ("c", "3")]);
    let after_update = plan_key(&checker.plan(&w.citadel, std::slice::from_ref(&m), &state, false, false));
    assert_ne!(key, after_update);
    assert!(plan_key(&[]).starts_with("rules "));
}
