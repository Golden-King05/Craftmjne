"""An oak table saw, two blocks wide and one tall: textures, block models and blockstate.

    python3 studio/table_saw.py      # models/table_saw/assets/yourmod/

"yourmod" stands for the mod's id. Facing north, the front is the north side; the "left" half is
the one on a viewer's left (higher x) and "right" the other, which carries the blade.
"""
import json
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import png
import woods
from canvas import CLEAR, N, Tile, lum, rgb

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "models", "table_saw", "assets", "yourmod")
NS = "yourmod"

OAK = ("#3f3020", "#5c4827", "#73592f", "#9a7b43", "#ab8a4d", "#b99757", "#c4a461")  # 0 to 6
QUIET, CLOSE = 0.34, 0.8  # how far colour goes to grey, and how much of the light and dark stays
IRON = {"a": "#3a3b3e", "b": "#5b5d61", "c": "#7c7e82", "d": "#9b9da0", "e": "#bfc0c2", "f": "#e0e0e0"}


def paint(name, rows, base=None):
    """Rows of characters over `base`: digits are oak, letters iron, '.' clear, ' ' the base."""
    t = base.copy() if base else Tile("table_saw:" + name)
    for y, row in enumerate(rows):
        assert len(row) == N, (name, y, len(row))
        for x, c in enumerate(row):
            if c == ".":
                t.set(x, y, CLEAR)
            elif c != " ":
                t.set(x, y, rgb(OAK[int(c)] if c.isdigit() else IRON[c]))
    return t


def shade(t, x0, y0, x1, y1, step):
    """Lighter (+) or darker (-) oak, keeping the grain. Anything that isn't oak is left."""
    tones = [rgb(h) for h in OAK]
    for y in range(y0, y1 + 1):
        for x in range(x0, x1 + 1):
            c = t.get(x, y)
            if c in tones:
                t.set(x, y, tones[max(0, min(6, tones.index(c) + step))])
    return t


def dots(t, points, colour):
    for x, y in points:
        t.set(x, y, rgb(OAK[colour] if isinstance(colour, int) else IRON[colour]))
    return t


def muted(c):
    """Less colour and less contrast, so the saw sits with stone and wood rather than shouting."""
    if not c[3]:
        return c
    grey = round(lum(c))
    level = 108 + (grey - 108) * CLOSE
    return tuple(max(0, min(255, round(level + (v - grey) * (1 - QUIET)))) for v in c[:3]) + (c[3],)


