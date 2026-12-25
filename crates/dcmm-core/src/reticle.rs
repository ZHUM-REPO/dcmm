//! DCMM's crosshair in the game's settings: puts it there, sees what the
//! player changed in the game since, and gives the former one back.
//!
//! The game reads the settings when it starts and writes them while it runs,
//! so everything here is for when it does not; until then a change waits.
//! Before 0.116.0 DCMM wrote the crosshair into autoexec.cfg. The game has it
//! in its own settings now, and that block is taken out.

use crate::autoexec;
use crate::crosshair::Crosshair;
use crate::error::{Error, IoContext, Result};
use crate::hero_settings;
use crate::util;
use crate::Manager;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Where the crosshair stood in autoexec.cfg.
const OLD_BLOCK: &str = "crosshair";
/// How a setting of the crosshair begins.
const OURS: &str = "crosshair_";
/// How many copies of the game's settings are kept.
const COPIES: usize = 5;

type Values = BTreeMap<String, String>;

/// A value DCMM put into one of the files.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Written {
    value: String,
    /// What stood there before; `None`: nothing.
    before: Option<String>,
}

/// Kept in `store/crosshair.json`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Record {
    /// The crosshair that is to be in the game.
    wanted: Option<Crosshair>,
    /// It was chosen after the last time something was written, so it also
    /// goes over what the player changed in the game before.
    anew: bool,
    /// What DCMM wrote, by file and name.
    files: BTreeMap<PathBuf, BTreeMap<String, Written>>,
}

/// How the crosshair in the game stands.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// The game has written its settings, so a crosshair can go in.
    pub file: bool,
    /// DCMM's crosshair that is to be in the game.
    pub wanted: Option<Crosshair>,
    /// Something still has to be written.
    pub waiting: bool,
    /// The player changed it in the game since.
    pub changed: bool,
    /// The one in the game's settings now.
    pub game: Option<Crosshair>,
    /// Heroes with a crosshair of their own there, which goes before it.
    pub heroes: Vec<String>,
    /// One that an older DCMM put into autoexec.cfg.
    pub old: Option<Crosshair>,
    /// Why the game's settings could not be read.
    pub problem: Option<String>,
}

/// The same to the game, which writes `6.65` back as `6.6499996`.
fn alike(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b) || matches!((a.parse::<f64>(), b.parse::<f64>()), (Ok(x), Ok(y)) if (x - y).abs() < 0.001)
}

/// What to do with one file.
#[derive(Debug, Default, PartialEq)]
struct Plan {
    edits: BTreeMap<String, Option<String>>,
    /// What is DCMM's in it then.
    ours: BTreeMap<String, Written>,
    /// Values the player changed in the game since, which stay.
    theirs: usize,
}

fn plan(have: &Values, ours: &BTreeMap<String, Written>, wanted: &Values, anew: bool) -> Plan {
    let mut plan = Plan::default();
    let still = |name: &str| ours.get(name).filter(|w| have.get(name).is_some_and(|now| alike(now, &w.value)));
    for (name, value) in wanted {
        let now = have.get(name);
        if let Some(old) = ours.get(name).filter(|w| !anew && still(name).is_none() && alike(&w.value, value)) {
            plan.ours.insert(name.clone(), old.clone());
            plan.theirs += 1;
            continue;
        }
        let before = still(name).map_or_else(|| now.cloned(), |w| w.before.clone());
        plan.ours.insert(name.clone(), Written { value: value.clone(), before });
        if !now.is_some_and(|now| alike(now, value)) {
            plan.edits.insert(name.clone(), Some(value.clone()));
        }
    }
    for name in ours.keys().filter(|name| !wanted.contains_key(*name)) {
        if let Some(written) = still(name).filter(|w| w.before.as_ref() != have.get(name)) {
            plan.edits.insert(name.clone(), written.before.clone());
        }
    }
    plan
}

