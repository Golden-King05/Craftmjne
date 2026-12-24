//! Block shaders: how a block is coloured, part by part and biome by biome.
//!
//! A *shader file* is JSON in a `shaders/` folder of the game, of a mod's
//! `resourcepack/`, or of a player's resource pack. Every `*.json` file there is read;
//! later layers win field by field (see [`ShaderSet::merge`]).
//!
//! ```json
//! {
//!   "blocks": {
//!     "grass": {
//!       "top":     { "color": "#5aa832", "biomes": { "forest": { "color": "#2f7d1f" } } },
//!       "overlay": { "color": "#5aa832", "brightness": 1.1 }
//!     }
//!   }
//! }
//! ```
//!
//! The parts are `top`, `side`, `bottom` and `overlay` (the tinted decal on a grass
//! block's sides), plus `all`, which means "every layer the biome colours" (grass: its
//! top and its overlay, not the dirt), or every face for a block the biome doesn't colour.
//!
//! A file can also hold `"world"` (how the sky, light and colour grade look: `look.rs`) and
//! `"lights"` (what particular blocks give off and let through: [`BlockLight`]).
//!
//! - `color` (`#rrggbb`) **replaces** the biome colour on a layer the biome colours, and
//!   **multiplies** the texture on any other.
//! - `brightness` multiplies on top (1.0 leaves it as it is).
//! - `biomes` overrides either of those in one biome. A column is judged by its *region*
//!   biome (see [`SHADER_BIOMES`]), and colours blend across biome borders.
//!
//! In a mod's pack a plain block name means the mod's own block if it has one.
//! Nothing here can change what a block *does*: this is drawing only.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::biome::{region_biome_at, Biome, ClimateMaps};
use crate::blocks::{BlockId, BlockRegistry, Tables};
use crate::light::MAX_LEVEL;
use crate::look::{Value, WorldLook};
use crate::overlay::KindDir;

/// The biomes a shader can tell apart: the ones a column's *region* can be. (Mountains
/// and seas are decided by height, which the mesher doesn't have.)
pub const SHADER_BIOMES: [Biome; 4] = [Biome::Plains, Biome::Forest, Biome::AlphaPlains, Biome::Snow];

/// How far (blocks) either side a column looks for biomes to blend between.
const BLEND_REACH: i32 = 4;

/// A layer of a block that can be shaded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Top,
    Side,
    Bottom,
    Overlay,
}

impl Part {
    pub const ALL: [Part; 4] = [Part::Top, Part::Side, Part::Bottom, Part::Overlay];

    pub fn name(self) -> &'static str {
        match self {
            Part::Top => "top",
            Part::Side => "side",
            Part::Bottom => "bottom",
            Part::Overlay => "overlay",
        }
    }

    /// The part a cube face (`0..6`, as in `blocks.rs`) belongs to.
    pub fn of_face(face: usize) -> Part {
        match face {
            2 => Part::Top,
            3 => Part::Bottom,
            _ => Part::Side,
        }
    }
}

/// A colour and brightness, each optional.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tint {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brightness: Option<f32>,
}

impl Tint {
    pub fn is_empty(&self) -> bool {
        self.color.is_none() && self.brightness.is_none()
    }

    fn merge(&mut self, over: &Tint) {
        if over.color.is_some() {
            self.color.clone_from(&over.color);
        }
        if over.brightness.is_some() {
            self.brightness = over.brightness;
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PartStyle {
    #[serde(flatten)]
    pub base: Tint,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub biomes: BTreeMap<String, Tint>,
}

impl PartStyle {
    pub fn is_empty(&self) -> bool {
        self.base.is_empty() && self.biomes.values().all(Tint::is_empty)
    }
}

/// Part name (`top`, ..., `all`) to its style.
pub type BlockShader = BTreeMap<String, PartStyle>;

/// Every block's shader, by block id as written (`grass`, `mymod:granite`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ShaderSet {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub blocks: BTreeMap<String, BlockShader>,
    /// The world's look (`look.rs`): setting name to value.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub world: BTreeMap<String, Value>,
    /// How particular blocks give off and let through light.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub lights: BTreeMap<String, BlockLight>,
}

/// A change to one block's light. What isn't set stays as the block's own file has it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BlockLight {
    /// Brightness it gives off, `0..=16`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub level: Option<u32>,
    /// The colour of that light.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// How much of each colour passes through the block (`#ffffff` is all of it). Opaque
    /// blocks stop light whatever this says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub through: Option<String>,
}

impl BlockLight {
    pub fn is_empty(&self) -> bool {
        self.level.is_none() && self.color.is_none() && self.through.is_none()
    }

