//! Texture atlas: packs tiles into one RGBA image, so every chunk renders
//! with a single material. Every tile is procedurally painted at
//! `BASE_TILE_SIZE` (16x16) by default (no image assets required to run
//! the project) - but any tile can be overridden by dropping a real
//! `textures/blocks/<name>.png` next to the executable (or the repo root,
//! for `cargo run`/tests): any size in [`ALLOWED_TILE_SIZES`], checked
//! before the procedural painter for that name ever runs. See
//! `textures/blocks/README.md` for the full list of names the built-in
//! blocks look for.
//!
//! **The whole atlas runs at one resolution, chosen automatically.** It's
//! the largest size found among whatever custom textures are supplied
//! (`BASE_TILE_SIZE` if none are) - like a Minecraft resource pack, not a
//! per-tile choice. Procedural tiles and any custom tile smaller than that
//! get nearest-neighbor upscaled to match, so pixel art stays crisp instead
//! of blurring, and everything - the mesher's UVs, baked inventory icons,
//! the GPU texture itself - follows the same chosen resolution
//! (`Tables::tile_size`, threaded from `BlockRegistry::compile`).
//!
//! Extension point: push your own painter into the [`Painters`] resource from
//! your plugin's `build()`:
//! ```ignore
//! painters.register("ruby", |p, rng| { /* p.px(x, y, [r, g, b, a]) */ });
//! ```

use bevy::prelude::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::config::ATLAS_TILES;
use crate::noise::{hash_str, mulberry32};

/// The resolution every procedural painter draws at natively, and the
/// minimum/default atlas resolution when no custom textures are supplied.
pub const BASE_TILE_SIZE: usize = 16;
/// Every size a `textures/blocks/*.png` file is allowed to be - a plain
/// multiple of `BASE_TILE_SIZE`, so nearest-neighbor upscaling from the
/// base procedural resolution (or from a smaller custom tile) always lines
/// up on exact pixel boundaries with no fractional blending.
pub const ALLOWED_TILE_SIZES: [usize; 3] = [16, 32, 64];

const S: i32 = BASE_TILE_SIZE as i32;

/// Draws one `BASE_TILE_SIZE`x`BASE_TILE_SIZE` tile into a buffer whose row
/// stride is `stride` pixels - decoupled from the buffer's own width so
/// the same type paints both a small native-resolution scratch tile
/// (`stride == BASE_TILE_SIZE`, later upscaled if the atlas resolution
/// ended up larger) and directly into the shared atlas at its final
/// position when the atlas is running at the base resolution (`stride ==
/// atlas row width`). Every painter is written assuming a 16x16 canvas -
/// this never varies, regardless of the atlas's eventual resolution;
/// upscaling happens as a separate blit step in `build_atlas`, not by
/// asking painters to draw bigger. Coordinates are tile-local;
/// out-of-range is clipped.
pub struct TilePainter<'a> {
    buf: &'a mut [u8],
    x0: usize,
    y0: usize,
    stride: usize,
}

impl TilePainter<'_> {
    pub fn px(&mut self, x: i32, y: i32, c: [f32; 3]) {
        self.pxa(x, y, [c[0], c[1], c[2], 255.0]);
    }

    pub fn pxa(&mut self, x: i32, y: i32, c: [f32; 4]) {
        if !(0..S).contains(&x) || !(0..S).contains(&y) {
            return;
        }
        let i = ((self.y0 + y as usize) * self.stride + self.x0 + x as usize) * 4;
        for ch in 0..4 {
            self.buf[i + ch] = c[ch].clamp(0.0, 255.0) as u8;
        }
    }

    /// Fills the tile with a base color, jittering each pixel's brightness.
    pub fn noisy_fill(&mut self, rng: &mut dyn FnMut() -> f32, base: [f32; 3], jitter: f32) {
        for y in 0..S {
            for x in 0..S {
                let j = (rng() - 0.5) * jitter;
                self.px(x, y, [base[0] + j, base[1] + j, base[2] + j]);
            }
        }
    }
}

pub type PaintFn = Box<dyn Fn(&mut TilePainter, &mut dyn FnMut() -> f32) + Send + Sync>;

/// Whether a texture ended up as real art or the auto-generated "missing
/// texture" placeholder - shared between `atlas.rs` (block/UI tiles) and
/// `sky.rs` (sun/moon), aggregated by `texture_report::TextureReport` for
/// `/texture-report` (`commands.rs`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TextureStatus {
    /// Real art (procedural, or a valid custom override) - working as
    /// intended.
    Working,
    /// Fell back to the checkerboard placeholder - a custom file existed
    /// but failed to load, or nothing was ever registered for this name.
    /// The game keeps running; this is a visible, non-fatal problem.
    Placeholder,
}

/// Ordered painter list; atlas tile index = registration order.
#[derive(Resource, Default)]
pub struct Painters {
    entries: Vec<(String, PaintFn)>,
    /// Names that got the automatic placeholder via `ensure_registered`
    /// rather than a real hand-written painter - tracked so
    /// `build_atlas_from_dir` can tell "no custom art, using the block's own
    /// intended procedural painter" (working as intended) apart from
    /// "nobody ever wrote a painter for this name" (broken-but-functioning),
    /// which otherwise look identical by the time `build_atlas` runs
    /// `paint` for either case.
    placeholders: std::collections::HashSet<String>,
}

impl Painters {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(
        &mut self,
        name: &str,
        f: impl Fn(&mut TilePainter, &mut dyn FnMut() -> f32) + Send + Sync + 'static,
    ) {
        assert!(
            self.entries.iter().all(|(n, _)| n != name),
            "painter {name:?} already registered"
        );
        self.entries.push((name.into(), Box::new(f)));
    }

    pub(crate) fn contains(&self, name: &str) -> bool {
        self.entries.iter().any(|(n, _)| n == name)
    }

    /// Registers the "missing texture" placeholder painter under `name` if
    /// nothing's registered there yet - a no-op otherwise. Lets
    /// `texture_scheme`-derived names (see `blocks::TextureScheme`) resolve
    /// to *something* renderable without every block author having to
    /// hand-write a procedural painter (or supply real art) for every
    /// derived name up front; drop a matching `textures/blocks/<name>.png`
    /// in later and it overrides this exactly like any other tile.
    pub fn ensure_registered(&mut self, name: &str) {
        if !self.contains(name) {
            self.register(name, missing_texture_painter);
            self.placeholders.insert(name.to_string());
        }
    }
}

/// A checkerboard magenta/black "missing texture" placeholder - the classic
/// game-dev signal that a tile has no real art yet, instead of either
/// crashing or silently reusing some other block's texture. `rng` is
/// per-name (seeded from the tile's own name, see `build_atlas_from_dir`),
/// so different placeholder tiles still look distinguishable from each
/// other rather than being bit-for-bit identical.
fn missing_texture_painter(t: &mut TilePainter, rng: &mut dyn FnMut() -> f32) {
    for y in 0..S {
        for x in 0..S {
            let j = (rng() - 0.5) * 10.0;
            let c = if (x / 4 + y / 4) % 2 == 0 { [230.0, 30.0, 220.0] } else { [20.0, 20.0, 20.0] };
            t.px(x, y, [c[0] + j, c[1] + j, c[2] + j]);
        }
    }
}

pub struct AtlasData {
    /// RGBA8, `atlas_px() x atlas_px()` (`atlas_px() == ATLAS_TILES *
    /// tile_size`).
    pub pixels: Vec<u8>,
    pub indices: HashMap<String, u16>,
    /// The resolution this atlas actually got built at - see the module
    /// docs. One of [`ALLOWED_TILE_SIZES`].
    pub tile_size: usize,
    /// Per-name load outcome, same order as `painters` was registered in -
    /// what `world::compile_content` feeds into `texture_report::TextureReport`.
    pub texture_status: Vec<(String, TextureStatus)>,
}

impl AtlasData {
    pub fn atlas_px(&self) -> usize {
        ATLAS_TILES * self.tile_size
    }
}

/// Where to look for `textures/blocks/`: next to the running executable
/// first (how an installed/shipped build finds files shipped next to it),
/// falling back to the current working directory (how `cargo run`/tests
/// find the one at the repo root - Cargo runs both with the package root
/// as cwd). Mirrors `blocks::find_blocks_dir` exactly. Not finding this
/// directory at all is fine - it just means every tile falls back to its
/// procedural painter, same as before this existed.
fn find_textures_dir() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let candidate = dir.join("textures").join("blocks");
            if candidate.is_dir() {
                return candidate;
            }
        }
    }
    PathBuf::from("textures").join("blocks")
}

/// The outcome of looking for a hand-supplied `<dir>/<name>.png`.
enum CustomTile {
    /// No file at this path - fall back to the procedural painter, since
    /// that's the whole point of the override mechanism existing at all.
    Absent,
    /// A file exists but failed to decode, or wasn't square/one of
    /// [`ALLOWED_TILE_SIZES`] - falls back to the "missing texture"
    /// placeholder (not the block's real procedural painter, and not a
    /// crash) so a broken custom file is visibly, distinctly wrong instead
    /// of either taking down the game or silently rendering normal-looking
    /// art that would mask the mistake.
    Malformed,
    Loaded(Vec<u8>, usize),
}

/// Loads a hand-supplied tile for `name` from `<dir>/<name>.png`, decoded to
/// raw RGBA8 plus its native size. See [`CustomTile`] for what each outcome
/// means - nothing here panics; a malformed file degrades to the
/// placeholder via `build_atlas_from_dir` instead of crashing the game.
#[cfg(test)]
fn load_custom_tile(dir: &Path, name: &str) -> CustomTile {
    load_custom_tile_in(&[crate::overlay::KindDir::core(dir)], name)
}

