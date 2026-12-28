//! Chunk mesher — turns raw block data into render-ready vertex buffers.
//! Runs on the async compute task pool (pure data in, pure data out).
//!
//! Optimizations:
//!  - Operates on a "padded" copy of the chunk (+1 block shell from the eight
//!    neighbouring chunks) so face culling and AO never need chunk lookups.
//!  - Hidden-face culling: only faces exposed to air / transparent blocks emit.
//!  - Per-vertex ambient occlusion, directional face shading and the propagated
//!    voxel light (`light.rs`) are all baked into vertex colors; the chunk
//!    shader is fully unlit.
//!
//!  - Quads flip along the brighter AO diagonal to avoid interpolation
//!    artifacts.
//!  - Two buckets per chunk: `solid` (opaque + alpha-cutout like leaves/glass)
//!    and `water` (alpha-blended translucent pass).
//!
//! ## What the vertex color channels mean
//!
//! `RGB` is the colored **block** light for that vertex (torches and the
//! like), already multiplied by face shading and ambient occlusion, and
//! already floored at the ambient minimum (`look.rs`).
//!
//! **Sky** light for the same vertex needs three channels of its own, since
//! media tint what passes through them (`light.rs`), and it is spread across
//! two attributes: red in the vertex color's `A` - which is *not* a
//! transparency, the fragment's alpha comes from the texture and the
//! material's `base_alpha`, so that channel was sitting unused - and green
//! and blue in `Mesh::ATTRIBUTE_UV_1` (see [`MeshBucket::sky_gb`]).
//!
//! Keeping sky light separate from block light is the whole point:
//! `chunk.wgsl` combines them as `max(block_rgb, sky_rgb * sky_light)` every
//! frame, which is what lets the day/night cycle brighten, dim and tint the
//! world's sky lighting without touching a single mesh.

use std::sync::LazyLock;

use crate::atlas::BASE_TILE_SIZE;
use crate::blocks::{BlockId, Tables, AIR, AXIS_X, AXIS_Y, AXIS_Z, FLUID_FALLING, FLUID_SOURCE};
use crate::config::{ATLAS_TILES, CHUNK_SIZE, CS, H, WORLD_HEIGHT};
use crate::light::{LightCell, MAX_LIGHT};
use crate::shaders::{tint_at, Part};

// Padded array layout: x,z in [-1, CHUNK_SIZE], y in [-1, WORLD_HEIGHT].
pub const PAD_XZ: usize = CS + 2;
pub const PAD_Y: usize = H + 2;

const SY: i32 = 1;
const SX: i32 = PAD_Y as i32;
const SZ: i32 = (PAD_Y * PAD_XZ) as i32;
const STRIDES: [i32; 3] = [SX, SY, SZ];

#[inline]
pub fn padded_index(x: i32, y: i32, z: i32) -> usize {
    ((y + 1) * SY + (x + 1) * SX + (z + 1) * SZ) as usize
}

/// AO brightness for 0..3 occluders touching a vertex.
const AO_BRIGHT: [f32; 4] = [1.0, 0.82, 0.64, 0.46];

/// A shading factor with its darkness scaled: `strength` 0 removes it, 1 keeps it.
fn softened(factor: f32, strength: f32) -> f32 {
    (1.0 - (1.0 - factor) * strength).clamp(0.0, 1.0)
}

/// How far to nudge a face inward, along its own outward normal, when its
/// neighbour is a *different*, non-opaque block (glass next to water, say).
/// Neither block's face gets culled there - unlike an opaque neighbour, or
/// the same fluid id, there's a real reason to see both (glass's actual
/// cutout holes, the water surface beyond them) - so both faces render at
/// what would otherwise be the exact same plane, and alpha-blended/cutout
/// geometry sitting exactly coincident like that z-fights (flickers,
/// visibly tears, as the depth test can't consistently pick a winner).
/// Pulling each side in by a hair fixes it with no visible seam.
const COINCIDENT_FACE_BIAS: f32 = 1.0 / 512.0;

/// How far to nudge a tinted overlay decal *outward* (toward the camera),
/// along its own face's outward normal, from whatever plane the face's
/// real (untinted) base texture rendered at - the opposite direction from
/// `COINCIDENT_FACE_BIAS`, and for the same reason: two quads sitting at
/// the exact same plane z-fight. An overlay is deliberately drawn as a
/// second, separate quad rather than blended into the base texture at mesh
/// time, because the tint color it needs depends on world position
/// (`biome::grass_tint`) and can't be pre-baked into a single static atlas
/// tile - see the `overlay` section of `blocks.rs`'s module docs.
const OVERLAY_DECAL_BIAS: f32 = 1.0 / 512.0;

/// Fluid tops sit one sixteenth of a block below the true top - a gameplay-
/// geometry constant tied to the base 16x16 grid, deliberately independent
/// of the atlas's actual resolution (`Tables::tile_size`): a hand-supplied
/// 64x64 water texture doesn't need a proportionally smaller dip, it just
/// needs the same "one sixteenth" visual notch a 16x16 one gets.
const FLUID_SURFACE: f32 = 1.0 - 1.0 / BASE_TILE_SIZE as f32;

/// How falling (waterfall) segments render. `Sloped` (the default) tapers
/// each segment's exposed side walls from full height down to a one-pixel
/// sliver, so a multi-block drop reads as a cascading wedge. `Blocky` is the
/// original flat-walled look (a falling segment renders as a plain solid
/// cube) — kept as a real, working alternative rather than deleted, so a
/// future per-fluid setting or graphics option can offer either look
/// without re-deriving this. Flip this constant to switch globally for now.
#[derive(PartialEq, Eq)]
enum FallingWaterStyle {
    // Only reachable by editing `FALLING_WATER_STYLE` below - that's the
    // point (see the doc comment above), not a mistake.
    #[allow(dead_code)]
    Blocky,
    Sloped,
}

const FALLING_WATER_STYLE: FallingWaterStyle = FallingWaterStyle::Sloped;

/// The same world-space corner of a face, in the coordinates of the
/// neighbouring cell across that face: crossing an x face flips the x
/// coordinate, a z face flips z.
fn neighbour_corner(face: usize, px: f32, pz: f32) -> (f32, f32) {
    match face {
        0 | 1 => (1.0 - px, pz),
        4 | 5 => (px, 1.0 - pz),
        _ => (px, pz),
    }
}

/// How the top of a fluid (or frozen-fluid) cell is shaped.
///
/// `Sloped` (the default) gives every top *corner* its own height, shared by
/// every cell that touches that corner: the lowest of the cells around it
/// (see `blend_corner`). So a cell's surface runs from its own height at
/// the upstream edge down to the next cell's height at the downstream edge,
/// whatever the two levels are (16 into 15, 16 into 13), and the surface is
/// one continuous skin with no steps - the same rule serves flowing rivers,
/// waterfalls and any future hand-shaped block.
///
/// `Flat` is the original look: one height for the whole cell top, with a
/// partial "step wall" between neighbours at different heights. Kept as a
/// real, compiled, tested alternative (see `mesh_chunk_styled`) instead of
/// deleted, for a future per-fluid setting or graphics option.
#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum SurfaceStyle {
    // Only reachable through `mesh_chunk_styled` (the tests use it) and by
    // editing `SURFACE_STYLE` below - that's the point, not a mistake.
    #[allow(dead_code)]
    Flat,
    Sloped,
}

/// The style every chunk is meshed with.
pub const SURFACE_STYLE: SurfaceStyle = SurfaceStyle::Sloped;

/// The height of one top corner of a cell, given the cell's own height and
/// the heights of the (up to three) other same-fluid cells touching that
/// corner. `Flat` ignores them; `Sloped` takes the lowest, so the corner
/// matches whichever neighbour is lower and the surface never steps.
fn blend_corner(style: SurfaceStyle, own: f32, others: [Option<f32>; 3]) -> f32 {
    match style {
        SurfaceStyle::Flat => own,
        SurfaceStyle::Sloped => others.into_iter().flatten().fold(own, f32::min),
    }
}

/// Surface height for a fluid cell at `level` blocks from its source, given
/// that fluid's configured `flow_distance`. Level 0 (a permanent source) and
/// `FLUID_FALLING` (a waterfall column) both render full-height; everything
/// else steps down linearly from `FLUID_SURFACE` at level 1 to a thin film at
/// `level == flow_distance` — so a long `flow_distance` slopes gently and a
/// short one drops off steeply, with no per-fluid special-casing needed.
fn fluid_height(level: u8, flow_distance: u8) -> f32 {
    if level == FLUID_SOURCE || level == FLUID_FALLING {
        return FLUID_SURFACE;
    }
    let fd = flow_distance.max(1) as f32;
    let l = (level as f32).min(fd);
    FLUID_SURFACE * (fd - l + 1.0) / (fd + 1.0)
}

/// Which atlas tile a rotated block's face `f` (0:+x,1:-x,2:+y,3:-y,4:+z,
/// 5:-z, matching `Tables::tiles`) should show, given its stored orientation
/// `axis` (`blocks::AXIS_X/Y/Z`). The two faces whose normal lies along
/// `axis` show the block's "cap" texture (the `top`/`bottom` tile slots,
/// preserving which end is which); every other face shows its `side`
/// texture. For `axis == AXIS_Y` this reduces to exactly the plain `tiles
/// [id*6+f]` lookup, so it's cheap and correct to call unconditionally once
/// `Tables::rotates` says a block id cares about rotation at all - no
/// separate "unrotated" code path needed.
fn rotated_tile(tables: &Tables, id: u16, axis: u8, f: usize) -> u16 {
    let face_axis = match f {
        0 | 1 => AXIS_X,
        2 | 3 => AXIS_Y,
        _ => AXIS_Z,
    };
    let base = id as usize * 6;
    if face_axis == axis {
        tables.tiles[base + if f % 2 == 0 { 2 } else { 3 }]
    } else {
        tables.tiles[base] // any side slot - all four are identical by construction
    }
}

struct FaceCorner {
    pos: [f32; 3],
    uv: [f32; 2],
    /// Padded-index offsets of the (side1, side2, corner) AO neighbours.
    ao: [i32; 3],
}

struct Face {
    neighbor_ofs: i32,
    /// Outward unit normal - used to nudge a face's plane slightly inward
    /// when it would otherwise sit exactly coincident with a different
    /// non-opaque neighbour's own face (see the z-fighting note where this
    /// is used, in the main mesh loop).
    dir: [f32; 3],
    shade: f32,
    corners: [FaceCorner; 4],
}