    fn merge(&mut self, over: &BlockLight) {
        self.level = over.level.or(self.level);
        if over.color.is_some() {
            self.color.clone_from(&over.color);
        }
        if over.through.is_some() {
            self.through.clone_from(&over.through);
        }
    }
}

impl ShaderSet {
    pub fn is_empty(&self) -> bool {
        self.blocks.values().all(|b| b.values().all(PartStyle::is_empty))
            && self.world.is_empty()
            && self.lights.values().all(BlockLight::is_empty)
    }

    /// Lays `over` on top: a field it sets wins, one it doesn't keeps what was there.
    pub fn merge(&mut self, over: &ShaderSet) {
        self.world.extend(over.world.clone());
        for (block, light) in &over.lights {
            self.lights.entry(block.clone()).or_default().merge(light);
        }
        for (block, parts) in &over.blocks {
            let mine = self.blocks.entry(block.clone()).or_default();
            for (part, style) in parts {
                let into = mine.entry(part.clone()).or_default();
                into.base.merge(&style.base);
                for (biome, tint) in &style.biomes {
                    into.biomes.entry(biome.clone()).or_default().merge(tint);
                }
            }
        }
    }

    /// Changes one value of one block part (`biome: None` for every biome), and drops
    /// whatever that leaves empty.
    pub fn edit(&mut self, block: &str, part: &str, biome: Option<Biome>, change: impl FnOnce(&mut Tint)) {
        let parts = self.blocks.entry(block.to_string()).or_default();
        let style = parts.entry(part.to_string()).or_default();
        match biome {
            None => change(&mut style.base),
            Some(b) => change(style.biomes.entry(b.name().to_string()).or_default()),
        }
        style.biomes.retain(|_, t| !t.is_empty());
        parts.retain(|_, s| !s.is_empty());
        self.blocks.retain(|_, p| !p.is_empty());
    }

    /// Changes one block's light, dropping the entry if nothing is left.
    pub fn edit_light(&mut self, block: &str, change: impl FnOnce(&mut BlockLight)) {
        let entry = self.lights.entry(block.to_string()).or_default();
        change(entry);
        self.lights.retain(|_, l| !l.is_empty());
    }

