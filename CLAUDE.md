# AI texturing branch

`claude/ai-texturing` is an orphan branch of Golden-King05/Craftmjne with its own project:
AI-assisted block-game texturing. It is not the game. Never merge it with a game branch, and
push texturing work only here.

## Handling a request

1. **Input** is a text description, a reference image, or both. **Output** is one texture or
   five options. Ask only if which of the two is unclear.
2. Read `docs/STYLE_GUIDE.md` first; its "Style choices" table wins.
3. `python3 studio/forge.py new <name> --options 1|5 --style classic|hearth`. Classic (the
   Minecraft-like style) is the default.
4. A reference: save it as `requests/<name>/reference.png` and run `forge.py look` on it. Take
   its palette family, grain size and structure. **Paint from scratch**: never load its pixels
   into a painter. Never commit it (`.gitignore` covers it); this repository is public.
5. Write one painter per option in `options.py`. Don't import a style there: `style` is handed
   in. Build on `style.T[...]` so `--style` can flip the request between the two. Five options differ in *idea* (shape,
   coverage, structure), not only in colour.
6. `forge.py sheet`, then **look at the sheet yourself** and fix what reads wrong before
   sending it. Judge the tiled view as much as the single tile.
7. Send the sheet. Record what was asked and the answer in `request.md`, and add any style
   feedback to the guide's table. `forge.py pick` the chosen number.

Run `python3 -m unittest discover -s tests` after changing `studio/`, and check that a new
test fails when what it guards is removed.

Never copy or redistribute Mojang's textures, or anyone's. Imitating a style is the job;
reproducing a particular texture is not.
