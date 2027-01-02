"""A two block tall corn plant for the owner's mod: bottom and top, the ear as an item, model
files. Made the way docs/PLANTS.md says.

    python3 studio/corn.py      # models/corn/assets/yourmod/
"""
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import plants
from canvas import CLEAR, N, Tile, rgb

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "models", "corn", "assets", "yourmod")
GREEN = ("#2c3d1e", "#3e5627", "#526f2f", "#6a8a38", "#85a344", "#a3ba56")  # 0 to 5
HUSK = ("#5a6b30", "#768a3f", "#93a451", "#b1bb6a", "#cccf88")  # the wrap round an ear
KERNEL = ("#8c6416", "#b5871f", "#d6a72a", "#e9c343", "#f5db6c")
STRAW = ("#877748", "#ac9a60", "#c9b87e")  # the tassel
SILK = ("#7d4f2c", "#a87443")

# Long leaves arching out from the stalk and drooping at the tip: (shade, points). Back first.
LEAVES = (
    (0, ((8, 31), (9, 24), (11, 20), (12, 20))),
    (0, ((7, 31), (5, 22), (4, 20), (2, 21))),
    (1, ((7, 30), (4, 25), (2, 25), (1, 27), (0, 30))),
    (1, ((8, 27), (11, 22), (13, 21), (14, 22), (15, 25))),
    (3, ((7, 23), (4, 18), (2, 17), (1, 18), (0, 21))),
    (2, ((8, 18), (11, 12), (13, 11), (14, 12), (15, 16))),
    (3, ((7, 14), (4, 9), (2, 8), (1, 10), (1, 13))),
    (4, ((8, 11), (10, 7), (12, 6), (13, 6), (14, 9))),
    (2, ((8, 31), (11, 28), (13, 28), (14, 30))),
)
# the tassel's strands, from the head of the stalk outward
TASSEL = (((7, 5), (5, 3), (4, 1)), ((8, 5), (10, 3), (11, 1)), ((7, 6), (4, 5), (3, 6)), ((8, 6), (11, 5), (12, 6)),
          ((7, 5), (7, 0)))
# Ears: (left column, top row, which way it leans off the stalk)
EARS = ((3, 17, -1), (9, 12, 1))
NODES = (10, 17, 23, 28)  # the joints of the stalk


# The stages before the full plant: (top of the stalk, leaves, how broad their bases are). Ages 0
# to 2 are one block; 3 and 4 are two. Young growth is a lighter green.
STAGES = (
    (28, ((3, ((7, 30), (5, 28), (3, 28))), (4, ((8, 29), (10, 27), (12, 27))), (5, ((7, 28), (7, 26)))), 2),
    (23, ((2, ((7, 31), (5, 28), (3, 28), (2, 30))), (3, ((8, 29), (11, 25), (13, 25), (14, 27))),
          (4, ((7, 26), (5, 22), (3, 22))), (5, ((8, 24), (10, 20), (11, 19)))), 2),
    (18, ((1, ((7, 30), (4, 26), (2, 26), (0, 30))), (2, ((8, 28), (11, 23), (13, 22), (15, 26))),
          (3, ((7, 24), (4, 19), (2, 18), (0, 22))), (4, ((8, 22), (11, 17), (13, 17), (14, 20))),
          (5, ((7, 20), (6, 17), (4, 16))), (4, ((8, 19), (9, 16), (11, 16)))), 3),
    (11, ((0, ((8, 31), (9, 24), (11, 20), (12, 20))), (1, ((7, 30), (4, 25), (2, 25), (1, 27), (0, 30))),
          (1, ((8, 27), (11, 22), (13, 21), (14, 22), (15, 25))), (3, ((7, 23), (4, 18), (2, 17), (1, 18), (0, 21))),
          (3, ((8, 19), (11, 14), (13, 13), (15, 17))), (4, ((7, 15), (5, 10), (3, 10), (2, 13))),
          (5, ((8, 13), (10, 9), (12, 9))), (2, ((8, 31), (11, 28), (13, 28), (14, 30)))), 3),
)
GREEN_EARS = ((5, 18), (9, 13))  # the ears still shut in their husks, at the stage before ripe


