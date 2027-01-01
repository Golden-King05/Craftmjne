import os
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "studio"))

import check
import compare
import png
import scene

MID, DARK = (140, 110, 70, 255), (60, 45, 30, 255)


def flat():
    return [MID] * 256


def warns(pixels, words):
    return any(words in w for w in check.check(pixels))


class Checks(unittest.TestCase):
    def test_a_flat_tile_passes(self):
        self.assertEqual(check.check(flat()), [])

    def test_a_lone_dark_dot_is_flagged_but_one_on_a_rim_is_not(self):
        p = flat()
        p[5 * 16 + 5] = DARK
        self.assertTrue(warns(p, "lone"))
        # a rim that is busy anyway (a frame, a bark edge) may have such accents
        p = flat()
        for x in range(0, 16, 2):
            p[x] = (175, 145, 105, 255)
        p[5] = DARK
        self.assertFalse(warns(p, "lone"))

    def test_one_pale_pixel_on_an_even_top_edge_is_flagged(self):
        p = flat()
        for x in range(16):
            p[x] = (180, 150, 110, 255)
        self.assertFalse(warns(p, "lone"))
        p[7] = (230, 210, 170, 255)
        self.assertTrue(warns(p, "lone"))

    def test_a_big_hole_is_flagged_and_small_ones_are_not(self):
        p = flat()
        for i in range(16, 256, 7):
            p[i] = (0, 0, 0, 0)
        self.assertFalse(warns(p, "hole"))
        for x in range(9):
            p[8 * 16 + x] = (0, 0, 0, 0)
        self.assertTrue(warns(p, "hole"))

    def test_one_bright_patch_is_flagged(self):
        p = flat()
        for y in range(5, 10):
            for x in range(5, 10):
                p[y * 16 + x] = (240, 220, 180, 255)
        self.assertTrue(warns(p, "patch"))

    def test_slanting_stripes_lean_and_upright_ones_do_not(self):
        slant = [DARK if (x * 2 + y) % 8 < 3 else MID for y in range(16) for x in range(16)]
        upright = [DARK if x % 4 == 0 else MID for y in range(16) for x in range(16)]
        self.assertTrue(warns(slant, "leans"))
        self.assertFalse(warns(upright, "leans"))


class Previews(unittest.TestCase):
    def test_a_comparison_goes_in_the_folder_that_is_never_committed(self):
        with tempfile.TemporaryDirectory() as root:
            ref = os.path.join(root, "ref.png")
            png.write(ref, 16, 16, flat())
            out, rows = compare.compare("planks", [ref], root=root)
            self.assertEqual(os.path.dirname(out), os.path.join(root, "compare"))
            self.assertEqual(rows[1][1][0], 1)
        with open(os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), ".gitignore")) as f:
            self.assertIn("compare/", f.read().split())

    def test_the_scene_shows_the_textures_asked_for(self):
        self.assertIn("red_rock", scene.layout(["red_rock"]).values())
        with tempfile.TemporaryDirectory() as root:
            self.assertTrue(os.path.getsize(scene.draw(["red_rock"], root=root)) > 1000)


if __name__ == "__main__":
    unittest.main()
