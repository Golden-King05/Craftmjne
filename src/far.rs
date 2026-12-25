//! Far terrain: simplified land drawn beyond the render distance.
//!
//! Tiles of [`TILE`] blocks are sampled straight from the terrain generator
//! (`TerrainGenerator::far_samples`), block for block just past the real chunks and coarser
//! the farther they are, and meshed as stepped columns on background threads. They wear the
//! blocks' textures, which fade to each texture's average colour with distance, so there is
//! no line where detail stops. Nothing about them is simulated, saved or solid. A small
//! texture records which chunks are really drawn, and `lod.wgsl` hides the far terrain
//! there, so it fills in wherever a chunk isn't ready.
//!
//! Not shown yet: what players have built or dug, and lights.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use bevy::asset::{embedded_asset, RenderAssetUsages};
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_resource::{AsBindGroup, Extent3d, ShaderRef, ShaderType, TextureDimension, TextureFormat};
use bevy::tasks::futures_lite::future;
use bevy::tasks::{block_on, AsyncComputeTaskPool, Task};

use crate::atlas::AtlasData;
use crate::biome::{grass_tint, ClimateMaps};
use crate::blocks::{BlockId, BlockRegistry, BlockTables, Tables};
use crate::config::{WorldSettings, ATLAS_TILES, CHUNK_SIZE};
use crate::player::Player;
use crate::render::{AtlasImage, ChunkMaterial, ChunkMaterials};
use crate::shaders::{tint_at, Part};
use crate::snapshot::ChunkStore;
use crate::state::AppState;
use crate::terrain::{FarSample, FarTreeAt, TerrainGenerator};
use crate::world::{Atlas, ChunkMap, ChunkSnapshots, WorldClimate, WorldGen};

/// A far tile's width in blocks.
pub const TILE: i32 = 128;
/// The settings' choices, in chunks; 0 is off.
pub const CHOICES: [i32; 4] = [0, 32, 64, 128];
pub const DEFAULT_CHUNKS: i32 = 32;
/// The coverage texture's width in chunks (`lod.wgsl` wraps by this).
const COVERAGE: i32 = 64;
/// Tiles being built at once, so the chunks around you come first.
const MAX_TASKS: usize = 2;
/// How far the sides along a seam reach down: where real chunks can meet the far land (every
/// chunk edge of the full-detail tiles), and where tiles of different detail meet.
const SKIRT: f32 = 12.0;

/// How far the far terrain reaches, in chunks.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug)]
pub struct FarDistance(pub i32);

impl Default for FarDistance {
    fn default() -> Self {
        Self(DEFAULT_CHUNKS)
    }
}

/// The next choice up or down from `chunks`.
pub fn step(chunks: i32, by: i32) -> i32 {
    let at = CHOICES.iter().position(|&c| c >= chunks).unwrap_or(CHOICES.len() - 1) as i32;
    CHOICES[(at + by).clamp(0, CHOICES.len() as i32 - 1) as usize]
}

/// How far the view reaches in blocks: the render distance, or the far terrain if that's more.
/// Fog, the sky and the camera are sized from this.
pub fn view_blocks(render_chunks: i32, far: Option<&FarDistance>) -> f32 {
    (render_chunks.max(far.map_or(0, |f| f.0)) * CHUNK_SIZE) as f32
}

/// Blocks per sample for a tile whose nearest point is `beyond` blocks past the real chunks.
fn stride_for(beyond: f32) -> i32 {
    match beyond as i32 {
        ..160 => 1,
        160..448 => 2,
        448..960 => 4,
        960..1728 => 8,
        _ => 16,
    }
}

