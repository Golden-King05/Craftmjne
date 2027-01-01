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

    def test_the_boat_skin_is_saved(self):
        w, h, pixels = png.read(os.path.join(boat.OUT, "red_cedar_boat_entity.png"))
        self.assertEqual((w, h), (128, 64))
        self.assertEqual(pixels, boat.skin())

    def test_a_recoloured_item_keeps_its_shape_and_its_light(self):
        sprite = [(0, 0, 0, 0), (40, 30, 20, 255), (200, 170, 120, 255)]
        made = boat.recolour(sprite)
        self.assertEqual([c[3] for c in made], [0, 255, 255])
        self.assertLess(sum(made[1][:3]), sum(made[2][:3]))

if __name__ == "__main__":
    unittest.main()
