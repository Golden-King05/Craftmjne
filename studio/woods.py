"""Classic woods beyond oak. Bark is placed by hand (one digit a pixel, 0 darkest) so each tree
differs in shape and not only in colour; cut ends and planks share oak's approved painters."""
from canvas import CLEAR, N, field, quantize, ramp, scatter
from classic import T, pal, texture
from classic_more import placed
from shared import boards, rings

# Pale skin with short dark scars lying across it.
BIRCH = [
    "4455444554444554",
    "4455421005444554",
    "4445444444455444",
    "4444444455444444",
    "2445554444544100",
    "4445544444544454",
    "4445544444444454",
    "4455444432123444",
    "4455443100000134",
    "4455443254445234",
    "4454444455445544",
    "4100245455445544",
    "4532445444445544",
    "4454445444444454",
    "4454444421005454",
    "4454444554444554",
]
# Narrow scaly plates, broken often.
SPRUCE = [
    "3420342103420342",
    "4420443104420442",
    "4320442104310432",
    "1100442103420432",
    "3420331004420321",
    "4420000034420010",
    "4320342044310342",
    "4310442033100442",
    "3310432000342432",
    "0000432034442331",
    "3420321044331000",
    "4420010043320342",
    "4320342033210442",
    "3210442000000432",
    "2100432034203321",
    "3420321044203210",
]
# Two or three thick ridges with deep furrows between them.
DARK_OAK = [
    "0145554321013431",
    "0145554321013431",
    "0145554321013431",
    "1000005432101343",
    "1055555432101343",
    "1014555432101343",
    "1014555432101343",
    "0145554321000001",
    "0145554321055551",
    "0145554321013431",
    "1455543210134310",
    "1455000210134310",
    "1455555210134310",
    "1455543210134310",
    "0145554321010001",
    "0145554321015551",
]
# Stacked segments, each with a ragged collar, and a little moss caught in them.
JUNGLE = [
    "1344342134434213",
    "1344432134443213",
    "2344432144443213",
    "0123210012321001",
    "5454100544541054",
    "4344213434431443",
    "4344213443431443",
    "3443213443432443",
    "3443213444332433",
    "3443213443321332",
    "1232100123210012",
    "4105445410054454",
    "4214344321343443",
    "4214434321344343",
    "3214434321344343",
    "2213443213344342",
]
JUNGLE_MOSS = [(2, 4), (3, 4), (3, 5), (9, 11), (10, 11), (14, 3), (7, 0)]
# Grey skin split by slanting cracks.
ACACIA = [
    "3315333344443333",
    "3305433344443333",
    "3330544333315333",
    "4430544115054433",
    "4433154443053443",
    "3333334440533344",
    "3344433340533315",
    "5444433334153330",
    "0533315334444333",
    "1533440533444433",
    "3333440533333443",
    "4433305433331544",
    "4443305444433053",
    "3443153315443053",
    "3154443305443315",
    "3315443331543344",
]

# name: bark tones, plank/cut-end base colour, plank joints and knots
WOODS = {
    "birch": (("#3c3a35", "#6e6a60", "#a9a597", "#c6c2b4", "#d7d3c6", "#e6e3d8", "#efede4"),
              "#bfab79", (5, 13, 2, 9), ((9, 5), (3, 13))),
    "spruce": (("#21150b", "#2f1f10", "#3d2a16", "#4a341d", "#584025", "#674d2e", "#765a38"),
               "#72522f", (6, 2, 12, 8), ((3, 5),)),
    "dark_oak": (("#19100a", "#24180c", "#312111", "#3d2a16", "#4a341d", "#584025", "#68502f"),
                 "#48301a", (8, 14, 4, 11), ((12, 9), (6, 1))),
    "jungle": (("#2e230f", "#3f3015", "#514020", "#624f2a", "#736036", "#857244", "#968454"),
               "#9c7050", (12, 5, 9, 3), ((4, 5), (13, 13))),
    "acacia": (("#3b3732", "#4a4640", "#59544d", "#68635b", "#77726a", "#878279", "#999489"),
               "#a75f36", (7, 13, 3, 10), ((2, 1), (10, 13))),
}
MOSS = ("#3f5a20", "#56752a")


def _bark(name, rows, moss=()):
    @texture(name + "_log_side")
    def paint(t):
        placed(t, rows, *WOODS[name][0])
        for i, (x, y) in enumerate(moss):
            t.set(x, y, pal(MOSS[i % 2])[0])
        return t


