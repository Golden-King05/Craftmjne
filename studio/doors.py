"""Red cedar doors, three designs, on the rules the game's doors share (docs/DOORS.md).

    python3 studio/doors.py      # textures/custom/red_cedar/door/

A door is 16x32 (a top and a bottom texture) and a 16x16 item.
"""
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import png
from canvas import CLEAR, N, Tile, rgb

OUT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "textures", "custom", "red_cedar", "door")

# 0 to 9: the cedar, deepest shadow to lit edge (1 to 7 are the owner's plank colours)
WOOD = "231b17 39312b 483932 5c433c 664a41 705246 7f5d4d 876451 97705d ab826c".split()
METAL = {"a": "3c3c3e", "b": "7c7a76", "c": "cec7b7"}
# how each column of a board is shaded, and the grain that runs down it: (column, from, length, step)
STREAKS = ((1, 2, 6, -1), (2, 14, 5, 1), (3, 22, 7, -1), (4, 5, 4, 1), (5, 17, 6, -1), (6, 27, 4, 1), (7, 9, 7, -1),
           (8, 1, 4, 1), (9, 20, 6, -1), (10, 11, 5, 1), (11, 25, 5, -1), (12, 3, 7, 1), (13, 15, 6, -1), (14, 8, 4, 1))


class Door:
    def __init__(self, base=5):
        self.g = [[base] * 16 for _ in range(32)]
        for x, y, length, step in STREAKS:
            for k in range(length):
                self.g[(y + k) % 32][x] += step

    def rect(self, x0, y0, x1, y1, level):
        for y in range(y0, y1 + 1):
            for x in range(x0, x1 + 1):
                self.g[y][x] = level

    def shift(self, x0, y0, x1, y1, step):
        """Lighter or darker, keeping the grain."""
        for y in range(y0, y1 + 1):
            for x in range(x0, x1 + 1):
                if isinstance(self.g[y][x], int):
                    self.g[y][x] = max(0, min(9, self.g[y][x] + step))

    def hole(self, x0, y0, x1, y1):
        """An opening cut through: shadow under its top edge's frame, a lit sill."""
        self.rect(x0, y0, x1, y1, ".")
        self.rect(x0, y0 - 1, x1, y0 - 1, 2)
        self.rect(x0, y1 + 1, x1, y1 + 1, 8)

    def panel(self, x0, y0, x1, y1):
        """Sunk into the door, with a raised field."""
        self.shift(x0, y0, x1, y1, -1)
        self.rect(x0, y0, x1, y0, 1)
        self.rect(x0, y0, x0, y1, 2)
        self.rect(x0 + 1, y1, x1, y1, 8)
        self.rect(x1, y0 + 1, x1, y1, 7)
        if x1 - x0 > 2 and y1 - y0 > 3:
            self.shift(x0 + 1, y0 + 2, x1 - 1, y1 - 2, 1)

    def frame(self):
        self.rect(0, 0, 15, 0, 8)
        self.rect(0, 0, 0, 31, 7)
        self.rect(15, 1, 15, 31, 2)
        self.rect(1, 31, 15, 31, 2)
        self.rect(1, 1, 14, 1, 6)

    def hardware(self, handle_y):
        for y in (4, 15, 26):  # hinges down the left edge
            self.rect(0, y, 0, y, "b")
            self.rect(0, y + 1, 0, y + 1, "a")
        self.rect(12, handle_y, 13, handle_y, "c")
        self.rect(12, handle_y + 1, 13, handle_y + 1, "b")
        self.rect(13, handle_y + 2, 13, handle_y + 2, 1)

    def tiles(self, name):
        def tile(rows, part):
            t = Tile(f"door:{name}:{part}")
            t.p = [CLEAR if v == "." else rgb("#" + (WOOD[v] if isinstance(v, int) else METAL[v])) for row in rows for v in row]
            return t
        return tile(self.g[:16], "top"), tile(self.g[16:], "bottom")


def craftsman():
    """Three tall lights over a ledge, two long panels below. The owner's pick: its shapes stay,
    and `shaded` only turns the light and dark up."""
    d = Door()
    d.frame()
    for x in (3, 7, 11):
        d.hole(x, 4, x + 1, 11)
    d.rect(1, 13, 14, 13, 9)
    d.rect(1, 14, 14, 14, 6)
    d.rect(1, 15, 14, 15, 1)
    for x in (3, 7, 11):  # the pegs under the ledge
        d.rect(x, 15, x + 1, 15, 6)
        d.rect(x, 16, x + 1, 16, 2)
    d.panel(3, 18, 6, 28)
    d.panel(9, 18, 12, 28)
    shaded(d)
    for y, (x0, levels) in enumerate(CORNER):
        for x, level in enumerate(levels, x0):
            d.g[y][x] = int(level)
    d.hardware(15)
    return d


# The lit top left corner, row by row as (first column, levels): grain along the head rail and
# down the stile, the joint where they meet, and the light falling off away from the corner.
CORNER = (
    (0, "999999888888"),
    (0, "9877889998877"),
    (0, "9766677766"),
    (0, "884467"),
    (0, "886"),
    (0, "886"),
    (0, "876"),
    (0, "875"),
    (0, "775"),
    (0, "766"),
    (0, "766"),
    (0, "776"),
)


