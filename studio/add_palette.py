"""Adds a material of your own (from a mod, or invented) to the palettes, from pictures of it.

    python3 studio/add_palette.py <category>/<name> <image.png> [...] [--note "..."]

Only the colours and their shares are kept, in palettes/custom.json, which extract_palettes.py
never overwrites. The pictures stay wherever they are.
"""
import argparse
import json
import os
import sys
from collections import Counter

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import extract_palettes


def add(name, images, note="", out=extract_palettes.OUT):
    category, _, material = name.partition("/")
    if not category or not material:
        raise SystemExit("name it category/material, like stone/breccia")
    count = Counter()
    for path in images:
        found = extract_palettes.colours_of(path)
        total = sum(found.values())
        for colour, n in found.items():
            count[colour] += n / total  # each picture counts the same
    path = os.path.join(out, "custom.json")
    data = {"materials": {}}
    if os.path.exists(path):
        with open(path) as f:
            data = json.load(f)
    data["materials"].setdefault(category, {})[material] = extract_palettes.entry(count, [note] if note else [])
    with open(path, "w") as f:
        json.dump(data, f, indent=1)
    extract_palettes.write_page(out)
    return data["materials"][category][material]


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    p.add_argument("name")
    p.add_argument("images", nargs="+")
    p.add_argument("--note", default="")
    a = p.parse_args(argv)
    entry = add(a.name, a.images, a.note)
    print(a.name, " ".join(entry["colours"]))


if __name__ == "__main__":
    main()
