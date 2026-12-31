"""Looks approved in review, as recipes: give one a colour ramp to make a new block."""
from canvas import Tile, field, quantize, scatter


def rough_rock(seed, ramp, shares, pits, flecks, tones=(1, 2, 3, 4), soft=0.0):
    """Flat rock in clumps two pixels and up. No single-pixel grain (it read as noise) and no
    directional relief (it read as an old shooter, not as a block).

    `ramp` is six colours, dark to light. `shares` says how much of each of `tones` there is.
    `pits` and `flecks` are two-pixel dark and light spots. `soft` (0 to 1) pulls every colour
    towards the middle one."""
    t = Tile(seed)
    mid = ramp[2]
    c = [tuple(round(ramp[i][k] + (mid[k] - ramp[i][k]) * soft) for k in range(4)) for i in range(6)]
    v = field(t.rng, [(0.5, 4, 4), (1.0, 2, 2), (0.45, 2, 1)])
    quantize(t, v, [c[i] for i in tones], shares)
    for x, y in scatter(t.rng, pits, gap=5):
        t.set(x, y, c[0])
        t.set(x + 1, y, c[1])
    for x, y in scatter(t.rng, flecks, gap=5):
        t.set(x, y, c[4])
        t.set(x + 1, y, c[4])
    return t


# The two red rocks the owner liked: the quiet one, and the one with more contrast.
CALM = dict(shares=[12, 46, 32, 10], pits=3, flecks=1, soft=0.15)
BOLD = dict(shares=[20, 36, 30, 14], pits=4, flecks=2)
