//! Blocks that turn into something else after enough time in the right conditions: wet bricks
//! drying in the sun, dried clay bricks firing beside a lit campfire.
//!
//! A block file says so with `"cures": { "into": "brick", "by": "fire", "seconds": 90 }`.
//! Time only counts while the condition holds, and is kept when it stops (night falls, the
//! fire is taken away). Only blocks someone set down cure: the list comes from block edits.

use std::collections::HashMap;

use bevy::prelude::*;

use crate::blocks::{BlockId, BlockRegistry, CureBy, PILE_SIZE};
use crate::sky::{DayNightClock, CYCLE_SECONDS};
use crate::state::AppState;
use crate::world::{BlockSetEvent, ChunkMap};

/// Seconds cured so far, for every block in the world that is on its way to something: one
/// count for each place in the cell, so every brick in a pile keeps its own time. A block
/// that isn't a pile uses the first. Saved with the world.
#[derive(Resource, Default, Debug)]
pub struct Curing(pub HashMap<IVec3, [f32; PILE_SIZE]>);

/// What is curing (or not) in each place of a cell holding `block`.
fn places(blocks: &BlockRegistry, block: BlockId) -> Vec<BlockId> {
    blocks.pile_members(block).unwrap_or_else(|| vec![block])
}

/// Sky light a cell needs to count as standing in the sun.
const SUNLIT: u8 = 200;

/// Whether what `pos` needs to cure is there right now.
fn has_condition(map: &ChunkMap, blocks: &BlockRegistry, clock: &DayNightClock, pos: IVec3, by: CureBy) -> bool {
    match by {
        CureBy::Sun => clock.daylight() > 0.1 && map.get_light(pos).sky[0] >= SUNLIT,
        CureBy::Fire => [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z]
            .iter()
            .any(|side| blocks.def(map.get_block(pos + *side)).heat),
    }
}

fn cure_blocks(
    clock: Res<DayNightClock>,
    blocks: Res<BlockRegistry>,
    mut map: ResMut<ChunkMap>,
    mut curing: ResMut<Curing>,
    mut events: ParamSet<(EventReader<BlockSetEvent>, EventWriter<BlockSetEvent>)>,
    mut last: Local<Option<f32>>,
) {
    // What stays where it was keeps its time; anything newly set down starts from nothing.
    let changed: Vec<(IVec3, BlockId, BlockId)> = events.p0().read().map(|e| (e.pos, e.prev, e.id)).collect();
    for (pos, prev, id) in changed {
        let (before, after) = (places(&blocks, prev), places(&blocks, id));
        if after.iter().all(|&b| blocks.def(b).cures.is_none()) {
            curing.0.remove(&pos);
            continue;
        }
        let had = curing.0.get(&pos).copied().unwrap_or_default();
        let kept = std::array::from_fn(|i| if after.get(i).is_some() && before.get(i) == after.get(i) { had[i] } else { 0.0 });
        curing.0.insert(pos, kept);
    }

    // Time as the world's clock tells it, so a paused game cures nothing. A jump (a new
    // world, a time command) counts for no more than a moment.
    let now = clock.day_count as f32 * CYCLE_SECONDS + clock.elapsed;
    let dt = last.replace(now).map_or(0.0, |before| (now - before).clamp(0.0, 1.0));

    let mut done = Vec::new();
    curing.0.retain(|&pos, progress| {
        // Out of range: wait, don't forget.
        if !map.is_loaded(pos) {
            return true;
        }
        let mut here = places(&blocks, map.get_block(pos));
        if here.iter().all(|&b| blocks.def(b).cures.is_none()) {
            return false;
        }
        let mut changed = false;
        for (i, block) in here.iter_mut().enumerate() {
            let Some(cure) = &blocks.def(*block).cures else { continue };
            if has_condition(&map, &blocks, &clock, pos, cure.by) {
                progress[i] += dt;
                if progress[i] >= cure.seconds {
                    if let Ok(into) = blocks.by_name(&cure.into) {
                        *block = into;
                        changed = true;
                    }
                }
            }
        }
        if changed {
            let block = if here.len() == 1 { Some(here[0]) } else { blocks.pile_block(&here) };
            done.extend(block.map(|b| (pos, b)));
        }
        true
    });
    for (pos, into) in done {
        if let Some(prev) = map.set_block(pos, into) {
            events.p1().write(BlockSetEvent { pos, id: into, prev });
        }
    }
}

pub struct CuringPlugin;

impl Plugin for CuringPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Curing>().add_systems(Update, cure_blocks.run_if(in_state(AppState::InGame)));
    }
}
