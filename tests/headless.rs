//! End-to-end headless test: runs the real ECS app (no window, no GPU) and
//! verifies the chunk pipeline — generation tasks, padded meshing tasks,
//! entity spawning, block edits and remeshing — through the actual schedule,
//! including the `AppState::InGame` transition and per-world save/load.

use bevy::asset::AssetPlugin;
use bevy::prelude::*;
use bevy::state::app::StatesPlugin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use craftmjne::blocks::{BlockRegistry, ItemStack, AXIS_Y};
use craftmjne::interact::Hotbar;
use craftmjne::inventory::Inventory;
use craftmjne::items::{DroppedItem, ItemsPlugin, SpawnDrop};
use craftmjne::config::{WorldSettings, CHUNK_SIZE};
use craftmjne::light::{LightPlugin, LightQueue, LEVEL_STEP, MAX_LIGHT};
use craftmjne::player::Player;
use craftmjne::render::{ChunkMaterial, ChunkMaterials};
use craftmjne::save::{FluidCell, GameMode, SaveStore};
use craftmjne::sky::DayNightClock;
use craftmjne::snapshot::ChunkStore;
use craftmjne::terrain::TerrainGenerator;
use craftmjne::state::{ActiveWorld, AppState};
use craftmjne::world::{BlockSetEvent, ChunkMap, WorldPlugin};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A throwaway save directory, removed when the returned guard drops, so
/// concurrently-running tests never share (or race on) real save state.
struct TempSaves(std::path::PathBuf);
impl Drop for TempSaves {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn temp_saves() -> TempSaves {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    TempSaves(std::env::temp_dir().join(format!("craftmjne-headless-test-{}-{n}", std::process::id())))
}

/// Builds the real app (minus rendering/windowing) and drives it into
/// `AppState::InGame` for a freshly created world, exactly as the menu would.
fn headless_app(temp: &TempSaves) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), StatesPlugin));
    app.init_asset::<Mesh>();
    app.init_asset::<Image>();
    app.init_asset::<ChunkMaterial>();
    app.insert_resource(WorldSettings { seed: 7, render_distance: 2 });
    app.insert_resource(SaveStore::at(temp.0.clone()));
    // Placeholder material handles: no render app in this test.
    app.insert_resource(ChunkMaterials {
        solid: Handle::default(),
        water: Handle::default(),
    });
    app.init_state::<AppState>();
    add_gameplay(&mut app);
    app.world_mut().spawn(Player::default());
    // One frame in the menu first, like the real game: startup builds the
    // atlas, items and recipes that loading a world needs.
    app.update();

    let (slug, meta) = app.world().resource::<SaveStore>().create_world("Test World", 7, GameMode::Survival).unwrap();
    app.world_mut().insert_resource(ActiveWorld { slug, meta });
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::InGame);
    app.update(); // process the MainMenu -> InGame transition (runs `enter_world`)

    app
}

/// Builds a fresh app pointed at an *existing* save directory and loads its
/// (only) world, simulating a quit-and-relaunch: a brand new app, same save
/// on disk, no state carried over except what's on disk.
fn reload_app(temp: &TempSaves) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), StatesPlugin));
    app.init_asset::<Mesh>();
    app.init_asset::<Image>();
    app.init_asset::<ChunkMaterial>();
    app.insert_resource(WorldSettings { seed: 7, render_distance: 2 });
    app.insert_resource(SaveStore::at(temp.0.clone()));
    app.insert_resource(ChunkMaterials { solid: Handle::default(), water: Handle::default() });
    app.init_state::<AppState>();
    add_gameplay(&mut app);
    app.world_mut().spawn(Player::default());
    // One frame in the menu first, like the real game: startup builds the
    // atlas, items and recipes that loading a world needs.
    app.update();

    let store = app.world().resource::<SaveStore>();
    let (slug, meta) = store.list_worlds().into_iter().next().expect("world was saved");
    app.world_mut().insert_resource(ActiveWorld { slug, meta });
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::InGame);
    app.update();

    app
}

/// The world and lighting, plus dropped items, with the resources their
/// systems read that would otherwise come from plugins this app leaves out
/// (chat, the inventory screen, input).
fn add_gameplay(app: &mut App) {
    app.add_plugins(craftmjne::mobs::MobPlugin);
    app.init_asset::<bevy::pbr::StandardMaterial>();
    app.add_plugins((WorldPlugin, LightPlugin, ItemsPlugin, craftmjne::entities::EntitiesPlugin, craftmjne::block_models::BlockModelsPlugin, craftmjne::states::StatesPlugin, craftmjne::curing::CuringPlugin));
    app.init_resource::<ButtonInput<KeyCode>>();
    app.init_resource::<craftmjne::chat::ChatState>();
    app.init_resource::<craftmjne::inventory::InventoryState>();
    app.init_resource::<craftmjne::state::PauseState>();
}

fn run_until(app: &mut App, mut done: impl FnMut(&mut App) -> bool, max_iters: u32) -> bool {
    for _ in 0..max_iters {
        app.update();
        if done(app) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

#[test]
fn world_streams_generates_and_meshes() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);

    let ok = run_until(
        &mut app,
        |app| {
            let (generated, meshed) = app.world().resource::<ChunkMap>().stats();
            generated >= 25 && meshed >= 9
        },
        2000,
    );
    let (generated, meshed) = app.world().resource::<ChunkMap>().stats();
    assert!(ok, "pipeline stalled: generated={generated} meshed={meshed}");

    // Chunk entities with mesh handles exist, and the meshes are real assets.
    let world = app.world_mut();
    let mesh_entities: Vec<Mesh3d> = world
        .query::<&Mesh3d>()
        .iter(world)
        .cloned()
        .collect();
    assert!(!mesh_entities.is_empty());
    let meshes = world.resource::<Assets<Mesh>>();
    let mesh = meshes.get(&mesh_entities[0].0).expect("mesh asset exists");
    assert!(mesh.count_vertices() > 0);
}

#[test]
fn block_edit_marks_dirty_and_remeshes() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    assert!(run_until(
        &mut app,
        |app| app.world().resource::<ChunkMap>().stats().1 >= 9,
        2000,
    ));

    // Find the surface of the spawn column and knock a block out.
    let (surface, edit_pos) = {
        let map = app.world().resource::<ChunkMap>();
        let tables = app
            .world()
            .resource::<craftmjne::blocks::BlockTables>()
            .clone();
        let y = map.surface_y(&tables.0, 8, 8).expect("spawn column generated");
        (y, IVec3::new(8, y, 8))
    };
    assert!(surface > 0);

    let before = {
        let map = app.world().resource::<ChunkMap>();
        map.get_block(edit_pos)
    };
    assert_ne!(before, 0);

    {
        let mut map = app.world_mut().resource_mut::<ChunkMap>();
        let prev = map.set_block(edit_pos, 0).expect("edit applies");
        assert_eq!(prev, before);
        let chunk = map.chunks.get(&IVec2::ZERO).unwrap();
        assert!(chunk.dirty || chunk.meshing);
    }

    // The edit must be readable back and the chunk must remesh (dirty clears
    // once a fresh mesh for the new version has been applied).
    assert_eq!(app.world().resource::<ChunkMap>().get_block(edit_pos), 0);
    let ok = run_until(
        &mut app,
        |app| {
            let map = app.world().resource::<ChunkMap>();
            let c = map.chunks.get(&IVec2::ZERO).unwrap();
            c.meshed && !c.dirty && !c.meshing
        },
        2000,
    );
    assert!(ok, "chunk never remeshed after edit");
}

#[test]
fn edge_edit_dirties_neighbour_chunk() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    assert!(run_until(
        &mut app,
        |app| app.world().resource::<ChunkMap>().stats().1 >= 9,
        2000,
    ));

    {
        let mut map = app.world_mut().resource_mut::<ChunkMap>();
        // x=0 sits on the border between chunk (0,0) and chunk (-1,0).
        map.set_block(IVec3::new(0, 30, 8), 1);
        let neighbour = map.chunks.get(&IVec2::new(-1, 0)).unwrap();
        assert!(neighbour.dirty || neighbour.meshing);
    }
}

#[test]
fn leaving_and_reentering_a_world_persists_edits_and_player_pose() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    assert!(run_until(
        &mut app,
        |app| app.world().resource::<ChunkMap>().stats().1 >= 9,
        2000,
    ));

    // Make an edit and move the player, then leave the world (OnExit saves).
    let edit_pos = {
        let map = app.world().resource::<ChunkMap>();
        let tables = app.world().resource::<craftmjne::blocks::BlockTables>().clone();
        let y = map.surface_y(&tables.0, 8, 8).unwrap();
        IVec3::new(8, y, 8)
    };
    app.world_mut().resource_mut::<ChunkMap>().set_block(edit_pos, 0);
    {
        let mut players = app.world_mut().query::<&mut Player>();
        let mut player = players.single_mut(app.world_mut()).unwrap();
        player.pos = Vec3::new(100.5, 40.0, 100.5);
        player.spawned = true;
    }
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::MainMenu);
    app.update(); // runs `exit_world`, writing the save to disk

    // Re-enter the same world fresh (simulating quit-and-relaunch): a new
    // app, pointed at the same save directory.
    let mut app2 = App::new();
    app2.add_plugins((MinimalPlugins, AssetPlugin::default(), StatesPlugin));
    app2.init_asset::<Mesh>();
    app2.init_asset::<Image>();
    app2.init_asset::<ChunkMaterial>();
    app2.insert_resource(WorldSettings { seed: 7, render_distance: 2 });
    app2.insert_resource(SaveStore::at(temp.0.clone()));
    app2.insert_resource(ChunkMaterials { solid: Handle::default(), water: Handle::default() });
    app2.init_state::<AppState>();
    app2.add_plugins(WorldPlugin);
    app2.world_mut().spawn(Player::default());
    app2.update(); // a frame in the menu, as in `headless_app`

    let store = app2.world().resource::<SaveStore>();
    let (slug, meta) = store.list_worlds().into_iter().next().expect("world was saved");
    app2.world_mut().insert_resource(ActiveWorld { slug, meta });
    app2.world_mut().resource_mut::<NextState<AppState>>().set(AppState::InGame);
    app2.update();

    // Player position restored immediately on entry.
    {
        let mut players = app2.world_mut().query::<&Player>();
        let player = players.single(app2.world()).unwrap();
        assert_eq!(player.pos, Vec3::new(100.5, 40.0, 100.5));
    }

    // The edited block re-applies once its chunk regenerates.
    assert!(run_until(&mut app2, |app| app.world().resource::<ChunkMap>().get_block(edit_pos) == 0, 2000));
}

/// A fresh world starts its day/night clock partway into a bright morning
/// (see `sky::NEW_WORLD_START_TIME` - not literal dawn, which renders almost
/// fully dark) and at a new moon; leaving mid-cycle and reloading resumes
/// from wherever it was left, rather than resetting - the same "don't
/// silently lose continuous state on reload" principle as fluid levels
/// (`water_restores_exactly_after_leaving_and_reentering_a_world`).
/// `SkyPlugin` itself isn't part of this headless app (it needs rendering
/// infrastructure this test doesn't set up), so the clock is advanced by
/// hand here - this test is purely about `world.rs`'s save/load wiring, not
/// `sky.rs`'s own per-frame advancing (covered by its pure-logic unit tests).
#[test]
fn time_of_day_and_moon_phase_persist_across_a_reload() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    {
        let clock = app.world().resource::<DayNightClock>();
        assert_eq!(
            clock.elapsed,
            craftmjne::sky::NEW_WORLD_START_TIME,
            "a fresh world starts partway into a bright morning, not literal (near-black) dawn"
        );
        assert_eq!(clock.moon_phase(), 0, "a fresh world starts at a new moon");
    }

    {
        let mut clock = app.world_mut().resource_mut::<DayNightClock>();
        clock.elapsed = 543.0;
        clock.day_count = 11; // moon_phase() == 3, waxing gibbous
    }
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::MainMenu);
    app.update(); // runs `exit_world`, writing the save to disk

    let app2 = reload_app(&temp);
    let clock = app2.world().resource::<DayNightClock>();
    assert_eq!(clock.elapsed, 543.0);
    assert_eq!(clock.day_count, 11);
    assert_eq!(clock.moon_phase(), 3);
}

/// `world::enter_world` only hands a brand-new world `sky::
/// NEW_WORLD_START_TIME` when it has genuinely never been saved - an
/// existing save whose `data.json` predates the `time_of_day` field (and so
/// deserializes it via `#[serde(default)]`, save.rs's own
/// `missing_time_of_day_field_in_old_saves_defaults_to_dawn` covers that
/// deserialization directly) must still resume at literal dawn, unaffected.
/// The two only converge on the same fallback value by coincidence today
/// (both currently land on `WorldData::default()`), so this guards the
/// distinction `world_data_exists` exists to draw rather than trusting
/// "no code path changed that" - a save with real content (edits, a player
/// position) simply has no `NEW_WORLD_START_TIME` to apply.
#[test]
fn an_existing_save_still_resumes_at_literal_dawn_not_a_bright_morning() {
    let temp = temp_saves();
    let app = headless_app(&temp);
    // Confirm the premise a genuinely new world gets the bright-morning
    // start, before manufacturing the "already has a save" scenario below.
    assert_eq!(app.world().resource::<DayNightClock>().elapsed, craftmjne::sky::NEW_WORLD_START_TIME);

    // Simulate this world having already been saved once (whatever the
    // reason data.json exists - an old pre-day/night save is the case that
    // motivates this, but any existing save qualifies).
    let slug = app.world().resource::<ActiveWorld>().slug.clone();
    app.world().resource::<SaveStore>().save_data(&slug, &craftmjne::save::WorldData::default()).unwrap();

    let app2 = reload_app(&temp);
    assert_eq!(
        app2.world().resource::<DayNightClock>().elapsed,
        0.0,
        "an existing save must resume at literal dawn, not get the new-world override"
    );
}

