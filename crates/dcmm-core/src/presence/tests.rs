use super::*;
use crate::heroes::HeroTable;
use std::fs;

fn with_mods(mods_on: Option<usize>) -> Facts {
    Facts { mods_on, portrait: true, ..Facts::default() }
}

fn lines(settings: &Settings, scene: &Scene, mods: Option<usize>) -> (String, String) {
    let shown = shown(settings, scene, &with_mods(mods));
    (shown.top.unwrap_or_default(), shown.bottom.unwrap_or_default())
}

#[test]
fn a_session_is_followed_through_its_places() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("console.log");
    let heroes = HeroTable::builtin();
    let mut follower = Follower::new(dir.path());
    assert_eq!(follower.scene(&heroes, 0), None, "no log");
    let mut text = String::new();
    let mut say = |more: &str| {
        text.push_str(more);
        fs::write(&log, &text).unwrap();
    };
    say("12/24 19:22:10 [HostStateManager] Host activate: Idle (levelload)\n12/24 19:22:11 [Client] Map: \"<empty>\"\n");
    assert_eq!(follower.scene(&heroes, 0), Some(Scene::only(Phase::Menu)));
    say("12/24 19:22:14 [Client] Map: \"dl_hideout\"\n12/24 19:22:14 [Client] VMDL Camera Pose Success! \"models/heroes_wip/wraith/wraith.vmdl\" has loaded camera poses\n");
    let scene = follower.scene(&heroes, 0).unwrap();
    assert_eq!((scene.phase, scene.hero), (Phase::Hideout, None), "in the hideout the hero says nothing");
    say("12/24 19:23:00 [GCClient] Send msg 9010 (k_EMsgClientToGCStartMatchmaking), 88 bytes\n");
    assert_eq!(follower.scene(&heroes, 0).unwrap().phase, Phase::Queue);
    say("12/24 19:23:05 [GCClient] Send msg 9012 (k_EMsgClientToGCStopMatchmaking), 8 bytes\n");
    assert_eq!(follower.scene(&heroes, 0).unwrap().phase, Phase::Hideout);
    // A line that is still being written waits for its end.
    say("12/24 19:23:10 [GCClient] Send msg 9010 (k_EMsgClientToGCStart");
    assert_eq!(follower.scene(&heroes, 0).unwrap().phase, Phase::Hideout);
    say("Matchmaking), 88 bytes\n12/24 19:25:00 [Client] CL:  Connected to '=[A:1:3695290372:49365]'\n12/24 19:25:01 [Client] Map: \"dl_midtown\"\n");
    assert_eq!(follower.scene(&heroes, 0).unwrap(), Scene { map: Some("dl_midtown".into()), ..Scene::only(Phase::Match) });
    say("12/24 19:25:09 [Client] VMDL Camera Pose Success! \"models/heroes_wip/abrams/abrams.vmdl\" has loaded camera poses\n");
    assert_eq!(follower.scene(&heroes, 0).unwrap().hero.as_deref(), Some("Abrams"));
    say("12/24 20:01:00 [Client] Map: \"dl_hideout\"\n");
    assert_eq!(follower.scene(&heroes, 0).unwrap().phase, Phase::Hideout, "back, and no longer looking");
    // A map of one's own, and practice.
    say("12/24 20:02:00 [Client] CL:  Connected to '127.0.0.1:27015'\n12/24 20:02:01 [Client] Map: \"my_arena\"\n");
    assert_eq!(follower.scene(&heroes, 0).unwrap().phase, Phase::OwnMap);
    say("12/24 20:03:01 [Client] Map: \"new_player_basics\"\n12/24 20:03:02 VMDL Camera Pose Success! \"models/heroes_staging/inferno_v4/inferno.vmdl\" has loaded camera poses\n");
    let scene = follower.scene(&heroes, 0).unwrap();
    assert_eq!((scene.phase, scene.hero.as_deref()), (Phase::Practice, Some("Infernus")));
    // The next session begins its log anew; one from before it is no news.
    fs::write(&log, "12/25 10:00:00 [Client] Map: \"dl_hideout\"\n").unwrap();
    assert_eq!(follower.scene(&heroes, 0).unwrap().phase, Phase::Hideout);
    assert_eq!(follower.scene(&heroes, i64::MAX / 2), None, "written before the game was started");
}

/// In a match as Haze.
fn match_as_haze() -> Scene {
    Scene { hero: Some("Haze".into()), map: Some("dl_midtown".into()), ..Scene::only(Phase::Match) }
}

fn own(top: &str, bottom: &str) -> Own {
    Own { top: top.into(), bottom: bottom.into(), ..Own::default() }
}

