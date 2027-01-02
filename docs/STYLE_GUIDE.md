# Style guide

Two styles. **Classic** (`studio/classic.py`): the quiet, flat 16x16 look of Minecraft-like
games, the default here. **Hearth** (`studio/hearth.py`): the owner's own warmer, chunkier
style. Both are original art. Each file's `T` holds its textures, ready to build on:
`style.T["cobblestone"]()`.

## Standing note from the owner: shade and detail further than feels done

"Most of the things you're designing look really, really good. The only flaw is usually that
their shading and detailing is a little bit lower than what would be hoped for." Before sending
anything, do one more pass for it, unasked:

- every face gets light across it: a lit corner, a falling-off side, shadow where parts meet or
  overhang (no face one flat mottle, sides and backs included);
- one or two real fittings a thing of that kind would have (straps, a clasp, screws, a pocket);
- item icons get the same: lit edge, shaded edge, a highlight and a cast shadow.

Depth comes from more close shades placed with purpose, not from more contrast or saturation.

## Working loop

Paint, build the sheet, look (big, tiled, cube), fix, repeat. Nearly every good texture took
several rounds.

## Style choices (from review)

What the owner has said (the first rounds were in the game), oldest first. **Read this before painting anything,
and add to it after every review.** It overrides the general rules below.

