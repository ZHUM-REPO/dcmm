//! The configs that are kept, which one is in the game, and what it was before.

use super::*;

// ---------------------------------------------------------------------------
// The player's configs
// ---------------------------------------------------------------------------

/// Kept in `store/performance.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Saved {
    configs: Vec<Config>,
    /// The one that belongs into the game's file.
    active: Option<String>,
}

/// Whether the chosen config is in the game's file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum InGame {
    /// No config is chosen and none is in the file.
    None,
    Yes,
    /// The file is not as it should be: it was just chosen, or the game was
    /// updated since.
    No,
}

/// What the Performance page shows.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    /// Newest first.
    pub configs: Vec<Config>,
    pub active: Option<String>,
    pub in_game: InGame,
    /// Settings the active config changes in this version of the game.
    pub written: usize,
    /// Settings it has that the file has no place for.
    pub skipped: Vec<String>,
    /// Why the game's file could not be looked at.
    pub problem: Option<String>,
    /// How its video settings stand.
    pub video: VideoView,
    /// What was changed in the game's file outside DCMM since it last looked.
    pub outside: Option<super::Outside>,
}

/// A change to a kept config; what is `None` stays.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Change {
    pub name: Option<String>,
    pub author: Option<String>,
    pub engine_on: Option<bool>,
    pub off: Option<Vec<String>>,
    pub settings: Option<Vec<Setting>>,
    pub engine: Option<Vec<EngineSetting>>,
    pub video: Option<Vec<Setting>>,
    pub video_on: Option<bool>,
}

/// How many steps the history goes back.
pub(super) const HISTORY: usize = 40;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Done {
    Added,
    Used,
    TurnedOff,
    Changed,
    Removed,
}

/// Something that was done with the configs, kept so it can be undone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Past {
    id: String,
    at: i64,
    done: Done,
    /// The config it was done with, as it was before.
    config: Config,
    /// Where that one stood in the list.
    place: usize,
    /// The config that was in use before.
    active: Option<String>,
    /// For a change: what it did to the settings.
    #[serde(default)]
    diffs: Vec<Diff>,
}

/// A setting that a change gave another value; `None` is a setting that is
/// not there, or left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Diff {
    pub name: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

/// A step of the history as the page shows it, newest first.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    pub id: String,
    pub at: i64,
    pub done: Done,
    pub name: String,
    pub diffs: Vec<Diff>,
    /// The config is still among the kept ones.
    pub kept: bool,
    /// The config is as it was before this step, so there is nothing to
    /// bring back.
    pub same: bool,
}

/// What a config writes: the settings that are on, by name.
fn in_force(config: &Config) -> BTreeMap<String, (String, String)> {
    let settings = config.settings.iter().filter(|s| config.is_on(&s.name)).map(|s| (s.name.clone(), s.value.clone()));
    let engine = config.engine.iter().filter(|s| config.engine_on && config.is_on(&s.name())).map(|s| (s.name(), s.value.clone()));
    let video = config.video_wanted().into_iter().map(|s| (s.video_name(), s.value));
    settings.chain(engine).chain(video).map(|(name, value)| (name.to_ascii_lowercase(), (name, value))).collect()
}

pub(super) fn diffs(before: &Config, after: &Config) -> Vec<Diff> {
    let (old, new) = (in_force(before), in_force(after));
    let names: std::collections::BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    names
        .into_iter()
        .filter(|n| old.get(*n).map(|v| &v.1) != new.get(*n).map(|v| &v.1))
        .map(|n| Diff { name: new.get(n).or(old.get(n)).expect("it is in one of them").0.clone(), before: old.get(n).map(|v| v.1.clone()), after: new.get(n).map(|v| v.1.clone()) })
        .collect()
}

