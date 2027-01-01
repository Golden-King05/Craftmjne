"""Mine beside the real thing, before anyone else has to compare them.

    python3 studio/compare.py <texture name or image.png> <reference.png> [...]

The sheet shows each big and as a 3x3 wall, mine first, with how many colours each has and how
far apart its darkest and lightest are. It holds other people's art, so it goes in compare/,
which is never committed.
"""
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import check
import forge
import png
import preview
from canvas import N, Tile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def tile_of(what):
    if os.path.exists(what):
        tile = Tile(what)
        tile.p = forge.sampled(what)
        return tile
    import classic
    import classic_items  # noqa: F401
    import classic_more  # noqa: F401
    import crates  # noqa: F401
    import woods  # noqa: F401
    if what not in classic.T:
        raise SystemExit(f"{what!r} is neither a file nor a Classic texture")
    return classic.T[what]()


def numbers(tile):
    seen = [c for c in tile.p if c[3]]
    values = check.light(seen)
    return len(set(seen)), round(min(values)), round(max(values))


def compare(mine, references, root=None):
    tiles = [(mine, tile_of(mine))] + [(os.path.basename(r), tile_of(r)) for r in references]
    cell = 12 * N + 20
    s = preview.Sheet(cell * len(tiles) + 20, 2 * cell + 20)
    for k, (_, tile) in enumerate(tiles):
        x = 20 + k * cell
        s.blit(tile, x, 20, 12)
        for j in range(3):
            for i in range(3):
                s.blit(tile, x + i * N * 4, 20 + cell + j * N * 4, 4, checker=False)
    folder = os.path.join(root or ROOT, "compare")
    os.makedirs(folder, exist_ok=True)
    out = os.path.join(folder, os.path.splitext(os.path.basename(mine))[0] + ".png")
    s.save(out)
    return out, [(name, numbers(tile)) for name, tile in tiles]


def main(argv=None):
    args = argv if argv is not None else sys.argv[1:]
    if len(args) < 2:
        raise SystemExit(__doc__)
    out, rows = compare(args[0], args[1:])
    for name, (colours, dark, light) in rows:
        print(f"{name}: {colours} colours, brightness {dark} to {light}")
    print(out)


if __name__ == "__main__":
    main()
