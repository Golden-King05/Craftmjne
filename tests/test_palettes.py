import os
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "studio"))

import add_palette
import extract_palettes
import palettes
import png
import vanilla_palettes
from canvas import lum, rgb


class Palettes(unittest.TestCase):
    def test_the_named_materials_are_there_and_run_dark_to_light(self):
        for name in ("wood/oak", "stone/netherrack", "mineral/diamond", "ore_accent/diamond", "wool/red"):
            values = [lum(c) for c in palettes.colours(name)]
            self.assertEqual(values, sorted(values), name)
        self.assertIn("stone/netherrack", palettes.find("netherrack"))

    def test_the_wood_palettes_agree_with_the_ones_the_crates_use(self):
        for wood, hexes in vanilla_palettes.PLANKS.items():
            self.assertEqual({rgb(h) for h in hexes}, set(palettes.colours("wood/" + wood)), wood)

    def test_a_ramp_has_the_steps_asked_for_from_darkest_to_lightest(self):
        own = palettes.colours("stone/netherrack")
        ramp = palettes.ramp("stone/netherrack", 7)
        self.assertEqual((len(ramp), ramp[0], ramp[-1]), (7, own[0], own[-1]))
        self.assertEqual([lum(c) for c in ramp], sorted(lum(c) for c in ramp))
        self.assertEqual(len(palettes.ramp("wood/oak", 20)), 20)

    def test_a_wrong_name_suggests_a_right_one(self):
        with self.assertRaisesRegex(KeyError, "wood/oak"):
            palettes.colours("stone/oak")

    def test_an_ore_keeps_only_what_its_rock_lacks(self):
        grey, blue = (100, 100, 100, 255), (40, 200, 220, 255)
        with tempfile.TemporaryDirectory() as root:
            for folder in ("block", "item"):
                os.makedirs(os.path.join(root, folder))
            rocks = {r for _, r in extract_palettes.ORES.values()}
            ores = {o for o, _ in extract_palettes.ORES.values()}
            for name in rocks | ores:
                pixels = [grey] * 256
                if name in ores:
                    pixels[:10] = [blue] * 10
                png.write(os.path.join(root, "block", name + ".png"), 16, 16, pixels)
            data, index, _ = extract_palettes.extract(root, "test")
        self.assertEqual(data["materials"]["ore_accent"]["diamond"]["colours"], ["#28c8dc"])
        self.assertEqual(index["textures"]["block/stone"], ["#646464"])

    def test_a_material_of_your_own_is_kept_apart_and_can_be_painted_with(self):
        with tempfile.TemporaryDirectory() as root:
            shot = os.path.join(root, "shot.png")
            png.write(shot, 16, 16, [(90, 70, 50, 255)] * 200 + [(170, 140, 100, 255)] * 56)
            add_palette.add("stone/testite", [shot], out=root)
            merged = extract_palettes.with_custom({"version": "t", "materials": {"stone": {"x": {}}}}, root)
            self.assertEqual(sorted(merged["materials"]["stone"]), ["testite", "x"])
            with open(os.path.join(root, "index.html")) as f:
                self.assertIn("testite", f.read())
        self.assertIn("stone/breccia", palettes.find("breccia"))
        self.assertEqual(len(palettes.ramp("stone/breccia", 7)), 7)

    def test_see_through_colours_named_in_grey_and_rgb_files_are_not_colours(self):
        import struct
        import zlib
        chunk = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
        with tempfile.NamedTemporaryFile(suffix=".png", delete=False) as f:
            # 2x1 RGB, magenta marked as see-through
            f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 2, 1, 8, 2, 0, 0, 0))
                    + chunk(b"tRNS", struct.pack(">HHH", 255, 0, 255))
                    + chunk(b"IDAT", zlib.compress(bytes([0, 255, 0, 255, 10, 20, 30]))) + chunk(b"IEND", b""))
        self.assertEqual(png.read(f.name)[2], [(0, 0, 0, 0), (10, 20, 30, 255)])
        os.unlink(f.name)


if __name__ == "__main__":
    unittest.main()
