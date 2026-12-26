//! Changes to `gameinfo.gi` that were made outside DCMM, by hand or by another
//! program. The next game update throws them away; kept as a config, DCMM
//! writes them again.
//!
//! DCMM keeps the game's file without anything of its own, as it last saw it
//! and with the version of the game it belongs to. What differs from that in
//! the same version was changed by somebody.

use super::read::read_blocks;
use super::*;
use std::path::PathBuf;

/// The game's file as it was last accepted, without DCMM's lines.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Plain {
    build: String,
    text: String,
    /// The one before it, in the same version: going back to that is no
    /// change that anybody wants to keep.
    before: Option<String>,
}

/// What somebody changed.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outside {
    pub settings: Vec<Setting>,
    pub engine: Vec<EngineSetting>,
}

/// The settings of one text that another one has with other values, or not at
/// all. Comments and the order of lines are nothing a config could hold.
fn changes(now: &str, before: &str) -> Result<Option<Outside>> {
    let found = read_blocks(now, Some(before))?;
    let any = !found.settings.is_empty() || !found.engine.is_empty();
    Ok(any.then_some(Outside { settings: found.settings, engine: found.engine }))
}

impl Manager {
    fn plain_file(&self) -> PathBuf {
        self.paths.store_dir().join("gameinfo-plain.json")
    }

    fn plain_now(&mut self) -> Result<Plain> {
        let game = self.game()?;
        let text = remove(&gameinfo::text_of(&game)?);
        let text = gameinfo::unpatch(&text)?.unwrap_or(text);
        let (version, date) = crate::console::version(&game.citadel());
        Ok(Plain { build: [version, date].map(Option::unwrap_or_default).join(", "), text, before: None })
    }

    /// The file now, and what was changed in it since it was last accepted.
    fn plain_change(&mut self) -> Result<(Plain, Option<(Plain, Outside)>)> {
        let now = self.plain_now()?;
        let kept: Option<Plain> = util::read_json(&self.plain_file()).unwrap_or_else(|e| {
            log::warn!("the kept gameinfo.gi could not be read ({e}), it is noted anew");
            None
        });
        let is_back = |kept: &Plain| kept.before.as_deref().is_some_and(|before| matches!(changes(&now.text, before), Ok(None)));
        let known = kept.filter(|kept| kept.build == now.build && !is_back(kept));
        let Some(kept) = known else {
            // The first look, another version of the game, or back as it was.
            util::write_json(&self.plain_file(), &now)?;
            return Ok((now, None));
        };
        let found = changes(&now.text, &kept.text)?;
        Ok((now, found.map(|outside| (kept, outside))))
    }

    /// What was changed in gameinfo.gi outside DCMM, if anything.
    pub fn perf_outside(&mut self) -> Result<Option<Outside>> {
        Ok(self.plain_change()?.1.map(|(_, outside)| outside))
    }

    /// Those changes become a config, which is used if none is. The file stays
    /// as it is: the config has the same values, and is written again when a
    /// game update brings a new file.
    pub fn perf_outside_keep(&mut self) -> Result<Config> {
        let (_, Some((_, outside))) = self.plain_change()? else {
            return Err(Error::invalid("gameinfo.gi has no changes of yours any more."));
        };
        let day = chrono::DateTime::from_timestamp(util::now_unix(), 0).map(|at| at.with_timezone(&chrono::Local).format(" of %-d %B %Y").to_string());
        let config = Config { name: format!("My changes{}", day.unwrap_or_default()), engine_on: !outside.engine.is_empty(), settings: outside.settings, engine: outside.engine, ..Config::default() };
        let config = self.perf_add(config)?;
        if !self.perf_in_use() {
            self.perf_choose(Some(&config.id))?;
        }
        self.perf_outside_accept()?;
        Ok(config)
    }

    /// The file is taken as it is now: asked about no more, and after DCMM
    /// itself put another one there.
    pub fn perf_outside_accept(&mut self) -> Result<()> {
        let (now, change) = self.plain_change()?;
        if let Some((kept, outside)) = change {
            log::info!("gameinfo.gi: {} setting(s) changed outside DCMM are taken as they are", outside.settings.len() + outside.engine.len());
            util::write_json(&self.plain_file(), &Plain { before: Some(kept.text), ..now })?;
        }
        Ok(())
    }
}
