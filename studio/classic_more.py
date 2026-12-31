"""More Classic blocks. Structured ones are placed by hand, one digit a pixel (0 darkest);
grainy ones come from noise. All layouts are our own."""
from canvas import N, field, quantize, ramp, rgb
from classic import T, pal, texture


def placed(t, rows, *hexes):
    tones = pal(*hexes)
    assert len(rows) == N and all(len(r) == N for r in rows)
    for y, row in enumerate(rows):
        for x, ch in enumerate(row):
            t.set(x, y, tones[int(ch, 36)])
    return t


STONE_TONES = ("#4f4f4f", "#636363", "#767676", "#878787", "#989898", "#ababab")
STONE_BRICKS = [
    "5555554055555540",
    "5433343054433430",
    "4332332053323320",
    "4333323043332320",
    "4323333042333330",
    "4332232143323220",
    "3221221132212210",
    "0000000000000000",
    "5540555555405555",
    "4330544333305443",
    "3320532332205333",
    "3320433323204332",
    "3330423333304233",
    "3220433223214332",
    "2210322122113221",
    "0000000000000000",
]


@texture("stone_bricks")
def stone_bricks(t):
    return placed(t, STONE_BRICKS, *STONE_TONES)


@texture("mossy_stone_bricks")
def mossy_stone_bricks(t):
    stone_bricks(t)
    green = pal("#2f3d27", "#3b4d2e", "#4b6338", "#5c7a43", "#6f9150", "#86a862")
    # Moss spreading out of the joints, keeping the depth of the brick under it.
    for x, y, r in [(1, 8, 3.6), (7, 7, 2.6), (13, 14, 3.4), (9, 0, 2.2), (15, 3, 2.0)]:
        for py in range(N):
            for px in range(N):
                d = ((((px - x + 8) % N) - 8) ** 2 + (((py - y + 8) % N) - 8) ** 2) ** 0.5
                if d < r - 1 or (d < r and t.rng.random() < 0.55):
                    t.set(px, py, green[int(STONE_BRICKS[py][px])])
    return t


@texture("sandstone")
def sandstone(t):
    return placed(t, [
        "6666666666666666", "5555455554555545", "4445444454444454", "2222222222222222",
        "4434443444434443", "4444434444344444", "3443444443444344", "4444344444443444",
        "2232223222322232", "4444443444444434", "3444444443444444", "4434444444443444",
        "4444443444344444", "3344333443344333", "1111111111111111", "2222122221222212",
    ], "#8f7b4c", "#a8925c", "#bda86e", "#cfbd82", "#dacb93", "#e4d7a3", "#efe5b8")


@texture("iron_block")
def iron_block(t):
    return placed(t, [
        "6666666666666665", "6444444444444442", "6433333333333432", "6445555555555442",
        "6423333333333232", "6434444444444432", "6445555555555442", "6423333333333232",
        "6434444444444432", "6445555555555442", "6423333333333232", "6434444444444432",
        "6445555555555442", "6423333333333232", "6444444444444442", "5222222222222221",
    ], "#6f6f6f", "#8f8f8f", "#a8a8a8", "#bdbdbd", "#d0d0d0", "#e2e2e2", "#f4f4f4")


def gems(t, spots, dark, mid, light, glint):
    """Gem chips set into Classic stone, each with a shadow under and to the right."""
    t.p = T["stone"]().p
    shapes = [[(0, 0, 3), (1, 0, 2), (0, 1, 2), (1, 1, 1), (2, 1, 1)],
              [(1, 0, 3), (0, 1, 2), (1, 1, 2), (2, 1, 1), (1, 2, 1)],
              [(0, 0, 2), (1, 0, 3), (2, 0, 1), (1, 1, 1)]]
    tones = [rgb(c) for c in (dark, mid, light, glint)]
    for x, y, which in spots:
        own = {(x + dx, y + dy) for dx, dy, _ in shapes[which]}
        for px, py in own:
            for q in ((px + 1, py), (px, py + 1)):
                if q not in own:
                    t.set(*q, rgb("#4d4d4d"))
        for dx, dy, level in shapes[which]:
            t.set(x + dx, y + dy, tones[level])
    return t


