import json
import os
import sys
import unittest

sys.dont_write_bytecode = True
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "studio"))

import png
import table_saw


class TableSaw(unittest.TestCase):
    def load(self, *path):
        with open(os.path.join(table_saw.OUT, *path)) as f:
            return json.load(f)

    def test_each_half_stays_in_its_block_and_names_textures_that_exist(self):
        for side in ("left", "right"):
            model = self.load("models", "block", f"table_saw_{side}.json")
            self.assertEqual(model, json.loads(json.dumps(table_saw.half(side))))
            for e in model["elements"]:
                self.assertTrue(all(0 <= v <= 16 for v in e["from"] + e["to"]), e)
                for face in e["faces"].values():
                    self.assertIn(face["texture"][1:], model["textures"])
            for name in model["textures"].values():
                file = os.path.join(table_saw.OUT, "textures", name.split(":")[1] + ".png")
                self.assertEqual(png.read(file)[:2], (16, 16), name)

    def test_the_blockstate_has_both_halves_every_way(self):
        self.assertEqual(len(self.load("blockstates", "table_saw.json")["variants"]), 8)


if __name__ == "__main__":
    unittest.main()
