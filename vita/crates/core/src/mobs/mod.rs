//! Mobs. Their behaviour is Minecraft's, ported from Horizon's `horizon-client/src/mobs`: goals, way finding, head and
//! body turning, and the ways each kind has of walking, swimming and flying.
pub mod goals;
pub mod kinds;
pub mod path;
mod travel;
mod ways;

use crate::blocks::World;
use crate::items::Thing;
use crate::math::Vec3;
use crate::random::Random;
use crate::sound::{Cry, Sound};
use goals::{Cx, Goals};
pub use kinds::{Class, Goes, Kind, Species, Young};
pub use ways::{Place, finish, grow, room};
use path::{Costs, Medium, Path, Walker};

/// What is true of a mob for a while or for good.
pub mod flag {
    pub const TAME: u32 = 1;
    /// Told to sit, or sitting by itself.
    pub const SIT: u32 = 1 << 1;
    pub const ANGRY: u32 = 1 << 2;
    pub const SHORN: u32 = 1 << 3;
    /// Bees: carries nectar, has lost its sting.
    pub const NECTAR: u32 = 1 << 4;
    pub const STUNG: u32 = 1 << 5;
    /// Winds a crossbow, or flies at its prey.
    pub const CHARGE: u32 = 1 << 6;
    /// Bats: hangs.
    pub const REST: u32 = 1 << 7;
    pub const SLEEP: u32 = 1 << 8;
    /// Foxes: in a leap, crouched before it, and with the head in the snow after it.
    pub const POUNCE: u32 = 1 << 9;
    pub const CROUCH: u32 = 1 << 10;
    pub const PLANTED: u32 = 1 << 11;
    /// Turtles: carries eggs, lays them.
    pub const EGG: u32 = 1 << 12;
    pub const LAYING: u32 = 1 << 13;
    pub const EATS: u32 = 1 << 14;
    pub const SCARED: u32 = 1 << 15;
    pub const DANCE: u32 = 1 << 16;
    /// Goats that have lost a horn, and those that scream.
    pub const LEFT_LOST: u32 = 1 << 17;
    pub const RIGHT_LOST: u32 = 1 << 18;
    pub const SCREAMS: u32 = 1 << 19;
    /// Armadillos: rolled up.
    pub const SHELL: u32 = 1 << 20;
    /// Creakings: looked at.
    pub const STILL: u32 = 1 << 21;
    /// Never goes away by itself.
    pub const KEEP: u32 = 1 << 22;
    /// Has a ridden mount's place in the world, or came with one.
    pub const TRAP: u32 = 1 << 23;
    /// Those kept with a saved mob.
    pub const KEPT: u32 = TAME | SIT | SHORN | NECTAR | STUNG | EGG | LEFT_LOST | RIGHT_LOST | SCREAMS | KEEP | TRAP;
}

/// Whom a mob is after, or who struck it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    Player,
    Mob(u32),
}
/// What a blow leaves behind, and for how many ticks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ill {
    Poison(i32),
    Slow(i32),
    Hunger(i32),
    Weak(i32),
    Fire(i32),
    /// Darkness before the eyes.
    Dark(i32),
    /// Tired arms.
    Fatigue(i32),
    Freeze(i32),
}
/// What flies from one to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shot {
    Arrow,
    /// Arrows of strays, bogged and parched.
    Slow,
    Poison,
    Weak,
    Trident,
    Spit,
    /// A frostbite's.
    Ice,
    Wind,
    /// Witches': harm, slowness, poison and weakness, by the liquid's colour.
    Potion(Ill),
    Harm,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dust {
    Smoke,
    Heart,
    Angry,
    Portal,
    Splash,
    Ink,
    GlowInk,
    Slime,
    Snow,
    Spell,
    Nectar,
    Happy,
    Boom,
}

