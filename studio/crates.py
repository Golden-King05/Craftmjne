"""Wooden crates, one per wood, in that wood's plank colours. A crate is framed on purpose, so
here the block's edges are meant to show.

    python3 studio/crates.py      # the sheet, and textures/classic/<wood>_crate.png
"""
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import palettes
import png
import preview
from canvas import N, Tile, lum, mix, rgb
from classic import texture
from forge import DIGITS
from vanilla_palettes import PLANKS

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
WOODS = list(PLANKS)
MOD_WOODS = ["red_cedar"]  # the owner's, made beside the others but kept off the sheet
BLACK = (0, 0, 0, 255)


def shades(wood):
    """Nine levels. 3 to 8 are the wood's own plank colours, dark to light; 0 to 2 are the same
    wood in shadow, as the plank colours alone are too close together to give any depth."""
    # a wood the game does not have, such as red cedar, comes from the palettes
    own = [rgb(h) for h in PLANKS[wood]] if wood in PLANKS else palettes.colours("wood/" + wood)
    shadow = [mix(own[0], BLACK, k) for k in (0.42, 0.27, 0.13)]
    levels = shadow + [own[round(k / 5 * (len(own) - 1))] for k in range(6)]
    return as_oak(levels) if wood == "bamboo" else levels


def as_oak(levels):
    """Bamboo's own colours change hue more than they change brightness, so the crate's grain
    and shadows vanished in them. It keeps its yellow and takes oak's steps of light and dark."""
    oak, middle = shades("oak"), levels[5]
    grey = (round(lum(middle)),) * 3 + (255,)
    middle = mix(middle, grey, 0.2)  # a little quieter, as a full face of it glared
    scale = lum(levels[8]) / lum(oak[8])  # its lightest stays its lightest, so nothing clips
    return [tuple(min(255, round(v * lum(oak[k]) * scale / lum(middle))) for v in middle[:3]) + (255,) for k in range(9)]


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
    _frame(t, c)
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
    s = preview.Sheet(4 * cw + 10, ((len(tiles) + 3) // 4) * ch + 10)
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
    for wood in WOODS + MOD_WOODS:
        png.write(os.path.join(ROOT, "textures", "classic", wood + "_crate.png"), N, N, crossed(wood).p)
    print(sheet())
