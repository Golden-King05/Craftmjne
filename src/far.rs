//! Far terrain: simplified land drawn beyond the render distance.
//!
//! Tiles of [`TILE`] blocks are sampled straight from the terrain generator
//! (`TerrainGenerator::far_samples`), coarser the farther they are, and meshed as stepped
//! columns on background threads. Nothing about them is simulated, saved or solid. A small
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
use crate::blocks::{BlockTables, Tables};
use crate::config::{WorldSettings, ATLAS_TILES, CHUNK_SIZE};
use crate::player::Player;
use crate::render::{ChunkMaterial, ChunkMaterials};
use crate::shaders::{tint_at, Part};
use crate::snapshot::ChunkStore;
use crate::state::AppState;
use crate::terrain::{FarSample, TerrainGenerator};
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
/// How far the sides along a chunk edge reach down, to close the seam with real chunks.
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

/// Blocks per sample for a tile whose nearest point is `distance` away.
fn stride_for(distance: f32) -> i32 {
    match distance as i32 {
        ..384 => 2,
        384..768 => 4,
        768..1536 => 8,
        _ => 16,
    }
}

/// The tiles within `radius` blocks of `(x, z)`, with each one's stride, nearest first.
fn wanted(x: f32, z: f32, radius: f32) -> Vec<((i32, i32), i32)> {
    let tile = TILE as f32;
    let (cx, cz) = ((x / tile).floor() as i32, (z / tile).floor() as i32);
    let reach = (radius / tile).ceil() as i32 + 1;
    let mut out = Vec::new();
    for tz in cz - reach..=cz + reach {
        for tx in cx - reach..=cx + reach {
            let nearest = |p: f32, t: i32| p - p.clamp(t as f32 * tile, (t + 1) as f32 * tile);
            let distance = nearest(x, tx).hypot(nearest(z, tz));
            if distance <= radius {
                out.push((distance, (tx, tz), stride_for(distance)));
            }
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.into_iter().map(|(_, tile, stride)| (tile, stride)).collect()
}

/// Each block's average colour (linear): its top, and its sides with some of the top mixed in
/// (a grass block's sides are dirt under a fringe of grass).
#[derive(Default)]
pub struct Palette {
    top: Vec<[f32; 3]>,
    side: Vec<[f32; 3]>,
}

fn linear(v: u8) -> f32 {
    let v = v as f32 / 255.0;
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

/// The average of a tile's solid pixels.
fn tile_colour(atlas: &AtlasData, tile: u16) -> [f32; 3] {
    let size = atlas.tile_size;
    let (tx, ty) = (tile as usize % ATLAS_TILES, tile as usize / ATLAS_TILES);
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
    sum.map(|v| v / count.max(1.0))
}

impl Palette {
    pub fn new(atlas: &AtlasData, tables: &Tables) -> Self {
        let blocks = tables.tiles.len() / 6;
        let mut out = Palette::default();
        for id in 0..blocks {
            let top = tile_colour(atlas, tables.tiles[id * 6 + 2]);
            let side = tile_colour(atlas, tables.tiles[id * 6]);
            let fringe = if tables.has_overlay[id * 6] { 0.5 } else { 0.0 };
            out.top.push(top);
            out.side.push(std::array::from_fn(|c| side[c] + (top[c] - side[c]) * fringe));
        }
        out
    }
}

/// A tile's vertices, relative to its corner.
#[derive(Default)]
struct TileMesh {
    positions: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    /// The middle of the owning square, in world blocks (what `lod.wgsl` tests coverage by).
    centres: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

impl TileMesh {
    /// Corners in order: two along one edge, then the two across.
    fn quad(&mut self, corners: [[f32; 3]; 4], color: [f32; 3], centre: [f32; 2]) {
        let at = self.positions.len() as u32;
        self.positions.extend(corners);
        self.colors.extend([[color[0], color[1], color[2], 1.0]; 4]);
        self.centres.extend([centre; 4]);
        self.indices.extend([at, at + 1, at + 2, at + 2, at + 1, at + 3]);
    }
}

/// Stepped columns from `samples` (a grid with one ring round it). `colour` gives a square's
/// top and side colours.
fn build_mesh(
    samples: &[FarSample],
    origin: (i32, i32),
    stride: i32,
    cells: i32,
    side_shadow: f32,
    colour: impl Fn(&FarSample, i32, i32) -> ([f32; 3], [f32; 3]),
) -> TileMesh {
    let mut mesh = TileMesh::default();
    let row = cells + 2;
    let at = |x: i32, z: i32| &samples[((x + 1) + row * (z + 1)) as usize];
    let shade = |f: f32| (1.0 - (1.0 - f) * side_shadow).clamp(0.0, 1.0);
    let s = stride as f32;
    for z in 0..cells {
        for x in 0..cells {
            let here = at(x, z);
            let (x0, z0) = (x as f32 * s, z as f32 * s);
            let (x1, z1) = (x0 + s, z0 + s);
            let centre = [(origin.0 + x * stride) as f32 + s / 2.0, (origin.1 + z * stride) as f32 + s / 2.0];
            let (top, side) = colour(here, centre[0] as i32, centre[1] as i32);
            let y = here.top;
            mesh.quad([[x0, y, z1], [x1, y, z1], [x0, y, z0], [x1, y, z0]], top, centre);
            // (neighbour, the edge's two ends, shade, whether the edge lies on a chunk edge)
            let world = (origin.0 + x * stride, origin.1 + z * stride);
            let edges = [
                ((x + 1, z), (x1, z1), (x1, z0), 0.6, (world.0 + stride).rem_euclid(CHUNK_SIZE) == 0),
                ((x - 1, z), (x0, z0), (x0, z1), 0.6, world.0.rem_euclid(CHUNK_SIZE) == 0),
                ((x, z + 1), (x0, z1), (x1, z1), 0.8, (world.1 + stride).rem_euclid(CHUNK_SIZE) == 0),
                ((x, z - 1), (x1, z0), (x0, z0), 0.8, world.1.rem_euclid(CHUNK_SIZE) == 0),
            ];
            for ((nx, nz), a, b, light, seam) in edges {
                let mut low = at(nx, nz).top;
                if seam {
                    low = low.min(y) - SKIRT;
                }
                if low >= y {
                    continue;
                }
                let face = side.map(|c| c * shade(light));
                mesh.quad([[a.0, low, a.1], [b.0, low, b.1], [a.0, y, a.1], [b.0, y, b.1]], face, centre);
            }
        }
    }
    mesh
}

/// Everything a background build needs.
struct Inputs {
    gen: Arc<TerrainGenerator>,
    snapshots: Arc<ChunkStore>,
    climate: Arc<ClimateMaps>,
    tables: Arc<Tables>,
    palette: Arc<Palette>,
}

fn build_tile(inputs: Inputs, tile: (i32, i32), stride: i32) -> TileMesh {
    let Inputs { gen, snapshots, climate, tables, palette } = inputs;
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
    let samples = gen.far_samples(origin.0, origin.1, stride, cells, saved);
    build_mesh(&samples, origin, stride, cells, tables.look.side_shadow, |sample, wx, wz| {
        let id = sample.block as usize;
        let biome_tint = tables.tinted[id * 6 + 2].then(|| grass_tint(&climate, wx, wz));
        let tint = tint_at(&tables, &climate, sample.block, Part::Top, wx, wz, biome_tint);
        let apply = |c: [f32; 3]| std::array::from_fn(|i| c[i] * tint[i]);
        // Only a grass block's fringe carries its tint down the sides.
        let side = if tables.has_overlay[id * 6] { apply(palette.side[id]) } else { palette.side[id] };
        (apply(palette.top[id]), side)
    })
}

#[derive(Clone, ShaderType, Default)]
#[allow(dead_code)]
struct FarParams {
    fog_color: LinearRgba,
    sky_light: LinearRgba,
    filter_color: LinearRgba,
    grade: Vec4,
    fog: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone)]
pub struct FarMaterial {
    #[uniform(0)]
    params: FarParams,
    #[texture(1)]
    coverage: Handle<Image>,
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
    palette: Arc<Palette>,
    /// The tables the colours came from.
    tables: Option<Arc<Tables>>,
    /// Bumped when the colours change, so every tile is rebuilt.
    version: u32,
}

#[derive(Resource)]
struct FarHandles {
    material: Handle<FarMaterial>,
    coverage: Handle<Image>,
}

fn setup(mut commands: Commands, mut images: ResMut<Assets<Image>>, mut materials: ResMut<Assets<FarMaterial>>) {
    let size = Extent3d { width: COVERAGE as u32, height: COVERAGE as u32, depth_or_array_layers: 1 };
    let image = Image::new_fill(size, TextureDimension::D2, &[0], TextureFormat::R8Unorm, RenderAssetUsages::default());
    let coverage = images.add(image);
    let material = materials.add(FarMaterial { params: FarParams::default(), coverage: coverage.clone() });
    commands.insert_resource(FarHandles { material, coverage });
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
    atlas: Option<Res<Atlas>>,
    mut meshes: ResMut<Assets<Mesh>>,
    players: Query<&Player>,
) {
    let (Some(gen), Some(snapshots), Some(climate), Some(tables), Some(atlas)) = (gen, snapshots, climate, tables, atlas)
    else {
        return;
    };
    let Ok(player) = players.single() else { return };
    let changed = far.tables.as_ref().is_none_or(|old| {
        !Arc::ptr_eq(old, &tables.0) && (old.shaders != tables.0.shaders || old.tiles != tables.0.tiles || old.look.side_shadow != tables.0.look.side_shadow)
    });
    if changed {
        far.palette = Arc::new(Palette::new(&atlas.0, &tables.0));
        far.version += 1;
    }
    if changed || far.tables.as_ref().is_some_and(|old| !Arc::ptr_eq(old, &tables.0)) {
        far.tables = Some(tables.0.clone());
    }
    let radius = if distance.0 > settings.render_distance { (distance.0 * CHUNK_SIZE) as f32 } else { 0.0 };
    let list = if radius > 0.0 { wanted(player.pos.x, player.pos.z, radius) } else { Vec::new() };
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
    let palette = far.palette.clone();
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
            palette: palette.clone(),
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
    mut shown: Local<Vec<u8>>,
) {
    let Some(chunk) = chunk_materials.and_then(|m| chunk_assets.get(&m.solid).map(|m| m.params.clone())) else { return };
    let Ok(player) = players.single() else { return };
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
        };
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
        let tiles = wanted(64.0, 64.0, 2048.0);
        assert_eq!(tiles[0], ((0, 0), 2));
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

    #[test]
    fn a_step_gets_a_side_and_a_seam_gets_a_skirt() {
        let flat = FarSample { top: 40.0, block: 1, water: false };
        let mut samples = vec![flat; 6 * 6];
        // Cell (1, 1) stands 5 above its neighbours.
        samples[2 + 6 * 2] = FarSample { top: 45.0, ..flat };
        let mesh = build_mesh(&samples, (0, 0), 2, 4, 1.0, |_, _, _| ([1.0; 3], [0.5; 3]));
        let quads = mesh.positions.len() / 4;
        // 16 tops, the raised cell's 4 sides, and skirts along the two chunk edges (x = 0, z = 0).
        assert_eq!(quads, 16 + 4 + 4 + 4);
        let low = mesh.positions.iter().map(|p| p[1]).fold(f32::MAX, f32::min);
        assert_eq!(low, 40.0 - SKIRT);
        assert!(mesh.indices.iter().all(|&i| (i as usize) < mesh.positions.len()));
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
