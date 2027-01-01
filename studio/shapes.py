"""Which of the game's textures are the same shape in different colours, so a new block can
start from a shape that exists.

    python3 studio/shapes.py <.../assets/minecraft/textures> <version>

shapes/families.json  the families: names only
shapes/README.md      the same, to read
reference/            one grey picture a family. It is the game's art: never committed, never
                      published; run this again to remake it
"""
import json
import os
import re
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import png
import preview
from canvas import N, Tile, lum

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
SAME = 0.93  # how alike the light and dark of two tiles must be to count as one shape
COLUMNS = 8
# the turning frames of one needle or dial, not shapes a new item would borrow
FRAMES = re.compile(r"/(recovery_)?(compass|clock)_\d+$")


def shape_of(pixels):
    """The tile's light and dark with colour and contrast taken out, and which pixels are there."""
    mask = tuple(c[3] > 127 for c in pixels)
    values = [lum(c) for c, there in zip(pixels, mask) if there]
    if not values:
        return None
    mean = sum(values) / len(values)
    std = (sum((v - mean) ** 2 for v in values) / len(values)) ** 0.5
    if std < 2:
        return None  # flat: it has no shape to share
    return mask, [(lum(c) - mean) / std if there else 0.0 for c, there in zip(pixels, mask)]


def alike(a, b):
    """-1 to 1. Tiles whose see-through pixels differ much aren't the same shape."""
    both = [i for i in range(N * N) if a[0][i] and b[0][i]]
    either = sum(x or y for x, y in zip(a[0], b[0]))
    if len(both) < 0.9 * either:
        return -1.0
    return sum(a[1][i] * b[1][i] for i in both) / len(both)


def families(shapes, same=SAME):
    """`shapes` is {name: shape}. Each family is built round its most connected member, and
    everything in it is that alike to that one, so families can't chain into each other."""
    names = sorted(shapes)
    near = {n: {n} for n in names}
    for i, a in enumerate(names):
        for b in names[i + 1:]:
            if alike(shapes[a], shapes[b]) >= same:
                near[a].add(b)
                near[b].add(a)
    left, out = set(names), []
    while left:
        head = min(left, key=lambda n: (-len(near[n] & left), len(n), n))
        group = near[head] & left
        left -= group
        if len(group) > 1:
            out.append([head] + sorted(group - {head}))
    return sorted(out, key=lambda g: (-len(g), g[0]))


def load(textures):
    shapes, tiles = {}, {}
    for folder in ("block", "item"):
        for file in sorted(os.listdir(os.path.join(textures, folder))):
            if not file.endswith(".png") or FRAMES.search(f"{folder}/{file[:-4]}"):
                continue
            w, h, pixels = png.read(os.path.join(textures, folder, file))
            if w != N or h % N:
                continue  # the 16x16 world only (first frame of anything animated)
            shape = shape_of(pixels[:N * N])
            if shape:
                name = f"{folder}/{file[:-4]}"
                shapes[name], tiles[name] = shape, shape
    return shapes, tiles


def grey(shape):
    mask, values = shape
    t = Tile("grey")
    t.p = [(v, v, v, 255) if there else (0, 0, 0, 0)
           for v, there in ((max(0, min(255, round(140 + 55 * z))), m) for z, m in zip(values, mask))]
    return t


def number(s, n, x, y):
    from forge import DIGITS
    digits = dict(DIGITS)
    digits.update({0: "###/#.#/#.#/#.#/###", 6: "###/#../###/#.#/###", 7: "###/..#/..#/.#./.#.",
                   8: "###/#.#/###/#.#/###", 9: "###/#.#/###/..#/###"})
    for k, ch_ in enumerate(str(n)):
        for j, line in enumerate(digits[int(ch_)].split("/")):
            for i, ch in enumerate(line):
                if ch == "#":
                    for dy in range(3):
                        for dx in range(3):
                            s.px(x + k * 12 + i * 3 + dx, y + j * 3 + dy, (235, 235, 240, 255))


def pictures(groups, tiles, folder, per_page=48):
    os.makedirs(folder, exist_ok=True)
    pages = []
    for page in range(0, len(groups), per_page):
        part = groups[page:page + per_page]
        cw, ch = 16 * 6 + 14, 16 * 6 + 24
        s = preview.Sheet(COLUMNS * cw + 10, ((len(part) + COLUMNS - 1) // COLUMNS) * ch + 10)
        for k, group in enumerate(part):
            x, y = 10 + (k % COLUMNS) * cw, 10 + (k // COLUMNS) * ch
            number(s, page + k + 1, x, y)
            s.blit(grey(tiles[group[0]]), x, y + 18, 6)
        pages.append(os.path.join(folder, f"shapes-{page // per_page + 1}.png"))
        s.save(pages[-1])
    return pages


def readme(groups, version, total):
    lines = [f"# Shapes the game reuses ({version})", "",
             "Textures that are one shape in different colours, found by `studio/shapes.py` comparing "
             "their light and dark. Before drawing a new block, look here for a shape it belongs to.",
             f"{len(groups)} families, covering {sum(map(len, groups))} of {total} textures. "
             "Numbers match the pictures in `reference/`, which is never committed.", "",
             "Being in a family means looking alike, not that the game built one from another. Shapes that "
             "share only a layout (the bricks) are described by hand in `LAYOUTS.md`.", ""]
    for k, group in enumerate(groups, 1):
        short = [n.replace("block/", "") for n in group]
        lines.append(f"**{k}. {short[0]}** ({len(group)}): {', '.join(short[1:])}")
        lines.append("")
    return "\n".join(lines)


def write(textures, version, root=ROOT):
    shapes, tiles = load(textures)
    groups = families(shapes)
    os.makedirs(os.path.join(root, "shapes"), exist_ok=True)
    with open(os.path.join(root, "shapes", "families.json"), "w") as f:
        json.dump({"version": version, "same": SAME, "families": groups}, f, indent=1)
    with open(os.path.join(root, "shapes", "README.md"), "w") as f:
        f.write(readme(groups, version, len(shapes)))
    return groups, pictures(groups, tiles, os.path.join(root, "reference")), len(shapes)


if __name__ == "__main__":
    groups, pages, total = write(sys.argv[1], sys.argv[2])
    print(f"{total} textures, {len(groups)} families covering {sum(map(len, groups))}")
    for k, g in enumerate(groups[:30], 1):
        print(k, len(g), g[0], "|", ", ".join(n.split("/")[-1] for n in g[1:9]))
    print(pages)
