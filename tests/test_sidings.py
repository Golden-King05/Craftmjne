import os
import sys
import unittest

sys.dont_write_bytecode = True
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "studio"))

import png
import sidings


class Sidings(unittest.TestCase):
    def test_every_colour_of_a_kind_shares_one_drawing(self):
        for names, levels in ((sidings.PAINTS, sidings.lap()), (sidings.SHAKES, sidings.shakes())):
            self.assertEqual(len(levels), 256)
            self.assertTrue(all(0 <= v < 7 for v in levels))
            self.assertTrue(all(len(ramp.split()) == 7 for ramp in names.values()))

    def test_every_wood_has_both_kinds(self):
        made = sidings.all_sidings()
        for wood in sidings.woods():
            self.assertIn(wood + "_siding", made)
            self.assertIn(wood + "_shake_siding", made)

    def test_the_saved_textures_are_what_the_painter_makes(self):
        for name, tile in sidings.all_sidings().items():
            _, _, pixels = png.read(os.path.join(sidings.OUT, name + ".png"))
            self.assertEqual(pixels, tile.p, name)


if __name__ == "__main__":
    unittest.main()