/// Every name and value of a config can stand in the game's file.
fn writable(config: &Config) -> Result<()> {
    let bad = config
        .settings
        .iter()
        .chain(&config.video)
        .find(|s| !is_name(&s.name) || !is_value(&s.value))
        .map(|s| s.name.clone())
        .or_else(|| config.engine.iter().find(|s| s.path.len() < 2 || !s.path.iter().all(|p| is_name_of_part(p)) || !is_value(&s.value)).map(EngineSetting::name));
    match bad {
        Some(name) => Err(Error::invalid(format!("\"{name}\" cannot be written into the game's file with that value."))),
        None if config.settings.len() + config.engine.len() + config.video.len() > MAX_SETTINGS => Err(Error::invalid("A performance config cannot have that many settings.")),
        None => Ok(()),
    }
}

/// What the changed settings of a config came with: known from before, or
/// the value they had until this change.
pub(super) fn came(before: &Config, now: &Config) -> BTreeMap<String, String> {
    let values = |c: &Config| -> BTreeMap<String, String> { c.settings.iter().map(|s| (s.name.clone(), s.value.clone())).chain(c.engine.iter().map(|s| (s.name(), s.value.clone()))).chain(c.video.iter().map(|s| (s.video_name(), s.value.clone()))).collect() };
    let old = values(before);
    values(now)
        .into_iter()
        .filter_map(|(name, value)| {
            let first = before.came.get(&name).or_else(|| old.get(&name))?;
            (*first != value).then(|| (name, first.clone()))
        })
        .collect()
}

impl Manager {
    fn perf_file(&self) -> std::path::PathBuf {
        self.paths.store_dir().join("performance.json")
    }

    fn perf_saved(&self) -> Saved {
        util::read_json(&self.perf_file())
            .unwrap_or_else(|e| {
                log::warn!("the saved performance configs could not be read: {e}");
                None
            })
            .unwrap_or_default()
    }

    fn perf_save(&self, saved: &Saved) -> Result<()> {
        util::write_json(&self.perf_file(), saved)
    }

    fn perf_history_file(&self) -> std::path::PathBuf {
        self.paths.store_dir().join("performance-history.json")
    }

    /// Oldest first.
    fn perf_past(&self) -> Vec<Past> {
        util::read_json(&self.perf_history_file())
            .unwrap_or_else(|e| {
                log::warn!("the history of the performance configs could not be read: {e}");
                None
            })
            .unwrap_or_default()
    }

    /// Notes what is about to be done with a config. Without the note there
    /// is no undo, but that is no reason to stop.
    fn perf_note(&self, done: Done, config: &Config, place: usize, active: Option<&str>, diffs: Vec<Diff>) {
        let mut past = self.perf_past();
        past.push(Past { id: util::new_id("step"), at: util::now_unix(), done, config: config.clone(), place, active: active.map(str::to_string), diffs });
        let over = past.len().saturating_sub(HISTORY);
        past.drain(..over);
        if let Err(e) = util::write_json(&self.perf_history_file(), &past) {
            log::warn!("the history of the performance configs could not be written: {e}");
        }
    }

    /// What was done with the configs, newest first.
    pub fn perf_history(&self) -> Vec<Step> {
        let saved = self.perf_saved();
        self.perf_past()
            .into_iter()
            .rev()
            .map(|p| {
                let now = saved.configs.iter().find(|c| c.id == p.config.id);
                Step { kept: now.is_some(), same: now.is_some_and(|c| c.settings == p.config.settings && diffs(c, &p.config).is_empty()), id: p.id, at: p.at, done: p.done, name: p.config.name, diffs: p.diffs }
            })
            .collect()
    }

    /// Takes the last step back. What it was, for the message.
    pub fn perf_undo(&mut self) -> Result<Step> {
        let step = self.perf_history().into_iter().next().ok_or_else(|| Error::invalid("There is nothing to undo."))?;
        let mut past = self.perf_past();
        let last = past.pop().ok_or_else(|| Error::invalid("There is nothing to undo."))?;
        let mut saved = self.perf_saved();
        let at = saved.configs.iter().position(|c| c.id == last.config.id);
        match (last.done, at) {
            (Done::Added, Some(at)) => {
                saved.configs.remove(at);
            }
            (Done::Changed, Some(at)) => saved.configs[at] = last.config.clone(),
            (Done::Changed | Done::Removed, None) => saved.configs.insert(last.place.min(saved.configs.len()), last.config.clone()),
            _ => {}
        }
        // A change does not touch which one is in use.
        if last.done != Done::Changed {
            saved.active = last.active.clone();
        }
        saved.active = saved.active.filter(|id| saved.configs.iter().any(|c| &c.id == id));
        log::info!("performance configs: took back that \"{}\" was {:?}", last.config.name, last.done);
        self.perf_save(&saved)?;
        util::write_json(&self.perf_history_file(), &past)?;
        Ok(step)
    }

