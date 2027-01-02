"""A two block tall cattail for the owner's mod: bottom and top textures, item, and model files.

    python3 studio/cattail.py      # models/cattail/assets/yourmod/

One 16x32 drawing cut in two, so stems and leaves carry on across the join. Light from the left.
"""
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import plants
from plants import textured
from canvas import CLEAR, N, Tile, rgb

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "models", "cattail", "assets", "yourmod")
GREEN = ("#2e3b1f", "#3f5129", "#526833", "#68803d", "#7f954a", "#99aa5c")  # 0 to 5
BROWN = ("#33200f", "#4a2d15", "#623d1d", "#7c5027", "#976638")  # 0 to 4
SPIKE = ("#8d7e4c", "#b3a266")

# Leaves: (shade, points from the foot to the tip). Back ones first, darker.
LEAVES = (
    (1, ((5, 31), (4, 22), (3, 16), (1, 11))),
    (1, ((9, 31), (10, 22), (12, 16), (14, 12))),
    (3, ((3, 31), (2, 26), (1, 21), (0, 19))),
    (2, ((11, 31), (13, 25), (14, 21), (15, 18))),
    (3, ((6, 31), (6, 23), (5, 18), (5, 14))),
    (0, ((9, 31), (9, 24), (9, 19))),
    (1, ((8, 31), (8, 25), (8, 20), (9, 15))),  # fills the middle of the clump
)
# Heads: (stalk column, where the head starts, how long, the spike above it)
HEADS = ((7, 5, 8, 4), (11, 10, 6, 3), (3, 13, 5, 2))


def line(a, b):
    """The pixels from a to b, one a row."""
    (x0, y0), (x1, y1) = a, b
    return [(round(x0 + (x1 - x0) * (y0 - y) / max(1, y0 - y1)), y) for y in range(y0, y1 - 1, -1)]


DRY = ("#8f8a4a", "#a8a05a")  # the browned tips of some leaves


def drawing():
    """{(x, y): colour} over 16 by 32."""
    p = {}
    green = lambda level: rgb(GREEN[max(0, min(5, level))])
    for shade, points in LEAVES:
        pixels = [q for a, b in zip(points, points[1:]) for q in line(a, b)]
        top, foot = points[-1][1], points[0][1]
        for x, y in pixels:
            up = (foot - y) / max(1, foot - top)  # brighter toward the tip
            p[x, y] = green(shade + (1 if up > 0.55 else 0) - (1 if up < 0.15 else 0))
            # broad at the foot, a single pixel at the tip; the right side is in shade
            if up < 0.82 and x + 1 < N:
                p[x + 1, y] = green(shade - 1 + (1 if up > 0.3 else 0))
    # the middle of the clump is told apart blade by blade, or it runs together as one patch
    for x, top, level in ((6, 21, 4), (7, 20, 1), (8, 19, 1), (9, 20, 3)):
        for y in range(top, 32):
            p[x, y] = green(level - (1 if y > 26 else 0) + (1 if y < top + 2 and level < 3 else 0))
    for x, start, length, spike in HEADS:
        for y in range(start + length, 32):
            p[x, y] = green(3 if y < 24 else 2)
        for k in range(spike):
            p[x, start - 1 - k] = rgb(SPIKE[(k + x) % 2 if k < spike - 1 else 0])
        # the head: two wide, rounded at both ends, lit on the left
        for k in range(length):
            y = start + k
            end = k in (0, length - 1)
            left = 2 if end else 4 if k == 1 else 3
            p[x, y] = rgb(BROWN[left if k < length - 2 or end else 2])
            p[x + 1, y] = rgb(BROWN[0 if end else 1 if k > length - 4 else 2])
    p = textured(p, lambda x, y: 31 - y, GREEN, (BROWN,))
    for i, (_, points) in enumerate(LEAVES):  # every other leaf has dried at its tip
        x, y = points[-1]
        if i % 2 == 0 and (x, y) in p:
            p[x, y], p[x, y + 1] = rgb(DRY[1]), rgb(DRY[0])
    return p


def tile(p, y0, name):
    t = Tile("cattail:" + name)
    t.p = [p.get((x, y0 + y), CLEAR) for y in range(N) for x in range(N)]
    return t


# the item's upper leaf, (x, y, shade)
LEAF_ITEM = ((2, 5, 5), (2, 6, 5), (2, 7, 4), (2, 8, 4), (2, 9, 4), (3, 9, 3), (3, 10, 4), (3, 11, 3), (4, 10, 3))


def item():
    """One head on its stalk with a leaf each side, corner to corner. Everything runs along the
    diagonal, the head lit on its upper left and shaded on its lower right."""
    t = Tile("cattail:item")
    t.p = [CLEAR] * (N * N)
    put = lambda x, y, colour: t.set(x, y, rgb(colour))
    for x in range(1, 7):  # the stalk down the diagonal, lit one side and shaded the other
        put(x, 15 - x, GREEN[3])
        if x < 6:
            put(x, 14 - x, GREEN[4])
            put(x + 1, 15 - x, GREEN[1])
    # a leaf each side, the same shape mirrored: the upper one lit, its twin in shade
    for x, y, level in LEAF_ITEM:
        put(x, y, GREEN[level])
        put(*plants.mirrored(x, y), GREEN[level - 2])
    # the head: a fat sausage along the diagonal, solid, rounded at both ends, shaded across
    tones = {13: 4, 14: 3, 15: 3, 16: 2, 17: 0}
    for y in range(N):
        for x in range(N):
            across, along = x + y, x - y
            if across in tones and -3 <= along <= 9 and (14 <= across <= 16 or -2 <= along <= 8):
                level = tones[across]
                if along >= 8 or along <= -2:
                    level = max(0, level - 1)  # the ends turn away from the light
                put(x, y, BROWN[level])
    for q, tone in (((13, 2), 1), ((14, 1), 1), ((12, 2), 1)):  # the spike, straight off the tip
        put(*q, SPIKE[tone])
        if sum(q) < 15:
            put(*plants.mirrored(*q), SPIKE[0])
    made = textured({(x, y): t.get(x, y) for y in range(N) for x in range(N) if t.get(x, y)[3]}, lambda x, y: x - y + 15, GREEN, (BROWN,))
    for (x, y), c in made.items():
        t.set(x, y, c)
    for x, y, colour in ((2, 5, DRY[1]), (2, 6, DRY[0])):
        put(x, y, colour)
        put(*plants.mirrored(x, y), colour)
    return t


def textures():
    p = drawing()
    return {"block/cattail_top": tile(p, 0, "top"), "block/cattail_bottom": tile(p, N, "bottom"), "item/cattail": item()}


def main():
    plants.write_files(OUT, "cattail", textures())


if __name__ == "__main__":
    main()
