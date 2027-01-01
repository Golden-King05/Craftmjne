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

    def test_nothing_clips_or_flickers(self):
        boxes = table_saw.item()["elements"]
        low = {0: "west", 1: "down", 2: "north"}
        high = {0: "east", 1: "up", 2: "south"}
        for i, a in enumerate(boxes):
            for b in boxes[i + 1:]:
                over = [min(a["to"][k], b["to"][k]) - max(a["from"][k], b["from"][k]) for k in range(3)]
                self.assertFalse(all(o > 0 for o in over), (a["from"], b["from"]))  # one into another
                for k in range(3):  # two faces the same way in the same place
                    if all(over[j] > 0 for j in range(3) if j != k):
                        for end, names in (("from", low), ("to", high)):
                            same = a[end][k] == b[end][k] and names[k] in a["faces"] and names[k] in b["faces"]
                            self.assertFalse(same, (a["from"], b["from"], names[k]))
                        for face, other in ((a, b), (b, a)):  # a flat sheet lying on a face
                            flat = face["from"][k] == face["to"][k]
                            self.assertFalse(flat and face["from"][k] in (other["from"][k], other["to"][k]))

    def test_the_blockstate_has_both_halves_every_way(self):
        self.assertEqual(len(self.load("blockstates", "table_saw.json")["variants"]), 8)


if __name__ == "__main__":
    unittest.main()