def textures():
    planks = woods.tiles("oak")[2]
    upright = planks.copy()  # the boards stood on end, for the legs
    upright.p = [planks.get(y, x) for y in range(N) for x in range(N)]
    blank = " " * N

    # The tops: planks with a darker rim. The right one carries the iron plate and the slot.
    def rim(left_edge, right_edge):
        rows = [list(blank) for _ in range(N)]
        for x in range(N):
            rows[0][x], rows[15][x] = "6", "1"
        for y in range(N):
            if left_edge:
                rows[y][0] = "6"
            if right_edge:
                rows[y][15] = "1"
        return rows

    # a viewer's left is the higher x, which is the right of the texture seen from above
    top_left = paint("top_left", ["".join(r) for r in rim(False, True)], planks)
    plate = rim(True, False)
    for y in range(4, 12):
        for x in range(1, 15):
            edge = "e" if y == 4 or x == 1 else "b" if y == 11 or x == 14 else "d" if (x + y * 3) % 7 else "c"
            plate[y][x] = edge
    for x in range(2, 14):
        plate[7][x] = plate[8][x] = "a"
    for x, y in ((2, 5), (13, 5), (2, 10), (13, 10)):
        plate[y][x] = "a"  # screws
    top_right = paint("top_right", ["".join(r) for r in plate], planks)

    # the box under the top shows rows 7 to 10 of its texture
    drawer = ["1111111111111111", "1600000000000061", "1605555ee5555061", "1101111bb1111011"]
    panel = ["1111111111111111", "1600000000000061", "1603333333333061", "1100000000000011"]
    apron = lambda name, rows: paint(name, [blank] * 7 + rows + [blank] * 5, planks)

    drawer_front, side_panel = apron("drawer", drawer), apron("panel", panel)

    # the crank: an iron hand wheel, round, with spokes to a bright hub
    wheel = paint("wheel", ["." * N] * 5 + [
        "......deed......", ".....e.bb.e.....", ".....dbffbd.....", ".....dbffbd.....", ".....c.bb.c.....",
        "......bccb......"] + ["." * N] * 5)

    # a fresh board, paler than the table, with its dark end
    board = paint("board", ["".join("3" if x in (0, 15) else "5" if (x + y * 5) % 9 < 3 else "6"
                                    for x in range(N)) for y in range(N)])

    # the blade: the top half of a smooth round disc, no teeth, rings down to the hub
    blade = paint("blade", ["." * 3 + row + "." * 3 for row in (
        "...eeee...",
        ".eeddddee.",
        ".eddccdde.",
        "eddcbbcdde",
        "edcbaabcde")] + ["." * N] * 11)

    metal = paint("metal", ["e" * N, "d" * N, "d" * N, "c" * N] * 4)
    dust = paint("dust", ["".join("6" if (x * 5 + y * 3) % 7 == 0 else "4" if (x + y * 2) % 5 == 0 else "5"
                                  for x in range(N)) for y in range(N)])
    # the tops: a mitre slot along the feed, the fence's shadow, light from the front left
    for top, x0, x1 in ((top_left, 0, 15), (top_right, 0, 15)):
        shade(top, x0, 11, x1, 11, -2)  # under the fence
        shade(top, x0, 10, x1, 10, -1)
        shade(top, x0, 1, x1, 1, 1)
        for x in range(N):  # the slot, and its lit far lip
            top.set(x, 2, rgb(OAK[1]))
        shade(top, x0, 3, x1, 3, 2)
    shade(top_left, 10, 4, 15, 9, 1)  # the lit end
    shade(top_left, 13, 4, 15, 9, 1)
    for y in (6, 13):  # pegs at the ends
        dots(top_left, [(13, y), (14, y)], 1)
    for x in range(1, 15):  # the iron plate catches the light at one corner and falls off
        for y in range(5, 11):
            if y not in (7, 8) and top_right.get(x, y) in (rgb(IRON["d"]), rgb(IRON["c"])):
                lit = (12 - x) + y * 2
                top_right.set(x, y, rgb(IRON["e" if x > 8 and y < 7 else "d" if lit > 14 else "c"]))
    dots(top_right, [(2, 12), (3, 12), (6, 13), (9, 12), (10, 12), (14, 12), (13, 12)], 6)  # sawdust

    # rows 5 and 6 are the sides of the top: a lit lip over its own shade
    edge = planks.copy()
    shade(edge, 0, 5, 15, 5, 2)
    shade(edge, 0, 6, 15, 6, -1)
    # the legs: dark where they tuck under, rounded, shod in iron
    legs = upright.copy()
    shade(legs, 0, 11, 15, 11, -2)
    shade(legs, 0, 12, 15, 12, -1)
    for x in (1, 14):
        shade(legs, x, 13, x, 14, 1)
    for x in (2, 13):
        shade(legs, x, 13, x, 14, -1)
    for x in range(N):
        legs.set(x, 15, rgb(IRON["b" if x % 2 else "a"]))
    # the shelf sits in the table's shadow
    under = shade(planks.copy(), 0, 0, 15, 15, -1)
    shade(under, 0, 13, 15, 14, -1)

    # the front boards: shadow under the top, grain, pegs in the corners
    for t in (drawer_front, side_panel):
        for x0 in (2, 8, 12):
            shade(t, x0, 9, x0 + 1, 9, 1)
    shade(drawer_front, 4, 10, 11, 10, -1)
    for t in (drawer_front, side_panel):
        dots(t, [(1, 8), (14, 8)], "c")
    dots(drawer_front, [(6, 8), (9, 8)], "b")  # the pull's screws

    # the fence: a steel rule along the top, ticked
    rule = metal.copy()
    for x in range(N):
        rule.set(x, 12, rgb(IRON["e"]))
        rule.set(x, 13, rgb(IRON["c" if x % 4 == 0 else "d"]))
    # its wooden face: lit under the steel, dark at the table
    fence = planks.copy()
    shade(fence, 0, 4, 15, 4, 1)

    made = {"edge": edge, "under": under, "rule": rule, "fence": fence, "top_left": top_left, "top_right": top_right, "planks": planks, "legs": legs,
            "drawer": drawer_front, "panel": side_panel, "wheel": wheel,
            "blade": blade, "metal": metal, "dust": dust, "board": board}
    for tile in made.values():
        tile.p = [muted(c) for c in tile.p]
    return made


def auto_uv(face, a, b):
    """The part of the texture that sits where the face sits in the block."""
    (x0, y0, z0), (x1, y1, z1) = a, b
    return {"north": [16 - x1, 16 - y1, 16 - x0, 16 - y0], "south": [x0, 16 - y1, x1, 16 - y0],
            "west": [z0, 16 - y1, z1, 16 - y0], "east": [16 - z1, 16 - y1, 16 - z0, 16 - y0],
            "up": [x0, z0, x1, z1], "down": [x0, 16 - z1, x1, 16 - z0]}[face]


