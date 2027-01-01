"""One row a wood: bark as a wall, the cut end, planks, leaves and a small tree.
python3 studio/woods_sheet.py"""
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import preview
import woods
from forge import DIGITS

DIGITS[6] = "###/#../###/#.#/###"
DIGITS[7] = "###/..#/..#/.#./.#."
DIGITS[8] = "###/#.#/###/#.#/###"
DIGITS[9] = "###/#.#/###/..#/###"
# L leaves, T trunk
TREE = [".LLL.", "LLLLL", "LLTLL", "..T..", "..T..", "..T.."]


def wall(s, tile, x0, y0, scale=3, n=3):
    for j in range(n):
        for i in range(n):
            s.blit(tile, x0 + i * 16 * scale, y0 + j * 16 * scale, scale, checker=False)


def render(rows, out):
    """`rows` is (side, top, planks, leaves) for each numbered row."""
    row = 204
    s = preview.Sheet(50 + 160 * 4 + 180, row * len(rows) + 16)
    for k, (side, top, planks, leaves) in enumerate(rows):
        y = 16 + k * row
        for j, line in enumerate(DIGITS[k + 1].split("/")):
            for i, ch in enumerate(line):
                if ch == "#":
                    for dy in range(6):
                        for dx in range(6):
                            s.px(12 + i * 6 + dx, y + 60 + j * 6 + dy, (235, 235, 240, 255))
        wall(s, side, 50, y)
        s.blit(top, 210, y + 8, 8)
        wall(s, planks, 370, y)
        wall(s, leaves, 530, y)
        for j, line in enumerate(TREE):
            for i, ch in enumerate(line):
                if ch != ".":
                    s.blit(side if ch == "T" else leaves, 690 + i * 32, y + j * 32 - 2, 2, checker=False)
    s.save(out)
    print(out)


def main():
    out = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "docs", "classic-woods.png")
    render([woods.tiles(name) for name in woods.ORDER], out)


def kinds():
    """Every kind of leaf as an enlarged 3x3 wall, which is where a repeat shows."""
    names = list(woods.WEARS)
    side = 3 * 16 * 4
    s = preview.Sheet(4 * (side + 16) + 16, ((len(names) + 3) // 4) * (side + 34) + 8)
    for k, name in enumerate(names):
        x, y = 16 + (k % 4) * (side + 16), 8 + (k // 4) * (side + 34)
        for j, line in enumerate(DIGITS[k + 1].split("/")):
            for i, ch in enumerate(line):
                if ch == "#":
                    for dy in range(4):
                        for dx in range(4):
                            s.px(x + i * 4 + dx, y + j * 4 + dy, (235, 235, 240, 255))
        wall(s, woods.T["leaves" if name == "oak" else name + "_leaves"](), x, y + 24, scale=4)
    out = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "docs", "classic-leaves.png")
    s.save(out)
    print(out)


if __name__ == "__main__":
    main()
    kinds()