/// [`load_custom_tile`] across several directories, given lowest priority first
/// (the core game's, then each mod's in load order): the highest one holding the
/// right file wins.
///
/// Which file is "right" depends on whose name it is. A mod's own tile
/// `mymod:granite` is `<mymod>/resourcepack/textures/blocks/granite.png`. A mod re-skins
/// someone else's by putting the file in a folder named for them:
/// `<mymod>/resourcepack/textures/blocks/craftmjne/dirt.png` replaces the core game's `dirt`.
/// The core game's own files are `textures/blocks/<name>.png`, only ever for core names.
/// A player's resource pack reads like the game's folder for plain names (`dirt.png` is the
/// core `dirt`) and like a mod for everyone else's (`<ns>/<name>.png`).
fn load_custom_tile_in(dirs: &[crate::overlay::KindDir], name: &str) -> CustomTile {
    let (ns, local) = crate::overlay::split_name(name);
    let file = format!("{local}.png");
    let found = dirs.iter().rev().find_map(|kd| {
        let path = if kd.ns == ns {
            kd.dir.join(&file)
        } else if !kd.extends {
            return None; // the game's own folder only has its own names
        } else {
            kd.dir.join(ns).join(&file)
        };
        path.is_file().then_some(path)
    });
    let Some(path) = found else {
        return CustomTile::Absent;
    };
    let Ok(img) = image::open(&path) else {
        return CustomTile::Malformed;
    };
    let img = img.into_rgba8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    if w != h || !ALLOWED_TILE_SIZES.contains(&w) {
        return CustomTile::Malformed;
    }
    CustomTile::Loaded(img.into_raw(), w)
}

/// Nearest-neighbor upscales a square `src_size`x`src_size` RGBA8 buffer to
/// `dst_size`x`dst_size` (a whole-number multiple of `src_size` - callers
/// only ever scale between sizes drawn from [`ALLOWED_TILE_SIZES`], so this
/// is always exact, no fractional sampling). Nearest-neighbor rather than
/// any blurring filter deliberately - it replicates pixels instead of
/// blending them, so pixel art stays crisp instead of turning to mush.
fn upscale_nearest(src: &[u8], src_size: usize, dst_size: usize) -> Vec<u8> {
    let factor = dst_size / src_size;
    let mut dst = vec![0u8; dst_size * dst_size * 4];
    for y in 0..dst_size {
        let sy = y / factor;
        for x in 0..dst_size {
            let sx = x / factor;
            let si = (sy * src_size + sx) * 4;
            let di = (y * dst_size + x) * 4;
            dst[di..di + 4].copy_from_slice(&src[si..si + 4]);
        }
    }
    dst
}

pub fn build_atlas(painters: &Painters) -> AtlasData {
    build_atlas_in(painters, &[crate::overlay::KindDir::core(find_textures_dir())])
}

/// [`build_atlas`] looking for custom textures in `dirs`, the core game's first
/// then each mod's (see `load_custom_tile_in`).
pub fn build_atlas_in(painters: &Painters, dirs: &[crate::overlay::KindDir]) -> AtlasData {
    build_atlas_from_dirs(painters, dirs)
}

/// The real logic behind `build_atlas`, taking an explicit textures
/// directory rather than resolving one internally - split out purely so
/// tests can point it at a controlled scratch directory instead of the
/// real `textures/blocks/` (see `atlas_uses_a_larger_custom_texture_as_
/// the_whole_atlas_resolution` below). `build_atlas` itself, used
/// everywhere else, is unaffected - it always resolves the real directory.
#[cfg(test)]
fn build_atlas_from_dir(painters: &Painters, textures_dir: &Path) -> AtlasData {
    build_atlas_from_dirs(painters, &[crate::overlay::KindDir::core(textures_dir)])
}

fn build_atlas_from_dirs(painters: &Painters, textures_dirs: &[crate::overlay::KindDir]) -> AtlasData {
    assert!(
        painters.entries.len() <= ATLAS_TILES * ATLAS_TILES,
        "too many textures for a {ATLAS_TILES}x{ATLAS_TILES} atlas"
    );

    // Every custom tile gets decoded once up front, both to pick the
    // atlas's resolution (the largest one found, `BASE_TILE_SIZE` if none)
    // and so the second pass below never re-reads a file from disk.
    let custom: Vec<CustomTile> =
        painters.entries.iter().map(|(name, _)| load_custom_tile_in(textures_dirs, name)).collect();
    let tile_size = custom
        .iter()
        .filter_map(|c| match c {
            CustomTile::Loaded(_, size) => Some(*size),
            _ => None,
        })
        .max()
        .unwrap_or(BASE_TILE_SIZE);

    let atlas_px = ATLAS_TILES * tile_size;
    let mut pixels = vec![0u8; atlas_px * atlas_px * 4];
    let mut indices = HashMap::new();
    let mut texture_status = Vec::with_capacity(painters.entries.len());
    for (i, (name, paint)) in painters.entries.iter().enumerate() {
        let x0 = (i % ATLAS_TILES) * tile_size;
        let y0 = (i / ATLAS_TILES) * tile_size;

        let (tile_pixels, status): (Vec<u8>, TextureStatus) = match &custom[i] {
            CustomTile::Loaded(pixels, size) if *size == tile_size => (pixels.clone(), TextureStatus::Working),
            CustomTile::Loaded(pixels, size) => {
                (upscale_nearest(pixels, *size, tile_size), TextureStatus::Working)
            }
            // A broken custom file: paint the placeholder itself (not this
            // name's real painter) so the problem stays visible instead of
            // silently rendering normal-looking procedural art.
            CustomTile::Malformed => {
                (painted_tile(&missing_texture_painter, name, tile_size), TextureStatus::Placeholder)
            }
            CustomTile::Absent => {
                let status = if painters.placeholders.contains(name) {
                    TextureStatus::Placeholder
                } else {
                    TextureStatus::Working
                };
                (painted_tile(&**paint, name, tile_size), status)
            }
        };
        for y in 0..tile_size {
            let src = y * tile_size * 4;
            let dst = ((y0 + y) * atlas_px + x0) * 4;
            pixels[dst..dst + tile_size * 4].copy_from_slice(&tile_pixels[src..src + tile_size * 4]);
        }
        indices.insert(name.clone(), i as u16);
        texture_status.push((name.clone(), status));
    }
    AtlasData { pixels, indices, tile_size, texture_status }
}

/// Contrast-stretches one already-baked atlas tile's RGB channels so a
/// hand-supplied biome-tint mask (`grass_top.png`, `grass_side.png`'s
/// overlay fringe, ...) reads at full color once multiplied by a tint at
/// render time, instead of muddy and dark. Real art dropped in for this
/// purpose isn't guaranteed to already be a bright near-white mask (the
/// convention Minecraft's own resource packs happen to use) - it's
/// whatever range the artist's grayscale export came out at, and a
/// dark/narrow range (say 53-79 out of 255) multiplies down to almost
/// black against any tint. This adapts to each tile's own actual range
/// instead of assuming one.
///
/// A no-op if `name` isn't in this atlas, or if the tile is flat/fully
/// transparent (nothing to stretch) - callers don't need to check first.
/// Transparent pixels (alpha 0, an overlay-style mask's "nothing here"
/// marker - see `mesher.rs`'s overlay decal) are excluded from the
/// min/max measurement and left untouched, so a mask's real content
/// drives the stretch rather than being diluted by transparent padding.
///
/// Applied as a follow-up pass in `world::compile_content` (over the names
/// `blocks::BlockRegistry::tint_mask_names` returns) rather than threaded
/// through `build_atlas` itself, so `build_atlas`'s signature - and every
/// test that calls it - stays untouched; this only ever needs to run for
/// the handful of tiles an actual tinted block uses.
pub fn normalize_tint_mask_tile(atlas: &mut AtlasData, name: &str) {
    let Some(&tile) = atlas.indices.get(name) else { return };
    let tile_size = atlas.tile_size;
    let atlas_px = atlas.atlas_px();
    let x0 = (tile as usize % ATLAS_TILES) * tile_size;
    let y0 = (tile as usize / ATLAS_TILES) * tile_size;
    let idx = |x: usize, y: usize| ((y0 + y) * atlas_px + (x0 + x)) * 4;

    let (mut lo, mut hi) = (255u8, 0u8);
    for y in 0..tile_size {
        for x in 0..tile_size {
            let i = idx(x, y);
            if atlas.pixels[i + 3] == 0 {
                continue;
            }
            lo = lo.min(atlas.pixels[i]);
            hi = hi.max(atlas.pixels[i]);
        }
    }
    if hi <= lo {
        return;
    }

    const TARGET_MIN: f32 = 200.0;
    let (lo_f, hi_f) = (lo as f32, hi as f32);
    for y in 0..tile_size {
        for x in 0..tile_size {
            let i = idx(x, y);
            if atlas.pixels[i + 3] == 0 {
                continue;
            }
            for c in 0..3 {
                let t = (atlas.pixels[i + c] as f32 - lo_f) / (hi_f - lo_f);
                atlas.pixels[i + c] = (TARGET_MIN + t * (255.0 - TARGET_MIN)).round() as u8;
            }
        }
    }
}

/// Where the blades of a grass plant tile end.
enum Tips {
    /// Each blade ends on its own row in this range (inclusive).
    Between(i32, i32),
    /// Every blade reaches the top edge, to carry on into the half above.
    ToTop,
}

/// The columns grass blades stand in. Every grass tile uses the same ones,
/// so a tall plant's halves line up.
const BLADE_COLUMNS: [i32; 8] = [1, 3, 4, 7, 9, 11, 12, 14];

