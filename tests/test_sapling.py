import os
import sys
import unittest

sys.dont_write_bytecode = True
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "studio"))

import png
import sapling


class Sapling(unittest.TestCase):
    def test_each_option_is_a_full_grid_rooted_on_the_ground_and_saved(self):
        for name, rows in sapling.OPTIONS.items():
            self.assertEqual([len(row) for row in rows], [16] * 16, name)
            self.assertTrue(any(c in "1234" for c in rows[15]), name)
        for file, name in sapling.CHOSEN.items():
            _, _, pixels = png.read(os.path.join(sapling.OUT, file + ".png"))
            self.assertEqual(pixels, sapling.draw(name).p, name)


if __name__ == "__main__":
    unittest.main()
