"""More Classic blocks. Structured ones are placed by hand, one digit a pixel (0 darkest);
grainy ones come from noise. All layouts are our own."""
from canvas import N, field, quantize, ramp, rgb, scatter
from classic import T, pal, texture


def sculpt(t, shape, tones, gap=0, depth=3.2, grain=0.16):
    """The method that works for the cobblestone, for any hand-drawn layout. `shape` is 16 rows
    of letters, one letter a piece, '.' the gap. Every piece is shaded as one solid thing: lit
    at its top left, falling away to its bottom right, with a bright upper lip, a dark foot and
    a few short chips. `tones` run darkest to lightest (six of them)."""
    assert len(shape) == N and all(len(r) == N for r in shape), [len(r) for r in shape]
    tones = pal(*tones)
    pieces = {}
    for y, row in enumerate(shape):
        for x, ch in enumerate(row):
            if ch == ".":
                t.set(x, y, tones[gap])
            else:
                pieces.setdefault(ch, []).append((x, y))
    for own in pieces.values():
        # Measured from one of its pixels, the short way round, so a piece may wrap.
        ox, oy = own[0]
        near = {(x, y): ((x - ox + 8) % N - 8, (y - oy + 8) % N - 8) for x, y in own}
        x0, x1 = min(p[0] for p in near.values()), max(p[0] for p in near.values())
        y0, y1 = min(p[1] for p in near.values()), max(p[1] for p in near.values())
        for (x, y), (px, py) in near.items():
            across = (px - x0) / max(1, x1 - x0)
            down = (py - y0) / max(1, y1 - y0)
            level = 4.6 - depth * (across * 0.45 + down * 0.55)
            if (x, (y - 1) % N) not in near:
                level += 0.9
            if (x, (y + 1) % N) not in near:
                level -= 0.9
            t.set(x, y, tones[max(1, min(5, int(round(level))))])
        for x, y in own:
            if t.rng.random() < grain:
                step = t.rng.choice([-1, 1])
                for q in ((x, y), ((x + 1) % N, y)):
                    if q in near:
                        level = tones.index(t.get(*q))
                        t.set(*q, tones[max(1, min(5, level + step))])
    return t


def placed(t, rows, *hexes):
    tones = pal(*hexes)
    assert len(rows) == N and all(len(r) == N for r in rows)
    for y, row in enumerate(rows):
        for x, ch in enumerate(row):
            t.set(x, y, tones[int(ch, 36)])
    return t


STONE_TONES = ("#4f4f4f", "#636363", "#767676", "#878787", "#989898", "#ababab")
# Four bricks with chipped corners and uneven joints: nothing in it is a ruled line.
STONE_BRICKS = [
    "aaaaaaa.bbbbbbb.",
    "aaaaaaa.bbbbbbbb",
    "aaaaaaa..bbbbbb.",
    "aaaaaa..bbbbbbb.",
    "aaaaaaa.bbbbbbb.",
    "aaaaaaa.bbbbbbb.",
    ".aaaaa...bbbbb..",
    "................",
    "ccc.ddddddd.cccc",
    "ccc.ddddddd.cccc",
    "cc..dddddddd.ccc",
    "ccc.ddddddd.cccc",
    "cccc.dddddd.cccc",
    "ccc.ddddddd.cccc",
    "cc...ddddd...ccc",
    "................",
]
@texture("stone_bricks")
def stone_bricks(t):
    return sculpt(t, STONE_BRICKS, STONE_TONES, depth=2.4, grain=0.2)

@texture("mossy_stone_bricks")
def mossy_stone_bricks(t):
    stone_bricks(t)
    green = pal("#2f3d27", "#3b4d2e", "#4b6338", "#5c7a43", "#6f9150", "#86a862")
    # Moss spreading out of the joints, keeping the depth of the brick under it.
    grey = pal(*STONE_TONES)
    under = [grey.index(c) for c in t.p]
    for x, y, r in [(1, 8, 3.6), (7, 7, 2.6), (13, 14, 3.4), (9, 0, 2.2), (15, 3, 2.0)]:
        for py in range(N):
            for px in range(N):
                d = ((((px - x + 8) % N) - 8) ** 2 + (((py - y + 8) % N) - 8) ** 2) ** 0.5
                if d < r - 1 or (d < r and t.rng.random() < 0.55):
                    t.set(px, py, green[under[py * N + px]])
    return t


