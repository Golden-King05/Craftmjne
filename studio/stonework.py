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
from canvas import N, Tile, lum, rgb, scatter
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
    # stone/breccia (a mod's rock, palettes/custom.json); step 5 is eased so no fragment glares
    "breccia": dict(ramp=("#564733", "#6b543b", "#7a6854", "#8a7154", "#997954", "#a28560", "#b99c71"),
                    dark=8, light=6, deep=1),
}


# Depth comes from many near shades in small pieces, not from bright clumps. Granite's big top
# block is placed by hand (rows 1 to 4, from column 1): a and b shade, c and d face, e and p
# pink, g greyish.
GRANITE_TONES = dict(a="#875c4b", b="#7f5646", c="#926251", d="#9f6b58", e="#a97764", p="#a57563", g="#9d766a")
GRANITE_TOP = ["dcpcddegdcdcd", "bcdagcddpccgd", "dgccdbpacddec", "cacdegcddcpcd"]
# The lower blocks' and andesite's patches: pairs of two different shades, as ((x, y), colour).
GRANITE_PAIRS = [((2, 10), "#a57563"), ((3, 10), "#9d766a"), ((4, 12), "#875c4b"), ((4, 13), "#7f5646"),
                 ((11, 10), "#9d766a"), ((11, 11), "#a97764"), ((13, 12), "#875c4b"), ((12, 12), "#7f5646")]
# cool and warm greys a small step above andesite's face (the two versions review preferred)
COOL, COOLER, WARM, WARMER = "#8f8f95", "#95959b", "#929090", "#989694"
ANDESITE_PAIRS = [((2, 1), COOL), ((3, 1), WARM), ((8, 2), WARMER), ((8, 3), COOL), ((12, 1), COOLER),
                  ((11, 1), WARM), ((5, 4), WARM), ((4, 4), COOLER), ((11, 4), COOL), ((2, 10), WARMER),
                  ((2, 11), COOL), ((12, 10), COOLER), ((11, 10), WARM), ((5, 13), COOL), ((4, 13), WARM),
                  ((10, 12), WARMER), ((10, 13), COOL)]
# breccia is broken rock cemented together: angular fragments, greyer (b) and paler (e)
BRECCIA_TONES = dict(b="#7a6854", c="#8a7154", d="#997954", e="#a28560")
BRECCIA_TOP = ["ddbbcdeddccdd", "dbbcddeedcbbd", "ccdeecddcbbdd", "cddeccbbddcee"]
BRECCIA_PAIRS = [((x, y), "#7a6854") for x, y in ((2, 9), (3, 9), (2, 10), (12, 12), (13, 12), (13, 11))] \
    + [((x, y), "#a28560") for x, y in ((5, 11), (4, 12), (5, 12), (10, 10), (11, 10))]
# the stones whose faces are placed by hand, and that take no spot dark enough to read as a hole
PLACED = {"granite": (GRANITE_TONES, GRANITE_TOP, GRANITE_PAIRS), "breccia": (BRECCIA_TONES, BRECCIA_TOP, BRECCIA_PAIRS)}
BIGGEST_PATCH = 3  # light pixels touching side by side; more reads as a blob


def _light_patches(t, cells, above):
    """The connected groups of `cells` brighter than `above`."""
    bright = {(x, y) for x, y in cells if lum(t.get(x, y)) > above}
    while bright:
        todo, patch = [bright.pop()], []
        while todo:
            x, y = todo.pop()
            patch.append((x, y))
            for q in ((x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)):
                if q in bright:
                    bright.remove(q)
                    todo.append(q)
        yield sorted(patch)


def _break_up(t, face):
    """Any patch of light bigger than allowed gets a face-coloured pixel through its middle."""
    inside = [(x, y) for y in range(N) for x in range(N) if PLAN[y][x] in "34"]
    while True:
        big = [p for p in _light_patches(t, inside, lum(face) + 4) if len(p) > BIGGEST_PATCH]
        if not big:
            return
        for patch in big:
            middle = max(patch, key=lambda q: sum(abs(q[0] - x) + abs(q[1] - y) == 1 for x, y in patch))
            t.set(*middle, face)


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
    if stone in PLACED:
        tones, top, pairs = PLACED[stone]
        for j, row in enumerate(top):
            for i, tone in enumerate(row):
                t.set(1 + i, 1 + j, rgb(tones[tone]))
        for spot, colour in pairs:
            t.set(*spot, rgb(colour))
    if stone == "andesite":
        for spot, colour in ANDESITE_PAIRS:
            t.set(*spot, rgb(colour))
    if stone in PLACED:
        # nothing on a face or its shaded foot darker than this: darker spots read as holes
        for y in range(N):
            for x in range(N):
                # rows 7 and 15 are the seams, which stay dark and unbroken
                if y not in (7, 15) and x not in (7, 14, 15) and lum(t.get(x, y)) < lum(ramp[2]):
                    t.set(x, y, ramp[2])
    if stone in PLACED:
        for x in range(N):
            t.set(x, 7, ramp[1])
            t.set(x, 15, ramp[1])
    if stone != "diorite":
        _break_up(t, ramp[4])
    if stone == "andesite":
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
