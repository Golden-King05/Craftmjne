//! Great rivers: a few rivers tens of kilometres long, planned on their own
//! coarse drainage network so that nothing has to trace millions of small
//! cells to know where they run. Only worlds with the great layout have them
//! (`WorldMeta::great_rivers`); older worlds keep the classic one.
//!
//! Three things make them:
//!
//! - **Continents big enough to hold them.** [`Continents`] adds a very
//!   broad swell to the continent field, so land runs for tens of kilometres
//!   with the same coastlines at close range.
//! - **A second [`Network`]** with cells 32 times the size of the ordinary
//!   one, draining that swell to the sea.
//! - **A broad valley** around each one ([`GreatSample::shape`]). The
//!   ordinary drainage network runs over the land that results, so smaller
//!   rivers flow down into the valley and join, ending there.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use crate::delta::{Delta, DeltaKind, DeltaSample, Lie};
use crate::drainage::{Cell, Landscape, Network};
use crate::noise::SimplexNoise;

/// Size of one great-drainage cell, in blocks.
pub const CELL: i32 = 512;
/// How many cells must drain through a point for a great river to run there
/// (about 40 square kilometres).
const THRESHOLD: f32 = 160.0;
/// The catchment at which a great river is at its widest.
const FULL: f32 = 2400.0;
/// Half-width and depth, from where one starts to its widest.
const HALF_WIDTH: (f64, f64) = (7.0, 48.0);
const DEPTH: (f64, f64) = (3.0, 9.0);
/// How far a great river's course wanders off the line between its nodes,
/// and the size of those bends.
const MEANDER: f64 = 115.0;
const MEANDER_SCALE: f64 = 0.0011;
/// Past the water's edge: flat floodplain, then sides rising gently and then
/// faster, merging back into the land by `VALLEY_END`.
const FLOODPLAIN: f64 = 40.0;
const SIDE_SLOPE: f64 = 0.07;
const STEEP_FROM: f64 = 130.0;
const STEEPEN: f64 = 0.0025;
const VALLEY_FADE: f64 = 260.0;
pub const VALLEY_END: f64 = 340.0;
/// Feature size of the broad swell that makes continents, how far it pushes
/// the continent field, and how much of the ordinary field it damps where it
/// is strong (so the interior isn't riddled with seas).
const SWELL_SCALE: f64 = 0.000016;
const SWELL_LIMIT: f64 = 0.55;
const SWELL_LEAN: f64 = 0.33;
const SWELL_DAMPING: f64 = 0.8;
/// How high a great river's surface stands above the sea far inland.
const RISE: f64 = 16.0;

/// The continent field: where land and sea are.
pub struct Continents {
    local: SimplexNoise,
    local_scale: f64,
    swell: Option<(SimplexNoise, f64)>,
}

impl Continents {
    pub fn new(seed: u32, local_scale: f64, great: bool) -> Self {
        let local = SimplexNoise::new(seed ^ 0x27d4_eb2f);
        let swell = great.then(|| {
            let noise = SimplexNoise::new(seed ^ 0x6a09_e667);
            let at_origin = noise.fbm2(0.0, 0.0, 2);
            (noise, at_origin)
        });
        Self { local, local_scale, swell }
    }

    /// The broad swell at `(x, z)`: positive on the great landmasses. Leans
    /// positive around the origin, so a new world starts well inland.
    fn swell(&self, x: f64, z: f64) -> f64 {
        self.swell.as_ref().map_or(0.0, |(noise, at_origin)| {
            ((noise.fbm2(x * SWELL_SCALE, z * SWELL_SCALE, 2) - at_origin) * 1.3 + SWELL_LEAN).clamp(-SWELL_LIMIT, SWELL_LIMIT)
        })
    }

    pub fn value(&self, x: f64, z: f64) -> f64 {
        let local = self.local.fbm2(x * self.local_scale, z * self.local_scale, 3).clamp(-1.0, 1.0);
        let swell = self.swell(x, z);
        (local * (1.0 - SWELL_DAMPING * swell.abs() / SWELL_LIMIT) + swell).clamp(-1.0, 1.0)
    }
}

/// What great rivers flow over: the continents' broad shape only, so their
/// courses don't depend on any hill or mountain.
struct GreatLand {
    continents: Arc<Continents>,
    wander: SimplexNoise,
    coast: f64,
    sea_level: f64,
}

