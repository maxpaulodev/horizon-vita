//! Mobs. Their behaviour is Minecraft's, ported from Horizon's `horizon-client/src/mobs`: goals, way finding, head and
//! body turning, and the ways each kind has of walking, swimming and flying.
mod ball;
pub mod goals;
pub mod kinds;
pub mod path;
mod travel;
mod ways;

pub use crate::specks::Bit;
use crate::blocks::World;
use crate::effects::{self, Effect, Effects};
use crate::items::{Stack, Thing};
use crate::math::Vec3;
use crate::random::Random;
use crate::sound::{Cry, Sound};
use goals::{Cx, Goals};
pub use kinds::{Class, Goes, Kind, Species, Young};
pub use ways::{Place, finish, grow, room};
use path::{Costs, Medium, Path, Walker};

/// What is true of a mob for a while or for good.
pub mod flag {
    pub const TAME: u64 = 1;
    /// Told to sit, or sitting by itself.
    pub const SIT: u64 = 1 << 1;
    pub const ANGRY: u64 = 1 << 2;
    pub const SHORN: u64 = 1 << 3;
    /// Bees: carries nectar, has lost its sting.
    pub const NECTAR: u64 = 1 << 4;
    pub const STUNG: u64 = 1 << 5;
    /// Winds a crossbow, or flies at its prey.
    pub const CHARGE: u64 = 1 << 6;
    /// Bats: hangs.
    pub const REST: u64 = 1 << 7;
    pub const SLEEP: u64 = 1 << 8;
    /// Foxes: in a leap, crouched before it, and with the head in the snow after it.
    pub const POUNCE: u64 = 1 << 9;
    pub const CROUCH: u64 = 1 << 10;
    pub const PLANTED: u64 = 1 << 11;
    /// Turtles: carries eggs, lays them.
    pub const EGG: u64 = 1 << 12;
    pub const LAYING: u64 = 1 << 13;
    pub const EATS: u64 = 1 << 14;
    pub const SCARED: u64 = 1 << 15;
    pub const DANCE: u64 = 1 << 16;
    /// Goats that have lost a horn, and those that scream.
    pub const LEFT_LOST: u64 = 1 << 17;
    pub const RIGHT_LOST: u64 = 1 << 18;
    pub const SCREAMS: u64 = 1 << 19;
    /// Armadillos: rolled up.
    pub const SHELL: u64 = 1 << 20;
    /// Creakings: looked at.
    pub const STILL: u64 = 1 << 21;
    /// Never goes away by itself.
    pub const KEEP: u64 = 1 << 22;
    /// Has a ridden mount's place in the world, or came with one.
    pub const TRAP: u64 = 1 << 23;
    /// Turtles: on their way to where they were hatched.
    pub const HOMING: u64 = 1 << 24;
    /// It has struck somebody.
    pub const BIT: u64 = 1 << 25;
    /// Follows a player who has something for it, or got it.
    pub const TEMPTED: u64 = 1 << 26;
    pub const FED: u64 = 1 << 27;
    pub const INTERESTED: u64 = 1 << 28;
    /// Foxes: after whoever struck the player.
    pub const DEFENDS: u64 = 1 << 29;
    /// Sits, of its own will or not.
    pub const POSE: u64 = 1 << 30;
    /// Illagers: on their way through the land, and roused by what they saw there.
    pub const PATROLS: u64 = 1 << 31;
    pub const AROUSED: u64 = 1 << 32;
    /// Looks at the player, for those that then go to what they look at.
    pub const GAZES: u64 = 1 << 33;
    /// In a long leap: the air does not slow it.
    pub const SOARS: u64 = 1 << 34;
    /// Those kept with a saved mob.
    /// It bears a chest; a lead holds it; it stays as young as it is.
    pub const CHEST: u64 = 1 << 35;
    pub const HELD: u64 = 1 << 36;
    pub const LOCKED: u64 = 1 << 37;
    /// A creeper that lightning struck.
    pub const CHARGED: u64 = 1 << 38;
    pub const KEPT: u64 = CHEST | LOCKED | CHARGED | TAME | SIT | SHORN | NECTAR | STUNG | EGG | LEFT_LOST | RIGHT_LOST | SCREAMS | KEEP | TRAP;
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
    Has(Effect),
    Fire(i32),
}
impl Ill {
    pub const fn new(kind: u8, ticks: i32) -> Self {
        Ill::Has(Effect::new(kind, ticks, 0))
    }
}
/// Slowness, poison and weakness, a bit for each.
pub fn ills(all: &Effects) -> u8 {
    [effects::SLOWNESS, effects::POISON, effects::WEAKNESS].iter().enumerate().map(|(i, &k)| (all.has(k) as u8) << i).sum()
}
/// What a rider makes his mount do in the next tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reins {
    pub ahead: f32,
    pub side: f32,
    pub up: f32,
    pub speed: f32,
    /// Degrees.
    pub yaw: f32,
    pub pitch: f32,
    /// How high it is to jump, 0 to 1.
    pub leap: f32,
}
/// What flies from one to another.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shot {
    #[default]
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
    /// Witches', by the place of the potion.
    Potion(u8),
    // What the player throws.
    Snowball,
    Egg,
    Pearl,
    Bottle,
    Splash,
    Linger,
    Eye,
    Rocket,
}

