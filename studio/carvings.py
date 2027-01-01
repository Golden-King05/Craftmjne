"""Carved terracotta, after a photo of a carved stone wall: arched niches with a fan above,
framed hexagons below. Drawn here at 16x16; the two stack, and each repeats sideways.

    python3 studio/carvings.py     # textures/classic/carved_terracotta_{arch,panel,cap}.png
"""
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import check
import png
import preview
from canvas import N, Tile, field, lum, mix, rgb
from classic import texture

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# Ten steps round plain terracotta's own colour (6). It has almost no other shades of its own,
# so the deep shadows lean redder and darker and the lit edges warmer.
TONES = ("#2a1511", "#3d2018", "#522c20", "#673927", "#7a4631", "#8a533a", "#985e43", "#a96c4c", "#bc805b", "#d09771")
STAIN = "#7c6468"  # the greyish bloom of old carved stone
# review: a little too much contrast and colour, so every shade is drawn in towards the middle
# one and towards grey
SPREAD, COLOUR = 0.8, 0.82


def tone(hex_):
    c, middle = rgb(hex_), rgb(TONES[FACE])
    c = mix(middle, c, SPREAD)
    grey = (round(lum(c)),) * 3 + (255,)
    return mix(grey, c, COLOUR)


# where each part starts
FACE, SUNK, CUT, RAISED, LIP = 6, 4, 1, 7, 9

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


def _sink(level, cells):
    """Cuts `cells` into the stone: two rows of shadow under the top and left lips, and the far
    lips catching the light."""
    for x, y in cells:
        level[y][x] = SUNK
    for x, y in cells:
        if (x, y - 1) not in cells:
            level[y][x] = 1
            level[y - 1][x] = 2
        elif (x, y - 2) not in cells:
            level[y][x] = 3
        if (x - 1, y) not in cells:
            level[y][x] = 1
            level[y][x - 1] = 2
        elif (x - 2, y) not in cells and (x, y - 1) in cells:
            level[y][x] = 3
    for x, y in cells:
        if (x + 1, y) not in cells:
            level[y][x + 1] = LIP
        if (x, y + 1) not in cells:
            level[y + 1][x] = LIP


def _stone(t, level):
    """Colours the levels with grain and stains, so no two neighbouring stretches are one flat
    colour."""
    grain = field(t.rng, [(1.0, 2, 2), (0.9, 1, 1), (0.5, 4, 4)])
    ranked = sorted(grain)
    low, high = ranked[int(0.30 * len(ranked))], ranked[int(0.74 * len(ranked))]
    stains = field(t.rng, [(1.0, 4, 4), (0.5, 2, 2)])
    edge = sorted(stains)[int(0.80 * len(stains))]
    for y in range(N):
        for x in range(N):
            i = y * N + x
            k = level[y][x]
            step = -1 if grain[i] < low else (1 if grain[i] > high else 0)
            if k <= CUT or k >= LIP:
                step = min(0, step)  # cuts and lips only vary darker, so they stay crisp
            colour = tone(TONES[max(0, min(9, k + step))])
            if stains[i] > edge and 2 < k < LIP:
                colour = mix(colour, tone(STAIN), QUIET)
            t.set(x, y, colour)


PALE = 8  # this much brighter than the plan makes a pixel one of the pale ones
QUIET = 0.18  # how strongly stains show: fainter than this set began, as walls showed its tiles
BIGGEST = 2  # pale pixels touching; a bigger clump is what the eye picks out in a wall


def _clumps(cells):
    """The sizes of the connected groups of `cells`, wrapping at the tile's edges."""
    left, sizes = set(cells), []
    while left:
        todo, size = [left.pop()], 0
        while todo:
            x, y = todo.pop()
            size += 1
            for q in (((x + 1) % N, y), ((x - 1) % N, y), (x, (y + 1) % N), (x, (y - 1) % N)):
                if q in left:
                    left.remove(q)
                    todo.append(q)
        sizes.append(size)
    return sizes


def repetition(t, level, biggest=BIGGEST):
    """How much the grain and stains would show a wall's tiles: any patch, row or column lighter
    or darker than the rest, and any pale clump too big. `level` is the plan under them."""
    extra = [[lum(t.get(x, y)) - lum(tone(TONES[level[y][x]])) for x in range(N)] for y in range(N)]
    mean = sum(map(sum, extra)) / (N * N)
    patches = sum((sum(extra[(y + dy) % N][(x + dx) % N] for dx in range(-2, 3) for dy in range(-2, 3)) / 25 - mean) ** 2
                  for x in range(N) for y in range(N))
    lines = sum((sum(extra[k]) / N - mean) ** 2 + (sum(row[k] for row in extra) / N - mean) ** 2 for k in range(N))
    pale = [(x, y) for y in range(N) for x in range(N) if extra[y][x] > PALE]
    return patches + lines * 6 + sum(max(0, size - biggest) for size in _clumps(pale)) * 400