/// Every fluid cell's exact state (id *and* level) is saved and restored
/// verbatim - not just the source a player placed, but every cell it spread
/// into (the simulation's own writes, never routed through `BlockSetEvent` -
/// see `world.rs`'s `set_fluid_cell` doc comment). So a reload must bring
/// the whole spread back with zero re-simulation, not just the lone source.
#[test]
fn water_restores_exactly_after_leaving_and_reentering_a_world() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    assert!(run_until(
        &mut app,
        |app| app.world().resource::<ChunkMap>().stats().1 >= 9,
        2000,
    ));

    let water = app.world().resource::<BlockRegistry>().id("water");

    // Records every write as a real saved edit (set_block + the same
    // BlockSetEvent interact.rs fires), so both the pocket we clear and the
    // source we place reproduce identically after a reload regardless of
    // what this seed's terrain naturally put there.
    let edit = |app: &mut App, pos: IVec3, id: u16| {
        let prev = {
            let mut map = app.world_mut().resource_mut::<ChunkMap>();
            map.set_block(pos, id)
        };
        if let Some(prev) = prev {
            app.world_mut().send_event(BlockSetEvent { pos, id, prev });
        }
    };

    let surface = {
        let map = app.world().resource::<ChunkMap>();
        let tables = app.world().resource::<craftmjne::blocks::BlockTables>().clone();
        map.surface_y(&tables.0, 8, 8).unwrap()
    };
    let src = IVec3::new(8, surface + 1, 8);
    let neighbour = IVec3::new(9, surface + 1, 8);
    for dz in -1..=1 {
        for dx in -1..=1 {
            edit(&mut app, IVec3::new(8 + dx, surface + 1, 8 + dz), 0);
        }
    }
    edit(&mut app, src, water);

    // Let it spread sideways into its neighbour before saving.
    assert!(
        run_until(&mut app, |app| app.world().resource::<ChunkMap>().get_block(neighbour) == water, 500),
        "water never spread to its neighbour before saving"
    );

    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::MainMenu);
    app.update(); // exit_world writes the save

    let mut app2 = reload_app(&temp);

    // Both the source and the neighbour it spread into come back the moment
    // their chunk generates - not "eventually, once the fluid queue works
    // it out again," but restored outright, so a small budget of iterations
    // (rather than the generous ones other tests use to allow for gradual
    // simulation) is enough to prove this isn't quietly still re-deriving.
    assert!(run_until(&mut app2, |app| app.world().resource::<ChunkMap>().get_block(src) == water, 200));
    assert!(
        run_until(&mut app2, |app| app.world().resource::<ChunkMap>().get_block(neighbour) == water, 200),
        "water didn't restore exactly to its neighbour after reload"
    );
}

/// A pebble the water reaches is waterlogged (`pebble@water`): one cell, two
/// tags. It's saved by that variant's name like any other block, so a reload
/// brings the same waterlogged pebble back - and it never turns into plain
/// water or a plain pebble along the way.
#[test]
fn a_waterlogged_pebble_survives_leaving_and_reentering_a_world() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    assert!(run_until(&mut app, |app| app.world().resource::<ChunkMap>().stats().1 >= 9, 2000));

    let (water, pebble, wet) = {
        let reg = app.world().resource::<BlockRegistry>();
        (reg.id("water"), reg.id("pebble"), reg.id("pebble@water"))
    };
    let edit = |app: &mut App, pos: IVec3, id: u16| {
        let prev = app.world_mut().resource_mut::<ChunkMap>().set_block(pos, id);
        if let Some(prev) = prev {
            app.world_mut().send_event(BlockSetEvent { pos, id, prev });
        }
    };
    let surface = {
        let map = app.world().resource::<ChunkMap>();
        let tables = app.world().resource::<craftmjne::blocks::BlockTables>().clone();
        map.surface_y(&tables.0, 8, 8).unwrap()
    };
    let y = surface + 1;
    let (src, at) = (IVec3::new(8, y, 8), IVec3::new(9, y, 8));
    for dz in -1..=1 {
        for dx in -1..=2 {
            edit(&mut app, IVec3::new(8 + dx, y, 8 + dz), 0);
        }
    }
    edit(&mut app, at, pebble);
    edit(&mut app, src, water);

    assert!(
        run_until(&mut app, |app| app.world().resource::<ChunkMap>().get_block(at) == wet, 500),
        "the pebble was never waterlogged by the water beside it"
    );

    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::MainMenu);
    app.update(); // exit_world writes the save

    let mut app2 = reload_app(&temp);
    assert!(
        run_until(&mut app2, |app| app.world().resource::<ChunkMap>().get_block(at) == wet, 200),
        "the waterlogged pebble didn't come back as a waterlogged pebble"
    );
}

/// `EditLog` used to reset to empty on every `enter_world` and `write_save`
/// only ever serialized *it* - so an edit whose chunk the player didn't
/// happen to revisit this session (its data lived only in `PendingEdits`,
/// which nothing serializes) would vanish the moment the *next* autosave or
/// exit overwrote the save file with "this session's edits" alone. Two
/// reload cycles are exactly what's needed to catch this: one to load the
/// old edit without revisiting it, one more to prove it actually survived
/// the save that happened in between.
#[test]
fn edits_in_unvisited_chunks_survive_a_second_reload() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);

    // Move out to a far chunk, let it stream in, and edit it there.
    let far = IVec3::new(400, 40, 400);
    let far_coord = IVec2::new(far.x.div_euclid(CHUNK_SIZE), far.z.div_euclid(CHUNK_SIZE));
    {
        let mut players = app.world_mut().query::<&mut Player>();
        let mut player = players.single_mut(app.world_mut()).unwrap();
        player.pos = Vec3::new(far.x as f32 + 0.5, far.y as f32, far.z as f32 + 0.5);
        player.spawned = true;
    }
    assert!(run_until(
        &mut app,
        |app| {
            app.world().resource::<ChunkMap>().chunks.get(&far_coord).is_some_and(|c| c.blocks.is_some())
        },
        2000,
    ));

    let glass = app.world().resource::<BlockRegistry>().id("glass");
    {
        let prev = app.world_mut().resource_mut::<ChunkMap>().set_block(far, glass).expect("chunk loaded");
        app.world_mut().send_event(BlockSetEvent { pos: far, id: glass, prev });
    }
    app.update(); // let record_edits pick up the event

    // Head back toward spawn before leaving, so the saved player position -
    // and thus session 2's streaming radius - never comes near `far` again.
    {
        let mut players = app.world_mut().query::<&mut Player>();
        let mut player = players.single_mut(app.world_mut()).unwrap();
        player.pos = Vec3::new(8.5, 40.0, 8.5);
    }
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::MainMenu);
    app.update(); // exit_world: session 1's save includes the `far` edit

    // Session 2: reload near spawn, touch nothing near `far`, leave again.
    // This is the save that used to silently drop the `far` edit.
    let mut app2 = reload_app(&temp);
    for _ in 0..5 {
        app2.update();
    }
    app2.world_mut().resource_mut::<NextState<AppState>>().set(AppState::MainMenu);
    app2.update();

    // Session 3: reload again and go back to `far` - the edit from session 1
    // must still be there even though session 2 never touched that chunk.
    let mut app3 = reload_app(&temp);
    {
        let mut players = app3.world_mut().query::<&mut Player>();
        let mut player = players.single_mut(app3.world_mut()).unwrap();
        player.pos = Vec3::new(far.x as f32 + 0.5, far.y as f32, far.z as f32 + 0.5);
        player.spawned = true;
    }
    assert!(
        run_until(&mut app3, |app| app.world().resource::<ChunkMap>().get_block(far) == glass, 2000),
        "edit in a chunk unvisited during session 2 was lost after session 2's save"
    );
}

/// Runs the app until the chunks around spawn are meshed *and* the lighting
/// queue has fully settled, so light values can be asserted exactly.
fn run_until_lit(app: &mut App) {
    let ok = run_until(
        app,
        |app| {
            app.world().resource::<ChunkMap>().stats().1 >= 9
                && app.world().resource::<LightQueue>().is_empty()
        },
        4000,
    );
    assert!(ok, "chunks never finished meshing with settled lighting");
}

fn surface_y(app: &App, x: i32, z: i32) -> i32 {
    let tables = app.world().resource::<craftmjne::blocks::BlockTables>().clone();
    app.world()
        .resource::<ChunkMap>()
        .surface_y(&tables.0, x, z)
        .expect("column generated")
}

/// A column whose cell just above the ground is genuinely *air*, returned as
/// that cell's position.
///
/// `ChunkMap::surface_y` finds the topmost **solid** block, and water isn't
/// solid - so on a lake column the cell above the "surface" is water, not
/// air. That's fine for tests that only care about the ground, but a test
/// about open sky or about a torch in air gets a very different (and
/// correct) answer there: water attenuates light per channel, so the cell
/// reads as tinted and dimmed rather than fully lit. Scan for a dry column
/// instead of assuming a hardcoded one is dry, since where the generator
/// puts lakes is not this test's business.
fn open_air_above_ground(app: &App) -> IVec3 {
    open_air_run(app, 0)
}

/// Like `open_air_above_ground`, but with `len` more cells of air running
/// east from it - for a test that watches light spread sideways. On sloping
/// ground the cells a few blocks east of the first dry column can be inside
/// the hillside, which is dark however correct the lighting is.
fn open_air_run(app: &App, len: i32) -> IVec3 {
    let map = app.world().resource::<ChunkMap>();
    for z in 0..CHUNK_SIZE {
        for x in 0..CHUNK_SIZE - len {
            let y = surface_y(app, x, z);
            let pos = IVec3::new(x, y + 1, z);
            if (0..=len).all(|dx| map.get_block(pos + IVec3::X * dx) == craftmjne::blocks::AIR) {
                return pos;
            }
        }
    }
    panic!("no dry column with {len} blocks of open air east of it in the spawn chunk");
}

#[test]
fn sky_light_fills_open_air_and_a_roof_cuts_it_off() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    run_until_lit(&mut app);

    let open = open_air_above_ground(&app);
    assert_eq!(
        app.world().resource::<ChunkMap>().get_light(open).sky,
        [MAX_LIGHT; 3],
        "open air above the ground should see the full sky"
    );

    // Roof it over two blocks up. The cell underneath can no longer see the
    // sky directly, so it must end up dimmer than full daylight.
    let roof = open + IVec3::Y;
    let stone = app.world().resource::<BlockRegistry>().id("stone");
    {
        let mut map = app.world_mut().resource_mut::<ChunkMap>();
        map.set_block(roof, stone);
    }
    app.world_mut().send_event(BlockSetEvent { pos: roof, id: stone, prev: 0 });
    run_until_lit(&mut app);

    let under_roof = app.world().resource::<ChunkMap>().get_light(open).sky;
    assert!(
        under_roof.iter().all(|&c| c < MAX_LIGHT),
        "a roof should cut the sky light underneath it, still {under_roof:?}"
    );
}

#[test]
fn a_placed_torch_lights_the_cells_around_it_in_its_own_color() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    run_until_lit(&mut app);

    let torch_pos = open_air_run(&app, 4);
    let torch = app.world().resource::<BlockRegistry>().id("torch");
    {
        let mut map = app.world_mut().resource_mut::<ChunkMap>();
        map.set_block(torch_pos, torch);
    }
    app.world_mut().send_event(BlockSetEvent { pos: torch_pos, id: torch, prev: 0 });
    run_until_lit(&mut app);

    let map = app.world().resource::<ChunkMap>();
    let beside = map.get_light(torch_pos + IVec3::X).block;
    assert_eq!(beside[0], MAX_LIGHT - LEVEL_STEP, "one block from a full-strength torch");
    assert!(
        beside[0] > beside[2],
        "the torch's light should stay warm as it spreads, got {beside:?}"
    );
    // ...and fade with distance rather than filling the whole area evenly.
    let further = map.get_light(torch_pos + IVec3::X * 4).block;
    assert!(further[0] < beside[0] && further[0] > 0, "expected falloff, got {further:?}");
}

/// Swaps in tables with a shader set applied, as the dev editor and a pack change do.
fn apply_shaders(app: &mut App, json: &str) {
    let set: craftmjne::shaders::ShaderSet = serde_json::from_str(json).unwrap();
    let mut tables = (*app.world().resource::<craftmjne::blocks::BlockTables>().0).clone();
    craftmjne::shaders::apply(&set, app.world().resource::<BlockRegistry>(), &mut tables);
    app.world_mut().resource_mut::<craftmjne::blocks::BlockTables>().0 = std::sync::Arc::new(tables);
    app.update();
    run_until_lit(app);
}

