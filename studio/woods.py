"""Classic woods, cut from one template each so they read as a family: bark, cut end, planks
and leaves. A wood is mostly just colours.

The rule from review: a texture flows one way (bark up and down, planks across) or every way
(leaves), never diagonally, and the edge of a block mustn't show in a wall of it."""
import random

from canvas import CLEAR, N, field, quantize, scatter
from classic import pal, texture, T
from classic_more import placed

# Bark is one-pixel columns cut into short pieces, each one shade, mostly the middle one. No
# piece runs the height of the block, so it grows upwards without ruling lines down a trunk.
BARK_SHARES = (6, 17, 45, 20, 12)  # darkest to lightest


# Birch lies across instead: near-white with short pale dashes, and a few thick dark knots.
BIRCH_PALE = ("#fbfaf6", "#eae8e0", "#d3d1c4", "#b7b5a6")  # skin, lightest first
BIRCH_DARK = ("#2f2d26", "#605d51", "#8e8b7c")  # core, edge and shadow of a knot
# (x, y, length, shade) of the pale dashes
BIRCH_DASHES = [(2, 0, 4, 2), (10, 0, 3, 1), (6, 1, 3, 1), (13, 2, 4, 2), (0, 3, 3, 1), (7, 4, 4, 2),
                (3, 5, 3, 3), (12, 6, 3, 1), (8, 7, 3, 2), (15, 8, 4, 1), (5, 9, 4, 2), (11, 9, 2, 3),
                (1, 10, 2, 1), (9, 11, 4, 1), (14, 12, 3, 2), (2, 13, 4, 2), (7, 14, 3, 1), (12, 15, 4, 2)]
# Knots, one string a row: D core, e edge. Placed by their top left corner.
# Each its own shape: a long bar, a stepped one that wraps the edge, and two small ticks.
BIRCH_KNOTS = [(3, 2, [".eDDDDe", "....ee"]), (13, 7, ["..eDD", "eDDDDe", "ee"]),
               (7, 11, ["eDe"]), (4, 14, ["DDe", ".e"])]


# Planks: four boards, each lit along its top and falling into shade towards a broken seam.
# 0 the deepest seam, 5 the lit edge.
BOARDS = [
    "5554444455555444", "4443333444433344", "3322223333222333", "1100011111000011",
    "4455555444444555", "3344444433344433", "2223332222233322", "1111000011111100",
    "5544444555444445", "4433344443333444", "3333222233322233", "0001111110000111",
    "4444555554444444", "3333444443334443", "2222233322222333", "1100001111110000",
]
JOINTS = (12, 4, 9, 1)  # the column each board ends at


# name: bark tones, wood tones, leaf tones (all dark to light)
WOODS = {
    "oak": (("#3a2c17", "#4b3a1f", "#5b4827", "#6c5630", "#7d653a"),
            ("#5c4827", "#73592f", "#9a7b43", "#ab8a4d", "#b99757", "#c4a461"),
            ("#285019", "#356422", "#43782c", "#528c37", "#62a044")),
    "birch": (("#3b3a34", "#6f6d64", "#c9c7bc", "#dbd9cf", "#e9e7de"),
              ("#8a7a52", "#a3915f", "#c0ae7a", "#ccbb86", "#d6c692", "#dfd09e"),
              ("#3f5a2a", "#507033", "#63863e", "#789b4a", "#8fb059")),
    "spruce": (("#1f1409", "#2b1d0e", "#372614", "#43301a", "#503a20"),
               ("#35250f", "#47321a", "#634826", "#70522d", "#7c5c34", "#88663c"),
               ("#1c3522", "#25452c", "#2f5537", "#3a6643", "#477850")),
    "dark_oak": (("#140d05", "#1f1509", "#2b1e0e", "#372713", "#443119"),
                 ("#1f1408", "#2d1e0d", "#3f2b14", "#4a3319", "#553b1e", "#604424"),
                 ("#1a3a10", "#234a16", "#2d5b1d", "#386c25", "#457e2f")),
    "jungle": (("#342a10", "#453817", "#56471f", "#675628", "#796732"),
               ("#6e4c35", "#85593f", "#a07154", "#ac7d5e", "#b78868", "#c19473"),
               ("#235414", "#2f6a1a", "#3c8021", "#4b972a", "#5cae35")),
    "acacia": (("#43403a", "#525049", "#615e57", "#706d65", "#807c73"),
               ("#6e3a1d", "#8a4a24", "#a85d30", "#b56938", "#c17440", "#cc8049"),
               ("#3d4c1a", "#4e6021", "#60742a", "#738834", "#889d40")),
    # the owner's mod wood: its cut end uses the colours of their planks
    "red_cedar": (("#2a1f1b", "#392a24", "#4a362e", "#5b433a", "#6d5246"),
                  ("#39312b", "#483932", "#664a41", "#705246", "#8a6553", "#977060"),
                  ("#1d3020", "#294129", "#365431", "#47693a", "#5c8046")),
}
ORDER = list(WOODS)


