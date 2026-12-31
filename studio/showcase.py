"""A contact sheet of the newer Classic blocks: python3 studio/showcase.py"""
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import preview
from classic import T
from classic_more import SHOWCASE

out = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "docs", "classic-showcase.png")
preview.sheet([(name, T[name](), "block") for name in SHOWCASE], out, columns=2)
print(out)
