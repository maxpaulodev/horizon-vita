//! What goes on without anyone's doing: smoke and flames, drips, falling leaves, the sounds of water, fires and
//! caves (`ClientLevel.animateTick`, from Horizon's `animate_tick`).
use super::*;
use crate::blocks::Info;

/// How many blocks near the player are looked at in a tick, and as many again twice as far off.
const LOOKS: i32 = 667;
const NEAR: i32 = 16;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stir {
    Water,
    Lava,
    /// The flame, and how the torch leans from its wall.
    Torch(Bit, [i32; 3]),
    Redstone([i32; 3]),
    Furnace(u8, [i32; 3]),
    Campfire { signal: bool, soul: bool },
    Leaves(Bit, f32, Option<u32>),
    Table,
    EndRod([i32; 3]),
    SporeBlossom,
    Tears,
    Mycelium,
    Candles(u8),
    CandleCake,
    Brewing,
    EnderChest,
    /// Sand and the like: its dust.
    Falls(u32),
    Hive,
    Ore,
    /// Its state tells how strong it is and which way it goes: there are more than a thousand of them.
    Wire,
    Column(bool),
    Fire,
    Sensor,
    Sulfur,
    Lever([f64; 3]),
    Repeater([i32; 3], i32),
    Dripstone,
    WitherRose,
    WetSponge,
    Fireflies,
    Portal,
    /// Heard now and then: the sound, one time in how many, and the ground it needs, if any.
    Heard(&'static str, i32, &'static str),
}
/// What each state of the world does, by its number; nought does nothing.
#[derive(Clone, Default)]
pub(super) struct Stirs {
    of: Vec<u8>,
    all: Vec<Stir>,
}

fn step(facing: Option<&str>) -> [i32; 3] {
    match facing.unwrap_or("up") {
        "north" => [0, 0, -1],
        "south" => [0, 0, 1],
        "west" => [-1, 0, 0],
        "east" => [1, 0, 0],
        "down" => [0, -1, 0],
        _ => [0, 1, 0],
    }
}
/// `DyeColor.getMapColor`.
fn powder(dye: &str) -> u32 {
    match dye {
        "white" => 0xffffff,
        "orange" => 0xd87f33,
        "magenta" => 0xb24cd8,
        "light_blue" => 0x6699d8,
        "yellow" => 0xe5e533,
        "lime" => 0x7fcc19,
        "pink" => 0xf27fa5,
        "gray" => 0x4c4c4c,
        "light_gray" => 0x999999,
        "cyan" => 0x4c7f99,
        "purple" => 0x7f3fb2,
        "blue" => 0x334cb2,
        "brown" => 0x664c33,
        "green" => 0x667f33,
        "red" => 0x993333,
        _ => 0x191919,
    }
}
/// `RedstoneWireBlock.COLORS`.
fn redness(power: u8) -> Vec3 {
    let f = power as f32 / 15.0;
    [f * 0.6 + if f > 0.0 { 0.4 } else { 0.3 }, (f * f * 0.7 - 0.5).clamp(0.0, 1.0), (f * f * 0.6 - 0.7).clamp(0.0, 1.0)]
}
const RED: Vec3 = [1.0, 0.0, 0.0];