/// What a mob does to the world around it, carried out after all have moved.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// `push` is how hard it is thrown back besides.
    Hurt { who: Who, damage: f32, from: [f64; 3], by: u32, ill: Option<Ill>, push: f32 },
    Shoot { shot: Shot, from: [f64; 3], velocity: Vec3, by: u32, damage: f32 },
    /// A ravager roars.
    Roar { by: u32 },
    Explode { at: [f64; 3], power: f32 },
    /// `partner` rests too.
    Baby { species: Species, at: [f64; 3], color: u8, look: u8, partner: u32 },
    Graze { at: [i32; 3] },
    /// `high` is the pitch: the young have higher voices.
    Sound { sound: Sound, at: [f64; 3], high: f32 },
    /// Leaves an item: eggs, scutes.
    Drop { name: &'static str, count: u8, at: [f64; 3] },
    /// Leaves a block it had, by its number.
    Spill { item: u16, at: [f64; 3] },
    /// Sets a block by its name, `air` for none; `old` must still be there.
    Put { at: [i32; 3], name: String, loud: bool },
    /// More of them: what slimes split into, what an evoker calls.
    Birth { species: Species, at: [f64; 3], size: i32, look: u8, baby: bool, by: u32 },
    Dust { dust: Bit, at: [f64; 3], spread: f32, count: u8 },
    /// Bits of an item, or of a block, fly about.
    Scraps { of: &'static str, at: [f64; 3], spread: f32, count: u8 },
    /// Bits of the ground one stands on do.
    Ground { at: [f64; 3], spread: f32, count: u8 },
    /// Goes into the hive at this place.
    Hive { by: u32, at: [i32; 3] },
    /// Calls others of its kind to its foe.
    Call { by: u32, who: Who, reach: f64 },
    /// Fangs come out of the ground.
    Fangs { at: [f64; 3], down: i32, wait: i32, by: u32 },
    /// One that leads a patrol tells the others where to.
    Lead { by: u32, to: [i32; 3] },
    /// An evoker dyes a sheep.
    Dye { who: u32, color: u8 },
    /// The player swims faster for a while beside a dolphin.
    Grace,
    /// `Panda.afterSneeze`: the others near it jump.
    Startle { by: u32 },
    /// Draws one nearer: a frog's tongue.
    Pull { who: u32, velocity: Vec3 },
    /// A warden's shout, and the way it goes.
    Boom { who: Who, by: u32, way: Vec3 },
    /// A farmer takes in what is ripe.
    Reap { at: [i32; 3] },
    /// An axolotl that the player helped is good to them.
    Thank,
    /// It takes one of the item it is after.
    Take { by: u32, at: [f64; 3] },
}

/// An item as mobs see it, in a hand or on the ground.
#[derive(Clone, Copy, Debug)]
pub struct Ware<'a> {
    pub name: &'a str,
    pub item: u16,
    /// It is a whole block.
    pub whole: bool,
}
impl Ware<'_> {
    pub fn thing(self) -> Option<Thing> {
        Thing::of(self.item)
    }
    /// One can eat it.
    pub fn food(self) -> bool {
        self.thing().is_some_and(|t| t.item().food.is_some())
    }
}
/// The player as mobs see them.
#[derive(Clone, Copy, Debug)]
pub struct Prey<'a> {
    pub at: [f64; 3],
    pub eye: [f64; 3],
    pub alive: bool,
    /// Creative players are left alone.
    pub hunted: bool,
    pub holds: Option<Ware<'a>>,
    pub sneaks: bool,
    pub runs: bool,
    pub velocity: Vec3,
    /// The way they look.
    pub sight: Vec3,
    pub swims: bool,
    pub wet: bool,
    pub health: f32,
    /// As `Seen::ills`.
    pub ills: u8,
    /// What it wears on the head, and what being invisible leaves to see of it.
    pub mask: &'a str,
    pub veil: f64,
    /// It steers a boat or a nautilus.
    pub sails: bool,
}
impl Prey<'_> {
    /// `LivingEntity.getVisibilityPercent`.
    pub fn seen_by(&self, s: Species) -> f64 {
        use Species as S;
        let fooled = match self.mask {
            "skeleton_skull" => matches!(s, S::Skeleton | S::Stray | S::Bogged | S::Parched),
            "zombie_head" => matches!(s, S::Zombie | S::ZombieVillager | S::Husk | S::Drowned | S::Frostbite),
            "creeper_head" => s == S::Creeper,
            _ => false,
        };
        self.veil * if self.sneaks { 0.8 } else { 1.0 } * if fooled { 0.5 } else { 1.0 }
    }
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
    pub panics: bool,
    pub sits: bool,
    /// Led on a leash, and by whom it is followed.
    pub led: bool,
    pub leader: Option<u32>,
    /// Who struck it last, and when.
    pub struck: Option<(Who, i32)>,
    /// Villagers whom the player has hurt too often.
    pub wronged: bool,
    pub color: u8,
    pub health: f32,
    /// What it is slowed, poisoned and weakened by, a bit for each.
    pub ills: u8,
    pub home: Option<[i32; 3]>,
    pub mark: Option<[i32; 3]>,
    /// A villager's: the workplace it goes to, its trade, and whether it sleeps.
    pub claim: Option<[i32; 3]>,
    pub trade: u8,
    pub sleeps: bool,
    /// Villagers: fed well enough for a child, hungry, and ready to call for a golem.
    pub willing: bool,
    pub hungry: bool,
    pub wants_golem: bool,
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
pub struct Lying<'a> {
    pub ware: Ware<'a>,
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
    node_most: i32,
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
    pub struck_at: i32,
    /// How far it sees whom it is after: `follow_range`, a little more or less for each.
    pub range: f32,
    /// When something last frightened it, and whether that was the place itself: fire, lava, a cactus.
    fright: (i32, bool),
    /// Whom it holds a grudge against, and for how many ticks more.
    pub angry_at: Option<Who>,
    pub anger: i32,
    pub by_player: bool,
    pub ills: Effects,
    pub random: Random,
    pub foe: Option<Who>,
    pub raised: bool,
    /// Which of its kind's coats it wears, what is over it, and the colour of its wool or collar.
    pub look: u8,
    pub second: u8,
    pub color: u8,
    pub size: i32,
    pub flags: u64,
    /// Its own counters, clocks of motions (`i32::MIN` when still) and what its pose is made from. Each kind has its
    /// own use for them.
    pub count: [i32; 8],
    pub clock: [i32; 6],
    pub v: [f32; 8],
    pub home: Option<[i32; 3]>,
    /// Another place it has in mind: a bee's flower, where a turtle travels, what a dolphin leads to.
    pub mark: Option<[i32; 3]>,
    /// A workplace a villager is on its way to (`POTENTIAL_JOB_SITE`), and its age when it heard a bell; 0 if it did not.
    pub claim: Option<[i32; 3]>,
    pub bell: i32,
    /// Where those fly or push themselves that follow no path.
    pub aim: [f64; 3],
    /// A block it carries, and an item in its hand or mouth.
    pub carries: u16,
    pub held: Option<Thing>,
    /// What a villager or trader has to offer, once somebody has asked.
    pub deals: Option<Box<crate::deals::Deals>>,
    /// The player is looking through it now.
    pub busy: bool,
    pub mount: Option<u32>,
    pub rider: Option<u32>,
    /// What somebody has named it.
    pub name: String,
    /// Its saddle, and its armour or carpet.
    pub saddle: Stack,
    pub gear: Stack,
    /// Armour of helmet, chestplate, leggings and boots on the dead: 1 and its place in `looks::MAILS`.
    pub wears: [Stack; 4],
    /// How far it trusts whoever tries to ride it, and how high it jumps.
    pub temper: i32,
    pub spring: f32,
    /// Ticks until it can dash again, and how long a pig still runs: of how many, and how many are over.
    pub dash: i32,
    pub boost: (i32, i32),
    /// What its rider wants of it.
    pub reins: Option<Reins>,
    /// Its lead, where the other end of that is, and whether it is taut.
    pub tie: Option<crate::sim::Tie>,
    pub held_at: Option<[f64; 3]>,
    pub pulled: bool,
    /// How much of its armour the blow it takes goes through, and what the weapon has of looting.
    pub pierced: f32,
    pub looting: u8,
    /// Who called it: an evoker its vexes.
    pub owner: Option<u32>,
    /// The one it walks behind.
    pub leader: Option<u32>,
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
    /// The rider moves it now.
    rode: bool,
    /// Another mob rides it and goes its own way with it (`Mob.getControlledVehicle`).
    pub driven: bool,
    /// What it rides finds the way in its stead: how that walks, and through what.
    pub seated: Option<(Walker, Medium)>,
    /// It hangs in the air and does not fall.
    afloat: bool,
    /// It stands in water however shallow, how deep it is in lava, and whether it holds on to a ladder or a vine.
    wades: bool,
    lava: f32,
    climbing: bool,
    /// It tries to jump in this tick (`LivingEntity.jumping`).
    springs: bool,
    /// `lastHurt`: only what is worse than the last blow gets through before that is over.
    last_hurt: f32,
    /// It swims at the surface, or it walks on the bottom.
    floats: bool,
    /// How well one jumps from what it stands on.
    footing: f32,
    /// `canPickUpLoot`: whether it takes what lies about.
    pub loots: bool,
    /// What it is sure to drop, because it found it: a bit for each piece it wears and 16 for its hand.
    pub sure: u8,
    /// `ticksFrozen`, in loose snow.
    frozen: i32,
    /// It was small a tick ago.
    small: bool,
    /// Drowned: it swims, and does not walk on the bottom.
    glides: bool,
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

