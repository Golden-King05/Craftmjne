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
    """Seven steps, dark to light, built on the wood's own colours. Some woods barely vary, so
    the two darkest are deepened and the lightest lifted, or the shading wouldn't show."""
    own = [rgb(h) for h in PLANKS[wood]]
    pick = lambda f: own[round(f * (len(own) - 1))]
    white = (255, 255, 255, 255)
    return [mix(pick(0), BLACK, 0.45), mix(pick(0), BLACK, 0.22), pick(0), pick(0.25),
            pick(0.65), pick(1), mix(pick(1), white, 0.18)]


def _panel(t, c):
    """Boards lying across, set well back: darker than anything in front of them."""
    for y in range(3, 13):
        for x in range(3, 13):
            level = 1 if y in (5, 9) else 2
            if level == 2 and (x * 5 + y * 3) % 11 == 0:
                level = 3
            if y == 3 or x == 3:  # under the frame
                level = max(0, level - 1)
            t.set(x, y, c[level])


def _brace(t, c, rising):
    """One arm of the cross, three pixels thick: lit edge, face, shaded edge, then the shadow
    it throws on whatever is behind."""
    for x in range(3, 13):
        middle = 15 - x if rising else x
        for dy, level in [(-1, 6), (0, 4), (1, 3), (2, 0)]:
            if 3 <= middle + dy <= 12:
                t.set(x, middle + dy, c[level])


def _frame(t, c):
    """A three-pixel frame with mitred corners, lit from the top left, a nail in each corner."""
    top, left = (5, 4, 2), (5, 4, 2)       # outside edge, face, inside edge
    bottom, right = (1, 3, 5), (1, 3, 5)
    for y in range(N):
        for x in range(N):
            depth = min(x, y, N - 1 - x, N - 1 - y)
            if depth > 2:
                continue
            if depth == y:
                level = top[depth]
            elif depth == x:
                level = left[depth]
            elif depth == N - 1 - y:
                level = bottom[depth]
            else:
                level = right[depth]
            if depth == 0 and (x == 0 or y == 0) and x < 15 and y < 15:
                level = 6
            t.set(x, y, c[level])
    for x, y in [(1, 1), (14, 1), (1, 14), (14, 14)]:
        t.set(x, y, c[0])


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
