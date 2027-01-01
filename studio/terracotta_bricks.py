"""Terracotta bricks in the carvings' colours and surface (carvings.py), on five plans: stone,
cracked, mossy, mud and classic brick. Mortar and moss keep their own colours
(shapes/ACCENTS.md). Every pixel is placed or grown here.

    python3 studio/terracotta_bricks.py     # textures/classic/terracotta_*.png and the sheet
"""
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import carvings
import png
import preview
from canvas import N, Tile, lum, rgb
from classic import texture
from stonework import PLAN

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# the approved large-course plan (stonework.PLAN, 0 seam to 6 lit) in the carvings' steps
STEP = {0: 1, 1: 2, 2: 4, 3: 6, 4: 6, 5: 7, 6: 8}
# two blocks over three, corners rounded: a seam (0), lit top (2), face (1), shaded foot (3)
MUD = [
    "2222220022222200",
    "2111113021111130",
    "1111111021111110",
    "1111111021111110",
    "1111111021111110",
    "1111113021111130",
    "3333330033333300",
    "0000000000000000",
    "2220022222002222",
    "1130211113021111",
    "1110211111021111",
    "1110211111021111",
    "1110211111021111",
    "1130211113021111",
    "3330033333003333",
    "0000000000000000",
]
MUD_STEP = {0: 2, 1: 6, 2: 8, 3: 4}
# jagged cracks, each a run of pixels
CRACKS = [[(3, 0), (3, 1), (4, 2), (4, 3), (5, 3), (6, 4)], [(11, 2), (10, 3), (10, 4), (11, 5), (12, 5)],
          [(2, 9), (3, 10), (3, 11), (2, 12)], [(11, 8), (11, 9), (12, 10), (12, 11), (13, 12), (13, 13)],
          [(5, 12), (6, 13), (6, 14)]]
MOSS = ("#525d39", "#5a6d41", "#627941", "#738552", "#7a8f55")
# where moss has taken hold: thick along the top, spilling down the seams
MOSS_ROWS = [
    "##.#####..####.#",
    ".#####.....###..",
    "..###......##...",
    "...##...........",
    "....#.........#.",
    "..............##",
    "#.............##",
    "##.....##.....##",
    "###...###.......",
    ".##....#........",
    ".......##.......",
    "........#.....#.",
    "...##.........##",
    "..####......####",
    "...##.......##..",
    "#...........#..#",
]
MORTAR = ("#8b6e67", "#a2867d", "#a9948d")  # the classic brick's own


PALE = 8  # this much brighter than the plan makes a pixel one of the pale ones
QUIET = 0.18  # the stain on the plainest walls, where any blotch is noticed
BIGGEST = 3  # pale pixels touching; a bigger clump is what the eye picks out in a wall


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
    extra = [[lum(t.get(x, y)) - lum(carvings.tone(carvings.TONES[level[y][x]])) for x in range(N)] for y in range(N)]
    mean = sum(map(sum, extra)) / (N * N)
    patches = sum((sum(extra[(y + dy) % N][(x + dx) % N] for dx in range(-2, 3) for dy in range(-2, 3)) / 25 - mean) ** 2
                  for x in range(N) for y in range(N))
    lines = sum((sum(extra[k]) / N - mean) ** 2 + (sum(row[k] for row in extra) / N - mean) ** 2 for k in range(N))
    pale = [(x, y) for y in range(N) for x in range(N) if extra[y][x] > PALE]
    return patches + lines * 6 + sum(max(0, size - biggest) for size in _clumps(pale)) * 400


def _paint(name, level, stain=0.45):
    """Grain and stains as on the carvings, from whichever of many layouts of them repeats least."""
    best = None
    for attempt in range(250):
        t = Tile("terracotta:" + name)
        t.rng.seed(f"craftmjne:terracotta:{name}:{attempt}")
        carvings._stone(t, level, stain)
        score = repetition(t, level, 2 if stain == QUIET else BIGGEST)
        if best is None or score < best[0]:
            best = (score, t)
    return best[1]


