//! First-person player: AABB physics against the voxel grid, swimming,
//! fly mode, and fixed-timestep integration (120 Hz substeps) so behaviour is
//! framerate-independent. The `Player` component lives on the camera entity;
//! `pos` is the feet position, the camera sits at eye height above it.

use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::input::mouse::MouseMotion;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, PrimaryWindow};

use crate::blocks::{BlockTables, Tables};
use crate::chat::ChatState;
use crate::entities::{Aabb, EntityColliders};
use crate::config::{WorldSettings, CHUNK_SIZE, SEA_LEVEL, WORLD_HEIGHT};
use crate::inventory::InventoryState;
use crate::keybinds::{Action, Actions, ControlOptions, DoubleTap};
use crate::health::Vitals;
use crate::save::GameMode;
use crate::state::{AppState, DeathState, PauseState};
use crate::world::{ChunkMap, Collider};

/// How high a ledge the player walks up without jumping.
const STEP_HEIGHT: f32 = 0.5 + 2.0 * EPS;
pub const HALF_W: f32 = 0.3;
pub const HEIGHT: f32 = 1.8;
pub const EYE_HEIGHT: f32 = 1.62;
const EPS: f32 = 1e-3;

const GRAVITY: f32 = -30.0;
const JUMP_SPEED: f32 = 8.8;
const WALK_SPEED: f32 = 5.2;
const SPRINT_MULT: f32 = 1.6;
const FLY_SPEED: f32 = 16.0;
const STEP: f32 = 1.0 / 120.0;
const LOOK_SENS: f32 = 0.0022;
/// Steady upward speed applied while swimming into a climbable pool edge -
/// lets you climb out onto land by just swimming into the ledge, rather
/// than needing to hold Space and wait for buoyancy to slowly float you up
/// over it.
const CLIMB_SPEED: f32 = 3.4;
/// How many blocks of wall above the current feet position the swim-to-
/// shore assist will search for an opening - keeps it scoped to "getting
/// out of a pool" rather than a general climb-any-cliff assist.
const MAX_CLIMB_HEIGHT: i32 = 4;

#[derive(Component)]
pub struct Player {
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub fly: bool,
    pub spawned: bool,
    /// Health and breath - see `health.rs`.
    pub vitals: Vitals,
    /// The highest point reached since last standing on the ground, being in
    /// water, or flying - what a fall is measured from.
    fall_peak: f32,
    /// How far the player fell before the latest landing, waiting for
    /// `health::tick_vitals` to turn it into damage (and reset it).
    pub landed_fall: f32,
    accumulator: f32,
    /// Other solid bodies the player collides with (the boxes of entities
    /// such as the training dummy), refreshed every frame by
    /// `player_update` from `entities::EntityColliders`.
    pub solids: Vec<Aabb>,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            pos: Vec3::new(8.5, WORLD_HEIGHT as f32 + 4.0, 8.5),
            vel: Vec3::ZERO,
            yaw: std::f32::consts::PI * 0.75,
            pitch: -0.25,
            on_ground: false,
            fly: false,
            spawned: false,
            vitals: Vitals::default(),
            // Below everything, so the first airborne step starts the fall
            // from wherever the player actually is (a fresh spawn, a load).
            fall_peak: f32::NEG_INFINITY,
            landed_fall: 0.0,
            accumulator: 0.0,
            solids: Vec::new(),
        }
    }
}

impl Player {
    pub fn look_dir(&self) -> Vec3 {
        let cp = self.pitch.cos();
        Vec3::new(-self.yaw.sin() * cp, self.pitch.sin(), -self.yaw.cos() * cp)
    }

    pub fn eye(&self) -> Vec3 {
        self.pos + Vec3::Y * EYE_HEIGHT
    }

    pub fn intersects_block(&self, b: IVec3) -> bool {
        let (bx, by, bz) = (b.x as f32, b.y as f32, b.z as f32);
        bx + 1.0 > self.pos.x - HALF_W
            && bx < self.pos.x + HALF_W
            && by + 1.0 > self.pos.y
            && by < self.pos.y + HEIGHT
            && bz + 1.0 > self.pos.z - HALF_W
            && bz < self.pos.z + HALF_W
    }

    pub fn intersects_box(&self, min: Vec3, max: Vec3) -> bool {
        max.x > self.pos.x - HALF_W
            && min.x < self.pos.x + HALF_W
            && max.y > self.pos.y
            && min.y < self.pos.y + HEIGHT
            && max.z > self.pos.z - HALF_W
            && min.z < self.pos.z + HALF_W
    }

