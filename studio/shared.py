"""Painters both styles use, each in its own colours."""
import colorsys

from canvas import CLEAR, N, field, noise, scatter


def mottle(t, strength=0.07, share=0.30, run=2):
    """Short dashes a step lighter or darker inside whatever is already painted, so a surface
    has grain and not just shapes. It roughly triples the colours in a tile."""
    for _ in range(int(N * N * share / run)):
        x, y = t.rng.randrange(N), t.rng.randrange(N)
        f = 1 + strength * t.rng.choice([-1.5, -1, 1, 1.5])
        for k in range(run):
            c = t.get(x + k, y)
            if c[3]:
                t.set(x + k, y, (*[min(255, round(v * f)) for v in c[:3]], c[3]))
    return t


def bark(t, c):
    """A trunk's side from a seven-shade ramp: three ridges that wander as they climb, long
    grain, a few cracks and a knot."""
    edges = [0, 5, 11]
    wander = [[0, 0, 0, 0, 1, 1, 1, 1, 0, 0, 0, -1, -1, -1, 0, 0],
              [0, 0, 1, 1, 1, 0, 0, 0, 0, -1, -1, -1, 0, 0, 0, 0],
              [0, -1, -1, -1, 0, 0, 0, 1, 1, 1, 0, 0, 0, 0, 0, 0]]
    grain = field(t.rng, [(1.0, 1, 8), (0.5, 1, 4)])
    for y in range(N):
        cuts = [edges[i] + wander[i][y] for i in range(3)]
        for i, a in enumerate(cuts):
            b = cuts[(i + 1) % 3] + (N if i == 2 else 0)
            for x in range(a, b):
                k, width = x - a, b - a
                g = grain[y * N + x % N]
                if k == 0:
                    level = 0 if g < 1.05 else 1
                elif k == 1:
                    level = 5 if g > 0.75 else 4
                elif k == width - 1:
                    level = 2 if g > 0.75 else 1
                else:
                    level = 4 if g > 0.95 else (2 if g < 0.45 else 3)
                t.set(x, y, c[level])
    for x, y, n in [(2, 12, 2), (12, 3, 3), (7, 14, 2)]:
        for k in range(n):
            t.set(x + k, y, c[0] if k else c[1])
            t.set(x + k, y + 1, c[5])
    for x, y in [(1, 6), (13, 10)]:
        t.set(x, y, c[6])
    for dx, dy, level in [(0, -1, 1), (1, -1, 1), (-1, 0, 1), (0, 0, 5), (1, 0, 4), (2, 0, 0),
                          (-1, 1, 1), (0, 1, 3), (1, 1, 2), (2, 1, 0), (0, 2, 0), (1, 2, 0)]:
        t.set(7 + dx, 6 + dy, c[level])
    return t


def rings(t, wood, skin):
    """The cut end: a rim of bark, uneven growth rings and two checks from the heart."""
    wobble = noise(t.rng, 4, 4)
    speck = field(t.rng, [(1.0, 2, 1), (0.6, 1, 1)])
    for y in range(N):
        for x in range(N):
            dx, dy = x - 7.5, y - 7.5
            d = (abs(dx) ** 3 + abs(dy) ** 3) ** (1 / 3)
            s = speck[y * N + x]
            lit = dx + dy < 0
            if d > 6.5:
                if x in (0, 15) or y in (0, 15):
                    c = skin[1 if s < 0.8 else (3 if lit else 2)]
                else:
                    c = skin[(4 if s > 0.7 else 3) if lit else (1 if s < 0.8 else 2)]
            elif d > 5.6:
                c = wood[2 if lit else 1]
            else:
                r = (d + (wobble(x, y) - 0.5) * 0.9) % 2.2
                level = 2 if r < 0.6 else (3 if r < 1.2 else 4)
                if lit and level > 2:
                    level += 1
                if s > 1.25:
                    level += 1
                elif s < 0.3:
                    level -= 1
                c = wood[max(1, min(6, level))]
            t.set(x, y, c)
    for x, y, level in [(7, 7, 6), (8, 7, 2), (7, 8, 1), (8, 8, 0), (9, 6, 1), (10, 5, 2), (10, 4, 1), (6, 9, 1), (5, 10, 2)]:
        t.set(x, y, wood[level])
    return t


def boards(t, c, joints=(4, 11, 6, 13), knots=((12, 1), (2, 9))):
    """Four boards from a seven-shade ramp, each its own tone, with flowing grain, a joint,
    nails and the odd knot."""
    grain = field(t.rng, [(1.0, 8, 1), (0.6, 4, 1), (0.25, 1, 1)])
    tone = [3, 4, 3, 4]
    t.rng.shuffle(tone)
    for row, joint in enumerate(joints):
        top = row * 4
        for x in range(N):
            for k in range(3):
                g = grain[(top + k) * N + x]
                level = tone[row] + (1 if k == 0 else 0)
                if g > 1.2:
                    level += 1
                elif g < 0.65:
                    level -= 1
                t.set(x, top + k, c[max(1, min(6, level))])
            t.set(x, top + 3, c[0 if grain[(top + 3) * N + x] < 1.0 else 1])
        for k in range(3):
            t.set(joint, top + k, c[0])
            t.set(joint + 1, top + k, c[5])
        t.set(joint - 2, top + 1, c[1])
        t.set(joint - 2, top, c[6])
        t.set(joint + 3, top + 1, c[1])
    for x, y in knots:
        for dx, dy, level in [(0, 0, 1), (1, 0, 0), (2, 0, 1), (1, -1, 2), (1, 1, 5)]:
            t.set(x + dx, y + dy, c[level])
    return t
