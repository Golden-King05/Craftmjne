"""The owner's mod marble. The palette is stone/marble.

    python3 studio/marble.py      # textures/custom/marble/

The cobblestone takes the approved Classic cobblestone's stones (classic.COBBLE) in the marble's
own six cobble colours.
"""
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import classic_more
import png
from canvas import N, Tile
from classic import COBBLE

OUT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "textures", "custom", "marble")
TONES = ("#999ca3", "#adafb3", "#c8cacc", "#d9dcde", "#e8eaed", "#f5f6fa")

def cobblestone():
    t = Tile("marble:cobblestone")
    return classic_more.placed(t, COBBLE, *TONES)


def main():
    os.makedirs(OUT, exist_ok=True)
    png.write(os.path.join(OUT, "marble_cobblestone.png"), N, N, cobblestone().p)


if __name__ == "__main__":
    main()
