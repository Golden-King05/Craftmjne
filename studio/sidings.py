"""The owner's mod sidings: lap siding in four paints and shake shingles in three woods.

    python3 studio/sidings.py        # textures/custom/siding/

Every wood in the palettes gets both kinds too.

Their layout is kept (four courses of four rows) and each keeps its own colour. One drawing per
kind, so every colour of a kind matches.
"""
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import palettes
import png
from canvas import N, Tile, lum, mix, rgb

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "textures", "custom", "siding")

# seven steps each, dark to light, built round the colour the owner's texture used
PAINTS = {
    "white": "b2b4b8 c3c5c8 dddee0 e6e7e8 ededed f3f3f2 fafaf8",
    "sandy": "ab9f7c bcb28d dbd2a9 e7dfb5 eee5bb f4ebc1 faf3cf",
    "grey": "505052 646466 7c7c7d 858586 8e8e8e 979796 a4a4a2",
    "garrison": "1e222a 282d33 353b42 3a4148 40474f 485158 545d65",
}
SHAKES = {
    "red_cedar": "39312b 483932 5c433c 705246 7f5d4d 876451 96725b",
    "garrison": "22262f 2a2e33 31373e 383f46 3e464d 454d55 4e575f",
    "spruce": "412d19 51371d 5f4426 6d4f2c 775934 815f35 8f6d3f",
}

# Lap siding. Each board: shaded under the one above, its face, its lit lower lip, then the
# shadow it throws. Grain runs in streaks, never single pixels.
LAP = (
    "2223322222233222",
    "4444443344444433",
    "5445555554445555",
    "1111111111111111",
    "2222222332222233",
    "3344444444334444",
    "5555444555555444",
    "1111111111111111",
    "2332222223322222",
    "4444433444444334",
    "5555554455445555",
    "1111111111111111",
    "2222233222222332",
    "4433444444433444",
    "4555555444555555",
    "1111111111111111",
)

# Shake shingles, course by course: where the first split is, then each shingle as
# (width with its split, tone, grain column, grain step, ends a row short). Approved by the owner.
COURSES = (
    (0, ((5, 4, 2, 1, False), (6, 3, 3, 1, False), (5, 4, 2, -1, True))),
    (3, ((6, 4, 4, -1, False), (5, 4, 2, 1, True), (5, 3, 2, 1, False))),
    (1, ((5, 3, 3, 1, True), (5, 4, 2, -1, False), (6, 4, 2, 1, False))),
    (4, ((5, 4, 2, 1, False), (6, 3, 3, 1, False), (5, 5, 3, -1, True))),
)


def lap():
    return [int(c) for row in LAP for c in row]


def shakes():
    out = [1] * (N * N)
    for course, (start, shingles) in enumerate(COURSES):
        top = course * 4
        x = start
        for width, tone, grain, step, short in shingles:
            for k in range(width):
                col = (x + k) % N
                if k == 0:  # the split between two shingles
                    cells = (0, 1, 1, 1)
                else:
                    # two grain lines down a shingle, one each way
                    g = step if k == grain else -step if k == (grain + 1) % (width - 1) + 1 else 0
                    face = max(3, min(5, tone + g))
                    if short:  # its butt is a row higher, with shadow under it
                        cells = (1, face - 1, face, 2)
                    else:
                        cells = (1 if k > 1 else 0, face - 1, face, min(6, face + 1))
                for row, level in enumerate(cells):
                    out[(top + row) * N + col] = level
            x += width
    return out


def paint(levels, ramp, name):
    colours = [rgb("#" + h) for h in ramp.split()]
    t = Tile(name)
    t.p = [colours[v] for v in levels]
    return t


def wood_ramp(wood):
    return ramp_from(palettes.colours("wood/" + wood))


def ramp_from(own):
    """Seven steps for any material: its own hues (`own`, dark to light), with the light and dark of the approved red
    cedar shingles. Pale woods take gentler steps, or their shadows turn to dirt."""
    model = [rgb("#" + h) for h in SHAKES["red_cedar"].split()]
    middle = lum(own[len(own) // 2])
    gentle = 1.0 if middle < 130 else 0.7
    steps = [(lum(c) / lum(model[4])) ** gentle for c in model]
    middle = min(middle, 245 / steps[-1])  # the lightest step must not clip to white
    out = []
    for k, step in enumerate(steps):
        at = k / 6 * (len(own) - 1)
        low = int(at)
        hue = mix(own[low], own[min(low + 1, len(own) - 1)], at - low)
        scale = middle * step / lum(hue)
        out.append("".join(f"{min(255, round(v * scale)):02x}" for v in hue[:3]))
    return " ".join(out)


def woods():
    return [name.split("/")[1] for name in palettes.find("wood/")]


KINDS = {"lap": (lap, PAINTS), "shakes": (shakes, SHAKES)}


def in_material(kind, own, material):
    """One siding (`kind` is "lap" or "shakes") in any material. A material with a hand-picked
    ramp, such as the owner's paints, keeps it; `own` colours make the ramp for the rest."""
    levels, picked = KINDS[kind]
    return paint(levels(), picked.get(material) or ramp_from(own), f"{material}_{kind}")


def all_sidings():
    """{file name: Tile}: the owner's paints and hand-picked shingles, then every other wood."""
    lap_ramps = dict(PAINTS, **{w: wood_ramp(w) for w in woods()})
    shake_ramps = dict({w: wood_ramp(w) for w in woods()}, **SHAKES)
    out = {f"{name}_siding": paint(lap(), ramp, name) for name, ramp in lap_ramps.items()}
    out.update({f"{name}_shake_siding": paint(shakes(), ramp, name) for name, ramp in shake_ramps.items()})
    return out


def main(out=OUT):
    os.makedirs(out, exist_ok=True)
    for name, tile in all_sidings().items():
        png.write(os.path.join(out, name + ".png"), N, N, tile.p)
        print(os.path.join(out, name + ".png"))


if __name__ == "__main__":
    main()