| Feedback | What it means in practice |
|---|---|
| Hearth looked oversaturated | the pack is muted as a whole (`MUTE` in `studio/hearth.py`); fire is exempt |
| The wood log got oversaturated | brown bark without red, tan rings without orange. Grey is too far the other way |
| A four-colour log "leaves a lot to be desired" | many close shades and visible structure; flat pieces are not enough |
| Leaves "are the right path to chase" | said of the **game's own style**, not Classic: short broken dashes of several greens, real gaps. Classic leaves are **not** approved |
| Likes the wood and the planks | **settled for Hearth, the game's own style only**: leave Hearth's `log_side`, `log_top` and `planks` alone unless asked. Classic oak is **not** approved |
| Hearth leaves only "slightly better, may just be colouring" | a change must be in shape, not only in colour |
| Hearth stone "slightly better but needs more detail" | structure on top of grain: ledges, cracks, pits |
| Classic dirt and bricks look better than Hearth's | grain in flat dashes for dirt; even courses and pale mortar for brick |
| Hearth dirt still needs work | compare candidates side by side and tiled; few, quiet stones |
| Mossy cobblestone options: "saturation looks fine on those" | the muted moss greens (`#34462a` to `#7c9a58`) are a good level to aim for |
| Classic mossy cobblestone "not very minecrafty" | place Classic stone blocks by hand, pixel by pixel, not from noise; growth recolours the surface under it and keeps its shading, instead of sitting on top in clumps |
| Hand-placed Classic cobblestone and mossy set: "way closer, we're almost there" | the right direction for Classic: keep placing stone-like blocks by hand |
| A batch of flat fills, ruled lines and plain noise looked "way worse" than the mossy cobblestone | build Classic blocks as irregular pieces each shaded from lit corner to dark (`sculpt` in `classic_more.py`); compare every new block against the cobblestone before sending |
| Grey piece-built stones approved; sandstone, iron, ores, red rock, dark rock, wool, bookshelf, hay "a little off" | the piece method is only for things made of pieces. Elsewhere use low contrast and muted colour, fit the method to the material, set ores flush into ordinary stone, and give blocks their own tops |
| Muting the circled blocks: "too desaturated" and not why they looked rough; hay best, red rock worst, iron and wool bad, sandstone worse, obsidian "getting there" | keep saturation up; don't assume the reason a block fails - offer distinct options and let the pick show it |
| Red rock: fine grain best "just cause shading but far too noisy"; iron: brushed and inset panel "great just needs a bit more shading" | shading comes from shape lit from the top left, not from pixel noise; keep grain low and light falling across the face |
| Embossed red rock looked "from the original doom and not minecraft styled" | **no directional relief on rough Classic surfaces**: a few flat tones in small square clumps, depth only as local pits and flecks |
| Iron "so close", shading "just a bit harsh" | pull in the darkest and lightest tones; gentle bevels |
| Soft iron: "right on the money now, that's amazing" | **approved.** Smooth Classic blocks: pale close tones, a gentle bevel, light easing from top left (`requests/iron_block`) |
| Flat red rock close but "a bit too noisy" | no single-pixel grain on rough blocks; clumps of two pixels and up |
| Clumped red rock 1 (quiet) and 2 (more contrast) | **both approved, for different reasons.** Rough Classic rock starts from `rough_rock` in `studio/recipes.py`: `CALM` or `BOLD` |
| Minecraft's logs, planks and leaves are "cookie cutter" | one template each for bark, cut end, planks and leaves; a wood is mostly its colours (`studio/woods.py`) |
| Bark 2 (slanting) disqualified: block borders too easy to see | **a Classic texture flows one way (straight up or straight across) or every way, never diagonally**, and a wall of it must not show where blocks meet |
| Bark in full-height columns "too uniform and too straight" for a tree | Classic bark is 1px columns cut into pieces 2 to 6 long, mostly the middle shade, no full-height line |
| Cut ends are "almost all identical" across woods: look at them | one layout for every wood: thin bark rim, then 1px square rings pale and darker by turns, light speckle. Studying a reference is fine; keep the copy check under its limit and never commit it |
| Log theory "looks really good"; four much darker dots on the cut ends | **Classic log template approved.** No speckle that stands out from its ring. Woods are mostly recolours for now; per-wood differences can come later |
| Birch bark and all planks "look good, just need a little more shading" | give flat surfaces depth: each plank lit at the top and shaded to its foot, **joints softer than seams**; grooves get a lit lip below, marks a shadow |
| Shaded planks and birch "look amazing" | **approved: the whole Classic log strategy** (bark, cut end, planks) in `studio/woods.py` |
| You can see where some leaf tiles meet in a 3x3 | no landmarks: holes of 4 pixels at most and unevenly shaped, no lone bright specks, no solid rows. **Always check a 3x3 wall enlarged** (scale 8), not only at sheet size |
| Seamless leaves "look really good", but most trees looked alike; must handle other leaves | **oak leaves approved ("perfect").** A leaf *kind* (shape, fill, openness) is separate from colour: `LEAF_KINDS`/`WEARS` in `studio/woods.py`. A new tree picks a kind or adds one. Big leaves repeat more visibly: give them several shapes |
| Eight leaf kinds "look great" | **approved: the Classic wood set** (bark, cut end, planks, leaf kinds) |
| Crates with upright boards: "not it, the shading is bad", should be "a cross X" | a crate is an X brace in a frame (the no-diagonals rule is for textures that tile into a surface, not this). Depth through clear steps: bevelled frame, dark panel set back, braces with a lit edge and a cast shadow, little grain |
| X crates "way better", but detailing and shading "look off" against Minecraft | a made wooden block is built like planks: grainy boards, one-pixel seams, **only the wood's own colours**. No smooth bevels, mixed-in black or white, or cast-shadow gradients. Compare side by side with real blocks before sending |
| Crates in plank colours only: "looks worse", no depth or shadow | **depth comes first on a made block**: shadow shades darker than the wood's own palette under the frame and braces, lit top-left edges, with plank grain on every board. Grain is no substitute for shadow |
| Shadowed crates "way closer", refine | keep the structure; crisp lit and shaded edges (grain on faces only), one-pixel cast shadow, cross clearly lighter than the panel |
| Some crates under-detailed, "bamboo for sure"; then "I like the last version a little bit better. Bamboo just needed ... the same texture as all the others" | one crate texture for every wood: no per-material builds, knots or widened palettes. If one wood hides the detail (bamboo), fix its colour steps only (`as_oak`) |
| Only a stray pixel in the middle, "then they're perfect" | **approved: the crates** (`studio/crates.py`). No lone accent pixels such as a centre nail |
| One white pixel at the very top of the diorite brick "stands out the most" | no single highlight in an even edge; `check.py` now looks along the outer ring for it |
| Granite's top block "too monotonous"; andesite looks like stone brick, wants defined grout and its own colours | a big face needs clumps of the stone's colours on top of speckle; each stone leans on what only it has (granite pink and mica, andesite's greenish fleck), and a grout can be one unbroken line |
| Light clumps on granite and andesite "stand out too starkly even for bright spots" | a pale spot is a small step above the face it sits on (under 16 in brightness), not a highlight colour |
| Andesite's greenish light spots "look a little rough" | a tint the face doesn't have reads brighter than it is: keep light patches in the face's own hue |
| Toned-down granite top block "too monotonous again"; a 5-pixel light clump still stands out | **depth is many near shades in small pieces, not brighter ones**: light patches of 3 pixels at most, made of two different shades. Toning down must not remove variety |
| Andesite "looks good ... it works"; granite "looks like a sponge with all those black spots" | **andesite brick approved.** Single dark pixels on a face read as holes: keep a face's speckle within a couple of shades of it |
| Granite has a little less variation than expected, "but ... that doesn't look bad actually" | **approved: the granite brick**, and with it all three stone bricks |
| Cabinet recolours "come out a little flat and washed" | when recolouring a drawing into another material, **keep its light and dark and change the hue**; a straight palette swap squeezes it (`studio/cabinets.py`) |
| Deepened cabinets: "perfect amazing even" | **approved: the cabinets.** This contrast is the level to aim for when recolouring across woods |
| Carved terracotta: "lacks depth on the inlaid parts" and colour diversity, "very flat and without texture" | a carving needs **wide light-to-dark range** (two rows of shadow inside a cut, bright far lips) and grain plus stains over every flat part, even when the material's own palette is nearly one colour |
| Deepened carvings "a little bit too much contrast and saturation but much closer" | depth with restraint: about a fifth less range and colour than that pass |
| Polished top and bottom for the carvings: "perfect" | **approved: the carved terracotta set** (arch, panel, cap) |
| Terracotta bricks: repetition shows in a 3x3, "more on the pale parts"; the pale parts themselves are fine | spread grain and stains evenly in small pieces (try many layouts, keep the least patchy; pale clumps of 3 at most) rather than removing them |
| Stone and mud terracotta bricks "still bad offenders" for repetition | on a plain wall, fade the blotches as well as spreading them (stain 0.18, pale clumps of 2) |
| "Do that treatment to all the blocks then, so they're all uniform" | the whole terracotta set shares one grain: faint stains, spread evenly (`carvings.even`) |
| Mod sidings (lap and shake) | Keep the owner's layout and paints; add depth with the shadow under each board or course, a lit lower edge, and grain in streaks. |
| Shake shingles "this is perfect" | even courses, three wide shingles each, a few ending a row short, two grain lines apiece. Chosen over later ragged and narrow versions: don't push shingles away from tidy courses (`sidings.py`) |
| Red cedar log and leaves (owner's mod) | the Classic templates, with stringy shredded bark and a hanging cedar spray for leaves; cut end in the plank colours (`woods.py`, `red_cedar.py`). Log "looks really good"; bark wanted "a little bit more detailing": same layout, half-shades inside each shred. Moving the shreds and adding cross breaks changed it too much. Then "I can see where each log box starts": a dark band and a dark side repeated every block. Slid and reordered the columns for even light |
| Saplings (studied the game's) | a small copy of the tree's outline, stem showing and flaring at the foot, a few greens in ragged clumps, no outline stroke; a conifer is a cone. Of four red cedars the owner liked the drooping and the bushy most; slim and open fans were "fine, not my preference" (`sapling.py`) |
| Red cedar doors | of three, the craftsman (three lights) is "best but needs some more detailing": casings, glazing bars, brackets, bevelled panels. The lodge is loved too, the tree "by no means bad". All kept (`doors.py`, rules in `docs/DOORS.md`) |
| Boat item | every wood's is one shape: reuse it in the new colours, don't design one. It is the game's art, so the recolour goes to the owner and is never committed (`boat.py <textures>`) |
| "I liked this one, it just needed more shading" | the red cedar craftsman door: more detail meant light and shadow on the same shapes. Adding casings, glazing bars and brackets was a redesign and was dropped. "Detailing" on an approved drawing is shading unless they name a thing to add |
| Oak table saw model "looking very good"; wanted "shading and a tad more detail", saw "more circular" | shade where parts meet (under the top, the fence, the feet), add small fittings (mitre slot, rule, pegs, iron feet); a round part wants enough pixels to curve, so make room for it (`table_saw.py`) |
| The saw: "still seeing clipping", "the saw shouldnt have spiked on top", "too saturated and catroony" | boxes may not run into each other (tested); the blade is a smooth round disc, no teeth; grey the wood and iron, narrow the contrast, drop bright specks |
| Cattail: "gap right in the middle is kind of rough"; item "a little rough", one blob of one colour | a plant clump has no see-through channel down its middle, and neighbouring blades differ in shade; an item has no flat patch where parts meet: give each part a lit edge and a shaded one (`cattail.py`) |
| Cattail "lines read a little flat and plasticy" | break long blades into runs of lighter and warmer, darker and cooler (3 to 5 pixels), grain the seed heads, dry a few tips; runs of 2 to 3 at full strength turned blades into speckle (`cattail.textured`) |
| Corn item "looks a little like a sword but way closer" | a long thin body with leaves sticking out crossways is a blade, guard and grip: make the ear fat and cup the husk up its sides (`corn.py`) |
| Record player in oak: "maybe we can try leather instead... other than that, it looks really good" | a leather case with stitching and iron corner caps; the record is a round sheet (a platter of boxes gave it a jagged edge) (`record_player.py`) |
| Leather record player: stitching "still a little bit too noticeable... I don't know if it needs stitching"; lid "only be like half open... propped" | at 16x, plain hide with a lit edge beats stitches; a lid propped at an angle on a stay reads better than one standing straight up |
| Record player top and item "a little flat" | straps, keeper and clasp, light across lid and deck, the record's shadow, a dial and screws, a lining pocket (`record_player.py`) |
| Records on the mod's player: "you're still drawing all your own. You're just using the Minecraft disk as the reference" | for a thing the base game has, look at theirs first and draw ours to match its marks and colours, without its pixels (`true_discs.py`). The first, own-invented set is kept "for our own game" (`textures/custom/records/`) |
| Records "look more like eyes right now" | a pointed oval label with a dark hole and a glint is an eye. Round label, one small spindle, groove rings in the vinyl (`true_discs.py`) |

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
- A shape that must be recognised (tool, item, plant) is drawn by hand (`art.py`). Noise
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
- The whole pack is pulled 24% towards grey (`MUTE` in `studio/hearth.py`), because the raw ramps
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
