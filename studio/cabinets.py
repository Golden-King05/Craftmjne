"""The owner's oak cabinet in every wood. Their drawing is kept pixel for pixel; each of its oak
shades takes the other wood's hue for that step and keeps the drawing's contrast, and the
handles stay as they are (gold on the two Nether woods).

    python3 studio/cabinets.py     # textures/custom/cabinet/<wood>_cabinet_{front,side}.png
"""
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import png
import presets
import preview
from canvas import N, Tile, lum, rgb
from vanilla_palettes import PLANKS

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FOLDER = os.path.join(ROOT, "textures", "custom", "cabinet")
FACES = ("front", "side")
NETHER = ("crimson", "warped")
PRESET = presets.load("cabinet")
HANDLE, GOLD = PRESET["hardware"]["grey"], PRESET["hardware"]["gold"]
PINKER = {"cherry": 1.5}  # pale pinks turn dusty when deepened, so they get more colour back


def recolour(colour, wood):
    """One pixel of the oak drawing, in `wood` (the recipe itself is in presets.py)."""
    if colour in HANDLE:
        return GOLD[HANDLE.index(colour)] if wood in NETHER else colour
    if wood == "oak" or not colour[3]:
        return colour
    return presets.shade(colour, [rgb(h) for h in PLANKS[wood]], 145, PINKER.get(wood, presets.RICH))


def cabinet(wood, face):
    t = Tile(f"cabinet:{wood}:{face}")
    t.p = [recolour(c, wood) for c in png.read(os.path.join(FOLDER, f"oak_cabinet_{face}.png"))[2]]
    return t


def sheet():
    woods = list(PLANKS)
    cw, ch = 2 * 16 * 6 + 8 + 64 + 40, 16 * 6 + 30
    s = preview.Sheet(3 * cw + 10, ((len(woods) + 2) // 3) * ch + 10)
    import shapes
    for k, wood in enumerate(woods):
        x, y = 14 + (k % 3) * cw, 10 + (k // 3) * ch
        front, side = cabinet(wood, "front"), cabinet(wood, "side")
        shapes.number(s, k + 1, x, y)
        s.blit(front, x, y + 18, 6)
        s.blit(side, x + 104, y + 18, 6)
        s.cube(side, front, x + 210, y + 34, right=side)
    out = os.path.join(ROOT, "docs", "cabinets.png")
    s.save(out)
    return out


if __name__ == "__main__":
    for wood in PLANKS:
        for face in FACES:
            if wood != "oak":  # oak is the owner's own file, left as it is
                png.write(os.path.join(FOLDER, f"{wood}_cabinet_{face}.png"), N, N, cabinet(wood, face).p)
    print(sheet())
