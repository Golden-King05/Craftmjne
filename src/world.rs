//! World: owns chunk data, streams chunks around the player, and coordinates
//! generation/meshing jobs on the async compute task pool.
//!
//! Chunk lifecycle:
//!   requested -> generating (task) -> ready -> meshing (task) -> rendered
//!
//! Block data for visited chunks stays in memory when meshes are unloaded, so
//! player edits persist while roaming. Meshing requires the eight neighbouring
//! chunks to exist (the mesher gets a 1-block padded shell for seamless
//! culling and ambient occlusion across chunk borders).

use crate::states::{axis_of, level_of, pack_state, with_axis, with_level};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::tasks::{block_on, futures_lite::future, AsyncComputeTaskPool, Task};
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use crate::atlas::{default_painters, AtlasData};
use crate::content::{build_content, try_build_content, Content, ContentPaths};
use crate::mods::{resolve_world_mods, ContentOk, InstalledMods, LoadedContent, MenuNotice};
use crate::biome;
use crate::blocks::{
    BlockId, BlockRegistry, BlockTables, Tables, AIR, FLUID_FALLING, FLUID_SOURCE,
};
use crate::config::{block_index, WorldSettings, CHUNK_SIZE, CS, H, WORLD_HEIGHT};
use crate::icons::IconAtlasData;
use crate::light::{seed_new_chunk, LightCell, LightQueue};
use crate::mesher::{mesh_chunk, padded_index, ChunkMeshData, PaddedChunk};
use crate::health::Vitals;
use crate::item_registry::ItemRegistry;
use crate::interact::Hotbar;
use crate::crafting::KnownItems;
use crate::inventory::{inventory_to_save, restore_inventory, HeldStack, Inventory};
use crate::entities::{BlockModel, EntityRegistry, SpawnEntity, WorldEntity};
use crate::item_registry::ItemStack;
use crate::items::{give, DroppedItem, LoadedItems};
use crate::player::Player;
use crate::render::ChunkMaterials;
use crate::save::{AutosaveOptions, BlockEdit, CureSave, DroppedItemSave, EntitySave, FluidCell, GameMode, InventorySave, MobSave, PlayerSave, SaveStore, WorldData};
use crate::sky::{DayNightClock, NEW_WORLD_START_TIME};
use crate::state::{ActiveWorld, AppState};
use crate::snapshot::ChunkStore;
use crate::terrain::{GeneratedChunk, TerrainGenerator};
use crate::texture_report::TextureReport;

const MAX_GEN_TASKS: usize = 12;
const MAX_MESH_TASKS: usize = 8;
/// How long `collect_gen_tasks` may spend taking in finished chunks in one
/// frame.
const COLLECT_TIME_BUDGET: std::time::Duration = std::time::Duration::from_micros(2500);

#[derive(Resource, Clone)]
pub struct WorldGen(pub Arc<TerrainGenerator>);

/// The current world's chunk snapshots - see `snapshot.rs`. Chunk
/// generation goes through this, so a chunk generated once loads the same
/// forever after, whatever the generator becomes.
#[derive(Resource)]
pub struct ChunkSnapshots(pub Arc<ChunkStore>);

/// This world's climate maps (`biome::grass_tint`'s input), seeded once
/// alongside `WorldGen` and shared read-only with every mesh task -
/// same lifecycle as `Tables`, and for the same reason: expensive-ish to
/// build (permutation tables), cheap to share via `Arc` once built.
#[derive(Resource, Clone)]
pub struct WorldClimate(pub Arc<crate::biome::ClimateMaps>);

/// Non-render atlas data (pixel buffer + name->tile map), built at startup.
#[derive(Resource)]
pub struct Atlas(pub AtlasData);

/// Non-render baked isometric icon data (see `icons.rs`), built at startup
/// right after `Atlas` since it's derived from the same tile pixels.
#[derive(Resource)]
pub struct IconAtlas(pub IconAtlasData);

#[derive(Event)]
pub struct BlockSetEvent {
    pub pos: IVec3,
    pub id: BlockId,
    pub prev: BlockId,
}

#[derive(Event)]
pub struct ChunkMeshedEvent(pub IVec2);

/// Once a cell's block or fluid level changes, its fluid is no longer what
/// the snapshot restores (even if it's the same again - an edit may have
/// emptied it first), so it has to be saved like any other fluid.
fn forget_base_fluid(base_fluid: &mut Option<Vec<u64>>, idx: usize) {
    if let Some(bits) = base_fluid {
        bits[idx / 64] &= !(1 << (idx % 64));
    }
}

#[derive(Default)]
pub struct Chunk {
    pub blocks: Option<Vec<BlockId>>,
    /// Parallel to `blocks`: every cell's **state word** (see `states.rs`'s
    /// `Field`s). Holds the fluid level and the rotation axis today, each in
    /// its own bits, and is only meaningful where the block id uses it (a
    /// fluid's level, a rotating block's axis). Always `Some` whenever
    /// `blocks` is. Read and written through `ChunkMap::get_fluid_level` /
    /// `get_axis` and their setters, never by indexing the bits directly.
    pub state: Option<Vec<u16>>,
    /// Extended states (`BlockDef::state_storage: extended`): cell index ->
    /// that cell's byte string. Only cells whose block asked for it *and*
    /// whose states differ from their defaults have an entry, so a world with
    /// ten machines holds ten small entries however large it is. Cleared with
    /// the cell's block (`write_block`); saved with its edit.
    pub extended: HashMap<u32, Box<[u8]>>,
    /// Parallel to `blocks`; the propagated colored block light and sky light
    /// for every cell (see `light.rs`). Always `Some` whenever `blocks` is -
    /// same lifecycle as `state`. Never saved: unlike fluid
    /// spread, light is a pure function of the block grid, so loading a world
    /// recomputes it exactly rather than risking a different answer.
    pub light: Option<Vec<LightCell>>,
    /// One bit per cell (`block_index`), set where the chunk was generated
    /// with fluid and that fluid hasn't changed since - block or level. Such
    /// a cell is exactly what the chunk's snapshot (`snapshot.rs`) restores,
    /// so `write_save` leaves it out of the saved fluid state - otherwise
    /// every ocean cell would be saved twice.
    pub base_fluid: Option<Vec<u64>>,
    /// Whether anything has changed a block or a fluid here since it was
    /// generated or loaded. An untouched chunk's only fluid is what its
    /// snapshot restores, so `write_save` skips it without scanning.
    pub touched: bool,
    pub version: u32,
    pub dirty: bool,
    pub meshing: bool,
    pub meshed: bool,
    pub solid_entity: Option<Entity>,
    pub water_entity: Option<Entity>,
}

/// What stops the player at a cell (see [`ChunkMap::collider_at`]).
pub enum Collider {
    None,
    Full,
    /// A mod's model shape, in block units relative to the cell.
    Boxes(Arc<Vec<crate::models::CollisionBox>>),
}

#[derive(Resource, Default)]
pub struct ChunkMap {
    pub chunks: HashMap<IVec2, Chunk>,
    pub gen_in_flight: usize,
    pub mesh_in_flight: usize,
    pub needs_scan: bool,
    last_player_chunk: Option<IVec2>,
}

impl ChunkMap {
    /// Redraws everything loaded (the content it's drawn from changed). Marking chunks
    /// dirty isn't enough on its own: `stream_chunks` only looks when told to.
    pub fn remesh_all(&mut self) {
        for chunk in self.chunks.values_mut() {
            chunk.dirty = true;
        }
        self.needs_scan = true;
    }

    #[inline]
    fn chunk_coord(wx: i32, wz: i32) -> IVec2 {
        IVec2::new(wx.div_euclid(CHUNK_SIZE), wz.div_euclid(CHUNK_SIZE))
    }

    pub fn get_block(&self, pos: IVec3) -> BlockId {
        if pos.y < 0 || pos.y >= WORLD_HEIGHT {
            return AIR;
        }
        let Some(chunk) = self.chunks.get(&Self::chunk_coord(pos.x, pos.z)) else {
            return AIR;
        };
        let Some(blocks) = &chunk.blocks else { return AIR };
        blocks[block_index(
            pos.x.rem_euclid(CHUNK_SIZE) as usize,
            pos.y as usize,
            pos.z.rem_euclid(CHUNK_SIZE) as usize,
        )]
    }

    /// Reads a cell's stored light. Out of the world vertically is the one
    /// place this isn't just "whatever's stored": above the top of the world
    /// is open sky (which is what gives the topmost layer its full sky light,
    /// with no special case needed in `light.rs`'s propagation rule), and
    /// below the bottom is solid dark. An unloaded chunk reads as dark rather
    /// than as sky, so light never leaks in from terrain that doesn't exist
    /// yet - `light::seed_new_chunk` re-queues the seam once it arrives.
    pub fn get_light(&self, pos: IVec3) -> LightCell {
        self.get_block_and_light(pos).1
    }

    /// `get_block` and `get_light` in a single chunk lookup. `light.rs`
    /// needs both for all 6 neighbours of every cell it relaxes, and that
    /// inner loop is the whole cost of the lighting sim - fetching them
    /// together halves its map lookups.
    pub fn get_block_and_light(&self, pos: IVec3) -> (BlockId, LightCell) {
        if pos.y >= WORLD_HEIGHT {
            return (AIR, LightCell::OPEN_SKY);
        }
        if pos.y < 0 {
            return (AIR, LightCell::DARK);
        }
        let Some(chunk) = self.chunks.get(&Self::chunk_coord(pos.x, pos.z)) else {
            return (AIR, LightCell::DARK);
        };
        let (Some(blocks), Some(light)) = (&chunk.blocks, &chunk.light) else {
            return (AIR, LightCell::DARK);
        };
        let idx = block_index(
            pos.x.rem_euclid(CHUNK_SIZE) as usize,
            pos.y as usize,
            pos.z.rem_euclid(CHUNK_SIZE) as usize,
        );
        (blocks[idx], light[idx])
    }

    /// Writes a cell's light, returning whether the write actually landed -
    /// it can't for a chunk that isn't loaded (or isn't generated yet), and
    /// `light.rs`'s relaxation *must* know that rather than assume it
    /// succeeded: a cell whose new value silently goes nowhere would report
    /// "changed" on every single visit and re-enqueue its neighbours forever,
    /// generating unbounded work that spreads outward through terrain that
    /// doesn't exist. Same reason `set_fluid_cell` returns a bool.
    ///
    /// Deliberately does *not* dirty the chunk the way `set_block`/
    /// `set_fluid_cell` do - a single torch rewrites hundreds of cells across
    /// several chunks as its light converges, and remeshing on each of those
    /// would be pure waste. `light.rs` batches the settled result into one
    /// remesh instead.
    pub fn set_light(&mut self, pos: IVec3, value: LightCell) -> bool {
        if pos.y < 0 || pos.y >= WORLD_HEIGHT {
            return false;
        }
        let coord = Self::chunk_coord(pos.x, pos.z);
        let idx = block_index(
            pos.x.rem_euclid(CHUNK_SIZE) as usize,
            pos.y as usize,
            pos.z.rem_euclid(CHUNK_SIZE) as usize,
        );
        match self.chunks.get_mut(&coord).and_then(|c| c.light.as_mut()) {
            Some(light) => {
                light[idx] = value;
                true
            }
            None => false,
        }
    }

    /// Whether `pos` counts as underwater for swimming and floating. A
    /// waterlogged block (`pebble@water`) is a fluid cell like any other,
    /// so this is just the fluid flag.
    pub fn is_wet(&self, tables: &Tables, pos: IVec3) -> bool {
        tables.fluid[self.get_block(pos) as usize]
    }

    /// Whether the chunk holding `pos`'s column is loaded and generated.
    pub fn is_loaded(&self, pos: IVec3) -> bool {
        self.chunks.get(&Self::chunk_coord(pos.x, pos.z)).is_some_and(|c| c.blocks.is_some())
    }

    /// Physics-safe solidity: unloaded terrain counts as solid.
    pub fn is_solid(&self, tables: &Tables, pos: IVec3) -> bool {
        if pos.y < 0 {
            return true;
        }
        if pos.y >= WORLD_HEIGHT {
            return false;
        }
        let Some(chunk) = self.chunks.get(&Self::chunk_coord(pos.x, pos.z)) else {
            return true;
        };
        let Some(blocks) = &chunk.blocks else { return true };
        tables.solid[blocks[block_index(
            pos.x.rem_euclid(CHUNK_SIZE) as usize,
            pos.y as usize,
            pos.z.rem_euclid(CHUNK_SIZE) as usize,
        )] as usize]
    }

    /// What the player's body collides with at `pos`: nothing, the whole cell, or - where a mod's
    /// model replaced a block's collision - that model's boxes. Unloaded terrain is solid, as in
    /// [`ChunkMap::is_solid`].
    pub fn collider_at(&self, tables: &Tables, pos: IVec3) -> Collider {
        if pos.y < 0 {
            return Collider::Full;
        }
        if pos.y >= WORLD_HEIGHT {
            return Collider::None;
        }
        let Some(blocks) = self.chunks.get(&Self::chunk_coord(pos.x, pos.z)).and_then(|c| c.blocks.as_ref()) else {
            return Collider::Full;
        };
        let id = blocks[block_index(pos.x.rem_euclid(CHUNK_SIZE) as usize, pos.y as usize, pos.z.rem_euclid(CHUNK_SIZE) as usize)] as usize;
        match &tables.collision_boxes[id] {
            Some(boxes) => Collider::Boxes(boxes.clone()),
            None if tables.solid[id] => Collider::Full,
            None => Collider::None,
        }
    }

