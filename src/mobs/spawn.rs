//! Where and when mobs appear, and when they go. Every so often a spot is tried some way from
//! the player; whichever mobs' rules fit that spot are drawn from by weight.

use bevy::prelude::*;

use super::def::{Category, MobDef, MobRegistry, Movement, Place, Time as SpawnTime};
use super::ground::{Ground, World};
use super::path::{self, Walker};
use super::{Mob, SpawnMob};
use crate::blocks::{BlockRegistry, BlockTables, AIR};
use crate::config::WORLD_HEIGHT;
use crate::noise::mulberry32;
use crate::player::Player;
use crate::sky::DayNightClock;
use crate::state::PauseState;
use crate::world::{ChunkMap, WorldGen};

/// Whether mobs appear by themselves (`/spawning`), and the spawner's own state.
#[derive(Resource)]
pub struct Spawning {
    pub enabled: bool,
    timer: f32,
    roll: u32,
}

impl Default for Spawning {
    fn default() -> Self {
        Self { enabled: true, timer: 2.0, roll: 1 }
    }
}

/// Seconds between attempts, and how many spots each tries.
const EVERY: f32 = 1.0;
const TRIES: usize = 12;
/// Mobs appear between these distances from the player.
const NEAR: f32 = 22.0;
const FAR: f32 = 56.0;
/// Monsters and ambient life further than this are removed.
const DESPAWN: f32 = 88.0;
/// How far below the ground counts as a cave.
const DEEP: i32 = 6;

/// What a spot is like, as far as spawn rules care.
#[derive(Clone, Copy, Debug)]
pub struct Spot<'a> {
    pub biome: &'a str,
    pub underground: bool,
    pub day: bool,
    /// `0.0..=16.0`
    pub light: f32,
}

pub fn fits(def: &MobDef, spot: Spot) -> bool {
    let Some(rule) = &def.spawn else { return false };
    let place = match rule.place {
        Place::Surface => !spot.underground,
        Place::Underground => spot.underground,
        Place::Any => true,
    };
    let time = match rule.time {
        SpawnTime::Any => true,
        // Below ground it is neither.
        SpawnTime::Day => spot.day || spot.underground,
        SpawnTime::Night => !spot.day || spot.underground,
    };
    let biome = rule.biomes.is_empty() || spot.underground && rule.place == Place::Underground || rule.biomes.iter().any(|b| b == spot.biome);
    place && time && biome && spot.light >= rule.light_min && spot.light <= rule.light_max
}