#[test]
fn changing_what_a_torch_gives_off_relights_the_loaded_world_both_ways() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    run_until_lit(&mut app);
    let torch_pos = open_air_run(&app, 4);
    let torch = app.world().resource::<BlockRegistry>().id("torch");
    app.world_mut().resource_mut::<ChunkMap>().set_block(torch_pos, torch);
    app.world_mut().send_event(BlockSetEvent { pos: torch_pos, id: torch, prev: 0 });
    app.update();
    run_until_lit(&mut app);
    let beside = |app: &App| app.world().resource::<ChunkMap>().get_light(torch_pos + IVec3::X).block;
    let normal = beside(&app);
    assert_eq!(normal[0], MAX_LIGHT - LEVEL_STEP);

    apply_shaders(&mut app, r##"{"lights":{"torch":{"level":8,"color":"#0000ff"}}}"##);
    let dim = beside(&app);
    assert!(dim[0] == 0 && dim[2] > 0 && dim[2] < normal[0], "half as bright and blue: {dim:?}");

    // The range setting is how much is lost per block.
    apply_shaders(&mut app, r##"{"world":{"light.range":8}}"##);
    assert_eq!(beside(&app)[0], MAX_LIGHT - 32);

    apply_shaders(&mut app, "{}");
    assert_eq!(beside(&app), normal, "and taking it all off puts it back");
}

#[test]
fn breaking_a_torch_takes_its_light_back_out_of_the_world() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    run_until_lit(&mut app);

    let torch_pos = open_air_run(&app, 3);
    let probe = torch_pos + IVec3::X * 3;
    let torch = app.world().resource::<BlockRegistry>().id("torch");
    {
        let mut map = app.world_mut().resource_mut::<ChunkMap>();
        map.set_block(torch_pos, torch);
    }
    app.world_mut().send_event(BlockSetEvent { pos: torch_pos, id: torch, prev: 0 });
    run_until_lit(&mut app);
    assert!(app.world().resource::<ChunkMap>().get_light(probe).block[0] > 0);

    {
        let mut map = app.world_mut().resource_mut::<ChunkMap>();
        map.set_block(torch_pos, 0);
    }
    app.world_mut().send_event(BlockSetEvent { pos: torch_pos, id: 0, prev: torch });
    run_until_lit(&mut app);

    assert_eq!(
        app.world().resource::<ChunkMap>().get_light(probe).block,
        [0; 3],
        "removing the only light source must leave nothing behind"
    );
}

/// Chunks a world has generated are saved, and loaded back instead of
/// regenerated - so a chunk keeps whatever terrain it was first made with.
/// Stands in for "the generator changed" by replacing spawn's snapshot with
/// one made by a different seed's generator, then checking a reload shows
/// exactly that terrain rather than what seed 7 would generate.
#[test]
fn a_reload_shows_saved_chunk_snapshots_not_freshly_generated_terrain() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    let origin = IVec2::ZERO;
    assert!(run_until(
        &mut app,
        |app| app.world().resource::<ChunkMap>().chunks.get(&origin).is_some_and(|c| c.blocks.is_some()),
        2000,
    ));
    let slug = app.world().resource::<ActiveWorld>().slug.clone();
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::MainMenu);
    app.update();

    let chunks = app.world().resource::<SaveStore>().chunks_dir(&slug);
    assert!(chunks.join("c.0.0.bin").is_file(), "generated chunks should be saved");
    let registry = app.world().resource::<BlockRegistry>();
    let other_gen = TerrainGenerator::new(99, registry);
    std::fs::remove_file(chunks.join("c.0.0.bin")).unwrap();
    let replaced = ChunkStore::new(Some(chunks.clone()), registry).load_or_generate(&other_gen, 0, 0).blocks;
    assert!(replaced != TerrainGenerator::new(7, registry).generate(0, 0).blocks);

    let mut app2 = reload_app(&temp);
    assert!(run_until(
        &mut app2,
        |app| app.world().resource::<ChunkMap>().chunks.get(&origin).is_some_and(|c| c.blocks.is_some()),
        2000,
    ));
    let loaded = app2.world().resource::<ChunkMap>().chunks[&origin].blocks.clone().unwrap();
    assert!(loaded == replaced);
}

/// A world saved before chunk snapshots existed has its fluid saved over
/// the *old* terrain - every ocean and river cell. Once that terrain is
/// generated anew, putting the old water back would leave seas hanging over
/// the new land, so fluid only goes back onto a chunk restored from its
/// snapshot.
#[test]
fn fluid_saved_over_since_regenerated_terrain_is_not_put_back() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    let origin = IVec2::ZERO;
    assert!(run_until(
        &mut app,
        |app| app.world().resource::<ChunkMap>().chunks.get(&origin).is_some_and(|c| c.blocks.is_some()),
        2000,
    ));
    let slug = app.world().resource::<ActiveWorld>().slug.clone();
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::MainMenu);
    app.update();

    // Turn it into a pre-snapshot world: no chunks saved, and fluid saved
    // where only the old terrain had water - here, high in the air.
    let store = app.world().resource::<SaveStore>();
    // Leaving the world queues chunk-snapshot writes on background threads, which
    // can still be creating files as this deletes the folder ("directory not
    // empty"), so retry until it's really gone.
    let chunks = store.chunks_dir(&slug);
    for attempt in 0..50 {
        match std::fs::remove_dir_all(&chunks) {
            Ok(()) => break,
            Err(_) if attempt < 49 => std::thread::sleep(Duration::from_millis(20)),
            Err(err) => panic!("could not clear {chunks:?}: {err}"),
        }
    }
    let mut data = store.load_data(&slug);
    let floating = IVec3::new(4, 60, 4);
    data.fluids.push(FluidCell { x: floating.x, y: floating.y, z: floating.z, block: "water".into(), level: 3 });
    store.save_data(&slug, &data).unwrap();

    let mut app2 = reload_app(&temp);
    assert!(run_until(
        &mut app2,
        |app| app.world().resource::<ChunkMap>().chunks.get(&origin).is_some_and(|c| c.blocks.is_some()),
        2000,
    ));
    assert_eq!(app2.world().resource::<ChunkMap>().get_block(floating), 0);
}

/// Sunlight under the sea has to be what the light propagation itself would
/// settle to, everywhere - not only in the cells it happened to revisit.
/// The generator's straight-down sky fill used to pass full sunlight
/// through water, propagation dimmed it, and propagation only revisits a
/// chunk's border cells: every chunk edge showed as a dark line across the
/// sea floor. Checks every water cell of a settled ocean chunk is a fixed
/// point of `recompute_light_cell`.
#[test]
fn sunlight_under_the_sea_has_no_seams_at_chunk_borders() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);

    // Somewhere properly at sea, found from the generator rather than
    // hardcoded, so terrain tuning can't quietly move it onto land.
    let gen = TerrainGenerator::new(7, app.world().resource::<BlockRegistry>());
    let sea = (0..4000)
        .step_by(16)
        .flat_map(|r| [(r, 0), (-r, 0), (0, r), (0, -r)])
        .map(|(x, z)| IVec2::new(x / CHUNK_SIZE, z / CHUNK_SIZE))
        .find(|c| {
            (0..CHUNK_SIZE).all(|i| {
                let col = gen.column_profile(c.x * CHUNK_SIZE + i, c.y * CHUNK_SIZE + i);
                col.water_top.is_some() && col.height < 20
            })
        })
        .expect("no open sea found");
    {
        let mut players = app.world_mut().query::<&mut Player>();
        let mut player = players.single_mut(app.world_mut()).unwrap();
        player.pos = Vec3::new((sea.x * CHUNK_SIZE + 8) as f32, 40.0, (sea.y * CHUNK_SIZE + 8) as f32);
        player.spawned = true;
        player.fly = true;
    }
    assert!(run_until(
        &mut app,
        |app| {
            let map = app.world().resource::<ChunkMap>();
            (-1..=1).all(|dz| {
                (-1..=1).all(|dx| map.chunks.get(&(sea + IVec2::new(dx, dz))).is_some_and(|c| c.meshed))
            }) && app.world().resource::<LightQueue>().is_empty()
        },
        4000,
    ));

    let tables = app.world().resource::<craftmjne::blocks::BlockTables>().0.clone();
    let water = app.world().resource::<BlockRegistry>().id("water");

    // In open sea, what the generator fills in straight down is already the
    // final answer - nothing sideways can beat it. If it isn't, the
    // propagation has to fix every cell by cascading in from the chunk's
    // borders, and until it gets there the borders show as lines.
    let generated = gen.generate(sea.x, sea.y);
    {
        let map = app.world().resource::<ChunkMap>();
        let settled = map.chunks[&sea].light.as_ref().unwrap();
        let blocks = map.chunks[&sea].blocks.as_ref().unwrap();
        let mismatched = (0..blocks.len())
            .filter(|&i| blocks[i] == water && generated.light[i].sky != settled[i].sky)
            .count();
        assert_eq!(mismatched, 0, "the generator's sky fill disagrees with settled light under the sea");
    }

    let mut wrong = Vec::new();
    app.world_mut().resource_scope(|_, mut map: Mut<ChunkMap>| {
        let (mut queue, mut touched) = (Default::default(), Default::default());
        for z in 0..CHUNK_SIZE {
            for x in 0..CHUNK_SIZE {
                for y in 0..40 {
                    let pos = IVec3::new(sea.x * CHUNK_SIZE + x, y, sea.y * CHUNK_SIZE + z);
                    if map.get_block(pos) != water {
                        continue;
                    }
                    let before = map.get_light(pos);
                    craftmjne::light::recompute_light_cell(&mut map, &tables, pos, &mut queue, &mut touched);
                    if map.get_light(pos) != before {
                        wrong.push((pos, before.sky, map.get_light(pos).sky));
                    }
                }
            }
        }
    });
    assert!(wrong.is_empty(), "{} water cells not settled, e.g. {:?}", wrong.len(), &wrong[..wrong.len().min(3)]);
}

/// Mining straight down opens a shaft to the sky: sunlight has to follow
/// the hole all the way down as each block is broken.
#[test]
fn digging_a_shaft_lets_sunlight_down_it() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    run_until_lit(&mut app);

    let top = open_air_above_ground(&app) - IVec3::Y;
    for depth in 0..4 {
        let pos = top - IVec3::Y * depth;
        let prev = app.world_mut().resource_mut::<ChunkMap>().set_block(pos, 0).expect("chunk loaded");
        app.world_mut().send_event(BlockSetEvent { pos, id: 0, prev });
        app.update();
    }
    run_until_lit(&mut app);
    let map = app.world().resource::<ChunkMap>();
    for depth in 0..4 {
        let pos = top - IVec3::Y * depth;
        assert_eq!(map.get_light(pos).sky, [MAX_LIGHT; 3], "shaft cell {depth} deep isn't sunlit");
    }
}

/// Mining while the world around is still loading: the hole's light can't
/// wait behind every streaming chunk's light seeding. Digs as soon as the
/// spawn chunk exists, with lots of background light work still queued,
/// and gives the edit only a few frames.
#[test]
fn a_mined_hole_lights_up_even_while_chunks_are_still_loading() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    assert!(run_until(
        &mut app,
        |app| {
            let map = app.world().resource::<ChunkMap>();
            map.chunks.get(&IVec2::ZERO).is_some_and(|c| c.blocks.is_some()) && map.stats().0 >= 12
        },
        2000,
    ));
    // Pile on background work, like a dozen chunks landing at once would:
    // every cell of every loaded chunk, far more than a few frames can get
    // through. (Re-seeding chunks used to be enough, but seeding now skips
    // cells that can't change, so it barely queues anything.)
    {
        let coords: Vec<IVec2> = app.world().resource::<ChunkMap>().chunks.keys().copied().collect();
        let mut lights = app.world_mut().resource_mut::<LightQueue>();
        for coord in coords {
            for z in 0..CHUNK_SIZE {
                for x in 0..CHUNK_SIZE {
                    for y in 0..craftmjne::config::WORLD_HEIGHT {
                        lights.push(IVec3::new(coord.x * CHUNK_SIZE + x, y, coord.y * CHUNK_SIZE + z));
                    }
                }
            }
        }
    }
    let top = open_air_above_ground(&app) - IVec3::Y;
    let prev = app.world_mut().resource_mut::<ChunkMap>().set_block(top, 0).unwrap();
    app.world_mut().send_event(BlockSetEvent { pos: top, id: 0, prev });
    for _ in 0..3 {
        app.update();
    }
    assert!(!app.world().resource::<LightQueue>().is_empty(), "test setup: background work should remain");
    assert_eq!(app.world().resource::<ChunkMap>().get_light(top).sky, [MAX_LIGHT; 3]);
}

/// Streaming a world in while moving must not build a light backlog. A
/// chunk landing used to queue every cell whose light wasn't full sky (all
/// water) and every border cell, whether or not anything could change
/// them; the queue grew to ~870k cells while flying at render distance 8,
/// lighting lagged far behind the terrain, and growing the queue itself
/// stalled frames.
#[test]
fn streaming_while_moving_keeps_the_light_backlog_small() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    app.world_mut().resource_mut::<WorldSettings>().render_distance = 6;
    let mut most = 0;
    for frame in 0..600 {
        {
            let mut players = app.world_mut().query::<&mut Player>();
            let mut player = players.single_mut(app.world_mut()).unwrap();
            player.pos = Vec3::new(frame as f32 * 0.4, 50.0, 0.0);
            player.spawned = true;
            player.fly = true;
        }
        app.update();
        most = most.max(app.world().resource::<LightQueue>().len());
        std::thread::sleep(Duration::from_millis(2));
    }
    // How many chunks finish in those frames depends on how busy the machine
    // is (with the whole suite running in parallel it can fall well short),
    // so keep the player where they ended up and let generation catch up
    // before judging - the backlog is still measured the whole time.
    for _ in 0..3000 {
        if app.world().resource::<ChunkMap>().stats().0 > 150 {
            break;
        }
        app.update();
        most = most.max(app.world().resource::<LightQueue>().len());
        std::thread::sleep(Duration::from_millis(2));
    }
    let generated = app.world().resource::<ChunkMap>().stats().0;
    assert!(generated > 150, "test setup: only {generated} chunks streamed in");
    assert!(most < 40_000, "the light backlog reached {most} cells");
}

