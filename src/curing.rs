//! Blocks that turn into something else after enough time in the right conditions: wet bricks
//! drying in the sun, dried clay bricks firing beside a lit campfire.
//!
//! A block file says so with `"cures": { "into": "brick", "by": "fire", "seconds": 90 }`.
//! Time only counts while the condition holds, and is kept when it stops (night falls, the
//! fire is taken away). Only blocks someone set down cure: the list comes from block edits.

use std::collections::HashMap;

use bevy::prelude::*;

use crate::blocks::{BlockRegistry, CureBy};
use crate::sky::{DayNightClock, CYCLE_SECONDS};
use crate::state::AppState;
use crate::world::{BlockSetEvent, ChunkMap};

/// Seconds cured so far, for every block in the world that is on its way to something.
/// Saved with the world.
#[derive(Resource, Default, Debug)]
pub struct Curing(pub HashMap<IVec3, f32>);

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
    // Something newly set down starts from nothing; anything else in that cell is forgotten.
    let changed: Vec<(IVec3, bool)> = events.p0().read().map(|e| (e.pos, blocks.def(e.id).cures.is_some())).collect();
    for (pos, cures) in changed {
        if cures {
            curing.0.insert(pos, 0.0);
        } else {
            curing.0.remove(&pos);
        }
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
        let Some(cure) = &blocks.def(map.get_block(pos)).cures else { return false };
        if has_condition(&map, &blocks, &clock, pos, cure.by) {
            *progress += dt;
            if *progress >= cure.seconds {
                if let Ok(into) = blocks.by_name(&cure.into) {
                    done.push((pos, into));
                    return false;
                }
            }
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