/// The tiles within `radius` blocks of `(x, z)`, with each one's stride, nearest first.
fn wanted(x: f32, z: f32, radius: f32, near: f32) -> Vec<((i32, i32), i32)> {
    let tile = TILE as f32;
    let (cx, cz) = ((x / tile).floor() as i32, (z / tile).floor() as i32);
    let reach = (radius / tile).ceil() as i32 + 1;
    let mut out = Vec::new();
    for tz in cz - reach..=cz + reach {
        for tx in cx - reach..=cx + reach {
            let nearest = |p: f32, t: i32| p - p.clamp(t as f32 * tile, (t + 1) as f32 * tile);
            let distance = nearest(x, tx).hypot(nearest(z, tz));
            if distance <= radius {
                out.push((distance, (tx, tz), stride_for((distance - near).max(0.0))));
            }
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|(_, tile, stride)| (tile, stride)).collect()
}

fn linear(v: u8) -> f32 {
    let v = v as f32 / 255.0;
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn srgb(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let s = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0).round() as u8
}

/// One texel per atlas tile: the average colour of its solid pixels, and in alpha the share of
/// pixels that are solid. What far faces fade to, and how much of a side the grass fringe
/// covers.
fn averages(atlas: &AtlasData) -> Vec<u8> {
    let size = atlas.tile_size;
    let mut out = Vec::with_capacity(ATLAS_TILES * ATLAS_TILES * 4);
    for tile in 0..ATLAS_TILES * ATLAS_TILES {
        let (tx, ty) = (tile % ATLAS_TILES, tile / ATLAS_TILES);
        let (mut sum, mut count) = ([0.0f32; 3], 0.0f32);
        for y in 0..size {
            for x in 0..size {
                let i = ((ty * size + y) * atlas.atlas_px() + tx * size + x) * 4;
                let pixel = &atlas.pixels[i..i + 4];
                if pixel[3] < 128 {
                    continue;
                }
                for c in 0..3 {
                    sum[c] += linear(pixel[c]);
                }
                count += 1.0;
            }
        }
        out.extend(sum.map(|v| srgb(v / count.max(1.0))));
        out.push((count / (size * size) as f32 * 255.0).round() as u8);
    }
    out
}

/// What one face is painted with: a texture, an optional overlay on it (a grass block's side
/// fringe), and the biome's tint - on the overlay if there is one, else on the texture.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Face {
    tile: u16,
    overlay: Option<u16>,
    tint: [f32; 3],
}

/// A square's faces: its top, then its sides from the top down - the block itself, the soil
/// under it, and the rock under that.
#[derive(Clone, Copy)]
struct Paint {
    top: Face,
    side: Face,
    soil: Face,
    rock: Face,
}

/// How deep the soil under the top block goes.
const SOIL: f32 = 3.0;

/// A tile's vertices, relative to its corner.
#[derive(Default)]
struct TileMesh {
    positions: Vec<[f32; 3]>,
    /// The tint, and in alpha the face's shade.
    colors: Vec<[f32; 4]>,
    /// The middle of the owning square, in world blocks (what `lod.wgsl` tests coverage by).
    centres: Vec<[f32; 2]>,
    /// The atlas tile, and the overlay's or -1.
    tiles: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

impl TileMesh {
    /// Corners in order: two along one edge, then the two across. `tints` is for the first
    /// and second end.
    fn quad(&mut self, corners: [[f32; 3]; 4], face: Face, tints: [[f32; 3]; 2], shade: f32, centre: [f32; 2]) {
        let at = self.positions.len() as u32;
        self.positions.extend(corners);
        for end in [0, 1, 0, 1] {
            let [r, g, b] = tints[end];
            self.colors.push([r, g, b, shade]);
        }
        self.centres.extend([centre; 4]);
        let tile = [face.tile as f32, face.overlay.map_or(-1.0, f32::from)];
        self.tiles.extend([tile; 4]);
        self.indices.extend([at, at + 1, at + 2, at + 2, at + 1, at + 3]);
    }

