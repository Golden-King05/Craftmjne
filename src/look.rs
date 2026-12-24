//! The **world** half of a shader file: how light behaves, the colour grade, and what the sky
//! looks like by day, at sunrise and sunset, and at night.
//!
//! Every setting is one row of [`KNOBS`]; the file format, the layering, the dev editor's
//! sliders and their help text all come from that table. A file only holds what it changes:
//!
//! ```json
//! { "world": { "sunset.horizon": "#ff8a3c", "night.stars": 1.0, "grade.saturation": 1.15 } }
//! ```
//!
//! With nothing set the game looks as it did before these settings existed.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::light::{LEVEL_STEP, MAX_LIGHT};
use crate::sky::{CYCLE_SECONDS, DAY_SECONDS};

/// A value in a file: a number, or a `#rrggbb` colour.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Value {
    Number(f32),
    Color(String),
}

/// Where a knob sits in the editor.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Day,
    Sunrise,
    Sunset,
    Night,
    Light,
    Color,
    View,
}

impl Tab {
    pub const ALL: [Tab; 7] = [Tab::Day, Tab::Sunrise, Tab::Sunset, Tab::Night, Tab::Light, Tab::Color, Tab::View];

    pub fn name(self) -> &'static str {
        match self {
            Tab::Day => "Day",
            Tab::Sunrise => "Sunrise",
            Tab::Sunset => "Sunset",
            Tab::Night => "Night",
            Tab::Light => "Light",
            Tab::Color => "Color",
            Tab::View => "View",
        }
    }

    /// The time of day (seconds into the cycle) that shows this tab's settings, if it has one.
    pub fn time(self) -> Option<f32> {
        match self {
            Tab::Day => Some(DAY_SECONDS * 0.5),
            Tab::Sunrise => Some(20.0),
            Tab::Sunset => Some(DAY_SECONDS - 20.0),
            Tab::Night => Some(DAY_SECONDS + (CYCLE_SECONDS - DAY_SECONDS) * 0.5),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Number { min: f32, max: f32, default: f32 },
    /// `default` is sRGB `0..=1`; `None` means "leave it as the day/night blend has it".
    Color { default: Option<[f32; 3]> },
}

#[derive(Clone, Copy, Debug)]
pub struct Knob {
    pub key: &'static str,
    pub name: &'static str,
    /// One plain sentence for someone who has never written a shader.
    pub help: &'static str,
    pub tab: Tab,
    pub kind: Kind,
}

const fn number(tab: Tab, key: &'static str, name: &'static str, min: f32, max: f32, default: f32, help: &'static str) -> Knob {
    Knob { key, name, help, tab, kind: Kind::Number { min, max, default } }
}

const fn color(tab: Tab, key: &'static str, name: &'static str, default: Option<[f32; 3]>, help: &'static str) -> Knob {
    Knob { key, name, help, tab, kind: Kind::Color { default } }
}

const SKY: [f32; 3] = [0.53, 0.73, 0.90];
const NIGHT: [f32; 3] = [0.03, 0.04, 0.09];
const WHITE: [f32; 3] = [1.0, 1.0, 1.0];

pub const KNOBS: &[Knob] = &[
    color(Tab::Day, "day.sky", "Sky overhead", Some(SKY), "The colour of the sky straight up at midday."),
    color(Tab::Day, "day.horizon", "Horizon", Some(SKY), "The sky where it meets the land. Distant land fades into this colour."),
    color(Tab::Day, "day.light", "Sunlight colour", Some(WHITE), "The colour the sun paints everything under open sky."),
    number(Tab::Day, "day.strength", "Sunlight power", 0.0, 1.5, 1.0, "How bright daylight is."),
    color(Tab::Day, "sun.tint", "Sun colour", Some(WHITE), "Tints the sun's disc."),
    number(Tab::Day, "sun.size", "Sun size", 0.2, 3.0, 1.0, "How big the sun looks."),
    color(Tab::Sunrise, "sunrise.sky", "Sky overhead", None, "The sky straight up as the sun rises."),
    color(Tab::Sunrise, "sunrise.horizon", "Horizon", None, "The band along the land as the sun rises."),
    color(Tab::Sunrise, "sunrise.light", "Light colour", None, "What colour the low sun paints the world."),
    color(Tab::Sunrise, "sunrise.glow", "Glow colour", Some([1.0, 0.62, 0.3]), "The halo in the sky around the rising sun."),
    number(Tab::Sunrise, "sunrise.glow_strength", "Glow power", 0.0, 2.0, 0.0, "How strong that halo is. 0 is none."),
    number(Tab::Sunrise, "twilight.minutes", "Twilight length", 0.2, 5.0, 1.5, "Minutes the sunrise and sunset looks take to fade in and out."),
    color(Tab::Sunset, "sunset.sky", "Sky overhead", None, "The sky straight up as the sun sets."),
    color(Tab::Sunset, "sunset.horizon", "Horizon", None, "The band along the land as the sun sets."),
    color(Tab::Sunset, "sunset.light", "Light colour", None, "What colour the setting sun paints the world."),
    color(Tab::Sunset, "sunset.glow", "Glow colour", Some([1.0, 0.45, 0.2]), "The halo in the sky around the setting sun."),
    number(Tab::Sunset, "sunset.glow_strength", "Glow power", 0.0, 2.0, 0.0, "How strong that halo is. 0 is none."),
    color(Tab::Night, "night.sky", "Sky overhead", Some(NIGHT), "The sky straight up at night."),
    color(Tab::Night, "night.horizon", "Horizon", Some(NIGHT), "The sky along the land at night, and what distant land fades into."),
    color(Tab::Night, "night.light", "Moonlight colour", Some(WHITE), "The colour of light outdoors at night."),
    number(Tab::Night, "night.strength", "Moonlight power", 0.0, 1.0, 0.22, "How bright the night is outdoors. 0 is pitch black."),
    number(Tab::Night, "night.stars", "Stars", 0.0, 1.5, 0.0, "How bright the stars are. 0 is none."),
    color(Tab::Night, "moon.tint", "Moon colour", Some(WHITE), "Tints the moon's disc."),
    number(Tab::Night, "moon.size", "Moon size", 0.2, 3.0, 1.0, "How big the moon looks."),
    number(Tab::Light, "light.range", "Light range", 4.0, 32.0, 16.0, "How many blocks a full-strength light reaches."),
    number(Tab::Light, "light.ambient", "Darkest dark", 0.0, 0.5, 0.055, "How visible a place with no light at all is."),
    number(Tab::Light, "light.torch_strength", "Block light power", 0.0, 2.0, 1.0, "Brightness of all light from torches and other blocks."),
    color(Tab::Light, "light.torch_tint", "Block light tint", Some(WHITE), "Colours all light from blocks: warmer, colder, anything."),
    number(Tab::Light, "light.corner_shadow", "Corner shadows", 0.0, 1.8, 1.0, "The soft darkening where blocks meet. 0 turns it off."),
    number(Tab::Light, "light.side_shadow", "Face shading", 0.0, 1.8, 1.0, "How much darker sides and undersides are than tops. 0 turns it off."),
    number(Tab::Color, "grade.brightness", "Exposure", 0.2, 2.5, 1.0, "Brightens or darkens the whole picture."),
    number(Tab::Color, "grade.contrast", "Contrast", 0.5, 1.8, 1.0, "Pushes darks darker and lights lighter."),
    number(Tab::Color, "grade.saturation", "Saturation", 0.0, 2.0, 1.0, "How vivid colours are. 0 is black and white."),
    color(Tab::Color, "grade.filter", "Colour filter", Some(WHITE), "Like a tinted pane in front of the camera."),
    number(Tab::View, "view.fog_start", "Fog starts", 0.05, 1.0, 0.55, "Where distant haze begins, as a share of the view distance."),
    number(Tab::View, "view.fog_end", "Fog ends", 0.3, 1.2, 0.95, "Where land is completely lost in the haze."),
    number(Tab::View, "view.water_opacity", "Water opacity", 0.1, 1.0, 0.72, "How solid water looks."),
];

pub fn knob(key: &str) -> Option<&'static Knob> {
    KNOBS.iter().find(|k| k.key == key)
}

