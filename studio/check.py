"""Catches, before anyone has to look, the mistakes a review has already caught once.

    python3 studio/check.py                    # every texture in textures/
    python3 studio/check.py <image.png> ...

- lone: a rare colour lighter or darker than everything around it (the four dots in the log rings)
- landmark: something that will be seen repeating in a wall: a big hole, or one patch much
  lighter or darker than the rest (the leaves whose tile edges showed)
- diagonal: the texture leans; Classic surfaces run straight or every way

A warning is a thing to look at, not a verdict: frames, seams and crates are meant to show.
A pass is not approval either. The crate's centre nail was a complaint that no rule here
catches, as every rule that did also flagged grain the reviewer had approved.
"""
import glob
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import png
from canvas import N, lum

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
AROUND = [(x, y) for x in (-1, 0, 1) for y in (-1, 0, 1) if x or y]


def light(pixels):
    """Brightness of each pixel; see-through counts as black."""
    return [lum(c) if c[3] else 0.0 for c in pixels]


def spread(values):
    mean = sum(values) / len(values)
    return (sum((v - mean) ** 2 for v in values) / len(values)) ** 0.5


def at(values, x, y):
    return values[(y % N) * N + x % N]


def lone(pixels):
    p, std = light(pixels), spread(light(pixels))
    found = []
    for i, v in enumerate(p):
        x, y = i % N, i // N
        # the outer ring is left alone: rims and frames put their accents there on purpose
        if x in (0, N - 1) or y in (0, N - 1) or not pixels[i][3] or pixels.count(pixels[i]) > 6:
            continue
        near = [at(p, x + dx, y + dy) for dx, dy in AROUND]
        if max(min(near) - v, v - max(near)) > max(16, 0.6 * std):
            found.append((x, y))
    return found


def edge_dots(pixels):
    """A single pixel in an otherwise even stretch of the outer ring, and unlike what is just
    inside it (the pale one on top of the diorite brick). Tiles with holes are left alone."""
    if any(not c[3] for c in pixels):
        return []
    p, std = light(pixels), spread(light(pixels))
    sides = (([(k, 0) for k in range(N)], (0, 1)), ([(k, N - 1) for k in range(N)], (0, -1)),
             ([(0, k) for k in range(N)], (1, 0)), ([(N - 1, k) for k in range(N)], (-1, 0)))
    found = []
    for side, (ix, iy) in sides:
        for k in range(2, N - 2):
            x, y = side[k]
            along = [at(p, *side[k + d]) for d in (-2, -1, 1, 2)]
            here = at(p, x, y)
            if max(along) - min(along) < 1 and abs(here - along[0]) > max(16, 0.6 * std) and abs(here - at(p, x + ix, y + iy)) > 16:
                found.append((x, y))
    return found


def biggest_hole(pixels):
    seen, best = set(), 0
    for start in range(N * N):
        if pixels[start][3] or start in seen:
            continue
        todo, size = [start], 0
        seen.add(start)
        while todo:
            i = todo.pop()
            size += 1
            for dx, dy in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                j = ((i // N + dy) % N) * N + (i % N + dx) % N
                if not pixels[j][3] and j not in seen:
                    seen.add(j)
                    todo.append(j)
        best = max(best, size)
    return best


def patchiness(pixels):
    """How far the most unusual 5x5 patch is from the tile's average, in the tile's own spread."""
    p = light(pixels)
    mean, std = sum(p) / len(p), spread(p)
    if std < 1:
        return 0.0
    patches = (sum(at(p, x + dx, y + dy) for dx in range(-2, 3) for dy in range(-2, 3)) / 25 for y in range(N) for x in range(N))
    return max(abs(m - mean) for m in patches) / std


def lean(pixels, rows=3):
    """How much better the texture matches itself slid sideways than straight, a few pixels
    along (and the same turned on its side): 0 for straight or even textures."""
    p = light(pixels)
    worst = 0.0
    for across in (False, True):
        def unlike(d):
            return sum(abs(p[y * N + x] - (at(p, x + rows, y + d) if across else at(p, x + d, y + rows)))
                       for y in range(N) for x in range(N)) + 1e-9
        worst = max(worst, 1 - min(unlike(d) for d in range(-rows, rows + 1) if d) / unlike(0))
    return worst


# set between what review has approved and what it has turned down
HOLE, PATCH, LEAN = 6, 1.2, 0.3


def check(pixels):
    """The warnings for one 16x16 tile, as sentences."""
    out = []
    if found := lone(pixels) + edge_dots(pixels):
        out.append(f"lone pixels that stand out at {found}")
    if biggest_hole(pixels) > HOLE:
        out.append(f"a hole of {biggest_hole(pixels)} pixels will repeat visibly")
    if patchiness(pixels) > PATCH:
        out.append(f"one patch is much lighter or darker than the rest ({patchiness(pixels):.1f})")
    if lean(pixels) > LEAN:
        out.append(f"it leans diagonally ({lean(pixels):.2f})")
    return out


def main(argv=None):
    paths = argv if argv is not None else sys.argv[1:]
    paths = paths or sorted(glob.glob(os.path.join(ROOT, "textures", "**", "*.png"), recursive=True))
    for path in paths:
        w, h, pixels = png.read(path)
        if (w, h) != (N, N):
            print(f"{path}: skipped, it is {w}x{h} and this checks {N}x{N}")
            continue
        warnings = check(pixels)
        print(f"{os.path.relpath(path, ROOT)}: " + ("; ".join(warnings) if warnings else "ok"))


if __name__ == "__main__":
    main()
