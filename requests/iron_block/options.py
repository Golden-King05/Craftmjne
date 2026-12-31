"""Five ideas for a block of iron, each built a different way."""
from canvas import N, Tile, field, rgb

TONES = [rgb(h) for h in ("#7d7d7d", "#a5a5a5", "#c3c3c3", "#d8d8d8", "#eaeaea", "#ffffff")]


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


OPTIONS = [("rolled bands", bands), ("polished sheen", sheen), ("riveted plates", plates), ("brushed", brushed), ("inset panel", inset)]
