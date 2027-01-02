import json
import os
import sys
import unittest

sys.dont_write_bytecode = True
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "studio"))

import wall_lantern


class WallLantern(unittest.TestCase):
    def test_every_version_stays_in_its_block_and_keeps_the_games_art_out(self):
        for name in ("wall_lantern", "oak_wall_lantern", "soul_wall_lantern"):
            with open(os.path.join(wall_lantern.OUT, "models", "block", name + ".json")) as f:
                model = json.load(f)
            for element in model["elements"]:
                self.assertTrue(all(0 <= v <= 16 for v in element["from"] + element["to"]), element)
            self.assertTrue(model["textures"]["lantern"].startswith("minecraft:"))
            mine = model["textures"]["bracket"].split(":")[1]
            self.assertTrue(os.path.exists(os.path.join(wall_lantern.OUT, "textures", mine + ".png")))
        saved = os.listdir(os.path.join(wall_lantern.OUT, "textures", "block"))
        self.assertEqual(sorted(saved), ["wall_lantern_iron.png", "wall_lantern_oak.png"])


if __name__ == "__main__":
    unittest.main()
