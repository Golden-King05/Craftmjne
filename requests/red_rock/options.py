"""Five ideas for a red underworld-like rock, each built a different way."""
from canvas import N, Tile, blob, cells, field, quantize, rgb, scatter

TONES = [rgb(h) for h in ("#3a0f0f", "#551818", "#6e2323", "#872f2e", "#9f3f3c", "#bb5a54")]


def grain():
    """Fine busy grain in short dashes."""
    t = Tile("red:grain")
    v = field(t.rng, [(0.5, 4, 4), (1.0, 2, 1), (0.9, 1, 1)])
    return quantize(t, v, TONES[1:], [14, 28, 30, 18, 10])


def porous():
    """Spongy rock: open holes, each with a lit lip below."""
    t = Tile("red:porous")
    v = field(t.rng, [(0.6, 4, 4), (1.0, 2, 2), (0.6, 1, 1)])
    quantize(t, v, TONES[2:5], [28, 46, 26])
    for i, (x, y) in enumerate(scatter(t.rng, 9, gap=3.6)):
        hole = [(x, y), (x + 1, y)] + ([(x, y + 1), (x + 1, y + 1)] if i % 2 else [])
        for p in hole:
            t.set(*p, TONES[0])
        for px, py in hole:
            if (px, py + 1) not in hole:
                t.set(px, py + 1, TONES[5])
    return t


def clots():
    """Big soft clots, dark between them."""
    t = Tile("red:clots")
    t.p = [TONES[1]] * (N * N)
    for x, y in scatter(t.rng, 10, gap=4):
        own = [(a % N, b % N) for a, b in blob(t.rng, x, y, 14)]
        for a, b in own:
            top = (a, (b - 1) % N) not in own
            foot = (a, (b + 1) % N) not in own
            t.set(a, b, TONES[5 if top else 2 if foot else 3 + (t.rng.random() < 0.3)])
    return t


def veins():
    """Dark rock split by bright wandering veins."""
    t = Tile("red:veins")
    v = field(t.rng, [(0.7, 4, 4), (1.0, 2, 2), (0.5, 1, 1)])
    quantize(t, v, TONES[1:4], [30, 45, 25])
    for _ in range(5):
        x, y = t.rng.randrange(N), t.rng.randrange(N)
        for _ in range(9):
            t.set(x, y, TONES[4 if t.rng.random() < 0.7 else 5])
            t.set(x, y + 1, TONES[0])
            x += 1
            y += t.rng.choice([-1, 0, 1])
    return t


def pebbled():
    """Many small rounded knobs packed tight."""
    t = Tile("red:pebbled")
    got = cells(t.rng, 5, 5, jitter=1.0)
    for i, (_, edge, dx, dy) in enumerate(got):
        level = 0 if edge < 0.45 else max(1, min(5, int(round(3 - (dx + dy) * 0.9))))
        t.p[i] = TONES[level]
    return t


OPTIONS = [("fine grain", grain), ("porous", porous), ("soft clots", clots), ("veined", veins), ("small knobs", pebbled)]