def _bark_rows():
    """The same pieces for every wood."""
    rng = random.Random("craftmjne:classic:bark")
    columns, before = [], [None] * N
    for x in range(N):
        column = [None] * N
        y = start = rng.randrange(N)
        last = None
        while y < start + N:
            length = min(rng.choice([2, 2, 3, 3, 4, 5, 6]), start + N - y)
            while True:
                tone = rng.choices(range(5), BARK_SHARES)[0]
                beside = before[y % N]
                # not the same shade twice running, and no two dark pieces side by side
                if tone != last and not (tone < 2 and beside is not None and beside < 2):
                    break
            for k in range(length):
                column[(y + k) % N] = tone
            y, last = y + length, tone
        columns.append(column)
        before = column
    return ["".join(str(columns[x][y]) for x in range(N)) for y in range(N)]


# Cedar bark is stringy: the same columns as other barks but in long shreds, each next to a
# furrow or a ridge. (x, y, length, tone) laid over a mostly middle-toned ground.
def _shred_rows():
    rng = random.Random("craftmjne:classic:cedar-bark:3")
    rows = [[None] * N for _ in range(N)]
    for x in range(N):
        furrow = x % 3 == 0 or x == 14
        y = start = rng.randrange(N)
        last = None
        while y < start + N:
            length = min(rng.choice([4, 5, 6, 7, 8]), start + N - y)
            tones = (0, 1, 2) if furrow else (2, 3, 4)
            tone = rng.choice([v for v in tones if v != last])
            for k in range(length):
                rows[(y + k) % N][x] = tone
            y, last = y + length, tone
    return ["".join(map(str, row)) for row in rows]


# The detail laid inside those shreds, in half steps between the bark's own shades: each catches
# the light at its head and falls into shade at its foot, and long ones carry a split fibre.
CEDAR_BARK = ("#2a1f1b", "#32251f", "#392a24", "#423029", "#4a362e", "#533d34", "#5b433a", "#644b40",
              "#6d5246", "#795c4f")


# Where each column goes, as (column drawn above, rows slid down). Searched for even light, so a
# wall shows no band or stripe where the blocks meet.
CEDAR_PLACES = ((15, 10), (1, 2), (3, 10), (4, 1), (14, 11), (11, 0), (6, 0), (2, 0), (12, 10),
                (5, 13), (13, 11), (7, 1), (9, 14), (10, 0), (0, 12), (8, 3))


def _fibred_rows():
    coarse = _shred_rows()
    out = [[2 * int(v) for v in row] for row in coarse]
    for x in range(N):
        column = [coarse[y][x] for y in range(N)]
        for head in range(N):
            if column[head] == column[head - 1]:
                continue
            length = next(k for k in range(1, N + 1) if column[(head + k) % N] != column[head])
            level = 2 * int(column[head])
            marks = {0: 1, length - 1: -1}
            if length >= 5:
                at = 2 + x % 2
                marks.update({at: -1, at + 1: -1})
            for k, step in marks.items():
                out[(head + k) % N][x] = max(0, min(9, level + step))
    return ["".join(str(out[(y - slide) % N][x]) for x, slide in CEDAR_PLACES) for y in range(N)]


