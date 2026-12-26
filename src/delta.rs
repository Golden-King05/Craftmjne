//! River deltas, where a great river meets the sea: the river splits into
//! distributaries across new, low, flat land built out into the water.
//!
//! Two families: **inland** deltas lie on the mainland, the river splitting
//! well before it reaches the coast (as in Bangladesh or on the Nile), and
//! **outland** deltas build out into the water (as below New Orleans). Three
//! shapes between them (see [`DeltaKind`]). Everything in a
//! delta stands at sea level: channels are just ground below it, and the land
//! is at or a block above, so no water can leak out of one.
//!
//! A [`Delta`] is worked out once from its apex and direction: the channels
//! as line segments, and the outline of the land. `great.rs` places them;
//! `terrain.rs` shapes the ground from a [`DeltaSample`].

use std::collections::HashMap;

use crate::noise::{hash2, SimplexNoise};

/// The shapes deltas come in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeltaKind {
    /// Like the Nile's: a rounded fan of fertile land with a few branches.
    Fan,
    /// Like the Mississippi's below New Orleans: long fingers of land along
    /// each channel, reaching out into the sea, with marsh between them.
    BirdsFoot,
    /// Like the Ganges in Bangladesh: a very wide, very low maze of braided
    /// channels, mud banks and islands.
    Braided,
}

impl DeltaKind {
    /// Whether it lies on the mainland rather than reaching into the sea.
    pub fn inland(self) -> bool {
        self != DeltaKind::BirdsFoot
    }
}

/// How far outside a delta the land still ramps down to it, and the sea floor
/// still shelves up to it.
pub const APRON: f64 = 300.0;
/// How far from a channel its banks matter (the widest levee).
const BANK_REACH: f64 = 90.0;
/// Size of the squares channel segments are filed under.
const BUCKET: f64 = 128.0;
/// How far a channel keeps from high ground, and how closely that's checked.
const CLEARANCE: f64 = 14.0;
/// Length of one straight stretch of a channel.
const STEP: f64 = 80.0;

/// What a delta does to one column.
#[derive(Clone, Copy, Debug)]
pub enum DeltaSample {
    /// In a distributary: how deep it is here, in blocks.
    Channel { depth: f64 },
    /// Delta land. `bank` is the distance to the nearest channel's edge
    /// (capped), `rim` whether it's at the seaward edge, `soft` whether it's
    /// the wet margin of a creek or pool.
    Land { kind: DeltaKind, bank: f64, rim: bool, soft: bool },
    /// Just outside, `out` blocks from the land's edge.
    Apron { out: f64 },
}

#[derive(Clone, Copy)]
struct Channel {
    a: (f64, f64),
    b: (f64, f64),
    half: f64,
    depth: f64,
    /// The last run out to open water, which no land is built along.
    mouth: bool,
    /// A creek or one of its pools: small, shallow, ragged, and no levee.
    creek: bool,
}

/// How far out from a creek or pool the ground stays soft.
const SOFT: f64 = 5.0;
/// River stretches within this of a creek's start count towards crowding.
const CROWDED: f64 = 70.0;
/// Length of one stretch of a creek.
const CREEK_STEP: f64 = 18.0;

/// What a delta needs to know about the ground it's laid on.
pub struct Lie<'a> {
    /// Too high for a delta: nothing is ever cut through it.
    pub high: &'a dyn Fn((f64, f64)) -> bool,
    /// Under the sea before any delta.
    pub sea: &'a dyn Fn((f64, f64)) -> bool,
}

pub struct Delta {
    pub kind: DeltaKind,
    pub apex: (f64, f64),
    /// Unit vector from the apex out to sea.
    pub dir: (f64, f64),
    pub radius: f64,
    half_angle: f64,
    channels: Vec<Channel>,
    buckets: HashMap<(i32, i32), Vec<u16>>,
    /// Wobbles the outline so no edge is a clean arc.
    wobble: SimplexNoise,
}

/// A branch still to be grown.
struct Branch {
    at: (f64, f64),
    /// Angle from the delta's direction.
    heading: f64,
    half: f64,
    depth: f64,
    splits: u32,
    split_after: f64,
    /// Which way it last turned to get round something (1 or -1), held so
    /// it doesn't dither in front of it.
    side: f64,
}

