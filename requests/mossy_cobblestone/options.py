"""Five mossy cobblestones: Classic cobblestone with moss grown over it five ways."""
import classic as style
from canvas import N, blob, field, noise, ramp, rgb

MOSS = [rgb(h) for h in ("#34462a", "#445a34", "#55703e", "#67854a", "#7c9a58")]


def stones():
    t = style.T["cobblestone"]()
    mortar = [c for c in t.p if c[0] <= 0x5a]
    return t, set(mortar)


def shade(t, spots, tones=MOSS):
    """Paints moss on `spots`, lit on its upper edge and dark along its foot."""
    spots = {(x % N, y % N) for x, y in spots}
    grain = field(t.rng, [(1.0, 2, 2), (0.9, 1, 1)])
    for x, y in spots:
        g = grain[y * N + x]
        level = 1 if g < 0.7 else (3 if g > 1.25 else 2)
        if (x, (y - 1) % N) not in spots:
            level += 1
        elif (x, (y + 1) % N) not in spots:
            level -= 1
        t.set(x, y, tones[max(0, min(4, level))])
    return t


def cracks():
    """Moss living in the gaps and creeping a pixel out of them."""
    t, mortar = stones()
    gaps = [(x, y) for y in range(N) for x in range(N) if t.get(x, y) in mortar]
    wet = noise(t.rng, 4, 4)
    spots = [p for p in gaps if wet(*p) > 0.4]
    spots += [(x, y - 1) for x, y in spots if t.rng.random() < 0.35]
    return shade(t, spots)


def patches():
    """A few thick clumps, the rest bare stone."""
    t, _ = stones()
    spots = []
    for x, y, size in [(2, 3, 22), (11, 9, 28), (6, 14, 14), (13, 1, 9)]:
        spots += blob(t.rng, x, y, size)
    return shade(t, spots)


def blanket():
    """Mostly moss, with stone showing through."""
    t, _ = stones()
    cover = noise(t.rng, 4, 4)
    fine = noise(t.rng, 2, 2)
    return shade(t, [(x, y) for y in range(N) for x in range(N) if cover(x, y) * 0.6 + fine(x, y) * 0.4 > 0.42])


def tops():
    """Moss settled on the upper face of each stone."""
    t, mortar = stones()
    spots = []
    for y in range(N):
        for x in range(N):
            if t.get(x, y) not in mortar and t.get(x, y - 1) in mortar:
                spots.append((x, y))
                if t.rng.random() < 0.6 and t.get(x, y + 1) not in mortar:
                    spots.append((x, y + 1))
    return shade(t, spots)


def speckled():
    """Young moss: small flecks all over, olive rather than green."""
    t, _ = stones()
    olive = [rgb(h) for h in ("#45491f", "#5b602a", "#737838", "#8b8f48", "#a4a75e")]
    spots = []
    for _ in range(20):
        spots += blob(t.rng, t.rng.randrange(N), t.rng.randrange(N), t.rng.randrange(2, 5))
    return shade(t, spots, olive)


OPTIONS = [("moss in the cracks", cracks), ("thick clumps", patches), ("mostly overgrown", blanket),
           ("moss on the stone tops", tops), ("young olive flecks", speckled)]
