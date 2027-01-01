"""Builds palettes/ from a copy of the game's textures. Colours and their shares only: where a
pixel sits is the texture itself, and none of that is kept.

    python3 studio/extract_palettes.py <.../assets/minecraft/textures> <version>

palettes/textures.json   every block and item texture: its colours, darkest first
palettes/materials.json  the same, gathered by material (what to reach for when building)
palettes/index.html      the materials as swatches, to look through
"""
import html
import json
import os
import sys
from collections import Counter

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import png
from canvas import lum

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "palettes")
MOST = 16  # a material keeps at most this many colours, the most used ones

WOODS = "oak spruce birch jungle acacia dark_oak mangrove cherry pale_oak poplar bamboo crimson warped".split()
DYES = "white light_gray gray black brown red orange yellow lime green cyan light_blue blue purple magenta pink".split()


def same(*names):
    return {n: [n] for n in names}


def materials():
    """{category: {material: [textures that are that material and little else]}}. A name without
    a folder is a block texture. Add a material here and run the extractor again."""
    wood, bark, stripped, leaves = {}, {}, {}, {}
    for w in WOODS:
        stem = "stem" if w in ("crimson", "warped") else "log"
        log = "bamboo_block" if w == "bamboo" else f"{w}_{stem}"
        wood[w] = [f"{w}_planks"]
        bark[w] = [log]
        stripped[w] = [f"stripped_{log}", f"stripped_{log}_top"]
        if w not in ("bamboo", "crimson", "warped"):  # these three have no leaf block
            leaves[w] = [f"{w}_leaves"]
    leaves["poplar"] = ["red_poplar_leaves"]
    for colour in ("red", "orange", "yellow"):
        leaves[f"poplar_{colour}"] = [f"{colour}_poplar_leaves"]

    stone = same("stone", "cobblestone", "smooth_stone", "granite", "diorite", "andesite", "tuff", "calcite",
                 "netherrack", "end_stone", "obsidian", "crying_obsidian", "bedrock", "prismarine", "dark_prismarine",
                 "bricks", "mud_bricks", "resin_bricks", "nether_bricks", "red_nether_bricks", "cinnabar", "sulfur", "terracotta")
    stone.update({"deepslate": ["deepslate", "deepslate_top"], "dripstone": ["dripstone_block"],
                  "basalt": ["basalt_side", "basalt_top"], "blackstone": ["blackstone", "blackstone_top"],
                  "sandstone": ["sandstone", "sandstone_top", "sandstone_bottom"],
                  "red_sandstone": ["red_sandstone", "red_sandstone_top", "red_sandstone_bottom"],
                  "purpur": ["purpur_block", "purpur_pillar_side"],
                  "quartz": ["quartz_block_side", "quartz_block_top", "quartz_block_bottom"],
                  "mossy_stone": ["mossy_cobblestone", "mossy_stone_bricks"]})

    ground = same("dirt", "coarse_dirt", "rooted_dirt", "sand", "red_sand", "gravel", "clay", "mud", "packed_mud",
                  "soul_sand", "soul_soil", "snow", "ice", "packed_ice", "blue_ice", "moss_block", "pale_moss_block",
                  "sculk", "magma")
    ground.update({"podzol": ["podzol_top"], "mycelium": ["mycelium_top"], "grass_tinted_grey": ["grass_block_top"],
                   "crimson_nylium": ["crimson_nylium"], "warped_nylium": ["warped_nylium"]})

    mineral = {m: [f"{m}_block", f"item/{i}"] for m, i in (
        ("iron", "iron_ingot"), ("gold", "gold_ingot"), ("diamond", "diamond"), ("emerald", "emerald"),
        ("lapis", "lapis_lazuli"), ("redstone", "redstone"), ("coal", "coal"), ("netherite", "netherite_ingot"))}
    mineral.update({
        "amethyst": ["amethyst_block", "item/amethyst_shard"], "resin": ["resin_block", "item/resin_brick"],
        "raw_iron": ["raw_iron_block", "item/raw_iron"], "raw_gold": ["raw_gold_block", "item/raw_gold"],
        "raw_copper": ["raw_copper_block", "item/raw_copper"], "copper": ["copper_block", "item/copper_ingot"],
        "copper_exposed": ["exposed_copper"], "copper_weathered": ["weathered_copper"], "copper_oxidized": ["oxidized_copper"],
    })

    nature = same("honeycomb_block", "slime_block", "sponge", "wet_sponge", "nether_wart_block", "warped_wart_block",
                  "shroomlight", "glowstone", "brown_mushroom_block", "red_mushroom_block", "mushroom_stem")
    nature.update({"bone": ["bone_block_side", "bone_block_top"], "hay": ["hay_block_side", "hay_block_top"],
                   "cactus": ["cactus_side", "cactus_top"], "pumpkin": ["pumpkin_side", "pumpkin_top"],
                   "melon": ["melon_side", "melon_top"], "dried_kelp": ["dried_kelp_side", "dried_kelp_top"],
                   "sea_lantern": ["sea_lantern"]})
    nature.update({f"{c}_coral": [f"{c}_coral_block"] for c in ("tube", "brain", "bubble", "fire", "horn")})
    nature.update({f"{c}_froglight": [f"{c}_froglight_side", f"{c}_froglight_top"] for c in ("ochre", "verdant", "pearlescent")})

    groups = {"wood": wood, "bark": bark, "stripped": stripped, "leaves": leaves, "stone": stone,
              "ground": ground, "mineral": mineral, "nature": nature}
    for kind in ("wool", "concrete", "concrete_powder", "terracotta", "stained_glass"):
        groups[kind] = {c: [f"{c}_{kind}"] for c in DYES}
    return groups