    /// What is set for exactly this block, part and biome choice (not what it falls back to).
    pub fn get(&self, block: &str, part: &str, biome: Option<Biome>) -> Tint {
        let style = self.blocks.get(block).and_then(|p| p.get(part));
        match (style, biome) {
            (Some(s), None) => s.base.clone(),
            (Some(s), Some(b)) => s.biomes.get(b.name()).cloned().unwrap_or_default(),
            (None, _) => Tint::default(),
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".to_string())
    }
}

/// `"#rrggbb"` (the `#` is optional) as bytes.
pub fn parse_color(text: &str) -> Option<[u8; 3]> {
    let hex = text.trim().trim_start_matches('#');
    if hex.len() != 6 || !hex.is_ascii() {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([byte(0)?, byte(2)?, byte(4)?])
}

pub fn format_color([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// A colour as picked (sRGB) to the linear multiplier the mesher uses, so what you pick
/// is about what you see.
pub fn srgb_to_linear(c: [u8; 3]) -> [f32; 3] {
    c.map(|v| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    })
}

/// The inverse of [`srgb_to_linear`], for showing a tint as a colour.
pub fn linear_to_srgb(c: [f32; 3]) -> [u8; 3] {
    c.map(|v| {
        let v = v.clamp(0.0, 1.0);
        let s = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
        (s * 255.0).round() as u8
    })
}

/// Reads every shader file under `dirs` (lowest priority first), qualifying block names by
/// whose folder they're in. A file that can't be read is skipped with a note.
pub fn load_shaders(dirs: &[KindDir]) -> (ShaderSet, Vec<String>) {
    let (mut set, mut notes) = (ShaderSet::default(), Vec::new());
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(&dir.dir) else { continue };
        let mut paths: Vec<_> = entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
        paths.sort();
        for path in paths {
            match read_file(&path) {
                Ok(mut file) => {
                    file.world.retain(|key, _| {
                        let known = crate::look::knob(key).is_some();
                        if !known {
                            notes.push(format!("{}: unknown world setting {key:?}", path.display()));
                        }
                        known
                    });
                    set.merge(&qualify(file, dir))
                }
                Err(why) => notes.push(format!("{}: {why}", path.display())),
            }
        }
    }
    (set, notes)
}

fn read_file(path: &Path) -> Result<ShaderSet, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

fn qualify(file: ShaderSet, dir: &KindDir) -> ShaderSet {
    let qualify = |name: String| dir.qualify_ref(&name, |l| &l.things);
    let blocks = file.blocks.into_iter().map(|(name, v)| (qualify(name), v)).collect();
    let lights = file.lights.into_iter().map(|(name, v)| (qualify(name), v)).collect();
    ShaderSet { blocks, lights, world: file.world }
}

/// What the packs in force say, kept so the dev editor can lay its changes over it.
#[derive(bevy::prelude::Resource, Default)]
pub struct PackShaders(pub ShaderSet);

/// One layer of one block, ready for the mesher.
#[derive(Clone, Debug, Default, PartialEq)]
struct CompiledPart {
    color: Option<[f32; 3]>,
    brightness: Option<f32>,
    /// Parallel to [`SHADER_BIOMES`].
    biomes: [(Option<[f32; 3]>, Option<f32>); SHADER_BIOMES.len()],
    has_biomes: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct CompiledShader {
    parts: [Option<CompiledPart>; 4],
}

fn compile_tint(t: &Tint) -> (Option<[f32; 3]>, Option<f32>) {
    let color = t.color.as_deref().and_then(parse_color).map(srgb_to_linear);
    (color, t.brightness.filter(|b| b.is_finite()).map(|b| b.clamp(0.0, 4.0)))
}

fn compile_part(style: &PartStyle) -> Option<CompiledPart> {
    if style.is_empty() {
        return None;
    }
    let (color, brightness) = compile_tint(&style.base);
    let mut part = CompiledPart { color, brightness, ..Default::default() };
    for (i, biome) in SHADER_BIOMES.iter().enumerate() {
        if let Some(t) = style.biomes.get(biome.name()) {
            part.biomes[i] = compile_tint(t);
            part.has_biomes |= !t.is_empty();
        }
    }
    Some(part)
}

/// Whether the biome colours `part` of block `id`.
pub fn part_is_tinted(tables: &Tables, id: BlockId, part: Part) -> bool {
    let face = |f: usize| id as usize * 6 + f;
    match part {
        Part::Top => tables.tinted[face(2)],
        Part::Bottom => tables.tinted[face(3)],
        Part::Side => [0, 1, 4, 5].iter().any(|&f| tables.tinted[face(f)]),
        Part::Overlay => [0, 1, 2, 3, 4, 5].iter().any(|&f| tables.has_overlay[face(f)]),
    }
}

/// The set turned into a table indexed by block id. A `block@layer` variant takes its
/// block's shader. A name that isn't a block is ignored (its mod may be switched off).
pub fn compile_shaders(set: &ShaderSet, registry: &BlockRegistry, tables: &Tables) -> Vec<Option<Arc<CompiledShader>>> {
    let mut out: Vec<Option<Arc<CompiledShader>>> = vec![None; registry.defs.len()];
    for (name, parts) in &set.blocks {
        let Ok(id) = registry.by_name(name) else { continue };
        let tinted_any = Part::ALL.iter().any(|&p| part_is_tinted(tables, id, p));
        let mut shader = CompiledShader::default();
        for (i, part) in Part::ALL.into_iter().enumerate() {
            // `all` is the fallback for the tinted layers, or for every face of an untinted block.
            let covered_by_all = if tinted_any { part_is_tinted(tables, id, part) } else { part != Part::Overlay };
            let mut style = if covered_by_all { parts.get("all").cloned().unwrap_or_default() } else { PartStyle::default() };
            if let Some(own) = parts.get(part.name()) {
                style.base.merge(&own.base);
                for (biome, tint) in &own.biomes {
                    style.biomes.entry(biome.clone()).or_default().merge(tint);
                }
            }
            shader.parts[i] = compile_part(&style);
        }
        if shader.parts.iter().any(Option::is_some) {
            out[id as usize] = Some(Arc::new(shader));
        }
    }
    for id in 0..out.len() {
        let base = tables.base_of[id] as usize;
        if tables.layer_of[id] != 0 && out[id].is_none() {
            out[id] = out[base].clone();
        }
    }
    // The top half of a tall plant (or the dummy) follows its bottom half.
    for id in 1..out.len() {
        if out[id].is_none() {
            if let Some(lower) = registry.lower_half(id as BlockId) {
                out[id] = out[lower as usize].clone();
            }
        }
    }
    out
}

/// Puts everything a set says into the tables: block colours, the world's look and block
/// light. Settings the set doesn't mention go back to the blocks' own.
pub fn apply(set: &ShaderSet, registry: &BlockRegistry, tables: &mut Tables) {
    tables.shaders = compile_shaders(set, registry, tables);
    tables.look = WorldLook::new(&set.world);
    tables.light_step = tables.look.light_step;
    let mut custom = tables.light_step != crate::light::LEVEL_STEP;
    for (id, def) in registry.defs.iter().enumerate() {
        let opaque = tables.opaque[id];
        let edit = set.lights.get(&def.id).or_else(|| {
            let base = tables.base_of[id] as usize;
            (tables.layer_of[id] != 0).then(|| set.lights.get(&registry.defs[base].id)).flatten()
        });
        let mut emission = def.light.emission();
        let mut through = if opaque { [0; 3] } else { def.transmission.to_fixed() };
        if let Some(edit) = edit {
            if edit.level.is_some() || edit.color.is_some() {
                let mut spec = def.light;
                spec.level = edit.level.map_or(spec.level, |l| l.min(MAX_LEVEL));
                if let Some(c) = edit.color.as_deref().and_then(parse_color) {
                    spec.color = c;
                }
                emission = spec.emission();
            }
            if let (false, Some(c)) = (opaque, edit.through.as_deref().and_then(parse_color)) {
                custom |= c != through;
                through = c;
            }
        }
        tables.light[id] = emission;
        tables.transmission[id] = through;
    }
    tables.custom_light = custom;
}

fn part_index(part: Part) -> usize {
    Part::ALL.iter().position(|&p| p == part).unwrap_or(0)
}

/// The tint to draw `part` of block `id` with at world column `(x, z)`. `biome_tint` is what
/// it would be without a shader, or `None` if the biome doesn't colour this layer.
pub fn tint_at(
    tables: &Tables,
    climate: &ClimateMaps,
    id: BlockId,
    part: Part,
    x: i32,
    z: i32,
    biome_tint: Option<[f32; 3]>,
) -> [f32; 3] {
    let default = biome_tint.unwrap_or([1.0; 3]);
    let Some(style) = tables.shaders.get(id as usize).and_then(|s| s.as_ref()).and_then(|s| s.parts[part_index(part)].as_ref())
    else {
        return default;
    };
    let resolve = |biome: Option<Biome>| {
        let (mut color, mut brightness) = (style.color, style.brightness);
        if let Some(i) = biome.and_then(|b| SHADER_BIOMES.iter().position(|&s| s == b)) {
            color = style.biomes[i].0.or(color);
            brightness = style.biomes[i].1.or(brightness);
        }
        let b = brightness.unwrap_or(1.0);
        // Exactly zero would read as "untinted" (white) in the shader.
        color.unwrap_or(default).map(|c| (c * b).max(0.002))
    };
    if !style.has_biomes {
        return resolve(None);
    }
    // Blend what the neighbourhood would be, so a biome border isn't a hard line.
    let offsets = [(0, 0), (-BLEND_REACH, 0), (BLEND_REACH, 0), (0, -BLEND_REACH), (0, BLEND_REACH)];
    let mut sum = [0.0; 3];
    for (dx, dz) in offsets {
        let t = resolve(Some(region_biome_at(climate, x + dx, z + dz)));
        for c in 0..3 {
            sum[c] += t[c];
        }
    }
    sum.map(|v| v / offsets.len() as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay::Locals;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn compiled(json: &str) -> (BlockRegistry, Arc<Tables>) {
        let mut reg = BlockRegistry::with_defaults();
        let atlas = crate::atlas::build_atlas(&crate::atlas::default_painters());
        let mut tables = reg.compile(&atlas.indices, atlas.tile_size);
        let set: ShaderSet = serde_json::from_str(json).unwrap();
        let shaders = compile_shaders(&set, &reg, &tables);
        Arc::get_mut(&mut tables).unwrap().shaders = shaders;
        (reg, tables)
    }

    fn close(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4)
    }

    /// A column of each shader biome, far enough inside it that the blend doesn't mix.
    fn column_in(climate: &ClimateMaps, want: Biome) -> (i32, i32) {
        for x in (-6000..6000).step_by(37) {
            for z in (-6000..6000).step_by(37) {
                let same = [(0, 0), (-4, 0), (4, 0), (0, -4), (0, 4)]
                    .iter()
                    .all(|&(dx, dz)| region_biome_at(climate, x + dx, z + dz) == want);
                if same {
                    return (x, z);
                }
            }
        }
        panic!("no {want:?} column found");
    }

    #[test]
    fn colours_are_read_and_written() {
        assert_eq!(parse_color("#5aA832"), Some([0x5a, 0xa8, 0x32]));
        assert_eq!(parse_color("5aa832"), Some([0x5a, 0xa8, 0x32]));
        assert_eq!(parse_color("#fff"), None);
        assert_eq!(parse_color("#zzzzzz"), None);
        assert_eq!(format_color([0x5a, 0xa8, 0x32]), "#5aa832");
        assert_eq!(linear_to_srgb(srgb_to_linear([12, 128, 240])), [12, 128, 240]);
    }

    #[test]
    fn a_colour_replaces_the_biome_tint_on_a_tinted_layer_and_a_biome_can_differ() {
        let (reg, tables) = compiled(
            r##"{"blocks":{"grass":{"top":{"color":"#408020","biomes":{"forest":{"color":"#103010"}}}}}}"##,
        );
        let climate = ClimateMaps::for_seed(7);
        let grass = reg.id("grass");
        let default = Some([0.9, 0.1, 0.1]);
        let (x, z) = column_in(&climate, Biome::Plains);
        assert!(close(tint_at(&tables, &climate, grass, Part::Top, x, z, default), srgb_to_linear([0x40, 0x80, 0x20])));
        let (x, z) = column_in(&climate, Biome::Forest);
        assert!(close(tint_at(&tables, &climate, grass, Part::Top, x, z, default), srgb_to_linear([0x10, 0x30, 0x10])));
        // A part nobody set keeps the biome's own colour.
        assert_eq!(tint_at(&tables, &climate, grass, Part::Overlay, x, z, default), [0.9, 0.1, 0.1]);
    }

    #[test]
    fn all_means_the_tinted_layers_of_grass_and_every_face_of_stone() {
        let (reg, tables) = compiled(r##"{"blocks":{"grass":{"all":{"brightness":0.5}},"stone":{"all":{"brightness":0.5}}}}"##);
        let climate = ClimateMaps::for_seed(1);
        let at = |id, part, default| tint_at(&tables, &climate, reg.id(id), part, 0, 0, default);
        assert!(close(at("grass", Part::Top, Some([0.4, 0.6, 0.2])), [0.2, 0.3, 0.1]));
        assert!(close(at("grass", Part::Overlay, Some([0.4, 0.6, 0.2])), [0.2, 0.3, 0.1]));
        assert_eq!(at("grass", Part::Side, None), [1.0; 3], "the dirt under the overlay is left alone");
        for part in [Part::Top, Part::Side, Part::Bottom] {
            assert!(close(at("stone", part, None), [0.5; 3]), "{part:?}");
        }
    }

    #[test]
    fn a_colour_never_reaches_zero_which_would_read_as_untinted() {
        let (reg, tables) = compiled(r##"{"blocks":{"stone":{"top":{"color":"#000000"}}}}"##);
        let t = tint_at(&tables, &ClimateMaps::for_seed(1), reg.id("stone"), Part::Top, 0, 0, None);
        assert!(t.iter().all(|&c| c > 0.0), "{t:?}");
    }

    #[test]
    fn a_waterlogged_variant_takes_its_blocks_shader() {
        let (reg, tables) = compiled(r##"{"blocks":{"pebble":{"top":{"brightness":0.5}}}}"##);
        let climate = ClimateMaps::for_seed(1);
        let t = tint_at(&tables, &climate, reg.id("pebble@water"), Part::Top, 0, 0, None);
        assert!(close(t, [0.5; 3]));
    }

    #[test]
    fn editing_sets_a_value_and_clearing_it_leaves_nothing_behind() {
        let mut set = ShaderSet::default();
        set.edit("grass", "top", Some(Biome::Forest), |t| t.color = Some("#112233".into()));
        set.edit("grass", "top", None, |t| t.brightness = Some(1.5));
        assert_eq!(set.get("grass", "top", Some(Biome::Forest)).color.as_deref(), Some("#112233"));
        assert_eq!(set.get("grass", "top", None).brightness, Some(1.5));
        set.edit("grass", "top", Some(Biome::Forest), |t| t.color = None);
        set.edit("grass", "top", None, |t| t.brightness = None);
        assert!(set.blocks.is_empty(), "{set:?}");
    }

    #[test]
    fn a_later_layer_wins_field_by_field_and_an_exported_file_reads_back() {
        let mut base: ShaderSet =
            serde_json::from_str(r##"{"blocks":{"grass":{"top":{"color":"#111111","brightness":2.0}}}}"##).unwrap();
        let over: ShaderSet = serde_json::from_str(r##"{"blocks":{"grass":{"top":{"color":"#222222"}}}}"##).unwrap();
        base.merge(&over);
        assert_eq!(base.get("grass", "top", None), Tint { color: Some("#222222".into()), brightness: Some(2.0) });
        let again: ShaderSet = serde_json::from_str(&base.to_json()).unwrap();
        assert_eq!(again, base);
    }

    #[test]
    fn world_and_light_settings_layer_field_by_field_and_come_back_off() {
        let mut set: ShaderSet = serde_json::from_str(r##"{"world":{"night.stars":1.0},"lights":{"stone":{"level":5}}}"##).unwrap();
        set.merge(&serde_json::from_str(r##"{"world":{"night.strength":0.1},"lights":{"stone":{"color":"#ff0000"},"water":{"through":"#000000"}}}"##).unwrap());
        assert!(!set.is_empty());
        let mut reg = BlockRegistry::with_defaults();
        let atlas = crate::atlas::build_atlas(&crate::atlas::default_painters());
        let mut tables = (*reg.compile(&atlas.indices, atlas.tile_size)).clone();
        let (stone, water) = (reg.id("stone") as usize, reg.id("water") as usize);
        let normal = tables.transmission[water];
        apply(&set, &reg, &mut tables);
        assert_eq!(tables.look.number("night.stars"), 1.0);
        assert_eq!(tables.look.number("night.strength"), 0.1);
        assert!(tables.light[stone][0] > 0 && tables.light[stone][1] == 0, "{:?}", tables.light[stone]);
        assert_eq!(tables.transmission[water], [0; 3]);
        assert!(tables.custom_light);
        apply(&ShaderSet::default(), &reg, &mut tables);
        assert_eq!((tables.light[stone], tables.transmission[water], tables.custom_light), ([0; 3], normal, false));
    }

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    #[test]
    fn a_mods_plain_name_is_its_own_block_and_a_broken_file_is_skipped_with_a_note() {
        let dir = std::env::temp_dir().join(format!("craftmjne-shaders-{}-{}", std::process::id(), COUNTER.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.json"), r##"{"blocks":{"granite":{"top":{"brightness":2}},"grass":{"top":{"brightness":3}}}}"##).unwrap();
        std::fs::write(dir.join("b.json"), "{ broken").unwrap();
        std::fs::write(dir.join("c.json"), r##"{"world":{"night.stars":1,"night.sparkles":2},"lights":{"granite":{"level":3}}}"##).unwrap();
        let mut locals = Locals::default();
        locals.things.insert("granite".into());
        let kd = KindDir { ns: "m".into(), dir: dir.clone(), locals: Arc::new(locals), extends: true };
        let (set, notes) = load_shaders(&[kd]);
        assert!(set.blocks.contains_key("m:granite"), "{set:?}");
        assert!(set.blocks.contains_key("grass"), "a name the mod doesn't define is the core's");
        assert_eq!(notes.len(), 2, "a broken file and an unknown setting: {notes:?}");
        assert!(set.lights.contains_key("m:granite") && set.world.len() == 1, "{set:?}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
