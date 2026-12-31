"""The "Classic" style: the flat, quiet, instantly readable 16x16 look of the genre's best
known game, painted from scratch. Rules it follows (docs/TEXTURE_GUIDE.md):

- 4 to 6 shades a material, close in value; the *shares* of each shade do the work.
- Grain in short 2-3 pixel dashes, not single-pixel salt.
- No outlines on full blocks; light from the top left on anything with form.
"""
import math

from canvas import (CLEAR, N, Tile, blob, cells, field, from_art, lum, mix, noise, outline,
                    quantize, ramp, rgb, scatter)

T = {}


def texture(name):
    def keep(f):
        T[name] = lambda: f(Tile("classic:" + name))
        return f
    return keep


def pal(*hexes):
    return [rgb(h) for h in hexes]


def speckle(t, palette, shares, grain=(2, 1), coarse=4, weight=0.6, mask=None):
    """The classic surface: a soft large-scale drift plus short dashes of grain."""
    v = field(t.rng, [(weight, coarse, coarse), (1.0, grain[0], grain[1]), (0.45, 1, 1)])
    return quantize(t, v, palette, shares, mask)


STONE = pal("#5f5f5f", "#6e6e6e", "#7f7f7f", "#8f8f8f", "#9d9d9d")
DIRT = pal("#593d29", "#6f4e34", "#866043", "#9b7455", "#b08a68")
SAND = pal("#bfae7e", "#cfc08f", "#dbd3a0", "#e3dbac", "#ece7c2")


@texture("stone")
def stone(t):
    # Stone reads through long flat dashes: wide grain, narrow range.
    v = field(t.rng, [(0.25, 8, 8), (0.8, 4, 1), (0.7, 2, 2), (0.6, 1, 1)])
    return quantize(t, v, STONE, [5, 16, 48, 23, 8])


@texture("dirt")
def dirt(t):
    speckle(t, DIRT, [8, 22, 38, 24, 8])
    for x, y in scatter(t.rng, 3, gap=5):
        t.set(x, y, rgb("#85786b"))
        t.set(x + 1, y, rgb("#6c5f53"))
    return t


@texture("cobblestone")
def cobblestone(t):
    mortar = pal("#4a4a4a", "#5a5a5a")
    stones = cells(t.rng, 3, 3, jitter=0.85, stretch=1.15)
    tone = [t.rng.choice([-1, 0, 0, 1]) for _ in range(12)]
    grain = field(t.rng, [(1.0, 2, 2), (0.5, 1, 1)])
    ladder = pal("#6b6b6b", "#7c7c7c", "#8b8b8b", "#9b9b9b", "#adadad", "#c0c0c0")
    for i, (k, edge, dx, dy) in enumerate(stones):
        x, y = i % N, i // N
        if edge < 0.95:
            t.set(x, y, mortar[0] if grain[i] < 0.7 else mortar[1])
            continue
        # Each stone is domed: lit towards the top left.
        light = (-dx - dy) * 0.32 + (grain[i] - 0.75) * 1.3 + tone[k]
        t.set(x, y, ladder[max(0, min(5, int(round(light + 2.4))))])
    return t


@texture("planks")
def planks(t):
    wood = pal("#74592f", "#8a6c3a", "#a58449", "#b8945a", "#c29d62")
    grain = field(t.rng, [(1.0, 8, 1), (0.5, 4, 1), (0.2, 1, 1)])
    quantize(t, grain, wood[1:], [16, 34, 34, 16])
    joints = [3, 11, 7, 14]
    for board in range(4):
        top = board * 4
        for x in range(N):
            t.set(x, top + 3, wood[0])
            # The board's upper edge catches the light.
            if t.get(x, top) != wood[4] and x % 5 != 2:
                t.set(x, top, wood[3])
        for y in range(3):
            t.set(joints[board], top + y, wood[0])
    return t


@texture("plank")
def plank_item(t):
    wood = pal("#74592f", "#8a6c3a", "#a58449", "#c29d62")
    for i in range(13):
        x, y = 1 + i, 12 - i * 2 // 3
        for k, c in enumerate([wood[3], wood[2], wood[2], wood[1]]):
            t.put(x, y + k - 1, c)
        if i % 4 == 2:
            t.put(x, y, wood[1])
    return outline(t)


