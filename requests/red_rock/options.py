"""Five ideas for a red underworld-like rock, each built a different way."""
from canvas import N, Tile, field, noise, quantize, rgb, scatter

TONES = [rgb(h) for h in ("#3a0f0f", "#551818", "#6e2323", "#872f2e", "#9f3f3c", "#bb5a54")]


def clumps(name, shares, pits, flecks, run=2, drift=0.35):
    """Flat, direction-free rock: a few colours in little square-edged clumps. Depth is only
    local, a dark pit here and a pale fleck there, never light sweeping across the tile."""
    t = Tile("red:" + name)
    v = field(t.rng, [(drift, 4, 4), (1.0, run, 1), (0.55, 1, run), (0.3, 1, 1)])
    quantize(t, v, TONES[1:5], shares)
    for i, (x, y) in enumerate(scatter(t.rng, pits, gap=3.4)):
        t.set(x, y, TONES[0])
        t.set(x + 1 if i % 2 else x, y if i % 2 else y + 1, TONES[1])
    for x, y in scatter(t.rng, flecks, gap=4):
        t.set(x, y, TONES[5])
        t.set(x + 1, y, TONES[4])
    return t


OPTIONS = [("quiet", lambda: clumps("quiet", [12, 46, 32, 10], 4, 2)),
           ("more contrast", lambda: clumps("contrast", [24, 32, 28, 16], 7, 4)),
           ("many small pits", lambda: clumps("pits", [14, 44, 32, 10], 12, 2)),
           ("chunkier clumps", lambda: clumps("chunky", [20, 36, 30, 14], 6, 3, run=4, drift=0.2)),
           ("darker", lambda: clumps("dark", [34, 40, 20, 6], 8, 2))]
