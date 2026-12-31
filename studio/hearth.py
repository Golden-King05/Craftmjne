"""The "Hearth" style, Craftmjne's own: chunky hand-shaped pieces, lit from the top left, with
violet shadows and warm highlights. Its rules (docs/TEXTURE_GUIDE.md):

- A material is *made of pieces* (plates, pebbles, pads, boards). No single-pixel noise.
- Four shades from one hue-shifted ramp; most of the tile is the middle one.
- Every piece gets a lit top-left edge, a shaded bottom-right edge and a shadow under it.
- Pieces wrap, so a wall of the block has no seams.
"""
import math

from canvas import CLEAR, N, Tile, cells, field, from_art, lum, mix, noise, quantize, ramp, rgb, scatter
from shared import bark, mottle, rings
from shared import boards as long_boards

T = {}


# The raw ramps came out oversaturated, so every Hearth tile is pulled this far back towards
# grey. Fire keeps all of its colour.
MUTE = 0.24
VIVID = {"flame", "torch", "campfire_sticks_lit", "campfire_logs_lit"}


def muted(tile, amount=MUTE):
    tile.p = [(*mix(c, (round(lum(c)),) * 3 + (c[3],), amount)[:3], c[3]) for c in tile.p]
    return tile


def texture(name):
    def keep(f):
        T[name] = lambda: f(Tile("hearth:" + name)) if name in VIVID else muted(f(Tile("hearth:" + name)))
        return f
    return keep


def tones(base, spread=0.30, hue=0.16):
    """Shadow, middle, light, glint."""
    r = ramp(base, 5, spread, hue=hue, warm=0.12, cool=0.72)
    return [r[0], r[2], r[3], r[4]]


def rounded(x, y, w, h, cut=1):
    """The pixels of a rectangle with its corners knocked off."""
    out = []
    for j in range(h):
        for i in range(w):
            if cut and w > 2 and h > 2 and i in (0, w - 1) and j in (0, h - 1):
                continue
            out.append((x + i, y + j))
    return out


def piece(t, pixels, c, shadow=None):
    """Paints one piece from its pixels: lit where nothing of it lies above or left, shaded
    where nothing lies below or right, with a shadow cast onto what it sits on."""
    own = {(x % N, y % N) for x, y in pixels}
    has = lambda x, y: (x % N, y % N) in own
    if shadow:
        for x, y in own:
            if not has(x, y + 1):
                t.set(x, y + 1, shadow)
    for x, y in own:
        if not has(x, y + 1) or not has(x + 1, y):
            t.set(x, y, c[0])
        elif not has(x, y - 1) or not has(x - 1, y):
            t.set(x, y, c[2])
        else:
            t.set(x, y, c[1])
    top = min(own, key=lambda p: (p[0] + p[1], p[1]))
    if len(own) > 5:
        t.set(top[0] + 1, top[1], c[3])


def flags(t, base, cols, rows, gap=0.45, spread=0.14, stretch=1.3, jitter=1.0, hue=0.16):
    """Broad irregular slabs fitted together: a soft seam, a lit top edge, a shaded foot.
    The house surface for anything massive (rock, clay, earth) - no two pieces alike, so a
    wall of it never turns into rows of the same mark."""
    c = tones(base, spread, hue)
    got = cells(t.rng, cols, rows, jitter=jitter, stretch=stretch)
    lift = [t.rng.choice([1, 1, 1, 2]) for _ in range(cols * rows)]
    ids = [k for k, _, _, _ in got]
    for i, (k, edge, _, _) in enumerate(got):
        x, y = i % N, i // N
        same = lambda dx, dy: ids[((y + dy) % N) * N + (x + dx) % N] == k
        if not same(0, 1):
            col = c[0]
        elif not same(0, -1):
            col = c[min(3, lift[k] + 1)]
        else:
            col = c[lift[k]]
        t.p[i] = col
    return t


