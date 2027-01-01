"""The owner's oak cabinet in every wood. Their drawing is kept pixel for pixel; each of its oak
shades becomes the same step of the other wood's planks, and the handles stay as they are (gold
on the two Nether woods).

    python3 studio/cabinets.py     # textures/custom/cabinet/<wood>_cabinet_{front,side}.png
"""
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import palettes
import png
import preview
from canvas import N, Tile, lum, mix, rgb
from vanilla_palettes import PLANKS

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FOLDER = os.path.join(ROOT, "textures", "custom", "cabinet")
FACES = ("front", "side")
NETHER = ("crimson", "warped")
BLACK = (0, 0, 0, 255)
# the handles' greys, darkest first; every other colour in the drawing is wood
HANDLE = [rgb("#5b5b5b"), rgb("#808b95"), rgb("#a5a4a4")]
GOLD = [rgb("#b26411"), rgb("#e9b115"), rgb("#fad64a")]


def steps(wood):
    """The wood's colours, one for each of oak's seven plank shades."""
    own = [rgb(h) for h in PLANKS[wood]]
    if wood != "bamboo":
        return own
    # bamboo's colours differ in hue more than in brightness, so the doors vanished in them:
    # keep its yellow and take oak's steps of light and dark (as the crates do)
    oak, middle = [rgb(h) for h in PLANKS["oak"]], own[len(own) // 2]
    scale = lum(own[-1]) / lum(oak[-1])
    return [tuple(min(255, round(v * lum(o) * scale / lum(middle))) for v in middle[:3]) + (255,) for o in oak]


def recolour(colour, wood):
    """One pixel of the oak drawing, in `wood`."""
    if colour in HANDLE:
        return GOLD[HANDLE.index(colour)] if wood in NETHER else colour
    if wood == "oak" or not colour[3]:
        return colour
    oak = [rgb(h) for h in PLANKS["oak"]]
    ladder = steps(wood)
    level = lum(colour)
    if level <= lum(oak[0]):  # a shadow darker than oak's darkest plank: darken as much
        return mix(ladder[0], BLACK, 1 - level / lum(oak[0]))
    for i in range(len(oak) - 1):
        low, high = lum(oak[i]), lum(oak[i + 1])
        if level <= high:
            return mix(ladder[i], ladder[i + 1], (level - low) / (high - low))
    return ladder[-1]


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