    /// A box without a bottom, one face for the top and one for the four sides.
    fn block(&mut self, min: [f32; 3], max: [f32; 3], top: Face, side: Face, shade: &impl Fn(f32) -> f32, centre: [f32; 2]) {
        let ([x0, y0, z0], [x1, y1, z1]) = (min, max);
        self.quad([[x0, y1, z1], [x1, y1, z1], [x0, y1, z0], [x1, y1, z0]], top, [top.tint; 2], 1.0, centre);
        for (a, b, light) in [
            ((x1, z1), (x1, z0), 0.6),
            ((x0, z0), (x0, z1), 0.6),
            ((x0, z1), (x1, z1), 0.8),
            ((x1, z0), (x0, z0), 0.8),
        ] {
            let corners = [[a.0, y0, a.1], [b.0, y0, b.1], [a.0, y1, a.1], [b.0, y1, b.1]];
            self.quad(corners, side, [side.tint; 2], shade(light), centre);
        }
    }
}

/// Stepped columns from `samples` (a grid with one ring round it). `paint` gives a square's
/// faces. Level tops in a row are one quad, up to the chunk's edge.
fn build_mesh(
    samples: &[FarSample],
    origin: (i32, i32),
    stride: i32,
    cells: i32,
    side_shadow: f32,
    paint: impl Fn(&FarSample, i32, i32) -> Paint,
) -> TileMesh {
    let mut mesh = TileMesh::default();
    let row = cells + 2;
    let at = |x: i32, z: i32| &samples[((x + 1) + row * (z + 1)) as usize];
    let shade = |f: f32| (1.0 - (1.0 - f) * side_shadow).clamp(0.0, 1.0);
    let s = stride as f32;
    let middle = |x: i32, z: i32| [(origin.0 + x * stride) as f32 + s / 2.0, (origin.1 + z * stride) as f32 + s / 2.0];
    for z in 0..cells {
        // A top quad still growing: (first square, its paint, the last square's tint).
        let mut run: Option<(i32, Paint, [f32; 3])> = None;
        for x in 0..cells {
            let here = at(x, z);
            let (x0, z0) = (x as f32 * s, z as f32 * s);
            let (x1, z1) = (x0 + s, z0 + s);
            let centre = middle(x, z);
            let paint = paint(here, centre[0] as i32, centre[1] as i32);
            let y = here.top;

            let (start, first, _) = *run.get_or_insert((x, paint, paint.top.tint));
            run = Some((start, first, paint.top.tint));
            let next = at(x + 1, z);
            let ends = x + 1 == cells
                || (origin.0 + (x + 1) * stride).rem_euclid(CHUNK_SIZE) == 0
                || next.top != y
                || next.block != here.block;
            if ends {
                let (from, last) = (start as f32 * s, paint.top.tint);
                let corners = [[from, y, z1], [x1, y, z1], [from, y, z0], [x1, y, z0]];
                mesh.quad(corners, first.top, [first.top.tint, last], 1.0, middle(start, z));
                run = None;
            }

            // (neighbour, the edge's two ends, shade, whether the edge is a seam)
            let world = (origin.0 + x * stride, origin.1 + z * stride);
            let chunk_edge = |at: i32| stride == 1 && at.rem_euclid(CHUNK_SIZE) == 0;
            let edges = [
                ((x + 1, z), (x1, z1), (x1, z0), 0.6, x + 1 == cells || chunk_edge(world.0 + stride)),
                ((x - 1, z), (x0, z0), (x0, z1), 0.6, x == 0 || chunk_edge(world.0)),
                ((x, z + 1), (x0, z1), (x1, z1), 0.8, z + 1 == cells || chunk_edge(world.1 + stride)),
                ((x, z - 1), (x1, z0), (x0, z0), 0.8, z == 0 || chunk_edge(world.1)),
            ];
            for ((nx, nz), a, b, light, seam) in edges {
                let low = at(nx, nz).top.min(y);
                let mut band = |above: f32, below: f32, face: Face| {
                    if below < above {
                        let corners = [[a.0, below, a.1], [b.0, below, b.1], [a.0, above, a.1], [b.0, above, b.1]];
                        mesh.quad(corners, face, [face.tint; 2], shade(light), centre);
                    }
                };
                // What shows of the step: the block, the soil under it, then rock.
                let soil = if paint.soil == paint.rock { f32::MIN } else { y - 1.0 - SOIL };
                band(y, (y - 1.0).max(low), paint.side);
                band(y - 1.0, soil.max(low), paint.soil);
                band(soil, low, paint.rock);
                // Below that a seam needs only one plain sheet.
                if seam {
                    band(low, low - SKIRT, if low < y { paint.rock } else { paint.side });
                }
            }
        }
    }
    mesh
}

/// The trees close by, in the shape `generate` draws them: a trunk, two wide layers of
/// leaves and two narrow ones.
fn add_trees(mesh: &mut TileMesh, trees: &[FarTreeAt], origin: (i32, i32), side_shadow: f32, log: (Face, Face), leaves: Face) {
    let shade = |f: f32| (1.0 - (1.0 - f) * side_shadow).clamp(0.0, 1.0);
    for tree in trees {
        let (x, z) = ((tree.x - origin.0) as f32, (tree.z - origin.1) as f32);
        let base = (tree.ground + 1) as f32;
        let crown = (tree.ground + tree.trunk) as f32;
        let centre = [tree.x as f32 + 0.5, tree.z as f32 + 0.5];
        let mut block = |out: f32, from: f32, to: f32, top: Face, side: Face| {
            mesh.block([x - out, from, z - out], [x + 1.0 + out, to, z + 1.0 + out], top, side, &shade, centre);
        };
        block(0.0, base, crown - 2.0, log.0, log.1);
        block(2.0, crown - 2.0, crown, leaves, leaves);
        block(1.0, crown, crown + 2.0, leaves, leaves);
    }
}

/// The blocks the far view paints with, besides each square's own.
#[derive(Clone, Copy)]
struct Ids {
    grass: BlockId,
    dirt: BlockId,
    sand: BlockId,
    stone: BlockId,
    snow: BlockId,
    mud: BlockId,
    salt: BlockId,
    log: BlockId,
    leaves: BlockId,
}

impl Ids {
    fn new(registry: &BlockRegistry) -> Self {
        let id = |name| registry.id(name);
        Ids {
            grass: id("grass"),
            dirt: id("dirt"),
            sand: id("sand"),
            stone: id("stone"),
            snow: id("snow"),
            mud: id("mud"),
            salt: id("salt"),
            log: id("log"),
            leaves: id("leaves"),
        }
    }

