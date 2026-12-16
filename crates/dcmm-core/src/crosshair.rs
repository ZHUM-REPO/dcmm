//! Deadlock crosshair settings as console commands.
//!
//! The game exposes its reticle through `citadel_crosshair_*` convars; a
//! "crosshair code" shared between players is simply those commands joined
//! with `;`. DCMM writes them into a managed block of `autoexec.cfg`, which
//! the game runs on every launch.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Crosshair {
    /// Distance of the four pips from the centre (may be negative).
    pub gap: f32,
    /// Pip thickness.
    pub width: f32,
    /// Pip length.
    pub height: f32,
    pub pip_opacity: f32,
    /// Black outline around the pips.
    pub pip_border: bool,
    /// Keep the gap fixed instead of widening with weapon spread.
    pub pip_gap_static: bool,
    pub dot_opacity: f32,
    pub dot_outline_opacity: f32,
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl Default for Crosshair {
    fn default() -> Self {
        Crosshair {
            gap: 0.0,
            width: 2.0,
            height: 12.0,
            pip_opacity: 1.0,
            pip_border: true,
            pip_gap_static: false,
            dot_opacity: 1.0,
            dot_outline_opacity: 1.0,
            red: 255,
            green: 255,
            blue: 255,
        }
    }
}

fn fmt(value: f32) -> String {
    // 2.0 -> "2", 0.75 -> "0.75"
    let rounded = (value * 100.0).round() / 100.0;
    if rounded.fract() == 0.0 {
        format!("{}", rounded as i64)
    } else {
        let s = format!("{rounded:.2}");
        s.trim_end_matches('0').to_string()
    }
}

impl Crosshair {
    /// Clamps every value to what the game accepts.
    pub fn sanitized(self) -> Self {
        let finite = |v: f32, fallback: f32| if v.is_finite() { v } else { fallback };
        Crosshair {
            gap: finite(self.gap, 0.0).clamp(-50.0, 100.0),
            width: finite(self.width, 2.0).clamp(0.0, 100.0),
            height: finite(self.height, 12.0).clamp(0.0, 100.0),
            pip_opacity: finite(self.pip_opacity, 1.0).clamp(0.0, 1.0),
            dot_opacity: finite(self.dot_opacity, 1.0).clamp(0.0, 1.0),
            dot_outline_opacity: finite(self.dot_outline_opacity, 1.0).clamp(0.0, 1.0),
            ..self
        }
    }

    /// One console command per line.
    pub fn commands(&self) -> Vec<String> {
        let c = self.sanitized();
        vec![
            format!("citadel_crosshair_color_r {}", c.red),
            format!("citadel_crosshair_color_g {}", c.green),
            format!("citadel_crosshair_color_b {}", c.blue),
            // The border convar was renamed in a game update; send both names
            // (an unknown one only prints a console notice).
            format!("citadel_crosshair_pip_border {}", c.pip_border),
            format!(
                "citadel_crosshair_pip_outline_border {}",
                u8::from(c.pip_border)
            ),
            format!("citadel_crosshair_pip_gap_static {}", c.pip_gap_static),
            format!("citadel_crosshair_pip_opacity {}", fmt(c.pip_opacity)),
            format!("citadel_crosshair_pip_width {}", fmt(c.width)),
            format!("citadel_crosshair_pip_height {}", fmt(c.height)),
            format!("citadel_crosshair_pip_gap {}", fmt(c.gap)),
            format!("citadel_crosshair_dot_opacity {}", fmt(c.dot_opacity)),
            format!(
                "citadel_crosshair_dot_outline_opacity {}",
                fmt(c.dot_outline_opacity)
            ),
        ]
    }

    /// The shareable one-line form: commands joined with `; `.
    pub fn to_code(&self) -> String {
        self.commands().join("; ")
    }