impl Stirs {
    pub(super) fn new(blocks: &Blocks) -> Self {
        let mut o = Self { of: vec![0; blocks.info.len()], all: vec![Stir::Water] };
        for (id, i) in blocks.info.iter().enumerate() {
            let get = |k: &str| blocks.property(id as u16, k);
            let Some(stir) = Self::sort(i, &get) else { continue };
            let n = o.all.iter().position(|s| *s == stir).unwrap_or_else(|| {
                o.all.push(stir);
                o.all.len() - 1
            });
            // Nought is kept for nothing.
            o.of[id] = u8::try_from(n + 1).expect("few enough kinds");
        }
        o
    }
    fn get(&self, id: u16) -> Option<Stir> {
        self.all.get((*self.of.get(id as usize)? as usize).checked_sub(1)?).copied()
    }
    fn sort<'a>(i: &Info, get: &dyn Fn(&str) -> Option<&'a str>) -> Option<Stir> {
        let is = |k: &str| get(k) == Some("true");
        let facing = || step(get("facing"));
        // Only what hangs on a wall leans.
        let lean = || if i.block.contains("wall_torch") { facing() } else { [0; 3] };
        let tip = || get("vertical_direction") == Some("down") && get("thickness") == Some("tip") && !is("waterlogged");
        Some(match i.block {
            _ if i.fluid && !i.wet => if i.lava { Stir::Lava } else if i.block == "bubble_column" { Stir::Column(is("drag")) } else { Stir::Water },
            "torch" | "wall_torch" => Stir::Torch(Bit::Flame, lean()),
            "soul_torch" | "soul_wall_torch" => Stir::Torch(Bit::SoulFlame, lean()),
            "copper_torch" | "copper_wall_torch" => Stir::Torch(Bit::CopperFlame, lean()),
            "redstone_torch" | "redstone_wall_torch" if is("lit") => Stir::Redstone(lean()),
            "furnace" if is("lit") => Stir::Furnace(0, facing()),
            "blast_furnace" if is("lit") => Stir::Furnace(1, facing()),
            "smoker" if is("lit") => Stir::Furnace(2, facing()),
            "campfire" | "soul_campfire" if is("lit") => Stir::Campfire { signal: is("signal_fire"), soul: i.block == "soul_campfire" },
            "oak_leaves" | "jungle_leaves" | "acacia_leaves" | "dark_oak_leaves" | "mangrove_leaves" => Stir::Leaves(Bit::Leaves, 0.01, None),
            "birch_leaves" => Stir::Leaves(Bit::Leaves, 0.01, Some(0x80a755)),
            "azalea_leaves" | "flowering_azalea_leaves" => Stir::Leaves(Bit::Leaves, 0.01, Some(0x70922d)),
            "cherry_leaves" => Stir::Leaves(Bit::Cherry, 0.1, Some(0)),
            "pale_oak_leaves" => Stir::Leaves(Bit::PaleOak, 0.02, Some(0)),
            "red_poplar_leaves" => Stir::Leaves(Bit::RedPoplar, 0.01, Some(0)),
            "orange_poplar_leaves" => Stir::Leaves(Bit::OrangePoplar, 0.01, Some(0)),
            "yellow_poplar_leaves" => Stir::Leaves(Bit::YellowPoplar, 0.01, Some(0)),
            "spruce_leaves" => Stir::Leaves(Bit::Leaves, 0.0, Some(0)),
            "enchanting_table" => Stir::Table,
            "end_rod" => Stir::EndRod(facing()),
            "spore_blossom" => Stir::SporeBlossom,
            "crying_obsidian" => Stir::Tears,
            "mycelium" => Stir::Mycelium,
            "brewing_stand" => Stir::Brewing,
            "ender_chest" => Stir::EnderChest,
            "nether_portal" => Stir::Portal,
            "sand" => Stir::Falls(0xdbd3a0),
            "red_sand" => Stir::Falls(0xa95821),
            "gravel" => Stir::Falls(0x807c7b),
            "suspicious_sand" => Stir::Falls(0xf7e9a3),
            "suspicious_gravel" => Stir::Falls(0x707070),
            "anvil" | "chipped_anvil" | "damaged_anvil" => Stir::Falls(0xa7a7a7),
            "beehive" | "bee_nest" if get("honey_level") == Some("5") => Stir::Hive,
            "redstone_ore" | "deepslate_redstone_ore" if is("lit") => Stir::Ore,
            "redstone_wire" if get("power") != Some("0") => Stir::Wire,
            "potent_sulfur" if get("potent_sulfur_state") != Some("dry") => Stir::Sulfur,
            "fire" | "soul_fire" => Stir::Fire,
            "lever" if is("powered") => {
                let (f, c) = (facing(), match get("face") { Some("ceiling") => [0, -1, 0], Some("floor") => [0, 1, 0], _ => facing() });
                Stir::Lever(std::array::from_fn(|i| 0.5 - 0.1 * f[i] as f64 - 0.2 * c[i] as f64))
            }
            "repeater" if is("powered") => Stir::Repeater(facing(), get("delay").and_then(|d| d.parse().ok()).unwrap_or(1)),
            "pointed_dripstone" if tip() => Stir::Dripstone,
            "wither_rose" => Stir::WitherRose,
            "wet_sponge" => Stir::WetSponge,
            "firefly_bush" => Stir::Fireflies,
            "sculk_sensor" | "calibrated_sculk_sensor" if get("sculk_sensor_phase") == Some("active") => Stir::Sensor,
            "open_eyeblossom" => Stir::Heard("block.eyeblossom.idle", 700, "pale_moss_block"),
            "dead_bush" => Stir::Heard("block.deadbush.idle", 130, "sand"),
            "short_dry_grass" | "tall_dry_grass" => Stir::Heard("block.dry_grass.ambient", 200, "sand"),
            b if b.ends_with("_concrete_powder") => Stir::Falls(powder(b.trim_end_matches("_concrete_powder"))),
            b if b.ends_with("candle_cake") && is("lit") => Stir::CandleCake,
            b if (b == "candle" || b.ends_with("_candle")) && is("lit") => Stir::Candles(get("candles").and_then(|c| c.parse().ok()).unwrap_or(1)),
            _ => return None,
        })
    }
}

