"""The parts of a texture that stay their own colour whatever the rest is made of: moss on a
brick, the pale mortar between red bricks, an ore's flecks.

    python3 studio/accents.py <.../assets/minecraft/textures> <version>

shapes/ACCENTS.md       which textures have such a part, how much of the tile, its colours
reference/accents.png   each one grey with the part left in colour. It shows where the game's
                        pixels are: never committed, never published
"""
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import png
import preview
import shapes
from canvas import N, Tile, lum

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FAR = 22  # how far a pixel's tint must be from the base's to be a different thing
MUTED = 35  # a tint weaker than this is a greyish colour
ORES = "coal iron copper gold redstone emerald lapis diamond".split()

# (texture, the plain thing it sits on or None, how to tell, what the part is)
# "tint": its hue or strength differs from the base's. "new": a colour the base never uses.
# "muted": much greyer than the rest (mortar between saturated bricks).
ACCENTS = [
    ("mossy_cobblestone", "cobblestone", "tint", "moss"),
    ("mossy_stone_bricks", "stone_bricks", "tint", "moss"),
    ("bricks", None, "muted", "mortar"),
    ("gilded_blackstone", "blackstone", "tint", "gold"),
    ("crying_obsidian", "obsidian", "new", "glowing tears"),
    ("grass_block_side", "dirt", "tint", "grass fringe"),
    ("podzol_side", "dirt", "new", "leaf litter"),
    ("mycelium_side", "dirt", "tint", "mycelium"),
    ("crimson_nylium_side", "netherrack", "new", "crimson growth"),
    ("warped_nylium_side", "netherrack", "tint", "warped growth"),
    ("nether_gold_ore", "netherrack", "tint", "gold flecks"),
    ("nether_quartz_ore", "netherrack", "tint", "quartz flecks"),
] + [(f"{m}_ore", "stone", "new", f"{m} flecks") for m in ORES] \
  + [(f"deepslate_{m}_ore", "deepslate", "new", f"{m} flecks") for m in ORES]


def tint(c):
    """A colour with its brightness taken out."""
    level = lum(c)
    return tuple(c[i] - level for i in range(3))


def apart(a, b):
    return sum((x - y) ** 2 for x, y in zip(a, b)) ** 0.5


def middle(pixels):
    tints = [tint(c) for c in pixels if c[3]]
    return tuple(sorted(t[i] for t in tints)[len(tints) // 2] for i in range(3))


def mask(pixels, base, how, far=FAR):
    """True where a pixel belongs to the accent."""
    if how == "new":
        seen = {c[:3] for c in base}
        return [c[3] > 0 and c[:3] not in seen for c in pixels]
    if how == "muted":
        return [c[3] > 0 and apart(tint(c), (0, 0, 0)) < MUTED for c in pixels]
    usual = middle(base if base is not None else pixels)
    return [c[3] > 0 and apart(tint(c), usual) > far for c in pixels]


def picture(pixels, part):
    """Grey everywhere but the accent."""
    t = Tile("accent")
    t.p = [c if own or not c[3] else (round(lum(c)),) * 3 + (255,) for c, own in zip(pixels, part)]
    return t


def measure(textures):
    read = lambda n: png.read(os.path.join(textures, "block", n + ".png"))[2][:N * N]
    out = []
    for name, base, how, what in ACCENTS:
        pixels = read(name)
        part = mask(pixels, read(base) if base else None, how)
        colours = sorted({c[:3] for c, own in zip(pixels, part) if own}, key=lum)
        out.append(dict(name=name, base=base, what=what, share=round(100 * sum(part) / (N * N)),
                        colours=["#%02x%02x%02x" % c for c in colours], picture=picture(pixels, part)))
    return out


def document(found, version):
    lines = [f"# Parts that keep their own colour ({version})", "",
             "Made by `studio/accents.py`. When a new block borrows one of these shapes, recolour the "
             "base and keep this part in its own colours. `reference/accents.png` (never committed) "
             "shows which pixels they are; the numbers here match it.", "",
             "| # | Texture | Sits on | Part | Share of tile | Its colours, dark to light |",
             "|---|---|---|---|---|---|"]
    for k, e in enumerate(found, 1):
        lines.append(f"| {k} | {e['name']} | {e['base'] or '-'} | {e['what']} | {e['share']}% | {' '.join(e['colours'])} |")
    return "\n".join(lines) + "\n"


def write(textures, version, root=ROOT):
    found = measure(textures)
    os.makedirs(os.path.join(root, "shapes"), exist_ok=True)
    with open(os.path.join(root, "shapes", "ACCENTS.md"), "w") as f:
        f.write(document(found, version))
    side = N * 7
    s = preview.Sheet(6 * (side + 14) + 10, ((len(found) + 5) // 6) * (side + 24) + 10)
    for k, e in enumerate(found):
        x, y = 10 + (k % 6) * (side + 14), 10 + (k // 6) * (side + 24)
        shapes.number(s, k + 1, x, y)
        s.blit(e["picture"], x, y + 18, 7, checker=False)
    os.makedirs(os.path.join(root, "reference"), exist_ok=True)
    out = os.path.join(root, "reference", "accents.png")
    s.save(out)
    return found, out


if __name__ == "__main__":
    found, out = write(sys.argv[1], sys.argv[2])
    for k, e in enumerate(found, 1):
        print(k, e["name"], f"{e['share']}%", len(e["colours"]), "colours")
    print(out)