/// Far-away chunks are dropped from memory and come back exactly as they
/// were - their edits *and* fluid state - whether you walk back to them or
/// save and reload while they're unloaded.
#[test]
fn chunks_unloaded_far_away_come_back_exactly_as_they_were() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    assert!(run_until(&mut app, |app| app.world().resource::<ChunkMap>().stats().1 >= 9, 2000));

    let (stone, water) = {
        let reg = app.world().resource::<BlockRegistry>();
        (reg.id("stone"), reg.id("water"))
    };
    // A player edit (through the edit log)...
    let edited = open_air_above_ground(&app);
    let prev = app.world_mut().resource_mut::<ChunkMap>().set_block(edited, stone).unwrap();
    app.world_mut().send_event(BlockSetEvent { pos: edited, id: stone, prev });
    // ...and a fluid cell no edit records - a flowing level, as the fluid
    // sim would leave - which only the fluid save can bring back.
    let wet = open_air_run(&app, 2) + IVec3::X * 2;
    {
        let mut map = app.world_mut().resource_mut::<ChunkMap>();
        map.set_block(wet, water);
        map.set_fluid_level_raw(wet, 3);
    }
    app.update();
    let spawn = IVec2::ZERO;
    let capture = |app: &App| {
        let chunk = &app.world().resource::<ChunkMap>().chunks[&spawn];
        (chunk.blocks.clone().unwrap(), chunk.state.clone().unwrap())
    };
    let before = capture(&app);
    assert_eq!(before.0[craftmjne::config::block_index(
        wet.x as usize, wet.y as usize, wet.z as usize)], water);

    let fly_to = |app: &mut App, x: f32| {
        let mut players = app.world_mut().query::<&mut Player>();
        let mut player = players.single_mut(app.world_mut()).unwrap();
        player.pos = Vec3::new(x, 200.0, 8.0);
        player.spawned = true;
        player.fly = true;
    };
    let gone = |app: &mut App| !app.world().resource::<ChunkMap>().chunks.contains_key(&spawn);
    let back = |app: &mut App| {
        app.world().resource::<ChunkMap>().chunks.get(&spawn).is_some_and(|c| c.blocks.is_some())
    };

    // Away: the spawn chunk unloads, and memory holds only what's near.
    fly_to(&mut app, 16.0 * 20.0);
    assert!(run_until(&mut app, gone, 2000), "the spawn chunk never unloaded");
    let r = app.world().resource::<WorldSettings>().render_distance + craftmjne::world::UNLOAD_MARGIN;
    let loaded = app.world().resource::<ChunkMap>().chunks.len() as i32;
    assert!(loaded <= (2 * r + 1) * (2 * r + 1), "{loaded} chunks still loaded far from most of them");

    // Back again: exactly as it was.
    fly_to(&mut app, 8.0);
    assert!(run_until(&mut app, back, 2000), "the spawn chunk never came back");
    let after = capture(&app);
    assert!(after.0 == before.0, "blocks changed after unloading and reloading the chunk");
    assert!(after.1 == before.1, "fluid levels changed after unloading and reloading the chunk");

    // Away again, and save and reload while it's unloaded.
    fly_to(&mut app, 16.0 * 20.0);
    assert!(run_until(&mut app, gone, 2000));
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::MainMenu);
    app.update();
    let mut app2 = reload_app(&temp);
    fly_to(&mut app2, 8.0);
    assert!(run_until(&mut app2, back, 2000));
    let reloaded = capture(&app2);
    assert!(reloaded.0 == before.0, "blocks changed after a save made while the chunk was unloaded");
    assert!(reloaded.1 == before.1, "fluid changed after a save made while the chunk was unloaded");
}

/// Stands the player on dry ground with open air to the east (there's no
/// player physics in this app, so they're placed rather than dropped), and
/// returns where their feet are.
fn stand_on_ground(app: &mut App) -> Vec3 {
    assert!(run_until(app, |app| app.world().resource::<ChunkMap>().stats().0 >= 25, 2000));
    let cell = open_air_run(app, 6);
    let feet = cell.as_vec3() + Vec3::new(0.5, 0.0, 0.5);
    let world = app.world_mut();
    let mut player = world.query::<&mut Player>().single_mut(world).unwrap();
    player.pos = feet;
    player.spawned = true;
    feet
}

/// A mined block's drop lands, and walking into it puts it in the hotbar:
/// the whole item pipeline through the real schedule.
#[test]
fn a_dropped_item_falls_and_is_picked_up_into_the_hotbar() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    let feet = stand_on_ground(&mut app);
    let dirt = app.world().resource::<craftmjne::item_registry::ItemRegistry>().id("dirt");

    // Dropped out of reach first: it should land and wait.
    let away = feet + Vec3::new(4.0, 2.0, 0.0);
    app.world_mut().send_event(SpawnDrop {
        pos: away,
        stack: ItemStack::new(dirt, 3),
        vel: Vec3::ZERO,
        pickup_delay: 0.0,
    });
    for _ in 0..30 {
        app.update();
        std::thread::sleep(Duration::from_millis(5));
    }
    let item_y = {
        let world = app.world_mut();
        let items: Vec<f32> = world.query::<&DroppedItem>().iter(world).map(|i| i.pos.y).collect();
        assert_eq!(items.len(), 1, "the drop didn't spawn (or was picked up from four blocks away)");
        items[0]
    };
    assert!(item_y < away.y, "the item didn't fall");
    assert!(app.world().resource::<Hotbar>().slots.iter().all(|s| s.is_empty()));

    // Then right at the player's feet: picked up.
    app.world_mut().send_event(SpawnDrop {
        pos: feet + Vec3::Y * 0.5,
        stack: ItemStack::new(dirt, 2),
        vel: Vec3::ZERO,
        pickup_delay: 0.0,
    });
    for _ in 0..5 {
        app.update();
    }
    let hotbar = app.world().resource::<Hotbar>();
    assert_eq!(hotbar.slots[0], ItemStack::new(dirt, 2));
    let world = app.world_mut();
    assert_eq!(world.query::<&DroppedItem>().iter(world).count(), 1, "only the far item is left");
}

/// What the player carries, their health and breath, and items lying on
/// the ground all come back after leaving and reloading the world.
#[test]
fn inventory_health_and_dropped_items_survive_a_reload() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    let feet = stand_on_ground(&mut app);
    let (dirt, log) = {
        let registry = app.world().resource::<craftmjne::item_registry::ItemRegistry>();
        (registry.id("dirt"), registry.id("log"))
    };
    {
        let mut hotbar = app.world_mut().resource_mut::<Hotbar>();
        hotbar.slots[2] = ItemStack::new(dirt, 17);
        hotbar.selected = 2;
    }
    app.world_mut().resource_mut::<Inventory>().slots[5] = ItemStack::new(log, 4);
    let stick = app.world().resource::<craftmjne::item_registry::ItemRegistry>().id("stick");
    app.world_mut().resource_mut::<craftmjne::inventory::HeldStack>().0 = ItemStack::new(stick, 3);
    // Discovered earlier but no longer carried: only the save remembers it.
    let twig = app.world().resource::<craftmjne::item_registry::ItemRegistry>().id("twig");
    app.world_mut().resource_mut::<craftmjne::crafting::KnownItems>().0.insert(twig);
    {
        let world = app.world_mut();
        let mut player = world.query::<&mut Player>().single_mut(world).unwrap();
        player.vitals = craftmjne::health::Vitals::restored(11.0, 6.0);
    }
    app.world_mut().send_event(SpawnDrop {
        pos: feet + Vec3::new(5.0, 1.0, 5.0),
        stack: ItemStack::new(log, 9),
        vel: Vec3::ZERO,
        pickup_delay: 0.0,
    });
    app.update();

    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::MainMenu);
    app.update(); // `exit_world` saves, then the items are despawned
    {
        let world = app.world_mut();
        assert_eq!(world.query::<&DroppedItem>().iter(world).count(), 0, "items left behind in the menu");
    }

    let mut app2 = reload_app(&temp);
    app2.update(); // the loaded items spawn
    let hotbar = app2.world().resource::<Hotbar>();
    assert_eq!(hotbar.slots[2], ItemStack::new(dirt, 17));
    assert_eq!(hotbar.selected, 2);
    assert_eq!(app2.world().resource::<Inventory>().slots[5], ItemStack::new(log, 4));
    // The stick on the cursor went back into the hotbar's first free slot,
    // and everything held was remembered as discovered.
    assert_eq!(app2.world().resource::<Hotbar>().slots[0], ItemStack::new(stick, 3));
    let known = &app2.world().resource::<craftmjne::crafting::KnownItems>().0;
    assert!(known.contains(&dirt) && known.contains(&log) && known.contains(&stick), "{known:?}");
    let twig = app2.world().resource::<craftmjne::item_registry::ItemRegistry>().id("twig");
    assert!(app2.world().resource::<craftmjne::crafting::KnownItems>().0.contains(&twig), "forgot the twig");
    let world = app2.world_mut();
    let player = world.query::<&Player>().single(world).unwrap();
    assert_eq!((player.vitals.health, player.vitals.air), (11.0, 6.0));
    let items: Vec<(ItemStack, Vec3)> = world.query::<&DroppedItem>().iter(world).map(|i| (i.stack, i.pos)).collect();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].0, ItemStack::new(log, 9));
    assert!(items[0].1.distance(feet + Vec3::new(5.0, 1.0, 5.0)) < 1.5, "item moved to {:?}", items[0].1);
}

/// A tool's quality lives on its stack, so it has to ride along through the
/// hotbar, storage, the cursor and a dropped item, and come back exactly -
/// two tools of one kind but different quality are different things.
#[test]
fn a_tools_quality_survives_a_reload_in_every_place_it_can_sit() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    let items = app.world().resource::<craftmjne::item_registry::ItemRegistry>();
    let (pick, axe, dirt) = (items.id("stone_pickaxe"), items.id("stone_axe"), items.id("dirt"));
    app.world_mut().resource_mut::<Hotbar>().slots[1] = ItemStack::new(pick, 1).with_quality(83);
    app.world_mut().resource_mut::<Inventory>().slots[3] = ItemStack::new(pick, 1).with_quality(7);
    app.world_mut().resource_mut::<Inventory>().slots[4] = ItemStack::new(dirt, 5);
    let feet = {
        let world = app.world_mut();
        world.query::<&Player>().single(world).unwrap().pos
    };
    app.world_mut().send_event(SpawnDrop {
        pos: feet + Vec3::new(5.0, 1.0, 5.0),
        stack: ItemStack::new(axe, 1).with_quality(100),
        vel: Vec3::ZERO,
        pickup_delay: 0.0,
    });
    app.update();

    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::MainMenu);
    app.update();

    let mut app2 = reload_app(&temp);
    app2.update();
    assert_eq!(app2.world().resource::<Hotbar>().slots[1], ItemStack::new(pick, 1).with_quality(83));
    let storage = app2.world().resource::<Inventory>();
    assert_eq!(storage.slots[3], ItemStack::new(pick, 1).with_quality(7));
    assert_eq!(storage.slots[4], ItemStack::new(dirt, 5), "an ordinary stack still has no quality");
    let world = app2.world_mut();
    let dropped: Vec<ItemStack> = world.query::<&DroppedItem>().iter(world).map(|i| i.stack).collect();
    assert_eq!(dropped, vec![ItemStack::new(axe, 1).with_quality(100)], "the dropped axe lost its quality");
}

/// A new world starts with nothing carried even if the previous world in
/// the same session had a full inventory - the hotbar and storage are
/// resources that outlive a world, so loading has to reset them.
#[test]
fn a_new_world_does_not_inherit_the_last_worlds_inventory() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    let dirt = app.world().resource::<craftmjne::item_registry::ItemRegistry>().id("dirt");
    app.world_mut().resource_mut::<Hotbar>().slots[0] = ItemStack::new(dirt, 5);
    app.world_mut().resource_mut::<Inventory>().slots[0] = ItemStack::new(dirt, 5);
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::MainMenu);
    app.update();

    let (slug, meta) =
        app.world().resource::<SaveStore>().create_world("Second", 8, GameMode::Survival).unwrap();
    app.world_mut().insert_resource(ActiveWorld { slug, meta });
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::InGame);
    app.update();
    assert!(app.world().resource::<Hotbar>().slots.iter().all(|s| s.is_empty()));
    assert!(app.world().resource::<Inventory>().slots.iter().all(|s| s.is_empty()));
}