    /// Border edits affect neighbouring chunks' culling/AO shells too, so a
    /// write on a chunk-edge cell also bumps up to 3 neighbouring chunks.
    fn touch_borders(&mut self, coord: IVec2, lx: i32, lz: i32) {
        let dxs: &[i32] = if lx == 0 { &[-1, 0] } else if lx == CHUNK_SIZE - 1 { &[0, 1] } else { &[0] };
        let dzs: &[i32] = if lz == 0 { &[-1, 0] } else if lz == CHUNK_SIZE - 1 { &[0, 1] } else { &[0] };
        for &dx in dxs {
            for &dz in dzs {
                if dx == 0 && dz == 0 {
                    continue;
                }
                if let Some(n) = self.chunks.get_mut(&(coord + IVec2::new(dx, dz))) {
                    n.version += 1;
                    n.dirty = true;
                }
            }
        }
    }

    /// Writes a block, marks the chunk (and border neighbours) for remeshing.
    /// Returns the previous block id, or None if the chunk isn't loaded.
    ///
    /// **Clears the cell's state word** (`states.rs`): a new block starts with
    /// every state at its default, so nothing the old block stored in those
    /// bits (a log's axis, a mod block's charge) leaks into the next one. Use
    /// [`Self::set_block_keep_level`] for a change where the *fluid* carries on
    /// - ice forming from flowing water, water left behind when a waterlogged
    /// block is mined.
    pub fn set_block(&mut self, pos: IVec3, id: BlockId) -> Option<BlockId> {
        self.write_block(pos, id, true)
    }

    /// [`Self::set_block`], but the cell keeps its fluid level (and nothing
    /// else): the one piece of state that belongs to the water, not to the
    /// block it's sharing a cell with.
    pub fn set_block_keep_level(&mut self, pos: IVec3, id: BlockId) -> Option<BlockId> {
        let level = self.get_fluid_level(pos);
        let prev = self.write_block(pos, id, true)?;
        self.set_fluid_level_raw(pos, level);
        Some(prev)
    }

    fn write_block(&mut self, pos: IVec3, id: BlockId, clear_state: bool) -> Option<BlockId> {
        if pos.y < 0 || pos.y >= WORLD_HEIGHT {
            return None;
        }
        let coord = Self::chunk_coord(pos.x, pos.z);
        let lx = pos.x.rem_euclid(CHUNK_SIZE);
        let lz = pos.z.rem_euclid(CHUNK_SIZE);

        let chunk = self.chunks.get_mut(&coord)?;
        let blocks = chunk.blocks.as_mut()?;
        let idx = block_index(lx as usize, pos.y as usize, lz as usize);
        let prev = blocks[idx];
        if prev == id {
            return None;
        }
        blocks[idx] = id;
        // `clear_state` is every caller but a continuing fluid; keep_level
        // clears the extended entry too (it restores only the level after).
        if let Some(states) = chunk.state.as_mut() {
            if clear_state {
                states[idx] = crate::states::DEFAULT_STATE;
            }
        }
        if !chunk.extended.is_empty() {
            chunk.extended.remove(&(idx as u32));
        }
        forget_base_fluid(&mut chunk.base_fluid, idx);
        chunk.touched = true;
        chunk.version += 1;
        chunk.dirty = true;

        self.touch_borders(coord, lx, lz);
        self.needs_scan = true;
        Some(prev)
    }

    /// Directly overwrites a cell's stored fluid level without touching its
    /// block id (used right after placing a fluid block, so it starts as a
    /// permanent source rather than whatever level that cell last held).
    /// No-op if the chunk isn't loaded.
    pub fn set_fluid_level_raw(&mut self, pos: IVec3, level: u8) {
        if pos.y < 0 || pos.y >= WORLD_HEIGHT {
            return;
        }
        let coord = Self::chunk_coord(pos.x, pos.z);
        let idx = block_index(
            pos.x.rem_euclid(CHUNK_SIZE) as usize,
            pos.y as usize,
            pos.z.rem_euclid(CHUNK_SIZE) as usize,
        );
        let Some(chunk) = self.chunks.get_mut(&coord) else { return };
        if let Some(states) = chunk.state.as_mut() {
            if level_of(states[idx]) != level {
                forget_base_fluid(&mut chunk.base_fluid, idx);
                chunk.touched = true;
            }
            states[idx] = with_level(states[idx], level);
        }
    }

    /// A cell's whole state word (`states.rs`); `DEFAULT_STATE` where nothing
    /// is stored or the chunk isn't loaded.
    pub fn state_word(&self, pos: IVec3) -> u16 {
        if pos.y < 0 || pos.y >= WORLD_HEIGHT {
            return crate::states::DEFAULT_STATE;
        }
        let idx = block_index(
            pos.x.rem_euclid(CHUNK_SIZE) as usize,
            pos.y as usize,
            pos.z.rem_euclid(CHUNK_SIZE) as usize,
        );
        self.chunks
            .get(&Self::chunk_coord(pos.x, pos.z))
            .and_then(|c| c.state.as_ref())
            .map_or(crate::states::DEFAULT_STATE, |s| s[idx])
    }

    /// Overwrites a cell's whole state word without touching its block (what
    /// reloading a saved edit does). Remeshing and the fluid-save bookkeeping
    /// follow if anything actually changed. No-op if the chunk isn't loaded.
    pub fn set_state_word_raw(&mut self, pos: IVec3, word: u16) {
        if pos.y < 0 || pos.y >= WORLD_HEIGHT {
            return;
        }
        let coord = Self::chunk_coord(pos.x, pos.z);
        let (lx, lz) = (pos.x.rem_euclid(CHUNK_SIZE), pos.z.rem_euclid(CHUNK_SIZE));
        let idx = block_index(lx as usize, pos.y as usize, lz as usize);
        let Some(chunk) = self.chunks.get_mut(&coord) else { return };
        let Some(states) = chunk.state.as_mut() else { return };
        if states[idx] == word {
            return;
        }
        if level_of(states[idx]) != level_of(word) {
            forget_base_fluid(&mut chunk.base_fluid, idx);
        }
        states[idx] = word;
        chunk.touched = true;
        chunk.version += 1;
        chunk.dirty = true;
        self.touch_borders(coord, lx, lz);
        self.needs_scan = true;
    }

    /// A cell's extended state bytes, if it has any set (`Chunk::extended`).
    pub fn extended_state(&self, pos: IVec3) -> Option<&[u8]> {
        if pos.y < 0 || pos.y >= WORLD_HEIGHT {
            return None;
        }
        let idx = block_index(
            pos.x.rem_euclid(CHUNK_SIZE) as usize,
            pos.y as usize,
            pos.z.rem_euclid(CHUNK_SIZE) as usize,
        );
        self.chunks.get(&Self::chunk_coord(pos.x, pos.z))?.extended.get(&(idx as u32)).map(|b| &b[..])
    }

    /// Sets or clears (`None`, or all zero bytes, which is the default) a
    /// cell's extended state. Remeshes and counts as touched if it changed.
    /// No-op if the chunk isn't loaded.
    pub fn set_extended_raw(&mut self, pos: IVec3, bytes: Option<Box<[u8]>>) {
        if pos.y < 0 || pos.y >= WORLD_HEIGHT {
            return;
        }
        let coord = Self::chunk_coord(pos.x, pos.z);
        let (lx, lz) = (pos.x.rem_euclid(CHUNK_SIZE), pos.z.rem_euclid(CHUNK_SIZE));
        let idx = block_index(lx as usize, pos.y as usize, lz as usize) as u32;
        let Some(chunk) = self.chunks.get_mut(&coord) else { return };
        let bytes = bytes.filter(|b| b.iter().any(|&x| x != 0));
        let changed = match &bytes {
            Some(b) => chunk.extended.get(&idx) != Some(b),
            None => chunk.extended.contains_key(&idx),
        };
        if !changed {
            return;
        }
        match bytes {
            Some(b) => {
                chunk.extended.insert(idx, b);
            }
            None => {
                chunk.extended.remove(&idx);
            }
        }
        chunk.touched = true;
        chunk.version += 1;
        chunk.dirty = true;
        self.touch_borders(coord, lx, lz);
        self.needs_scan = true;
    }

    /// A cell's stored rotation axis (`blocks::AXIS_*`); `AXIS_Y` where
    /// nothing is stored or the chunk isn't loaded.
    pub fn get_axis(&self, pos: IVec3) -> u8 {
        if pos.y < 0 || pos.y >= WORLD_HEIGHT {
            return crate::blocks::AXIS_Y;
        }
        let idx = block_index(
            pos.x.rem_euclid(CHUNK_SIZE) as usize,
            pos.y as usize,
            pos.z.rem_euclid(CHUNK_SIZE) as usize,
        );
        self.chunks
            .get(&Self::chunk_coord(pos.x, pos.z))
            .and_then(|c| c.state.as_ref())
            .map_or(crate::blocks::AXIS_Y, |s| axis_of(s[idx]))
    }

    /// Marks a cell as changed without changing its block id: remeshes the
    /// chunk (and a neighbour if it's on a border) and counts it as touched,
    /// for a change to per-cell state (`states.rs`) that `set_block` didn't
    /// make. No-op if the chunk isn't loaded.
    pub fn refresh_cell(&mut self, pos: IVec3) {
        if pos.y < 0 || pos.y >= WORLD_HEIGHT {
            return;
        }
        let coord = Self::chunk_coord(pos.x, pos.z);
        let (lx, lz) = (pos.x.rem_euclid(CHUNK_SIZE), pos.z.rem_euclid(CHUNK_SIZE));
        let Some(chunk) = self.chunks.get_mut(&coord) else { return };
        chunk.touched = true;
        chunk.version += 1;
        chunk.dirty = true;
        self.touch_borders(coord, lx, lz);
        self.needs_scan = true;
    }

    /// Directly overwrites a cell's stored rotation axis without touching
    /// its block id - mirrors `set_fluid_level_raw` exactly. No-op if the
    /// chunk isn't loaded.
    pub fn set_axis_raw(&mut self, pos: IVec3, axis: u8) {
        if pos.y < 0 || pos.y >= WORLD_HEIGHT {
            return;
        }
        let coord = Self::chunk_coord(pos.x, pos.z);
        let idx = block_index(
            pos.x.rem_euclid(CHUNK_SIZE) as usize,
            pos.y as usize,
            pos.z.rem_euclid(CHUNK_SIZE) as usize,
        );
        if let Some(states) = self.chunks.get_mut(&coord).and_then(|c| c.state.as_mut()) {
            states[idx] = with_axis(states[idx], axis);
        }
    }

    /// Reads a cell's stored fluid level. Only meaningful when `get_block`
    /// for the same position is a fluid id; returns `FLUID_SOURCE` for
    /// unloaded chunks (harmless, since callers gate on the block id first).
    pub fn get_fluid_level(&self, pos: IVec3) -> u8 {
        if pos.y < 0 || pos.y >= WORLD_HEIGHT {
            return FLUID_SOURCE;
        }
        let Some(chunk) = self.chunks.get(&Self::chunk_coord(pos.x, pos.z)) else {
            return FLUID_SOURCE;
        };
        let Some(states) = &chunk.state else { return FLUID_SOURCE };
        level_of(states[block_index(
            pos.x.rem_euclid(CHUNK_SIZE) as usize,
            pos.y as usize,
            pos.z.rem_euclid(CHUNK_SIZE) as usize,
        )])
    }

    /// Sets both a cell's block id and fluid level in one write, used by the
    /// spread/dry-up simulation (`recompute_cell`). Unlike `set_block`, this
    /// does *not* fire a `BlockSetEvent` — simulated flow isn't a player
    /// edit and shouldn't bloat the save file. Returns false if the chunk
    /// isn't loaded.
    fn set_fluid_cell(&mut self, pos: IVec3, id: BlockId, level: u8) -> bool {
        if pos.y < 0 || pos.y >= WORLD_HEIGHT {
            return false;
        }
        let coord = Self::chunk_coord(pos.x, pos.z);
        let lx = pos.x.rem_euclid(CHUNK_SIZE);
        let lz = pos.z.rem_euclid(CHUNK_SIZE);
        let Some(chunk) = self.chunks.get_mut(&coord) else { return false };
        let (Some(blocks), Some(states)) = (chunk.blocks.as_mut(), chunk.state.as_mut())
        else {
            return false;
        };
        let idx = block_index(lx as usize, pos.y as usize, lz as usize);
        if blocks[idx] != id || level_of(states[idx]) != level {
            forget_base_fluid(&mut chunk.base_fluid, idx);
            chunk.touched = true;
        }
        blocks[idx] = id;
        states[idx] = with_level(states[idx], level);
        chunk.version += 1;
        chunk.dirty = true;

        self.touch_borders(coord, lx, lz);
        self.needs_scan = true;
        true
    }

    /// Topmost solid block in a column, or None if the chunk isn't generated.
    pub fn surface_y(&self, tables: &Tables, wx: i32, wz: i32) -> Option<i32> {
        let chunk = self.chunks.get(&Self::chunk_coord(wx, wz))?;
        let blocks = chunk.blocks.as_ref()?;
        let base = block_index(
            wx.rem_euclid(CHUNK_SIZE) as usize,
            0,
            wz.rem_euclid(CHUNK_SIZE) as usize,
        );
        (0..H).rev().find(|&y| tables.solid[blocks[base + y] as usize] as bool).map(|y| y as i32)
    }

