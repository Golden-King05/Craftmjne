"""What the plants share: the grain along a blade, straight lines, and a mod's model files.
docs/PLANTS.md says how a plant is put together."""
import json
import os

import png
from canvas import N, mix, rgb

NS = "yourmod"  # stands for the mod's id

# What keeps the blades from reading as plastic strips: runs of lighter and darker up each column,
# never the same run side by side. Read at a different place per column.
RIPPLE = "000+++0000---000++00000--000+++00---0"
OLIVE, SHADOW = "#a39a4e", "#1f3327"  # lit runs lean yellow, shaded runs lean blue


def between(ramp, at):
    """The ramp's colour `at` a level, which may fall between two of its shades."""
    at = max(0.0, min(len(ramp) - 1.0, at))
    low = int(at)
    return mix(rgb(ramp[low]), rgb(ramp[min(low + 1, len(ramp) - 1)]), at - low)


def textured(p, along, greens, furred=()):
    """`p` {(x, y): colour} with the pixels of the `greens` ramp rippled, and those of each ramp in
    `furred` given a finer grain. `along` says how far up its part a pixel is."""
    leaves = [rgb(h) for h in greens]
    rest = [(ramp, [rgb(h) for h in ramp]) for ramp in furred]
    out = dict(p)
    for (x, y), c in p.items():
        if c in leaves:
            mark = RIPPLE[(along(x, y) + x * 13) % len(RIPPLE)]
            made = between(greens, leaves.index(c) + {"+": 0.75, "-": -0.75, "0": 0.0}[mark])
            out[x, y] = made if mark == "0" else mix(made, rgb(OLIVE if mark == "+" else SHADOW), 0.16)
            continue
        for ramp, colours in rest:
            if c in colours:
                grain = (along(x, y) * 3 + x * 5) % 7
                out[x, y] = between(ramp, colours.index(c) + {0: 1.0, 3: -0.9, 5: 0.5, 2: -0.4}.get(grain, 0.0))
    return out


def line(a, b):
    """The pixels from a to b, joined, whichever way it runs."""
    (x0, y0), (x1, y1) = a, b
    steps = max(abs(x1 - x0), abs(y1 - y0), 1)
    return [(round(x0 + (x1 - x0) * k / steps), round(y0 + (y1 - y0) * k / steps)) for k in range(steps + 1)]


def mirrored(x, y):
    """The pixel's twin across an item's diagonal, bottom left to top right. An item drawn the same
    on both sides of it sits straight; one side standing up further than the other looks crooked."""
    return N - 1 - y, N - 1 - x


def write_json(path, data):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        json.dump(data, f, indent=1)


def write_files(out, name, textures):
    """A two block plant's textures, models and blockstate, under `out` (assets/<mod>/)."""
    for path, tile in textures.items():
        full = os.path.join(out, "textures", path + ".png")
        os.makedirs(os.path.dirname(full), exist_ok=True)
        png.write(full, N, N, tile.p)
    for half in ("top", "bottom"):
        write_json(os.path.join(out, "models", "block", f"{name}_{half}.json"),
                   {"parent": "minecraft:block/cross", "render_type": "minecraft:cutout",
                    "textures": {"cross": f"{NS}:block/{name}_{half}"}})
    write_json(os.path.join(out, "models", "item", f"{name}.json"),
               {"parent": "minecraft:item/generated", "textures": {"layer0": f"{NS}:item/{name}"}})
    write_json(os.path.join(out, "blockstates", f"{name}.json"),
               {"variants": {"half=lower": {"model": f"{NS}:block/{name}_bottom"},
                             "half=upper": {"model": f"{NS}:block/{name}_top"}}})
