"""Hearth style: items with a chunky coloured outline, and broad-bladed plants."""
import art
from canvas import CLEAR, N, Tile, from_art, mix, outline, ramp, rgb, rim_light
from hearth import T, piece, rounded, texture, tones


def colours(**materials):
    out = {}
    for key, value in materials.items():
        c = ramp(value, 5, 0.44, hue=0.18, warm=0.12, cool=0.74)
        out[key], out[key.lower()] = c[2], c[0]
        if key == "S" or (key == "A" and "S" not in materials):
            out["H"] = c[4]
    return out


def chunky(t):
    """The house outline: round the corners too, in a deep shade of what it borders."""
    return outline(t, darken=0.68, diagonal=True)


def item(name, drawing, **materials):
    @texture(name)
    def paint(t):
        from_art(t, drawing, colours(**materials))
        return chunky(t)


item("stick", art.STICK, A="#a2713c")
for tool, drawing in [("pickaxe", art.PICKAXE), ("axe", art.AXE), ("shovel", art.SHOVEL), ("hoe", art.HOE),
                      ("dagger", art.DAGGER), ("longsword", art.LONGSWORD), ("greatsword", art.GREATSWORD)]:
    item("stone_" + tool, drawing, S="#9d97a6", W="#a2713c", G="#c0883c")
item("flint", art.FLINT, A="#575268")
item("clay_lump", art.LUMP, A="#a4a6c0")
item("glow_dust", art.DUST, A="#cbe566")
item("dusk_shard", art.SHARD, A="#8a58c2")
item("mossback_plate", art.PLATE, A="#94684a", G="#6e9c38")
item("skitter_chitin", art.CHITIN, A="#96786e")
item("cattail_seeds", art.SEEDS, A="#e3cf9a")
item("cattail_javelin", art.JAVELIN, A="#80a63c", B="#8c4c26")
item("cattail_stem", art.STEMS, A="#bccf80")
item("cooked_cattail_stem", art.STEMS, A="#c4873e")
item("fiber", art.FIBER, A="#a3b450", B="#94683a")
item("fiber_string", art.STRING, A="#ccb67c")
item("sieve", art.SIEVE, A="#9a6c3a", B="#d6c28c")
item("brick_mold", art.MOLD, A="#a87e40")


@texture("flame")
def flame(t):
    return from_art(t, art.FLAME, {"A": rgb("#b8283c"), "B": rgb("#f4601c"), "C": rgb("#ffa71e"), "H": rgb("#ffec8c")})


@texture("plank")
def plank(t):
    c = tones("#b8864a", 0.34, 0.12)
    for i in range(12):
        x, y = 1 + i, 10 - i * 3 // 4
        for k, level in enumerate([3, 2, 1, 1, 0]):
            t.put(x, y + k, c[0 if k == 2 and i % 5 == 2 else level])
    for x, y in [(3, 11), (11, 5)]:
        t.put(x, y, c[0])
        t.put(x, y - 1, c[3])
    return chunky(t)


@texture("pebble")
def pebble(t):
    from_art(t, art.PEBBLES, colours(A="#948c9c"))
    return outline(t, darken=0.55)


@texture("twig")
def twig(t):
    from_art(t, art.TWIGS, colours(A="#8c6234"))
    return t


def slab(t, base):
    """A brick: a fat rounded block with a lit top face and a dented front."""
    c = tones(base, 0.36)
    piece(t, rounded(2, 4, 12, 5), [c[1], c[2], c[3], c[3]])
    piece(t, rounded(2, 8, 12, 4, cut=0), [c[0], c[1], c[1], c[2]])
    for x, y in [(5, 6), (10, 5), (7, 10), (11, 9)]:
        t.set(x, y, c[1] if y < 8 else c[0])
    return chunky(t)


for name, base in [("brick", "#a4513a"), ("clay_brick_wet", "#8d8fae"), ("clay_brick_dry", "#bcaa9c"),
                   ("mudbrick", "#96704a"), ("mudbrick_wet", "#574034")]:
    texture(name)(lambda t, base=base: slab(t, base))