@texture("log_side")
def log_side(t):
    bark = pal("#3b2d17", "#513f21", "#65502b", "#776038", "#8a7246")
    v = field(t.rng, [(1.0, 2, 8), (0.45, 1, 4), (0.2, 1, 1)])
    quantize(t, v, bark, [14, 24, 30, 22, 10])
    # Deep furrows: a few broken vertical cracks.
    for x in [1, 6, 10, 13]:
        y = t.rng.randrange(N)
        for k in range(t.rng.randrange(7, 12)):
            t.set(x + (1 if k > 5 and x % 2 else 0), y + k, bark[0])
            t.set(x + 1 + (1 if k > 5 and x % 2 else 0), y + k, bark[4] if k % 3 else bark[3])
    return t


@texture("log_top")
def log_top(t):
    wood = pal("#7f6438", "#9a7b47", "#b08f55", "#bd9b60", "#c9a86e")
    bark = pal("#3b2d17", "#513f21", "#65502b")
    for y in range(N):
        for x in range(N):
            dx, dy = x - 7.5, y - 7.5
            d = max(abs(dx), abs(dy)) * 0.7 + math.hypot(dx, dy) * 0.3
            if d > 6.3:
                t.set(x, y, bark[t.rng.choice([0, 1, 1, 2])])
                continue
            ring = int(d * 1.15 + t.rng.random() * 0.25) % 2
            t.set(x, y, wood[1] if ring else wood[3 if t.rng.random() < 0.7 else 2])
    for x, y in [(7, 7), (8, 7), (8, 8)]:
        t.set(x, y, wood[0])
    return t


@texture("leaves")
def leaves(t):
    greens = pal("#24471a", "#2f5a22", "#3d702c", "#4c8737", "#62a046")
    v = field(t.rng, [(0.5, 4, 4), (1.0, 2, 2), (0.7, 1, 1)])
    quantize(t, v, [CLEAR, greens[0], greens[1], greens[2], greens[3]], [11, 23, 27, 25, 14])
    # Leaf shapes: little highlights with their own shadow under them.
    for x, y in scatter(t.rng, 7, gap=3.0):
        t.set(x, y, greens[4])
        t.set(x + 1, y, greens[3])
        t.set(x, y + 1, greens[2])
        t.set(x + 1, y + 1, greens[0])
    return t


@texture("grass_top")
def grass_top(t):
    # Grey: the biome tints it.
    greys = pal("#8a8a8a", "#9b9b9b", "#ababab", "#bcbcbc", "#cfcfcf")
    v = field(t.rng, [(0.35, 4, 4), (1.0, 1, 2), (0.8, 1, 1)])
    return quantize(t, v, greys, [10, 23, 34, 23, 10])


@texture("grass_side")
def grass_side(t):
    # A grey fringe over dirt: ragged, with a few long drips.
    greys = pal("#8a8a8a", "#9b9b9b", "#ababab", "#bcbcbc", "#cfcfcf")
    depth = [3, 4, 2, 3, 3, 5, 3, 2, 4, 3, 2, 3, 6, 3, 4, 2]
    for x in range(N):
        for y in range(depth[x]):
            c = greys[t.rng.choice([1, 2, 2, 3, 3, 4] if y == 0 else [0, 1, 2, 2, 3])]
            if y == depth[x] - 1:
                c = greys[t.rng.choice([0, 0, 1])]
            t.set(x, y, c)
    return t


@texture("sand")
def sand(t):
    v = field(t.rng, [(0.4, 4, 2), (1.0, 2, 1), (0.8, 1, 1)])
    return quantize(t, v, SAND, [7, 20, 44, 21, 8])


