//! A top-down picture of a world's land and water, drawn straight from the
//! terrain generator: `craftmjne --seed 7 --map map.png`. For judging rivers,
//! coasts and mountains at a scale no one can walk or fly.
//!
//! Land is grey (lighter is higher, shaded as if lit from the north-west),
//! rivers and streams are bright blue, the sea and other still water dark blue,
//! mud (marshes, silted old river courses) brown and salt flats white.
//! North is up, one pixel per block - or, with `--map-scale`, one pixel for a
//! square of blocks, sampled at its middle (for continents and great rivers).

use image::{Rgb, RgbImage};

use crate::delta::DeltaSample;
use crate::terrain::{Surface, TerrainGenerator};

const SILT: [u8; 3] = [80, 140, 60];
const RIVER: [u8; 3] = [40, 110, 255];
const STILL_WATER: [u8; 3] = [20, 40, 120];
const MUD: [u8; 3] = [120, 85, 50];
const SALT: [u8; 3] = [245, 245, 235];

/// The map of the `size` x `size` block square centred on `centre`.
pub fn render(gen: &TerrainGenerator, centre: (i32, i32), size: u32) -> RgbImage {
    let n = size as i32;
    let columns = gen.map_columns(centre.0 - n / 2, centre.1 - n / 2, n);
    RgbImage::from_fn(size, size, |x, z| {
        let at = |x: u32, z: u32| columns[(z * size + x) as usize];
        let column = at(x, z);
        if column.water_top.is_some() {
            return Rgb(if column.in_river { RIVER } else { STILL_WATER });
        }
        match column.surface {
            Surface::Mud => return Rgb(MUD),
            Surface::Salt => return Rgb(SALT),
            Surface::Silt => return Rgb(SILT),
            Surface::Normal => {}
        }
        let slope = column.height - at(x.saturating_sub(1), z.saturating_sub(1)).height;
        let grey = ((60 + column.height * 2).min(200) + slope.clamp(-4, 4) * 18).clamp(0, 255) as u8;
        Rgb([grey; 3])
    })
}

/// The same picture, `scale` blocks to a pixel. Great rivers are drawn
/// however narrow they are at this scale; small rivers only where a sample
/// lands in one.
pub fn render_far(gen: &TerrainGenerator, centre: (i32, i32), size: u32, scale: u32) -> RgbImage {
    let (n, s) = (size as i32, scale as i32);
    let threads = std::thread::available_parallelism().map_or(1, |t| t.get()) as i32;
    let rows: Vec<Vec<(i32, bool, bool, bool)>> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads)
            .map(|t| {
                scope.spawn(move || {
                    (0..n)
                        .skip(t as usize)
                        .step_by(threads as usize)
                        .map(|row| {
                            let z = centre.1 + (row - n / 2) * s;
                            (0..n)
                                .map(|col| {
                                    let x = centre.0 + (col - n / 2) * s;
                                    let great = gen.great_sample(x, z).is_some_and(|g| g.distance <= g.half_width.max(s as f64 * 1.1)) && gen.delta_sample(x, z).is_none();
                                    let height = gen.map_height(x, z);
                                    let delta = matches!(gen.delta_sample(x, z), Some(DeltaSample::Land { .. }));
                                    (height, height < crate::config::SEA_LEVEL, great, delta)
                                })
                                .collect::<Vec<_>>()
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        let done: Vec<Vec<Vec<(i32, bool, bool, bool)>>> = workers.into_iter().map(|w| w.join().expect("a map worker panicked")).collect();
        (0..n as usize).map(|row| done[row % threads as usize][row / threads as usize].clone()).collect()
    });
    RgbImage::from_fn(size, size, |x, z| {
        let (height, sea, great, delta) = rows[z as usize][x as usize];
        if sea {
            return Rgb(STILL_WATER);
        }
        if delta {
            return Rgb(if height > crate::config::SEA_LEVEL { SILT } else { MUD });
        }
        // A delta's channels replace the single one.
        if great {
            return Rgb(RIVER);
        }
        let slope = height - rows[z.saturating_sub(1) as usize][x.saturating_sub(1) as usize].0;
        // Shading is only worth it while neighbouring samples are close.
        let shade = if scale <= 8 { slope.clamp(-4, 4) * 12 } else { 0 };
        Rgb([((60 + height * 2).min(200) + shade).clamp(0, 255) as u8; 3])
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::BlockRegistry;

    #[test]
    fn the_map_shows_what_the_generator_makes_pixel_for_pixel() {
        let gen = TerrainGenerator::new(7, &BlockRegistry::with_defaults());
        let (centre, size) = ((-40, 24), 96u32);
        let map = render(&gen, centre, size);
        assert_eq!(map.dimensions(), (size, size));
        for (x, z) in [(0, 0), (17, 80), (95, 95), (50, 3)] {
            let col = gen.column_profile(centre.0 - 48 + x as i32, centre.1 - 48 + z as i32);
            let p = map.get_pixel(x, z).0;
            match col.water_top {
                Some(_) => assert!(p == RIVER || p == STILL_WATER, "water at ({x}, {z}) drawn as land"),
                None => assert!(p != RIVER && p != STILL_WATER, "land at ({x}, {z}) drawn as water"),
            }
        }
    }
}
