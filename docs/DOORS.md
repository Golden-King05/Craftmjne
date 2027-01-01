# How the game's doors are textured

Looked at all eighteen doors; none of their art is kept here.

## What they share
- 16x32: a top and a bottom texture, plus a 16x16 item that is the door in small, about 10 wide.
- Hinges: small dark marks down the left edge, at two or three heights.
- A handle, knob or lock on the right, about waist height, often the one bright or metal spot.
- Light from the top left: a lit top and left edge, a dark bottom and right.
- The top half is where a window goes (cut right through); the bottom half stays solid.
- One idea per door, big enough to read from across a room.

## Where they differ: the families
| Family | Doors | What makes it |
|---|---|---|
| Panelled with windows | oak, iron, jungle, birch | a frame, openings or glass above, raised panels below |
| Solid panelled | dark oak, mangrove | deep bevelled panels, no window |
| Lattice | cherry, bamboo | a patterned opening over a plain lower half |
| Open bars | acacia | slats the whole height |
| Boards and hardware | spruce, pale oak | upright planks with iron straps or a ring |
| Pattern | poplar, warped, crimson | the surface itself is the design: chevrons, veins, bands |
| Braced metal | the four coppers | a cross over the window, a lock, weathering by stage |

A new door picks a family that suits its material, then gets one thing of its own. Red cedar is a
building and lodge wood, so its three are craftsman (`doors.py`), barn lodge and a cut-out cedar.

## Boats
The skin is 128x64 on a fixed layout (five hull boards and two paddles, unfolded boxes; see
`studio/boat.py`). Every wood is the same drawing in its own planks: boards lying across, paler
rims, darker inside and end grain. The item is one shape in every wood, so a new wood recolours it
(`boat.py <textures>`, into the untracked `reference/`).