/// What a mob does to the world around it, carried out after all have moved.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// `push` is how hard it is thrown back besides.
    Hurt { who: Who, damage: f32, from: [f64; 3], by: u32, ill: Option<Ill>, push: f32 },
    Shoot { shot: Shot, from: [f64; 3], velocity: Vec3, by: u32, damage: f32 },
    Explode { at: [f64; 3], power: f32 },
    /// `partner` rests too.
    Baby { species: Species, at: [f64; 3], color: u8, look: u8, partner: u32 },
    Graze { at: [i32; 3] },
    /// `high` is the pitch: the young have higher voices.
    Sound { sound: Sound, at: [f64; 3], high: f32 },
    /// Leaves an item: eggs, scutes.
    Drop { name: &'static str, count: u8, at: [f64; 3] },
    /// Sets a block by its name, `air` for none; `old` must still be there.
    Put { at: [i32; 3], name: String, loud: bool },
    /// More of them: what slimes split into, what an evoker calls.
    Birth { species: Species, at: [f64; 3], size: i32, look: u8, baby: bool, by: u32 },
    Dust { dust: Dust, at: [f64; 3], spread: f32, count: u8 },
    /// Goes into the hive at this place.
    Hive { by: u32, at: [i32; 3] },
    /// Calls others of its kind to its foe.
    Call { by: u32, who: Who, reach: f64 },
    /// Fangs come out of the ground.
    Fangs { at: [f64; 3], wait: i32, by: u32 },
    /// It takes one of the item it is after.
    Take { by: u32, at: [f64; 3] },
}

