//! Deadlock's crosshair: what the game lets a player set, as it stands in
//! the game's settings, in the codes players share ([`crate::gamecode`]), and
//! as the console commands that older codes are made of.
//!
//! The game keeps it among its settings for all heroes
//! ([`crate::hero_settings`]).

use crate::error::{Error, Result};
use crate::gamecode::{self, Settings};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The settings by the game's names, without `crosshair_` in front, and the
/// numbers they have in its codes.
const NAMES: [(&str, u32); 21] = [
    ("themed", 0x28c6_c9a2),
    ("pip_gap_static", 0x6f5d_fc46),
    ("pip_gap_collapse", 0xa058_11a4),
    ("pip_width", 0x64da_8fed),
    ("pip_height", 0xce75_a234),
    ("pip_gap", 0x7d34_524b),
    ("pip_opacity", 0x4a46_6ee5),
    ("pip_outline_border", 0x36c9_c3f3),
    ("pip_outline_gap", 0x5415_38f7),
    ("pip_outline_opacity", 0xc7d7_60d6),
    ("dot_size", 0x9e12_6112),
    ("dot_opacity", 0x0f21_f2d5),
    ("dot_outline_border", 0xfefe_9d1d),
    ("dot_outline_gap", 0xfa09_b05c),
    ("dot_outline_opacity", 0x8521_5959),
    ("color_r", 0x10df_609c),
    ("color_g", 0x7320_0401),
    ("color_b", 0x4c7c_8d33),
    ("outline_color_r", 0x7ef4_d419),
    ("outline_color_g", 0x3438_285b),
    ("outline_color_b", 0x5d02_e7ec),
];

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", from = "Stored")]
pub struct Crosshair {
    /// Distance of the four lines from the center (may be negative).
    pub gap: f32,
    /// Thickness of a line.
    pub width: f32,
    /// Length of a line.
    pub height: f32,
    pub pip_opacity: f32,
    /// How thick the border of a line is; 0 is none.
    pub pip_outline: f32,
    /// Room between a line and its border.
    pub pip_outline_gap: f32,
    pub pip_outline_opacity: f32,
    /// Keep the gap as it is instead of widening it while shooting.
    pub pip_gap_static: bool,
    /// Leave out the gap a hero's weapon has by itself (with a static gap).
    pub pip_gap_collapse: bool,
    pub dot_size: f32,
    pub dot_opacity: f32,
    pub dot_outline: f32,
    pub dot_outline_gap: f32,
    pub dot_outline_opacity: f32,
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub outline_red: u8,
    pub outline_green: u8,
    pub outline_blue: u8,
    /// Some heroes have lines and a dot of their own shape, which the game
    /// shows instead when this is on.
    pub themed: bool,
}

impl Default for Crosshair {
    /// As the game has it before anything is set.
    fn default() -> Self {
        Crosshair {
            gap: 4.0,
            width: 2.0,
            height: 16.0,
            pip_opacity: 0.5,
            pip_outline: 1.0,
            pip_outline_gap: 0.0,
            pip_outline_opacity: 0.7,
            pip_gap_static: false,
            pip_gap_collapse: false,
            dot_size: 4.0,
            dot_opacity: 0.7,
            dot_outline: 2.0,
            dot_outline_gap: 0.0,
            dot_outline_opacity: 0.7,
            red: 255,
            green: 255,
            blue: 255,
            outline_red: 0,
            outline_green: 0,
            outline_blue: 0,
            themed: true,
        }
    }
}

/// A saved crosshair. Those from before 0.116.0 have fewer settings, and a
/// border that is there or not.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Stored {
    gap: f32,
    width: f32,
    height: f32,
    pip_opacity: f32,
    pip_border: Option<bool>,
    pip_outline: Option<f32>,
    pip_outline_gap: f32,
    pip_outline_opacity: f32,
    pip_gap_static: bool,
    pip_gap_collapse: bool,
    dot_size: f32,
    dot_opacity: f32,
    dot_outline: f32,
    dot_outline_gap: f32,
    dot_outline_opacity: f32,
    red: u8,
    green: u8,
    blue: u8,
    outline_red: u8,
    outline_green: u8,
    outline_blue: u8,
    themed: bool,
}

