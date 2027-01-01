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
from canvas import N, Tile, lum, mix, rgb
from classic import texture
from forge import DIGITS
from vanilla_palettes import PLANKS

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WOODS = list(PLANKS)
BLACK = (0, 0, 0, 255)
FLOOR = 56  # and the least average brightness, so a dark wood's shadows don't turn black
SPREAD = 68  # the least difference in brightness a wood's colours are painted with


def shades(wood):
    """Nine levels. 3 to 8 are the wood's own plank colours, dark to light; 0 to 2 are the same
    wood in shadow, as the plank colours alone are too close together to give any depth."""
    own = [rgb(h) for h in PLANKS[wood]]
    span = lum(own[-1]) - lum(own[0])
    if span < SPREAD:  # or the grain can't be seen at all
        middle = sum(map(lum, own)) / len(own)
        grow = min(1.7, SPREAD / span)
        own = [tuple(max(0, min(255, round(v + (lum(c) - middle) * (grow - 1)))) for v in c[:3]) + (255,) for c in own]
    lift = round(max(0, FLOOR - sum(map(lum, own)) / len(own)))
    own = [tuple(min(255, v + lift) for v in c[:3]) + (255,) for c in own]
    shadow = [mix(own[0], BLACK, k) for k in (0.42, 0.27, 0.13)]
    return shadow + [own[round(k / 5 * (len(own) - 1))] for k in range(6)]


# Grain, as on the planks: short dashes a step up or down, running along each board. Read at
# any offset, so one string does for every board.
GRAIN = "0001110000--000011000---00100011"


def _grain(level, along, across):
    mark = GRAIN[(along + across * 7) % len(GRAIN)]
    if mark == "1":
        return min(8, level + 1)
    return max(0, level - 1) if mark == "-" else level


def _panel(t, c):
    """Three boards lying across, deep inside the frame."""
    for y in range(3, 13):
        for x in range(3, 13):
            if y in (6, 10):
                level = 2
            else:
                level = _grain(4 if y in (7, 11) else 3, x, y)
            # the frame's shadow falls along the top and left
            if y == 3 or x == 3:
                level = 1
            elif y == 4 or x == 4:
                level = max(2, level - 1)
            t.set(x, y, c[level])


def _brace(t, c, rising):
    """One board of the cross, three pixels thick: lit edge, face, shaded edge, then the shadow
    it throws on whatever is behind it."""
    for x in range(3, 13):
        middle = 15 - x if rising else x
        along = 12 - x if rising else x
        for dy, level in [(-1, 8), (0, 7), (1, 5), (2, 1)]:
            y = middle + dy
            if not 3 <= y <= 12:
                continue
            if dy == 0:  # grain on the face only, so both edges stay crisp
                level = _grain(level, along, 1 + 2 * rising)
            t.set(x, y, c[level])


def _frame(t, c):
    """Four boards with mitred corners, lit from the top left: a bright outer edge, the face,
    and the side that turns down into the crate."""
    top = (8, 7, 5)
    left = (8, 6, 4)
    bottom = (2, 5, 7)  # from the outside in: the inner lip catches the light
    right = (2, 4, 5)
    for y in range(N):
        for x in range(N):
            depth = min(x, y, N - 1 - x, N - 1 - y)
            if depth > 2:
                continue
            if depth == y:
                level, along = top[depth], x
            elif depth == N - 1 - y:
                level, along = bottom[depth], x + 5
            elif depth == x:
                level, along = left[depth], y + 9
            else:
                level, along = right[depth], y + 14
            t.set(x, y, c[_grain(level, along, depth) if depth == 1 else level])
    # the mitre joints
    for k in range(3):
        for x, y in [(k, k), (15 - k, k), (k, 15 - k), (15 - k, 15 - k)]:
            t.set(x, y, c[3 if k else 4])
    # nail heads: a glint and its shadow
    for x, y in [(1, 1), (14, 1), (1, 14), (14, 14)]:
        t.set(x, y, c[2])
        t.set(x - 1 if x > 8 else x + 1, y, c[8])


def crossed(wood):
    t, c = Tile(f"crate:{wood}"), shades(wood)
    _panel(t, c)
    _brace(t, c, rising=True)
    _brace(t, c, rising=False)
    # a nail where the two cross
    t.set(7, 7, c[8])
    t.set(8, 8, c[2])
    _frame(t, c)
    _knots(t, c)
    return t


# Knots and short cracks, as (x, y, level): on the frame and on what shows of the panel.
KNOTS = [(5, 1, 3), (6, 1, 4), (1, 9, 4), (1, 10, 3), (10, 14, 3), (11, 14, 2), (14, 5, 2), (14, 6, 3),
         (4, 8, 1), (11, 7, 1), (11, 8, 2), (7, 12, 1)]


def _knots(t, c):
    for x, y, level in KNOTS:
        t.set(x, y, c[level])
        if y < 3:  # a light fleck beside the ones along the top
            t.set(x + 2, y, c[8])


# Bamboo is canes, not sawn boards: round across, with a pale band and a dark line at each joint.
def _cane(t, c, cells, round_, joints):
    """`cells` is (x, y, along, across) for each pixel of a cane; `round_` is the level across it."""
    for x, y, along, across in cells:
        level = round_[across]
        if along in joints:
            level = min(8, level + 2)
        elif along - 1 in joints:
            level = max(0, level - 2)
        t.set(x, y, c[level])


def bamboo(wood="bamboo"):
    t, c = Tile(f"crate:{wood}"), shades(wood)
    # upright canes behind, deep in shadow
    for x in range(3, 13):
        cane, across = divmod(x - 3, 2)
        _cane(t, c, [(x, y, y, across) for y in range(3, 13)], (3, 1), [(5, 10, 7, 4, 9)[cane]])
        for y in range(3, 13):
            if y == 3 or x == 3:
                t.set(x, y, c[1])
    for rising in (True, False):
        for x in range(3, 13):
            middle = 15 - x if rising else x
            for dy, across in [(-1, 0), (0, 1), (1, 2), (2, 3)]:
                y = middle + dy
                if not 3 <= y <= 12:
                    continue
                if across == 3:
                    t.set(x, y, c[1])
                else:
                    _cane(t, c, [(x, y, x, across)], (8, 7, 5), [] if rising else [5])
    # the frame: four poles, lit from the top left
    _cane(t, c, [(x, y, x, y) for x in range(N) for y in range(3)], (8, 7, 5), [6])
    _cane(t, c, [(x, 13 + k, x, k) for x in range(N) for k in range(3)], (6, 5, 3), [10])
    _cane(t, c, [(k, y, y, k) for y in range(3, 13) for k in range(3)], (8, 6, 4), [8])
    _cane(t, c, [(13 + k, y, y, k) for y in range(3, 13) for k in range(3)], (6, 5, 3), [6])
    # lashed at the corners
    for x0, y0 in [(0, 0), (13, 0), (0, 13), (13, 13)]:
        for k in range(3):
            t.set(x0 + k, y0 + k, c[2])
            t.set(x0 + 2 - k, y0 + k, c[3])
        t.set(x0 + 1, y0 + 1, c[8])
    return t


def crate(wood):
    return bamboo() if wood == "bamboo" else crossed(wood)


def _register(wood):
    texture(wood + "_crate")(lambda t: crate(wood))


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
    tiles = [crate(w) for w in WOODS]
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
        png.write(os.path.join(ROOT, "textures", "classic", wood + "_crate.png"), N, N, crate(wood).p)
    print(sheet())
