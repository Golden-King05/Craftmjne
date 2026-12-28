//! Slabs, stairs and blocks bigger than one cell.
//!
//! Every orientation is its own derived block (`brick_slab#top`, `brick_stairs#e_top`,
//! `kiln#s2`), made when the registry loads, so saves, the mesher and collision need
//! nothing special. This module says what those orientations are and what they look like.
//! Which block to put down is decided here too (`placement`).

use bevy::math::{IVec3, Vec3};

use crate::blocks::{BlockId, BlockRegistry, Shape, AIR};

/// North (-z), east (+x), south (+z), west (-x): clockwise seen from above.
pub const NORTH: u8 = 0;
pub const EAST: u8 = 1;
pub const SOUTH: u8 = 2;
pub const WEST: u8 = 3;
const LETTERS: [char; 4] = ['n', 'e', 's', 'w'];

pub fn dir(f: u8) -> IVec3 {
    [IVec3::NEG_Z, IVec3::X, IVec3::Z, IVec3::NEG_X][f as usize % 4]
}

pub fn right(f: u8) -> u8 {
    (f + 1) % 4
}

pub fn left(f: u8) -> u8 {
    (f + 3) % 4
}

pub fn opposite(f: u8) -> u8 {
    (f + 2) % 4
}

/// The compass direction nearest to where `look` points.
pub fn facing_of(look: Vec3) -> u8 {
    if look.x.abs() > look.z.abs() {
        if look.x > 0.0 { EAST } else { WEST }
    } else if look.z > 0.0 {
        SOUTH
    } else {
        NORTH
    }
}

/// Which half of its cell a slab fills.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Bottom,
    Top,
    /// A vertical slab against that side.
    Wall(u8),
}

impl Side {
    pub const ALL: [Side; 6] = [Side::Bottom, Side::Top, Side::Wall(0), Side::Wall(1), Side::Wall(2), Side::Wall(3)];

    pub fn other(self) -> Side {
        match self {
            Side::Bottom => Side::Top,
            Side::Top => Side::Bottom,
            Side::Wall(f) => Side::Wall(opposite(f)),
        }
    }

    /// Toward the filled half.
    pub fn toward(self) -> IVec3 {
        match self {
            Side::Bottom => IVec3::NEG_Y,
            Side::Top => IVec3::Y,
            Side::Wall(f) => dir(f),
        }
    }

    fn suffix(self) -> String {
        match self {
            Side::Bottom => "bottom".into(),
            Side::Top => "top".into(),
            Side::Wall(f) => LETTERS[f as usize].to_string(),
        }
    }
}

/// How a stair bends to meet its neighbours, as in Minecraft.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Bend {
    Straight,
    OuterLeft,
    OuterRight,
    InnerLeft,
    InnerRight,
}

impl Bend {
    pub const ALL: [Bend; 5] = [Bend::Straight, Bend::OuterLeft, Bend::OuterRight, Bend::InnerLeft, Bend::InnerRight];

    fn suffix(self) -> &'static str {
        match self {
            Bend::Straight => "",
            Bend::OuterLeft => "_ol",
            Bend::OuterRight => "_or",
            Bend::InnerLeft => "_il",
            Bend::InnerRight => "_ir",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form {
    Slab(Side),
    /// Two slabs in one cell, filling it: the first named is on `Side`, the second opposite.
    SlabPair(Side),
    /// `facing` is the way it climbs.
    Stairs { facing: u8, top: bool, bend: Bend },
    /// A stair on its side: the step is against `facing` and the side to its `right`.
    WallStairs { facing: u8, right: bool },
    /// One cell of a block bigger than one: `index` counts across then up, `front` is the
    /// way its face points.
    Part { front: u8, index: u8 },
}

/// A box in sixteenths of a cell, drawn with `of`'s textures.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cuboid {
    pub min: [u8; 3],
    pub max: [u8; 3],
    pub of: BlockId,
}

/// What a derived orientation is: which block it is a form of, and its shape.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Variant {
    pub of: BlockId,
    pub form: Form,
    /// Empty for parts of big blocks, which are drawn by their models.
    pub boxes: Vec<Cuboid>,
}

/// Cuts `min..max` down to the half toward `side`.
fn halve(mut b: Cuboid, side: Side) -> Cuboid {
    let t = side.toward();
    for a in 0..3 {
        match [t.x, t.y, t.z][a] {
            1 => b.min[a] = b.min[a].max(8),
            -1 => b.max[a] = b.max[a].min(8),
            _ => {}
        }
    }
    b
}

