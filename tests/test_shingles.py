import os
import sys
import unittest

sys.dont_write_bytecode = True
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "studio"))

import png
import shingles

DYES = "white light_gray gray black brown red orange yellow lime green cyan light_blue blue purple magenta pink".split()


class Shingles(unittest.TestCase):
    def test_every_dye_and_natural_has_both_kinds_saved(self):
        made = shingles.all_shingles()
        self.assertEqual(set(shingles.COLOURS), set(DYES) | {"natural"})
        self.assertEqual(len(made), 34)
        for name, tile in made.items():
            _, _, pixels = png.read(os.path.join(shingles.OUT, name + ".png"))
            self.assertEqual(pixels, tile.p, name)


if __name__ == "__main__":
    unittest.main()