    /// Parses a crosshair code (commands separated by `;` or new lines).
    /// Unknown commands are ignored; missing ones keep their defaults.
    pub fn parse(code: &str) -> Result<Crosshair> {
        let mut c = Crosshair::default();
        let mut recognised = 0;
        for command in code.split([';', '\n', '\r']) {
            let mut parts = command.split_whitespace();
            let (Some(name), Some(value)) = (parts.next(), parts.next()) else {
                continue;
            };
            let value = value.trim_matches('"');
            let number = value.parse::<f32>().ok();
            let boolean = match value.to_ascii_lowercase().as_str() {
                "true" | "1" => Some(true),
                "false" | "0" => Some(false),
                _ => None,
            };
            let byte = number.map(|n| n.clamp(0.0, 255.0).round() as u8);
            let hit = match name.to_ascii_lowercase().as_str() {
                "citadel_crosshair_color_r" => byte.map(|v| c.red = v),
                "citadel_crosshair_color_g" => byte.map(|v| c.green = v),
                "citadel_crosshair_color_b" => byte.map(|v| c.blue = v),
                "citadel_crosshair_pip_border" | "citadel_crosshair_pip_outline_border" => {
                    boolean.map(|v| c.pip_border = v)
                }
                "citadel_crosshair_pip_gap_static" => boolean.map(|v| c.pip_gap_static = v),
                "citadel_crosshair_pip_opacity" => number.map(|v| c.pip_opacity = v),
                "citadel_crosshair_pip_width" => number.map(|v| c.width = v),
                "citadel_crosshair_pip_height" => number.map(|v| c.height = v),
                "citadel_crosshair_pip_gap" => number.map(|v| c.gap = v),
                "citadel_crosshair_dot_opacity" => number.map(|v| c.dot_opacity = v),
                "citadel_crosshair_dot_outline_opacity" => {
                    number.map(|v| c.dot_outline_opacity = v)
                }
                _ => None,
            };
            if hit.is_some() {
                recognised += 1;
            }
        }
        if recognised == 0 {
            return Err(Error::invalid(
                "no citadel_crosshair_* commands were found in that text",
            ));
        }
        Ok(c.sanitized())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_round_trips() {
        let c = Crosshair {
            gap: -2.0,
            width: 2.0,
            height: 6.5,
            pip_opacity: 1.0,
            pip_border: false,
            pip_gap_static: true,
            dot_opacity: 0.7,
            dot_outline_opacity: 0.9,
            red: 0,
            green: 255,
            blue: 183,
        };
        let code = c.to_code();
        assert!(code.contains("citadel_crosshair_pip_gap -2;"));
        assert!(code.contains("citadel_crosshair_pip_height 6.5;"));
        assert!(code.contains("citadel_crosshair_dot_opacity 0.7;"));
        assert!(code.contains("citadel_crosshair_pip_border false;"));
        assert!(code.contains("citadel_crosshair_pip_outline_border 0;"));
        assert_eq!(Crosshair::parse(&code).unwrap(), c);
    }

    #[test]
    fn parses_codes_shared_by_players() {
        let code = "citadel_crosshair_color_r 255; citadel_crosshair_color_b 183; citadel_crosshair_color_g 0; \
                    citadel_crosshair_pip_border true; citadel_crosshair_pip_opacity 1; citadel_crosshair_pip_width 4; \
                    citadel_crosshair_pip_height 16; citadel_crosshair_pip_gap -3; citadel_crosshair_dot_opacity 0; \
                    citadel_crosshair_dot_outline_opacity 0";
        let c = Crosshair::parse(code).unwrap();
        assert_eq!((c.red, c.green, c.blue), (255, 0, 183));
        assert_eq!((c.width, c.height, c.gap), (4.0, 16.0, -3.0));
        assert!(c.pip_border);
        assert_eq!(c.dot_opacity, 0.0);
    }

    #[test]
    fn parse_is_lenient_about_layout_and_strict_about_content() {
        let multiline = "CITADEL_CROSSHAIR_PIP_GAP \"5\"\ncitadel_crosshair_pip_outline_border 1\n// comment\nbind f1 jump\n";
        let c = Crosshair::parse(multiline).unwrap();
        assert_eq!(c.gap, 5.0);
        assert!(c.pip_border);
        assert_eq!(c.height, Crosshair::default().height, "untouched values keep defaults");

        assert!(Crosshair::parse("hello world").is_err());
        assert!(Crosshair::parse("").is_err());
    }

    #[test]
    fn values_are_clamped() {
        let c = Crosshair::parse(
            "citadel_crosshair_pip_opacity 7; citadel_crosshair_pip_gap -900; citadel_crosshair_color_r 999; citadel_crosshair_pip_width nan",
        )
        .unwrap();
        assert_eq!(c.pip_opacity, 1.0);
        assert_eq!(c.gap, -50.0);
        assert_eq!(c.red, 255);
        assert!(c.width.is_finite());

        let wild = Crosshair {
            height: f32::INFINITY,
            dot_opacity: -1.0,
            ..Crosshair::default()
        }
        .sanitized();
        assert_eq!(wild.height, 12.0);
        assert_eq!(wild.dot_opacity, 0.0);
    }

    #[test]
    fn numbers_are_formatted_compactly() {
        assert_eq!(fmt(2.0), "2");
        assert_eq!(fmt(0.75), "0.75");
        assert_eq!(fmt(0.5), "0.5");
        assert_eq!(fmt(-3.0), "-3");
        assert_eq!(fmt(1.004), "1");
    }
}
