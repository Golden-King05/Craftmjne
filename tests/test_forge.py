import os
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "studio"))

import forge
import png

OPTIONS = '''import classic as style
OPTIONS = [("stone", style.T["stone"])]
'''


class Forge(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = self.tmp.name
        self.path = forge.new("rock", options=1, root=self.root)
        with open(os.path.join(self.path, "options.py"), "w") as f:
            f.write(OPTIONS)

    def tearDown(self):
        self.tmp.cleanup()

    def reference(self, pixels, size=16):
        png.write(os.path.join(self.path, "reference.png"), size, size, pixels)

    def test_a_sheet_and_a_pick_write_images(self):
        out, titles = forge.sheet("rock", self.root)
        self.assertEqual(titles, ["stone"])
        self.assertTrue(os.path.getsize(out) > 100)
        made = forge.pick("rock", 1, "grey_rock", self.root)
        self.assertEqual(png.read(made)[:2], (16, 16))

    def test_a_copy_of_the_reference_is_refused_even_mirrored_and_enlarged(self):
        import classic
        stone = classic.T["stone"]().p
        mirrored = [stone[y * 16 + 15 - x] for y in range(16) for x in range(16)]
        big = [mirrored[(y // 2) * 16 + x // 2] for y in range(32) for x in range(32)]
        self.reference(big, 32)
        with self.assertRaises(SystemExit):
            forge.sheet("rock", self.root)
        with self.assertRaises(SystemExit):
            forge.pick("rock", 1, root=self.root)

    def test_a_reference_in_another_picture_is_fine(self):
        import classic
        self.reference(classic.T["planks"]().p)
        forge.pick("rock", 1, root=self.root)

    def test_only_one_option_or_five(self):
        with open(os.path.join(self.path, "options.py"), "w") as f:
            f.write(OPTIONS + "OPTIONS = OPTIONS * 2\n")
        with self.assertRaises(SystemExit):
            forge.sheet("rock", self.root)


if __name__ == "__main__":
    unittest.main()
