//! **Caves.** What the ground is hollowed out into, as a pure function of the seed and a
//! position, so chunks agree with each other whichever is made first.
//!
//! - **Caverns**: big open rooms, more of them the deeper you go, some with pillars.
//! - **Tunnels**: winding ways that join them.
//! - **Crawlways**: tight side passages, only in some regions.
//! - **Ravines**: long narrow cracks open to the sky, narrowing as they go down.
//! - **Mouths**: in some places the tunnels climb right out to the surface.
//! - **Flooded regions**: caves at [`FLOOD_LEVEL`] and below are full of water there.
//!
//! **Water stays put.** A column is never carved to within a few blocks of the bed of its own
//! water or a neighbour's ([`Limits`]), and a flooded region is walled off from a dry one by
//! rock, so no generated cave ever opens onto water from the side.
//!
//! The 3D noises are read on a lattice of [`STEP`] blocks and blended between, which is many
//! times cheaper than reading every cell.

use crate::noise::SimplexNoise;

/// Lattice spacing of the 3D noises, in blocks.
pub const STEP: i32 = 4;
/// Nothing is carved below this.
pub const FLOOR: i32 = 5;
/// In flooded regions, caves at this height and below hold water.
pub const FLOOD_LEVEL: i32 = 11;
/// Rock kept between a cave and the surface, except at mouths and ravines.
const ROOF: i32 = 6;
/// Rock is slate below about this height.
pub const SLATE_LEVEL: i32 = 15;

/// What kind of cave a place is, which decides what grows and hangs there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CaveBiome {
    Bare,
    /// Pale rock, stalactites and stalagmites.
    Dripstone,
    /// Moss underfoot, vines overhead.
    Mossy,
    /// Mushrooms, some of them glowing.
    Fungal,
    /// Deep down: clusters of glowing crystal.
    Crystal,
}

/// What a cell becomes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Carve {
    Rock,
    Air,
    Water,
}

/// What the terrain over a column allows the caves under it.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// The column's ground height.
    pub surface: i32,
    /// Highest cell that may be carved: `surface` unless water or a beach is near.
    pub top: i32,
}

/// The noise values at one point: two for tunnels, two for crawlways, one for caverns.
type Sample = [f32; 5];

pub struct Caves {
    tube_a: SimplexNoise,
    tube_b: SimplexNoise,
    crawl_a: SimplexNoise,
    crawl_b: SimplexNoise,
    cavern: SimplexNoise,
    detail: SimplexNoise,
    ravine: SimplexNoise,
    ravine_where: SimplexNoise,
    mouth: SimplexNoise,
    flood: SimplexNoise,
    biome_a: SimplexNoise,
    biome_b: SimplexNoise,
}

/// The lattice samples over one chunk, so its cells don't each ask for eight.
pub struct Field {
    x0: i32,
    z0: i32,
    points: Vec<Sample>,
    levels: usize,
}

const SIDE: usize = (16 / STEP) as usize + 1;