/// A summoned dummy is part of the world's save: leave, come back, and it's
/// where it was, facing the same way - and a world with none has none.
#[test]
fn a_training_dummy_survives_leaving_and_reentering_a_world() {
    use craftmjne::entities::{EntityRegistry, SpawnEntity, WorldEntity};
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    let kind = app.world().resource::<EntityRegistry>().by_name("training_dummy").unwrap();
    app.world_mut().send_event(SpawnEntity::at(kind, Vec3::new(20.5, 33.0, -4.5), 1.25));
    app.update();
    app.update();
    assert_eq!(app.world_mut().query::<&WorldEntity>().iter(app.world()).count(), 1);

    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::MainMenu);
    app.update(); // saves, and the entity is despawned with the world
    assert_eq!(app.world_mut().query::<&WorldEntity>().iter(app.world()).count(), 0);

    let mut app2 = reload_app(&temp);
    app2.update();
    app2.update();
    let found: Vec<_> = app2.world_mut().query::<&WorldEntity>().iter(app2.world()).cloned().collect();
    assert_eq!(found.len(), 1, "the dummy came back exactly once");
    assert_eq!(found[0].kind, kind);
    assert_eq!(found[0].pos, Vec3::new(20.5, 33.0, -4.5));
    assert_eq!(found[0].yaw, 1.25);
}

/// The dummy is a pair of real blocks; its visible model is bookkeeping that
/// follows them. Placing makes a model, breaking removes it, and after a
/// leave-and-return the blocks (saved as edits) bring the model back.
#[test]
fn the_dummy_block_shows_its_model_and_it_follows_the_block_through_a_reload() {
    use craftmjne::entities::BlockModel;
    use craftmjne::world::BlockSetEvent;
    let models = |app: &mut App| -> Vec<IVec3> { app.world_mut().query::<&BlockModel>().iter(app.world()).map(|m| m.cell).collect() };
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    assert!(run_until(&mut app, |app| app.world().resource::<ChunkMap>().stats().1 >= 9, 2000));

    let (lower, upper, base) = {
        let reg = app.world().resource::<craftmjne::blocks::BlockRegistry>();
        let tables = app.world().resource::<craftmjne::blocks::BlockTables>().clone();
        let y = app.world().resource::<ChunkMap>().surface_y(&tables.0, 8, 8).expect("spawn column");
        (reg.id("training_dummy"), reg.id("training_dummy_top"), IVec3::new(8, y + 1, 8))
    };
    {
        let mut map = app.world_mut().resource_mut::<ChunkMap>();
        let prev_low = map.set_block(base, lower).unwrap();
        let prev_up = map.set_block(base + IVec3::Y, upper).unwrap();
        let mut events = app.world_mut().resource_mut::<Events<BlockSetEvent>>();
        events.send(BlockSetEvent { pos: base, id: lower, prev: prev_low });
        events.send(BlockSetEvent { pos: base + IVec3::Y, id: upper, prev: prev_up });
    }
    assert!(run_until(&mut app, |app| !models(app).is_empty(), 500), "a model appeared");
    app.update();
    app.update();
    assert_eq!(models(&mut app), vec![base], "one model, in the lower cell, and the upper half has none");
    let tf = app.world_mut().query::<(&BlockModel, &Transform)>().iter(app.world()).next().unwrap().1.translation;
    assert_eq!(tf, Vec3::new(8.5, base.y as f32, 8.5));

    // Leave and come back: the blocks are saved, the model is not.
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::MainMenu);
    app.update();
    let mut app2 = reload_app(&temp);
    assert!(run_until(&mut app2, |app| app.world().resource::<ChunkMap>().stats().1 >= 9, 2000));
    assert!(run_until(&mut app2, |app| !models(app).is_empty(), 1000), "the model came back with its block");
    app2.update();
    app2.update();
    assert_eq!(models(&mut app2), vec![base], "exactly one model after the reload");

    // Break the lower half: the model goes.
    {
        let mut map = app2.world_mut().resource_mut::<ChunkMap>();
        let prev = map.set_block(base, 0).unwrap();
        app2.world_mut().resource_mut::<Events<BlockSetEvent>>().send(BlockSetEvent { pos: base, id: 0, prev });
    }
    app2.update();
    app2.update();
    app2.update();
    assert!(models(&mut app2).is_empty(), "no block, no model");
}

/// A thrown pebble flies, hits the ground, reports the hit, and lands as an
/// ordinary item that can be picked up again.
#[test]
fn a_thrown_pebble_hits_the_ground_and_lands_as_an_item() {
    use craftmjne::items::{DroppedItem, ProjectileHit, SpawnProjectile};
    #[derive(Resource, Default)]
    struct Hits(Vec<ProjectileHit>);
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    app.init_resource::<Hits>();
    app.add_systems(Update, |mut events: EventReader<ProjectileHit>, mut log: ResMut<Hits>| {
        log.0.extend(events.read().copied());
    });
    assert!(run_until(&mut app, |app| app.world().resource::<ChunkMap>().stats().1 >= 9, 2000));
    let (pebble, ground) = {
        let items = app.world().resource::<craftmjne::item_registry::ItemRegistry>();
        let tables = app.world().resource::<craftmjne::blocks::BlockTables>().clone();
        let y = app.world().resource::<ChunkMap>().surface_y(&tables.0, 8, 8).expect("spawn column");
        (items.id("pebble"), IVec3::new(8, y, 8))
    };
    app.world_mut().send_event(SpawnProjectile {
        pos: Vec3::new(8.5, ground.y as f32 + 4.5, 8.5),
        stack: craftmjne::item_registry::ItemStack::new(pebble, 1),
        vel: Vec3::new(0.0, -12.0, 0.0),
        mass: 0.05,
        spec: Default::default(),
    });
    assert!(run_until(&mut app, |app| !app.world().resource::<Hits>().0.is_empty(), 500), "it hit something");
    let hit = app.world().resource::<Hits>().0[0];
    assert_eq!(hit.cell, ground, "the cell it struck is the ground under it");
    assert_eq!(hit.mass, 0.05);
    assert!(hit.speed > 10.0, "it was still moving fast: {}", hit.speed);
    // It's now an ordinary dropped item, no longer in flight.
    app.update();
    let items: Vec<_> = app.world_mut().query::<&DroppedItem>().iter(app.world()).map(|i| (i.stack.id, i.thrown_mass)).collect();
    assert_eq!(items, vec![(pebble, None)]);
}

/// A thrown javelin bursts where it lands, and nothing of it is left to pick up.
#[test]
fn a_thrown_javelin_bursts_and_is_gone() {
    use craftmjne::items::{DroppedItem, SpawnProjectile};
    use craftmjne::particles::BurstEvent;
    #[derive(Resource, Default)]
    struct Bursts(Vec<BurstEvent>);
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    app.init_resource::<Bursts>();
    app.add_systems(Update, |mut events: EventReader<BurstEvent>, mut log: ResMut<Bursts>| {
        log.0.extend(events.read().copied());
    });
    assert!(run_until(&mut app, |app| app.world().resource::<ChunkMap>().stats().1 >= 9, 2000));
    let start = open_air_run(&app, 2);
    let (javelin, spec) = {
        let items = app.world().resource::<craftmjne::item_registry::ItemRegistry>();
        let id = items.id("cattail_javelin");
        (id, items.throw_spec(id))
    };
    app.world_mut().send_event(SpawnProjectile {
        pos: start.as_vec3() + Vec3::new(0.5, 3.0, 0.5),
        stack: craftmjne::item_registry::ItemStack::new(javelin, 1),
        vel: Vec3::new(0.0, -10.0, 0.0),
        mass: 0.6,
        spec,
    });
    assert!(run_until(&mut app, |app| !app.world().resource::<Bursts>().0.is_empty(), 1500), "it burst");
    app.update();
    app.update();
    assert_eq!(app.world().resource::<Bursts>().0.len(), 1);
    assert_eq!(app.world_mut().query::<&DroppedItem>().iter(app.world()).filter(|i| i.stack.id == javelin).count(), 0);
}

/// A pebble shatters glass and loses most of its speed doing it: one throw
/// gets through two panes and stalls on the third, and a second finishes it.
#[test]
fn a_thrown_pebble_shatters_up_to_two_panes_and_a_second_one_the_third() {
    use craftmjne::items::{throw_speed, DroppedItem, SpawnProjectile};
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    assert!(run_until(&mut app, |app| app.world().resource::<ChunkMap>().stats().0 >= 25, 2000));
    let start = open_air_run(&app, 8);
    let (pebble, glass) = {
        let items = app.world().resource::<craftmjne::item_registry::ItemRegistry>();
        let blocks = app.world().resource::<craftmjne::blocks::BlockRegistry>();
        (items.id("pebble"), blocks.id("glass"))
    };
    let panes: Vec<IVec3> = (2..5).map(|dx| start + IVec3::X * dx).collect();
    for &p in &panes {
        app.world_mut().resource_mut::<ChunkMap>().set_block(p, glass);
    }
    let throw = |app: &mut App| {
        app.world_mut().send_event(SpawnProjectile {
            pos: start.as_vec3() + Vec3::new(0.5, 0.8, 0.5),
            stack: craftmjne::item_registry::ItemStack::new(pebble, 1),
            vel: Vec3::X * throw_speed(0.05),
            mass: 0.05,
            spec: Default::default(),
        });
    };
    let in_flight = |app: &mut App| {
        app.world_mut().query::<&DroppedItem>().iter(app.world()).filter(|i| i.thrown_mass.is_some()).count()
    };
    let pane_states = |app: &App| -> Vec<bool> {
        let map = app.world().resource::<ChunkMap>();
        panes.iter().map(|&p| map.get_block(p) == glass).collect()
    };

    throw(&mut app);
    assert!(run_until(&mut app, |app| app.world().resource::<ChunkMap>().get_block(panes[0]) != glass, 500), "first pane breaks");
    let landed = run_until(&mut app, |app| {
        app.world_mut().query::<&DroppedItem>().iter(app.world()).all(|i| i.thrown_mass.is_none())
    }, 1500);
    assert!(landed, "the pebble comes to rest; panes {:?}", pane_states(&app));
    assert_eq!(in_flight(&mut app), 0);
    assert_eq!(pane_states(&app), vec![false, false, true], "two panes broke, the third held");

    throw(&mut app);
    assert!(run_until(&mut app, |app| pane_states(app)[2] == false, 500), "a second pebble breaks the last pane");
}

/// `/blockstate` end to end: a request changes a placed log's axis through
/// the real schedule, and the change survives leaving and re-entering the
/// world (it rides the edit log like any placement).
#[test]
fn a_state_edit_changes_the_block_and_survives_a_reload() {
    use craftmjne::blocks::AXIS_X;
    use craftmjne::states::StateEditRequest;
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    assert!(run_until(&mut app, |app| app.world().resource::<ChunkMap>().stats().0 >= 25, 2000));
    let pos = open_air_run(&app, 2);
    let log = app.world().resource::<craftmjne::blocks::BlockRegistry>().id("log");
    app.world_mut().resource_mut::<ChunkMap>().set_block(pos, log);
    app.world_mut().send_event(craftmjne::world::BlockSetEvent { pos, id: log, prev: craftmjne::blocks::AIR });
    app.world_mut().send_event(StateEditRequest { pos, tag: Some("axis".into()), value: Some("x".into()) });
    app.update();
    app.update();
    assert_eq!(app.world().resource::<ChunkMap>().get_axis(pos), AXIS_X);
    assert_eq!(app.world().resource::<ChunkMap>().get_block(pos), log);

    // Leave (saving) and come back: the new axis is still there.
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::MainMenu);
    app.update();
    let mut app2 = reload_app(&temp);
    assert!(run_until(&mut app2, |a| a.world().resource::<ChunkMap>().is_loaded(pos), 2000));
    assert_eq!(app2.world().resource::<ChunkMap>().get_block(pos), log);
    assert_eq!(app2.world().resource::<ChunkMap>().get_axis(pos), AXIS_X, "the axis was saved");
}

/// A cell's whole state word is saved with its edit, not just the axis: bits
/// no built-in tag owns (what a mod block's own states live in) come back
/// after leaving and re-entering the world, and a later replacement clears them.
#[test]
fn a_cells_whole_state_word_survives_a_reload() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    assert!(run_until(&mut app, |app| app.world().resource::<ChunkMap>().stats().0 >= 25, 2000));
    let pos = open_air_run(&app, 2);
    let stone = app.world().resource::<craftmjne::blocks::BlockRegistry>().id("stone");
    let word: u16 = 0b11_0101_1010_0110;
    {
        let mut map = app.world_mut().resource_mut::<ChunkMap>();
        map.set_block(pos, stone);
        map.set_state_word_raw(pos, word);
    }
    app.world_mut().send_event(BlockSetEvent { pos, id: stone, prev: craftmjne::blocks::AIR });
    app.update();
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::MainMenu);
    app.update();

    let mut app2 = reload_app(&temp);
    assert!(run_until(&mut app2, |a| a.world().resource::<ChunkMap>().is_loaded(pos), 2000));
    assert_eq!(app2.world().resource::<ChunkMap>().get_block(pos), stone);
    assert_eq!(app2.world().resource::<ChunkMap>().state_word(pos), word, "every bit came back");
}

