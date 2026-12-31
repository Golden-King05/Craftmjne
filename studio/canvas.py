"""The toolkit both styles are painted with: a 16x16 tile that wraps at its edges, palette
ramps, tileable noise, cell patterns and the finishing passes. See docs/TEXTURE_GUIDE.md."""
import colorsys
import math
import random

N = 16
CLEAR = (0, 0, 0, 0)


def rgb(hex_):
    h = hex_.lstrip("#")
    return (int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16), int(h[6:8], 16) if len(h) > 6 else 255)


def lum(c):
    return 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]


def mix(a, b, t):
    return tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(4))


def ramp(base, steps=6, spread=0.34, hue=0.0, warm=0.14, cool=0.66):
    """A palette from dark to light around `base`. `hue` shifts the ends: shadows lean towards
    the `cool` hue and lights towards the `warm` one (0 keeps one hue, as flat shading does).
    Shadows gain a little saturation and highlights lose some, which is what stops a ramp
    looking like the same paint with black or white mixed in."""
    r, g, b, a = rgb(base) if isinstance(base, str) else base
    h, l, s = colorsys.rgb_to_hls(r / 255, g / 255, b / 255)
    out = []
    for i in range(steps):
        t = i / (steps - 1) * 2 - 1  # -1 darkest .. 1 lightest
        target = warm if t > 0 else cool
        turn = ((target - h + 0.5) % 1.0) - 0.5
        nh = (h + turn * hue * abs(t)) % 1.0
        nl = min(0.96, max(0.04, l + t * spread / 2))
        ns = min(1.0, max(0.0, s * (1.0 - 0.18 * t)))
        cr, cg, cb = colorsys.hls_to_rgb(nh, nl, ns)
        out.append((round(cr * 255), round(cg * 255), round(cb * 255), a))
    return out


class Tile:
    def __init__(self, name, fill=CLEAR):
        self.p = [fill] * (N * N)
        self.rng = random.Random("craftmjne:" + name)

    def get(self, x, y):
        return self.p[(y % N) * N + (x % N)]

    def set(self, x, y, c):
        self.p[(y % N) * N + (x % N)] = c

    def put(self, x, y, c):
        """Like `set` but off the tile is off the tile (for things that must not wrap)."""
        if 0 <= x < N and 0 <= y < N:
            self.p[y * N + x] = c

    def alpha(self, x, y):
        return self.get(x, y)[3] if 0 <= x < N and 0 <= y < N else 0

    def each(self, f):
        for y in range(N):
            for x in range(N):
                c = f(x, y, self.get(x, y))
                if c is not None:
                    self.set(x, y, c)
        return self

    def copy(self, name="copy"):
        t = Tile(name)
        t.p = list(self.p)
        return t

    def over(self, other):
        for i, c in enumerate(other.p):
            if c[3] == 255:
                self.p[i] = c
            elif c[3]:
                self.p[i] = mix(self.p[i], (c[0], c[1], c[2], 255), c[3] / 255)
        return self


def noise(rng, cell_x, cell_y=None):
    """Value noise that wraps over the tile. `cell_x`/`cell_y` are the blob sizes in pixels
    (divisors of 16): a wide x and short y gives horizontal streaks."""
    cell_y = cell_y or cell_x
    gx, gy = N // cell_x, N // cell_y
    g = [[rng.random() for _ in range(gx)] for _ in range(gy)]

    def at(x, y):
        fx, fy = x / cell_x, y / cell_y
        ix, iy = int(fx), int(fy)
        tx, ty = fx - ix, fy - iy
        tx, ty = tx * tx * (3 - 2 * tx), ty * ty * (3 - 2 * ty)
        v = lambda i, j: g[j % gy][i % gx]
        top = v(ix, iy) + (v(ix + 1, iy) - v(ix, iy)) * tx
        bot = v(ix, iy + 1) + (v(ix + 1, iy + 1) - v(ix, iy + 1)) * tx
        return top + (bot - top) * ty

    return at


def field(rng, layers):
    """A sum of noises `[(weight, cell_x, cell_y), ...]` as a 16x16 list."""
    ns = [(w, noise(rng, cx, cy)) for w, cx, cy in layers]
    return [sum(w * n(x, y) for w, n in ns) for y in range(N) for x in range(N)]


