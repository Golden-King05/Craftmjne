//! Finding a way: A* over the cells a mob can stand in. It steps up one block, drops a
//! few, won't cut a corner and would rather not get wet unless it swims. Pure.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use bevy::prelude::*;

use super::ground::Ground;

/// Cells explored before giving up and heading for the closest one found.
pub const MAX_NODES: usize = 500;

#[derive(Clone, Copy, Debug)]
pub struct Walker {
    /// Cells of headroom it needs.
    pub tall: i32,
    /// Blocks it will drop without looking for another way.
    pub max_drop: i32,
    /// Whether water is as good as ground to it.
    pub swims: bool,
}

/// Whether a body can be in `cell`: nothing there taller than it can step onto.
fn open(ground: &impl Ground, cell: IVec3) -> bool {
    ground.solid_height(cell) <= 0.55
}

fn fits(ground: &impl Ground, feet: IVec3, who: Walker) -> bool {
    open(ground, feet) && (1..who.tall).all(|dy| ground.solid_height(feet + IVec3::Y * dy) <= 0.0)
}

/// Whether it can stand (or swim) with its feet in `cell`.
pub fn standable(ground: &impl Ground, cell: IVec3, who: Walker) -> bool {
    if !fits(ground, cell, who) {
        return false;
    }
    ground.water(cell) || ground.solid_height(cell) > 0.0 || ground.solid_height(cell - IVec3::Y) > 0.55
}

fn neighbours(ground: &impl Ground, from: IVec3, who: Walker, out: &mut Vec<(IVec3, u32)>) {
    out.clear();
    let wet = |c: IVec3| if ground.water(c) && !who.swims { 40 } else { 0 };
    for d in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
        let side = from + d;
        if standable(ground, side, who) {
            out.push((side, 10 + wet(side)));
            continue;
        }
        // Up one: needs headroom above where it is now.
        let up = side + IVec3::Y;
        if standable(ground, up, who) && ground.solid_height(from + IVec3::Y * who.tall) <= 0.0 {
            out.push((up, 16 + wet(up)));
            continue;
        }
        // Off an edge: the way out has to be clear, then look for the floor.
        if fits(ground, side, who) {
            for drop in 1..=who.max_drop {
                let down = side - IVec3::Y * drop;
                if standable(ground, down, who) {
                    out.push((down, 10 + 3 * drop as u32 + wet(down)));
                    break;
                }
                if !open(ground, down) {
                    break;
                }
            }
        }
    }
    for (dx, dz) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
        let to = from + IVec3::new(dx, 0, dz);
        let straight = [from + IVec3::new(dx, 0, 0), from + IVec3::new(0, 0, dz)];
        if standable(ground, to, who) && straight.iter().all(|&c| standable(ground, c, who)) {
            out.push((to, 14 + wet(to)));
        }
    }
}

fn estimate(a: IVec3, b: IVec3) -> u32 {
    let d = (a - b).abs();
    let (lo, hi) = (d.x.min(d.z) as u32, d.x.max(d.z) as u32);
    lo * 14 + (hi - lo) * 10 + d.y as u32 * 6
}

/// The cells to walk through from `start` (not included) towards `goal`. If `goal` can't be
/// reached within [`MAX_NODES`], the way to the closest cell found; empty if nowhere is closer.
pub fn find(ground: &impl Ground, start: IVec3, goal: IVec3, who: Walker) -> Vec<IVec3> {
    let mut queue = BinaryHeap::new();
    let mut came: HashMap<IVec3, (IVec3, u32)> = HashMap::new();
    came.insert(start, (start, 0));
    queue.push((Reverse((estimate(start, goal), 0u32)), start.to_array()));
    let mut best = (estimate(start, goal), start);
    let mut next = Vec::new();
    let mut explored = 0;
    while let Some((Reverse((_, cost)), here)) = queue.pop() {
        let here = IVec3::from_array(here);
        if cost > came[&here].1 {
            continue;
        }
        let near = estimate(here, goal);
        if near < best.0 {
            best = (near, here);
        }
        explored += 1;
        if here == goal || explored > MAX_NODES {
            break;
        }
        neighbours(ground, here, who, &mut next);
        for &(to, step) in &next {
            let total = cost + step;
            if came.get(&to).is_none_or(|&(_, c)| total < c) {
                came.insert(to, (here, total));
                queue.push((Reverse((total + estimate(to, goal), total)), to.to_array()));
            }
        }
    }
    let mut at = best.1;
    let mut path = Vec::new();
    while at != start {
        path.push(at);
        at = came[&at].0;
    }
    path.reverse();
    path
}