@texture("sandstone")
def sandstone(t):
    return sculpt(t, [
        "aaaaaaaaaaaaaaaa", "aaaaaaaaaaaaaaaa", "aaaaaaaaaaaaaaaa", "...aa......a....",
        "bbbbbbb.ccccccc.", "bbbbbbbbcccccccc", "bbbbbbb.ccccccc.", "bbbbbbb..ccccccc",
        ".bbbbb...cccccc.", "....b..........c", "dddd.eeeeeee.ddd", "ddddeeeeeeeeeddd",
        "dddd.eeeeeee.ddd", "ddd..eeeeeeee.dd", "dddd.eeeeee..ddd", "................",
    ], ("#a8925c", "#b9a46b", "#c9b67c", "#d6c58c", "#e2d39d", "#eee2b2"), depth=2.2, grain=0.14)

@texture("iron_block")
def iron_block(t):
    # One solid slab of metal: a bevelled rim, and a soft sheen running corner to corner.
    c = pal("#8b8b8b", "#a9a9a9", "#c2c2c2", "#d3d3d3", "#e2e2e2", "#f3f3f3")
    grain = field(t.rng, [(1.0, 4, 1), (0.6, 2, 1), (0.25, 1, 1)])
    for y in range(N):
        for x in range(N):
            d = x + y
            level = 4 if 6 <= d <= 11 or 22 <= d <= 24 else (3 if d < 20 else 2)
            g = grain[y * N + x]
            level += 1 if g > 1.3 else (-1 if g < 0.55 else 0)
            if x == 0 or y == 0:
                level = 5
            elif x == 15 or y == 15:
                level = 0
            elif x == 1 or y == 1:
                level = 4
            elif x == 14 or y == 14:
                level = 1
            t.set(x, y, c[max(0, min(5, level))])
    return t

ROCK = [
    "aaaaaa.bbbbbbbbb", "aaaaaaabbbbbbbbb", "aaaaaaaabbbbbbba", ".aaaaaa..bbbbb..",
    "cccc.ddddddd.ccc", "cccccddddddddccc", "ccccddddddddcccc", "ccc.ddddddd..ccc",
    "c....ddddd.eeee.", "ffffff....eeeeee", "fffffffgg.eeeeee", "ffffffggggeeeeee",
    "fffff.ggggg.eee.", ".fff..gggggg....", "hhhh.hhgggg.hhhh", "hhhhhhh...hhhhhh",
]


def gems(t, spots, dark, mid, light, glint):
    """Gem chips set into rock, each with a shadow under and to the right."""
    sculpt(t, ROCK, ("#6c6c6c", "#747474", "#7e7e7e", "#888888", "#929292", "#9d9d9d"), gap=1, depth=2.0, grain=0.14)
    shapes = [[(0, 0, 3), (1, 0, 2), (0, 1, 2), (1, 1, 1), (2, 1, 1)],
              [(1, 0, 3), (0, 1, 2), (1, 1, 2), (2, 1, 1), (1, 2, 1)],
              [(0, 0, 2), (1, 0, 3), (2, 0, 1), (1, 1, 1)]]
    tones = [rgb(c) for c in (dark, mid, light, glint)]
    for x, y, which in spots:
        own = {(x + dx, y + dy) for dx, dy, _ in shapes[which]}
        for px, py in own:
            for q in ((px + 1, py), (px, py + 1)):
                if q not in own:
                    t.set(*q, rgb("#4d4d4d"))
        for dx, dy, level in shapes[which]:
            t.set(x + dx, y + dy, tones[level])
    return t


SPOTS = [(2, 2, 0), (10, 1, 1), (6, 6, 2), (12, 8, 0), (1, 10, 1), (8, 12, 0)]


@texture("gold_ore")
def gold_ore(t):
    return gems(t, SPOTS, "#a8741a", "#d9a32a", "#f7d448", "#fff3a8")


@texture("aqua_ore")
def aqua_ore(t):
    return gems(t, [(3, 1, 1), (11, 3, 0), (5, 7, 0), (12, 11, 2), (2, 12, 2), (8, 9, 1)], "#1c7f86", "#2fb6b8", "#6fe2dc", "#d6fffa")


