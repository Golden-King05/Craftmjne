import os
import sys
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "studio"))

import check
import shapes
import stonework


class Stonework(unittest.TestCase):
    def test_the_three_share_one_plan_and_have_no_stray_pixels(self):
        tiles = {s: stonework.brick(s) for s in stonework.STONES}
        for name, t in tiles.items():
            self.assertEqual(check.check(t.p), [], name)
        plan = shapes.shape_of(tiles["diorite"].p)
        for name, t in tiles.items():
            self.assertGreater(shapes.alike(plan, shapes.shape_of(t.p)), 0.7, name)


if __name__ == "__main__":
    unittest.main()
