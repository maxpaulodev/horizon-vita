# Horizon Vita

An unofficial client for the PS Vita, built around [Horizon](../README.md): build, dig and live among mobs, in Minecraft's own land if you own the game. The aim is a steady 60 fps.

Not made or endorsed by the Horizon team, Mojang or Microsoft. No Minecraft files are included: the demo world, the mobs, the items and the sounds are all made by this project's own code. If you own Minecraft: Java Edition, it can wear that game's looks, taken from your own copy on your own PC.

## Install

1. A Vita with HENkaku/Ensō, and `libshacccg.suprx` (install it with ShaRKBR33D; most vitaGL games need it).
2. Copy `HorizonVita.vpk` to the console and install it with VitaShell.

It starts in the demo world, in this project's own looks.

For **Minecraft's looks and rules** (textures, mobs, every block and item, recipes, drops, hardness, the game's screens), on a PC:

```sh
JAR=.minecraft/versions/26.4.1/26.4.1.jar
# In the folder above this one: Horizon's own preparation reads the mobs' shapes and the land's tables out of your game.
# It needs the version's server jar and Java 25, and takes about half a minute.
cargo run --release -p horizon-prepare -- --prepare --server-jar server.jar --minecraft-dir ~/.minecraft --root . --output vita/prepared
# Here:
cargo run --release -p horizon-vita-convert -- pack $JAR prepared game.hvp
cargo run --release -p horizon-vita-convert -- demo world.hvw --jar $JAR
```

Copy both to `ux0:data/HorizonVita/`. The two go together, and with the version of the client that made them; what was built in the demo world stays. These files hold Mojang's work: keep them to yourself. Made for 26.4.1; other versions may lack a model or picture, and the converter then says which.

For **Minecraft's own land**, biomes, caves, villages and all, without end:

```sh
cargo run --release -p horizon-vita-convert -- land prepared $JAR out
```

Copy `out/world.hvw`, the folder `out/land` and `game.hvp` to `ux0:data/HorizonVita/`. The world file holds the land around the start; the console makes the rest from `land` as you get there and keeps it on the card. `--center X Z` starts elsewhere, `--radius` says how many chunks to make beforehand each way (20).

For **Minecraft's sounds and music**, from the assets your launcher has downloaded:

```sh
cargo run --release -p horizon-vita-convert -- sounds prepared ~/.minecraft/assets out
```

Copy `out/sounds.hvs` and the folder `out/music` to `ux0:data/HorizonVita/`. Any Ogg Vorbis file in `music` is played now and then; those in `music/records` are for the jukebox.

For **your own world**:

```sh
cargo run --release -p horizon-vita-convert -- world <world folder> <game jar> world.hvw --radius 24
```

The jar is your own game's, `.minecraft/versions/<version>/<version>.jar`. Copy the result to `ux0:data/HorizonVita/world.hvw`; `game.hvp` goes with it. Worlds prepared for 0.1 must be prepared again. An imported world ends where the file does.

## What there is