@texture("lily_pad")
def lily(t):
    from_art(t, art.LILY, {"G": rgb("#4b8c32"), "g": rgb("#2b5640"), "H": rgb("#74ae40"), "V": rgb("#a2c858"),
                           "P": rgb("#f0b0d0"), "W": rgb("#fff4f6"), "Y": rgb("#ffc02c")})
    return t


# --- plants: broad blades, two pixels at the foot, narrowing to a lit tip ---

def fat_blades(t, c, stems):
    """`stems` are (foot x, height, lean)."""
    for x0, height, lean in sorted(stems, key=lambda s: -s[1]):
        for k in range(height):
            up = k / max(height - 1, 1)
            x, y = x0 + round(lean * up ** 1.7), 15 - k
            t.put(x, y, c[2] if up > 0.55 else c[1])
            if up < 0.34:
                t.put(x + 1, y, c[0])
        t.put(x0 + lean, 16 - height, c[3])
    return t


GREYS = [rgb(h) for h in ("#767676", "#a0a0a0", "#c4c4c4", "#e6e6e6")]


def clump(height):
    return [(1, height - 3, -1), (4, height, 2), (8, height - 2, -2), (11, height, 1), (13, height - 5, 1)]


for name, height in [("grass_short", 8), ("grass_plain", 13), ("grass_medium", 16), ("grass_medium_top", 9), ("grass_large_top", 15)]:
    texture(name)(lambda t, height=height: fat_blades(t, GREYS, clump(height)))
texture("grass_large")(lambda t: fat_blades(t, GREYS, [(1, 16, 1), (4, 14, -2), (7, 16, -1), (10, 15, 2), (13, 16, 0)]))


def leafy(*hexes):
    return [rgb(h) for h in hexes]


@texture("sedge")
def sedge(t):
    fat_blades(t, leafy("#5a4e34", "#8a7c30", "#b8a640", "#e2d26c"), [(1, 8, -1), (4, 11, -2), (6, 7, -2), (8, 12, 1), (10, 9, 2), (12, 11, 2)])
    head = tones("#9c5e2c", 0.34)
    for x, y in [(2, 3), (9, 2), (13, 3)]:
        piece(t, rounded(x, y, 2, 3), head)
    return t


@texture("swamp_fern")
def fern(t):
    c = leafy("#203c34", "#356628", "#55903a", "#8cbc50")
    for dx, rise in [(-7, 8), (7, 7), (-3, 13), (4, 12)]:
        for k in range(rise + 1):
            x, y = 8 + round(dx * (k / rise) ** 1.6), 15 - k
            t.put(x, y, c[1])
            if 2 < k < rise and k % 2 == 1:
                t.put(x - 1, y, c[2])
                t.put(x + 1, y, c[0])
                if k < rise * 0.7:
                    t.put(x - 2, y + 1, c[2])
                    t.put(x + 2, y + 1, c[0])
        t.put(8 + dx, 15 - rise, c[3])
    return t


@texture("marsh_grass")
def marsh_grass(t):
    return fat_blades(t, leafy("#2c4a34", "#537a28", "#82a634", "#c0d45c"),
                      [(1, 9, -1), (3, 13, -2), (6, 15, 0), (8, 8, -1), (9, 13, 2), (11, 9, 2), (12, 12, 2)])


