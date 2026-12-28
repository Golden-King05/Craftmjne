//! What a mob can know about the blocks around it: what stops it, and what's water.
//! Physics and pathfinding ask only this, so both can be tested on a hand-made world.

use bevy::prelude::*;

use crate::blocks::{Tables, AIR};
use crate::entities::Aabb;
use crate::world::{ChunkMap, Collider};

/// The solid parts of one cell, and whether it holds water.
pub trait Ground {
    /// Appends the world-space boxes that stop a body in `cell`.
    fn boxes(&self, cell: IVec3, out: &mut Vec<Aabb>);
    fn water(&self, cell: IVec3) -> bool;

    /// How high within `cell` its solid part reaches, `0.0..=1.0`.
    fn solid_height(&self, cell: IVec3) -> f32 {
        let mut boxes = Vec::new();
        self.boxes(cell, &mut boxes);
        boxes.iter().fold(0.0f32, |h, b| h.max(b.max.y - cell.y as f32))
    }
}

pub fn full(cell: IVec3) -> Aabb {
    Aabb { min: cell.as_vec3(), max: cell.as_vec3() + Vec3::ONE }
}

/// The live world.
pub struct World<'a> {
    pub map: &'a ChunkMap,
    pub tables: &'a Tables,
}

impl Ground for World<'_> {
    fn boxes(&self, cell: IVec3, out: &mut Vec<Aabb>) {
        match self.map.collider_at(self.tables, cell) {
            Collider::None => {}
            Collider::Full => out.push(full(cell)),
            Collider::Boxes(boxes) => {
                let base = cell.as_vec3();
                out.extend(boxes.iter().map(|b| Aabb { min: base + Vec3::from(b.min), max: base + Vec3::from(b.max) }));
            }
        }
    }

    fn water(&self, cell: IVec3) -> bool {
        let id = self.map.get_block(cell);
        id != AIR && self.tables.fluid_kind[id as usize] != AIR
    }
}

/// A world made of two sets of cells, for tests.
#[cfg(test)]
#[derive(Default)]
pub struct Cells {
    pub solid: std::collections::HashSet<IVec3>,
    pub half: std::collections::HashSet<IVec3>,
    pub water: std::collections::HashSet<IVec3>,
}

#[cfg(test)]
impl Cells {
    /// A floor whose top is at `y`, over `-r..=r`.
    pub fn floor(r: i32, y: i32) -> Self {
        let mut c = Self::default();
        for x in -r..=r {
            for z in -r..=r {
                c.solid.insert(IVec3::new(x, y - 1, z));
            }
        }
        c
    }
}

#[cfg(test)]
impl Ground for Cells {
    fn boxes(&self, cell: IVec3, out: &mut Vec<Aabb>) {
        if self.solid.contains(&cell) {
            out.push(full(cell));
        } else if self.half.contains(&cell) {
            out.push(Aabb { min: cell.as_vec3(), max: cell.as_vec3() + Vec3::new(1.0, 0.5, 1.0) });
        }
    }

    fn water(&self, cell: IVec3) -> bool {
        self.water.contains(&cell)
    }
}
