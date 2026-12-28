//! How a mob's body moves: gravity, walking into things, stepping and jumping up,
//! swimming and flying. Pure: it only sees a [`Ground`].

use bevy::prelude::*;

use super::ground::Ground;
use crate::entities::Aabb;

pub const GRAVITY: f32 = 28.0;
/// The most a walking mob climbs without jumping (a slab).
pub const STEP_UP: f32 = 0.6;
const EPS: f32 = 1e-4;
const FALL_LIMIT: f32 = 50.0;
/// How hard water holds a body up, and how fast it lets it sink or rise.
const WATER_DRAG: f32 = 4.0;
const SWIM_RISE: f32 = 2.4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    /// The middle of the feet.
    pub pos: Vec3,
    pub vel: Vec3,
    pub half: f32,
    pub height: f32,
    pub on_ground: bool,
    pub in_water: bool,
    /// Set by a step that walked into something it couldn't step over.
    pub blocked: bool,
    /// The highest point of the current fall, for fall damage.
    pub fall_peak: f32,
}

/// What the body is trying to do this step.
#[derive(Clone, Copy, Debug, Default)]
pub struct Drive {
    /// Horizontal velocity wanted, blocks a second.
    pub walk: Vec2,
    /// Jump (from the ground) this step, `jump_speed` blocks a second upwards.
    pub jump: bool,
    pub jump_speed: f32,
    /// Flyers: the vertical velocity wanted, with gravity off.
    pub fly: Option<f32>,
    /// Keeps its head above water.
    pub swim: bool,
}

/// The upward speed that lifts a body `blocks` high.
pub fn jump_speed(blocks: f32) -> f32 {
    (2.0 * GRAVITY * blocks).sqrt()
}

impl Body {
    pub fn new(pos: Vec3, width: f32, height: f32) -> Self {
        Self { pos, vel: Vec3::ZERO, half: width / 2.0, height, on_ground: false, in_water: false, blocked: false, fall_peak: pos.y }
    }

    pub fn aabb(&self) -> Aabb {
        Aabb {
            min: Vec3::new(self.pos.x - self.half, self.pos.y, self.pos.z - self.half),
            max: Vec3::new(self.pos.x + self.half, self.pos.y + self.height, self.pos.z + self.half),
        }
    }

    /// Every solid box near the body and the move it wants to make.
    fn nearby(&self, ground: &impl Ground, delta: Vec3) -> Vec<Aabb> {
        let b = self.aabb();
        let lo = b.min.min(b.min + delta) - Vec3::new(0.0, 1.0, 0.0);
        let hi = b.max.max(b.max + delta) + Vec3::new(0.0, STEP_UP, 0.0);
        let (lo, hi) = (lo.floor().as_ivec3(), hi.floor().as_ivec3());
        let mut out = Vec::new();
        for y in lo.y..=hi.y {
            for z in lo.z..=hi.z {
                for x in lo.x..=hi.x {
                    ground.boxes(IVec3::new(x, y, z), &mut out);
                }
            }
        }
        out
    }

    /// Moves along one axis as far as `boxes` allow; `false` if something stopped it.
    /// A box already overlapping the body never stops it, so nothing gets wedged.
    fn slide(&mut self, boxes: &[Aabb], axis: usize, delta: f32) -> bool {
        if delta == 0.0 {
            return true;
        }
        let me = self.aabb();
        let mut allowed = delta;
        for b in boxes {
            let across = [(axis + 1) % 3, (axis + 2) % 3];
            if across.iter().any(|&a| me.max[a] <= b.min[a] + EPS || me.min[a] >= b.max[a] - EPS) {
                continue;
            }
            if delta > 0.0 && me.max[axis] <= b.min[axis] + EPS {
                allowed = allowed.min(b.min[axis] - me.max[axis] - EPS);
            } else if delta < 0.0 && me.min[axis] >= b.max[axis] - EPS {
                allowed = allowed.max(b.max[axis] - me.min[axis] + EPS);
            }
        }
        self.pos[axis] += allowed;
        (allowed - delta).abs() < 1e-3
    }

