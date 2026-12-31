"""More Classic blocks. Structured ones are placed by hand, one digit a pixel (0 darkest);
grainy ones come from noise. All layouts are our own."""
from canvas import N, field, noise, quantize, rgb, scatter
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
    # Smooth, quiet stone: a pale ragged cap, faint streaks, two darker beds at the foot.
    c = pal("#a99a6e", "#baab7d", "#c8ba8b", "#d2c596", "#dacea1", "#e3d8ae")
    v = field(t.rng, [(0.5, 8, 2), (1.0, 4, 1), (0.35, 1, 1)])
    quantize(t, v, c[2:5], [18, 62, 20])
    cap = [3, 3, 4, 3, 2, 3, 3, 4, 3, 3, 2, 2, 3, 4, 3, 3]
    for x in range(N):
        for y in range(cap[x]):
            t.set(x, y, c[5] if y < cap[x] - 1 else c[4])
        t.set(x, cap[x], c[2])
    for x, y in enumerate([11, 11, 11, 10, 10, 11, 11, 11, 12, 12, 11, 11, 10, 11, 11, 11]):
        t.set(x, y, c[1])
    for x in range(N):
        t.set(x, 14, c[1] if x % 7 else c[2])
        t.set(x, 15, c[0])
    return t

@texture("iron_block")
def iron_block(t):
    # A pale cast slab: thin bevel, three faint rolled bands, a little shine at one corner.
    c = pal("#9b9b9b", "#b6b6b6", "#c9c9c9", "#d4d4d4", "#dedede", "#eeeeee")
    for y in range(N):
        for x in range(N):
            level = 3
            if y in (4, 8, 12):
                level = 2
            elif y in (5, 9, 13):
                level = 4
            if x == 0 or y == 0:
                level = 5
            elif x == 15 or y == 15:
                level = 0 if (x, y) != (15, 0) else 3
            elif x == 14 or y == 14:
                level = 1
            t.set(x, y, c[level])
    for x, y in [(2, 2), (3, 2), (4, 2), (2, 3)]:
        t.set(x, y, c[5])
    return t

# Ore chips, drawn by hand: 1 shadowed edge to 4 glint. Irregular, and no two alike.
CHIPS = [[".34.", "2332", ".211"], ["34.", "232", ".21", "..1"], [".3.", "432", ".21"], ["4..", "33.", "122"],
         [".43", "322", "21."], ["33", "21"]]


def gems(t, spots, dark, mid, light, glint):
    """Ore set flush into ordinary Classic stone, with only a sliver of shade under it."""
    t.p = T["stone"]().p
    tones = [rgb(c) for c in (dark, mid, light, glint)]
    for x, y, which in spots:
        own = {(x + i, y + j): int(ch) for j, row in enumerate(CHIPS[which]) for i, ch in enumerate(row) if ch != "."}
        for px, py in own:
            if (px, py + 1) not in own:
                t.set(px, py + 1, rgb("#686868"))
        for (px, py), level in own.items():
            t.set(px, py, tones[level - 1])
    return t


SPOTS = [(2, 1, 0), (10, 2, 3), (5, 6, 1), (12, 7, 2), (1, 11, 4), (8, 11, 0), (13, 13, 5)]


@texture("gold_ore")
def gold_ore(t):
    return gems(t, SPOTS, "#9a7426", "#c99a2e", "#e8c653", "#f9e89a")

@texture("aqua_ore")
def aqua_ore(t):
    return gems(t, [(3, 2, 1), (10, 1, 0), (7, 6, 4), (1, 8, 2), (12, 9, 3), (5, 12, 0), (11, 13, 5)],
                "#2b6e73", "#3f9a9c", "#6cc4c1", "#b5e8e2")

@texture("red_rock")
def red_rock(t):
    # Lumpy and directionless: noise pushed about by more noise, then a few pits and flecks.
    push = noise(t.rng, 4, 4)
    fine = noise(t.rng, 2, 2)
    grit = noise(t.rng, 1, 1)
    v = [fine(x + push(x, y) * 4, y + push(y, x) * 4) + 0.5 * grit(x, y) for y in range(N) for x in range(N)]
    c = pal("#3f2322", "#52302e", "#633a37", "#71443f", "#80504a", "#93645c")
    quantize(t, v, c[1:5], [18, 34, 32, 16])
    for x, y in scatter(t.rng, 6, gap=4):
        t.set(x, y, c[0])
        t.set(x + 1, y, c[0])
        t.set(x, y + 1, c[5])
    return t

