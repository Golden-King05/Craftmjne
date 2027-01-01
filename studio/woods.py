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


def side(t, name):
    bark = WOODS[name][0]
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


# One leaf or spray as (dx, dy, tone): lit at its top left, shaded at its foot.
BROAD = [[(0, 0, 3), (1, 0, 2), (0, 1, 2), (1, 1, 1), (2, 1, 1)],
         [(0, 0, 3), (1, 1, 2), (0, 1, 2), (1, 2, 1)],
         [(1, 0, 3), (0, 1, 2), (1, 1, 2), (2, 0, 2), (1, 2, 1)]]
NEEDLE = [[(0, -1, 3), (-1, 0, 2), (0, 0, 1), (1, 0, 2), (0, 1, 1)]]


def _unevenness(p):
    """How much the holes bunch up: a wall of the block shows it as stripes. Looks at the
    share of holes in every 4-wide band, across and down (wrapping)."""
    holes = [[not p[y * N + x][3] for x in range(N)] for y in range(N)]
    share = sum(map(sum, holes)) / (N * N)
    off = 0.0
    for a in range(N):
        across = sum(holes[y][(a + k) % N] for y in range(N) for k in range(4)) / (4 * N)
        down = sum(holes[(a + k) % N][x] for x in range(N) for k in range(4)) / (4 * N)
        off += (across - share) ** 2 + (down - share) ** 2
    return off + (share - 0.32) ** 2 * 40  # and about a third open


def _foliage(t, greens, needles):
    for x, y in scatter(t.rng, 44 if needles else 52, gap=1.4):
        turn = t.rng.choice([-1, 1])  # half lean each way, so nothing runs diagonally
        for dx, dy in [(0, 0), (1, 0), (0, 1), (-1, 1)][:t.rng.choice([2, 3, 4])]:
            t.set(x + turn * dx, y + dy, greens[t.rng.choice([0, 0, 1])])
    shapes = NEEDLE if needles else BROAD
    for x, y in scatter(t.rng, 22 if needles else 21, gap=2.7):
        turn = t.rng.choice([-1, 1])
        for dx, dy, tone in t.rng.choice(shapes):
            # a few leaves catch the sun, a few sit further in
            lift = t.rng.choices([-1, 0, 1], [2, 6, 2])[0] if tone == 3 else 0
            t.set(x + turn * dx, y + dy, greens[tone + lift])
    return t


def leaves(t, name):
    """Open foliage in two layers: dim clumps behind, lit leaves in front, sky between. Many
    layouts are tried and the most evenly spread one kept."""
    greens = pal(*WOODS[name][2])
    needles = name == "spruce"
    best = None
    for attempt in range(150):
        # The same seeds for every wood, so they share a shape as well as a method.
        trial = t.copy()
        trial.rng.seed(f"craftmjne:classic:leaves:{needles}:{attempt}")
        _foliage(trial, greens, needles)
        score = _unevenness(trial.p)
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


def tiles(name):
    """(log side, log top, planks, leaves) for a wood."""
    p = "" if name == "oak" else name + "_"
    return tuple(T[p + part]() for part, _ in PARTS)