impl Landscape for GreatLand {
    fn routing_height(&self, x: f64, z: f64) -> f64 {
        self.continents.swell(x, z) * 900.0 + self.continents.value(x, z) * 60.0 + self.wander.fbm2(x * 0.0003, z * 0.0003, 2) * 25.0
    }

    fn ground_height(&self, x: f64, z: f64) -> f64 {
        let inland = ((self.continents.value(x, z) - self.coast) / 0.6).clamp(0.0, 1.0);
        self.sea_level + 1.0 + RISE * inland
    }

    fn is_sea(&self, x: f64, z: f64) -> bool {
        self.continents.value(x, z) < self.coast - 0.02
    }

    fn incision(&self, _x: f64, _z: f64) -> f64 {
        0.0
    }

    fn base_level(&self) -> f64 {
        self.sea_level
    }

    fn least_fall(&self) -> f64 {
        0.05
    }

    fn steepest_fall(&self, _x: f64, _z: f64) -> f64 {
        0.8
    }
}

#[derive(Clone, Copy)]
struct Node {
    pos: (f64, f64),
    water: f64,
    half_width: f64,
    depth: f64,
}

#[derive(Clone, Copy)]
struct Segment {
    a: Node,
    b: Node,
}

/// The nearest great river to one column.
#[derive(Clone, Copy, Debug)]
pub struct GreatSample {
    /// From the river's centreline.
    pub distance: f64,
    pub water: f64,
    pub half_width: f64,
    pub depth: f64,
}

impl GreatSample {
    /// Land of height `ground` as this river leaves it: cut down to its
    /// valley, and banked up where it would otherwise lie below the water.
    /// `broad` and `fine` are terrain noise (about -1..=1) at two scales:
    /// they make the floodplain wider here and narrower there, and keep the
    /// valley's sides as lumpy as any other land.
    pub fn shape(&self, ground: f64, broad: f64, fine: f64) -> f64 {
        let out = (self.distance - self.half_width).max(0.0);
        let level = self.water.floor();
        let side = (out - FLOODPLAIN * (1.0 + 1.3 * broad).max(0.2)).max(0.0);
        let steep = (out - STEEP_FROM * (1.0 + 0.5 * broad)).max(0.0);
        // Flat by the water, rougher further out.
        let rough = (side / 60.0).min(1.0) * (fine * 5.0 + broad * 4.0);
        let roof = (level + 2.0 + side * SIDE_SLOPE + steep * steep * STEEPEN + rough).max(level + 1.0);
        let bank = level + 1.0 - (out - 24.0).max(0.0) * 0.25;
        let shaped = ground.min(roof).max(bank);
        // Fade back into the land, so the valley has no edge.
        let fade = ((out - VALLEY_FADE) / (VALLEY_END - VALLEY_FADE)).clamp(0.0, 1.0);
        shaped + (ground - shaped) * fade * fade * (3.0 - 2.0 * fade)
    }

    /// In the water.
    pub fn wet(&self) -> bool {
        self.distance <= self.half_width
    }
}

/// How many nodes up from the sea a great river lies at sea level.
const MOUTH_NODES: i32 = 5;
/// How far (in cells) from a square a river mouth's delta can still reach it.
const DELTA_SEARCH: i32 = 7;

/// The height of the ground at a column before any delta, which only the
/// terrain generator knows.
pub type Ground<'a> = &'a dyn Fn(i32, i32) -> f64;

pub struct GreatRivers {
    seed: u32,
    /// The delta at each river mouth (or `None` where there's no room).
    deltas: RwLock<HashMap<Cell, Option<Arc<Delta>>>>,
    /// The deltas that can reach each `CELL`-sized square.
    deltas_near: RwLock<HashMap<(i32, i32), Arc<Vec<Arc<Delta>>>>>,
    network: Network,
    land: GreatLand,
    meander: SimplexNoise,
    /// The segments that can reach each `CELL`-sized square, found once.
    near: RwLock<HashMap<(i32, i32), Arc<Vec<Segment>>>>,
}