    fn neighbors_ready(&self, coord: IVec2) -> bool {
        for dz in -1..=1 {
            for dx in -1..=1 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                match self.chunks.get(&(coord + IVec2::new(dx, dz))) {
                    Some(c) if c.blocks.is_some() => {}
                    _ => return false,
                }
            }
        }
        true
    }

    /// Copies chunk blocks (+fluid levels, rotation axes and light) plus a
    /// 1-block shell from the 8 neighbours into the padded arrays the mesher
    /// works on. Y-major layout keeps this a series of column copies.
    fn build_padded(&self, coord: IVec2) -> PaddedChunk {
        let mut padded = PaddedChunk::empty();
        for pz in -1..=CHUNK_SIZE {
            let ncz = coord.y + if pz < 0 { -1 } else if pz >= CHUNK_SIZE { 1 } else { 0 };
            let lz = pz.rem_euclid(CHUNK_SIZE) as usize;
            for px in -1..=CHUNK_SIZE {
                let ncx = coord.x + if px < 0 { -1 } else if px >= CHUNK_SIZE { 1 } else { 0 };
                let lx = px.rem_euclid(CHUNK_SIZE) as usize;
                let chunk = &self.chunks[&IVec2::new(ncx, ncz)];
                let src = chunk.blocks.as_ref().unwrap();
                let src_state = chunk.state.as_ref().unwrap();
                let src_light = chunk.light.as_ref().unwrap();
                let src_base = block_index(lx, 0, lz);
                let dst_base = padded_index(px, 0, pz);
                padded.blocks[dst_base..dst_base + H].copy_from_slice(&src[src_base..src_base + H]);
                // The mesher wants plain per-cell level and axis arrays, so
                // unpack the state word's fields as the column is copied.
                for (i, &word) in src_state[src_base..src_base + H].iter().enumerate() {
                    padded.fluid[dst_base + i] = level_of(word);
                    padded.axis[dst_base + i] = axis_of(word);
                }
                padded.light[dst_base..dst_base + H]
                    .copy_from_slice(&src_light[src_base..src_base + H]);
                padded.blocks[dst_base - 1] = 1; // below the world: solid, culls bottom faces
                // Above the world stays air, and is open sky - without this
                // the topmost layer's upward faces would sample an
                // unlit cell and render black at high noon.
                padded.light[dst_base + H] = LightCell::OPEN_SKY;
            }
        }
        padded
    }

    pub fn stats(&self) -> (usize, usize) {
        let generated = self.chunks.values().filter(|c| c.blocks.is_some()).count();
        let meshed = self.chunks.values().filter(|c| c.meshed).count();
        (generated, meshed)
    }
}

/// Ordering labels for the chunk data pipeline, so other plugins can slot
/// systems into it without naming (and thereby publishing) the private
/// systems and components that make it up. Same role as `player::PlayerSet`.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum ChunkPipelineSet {
    /// Finished generation/meshing tasks land in the `ChunkMap`.
    Collect,
    /// Decides what to generate, mesh and unload - and snapshots the padded
    /// arrays that meshing jobs run on, so anything that wants to influence
    /// how a chunk meshes has to have finished before this.
    Stream,
}

#[derive(Component)]
struct GenTask {
    coord: IVec2,
    task: Task<GeneratedChunk>,
}

#[derive(Component)]
struct MeshTask {
    coord: IVec2,
    version: u32,
    task: Task<ChunkMeshData>,
}

/// Every known edit for the current world, keyed by position (last write
/// wins) - flushed to disk by `exit_world` and the periodic autosave.
/// Seeded from the save file's `edits` at `enter_world` (*not* reset to
/// empty - see the point in CLAUDE.md about this: `write_save` only ever
/// serializes this map, so if it started empty and only grew from this
/// session's own `BlockSetEvent`s, any edit whose chunk the player didn't
/// happen to revisit this session would silently vanish from the next
/// save). Stores `(id, axis)` rather than just `id` so a rotated block's
/// orientation survives a save/reload, not just its type.
#[derive(Resource, Default)]
pub struct EditLog(pub HashMap<IVec3, (BlockId, u16, Ext)>);

/// A cell's extended state bytes, when it has any (`Chunk::extended`).
pub type Ext = Option<Box<[u8]>>;

/// Edits loaded from a save, grouped by chunk so `collect_gen_tasks` can
/// apply them in O(1) right after a chunk finishes procedurally generating.
/// Drained per-chunk as each one is applied - `EditLog` (above) is the
/// resource that actually needs the complete picture for the whole session.
#[derive(Resource, Default)]
struct PendingEdits(HashMap<IVec2, Vec<(IVec3, BlockId, u16, Ext)>>);

/// Saved fluid cells (`save::FluidCell`), grouped by chunk exactly like
/// `PendingEdits` - reapplied verbatim (id *and* level, no simulation
/// involved) the moment each chunk finishes generating.
#[derive(Resource, Default)]
struct PendingFluids(HashMap<IVec2, Vec<(IVec3, BlockId, u8)>>);

/// The fluid data a save was loaded with, grouped by chunk. Unlike
/// `EditLog`, this is never updated in memory during play - fluid state
/// changes too continuously (every simulation tick) to track incrementally
/// the way `record_edits` tracks block edits. Instead `write_save` scans
/// `ChunkMap` fresh for every *currently loaded* chunk (an exact, complete
/// snapshot - no diffing against terrain) and falls back to this untouched
/// original data only for chunks the player never visited this session, so
/// their fluid state isn't lost just because nothing rescanned it.
#[derive(Resource, Default)]
struct OriginalFluids(HashMap<IVec2, Vec<FluidCell>>);

#[derive(Resource, Default)]
struct AutosaveTimer(f32);

/// Positions needing a fluid spread/dry-up recompute, fed by `BlockSetEvent`
/// and by cells whose neighbours just changed. See `recompute_cell` for the
/// actual relaxation rule; this is deliberately id-agnostic (keyed only on
/// `Tables::fluid`/`flow_distance`) so a future second fluid (lava, say)
/// needs zero changes here.
#[derive(Resource, Default)]
struct FluidQueue(VecDeque<IVec3>);

/// A source/falling cell's neighbours to touch when it changes.
const FLUID_NEIGHBORS: [IVec3; 6] =
    [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z, IVec3::Y, IVec3::NEG_Y];
/// The 4 side neighbours a fluid spreads through / checks for the
/// infinite-source rule (unlike `FLUID_NEIGHBORS`, no up/down).
const FLUID_SIDES: [IVec3; 4] = [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z];

/// How "far from a source" a level counts as for comparison purposes —
/// source and falling cells both rank `0` (best), a plain flowing level
/// ranks as itself. Used both to pick the best neighbour to spread from and
/// to decide whether a candidate is actually an improvement (see
/// `recompute_cell`'s never-downgrade rule).
fn fluid_rank(level: u8) -> u8 {
    if level == FLUID_SOURCE || level == FLUID_FALLING { 0 } else { level }
}

/// Queues the position of every `BlockSetEvent` plus its 6 neighbours for a
/// fluid recompute — covers both "a fluid was placed/removed here" and "a
/// solid obstruction just appeared/disappeared next to a fluid".
fn enqueue_fluid_updates(mut events: EventReader<BlockSetEvent>, mut queue: ResMut<FluidQueue>) {
    for e in events.read() {
        queue.0.push_back(e.pos);
        for d in FLUID_NEIGHBORS {
            queue.0.push_back(e.pos + d);
        }
    }
}

const FLUID_TICK: f32 = 1.0 / 12.0;
const FLUID_TICKS_PER_FRAME: u32 = 4;
const FLUID_BUDGET_PER_TICK: usize = 512;

/// Budgeted, ticked relaxation so a big spread is visibly gradual (like
/// Minecraft's own fluid ticks) instead of resolving in a single frame.
fn process_fluid_updates(
    mut map: ResMut<ChunkMap>,
    tables: Res<BlockTables>,
    mut queue: ResMut<FluidQueue>,
    time: Res<Time>,
    mut acc: Local<f32>,
) {
    if queue.0.is_empty() {
        return;
    }
    *acc += time.delta_secs();
    let mut ticks = 0;
    while *acc >= FLUID_TICK && ticks < FLUID_TICKS_PER_FRAME {
        *acc -= FLUID_TICK;
        ticks += 1;
        for _ in 0..FLUID_BUDGET_PER_TICK {
            let Some(pos) = queue.0.pop_front() else { break };
            recompute_cell(&mut map, &tables.0, pos, &mut queue.0);
        }
    }
}

/// The core "write once, works for any fluid" spread/dry-up rule for one
/// cell:
///  - A permanent source (level `FLUID_SOURCE`) never changes.
///  - If the cell directly above is any fluid, this cell becomes a
///    full-height `FLUID_FALLING` column of that same fluid (a waterfall).
///  - Otherwise, look at the 4 lateral neighbours: among whichever fluid
///    reaches this cell at the lowest effective level (sources/falling count
///    as 0), spread one level further out, capped by that fluid's
///    `flow_distance`. A falling neighbour only counts as a lateral supply
///    once it's landed (blocked below) — otherwise every height along an
///    open shaft would bleed sideways and flood far more than
///    `flow_distance` would suggest (a waterfall should pool at the
///    bottom, not leak out its whole length).
///  - "Infinite water" source-conversion: if at least 2 of the 4 lateral
///    neighbours are permanent sources of the fluid this cell would host,
///    it becomes a source itself instead of a flowing/falling cell (the
///    classic "two sources either side of a gap" trick).
///  - If neither applies and this cell currently holds a non-source fluid,
///    it dries up (back to air).
///  - An already-fluid cell only ever *improves* (lower level) or dries —
///    never adopts a worse level than it already has. Without this a
///    removed source's former network can thrash forever, each cell
///    re-deriving a slightly-worse level from a neighbour doing the same.
/// A fluid can only occupy air, a `replaceable` block, or itself — anything
/// else blocks it outright, matching the existing placement rule in
/// `interact.rs`.
/// What a cell holding block `id` becomes once fluid `kind` fills it, or
/// `None` if it can't be filled. A waterloggable block keeps itself and
/// gains the fluid as its second tag (`pebble` -> `pebble@water`); air and
/// other `replaceable` blocks are simply overwritten; a cell already
/// holding that fluid stays as it is; anything else blocks the flow.
pub fn fluid_host(tables: &Tables, id: BlockId, kind: BlockId) -> Option<BlockId> {
    if tables.fluid_kind[id as usize] == kind {
        return Some(id);
    }
    if let Some(&variant) = tables.variants.get(&(id, kind)).filter(|_| tables.floods[id as usize]) {
        return Some(variant);
    }
    (id == AIR || tables.replaceable[id as usize]).then_some(kind)
}

fn recompute_cell(map: &mut ChunkMap, tables: &Tables, pos: IVec3, queue: &mut VecDeque<IVec3>) {
    if pos.y < 0 || pos.y >= WORLD_HEIGHT {
        return;
    }
    let id = map.get_block(pos);
    let is_fluid_here = tables.fluid[id as usize];
    if is_fluid_here && map.get_fluid_level(pos) == FLUID_SOURCE {
        return; // permanent source
    }

    // Everything below compares the fluid a cell holds (`fluid_kind`), not
    // its block id: a waterlogged pebble holds water just as a water block
    // does, and it's the water that spreads, falls and dries.
    let above_id = map.get_block(pos + IVec3::Y);
    let mut candidate: Option<(BlockId, u8)> =
        tables.fluid[above_id as usize].then_some((tables.fluid_kind[above_id as usize], FLUID_FALLING));

    if candidate.is_none() {
        for d in FLUID_SIDES {
            let npos = pos + d;
            let nid = map.get_block(npos);
            if !tables.fluid[nid as usize] {
                continue;
            }
            let nlevel = map.get_fluid_level(npos);
            let kind = tables.fluid_kind[nid as usize];
            if nlevel == FLUID_FALLING {
                // A waterfall segment only spreads sideways once it lands
                // (the cell below it is blocked). While it still has open
                // space to keep falling into, it isn't a lateral supply —
                // otherwise every height along an open shaft would bleed
                // sideways and flood volumes far larger than flow_distance.
                let below = npos.y - 1;
                let below_open = below >= 0 && {
                    let below_id = map.get_block(IVec3::new(npos.x, below, npos.z));
                    fluid_host(tables, below_id, kind).is_some()
                };
                if below_open {
                    continue;
                }
            }
            let eff = fluid_rank(nlevel);
            let fd = tables.flow_distance[nid as usize].max(1);
            if eff >= fd {
                continue; // already at max range, can't spread further
            }
            let level = eff + 1;
            if candidate.as_ref().is_none_or(|&(_, best)| level < best) {
                candidate = Some((kind, level));
            }
        }
    }

    // "Infinite water": 2+ side neighbours that are already permanent
    // sources of the same fluid upgrade this cell straight to a source too,
    // regardless of whether it got here via falling or lateral spread.
    if let Some((kind, clevel)) = candidate {
        if clevel != FLUID_SOURCE {
            let source_sides = FLUID_SIDES
                .iter()
                .filter(|&&d| {
                    let npos = pos + d;
                    tables.fluid_kind[map.get_block(npos) as usize] == kind
                        && map.get_fluid_level(npos) == FLUID_SOURCE
                })
                .count();
            if source_sides >= 2 {
                candidate = Some((kind, FLUID_SOURCE));
            }
        }
    }

    match candidate {
        Some((kind, clevel)) => {
            if tables.fluid_kind[id as usize] == kind {
                let cur_rank = fluid_rank(map.get_fluid_level(pos));
                let cand_rank = fluid_rank(clevel);
                if cand_rank == cur_rank {
                    return; // already correct
                }
                if cand_rank > cur_rank {
                    // The best supply currently visible is *worse* than what
                    // this cell already has — its real supply chain was cut.
                    // Dry instead of drifting to a worse-but-still-wet
                    // level: accepting a worse candidate here can thrash
                    // indefinitely as a removed source's former network
                    // keeps "downgrading" through itself (cells feeding
                    // each other slightly-worse levels forever). Drying is
                    // monotonic — a cell only ever dries once — and any
                    // neighbour with a genuinely still-valid path simply
                    // re-floods it on a later recompute.
                    if map.set_fluid_cell(pos, tables.dried[id as usize], FLUID_SOURCE) {
                        queue.extend(FLUID_NEIGHBORS.iter().map(|&d| pos + d));
                    }
                    return;
                }
            }
            let Some(host) = fluid_host(tables, id, kind) else {
                return; // obstructed
            };
            if map.set_fluid_cell(pos, host, clevel) {
                queue.extend(FLUID_NEIGHBORS.iter().map(|&d| pos + d));
            }
        }
        None => {
            if is_fluid_here && map.set_fluid_cell(pos, tables.dried[id as usize], FLUID_SOURCE) {
                queue.extend(FLUID_NEIGHBORS.iter().map(|&d| pos + d));
            }
        }
    }
}