    /// Moves sideways, walking up anything no more than half a block high (slabs, stairs).
    fn walk_axis(&mut self, map: &ChunkMap, tables: &Tables, axis: usize, delta: f32, grounded: bool) {
        let (start, vel) = (self.pos, self.vel);
        self.move_axis(map, tables, axis, delta);
        if !grounded || (self.pos[axis] - start[axis] - delta).abs() < 1e-4 {
            return;
        }
        let (stopped, stopped_vel, stopped_ground) = (self.pos, self.vel, self.on_ground);
        // Again from a half block up, if there's headroom, then settle back down.
        (self.pos, self.vel) = (start, vel);
        self.move_axis(map, tables, 1, STEP_HEIGHT);
        let headroom = self.pos.y - start.y >= STEP_HEIGHT - 1e-3;
        self.move_axis(map, tables, axis, delta);
        let gained = (self.pos[axis] - stopped[axis]) * delta.signum();
        if headroom && gained > 1e-3 {
            self.move_axis(map, tables, 1, -STEP_HEIGHT);
            (self.vel, self.on_ground) = (vel, stopped_ground);
        } else {
            (self.pos, self.vel, self.on_ground) = (stopped, stopped_vel, stopped_ground);
        }
    }

    /// Axis-separated AABB sweep: move, then clamp against overlapping voxels
    /// and entity boxes.
    fn move_axis(&mut self, map: &ChunkMap, tables: &Tables, axis: usize, delta: f32) {
        if delta == 0.0 {
            return;
        }
        let before = self.pos;
        self.pos[axis] += delta;

        let min = IVec3::new(
            (self.pos.x - HALF_W).floor() as i32,
            self.pos.y.floor() as i32,
            (self.pos.z - HALF_W).floor() as i32,
        );
        let max = IVec3::new(
            (self.pos.x + HALF_W).floor() as i32,
            (self.pos.y + HEIGHT).floor() as i32,
            (self.pos.z + HALF_W).floor() as i32,
        );

        let mut bound: Option<f32> = None;
        let mut tighten = |candidate: f32| {
            bound = Some(match bound {
                Some(b) if delta > 0.0 => b.min(candidate),
                Some(b) => b.max(candidate),
                None => candidate,
            });
        };
        // Boxes a mod's model gave a block (a half block, a post): treated like the entity boxes
        // below, in world space.
        let mut model_boxes: Vec<Aabb> = Vec::new();
        for y in min.y..=max.y {
            for z in min.z..=max.z {
                for x in min.x..=max.x {
                    match map.collider_at(tables, IVec3::new(x, y, z)) {
                        Collider::None => {}
                        Collider::Full => {
                            let v = [x, y, z][axis];
                            tighten(if delta > 0.0 { v as f32 } else { (v + 1) as f32 });
                        }
                        Collider::Boxes(boxes) => {
                            let cell = Vec3::new(x as f32, y as f32, z as f32);
                            model_boxes.extend(boxes.iter().map(|b| Aabb { min: cell + Vec3::from(b.min), max: cell + Vec3::from(b.max) }));
                        }
                    }
                }
            }
        }
        // Entity boxes. One the player was already inside on this axis (a
        // dummy summoned on top of them) is ignored rather than ejecting
        // them: only a box they were clear of before the move can stop them.
        let (lo_off, hi_off) = if axis == 1 { (0.0, HEIGHT) } else { (HALF_W, HALF_W) };
        let body = |p: Vec3| Aabb {
            min: Vec3::new(p.x - HALF_W, p.y, p.z - HALF_W),
            max: Vec3::new(p.x + HALF_W, p.y + HEIGHT, p.z + HALF_W),
        };
        let (now, was) = (body(self.pos), body(before));
        for solid in self.solids.iter().chain(&model_boxes) {
            if !now.overlaps(solid) {
                continue;
            }
            if delta > 0.0 && was.max[axis] <= solid.min[axis] + EPS {
                tighten(solid.min[axis]);
            } else if delta < 0.0 && was.min[axis] >= solid.max[axis] - EPS {
                tighten(solid.max[axis]);
            }
        }
        let Some(bound) = bound else { return };

        if delta > 0.0 {
            self.pos[axis] = bound - hi_off - EPS;
        } else {
            self.pos[axis] = bound + lo_off + EPS;
            if axis == 1 {
                self.on_ground = true;
            }
        }
        self.vel[axis] = 0.0;
    }

