"""A searchable page of every block shape the game has, to pick a starting point from.

    python3 studio/catalog.py <.../assets/minecraft/textures>

reference/blocks.html: one grey picture a shape (moss, mortar and ore flecks left in colour),
with every texture that is that shape. It is the game's art: never committed, never published.
"""
import base64
import html
import os
import sys
import tempfile

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import accents
import png
import shapes
from canvas import N, lum

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def entries(textures):
    """[(names, pixels)]: one a shape, the families first and then the ones of a kind."""
    folder = os.path.join(textures, "block")
    pixels = {}
    for file in sorted(os.listdir(folder)):
        if file.endswith(".png"):
            w, h, p = png.read(os.path.join(folder, file))
            if w == N and h >= N and any(c[3] for c in p[:N * N]):
                pixels[file[:-4]] = p[:N * N]
    found = {n: s for n, p in pixels.items() if (s := shapes.shape_of(p))}
    groups = shapes.families(found)
    grouped = {n for g in groups for n in g}
    groups += [[n] for n in sorted(pixels) if n not in grouped]
    parts = {name: (base, how) for name, base, how, _ in accents.ACCENTS}
    out = []
    for group in sorted(groups, key=lambda g: g[0]):
        first = next((n for n in group if n in parts), group[0])
        p = pixels[first]
        if first in parts:
            base, how = parts[first]
            p = accents.picture(p, accents.mask(p, pixels.get(base) if base else None, how)).p
        else:
            p = [(round(lum(c)),) * 3 + (c[3],) for c in p]
        out.append(([first] + [n for n in group if n != first], p))
    return out


def data_uri(pixels):
    with tempfile.NamedTemporaryFile(suffix=".png", delete=False) as f:
        path = f.name
    png.write(path, N, N, pixels)
    with open(path, "rb") as f:
        data = base64.b64encode(f.read()).decode()
    os.unlink(path)
    return "data:image/png;base64," + data


def page(found):
    cards = []
    for names, p in found:
        words = " ".join(names)
        more = f"<details><summary>+{len(names) - 1} more</summary>{html.escape(', '.join(names[1:]))}</details>" if len(names) > 1 else ""
        cards.append(f"<div class=c data-n='{html.escape(words.replace('_', ' '))} {html.escape(words)}'><img src='{data_uri(p)}' alt=''>"
                     f"<b>{html.escape(names[0].replace('_', ' '))}</b>{more}</div>")
    return ("<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'>"
            "<title>Block shapes</title><style>body{background:#1c1e24;color:#eee;font:13px system-ui;margin:0 16px 16px}"
            "header{position:sticky;top:0;background:#1c1e24;padding:12px 0}input{font:16px system-ui;width:100%;max-width:360px;padding:8px}"
            "main{display:grid;grid-template-columns:repeat(auto-fill,minmax(112px,1fr));gap:10px}"
            ".c{background:#262932;border-radius:6px;padding:8px;text-align:center;overflow-wrap:anywhere}"
            "img{width:96px;height:96px;image-rendering:pixelated;display:block;margin:0 auto 6px}details{color:#aab;font-size:11px}</style>"
            f"<header><input id=q placeholder='Search, e.g. brick, planks, ore'> <span id=n>{len(found)} shapes</span></header><main>"
            + "".join(cards) +
            "</main><script>q.oninput=()=>{let w=q.value.toLowerCase(),k=0;for(const c of document.querySelectorAll('.c'))"
            "{let s=c.dataset.n.includes(w);c.hidden=!s;k+=s}n.textContent=k+' shapes'}</script>")


def write(textures, root=ROOT):
    found = entries(textures)
    os.makedirs(os.path.join(root, "reference"), exist_ok=True)
    out = os.path.join(root, "reference", "blocks.html")
    with open(out, "w") as f:
        f.write(page(found))
    return out, len(found)


if __name__ == "__main__":
    print(*write(sys.argv[1]))