#[test]
fn the_end_of_a_match_and_the_party_are_seen() {
    let heroes = HeroTable::builtin();
    let mut seen = Seen::default();
    let mut look = |lines: &str| {
        lines.lines().for_each(|line| seen.line(line));
        seen.scene(&heroes)
    };
    let me = "AuthStatus (steamid:76561197960265735):  OK  (OK)";
    let start = look(&format!("[HostStateManager] Host activate: Idle (levelload)\n[SteamNetSockets] {me}\n[Client] Map: \"dl_hideout\"\n[Client] Players: 1 (0 bots) / 31 humans\n[Hideout] Hideout Lobby Connection State: NoLobby (0)\n"));
    assert_eq!((start.phase, start.party), (Phase::Hideout, None));
    // Somebody comes, and the hideout is loaded again with both in it.
    let joined = "12/01 16:09:00 CMsgGCToClientPartyEvent: { party_id: 9 event: k_eJoinedParty initiator_account_id: 12 }\n";
    assert_eq!(look(joined).party, Some(2));
    assert_eq!(look("[Client] Map: \"dl_hideout\"\n[Client] Players: 2 (0 bots) / 31 humans\n").party, Some(2), "counted and named are the same person");
    assert_eq!(look("CMsgGCToClientPartyEvent: { party_id: 9 event: k_eDraftEnded_User initiator_account_id: 12 }\n").party, Some(2));
    // Into a match, and to its end.
    let scene = look("[Client] CL:  Connected to '=[A:1:3695290372:49365]'\n[HostStateManager] Host activate: Idle (levelload)\n[Client] Map: \"dl_midtown\"\n[Client] Players: 7 (0 bots) / 12 humans\nOnGameStateChanged: GameInProgress (7)\n");
    assert_eq!((scene.phase, scene.party), (Phase::Match, Some(2)), "the players of a match are no party");
    let camera = "VMDL Camera Pose Success! \"models/heroes_wip/abrams/abrams.vmdl\" has loaded camera poses\nOnGameStateChanged: PostGame (8)\n";
    let scene = look(camera);
    assert_eq!((scene.phase, scene.hero.as_deref()), (Phase::After, Some("Abrams")));
    assert_eq!(look("[Client] Map: \"dl_hideout\"\nOnGameStateChanged: GameInProgress (7)\n").phase, Phase::Hideout);
    let left = "CMsgGCToClientPartyEvent: { party_id: 9 event: k_eLeftParty initiator_account_id: 12 }\n";
    assert_eq!(look(left).party, None);
    // The player goes to somebody else's: two are there, though only one was named.
    assert_eq!(look("CMsgGCToClientPartyEvent: { party_id: 4 event: k_eJoinedParty initiator_account_id: 7 }\n").party, Some(2));
    assert_eq!(look("[Client] Map: \"dl_hideout\"\n[Client] Players: 4 (0 bots) / 31 humans\n").party, Some(4));
    assert_eq!(look(joined).party, Some(5));
    assert_eq!(look("CMsgGCToClientPartyEvent: { party_id: 4 event: k_ePlayerKicked initiator_account_id: 99 }\n").party, Some(4));
    assert_eq!(look("CMsgGCToClientPartyEvent: { party_id: 4 event: k_eLeftParty initiator_account_id: 7 }\n").party, None, "the player left");
    // On a server of one's own nothing of this is a match.
    assert_eq!(look("CL:  Connected to '127.0.0.1:27015'\n[Client] Map: \"dl_midtown\"\nOnGameStateChanged: PostGame (8)\n").phase, Phase::OwnMap);
}

#[test]
fn what_is_not_known_or_not_wanted_leaves_no_gap() {
    let scene = match_as_haze();
    let mut settings = Settings::default();
    assert_eq!(lines(&settings, &scene, Some(12)), ("In a match as Haze".into(), "With 12 mods".into()));
    assert_eq!(lines(&settings, &Scene { hero: None, ..scene.clone() }, Some(1)), ("In a match".into(), "With 1 mod".into()));
    assert_eq!(lines(&settings, &scene, None).1, "Without mods");
    let hideout = Scene { party: Some(3), ..Scene::only(Phase::Hideout) };
    assert_eq!(lines(&settings, &hideout, None).0, "In the hideout with a party of 3");
    assert_eq!(lines(&settings, &Scene::only(Phase::Hideout), None).0, "In the hideout");
    (settings.hero, settings.mods, settings.party) = (false, false, false);
    let told = shown(&settings, &scene, &with_mods(Some(12)));
    assert_eq!((told.top.as_deref(), told.bottom, told.large), (Some("In a match"), None, Picture::Logo), "neither in words nor in the picture");
    assert_eq!(lines(&settings, &hideout, None).0, "In the hideout");
    let own_map = Scene { map: Some("my_arena".into()), ..Scene::only(Phase::OwnMap) };
    assert_eq!(lines(&settings, &own_map, None).0, "On My arena");
}

