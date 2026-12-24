# Shaders

Every `*.json` file in this folder changes how blocks and the world look, for everyone.
A file exported by the in-game editor (dev mode, F8) can be dropped in here as it is.

The same folder works inside a mod (`mods/<mod>/resourcepack/shaders/`) and inside a
resource pack (`resourcepacks/<pack>/shaders/`). Later layers win field by field:
game, then mods, then resource packs.

```json
{
  "blocks": {
    "grass": {
      "top":     { "color": "#5aa832", "biomes": { "forest": { "color": "#2f7d1f" } } },
      "overlay": { "color": "#5aa832", "brightness": 1.1 }
    }
  }
}
```

- Parts: `top`, `side`, `bottom`, `overlay` (the grass on a grass block's sides) and
  `all` (every layer the biome colours, or every face of a block it doesn't). A named
  part wins over `all`.
- `color` (`#rrggbb`) replaces the biome colour on a layer the biome colours, and
  multiplies the texture on any other.
- `brightness` multiplies on top; 1.0 leaves it alone (0 to 4).
- `biomes` can override either for `plains`, `forest`, `alpha_plains` or `snow`.
- In a mod, a plain block name means the mod's own block if it has one; write
  `craftmjne:grass` or just `grass` for the game's.

Blocks drawn by a resource pack model (`models/blocks/`) aren't affected.

## World and light

The same file can hold `world` and `lights`. Only write what you want to change.

```json
{
  "world":  { "sunset.horizon": "#ff8a3c", "night.stars": 1.0, "grade.saturation": 1.15 },
  "lights": { "torch": { "level": 14, "color": "#ffaa55" }, "glass": { "through": "#f0f8ff" } }
}
```

- `world` names are listed in `src/look.rs` (`KNOBS`), each with what it does and its range.
  The in-game editor writes them for you.
- `lights`: `level` is 0 to 16, `color` the light given off, `through` how much of each colour
  passes through the block (`#ffffff` all of it). Solid blocks stop light regardless.
