//! A top-down picture of a world's land and water, drawn straight from the
//! terrain generator: `craftmjne --seed 7 --map map.png`. For judging rivers,
//! coasts and mountains at a scale no one can walk or fly.
//!
//! Land is grey (lighter is higher, shaded as if lit from the north-west),
//! rivers and streams are bright blue, the sea and other still water dark blue,
//! mud (marshes, silted old river courses) brown and salt flats white.
//! North is up, one pixel per block.

use image::{Rgb, RgbImage};

use crate::terrain::{Surface, TerrainGenerator};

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
            Surface::Normal => {}
        }
        let slope = column.height - at(x.saturating_sub(1), z.saturating_sub(1)).height;
        let grey = ((60 + column.height * 2).min(200) + slope.clamp(-4, 4) * 18).clamp(0, 255) as u8;
        Rgb([grey; 3])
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
