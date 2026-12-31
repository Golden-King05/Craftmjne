"""Five Classic oaks, one a row: python3 requests/oak_wood/sheet.py"""
import os
import sys

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "studio"))

from canvas import CLEAR, N, Tile, field, quantize, scatter
from classic import pal
from classic_more import placed
from woods_sheet import render

# Bark, placed by hand: 0 the deepest furrow, 5 the lit edge of a ridge.
BARKS = [
    # thin broken furrows, quiet
    ["3431344234313432", "3431344234313432", "3421343134423431", "4321343134423421",
     "4313443124433421", "4313443143433431", "3413433143432431", "3423432143431431",
     "3424312443431342", "3434313443421342", "3434213443421343", "2434213434421343",
     "2443423434312443", "3443423434313443", "3432424334313432", "3431424334313432"],
    # wide ridges, deep furrows
    ["0344320145443201", "0344320144343201", "0343210145443201", "0244310134443210",
     "1024431034432100", "2014431024431025", "3014432014431035", "4301443201443104",
     "4301443201443204", "4320144310443204", "4420144310344300", "3420134320134430",
     "3420134320134430", "0431024430134420", "0432014431024420", "0343214443024430"],
    # short staggered plates
    ["4431243312443124", "4321143211433113", "3211432124321432", "1124443134311443",
     "4314432123124432", "4313321411443321", "3212114431443111", "1143144321321443",
     "4432143211114432", "4322132114431322", "3211311443432111", "1134431443321443",
     "3144321332211432", "4132211221443221", "4314432114432113", "4421443134321431"],
    # long wavy grain
    ["4320442104432044", "4320444204432043", "4432044204320443", "4432044304320443",
     "3443204432043204", "3443204432044204", "3044320443204432", "2044320443204431",
     "0443204443204420", "0443204320443204", "4432043204443204", "4432044320443044",
     "4320444320432044", "4320442043204443", "4432042044320443", "4432044204320442"],
    # mixed: two ridge widths, a few cross cracks
    ["1443120344431243", "1443120344431243", "1342130343421243", "0042130244321342",
     "4542130134321342", "3431244100431452", "3431244345421452", "3431234344310041",
     "2431134344312454", "2430143243312443", "1420143100312443", "1310243454213432",
     "1443243443213432", "1443120443224431", "0044120343124431", "4544130343124321"],
]
BARK_TONES = [
    ("#3b2d17", "#4b3a1f", "#5b4727", "#6b5430", "#7b6239", "#8d7344"),
    ("#2b1f0f", "#3f3019", "#564323", "#6c542e", "#80663a", "#977c49"),
    ("#37291a", "#4a3822", "#5c472b", "#6d5534", "#7e643e", "#91764b"),
    ("#33291a", "#453823", "#57472d", "#685637", "#7a6641", "#8c774f"),
    ("#352612", "#48341a", "#5b4423", "#6e542d", "#816437", "#957745"),
]
PLANK_TONES = [
    ("#5f4a26", "#7d6235", "#96773f", "#a98949", "#b89755", "#c6a664"),
    ("#4e3a1c", "#6e5329", "#8f6f39", "#a68445", "#ba9752", "#ccab63"),
    ("#584322", "#7a5e30", "#94743d", "#a88648", "#b59352", "#c2a15f"),
    ("#634c29", "#84693a", "#9e7f48", "#b09053", "#bd9e5f", "#cbae6e"),
    ("#54401f", "#73592e", "#8e6f3a", "#a28243", "#b2914e", "#c3a35e"),
]
# Each board is three rows of grain and a seam; `joints` is where each board ends.
BOARDS = [
    (["4444455444444554", "3344333333443333", "4333344443333344", "1111112111111121"], (11, 3, 13, 6)),
    (["5554445555444455", "3333222233334444", "4444443322233333", "0001100011100011"], (7, 15, 3, 11)),
    (["4445444444454444", "3333333443333333", "3344333333333443", "1121111111211111"], (12, 4, 9, 1)),
    (["4554444455544444", "4443333444443333", "3333444333334444", "2221122222112222"], (9, 1, 13, 5)),
    (["5444455544445544", "3322333333223333", "4333344223333322", "1100111111001111"], (13, 5, 10, 2)),
]
GREENS = [
    ("#27481c", "#336024", "#41772d", "#509038", "#63a746"),
    ("#1f3d15", "#2c551c", "#3b6e26", "#4b8731", "#60a13f"),
    ("#2c4a20", "#3a612a", "#497835", "#598f41", "#6da651"),
    ("#23421d", "#2f5826", "#3c6e30", "#4a843b", "#5c9b49"),
    ("#254a17", "#32631e", "#417c27", "#519531", "#68ae40"),
]
# holes, then shares of the four darker greens; then the noise layers and how many bright leaves
FOLIAGE = [
    (14, [22, 30, 24, 10], [(0.3, 4, 4), (0.7, 2, 2), (1.0, 1, 1)], 6),
    (18, [26, 26, 20, 10], [(0.5, 4, 4), (1.0, 2, 2), (0.6, 1, 1)], 8),
    (24, [18, 26, 22, 10], [(0.2, 4, 4), (0.9, 2, 2), (1.0, 1, 1)], 7),
    (10, [30, 30, 22, 8], [(0.3, 4, 4), (0.8, 2, 1), (0.9, 1, 1)], 4),
    (16, [20, 28, 24, 12], [(0.4, 4, 4), (1.0, 2, 2), (0.9, 1, 1)], 9),
]


