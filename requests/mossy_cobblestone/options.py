"""Five mossy cobblestones: the style's cobblestone with moss grown over it five ways."""
from canvas import lum, rgb

MOSS = [rgb(h) for h in ("#34462a", "#445a34", "#55703e", "#67854a", "#7c9a58")]


# Moss takes over the stones rather than sitting on them: a pixel under moss swaps its grey
# for the green of the same depth, so every stone keeps its shape and shading.
# Darkest to lightest. Hearth's lean cool in shadow and warm in light, like the rest of it.
GREENS = [rgb(h) for h in {
    "classic": ("#2f3d27", "#3b4d2e", "#4b6338", "#5c7a43", "#6f9150", "#86a862"),
    "hearth": ("#26382f", "#34492f", "#476033", "#5c7a39", "#769343", "#9aab55"),
}[style.__name__]]


def moss(patches, edge=0.35):
    """`patches` are (x, y, radius). The rim of each is ragged: `edge` of its pixels drop out."""
    t = style.T["cobblestone"]()
    # A pixel's depth is where its brightness ranks among the stone's own, 0 to 5.
    shades = sorted({lum(c) for c in t.p})
    depth = [round(shades.index(lum(c)) * 5 / (len(shades) - 1)) for c in t.p]
    for x in range(16):
        for y in range(16):
            for cx, cy, r in patches:
                d = (((x - cx + 8) % 16 - 8) ** 2 + ((y - cy + 8) % 16 - 8) ** 2) ** 0.5
                if d < r - 1 or (d < r and t.rng.random() > edge):
                    level = depth[y * 16 + x]
                    # A few brighter and darker leaves inside the moss.
                    roll = t.rng.random()
                    level += 1 if roll < 0.14 else (-1 if roll > 0.88 else 0)
                    t.set(x, y, GREENS[max(0, min(5, level))])
                    break
    return t


def light():
    return moss([(3, 4, 3.2), (11, 11, 3.0), (13, 2, 2.0)])


def patchy():
    return moss([(2, 3, 4.6), (10, 9, 4.4), (5, 13, 2.8), (13, 1, 2.6)])


def heavy():
    return moss([(3, 2, 5.6), (12, 7, 5.4), (5, 11, 5.0), (14, 15, 3.6)], 0.5)


def bottom():
    return moss([(2, 14, 4.6), (7, 15, 3.6), (12, 13, 5.0), (15, 15, 3.0)])


def freckled():
    return moss([(2, 2, 2.0), (9, 4, 1.8), (14, 8, 2.1), (5, 9, 2.0), (11, 13, 2.2), (1, 13, 1.7), (7, 0, 1.6)], 0.6)


OPTIONS = [("a little moss", light), ("patchy", patchy), ("mostly overgrown", heavy),
           ("mossier towards the bottom", bottom), ("freckled", freckled)]