def shaded(d):
    """Light from the top left: rounded uprights, deep shadow under the rails and the ledge, and
    the foot of the door falling away. Only steps lighter or darker, so no shape moves."""
    seams = [(x, y) for y, row in enumerate(d.g) for x, v in enumerate(row) if v == 1]
    d.shift(1, 1, 6, 2, 2)  # the head rail, fading from the lit corner
    d.shift(7, 1, 10, 2, 1)
    d.shift(12, 2, 14, 2, -1)
    d.shift(1, 3, 2, 11, 1)
    for x in (5, 9):  # each bar between two lights: lit side, shaded side
        d.shift(x, 4, x, 11, 2)
        d.shift(x + 1, 4, x + 1, 11, -2)
    d.shift(13, 3, 13, 11, -1)
    d.shift(14, 3, 14, 11, -2)
    d.shift(1, 12, 5, 12, 1)
    d.shift(12, 13, 14, 14, -1)  # the end of the ledge
    d.shift(1, 16, 14, 16, -1)  # what the ledge throws on the door, deepest just under it
    d.shift(1, 17, 14, 17, -2)
    d.shift(1, 18, 14, 18, -1)
    d.shift(1, 19, 2, 24, 2)
    d.shift(13, 19, 14, 28, -2)
    d.shift(7, 19, 7, 27, 2)  # the upright between the panels
    d.shift(8, 19, 8, 28, -2)
    for x0 in (3, 9):  # each panel: lit high on the left, in shade low on the right
        d.shift(x0 + 1, 20, x0 + 1, 23, 2)
        d.shift(x0 + 2, 20, x0 + 2, 21, 1)
        d.shift(x0 + 1, 25, x0 + 1, 27, -1)
        d.shift(x0 + 2, 23, x0 + 2, 27, -2)
    d.shift(1, 28, 2, 28, -1)
    d.shift(1, 29, 14, 29, -2)
    d.shift(1, 30, 14, 30, -2)
    # no black spots: a shadow goes no deeper than the darkest plank colour
    for y, row in enumerate(d.g):
        for x, v in enumerate(row):
            if v == 0 or (x, y) in seams:
                d.g[y][x] = 1


def tree():
    """Upright boards with a little cedar cut through them, and two battens."""
    d = Door()
    for x in (4, 8, 12):
        d.rect(x, 1, x, 30, 2)
        d.rect(x + 1, 1, x + 1, 30, 7)
    for x0, x1, y in ((7, 8, 4), (6, 9, 5), (7, 8, 6), (6, 9, 7), (5, 10, 8), (6, 9, 9), (5, 10, 10), (4, 11, 11)):
        d.rect(x0, y, x1, y, ".")
        d.rect(x0, y + 1, x1, y + 1, 8)
    d.rect(7, 12, 8, 13, ".")
    d.rect(7, 14, 8, 14, 8)
    for y in (19, 26):
        d.rect(1, y, 14, y, 8)
        d.rect(1, y + 1, 14, y + 1, 6)
        d.rect(1, y + 2, 14, y + 2, 1)
        for x in (2, 6, 10, 13):
            d.rect(x, y + 1, x, y + 1, "a")
    d.frame()
    d.hardware(16)
    return d


def lodge():
    """A four-pane window over a braced lower half, as on a barn."""
    d = Door()
    d.frame()
    for x in (3, 9):
        d.hole(x, 4, x + 3, 6)
        d.hole(x, 9, x + 3, 11)
    d.rect(1, 15, 14, 15, 8)
    d.rect(1, 16, 14, 16, 5)
    d.rect(1, 17, 14, 17, 1)
    d.panel(2, 19, 13, 29)
    for k in range(9):  # the brace, corner to corner, lit above and shadowed below
        x, y = 3 + k, 27 - k
        d.rect(x, y, x + 1, y, 8)
        d.rect(x, y + 1, x + 1, y + 1, 5)
        if y + 2 < 29:
            d.rect(x + 1, y + 2, x + 1, y + 2, 1)
    d.hardware(13)
    return d


DESIGNS = {"craftsman": craftsman, "tree": tree, "lodge": lodge}

# The items: the door small, its window and shape still readable. '.' clear, digits wood,
# a b c metal.
ITEMS = {
    "craftsman": (
        "................", "...8888888888...", "...7667667662...", "...7.6..6..62...", "...7.6..6..62...",
        "...b.6..6..62...", "...7.6..6..62...", "...9999999988...", "...6121121cc1...", "...7655665bb2...",
        "...b612661262...", "...7657665762...", "...7657665762...", "...b577557751...", "...1111111111...",
        "................"),
    "tree": (
        "................", "...8888888888...", "...7652..7652...", "...7652..7652...", "...765....652...",
        "...b65....652...", "...76......62...", "...7652..7652...", "...7652..7cc2...", "...7652887bb2...",
        "...b888888882...", "...71a11a11a2...", "...7652765262...", "...b888888882...", "...2222222222...",
        "................"),
    "lodge": (
        "................", "...8888888888...", "...7655665562...", "...7..76..762...", "...7..76..762...",
        "...b655665562...", "...7..76..762...", "...7..76..762...", "...7888888cc2...", "...7111111bb2...",
        "...b265558882...", "...7265588562...", "...7265885562...", "...b288855562...", "...2222222222...",
        "................"),
}


def item(name):
    t = Tile(f"door:{name}:item")
    rows = [row[:16] for row in ITEMS[name]]
    t.p = [CLEAR if c == "." else rgb("#" + (WOOD[int(c)] if c.isdigit() else METAL[c])) for row in rows for c in row]
    return t


def main():
    for name, design in DESIGNS.items():
        top, bottom = design().tiles(name)
        folder = os.path.join(OUT, name)
        os.makedirs(folder, exist_ok=True)
        for part, tile in (("door_top", top), ("door_bottom", bottom), ("door", item(name))):
            png.write(os.path.join(folder, f"red_cedar_{part}.png"), N, N, tile.p)


if __name__ == "__main__":
    main()