    fn step(
        &mut self,
        dt: f32,
        keys: &ButtonInput<KeyCode>,
        map: &ChunkMap,
        tables: &Tables,
    ) {
        // Wish direction from WASD, rotated by yaw.
        let f = keys.pressed(KeyCode::KeyW) as i32 - keys.pressed(KeyCode::KeyS) as i32;
        let r = keys.pressed(KeyCode::KeyD) as i32 - keys.pressed(KeyCode::KeyA) as i32;
        let (sy, cy) = self.yaw.sin_cos();
        let mut wish = Vec2::new(
            -sy * f as f32 + cy * r as f32,
            -cy * f as f32 - sy * r as f32,
        );
        if wish.length_squared() > 0.0 {
            wish = wish.normalize();
        }
        let sprint = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
        let body = self.pos + Vec3::Y * 0.6;
        let in_water = map.is_wet(tables, body.floor().as_ivec3());

        if self.fly {
            let speed = FLY_SPEED * if sprint { 2.5 } else { 1.0 };
            self.vel.x = wish.x * speed;
            self.vel.z = wish.y * speed;
            self.vel.y = (keys.pressed(KeyCode::Space) as i32
                - keys.pressed(KeyCode::ShiftLeft) as i32) as f32
                * speed;
        } else {
            let speed = WALK_SPEED
                * if sprint { SPRINT_MULT } else { 1.0 }
                * if in_water { 0.55 } else { 1.0 };
            let control: f32 = if self.on_ground || in_water { 20.0 } else { 5.0 };
            let blend = (control * dt).min(1.0);
            self.vel.x += (wish.x * speed - self.vel.x) * blend;
            self.vel.z += (wish.y * speed - self.vel.z) * blend;

            if in_water {
                self.vel.y += GRAVITY * 0.3 * dt;
                if keys.pressed(KeyCode::Space) {
                    self.vel.y += (4.5 - self.vel.y) * (12.0 * dt).min(1.0);
                }
                self.vel.y = self.vel.y.max(-4.0);
            } else {
                self.vel.y = (self.vel.y + GRAVITY * dt).max(-50.0);
                if keys.pressed(KeyCode::Space) && self.on_ground {
                    self.vel.y = JUMP_SPEED;
                }
            }
        }

        if !self.fly && wish.length_squared() > 0.0 {
            self.assist_climb_out(map, tables, wish);
        }

        let was_on_ground = self.on_ground;
        self.on_ground = false;
        let grounded = was_on_ground && !self.fly && self.vel.y <= 0.0;
        self.walk_axis(map, tables, 0, self.vel.x * dt, grounded);
        self.walk_axis(map, tables, 2, self.vel.z * dt, grounded);
        self.move_axis(map, tables, 1, self.vel.y * dt);
        self.track_fall(was_on_ground, in_water);
    }

    /// Fall distance for damage: water and flying cancel a fall, and landing
    /// reports the drop from the highest point since the last time either
    /// (or standing) happened - so jumping up a ledge and back down is
    /// measured from the top of the jump, like Minecraft.
    fn track_fall(&mut self, was_on_ground: bool, in_water: bool) {
        if self.fly || in_water {
            self.fall_peak = self.pos.y;
        } else if self.on_ground {
            if !was_on_ground {
                self.landed_fall = self.landed_fall.max(self.fall_peak - self.pos.y);
            }
            self.fall_peak = self.pos.y;
        } else {
            self.fall_peak = self.fall_peak.max(self.pos.y);
        }
    }

    /// While swimming toward a solid wall ahead, looks for an opening within
    /// `MAX_CLIMB_HEIGHT` blocks above the current feet position (with room
    /// above it to stand) and, if found, gives `vel.y` a steady upward floor
    /// of `CLIMB_SPEED` - so swimming into a pool edge climbs you out over a
    /// second or so instead of just bumping the wall. Scans upward (rather
    /// than only checking right at the current feet cell) so this keeps
    /// pulling you up from anywhere in a multi-block-deep pool, not just the
    /// last block below the surface; bounded by `MAX_CLIMB_HEIGHT` so it
    /// can't turn into a general climb-any-cliff exploit.
    ///
    /// Checks fluid at the *feet* cell rather than reusing `step`'s
    /// chest-height `in_water` sample: that sample flips to "not in water"
    /// the instant your chest clears the surface, which is well before your
    /// feet actually reach ledge height, and full gravity reasserting itself
    /// at that exact moment would cut the climb short and drop you back in -
    /// staying keyed on the feet cell keeps the assist active for the whole
    /// climb, right up until you're actually standing on the ledge.
    fn assist_climb_out(&mut self, map: &ChunkMap, tables: &Tables, wish: Vec2) {
        let feet = self.pos.y.floor() as i32;
        let feet_wet = map.is_wet(tables, IVec3::new(self.pos.x.floor() as i32, feet, self.pos.z.floor() as i32));
        if !feet_wet {
            return;
        }
        let ahead = self.pos + Vec3::new(wish.x, 0.0, wish.y) * (HALF_W + 0.2);
        let (ax, az) = (ahead.x.floor() as i32, ahead.z.floor() as i32);
        let solid_at = |dy: i32| map.is_solid(tables, IVec3::new(ax, feet + dy, az));
        if !solid_at(0) {
            return;
        }
        if let Some(opening) = (1..=MAX_CLIMB_HEIGHT).find(|&dy| !solid_at(dy)) {
            if !solid_at(opening + 1) {
                self.vel.y = self.vel.y.max(CLIMB_SPEED);
            }
        }
    }

