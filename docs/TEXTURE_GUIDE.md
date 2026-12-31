# Making textures

Two styles, both painted by code in `tools/texture_studio/`. All the art is original.

| Style | What it is | Painted into | Source |
|---|---|---|---|
| **Hearth** | Craftmjne's own, and the game's default look (approved in review) | `textures/blocks/` | `hearth.py`, `hearth_items.py` |
| Classic Look | the genre's quiet, flat 16x16 look, an optional pack | `resourcepacks/classic-look/` | `classic.py`, `classic_items.py` |

```bash
cd tools/texture_studio
python3 build.py                            # repaint both styles
python3 build.py --preview /tmp/sheets      # and write contact sheets
python3 build.py --preview /tmp/sheets stone dirt   # sheets for these only
```

Never edit the PNGs by hand: the next build overwrites them.

## The working loop

1. Write or change one painter.
2. Build with `--preview` and **look at the sheet**: the big tile (shapes), the 3x3 wall
   (seams and repeats), the cube (how light and dark faces read), and items at 2x-4x.
3. Fix what reads wrong and repeat. Nearly every texture here took several rounds.

## Style choices (from review)

What the owner of this project has said, oldest first. **Read this before painting anything,
and add to it after every review.** It overrides the general rules below.

| Feedback | What it means in practice |
|---|---|
| Hearth looked oversaturated | the pack is muted as a whole (`MUTE`); fire is exempt |
| The wood log got oversaturated | brown bark without red, tan rings without orange. Grey is too far the other way |
| A four-colour log "leaves a lot to be desired" | many close shades and visible structure; flat pieces are not enough |
| The Classic leaves "are the right path to chase" | short broken dashes of several greens, real gaps |
| Likes the wood and the planks | **settled: leave `log_side`, `log_top` and `planks` alone** unless asked |
| Hearth leaves only "slightly better, may just be colouring" | a change must be in shape, not only in colour |
| Hearth stone "slightly better but needs more detail" | structure on top of grain: ledges, cracks, pits |
| Classic dirt and bricks look better than Hearth's | grain in flat dashes for dirt; even courses and pale mortar for brick |
| Hearth dirt still needs work | compare candidates side by side and tiled; few, quiet stones |

In short: detail comes from structure and many close shades, saturation stays low, and a wall
of the block is judged as much as the single tile.

## Rules for both styles

- **One ramp per material**, 5 to 7 shades from `canvas.ramp`. Don't pick shades by eye.
- **Detail is many close shades in short broken runs**, not more contrast. The user picked
  the Classic leaves as the model, and called a four-colour log too plain. Logs and planks
  use a seven-shade ramp (`shared.py`), and other surfaces get `mottle`.
- **Watch saturation.** The user has flagged it twice; compare against stone and dirt.
- **Shares matter more than noise.** `canvas.quantize` fixes how much of each shade there is.
- **Light comes from the top left**, on every shape and every tile.
- **Everything wraps.** `Tile.set` wraps; use `Tile.put` for things that mustn't.
- A shape that must be recognised (tool, item, plant) is drawn by hand in `art.py`. Noise
  is for surfaces only.
- Grass plants, `grass_top` and `grass_side` are **grey**: the biome tints them.
- Fire keeps its full colour.

## Classic

- Close values, little contrast; a wall of it should be calm.
- Grain in 2-3 pixel dashes (`noise` with a wider x than y), never single-pixel salt alone.
- Stone: long flat dashes. Dirt: flat dashes of grain plus a few grey pebbles. Sand: fine and pale.
- No outlines on blocks. Items get a one-pixel outline, a darker copy of their own colour.

## Hearth

- Shapes are lit from the top left with a shaded foot (`piece`, `rock`, `cobbles`): slabs,
  stones, leaves. Fine surfaces (dirt, sand) are grain first, with small crumbs on top.
- Shadows lean violet and lights lean warm (`tones`). Keep `hue` low on browns and sand,
  or seams turn red and ripples turn orange.
- The whole pack is pulled 24% towards grey (`MUTE` in `build.py`), because the raw ramps
  came out oversaturated. Change that one number, not every colour.
- Items get a rounded outline (`chunky`). Plants are broad blades with air between them.

## Mistakes already made

| Looked like | Cause | Fix |
|---|---|---|
| rows of little smiles | a piece the same colour as its ground shows only its shadow | fit pieces together (`flags`) |
| red seams in dirt | too much hue shift on a brown | `hue=0.03` |
| rubies instead of iron | pink, saturated ore | tan and rust |
| a picket fence | grass blades all straight and full height | vary height and lean |
| a flat, plain log | four colours in plain pieces | ridges, grain, cracks, a knot, rings (`shared.py`) |
| a solid green block | blades two pixels wide all the way up | widen only the foot |
| grid of windows | ore spots evenly spaced | scatter them |

## Adding a texture

Name a painter after the texture (`@texture("name")`) in both styles and build. The test
`shipped_textures_name_only_real_tiles_and_cover_every_one` fails if a block or item has no
art in either style, or a file is misnamed.