/// Paints grass blades from row 15 up to a tip, nothing above `top_row`.
fn grass_blades(t: &mut TilePainter, rng: &mut dyn FnMut() -> f32, top_row: i32, tips: Tips) {
    for &x in &BLADE_COLUMNS {
        let tip = match tips {
            Tips::ToTop => 0,
            Tips::Between(lo, hi) => (lo + (rng() * (hi - lo + 1) as f32) as i32).clamp(lo.max(top_row), hi),
        };
        for y in tip..=15 {
            // Paler toward the tip, darker in the shade at the roots.
            let v = 150.0 + 80.0 * (1.0 - y as f32 / 15.0) + (rng() - 0.5) * 24.0;
            t.px(x, y, [v * 0.8, v, v * 0.65]);
        }
        // Blades are wider at the root.
        if x % 2 == 1 {
            for y in 12..=15 {
                t.px(x + 1, y, [140.0, 175.0, 115.0]);
            }
        }
    }
}

/// Runs `paint` into a fresh `BASE_TILE_SIZE` scratch tile (seeded from
/// `name`, so the same name always paints the same way) and upscales to
/// `tile_size` if the atlas resolution ended up larger - the one place
/// this happens, shared by both a name's own painter (the common case) and
/// the placeholder painter standing in for a malformed custom file.
fn painted_tile(paint: &(dyn Fn(&mut TilePainter, &mut dyn FnMut() -> f32) + Send + Sync), name: &str, tile_size: usize) -> Vec<u8> {
    let mut scratch = vec![0u8; BASE_TILE_SIZE * BASE_TILE_SIZE * 4];
    let mut tile = TilePainter { buf: &mut scratch, x0: 0, y0: 0, stride: BASE_TILE_SIZE };
    let mut rng = mulberry32(hash_str(name));
    paint(&mut tile, &mut rng);
    if tile_size == BASE_TILE_SIZE {
        scratch
    } else {
        upscale_nearest(&scratch, BASE_TILE_SIZE, tile_size)
    }
}

