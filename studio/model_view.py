"""Draws a Minecraft block model (boxes with a texture on each face) so it can be looked at
without the game. Element rotation is handled about the x or y axis, without rescaling."""
import math

from canvas import N

SHADE = {"up": 1.0, "down": 0.5, "north": 0.8, "south": 0.8, "east": 0.62, "west": 0.62}


def _corners(face, a, b):
    """(where u=0 v=0 is, the way u runs, the way v runs), as the game lays a texture on a face."""
    (x0, y0, z0), (x1, y1, z1) = a, b
    return {
        "north": ((x1, y1, z0), (x0 - x1, 0, 0), (0, y0 - y1, 0)),
        "south": ((x0, y1, z1), (x1 - x0, 0, 0), (0, y0 - y1, 0)),
        "west": ((x0, y1, z0), (0, 0, z1 - z0), (0, y0 - y1, 0)),
        "east": ((x1, y1, z1), (0, 0, z0 - z1), (0, y0 - y1, 0)),
        "up": ((x0, y1, z0), (x1 - x0, 0, 0), (0, 0, z1 - z0)),
        "down": ((x0, y0, z1), (x1 - x0, 0, 0), (0, 0, z0 - z1)),
    }[face]


def _turned(point, rotation, shift):
    """The point turned about the element's axis, as the game turns it."""
    ox, oy, oz = rotation["origin"]
    ox += shift
    x, y, z = point[0] - ox, point[1] - oy, point[2] - oz
    a = math.radians(rotation["angle"])
    c, s = math.cos(a), math.sin(a)
    if rotation["axis"] == "y":
        x, z = x * c + z * s, z * c - x * s
    elif rotation["axis"] == "x":
        y, z = y * c - z * s, z * c + y * s
    else:
        raise ValueError("only x and y rotations are drawn")
    return [x + ox, y + oy, z + oz]


def render(sheet, models, textures, cx, cy, scale, yaw, pitch=30):
    """`models` is [(model dict, x offset in sixteenths)], `textures` {name: Tile}. The camera
    looks from `yaw` degrees round (0 is the north, front, side) and `pitch` degrees up."""
    ya, pa = math.radians(yaw), math.radians(pitch)
    depth = {}

    def project(p):
        x, y, z = p[0] - 16, p[1] - 8, p[2] - 8
        # turn round the upright, then tip toward the eye
        rx, rz = x * math.cos(ya) - z * math.sin(ya), x * math.sin(ya) + z * math.cos(ya)
        up, far = y * math.cos(pa) + rz * math.sin(pa), rz * math.cos(pa) - y * math.sin(pa)
        return cx - rx * scale, cy - up * scale, far

    for model, shift in models:
        for element in model["elements"]:
            a = [v + (shift if i == 0 else 0) for i, v in enumerate(element["from"])]
            b = [v + (shift if i == 0 else 0) for i, v in enumerate(element["to"])]
            for face, data in element["faces"].items():
                tile = textures[model["textures"][data["texture"][1:]].split("/")[-1]]
                u0, v0, u1, v1 = data["uv"]
                origin, du, dv = _corners(face, a, b)
                across = max(2, int(math.dist((0, 0, 0), du) * scale * 2))
                down = max(2, int(math.dist((0, 0, 0), dv) * scale * 2))
                for j in range(down):
                    t = (j + 0.5) / down
                    for i in range(across):
                        s = (i + 0.5) / across
                        point = [origin[k] + du[k] * s + dv[k] * t for k in range(3)]
                        if "rotation" in element:
                            point = _turned(point, element["rotation"], shift)
                        c = tile.get(min(N - 1, int(u0 + (u1 - u0) * s)), min(N - 1, int(v0 + (v1 - v0) * t)))
                        if not c[3]:
                            continue
                        sx, sy, far = project(point)
                        key = (int(sx), int(sy))
                        if far < depth.get(key, 1e9):
                            depth[key] = far
                            sheet.px(*key, tuple(round(v * SHADE[face]) for v in c[:3]) + (255,))