@texture("gravel")
def gravel(t):
    stones = cells(t.rng, 5, 4, jitter=1.3)
    greys = pal("#57514e", "#6e6663", "#857f7c", "#9a928f", "#b4adaa")
    browns = pal("#4f443b", "#66584c", "#7d6e60", "#928272", "#a99a8a")
    kind = [t.rng.choice([greys, greys, browns]) for _ in range(20)]
    base = [t.rng.choice([1, 2, 2, 3]) for _ in range(20)]
    for i, (k, edge, dx, dy) in enumerate(stones):
        ladder = kind[k]
        if edge < 0.55:
            c = greys[0]
        else:
            lift = 1 if -dx - dy > 1.0 else (-1 if -dx - dy < -1.2 else 0)
            c = ladder[max(0, min(4, base[k] + lift + (1 if t.rng.random() < 0.08 else 0)))]
        t.p[i] = c
    return t


@texture("bedrock")
def bedrock(t):
    v = field(t.rng, [(0.8, 4, 4), (1.0, 2, 2), (0.6, 1, 1)])
    return quantize(t, v, pal("#2b2b2b", "#454545", "#5c5c5c", "#767676", "#9a9a9a"), [26, 24, 24, 17, 9])


def ore(t, gem):
    stone(t)
    rock = pal("#4d4d4d", "#b4b4b4")
    spots = [(2, 3), (9, 1), (6, 6), (1, 11), (12, 8), (8, 12)]
    shapes = [["AB..", "BBCA", ".C.."], [".A", "BC"], ["AAB.", ".ABC", "...C"], ["BA.", "CBC"], [".A.", "ABC", ".C."], ["A.", "BC"]]
    for (x, y), art in zip(spots, shapes):
        x, y = x + t.rng.randrange(-1, 2), y + t.rng.randrange(-1, 2)
        filled = [(x + i, y + j) for j, row in enumerate(art) for i, ch in enumerate(row) if ch != "."]
        # A dark socket under and right of each nugget sets it into the rock.
        for fx, fy in filled:
            for dx, dy in [(1, 0), (0, 1), (1, 1)]:
                if (fx + dx, fy + dy) not in filled:
                    t.set(fx + dx, fy + dy, rock[0])
        for fx, fy in filled:
            ch = art[fy - y][fx - x]
            t.set(fx, fy, gem["ABC".index(ch)])
        t.set(filled[0][0], filled[0][1] - 1, rock[1])
    return t


@texture("coal_ore")
def coal_ore(t):
    return ore(t, pal("#4a4a4a", "#2e2e2e", "#151515"))


@texture("iron_ore")
def iron_ore(t):
    return ore(t, pal("#f0d0bc", "#d8af93", "#a7765c"))


@texture("glass")
def glass(t):
    frame = pal("#c5e4ea", "#dff3f6", "#8fbcc6")
    for i in range(N):
        t.set(i, 0, frame[1])
        t.set(0, i, frame[1])
        t.set(i, 15, frame[2])
        t.set(15, i, frame[2])
    t.set(0, 0, frame[0])
    # Two clean glints; the rest is nothing.
    for x, y in [(3, 5), (4, 4), (5, 3), (3, 6), (10, 12), (11, 11), (12, 10)]:
        t.set(x, y, frame[1])
    for x, y in [(4, 5), (5, 4), (11, 12), (12, 11)]:
        t.set(x, y, (223, 243, 246, 110))
    return t


@texture("ice")
def ice(t):
    blues = [(c[0], c[1], c[2], 190) for c in pal("#7ea8f0", "#8fb8f8", "#9cc4fc", "#b4d4ff", "#dbeaff")]
    v = field(t.rng, [(1.0, 8, 8), (0.5, 4, 2), (0.2, 1, 1)])
    quantize(t, v, blues[:4], [16, 40, 30, 14])
    for x0, y0, n in [(2, 6, 5), (9, 13, 6), (8, 3, 4)]:
        for k in range(n):
            t.set(x0 + k, y0 - k, blues[4])
    return t


@texture("water")
def water(t):
    blues = [(c[0], c[1], c[2], 180) for c in pal("#2c4fbf", "#3159cc", "#3766d6", "#4a7ce3")]
    v = field(t.rng, [(1.0, 8, 4), (0.8, 4, 2), (0.15, 1, 1)])
    return quantize(t, v, blues, [20, 40, 28, 12])


