//! The demo world that comes with the game. Terrain from Horizon's own noise; every texture is drawn here, so it
//! holds nothing of Mojang's.
use crate::atlas::{Atlas, Texture, fast_leaves};
use horizon_core::noise::PerlinNoise;
use horizon_core::random::LegacyRandom;
use horizon_vita_core::edit::light;
use horizon_vita_core::blocks::Blocks;
use horizon_vita_core::DIRS;
use horizon_vita_core::format::*;
use horizon_vita_core::mesh::box_quads;

const MIN_SECTION: i32 = -4;
const SECTIONS: usize = 24;
const SEA: i32 = 62;

fn hash(x: i32, y: i32, z: i32, salt: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77) ^ (z as u32).wrapping_mul(0xc2b2_ae3d) ^ salt.wrapping_mul(0x27d4_eb2f);
    h = (h ^ h >> 15).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ h >> 12).wrapping_mul(0x297a_2d39);
    h ^ h >> 15
}

/// Draws a texture pixel by pixel.
fn paint(f: impl Fn(i32, i32) -> [i32; 4]) -> Texture {
    std::array::from_fn(|i| f(i as i32 % 16, i as i32 / 16).map(|v| v.clamp(0, 255) as u8))
}
/// Speckled colour: each pixel lighter or darker by up to `spread`, in clumps.
fn grain(c: [i32; 3], spread: i32, salt: u32) -> Texture {
    paint(|x, y| {
        let n = (hash(x, y, 0, salt) % 256) as i32 + (hash(x / 2, y / 2, 1, salt) % 256) as i32 - 256;
        let d = n * spread / 256;
        [c[0] + d, c[1] + d, c[2] + d, 255]
    })
}
fn over(base: Texture, f: impl Fn(i32, i32, [u8; 4]) -> [i32; 4]) -> Texture {
    paint(|x, y| f(x, y, base[(y * 16 + x) as usize]))
}
fn rgb(p: [u8; 4]) -> [i32; 4] {
    p.map(i32::from)
}
fn dim(p: [u8; 4], by: i32) -> [i32; 4] {
    [p[0] as i32 - by, p[1] as i32 - by, p[2] as i32 - by, p[3] as i32]
}

