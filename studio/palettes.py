"""The material palettes, for painters. See palettes/index.html for the swatches.

    import palettes
    palettes.colours("stone/netherrack")   # that material's colours, darkest first
    palettes.ramp("wood/oak", 7)           # exactly 7 steps, dark to light, to paint with
    palettes.find("amethyst")              # the names that match
    palettes.texture("block/lectern_top")  # any one texture's colours

Leaves and grass tops are grey in the game, which tints them; their palettes are grey too.
"""
import json
import os

import extract_palettes
from canvas import rgb

FOLDER = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "palettes")
_loaded = {}


def _load(name):
    if name not in _loaded:
        with open(os.path.join(FOLDER, name + ".json")) as f:
            _loaded[name] = json.load(f)
    return _loaded[name]


def _materials():
    """The game's materials and the custom ones."""
    if "all" not in _loaded:
        _loaded["all"] = extract_palettes.with_custom(_load("materials"), FOLDER)["materials"]
    return _loaded["all"]


def names():
    return [f"{c}/{m}" for c, group in _materials().items() for m in group]


def find(word):
    return [n for n in names() if word in n]


def _entry(name):
    category, _, material = name.partition("/")
    try:
        return _materials()[category][material]
    except KeyError:
        close = find(material or category)
        raise KeyError(f"no palette {name!r}" + (f"; did you mean {', '.join(close[:6])}?" if close else "")) from None


def colours(name):
    return [rgb(h) for h in _entry(name)["colours"]]


def texture(name):
    return [rgb(h) for h in _load("textures")["textures"][name]]


def ramp(name, steps):
    """`steps` of the material's own colours, dark to light, spaced by how much of the material
    each covers, so a colour it hardly uses doesn't take a whole step. A short palette repeats."""
    e = _entry(name)
    total = sum(e["shares"])
    out = []
    for k in range(steps):
        want = total * (k / max(1, steps - 1))
        seen = 0.0
        for colour, share in zip(e["colours"], e["shares"]):
            seen += share
            if seen >= want - 1e-9:
                break
        out.append(rgb(colour))
    # the ends are always the darkest and lightest
    out[0], out[-1] = rgb(e["colours"][0]), rgb(e["colours"][-1])
    return out
