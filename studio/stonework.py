"""Brick versions of granite, diorite and andesite: the large-course plan (one long block over
two, shapes/LAYOUTS.md) placed by hand, then each stone's own speckle and colours.

    python3 studio/stonework.py     # the sheet, and textures/classic/<stone>_bricks.png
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

GROUT = "#46473f"  # andesite's, a dark of the same greenish grey
# 0 the deepest seam, 3 and 4 the face, 6 the lit edge
PLAN = [
    "6655555555555520",
    "5444344443344310",
    "5433443334443320",
    "4434333443334320",
    "5333344333443310",
    "4322233222332210",
    "2221122112211210",
    "1110011001100110",
    "6555552055555552",
    "5443431054443431",
    "5334432053334432",
    "4433331044343321",
    "5334332053433431",
    "4322221043322221",
    "2211211022211121",
    "1100010011001100",
]
# Seven steps from the stone's own palette (stone/<name>); where it has nothing dark enough for a
# seam, a deeper shade of its darkest. The speckle is all from these steps: a single pebble in a
# colour of its own reads as a stray pixel.
STONES = {
    "granite": dict(ramp=("#4d352c", "#5f4034", "#7f5646", "#926251", "#9f6b58", "#a97764", "#b48877"),
                    dark=14, light=12, deep=2),
    "diorite": dict(ramp=("#606060", "#7b7b7b", "#8b8b8b", "#a4a2a2", "#bebfc1", "#cececf", "#e9e9e9"),
                    dark=14, light=12, deep=2),
    "andesite": dict(ramp=("#4c4c4c", "#626262", "#747474", "#7f7f7f", "#8a8a8e", "#979798", "#aaaba2"),
                     dark=13, light=12, deep=2),
}


# Granite's clumps as (x, y): two or three pixels each, so none reads as a stray. The top block
# is the big one and looked flat with the speckle alone.
GRANITE_PINK = [(2, 1), (9, 2), (13, 4), (5, 4), (11, 10)]
GRANITE_PALE = [(6, 2), (11, 1), (2, 11)]
GRANITE_MICA = [(3, 3), (7, 5), (11, 3), (12, 12)]
# Andesite's own greenish fleck, which plain stone brick never has, in short dashes.
ANDESITE_GREEN = [(2, 1), (3, 2), (8, 2), (10, 4), (5, 4), (13, 1), (1, 10), (2, 11), (10, 9), (13, 11), (4, 13), (11, 12)]


# andesite's light patches, a small step above its face; a cool grey, after green stood out
ANDESITE_LIGHT = ("#8f8f95", "#95959b")


def _clumps(t, level, spots, colour, shape=((0, 0), (1, 0))):
    """Colour `shape` at each spot, on the faces only."""
    for x, y in spots:
        cells = [((x + dx) % N, (y + dy) % N) for dx, dy in shape]
        if all(level[cy][cx] in (1, 2, 3, 4, 5) for cx, cy in cells):
            for cx, cy in cells:
                t.set(cx, cy, rgb(colour))


def brick(stone):
    look = STONES[stone]
    ramp = [rgb(h) for h in look["ramp"]]
    t = Tile(f"stonework:{stone}")
    level = [[int(ch) for ch in row] for row in PLAN]
    # speckle on the faces; the edges and seams keep the bricks' shape readable
    for count, step in ((look["dark"], -look["deep"]), (look["light"], 1)):
        for x, y in scatter(t.rng, count, gap=2.2):
            for dx, dy in ((0, 0), t.rng.choice([(1, 0), (0, 1)])):
                px, py = (x + dx) % N, (y + dy) % N
                if level[py][px] in (3, 4):
                    level[py][px] = max(1, min(5, level[py][px] + step))
    for y in range(N):
        for x in range(N):
            t.set(x, y, ramp[level[y][x]])
    if stone == "granite":
        _clumps(t, level, GRANITE_PINK, "#a57563", ((0, 0), (1, 0), (0, 1)))
        _clumps(t, level, GRANITE_PALE, "#9d766a")
        _clumps(t, level, GRANITE_MICA, "#5f4034", ((0, 0), (1, 1), (1, 0)))
    if stone == "andesite":
        for k, spot in enumerate(ANDESITE_GREEN):  # two shapes and two strengths, not a row of dots
            shape = ((0, 0), (1, 0)) if k % 3 else ((0, 0), (0, 1), (1, 1))
            _clumps(t, level, [spot], ANDESITE_LIGHT[k % 2], shape)
        # a clear grout: one unbroken dark line between the blocks
        for k in range(N):
            t.set(k, 7, rgb(GROUT))
            t.set(k, 15, rgb(GROUT))
        for k in range(7):
            t.set(15, k, rgb(GROUT))
            t.set(7, 8 + k, rgb(GROUT))
    return t


def _register(stone):
    texture(stone + "_bricks")(lambda t: brick(stone))


for _stone in STONES:
    _register(_stone)


def sheet():
    names = list(STONES)
    s = preview.Sheet(3 * 16 * 8 + 3 * 16 * 4 + 140, len(names) * 210 + 10)
    for k, name in enumerate(names):
        t = brick(name)
        y = 10 + k * 210
        s.blit(t, 10, y, 12)
        for j in range(3):
            for i in range(3):
                s.blit(t, 220 + i * 64, y + j * 64, 4, checker=False)
        s.cube(t, t, 440, y + 60, scale=3)
    out = os.path.join(ROOT, "docs", "classic-stonework.png")
    s.save(out)
    return out


if __name__ == "__main__":
    for stone in STONES:
        png.write(os.path.join(ROOT, "textures", "classic", stone + "_bricks.png"), N, N, brick(stone).p)
    print(sheet())
