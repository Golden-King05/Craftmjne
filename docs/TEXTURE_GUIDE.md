# Making textures

Two resource packs ship in `resourcepacks/`, both painted by code in `tools/texture_studio/`.
Turn one on under Settings > Packs. All the art is original.

| Pack | Style | Source |
|---|---|---|
| Classic Look (`classic-look`) | the genre's quiet, flat 16x16 look | `classic.py`, `classic_items.py` |
| Hearth (`hearth`) | Craftmjne's own: chunky, hand-shaped, warm | `hearth.py`, `hearth_items.py` |

```bash
cd tools/texture_studio
python3 build.py                            # repaint both packs
python3 build.py --preview /tmp/sheets      # and write contact sheets
python3 build.py --preview /tmp/sheets stone dirt   # sheets for these only
```

Never edit the PNGs by hand: the next build overwrites them.

## The working loop

1. Write or change one painter.
2. Build with `--preview` and **look at the sheet**: the big tile (shapes), the 3x3 wall
   (seams and repeats), the cube (how light and dark faces read), and items at 2x-4x.
3. Fix what reads wrong and repeat. Nearly every texture here took several rounds.

## Rules for both styles

- **One ramp per material**, 4 to 6 shades from `canvas.ramp`. Don't pick shades by eye.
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
- Stone: long flat dashes. Dirt: clumps plus a few grey pebbles. Sand: fine and pale.
- No outlines on blocks. Items get a one-pixel outline, a darker copy of their own colour.

## Hearth

- A material is **made of pieces** (`piece`, `flags`, `cobbles`): slabs, pebbles, pads.
- Each piece has a lit top-left edge and a shaded foot.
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
`shipped_packs_name_only_real_textures_and_cover_every_one` fails if a block or item has no
art in a pack, or a file is misnamed.
