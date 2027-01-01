import contextlib
import io
import os
import shutil
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(ROOT, "studio"))

import png
import presets
import sidings


class Sidings(unittest.TestCase):
    def test_every_colour_of_a_kind_shares_one_drawing(self):
        for names, levels in ((sidings.PAINTS, sidings.lap()), (sidings.SHAKES, sidings.shakes())):
            self.assertEqual(len(levels), 256)
            self.assertTrue(all(0 <= v < 7 for v in levels))
            self.assertTrue(all(len(ramp.split()) == 7 for ramp in names.values()))

    def test_every_wood_has_both_kinds(self):
        made = sidings.all_sidings()
        for wood in sidings.woods():
            self.assertIn(wood + "_siding", made)
            self.assertIn(wood + "_shake_siding", made)

    def test_the_presets_make_the_same_textures(self):
        made = sidings.all_sidings()
        for preset, suffix in (("siding", "_siding"), ("shake_siding", "_shake_siding")):
            for wood, faces in presets.every_wood(presets.load(preset)).items():
                self.assertEqual(faces["side"].p, made[wood + suffix].p, wood + suffix)
        white = presets.render(presets.load("siding"), None, material="white")["side"]
        self.assertEqual(white.p, made["white_siding"].p)
        with tempfile.TemporaryDirectory() as root:
            shutil.copytree(os.path.join(ROOT, "presets"), os.path.join(root, "presets"))
            with contextlib.redirect_stdout(io.StringIO()):
                path, = presets.main(["shake_siding", "stone/breccia"], root=root)
            self.assertTrue(path.endswith("breccia_shake_siding.png"))

    def test_the_saved_textures_are_what_the_painter_makes(self):
        for name, tile in sidings.all_sidings().items():
            _, _, pixels = png.read(os.path.join(sidings.OUT, name + ".png"))
            self.assertEqual(pixels, tile.p, name)


if __name__ == "__main__":
    unittest.main()