/// The player as mobs see them.
#[derive(Clone, Copy, Debug)]
pub struct Prey {
    pub at: [f64; 3],
    pub eye: [f64; 3],
    pub alive: bool,
    /// Creative players are left alone.
    pub hunted: bool,
    pub holds: Option<Thing>,
    pub sneaks: bool,
    pub velocity: Vec3,
    /// The way they look.
    pub sight: Vec3,
}
/// Another mob as mobs see it.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub id: u32,
    pub species: Species,
    pub at: [f64; 3],
    pub width: f32,
    pub height: f32,
    pub eye: f32,
    pub baby: bool,
    pub in_love: bool,
    pub tame: bool,
    pub wet: bool,
    pub size: i32,
    pub foe: Option<Who>,
    pub velocity: Vec3,
}
/// Someone a mob is after, wherever they are now.
#[derive(Clone, Copy, Debug)]
pub struct Foe {
    pub who: Who,
    pub at: [f64; 3],
    pub eye: [f64; 3],
    pub width: f32,
    pub height: f32,
    pub velocity: Vec3,
    pub wet: bool,
}
/// Something that lies about, as those see it that pick things up.
#[derive(Clone, Copy, Debug)]
pub struct Lying {
    pub item: Thing,
    pub at: [f64; 3],
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Move {
    #[default]
    Wait,
    To([f64; 3]),
    Jumping,
    Strafe(f32, f32),
}
#[derive(Clone, Debug, Default)]
pub struct Nav {
    pub path: Option<Path>,
    pub speed: f32,
    tick: i32,
    stuck_check: i32,
    stuck_at: [f64; 3],
    node: [i32; 3],
    node_ticks: i32,
}
#[derive(Clone, Copy, Debug, Default)]
struct Look {
    at: [f64; 3],
    yaw_speed: f32,
    pitch_max: f32,
    ticks: i32,
}

/// What is drawn between two ticks.
#[derive(Clone, Copy, Debug, Default)]
pub struct Shown {
    pub at: [f64; 3],
    pub yaw: f32,
    pub head_yaw: f32,
    pub pitch: f32,
    pub limb: f32,
    pub limb_speed: f32,
    pub swell: f32,
    pub swing: f32,
    pub v: [f32; 8],
}

#[derive(Clone, Debug)]
pub struct Mob {
    pub id: u32,
    pub species: Species,
    /// The middle of the feet.
    pub at: [f64; 3],
    pub velocity: Vec3,
    /// Degrees, as Minecraft counts them.
    pub yaw: f32,
    pub head_yaw: f32,
    pub body_yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub wet: bool,
    /// Its eyes are under water.
    pub under: bool,
    pub bumped: bool,
    pub health: f32,
    /// What it had when it was whole, how fast it is and how hard it hits.
    pub most: f32,
    pub pace: f32,
    pub might: f32,
    /// Ticks lived; below zero a baby's time to grow.
    pub age: i32,
    pub growth: i32,
    pub love: i32,
    pub hurt: i32,
    pub dying: i32,
    pub fire: i32,
    pub air: i32,
    pub fall: f32,
    /// The last tick it was hurt, for panic, who did it, and whether the player ever did.
    pub hurt_at: i32,
    pub struck: Option<Who>,
    pub by_player: bool,
    pub ills: Vec<Ill>,
    pub random: Random,
    pub foe: Option<Who>,
    pub raised: bool,
    /// Which of its kind's coats it wears, what is over it, and the colour of its wool or collar.
    pub look: u8,
    pub second: u8,
    pub color: u8,
    pub size: i32,
    pub flags: u32,
    /// Its own counters, clocks of motions (`i32::MIN` when still) and what its pose is made from. Each kind has its
    /// own use for them.
    pub count: [i32; 8],
    pub clock: [i32; 6],
    pub v: [f32; 8],
    pub home: Option<[i32; 3]>,
    /// Where those fly or push themselves that follow no path.
    pub aim: [f64; 3],
    /// A block it carries, and an item in its hand or mouth.
    pub carries: u16,
    pub held: Option<Thing>,
    pub mount: Option<u32>,
    pub rider: Option<u32>,
    /// Who called it: an evoker its vexes.
    pub owner: Option<u32>,
    pub becomes: Option<Species>,
    /// The door it went through and has to shut.
    door: Option<[i32; 3]>,
    pub drawing: i32,
    pub swell_dir: i32,
    pub swell: i32,
    pub graze: i32,
    pub idle: i32,
    pub nav: Nav,
    pub moving: Move,
    speed: f32,
    pub speed_now: f32,
    ahead: f32,
    side: f32,
    up: f32,
    jump: bool,
    jump_wait: i32,
    /// It hangs in the air and does not fall.
    afloat: bool,
    look_at: Look,
    steady_head: f32,
    steady: i32,
    sees: (i32, Option<Who>, bool),
    limb: f32,
    limb_speed: f32,
    flapping: f32,
    swing: i32,
    talk: i32,
    step: f32,
    thud: f32,
    goals: Goals,
    last: Shown,
}

pub fn wrap(d: f32) -> f32 {
    (d + 180.0).rem_euclid(360.0) - 180.0
}
fn toward(from: f32, to: f32, most: f32) -> f32 {
    from + wrap(to - from).clamp(-most, most)
}
/// The turn that keeps `turning` within `most` degrees of `target`.
fn near(turning: f32, target: f32, most: f32) -> f32 {
    target - wrap(target - turning).clamp(-most, most)
}
pub fn distance2(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}
/// The turn that looks from one place to another, and the nod.
pub fn facing(from: [f64; 3], to: [f64; 3]) -> (f32, f32) {
    let d: [f64; 3] = std::array::from_fn(|i| to[i] - from[i]);
    ((d[2].atan2(d[0]) as f32).to_degrees() - 90.0, -(d[1].atan2((d[0] * d[0] + d[2] * d[2]).sqrt()) as f32).to_degrees())
}
/// The way something with this turn and nod looks.
pub fn ahead(yaw: f32, pitch: f32) -> Vec3 {
    let ((s, c), (sp, cp)) = (yaw.to_radians().sin_cos(), pitch.to_radians().sin_cos());
    [-s * cp, -sp, c * cp]
}

/// Blocks a search looks at before it takes the best way so far. Minecraft allows a pig as many, a zombie twice that.
const NODES: usize = 192;
/// Ticks a baby takes to grow up, and a parent to be ready again.
pub const CHILDHOOD: i32 = 24000;
const REST: i32 = 6000;
/// Ticks a creeper swells before it bursts.
pub const FUSE: i32 = 30;
/// Ticks one holds its breath.
const BREATH: i32 = 300;

impl Mob {
    pub fn new(id: u32, species: Species, at: [f64; 3], yaw: f32, seed: u64) -> Self {
        let mut random = Random::new(seed ^ (id as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let k = species.kind();
        let talk = random.int(k.talk);
        let mut m = Self {
            id,
            species,
            at,
            velocity: [0.0; 3],
            yaw,
            head_yaw: yaw,
            body_yaw: yaw,
            pitch: 0.0,
            on_ground: false,
            wet: false,
            under: false,
            bumped: false,
            health: k.health,
            most: k.health,
            pace: k.speed,
            might: k.damage,
            age: 0,
            growth: 0,
            love: 0,
            hurt: 0,
            dying: 0,
            fire: 0,
            air: BREATH,
            fall: 0.0,
            hurt_at: -1000,
            struck: None,
            by_player: false,
            ills: Vec::new(),
            random,
            foe: None,
            raised: false,
            look: 0,
            second: 0,
            color: 0,
            size: 1,
            flags: 0,
            count: [0; 8],
            clock: [i32::MIN; 6],
            v: [0.0; 8],
            home: None,
            aim: at,
            carries: 0,
            held: None,
            mount: None,
            rider: None,
            owner: None,
            becomes: None,
            door: None,
            drawing: 0,
            swell_dir: -1,
            swell: 0,
            graze: 0,
            idle: 0,
            nav: Nav::default(),
            moving: Move::Wait,
            speed: 0.0,
            speed_now: 0.0,
            ahead: 0.0,
            side: 0.0,
            up: 0.0,
            jump: false,
            jump_wait: 0,
            afloat: false,
            look_at: Look::default(),
            steady_head: yaw,
            steady: 0,
            sees: (-1, None, false),
            limb: 0.0,
            limb_speed: 0.0,
            flapping: 1.0,
            swing: 0,
            talk,
            step: 0.0,
            thud: 0.0,
            goals: Goals::of(species),
            last: Shown::default(),
        };
        ways::born(&mut m);
        m.last = m.now();
        m
    }
    /// Takes the way it stands for the way it stood.
    pub fn settle(&mut self) {
        self.last = self.now();
    }
    fn now(&self) -> Shown {
        Shown {
            at: self.at,
            yaw: self.body_yaw,
            head_yaw: self.head_yaw,
            pitch: self.pitch,
            limb: self.limb,
            limb_speed: self.limb_speed,
            swell: self.swell as f32 / FUSE as f32,
            swing: self.swing as f32 / 6.0,
            v: self.v,
        }
    }
    /// How it stands `part` of the way from the last tick to this one.
    pub fn shown(&self, part: f32) -> Shown {
        let (a, b) = (&self.last, self.now());
        let mix = |a: f32, b: f32| a + (b - a) * part;
        let turn = |a: f32, b: f32| a + wrap(b - a) * part;
        Shown {
            at: std::array::from_fn(|i| a.at[i] + (b.at[i] - a.at[i]) * part as f64),
            yaw: turn(a.yaw, b.yaw),
            head_yaw: turn(a.head_yaw, b.head_yaw),
            pitch: mix(a.pitch, b.pitch),
            limb: mix(a.limb, b.limb),
            limb_speed: mix(a.limb_speed, b.limb_speed).min(1.0),
            swell: mix(a.swell, b.swell),
            swing: if b.swing > a.swing { a.swing } else { mix(a.swing, b.swing) },
            v: std::array::from_fn(|i| mix(a.v[i], b.v[i])),
        }
    }
    pub fn kind(&self) -> &'static Kind {
        self.species.kind()
    }
    pub fn is(&self, f: u32) -> bool {
        self.flags & f != 0
    }
    pub fn set(&mut self, f: u32, yes: bool) {
        self.flags = if yes { self.flags | f } else { self.flags & !f };
    }
    pub fn holds(&self, name: &str) -> bool {
        self.held.is_some_and(|t| t.name() == name)
    }
    /// Starts one of its motions, or stops it.
    fn play(&mut self, i: usize, yes: bool) {
        if !yes {
            self.clock[i] = i32::MIN;
        } else if self.clock[i] == i32::MIN {
            self.clock[i] = self.age;
        }
    }
    pub fn alive(&self) -> bool {
        self.health > 0.0
    }
    pub fn baby(&self) -> bool {
        self.growth < 0
    }
    pub fn most_health(&self) -> f32 {
        self.most
    }
    pub fn speed_wanted(&self) -> f32 {
        self.speed
    }
    /// How much larger or smaller it is than others of its kind, besides being young.
    pub fn scale(&self) -> f32 {
        match self.species {
            Species::Slime | Species::SulfurCube => self.size as f32,
            Species::Pufferfish => [0.5, 0.7, 1.0][self.size.clamp(0, 2) as usize],
            Species::Salmon => [0.5, 1.0, 1.5][self.size.clamp(0, 2) as usize],
            _ => 1.0,
        }
    }
    fn body(&self) -> [f32; 3] {
        let k = self.kind();
        match k.young {
            Young::Of(w, h, e) if self.baby() => [w, h, e],
            _ => [k.width, k.height, k.eye].map(|v| v * self.scale()),
        }
    }
    pub fn width(&self) -> f32 {
        self.body()[0]
    }
    pub fn height(&self) -> f32 {
        // A camel that sits is lower.
        if self.species == Species::Camel && self.is(flag::SIT) { self.body()[1] - 1.43 * if self.baby() { 0.6 } else { 1.0 } } else { self.body()[1] }
    }
    pub fn eye(&self) -> [f64; 3] {
        [self.at[0], self.at[1] + self.body()[2] as f64, self.at[2]]
    }
    /// How far a guardian's eye is turned up.
    pub fn eye_up(&self) -> f32 {
        if self.pitch < -10.0 { 0.0 } else { 1.0 }
    }
    /// Its box, a little larger for the pointer's sake when `grow` is.
    pub fn bounds(&self, grow: f64) -> [f64; 6] {
        let h = self.width() as f64 / 2.0 + grow;
        [self.at[0] - h, self.at[1] - grow, self.at[2] - h, self.at[0] + h, self.at[1] + self.height() as f64 + grow, self.at[2] + h]
    }
    pub fn seen(&self) -> Seen {
        let [width, height, eye] = self.body();
        Seen { id: self.id, species: self.species, at: self.at, width, height, eye, baby: self.baby(), in_love: self.love > 0, tame: self.is(flag::TAME), wet: self.wet, size: self.size, foe: self.foe, velocity: self.velocity }
    }
    pub fn hostile(&self) -> bool {
        self.kind().hostile()
    }

    /// `causes_panic` damage within the last two seconds.
    pub fn frightened(&self) -> bool {
        self.age - self.hurt_at <= 40 || self.fire > 0
    }
    /// Takes a hit; `from` is where it came from, if from anywhere. Returns whether it counted.
    pub fn damage(&mut self, amount: f32, from: Option<[f64; 3]>, by: Option<Who>, events: &mut Vec<Event>) -> bool {
        // Half a second's grace between hits, as every living thing has.
        if !self.alive() || self.hurt > 0 {
            return false;
        }
        let Some(amount) = ways::struck(self, amount, by, events) else { return false };
        // `CombatRules.getDamageAfterAbsorb`.
        let armor = self.kind().armor;
        self.health -= if armor > 0.0 && from.is_some() { amount * (1.0 - (armor - amount / 2.0).clamp(armor * 0.2, 20.0) / 25.0) } else { amount };
        (self.hurt, self.hurt_at, self.love) = (10, self.age, 0);
        self.by_player |= by == Some(Who::Player);
        if by.is_some() {
            self.struck = by;
        }
        if let Some(from) = from {
            self.knock(0.4, from[0] - self.at[0], from[2] - self.at[2]);
        }
        events.push(self.cry(if self.alive() { Cry::Hurt } else { Cry::Death }));
        true
    }
    /// An illness, unless it has it for longer already.
    pub fn sicken(&mut self, ill: Ill) {
        let undead = self.kind().undead;
        if undead && matches!(ill, Ill::Poison(_)) || matches!(self.species, Species::Spider | Species::CaveSpider) && matches!(ill, Ill::Poison(_)) {
            return;
        }
        if let Ill::Fire(t) = ill {
            self.fire = self.fire.max(t);
            return;
        }
        self.ills.retain(|i| std::mem::discriminant(i) != std::mem::discriminant(&ill));
        self.ills.push(ill);
    }
    pub fn slowed(&self) -> bool {
        self.ills.iter().any(|i| matches!(i, Ill::Slow(_) | Ill::Freeze(_)))
    }
    fn cry(&self, cry: Cry) -> Event {
        let high = match self.species {
            Species::Slime | Species::SulfurCube => if self.size <= 1 { 1.4 } else { 0.8 },
            Species::Bat if cry != Cry::Step => 0.95,
            _ if self.baby() && cry != Cry::Step => 1.5,
            _ => 1.0,
        };
        Event::Sound { sound: Sound::Mob(cry, self.species), at: self.at, high }
    }
    /// Has a sound of its own heard.
    fn say(&self, name: &'static str, events: &mut Vec<Event>) {
        events.push(Event::Sound { sound: Sound::Named(name), at: self.at, high: if self.baby() { 1.5 } else { 1.0 } });
    }
    /// `LivingEntity.knockback`.
    pub fn knock(&mut self, power: f32, x: f64, z: f64) {
        let power = power * (1.0 - self.kind().firm);
        if power <= 0.0 {
            return;
        }
        let l = (x * x + z * z).sqrt().max(1e-4);
        let v = &mut self.velocity;
        *v = [v[0] / 2.0 - (x / l) as f32 * power, if self.on_ground { (v[1] / 2.0 + power).min(0.4) } else { v[1] }, v[2] / 2.0 - (z / l) as f32 * power];
    }
    pub fn eats(&self, food: Thing) -> bool {
        self.kind().food.contains(&food.name())
    }
    /// Offers food: grown animals fall in love, young ones grow. Returns whether it was taken.
    pub fn feed(&mut self, food: Thing) -> bool {
        if !self.eats(food) || !self.alive() || self.hostile() || !ways::breeds(self) {
            return false;
        }
        if self.baby() {
            self.growth += -self.growth / 10;
            return true;
        }
        if self.growth > 0 || self.love > 0 {
            return false;
        }
        self.love = 600;
        true
    }

    // The controls goals use.

    pub fn look_at(&mut self, at: [f64; 3], yaw_speed: f32, pitch_max: f32) {
        self.look_at = Look { at, yaw_speed, pitch_max, ticks: 2 };
    }
    pub fn swing_arm(&mut self) {
        self.swing = 6;
    }
    pub fn costs(&self) -> Costs {
        use Species as S;
        match self.species {
            S::Chicken => Costs { water: 0.0, border: 8.0 },
            S::Enderman | S::Bee => Costs { water: -1.0, border: 8.0 },
            S::IronGolem | S::Drowned | S::PolarBear => Costs { water: 0.0, border: 0.0 },
            _ => Costs { water: 8.0, border: 8.0 },
        }
    }
    pub fn medium(&self) -> Medium {
        match self.kind().goes {
            Goes::Fish | Goes::Squid | Goes::Swim | Goes::Guard => Medium::Water,
            Goes::Fly | Goes::Flutter | Goes::Swoop | Goes::Ghost => Medium::Air,
            Goes::Both => Medium::Both,
            _ => Medium::Ground,
        }
    }
    /// Looks for a way and takes it. Only so many are looked for in one tick: whoever comes too late asks again.
    pub fn go_to(&mut self, cx: &mut Cx, to: [f64; 3], reach: i32, speed: f32) -> bool {
        let to = to.map(|v| v.floor() as i32);
        // The way there is kept while it still ends in the same place.
        if let Some(p) = &self.nav.path
            && !p.done()
            && p.reached
            && p.nodes.last().is_some_and(|l| (0..3).map(|i| (l[i] - to[i]).abs()).sum::<i32>() <= reach)
        {
            self.nav.speed = speed;
            return true;
        }
        let medium = self.medium();
        let able = match medium {
            Medium::Ground => self.on_ground || self.wet || self.mount.is_some(),
            Medium::Water => self.wet,
            Medium::Both => self.on_ground || self.wet,
            Medium::Air => true,
        };
        if !able || cx.paths == 0 || self.mount.is_some() {
            return false;
        }
        cx.paths -= 1;
        let walker = Walker { at: self.at, width: self.width(), height: self.height(), on_ground: self.on_ground, costs: self.costs(), drop: if self.foe.is_some() { 6 } else { 3 }, doors: self.species == Species::Villager };
        let range = self.kind().range.max(16.0);
        let p = if medium == Medium::Ground { path::find(cx.w, &walker, to, reach, range, NODES) } else { path::float(cx.w, &walker, medium, to, reach, range, NODES) };
        self.nav = Nav { path: p.filter(|p| p.nodes.len() > 1), speed, tick: self.nav.tick, stuck_check: self.nav.tick, stuck_at: self.at, ..Default::default() };
        self.nav.path.is_some()
    }
    pub fn stop(&mut self) {
        self.nav.path = None;
    }
    pub fn idle_nav(&self) -> bool {
        self.nav.path.as_ref().is_none_or(Path::done)
    }
    /// Whether it can see somebody; asked once a tick of the same one.
    pub fn sees(&mut self, w: &dyn World, f: &Foe) -> bool {
        if (self.sees.0, self.sees.1) != (self.age, Some(f.who)) {
            self.sees = (self.age, Some(f.who), crate::blocks::clear(w, self.eye(), f.eye));
        }
        self.sees.2
    }

    /// One tick. `dark` is what night takes off the sky light.
    pub fn tick(&mut self, cx: &mut Cx) {
        self.last = self.now();
        self.age += 1;
        self.hurt = (self.hurt - 1).max(0);
        self.swing = (self.swing - 1).max(0);
        if !self.alive() {
            // It falls where it was hit; its legs are still.
            (self.ahead, self.side, self.up, self.limb_speed) = (0.0, 0.0, 0.0, 0.0);
            self.afloat = false;
            self.dying += 1;
            let limb = self.limb;
            self.travel(cx.w);
            (self.limb, self.limb_speed) = (limb, 0.0);
            return;
        }
        self.growth -= self.growth.signum();
        self.love = (self.love - 1).max(0);
        self.graze = (self.graze - 1).max(0);
        let feet = self.at.map(|v| v.floor() as i32);
        let water = |y: f64| cx.w.info(feet[0], y.floor() as i32, feet[2]).is_some_and(|i| i.fluid && !i.lava);
        let was = self.wet;
        self.wet = water(self.at[1] + (self.height() as f64 * 0.5).min(0.4));
        self.under = water(self.eye()[1] - 0.1);
        if self.wet && !was && self.velocity[1] < -0.3 {
            cx.events.push(Event::Dust { dust: Dust::Splash, at: self.at, spread: self.width(), count: 6 });
            self.say("entity.generic.splash", cx.events);
        }
        self.weather(cx);
        self.velocity.iter_mut().filter(|v| v.abs() < 0.003).for_each(|v| *v = 0.0);

        // Goals are weighed every second tick, as the game's servers do; far from the player they can wait longer.
        let mut goals = std::mem::take(&mut self.goals);
        let often = if self.foe.is_none() && distance2(self.at, cx.player.at) > 48.0 * 48.0 { 8 } else { 2 };
        if (self.age as u32).wrapping_add(self.id).is_multiple_of(often) { goals.tick(self, cx) } else { goals.tick_running(self, cx, false) }
        self.goals = goals;
        self.follow(cx.w);
        if self.species == Species::Villager {
            ways::doors(self, cx);
        }
        self.steer(cx);
        self.turn_head();
        if self.jump {
            if self.wet {
                self.velocity[1] += 0.04;
            } else if self.on_ground && self.jump_wait == 0 {
                self.leap();
                self.jump_wait = 10;
            }
        } else {
            self.jump_wait = 0;
        }
        self.jump_wait = (self.jump_wait - 1).max(0);
        self.jump = false;
        if self.mount.is_none() {
            self.push(cx.others);
            self.travel(cx.w);
        }
        self.turn_body();
        ways::live(self, cx);
        self.voice(cx);
    }

    /// Sunlight burns the undead, water drowns those that breathe, falls hurt, the void kills.
    fn weather(&mut self, cx: &mut Cx) {
        use Species as S;
        let e = self.eye().map(|v| v.floor() as i32);
        let open = cx.w.light(e[0], e[1], e[2]).0 == 15;
        let rained = cx.rain && open && crate::sim::falls(cx.w.grass(e[0], e[2])) == crate::sim::Falls::Rain;
        if rained || self.wet {
            self.fire = 0;
        }
        let burns = matches!(self.species, S::Zombie | S::Skeleton | S::Stray | S::Bogged | S::Drowned | S::Frostbite | S::ZombieVillager | S::Phantom | S::ZombieHorse | S::ZombieNautilus);
        if burns && self.age % 5 == 0 && !self.wet && !rained && cx.dark < 4 && open && !self.is(flag::KEEP) && self.random.float() * 6.0 < 1.0 {
            self.fire = 160;
        }
        // `WaterAnimal` and all others: some live in water only, most never, and some do not mind.
        let k = self.kind();
        let fish = matches!(k.goes, Goes::Fish | Goes::Squid) || self.species == S::Nautilus;
        let either = k.undead || matches!(self.species, S::Axolotl | S::Frog | S::Turtle | S::Guardian | S::ElderGuardian | S::IronGolem | S::Warden | S::Creaking);
        let choking = if fish { !self.wet } else { !either && self.under };
        self.air = if choking { self.air - 1 } else { (self.air + 4).min(if self.species == S::Dolphin { 4800 } else { BREATH }) };
        if self.air <= -20 {
            self.air = 0;
            self.damage(2.0, None, None, cx.events);
        }
        if matches!(self.species, S::Enderman) && (self.wet || rained) {
            self.damage(1.0, None, None, cx.events);
        }
        let feet = self.at.map(|v| (v + 0.1).floor() as i32);
        if self.age % 10 == 0 && cx.w.info(feet[0], feet[1], feet[2]).is_some_and(|i| i.lava) {
            self.fire = self.fire.max(200);
            self.damage(4.0, None, None, cx.events);
        }
        if self.thud > 0.0 {
            let thud = std::mem::take(&mut self.thud);
            self.damage(thud, None, None, cx.events);
        }
        if self.fire > 0 {
            self.fire -= 1;
            if self.fire % 20 == 0 {
                self.damage(1.0, None, None, cx.events);
            }
        }
        if !self.ills.is_empty() {
            let mut poisoned = false;
            self.ills.retain_mut(|i| match i {
                Ill::Poison(t) => {
                    *t -= 1;
                    poisoned |= *t % 25 == 0;
                    *t > 0
                }
                Ill::Slow(t) | Ill::Hunger(t) | Ill::Weak(t) | Ill::Fire(t) | Ill::Dark(t) | Ill::Fatigue(t) | Ill::Freeze(t) => {
                    *t -= 1;
                    *t > 0
                }
            });
            if poisoned && self.health > 1.0 {
                self.damage(1.0, None, None, cx.events);
            }
        }
        if self.at[1] < cx.w.heights().0 as f64 - 16.0 {
            self.health = 0.0;
        }
    }

    fn voice(&mut self, cx: &mut Cx) {
        let k = self.kind();
        if self.step > if k.height > 2.5 { 2.4 } else { 1.6 } {
            self.step = 0.0;
            cx.events.push(self.cry(Cry::Step));
        }
        // `Mob.playAmbientSound`: likelier the longer it has been quiet.
        self.talk += 1;
        if self.random.int(1000) < self.talk && self.talk > 0 {
            self.talk = -k.talk;
            if !ways::quiet(self) {
                cx.events.push(self.cry(Cry::Idle));
            }
        }
    }

    /// After having young: out of love, and not ready again for a while.
    pub fn rested(&mut self) {
        (self.love, self.growth) = (0, REST);
    }
}