impl Default for Stored {
    fn default() -> Self {
        let c = Crosshair::default();
        Stored {
            gap: c.gap,
            width: c.width,
            height: c.height,
            pip_opacity: c.pip_opacity,
            pip_border: None,
            pip_outline: None,
            pip_outline_gap: c.pip_outline_gap,
            pip_outline_opacity: c.pip_outline_opacity,
            pip_gap_static: c.pip_gap_static,
            pip_gap_collapse: c.pip_gap_collapse,
            dot_size: c.dot_size,
            dot_opacity: c.dot_opacity,
            dot_outline: c.dot_outline,
            dot_outline_gap: c.dot_outline_gap,
            dot_outline_opacity: c.dot_outline_opacity,
            red: c.red,
            green: c.green,
            blue: c.blue,
            outline_red: c.outline_red,
            outline_green: c.outline_green,
            outline_blue: c.outline_blue,
            themed: false,
        }
    }
}

impl From<Stored> for Crosshair {
    fn from(s: Stored) -> Crosshair {
        let border = s.pip_border.map_or(Crosshair::default().pip_outline, |there| f32::from(u8::from(there)));
        Crosshair {
            gap: s.gap,
            width: s.width,
            height: s.height,
            pip_opacity: s.pip_opacity,
            pip_outline: s.pip_outline.unwrap_or(border),
            pip_outline_gap: s.pip_outline_gap,
            pip_outline_opacity: s.pip_outline_opacity,
            pip_gap_static: s.pip_gap_static,
            pip_gap_collapse: s.pip_gap_collapse,
            dot_size: s.dot_size,
            dot_opacity: s.dot_opacity,
            dot_outline: s.dot_outline,
            dot_outline_gap: s.dot_outline_gap,
            dot_outline_opacity: s.dot_outline_opacity,
            red: s.red,
            green: s.green,
            blue: s.blue,
            outline_red: s.outline_red,
            outline_green: s.outline_green,
            outline_blue: s.outline_blue,
            themed: s.themed,
        }
    }
}

/// 2.0 -> "2", 0.75 -> "0.75"
fn fmt(value: f32) -> String {
    let text = format!("{:.2}", (value * 100.0).round() / 100.0);
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.into() }
}

