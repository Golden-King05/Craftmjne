//! Mobs: living things that walk, hop or fly, decide what to do, and can be fought.
//!
//! - [`def`] - what a kind of mob is (`mobs/*.json`, moddable).
//! - [`brain`] - what it decides (pure).
//! - [`path`] - how it finds its way (pure).
//! - [`physics`] - how its body moves (pure).
//! - [`ground`] - all any of those know about the world.
//! - [`spawn`] - where and when they appear and vanish.
//! - [`render`] - what they look like (the only part that needs a screen).
//!
//! This module runs them: each frame a mob senses the player, thinks, walks its path and
//! strikes; anything that hurts one writes a [`HurtMob`].

pub mod brain;
pub mod def;
pub mod ground;
pub mod path;
pub mod physics;
pub mod render;
pub mod spawn;
pub mod tags;

use bevy::prelude::*;

use crate::blocks::BlockTables;
use crate::entities::Aabb;
use crate::interact::Hotbar;
use crate::item_registry::ItemRegistry;
use crate::items::SpawnDrop;
use crate::noise::mulberry32;
use crate::particles::{BurstEvent, DamageNumberEvent};
use crate::player::{Player, PlayerSet};
use crate::save::GameMode;
use crate::sound::SoundEvent;
use crate::state::{AppState, DeathState, PauseState};
use crate::world::ChunkMap;

pub use def::{MobDef, MobRegistry, Movement};

use brain::{Brain, Intent, Mood, Seen};
use ground::{Ground, World};
use path::Walker;
use physics::{jump_speed, Body, Drive};

/// One living mob. Its `Transform` is kept at its feet.
#[derive(Component, Clone, Debug)]
pub struct Mob {
    pub kind: usize,
    pub body: Body,
    pub yaw: f32,
    /// Where its head points, relative to the body.
    pub head_yaw: f32,
    pub head_pitch: f32,
    pub health: f32,
    pub brain: Brain,
    pub intent: Intent,
    path: Vec<IVec3>,
    path_goal: Option<IVec3>,
    repath: f32,
    stuck: f32,
    hop: f32,
    /// Seconds left of the red flash.
    pub hurt: f32,
    /// Seconds since it died; `None` while alive.
    pub dying: Option<f32>,
    pub age: f32,
    /// Distance walked, which is what swings its legs.
    pub walked: f32,
    seed: u32,
    /// State tags (see [`tags`]).
    pub persistent: bool,
    pub ai: bool,
}

impl Mob {
    pub fn new(kind: usize, def: &MobDef, pos: Vec3, yaw: f32, seed: u32) -> Self {
        Self {
            kind,
            body: Body::new(pos, def.width, def.height),
            yaw,
            head_yaw: 0.0,
            head_pitch: 0.0,
            health: def.health,
            brain: Brain::default(),
            intent: Intent::default(),
            path: Vec::new(),
            path_goal: None,
            repath: 0.0,
            stuck: 0.0,
            hop: 0.0,
            hurt: 0.0,
            dying: None,
            age: 0.0,
            walked: 0.0,
            seed,
            persistent: false,
            ai: true,
        }
    }

    pub fn alive(&self) -> bool {
        self.dying.is_none()
    }

    pub fn mood(&self) -> Mood {
        self.brain.mood
    }
}

#[derive(Event, Clone, Debug)]
pub struct SpawnMob {
    pub kind: usize,
    pub pos: Vec3,
    pub yaw: f32,
    /// State tags to set on top of the kind's own.
    pub state: std::collections::BTreeMap<String, String>,
}

impl SpawnMob {
    pub fn new(kind: usize, pos: Vec3, yaw: f32) -> Self {
        Self { kind, pos, yaw, state: Default::default() }
    }
}

/// `/mobtag`: read or set a state tag on the mob nearest the player.
#[derive(Event, Clone, Debug)]
pub struct MobTagRequest {
    pub tag: Option<String>,
    pub value: Option<String>,
}

/// How near a mob has to be for `/mobtag` to mean it.
const TAG_RANGE: f32 = 10.0;

