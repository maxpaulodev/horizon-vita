# Horizon Vita

An unofficial client for the PS Vita, built around [Horizon](../README.md). **First step:** walk and fly through a world prepared on a PC, at five chunks, and measure how far the console is from a steady 60 fps.

Not made or endorsed by the Horizon team, Mojang or Microsoft. No Minecraft files are included: the demo world's terrain and textures are made by the converter.

## Install

1. A Vita with HENkaku/Ensō, and `libshacccg.suprx` (install it with ShaRKBR33D; most vitaGL games need it).
2. Copy `HorizonVita.vpk` to the console and install it with VitaShell.

It starts in the demo world. For **your own world**, on a PC:

```sh
cargo run --release -p horizon-vita-convert -- world <world folder> <game jar> world.hvw --radius 24
```

The jar is your own game's, `.minecraft/versions/<version>/<version>.jar`. Copy the result to `ux0:data/HorizonVita/world.hvw`.

## Controls

| | |
|---|---|
| Left / right stick | Move / look |
| ✕ | Jump; twice quickly, or △, to fly |
| L / R | Down or sneak / sprint |
| □ | Day, dusk, night |
| D-pad up / down | Render distance, 2 to 8 chunks |
| D-pad right | Benchmark (45 s) |
| SELECT / START | Numbers / help |

The benchmark turns vsync off, plays three scenes and saves every frame to `ux0:data/HorizonVita/bench-r<chunks>.csv`. `log.txt` beside it holds the results and any error.

## Build

Needs a nightly Rust with `rust-src`, and [VitaSDK](https://vitasdk.org) with vitaGL.

```sh
./build-vpk.sh                     # HorizonVita.vpk
cargo test -p horizon-vita-core -p horizon-vita-convert
# The same game on a PC, drawn to a picture:
cargo run --release -p horizon-vita -- world.hvw out.png --at 60 84 -50 --look 60 18
```

## How it works

| Crate | What it does |
|---|---|
| `core` | The `.hvw` format, mesher, cave culling, player physics. No platform code; tested on a PC |
| `game` | Streaming, renderer, overlay; `vita.rs` is the console, `pc.rs` the preview |
| `convert` | Runs on a PC. Reads worlds and models with Horizon's own `horizon-world`, `horizon-core` and `horizon-assets` |

- The game runs on core 0; two workers read and mesh columns on cores 1 and 2.
- A vertex is 16 bytes. Opaque faces are grouped by direction, so those facing away are never sent.
- Sections hidden behind solid ground are skipped by a walk through open sections, as Minecraft does.
- Leaves are Minecraft's "fast" ones. The opaque pass has no alpha test, which would switch off the GPU's hidden surface removal.
- Shaders are compiled on the console at start.

## Not there yet

Breaking and placing blocks, entities, sound, moving water, generating terrain on the console. Chests are plain boxes; signs, beds and banners are not drawn. Imports cover the Overworld from y -64 to 319.

LGPL-3.0-or-later, as Horizon. Drawn with Rinnegatamante's [vitaGL](https://github.com/Rinnegatamante/vitaGL).