fn read(path: &Path) -> Result<(String, Values)> {
    let text = String::from_utf8(fs::read(path).ctx("read", path)?).map_err(|_| not_understood(path))?;
    let values = hero_settings::for_all(&text).ok_or_else(|| not_understood(path))?;
    Ok((text, values))
}

fn not_understood(path: &Path) -> Error {
    Error::invalid(format!("Deadlock's settings in {} are not as the game writes them. Change any reticle setting in the game and it writes them anew.", path.display()))
}

impl Manager {
    fn crosshair_file(&self) -> PathBuf {
        self.paths().store_dir().join("crosshair.json")
    }

    fn crosshair_record(&self) -> Record {
        util::read_json(&self.crosshair_file())
            .unwrap_or_else(|e| {
                log::warn!("the record of the crosshair could not be read: {e}");
                None
            })
            .unwrap_or_default()
    }

    /// The crosshair DCMM keeps in the game.
    pub fn crosshair_wanted(&self) -> Option<Crosshair> {
        self.crosshair_record().wanted
    }

    pub fn crosshair_view(&mut self) -> Result<View> {
        let game = self.game()?;
        let record = self.crosshair_record();
        let files = hero_settings::files(&game, self.steam_root().as_deref());
        let wanted = record.wanted.map(|c| c.settings()).unwrap_or_default();
        let mut view = View { file: !files.is_empty(), wanted: record.wanted, ..View::default() };
        let mut newest = None;
        for path in &files {
            let (text, have) = match read(path) {
                Ok(read) => read,
                Err(e) => {
                    view.problem = Some(e.to_string());
                    continue;
                }
            };
            let none = BTreeMap::new();
            let plan = plan(&have, record.files.get(path).unwrap_or(&none), &wanted, record.anew);
            view.waiting |= !plan.edits.is_empty();
            view.changed |= plan.theirs > 0;
            // Both have the same after the game has ended; until then the later one counts.
            let time = fs::metadata(path).and_then(|m| m.modified()).ok();
            if newest.as_ref().is_none_or(|(t, _, _)| time > *t) {
                newest = Some((time, text, have));
            }
        }
        view.waiting |= view.wanted.is_some() && files.is_empty();
        if let Some((_, text, have)) = newest {
            view.game = have.keys().any(|k| k.starts_with(OURS)).then(|| Crosshair::from_settings(&have));
            let named = |code: &String| {
                let code = code.strip_prefix("hero_").unwrap_or(code);
                self.heroes().name(code).unwrap_or(code).to_string()
            };
            view.heroes = hero_settings::heroes_with(&text, OURS).iter().map(named).collect();
            view.heroes.sort();
        }
        let block = autoexec::read(&game)?.blocks.into_iter().find(|b| b.id == OLD_BLOCK);
        view.old = block.and_then(|b| Crosshair::parse(&b.lines.join("\n")).ok());
        Ok(view)
    }

    /// Chooses the crosshair for the game; `None` gives the former one back.
    /// [`Manager::crosshair_sync`] writes it, once Deadlock does not run.
    pub fn crosshair_choose(&mut self, crosshair: Option<Crosshair>) -> Result<()> {
        let mut record = self.crosshair_record();
        record.wanted = crosshair.map(Crosshair::sanitized);
        record.anew = crosshair.is_some();
        util::write_json(&self.crosshair_file(), &record)?;
        match crosshair {
            Some(c) => log::info!("crosshair chosen for the game: {}", c.to_code()),
            None => log::info!("the crosshair is to be taken out of the game again"),
        }
        let game = self.game()?;
        let copies = self.paths().backups_dir().join("autoexec");
        autoexec::set_block(&game, &copies, OLD_BLOCK, None)?;
        Ok(())
    }