struct Kit {
    atlas: Atlas,
    states: Vec<State>,
}
impl Kit {
    fn add(&mut self, name: &str, state: State, opacity: u8, glow: u8) -> u16 {
        self.states.push(State { name: name.into(), group: self.states.len() as u16, opacity, glow, ..state });
        self.states.len() as u16 - 1
    }
    fn tile(&mut self, t: Texture) -> u16 {
        let name = self.atlas.tiles.len().to_string();
        self.atlas.tile(&name, || t)
    }
    /// A full block; `t` is bottom, top, sides.
    fn cube(&mut self, name: &str, t: [Texture; 3], tint: [u8; 3]) -> u16 {
        let [b, u, s] = t.map(|t| self.tile(t));
        let quads = box_quads([0, 0, 0, 32, 32, 32], [b, u, s, s, s, s], [tint[0], tint[1], tint[2], tint[2], tint[2], tint[2]]);
        self.add(name, State { flags: OPAQUE, quads: lay(quads), boxes: vec![[0, 0, 0, 32, 32, 32]].into(), ..Default::default() }, 15, 0)
    }
    fn all(&mut self, name: &str, t: Texture) -> u16 {
        let tile = self.tile(t);
        self.add(name, State { flags: OPAQUE, quads: lay(box_quads([0, 0, 0, 32, 32, 32], [tile; 6], [0; 6])), boxes: vec![[0, 0, 0, 32, 32, 32]].into(), ..Default::default() }, 15, 0)
    }
    /// A log, lying each way; the upright one is returned.
    fn log(&mut self, name: &str, end: Texture, side: Texture) -> u16 {
        let [e, s] = [end, side].map(|t| self.tile(t));
        let quads = box_quads([0, 0, 0, 32, 32, 32], [e, e, s, s, s, s], [0; 6]);
        let state = |quads: Vec<Quad>| State { flags: OPAQUE, quads: lay(quads), boxes: vec![[0, 0, 0, 32, 32, 32]].into(), ..Default::default() };
        let id = self.add(&format!("{name}[axis=y]"), state(quads.clone()), 15, 0);
        self.add(&format!("{name}[axis=x]"), state(turned(&quads, |[x, y, z]| [32 - y, x, z])), 15, 0);
        self.add(&format!("{name}[axis=z]"), state(turned(&quads, |[x, y, z]| [x, z, 32 - y])), 15, 0);
        id
    }
    /// Slabs and stairs of a block's texture; the lower slab is returned.
    fn cuts(&mut self, name: &str, tile: u16) -> u16 {
        let slab = |low: i16| State { quads: lay(box_quads([0, low, 0, 32, low + 16, 32], [tile; 6], [0; 6])), boxes: vec![[0, low, 0, 32, low + 16, 32]].into(), ..Default::default() };
        let id = self.add(&format!("{name}_slab[type=bottom]"), slab(0), 0, 0);
        self.add(&format!("{name}_slab[type=top]"), slab(16), 0, 0);
        for (half, low, high) in [("bottom", 0, 16), ("top", 16, 0)] {
            // The step is at the back when one climbs north.
            let boxes = [[0, low, 0, 32, low + 16, 32], [0, high, 0, 32, high + 16, 16]];
            let mut quads: Vec<Quad> = boxes.iter().flat_map(|&b| box_quads(b, [tile; 6], [0; 6])).collect();
            let mut boxes = boxes.to_vec();
            for facing in ["north", "east", "south", "west"] {
                self.add(&format!("{name}_stairs[facing={facing},half={half}]"), State { quads: lay(quads.clone()), boxes: boxes.clone().into(), ..Default::default() }, 0, 0);
                let quarter = |[x, y, z]: [i16; 3]| [32 - z, y, x];
                quads = turned(&quads, quarter);
                boxes = boxes.iter().map(|b| {
                    let (a, c) = (quarter([b[0], b[1], b[2]]), quarter([b[3], b[4], b[5]]));
                    [a[0].min(c[0]), a[1].min(c[1]), a[2].min(c[2]), a[0].max(c[0]), a[1].max(c[1]), a[2].max(c[2])]
                }).collect();
            }
        }
        id
    }
    fn plant(&mut self, name: &str, t: Texture, tint: u8) -> u16 {
        let tile = self.tile(t);
        self.add(name, State { flags: CUTOUT, quads: lay(cross(tile, tint)), ..Default::default() }, 0, 0)
    }
}
/// Quads carried round by a turn of the block about its middle.
fn turned(quads: &[Quad], turn: impl Fn([i16; 3]) -> [i16; 3]) -> Vec<Quad> {
    let side = |d: u8| {
        let Some(v) = DIRS.get(d as usize) else { return d };
        let (a, b) = (turn([16; 3]), turn(std::array::from_fn(|i| 16 + v[i] as i16)));
        DIRS.iter().position(|w| (0..3).all(|i| w[i] == (b[i] - a[i]) as i32)).unwrap() as u8
    };
    quads.iter().map(|q| Quad { pos: q.pos.map(&turn), cull: side(q.cull), dir: side(q.dir), ..*q }).collect()
}
/// Two crossed cards, each seen from both sides.
fn cross(tile: u16, tint: u8) -> Vec<Quad> {
    let (a, b) = (5, 27);
    [[a, a, b, b], [b, b, a, a], [a, b, b, a], [b, a, a, b]]
        .map(|[x0, z0, x1, z1]| Quad {
            pos: [[x0, 32, z0], [x0, 0, z0], [x1, 0, z1], [x1, 32, z1]],
            uv: [[0, 0], [0, 128], [128, 128], [128, 0]],
            tile,
            cull: 6,
            dir: 6,
            tint,
            shade: 0,
        })
        .to_vec()
}

