//! Wetlands: swamps, marshes and fens. They share one rule - they form where water
//! gathers and can't get away: in closed hollows of the land, and in low pockets beside
//! rivers. Not every hollow is one.
//!
//! - **Swamp**: wooded, with a lot of standing water between the trees.
//! - **Marsh**: open and treeless, shallow water over mud; where cattails grow thickest.
//! - **Fen**: a carpet of peat moss with sedge and only small pools.
//!
//! Hollows are found with the river system's own basin search (`drainage::Network`) run
//! on a fine grid over the untouched terrain.

use std::collections::HashMap;
use std::sync::Mutex;

use crate::drainage::{Cell, Landscape, Network};
use crate::noise::hash2;

/// The grid hollows are searched on: fine enough for small ones.
const GRID: i32 = 4;
/// Which share of suitable hollows become wetlands.
const SHARE: f32 = 0.75;
/// How far below its rim a hollow's floor must be to count at all.
const MIN_DEPTH: f64 = 0.8;
/// The most water-level a wetland sits above its floor: a wetland, not a lake.
const MAX_FILL: f64 = 2.0;
/// Hollows higher than this above the sea are left dry.
const MAX_HEIGHT_ABOVE_SEA: f64 = 70.0;
/// Humid enough and a wetland grows trees.
const SWAMP_HUMIDITY: f32 = 0.05;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wet {
    Swamp,
    Marsh,
    Fen,
}

impl Wet {
    /// Which kind forms somewhere this humid; `roll` (0..1) splits the rest.
    pub fn pick(humidity: f32, roll: f32) -> Wet {
        if humidity > SWAMP_HUMIDITY {
            Wet::Swamp
        } else if roll < 0.5 {
            Wet::Marsh
        } else {
            Wet::Fen
        }
    }

    /// How much of its ground lies under a block of water, as the pool noise threshold:
    /// lower is wetter.
    pub fn pools_above(self) -> f64 {
        match self {
            Wet::Swamp => -0.2,
            Wet::Marsh => -0.05,
            Wet::Fen => 0.4,
        }
    }
}

/// One hollow's wetland: its kind and the height its water stands at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Hollow {
    pub wet: Wet,
    pub level: i32,
}

/// The wetlands of one world, found as they are asked about.
pub struct Hollows {
    seed: u32,
    net: Network,
    known: Mutex<HashMap<Cell, Option<Hollow>>>,
}

impl Hollows {
    pub fn new(seed: u32) -> Self {
        Self { seed, net: Network::sized(seed ^ 0x77e7, GRID), known: Mutex::new(HashMap::new()) }
    }

    /// The wetland whose hollow column `(wx, wz)` lies in. `climate` gives the humidity
    /// there, or `None` if it is no place for a wetland (snow).
    pub fn at(&self, land: &impl Landscape, sea: f64, wx: i32, wz: i32, climate: impl Fn(i32, i32) -> Option<f32>) -> Option<Hollow> {
        let cell = (wx.div_euclid(GRID), wz.div_euclid(GRID));
        let (pit, basin) = self.net.hollow_of(land, cell)?;
        if let Some(&known) = self.known.lock().unwrap().get(&pit) {
            return known;
        }
        let ground = |c: Cell| land.ground_height((c.0 as f64 + 0.5) * GRID as f64, (c.1 as f64 + 0.5) * GRID as f64);
        let floor = basin.footprint.iter().map(|&c| ground(c)).fold(f64::INFINITY, f64::min);
        let rim = basin
            .footprint
            .iter()
            .flat_map(|&(x, z)| [(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1)])
            .filter(|c| !basin.footprint.contains(c))
            .map(ground)
            .fold(f64::INFINITY, f64::min);
        let (px, pz) = (pit.0 * GRID + GRID / 2, pit.1 * GRID + GRID / 2);
        let suitable = basin.footprint.len() >= 2
            && rim - floor >= MIN_DEPTH
            && floor >= sea + 1.0
            && floor <= sea + MAX_HEIGHT_ABOVE_SEA
            && hash2(pit.0, pit.1, self.seed ^ 0x57a9) < SHARE;
        let hollow = suitable.then(|| climate(px, pz)).flatten().map(|humidity| Hollow {
            wet: Wet::pick(humidity, hash2(pit.0, pit.1, self.seed ^ 0x2f11)),
            level: rim.min(floor + MAX_FILL).floor() as i32,
        });
        *self.known.lock().unwrap().entry(pit).or_insert(hollow)
    }
}
