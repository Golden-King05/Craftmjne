# Layouts the game reuses

Written by eye from grey side-by-sides, for shapes that share a plan but not their grain, so
`shapes.py` can't match them pixel for pixel. A new block of the same kind should pick one.

## Bricks

| Layout | Plan | Used by (block textures) |
|---|---|---|
| Large courses | two courses of 8. One long block on top, two below. Lit top and left edge, dark seam along the foot | stone_bricks, deepslate_bricks, mossy_stone_bricks, tuff_bricks, polished_blackstone_bricks, polished_calcite_bricks, sulfur_bricks, cinnabar_bricks, packed_ice_bricks |
| Large, uneven count | the same two courses with more or different upright joints | quartz_bricks, mud_bricks |
| Large, rounded | the same courses with soft rounded corners and near-black gaps | end_stone_bricks, snow_bricks |
| Small bricks | four courses of 4, staggered joints, dark seams | nether_bricks, red_nether_bricks, resin_bricks |
| Classic brick | four courses, staggered, **pale** mortar lighter than the brick | bricks |
| Tiles | small staggered slabs of differing widths, strong highlights | deepslate_tiles |
| Irregular | no courses: angular plates split by thin dark cracks | prismarine_bricks |

## Other plans worth borrowing

The exact families are in `README.md`; these are the ones a new block or item most often wants.

- **Planks:** one shape for every wood (see the `oak_planks` family).
- **Log ends:** square rings, shared by most woods (see the `oak_log_top` family).
- **Dyed blocks:** wool, terracotta, candles, beds, harnesses and bundles are one shape in 16
  colours each. A new dyed item needs one shape and a palette.
- **Wooden items:** boats and similar share a shape across woods.
- **Tools and armour:** each kind (sword, pickaxe, shovel, axe, boots, chestplate and so on) is
  largely one shape across materials.
