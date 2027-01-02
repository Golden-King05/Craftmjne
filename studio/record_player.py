"""A one block record player, open and shut, with a plain black record.

    python3 studio/record_player.py      # models/record_player/assets/yourmod/

Facing north: the front is the north side and the lid hinges along the back.
"""
import math
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import plants
import png
from canvas import CLEAR, N, Tile, rgb

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "models", "record_player", "assets", "yourmod")
NS = plants.NS
LEATHER = ("#2a1a12", "#3f271a", "#563522", "#6d432b", "#835336", "#9a6644")  # dark to light
IRON = ("#3a3b3e", "#5b5d61", "#7c7e82", "#9b9da0", "#bfc0c2", "#dcddde")
VINYL = ("#0e0e10", "#17171a", "#202025", "#2d2d34", "#43434c")
FELT = ("#2c1a1d", "#3b2226", "#49292e")
CENTRE = 7.0  # the spindle, in x and z


def tile(name, colour):
    """A texture from a function (x, y) -> colour or None."""
    t = Tile("record_player:" + name)
    t.p = [colour(x, y) or CLEAR for y in range(N) for x in range(N)]
    return t


def record(x, y, cx=CENTRE, cz=CENTRE, radius=5.0):
    """A plain black record seen from above: a rim, a groove, a soft slant of light, a grey label
    and the spindle. Nothing outside the circle."""
    dx, dy = x + 0.5 - cx, y + 0.5 - cz
    far = math.hypot(dx, dy)
    if far > radius + 0.15:
        return None
    lit = dx + dy < 0  # the side toward the light
    if far < 0.8:
        return rgb(IRON[4 if lit else 2])  # the spindle
    if far < radius * 0.38:
        return rgb(VINYL[4 if lit else 3])  # the label, only a shade up: the disc is plain black
    sheen = 1 if abs(dx + dy) > far * 1.15 else 0  # two soft wedges, top left and bottom right
    if far > radius - 0.9:
        return rgb(VINYL[(3 if lit else 1) + 0])
    groove = 0 if abs(far - radius * 0.68) < 0.55 else 1
    return rgb(VINYL[groove + sheen])