impl GreatRivers {
    pub fn new(seed: u32, continents: Arc<Continents>, coast: f64, sea_level: f64) -> Self {
        Self {
            seed,
            deltas: RwLock::new(HashMap::new()),
            deltas_near: RwLock::new(HashMap::new()),
            network: Network::sized(seed ^ 0xbb67_ae85, CELL),
            land: GreatLand { continents, wander: SimplexNoise::new(seed ^ 0x3c6e_f372 ^ 0x55), coast, sea_level },
            meander: SimplexNoise::new(seed ^ 0xa54f_f53a),
            near: RwLock::new(HashMap::new()),
        }
    }

    fn is_river(&self, cell: Cell) -> bool {
        !self.land.is_sea_node(&self.network, cell) && self.network.accumulation(&self.land, cell) > THRESHOLD
    }

    /// A node of a great river: pulled toward its neighbours along the
    /// course, so it curves instead of turning at each cell.
    fn node(&self, cell: Cell) -> Node {
        let net = &self.network;
        let here = net.node_pos(cell);
        let down = net.downstream(&self.land, cell);
        let up = net
            .donors(&self.land, cell)
            .map(|d| (net.accumulation(&self.land, d), d))
            .filter(|&(a, _)| a > THRESHOLD)
            .max_by(|a, b| a.0.total_cmp(&b.0));
        let pos = match (down, up) {
            (Some(d), Some((_, u))) => {
                let (d, u) = (net.node_pos(d), net.node_pos(u));
                (0.5 * here.0 + 0.25 * (d.0 + u.0), 0.5 * here.1 + 0.25 * (d.1 + u.1))
            }
            _ => here,
        };
        let accumulation = net.accumulation(&self.land, cell);
        let size = (((accumulation / THRESHOLD).ln() / (FULL / THRESHOLD).ln()) as f64).clamp(0.0, 1.0);
        Node {
            pos,
            // The last stretch lies at sea level, ready to fan into a delta.
            water: if self.near_mouth(cell) {
                self.land.sea_level
            } else {
                (net.water_level(&self.land, cell, THRESHOLD) as f64).max(self.land.sea_level)
            },
            half_width: HALF_WIDTH.0 + (HALF_WIDTH.1 - HALF_WIDTH.0) * size,
            depth: DEPTH.0 + (DEPTH.1 - DEPTH.0) * size,
        }
    }

    fn near_mouth(&self, cell: Cell) -> bool {
        let mut at = cell;
        // Far enough up for an inland delta's apex to be on the level.
        for _ in 0..MOUTH_NODES {
            match self.network.downstream(&self.land, at) {
                Some(next) => at = next,
                None => break,
            }
        }
        self.land.is_sea_node(&self.network, at)
    }

    /// The meander: where the river is looked for, from column `(x, z)`.
    fn warp(&self, x: f64, z: f64) -> (f64, f64) {
        let (sx, sz) = (x * MEANDER_SCALE, z * MEANDER_SCALE);
        (x + MEANDER * self.meander.fbm2(sx, sz, 4), z + MEANDER * self.meander.fbm2(sx + 31.4, sz - 27.1, 4))
    }

    /// Roughly the column that looks at point `p`: the warp undone.
    fn unwarp(&self, p: (f64, f64)) -> (f64, f64) {
        let mut x = p;
        for _ in 0..6 {
            let w = self.warp(x.0, x.1);
            x = (x.0 + p.0 - w.0, x.1 + p.1 - w.1);
        }
        x
    }

    /// The delta of the river whose last node on land is `cell`.
    fn delta_at(&self, cell: Cell, ground: Ground) -> Option<Arc<Delta>> {
        if let Some(known) = self.deltas.read().unwrap().get(&cell) {
            return known.clone();
        }
        let made = self.make_delta(cell, ground).map(Arc::new);
        self.deltas.write().unwrap().entry(cell).or_insert(made).clone()
    }

