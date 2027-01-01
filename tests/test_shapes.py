import os
import random
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "studio"))

import png
import shapes

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def tile(levels, ramp):
    return [ramp[v] for v in levels]


BROWN = [(60, 40, 20, 255), (110, 80, 40, 255), (160, 120, 70, 255), (200, 160, 100, 255)]
BLUE = [(10, 20, 60, 255), (30, 60, 120, 255), (60, 110, 170, 255), (140, 190, 230, 255)]


class Shapes(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = self.tmp.name
        for folder in ("block", "item"):
            os.makedirs(os.path.join(self.root, folder))
        rng = random.Random(1)
        self.a = [rng.randrange(4) for _ in range(256)]
        self.b = [rng.randrange(4) for _ in range(256)]

    def tearDown(self):
        self.tmp.cleanup()

    def put(self, name, pixels):
        png.write(os.path.join(self.root, name + ".png"), 16, 16, pixels)

    def test_a_recolour_is_the_same_shape_and_another_pattern_is_not(self):
        self.put("block/brown", tile(self.a, BROWN))
        self.put("block/blue", tile(self.a, BLUE))
        self.put("block/other", tile(self.b, BROWN))
        groups = shapes.families(shapes.load(self.root)[0])
        self.assertEqual([sorted(g) for g in groups], [["block/blue", "block/brown"]])

    def test_a_different_outline_is_a_different_shape(self):
        whole = tile(self.a, BROWN)
        cut = [(0, 0, 0, 0) if i % 16 < 6 else c for i, c in enumerate(whole)]
        self.put("item/whole", whole)
        self.put("item/cut", cut)
        self.assertEqual(shapes.families(shapes.load(self.root)[0]), [])

    def test_dial_frames_and_flat_tiles_are_left_out(self):
        self.put("item/clock_07", tile(self.a, BROWN))
        self.put("item/flat", [BROWN[1]] * 256)
        self.put("item/clock", tile(self.a, BROWN))
        self.assertEqual(list(shapes.load(self.root)[0]), ["item/clock"])

    def test_the_grey_pictures_go_where_git_never_looks(self):
        self.put("block/brown", tile(self.a, BROWN))
        self.put("block/blue", tile(self.a, BLUE))
        out = tempfile.TemporaryDirectory()
        _, pages, _ = shapes.write(self.root, "test", root=out.name)
        self.assertEqual([os.path.dirname(p) for p in pages], [os.path.join(out.name, "reference")])
        with open(os.path.join(ROOT, ".gitignore")) as f:
            self.assertIn("reference/", f.read().split())
        out.cleanup()


if __name__ == "__main__":
    unittest.main()