def side(t, name):
    bark = WOODS[name][0]
    if name == "red_cedar":
        return placed(t, _fibred_rows(), *CEDAR_BARK)
    if name != "birch":
        return placed(t, _bark_rows(), *bark)
    skin, dark = pal(*BIRCH_PALE), pal(*BIRCH_DARK)
    for y in range(N):
        for x in range(N):
            t.set(x, y, skin[1])
    # Light from above: each dash is a shallow groove with a bright lip under it.
    for x, y, length, shade in BIRCH_DASHES:
        for k in range(length):
            t.set(x + k, y, skin[max(2, shade)])
            t.set(x + k, y + 1, skin[0])
    for x, y, rows in BIRCH_KNOTS:
        marks = {(x + i, y + j): mark for j, row in enumerate(rows) for i, mark in enumerate(row) if mark != "."}
        for (px, py), mark in marks.items():
            if (px, py - 1) not in marks:
                t.set(px, py - 1, skin[0])
            if (px, py + 1) not in marks:
                t.set(px, py + 1, dark[2] if mark == "D" else skin[3])
        for (px, py), mark in marks.items():
            t.set(px, py, dark[0 if mark == "D" else 1])
    return t


def cut(t, name):
    """A thin rim of bark, then one-pixel square rings, pale and darker by turns."""
    bark, wood = pal(*WOODS[name][0]), pal(*WOODS[name][1])
    t.rng.seed("craftmjne:classic:cut")
    dark = (False, True, False, True, False, True, False)  # by distance from the middle
    for y in range(N):
        for x in range(N):
            d = max(int(abs(x - 7.5)), int(abs(y - 7.5)))
            if d == 7:
                if name == "birch":  # pale skin with a few dark breaks
                    t.set(x, y, pal(*BIRCH_PALE, *BIRCH_DARK)[t.rng.choices([0, 1, 2, 3, 5], [20, 35, 25, 12, 8])[0]])
                else:
                    t.set(x, y, bark[t.rng.choice([0, 1, 1, 1, 2])])
            elif dark[d]:
                t.set(x, y, wood[t.rng.choices([2, 3], [86, 14])[0]])
            else:
                t.set(x, y, wood[t.rng.choices([4, 3, 5], [74, 18, 8])[0]])
    return t


def planks(t, name):
    rows = [list(row) for row in BOARDS]
    for board, joint in enumerate(JOINTS):
        top = board * 4
        # A joint is softer than a seam, with the next board's end catching the light.
        for dy, tone in enumerate("221"):
            rows[top + dy][joint] = tone
        rows[top][(joint + 1) % N] = "5"
        rows[top + 1][(joint + 1) % N] = "4"
    return placed(t, ["".join(row) for row in rows], *WOODS[name][1])


# Leaves. A kind is its shape and how it fills a tile; the colours come separately, and every
# kind goes through the same no-landmark rules. One leaf or spray is (dx, dy, tone), lit at its
# top left and shaded at its foot.
CLUMP = [(0, 0), (1, 0), (0, 1), (-1, 1)]  # the dim foliage behind
ACROSS = [(0, 0), (1, 0), (2, 0), (3, 0)]
DOWN = [(0, 0), (0, 1), (0, 2), (0, 3)]


def kind(shapes, back=52, front=21, gap=2.7, clump=CLUMP, open_=0.31, hole=4):
    return dict(shapes=shapes, back=back, front=front, gap=gap, clump=clump, open=open_, hole=hole)