impl Sim {
    pub(super) fn hum(&mut self, w: &dyn World, was_under: bool) {
        let at = self.eye();
        if self.player.under != was_under {
            self.say(if was_under { "ambient.underwater.exit" } else { "ambient.underwater.enter" }, at, 0.5, 1.0);
        }
        if self.stirs.of.is_empty() {
            self.stirs = Stirs::new(w.blocks());
        }
        let [x, y, z] = at.map(|v| v.floor() as i32);
        for n in 0..LOOKS * 2 {
            let far = if n < LOOKS { NEAR } else { NEAR * 2 };
            let mut off = || self.hums.int(far) - self.hums.int(far);
            let p = [x + off(), y + off(), z + off()];
            let Some(id) = w.block(p[0], p[1], p[2]).filter(|&b| b != 0) else { continue };
            if let Some(stir) = self.stirs.get(id) {
                self.ambient(w, stir, p, id);
            } else if w.blocks().get(id).wet {
                self.ambient(w, Stir::Water, p, id);
            }
        }
        // `BiomeAmbientSoundsHandler`: the longer one is in the dark, the closer something seems.
        let mut off = || self.hums.int(17) - 8;
        let p = [x + off(), y + off(), z + off()];
        let (sky, block) = w.light(p[0], p[1], p[2]);
        self.mood -= if sky > 0 { sky as f32 / 15.0 * 0.001 } else { (block as f32 - 1.0) / 6000.0 };
        if self.mood >= 1.0 {
            let d: [f64; 3] = std::array::from_fn(|i| p[i] as f64 + 0.5 - at[i]);
            let far = d.iter().map(|v| v * v).sum::<f64>().sqrt().max(0.1);
            self.say("ambient.cave", std::array::from_fn(|i| at[i] + d[i] / far * (far + 2.0)), 1.0, 1.0);
        }
        if self.mood >= 1.0 || self.mood < 0.0 {
            self.mood = 0.0;
        }
    }