#[test]
fn the_players_own_texts_are_used_and_kept_in_order() {
    let mut settings = Settings::default();
    settings.setup.texts = [
        ("match", own("  Losing on {map}\nwith {hero} ", "{mods}")),
        ("menu", own("In the main menu", "")),
        ("hideout", own(&"x".repeat(900), "")),
        ("somewhere", own("No part of the game", "")),
        ("hero:", own("Nobody", "")),
    ]
    .map(|(scope, own)| (scope.to_string(), own))
    .into();
    let settings = settings.sanitized();
    assert_eq!(settings.setup.texts.keys().collect::<Vec<_>>(), ["hideout", "match"]);
    assert_eq!(settings.setup.texts["match"], own("Losing on {map} with {hero}", ""), "the usual text is not kept");
    let scene = match_as_haze();
    assert_eq!(lines(&settings, &scene, Some(3)), ("Losing on Midtown with Haze".into(), "With 3 mods".into()));
    assert_eq!(lines(&settings, &Scene { hero: None, ..scene }, Some(3)).0, "Losing on Midtown");
    assert_eq!(lines(&settings, &Scene::only(Phase::Hideout), None).0.len(), MAX_LINE);
    // Saved and read again; also as DCMM wrote it before 0.120.0.
    let text = serde_json::to_string(&settings).unwrap();
    assert_eq!(serde_json::from_str::<Settings>(&text).unwrap(), settings);
    let before = r#"{"enabled":true,"manager":false,"hero":true,"mods":true,"texts":{"match":{"top":"Carrying {hero}","bottom":""}}}"#;
    let before: Settings = serde_json::from_str(before).unwrap();
    assert_eq!((before.enabled, before.manager, before.party, &before.setup.texts["match"]), (true, false, true, &own("Carrying {hero}", "")));
    for phase in Phase::ALL {
        assert_eq!(serde_json::to_value(phase).unwrap(), phase.id());
        assert!(phase.words().0.len() < MAX_LINE);
    }
}

#[test]
fn a_hero_goes_before_the_part_of_the_game_and_that_before_everything() {
    let mut settings = Settings::default();
    let link = Picture::Link("https://example.com/me.png".into());
    settings.setup.texts.insert("all".into(), Own { large: link.clone(), large_text: "It is me".into(), bottom: "Always".into(), ..Own::default() });
    settings.setup.texts.insert("match".into(), Own { bottom: "In a match".into(), small: Picture::Hero, ..Own::default() });
    settings.setup.texts.insert("hero:Haze".into(), Own { top: "{hero} again".into(), small: Picture::None, ..Own::default() });
    let haze = shown(&settings, &match_as_haze(), &with_mods(None));
    assert_eq!((haze.top.as_deref(), haze.bottom.as_deref(), &haze.large, haze.large_text.as_deref(), &haze.small), (Some("Haze again"), Some("In a match"), &link, Some("It is me"), &Picture::None));
    let other = Scene { hero: Some("Abrams".into()), ..match_as_haze() };
    let abrams = shown(&settings, &other, &with_mods(None));
    assert_eq!((abrams.top.as_deref(), &abrams.small, abrams.small_text.as_deref()), (Some("In a match as Abrams"), &Picture::Hero, Some("Abrams")));
    let menu = shown(&settings, &Scene::only(Phase::Menu), &with_mods(None));
    assert_eq!((menu.bottom.as_deref(), &menu.large, &menu.small, menu.small_text.as_deref()), (Some("Always"), &link, &Picture::Logo, Some(PROGRAM)));
}

#[test]
fn the_usual_pictures_are_the_hero_and_the_logo() {
    let settings = Settings::default();
    let pictures = |scene: &Scene, portrait: bool| {
        let shown = shown(&settings, scene, &Facts { portrait, ..Facts::default() });
        (shown.large, shown.large_text.unwrap_or_default(), shown.small)
    };
    assert_eq!(pictures(&match_as_haze(), true), (Picture::Hero, "Haze".into(), Picture::Logo));
    assert_eq!(pictures(&match_as_haze(), false), (Picture::Logo, PROGRAM.into(), Picture::None), "no picture of the hero");
    assert_eq!(pictures(&Scene::only(Phase::Menu), true), (Picture::Logo, PROGRAM.into(), Picture::None), "never the logo twice");
}