    /// What lies under a square's top block, and under that.
    fn under(&self, top: BlockId) -> (BlockId, BlockId) {
        if [self.grass, self.snow, self.mud].contains(&top) {
            (self.dirt, self.stone)
        } else if top == self.salt || top == self.sand {
            (self.sand, self.stone)
        } else {
            (top, top)
        }
    }
}

/// Everything a background build needs.
struct Inputs {
    gen: Arc<TerrainGenerator>,
    snapshots: Arc<ChunkStore>,
    climate: Arc<ClimateMaps>,
    tables: Arc<Tables>,
    ids: Ids,
}

/// Face `f` of block `id` as it looks at world column `(wx, wz)`.
fn face(tables: &Tables, climate: &ClimateMaps, id: BlockId, f: usize, wx: i32, wz: i32) -> Face {
    let at = id as usize * 6 + f;
    let overlay = tables.has_overlay[at].then(|| tables.overlay_tile[at]);
    let biome = (tables.tinted[at] || overlay.is_some()).then(|| grass_tint(climate, wx, wz));
    let part = if overlay.is_some() { Part::Overlay } else { Part::of_face(f) };
    Face { tile: tables.tiles[at], overlay, tint: tint_at(tables, climate, id, part, wx, wz, biome) }
}

fn build_tile(inputs: Inputs, tile: (i32, i32), stride: i32) -> TileMesh {
    let Inputs { gen, snapshots, climate, tables, ids } = inputs;
    let origin = (tile.0 * TILE, tile.1 * TILE);
    let cells = TILE / stride;
    // Ground an older generator saved, read once per chunk.
    let old = std::cell::RefCell::new(HashMap::new());
    let saved = |wx: i32, wz: i32| {
        let chunk = (wx.div_euclid(CHUNK_SIZE), wz.div_euclid(CHUNK_SIZE));
        let column = (wx.rem_euclid(CHUNK_SIZE) + CHUNK_SIZE * wz.rem_euclid(CHUNK_SIZE)) as usize;
        old.borrow_mut()
            .entry(chunk)
            .or_insert_with(|| snapshots.old_columns(&gen, chunk.0, chunk.1))
            .as_ref()
            .and_then(|columns| columns.get(column).copied())
    };
    let land = gen.far_samples(origin.0, origin.1, stride, cells, saved);
    let side_shadow = tables.look.side_shadow;
    let at = |id, f, wx, wz| face(&tables, &climate, id, f, wx, wz);
    let mut mesh = build_mesh(&land.samples, origin, stride, cells, side_shadow, |sample, wx, wz| {
        let (soil, rock) = ids.under(sample.block);
        Paint {
            top: at(sample.block, 2, wx, wz),
            side: at(sample.block, 0, wx, wz),
            soil: at(soil, 0, wx, wz),
            rock: at(rock, 0, wx, wz),
        }
    });
    if let Some(first) = land.trees.first() {
        // One tint for the tile's trees: it barely changes across it.
        let (wx, wz) = (first.x, first.z);
        let log = (at(ids.log, 2, wx, wz), at(ids.log, 0, wx, wz));
        add_trees(&mut mesh, &land.trees, origin, side_shadow, log, at(ids.leaves, 0, wx, wz));
    }
    mesh
}

#[derive(Clone, ShaderType, Default)]
#[allow(dead_code)]
struct FarParams {
    fog_color: LinearRgba,
    sky_light: LinearRgba,
    filter_color: LinearRgba,
    grade: Vec4,
    fog: Vec4,
    /// Pixels per atlas tile, tiles per atlas row, and the distances textures start and
    /// finish fading to flat colour.
    detail: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct FarMaterial {
    #[uniform(0)]
    params: FarParams,
    #[texture(1)]
    coverage: Handle<Image>,
    #[texture(2)]
    atlas: Handle<Image>,
    #[texture(3)]
    averages: Handle<Image>,
}

impl Material for FarMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://craftmjne/lod.wgsl".into()
    }