struct Rng {
    seed: u32,
    n: i32,
}

impl Rng {
    /// 0..1.
    fn next(&mut self) -> f64 {
        self.n += 1;
        hash2(self.n, 0x5e1, self.seed) as f64
    }
}

fn segment_distance((px, pz): (f64, f64), (ax, az): (f64, f64), (bx, bz): (f64, f64)) -> f64 {
    let (dx, dz) = (bx - ax, bz - az);
    let t = (((px - ax) * dx + (pz - az) * dz) / (dx * dx + dz * dz).max(1e-9)).clamp(0.0, 1.0);
    ((px - ax - dx * t).powi(2) + (pz - az - dz * t).powi(2)).sqrt()
}

/// Whether a channel `half` wide from `a` to `b` touches no high ground,
/// with a margin either side.
fn clear(lie: &Lie, a: (f64, f64), b: (f64, f64), half: f64) -> bool {
    let (dx, dz) = (b.0 - a.0, b.1 - a.1);
    let length = (dx * dx + dz * dz).sqrt().max(1e-9);
    let (sx, sz) = (-dz / length, dx / length);
    let wide = half + CLEARANCE;
    let n = (length / CLEARANCE).ceil() as i32;
    (1..=n).all(|i| {
        let t = i as f64 / n as f64;
        [-1.0, -0.5, 0.0, 0.5, 1.0].iter().all(|&s| !(lie.high)((a.0 + dx * t + sx * wide * s, a.1 + dz * t + sz * wide * s)))
    })
}

impl Delta {
    /// A delta from `apex` toward `dir`, fed by a river `half` blocks from
    /// its middle to its bank and `depth` deep. `scale` sizes the whole thing
    /// (1.0 is about three kilometres across).
    #[allow(clippy::too_many_arguments)]
    pub fn new(kind: DeltaKind, apex: (f64, f64), dir: (f64, f64), half: f64, depth: f64, scale: f64, seed: u32, lie: &Lie) -> Self {
        let radius = Self::radius_of(kind);
        let half_angle = match kind {
            DeltaKind::Fan => 0.95,
            DeltaKind::BirdsFoot => 0.85,
            DeltaKind::Braided => 1.05,
        };
        let mut delta = Delta {
            kind,
            apex,
            dir,
            radius: radius * scale,
            half_angle,
            channels: Vec::new(),
            buckets: HashMap::new(),
            wobble: SimplexNoise::new(seed ^ 0x9b05_688c),
        };
        delta.grow(&mut Rng { seed, n: 0 }, half.max(10.0), depth.max(3.0), lie);
        delta.reach_the_sea(lie);
        delta.creeks(&mut Rng { seed: seed ^ 0xc4ee, n: 0 }, lie);
        delta.file();
        delta
    }

    /// How far a delta of this kind runs from its apex, at scale 1.
    pub fn radius_of(kind: DeltaKind) -> f64 {
        match kind {
            DeltaKind::Fan => 1700.0,
            DeltaKind::BirdsFoot => 1900.0,
            DeltaKind::Braided => 2200.0,
        }
    }

    fn point(&self, r: f64, angle: f64) -> (f64, f64) {
        let (sin, cos) = angle.sin_cos();
        let (x, z) = (self.dir.0 * cos - self.dir.1 * sin, self.dir.1 * cos + self.dir.0 * sin);
        (self.apex.0 + x * r, self.apex.1 + z * r)
    }

    /// Distance from the apex and angle from the delta's direction.
    fn polar(&self, (x, z): (f64, f64)) -> (f64, f64) {
        let (vx, vz) = (x - self.apex.0, z - self.apex.1);
        let angle = (self.dir.0 * vz - self.dir.1 * vx).atan2(self.dir.0 * vx + self.dir.1 * vz);
        ((vx * vx + vz * vz).sqrt(), angle)
    }