    /// Gives a config the settings it had before a step of the history, or
    /// brings a deleted one back. This is a step of its own.
    pub fn perf_back(&mut self, step: &str) -> Result<Config> {
        let past = self.perf_past().into_iter().find(|p| p.id == step).ok_or_else(|| Error::invalid("This step is no longer in the history."))?;
        let mut saved = self.perf_saved();
        let config = match saved.configs.iter_mut().find(|c| c.id == past.config.id) {
            Some(now) => {
                let before = now.clone();
                // Its name and author stay as they are today.
                *now = Config { name: now.name.clone(), author: now.author.clone(), ..past.config };
                let now = now.clone();
                let place = saved.configs.iter().position(|c| c.id == now.id).unwrap_or(0);
                self.perf_note(Done::Changed, &before, place, saved.active.as_deref(), diffs(&before, &now));
                now
            }
            None => {
                self.perf_note(Done::Added, &past.config, 0, saved.active.as_deref(), Vec::new());
                saved.configs.insert(past.place.min(saved.configs.len()), past.config.clone());
                past.config
            }
        };
        log::info!("performance config \"{}\" is back as it was: {} setting(s)", config.name, config.settings.len());
        self.perf_save(&saved)?;
        Ok(config)
    }

    /// The configs, and how the chosen one stands in the game's file.
    pub fn perf_view(&mut self) -> View {
        let saved = self.perf_saved();
        let chosen = saved.active.as_ref().and_then(|id| saved.configs.iter().find(|c| &c.id == id));
        let looked = self.game().and_then(|game| gameinfo::text_of(&game)).and_then(|text| match chosen {
            Some(config) => apply(&text, config).map(|done| (done.text == text, done.written, done.skipped)),
            None => Ok((applied(&text).is_none(), 0, Vec::new())),
        });
        let (in_game, written, skipped, problem) = match looked {
            Ok((true, written, skipped)) => (if chosen.is_some() { InGame::Yes } else { InGame::None }, written, skipped, None),
            Ok((false, written, skipped)) => (InGame::No, written, skipped, None),
            Err(e) => {
                log::warn!("performance: whether the config is in the game is not known: {e}");
                (if chosen.is_some() { InGame::No } else { InGame::None }, 0, Vec::new(), Some(e.to_string()))
            }
        };
        let file = self.video_file();
        let video = self.video_keeper().view(file.as_deref(), &chosen.map(Config::video_wanted).unwrap_or_default());
        // Without a video.txt there is nothing to wait for but the game.
        let in_game = if video.waiting && video.file { InGame::No } else { in_game };
        let active = chosen.map(|c| c.id.clone());
        let outside = self.perf_outside().unwrap_or_else(|e| {
            log::info!("gameinfo.gi: whether somebody changed it could not be seen: {e}");
            None
        });
        View { active, configs: saved.configs, in_game, written, skipped, problem, video, outside }
    }

    /// The `video.txt` the game reads.
    pub fn video_file(&mut self) -> Option<std::path::PathBuf> {
        let game = self.game().ok()?;
        // A game chosen by hand can lie in a library of a Steam whose folder
        // was never looked for. Never in tests: that would be the real one.
        let in_library = game.root().ancestors().any(|a| a.file_name().is_some_and(|n| n.eq_ignore_ascii_case("steamapps")));
        let steam = self.steam_root().or_else(|| (in_library && !cfg!(test)).then(|| crate::steam::candidate_steam_roots().into_iter().next()).flatten());
        video::locate(&game, steam.as_deref())
    }