- **Minecraft's land**, made by Horizon's generator, which follows the game's own seed for seed: hills, ores, caves, trees and buildings. The PC and the console use the same tables, so what one makes fits what the other made. Chests in them hold what the game's tables say.
- **Building:** break and place blocks, with light, water, lava, falling sand and the terrain's mesh following at once. Doors, trapdoors, gates, beds, ladders, torches on walls, chests that join in pairs; fences, panes and walls join, stairs turn corners.
- **The game's own rules for blocks**, as Horizon has them (`horizon-world`'s `level`): water in stairs, slabs and fences, redstone with dust, repeaters, comparators, pistons, observers, plates and lamps, dispensers, droppers and hoppers, what falls when its support goes, what grows, spreads, burns and melts, and the light each block gives. This needs `land` and `game.hvp`; without them simpler rules of this project's own hold.
- **Two modes:** creative (every block and item in the game's own tabs, with all potions, books and pictures there are, flying) and survival.
- **Moving** as the game does, by Horizon's port of its code: running, sneaking along edges, swimming, currents, ladders, ice, honey, cobwebs and slime.
- **Survival** with the game's own data: mining times and the tool each block wants, drops, every crafting recipe, furnace, blast furnace, smoker, stonecutter, hunger, armour, wear, blows that need time to gather, bow, bucket, fields and crops, bone meal, saplings that become trees, fire, TNT, sleep, experience. The recipe book lays out what can be made of what one has.
- **Seventy mobs:** all that Minecraft's Overworld has by itself, with your own game's shapes, coats, motions, voices and loot, from pigs and foxes to guardians, the warden and the villagers. Each has the goals of its original, with their order, ranges and odds: they find their way on land, in water and in the air, breed, hunt in packs, shoot, cast spells, carry blocks off, make honey, and some can be tamed. Villagers have a bed, a workplace and hours for work, for the bell and for sleep; farmers sow and reap; a sulfur cube with a block inside is a ball. Without `game.hvp` there are eight, drawn by this project, one of them a creature of its own in the creeper's place.
- **Each in its place:** who appears goes by the biome, the light, the ground and the building, as in the game: witches in their huts, guardians in monuments, villagers, golems and cats in villages, creakings at night in pale gardens. Spawners, trial spawners, bee nests and shriekers do their work; phantoms, traders and patrols come by themselves.
- **Trade:** villagers and the wandering trader offer what the game's tables say, by trade, level and region. Prices follow demand and what they think of one; they learn, sell out, and restock at their work. Books, maps, tipped arrows, dyed leather and enchanted gear among them.
- **Riding:** horses, donkeys, mules, camels, llamas, pigs and nautiluses, tamed, saddled, armoured and laden as in the game; boats and rafts, the five minecarts, and cushions to sit on.
- **Leads, maps, compasses, clocks and bundles:** what is led follows, is tied to fences and tears loose; maps are drawn from the land as one walks, hang in frames, grow, are copied, locked and marked, and lead to treasure; compasses follow home, a lodestone or the place one died.
- **Working blocks:** enchanting table, anvil, grindstone, smithing table, loom, cartography table, brewing stand, beacon, lectern, shelves, jukebox, campfire, decorated pots, shulker boxes and ender chests, signs one writes on with the console's keyboard, books, banners, frames, paintings and armour stands.
- **The player himself** is seen from behind and from the front, and in the inventory, where he looks at the pointer: his body follows his head and his way, he sneaks, swims, flies, draws, blocks and throws as in the original, in armour with its dyes and trims, with wings and with what he holds in both hands.
- **The game's own screens for the bag:** the inventory with what works on you beside it, the recipe book with its tabs, search, groups and ghosts, and the thirteen tabs of creative mode with the search, the saved bars and the place that destroys.
- **What else is thrown, worn and blown:** potions of every sort and their effects, tridents, spears, maces, crossbows, shields, the other hand, wings and rockets, pearls and eyes, fishing, goat horns, brushes, spyglasses, totems, lightning.
- **Particles:** 85 of the game's kinds with their pictures and motions, from the smoke of a torch to falling leaves, drips and fireflies. Fire, water, lava and all other textures that move do.
- **Day and night** in twenty minutes, with sun, moon, stars and dusk. Rain, snow and thunder come and go.
- **Saving:** when you say so (Save game in the menu), and by itself every 1 to 30 minutes unless you turn that off; a disk in the corner shows it. What changed waits in memory until then, so closing the game without saving loses it. New land nobody touched goes to the card by itself, many columns at once. Each world has its folder in `ux0:data/HorizonVita/saves`.
- **Worlds:** as many as fit on the card, each with its name, its seed (a number or a word, read as the game reads it) and its mode. The menu's Worlds makes, renames and deletes them. To go to another the game saves and starts again. The first is the one `world.hvw` holds; new ones are made on the console from the first column on, which needs `land`.
- **Far land:** beyond the 2 to 8 chunks that are there block by block one sees on to 12, 16, 20, 24 or 32, in squares of four blocks and beyond 16 chunks of eight. It comes from the seed, with trees about as thick as the biome has them; where one has been it looks as it was left, houses and all. Only what is there block by block lives.
- **Sound:** the game's own, with its music, from your copy; without it some made from noise and tones.

## Controls

| | |
|---|---|
| Left / right stick | Walk, twice forward to run / look |
| R / L | Break, hit / place, use, open, feed; hold to eat or draw a bow |
| ✕ | Jump; twice quickly to fly (creative) |
| ◯ | Sneak, fly down |
| △ | Inventory and crafting; in creative all there is, by its tabs |
| D-pad down | Throw one away, held all of it; in creative the inventory |
| □ | Swap hands; in creative take the block looked at |
| D-pad left / right, or touch the bar | Choose what to hold |
| D-pad up | Run on or off |
| START | Menu |
| SELECT | Camera: one's own eyes, from behind, from the front; held: fps |

In a window: ✕ takes or puts all, □ half or one, △ sends it to the other side, R throws it away, L puts it in the other hand, ◯ closes; touch works too. The green book opens the recipes: ✕ lays one out on the grid, △ as many as go, □ shows the others of its group, R takes what is made, the right stick leafs through pages and tabs. In creative ✕ takes one, △ sends a whole stack to the bar, L and R go through the tabs, and in the search the line on top, or SELECT, asks for a word.

The menu has saving, the mode, a new survival with empty hands, time, whether mobs come and how many (100% is as many as in the game, 50% to begin with), sound, music, a page for graphics (real land of 2 to 8 chunks, far land to 32 or none, an fps limit of 20 to 60 or none, brightness, moving textures, particles, how far grass is drawn, whether faces far off are joined, view bobbing, whether things on the ground are flat, whether an explosion opens its hole at once, fps) and the benchmark: twelve scenes in about five minutes, vsync off, every frame saved to `ux0:data/HorizonVita/bench-r<chunks>.csv`. `log.txt` beside it holds the results and any error. The first six scenes are the same in every version. The others play by the real rules: blocks put and taken, explosions, water and redstone, rain and particles, all of the game at once, and a walk into new land; they also tell how long a change took to be seen, how many chunks were lacking on the way, how much memory is in use and what the card takes. What they do to the land is taken back.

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
| `land` | New land: Horizon's `horizon-world` generator behind a few calls, and the tables it reads, cut down for a console |
| `ogg` | Reads music and sounds a packet at a time |
| `threads` | What `horizon-world` asks of Horizon's threads, for a machine without its operating system |
| `convert` | Runs on a PC. Reads worlds and models with Horizon's own `horizon-world`, `horizon-core` and `horizon-assets` |

- The game runs on core 0; two workers mesh columns on cores 1 and 2, and a thread of its own reads and writes the memory card, so that no mesh waits for it. Three more make new land, one on each core, and step back whenever a worker or the game has something to do (`game/src/making.rs`). Two rings beyond the view are made too while there is time. The generator's noise runs on NEON (`horizon-simd`'s `neon32.rs`).
- A new column goes through bare ground; its works, which are its ores, trees and buildings and reach into the eight around it; finished blocks, which are its own ground with the works of all nine laid on it; and light (`core/src/finish.rs`). Every column does its works on bare ground (`land/src/works.rs`), so that the same seed is the same land whichever way one comes and however often a part of it is made again. In the game itself that depends on the way. Up to 175 MB of the 256 the game gives itself are in use at eight chunks while land is made; above 215 no more is made beyond the view.
- Sections no sky shines into are most of Minecraft's faces, and are turned into some only once somebody could see them.
- A face that the neighbour covers is not drawn, be that neighbour a whole block, a layer of snow, a carpet or a slab: `Block.shouldRenderFace`, but from the models' own faces (`sides` in `core/src/mesh.rs`). Backs that lie on a wall, as a vine's, go too.
- Beyond 48 blocks neighbouring faces that look alike are one face, four by four blocks at most, thin ones up to eight in a row (`join`), and leaves and grass have one sheet for their two sides. Columns more than four chunks away have only those on the GPU, unless the menu says not to join them. What grows under water is left out there.
- Far land (`core/src/far.rs`) is a height and three colours for each square, the colours being the means of the textures. Sixteen by sixteen squares are a tile and one mesh, drawn without textures. The makers sample them from the generator (`lod_grid`, as Horizon's own far terrain does; `land/src/far.rs`) between other work, the workers mesh them, and the card keeps them. A real column is drawn from the frame on in which the tile's new mesh leaves it out, so neither a gap nor both are ever seen (`game/src/far.rs`). Its edge goes down to the bottom of the world without light, so that a cave that is longer than the real land ends in the dark; without far land one sees the haze there, as in the game itself. Real land to 5 chunks with far land to 32 has a quarter of the faces of real land to 16.
- The GPU gets 32 MB for a frame's corners instead of 16: past what fits it draws a frame in several goes. Should a console not start with that, the next start does without.
- The player moves by `horizon-world`'s `living_air`, `living_fluid`, `living_motion`, `swimming`, `entity_fluid` and `edge_backoff`; `core/src/player.rs` gives them this client's blocks.
- Sounds are kept at 4 bits a sample and read from the card when first heard (`core/src/recordings.rs`, `game/src/hear.rs`).
- A vertex is 16 bytes. Opaque faces are grouped by direction, so those facing away are never sent.
- Sections hidden behind solid ground are skipped by a walk through open sections, as Minecraft does.
- Leaves are Minecraft's "fast" ones. The opaque pass has no alpha test, which would switch off the GPU's hidden surface removal.
- What lies wholly in the haze is not drawn, nor is far grass seen from high above.
- `game.hvp` is one sheet of pictures, the mobs' boxes and motions, and who lives where. The boxes and motions come from the tables of Horizon's preparation (`entity-models.json`, `mob-data.json`); faces with nothing on them are left out. `core/src/looks.rs` says who wears what, `anim.rs` how it moves, both after Horizon's `mobs/render.rs` and `mobs/anim.rs`.
- The hand's place, swing and sway are Minecraft's own chain of moves (`core/src/hand.rs`), after Horizon's `first_person.rs`.
- Light is mended in place, once a tick for all blocks that changed in it, as the game's own light engine does (`core/src/edit.rs`); the sections it touches are meshed again. Near the player they go before anything else, even in the middle of a column; those farther off, and light alone, wait where further changes join them, and go a few at a time by distance and age (`game/src/stream.rs`). Copies of a column share their sections until one is written to.
- What nobody sees costs no mesh: dark sections out of sight are only looked at, states that look alike change nothing, and what grows or runs by itself far away waits (the farther, the longer) and is meshed once for many changes. The faces that only a near section shows have a buffer of their own, which is dropped as one goes away.
- The view is as round as the original's. Columns are wanted by distance from a point a little ahead of whoever walks (`Stream::update`).
- Saves (`game/src/store.rs`): sixteen by sixteen columns to a file, appended with their sums, changed ones apart from those as they were made. An index in memory says what is there, so no file is looked for in vain.
- Mob behaviour is ported from Horizon's `horizon-client/src/mobs`: goal selector and goals (`core/src/mobs/goals`), path search on land, in water and in the air, move, look and body control, the physics of each way to move (`travel.rs`), and what only one kind does (`ways.rs`). Those the game gives a brain have theirs in `goals/minds.rs`, `deep.rs` and `village.rs`, activities as goals; `ball.rs` is the sulfur cube with a block inside. `sim/spawner.rs` is the game's `NaturalSpawner` with its caps, which the menu's density scales, animals of new land included; `sim/wild.rs` holds their turns, and `Sites` finds the beds, bells and workplaces. Past 56 blocks one with nobody in mind takes a turn in four. Mining is `horizon-items`' `mining.rs`.
- Blocks go by `horizon-world`'s `level`: `core/src/rules.rs` shows it this client's world, `core/src/sim/rule.rs` hands it clicks, neighbours and ticks and carries out what comes of them. A state's number is the game's own, so the registry's tables serve as they are. `core/tests/rules.rs` plays scenes with it, given `HORIZON_VITA_GAME`, a folder with `world.hvw`, `game.hvp` and `land`.
- Particles are after Horizon's `horizon-client-render/src/particles.rs` (`core/src/specks.rs`), what throws them by itself after `animate_tick.rs` (`core/src/sim/hum.rs`).
- Textures that move are written over in the atlas, those in sight only and straight into the GPU's memory: vitaGL's own way would copy all of it each time.
- What blocks and items do goes by the player's own jar: `convert/src/facts.rs` reads hardness and blast resistance from the preparation's facts of every state, and tags, recipes and loot tables from the game's data; `wares.rs` what each item can do from its components. `core/src/loot.rs`, `recipes.rs` and `window.rs` play by them; `place.rs` holds how blocks are put down and join.
- The sides of grass blocks come in the greens of all biomes, a texture each: tinting a second layer would cost every hillside its speed.
- A column knows its biomes, who its buildings came with, and the boxes of those buildings that have inhabitants of their own (`Column` in `core/src/format.rs`). Animals and villagers are put on a column once, when somebody first comes near; far from the player they are kept as they would be saved.
- Things grow in the 7 by 7 chunks around the player, three blocks a section each tick as in the game.
- Saves name blocks, not numbers, so they survive a new version of the world file.
- Shaders are compiled on the console at start.

## Where mobs still differ from the game

- What the client does not have yet: raids, camel husks, endermites, snow and copper golems, sniffers, happy ghasts and their harnesses.
- Half as many come as in the game unless the menu says otherwise, and never more than 260. The spawner tries 48 columns a tick, not all of them, so that places fill up some seconds later.
- All of them together look at some 400 places a tick for their ways; far ones think less often. A way is not looked for again because a block on it changed.
- A warden is angry at the player and at one other at a time. A villager keeps count of food, seeds, wheat and bone meal, not of stacks. Dolphins know wrecks and ruins within twelve chunks.
- Zombies and skeletons wear armour where the game's regional difficulty has them do so, counted by 64 by 64 blocks, and take up what lies about, but what they are born with is never enchanted. They break no doors and call no others, as on lower difficulties. To sleep takes no time, so that no cat lies down beside the player.

## Where things still differ from the game

- A map redraws six columns a tick instead of sixteen, and on wide scales looks at four places for each of its points.
- Boats and carts stand still beyond 112 blocks. Boats are not solid ground to stand on.
- Frames and paintings are drawn within 64 blocks, what is written on signs within 24, what lies on shelves, fires and lecterns within 32.
- The recipe book knows every recipe from the start, and furnaces have none. A spyglass stays in the hand for whoever looks from outside. Who glows has no outline.
- The shine of what is enchanted is a tint that pulses, not the game's moving pattern. Fireworks have fewer sparks. The clouds of lingering potions are particles alone.
- Where a structure is, for eyes of ender and maps to treasure, is worked out beside the game and known some ticks later.

- Far trees stand where a sum over the place puts them until one comes near, and villages show only once one has been there. Icebergs and other shapes that are no part of the ground do likewise.
- What the first chunk to be made tells the others, as where a mineshaft's spider spawner goes, may come out otherwise than in the game: some fifty blocks in one of a hundred chunks.

## Not there yet

Raids, crafters, snow and copper golems, the game's own menus, other dimensions. Without `game.hvp` there are no recipes. Imports cover the Overworld from y -64 to 319, without the mobs saved in it.

LGPL-3.0-or-later, as Horizon. Drawn with Rinnegatamante's [vitaGL](https://github.com/Rinnegatamante/vitaGL).