    fn grow(&mut self, rng: &mut Rng, half: f64, depth: f64, lie: &Lie) {
        let r = self.radius;
        let (splits, first, reach, jitter) = match self.kind {
            DeltaKind::Fan => (2, 0.16, 1.08, 0.16),
            DeltaKind::BirdsFoot => (1, 0.36, 1.12, 0.24),
            DeltaKind::Braided => (4, 0.1, 1.08, 0.34),
        };
        // The river's mouth, rounded off where it meets the first channel.
        self.channels.push(Channel { a: self.apex, b: self.point(STEP, 0.0), half, depth, mouth: false, creek: false });
        let mut todo = vec![Branch { at: self.point(STEP, 0.0), heading: 0.0, half, depth, splits, split_after: first * r, side: 1.0 }];
        while let Some(mut branch) = todo.pop() {
            let mut run = 0.0;
            // No walk can be longer than this, however it wanders.
            for _ in 0..80 {
                let (distance, angle) = self.polar(branch.at);
                if distance >= r * reach || self.channels.len() >= 600 {
                    break;
                }
                if branch.splits > 0 && run >= branch.split_after {
                    branch.splits -= 1;
                    run = 0.0;
                    let fingers = self.kind == DeltaKind::BirdsFoot;
                    let spread = if fingers { 0.55 } else { 0.32 + rng.next() * 0.25 };
                    let narrower = (branch.half * 0.7).max(3.0);
                    let shallower = (branch.depth * 0.85).max(2.0);
                    branch.split_after = r * if fingers { 0.4 } else { 0.16 + rng.next() * 0.14 };
                    let mut child = |turn: f64| Branch { at: branch.at, heading: branch.heading + turn, half: narrower, depth: shallower, ..branch };
                    todo.push(child(spread));
                    if fingers {
                        todo.push(child(0.02));
                    }
                    branch.heading -= spread;
                    branch.half = narrower;
                    branch.depth = shallower;
                }
                branch.heading += (rng.next() - 0.5) * 2.0 * jitter;
                // Turn back before leaving the fan.
                let edge = self.half_angle * 0.82;
                if angle.abs() > edge {
                    branch.heading -= angle.signum() * 0.3;
                }
                branch.heading = branch.heading.clamp(-1.25, 1.25);
                // Bending round high ground is for this stretch only:
                // `heading` is where the branch is bound.
                let Some(heading) = self.way_round(branch.at, branch.heading, branch.side, branch.half, lie) else {
                    // Blocked: back into another channel, or this branch
                    // never was (`reach_the_sea` takes it out).
                    if let Some(join) = self.rejoin(branch.at, branch.half, lie) {
                        self.channels.push(Channel { a: branch.at, b: join, half: branch.half, depth: branch.depth, mouth: false, creek: false });
                    }
                    break;
                };
                if heading != branch.heading {
                    branch.side = (heading - branch.heading).signum();
                }
                let next = self.step(branch.at, heading, STEP);
                self.channels.push(Channel { a: branch.at, b: next, half: branch.half, depth: branch.depth, mouth: false, creek: false });
                branch.at = next;
                run += STEP;
            }
        }
        if self.kind == DeltaKind::Braided {
            // Cross channels joining neighbouring branches into a maze.
            let ends: Vec<((f64, f64), f64)> = self.channels.iter().skip(1).map(|c| (c.b, c.half)).collect();
            for (i, &(a, half)) in ends.iter().enumerate() {
                if rng.next() > 0.16 {
                    continue;
                }
                let near = ends.iter().skip(i + 1).find(|&&(b, _)| {
                    let d = ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
                    (130.0..330.0).contains(&d)
                });
                if let Some(&(b, _)) = near.filter(|&&(b, _)| clear(lie, a, b, (half * 0.5).max(3.0))) {
                    self.channels.push(Channel { a, b, half: (half * 0.5).max(3.0), depth: 2.0, mouth: false, creek: false });
                }
            }
        }
    }

    /// The point `far` from `from` at `heading` off the delta's direction.
    fn step(&self, from: (f64, f64), heading: f64, far: f64) -> (f64, f64) {
        let (sin, cos) = heading.sin_cos();
        (from.0 + (self.dir.0 * cos - self.dir.1 * sin) * far, from.1 + (self.dir.1 * cos + self.dir.0 * sin) * far)
    }

