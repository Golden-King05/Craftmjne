# Custom block textures

The PNGs here are the game's own look (the "Hearth" style), painted by
`tools/texture_studio/` - see `docs/TEXTURE_GUIDE.md`. **Running the painter
overwrites them**, so change a painter rather than a PNG. Under them, every tile
also has a procedural fallback (`src/atlas.rs`): delete a file and the game
still runs. The art that was here before is in `textures/originals/`.

## Rules

- **Filename = texture name, exactly.** Not always the block's `id` — see
  "Texture scheme" below for how a block's `texture_scheme` (in its
  `blocks/*.json` file) picks the names it looks for per face, and
  `blocks.rs`'s module docs for the full schema.
- **Square, and 16×16, 32×32, or 64×64 pixels.** A file that isn't (or that
  won't decode as a PNG at all) never crashes the game - it renders as the
  same magenta/black checkerboard placeholder described below, and
  `/texture-report` in chat will call it out as "broken but functioning" so
  you know to fix it, instead of silently stretching or cropping your art.
- **PNG, with alpha.** Fully opaque (alpha 255) unless the block itself is
  meant to be transparent (glass, leaves) or translucent (water).
- **Optional, per-tile.** Only supply the ones you actually have art for —
  anything missing keeps using its procedural painter, same as before this
  existed. You can mix hand-made and procedural tiles freely.

## Resolution

**The whole game runs at one resolution, picked automatically** — the
largest size found among whatever you supply here (16×16 if you supply
nothing, same as always). It's a single global choice, like a Minecraft
resource pack, not a per-tile one: drop in one 64×64 texture and the *whole*
atlas — every other tile, including every procedural one you didn't
replace — gets rendered at 64×64, upscaled with nearest-neighbor (crisp
pixel replication, not blur) wherever real 64×64 art isn't available yet.
Baked inventory icons, the mesher's UVs, and the GPU texture itself all
follow the same resolution automatically — nothing else to configure.

## Texture scheme

Every block picks a `texture_scheme` in its `blocks/*.json` file, which
decides what name(s) it looks for here **without you having to spell any of
them out** — drop in a file with the right name and it's picked up
automatically:

| `texture_scheme` | top | bottom | north | other sides |
|---|---|---|---|---|
| `default` *(the default if omitted)* | `{id}` | `{id}` | `{id}` | `{id}` |
| `log` | `{id}_top` | `{id}_top` | `{id}_side` | `{id}_side` |
| `organic` | `{id}_top` | `{id}_bottom` | `{id}_side` | `{id}_side` |
| `interface` | `{id}` | `{id}` | `{id}_north` | `{id}` |
| `advanced_interface` | `{id}_top` | `{id}_bottom` | `{id}_north` | `{id}_side` |
| `custom` | *(reserved — behaves like `default` for now)* ||||

For example, `blocks/log.json` sets `"texture_scheme": "log"`, so it
automatically looks for `log_top.png` (its top and bottom - the end grain)
and `log_side.png` (its four sides) — no `textures` field needed at all.

Any single face can still be overridden explicitly with a block's
`textures` field, no matter what scheme it uses — `blocks/grass.json` uses
`"texture_scheme": "organic"` (which alone would look for `grass_top.png`,
`grass_bottom.png`, and `grass_side.png`) but sets `"textures": {"bottom":
"dirt"}` to reuse `dirt.png` for its underside instead of a dedicated
`grass_bottom.png`.

If a name a block needs (whether scheme-derived or explicit) has no PNG
here *and* no procedural painter registered for it in `src/atlas.rs`, it
renders as an obvious magenta/black checkerboard placeholder instead of
crashing the game — a signal that it's waiting on real art, exactly like
the `stone.png`/`dirt.png` slots before this file existed.

## Texture names the built-in blocks currently look for

One block can reuse another's texture (`grass`'s `bottom` is `dirt`, both
`log`'s `top` and `bottom` are `log_top`) — supplying `dirt.png` updates
grass's underside too.