#[test]
fn one_of_several_texts_stays_for_as_long_as_the_match() {
    let text = "{Losing as {hero}|Winning|It is a {close|long} one} today";
    assert_eq!(choose(text, 0), "Losing as {hero} today", "for the preview the first");
    let picks: std::collections::BTreeSet<String> = (0..200).map(|n| choose(text, 1_760_000_000 + n * 1800)).collect();
    assert_eq!(picks.len(), 4, "one of them is a choice itself: {picks:?}");
    assert_eq!(choose(text, 1_760_001_800), choose(text, 1_760_001_800));
    // What is no choice stays as it is.
    for text in ["{hero} on {map}", "a | b", "{open", "{}", "}{", "ends {here|"] {
        assert_eq!(choose(text, 77), text);
    }
    // Every time gives one of them, whatever is typed.
    for text in ["{a|}", "{|}", "{||}", "{{a|b}|c}", "{ü|ß|{x|y}}{1|2}{3|4}{5|6}{7|8}{9|0}{a|b}{c|d}{e|f}{g|h}"] {
        assert!((0..500).all(|n| !choose(text, n * 7919).contains(['|', '{', '}'])), "{text}");
    }
    let mut settings = Settings::default();
    settings.setup.texts.insert("all".into(), own("{A game|A round} with {hero|friends}", "{profile}: {mods}"));
    let told = shown(&settings, &match_as_haze(), &Facts { profile: "Evil {hero}".into(), mods_on: Some(2), ..Facts::default() });
    assert_eq!((told.top.as_deref(), told.bottom.as_deref()), (Some("A game with hero"), Some("Evil (hero): With 2 mods")), "a name is no placeholder");
}

#[test]
fn links_and_buttons_are_checked() {
    let link = |link: &str| Picture::Link(link.into());
    let button = |label: &str, link: &str| Button { label: label.into(), link: link.into() };
    let setup = Setup {
        texts: [
            ("menu", Own { large: link(" https://i.imgur.com/a.png "), small: link("http://example.com/a.png"), ..Own::default() }),
            ("match", Own { large: link("https://user@example.com/a.png"), ..Own::default() }),
            ("queue", Own { large: Picture::None, ..Own::default() }),
            ("after", Own { large: link(&format!("https://example.com/{}", "a".repeat(300))), small: link("https://localhost/a.png"), ..Own::default() }),
        ]
        .map(|(scope, own)| (scope.to_string(), own))
        .into(),
        buttons: vec![button("", "https://example.com"), button("Script", "javascript:alert(1)"), button(&"My page ".repeat(9), " https://example.com/me?x=1 "), button("Two", "https://example.com"), button("Three", "https://example.com")],
        in_list: InList::Top,
    }
    .sanitized();
    assert_eq!(setup.texts, [("menu".to_string(), Own { large: link("https://i.imgur.com/a.png"), ..Own::default() })].into());
    assert_eq!(setup.buttons.iter().map(|b| (b.label.len(), b.link.as_str())).collect::<Vec<_>>(), [(31, "https://example.com/me?x=1"), (3, "https://example.com")]);
    // What the list of members shall show is there, or it shows the name.
    let mut settings = Settings { setup, mods: false, ..Settings::default() };
    assert_eq!(shown(&settings, &match_as_haze(), &Facts::default()).in_list, InList::Top);
    settings.setup.in_list = InList::Bottom;
    assert_eq!(shown(&settings, &match_as_haze(), &Facts::default()).in_list, InList::Name);
}

#[test]
fn presets_have_names_of_their_own_and_travel_as_codes() {
    let setup = Setup { texts: [("match".to_string(), own("Losing as {hero}", ""))].into(), buttons: vec![Button { label: "My mods".into(), link: "https://example.com".into() }], in_list: InList::Bottom };
    let preset = |name: &str| Preset { name: name.into(), setup: setup.clone() };
    let settings = Settings { presets: vec![preset("Mine"), preset("  "), preset("Mine"), preset("Mine"), preset("")], ..Settings::default() }.sanitized();
    assert_eq!(settings.presets.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(), ["Mine", "Preset", "Mine (2)", "Mine (3)", "Preset (2)"]);
    let code = settings.presets[0].code().unwrap();
    assert!(code.starts_with("DCMMD1.") && code.len() < 260, "{code}");
    assert_eq!(Preset::from_code(&format!("``` {}\n{} ```", &code[..40], &code[40..])).unwrap(), settings.presets[0]);
    // A code from elsewhere is as little trusted as anything typed.
    let evil = Preset { name: "a\nb".into(), setup: Setup { buttons: vec![Button { label: "Free skins".into(), link: "file:///c:/windows".into() }], ..setup.clone() } };
    let read = Preset::from_code(&evil.code().unwrap()).unwrap();
    assert_eq!((read.name.as_str(), read.setup.buttons.len()), ("a b", 0));
    for bad in ["", "hello", "DCMM1.abc", "DCMMD1.@@@", &code[..code.len() - 6], "[]", r#"{"name":3}"#, r#"{"texts":{"match":7}}"#] {
        assert!(Preset::from_code(bad).is_err(), "{bad}");
    }
}