    /// The heading nearest `heading` with low ground ahead, if any.
    fn way_round(&self, from: (f64, f64), heading: f64, side: f64, half: f64, lie: &Lie) -> Option<f64> {
        let open = |h: f64| clear(lie, from, self.step(from, h, STEP), half) && [1.8, 2.6].iter().all(|&k| !(lie.high)(self.step(from, h, STEP * k)));
        [0.0, 0.35, 0.7, 1.05, 1.4, -0.35, -0.7, -1.05, -1.4].iter().map(|&turn| heading + turn * side).find(|&h| h.abs() <= 1.5 && open(h))
    }

    /// A point of another channel, further out, that a blocked one can run
    /// back into over low ground.
    fn rejoin(&self, from: (f64, f64), half: f64, lie: &Lie) -> Option<(f64, f64)> {
        let far = |p: (f64, f64)| ((p.0 - from.0).powi(2) + (p.1 - from.1).powi(2)).sqrt();
        let out = self.polar(from).0;
        let mut near: Vec<(f64, f64)> = self.channels.iter().map(|c| c.b).filter(|&b| (2.5 * STEP..10.0 * STEP).contains(&far(b)) && self.polar(b).0 >= out).collect();
        near.sort_by(|&a, &b| far(a).total_cmp(&far(b)));
        near.into_iter().find(|&b| clear(lie, from, b, half))
    }

    /// For each channel, the ones that carry on from where it ends.
    fn onward(&self) -> Vec<Vec<usize>> {
        let key = |p: (f64, f64)| (p.0.to_bits(), p.1.to_bits());
        let mut from: HashMap<(u64, u64), Vec<usize>> = HashMap::new();
        for (i, c) in self.channels.iter().enumerate() {
            from.entry(key(c.a)).or_default().push(i);
        }
        self.channels.iter().map(|c| if c.mouth { Vec::new() } else { from.get(&key(c.b)).cloned().unwrap_or_default() }).collect()
    }

    /// Which channels can be followed downstream to a mouth.
    fn reaching(&self) -> Vec<bool> {
        let onward = self.onward();
        let mut alive: Vec<bool> = self.channels.iter().map(|c| c.mouth).collect();
        loop {
            let mut changed = false;
            for i in (0..alive.len()).rev() {
                if !alive[i] && onward[i].iter().any(|&j| alive[j]) {
                    alive[i] = true;
                    changed = true;
                }
            }
            if !changed {
                return alive;
            }
        }
    }

    /// No channel stops against land: every end runs on out to open water,
    /// and whatever can't be followed to the sea (two dead branches joined
    /// to each other included) is taken out.
    fn reach_the_sea(&mut self, lie: &Lie) {
        let onward = self.onward();
        let mut mouths = Vec::new();
        for (i, c) in self.channels.iter().enumerate() {
            if !onward[i].is_empty() {
                continue;
            }
            let length = ((c.b.0 - c.a.0).powi(2) + (c.b.1 - c.a.1).powi(2)).sqrt().max(1e-9);
            let (dx, dz) = ((c.b.0 - c.a.0) / length, (c.b.1 - c.a.1) / length);
            let ahead = |k: i32| (c.b.0 + dx * STEP * 0.5 * k as f64, c.b.1 + dz * STEP * 0.5 * k as f64);
            // Open water: sea underneath, past the delta's own land, and
            // still so a little further on.
            let open = |p| (lie.sea)(p) && self.past_land(p) > 30.0;
            let out = (0..=24).take_while(|&k| clear(lie, ahead(k), ahead(k + 1), c.half)).find(|&k| open(ahead(k)) && open(ahead(k + 1)));
            if let Some(k) = out {
                mouths.push(Channel { a: c.b, b: ahead(k + 1), mouth: true, ..*c });
            }
        }
        self.channels.extend(mouths);
        let mut alive = self.reaching().into_iter();
        self.channels.retain(|_| alive.next() == Some(true));
    }