SPOTS = [(2, 2, 0), (10, 1, 1), (6, 6, 2), (12, 8, 0), (1, 10, 1), (8, 12, 0)]


@texture("gold_ore")
def gold_ore(t):
    return gems(t, SPOTS, "#a8741a", "#d9a32a", "#f7d448", "#fff3a8")


@texture("aqua_ore")
def aqua_ore(t):
    return gems(t, [(3, 1, 1), (11, 3, 0), (5, 7, 0), (12, 11, 2), (2, 12, 2), (8, 9, 1)], "#1c7f86", "#2fb6b8", "#6fe2dc", "#d6fffa")


@texture("red_rock")
def red_rock(t):
    v = field(t.rng, [(0.6, 4, 4), (1.0, 2, 2), (0.9, 2, 1), (0.6, 1, 1)])
    return quantize(t, v, pal("#3d1717", "#521f1f", "#682827", "#7a3231", "#8e4341", "#a45a55"), [10, 18, 28, 24, 13, 7])


@texture("glass_rock")
def glass_rock(t):
    return placed(t, [
        "1111012111110111", "1223101111012101", "1232110110122100", "0121111001121011",
        "1011112211011112", "1101123321101121", "1111012211110110", "2110001111101101",
        "3211101100112211", "1211111011123321", "0110112101112210", "1001123210011101",
        "1111012321101101", "1221101210111112", "1232100101122011", "0121011111012101",
    ], "#0e0b16", "#181322", "#2a2140", "#4a3a6e")


@texture("bookshelf")
def bookshelf(t):
    wood = pal("#5a4324", "#74592f", "#98773f", "#b8945a")
    for y in range(N):
        for x in range(N):
            t.set(x, y, wood[0])
    for top in (0, 8):
        for x in range(N):
            t.set(x, top, wood[3])
            t.set(x, top + 7, wood[1])
    spines = [("#8a2f2a", "#b54a40"), ("#2f5a3c", "#478257"), ("#2d4478", "#456aa8"), ("#8a6a24", "#bd9638"), ("#5e3766", "#85528f")]
    for top, books in [(1, [(0, 2, 0, 0), (2, 1, 3, 1), (3, 2, 2, 0), (6, 2, 1, 1), (8, 1, 4, 0), (9, 2, 0, 0), (12, 2, 3, 1), (14, 2, 2, 0)]),
                       (9, [(0, 1, 1, 0), (1, 2, 2, 0), (4, 2, 4, 1), (6, 1, 3, 0), (7, 2, 0, 0), (10, 2, 1, 0), (12, 1, 2, 1), (13, 2, 0, 0)])]:
        for x, width, colour, short in books:
            dark, light = (rgb(c) for c in spines[colour])
            for y in range(top + short, top + 6):
                for i in range(width):
                    t.set(x + i, y, light if i == 0 else dark)
            t.set(x, top + short + 1, rgb("#d8c890"))
    return t


@texture("wool")
def wool(t):
    v = field(t.rng, [(0.5, 4, 4), (1.0, 2, 2), (0.5, 1, 1)])
    quantize(t, v, pal("#cfcfcf", "#dcdcdc", "#e8e8e8", "#f2f2f2"), [14, 34, 36, 16])
    for y in range(1, N, 4):
        for x in range((y // 4) % 2 * 2, N, 4):
            t.set(x, y, rgb("#bfbfbf"))
            t.set(x + 1, y + 1, rgb("#c8c8c8"))
    return t


@texture("hay")
def hay(t):
    v = field(t.rng, [(1.0, 1, 8), (0.7, 1, 4), (0.3, 1, 1)])
    quantize(t, v, pal("#8a6a14", "#a8841c", "#c4a128", "#dcbc38", "#efd456"), [10, 22, 34, 22, 12])
    for y in (3, 12):
        for x in range(N):
            t.set(x, y, rgb("#8c3a24") if x % 3 else rgb("#a84a2c"))
            t.set(x, y + 1, rgb("#6a2a1a"))
    return t


SHOWCASE = ["cobblestone", "stone_bricks", "mossy_stone_bricks", "sandstone", "iron_block", "gold_ore",
            "aqua_ore", "red_rock", "glass_rock", "bookshelf", "wool", "hay"]
