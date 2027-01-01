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
    """Seven steps for the painter: an outline, then the wood's own colours from dark to light.
    The outline is its darkest colour deepened, as some woods barely vary."""
    own = [rgb(h) for h in PLANKS[wood]]
    pick = lambda f: own[round(f * (len(own) - 1))]
    return [mix(own[0], BLACK, 0.3), pick(0), pick(0.25), pick(0.5), pick(0.65), pick(0.85), pick(1)]


def _grain(t, x, y, level, c):
    """Short darker or lighter dashes along a board."""
    if t.rng.random() < 0.22:
        level += t.rng.choice([-1, 1])
    t.set(x, y, c[max(1, min(6, level))])


def _frame(t, c):
    """An outline, then a raised two-pixel frame lit from the top left, nailed at the corners."""
    for y in range(N):
        for x in range(N):
            edge = min(x, y, N - 1 - x, N - 1 - y)
            if edge == 0:
                t.set(x, y, c[0])
            elif edge < 3:
                across = min(y, N - 1 - y) <= min(x, N - 1 - x)  # top and bottom rails
                lit = (y if across else x) < 8
                level = (6 if edge == 1 else 5) if lit else (4 if edge == 2 else 3)
                _grain(t, x, y, level, c)
    for x, y in [(2, 2), (13, 2), (2, 13), (13, 13)]:
        t.set(x, y, c[0])
        t.set(x - 1, y - 1, c[6])


def _boards(t, c):
    """Upright boards set back inside the frame, in its shadow along the top and left."""
    for y in range(3, 13):
        for x in range(3, 13):
            level = {3: 4, 4: 3, 5: 2, 7: 4, 8: 3, 10: 4, 11: 3, 12: 2}.get(x, 1)
            if x in (6, 9):
                t.set(x, y, c[0 if y % 4 else 1])
                continue
            _grain(t, x, y, level - (2 if y == 3 else 0), c)


def framed(wood):
    t, c = Tile(f"crate:{wood}"), shades(wood)
    _frame(t, c)
    _boards(t, c)
    return t


def banded(wood):
    """The same, with a rail across the middle."""
    t, c = framed(wood), shades(wood)
    for x in range(3, 13):
        for y, level in [(6, 6), (7, 5), (8, 4), (9, 1)]:
            _grain(t, x, y, level, c) if y < 9 else t.set(x, y, c[1])
    for x in (4, 11):
        t.set(x, 7, c[0])
    return t


def braced(wood):
    """The same, with the corner-to-corner brace of a shipping crate."""
    t, c = framed(wood), shades(wood)
    for x in range(3, 13):
        y = 15 - x
        for dy, level in [(-1, 6), (0, 5), (1, 4), (2, 0)]:
            if 3 <= y + dy <= 12:
                t.set(x, y + dy, c[level])
    return t


def _register(wood):
    texture(wood + "_crate")(lambda t: framed(wood))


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
    tiles = [framed(w) for w in WOODS] + [banded("oak"), braced("oak")]
    cw, ch = 128 + 12 + 64 + 30, 128 + 38
    s = preview.Sheet(4 * cw + 10, 4 * ch + 10)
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
        png.write(os.path.join(ROOT, "textures", "classic", wood + "_crate.png"), N, N, framed(wood).p)
    print(sheet())