#[cfg(test)]
mod tests {
    use super::super::ground::Cells;
    use super::*;

    const WHO: Walker = Walker { tall: 2, max_drop: 3, swims: false };

    fn at(x: i32, y: i32, z: i32) -> IVec3 {
        IVec3::new(x, y, z)
    }

    #[test]
    fn a_clear_floor_gives_a_straight_way() {
        let g = Cells::floor(10, 0);
        let path = find(&g, at(0, 0, 0), at(5, 0, 0), WHO);
        assert_eq!(path.len(), 5);
        assert_eq!(*path.last().unwrap(), at(5, 0, 0));
    }

    #[test]
    fn it_goes_round_a_wall_without_cutting_the_corner() {
        let mut g = Cells::floor(10, 0);
        for z in -3..=3 {
            for y in 0..3 {
                g.solid.insert(at(2, y, z));
            }
        }
        let path = find(&g, at(0, 0, 0), at(4, 0, 0), WHO);
        assert_eq!(*path.last().unwrap(), at(4, 0, 0));
        assert!(path.iter().all(|&c| !g.solid.contains(&c)));
        assert!(path.iter().any(|c| c.z.abs() > 3), "round the end: {path:?}");
        for w in path.windows(2) {
            let d = w[1] - w[0];
            if d.x != 0 && d.z != 0 {
                assert!(!g.solid.contains(&(w[0] + IVec3::new(d.x, 0, 0))) && !g.solid.contains(&(w[0] + IVec3::new(0, 0, d.z))));
            }
        }
    }

    #[test]
    fn it_climbs_single_steps_drops_a_little_and_no_further() {
        let mut g = Cells::floor(10, 0);
        // A staircase up, then a ledge.
        for (x, h) in [(2, 1), (3, 2), (4, 3)] {
            for y in 0..h {
                // Narrow enough to walk round the end of.
                for z in -2..=2 {
                    g.solid.insert(at(x, y, z));
                }
            }
        }
        let up = find(&g, at(0, 0, 0), at(4, 3, 0), WHO);
        assert_eq!(*up.last().unwrap(), at(4, 3, 0), "{up:?}");
        let down = find(&g, at(4, 3, 0), at(6, 0, 0), WHO);
        assert_eq!(*down.last().unwrap(), at(6, 0, 0), "three down is fine: {down:?}");
        let timid = Walker { max_drop: 1, ..WHO };
        let back = find(&g, at(4, 3, 0), at(6, 0, 0), timid);
        assert_eq!(*back.last().unwrap(), at(6, 0, 0), "down the stairs instead: {back:?}");
        assert!(back.iter().any(|c| c.x < 4), "{back:?}");
    }

    #[test]
    fn low_ceilings_and_water_are_respected() {
        let mut g = Cells::floor(10, 0);
        for z in -10..=10 {
            g.solid.insert(at(2, 1, z));
        }
        let tall = find(&g, at(0, 0, 0), at(4, 0, 0), WHO);
        assert!(tall.iter().all(|c| c.x < 2), "can't duck: {tall:?}");
        let short = find(&g, at(0, 0, 0), at(4, 0, 0), Walker { tall: 1, ..WHO });
        assert_eq!(*short.last().unwrap(), at(4, 0, 0));

        let mut g = Cells::floor(10, 0);
        for z in -2..=2 {
            g.water.insert(at(2, 0, z));
        }
        let dry = find(&g, at(0, 0, 0), at(4, 0, 0), WHO);
        assert!(dry.iter().all(|c| !g.water.contains(c)), "walks round: {dry:?}");
        let wet = find(&g, at(0, 0, 0), at(4, 0, 0), Walker { swims: true, ..WHO });
        assert_eq!(wet.len(), 4, "swims straight over: {wet:?}");
    }

    #[test]
    fn an_unreachable_goal_gets_it_as_close_as_it_can() {
        let mut g = Cells::floor(6, 0);
        for z in -6..=6 {
            for y in 0..3 {
                g.solid.insert(at(3, y, z));
            }
        }
        let path = find(&g, at(0, 0, 0), at(5, 0, 0), WHO);
        assert_eq!(path.last().unwrap().x, 2, "{path:?}");
        assert!(find(&g, at(2, 0, 0), at(5, 0, 0), WHO).is_empty());
    }
}