def rock(t, c, cols, rows, seam, stretch=1.2, jitter=1.0, dome=0.22, edge_width=0.6):
    """Stones from a seven-shade ramp, each shaded across its own face: lit towards the top
    left, a bright rim above, a dark foot, and grain inside. `seam` is the level between them."""
    got = cells(t.rng, cols, rows, jitter=jitter, stretch=stretch)
    tone = [t.rng.choice([2.6, 3.0, 3.0, 3.6]) for _ in range(cols * rows)]
    grain = field(t.rng, [(1.0, 2, 2), (0.8, 2, 1), (0.6, 1, 1)])
    ids = [k if e >= edge_width else -1 for k, e, _, _ in got]
    for i, (k, edge, dx, dy) in enumerate(got):
        x, y = i % N, i // N
        if ids[i] < 0:
            t.p[i] = c[seam if grain[i] < 1.3 else seam + 1]
            continue
        same = lambda ax, ay: ids[((y + ay) % N) * N + (x + ax) % N] == k
        level = tone[k] - (dx + dy) * dome + (grain[i] - 1.2) * 1.5
        if not same(0, -1):
            level += 1.2
        elif not same(0, 1):
            level -= 1.4
        t.p[i] = c[max(1, min(6, int(round(level))))]
    return t


def blemish(t, c, cracks, pits):
    """Short cracks that step downwards, and pinhole pits, each with a lit lower lip."""
    for _ in range(cracks):
        x, y = t.rng.randrange(N), t.rng.randrange(N)
        for k in range(t.rng.randrange(3, 6)):
            t.set(x, y, c[1])
            t.set(x, y + 1, c[5])
            x += 1
            y += t.rng.choice([0, 0, 1])
    for x, y in scatter(t.rng, pits, gap=4):
        t.set(x, y, c[1])
        t.set(x, y + 1, c[6])
    return t


def fill(t, colour):
    t.p = [colour] * (N * N)
    return t


def plates(t, base, spots, floor=None, spread=0.20):
    """A ground colour with flat plates on it."""
    c = tones(base, spread)
    fill(t, floor or c[1])
    for x, y, w, h in spots:
        piece(t, rounded(x, y, w, h), [c[1] if floor is None else c[0], c[1], c[2], c[3]], shadow=c[0])
    return t