def bark(k):
    return placed(Tile(f"oak{k}:bark"), BARKS[k], *BARK_TONES[k])


def planks(k):
    strip, joints = BOARDS[k]
    rows = []
    for board, joint in enumerate(joints):
        # Slide the grain along so no two boards match.
        shift = (board * 5 + k) % N
        for i, line in enumerate(strip):
            line = line[shift:] + line[:shift]
            if i < 3:
                line = line[:joint] + "1" + line[joint + 1:]
            rows.append(line)
    return placed(Tile(f"oak{k}:planks"), rows, *PLANK_TONES[k])


def cut(k):
    """Bark round the edge, then square rings with their corners knocked off."""
    wood, skin = pal(*PLANK_TONES[k]), pal(*BARK_TONES[k])
    t = Tile(f"oak{k}:top")
    # ring tone by distance from the middle, heart first
    ring = [[2, 3, 4, 2, 4, 3, 5], [1, 4, 5, 2, 4, 2, 4], [3, 4, 3, 4, 2, 4, 4],
            [2, 4, 4, 3, 5, 3, 4], [1, 4, 2, 4, 5, 2, 4]][k]
    for y in range(N):
        for x in range(N):
            dx, dy = int(abs(x - 7.5)), int(abs(y - 7.5))
            d = max(dx, dy)
            if d == 7:
                t.set(x, y, skin[t.rng.choice([1, 2, 2, 3])])
                continue
            level = ring[d]
            if dx == dy and d:
                level = ring[d - 1]
            if t.rng.random() < 0.18:
                level = max(1, min(5, level + t.rng.choice([-1, 1])))
            t.set(x, y, wood[level])
    return t


def leaves(k):
    holes, shares, layers, bright = FOLIAGE[k]
    greens = pal(*GREENS[k])
    t = Tile(f"oak{k}:leaves")
    quantize(t, field(t.rng, layers), [CLEAR, *greens[:4]], [holes, *shares])
    for x, y in scatter(t.rng, bright, gap=3.0):
        t.set(x, y, greens[4])
        t.set(x + 1, y, greens[3])
        t.set(x, y + 1, greens[1])
    return t


if __name__ == "__main__":
    render([(bark(k), cut(k), planks(k), leaves(k)) for k in range(5)], os.path.join(HERE, "sheet-classic.png"))
