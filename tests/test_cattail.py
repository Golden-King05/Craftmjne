import os
import sys
import unittest

sys.dont_write_bytecode = True
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "studio"))

import cattail
import png


class Cattail(unittest.TestCase):
    def test_saved_textures_match_and_the_stems_cross_the_join(self):
        made = cattail.textures()
        for name, tile in made.items():
            _, _, pixels = png.read(os.path.join(cattail.OUT, "textures", name + ".png"))
            self.assertEqual(pixels, tile.p, name)
        top, bottom = made["block/cattail_top"], made["block/cattail_bottom"]
        stems = [x for x, *_ in cattail.HEADS]
        for x in stems:
            self.assertTrue(top.get(x, 15)[3] and bottom.get(x, 0)[3], x)


if __name__ == "__main__":
    unittest.main()