    /// Small creeks breaking out through the banks of the distributaries and
    /// winding off into the wetland, each to a pool: the standing water is
    /// fed by the river, not scattered beside it.
    fn creeks(&mut self, rng: &mut Rng, lie: &Lie) {
        let rivers: Vec<Channel> = self.channels.iter().skip(1).filter(|c| !c.mouth).copied().collect();
        let often = match self.kind {
            DeltaKind::Fan => 0.4,
            DeltaKind::BirdsFoot => 0.9,
            DeltaKind::Braided => 0.85,
        };
        for &c in &rivers {
            let length = ((c.b.0 - c.a.0).powi(2) + (c.b.1 - c.a.1).powi(2)).sqrt().max(1e-9);
            let along = (c.b.1 - c.a.1).atan2(c.b.0 - c.a.0);
            for side in [-1.0, 1.0] {
                if rng.next() > often * (length / STEP).min(1.0) || self.channels.len() > 1800 {
                    continue;
                }
                // From the middle of the channel, so that it's joined to it.
                let t = 0.15 + 0.7 * rng.next();
                let start = (c.a.0 + (c.b.0 - c.a.0) * t, c.a.1 + (c.b.1 - c.a.1) * t);
                // Where channels already crowd together there's no wetland
                // left between them to feed.
                let near = rivers.iter().filter(|o| segment_distance(start, o.a, o.b) < CROWDED).count();
                if near > 4 {
                    continue;
                }
                let heading = along + side * (1.0 + rng.next() * 0.6);
                let steps = 5 + (rng.next() * 10.0) as i32;
                self.creek(rng, lie, start, heading, steps, c.half, true);
            }
        }
    }

    /// One creek from `from`, `clear_of` blocks of it being river already.
    #[allow(clippy::too_many_arguments)]
    fn creek(&mut self, rng: &mut Rng, lie: &Lie, from: (f64, f64), mut heading: f64, steps: i32, clear_of: f64, fork: bool) {
        let mut at = from;
        let mut walked = 0.0;
        for i in 0..steps {
            heading += (rng.next() - 0.5) * 1.3;
            let next = (at.0 + heading.cos() * CREEK_STEP, at.1 + heading.sin() * CREEK_STEP);
            // Not up into high ground, nor off the delta's own land.
            // (A bird's foot's creek may also cut out through its finger.)
            let finger = self.kind == DeltaKind::BirdsFoot && walked < 3.0 * CREEK_STEP;
            if !clear(lie, at, next, 3.0) || (self.past_land(next) > 0.0 && !finger) {
                break;
            }
            self.channels.push(Channel { a: at, b: next, half: 2.2, depth: 2.0, mouth: false, creek: true });
            at = next;
            walked += CREEK_STEP;
            if fork && i == steps / 2 && rng.next() < 0.5 {
                let turn = if rng.next() < 0.5 { 1.2 } else { -1.2 };
                self.creek(rng, lie, at, heading + turn, steps / 2 + 1, 0.0, false);
            }
        }
        // Where it ends, it spreads into a pool of no particular shape.
        if walked > clear_of + 10.0 {
            for _ in 0..3 {
                let spread = 5.0 + rng.next() * 9.0;
                let turn = rng.next() * std::f64::consts::TAU;
                let off = (at.0 + turn.cos() * spread, at.1 + turn.sin() * spread);
                if clear(lie, at, off, 12.0) {
                    self.channels.push(Channel { a: at, b: off, half: 4.0 + rng.next() * 7.0, depth: 2.0, mouth: false, creek: true });
                }
            }
        }
    }

    /// Whether any channel gets to the sea.
    pub fn flows_out(&self) -> bool {
        self.channels.iter().any(|c| c.mouth)
    }

    /// How far `p` is outside the fan of land this delta builds (not counting
    /// the strips a bird's foot lays along its channels).
    fn past_land(&self, p: (f64, f64)) -> f64 {
        let (r, angle) = self.polar(p);
        let n = self.wobble.fbm2(p.0 * 0.004, p.1 * 0.004, 3);
        self.outside(r, angle, n)
    }

    fn outside(&self, r: f64, angle: f64, n: f64) -> f64 {
        let t = (angle / self.half_angle).abs().min(1.0);
        // Where the fan of land ends, in this direction.
        let edge = self.land_edge(t, n);
        // Past its end, or past its sides (which narrow to the river at the
        // apex).
        let beyond = (r - edge).max(0.0);
        let side = ((angle.abs() - self.half_angle - 0.1 * n) * r).max(0.0);
        if r < 140.0 {
            0.0
        } else {
            (beyond * beyond + side * side).sqrt()
        }
    }

