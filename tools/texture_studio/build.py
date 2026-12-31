"""Paints every texture of both styles (Hearth into the game, Classic into its pack), and contact sheets to look at.

    python3 build.py [--preview DIR] [name ...]
"""
import json
import os
import sys

import preview
import png
from canvas import lum, mix

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
# Hearth is the game's own look, so it is painted into the game's texture folder. Classic is
# an optional resource pack. (name -> (folder under the repo, pack title, pack description))
PACKS = {
    "hearth": (("textures",), None, None),
    "classic": (("resourcepacks", "classic-look", "textures"), "Classic Look", "Quiet 16x16 textures in the genre's classic style."),
}
# Grey masks the biome colours; shown green in previews.
TINTED = {"grass_top", "grass_side", "grass_short", "grass_plain", "grass_medium", "grass_medium_top", "grass_large", "grass_large_top"}


# How much of each style's colour is pulled back towards grey. Fire keeps all of its colour.
MUTE = {"hearth": 0.24}
VIVID = {"flame", "torch", "campfire_sticks_lit", "campfire_logs_lit"}


def muted(tile, amount):
    tile.p = [(*mix(c, (round(lum(c)),) * 3 + (c[3],), amount)[:3], c[3]) for c in tile.p]
    return tile


def build(style, names=None, preview_dir=None):
    module = __import__(style)
    if os.path.exists(os.path.join(os.path.dirname(os.path.abspath(__file__)), style + "_items.py")):
        __import__(style + "_items")
    folder, title, blurb = PACKS[style]
    out = os.path.join(ROOT, *folder, "blocks")
    os.makedirs(out, exist_ok=True)
    if title:
        with open(os.path.join(ROOT, *folder[:-1], "pack.json"), "w") as f:
            json.dump({"name": title, "description": blurb}, f, indent=2)
            f.write("\n")
    shown = []
    for name, paint in module.T.items():
        if name.endswith("_unused"):
            continue
        tile = paint()
        if name not in VIVID:
            tile = muted(tile, MUTE.get(style, 0.0))
        png.write(os.path.join(out, name + ".png"), 16, 16, tile.p)
        if names is None or name in names:
            view = preview.tinted(tile, (112, 178, 74, 255)) if name in TINTED else tile
            clear = sum(1 for c in tile.p if c[3] == 0)
            shown.append((name, view, "flat" if clear > 20 and name not in ("leaves", "glass") else "block"))
    if preview_dir:
        blocks = [s for s in shown if s[2] == "block"]
        flats = [s for s in shown if s[2] == "flat"]
        for label, group in (("blocks", blocks), ("flat", flats)):
            size = 12 if label == "blocks" else 24
            for page in range(0, len(group), size):
                preview.sheet(group[page:page + size], os.path.join(preview_dir, f"{style}_{label}{page // size}.png"), columns=2 if label == "blocks" else 3)
    return len(module.T)


if __name__ == "__main__":
    args = sys.argv[1:]
    where = None
    if "--preview" in args:
        i = args.index("--preview")
        where = args[i + 1]
        del args[i:i + 2]
    for style in PACKS:
        if os.path.exists(os.path.join(os.path.dirname(os.path.abspath(__file__)), style + ".py")):
            print(style, build(style, set(args) or None, where))