def leaf(p, shade, points, broad=3):
    """One arching leaf, broad near the stalk with its underside in shade."""
    pixels = [q for a, b in zip(points, points[1:]) for q in plants.line(a, b)]
    for k, (x, y) in enumerate(pixels):
        along = k / (len(pixels) - 1)
        p[x, y] = rgb(GREEN[max(0, min(5, shade + (1 if 0.25 < along < 0.65 else 0)))])
        if along < 0.85 and y + 1 < 32:
            p[x, y + 1] = rgb(GREEN[max(0, min(5, shade - (0 if along < 0.45 else 1)))])
        if along < 0.45 and y + 2 < 32 and broad > 2:
            p[x, y + 2] = rgb(GREEN[max(0, min(5, shade - 1))])


def stalk(p, top):
    for y in range(top, 32):
        joint = y in NODES
        p[7, y] = rgb(GREEN[5 if joint else 3])
        p[8, y] = rgb(GREEN[3 if joint else 1])
        if y - 1 in NODES:
            p[7, y], p[8, y] = rgb(GREEN[1]), rgb(GREEN[0])


def young(age):
    """{(x, y): colour} over 16 by 32 for a stage before the full plant; 4 is the full plant with
    its ears still green."""
    if age == len(STAGES):
        return drawing(ripe=False)
    top, leaves, broad = STAGES[age]
    p = {}
    for shade, points in leaves:
        leaf(p, shade, points, broad)
    stalk(p, top)
    return plants.textured(p, lambda x, y: 31 - y + x, GREEN)


def drawing(ripe=True):
    p = {}
    for shade, points in LEAVES:
        leaf(p, shade, points)
    stalk(p, 4)
    for strand in TASSEL:
        for a, b in zip(strand, strand[1:]):
            for x, y in plants.line(a, b):
                p[x, y] = rgb(STRAW[2 if x < 7 else 0 if x > 8 else 1])
    for y in range(1, 5):  # the middle spike, two wide
        p[8, y] = rgb(STRAW[0])
    if not ripe:  # slim green ears, no kernels showing yet
        for x0, y0 in GREEN_EARS:
            for k, row in enumerate(("..", "43", "432", "432", "431", "32", "21")):
                for i, level in enumerate(row):
                    if level != ".":
                        p[x0 + i, y0 + k] = rgb(HUSK[int(level)])
            p[x0, y0] = rgb(SILK[1])
    for x0, y0, lean in EARS if ripe else ():
        # an ear: four across and eight down, round at the ends, husk outside and kernels between
        for k in range(8):
            y = y0 + k
            for i in range(4):
                x = x0 + i
                if (k == 0 and i in (0, 3)) or (k == 7 and i in (0, 3)):
                    continue
                inner = i in (1, 2) and k < 6 or (k in (1, 2, 3) and i == (3 if lean < 0 else 0))
                if inner:
                    level = (3, 2)[i % 2] + (1 if (k + i) % 2 == 0 else -1) - (1 if k > 4 else 0)
                    p[x, y] = rgb(KERNEL[max(0, min(4, level))])
                else:
                    level = 4 if i == 0 else 3 if i == 1 else 2 if i == 2 else 1
                    p[x, y] = rgb(HUSK[max(0, level - (1 if k == 7 else 0))])
        for dx, dy, tone in ((1, -1, 1), (2, -1, 0), (1 + lean, -2, 1), (2 + lean, -2, 0)):
            p[x0 + dx, y0 + dy] = rgb(SILK[tone])
    return plants.textured(p, lambda x, y: 31 - y + x, GREEN)


def tile(p, y0, name):
    t = Tile("corn:" + name)
    t.p = [p.get((x, y0 + y), CLEAR) for y in range(N) for x in range(N)]
    return t


# The item, measured along the diagonal from bottom left to top right and across it. Half widths:
# how fat the ear is, and for the husk the band it covers (from, to) at each step along.
EAR = {-5: 2, -4: 3, -3: 4, -2: 4, -1: 4, 0: 4, 1: 4, 2: 4, 3: 4, 4: 4, 5: 4, 6: 4, 7: 4, 8: 3, 9: 3, 10: 2, 11: 1}
HUSK_BAND = {-13: (0, 0), -12: (0, 1), -11: (0, 0), -10: (0, 1), -9: (0, 2), -8: (0, 3), -7: (0, 3), -6: (0, 4), -5: (0, 4), -4: (2, 4),
             -3: (3, 5), -2: (3, 5), -1: (4, 5), 0: (4, 5), 1: (4, 5), 2: (5, 5), 3: (5, 5)}


