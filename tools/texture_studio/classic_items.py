"""Classic style: items (dark outline, light from the top left) and plants."""
import math

import art
from canvas import CLEAR, N, Tile, from_art, mix, outline, ramp, rgb, rim_light
from classic import T, texture


def colours(**materials):
    """`A='#rrggbb'` gives A, its shaded side a and a highlight H; other materials give their
    own colour and shade (`B`, `b`). H belongs to A unless there is an S (stone heads)."""
    out = {}
    for key, value in materials.items():
        shades = ramp(value, 5, 0.42, hue=0.07)
        out[key], out[key.lower()] = shades[2], shades[0]
        if key == "S" or (key == "A" and "S" not in materials):
            out["H"] = shades[4]
    return out


def item(name, drawing, darken=0.55, **materials):
    @texture(name)
    def paint(t):
        from_art(t, drawing, colours(**materials))
        return outline(t, darken=darken)


item("stick", art.STICK, A="#8d6c3c")
STONE_TOOL = dict(S="#9a9a9a", W="#8d6c3c", g="#77777c")
for tool, drawing in [("pickaxe", art.PICKAXE), ("axe", art.AXE), ("shovel", art.SHOVEL), ("hoe", art.HOE),
                      ("dagger", art.DAGGER), ("longsword", art.LONGSWORD), ("greatsword", art.GREATSWORD)]:
    item("stone_" + tool, drawing, S="#9a9a9a", W="#8d6c3c", G="#6f6f76")
item("flint", art.FLINT, A="#4a4a52")
item("clay_lump", art.LUMP, A="#a0a6b4")
item("glow_dust", art.DUST, A="#c4e27a")
item("dusk_shard", art.SHARD, A="#7a55b0")
item("mossback_plate", art.PLATE, A="#86684a", G="#6d9440")
item("skitter_chitin", art.CHITIN, A="#8a8078")
item("cattail_seeds", art.SEEDS, darken=0.4, A="#d8cba4")
item("cattail_javelin", art.JAVELIN, A="#7c9a44", B="#7e4c26")
item("cattail_stem", art.STEMS, A="#b9c98a")
item("cooked_cattail_stem", art.STEMS, A="#b98a4c")
item("fiber", art.FIBER, A="#9fae58", B="#8c6d3c")
item("fiber_string", art.STRING, A="#c2b586")
item("sieve", art.SIEVE, A="#8d6c3c", B="#cdbd92")
item("brick_mold", art.MOLD, A="#9a7740")


@texture("flame")
def flame(t):
    return from_art(t, art.FLAME, {"A": rgb("#c8341a"), "B": rgb("#f26d12"), "C": rgb("#ffab1f"), "H": rgb("#ffe678")})


@texture("plank")
def plank(t):
    """A sawn board on the diagonal: two grain lines and a pale cut end."""
    wood = ramp("#a98449", 5, 0.40, hue=0.06)
    for i in range(12):
        x, y = 1 + i, 10 - i * 3 // 4
        for k in range(5):
            level = [3, 2, 2, 2, 1][k]
            if (k == 2 and i % 6 != 5) or (k == 3 and i % 5 == 1):
                level = 1
            t.put(x, y + k, wood[level])
    for k in range(5):
        t.put(13, 2 + k, wood[4] if k % 2 == 0 else wood[1])
        t.put(1, 10 + k, wood[0])
    return outline(t, darken=0.6)


# --- things lying on the ground ---

@texture("pebble")
def pebble(t):
    from_art(t, art.PEBBLES, colours(A="#8b8b8b"))
    return outline(t, darken=0.35)


@texture("twig")
def twig(t):
    from_art(t, art.TWIGS, colours(A="#7a5c32"))
    return t


def slab(t, base, speck=0.14):
    """A brick or pile lying on the ground: a rounded oblong with a lit edge."""
    shades = ramp(base, 5, 0.34, hue=0.04)
    for y in range(4, 12):
        for x in range(2, 14):
            if (x in (2, 13)) and (y in (4, 11)):
                continue
            level = 2
            if y == 4 or x == 2:
                level = 3
            if y >= 10 or x == 13:
                level = 1
            if t.rng.random() < speck:
                level += t.rng.choice([-1, 1])
            t.set(x, y, shades[max(0, min(4, level))])
    return outline(t, darken=0.5)


for name, base in [("brick", "#9a4d38"), ("clay_brick_wet", "#8c93a6"), ("clay_brick_dry", "#b3a99d"),
                   ("mudbrick", "#8e6a46"), ("mudbrick_wet", "#4d3b2c")]:
    texture(name)(lambda t, base=base: slab(t, base))


@texture("lily_pad")
def lily(t):
    from_art(t, art.LILY, {"G": rgb("#3f7d2c"), "g": rgb("#2c5c20"), "H": rgb("#58a03c"), "V": rgb("#76b44a"),
                           "P": rgb("#eec4d8"), "W": rgb("#fdf3f8"), "Y": rgb("#f2c230")})
    return t


