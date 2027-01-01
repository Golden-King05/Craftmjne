import os
import sys
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "studio"))

import check
import shapes
from canvas import lum, rgb
import stonework


class Stonework(unittest.TestCase):
    def test_they_share_one_plan_and_have_no_stray_pixels(self):
        tiles = {s: stonework.brick(s) for s in stonework.STONES}
        for name, t in tiles.items():
            self.assertEqual(check.check(t.p), [], name)
        plan = shapes.shape_of(tiles["diorite"].p)
        for name, t in tiles.items():
            self.assertGreater(shapes.alike(plan, shapes.shape_of(t.p)), 0.7, name)

    def test_the_pale_spots_stay_close_to_the_face(self):
        # review: clumps of granite and andesite stood out "too starkly even for bright spots"
        for stone in ("granite", "andesite", "breccia"):
            faces = [rgb(h) for h in stonework.STONES[stone]["ramp"][3:5]]
            brightest_face = max(lum(c) for c in faces)
            t = stonework.brick(stone)
            inside = [t.get(x, y) for y in range(1, 6) for x in range(1, 13)]
            self.assertLess(max(lum(c) for c in inside) - brightest_face, 16, stone)

    def test_no_light_patch_is_big_and_granite_keeps_its_variety(self):
        # review: a "large clump of what looks like 5 pixels" stood out; toned down it went flat
        inside = [(x, y) for y in range(16) for x in range(16) if stonework.PLAN[y][x] in "34"]
        for stone in ("granite", "andesite", "breccia"):
            face = rgb(stonework.STONES[stone]["ramp"][4])
            patches = stonework._light_patches(stonework.brick(stone), inside, lum(face) + 4)
            self.assertLessEqual(max(map(len, patches)), 3, stone)
        top = stonework.brick("granite")
        self.assertGreaterEqual(len({top.get(x, y) for x in range(1, 14) for y in range(1, 5)}), 6)

    def test_granite_has_no_holes(self):
        # review: granite "looks like a sponge with all those black spots"
        for stone in stonework.PLACED:
            floor = lum(rgb(stonework.STONES[stone]["ramp"][2]))
            t = stonework.brick(stone)
            faces = [t.get(x, y) for y in range(16) for x in range(1, 7) if stonework.PLAN[y][x] in "34"]
            self.assertGreaterEqual(min(lum(c) for c in faces), floor, stone)


if __name__ == "__main__":
    unittest.main()