    fn specialize(
        _pipeline: &bevy::pbr::MaterialPipeline<Self>,
        descriptor: &mut bevy::render::render_resource::RenderPipelineDescriptor,
        _layout: &bevy::render::mesh::MeshVertexBufferLayoutRef,
        _key: bevy::pbr::MaterialPipelineKey<Self>,
    ) -> Result<(), bevy::render::render_resource::SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

#[derive(Component)]
pub struct FarTile;

#[derive(Default)]
struct Tile {
    entity: Option<Entity>,
    /// What the mesh showing (or being built) was made for.
    stride: i32,
    version: u32,
    task: Option<Task<TileMesh>>,
}

/// The far tiles in the current world.
#[derive(Resource, Default)]
pub struct FarTiles {
    tiles: HashMap<(i32, i32), Tile>,
    /// The tables the faces came from.
    tables: Option<Arc<Tables>>,
    /// Bumped when the faces change, so every tile is rebuilt.
    version: u32,
}

#[derive(Resource)]
struct FarHandles {
    material: Handle<FarMaterial>,
    coverage: Handle<Image>,
    averages: Handle<Image>,
}

fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>, mut materials: ResMut<Assets<FarMaterial>>) {
    let size = Extent3d { width: COVERAGE as u32, height: COVERAGE as u32, depth_or_array_layers: 1 };
    let image = Image::new_fill(size, TextureDimension::D2, &[0], TextureFormat::R8Unorm, RenderAssetUsages::default());
    let coverage = images.add(image);
    let size = Extent3d { width: ATLAS_TILES as u32, height: ATLAS_TILES as u32, depth_or_array_layers: 1 };
    let image = Image::new_fill(size, TextureDimension::D2, &[0; 4], TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default());
    let averages = images.add(image);
    let material = materials.add(FarMaterial {
        params: FarParams::default(),
        coverage: coverage.clone(),
        atlas: Handle::default(),
        averages: averages.clone(),
    });
    commands.insert_resource(FarHandles { material, coverage, averages });
}

