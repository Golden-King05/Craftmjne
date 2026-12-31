# AI texturing

Original 16x16 block-game textures, made by asking an AI. This branch is its own project: it
shares no history with the game on the other branches, so never merge the two.

**All art is painted from scratch.** The aim is to reproduce a *style*. Nothing of Mojang's,
or anyone else's, is copied or shipped.

## Asking for a texture

In a Claude Code session on this branch, say what you want, and optionally send a picture:

- "a mossy cobblestone, give me five options"
- "one texture: rusty iron block, in the Hearth style"

Any request can be flipped between the two styles ("show me those in Hearth"): **classic** is
the Minecraft-like one, **hearth** the owner's own.

You get a numbered sheet (each option big, tiled and on a cube). Say which number, or what to
change. The pick lands in `textures/`.

## By hand

```bash
python3 studio/forge.py new <request> [--options 1|5] [--style classic|hearth]
python3 studio/forge.py look <reference.png>
python3 studio/forge.py sheet <request> [--style classic|hearth|both]
python3 studio/forge.py pick <request> <number> [--style classic|hearth] [--as <name>]
python3 -m unittest discover -s tests
```

Needs Python 3 and nothing else.

## Layout

| Folder | Holds |
|---|---|
| `studio/` | the painting toolkit, the two styles and `forge.py` |
| `requests/<name>/` | what was asked, the painters for each option, the sheet |
| `textures/<style>/` | the picked results |
| `docs/STYLE_GUIDE.md` | how each style is built, and every piece of feedback |

## Limits

16x16 only. References must be non-interlaced PNGs. The copy check refuses a result that is
mostly the same pixels as its reference (also turned or mirrored). It can't judge recoloured
or redrawn copies, so that rule is still ours to keep.