/// The default 16x16 pixel-art set for the built-in blocks.
pub fn default_painters() -> Painters {
    let mut p = Painters::new();

    p.register("stone", |t, rng| t.noisy_fill(rng, [127.0, 127.0, 127.0], 26.0));

    p.register("dirt", |t, rng| {
        t.noisy_fill(rng, [134.0, 96.0, 67.0], 30.0);
        for _ in 0..10 {
            let (x, y) = ((rng() * 16.0) as i32, (rng() * 16.0) as i32);
            t.px(x, y, [100.0, 70.0, 48.0]);
        }
    });

    p.register("grass_top", |t, rng| {
        t.noisy_fill(rng, [104.0, 168.0, 62.0], 30.0);
        for _ in 0..14 {
            let (x, y) = ((rng() * 16.0) as i32, (rng() * 16.0) as i32);
            t.px(x, y, [88.0, 148.0, 52.0]);
        }
    });

    p.register("grass_side", |t, rng| {
        t.noisy_fill(rng, [134.0, 96.0, 67.0], 30.0);
        for x in 0..16 {
            let depth = 2 + (rng() * 2.4) as i32; // ragged grass fringe
            for y in 0..depth {
                let j = (rng() - 0.5) * 26.0;
                t.px(x, y, [104.0 + j, 168.0 + j, 62.0 + j]);
            }
        }
    });

    p.register("sand", |t, rng| t.noisy_fill(rng, [219.0, 207.0, 160.0], 18.0));

    // Waterlogged earth: darker and browner than dirt, with wet, almost
    // black patches and the odd glint of standing water.
    p.register("mud", |t, rng| {
        t.noisy_fill(rng, [88.0, 66.0, 48.0], 12.0);
        for _ in 0..7 {
            let (x, y) = ((rng() * 14.0) as i32, (rng() * 15.0) as i32);
            let c = [58.0 + rng() * 10.0, 44.0 + rng() * 8.0, 34.0 + rng() * 6.0];
            t.px(x, y, c);
            t.px(x + 1, y, c);
            t.px(x + 2, y, c);
        }
        for _ in 0..3 {
            let (x, y) = ((rng() * 16.0) as i32, (rng() * 16.0) as i32);
            t.px(x, y, [104.0, 98.0, 92.0]);
        }
    });

    // A dried salt crust: off-white, with faint grey cracks where it has
    // split into plates.
    p.register("salt", |t, rng| {
        t.noisy_fill(rng, [232.0, 228.0, 220.0], 8.0);
        for _ in 0..4 {
            let (mut x, mut y) = ((rng() * 16.0) as i32, (rng() * 16.0) as i32);
            for _ in 0..6 {
                t.px(x, y, [196.0, 192.0, 186.0]);
                if rng() < 0.5 { x += 1 } else { y += 1 }
            }
        }
    });

    p.register("gravel", |t, rng| {
        t.noisy_fill(rng, [130.0, 124.0, 120.0], 20.0);
        for _ in 0..18 {
            let (x, y) = ((rng() * 15.0) as i32, (rng() * 15.0) as i32);
            let c = 90.0 + rng() * 80.0;
            t.px(x, y, [c, c * 0.96, c * 0.9]);
            t.px(x + 1, y, [c * 0.8, c * 0.78, c * 0.75]);
        }
    });

    p.register("water", |t, rng| {
        t.noisy_fill(rng, [50.0, 108.0, 190.0], 14.0);
        // A few soft, low-contrast, narrow highlights - not the bold, wide
        // streaks this used to have. Every water block samples this exact
        // same baked tile, so anything bold/distinctive here repeats
        // identically at every block boundary across a big lake, which the
        // eye reads as an obvious tiled stamp (a "grid") rather than one
        // continuous surface. Subtle and close to the base color instead.
        for _ in 0..3 {
            let y = (rng() * 16.0) as i32;
            let x = (rng() * 14.0) as i32;
            for dx in 0..2 {
                t.px(x + dx, y, [68.0, 124.0, 200.0]);
            }
        }
    });

    p.register("log_side", |t, rng| {
        for x in 0..16 {
            let stripe = x % 4 < 2;
            for y in 0..16 {
                let j = (rng() - 0.5) * 18.0;
                let c: [f32; 3] = if stripe { [109.0, 85.0, 50.0] } else { [88.0, 66.0, 38.0] };
                t.px(x, y, [c[0] + j, c[1] + j, c[2] + j]);
            }
        }
    });

    p.register("log_top", |t, rng| {
        t.noisy_fill(rng, [109.0, 85.0, 50.0], 14.0);
        for y in 0..16 {
            for x in 0..16 {
                let d = (x as f32 - 7.5).abs().max((y as f32 - 7.5).abs());
                if (d as i32) % 2 == 0 && d < 7.0 {
                    let j = (rng() - 0.5) * 12.0;
                    t.px(x, y, [168.0 + j, 138.0 + j, 92.0 + j]);
                }
            }
        }
    });

    p.register("leaves", |t, rng| {
        for y in 0..16 {
            for x in 0..16 {
                if rng() < 0.14 {
                    t.pxa(x, y, [0.0, 0.0, 0.0, 0.0]); // see-through holes
                } else {
                    let j = (rng() - 0.5) * 44.0;
                    t.px(x, y, [58.0 + j * 0.4, 128.0 + j, 44.0 + j * 0.4]);
                }
            }
        }
    });

    // Stone tools: a wooden haft corner to corner, a fibre binding, and a head of stone.
    for (name, head) in [
        ("stone_pickaxe", &[(5, 1, 6, 2), (10, 2, 3, 2), (12, 4, 2, 3), (13, 7, 2, 3), (3, 2, 2, 2)][..]),
        ("stone_axe", &[(7, 1, 5, 3), (5, 2, 3, 6), (8, 4, 3, 3)][..]),
        ("stone_shovel", &[(10, 1, 4, 2), (9, 3, 6, 3), (10, 6, 4, 1)][..]),
        ("stone_hoe", &[(6, 2, 7, 2), (5, 3, 2, 4)][..]),
        ("stone_dagger", &[(11, 2, 3, 2), (10, 3, 3, 3), (8, 5, 4, 2), (7, 6, 3, 3)][..]),
        ("stone_longsword", &[(12, 1, 3, 2), (11, 2, 3, 3), (9, 4, 3, 3), (7, 6, 3, 3), (6, 8, 3, 2)][..]),
        ("stone_greatsword", &[(11, 0, 5, 3), (10, 2, 5, 3), (8, 4, 5, 3), (6, 6, 5, 3), (4, 8, 5, 3)][..]),
    ] {
        p.register(name, move |t, rng| {
            // Swords have a short grip; the rest a long haft.
            let grip = if name.ends_with("sword") || name.ends_with("dagger") { 6 } else { 11 };
            for i in 1..=grip {
                let j = (rng() - 0.5) * 18.0;
                t.px(i, 15 - i, [128.0 + j, 90.0 + j, 50.0 + j]);
                t.px(i + 1, 15 - i, [96.0 + j, 66.0 + j, 36.0 + j]);
            }
            if grip == 6 {
                for i in 0..5 {
                    t.px(3 + i, 7 + i, [150.0, 138.0, 90.0]); // crossguard of bound fibre
                }
            }
            for &(x, y, w, h) in head {
                for dy in 0..h {
                    for dx in 0..w {
                        let lit = if dy == 0 || dx == 0 { 24.0 } else { 0.0 };
                        let v = 128.0 + lit + (rng() - 0.5) * 22.0;
                        t.px(x + dx, y + dy, [v, v, v + 4.0]);
                    }
                }
            }
            if grip == 11 {
                for i in 0..3 {
                    t.px(9 + i, 4 + i, [168.0, 158.0, 100.0]); // the binding
                }
            }
        });
    }

    // Wetlands: a mossy, spongy ground, and two plants to stand in it.
    p.register("peat_moss", |t, rng| {
        t.noisy_fill(rng, [92.0, 104.0, 48.0], 22.0);
        for _ in 0..28 {
            let (x, y) = ((rng() * 16.0) as i32, (rng() * 16.0) as i32);
            let c = if rng() < 0.5 { [124.0, 86.0, 44.0] } else { [132.0, 140.0, 62.0] };
            t.px(x.min(15), y.min(15), c);
        }
    });
    p.register("sedge", |t, rng| {
        for (x, top, lean) in [(3, 7, -2), (6, 5, 0), (8, 8, 1), (10, 5, -1), (13, 7, 2)] {
            for y in top..16 {
                let j = (rng() - 0.5) * 20.0;
                let x = x + lean * (15 - y) / 6;
                t.px(x.clamp(0, 15), y, [150.0 + j, 152.0 + j, 68.0 + j]);
            }
            t.px((x + lean * (15 - top) / 6).clamp(0, 15), top, [168.0, 122.0, 70.0]); // seed head
        }
    });
    // Marsh plants: thin tall reeds with pale plumes, arching tussock grass, the purple
    // spikes of pickerelweed, and lily pads.
    for (name, plume) in [("reeds", false), ("reeds_top", true)] {
        p.register(name, move |t, rng| {
            for (x, top) in [(2, 5), (5, 2), (7, 7), (9, 1), (12, 4), (14, 8)] {
                let top = if plume { top + 1 } else { 0 };
                for y in top..16 {
                    let j = (rng() - 0.5) * 18.0;
                    t.px(x, y, [158.0 + j, 160.0 + j, 92.0 + j]);
                }
                if plume {
                    for y in top..top + 4 {
                        let j = (rng() - 0.5) * 22.0;
                        t.px(x, y, [170.0 + j, 138.0 + j, 100.0 + j]);
                        t.px((x + 1).min(15), y + 1, [150.0 + j, 118.0 + j, 88.0 + j]);
                    }
                }
            }
        });
    }
    p.register("marsh_grass", |t, rng| {
        for (x, top, lean) in [(2, 6, -2), (4, 3, -1), (6, 8, -3), (7, 1, 0), (9, 5, 2), (10, 2, 1), (12, 7, 3), (13, 4, 1), (8, 9, 2)] {
            for y in top..16 {
                let j = (rng() - 0.5) * 22.0;
                let k = 15 - y;
                t.px((x + lean * k * k / 90).clamp(0, 15), y, [108.0 + j, 140.0 + j, 52.0 + j]);
            }
        }
    });
    // Pickerelweed stands up out of the water: stalks and broad leaves below, and
    // the purple flower spikes above the surface.
    p.register("pickerelweed", |t, rng| {
        for x in [4, 8, 12] {
            for y in 0..16 {
                t.px(x, y, [72.0, 120.0, 56.0]);
            }
        }
        // Broad spear-shaped leaves, up by the surface.
        for (x, y) in [(1, 2), (5, 7), (9, 1), (13, 6)] {
            for dy in 0..5 {
                for dx in 0..(3 - (dy - 2i32).abs()).max(1) {
                    let j = (rng() - 0.5) * 16.0;
                    t.px((x + dx).min(15), y + dy, [58.0 + j, 118.0 + j, 60.0 + j]);
                }
            }
        }
    });
    p.register("pickerelweed_top", |t, rng| {
        for (x, top) in [(4, 5), (8, 3), (12, 7)] {
            for y in top..16 {
                t.px(x, y, [72.0, 120.0, 56.0]);
            }
            for y in top..top + 6 {
                for dx in -1..=1 {
                    if dx == 0 || rng() < 0.6 {
                        let j = (rng() - 0.5) * 30.0;
                        t.px(x + dx, y, [128.0 + j, 92.0 + j, 190.0 + j]);
                    }
                }
            }
        }
        for (x, y) in [(2, 12), (10, 13), (13, 12)] {
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1), (0, 2)] {
                t.px(x + dx, y + dy, [58.0, 118.0, 60.0]);
            }
        }
    });
    p.register("lily_pad", |t, rng| {
        for (cx, cy, r, flower) in [(5.0f32, 6.0f32, 4.6f32, true), (11.5, 11.0, 3.6, false)] {
            for y in 0..16 {
                for x in 0..16 {
                    let (dx, dy) = (x as f32 - cx, y as f32 - cy);
                    // A round leaf with a wedge cut out of it.
                    if dx * dx + dy * dy <= r * r && !(dx > 0.0 && dy.abs() < dx * 0.45) {
                        let j = (rng() - 0.5) * 16.0;
                        t.px(x, y, [62.0 + j, 122.0 + j, 52.0 + j]);
                    }
                }
            }
            if flower {
                for (x, y) in [(4, 5), (6, 5), (5, 4), (5, 6)] {
                    t.px(x, y, [238.0, 226.0, 232.0]);
                }
                t.px(5, 5, [236.0, 196.0, 70.0]);
            }
        }
    });
    p.register("swamp_fern", |t, rng| {
        for (dx, top) in [(-7, 8), (-4, 4), (0, 3), (4, 5), (7, 9)] {
            for step in 0..=(15 - top) {
                let y = 15 - step;
                let x = 8 + dx * step / (15 - top);
                let j = (rng() - 0.5) * 18.0;
                let leaf = [52.0 + j, 108.0 + j, 50.0 + j];
                t.px(x.clamp(0, 15), y, leaf);
                if step % 2 == 0 && step > 1 {
                    t.px((x - 1).clamp(0, 15), y, leaf);
                    t.px((x + 1).clamp(0, 15), y, leaf);
                }
            }
        }
    });

    // Cattails: long leaves round a stalk, the brown head, and what comes off them.
    p.register("cattail", |t, rng| {
        for (x, top, lean) in [(5, 1, -2), (7, 0, 0), (9, 3, 2), (11, 6, 3), (4, 8, -3)] {
            for y in top..16 {
                let j = (rng() - 0.5) * 18.0;
                t.px((x + lean * (15 - y) / 12).clamp(0, 15), y, [88.0 + j, 132.0 + j, 58.0 + j]);
            }
        }
    });
    p.register("cattail_top", |t, rng| {
        for y in 0..16 {
            t.px(8, y, [110.0, 140.0, 66.0]);
        }
        for y in 4..11 {
            for x in 7..10 {
                let j = (rng() - 0.5) * 20.0;
                t.px(x, y, [116.0 + j, 72.0 + j, 36.0 + j]);
            }
        }
        for y in 8..16 {
            t.px(5 - (15 - y) / 4, y, [88.0, 132.0, 58.0]);
        }
    });
    p.register("cattail_seeds", |t, rng| {
        for _ in 0..16 {
            let (x, y) = (3 + (rng() * 10.0) as i32, 3 + (rng() * 10.0) as i32);
            t.px(x, y, [232.0, 224.0, 196.0]);
            t.px(x, y + 1, [142.0, 104.0, 60.0]);
        }
    });
    p.register("cattail_javelin", |t, rng| {
        for i in 1..15 {
            t.px(i, 15 - i, [112.0, 140.0, 66.0]);
        }
        for i in 7..13 {
            for (dx, dy) in [(0, 0), (1, 0), (0, 1)] {
                let j = (rng() - 0.5) * 20.0;
                t.px(i + dx, 15 - i + dy, [116.0 + j, 72.0 + j, 36.0 + j]);
            }
        }
    });
    for (name, base) in [("cattail_stem", [196.0, 206.0, 150.0]), ("cooked_cattail_stem", [186.0, 142.0, 82.0])] {
        p.register(name, move |t, rng| {
            for (dx, dy) in [(0, 0), (3, 2), (-3, -2)] {
                for i in 3..12 {
                    let j = (rng() - 0.5) * 20.0;
                    let (x, y) = (i + dx, 14 - i + dy);
                    t.px(x.clamp(0, 15), y.clamp(0, 15), [base[0] + j, base[1] + j, base[2] + j]);
                    t.px((x + 1).clamp(0, 15), y.clamp(0, 15), [base[0] - 40.0 + j, base[1] - 40.0 + j, base[2] - 36.0 + j]);
                }
            }
        });
    }

    // What mobs leave behind: a mossy plate, a violet shard, curved chitin, glowing dust.
    p.register("mossback_plate", |t, rng| {
        for y in 3..13 {
            for x in 2..14 {
                if (x as i32 - 8).pow(2) * 2 + (y as i32 - 8).pow(2) * 3 < 90 {
                    let j = (rng() - 0.5) * 24.0;
                    let c = if y < 7 { [110.0, 148.0, 66.0] } else { [132.0, 108.0, 80.0] };
                    t.px(x, y, [c[0] + j, c[1] + j, c[2] + j]);
                }
            }
        }
    });
    p.register("dusk_shard", |t, rng| {
        for i in 0..12 {
            let w = 1 + (6 - (i as i32 - 6).abs()) / 2;
            for dx in 0..w {
                let j = (rng() - 0.5) * 30.0;
                t.px((3 + i / 2 + dx).min(15), 13 - i, [104.0 + j + dx as f32 * 20.0, 70.0 + j, 148.0 + j + dx as f32 * 18.0]);
            }
        }
    });
    p.register("skitter_chitin", |t, rng| {
        for i in 0..11 {
            let x = 3 + i;
            let y = 11 - (i * (10 - i)) / 4;
            for dy in 0..3 {
                let j = (rng() - 0.5) * 22.0;
                t.px(x, y + dy, [138.0 + j - dy as f32 * 24.0, 128.0 + j - dy as f32 * 24.0, 120.0 + j - dy as f32 * 22.0]);
            }
        }
    });
    p.register("glow_dust", |t, rng| {
        for _ in 0..34 {
            let (x, y) = (3 + (rng() * 10.0) as i32, 6 + (rng() * 8.0) as i32);
            let j = rng() * 40.0;
            t.px(x, y, [196.0 + j, 232.0 + j.min(20.0), 128.0 + j]);
        }
    });

    // Cave rock and growths.
    p.register("slate", |t, rng| {
        for y in 0..16 {
            for x in 0..16 {
                let band = ((y + x / 5) % 5 == 0) as i32 as f32 * -12.0;
                let j = (rng() - 0.5) * 12.0 + band;
                t.px(x, y, [72.0 + j, 74.0 + j, 84.0 + j]);
            }
        }
    });
    p.register("dripstone", |t, rng| {
        for y in 0..16 {
            for x in 0..16 {
                let streak = ((x * 7 + 3) % 5 == 0) as i32 as f32 * -14.0;
                let j = (rng() - 0.5) * 16.0 + streak;
                t.px(x, y, [168.0 + j, 140.0 + j, 112.0 + j]);
            }
        }
    });
    p.register("cave_moss", |t, rng| {
        for y in 0..16 {
            for x in 0..16 {
                let j = (rng() - 0.5) * 30.0;
                let c = if rng() < 0.12 { [112.0, 148.0, 58.0] } else { [74.0, 112.0, 48.0] };
                t.px(x, y, [c[0] + j, c[1] + j, c[2] + j]);
            }
        }
    });
    for (name, down) in [("stalagmite", false), ("stalactite", true)] {
        p.register(name, move |t, rng| {
            for (cx, tall, half) in [(7i32, 12i32, 3i32), (3, 6, 1), (12, 8, 2)] {
                for k in 0..tall {
                    let w = (half * (tall - k) + tall - 1) / tall;
                    let y = if down { k } else { 15 - k };
                    for dx in -w..=w {
                        let j = (rng() - 0.5) * 14.0 - dx as f32 * 8.0;
                        t.px((cx + dx).clamp(0, 15), y, [164.0 + j, 138.0 + j, 112.0 + j]);
                    }
                }
            }
        });
    }
    p.register("hanging_vine", |t, rng| {
        for (x, long) in [(2, 9), (5, 15), (8, 12), (11, 15), (14, 7)] {
            for y in 0..long {
                let x = x + ((y / 3) % 2);
                let j = (rng() - 0.5) * 20.0;
                t.px(x.clamp(0, 15), y, [66.0 + j, 108.0 + j, 46.0 + j]);
                if y % 3 == 1 {
                    t.px((x - 1).clamp(0, 15), y, [92.0 + j, 138.0 + j, 58.0 + j]);
                }
            }
        }
    });
    for (name, cap, stem, spots) in [
        ("mushroom", [150.0, 100.0, 70.0], [214.0, 200.0, 176.0], [190.0, 150.0, 116.0]),
        ("glowcap", [62.0, 186.0, 170.0], [170.0, 214.0, 206.0], [214.0, 255.0, 236.0]),
    ] {
        p.register(name, move |t, rng| {
            for (cx, top, half) in [(6i32, 8i32, 4i32), (12, 11, 2)] {
                for y in top + 2..16 {
                    t.px(cx, y, stem);
                    t.px(cx + 1, y, [stem[0] - 30.0, stem[1] - 30.0, stem[2] - 30.0]);
                }
                for (row, w) in [(0, half - 2), (1, half - 1), (2, half)] {
                    for dx in -w.max(0)..=w.max(0) + 1 {
                        let j = (rng() - 0.5) * 14.0 - row as f32 * 8.0;
                        let c = if rng() < 0.14 { spots } else { cap };
                        t.px((cx + dx).clamp(0, 15), top + row, [c[0] + j, c[1] + j, c[2] + j]);
                    }
                }
            }
        });
    }
    p.register("crystal_cluster", |t, rng| {
        for (cx, tall, lean) in [(7i32, 12i32, 0i32), (3, 7, -3), (11, 9, 3), (13, 4, 2)] {
            for k in 0..tall {
                let x = cx + lean * k / tall;
                let y = 15 - k;
                for (dx, c) in [(0, [206.0, 170.0, 255.0]), (1, [134.0, 92.0, 208.0])] {
                    if k == tall - 1 && dx == 1 {
                        continue;
                    }
                    let j = (rng() - 0.5) * 18.0 + if k == tall - 1 { 40.0 } else { 0.0 };
                    t.px((x + dx).clamp(0, 15), y, [c[0] + j, c[1] + j, c[2] + j]);
                }
            }
        }
    });

    // The inside of a kiln's mouth, and the kiln as its icon shows it.
    p.register("soot", |t, rng| t.noisy_fill(rng, [34.0, 28.0, 26.0], 8.0));
    p.register("kiln_front", |t, rng| {
        t.noisy_fill(rng, [150.0, 78.0, 62.0], 16.0);
        for y in 0..16_i32 {
            for x in 0..16_i32 {
                if y % 4 == 3 || (x + 4 * ((y / 4) % 2)) % 8 == 7 {
                    t.px(x, y, [186.0, 168.0, 150.0]);
                }
                let arch = (x - 8).abs() <= 4 && y >= 7 && y <= 13 && !(y == 7 && (x - 8).abs() == 4);
                if arch {
                    t.px(x, y, [34.0, 28.0, 26.0]);
                }
            }
        }
    });

    // One loose board, lying corner to corner.
    p.register("plank", |t, rng| {
        for i in 1..13 {
            let j = (rng() - 0.5) * 16.0;
            for (w, shade) in [(0, 30.0), (1, 0.0), (2, 0.0), (3, -52.0)] {
                t.px(i + w, 13 - i + w, [176.0 + j + shade, 142.0 + j + shade, 88.0 + j + shade]);
            }
        }
    });

    p.register("planks", |t, rng| {
        t.noisy_fill(rng, [176.0, 142.0, 88.0], 16.0);
        let seam = [122.0, 96.0, 56.0];
        for y in [3, 7, 11, 15] {
            for x in 0..16 {
                t.px(x, y, seam);
            }
        }
        for (x, y) in [(4, 1), (12, 5), (2, 9), (10, 13)] {
            t.px(x, y, seam);
        }
    });

    p.register("cobblestone", |t, rng| {
        t.noisy_fill(rng, [110.0, 110.0, 110.0], 18.0);
        for _ in 0..7 {
            let cx = 1 + (rng() * 11.0) as i32;
            let cy = 1 + (rng() * 11.0) as i32;
            let w = 3 + (rng() * 3.0) as i32;
            let h = 3 + (rng() * 3.0) as i32;
            let c = 118.0 + rng() * 34.0;
            for y in 0..h {
                for x in 0..w {
                    let edge = x == 0 || y == 0 || x == w - 1 || y == h - 1;
                    let v = if edge { 74.0 } else { c + (rng() - 0.5) * 14.0 };
                    t.px((cx + x).min(15), (cy + y).min(15), [v, v, v]);
                }
            }
        }
    });

    p.register("glass", |t, rng| {
        let frame = [208.0, 232.0, 238.0];
        for y in 0..16 {
            for x in 0..16 {
                if x == 0 || y == 0 || x == 15 || y == 15 {
                    t.px(x, y, frame);
                } else {
                    t.pxa(x, y, [0.0, 0.0, 0.0, 0.0]);
                }
            }
        }
        let _ = rng();
        for i in 2..7 {
            t.px(i, 8 - i, [226.0, 244.0, 248.0]); // streak
        }
        for i in 4..12 {
            t.px(i, 16 - i, [226.0, 244.0, 248.0]);
        }
    });

    // Pale and cold, like glass, but solid rather than see-through in the
    // middle (real transparency comes from `transmission`, not alpha
    // holes) - a few short crack strokes at odd angles read as distinct
    // from glass's clean long diagonal streaks.
    p.register("ice", |t, rng| {
        t.noisy_fill(rng, [176.0, 214.0, 230.0], 14.0);
        for _ in 0..3 {
            let x0 = (rng() * 12.0) as i32;
            let y0 = (rng() * 12.0) as i32;
            let len = 3 + (rng() * 3.0) as i32;
            for i in 0..len {
                t.px((x0 + i).min(15), (y0 + i).min(15), [210.0, 232.0, 240.0]);
            }
        }
    });

    // A wall-torch look on every face: a dark backing, a wooden stick up the
    // middle, and a bright flame at the top. The block is a plain solid cube
    // for now (see `blocks/torch.json`) - it's the lighting that makes it a
    // torch, so the texture is what has to carry the shape.
    p.register("torch", |t, rng| {
        t.noisy_fill(rng, [38.0, 32.0, 28.0], 12.0);
        for y in 0..10 {
            for x in 7..9 {
                let j = (rng() - 0.5) * 16.0;
                t.px(x, y, [126.0 + j, 92.0 + j, 54.0 + j]);
            }
        }
        // Flame: a hot near-white core fading out to orange at the edges.
        for (y, half) in [(10, 2), (11, 2), (12, 2), (13, 1), (14, 1)] {
            for x in (8 - half)..(8 + half) {
                let core = x == 7 || x == 8;
                let j = (rng() - 0.5) * 22.0;
                let c: [f32; 3] =
                    if core && y < 13 { [255.0, 244.0, 190.0] } else { [252.0, 168.0, 54.0] };
                t.px(x, y, [c[0] + j, c[1] + j, c[2] + j]);
            }
        }
    });

    p.register("bedrock", |t, rng| t.noisy_fill(rng, [70.0, 70.0, 70.0], 60.0));

    p.register("snow", |t, rng| t.noisy_fill(rng, [241.0, 246.0, 250.0], 10.0));

    p.register("bricks", |t, rng| {
        for y in 0..16i32 {
            let row = y / 4;
            for x in 0..16i32 {
                let mortar_y = y % 4 == 3;
                let mortar_x = (x + if row % 2 == 1 { 4 } else { 0 }) % 8 == 7;
                if mortar_y || mortar_x {
                    t.px(x, y, [178.0, 170.0, 160.0]);
                } else {
                    let j = (rng() - 0.5) * 20.0;
                    t.px(x, y, [150.0 + j, 72.0 + j * 0.5, 62.0 + j * 0.5]);
                }
            }
        }
    });

    fn ore(spec: [f32; 3]) -> impl Fn(&mut TilePainter, &mut dyn FnMut() -> f32) {
        move |t, rng| {
            t.noisy_fill(rng, [127.0, 127.0, 127.0], 26.0);
            for _ in 0..5 {
                let cx = 1 + (rng() * 12.0) as i32;
                let cy = 1 + (rng() * 12.0) as i32;
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    if rng() < 0.85 {
                        let j = (rng() - 0.5) * 20.0;
                        t.px(cx + dx, cy + dy, [spec[0] + j, spec[1] + j, spec[2] + j]);
                    }
                }
            }
        }
    }
    p.register("coal_ore", ore([38.0, 38.0, 40.0]));
    p.register("iron_ore", ore([216.0, 175.0, 147.0]));

    // A short forked twig on a transparent background: a plain item, drawn
    // flat in the inventory and as a sprite when dropped.
    p.register("twig", |t, rng| {
        let bark = |rng: &mut dyn FnMut() -> f32| {
            let j = (rng() - 0.5) * 18.0;
            [112.0 + j, 82.0 + j, 50.0 + j]
        };
        for i in 3..13 {
            t.px(i, 15 - i, bark(rng)); // the main stem, bottom-left to top-right
        }
        for i in 0..4 {
            t.px(7 - i, 7 - i, bark(rng)); // a fork off its middle
        }
        t.px(12, 2, [96.0, 140.0, 58.0]); // a last leaf clinging on
        t.px(13, 2, [84.0, 128.0, 50.0]);
        t.px(4, 3, [96.0, 140.0, 58.0]);
    });

    // A few small grey stones on a transparent background - a pebble lying
    // on the ground (and its inventory icon).
    p.register("pebble", |t, rng| {
        for (cx, cy, r) in [(6.0f32, 8.0f32, 2.6f32), (10.5, 10.0, 1.8), (9.5, 5.5, 1.4)] {
            for y in 0..S {
                for x in 0..S {
                    let (dx, dy) = (x as f32 + 0.5 - cx, (y as f32 + 0.5 - cy) * 1.25);
                    let d = (dx * dx + dy * dy).sqrt();
                    if d <= r {
                        // Lit from the top-left, darker toward the far rim.
                        let shade = 1.0 - 0.35 * ((dx + dy) / (2.0 * r)).clamp(-1.0, 1.0) - 0.15 * d / r;
                        let j = (rng() - 0.5) * 16.0;
                        let v = 128.0 * shade + j;
                        t.px(x, y, [v, v * 0.98, v * 0.95]);
                    }
                }
            }
        }
    });

    // Grass plants: blades standing on a transparent background, drawn as a
    // light mask (like `grass_top`) because the biome tints them green. A
    // plant shorter than its tile shows only the tile's lower rows (see
    // `mesher::push_plant`), so a short one is drawn in the bottom half.
    // A tall plant's upper half uses the same blade columns as its lower
    // half, so the blades carry on across the join.
    p.register("grass_short", |t, rng| grass_blades(t, rng, 8, Tips::Between(8, 12)));
    p.register("grass_plain", |t, rng| grass_blades(t, rng, 0, Tips::Between(1, 8)));
    p.register("grass_medium", |t, rng| grass_blades(t, rng, 0, Tips::ToTop));
    p.register("grass_medium_top", |t, rng| grass_blades(t, rng, 8, Tips::Between(9, 13)));
    p.register("grass_large", |t, rng| grass_blades(t, rng, 0, Tips::ToTop));
    p.register("grass_large_top", |t, rng| grass_blades(t, rng, 0, Tips::Between(2, 8)));

    // The training dummy's inventory icon: a little grey figure on a
    // transparent background (its world model is drawn by `block_models.rs`).
    p.register("training_dummy", |t, rng| {
        let grey = |t: &mut TilePainter, x0: i32, y0: i32, x1: i32, y1: i32, base: f32, rng: &mut dyn FnMut() -> f32| {
            for y in y0..=y1 {
                for x in x0..=x1 {
                    // Darker toward the right and bottom, like the model's face shading.
                    let shade = 1.0 - 0.12 * (x - x0) as f32 / (x1 - x0 + 1) as f32 - 0.1 * (y - y0) as f32 / (y1 - y0 + 1) as f32;
                    let v = base * shade + (rng() - 0.5) * 8.0;
                    t.px(x, y, [v, v, v * 1.03]);
                }
            }
        };
        grey(t, 6, 1, 9, 4, 214.0, rng); // head
        grey(t, 5, 5, 10, 9, 200.0, rng); // body
        grey(t, 3, 5, 4, 9, 190.0, rng); // arms
        grey(t, 11, 5, 12, 9, 190.0, rng);
        grey(t, 5, 10, 7, 14, 176.0, rng); // legs
        grey(t, 8, 10, 10, 14, 176.0, rng);
    });

    // A loose bunch of pale green grass fibres, and the cord twisted from them.
    p.register("fiber", |t, rng| {
        for (x0, x1) in [(3, 7), (5, 11), (8, 8), (10, 4), (13, 10)] {
            for y in 2..15 {
                let x = x0 + (x1 - x0) * (14 - y) / 12;
                let j = (rng() - 0.5) * 24.0;
                t.px(x, y, [138.0 + j, 168.0 + j, 76.0 + j]);
            }
        }
        for x in 5..11 {
            t.px(x, 10, [104.0, 122.0, 52.0]); // tied in the middle
        }
    });
    p.register("fiber_string", |t, rng| {
        for i in 2..14 {
            let j = (rng() - 0.5) * 12.0;
            let twist = if i % 3 == 0 { -34.0 } else { 0.0 };
            let wave = [0, 1, 1, 0, -1, -1][i as usize % 6];
            let (x, y) = (i + wave, 15 - i + wave);
            t.px(x, y, [184.0 + j + twist, 172.0 + j + twist, 112.0 + j + twist]);
            t.px(x + 1, y, [146.0 + j + twist, 134.0 + j + twist, 82.0 + j + twist]);
        }
    });

    // Campfire parts: the wood its sticks are drawn with, and a flame on a clear tile.
    p.register("kindling", |t, rng| {
        for y in 0..16 {
            for x in 0..16 {
                let j = (rng() - 0.5) * 30.0;
                t.px(x, y, [132.0 + j, 96.0 + j, 56.0 + j]);
            }
        }
    });
    p.register("flame", |t, rng| {
        for y in 1..16_i32 {
            let half = 1 + (y - 1) * 5 / 14;
            for x in (8 - half)..(8 + half) {
                let edge = (x - 8).abs().max((x - 7).abs());
                if y < 9 && rng() < 0.25 {
                    continue; // ragged toward the tip
                }
                let core = edge <= half / 2 && y > 8;
                let c = if core { [255.0, 232.0, 120.0] } else if edge < half - 1 { [255.0, 160.0, 40.0] } else { [224.0, 88.0, 24.0] };
                t.px(x, y, c);
            }
        }
    });
    // The campfires' flat pictures (inventory, dropped item).
    for (name, logs, lit) in [("campfire_sticks", false, false), ("campfire_sticks_lit", false, true), ("campfire_logs", true, false), ("campfire_logs_lit", true, true)] {
        p.register(name, move |t, rng| {
            let thick = if logs { 3 } else { 1 };
            if lit {
                for y in 3..11 {
                    let half = 1 + (y - 3) / 2;
                    for x in (8 - half)..(8 + half) {
                        t.px(x, y, if y > 6 && (6..10).contains(&x) { [255.0, 224.0, 110.0] } else { [240.0, 128.0, 32.0] });
                    }
                }
            }
            for i in 2..14 {
                for w in 0..thick {
                    let j = (rng() - 0.5) * 20.0;
                    let y = 9 + i / 3 + w;
                    t.px(i, y, [128.0 + j, 90.0 + j, 52.0 + j]);
                    t.px(15 - i, y, [104.0 + j, 72.0 + j, 42.0 + j]);
                }
            }
        });
    }
    p.register("flint", |t, rng| {
        for y in 3..14_i32 {
            let half = 6 - (y - 8_i32).abs();
            for x in (8 - half)..(8 + half) {
                let j = (rng() - 0.5) * 16.0;
                let glint = if x < 8 && y < 8 { 34.0 } else { 0.0 };
                t.px(x, y, [112.0 + j + glint, 114.0 + j + glint, 126.0 + j + glint]);
            }
        }
    });
    p.register("sieve", |t, rng| {
        for y in 3..13 {
            for x in 2..14 {
                let j = (rng() - 0.5) * 14.0;
                let rim = x < 4 || x > 11 || y < 5 || y > 10;
                if rim {
                    t.px(x, y, [138.0 + j, 102.0 + j, 60.0 + j]);
                } else if x % 2 == 0 || y % 2 == 0 {
                    t.px(x, y, [184.0 + j, 172.0 + j, 112.0 + j]); // the string mesh
                }
            }
        }
    });

    // Clay and the bricks made of it and of mud: each stage a material tile for the
    // block's model and a picture of the brick for the inventory.
    p.register("clay", |t, rng| t.noisy_fill(rng, [150.0, 152.0, 164.0], 10.0));
    p.register("mudbricks", |t, rng| {
        for y in 0..16i32 {
            for x in 0..16i32 {
                let j = (rng() - 0.5) * 16.0;
                let joint = y % 4 == 3 || (x + if (y / 4) % 2 == 0 { 0 } else { 4 }) % 8 == 7;
                let c = if joint { [92.0, 72.0, 52.0] } else { [148.0, 116.0, 80.0] };
                t.px(x, y, c.map(|v: f32| v + j));
            }
        }
    });
    for (name, face, colour, straw) in [
        ("mudbrick_wet", "mudbrick_wet_face", [96.0, 74.0, 52.0], true),
        ("mudbrick", "mudbrick_face", [160.0, 126.0, 86.0], true),
        ("clay_brick_wet", "clay_brick_wet_face", [128.0, 130.0, 144.0], false),
        ("clay_brick_dry", "clay_brick_dry_face", [186.0, 164.0, 146.0], false),
        ("brick", "brick_face", [168.0, 78.0, 56.0], false),
    ] {
        p.register(face, move |t, rng| {
            t.noisy_fill(rng, colour, 14.0);
            if straw {
                for _ in 0..9 {
                    let (x, y) = ((rng() * 14.0) as i32, (rng() * 16.0) as i32);
                    t.px(x, y, [182.0, 168.0, 100.0]);
                    t.px(x + 1, y, [182.0, 168.0, 100.0]);
                }
            }
        });
        p.register(name, move |t, rng| {
            for y in 5..12_i32 {
                for x in 2..14_i32 {
                    let j = (rng() - 0.5) * 14.0;
                    let shade = if y >= 10 || x >= 12 { -34.0 } else if y == 5 { 24.0 } else { 0.0 };
                    t.px(x, y, colour.map(|v: f32| v + j + shade));
                }
            }
        });
    }
    p.register("clay_lump", |t, rng| {
        for y in 4..13_i32 {
            let half = 6 - (y - 9).abs();
            for x in (8 - half)..(8 + half) {
                let j = (rng() - 0.5) * 14.0;
                let lit = if y < 8 { 20.0 } else { 0.0 };
                t.px(x, y, [142.0 + j + lit, 146.0 + j + lit, 162.0 + j + lit]);
            }
        }
    });
    p.register("brick_mold", |t, rng| {
        for y in 3..13_i32 {
            for x in 1..15_i32 {
                let j = (rng() - 0.5) * 14.0;
                let wall = !(3..13).contains(&x) || !(5..11).contains(&y) || x == 8 || x == 7;
                if wall {
                    t.px(x, y, [172.0 + j, 132.0 + j, 80.0 + j]);
                }
            }
        }
    });

    // A straight, peeled stick: lighter and cleaner than a twig.
    p.register("stick", |t, rng| {
        for i in 2..15 {
            let j = (rng() - 0.5) * 14.0;
            t.px(i, 16 - i, [150.0 + j, 112.0 + j, 66.0 + j]);
            t.px(i - 1, 16 - i, [118.0 + j, 86.0 + j, 50.0 + j]); // shaded edge
        }
    });

    // The bench top: planks with a lighter worn square and a few tools
    // scratched in; the sides: planks over a dark gap with legs.
    p.register("crafting_bench_top", |t, rng| {
        t.noisy_fill(rng, [176.0, 142.0, 88.0], 14.0);
        for i in 0..16 {
            for edge in [0, 15] {
                t.px(i, edge, [112.0, 84.0, 50.0]);
                t.px(edge, i, [112.0, 84.0, 50.0]);
            }
        }
        for y in 4..12 {
            for x in 4..12 {
                let j = (rng() - 0.5) * 10.0;
                t.px(x, y, [196.0 + j, 164.0 + j, 108.0 + j]);
            }
        }
        for i in 5..11 {
            t.px(i, 6, [92.0, 92.0, 96.0]); // a saw blade
        }
        for i in 6..11 {
            t.px(10, i, [96.0, 66.0, 38.0]); // a mallet handle
        }
        t.px(9, 6, [120.0, 120.0, 124.0]);
    });
    p.register("crafting_bench_side", |t, rng| {
        for y in 0..16 {
            for x in 0..16 {
                let j = (rng() - 0.5) * 14.0;
                let leg = x < 3 || x > 12;
                let c = if y < 4 {
                    [176.0 + j, 142.0 + j, 88.0 + j] // the top's edge
                } else if y == 4 {
                    [112.0, 84.0, 50.0]
                } else if leg {
                    [150.0 + j, 116.0 + j, 70.0 + j]
                } else {
                    [58.0 + j * 0.5, 44.0 + j * 0.5, 30.0 + j * 0.5] // the dark gap
                };
                t.px(x, y, c);
            }
        }
        for x in 3..13 {
            t.px(x, 11, [132.0, 100.0, 60.0]); // a shelf rail
        }
    });

    for stage in 0..DESTROY_STAGES {
        p.register(&destroy_stage_name(stage), move |t, _| {
            let order = crack_order();
            let shown = crack_pixels_shown(stage, &order);
            for y in 0..S {
                for x in 0..S {
                    let o = order[y as usize][x as usize];
                    if o != 0 && o <= shown {
                        // Darker toward the oldest (first-cracked) pixels.
                        let v = 18.0 + 30.0 * o as f32 / shown.max(1) as f32;
                        t.px(x, y, [v, v, v]);
                    }
                }
            }
        });
    }

    p
}