    /// Wait for terrain, then drop the player on a dry column near the origin.
    fn try_spawn(&mut self, map: &ChunkMap, tables: &Tables) {
        let mut r = 0;
        while r <= 24 {
            let mut dz = -r;
            while dz <= r {
                let mut dx = -r;
                while dx <= r {
                    if let Some(y) = map.surface_y(tables, 8 + dx, 8 + dz) {
                        if y > SEA_LEVEL {
                            self.pos = Vec3::new(
                                (8 + dx) as f32 + 0.5,
                                y as f32 + 1.0 + EPS,
                                (8 + dz) as f32 + 0.5,
                            );
                            self.vel = Vec3::ZERO;
                            self.fall_peak = f32::NEG_INFINITY;
                            self.spawned = true;
                            return;
                        }
                    }
                    dx += 4;
                }
                dz += 4;
            }
            r += 4;
        }
    }
}

fn spawn_camera(mut commands: Commands, settings: Res<WorldSettings>) {
    let far = (settings.render_distance * CHUNK_SIZE) as f32 * 2.0;
    let player = Player::default();
    commands.spawn((
        Camera3d::default(),
        Msaa::Off,
        Tonemapping::None,
        Projection::from(PerspectiveProjection {
            fov: 75.0_f32.to_radians(),
            near: 0.1,
            far,
            ..default()
        }),
        Transform::from_translation(player.eye()),
        player,
    ));
}

/// `OnEnter(AppState::InGame)`: grabs the mouse immediately (no "click to
/// play" step) and makes sure a stale pause flag from a previous session
/// can't leave the game start paused.
fn enter_game_grab(
    mut paused: ResMut<PauseState>,
    mut death: ResMut<DeathState>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    paused.open = false;
    death.open = false;
    let Ok(mut window) = windows.single_mut() else { return };
    window.cursor_options.grab_mode = CursorGrabMode::Locked;
    window.cursor_options.visible = false;
}

/// `OnExit(AppState::InGame)`: the mirror image of `enter_game_grab` - the
/// menu is plain point-and-click UI, so leaving a world (however that
/// happens - "Back to Main Menu" from the pause screen, or the world list's
/// own quit path) must release the cursor exactly like the pause menu does,
/// or it stays locked/invisible and the main menu looks unresponsive to the
/// mouse.
fn exit_game_release_cursor(mut windows: Query<&mut Window, With<PrimaryWindow>>) {
    let Ok(mut window) = windows.single_mut() else { return };
    window.cursor_options.grab_mode = CursorGrabMode::None;
    window.cursor_options.visible = true;
}

/// Escape toggles the pause menu (see `menu::sync_pause_screen` for the
/// overlay itself): first press frees the cursor and pauses, second press
/// re-grabs and resumes. `menu::handle_menu_buttons` does the same re-grab
/// when "Resume" is clicked instead of pressed via Escape.
///
/// Also carries a click-to-regrab fallback for the rare case the OS steals
/// the pointer lock (e.g. alt-tab) without going through our own pause flow.
///
/// Skips entirely while chat, the inventory screen or the death screen is
/// open — those own cursor grab and Escape in their own state (closing
/// themselves, not opening the pause menu; the death screen can only be
/// closed by respawning).
fn cursor_grab(
    mouse: Res<ButtonInput<MouseButton>>,
    act: Actions,
    chat: Res<ChatState>,
    inventory: Res<InventoryState>,
    death: Res<DeathState>,
    mut paused: ResMut<PauseState>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    if chat.open || inventory.open || death.open {
        return;
    }
    let Ok(mut window) = windows.single_mut() else { return };

    if act.just_pressed(Action::Pause) {
        paused.open = !paused.open;
        if paused.open {
            window.cursor_options.grab_mode = CursorGrabMode::None;
            window.cursor_options.visible = true;
        } else {
            window.cursor_options.grab_mode = CursorGrabMode::Locked;
            window.cursor_options.visible = false;
        }
        return;
    }

    if !paused.open
        && mouse.just_pressed(MouseButton::Left)
        && window.cursor_options.grab_mode == CursorGrabMode::None
    {
        // Locked is ideal; X11 only supports Confined, so fall back.
        window.cursor_options.grab_mode = CursorGrabMode::Locked;
        window.cursor_options.visible = false;
    }
}

pub fn cursor_grabbed(windows: Query<&Window, With<PrimaryWindow>>) -> bool {
    windows
        .single()
        .map(|w| w.cursor_options.grab_mode != CursorGrabMode::None)
        .unwrap_or(false)
}