/// Startup: build the atlas, bake isometric icons for it (`icons.rs`), and
/// compile the registry's flat lookup tables. Runs before any render/UI
/// setup that needs atlas indices. Does not touch `WorldGen` — that's
/// constructed per-world by `enter_world`, since each world has its own seed.
pub fn compile_content(
    mut commands: Commands,
    mut texture_report: ResMut<TextureReport>,
    mut loaded: ResMut<LoadedContent>,
    selection: Option<Res<crate::packs::PackSelection>>,
    installed_packs: Option<Res<crate::packs::InstalledPacks>>,
) {
    let layers = match (selection.as_deref(), installed_packs.as_deref()) {
        (Some(s), Some(i)) => crate::load_order::menu_layers(s, i),
        _ => Vec::new(),
    };
    let content = build_content(&ContentPaths::vanilla().with_layers(&layers));
    let before = texture_report.names();
    install_content(&mut commands, content, &mut texture_report);
    loaded.block_textures = texture_report.names().into_iter().filter(|n| !before.contains(n)).collect();
    loaded.mods = Vec::new();
    loaded.layers = layers;
    loaded.generation += 1;
}

/// Makes `content` the game's: replaces the registries, recipes, atlas, icons
/// and tables resources and records its textures in the report. The one place
/// content is installed, at startup and again when a world brings its own mods.
pub fn install_content(commands: &mut Commands, content: Content, texture_report: &mut TextureReport) {
    for note in &content.model_notes {
        warn!("Resource pack file skipped: {note}");
    }
    for note in &content.sounds.notes {
        warn!("Resource pack sound skipped: {note}");
    }
    commands.insert_resource(content.sounds);
    texture_report.extend(content.texture_status);
    texture_report.set_missing(content.missing_textures);
    commands.insert_resource(content.registry);
    commands.insert_resource(content.items);
    commands.insert_resource(content.recipes);
    commands.insert_resource(content.mobs);
    commands.insert_resource(Atlas(content.atlas));
    commands.insert_resource(IconAtlas(content.icons));
    commands.insert_resource(crate::shaders::PackShaders(content.shaders));
    commands.insert_resource(BlockTables(content.tables));
}

/// Whether the world being entered has its content in place - false after
/// `apply_world_mods` refused it. Gates everything that would write that world's save.
fn world_content_ok(ok: Res<ContentOk>) -> bool {
    ok.0
}

/// The system that gives the entering world its mods' content.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct WorldContentSet;

/// The system that loads the entering world.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct EnterWorldSet;

/// The system that rebuilds content when packs change mid-game.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct LiveContentSet;

/// While playing: when the packs in force (`packs::EffectivePacks`) differ from the ones the
/// content was built with, rebuilds the content with the same mods and the new packs, installs
/// it, and marks every loaded chunk for remeshing so the new art and models show at once.
/// A pack that can't be built leaves the old content and says so in chat (and isn't retried until
/// the selection changes again).
#[allow(clippy::too_many_arguments)]
pub fn refresh_content_live(
    mut commands: Commands,
    effective: Res<crate::packs::EffectiveLayers>,
    ok: Res<ContentOk>,
    mut loaded: ResMut<LoadedContent>,
    mut report: ResMut<TextureReport>,
    mut map: ResMut<ChunkMap>,
    mut hotbar: ResMut<Hotbar>,
    chat: Option<ResMut<crate::chat::ChatLog>>,
    reload: Option<Res<crate::packs::PackReload>>,
) {
    let reload = reload.map_or(0, |r| r.0);
    let forced = reload != loaded.reload;
    if !ok.0 || (effective.0 == loaded.layers && !forced) {
        return;
    }
    // The mods' *data* keeps the order it was loaded with (block ids must not move under loaded
    // chunks); the art, models and sounds follow the new order straight away.
    let layers = effective.0.clone();
    match try_build_content(&ContentPaths::vanilla().with_mods(&loaded.mods).with_layers(&layers)) {
        Ok(content) => {
            report.remove(&loaded.block_textures);
            let before = report.names();
            install_content(&mut commands, content, &mut report);
            loaded.block_textures = report.names().into_iter().filter(|n| !before.contains(n)).collect();
            loaded.generation += 1;
            map.remesh_all();
            hotbar.set_changed();
        }
        Err(why) => {
            if let Some(mut chat) = chat {
                chat.push(crate::lang::tr_args("Resource packs couldn't be applied: {why}", &[("why", &why.to_string())]));
            }
        }
    }
    loaded.layers = layers;
    loaded.reload = reload;
}

/// `OnEnter(AppState::InGame)`, before `enter_world`: gives the world the content
/// its mods make. Works out which mod folders the active world uses
/// (`mods::resolve_world_mods`), and if they differ from what's loaded builds
/// the core game with those mods laid over it and installs that instead. A world
/// with no mods, after another with none, costs nothing.
///
/// If the mods can't be put together (one is missing, or its files are broken)
/// the world does *not* open: it goes back to the menu with a message, because
/// loading it without them would drop their blocks from its next save. (The menu
/// checks first, so this is the safety net for something changing in between.)
/// `enter_world` still runs for that one frame so every system that expects a
/// world has one, but with `ContentOk` false nothing writes its save.
#[allow(clippy::too_many_arguments)]
fn apply_world_mods(
    mut commands: Commands,
    mut active: ResMut<ActiveWorld>,
    store: Res<SaveStore>,
    installed: Res<InstalledMods>,
    mut loaded: ResMut<LoadedContent>,
    mut report: ResMut<TextureReport>,
    mut ok: ResMut<ContentOk>,
    mut notice: ResMut<MenuNotice>,
    mut next_state: ResMut<NextState<AppState>>,
    mut hotbar: ResMut<Hotbar>,
    chat: Option<ResMut<crate::chat::ChatLog>>,
    selection: Option<Res<crate::packs::PackSelection>>,
    installed_packs: Option<Res<crate::packs::InstalledPacks>>,
    reload: Option<Res<crate::packs::PackReload>>,
) {
    let refuse = |why: String, ok: &mut ContentOk, notice: &mut MenuNotice, next: &mut NextState<AppState>| {
        ok.0 = false;
        notice.0 = Some(why);
        next.set(AppState::MainMenu);
    };
    let resolved = match resolve_world_mods(&store, &active.slug, &active.meta, &installed.0) {
        Ok(resolved) => resolved,
        Err(err) => return refuse(err.message(), &mut ok, &mut notice, &mut next_state),
    };
    // Remember which namespace the conflict manager gave each mod, so the names
    // this world saves keep meaning the same mod (a branch keeps its host's).
    if active.meta.branch_of.is_none() && resolved.ids != active.meta.mod_ids {
        active.meta.mod_ids = resolved.ids.clone();
        let _ = store.save_meta(&active.slug, &active.meta);
    }
    // A mod made for another game version still loads; the player is just told.
    if let Some(mut chat) = chat {
        for warning in &resolved.warnings {
            chat.push(crate::lang::tr_args("Mod warning: {warning}", &[("warning", &warning.to_string())]));
        }
    }
    // One load order for the world's mods and packs: its saved one, or automatic. The data
    // (blocks, items...) of the mods is laid over the game in that order, and so are the layers.
    let (mods, layers) = match (selection.as_deref(), installed_packs.as_deref()) {
        (Some(s), Some(i)) => {
            let order = crate::load_order::world_order(active.meta.load_order.as_deref(), &resolved.sources, &active.meta.world_packs, s, i);
            let layers = crate::load_order::layer_sources(&order, &resolved.sources, i);
            let mut sorted = resolved.sources.clone();
            sorted.sort_by_key(|m| {
                let folder = m.path.file_name().and_then(|n| n.to_str()).unwrap_or_default();
                order.iter().position(|e| matches!(e, crate::load_order::Entry::Mod(f) if f == folder)).unwrap_or(usize::MAX)
            });
            (sorted, layers)
        }
        _ => {
            let layers = resolved.sources.iter().cloned().map(crate::load_order::LayerSource::Mod).collect();
            (resolved.sources, layers)
        }
    };
    // No mods now and none before: the content is already right. Anything else
    // is rebuilt - including the same mods again, so editing a mod's files and
    // re-entering the world shows the change.
    // The player's resource packs are part of the content too: turning one on or off in Settings
    // changes the atlas, models and sounds, so a change there rebuilds on the next world entry.
    let reload = reload.map_or(0, |r| r.0);
    if mods.is_empty() && loaded.mods.is_empty() && layers == loaded.layers && reload == loaded.reload {
        ok.0 = true;
        return;
    }
    match try_build_content(&ContentPaths::vanilla().with_mods(&mods).with_layers(&layers)) {
        Ok(content) => {
            report.remove(&loaded.block_textures);
            let before = report.names();
            install_content(&mut commands, content, &mut report);
            loaded.block_textures = report.names().into_iter().filter(|n| !before.contains(n)).collect();
            loaded.mods = mods;
            loaded.layers = layers;
            loaded.reload = reload;
            loaded.generation += 1;
            // Icons and textures changed; the hotbar draws from them.
            hotbar.set_changed();
            ok.0 = true;
        }
        Err(why) => refuse(crate::lang::tr_args("A mod for this world couldn't be loaded: {why}", &[("why", &why.to_string())]), &mut ok, &mut notice, &mut next_state),
    }
}

/// `OnEnter(AppState::InGame)`: builds the terrain generator for the active
/// world's seed, resets chunk/task state left over from any previous world,
/// loads that world's saved edits (grouped by chunk for cheap application),
/// restores the saved player position if this isn't a brand new world, and
/// makes the world's game mode available as a resource (read by
/// `player::player_update` to gate flying).
#[allow(clippy::too_many_arguments)]
fn enter_world(
    mut commands: Commands,
    active: Res<ActiveWorld>,
    registry: Res<BlockRegistry>,
    store: Res<SaveStore>,
    mut map: ResMut<ChunkMap>,
    tasks: Query<Entity, Or<(With<GenTask>, With<MeshTask>)>>,
    mut players: Query<&mut Player>,
    mut hotbar: ResMut<Hotbar>,
    mut inventory: ResMut<Inventory>,
    mut held: ResMut<HeldStack>,
    mut known: ResMut<KnownItems>,
    items: Res<ItemRegistry>,
    entity_registry: Option<Res<EntityRegistry>>,
    mut spawn_entities: EventWriter<SpawnEntity>,
    mobs: (Option<Res<crate::mobs::MobRegistry>>, EventWriter<crate::mobs::SpawnMob>),
) {
    let mut generator = TerrainGenerator::new(active.meta.seed, &registry);
    if active.meta.great_rivers {
        generator = generator.with_great_rivers();
    }
    commands.insert_resource(WorldGen(Arc::new(generator)));
    commands.insert_resource(ChunkSnapshots(Arc::new(ChunkStore::new(
        Some(store.chunks_dir(&active.slug)),
        &registry,
    ))));
    commands.insert_resource(WorldClimate(Arc::new(crate::biome::ClimateMaps::for_seed(active.meta.seed))));
    commands.insert_resource(active.meta.mode);

    for e in &tasks {
        commands.entity(e).despawn();
    }
    for chunk in map.chunks.values_mut() {
        for e in [chunk.solid_entity.take(), chunk.water_entity.take()].into_iter().flatten() {
            commands.entity(e).despawn();
        }
    }
    *map = ChunkMap { needs_scan: true, ..ChunkMap::default() };

    // A world that's never been saved gets a bright, already-morning
    // starting time rather than the literal (and near-black) dawn instant
    // `WorldData::default()` would otherwise hand back - see
    // `sky::NEW_WORLD_START_TIME`'s own doc comment for why. An existing
    // save just missing this one field (predating the day/night cycle)
    // still resumes at literal dawn through `WorldData::default()`
    // unchanged - `world_data_exists` is what tells the two cases apart,
    // since both currently reach the same fallback value otherwise.
    // Normally already done when the world was opened from the menu; cheap and harmless to repeat.
    store.recover_autosave(&active.slug);
    let is_new_world = !store.world_data_exists(&active.slug);
    let mut data = store.load_data(&active.slug);
    // Entries naming things this world's mods don't define right now are set aside
    // (and written back on every save) rather than dropped - see `shelf.rs`.
    let (mut shelf, returned_items) = crate::shelf::split_unknown(&mut data, &registry, &items);
    if let Some(mob_registry) = &mobs.0 {
        crate::shelf::split_mobs(&mut data, mob_registry, &mut shelf);
    }
    commands.insert_resource(shelf);
    if is_new_world {
        data.time_of_day = NEW_WORLD_START_TIME;
    }
    let mut grouped: HashMap<IVec2, Vec<(IVec3, BlockId, u16, Ext)>> = HashMap::new();
    let mut edit_log: HashMap<IVec3, (BlockId, u16, Ext)> = HashMap::new();
    for edit in &data.edits {
        // Unknown block names (e.g. from a mod no longer installed) are
        // skipped rather than failing the whole load.
        let Ok(id) = registry.by_name(&edit.block) else { continue };
        let pos = IVec3::new(edit.x, edit.y, edit.z);
        let coord = IVec2::new(edit.x.div_euclid(CHUNK_SIZE), edit.z.div_euclid(CHUNK_SIZE));
        // A format-7 edit carries the whole state word; an older one only
        // knew the rotation axis.
        let word = edit.state.unwrap_or_else(|| with_axis(0, edit.axis));
        let ext: Ext = edit.ext.clone().map(Vec::into_boxed_slice);
        grouped.entry(coord).or_default().push((pos, id, word, ext.clone()));
        // EditLog needs the complete picture (old + new) from the start, not
        // just what this session adds - see its doc comment for why.
        edit_log.insert(pos, (id, word, ext));
    }
    commands.insert_resource(PendingEdits(grouped));
    commands.insert_resource(crate::curing::Curing(data.curing.iter().map(|c| (IVec3::new(c.x, c.y, c.z), c.places)).collect()));
    commands.insert_resource(EditLog(edit_log));

    let mut fluid_grouped: HashMap<IVec2, Vec<(IVec3, BlockId, u8)>> = HashMap::new();
    let mut original_fluids: HashMap<IVec2, Vec<FluidCell>> = HashMap::new();
    for cell in &data.fluids {
        let Ok(id) = registry.by_name(&cell.block) else { continue };
        let pos = IVec3::new(cell.x, cell.y, cell.z);
        let coord = IVec2::new(cell.x.div_euclid(CHUNK_SIZE), cell.z.div_euclid(CHUNK_SIZE));
        fluid_grouped.entry(coord).or_default().push((pos, id, cell.level));
        original_fluids.entry(coord).or_default().push(cell.clone());
    }
    commands.insert_resource(PendingFluids(fluid_grouped));
    commands.insert_resource(OriginalFluids(original_fluids));

    commands.insert_resource(AutosaveTimer::default());
    commands.insert_resource(FluidSaveCache::default());
    commands.insert_resource(FluidQueue::default());
    // Light is never loaded from the save (it's re-derived from the blocks),
    // so this only has to drop whatever the previous world left queued.
    commands.insert_resource(LightQueue::default());
    commands.insert_resource(DayNightClock { elapsed: data.time_of_day, day_count: data.day_count });

    restore_inventory(data.inventory.as_ref(), &mut hotbar, &mut inventory, &mut held, &items);
    // Stacks that were shelved while their mod was off and whose mod is back.
    let mut leftover_stacks: Vec<ItemStack> = Vec::new();
    for saved in &returned_items {
        if let Some(id) = items.by_name(&saved.block) {
            let stack = items.restore(id, saved.count, saved.quality);
            let left = give(&mut hotbar.slots, &mut inventory.slots, stack, items.max_stack(id));
            if left > 0 {
                leftover_stacks.push(ItemStack { count: left, ..stack });
            }
        }
    }
    known.0 = data.known_items.iter().filter_map(|name| items.by_name(name)).collect();
    let player_at = data.player.map_or(Vec3::ZERO, |p| Vec3::new(p.x, p.y, p.z));
    let dropped = data
        .items
        .iter()
        .filter_map(|item| {
            let id = items.by_name(&item.block)?;
            let stack = items.restore(id, item.count, item.quality);
            Some((stack, Vec3::new(item.x, item.y, item.z), item.age))
        })
        // No room in the pack: what came back lies on the ground by the player.
        .chain(leftover_stacks.into_iter().map(|stack| (stack, player_at, 0.0)))
        .collect();
    commands.insert_resource(LoadedItems(dropped));
    let (mob_registry, mut spawn_mobs) = mobs;
    if let Some(mob_registry) = mob_registry {
        for saved in &data.mobs {
            let Some(kind) = mob_registry.by_name(&saved.kind) else { continue };
            spawn_mobs.write(crate::mobs::SpawnMob { kind, pos: Vec3::new(saved.x, saved.y, saved.z), yaw: saved.yaw, state: saved.state.clone() });
        }
    }
    if let Some(entity_registry) = entity_registry {
        for saved in &data.entities {
            // A kind that no longer exists (a removed mod) is skipped.
            let Some(kind) = entity_registry.by_name(&saved.kind) else { continue };
            spawn_entities.write(SpawnEntity::at(kind, Vec3::new(saved.x, saved.y, saved.z), saved.yaw));
        }
    }

    if let Ok(mut player) = players.single_mut() {
        *player = Player::default();
        if let Some(saved) = data.player {
            player.pos = Vec3::new(saved.x, saved.y, saved.z);
            player.yaw = saved.yaw;
            player.pitch = saved.pitch;
            player.fly = saved.fly && active.meta.mode == GameMode::Creative;
            // Saved mid-death (quit from the death screen): come back alive
            // at spawn, as the Respawn button would have done. Whatever
            // was carried was already dropped, and saved, when they died.
            player.vitals = Vitals::restored(saved.health, saved.air);
            if player.vitals.is_dead() {
                player.vitals = Vitals::default();
                player.pos = Player::default().pos;
            } else {
                player.spawned = true;
            }
        }
    }
}

