//! What the player wants Discord to show instead of the usual: texts and
//! pictures for every part of the game, for one of them or for one hero, two
//! buttons, and what the list of a server's members says. Such a setup can be
//! kept under a name, and given to others as a code:
//!
//! ```text
//! code = "DCMMD1." + base64url( deflate( JSON of the preset ) )
//! ```

use super::{Phase, Scene, MAX_LINE};
use crate::codes;
use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const PREFIX: &str = "DCMMD1.";
/// As much as Discord takes.
const MAX_BUTTONS: usize = 2;
const MAX_LABEL: usize = 32;
const MAX_PAGE: usize = 512;
const MAX_PICTURE: usize = 300;
/// A text with several to choose from is longer than what is shown of it.
const MAX_TEXT: usize = MAX_LINE * 4;
const MAX_NAME: usize = 48;
const MAX_PRESETS: usize = 60;
/// More than this is no preset somebody made by hand.
const MAX_CODE: u64 = 256 * 1024;

/// A picture of the status.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind", content = "link")]
pub enum Picture {
    /// The hero with DCMM's logo beside it; without a hero the logo alone.
    #[default]
    Usual,
    Hero,
    Logo,
    /// Deadlock's own, from its page on Steam.
    Game,
    /// Only the small one can be missing.
    None,
    /// One on the web.
    Link(String),
}

/// Below the status; a click opens the page. Discord shows them to others,
/// not to the player.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Button {
    pub label: String,
    pub link: String,
}

/// What stands beside the player's name in the list of a server's members.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InList {
    /// "Deadlock Custom Mod Manager".
    #[default]
    Name,
    Top,
    Bottom,
}

/// What is wanted in one scope. What is empty here is taken from the next
/// wider scope, and in the end the usual.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Own {
    pub top: String,
    pub bottom: String,
    pub large: Picture,
    /// Seen when the mouse is over the picture.
    pub large_text: String,
    pub small: Picture,
    pub small_text: String,
}

/// The scope that holds in every part of the game.
const EVERYWHERE: &str = "all";
/// In front of a hero's name: only while that one is played.
const AS_HERO: &str = "hero:";

/// Everything the player chose.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Setup {
    /// By scope: `all`, a part of the game (`match`), or a hero (`hero:Haze`).
    pub texts: BTreeMap<String, Own>,
    pub buttons: Vec<Button>,
    pub in_list: InList,
}

/// A setup under a name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Preset {
    pub name: String,
    #[serde(flatten)]
    pub setup: Setup,
}

/// One line without anything that cannot be shown, and not too long.
fn line(text: &str, most: usize) -> String {
    let clean: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).take(most).collect();
    clean.trim().to_string()
}

/// An address on the web, `most` characters long at the longest.
fn is_link(link: &str, most: usize) -> bool {
    let host = |rest: &str| rest.split(['/', '?', '#']).next().is_some_and(|host| host.contains('.') && !host.contains('@') && !host.starts_with('.'));
    link.len() <= most && link.strip_prefix("https://").is_some_and(host) && !link.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn is_scope(scope: &str) -> bool {
    scope == EVERYWHERE || Phase::ALL.iter().any(|p| p.id() == scope) || scope.strip_prefix(AS_HERO).is_some_and(|hero| !hero.trim().is_empty() && hero.len() <= 60)
}

impl Own {
    /// As it can be shown, without what is said or shown anyway.
    fn tidied(mut self, scope: &str) -> Own {
        let (top, bottom) = Phase::ALL.iter().find(|p| p.id() == scope).map_or(("", ""), |p| p.words());
        for (text, usual) in [(&mut self.top, top), (&mut self.bottom, bottom), (&mut self.large_text, ""), (&mut self.small_text, "")] {
            *text = line(text, MAX_TEXT);
            if text == usual {
                text.clear();
            }
        }
        for picture in [&mut self.large, &mut self.small] {
            if let Picture::Link(link) = picture {
                *link = link.trim().to_string();
                if !is_link(link, MAX_PICTURE) {
                    *picture = Picture::Usual;
                }
            }
        }
        if self.large == Picture::None {
            self.large = Picture::Usual;
        }
        self
    }
}

impl Setup {
    pub fn sanitized(mut self) -> Setup {
        self.texts = self.texts.into_iter().filter(|(scope, _)| is_scope(scope)).map(|(scope, own)| (scope.clone(), own.tidied(&scope))).filter(|(_, own)| *own != Own::default()).collect();
        for button in &mut self.buttons {
            *button = Button { label: line(&button.label, MAX_LABEL), link: button.link.trim().to_string() };
        }
        self.buttons.retain(|b| !b.label.is_empty() && is_link(&b.link, MAX_PAGE));
        self.buttons.truncate(MAX_BUTTONS);
        self
    }

    /// What holds for a scene, the closest scope first.
    pub(super) fn for_scene(&self, scene: &Scene) -> Vec<&Own> {
        let hero = scene.hero.as_ref().map(|name| format!("{AS_HERO}{name}"));
        [hero.as_deref(), Some(scene.phase.id()), Some(EVERYWHERE)].into_iter().flatten().filter_map(|scope| self.texts.get(scope)).collect()
    }
}

/// Presets as they can be kept: each with a name of its own.
pub(super) fn tidied(presets: Vec<Preset>) -> Vec<Preset> {
    let mut out: Vec<Preset> = Vec::new();
    for preset in presets.into_iter().take(MAX_PRESETS) {
        let wanted = Some(line(&preset.name, MAX_NAME)).filter(|n| !n.is_empty()).unwrap_or_else(|| "Preset".into());
        let taken = |name: &str| out.iter().any(|p| p.name == name);
        let name = if taken(&wanted) { (2..).map(|n| format!("{wanted} ({n})")).find(|n| !taken(n)).unwrap_or_default() } else { wanted };
        out.push(Preset { name, setup: preset.setup.sanitized() });
    }
    out
}

impl Preset {
    pub fn code(&self) -> Result<String> {
        codes::pack(PREFIX, "preset", self)
    }

    /// Reads a code somebody gave the player.
    pub fn from_code(text: &str) -> Result<Preset> {
        let json = codes::unpack(PREFIX, "preset", text, MAX_CODE)?;
        let preset: Preset = serde_json::from_slice(&json).map_err(|e| Error::invalid(format!("this is not a preset for Discord ({e})")))?;
        tidied(vec![preset]).pop().ok_or_else(|| Error::invalid("this is not a preset for Discord"))
    }
}