fn mouse_look(
    mut motion: EventReader<MouseMotion>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut players: Query<&mut Player>,
    pad: Option<Res<crate::gamepad::PadState>>,
    options: Option<Res<crate::keybinds::ControlOptions>>,
    time: Res<Time>,
) {
    let grabbed = windows
        .single()
        .map(|w| w.cursor_options.grab_mode != CursorGrabMode::None)
        .unwrap_or(false);
    let Ok(mut player) = players.single_mut() else { return };
    // The right stick turns the view (same rule as the mouse: only while the cursor is captured,
    // so it doesn't spin the camera behind the pause menu or the inventory).
    if grabbed {
        if let Some(pad) = pad {
            let options = options.as_deref().copied().unwrap_or_default();
            let (dyaw, dpitch) = crate::gamepad::look_delta(pad.right, time.delta_secs(), options.look_speed(), options.invert_look_y);
            player.yaw += dyaw;
            player.pitch = (player.pitch + dpitch).clamp(-1.553, 1.553);
        }
    }
    for ev in motion.read() {
        if !grabbed {
            continue;
        }
        player.yaw -= ev.delta.x * LOOK_SENS;
        player.pitch = (player.pitch - ev.delta.y * LOOK_SENS).clamp(-1.553, 1.553);
    }
}

#[allow(clippy::too_many_arguments)]
fn player_update(
    time: Res<Time>,
    act: Actions,
    map: Res<ChunkMap>,
    tables: Option<Res<BlockTables>>,
    mode: Res<GameMode>,
    chat: Res<ChatState>,
    paused: Res<PauseState>,
    inventory: Res<InventoryState>,
    death: Res<DeathState>,
    colliders: Res<EntityColliders>,
    options: Option<Res<ControlOptions>>,
    editor: Option<Res<crate::shader_editor::ShaderEditor>>,
    mut jump_taps: Local<DoubleTap>,
    mut players: Query<(&mut Player, &mut Transform)>,
) {
    let Some(tables) = tables else { return };
    let Ok((mut player, mut transform)) = players.single_mut() else { return };
    player.solids.clone_from(&colliders.0);

    // Only the pause menu actually freezes the world. Chat and the
    // inventory screen just take over WASD/Space/mouse-look - gravity,
    // buoyancy, and momentum keep simulating underneath them, same as
    // vanilla Minecraft (opening your inventory doesn't stop you falling).
    // A dead player's body stays where it fell until they respawn.
    if !paused.open && !death.open {
        if !player.spawned {
            player.try_spawn(&map, &tables.0);
        } else {
            let frozen = chat.open || inventory.open || editor.is_some_and(|e| e.open);

            // Flying is a creative-only convenience; survival always keeps
            // both feet (eventually) on the ground.
            if !frozen {
                if *mode == GameMode::Creative {
                    let options = options.as_deref().copied().unwrap_or_default();
                    if options.wants_fly_toggle(act.just_pressed(Action::ToggleFly), act.just_pressed(Action::Jump), time.elapsed_secs(), &mut jump_taps) {
                        player.fly = !player.fly;
                        player.vel.y = 0.0;
                    }
                } else if player.fly {
                    player.fly = false;
                }
            }

            // The movement actions as the fixed keys the physics reads, so a
            // rebound Forward still walks forward.
            let moving = act.movement_input();
            let no_keys = ButtonInput::<KeyCode>::default();
            let input = if frozen { &no_keys } else { &moving };

            player.accumulator = (player.accumulator + time.delta_secs()).min(0.25);
            while player.accumulator >= STEP {
                player.accumulator -= STEP;
                player.step(STEP, input, &map, &tables.0);
            }
        }
    }

    transform.translation = player.eye();
    transform.rotation = Quat::from_euler(EulerRot::YXZ, player.yaw, player.pitch, 0.0);
}