/// One of the mobs that fit, drawn by weight; `roll` is `0.0..1.0`. Categories already at
/// their cap (`counts`) don't take part.
pub fn choose(defs: &[MobDef], spot: Spot, counts: &[(Category, usize)], roll: f32) -> Option<usize> {
    let open = |d: &MobDef| {
        let cat = d.category();
        counts.iter().filter(|c| c.0 == cat).map(|c| c.1).sum::<usize>() < cat.cap()
    };
    let weight = |d: &MobDef| if fits(d, spot) && open(d) { d.spawn.as_ref().map_or(0, |s| s.weight) } else { 0 };
    let total: u32 = defs.iter().map(weight).sum();
    let mut pick = (roll * total as f32) as u32;
    defs.iter().position(|d| {
        let w = weight(d);
        if pick < w {
            true
        } else {
            pick -= w;
            false
        }
    })
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_and_despawn(
    mut commands: Commands,
    time: Res<Time>,
    paused: Res<PauseState>,
    mut state: ResMut<Spawning>,
    registry: Res<MobRegistry>,
    map: Res<ChunkMap>,
    tables: Option<Res<BlockTables>>,
    blocks: Option<Res<BlockRegistry>>,
    gen: Option<Res<WorldGen>>,
    clock: Option<Res<DayNightClock>>,
    players: Query<&Player>,
    mobs: Query<(Entity, &Mob)>,
    mut spawns: EventWriter<SpawnMob>,
) {
    if paused.open {
        return;
    }
    state.timer -= time.delta_secs();
    if state.timer > 0.0 {
        return;
    }
    state.timer = EVERY;
    let (Some(tables), Some(blocks), Some(gen), Ok(player)) = (tables, blocks, gen, players.single()) else { return };
    if !player.spawned && !player.on_ground {
        return;
    }
    let daylight = clock.as_ref().map_or(1.0, |c| c.daylight());
    let day = clock.as_ref().is_none_or(|c| c.is_day());
    state.roll = state.roll.wrapping_add(1);
    let mut rng = mulberry32(state.roll.wrapping_mul(0x9E37_79B9));
    let mut roll = move || rng() as f32;

    let mut counts: Vec<(Category, usize)> = Vec::new();
    for (entity, mob) in &mobs {
        let Some(def) = registry.defs.get(mob.kind) else { continue };
        let cat = def.category();
        let away = mob.body.pos.distance(player.pos);
        // Night hunters caught out in the day slip away once no one is close.
        let dawn = day
            && cat == Category::Monster
            && def.spawn.as_ref().is_some_and(|s| s.time == SpawnTime::Night)
            && map.get_light(mob.body.pos.floor().as_ivec3()).sky[0] > 160
            && away > 20.0;
        if cat != Category::Creature && (away > DESPAWN || dawn) {
            commands.entity(entity).despawn();
            continue;
        }
        if away < DESPAWN {
            counts.push((cat, 1));
        }
    }
    if !state.enabled {
        return;
    }

    let world = World { map: &map, tables: &tables.0 };
    for _ in 0..TRIES {
        let angle = roll() * std::f32::consts::TAU;
        let far = NEAR + roll() * (FAR - NEAR);
        let x = (player.pos.x + angle.cos() * far).floor() as i32;
        let z = (player.pos.z + angle.sin() * far).floor() as i32;
        if !map.is_loaded(IVec3::new(x, 0, z)) {
            continue;
        }
        let Some(top) = map.surface_y(&tables.0, x, z) else { continue };
        // Half the tries look for a cave under the surface.
        let cave = roll() < 0.5 && top > DEEP + 6;
        let y = if cave {
            let from = 4 + (roll() * (top - DEEP - 4) as f32) as i32;
            match (4..=from).rev().find(|&y| map.get_block(IVec3::new(x, y, z)) == AIR && world.solid_height(IVec3::new(x, y - 1, z)) > 0.9) {
                Some(y) => y,
                None => continue,
            }
        } else {
            top + 1
        };
        if y >= WORLD_HEIGHT - 4 {
            continue;
        }
        let cell = IVec3::new(x, y, z);
        let under = map.get_block(cell - IVec3::Y);
        if blocks.def(under).id == "leaves" {
            continue;
        }
        let light = map.get_light(cell);
        let sky = *light.sky.iter().max().unwrap_or(&0) as f32;
        let block = *light.block.iter().max().unwrap_or(&0) as f32;
        let underground = cave && sky < 40.0;
        let biome = gen.0.biome_at(x, z);
        let spot = Spot { biome: biome.name(), underground, day, light: block.max(sky * daylight.max(0.1)) / 255.0 * 16.0 };
        let Some(kind) = choose(&registry.defs, spot, &counts, roll()) else { continue };
        let def = &registry.defs[kind];
        let Some(rule) = &def.spawn else { continue };
        let who = Walker { tall: def.height.ceil() as i32, max_drop: def.max_drop, swims: def.swims };
        let group = rule.group[0] + (roll() * (rule.group[1] - rule.group[0] + 1) as f32) as u32;
        let mut placed = 0;
        for _ in 0..group.min(rule.group[1]) * 3 {
            if placed >= group.min(rule.group[1]) {
                break;
            }
            let at = cell + IVec3::new((roll() * 5.0) as i32 - 2, 0, (roll() * 5.0) as i32 - 2);
            let Some(at) = [0, 1, -1].into_iter().map(|dy| at + IVec3::Y * dy).find(|&c| {
                path::standable(&world, c, who) && (!world.water(c) || def.swims)
            }) else {
                continue;
            };
            let lift = if def.movement == Movement::Fly { 1.0 } else { 0.0 };
            spawns.write(SpawnMob {
                kind,
                pos: Vec3::new(at.x as f32 + 0.5, at.y as f32 + lift, at.z as f32 + 0.5),
                yaw: roll() * std::f32::consts::TAU,
                health: None,
            });
            placed += 1;
        }
        if placed > 0 {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spot(biome: &str, underground: bool, day: bool, light: f32) -> Spot<'_> {
        Spot { biome, underground, day, light }
    }

    #[test]
    fn every_shipped_mob_has_somewhere_it_can_appear() {
        let reg = MobRegistry::with_defaults();
        for def in reg.defs.iter().filter(|d| d.spawn.is_some()) {
            let found = crate::biome::Biome::ALL.iter().any(|b| {
                [(false, true, 15.0), (false, false, 2.0), (true, true, 0.0), (true, true, 8.0)]
                    .into_iter()
                    .any(|(u, d, l)| fits(def, spot(b.name(), u, d, l)))
            });
            assert!(found, "{} never spawns", def.id);
        }
    }

    #[test]
    fn hunters_keep_to_the_dark_and_animals_to_their_biomes() {
        let reg = MobRegistry::with_defaults();
        let def = |n: &str| reg.defs[reg.by_name(n).unwrap()].clone();
        let stalker = def("dusk_stalker");
        assert!(fits(&stalker, spot("plains", false, false, 2.0)));
        assert!(!fits(&stalker, spot("plains", false, true, 15.0)), "not by day");
        assert!(!fits(&stalker, spot("plains", false, false, 12.0)), "not by a fire");
        let skitter = def("cave_skitter");
        assert!(fits(&skitter, spot("plains", true, true, 0.0)));
        assert!(!fits(&skitter, spot("plains", false, false, 0.0)), "only below ground");
        let hopper = def("reed_hopper");
        assert!(fits(&hopper, spot("marsh", false, true, 15.0)));
        assert!(!fits(&hopper, spot("snow", false, true, 15.0)));
    }

    #[test]
    fn choosing_follows_the_weights_and_the_caps() {
        let reg = MobRegistry::with_defaults();
        let day = spot("plains", false, true, 15.0);
        let picks: std::collections::HashSet<_> = (0..100).filter_map(|i| choose(&reg.defs, day, &[], i as f32 / 100.0)).collect();
        assert!(!picks.is_empty());
        assert!(picks.iter().all(|&k| fits(&reg.defs[k], day)));
        let full = [(Category::Creature, 99), (Category::Ambient, 99), (Category::Monster, 99)];
        assert_eq!(choose(&reg.defs, day, &full, 0.3), None);
    }
}