    /// One step of at most a twentieth of a second.
    pub fn step(&mut self, ground: &impl Ground, drive: Drive, dt: f32) {
        let waist = (self.pos + Vec3::Y * (self.height * 0.5).min(0.6)).floor().as_ivec3();
        let was_wet = self.in_water;
        self.in_water = ground.water(waist);

        // Steer towards the wanted speed: quickly on the ground, less so in the air or
        // after being knocked back.
        let grip = if drive.fly.is_some() { 4.0 } else if self.on_ground { 14.0 } else { 3.0 };
        let want = if self.in_water { drive.walk * 0.6 } else { drive.walk };
        let t = (grip * dt).min(1.0);
        self.vel.x += (want.x - self.vel.x) * t;
        self.vel.z += (want.y - self.vel.z) * t;

        if let Some(up) = drive.fly {
            self.vel.y += (up - self.vel.y) * (4.0 * dt).min(1.0);
        } else if self.in_water {
            let target = if drive.swim { SWIM_RISE } else { -1.2 };
            self.vel.y += (target - self.vel.y) * (WATER_DRAG * dt).min(1.0);
        } else {
            self.vel.y = (self.vel.y - GRAVITY * dt).max(-FALL_LIMIT);
            if drive.jump && self.on_ground {
                self.vel.y = drive.jump_speed;
            } else if was_wet && drive.swim && self.vel.y > 0.0 {
                // Breaking the surface: enough of a kick to clamber out.
                self.vel.y = self.vel.y.max(jump_speed(0.6));
            }
        }

        let delta = self.vel * dt;
        let boxes = self.nearby(ground, delta);
        let start = *self;
        let grounded = self.on_ground;
        self.on_ground = false;

        let fell = self.slide(&boxes, 1, delta.y);
        if !fell {
            if delta.y < 0.0 {
                self.on_ground = true;
            }
            self.vel.y = 0.0;
        }
        let clear_x = self.slide(&boxes, 0, delta.x);
        let clear_z = self.slide(&boxes, 2, delta.z);
        self.blocked = !(clear_x && clear_z);

        // Walked into something low: try the same walk from half a block up.
        if self.blocked && grounded && drive.fly.is_none() {
            let mut lifted = start;
            lifted.slide(&boxes, 1, STEP_UP);
            let x = lifted.slide(&boxes, 0, delta.x);
            let z = lifted.slide(&boxes, 2, delta.z);
            lifted.slide(&boxes, 1, -STEP_UP - 0.01);
            let gain = |b: &Body| (b.pos.x - start.pos.x).powi(2) + (b.pos.z - start.pos.z).powi(2);
            if gain(&lifted) > gain(self) + 1e-6 && lifted.pos.y >= start.pos.y - 0.01 {
                self.pos = lifted.pos;
                self.on_ground = true;
                self.blocked = !(x && z);
                self.vel.y = 0.0;
            }
        }
        if !clear_x && self.blocked {
            self.vel.x = 0.0;
        }
        if !clear_z && self.blocked {
            self.vel.z = 0.0;
        }

        if self.on_ground || self.in_water || drive.fly.is_some() {
            self.fall_peak = self.pos.y;
        } else {
            self.fall_peak = self.fall_peak.max(self.pos.y);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::ground::Cells;
    use super::*;

    fn run(body: &mut Body, ground: &Cells, drive: Drive, seconds: f32) {
        for _ in 0..(seconds / 0.02) as usize {
            body.step(ground, drive, 0.02);
        }
    }

    fn walk(x: f32) -> Drive {
        Drive { walk: Vec2::new(x, 0.0), ..default() }
    }

    #[test]
    fn it_falls_and_lands_on_the_floor() {
        let ground = Cells::floor(8, 0);
        let mut b = Body::new(Vec3::new(0.5, 5.0, 0.5), 0.6, 0.9);
        run(&mut b, &ground, Drive::default(), 2.0);
        assert!(b.on_ground && b.pos.y.abs() < 0.01, "{:?}", b.pos);
    }

    #[test]
    fn a_wall_stops_it_a_slab_does_not_and_a_block_takes_a_jump() {
        let mut ground = Cells::floor(8, 0);
        ground.solid.insert(IVec3::new(3, 0, 0));
        let mut b = Body::new(Vec3::new(0.5, 0.0, 0.5), 0.6, 0.9);
        b.on_ground = true;
        run(&mut b, &ground, walk(3.0), 2.0);
        assert!(b.blocked && b.pos.x < 2.71 && b.pos.y < 0.1, "stopped at {:?}", b.pos);
        // Jumping gets it on top.
        let jump = Drive { jump: true, jump_speed: jump_speed(1.2), ..walk(3.0) };
        run(&mut b, &ground, jump, 0.4);
        assert!(b.pos.x > 2.9 || b.pos.y > 0.9, "{:?}", b.pos);

        ground.solid.clear();
        ground.solid.extend(Cells::floor(8, 0).solid);
        ground.half.insert(IVec3::new(3, 0, 0));
        let mut b = Body::new(Vec3::new(0.5, 0.0, 0.5), 0.6, 0.9);
        b.on_ground = true;
        run(&mut b, &ground, walk(3.0), 0.9);
        assert!((b.pos.y - 0.5).abs() < 0.05 && b.pos.x > 2.9, "stepped up: {:?}", b.pos);
    }

    #[test]
    fn a_swimmer_floats_and_others_sink() {
        let mut ground = Cells::floor(4, 0);
        for y in 0..4 {
            ground.water.insert(IVec3::new(0, y, 0));
        }
        let mut b = Body::new(Vec3::new(0.5, 1.0, 0.5), 0.5, 0.5);
        run(&mut b, &ground, Drive { swim: true, ..default() }, 3.0);
        assert!(b.pos.y > 3.0, "floated to {}", b.pos.y);
        run(&mut b, &ground, Drive::default(), 6.0);
        assert!(b.pos.y < 0.3, "sank to {}", b.pos.y);
    }

    #[test]
    fn a_flyer_ignores_gravity_and_a_fall_is_measured() {
        let ground = Cells::floor(4, 0);
        let mut b = Body::new(Vec3::new(0.5, 3.0, 0.5), 0.4, 0.4);
        run(&mut b, &ground, Drive { fly: Some(0.0), ..default() }, 1.0);
        assert!((b.pos.y - 3.0).abs() < 0.01);
        let mut b = Body::new(Vec3::new(0.5, 6.0, 0.5), 0.4, 0.4);
        b.step(&ground, Drive::default(), 0.02);
        assert!(b.fall_peak >= 5.99);
    }

    #[test]
    fn something_it_is_already_inside_does_not_trap_it() {
        let mut ground = Cells::floor(4, 0);
        ground.solid.insert(IVec3::new(0, 0, 0));
        let mut b = Body::new(Vec3::new(0.5, 0.0, 0.5), 0.5, 0.5);
        run(&mut b, &ground, walk(2.0), 1.0);
        assert!(b.pos.x > 1.5, "walked out: {:?}", b.pos);
    }
}
