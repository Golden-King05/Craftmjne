"""The records on the mod's player: our own top-down drawings, made to look like the game's discs
(looked at for their colours and how each is marked; none of their pixels are used).

Most are dark grey with a small label. Some have a coloured band round the near edge, a few are
coloured all over, and disc 11 is broken. Lit from the top left.
"""
import math

from canvas import CLEAR, N, Tile, mix, rgb

WHITE, DARK = rgb("#ffffff"), rgb("#000000")
CX = CZ = 7.0
RADIUS = 5.0
GREY = "#494949"

# the label, six by six on the record's middle, a little wider than tall as the game's are: a and
# b its two colours, h the hole
RING = ("......", ".aaaa.", "aahhaa", "aahhaa", ".aaaa.", "......")
CORNER = ("......", ".aaab.", "aahhbb", "abhhbb", ".bbbb.", "......")  # split corner to corner
HALVES = ("......", ".aaaa.", "aahhaa", "bbhhbb", ".bbbb.", "......")  # top and bottom
SIDES = ("......", ".aabb.", "aahhbb", "aahhbb", ".aabb.", "......")  # left and right
PINWHEEL = ("......", ".abbb.", "aahhbb", "aahhbb", ".aaab.", "......")
STRIPES = ("......", ".abab.", "bahhab", "bahhab", ".abab.", "......")
INNER = ("......", ".aaaa.", "abhhba", "abhhba", ".aaaa.", "......")  # a second colour beside the hole
PETALS = ("......", ".abba.", "bahhab", "bahhab", ".abba.", "......")
BEAM = ("..a...", ".bab..", ".bhhb.", ".bhhb.", ".bab..", "..a...")  # a line of light through it

# disc: (pattern, a, b, body, band). The band is (left colour, right colour) round the near edge.
DISCS = {
    "11": (RING, "#3a3a3a", None, "#3f3f3f", None),
    "13": (CORNER, "#ffd800", "#ffffff", GREY, None),
    "5": (BEAM, "#2fd9e6", "#0a2a33", "#4a4a52", ("#0d7c80", "#06505c")),
    "blocks": (RING, "#e2543b", None, GREY, None),
    "bounce": (CORNER, "#fbfff0", "#dccf8c", GREY, ("#b98a68", "#e8e6a0")),
    "cat": (INNER, "#4cff00", "#1f6800", GREY, None),
    "chirp": (PINWHEEL, "#ff0a05", "#7f0002", GREY, None),
    "creator": (INNER, "#f6c86d", "#fdf3cf", "#59b292", None),
    "creator_music_box": (INNER, "#f6c86d", "#fdf3cf", "#d67b5b", None),
    "far": (PETALS, "#b6ff00", "#00ff90", GREY, None),
    "flurry": (HALVES, "#f4f8ff", "#7ca5f4", GREY, ("#bcd4ff", "#484ab8")),
    "lava_chicken": (PINWHEEL, "#de1d1d", "#f8d8d4", GREY, ("#de1d1d", "#f1efea")),
    "mall": (INNER, "#9a75ff", "#4800ff", GREY, None),
    "mellohi": (STRIPES, "#b200ff", "#ffffff", GREY, None),
    "otherside": (HALVES, "#31a2f2", "#4cc04a", GREY, None),
    "pigstep": (INNER, "#fdd23c", "#f08a16", "#6e2c2c", None),
    "precipice": (SIDES, "#e3826c", "#6ec59f", "#6b7270", ("#e3826c", "#6ec59f")),
    "relic": (INNER, "#88e6ff", "#31aefe", "#754236", ("#b9784c", "#a0603e")),
    "stal": (RING, "#050505", None, GREY, None),
    "strad": (RING, "#ffffff", None, GREY, None),
    "tears": (INNER, "#a6c8c8", "#6f9697", "#ededec", None),
    "wait": (RING, "#6f9fe4", None, GREY, None),
    "ward": (CORNER, "#00705a", "#8ec600", GREY, None),
}


def draw(disc):
    pattern, a, b, body, band = DISCS[disc]
    a, b, body = rgb(a), rgb(b or a), rgb(body)
    t = Tile("record_player:true:" + disc)
    t.p = [CLEAR] * (N * N)
    for y in range(N):
        for x in range(N):
            dx, dy = x + 0.5 - CX, y + 0.5 - CZ
            far = math.hypot(dx, dy)
            if far > RADIUS + 0.15:
                continue
            lit = dx + dy < 0
            # the vinyl: a dark rim, a mottle of short marks, the light crossing it
            colour = body
            if far > RADIUS - 0.9:
                colour = mix(body, WHITE, 0.08) if lit and dy < 0 else mix(body, DARK, 0.45 if dy > 0 else 0.3)
            elif (x // 2 * 5 + y * 3) % 7 == 0:
                colour = mix(body, WHITE, 0.1)
            elif (x * 3 + y // 2 * 7) % 9 == 0:
                colour = mix(body, DARK, 0.15)
            if abs(dx + dy) > far * 1.2 and 2.6 < far <= RADIUS - 0.9:
                colour = mix(colour, WHITE, 0.09 if lit else 0.05)
            if band and far > RADIUS - 1.0 and dy > 0.9:
                colour = rgb(band[0] if dx < 0 else band[1])
                if abs(dx) > 2.6:
                    colour = mix(colour, DARK, 0.3)  # the band turns away at its ends
            # the label
            px, py = x - 4, y - 4
            if 0 <= px < 6 and 0 <= py < 6 and pattern[py][px] != ".":
                mark = pattern[py][px]
                if mark == "h":  # a dark hole, the iron spindle catching light in it
                    colour = rgb("#a8abb0") if (px, py) == (2, 2) else rgb("#1b1b1e")
                else:
                    colour = a if mark == "a" else b
                    if max(colour[:3]) > 40:
                        colour = mix(colour, WHITE, 0.14) if lit else mix(colour, DARK, 0.16)
            t.set(x, y, colour)
    if disc == "bounce":  # the spots scattered over it
        for x, y in ((5, 3), (9, 4), (3, 7), (10, 7), (6, 10)):
            t.set(x, y, rgb("#a9a86c"))
    if disc == "11":  # a wedge snapped out, and the piece lying just off it
        for y in range(N):
            for x in range(N):
                if x >= 7 and y >= 7 and x + y >= 16:
                    t.set(x, y, CLEAR)
        broken = mix(rgb(DISCS["11"][3]), DARK, 0.5)
        for x, y in ((11, 7), (10, 7), (9, 7), (8, 8), (7, 9), (7, 10), (7, 11)):
            if t.get(x, y)[3]:
                t.set(x, y, broken)  # the broken edges
        for x, y, tone in ((10, 10, 1), (11, 10, 0), (9, 11, 1), (10, 11, 0), (11, 11, 2), (11, 9, 1)):
            t.set(x, y, mix(mix(rgb(DISCS["11"][3]), WHITE, 0.16 * tone if tone < 2 else 0.0), DARK, 0.35 if tone == 2 else 0.05))
    return t