def cobbles(t, ladders, cols, rows, gap, gap_colour, jitter=0.9):
    """Rounded stones packed together, each with its own colour."""
    got = cells(t.rng, cols, rows, jitter=jitter, stretch=1.15)
    which = [t.rng.randrange(len(ladders)) for _ in range(cols * rows)]
    fill(t, gap_colour)
    for k in range(cols * rows):
        own = [(i % N, i // N) for i, (cell, edge, _, _) in enumerate(got) if cell == k and edge >= gap]
        if own:
            piece(t, own, ladders[which[k]])
    return t


STONE = "#85808a"
EARTH = "#83563c"
WOOD = "#a9763f"
BARK = "#6d5039"


@texture("stone")
def stone(t):
    c = ramp(STONE, 7, 0.30, hue=0.06)
    # Big shelves of rock with soft seams, then the wear on them.
    rock(t, c, 2, 3, seam=1, stretch=1.7, jitter=1.2, dome=0.24, edge_width=0.4)
    return blemish(t, c, cracks=4, pits=4)

@texture("dirt")
def dirt(t):
    # Flat dashes of grain at a good contrast, then crumbs: a lit pixel over its shadow. The
    # stones are few and muted, because bright ones repeat visibly across a wall.
    c = ramp("#8f5c3d", 7, 0.38, hue=0.0)
    v = field(t.rng, [(0.25, 4, 4), (1.0, 2, 1), (0.55, 1, 1)])
    quantize(t, v, c[1:6], [10, 23, 36, 22, 9])
    for i, (x, y) in enumerate(scatter(t.rng, 11, gap=3.6)):
        t.set(x, y, c[5])
        t.set(x, y + 1, c[1])
        if i % 2:
            t.set(x + 1, y, c[4])
            t.set(x + 1, y + 1, c[0])
    stone_ = ramp("#97867a", 7, 0.28, hue=0.02)
    for x, y in scatter(t.rng, 3, gap=6):
        t.set(x, y, stone_[4])
        t.set(x + 1, y, stone_[3])
        t.set(x, y + 1, c[1])
        t.set(x + 1, y + 1, c[0])
    return t

@texture("cobblestone")
def cobblestone(t):
    c = ramp("#8d8891", 7, 0.46, hue=0.06)
    rock(t, c, 3, 3, seam=0, stretch=1.1, jitter=0.8, dome=0.42, edge_width=0.75)
    return blemish(t, c, cracks=2, pits=4)

def pegged(t, base):
    c = tones(base, 0.28, 0.12)
    for row, joint in enumerate([4, 11, 6, 13]):
        top = row * 4
        for x in range(N):
            t.set(x, top, c[2])
            t.set(x, top + 1, c[1])
            t.set(x, top + 2, c[1])
            t.set(x, top + 3, c[0])
        for y in range(3):
            t.set(joint, top + y, c[0])
            t.set(joint + 1, top + y, c[2])
        # A nail either side of the joint.
        t.set(joint - 2, top + 1, c[0])
        t.set(joint - 2, top, c[3])
        t.set(joint + 3, top + 1, c[0])
        t.set(joint + 3, top, c[3])
        for k in range(3):
            t.set(joint + 7 + k, top + 2, c[0] if k == 1 else c[2])
    return t


@texture("planks")
def planks(t):
    return long_boards(t, ramp(WOOD, 7, 0.38, hue=0.05))

@texture("log_side")
def log_side(t):
    return bark(t, ramp(BARK, 7, 0.34, hue=0.05))

@texture("log_top")
def log_top(t):
    return rings(t, ramp("#b88a4e", 7, 0.36, hue=0.04), ramp(BARK, 7, 0.34, hue=0.05))

@texture("leaves")
def leaves(t):
    # Separate leaves in three layers: dim ones behind, bright ones in front, each casting a
    # shadow on what it covers, with daylight through the thinnest places.
    c = ramp("#3c6a30", 7, 0.40, hue=0.12, warm=0.16, cool=0.45)
    back = field(t.rng, [(1.0, 4, 4), (0.8, 2, 2)])
    t.p = [c[1 if v < 0.95 else 2] for v in back]
    shapes = [[(1, 0), (2, 0), (0, 1), (1, 1), (2, 1), (0, 2), (1, 2)],
              [(0, 0), (1, 0), (0, 1), (1, 1), (2, 1), (1, 2), (2, 2)],
              [(1, 0), (0, 1), (1, 1), (2, 1), (1, 2)],
              [(0, 0), (1, 0), (1, 1), (2, 1)],
              [(1, 0), (2, 0), (0, 1), (1, 1)]]
    for count, body_, lit, gap in [(26, 2, 3, 2.0), (18, 3, 4, 2.4), (11, 4, 5, 3.2)]:
        for x, y in scatter(t.rng, count, gap=gap):
            shape = t.rng.choice(shapes)
            own = {(x + dx, y + dy) for dx, dy in shape}
            for px, py in own:
                if (px + 1, py + 1) not in own:
                    t.set(px + 1, py + 1, c[max(0, body_ - 2)])
            for px, py in own:
                top = (px, py - 1) not in own or (px - 1, py) not in own
                t.set(px, py, c[lit if top else body_])
            tip = min(own, key=lambda p: (p[0] + p[1], p[1]))
            t.set(*tip, c[min(6, lit + 1)])
    for x, y in scatter(t.rng, 8, gap=3.6):
        t.set(x, y, CLEAR)
    return t

GREY = [rgb(h) for h in ("#868686", "#aaaaaa", "#c6c6c6", "#e2e2e2")]


@texture("grass_top")
def grass_top(t):
    fill(t, GREY[1])
    for x, y in [(2, 2), (9, 1), (13, 6), (5, 7), (10, 10), (2, 12), (14, 13), (7, 14)]:
        for dx, dy, k in [(0, 0, 3), (0, 1, 2), (-1, 1, 2), (1, 1, 0), (1, 2, 0), (0, 2, 0)]:
            t.set(x + dx, y + dy, GREY[k])
    return t


@texture("grass_side")
def grass_side(t):
    # Round scallops hanging over the earth.
    depth = [3, 4, 5, 4, 3, 2, 3, 4, 4, 3, 2, 3, 5, 6, 5, 3]
    for x, d in enumerate(depth):
        for y in range(d):
            t.set(x, y, GREY[2] if y == 0 else GREY[1])
        t.set(x, d - 1, GREY[0])
    for x in (2, 8, 13):
        t.set(x, 1, GREY[3])
    return t


@texture("sand")
def sand(t):
    c = tones("#dbc58c", 0.11, 0.04)
    fill(t, c[1])
    for x, y, n in [(1, 2, 6), (10, 5, 7), (3, 9, 7), (12, 12, 6), (5, 14, 4)]:
        for k in range(n):
            bend = 1 if k in (0, n - 1) else 0
            t.set(x + k, y + bend, c[2])
            t.set(x + k, y + bend + 1, c[0])
    for x, y in [(8, 1), (14, 9), (1, 12), (7, 6), (2, 15)]:
        t.set(x, y, c[3])
    mottle(t, 0.035, 0.40, run=1)
    return t

@texture("gravel")
def gravel(t):
    ladders = [tones(b, 0.30) for b in ("#8a8188", "#8d735f", "#a39b98", "#6d6670")]
    cobbles(t, ladders, 4, 4, 0.6, rgb("#453a44"), jitter=1.2)
    mottle(t, 0.07, 0.25, run=1)
    return t

@texture("bedrock")
def bedrock(t):
    ladders = [tones(b, 0.34) for b in ("#4a4452", "#625a68", "#38333f")]
    cobbles(t, ladders, 3, 3, 0.7, rgb("#17131d"), jitter=1.4)
    mottle(t, 0.10, 0.25, run=1)
    return t

def nuggets(t, gem):
    stone(t)
    dark = tones(STONE, 0.34)[0]
    for x, y, big in [(3, 3, True), (11, 2, False), (8, 7, False), (2, 11, False), (11, 11, True)]:
        shape = [(1, 0), (0, 1), (1, 1), (2, 1), (0, 2), (1, 2), (2, 2), (3, 2), (1, 3), (2, 3)] if big else [(1, 0), (0, 1), (1, 1), (2, 1), (1, 2)]
        for dx, dy in shape:
            for ox, oy in [(1, 0), (0, 1), (-1, 0), (0, -1)]:
                t.set(x + dx + ox, y + dy + oy, dark)
        piece(t, [(x + dx, y + dy) for dx, dy in shape], gem)
        t.set(x + 1, y + 1, gem[3])
    return t


@texture("coal_ore")
def coal_ore(t):
    return nuggets(t, [rgb("#151019"), rgb("#2b2530"), rgb("#4a4452"), rgb("#7d7688")])


@texture("iron_ore")
def iron_ore(t):
    return nuggets(t, [rgb("#7a4f46"), rgb("#c4936f"), rgb("#e0b694"), rgb("#f8e2c8")])


@texture("glass")
def glass(t):
    frame = tones("#bfe2e6", 0.22, 0.10)
    for i in range(N):
        t.set(i, 0, frame[2])
        t.set(0, i, frame[2])
        t.set(i, 15, frame[0])
        t.set(15, i, frame[0])
    for x, y in [(1, 1), (14, 1), (1, 14), (14, 14)]:
        t.set(x, y, frame[1])
    for k in range(5):
        t.set(3 + k, 7 - k, frame[3])
    for k in range(3):
        t.set(4 + k, 9 - k, frame[2])
        t.set(10 + k, 12 - k, frame[3])
    return t


def see_through(t, alpha):
    t.p = [(c[0], c[1], c[2], alpha) for c in t.p]
    return t


@texture("ice")
def ice(t):
    flags(t, "#98bdf0", 3, 2, spread=0.14, stretch=1.0, jitter=1.3)
    # Long glints across the facets.
    for x, y, n in [(2, 6, 5), (9, 13, 6), (11, 4, 3)]:
        for k in range(n):
            t.set(x + k, y - k, rgb("#e6f2ff"))
    return see_through(t, 195)

@texture("water")
def water(t):
    c = tones("#3567cc", 0.20, 0.14)
    fill(t, c[1])
    for x, y in [(1, 2), (10, 6), (3, 11), (12, 14)]:
        for dx, dy in [(0, 1), (1, 0), (2, 0), (3, 0), (4, 1)]:
            t.set(x + dx, y + dy, c[2])
            t.set(x + dx, y + dy + 1, c[0])
    return see_through(t, 182)


@texture("snow")
def snow(t):
    flags(t, "#edf1fb", 3, 3, spread=0.07, stretch=1.4, jitter=1.2)
    for x, y in [(2, 3), (11, 1), (7, 10), (13, 12)]:
        t.set(x, y, rgb("#ffffff"))
    mottle(t, 0.015, 0.30)
    return t

@texture("clay")
def clay(t):
    flags(t, "#999db6", 2, 4, spread=0.12, stretch=2.0, jitter=0.9)
    mottle(t, 0.04, 0.34)
    return t

@texture("mud")
def mud(t):
    flags(t, "#493732", 3, 3, spread=0.16, stretch=1.3, jitter=1.3)
    for x, y in [(3, 2), (11, 7), (6, 12), (14, 13)]:
        t.set(x, y, rgb("#a89492"))
        t.set(x + 1, y, rgb("#6e5852"))
    mottle(t, 0.08, 0.30)
    return t

@texture("salt")
def salt(t):
    ladders = [tones(b, 0.18, 0.10) for b in ("#e7dfe0", "#f1ecea", "#ddd3da")]
    return cobbles(t, ladders, 4, 4, 0.35, rgb("#bcaeb8"), jitter=1.1)


@texture("peat_moss")
def peat_moss(t):
    flags(t, "#4b3922", 4, 4, spread=0.18, stretch=0.8, jitter=1.3, hue=0.08)
    strand = tones("#8a8036", 0.28)
    for x, y in [(2, 1), (9, 0), (13, 4), (5, 6), (11, 9), (1, 10), (7, 12), (14, 13)]:
        t.set(x, y, strand[2])
        t.set(x, y + 1, strand[1])
        t.set(x + 1, y + 2, strand[0])
    return t

@texture("cave_moss")
def cave_moss(t):
    flags(t, "#4a7a30", 4, 4, spread=0.24, stretch=1.0, jitter=1.3, hue=0.14)
    for x, y in [(2, 2), (9, 4), (13, 10), (5, 11), (11, 14)]:
        t.set(x, y, rgb("#a2cc54"))
        t.set(x + 1, y, rgb("#7fac40"))
    return t

@texture("slate")
def slate(t):
    c = tones("#4f4e60", 0.28)
    fill(t, c[0])
    for x, y, w, h in [(0, 0, 9, 3), (10, 0, 5, 3), (4, 4, 10, 3), (15, 4, 4, 3), (1, 8, 7, 3), (9, 8, 6, 3), (6, 12, 11, 3), (2, 12, 3, 3)]:
        piece(t, rounded(x, y, w, h), c)
    mottle(t, 0.08, 0.30)
    return t

@texture("dripstone")
def dripstone(t):
    c = tones("#96745e", 0.28)
    fill(t, c[1])
    for x, y, h in [(1, 0, 8), (5, 5, 10), (9, 2, 6), (13, 9, 11), (10, 12, 4)]:
        piece(t, rounded(x, y, 3, h), [c[0], c[1], c[2], c[3]], shadow=c[0])
    mottle(t, 0.07, 0.30, run=1)
    return t

def masonry(t, base, mortar):
    """Running bond: each brick its own tone, a lit top, a soft foot, grain and chips."""
    c = ramp(base, 7, 0.38, hue=0.02)
    m = ramp(mortar, 5, 0.18, hue=0.02)
    grain = field(t.rng, [(1.0, 2, 1), (0.8, 1, 1)])
    tone = {}
    for y in range(N):
        row = y // 4
        for x in range(N):
            xx = (x + (4 if row % 2 else 0)) % N
            g = grain[y * N + x]
            if y % 4 == 3 or xx % 8 == 7:
                # Mortar, shadowed where a brick overhangs it.
                t.set(x, y, m[1 if y % 4 == 3 and g < 0.8 else (3 if g > 1.1 else 2)])
                continue
            key = (row, xx // 8)
            if key not in tone:
                tone[key] = t.rng.choice([2, 3, 3, 4])
            level = tone[key] + [1, 0, -1][y % 4]
            if xx % 8 == 0:
                level += 1
            elif xx % 8 == 6:
                level -= 1
            if g > 1.25:
                level += 1
            elif g < 0.5:
                level -= 1
            t.set(x, y, c[max(1, min(6, level))])
    for x, y in scatter(t.rng, 5, gap=4):
        if y % 4 != 3:
            t.set(x, y, c[1])
    return t


@texture("bricks")
def bricks(t):
    return masonry(t, "#a04a30", "#bdaea0")

@texture("mudbricks")
def mudbricks(t):
    return masonry(t, "#8d6b48", "#5a4434")

@texture("kiln_front")
def kiln_front(t):
    bricks(t)
    rim = tones("#8b8288", 0.30)
    piece(t, rounded(3, 4, 10, 11), rim)
    for y in range(6, 14):
        half = 3 if y > 6 else 2
        for x in range(8 - half, 8 + half):
            t.set(x, y, rgb("#1a1016"))
    from_art(t, ["..b...", ".bcb.b", "bcycb.", "cyyycb"], {"b": rgb("#c23c1e"), "c": rgb("#ff8a1c"), "y": rgb("#ffe277")}, 5, 10)
    return t


@texture("soot")
def soot(t):
    return flags(t, "#201a23", 4, 4, spread=0.09, stretch=1.0, jitter=1.3)

@texture("crafting_bench_top")
def bench_top(t):
    pegged(t, "#b98a4e")
    c = tones("#6e4a2c", 0.30)
    for x, y, w, h in [(0, 0, 16, 2), (0, 14, 16, 2)]:
        piece(t, rounded(x, y, w, h, cut=0), c)
    for x in (0, 14):
        piece(t, [(x + i, y) for i in range(2) for y in range(2, 14)], c)
    iron = tones("#8d8894", 0.40)
    for x, y in [(1, 1), (12, 1), (1, 12), (12, 12)]:
        piece(t, rounded(x, y, 3, 3, cut=0), iron)
    for k in range(4, 12):
        t.set(k, 7, c[0])
        t.set(7, k, c[0])
    return t


@texture("crafting_bench_side")
def bench_side(t):
    pegged(t, WOOD)
    c = tones("#6e4a2c", 0.30)
    piece(t, rounded(0, 0, 16, 4, cut=0), c)
    for x in (0, 13):
        piece(t, [(x + i, y) for i in range(3) for y in range(4, 16)], c)
    iron, wood = rgb("#c4bfca"), rgb("#4a2f22")
    from_art(t, ["iiii..", "iiiiii", ".w..w.", ".w...."], {"i": iron, "w": wood}, 4, 6)
    from_art(t, ["iii", ".w.", ".w.", ".w."], {"i": iron, "w": wood}, 9, 9)
    return t


@texture("torch")
def torch(t):
    w = tones("#8a6236", 0.32)
    for y in range(7, 16):
        t.set(7, y, w[2])
        t.set(8, y, w[0])
    for x, y, col in [(6, 7, "#5a4650"), (9, 7, "#3a2c38"), (7, 7, "#6e5866"), (8, 7, "#4c3a46"),
                      (7, 6, "#ff8a1c"), (8, 6, "#c23c1e"), (7, 5, "#ffd45c"), (8, 5, "#ff8a1c"), (7, 4, "#fff6c4")]:
        t.set(x, y, rgb(col))
    return t


@texture("training_dummy")
def dummy(t):
    c = tones("#cfae6c", 0.28, 0.10)
    fill(t, c[1])
    for x in range(N):
        for y in range(N):
            if (x + (y // 3) * 2) % 4 == 0:
                t.set(x, y, c[2])
            elif (x + (y // 3) * 2) % 4 == 3:
                t.set(x, y, c[0])
    rope = tones("#7c5634", 0.30)
    for y in (1, 13):
        piece(t, rounded(0, y, 16, 2, cut=0), rope)
    red, cream = tones("#b94032", 0.30), tones("#eadfc8", 0.20)
    piece(t, rounded(4, 4, 8, 8), red)
    piece(t, rounded(5, 5, 6, 6), cream)
    piece(t, rounded(6, 6, 4, 4), red)
    return t
