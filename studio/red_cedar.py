"""The owner's red cedar: log and leaves, on the same templates as the other Classic woods.
The planks are the owner's own, so none are made here.

    python3 studio/red_cedar.py      # textures/custom/red_cedar/
"""
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import png
import woods
from canvas import N

OUT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "textures", "custom", "red_cedar")


def main():
    side, top, _, leaves = woods.tiles("red_cedar")
    os.makedirs(OUT, exist_ok=True)
    for part, tile in (("log", side), ("log_top", top), ("leaves", leaves)):
        png.write(os.path.join(OUT, f"red_cedar_{part}.png"), N, N, tile.p)


if __name__ == "__main__":
    main()