/// What `/mobtag` says back about one mob.
pub fn tag_reply(mob: &mut Mob, def: &MobDef, request: &MobTagRequest) -> String {
    let list = || tags::MOB_STATE_TAGS.iter().map(|t| format!("{}={}", t.name, (t.get)(mob))).collect::<Vec<_>>().join(", ");
    let Some(name) = &request.tag else { return format!("{}: {}", def.display(), list()) };
    let Some(tag) = tags::state_tag(name) else {
        return format!("No mob state tag \"{name}\". There are: {}", tags::MOB_STATE_TAGS.iter().map(|t| t.name).collect::<Vec<_>>().join(", "));
    };
    if let Some(value) = &request.value {
        if !(tag.set)(mob, def, value) {
            return format!("{name} takes {}.", tag.values);
        }
    }
    format!("{}: {name} = {}", def.display(), (tag.get)(mob))
}

fn read_mob_tags(
    mut requests: EventReader<MobTagRequest>,
    registry: Res<MobRegistry>,
    players: Query<&Player>,
    mut mobs: Query<&mut Mob>,
    mut log: Option<ResMut<crate::chat::ChatLog>>,
) {
    for request in requests.read() {
        let Ok(player) = players.single() else { continue };
        let nearest = mobs
            .iter_mut()
            .filter(|m| m.alive() && m.body.pos.distance(player.pos) <= TAG_RANGE)
            .min_by(|a, b| a.body.pos.distance(player.pos).total_cmp(&b.body.pos.distance(player.pos)));
        let reply = match nearest {
            Some(mut mob) => match registry.defs.get(mob.kind) {
                Some(def) => tag_reply(&mut mob, def, request),
                None => continue,
            },
            None => "No mob close enough.".to_string(),
        };
        if let Some(log) = log.as_mut() {
            log.push(reply);
        }
    }
}

/// `amount` damage to one mob, from something at `from`.
#[derive(Event, Clone, Copy, Debug)]
pub struct HurtMob {
    pub mob: Entity,
    pub amount: f32,
    pub from: Vec3,
    /// Blocks a second it is thrown back at.
    pub knockback: f32,
}

/// Asks for every mob to be removed (`/clearmobs`).
#[derive(Event)]
pub struct ClearMobs;

/// Where every living mob is this frame, for aiming at them.
#[derive(Resource, Default)]
pub struct MobTargets(pub Vec<(Entity, Aabb)>);

