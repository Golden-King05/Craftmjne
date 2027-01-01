"""Blocks side by side in a little lit world, which shows what a flat sheet hides.

    python3 studio/scene.py                       # grass, a tree, walls and crates
    python3 studio/scene.py stone red_rock ...    # the same, with walls of these

A preview drawn here, not the game: three fixed face brightnesses and a simple shadow.
"""
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import preview
from canvas import N
from classic import T
import classic_items  # noqa: F401
import classic_more  # noqa: F401
import crates  # noqa: F401
import woods  # noqa: F401

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
GRASS = (124, 189, 107, 255)
SIZE = 11
SCALE = 2


def shaded(tile, amount):
    t = tile.copy()
    t.p = [(round(c[0] * amount), round(c[1] * amount), round(c[2] * amount), c[3]) for c in t.p]
    return t


def block(name):
    """(top, side) for a Classic texture."""
    if name == "grass":
        top = preview.tinted(T["grass_top"](), GRASS)
        side = T["dirt"]()
        for y in range(3):
            for x in range(N):
                side.set(x, y, top.get(x, y + (x % 3 == 0)))
        return top, side
    if name.endswith("log_side"):
        return T[name.replace("log_side", "log_top")](), T[name]()
    if name not in T:
        raise SystemExit(f"no Classic texture {name!r}; there are: {', '.join(sorted(T))}")
    return T[name](), T[name]()


def layout(names=()):
    """{(x, y, z): texture name}: ground, then things standing on it. y is up."""
    world = {(x, 0, z): "grass" for x in range(SIZE) for z in range(SIZE)}
    for z in range(SIZE):
        world[(6, 0, z)] = "dirt"
    # a tree
    for y in range(1, 5):
        world[(2, y, 7)] = "log_side"
    for y, reach in ((4, 2), (5, 2), (6, 1)):
        for x in range(2 - reach, 3 + reach):
            for z in range(7 - reach, 8 + reach):
                if abs(x - 2) + abs(z - 7) < 2 * reach:
                    world.setdefault((x, y, z), "leaves")
    # walls along the back: the named textures, or planks and stone
    walls = list(names) or ["planks", "cobblestone"]
    for k, name in enumerate(walls[:3]):
        for i in range(3):
            for y in range(1, 4):
                world[(3 + k * 3 + i if k < 2 else 0, y, 0 if k < 2 else 1 + i)] = name
    # a stack of crates
    for pos in [(8, 1, 6), (9, 1, 6), (8, 1, 7), (8, 2, 6)]:
        world[pos] = "oak_crate"
    return world


def draw(names=(), root=None):
    world = layout(names)
    unit = N * SCALE
    height = max(y for _, y, _ in world) + 1
    s = preview.Sheet(2 * SIZE * unit + 40, SIZE * unit + (height + 1) * unit + 40)
    blocks = {name: block(name) for name in set(world.values())}
    for (x, y, z), name in sorted(world.items(), key=lambda kv: (kv[0][0] + kv[0][2], kv[0][1])):
        top, side = blocks[name]
        if any((x, up, z) in world for up in range(y + 1, height)):
            top = shaded(top, 0.65)  # something overhead
        sx = 20 + (x - z + SIZE - 1) * unit
        sy = 20 + (x + z) * unit // 2 + (height - y - 1) * unit
        s.cube(top, side, sx, sy, scale=SCALE)
    folder = os.path.join(root or ROOT, "docs")
    os.makedirs(folder, exist_ok=True)
    out = os.path.join(folder, "scene.png")
    s.save(out)
    return out


if __name__ == "__main__":
    print(draw(sys.argv[1:]))