/// Slabs, stairs and big blocks are saved in the world with the edit, and their state tags
/// read the same after leaving and re-entering it.
#[test]
fn shapes_and_their_state_tags_survive_a_reload() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    assert!(run_until(&mut app, |app| app.world().resource::<ChunkMap>().stats().0 >= 25, 2000));
    let at = open_air_run(&app, 10);
    let blocks = ["brick_slab#top", "plank_slab#w", "brick_slab+plank_slab#n", "brick_stairs#e_top_ol", "plank_stairs#wall_sr", "kiln#w3", "crafting_bench#n1", "brick_slab@water", "plank_stairs#e_top@water"];
    let placed: Vec<(IVec3, &str)> = blocks.iter().enumerate().map(|(i, b)| (at + IVec3::X * i as i32, *b)).collect();
    for &(pos, name) in &placed {
        let id = app.world().resource::<craftmjne::blocks::BlockRegistry>().id(name);
        app.world_mut().resource_mut::<ChunkMap>().set_block(pos, id);
        app.world_mut().send_event(BlockSetEvent { pos, id, prev: craftmjne::blocks::AIR });
    }
    app.update();
    let tags = |app: &App, pos: IVec3| {
        let world = app.world();
        let (map, registry, tables) = (world.resource::<ChunkMap>(), world.resource::<craftmjne::blocks::BlockRegistry>(), world.resource::<craftmjne::blocks::BlockTables>());
        let states = craftmjne::states::read_states(map, registry, &tables.0, pos);
        (registry.def(map.get_block(pos)).id.clone(), states.into_iter().map(|s| (s.name, s.value)).collect::<Vec<_>>())
    };
    let before: Vec<_> = placed.iter().map(|&(pos, _)| tags(&app, pos)).collect();
    assert!(before.iter().all(|(_, states)| !states.is_empty()), "{before:?}");
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::MainMenu);
    app.update();

    let mut app2 = reload_app(&temp);
    assert!(run_until(&mut app2, |a| placed.iter().all(|&(p, _)| a.world().resource::<ChunkMap>().is_loaded(p)), 2000));
    for (&(pos, name), was) in placed.iter().zip(&before) {
        assert_eq!(&tags(&app2, pos), was, "{name}");
        assert_eq!(was.0, name);
    }
}

/// A cell's extended state bytes are saved with its edit and come back after a
/// reload, and replacing the block clears them (so a later save drops them).
#[test]
fn a_cells_extended_state_survives_a_reload_and_is_cleared_when_replaced() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    assert!(run_until(&mut app, |app| app.world().resource::<ChunkMap>().stats().0 >= 25, 2000));
    let pos = open_air_run(&app, 4);
    let (kept, replaced) = (pos, pos + IVec3::X * 2);
    let stone = app.world().resource::<craftmjne::blocks::BlockRegistry>().id("stone");
    let bytes: Box<[u8]> = vec![1, 0, 200, 3, 0, 0, 77].into_boxed_slice();
    for p in [kept, replaced] {
        let mut map = app.world_mut().resource_mut::<ChunkMap>();
        map.set_block(p, stone);
        map.set_extended_raw(p, Some(bytes.clone()));
        app.world_mut().send_event(BlockSetEvent { pos: p, id: stone, prev: craftmjne::blocks::AIR });
    }
    app.update();
    // Replace one: its bytes must not follow it into the save.
    let dirt = app.world().resource::<craftmjne::blocks::BlockRegistry>().id("dirt");
    app.world_mut().resource_mut::<ChunkMap>().set_block(replaced, dirt);
    app.world_mut().send_event(BlockSetEvent { pos: replaced, id: dirt, prev: stone });
    app.update();
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::MainMenu);
    app.update();

    let mut app2 = reload_app(&temp);
    assert!(run_until(&mut app2, |a| a.world().resource::<ChunkMap>().is_loaded(kept), 2000));
    let map = app2.world().resource::<ChunkMap>();
    assert_eq!(map.extended_state(kept), Some(&bytes[..]), "every byte came back");
    assert_eq!(map.get_block(replaced), dirt);
    assert!(map.extended_state(replaced).is_none(), "replaced, so nothing carried over");
}

// ---- mods ------------------------------------------------------------

/// A scratch "installed mods" folder with one mod in it: `<id>` adds a block
/// `<id>_block` and makes dirt slow to mine.
fn install_test_mod(root: &std::path::Path, id: &str) -> std::path::PathBuf {
    let installed = root.join("installed-mods");
    let dir = installed.join(id);
    std::fs::create_dir_all(dir.join("blocks")).unwrap();
    std::fs::write(dir.join("mod.json"), format!(r#"{{"id": "{id}", "name": "{id}"}}"#)).unwrap();
    std::fs::write(dir.join("blocks").join(format!("{id}_block.json")), format!(r#"{{"id": "{id}_block", "hardness": 3.0}}"#)).unwrap();
    std::fs::write(dir.join("blocks").join("dirt.json"), r#"{"id": "craftmjne:dirt", "hardness": 20.0}"#).unwrap();
    installed
}

/// The headless app with no world entered yet, pointing at `installed` for mods.
fn app_without_a_world(temp: &TempSaves, installed: &std::path::Path) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), StatesPlugin));
    app.init_asset::<Mesh>();
    app.init_asset::<Image>();
    app.init_asset::<ChunkMaterial>();
    app.insert_resource(WorldSettings { seed: 7, render_distance: 2 });
    app.insert_resource(SaveStore::at(temp.0.clone()));
    app.insert_resource(ChunkMaterials { solid: Handle::default(), water: Handle::default() });
    app.insert_resource(craftmjne::mods::InstalledMods(installed.to_path_buf()));
    app.init_state::<AppState>();
    add_gameplay(&mut app);
    app.world_mut().spawn(Player::default());
    app.update(); // startup: builds the core content
    app
}

fn enter(app: &mut App, slug: String, meta: craftmjne::save::WorldMeta) {
    app.world_mut().insert_resource(ActiveWorld { slug, meta });
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::InGame);
    app.update();
    app.update();
}

fn leave(app: &mut App) {
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::MainMenu);
    app.update();
    app.update();
}

fn in_game(app: &App) -> bool {
    *app.world().resource::<State<AppState>>().get() == AppState::InGame
}

/// A world made with a mod gets the mod's blocks and changes, plays normally,
/// and the next world - made without it - gets the plain game back.
#[test]
fn a_world_gets_its_own_mods_content_and_the_next_world_gets_it_back_without_them() {
    use craftmjne::mods::{create_world_with_mods, ModSetup};
    let temp = temp_saves();
    let installed = install_test_mod(&temp.0, "gizmo");
    let mut app = app_without_a_world(&temp, &installed);
    let dirt = |app: &App| {
        let r = app.world().resource::<BlockRegistry>();
        r.def(r.id("dirt")).hardness
    };
    assert_eq!(dirt(&app), 0.5, "the core game is loaded before any world");
    assert!(app.world().resource::<BlockRegistry>().by_name("gizmo:gizmo_block").is_err());

    let store = SaveStore::at(temp.0.clone());
    let (slug, meta) = create_world_with_mods(&store, "Modded", 7, GameMode::Survival, &ModSetup::Instance(vec!["gizmo".into()]), &installed).unwrap();
    enter(&mut app, slug, meta);
    assert!(in_game(&app));
    assert_eq!(dirt(&app), 20.0, "the mod changed dirt in this world");
    let gizmo = app.world().resource::<BlockRegistry>().id("gizmo:gizmo_block");
    assert!(app.world().resource::<craftmjne::blocks::BlockTables>().0.solid.len() > gizmo as usize, "tables were rebuilt for it");
    assert!(run_until(&mut app, |app| app.world().resource::<ChunkMap>().stats().0 >= 9, 2000), "the modded world streams terrain");

    // Back out, into a world with no mods: everything is as the core game has it.
    leave(&mut app);
    let (slug2, meta2) = store.create_world("Plain", 8, GameMode::Survival).unwrap();
    enter(&mut app, slug2, meta2);
    assert!(in_game(&app));
    assert_eq!(dirt(&app), 0.5, "taking the mod off puts dirt back");
    assert!(app.world().resource::<BlockRegistry>().by_name("gizmo:gizmo_block").is_err());
}

/// A world whose mod has gone missing doesn't open, says why, and the rest of the
/// game keeps working.
#[test]
fn a_world_with_a_missing_mod_goes_back_to_the_menu_with_a_message() {
    use craftmjne::mods::{create_world_with_mods, MenuNotice, ModSetup};
    let temp = temp_saves();
    let installed = install_test_mod(&temp.0, "gizmo");
    let mut app = app_without_a_world(&temp, &installed);
    let store = SaveStore::at(temp.0.clone());
    let (slug, meta) = create_world_with_mods(&store, "Needs", 7, GameMode::Survival, &ModSetup::Instance(vec!["gizmo".into()]), &installed).unwrap();
    // The world already holds a block only the mod knows about.
    let mut data = store.load_data(&slug);
    data.edits.push(craftmjne::save::BlockEdit { x: 1, y: 40, z: 1, block: "gizmo:gizmo_block".into(), axis: 0, state: Some(0), ext: None });
    store.save_data(&slug, &data).unwrap();
    std::fs::remove_dir_all(installed.join("gizmo")).unwrap();
    enter(&mut app, slug.clone(), meta);
    assert!(!in_game(&app), "refused to open");
    let after = store.load_data(&slug);
    assert!(after.edits.iter().any(|e| e.block == "gizmo:gizmo_block"), "the refused world's save was not overwritten");
    let notice = app.world().resource::<MenuNotice>().0.clone().expect("a message");
    assert!(notice.contains("gizmo"), "{notice}");
    // And a normal world still opens afterwards.
    let (slug2, meta2) = store.create_world("Fine", 9, GameMode::Survival).unwrap();
    enter(&mut app, slug2, meta2);
    assert!(in_game(&app));
}

/// A branch plays with its host's mods and keeps none of its own.
#[test]
fn a_branch_world_plays_with_its_hosts_mods() {
    use craftmjne::mods::{create_world_with_mods, ModSetup};
    let temp = temp_saves();
    let installed = install_test_mod(&temp.0, "gizmo");
    let mut app = app_without_a_world(&temp, &installed);
    let store = SaveStore::at(temp.0.clone());
    let (host, _) = create_world_with_mods(&store, "Host", 7, GameMode::Survival, &ModSetup::World(vec!["gizmo".into()]), &installed).unwrap();
    // The host's copy is what counts: the game's own folder can lose the mod.
    std::fs::remove_dir_all(installed.join("gizmo")).unwrap();
    let (slug, meta) = create_world_with_mods(&store, "Branch", 8, GameMode::Survival, &ModSetup::Branch(host), &installed).unwrap();
    assert!(!store.world_mods_dir(&slug).exists());
    enter(&mut app, slug, meta);
    assert!(in_game(&app));
    assert!(app.world().resource::<BlockRegistry>().by_name("gizmo:gizmo_block").is_ok());
}