fn record_edits(mut events: EventReader<BlockSetEvent>, map: Res<ChunkMap>, mut log: ResMut<EditLog>) {
    for e in events.read() {
        // The cell's whole state word as it is now (its axis, a mod block's
        // states, ...), read from the world rather than carried on the event,
        // so no sender can forget some of it.
        log.0.insert(e.pos, (e.id, map.state_word(e.pos), map.extended_state(e.pos).map(|b| b.to_vec().into_boxed_slice())));
    }
}

/// Freezes an exposed lake surface in a biome where water freezes
/// (`biome::Biome::freezes_water`) - a water *source* block (not flowing
/// water; matches what actually forms a lake surface, not a stream) that
/// ends up with air directly above it converts straight to ice.
///
/// Checked directly off `BlockSetEvent` rather than a ticked queue like
/// `FluidQueue`: unlike fluid spread, this never has to cascade or
/// re-check further - freezing the top layer means whatever's beneath it
/// no longer has air contact at all, so one check per relevant event
/// (the changed position itself, for newly-placed/exposed water, and the
/// cell below it, for something that just stopped covering water) is the
/// whole rule.
///
/// Goes through the same `set_block` + a written `BlockSetEvent` a player
/// action would use, not `set_fluid_cell`'s player-edit-bypassing sibling -
/// this is a one-shot, irreversible transition (water never thaws back),
/// not a continuously re-derived value like fluid spread, so it doesn't
/// have fluid's reason to dodge `EditLog`. `record_edits` picks the
/// written event up for free, which is what makes a frozen cell survive a
/// reload with zero extra persistence code, the same way a player breaking
/// a block does.
fn freeze_exposed_water(
    mut params: ParamSet<(EventReader<BlockSetEvent>, EventWriter<BlockSetEvent>)>,
    mut map: ResMut<ChunkMap>,
    tables: Res<BlockTables>,
    world_gen: Res<WorldGen>,
) {
    let mut candidates = Vec::new();
    for e in params.p0().read() {
        candidates.push(e.pos);
        candidates.push(e.pos - IVec3::Y);
    }
    for pos in candidates {
        if let Some((prev, frozen)) = try_freeze_cell(&mut map, &tables.0, pos, |x, z| world_gen.0.biome_at(x, z)) {
            params.p1().write(BlockSetEvent { pos, id: frozen, prev });
        }
    }
}

/// The core "does this specific cell now qualify to freeze" check - see
/// `freeze_exposed_water`'s own doc comment for the full rule. Pure and
/// directly testable, the same "the system is a thin Bevy wrapper around a
/// plain function" split `process_fluid_updates`/`recompute_cell` already
/// use. Returns the previous block id (for the caller to build a
/// `BlockSetEvent` from, mirroring what `set_block` itself returns) if
/// this cell froze, `None` if it didn't qualify.
fn try_freeze_cell(
    map: &mut ChunkMap,
    tables: &Tables,
    pos: IVec3,
    biome_at: impl Fn(i32, i32) -> biome::Biome,
) -> Option<(BlockId, BlockId)> {
    // Only a fluid with something to freeze into (`freezes_to`): the cell's
    // own `frozen` entry is `ice` for plain water and `pebble@ice` for a
    // waterlogged pebble.
    // Still or flowing (a frozen river keeps its slope: the stored level
    // stays and the mesher draws the ice at that height), but not a
    // falling column.
    let frozen = tables.frozen[map.get_block(pos) as usize];
    if frozen == AIR || map.get_fluid_level(pos) == FLUID_FALLING {
        return None;
    }
    if map.get_block(pos + IVec3::Y) != AIR {
        return None; // not exposed to air
    }
    if !biome_at(pos.x, pos.z).freezes_water() {
        return None;
    }
    map.set_block_keep_level(pos, frozen).map(|prev| (prev, frozen))
}

/// Serializes the current `EditLog` + exact fluid state + player pose and
/// writes it to disk. Shared by `exit_world` and the periodic autosave -
/// the autosave writes on a background thread (`background`), so the
/// periodic save doesn't stall a frame on JSON and disk (see `persist`).
///
/// Fluid can't reuse `EditLog`'s sparse-diff-of-player-touches approach:
/// flowing/falling cells are the simulation's own writes, never routed
/// through `BlockSetEvent` (see `set_fluid_cell`'s doc comment), so nothing
/// incrementally tracks them the way `record_edits` tracks block edits.
/// Instead this scans every *currently loaded* chunk fresh, every time -
/// every fluid cell except sources the chunk was generated with, which its
/// snapshot (`snapshot.rs`) already restores - and only falls back to
/// `OriginalFluids`' untouched data for chunks the player didn't revisit
/// this session (those couldn't have changed, so there's nothing to
/// rescan; using the fresh scan there instead would just be "no fluid
/// data", silently forgetting them).
///
/// A chunk's fluid list is cached against its `version` (`FluidSaveCache`)
/// - rescanning every loaded chunk on every autosave cost a stall that
/// grew with every chunk visited in a session.
#[allow(clippy::too_many_arguments)]
fn write_save(
    store: &SaveStore,
    active: &ActiveWorld,
    log: &EditLog,
    registry: &BlockRegistry,
    tables: &Tables,
    map: &ChunkMap,
    original_fluids: &OriginalFluids,
    player: Option<&Player>,
    clock: &DayNightClock,
    carried: &CarriedState,
    cache: &mut FluidSaveCache,
    kind: SaveKind,
) {
    let edits = log
        .0
        .iter()
        .map(|(pos, (id, word, ext))| BlockEdit {
            x: pos.x,
            y: pos.y,
            z: pos.z,
            block: registry.def(*id).id.clone(),
            axis: 0,
            state: Some(*word),
            ext: ext.as_ref().map(|b| b.to_vec()),
        })
        .collect();

    let mut fluids = Vec::new();
    for (coord, chunk) in &map.chunks {
        let (Some(blocks), Some(levels)) = (&chunk.blocks, &chunk.state) else { continue };
        if !chunk.touched {
            continue;
        }
        if let Some((version, cells)) = cache.0.get(coord) {
            if *version == chunk.version {
                fluids.extend(cells.iter().cloned());
                continue;
            }
        }
        let cells = chunk_fluid_cells(*coord, blocks, levels, chunk.base_fluid.as_deref(), registry, tables);
        fluids.extend(cells.iter().cloned());
        cache.0.insert(*coord, (chunk.version, cells));
    }
    for (coord, saved) in &original_fluids.0 {
        if !map.chunks.contains_key(coord) {
            fluids.extend(saved.iter().cloned());
        }
    }

    let player = player.map(|p| PlayerSave {
        x: p.pos.x,
        y: p.pos.y,
        z: p.pos.z,
        yaw: p.yaw,
        pitch: p.pitch,
        fly: p.fly,
        health: p.vitals.health,
        air: p.vitals.air,
    });
    let (inventory, items, known_items, entities) = carried.snapshot();
    let mobs = carried.mobs();
    let data = WorldData {
        curing: Vec::new(),
        player,
        edits,
        fluids,
        time_of_day: clock.elapsed,
        day_count: clock.day_count,
        inventory: Some(inventory),
        items,
        known_items,
        entities,
        mobs,
        shelved_items: Vec::new(),
    };
    // What the game couldn't read when the world loaded (a mod that's off) goes
    // back into the file untouched.
    let mut data = data;
    crate::shelf::merge_into(&mut data, &carried.shelf);
    if let Some(curing) = &carried.curing {
        data.curing = curing.0.iter().map(|(p, &places)| CureSave { x: p.x, y: p.y, z: p.z, places }).collect();
        data.curing.sort_by_key(|c| (c.x, c.y, c.z));
    }
    persist(store.clone(), active.slug.clone(), data, kind);
}

/// What the player is carrying and what's lying on the ground - the parts of
/// a save that live outside the world module (`interact::Hotbar`,
/// `inventory::Inventory`, `items::DroppedItem`), gathered as one system
/// parameter so `autosave` and `exit_world` stay under Bevy's parameter
/// limit.
#[derive(SystemParam)]
pub struct CarriedState<'w, 's> {
    hotbar: Res<'w, Hotbar>,
    inventory: Res<'w, Inventory>,
    held: Res<'w, HeldStack>,
    known: Res<'w, KnownItems>,
    registry: Res<'w, ItemRegistry>,
    items: Query<'w, 's, &'static DroppedItem>,
    entities: Query<'w, 's, &'static WorldEntity, Without<BlockModel>>,
    entity_registry: Option<Res<'w, EntityRegistry>>,
    living: Query<'w, 's, &'static crate::mobs::Mob>,
    mob_registry: Option<Res<'w, crate::mobs::MobRegistry>>,
    shelf: Res<'w, crate::shelf::Shelf>,
    curing: Option<Res<'w, crate::curing::Curing>>,
}

impl CarriedState<'_, '_> {
    /// Every living mob worth keeping (ambient life just comes back).
    fn mobs(&self) -> Vec<MobSave> {
        let Some(registry) = &self.mob_registry else { return Vec::new() };
        self.living
            .iter()
            .filter(|m| m.alive())
            .filter_map(|m| {
                let def = registry.defs.get(m.kind)?;
                (def.category() != crate::mobs::def::Category::Ambient).then(|| MobSave {
                    kind: def.id.clone(),
                    x: m.body.pos.x,
                    y: m.body.pos.y,
                    z: m.body.pos.z,
                    yaw: m.yaw,
                    state: crate::mobs::tags::differences(m, def),
                })
            })
            .collect()
    }

