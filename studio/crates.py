"""Wooden crates, one per wood, in that wood's plank colours. A crate is framed on purpose, so
here the block's edges are meant to show.

    python3 studio/crates.py      # the sheet, and textures/classic/<wood>_crate.png
"""
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import png
import preview
from canvas import N, Tile, mix, rgb
from classic import texture
from forge import DIGITS
from vanilla_palettes import PLANKS

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WOODS = list(PLANKS)
BLACK = (0, 0, 0, 255)


def shades(wood):
    """Seven levels, dark to light, all of them the wood's own plank colours: 0 and 1 are seams,
    2 to 6 the grain. Nothing mixed with black or white, as that is what looked foreign."""
    own = [rgb(h) for h in PLANKS[wood]]
    return [own[round(k / 6 * (len(own) - 1))] for k in range(7)]


# Built like the planks: boards of short grain dashes between one-pixel seams, placed by hand.
RAIL_TOP = ["6665555666655566", "5444455554444455", "1111111111111111"]
RAIL_FOOT = ["1111111111111111", "5556666555566655", "3322223333222233"]
# the posts between the rails, read top to bottom: outer edge, face, seam
POST_LEFT = ["6655566655", "4455544454", "1111111111"]
POST_RIGHT = ["1111111111", "5444555444", "3323332233"]
# three boards lying across, set back and so two steps darker than the frame
PANEL = ["2222111222", "1112222111", "2211112222", "0000000000", "2222221111",
         "1122212222", "0000000000", "1112222222", "2221111222", "1111222111"]
# the grain along a brace, from its high end to its low end
BRACE_LIGHT = "6655566655"
BRACE_BODY = "4455444554"


def _stamp(t, c, rows, x0, y0):
    for j, row in enumerate(rows):
        for i, level in enumerate(row):
            t.set(x0 + i, y0 + j, c[int(level)])


def _braces(t, c):
    """Two boards crossing, each two pixels wide with a seam down both sides. The second lies
    on top of the first."""
    for rising in (True, False):
        for k in range(10):
            y = 3 + k
            # where this row's brace starts: its two pixels, mirrored for the rising one
            for dx, level in [(-1, 0), (0, int(BRACE_LIGHT[k])), (1, int(BRACE_BODY[k])), (2, 0)]:
                x = k + dx
                x = 12 - x if rising else 3 + x
                if 3 <= x <= 12:
                    t.set(x, y, c[level])


def crossed(wood):
    t, c = Tile(f"crate:{wood}"), shades(wood)
    _stamp(t, c, PANEL, 3, 3)
    _braces(t, c)
    _stamp(t, c, RAIL_TOP, 0, 0)
    _stamp(t, c, RAIL_FOOT, 0, 13)
    for x, column in enumerate(POST_LEFT):
        _stamp(t, c, list(column), x, 3)
    for x, column in enumerate(POST_RIGHT):
        _stamp(t, c, list(column), 13 + x, 3)
    # a nail where each rail meets a post
    for x, y in [(1, 1), (14, 1), (1, 14), (14, 14)]:
        t.set(x, y, c[1])
    return t


def _register(wood):
    texture(wood + "_crate")(lambda t: crossed(wood))


for _wood in WOODS:
    _register(_wood)


def _number(s, n, x, y):
    for k, digit in enumerate(str(n)):
        for j, line in enumerate(DIGITS[int(digit)].split("/")):
            for i, ch in enumerate(line):
                if ch == "#":
                    for dy in range(4):
                        for dx in range(4):
                            s.px(x + k * 16 + i * 4 + dx, y + j * 4 + dy, (235, 235, 240, 255))


def sheet():
    DIGITS.update({0: "###/#.#/#.#/#.#/###", 6: "###/#../###/#.#/###", 7: "###/..#/..#/.#./.#.",
                   8: "###/#.#/###/#.#/###", 9: "###/#.#/###/..#/###"})
    tiles = [crossed(w) for w in WOODS]
    cw, ch = 128 + 12 + 64 + 30, 128 + 38
    s = preview.Sheet(4 * cw + 10, 3 * ch + 10)
    for k, t in enumerate(tiles):
        x, y = 14 + (k % 4) * cw, 10 + (k // 4) * ch
        _number(s, k + 1, x, y)
        s.blit(t, x, y + 26, 8)
        s.cube(t, t, x + 140, y + 56)
    out = os.path.join(ROOT, "docs", "classic-crates.png")
    s.save(out)
    return out


if __name__ == "__main__":
    os.makedirs(os.path.join(ROOT, "textures", "classic"), exist_ok=True)
    for wood in WOODS:
        png.write(os.path.join(ROOT, "textures", "classic", wood + "_crate.png"), N, N, crossed(wood).p)
    print(sheet())