/// Two mods that declare the same id both work in one world: the conflict manager
/// renames them, both sets of blocks exist, and the world remembers the names.
#[test]
fn two_mods_declaring_the_same_id_both_load_under_numbered_names_and_the_world_remembers() {
    use craftmjne::mods::{create_world_with_mods, ModSetup};
    let temp = temp_saves();
    let installed = temp.0.join("installed-mods");
    for (folder, hardness) in [("first", 2.0), ("second", 5.0)] {
        let dir = installed.join(folder);
        std::fs::create_dir_all(dir.join("blocks")).unwrap();
        std::fs::write(dir.join("mod.json"), r#"{"id": "granite_pack"}"#).unwrap();
        std::fs::write(dir.join("blocks").join("granite.json"), format!(r#"{{"id": "granite", "hardness": {hardness}}}"#)).unwrap();
    }
    let mut app = app_without_a_world(&temp, &installed);
    let store = SaveStore::at(temp.0.clone());
    let setup = ModSetup::Instance(vec!["first".into(), "second".into()]);
    let (slug, meta) = create_world_with_mods(&store, "Both", 7, GameMode::Survival, &setup, &installed).unwrap();
    enter(&mut app, slug.clone(), meta);
    assert!(in_game(&app));
    let reg = app.world().resource::<BlockRegistry>();
    assert_eq!(reg.def(reg.id("granite_pack_1:granite")).hardness, 2.0);
    assert_eq!(reg.def(reg.id("granite_pack_2:granite")).hardness, 5.0);
    assert!(reg.by_name("granite_pack:granite").is_err(), "the clashing id itself is no one's");
    let saved = store.load_meta(&slug).unwrap();
    assert_eq!(saved.mod_ids.get("first").map(String::as_str), Some("granite_pack_1"));
}

/// Turning a mod off and on again loses nothing: while it's off the blocks and items
/// made with it are out of the world but still in the save, and they come back
/// (the block in place, the items in the pack) when the mod does.
#[test]
fn turning_a_mod_off_and_on_loses_nothing_it_made() {
    use craftmjne::mods::{create_world_with_mods, set_world_mods, ModSetup};
    let temp = temp_saves();
    let installed = install_test_mod(&temp.0, "gizmo");
    let mut app = app_without_a_world(&temp, &installed);
    let store = SaveStore::at(temp.0.clone());
    let (slug, meta) = create_world_with_mods(&store, "Shelf", 7, GameMode::Survival, &ModSetup::Instance(vec!["gizmo".into()]), &installed).unwrap();

    // With the mod on: build with its block and carry its item.
    enter(&mut app, slug.clone(), meta);
    assert!(run_until(&mut app, |a| a.world().resource::<ChunkMap>().stats().0 >= 25, 2000));
    let pos = open_air_run(&app, 2);
    let (block, item) = {
        let blocks = app.world().resource::<BlockRegistry>();
        let items = app.world().resource::<craftmjne::item_registry::ItemRegistry>();
        (blocks.id("gizmo:gizmo_block"), items.id("gizmo:gizmo_block"))
    };
    app.world_mut().resource_mut::<ChunkMap>().set_block(pos, block);
    app.world_mut().send_event(BlockSetEvent { pos, id: block, prev: craftmjne::blocks::AIR });
    app.world_mut().resource_mut::<Hotbar>().slots[0] = ItemStack::new(item, 5);
    app.update();
    leave(&mut app);
    assert!(store.load_data(&slug).edits.iter().any(|e| e.block == "gizmo:gizmo_block"));

    // Turn it off and play: the block and item are gone from the world...
    set_world_mods(&store, &slug, &installed, &[]).unwrap();
    let meta = store.load_meta(&slug).unwrap();
    enter(&mut app, slug.clone(), meta);
    assert!(in_game(&app));
    assert!(run_until(&mut app, |a| a.world().resource::<ChunkMap>().is_loaded(pos), 2000));
    assert_ne!(app.world().resource::<ChunkMap>().get_block(pos), block, "no such block without the mod");
    assert!(app.world().resource::<Hotbar>().slots[0].is_empty());
    leave(&mut app);
    // ...but not from the save.
    let saved = store.load_data(&slug);
    assert!(saved.edits.iter().any(|e| e.block == "gizmo:gizmo_block"), "the edit is still in the file");
    assert!(saved.shelved_items.iter().any(|s| s.block == "gizmo:gizmo_block" && s.count == 5), "and so is the item");

    // Turn it back on: both return.
    set_world_mods(&store, &slug, &installed, &["gizmo".to_string()]).unwrap();
    let meta = store.load_meta(&slug).unwrap();
    enter(&mut app, slug.clone(), meta);
    assert!(in_game(&app));
    assert!(run_until(&mut app, |a| a.world().resource::<ChunkMap>().is_loaded(pos), 2000));
    let block = app.world().resource::<BlockRegistry>().id("gizmo:gizmo_block");
    assert_eq!(app.world().resource::<ChunkMap>().get_block(pos), block, "the block is back where it was");
    let items = app.world().resource::<craftmjne::item_registry::ItemRegistry>();
    let item = items.id("gizmo:gizmo_block");
    let hotbar = app.world().resource::<Hotbar>();
    let carried: u32 = hotbar.slots.iter().filter(|s| s.id == item).map(|s| s.count).sum();
    assert_eq!(carried, 5, "the five items are back in the pack");
    leave(&mut app);
    assert!(store.load_data(&slug).shelved_items.is_empty(), "nothing is left on the shelf");
}

/// A resource pack with a half-height model for dirt, in `root/<folder>`.
fn install_slab_pack(root: &std::path::Path, folder: &str) -> craftmjne::packs::PackInfo {
    let dir = root.join(folder);
    std::fs::create_dir_all(dir.join("models").join("blocks")).unwrap();
    std::fs::write(
        dir.join("models").join("blocks").join("dirt.json"),
        r#"{"boxes": [{"from": [0, 0, 0], "to": [16, 8, 16], "textures": {"all": "dirt"}}]}"#,
    )
    .unwrap();
    craftmjne::packs::PackInfo { folder: folder.into(), name: folder.into(), description: String::new(), path: dir, warning: None }
}

fn dirt_is_remodelled(app: &App) -> bool {
    let id = app.world().resource::<BlockRegistry>().id("dirt") as usize;
    app.world().resource::<craftmjne::blocks::BlockTables>().0.pack_models[id].is_some()
}

/// A world's own packs apply in that world only; global packs and changes made while
/// playing apply at once, with no re-entering the world.
#[test]
fn world_packs_apply_only_in_their_world_and_changes_apply_live_in_game() {
    let temp = temp_saves();
    let installed_mods = temp.0.join("installed-mods");
    std::fs::create_dir_all(&installed_mods).unwrap();
    let mut app = app_without_a_world(&temp, &installed_mods);
    app.add_plugins(craftmjne::packs::PackPlugin);
    let pack = install_slab_pack(&temp.0.join("packs"), "slab");
    app.world_mut().insert_resource(craftmjne::packs::InstalledPacks(vec![pack]));
    assert!(!dirt_is_remodelled(&app));

    let store = SaveStore::at(temp.0.clone());
    // 1. A world with the pack on its own list gets it...
    let (slug, mut meta) = store.create_world("With", 7, GameMode::Survival).unwrap();
    meta.world_packs = vec!["slab".into()];
    enter(&mut app, slug, meta);
    assert!(in_game(&app));
    assert!(dirt_is_remodelled(&app), "the world's own pack is on in it");
    leave(&mut app);

    // 2. ...and the next world, without it, doesn't.
    let (slug2, meta2) = store.create_world("Without", 8, GameMode::Survival).unwrap();
    enter(&mut app, slug2.clone(), meta2);
    assert!(!dirt_is_remodelled(&app), "another world's pack doesn't leak into this one");

    // 3. Turning it on for this world while playing applies at once; off again undoes it.
    app.world_mut().resource_mut::<ActiveWorld>().meta.world_packs = vec!["slab".into()];
    app.update();
    app.update();
    assert!(dirt_is_remodelled(&app), "a world pack chosen in game shows without re-entering");
    app.world_mut().resource_mut::<ActiveWorld>().meta.world_packs.clear();
    app.update();
    app.update();
    assert!(!dirt_is_remodelled(&app));

    // 4. A global pack applies in the open world too.
    app.world_mut().resource_mut::<craftmjne::packs::PackSelection>().enabled = vec!["slab".into()];
    app.update();
    app.update();
    assert!(dirt_is_remodelled(&app), "a global pack chosen in game shows at once");
    // And every loaded chunk was marked for remeshing so the new art actually appears.
    assert!(run_until(&mut app, |app| app.world().resource::<ChunkMap>().stats().0 >= 4, 2000));
}

fn model_height_of_dirt(app: &App) -> Option<f32> {
    let id = app.world().resource::<BlockRegistry>().id("dirt") as usize;
    app.world().resource::<craftmjne::blocks::BlockTables>().0.pack_models[id].as_ref().map(|m| m.boxes[0].max[1])
}

/// Mods and resource packs share one load order: whichever sits higher wins, a manual order
/// is kept (live in game, and on entry), and Auto puts the global pack back on top.
#[test]
fn mods_and_packs_share_a_load_order_that_decides_who_wins() {
    let temp = temp_saves();
    let installed_mods = temp.0.join("installed-mods");
    let mod_dir = installed_mods.join("tallmod");
    std::fs::create_dir_all(mod_dir.join("resourcepack").join("models").join("blocks").join("craftmjne")).unwrap();
    std::fs::write(mod_dir.join("mod.json"), r#"{"id": "tall"}"#).unwrap();
    // The mod makes dirt 12/16 tall; the pack makes it 4/16.
    std::fs::write(
        mod_dir.join("resourcepack").join("models").join("blocks").join("craftmjne").join("dirt.json"),
        r#"{"boxes": [{"from": [0, 0, 0], "to": [16, 12, 16], "textures": {"all": "craftmjne/dirt"}}]}"#,
    )
    .unwrap();
    let mut app = app_without_a_world(&temp, &installed_mods);
    app.add_plugins(craftmjne::packs::PackPlugin);
    let low = install_slab_pack(&temp.0.join("packs"), "low");
    // `install_slab_pack` makes an 8/16 model; rewrite it to 4/16.
    std::fs::write(
        low.path.join("models").join("blocks").join("dirt.json"),
        r#"{"boxes": [{"from": [0, 0, 0], "to": [16, 4, 16], "textures": {"all": "dirt"}}]}"#,
    )
    .unwrap();
    app.world_mut().insert_resource(craftmjne::packs::InstalledPacks(vec![low]));
    app.world_mut().resource_mut::<craftmjne::packs::PackSelection>().enabled = vec!["low".into()];

    use craftmjne::mods::{create_world_with_mods, ModSetup};
    let store = SaveStore::at(temp.0.clone());
    let (slug, meta) = create_world_with_mods(&store, "Ordered", 7, GameMode::Survival, &ModSetup::Instance(vec!["tallmod".into()]), &installed_mods).unwrap();
    enter(&mut app, slug.clone(), meta);
    assert!(in_game(&app));
    // Automatic: the global pack is on top of the mod, so the pack's 4/16 wins.
    assert_eq!(model_height_of_dirt(&app), Some(0.25), "global packs sit on top in automatic order");

    // The player moves the mod above the pack: the mod's 12/16 wins, live.
    app.world_mut().resource_mut::<ActiveWorld>().meta.load_order = Some(vec!["global:low".into(), "mod:tallmod".into()]);
    app.update();
    app.update();
    assert_eq!(model_height_of_dirt(&app), Some(0.75), "a manual order is applied while playing");

    // Auto puts it back.
    app.world_mut().resource_mut::<ActiveWorld>().meta.load_order = None;
    app.update();
    app.update();
    assert_eq!(model_height_of_dirt(&app), Some(0.25), "Auto restores the global pack to the top");

    // A saved manual order is used when the world is entered, too.
    let mut meta = app.world().resource::<ActiveWorld>().meta.clone();
    meta.load_order = Some(vec!["global:low".into(), "mod:tallmod".into()]);
    leave(&mut app);
    enter(&mut app, slug, meta);
    assert_eq!(model_height_of_dirt(&app), Some(0.75), "entering with a manual order applies it");
}

/// Ctrl+R reloads resource packs from disk while playing, so a pack author who edits files in
/// place sees the change without leaving the world.
#[test]
fn the_reload_key_rereads_pack_files_from_disk_in_game() {
    let temp = temp_saves();
    let installed_mods = temp.0.join("installed-mods");
    std::fs::create_dir_all(&installed_mods).unwrap();
    let mut app = app_without_a_world(&temp, &installed_mods);
    app.add_plugins(craftmjne::packs::PackPlugin);
    app.init_resource::<ButtonInput<KeyCode>>();
    app.insert_resource(craftmjne::packs::PackFolder(temp.0.join("packs")));
    let pack = install_slab_pack(&temp.0.join("packs"), "work"); // dirt 8/16 tall
    let model_file = pack.path.join("models").join("blocks").join("dirt.json");
    app.world_mut().insert_resource(craftmjne::packs::InstalledPacks(vec![pack]));
    app.world_mut().resource_mut::<craftmjne::packs::PackSelection>().enabled = vec!["work".into()];

    let store = SaveStore::at(temp.0.clone());
    let (slug, meta) = store.create_world("Author", 7, GameMode::Survival).unwrap();
    enter(&mut app, slug, meta);
    assert_eq!(model_height_of_dirt(&app), Some(0.5));

    // The author edits the file: nothing changes by itself...
    std::fs::write(&model_file, r#"{"boxes": [{"from": [0, 0, 0], "to": [16, 4, 16], "textures": {"all": "dirt"}}]}"#).unwrap();
    app.update();
    app.update();
    assert_eq!(model_height_of_dirt(&app), Some(0.5), "files aren't watched; the key reloads them");

    // ...until Ctrl+R.
    {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.press(KeyCode::ControlLeft);
        keys.press(KeyCode::KeyR);
    }
    app.update();
    app.update();
    assert_eq!(model_height_of_dirt(&app), Some(0.25), "Ctrl+R picked up the edited file");
}

// ---------------------------------------------------------------------------
// Autosave snapshots, the emergency save, and crash recovery
// ---------------------------------------------------------------------------

/// Makes the next `app.update()` last `secs` of game time (Bevy otherwise clamps a frame to a quarter second),
/// then puts the clock back to normal. Used to reach an autosave without waiting minutes.
fn jump_clock(app: &mut App, secs: u64) {
    app.world_mut().resource_mut::<Time<Virtual>>().set_max_delta(Duration::from_secs(secs + 1));
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(Duration::from_secs(secs)));
    app.update();
    app.insert_resource(bevy::time::TimeUpdateStrategy::Automatic);
}

fn only_world(temp: &TempSaves) -> String {
    SaveStore::at(temp.0.clone()).list_worlds().into_iter().next().expect("a world").0
}

/// Plays a short while, digs one block out of the ground and returns where.
fn dig_something(app: &mut App) -> IVec3 {
    assert!(run_until(app, |app| app.world().resource::<ChunkMap>().stats().1 >= 9, 2000));
    let map = app.world().resource::<ChunkMap>();
    let tables = app.world().resource::<craftmjne::blocks::BlockTables>().clone();
    let pos = IVec3::new(8, map.surface_y(&tables.0, 8, 8).unwrap(), 8);
    let prev = app.world_mut().resource_mut::<ChunkMap>().set_block(pos, 0).expect("chunk loaded");
    app.world_mut().send_event(BlockSetEvent { pos, id: 0, prev });
    app.update(); // record_edits
    pos
}

#[test]
fn an_autosave_goes_to_its_own_file_and_a_crash_after_it_is_recovered() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    app.world_mut().resource_mut::<craftmjne::save::AutosaveOptions>().minutes = 1;
    let pos = dig_something(&mut app);
    let store = SaveStore::at(temp.0.clone());
    let slug = only_world(&temp);

    jump_clock(&mut app, 70);
    assert!(run_until(&mut app, |_| store.autosave_path(&slug).is_file(), 500), "no autosave was written");
    assert!(!store.world_data_exists(&slug), "an autosave must not touch the real save");

    // The game dies here: no exit, no save. Nothing but the snapshot is on disk.
    drop(app);
    let mut app2 = reload_app(&temp);
    assert!(store.world_data_exists(&slug), "the snapshot was folded into the save");
    assert!(!store.autosave_path(&slug).exists(), "and removed");
    assert!(run_until(&mut app2, |app| app.world().resource::<ChunkMap>().get_block(pos) == 0, 2000), "the dug block came back after the crash");
}

#[test]
fn leaving_a_world_normally_throws_the_autosave_away() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    app.world_mut().resource_mut::<craftmjne::save::AutosaveOptions>().minutes = 1;
    dig_something(&mut app);
    let store = SaveStore::at(temp.0.clone());
    let slug = only_world(&temp);
    jump_clock(&mut app, 70);
    assert!(run_until(&mut app, |_| store.autosave_path(&slug).is_file(), 500));

    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::MainMenu);
    app.update();
    assert!(store.world_data_exists(&slug));
    assert!(!store.autosave_path(&slug).exists(), "the real save outdates the autosave");
    // Even a background write that was still in flight must not bring it back.
    std::thread::sleep(Duration::from_millis(200));
    assert!(!store.autosave_path(&slug).exists());
}

#[test]
fn closing_the_game_with_a_world_open_saves_it_for_real() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    let pos = dig_something(&mut app);
    {
        let mut players = app.world_mut().query::<&mut Player>();
        let mut player = players.single_mut(app.world_mut()).unwrap();
        player.pos = Vec3::new(100.5, 40.0, 100.5);
        player.spawned = true;
    }
    let store = SaveStore::at(temp.0.clone());
    let slug = only_world(&temp);
    assert!(!store.world_data_exists(&slug));

    // The window's close button ends the app with the world still open; `OnExit(InGame)` never runs.
    app.world_mut().send_event(AppExit::Success);
    app.update();

    let data = store.load_data(&slug);
    assert!(data.edits.iter().any(|e| (e.x, e.y, e.z) == (pos.x, pos.y, pos.z)), "the edit was saved on close");
    assert_eq!(data.player.map(|p| (p.x, p.z)), Some((100.5, 100.5)), "so was where the player stood");
    assert!(!store.autosave_path(&slug).exists());
}

