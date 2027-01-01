import os
import sys
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "studio"))

import accents

GREY, DARK = (120, 120, 120, 255), (80, 80, 80, 255)
MOSS, RED, MORTAR = (90, 140, 60, 255), (175, 95, 75, 255), (165, 140, 130, 255)


class Accents(unittest.TestCase):
    def test_moss_is_told_from_the_stone_under_it_light_or_dark(self):
        pixels = [GREY, DARK, MOSS, GREY]
        self.assertEqual(accents.mask(pixels, [GREY, DARK], "tint"), [False, False, True, False])

    def test_mortar_is_told_from_saturated_brick(self):
        self.assertEqual(accents.mask([RED, MORTAR, RED], None, "muted"), [False, True, False])

    def test_an_ore_is_what_the_rock_never_uses(self):
        self.assertEqual(accents.mask([GREY, DARK, RED], [GREY, DARK], "new"), [False, False, True])

    def test_only_the_part_keeps_its_colour(self):
        t = accents.picture([RED, MOSS] + [GREY] * 254, [False, True] + [False] * 254)
        self.assertEqual(t.p[0][0], t.p[0][1])
        self.assertEqual(t.p[0][1], t.p[0][2])
        self.assertEqual(t.p[1], MOSS)


if __name__ == "__main__":
    unittest.main()