def leather(name, base=3):
    """Soft brown hide: a mottle of short creases, a step either way."""
    def at(x, y):
        mark = (x // 2 * 7 + y * 5 + x // 5) % 13
        return rgb(LEATHER[base + (1 if mark in (0, 7) else -1 if mark == 3 else 0)])
    return tile(name, at)


def corners(t, x0, y0, x1, y1):
    """Iron caps over the four corners of the rectangle, each three pixels round the bend."""
    for cx, dx in ((x0, 1), (x1, -1)):
        for cy, dy in ((y0, 1), (y1, -1)):
            for px, py, level in ((cx, cy, 4), (cx + dx, cy, 3), (cx, cy + dy, 2)):
                t.set(px, py, rgb(IRON[level]))


def textures():
    # the case sides show rows 11 to 15 below and rows 8 to 10 on the shut lid: plain hide with a
    # lit edge and a dark foot. No stitching: at this size it shouts.
    side = leather("side")
    for x in range(N):
        side.set(x, 11, rgb(LEATHER[5]))
        side.set(x, 15, rgb(LEATHER[1]))
    # the front: a cloth-backed speaker grille and the caps on its corners
    front = leather("front")
    front.p = list(side.p)
    for x in range(3, 13):
        front.set(x, 12, rgb(LEATHER[1]))
        for y in (13, 14):
            front.set(x, y, rgb(FELT[0] if x % 2 else LEATHER[2]))
    corners(front, 1, 11, 14, 15)
    # the deck is the darker hide inside the case, with a lit rim
    deck = leather("deck", 2)
    for x in range(1, 15):
        deck.set(x, 2, rgb(LEATHER[4]))
        deck.set(x, 13, rgb(LEATHER[4]))
    # the lid's outside (x 1 to 15, z 2 to 14): a lit back edge, a shaded front and capped corners
    lid = leather("lid")
    for x in range(1, 15):
        lid.set(x, 2, rgb(LEATHER[5]))
        lid.set(x, 13, rgb(LEATHER[1]))
    corners(lid, 1, 2, 14, 13)
    # the lid's lining: dark felt, shaded toward the hinge
    lining = tile("lining", lambda x, y: rgb(FELT[2 if y < 5 else 0 if y > 12 else 1]))
    iron = tile("iron", lambda x, y: rgb(IRON[(4, 3, 2, 3)[x % 4] - (1 if (x + y * 3) % 7 == 0 else 0)]))
    return {"side": side, "front": front, "deck": deck, "lid": lid, "lining": lining, "iron": iron,
            "record": tile("record", record)}


def plain_record():
    """The record as an item."""
    t = Tile("record_player:plain_record")
    t.p = [CLEAR] * (N * N)
    for y in range(N):
        for x in range(N):
            if math.hypot(x + 0.5 - 8, y + 0.5 - 8) <= 6.6:
                t.set(x, y, record(x, y, 8, 8, 6.6))
    return t


# The player as an item: half open, seen from the front and a little above. Digits leather dark
# to light; a to e iron; k felt; v, w, x vinyl; '.' clear.
ICON = (
    "................",
    "..d5555555555d..",
    ".d333343333333d.",
    ".c222222222222c.",
    ".1111111111111c.",
    "..kkkkkkkkkkkb..",
    ".22222vvvv222b2.",
    ".222vvwwwwvvee2.",
    ".22vwwwddwwee22.",
    ".222vvwwwwvv222.",
    ".22222vvvv22222.",
    ".55555555555555.",
    ".d333333333333d.",
    ".23k2k2k2k2k232.",
    ".d222222222222d.",
    ".a111111111111a.",
)


def icon():
    colours = {str(i): c for i, c in enumerate(LEATHER)}
    colours.update(zip("abcde", IRON[1:]))
    colours.update({"k": FELT[0], "v": VINYL[1], "w": VINYL[3], "x": VINYL[4]})
    t = Tile("record_player:icon")
    t.p = [rgb(colours[c]) if c != "." else CLEAR for row in ICON for c in row]
    return t


def box(a, b, texture, faces=None, rotation=None):
    """A box; `faces` overrides the texture of some sides. Each face shows the part of its texture
    that sits where it does in the block."""
    (x0, y0, z0), (x1, y1, z1) = a, b
    uv = {"north": [16 - x1, 16 - y1, 16 - x0, 16 - y0], "south": [x0, 16 - y1, x1, 16 - y0],
          "west": [z0, 16 - y1, z1, 16 - y0], "east": [16 - z1, 16 - y1, 16 - z0, 16 - y0],
          "up": [x0, z0, x1, z1], "down": [x0, 16 - z1, x1, 16 - z0]}
    element = {"from": list(a), "to": list(b), "faces": {
        f: {"uv": [max(0, min(16, v)) for v in uv[f]], "texture": "#" + (faces or {}).get(f, texture)} for f in uv}}
    if rotation:
        element["rotation"] = rotation
    return element


def body():
    turned = {"origin": [13.25, 7, 10.25], "axis": "y", "angle": 22.5}
    disc = {"from": [2, 6, 2], "to": [12, 6, 12], "faces": {"up": {"uv": [2, 2, 12, 12], "texture": "#record"}}}
    return [
        box((1, 0, 2), (15, 5, 14), "side", {"north": "front", "up": "deck"}),
        box((4, 5, 4), (10, 5.75, 10), "iron"),  # the platter, under the record
        disc,
        # the arm on its pivot, the head at its end and the needle down on the record
        box((12.5, 5, 9.5), (14, 6.5, 11), "iron"),
        box((12.75, 6.5, 4.5), (13.75, 7.25, 10.25), "iron", rotation=turned),
        box((12.5, 6.25, 3.5), (14, 7.25, 4.5), "iron", rotation=turned),
        box((13, 6, 3.75), (13.5, 6.25, 4.25), "iron", rotation=turned),
        # two knobs on the front
        box((2, 2, 1), (3, 3, 2), "iron"),
        box((13, 2, 1), (14, 3, 2), "iron"),
    ]


def standing(elements):
    """What stands on the deck shows no underside: it would lie flat against the deck, and inside
    the shut lid the two would flicker."""
    for e in elements:
        if e["from"][1] == 5:
            e["faces"].pop("down", None)
    return elements


PROPPED = 45  # how far the lid stands open, in degrees


def lid(opened):
    """The shut lid, or the same lid tipped up on its back hinge and held by a little iron stay."""
    shut = box((1, 5, 2), (15, 8, 14), "side", {"up": "lid", "down": "lining"})
    if not opened:
        return [shut]
    shut["rotation"] = {"origin": [8, 5, 14], "axis": "x", "angle": PROPPED}
    # the stay stands halfway back, just tall enough to reach the lid's underside
    height = round(5 + 6 * math.tan(math.radians(PROPPED)), 2)
    return [shut, box((1.25, 5, 7.75), (1.75, min(height, 11), 8.25), "iron")]


def model(opened):
    elements = standing(body()) + lid(opened)
    used = sorted({f["texture"][1:] for e in elements for f in e["faces"].values()})
    names = {n: f"{NS}:block/record_player_{n}" for n in used}
    names["particle"] = f"{NS}:block/record_player_side"
    return {"parent": "block/block", "render_type": "minecraft:cutout", "textures": names, "elements": elements}


def main():
    for name, t in textures().items():
        path = os.path.join(OUT, "textures", "block", f"record_player_{name}.png")
        os.makedirs(os.path.dirname(path), exist_ok=True)
        png.write(path, N, N, t.p)
    os.makedirs(os.path.join(OUT, "textures", "item"), exist_ok=True)
    png.write(os.path.join(OUT, "textures", "item", "plain_record.png"), N, N, plain_record().p)
    png.write(os.path.join(OUT, "textures", "item", "record_player.png"), N, N, icon().p)
    for state, opened in (("open", True), ("closed", False)):
        plants.write_json(os.path.join(OUT, "models", "block", f"record_player_{state}.json"), model(opened))
    plants.write_json(os.path.join(OUT, "models", "item", "record_player.json"),
                      {"parent": "minecraft:item/generated", "textures": {"layer0": f"{NS}:item/record_player"}})
    plants.write_json(os.path.join(OUT, "models", "item", "plain_record.json"),
                      {"parent": "minecraft:item/generated", "textures": {"layer0": f"{NS}:item/plain_record"}})
    variants = {}
    for facing, turn in (("north", 0), ("east", 90), ("south", 180), ("west", 270)):
        for opened, state in (("true", "open"), ("false", "closed")):
            variants[f"facing={facing},open={opened}"] = {"model": f"{NS}:block/record_player_{state}",
                                                          **({"y": turn} if turn else {})}
    plants.write_json(os.path.join(OUT, "blockstates", "record_player.json"), {"variants": variants})


if __name__ == "__main__":
    main()
