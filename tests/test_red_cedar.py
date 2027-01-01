import os
import sys
import unittest

sys.dont_write_bytecode = True
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "studio"))

import png
import red_cedar
import woods


class RedCedar(unittest.TestCase):
    def test_the_saved_textures_are_what_the_painter_makes(self):
        side, top, _, leaves = woods.tiles("red_cedar")
        for part, tile in (("log", side), ("log_top", top), ("leaves", leaves)):
            _, _, pixels = png.read(os.path.join(red_cedar.OUT, f"red_cedar_{part}.png"))
            self.assertEqual(pixels, tile.p, part)


if __name__ == "__main__":
    unittest.main()
