"""A tiny PNG reader and writer (8-bit), so the studio needs nothing installed."""
import struct
import zlib


def write(path, width, height, pixels):
    """pixels: flat list of (r, g, b, a) tuples, row by row."""
    raw = bytearray()
    for y in range(height):
        raw.append(0)
        for x in range(width):
            raw.extend(pixels[y * width + x])

    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))

    with open(path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n")
        f.write(chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)))
        f.write(chunk(b"IDAT", zlib.compress(bytes(raw), 9)))
        f.write(chunk(b"IEND", b""))


def read(path):
    """Returns (width, height, pixels). Handles grey, RGB, palette and RGBA, no interlacing."""
    with open(path, "rb") as f:
        data = f.read()
    pos, idat, palette, alpha = 8, b"", None, b""
    while pos < len(data):
        length, = struct.unpack(">I", data[pos:pos + 4])
        tag, body = data[pos + 4:pos + 8], data[pos + 8:pos + 8 + length]
        if tag == b"IHDR":
            width, height, depth, kind = struct.unpack(">IIBB", body[:10])
        elif tag == b"PLTE":
            palette = [tuple(body[i:i + 3]) for i in range(0, len(body), 3)]
        elif tag == b"tRNS":
            alpha = body
        elif tag == b"IDAT":
            idat += body
        pos += 12 + length
    raw = zlib.decompress(idat)
    channels = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[kind]
    bits = channels * depth
    stride, step = (width * bits + 7) // 8, max(1, bits // 8)
    out, prev, i = [], bytearray(stride), 0
    for _ in range(height):
        mode, line = raw[i], bytearray(raw[i + 1:i + 1 + stride])
        i += 1 + stride
        for x in range(stride):
            a = line[x - step] if x >= step else 0
            b, c = prev[x], prev[x - step] if x >= step else 0
            if mode == 1:
                line[x] = (line[x] + a) & 255
            elif mode == 2:
                line[x] = (line[x] + b) & 255
            elif mode == 3:
                line[x] = (line[x] + (a + b) // 2) & 255
            elif mode == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        prev = line
        for x in range(width):
            if depth == 8:
                px = line[x * channels:(x + 1) * channels]
            else:
                byte = line[(x * depth) // 8]
                px = [(byte >> (8 - depth - (x * depth) % 8)) & ((1 << depth) - 1)]
            # grey and RGB files may name one colour as see-through
            keyed = kind in (0, 2) and alpha and list(px) == [alpha[i + 1] for i in range(0, len(alpha), 2)]
            if kind == 0 and depth < 8:
                px = [px[0] * (255 // ((1 << depth) - 1))]  # 0..1, 0..3 or 0..15 up to 0..255
            if keyed:
                out.append((0, 0, 0, 0))
            elif kind == 6:
                out.append(tuple(px))
            elif kind == 2:
                out.append((*px, 255))
            elif kind == 3:
                out.append((*palette[px[0]], alpha[px[0]] if px[0] < len(alpha) else 255))
            elif kind == 4:
                out.append((px[0], px[0], px[0], px[1]))
            else:
                out.append((px[0], px[0], px[0], 255))
    return width, height, out
