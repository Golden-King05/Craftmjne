import os
import sys
import unittest

sys.dont_write_bytecode = True
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "studio"))

import boat
import doors
import png


class DoorsAndBoat(unittest.TestCase):
    def test_every_door_has_three_saved_textures(self):
        for name, design in doors.DESIGNS.items():
            self.assertEqual([len(row) for row in doors.ITEMS[name]], [16] * 16, name)
            made = dict(zip(("door_top", "door_bottom"), design().tiles(name)), door=doors.item(name))
            for part, tile in made.items():
                _, _, pixels = png.read(os.path.join(doors.OUT, name, f"red_cedar_{part}.png"))
                self.assertEqual(pixels, tile.p, name + part)

    def test_the_boat_is_saved_and_its_item_is_a_full_grid(self):
        self.assertEqual([len(row) for row in boat.ITEM], [16] * 16)
        w, h, pixels = png.read(os.path.join(boat.OUT, "red_cedar_boat_entity.png"))
        self.assertEqual((w, h), (128, 64))
        self.assertEqual(pixels, boat.skin())
        _, _, pixels = png.read(os.path.join(boat.OUT, "red_cedar_boat.png"))
        self.assertEqual(pixels, boat.item().p)


if __name__ == "__main__":
    unittest.main()