LEAF_KINDS = {
    # medium broad leaves
    "broad": kind([[(0, 0, 3), (1, 0, 2), (0, 1, 2), (1, 1, 1), (2, 1, 1)],
                   [(0, 0, 3), (1, 1, 2), (0, 1, 2), (1, 2, 1)],
                   [(1, 0, 3), (0, 1, 2), (1, 1, 2), (2, 0, 2), (1, 2, 1)]]),
    # crosses of needles
    "needle": kind([[(0, -1, 3), (-1, 0, 2), (0, 0, 1), (1, 0, 2), (0, 1, 1)]], back=44, front=22),
    # little round leaves with plenty of sky
    "small": kind([[(0, 0, 4), (1, 0, 3), (0, 1, 2), (1, 1, 1)], [(0, 0, 3), (1, 0, 2)]],
                  back=30, front=24, gap=2.4, clump=CLUMP[:2], open_=0.40),
    # heavy, dense bunches, no two alike
    "heavy": kind([[(0, 0, 3), (1, 0, 3), (-1, 1, 2), (0, 1, 2), (1, 1, 2), (0, 2, 1), (1, 2, 1)],
                   [(0, 0, 3), (1, 0, 2), (2, 0, 2), (0, 1, 2), (1, 1, 1), (2, 1, 1)],
                   [(0, 0, 3), (0, 1, 3), (1, 1, 2), (0, 2, 2), (1, 2, 1), (1, 3, 1)],
                   [(0, 0, 3), (1, 0, 2), (1, 1, 1)]],
                  back=60, front=20, gap=2.6, open_=0.19, hole=3),
    # big pointed leaves, wider than tall, long and short
    "large": kind([[(0, 0, 2), (1, 0, 2), (0, 1, 2), (1, 1, 3), (2, 1, 3), (3, 1, 2), (1, 2, 1), (2, 2, 1)],
                   [(1, 0, 2), (2, 0, 2), (0, 1, 2), (1, 1, 3), (2, 1, 2), (1, 2, 1)],
                   [(0, 0, 2), (1, 0, 3), (2, 0, 2), (1, 1, 1), (2, 1, 1), (3, 1, 1)]],
                  back=46, front=24, gap=2.6, open_=0.27),
    # flat sprays, running across
    "flat": kind([[(0, 0, 2), (1, 0, 3), (2, 0, 4), (3, 0, 3), (4, 0, 2), (1, 1, 1), (2, 1, 1), (3, 1, 0)]],
                 back=36, front=17, gap=3.0, clump=ACROSS, open_=0.37, hole=6),
    # hanging strands, running down
    "hanging": kind([[(0, 0, 4), (0, 1, 3), (0, 2, 3), (0, 3, 2), (0, 4, 1), (1, 1, 2), (1, 2, 1)]],
                    back=34, front=18, gap=3.0, clump=DOWN, open_=0.38, hole=6),
    # five-petal flowers over leaves
    "blossom": kind([[(0, -1, 4), (-1, 0, 3), (0, 0, 1), (1, 0, 3), (0, 1, 2)]],
                    back=58, front=16, gap=3.2, open_=0.25),
    # a cedar's flat sprays: a stem hanging down with scales either side of it
    "cedar": kind([[(0, 0, 4), (0, 1, 3), (-1, 1, 3), (0, 2, 2), (1, 2, 3), (0, 3, 2), (-1, 3, 2), (0, 4, 1)],
                   [(0, 0, 3), (0, 1, 2), (1, 1, 3), (0, 2, 2), (-1, 2, 3), (0, 3, 1), (1, 3, 2)],
                   [(0, 0, 3), (0, 1, 2), (-1, 1, 2), (1, 1, 2), (0, 2, 1)]],
                  back=50, front=20, gap=2.7, clump=DOWN[:3], open_=0.28, hole=5),
}
# which kind each tree wears
WEARS = {"oak": "broad", "birch": "small", "spruce": "needle", "dark_oak": "heavy",
         "jungle": "large", "acacia": "flat", "willow": "hanging", "cherry": "blossom", "red_cedar": "cedar"}
# trees with leaves but no wood of their own yet
MORE_LEAVES = {"willow": ("#42581f", "#58722a", "#718d36", "#8aa644", "#a3bd57"),
               "cherry": ("#8a4660", "#a85c78", "#c77a94", "#de9bb0", "#efc3cf")}


# What gives a tile away in a wall is a landmark: one big hole or bright clump that turns up
# every sixteen pixels. So holes are kept small and the light is spread evenly.


def _beside(i):
    x, y = i % N, i // N
    return [((y + dy) % N) * N + (x + dx) % N for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1))]


def _holes(p):
    """The connected see-through patches, wrapping at the edges."""
    seen, found = set(), []
    for start in range(N * N):
        if p[start][3] or start in seen:
            continue
        patch, todo = [], [start]
        seen.add(start)
        while todo:
            i = todo.pop()
            patch.append(i)
            for j in _beside(i):
                if not p[j][3] and j not in seen:
                    seen.add(j)
                    todo.append(j)
        found.append(patch)
    return found