def reeds_painted(t, plumes):
    c = leafy("#57502c", "#8c8234", "#bcae50", "#e8da80")
    for i, (x, top) in enumerate([(1, 5), (5, 3), (9, 2), (13, 6)]):
        start = top if plumes else 0
        for y in range(start, 16):
            node = y % 6 == (i * 2 + 1) % 6
            t.put(x, y, c[3] if node else c[2])
            t.put(x + 1, y, c[0] if node else c[1])
        if plumes:
            piece(t, rounded(x - 1, top - 2, 4, 5), tones("#c49a66", 0.36))
        else:
            for k in range(5):
                t.put(x + 2 + k // 3, 12 - k - i, c[2 if k < 3 else 3])
    return t


texture("reeds")(lambda t: reeds_painted(t, False))
texture("reeds_top")(lambda t: reeds_painted(t, True))

WEED = leafy("#1f4436", "#33702e", "#57983a", "#92c254")


@texture("pickerelweed")
def pickerel(t):
    for x in (4, 11):
        for y in range(16):
            t.put(x, y, WEED[1])
            t.put(x + 1, y, WEED[0])
    for x, y in [(0, 6), (6, 1), (7, 9), (12, 4)]:
        from_art(t, ["..H..", ".HHM.", "HHVMM", "HMVMM", ".a.a."], {"H": WEED[3], "M": WEED[2], "V": WEED[1], "a": WEED[0]}, x, y)
    return t


@texture("pickerelweed_top")
def pickerel_top(t):
    bloom = leafy("#4a2a80", "#744cbe", "#a27ce4", "#dcc4ff")
    for x, y in [(3, 4), (8, 1), (12, 6)]:
        for yy in range(y + 6, 16):
            t.put(x, yy, WEED[1])
        piece(t, rounded(x - 1, y, 3, 7), bloom)
        for k in (2, 4):
            t.put(x, y + k, bloom[3])
    for x, y in [(0, 11), (6, 12), (13, 12)]:
        from_art(t, [".H.", "HHa", ".a.", ".a."], {"H": WEED[3], "a": WEED[1]}, x, y)
    return t


@texture("cattail")
def cattail(t):
    return fat_blades(t, leafy("#26443a", "#457230", "#70a03c", "#aecc5a"), [(2, 9, -2), (4, 15, -3), (7, 16, 0), (9, 14, 3), (12, 10, 3)])


@texture("cattail_top")
def cattail_top(t):
    c = leafy("#26443a", "#457230", "#70a03c", "#aecc5a")
    for y in range(16):
        t.put(7, y, c[2])
        t.put(8, y, c[0])
    t.put(7, 0, rgb("#ecd890"))
    t.put(7, 1, rgb("#c0a458"))
    piece(t, rounded(6, 3, 4, 9), tones("#8a4e2a", 0.38))
    fat_blades(t, c, [(3, 9, -2), (11, 11, 2)])
    return t


def mushroom_tile(t, cap, stem):
    top, stalk = tones(cap, 0.38), tones(stem, 0.24)
    for x, y, w, h in [(1, 6, 8, 4), (10, 10, 5, 3)]:
        sw = 2
        piece(t, [(x + w // 2 - 1 + i, y + h + j) for i in range(sw) for j in range(16 - y - h - 1)], [stalk[0], stalk[1], stalk[3], stalk[3]])
        piece(t, rounded(x, y, w, h), top)
        t.put(x + 2, y + 1, top[3])
        if w > 6:
            t.put(x + 5, y + 2, stalk[2])
    return chunky(t)


texture("mushroom")(lambda t: mushroom_tile(t, "#b06c42", "#e6d6b8"))
texture("glowcap")(lambda t: mushroom_tile(t, "#38c0b0", "#c4ece0"))


@texture("crystal_cluster")
def crystal(t):
    from_art(t, art.CRYSTALS, colours(A="#a272ee"))
    return t


@texture("stalagmite")
def stalagmite(t):
    return from_art(t, art.STALAGMITE, colours(A="#9e7c66"))


@texture("stalactite")
def stalactite(t):
    return from_art(t, art.STALAGMITE[::-1], colours(A="#9e7c66"))


@texture("hanging_vine")
def vine(t):
    c = leafy("#20402e", "#39662a", "#5c9238", "#98c254")
    for i, (x0, long) in enumerate([(2, 11), (6, 16), (10, 9), (13, 14)]):
        for y in range(long):
            t.put(x0 + (1 if (y // 4 + i) % 2 else 0), y, c[1])
        for y in range(1 + i % 3, long, 4):
            side = -2 if (y // 4 + i) % 2 else 1
            piece(t, rounded(x0 + side, y, 2, 3), [c[0], c[2], c[3], c[3]])
    return t


def campfire(t, wood, lit):
    if lit:
        from_art(t, art.SMALL_FLAME, {"A": rgb("#b8283c"), "B": rgb("#f4601c"), "C": rgb("#ffa71e"), "H": rgb("#ffec8c")})
    logs = t.copy()
    logs.p = [CLEAR] * (N * N)
    from_art(logs, wood, colours(A="#9a6c3a"))
    return t.over(chunky(logs))


for name, wood, lit in art.CAMPFIRES:
    texture(name)(lambda t, wood=wood, lit=lit: campfire(t, wood, lit))