/// With a game jar the land wears the game's own textures.
pub fn build(size: i32, jar: Option<&std::path::Path>) -> Result<(Header, Vec<Column>), String> {
    let mut k = Kit { atlas: Atlas::default(), states: vec![State { name: "air".into(), ..Default::default() }] };
    let stone_t = grain([126, 126, 128], 14, 1);
    let dirt_t = grain([134, 96, 67], 22, 2);
    let turf = grain([172, 178, 168], 34, 3);
    let bricks = |mortar: i32, c: [i32; 3], salt| {
        over(grain(c, 16, salt), move |x, y, p| {
            let row = y / 4;
            if y % 4 == 3 || (x + row % 2 * 4) % 8 == 7 { dim(p, mortar) } else { rgb(p) }
        })
    };
    let ore = |c: [i32; 3], salt| {
        over(stone_t, move |x, y, p| {
            let blob = hash(x / 3, y / 3, 0, salt).is_multiple_of(4) && !hash(x, y, 0, salt).is_multiple_of(4);
            if blob { [c[0], c[1], c[2], 255] } else { rgb(p) }
        })
    };
    let bark = |c: [i32; 3], salt| paint(move |x, y| {
        let d = (hash(x, y / 5, 0, salt) % 44) as i32 - 22;
        [c[0] + d, c[1] + d, c[2] + d, 255]
    });
    let rings = |c: [i32; 3]| paint(move |x, y| {
        let r = (2 * x - 15).abs().max((2 * y - 15).abs());
        let d = if r == 15 { -60 } else if r % 4 == 1 { -18 } else { 0 };
        [c[0] + d, c[1] + d, c[2] + d, 255]
    });
    let foliage = |salt| paint(move |x, y| {
        let h = hash(x, y, 0, salt) % 256;
        let v = 120 + (h % 90) as i32 + if y % 5 == 0 { -22 } else { 0 };
        [v, v, v, if h.is_multiple_of(5) { 0 } else { 255 }]
    });

    let bedrock = k.all("bedrock", grain([74, 74, 78], 50, 4));
    let stone = k.all("stone", stone_t);
    let deepslate = k.all("deepslate", over(grain([78, 78, 86], 12, 5), |_, y, p| dim(p, if y % 4 == 0 { 14 } else { 0 })));
    let dirt = k.all("dirt", dirt_t);
    let grass = {
        // A strip of turf over dirt. The strip takes the biome's green only roughly, as its own colour.
        let side = over(dirt_t, |x, y, p| {
            let edge = 2 + (hash(x, 0, 0, 6) % 3) as i32;
            let v = turf[(y * 16 + x) as usize][0] as i32;
            if y <= edge { [v * 116 / 255, v * 178 / 255, v * 80 / 255, 255] } else { rgb(p) }
        });
        k.cube("grass_block", [dirt_t, turf, side], [0, 1, 0])
    };
    let sand = k.all("sand", grain([219, 207, 163], 12, 7));
    let gravel = k.all("gravel", grain([136, 128, 126], 44, 8));
    let snow = {
        let top = grain([242, 248, 252], 6, 9);
        let side = over(dirt_t, |x, y, p| if y <= 3 + (hash(x, 1, 0, 6) % 2) as i32 { [240, 246, 250, 255] } else { rgb(p) });
        k.cube("snow_block", [dirt_t, top, side], [0; 3])
    };
    let coal = k.all("coal_ore", ore([44, 44, 46], 10));
    let iron = k.all("iron_ore", ore([216, 175, 147], 11));
    let gold = k.all("gold_ore", ore([250, 222, 80], 12));
    let oak = k.log("oak_log", rings([178, 142, 88]), bark([108, 84, 50], 13));
    let birch = {
        let side = paint(|x, y| if hash(x / 4, y, 0, 14).is_multiple_of(9) { [58, 56, 52, 255] } else { let d = (hash(x, y, 1, 14) % 14) as i32; [214 + d, 214 + d, 208 + d, 255] });
        k.log("birch_log", rings([196, 178, 124]), side)
    };
    let leaves = |k: &mut Kit, name: &str, t: Texture| {
        let tile = k.tile(fast_leaves(t));
        k.add(name, State { flags: CULL_SAME, quads: lay(box_quads([0, 0, 0, 32, 32, 32], [tile; 6], [2; 6])), boxes: vec![[0, 0, 0, 32, 32, 32]].into(), ..Default::default() }, 1, 0)
    };
    let oak_leaves = leaves(&mut k, "oak_leaves", foliage(15));
    let birch_leaves = leaves(&mut k, "birch_leaves", over(foliage(16), |_, _, p| [p[0] as i32 + 24, p[1] as i32 + 22, p[2] as i32, p[3] as i32]));
    let planks_t = over(grain([176, 140, 86], 12, 17), |x, y, p| dim(p, if y % 4 == 3 { 44 } else if x == (y / 4 * 5 + 3) % 16 { 30 } else { 0 }));
    let planks = k.all("oak_planks", planks_t);
    let cobble_t = over(grain([122, 122, 122], 20, 18), |x, y, p| {
        let near = |x: i32, y: i32| hash(x.div_euclid(5), y.div_euclid(4), 0, 19) % 3;
        dim(p, if near(x, y) != near(x + 1, y) || near(x, y) != near(x, y + 1) { 46 } else { (near(x, y) * 10) as i32 - 10 })
    });
    let cobble = k.all("cobblestone", cobble_t);
    let brick_t = bricks(60, [116, 116, 120], 20);
    let brick = k.all("stone_bricks", brick_t);
    let glass = {
        let tile = k.tile(paint(|x, y| {
            let frame = x == 0 || y == 0 || x == 15 || y == 15;
            if frame { [196, 226, 232, 255] } else if (x + y == 7 || x + y == 8) && x > 1 && y > 1 { [232, 246, 250, 255] } else { [0, 0, 0, 0] }
        }));
        k.add("glass", State { flags: CUTOUT | CULL_SAME, quads: lay(box_quads([0, 0, 0, 32, 32, 32], [tile; 6], [0; 6])), boxes: vec![[0, 0, 0, 32, 32, 32]].into(), ..Default::default() }, 0, 0)
    };
    let slab = {
        for (name, t) in [("cobblestone", cobble_t), ("stone_brick", brick_t)] {
            let t = k.tile(t);
            k.cuts(name, t);
        }
        let t = k.tile(planks_t);
        k.cuts("oak", t)
    };
    let short_grass = k.plant("short_grass", paint(|x, y| {
        let tall = 3 + (hash(x, 0, 0, 21) % 11) as i32;
        let v = 130 + (hash(x, y, 0, 21) % 70) as i32;
        [v, v, v, if !hash(x, 1, 0, 21).is_multiple_of(5) && 15 - y < tall { 255 } else { 0 }]
    }), 1);
    let flower = |k: &mut Kit, name: &str, c: [i32; 3]| {
        k.plant(name, paint(move |x, y| {
            let r = (2 * x - 15).pow(2) + (2 * y - 11).pow(2);
            if r < 6 { [250, 220, 90, 255] } else if r < 34 { [c[0], c[1], c[2], 255] } else if (7..=8).contains(&x) && y > 7 { [62, 134, 48, 255] } else { [0; 4] }
        }), 0)
    };
    let poppy = flower(&mut k, "poppy", [206, 44, 38]);
    let daisy = flower(&mut k, "oxeye_daisy", [240, 240, 244]);
    let cornflower = flower(&mut k, "cornflower", [82, 110, 230]);
    let torch = {
        let tile = k.tile(paint(|x, y| if !(7..=8).contains(&x) || y < 6 { [0; 4] } else if y < 8 { [255, 236, 150, 255] } else { [124, 96, 56, 255] }));
        let mut quads = box_quads([14, 0, 14, 18, 20, 18], [tile; 6], [0; 6]);
        quads.iter_mut().for_each(|q| q.shade = 0);
        k.add("torch", State { flags: CUTOUT, quads: lay(quads), ..Default::default() }, 0, 14)
    };
    let lantern = k.all("sea_lantern", over(grain([246, 208, 126], 30, 22), |x, y, p| if x % 15 == 0 || y % 15 == 0 { [120, 84, 50, 255] } else { rgb(p) }));
    k.states[lantern as usize].glow = 15;
    let water = {
        let tile = k.tile(paint(|x, y| {
            let v = 176 + (hash(x / 3, y / 2, 0, 23) % 50) as i32;
            [v, v, v, 172]
        }));
        let group = k.states.len() as u16;
        for level in 0..9u8 {
            // 0 is a source, 8 falls, those between run thinner and thinner.
            let fluid_height = if level == 0 || level == 8 { 28 } else { (8 - level) * 32 / 9 };
            let id = k.add(&format!("water[level={level}]"), State { flags: FLUID | TRANSLUCENT | CULL_SAME, fluid_height, quads: lay(box_quads([0, 0, 0, 32, 32, 32], [tile; 6], [3; 6])), ..Default::default() }, 1, 0);
            k.states[id as usize].group = group;
        }
        group
    };

    // For building only: none of these is in the land.
    k.all("bricks", bricks(-50, [150, 74, 58], 24));
    k.all("dark_oak_planks", over(planks_t, |_, _, p| [p[0] as i32 * 45 / 100, p[1] as i32 * 42 / 100, p[2] as i32 * 42 / 100, 255]));
    k.all("birch_planks", over(planks_t, |_, _, p| [p[0] as i32 + 34, p[1] as i32 + 46, p[2] as i32 + 48, 255]));
    k.all("smooth_stone", over(grain([164, 164, 166], 8, 25), |x, y, p| dim(p, if x % 15 == 0 || y % 15 == 0 { 34 } else { 0 })));
    k.all("sandstone", over(grain([214, 200, 154], 10, 26), |_, y, p| dim(p, if y % 5 == 4 { 22 } else { 0 })));
    k.all("obsidian", over(grain([28, 22, 42], 18, 27), |x, y, p| if hash(x, y, 0, 27).is_multiple_of(23) { [96, 70, 140, 255] } else { rgb(p) }));
    let metal = |c: [i32; 3], salt| over(grain(c, 8, salt), |x, y, p| dim(p, if x == 0 || y == 0 { -24 } else if x == 15 || y == 15 { 44 } else if (x + y) % 7 == 0 { -12 } else { 0 }));
    k.all("coal_block", metal([38, 38, 42], 28));
    k.all("iron_block", metal([214, 214, 216], 29));
    k.all("gold_block", metal([242, 206, 74], 30));
    k.all("diamond_block", metal([112, 222, 214], 31));
    k.cube("bookshelf", [planks_t, planks_t, over(planks_t, |x, y, p| {
        let (row, book) = (y % 8, hash(x / 2, y / 8, 0, 32));
        if !(1..=6).contains(&row) || row < 1 + (book % 3) as i32 { if !(1..=6).contains(&row) { rgb(p) } else { [42, 32, 26, 255] } } else { let c = [[142, 52, 46], [60, 96, 62], [64, 78, 134], [168, 136, 72]][(book / 7 % 4) as usize]; [c[0] - x % 2 * 26, c[1] - x % 2 * 26, c[2] - x % 2 * 26, 255] }
    })], [0; 3]);
    for (i, (name, c)) in [("white", [228, 230, 230]), ("light_gray", [150, 150, 146]), ("gray", [70, 74, 78]), ("black", [28, 28, 32]), ("brown", [116, 74, 44]), ("red", [164, 44, 40]), ("orange", [232, 122, 32]), ("yellow", [240, 196, 52]), ("green", [88, 114, 34]), ("lime", [116, 186, 32]), ("light_blue", [66, 178, 216]), ("blue", [56, 62, 158]), ("purple", [124, 46, 172]), ("pink", [234, 144, 172])].into_iter().enumerate() {
        k.all(&format!("{name}_wool"), over(grain(c, 14, 50 + i as u32), |x, y, p| dim(p, if (x + y * 2) % 4 == 0 { 9 } else { 0 })));
    }

    let mut random = LegacyRandom::new(20261226);
    let mut noise = || PerlinNoise::new(&mut random);
    let (hills, bumps, ridge, wet, cave_a, cave_b, woods) = (noise(), noise(), noise(), noise(), noise(), noise(), noise());
    let half = size / 2;
    let height = |x: i32, z: i32| -> i32 {
        let (x, z) = (x as f64, z as f64);
        let base = hills.get2(x / 170.0, z / 170.0) as f64 * 26.0 + bumps.get2(x / 38.0, z / 38.0) as f64 * 7.0;
        let peaks = (1.0 - (ridge.get2(x / 130.0, z / 130.0) as f64 * 2.2).abs()).max(0.0).powi(3) * 58.0 * (hills.get2(x / 240.0 + 40.0, z / 240.0) as f64 * 2.0 + 0.4).clamp(0.0, 1.0);
        // The land round the start is kept gentle and dry, and the world's rim sinks into the sea.
        let r = (x * x + z * z).sqrt();
        let near = (1.0 - r / 40.0).clamp(0.0, 1.0);
        let rim = ((r - half as f64 * 16.0 * 0.72) / 40.0).clamp(0.0, 1.0);
        let h = 68.0 + base + peaks;
        let h = h + (69.0 - h) * near;
        (h + (44.0 - h) * rim) as i32
    };
    let mut columns = Vec::new();
    for cz in -half..size - half {
        for cx in -half..size - half {
            let mut tints = [[[0u8; 3]; 3]; 16];
            for (i, t) in tints.iter_mut().enumerate() {
                let (x, z) = (cx * 16 + i as i32 % 4 * 4, cz * 16 + i as i32 / 4 * 4);
                let w = (wet.get2(x as f64 / 150.0, z as f64 / 150.0) * 1.4 + 0.5).clamp(0.0, 1.0);
                let mix = |a: [f32; 3], b: [f32; 3]| std::array::from_fn(|i| (a[i] + (b[i] - a[i]) * w) as u8);
                *t = if jar.is_some() {
                    // The game's plains and forest.
                    [mix([145.0, 189.0, 89.0], [121.0, 192.0, 90.0]), mix([119.0, 171.0, 47.0], [89.0, 174.0, 48.0]), [63, 118, 228]]
                } else {
                    [mix([178.0, 190.0, 92.0], [112.0, 196.0, 88.0]), mix([150.0, 170.0, 60.0], [84.0, 168.0, 62.0]), [64, 118, 226]]
                };
            }
            let mut c = Column { x: cx, z: cz, sections: vec![None; SECTIONS], tints, ..Default::default() };
            for z in 0..16 {
                for x in 0..16 {
                    let (wx, wz) = (cx * 16 + x, cz * 16 + z);
                    let h = height(wx, wz);
                    let cold = 104 + (bumps.get2(wx as f64 / 9.0, wz as f64 / 9.0) * 8.0) as i32;
                    for y in -64..=h.max(SEA) {
                        let depth = h - y;
                        let mut id = if y > h {
                            water
                        } else if y <= -64 + (hash(wx, y, wz, 30) % 3) as i32 {
                            bedrock
                        } else if depth > 3 + (hash(wx, 0, wz, 31) % 2) as i32 || h > 96 && h <= cold && depth > 0 {
                            if y < 2 + (hash(wx, 0, wz, 32) % 4) as i32 { deepslate } else { stone }
                        } else if h <= SEA + 1 {
                            if h < SEA - 9 { gravel } else { sand }
                        } else if h > cold {
                            if depth == 0 { snow } else { dirt }
                        } else if h > 96 {
                            stone
                        } else if depth == 0 {
                            grass
                        } else {
                            dirt
                        };
                        if id == stone || id == deepslate {
                            let vein = hash(wx >> 1, y >> 1, wz >> 1, 33) % 700;
                            id = match vein {
                                0..=5 if y > 0 => coal,
                                6..=9 => iron,
                                10 if y < 20 => gold,
                                _ => id,
                            };
                        }
                        // Caves: where two noises are both near zero. Kept out from under the sea.
                        if id != water && id != bedrock && (h > SEA + 3 || y < SEA - 24) {
                            let p = [wx as f64 / 46.0, y as f64 / 26.0, wz as f64 / 46.0];
                            let near_start = wx.abs().max(wz.abs()) < 26 && depth < 12;
                            if !near_start && (cave_a.get3(p[0], p[1], p[2]).powi(2) + cave_b.get3(p[0], p[1], p[2]).powi(2)) < 0.0065 {
                                id = 0;
                            }
                        }
                        put(&mut c, x, y, z, id);
                    }
                }
            }
            columns.push(c);
        }
    }

    // Everything that stands on the ground. Trees cross column borders, so they come after all the ground.
    let mut w = Land { columns, half, size };
    let house = |x: i32, z: i32| (-13..=-3).contains(&x) && (8..=20).contains(&z);
    for wz in -half * 16..(size - half) * 16 {
        for wx in -half * 16..(size - half) * 16 {
            let y = height(wx, wz);
            if w.get(wx, y, wz) != grass || house(wx, wz) {
                continue;
            }
            let forest = woods.get2(wx as f64 / 70.0, wz as f64 / 70.0) + 0.12;
            let r = hash(wx, 0, wz, 40);
            let open = wx.abs().max(wz.abs()) < 9;
            if !open && (r % 1000) < (forest.max(0.0) * 70.0) as u32 + 1 {
                let kind = hash(wx, 1, wz, 40);
                let (log, leaf) = if kind.is_multiple_of(4) { (birch, birch_leaves) } else { (oak, oak_leaves) };
                let tall = 4 + (kind / 7 % 3) as i32;
                if (-1..=1).any(|a| (-1..=1).any(|b| [oak, birch].contains(&w.get(wx + a, y + 1, wz + b)))) {
                    continue;
                }
                w.set(wx, y, wz, dirt);
                for dy in tall - 2..=tall + 1 {
                    let reach = if dy > tall - 1 { 1i32 } else { 2 };
                    for a in -reach..=reach {
                        for b in -reach..=reach {
                            let corner = a.abs() == reach && b.abs() == reach;
                            if corner && (dy == tall + 1 || hash(wx + a, dy, wz + b, 41).is_multiple_of(2)) || w.get(wx + a, y + dy, wz + b) != 0 {
                                continue;
                            }
                            w.set(wx + a, y + dy, wz + b, leaf);
                        }
                    }
                }
                (1..=tall).for_each(|dy| w.set(wx, y + dy, wz, log));
            } else if w.get(wx, y + 1, wz) == 0 {
                let p = match r / 1000 % 100 {
                    0..=13 => short_grass,
                    14 => poppy,
                    15 => daisy,
                    16 => cornflower,
                    _ => continue,
                };
                w.set(wx, y + 1, wz, p);
            }
        }
    }
    build_house(&mut w, &height, [cobble, planks, oak, glass, slab, torch, lantern, brick, dirt]);

    let (states, atlas, atlas_size) = match jar {
        Some(jar) => {
            let made = crate::java::dress(jar, &k.states, [133, 190, 90])?;
            enrich(&mut w, &made.0, &height)?;
            made
        }
        None => {
            let (atlas, size) = k.atlas.image()?;
            (k.states, atlas, size)
        }
    };
    let mut columns = w.columns;
    let optics: Vec<(u8, u8)> = states.iter().map(|s| (s.opacity, s.glow)).collect();
    light(&mut columns, &optics);
    let header = Header {
        min_section: MIN_SECTION,
        sections: SECTIONS as u32,
        min_x: -half,
        min_z: -half,
        size_x: size as u32,
        size_z: size as u32,
        spawn: [0.5, height(0, 0) as f32 + 1.0, 0.5],
        yaw: 0.45,
        atlas_size,
        atlas,
        states,
        ..Default::default()
    };
    Ok((header, columns))
}