    fn random_in(&mut self, p: [i32; 3]) -> [f64; 3] {
        p.map(|c| c as f64 + self.hums.double())
    }
    fn ambient(&mut self, w: &dyn World, stir: Stir, p: [i32; 3], id: u16) {
        const STILL: Vec3 = [0.0; 3];
        let [x, y, z] = p.map(|c| c as f64);
        let c = middle(p);
        let info = |p: [i32; 3]| w.info(p[0], p[1], p[2]);
        let block = |p: [i32; 3]| w.block(p[0], p[1], p[2]);
        let whole = |p: [i32; 3]| info(p).is_some_and(|i| i.opaque);
        let (below, above) = ([p[0], p[1] - 1, p[2]], [p[0], p[1] + 1, p[2]]);
        match stir {
            Stir::Water => {
                let i = w.blocks().get(id);
                if i.amount < 8 && !i.falling && !i.wet {
                    if self.hums.int(64) == 0 {
                        let (loud, high) = (self.hums.float() * 0.25 + 0.75, self.hums.float() + 0.5);
                        self.say("block.water.ambient", c, loud, high);
                    }
                } else if self.hums.int(10) == 0 && self.player.under {
                    let at = self.random_in(p);
                    self.puff(Bit::Underwater, at, STILL);
                }
                if self.hums.int(10) == 0 {
                    self.leak(w, below, Bit::DrippingWater);
                }
            }
            Stir::Lava => {
                if block(above) == Some(0) {
                    let (loud, high) = (0.2 + self.hums.float() * 0.2, 0.9 + self.hums.float() * 0.15);
                    if self.hums.int(100) == 0 {
                        let at = [x + self.hums.double(), y + 1.0, z + self.hums.double()];
                        self.puff(Bit::Lava, at, STILL);
                        self.say("block.lava.pop", at, loud, high);
                    }
                    if self.hums.int(200) == 0 {
                        self.say("block.lava.ambient", c, loud, high);
                    }
                }
                if self.hums.int(10) == 0 {
                    self.leak(w, below, Bit::DrippingLava);
                }
            }
            Stir::Torch(flame, f) => {
                let at = [c[0] - 0.27 * f[0] as f64, y + if f == [0; 3] { 0.7 } else { 0.92 }, c[2] - 0.27 * f[2] as f64];
                self.puff(Bit::Smoke, at, STILL);
                self.puff(flame, at, STILL);
            }
            Stir::Redstone(f) => {
                let r = [0; 3].map(|_| (self.hums.double() - 0.5) * 0.2);
                let at = [c[0] + r[0] - 0.27 * f[0] as f64, y + r[1] + if f == [0; 3] { 0.7 } else { 0.92 }, c[2] + r[2] - 0.27 * f[2] as f64];
                self.puff(Puff::dust(RED, 1.0), at, STILL);
            }
            Stir::Furnace(k, f) => {
                if self.hums.int(10) == 0 {
                    self.say(["block.furnace.fire_crackle", "block.blastfurnace.fire_crackle", "block.smoker.smoke"][k as usize], c, 1.0, 1.0);
                }
                if k == 2 {
                    self.puff(Bit::Smoke, [c[0], y + 1.1, c[2]], STILL);
                    return;
                }
                let side = self.hums.double() * 0.6 - 0.3;
                let high = self.hums.double() * if k == 1 { 9.0 } else { 6.0 } / 16.0;
                let at = [c[0] + if f[0] != 0 { f[0] as f64 * 0.52 } else { side }, y + high, c[2] + if f[2] != 0 { f[2] as f64 * 0.52 } else { side }];
                self.puff(Bit::Smoke, at, STILL);
                if k == 0 {
                    self.puff(Bit::Flame, at, STILL);
                }
            }
            Stir::Campfire { signal, soul } => {
                if self.hums.int(10) == 0 {
                    let (loud, high) = (0.5 + self.hums.float(), self.hums.float() * 0.7 + 0.6);
                    self.say("block.campfire.crackle", c, loud, high);
                }
                if !soul && self.hums.int(5) == 0 {
                    self.puff(Bit::Lava, c, STILL);
                }
                // The game's own turn for these is every tick, wherever they are; this comes to as much near by.
                for _ in 0..2 {
                    let mut side = || self.hums.double() / 3.0 * if self.hums.int(2) == 0 { 1.0 } else { -1.0 };
                    let at = [c[0] + side(), y, c[2] + side()];
                    let up = self.hums.double() + self.hums.double();
                    self.puff(if signal { Bit::Signal } else { Bit::Cosy }, [at[0], at[1] + up, at[2]], [0.0, 0.07, 0.0]);
                }
            }
            Stir::Leaves(bit, chance, tint) => {
                if self.hums.int(15) == 1 && self.rains_at(w, above) && !whole(below) {
                    let at = [x + self.hums.double(), y - 0.05, z + self.hums.double()];
                    self.puff(Bit::DrippingWater, at, STILL);
                }
                if self.hums.float() < chance && !whole(below) {
                    let at = [x + self.hums.double(), y - 0.05, z + self.hums.double()];
                    let tint = tint.unwrap_or_else(|| {
                        // The colour of leaves goes with that of grass.
                        let g = w.grass(p[0], p[2]).unwrap_or([0x91, 0xbd, 0x59]);
                        [0.82, 0.905, 0.53].iter().zip(g).fold(0, |a, (k, g)| a << 8 | (g as f32 * k) as u32)
                    });
                    self.puff(if bit == Bit::Leaves { Puff::tinted(bit, tint) } else { bit.into() }, at, STILL);
                }
            }
            Stir::Table => {
                for i in 0..50 {
                    let o: [i32; 3] = [i % 5 - 2, i / 25, i / 5 % 5 - 2];
                    if (o[0].abs() != 2 && o[2].abs() != 2) || self.hums.int(16) != 0 {
                        continue;
                    }
                    let shelf = [p[0] + o[0], p[1] + o[1], p[2] + o[2]];
                    let between = [p[0] + o[0] / 2, p[1] + o[1], p[2] + o[2] / 2];
                    if info(shelf).is_some_and(|i| i.block == "bookshelf") && info(between).is_none_or(|i| i.gives_way) {
                        let v = [o[0] as f32 + self.hums.float() - 0.5, o[1] as f32 - self.hums.float() - 1.0, o[2] as f32 + self.hums.float() - 0.5];
                        self.puff(Bit::Enchant, [c[0], y + 2.0, c[2]], v);
                    }
                }
            }
            Stir::EndRod(f) => {
                if self.hums.int(5) == 0 {
                    let d = 0.4 - (self.hums.float() + self.hums.float()) as f64 * 0.4;
                    let at = std::array::from_fn(|i| p[i] as f64 + 0.55 - self.hums.double() * 0.1 + f[i] as f64 * d);
                    let v = [0; 3].map(|_| self.hums.gaussian() as f32 * 0.005);
                    self.puff(Bit::EndRod, at, v);
                }
            }
            Stir::SporeBlossom => {
                let at = [x + self.hums.double(), y + 0.7, z + self.hums.double()];
                self.puff(Bit::FallingSpore, at, STILL);
                for _ in 0..14 {
                    let q = [p[0] + self.hums.int(21) - 10, p[1] - self.hums.int(10), p[2] + self.hums.int(21) - 10];
                    // The game has up to a thousand of these.
                    if !whole(q) && self.flying(Bit::SporeAir) < 120 {
                        let at = self.random_in(q);
                        self.puff(Bit::SporeAir, at, STILL);
                    }
                }
            }
            Stir::Tears | Stir::WetSponge => {
                if stir == Stir::Tears && self.hums.int(5) != 0 {
                    return;
                }
                let d = DIRS[self.hums.int(6) as usize];
                if d[1] <= 0 && !whole([p[0] + d[0], p[1] + d[1], p[2] + d[2]]) {
                    let at = std::array::from_fn(|i| p[i] as f64 + if d[i] == 0 { self.hums.double() } else { 0.5 + d[i] as f64 * 0.6 });
                    self.puff(if stir == Stir::Tears { Bit::DrippingTear } else { Bit::DrippingWater }, at, STILL);
                }
            }
            Stir::Mycelium => {
                if self.hums.int(10) == 0 {
                    let at = [x + self.hums.double(), y + 1.1, z + self.hums.double()];
                    self.puff(Bit::Mycelium, at, STILL);
                }
            }
            Stir::Candles(n) => {
                let all: &[[f64; 3]] = match n {
                    1 => &[[8.0, 8.0, 8.0]],
                    2 => &[[6.0, 7.0, 8.0], [10.0, 8.0, 7.0]],
                    3 => &[[8.0, 5.0, 10.0], [6.0, 7.0, 8.0], [9.0, 8.0, 7.0]],
                    _ => &[[7.0, 5.0, 9.0], [10.0, 7.0, 9.0], [6.0, 7.0, 6.0], [9.0, 8.0, 6.0]],
                };
                for o in all {
                    self.candle([x + o[0] / 16.0, y + o[1] / 16.0, z + o[2] / 16.0]);
                }
            }
            Stir::CandleCake => self.candle([c[0], y + 1.0, c[2]]),
            Stir::Brewing => {
                let at = [x + 0.4 + self.hums.double() * 0.2, y + 0.7 + self.hums.double() * 0.3, z + 0.4 + self.hums.double() * 0.2];
                self.puff(Bit::Smoke, at, STILL);
            }
            Stir::EnderChest => {
                for _ in 0..3 {
                    let mut flip = || (self.hums.int(2) * 2 - 1) as f32;
                    let f = [flip(), flip()];
                    let at = [c[0] + 0.25 * f[0] as f64, y + self.hums.double(), c[2] + 0.25 * f[1] as f64];
                    let v = [self.hums.float() * f[0], (self.hums.float() - 0.5) * 0.125, self.hums.float() * f[1]];
                    self.puff(Bit::Portal, at, v);
                }
            }
            Stir::Portal => {
                if self.hums.int(100) == 0 {
                    let high = self.hums.float() * 0.4 + 0.8;
                    self.say("block.portal.ambient", c, 0.5, high);
                }
                let across = [-1, 1].iter().any(|d| info([p[0] + d, p[1], p[2]]).is_some_and(|i| i.block == "nether_portal")) as usize * 2;
                for _ in 0..4 {
                    let (mut at, flip) = (self.random_in(p), (self.hums.int(2) * 2 - 1) as f32);
                    let mut v = [0; 3].map(|_| (self.hums.float() - 0.5) * 0.5);
                    at[across] = c[across] + 0.25 * flip as f64;
                    v[across] = self.hums.float() * 2.0 * flip;
                    self.puff(Bit::Portal, at, v);
                }
            }
            Stir::Falls(dust) => {
                if self.hums.int(16) == 0 && info(below).is_none_or(|i| i.gives_way || i.fluid) && block(below).is_some() {
                    let at = [x + self.hums.double(), y - 0.05, z + self.hums.double()];
                    self.puff(Puff::tinted(Bit::FallingDust, dust), at, STILL);
                }
            }
            Stir::Hive => {
                if self.hums.float() >= 0.3 && !whole(below) {
                    let at = [x + self.hums.double(), y - 0.05, z + self.hums.double()];
                    self.puff(Bit::DrippingHoney, at, STILL);
                }
            }
            Stir::Ore => {
                for d in DIRS {
                    if !whole([p[0] + d[0], p[1] + d[1], p[2] + d[2]]) {
                        let at = std::array::from_fn(|i| p[i] as f64 + if d[i] == 0 { self.hums.double() } else { 0.5 + 0.5625 * d[i] as f64 });
                        self.puff(Puff::dust(RED, 1.0), at, STILL);
                    }
                }
            }
            Stir::Wire => {
                let get = |k: &str| w.blocks().property(id, k);
                let power = get("power").and_then(|p| p.parse().ok()).unwrap_or(0);
                let sides = ["north", "east", "south", "west"].map(|d| match get(d) { Some("up") => 2, Some("side") => 1, _ => 0 });
                let dust = Puff::dust(redness(power), 1.0);
                for (h, side) in [[0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]].into_iter().zip(sides) {
                    let flat = ([0, -1, 0], h, 0.0, if side == 0 { 0.3 } else { 0.5 });
                    let lines = [Some(flat), (side == 2).then_some((h, [0, 1, 0], -0.5, 0.5))];
                    for (side, along, from, to) in lines.into_iter().flatten() {
                        let span: f32 = to - from;
                        if self.hums.float() < 0.2 * span {
                            let on = (from + span * self.hums.float()) as f64;
                            let at = std::array::from_fn(|i| c[i] + 0.4375 * side[i] as f64 + on * along[i] as f64);
                            self.puff(dust, at, STILL);
                        }
                    }
                }
            }
            Stir::Column(drag) => {
                if drag {
                    self.puff(Bit::CurrentDown, [c[0], y + 0.8, z], STILL);
                } else {
                    let at = self.random_in(p);
                    for at in [[c[0], y, c[2]], at] {
                        self.puff(Bit::BubbleUp, at, [0.0, 0.04, 0.0]);
                    }
                }
                if self.hums.int(200) == 0 {
                    let (loud, high) = (0.2 + self.hums.float() * 0.2, 0.9 + self.hums.float() * 0.15);
                    self.say(if drag { "block.bubble_column.whirlpool_ambient" } else { "block.bubble_column.upwards_ambient" }, c, loud, high);
                }
            }
            Stir::Fire => {
                if self.hums.int(24) == 0 {
                    let (loud, high) = (1.0 + self.hums.float(), self.hums.float() * 0.7 + 0.3);
                    self.say("block.fire.ambient", c, loud, high);
                }
                for _ in 0..3 {
                    let at = [x + self.hums.double(), y + self.hums.double() * 0.5 + 0.5, z + self.hums.double()];
                    self.puff(Bit::LargeSmoke, at, STILL);
                }
            }
            Stir::Sensor => {
                if let Some(d) = [[0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]].get(self.hums.int(6) as usize) {
                    let mut side = |d: i32| if d == 0 { 0.5 - self.hums.double() } else { d as f64 * 0.6 };
                    let at = [c[0] + side(d[0]), y + 0.25, c[2] + side(d[2])];
                    let up = self.hums.float() * 0.04;
                    self.puff(Puff { color: [0.224, 0.839, 0.878, 1.0], ..Bit::Transition.into() }, at, [0.0, up, 0.0]);
                }
            }
            Stir::Sulfur => {
                if info(above).is_some_and(|i| i.fluid && !i.lava && i.amount == 8 && !i.falling) {
                    for _ in 0..2 {
                        let at = self.random_in(above);
                        self.puff(Bit::SulfurBubble, at, STILL);
                    }
                    if self.hums.int(10) == 0 {
                        self.say("block.potent_sulfur.noxious_gas", c, 1.0, 1.0);
                    }
                }
            }
            Stir::Lever(o) => {
                if self.hums.int(4) == 0 {
                    self.puff(Puff::dust(RED, 0.5), [x + o[0], y + o[1], z + o[2]], STILL);
                }
            }
            Stir::Repeater(f, delay) => {
                let r = [0; 3].map(|_| (self.hums.double() - 0.5) * 0.2);
                let along = if self.hums.int(2) == 0 { -5.0 } else { (delay * 2 - 1) as f64 } / 16.0;
                self.puff(Puff::dust(RED, 1.0), [c[0] + r[0] + along * f[0] as f64, y + 0.4 + r[1], c[2] + r[2] + along * f[2] as f64], STILL);
            }
            Stir::Dripstone => {
                let roll = self.hums.float();
                if roll > 0.12 {
                    return;
                }
                let Some(root) = (1..11).map(|n| [p[0], p[1] + n, p[2]]).find(|&q| info(q).is_none_or(|i| i.block != "pointed_dripstone")) else { return };
                let over = info([root[0], root[1] + 1, root[2]]);
                let mud = over.is_some_and(|i| i.block == "mud");
                let source = mud || over.is_some_and(|i| i.fluid && i.amount == 8 && !i.falling);
                if roll < 0.02 || source {
                    self.puff(if over.is_some_and(|i| i.lava) { Bit::DrippingLava } else { Bit::DrippingWater }, [c[0], y + 0.25, c[2]], STILL);
                }
            }
            Stir::WitherRose => {
                for _ in 0..3 {
                    if self.hums.int(2) == 0 {
                        let at = [c[0] + self.hums.double() / 5.0, y + 0.5 - self.hums.double(), c[2] + self.hums.double() / 5.0];
                        self.puff(Bit::Smoke, at, STILL);
                    }
                }
            }
            Stir::Fireflies => {
                if self.hums.int(30) == 0 {
                    self.say("block.firefly_bush.idle", c, 1.0, 1.0);
                }
                let (sky, light) = w.light(p[0], p[1], p[2]);
                let bright = (sky as i32 - clock::darkness(self.time as f32, self.weather.light()) as i32).max(light as i32);
                if bright <= 13 && self.hums.double() <= 0.7 {
                    let at = [x + self.hums.double() * 10.0 - 5.0, y + self.hums.double() * 5.0, z + self.hums.double() * 10.0 - 5.0];
                    self.puff(Bit::Firefly, at, STILL);
                }
            }
            Stir::Heard(name, seldom, ground) => {
                if self.hums.int(seldom) == 0 && info(below).is_some_and(|i| i.block == ground) {
                    self.say(name, c, 1.0, 1.0);
                }
            }
        }
    }
    /// `CandleBlock.addParticlesAndSound`.
    fn candle(&mut self, at: [f64; 3]) {
        let chance = self.hums.float();
        if chance < 0.3 {
            self.puff(Bit::Smoke, at, [0.0; 3]);
            if chance < 0.17 {
                let (loud, high) = (1.0 + self.hums.float(), self.hums.float() * 0.7 + 0.3);
                self.say("block.candle.ambient", at, loud, high);
            }
        }
        self.puff(Bit::SmallFlame, at, [0.0; 3]);
    }
    /// `ClientLevel.trySpawnDripParticles`: a liquid comes through what is under it.
    fn leak(&mut self, w: &dyn World, p: [i32; 3], drip: Bit) {
        let Some(i) = w.info(p[0], p[1], p[2]).filter(|i| !i.fluid && !i.boxes.is_empty()) else { return };
        // `impermeable`: glass.
        if i.block.contains("glass") {
            return;
        }
        let b = i.boxes.iter().fold([1.0f32, 1.0, 1.0, 0.0, 0.0, 0.0], |a, b| std::array::from_fn(|k| if k < 3 { a[k].min(b[k]) } else { a[k].max(b[k]) }));
        if b[4] < 1.0 {
            return;
        }
        let under = w.info(p[0], p[1] - 1, p[2]);
        let free = under.is_none_or(|i| !i.fluid && i.boxes.iter().all(|b| b[4] < 1.0));
        if b[1] > 0.0 || free {
            let mut on = |k: usize| p[k] as f64 + b[k] as f64 + (b[k + 3] - b[k]) as f64 * self.hums.double();
            let at = [on(0), p[1] as f64 + b[1] as f64 - 0.05, on(2)];
            self.puff(drip, at, [0.0; 3]);
        }
    }
}