# An ore's own colours are the ones its host rock doesn't have.
ORES = {m: (f"{m}_ore", "stone") for m in ("coal", "iron", "copper", "gold", "redstone", "emerald", "lapis", "diamond")}
ORES.update({f"deepslate_{m}": (f"deepslate_{m}_ore", "deepslate") for m in ("coal", "iron", "copper", "gold", "redstone", "emerald", "lapis", "diamond")})
ORES.update({"nether_quartz": ("nether_quartz_ore", "netherrack"), "nether_gold": ("nether_gold_ore", "netherrack")})


def colours_of(path):
    _, _, pixels = png.read(path)
    return Counter("#%02x%02x%02x" % c[:3] for c in pixels if c[3])


def brightness(h):
    return lum(tuple(int(h[i:i + 2], 16) for i in (1, 3, 5)))


def entry(count, sources, most=MOST):
    """Colours darkest first with each one's share in percent."""
    total = sum(count.values())
    kept = sorted((c for c, _ in count.most_common(most)), key=brightness)
    return {"colours": kept, "shares": [round(100 * count[c] / total, 1) for c in kept], "from": sources}


def extract(textures, version):
    every = {}
    for folder in ("block", "item"):
        for name in sorted(os.listdir(os.path.join(textures, folder))):
            if name.endswith(".png"):
                count = colours_of(os.path.join(textures, folder, name))
                if count:
                    every[f"{folder}/{name[:-4]}"] = count
    full = lambda n: n if "/" in n else "block/" + n
    out, missing = {}, []
    for category, group in materials().items():
        for name, sources in group.items():
            found = [full(s) for s in sources if full(s) in every]
            missing += [full(s) for s in sources if full(s) not in every]
            if found:
                # each source counts the same, however many frames it has
                count = Counter()
                for s in found:
                    total = sum(every[s].values())
                    for c, n in every[s].items():
                        count[c] += n / total
                out.setdefault(category, {})[name] = entry(count, found)
    for name, (ore, rock) in ORES.items():
        own = Counter({c: n for c, n in every[full(ore)].items() if c not in every[full(rock)]})
        if own:
            out.setdefault("ore_accent", {})[name] = entry(own, [full(ore)])
    index = {k: sorted(v, key=brightness) for k, v in every.items()}
    return {"version": version, "materials": out}, {"version": version, "textures": index}, missing


def page(data):
    parts = [f"<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width'><title>Material palettes</title>"
             "<style>body{background:#1c1e24;color:#eee;font:14px system-ui;margin:16px}h2{margin:24px 0 8px}"
             ".r{display:flex;align-items:center;gap:8px;margin:3px 0}.n{width:150px}.s{display:flex;flex-wrap:wrap}"
             "button{width:26px;height:26px;border:0;cursor:pointer}#t{position:fixed;right:12px;top:12px;background:#000;padding:6px 10px}</style>"
             f"<h1>Material palettes, {html.escape(data['version'])}</h1><p>Click a colour to copy it.</p><div id=t>dark to light</div>"]
    for category, group in data["materials"].items():
        parts.append(f"<h2>{category.replace('_', ' ')}</h2>")
        for name, e in group.items():
            swatches = "".join(f"<button style=background:{c} title={c} data-c={c}></button>" for c in e["colours"])
            parts.append(f"<div class=r><span class=n>{name.replace('_', ' ')}</span><span class=s>{swatches}</span></div>")
    parts.append("<script>onclick=e=>{let c=e.target.dataset.c;if(c){navigator.clipboard&&navigator.clipboard.writeText(c);"
                 "document.getElementById('t').textContent=c}}</script>")
    return "".join(parts)


def with_custom(data, out=OUT):
    """The game's materials with the ones added by hand (custom.json) among them."""
    path = os.path.join(out, "custom.json")
    merged = {"version": data["version"], "materials": {c: dict(g) for c, g in data["materials"].items()}}
    if os.path.exists(path):
        with open(path) as f:
            for category, group in json.load(f)["materials"].items():
                merged["materials"].setdefault(category, {}).update(group)
    return merged


def write_page(out=OUT):
    data = {"version": "own materials", "materials": {}}
    path = os.path.join(out, "materials.json")
    if os.path.exists(path):
        with open(path) as f:
            data = json.load(f)
    with open(os.path.join(out, "index.html"), "w") as f:
        f.write(page(with_custom(data, out)))


def write(textures, version, out=OUT):
    data, index, missing = extract(textures, version)
    os.makedirs(out, exist_ok=True)
    with open(os.path.join(out, "materials.json"), "w") as f:
        json.dump(data, f, indent=1)
    with open(os.path.join(out, "textures.json"), "w") as f:
        json.dump(index, f, separators=(",", ":"))
    write_page(out)
    return data, index, missing


if __name__ == "__main__":
    data, index, missing = write(sys.argv[1], sys.argv[2])
    print(len(index["textures"]), "textures;", sum(map(len, data["materials"].values())), "material palettes")
    for category, group in data["materials"].items():
        print(f"  {category}: {len(group)}")
    print("asked for but not there:", missing)