/// Starts, finishes and drops tiles as the player moves or the settings change.
#[allow(clippy::too_many_arguments)]
fn stream_far(
    mut commands: Commands,
    mut far: ResMut<FarTiles>,
    distance: Res<FarDistance>,
    settings: Res<WorldSettings>,
    handles: Res<FarHandles>,
    gen: Option<Res<WorldGen>>,
    snapshots: Option<Res<ChunkSnapshots>>,
    climate: Option<Res<WorldClimate>>,
    tables: Option<Res<BlockTables>>,
    registry: Option<Res<BlockRegistry>>,
    mut meshes: ResMut<Assets<Mesh>>,
    players: Query<&Player>,
) {
    let (Some(gen), Some(snapshots), Some(climate), Some(tables), Some(registry)) = (gen, snapshots, climate, tables, registry)
    else {
        return;
    };
    let Ok(player) = players.single() else { return };
    let changed = far.tables.as_ref().is_none_or(|old| {
        !Arc::ptr_eq(old, &tables.0) && (old.shaders != tables.0.shaders || old.tiles != tables.0.tiles || old.look.side_shadow != tables.0.look.side_shadow)
    });
    if changed {
        far.version += 1;
    }
    if changed || far.tables.as_ref().is_some_and(|old| !Arc::ptr_eq(old, &tables.0)) {
        far.tables = Some(tables.0.clone());
    }
    let radius = if distance.0 > settings.render_distance { (distance.0 * CHUNK_SIZE) as f32 } else { 0.0 };
    let near = (settings.render_distance * CHUNK_SIZE) as f32;
    let list = if radius > 0.0 { wanted(player.pos.x, player.pos.z, radius, near) } else { Vec::new() };
    let keep: HashSet<(i32, i32)> = list.iter().map(|&(tile, _)| tile).collect();
    far.tiles.retain(|tile, t| {
        let stay = keep.contains(tile);
        if let (false, Some(entity)) = (stay, t.entity) {
            commands.entity(entity).despawn();
        }
        stay
    });

    // Take in what's finished.
    for (&(tx, tz), tile) in far.tiles.iter_mut() {
        let Some(done) = tile.task.as_mut().and_then(|task| block_on(future::poll_once(task))) else { continue };
        tile.task = None;
        let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD);
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, done.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, done.colors);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, done.centres);
        mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, done.tiles);
        mesh.insert_indices(Indices::U32(done.indices));
        let mesh = Mesh3d(meshes.add(mesh));
        match tile.entity {
            Some(entity) => {
                commands.entity(entity).insert(mesh);
            }
            None => {
                let place = Transform::from_xyz((tx * TILE) as f32, 0.0, (tz * TILE) as f32);
                tile.entity = Some(commands.spawn((FarTile, mesh, MeshMaterial3d(handles.material.clone()), place)).id());
            }
        }
    }

    let mut running = far.tiles.values().filter(|t| t.task.is_some()).count();
    let version = far.version;
    let ids = Ids::new(&registry);
    for (at, stride) in list {
        if running >= MAX_TASKS {
            break;
        }
        let tile = far.tiles.entry(at).or_default();
        if tile.task.is_some() || (tile.stride == stride && tile.version == version) {
            continue;
        }
        let inputs = Inputs {
            gen: gen.0.clone(),
            snapshots: snapshots.0.clone(),
            climate: climate.0.clone(),
            tables: tables.0.clone(),
            ids,
        };
        tile.stride = stride;
        tile.version = version;
        tile.task = Some(AsyncComputeTaskPool::get().spawn(async move { build_tile(inputs, at, stride) }));
        running += 1;
    }
}

/// Which chunks are really drawn, as the coverage texture's bytes.
fn coverage_bytes(map: &ChunkMap) -> Vec<u8> {
    let mut bytes = vec![0u8; (COVERAGE * COVERAGE) as usize];
    for (coord, chunk) in &map.chunks {
        if chunk.meshed {
            let at = coord.x.rem_euclid(COVERAGE) + COVERAGE * coord.y.rem_euclid(COVERAGE);
            bytes[at as usize] = 255;
        }
    }
    bytes
}

