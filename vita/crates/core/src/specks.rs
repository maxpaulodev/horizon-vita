//! Particles: how each kind starts, moves and looks, from Horizon's particle engine (`horizon-client-render`), which
//! belongs to its renderer and cannot be taken over whole. Kinds of mods and packs and what only other dimensions
//! have are left out.
use crate::blocks::World;
use crate::math::Vec3;
use crate::player::sweep;
use crate::random::Random;
use std::f32::consts::{PI, TAU};

macro_rules! bits {
    ($($kind:ident = $name:literal,)*) => {
        /// The kinds, each with the game's name for its pictures (`particles/<name>.json`).
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Bit { $($kind,)* }
        impl Bit {
            pub const ALL: &'static [Bit] = &[$(Bit::$kind,)*];
            pub const fn name(self) -> &'static str {
                match self { $(Bit::$kind => $name,)* }
            }
        }
    };
}
bits! {
    Smoke = "smoke", LargeSmoke = "large_smoke", WhiteSmoke = "white_smoke", Ash = "ash", DustPlume = "dust_plume",
    FallingDust = "falling_dust", NoxiousGas = "noxious_gas",
    Flame = "flame", SoulFlame = "soul_fire_flame", CopperFlame = "copper_fire_flame", SmallFlame = "small_flame",
    Soul = "soul", SculkSoul = "sculk_soul", Lava = "lava",
    DrippingWater = "dripping_water", FallingWater = "falling_water", DrippingLava = "dripping_lava", FallingLava = "falling_lava",
    LandingLava = "landing_lava", DrippingHoney = "dripping_honey", FallingHoney = "falling_honey", LandingHoney = "landing_honey",
    FallingNectar = "falling_nectar", FallingSpore = "falling_spore_blossom", DrippingTear = "dripping_obsidian_tear",
    FallingTear = "falling_obsidian_tear", LandingTear = "landing_obsidian_tear",
    Rain = "rain", Splash = "splash", Bubble = "bubble", BubbleUp = "bubble_column_up", BubblePop = "bubble_pop", CurrentDown = "current_down",
    SulfurBubble = "sulfur_bubbles", SulfurGoo = "sulfur_cube_goo", Fishing = "fishing",
    Underwater = "underwater", SporeAir = "spore_blossom_air",
    Portal = "portal", ReversePortal = "reverse_portal", Enchant = "enchant", Nautilus = "nautilus",
    Crit = "crit", EnchantedHit = "enchanted_hit", Damage = "damage_indicator",
    Heart = "heart", Angry = "angry_villager", Happy = "happy_villager", Composter = "composter", Mycelium = "mycelium",
    Dolphin = "dolphin", EggCrack = "egg_crack",
    Poof = "poof", Snowflake = "snowflake", Spit = "spit", Cloud = "cloud", Sneeze = "sneeze",
    Explosion = "explosion", SonicBoom = "sonic_boom", Gust = "gust", SmallGust = "small_gust", Sweep = "sweep_attack",
    Cosy = "campfire_cosy_smoke", Signal = "campfire_signal_smoke", Note = "note", Dust = "dust", Transition = "dust_color_transition",
    SculkCharge = "sculk_charge", SculkPop = "sculk_charge_pop", Shriek = "shriek", Vibration = "vibration",
    Totem = "totem_of_undying", EndRod = "end_rod", Firework = "firework",
    Cherry = "cherry_leaves", PaleOak = "pale_oak_leaves", Leaves = "tinted_leaves", RedPoplar = "red_poplar_leaves",
    OrangePoplar = "orange_poplar_leaves", YellowPoplar = "yellow_poplar_leaves",
    Effect = "effect", InstantEffect = "instant_effect", EntityEffect = "entity_effect", Witch = "witch", Infested = "infested",
    Glow = "glow", WaxOn = "wax_on", WaxOff = "wax_off", Scrape = "scrape", Spark = "electric_spark",
    Ink = "squid_ink", GlowInk = "glow_squid_ink", Firefly = "firefly", Trail = "trail",
    PauseGrowth = "pause_mob_growth", ResetGrowth = "reset_mob_growth",
}

/// What is asked for: a kind, and for some a colour, a size or a goal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Puff {
    pub kind: Bit,
    pub color: [f32; 4],
    pub scale: f32,
    /// Where it flies, and in how many ticks.
    pub goal: Option<([f64; 3], i32)>,
}
impl From<Bit> for Puff {
    fn from(kind: Bit) -> Self {
        Self { kind, color: [1.0; 4], scale: 1.0, goal: None }
    }
}
impl Puff {
    pub fn tinted(kind: Bit, rgb: u32) -> Self {
        let c = |s: u32| (rgb >> s & 255) as f32 / 255.0;
        Self { color: [c(16), c(8), c(0), 1.0], ..kind.into() }
    }
    pub fn dust(color: Vec3, scale: f32) -> Self {
        Self { color: [color[0], color[1], color[2], 1.0], scale, ..Bit::Dust.into() }
    }
    pub fn sized(kind: Bit, scale: f32) -> Self {
        Self { scale, ..kind.into() }
    }
}