/// The settings in force, plus the few the mesher and light engine read per cell.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldLook {
    values: BTreeMap<String, Value>,
    pub ambient: f32,
    pub corner_shadow: f32,
    pub side_shadow: f32,
    /// Stored light lost per block travelled (`light::LEVEL_STEP` by default).
    pub light_step: u8,
}

impl Default for WorldLook {
    fn default() -> Self {
        Self::new(&BTreeMap::new())
    }
}

/// What the sky is doing at one moment. Colours are sRGB `0..=1` except `light` and `glow`,
/// which are linear multipliers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyNow {
    pub zenith: [f32; 3],
    pub horizon: [f32; 3],
    pub light: [f32; 3],
    pub glow: [f32; 3],
    pub stars: f32,
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t)
}

fn linear(c: [f32; 3]) -> [f32; 3] {
    c.map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) })
}

/// How far into the twilight look `seconds` away from a horizon crossing is: 1 at the crossing.
fn twilight(seconds: f32, length: f32) -> f32 {
    let t = (1.0 - seconds / length.max(1.0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl WorldLook {
    pub fn new(values: &BTreeMap<String, Value>) -> Self {
        let mut look = Self { values: values.clone(), ambient: 0.0, corner_shadow: 1.0, side_shadow: 1.0, light_step: LEVEL_STEP };
        look.ambient = look.number("light.ambient");
        look.corner_shadow = look.number("light.corner_shadow");
        look.side_shadow = look.number("light.side_shadow");
        look.light_step = (MAX_LIGHT as f32 / look.number("light.range")).round().clamp(1.0, 255.0) as u8;
        look
    }

    /// A number setting, clamped to its knob's range.
    pub fn number(&self, key: &str) -> f32 {
        let Some(Kind::Number { min, max, default }) = knob(key).map(|k| k.kind) else { return 0.0 };
        match self.values.get(key) {
            Some(Value::Number(v)) if v.is_finite() => v.clamp(min, max),
            _ => default,
        }
    }

    /// A colour setting (sRGB), or `None` if neither the file nor the knob gives one.
    pub fn color(&self, key: &str) -> Option<[f32; 3]> {
        if let Some(Value::Color(text)) = self.values.get(key) {
            if let Some(c) = crate::shaders::parse_color(text) {
                return Some(c.map(|v| v as f32 / 255.0));
            }
        }
        match knob(key)?.kind {
            Kind::Color { default } => default,
            Kind::Number { .. } => None,
        }
    }

    fn solid(&self, key: &str) -> [f32; 3] {
        self.color(key).unwrap_or(WHITE)
    }

    /// The sky `elapsed` seconds into the cycle, with the sun `daylight` high (0..1) and
    /// `moon` the linear tint of tonight's moon.
    pub fn sky_at(&self, elapsed: f32, daylight: f32, moon: [f32; 3]) -> SkyNow {
        let d = daylight;
        let mut zenith = mix(self.solid("night.sky"), self.solid("day.sky"), d);
        let mut horizon = mix(self.solid("night.horizon"), self.solid("day.horizon"), d);
        let night_light = linear(self.solid("night.light"));
        let night_light = std::array::from_fn(|c| night_light[c] * moon[c]);
        let mut light = mix(night_light, linear(self.solid("day.light")), d);
        let strength = self.number("night.strength") + (self.number("day.strength") - self.number("night.strength")) * d;
        let mut glow = [0.0; 3];
        let length = self.number("twilight.minutes") * 60.0;
        for (when, away) in [("sunrise", elapsed.min(CYCLE_SECONDS - elapsed)), ("sunset", (elapsed - DAY_SECONDS).abs())] {
            let w = twilight(away, length);
            if w <= 0.0 {
                continue;
            }
            if let Some(c) = self.color(&format!("{when}.sky")) {
                zenith = mix(zenith, c, w);
            }
            if let Some(c) = self.color(&format!("{when}.horizon")) {
                horizon = mix(horizon, c, w);
            }
            if let Some(c) = self.color(&format!("{when}.light")) {
                light = mix(light, linear(c), w);
            }
            let power = self.number(&format!("{when}.glow_strength")) * w;
            let tint = linear(self.solid(&format!("{when}.glow")));
            glow = std::array::from_fn(|c| glow[c] + tint[c] * power);
        }
        SkyNow {
            zenith,
            horizon,
            light: light.map(|v| v * strength),
            glow,
            stars: self.number("night.stars") * (1.0 - d),
        }
    }

    /// The colour grade on a linear colour. `chunk.wgsl` and `skydome.wgsl` do the same.
    pub fn grade(&self, color: [f32; 3]) -> [f32; 3] {
        let exposure = self.number("grade.brightness");
        let contrast = self.number("grade.contrast");
        let saturation = self.number("grade.saturation");
        let filter = linear(self.solid("grade.filter"));
        let c: [f32; 3] = std::array::from_fn(|i| (color[i] * exposure * filter[i] - 0.18) * contrast + 0.18);
        let luma = c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722;
        c.map(|v| (luma + (v - luma) * saturation).max(0.0))
    }

    /// The linear multiplier on all light from blocks.
    pub fn block_light(&self) -> [f32; 3] {
        let power = self.number("light.torch_strength");
        linear(self.solid("light.torch_tint")).map(|v| v * power)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(pairs: &[(&str, Value)]) -> WorldLook {
        WorldLook::new(&pairs.iter().map(|(k, v)| (k.to_string(), v.clone())).collect())
    }

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4)
    }

    #[test]
    fn with_nothing_set_the_sky_and_grade_are_what_the_game_always_drew() {
        let l = WorldLook::default();
        assert_eq!(l.light_step, LEVEL_STEP);
        assert!((l.ambient - crate::light::AMBIENT_LIGHT).abs() < 1e-6);
        let noon = l.sky_at(DAY_SECONDS * 0.5, 1.0, [1.0; 3]);
        assert!(close(noon.zenith, SKY) && close(noon.horizon, SKY) && close(noon.light, [1.0; 3]));
        let night = l.sky_at(DAY_SECONDS + 300.0, 0.0, [1.0, 0.5, 0.5]);
        assert!(close(night.zenith, NIGHT) && close(night.light, [0.22, 0.11, 0.11]));
        assert_eq!((night.glow, night.stars), ([0.0; 3], 0.0));
        assert!(close(l.grade([0.3, 0.5, 0.9]), [0.3, 0.5, 0.9]));
        assert!(close(l.block_light(), [1.0; 3]));
    }

    #[test]
    fn a_sunset_colour_shows_at_sunset_and_not_at_noon_or_sunrise() {
        let l = look(&[("sunset.horizon", Value::Color("#ff0000".into())), ("sunset.glow_strength", Value::Number(1.0))]);
        let at = |t| l.sky_at(t, 0.5, [1.0; 3]);
        assert!(close(at(DAY_SECONDS).horizon, [1.0, 0.0, 0.0]));
        assert!(at(DAY_SECONDS).glow[0] > 0.9);
        for t in [DAY_SECONDS * 0.5, 0.0] {
            assert!(!close(at(t).horizon, [1.0, 0.0, 0.0]), "{t}");
            assert_eq!(at(t).glow, [0.0; 3], "{t}");
        }
    }

    #[test]
    fn numbers_are_held_to_their_range_and_drive_the_light_engine() {
        let l = look(&[("light.range", Value::Number(1000.0)), ("light.ambient", Value::Number(-1.0))]);
        assert_eq!((l.light_step, l.ambient), (8, 0.0));
        assert_eq!(look(&[("light.range", Value::Number(8.0))]).light_step, 32);
    }

    #[test]
    fn saturation_nought_is_grey_and_every_knob_has_one_row() {
        let grey = look(&[("grade.saturation", Value::Number(0.0))]).grade([0.8, 0.2, 0.1]);
        assert!((grey[0] - grey[1]).abs() < 1e-6 && (grey[1] - grey[2]).abs() < 1e-6, "{grey:?}");
        let mut keys: Vec<_> = KNOBS.iter().map(|k| k.key).collect();
        keys.sort();
        keys.dedup();
        assert_eq!(keys.len(), KNOBS.len());
    }
}
