//! Changes the colors on a model: "this color becomes that one", and hue,
//! strength and brightness of everything. The 3D preview does the same in
//! its drawing program (`src/lib/viewer3d.ts`), so that what one sees is
//! what is saved; a check in the interface tests compares the two.
//!
//! The work is done in OKLab, where a color in shadow has the same hue and
//! the same strength in relation to its lightness as in the light. So the
//! folds of a cloth change with it, and a red coat does not take the brown
//! leather along.

use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// More are not needed, and the drawing program has room for as many.
pub const MAX_CHANGES: usize = 12;

/// One color that becomes another.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Change {
    /// `#rrggbb`, as it is on the model.
    pub from: String,
    pub to: String,
    /// How far around the color others change with it: 0.02 to 1.
    pub reach: f32,
    /// Only on this texture (`models/x/y.vtex_c`); `None`: on all.
    #[serde(default)]
    pub only: Option<String>,
}

/// What is done to all colors.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Shift {
    /// Around the color circle, in degrees. With `one`: the place on it that
    /// every color gets.
    pub hue: f32,
    /// 0 is gray, 1 as it is, 2 twice as strong.
    pub strength: f32,
    /// 1 as it is.
    pub light: f32,
    /// One hue for everything, instead of turning each color by as much.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub one: bool,
}

impl Default for Shift {
    fn default() -> Self {
        Shift { hue: 0.0, strength: 1.0, light: 1.0, one: false }
    }
}

impl Shift {
    fn is_none(&self) -> bool {
        !self.one && self.hue.rem_euclid(360.0) < 0.01 && (self.strength - 1.0).abs() < 0.001 && (self.light - 1.0).abs() < 0.001
    }
}

/// Everything that is changed about a model's colors.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Recolor {
    pub all: Shift,
    pub changes: Vec<Change>,
}

type Lab = [f32; 3];

/// `#rrggbb` as bytes.
pub fn color(text: &str) -> Option<[u8; 3]> {
    let hex = text.strip_prefix('#').filter(|h| h.len() == 6 && h.is_ascii())?;
    let part = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([part(0)?, part(2)?, part(4)?])
}

/// What a screen's number stands for in light.
static LIGHT: LazyLock<[f32; 256]> = LazyLock::new(|| {
    std::array::from_fn(|i| {
        let v = i as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    })
});

pub fn to_light(v: u8) -> f32 {
    LIGHT[usize::from(v)]
}

fn to_screen(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let v = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    (v * 255.0 + 0.5) as u8
}

fn to_lab(rgb: [u8; 3]) -> Lab {
    let [r, g, b] = rgb.map(to_light);
    let l = (0.412_221_47 * r + 0.536_332_54 * g + 0.051_445_993 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_84 * g + 0.629_978_7 * b).cbrt();
    [0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s, 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s, 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s]
}

fn from_lab([light, a, b]: Lab) -> [u8; 3] {
    let l = (light + 0.396_337_78 * a + 0.215_803_76 * b).powi(3);
    let m = (light - 0.105_561_346 * a - 0.063_854_17 * b).powi(3);
    let s = (light - 0.089_484_18 * a - 1.291_485_5 * b).powi(3);
    [4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_93 * s, -1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s, -0.004_196_086 * l - 0.703_418_6 * m + 1.707_614_7 * s].map(to_screen)
}

