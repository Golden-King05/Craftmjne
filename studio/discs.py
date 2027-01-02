"""Our own records, one in each music disc's colours (label, second colour, and the body for the
few that aren't black). Kept for the owner's own game: the mod's record player shows records
drawn to look like the base game's (true_discs.py).

    python3 studio/discs.py      # textures/custom/records/
"""
import math
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import png
from canvas import CLEAR, N, Tile, mix, rgb

OUT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "textures", "custom", "records")

BLACK_BODY = "#202025"
# disc id: (label, its second colour, the body)
DISCS = {
    "11": ("#5a5a5a", "#353535", "#1c1c1f"), "13": ("#f0cc1c", "#f2f2ee", BLACK_BODY),
    "5": ("#29c9d6", "#06605c", "#2c2c33"), "blocks": ("#d95a43", "#93321f", BLACK_BODY),
    "bounce": ("#e0da96", "#8f9266", BLACK_BODY), "cat": ("#58d626", "#226a0c", BLACK_BODY),
    "chirp": ("#d8201f", "#7a0a0c", BLACK_BODY), "creator": ("#72bf9d", "#edc474", "#2f5c4e"),
    "creator_music_box": ("#dd8a70", "#edc474", "#6e3d30"), "far": ("#a8dc22", "#17d384", BLACK_BODY),
    "flurry": ("#b4cbf6", "#6479d2", BLACK_BODY), "lava_chicken": ("#cc2b27", "#e98a86", BLACK_BODY),
    "mall": ("#997be8", "#4a16d8", BLACK_BODY), "mellohi": ("#a51fdc", "#ececf2", BLACK_BODY),
    "otherside": ("#3f9bda", "#63b84d", BLACK_BODY), "pigstep": ("#ebe268", "#93603c", "#5f2d2d"),
    "precipice": ("#d6836f", "#72bf9d", "#45494a"), "relic": ("#8fd8ec", "#8c5142", "#5c3223"),
    "stal": ("#0b0b0d", "#8a8a8e", BLACK_BODY), "strad": ("#f1f1ee", "#a9a9ad", BLACK_BODY),
    "tears": ("#9fc0c0", "#6f8f94", "#c9c9c8"), "wait": ("#7fa3da", "#46699f", BLACK_BODY),
    "ward": ("#86b814", "#0b6452", BLACK_BODY),
}
CRACKED = ("11",)  # this one is broken: a piece is out of its edge and a crack runs in
WHITE, DARK = rgb("#ffffff"), rgb("#000000")


def draw(disc, cx=7.0, cz=7.0, radius=5.0):
    """The record from above: a lit rim, a groove, two wedges of sheen, the label in two colours
    split corner to corner, and the spindle."""
    label, second, body = (rgb(c) for c in DISCS[disc])
    t = Tile("record_player:" + disc)
    t.p = [CLEAR] * (N * N)
    for y in range(N):
        for x in range(N):
            dx, dy = x + 0.5 - cx, y + 0.5 - cz
            far = math.hypot(dx, dy)
            if far > radius + 0.15:
                continue
            lit = dx + dy < 0
            if far < 0.8:
                colour = rgb("#c9cacc" if lit else "#7c7e82")  # the spindle
            elif far < radius * 0.56:  # the label
                colour = label if dx + dy <= 0 else second
                if far > radius * 0.34:
                    colour = mix(colour, WHITE, 0.22) if lit else mix(colour, DARK, 0.25)
            else:
                colour = mix(body, DARK, 0.4) if far < radius * 0.74 else body  # a groove inside the rim
                if abs(dx + dy) > far * 1.15:
                    colour = mix(colour, WHITE, 0.12)  # sheen, top left and bottom right
                if far > radius - 0.9:
                    colour = mix(colour, WHITE, 0.16) if lit else mix(colour, DARK, 0.18)
                    if abs(dx - dy) < 1.2 and not lit:
                        colour = mix(colour, label, 0.25)  # the label's colour caught on the edge
            t.set(x, y, colour)
    if disc in CRACKED:
        for x, y in ((11, 6), (11, 7), (10, 7)):
            t.set(x, y, CLEAR)
        for x, y in ((9, 7), (9, 8), (8, 8)):
            t.set(x, y, rgb("#6d6d72"))
    return t


def main():
    os.makedirs(OUT, exist_ok=True)
    for disc in DISCS:
        png.write(os.path.join(OUT, f"record_{disc}.png"), N, N, draw(disc, 8, 8, 6.6).p)


if __name__ == "__main__":
    main()