    fn snapshot(&self) -> (InventorySave, Vec<DroppedItemSave>, Vec<String>, Vec<EntitySave>) {
        let registry = &*self.registry;
        let inventory = inventory_to_save(&self.hotbar, &self.inventory, &self.held, registry);
        let mut known: Vec<String> = self.known.0.iter().map(|&id| registry.def(id).id.clone()).collect();
        known.sort();
        let items = self
            .items
            .iter()
            .filter(|item| !item.stack.is_empty())
            .map(|item| DroppedItemSave {
                x: item.pos.x,
                y: item.pos.y,
                z: item.pos.z,
                block: registry.def(item.stack.id).id.clone(),
                count: item.stack.count,
                quality: item.stack.quality,
                age: item.age,
            })
            .collect();
        let entities = self
            .entity_registry
            .as_ref()
            .map(|reg| {
                self.entities
                    .iter()
                    .filter_map(|e| {
                        let def = reg.defs.get(e.kind)?;
                        Some(EntitySave { kind: def.id.clone(), x: e.pos.x, y: e.pos.y, z: e.pos.z, yaw: e.yaw })
                    })
                    .collect()
            })
            .unwrap_or_default();
        (inventory, items, known, entities)
    }
}

/// A loaded chunk's fluid state as saved: every fluid cell except sources
/// the chunk was generated with (`base_fluid`), which its snapshot already
/// restores.
fn chunk_fluid_cells(
    coord: IVec2,
    blocks: &[BlockId],
    states: &[u16],
    base_fluid: Option<&[u64]>,
    registry: &BlockRegistry,
    tables: &Tables,
) -> Vec<FluidCell> {
    let mut cells = Vec::new();
    for z in 0..CS {
        for x in 0..CS {
            for y in 0..H {
                let idx = block_index(x, y, z);
                let id = blocks[idx];
                let level = level_of(states[idx]);
                if !tables.holds_level(id, level) {
                    continue;
                }
                if base_fluid.is_some_and(|bits| bits[idx / 64] >> (idx % 64) & 1 == 1) {
                    continue; // as generated: restored from the snapshot
                }
                cells.push(FluidCell {
                    x: coord.x * CHUNK_SIZE + x as i32,
                    y: y as i32,
                    z: coord.y * CHUNK_SIZE + z as i32,
                    block: registry.def(id).id.clone(),
                    level,
                });
            }
        }
    }
    cells
}

/// Each chunk's saved fluid cells, as of the chunk `version` they were
/// scanned at - see `write_save`.
#[derive(Resource, Default)]
struct FluidSaveCache(HashMap<IVec2, (u32, Vec<FluidCell>)>);

/// Which file a save goes to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum SaveKind {
    /// The world's real save (`data.json`): leaving the world, or the emergency save when the game
    /// is closed. Written before returning, and it deletes the recovery snapshot, which it outdates.
    Real,
    /// The crash-recovery snapshot (`autosave.json`), written on a background thread.
    Autosave,
}

/// Writes a world's data. Writes are numbered in the order their data was taken and serialized
/// behind one lock. A snapshot older than a real save that has already landed is dropped, so a
/// slow background autosave can never land after a real save and be mistaken for a crash's
/// leftovers (it would be newer than `data.json` and bring back older state); a real save also
/// removes the snapshot while it still holds the lock, so one that landed first is cleaned up.
fn persist(store: SaveStore, slug: String, data: WorldData, kind: SaveKind) {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    static LAST_REAL: std::sync::Mutex<u64> = std::sync::Mutex::new(0);
    let seq = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let write = move || {
        let mut last = LAST_REAL.lock().unwrap_or_else(|e| e.into_inner());
        if seq < *last {
            return;
        }
        match kind {
            SaveKind::Real => {
                match store.save_data(&slug, &data) {
                    Ok(()) => store.delete_autosave(&slug),
                    Err(e) => warn!("couldn't save world {slug}: {e}"),
                }
                *last = seq;
            }
            SaveKind::Autosave => {
                if let Err(e) = store.save_autosave(&slug, &data) {
                    warn!("couldn't write the autosave for {slug}: {e}");
                }
            }
        }
    };
    match kind {
        SaveKind::Autosave => bevy::tasks::IoTaskPool::get().spawn(async move { write() }).detach(),
        SaveKind::Real => write(),
    }
}

#[allow(clippy::too_many_arguments)]
fn autosave(
    time: Res<Time>,
    mut timer: ResMut<AutosaveTimer>,
    options: Res<AutosaveOptions>,
    store: Res<SaveStore>,
    active: Res<ActiveWorld>,
    log: Res<EditLog>,
    registry: Res<BlockRegistry>,
    tables: Res<BlockTables>,
    map: Res<ChunkMap>,
    original_fluids: Res<OriginalFluids>,
    players: Query<&Player>,
    clock: Res<DayNightClock>,
    carried: CarriedState,
    mut cache: ResMut<FluidSaveCache>,
) {
    if !options.enabled {
        timer.0 = 0.0;
        return;
    }
    timer.0 += time.delta_secs();
    if timer.0 < options.interval_secs() {
        return;
    }
    timer.0 = 0.0;
    write_save(
        &store,
        &active,
        &log,
        &registry,
        &tables.0,
        &map,
        &original_fluids,
        players.single().ok(),
        &clock,
        &carried,
        &mut cache,
        SaveKind::Autosave,
    );
}

/// The game is closing (the window's close button, or anything else that ends the app) while a
/// world is still open, so `OnExit(InGame)` will never run: save the world for real, right now.
/// Without this the only thing that survived was whatever the last autosave caught.
#[allow(clippy::too_many_arguments)]
fn emergency_save(
    mut exits: EventReader<AppExit>,
    store: Res<SaveStore>,
    active: Res<ActiveWorld>,
    log: Res<EditLog>,
    registry: Res<BlockRegistry>,
    tables: Res<BlockTables>,
    map: Res<ChunkMap>,
    original_fluids: Res<OriginalFluids>,
    players: Query<&Player>,
    clock: Res<DayNightClock>,
    carried: CarriedState,
    mut cache: ResMut<FluidSaveCache>,
) {
    if exits.read().next().is_none() {
        return;
    }
    write_save(
        &store,
        &active,
        &log,
        &registry,
        &tables.0,
        &map,
        &original_fluids,
        players.single().ok(),
        &clock,
        &carried,
        &mut cache,
        SaveKind::Real,
    );
}

/// `OnExit(AppState::InGame)`: persist this session's edits and player pose,
/// then despawn the chunk world's render entities. Without this, whatever
/// shows after leaving (the main menu, most commonly, since its own UI is
/// intentionally semi-transparent/not full-bleed) kept rendering a frozen
/// snapshot of the world just left instead of the plain sky-colour backdrop
/// menus are supposed to have — `enter_world` only ever cleaned this up on
/// the *next* world load, leaving a gap for however long the player sat at
/// the menu in between.
#[allow(clippy::too_many_arguments)]
fn exit_world(
    mut commands: Commands,
    store: Res<SaveStore>,
    active: Res<ActiveWorld>,
    log: Res<EditLog>,
    registry: Res<BlockRegistry>,
    tables: Res<BlockTables>,
    original_fluids: Res<OriginalFluids>,
    players: Query<&Player>,
    mut map: ResMut<ChunkMap>,
    tasks: Query<Entity, Or<(With<GenTask>, With<MeshTask>)>>,
    clock: Res<DayNightClock>,
    carried: CarriedState,
    mut cache: ResMut<FluidSaveCache>,
) {
    write_save(
        &store,
        &active,
        &log,
        &registry,
        &tables.0,
        &map,
        &original_fluids,
        players.single().ok(),
        &clock,
        &carried,
        &mut cache,
        SaveKind::Real,
    );
    cache.0.clear();

    for e in &tasks {
        commands.entity(e).despawn();
    }
    for chunk in map.chunks.values_mut() {
        for e in [chunk.solid_entity.take(), chunk.water_entity.take()].into_iter().flatten() {
            commands.entity(e).despawn();
        }
    }
    *map = ChunkMap::default();
}

/// Figures out what to generate/mesh/unload. Cheap (a few hundred map hits)
/// and only runs when something changed.
#[allow(clippy::too_many_arguments)]
fn stream_chunks(
    mut commands: Commands,
    mut map: ResMut<ChunkMap>,
    settings: Res<WorldSettings>,
    tables: Res<BlockTables>,
    gen: Res<WorldGen>,
    snapshots: Res<ChunkSnapshots>,
    climate: Res<WorldClimate>,
    players: Query<&Player>,
) {
    let Ok(player) = players.single() else { return };
    let pc = ChunkMap::chunk_coord(player.pos.x.floor() as i32, player.pos.z.floor() as i32);
    if map.last_player_chunk != Some(pc) {
        map.last_player_chunk = Some(pc);
        map.needs_scan = true;
    }
    if !map.needs_scan {
        return;
    }
    map.needs_scan = false;

    let r = settings.render_distance;
    let rd = r + 1; // data radius: one ring beyond meshes for padded shells
    let pool = AsyncComputeTaskPool::get();

    let mut gen_candidates: Vec<(i32, IVec2)> = Vec::new();
    let mut mesh_candidates: Vec<(i32, IVec2)> = Vec::new();

    for dz in -rd..=rd {
        for dx in -rd..=rd {
            let d2 = dx * dx + dz * dz;
            if d2 > rd * rd + 1 {
                continue;
            }
            let coord = pc + IVec2::new(dx, dz);
            match map.chunks.get(&coord) {
                None => gen_candidates.push((d2, coord)),
                Some(c) if c.blocks.is_some() && !c.meshing => {
                    let want = (!c.meshed && d2 <= r * r + 1) || (c.meshed && c.dirty);
                    if want && map.neighbors_ready(coord) {
                        mesh_candidates.push((d2, coord));
                    }
                }
                _ => {}
            }
        }
    }

    gen_candidates.sort_by_key(|(d2, _)| *d2);
    for (_, coord) in gen_candidates {
        if map.gen_in_flight >= MAX_GEN_TASKS {
            break;
        }
        map.chunks.insert(coord, Chunk::default());
        map.gen_in_flight += 1;
        let gen = gen.0.clone();
        let snapshots = snapshots.0.clone();
        let task = pool.spawn(async move { snapshots.load_or_generate(&gen, coord.x, coord.y) });
        commands.spawn(GenTask { coord, task });
    }

    mesh_candidates.sort_by_key(|(d2, _)| *d2);
    for (_, coord) in mesh_candidates {
        if map.mesh_in_flight >= MAX_MESH_TASKS {
            break;
        }
        let padded = map.build_padded(coord);
        let chunk = map.chunks.get_mut(&coord).unwrap();
        chunk.meshing = true;
        chunk.dirty = false;
        let version = chunk.version;
        map.mesh_in_flight += 1;
        let tables = tables.0.clone();
        let climate = climate.0.clone();
        let chunk_origin = (coord.x * CHUNK_SIZE, coord.y * CHUNK_SIZE);
        let task = pool.spawn(async move { mesh_chunk(&padded, &tables, &climate, chunk_origin) });
        commands.spawn(MeshTask { coord, version, task });
    }

    // Drop far meshes (block data is kept, so edits survive roaming).
    let unload_r2 = (r + 2) * (r + 2);
    let mut to_despawn: Vec<Entity> = Vec::new();
    for (coord, chunk) in map.chunks.iter_mut() {
        if !chunk.meshed {
            continue;
        }
        let d = *coord - pc;
        if d.x * d.x + d.y * d.y > unload_r2 {
            to_despawn.extend(chunk.solid_entity.take());
            to_despawn.extend(chunk.water_entity.take());
            chunk.meshed = false;
        }
    }
    for e in to_despawn {
        commands.entity(e).despawn();
    }
}

fn collect_gen_tasks(
    mut commands: Commands,
    mut map: ResMut<ChunkMap>,
    mut pending: ResMut<PendingEdits>,
    mut pending_fluids: ResMut<PendingFluids>,
    tables: Res<BlockTables>,
    mut lights: ResMut<LightQueue>,
    mut tasks: Query<(Entity, &mut GenTask)>,
) {
    // Taking in a finished chunk (applying its edits, seeding its light)
    // runs on the main thread; several landing together used to cost a
    // visible hitch, so past this much time in a frame the rest wait for
    // the next one.
    let start = std::time::Instant::now();
    for (entity, mut gen_task) in &mut tasks {
        if start.elapsed() >= COLLECT_TIME_BUDGET {
            break;
        }
        let Some(generated) = block_on(future::poll_once(&mut gen_task.task)) else {
            continue;
        };
        commands.entity(entity).despawn();
        map.gen_in_flight -= 1;
        map.needs_scan = true;
        if map.chunks.get_mut(&gen_task.coord).is_none() {
            continue; // world was exited/switched while this chunk was generating
        }
        let chunk = map.chunks.get_mut(&gen_task.coord).unwrap();
        let mut base_fluid = vec![0u64; generated.blocks.len().div_ceil(64)];
        for (i, &id) in generated.blocks.iter().enumerate() {
            if tables.0.holds_level(id, generated.fluid[i]) {
                base_fluid[i / 64] |= 1 << (i % 64);
            }
        }
        chunk.base_fluid = Some(base_fluid);
        chunk.blocks = Some(generated.blocks);
        chunk.state = Some(generated.fluid.iter().zip(&generated.axis).map(|(&f, &a)| pack_state(f, a)).collect());
        chunk.light = Some(match &chunk.blocks {
            Some(blocks) if tables.0.custom_light => crate::light::initial_sky(&tables.0, blocks),
            _ => generated.light,
        });
        // Re-apply any saved edits for this chunk on top of the fresh terrain.
        if let Some(edits) = pending.0.remove(&gen_task.coord) {
            for (pos, id, word, ext) in edits {
                map.set_block(pos, id);
                map.set_state_word_raw(pos, word);
                map.set_extended_raw(pos, ext);
            }
        }
        // Re-apply this chunk's exact saved fluid state - id *and* level,
        // straight from disk, no simulation involved. This restores every
        // fluid cell (not just sources a player placed - flowing/falling
        // cells the simulation spread into are just as real here), so a
        // reload never needs to re-derive anything, only place it back.
        //
        // Only onto a chunk restored from its snapshot, though: fluid saved
        // over terrain that has since been generated anew (a world from
        // before snapshots existed, played on a changed generator) would
        // put the old terrain's seas and rivers back over the new land.
        let fluids = pending_fluids.0.remove(&gen_task.coord).filter(|_| generated.restored);
        if let Some(fluids) = fluids {
            for (pos, id, level) in fluids {
                map.set_block(pos, id);
                map.set_fluid_level_raw(pos, level);
            }
        }
        // Last, so it sees the chunk's final blocks - the generator's sky
        // column pass ran before any of the edits above were reapplied, and
        // an edit that opened or sealed a column has to be picked up.
        seed_new_chunk(&map, &tables.0, gen_task.coord, &mut lights);
    }
}