fn lerp(a: &Sample, b: &Sample, t: f32) -> Sample {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

fn blend(c: [&Sample; 8], fx: f32, fy: f32, fz: f32) -> Sample {
    let x = [lerp(c[0], c[1], fx), lerp(c[2], c[3], fx), lerp(c[4], c[5], fx), lerp(c[6], c[7], fx)];
    lerp(&lerp(&x[0], &x[1], fy), &lerp(&x[2], &x[3], fy), fz)
}

impl Caves {
    pub fn new(seed: u32) -> Self {
        let n = |salt: u32| SimplexNoise::new(seed ^ salt);
        Self {
            tube_a: n(0x85eb_ca6b),
            tube_b: n(0xc2b2_ae35),
            crawl_a: n(0x2545_f491),
            crawl_b: n(0x9e37_79b9),
            cavern: n(0x7f4a_7c15),
            detail: n(0x1ce4_e5b9),
            ravine: n(0x4cf5_ad43),
            ravine_where: n(0xfb9e_38d1),
            mouth: n(0x6c8e_9cf5),
            flood: n(0xd1b5_4a32),
            biome_a: n(0xa076_1d65),
            biome_b: n(0xe703_7ed1),
        }
    }

    fn sample(&self, x: i32, y: i32, z: i32) -> Sample {
        let (x, y, z) = (x as f64, y as f64, z as f64);
        let at = |n: &SimplexNoise, f: f64, fy: f64| n.noise3(x * f, y * fy, z * f) as f32;
        [
            at(&self.tube_a, 0.022, 0.034),
            at(&self.tube_b, 0.022, 0.034),
            at(&self.crawl_a, 0.047, 0.06),
            at(&self.crawl_b, 0.047, 0.06),
            at(&self.cavern, 0.017, 0.031) + 0.3 * at(&self.detail, 0.055, 0.07),
        ]
    }

    /// The samples covering chunk `(cx, cz)` up to height `top`.
    pub fn field(&self, cx: i32, cz: i32, top: i32) -> Field {
        let (x0, z0) = (cx * 16, cz * 16);
        let levels = (top.max(FLOOR) / STEP) as usize + 2;
        let mut points = Vec::with_capacity(SIDE * SIDE * levels);
        for j in 0..levels as i32 {
            for k in 0..SIDE as i32 {
                for i in 0..SIDE as i32 {
                    points.push(self.sample(x0 + i * STEP, j * STEP, z0 + k * STEP));
                }
            }
        }
        Field { x0, z0, points, levels }
    }

    /// The blended samples at a cell: from `field` if it covers it, else read afresh (the
    /// same numbers either way).
    fn at(&self, field: Option<&Field>, x: i32, y: i32, z: i32) -> Sample {
        let (bx, by, bz) = (x.div_euclid(STEP), y.div_euclid(STEP), z.div_euclid(STEP));
        let f = |v: i32| v.rem_euclid(STEP) as f32 / STEP as f32;
        if let Some(field) = field {
            let (i, j, k) = (bx - field.x0 / STEP, by, bz - field.z0 / STEP);
            let inside = (0..SIDE as i32 - 1).contains(&i) && (0..SIDE as i32 - 1).contains(&k) && (0..field.levels as i32 - 1).contains(&j);
            if inside {
                let p = |di: i32, dj: i32, dk: i32| &field.points[(i + di) as usize + SIDE * ((k + dk) as usize + SIDE * (j + dj) as usize)];
                return blend([p(0, 0, 0), p(1, 0, 0), p(0, 1, 0), p(1, 1, 0), p(0, 0, 1), p(1, 0, 1), p(0, 1, 1), p(1, 1, 1)], f(x), f(y), f(z));
            }
        }
        let c: [Sample; 8] = std::array::from_fn(|n| {
            self.sample((bx + (n & 1) as i32) * STEP, (by + (n >> 1 & 1) as i32) * STEP, (bz + (n >> 2 & 1) as i32) * STEP)
        });
        blend([&c[0], &c[1], &c[2], &c[3], &c[4], &c[5], &c[6], &c[7]], f(x), f(y), f(z))
    }

    /// How strongly a column is a cave mouth, `0..=1`.
    fn mouth(&self, x: i32, z: i32) -> f32 {
        let v = self.mouth.noise2(x as f64 * 0.013, z as f64 * 0.013) as f32;
        ((v - 0.45) / 0.25).clamp(0.0, 1.0)
    }

    /// Whether tunnels may break the surface in this column.
    pub fn may_open(&self, x: i32, z: i32) -> bool {
        self.mouth(x, z) > 0.0
    }

    /// The ravine crossing a column, if any: how near its middle (`0` on the line, `1` at the
    /// widest edge) and the height of its bottom.
    pub fn ravine(&self, x: i32, z: i32) -> Option<(f32, i32)> {
        let (fx, fz) = (x as f64, z as f64);
        let region = self.ravine_where.noise2(fx * 0.0028, fz * 0.0028);
        if region < 0.55 {
            return None;
        }
        // Wobble the line, so the walls aren't smooth.
        let wobble = self.detail.noise2(fx * 0.09, fz * 0.09) * 0.006;
        let line = self.ravine.noise2(fx * 0.0065, fz * 0.0065) + wobble;
        // Narrows to nothing towards the edge of its region.
        let half = 0.028 * ((region - 0.55) / 0.15).min(1.0);
        let near = line.abs() / half.max(1e-6);
        let bottom = 14 + (self.ravine.noise2(fx * 0.02 + 40.0, fz * 0.02) * 8.0) as i32;
        (near < 1.0).then_some((near as f32, bottom))
    }

    /// Whether the region around this column has its low caves full of water.
    pub fn flooded(&self, x: i32, z: i32) -> bool {
        self.flood.noise2(x as f64 * 0.0065, z as f64 * 0.0065) > 0.3
    }

    /// Whether the noises alone hollow out this cell.
    fn hollow(&self, field: Option<&Field>, x: i32, y: i32, z: i32, limits: Limits) -> bool {
        if y < FLOOR || y > limits.top {
            return false;
        }
        if let Some((near, bottom)) = self.ravine(x, z) {
            if y >= bottom {
                // V-shaped: full width at the surface, a third of it at the bottom.
                let up = ((y - bottom) as f32 / (limits.surface - bottom).max(1) as f32).clamp(0.0, 1.0);
                if near < 0.3 + 0.7 * up.sqrt() {
                    return true;
                }
            }
        }
        let depth = limits.surface - y;
        let mouth = if depth < ROOF + 6 { self.mouth(x, z) } else { 0.0 };
        if depth < ROOF && mouth <= 0.0 {
            return false;
        }
        let s = self.at(field, x, y, z);
        // Tunnels: where two noises both cross zero, wider where they break out.
        let radius = 0.1 + 0.06 * mouth;
        if s[0] * s[0] + s[1] * s[1] < radius * radius {
            return true;
        }
        if depth < ROOF {
            return false;
        }
        // Crawlways, in the regions the cavern noise is low.
        if s[4] < -0.25 && s[2] * s[2] + s[3] * s[3] < 0.07 * 0.07 {
            return true;
        }
        // Caverns: rarer near the surface.
        let threshold = 0.56 + ((y - 24) as f32 / 90.0).clamp(0.0, 0.3);
        if s[4] > threshold {
            // Pillars left standing in the bigger rooms.
            let pillar = self.detail.noise2(x as f64 * 0.11 + 7.0, z as f64 * 0.11);
            return !(s[4] > threshold + 0.06 && pillar > 0.62);
        }
        false
    }

    /// What this cell becomes. `neighbours_flooded` is whether any of the four columns beside
    /// is in a flooded region.
    pub fn carve(&self, field: Option<&Field>, x: i32, y: i32, z: i32, limits: Limits, flooded: bool, neighbours_flooded: bool) -> Carve {
        // The wall between a flooded region and a dry one.
        if y <= FLOOD_LEVEL && !flooded && neighbours_flooded {
            return Carve::Rock;
        }
        if !self.hollow(field, x, y, z, limits) {
            Carve::Rock
        } else if flooded && y <= FLOOD_LEVEL {
            Carve::Water
        } else {
            Carve::Air
        }
    }

    pub fn biome(&self, x: i32, y: i32, z: i32) -> CaveBiome {
        let (fx, fy, fz) = (x as f64, y as f64, z as f64);
        let a = self.biome_a.noise3(fx * 0.009, fy * 0.02, fz * 0.009);
        let b = self.biome_b.noise3(fx * 0.009, fy * 0.02, fz * 0.009);
        if y < 24 && a > 0.42 {
            CaveBiome::Crystal
        } else if a < -0.3 {
            CaveBiome::Dripstone
        } else if b > 0.3 {
            CaveBiome::Mossy
        } else if b < -0.36 {
            CaveBiome::Fungal
        } else {
            CaveBiome::Bare
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPEN: Limits = Limits { surface: 80, top: 80 };

    #[test]
    fn a_chunks_field_gives_the_same_numbers_as_asking_afresh() {
        let caves = Caves::new(3);
        let field = caves.field(-2, 5, 80);
        for (x, y, z) in [(-32, 5, 80), (-20, 33, 91), (-17, 79, 95), (-25, 62, 83)] {
            let (a, b) = (caves.at(Some(&field), x, y, z), caves.at(None, x, y, z));
            for i in 0..5 {
                assert!((a[i] - b[i]).abs() < 1e-5, "({x},{y},{z}) {a:?} {b:?}");
            }
        }
    }

    #[test]
    fn caves_are_a_fair_share_of_the_underground_and_more_of_it_deeper() {
        for seed in [7, 99] {
            let caves = Caves::new(seed);
            let share = |lo: i32, hi: i32| {
                let (mut open, mut all) = (0, 0);
                for x in (-600..600).step_by(13) {
                    for z in (-600..600).step_by(13) {
                        for y in (lo..hi).step_by(3) {
                            all += 1;
                            open += (caves.carve(None, x, y, z, OPEN, false, false) == Carve::Air) as i32;
                        }
                    }
                }
                open as f32 / all as f32
            };
            let (deep, shallow) = (share(8, 36), share(48, 72));
            println!("seed {seed}: deep {deep:.3}, shallow {shallow:.3}");
            assert!((0.04..0.3).contains(&deep), "deep {deep}");
            assert!((0.01..0.2).contains(&shallow), "shallow {shallow}");
            assert!(deep > shallow);
        }
    }

    #[test]
    fn nothing_is_carved_above_the_limit_or_below_the_floor() {
        let caves = Caves::new(11);
        let held = Limits { surface: 60, top: 30 };
        for x in -80..80 {
            for z in -80..80 {
                for y in [0, FLOOR - 1, 31, 45, 60] {
                    assert_eq!(caves.carve(None, x, y, z, held, true, true), Carve::Rock, "({x},{y},{z})");
                }
            }
        }
    }

    #[test]
    fn flooded_regions_hold_water_low_down_and_are_walled_off() {
        let caves = Caves::new(7);
        let (mut water, mut air_above) = (0, 0);
        for x in (-1500..1500).step_by(5) {
            for z in (-1500..1500).step_by(11) {
                let flooded = caves.flooded(x, z);
                let beside = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| caves.flooded(x + dx, z + dz));
                for y in [6, 10, FLOOD_LEVEL, 20] {
                    match caves.carve(None, x, y, z, OPEN, flooded, beside) {
                        Carve::Water => {
                            assert!(flooded && y <= FLOOD_LEVEL);
                            water += 1;
                        }
                        Carve::Air => {
                            assert!(y > FLOOD_LEVEL || (!flooded && !beside), "air at the waterline of a flooded place");
                            air_above += 1;
                        }
                        Carve::Rock => {}
                    }
                }
            }
        }
        assert!(water > 0 && air_above > 0, "{water} {air_above}");
    }

    #[test]
    fn every_kind_of_cave_and_ravine_turns_up() {
        let caves = Caves::new(7);
        let mut seen = std::collections::HashMap::new();
        for x in (-2000..2000).step_by(23) {
            for z in (-2000..2000).step_by(23) {
                *seen.entry(format!("{:?}", caves.biome(x, 16, z))).or_insert(0) += 1;
            }
        }
        assert_eq!(seen.len(), 5, "{seen:?}");
        let ravines = (-3000..3000)
            .step_by(3)
            .flat_map(|x| (-3000..3000).step_by(3).map(move |z| (x, z)))
            .filter(|&(x, z)| caves.ravine(x, z).is_some())
            .count();
        let share = ravines as f32 / 4_000_000.0;
        println!("ravine columns {share:.4}");
        assert!((0.0003..0.02).contains(&share), "{share}");
    }
}