def settle(t):
    """A pixel that stands out on its own takes the colour of the neighbour nearest it in
    brightness."""
    for x, y in check.lone(t.p):
        near = [t.get(x + dx, y + dy) for dx, dy in check.AROUND]
        t.set(x, y, min(near, key=lambda c: abs(lum(c) - lum(t.get(x, y)))))
    return t


def even(name, level):
    """A tile of `level` with grain and stains, from whichever of many layouts of them shows
    its tiles least."""
    best = None
    for attempt in range(250):
        t = Tile(name)
        t.rng.seed(f"craftmjne:terracotta:{name}:{attempt}")
        _stone(t, level)
        score = repetition(t, level)
        if best is None or score < best[0]:
            best = (score, t)
    return settle(best[1])


def arch():
    level = [[FACE] * N for _ in range(N)]
    # the pointed niche: where it starts on each row
    inside = {2: (7, 8), 3: (6, 9), 4: (5, 10), 5: (4, 11)}
    inside.update({y: (3, 12) for y in range(6, 14)})
    _sink(level, {(x, y) for y, (a, b) in inside.items() for x in range(a, b + 1)})
    # the fan stands proud inside the niche: the left half, mirrored (D a cut, L a petal)
    for j, row in enumerate(FAN):
        for i, mark in enumerate(row + row[::-1]):
            if mark != ".":
                level[7 + j][3 + i] = CUT if mark == "D" else (LIP if j < 3 else LIP - 1)
    level[0], level[1] = [LIP] * N, [RAISED] * N  # the cap
    level[14], level[15] = [LIP] * N, [2] * N  # the ledge
    return even("arch", level)


def panel():
    level = [[FACE] * N for _ in range(N)]
    _sink(level, {(x, y) for x in range(3, 13) for y in range(3, 13)})
    hexagon = [(6, 5), (7, 5), (8, 5), (9, 5), (5, 6), (10, 6), (4, 7), (11, 7),
               (4, 8), (11, 8), (5, 9), (10, 9), (6, 10), (7, 10), (8, 10), (9, 10),
               (6, 7), (7, 7), (8, 7), (9, 7)]  # and the slot across its middle
    for y in range(6, 10):  # the boss inside the hexagon stands proud
        for x in range(5, 11):
            level[y][x] = RAISED
    for x, y in hexagon:
        level[y][x] = CUT
    for x, y in hexagon:
        if (x, y + 1) not in hexagon:
            level[y + 1][x] = LIP
    for x in (0, 15):  # half a groove each side, whole between two blocks
        for y in range(3, 13):
            level[y][x] = 2
    level[0], level[1] = [LIP] * N, [3] * N
    level[14], level[15] = [3] * N, [1] * N
    return even("panel", level)


# The top and bottom: polished flat, like polished andesite. Each string is a row of the face, a
# step up (+) or down (-) from its own shade, in sideways streaks.
POLISH = [
    "..--...+++....", "++....---.....", "......+....--.", "..---.....++..", ".+++...--.....",
    "......++..---.", "--....--......", "...++......++.", "..---..+++....", "++.........--.",
    "....--...++...", ".++.....--....", "......---..++.", "..--.++.......",
]


def cap():
    t = Tile("carving:cap")
    level = [[FACE - 1] * N for _ in range(N)]
    for y, row in enumerate(POLISH):
        for x, mark in enumerate(row):
            level[y + 1][x + 1] += (mark == "+") - (mark == "-")
    for k in range(N):  # a thin bevel: lit top and left, shaded foot and right
        level[0][k] = level[k][0] = LIP - 1
        level[15][k] = level[k][15] = 3
    for y in range(N):
        for x in range(N):
            t.set(x, y, tone(TONES[level[y][x]]))
    for x, y in ((3, 2), (9, 4), (5, 7), (12, 9), (2, 11), (8, 13)):  # the carvings' grey flecks
        for dx in (0, 1):
            t.set(x + dx, y, mix(t.get(x + dx, y), tone(STAIN), QUIET))
    return t


BLOCKS = {"carved_terracotta_arch": arch, "carved_terracotta_panel": panel, "carved_terracotta_cap": cap}
for _name, _paint in BLOCKS.items():
    texture(_name)(lambda t, paint=_paint: paint())


def sheet():
    s = preview.Sheet(900 + 202, 2 * 210 + 10)
    for k, paint in enumerate((arch, panel)):
        t = paint()
        s.blit(t, 10, 10 + k * 210, 12)
        s.cube(cap(), t, 225, 60 + k * 210, scale=3)
        for i in range(5):
            s.blit(t, 400 + i * 96, 110 + k * 96, 6, checker=False)
    s.blit(cap(), 900, 10, 12)
    out = os.path.join(ROOT, "docs", "carved-terracotta.png")
    s.save(out)
    return out


if __name__ == "__main__":
    for name, paint in BLOCKS.items():
        png.write(os.path.join(ROOT, "textures", "classic", name + ".png"), N, N, paint().p)
    print(sheet())
