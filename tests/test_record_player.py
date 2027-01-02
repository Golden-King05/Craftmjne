import os
import sys
import unittest

sys.dont_write_bytecode = True
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "studio"))

import record_player


class RecordPlayer(unittest.TestCase):
    def test_open_and_shut_stay_in_one_block_and_nothing_flickers(self):
        low, high = ("west", "down", "north"), ("east", "up", "south")
        for opened in (True, False):
            boxes = [e for e in record_player.model(opened)["elements"] if "rotation" not in e]
            for e in record_player.model(opened)["elements"]:
                self.assertTrue(all(0 <= v <= 16 for v in e["from"] + e["to"]), e)
            for i, a in enumerate(boxes):
                for b in boxes[i + 1:]:
                    over = [min(a["to"][k], b["to"][k]) - max(a["from"][k], b["from"][k]) for k in range(3)]
                    for k in range(3):  # two faces the same way in the same place
                        if all(over[j] > 0 for j in range(3) if j != k):
                            for end, names in (("from", low), ("to", high)):
                                same = a[end][k] == b[end][k] and names[k] in a["faces"] and names[k] in b["faces"]
                                self.assertFalse(same, (opened, a["from"], b["from"], names[k]))

    def test_the_propped_lid_keeps_its_lining(self):
        lid = [e for e in record_player.model(True)["elements"] if "rotation" in e and e["to"][1] == 8]
        self.assertEqual(lid[0]["faces"]["down"]["texture"], "#lining")

    def test_the_item_has_its_own_full_size_icon(self):
        self.assertEqual([len(row) for row in record_player.ICON], [16] * 16)

    def test_the_record_is_round(self):
        disc = record_player.plain_record()
        shape = [bool(c[3]) for c in disc.p]
        turned = [shape[x * 16 + (15 - y)] for y in range(16) for x in range(16)]
        self.assertEqual(shape, turned)


if __name__ == "__main__":
    unittest.main()