    fn make_delta(&self, cell: Cell, ground: Ground) -> Option<Delta> {
        if !self.is_river(cell) {
            return None;
        }
        let mouth = self.network.downstream(&self.land, cell)?;
        if !self.land.is_sea_node(&self.network, mouth) {
            return None;
        }
        let sea = |p: (f64, f64)| {
            let c = self.unwarp(p);
            self.land.continents.value(c.0, c.1) < self.land.coast
        };
        let (a, b) = (self.node(cell), self.node(mouth));
        // Where the river crosses the shore.
        let steps = 48;
        let coast = (0..=steps).map(|i| {
            let t = i as f64 / steps as f64;
            (a.pos.0 + (b.pos.0 - a.pos.0) * t, a.pos.1 + (b.pos.1 - a.pos.1) * t)
        });
        let coast = coast.clone().find(|&p| sea(p)).unwrap_or(b.pos);
        let pick = crate::noise::hash2(cell.0, cell.1, self.seed ^ 0xde17a);
        let kind = [DeltaKind::Fan, DeltaKind::BirdsFoot, DeltaKind::Braided][((pick * 3.0) as usize).min(2)];
        let scale = (a.half_width / 28.0).clamp(0.75, 1.25);
        // Walk back up the river from the shore to where it starts to split:
        // far enough for an inland delta to lie on the land, hardly at all
        // for one that builds out to sea.
        let back = if kind.inland() { Delta::radius_of(kind) * scale * 0.85 } else { 350.0 * scale };
        let (mut at, mut left, mut upstream) = (coast, back, cell);
        let mut point = a.pos;
        loop {
            let length = ((at.0 - point.0).powi(2) + (at.1 - point.1).powi(2)).sqrt();
            if length >= left {
                let t = left / length.max(1e-9);
                at = (at.0 + (point.0 - at.0) * t, at.1 + (point.1 - at.1) * t);
                break;
            }
            left -= length;
            at = point;
            let net = &self.network;
            let next = net
                .donors(&self.land, upstream)
                .filter(|&d| self.is_river(d))
                .max_by(|&x, &y| net.accumulation(&self.land, x).total_cmp(&net.accumulation(&self.land, y)));
            let Some(next) = next else { break };
            upstream = next;
            point = self.node(next).pos;
        }
        let (dx, dz) = (coast.0 - at.0, coast.1 - at.1);
        let length = (dx * dx + dz * dz).sqrt();
        if length < 100.0 {
            return None;
        }
        let dir = (dx / length, dz / length);
        // There has to be open water to build into.
        let beyond: &[f64] = if kind.inland() { &[300.0] } else { &[500.0, 900.0] };
        let open = beyond.iter().all(|&d| sea((coast.0 + dir.0 * d, coast.1 + dir.1 * d)));
        // `high` asks about columns; a delta is laid out in warped space.
        let most = self.land.sea_level + crate::terrain::delta_limits(kind).1;
        let high = |p: (f64, f64)| {
            let c = self.unwarp(p);
            ground(c.0 as i32, c.1 as i32) > most
        };
        let sea_floor = |p: (f64, f64)| {
            let c = self.unwarp(p);
            // The ocean itself, not a low pocket among the hills.
            self.land.continents.value(c.0, c.1) < self.land.coast && ground(c.0 as i32, c.1 as i32) < self.land.sea_level - 0.5
        };
        let lie = Lie { high: &high, sea: &sea_floor };
        // With no way through to the water, there's no delta.
        open.then(|| Delta::new(kind, at, dir, a.half_width, a.depth, scale, (pick.to_bits()) ^ self.seed, &lie)).filter(Delta::flows_out)
    }

    fn deltas_near(&self, square: (i32, i32), ground: Ground) -> Arc<Vec<Arc<Delta>>> {
        if let Some(known) = self.deltas_near.read().unwrap().get(&square) {
            return known.clone();
        }
        let mut found = Vec::new();
        for dz in -DELTA_SEARCH..=DELTA_SEARCH {
            for dx in -DELTA_SEARCH..=DELTA_SEARCH {
                if let Some(delta) = self.delta_at((square.0 + dx, square.1 + dz), ground) {
                    // Only those that reach into this square.
                    let (cx, cz) = ((square.0 as f64 + 0.5) * CELL as f64, (square.1 as f64 + 0.5) * CELL as f64);
                    let d = ((delta.apex.0 - cx).powi(2) + (delta.apex.1 - cz).powi(2)).sqrt();
                    if d <= delta.reach() + CELL as f64 {
                        found.push(delta);
                    }
                }
            }
        }
        self.deltas_near.write().unwrap().entry(square).or_insert_with(|| Arc::new(found)).clone()
    }