/// How many crack images a block passes through while being mined.
pub const DESTROY_STAGES: usize = 10;

/// The atlas name of crack stage `stage` (`0..DESTROY_STAGES`) - the overlay
/// `interact.rs` draws on a block being mined. Like any tile, a
/// `textures/blocks/destroy_stage_N.png` replaces the procedural one.
pub fn destroy_stage_name(stage: usize) -> String {
    format!("destroy_stage_{stage}")
}

/// One fixed crack pattern for every stage: each cracked pixel is numbered
/// in the order the crack reaches it (`0` = never cracks), so a later stage
/// is always the earlier one plus more - the cracks grow rather than
/// reshuffling. Branches random-walk outward from near the middle.
fn crack_order() -> [[u16; 16]; 16] {
    let mut order = [[0u16; 16]; 16];
    let mut rng = mulberry32(0x5eed_c4ac);
    let mut next = 1u16;
    for branch in 0..6 {
        let (mut x, mut y) = (6 + (rng() * 4.0) as i32, 6 + (rng() * 4.0) as i32);
        let angle = branch as f32 * std::f32::consts::TAU / 6.0 + rng() * 0.6;
        let (dx, dy) = (angle.cos(), angle.sin());
        for _ in 0..12 {
            if !(0..S).contains(&x) || !(0..S).contains(&y) {
                break;
            }
            if order[y as usize][x as usize] == 0 {
                order[y as usize][x as usize] = next;
                next += 1;
            }
            // Mostly along the branch's heading, with a little wander.
            if rng() < dx.abs() / (dx.abs() + dy.abs()) {
                x += dx.signum() as i32;
            } else {
                y += dy.signum() as i32;
            }
        }
    }
    order
}

