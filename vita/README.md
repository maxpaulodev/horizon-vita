# Horizon Vita

An unofficial client for the PS Vita, built around [Horizon](../README.md): build, dig and live among mobs in a world prepared on a PC. The aim is a steady 60 fps.

Not made or endorsed by the Horizon team, Mojang or Microsoft. No Minecraft files are included: the demo world, the mobs, the items and the sounds are all made by this project's own code. If you own Minecraft: Java Edition, it can wear that game's looks, taken from your own copy on your own PC.

## Install

1. A Vita with HENkaku/Ensō, and `libshacccg.suprx` (install it with ShaRKBR33D; most vitaGL games need it).
2. Copy `HorizonVita.vpk` to the console and install it with VitaShell.

It starts in the demo world, in this project's own looks.

For **Minecraft's looks** (textures, mobs, items in the hand, hearts, font, and some 500 more blocks to build with), on a PC:

```sh
JAR=.minecraft/versions/26.4.1/26.4.1.jar
cargo run --release -p horizon-vita-convert -- pack $JAR game.hvp
cargo run --release -p horizon-vita-convert -- demo world.hvw --jar $JAR
```

Copy both to `ux0:data/HorizonVita/`. What was built in the demo world stays. These files hold Mojang's work: keep them to yourself. Made for 26.4.1; other versions may lack a model or picture, and the converter then says which.

For **your own world**:

```sh
cargo run --release -p horizon-vita-convert -- world <world folder> <game jar> world.hvw --radius 24
```

The jar is your own game's, `.minecraft/versions/<version>/<version>.jar`. Copy the result to `ux0:data/HorizonVita/world.hvw`; `game.hvp` goes with it. Worlds prepared for 0.1 must be prepared again.

## What there is

- **Building:** break and place blocks, with light, water, falling sand and the terrain's mesh following at once. Logs, stairs and slabs turn the way they are placed.
- **Two modes:** creative (every block and item, flying) and survival (mining times, tools, drops, health, air, falls). There is no crafting yet, so a new game begins with tools.
- **Eight mobs:** pig, cow, sheep, chicken, zombie, skeleton, spider and the puffer, this project's own creature that swells and bursts (with Minecraft's looks, the creeper). They find their way, wander, panic, breed, graze, hunt, shoot and burn by day.
- **Day and night** in twenty minutes, with sun, moon, stars and dusk. Monsters appear in the dark in survival.
- **Saving:** changed blocks after three seconds, the player and mobs every fifteen, and both when the menu opens. Each world has its folder in `ux0:data/HorizonVita/saves`; delete it to start over.
- **Sound**, made from noise and tones when the game starts.

## Controls

| | |
|---|---|
| Left / right stick | Walk, twice forward to run / look |
| R / L | Break, hit / place, use, feed, eat (hold) |
| ✕ | Jump; twice quickly to fly (creative) |
| ◯ | Sneak, fly down |
| △ | Items |
| □ | Take the block looked at (creative) |
| D-pad left / right, or touch the bar | Choose what to hold |
| D-pad up | Run on or off |
| START / SELECT | Menu / fps |

The menu has the mode, render distance (2 to 8 chunks), time, mobs, sound and the benchmark: one minute, four scenes, vsync off, every frame saved to `ux0:data/HorizonVita/bench-r<chunks>.csv`. `log.txt` beside it holds the results and any error.

## Build

Needs a nightly Rust with `rust-src`, and [VitaSDK](https://vitasdk.org) with vitaGL.

```sh
./build-vpk.sh                     # HorizonVita.vpk
cargo test --workspace
# The same game on a PC, drawn to a picture:
cargo run --release -p horizon-vita -- world.hvw out.png --at 60 84 -50 --look 60 18
# ... after some buttons, among one of each mob:
cargo run --release -p horizon-vita -- world.hvw out.png --mobs --press r:0.5,right,l
```

## How it works

| Crate | What it does |
|---|---|
| `core` | The `.hvw` format, mesher, cave culling, and the game's rules: blocks, light, water, player, mobs, items. No platform code; tested on a PC |
| `game` | Streaming, saving, renderer, screens; `vita.rs` is the console, `pc.rs` the preview |
| `convert` | Runs on a PC. Reads worlds and models with Horizon's own `horizon-world`, `horizon-core` and `horizon-assets` |

- The game runs on core 0; two workers read and mesh columns on cores 1 and 2.
- A vertex is 16 bytes. Opaque faces are grouped by direction, so those facing away are never sent.
- Sections hidden behind solid ground are skipped by a walk through open sections, as Minecraft does.
- Leaves are Minecraft's "fast" ones. The opaque pass has no alpha test, which would switch off the GPU's hidden surface removal.
- What lies wholly in the haze is not drawn, nor is far grass seen from high above.
- `game.hvp` is one sheet of pictures and the mobs' boxes. Minecraft has no file for a mob's shape, only a method that builds it; the converter reads the class file and runs the few instructions such a method uses (`convert/src/classfile.rs`), so no Java is needed.
- The hand's place, swing and sway are Minecraft's own chain of moves (`core/src/hand.rs`), after Horizon's `first_person.rs`.
- A changed block mends the light around it in place (`core/src/edit.rs`); the sections it touches go to the workers before anything else.
- Mob behaviour is ported from Horizon's `horizon-client/src/mobs`: goal selector and goals, path search, move, look and body control, walking physics and leg swing. Water is `horizon-world`'s `level/fluids.rs`, mining `horizon-items`' `mining.rs`. At most two paths are searched for in a tick.
- Saves name blocks, not numbers, so they survive a new version of the world file.
- Shaders are compiled on the console at start.

## Not there yet

Crafting, chests and doors that open, fences, generating terrain on the console, Minecraft's sounds, other dimensions. Chests are plain boxes; signs, beds and banners are not drawn. Imports cover the Overworld from y -64 to 319, without the mobs saved in it.

LGPL-3.0-or-later, as Horizon. Drawn with Rinnegatamante's [vitaGL](https://github.com/Rinnegatamante/vitaGL).
