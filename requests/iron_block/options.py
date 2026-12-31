"""Five ideas for a block of iron, each built a different way."""
from canvas import N, Tile, field, rgb

# The darkest and lightest are pulled in, so the bevel and the shading stay gentle.
TONES = [rgb(h) for h in ("#a2a2a2", "#bababa", "#cccccc", "#d9d9d9", "#e5e5e5", "#f3f3f3")]


def frame(t, fill):
    """`fill(x, y)` gives the level inside a one pixel bevel."""
    for y in range(N):
        for x in range(N):
            if x == 0 or y == 0:
                level = 5
            elif x == 15 or y == 15:
                level = 0
            else:
                level = fill(x, y)
            t.set(x, y, TONES[level])
    return t


def bands():
    """Rolled horizontal bands, clearly stepped."""
    rows = [4, 3, 3, 1, 4, 3, 3, 1, 4, 3, 3, 1, 4, 3]
    return frame(Tile("iron:bands"), lambda x, y: rows[y - 1])


def sheen():
    """A polished face with two diagonal reflections."""
    def fill(x, y):
        d = x + y
        return 5 if d in (9, 10, 11) else 4 if d in (8, 12, 13, 20, 21) else 2 if d > 23 else 3
    return frame(Tile("iron:sheen"), fill)


def plates():
    """Four small plates, each riveted."""
    def fill(x, y):
        px, py = (x - 1) % 7, (y - 1) % 7
        if px == 6 or py == 6:
            return 1
        if (px, py) in ((1, 1), (4, 1), (1, 4), (4, 4)):
            return 0
        return 4 if px == 0 or py == 0 else 2 if px == 5 or py == 5 else 3
    return frame(Tile("iron:plates"), fill)


def brushed():
    """Brushed metal: long faint streaks."""
    t = Tile("iron:brushed")
    v = field(t.rng, [(1.0, 8, 1), (0.6, 4, 1), (0.2, 1, 1)])
    return frame(t, lambda x, y: 2 if v[y * N + x] < 0.65 else 4 if v[y * N + x] > 1.15 else 3)


def inset():
    """A raised centre panel inside a sunken groove."""
    def fill(x, y):
        ring = min(x - 1, y - 1, 14 - x, 14 - y)
        if ring == 0:
            return 3
        if ring == 1:
            return 1 if x == 2 or y == 2 else 4
        if x == 3 or y == 3:
            return 5
        if x == 12 or y == 12:
            return 2
        return 4 if (x + y) in (12, 13) else 3
    return frame(Tile("iron:inset"), fill)


def shade(tile, amount):
    """Light falls from the top left: inside the bevel the face darkens towards the bottom
    right, by up to `amount` levels, on top of whatever is already drawn."""
    for y in range(1, N - 1):
        for x in range(1, N - 1):
            d = (x + y - 2) / 26
            level = TONES.index(tile.get(x, y)) + (0.5 - d) * 2 * amount
            tile.set(x, y, TONES[max(0, min(5, int(level + 0.5)))])
    return tile


def edge(tile):
    """A second, shadowed step inside the right and bottom of the bevel."""
    for k in range(2, N - 1):
        for x, y in ((14, k), (k, 14)):
            tile.set(x, y, TONES[max(1, TONES.index(tile.get(x, y)) - 1)])
    return tile


OPTIONS = [("brushed, soft", lambda: shade(brushed(), 0.5)),
           ("brushed, soft with inner edge", lambda: edge(shade(brushed(), 0.7))),
           ("inset, soft", lambda: shade(inset(), 0.5)),
           ("inset, soft with inner edge", lambda: edge(shade(inset(), 0.7))),
           ("brushed panel inset, soft", lambda: shade(framed(), 0.6))]


def framed():
    """4 and 5 together: the inset frame with a brushed face in it."""
    t, face = inset(), brushed()
    for y in range(4, 12):
        for x in range(4, 12):
            t.set(x, y, face.get(x, y))
    return t
