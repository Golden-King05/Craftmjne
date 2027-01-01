"""One request, from description to texture, in either style.

    python3 studio/forge.py new <request> [--options 1|5] [--style classic|hearth]
    python3 studio/forge.py look <image.png>          # study a reference
    python3 studio/forge.py sheet <request> [--style classic|hearth|both]
    python3 studio/forge.py pick <request> <number> [--style classic|hearth] [--as <name>]

A request is a folder in requests/ holding request.md (what was asked), options.py (one
painter per option) and, if the person sent one, reference.png (never committed).

options.py doesn't choose a style: `style` is handed to it (the classic or the hearth module),
so --style flips a whole request. Without --style, request.md's "Style:" line decides.
"""
import argparse
import importlib
import importlib.util
import os
import sys
from collections import Counter

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import check
import png
import preview
from canvas import N, Tile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# A result this alike a reference (share of pixels nearly the same, in any turn or mirroring)
# is a copy, not a texture in its style.
STYLES = ("classic", "hearth")
COPY_LIMIT = 0.6
NEAR = 8

TEMPLATE = '''"""Options for "{name}". Each is (title, painter); a painter returns a 16x16 Tile."""
from canvas import Tile

# `style` is provided: its textures are in style.T, e.g. style.T["stone"](). Build on those so
# the request works in both styles; style.__name__ says which one it is.


def plain():
    t = Tile("{name}:1")
    return t


OPTIONS = [("describe option 1", plain)]
'''


def folder(request, root=None):
    return os.path.join(root or ROOT, "requests", request)


def new(request, options=5, style="classic", root=None):
    path = folder(request, root)
    os.makedirs(path, exist_ok=False)
    with open(os.path.join(path, "request.md"), "w") as f:
        f.write(f"# {request}\n\nStyle: {style}\nOptions: {options}\n\n## Asked for\n\n## Feedback\n")
    with open(os.path.join(path, "options.py"), "w") as f:
        f.write(TEMPLATE.format(name=request))
    return path


def style_of(request, root=None):
    with open(os.path.join(folder(request, root), "request.md")) as f:
        for line in f:
            if line.startswith("Style:"):
                return line.split(":", 1)[1].strip()
    return STYLES[0]


def load(request, style=None, root=None):
    style = style or style_of(request, root)
    if style not in STYLES:
        raise SystemExit(f"no style {style!r}: use one of {', '.join(STYLES)}")
    # Items and plants register into their style's T when imported.
    import classic_items  # noqa: F401
    import classic_more  # noqa: F401
    import hearth_items  # noqa: F401
    path = os.path.join(folder(request, root), "options.py")
    spec = importlib.util.spec_from_file_location("request_options", path)
    module = importlib.util.module_from_spec(spec)
    module.style = importlib.import_module(style)
    spec.loader.exec_module(module)
    if len(module.OPTIONS) not in (1, 5):
        raise SystemExit(f"a request has 1 option or 5, not {len(module.OPTIONS)}")
    return [(title, paint()) for title, paint in module.OPTIONS]


def turns(pixels, size):
    """The square image in all four turns, each also mirrored."""
    grid = [pixels[y * size:(y + 1) * size] for y in range(size)]
    for _ in range(4):
        yield [c for row in grid for c in row]
        yield [c for row in grid for c in row[::-1]]
        grid = [list(row) for row in zip(*grid[::-1])]