/// What one shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Speck {
    /// A crumb of a block: its state, and where on its texture.
    Crumb(u16, [u8; 2]),
    /// A crumb of an item, by its place in the list of all, and where on its picture, in quarters of a pixel.
    Scrap(u16, [u8; 2]),
    Bit(Bit),
}
/// How its size goes with its age.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Curve {
    Same,
    Grows,
    Flame,
    Lava,
    Portal,
    Reverse,
    Shriek,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Glow {
    World,
    Full,
    /// Brighter the older it is, to this power.
    Age(i32),
    Firefly,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Drip {
    Hang,
    /// Lava, which cools while it hangs.
    Cool,
    /// Falls, and what it becomes.
    Fall(Option<Bit>),
    Land,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Plain,
    Lava,
    Drip(Drip),
    Drop,
    Bubble,
    Rising,
    Pop,
    Sinks(f32),
    Town,
    Portal([f64; 3]),
    Reverse,
    Towards([f64; 3]),
    Huge,
    Campfire,
    /// Fades in its second half, towards a colour perhaps.
    Fades(Option<Vec3>),
    Spell(f32),
    Cloud,
    Leaves { roll: f32, spin: f32, flow: bool, side: [f32; 2], period: f32 },
    Settles(f32),
    Snowflake,
    Crit,
    Plume,
    Wake,
    Ink,
    Firefly,
    To([f64; 3]),
    Gas,
    Blend([[f32; 3]; 2]),
    Waits(i32),
}

#[derive(Clone, Copy, Debug)]
pub struct Particle {
    pub kind: Speck,
    pub at: [f64; 3],
    pub last: [f64; 3],
    pub velocity: Vec3,
    pub age: i32,
    pub life: i32,
    /// Half its side.
    pub size: f32,
    pub color: [f32; 4],
    pub roll: [f32; 2],
    gravity: f32,
    friction: f32,
    /// Its box's side.
    girth: f32,
    /// Which of its pictures, for those that do not go through them as they age.
    frame: u8,
    aged: bool,
    solid: bool,
    /// Slides along what is over it.
    slides: bool,
    landed: bool,
    stuck: bool,
    gone: bool,
    curve: Curve,
    glow: Glow,
    way: Way,
}

fn plus(a: [f64; 3], b: Vec3) -> [f64; 3] {
    std::array::from_fn(|i| a[i] + b[i] as f64)
}

impl Particle {
    /// `SingleQuadParticle` that stands still.
    fn still(r: &mut Random, kind: Speck, at: [f64; 3]) -> Self {
        let life = (4.0 / (r.float() * 0.9 + 0.1)) as i32;
        let size = 0.1 * (r.float() * 0.5 + 0.5) * 2.0;
        Self {
            kind,
            at,
            last: at,
            velocity: [0.0; 3],
            age: 0,
            life,
            size,
            color: [1.0; 4],
            roll: [0.0; 2],
            gravity: 0.0,
            friction: 0.98,
            girth: 0.2,
            frame: r.int(240) as u8,
            aged: false,
            solid: true,
            slides: false,
            landed: false,
            stuck: false,
            gone: false,
            curve: Curve::Same,
            glow: Glow::World,
            way: Way::Plain,
        }
    }
    /// `SingleQuadParticle` that starts off, more or less in a direction.
    fn moving(r: &mut Random, kind: Speck, at: [f64; 3], v: Vec3) -> Self {
        let mut p = Self::still(r, kind, at);
        let d: Vec3 = v.map(|c| c + (r.float() * 2.0 - 1.0) * 0.4);
        let speed = (r.float() + r.float() + 1.0) * 0.15;
        let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-6);
        p.velocity = d.map(|c| c / length * speed * 0.4);
        p.velocity[1] += 0.1;
        p
    }
    fn hue(&mut self, c: Vec3) {
        self.color[..3].copy_from_slice(&c);
    }
    fn scaled(&mut self, by: f32) {
        self.size *= by;
        self.girth = 0.2 * by;
    }
    fn powered(&mut self, power: f32) {
        self.velocity = [self.velocity[0] * power, (self.velocity[1] - 0.1) * power + 0.1, self.velocity[2] * power];
    }

    /// `TerrainParticle`: a crumb of a block.
    pub fn crumb(r: &mut Random, id: u16, at: [f64; 3], v: Vec3) -> Self {
        let uv = [(r.float() * 96.0) as u8, (r.float() * 96.0) as u8];
        let mut p = Self::moving(r, Speck::Crumb(id, uv), at, v);
        (p.gravity, p.size) = (1.0, p.size / 2.0);
        p.hue([0.6; 3]);
        p
    }
    /// What digging breaks off (`Particle.setPower(0.2).scale(0.6)`).
    pub fn small(mut self) -> Self {
        self.powered(0.2);
        self.scaled(0.6);
        self
    }
    /// `BreakingItemParticle`: a crumb of an item.
    pub fn scrap(r: &mut Random, item: u16, at: [f64; 3], v: Vec3) -> Self {
        let uv = [(r.float() * 48.0) as u8, (r.float() * 48.0) as u8];
        let mut p = Self::moving(r, Speck::Scrap(item, uv), at, [0.0; 3]);
        (p.gravity, p.size) = (1.0, p.size / 2.0);
        p.velocity = std::array::from_fn(|i| p.velocity[i] * 0.1 + v[i]);
        p
    }

    /// `ParticleProvider.createParticle` of a kind.
    pub fn new(r: &mut Random, what: Puff, at: [f64; 3], v: Vec3) -> Self {
        use Bit as B;
        let kind = Speck::Bit(what.kind);
        let late = |r: &mut Random, n: f32| (n / (r.float() * 0.8 + 0.2)) as i32;
        let shaken = |r: &mut Random| (r.float() * 2.0 - 1.0) * 0.02;
        match what.kind {
            B::Smoke | B::WhiteSmoke | B::LargeSmoke | B::Ash | B::DustPlume | B::NoxiousGas => {
                let (dir, scale, grey, life, gravity, solid) = match what.kind {
                    B::LargeSmoke => ([0.1; 3], 2.5, 0.3, 8.0, -0.1, true),
                    B::Ash => ([0.1, -0.1, 0.1], 1.0, 0.5, 20.0, 0.1, false),
                    B::DustPlume => ([0.7, 0.6, 0.7], 1.0, 0.5, 7.0, 0.5, false),
                    B::NoxiousGas => ([0.1; 3], 3.0, 0.0, 5.0, -0.02, true),
                    _ => ([0.1; 3], 1.0, 0.3, 8.0, -0.1, true),
                };
                let mut p = Self::moving(r, kind, at, [0.0; 3]);
                (p.friction, p.gravity, p.slides, p.solid) = (0.96, gravity, true, solid);
                p.velocity = std::array::from_fn(|i| p.velocity[i] * dir[i] + if what.kind == B::Ash { 0.0 } else { v[i] });
                p.hue([r.float() * grey; 3]);
                p.size *= 0.75 * scale;
                p.life = ((life / (r.float() * 0.8 + 0.2) * scale) as i32).max(1);
                (p.curve, p.aged) = (Curve::Grows, true);
                let pale = [0.729, 0.694, 0.761];
                match what.kind {
                    B::WhiteSmoke => p.hue(pale),
                    B::DustPlume => {
                        let shift = r.float() * 0.2;
                        p.hue(pale.map(|c| c - shift));
                        p.velocity[1] += 0.15;
                        p.way = Way::Plume;
                    }
                    B::NoxiousGas => {
                        p.hue([1.0; 3]);
                        (p.life, p.way) = ((18.0 / (r.float() * 0.5 + 0.5)) as i32, Way::Gas);
                    }
                    _ => {}
                }
                p
            }
            B::FallingDust => {
                let mut p = Self::still(r, kind, at);
                p.color = what.color;
                p.size *= 0.675;
                p.life = ((late(r, 32.0) as f32 * 0.9) as i32).max(1);
                p.way = Way::Settles((r.float() - 0.5) * 0.1);
                p.roll = [r.float() * TAU; 2];
                (p.curve, p.aged) = (Curve::Grows, true);
                p
            }
            B::Flame | B::SoulFlame | B::CopperFlame | B::SmallFlame | B::Soul | B::SculkSoul => {
                let mut p = Self::moving(r, kind, at, v);
                p.friction = 0.96;
                p.velocity = std::array::from_fn(|i| p.velocity[i] * 0.01 + v[i]);
                p.at = p.at.map(|c| c + ((r.float() - r.float()) * 0.05) as f64);
                p.last = p.at;
                p.life = late(r, 8.0) + 4;
                if matches!(what.kind, B::Soul | B::SculkSoul) {
                    p.scaled(1.5);
                    p.aged = true;
                    p.glow = if what.kind == B::SculkSoul { Glow::Full } else { Glow::World };
                } else {
                    (p.solid, p.curve, p.glow) = (false, Curve::Flame, Glow::Age(1));
                    if what.kind == B::SmallFlame {
                        p.scaled(0.5);
                    }
                }
                p
            }
            B::Lava => {
                let mut p = Self::moving(r, kind, at, [0.0; 3]);
                (p.gravity, p.friction) = (0.75, 0.999);
                p.velocity = [p.velocity[0] * 0.8, r.float() * 0.4 + 0.05, p.velocity[2] * 0.8];
                p.size *= r.float() * 2.0 + 0.2;
                p.life = late(r, 16.0);
                (p.curve, p.glow, p.way) = (Curve::Lava, Glow::Full, Way::Lava);
                p
            }
            B::DrippingWater | B::FallingWater | B::DrippingLava | B::FallingLava | B::LandingLava | B::DrippingHoney | B::FallingHoney | B::LandingHoney | B::FallingNectar | B::FallingSpore | B::DrippingTear | B::FallingTear | B::LandingTear => {
                let mut p = Self::still(r, kind, at);
                (p.girth, p.gravity) = (0.01, 0.06);
                let (water, lava, tear) = ([0.2, 0.3, 1.0], [1.0, 0.2857, 0.0833], [0.5117, 0.03125, 0.8906]);
                let (way, color) = match what.kind {
                    B::DrippingWater => (Drip::Hang, water),
                    B::FallingWater => (Drip::Fall(Some(B::Splash)), water),
                    B::DrippingLava => (Drip::Cool, lava),
                    B::FallingLava => (Drip::Fall(Some(B::LandingLava)), lava),
                    B::LandingLava => (Drip::Land, lava),
                    B::DrippingHoney => (Drip::Hang, [0.622, 0.508, 0.082]),
                    B::FallingHoney => (Drip::Fall(Some(B::LandingHoney)), [0.582, 0.448, 0.082]),
                    B::LandingHoney => (Drip::Land, [0.522, 0.408, 0.082]),
                    B::FallingNectar => (Drip::Fall(None), [0.92, 0.782, 0.72]),
                    B::FallingSpore => (Drip::Fall(None), [0.32, 0.5, 0.22]),
                    B::DrippingTear => (Drip::Hang, tear),
                    B::FallingTear => (Drip::Fall(Some(B::LandingTear)), tear),
                    _ => (Drip::Land, tear),
                };
                p.hue(color);
                p.way = Way::Drip(way);
                (p.gravity, p.life) = match (what.kind, way) {
                    (B::DrippingHoney | B::DrippingTear, _) => (0.0006, 100),
                    (B::FallingHoney | B::FallingTear, _) => (0.01, late(r, 64.0)),
                    (B::LandingHoney, _) => (0.06, late(r, 128.0)),
                    (B::LandingTear, _) => (0.06, late(r, 28.0)),
                    (B::FallingNectar, _) => (0.007, late(r, 16.0)),
                    (B::FallingSpore, _) => (0.005, late(r, 64.0)),
                    (_, Drip::Hang | Drip::Cool) => (0.0012, 40),
                    (_, Drip::Land) => (0.06, late(r, 16.0)),
                    _ => (0.06, late(r, 64.0)),
                };
                if color == lava || color == tear {
                    p.glow = Glow::Full;
                }
                p
            }
            B::Rain | B::Splash | B::Fishing => {
                let mut p = Self::moving(r, kind, at, [0.0; 3]);
                p.velocity = [p.velocity[0] * 0.3, r.float() * 0.2 + 0.1, p.velocity[2] * 0.3];
                (p.girth, p.gravity, p.life, p.way) = (0.01, 0.06, late(r, 8.0), Way::Drop);
                if what.kind == B::Splash {
                    p.gravity = 0.04;
                    if v[1] == 0.0 && (v[0] != 0.0 || v[2] != 0.0) {
                        p.velocity = [v[0], 0.1, v[2]];
                    }
                } else if what.kind == B::Fishing {
                    (p.gravity, p.velocity, p.way) = (0.0, v, Way::Wake);
                }
                p
            }
            B::Bubble | B::BubbleUp | B::SulfurBubble => {
                let mut p = Self::still(r, kind, at);
                p.girth = 0.02;
                p.size *= r.float() * 0.6 + 0.2;
                p.velocity = v.map(|c| c * 0.2 + shaken(r));
                (p.life, p.way) = (late(r, 8.0), Way::Bubble);
                if what.kind != B::Bubble {
                    (p.gravity, p.friction, p.life, p.way) = (-0.125, 0.85, late(r, 40.0), Way::Rising);
                }
                if what.kind == B::SulfurBubble {
                    p.gravity = -0.04;
                }
                p
            }
            B::BubblePop => {
                let mut p = Self::still(r, kind, at);
                (p.life, p.gravity, p.velocity, p.way, p.aged) = (4, 0.008, v, Way::Pop, true);
                p
            }
            B::CurrentDown => {
                let mut p = Self::still(r, kind, at);
                (p.life, p.solid, p.velocity, p.girth) = ((r.float() * 60.0) as i32 + 30, false, [0.0, -0.05, 0.0], 0.02);
                p.size *= r.float() * 0.6 + 0.2;
                p.way = Way::Sinks(0.0);
                p
            }
            B::Underwater | B::SporeAir => {
                let below = [at[0], at[1] - 0.125, at[2]];
                let mut p = if what.kind == B::Underwater { Self::still(r, kind, below) } else { Self::moving(r, kind, below, [0.0, -0.8, 0.0]) };
                p.size *= r.float() * 0.6 + if what.kind == B::Underwater { 0.2 } else { 0.6 };
                (p.girth, p.solid, p.friction, p.life) = (0.01, false, 1.0, late(r, 16.0));
                if what.kind == B::Underwater {
                    p.hue([0.4, 0.4, 0.7]);
                } else {
                    p.hue([0.32, 0.5, 0.22]);
                    (p.life, p.gravity) = (r.int(501) + 500, 0.01);
                }
                p
            }
            B::Portal | B::ReversePortal => {
                let mut p = Self::still(r, kind, at);
                p.velocity = v;
                p.size = 0.1 * (r.float() * 0.2 + 0.5);
                let b = r.float() * 0.6 + 0.4;
                p.hue([b * 0.9, b * 0.3, b]);
                (p.life, p.solid, p.glow) = ((r.float() * 10.0) as i32 + 40, false, Glow::Age(4));
                if what.kind == B::Portal {
                    (p.curve, p.way) = (Curve::Portal, Way::Portal(at));
                } else {
                    p.size *= 1.5;
                    (p.life, p.curve, p.way) = ((r.float() * 2.0) as i32 + 60, Curve::Reverse, Way::Reverse);
                }
                p
            }
            B::Enchant | B::Nautilus => {
                let mut p = Self::still(r, kind, plus(at, v));
                p.velocity = v;
                p.size = 0.1 * (r.float() * 0.5 + 0.2);
                let b = r.float() * 0.6 + 0.4;
                p.hue([0.9 * b, 0.9 * b, b]);
                (p.solid, p.life, p.glow, p.way) = (false, (r.float() * 10.0) as i32 + 30, Glow::Age(4), Way::Towards(at));
                p
            }
            B::Crit | B::EnchantedHit | B::Damage => {
                let v = if what.kind == B::Damage { [v[0], v[1] + 1.0, v[2]] } else { v };
                let mut p = Self::moving(r, kind, at, [0.0; 3]);
                (p.friction, p.gravity, p.solid) = (0.7, 0.5, false);
                p.velocity = std::array::from_fn(|i| p.velocity[i] * 0.1 + v[i] * 0.4);
                p.hue([r.float() * 0.3 + 0.6; 3]);
                p.size *= 0.75;
                p.life = ((6.0 / (r.float() * 0.8 + 0.6)) as i32).max(1);
                (p.curve, p.way) = (Curve::Grows, Way::Crit);
                match what.kind {
                    B::EnchantedHit => (p.color[0], p.color[1]) = (p.color[0] * 0.3, p.color[1] * 0.8),
                    B::Damage => p.life = 20,
                    _ => {}
                }
                p
            }
            B::Heart | B::Angry | B::Note => {
                let mut p = Self::moving(r, kind, if what.kind == B::Angry { [at[0], at[1] + 0.5, at[2]] } else { at }, [0.0; 3]);
                (p.slides, p.friction, p.solid, p.curve) = (true, 0.86, false, Curve::Grows);
                p.velocity = p.velocity.map(|c| c * 0.01);
                p.velocity[1] += 0.1;
                p.size *= 1.5;
                p.life = 16;
                if what.kind == B::Note {
                    (p.friction, p.life, p.solid) = (0.66, 6, true);
                    p.velocity[1] += 0.1;
                    p.hue([0.0, 1.0 / 3.0, 2.0 / 3.0].map(|o| (((v[0] + o) * TAU).sin() * 0.65 + 0.35).max(0.0)));
                }
                p
            }
            B::Happy | B::Composter | B::Mycelium | B::Dolphin | B::EggCrack => {
                let mut p = Self::moving(r, kind, at, v);
                p.hue([r.float() * 0.1 + 0.2; 3]);
                p.size *= r.float() * 0.6 + 0.5;
                p.velocity = p.velocity.map(|c| c * 0.02);
                (p.life, p.solid, p.way) = (late(r, 20.0), false, Way::Town);
                match what.kind {
                    B::Happy | B::EggCrack => p.hue([1.0; 3]),
                    B::Composter => {
                        p.hue([1.0; 3]);
                        p.life = 3 + r.int(5);
                    }
                    B::Dolphin => {
                        p.hue([0.3, 0.5, 1.0]);
                        p.color[3] = 1.0 - r.float() * 0.7;
                        p.life /= 2;
                    }
                    _ => {}
                }
                p
            }
            B::Poof | B::Snowflake | B::Spit => {
                let mut p = Self::still(r, kind, at);
                (p.gravity, p.friction) = if what.kind == B::Snowflake { (0.225, 1.0) } else { (-0.1, 0.9) };
                p.velocity = v.map(|c| c + (r.float() * 2.0 - 1.0) * 0.05);
                if what.kind == B::Snowflake {
                    p.size = 0.1 * (r.float() * r.float() + 1.0);
                    p.hue([0.923, 0.964, 0.999]);
                    p.way = Way::Snowflake;
                } else {
                    p.hue([r.float() * 0.3 + 0.7; 3]);
                    p.size = 0.1 * (r.float() * r.float() * 6.0 + 1.0);
                }
                if what.kind == B::Spit {
                    p.gravity = 0.5;
                }
                (p.life, p.aged) = (late(r, 16.0) + 2, true);
                p
            }
            B::Cloud | B::Sneeze => {
                let mut p = Self::moving(r, kind, at, [0.0; 3]);
                p.friction = 0.96;
                p.velocity = std::array::from_fn(|i| p.velocity[i] * 0.1 + v[i]);
                p.hue([1.0 - r.float() * 0.3; 3]);
                p.size *= 1.875;
                p.life = ((8.0 / (r.float() * 0.8 + 0.3)) as i32 as f32 * 2.5).max(1.0) as i32;
                (p.solid, p.curve, p.aged, p.way) = (false, Curve::Grows, true, Way::Cloud);
                if what.kind == B::Sneeze {
                    p.color = [0.22, 1.0, 0.53, 0.4];
                }
                p
            }
            B::Explosion | B::SonicBoom | B::Gust | B::SmallGust | B::Sweep => {
                let mut p = Self::moving(r, kind, at, [0.0; 3]);
                (p.glow, p.way, p.aged) = (Glow::Full, Way::Huge, true);
                p.velocity = [0.0; 3];
                p.hue([r.float() * 0.6 + 0.4; 3]);
                (p.life, p.size) = match what.kind {
                    B::Explosion => (6 + r.int(4), 2.0 * (1.0 - v[0] * 0.5)),
                    B::SonicBoom => (16, 1.5),
                    B::Sweep => (4, 1.0 - v[0] * 0.5),
                    _ => (12 + r.int(4), if what.kind == B::Gust { 1.0 } else { 0.15 }),
                };
                if matches!(what.kind, B::Gust | B::SmallGust) {
                    p.hue([1.0; 3]);
                }
                p
            }
            B::Cosy | B::Signal => {
                let far = what.kind == B::Signal;
                let mut p = Self::still(r, kind, at);
                p.size *= 3.0;
                (p.girth, p.life, p.gravity) = (0.25, r.int(50) + if far { 280 } else { 80 }, 3.0e-6);
                p.velocity = [v[0], v[1] + r.float() / 500.0, v[2]];
                p.color[3] = if far { 0.95 } else { 0.9 };
                p.way = Way::Campfire;
                p
            }
            B::Dust | B::Transition => {
                let mut p = Self::moving(r, kind, at, v);
                (p.friction, p.slides) = (0.96, true);
                p.velocity = p.velocity.map(|c| c * 0.1);
                p.size *= 0.75 * what.scale;
                p.life = (late(r, 8.0) as f32 * what.scale).max(1.0) as i32;
                let factor = r.float() * 0.4 + 0.6;
                let mut near = |c: f32| (r.float() * 0.2 + 0.8) * c * factor;
                let from = [what.color[0], what.color[1], what.color[2]].map(&mut near);
                p.hue(from);
                if what.kind == B::Transition {
                    // Sculk to redstone, the only pair the game has.
                    p.way = Way::Blend([from, [1.0, 0.0, 0.0].map(&mut near)]);
                }
                (p.curve, p.aged) = (Curve::Grows, true);
                p
            }
            B::SculkCharge | B::SculkPop => {
                let mut p = Self::moving(r, kind, at, v);
                let pop = what.kind == B::SculkPop;
                p.friction = 0.96;
                p.scaled(if pop { 1.0 } else { 1.5 });
                (p.solid, p.velocity, p.glow, p.aged) = (false, v, Glow::Full, true);
                p.life = if pop { r.int(4) + 6 } else { r.int(12) + 8 };
                p
            }
            B::Shriek => {
                let mut p = Self::moving(r, kind, at, [0.0; 3]);
                (p.size, p.life, p.velocity) = (0.85, 30, [0.0, 0.1, 0.0]);
                (p.glow, p.curve, p.way) = (Glow::Full, Curve::Shriek, Way::Waits(what.scale as i32));
                p
            }
            B::Vibration | B::Trail => {
                let (to, ticks) = what.goal.unwrap_or((at, 10));
                let mut p = Self::moving(r, kind, at, v);
                (p.size, p.life, p.solid, p.glow, p.way) = (if what.kind == B::Trail { 0.26 } else { 0.3 }, ticks, false, Glow::Full, Way::To(to));
                if what.kind == B::Trail {
                    p.hue([0, 1, 2].map(|i| (what.color[i] * (0.875 + r.float() * 0.25)).min(1.0)));
                }
                p
            }
            // `FireworkParticles.SparkParticle`.
            B::Firework => {
                let mut p = Self::still(r, kind, at);
                p.velocity = v;
                p.size *= 0.75;
                (p.life, p.glow, p.aged) = (48 + r.int(12), Glow::Full, true);
                (p.friction, p.gravity) = (0.91, 0.1);
                p.hue([what.color[0], what.color[1], what.color[2]]);
                p.way = Way::Fades(None);
                p
            }
            B::Totem | B::EndRod => {
                let mut p = Self::still(r, kind, at);
                p.velocity = v;
                p.size *= 0.75;
                (p.life, p.glow, p.aged) = (60 + r.int(12), Glow::Full, true);
                if what.kind == B::Totem {
                    (p.friction, p.gravity) = (0.6, 1.25);
                    let gold = r.int(4) == 0;
                    p.hue(if gold { [0.6 + r.float() * 0.2, 0.6 + r.float() * 0.3, r.float() * 0.2] } else { [0.1 + r.float() * 0.2, 0.4 + r.float() * 0.3, r.float() * 0.2] });
                    p.way = Way::Fades(None);
                } else {
                    (p.friction, p.gravity, p.solid) = (0.91, 0.0125, false);
                    p.way = Way::Fades(Some([0.949, 0.871, 0.788]));
                }
                p
            }
            B::Cherry | B::PaleOak | B::Leaves | B::RedPoplar | B::OrangePoplar | B::YellowPoplar => {
                let cherry = what.kind == B::Cherry;
                let (fall, side, scale) = if cherry { (0.25, 2.0, 1.0) } else { (0.07, 10.0, 2.0) };
                let mut p = Self::still(r, kind, at);
                let mut sign = |a: f32| if r.int(2) == 0 { -a } else { a };
                let (roll, spin) = (sign(30.0f32.to_radians()), sign(5.0f32.to_radians()));
                (p.life, p.gravity, p.friction) = (300, fall * 1.2 * 0.0025, 1.0);
                p.size = scale * if r.int(2) == 0 { 0.05 } else { 0.075 };
                p.girth = p.size;
                p.velocity[1] = if cherry { 0.0 } else { -0.021 };
                let c = r.float();
                let a = (c * 60.0).to_radians();
                if what.kind == B::Leaves {
                    p.color = what.color;
                }
                p.way = Way::Leaves { roll, spin, flow: cherry, side: if cherry { [a.cos() * side, a.sin() * side] } else { [side; 2] }, period: (1000.0 + c * 3000.0).to_radians() };
                p
            }
            B::Effect | B::InstantEffect | B::EntityEffect | B::Witch | B::Infested => {
                let off = [0.5 - r.float(), v[1], 0.5 - r.float()];
                let mut p = Self::moving(r, kind, at, off);
                (p.friction, p.gravity, p.slides, p.solid) = (0.96, -0.1, true, false);
                p.velocity[1] *= 0.2;
                if v[0] == 0.0 && v[2] == 0.0 {
                    (p.velocity[0], p.velocity[2]) = (p.velocity[0] * 0.1, p.velocity[2] * 0.1);
                }
                p.size *= 0.75;
                p.life = late(r, 8.0);
                match what.kind {
                    B::Witch => {
                        let b = r.float() * 0.5 + 0.35;
                        p.hue([b, 0.0, b]);
                    }
                    B::Infested => {}
                    _ => p.color = what.color,
                }
                if matches!(what.kind, B::Effect | B::InstantEffect) {
                    p.powered(what.scale);
                }
                (p.way, p.aged) = (Way::Spell(p.color[3]), true);
                p
            }
            B::Glow | B::WaxOn | B::WaxOff | B::Scrape | B::Spark => {
                let glows = what.kind == B::Glow;
                let off = if glows { [0.5 - r.float(), v[1], 0.5 - r.float()] } else { [0.0; 3] };
                let mut p = Self::moving(r, kind, at, off);
                (p.friction, p.slides, p.solid, p.glow, p.aged) = (0.96, true, false, Glow::Age(1), true);
                p.size *= 0.75;
                let (color, by, life) = match what.kind {
                    B::Spark => ([1.0, 0.9, 1.0], 0.25, r.int(2) + 2),
                    B::Glow => {
                        p.velocity[1] *= 0.2;
                        if v[0] == 0.0 && v[2] == 0.0 {
                            (p.velocity[0], p.velocity[2]) = (p.velocity[0] * 0.1, p.velocity[2] * 0.1);
                        }
                        (if r.int(2) == 0 { [0.6, 1.0, 0.8] } else { [0.08, 0.4, 0.4] }, 0.0, late(r, 8.0))
                    }
                    B::WaxOn => ([0.91, 0.55, 0.08], 0.01, r.int(30) + 10),
                    B::WaxOff => ([1.0, 0.9, 1.0], 0.01, r.int(30) + 10),
                    _ => (if r.int(2) == 0 { [0.29, 0.58, 0.51] } else { [0.43, 0.77, 0.62] }, 0.01, r.int(30) + 10),
                };
                p.hue(color);
                if !glows {
                    let half = if what.kind == B::Spark { 1.0 } else { 0.5 };
                    p.velocity = [v[0] * by * half, v[1] * by, v[2] * by * half];
                }
                p.life = life;
                p
            }
            B::Ink | B::GlowInk => {
                let mut p = Self::still(r, kind, at);
                (p.friction, p.size, p.velocity) = (0.92, 0.5, v);
                p.life = (0.5 * 12.0 / (r.float() * 0.8 + 0.2)) as i32;
                (p.solid, p.aged, p.way) = (false, true, Way::Ink);
                if what.kind == B::GlowInk {
                    p.glow = Glow::Full;
                    p.hue([0.2, 0.8, 0.6]);
                } else {
                    p.hue([0.0; 3]);
                }
                p
            }
            B::Firefly => {
                let mut p = Self::moving(r, kind, at, [0.0; 3]);
                (p.slides, p.friction, p.solid) = (true, 0.96, true);
                p.size *= 0.75 * 1.5;
                p.velocity = p.velocity.map(|c| c * 0.8);
                (p.life, p.glow, p.way) = (r.int(100) + 200, Glow::Firefly, Way::Firefly);
                p.color[3] = 0.0;
                p
            }
            B::PauseGrowth | B::ResetGrowth => {
                let mut p = Self::moving(r, kind, at, v);
                p.velocity = [v[0], v[1] + if what.kind == B::ResetGrowth { 0.03 } else { -0.03 }, v[2]];
                p.size *= r.float() * 0.6 + 0.5;
                p.life = 8;
                p
            }
            B::SulfurGoo => {
                let mut p = Self::moving(r, kind, at, [0.0; 3]);
                (p.gravity, p.size) = (1.0, p.size / 2.0);
                p.velocity = std::array::from_fn(|i| p.velocity[i] * 0.1 + v[i]);
                p
            }
        }
    }

    /// `Particle.move`: what is in the way is only asked about where it is going to be.
    fn shift(&mut self, w: &dyn World, d: Vec3) {
        if self.stuck {
            return;
        }
        let to = plus(self.at, d);
        let cell = |p: [f64; 3]| p.map(|v| v.floor() as i32);
        let free = !self.solid || {
            let [x, y, z] = cell(to);
            w.info(x, y, z).is_none_or(|i| i.boxes.is_empty())
        };
        if free {
            (self.at, self.landed) = (to, false);
            return;
        }
        let got = sweep(self.at, d, [self.girth, self.girth], w);
        self.at = plus(self.at, got);
        self.stuck = d[1].abs() >= 1e-5 && got[1].abs() < 1e-5;
        self.landed = got[1] != d[1] && d[1] < 0.0;
        for i in [0, 2] {
            if got[i] != d[i] {
                self.velocity[i] = 0.0;
            }
        }
    }
    /// `Particle.tick`.
    fn base(&mut self, w: &dyn World) {
        self.velocity[1] -= 0.04 * self.gravity;
        let y = self.at[1];
        self.shift(w, self.velocity);
        if self.slides && self.at[1] == y {
            (self.velocity[0], self.velocity[2]) = (self.velocity[0] * 1.1, self.velocity[2] * 1.1);
        }
        self.velocity = self.velocity.map(|c| c * self.friction);
        self.slow();
    }
    fn slow(&mut self) {
        if self.landed {
            (self.velocity[0], self.velocity[2]) = (self.velocity[0] * 0.7, self.velocity[2] * 0.7);
        }
    }
    /// What it is in: the liquid, if it lies under its top.
    fn drowned(&self, w: &dyn World) -> bool {
        let b = self.at.map(|v| v.floor() as i32);
        w.info(b[0], b[1], b[2]).is_some_and(|i| i.fluid && self.at[1] < b[1] as f64 + if i.amount >= 8 || i.falling { 0.89 } else { i.amount as f64 / 9.0 })
    }

    /// One tick; what comes of it goes into `more`. False when it is over.
    pub fn tick(&mut self, w: &dyn World, r: &mut Random, more: &mut Vec<(Bit, [f64; 3], Vec3)>) -> bool {
        self.last = self.at;
        self.roll[0] = self.roll[1];
        if let Way::Waits(n) = self.way
            && n > 0
        {
            self.way = Way::Waits(n - 1);
            return true;
        }
        self.age += 1;
        if self.age > self.life {
            if self.way == Way::Drip(Drip::Hang) || self.way == Way::Drip(Drip::Cool) {
                let next = match self.kind {
                    Speck::Bit(Bit::DrippingWater) => Bit::FallingWater,
                    Speck::Bit(Bit::DrippingLava) => Bit::FallingLava,
                    Speck::Bit(Bit::DrippingHoney) => Bit::FallingHoney,
                    _ => Bit::FallingTear,
                };
                more.push((next, self.at, self.velocity));
            }
            return false;
        }
        let t = self.age as f32 / self.life as f32;
        match self.way {
            Way::Plain | Way::Waits(_) => self.base(w),
            Way::Lava => {
                self.base(w);
                if r.float() > t {
                    more.push((Bit::Smoke, self.at, self.velocity));
                }
            }
            Way::Drip(d) => {
                if d == Drip::Cool {
                    self.hue([1.0, 16.0 / (self.age + 16) as f32, 4.0 / (self.age + 8) as f32]);
                }
                self.velocity[1] -= self.gravity;
                self.shift(w, self.velocity);
                match d {
                    Drip::Hang | Drip::Cool => self.velocity = self.velocity.map(|c| c * 0.02),
                    Drip::Fall(next) if self.landed => {
                        self.gone = true;
                        more.extend(next.map(|n| (n, self.at, [0.0; 3])));
                    }
                    _ => {}
                }
                self.velocity = self.velocity.map(|c| c * 0.98);
                self.gone |= self.drowned(w);
            }
            Way::Drop => {
                self.velocity[1] -= self.gravity;
                self.shift(w, self.velocity);
                self.velocity = self.velocity.map(|c| c * 0.98);
                self.gone |= self.landed && r.int(2) == 0 || self.drowned(w);
                self.slow();
            }
            Way::Bubble => {
                self.velocity[1] += 0.002;
                self.shift(w, self.velocity);
                self.velocity = self.velocity.map(|c| c * 0.85);
                self.gone |= !self.drowned(w);
            }
            Way::Rising => {
                self.base(w);
                if !self.drowned(w) {
                    self.gone = true;
                    if self.kind == Speck::Bit(Bit::BubbleUp) && r.int(2) == 0 {
                        more.push((Bit::BubblePop, self.at, [0.0; 3]));
                    }
                }
            }
            Way::Pop => {
                self.velocity[1] -= self.gravity;
                self.shift(w, self.velocity);
            }
            Way::Sinks(a) => {
                self.velocity = [(self.velocity[0] + 0.5 * a.cos()) * 0.07, self.velocity[1], (self.velocity[2] + 0.5 * a.sin()) * 0.07];
                self.shift(w, self.velocity);
                self.gone |= !self.drowned(w);
                self.way = Way::Sinks(a + 0.08);
            }
            Way::Town => {
                self.shift(w, self.velocity);
                self.velocity = self.velocity.map(|c| c * 0.99);
            }
            Way::Portal(from) => {
                let pos = 1.0 - (-t + t * t * 2.0);
                let v = self.velocity;
                self.at = plus(from, [v[0] * pos, v[1] * pos + 1.0 - t, v[2] * pos]);
            }
            Way::Reverse => self.at = plus(self.at, self.velocity.map(|c| c * t)),
            Way::Towards(from) => {
                let v = self.velocity;
                self.at = plus(from, [v[0] * (1.0 - t), v[1] * (1.0 - t) - t.powi(4) * 1.2, v[2] * (1.0 - t)]);
            }
            Way::Huge => {}
            Way::Campfire => {
                for i in [0, 2] {
                    self.velocity[i] += r.float() / 5000.0 * if r.int(2) == 0 { 1.0 } else { -1.0 };
                }
                self.velocity[1] -= self.gravity;
                self.shift(w, self.velocity);
                if self.age >= self.life - 60 {
                    self.color[3] -= 0.015;
                }
                self.gone |= self.color[3] <= 0.0;
            }
            Way::Fades(to) => {
                self.base(w);
                if self.age > self.life / 2 {
                    self.color[3] = 1.0 - (self.age - self.life / 2) as f32 / self.life as f32;
                    if let Some(to) = to {
                        (0..3).for_each(|i| self.color[i] += (to[i] - self.color[i]) * 0.2);
                    }
                }
            }
            Way::Spell(clear) => {
                self.base(w);
                self.color[3] += (clear - self.color[3]) * 0.05;
            }
            Way::Cloud => self.base(w),
            Way::Leaves { roll, spin, flow, side, period } => {
                let (x, z) = if flow {
                    (side[0] * t.powf(1.25), side[1] * t.powf(1.25))
                } else {
                    (t * (t * period).cos() * side[0], t * (t * period).sin() * side[1])
                };
                self.velocity = [self.velocity[0] + x * 0.0025, self.velocity[1] - self.gravity, self.velocity[2] + z * 0.0025];
                let roll = roll + spin / 20.0;
                self.roll[1] += roll / 20.0;
                self.shift(w, self.velocity);
                self.gone |= self.landed || self.age > 1 && (self.velocity[0] == 0.0 || self.velocity[2] == 0.0);
                self.way = Way::Leaves { roll, spin, flow, side, period };
            }
            Way::Settles(speed) => {
                self.roll[1] += PI * speed * 2.0;
                if self.landed {
                    self.roll = [0.0; 2];
                }
                self.shift(w, self.velocity);
                self.velocity[1] = (self.velocity[1] - 0.003).max(-0.14);
            }
            Way::Snowflake => {
                self.base(w);
                self.velocity = [self.velocity[0] * 0.95, self.velocity[1] * 0.9, self.velocity[2] * 0.95];
            }
            Way::Crit => {
                self.base(w);
                (self.color[1], self.color[2]) = (self.color[1] * 0.96, self.color[2] * 0.9);
            }
            Way::Plume => {
                (self.gravity, self.friction) = (self.gravity * 0.88, self.friction * 0.92);
                self.base(w);
            }
            Way::Wake => {
                self.velocity[1] -= self.gravity;
                self.shift(w, self.velocity);
                self.velocity = self.velocity.map(|c| c * 0.98);
                self.frame = self.age as u8 % 4;
            }
            Way::Ink => {
                self.base(w);
                if self.age > self.life / 2 {
                    self.color[3] = 1.0 - (self.age - self.life / 2) as f32 / self.life as f32;
                }
                if !self.drowned(w) {
                    self.velocity[1] -= 0.0074;
                }
            }
            Way::Firefly => {
                self.base(w);
                let b = self.at.map(|v| v.floor() as i32);
                self.gone |= w.block(b[0], b[1], b[2]).is_some_and(|b| b != 0);
                self.color[3] = fade(t, 0.3, 0.5);
                if r.float() > 0.95 || self.age == 1 {
                    self.velocity = [0; 3].map(|_| -0.05 + 0.1 * r.float());
                }
            }
            Way::To(goal) => {
                let left = (self.life - self.age).max(1) as f64;
                (0..3).for_each(|i| self.at[i] += (goal[i] - self.at[i]) / left);
            }
            Way::Gas => {
                self.base(w);
                let half = self.life as f32 / 2.0;
                if self.age as f32 > half {
                    self.color[3] = (self.life as f32 - (self.age as f32 - half)) / self.life as f32;
                }
            }
            Way::Blend([from, to]) => {
                self.base(w);
                let t = self.age as f32 / (self.life as f32 + 1.0);
                self.hue(std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t));
            }
        }
        !self.gone
    }

    /// Half its side, `part` of a tick on.
    pub fn half(&self, part: f32) -> f32 {
        let t = (self.age as f32 + part) / self.life.max(1) as f32;
        self.size
            * match self.curve {
                Curve::Same => 1.0,
                Curve::Grows => (t * 32.0).clamp(0.0, 1.0),
                Curve::Flame => 1.0 - t * t * 0.5,
                Curve::Lava => 1.0 - t * t,
                Curve::Portal => 1.0 - (1.0 - t) * (1.0 - t),
                Curve::Reverse => 1.0 - t / 1.5,
                Curve::Shriek => (t * 0.75).clamp(0.0, 1.0),
            }
    }
    /// Which of `n` pictures it shows.
    pub fn frame(&self, n: usize) -> usize {
        if self.aged { (self.age.max(0) as usize * (n - 1) / self.life.max(1) as usize).min(n - 1) } else { self.frame as usize % n }
    }
    /// The light on it, given that of its place.
    pub fn lit(&self, place: Vec3, part: f32) -> Vec3 {
        let t = ((self.age as f32 + part) / self.life.max(1) as f32).clamp(0.0, 1.0);
        let more = |t: f32| place.map(|l| l + (1.0 - l).max(0.0) * t);
        match self.glow {
            Glow::World => place,
            Glow::Full => [1.0; 3],
            Glow::Age(n) => more(t.powi(n)),
            Glow::Firefly => [fade(t, 0.1, 0.3); 3],
        }
    }
    /// Its colour, `part` of a tick on.
    pub fn shade(&self, part: f32) -> [f32; 4] {
        let mut c = self.color;
        if let (Way::Towards(_), true) = (self.way, self.kind == Speck::Bit(Bit::Enchant)) {
            c[3] = ((self.age as f32 + part) / self.life as f32).clamp(0.0, 1.0);
        }
        c
    }
    /// Lies as a ring in the air instead of facing the eye.
    pub fn ring(&self) -> bool {
        self.kind == Speck::Bit(Bit::Shriek)
    }
}
/// `FireflyParticle.getFadeAmount`: in over the first part, out over the last.
fn fade(t: f32, first: f32, last: f32) -> f32 {
    if t >= 1.0 - last { (1.0 - t) / last } else if t <= first { t / first } else { 1.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::tests::Field;


    #[test]
    fn all_of_them_end_and_none_goes_through_the_floor() {
        let w = Field::new();
        let mut r = Random::new(5);
        for &kind in Bit::ALL {
            for _ in 0..20 {
                let mut p = Particle::new(&mut r, kind.into(), [0.5, 65.2, 0.5], [0.0; 3]);
                let mut n = 0;
                while p.tick(&w, &mut r, &mut Vec::new()) {
                    n += 1;
                    assert!(n < 1100 && p.at.iter().all(|c| c.is_finite()), "{kind:?}");
                    assert!(p.at[1] > 63.99 || !p.solid || p.way != Way::Plain, "{kind:?} at {:?}", p.at);
                }
            }
        }
    }
    #[test]
    fn a_drop_hangs_then_falls_then_splashes() {
        let w = Field::new();
        let mut r = Random::new(9);
        let (mut kind, mut at, mut seen) = (Bit::DrippingWater, [0.5, 67.0, 0.5], Vec::new());
        loop {
            seen.push(kind);
            let (mut p, mut more) = (Particle::new(&mut r, kind.into(), at, [0.0; 3]), Vec::new());
            while p.tick(&w, &mut r, &mut more) {}
            let Some(next) = more.pop() else { break };
            (kind, at) = (next.0, next.1);
        }
        assert_eq!(seen, [Bit::DrippingWater, Bit::FallingWater, Bit::Splash]);
        assert!(at[1] < 64.02, "splashes on the floor, not at {}", at[1]);
    }
}