def item():
    """A fat ear with its husk cupped round the foot, the leaves running up its sides. Leaves
    that stick out crossways read as the guard of a sword."""
    p = {}
    for y in range(N):
        for x in range(N):
            across, along = x + y - 15, x - y
            if abs(across) <= EAR.get(along, -1):
                level = 3 if across < -1 else 2 if across < 2 else 1
                level += 1 if x % 2 == 0 and y % 2 == 0 else -1 if x % 2 and y % 2 else 0  # each kernel
                p[x, y] = rgb(KERNEL[max(0, min(4, level))])
            low, high = HUSK_BAND.get(along, (1, 0))
            if low <= abs(across) <= high:
                if across < 0:
                    level = 4 if abs(across) == high else 3
                else:
                    level = 2 if abs(across) < high else 1
                if across == 0 or (abs(across) == 2 and -8 <= along <= -5):
                    level = 2 if across <= 0 else 1  # the folds between the leaves
                p[x, y] = rgb(HUSK[level])
    for q, tone in (((13, 2), 1), ((14, 1), 1), ((13, 1), 1), ((12, 1), 1), ((13, 0), 0)):  # the silk
        p[q] = rgb(SILK[tone])
        p[plants.mirrored(*q)] = rgb(SILK[0 if sum(q) < 15 else tone])
    t = Tile("corn:item")
    t.p = [p.get((x, y), CLEAR) for y in range(N) for x in range(N)]
    return t


# A seed is a kernel: broad at the top, drawn to a pale tip where it sat on the cob. 0 to 4 the
# yellows, w and v the tip.
# flat on top, squared shoulders, drawing in to the pale tip; the right and foot edges dark
SEED = ("23321.", "344310", "332210", ".2210.", "..wv..")
LEANING = (".23321", ".34431", "23321.", "w210..", "v.....")  # one tipped over to the side
SEEDS = ((SEED, 1, 2), (LEANING, 8, 1), (SEED, 9, 8), (LEANING, 2, 9))  # (which, x, y)


def seeds():
    """A small handful of kernels, spread out, each lit from the upper left."""
    t = Tile("corn:seeds")
    t.p = [CLEAR] * (N * N)
    for shape, x0, y0 in SEEDS:
        for y, row in enumerate(shape):
            for x, c in enumerate(row):
                if c != ".":
                    t.set(x0 + x, y0 + y, rgb(STRAW[2] if c == "w" else STRAW[1] if c == "v" else KERNEL[int(c)]))
    return t


def textures():
    p = drawing()
    made = {}
    for age in range(len(STAGES) + 1):
        stage = young(age)
        made[f"block/corn_stage{age}_bottom"] = tile(stage, N, f"{age}b")
        if age >= 3:
            made[f"block/corn_stage{age}_top"] = tile(stage, 0, f"{age}t")
    empty = Tile("corn:empty")
    empty.p = [CLEAR] * (N * N)
    made["block/corn_empty"] = empty  # the upper half of a plant not yet two tall
    return made | {"block/corn_top": tile(p, 0, "top"), "block/corn_bottom": tile(p, N, "bottom"), "item/corn": item(), "item/corn_seeds": seeds()}


RIPE = len(STAGES) + 1  # the last age


def blockstate():
    """Every age and half. Ages 0 to 2 have nothing above."""
    variants = {}
    for age in range(RIPE + 1):
        stem = "corn" if age == RIPE else f"corn_stage{age}"
        variants[f"age={age},half=lower"] = {"model": f"{plants.NS}:block/{stem}_bottom"}
        variants[f"age={age},half=upper"] = {"model": f"{plants.NS}:block/{stem}_top" if age >= 3 else
                                             f"{plants.NS}:block/corn_empty"}
    return {"variants": variants}


def main():
    made = textures()
    plants.write_files(OUT, "corn", made)
    for name in made:
        if name.startswith("block/"):
            model = name.split("/")[1]
            plants.write_json(os.path.join(OUT, "models", "block", model + ".json"),
                              {"parent": "minecraft:block/cross", "render_type": "minecraft:cutout",
                               "textures": {"cross": f"{plants.NS}:{name}"}})
    plants.write_json(os.path.join(OUT, "blockstates", "corn.json"), blockstate())
    plants.write_json(os.path.join(OUT, "models", "item", "corn_seeds.json"),
                      {"parent": "minecraft:item/generated", "textures": {"layer0": f"{plants.NS}:item/corn_seeds"}})


if __name__ == "__main__":
    main()