/// Keeps the material like the chunks' (sky, fog, grade) and the coverage up to date.
#[allow(clippy::too_many_arguments)]
fn update_material(
    handles: Res<FarHandles>,
    chunk_materials: Option<Res<ChunkMaterials>>,
    chunk_assets: Res<Assets<ChunkMaterial>>,
    mut materials: ResMut<Assets<FarMaterial>>,
    mut images: ResMut<Assets<Image>>,
    map: Res<ChunkMap>,
    players: Query<&Player>,
    (atlas, atlas_image, settings): (Option<Res<Atlas>>, Option<Res<AtlasImage>>, Res<WorldSettings>),
    mut shown: Local<Vec<u8>>,
    mut averaged: Local<Option<AssetId<Image>>>,
) {
    let Some(chunk) = chunk_materials.and_then(|m| chunk_assets.get(&m.solid).map(|m| m.params.clone())) else { return };
    let Ok(player) = players.single() else { return };
    let (Some(atlas), Some(atlas_image)) = (atlas, atlas_image) else { return };
    // The atlas is replaced when packs or mods change.
    if *averaged != Some(atlas_image.0.id()) {
        if let Some(image) = images.get_mut(&handles.averages) {
            image.data = Some(averages(&atlas.0));
            *averaged = Some(atlas_image.0.id());
        }
    }
    let fade_from = (settings.render_distance * CHUNK_SIZE + 32) as f32;
    let here = |v: f32| (v.floor() as i32).div_euclid(CHUNK_SIZE) as f32;
    let bytes = coverage_bytes(&map);
    let redraw = *shown != bytes;
    if redraw {
        if let Some(image) = images.get_mut(&handles.coverage) {
            image.data = Some(bytes.clone());
        }
        *shown = bytes;
    }
    // (Touching the material also makes it pick up a changed texture.)
    if let Some(material) = materials.get_mut(&handles.material) {
        material.params = FarParams {
            fog_color: chunk.fog_color,
            sky_light: chunk.sky_light,
            filter_color: chunk.filter_color,
            grade: chunk.grade,
            fog: Vec4::new(chunk.fog_start, chunk.fog_end, here(player.pos.x), here(player.pos.z)),
            detail: Vec4::new(atlas.0.tile_size as f32, ATLAS_TILES as f32, fade_from, fade_from + 384.0),
        };
        material.atlas = atlas_image.0.clone();
    }
}

/// The camera has to reach as far as the view does.
fn size_camera(settings: Res<WorldSettings>, distance: Res<FarDistance>, mut cameras: Query<&mut Projection, With<Player>>) {
    let want = view_blocks(settings.render_distance, Some(&distance)) * 2.0;
    for mut projection in &mut cameras {
        if matches!(&*projection, Projection::Perspective(p) if p.far != want) {
            if let Projection::Perspective(p) = &mut *projection {
                p.far = want;
            }
        }
    }
}

fn clear(mut commands: Commands, mut far: ResMut<FarTiles>) {
    for tile in far.tiles.values() {
        if let Some(entity) = tile.entity {
            commands.entity(entity).despawn();
        }
    }
    *far = FarTiles::default();
}

pub struct FarPlugin;