/// What only the game's own blocks can show: everything one digs for, lava in the depths, more that grows, and a
/// house one can live in.
fn enrich(w: &mut Land, states: &[State], height: &impl Fn(i32, i32) -> i32) -> Result<(), String> {
    let blocks = Blocks::new(states);
    let find = |n: &str| blocks.state(n).ok_or_else(|| format!("this game has no {n}"));
    let all = |list: &[&str]| -> Result<Vec<u16>, String> { list.iter().map(|n| find(n)).collect() };
    let (stone, deepslate, grass, sand, lava) = (find("stone")?, find("deepslate")?, find("grass_block")?, find("sand")?, find("lava[level=0]")?);
    let water = find("water[level=0]")?;
    let ores = ["coal", "iron", "gold", "copper", "redstone", "lapis", "diamond", "emerald"];
    let light_ores: Vec<u16> = ores.iter().map(|o| find(&format!("{o}_ore"))).collect::<Result<_, _>>()?;
    let deep_ores: Vec<u16> = ores.iter().map(|o| find(&format!("deepslate_{o}_ore"))).collect::<Result<_, _>>()?;
    let rocks = all(&["granite", "diorite", "andesite", "tuff", "gravel", "dirt"])?;
    let plants = all(&["dandelion", "azure_bluet", "allium", "red_tulip", "fern", "sweet_berry_bush[age=3]", "pumpkin", "melon"])?;
    let (cane, clay) = (find("sugar_cane")?, find("clay")?);
    let tall = [find("tall_grass[half=lower]")?, find("tall_grass[half=upper]")?];
    let from = -w.half * 16;
    let to = (w.size - w.half) * 16;
    for z in from..to {
        for x in from..to {
            let h = height(x, z);
            for y in -63..=h {
                let id = w.get(x, y, z);
                if id == 0 {
                    if y < -54 {
                        w.set(x, y, z, lava);
                    }
                    continue;
                }
                if let (Some(i), true) = (light_ores.iter().position(|o| *o == id), y < 3) {
                    w.set(x, y, z, deep_ores[i]);
                }
                if id != stone && id != deepslate {
                    continue;
                }
                let vein = hash(x >> 1, y >> 1, z >> 1, 60) % 2000;
                let ore = match vein {
                    0..=13 if (-16..100).contains(&y) => Some(3),
                    14..=25 if y < 16 => Some(4),
                    26..=29 if y < 64 => Some(5),
                    30..=33 if y < 16 => Some(6),
                    34..=37 if y < -30 => Some(6),
                    38..=40 if y > 84 => Some(7),
                    _ => None,
                };
                // Not every cell of a vein is ore.
                if let Some(i) = ore.filter(|_| !hash(x, y, z, 61).is_multiple_of(4)) {
                    w.set(x, y, z, if id == deepslate { deep_ores[i] } else { light_ores[i] });
                    continue;
                }
                // Balls of other rock, one in some cells of sixteen.
                let cell = [x >> 4, y >> 4, z >> 4];
                let r = hash(cell[0], cell[1], cell[2], 62);
                let rock = rocks[(r % 6) as usize];
                let middle = [x & 15, y & 15, z & 15].iter().enumerate().map(|(i, v)| (v - 5 - (r >> (8 + i * 4) & 7) as i32).pow(2)).sum::<i32>();
                if r / 7 % 3 == 0 && middle < 12 + (r / 11 % 14) as i32 && (id == stone) == (rock != rocks[3]) {
                    w.set(x, y, z, rock);
                }
            }
            let (top, above) = (w.get(x, h, z), w.get(x, h + 1, z));
            let r = hash(x, 0, z, 63) % 1000;
            let near = |w: &Land, id: u16, y: i32| [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().any(|(a, b)| w.get(x + a, y, z + b) == id);
            if above == 0 && (top == sand || top == grass) && near(w, water, h) && hash(x >> 2, 0, z >> 2, 64) % 3 == 0 && r < 600 {
                (1..=1 + (r % 3) as i32).for_each(|y| w.set(x, h + y, z, cane));
            } else if above == 0 && top == grass {
                match r {
                    0..=11 => w.set(x, h + 1, z, plants[(r % 5) as usize]),
                    12..=13 => w.set(x, h + 1, z, plants[5]),
                    14 if hash(x, 1, z, 63) % 3 == 0 => w.set(x, h + 1, z, plants[6 + (x & 1) as usize]),
                    20..=29 if w.get(x, h + 2, z) == 0 => {
                        w.set(x, h + 1, z, tall[0]);
                        w.set(x, h + 2, z, tall[1]);
                    }
                    _ => {}
                }
            } else if above == water && hash(x >> 3, 0, z >> 3, 65) % 9 == 0 && ((x & 7) - 3).pow(2) + ((z & 7) - 3).pow(2) < 11 {
                (0..3).for_each(|y| w.set(x, h - y, z, clay));
            }
        }
    }
    let floor = height(-4, 14);
    for (x, y, z, n) in [
        (-5, 1, 13, "oak_door[facing=west,half=lower,hinge=left,open=false]"),
        (-5, 2, 13, "oak_door[facing=west,half=upper,hinge=left,open=false]"),
        (-10, 1, 11, "crafting_table"),
        (-9, 1, 11, "furnace[facing=south,lit=false]"),
        (-7, 1, 11, "chest[facing=south]"),
        (-10, 1, 16, "red_bed[facing=south,part=foot]"),
        (-10, 1, 17, "red_bed[facing=south,part=head]"),
        (-6, 3, 11, "wall_torch[facing=south]"),
    ] {
        w.set(x, floor + y, z, find(n)?);
    }
    Ok(())
}

fn put(c: &mut Column, x: i32, y: i32, z: i32, id: u16) {
    let y = (y - MIN_SECTION * 16) as usize;
    c.sections[y / S].get_or_insert_with(|| Section::new(0)).blocks[index(x as usize, y % S, z as usize)] = id;
}
struct Land {
    columns: Vec<Column>,
    half: i32,
    size: i32,
}
impl Land {
    fn slot(&self, x: i32, z: i32) -> Option<usize> {
        let (cx, cz) = ((x >> 4) + self.half, (z >> 4) + self.half);
        ((0..self.size).contains(&cx) && (0..self.size).contains(&cz)).then(|| (cz * self.size + cx) as usize)
    }
    fn get(&self, x: i32, y: i32, z: i32) -> u16 {
        let y = (y - MIN_SECTION * 16) as usize;
        self.slot(x, z).and_then(|i| self.columns[i].sections[y / S].as_ref()).map_or(0, |s| s.blocks[index((x & 15) as usize, y % S, (z & 15) as usize)])
    }
    fn set(&mut self, x: i32, y: i32, z: i32, id: u16) {
        if let Some(i) = self.slot(x, z) {
            put(&mut self.columns[i], x & 15, y, z & 15, id);
        }
    }
}

/// A house by the start, with windows, a lamp and a stepped roof of slabs.
fn build_house(w: &mut Land, height: &impl Fn(i32, i32) -> i32, b: [u16; 9]) {
    let [cobble, planks, log, glass, slab, torch, lantern, brick, dirt] = b;
    let (x0, z0, x1, z1) = (-11, 10, -5, 18);
    let floor = height(-4, 14);
    for x in x0 - 1..=x1 + 1 {
        for z in z0 - 1..=z1 + 1 {
            (floor - 8..floor).filter(|&y| w.get(x, y, z) == 0).collect::<Vec<_>>().into_iter().for_each(|y| w.set(x, y, z, dirt));
            (floor + 1..floor + 14).for_each(|y| w.set(x, y, z, 0));
            w.set(x, floor, z, cobble);
        }
    }
    for x in x0..=x1 {
        for z in z0..=z1 {
            w.set(x, floor, z, planks);
            let (ex, ez) = (x == x0 || x == x1, z == z0 || z == z1);
            for y in 1..=4 {
                let id = if ex && ez {
                    log
                } else if !(ex || ez) {
                    0
                } else if y == 1 {
                    brick
                } else if y < 4 && (ex && (z - z0) % 4 == 2 || ez && x == (x0 + x1) / 2) {
                    glass
                } else {
                    planks
                };
                w.set(x, floor + y, z, id);
            }
        }
    }
    // The door is an opening toward the start.
    (1..=2).for_each(|y| w.set(x1, floor + y, 13, 0));
    let middle = (x0 + x1) / 2;
    for z in z0 - 1..=z1 + 1 {
        for x in x0 - 1..=x1 + 1 {
            let up = 4 - (x - middle).abs();
            w.set(x, floor + 5 + up / 2, z, if up % 2 == 0 { slab } else { planks });
            if (z == z0 || z == z1) && (x0..=x1).contains(&x) {
                (5..5 + up / 2).for_each(|y| w.set(x, floor + y, z, planks));
            }
        }
    }
    w.set(middle, floor + 4, 14, lantern);
    w.set(x1 + 1, floor + 1, 12, torch);
    w.set(x1 + 1, floor + 1, 15, torch);
}