#[test]
fn turning_autosave_off_stops_the_snapshots() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    *app.world_mut().resource_mut::<craftmjne::save::AutosaveOptions>() = craftmjne::save::AutosaveOptions { enabled: false, minutes: 1 };
    dig_something(&mut app);
    let store = SaveStore::at(temp.0.clone());
    let slug = only_world(&temp);
    jump_clock(&mut app, 200);
    for _ in 0..30 {
        app.update();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!store.autosave_path(&slug).exists(), "autosave is off");
}

#[test]
fn the_autosave_interval_is_respected() {
    let temp = temp_saves();
    let mut app = headless_app(&temp);
    app.world_mut().resource_mut::<craftmjne::save::AutosaveOptions>().minutes = 3;
    dig_something(&mut app);
    let store = SaveStore::at(temp.0.clone());
    let slug = only_world(&temp);
    jump_clock(&mut app, 120); // two minutes of a three-minute wait
    for _ in 0..30 {
        app.update();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!store.autosave_path(&slug).exists(), "too early");
    jump_clock(&mut app, 70); // now past three minutes
    assert!(run_until(&mut app, |_| store.autosave_path(&slug).is_file(), 500), "on time");
}

/// Wet bricks dry in daylight but not at night, the half-done state survives a reload, and a
/// dried clay brick only fires with a lit campfire beside it.
#[test]
fn bricks_dry_in_the_sun_fire_by_a_campfire_and_remember_how_far_they_got() {
    use craftmjne::curing::Curing;
    use craftmjne::sky::DayNightClock;

    /// Moves the world's clock on in half-second frames.
    fn pass(app: &mut App, seconds: f32) {
        for _ in 0..(seconds * 2.0) as u32 {
            app.world_mut().resource_mut::<DayNightClock>().elapsed += 0.5;
            app.update();
        }
    }
    fn put(app: &mut App, pos: IVec3, name: &str) {
        let id = app.world().resource::<BlockRegistry>().id(name);
        let prev = app.world_mut().resource_mut::<ChunkMap>().set_block(pos, id).expect("loaded");
        app.world_mut().send_event(BlockSetEvent { pos, id, prev });
        app.update();
    }
    fn name_at(app: &App, pos: IVec3) -> String {
        let id = app.world().resource::<ChunkMap>().get_block(pos);
        app.world().resource::<BlockRegistry>().def(id).id.clone()
    }

    let temp = temp_saves();
    let mut app = headless_app(&temp);
    run_until_lit(&mut app);
    let spot = open_air_run(&app, 4);
    let noon = craftmjne::sky::DAY_SECONDS / 2.0;
    app.world_mut().resource_mut::<DayNightClock>().elapsed = noon;
    put(&mut app, spot - IVec3::Y, "stone");
    put(&mut app, spot, "clay_brick_wet");
    run_until_lit(&mut app);
    app.world_mut().resource_mut::<DayNightClock>().elapsed = noon;
    app.update();

    pass(&mut app, 300.0);
    let half = app.world().resource::<Curing>().0[&spot][0];
    assert!((250.0..=310.0).contains(&half), "half dried: {half}");
    app.world_mut().resource_mut::<DayNightClock>().elapsed = craftmjne::sky::DAY_SECONDS + 10.0;
    app.update();
    pass(&mut app, 100.0);
    assert_eq!(app.world().resource::<Curing>().0[&spot][0], half, "nothing dries at night");

    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::MainMenu);
    app.update();
    app.update();
    drop(app);
    let mut app = reload_app(&temp);
    run_until_lit(&mut app);
    assert_eq!(name_at(&app, spot), "clay_brick_wet");
    assert_eq!(app.world().resource::<Curing>().0.get(&spot).map(|p| p[0]), Some(half), "progress was saved");

    // A second brick joins the half-dried one without setting it back.
    app.world_mut().resource_mut::<DayNightClock>().elapsed = noon;
    app.update();
    put(&mut app, spot, "clay_brick_wet+clay_brick_wet");
    app.update();
    let both = app.world().resource::<Curing>().0[&spot];
    assert!(both[0] >= half && both[1] < 2.0, "each brick has its own time: {both:?}");
    pass(&mut app, 320.0);
    assert_eq!(name_at(&app, spot), "clay_brick_dry+clay_brick_wet", "the first is done, the second is not");
    app.world_mut().resource_mut::<DayNightClock>().elapsed = noon;
    app.update();
    pass(&mut app, 300.0);
    assert_eq!(name_at(&app, spot), "clay_brick_dry+clay_brick_dry");
    put(&mut app, spot, "clay_brick_wet");
    // Back to one half-dried brick for what follows.
    app.world_mut().resource_mut::<DayNightClock>().elapsed = noon;
    app.update();
    pass(&mut app, 300.0);

    app.world_mut().resource_mut::<DayNightClock>().elapsed = noon;
    app.update();
    pass(&mut app, 320.0);
    assert_eq!(name_at(&app, spot), "clay_brick_dry");
    pass(&mut app, 200.0);
    assert_eq!(name_at(&app, spot), "clay_brick_dry", "sun alone never fires it");

    let fire = spot + IVec3::X;
    put(&mut app, fire - IVec3::Y, "stone");
    put(&mut app, fire, "campfire_sticks");
    pass(&mut app, 100.0);
    assert_eq!(name_at(&app, spot), "clay_brick_dry", "an unlit fire is no fire");
    put(&mut app, fire, "campfire_sticks_lit");
    pass(&mut app, 95.0);
    assert_eq!(name_at(&app, spot), "brick");
}

/// A flat stone floor high in the air above spawn, out of the terrain's way.
fn mob_floor(app: &mut App, y: i32) -> IVec3 {
    let stone = app.world().resource::<craftmjne::blocks::BlockRegistry>().id("stone");
    let mut map = app.world_mut().resource_mut::<ChunkMap>();
    for x in -6..=14 {
        for z in -6..=14 {
            map.set_block(IVec3::new(x, y - 1, z), stone);
        }
    }
    IVec3::new(4, y, 4)
}

fn put_player(app: &mut App, at: Vec3) {
    let mut q = app.world_mut().query::<&mut Player>();
    let mut p = q.single_mut(app.world_mut()).unwrap();
    p.pos = at;
    p.on_ground = true;
    p.spawned = true;
}

fn mobs_of(app: &mut App) -> Vec<craftmjne::mobs::Mob> {
    app.world_mut().query::<&craftmjne::mobs::Mob>().iter(app.world()).cloned().collect()
}

fn summon(app: &mut App, name: &str, pos: Vec3) {
    let kind = app.world().resource::<craftmjne::mobs::MobRegistry>().by_name(name).expect(name);
    app.world_mut().send_event(craftmjne::mobs::SpawnMob::new(kind, pos, 0.0));
    app.update();
}

fn quiet_app(temp: &TempSaves) -> App {
    let mut app = headless_app(temp);
    app.world_mut().resource_mut::<craftmjne::mobs::spawn::Spawning>().enabled = false;
    // Real frames are far shorter than a test can wait for; give each a fixed length.
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(50)));
    assert!(run_until(&mut app, |app| app.world().resource::<ChunkMap>().stats().1 >= 9, 2000));
    app
}

#[test]
fn a_hunter_walks_round_a_wall_to_the_player_and_hurts_them() {
    let temp = temp_saves();
    let mut app = quiet_app(&temp);
    let at = mob_floor(&mut app, 150);
    let stone = app.world().resource::<craftmjne::blocks::BlockRegistry>().id("stone");
    {
        let mut map = app.world_mut().resource_mut::<ChunkMap>();
        // A wall between them, open at one end.
        for z in -6..=6 {
            for y in 0..3 {
                map.set_block(IVec3::new(at.x + 4, at.y + y, z), stone);
            }
        }
    }
    let player = at.as_vec3() + Vec3::new(0.5, 0.0, 0.5);
    put_player(&mut app, player);
    summon(&mut app, "dusk_stalker", player + Vec3::new(7.0, 0.0, 0.0));
    // It can't see through the wall, so something has to make it angry.
    let health = |app: &mut App| app.world_mut().query::<&Player>().single(app.world()).unwrap().vitals.health;
    for _ in 0..3 {
        app.update();
    }
    let (mob, _) = app.world().resource::<craftmjne::mobs::MobTargets>().0[0];
    app.world_mut().send_event(craftmjne::mobs::HurtMob { mob, amount: 1.0, from: player, knockback: 0.0 });
    let full = health(&mut app);
    let hurt = run_until(&mut app, |app| {
        put_player(app, player);
        health(app) < full
    }, 600);
    assert!(hurt, "the stalker never reached the player: {:?}", mobs_of(&mut app)[0].body.pos);
}

#[test]
fn a_mob_dies_of_its_wounds_and_leaves_what_it_drops() {
    let temp = temp_saves();
    let mut app = quiet_app(&temp);
    let at = mob_floor(&mut app, 150);
    put_player(&mut app, at.as_vec3() + Vec3::new(12.0, 0.0, 0.5));
    summon(&mut app, "mossback", at.as_vec3() + Vec3::new(0.5, 0.0, 0.5));
    app.update();
    let (mob, _) = app.world().resource::<craftmjne::mobs::MobTargets>().0[0];
    app.world_mut().send_event(craftmjne::mobs::HurtMob { mob, amount: 99.0, from: Vec3::ZERO, knockback: 2.0 });
    assert!(run_until(&mut app, |app| mobs_of(app).is_empty(), 100), "it lingered");
    app.update();
    let dropped = app.world_mut().query::<&craftmjne::items::DroppedItem>().iter(app.world()).count();
    assert!(dropped > 0, "nothing dropped");
}

#[test]
fn animals_are_still_there_after_a_reload() {
    let temp = temp_saves();
    let mut app = quiet_app(&temp);
    let at = mob_floor(&mut app, 150);
    let player = at.as_vec3() + Vec3::new(12.0, 0.0, 0.5);
    put_player(&mut app, player);
    summon(&mut app, "mossback", at.as_vec3() + Vec3::new(0.5, 0.0, 0.5));
    summon(&mut app, "glow_moth", at.as_vec3() + Vec3::new(2.5, 1.0, 0.5));
    // A state tag changed in play comes back with it.
    for mut mob in app.world_mut().query::<&mut craftmjne::mobs::Mob>().iter_mut(app.world_mut()) {
        mob.health = 5.0;
        mob.persistent = true;
    }
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::MainMenu);
    app.update();
    app.update();
    let mut app = reload_app(&temp);
    app.update();
    let reg = app.world().resource::<craftmjne::mobs::MobRegistry>().clone();
    let names: Vec<_> = mobs_of(&mut app).iter().map(|m| reg.defs[m.kind].id.clone()).collect();
    assert_eq!(names, ["mossback"], "ambient life isn't saved, animals are");
    let back = &mobs_of(&mut app)[0];
    assert_eq!((back.health, back.persistent, back.ai), (5.0, true, true));
}

#[test]
fn a_thrown_pebble_hurts_a_mob_it_hits() {
    let temp = temp_saves();
    let mut app = quiet_app(&temp);
    let at = mob_floor(&mut app, 150);
    put_player(&mut app, at.as_vec3() + Vec3::new(12.0, 0.0, 0.5));
    let target = at.as_vec3() + Vec3::new(3.5, 0.0, 0.5);
    summon(&mut app, "dusk_stalker", target);
    app.update();
    let pebble = app.world().resource::<craftmjne::item_registry::ItemRegistry>().id("pebble");
    app.world_mut().send_event(craftmjne::items::SpawnProjectile {
        pos: at.as_vec3() + Vec3::new(0.5, 1.0, 0.5),
        stack: craftmjne::item_registry::ItemStack::new(pebble, 1),
        vel: Vec3::X * 17.0,
        mass: 0.05,
        spec: Default::default(),
    });
    let full = mobs_of(&mut app)[0].health;
    assert!(run_until(&mut app, |app| mobs_of(app)[0].health < full, 100), "the pebble passed it by");
}