/// Places that searches for ways may look at in one tick before the rest of the mobs have to wait for the next; the last
/// search may go beyond it.
pub const PATHS: u32 = 400;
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
            struck_at: -1000,
            range: k.range,
            fright: (-1000, false),
            angry_at: None,
            anger: 0,
            by_player: false,
            ills: Effects::default(),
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
            mark: None,
            aim: at,
            claim: None,
            bell: 0,
            carries: 0,
            held: None,
            deals: None,
            busy: false,
            mount: None,
            rider: None,
            name: String::new(),
            saddle: Stack::default(),
            gear: Stack::default(),
            wears: [Stack::default(); 4],
            temper: 0,
            spring: 0.5,
            dash: 0,
            boost: (0, 0),
            reins: None,
            tie: None,
            held_at: None,
            pulled: false,
            pierced: 0.0,
            looting: 0,
            owner: None,
            leader: None,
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
            rode: false,
            driven: false,
            seated: None,
            afloat: false,
            wades: false,
            lava: 0.0,
            climbing: false,
            springs: false,
            last_hurt: 0.0,
            floats: false,
            footing: 1.0,
            loots: false,
            sure: 0,
            frozen: 0,
            small: false,
            glides: false,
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
        m.floats = m.goals.floats();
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
    pub fn is(&self, f: u64) -> bool {
        self.flags & f != 0
    }
    pub fn set(&mut self, f: u64, yes: bool) {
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
    /// `isPersistenceRequired` and `requiresCustomPersistence`: it never vanishes, and is not counted among its kind.
    pub fn stays(&self) -> bool {
        self.is(flag::KEEP) || self.mount.is_some() || self.tie.is_some() || self.species == Species::Enderman && self.carries != 0 || self.species == Species::Nautilus && self.is(flag::TAME)
    }
    /// `removeWhenFarAway`.
    pub fn goes_away(&self) -> bool {
        use Species as S;
        match self.species {
            S::Cat | S::Ocelot => !self.is(flag::TAME) && self.age > 2400,
            S::Chicken => self.rider.is_some(),
            S::Warden | S::ElderGuardian => false,
            _ => !matches!(self.kind().class, Class::Creature | Class::People),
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
            _ => {
                let s = self.scale();
                [k.width * s, k.height * s, k.eye * s]
            }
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
    /// `Villager.canBreed`. `count[0]` is what it has to eat.
    pub fn willing(&self) -> bool {
        self.species == Species::Villager && self.count[0] >= 12 && self.growth == 0 && !self.is(flag::SLEEP)
    }
    /// `Villager.wantsToSpawnGolem`: it slept within the last day, `count[3]`, and has seen none for half a minute,
    /// `count[7]`.
    pub fn wants_golem(&self) -> bool {
        self.species == Species::Villager && self.count[3] > 0 && self.age - self.count[3] < 24000 && self.age >= self.count[7]
    }
    /// How far a guardian's eye is turned up.
    pub fn eye_up(&self) -> f32 {
        if self.pitch < -10.0 { 0.0 } else { 1.0 }
    }
    /// Its box, a little larger for the pointer's sake when `grow` is.
    pub fn bounds(&self, grow: f64) -> [f64; 6] {
        let [wide, mut high, _] = self.body();
        if self.species == Species::Camel {
            high = self.height();
        }
        let h = wide as f64 / 2.0 + grow;
        [self.at[0] - h, self.at[1] - grow, self.at[2] - h, self.at[0] + h, self.at[1] + high as f64 + grow, self.at[2] + h]
    }
    pub fn seen(&self) -> Seen {
        let [width, height, eye] = self.body();
        Seen { id: self.id, species: self.species, at: self.at, width, height, eye, baby: self.baby(), in_love: self.love > 0, tame: self.is(flag::TAME), wet: self.wet, size: self.size, foe: self.foe, velocity: self.velocity, panics: self.frightened(), sits: self.is(flag::POSE), led: self.tie.is_some() || self.owner.is_some() && self.species == Species::TraderLlama, leader: self.leader, struck: self.struck.map(|w| (w, self.struck_at)), wronged: self.species == Species::Villager && self.count[5] >= 100, color: self.color, health: self.health, ills: ills(&self.ills), home: self.home, mark: self.mark, claim: self.claim, trade: self.second, sleeps: self.is(flag::SLEEP), willing: self.willing(), hungry: self.count[0] < 12, wants_golem: self.wants_golem() }
    }
    pub fn hostile(&self) -> bool {
        self.kind().hostile()
    }

    /// Whether it was hurt within the last two seconds by something of the tag `panic_causes`.
    pub fn frightened(&self) -> bool {
        self.age - self.fright.0 <= 40
    }
    fn scare(&mut self, by_place: bool) {
        self.fright = (self.age, by_place);
    }
    /// Takes a hit; `from` is where it came from, if from anywhere. Returns whether it counted.
    pub fn damage(&mut self, amount: f32, from: Option<[f64; 3]>, by: Option<Who>, events: &mut Vec<Event>) -> bool {
        // Half a second's grace between hits, as every living thing has.
        if !self.alive() || self.hurt > 0 && amount <= self.last_hurt {
            return false;
        }
        let again = self.hurt > 0;
        // With a block inside nothing that strikes it hurts it.
        if self.is_ball() && (by.is_some() || from.is_some()) {
            return false;
        }
        let Some(amount) = ways::struck(self, amount, by, events) else { return false };
        let amount = amount * (1.0 - 0.2 * self.ills.level(effects::RESISTANCE) as f32).max(0.0);
        // `InfestedMobEffect.onMobHurt`.
        if self.ills.has(effects::INFESTED) && self.random.float() <= 0.1 {
            for _ in 0..1 + self.random.int(2) {
                events.push(Event::Birth { species: Species::Silverfish, at: [self.at[0], self.at[1] + self.height() as f64 / 2.0, self.at[2]], size: 0, look: 0, baby: false, by: 0 });
            }
        }
        let whole = std::mem::replace(&mut self.last_hurt, amount);
        let amount = if again { (amount - whole).max(0.0) } else { amount };
        // `CombatRules.getDamageAfterAbsorb`, and then what the armour is enchanted with.
        let plates = self.wears.iter().filter_map(|s| s.info()?.armor);
        let (points, tough) = plates.fold((0.0, 0.0), |a, p| (a.0 + p.1 as f32, a.1 + p.2));
        let armor = (self.kind().armor + points + crate::sim::plate(self.gear.name())) * (1.0 - self.pierced).max(0.0);
        let stands = from.is_some() || by.is_some();
        let left = if armor > 0.0 && stands { amount * (1.0 - (armor - amount / (2.0 + tough / 4.0)).clamp(armor * 0.2, 20.0) / 25.0) } else { amount };
        self.health -= if stands && points > 0.0 { crate::enchant::shielded(left, &self.wears, crate::enchant::Harm::Plain) } else { left };
        self.idle = 0;
        if again {
            // `tookFullDamage`: the first blow has been felt already.
            self.by_player |= by == Some(Who::Player);
            if !self.alive() {
                events.push(self.cry(Cry::Death));
            }
            return true;
        }
        (self.hurt, self.hurt_at, self.love) = (10, self.age, 0);
        self.talk = -self.kind().talk;
        self.by_player |= by == Some(Who::Player);
        if by.is_some() || from.is_some() {
            self.scare(false);
        }
        if by.is_some() {
            (self.struck, self.struck_at) = (by, self.age);
        }
        if let Some(from) = from {
            self.knock(0.4, from[0] - self.at[0], from[2] - self.at[2]);
        }
        events.push(self.cry(if self.alive() { Cry::Hurt } else { Cry::Death }));
        true
    }
    /// An illness, unless it has it for longer already.
    pub fn sicken(&mut self, ill: Ill) {
        match ill {
            Ill::Fire(t) => self.fire = self.fire.max(t),
            Ill::Has(e) => self.affect(e, 1.0, &mut Vec::new()),
        }
    }
    /// `LivingEntity.canBeAffected`, `MobEffect.applyInstantenousEffect` and the rest: `part` of it for who is only
    /// near where a bottle broke.
    pub fn affect(&mut self, e: Effect, part: f32, events: &mut Vec<Event>) {
        use effects as fx;
        let undead = self.kind().undead;
        let spider = matches!(self.species, Species::Spider | Species::CaveSpider);
        // The tags `immune_to_*`.
        let immune = match e.kind {
            fx::POISON => undead || spider || matches!(self.species, Species::Nautilus),
            fx::REGENERATION => undead,
            fx::FREEZING => undead || self.species == Species::PolarBear,
            fx::WEAKNESS => self.species == Species::Parched,
            fx::OOZING => self.species == Species::Slime,
            fx::INFESTED => self.species == Species::Silverfish,
            _ => false,
        };
        if immune || !self.alive() {
            return;
        }
        match e.kind {
            fx::HEALTH | fx::DAMAGE if (e.kind == fx::HEALTH) != undead => self.health = (self.health + ((4 << e.amp) as f32 * part + 0.5).floor()).min(self.most),
            fx::HEALTH | fx::DAMAGE => {
                // `Witch.getDamageAfterMagicAbsorb`.
                let hard = ((6 << e.amp) as f32 * part + 0.5).floor() * if self.species == Species::Witch { 0.15 } else { 1.0 };
                self.damage(hard, None, None, events);
            }
            _ => self.ills.add(e),
        }
    }
    /// Puts something in its hand, with what that does to its blows.
    pub fn arm_with(&mut self, name: &str) {
        self.held = Thing::named(name);
        self.might = self.kind().damage + self.held.map_or(0.0, |t| t.item().damage - 1.0).max(0.0);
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
    /// `LivingEntity.travelRidden`, `AbstractHorse.tickRidden` and `executeRidersJump`.
    fn ridden(&mut self, cx: &mut Cx, r: Reins) {
        self.stop();
        (self.foe, self.graze) = (None, 0);
        self.count[1] = 0;
        let camel = self.species == Species::Camel;
        if camel && goals::minds::refuses(self) {
            if r.ahead > 0.0 && self.is(flag::SIT) {
                goals::minds::stand_up(self, cx);
            }
            self.travel(cx.w);
            return;
        }
        (self.yaw, self.body_yaw, self.head_yaw, self.pitch) = (r.yaw, r.yaw, r.yaw, r.pitch);
        let swims = matches!(self.species, Species::Nautilus | Species::ZombieNautilus);
        if r.leap > 0.0 && (self.on_ground || swims) {
            let look = ahead(r.yaw, if swims { r.pitch } else { 0.0 });
            if camel || swims {
                let far = if camel { 22.2222 } else if self.wet { 1.2 } else { 0.5 } * r.leap * self.pace;
                (0..3).for_each(|i| self.velocity[i] += look[i] * far);
                if camel {
                    self.velocity[1] += 1.4285 * r.leap * 0.42;
                }
                self.dash = if camel { 55 } else { 40 };
                self.say(if camel { "entity.camel.dash" } else { "entity.nautilus.dash" }, cx.events);
            } else {
                self.velocity[1] = self.spring * r.leap;
                if r.ahead > 0.0 {
                    self.velocity[0] += look[0] * 0.4 * r.leap;
                    self.velocity[2] += look[2] * 0.4 * r.leap;
                }
                self.rear();
                self.say(match self.species { Species::Donkey => "entity.donkey.jump", Species::Mule => "entity.mule.jump", _ => "entity.horse.jump" }, cx.events);
            }
            self.on_ground = false;
        }
        let input = [r.side, r.up, r.ahead];
        (self.side, self.up, self.ahead) = (input[0], input[1], input[2]);
        self.speed_now = r.speed;
        self.speed = r.speed;
        if self.wet && !swims && r.ahead > 0.0 && self.under {
            self.velocity[1] += 0.04;
        }
        self.rode = true;
        self.travel(cx.w);
        self.rode = false;
        ways::live(self, cx);
        self.voice(cx);
    }
    /// `PathfinderMob.closeRangeLeashBehaviour`: it follows whoever holds its lead.
    fn on_lead(&mut self, cx: &mut Cx) {
        let Some(to) = self.held_at else { return };
        if std::mem::take(&mut self.pulled) || self.rider.is_some() || self.is(flag::SIT) {
            return;
        }
        let far = distance2(self.at, to).sqrt();
        if far > 3.0 && self.idle_nav() && (self.age as u32).wrapping_add(self.id).is_multiple_of(5) {
            let k = ((far - 2.0) / far).max(0.0);
            let spot = std::array::from_fn(|i| self.at[i] + (to[i] - self.at[i]) * k);
            self.go_to(cx, spot, 1, 1.0);
        }
    }
    /// Where whoever rides it sits; his own seat is `foot` above his feet. (`EntityAttachments.PASSENGER`.)
    pub fn seat(&self, foot: f64) -> [f64; 3] {
        use Species as S;
        let (up, ahead) = match self.species {
            S::Horse => (1.44375, 0.0),
            S::Donkey => (1.1125, 0.0),
            S::Mule => (1.2125, 0.0),
            S::SkeletonHorse | S::ZombieHorse => (1.31875, 0.0),
            S::Camel => (if self.is(flag::SIT) { 2.2 - 1.43 + 0.2 } else { 2.0 }, 0.5),
            S::Pig => (0.86875, 0.0),
            S::Llama | S::TraderLlama => (1.37, -0.3),
            S::Nautilus | S::ZombieNautilus => (1.1375, 0.0),
            S::Chicken => (0.7, -0.1),
            S::Spider | S::CaveSpider => (0.765 * self.height() as f64 / 0.9, 0.0),
            S::Ravager => (2.2625, -0.0625),
            _ => (self.height() as f64, 0.0),
        };
        let k = if self.baby() { 0.5 } else { 1.0 };
        let (s, c) = self.body_yaw.to_radians().sin_cos();
        [self.at[0] - (s as f64) * ahead * k, self.at[1] + up * k - foot, self.at[2] + c as f64 * ahead * k]
    }
    /// How far below its feet the place it is held by lies when it rides: `EntityAttachments.VEHICLE`.
    pub fn foot(&self) -> f64 {
        use Species as S;
        let k = if self.baby() { 0.5 } else { 1.0 };
        k * match self.species {
            S::Zombie | S::ZombieVillager | S::Husk | S::Drowned | S::Frostbite | S::Skeleton | S::Stray | S::Bogged | S::Parched => 0.7,
            S::Pillager | S::Vindicator | S::Evoker | S::Villager | S::WanderingTrader | S::Witch => 0.6,
            _ => 0.0,
        }
    }
    /// It stands on its hind legs.
    pub fn rear(&mut self) {
        if matches!(self.species, Species::Horse | Species::Donkey | Species::Mule | Species::SkeletonHorse | Species::ZombieHorse) {
            self.count[1] = 20;
        }
    }
    pub fn anger_cry(&self) -> &'static str {
        match self.species {
            Species::Donkey => "entity.donkey.angry",
            Species::Mule => "entity.mule.angry",
            Species::Llama | Species::TraderLlama => "entity.llama.angry",
            Species::ZombieHorse => "entity.zombie_horse.ambient",
            Species::SkeletonHorse => "entity.skeleton_horse.ambient",
            _ => "entity.horse.angry",
        }
    }
    /// How strong a llama is, which is how much it carries: 1 to 5.
    pub fn burden(&self) -> i32 {
        self.size.clamp(1, 5)
    }
    /// `AbstractHorse.handleEating`, `Llama.handleEating`. `None` for what it does not eat, else whether it did.
    pub fn graze_on(&mut self, food: &str) -> Option<bool> {
        let llama = matches!(self.species, Species::Llama | Species::TraderLlama);
        let (heal, age, temper, loves) = match food {
            "wheat" if llama => (2.0, 10, 3, false),
            "hay_block" if llama => (10.0, 90, 6, true),
            _ if llama => return None,
            "red_mushroom" if self.species == Species::ZombieHorse => (3.0, 0, 3, false),
            _ if matches!(self.species, Species::ZombieHorse | Species::SkeletonHorse) => return None,
            "wheat" => (2.0, 20, 3, false),
            "sugar" => (1.0, 30, 3, false),
            "hay_block" => (20.0, 180, 0, false),
            "apple" | "carrot" => (3.0, 60, 3, false),
            "golden_carrot" => (4.0, 60, 5, true),
            "golden_apple" | "enchanted_golden_apple" => (10.0, 240, 10, true),
            _ => return None,
        };
        let tame = self.is(flag::TAME);
        let mut used = false;
        if loves && tame && self.growth == 0 && self.love == 0 && self.species != Species::Mule {
            (self.love, used) = (600, true);
        }
        if self.health < self.most {
            self.health = (self.health + heal).min(self.most);
            used = true;
        }
        if self.baby() && age > 0 && !self.is(flag::LOCKED) {
            self.growth = (self.growth + age * 20).min(-1);
            used = true;
        }
        let most = if llama { 30 } else { 100 };
        if temper > 0 && (used || !tame) && self.temper < most {
            self.temper += temper;
            used = true;
        }
        Some(used)
    }
    pub fn eats(&self, food: &str) -> bool {
        self.kind().food.contains(&food)
    }
    /// Offers food: grown animals fall in love, young ones grow. Returns whether it was taken.
    pub fn feed(&mut self, food: &str) -> bool {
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
    /// `Mob.setPathfindingMalus` of each.
    pub fn costs(&self) -> Costs {
        use Species as S;
        use path::Kind as K;
        let c = Costs::default();
        let tame = |c: Costs| c.with(K::NearFire, 16.0).with(K::Fire, -1.0);
        match self.species {
            S::Chicken => tame(c).with(K::Water, 0.0),
            S::Enderman => c.with(K::Water, -1.0),
            S::Bee => tame(c).with(K::Water, -1.0).with(K::WaterBorder, 16.0),
            S::Parrot => tame(c).with(K::NearFire, -1.0),
            S::Frog => tame(c).with(K::Water, 4.0).with(K::Trap, -1.0),
            S::Fox => tame(c).with(K::NearHarm, 0.0).with(K::Harm, 0.0),
            S::Wolf | S::Goat => tame(c).with(K::OverSnow, -1.0),
            S::Turtle => tame(c).with(K::Water, 0.0).with(K::Doorway, -1.0),
            S::Axolotl | S::Nautilus | S::ZombieNautilus => tame(c).with(K::Water, 0.0),
            S::Drowned | S::Guardian | S::ElderGuardian => c.with(K::Water, 0.0),
            S::Ravager => c.with(K::Leaves, 0.0),
            S::Breeze => c.with(K::OverTrap, -1.0).with(K::Fire, -1.0),
            S::Frostbite => c.with(K::Snow, 0.0),
            S::Creaking | S::Warden => {
                let c = [K::Harm, K::Snow, K::Lava].into_iter().fold(c, |c, k| c.with(k, 8.0)).with(K::Fire, 0.0).with(K::NearFire, 0.0);
                if self.species == S::Warden { c.with(K::RailAcross, 0.0) } else { c }
            }
            _ if matches!(self.kind().goes, Goes::Fish | Goes::Squid | Goes::Swim) => c.with(K::Water, 0.0),
            S::Villager | S::WanderingTrader => tame(c),
            _ if self.kind().class == Class::Creature => tame(c),
            _ => c,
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
        let (walker, medium) = self.seated.unwrap_or_else(|| (self.walker(), self.medium()));
        let able = match medium {
            _ if self.seated.is_some() => true,
            Medium::Ground => self.on_ground || self.wet,
            Medium::Water => self.wet,
            Medium::Both => self.on_ground || self.wet,
            Medium::Air => true,
        };
        if !able || cx.paths == 0 || self.mount.is_some() && self.seated.is_none() {
            return false;
        }
        let range = self.reach();
        // `PathFinder.maxVisitedNodes`.
        let nodes = (range * 16.0) as usize;
        let to = if medium == Medium::Ground { path::surface(cx.w, to) } else { to };
        let p = if medium == Medium::Ground { path::find(cx.w, &walker, to, reach, range, nodes) } else { path::float(cx.w, &walker, medium, to, reach, range, nodes) };
        cx.paths = cx.paths.saturating_sub(p.as_ref().map_or(32, |p| p.cost.max(8)) as u32);
        // `GroundPathNavigation.trimPath`: by day a skeleton in the shade goes no farther than that.
        let p = p.map(|mut p| {
            let open = |n: &[i32; 3]| cx.w.light(n[0], n[1], n[2]).0 == 15;
            if matches!(self.species, Species::Skeleton | Species::Stray | Species::Bogged | Species::Parched) && self.wears[0].empty() && cx.day() && !open(&self.at.map(|v| (v + 0.5).floor() as i32)) {
                if let Some(i) = p.nodes.iter().position(open) {
                    p.nodes.truncate(i);
                }
            }
            p
        });
        self.nav = Nav { path: p.filter(|p| p.nodes.len() > 1), speed, tick: self.nav.tick, stuck_check: self.nav.tick, stuck_at: self.at, ..Default::default() };
        self.nav.path.is_some()
    }
    pub fn stop(&mut self) {
        self.nav.path = None;
    }
    /// `PathNavigation.getMaxPathLength`: as far as it notices anybody, and some farther.
    fn reach(&self) -> f32 {
        let least = match self.species {
            Species::Villager | Species::Bee | Species::Allay => 48.0,
            Species::Llama | Species::TraderLlama => 40.0,
            Species::Fox => 32.0,
            _ => 16.0,
        };
        self.range.clamp(least, 48.0)
    }
    /// Whether there is a way that ends within `reach` of a place (`Path.canReach`).
    fn finds(&self, cx: &mut Cx, to: [i32; 3], reach: i32) -> bool {
        let range = self.reach();
        let p = path::find(cx.w, &self.walker(), to, reach, range, (range * 16.0) as usize);
        cx.paths = cx.paths.saturating_sub(p.as_ref().map_or(32, |p| p.cost.max(8)) as u32);
        p.is_some_and(|p| p.reached)
    }
    /// `TargetGoal.canReach`: whether a way ends beside it. Too late in the tick it says no.
    fn reaches(&self, cx: &mut Cx, at: [f64; 3]) -> bool {
        if cx.paths == 0 || self.medium() != Medium::Ground {
            return false;
        }
        let to = at.map(|v| v.floor() as i32);
        let range = self.reach();
        let p = path::find(cx.w, &self.walker(), to, 0, range, (range * 16.0) as usize);
        cx.paths = cx.paths.saturating_sub(p.as_ref().map_or(32, |p| p.cost.max(8)) as u32);
        p.and_then(|p| p.nodes.last().copied()).is_some_and(|n| (n[0] - to[0]).pow(2) + (n[2] - to[2]).pow(2) <= 2)
    }
    /// `Mob.getMaxFallDistance`: with somebody to catch it takes some harm.
    fn leaps_down(&self) -> i32 {
        let risk = match self.foe {
            None => 0.0,
            Some(_) if self.species == Species::Creeper => self.health - 1.0,
            Some(_) => (self.health - self.most * 0.33 - 4.0).max(0.0),
        };
        3 + risk as i32
    }
    pub fn walker(&self) -> Walker {
        Walker { at: self.at, width: self.width(), height: self.height(), on_ground: self.on_ground, floats: self.floats, costs: self.costs(), drop: self.leaps_down(), doors: self.species == Species::Villager }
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
        if self.growth == 0 && self.species.kind().young != Young::None && std::mem::take(&mut self.small) {
            ways::grown(self, cx.events);
        }
        self.small |= self.growth < 0;
        self.love = (self.love - 1).max(0);
        if self.love > 0 && self.love % 10 == 0 {
            let (w, h) = (self.width() as f64, self.height() as f64);
            let at = [self.at[0] + (self.random.double() * 2.0 - 1.0) * w, self.at[1] + self.random.double() * h + 0.5, self.at[2] + (self.random.double() * 2.0 - 1.0) * w];
            cx.events.push(Event::Dust { dust: Bit::Heart, at, spread: 0.0, count: 1 });
        }
        self.graze = (self.graze - 1).max(0);
        let was = self.wades;
        self.bathe(cx.w);
        if self.wades && !was && self.velocity[1] < -0.3 {
            cx.events.push(Event::Dust { dust: Bit::Splash, at: self.at, spread: self.width(), count: 6 });
            self.say("entity.generic.splash", cx.events);
        }
        self.weather(cx);
        self.temper(cx);
        self.velocity.iter_mut().filter(|v| v.abs() < 0.003).for_each(|v| *v = 0.0);

        if self.is(flag::LOCKED) && self.growth < 0 {
            self.growth -= 1;
        }
        self.dash = (self.dash - 1).max(0);
        if let Some(r) = self.reins.take() {
            self.ridden(cx, r);
            return;
        }
        self.on_lead(cx);
        if self.busy {
            // `TradeWithPlayer`, `LookAtTradingPlayer`.
            self.stop();
            self.look_at(cx.player.eye, 30.0, 30.0);
        }
        let fixed = ways::fixed(self) || self.busy;
        // Goals are weighed every second tick, as the game's servers do; far from the player they can wait longer.
        let mut goals = std::mem::take(&mut self.goals);
        let often = if self.foe.is_none() && distance2(self.at, cx.player.at) > 48.0 * 48.0 { 8 } else { 2 };
        if fixed {
            // `LivingEntity.isImmobile`: neither thinks nor goes.
            (self.ahead, self.side, self.up, self.jump, self.moving) = (0.0, 0.0, 0.0, false, Move::Wait);
        } else {
            if self.driven {
                // `updateControlFlags`: whoever rides it thinks for it.
            } else if (self.age as u32).wrapping_add(self.id).is_multiple_of(often) {
                goals.tick(self, cx)
            } else {
                goals.tick_running(self, cx, false)
            }
            if self.mount.is_none() {
                self.follow(cx.w);
            }
        }
        self.goals = goals;
        if self.species == Species::Villager {
            ways::doors(self, cx);
        }
        if !fixed && self.mount.is_none() {
            self.steer(cx);
        }
        self.turn_head();
        if self.jump {
            if self.wet || self.wades && !self.on_ground || self.lava > if self.on_ground { 0.4 } else { 0.0 } {
                self.velocity[1] += 0.04;
            } else if self.on_ground && self.jump_wait == 0 {
                self.leap();
                self.jump_wait = 10;
            }
        } else {
            self.jump_wait = 0;
        }
        self.jump_wait = (self.jump_wait - 1).max(0);
        self.springs = std::mem::take(&mut self.jump);
        if self.mount.is_none() {
            if self.push(cx.others) >= 24 && self.random.int(4) == 0 {
                // `maxEntityCramming`.
                self.damage(6.0, None, None, cx.events);
            }
            if self.is_ball() { self.roll(cx.w) } else { self.travel(cx.w) }
        }
        self.turn_body();
        ways::live(self, cx);
        self.voice(cx);
    }

    /// What it is in, and where that carries it (`Entity.updateFluidInteraction`).
    fn bathe(&mut self, w: &dyn World) {
        use Species as S;
        let feet = self.at.map(|v| v.floor() as i32);
        let fluid = |y: f64| w.info(feet[0], y.floor() as i32, feet[2]).filter(|i| i.fluid).map(|i| i.lava);
        let waist = self.at[1] + (self.height() as f64 * 0.5).min(0.4);
        self.under = fluid(self.eye()[1] - 0.1) == Some(false);
        let (low, mid) = (fluid(self.at[1]), fluid(waist));
        (self.wades, self.wet) = (low == Some(false) || mid == Some(false), mid == Some(false));
        self.lava = if mid == Some(true) { 1.0 } else if low == Some(true) { 0.2 } else { 0.0 };
        // `isPushedByFluid`: those at home in water are not.
        let own = matches!(self.kind().goes, Goes::Fish | Goes::Squid | Goes::Swim) || matches!(self.species, S::Turtle | S::Frog | S::Axolotl | S::Nautilus | S::ZombieNautilus) || self.glides;
        if (low.is_some() || mid.is_some()) && !own && self.mount.is_none() {
            let b = crate::currents::bath(w, self.at, [self.width(), self.height()], self.velocity.map(f64::from));
            let deep = if self.eye()[1] - self.at[1] < 0.4 { 0.0 } else { 0.4 };
            (self.wades, self.wet, self.lava) = (b.water > 0.0, b.water > deep, b.lava as f32);
            (0..3).for_each(|i| self.velocity[i] += b.by[i] as f32);
        }
    }
    /// `Entity.isInWall`: whether its head is in something it cannot breathe in.
    fn walled(&self, w: &dyn World) -> bool {
        let (e, r) = (self.eye(), self.width() as f64 * 0.4);
        [[-r, -r], [r, -r], [-r, r], [r, r]].iter().any(|d| {
            let p = [e[0] + d[0], e[1], e[2] + d[1]];
            let b = p.map(|v| v.floor() as i32);
            w.info(b[0], b[1], b[2]).is_some_and(|i| i.opaque && !i.block.ends_with("_leaves") && i.boxes.iter().any(|b| *b == [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]))
        })
    }

    /// Sunlight burns the undead, water drowns those that breathe, falls hurt, the void kills.
    fn weather(&mut self, cx: &mut Cx) {
        use Species as S;
        let e = self.eye().map(|v| v.floor() as i32);
        let open = cx.w.light(e[0], e[1], e[2]).0 == 15;
        let rained = cx.rain && open && crate::sim::falls(cx.w.grass(e[0], e[2])) == crate::sim::Falls::Rain;
        let proof = matches!(self.species, S::Warden | S::Vex) || self.ills.has(effects::FIREPROOF);
        if rained || self.wades || proof {
            self.fire = 0;
        }
        let burns = matches!(self.species, S::Zombie | S::Skeleton | S::Stray | S::Bogged | S::Drowned | S::Frostbite | S::ZombieVillager | S::Phantom | S::ZombieHorse | S::ZombieNautilus);
        // `Mob.isSunBurnTick`: the brighter, the sooner.
        let (sky, block) = cx.w.light(e[0], e[1], e[2]);
        let bright = sky.saturating_sub(cx.dark).max(block) as f32 / 15.0;
        let bright = bright / (4.0 - 3.0 * bright);
        if burns && bright > 0.5 && cx.dark < 4 && open && !self.wet && !rained && self.random.float() * 30.0 < (bright - 0.4) * 2.0 {
            // Whoever wears something on the head is spared until that is worn out.
            let hat = &mut self.wears[0];
            if hat.empty() {
                self.fire = self.fire.max(160);
            } else if let Some(lasts) = hat.info().map(|i| i.lasts).filter(|l| *l > 0) {
                hat.worn += self.random.int(2) as u16;
                if hat.worn >= lasts {
                    *hat = Stack::default();
                }
            }
        }
        // `WaterAnimal` and all others: some live in water only, most never, and some do not mind.
        let k = self.kind();
        let fish = matches!(k.goes, Goes::Fish | Goes::Squid) || self.species == S::Nautilus;
        let either = k.undead || matches!(self.species, S::Frog | S::Turtle | S::Guardian | S::ElderGuardian | S::IronGolem | S::SulfurCube);
        let choking = if fish { !self.wet } else { !either && self.under && !self.ills.has(effects::BREATHING) };
        // Axolotls live a while on land, but not in the rain; dolphins have all their breath back at once.
        let choking = if self.species == S::Axolotl { !self.wet && !rained } else { choking };
        self.air = match self.species {
            _ if choking => self.air - 1,
            S::Dolphin => 4800,
            S::Axolotl => 6000,
            _ => (self.air + 4).min(BREATH),
        };
        if self.air <= -20 {
            self.air = 0;
            self.damage(2.0, None, None, cx.events);
        }
        if matches!(self.species, S::Enderman) && (self.wades || rained) {
            self.damage(1.0, None, None, cx.events);
        }
        if self.lava > 0.0 && !proof {
            self.fire = self.fire.max(300);
            if self.hurt == 0 && self.damage(4.0, None, None, cx.events) {
                self.scare(true);
            }
        }
        // Looked at as often as it can hurt.
        if self.age % 10 == 0 && !self.is(flag::SLEEP) && self.kind().goes != Goes::Ghost && self.walled(cx.w) {
            self.damage(1.0, None, None, cx.events);
        }
        if self.age % 5 == 0 {
            self.touch(cx);
        }
        if self.thud > 0.0 {
            let thud = std::mem::take(&mut self.thud);
            self.damage(thud, None, None, cx.events);
        }
        // `LivingEntity.aiStep`: loose snow freezes most of them, and slows them before it does.
        let chilly = !(k.undead || self.species == S::PolarBear || self.fire > 0);
        let icy = self.ills.has(effects::FREEZING);
        let cold = icy as i32 + (cx.block(self.at.map(|v| (v + 0.1).floor() as i32)) == "powder_snow") as i32;
        self.frozen = if chilly && cold > 0 { (self.frozen + cold).min(140) } else { (self.frozen - 2).max(0) };
        if self.frozen == 140 && self.age % 40 == 0 {
            self.damage(if icy { 1.5 } else { 1.0 }, None, None, cx.events);
        }
        if self.fire > 0 {
            self.fire -= 1;
            if self.fire % 20 == 0 && self.damage(1.0, None, None, cx.events) {
                self.scare(true);
            }
        }
        if !self.ills.is_empty() {
            let f = self.ills.tick();
            self.health = (self.health + f.heals).min(self.most);
            let bitten = f.poison && self.health > 1.0 || f.wither;
            if bitten && self.damage(1.0, None, None, cx.events) {
                self.scare(false);
            }
        }
        if self.at[1] < cx.w.heights().0 as f64 - 16.0 {
            self.health = 0.0;
        }
    }

    /// Cactuses, berry bushes, fires and hot floors hurt whoever touches them.
    fn touch(&mut self, cx: &mut Cx) {
        use crate::blocks::Kind;
        use Species as S;
        let r = self.width() as f64 / 2.0 + 0.01;
        let (lo, hi) = ([self.at[0] - r, self.at[1] - 0.01, self.at[2] - r].map(|v| v.floor() as i32), [self.at[0] + r, self.at[1] + self.height() as f64 - 0.01, self.at[2] + r].map(|v| v.floor() as i32));
        let feet = self.at[1].floor() as i32;
        let (mut thorns, mut flames, mut floor) = (false, false, false);
        for (x, y, z) in (lo[0]..=hi[0]).flat_map(|x| (lo[1]..=hi[1]).flat_map(move |y| (lo[2]..=hi[2]).map(move |z| (x, y, z)))) {
            let Some(i) = cx.w.info(x, y, z) else { continue };
            thorns |= i.kind == Kind::Cactus || i.kind == Kind::Berry && y >= feet && self.speed_now > 0.0 && !matches!(self.species, S::Fox | S::Bee);
            flames |= i.kind == Kind::Fire && y >= feet;
            floor |= i.block == "magma_block" && y < self.at[1].ceil() as i32 && self.on_ground && !matches!(self.species, S::Frostbite);
        }
        let proof = matches!(self.species, S::Warden | S::Vex) || self.ills.has(effects::FIREPROOF);
        let (flames, floor) = (flames && !proof, floor && !proof);
        if flames && !self.wades {
            self.fire = self.fire.max(160);
        }
        if (thorns || flames || floor) && self.damage(1.0, None, None, cx.events) {
            self.scare(true);
        }
    }
    /// Whom it was after is dead or out of the game; and `NeutralMob.updatePersistentAnger` of those that bear a grudge.
    fn temper(&mut self, cx: &mut Cx) {
        use Species as S;
        let there = |w: Who| cx.foe(w).is_some() && (w != Who::Player || cx.player.hunted);
        if self.foe.is_some_and(|w| !there(w)) {
            self.foe = None;
        }
        if self.age - self.struck_at > 100 {
            self.struck = None;
        }
        if !matches!(self.species, S::Wolf | S::Bee | S::PolarBear | S::IronGolem | S::Enderman) {
            return;
        }
        self.anger = (self.anger - 1).max(0);
        if self.angry_at.is_some_and(|w| !there(w)) {
            self.calm();
        } else {
            // Bees do not get angrier by the sight of one.
            let holds = self.species != S::Bee;
            if self.foe.is_some() {
                let new = self.angry_at != self.foe;
                self.angry_at = self.foe;
                if new || holds {
                    self.anger = 400 + self.random.int(381);
                }
            }
            if self.angry_at.is_some() && self.anger == 0 && (self.foe != Some(Who::Player) || !holds) {
                self.calm();
            }
        }
        if matches!(self.species, S::Wolf | S::Bee) {
            self.set(flag::ANGRY, self.anger > 0);
        }
    }
    /// `NeutralMob.stopBeingAngry`.
    pub fn calm(&mut self) {
        (self.struck, self.angry_at, self.foe, self.anger) = (None, None, None, 0);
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
