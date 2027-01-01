"""Contact sheets: each texture big, tiled 3x3 (to catch seams and repeats) and on a cube."""
import png
from canvas import N, mix

BG = (28, 30, 36, 255)


class Sheet:
    def __init__(self, w, h):
        self.w, self.h, self.p = w, h, [BG] * (w * h)

    def px(self, x, y, c):
        if 0 <= x < self.w and 0 <= y < self.h and c[3]:
            i = y * self.w + x
            self.p[i] = c if c[3] == 255 else mix(self.p[i], (*c[:3], 255), c[3] / 255)

    def blit(self, tile, x0, y0, scale, checker=True):
        for y in range(N):
            for x in range(N):
                c = tile.get(x, y)
                for j in range(scale):
                    for i in range(scale):
                        if checker and c[3] < 255:
                            self.px(x0 + x * scale + i, y0 + y * scale + j, (52, 54, 62, 255) if ((x + y) % 2) else (40, 42, 50, 255))
                        self.px(x0 + x * scale + i, y0 + y * scale + j, c)

    def cube(self, top, side, x0, y0, scale=2, right=None):
        """An isometric cube 2*16*scale wide."""
        s = scale
        for u in range(N * s):
            for v in range(N * s):
                c = top.get(u // s, v // s)
                self.px(x0 + u - v + N * s, y0 + (u + v) // 2, c)
                for face, shade, sx in ((side, 0.78, 0), (right or side, 0.6, 1)):
                    c = face.get(u // s, v // s)
                    if c[3]:
                        c = (round(c[0] * shade), round(c[1] * shade), round(c[2] * shade), c[3])
                    xx = x0 + u + (N * s if sx else 0)
                    yy = y0 + v + N * s // 2 + (N * s // 2 - u // 2 if sx else u // 2)
                    self.px(xx, yy, c)

    def save(self, path):
        png.write(path, self.w, self.h, self.p)


def tinted(tile, tint):
    t = tile.copy()
    t.p = [(c[0] * tint[0] // 255, c[1] * tint[1] // 255, c[2] * tint[2] // 255, c[3]) for c in t.p]
    return t


def sheet(tiles, path, columns=4, label=None, tops=None):
    """tiles: list of (name, Tile, kind) with kind 'block' (tiled + cube) or 'flat'."""
    cw, ch = 8 * N + 6 + 3 * N * 3 + 6 + 64 + 18, 8 * N + 14
    rows = (len(tiles) + columns - 1) // columns
    s = Sheet(cw * columns + 10, ch * rows + 10)
    for k, (name, tile, kind) in enumerate(tiles):
        x, y = 10 + (k % columns) * cw, 10 + (k // columns) * ch
        s.blit(tile, x, y, 8)
        ox = x + 8 * N + 6
        if kind == "block":
            for j in range(3):
                for i in range(3):
                    s.blit(tile, ox + i * N * 3, y + j * N * 3, 3, checker=False)
            s.cube((tops or {}).get(name, tile), tile, ox + 3 * N * 3 + 6, y + 30)
        else:
            # Flat art at game sizes, on two grounds.
            for i, sc in enumerate((2, 3, 4)):
                s.blit(tile, ox + i * 62, y + 4, sc)
    s.save(path)