impl Plugin for FarPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "lod.wgsl");
        app.add_plugins(MaterialPlugin::<FarMaterial>::default())
            .init_resource::<FarDistance>()
            .init_resource::<FarTiles>()
            .add_systems(Startup, setup)
            .add_systems(Update, (size_camera, stream_far, update_material).run_if(in_state(AppState::InGame)))
            .add_systems(OnExit(AppState::InGame), clear);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearer_tiles_are_finer_and_come_first() {
        let tiles = wanted(64.0, 64.0, 2048.0, 128.0);
        assert_eq!(tiles[0], ((0, 0), 1), "block for block right past the real chunks");
        assert!(tiles.windows(2).all(|w| w[0].1 <= w[1].1), "strides only coarsen going out");
        assert_eq!(tiles.last().unwrap().1, 16);
        assert!(tiles.iter().all(|&(_, stride)| TILE % stride == 0 && CHUNK_SIZE % stride == 0), "squares don't cross chunks");
    }

    #[test]
    fn the_choices_step_and_stop_at_the_ends() {
        assert_eq!((step(32, 1), step(32, -1), step(0, -1), step(128, 1), step(40, 1)), (64, 0, 0, 128, 128));
        assert_eq!(view_blocks(8, Some(&FarDistance(32))), 512.0);
        assert_eq!(view_blocks(8, Some(&FarDistance(0))), 128.0);
        assert_eq!(view_blocks(8, None), 128.0);
    }

    fn paint(sample: &FarSample) -> Paint {
        let face = |tile| Face { tile, overlay: None, tint: [1.0; 3] };
        let block = sample.block * 10;
        Paint { top: face(block), side: face(block + 1), soil: face(block + 2), rock: face(block + 3) }
    }

    #[test]
    fn a_step_shows_its_layers_level_tops_merge_and_a_seam_gets_a_skirt() {
        let flat = FarSample { top: 40.0, block: 1, water: false };
        let mut samples = vec![flat; 6 * 6];
        // Cell (1, 1) stands 8 above its neighbours.
        samples[2 + 6 * 2] = FarSample { top: 48.0, ..flat };
        let mesh = build_mesh(&samples, (0, 0), 2, 4, 1.0, |s, _, _| paint(s));
        let tile = |t: f32| mesh.tiles.chunks(4).filter(|q| q[0][0] == t).count();
        // Tops: rows 0, 2 and 3 are one quad each; row 1 is cut by the raised square.
        assert_eq!(tile(10.0), 3 + 3);
        // The raised square's four sides are each the block, then soil, then rock; the tile's
        // four edges get one sheet per square.
        assert_eq!(tile(11.0), 4 + 16, "the step's sides, and the sheets round level ground");
        assert_eq!(tile(12.0), 4);
        assert_eq!(tile(13.0), 4);
        let low = mesh.positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
        assert_eq!(low, 40.0 - SKIRT);
        assert!(mesh.indices.iter().all(|&i| (i as usize) < mesh.positions.len()));
    }

    #[test]
    fn only_full_detail_tiles_have_seams_along_every_chunk() {
        let flat = FarSample { top: 40.0, block: 1, water: false };
        let skirts = |stride: i32| {
            let cells = 32 / stride;
            let samples = vec![flat; ((cells + 2) * (cells + 2)) as usize];
            let mesh = build_mesh(&samples, (0, 0), stride, cells, 1.0, |s, _, _| paint(s));
            mesh.tiles.chunks(4).filter(|q| q[0][0] == 11.0).count()
        };
        assert_eq!(skirts(1), 32 * 8, "both sides of the line down the middle, both ways, and round the edge");
        assert_eq!(skirts(2), 16 * 4, "round the edge only");
    }

    #[test]
    fn a_tree_is_a_trunk_under_two_sizes_of_leaves() {
        let mut mesh = TileMesh::default();
        let face = |tile| Face { tile, overlay: None, tint: [1.0; 3] };
        let tree = FarTreeAt { x: 10, z: 20, ground: 40, trunk: 5 };
        add_trees(&mut mesh, &[tree], (0, 0), 1.0, (face(1), face(2)), face(3));
        let box_of = |tile: f32| {
            let points: Vec<_> = mesh.positions.iter().zip(&mesh.tiles).filter(|(_, t)| t[0] == tile).map(|(p, _)| *p).collect();
            [0, 1].map(|c| points.iter().map(|p| p[c]).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v))))
        };
        assert_eq!(box_of(2.0), [(10.0, 11.0), (41.0, 43.0)], "the trunk, one block wide");
        assert_eq!(box_of(3.0), [(8.0, 13.0), (43.0, 47.0)], "leaves two out from it, ending where the real cap does");
    }

    #[test]
    fn an_average_is_of_the_solid_pixels_and_knows_how_many_there_are() {
        let atlas = crate::atlas::build_atlas(&crate::atlas::default_painters());
        let out = averages(&atlas);
        assert_eq!(out.len(), ATLAS_TILES * ATLAS_TILES * 4);
        let alpha = |name: &str| out[atlas.indices[name] as usize * 4 + 3];
        assert_eq!(alpha("stone"), 255);
        assert!(alpha("leaves") < 255 && alpha("leaves") > 0, "{}", alpha("leaves"));
    }

    #[test]
    fn a_covered_chunk_is_marked_wherever_the_texture_wraps() {
        let mut map = ChunkMap::default();
        for coord in [IVec2::new(1, 2), IVec2::new(-1, -1)] {
            map.chunks.insert(coord, crate::world::Chunk { meshed: true, ..Default::default() });
        }
        map.chunks.insert(IVec2::new(5, 5), Default::default());
        let bytes = coverage_bytes(&map);
        assert_eq!(bytes[1 + 64 * 2], 255);
        assert_eq!(bytes[63 + 64 * 63], 255);
        assert_eq!(bytes.iter().filter(|&&b| b > 0).count(), 2);
    }
}