def _cut_and_boards(name):
    skin, wood, joints, knots = WOODS[name]

    @texture(name + "_log_top")
    def top(t):
        return rings(t, ramp(wood, 7, 0.32, hue=0.02), pal(*skin))

    @texture(name + "_planks")
    def planks(t):
        return boards(t, ramp(wood, 7, 0.30, hue=0.02), joints=joints, knots=knots)


for _name, _rows in (("birch", BIRCH), ("spruce", SPRUCE), ("dark_oak", DARK_OAK),
                     ("jungle", JUNGLE), ("acacia", ACACIA)):
    _bark(_name, _rows, JUNGLE_MOSS if _name == "jungle" else ())
    _cut_and_boards(_name)


def _foliage(t, greens, shares, layers, gaps):
    """Broken dashes of several greens with real holes: `gaps` of the pixels are clear."""
    v = field(t.rng, layers)
    return quantize(t, v, [CLEAR, *greens[:4]], [gaps, *shares])


def _motif(t, greens, shape, count, gap):
    """Stamps one little leaf shape over and over. `shape` is (dx, dy, level) triples."""
    for x, y in scatter(t.rng, count, gap=gap):
        for dx, dy, level in shape:
            if level < 0:
                t.set(x + dx, y + dy, CLEAR)
            else:
                t.set(x + dx, y + dy, greens[level])
    return t


@texture("birch_leaves")
def birch_leaves(t):
    # Small round leaves, airy.
    greens = pal("#3d5725", "#4f6c2e", "#648438", "#7b9c46", "#93b357")
    _foliage(t, greens, [18, 28, 28, 10], [(0.3, 4, 4), (0.8, 2, 2), (1.0, 1, 1)], 16)
    return _motif(t, greens, [(0, 0, 4), (1, 0, 3), (0, 1, 3), (1, 1, 1)], 10, 3.0)


@texture("spruce_leaves")
def spruce_leaves(t):
    # Drooping needle sprays.
    greens = pal("#142a1f", "#1d3a2b", "#284b37", "#355e45", "#457254")
    _foliage(t, greens, [34, 32, 20, 4], [(0.6, 2, 2), (1.0, 1, 1)], 10)
    return _motif(t, greens, [(0, 0, 4), (1, 1, 3), (2, 2, 2), (-1, 1, 3), (-2, 2, 2), (0, 1, 1), (0, 2, 0)], 8, 4.0)


@texture("dark_oak_leaves")
def dark_oak_leaves(t):
    # Heavy clumps, few holes.
    greens = pal("#173312", "#20461a", "#2c5a21", "#39702a", "#498634")
    _foliage(t, greens, [27, 31, 27, 8], [(0.8, 4, 4), (1.0, 2, 2), (0.5, 1, 1)], 7)
    return _motif(t, greens, [(0, 0, 4), (1, 0, 4), (-1, 1, 3), (0, 1, 3), (1, 1, 2), (2, 1, 2), (0, 2, 1), (1, 2, 0), (2, 2, 0)], 5, 4.5)


@texture("jungle_leaves")
def jungle_leaves(t):
    # Big pointed leaves with a dark gap under each.
    greens = pal("#1b4410", "#256016", "#32791c", "#439326", "#5cae34")
    _foliage(t, greens, [22, 34, 26, 6], [(0.6, 4, 4), (1.0, 2, 2), (0.6, 1, 1)], 12)
    return _motif(t, greens, [(0, 0, 4), (1, 0, 4), (2, 1, 3), (0, 1, 3), (1, 1, 2), (3, 2, 2), (1, 2, -1), (2, 2, 0)], 6, 4.5)


@texture("acacia_leaves")
def acacia_leaves(t):
    # Flat sprays of thin leaflets.
    greens = pal("#3f4a1c", "#525f24", "#67752d", "#7d8b39", "#95a149")
    _foliage(t, greens, [20, 30, 26, 8], [(0.4, 4, 2), (1.0, 4, 1), (0.5, 1, 1)], 16)
    return _motif(t, greens, [(0, 0, 4), (1, 0, 4), (2, 0, 3), (1, 1, 1), (2, 1, 1), (3, 1, 0)], 8, 3.5)


ORDER = ["oak", "birch", "spruce", "dark_oak", "jungle", "acacia"]


def tiles(name):
    """(log side, log top, planks, leaves) for a wood; oak keeps its short names."""
    p = "" if name == "oak" else name + "_"
    return tuple(T[p + part]() for part in ("log_side", "log_top", "planks", "leaves"))
