"""Five ideas for a red underworld-like rock, each built a different way."""
from canvas import N, Tile, field, noise, rgb

TONES = [rgb(h) for h in ("#3a0f0f", "#551818", "#6e2323", "#872f2e", "#9f3f3c", "#bb5a54")]


def relief(name, lump, strength, grain, base=2.6):
    """Option 1's colours, with the noise turned into shape: a smooth surface of lumps, lit
    from the top left, plus only a little grain in short dashes."""
    t = Tile("red:" + name)
    big, small = noise(t.rng, lump, lump), noise(t.rng, 2, 2)
    dash = noise(t.rng, 2, 1)

    def height(x, y):
        return big(x % N, y % N) * 0.75 + small(x % N, y % N) * 0.25

    for y in range(N):
        for x in range(N):
            slope = height(x, y) - height(x - 1, y - 1)
            level = base + slope * strength + (height(x, y) - 0.5) * 1.6 + (dash(x, y) - 0.5) * grain
            t.set(x, y, TONES[max(0, min(5, int(round(level))))])
    return t


OPTIONS = [("calm and soft", lambda: relief("a", 4, 4.0, 0.8)),
           ("calm, deeper shade", lambda: relief("b", 4, 7.0, 0.8)),
           ("broad lumps", lambda: relief("c", 8, 9.0, 1.0)),
           ("smaller lumps", lambda: relief("d", 4, 6.0, 0.3)),
           ("a little more grain", lambda: relief("e", 4, 6.0, 1.6))]