/// How many chunks beyond the render distance a chunk's data stays in
/// memory once its mesh is gone (meshes go at `render_distance + 2`) -
/// enough slack that walking back and forth across a boundary doesn't
/// unload and reload the same chunks over and over.
pub const UNLOAD_MARGIN: i32 = 4;

/// Drops far-away chunks' data from memory. A chunk is ~10 bytes a cell,
/// over half a megabyte at the full world height, and every visited chunk
/// used to stay loaded for the whole session.
///
/// Unloading puts a chunk back exactly where a chunk not yet visited this
/// session already is, so it reuses that path rather than adding one: its
/// terrain is its snapshot on disk; its edits stay in `EditLog` (what gets
/// saved) and go back into `PendingEdits` (what's reapplied when it loads);
/// its fluid goes into `OriginalFluids` (saved for chunks that aren't
/// loaded) and `PendingFluids` (reapplied on load). Only chunks with a
/// snapshot are unloaded - without one, coming back would generate the
/// chunk anew, and saved fluid isn't reapplied onto freshly generated
/// terrain (`collect_gen_tasks`).
#[allow(clippy::too_many_arguments)]
fn unload_far_chunks(
    mut map: ResMut<ChunkMap>,
    settings: Res<WorldSettings>,
    snapshots: Res<ChunkSnapshots>,
    log: Res<EditLog>,
    registry: Res<BlockRegistry>,
    tables: Res<BlockTables>,
    mut pending: ResMut<PendingEdits>,
    mut pending_fluids: ResMut<PendingFluids>,
    mut original_fluids: ResMut<OriginalFluids>,
    mut cache: ResMut<FluidSaveCache>,
    players: Query<&Player>,
    mut last: Local<Option<IVec2>>,
    mut retry: Local<bool>,
) {
    let Ok(player) = players.single() else { return };
    let pc = ChunkMap::chunk_coord(player.pos.x.floor() as i32, player.pos.z.floor() as i32);
    // Only when the player crosses into another chunk - or when a far chunk
    // last time was only *temporarily* in the way (still generating or
    // meshing, or its mesh not dropped yet). Without the retry, a chunk
    // that happened to be busy at that one moment stayed loaded until the
    // player next changed chunk.
    if *last == Some(pc) && !*retry {
        return;
    }
    *last = Some(pc);
    *retry = false;

    let far = settings.render_distance + UNLOAD_MARGIN;
    let mut gone = Vec::new();
    for (coord, chunk) in &map.chunks {
        let d = *coord - pc;
        if d.x * d.x + d.y * d.y <= far * far {
            continue;
        }
        let busy = chunk.blocks.is_none()
            || chunk.meshing
            || chunk.meshed
            || chunk.solid_entity.is_some()
            || chunk.water_entity.is_some();
        if busy {
            *retry = true;
        } else if snapshots.0.has_snapshot(coord.x, coord.y) {
            gone.push(*coord);
        }
    }
    if gone.is_empty() {
        return;
    }

    for coord in &gone {
        let chunk = map.chunks.remove(coord).unwrap();
        cache.0.remove(coord);
        // An untouched chunk's only fluid is what its snapshot restores.
        let cells = match (chunk.touched, &chunk.blocks, &chunk.state) {
            (true, Some(blocks), Some(levels)) => {
                chunk_fluid_cells(*coord, blocks, levels, chunk.base_fluid.as_deref(), &registry, &tables.0)
            }
            _ => Vec::new(),
        };
        let reapply: Vec<(IVec3, BlockId, u8)> = cells
            .iter()
            .filter_map(|c| Some((IVec3::new(c.x, c.y, c.z), registry.by_name(&c.block).ok()?, c.level)))
            .collect();
        if cells.is_empty() {
            original_fluids.0.remove(coord);
            pending_fluids.0.remove(coord);
        } else {
            original_fluids.0.insert(*coord, cells);
            pending_fluids.0.insert(*coord, reapply);
        }
        pending.0.remove(coord);
    }
    let gone: std::collections::HashSet<IVec2> = gone.into_iter().collect();
    for (pos, (id, word, ext)) in &log.0 {
        let coord = ChunkMap::chunk_coord(pos.x, pos.z);
        if gone.contains(&coord) {
            pending.0.entry(coord).or_default().push((*pos, *id, *word, ext.clone()));
        }
    }
    map.needs_scan = true;
}

fn collect_mesh_tasks(
    mut commands: Commands,
    mut map: ResMut<ChunkMap>,
    mut meshes: ResMut<Assets<Mesh>>,
    materials: Res<ChunkMaterials>,
    mut tasks: Query<(Entity, &mut MeshTask)>,
    mut meshed_events: EventWriter<ChunkMeshedEvent>,
) {
    for (entity, mut mesh_task) in &mut tasks {
        let Some(data) = block_on(future::poll_once(&mut mesh_task.task)) else {
            continue;
        };
        commands.entity(entity).despawn();
        map.mesh_in_flight -= 1;
        map.needs_scan = true;
        let coord = mesh_task.coord;
        let Some(chunk) = map.chunks.get_mut(&coord) else { continue };
        chunk.meshing = false;
        chunk.meshed = true;
        if chunk.version != mesh_task.version {
            chunk.dirty = true; // edited while meshing; apply now, remesh after
        }

        // Replace existing chunk entities with the fresh geometry.
        for old in [chunk.solid_entity.take(), chunk.water_entity.take()].into_iter().flatten() {
            commands.entity(old).despawn();
        }
        let origin = Transform::from_xyz(
            (coord.x * CHUNK_SIZE) as f32,
            0.0,
            (coord.y * CHUNK_SIZE) as f32,
        );
        for (bucket, material, slot) in [
            (data.solid, &materials.solid, &mut chunk.solid_entity),
            (data.water, &materials.water, &mut chunk.water_entity),
        ] {
            if bucket.is_empty() {
                continue;
            }
            let mesh = crate::render::bucket_to_mesh(bucket);
            *slot = Some(
                commands
                    .spawn((Mesh3d(meshes.add(mesh)), MeshMaterial3d(material.clone()), origin))
                    .id(),
            );
        }
        meshed_events.write(ChunkMeshedEvent(coord));
    }
}

/// `exit_world`, which saves the world on leaving it. Anything that tears
/// down state the save reads (`items::despawn_items`) runs after this.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct WorldSaveSet;

pub struct WorldPlugin;

impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        if !app.world().contains_resource::<WorldSettings>() {
            app.insert_resource(WorldSettings::default());
        }
        if !app.world().contains_resource::<SaveStore>() {
            app.insert_resource(SaveStore::default());
        }
        if !app.world().contains_resource::<GameMode>() {
            app.insert_resource(GameMode::default());
        }
        let autosave_options = autosave_options_for(app);
        app.insert_resource(BlockRegistry::with_defaults())
            .insert_resource(default_painters())
            .insert_resource(ChunkMap { needs_scan: true, ..ChunkMap::default() })
            .init_resource::<EditLog>()
            .init_resource::<Hotbar>()
            .init_resource::<Inventory>()
            .init_resource::<HeldStack>()
            .init_resource::<KnownItems>()
            .init_resource::<LoadedItems>()
            .init_resource::<PendingEdits>()
            .init_resource::<PendingFluids>()
            .init_resource::<OriginalFluids>()
            .init_resource::<FluidSaveCache>()
            .init_resource::<AutosaveTimer>()
            .insert_resource(autosave_options)
            .init_resource::<FluidQueue>()
            // `LightPlugin` owns the light systems, but `collect_gen_tasks`
            // (here) seeds the queue, so the resource has to exist even in a
            // headless harness that only registers `WorldPlugin` - same
            // reason `DayNightClock` is initialized in both places.
            .init_resource::<LightQueue>()
            .init_resource::<DayNightClock>()
            .init_resource::<TextureReport>()
            .init_resource::<crate::shelf::Shelf>()
            .init_resource::<InstalledMods>()
            .init_resource::<LoadedContent>()
            .init_resource::<ContentOk>()
            .init_resource::<MenuNotice>()
            .add_event::<SpawnEntity>()
            .add_event::<crate::mobs::SpawnMob>()
            .add_event::<BlockSetEvent>()
            .add_event::<ChunkMeshedEvent>()
            .add_systems(Startup, compile_content)
            .add_systems(
                OnEnter(AppState::InGame),
                (
                    apply_world_mods.in_set(WorldContentSet),
                    enter_world.in_set(EnterWorldSet),
                )
                    .chain(),
            )
            // Never save a world that didn't open (`apply_world_mods` refused it): its
            // chunks aren't loaded, and writing the stale map over its save would
            // destroy it.
            .add_systems(OnExit(AppState::InGame), exit_world.in_set(WorldSaveSet).run_if(world_content_ok))
            .add_systems(
                Update,
                (collect_gen_tasks, collect_mesh_tasks)
                    .chain()
                    .in_set(ChunkPipelineSet::Collect)
                    .run_if(resource_exists::<ChunkMaterials>),
            )
            .add_systems(
                Update,
                refresh_content_live
                    .in_set(LiveContentSet)
                    .before(ChunkPipelineSet::Stream)
                    .run_if(in_state(AppState::InGame).and(resource_exists::<crate::packs::EffectiveLayers>).and(resource_exists::<ChunkMaterials>)),
            )
            .add_systems(
                Update,
                stream_chunks
                    .in_set(ChunkPipelineSet::Stream)
                    .after(ChunkPipelineSet::Collect)
                    .run_if(resource_exists::<ChunkMaterials>.and(in_state(AppState::InGame))),
            )
            .add_systems(
                Update,
                unload_far_chunks
                    .after(stream_chunks)
                    .after(record_edits)
                    .run_if(resource_exists::<ChunkMaterials>.and(in_state(AppState::InGame))),
            )
            .add_systems(
                Last,
                emergency_save.run_if(
                    in_state(AppState::InGame).and(world_content_ok).and(resource_exists::<WorldGen>).and(resource_exists::<ActiveWorld>),
                ),
            )
            .add_systems(
                Update,
                (record_edits, autosave, freeze_exposed_water)
                    .run_if(in_state(AppState::InGame).and(world_content_ok).and(resource_exists::<WorldGen>)),
            )
            .add_systems(
                Update,
                (enqueue_fluid_updates, process_fluid_updates)
                    .chain()
                    .after(collect_mesh_tasks)
                    .run_if(resource_exists::<ChunkMaterials>.and(in_state(AppState::InGame))),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::states::DEFAULT_STATE;
    use crate::blocks::BlockRegistry;

    fn empty_chunk() -> Chunk {
        Chunk {
            blocks: Some(vec![AIR; CS * CS * H]),
            state: Some(vec![DEFAULT_STATE; CS * CS * H]),
            light: Some(vec![LightCell::DARK; CS * CS * H]),
            ..Chunk::default()
        }
    }

    fn setup() -> (BlockId, BlockId, Arc<Tables>, ChunkMap) {
        let mut reg = BlockRegistry::with_defaults();
        let atlas = crate::atlas::build_atlas(&crate::atlas::default_painters());
        let water = reg.id("water");
        let stone = reg.id("stone");
        let tables = reg.compile(&atlas.indices, atlas.tile_size);
        let map = ChunkMap { chunks: HashMap::from([(IVec2::ZERO, empty_chunk())]), ..ChunkMap::default() };
        (water, stone, tables, map)
    }

    /// Fills an entire horizontal layer solid, so lateral-spread tests
    /// aren't accidentally also exercising the (separately tested) falling
    /// behaviour just because the synthetic chunk has no ground.
    fn fill_floor(map: &mut ChunkMap, y: i32, id: BlockId) {
        let blocks = map.chunks.get_mut(&IVec2::ZERO).unwrap().blocks.as_mut().unwrap();
        for z in 0..CS {
            for x in 0..CS {
                blocks[block_index(x, y as usize, z)] = id;
            }
        }
    }

    /// Drives the same relaxation `process_fluid_updates` runs, until the
    /// queue empties, bailing out instead of hanging if something regresses
    /// into an infinite oscillation.
    fn drain(map: &mut ChunkMap, tables: &Tables, seed: IVec3) {
        let mut queue = VecDeque::from([seed]);
        let mut guard = 0;
        while let Some(pos) = queue.pop_front() {
            recompute_cell(map, tables, pos, &mut queue);
            guard += 1;
            assert!(guard < 50_000, "fluid recompute did not converge");
        }
    }

    fn pebble_id() -> BlockId {
        BlockRegistry::with_defaults().id("pebble")
    }

    fn variant(tables: &Tables, block: BlockId, layer: BlockId) -> BlockId {
        *tables.variants.get(&(block, layer)).expect("no such variant")
    }

    #[test]
    fn water_flowing_into_a_pebble_waterlogs_it_instead_of_washing_it_away() {
        let (water, stone, tables, mut map) = setup();
        let pebble = pebble_id();
        let wet = variant(&tables, pebble, water);
        fill_floor(&mut map, 9, stone);
        let source = IVec3::new(4, 10, 4);
        let at = IVec3::new(5, 10, 4);
        map.set_fluid_cell(source, water, FLUID_SOURCE);
        map.set_block(at, pebble);

        drain(&mut map, &tables, at);
        // One cell, two tags: still a pebble, now also holding water.
        assert_eq!(map.get_block(at), wet, "the pebble should have been waterlogged");
        assert_eq!(tables.base_of[wet as usize], pebble);
        assert_eq!(tables.layer_of[wet as usize], water);
        assert_eq!(map.get_fluid_level(at), 1);
        // The water carries on past it like any other water cell.
        drain(&mut map, &tables, IVec3::new(6, 10, 4));
        assert_eq!(map.get_block(IVec3::new(6, 10, 4)), water, "water never got past the waterlogged pebble");
    }

    #[test]
    fn a_waterlogged_pebble_dries_back_to_a_bare_pebble() {
        let (water, stone, tables, mut map) = setup();
        let pebble = pebble_id();
        let wet = variant(&tables, pebble, water);
        fill_floor(&mut map, 9, stone);
        let source = IVec3::new(4, 10, 4);
        let at = IVec3::new(5, 10, 4);
        map.set_fluid_cell(source, water, FLUID_SOURCE);
        map.set_block(at, pebble);
        drain(&mut map, &tables, at);
        assert_eq!(map.get_block(at), wet);

        map.set_fluid_cell(source, AIR, FLUID_SOURCE);
        drain(&mut map, &tables, at);
        assert_eq!(map.get_block(at), pebble, "the pebble should survive its water drying up");
    }

    #[test]
    fn only_waterloggable_blocks_hold_water_everything_else_is_overwritten_or_blocks_it() {
        let (water, stone, tables, _map) = setup();
        let reg = BlockRegistry::with_defaults();
        assert_eq!(fluid_host(&tables, reg.id("pebble"), water), Some(variant(&tables, reg.id("pebble"), water)));
        assert_eq!(fluid_host(&tables, reg.id("twig"), water), Some(variant(&tables, reg.id("twig"), water)));
        assert_eq!(fluid_host(&tables, AIR, water), Some(water));
        assert_eq!(fluid_host(&tables, stone, water), None, "water can't enter stone");
        // Not a fluid cell holding water: a frozen pebble blocks it.
        let frozen = variant(&tables, reg.id("pebble"), reg.id("ice"));
        assert_eq!(fluid_host(&tables, frozen, water), None);
        assert!(!tables.fluid[frozen as usize], "ice isn't a fluid");
    }

    #[test]
    fn a_waterfall_landing_on_a_pebble_waterlogs_it_and_spreads_from_it() {
        let (water, stone, tables, mut map) = setup();
        let pebble = pebble_id();
        let wet = variant(&tables, pebble, water);
        fill_floor(&mut map, 9, stone);
        map.set_block(IVec3::new(8, 10, 8), pebble);
        for y in 11..14 {
            map.set_fluid_cell(IVec3::new(8, y, 8), water, FLUID_FALLING);
        }
        map.set_fluid_cell(IVec3::new(8, 14, 8), water, FLUID_SOURCE);
        drain(&mut map, &tables, IVec3::new(8, 10, 8));
        drain(&mut map, &tables, IVec3::new(9, 10, 8));
        assert_eq!(map.get_block(IVec3::new(8, 10, 8)), wet, "the fall should land in the pebble's cell");
        assert_eq!(map.get_block(IVec3::new(9, 10, 8)), water, "it never spread off the waterlogged pebble");
        assert_eq!(map.get_block(IVec3::new(9, 11, 8)), AIR, "mid-fall must stay dry");
    }

    #[test]
    fn a_waterlogged_block_is_wet_and_a_dry_one_is_not() {
        let (water, stone, tables, mut map) = setup();
        let pebble = pebble_id();
        fill_floor(&mut map, 9, stone);
        let under = IVec3::new(4, 10, 4);
        let dry = IVec3::new(8, 10, 8);
        map.set_block(under, variant(&tables, pebble, water));
        map.set_block(dry, pebble);
        assert!(map.is_wet(&tables, under), "a waterlogged pebble should swim like water");
        assert!(!map.is_wet(&tables, dry), "a pebble on dry ground isn't underwater");
        assert!(!map.is_wet(&tables, IVec3::new(2, 10, 2)));
    }

    #[test]
    fn a_waterlogged_pebble_source_freezes_into_a_frozen_pebble() {
        let noise = biome::ClimateMaps::for_seed(1);
        let pos = find_biome_column(&noise, biome::Biome::Snow);
        let (water, ice, _stone, tables, mut map) = freeze_setup(pos);
        let pebble = pebble_id();
        let (wet, frozen) = (variant(&tables, pebble, water), variant(&tables, pebble, ice));
        map.set_fluid_cell(pos, wet, FLUID_SOURCE);

        let result = try_freeze_cell(&mut map, &tables, pos, |x, z| biome::region_biome_at(&noise, x, z));

        assert_eq!(result, Some((wet, frozen)));
        assert_eq!(map.get_block(pos), frozen);
        assert_eq!(tables.base_of[frozen as usize], pebble, "still a pebble");
        assert_eq!(tables.layer_of[frozen as usize], ice, "now held in ice");
    }

    #[test]
    fn two_sources_either_side_of_a_gap_makes_the_gap_a_source() {
        let (water, stone, tables, mut map) = setup();
        fill_floor(&mut map, 9, stone);
        let a = IVec3::new(4, 10, 4);
        let gap = IVec3::new(5, 10, 4);
        let b = IVec3::new(6, 10, 4);
        map.set_fluid_cell(a, water, FLUID_SOURCE);
        map.set_fluid_cell(b, water, FLUID_SOURCE);

        drain(&mut map, &tables, gap);

        assert_eq!(map.get_block(gap), water);
        assert_eq!(map.get_fluid_level(gap), FLUID_SOURCE);
    }

    #[test]
    fn a_single_source_neighbour_stays_flowing_not_a_source() {
        let (water, stone, tables, mut map) = setup();
        fill_floor(&mut map, 9, stone);
        let a = IVec3::new(4, 10, 4);
        let next = IVec3::new(5, 10, 4);
        map.set_fluid_cell(a, water, FLUID_SOURCE);

        drain(&mut map, &tables, next);

        assert_eq!(map.get_block(next), water);
        assert_eq!(map.get_fluid_level(next), 1);
    }

    #[test]
    fn waterfall_over_open_space_lands_before_spreading_sideways() {
        let (water, _stone, tables, mut map) = setup();
        let source = IVec3::new(5, 10, 4);
        map.set_fluid_cell(source, water, FLUID_SOURCE);

        drain(&mut map, &tables, source + IVec3::NEG_Y);

        // Straight down to the floor: fully fluid.
        for y in 0..10 {
            assert_eq!(map.get_block(IVec3::new(5, y, 4)), water, "column not fluid at y={y}");
        }
        // Mid-fall, one block sideways: must stay dry — a falling segment
        // over open space is not a lateral supply until it lands, or this
        // would flood a whole sheet instead of a narrow waterfall.
        for y in 1..9 {
            assert_eq!(map.get_block(IVec3::new(6, y, 4)), AIR, "unexpected sideways leak at y={y}");
        }
        // Only at the floor does it spread outward.
        assert_eq!(map.get_block(IVec3::new(6, 0, 4)), water);
    }

    #[test]
    fn flowing_water_dries_up_once_its_source_is_removed() {
        let (water, stone, tables, mut map) = setup();
        fill_floor(&mut map, 9, stone);
        let source = IVec3::new(4, 10, 4);
        let next = IVec3::new(5, 10, 4);
        map.set_fluid_cell(source, water, FLUID_SOURCE);
        drain(&mut map, &tables, next);
        assert_eq!(map.get_block(next), water);

        // Remove the source directly (bypassing set_block/BlockSetEvent, the
        // same way the simulation itself writes) and re-run the relaxation
        // the way `enqueue_fluid_updates` would after a real break event.
        map.set_fluid_cell(source, AIR, FLUID_SOURCE);
        drain(&mut map, &tables, next);

        assert_eq!(map.get_block(next), AIR);
    }

    fn freeze_setup(pos: IVec3) -> (BlockId, BlockId, BlockId, Arc<Tables>, ChunkMap) {
        let mut reg = BlockRegistry::with_defaults();
        let atlas = crate::atlas::build_atlas(&crate::atlas::default_painters());
        let tables = reg.compile(&atlas.indices, atlas.tile_size);
        let water = reg.id("water");
        let ice = reg.id("ice");
        let stone = reg.id("stone");
        // Load whichever chunk `pos` actually falls in - `find_biome_column`
        // below searches far and wide (region patches are hundreds of
        // blocks across, so a single chunk isn't big enough to reliably
        // contain both biomes), so this can't just always be `IVec2::ZERO`
        // the way the fluid tests' `setup()` gets away with.
        let coord = IVec2::new(pos.x.div_euclid(CHUNK_SIZE), pos.z.div_euclid(CHUNK_SIZE));
        let map = ChunkMap { chunks: HashMap::from([(coord, empty_chunk())]), ..ChunkMap::default() };
        (water, ice, stone, tables, map)
    }

    /// Finds a real `(x, z)` column that classifies as `want` for this
    /// climate - same scanning grid `biome.rs`'s own `snow_covers_a_real_
    /// but_minority_share_of_land` test already confirmed turns
    /// up a real mix of both biomes, so this doesn't have to hand-pick
    /// coordinates that happen to work for one specific seed.
    fn find_biome_column(noise: &biome::ClimateMaps, want: biome::Biome) -> IVec3 {
        for i in -40..40 {
            for j in -40..40 {
                let (x, z) = (i * 197, j * 231);
                if biome::region_biome_at(noise, x, z) == want {
                    return IVec3::new(x, 10, z);
                }
            }
        }
        panic!("no {want:?} column found in the sampled grid");
    }

    #[test]
    fn try_freeze_cell_converts_an_exposed_source_to_ice_in_a_freezing_biome() {
        let noise = biome::ClimateMaps::for_seed(1);
        let pos = find_biome_column(&noise, biome::Biome::Snow);
        let (water, ice, _stone, tables, mut map) = freeze_setup(pos);
        map.set_fluid_cell(pos, water, FLUID_SOURCE);
        // Nothing placed above `pos` in a fresh chunk, so it's already
        // exposed to air.

        let prev = try_freeze_cell(&mut map, &tables, pos, |x, z| biome::region_biome_at(&noise, x, z));

        assert_eq!(prev, Some((water, ice)));
        assert_eq!(map.get_block(pos), ice);
    }

    #[test]
    fn try_freeze_cell_leaves_plains_water_as_water() {
        let noise = biome::ClimateMaps::for_seed(1);
        let pos = find_biome_column(&noise, biome::Biome::Plains);
        let (water, ice, _stone, tables, mut map) = freeze_setup(pos);
        map.set_fluid_cell(pos, water, FLUID_SOURCE);

        let prev = try_freeze_cell(&mut map, &tables, pos, |x, z| biome::region_biome_at(&noise, x, z));

        assert_eq!(prev, None);
        assert_eq!(map.get_block(pos), water);
    }

    #[test]
    fn try_freeze_cell_freezes_flowing_water_and_keeps_its_level() {
        let noise = biome::ClimateMaps::for_seed(1);
        let pos = find_biome_column(&noise, biome::Biome::Snow);
        let (water, ice, _stone, tables, mut map) = freeze_setup(pos);
        map.set_fluid_cell(pos, water, 3); // flowing, not a source

        let result = try_freeze_cell(&mut map, &tables, pos, |x, z| biome::region_biome_at(&noise, x, z));

        assert_eq!(result, Some((water, ice)));
        assert_eq!(map.get_block(pos), ice);
        assert_eq!(map.get_fluid_level(pos), 3, "the frozen river keeps its slope");
        assert!(tables.holds_level(ice, 3), "and the level is saved and drawn");
        assert!(!tables.holds_level(ice, FLUID_SOURCE), "a plain ice cube has nothing to save");
    }

    #[test]
    fn a_frozen_flowing_cell_is_saved_with_its_level_but_plain_ice_is_not() {
        let (_water, _stone, tables, mut map) = setup();
        let reg = BlockRegistry::with_defaults();
        let ice = reg.id("ice");
        map.set_block(IVec3::new(2, 10, 2), ice);
        map.set_fluid_level_raw(IVec3::new(2, 10, 2), 4);
        map.set_block(IVec3::new(3, 10, 2), ice); // a plain cube
        let chunk = map.chunks.get(&IVec2::ZERO).unwrap();
        let cells = chunk_fluid_cells(
            IVec2::ZERO,
            chunk.blocks.as_ref().unwrap(),
            chunk.state.as_ref().unwrap(),
            None,
            &reg,
            &tables,
        );
        let saved: Vec<_> = cells.iter().filter(|c| c.block == "ice").map(|c| (c.x, c.level)).collect();
        assert_eq!(saved, vec![(2, 4)], "only the sloped ice carries state");
    }

    #[test]
    fn try_freeze_cell_leaves_a_waterfall_liquid() {
        let noise = biome::ClimateMaps::for_seed(1);
        let pos = find_biome_column(&noise, biome::Biome::Snow);
        let (water, _ice, _stone, tables, mut map) = freeze_setup(pos);
        map.set_fluid_cell(pos, water, FLUID_FALLING);

        let result = try_freeze_cell(&mut map, &tables, pos, |x, z| biome::region_biome_at(&noise, x, z));

        assert_eq!(result, None);
        assert_eq!(map.get_block(pos), water);
    }

    #[test]
    fn try_freeze_cell_leaves_covered_water_alone_even_in_a_freezing_biome() {
        let noise = biome::ClimateMaps::for_seed(1);
        let pos = find_biome_column(&noise, biome::Biome::Snow);
        let (water, ice, stone, tables, mut map) = freeze_setup(pos);
        map.set_fluid_cell(pos, water, FLUID_SOURCE);
        map.set_block(pos + IVec3::Y, stone); // covered, not exposed to air

        let prev = try_freeze_cell(&mut map, &tables, pos, |x, z| biome::region_biome_at(&noise, x, z));

        assert_eq!(prev, None);
        assert_eq!(map.get_block(pos), water);
    }
}

/// The saved autosave settings, or the defaults when there is no store (a bare test app).
fn autosave_options_for(app: &App) -> AutosaveOptions {
    app.world().get_resource::<SaveStore>().map(|s| s.load_autosave_options()).unwrap_or_default()
}