def sampled(path):
    """A reference brought to 16x16 by taking the middle of each cell."""
    w, h, pixels = png.read(path)
    return [pixels[((2 * y + 1) * h // (2 * N)) * w + (2 * x + 1) * w // (2 * N)] for y in range(N) for x in range(N)]


def likeness(tile, reference):
    def same(a, b):
        if a[3] == 0 or b[3] == 0:
            return a[3] == b[3]
        return all(abs(a[i] - b[i]) <= NEAR for i in range(3))

    # Pixels clear in both say nothing, so a mostly empty item isn't "a copy" for being empty.
    best = 0.0
    for view in turns(reference, N):
        used = [(a, b) for a, b in zip(tile.p, view) if a[3] or b[3]]
        if used:
            best = max(best, sum(same(a, b) for a, b in used) / len(used))
    return best


def references(request, root=None):
    path = folder(request, root)
    return [os.path.join(path, f) for f in sorted(os.listdir(path)) if f.startswith("reference") and f.endswith(".png") and not f.endswith(".view.png")]


def copies(request, tile, root=None):
    """The reference this tile is too close to, if any."""
    for ref in references(request, root):
        score = likeness(tile, sampled(ref))
        if score > COPY_LIMIT:
            return os.path.basename(ref), score
    return None


DIGITS = {1: ".#./##./.#./.#./###", 2: "##./..#/.#./#../###", 3: "##./..#/.#./..#/##.", 4: "#.#/#.#/###/..#/..#", 5: "###/#../##./..#/##."}


def sheet(request, style=None, root=None):
    style = style or style_of(request, root)
    painted = load(request, style, root)
    for number, (title, tile) in enumerate(painted, 1):
        found = copies(request, tile, root)
        if found:
            raise SystemExit(f"option {number} ({title}) is {found[1]:.0%} the same as {found[0]}: paint it differently")
    for number, (title, tile) in enumerate(painted, 1):
        for warning in check.check(tile.p):
            print(f"  check option {number}: {warning}")
    cell_w, cell_h = 8 * N + 6 + 3 * N * 3 + 6 + 64, 8 * N + 14
    s = preview.Sheet(cell_w + 50, cell_h * len(painted) + 10)
    for k, (title, tile) in enumerate(painted):
        y = 10 + k * cell_h
        for j, row in enumerate(DIGITS[k + 1].split("/")):
            for i, ch in enumerate(row):
                if ch == "#":
                    for dy in range(6):
                        for dx in range(6):
                            s.px(10 + i * 6 + dx, y + 40 + j * 6 + dy, (235, 235, 240, 255))
        s.blit(tile, 40, y, 8)
        ox = 40 + 8 * N + 6
        for j in range(3):
            for i in range(3):
                s.blit(tile, ox + i * N * 3, y + j * N * 3, 3, checker=False)
        s.cube(tile, tile, ox + 3 * N * 3 + 6, y + 30)
    out = os.path.join(folder(request, root), f"sheet-{style}.png")
    s.save(out)
    return out, [title for title, _ in painted]


def pick(request, number, name=None, style=None, root=None):
    style = style or style_of(request, root)
    painted = load(request, style, root)
    if not 1 <= number <= len(painted):
        raise SystemExit(f"pick a number from 1 to {len(painted)}")
    tile = painted[number - 1][1]
    found = copies(request, tile, root)
    if found:
        raise SystemExit(f"that option is {found[1]:.0%} the same as {found[0]}: not exporting it")
    out = os.path.join(root or ROOT, "textures", style, (name or request) + ".png")
    os.makedirs(os.path.dirname(out), exist_ok=True)
    png.write(out, N, N, tile.p)
    return out


def look(path):
    w, h, pixels = png.read(path)
    scale = max(1, 256 // max(w, h))
    big = [pixels[(y // scale) * w + x // scale] for y in range(h * scale) for x in range(w * scale)]
    out = os.path.splitext(path)[0] + ".view.png"
    png.write(out, w * scale, h * scale, big)
    shades = Counter(c for c in pixels if c[3])
    print(f"{w}x{h}, {len(shades)} colours; enlarged: {out}")
    for c, count in shades.most_common(12):
        print(f"  #{c[0]:02x}{c[1]:02x}{c[2]:02x}  {count / sum(shades.values()):.0%}")


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = p.add_subparsers(dest="command", required=True)
    c = sub.add_parser("new")
    c.add_argument("request")
    c.add_argument("--options", type=int, choices=(1, 5), default=5)
    c.add_argument("--style", choices=STYLES, default=STYLES[0])
    sub.add_parser("look").add_argument("image")
    c = sub.add_parser("sheet")
    c.add_argument("request")
    c.add_argument("--style", choices=STYLES + ("both",))
    c = sub.add_parser("pick")
    c.add_argument("request")
    c.add_argument("number", type=int)
    c.add_argument("--as", dest="name")
    c.add_argument("--style", choices=STYLES)
    a = p.parse_args(argv)
    if a.command == "new":
        print(new(a.request, a.options, a.style))
    elif a.command == "look":
        look(a.image)
    elif a.command == "sheet":
        for style in STYLES if a.style == "both" else (a.style,):
            out, titles = sheet(a.request, style)
            print(out)
        for number, title in enumerate(titles, 1):
            print(f"  {number}. {title}")
    else:
        print(pick(a.request, a.number, a.name, a.style))


if __name__ == "__main__":
    main()
