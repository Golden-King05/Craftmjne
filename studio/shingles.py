"""Old-fashioned roof shingles in every dye colour: rounded clay tiles, and flat slates.

    python3 studio/shingles.py      # textures/custom/shingles/

One drawing of each kind; a colour is only a ramp. Colours are kept earthy, as fired clay and
stone are, and shadows lean cool.
"""
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import png
from canvas import N, Tile, lum, mix, rgb

OUT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "textures", "custom", "shingles")

# the middle shade of each: (clay, slate). "natural" is undyed.
COLOURS = {
    "natural": ("#a85f42", "#5d626b"),
    "white": ("#d5cfc2", "#c3c5c6"), "light_gray": ("#9d998f", "#969a9d"), "gray": ("#615d58", "#55595f"),
    "black": ("#37312f", "#2e3036"), "brown": ("#6f4a32", "#5c4a40"), "red": ("#9a3d33", "#7f4242"),
    "orange": ("#bd692f", "#9c6440"), "yellow": ("#c49a3c", "#a48c4c"), "lime": ("#78973a", "#6f8449"),
    "green": ("#566b35", "#4b604a"), "cyan": ("#3f7b7c", "#456d74"), "light_blue": ("#5d8fb3", "#647f9a"),
    "blue": ("#44579a", "#455275"), "purple": ("#6f458a", "#5d4a70"), "magenta": ("#9d4e8f", "#83507a"),
    "pink": ("#c47a83", "#a97980"),
}
STEPS = (0.48, 0.64, 0.80, 0.91, 1.0, 1.10, 1.22)  # the light of levels 0 to 6


def ramp(base):
    base = rgb(base)
    out = []
    for step in STEPS:
        c = tuple(min(255, round(v * step)) for v in base[:3]) + (255,)
        if step < 1:
            c = mix(c, rgb("#262238"), (1 - step) * 0.35)  # cool in shadow
        else:
            c = mix(c, rgb("#fff1d6"), (step - 1) * 0.9)  # warm where the sun catches
        out.append(c)
    return out


# Clay: half-round tiles eight wide, each course half a tile across from the one above, lapping
# like fish scales. Row 0 lies in the shadow of the course above; the corners round away below.
CLAY_TILE = ("11222211", "14555432", "12544320", "00254200")
# a step lighter or darker per tile, course by course
CLAY_TONES = ((0, -1), (0, 0), (-1, 0), (0, 1))


def clay():
    out = [0] * (N * N)
    for course in range(4):
        for tile in range(2):
            tone = CLAY_TONES[course][tile]
            for row, line in enumerate(CLAY_TILE):
                for k, ch in enumerate(line):
                    x = (tile * 8 + k + (4 if course % 2 else 0)) % N
                    level = int(ch)
                    keep = row == 0 or level <= 1  # shadows stay dark
                    out[(course * 4 + row) * N + x] = level if keep else max(1, min(6, level + tone))
    return out


# Slate: thin flat stones of uneven width with square, slightly chipped ends. Course by course:
# where the first joint is, then each slate as (width with its joint, tone, chipped). The first of each
# course hangs a row lower than its neighbours, as slates never quite line up.
SLATES = (
    (0, ((6, 4, False), (5, 3, True), (5, 4, False))),
    (3, ((5, 3, False), (6, 4, False), (5, 3, True))),
    (1, ((5, 4, True), (5, 3, False), (6, 4, False))),
    (4, ((6, 3, False), (5, 4, False), (5, 3, True))),
)


def slate():
    out = [0] * (N * N)
    hanging = []
    for course, (start, slates) in enumerate(SLATES):
        x = start
        for number, (width, tone, chipped) in enumerate(slates):
            for k in range(width):
                col = (x + k) % N
                if k == 0:  # the joint
                    cells = (0, 1, 1, 0)
                else:
                    # shaded under the course above, flat across the face, a thin lit edge
                    lip = 1 if chipped and k >= width - 2 else tone + 1
                    cells = (1, tone - 1, tone, lip)
                    if number == 0:
                        cells = (1, tone - 1, tone, tone)
                        hanging.append(((course * 4 + 4) % N, col, tone + 1))
                for row, level in enumerate(cells):
                    out[(course * 4 + row) * N + col] = level
            # the stone's flakes: a short step up and a short step down, lying flat
            for row, at, step in ((1, 1 + (course + number) % 2, 1), (2, width - 3, -1)):
                for k in (at, at + 1):
                    out[(course * 4 + row) * N + (x + k) % N] += step
            x += width
    for row, col, level in hanging:  # drawn over the course below, with its shadow under it
        out[row * N + col] = level
        out[(row + 1) * N + col] = min(out[(row + 1) * N + col], 1)
    return out


def paint(levels, base, name):
    colours = ramp(base)
    t = Tile(name)
    t.p = [colours[v] for v in levels]
    return t


def all_shingles():
    made = {}
    for colour, (clay_base, slate_base) in COLOURS.items():
        made[f"{colour}_clay_shingles"] = paint(clay(), clay_base, colour)
        made[f"{colour}_slate_shingles"] = paint(slate(), slate_base, colour)
    return made


def main():
    os.makedirs(OUT, exist_ok=True)
    for name, t in all_shingles().items():
        png.write(os.path.join(OUT, name + ".png"), N, N, t.p)


if __name__ == "__main__":
    main()