    fn land_edge(&self, t: f64, n: f64) -> f64 {
        self.radius
            * match self.kind {
                DeltaKind::Fan => 1.0 - 0.2 * t * t + 0.07 * n,
                DeltaKind::BirdsFoot => 0.46 + 0.12 * n,
                DeltaKind::Braided => 0.97 + 0.16 * n - 0.1 * t * t,
            }
    }

    fn file(&mut self) {
        for (i, c) in self.channels.iter().enumerate() {
            let pad = c.half + BANK_REACH;
            let bucket = |v: f64| (v / BUCKET).floor() as i32;
            for z in bucket(c.a.1.min(c.b.1) - pad)..=bucket(c.a.1.max(c.b.1) + pad) {
                for x in bucket(c.a.0.min(c.b.0) - pad)..=bucket(c.a.0.max(c.b.0) + pad) {
                    self.buckets.entry((x, z)).or_default().push(i as u16);
                }
            }
        }
    }

    /// Points down the middle of every channel, `every` blocks apart.
    #[cfg(test)]
    pub(crate) fn midlines(&self, every: f64) -> Vec<(f64, f64)> {
        let mut out = Vec::new();
        for c in self.channels.iter().filter(|c| !c.creek) {
            let length = ((c.b.0 - c.a.0).powi(2) + (c.b.1 - c.a.1).powi(2)).sqrt();
            let n = (length / every).ceil().max(1.0) as usize;
            out.extend((0..=n).map(|i| {
                let t = i as f64 / n as f64;
                (c.a.0 + (c.b.0 - c.a.0) * t, c.a.1 + (c.b.1 - c.a.1) * t)
            }));
        }
        out
    }

    /// The furthest from the apex this delta changes anything.
    pub fn reach(&self) -> f64 {
        self.radius * 1.25 + APRON
    }

