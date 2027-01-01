import os
import sys
import unittest

sys.dont_write_bytecode = True
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "studio"))

import png
import red_cedar
import woods
from canvas import lum


class RedCedar(unittest.TestCase):
    def test_the_saved_textures_are_what_the_painter_makes(self):
        side, top, _, leaves = woods.tiles("red_cedar")
        for part, tile in (("log", side), ("log_top", top), ("leaves", leaves)):
            _, _, pixels = png.read(os.path.join(red_cedar.OUT, f"red_cedar_{part}.png"))
            self.assertEqual(pixels, tile.p, part)

    def test_the_bark_has_no_light_or_dark_band_to_show_where_blocks_meet(self):
        light = [lum(c) for c in woods.tiles("red_cedar")[0].p]
        rows = [sum(light[y * 16:y * 16 + 16]) / 16 for y in range(16)]
        quarters = [sum(light[y * 16 + x] for y in range(16) for x in range(k, k + 4)) / 64 for k in range(0, 16, 4)]
        self.assertLess(max(rows) - min(rows), 6)
        self.assertLess(max(quarters) - min(quarters), 6)


if __name__ == "__main__":
    unittest.main()