@texture("red_rock")
def red_rock(t):
    return sculpt(t, [
        "aaa.bbbb.cccc.aa", "aaaabbbbbccccaaa", "aaa.bbbb..cc.aaa", ".d...bb.eee...a.",
        "ddddd..eeeee.fff", "ddddd.eeeeeefff.", ".ddd..eeee..ffff", "gg.d.hhh.iii.ff.",
        "gggghhhhhiiiiggg", "ggg.hhhh.iiiiggg", ".g...hh...iii.g.", "jjj.k..lll....jj",
        "jjjkkkkllllmmmjj", "jj.kkkk.lllmmmm.", "a...kk..cc.mm..a", "aa.bbb.cccc...aa",
    ], ("#2f1212", "#4a1c1c", "#632626", "#7a3131", "#914141", "#a95a54"), gap=1, depth=3.4, grain=0.18)

@texture("glass_rock")
def glass_rock(t):
    return sculpt(t, [
        "aaaaa.bbbbbbb.aa", "aaaaaabbbbbbbaaa", "aaaa.ccbbbbb.aaa", "aaa.cccc.bb..daa",
        "a..ccccccc..ddd.", "eeeccccccc.ddddd", "eeee.cccc.fddddd", "eeeee.c..fff.ddd",
        "eeee..ggffffff.e", ".ee.ggggfffff...", "h..gggggg.fff.hh", "hhhgggggg..f.hhh",
        "hhhhgggg.iiihhhh", "hhh..gg.iiiii.hh", "jj.bbb..iiii..jj", "aaaaa.bbbbb.jjja",
    ], ("#0b0912", "#140f20", "#1d1630", "#2a1f45", "#3c2c61", "#5a4589"), depth=3.8, grain=0.12)

@texture("bookshelf")
def bookshelf(t):
    wood = pal("#5a4324", "#74592f", "#98773f", "#b8945a")
    for y in range(N):
        for x in range(N):
            t.set(x, y, wood[0])
    for top in (0, 8):
        for x in range(N):
            t.set(x, top, wood[3])
            t.set(x, top + 7, wood[1])
    spines = [("#8a2f2a", "#b54a40"), ("#2f5a3c", "#478257"), ("#2d4478", "#456aa8"), ("#8a6a24", "#bd9638"), ("#5e3766", "#85528f")]
    for top, books in [(1, [(0, 2, 0, 0), (2, 1, 3, 1), (3, 2, 2, 0), (6, 2, 1, 1), (8, 1, 4, 0), (9, 2, 0, 0), (12, 2, 3, 1), (14, 2, 2, 0)]),
                       (9, [(0, 1, 1, 0), (1, 2, 2, 0), (4, 2, 4, 1), (6, 1, 3, 0), (7, 2, 0, 0), (10, 2, 1, 0), (12, 1, 2, 1), (13, 2, 0, 0)])]:
        for x, width, colour, short in books:
            dark, light = (rgb(c) for c in spines[colour])
            for y in range(top + short, top + 6):
                for i in range(width):
                    t.set(x + i, y, light if i == 0 else dark)
            t.set(x, top + short + 1, rgb("#d8c890"))
    return t


@texture("wool")
def wool(t):
    # Soft curls in no particular rows: little crescents of light over shade.
    v = field(t.rng, [(0.6, 4, 4), (1.0, 2, 2), (0.3, 1, 1)])
    c = pal("#c6c6c6", "#d3d3d3", "#dedede", "#e8e8e8", "#f2f2f2", "#fcfcfc")
    quantize(t, v, c[1:5], [16, 34, 34, 16])
    for x, y in scatter(t.rng, 16, gap=3.2):
        side = t.rng.choice([1, -1])
        for dx, dy, level in [(0, 0, 5), (side, 0, 4), (-side, 1, 4), (0, 1, 1), (side, 1, 1), (side, 2, 0)]:
            t.set(x + dx, y + dy, c[level])
    return t

@texture("hay")
def hay(t):
    v = field(t.rng, [(1.0, 1, 8), (0.7, 1, 4), (0.3, 1, 1)])
    quantize(t, v, pal("#8a6a14", "#a8841c", "#c4a128", "#dcbc38", "#efd456"), [10, 22, 34, 22, 12])
    for y in (3, 12):
        for x in range(N):
            t.set(x, y, rgb("#8c3a24") if x % 3 else rgb("#a84a2c"))
            t.set(x, y + 1, rgb("#6a2a1a"))
    return t


SHOWCASE = ["cobblestone", "stone_bricks", "mossy_stone_bricks", "sandstone", "iron_block", "gold_ore",
            "aqua_ore", "red_rock", "glass_rock", "bookshelf", "wool", "hay"]