    pub fn sample(&self, x: f64, z: f64) -> Option<DeltaSample> {
        let (r, angle) = self.polar((x, z));
        // Nothing upstream of the apex: the river gets there by itself.
        if r > self.reach() || (x - self.apex.0) * self.dir.0 + (z - self.apex.1) * self.dir.1 < 0.0 {
            return None;
        }
        // Distance past the nearest channel's edge, and that channel's depth
        // at this point.
        let mut bank = BANK_REACH;
        let mut deep: Option<f64> = None;
        let mut soft = false;
        // Ragged edges for the creeks and pools.
        let fray = 1.0 + 0.45 * self.wobble.fbm2(x * 0.07 + 31.0, z * 0.07 - 17.0, 2);
        if let Some(near) = self.buckets.get(&((x / BUCKET).floor() as i32, (z / BUCKET).floor() as i32)) {
            for &i in near {
                let c = self.channels[i as usize];
                let d = segment_distance((x, z), c.a, c.b);
                let mut half = c.half;
                if c.creek {
                    half *= fray;
                    soft |= d <= half + SOFT;
                } else if !c.mouth {
                    bank = bank.min(d - c.half);
                }
                if d <= half {
                    let k = 1.0 - (d / half).powi(2);
                    deep = Some(deep.unwrap_or(0.0).max(1.0 + (c.depth - 1.0) * k));
                }
            }
        }
        let n = self.wobble.fbm2(x * 0.004, z * 0.004, 3);
        let edge = self.land_edge((angle / self.half_angle).abs().min(1.0), n);
        let mut out = self.outside(r, angle, n);
        if self.kind == DeltaKind::BirdsFoot {
            // Each channel carries its own strip of land out past the fan.
            // Wide at the root of a finger, narrowing to its tip.
            let taper = 1.0 - r / (self.radius * 1.2);
            let strip = (bank - (14.0 + 64.0 * taper + 34.0 * n)).max(0.0);
            if r <= self.radius * 1.14 {
                out = out.min(if bank < BANK_REACH { strip } else { out });
            }
        }
        // A channel is a channel wherever it has got to; it never stops and
        // starts again.
        if let Some(depth) = deep {
            return Some(DeltaSample::Channel { depth });
        }
        if out <= 0.0 {
            let rim = r > edge - 45.0 && self.kind != DeltaKind::BirdsFoot;
            return Some(DeltaSample::Land { kind: self.kind, bank: bank.max(0.0), rim, soft });
        }
        (out < APRON).then_some(DeltaSample::Apron { out })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Land and channel columns, sampled every few blocks.
    fn survey(d: &Delta) -> (usize, usize, f64) {
        let (mut land, mut water, mut widest) = (0, 0, 0.0f64);
        let r = d.reach() as i32;
        for z in (-r..r).step_by(12) {
            for x in (-r..r).step_by(12) {
                match d.sample(x as f64, z as f64) {
                    Some(DeltaSample::Land { .. }) => land += 1,
                    Some(DeltaSample::Channel { .. }) => water += 1,
                    _ => continue,
                }
                widest = widest.max((x as f64).abs());
            }
        }
        (land, water, widest)
    }

    /// How far from the apex one can swim without leaving the channels.
    fn swim(d: &Delta) -> f64 {
        let step = 4.0;
        let wet = |(x, z): (i32, i32)| matches!(d.sample(x as f64 * step, z as f64 * step), Some(DeltaSample::Channel { .. }));
        let start = (0, 2);
        assert!(wet(start), "no channel at the apex");
        let (mut seen, mut todo) = (std::collections::HashSet::from([start]), vec![start]);
        let mut furthest = 0.0f64;
        while let Some((x, z)) = todo.pop() {
            furthest = furthest.max(((x * x + z * z) as f64).sqrt() * step);
            for next in [(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)] {
                if wet(next) && seen.insert(next) {
                    todo.push(next);
                }
            }
        }
        furthest
    }

    fn delta(kind: DeltaKind, seed: u32) -> Delta {
        Delta::new(kind, (0.0, 0.0), (0.0, 1.0), 36.0, 7.0, 1.0, seed, &Lie { high: &|_| false, sea: &|_| true })
    }

    #[test]
    fn each_delta_is_miles_across_and_split_into_many_channels() {
        for seed in [1, 2, 3] {
            for kind in [DeltaKind::Fan, DeltaKind::BirdsFoot, DeltaKind::Braided] {
                let (land, water, widest) = survey(&delta(kind, seed));
                assert!(widest * 2.0 > 1600.0, "{kind:?} is only {} across", widest * 2.0);
                assert!(land > 2000, "{kind:?}: {land} land samples");
                assert!(water * 20 > land, "{kind:?}: hardly any channels ({water} to {land})");
            }
        }
    }

    #[test]
    fn channels_bend_round_an_island_and_never_cut_through_high_ground() {
        let wet_on = |d: &Delta, within: &dyn Fn((f64, f64)) -> bool| {
            d.channels.iter().filter(|c| within(c.b)).count()
        };
        for kind in [DeltaKind::Fan, DeltaKind::BirdsFoot, DeltaKind::Braided] {
            // An island in the way of the middle of the delta.
            let island = |p: (f64, f64)| (p.0.powi(2) + (p.1 - 900.0).powi(2)).sqrt() < 220.0;
            let make = |high: &dyn Fn((f64, f64)) -> bool| Delta::new(kind, (0.0, 0.0), (0.0, 1.0), 36.0, 7.0, 1.0, 1, &Lie { high, sea: &|_| true });
            let (straight, round) = (make(&|_| false), make(&island));
            assert!(wet_on(&straight, &island) > 0, "{kind:?}: the island was never in the way");
            assert_eq!(wet_on(&round, &island), 0, "{kind:?}: runs over the island");
            assert!(round.flows_out(), "{kind:?}: nothing got round");
            // A wall right across it: no way round, so no delta at all.
            let wall = |p: (f64, f64)| (700.0..860.0).contains(&p.1);
            let walled = Delta::new(kind, (0.0, 0.0), (0.0, 1.0), 36.0, 7.0, 1.0, 1, &Lie { high: &wall, sea: &|p| p.1 > 1200.0 });
            assert!(!walled.flows_out() && walled.channels.iter().all(|c| !wall(c.b)), "{kind:?}: through the wall");
        }
    }

    #[test]
    fn every_branch_ends_in_the_sea_or_in_another_channel() {
        for seed in [1, 2, 3, 4] {
            for kind in [DeltaKind::Fan, DeltaKind::BirdsFoot, DeltaKind::Braided] {
                // The sea lies beyond a coast, except off one corner, which
                // stays land for good.
                let sea = |p: (f64, f64)| p.1 > 1200.0 && p.0 < 500.0;
                let island = |p: (f64, f64)| (p.0.powi(2) + (p.1 - 900.0).powi(2)).sqrt() < 200.0;
                let d = Delta::new(kind, (0.0, 0.0), (0.0, 1.0), 36.0, 7.0, 1.0, seed, &Lie { high: &island, sea: &sea });
                assert!(d.flows_out(), "{kind:?} {seed}: nothing reaches the sea");
                // (Creeks end in their pools: the rule is the branches'.)
                assert!(d.reaching().iter().zip(&d.channels).all(|(&r, c)| r || c.creek), "{kind:?} {seed}: a branch stops short");
                // Each channel either carries on or is itself the way out.
                assert!(d.onward().iter().zip(&d.channels).all(|(next, c)| c.mouth || c.creek || !next.is_empty()), "{kind:?} {seed}: a dead end");
                for m in d.channels.iter().filter(|c| c.mouth) {
                    assert!(sea(m.b), "{kind:?} {seed}: a mouth at {:?} is on land", m.b);
                    let after = (m.b.0 * 2.0 - m.a.0, m.b.1 * 2.0 - m.a.1);
                    assert!(!matches!(d.sample(m.b.0, m.b.1), Some(DeltaSample::Land { .. })), "{kind:?} {seed}: blocked");
                    let ahead = (m.b.0 + (after.0 - m.b.0) * 0.1, m.b.1 + (after.1 - m.b.1) * 0.1);
                    assert!(sea(ahead) || matches!(d.sample(ahead.0, ahead.1), Some(DeltaSample::Channel { .. })), "{kind:?} {seed}");
                }
            }
        }
    }

    #[test]
    fn creeks_break_out_of_the_river_and_end_in_pools() {
        for seed in [1, 2, 3] {
            for kind in [DeltaKind::Fan, DeltaKind::BirdsFoot, DeltaKind::Braided] {
                let d = delta(kind, seed);
                let creeks: Vec<&Channel> = d.channels.iter().filter(|c| c.creek).collect();
                assert!(creeks.len() > 30, "{kind:?} {seed}: only {} creek stretches", creeks.len());
                assert!(creeks.iter().any(|c| c.half >= 4.0), "{kind:?} {seed}: no pools");
                // Each starts on a river's channel or where another creek got to.
                for c in &creeks {
                    let from_river = d.channels.iter().any(|r| !r.creek && segment_distance(c.a, r.a, r.b) < 1.0);
                    let from_creek = creeks.iter().any(|o| o.b == c.a);
                    assert!(from_river || from_creek, "{kind:?} {seed}: a creek from nowhere at {:?}", c.a);
                }
            }
        }
    }

    #[test]
    fn channels_run_unbroken_from_the_river_out_to_the_sea() {
        for seed in [1, 2, 3, 4] {
            for kind in [DeltaKind::Fan, DeltaKind::BirdsFoot, DeltaKind::Braided] {
                let d = delta(kind, seed);
                assert!(swim(&d) > d.radius * 0.95, "{kind:?} {seed}: water stops {} of {} out", swim(&d), d.radius);
            }
        }
    }

    #[test]
    fn a_braided_delta_is_a_maze_and_a_birds_foot_is_mostly_sea() {
        let channels = |k| delta(k, 1).channels.iter().filter(|c| !c.creek).count();
        assert!(channels(DeltaKind::Braided) > 2 * channels(DeltaKind::Fan), "braided should have far more channel");
        let land = |k| survey(&delta(k, 1)).0;
        assert!(land(DeltaKind::BirdsFoot) * 2 < land(DeltaKind::Fan), "a bird's foot is fingers, not a fan");
    }
}