pub fn boxes(form: Form, of: BlockId) -> Vec<Cuboid> {
    let full = Cuboid { min: [0; 3], max: [16; 3], of };
    match form {
        Form::Slab(side) | Form::SlabPair(side) => vec![halve(full, side)],
        Form::Stairs { facing, top, bend } => {
            let base = if top { Side::Top } else { Side::Bottom };
            let step = halve(full, base.other());
            let back = halve(step, Side::Wall(facing));
            let (l, r) = (Side::Wall(left(facing)), Side::Wall(right(facing)));
            let front = halve(step, Side::Wall(opposite(facing)));
            let mut out = vec![halve(full, base)];
            match bend {
                Bend::Straight => out.push(back),
                Bend::OuterLeft => out.push(halve(back, l)),
                Bend::OuterRight => out.push(halve(back, r)),
                Bend::InnerLeft => out.extend([back, halve(front, l)]),
                Bend::InnerRight => out.extend([back, halve(front, r)]),
            }
            out
        }
        Form::WallStairs { facing, right: r } => {
            let side = if r { right(facing) } else { left(facing) };
            vec![halve(full, Side::Wall(facing)), halve(halve(full, Side::Wall(opposite(facing))), Side::Wall(side))]
        }
        Form::Part { .. } => Vec::new(),
    }
}

/// The name of an orientation of `base`. The base block itself is the first of each shape
/// (a bottom slab, a straight stair climbing north).
pub fn name(base: &str, form: Form) -> String {
    match form {
        Form::Slab(Side::Bottom) => base.to_string(),
        Form::Slab(s) => format!("{base}#{}", s.suffix()),
        Form::SlabPair(s) => format!("{base}#{}", s.suffix()),
        Form::Stairs { facing: NORTH, top: false, bend: Bend::Straight } => base.to_string(),
        Form::Stairs { facing, top, bend } => {
            format!("{base}#{}{}{}", LETTERS[facing as usize], if top { "_top" } else { "" }, bend.suffix())
        }
        Form::WallStairs { facing, right } => format!("{base}#wall_{}{}", LETTERS[facing as usize], if right { 'r' } else { 'l' }),
        Form::Part { front, index } => format!("{base}#{}{index}", LETTERS[front as usize]),
    }
}

/// Every orientation of a slab, of stairs.
pub fn slab_forms() -> impl Iterator<Item = Form> {
    Side::ALL.into_iter().map(Form::Slab)
}

pub fn stair_forms() -> Vec<Form> {
    let mut out = Vec::new();
    for facing in 0..4 {
        for top in [false, true] {
            out.extend(Bend::ALL.into_iter().map(|bend| Form::Stairs { facing, top, bend }));
        }
        out.extend([false, true].map(|right| Form::WallStairs { facing, right }));
    }
    out
}

/// Where part `index` of a `size` (across, up) block sits, from part 0, with its face toward `front`.
pub fn part_offset(size: [u8; 2], front: u8, index: u8) -> IVec3 {
    // Seen from in front, parts run left to right.
    let across = dir(left(front));
    across * (index % size[0]) as i32 + IVec3::Y * (index / size[0]) as i32
}

/// The bend a stair at `pos` should have, from the stairs around it (Minecraft's rule).
pub fn bend_at(registry: &BlockRegistry, get: impl Fn(IVec3) -> BlockId, pos: IVec3) -> Option<BlockId> {
    let stair = |id: BlockId| match registry.def(id).variant.as_ref().map(|v| v.form) {
        Some(Form::Stairs { facing, top, bend }) => Some((facing, top, bend)),
        _ => None,
    };
    let here = get(pos);
    let (facing, top, bend) = stair(here)?;
    // Not bent toward a neighbour that continues this straight run.
    let free = |p: IVec3| !matches!(stair(get(p)), Some((f, t, _)) if f == facing && t == top);
    let turned = |p: IVec3| stair(get(p)).filter(|&(f, t, _)| t == top && f % 2 != facing % 2).map(|s| s.0);
    let want = match turned(pos + dir(facing)).filter(|&f| free(pos + dir(opposite(f)))) {
        Some(f) if f == left(facing) => Bend::OuterLeft,
        Some(_) => Bend::OuterRight,
        None => match turned(pos - dir(facing)).filter(|&f| free(pos + dir(f))) {
            Some(f) if f == left(facing) => Bend::InnerLeft,
            Some(_) => Bend::InnerRight,
            None => Bend::Straight,
        },
    };
    if want == bend {
        return None;
    }
    let base = registry.def(here).variant.as_ref()?.of;
    let turned = registry.by_name(&name(&registry.def(base).id, Form::Stairs { facing, top, bend: want })).ok()?;
    Some(registry.relayered(turned, here))
}

/// Where the player is aiming and how.
#[derive(Clone, Copy, Debug)]
pub struct Aim {
    /// The block aimed at, and the face of it.
    pub pos: IVec3,
    pub normal: IVec3,
    /// The point on that face.
    pub point: Vec3,
    pub look: Vec3,
    /// The auxiliary-placement control is held: stand slabs and stairs on their sides.
    pub aux: bool,
}

