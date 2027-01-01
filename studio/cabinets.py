"""The owner's oak cabinet in every wood. Their drawing is kept pixel for pixel; each of its oak
shades takes the other wood's hue for that step and keeps the drawing's contrast, and the
handles stay as they are (gold on the two Nether woods).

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
# the handles' greys, darkest first; every other colour in the drawing is wood
HANDLE = [rgb("#5b5b5b"), rgb("#808b95"), rgb("#a5a4a4")]
GOLD = [rgb("#b26411"), rgb("#e9b115"), rgb("#fad64a")]


DEPTH = 1.3  # a little more contrast than the drawing, as recolours read softer than oak
RICH = 1.15  # and a little more colour
BRIGHTEST = 82  # the least a dark wood's lightest shade is raised to, so its lines show
DRAWN = 145  # the brightness of the drawing's lightest wood shade
PINKER = {"cherry": 1.5}  # pale pinks turn dusty when deepened, so they get more colour back


def recolour(colour, wood):
    """One pixel of the oak drawing, in `wood`: the wood's own hue for that step, but the
    drawing's light and dark, which most plank palettes are far too narrow to carry."""
    if colour in HANDLE:
        return GOLD[HANDLE.index(colour)] if wood in NETHER else colour
    if wood == "oak" or not colour[3]:
        return colour
    own = [rgb(h) for h in PLANKS[wood]]
    step = min(1.0, max(0.0, (lum(colour) - 64) / (DRAWN - 64)))
    at = step * (len(own) - 1)
    low = int(at)
    hue = mix(own[low], own[min(low + 1, len(own) - 1)], at - low)
    top = max(BRIGHTEST, lum(own[-1]))
    wanted = top * (lum(colour) / DRAWN) ** DEPTH
    level = lum(hue)
    out = [(level + (v - level) * PINKER.get(wood, RICH)) * wanted / level for v in hue[:3]]
    return tuple(max(0, min(255, round(v))) for v in out) + (colour[3],)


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