def _window(i, reach=2):
    x, y = i % N, i // N
    return [((y + dy) % N) * N + (x + dx) % N for dy in range(-reach, reach + 1) for dx in range(-reach, reach + 1)]


def _spread_holes(t, greens, leaf):
    """Plugs the big holes and opens small ones where there are fewest."""
    while True:
        big = [patch for patch in _holes(t.p) if len(patch) > leaf["hole"]]
        if not big:
            break
        patch = max(big, key=len)
        t.p[max(patch, key=lambda i: (sum(not t.p[j][3] for j in _beside(i)), i))] = greens[0]
    tries = 0
    while sum(not c[3] for c in t.p) < leaf["open"] * N * N and tries < 2000:
        tries += 1
        # the emptiest of holes among a random handful, so they stay spread but not regular
        some = [i for i in t.rng.sample(range(N * N), 12) if t.p[i][3]]
        if not some:
            continue
        i = min(some, key=lambda i: sum(not t.p[j][3] for j in _window(i)))
        was, t.p[i] = t.p[i], CLEAR
        if any(len(patch) > leaf["hole"] for patch in _holes(t.p)):
            t.p[i] = was


def _unevenness(p, greens):
    """How much anything stands out: 5x5 patches, and whole rows and columns, that stray from
    the average brightness (a solid row reads as a line across a wall)."""
    light = [greens.index(c) + 2 if c[3] else 0 for c in p]
    mean = sum(light) / len(light)
    patches = sum((sum(light[j] for j in _window(i)) / 25 - mean) ** 2 for i in range(N * N))
    lines = sum((sum(light[y * N:y * N + N]) / N - mean) ** 2 + (sum(light[y::N]) / N - mean) ** 2 for y in range(N))
    return patches + lines * 6


def _foliage(t, greens, leaf):
    for x, y in scatter(t.rng, leaf["back"], gap=1.4):
        turn = t.rng.choice([-1, 1])  # half lean each way, so nothing runs diagonally
        clump = leaf["clump"]
        for dx, dy in clump[:t.rng.choice([2, 3, 4][:max(1, len(clump) - 1)])]:
            t.set(x + turn * dx, y + dy, greens[t.rng.choice([0, 0, 1])])
    for x, y in scatter(t.rng, leaf["front"], gap=leaf["gap"]):
        turn = t.rng.choice([-1, 1])
        for dx, dy, tone in t.rng.choice(leaf["shapes"]):
            # a few leaves sit further in
            lift = t.rng.choices([-1, 0], [3, 7])[0] if tone == 3 else 0
            t.set(x + turn * dx, y + dy, greens[tone + lift])
    return t


def leaves(t, name):
    """Open foliage in two layers: dim clumps behind, lit leaves in front, sky between. Many
    layouts are tried and the one with the fewest landmarks kept."""
    greens = pal(*(WOODS[name][2] if name in WOODS else MORE_LEAVES[name]))
    wears = WEARS[name]
    leaf = LEAF_KINDS[wears]
    # Seeded by the kind, so trees wearing the same one share a shape.
    seed = {"broad": "False", "needle": "True"}.get(wears, wears)
    best = None
    for attempt in range(300):
        trial = t.copy()
        trial.rng.seed(f"craftmjne:classic:leaves:{seed}:{attempt}")
        _foliage(trial, greens, leaf)
        _spread_holes(trial, greens, leaf)
        score = _unevenness(trial.p, greens)
        if best is None or score < best[0]:
            best = (score, trial.p)
    t.p = best[1]
    return t


PARTS = (("log_side", side), ("log_top", cut), ("planks", planks), ("leaves", leaves))


def _register(name, part, paint):
    # Oak keeps the short names the rest of the studio uses.
    key = part if name == "oak" else f"{name}_{part}"
    texture(key)(lambda t: paint(t, name))


for _name in ORDER:
    for _part, _paint in PARTS:
        _register(_name, _part, _paint)
for _name in MORE_LEAVES:
    _register(_name, "leaves", leaves)


def tiles(name):
    """(log side, log top, planks, leaves) for a wood."""
    p = "" if name == "oak" else name + "_"
    return tuple(T[p + part]() for part, _ in PARTS)