    /// What a delta makes of column `(x, z)`, if one reaches it. Channels win
    /// over land, and land over the ground around it, where two overlap.
    pub fn delta_sample(&self, x: i32, z: i32, ground: Ground) -> Option<(DeltaSample, DeltaKind)> {
        let near = self.deltas_near((x.div_euclid(CELL), z.div_euclid(CELL)), ground);
        if near.is_empty() {
            return None;
        }
        let (px, pz) = self.warp(x as f64 + 0.5, z as f64 + 0.5);
        let rank = |(s, _): &(DeltaSample, DeltaKind)| match *s {
            DeltaSample::Channel { .. } => 0.0,
            DeltaSample::Land { .. } => 1.0,
            DeltaSample::Apron { out } => 2.0 + out,
        };
        near.iter().filter_map(|d| d.sample(px, pz).map(|s| (s, d.kind))).min_by(|a, b| rank(a).total_cmp(&rank(b)))
    }

    /// A point of the nearest inland (or outland) delta to `(x, z)`, looking
    /// out to about 40 km.
    pub fn nearest_delta(&self, x: i32, z: i32, inland: bool, ground: Ground) -> Option<(i32, i32)> {
        let home = (x.div_euclid(CELL), z.div_euclid(CELL));
        for ring in 0..80i32 {
            let found = (-ring..=ring)
                .flat_map(|i| [(i, -ring), (i, ring), (-ring, i), (ring, i)])
                .filter_map(|(dx, dz)| self.delta_at((home.0 + dx, home.1 + dz), ground))
                .filter(|d| d.kind.inland() == inland)
                .map(|d| {
                    // A third of the way out, where it has split.
                    let p = (d.apex.0 + d.dir.0 * d.radius * 0.3, d.apex.1 + d.dir.1 * d.radius * 0.3);
                    let c = self.unwarp(p);
                    (c.0 as i32, c.1 as i32)
                })
                .min_by_key(|&(a, b)| (a - x).pow(2) as i64 + (b - z).pow(2) as i64);
            if found.is_some() {
                return found;
            }
        }
        None
    }

    /// Every delta with its mouth within `cells` of the middle of the world,
    /// with a column near its apex and one out where it has split.
    #[cfg(test)]
    pub(crate) fn deltas_within(&self, cells: i32, ground: Ground) -> Vec<(DeltaKind, (i32, i32), (i32, i32), Vec<(i32, i32)>)> {
        let mut out = Vec::new();
        for cz in -cells..cells {
            for cx in -cells..cells {
                if let Some(d) = self.delta_at((cx, cz), ground) {
                    let column = |p: (f64, f64)| {
                        let c = self.unwarp(p);
                        (c.0.floor() as i32, c.1.floor() as i32)
                    };
                    let at = |along: f64| column((d.apex.0 + d.dir.0 * along, d.apex.1 + d.dir.1 * along));
                    let middles = d.midlines(16.0).into_iter().map(column).collect();
                    out.push((d.kind, at(60.0), at(d.radius * 0.45), middles));
                }
            }
        }
        out
    }

    fn segments(&self, square: (i32, i32)) -> Arc<Vec<Segment>> {
        if let Some(known) = self.near.read().unwrap().get(&square) {
            return known.clone();
        }
        let mut found = Vec::new();
        for dz in -2..=2 {
            for dx in -2..=2 {
                let cell = (square.0 + dx, square.1 + dz);
                if !self.is_river(cell) {
                    continue;
                }
                let a = self.node(cell);
                let b = self.network.downstream(&self.land, cell).map_or(a, |d| self.node(d));
                found.push(Segment { a, b });
            }
        }
        self.near.write().unwrap().entry(square).or_insert_with(|| Arc::new(found)).clone()
    }

    /// The great river shaping column `(x, z)`, if one is near enough to.
    pub fn sample(&self, x: i32, z: i32) -> Option<GreatSample> {
        let segments = self.segments((x.div_euclid(CELL), z.div_euclid(CELL)));
        if segments.is_empty() {
            return None;
        }
        // Meanders: look for the river a little to one side of the column.
        let (px, pz) = self.warp(x as f64 + 0.5, z as f64 + 0.5);
        let mut best: Option<GreatSample> = None;
        for &Segment { a, b } in segments.iter() {
            let ((ax, az), (bx, bz)) = (a.pos, b.pos);
            let (dx, dz) = (bx - ax, bz - az);
            let len2 = (dx * dx + dz * dz).max(1e-9);
            let t = (((px - ax) * dx + (pz - az) * dz) / len2).clamp(0.0, 1.0);
            let distance = ((px - ax - dx * t).powi(2) + (pz - az - dz * t).powi(2)).sqrt();
            let mix = |a: f64, b: f64| a + (b - a) * t;
            let half_width = mix(a.half_width, b.half_width);
            // By distance from the water, so a wide river isn't lost to a
            // narrow one that joins it.
            if distance - half_width <= VALLEY_END && best.is_none_or(|s| distance - half_width < s.distance - s.half_width) {
                best = Some(GreatSample { distance, water: mix(a.water, b.water), half_width, depth: mix(a.depth, b.depth) });
            }
        }
        best
    }

