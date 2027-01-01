"""Saved designs that can be made in any material.

    python3 studio/presets.py cabinet stone/breccia [--hardware gold] [--as breccia]

shake_siding and siding are drawn by sidings.py, and also take a paint: `presets.py siding white`.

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
import preview
import sidings
from canvas import N, Tile, lum, mix, rgb

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DEPTH = 1.3  # a little more contrast than the drawing, as recolours read softer
RICH = 1.15  # and a little more colour
BRIGHTEST = 82  # the least a dark material's lightest shade is raised to, so its lines show
RICHER = {"cherry": 1.5}  # pale pinks turn dusty when deepened, so they get more colour back
NETHER = ("crimson", "warped")  # their hardware is gold


def load(name, root=ROOT):
    path = os.path.join(root, "presets", name, "preset.json")
    if not os.path.exists(path):
        have = sorted(os.listdir(os.path.join(root, "presets")))
        raise SystemExit(f"no preset {name!r}; there are: {', '.join(have)}")
    with open(path) as f:
        preset = json.load(f)
    preset.setdefault("faces", {})  # a preset with a painter has no drawing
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


def render(preset, own, hardware=None, rich=RICH, material=None):
    """{face: Tile} in the material `own`. `hardware` names one of the preset's finishes."""
    if "painter" in preset:  # drawn by sidings.py rather than recoloured from a picture
        return {"side": sidings.in_material(preset["painter"], own, material)}
    was = preset["hardware"][preset["drawn_in"]]
    now = preset["hardware"][hardware or preset["drawn_in"]]
    drawn = preset.get("drawn", 145)  # the brightness of the drawing's lightest material shade
    out = {}
    for face, pixels in preset["pixels"].items():
        t = Tile(f"preset:{preset['name']}:{face}")
        t.p = [now[was.index(c)] if c in was else shade(c, own, drawn, rich) if c[3] else c for c in pixels]
        out[face] = t
    return out


def every_wood(preset):
    """{wood: {face: Tile}} for all the plank palettes, gold hardware on the Nether ones."""
    out = {}
    for name in palettes.find("wood/"):
        wood = name.split("/")[1]
        finish = "gold" if wood in NETHER and "gold" in preset["hardware"] else None
        out[wood] = render(preset, palettes.colours(name), finish, RICHER.get(wood, RICH), wood)
    return out


def save(preset, material, faces, root=ROOT):
    folder = os.path.join(root, "textures", "custom", preset["name"])
    os.makedirs(folder, exist_ok=True)
    made = []
    for face, tile in faces.items():
        end = "" if len(faces) == 1 else "_" + face
        made.append(os.path.join(folder, f"{material}_{preset['name']}{end}.png"))
        if made[-1] in [os.path.join(root, f) for f in preset["faces"].values()]:
            raise SystemExit("that would overwrite the preset's own drawing: pick another name with --as")
        png.write(made[-1], N, N, tile.p)
    return made


def sheet(preset, woods, root=ROOT):
    """All the woods side by side, numbered, each flat and as a block."""
    import shapes
    cw, ch = 16 * 7 + 10 + 64 + 24, 16 * 7 + 30
    s = preview.Sheet(4 * cw + 10, ((len(woods) + 3) // 4) * ch + 10)
    for k, faces in enumerate(woods.values()):
        x, y = 14 + (k % 4) * cw, 10 + (k // 4) * ch
        shapes.number(s, k + 1, x, y)
        tile = next(iter(faces.values()))
        s.blit(tile, x, y + 18, 7)
        s.cube(tile, tile, x + 122, y + 40)
    os.makedirs(os.path.join(root, "docs"), exist_ok=True)
    out = os.path.join(root, "docs", preset["name"] + ".png")
    s.save(out)
    return out


def main(argv=None, root=ROOT):
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("preset")
    p.add_argument("palette", help="such as wood/spruce or stone/breccia, or all for every wood")
    p.add_argument("--hardware", help="a finish the preset has, such as gold")
    p.add_argument("--as", dest="name", help="what to call the material in the file names")
    a = p.parse_args(argv)
    preset = load(a.preset, root)
    if a.hardware and a.hardware not in preset["hardware"]:
        raise SystemExit(f"no hardware {a.hardware!r}; there is: {', '.join(preset['hardware'])}")
    if a.palette == "all":
        woods = every_wood(preset)
        made = [path for wood, faces in woods.items() for path in save(preset, wood, faces, root)]
        made.append(sheet(preset, woods, root))
    else:
        name = a.name or a.palette.split("/")[-1]
        # the owner's paints (white, sandy...) have a ramp of their own and no palette
        painted = "painter" in preset and a.palette in sidings.KINDS[preset["painter"]][1]
        own = None if painted else palettes.colours(a.palette)
        faces = render(preset, own, a.hardware, RICHER.get(name, RICH), a.palette.split("/")[-1])
        made = save(preset, name, faces, root)
    print("\n".join(made))
    return made


if __name__ == "__main__":
    main()