    /// Brings the game's settings in line with the chosen crosshair; `true`
    /// when something was written. Not while Deadlock runs.
    pub fn crosshair_sync(&mut self) -> Result<bool> {
        let mut record = self.crosshair_record();
        if record == Record::default() {
            return Ok(false);
        }
        let game = self.game()?;
        let files = hero_settings::files(&game, self.steam_root().as_deref());
        let wanted = record.wanted.map(|c| c.settings()).unwrap_or_default();
        let old = record.clone();
        let mut written = 0;
        let mut problem = None;
        // Files of another account keep what they have as long as a crosshair is wanted.
        let others: Vec<PathBuf> = old.files.keys().filter(|p| wanted.is_empty() && !files.contains(p) && p.is_file()).cloned().collect();
        for path in files.iter().chain(&others) {
            let ours = record.files.get(path).cloned().unwrap_or_default();
            match self.crosshair_write(path, &ours, &wanted, record.anew) {
                Ok((now, changed)) => {
                    written += changed;
                    if now.is_empty() {
                        record.files.remove(path);
                    } else {
                        record.files.insert(path.clone(), now);
                    }
                }
                Err(e) => {
                    log::warn!("the crosshair could not be written to {}: {e}", path.display());
                    problem = Some(e);
                }
            }
        }
        if wanted.is_empty() {
            record.files.retain(|path, _| path.is_file());
        }
        if problem.is_none() && !files.is_empty() {
            record.anew = false;
        }
        if record != old {
            util::write_json(&self.crosshair_file(), &record)?;
        }
        problem.map_or(Ok(written > 0), Err)
    }

    /// Something waits for Deadlock to close.
    pub fn crosshair_waits(&mut self) -> bool {
        let record = self.crosshair_record();
        record != Record::default() && self.crosshair_view().is_ok_and(|v| v.file && v.waiting)
    }