def quantize(tile, values, palette, shares, mask=None):
    """Paints by rank rather than by value: the darkest `shares[0]` of the pixels get
    `palette[0]`, the next `shares[1]` get `palette[1]`, and so on. This fixes how much of each
    shade a texture has, whatever the noise does - the single most useful control there is."""
    idx = [i for i in range(N * N) if mask is None or mask(i % N, i // N)]
    idx.sort(key=lambda i: values[i])
    total = sum(shares)
    pos, acc = 0, 0.0
    for colour, share in zip(palette, shares):
        acc += share / total
        end = round(acc * len(idx))
        for i in idx[pos:end]:
            tile.p[i] = colour
        pos = end
    return tile


def cells(rng, cols, rows, jitter=0.7, stretch=1.0):
    """A wrapping cell pattern (stones, clods, scales): returns `[(cell, edge, dx, dy)]` per
    pixel - which cell, how far from its border, and where it sits relative to the middle."""
    seeds = []
    for j in range(rows):
        for i in range(cols):
            offset = 0.5 if j % 2 else 0.0
            seeds.append(((i + offset + (rng.random() - 0.5) * jitter + 0.5) * N / cols,
                          (j + (rng.random() - 0.5) * jitter + 0.5) * N / rows))
    out = []
    for y in range(N):
        for x in range(N):
            found = []
            for k, (sx, sy) in enumerate(seeds):
                dx = ((x + 0.5 - sx + N / 2) % N) - N / 2
                dy = ((y + 0.5 - sy + N / 2) % N) - N / 2
                found.append((math.hypot(dx / stretch, dy), k, dx, dy))
            found.sort()
            d0, k, dx, dy = found[0]
            out.append((k, found[1][0] - d0, dx, dy))
    return out


def scatter(rng, count, gap=3.0, margin=0):
    """Up to `count` points kept `gap` apart, wrapping."""
    pts = []
    for _ in range(400):
        if len(pts) >= count:
            break
        x, y = rng.randrange(margin, N - margin), rng.randrange(margin, N - margin)
        if all(math.hypot(((x - a + 8) % 16) - 8, ((y - b + 8) % 16) - 8) >= gap for a, b in pts):
            pts.append((x, y))
    return pts


def blob(rng, x, y, size):
    """A connected clump of `size` pixels grown from (x, y)."""
    got = [(x, y)]
    while len(got) < size:
        bx, by = rng.choice(got)
        dx, dy = rng.choice([(1, 0), (-1, 0), (0, 1), (0, -1)])
        p = (bx + dx, by + dy)
        if p not in got:
            got.append(p)
    return got


def outline(tile, colour=None, darken=0.45, diagonal=False):
    """A one-pixel rim round everything opaque, on the clear pixels. Without a `colour` each
    rim pixel is a darkened copy of what it borders, which reads softer than black."""
    src = list(tile.p)
    steps = [(1, 0), (-1, 0), (0, 1), (0, -1)]
    if diagonal:
        steps += [(1, 1), (-1, -1), (1, -1), (-1, 1)]
    for y in range(N):
        for x in range(N):
            if src[y * N + x][3]:
                continue
            near = [src[(y + dy) * N + x + dx] for dx, dy in steps if 0 <= x + dx < N and 0 <= y + dy < N and src[(y + dy) * N + x + dx][3]]
            if near:
                if colour:
                    tile.set(x, y, colour)
                else:
                    c = min(near, key=lum)
                    tile.set(x, y, mix(c, (20, 12, 28, 255), 1 - darken))
    return tile


def rim_light(tile, light=0.28, shade=0.30, warm=(255, 236, 200, 255), cool=(40, 30, 80, 255)):
    """Lights the top-left edges of every opaque shape and shades the bottom-right ones."""
    src = list(tile.p)

    def solid(x, y):
        return 0 <= x < N and 0 <= y < N and src[y * N + x][3] > 0

    for y in range(N):
        for x in range(N):
            c = src[y * N + x]
            if not c[3]:
                continue
            if not solid(x - 1, y) or not solid(x, y - 1):
                tile.set(x, y, (*mix(c, warm, light)[:3], c[3]))
            elif not solid(x + 1, y) or not solid(x, y + 1):
                tile.set(x, y, (*mix(c, cool, shade)[:3], c[3]))
    return tile


def from_art(tile, rows, colours, dx=0, dy=0):
    """Stamps hand-drawn rows: each character looks up a colour; '.' and ' ' are clear."""
    for y, row in enumerate(rows):
        for x, ch in enumerate(row):
            if ch not in ". ":
                tile.put(x + dx, y + dy, colours[ch])
    return tile
