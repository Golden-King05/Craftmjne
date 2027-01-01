"""Carved terracotta, after a photo of a carved stone wall: arched niches with a fan above,
framed hexagons below. Drawn here at 16x16; the two stack, and each repeats sideways.

    python3 studio/carvings.py     # textures/classic/carved_terracotta_{arch,panel}.png
"""
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import png
import preview
from canvas import N, Tile, rgb, scatter
from classic import texture

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# plain terracotta's own colour is step 4; it has almost no other shades, so the carving's
# shadows and lit edges are that colour darkened and lightened
TONES = ("#4c2c20", "#63392a", "#7d4c37", "#8b563d", "#975d43", "#a86c4f", "#bb7f60")


# a tall petal in the middle, one slanting, one low, over a half-circle heart
FAN = [
    "....D",
    "...DL",
    "DD.DL",
    "DLDDL",
    ".DLDD",
    "..DDL",
    "DDDLL",
]


def _wear(level, t, count):
    """Small two-pixel patches a step up or down on the flat face, so it isn't plastic."""
    for step in (-1, 1):
        for x, y in scatter(t.rng, count, gap=3.5):
            for dx in (0, 1):
                px = (x + dx) % N
                if level[y][px] == 4:
                    level[y][px] = 4 + step


def arch():
    t = Tile("carving:arch")
    level = [[4] * N for _ in range(N)]
    # the pointed niche: where it starts on each row
    inside = {2: (7, 8), 3: (6, 9), 4: (5, 10), 5: (4, 11)}
    inside.update({y: (3, 12) for y in range(6, 14)})
    cells = {(x, y) for y, (a, b) in inside.items() for x in range(a, b + 1)}
    _wear(level, t, 6)
    for x, y in cells:
        level[y][x] = 3
    for x, y in cells:  # sunk: shadow under the top and left, light on the right lip
        if (x - 1, y) not in cells:
            level[y][x - 1] = 1
        if (x, y - 1) not in cells:
            level[y - 1][x] = 2
        if (x + 1, y) not in cells:
            level[y][x + 1] = 6
    # the fan, carved as outlines: the left half, mirrored (D a cut line, L the petal inside it)
    for j, row in enumerate(FAN):
        for i, mark in enumerate(row + row[::-1]):
            if mark != ".":
                level[7 + j][3 + i] = 1 if mark == "D" else 6
    level[0], level[1] = [6] * N, [5] * N  # the cap
    level[14], level[15] = [6] * N, [2] * N  # the ledge
    for y in range(N):
        for x in range(N):
            t.set(x, y, rgb(TONES[level[y][x]]))
    return t


def panel():
    t = Tile("carving:panel")
    level = [[4] * N for _ in range(N)]
    _wear(level, t, 7)
    for k in range(3, 13):  # the sunk outline of the square
        level[2][k], level[13][k] = 1, 6
        level[k][2], level[k][13] = 1, 6
    hexagon = [(6, 5), (7, 5), (8, 5), (9, 5), (5, 6), (10, 6), (4, 7), (11, 7),
               (4, 8), (11, 8), (5, 9), (10, 9), (6, 10), (7, 10), (8, 10), (9, 10),
               (6, 7), (7, 7), (8, 7), (9, 7)]  # and the slot across its middle
    for x, y in hexagon:
        level[y][x] = 1
    for x, y in hexagon:  # the lower lip of each cut catches the light
        if (x, y + 1) not in hexagon:
            level[y + 1][x] = 6
    for x in (0, 15):  # half a groove each side, whole between two blocks
        for y in range(3, 13):
            level[y][x] = 2
    level[0], level[1] = [6] * N, [3] * N
    level[14], level[15] = [3] * N, [1] * N
    for y in range(N):
        for x in range(N):
            t.set(x, y, rgb(TONES[level[y][x]]))
    return t


BLOCKS = {"carved_terracotta_arch": arch, "carved_terracotta_panel": panel}
for _name, _paint in BLOCKS.items():
    texture(_name)(lambda t, paint=_paint: paint())


def sheet():
    s = preview.Sheet(2 * 210 + 5 * 96 + 60, 2 * 210 + 10)
    for k, paint in enumerate((arch, panel)):
        t = paint()
        s.blit(t, 10, 10 + k * 210, 12)
        s.cube(t, t, 225, 60 + k * 210, scale=3)
        for i in range(5):
            s.blit(t, 400 + i * 96, 110 + k * 96, 6, checker=False)
    out = os.path.join(ROOT, "docs", "carved-terracotta.png")
    s.save(out)
    return out


if __name__ == "__main__":
    for name, paint in BLOCKS.items():
        png.write(os.path.join(ROOT, "textures", "classic", name + ".png"), N, N, paint().p)
    print(sheet())