# --- plants ---

def blades(t, shades, stems, seed_head=None):
    """Grass-like plants: each stem is (foot x, height, lean); leaning grows with height."""
    for i, (x0, height, lean) in enumerate(stems):
        for k in range(height):
            x = x0 + round(lean * (k / max(height, 1)) ** 2)
            y = 15 - k
            up = k / max(height - 1, 1)
            level = min(len(shades) - 1, int(up * (len(shades) - 0.01) + (0.6 if i % 3 == 0 else 0)))
            t.put(x, y, shades[level])
        if seed_head and i % 2 == 0:
            x = x0 + lean
            for k in range(3):
                t.put(x, 15 - height - k, seed_head[k % len(seed_head)])
    return t


GREYS = [rgb(c) for c in ("#6e6e6e", "#8c8c8c", "#a6a6a6", "#c2c2c2", "#dedede")]
# The two halves of a tall tuft share feet, so they join.
FEET = [1, 3, 4, 6, 8, 9, 11, 12, 14]


def tuft(t, height, extra=0):
    stems = [(x, max(2, height - (i * 7) % 5 - (1 if i % 2 else 0)), [-2, 1, -1, 0, 2, -1, 1, 2, -2][i]) for i, x in enumerate(FEET)]
    return blades(t, GREYS, stems[:len(stems) - extra])


texture("grass_short")(lambda t: tuft(t, 8, 1))
texture("grass_plain")(lambda t: tuft(t, 13))
texture("grass_medium")(lambda t: tuft(t, 16))
texture("grass_medium_top")(lambda t: tuft(t, 9, 2))
texture("grass_large")(lambda t: blades(t, GREYS, [(1, 16, -1), (3, 14, 1), (4, 16, 0), (6, 13, -2), (8, 16, 1), (9, 15, -1), (11, 16, 0), (12, 13, 2), (14, 16, 1)]))
texture("grass_large_top")(lambda t: tuft(t, 15, 1))


def greens(*hexes):
    return [rgb(h) for h in hexes]


@texture("sedge")
def sedge(t):
    return blades(t, greens("#5c5f26", "#787a30", "#96953f", "#b3ae52"),
                  [(2, 8, -2), (4, 10, -1), (6, 6, -3), (8, 11, 0), (10, 9, 2), (12, 11, 1), (13, 7, 2)],
                  seed_head=greens("#8a5c2e", "#a8763c", "#8a5c2e"))


