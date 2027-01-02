"""A one block record player, open and shut, with a plain black record.

    python3 studio/record_player.py      # models/record_player/assets/yourmod/

Facing north: the front is the north side and the lid hinges along the back.
"""
import math
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import discs
import plants
import png
import true_discs
from canvas import CLEAR, N, Tile, rgb

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "models", "record_player", "assets", "yourmod")
NS = plants.NS
LEATHER = ("#2a1a12", "#3f271a", "#563522", "#6d432b", "#835336", "#9a6644")  # dark to light
IRON = ("#3a3b3e", "#5b5d61", "#7c7e82", "#9b9da0", "#bfc0c2", "#dcddde")
VINYL = ("#0e0e10", "#17171a", "#202025", "#2d2d34", "#43434c")
FELT = ("#2c1a1d", "#3b2226", "#49292e")
CENTRE = 6.5  # the spindle's pixel in the record textures
RECORD = [1, 1, 12, 12]  # the part of a record texture that is the record


def tile(name, colour):
    """A texture from a function (x, y) -> colour or None."""
    t = Tile("record_player:" + name)
    t.p = [colour(x, y) or CLEAR for y in range(N) for x in range(N)]
    return t


def record(x, y, cx=CENTRE, cz=CENTRE, radius=5.5):
    """A plain black record seen from above: a rim, a groove, a soft slant of light, a grey label
    and the spindle. Nothing outside the circle."""
    dx, dy = x + 0.5 - cx, y + 0.5 - cz
    far = math.hypot(dx, dy)
    if far > radius + 0.1:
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


def shaded(name, base=3):
    """Leather with the light across it: brighter toward the back left, falling off to the front
    right, the creases still showing."""
    t = leather(name, base)
    tones = [rgb(h) for h in LEATHER]
    for y in range(N):
        for x in range(N):
            d = x + y
            step = 1 if d < 10 else -1 if d > 20 else 0
            t.set(x, y, tones[max(0, min(5, tones.index(t.get(x, y)) + step))])
    return t


def strap(t, x, y0, y1):
    """A leather strap two wide, raised: lit edge, dark edge and the shadow it throws."""
    for y in range(y0, y1 + 1):
        t.set(x, y, rgb(LEATHER[4]))
        t.set(x + 1, y, rgb(LEATHER[2]))
        t.set(x + 2, y, rgb(LEATHER[1]))