fn yes(value: &str) -> Option<bool> {
    match value.to_ascii_lowercase().as_str() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

impl Crosshair {
    /// Every value within what makes sense on a screen, and at least within
    /// what the game's menu allows.
    pub fn sanitized(self) -> Self {
        let usual = Crosshair::default();
        let within = |v: f32, other: f32, low: f32, high: f32| if v.is_finite() { v.clamp(low, high) } else { other };
        let share = |v: f32, other: f32| within(v, other, 0.0, 1.0);
        Crosshair {
            gap: within(self.gap, usual.gap, -50.0, 100.0),
            width: within(self.width, usual.width, 0.0, 100.0),
            height: within(self.height, usual.height, 0.0, 100.0),
            pip_opacity: share(self.pip_opacity, usual.pip_opacity),
            pip_outline: within(self.pip_outline, usual.pip_outline, 0.0, 20.0),
            pip_outline_gap: within(self.pip_outline_gap, usual.pip_outline_gap, 0.0, 100.0),
            pip_outline_opacity: share(self.pip_outline_opacity, usual.pip_outline_opacity),
            dot_size: within(self.dot_size, usual.dot_size, 0.0, 100.0),
            dot_opacity: share(self.dot_opacity, usual.dot_opacity),
            dot_outline: within(self.dot_outline, usual.dot_outline, 0.0, 20.0),
            dot_outline_gap: within(self.dot_outline_gap, usual.dot_outline_gap, 0.0, 100.0),
            dot_outline_opacity: share(self.dot_outline_opacity, usual.dot_outline_opacity),
            ..self
        }
    }

    /// One of [`NAMES`] as the game writes it.
    fn value(&self, name: &str) -> String {
        match name {
            // The game's switch "Themed hero reticles" is on when this is false.
            "themed" => (!self.themed).to_string(),
            "pip_gap_static" => self.pip_gap_static.to_string(),
            "pip_gap_collapse" => self.pip_gap_collapse.to_string(),
            "pip_width" => fmt(self.width),
            "pip_height" => fmt(self.height),
            "pip_gap" => fmt(self.gap),
            "pip_opacity" => fmt(self.pip_opacity),
            "pip_outline_border" => fmt(self.pip_outline),
            "pip_outline_gap" => fmt(self.pip_outline_gap),
            "pip_outline_opacity" => fmt(self.pip_outline_opacity),
            "dot_size" => fmt(self.dot_size),
            "dot_opacity" => fmt(self.dot_opacity),
            "dot_outline_border" => fmt(self.dot_outline),
            "dot_outline_gap" => fmt(self.dot_outline_gap),
            "dot_outline_opacity" => fmt(self.dot_outline_opacity),
            "color_r" => self.red.to_string(),
            "color_g" => self.green.to_string(),
            "color_b" => self.blue.to_string(),
            "outline_color_r" => self.outline_red.to_string(),
            "outline_color_g" => self.outline_green.to_string(),
            "outline_color_b" => self.outline_blue.to_string(),
            _ => String::new(),
        }
    }

    /// Takes over one of them; false when there is no such setting, or the
    /// value is none.
    fn set(&mut self, name: &str, value: &str) -> bool {
        let number = value.parse::<f32>().ok().filter(|n| n.is_finite());
        let put = |at: &mut f32| number.map(|n| *at = n).is_some();
        let byte = |at: &mut u8| number.map(|n| *at = n.clamp(0.0, 255.0).round() as u8).is_some();
        let switch = |at: &mut bool| yes(value).map(|v| *at = v).is_some();
        match name {
            "themed" => yes(value).map(|v| self.themed = !v).is_some(),
            "pip_gap_static" => switch(&mut self.pip_gap_static),
            "pip_gap_collapse" => switch(&mut self.pip_gap_collapse),
            "pip_width" => put(&mut self.width),
            "pip_height" => put(&mut self.height),
            "pip_gap" => put(&mut self.gap),
            "pip_opacity" => put(&mut self.pip_opacity),
            // Its name before the border got a thickness.
            "pip_border" => yes(value).map(|v| self.pip_outline = f32::from(u8::from(v))).is_some(),
            "pip_outline_border" => put(&mut self.pip_outline),
            "pip_outline_gap" => put(&mut self.pip_outline_gap),
            "pip_outline_opacity" => put(&mut self.pip_outline_opacity),
            "dot_size" => put(&mut self.dot_size),
            "dot_opacity" => put(&mut self.dot_opacity),
            "dot_outline_border" => put(&mut self.dot_outline),
            "dot_outline_gap" => put(&mut self.dot_outline_gap),
            "dot_outline_opacity" => put(&mut self.dot_outline_opacity),
            "color_r" => byte(&mut self.red),
            "color_g" => byte(&mut self.green),
            "color_b" => byte(&mut self.blue),
            "outline_color_r" => byte(&mut self.outline_red),
            "outline_color_g" => byte(&mut self.outline_green),
            "outline_color_b" => byte(&mut self.outline_blue),
            _ => false,
        }
    }

    /// For the game's settings, by the names it has there.
    pub fn settings(&self) -> BTreeMap<String, String> {
        let c = self.sanitized();
        NAMES.iter().map(|(name, _)| (format!("crosshair_{name}"), c.value(name))).collect()
    }

    /// The crosshair that settings of the game describe; what they lack is
    /// as the game has it before anything is set.
    pub fn from_settings(settings: &BTreeMap<String, String>) -> Crosshair {
        let mut c = Crosshair::default();
        for (name, value) in settings {
            if let Some(name) = name.strip_prefix("crosshair_") {
                c.set(name, value);
            }
        }
        c.sanitized()
    }

    /// As console commands, one a line. The game no longer follows them; other
    /// mod managers read them.
    pub fn commands(&self) -> Vec<String> {
        let c = self.sanitized();
        NAMES.iter().map(|(name, _)| format!("citadel_crosshair_{name} {}", c.value(name))).collect()
    }

    /// The code for players: the game's settings menu takes it, and so does
    /// [`Crosshair::parse`].
    pub fn to_code(&self) -> String {
        let c = self.sanitized();
        gamecode::write(&NAMES.iter().map(|(name, id)| (*id, c.value(name))).collect())
    }

    /// Reads what a player pasted: a code of the game, or an older one of
    /// console commands (separated by `;` or new lines). Commands that mean
    /// something else are passed over; missing ones are as usual.
    pub fn parse(code: &str) -> Result<Crosshair> {
        if let Some(found) = gamecode::read(code)? {
            let of_the_code = |settings: &Settings| {
                let mut c = Crosshair::default();
                let known = NAMES.iter().filter(|(name, id)| settings.get(id).is_some_and(|value| c.set(name, value))).count();
                (known > 0).then_some(c)
            };
            // The one for all heroes, else that of the first hero in it.
            let one = std::iter::once(&found.all).chain(found.heroes.iter().map(|(_, settings)| settings)).find_map(of_the_code);
            return one.map(Crosshair::sanitized).ok_or_else(|| Error::invalid("There is no reticle in that code of the game, only other settings."));
        }
        let mut c = Crosshair { themed: false, ..Crosshair::default() };
        let mut known = 0;
        for command in code.split([';', '\n', '\r']) {
            let mut parts = command.split_whitespace();
            let (Some(name), Some(value)) = (parts.next(), parts.next()) else {
                continue;
            };
            let name = name.to_ascii_lowercase();
            let Some(name) = name.strip_prefix("citadel_").unwrap_or(&name).strip_prefix("crosshair_") else { continue };
            known += usize::from(c.set(name, value.trim_matches('"')));
        }
        if known == 0 {
            return Err(Error::invalid("That is no crosshair code. The game's own begin with DL., older ones are citadel_crosshair_ commands."));
        }
        Ok(c.sanitized())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some() -> Crosshair {
        Crosshair { gap: -2.0, height: 6.5, pip_outline: 0.0, pip_gap_static: true, dot_size: 3.0, dot_opacity: 0.75, red: 0, blue: 183, outline_green: 40, themed: false, ..Crosshair::default() }
    }

    /// From the game's settings menu, for a red crosshair.
    const OF_THE_GAME: &str = "DL.AQE9Mxj0KLUv_WAWAMUGANQKAQKxNgKPAgIOAQWik5vGAgIFZmFsc2XG.Pf6BqSj4IIKCgEF7Z_qpgYCATYCCwEFtMTW8wwCAjMwy6TR6QcCATTl3ZnSBAIBMfOHp7YD9_HUoAUCATACDAEF1sHdvgwCAzAuN5LCyfAJAgIxNAIJAQTV5Yd5nbr69w8CATLc4KbQD9myhakInMH9hgECAzI1NYGIgJkHs5ry4wSZqNP3B9vQ4KED7M.L6AUCATATKOAmKOsBMOKEXQ3W1q8ngfR6jAGYDpY..FqLk5YufudwGOzLO1CLAQ==";

    #[test]
    fn a_code_of_the_game_is_read() {
        let red = Crosshair { width: 6.0, height: 30.0, pip_opacity: 1.0, dot_size: 14.0, dot_opacity: 1.0, green: 0, blue: 0, ..Crosshair::default() };
        assert_eq!(Crosshair::parse(OF_THE_GAME).unwrap(), red);
        assert_eq!(Crosshair::parse(&format!("mine: {OF_THE_GAME}\nhave fun")).unwrap(), red);
        let cut = &OF_THE_GAME[..200];
        assert!(Crosshair::parse(cut).unwrap_err().to_string().contains("whole"), "{}", Crosshair::parse(cut).unwrap_err());
    }

    #[test]
    fn a_code_for_players_reads_back() {
        let code = some().to_code();
        assert!(code.starts_with("DL.AQ"), "{code}");
        assert_eq!(Crosshair::parse(&code).unwrap(), some());
        assert_eq!(Crosshair::parse(&Crosshair::default().to_code()).unwrap(), Crosshair::default());
    }

    #[test]
    fn settings_and_commands_say_the_same() {
        let settings = some().settings();
        assert_eq!((settings.len(), settings["crosshair_themed"].as_str(), settings["crosshair_pip_height"].as_str()), (21, "true", "6.5"));
        assert_eq!(Crosshair::from_settings(&settings), some());
        let commands = some().commands().join("; ");
        for part in ["citadel_crosshair_pip_gap -2;", "citadel_crosshair_pip_height 6.5;", "citadel_crosshair_dot_opacity 0.75;", "citadel_crosshair_pip_outline_border 0;", "citadel_crosshair_outline_color_g 40;"] {
            assert!(commands.contains(part), "{part} in {commands}");
        }
        assert_eq!(Crosshair::parse(&commands).unwrap(), some());
    }

    #[test]
    fn older_codes_of_commands_are_read() {
        let code = "citadel_crosshair_color_r 255; citadel_crosshair_color_b 183; citadel_crosshair_color_g 0; \
                    citadel_crosshair_pip_border true; citadel_crosshair_pip_opacity 1; citadel_crosshair_pip_width 4; \
                    citadel_crosshair_pip_height 16; citadel_crosshair_pip_gap -3; citadel_crosshair_dot_opacity 0; \
                    citadel_crosshair_dot_outline_opacity 0";
        let c = Crosshair::parse(code).unwrap();
        assert_eq!((c.red, c.green, c.blue), (255, 0, 183));
        assert_eq!((c.width, c.height, c.gap), (4.0, 16.0, -3.0));
        assert_eq!((c.pip_outline, c.dot_opacity, c.themed), (1.0, 0.0, false));
    }

    #[test]
    fn parse_is_lenient_about_layout_and_strict_about_content() {
        let multiline = "CITADEL_CROSSHAIR_PIP_GAP \"5\"\ncitadel_crosshair_pip_outline_border 3\n// comment\nbind f1 jump\n";
        let c = Crosshair::parse(multiline).unwrap();
        assert_eq!((c.gap, c.pip_outline), (5.0, 3.0));
        assert_eq!(c.height, Crosshair::default().height, "untouched values are as usual");

        assert!(Crosshair::parse("hello world").is_err());
        assert!(Crosshair::parse("").is_err());
    }

    #[test]
    fn values_are_clamped() {
        let c = Crosshair::parse("citadel_crosshair_pip_opacity 7; citadel_crosshair_pip_gap -900; citadel_crosshair_color_r 999; citadel_crosshair_pip_width nan").unwrap();
        assert_eq!((c.pip_opacity, c.gap, c.red, c.width), (1.0, -50.0, 255, Crosshair::default().width));
    }

    #[test]
    fn what_the_games_menu_allows_stays_as_it_is() {
        let c = Crosshair { width: 50.0, height: 50.0, gap: -40.0, pip_outline: 10.0, pip_outline_gap: 100.0, dot_size: 100.0, dot_outline: 10.0, dot_outline_gap: 100.0, ..Crosshair::default() };
        assert_eq!(c.sanitized(), c);
        assert_eq!(Crosshair::parse(&c.to_code()).unwrap(), c);
    }

    #[test]
    fn presets_from_before_the_new_settings_look_as_they_did() {
        let old = r#"{"gap":-2,"width":2,"height":6,"pipOpacity":1,"pipBorder":false,"pipGapStatic":false,"dotOpacity":0,"dotOutlineOpacity":0,"red":0,"green":255,"blue":255}"#;
        let c: Crosshair = serde_json::from_str(old).unwrap();
        assert_eq!((c.gap, c.height, c.pip_outline, c.red, c.themed), (-2.0, 6.0, 0.0, 0, false));
        let with: Crosshair = serde_json::from_str(&old.replace("\"pipBorder\":false", "\"pipBorder\":true")).unwrap();
        assert_eq!(with.pip_outline, 1.0);
        let again: Crosshair = serde_json::from_str(&serde_json::to_string(&with).unwrap()).unwrap();
        assert_eq!(again, with);
    }
}