    fn video_keeper(&self) -> Keeper {
        Keeper { record: self.paths.store_dir().join("video.json"), copies: self.paths.backups_dir().join("video") }
    }

    /// The player's own video settings, for a config that has none.
    pub fn video_own(&mut self) -> Vec<Setting> {
        video::own(&video::current(self.video_file().as_deref()))
    }

    /// Settings of the config that the player changed in the game: keep
    /// those, or have the config's written again by the next sync.
    pub fn video_answer(&mut self, names: &[String], keep: bool) -> Result<()> {
        let have = video::current(self.video_file().as_deref());
        self.video_keeper().answer(names, keep, &have)
    }

    /// Puts the player's own `video.txt` back as it was before the first
    /// config, and stops the config in use from writing its settings again.
    pub fn video_restore(&mut self) -> Result<()> {
        if let Some(id) = self.perf_saved().active {
            self.perf_change(&id, Change { video_on: Some(false), ..Change::default() })?;
        }
        self.video_keeper().restore()
    }

    /// The config that is in the game's file and a fingerprint of its lines,
    /// for the crash check.
    pub(crate) fn perf_mark(&mut self) -> Option<(String, String)> {
        let text = gameinfo::text_of(&self.game().ok()?).ok()?;
        let video = self.video_keeper().lines();
        let name = match applied(&text) {
            Some(name) => name.to_string(),
            // One that has nothing but video settings.
            None if !video.is_empty() => self.perf_active_name()?,
            None => return None,
        };
        let ours: Vec<&str> = text.split(BEGIN).skip(1).filter_map(|part| part.split(END).next()).collect();
        Some((name, format!("{:08x}", crc32fast::hash((ours.concat() + &video).as_bytes()))))
    }

    /// Whether a config is chosen.
    pub(super) fn perf_in_use(&self) -> bool {
        self.perf_saved().active.is_some()
    }

    fn perf_active_name(&self) -> Option<String> {
        let saved = self.perf_saved();
        saved.configs.into_iter().find(|c| Some(&c.id) == saved.active.as_ref()).map(|c| c.name)
    }

    /// The game's own file without a config, for reviewing one.
    pub fn perf_game_text(&mut self) -> Result<String> {
        let game = self.game()?;
        Ok(remove(&gameinfo::text_of(&game)?))
    }

    /// Keeps a new config; it is not used before it is chosen. One without
    /// settings is somebody's own, to be filled.
    pub fn perf_add(&mut self, mut config: Config) -> Result<Config> {
        writable(&config)?;
        let mut saved = self.perf_saved();
        config.id = util::new_id("perf");
        config.added_at = util::now_unix();
        config.name = config.label();
        log::info!("performance config \"{}\" kept: {} setting(s), {} engine setting(s)", config.name, config.settings.len(), config.engine.len());
        self.perf_note(Done::Added, &config, 0, saved.active.as_deref(), Vec::new());
        saved.configs.insert(0, config.clone());
        self.perf_save(&saved)?;
        Ok(config)
    }

    pub fn perf_change(&mut self, id: &str, change: Change) -> Result<()> {
        let mut saved = self.perf_saved();
        let place = saved.configs.iter().position(|c| c.id == id).ok_or_else(|| Error::invalid("This performance config is no longer there."))?;
        let before = saved.configs[place].clone();
        let config = &mut saved.configs[place];
        if let Some(name) = change.name {
            config.name = name;
            config.name = config.label();
        }
        if let Some(author) = change.author {
            config.author = Some(author.trim().chars().take(80).collect()).filter(|a: &String| !a.is_empty());
        }
        if let Some(on) = change.engine_on {
            config.engine_on = on;
        }
        if let Some(off) = change.off {
            config.off = off;
        }
        if let Some(settings) = change.settings {
            config.settings = settings;
        }
        if let Some(engine) = change.engine {
            config.engine = engine;
        }
        if let Some(video) = change.video {
            config.video = video;
        }
        if let Some(on) = change.video_on {
            config.video_on = on;
        }
        writable(config)?;
        config.came = came(&before, config);
        if *config == before {
            return Ok(());
        }
        let changed = diffs(&before, config);
        log::info!(
            "performance config \"{}\" changed: {} setting(s) differ now{}, {} left out, engine sections {}",
            config.name,
            changed.len(),
            changed.iter().take(12).map(|d| format!("; {} {} -> {}", d.name, d.before.as_deref().unwrap_or("-"), d.after.as_deref().unwrap_or("-"))).collect::<String>(),
            config.off.len(),
            if config.engine_on { "on" } else { "off" }
        );
        self.perf_note(Done::Changed, &before, place, saved.active.as_deref(), changed);
        self.perf_save(&saved)
    }