def textures():
    # the case sides show rows 11 to 15 below and rows 8 to 10 on the shut lid: plain hide with a
    # lit edge and a dark foot. No stitching: at this size it shouts.
    side = leather("side")
    tones = [rgb(h) for h in LEATHER]
    for y0, step in ((8, 1), (10, -1), (12, 1), (14, -1)):  # each half rounds from light to dark
        for x in range(N):
            side.set(x, y0, tones[max(0, min(5, tones.index(side.get(x, y0)) + step))])
    for x in (1, 14):  # and the upright edges turn away
        for y in range(8, 16):
            side.set(x, y, tones[max(0, tones.index(side.get(x, y)) - 1)])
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
    # the deck is the darker hide inside the case: a lit rim, the record's shadow round the
    # platter, and shade along the back where the lid stands over it
    deck = shaded("deck", 2)
    for y in range(N):
        for x in range(N):
            far = math.hypot(x + 0.5 - CENTRE, y + 0.5 - CENTRE)
            if far < 5.9:
                deck.set(x, y, rgb(LEATHER[1 if x + y > 11 else 2]))
    for x in range(1, 15):
        deck.set(x, 2, rgb(LEATHER[4]))
        deck.set(x, 12, rgb(LEATHER[1]))
        deck.set(x, 13, rgb(LEATHER[4]))
    for x in (13,):  # two screws
        for y in (6, 7):
            deck.set(x, y, rgb(IRON[3 if y == 6 else 1]))
    # the lid's outside (x 1 to 15, z 2 to 14): two straps over it, a lit back edge, a shaded
    # front and capped corners
    lid = shaded("lid")
    for x in range(1, 15):
        lid.set(x, 2, rgb(LEATHER[5]))
        lid.set(x, 13, rgb(LEATHER[1]))
    for x in (3, 10):
        strap(lid, x, 2, 13)
        for y, level in ((11, 4), (12, 2)):  # the iron keeper near the front end
            lid.set(x, y, rgb(IRON[level]))
            lid.set(x + 1, y, rgb(IRON[level - 1]))
    corners(lid, 1, 2, 14, 13)
    # the lid's front edge (rows 8 to 10 when shut): the straps come down it, a clasp between
    lid_front = leather("lid_front")
    lid_front.p = list(side.p)
    for x in (3, 11):
        for y in (8, 9, 10):
            lid_front.set(x, y, rgb(LEATHER[4]))
            lid_front.set(x + 1, y, rgb(LEATHER[2]))
    for x, y, level in ((7, 9, 4), (8, 9, 3), (7, 10, 3), (8, 10, 2)):
        lid_front.set(x, y, rgb(IRON[level]))
    for x, level in ((7, 4), (8, 2)):  # the catch it drops onto
        front.set(x, 11, rgb(IRON[level]))
    # the lid's lining: dark felt shaded toward the hinge, with a pocket across it
    lining = tile("lining", lambda x, y: rgb(FELT[2 if y < 5 else 0 if y > 12 else 1]))
    for x in range(2, 14):
        lining.set(x, 7, rgb(LEATHER[3]))
        lining.set(x, 8, rgb(LEATHER[1]))
        lining.set(x, 9, rgb(FELT[0]))
    iron = tile("iron", lambda x, y: rgb(IRON[(4, 3, 2, 3)[x % 4] - (1 if (x + y * 3) % 7 == 0 else 0)]))
    return {"lid_front": lid_front, "side": side, "front": front, "deck": deck, "lid": lid, "lining": lining, "iron": iron,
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
    "..d5525555254d..",
    ".d554254443243d.",
    ".c443143333132c.",
    ".1111111ee11110.",
    "..kkkkkkkkkkkb..",
    ".33222vvvv111b1.",
    ".332vvwwwwvvee1.",
    ".32vwxwddwwee11.",
    ".222vvwwxxvv111.",
    ".21111vvvv11111.",
    ".5555555ee54443.",
    ".d4433344333322.",
    ".34k3k3k2k2k221.",
    ".23k2k2k1k1k211.",
    ".a111111111000a.",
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
    disc = {"from": [1.5, 6, 2], "to": [12.5, 6, 13], "faces": {"up": {"uv": list(RECORD), "texture": "#record"}}}
    return [
        box((1, 0, 2), (15, 5, 14), "side", {"north": "front", "up": "deck"}),
        box((4, 5, 4), (10, 5.75, 10), "iron"),  # the platter, under the record
        disc,
        # the arm on its pivot, the head at its end and the needle down on the record
        box((12.5, 5, 9.5), (14, 6.5, 11), "iron"),
        box((12.75, 6.5, 4.5), (13.75, 7.25, 10.25), "iron", rotation=turned),
        box((12.5, 6.25, 3.5), (14, 7.25, 4.5), "iron", rotation=turned),
        box((13, 6, 3.75), (13.5, 6.25, 4.25), "iron", rotation=turned),
        # a speed dial on the deck
        box((12.75, 5, 3), (14.25, 5.5, 4.5), "iron"),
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
    shut = box((1, 5, 2), (15, 8, 14), "side", {"up": "lid", "down": "lining", "north": "lid_front"})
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


def with_disc(disc):
    """The open player showing that disc: the same model, one texture changed."""
    return {"parent": f"{NS}:block/record_player_open", "textures": {"record": f"{NS}:block/record_player_record_{disc}"}}


def blockstate():
    """Facing, shut or open, and when open which record is on: "none" is the plain one."""
    variants = {}
    for facing, turn in (("north", 0), ("east", 90), ("south", 180), ("west", 270)):
        turned = {"y": turn} if turn else {}
        variants[f"facing={facing},open=false"] = {"model": f"{NS}:block/record_player_closed", **turned}
        for disc in ("none", *discs.DISCS):
            model_name = "record_player_open" if disc == "none" else f"record_player_open_{disc}"
            variants[f"facing={facing},open=true,record={disc}"] = {"model": f"{NS}:block/{model_name}", **turned}
    return {"variants": variants}


def main():
    for disc in discs.DISCS:
        path = os.path.join(OUT, "textures", "block", f"record_player_record_{disc}.png")
        os.makedirs(os.path.dirname(path), exist_ok=True)
        png.write(path, N, N, true_discs.draw(disc).p)
        plants.write_json(os.path.join(OUT, "models", "block", f"record_player_open_{disc}.json"), with_disc(disc))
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
    plants.write_json(os.path.join(OUT, "blockstates", "record_player.json"), blockstate())


if __name__ == "__main__":
    main()
