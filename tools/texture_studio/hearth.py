"""The "Hearth" style, Craftmjne's own: chunky hand-shaped pieces, lit from the top left, with
violet shadows and warm highlights. Its rules (docs/TEXTURE_GUIDE.md):

- A material is *made of pieces* (plates, pebbles, pads, boards). No single-pixel noise.
- Four shades from one hue-shifted ramp; most of the tile is the middle one.
- Every piece gets a lit top-left edge, a shaded bottom-right edge and a shadow under it.
- Pieces wrap, so a wall of the block has no seams.
"""
import math

from canvas import CLEAR, N, Tile, cells, field, from_art, noise, ramp, rgb

T = {}


def texture(name):
    def keep(f):
        T[name] = lambda: f(Tile("hearth:" + name))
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


def mottle(t, strength=0.07, share=0.30, run=2):
    """Short dashes a step lighter or darker inside whatever is already painted, so a piece
    has a surface and not just an outline. It roughly triples the colours in a tile."""
    for _ in range(int(N * N * share / run)):
        x, y = t.rng.randrange(N), t.rng.randrange(N)
        f = 1 + strength * t.rng.choice([-1.5, -1, 1, 1.5])
        for k in range(run):
            c = t.get(x + k, y)
            if c[3]:
                t.set(x + k, y, (*[min(255, round(v * f)) for v in c[:3]], c[3]))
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
    flags(t, STONE, 3, 3, spread=0.17, stretch=1.5, jitter=1.1)
    mottle(t, 0.055, 0.34)
    return t

@texture("dirt")
def dirt(t):
    flags(t, EARTH, 4, 4, spread=0.11, stretch=1.0, jitter=1.3, hue=0.03)
    # A few pale pebbles and dark crumbs break up the clods.
    pale, dark = tones("#a07a5c", 0.26, 0.05), tones(EARTH, 0.34, 0.05)[0]
    for x, y, w, h in [(2, 3, 3, 2), (10, 9, 3, 3), (5, 13, 2, 2)]:
        piece(t, rounded(x, y, w, h), pale, shadow=dark)
    for x, y in [(8, 2), (14, 5), (3, 9), (12, 15), (0, 12)]:
        t.set(x, y, dark)
    mottle(t, 0.08, 0.32)
    return t

@texture("cobblestone")
def cobblestone(t):
    ladders = [tones(b, 0.30) for b in ("#8a858f", "#7b7783", "#98908f")]
    cobbles(t, ladders, 3, 3, 0.9, rgb("#3f3849"))
    mottle(t, 0.06, 0.30, run=1)
    return t

def boards(t, base):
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
    boards(t, WOOD)
    mottle(t, 0.05, 0.30, run=3)
    return t

@texture("log_side")
def log_side(t):
    # Seven shades: furrow, deep, shade, two body tones, lit, glint.
    c = ramp(BARK, 7, 0.34, hue=0.05)
    edges = [0, 5, 11]
    # Each furrow wanders a pixel as it climbs, and comes back round to meet itself.
    wander = [[0, 0, 0, 0, 1, 1, 1, 1, 0, 0, 0, -1, -1, -1, 0, 0],
              [0, 0, 1, 1, 1, 0, 0, 0, 0, -1, -1, -1, 0, 0, 0, 0],
              [0, -1, -1, -1, 0, 0, 0, 1, 1, 1, 0, 0, 0, 0, 0, 0]]
    # Long grain: tones hold for several pixels up the trunk.
    grain = field(t.rng, [(1.0, 1, 8), (0.5, 1, 4)])
    for y in range(N):
        cuts = [edges[i] + wander[i][y] for i in range(3)]
        for i, a in enumerate(cuts):
            b = cuts[(i + 1) % 3] + (N if i == 2 else 0)
            for x in range(a, b):
                k, width = x - a, b - a
                g = grain[y * N + x % N]
                if k == 0:
                    level = 0 if g < 1.05 else 1
                elif k == 1:
                    level = 5 if g > 0.75 else 4
                elif k == width - 1:
                    level = 2 if g > 0.75 else 1
                else:
                    level = 4 if g > 0.95 else (2 if g < 0.45 else 3)
                t.set(x, y, c[level])
    # A few cracks across the ridges, each with a lit lower lip.
    for x, y, n in [(2, 12, 2), (12, 3, 3), (7, 14, 2)]:
        for k in range(n):
            t.set(x + k, y, c[0] if k else c[1])
            t.set(x + k, y + 1, c[5])
    for x, y in [(1, 6), (13, 10)]:
        t.set(x, y, c[6])
    # One knot.
    for dx, dy, level in [(0, -1, 1), (1, -1, 1), (-1, 0, 1), (0, 0, 5), (1, 0, 4), (2, 0, 0),
                          (-1, 1, 1), (0, 1, 3), (1, 1, 2), (2, 1, 0), (0, 2, 0), (1, 2, 0)]:
        t.set(7 + dx, 6 + dy, c[level])
    return t