def _seams(t):
    """Redraws the main seams as one unbroken dark line, which grain and stains had broken up."""
    for y, row in enumerate(PLAN):
        for x, ch in enumerate(row):
            if ch == "0":
                t.set(x, y, carvings.tone(carvings.TONES[1]))
    return t


def _large():
    return [[STEP[int(ch)] for ch in row] for row in PLAN]


def stone_bricks():
    return _seams(_paint("stone", _large(), QUIET))


def cracked_bricks():
    level = _large()
    cut = {p for crack in CRACKS for p in crack}
    for x, y in cut:
        level[y][x] = carvings.CUT
    for x, y in cut:  # the lip beside each crack catches the light
        if (x + 1, y) not in cut and x < 14 and 3 < level[y][x + 1] < 8:
            level[y][x + 1] = 7
    return _seams(_paint("cracked", level))


def mossy_bricks():
    t = _seams(_paint("mossy", _large()))
    greens = [rgb(h) for h in MOSS]
    for y, row in enumerate(MOSS_ROWS):
        for x, mark in enumerate(row):
            if mark != "#":
                continue
            # lit on its upper edge, dark where it ends, and darker in the seams it sits in
            above, below = MOSS_ROWS[(y - 1) % N][x] == "#", MOSS_ROWS[(y + 1) % N][x] == "#"
            k = 3 if not above else (1 if not below else 2)
            k = k + t.rng.choice([1, 1, 0, -1, -1])
            if t.rng.random() < 0.18:
                k += 2
            if PLAN[y][x] in "01":
                k -= 1
            t.set(x, y, greens[max(0, min(4, k))])
    return t


def mud_bricks():
    return _paint("mud", [[MUD_STEP[int(ch)] for ch in row] for row in MUD], QUIET)


def bricks():
    level = [[6] * N for _ in range(N)]
    mortar = set()
    for course in range(4):
        top = course * 4
        joints = (3, 11) if course % 2 == 0 else (7, 15)
        for x in range(N):
            level[top][x], level[top + 1][x], level[top + 2][x] = 7, 6, 4
            mortar.add((x, top + 3))
        for j in joints:
            for dy in range(3):
                mortar.add((j, top + dy))
                level[top + dy][(j + 1) % N] = (8, 7, 5)[dy]
                level[top + dy][(j - 1) % N] = (6, 5, 4)[dy]
    t = _paint("brick", level)
    for x, y in sorted(mortar):
        t.set(x, y, rgb(MORTAR[(0 if (x // 3 + y) % 3 == 0 else 1) if y % 4 == 3 else 2]))
    return t


BLOCKS = {"terracotta_stone_bricks": stone_bricks, "terracotta_cracked_bricks": cracked_bricks,
          "terracotta_mossy_bricks": mossy_bricks, "terracotta_mud_bricks": mud_bricks, "terracotta_bricks": bricks}
for _name, _paint_one in BLOCKS.items():
    texture(_name)(lambda t, paint=_paint_one: paint())


def sheet():
    import shapes
    s = preview.Sheet(192 + 192 + 120 + 70, len(BLOCKS) * 210 + 10)
    for k, paint in enumerate(BLOCKS.values()):
        t, y = paint(), 10 + k * 210
        shapes.number(s, k + 1, 8, y + 4)
        s.blit(t, 40, y, 12)
        for j in range(3):
            for i in range(3):
                s.blit(t, 250 + i * 64, y + j * 64, 4, checker=False)
        s.cube(t, t, 462, y + 60, scale=3)
    out = os.path.join(ROOT, "docs", "terracotta-bricks.png")
    s.save(out)
    return out


if __name__ == "__main__":
    for name, paint in BLOCKS.items():
        png.write(os.path.join(ROOT, "textures", "classic", name + ".png"), N, N, paint().p)
    print(sheet())