@texture("snow")
def snow(t):
    v = field(t.rng, [(1.0, 8, 8), (0.6, 2, 2), (0.35, 1, 1)])
    return quantize(t, v, pal("#dce7ee", "#e9f1f5", "#f4f9fb", "#ffffff"), [10, 26, 40, 24])


@texture("clay")
def clay(t):
    v = field(t.rng, [(0.8, 8, 2), (1.0, 4, 2), (0.3, 1, 1)])
    return quantize(t, v, pal("#8c92a1", "#999fae", "#a2a8b6", "#aeb3bf"), [12, 30, 42, 16])


@texture("mud")
def mud(t):
    speckle(t, pal("#2a211c", "#352a24", "#3e322b", "#483b32", "#584a3e"), [12, 24, 36, 20, 8], grain=(4, 2))
    for x, y in scatter(t.rng, 4, gap=5):
        t.set(x, y, rgb("#75655a"))
        t.set(x + 1, y, rgb("#584a3e"))
    return t


@texture("salt")
def salt(t):
    v = field(t.rng, [(0.6, 4, 4), (1.0, 2, 2), (0.6, 1, 1)])
    quantize(t, v, pal("#d8d2d0", "#e6e1df", "#f0eceb", "#faf8f7"), [12, 30, 36, 22])
    for x, y in scatter(t.rng, 6, gap=4):
        t.set(x, y, rgb("#ffffff"))
        t.set(x + 1, y + 1, rgb("#bdb5b8"))
    return t


@texture("peat_moss")
def peat_moss(t):
    speckle(t, pal("#2f2414", "#43361c", "#584a24", "#6d6130", "#857a3e"), [14, 24, 32, 20, 10], grain=(1, 2))
    return t


@texture("cave_moss")
def cave_moss(t):
    v = field(t.rng, [(0.6, 4, 4), (1.0, 2, 2), (0.7, 1, 1)])
    quantize(t, v, pal("#31521f", "#3f6827", "#4f7d2f", "#62933a", "#7bab47"), [12, 24, 34, 20, 10])
    return t


