"""The records on the mod's player: our own top-down drawings, made to look like the game's discs
(looked at for their colours and how each is marked; none of their pixels are used).

Most are dark grey with a small label. Some have a coloured band round the near edge, a few are
coloured all over, and disc 11 is broken. Lit from the top left.
"""
import math

from canvas import CLEAR, N, Tile, mix, rgb

WHITE, DARK = rgb("#ffffff"), rgb("#000000")
CX = CZ = 6.5  # the middle of a pixel, so the spindle is one pixel and not a square of four
RADIUS = 5.5
GREY = "#494949"

# the label, five by five and round: a and b its two colours, h the spindle
RING = (".aaa.", "aaaaa", "aahaa", "aaaaa", ".aaa.")
CORNER = (".aaa.", "aaaab", "aahbb", "abbbb", ".bbb.")  # split corner to corner
HALVES = (".aaa.", "aaaaa", "aahbb", "bbbbb", ".bbb.")  # top and bottom
SIDES = (".aab.", "aaabb", "aahbb", "aabbb", ".abb.")  # left and right
PINWHEEL = (".abb.", "aabbb", "aahaa", "bbbaa", ".bba.")
STRIPES = (".bab.", "ababa", "abhba", "ababa", ".bab.")
INNER = (".aaa.", "abbba", "abhba", "abbba", ".aaa.")  # a ring within a ring
PETALS = (".aba.", "aabaa", "bbhbb", "aabaa", ".aba.")
BEAM = (".bab.", "bbabb", "bbhbb", "bbabb", ".bab.")  # a line of light through it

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
            if far > RADIUS + 0.1:
                continue
            lit = dx + dy < 0
            # the vinyl: a rim, a dark groove between it and the label, and two wedges of sheen
            colour = body
            if far > RADIUS - 1.0:
                colour = mix(body, WHITE, 0.1) if lit else mix(body, DARK, 0.4)
            elif far > 3.0:
                if far < 4.0:
                    colour = mix(body, DARK, 0.32)  # the groove
                if abs(dx + dy) > far * 1.15:
                    colour = mix(colour, WHITE, 0.17 if lit else 0.1)
            if band and far > RADIUS - 1.1 and dy > 1.0:
                colour = rgb(band[0] if dx < 0 else band[1])
                if abs(dx) > 3.0:
                    colour = mix(colour, DARK, 0.3)  # the band turns away at its ends
            # the label
            px, py = x - 4, y - 4
            if 0 <= px < 5 and 0 <= py < 5 and pattern[py][px] != ".":
                mark = pattern[py][px]
                if mark == "h":  # the iron spindle, dark on a pale label
                    colour = rgb("#5f6165" if min(a[:3]) > 150 else "#b4b6ba")
                else:
                    colour = a if mark == "a" else b
                    if max(colour[:3]) > 40:  # lit top left, shaded bottom right
                        edge = px + py
                        colour = mix(colour, WHITE, 0.2) if edge <= 2 else mix(colour, DARK, 0.22) if edge >= 6 else colour
            t.set(x, y, colour)
    if disc == "bounce":  # the spots scattered over it
        for x, y in ((5, 2), (9, 4), (2, 6), (10, 7), (6, 10)):
            t.set(x, y, rgb("#a9a86c"))
    if disc == "11":  # a wedge snapped out, and the piece lying just off it
        for y in range(N):
            for x in range(N):
                if x >= 7 and y >= 7 and x + y >= 16:
                    t.set(x, y, CLEAR)
        broken = mix(rgb(DISCS["11"][3]), DARK, 0.5)
        for x, y in ((11, 4), (9, 6), (8, 7), (7, 8), (7, 9), (7, 10), (11, 5), (10, 5)):
            if t.get(x, y)[3]:
                t.set(x, y, broken)  # the broken edges
        for x, y, tone in ((10, 9, 0.2), (9, 10, 0.12), (10, 10, 0.06), (11, 10, -0.2), (10, 11, -0.3), (9, 11, 0.0)):
            piece = rgb(DISCS["11"][3])
            t.set(x, y, mix(piece, WHITE, tone) if tone > 0 else mix(piece, DARK, -tone))
    return t