fn side_of(registry: &BlockRegistry, id: BlockId) -> Option<Side> {
    match registry.def(id).variant.as_ref()?.form {
        Form::Slab(side) => Some(side),
        _ => None,
    }
}

/// The pair block of two slabs, `a` filling `side` and `b` the rest.
pub fn pair(registry: &BlockRegistry, a: BlockId, side: Side, b: BlockId) -> Option<BlockId> {
    let base = |id: BlockId| registry.def(id).variant.as_ref().map(|v| v.of);
    let (mut a, mut b, mut side) = (base(a)?, base(b)?, side);
    // Pairs are named lower half first (and west, and north).
    if matches!(side, Side::Top | Side::Wall(SOUTH) | Side::Wall(EAST)) {
        (a, b, side) = (b, a, side.other());
    }
    let joined = format!("{}+{}", registry.def(a).id, registry.def(b).id);
    registry.by_name(&name(&joined, Form::SlabPair(side))).ok()
}

/// Which side a slab put into the cell at `cell` should fill.
fn slab_side(aim: &Aim, cell: IVec3) -> Side {
    let at = aim.point - cell.as_vec3() - Vec3::splat(0.5);
    let n = aim.normal;
    if !aim.aux {
        return if n.y > 0 || (n.y == 0 && at.y <= 0.0) { Side::Bottom } else { Side::Top };
    }
    // Standing on its side: against whichever edge is aimed near, else flat against what
    // was clicked (or, on a floor or ceiling, the far side from the player).
    let (x, z) = (at.x, at.z);
    let near = |v: f32| v.abs() > 0.2;
    let wall = if n.x != 0 {
        if near(z) { if z > 0.0 { SOUTH } else { NORTH } } else { facing_of(-n.as_vec3()) }
    } else if n.z != 0 {
        if near(x) { if x > 0.0 { EAST } else { WEST } } else { facing_of(-n.as_vec3()) }
    } else if near(x) || near(z) {
        facing_of(Vec3::new(x, 0.0, z))
    } else {
        facing_of(aim.look)
    };
    Side::Wall(wall)
}