| File | Used by |
|---|---|
| `bedrock.png` | bedrock (all faces) |
| `bricks.png` | bricks (all faces) |
| `coal_ore.png` | coal_ore (all faces) |
| `cobblestone.png` | cobblestone (all faces) |
| `dirt.png` | dirt (all faces), grass (bottom, side base) |
| `glass.png` | glass (all faces) |
| `grass_side.png` | grass (side overlay, tinted) |
| `grass_top.png` | grass (top face, tinted) |
| `gravel.png` | gravel (all faces) |
| `ice.png` | ice (all faces) |
| `iron_ore.png` | iron_ore (all faces) |
| `leaves.png` | leaves (all faces) |
| `log_side.png` | log (side faces) |
| `log_top.png` | log (top and bottom faces) |
| `pebble.png` | pebble (lying on the ground, and its icon) - draw it on a transparent background |
| `twig.png` | twig (lying on the ground, and its icon) - draw it on a transparent background |
| `planks.png` | planks (all faces) |
| `sand.png` | sand (all faces) |
| `snow.png` | snow (all faces) |
| `stone.png` | stone (all faces) |
| `torch.png` | torch (all faces) |
| `water.png` | water (all faces) |
| `destroy_stage_0.png` ... `destroy_stage_9.png` | the cracks drawn over a block being mined, lightest to most cracked. Transparent except for the cracks; draw them dark, since they're shown fully lit over every block |

Adding a brand new block works the same way — a bare `blocks/ruby_block.json`
with just an `id` (`texture_scheme` defaults to `default`) looks for
`ruby_block.png` here automatically, no `textures` field needed. Whenever you
have it, just add the file; if you never do, it renders as the checkerboard
placeholder (or a procedural painter, if `src/atlas.rs` registers one under
that name) forever - either way, nothing crashes.

## `grass_top.png` / `grass_side.png` are grayscale masks, not flat art

`blocks/grass.json`'s `"tinted": {"top": true}` field (`src/blocks.rs`'s
`FaceTint`/`Tables::tinted`) multiplies a per-column biome color
(`src/biome.rs`'s `grass_tint`, seeded per world) directly onto whatever
`grass_top.png` samples - the same technique Minecraft's own
`grass_top.png` + color-map tinting uses. A grayscale luminosity mask is
what makes that read as natural shading rather than a flat wash of one
color; a full-color texture here would just get darkened/recolored
unexpectedly instead. Its own actual grayscale range doesn't need to reach
full white - `world::compile_content` contrast-stretches whichever tiles
`BlockRegistry::tint_mask_names` names (this one included) up toward full
brightness after the atlas is built (`atlas::normalize_tint_mask_tile`),
so a low-contrast/dark grayscale export still tints at full color instead
of coming out muddy.

`grass_side.png` is handled differently, because it isn't a full-face
mask at all: it's a **transparent overlay** - a thin, mostly-see-through
grass-colored fringe over an otherwise fully-transparent image, matching
real Minecraft's own `grass_block_side` + `..._overlay` asset split. Using
it as a direct full-face tint (the way `grass_top.png` works) would leave
most of the face punched full of holes, since the overlay's transparent
majority gets discarded with nothing opaque behind it. Instead,
`blocks/grass.json`'s `"overlay": {"side": "grass_side"}` field
(`BlockDef::overlay`, a `FaceTextures` mirroring `textures`'s own shape)
renders it as a *second*, always-tinted decal quad nudged a hair in front
of the side face's own plain `dirt.png` base (`"textures": {"side":
"dirt"}`) - see `mesher.rs`'s overlay decal emission and
`OVERLAY_DECAL_BIAS`. The transparent parts of the overlay then show the
dirt base through them, and the fringe shows the tint. `grass_top_color.
png`/`grass_side_color.png` are the original flat-color versions, kept
alongside in case a future block (or a mod) wants plain, untinted
grass-style art without going through either mechanism - neither is read
by anything right now.

## Where this folder needs to live

Same resolution rule as `blocks/`: next to the game's `.exe` for an
installed build, or the repo root for `cargo run`/`cargo test` (Cargo runs
both with the package root as the working directory, so nothing extra to
set up for development).