@texture("swamp_fern")
def fern(t):
    shades = greens("#24421c", "#315a26", "#437430", "#5a903c")
    for dx, rise in [(-7, 7), (-4, 11), (0, 13), (4, 10), (7, 6)]:
        for k in range(rise + 1):
            x, y = 8 + round(dx * (k / rise) ** 1.5), 15 - k
            t.put(x, y, shades[1 if k < rise // 2 else 2])
            if k % 2 == 0 and k > 2:
                for side in (-1, 1):
                    t.put(x + side, y, shades[2])
                    if k < rise - 2:
                        t.put(x + 2 * side, y + 1, shades[3 if side < 0 else 0])
    return t


@texture("marsh_grass")
def marsh_grass(t):
    return blades(t, greens("#3f5a22", "#557428", "#729634", "#92b448"),
                  [(2, 9, -3), (4, 12, -2), (5, 7, -3), (7, 14, 0), (8, 10, -1), (9, 13, 1), (10, 8, 3), (12, 12, 2), (13, 9, 2)])


def reeds_painted(t, plumes):
    stalks = greens("#56591f", "#7a7c30", "#a09c48", "#c6bd6a")
    # (foot, top of the upper half, which way the tip bends)
    for i, (x, top, lean) in enumerate([(2, 5, -1), (5, 2, 1), (7, 7, -1), (9, 1, 1), (12, 4, 1), (14, 8, -1)]):
        top = top + 2 if plumes else 0
        for y in range(top, 16):
            bend = lean if plumes and y < top + 4 else 0
            t.put(x + bend, y, stalks[0 if y % 6 == (i * 2) % 6 else (1 if i % 2 else 2)])
        # Narrow leaves leaving the stalk at a joint.
        if i % 2 == (1 if plumes else 0):
            foot = 14 - i % 3 * 2
            for k in range(6):
                t.put(x + lean * (1 + k // 2), foot - k, stalks[3 if k < 3 else 2])
        if plumes:
            head = x + lean
            for k, col in enumerate(greens("#ecdab4", "#c9a878", "#a98a5e", "#7e6444")):
                t.put(head, top - 2 + k, col)
            for k, col in enumerate(greens("#b8976c", "#8a6b48")):
                t.put(head + lean, top - 1 + k, col)
    return t


texture("reeds")(lambda t: reeds_painted(t, False))
texture("reeds_top")(lambda t: reeds_painted(t, True))

WEED = greens("#2c5a2a", "#3c7636", "#52923f", "#6aac4c")
BLOOM = greens("#5c3c92", "#7e5cbc", "#a082da", "#c6b0f4")


@texture("pickerelweed")
def pickerel(t):
    # Arrow-shaped leaves on their own stems, at different heights.
    for x in (4, 8, 12):
        for y in range(16):
            t.put(x, y, WEED[0 if y % 5 == 0 else 1])
    leaf = ["..H..", ".HHa.", "HHVaa", "HHVaa", "H.V.a"]
    for x, y in [(0, 5), (5, 1), (10, 8), (6, 11)]:
        from_art(t, leaf, {"H": WEED[3], "V": WEED[1], "a": WEED[2]}, x, y)
    return t


@texture("pickerelweed_top")
def pickerel_top(t):
    spike = [".H.", "HBb", "BBb", "bBH", "Bb.", "BBb"]
    for x, y in [(4, 5), (8, 2), (12, 7)]:
        for yy in range(y + 5, 16):
            t.put(x, yy, WEED[1])
        from_art(t, spike, {"H": BLOOM[3], "B": BLOOM[2], "b": BLOOM[1]}, x - 1, y)
    for x, y in [(1, 12), (9, 13), (13, 11)]:
        from_art(t, [".H.", "HHa", ".a.", ".a."], {"H": WEED[2], "a": WEED[0]}, x, y)
    return t


@texture("cattail")
def cattail(t):
    return blades(t, greens("#3c5a26", "#537a30", "#6e963c", "#8caf4c"),
                  [(5, 15, -3), (7, 16, 0), (9, 13, 3), (11, 10, 3), (4, 8, -3)])


@texture("cattail_top")
def cattail_top(t):
    stalk = greens("#537a30", "#6e963c")
    for y in range(16):
        t.put(7, y, stalk[0])
    t.put(7, 0, rgb("#c8b878"))
    t.put(7, 1, rgb("#c8b878"))
    for y in range(3, 11):
        for x, c in zip((6, 7, 8), greens("#8a5530", "#6e4022", "#4e2c18")):
            if not (y in (3, 10) and x == 6):
                t.put(x, y, c)
    for k in range(9):
        t.put(4 - k // 4, 15 - k, stalk[1])
        t.put(10 + k // 5, 15 - k, stalk[0])
    return t


@texture("mushroom")
def mushroom(t):
    from_art(t, art.MUSHROOM, {"A": rgb("#a8714a"), "a": rgb("#7c5034"), "H": rgb("#e8d4bc"), "B": rgb("#e2d5bc"), "b": rgb("#b5a58a")})
    return t


@texture("glowcap")
def glowcap(t):
    from_art(t, art.MUSHROOM, {"A": rgb("#35b8a8"), "a": rgb("#1f7c76"), "H": rgb("#d6fff2"), "B": rgb("#bfe6dc"), "b": rgb("#83b3ac")}, 0, 0)
    return t


@texture("crystal_cluster")
def crystal(t):
    return from_art(t, art.CRYSTALS, {"H": rgb("#e6d4ff"), "A": rgb("#a878ee"), "a": rgb("#6a48b8")})


@texture("stalagmite")
def stalagmite(t):
    return from_art(t, art.STALAGMITE, {"H": rgb("#c4aa92"), "A": rgb("#9c8270"), "a": rgb("#705a4a")})


@texture("stalactite")
def stalactite(t):
    return from_art(t, art.STALAGMITE[::-1], {"H": rgb("#c4aa92"), "A": rgb("#9c8270"), "a": rgb("#705a4a")})


@texture("hanging_vine")
def vine(t):
    shades = greens("#2b4a1c", "#3c6326", "#518032", "#6c9c40")
    for i, (x0, long) in enumerate([(2, 10), (5, 16), (8, 12), (11, 15), (13, 8)]):
        x = x0
        for y in range(long):
            if y % 4 == 3:
                x += 1 if (y // 4 + i) % 2 else -1
            t.put(x, y, shades[1])
            if (y + i) % 3 == 1:
                side = -1 if (y // 3 + i) % 2 else 1
                t.put(x + side, y, shades[2])
                t.put(x + side, y + 1, shades[3 if side < 0 else 0])
    return t


def campfire(t, wood, lit):
    if lit:
        from_art(t, art.SMALL_FLAME, {"A": rgb("#c8341a"), "B": rgb("#f26d12"), "C": rgb("#ffab1f"), "H": rgb("#ffe678")})
    logs = t.copy()
    logs.p = [CLEAR] * (N * N)
    from_art(logs, wood, colours(A="#8d6c3c"))
    return t.over(outline(logs, darken=0.5))


for name, wood, lit in art.CAMPFIRES:
    texture(name)(lambda t, wood=wood, lit=lit: campfire(t, wood, lit))