impl MobTargets {
    /// The nearest mob a ray from `origin` along `dir` enters within `reach`, and how far.
    pub fn ray(&self, origin: Vec3, dir: Vec3, reach: f32) -> Option<(Entity, f32)> {
        self.0
            .iter()
            .filter_map(|&(e, b)| ray_box(origin, dir, b).filter(|&t| t <= reach).map(|t| (e, t)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
}

/// How far along the ray it enters the box (0 if it starts inside).
pub fn ray_box(origin: Vec3, dir: Vec3, b: Aabb) -> Option<f32> {
    let (mut near, mut far) = (0.0f32, f32::INFINITY);
    for i in 0..3 {
        if dir[i].abs() < 1e-9 {
            if origin[i] < b.min[i] || origin[i] > b.max[i] {
                return None;
            }
            continue;
        }
        let (a, c) = ((b.min[i] - origin[i]) / dir[i], (b.max[i] - origin[i]) / dir[i]);
        near = near.max(a.min(c));
        far = far.min(a.max(c));
    }
    (near <= far).then_some(near)
}

/// Clouds nothing can see through (a burst javelin), and how long each has left.
#[derive(Resource, Default)]
pub struct SightBlockers(pub Vec<(Vec3, f32, f32)>);

impl SightBlockers {
    pub fn blocks(&self, a: Vec3, b: Vec3) -> bool {
        self.0.iter().any(|&(centre, radius, _)| {
            let along = b - a;
            let t = ((centre - a).dot(along) / along.length_squared().max(1e-6)).clamp(0.0, 1.0);
            (a + along * t).distance(centre) < radius * 0.85
        })
    }
}

/// Whether nothing solid lies between two points.
pub fn line_of_sight(ground: &impl Ground, a: Vec3, b: Vec3) -> bool {
    let along = b - a;
    let steps = (along.length() / 0.25).ceil().max(1.0) as i32;
    let mut boxes = Vec::new();
    (1..steps).all(|i| {
        let p = a + along * (i as f32 / steps as f32);
        boxes.clear();
        ground.boxes(p.floor().as_ivec3(), &mut boxes);
        !boxes.iter().any(|bx| p.cmpge(bx.min).all() && p.cmple(bx.max).all())
    })
}

/// How long a dead mob lies before it vanishes.
pub const DEATH_SECONDS: f32 = 0.7;
/// Mobs further than this from the player hold still (their chunks may not be loaded).
const ACTIVE_RANGE: f32 = 80.0;
const HURT_SECONDS: f32 = 0.35;
const MAX_STEP: f32 = 0.03;

fn spawn_mobs(mut commands: Commands, mut events: EventReader<SpawnMob>, registry: Res<MobRegistry>, mut count: Local<u32>) {
    for ev in events.read() {
        let Some(def) = registry.defs.get(ev.kind) else { continue };
        *count = count.wrapping_add(1);
        let seed = count.wrapping_mul(0x9E37_79B9);
        let mut mob = Mob::new(ev.kind, def, ev.pos, ev.yaw, seed);
        tags::apply(&mut mob, def, &def.state);
        tags::apply(&mut mob, def, &ev.state);
        commands.spawn((mob, Transform::from_translation(ev.pos), Visibility::default()));
    }
}

fn hurt_mobs(
    mut events: EventReader<HurtMob>,
    registry: Res<MobRegistry>,
    mut mobs: Query<&mut Mob>,
    mut numbers: EventWriter<DamageNumberEvent>,
    mut sounds: EventWriter<SoundEvent>,
) {
    for ev in events.read() {
        let Ok(mut mob) = mobs.get_mut(ev.mob) else { continue };
        if !mob.alive() || ev.amount <= 0.0 {
            continue;
        }
        let Some(def) = registry.defs.get(mob.kind) else { continue };
        mob.health -= ev.amount;
        mob.hurt = HURT_SECONDS;
        mob.brain.hurt(ev.from);
        mob.path.clear();
        mob.path_goal = None;
        let away = Vec2::new(mob.body.pos.x - ev.from.x, mob.body.pos.z - ev.from.z).normalize_or(Vec2::X) * ev.knockback;
        mob.body.vel.x = away.x;
        mob.body.vel.z = away.y;
        if ev.knockback > 0.0 && def.movement != Movement::Fly {
            mob.body.vel.y = mob.body.vel.y.max(ev.knockback.min(6.0));
            mob.body.on_ground = false;
        }
        numbers.write(DamageNumberEvent { origin: mob.body.pos + Vec3::Y * (def.height - 1.4).max(-1.0), amount: ev.amount });
        let dead = mob.health <= 0.0;
        if dead {
            mob.dying = Some(0.0);
        }
        sounds.write(SoundEvent::at(if dead { "mob.die" } else { "mob.hurt" }, mob.body.pos));
    }
}

/// The cell to head for so as to stand at `goal`: that one, or one a little above or below.
fn goal_cell(ground: &impl Ground, goal: Vec3, who: Walker) -> IVec3 {
    let cell = goal.floor().as_ivec3();
    [0, -1, 1, -2, 2, -3, 3]
        .into_iter()
        .map(|dy| cell + IVec3::Y * dy)
        .find(|&c| path::standable(ground, c, who))
        .unwrap_or(cell)
}

fn angle_to(from: f32, to: f32) -> f32 {
    (to - from + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

/// The yaw that faces along `dir`: 0 looks down -Z, like the player.
fn yaw_of(dir: Vec3) -> f32 {
    (-dir.x).atan2(-dir.z)
}

/// Turns what the mob wants into what its legs (or wings) do this frame.
fn navigate(mob: &mut Mob, def: &MobDef, ground: &impl Ground, dt: f32) -> Drive {
    let mut drive = Drive { swim: def.swims || def.movement != Movement::Fly, jump_speed: jump_speed(def.jump), ..default() };
    let pos = mob.body.pos;
    let speed = if mob.intent.run { def.run_speed } else { def.speed };
    let goal = mob.intent.goal;

    if def.movement == Movement::Fly {
        let target = goal.unwrap_or_else(|| {
            // Hover, bobbing, a couple of blocks up.
            let under = (1..=3).any(|d| ground.solid_height((pos - Vec3::Y * d as f32).floor().as_ivec3()) > 0.0);
            pos + Vec3::Y * if under { (mob.age * 1.7).sin() * 0.4 } else { -0.8 }
        });
        let to = target - pos;
        let flat = Vec2::new(to.x, to.z);
        if goal.is_some() && flat.length() > 0.3 {
            drive.walk = flat.normalize() * speed;
        }
        let mut up = to.y.clamp(-1.0, 1.0) * speed;
        if mob.body.blocked {
            up = speed;
        }
        drive.fly = Some(up);
        return drive;
    }

    let Some(goal) = goal else {
        mob.path.clear();
        mob.path_goal = None;
        mob.stuck = 0.0;
        return drive;
    };
    let who = Walker { tall: def.height.ceil() as i32, max_drop: def.max_drop, swims: def.swims };
    let here = IVec3::new(pos.x.floor() as i32, (pos.y + 0.01).floor() as i32, pos.z.floor() as i32);
    let target = goal_cell(ground, goal, who);
    mob.repath -= dt;
    let moved_on = mob.path_goal.is_none_or(|g| (g - target).abs().max_element() > 1);
    // Only replan with feet on something: in mid-jump there's no cell to start from.
    if (mob.body.on_ground || mob.body.in_water) && mob.repath <= 0.0 && (moved_on || mob.path.is_empty()) {
        mob.path = path::find(ground, here, target, who);
        mob.path_goal = Some(target);
        mob.repath = 0.6;
    }
    let near = |c: IVec3| {
        let d = Vec2::new(c.x as f32 + 0.5 - pos.x, c.z as f32 + 0.5 - pos.z);
        d.length() < 0.35 && (c.y as f32 - pos.y).abs() < 1.1
    };
    while mob.path.first().is_some_and(|&c| near(c)) {
        mob.path.remove(0);
    }
    let (point, rise) = match mob.path.first() {
        Some(&c) => (Vec3::new(c.x as f32 + 0.5, c.y as f32, c.z as f32 + 0.5), c.y > here.y),
        // Already in the goal's cell: the last step straight at it.
        None if here.x == target.x && here.z == target.z => (goal, false),
        None => return drive,
    };
    let to = Vec2::new(point.x - pos.x, point.z - pos.z);
    if to.length() > 0.1 {
        drive.walk = to.normalize() * speed;
    }
    drive.jump = mob.body.on_ground && ((rise && to.length() < 1.3) || (mob.body.blocked && mob.stuck > 0.15));

    // Not getting anywhere: think of another way.
    if mob.body.blocked {
        mob.stuck += dt;
        if mob.stuck > 1.2 {
            mob.path.clear();
            mob.repath = 0.0;
            mob.stuck = 0.0;
        }
    } else {
        mob.stuck = 0.0;
    }

    if def.movement == Movement::Hop {
        mob.hop -= dt;
        if mob.body.on_ground {
            if mob.hop <= 0.0 && drive.walk != Vec2::ZERO {
                drive.jump = true;
                drive.jump_speed = jump_speed(if rise { def.jump } else { 0.45 });
                mob.hop = if mob.intent.run { 0.3 } else { 0.8 };
                mob.body.vel.x = drive.walk.x;
                mob.body.vel.z = drive.walk.y;
            } else if !mob.body.in_water {
                drive.walk = Vec2::ZERO;
            }
        }
    }
    drive
}

#[allow(clippy::too_many_arguments)]
fn live(
    time: Res<Time>,
    paused: Res<PauseState>,
    death: Res<DeathState>,
    mode: Res<GameMode>,
    registry: Res<MobRegistry>,
    map: Res<ChunkMap>,
    tables: Option<Res<BlockTables>>,
    clouds: Res<SightBlockers>,
    mut players: Query<&mut Player>,
    mut mobs: Query<(&mut Mob, &mut Transform)>,
    mut sounds: EventWriter<SoundEvent>,
) {
    if paused.open {
        return;
    }
    let Some(tables) = tables else { return };
    let world = World { map: &map, tables: &tables.0 };
    let mut player = players.single_mut().ok();
    let dt = time.delta_secs().min(0.1);
    for (mut mob, mut transform) in &mut mobs {
        let Some(def) = registry.defs.get(mob.kind) else { continue };
        let pos = mob.body.pos;
        mob.age += dt;
        mob.hurt = (mob.hurt - dt).max(0.0);
        if let Some(t) = mob.dying {
            mob.dying = Some(t + dt);
        }
        let far = player.as_ref().is_some_and(|p| p.pos.distance(pos) > ACTIVE_RANGE);
        if far || !map.is_loaded(pos.floor().as_ivec3()) {
            continue;
        }

        let eye = pos + Vec3::Y * def.height * 0.8;
        let seen = player.as_ref().filter(|p| p.spawned || p.on_ground).map(|p| {
            let distance = p.pos.distance(pos);
            let visible = distance <= def.sight * 1.5 && line_of_sight(&world, eye, p.eye()) && !clouds.blocks(eye, p.eye());
            Seen { pos: p.pos, distance, visible, vulnerable: *mode == GameMode::Survival && !death.open }
        });

        mob.intent = Intent::default();
        if mob.alive() && mob.ai {
            let mut rng = mulberry32(mob.seed);
            mob.seed = mob.seed.wrapping_add(0x6D2B_79F5);
            let mut roll = move || rng() as f32;
            let mut brain = mob.brain;
            mob.intent = brain.think(def, pos, seen, dt, &mut roll);
            mob.brain = brain;
        }

        let mut left = dt;
        while left > 0.0 {
            let step = left.min(MAX_STEP);
            let drive = if mob.alive() { navigate(&mut mob, def, &world, step) } else { Drive::default() };
            let before = mob.body;
            mob.body.step(&world, drive, step);
            let moved = Vec2::new(mob.body.pos.x - before.pos.x, mob.body.pos.z - before.pos.z).length();
            mob.walked += moved;
            // A fall of more than three blocks hurts, flyers excepted.
            if mob.body.on_ground && !before.on_ground && def.movement != Movement::Fly {
                let fell = before.fall_peak - mob.body.pos.y;
                let damage = crate::health::fall_damage(fell);
                if damage > 0.0 && mob.alive() {
                    mob.health -= damage;
                    mob.hurt = HURT_SECONDS;
                    if mob.health <= 0.0 {
                        mob.dying = Some(0.0);
                    }
                }
            }
            left -= step;
        }

        // Face the way it's going, and turn the head to what it's looking at.
        let heading = Vec3::new(mob.body.vel.x, 0.0, mob.body.vel.z);
        let look = mob.intent.look.map(|t| t - eye);
        let want = if heading.length() > 0.4 && mob.hurt <= 0.0 {
            Some(yaw_of(heading))
        } else {
            look.filter(|l| angle_to(mob.yaw, yaw_of(*l)).abs() > 1.0).map(yaw_of)
        };
        if let (Some(want), true) = (want, mob.alive()) {
            let turn = angle_to(mob.yaw, want);
            mob.yaw += turn.clamp(-8.0 * dt, 8.0 * dt);
        }
        let (head_yaw, head_pitch) = match look {
            Some(l) => (angle_to(mob.yaw, yaw_of(l)).clamp(-1.2, 1.2), (l.y / l.length().max(0.01)).asin().clamp(-0.8, 0.8)),
            None => (0.0, if mob.intent.graze { -0.9 } else { 0.0 }),
        };
        let ease = (10.0 * dt).min(1.0);
        mob.head_yaw += (head_yaw - mob.head_yaw) * ease;
        mob.head_pitch += (head_pitch - mob.head_pitch) * ease;
        transform.translation = mob.body.pos;

        if mob.intent.attack {
            if let (Some(attack), Some(player)) = (def.attack, player.as_mut()) {
                player.vitals.hurt(attack.damage);
                let away = Vec2::new(player.pos.x - pos.x, player.pos.z - pos.z).normalize_or(Vec2::X) * attack.knockback;
                player.vel.x += away.x;
                player.vel.z += away.y;
                player.vel.y = player.vel.y.max(attack.knockback * 0.6);
                player.on_ground = false;
                sounds.write(SoundEvent::at("mob.attack", pos));
            }
        }
    }
}

/// Mobs don't stand inside each other, or inside the player.
fn crowd(time: Res<Time>, players: Query<&Player>, mut mobs: Query<(Entity, &mut Mob)>) {
    let dt = time.delta_secs().min(0.1);
    let player = players.single().ok().map(|p| (p.pos, 0.3f32));
    let all: Vec<(Entity, Vec3, f32, f32)> =
        mobs.iter().filter(|(_, m)| m.alive()).map(|(e, m)| (e, m.body.pos, m.body.half, m.body.height)).collect();
    for (e, mut mob) in &mut mobs {
        if !mob.alive() {
            continue;
        }
        let mine = (mob.body.pos, mob.body.half, mob.body.height);
        let others = all.iter().filter(|o| o.0 != e).map(|&(_, p, h, _)| (p, h));
        let mut push = Vec2::ZERO;
        for (pos, half) in others.chain(player) {
            if (pos.y - mine.0.y).abs() > mine.2.max(1.0) {
                continue;
            }
            let d = Vec2::new(mine.0.x - pos.x, mine.0.z - pos.z);
            let overlap = mine.1 + half - d.length();
            if overlap > 0.0 {
                push += d.normalize_or(Vec2::X) * overlap;
            }
        }
        if push != Vec2::ZERO {
            mob.body.vel.x += push.x * 20.0 * dt;
            mob.body.vel.z += push.y * 20.0 * dt;
        }
    }
}

fn die(
    mut commands: Commands,
    registry: Res<MobRegistry>,
    items: Option<Res<ItemRegistry>>,
    mobs: Query<(Entity, &Mob)>,
    mut drops: EventWriter<SpawnDrop>,
) {
    for (entity, mob) in &mobs {
        let gone = mob.body.pos.y < -20.0;
        if !gone && mob.dying.is_none_or(|t| t < DEATH_SECONDS) {
            continue;
        }
        commands.entity(entity).despawn();
        if gone {
            continue;
        }
        let (Some(def), Some(items)) = (registry.defs.get(mob.kind), items.as_ref()) else { continue };
        if def.drops.is_empty() {
            continue;
        }
        let roll = (mulberry32(mob.seed)() as f32).fract();
        for (i, stack) in items.roll_table(&def.drops, roll).into_iter().enumerate() {
            let angle = i as f32 * 2.4 + roll * 6.0;
            drops.write(SpawnDrop {
                pos: mob.body.pos + Vec3::Y * 0.4,
                stack,
                vel: Vec3::new(angle.cos(), 3.0, angle.sin()),
                pickup_delay: 0.5,
            });
        }
    }
}

fn refresh_targets(mut targets: ResMut<MobTargets>, mobs: Query<(Entity, &Mob)>) {
    targets.0.clear();
    targets.0.extend(mobs.iter().filter(|(_, m)| m.alive()).map(|(e, m)| (e, m.body.aabb())));
}

/// A burst cloud hides what's behind it until it thins.
fn cloud_sight(time: Res<Time>, mut bursts: EventReader<BurstEvent>, mut clouds: ResMut<SightBlockers>) {
    let dt = time.delta_secs().min(0.25);
    clouds.0.retain_mut(|c| {
        c.2 -= dt;
        c.2 > 0.0
    });
    for ev in bursts.read() {
        clouds.0.push((ev.pos + Vec3::Y * 0.8, ev.burst.radius, ev.burst.seconds - 1.0));
    }
}

fn clear_mobs(mut commands: Commands, mut events: EventReader<ClearMobs>, mobs: Query<Entity, With<Mob>>) {
    if events.read().count() > 0 {
        for e in &mobs {
            commands.entity(e).despawn();
        }
    }
}

fn leave_world(mut commands: Commands, mobs: Query<Entity, With<Mob>>, mut targets: ResMut<MobTargets>, mut clouds: ResMut<SightBlockers>) {
    for e in &mobs {
        commands.entity(e).despawn();
    }
    targets.0.clear();
    clouds.0.clear();
}

/// The mob systems, for others to order against.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct MobSet;

/// Mob behaviour. What they look like is [`render::MobVisualPlugin`].
pub struct MobPlugin;

impl Plugin for MobPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MobRegistry>()
            .init_resource::<MobTargets>()
            .init_resource::<SightBlockers>()
            .init_resource::<spawn::Spawning>()
            .init_resource::<PauseState>()
            .init_resource::<DeathState>()
            .init_resource::<GameMode>()
            .init_resource::<Hotbar>()
            .add_event::<SpawnMob>()
            .add_event::<HurtMob>()
            .add_event::<ClearMobs>()
            .add_event::<MobTagRequest>()
            .add_event::<BurstEvent>()
            .add_event::<DamageNumberEvent>()
            .add_event::<SoundEvent>()
            .add_event::<SpawnDrop>()
            .add_systems(OnExit(AppState::InGame), leave_world.after(crate::world::WorldSaveSet))
            .add_systems(
                Update,
                (clear_mobs, spawn::spawn_and_despawn, spawn_mobs, read_mob_tags, cloud_sight, hurt_mobs, live, crowd, die, refresh_targets)
                    .chain()
                    .in_set(MobSet)
                    .after(PlayerSet)
                    .run_if(in_state(AppState::InGame)),
            );
    }
}
