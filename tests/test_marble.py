import os
import sys
import unittest

sys.dont_write_bytecode = True
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "studio"))

import marble
import png


class Marble(unittest.TestCase):
    def test_the_cobblestone_is_saved_at_block_size(self):
        w, h, pixels = png.read(os.path.join(marble.OUT, "marble_cobblestone.png"))
        self.assertEqual((w, h), (16, 16))
        self.assertEqual(pixels, marble.cobblestone().p)


if __name__ == "__main__":
    unittest.main()
