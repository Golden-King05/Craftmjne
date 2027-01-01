"""Saved designs that can be made in any material.

    python3 studio/presets.py cabinet stone/breccia [--hardware gold] [--as breccia]

A preset is presets/<name>/preset.json: its drawing (one picture a face) and which of its colours
are hardware (handles, hinges) rather than material. Any palette works: wood/, stone/, a custom
one. The drawing's light and dark are kept, and each shade takes the material's hue.
"""
import argparse
import json
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import palettes
import png
from canvas import N, Tile, lum, mix, rgb

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEPTH = 1.3  # a little more contrast than the drawing, as recolours read softer
RICH = 1.15  # and a little more colour
BRIGHTEST = 82  # the least a dark material's lightest shade is raised to, so its lines show


def load(name, root=ROOT):
    path = os.path.join(root, "presets", name, "preset.json")
    if not os.path.exists(path):
        have = sorted(os.listdir(os.path.join(root, "presets")))
        raise SystemExit(f"no preset {name!r}; there are: {', '.join(have)}")
    with open(path) as f:
        preset = json.load(f)
    preset["pixels"] = {face: png.read(os.path.join(root, file))[2] for face, file in preset["faces"].items()}
    preset["hardware"] = {k: [rgb(h) for h in v] for k, v in preset["hardware"].items()}
    return preset


def shade(colour, own, drawn, rich=RICH):
    """`colour` of the drawing, whose lightest material shade is `drawn` bright, in the material
    whose colours are `own` (dark to light)."""
    darkest = drawn * 64 / 145  # shades below this all take the material's darkest hue
    step = min(1.0, max(0.0, (lum(colour) - darkest) / (drawn - darkest)))
    at = step * (len(own) - 1)
    low = int(at)
    hue = mix(own[low], own[min(low + 1, len(own) - 1)], at - low)
    wanted = max(BRIGHTEST, lum(own[-1])) * (lum(colour) / drawn) ** DEPTH
    level = lum(hue)
    out = [(level + (v - level) * rich) * wanted / level for v in hue[:3]]
    return tuple(max(0, min(255, round(v))) for v in out) + (colour[3],)


def render(preset, own, hardware=None, rich=RICH, drawn=145):
    """{face: Tile} in the material `own`. `hardware` names one of the preset's finishes."""
    was = preset["hardware"][preset["drawn_in"]]
    now = preset["hardware"][hardware or preset["drawn_in"]]
    out = {}
    for face, pixels in preset["pixels"].items():
        t = Tile(f"preset:{preset['name']}:{face}")
        t.p = [now[was.index(c)] if c in was else shade(c, own, drawn, rich) if c[3] else c for c in pixels]
        out[face] = t
    return out


def main(argv=None, root=ROOT):
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("preset")
    p.add_argument("palette", help="such as wood/spruce or stone/breccia")
    p.add_argument("--hardware", help="a finish the preset has, such as gold")
    p.add_argument("--as", dest="name", help="what to call the material in the file names")
    a = p.parse_args(argv)
    preset = load(a.preset, root)
    if a.hardware and a.hardware not in preset["hardware"]:
        raise SystemExit(f"no hardware {a.hardware!r}; there is: {', '.join(preset['hardware'])}")
    name = a.name or a.palette.split("/")[-1]
    folder = os.path.join(root, "textures", "custom", preset["name"])
    os.makedirs(folder, exist_ok=True)
    made = []
    for face, tile in render(preset, palettes.colours(a.palette), a.hardware).items():
        made.append(os.path.join(folder, f"{name}_{preset['name']}_{face}.png"))
        if os.path.exists(made[-1]) and made[-1] == os.path.join(root, preset["faces"][face]):
            raise SystemExit("that would overwrite the preset's own drawing: pick another name with --as")
        png.write(made[-1], N, N, tile.p)
    print("\n".join(made))
    return made


if __name__ == "__main__":
    main()
