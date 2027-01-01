"""The red cedar sapling, drawn by hand: a young conifer with its flat sprays drooping and the
reddish stem showing.

    python3 studio/sapling.py      # textures/custom/red_cedar/: the two the owner chose
"""
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import png
from canvas import CLEAR, N, Tile, rgb

OUT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "textures", "custom", "red_cedar")

# a to f: the leaves' greens, dark to light. 1 to 4: the bark, dark to lit.
COLOURS = {"a": "#1d3020", "b": "#294129", "c": "#365431", "d": "#47693a", "e": "#5c8046", "f": "#769c53",
           "1": "#2a1f1b", "2": "#4a362e", "3": "#6d5246", "4": "#8a6553"}

OPTIONS = {
    # a cone of drooping sprays with a nodding tip
    "drooping": (
        "................",
        ".........e......",
        ".......fde......",
        ".......ec.......",
        "......ed3c......",
        ".....fd.3dc.....",
        ".....d.dc3.b....",
        "......ec3cb.....",
        "....fedc3dcdc...",
        "...ed.dcbc.cbb..",
        "...c..cb3ab..a..",
        "....fed.3.edc...",
        "..fed.dc3cb.cb..",
        "..db..cb3ab..ba.",
        "..b....432....a.",
        "......4332......",
    ),
    # slim and upright, as cedars grow in a stand
    "slim": (
        ".......e........",
        ".......fd.......",
        "......edc.......",
        "......d3cb......",
        ".....fc3dc......",
        ".....ec2.eb.....",
        "....ed.3dc......",
        "....c.dc3cb.....",
        ".....ec3b.dc....",
        "....fd.3ec.b....",
        "....dcbc3dc.....",
        ".....b.33.eb....",
        "....edc32dcb....",
        "....cb.432.a....",
        ".......432......",
        "......43322.....",
    ),
    # young and open: separate fans, the stem seen between them
    "fans": (
        "................",
        ".......fe.......",
        "......edcd......",
        ".......3b.......",
        "....fe.3........",
        "...edcd3..ef....",
        "...c.bc3.edcd...",
        ".......33cb.c...",
        "..fe...3........",
        ".edcde.3...fe...",
        ".cb.dcc3..edcd..",
        ".b...bb33ccb.c..",
        ".......43.b...b.",
        ".......43.......",
        "......4332......",
        ".....433.22.....",
    ),
    # full and bushy, in three skirts
    "bushy": (
        "................",
        ".......ef.......",
        "......fedc......",
        ".....edcdcb.....",
        "......cb3a......",
        ".....fed3ec.....",
        "....edcdcdcb....",
        "...ec.cb3bc.b...",
        "....fedc3dec....",
        "...fdcedcdcdc...",
        "..edcdcbcdcbcb..",
        "..c.b.ab3ab.a.a.",
        "....edc.3.dcb...",
        "...cb.a432a.ba..",
        "......4332......",
        ".....433222.....",
    ),
}


# the owner's picks, by file name; slim and fans are fine but not wanted
CHOSEN = {"red_cedar_sapling": "drooping", "red_cedar_sapling_bushy": "bushy"}


def draw(name):
    t = Tile(f"sapling:{name}")
    t.p = [rgb(COLOURS[c]) if c != "." else CLEAR for row in OPTIONS[name] for c in row]
    return t


def main():
    os.makedirs(OUT, exist_ok=True)
    for file, name in CHOSEN.items():
        png.write(os.path.join(OUT, file + ".png"), N, N, draw(name).p)


if __name__ == "__main__":
    main()
