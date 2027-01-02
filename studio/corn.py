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


def drawing():
    p = {}
    green = lambda level: rgb(GREEN[max(0, min(5, level))])
    for shade, points in LEAVES:
        pixels = [q for a, b in zip(points, points[1:]) for q in plants.line(a, b)]
        for k, (x, y) in enumerate(pixels):
            along = k / (len(pixels) - 1)
            p[x, y] = green(shade + (1 if 0.25 < along < 0.65 else 0))  # the arch catches the light
            if along < 0.85 and y + 1 < 32:  # broad near the stalk, its underside in shade
                p[x, y + 1] = green(shade - (0 if along < 0.45 else 1))
            if along < 0.45 and y + 2 < 32:
                p[x, y + 2] = green(shade - 1)
    for y in range(4, 32):  # the stalk, lit on the left, ringed at each joint
        joint = y in NODES
        p[7, y] = green(5 if joint else 3)
        p[8, y] = green(3 if joint else 1)
        if y - 1 in NODES:
            p[7, y], p[8, y] = green(1), green(0)
    for strand in TASSEL:
        for a, b in zip(strand, strand[1:]):
            for x, y in plants.line(a, b):
                p[x, y] = rgb(STRAW[2 if x < 7 else 0 if x > 8 else 1])
    for y in range(1, 5):  # the middle spike, two wide
        p[8, y] = rgb(STRAW[0])
    for x0, y0, lean in EARS:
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


# the husk leaf on the ear's upper left, (x, y, shade, 0 dark to 4 lit). Its twin on the lower
# right is the same shape mirrored, two shades down; those on the diagonal are the stub.
HUSK_LEAF = ((3, 6, 4), (3, 7, 4), (4, 7, 3), (3, 8, 4), (4, 8, 3), (3, 9, 4), (4, 9, 3), (5, 9, 2), (3, 10, 4),
             (4, 10, 3), (5, 10, 2), (3, 11, 3), (4, 11, 2), (3, 12, 2), (2, 13, 3), (1, 14, 2), (1, 13, 3), (2, 12, 3))


def item():
    """One ear, corner to corner: rows of kernels, the husk peeled back at its foot."""
    p = {}
    for y in range(N):
        for x in range(N):
            across, along = x + y - 15, x - y  # off the diagonal, and up it
            if abs(across) <= 3 and -5 <= along <= 11 and not (abs(across) == 3 and (along > 7 or along < -3)) \
                    and not (along > 9 and abs(across) > 1):
                level = 3 - (across + 2) // 3  # lit on the upper left
                level += 1 if x % 2 == 0 and y % 2 == 0 else -1 if x % 2 and y % 2 else 0  # each kernel
                p[x, y] = rgb(KERNEL[max(0, min(4, level))])
    for x, y, level in HUSK_LEAF:
        p[x, y] = rgb(HUSK[level])
        if x + y < 15:
            p[plants.mirrored(x, y)] = rgb(HUSK[max(0, level - 2)])
    for q, tone in (((14, 1), 0), ((13, 1), 1), ((14, 0), 1)):  # the silk, straight off the tip
        p[q] = rgb(SILK[tone])
        p[plants.mirrored(*q)] = rgb(SILK[0])
    t = Tile("corn:item")
    t.p = [p.get((x, y), CLEAR) for y in range(N) for x in range(N)]
    return t


def textures():
    p = drawing()
    return {"block/corn_top": tile(p, 0, "top"), "block/corn_bottom": tile(p, N, "bottom"), "item/corn": item()}


def main():
    plants.write_files(OUT, "corn", textures())


if __name__ == "__main__":
    main()