    /// The nearest point of a great river to `(x, z)`, looking out to about
    /// 40 km: the node itself, which the river passes close by.
    pub fn nearest(&self, x: i32, z: i32) -> Option<(i32, i32)> {
        let home = (x.div_euclid(CELL), z.div_euclid(CELL));
        for ring in 0..80i32 {
            let found = (-ring..=ring)
                .flat_map(|i| [(i, -ring), (i, ring), (-ring, i), (ring, i)])
                .map(|(dx, dz)| (home.0 + dx, home.1 + dz))
                .filter(|&c| self.is_river(c))
                .map(|c| self.node(c).pos)
                .min_by(|a, b| {
                    let d = |p: &(f64, f64)| (p.0 - x as f64).powi(2) + (p.1 - z as f64).powi(2);
                    d(a).total_cmp(&d(b))
                });
            if let Some(p) = found {
                return Some((p.0 as i32, p.1 as i32));
            }
        }
        None
    }

    /// The length, in blocks, of the great river through the node at
    /// `cell`: from its furthest source down to where it ends.
    #[cfg(test)]
    fn length_through(&self, cell: Cell) -> f64 {
        let net = &self.network;
        let (mut at, mut mouthward) = (cell, 0.0);
        while let Some(next) = net.downstream(&self.land, at) {
            let (a, b) = (net.node_pos(at), net.node_pos(next));
            mouthward += ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
            at = next;
        }
        // Upstream, following the longest branch.
        let (mut up, mut at) = (0.0, cell);
        while let Some(prev) = net
            .donors(&self.land, at)
            .filter(|&d| self.is_river(d))
            .max_by(|&a, &b| net.length(&self.land, a).total_cmp(&net.length(&self.land, b)))
        {
            let (a, b) = (net.node_pos(at), net.node_pos(prev));
            up += ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt();
            at = prev;
        }
        up + mouthward
    }
}

impl GreatLand {
    fn is_sea_node(&self, network: &Network, cell: Cell) -> bool {
        let (x, z) = network.node_pos(cell);
        self.is_sea(x, z)
    }
}

