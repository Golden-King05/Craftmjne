import os
import sys
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "studio"))

import cabinets
import png


class Cabinets(unittest.TestCase):
    def test_oak_is_left_exactly_as_drawn(self):
        for face in cabinets.FACES:
            own = png.read(os.path.join(cabinets.FOLDER, f"oak_cabinet_{face}.png"))[2]
            self.assertEqual(cabinets.cabinet("oak", face).p, own)

    def test_handles_stay_grey_except_gold_on_the_nether_woods(self):
        oak = cabinets.cabinet("oak", "front").p
        spots = [i for i, c in enumerate(oak) if c in cabinets.HANDLE]
        self.assertEqual(len(spots), 6)
        for wood in cabinets.PLANKS:
            front = cabinets.cabinet(wood, "front").p
            want = cabinets.GOLD if wood in cabinets.NETHER else cabinets.HANDLE
            for i in spots:
                self.assertEqual(front[i], want[cabinets.HANDLE.index(oak[i])], wood)

    def test_the_wood_keeps_its_order_of_light_and_dark(self):
        oak = cabinets.cabinet("oak", "front").p
        for wood in cabinets.PLANKS:
            front = cabinets.cabinet(wood, "front").p
            pairs = sorted((cabinets.lum(a), cabinets.lum(b)) for a, b in zip(oak, front) if a not in cabinets.HANDLE)
            for (_, dark), (_, light) in zip(pairs, pairs[1:]):
                self.assertLessEqual(dark, light + 3, wood)

    def test_no_wood_is_flatter_than_the_drawing(self):
        # review: the other woods "come out a little flat and washed"
        def depth(wood):
            seen = [cabinets.lum(c) for c in cabinets.cabinet(wood, "front").p if c not in cabinets.HANDLE + cabinets.GOLD]
            return (max(seen) - min(seen)) / max(seen)

        for wood in cabinets.PLANKS:
            self.assertGreaterEqual(depth(wood), depth("oak") - 0.02, wood)


if __name__ == "__main__":
    unittest.main()
