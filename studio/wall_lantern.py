"""A lantern hung from a wall on a post and arm. The lantern is the game's own hanging lantern
(its boxes, and its texture by name, so none of its art is here); the bracket is ours.

    python3 studio/wall_lantern.py      # models/wall_lantern/assets/yourmod/

As written the lantern faces north: the wall is on the south side of the block.
"""
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import plants
import png
import woods
from canvas import N, Tile, mix, rgb

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "models", "wall_lantern", "assets", "yourmod")
NS = plants.NS
IRON = ("#1f222b", "#2b2f3a", "#3a3f4c", "#4b5160", "#626978")  # dark, as the lantern's frame is


# The four ages of copper: its own shades dark to light, the shades of the crust that creeps over
# it, and how much of the bracket the crust has reached (out of 16).
COPPERS = {
    "copper": (("#5c2f22", "#7c3f2c", "#9d5439", "#bb6a47", "#d5855c"), None, 0),
    "exposed_copper": (("#55403a", "#6e534a", "#89685c", "#a17d6e", "#b89282"), ("#78806a", "#8d957c", "#a2aa90"), 5),
    "weathered_copper": (("#24403a", "#304f46", "#3d6053", "#4c7260", "#5f8670"), ("#636c46", "#767f52", "#8b9462"), 5),
    "oxidized_copper": (("#27584d", "#337063", "#43897a", "#55a08e", "#6cb6a1"), ("#3d8375", "#4f9c8a", "#68b39e"), 6),
}


def metal(name, ramp=IRON, crust=None, reach=0):
    """A metal bar: lit along one edge, shaded along the other, with a little wear and, on old
    copper, patches of crust a few pixels long."""
    t = Tile(f"wall_lantern:{name}")
    for y in range(N):
        for x in range(N):
            level = (3, 2, 2, 1)[x % 4]
            level += 1 if (y * 3 + (x // 4) * 5) % 11 < 2 else -1 if (y * 5 + x // 4) % 13 < 2 else 0
            level = max(0, min(4, level))
            # a faint mottling: strong patches on a bar two pixels wide read as stripes
            patch = (x * 5 + (y // 2) * 7 + y // 3) % 16
            colour = rgb(ramp[level])
            t.set(x, y, mix(colour, rgb(crust[min(2, level // 2)]), 0.4) if patch < reach else colour)
    return t


def box(a, b, texture="#bracket", rotation=None):
    """A box of the bracket, each face taking the piece of texture its own size."""
    w, h, d = (b[i] - a[i] for i in range(3))
    sizes = {"north": (w, h), "south": (w, h), "east": (d, h), "west": (d, h), "up": (w, d), "down": (w, d)}
    element = {"from": a, "to": b, "faces": {f: {"uv": [0, 0, u, v], "texture": texture} for f, (u, v) in sizes.items()}}
    if rotation:
        element["rotation"] = rotation
    return element


def bracket():
    return [
        box([7, 6, 14], [9, 16, 16]),  # the post, flat on the wall
        box([6, 4, 14], [10, 6, 16]),  # its foot
        box([7, 14, 6], [9, 16, 14]),  # the arm
        box([7.5, 8, 11], [8.5, 15, 12], rotation={"origin": [8, 11.5, 11.5], "axis": "x", "angle": -45}),  # brace
    ]


def lantern():
    """The game's hanging lantern, with its chain shortened to end inside the arm."""
    def faces(uv, sides):
        return {f: {"uv": list(uv), "texture": "#lantern"} for f in sides}

    sides = ("north", "south", "west", "east")
    turned = {"origin": [8, 8, 8], "axis": "y", "angle": 45}
    return [
        {"from": [5, 1, 5], "to": [11, 8, 11], "faces": faces((0, 9, 6, 15), ("down", "up")) | faces((0, 2, 6, 9), sides)},
        {"from": [6, 8, 6], "to": [10, 10, 10], "faces": faces((1, 10, 5, 14), ("down", "up")) | faces((1, 0, 5, 2), sides)},
        {"from": [6.5, 11, 8], "to": [9.5, 15, 8], "rotation": turned,
         "faces": {"north": {"uv": [14, 1, 11, 5], "texture": "#lantern"}, "south": {"uv": [11, 1, 14, 5], "texture": "#lantern"}}},
        {"from": [8, 10, 6.5], "to": [8, 14, 9.5], "rotation": turned,
         "faces": {"west": {"uv": [14, 6, 11, 10], "texture": "#lantern"}, "east": {"uv": [11, 6, 14, 10], "texture": "#lantern"}}},
    ]


def model(material, lamp="minecraft:block/lantern"):
    return {"parent": "block/block", "render_type": "minecraft:cutout",
            "textures": {"lantern": lamp, "bracket": f"{NS}:block/wall_lantern_{material}", "particle": lamp},
            "elements": lantern() + bracket()}


def textures():
    planks = woods.tiles("oak")[2]
    upright = planks.copy()  # grain running up the post
    upright.p = [planks.get(y, x) for y in range(N) for x in range(N)]
    return {"iron": metal("iron"), "oak": upright} | {name: metal(name, *look) for name, look in COPPERS.items()}


# (block name, bracket, the game's lantern). A waxed lantern looks the same as an unwaxed one, so
# it reuses that model.
VERSIONS = (("wall_lantern", "iron", "minecraft:block/lantern"), ("oak_wall_lantern", "oak", "minecraft:block/lantern"),
            ("soul_wall_lantern", "iron", "minecraft:block/soul_lantern")) + tuple(
    (f"{name}_wall_lantern", name, f"minecraft:block/{name}_lantern") for name in COPPERS)


def main():
    for material, tile in textures().items():
        os.makedirs(os.path.join(OUT, "textures", "block"), exist_ok=True)
        png.write(os.path.join(OUT, "textures", "block", f"wall_lantern_{material}.png"), N, N, tile.p)
    for name, material, lamp in VERSIONS:
        plants.write_json(os.path.join(OUT, "models", "block", name + ".json"), model(material, lamp))
        plants.write_json(os.path.join(OUT, "models", "item", name + ".json"), {"parent": f"{NS}:block/{name}"})
        variants = {f"facing={facing}": {"model": f"{NS}:block/{name}", **({"y": turn} if turn else {})}
                    for facing, turn in (("north", 0), ("east", 90), ("south", 180), ("west", 270))}
        plants.write_json(os.path.join(OUT, "blockstates", name + ".json"), {"variants": variants})


if __name__ == "__main__":
    main()