#[cfg(test)]
mod probe {
    use super::*;
    #[test]
    #[ignore]
    fn probe() {
        for seed in [7u32, 1234, 99] {
            let continents = Arc::new(Continents::new(seed, 0.0002, true));
            let g = GreatRivers::new(seed, continents, -0.02, 26.0);
            let t = std::time::Instant::now();
            let mut lengths = Vec::new();
            let mut cells = 0;
            for cz in (-100..100).step_by(3) {
                for cx in (-100..100).step_by(3) {
                    if g.is_river((cx, cz)) {
                        cells += 1;
                        lengths.push(g.length_through((cx, cz)) / 1000.0);
                    }
                }
            }
            lengths.sort_by(f64::total_cmp);
            let q = |p: usize| lengths.get(lengths.len() * p / 100).copied().unwrap_or(0.0);
            println!("seed {seed}: {cells} river cells in 100x100 km; length p50 {:.0} p90 {:.0} max {:.0} km; origin land {:.2}; {:?}", q(50), q(90), lengths.last().unwrap_or(&0.0), g.land.continents.value(0.0, 0.0), t.elapsed());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::BlockRegistry;
    use crate::config::SEA_LEVEL;
    use crate::terrain::TerrainGenerator;

    fn rivers(seed: u32) -> GreatRivers {
        GreatRivers::new(seed, Arc::new(Continents::new(seed, 0.0002, true)), -0.02, SEA_LEVEL as f64)
    }

    fn some_river_cells(g: &GreatRivers) -> Vec<Cell> {
        (-60..60).step_by(3).flat_map(|z| (-60..60).step_by(3).map(move |x| (x, z))).filter(|&c| g.is_river(c)).collect()
    }

    /// Tens of kilometres long, downhill all the way, and always to the sea.
    #[test]
    fn great_rivers_run_tens_of_kilometres_down_to_the_sea() {
        for seed in [7u32, 1234, 99] {
            let g = rivers(seed);
            let cells = some_river_cells(&g);
            assert!(cells.len() > 10, "seed {seed}: only {} great river cells", cells.len());
            let mut longest = 0.0f64;
            for &cell in &cells {
                longest = longest.max(g.length_through(cell));
                let mut at = cell;
                let mut level = f32::INFINITY;
                while let Some(next) = g.network.downstream(&g.land, at) {
                    let here = g.network.water_level(&g.land, at, THRESHOLD);
                    assert!(here <= level, "seed {seed}: the river climbs at {at:?}");
                    level = here;
                    at = next;
                }
                assert!(g.land.is_sea_node(&g.network, at), "seed {seed}: the river through {cell:?} ends at {at:?}, on land");
            }
            assert!(longest > 30_000.0, "seed {seed}: the longest is only {longest:.0} blocks");
        }
    }

    /// Smaller rivers may end in a great one, and the water there is held in.
    #[test]
    fn small_rivers_join_great_ones_and_the_water_stays_in() {
        let reg = BlockRegistry::with_defaults();
        let gen = TerrainGenerator::new(7, &reg).with_great_rivers();
        // Far enough upstream of its mouth that the river stands above sea level.
        let (x0, z0) = (1000, 1800);
        let size = 1024;
        let columns = gen.map_columns(x0, z0, size);
        let at = |x: i32, z: i32| columns[(z * size + x) as usize];
        let (mut great_water, mut joins) = (0, 0);
        for z in 1..size - 1 {
            for x in 1..size - 1 {
                let col = at(x, z);
                let Some(top) = col.water_top else { continue };
                let great = gen.great_sample(x0 + x, z0 + z);
                if great.is_some_and(|g| g.wet()) {
                    great_water += 1;
                }
                if top == SEA_LEVEL {
                    continue;
                }
                for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    let n = at(x + dx, z + dz);
                    assert!(n.water_top.is_some() || n.height >= top, "water at ({}, {}) stands beside open air", x0 + x, z0 + z);
                    // A small river's water right against a great river's.
                    let outside = gen.great_sample(x0 + x + dx, z0 + z + dz);
                    if col.in_river && n.in_river && great.is_some_and(|g| g.wet()) && outside.is_some_and(|g| !g.wet()) {
                        joins += 1;
                    }
                }
            }
        }
        assert!(great_water > 15_000, "only {great_water} columns of great river");
        assert!(joins >= 4, "no smaller river joins it ({joins})");
    }

    /// A new world starts the player on dry land by the origin
    /// (`player::try_spawn` looks 24 blocks around `(8, 8)`).
    #[test]
    fn a_new_great_world_has_dry_land_to_start_on() {
        let reg = BlockRegistry::with_defaults();
        let wet: Vec<u32> = (0..60)
            .filter(|&seed| {
                let gen = TerrainGenerator::new(seed, &reg).with_great_rivers();
                !(-16..=32).step_by(4).any(|z| {
                    (-16..=32).step_by(4).any(|x| {
                        let col = gen.column_profile(x, z);
                        col.height > SEA_LEVEL && col.water_top.is_none()
                    })
                })
            })
            .collect();
        assert!(wet.is_empty(), "no dry start for seeds {wet:?}");
    }

    #[test]
    fn worlds_without_great_rivers_keep_the_land_they_had() {
        let classic = Continents::new(7, 0.0002, false);
        let noise = SimplexNoise::new(7 ^ 0x27d4_eb2f);
        for i in -50..50 {
            let (x, z) = (i as f64 * 733.0, i as f64 * -421.0);
            let was = (noise.fbm2(x * 0.0002, z * 0.0002, 3) as f32).clamp(-1.0, 1.0);
            assert_eq!(classic.value(x, z) as f32, was);
        }
        assert!(TerrainGenerator::new(7, &BlockRegistry::with_defaults()).great_sample(0, 0).is_none());
    }
}
