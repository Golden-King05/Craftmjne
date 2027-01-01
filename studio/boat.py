"""The red cedar boat: the entity skin and the item.

    python3 studio/boat.py      # textures/custom/red_cedar/boat/

The skin is 128x64, laid out for the game's own boat model: each box is (where its pieces start,
width, height, depth), unfolded the usual way. Only the layout is the game's; the planks are ours.
"""
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import png
from canvas import CLEAR, N, Tile, rgb
from doors import METAL, WOOD

OUT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "textures", "custom", "red_cedar", "boat")
W, H = 128, 64

# name: (u, v, width, height, depth)
HULL = {
    "floor": (0, 0, 28, 16, 3),
    "stern": (0, 19, 18, 6, 2),
    "bow": (0, 27, 16, 6, 2),
    "right": (0, 35, 28, 6, 2),
    "left": (0, 43, 28, 6, 2),
}
PADDLES = {"left_paddle": 0, "right_paddle": 20}  # each a shaft and a blade, starting at (62, v)


def faces(u, v, w, h, d):
    """{face: (x, y, width, height)} of one unfolded box."""
    return {"top": (u + d, v, w, d), "bottom": (u + d + w, v, w, d),
            "west": (u, v + d, d, h), "north": (u + d, v + d, w, h),
            "east": (u + d + w, v + d, d, h), "south": (u + 2 * d + w, v + d, w, h)}


class Skin:
    def __init__(self):
        self.p = [CLEAR] * (W * H)

    def set(self, x, y, level):
        self.p[y * W + x] = rgb("#" + WOOD[max(0, min(9, level))])

    def planks(self, rect, seed, deep=0, board=3):
        """Boards lying across: lit top edge, face, dark seam, with grain in dashes and now
        and then a butt joint. `deep` darkens a face that is inside the boat."""
        x0, y0, w, h = rect
        for y in range(h):
            row = y % board
            course = (y // board + seed) % 5
            for x in range(w):
                level = (7, 6, 3)[row] if board == 3 else (7, 6, 5, 3)[row]
                grain = (x + course * 7 + row * 3) % 11
                if row != board - 1:
                    level += -1 if grain < 3 else 1 if grain in (6, 7) else 0
                joint = (course * 9 + 5) % 17
                if w > 8 and x % 17 == joint:
                    level = 3
                elif w > 8 and x % 17 == (joint + 1) % 17 and row == 0:
                    level = 8
                self.set(x0 + x, y0 + y, level - deep)

    def end(self, rect, deep=0):
        """The cut end of a board."""
        x0, y0, w, h = rect
        for y in range(h):
            for x in range(w):
                self.set(x0 + x, y0 + y, (5, 4, 3)[y % 3] - deep)

    def rim(self, rect):
        """The top of a wall, where hands go: the lightest wood."""
        x0, y0, w, h = rect
        for y in range(h):
            for x in range(w):
                step = -1 if (x * 5 + y * 3) % 13 < 3 else 0
                self.set(x0 + x, y0 + y, (9, 7)[y % 2] + step)


def skin():
    s = Skin()
    for k, (name, box) in enumerate(HULL.items()):
        f = faces(*box)
        if name == "floor":
            s.planks(f["north"], 1, board=4)  # the boards inside
            s.planks(f["south"], 3, deep=2, board=4)  # the keel side, in the water
            for face in ("top", "bottom", "west", "east"):
                s.end(f[face])
        else:
            s.planks(f["north"], k)
            s.planks(f["south"], k + 2, deep=1)
            s.rim(f["top"])
            s.end(f["bottom"], 2)
            s.end(f["west"])
            s.end(f["east"], 1)
    s.rim((34, 27, 2, 2))  # four pixels the game's own skins fill beside the bow
    for v in PADDLES.values():
        shaft, blade = faces(62, v, 2, 2, 18), faces(62, v, 1, 6, 7)
        for rect in shaft.values():
            x0, y0, w, h = rect
            for y in range(h):
                for x in range(w):
                    along = x + y
                    s.set(x0 + x, y0 + y, 8 - (along % 7 < 2) - (x % 2 if w == 4 else y % 2 if h == 2 else 0))
        for face, (x0, y0, w, h) in blade.items():
            for y in range(h):
                for x in range(w):
                    # wet and darker toward the tip, with a lit edge round it
                    edge = y in (0, h - 1) or x in (0, w - 1)
                    tip = x < w // 2 if face in ("west", "east") else False
                    s.set(x0 + x, y0 + y, (8 if edge else 6) - (2 if tip else 0))
    return s.p


# The item: an open boat lying corner to corner, seen from above its near side, with a paddle
# across it. '.' clear, digits wood.
ITEM = (
    "........11111...",
    ".11....1999991..",
    "1881..199222981.",
    "1791.1992223881.",
    ".11919966233881.",
    "..1199226633861.",
    "..1919223668841.",
    ".1992193338861..",
    "19966219388641..",
    "1922663198641...",
    "199236681941....",
    "16993388619111..",
    "146888864119981.",
    ".14686641.17881.",
    "..146441...17751",
    "...1411.....111.",
)


def item():
    t = Tile("boat:item")
    t.p = [rgb("#" + WOOD[int(c)]) if c not in ". " else CLEAR for row in ITEM for c in row]
    return t


def main():
    os.makedirs(OUT, exist_ok=True)
    png.write(os.path.join(OUT, "red_cedar_boat_entity.png"), W, H, skin())
    png.write(os.path.join(OUT, "red_cedar_boat.png"), N, N, item().p)


if __name__ == "__main__":
    main()