# The whole saw, x from 0 to 32. (from, to, texture, {face: other texture}). "top" and "front"
# mean the texture that belongs to whichever half the box falls in.
def boxes():
    legs = [((x, 0, z), (x + 2, 5, z + 2), "legs", {}) for x in (1, 29) for z in (1, 13)]
    return legs + [
        ((3, 2, 2), (29, 3, 14), "under", {}),  # the shelf, between the legs
        ((1, 5, 1), (31, 9, 15), "planks", {"north": "front", "south": "front"}),
        ((0, 9, 0), (32, 11, 16), "edge", {"up": "top"}),
        ((0, 11, 12), (32, 12, 14), "fence", {}),  # the fence and its iron cap
        ((0, 12, 12), (32, 13, 14), "metal", {"up": "rule"}),
        ((18, 11, 2), (30, 12, 6), "board", {}),  # a board waiting to be cut
        ((20, 3, 5), (26, 4, 11), "board", {}),  # offcuts on the shelf
        ((5, 3, 4), (11, 4, 11), "dust", {}),  # sawdust under the blade
        ((6, 4, 6), (10, 5, 9), "dust", {}),
    ]


def half(side):
    """One block's model: "right" is x 0 to 16, "left" 16 to 32."""
    lo = 0 if side == "right" else 16
    top, front = f"top_{side}", "drawer" if side == "left" else "panel"
    elements = []
    for a, b, texture, faces in boxes():
        if b[0] <= lo or a[0] >= lo + 16:
            continue
        cut_low, cut_high = a[0] < lo, b[0] > lo + 16
        a2, b2 = (max(a[0], lo) - lo, a[1], a[2]), (min(b[0], lo + 16) - lo, b[1], b[2])
        made = {}
        for face in ("north", "south", "east", "west", "up", "down"):
            if (face == "west" and cut_low) or (face == "east" and cut_high):
                continue  # inside the other half
            name = faces.get(face, texture)
            name = {"top": top, "front": front}.get(name, name)
            made[face] = {"uv": auto_uv(face, a2, b2), "texture": "#" + name}
        elements.append({"from": list(a2), "to": list(b2), "faces": made})
    if side == "right":
        # the blade is one flat sheet down the slot, seen from both sides
        elements.append({"from": [3, 11, 8], "to": [13, 16, 8],
                         "faces": {f: {"uv": [3, 0, 13, 5], "texture": "#blade"} for f in ("north", "south")}})
        # the crank that raises the blade, standing proud of the front
        elements.append({"from": [5, 3, 0.5], "to": [11, 9, 0.5],
                         "faces": {f: {"uv": [5, 5, 11, 11], "texture": "#wheel"} for f in ("north", "south")}})
    used = sorted({f["texture"][1:] for e in elements for f in e["faces"].values()})
    names = {n: f"{NS}:block/table_saw_{n}" for n in used}
    names["particle"] = f"{NS}:block/table_saw_planks"
    return {"parent": "block/block", "textures": names, "elements": elements}


def item():
    """Both halves in one, centred on the block, small enough for the inventory."""
    elements, names = [], {}
    for side, shift in (("right", -8), ("left", 8)):
        model = half(side)
        names.update(model["textures"])
        for e in model["elements"]:
            elements.append({"from": [e["from"][0] + shift, *e["from"][1:]],
                             "to": [e["to"][0] + shift, *e["to"][1:]], "faces": e["faces"]})
    show = {"gui": {"rotation": [30, 225, 0], "scale": [0.45, 0.45, 0.45]},
            "ground": {"translation": [0, 3, 0], "scale": [0.2, 0.2, 0.2]},
            "fixed": {"scale": [0.4, 0.4, 0.4]},
            "thirdperson_righthand": {"rotation": [75, 45, 0], "translation": [0, 2.5, 0], "scale": [0.25, 0.25, 0.25]},
            "firstperson_righthand": {"rotation": [0, 45, 0], "scale": [0.28, 0.28, 0.28]}}
    return {"parent": "block/block", "textures": names, "elements": elements, "display": show}


def blockstate():
    variants = {}
    for facing, turn in (("north", 0), ("east", 90), ("south", 180), ("west", 270)):
        for side in ("left", "right"):
            variant = {"model": f"{NS}:block/table_saw_{side}"}
            if turn:
                variant["y"] = turn
            variants[f"facing={facing},part={side}"] = variant
    return {"variants": variants}


def write_json(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        json.dump(data, f, indent=1)


def main():
    folder = os.path.join(OUT, "textures", "block")
    os.makedirs(folder, exist_ok=True)
    for name, tile in textures().items():
        png.write(os.path.join(folder, f"table_saw_{name}.png"), N, N, tile.p)
    for side in ("left", "right"):
        write_json(os.path.join(OUT, "models", "block", f"table_saw_{side}.json"), half(side))
    write_json(os.path.join(OUT, "models", "item", "table_saw.json"), item())
    write_json(os.path.join(OUT, "blockstates", "table_saw.json"), blockstate())


if __name__ == "__main__":
    main()