    /// Forgets a config. The one in use is taken out of the game first.
    pub fn perf_remove(&mut self, id: &str) -> Result<()> {
        let mut saved = self.perf_saved();
        let Some(place) = saved.configs.iter().position(|c| c.id == id) else { return Ok(()) };
        self.perf_note(Done::Removed, &saved.configs[place], place, saved.active.as_deref(), Vec::new());
        log::info!("performance config \"{}\" deleted", saved.configs[place].name);
        saved.configs.remove(place);
        if saved.active.as_deref() == Some(id) {
            saved.active = None;
        }
        self.perf_save(&saved)
    }

    /// Chooses the config for the game, or none. [`Manager::perf_sync`]
    /// writes it.
    pub fn perf_choose(&mut self, id: Option<&str>) -> Result<()> {
        let mut saved = self.perf_saved();
        if saved.active.as_deref() == id {
            return Ok(());
        }
        let place_of = |id: &str| saved.configs.iter().position(|c| c.id == id);
        if let Some(id) = id {
            let place = place_of(id).ok_or_else(|| Error::invalid("This performance config is no longer there."))?;
            log::info!("performance config \"{}\" chosen", saved.configs[place].name);
            self.perf_note(Done::Used, &saved.configs[place], place, saved.active.as_deref(), Vec::new());
        } else {
            log::info!("performance config: none any more");
            if let Some(place) = saved.active.as_deref().and_then(place_of) {
                self.perf_note(Done::TurnedOff, &saved.configs[place], place, saved.active.as_deref(), Vec::new());
            }
        }
        saved.active = id.map(str::to_string);
        self.perf_save(&saved)
    }

    /// Brings the game's file in line with the chosen config: puts it in
    /// (again, after a game update), or takes the last one out. `true` when
    /// the file changed. Not while Deadlock runs.
    pub fn perf_sync(&mut self) -> Result<bool> {
        let saved = self.perf_saved();
        let chosen = saved.active.as_ref().and_then(|id| saved.configs.iter().find(|c| &c.id == id));
        let game = match self.game() {
            Ok(game) => game,
            // Without the game there is nothing to keep in line.
            Err(_) if chosen.is_none() => return Ok(false),
            Err(e) => return Err(e),
        };
        let text = gameinfo::text_of(&game)?;
        let (wanted, written, skipped) = match chosen {
            Some(config) => {
                let done = apply(&text, config)?;
                (done.text, done.written, done.skipped)
            }
            None => (remove(&text), 0, Vec::new()),
        };
        let changed = wanted != text;
        if changed {
            gameinfo::replace_text(&game, &text, &wanted, &self.gameinfo_backup_dir())?;
            match chosen {
                Some(config) => log::info!(
                    "performance config \"{}\" is in gameinfo.gi: {written} setting(s){}",
                    config.name,
                    if skipped.is_empty() { String::new() } else { format!(", {} without a place: {}", skipped.len(), skipped.iter().take(10).cloned().collect::<Vec<_>>().join(", ")) }
                ),
                None => log::info!("performance config taken out of gameinfo.gi"),
            }
        }
        // The two files are independent: what one refuses goes into the
        // other all the same, and the page says what is missing.
        let file = self.video_file();
        let video = self.video_keeper().sync(file.as_deref(), &chosen.map(Config::video_wanted).unwrap_or_default()).unwrap_or_else(|e| {
            log::warn!("the video settings of the performance config could not be written: {e}");
            false
        });
        Ok(changed || video)
    }
}