@texture("glass_rock")
def glass_rock(t):
    # Nearly black, with a few soft violet blooms rather than a pattern.
    v = field(t.rng, [(0.9, 4, 4), (0.8, 2, 2), (0.3, 1, 1)])
    c = pal("#0f0c17", "#17121f", "#1f192b", "#2a2139", "#3b2e52", "#584678")
    return quantize(t, v, c, [26, 34, 20, 11, 6, 3])

@texture("bookshelf")
def bookshelf(t):
    wood = pal("#3a2a16", "#6f5630", "#8f7240", "#ac8c52")
    for y in range(N):
        for x in range(N):
            t.set(x, y, wood[0])
    grain = field(t.rng, [(1.0, 4, 1), (0.6, 1, 1)])
    for y, level in [(0, 3), (7, 3), (8, 1), (15, 2)]:
        for x in range(N):
            t.set(x, y, wood[max(1, min(3, level + (1 if grain[y * N + x] > 1.2 else -1 if grain[y * N + x] < 0.5 else 0)))])
    # (width, rows of empty space above, colour), left to right; -1 is a gap on the shelf.
    spines = [("#6e332d", "#8c4a40"), ("#3c5540", "#537056"), ("#36486a", "#4c618a"), ("#7a6430", "#98813f"), ("#56405a", "#705674")]
    shelves = [(1, [(2, 0, 0), (1, 1, 3), (2, 0, 2), (1, -1, 0), (2, 1, 1), (1, 0, 4), (2, 0, 3), (1, 2, 0), (2, 0, 2), (2, 1, 1)]),
               (9, [(1, 1, 2), (2, 0, 1), (2, 0, 4), (1, 2, 3), (2, 0, 0), (1, -1, 0), (1, 1, 1), (2, 0, 2), (2, 0, 3), (2, 1, 0)])]
    for top, books in shelves:
        x = 0
        for width, short, colour in books:
            if short >= 0:
                dark, light = (rgb(h) for h in spines[colour])
                for i in range(width):
                    for y in range(top + short, top + 6):
                        t.set(x + i, y, light if i == 0 else dark)
                    t.set(x + i, top + short + 1, rgb("#b9a878"))
                t.set(x + width - 1, top + 5, rgb("#2a1f14"))
            x += width
    return t

@texture("wool")
def wool(t):
    # Very close whites in small soft tufts; contrast is what made it look like static.
    v = field(t.rng, [(0.4, 4, 4), (1.0, 2, 2)])
    c = pal("#d6d6d6", "#dedede", "#e5e5e5", "#ececec", "#f2f2f2")
    quantize(t, v, c[1:4], [26, 48, 26])
    for x, y in scatter(t.rng, 14, gap=3.2):
        t.set(x, y, c[4])
        t.set(x + 1, y, c[4])
        t.set(x, y + 1, c[0])
        t.set(x - 1, y + 1, c[1])
    return t

@texture("hay")
def hay(t):
    # Muted straw in fine upright strands, tied with two narrow cords.
    v = field(t.rng, [(0.8, 1, 8), (1.0, 1, 4), (0.55, 1, 1)])
    c = pal("#7d6627", "#96792f", "#ad8f3a", "#c0a449", "#d2ba62")
    quantize(t, v, c, [10, 23, 34, 23, 10])
    for y in (3, 12):
        for x in range(N):
            t.set(x, y - 1, c[4] if x % 3 == 0 else c[3])
            t.set(x, y, rgb("#6f3f2a") if x % 4 else rgb("#85503a"))
            t.set(x, y + 1, c[0])
    return t


@texture("hay_top")
def hay_top(t):
    c = pal("#7d6627", "#96792f", "#ad8f3a", "#c0a449", "#d2ba62")
    wobble = noise(t.rng, 2, 2)
    for y in range(N):
        for x in range(N):
            d = max(abs(x - 7.5), abs(y - 7.5)) + wobble(x, y) * 1.6
            t.set(x, y, c[[3, 2, 1][int(d) % 3] + (1 if t.rng.random() < 0.2 else 0)])
    return t


# Blocks whose top differs from their sides.
TOPS = {"bookshelf": "planks", "hay": "hay_top"}

SHOWCASE = ["cobblestone", "stone_bricks", "mossy_stone_bricks", "sandstone", "iron_block", "gold_ore",
            "aqua_ore", "red_rock", "glass_rock", "bookshelf", "wool", "hay"]