/// How many of `order`'s numbered pixels stage `stage` shows.
fn crack_pixels_shown(stage: usize, order: &[[u16; 16]; 16]) -> u16 {
    let total = order.iter().flatten().copied().max().unwrap_or(0) as usize;
    ((stage + 1) * total / DESTROY_STAGES) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cracks_only_ever_grow_from_one_stage_to_the_next() {
        let order = crack_order();
        let mut previous = 0;
        for stage in 0..DESTROY_STAGES {
            let shown = crack_pixels_shown(stage, &order);
            assert!(shown > previous, "stage {stage} shows no more than the one before");
            previous = shown;
        }
        let total = order.iter().flatten().filter(|&&o| o != 0).count();
        assert_eq!(previous as usize, total, "the last stage shows the whole crack");
        assert!(total > 40, "a crack pattern of only {total} pixels would barely show");
    }

    #[test]
    fn atlas_builds_deterministically() {
        let a = build_atlas(&default_painters());
        let b = build_atlas(&default_painters());
        assert_eq!(a.pixels, b.pixels);
        assert_eq!(a.indices.len(), 96 + DESTROY_STAGES);
        // No custom textures are supplied in this test run, so the atlas
        // stays at the base procedural resolution.
        assert_eq!(a.tile_size, BASE_TILE_SIZE);
        // stone tile is fully opaque, leaves tile has holes
        let stone = *a.indices.get("stone").unwrap() as usize;
        let leaves = *a.indices.get("leaves").unwrap() as usize;
        let tile_alpha = |idx: usize| -> Vec<u8> {
            let (tx, ty) = (idx % ATLAS_TILES * a.tile_size, idx / ATLAS_TILES * a.tile_size);
            (0..a.tile_size * a.tile_size)
                .map(|i| a.pixels[((ty + i / a.tile_size) * a.atlas_px() + tx + i % a.tile_size) * 4 + 3])
                .collect()
        };
        assert!(tile_alpha(stone).iter().all(|&a| a == 255));
        assert!(tile_alpha(leaves).iter().any(|&a| a == 0));
    }

    fn set_px(pixels: &mut [u8], atlas_px: usize, x: usize, y: usize, v: u8, a: u8) {
        let i = (y * atlas_px + x) * 4;
        pixels[i] = v;
        pixels[i + 1] = v;
        pixels[i + 2] = v;
        pixels[i + 3] = a;
    }

    fn get_px(atlas: &AtlasData, x: usize, y: usize) -> (u8, u8) {
        let i = (y * atlas.atlas_px() + x) * 4;
        (atlas.pixels[i], atlas.pixels[i + 3])
    }

    /// A single-tile `AtlasData` (tile index 0, i.e. the atlas's top-left
    /// corner) for `normalize_tint_mask_tile` tests - real callers get an
    /// `AtlasData` from `build_atlas`, but this function only ever reads
    /// `pixels`/`indices`/`tile_size`, so a hand-built one is enough and
    /// avoids writing real PNG files just to vary per-pixel values.
    fn one_tile_atlas(tile_size: usize, name: &str) -> AtlasData {
        let atlas_px = ATLAS_TILES * tile_size;
        AtlasData {
            pixels: vec![0u8; atlas_px * atlas_px * 4],
            indices: HashMap::from([(name.to_string(), 0u16)]),
            tile_size,
            texture_status: vec![],
        }
    }

    #[test]
    fn normalize_tint_mask_tile_stretches_the_dark_range_up_toward_full_brightness() {
        let mut atlas = one_tile_atlas(2, "mask");
        let px = atlas.atlas_px();
        set_px(&mut atlas.pixels, px, 0, 0, 50, 255); // darkest
        set_px(&mut atlas.pixels, px, 1, 0, 80, 255); // brightest
        set_px(&mut atlas.pixels, px, 0, 1, 65, 255); // midpoint
        set_px(&mut atlas.pixels, px, 1, 1, 50, 255); // ties the darkest

        normalize_tint_mask_tile(&mut atlas, "mask");

        assert_eq!(get_px(&atlas, 0, 0), (200, 255)); // darkest -> TARGET_MIN
        assert_eq!(get_px(&atlas, 1, 0), (255, 255)); // brightest -> full white
        assert_eq!(get_px(&atlas, 1, 1), (200, 255));
        let (mid, _) = get_px(&atlas, 0, 1);
        assert!((227..=228).contains(&mid), "midpoint should land about halfway: {mid}");
    }

    #[test]
    fn normalize_tint_mask_tile_excludes_transparent_pixels_from_the_range_and_leaves_them_untouched() {
        let mut atlas = one_tile_atlas(2, "mask");
        let px = atlas.atlas_px();
        // every opaque pixel is the same value - flat among the pixels that
        // actually count, so this must stay a no-op...
        set_px(&mut atlas.pixels, px, 0, 0, 60, 255);
        set_px(&mut atlas.pixels, px, 1, 0, 60, 255);
        set_px(&mut atlas.pixels, px, 0, 1, 60, 255);
        // ...even though a transparent pixel sits at an extreme value that
        // would otherwise blow the range wide open.
        set_px(&mut atlas.pixels, px, 1, 1, 255, 0);

        normalize_tint_mask_tile(&mut atlas, "mask");

        assert_eq!(get_px(&atlas, 0, 0), (60, 255));
        assert_eq!(get_px(&atlas, 0, 1), (60, 255));
        assert_eq!(get_px(&atlas, 1, 1), (255, 0), "transparent pixel must be left exactly as-is");
    }

    #[test]
    fn normalize_tint_mask_tile_is_a_no_op_for_a_name_this_atlas_does_not_have() {
        let mut atlas = one_tile_atlas(2, "mask");
        let before = atlas.pixels.clone();
        normalize_tint_mask_tile(&mut atlas, "does-not-exist");
        assert_eq!(atlas.pixels, before);
    }

    #[test]
    fn ensure_registered_only_adds_a_painter_when_the_name_is_missing() {
        let mut painters = Painters::new();
        painters.register("stone", |t, rng| t.noisy_fill(rng, [1.0, 1.0, 1.0], 0.0));
        assert_eq!(painters.entries.len(), 1);

        painters.ensure_registered("stone"); // already registered - no-op
        assert_eq!(painters.entries.len(), 1);
        assert!(!painters.placeholders.contains("stone"));

        painters.ensure_registered("ruby"); // missing - gets the placeholder
        assert_eq!(painters.entries.len(), 2);
        assert!(painters.contains("ruby"));
        assert!(painters.placeholders.contains("ruby"));
    }

    /// A throwaway scratch directory, removed when the guard drops.
    struct TempDir(PathBuf);
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    fn temp_dir() -> TempDir {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("craftmjne-atlas-test-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    fn write_png(path: &Path, w: u32, h: u32, pixel: [u8; 4]) {
        let img = image::RgbaImage::from_fn(w, h, |_, _| image::Rgba(pixel));
        img.save(path).unwrap();
    }

    #[test]
    fn load_custom_tile_returns_absent_when_the_file_is_missing() {
        let dir = temp_dir();
        assert!(matches!(load_custom_tile(&dir.0, "nonexistent"), CustomTile::Absent));
    }

    #[test]
    fn load_custom_tile_reads_a_correctly_sized_png() {
        let dir = temp_dir();
        let pixel = [10, 20, 30, 255];
        write_png(&dir.0.join("ruby.png"), BASE_TILE_SIZE as u32, BASE_TILE_SIZE as u32, pixel);
        let CustomTile::Loaded(pixels, size) = load_custom_tile(&dir.0, "ruby") else {
            panic!("expected a loaded tile");
        };
        assert_eq!(size, BASE_TILE_SIZE);
        assert_eq!(pixels.len(), BASE_TILE_SIZE * BASE_TILE_SIZE * 4);
        assert_eq!(&pixels[0..4], &pixel);
    }

    #[test]
    fn load_custom_tile_accepts_every_allowed_larger_size() {
        let dir = temp_dir();
        for &size in &ALLOWED_TILE_SIZES {
            write_png(&dir.0.join("ruby.png"), size as u32, size as u32, [1, 2, 3, 255]);
            let CustomTile::Loaded(_, detected) = load_custom_tile(&dir.0, "ruby") else {
                panic!("expected a loaded tile at size {size}");
            };
            assert_eq!(detected, size);
        }
    }

    #[test]
    fn load_custom_tile_reports_malformed_for_a_disallowed_size() {
        let dir = temp_dir();
        write_png(&dir.0.join("ruby.png"), 20, 20, [10, 20, 30, 255]);
        assert!(matches!(load_custom_tile(&dir.0, "ruby"), CustomTile::Malformed));
    }

    #[test]
    fn load_custom_tile_reports_malformed_for_an_unreadable_file() {
        let dir = temp_dir();
        std::fs::write(dir.0.join("ruby.png"), b"not actually a png").unwrap();
        assert!(matches!(load_custom_tile(&dir.0, "ruby"), CustomTile::Malformed));
    }

    #[test]
    fn a_malformed_custom_texture_falls_back_to_the_placeholder_instead_of_panicking() {
        let dir = temp_dir();
        write_png(&dir.0.join("stone.png"), 20, 20, [10, 20, 30, 255]); // disallowed size
        let atlas = build_atlas_from_dir(&default_painters(), &dir.0);

        let status: std::collections::HashMap<_, _> = atlas.texture_status.iter().cloned().collect();
        assert_eq!(status["stone"], TextureStatus::Placeholder);
        // Everything else, untouched by the malformed file, is still working.
        assert_eq!(status["dirt"], TextureStatus::Working);
    }

    #[test]
    fn upscale_nearest_replicates_each_source_pixel_into_a_block() {
        // 2x2 source -> 4x4 dest (factor 2): each source pixel becomes a
        // 2x2 block of identical pixels, not a blend of its neighbours.
        let src = [
            [255u8, 0, 0, 255], [0, 255, 0, 255],
            [0, 0, 255, 255], [255, 255, 0, 255],
        ];
        let mut buf = vec![0u8; 2 * 2 * 4];
        for (i, px) in src.iter().enumerate() {
            buf[i * 4..i * 4 + 4].copy_from_slice(px);
        }
        let up = upscale_nearest(&buf, 2, 4);
        assert_eq!(up.len(), 4 * 4 * 4);
        // top-left 2x2 block all matches the original top-left pixel
        for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let i = (y * 4 + x) * 4;
            assert_eq!(&up[i..i + 4], &src[0]);
        }
        // bottom-right 2x2 block all matches the original bottom-right pixel
        for (x, y) in [(2, 2), (3, 2), (2, 3), (3, 3)] {
            let i = (y * 4 + x) * 4;
            assert_eq!(&up[i..i + 4], &src[3]);
        }
    }

    #[test]
    fn atlas_uses_a_larger_custom_texture_as_the_whole_atlas_resolution() {
        let dir = temp_dir();
        // Only "stone" gets a custom (larger) texture - everything else,
        // including every other custom-less procedural tile, must still
        // upscale to match, since the whole atlas runs at one resolution.
        write_png(&dir.0.join("stone.png"), 32, 32, [200, 10, 10, 255]);
        let atlas = build_atlas_from_dir(&default_painters(), &dir.0);

        assert_eq!(atlas.tile_size, 32, "one 32x32 custom tile should raise the whole atlas to 32");
        assert_eq!(atlas.pixels.len(), atlas.atlas_px() * atlas.atlas_px() * 4);

        // The custom stone tile's corner pixel is exactly what was supplied.
        let stone = *atlas.indices.get("stone").unwrap() as usize;
        let (tx, ty) = (stone % ATLAS_TILES * 32, stone / ATLAS_TILES * 32);
        let i = (ty * atlas.atlas_px() + tx) * 4;
        assert_eq!(&atlas.pixels[i..i + 4], &[200, 10, 10, 255]);

        // A procedural (non-custom) tile, e.g. "dirt", got upscaled 2x2 per
        // source pixel rather than staying a native-resolution 16x16 block
        // sitting in the corner of a 32x32 slot - spot-check that its
        // (0,0) and (1,1) pixels (which a 2x nearest-neighbor upscale maps
        // to the exact same source pixel) match exactly.
        let dirt = *atlas.indices.get("dirt").unwrap() as usize;
        let (dx, dy) = (dirt % ATLAS_TILES * 32, dirt / ATLAS_TILES * 32);
        let px = |x: usize, y: usize| {
            let i = ((dy + y) * atlas.atlas_px() + dx + x) * 4;
            &atlas.pixels[i..i + 4]
        };
        assert_eq!(px(0, 0), px(1, 1), "a 2x nearest-neighbor upscale must replicate, not blend");
    }
}