/// Face order: 0:+x 1:-x 2:+y 3:-y 4:+z 5:-z (matches `Tables::tiles`).
/// Corner positions / uvs use a well-tested layout; triangles are
/// (0,1,2)(2,1,3), or (0,1,3)(0,3,2) when AO-flipped.
static FACES: LazyLock<[Face; 6]> = LazyLock::new(|| {
    const DEFS: [([i32; 3], f32, [([i32; 3], [f32; 2]); 4]); 6] = [
        ([1, 0, 0], 0.6, [
            ([1, 1, 1], [0.0, 1.0]), ([1, 0, 1], [0.0, 0.0]),
            ([1, 1, 0], [1.0, 1.0]), ([1, 0, 0], [1.0, 0.0]),
        ]),
        ([-1, 0, 0], 0.6, [
            ([0, 1, 0], [0.0, 1.0]), ([0, 0, 0], [0.0, 0.0]),
            ([0, 1, 1], [1.0, 1.0]), ([0, 0, 1], [1.0, 0.0]),
        ]),
        ([0, 1, 0], 1.0, [
            ([0, 1, 1], [1.0, 1.0]), ([1, 1, 1], [0.0, 1.0]),
            ([0, 1, 0], [1.0, 0.0]), ([1, 1, 0], [0.0, 0.0]),
        ]),
        ([0, -1, 0], 0.5, [
            ([1, 0, 1], [1.0, 0.0]), ([0, 0, 1], [0.0, 0.0]),
            ([1, 0, 0], [1.0, 1.0]), ([0, 0, 0], [0.0, 1.0]),
        ]),
        ([0, 0, 1], 0.8, [
            ([0, 0, 1], [0.0, 0.0]), ([1, 0, 1], [1.0, 0.0]),
            ([0, 1, 1], [0.0, 1.0]), ([1, 1, 1], [1.0, 1.0]),
        ]),
        ([0, 0, -1], 0.8, [
            ([1, 0, 0], [0.0, 0.0]), ([0, 0, 0], [1.0, 0.0]),
            ([1, 1, 0], [0.0, 1.0]), ([0, 1, 0], [1.0, 1.0]),
        ]),
    ];

    DEFS.map(|(dir, shade, corners)| {
        let normal_axis = if dir[0] != 0 { 0 } else if dir[1] != 0 { 1 } else { 2 };
        let neighbor_ofs = dir[0] * SX + dir[1] * SY + dir[2] * SZ;
        let tangents: Vec<usize> = (0..3).filter(|&a| a != normal_axis).collect();
        let (u, v) = (tangents[0], tangents[1]);
        let corners = corners.map(|(pos, uv)| {
            let du = if pos[u] == 1 { 1 } else { -1 };
            let dv = if pos[v] == 1 { 1 } else { -1 };
            let side1 = neighbor_ofs + du * STRIDES[u];
            let side2 = neighbor_ofs + dv * STRIDES[v];
            FaceCorner {
                pos: pos.map(|c| c as f32),
                uv,
                ao: [side1, side2, side1 + dv * STRIDES[v]],
            }
        });
        Face { neighbor_ofs, dir: [dir[0] as f32, dir[1] as f32, dir[2] as f32], shade, corners }
    })
});

const UV_TILE: f32 = 1.0 / ATLAS_TILES as f32;
// The half-texel inset that prevents atlas bleeding at tile borders (and
// the resulting sampled span) depends on the atlas's actual per-tile pixel
// resolution, which isn't known until runtime (`Tables::uv_pad`/`uv_span`,
// baked in by `BlockRegistry::compile` - see `atlas.rs`'s module docs).

