"""Five ideas for a red underworld-like rock, each built a different way."""
from canvas import rgb
from recipes import CALM, BOLD, rough_rock

TONES = [rgb(h) for h in ("#3a0f0f", "#551818", "#6e2323", "#872f2e", "#9f3f3c", "#bb5a54")]


def clumps(name, shares, pits, flecks, tones=(1, 2, 3, 4), soft=0.0):
    return rough_rock("red:" + name, TONES, shares, pits, flecks, tones, soft)


OPTIONS = [("1, quieter", lambda: clumps("quiet", **CALM)),
           ("2, quieter", lambda: clumps("contrast", **BOLD)),
           ("3, quieter", lambda: clumps("pits", [10, 48, 34, 8], 6, 1, soft=0.15)),
           ("three colours only", lambda: clumps("three", [24, 52, 24], 3, 0, tones=(1, 2, 3))),
           ("quietest", lambda: clumps("least", [14, 48, 30, 8], 3, 1, soft=0.35))]
