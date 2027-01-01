import os
import random
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "studio"))

import catalog
import png


class Catalog(unittest.TestCase):
    def test_every_shape_is_listed_once_and_the_page_stays_out_of_git(self):
        rng = random.Random(3)
        levels = [rng.randrange(4) for _ in range(256)]
        with tempfile.TemporaryDirectory() as root:
            os.makedirs(os.path.join(root, "block"))
            for name, tint in (("red_thing", (1, 0, 0)), ("blue_thing", (0, 0, 1))):
                png.write(os.path.join(root, "block", name + ".png"), 16, 16,
                          [(40 + v * 40 + tint[0] * 20, 40 + v * 40, 40 + v * 40 + tint[2] * 20, 255) for v in levels])
            png.write(os.path.join(root, "block", "plain.png"), 16, 16, [(90, 90, 90, 255)] * 256)
            found = catalog.entries(root)
            self.assertEqual(sorted(len(n) for n, _ in found), [1, 2])
            out, count = catalog.write(root, root=root)
            self.assertEqual((os.path.dirname(out), count), (os.path.join(root, "reference"), 2))
            with open(out) as f:
                self.assertIn("red thing", f.read())
        with open(os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), ".gitignore")) as f:
            self.assertIn("reference/", f.read().split())


if __name__ == "__main__":
    unittest.main()