@texture("slate")
def slate(t):
    v = field(t.rng, [(0.5, 8, 8), (1.0, 8, 1), (0.3, 2, 1)])
    quantize(t, v, pal("#34353b", "#42434a", "#4e4f57", "#5b5c66", "#6a6b76"), [10, 24, 40, 18, 8])
    for x0, y, n in [(1, 3, 6), (9, 8, 5), (3, 13, 7)]:
        for k in range(n):
            t.set(x0 + k, y + (1 if k > n // 2 else 0), rgb("#2a2b30"))
    return t


@texture("dripstone")
def dripstone(t):
    v = field(t.rng, [(1.0, 2, 8), (0.6, 4, 4), (0.35, 1, 1)])
    return quantize(t, v, pal("#6e5546", "#836757", "#957866", "#a78b76", "#bba08a"), [10, 24, 36, 20, 10])


@texture("sandstone_unused")
def unused(t):
    return t


def brickwork(t, colours, mortar, w=8, h=4):
    """Running bond with a lit top edge on every brick."""
    grain = field(t.rng, [(1.0, 2, 1), (0.7, 1, 1)])
    tone = {}
    for y in range(N):
        row = y // h
        for x in range(N):
            xx = (x + (w // 2 if row % 2 else 0)) % N
            if y % h == h - 1 or xx % w == w - 1:
                t.set(x, y, mortar[0] if grain[y * N + x] < 0.9 else mortar[1])
                continue
            key = (row, xx // w)
            if key not in tone:
                tone[key] = t.rng.choice([1, 2, 2, 3])
            level = tone[key]
            if y % h == 0:
                level += 1
            elif y % h == h - 2:
                level -= 1
            if grain[y * N + x] > 1.25:
                level += 1
            elif grain[y * N + x] < 0.45:
                level -= 1
            t.set(x, y, colours[max(0, min(4, level))])
    return t


@texture("bricks")
def bricks(t):
    return brickwork(t, pal("#743525", "#8a3f2c", "#9a4d38", "#ac5c45", "#c07257"), pal("#b5aaa0", "#c8beb4"))


@texture("mudbricks")
def mudbricks(t):
    return brickwork(t, pal("#5c4129", "#6e4e31", "#825e3c", "#956f49", "#a98259"), pal("#4a3521", "#5c4129"))


@texture("kiln_front")
def kiln_front(t):
    bricks(t)
    soot_ = pal("#141010", "#241c1a", "#3a2e2a")
    for y in range(5, 14):
        half = 4 if y > 6 else 3
        for x in range(8 - half, 8 + half):
            t.set(x, y, soot_[0] if y > 8 else soot_[1])
    for x in range(5, 11):
        t.set(x, 4, rgb("#6b6561"))
    for x in range(4, 12):
        t.set(x, 14, rgb("#8d8681"))
    for x, y, c in [(6, 12, "#c8481c"), (7, 12, "#ffb22e"), (8, 12, "#ff8c1a"), (9, 12, "#a83612"), (7, 11, "#ffd45c"), (8, 11, "#c8481c")]:
        t.set(x, y, rgb(c))
    return t


@texture("soot")
def soot(t):
    speckle(t, pal("#0e0c0c", "#171313", "#201b1a", "#2b2523"), [20, 36, 30, 14])
    return t


@texture("crafting_bench_top")
def bench_top(t):
    planks(t)
    edge = pal("#4a3318", "#6b4c26", "#d2b074")
    for i in range(N):
        t.set(i, 0, edge[1])
        t.set(0, i, edge[1])
        t.set(i, 15, edge[0])
        t.set(15, i, edge[0])
    for i in range(2, 14):
        t.set(i, 2, edge[2])
        t.set(2, i, edge[2])
        t.set(i, 13, edge[0])
        t.set(13, i, edge[0])
    for i in range(3, 13):
        for k in (6, 9):
            t.set(i, k, edge[0])
            t.set(k, i, edge[0])
    return t


@texture("crafting_bench_side")
def bench_side(t):
    planks(t)
    wood = pal("#4a3318", "#6b4c26")
    for i in range(N):
        t.set(i, 0, rgb("#d2b074"))
        t.set(i, 1, wood[1])
        t.set(i, 2, wood[0])
    for y in range(3, N):
        for x in (0, 1, 14, 15):
            t.set(x, y, wood[1] if x in (0, 14) else wood[0])
    # A saw and a hammer hung on the front.
    from_art(t, ["..ss..", ".s..s.", "mmmmmm", "mmmmmm", "t.t.t."], {"s": wood[0], "m": rgb("#b9bcc2"), "t": rgb("#7d8088")}, 2, 6)
    from_art(t, ["hhh", "hhh", ".w.", ".w.", ".w."], {"h": rgb("#8b8e96"), "w": wood[0]}, 10, 6)
    return t


@texture("torch")
def torch(t):
    wood = pal("#4f3b1f", "#6e542c", "#8c6d3b")
    for y in range(6, 16):
        t.set(7, y, wood[1] if y % 3 else wood[2])
        t.set(8, y, wood[0])
    for x, y, c in [(7, 6, "#fff6b0"), (8, 6, "#ffd23a"), (7, 7, "#ffc12e"), (8, 7, "#e8701a"), (7, 5, "#fffbe0"), (8, 5, "#fff0a0")]:
        t.set(x, y, rgb(c))
    return t


@texture("training_dummy")
def dummy(t):
    v = field(t.rng, [(1.0, 2, 1), (0.5, 1, 1)])
    quantize(t, v, pal("#a98c5a", "#bda06a", "#cfb37c", "#dfc690"), [16, 32, 34, 18])
    for y in (4, 11):
        for x in range(N):
            t.set(x, y, rgb("#7a5c34") if x % 4 != 3 else rgb("#8f7044"))
    for r, c in [(5, "#b23a2e"), (3, "#e8e0d0"), (1, "#b23a2e")]:
        for y in range(N):
            for x in range(N):
                if math.hypot(x - 7.5, y - 7.5) <= r - 0.5:
                    t.set(x, y, rgb(c))
    return t