/// Label for player input/physics; interaction systems run after this set.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct PlayerSet;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PauseState>()
            .init_resource::<DeathState>()
            .add_systems(Startup, spawn_camera)
            .add_systems(OnEnter(AppState::InGame), enter_game_grab)
            .add_systems(OnExit(AppState::InGame), exit_game_release_cursor)
            .add_systems(
                Update,
                (cursor_grab.run_if(crate::shader_editor::editor_closed), mouse_look, player_update)
                    .chain()
                    .in_set(PlayerSet)
                    .run_if(in_state(AppState::InGame)),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{block_index, CS, H};
    use crate::world::Chunk;

    /// A 3x3 grid of chunks with a solid stone floor at y <= 10.
    fn flat_world() -> (ChunkMap, std::sync::Arc<Tables>) {
        let mut reg = crate::blocks::BlockRegistry::with_defaults();
        let atlas = crate::atlas::build_atlas(&crate::atlas::default_painters());
        let tables = reg.compile(&atlas.indices, atlas.tile_size);
        let stone = reg.id("stone");

        let mut map = ChunkMap::default();
        for cz in -1..=1 {
            for cx in -1..=1 {
                let mut blocks = vec![0u16; CS * CS * H];
                for z in 0..CS {
                    for x in 0..CS {
                        for y in 0..=10 {
                            blocks[block_index(x, y, z)] = stone;
                        }
                    }
                }
                map.chunks.insert(
                    IVec2::new(cx, cz),
                    Chunk { blocks: Some(blocks), ..Chunk::default() },
                );
            }
        }
        (map, tables)
    }

    #[test]
    fn a_model_collision_box_replaces_the_blocks_full_cell() {
        let (map, tables) = flat_world();
        let mut tables = std::sync::Arc::try_unwrap(tables).ok().expect("sole owner");
        let reg = crate::blocks::BlockRegistry::with_defaults();
        let stone = reg.id("stone") as usize;
        // Stone now collides as a half-height slab (what a mod's `"collision": "model"` does).
        tables.collision_boxes[stone] = Some(std::sync::Arc::new(vec![crate::models::CollisionBox {
            min: [0.0, 0.0, 0.0],
            max: [1.0, 0.5, 1.0],
        }]));
        // The old top layer (y = 10) is now only half a block tall: ground is at 10.5.
        let keys = ButtonInput::<KeyCode>::default();
        let mut player = Player { pos: Vec3::new(8.5, 20.0, 8.5), spawned: true, ..Player::default() };
        for _ in 0..600 {
            player.step(STEP, &keys, &map, &tables);
        }
        assert!((player.pos.y - 10.5).abs() < 0.01, "stood at {}", player.pos.y);
    }

    #[test]
    fn half_blocks_are_walked_up_and_whole_ones_are_not() {
        let c = crate::content::build_content(&crate::content::ContentPaths::vanilla());
        for (ledge, climbs) in [("brick_slab", 0.5), ("brick_stairs#e", 0.5), ("bricks", 0.0)] {
            let (mut map, _) = flat_world();
            for z in 0..16 {
                map.set_block(IVec3::new(11, 11, z), c.registry.id(ledge));
            }
            let mut keys = ButtonInput::<KeyCode>::default();
            let mut player = Player { pos: Vec3::new(8.5, 11.0, 8.5), spawned: true, yaw: -std::f32::consts::FRAC_PI_2, ..Player::default() };
            for _ in 0..30 {
                player.step(STEP, &keys, &map, &c.tables);
            }
            keys.press(KeyCode::KeyW);
            for _ in 0..600 {
                player.step(STEP, &keys, &map, &c.tables);
                if player.pos.x > 11.6 {
                    break;
                }
            }
            if climbs > 0.0 {
                assert!(player.pos.x > 11.3 && player.pos.y > 11.0 + 0.4, "{ledge}: stopped at {:?}", player.pos);
            } else {
                assert!(player.pos.x < 10.75 && player.pos.y < 11.05, "{ledge}: got to {:?}", player.pos);
            }
        }
    }

    #[test]
    fn player_falls_and_lands_on_the_floor() {
        let (map, tables) = flat_world();
        let keys = ButtonInput::<KeyCode>::default();
        let mut player = Player {
            pos: Vec3::new(8.5, 20.0, 8.5),
            spawned: true,
            ..Player::default()
        };
        for _ in 0..600 {
            player.step(STEP, &keys, &map, &tables);
        }
        assert!(player.on_ground);
        assert!((player.pos.y - 11.0).abs() < 0.01, "y = {}", player.pos.y);
    }

    #[test]
    fn landing_reports_the_fall_from_the_highest_point() {
        let (map, tables) = flat_world();
        let mut keys = ButtonInput::<KeyCode>::default();
        let mut player = Player { pos: Vec3::new(8.5, 20.0, 8.5), spawned: true, ..Player::default() };
        for _ in 0..600 {
            player.step(STEP, &keys, &map, &tables);
        }
        assert!((player.landed_fall - 9.0).abs() < 0.05, "fell {}", player.landed_fall);

        // A jump on flat ground lands back where it started: measured from
        // the top of the jump, about a block and a quarter, harmless.
        player.landed_fall = 0.0;
        keys.press(KeyCode::Space);
        for _ in 0..20 {
            player.step(STEP, &keys, &map, &tables);
        }
        keys.release(KeyCode::Space);
        for _ in 0..240 {
            player.step(STEP, &keys, &map, &tables);
        }
        assert!(player.landed_fall > 0.8 && player.landed_fall < 1.6, "a jump fell {}", player.landed_fall);
    }

    #[test]
    fn falling_into_water_cancels_the_fall() {
        let mut reg = crate::blocks::BlockRegistry::with_defaults();
        let atlas = crate::atlas::build_atlas(&crate::atlas::default_painters());
        let tables = reg.compile(&atlas.indices, atlas.tile_size);
        let (stone, water) = (reg.id("stone"), reg.id("water"));
        let mut blocks = vec![0u16; CS * CS * H];
        for z in 0..CS {
            for x in 0..CS {
                for y in 0..=10 {
                    blocks[block_index(x, y, z)] = stone;
                }
                for y in 11..=13 {
                    blocks[block_index(x, y, z)] = water;
                }
            }
        }
        let mut map = ChunkMap::default();
        map.chunks.insert(IVec2::ZERO, Chunk { blocks: Some(blocks), ..Chunk::default() });
        let keys = ButtonInput::<KeyCode>::default();
        let mut player = Player { pos: Vec3::new(8.5, 40.0, 8.5), spawned: true, ..Player::default() };
        for _ in 0..1200 {
            player.step(STEP, &keys, &map, &tables);
        }
        assert!(player.landed_fall < 3.0, "a dive into water counted as a {} block fall", player.landed_fall);
    }

    #[test]
    fn player_walks_without_sinking_and_is_stopped_by_walls() {
        let (mut map, tables) = flat_world();
        // wall at x = 12 across the walking line
        let stone = 1u16;
        {
            let chunk = map.chunks.get_mut(&IVec2::ZERO).unwrap();
            let blocks = chunk.blocks.as_mut().unwrap();
            for z in 0..CS {
                for y in 11..14 {
                    blocks[block_index(12, y, z)] = stone;
                }
            }
        }
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::KeyD); // strafe +x at yaw where right = +x
        let mut player = Player {
            pos: Vec3::new(8.5, 11.001, 8.5),
            yaw: 0.0,
            spawned: true,
            ..Player::default()
        };
        for _ in 0..600 {
            player.step(STEP, &keys, &map, &tables);
        }
        // stopped just before the wall (wall face at x=12, half width 0.3)
        assert!(player.pos.x > 11.0 && player.pos.x <= 12.0 - HALF_W + 0.01,
            "x = {}", player.pos.x);
        assert!((player.pos.y - 11.0).abs() < 0.01, "sank: y = {}", player.pos.y);
    }

    /// A dummy-sized box (1x1x2) standing on the flat world's floor.
    fn dummy_box(x: f32, z: f32) -> Aabb {
        Aabb { min: Vec3::new(x - 0.5, 11.0, z - 0.5), max: Vec3::new(x + 0.5, 13.0, z + 0.5) }
    }

    #[test]
    fn an_entity_box_stops_the_player_like_a_wall_and_can_be_walked_around() {
        let (map, tables) = flat_world();
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::KeyD); // +x
        let mut player = Player {
            pos: Vec3::new(8.5, 11.001, 8.5),
            yaw: 0.0,
            spawned: true,
            solids: vec![dummy_box(11.5, 8.5)],
            ..Player::default()
        };
        for _ in 0..600 {
            player.step(STEP, &keys, &map, &tables);
        }
        // The box's near face is x = 11.
        assert!(player.pos.x <= 11.0 - HALF_W + 0.01 && player.pos.x > 10.5, "x = {}", player.pos.x);

        // Beside it, the way is clear.
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::KeyW); // -z at yaw 0
        for _ in 0..600 {
            player.step(STEP, &keys, &map, &tables);
        }
        assert!(player.pos.z < 8.5 - 2.0, "walked past it: z = {}", player.pos.z);
    }

    #[test]
    fn the_player_can_stand_on_an_entity_box() {
        let (map, tables) = flat_world();
        let keys = ButtonInput::<KeyCode>::default();
        let mut player = Player {
            pos: Vec3::new(11.5, 16.0, 8.5),
            spawned: true,
            solids: vec![dummy_box(11.5, 8.5)],
            ..Player::default()
        };
        for _ in 0..600 {
            player.step(STEP, &keys, &map, &tables);
        }
        assert!(player.on_ground);
        assert!((player.pos.y - 13.0).abs() < 0.01, "y = {}", player.pos.y);
    }

    #[test]
    fn a_player_already_inside_a_box_is_not_thrown_out_of_it() {
        let (map, tables) = flat_world();
        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::KeyD);
        let mut player = Player {
            pos: Vec3::new(11.5, 11.001, 8.5),
            yaw: 0.0,
            spawned: true,
            solids: vec![dummy_box(11.5, 8.5)],
            ..Player::default()
        };
        for _ in 0..240 {
            player.step(STEP, &keys, &map, &tables);
        }
        assert!(player.pos.x > 12.0, "walked out through the far side: x = {}", player.pos.x);
    }

    #[test]
    fn swimming_into_a_flush_shore_climbs_out_without_pressing_space() {
        let mut reg = crate::blocks::BlockRegistry::with_defaults();
        let atlas = crate::atlas::build_atlas(&crate::atlas::default_painters());
        let tables = reg.compile(&atlas.indices, atlas.tile_size);
        let stone = reg.id("stone");
        let water = reg.id("water");

        // Pool at x < 12 (floor at y<=10, three blocks of water above it);
        // shore at x >= 12 is flush stone up to the same height instead -
        // a normal one-block-tall pool edge with clear headroom above it.
        let mut blocks = vec![0u16; CS * CS * H];
        for z in 0..CS {
            for x in 0..CS {
                for y in 0..=10 {
                    blocks[block_index(x, y, z)] = stone;
                }
                for y in 11..=13 {
                    blocks[block_index(x, y, z)] = if x < 12 { water } else { stone };
                }
            }
        }
        let mut map = ChunkMap::default();
        map.chunks.insert(IVec2::ZERO, Chunk { blocks: Some(blocks), ..Chunk::default() });

        let mut keys = ButtonInput::<KeyCode>::default();
        keys.press(KeyCode::KeyD); // +x, same convention as the wall test above
        let mut player = Player {
            pos: Vec3::new(11.3, 13.0, 8.5),
            yaw: 0.0,
            spawned: true,
            ..Player::default()
        };
        for _ in 0..600 {
            player.step(STEP, &keys, &map, &tables);
        }

        assert!(player.pos.x > 12.0, "never made it onto the shore: x = {}", player.pos.x);
        assert!(player.pos.y >= 13.99, "didn't climb up onto land: y = {}", player.pos.y);
    }

    // ---- flight modes, through the real player_update system ----------------

    use crate::keybinds::{ControlOptions, FlightMode};

    /// An app running only `player_update`, with a Creative player standing on the
    /// floor of `flat_world`, and a clock that advances exactly 0.1 s per update.
    fn flight_app(mode: FlightMode) -> App {
        let (map, tables) = flat_world();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(100)));
        app.init_resource::<ButtonInput<KeyCode>>().init_resource::<ButtonInput<MouseButton>>();
        app.insert_resource(map).insert_resource(BlockTables(tables));
        app.insert_resource(GameMode::Creative);
        app.init_resource::<ChatState>().init_resource::<PauseState>().init_resource::<InventoryState>().init_resource::<DeathState>();
        app.init_resource::<EntityColliders>();
        app.insert_resource(ControlOptions { flight_mode: mode, ..ControlOptions::default() });
        app.world_mut().spawn((
            Player { pos: Vec3::new(8.5, 11.0 + EPS, 8.5), spawned: true, ..Player::default() },
            Transform::default(),
        ));
        app.add_systems(Update, player_update);
        app.update();
        app
    }

    fn flying(app: &mut App) -> bool {
        let mut q = app.world_mut().query::<&Player>();
        q.single(app.world()).unwrap().fly
    }

    /// One frame with `key` going down, one with nothing.
    fn press_for_a_frame(app: &mut App, key: KeyCode) {
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
        app.update();
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(key);
        keys.clear();
        app.update();
    }

    #[test]
    fn toggle_mode_starts_and_stops_flying_with_the_toggle_key_only() {
        let mut app = flight_app(FlightMode::Toggle);
        press_for_a_frame(&mut app, KeyCode::Space);
        press_for_a_frame(&mut app, KeyCode::Space);
        assert!(!flying(&mut app), "double-tapping jump does nothing in toggle mode");
        press_for_a_frame(&mut app, KeyCode::KeyF);
        assert!(flying(&mut app), "F starts flying");
        press_for_a_frame(&mut app, KeyCode::KeyF);
        assert!(!flying(&mut app), "and stops it");
    }

    #[test]
    fn double_tap_mode_starts_flying_on_a_double_tap_and_stops_on_another() {
        let mut app = flight_app(FlightMode::DoubleTapJump);
        press_for_a_frame(&mut app, KeyCode::KeyF);
        assert!(!flying(&mut app), "the toggle key does nothing in this mode");
        press_for_a_frame(&mut app, KeyCode::Space);
        assert!(!flying(&mut app), "one tap is just a jump");
        press_for_a_frame(&mut app, KeyCode::Space);
        assert!(flying(&mut app), "the second tap, 0.2 s later, starts flying");
        press_for_a_frame(&mut app, KeyCode::Space);
        assert!(flying(&mut app), "a single tap while flying doesn't stop it");
        press_for_a_frame(&mut app, KeyCode::Space);
        assert!(!flying(&mut app), "a double-tap again stops it");
    }

    #[test]
    fn two_jumps_too_far_apart_are_not_a_double_tap() {
        let mut app = flight_app(FlightMode::DoubleTapJump);
        press_for_a_frame(&mut app, KeyCode::Space);
        for _ in 0..4 {
            app.update(); // 0.4 s of nothing
        }
        press_for_a_frame(&mut app, KeyCode::Space);
        assert!(!flying(&mut app));
    }

    #[test]
    fn survival_never_flies_in_either_mode_and_chat_swallows_the_taps() {
        for mode in FlightMode::ALL {
            let mut app = flight_app(mode);
            *app.world_mut().resource_mut::<GameMode>() = GameMode::Survival;
            press_for_a_frame(&mut app, KeyCode::KeyF);
            press_for_a_frame(&mut app, KeyCode::Space);
            press_for_a_frame(&mut app, KeyCode::Space);
            assert!(!flying(&mut app), "{mode:?}");
        }
        let mut app = flight_app(FlightMode::DoubleTapJump);
        app.world_mut().resource_mut::<ChatState>().open = true;
        press_for_a_frame(&mut app, KeyCode::Space);
        press_for_a_frame(&mut app, KeyCode::Space);
        assert!(!flying(&mut app), "taps typed into chat aren't jumps");
    }
}