#[derive(Default)]
pub struct MeshBucket {
    pub positions: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    /// `rgb` = block light, `a` = the *red* channel of sky light.
    pub colors: Vec<[f32; 4]>,
    /// Sky light's green and blue channels, uploaded as `Mesh::ATTRIBUTE_UV_1`.
    ///
    /// Sky light needs three interpolated floats per vertex now that media
    /// tint it, and the vertex color had exactly one slot free. Rather than
    /// grow the vertex layout with a custom attribute - which would mean
    /// replacing Bevy's standard mesh vertex shader, and this renderer has no
    /// other reason to own one - the remaining two channels go in the second
    /// UV set, which is unused here (chunks sample one atlas) and which Bevy
    /// already plumbs through untouched: adding `ATTRIBUTE_UV_1` to a mesh
    /// makes its pipeline define `VERTEX_UVS_B` and pass `uv_b` to the
    /// fragment stage, interpolated like any other varying.
    ///
    /// The packing is deliberately *not* three values bit-packed into the one
    /// spare float: vertex attributes are interpolated across each triangle,
    /// and interpolating packed integers produces garbage between vertices.
    /// Each channel needs its own interpolated float.
    pub sky_gb: Vec<[f32; 2]>,
    /// Biome tint (`biome::grass_tint`) for a tinted face (`Tables::
    /// tinted`), `[1.0, 1.0, 1.0]` (a multiply no-op) for every other -
    /// uploaded as `Mesh::ATTRIBUTE_NORMAL`.
    ///
    /// Chunks have no real normals to lose: this material is fully unlit
    /// (see the module docs), so nothing anywhere reads `world_normal` for
    /// actual lighting math, and the vertex color + `sky_gb` already spent
    /// every slot this renderer's baked-lighting scheme has. Bevy's
    /// standard mesh vertex shader forwards `ATTRIBUTE_NORMAL` to the
    /// fragment stage as `world_normal` for free the moment the attribute
    /// is present - same "insert the attribute, get a free interpolated
    /// varying with no custom vertex shader" trick `sky_gb` already uses
    /// for `ATTRIBUTE_UV_1`. Chunk entities are spawned with a pure
    /// translation `Transform` (`world.rs`), so the normal matrix is the
    /// identity and the hue survives - but **not the length**: Bevy's
    /// `mesh_normal_local_to_world` normalizes it. So the shader rescales
    /// the unit vector by `sqrt(3)` (making `[1, 1, 1]` a true no-op), and
    /// the mesher carries a tint's own brightness in the light values
    /// instead (`tint_brightness`).
    pub tint: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

impl MeshBucket {
    pub fn is_empty(&self) -> bool {
        self.positions.is_empty()
    }
}

pub struct ChunkMeshData {
    pub solid: MeshBucket,
    pub water: MeshBucket,
}

/// One chunk plus the 1-block shell from its eight neighbours, in the padded
/// layout `padded_index` addresses. Four arrays that must always be indexed
/// identically and stay the same length, so they travel as one value rather
/// than four positional parameters nothing would stop a caller reordering.
/// Built by `world::ChunkMap::build_padded`.
pub struct PaddedChunk {
    pub blocks: Vec<BlockId>,
    pub fluid: Vec<u8>,
    pub axis: Vec<u8>,
    pub light: Vec<LightCell>,
}

impl PaddedChunk {
    /// An all-air, unlit padded chunk - the starting point `build_padded`
    /// copies into, and what tests build their scenarios on top of.
    pub fn empty() -> Self {
        let n = PAD_XZ * PAD_XZ * PAD_Y;
        Self {
            blocks: vec![AIR; n],
            fluid: vec![FLUID_SOURCE; n],
            axis: vec![AXIS_Y; n],
            light: vec![LightCell::DARK; n],
        }
    }
}

/// Smoothly lit vertex value: the average light over the (up to) four cells
/// that touch this vertex on the *outside* of the face - the direct
/// neighbour plus the two side cells and the diagonal corner, which is
/// exactly the set ambient occlusion already samples. Opaque cells are
/// skipped rather than averaged in as darkness; including them would draw a
/// dark seam along every wall/floor join, since those cells are solid rock
/// that light was never in a position to occupy.
fn vertex_light(padded: &PaddedChunk, tables: &Tables, cells: [usize; 4]) -> ([f32; 3], [f32; 3]) {
    let mut block_sum = [0u32; 3];
    let mut sky_sum = [0u32; 3];
    let mut count = 0u32;
    for cell in cells {
        if tables.opaque[padded.blocks[cell] as usize] {
            continue;
        }
        let l = padded.light[cell];
        for c in 0..3 {
            block_sum[c] += l.block[c] as u32;
            sky_sum[c] += l.sky[c] as u32;
        }
        count += 1;
    }
    if count == 0 {
        return ([0.0; 3], [0.0; 3]);
    }
    let inv = 1.0 / (count as f32 * MAX_LIGHT as f32);
    (block_sum.map(|v| v as f32 * inv), sky_sum.map(|v| v as f32 * inv))
}

/// How far above the block below a floor-shaped block (`blocks::Shape::
/// Floor`) is drawn - enough to never z-fight with the ground's own top
/// face, too little to see a gap.
const FLOOR_HEIGHT: f32 = 1.0 / 32.0;

/// A floor-shaped block (a pebble, a twig): its top texture as one flat
/// quad just above the ground, lit by its own cell's light. The chunk
/// material draws both sides, so it's visible from below too.
fn push_floor(bucket: &mut MeshBucket, padded: &PaddedChunk, tables: &Tables, at: [f32; 3], cell: usize, id: BlockId, tint: [f32; 3]) {
    let (block_rgb, sky_rgb) = vertex_light(padded, tables, [cell; 4]);
    let m = tint_brightness(tint);
    let tile = tables.tiles[id as usize * 6 + 2] as usize;
    let tu = (tile % ATLAS_TILES) as f32 * UV_TILE;
    let tv = (tile / ATLAS_TILES) as f32 * UV_TILE;
    let vi = bucket.positions.len() as u32;
    for c in &FACES[2].corners {
        bucket.positions.push([at[0] + c.pos[0], at[1] + FLOOR_HEIGHT, at[2] + c.pos[2]]);
        bucket.uvs.push([tu + tables.uv_pad + c.uv[0] * tables.uv_span, tv + tables.uv_pad + (1.0 - c.uv[1]) * tables.uv_span]);
        bucket.colors.push([
            block_rgb[0].max(tables.look.ambient) * m,
            block_rgb[1].max(tables.look.ambient) * m,
            block_rgb[2].max(tables.look.ambient) * m,
            sky_rgb[0] * m,
        ]);
        bucket.sky_gb.push([sky_rgb[1] * m, sky_rgb[2] * m]);
        bucket.tint.push(tint);
    }
    bucket.indices.extend([vi, vi + 1, vi + 2, vi + 2, vi + 1, vi + 3]);
}

/// How far in from the cell's corners a plant's two crossed pictures start,
/// so their ends don't touch the blocks beside them (vanilla's value).
const PLANT_INSET: f32 = 0.15;

/// A plant (`blocks::Shape::Plant`): its texture on two flat pictures
/// crossed in an X along the cell's diagonals, `tables.plant_height` blocks
/// tall, both lit by the plant's own cell and tinted by the biome when its
/// top face is `tinted`. The chunk material draws both sides and cuts out
/// the transparent pixels, so the same picture serves both planes.
///
/// A plant shorter than its tile shows the tile's *bottom* part, so a pixel
/// stays square: a half-block plant uses the lower 8 rows of its 16.
#[allow(clippy::too_many_arguments)]
fn push_plant(
    bucket: &mut MeshBucket,
    padded: &PaddedChunk,
    tables: &Tables,
    at: [f32; 3],
    cell: usize,
    id: BlockId,
    tint: [f32; 3],
) {
    let (block_rgb, sky_rgb) = vertex_light(padded, tables, [cell; 4]);
    let height = tables.plant_height[id as usize];
    // A hanging plant is drawn down from the top of its cell, showing the top of its tile.
    let hangs = tables.hangs[id as usize];
    let (base, tile_top) = if hangs { (1.0 - height, 0.0) } else { (0.0, 1.0 - height) };
    let tile = tables.tiles[id as usize * 6 + 2] as usize;
    let tu = (tile % ATLAS_TILES) as f32 * UV_TILE;
    let tv = (tile / ATLAS_TILES) as f32 * UV_TILE;
    let m = tint_brightness(tint);
    let (lo, hi) = (PLANT_INSET, 1.0 - PLANT_INSET);
    // Each picture: its two ends on the floor, as (x, z).
    for ends in [[(lo, lo), (hi, hi)], [(hi, lo), (lo, hi)]] {
        let vi = bucket.positions.len() as u32;
        // Corner order: bottom-left, bottom-right, top-left, top-right.
        for (u, top) in [(0.0f32, false), (1.0, false), (0.0, true), (1.0, true)] {
            let (x, z) = ends[u as usize];
            bucket.positions.push([at[0] + x, at[1] + base + if top { height } else { 0.0 }, at[2] + z]);
            let v = if top { tile_top } else { tile_top + height };
            bucket.uvs.push([tu + tables.uv_pad + u * tables.uv_span, tv + tables.uv_pad + v * tables.uv_span]);
            bucket.colors.push([
                block_rgb[0].max(tables.look.ambient) * m,
                block_rgb[1].max(tables.look.ambient) * m,
                block_rgb[2].max(tables.look.ambient) * m,
                sky_rgb[0] * m,
            ]);
            bucket.sky_gb.push([sky_rgb[1] * m, sky_rgb[2] * m]);
            bucket.tint.push(tint);
        }
        bucket.indices.extend([vi, vi + 1, vi + 2, vi + 2, vi + 1, vi + 3]);
    }
}

/// A block drawn by a resource pack's model (`models.rs`): each textured box face as one quad,
/// lit from the cell outside that face, shaded like an ordinary face of that direction. A face
/// lying on the cell's edge is hidden by a neighbour that occludes (`Tables::occludes`), exactly
/// as an ordinary cube's would be; faces inside the cell always draw.
fn push_pack_model(
    bucket: &mut MeshBucket,
    padded: &PaddedChunk,
    tables: &Tables,
    model: &crate::models::CompiledModel,
    at: [f32; 3],
    cell: usize,
) {
    for b in &model.boxes {
        for (f, face) in FACES.iter().enumerate() {
            let Some(tile) = b.tiles[f] else { continue };
            let n_cell = (cell as i32 + face.neighbor_ofs) as usize;
            // The face is on the cell's edge when its plane is the box's outer limit at 0 or 1.
            let axis = if face.dir[0] != 0.0 { 0 } else if face.dir[1] != 0.0 { 1 } else { 2 };
            let on_edge = if face.dir[axis] > 0.0 { b.max[axis] >= 1.0 } else { b.min[axis] <= 0.0 };
            if on_edge && tables.occludes[padded.blocks[n_cell] as usize] {
                continue;
            }
            let (block_rgb, sky_rgb) = vertex_light(padded, tables, [if on_edge { n_cell } else { cell }; 4]);
            let (block_rgb, sky_rgb) = if on_edge || block_rgb != [0.0; 3] || sky_rgb != [0.0; 3] {
                (block_rgb, sky_rgb)
            } else {
                // Inside an opaque cell nothing was ever lit (a half block in solid rock): use the
                // neighbour above so the top reads as lit rather than black.
                vertex_light(padded, tables, [(cell as i32 + SY) as usize; 4])
            };
            let face_shade = softened(face.shade, tables.look.side_shadow);
            let tu = (tile as usize % ATLAS_TILES) as f32 * UV_TILE;
            let tv = (tile as usize / ATLAS_TILES) as f32 * UV_TILE;
            let vi = bucket.positions.len() as u32;
            for c in &face.corners {
                let p = [
                    b.min[0] + c.pos[0] * (b.max[0] - b.min[0]),
                    b.min[1] + c.pos[1] * (b.max[1] - b.min[1]),
                    b.min[2] + c.pos[2] * (b.max[2] - b.min[2]),
                ];
                let uv = crate::models::face_uv(f, p);
                bucket.positions.push([at[0] + p[0], at[1] + p[1], at[2] + p[2]]);
                bucket.uvs.push([tu + tables.uv_pad + uv[0] * tables.uv_span, tv + tables.uv_pad + (1.0 - uv[1]) * tables.uv_span]);
                bucket.colors.push([
                    block_rgb[0].max(tables.look.ambient) * face_shade,
                    block_rgb[1].max(tables.look.ambient) * face_shade,
                    block_rgb[2].max(tables.look.ambient) * face_shade,
                    sky_rgb[0] * face_shade,
                ]);
                bucket.sky_gb.push([sky_rgb[1] * face_shade, sky_rgb[2] * face_shade]);
                bucket.tint.push([1.0; 3]);
            }
            bucket.indices.extend([vi, vi + 1, vi + 2, vi + 2, vi + 1, vi + 3]);
        }
    }
}

/// The ordinary cube's face corners as `(position, uv)`, per face - what a model's UVs must agree with.
#[cfg(test)]
pub(crate) fn face_corner_table() -> Vec<Vec<([f32; 3], [f32; 2])>> {
    FACES.iter().map(|f| f.corners.iter().map(|c| (c.pos, c.uv)).collect()).collect()
}

/// `chunk_origin` is this chunk's world-space `(x, z)` (block coordinates
/// of its `(0, 0)` corner) - the only reason `biome::grass_tint` needs it
/// is to convert the mesher's chunk-local `x`/`z` loop variables into the
/// world columns the biome noise is actually sampled at, so a biome region
/// reads as continuous across a chunk boundary rather than every chunk
/// restarting its own local pattern at `(0, 0)`.
pub fn mesh_chunk(
    padded: &PaddedChunk,
    tables: &Tables,
    climate: &crate::biome::ClimateMaps,
    chunk_origin: (i32, i32),
) -> ChunkMeshData {
    mesh_chunk_styled(padded, tables, climate, chunk_origin, SURFACE_STYLE)
}

/// `mesh_chunk` with an explicit fluid [`SurfaceStyle`].
pub fn mesh_chunk_styled(
    padded: &PaddedChunk,
    tables: &Tables,
    climate: &crate::biome::ClimateMaps,
    chunk_origin: (i32, i32),
    style: SurfaceStyle,
) -> ChunkMeshData {
    debug_assert_eq!(padded.blocks.len(), PAD_XZ * PAD_XZ * PAD_Y);
    debug_assert_eq!(padded.fluid.len(), padded.blocks.len());
    debug_assert_eq!(padded.axis.len(), padded.blocks.len());
    debug_assert_eq!(padded.light.len(), padded.blocks.len());
    let mut solid = MeshBucket::default();
    let mut water = MeshBucket::default();

    for z in 0..CHUNK_SIZE {
        for x in 0..CHUNK_SIZE {
            let mut idx = padded_index(x, 0, z);
            for y in 0..WORLD_HEIGHT {
                let raw = padded.blocks[idx];
                idx += 1; // SY == 1: next Y
                if raw == 0 {
                    continue;
                }
                let cell = idx - 1;

                // A cell holding two things (`pebble@water`) is drawn as
                // each of them in turn - the main block, then the layer -
                // each against neighbours seen as *its* half, so the water
                // around a waterlogged pebble is just more water to cull
                // against, and the pebble just a pebble.
                let layer_id = tables.layer_of[raw as usize];
                let parts: &[(BlockId, bool)] =
                    if layer_id == 0 { &[(raw, false)] } else { &[(tables.base_of[raw as usize], false), (layer_id, true)] };
                for &(id, is_layer) in parts {
                // What a cell is, as far as this part is concerned: a
                // two-part neighbour counts as whichever of its halves is
                // the same block as this part (so water sees `pebble@water`
                // as water, a pebble sees it as a pebble), and otherwise
                // as the half on this part's own side.
                let part_at = |i: usize| -> BlockId {
                    let r = padded.blocks[i];
                    let l = tables.layer_of[r as usize];
                    if l == 0 {
                        return r;
                    }
                    let b = tables.base_of[r as usize];
                    if l == id {
                        l
                    } else if b == id || !is_layer {
                        b
                    } else {
                        l
                    }
                };

                if tables.model[id as usize] {
                    // Drawn by `block_models.rs`, not here.
                    continue;
                }

                if let Some(model) = &tables.pack_models[id as usize] {
                    let bucket = if tables.translucent[id as usize] { &mut water } else { &mut solid };
                    push_pack_model(bucket, padded, tables, model, [x as f32, y as f32, z as f32], cell);
                    continue;
                }

                if tables.plant[id as usize] {
                    let (wx, wz) = (chunk_origin.0 + x, chunk_origin.1 + z);
                    let biome_tint = tables.tinted[id as usize * 6 + 2].then(|| crate::biome::grass_tint(climate, wx, wz));
                    let tint = tint_at(tables, climate, id, Part::Top, wx, wz, biome_tint);
                    push_plant(&mut solid, padded, tables, [x as f32, y as f32, z as f32], cell, id, tint);
                    continue;
                }

                if tables.floor[id as usize] {
                    let tint = tint_at(tables, climate, id, Part::Top, chunk_origin.0 + x, chunk_origin.1 + z, None);
                    push_floor(&mut solid, padded, tables, [x as f32, y as f32, z as f32], cell, id, tint);
                    continue;
                }

                // Bucket routing follows the rendering mode (`transparency:
                // full` -> alpha-blended); the lowered top surface follows
                // `fluid` instead, so a non-fluid `full`-transparency block
                // (fancy translucent glass, say) doesn't get a fluid top,
                // and a future non-`full` fluid still would.
                let is_translucent = tables.translucent[id as usize];
                let bucket = if is_translucent { &mut water } else { &mut solid };
                let is_fluid = tables.fluid[id as usize];
                // Fluids, and what one freezes into, are drawn at the height
                // their stored level says (a frozen river keeps its slope).
                let shaped = is_fluid || tables.level_shaped[id as usize];
                let axis = if tables.rotates[id as usize] { padded.axis[cell] } else { AXIS_Y };
                let level = padded.fluid[cell];
                let flow_dist = tables.flow_distance[id as usize];
                // Covered by more of the same fluid above -> render full
                // height (it's not this stack's exposed surface).
                // Frozen cells at a still or falling level are plain cubes.
                let top_of = |i: usize| -> f32 {
                    let l = padded.fluid[i];
                    if !shaped || !(is_fluid || (l != FLUID_SOURCE && l != FLUID_FALLING)) {
                        1.0
                    } else if part_at(i + SY as usize) == id {
                        1.0
                    } else {
                        fluid_height(l, flow_dist)
                    }
                };
                // Whether a cell is the *exposed* surface of its fluid (not
                // covered by more of it above) and so has a shaped top.
                let exposed = |i: usize| -> bool {
                    let l = padded.fluid[i];
                    shaped && (is_fluid || (l != FLUID_SOURCE && l != FLUID_FALLING)) && part_at(i + SY as usize) != id
                };
                // The height of the top corner at `(px, pz)` (0.0 or 1.0 in
                // the cell's own x/z) of cell `i`: its own height, lowered
                // to match any lower same-fluid cell touching that corner.
                // The value depends only on which cells meet at the corner,
                // not on which of them asks, so two neighbours always agree
                // on their shared edge. A covered or unshaped cell stays
                // flat at the top of its cell.
                let corner_top = |i: usize, px: f32, pz: f32| -> f32 {
                    let own = top_of(i);
                    if !shaped || !exposed(i) {
                        return own;
                    }
                    let dx = if px > 0.5 { SX } else { -SX };
                    let dz = if pz > 0.5 { SZ } else { -SZ };
                    let near = |ofs: i32| -> Option<f32> {
                        let j = (i as i32 + ofs) as usize;
                        (part_at(j) == id).then(|| top_of(j))
                    };
                    blend_corner(style, own, [near(dx), near(dz), near(dx + dz)])
                };

                for (f, face) in FACES.iter().enumerate() {
                    let n_cell = (cell as i32 + face.neighbor_ofs) as usize;
                    let nid = part_at(n_cell);
                    let is_side = matches!(f, 0 | 1 | 4 | 5);
                    let mut bottom = 0.0f32;
                    let mut stepped = false;
                    if nid != 0 {
                        if tables.occludes[nid as usize] {
                            continue;
                        }
                        if nid == id {
                            if shaped && is_side {
                                // Same fluid next door, lower than us at some
                                // corner of the shared edge: draw the part of
                                // the wall between its surface and ours
                                // instead of culling the face outright (a
                                // flat cull would leave a gap). Under
                                // `Sloped` two exposed cells share their edge
                                // corners, so this only fires against a
                                // covered neighbour; under `Flat` it's the
                                // old step wall.
                                let lower = face.corners.iter().filter(|c| c.pos[1] == 1.0).any(|c| {
                                    let (npx, npz) = neighbour_corner(f, c.pos[0], c.pos[2]);
                                    corner_top(cell, c.pos[0], c.pos[2]) > corner_top(n_cell, npx, npz) + 1e-4
                                });
                                if !lower {
                                    continue;
                                }
                                stepped = true;
                            } else {
                                continue;
                            }
                        }
                    }
                    // A falling (waterfall) segment's exposed walls taper
                    // from full height at the top - touching whatever feeds
                    // it from directly above - down to a one-pixel sliver at
                    // the bottom, instead of a flat rectangular wall. Chained
                    // down a multi-block drop this reads as one continuous
                    // cascade rather than a stack of solid cubes. Doesn't
                    // apply where the step-wall case above already set a
                    // (different) partial bottom, or under `Blocky` style -
                    // and, critically, only applies to the *last* segment of
                    // a fall (nothing but the same fluid continuing below).
                    // Every segment used to taper unconditionally, which
                    // left a real gap: segment N's wall stopped a sixteenth
                    // short of its own floor while segment N-1 below it (if
                    // also "covered above" and hence full-height on top)
                    // started exactly at its own ceiling - a periodic
                    // sixteenth-of-a-block notch at every internal block
                    // boundary down a multi-block waterfall, not the single
                    // continuous slope the cascade was supposed to read as.
                    if is_fluid
                        && is_side
                        && level == FLUID_FALLING
                        && !stepped
                        && FALLING_WATER_STYLE == FallingWaterStyle::Sloped
                        && part_at(cell - SY as usize) != id
                    {
                        bottom = 1.0 / BASE_TILE_SIZE as f32;
                    }

                    // Reaching here with a real (non-air) neighbour means
                    // that neighbour is non-opaque (an opaque one already
                    // hit `continue` above) and, if it's the same fluid id,
                    // already went through the step-wall path (a real
                    // height difference, not a coincident plane). What's
                    // left - a different, non-opaque block, e.g. glass next
                    // to water - has both sides' faces rendering at what
                    // would otherwise be the exact same plane, so nudge
                    // this one inward to avoid z-fighting (see
                    // `COINCIDENT_FACE_BIAS`).
                    // Likewise the water or ice around a slab or stair, whose faces lie on
                    // the same planes as the cell's.
                    let around_a_model = is_layer && tables.pack_models[tables.base_of[raw as usize] as usize].is_some();
                    let bias = if (nid != 0 && nid != id) || around_a_model { COINCIDENT_FACE_BIAS } else { 0.0 };

                    let tile = rotated_tile(tables, id, axis, f) as usize;

                    // One tint per face, not per corner: unlike AO (which
                    // genuinely varies per vertex), biome color is the same
                    // across a whole quad. Indexed by the logical face `f`,
                    // not the rotation-remapped `tile` - tinted-ness is a
                    // property of which *slot* a block's `FaceTint` config
                    // set, independent of which physical tile a rotated
                    // instance happens to be showing there.
                    let (wx, wz) = (chunk_origin.0 + x, chunk_origin.1 + z);
                    let biome_tint = tables.tinted[id as usize * 6 + f].then(|| crate::biome::grass_tint(climate, wx, wz));
                    let tint = tint_at(tables, climate, id, Part::of_face(f), wx, wz, biome_tint);

                    // Per-corner AO and baked light, computed once
                    // regardless of how many quads this face ends up
                    // emitting (the base texture, plus an optional tinted
                    // overlay decal below - see `Tables::has_overlay`):
                    // neither depends on which texture or tint a particular
                    // quad samples, only on this face's position and
                    // neighbourhood.
                    let mut ao = [1.0f32; 4];
                    let mut corner_pos = [[0.0f32; 3]; 4];
                    let mut corner_color = [[0.0f32; 4]; 4];
                    let mut corner_skygb = [[0.0f32; 2]; 4];
                    for (ci, c) in face.corners.iter().enumerate() {
                        let mut bright = 1.0;
                        if !is_translucent {
                            let occ = |o: i32| {
                                tables.opaque[padded.blocks[(cell as i32 + o) as usize] as usize]
                                    as u32
                            };
                            let (s1, s2) = (occ(c.ao[0]), occ(c.ao[1]));
                            let level = if s1 == 1 && s2 == 1 { 3 } else { s1 + s2 + occ(c.ao[2]) };
                            bright = AO_BRIGHT[level as usize];
                        }
                        ao[ci] = bright;

                        corner_pos[ci] = [
                            x as f32 + c.pos[0],
                            y as f32
                                + if c.pos[1] == 1.0 {
                                    corner_top(cell, c.pos[0], c.pos[2])
                                } else if stepped {
                                    // Down to the neighbour's surface at this corner.
                                    let (npx, npz) = neighbour_corner(f, c.pos[0], c.pos[2]);
                                    corner_top(n_cell, npx, npz).min(corner_top(cell, c.pos[0], c.pos[2]))
                                } else {
                                    bottom
                                },
                            z as f32 + c.pos[2],
                        ];

                        // The four cells touching this vertex outside the
                        // face - the same neighbourhood the AO above just
                        // sampled, reused for smooth lighting.
                        let at = |o: i32| (cell as i32 + o) as usize;
                        let (block_rgb, sky_rgb) = vertex_light(
                            padded,
                            tables,
                            [n_cell, at(c.ao[0]), at(c.ao[1]), at(c.ao[2])],
                        );
                        let shade = softened(face.shade, tables.look.side_shadow) * softened(bright, tables.look.corner_shadow);
                        corner_color[ci] = [
                            block_rgb[0].max(tables.look.ambient) * shade,
                            block_rgb[1].max(tables.look.ambient) * shade,
                            block_rgb[2].max(tables.look.ambient) * shade,
                            sky_rgb[0] * shade,
                        ];
                        // Sky green/blue ride in UV_1 - see `MeshBucket::
                        // sky_gb`. Red stays in the color alpha it already
                        // occupied, so this adds one attribute rather than
                        // moving what was already working.
                        corner_skygb[ci] = [sky_rgb[1] * shade, sky_rgb[2] * shade];
                    }

                    // Emits one quad from this face's precomputed per-corner
                    // AO/light - the base call below, and an optional
                    // overlay decal call after it, both funnel through here
                    // so the two can never disagree about AO, lighting, or
                    // corner winding, only about which tile/tint/plane they
                    // use.
                    let mut push_quad = |tile: usize, tint: [f32; 3], quad_bias: f32| {
                        let tu = (tile % ATLAS_TILES) as f32 * UV_TILE;
                        let tv = (tile / ATLAS_TILES) as f32 * UV_TILE;
                        let vi = bucket.positions.len() as u32;
                        // The vertex shader normalizes the tint (see
                        // `MeshBucket::tint`), so its brightness rides in
                        // the light values instead, which the shader
                        // multiplies by in the same product.
                        let m = tint_brightness(tint);
                        for (ci, c) in face.corners.iter().enumerate() {
                            bucket.positions.push([
                                corner_pos[ci][0] - quad_bias * face.dir[0],
                                corner_pos[ci][1] - quad_bias * face.dir[1],
                                corner_pos[ci][2] - quad_bias * face.dir[2],
                            ]);
                            bucket.uvs.push([
                                tu + tables.uv_pad + c.uv[0] * tables.uv_span,
                                tv + tables.uv_pad + (1.0 - c.uv[1]) * tables.uv_span,
                            ]);
                            bucket.colors.push(corner_color[ci].map(|v| v * m));
                            bucket.sky_gb.push(corner_skygb[ci].map(|v| v * m));
                            // See `MeshBucket::tint` - rides in ATTRIBUTE_NORMAL.
                            bucket.tint.push(tint);
                        }
                        if ao[0] + ao[3] > ao[1] + ao[2] {
                            bucket.indices.extend([vi, vi + 1, vi + 3, vi, vi + 3, vi + 2]);
                        } else {
                            bucket.indices.extend([vi, vi + 1, vi + 2, vi + 2, vi + 1, vi + 3]);
                        }
                    };

                    push_quad(tile, tint, bias);

                    // A tinted overlay decal (see the module docs' `overlay`
                    // section in `blocks.rs`, and `OVERLAY_DECAL_BIAS`'s own
                    // doc comment) - a second, always-tinted quad nudged out
                    // in front of the base quad just pushed, so an overlay
                    // texture's transparent majority shows the untinted base
                    // through it instead of a hole.
                    if tables.has_overlay[id as usize * 6 + f] {
                        let overlay_tile = tables.overlay_tile[id as usize * 6 + f] as usize;
                        let biome_tint = Some(crate::biome::grass_tint(climate, wx, wz));
                        let overlay_tint = tint_at(tables, climate, id, Part::Overlay, wx, wz, biome_tint);
                        push_quad(overlay_tile, overlay_tint, bias - OVERLAY_DECAL_BIAS);
                    }
                }
                }
            }
        }
    }

    ChunkMeshData { solid, water }
}

/// A plain item's dropped look: one upright square of its texture,
/// `size` blocks on a side, centred on the origin and facing +z (the chunk
/// material draws both sides). Lit like `cube_mesh`, untinted the same way.
pub fn sprite_mesh(tables: &Tables, size: f32, light: LightCell, tile: u16) -> MeshBucket {
    let inv = 1.0 / MAX_LIGHT as f32;
    let block = light.block.map(|v| (v as f32 * inv).max(tables.look.ambient));
    let sky = light.sky.map(|v| v as f32 * inv);
    let tu = (tile as usize % ATLAS_TILES) as f32 * UV_TILE;
    let tv = (tile as usize / ATLAS_TILES) as f32 * UV_TILE;
    let mut bucket = MeshBucket::default();
    let h = size / 2.0;
    for (x, y, u, v) in [(-h, -h, 0.0, 0.0), (h, -h, 1.0, 0.0), (-h, h, 0.0, 1.0), (h, h, 1.0, 1.0)] {
        bucket.positions.push([x, y, 0.0]);
        bucket.uvs.push([tu + tables.uv_pad + u * tables.uv_span, tv + tables.uv_pad + (1.0 - v) * tables.uv_span]);
        bucket.colors.push([block[0], block[1], block[2], sky[0]]);
        bucket.sky_gb.push([sky[1], sky[2]]);
        bucket.tint.push([0.0; 3]);
    }
    bucket.indices.extend([0, 1, 2, 2, 1, 3]);
    bucket
}

/// How bright a tint is relative to white: `|tint| / |[1, 1, 1]|`. The
/// vertex shader normalizes the tint attribute, losing this, so the mesher
/// multiplies it into the vertex light instead; `chunk.wgsl` multiplies
/// light and tint together, so the product comes out the same. Exactly `1.0`
/// for white, so untinted faces are untouched.
fn tint_brightness(tint: [f32; 3]) -> f32 {
    if tint == [1.0; 3] {
        return 1.0;
    }
    (tint[0] * tint[0] + tint[1] * tint[1] + tint[2] * tint[2]).sqrt() / 3f32.sqrt()
}

/// A free-standing cube centred on the origin, `size` blocks on a side, for
/// things drawn outside the chunk meshes but through the same chunk
/// material: dropped items, and the crack overlay on a block being mined. `tile_of`
/// picks each face's atlas tile (same face order as `Tables::tiles`).
///
/// Every vertex takes the one `light` cell given, under the usual per-face
/// shade; there's no ambient occlusion, since a lone cube has no neighbours
/// to be occluded by. The caller rebuilds it when that cell's light changes.
///
/// Its tint is all zeros, which `chunk.wgsl` reads as "untinted" - unlike
/// `[1, 1, 1]`, a zero vector survives the vertex shader's normal transform
/// unchanged under any rotation, so these meshes can spin. (A real tint
/// would be rotated along with the cube, which is why dropped items are
/// never tinted.)
pub fn cube_mesh(tables: &Tables, size: f32, light: LightCell, tile_of: impl Fn(usize) -> u16) -> MeshBucket {
    let inv = 1.0 / MAX_LIGHT as f32;
    let block = light.block.map(|v| (v as f32 * inv).max(tables.look.ambient));
    let sky = light.sky.map(|v| v as f32 * inv);
    let mut bucket = MeshBucket::default();
    for (f, face) in FACES.iter().enumerate() {
        let tile = tile_of(f) as usize;
        let tu = (tile % ATLAS_TILES) as f32 * UV_TILE;
        let tv = (tile / ATLAS_TILES) as f32 * UV_TILE;
        let shade = softened(face.shade, tables.look.side_shadow);
        let vi = bucket.positions.len() as u32;
        for c in &face.corners {
            bucket.positions.push(c.pos.map(|p| (p - 0.5) * size));
            bucket.uvs.push([
                tu + tables.uv_pad + c.uv[0] * tables.uv_span,
                tv + tables.uv_pad + (1.0 - c.uv[1]) * tables.uv_span,
            ]);
            bucket.colors.push([block[0] * shade, block[1] * shade, block[2] * shade, sky[0] * shade]);
            bucket.sky_gb.push([sky[1] * shade, sky[2] * shade]);
            bucket.tint.push([0.0; 3]);
        }
        bucket.indices.extend([vi, vi + 1, vi + 2, vi + 2, vi + 1, vi + 3]);
    }
    bucket
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::light::AMBIENT_LIGHT;
    use crate::blocks::BlockRegistry;
    use crate::config::block_index;

    #[test]
    fn a_shader_recolours_grass_tops_and_their_side_overlay_but_not_the_dirt() {
        let (reg, mut tables) = tables();
        let grass = reg.id("grass");
        let set: crate::shaders::ShaderSet = serde_json::from_str(
            r##"{"blocks":{"grass":{"all":{"color":"#ff0000"}},"pebble":{"top":{"color":"#0000ff"}}}}"##,
        )
        .unwrap();
        let compiled = crate::shaders::compile_shaders(&set, &reg, &tables);
        std::sync::Arc::get_mut(&mut tables).unwrap().shaders = compiled;
        let mut padded = lit_padded();
        padded.blocks[padded_index(5, 10, 5)] = grass;
        padded.blocks[padded_index(5, 11, 5)] = reg.id("pebble");
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));
        let count = |want: [f32; 3]| {
            let near = |t: &&[f32; 3]| t.iter().zip(want).all(|(a, b)| (a - b).abs() < 0.01);
            mesh.solid.tint.iter().filter(near).count()
        };
        assert_eq!(count([1.0, 0.002, 0.002]), 5 * 4, "the top and four overlays");
        assert_eq!(count([1.0, 1.0, 1.0]), 5 * 4, "four dirt sides and the dirt bottom");
        assert_eq!(count([0.002, 0.002, 1.0]), 4, "the pebble");
    }

    #[test]
    fn a_floor_block_is_one_low_quad_on_the_ground_and_hides_nothing() {
        let (reg, tables) = tables();
        let stone = reg.id("stone");
        let pebble = reg.id("pebble");
        let mut padded = lit_padded();
        padded.blocks[padded_index(5, 10, 5)] = stone;
        padded.blocks[padded_index(5, 11, 5)] = pebble;
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));
        let pebble_quad: Vec<_> = mesh.solid.positions.iter().filter(|p| (p[1] - (11.0 + FLOOR_HEIGHT)).abs() < 1e-6).collect();
        assert_eq!(pebble_quad.len(), 4, "one quad just above the stone");
        assert!(pebble_quad.iter().all(|p| (5.0..=6.0).contains(&p[0]) && (5.0..=6.0).contains(&p[2])));
        // The stone keeps all six faces, its top included: a pebble doesn't
        // cover it.
        assert_eq!(mesh.solid.positions.len(), 6 * 4 + 4, "the stone's six faces and the pebble's one");
    }

    /// Whether the water cell at (4, 11, 5) draws its +x face (the plane at
    /// x = 5, biased inward when it faces a different non-opaque block) into
    /// the pebble cell next to it.
    fn draws_wall_toward_pebble(waterlogged: bool) -> bool {
        let (reg, tables) = tables();
        let (stone, pebble, water) = (reg.id("stone"), reg.id("pebble"), reg.id("water"));
        let mut padded = lit_padded();
        padded.blocks[padded_index(5, 10, 5)] = stone;
        padded.blocks[padded_index(5, 11, 5)] = if waterlogged { reg.id("pebble@water") } else { pebble };
        padded.blocks[padded_index(4, 11, 5)] = water;
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));
        mesh.water.positions.iter().any(|p| (p[0] - (5.0 - COINCIDENT_FACE_BIAS)).abs() < 1e-6)
    }

    #[test]
    fn water_has_no_wall_against_a_waterlogged_pebble() {
        assert!(draws_wall_toward_pebble(false), "a pebble on dry ground is a real edge of the water");
        assert!(!draws_wall_toward_pebble(true), "a waterlogged pebble is more water, not an edge of it");
    }

    #[test]
    fn a_waterlogged_pebble_draws_both_its_pebble_and_its_water() {
        let (reg, tables) = tables();
        let (stone, wet) = (reg.id("stone"), reg.id("pebble@water"));
        let mut padded = lit_padded();
        padded.blocks[padded_index(5, 10, 5)] = stone;
        padded.blocks[padded_index(5, 11, 5)] = wet;
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));
        // The pebble's low quad lands in the solid bucket, on top of the
        // stone's own six faces...
        assert_eq!(mesh.solid.positions.len(), 6 * 4 + 4, "the stone's faces and the pebble's quad");
        assert!(mesh.solid.positions.iter().any(|p| (p[1] - (11.0 + FLOOR_HEIGHT)).abs() < 1e-6));
        // ...and the water around it is drawn into the blended bucket as a
        // cell of water: five exposed faces (the stone hides the bottom).
        assert_eq!(mesh.water.positions.len(), 5 * 4, "the water layer's faces");
    }

    #[test]
    fn a_pebble_with_no_water_draws_no_water() {
        let (reg, tables) = tables();
        let (stone, pebble) = (reg.id("stone"), reg.id("pebble"));
        let mut padded = lit_padded();
        padded.blocks[padded_index(5, 10, 5)] = stone;
        padded.blocks[padded_index(5, 11, 5)] = pebble;
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));
        assert!(mesh.water.positions.is_empty());
    }

    /// The top of the ice cell at (5, 11, 5): `level` as stored there.
    fn ice_top(level: u8) -> f32 {
        let (reg, tables) = tables();
        let (stone, ice) = (reg.id("stone"), reg.id("ice"));
        let mut padded = lit_padded();
        padded.blocks[padded_index(5, 10, 5)] = stone;
        padded.blocks[padded_index(5, 11, 5)] = ice;
        padded.fluid[padded_index(5, 11, 5)] = level;
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));
        mesh.solid.positions.iter().chain(&mesh.water.positions).map(|p| p[1]).fold(0.0, f32::max) - 11.0
    }

    #[test]
    fn frozen_flowing_water_keeps_the_waters_geometry() {
        assert_eq!(ice_top(FLUID_SOURCE), 1.0, "ordinary ice is a full cube");
        assert_eq!(ice_top(FLUID_FALLING), 1.0, "a frozen waterfall is a column");
        let (shallow, deep) = (ice_top(6), ice_top(1));
        assert!(shallow < deep && deep < 1.0, "flowing ice slopes like flowing water: {shallow} {deep}");
        let water_top = fluid_height(1, 7);
        assert!((deep - water_top).abs() < 1e-6, "same height as the water it froze from");
    }

    #[test]
    fn ice_beside_flowing_ice_gets_a_step_wall_like_water_does() {
        let quads = |level: u8| {
            let (reg, tables) = tables();
            let (stone, ice) = (reg.id("stone"), reg.id("ice"));
            let mut padded = lit_padded();
            for x in [4, 5] {
                padded.blocks[padded_index(x, 10, 5)] = stone;
                padded.blocks[padded_index(x, 11, 5)] = ice;
            }
            padded.fluid[padded_index(5, 11, 5)] = level;
            let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));
            (mesh.solid.positions.len() + mesh.water.positions.len()) / 4
        };
        // Two cubes share one culled face; make one of them lower and the
        // cube's side toward it shows the part above the lower surface.
        assert_eq!(quads(3), quads(FLUID_SOURCE) + 1);
    }

    #[test]
    fn a_tints_brightness_rides_in_the_light_because_the_shader_normalizes_it() {
        assert_eq!(tint_brightness([1.0; 3]), 1.0);
        // What the shader computes: light * normalize(tint) * sqrt(3). With
        // the light scaled by tint_brightness, that's light * tint exactly.
        for tint in [[0.296f32, 0.917, 0.266], [0.1, 0.2, 0.05], [0.9, 0.9, 0.9]] {
            let len = (tint.iter().map(|c| c * c).sum::<f32>()).sqrt();
            for c in 0..3 {
                let shown = tint_brightness(tint) * tint[c] / len * 3f32.sqrt();
                assert!((shown - tint[c]).abs() < 1e-5, "{tint:?} channel {c}: {shown}");
            }
        }
    }

    #[test]
    fn a_free_standing_cube_has_six_untinted_faces_lit_by_its_cell() {
        let (reg, tables) = tables();
        let stone = reg.id("stone");
        let mut light = LightCell::DARK;
        light.sky = [MAX_LIGHT, MAX_LIGHT / 2, 0];
        let cube = cube_mesh(&tables, 0.25, light, |f| tables.tiles[stone as usize * 6 + f]);
        assert_eq!(cube.positions.len(), 24);
        assert_eq!(cube.indices.len(), 36);
        for p in &cube.positions {
            assert!(p.iter().all(|c| (c.abs() - 0.125).abs() < 1e-6), "corner {p:?} isn't on a 0.25 cube");
        }
        assert!(cube.tint.iter().all(|t| *t == [0.0; 3]));
        // Top face (shade 1.0): sky as given, block light floored at ambient.
        let top = &cube.colors[8..12];
        assert!(top.iter().all(|c| (c[3] - 1.0).abs() < 1e-6 && (c[0] - AMBIENT_LIGHT).abs() < 1e-6));
        assert!(cube.sky_gb[8..12].iter().all(|gb| (gb[0] - 0.5).abs() < 0.01 && gb[1] == 0.0));
    }

    /// Tables for `stone` drawn by the given model JSON (any texture name resolves to tile 1).
    fn tables_with_stone_model(json: &str) -> (BlockRegistry, std::sync::Arc<Tables>) {
        let mut reg = BlockRegistry::with_defaults();
        let atlas = crate::atlas::build_atlas(&crate::atlas::default_painters());
        let mut tables = reg.compile(&atlas.indices, atlas.tile_size);
        let raw = crate::models::parse_model(json, &crate::overlay::KindDir::pack("x")).unwrap();
        let everything: std::collections::HashMap<String, u16> = ["stone", "stone_top", "planks"].iter().map(|n| (n.to_string(), 1)).collect();
        let model = crate::models::compile_model(&raw, &everything);
        let id = reg.id("stone");
        std::sync::Arc::get_mut(&mut tables).unwrap().apply_models([(id, model)].into(), Default::default());
        (reg, tables)
    }

    const SLAB_MODEL: &str = r#"{"boxes": [{"from": [0,0,0], "to": [16,8,16], "textures": {"all": "stone"}}]}"#;
    const CUBE_MODEL: &str = r#"{"boxes": [{"from": [0,0,0], "to": [16,16,16], "textures": {"all": "planks"}}]}"#;

    #[test]
    fn a_slab_model_is_drawn_half_height_and_a_neighbour_still_shows_the_face_behind_it() {
        let (reg, tables) = tables_with_stone_model(SLAB_MODEL);
        let (stone, dirt) = (reg.id("stone"), reg.id("dirt"));
        let mut padded = lit_padded();
        padded.blocks[padded_index(5, 10, 5)] = stone; // the slab
        padded.blocks[padded_index(6, 10, 5)] = dirt; // a cube beside it
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));
        // The slab's top is at y = 10.5, not 11.
        assert!(mesh.solid.positions.iter().any(|p| (p[1] - 10.5).abs() < 1e-6 && (5.0..=6.0).contains(&p[0])), "half-height top");
        assert!(!mesh.solid.positions.iter().any(|p| p[0] < 6.0 && (p[1] - 11.0).abs() < 1e-6), "nothing of the slab reaches the top of the cell");
        // The dirt block's -x face (the plane x = 6) is still drawn: a half-block doesn't hide it.
        let dirt_face = mesh.solid.positions.iter().filter(|p| (p[0] - 6.0).abs() < 1e-6 && p[1] >= 10.0 && p[1] <= 11.0 && (5.0..=6.0).contains(&p[2])).count();
        assert!(dirt_face >= 4, "the cube's face toward the slab must draw, found {dirt_face} vertices");
    }

    #[test]
    fn a_cube_model_costs_nothing_extra_and_still_hides_faces_like_a_cube() {
        let (reg, tables) = tables_with_stone_model(CUBE_MODEL);
        let stone = reg.id("stone");
        let mut padded = lit_padded();
        padded.blocks[padded_index(5, 10, 5)] = stone;
        padded.blocks[padded_index(6, 10, 5)] = stone;
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));
        // Two cubes side by side: 2 * 6 faces, minus the shared pair.
        assert_eq!(mesh.solid.positions.len(), 10 * 4, "the faces between two filled model cells are hidden");
    }

    #[test]
    fn a_model_lights_and_textures_its_faces_from_the_atlas_tile_it_names() {
        let (reg, tables) = tables_with_stone_model(SLAB_MODEL);
        let mut padded = lit_padded();
        padded.blocks[padded_index(5, 10, 5)] = reg.id("stone");
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));
        assert_eq!(mesh.solid.positions.len(), 24, "six faces of one box");
        // Every vertex of the slab is lit by the sky (shade <= 1) and carries a plain tint.
        assert!(mesh.solid.colors.iter().all(|c| c[3] > 0.0));
        assert!(mesh.solid.tint.iter().all(|t| *t == [1.0; 3]));
        // The side faces sample only the lower half of their tile (the part matching where they sit).
        let tile_v = |v: f32| ((v / UV_TILE) - (v / UV_TILE).floor()).clamp(0.0, 1.0);
        // Faces are pushed in order, four vertices each: the -x face is the second.
        let side_vs: Vec<f32> = mesh.solid.uvs[4..8].iter().map(|uv| tile_v(uv[1])).collect();
        let (lo, hi) = (side_vs.iter().cloned().fold(f32::MAX, f32::min), side_vs.iter().cloned().fold(f32::MIN, f32::max));
        assert!(hi - lo < 0.55 && hi - lo > 0.4, "the -x face spans half the tile height: {lo}..{hi}");
    }

    fn tables() -> (BlockRegistry, std::sync::Arc<Tables>) {
        let mut reg = BlockRegistry::with_defaults();
        let atlas = crate::atlas::build_atlas(&crate::atlas::default_painters());
        let tables = reg.compile(&atlas.indices, atlas.tile_size);
        (reg, tables)
    }

    /// A biome noise source for tests that aren't about biome tinting at
    /// all (every existing test predates this feature, and none of them
    /// place grass) - the seed is arbitrary since nothing here asserts on
    /// its output.
    fn no_tint() -> crate::biome::ClimateMaps {
        crate::biome::ClimateMaps::for_seed(0)
    }

    /// Uniform full sky light everywhere, so tests that aren't about
    /// lighting see the same brightness the pre-lighting mesher produced.
    fn lit_padded() -> PaddedChunk {
        let mut padded = PaddedChunk::empty();
        padded.light.fill(LightCell::OPEN_SKY);
        padded
    }

    #[test]
    fn lone_block_emits_six_faces() {
        let (reg, tables) = tables();
        let mut padded = lit_padded();
        padded.blocks[padded_index(8, 30, 8)] = reg.id("stone");
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));
        assert_eq!(mesh.solid.positions.len(), 6 * 4);
        assert_eq!(mesh.solid.indices.len(), 6 * 6);
        assert!(mesh.water.is_empty());
    }

    #[test]
    fn buried_block_emits_nothing() {
        let (reg, tables) = tables();
        let stone = reg.id("stone");
        let mut padded = lit_padded();
        padded.blocks.fill(stone);
        // one exposed face at the top only for the interior column we check:
        // actually fully solid volume -> zero faces inside; boundary faces
        // depend on the shell, which is also stone here.
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));
        assert!(mesh.solid.is_empty());
        // poke a hole: the neighbouring block gains exactly one face
        padded.blocks[padded_index(8, 30, 8)] = 0;
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));
        assert_eq!(mesh.solid.positions.len(), 6 * 4); // 6 cavity walls
    }

    #[test]
    fn water_goes_to_translucent_bucket_with_lowered_top() {
        let (reg, tables) = tables();
        let mut padded = lit_padded();
        padded.blocks[padded_index(4, 10, 4)] = reg.id("water");
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));
        assert!(mesh.solid.is_empty());
        assert_eq!(mesh.water.positions.len(), 6 * 4);
        let max_y = mesh.water.positions.iter().map(|p| p[1]).fold(0.0, f32::max);
        assert_eq!(max_y, 10.0 + FLUID_SURFACE);
    }

    #[test]
    fn flowing_water_is_shallower_than_a_source() {
        let (reg, tables) = tables();
        let water = reg.id("water");
        let mut padded = lit_padded();
        padded.blocks[padded_index(4, 10, 4)] = water;
        padded.fluid[padded_index(4, 10, 4)] = 3; // 3 blocks from a source
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));
        let max_y = mesh.water.positions.iter().map(|p| p[1]).fold(0.0, f32::max);
        assert!(max_y < 10.0 + FLUID_SURFACE);
        assert!(max_y > 10.0);
    }

    #[test]
    fn flat_style_keeps_the_original_step_wall_between_levels() {
        let (reg, tables) = tables();
        let water = reg.id("water");
        let mut padded = lit_padded();
        padded.blocks[padded_index(4, 10, 4)] = water;
        padded.blocks[padded_index(5, 10, 4)] = water;
        padded.fluid[padded_index(4, 10, 4)] = 1;
        padded.fluid[padded_index(5, 10, 4)] = 4; // shallower neighbour
        let flat = |p: &PaddedChunk| mesh_chunk_styled(p, &tables, &no_tint(), (0, 0), SurfaceStyle::Flat);
        let mesh = flat(&padded);
        // the boundary between them must render a wall face instead of being
        // fully culled (same-id neighbours at equal height cull completely).
        assert!(!mesh.water.is_empty());

        // sanity: identical levels on both sides fully cull that face.
        padded.fluid[padded_index(5, 10, 4)] = 1;
        assert!(flat(&padded).water.positions.len() < mesh.water.positions.len());
    }

    /// Water at two levels side by side on stone, meshed in `style`; returns
    /// every water vertex.
    fn two_levels(style: SurfaceStyle, (a, b): (u8, u8)) -> Vec<[f32; 3]> {
        let (reg, tables) = tables();
        let (stone, water) = (reg.id("stone"), reg.id("water"));
        let mut padded = lit_padded();
        for x in [4, 5] {
            padded.blocks[padded_index(x, 10, 5)] = stone;
            padded.blocks[padded_index(x, 11, 5)] = water;
        }
        padded.fluid[padded_index(4, 11, 5)] = a;
        padded.fluid[padded_index(5, 11, 5)] = b;
        mesh_chunk_styled(&padded, &tables, &no_tint(), (0, 0), style).water.positions
    }

    #[test]
    fn sloped_water_runs_from_its_own_height_down_to_the_next_cells() {
        // Level 1 (higher) flowing into level 4 (lower), 16-into-13 style.
        let (high, low) = (11.0 + fluid_height(1, 7), 11.0 + fluid_height(4, 7));
        assert!(high > low);
        let verts = two_levels(SurfaceStyle::Sloped, (1, 4));
        let top_at = |x: f32| verts.iter().filter(|p| (p[0] - x).abs() < 1e-6).map(|p| p[1]).fold(0.0, f32::max);
        assert!((top_at(4.0) - high).abs() < 1e-5, "the upstream edge keeps its own height");
        assert!((top_at(5.0) - low).abs() < 1e-5, "the shared edge drops to the lower cell's height");
        assert!((top_at(6.0) - low).abs() < 1e-5, "and the lower cell stays at its own");
        // One continuous skin: nothing pokes above the shared edge's height
        // there, so there's no step wall to see.
        assert!(verts.iter().filter(|p| (p[0] - 5.0).abs() < 1e-6).all(|p| p[1] <= low + 1e-5));
    }

    #[test]
    fn sloped_surfaces_need_no_step_wall_where_flat_ones_do() {
        let sloped = two_levels(SurfaceStyle::Sloped, (1, 4)).len();
        let flat = two_levels(SurfaceStyle::Flat, (1, 4)).len();
        assert!(sloped < flat, "{sloped} vs {flat}: the slope replaces the wall");
    }

    #[test]
    fn corners_take_the_lowest_cell_that_touches_them() {
        let others = [Some(0.5), None, Some(0.8)];
        assert_eq!(blend_corner(SurfaceStyle::Flat, 0.9, others), 0.9, "flat ignores neighbours");
        assert_eq!(blend_corner(SurfaceStyle::Sloped, 0.9, others), 0.5);
        assert_eq!(blend_corner(SurfaceStyle::Sloped, 0.4, others), 0.4, "never raised above its own");
        assert_eq!(blend_corner(SurfaceStyle::Sloped, 0.9, [None; 3]), 0.9, "alone, it's flat");
    }

    #[test]
    fn neighbour_corners_mirror_across_the_face_they_share() {
        assert_eq!(neighbour_corner(0, 1.0, 0.0), (0.0, 0.0));
        assert_eq!(neighbour_corner(1, 0.0, 1.0), (1.0, 1.0));
        assert_eq!(neighbour_corner(4, 1.0, 1.0), (1.0, 0.0));
        assert_eq!(neighbour_corner(5, 0.0, 0.0), (0.0, 1.0));
    }

    #[test]
    fn glass_next_to_water_does_not_z_fight() {
        let (reg, tables) = tables();
        let water = reg.id("water");
        let glass = reg.id("glass");
        let mut padded = lit_padded();
        padded.blocks[padded_index(4, 10, 4)] = water;
        padded.blocks[padded_index(5, 10, 4)] = glass;
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));

        // Neither block culls the other's face at their shared boundary
        // (glass has real cutout holes you're meant to see the water
        // through), so both still render - but at the *exact* same plane
        // that's a textbook z-fight. Water's +x face (touching glass) must
        // land pulled back from x=5, and glass's -x face (touching water)
        // pulled back the other way - not filtering "any vertex near x=5"
        // (the water block's top/bottom/z faces also have corners at x=5
        // as part of their own footprint, correctly unbiased, since they
        // aren't the coincident face at all), but checking for the exact
        // biased coordinate each one's touching face should land on.
        let water_biased_x = 5.0 - COINCIDENT_FACE_BIAS;
        assert!(
            mesh.water.positions.iter().any(|p| (p[0] - water_biased_x).abs() < 1e-6),
            "expected water's face touching glass pulled back to x={water_biased_x}, got {:?}",
            mesh.water.positions.iter().map(|p| p[0]).collect::<Vec<_>>()
        );
        let glass_biased_x = 5.0 + COINCIDENT_FACE_BIAS;
        assert!(
            mesh.solid.positions.iter().any(|p| (p[0] - glass_biased_x).abs() < 1e-6),
            "expected glass's face touching water pulled back to x={glass_biased_x}, got {:?}",
            mesh.solid.positions.iter().map(|p| p[0]).collect::<Vec<_>>()
        );
    }

    #[test]
    fn falling_water_tapers_its_side_walls_to_a_sliver() {
        let (reg, tables) = tables();
        let water = reg.id("water");
        let mut padded = lit_padded();
        // A falling segment fed from a source directly above it, open air on
        // every side and below - the classic mid-air waterfall shaft.
        padded.blocks[padded_index(4, 11, 4)] = water;
        padded.fluid[padded_index(4, 11, 4)] = FLUID_SOURCE;
        padded.blocks[padded_index(4, 10, 4)] = water;
        padded.fluid[padded_index(4, 10, 4)] = FLUID_FALLING;
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));

        let ys: Vec<f32> = mesh.water.positions.iter().map(|p| p[1]).collect();
        let sliver = 10.0 + 1.0 / BASE_TILE_SIZE as f32;
        // The side walls' tapered bottom edge (the one-pixel sliver)...
        assert!(ys.iter().any(|&y| (y - sliver).abs() < 1e-4), "no tapered sliver in {ys:?}");
        // ...the side walls' top edge, still touching the source above...
        assert!(ys.iter().any(|&y| (y - 11.0).abs() < 1e-4), "no full-height top in {ys:?}");
        // ...and the true floor (the bottom face, unaffected by the taper).
        assert!(ys.iter().any(|&y| (y - 10.0).abs() < 1e-4), "no untouched floor in {ys:?}");
    }

    #[test]
    fn a_multi_block_fall_only_tapers_its_last_segment() {
        let (reg, tables) = tables();
        let water = reg.id("water");
        let mut padded = lit_padded();
        // Source -> two falling segments -> open air: the classic multi-
        // block waterfall shaft. Only the last segment (y=10, nothing but
        // air below it) should taper; the internal boundary between the two
        // falling segments (y=11/y=10) must connect with no gap at all.
        padded.blocks[padded_index(4, 12, 4)] = water;
        padded.fluid[padded_index(4, 12, 4)] = FLUID_SOURCE;
        padded.blocks[padded_index(4, 11, 4)] = water;
        padded.fluid[padded_index(4, 11, 4)] = FLUID_FALLING;
        padded.blocks[padded_index(4, 10, 4)] = water;
        padded.fluid[padded_index(4, 10, 4)] = FLUID_FALLING;
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));

        let ys: Vec<f32> = mesh.water.positions.iter().map(|p| p[1]).collect();
        let sliver = 10.0 + 1.0 / BASE_TILE_SIZE as f32;
        // The internal segment (y=11) must NOT show a tapered edge partway
        // up its own height - it should run the full block, connecting flush
        // to y=10's ceiling at exactly y=11.0.
        assert!(!ys.iter().any(|&y| (y - (11.0 + 1.0 / BASE_TILE_SIZE as f32)).abs() < 1e-4),
            "internal segment shows a tapered edge (the gap bug) in {ys:?}");
        assert!(ys.iter().any(|&y| (y - 11.0).abs() < 1e-4),
            "no seam at the internal boundary (y=11.0) in {ys:?}");
        // Only the true last segment (y=10) tapers to the sliver.
        assert!(ys.iter().any(|&y| (y - sliver).abs() < 1e-4),
            "no tapered sliver on the last segment in {ys:?}");
    }

    #[test]
    fn ao_darkens_corner_vertices() {
        let (reg, tables) = tables();
        let stone = reg.id("stone");
        let mut padded = lit_padded();
        padded.blocks[padded_index(8, 30, 8)] = stone;
        padded.blocks[padded_index(9, 31, 8)] = stone; // occluder above the +x neighbour
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));
        // Some top-face vertex of the base block must now be darker than a
        // fully unoccluded one. AO rides on the sky channel here (the scene
        // has full sky light and no block light), same as it rides on every
        // other channel.
        let top_lights: Vec<f32> = mesh
            .solid
            .positions
            .iter()
            .zip(&mesh.solid.colors)
            .filter(|(p, _)| p[1] == 31.0)
            .map(|(_, c)| c[3])
            .collect();
        assert!(!top_lights.is_empty());
        assert!(top_lights.iter().any(|&l| l < 1.0));
        assert!(top_lights.iter().any(|&l| l == 1.0));
    }

    #[test]
    fn sky_light_lands_in_the_vertex_alpha_channel_and_block_light_in_rgb() {
        let (reg, tables) = tables();
        let stone = reg.id("stone");

        // Fully sky-lit, no block light: alpha carries it, rgb sits at the
        // ambient floor.
        let mut padded = lit_padded();
        padded.blocks[padded_index(8, 30, 8)] = stone;
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));
        let top = horizontal_face_color(&mesh, 31.0);
        assert_eq!(top[3], 1.0, "full sky light should reach the alpha channel");
        assert!(
            (top[0] - AMBIENT_LIGHT).abs() < 1e-6,
            "no block light means rgb should be exactly the ambient floor, got {top:?}"
        );

        // The mirror image: full block light, no sky at all.
        let mut padded = PaddedChunk::empty();
        padded.light.fill(LightCell { block: [MAX_LIGHT; 3], sky: [0; 3] });
        padded.blocks[padded_index(8, 30, 8)] = stone;
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));
        let top = horizontal_face_color(&mesh, 31.0);
        assert_eq!(top[3], 0.0, "no sky light");
        assert_eq!(top[0], 1.0, "full block light");
    }

    #[test]
    fn colored_block_light_is_baked_per_channel() {
        let (reg, tables) = tables();
        let stone = reg.id("stone");
        let mut padded = PaddedChunk::empty();
        // A deep-red light: full red, half green, no blue.
        padded.light.fill(LightCell { block: [MAX_LIGHT, MAX_LIGHT / 2, 0], sky: [0; 3] });
        padded.blocks[padded_index(8, 30, 8)] = stone;
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));

        let top = horizontal_face_color(&mesh, 31.0);
        assert_eq!(top[0], 1.0);
        // Not exactly 0.5: `MAX_LIGHT / 2` is integer division on an odd
        // maximum, so the expected value comes from the same arithmetic
        // rather than from a rounded-off constant.
        let half = (MAX_LIGHT / 2) as f32 / MAX_LIGHT as f32;
        assert!((top[1] - half).abs() < 1e-6, "half-strength green, got {top:?}");
        assert!(
            (top[2] - AMBIENT_LIGHT).abs() < 1e-6,
            "an unlit channel falls back to ambient, not to zero, got {top:?}"
        );
    }

    #[test]
    fn a_dark_cell_still_gets_the_ambient_floor_rather_than_pure_black() {
        let (reg, tables) = tables();
        let stone = reg.id("stone");
        let mut padded = PaddedChunk::empty(); // no light at all anywhere
        padded.blocks[padded_index(8, 30, 8)] = stone;
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));

        for c in &mesh.solid.colors {
            assert!(c[0] > 0.0, "nothing should bake to pure black: {c:?}");
            // Still shaded per face, so the floor isn't a flat wash.
            assert!(c[0] <= AMBIENT_LIGHT + 1e-6);
            assert_eq!(c[3], 0.0);
        }
        let top = horizontal_face_color(&mesh, 31.0);
        let bottom = horizontal_face_color(&mesh, 30.0);
        assert!(top[0] > bottom[0], "face shading must survive the ambient floor");
    }

    /// The color of the first vertex of the horizontal quad sitting at height
    /// `y`. Matching whole quads rather than individual vertices matters: a
    /// side face has two of its four corners at the block's top height too,
    #[test]
    fn every_per_vertex_buffer_stays_the_same_length() {
        // Bevy panics at mesh-upload time if a mesh's vertex attributes
        // disagree on how many vertices there are, and this project can't
        // catch that in a test any other way - the failure happens on the
        // render thread with a real GPU, which no test here has. Sky light
        // now spans two attributes filled at two separate `push` sites in
        // the same loop, so a future edit adding a vertex to one and not the
        // other is a live hazard rather than a hypothetical one.
        let (reg, tables) = tables();
        let mut padded = PaddedChunk::empty();
        padded.light.fill(LightCell::OPEN_SKY);
        // A scene with both buckets populated: stone for `solid`, water for
        // the translucent pass.
        padded.blocks[padded_index(4, 30, 4)] = reg.id("stone");
        padded.blocks[padded_index(8, 30, 8)] = reg.id("water");
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));

        for (name, bucket) in [("solid", &mesh.solid), ("water", &mesh.water)] {
            let n = bucket.positions.len();
            assert!(n > 0, "{name} bucket should have geometry to check");
            assert_eq!(bucket.uvs.len(), n, "{name}: uvs");
            assert_eq!(bucket.colors.len(), n, "{name}: colors");
            assert_eq!(bucket.sky_gb.len(), n, "{name}: sky_gb");
        }
    }

    /// so a per-vertex search finds a *side* face (shade 0.6) when it meant
    /// to find the top one (shade 1.0).
    fn horizontal_face_color(mesh: &ChunkMeshData, y: f32) -> [f32; 4] {
        mesh.solid
            .positions
            .chunks_exact(4)
            .zip(mesh.solid.colors.chunks_exact(4))
            .find(|(quad, _)| quad.iter().all(|p| p[1] == y))
            .map(|(_, colors)| colors[0])
            .expect("no horizontal face at that height")
    }

    /// The tint of the first vertex of the horizontal quad sitting at
    /// height `y` - same matching approach as `horizontal_face_color`.
    fn horizontal_face_tint(mesh: &ChunkMeshData, y: f32) -> [f32; 3] {
        mesh.solid
            .positions
            .chunks_exact(4)
            .zip(mesh.solid.tint.chunks_exact(4))
            .find(|(quad, _)| quad.iter().all(|p| p[1] == y))
            .map(|(_, tint)| tint[0])
            .expect("no horizontal face at that height")
    }

    /// Every quad in `mesh.solid` that's a vertical (constant-`x`) face,
    /// as `(shared x, first-vertex tint)` pairs - for isolating one of the
    /// east/west faces' base-vs-overlay quad pair by their tint, the way
    /// `horizontal_face_tint` isolates a horizontal one by height.
    fn constant_x_quads(mesh: &ChunkMeshData) -> Vec<(f32, [f32; 3])> {
        mesh.solid
            .positions
            .chunks_exact(4)
            .zip(mesh.solid.tint.chunks_exact(4))
            .filter(|(quad, _)| quad.iter().all(|p| p[0] == quad[0][0]))
            .map(|(quad, tint)| (quad[0][0], tint[0]))
            .collect()
    }

    #[test]
    fn grass_top_is_tinted_directly_and_its_dirt_bottom_is_not() {
        let (reg, tables) = tables();
        let mut padded = lit_padded();
        padded.blocks[padded_index(8, 30, 8)] = reg.id("grass");
        // A real biome noise source: `grass_tint`'s output is a convex
        // combination of DRY/LUSH/COOL, none of which come anywhere near
        // [1,1,1] (max channel 0.70), so any real column's tint is
        // provably distinguishable from the untinted no-op regardless of
        // which seed/column this happens to land on.
        let noise = crate::biome::ClimateMaps::for_seed(42);
        let mesh = mesh_chunk(&padded, &tables, &noise, (0, 0));

        assert_ne!(horizontal_face_tint(&mesh, 31.0), [1.0, 1.0, 1.0]); // top
        assert_eq!(horizontal_face_tint(&mesh, 30.0), [1.0, 1.0, 1.0]); // bottom (dirt.png)
    }

    #[test]
    fn grass_sides_get_an_untinted_dirt_base_plus_a_tinted_overlay_decal() {
        let (reg, tables) = tables();
        let mut padded = lit_padded();
        padded.blocks[padded_index(8, 30, 8)] = reg.id("grass");
        let noise = crate::biome::ClimateMaps::for_seed(42);
        let mesh = mesh_chunk(&padded, &tables, &noise, (0, 0));

        // Every side face (4 of them on an isolated block) should now come
        // in pairs: one untinted base quad (dirt.png) and one tinted
        // overlay decal (grass_side.png) - not one directly-tinted quad
        // like the top face.
        let mut untinted = 0;
        let mut tinted = 0;
        for (quad, tints) in mesh.solid.positions.chunks_exact(4).zip(mesh.solid.tint.chunks_exact(4)) {
            if quad.iter().any(|p| p[1] != quad[0][1]) {
                if tints[0] == [1.0, 1.0, 1.0] {
                    untinted += 1;
                } else {
                    tinted += 1;
                }
            }
        }
        assert_eq!(untinted, 4, "one untinted dirt base per side face");
        assert_eq!(tinted, 4, "one tinted overlay decal per side face");
    }

    #[test]
    fn the_overlay_decal_sits_nudged_outward_from_its_untinted_base() {
        let (reg, tables) = tables();
        let mut padded = lit_padded();
        padded.blocks[padded_index(8, 30, 8)] = reg.id("grass");
        let noise = crate::biome::ClimateMaps::for_seed(42);
        let mesh = mesh_chunk(&padded, &tables, &noise, (0, 0));

        // The +x (east) face of an isolated block (only air neighbours, so
        // no COINCIDENT_FACE_BIAS is in play) sits at the true block
        // boundary x = 9.0 - the untinted base quad should land exactly
        // there, and the tinted overlay decal exactly OVERLAY_DECAL_BIAS
        // further out, matching `OVERLAY_DECAL_BIAS`'s own doc comment.
        let near_nine = |x: f32| (x - 9.0).abs() < 0.01;
        let quads = constant_x_quads(&mesh);
        let base_x = quads
            .iter()
            .find(|(x, t)| near_nine(*x) && *t == [1.0, 1.0, 1.0])
            .map(|(x, _)| *x)
            .expect("untinted base quad on the +x face");
        let overlay_x = quads
            .iter()
            .find(|(x, t)| near_nine(*x) && *t != [1.0, 1.0, 1.0])
            .map(|(x, _)| *x)
            .expect("tinted overlay quad on the +x face");
        assert_eq!(base_x, 9.0);
        assert!(
            (overlay_x - (9.0 + OVERLAY_DECAL_BIAS)).abs() < 1e-6,
            "overlay should sit exactly OVERLAY_DECAL_BIAS outside the base: got {overlay_x}"
        );
    }

    #[test]
    fn a_block_with_no_tinted_faces_never_gets_a_real_tint() {
        let (reg, tables) = tables();
        let mut padded = lit_padded();
        padded.blocks[padded_index(8, 30, 8)] = reg.id("stone");
        let noise = crate::biome::ClimateMaps::for_seed(42);
        let mesh = mesh_chunk(&padded, &tables, &noise, (0, 0));
        assert!(mesh.solid.tint.iter().all(|&t| t == [1.0, 1.0, 1.0]));
    }

    #[test]
    fn rotated_tile_moves_the_cap_texture_to_the_axis_faces() {
        let (reg, tables) = tables();
        let log = reg.id("log");
        let base = log as usize * 6;
        let (top, bottom, side) = (tables.tiles[base + 2], tables.tiles[base + 3], tables.tiles[base]);

        // Unrotated (axis Y, the default): identical to the plain lookup -
        // top/bottom faces show the cap, the four sides show bark.
        for f in 0..6 {
            let expected = if f == 2 { top } else if f == 3 { bottom } else { side };
            assert_eq!(rotated_tile(&tables, log, AXIS_Y, f), expected, "face {f}");
        }

        // Axis X (placed against a side face, lying east-west): the cap
        // moves to the +x/-x faces, and the *original* top/bottom faces
        // (now the long sides of the log) show bark instead.
        assert_eq!(rotated_tile(&tables, log, AXIS_X, 0), top);
        assert_eq!(rotated_tile(&tables, log, AXIS_X, 1), bottom);
        assert_eq!(rotated_tile(&tables, log, AXIS_X, 2), side);
        assert_eq!(rotated_tile(&tables, log, AXIS_X, 3), side);
        assert_eq!(rotated_tile(&tables, log, AXIS_X, 4), side);
        assert_eq!(rotated_tile(&tables, log, AXIS_X, 5), side);

        // Axis Z: same idea, cap on the +z/-z faces instead.
        assert_eq!(rotated_tile(&tables, log, AXIS_Z, 4), top);
        assert_eq!(rotated_tile(&tables, log, AXIS_Z, 5), bottom);
        assert_eq!(rotated_tile(&tables, log, AXIS_Z, 0), side);
    }

    #[test]
    fn meshes_a_real_terrain_chunk() {
        let (reg, tables) = tables();
        let gen = crate::terrain::TerrainGenerator::new(1337, &reg);
        // build padded from 3x3 generated chunks
        let mut padded = PaddedChunk::empty();
        for ncz in -1..=1i32 {
            for ncx in -1..=1i32 {
                let chunk = gen.generate(ncx, ncz);
                for lz in 0..CS {
                    for lx in 0..CS {
                        let px = ncx * CHUNK_SIZE + lx as i32;
                        let pz = ncz * CHUNK_SIZE + lz as i32;
                        if !(-1..=CHUNK_SIZE).contains(&px) || !(-1..=CHUNK_SIZE).contains(&pz) {
                            continue;
                        }
                        for y in 0..H {
                            let dst = padded_index(px, y as i32, pz);
                            let src = block_index(lx, y, lz);
                            padded.blocks[dst] = chunk.blocks[src];
                            padded.fluid[dst] = chunk.fluid[src];
                            padded.light[dst] = chunk.light[src];
                        }
                    }
                }
            }
        }
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));
        assert!(mesh.solid.positions.len() > 1000);
        assert_eq!(mesh.solid.positions.len() % 4, 0);
        assert_eq!(mesh.solid.indices.len() / 6, mesh.solid.positions.len() / 4);
        assert_eq!(mesh.solid.uvs.len(), mesh.solid.positions.len());
        assert_eq!(mesh.solid.colors.len(), mesh.solid.positions.len());
        // all indices in range
        let n = mesh.solid.positions.len() as u32;
        assert!(mesh.solid.indices.iter().all(|&i| i < n));
    }

    #[test]
    fn a_model_block_draws_nothing_but_does_not_hide_its_neighbours() {
        let (reg, tables) = tables();
        let (dummy, stone) = (reg.id("training_dummy"), reg.id("stone"));
        let mut padded = lit_padded();
        padded.blocks[padded_index(4, 10, 4)] = dummy;
        let alone = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));
        assert!(alone.solid.positions.is_empty() && alone.water.positions.is_empty(), "the model is drawn elsewhere");

        // A stone block beside it still shows the face that touches the dummy.
        padded.blocks[padded_index(5, 10, 4)] = stone;
        let beside = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));
        assert_eq!(beside.solid.positions.len(), 6 * 4, "all six faces of the stone, including the one against the dummy");
    }

    /// The corners of a plant's pictures, for the plant at (5, 11, 5) on stone.
    fn plant_mesh(name: &str) -> (Vec<[f32; 3]>, Vec<[f32; 2]>, usize) {
        let (reg, tables) = tables();
        let mut padded = lit_padded();
        padded.blocks[padded_index(5, 10, 5)] = reg.id("stone");
        padded.blocks[padded_index(5, 11, 5)] = reg.id(name);
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));
        let n = mesh.solid.positions.len();
        (mesh.solid.positions[24..].to_vec(), mesh.solid.uvs[24..].to_vec(), n)
    }

    #[test]
    fn a_plant_is_two_pictures_crossed_in_an_x_as_tall_as_it_says() {
        for (name, height) in [("grass_short", 0.5f32), ("grass_plain", 1.0), ("grass_medium_top", 0.5), ("grass_large_top", 1.0)] {
            let (pos, _, n) = plant_mesh(name);
            assert_eq!(n, 24 + 8, "{name}: the stone's six faces and the plant's two quads");
            assert!(pos.iter().all(|p| p[1] == 11.0 || (p[1] - (11.0 + height)).abs() < 1e-6), "{name} stands {height} tall");
            assert_eq!(pos.iter().filter(|p| p[1] != 11.0).count(), 4);
            // One picture along each diagonal of the cell: the two corner
            // pairs (lo,lo)-(hi,hi) and (hi,lo)-(lo,hi).
            let (lo, hi) = (5.0 + PLANT_INSET, 6.0 - PLANT_INSET);
            let at = |x: f32, z: f32| pos.iter().any(|p| (p[0] - x).abs() < 1e-6 && (p[2] - z).abs() < 1e-6);
            assert!(at(lo, lo) && at(hi, hi) && at(hi, lo) && at(lo, hi), "{name}: both diagonals");
        }
    }

    #[test]
    fn a_half_height_plant_shows_the_bottom_half_of_its_tile_so_pixels_stay_square() {
        let (_, tables) = tables();
        let (_, uvs_full, _) = plant_mesh("grass_plain");
        let (_, uvs_half, _) = plant_mesh("grass_short");
        let span = |uvs: &[[f32; 2]]| {
            let (lo, hi) = uvs.iter().fold((f32::MAX, f32::MIN), |(l, h), uv| (l.min(uv[1]), h.max(uv[1])));
            hi - lo
        };
        let (full, half) = (span(&uvs_full), span(&uvs_half));
        assert!((full - tables.uv_span).abs() < 1e-6, "a block-tall plant uses the whole tile");
        assert!((half - tables.uv_span * 0.5).abs() < 1e-6, "a half-block one uses half of it");
    }

    #[test]
    fn a_plant_hides_nothing_next_to_it() {
        let (reg, tables) = tables();
        let mut padded = lit_padded();
        padded.blocks[padded_index(5, 11, 5)] = reg.id("grass_plain");
        padded.blocks[padded_index(6, 11, 5)] = reg.id("stone");
        let mesh = mesh_chunk(&padded, &tables, &no_tint(), (0, 0));
        // The stone keeps all six faces, the one beside the plant included.
        assert_eq!(mesh.solid.positions.len(), 6 * 4 + 8);
    }
}