@texture("log_top")
def log_top(t):
    wood, bark = ramp("#b88a4e", 7, 0.36, hue=0.04), ramp(BARK, 7, 0.34, hue=0.05)
    wobble = noise(t.rng, 4, 4)
    speck = field(t.rng, [(1.0, 2, 1), (0.6, 1, 1)])
    for y in range(N):
        for x in range(N):
            dx, dy = x - 7.5, y - 7.5
            d = (abs(dx) ** 3 + abs(dy) ** 3) ** (1 / 3)
            s = speck[y * N + x]
            lit = dx + dy < 0
            if d > 6.5:
                if x in (0, 15) or y in (0, 15):
                    c = bark[1 if s < 0.8 else (3 if lit else 2)]
                else:
                    c = bark[(4 if s > 0.7 else 3) if lit else (1 if s < 0.8 else 2)]
            elif d > 5.6:
                c = wood[1 if not lit else 2]
            else:
                # Uneven rings: a dark line, then wood that pales outwards.
                r = (d + (wobble(x, y) - 0.5) * 0.9) % 2.2
                level = 2 if r < 0.6 else (3 if r < 1.2 else 4)
                if lit and level > 2:
                    level += 1
                if s > 1.25:
                    level += 1
                elif s < 0.3:
                    level -= 1
                c = wood[max(1, min(6, level))]
            t.set(x, y, c)
    # The heart, and two checks splitting out from it.
    for x, y, level in [(7, 7, 6), (8, 7, 2), (7, 8, 1), (8, 8, 0), (9, 6, 1), (10, 5, 2), (10, 4, 1), (6, 9, 1), (5, 10, 2)]:
        t.set(x, y, wood[level])
    return t

@texture("leaves")
def leaves(t):
    c = tones("#4f8a34", 0.34, 0.20)
    deep = tones("#2f5e30", 0.20)
    fill(t, deep[0])
    for x, y in [(2, 3), (9, 2), (14, 6), (6, 8), (11, 11), (1, 12)]:
        piece(t, rounded(x - 1, y - 1, 5, 4), [deep[0], deep[1], deep[2], deep[2]])
    for x, y in [(0, 0), (6, 1), (12, 1), (3, 5), (10, 6), (15, 11), (7, 12), (2, 9), (12, 14)]:
        piece(t, [(x + 1, y), (x, y + 1), (x + 1, y + 1), (x + 2, y + 1), (x + 1, y + 2), (x + 2, y + 2)], c)
    for x, y in [(5, 4), (9, 10), (14, 9), (1, 7), (13, 4), (5, 15)]:
        t.set(x, y, CLEAR)
    mottle(t, 0.09, 0.22, run=1)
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
    ladders = [tones(base, 0.30), tones(base, 0.36)]
    fill(t, mortar)
    for row in range(4):
        for k in range(2):
            x = k * 8 + (4 if row % 2 else 0)
            piece(t, rounded(x, row * 4, 7, 3, cut=0), ladders[(row + k) % 2])
    return t


@texture("bricks")
def bricks(t):
    masonry(t, "#a4513a", rgb("#cdbba8"))
    mottle(t, 0.065, 0.30)
    return t

@texture("mudbricks")
def mudbricks(t):
    masonry(t, "#8d6540", rgb("#4a3328"))
    mottle(t, 0.075, 0.30)
    return t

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
    boards(t, "#b98a4e")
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
    boards(t, WOOD)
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
