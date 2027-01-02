# AI texturing branch

`claude/ai-texturing` is an orphan branch of Golden-King05/Craftmjne with its own project:
AI-assisted block-game texturing. It is not the game. Never merge it with a game branch, and
push texturing work only here.

## Handling a request

1. **Input** is a text description, a reference image, or both. **Output** is one texture or
   five options. Ask only if which of the two is unclear.
2. Read `docs/STYLE_GUIDE.md` first; its "Style choices" table wins.
3. `python3 studio/forge.py new <name> --options 1|5 --style classic|hearth`. Classic (the
   Minecraft-like style) is the default.
4. A reference: save it as `requests/<name>/reference.png` and run `forge.py look` on it. Take
   its palette family, grain size and structure. **Paint from scratch**: never load its pixels
   into a painter. Never commit it (`.gitignore` covers it); this repository is public.
5. Write one painter per option in `options.py`. Don't import a style there: `style` is handed
   in. Build on `style.T[...]` so `--style` can flip the request between the two. Five options differ in *idea* (shape,
   coverage, structure), not only in colour.
6. `forge.py sheet`, then **look at the sheet yourself** and fix what reads wrong before
   sending it. Judge the tiled view as much as the single tile.
6b. Before sending: `python3 studio/check.py` (stray dots, repeat landmarks, slant; `forge.py
   sheet` runs it too), `python3 studio/compare.py <mine> <reference.png>` beside the real
   thing, and `python3 studio/scene.py <names>` to see blocks together. A clean check is not
   approval: it only knows the mistakes it was built from. When a review catches a new one,
   teach the check if a rule can tell it from what was approved.
7. Send the sheet. Record what was asked and the answer in `request.md`, and add any style
   feedback to the guide's table. `forge.py pick` the chosen number.

Run `python3 -m unittest discover -s tests` after changing `studio/`, and check that a new
test fails when what it guards is removed.

Never copy or redistribute Mojang's textures, or anyone's. Imitating a style is the job;
reproducing a particular texture is not.

## Palettes

For an offshoot of a known material (a netherrack furnace, a diamond crate), start from its
palette: `import palettes; palettes.ramp("stone/netherrack", 7)`. `palettes/index.html` shows
them all. A mod's or invented material is added with `studio/add_palette.py` (kept in
`palettes/custom.json`). For a new game version, run `studio/extract_palettes.py` on its textures folder (keep
the download outside the repository); palettes hold colours and shares, never pixel positions.

## Shapes

Before drawing a new block or item, read `shapes/LAYOUTS.md` and `shapes/README.md` for a shape
it belongs to. `shapes/ACCENTS.md` lists the parts (moss, mortar, ore flecks) that keep their own colour
when the rest is recoloured; `studio/accents.py` remakes it. `studio/shapes.py` remakes them, and grey reference pictures in `reference/`,
from the game's textures folder. Those pictures are the game's art: show them to the person
asking if useful, never commit or publish them, and never load their pixels into a painter.

## Presets

An approved design worth reusing is saved under `presets/<name>/` and made in any material with
`studio/presets.py <name> <palette>`. The owner's are `cabinet`, `metal_trimmed_crate`, `siding` and `shake_siding` (the last two drawn by `sidings.py`, which also knows the paints white, sandy, grey and garrison); `all` as the palette makes every wood.

`studio/catalog.py` makes `reference/blocks.html`, a searchable page of every block shape, to
send the person asking (never commit or publish it).

## Reading a critique

Reviews come as block, part, what is wrong, and sometimes how much ("birch bark, knots, too
even, a little"). Change only what was named: widening a fix has lost approved work before.

**Shade and detail further than feels done.** The owner's standing note; see the top of
`docs/STYLE_GUIDE.md`. Give every design one more pass for it before sending.