fn smooth(from: f32, to: f32, v: f32) -> f32 {
    let t = ((v - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A color's hue and strength in relation to its lightness. In the dark both
/// are little more than chance, so there they fade out.
fn tone([light, a, b]: Lab) -> [f32; 2] {
    let sure = smooth(0.04, 0.2, light) / light.max(0.02);
    [a * sure, b * sure]
}

/// A change with everything worked out that does not depend on the pixel.
struct Ready {
    from: Lab,
    from_tone: [f32; 2],
    to: Lab,
    to_tone: [f32; 2],
    reach: f32,
    /// How much a difference in lightness counts.
    by_light: f32,
    /// Differences inside the old color, turned and scaled into the new one.
    turn: [f32; 2],
    scale: f32,
}

fn ready(change: &Change) -> Option<Ready> {
    let (from, to) = (to_lab(color(&change.from)?), to_lab(color(&change.to)?));
    let (from_tone, to_tone) = (tone(from), tone(to));
    let long = |t: [f32; 2]| t[0].hypot(t[1]);
    let (a, b) = (long(from_tone), long(to_tone));
    // Between grays there is no direction to turn.
    let turn = if a < 0.02 || b < 0.02 { [1.0, 0.0] } else { [(from_tone[0] * to_tone[0] + from_tone[1] * to_tone[1]) / (a * b), (from_tone[0] * to_tone[1] - from_tone[1] * to_tone[0]) / (a * b)] };
    let share = (b / a.max(0.02)).min(1.0);
    // White, gray and black differ in nothing but their lightness.
    let by_light = 0.6 + (0.12 - 0.6) * smooth(0.03, 0.12, a);
    let scale = (to[0] / from[0].max(0.02)).clamp(0.4, 1.6);
    Some(Ready { from, from_tone, to, to_tone, reach: change.reach.clamp(0.02, 1.0), by_light, turn: turn.map(|t| t * share), scale })
}

impl Ready {
    /// How much a color belongs to the one that changes, 0 to 1.
    fn weight(&self, lab: Lab, tone: [f32; 2]) -> f32 {
        let (da, db, dl) = (tone[0] - self.from_tone[0], tone[1] - self.from_tone[1], (lab[0] - self.from[0]) * self.by_light);
        1.0 - smooth(self.reach * 0.6, self.reach, (da * da + db * db + dl * dl).sqrt())
    }

    fn apply(&self, lab: Lab, tone: [f32; 2]) -> Lab {
        let light = (self.to[0] + (lab[0] - self.from[0]) * self.scale).clamp(0.0, 1.0);
        let (x, y) = (tone[0] - self.from_tone[0], tone[1] - self.from_tone[1]);
        let a = self.to_tone[0] + x * self.turn[0] - y * self.turn[1];
        let b = self.to_tone[1] + x * self.turn[1] + y * self.turn[0];
        [light, a * light, b * light]
    }
}

/// A [`Recolor`] made ready for one texture.
pub struct Painter {
    /// With the hue as its cosine and sine.
    shift: Option<([f32; 2], Shift)>,
    changes: Vec<Ready>,
}

impl Recolor {
    /// Nothing would look different.
    pub fn is_none(&self) -> bool {
        self.all.is_none() && self.changes.is_empty()
    }

    /// Names a mistake in what was sent.
    pub fn check(&self) -> Result<(), String> {
        if self.changes.len() > MAX_CHANGES {
            return Err(format!("More than {MAX_CHANGES} colors cannot be changed at once."));
        }
        if let Some(bad) = self.changes.iter().find(|c| color(&c.from).is_none() || color(&c.to).is_none() || !c.reach.is_finite()) {
            return Err(format!("{} to {} is not a change of color.", bad.from, bad.to));
        }
        let Shift { hue, strength, light, .. } = self.all;
        if ![hue, strength, light].iter().all(|v| v.is_finite()) || !(0.0..=4.0).contains(&strength) || !(0.0..=4.0).contains(&light) {
            return Err("These values for all colors cannot be used.".into());
        }
        Ok(())
    }

    /// What it means for a texture. `None`: it stays as it is.
    pub fn for_texture(&self, path: &str) -> Option<Painter> {
        let changes: Vec<Ready> = self.changes.iter().filter(|c| c.only.as_deref().is_none_or(|o| o.eq_ignore_ascii_case(path))).filter_map(ready).collect();
        let shift = (!self.all.is_none()).then(|| {
            let turn = self.all.hue.to_radians();
            ([turn.cos(), turn.sin()], self.all)
        });
        (shift.is_some() || !changes.is_empty()).then_some(Painter { shift, changes })
    }
}

impl Painter {
    /// The new color, or `None` when it stays.
    pub fn paint(&self, rgb: [u8; 3]) -> Option<[u8; 3]> {
        let lab = to_lab(rgb);
        let tone = tone(lab);
        let mut out = lab;
        if let Some(([cos, sin], Shift { strength, light, one, .. })) = self.shift {
            let l = (lab[0] * light).clamp(0.0, 1.0);
            // As strong in relation to the new lightness as before.
            let k = strength * l / lab[0].max(1e-4);
            // For one hue the color is first turned to where the circle begins.
            let (a, b) = if one { (lab[1].hypot(lab[2]), 0.0) } else { (lab[1], lab[2]) };
            out = [l, (a * cos - b * sin) * k, (a * sin + b * cos) * k];
        }
        let mut touched = self.shift.is_some();
        for change in &self.changes {
            let w = change.weight(lab, tone);
            if w > 0.0 {
                touched = true;
                let new = change.apply(lab, tone);
                out = std::array::from_fn(|i| out[i] + (new[i] - out[i]) * w);
            }
        }
        touched.then(|| from_lab(out)).filter(|n| *n != rgb)
    }

    /// Paints the pixels of a block; whether any of them changed.
    pub fn paint_block(&self, block: &mut crate::bc7::Block) -> bool {
        let mut any = false;
        let mut last: Option<([u8; 3], [u8; 3])> = None;
        for pixel in block {
            let rgb = [pixel[0], pixel[1], pixel[2]];
            let new = match last {
                Some((old, new)) if old == rgb => new,
                _ => self.paint(rgb).unwrap_or(rgb),
            };
            last = Some((rgb, new));
            if new != rgb {
                pixel[..3].copy_from_slice(&new);
                any = true;
            }
        }
        any
    }
}

/// How far two colors are apart, measured the way a change's reach is.
fn distance(a: [u8; 3], b: [u8; 3]) -> f32 {
    let (one, two) = (to_lab(a), to_lab(b));
    let (s, t) = (tone(one), tone(two));
    let by_light = 0.6 + (0.12 - 0.6) * smooth(0.03, 0.12, s[0].hypot(s[1]));
    let (x, y, l) = (s[0] - t[0], s[1] - t[1], (one[0] - two[0]) * by_light);
    (x * x + y * y + l * l).sqrt()
}

/// Light that was added up, and how much.
type Sum = ([f32; 3], f32);

/// The main colors of a picture, given with how much each pixel counts; the
/// one with the largest part first.
pub fn main_colors(pixels: impl Iterator<Item = ([u8; 3], f32)>, most: usize) -> Vec<[u8; 3]> {
    let mut bins: std::collections::BTreeMap<[u8; 3], Sum> = std::collections::BTreeMap::new();
    for (rgb, weight) in pixels.filter(|p| p.1 > 0.0) {
        let bin = bins.entry(rgb.map(|v| v >> 4)).or_default();
        (0..3).for_each(|i| bin.0[i] += to_light(rgb[i]) * weight);
        bin.1 += weight;
    }
    let mut bins: Vec<Sum> = bins.into_values().collect();
    bins.sort_by(|a, b| b.1.total_cmp(&a.1));
    let whole: f32 = bins.iter().map(|b| b.1).sum();
    let shown = |(light, weight): &Sum| light.map(|v| to_screen(v / weight));
    let mut groups: Vec<([u8; 3], Sum)> = Vec::new();
    for bin in bins {
        let rgb = shown(&bin);
        match groups.iter_mut().find(|g| distance(g.0, rgb) < 0.1) {
            Some((_, sum)) => {
                (0..3).for_each(|i| sum.0[i] += bin.0[i]);
                sum.1 += bin.1;
            }
            None => groups.push((rgb, bin)),
        }
    }
    groups.sort_by(|a, b| b.1 .1.total_cmp(&a.1 .1));
    groups.iter().filter(|g| g.1 .1 > whole * 0.04).take(most).map(|g| shown(&g.1)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(from: &str, to: &str, reach: f32) -> Change {
        Change { from: from.into(), to: to.into(), reach, only: None }
    }
    fn paint(r: &Recolor, rgb: [u8; 3]) -> [u8; 3] {
        r.for_texture("a.vtex_c").and_then(|p| p.paint(rgb)).unwrap_or(rgb)
    }
    fn near(a: [u8; 3], b: [u8; 3], by: u8) -> bool {
        a.iter().zip(b).all(|(x, y)| x.abs_diff(y) <= by)
    }

    #[test]
    fn colors_survive_the_way_through_oklab() {
        for r in (0..=255).step_by(17) {
            for g in (0..=255).step_by(17) {
                for b in (0..=255).step_by(17) {
                    let rgb = [r as u8, g as u8, b as u8];
                    assert!(near(from_lab(to_lab(rgb)), rgb, 1), "{rgb:?} {:?}", from_lab(to_lab(rgb)));
                }
            }
        }
        assert!((to_lab([255, 255, 255])[0] - 1.0).abs() < 0.001);
        assert_eq!((color("#ff8000"), color("ff8000"), color("#ff80"), color("#gg0000")), (Some([255, 128, 0]), None, None, None));
    }

    #[test]
    fn a_color_changes_with_its_shadows_and_leaves_others_alone() {
        let r = Recolor { changes: vec![change("#d9822b", "#2b6fd9", 0.1)], ..Recolor::default() };
        assert!(near(paint(&r, [0xd9, 0x82, 0x2b]), [0x2b, 0x6f, 0xd9], 2), "the color itself: {:?}", paint(&r, [0xd9, 0x82, 0x2b]));
        // The same cloth in shadow: half the light, still the new hue.
        let half = |rgb: [u8; 3], by: f32| rgb.map(|v| to_screen(to_light(v) * by));
        let dark = paint(&r, half([0xd9, 0x82, 0x2b], 0.4));
        assert!(near(dark, half([0x2b, 0x6f, 0xd9], 0.4), 12), "{dark:?} {:?}", half([0x2b, 0x6f, 0xd9], 0.4));
        // Gray, green, white and skin stay.
        for other in [[90, 90, 90], [40, 160, 60], [245, 245, 245], [12, 11, 10], [120, 95, 80]] {
            assert_eq!(paint(&r, other), other);
        }
        // Further around it more goes along.
        let wide = Recolor { changes: vec![change("#d9822b", "#2b6fd9", 0.3)], ..Recolor::default() };
        assert_ne!(paint(&wide, [120, 95, 80]), [120, 95, 80]);
    }

    #[test]
    fn black_and_white_are_told_apart_by_their_light() {
        let r = Recolor { changes: vec![change("#202020", "#8c1c1c", 0.15)], ..Recolor::default() };
        assert!(near(paint(&r, [0x20, 0x20, 0x20]), [0x8c, 0x1c, 0x1c], 3), "{:?}", paint(&r, [0x20; 3]));
        assert_eq!(paint(&r, [230, 230, 230]), [230, 230, 230]);
        // A color turned into gray loses its hue altogether.
        let gray = Recolor { changes: vec![change("#c02020", "#808080", 0.4)], ..Recolor::default() };
        let [a, b, c] = paint(&gray, [0xc0, 0x30, 0x20]);
        assert!(a.abs_diff(b) < 6 && b.abs_diff(c) < 6, "{a} {b} {c}");
    }

    #[test]
    fn everything_can_be_shifted_and_later_changes_win() {
        let all = |hue: f32, strength: f32, light: f32| Recolor { all: Shift { hue, strength, light, one: false }, ..Recolor::default() };
        assert!(all(360.0, 1.0, 1.0).is_none() && all(0.0, 1.0, 1.0).for_texture("a").is_none());
        let [r, g, b] = paint(&all(0.0, 0.0, 1.0), [200, 60, 30]);
        assert!(r.abs_diff(g) <= 2 && g.abs_diff(b) <= 2, "gray: {r} {g} {b}");
        let turned = paint(&all(180.0, 1.0, 1.0), [200, 60, 30]);
        assert!(turned[2] > turned[0], "the other side of the circle: {turned:?}");
        let brighter = paint(&all(0.0, 1.0, 1.3), [100, 60, 30]);
        assert!(brighter.iter().zip([100, 60, 30]).all(|(a, b)| *a > b), "{brighter:?}");
        let mut r = all(180.0, 1.0, 1.0);
        r.changes = vec![change("#c83c1e", "#00ff00", 0.2), change("#c83c1e", "#1e3cc8", 0.2)];
        assert!(near(paint(&r, [0xc8, 0x3c, 0x1e]), [0x1e, 0x3c, 0xc8], 3), "the last one counts");
    }

    #[test]
    fn everything_can_get_one_hue() {
        let r = Recolor { all: Shift { hue: 140.0, one: true, ..Shift::default() }, ..Recolor::default() };
        assert!(!r.is_none() && !Recolor { all: Shift { one: true, ..Shift::default() }, ..Recolor::default() }.is_none(), "one hue for all is a change, whichever it is");
        for rgb in [[200, 60, 30], [40, 70, 190], [150, 40, 160]] {
            let [r, g, b] = paint(&r, rgb);
            assert!(g > r && g > b, "green: {rgb:?} becomes {:?}", [r, g, b]);
        }
        assert!(near(paint(&r, [120, 120, 120]), [120, 120, 120], 2), "gray has none");
        let read: Recolor = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert_eq!(read, r);
        assert!(!serde_json::to_string(&Recolor::default()).unwrap().contains("one"));
    }

    #[test]
    fn the_main_colors_of_a_picture() {
        let mut pixels = vec![([200u8, 60, 30], 1.0f32); 60];
        pixels.extend([([196, 64, 34], 1.0); 20]);
        pixels.extend([([40, 70, 190], 1.0); 30]);
        pixels.extend([([10, 200, 10], 1.0); 2]);
        pixels.push(([255, 255, 255], 0.0));
        let found = main_colors(pixels.into_iter(), 4);
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(near(found[0], [199, 61, 31], 2) && near(found[1], [40, 70, 190], 1), "{found:?}");
        assert!(main_colors(std::iter::empty(), 4).is_empty());
    }

    /// The window's drawing program and its own copy of this file have to give
    /// the same colors: an interface check compares them with these examples.
    /// `DCMM_WRITE_EXAMPLES=1` writes them anew.
    #[test]
    fn the_examples_for_the_window_are_what_comes_out_here() {
        #[derive(Serialize, Deserialize)]
        struct Example {
            recolor: Recolor,
            colors: Vec<[u8; 3]>,
            painted: Vec<[u8; 3]>,
        }
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/recolor.json");
        let mut colors: Vec<[u8; 3]> = Vec::new();
        for r in [0u8, 24, 70, 128, 200, 255] {
            for g in [0u8, 40, 95, 160, 255] {
                for b in [0u8, 43, 110, 180, 255] {
                    colors.push([r, g, b]);
                }
            }
        }
        colors.extend([[0xd9, 0x82, 0x2b], [0xa8, 0x5f, 0x1c], [0x60, 0x33, 0x0c], [0xe8, 0x9a, 0x50], [90, 92, 88], [12, 11, 10], [120, 95, 80]]);
        let recolors = [
            Recolor { changes: vec![change("#d9822b", "#2b6fd9", 0.12)], ..Recolor::default() },
            Recolor { changes: vec![change("#d9822b", "#e8e8e8", 0.3), change("#5a5c58", "#803020", 0.2)], ..Recolor::default() },
            Recolor { changes: vec![change("#101010", "#4060ff", 0.4), change("#ffffff", "#101010", 0.25)], ..Recolor::default() },
            Recolor { all: Shift { hue: 75.0, strength: 1.4, light: 0.8, one: false }, changes: vec![change("#c8a02b", "#20c060", 0.5)] },
            Recolor { all: Shift { hue: -120.0, strength: 0.3, light: 1.5, one: false }, changes: vec![] },
            Recolor { all: Shift { hue: 150.0, strength: 1.2, light: 0.9, one: true }, changes: vec![change("#2b2bc8", "#c02060", 0.3)] },
        ];
        let made: Vec<Example> = recolors.into_iter().map(|recolor| Example { painted: colors.iter().map(|c| paint(&recolor, *c)).collect(), colors: colors.clone(), recolor }).collect();
        if std::env::var_os("DCMM_WRITE_EXAMPLES").is_some() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, serde_json::to_string(&made).unwrap() + "\n").unwrap();
        }
        let kept: Vec<Example> = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(kept.len(), made.len());
        for (kept, made) in kept.iter().zip(&made) {
            assert_eq!((&kept.recolor, &kept.colors), (&made.recolor, &made.colors));
            // The last digit may differ from one kind of processor to another.
            assert!(kept.painted.iter().zip(&made.painted).all(|(a, b)| near(*a, *b, 1)), "write them anew with DCMM_WRITE_EXAMPLES=1");
        }
    }

    #[test]
    fn a_change_can_be_for_one_texture_and_nonsense_is_refused() {
        let mut r = Recolor { changes: vec![Change { only: Some("Models/Coat.vtex_c".into()), ..change("#ff0000", "#0000ff", 0.2) }], ..Recolor::default() };
        assert!(r.for_texture("models/coat.vtex_c").is_some() && r.for_texture("models/hat.vtex_c").is_none());
        assert!(r.check().is_ok());
        r.changes[0].to = "blue".into();
        assert!(r.check().unwrap_err().contains("blue"));
        r.changes = vec![change("#ff0000", "#0000ff", 0.2); MAX_CHANGES + 1];
        assert!(r.check().is_err());
        assert!(Recolor { all: Shift { hue: f32::NAN, ..Shift::default() }, ..Recolor::default() }.check().is_err());
        // Missing values are the ones that change nothing.
        let read: Recolor = serde_json::from_str("{\"all\":{\"hue\":20}}").unwrap();
        assert_eq!(read, Recolor { all: Shift { hue: 20.0, ..Shift::default() }, changes: vec![] });
    }
}
