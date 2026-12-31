"""Five ideas for a red underworld-like rock, each built a different way."""
from canvas import N, Tile, field, quantize, rgb, scatter

TONES = [rgb(h) for h in ("#3a0f0f", "#551818", "#6e2323", "#872f2e", "#9f3f3c", "#bb5a54")]


def clumps(name, shares, pits, flecks, tones=(1, 2, 3, 4), soft=0.0):
    """Flat rock in clumps two pixels and up: no single-pixel grain, which is what read as
    noise. `soft` pulls every colour towards the middle one."""
    t = Tile("red:" + name)
    mid = TONES[2]
    c = [tuple(round(TONES[i][k] + (mid[k] - TONES[i][k]) * soft) for k in range(4)) for i in range(6)]
    v = field(t.rng, [(0.5, 4, 4), (1.0, 2, 2), (0.45, 2, 1)])
    quantize(t, v, [c[i] for i in tones], shares)
    for x, y in scatter(t.rng, pits, gap=5):
        t.set(x, y, c[0])
        t.set(x + 1, y, c[1])
    for x, y in scatter(t.rng, flecks, gap=5):
        t.set(x, y, c[4])
        t.set(x + 1, y, c[4])
    return t


OPTIONS = [("1, quieter", lambda: clumps("quiet", [12, 46, 32, 10], 3, 1, soft=0.15)),
           ("2, quieter", lambda: clumps("contrast", [20, 36, 30, 14], 4, 2)),
           ("3, quieter", lambda: clumps("pits", [10, 48, 34, 8], 6, 1, soft=0.15)),
           ("three colours only", lambda: clumps("three", [24, 52, 24], 3, 0, tones=(1, 2, 3))),
           ("quietest", lambda: clumps("least", [14, 48, 30, 8], 3, 1, soft=0.35))]