/// Where a slab or stair held in the hand would go, and as which block. `None` for any
/// other block, or if there's no room. The caller checks the player isn't in the way.
pub fn placement(registry: &BlockRegistry, get: impl Fn(IVec3) -> BlockId, held: BlockId, aim: Aim) -> Option<(IVec3, BlockId)> {
    let shape = registry.def(held).shape;
    let free = |p: IVec3| {
        let id = get(p);
        id == AIR || registry.def(id).replaceable
    };
    let next = aim.pos + aim.normal;
    match shape {
        Shape::Slab => {
            // Filling up the empty half of the slab clicked on.
            if let Some(there) = side_of(registry, get(aim.pos)) {
                let empty = there.other();
                if aim.normal == empty.toward() {
                    return pair(registry, get(aim.pos), there, held).map(|id| (aim.pos, id));
                }
            }
            // Or of a slab already in the neighbouring cell.
            if let Some(there) = side_of(registry, get(next)) {
                return pair(registry, get(next), there, held).map(|id| (next, id));
            }
            let form = Form::Slab(slab_side(&aim, next));
            let id = registry.by_name(&name(&registry.def(held).id, form)).ok()?;
            free(next).then_some((next, id))
        }
        Shape::Stairs => {
            let facing = facing_of(aim.look);
            let form = if aim.aux {
                let at = aim.point - next.as_vec3() - Vec3::splat(0.5);
                let right = at.dot(dir(right(facing)).as_vec3()) > 0.0;
                Form::WallStairs { facing, right }
            } else {
                Form::Stairs { facing, top: slab_side(&aim, next) == Side::Top, bend: Bend::Straight }
            };
            let id = registry.by_name(&name(&registry.def(held).id, form)).ok()?;
            free(next).then_some((next, id))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn aim(normal: IVec3, point: Vec3, aux: bool) -> Aim {
        Aim { pos: IVec3::ZERO, normal, point, look: Vec3::Z, aux }
    }

    fn put(registry: &BlockRegistry, world: &HashMap<IVec3, BlockId>, held: &str, aim: Aim) -> Option<(IVec3, String)> {
        let get = |p: IVec3| world.get(&p).copied().unwrap_or(AIR);
        placement(registry, get, registry.id(held), aim).map(|(p, id)| (p, registry.def(id).id.clone()))
    }

    #[test]
    fn slabs_go_low_or_high_by_where_you_aim_and_stand_up_with_the_aux_key() {
        let r = BlockRegistry::with_defaults();
        let floor = HashMap::from([(IVec3::ZERO, r.id("stone"))]);
        let top = |x: f32, z: f32, aux| aim(IVec3::Y, Vec3::new(x, 1.0, z), aux);
        assert_eq!(put(&r, &floor, "brick_slab", top(0.5, 0.5, false)), Some((IVec3::Y, "brick_slab".into())));
        assert_eq!(put(&r, &floor, "brick_slab", top(0.95, 0.5, true)), Some((IVec3::Y, "brick_slab#e".into())));
        let ceiling = aim(IVec3::NEG_Y, Vec3::new(0.5, 0.0, 0.5), false);
        assert_eq!(put(&r, &floor, "brick_slab", ceiling), Some((IVec3::NEG_Y, "brick_slab#top".into())));
        let high = aim(IVec3::X, Vec3::new(1.0, 0.8, 0.5), false);
        assert_eq!(put(&r, &floor, "brick_slab", high), Some((IVec3::X, "brick_slab#top".into())));
        // Flat against the side clicked.
        let side = aim(IVec3::X, Vec3::new(1.0, 0.5, 0.5), true);
        assert_eq!(put(&r, &floor, "brick_slab", side), Some((IVec3::X, "brick_slab#w".into())));
    }

    #[test]
    fn two_slabs_of_either_kind_share_a_cell() {
        let r = BlockRegistry::with_defaults();
        for (there, held, want) in [
            ("brick_slab", "plank_slab", "brick_slab+plank_slab#bottom"),
            ("brick_slab#top", "plank_slab", "plank_slab+brick_slab#bottom"),
            ("plank_slab#w", "brick_slab", "plank_slab+brick_slab#w"),
            ("plank_slab#e", "brick_slab", "brick_slab+plank_slab#w"),
        ] {
            let there_id = r.id(there);
            let side = side_of(&r, there_id).unwrap();
            let world = HashMap::from([(IVec3::ZERO, there_id)]);
            let n = side.other().toward();
            let click = aim(n, Vec3::splat(0.5), false);
            assert_eq!(put(&r, &world, held, click), Some((IVec3::ZERO, want.to_string())), "{there} + {held}");
        }
        // Clicking the floor beside a half-filled cell fills the rest of it.
        let world = HashMap::from([(IVec3::ZERO, r.id("stone")), (IVec3::Y, r.id("brick_slab"))]);
        let click = aim(IVec3::Y, Vec3::new(0.5, 1.0, 0.5), false);
        assert_eq!(put(&r, &world, "brick_slab", click), Some((IVec3::Y, "brick_slab+brick_slab#bottom".into())));
    }

    #[test]
    fn stairs_climb_away_from_you_and_bend_to_meet_each_other() {
        let r = BlockRegistry::with_defaults();
        let floor = HashMap::from([(IVec3::ZERO, r.id("stone"))]);
        let click = aim(IVec3::Y, Vec3::new(0.8, 1.0, 0.5), false);
        assert_eq!(put(&r, &floor, "brick_stairs", click).unwrap().1, "brick_stairs#s");
        let stood = put(&r, &floor, "brick_stairs", Aim { aux: true, ..click }).unwrap().1;
        assert!(stood.starts_with("brick_stairs#wall_s"), "{stood}");

        let bend = |world: &HashMap<IVec3, BlockId>| {
            bend_at(&r, |p| world.get(&p).copied().unwrap_or(AIR), IVec3::ZERO).map(|id| r.def(id).id.clone())
        };
        let north = r.id("brick_stairs");
        let mut world = HashMap::from([(IVec3::ZERO, north)]);
        assert_eq!(bend(&world), None, "alone it stays straight");
        // Ahead of it, turned west (its left): an outer corner.
        world.insert(dir(NORTH), r.id("brick_stairs#w"));
        assert_eq!(bend(&world).as_deref(), Some("brick_stairs#n_ol"));
        world.remove(&dir(NORTH));
        world.insert(dir(SOUTH), r.id("brick_stairs#e"));
        assert_eq!(bend(&world).as_deref(), Some("brick_stairs#n_ir"));
    }

    #[test]
    fn a_wet_stair_keeps_its_water_when_it_bends() {
        let r = BlockRegistry::with_defaults();
        let water = r.id("water");
        let wet = r.variant(r.id("brick_stairs"), water).unwrap();
        let world = HashMap::from([(IVec3::ZERO, wet), (dir(NORTH), r.id("brick_stairs#w"))]);
        let bent = bend_at(&r, |p| world.get(&p).copied().unwrap_or(AIR), IVec3::ZERO).unwrap();
        assert_eq!(r.def(bent).id, "brick_stairs#n_ol@water");
    }

    #[test]
    fn a_big_blocks_parts_run_left_to_right_as_you_face_it() {
        // Facing south you look north at it, so its right is east.
        assert_eq!(part_offset([2, 1], SOUTH, 1), IVec3::X);
        assert_eq!(part_offset([2, 2], NORTH, 3), IVec3::new(-1, 1, 0));
    }
}
