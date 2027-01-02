import os
import sys
import unittest

sys.dont_write_bytecode = True
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "studio"))

import corn
import png


class Corn(unittest.TestCase):
    def test_saved_textures_match_and_the_stalk_crosses_the_join(self):
        made = corn.textures()
        for name, tile in made.items():
            _, _, pixels = png.read(os.path.join(corn.OUT, "textures", name + ".png"))
            self.assertEqual(pixels, tile.p, name)
        for x in (7, 8):
            self.assertTrue(made["block/corn_top"].get(x, 15)[3] and made["block/corn_bottom"].get(x, 0)[3], x)


if __name__ == "__main__":
    unittest.main()
