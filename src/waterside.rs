//! Plants that grow by water (cattails): where they may be put, and what goes in which cell.
//!
//! The rules are all block tags. A plant says `needs_water`, and names its `deep_form` for
//! two blocks of water. Ground says how far from water such a plant may stand on it
//! (`water_reach`, in blocks; 255 means anywhere).

use bevy::math::IVec3;

use crate::blocks::{BlockId, BlockRegistry, AIR};

/// `water_reach` of ground they grow on wherever it is (mud, peat).
pub const ANYWHERE: u8 = u8::MAX;

/// Whether water lies within `reach` blocks sideways of the plant cell `at`, level with
/// the ground under it, a block below that, or with the plant's own foot.
fn water_near(registry: &BlockRegistry, get: &impl Fn(IVec3) -> BlockId, at: IVec3, reach: i32) -> bool {
    (-reach..=reach).any(|dx| {
        let rest = reach - dx.abs();
        (-rest..=rest).any(|dz| (-2..=0).any(|dy| registry.def(get(at + IVec3::new(dx, dy, dz))).fluid))
    })
}

/// The cells a `held` water plant put at `at` would fill, bottom first, or `None` if it
/// can't grow there. On dry ground it is its ordinary height; standing in one block of
/// water it is the same; in two, it is its deep form, a block taller.
pub fn site(registry: &BlockRegistry, get: impl Fn(IVec3) -> BlockId, held: BlockId, at: IVec3) -> Option<Vec<(IVec3, BlockId)>> {
    let ground = registry.def(get(at - IVec3::Y));
    let reach = ground.water_reach;
    if reach == 0 || !ground.solid {
        return None;
    }
    let free = |id: BlockId| id == AIR || (registry.def(id).replaceable && !registry.def(id).fluid);
    let water = |id: BlockId| {
        let d = registry.def(id);
        d.fluid && d.layered.is_none()
    };
    let depth = (0..3).take_while(|&y| water(get(at + IVec3::Y * y))).count();
    let kind = match depth {
        0 if free(get(at)) && (reach == ANYWHERE || water_near(registry, &get, at, reach as i32)) => held,
        1 => held,
        2 => registry.by_name(registry.def(held).deep_form.as_deref()?).ok()?,
        _ => return None,
    };
    // Up the plant: in the water it takes the water in, above it stands in air.
    let mut cells = Vec::new();
    let mut part = Some(kind);
    let mut pos = at;
    while let Some(id) = part {
        let there = get(pos);
        let placed = if water(there) {
            registry.variant(id, there)?
        } else if free(there) {
            id
        } else {
            return None;
        };
        cells.push((pos, placed));
        part = registry.upper_half(id);
        pos += IVec3::Y;
    }
    Some(cells)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn names(registry: &BlockRegistry, world: &HashMap<IVec3, BlockId>, at: IVec3) -> Option<Vec<String>> {
        let get = |p: IVec3| world.get(&p).copied().unwrap_or(AIR);
        site(registry, get, registry.id("cattail"), at).map(|cells| cells.iter().map(|c| registry.def(c.1).id.clone()).collect())
    }

    /// A strip of `ground` with water `away` blocks east of the spot.
    fn shore(r: &BlockRegistry, ground: &str, away: i32) -> HashMap<IVec3, BlockId> {
        let mut world = HashMap::new();
        for x in 0..=away {
            world.insert(IVec3::new(x, 0, 0), r.id(if x == away && away > 0 { "water" } else { ground }));
        }
        world
    }

    #[test]
    fn how_far_from_water_they_grow_depends_on_the_ground() {
        let r = BlockRegistry::with_defaults();
        let spot = IVec3::Y;
        for (ground, away, grows) in [
            ("grass", 1, true),
            ("grass", 2, true),
            ("grass", 3, false),
            ("sand", 2, true),
            ("clay", 5, true),
            ("clay", 6, false),
            ("mud", 40, true),
            ("peat_moss", 40, true),
            ("mud", 0, true),
            ("planks", 1, false),
            ("bricks", 1, false),
        ] {
            assert_eq!(names(&r, &shore(&r, ground, away), spot).is_some(), grows, "{ground}, water {away} away");
        }
    }

    #[test]
    fn they_stand_in_one_or_two_blocks_of_water_and_grow_taller_for_two() {
        let r = BlockRegistry::with_defaults();
        let mut world = HashMap::from([(IVec3::ZERO, r.id("sand")), (IVec3::Y, r.id("water"))]);
        assert_eq!(names(&r, &world, IVec3::Y).unwrap(), ["cattail@water", "cattail_top"]);
        world.insert(IVec3::Y * 2, r.id("water"));
        assert_eq!(names(&r, &world, IVec3::Y).unwrap(), ["cattail_deep@water", "cattail_deep_middle@water", "cattail_deep_top"]);
        world.insert(IVec3::Y * 3, r.id("water"));
        assert_eq!(names(&r, &world, IVec3::Y), None, "three deep is too deep");
        // No room above, no plant.
        world.remove(&(IVec3::Y * 2));
        world.remove(&(IVec3::Y * 3));
        world.insert(IVec3::Y * 2, r.id("stone"));
        assert_eq!(names(&r, &world, IVec3::Y), None);
    }

    /// A flowering water plant stands up out of its water, never wholly under it.
    #[test]
    fn pickerelweed_in_water_flowers_above_the_surface() {
        let reg = BlockRegistry::with_defaults();
        let water = reg.id("water");
        let get = |p: IVec3| match p.y {
            ..10 => reg.id("mud"),
            10 => water,
            _ => AIR,
        };
        let cells = site(&reg, get, reg.id("pickerelweed"), IVec3::new(0, 10, 0)).expect("stands in one block of water");
        assert_eq!(cells.len(), 2);
        assert_eq!(cells[0].1, reg.id("pickerelweed@water"));
        assert_eq!(cells[1], (IVec3::new(0, 11, 0), reg.id("pickerelweed_top")), "the top is in the air");
    }

}
