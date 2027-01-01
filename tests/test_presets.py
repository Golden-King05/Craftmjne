import os
import shutil
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "studio"))

import png
import presets


class Presets(unittest.TestCase):
    def test_the_cabinet_can_be_made_of_any_palette_without_touching_the_drawing(self):
        with tempfile.TemporaryDirectory() as root:
            shutil.copytree(os.path.join(presets.ROOT, "presets"), os.path.join(root, "presets"))
            shutil.copytree(os.path.join(presets.ROOT, "textures", "custom"), os.path.join(root, "textures", "custom"))
            own = png.read(os.path.join(root, "textures", "custom", "cabinet", "oak_cabinet_front.png"))[2]
            made = presets.main(["cabinet", "stone/breccia", "--hardware", "gold"], root=root)
            self.assertEqual(sorted(os.path.basename(m) for m in made), ["breccia_cabinet_front.png", "breccia_cabinet_side.png"])
            front = png.read(made[0] if made[0].endswith("front.png") else made[1])[2]
            preset = presets.load("cabinet", root)
            grey, gold = preset["hardware"]["grey"], preset["hardware"]["gold"]
            for before, after in zip(own, front):
                if before in grey:
                    self.assertEqual(after, gold[grey.index(before)])
                else:
                    self.assertNotIn(after, grey)
            with self.assertRaises(SystemExit):
                presets.main(["cabinet", "wood/oak"], root=root)
            self.assertEqual(png.read(os.path.join(root, "textures", "custom", "cabinet", "oak_cabinet_front.png"))[2], own)

    def test_the_metal_trimmed_crate_keeps_its_trim_and_gilds_it_on_nether_woods(self):
        preset = presets.load("metal_trimmed_crate")
        drawing = preset["pixels"]["side"]
        iron, gold = preset["hardware"]["iron"], preset["hardware"]["gold"]
        spots = [i for i, c in enumerate(drawing) if c in iron]
        self.assertGreater(len(spots), 100)
        woods = presets.every_wood(preset)
        self.assertEqual(len(woods), 14)  # the game's woods and red cedar
        for wood, faces in woods.items():
            made = faces["side"].p
            for i in range(256):
                if i in spots:
                    want = gold if wood in presets.NETHER else iron
                    self.assertEqual(made[i], want[iron.index(drawing[i])], wood)
                else:
                    self.assertNotIn(made[i], iron, wood)

    def test_an_unknown_preset_or_finish_says_what_there_is(self):
        with self.assertRaisesRegex(SystemExit, "cabinet"):
            presets.load("wardrobe")
        with self.assertRaisesRegex(SystemExit, "gold"):
            presets.main(["cabinet", "wood/spruce", "--hardware", "ruby"])


if __name__ == "__main__":
    unittest.main()
