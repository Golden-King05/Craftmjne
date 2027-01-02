# How the plants are made

Learned on the red cedar sapling and the cattail, from the owner's reviews. Read before drawing one.

## Building one
1. **Draw the whole height at once** (16x32 for two blocks) and cut it in two, so stems and leaves
   cross the join. Test that the stalks meet.
2. **Say what the plant is, part by part**, before drawing: for a cattail, stalks, long blades and
   furry heads with a spike. The outline should name it from across a room.
3. **Layer back to front.** Back leaves darker, front ones lighter, stalks and fruit last.
4. **Blades are broad at the foot and one pixel at the tip**, lit on the left. They must be joined
   all the way: a steep run of single steps breaks into stray dots.
5. **No see-through channel down the middle**, and neighbouring blades differ in shade, or the
   clump reads as split, or as one flat patch.
6. **Texture along each part** (`plants.textured`): runs of 3 to 5 pixels, lit ones leaning yellow,
   shaded ones leaning blue, different in the next column. Flat blades read as plastic; runs of 2
   at full strength turn them to speckle. Seed heads and fruit take a finer grain of their own.
7. **A few dried tips** for warmth.

## The item
- One part of the plant, corner to corner, solid (no blank pixels inside), with the same colours.
- Every part of it has a lit edge and a shaded one; where parts meet must not be one flat blob.
- Things at the tip sit straight on it, not off to one side.
- **Mirrored on the diagonal** (`plants.mirrored`): the same outline both sides, the far side only
  darker. A leaf standing up on one side and reaching further out on the other "looks weirdly
  aligned". Tested.

## Saplings
A small copy of the grown tree: its outline, the stem showing and flaring at the foot, a few
greens in ragged clumps, no outline stroke.

## Checking
Look at it flat, crossed as the game draws it, as a stand of several, and the item at small size.
Send a before and after when changing one.

## Files for a mod
`textures/block/<name>_top|bottom`, `textures/item/<name>`, `block/cross` models, a blockstate
with `half=lower|upper`, a generated item model (`plants.write_files`). The mod still has to
register a double-tall plant.