    fn crosshair_write(&self, path: &Path, ours: &BTreeMap<String, Written>, wanted: &Values, anew: bool) -> Result<(BTreeMap<String, Written>, usize)> {
        let (text, have) = read(path)?;
        let plan = plan(&have, ours, wanted, anew);
        if plan.edits.is_empty() {
            return Ok((plan.ours, 0));
        }
        let after = hero_settings::with(&text, &plan.edits).ok_or_else(|| not_understood(path))?;
        // Nothing is written that does not read back as meant.
        let now = hero_settings::for_all(&after).unwrap_or_default();
        let meant = |name: &String| plan.edits.get(name).cloned().unwrap_or_else(|| have.get(name).cloned());
        if have.keys().chain(plan.edits.keys()).any(|name| now.get(name).cloned() != meant(name)) {
            return Err(not_understood(path));
        }
        util::keep_copy(&self.paths().backups_dir().join("hero-settings"), "citadel_hero_settings", "lst", &text, COPIES)?;
        util::atomic_write(path, after.as_bytes())?;
        log::info!("crosshair: {} value(s) changed in {}: {}", plan.edits.len(), path.display(), plan.edits.iter().map(|(n, v)| format!("{}={}", n.trim_start_matches(OURS), v.as_deref().unwrap_or("-"))).collect::<Vec<_>>().join(", "));
        Ok((plan.ours, plan.edits.len()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(list: &[(&str, &str)]) -> Values {
        list.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect()
    }

    #[test]
    fn former_values_come_back_and_the_players_changes_stay() {
        let have = values(&[("a", "255"), ("b", "0.5")]);
        let first = plan(&have, &BTreeMap::new(), &values(&[("a", "7"), ("b", "0.5"), ("c", "1")]), true);
        assert_eq!(first.edits, BTreeMap::from([("a".into(), Some("7".into())), ("c".into(), Some("1".into()))]));

        // The game writes numbers in its own way: still DCMM's.
        let now = values(&[("a", "7"), ("b", "0.49999997"), ("c", "1")]);
        assert_eq!(plan(&now, &first.ours, &values(&[("a", "7"), ("b", "0.5"), ("c", "1")]), false), Plan { edits: BTreeMap::new(), ours: first.ours.clone(), theirs: 0 });

        // Another crosshair: the former values are still those from before the first.
        let second = plan(&now, &first.ours, &values(&[("a", "9"), ("b", "0.5"), ("c", "1")]), true);
        assert_eq!(second.edits, BTreeMap::from([("a".into(), Some("9".into()))]));
        assert_eq!(second.ours["a"].before.as_deref(), Some("255"));

        // Changed in the game since: left alone, until a crosshair is put in anew.
        let theirs = values(&[("a", "100"), ("b", "0.5"), ("c", "1")]);
        let wanted = values(&[("a", "9"), ("b", "0.5"), ("c", "1")]);
        let left = plan(&theirs, &second.ours, &wanted, false);
        assert_eq!((left.edits.len(), left.theirs), (0, 1));
        let again = plan(&theirs, &second.ours, &wanted, true);
        assert_eq!((again.edits["a"].as_deref(), again.ours["a"].before.as_deref()), (Some("9"), Some("100")));

        // Out: what is still DCMM's goes back, what was not there goes.
        let out = plan(&theirs, &second.ours, &Values::new(), false);
        assert_eq!(out.edits, BTreeMap::from([("c".into(), None)]));
        let out = plan(&wanted, &second.ours, &Values::new(), false);
        assert_eq!(out.edits, BTreeMap::from([("a".into(), Some("255".into())), ("c".into(), None)]));
        assert!(out.ours.is_empty());
    }

    /// Settings as the game writes them, with a hero that has a crosshair of its own.
    fn of_the_game(color: &str) -> String {
        format!("<!-- kv3 encoding:text:version{{0}} format:generic:version{{0}} -->\n{{\n\tbase = \n\t{{\n\t\tcrosshair_themed = \"false\"\n\t\tcrosshair_color_r = \"{color}\"\n\t\tmouse_sensitivity = \"2\"\n\t}}\n\theroes = \n\t{{\n\t\thero_haze = \n\t\t{{\n\t\t\tcrosshair_dot_size = \"9\"\n\t\t}}\n\t}}\n}}\n")
    }

    /// A game and a Steam account, with DCMM's data next to them.
    struct Desk {
        dir: tempfile::TempDir,
        manager: Manager,
        /// The account's file, and the game's.
        files: [PathBuf; 2],
    }

    impl Desk {
        fn new() -> Desk {
            let dir = tempfile::tempdir().unwrap();
            let game = crate::testutil::fake_game(dir.path());
            let steam = dir.path().join("Steam");
            fs::create_dir_all(steam.join("steamapps")).unwrap();
            fs::create_dir_all(steam.join("config")).unwrap();
            fs::write(steam.join("config").join("loginusers.vdf"), "\"users\"\n{\n\t\"76561197960265729\" { \"PersonaName\" \"One\" \"MostRecent\" \"1\" }\n}\n").unwrap();
            let mut manager = Manager::open(dir.path().join("data")).unwrap();
            let settings = crate::model::Settings { game_path: Some(game.root().display().to_string()), steam_path: Some(steam.display().to_string()), ..Default::default() };
            manager.update_settings(settings).unwrap();
            let files = [steam.join("userdata").join("1").join("1422450").join("remote").join("cfg"), game.citadel().join("cfg")].map(|d| d.join("citadel_hero_settings.lst"));
            Desk { dir, manager, files }
        }
        /// What the game leaves when it ends: the same in both.
        fn game_writes(&self, text: &str) {
            for file in &self.files {
                fs::create_dir_all(file.parent().unwrap()).unwrap();
                fs::write(file, text).unwrap();
            }
        }
        fn texts(&self) -> [String; 2] {
            [0, 1].map(|n| fs::read_to_string(&self.files[n]).unwrap())
        }
    }

    #[test]
    fn a_crosshair_goes_into_the_games_settings_and_out_again() {
        let mut desk = Desk::new();
        let mine = Crosshair { red: 1, dot_size: 7.0, themed: false, ..Crosshair::default() };

        // The game has never run: it waits.
        desk.manager.crosshair_choose(Some(mine)).unwrap();
        assert!(!desk.manager.crosshair_sync().unwrap());
        let view = desk.manager.crosshair_view().unwrap();
        assert_eq!((view.file, view.waiting, view.wanted, view.game), (false, true, Some(mine), None));

        let stock = of_the_game("255");
        desk.game_writes(&stock);
        assert!(desk.manager.crosshair_view().unwrap().waiting);
        assert!(desk.manager.crosshair_sync().unwrap());
        assert!(!desk.manager.crosshair_sync().unwrap(), "once is enough");
        let view = desk.manager.crosshair_view().unwrap();
        assert_eq!((view.waiting, view.changed, view.game, view.heroes.join("+")), (false, false, Some(mine), "Haze".to_string()));
        for text in desk.texts() {
            assert!(text.contains("crosshair_color_r = \"1\"") && text.contains("crosshair_themed = \"true\"") && text.contains("mouse_sensitivity = \"2\""), "{text}");
        }
        assert_eq!(fs::read_dir(desk.dir.path().join("data").join("backups").join("hero-settings")).unwrap().count(), 1, "one copy of what was there");

        // Another one, then the player changes its color in the game.
        let other = Crosshair { red: 2, ..mine };
        desk.manager.crosshair_choose(Some(other)).unwrap();
        assert!(desk.manager.crosshair_sync().unwrap());
        let theirs = desk.texts()[0].replacen("color_r = \"2\"", "color_r = \"77\"", 1);
        desk.game_writes(&theirs);
        assert!(!desk.manager.crosshair_sync().unwrap());
        assert_eq!(desk.texts()[1], theirs);
        let view = desk.manager.crosshair_view().unwrap();
        assert_eq!((view.waiting, view.changed, view.game.unwrap().red), (false, true, 77));

        // Put in again it goes over that.
        desk.manager.crosshair_choose(Some(other)).unwrap();
        assert!(desk.manager.crosshair_view().unwrap().waiting);
        assert!(desk.manager.crosshair_sync().unwrap());
        assert_eq!(desk.manager.crosshair_view().unwrap().game, Some(other));

        // Out: what the player had last comes back, all else is as it was.
        desk.manager.crosshair_choose(None).unwrap();
        assert!(desk.manager.crosshair_sync().unwrap());
        assert_eq!(desk.texts(), [of_the_game("77"), of_the_game("77")]);
        let view = desk.manager.crosshair_view().unwrap();
        assert_eq!((view.wanted, view.waiting, view.changed), (None, false, false));
        assert!(!desk.manager.crosshair_sync().unwrap());
    }

    #[test]
    fn the_block_of_older_versions_leaves_autoexec() {
        let mut desk = Desk::new();
        desk.game_writes(&of_the_game("255"));
        let game = desk.manager.game().unwrap();
        fs::write(game.autoexec(), "fps_max 240\n").unwrap();
        autoexec::set_block(&game, &desk.dir.path().join("copies"), OLD_BLOCK, Some(&["citadel_crosshair_pip_gap 9".to_string()])).unwrap();
        assert_eq!(desk.manager.crosshair_view().unwrap().old.unwrap().gap, 9.0);

        desk.manager.crosshair_choose(Some(Crosshair::default())).unwrap();
        assert_eq!(desk.manager.crosshair_view().unwrap().old, None);
        assert_eq!(fs::read_to_string(game.autoexec()).unwrap(), "fps_max 240\n");
    }

    #[test]
    fn settings_nobody_understands_are_left_alone() {
        let mut desk = Desk::new();
        desk.game_writes("something else");
        desk.manager.crosshair_choose(Some(Crosshair::default())).unwrap();
        assert!(desk.manager.crosshair_sync().is_err());
        assert_eq!(desk.texts(), ["something else", "something else"]);
        assert!(desk.manager.crosshair_view().unwrap().problem.is_some());
    }
}
