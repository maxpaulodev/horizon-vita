//! The game's rules, a twentieth of a second at a time: the player and what it does to blocks and mobs, mobs, items on
//! the ground, water, falling sand, explosions, day and night, and what is written to the memory card.
use crate::DIRS;
use crate::blocks::{Blocks, Hit, Kind, Land, Material, World, aim, clear, exposure, enter};
pub use needs::{Cause, Needs};
use crate::clock;
use crate::effects::{self, Blend, Effects};
use crate::enchant;
use crate::hand::Swing;
use crate::items::{self, Inventory, Stack, Thing};
use crate::math::{self, Vec3};
use crate::mobs::goals::Cx;
use crate::mobs::{self, Event, Ill, Mob, Prey, Seen, Shot, Species, distance2};
use crate::player::{Input, Player, WIDTH, sweep};
use crate::random::Random;
use crate::place;
use crate::recipes::Recipes;
use crate::recordings::Deed;
use crate::sound::{Cry, Heard, Sound};
use crate::window::{self, Store, Window};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

mod bits;
mod craft;
mod fishing;
mod fittings;
mod fluids;
mod frames;
mod grow;
mod hands;
mod hum;
mod leads;
mod lightning;
mod lying;
mod maps;
mod quests;
mod needs;
mod riding;
mod shots;
mod spawner;
mod uses;
mod rule;
mod stores;
mod trade;
mod weather;
mod wild;
mod worth;
pub use craft::{Craft, Make, PLAYER};
pub use fishing::Hook;
pub use fittings::{Ask, Fitting, reading_of};
pub use frames::{Fixture, What, left_of};
pub use leads::Tie;
pub use lightning::Bolt;
pub use lying::Drop;
pub use maps::{Map, Mark, SIDE};
pub use quests::{Answer, Quest, places as chart_places};
pub use riding::{clad, dresses, plate};
pub use uses::winding;
pub use shots::{Arrow, Cloud};
pub use stores::ENDER;
pub use weather::{Falls, Weather, falls};
pub use wild::{Fang, Hive};
pub use worth::{Levels, Orb};

/// What can be pointed at besides blocks and mobs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Aim {
    Craft(u32),
    Fixture(u32),
    Knot([i32; 3]),
}
fn near_of(s: &Sim, eye: [f64; 3], dir: [f64; 3], id: u32) -> Option<f64> {
    s.mobs.iter().find(|m| m.id == id).and_then(|m| enter(eye, dir, m.bounds(0.1))).map(|e| e.0)
}
/// What the player's hands do this tick.
#[derive(Clone, Copy, Debug, Default)]
pub struct Act {
    pub attack: bool,
    pub use_: bool,
    /// The button went down since the last tick.
    pub attack_now: bool,
    pub use_now: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Mining {
    pub at: [i32; 3],
    pub progress: f32,
}
/// Sand on its way down.
#[derive(Clone, Copy, Debug)]
pub struct Falling {
    pub id: u16,
    pub at: [f64; 3],
    pub last: [f64; 3],
    pub velocity: Vec3,
    /// Lit TNT: ticks until it goes off.
    pub fuse: Option<i32>,
}
pub use crate::specks::{Bit, Particle, Puff, Speck};

pub const HEALTH: f32 = 20.0;
pub const AIR: i32 = 300;
const REACH: f64 = 4.5;
/// How many blocks an explosion takes in a tick: light has to follow each.
const BURST: usize = 16;
/// How many of the liquids that lie ready to run are looked at in a tick.
const RUNS: usize = 6;

pub struct Sim {
    pub time: u32,
    pub ticks: u32,
    pub survival: bool,
    /// Whether mobs appear by themselves.
    pub wild: bool,
    pub clock_runs: bool,
    /// No block changes, whatever happens: for the benchmark.
    pub still: bool,
    pub player: Player,
    pub spawn: [f64; 3],
    pub health: f32,
    pub hurt: i32,
    /// How bad the last blow was.
    last_hurt: f32,
    pub air: i32,
    pub calm: i32,
    pub needs: Needs,
    /// Ticks the player burns on.
    pub fire: i32,
    pub inventory: Inventory,
    pub mobs: Vec<Mob>,
    /// Where something could be felt since the mobs' last turn.
    noises: Vec<[f64; 3]>,
    /// Parrots on the player's shoulders, and since when.
    perched: Vec<(Mob, u32)>,
    pub drops: Vec<Drop>,
    /// How far what the player sits in has turned him this tick, radians: that is spread over it.
    pub(crate) turned: f32,
    /// What the player has just picked up, on its way to him, and since how many ticks.
    pub picked_up: Vec<(Drop, i32)>,
    /// What a blast leaves, until all of it is done; and whether that is what springs up now.
    heap: Vec<([i32; 3], Stack)>,
    heaping: bool,
    pub orbs: Vec<Orb>,
    pub levels: Levels,
    pub weather: Weather,
    /// Raindrops since they were last heard.
    dripped: i32,
    /// Ticks until the next orb can be taken up.
    picked: i32,
    pub falling: Vec<Falling>,
    pub arrows: Vec<Arrow>,
    pub particles: Vec<Particle>,
    /// How many of them: none, fewer, all.
    pub dust: u8,
    pub mining: Option<Mining>,
    /// The block pointed at, and the mob if one is nearer.
    pub hit: Option<Hit>,
    pub target: Option<u32>,
    /// What else is pointed at that is neither block nor mob.
    pub aimed: Option<Aim>,
    pub swing: Swing,
    /// Ticks until the hand that struck at nothing goes on; when a charge last met someone.
    missed: i32,
    pub met: u32,
    pub eating: i32,
    /// Ticks the bow has been drawn.
    pub drawing: i32,
    /// Goes from 20 to 0 after a night slept through.
    pub slept: i32,
    /// Something to tell the player.
    pub notice: Option<std::borrow::Cow<'static, str>>,
    /// The chests and furnaces that hold something, by where they are.
    pub stores: BTreeMap<[i32; 3], Store>,
    pub window: Option<Window>,
    pub book: Recipes,
    /// The hoppers that have been put down.
    pub hoppers: BTreeSet<[i32; 3]>,
    pub sounds: Vec<Heard>,
    pub random: Random,
    /// Chance for what is only heard, and how eerie it has become.
    hums: Random,
    /// Where a villager has just learned something.
    sprung: Vec<[f64; 3]>,
    /// What each block does by itself where the player can see it.
    stirs: hum::Stirs,
    mood: f32,
    wait: i32,
    /// Ticks since the last blow, and what was held then.
    rested: i32,
    was_held: (usize, u16),
    /// This press of the button has done its work.
    taken: bool,
    sneaking: bool,
    sprinting: bool,
    next_id: u32,
    /// Blocks to look at again, by when.
    later: BTreeSet<(u32, [i32; 3])>,
    /// Liquids of new land that have yet to start running.
    pub runs: VecDeque<[i32; 3]>,
    /// Liquids that will run on, by when, and where they are.
    drips: BTreeSet<(u32, [i32; 3])>,
    dripping: std::collections::HashSet<[i32; 3]>,
    /// How many of the blocks an explosion takes go in a tick.
    pub burst: usize,
    /// How many mobs come by themselves, in hundredths of what the game has.
    pub density: u8,
    /// What an explosion still takes, and whether all of it is left lying.
    blast: VecDeque<([i32; 3], bool)>,
    /// A tree on its way up.
    rising: VecDeque<([i32; 3], u16)>,
    /// Leaves whose tree may be gone.
    bare: BTreeSet<[i32; 3]>,
    walked: f32,
    /// What works on the player, and the hearts that absorb blows.
    pub ills: Effects,
    pub spare: f32,
    /// What he rides: a mob, or a boat or cart; how long he winds up a jump, and how far that is.
    pub mount: Option<u32>,
    pub craft: Option<u32>,
    windup: i32,
    wound: f32,
    pub crafts: Vec<Craft>,
    pub fixtures: Vec<Fixture>,
    pub hook: Option<Hook>,
    pub clouds: Vec<Cloud>,
    pub bolts: Vec<Bolt>,
    pub maps: BTreeMap<u32, Map>,
    pub fittings: BTreeMap<[i32; 3], Fitting>,
    /// What is in the way of blocks that just went: for the things they leave.
    gone: Option<([i32; 3], Fitting)>,
    boxed: Option<([i32; 3], Vec<(u8, Stack)>)>,
    unhived: Option<([i32; 3], [u8; 2])>,
    rods: BTreeSet<[i32; 3]>,
    unpower: Vec<(u32, [i32; 3])>,
    /// A book that lies open, and the lectern it lies on; and what the player is asked to write, with what is there.
    pub reading: Option<(Stack, Option<[i32; 3]>)>,
    pub ask: Option<(Ask, String)>,
    /// Ticks until a thing can be used again, and how many those were.
    cools: Vec<(u16, i32, i32)>,
    /// It is the other hand that eats, draws or holds up a shield.
    pub with_other: bool,
    /// Whom a spear has struck, and until when it spares them; ticks one whirls with a trident; ticks a totem is seen.
    charged: Vec<(u32, u32)>,
    pub spin: i32,
    pub revived: i32,
    /// How high one was blown up from: only what is below that counts as a fall.
    leapt: Option<f64>,
    shot_at: bool,
    /// What is asked of whoever makes the land, and ticks until an eye may be thrown again.
    pub quests: std::collections::VecDeque<Quest>,
    asked: i32,
    /// Ticks in loose snow, and ticks on wings.
    pub frozen: i32,
    /// How far darkness and nausea have come over the player, and how far his head has turned with it.
    pub gloom: Blend,
    pub sway: Blend,
    pub reel: f32,
    /// The player's body.
    pub figure: crate::person::Figure,
    /// Who died with something in the blood that comes out then: where, how tall, and what.
    parting: Vec<([f64; 3], f32, crate::effects::Effects)>,
    glided: i32,
    on_soul: bool,
    /// Where one died last, and where the world begins.
    pub grave: Option<[f64; 3]>,
    pub home: [f64; 3],
    /// What the next enchantments come from.
    enchanting: u64,
    pub hives: BTreeMap<[i32; 3], Hive>,
    /// What villagers have a use for.
    pub sites: wild::Sites,
    /// Ticks the player still swims like a dolphin.
    grace: i32,
    lairs: Vec<wild::Lair>,
    pub fangs: Vec<Fang>,
    /// Mobs far away, as they are saved, by the column they are in.
    asleep: BTreeMap<(i32, i32), Vec<String>>,
    /// The columns that were given their animals, a bit each, sixteen by sixteen together.
    peopled: BTreeMap<(i32, i32), [u64; 4]>,
    round: u32,
    pub days: u32,
    /// For how many ticks somebody has been about each part of the world.
    lived: BTreeMap<(i32, i32), u32>,
    pub seed: i64,
    /// Whom the player struck last and who struck the player, and when: tame wolves care.
    quarry: Option<(u32, u32)>,
    bane: Option<(u32, u32)>,
    /// Until the next phantoms, trader, patrol and cat.
    waits: [i32; 4],
    siege: spawner::Siege,
    luck: i32,
    /// Ticks since the player slept.
    awake: i32,
    /// How often the deep has been woken.
    warned: i32,
    /// The game's own rules for blocks, where they are there, and what they have under way.
    pub rules: rule::Shared,
    course: rule::Course,
    /// The player's own hand is breaking the block, with the tool in it.
    by_hand: bool,
}

impl Sim {
    pub fn new(spawn: [f64; 3], yaw: f32) -> Self {
        Self {
            time: 1000,
            ticks: 0,
            survival: false,
            wild: true,
            clock_runs: true,
            still: false,
            player: Player::new(spawn, yaw),
            spawn,
            health: HEALTH,
            hurt: 0,
            last_hurt: 0.0,
            air: AIR,
            calm: 0,
            needs: Needs::default(),
            fire: 0,
            inventory: Inventory::default(),
            mobs: Vec::new(),
            noises: Vec::new(),
            perched: Vec::new(),
            drops: Vec::new(),
            turned: 0.0,
            picked_up: Vec::new(),
            heap: Vec::new(),
            heaping: false,
            orbs: Vec::new(),
            levels: Levels::default(),
            weather: Weather::default(),
            dripped: 0,
            picked: 0,
            falling: Vec::new(),
            arrows: Vec::new(),
            particles: Vec::new(),
            dust: 2,
            mining: None,
            hit: None,
            target: None,
            aimed: None,
            swing: Swing::default(),
            missed: 0,
            met: 0,
            eating: 0,
            drawing: 0,
            slept: 0,
            notice: None,
            stores: BTreeMap::new(),
            window: None,
            book: Recipes::default(),
            hoppers: BTreeSet::new(),
            sounds: Vec::new(),
            random: Random::new(20261226),
            hums: Random::new(26),
            sprung: Vec::new(),
            stirs: hum::Stirs::default(),
            mood: 0.0,
            wait: 0,
            rested: 100,
            was_held: (0, 0),
            taken: false,
            sneaking: false,
            sprinting: false,
            next_id: 1,
            later: BTreeSet::new(),
            runs: VecDeque::new(),
            drips: BTreeSet::new(),
            dripping: Default::default(),
            burst: BURST,
            density: 100,
            blast: VecDeque::new(),
            rising: VecDeque::new(),
            bare: BTreeSet::new(),
            walked: 0.0,
            ills: Effects::default(),
            spare: 0.0,
            mount: None,
            craft: None,
            windup: 0,
            wound: 0.0,
            crafts: Vec::new(),
            fixtures: Vec::new(),
            hook: None,
            clouds: Vec::new(),
            bolts: Vec::new(),
            maps: BTreeMap::new(),
            fittings: BTreeMap::new(),
            gone: None,
            boxed: None,
            unhived: None,
            rods: BTreeSet::new(),
            unpower: Vec::new(),
            reading: None,
            ask: None,
            cools: Vec::new(),
            with_other: false,
            charged: Vec::new(),
            spin: 0,
            revived: 0,
            leapt: None,
            shot_at: false,
            quests: Default::default(),
            asked: 0,
            frozen: 0,
            gloom: Blend::default(),
            sway: Blend::default(),
            reel: 0.0,
            figure: crate::person::Figure::default(),
            parting: Vec::new(),
            glided: 0,
            on_soul: false,
            grave: None,
            home: spawn,
            enchanting: 1,
            hives: BTreeMap::new(),
            sites: wild::Sites::default(),
            grace: 0,
            lairs: Vec::new(),
            fangs: Vec::new(),
            asleep: BTreeMap::new(),
            peopled: BTreeMap::new(),
            round: 0,
            days: 0,
            lived: BTreeMap::new(),
            seed: 0,
            quarry: None,
            bane: None,
            waits: [1200, 24000, 12000, 1200],
            siege: Default::default(),
            luck: 0,
            awake: 0,
            warned: 0,
            rules: None,
            course: rule::Course::new(0),
            by_hand: false,
        }
    }
    pub fn dead(&self) -> bool {
        self.health <= 0.0
    }
    /// The things a new player starts with: building blocks on the bar, tools to survive with.
    pub fn outfit(&mut self, blocks: &Blocks) {
        for (i, n) in ["grass_block", "cobblestone", "oak_planks", "oak_log", "glass", "torch", "oak_stairs"].iter().enumerate() {
            if let Some(item) = blocks.item(n) {
                self.inventory.slots[i] = Stack::new(item, 64);
            }
        }
        let own = |n: &str| items::by_name(blocks, n);
        for (i, n) in ["iron_pickaxe", "iron_sword", "iron_axe", "iron_shovel", "shears", "bread", "apple", "wheat", "carrot", "wheat_seeds", "water_bucket"].iter().enumerate() {
            if let Some(item) = own(n) {
                self.inventory.slots[7 + i] = Stack::new(item, items::most(item).min(16));
            }
        }
    }
    /// A new life in survival with nothing at all; what was built stays.
    pub fn start_over(&mut self, spawn: [f64; 3]) {
        let mut new = Self::new(spawn, self.player.yaw);
        new.book = std::mem::take(&mut self.book);
        new.enchanting = self.enchanting;
        new.stores = std::mem::take(&mut self.stores);
        (new.survival, new.wild, new.clock_runs) = (true, self.wild, self.clock_runs);
        (new.random, new.seed, new.hives) = (self.random.clone(), self.seed, std::mem::take(&mut self.hives));
        // The land goes on as it was, and what is due in it is counted in ticks.
        (new.hoppers, new.dust, new.density, new.ticks) = (std::mem::take(&mut self.hoppers), self.dust, self.density, self.ticks);
        (new.fittings, new.fixtures, new.crafts) = (std::mem::take(&mut self.fittings), std::mem::take(&mut self.fixtures), std::mem::take(&mut self.crafts));
        new.crafts.iter_mut().for_each(|c| c.riders.clear());
        new.lived = std::mem::take(&mut self.lived);
        (new.maps, new.rods, new.home, new.next_id) = (std::mem::take(&mut self.maps), std::mem::take(&mut self.rods), self.home, self.next_id);
        (new.rules, new.course) = (self.rules.take(), std::mem::replace(&mut self.course, rule::Course::new(0)));
        *self = new;
    }
    /// Another game in the same land by the same rules, for trying things out.
    pub fn sketch(&self, at: [f64; 3], yaw: f32) -> Self {
        let mut new = Self::new(at, yaw);
        (new.seed, new.dust, new.density, new.rules, new.course) = (self.seed, self.dust, self.density, self.rules.clone(), rule::Course::new(self.seed));
        new
    }
    /// Whether an explosion has yet to take some of its blocks.
    pub fn blasting(&self) -> bool {
        !self.blast.is_empty()
    }
    pub fn respawn(&mut self) {
        self.player = Player::new(self.spawn, self.player.yaw);
        (self.health, self.hurt, self.air, self.calm) = (HEALTH, 0, AIR, 0);
        (self.needs, self.fire, self.eating, self.drawing) = (Needs::default(), 0, 0, 0);
        (self.awake, self.warned) = (0, 0);
        self.ills.clear();
        (self.spare, self.mount, self.craft, self.hook, self.leapt) = (0.0, None, None, None, None);
        self.mobs.iter_mut().filter(|m| m.foe == Some(mobs::Who::Player)).for_each(|m| m.foe = None);
    }
    /// Has a sound heard, a little higher or lower each time.
    fn sound(&mut self, s: Sound, at: [f64; 3]) {
        let pitch = if let Sound::Block(..) = s { 1.0 } else { 1.0 + self.random.triangle() * 0.2 };
        self.hear(s, at, s.volume(), pitch);
    }
    fn say(&mut self, name: &'static str, at: [f64; 3], volume: f32, pitch: f32) {
        self.hear(Sound::Named(name), at, volume, pitch);
    }
    fn hear(&mut self, sound: Sound, at: [f64; 3], volume: f32, pitch: f32) {
        // `GameEvent`s that a warden feels go by the sounds that come with them; steps it looks out for itself.
        let felt = match sound {
            Sound::Block(d, _) => d != Deed::Step,
            Sound::Named(n) => ["explode", ".open", ".close", "_open", "_close", ".eat", ".drink", "arrow.", "bucket.", ".click", "splash", ".shoot", "trident.", "note_block"].iter().any(|k| n.contains(k)) && !n.contains("warden"),
            _ => false,
        };
        if felt && self.noises.len() < 16 {
            self.noises.push(at);
        }
        if self.sounds.len() < 32 {
            self.sounds.push(Heard { sound, at, volume, pitch });
        }
    }

    pub fn tick(&mut self, land: &mut dyn Land, input: &Input, act: &Act) {
        self.ticks = self.ticks.wrapping_add(1);
        if self.clock_runs {
            self.time = (self.time + 1) % clock::DAY;
            self.days += (self.time == 0) as u32;
        }
        self.hurt = (self.hurt - 1).max(0);
        self.swing.tick();
        self.wait = (self.wait - 1).max(0);
        self.slept = (self.slept - 1).max(0);
        self.revived = (self.revived - 1).max(0);
        self.calm += 1;
        self.sneaking = input.sneak;
        let under = self.player.under;
        if !self.dead() {
            self.ail();
            self.walk(land, input);
            self.point(land.world());
            self.hands(land, act);
        } else {
            self.sail(land, &Input::default());
        }
        self.blocks(land);
        self.lead_on(land);
        self.live(land);
        self.hold_on(land);
        self.things(land);
        self.fish(land);
        self.hang_on(land);
        self.flicker(land);
        self.survey(land);
        self.keep_shop(land);
        if self.window.is_some() {
            self.settle_bench(land);
            self.reckon(land);
            self.redraw_all();
        }
        self.weather(land);
        self.nature(land);
        self.dwell();
        self.trade();
        self.pass_on(land);
        self.embody();
        self.hum(land.world(), under);
        if self.ruled() {
            self.rule(land);
        } else {
            self.grow(land);
        }
        self.cook(land);
        land.lighten();
    }

    fn walk(&mut self, land: &mut dyn Land, input: &Input) {
        // Whoever crouches gets off what he rides.
        if input.sneak && (self.mount.is_some() || self.craft.is_some()) {
            self.dismount(land);
        }
        self.steer(input);
        self.sail(land, input);
        if self.mount.is_some() || self.craft.is_some() {
            (self.sprinting, self.sneaking) = (false, false);
            self.suffer(land);
            return;
        }
        let was_wet = self.player.wet;
        self.grace = (self.grace - 1).max(0);
        self.player.grace = self.grace > 0 || self.ills.has(effects::DOLPHIN);
        let drawn = if self.eating > 0 || self.drawing > 0 && !self.inventory.hand().name().ends_with("_spear") { 0.2 } else { 1.0 };
        let input = &Input { hungry: self.survival && self.needs.food <= 6 || drawn < 1.0 || self.ills.has(effects::BLINDNESS), walk: input.walk.map(|v| v * drawn), ..*input };
        // A rocket that pushes was noted in the last tick.
        self.player.traits.rocket = self.arrows.iter().any(|a| a.carried);
        self.player.tick(input, &Dyn(land.world()));
        self.glide_on();
        self.sprinting = self.player.sprinting;
        let p = &self.player;
        let at = p.pos;
        let [x, y, z] = p.velocity;
        let speed = (x * x * 0.2 + y * y + z * z * 0.2).sqrt();
        let (wet, walked) = (p.wet, p.walked);
        if wet && !was_wet {
            // `Entity.doWaterSplashEffect`.
            let loud = (speed * 0.2).min(1.0);
            let pitch = 1.0 + self.random.triangle() * 0.4;
            self.say(if loud < 0.25 { "entity.player.splash" } else { "entity.player.splash.high_speed" }, at, loud, pitch);
        }
        if walked - self.walked > 1.67 {
            self.walked = walked;
            if wet {
                let pitch = 1.0 + self.random.triangle() * 0.4;
                self.say("entity.player.swim", at, (speed * 0.35).min(1.0), pitch);
            } else if let Some(id) = trodden(land.world(), at) {
                self.sound(Sound::Block(Deed::Step, id), at);
            }
        }
        self.suffer(land);
    }

    pub fn eye(&self) -> [f64; 3] {
        self.player.eye(1.0)
    }
    fn point(&mut self, w: &dyn World) {
        let eye = self.eye();
        let dir = math::forward(self.player.yaw, self.player.pitch).map(f64::from);
        self.hit = aim(w, eye, dir, if self.survival { REACH } else { REACH + 0.5 });
        let far = self.hit.map_or(f64::INFINITY, |h| h.distance).min(if self.survival { 3.0 } else { 5.0 });
        let near = self.mobs.iter().filter(|m| m.alive() && Some(m.id) != self.mount).filter_map(|m| enter(eye, dir, m.bounds(0.1)).map(|e| (e.0, m.id)));
        self.target = near.filter(|n| n.0 <= far).min_by(|a, b| a.0.total_cmp(&b.0)).map(|n| n.1);
        // Boats, carts, paintings and the rest are pointed at like mobs, and so are knots.
        let far = self.target.and_then(|t| near_of(self, eye, dir, t)).unwrap_or(far);
        let craft = self.craft_ahead(eye, dir, far).map(|c| (c.0, Aim::Craft(c.1)));
        let fixed = self.fixture_ahead(eye, dir, far).map(|c| (c.0, Aim::Fixture(c.1)));
        let knots = self.knots();
        let knot = knots.iter().filter_map(|k| {
            let b = std::array::from_fn(|i| k[i % 3] as f64 + if i < 3 { 0.3125 } else { 0.6875 } + if i % 3 == 1 { if i < 3 { -0.0625 } else { 0.0625 } } else { 0.0 });
            enter(eye, dir, b).map(|e| (e.0, Aim::Knot(*k)))
        }).filter(|k| k.0 <= far + 0.2);
        self.aimed = craft.into_iter().chain(fixed).chain(knot).min_by(|a, b| a.0.total_cmp(&b.0)).map(|a| a.1);
        if self.aimed.is_some() {
            self.target = None;
        }
        if self.target.is_some() || self.aimed.is_some() {
            self.hit = None;
        }
    }

    /// Breaks a block, with its crumbs and its sound, and its loot if `loot`.
    pub fn shatter(&mut self, land: &mut dyn Land, p: [i32; 3], loot: bool) {
        let Some(id) = land.block(p[0], p[1], p[2]).filter(|&b| b != 0) else { return };
        let info = land.blocks().get(id);
        if info.fluid && !info.wet || (info.hardness < 0.0 && self.survival) {
            return;
        }
        if self.ruled() {
            let block = info.block;
            let (survival, by_hand) = (self.survival, self.by_hand);
            let at = crate::rules::at(p);
            let tool = self.inventory.hand();
            let silk = by_hand && enchant::of(&tool, "silk_touch") > 0;
            let gone = self.act(land, |r, l, t| if by_hand { r.blocks.player_destroy_block(l, t, at, !survival, loot, None) } else { r.blocks.destroy_block(l, t, at, loot) });
            if gone == Some(true) && loot {
                // `Block.playerDestroy`: a player's own blow leaves the loot to the caller, tool and all.
                if by_hand {
                    self.spoils(land.blocks(), id, p, None);
                    let was = horizon_world::registry::BlockStateId(id as u32);
                    self.act(land, |r, l, t| match block {
                        "ice" => r.blocks.ice_destroyed_by_player(l, t, at, was, silk),
                        "turtle_egg" => r.blocks.turtle_egg_destroyed_by_player(l, t, at, was),
                        _ => {}
                    });
                }
                if !silk && let Some((least, most)) = worth::of_block(block) {
                    let points = least + self.random.int(most - least + 1);
                    self.reward(points, middle(p));
                }
            }
            return;
        }
        // The water something stood in stays behind.
        let rest = if info.wet { land.blocks().water[8] } else { 0 };
        let log = info.block.ends_with("_log") || info.block.ends_with("_wood");
        let at = middle(p);
        self.crumble(land.blocks(), id, p);
        self.sound(Sound::Block(Deed::Break, id), at);
        self.change(land, p, rest);
        if log {
            self.bare_around(land.world(), p);
        }
        if loot {
            if let Some((least, most)) = worth::of_block(&land.blocks().get(id).block) {
                let points = least + self.random.int(most - least + 1);
                self.reward(points, at);
            }
            self.spoils(land.blocks(), id, p, None);
        }
    }
    /// What a broken block leaves. `blast`: how strong the explosion was, where such loses things.
    fn spoils(&mut self, blocks: &Blocks, id: u16, p: [i32; 3], blast: Option<f32>) {
        let tool = if self.by_hand || !self.ruled() { self.inventory.hand() } else { Stack::default() };
        let info = blocks.get(id);
        // Its table asks for somebody who breaks it: washed away it leaves nothing.
        if info.block == "snow" && self.ruled() && !self.by_hand && blast.is_none() {
            return;
        }
        match blocks.loot(id, tool, blast, &mut self.random) {
            Some(list) => {
                // The sherds of a smashed pot come from the pot, not from its table.
                if info.block == "decorated_pot" && blocks.property(id, "cracked") == Some("true") {
                    self.shards(p, blocks).into_iter().for_each(|s| self.pop(s, p));
                }
                for f in list {
                    let Some(s) = f.stack(blocks).filter(|s| !s.empty()) else { continue };
                    for s in self.endow(p, s, &f.name) {
                        self.pop(s, p);
                    }
                }
            }
            None if info.loot != 0 => {
                let name = blocks.get(info.loot).block;
                for s in self.endow(p, Stack::new(info.loot, 1), name) {
                    self.pop(s, p);
                }
            }
            None if info.block == "short_grass" && self.random.int(8) == 0 => {
                if let Some(seeds) = Thing::named("wheat_seeds") {
                    self.pop(Stack::new(seeds.id(), 1), p);
                }
            }
            _ => {}
        }
    }

    /// `Entity.getViewYRot`: where the player looks between two ticks. His own hand turns him at once, a boat over the tick.
    pub fn view_yaw(&self, part: f32) -> f32 {
        self.player.yaw - self.turned * (1.0 - part.clamp(0.0, 1.0))
    }

    /// Sets a block and has it and its neighbours looked at soon.
    pub fn change(&mut self, land: &mut dyn Land, p: [i32; 3], id: u16) {
        if self.still {
            return;
        }
        if self.ruled() {
            self.set(land, p, id);
            return;
        }
        let old = land.block(p[0], p[1], p[2]).unwrap_or(0);
        if land.blocks().get(old).kind == Kind::Chest && land.blocks().get(old).block != land.blocks().get(id).block {
            self.unlock(land, p);
        }
        if land.set(p[0], p[1], p[2], id) {
            self.stir(p);
            self.sites.changed(land.blocks(), p, id);
            // A chest or a furnace that is gone lets go of what it held; one that only lights up does not.
            if land.blocks().get(old).block != land.blocks().get(id).block && let Some(store) = self.stores.remove(&p) {
                store.items.into_iter().for_each(|s| self.spill(s, p));
            }
        }
    }
    fn stir(&mut self, p: [i32; 3]) {
        self.later.insert((self.ticks + 2, p));
        for d in DIRS {
            self.later.insert((self.ticks + 2, [p[0] + d[0], p[1] + d[1], p[2] + d[2]]));
        }
    }

    /// Water, sand, and what has lost its footing.
    fn blocks(&mut self, land: &mut dyn Land) {
        for _ in 0..self.burst {
            let Some((p, all)) = self.blast.pop_front() else { break };
            let id = land.block(p[0], p[1], p[2]).unwrap_or(0);
            let info = land.blocks().get(id);
            if id == 0 || info.fluid || info.hardness < 0.0 {
                continue;
            }
            if info.kind == Kind::Tnt {
                let fuse = 10 + self.random.int(20);
                self.prime(land, p, fuse);
                continue;
            }
            self.change(land, p, 0);
            if self.survival {
                self.heaping = true;
                self.spoils(land.blocks(), id, p, (!all).then_some(3.0));
                self.heaping = false;
            }
        }
        if self.blast.is_empty() && !self.heap.is_empty() {
            self.drop_heap();
        }
        // A few blocks a tick: light has to follow each.
        for _ in 0..10 {
            let Some((p, id)) = self.rising.pop_front() else { break };
            if land.info(p[0], p[1], p[2]).is_some_and(|i| !i.fluid && (i.gives_way || i.boxes.is_empty() || i.kind == Kind::Leaves && land.blocks().get(id).kind != Kind::Leaves)) {
                self.change(land, p, id);
            }
        }
        for _ in 0..if self.ruled() { 0 } else { RUNS } {
            let Some(p) = self.runs.pop_front() else { break };
            self.later.insert((self.ticks + 1, p));
        }
        for _ in 0..48 {
            let Some(&first) = self.later.first().filter(|l| l.0 <= self.ticks) else { break };
            self.later.remove(&first);
            let p = first.1;
            let Some(id) = land.block(p[0], p[1], p[2]).filter(|&b| b != 0) else { continue };
            let info = land.blocks().get(id);
            let below = land.info(p[0], p[1] - 1, p[2]);
            if info.fluid && !info.wet {
                self.drip(land, p, id);
            } else if info.drops_down && below.is_some_and(|b| b.gives_way || b.boxes.is_empty() && b.block != "powder_snow") && p[1] > land.heights().0 {
                self.change(land, p, 0);
                let at = [p[0] as f64 + 0.5, p[1] as f64, p[2] as f64 + 0.5];
                self.falling.push(Falling { id, at, last: at, velocity: [0.0; 3], fuse: None });
            } else if info.kind == Kind::Fire {
                self.burn(land, p);
            } else if !place::stands(land.world(), p, id) {
                if info.kind == Kind::Farmland {
                    let dirt = land.blocks().dirt;
                    self.change(land, p, dirt);
                } else {
                    self.shatter(land, p, self.survival);
                }
            } else {
                let new = place::join(land.world(), p, id);
                if new != id {
                    self.change(land, p, new);
                }
            }
        }
        self.drips(land);
        let mut booms = Vec::new();
        let mut all = std::mem::take(&mut self.falling);
        all.retain_mut(|f| {
            // `PrimedTnt.tick` and `FallingBlockEntity.tick`.
            f.last = f.at;
            f.velocity[1] -= 0.04;
            let want = f.velocity;
            let got = sweep(f.at, want, [0.98, 0.98], &crate::player::Trodden::firm(&Dyn(land.world())));
            (0..3).for_each(|i| f.at[i] += got[i] as f64);
            let landed = got[1] != want[1] && want[1] < 0.0;
            f.velocity = std::array::from_fn(|i| if got[i] == want[i] { want[i] * 0.98 } else { 0.0 });
            if landed {
                (f.velocity[0], f.velocity[2]) = (f.velocity[0] * 0.7, f.velocity[2] * 0.7);
            }
            if let Some(fuse) = &mut f.fuse {
                *fuse -= 1;
                if *fuse <= 0 {
                    booms.push([f.at[0], f.at[1] + 0.98 * 0.0625, f.at[2]]);
                }
                return *fuse > 0;
            }
            if !landed && f.at[1] > land.heights().0 as f64 - 8.0 {
                return true;
            }
            let p = [f.at[0].floor() as i32, (f.at[1] + 0.01).floor() as i32, f.at[2].floor() as i32];
            if self.ruled() {
                let id = horizon_world::registry::BlockStateId(f.id as u32);
                if self.act(land, |r, l, t| r.blocks.falling_block_landed(l, t, crate::rules::at(p), id, false, false)) == Some(horizon_world::level::Landing::Broken) {
                    let item = land.blocks().item(land.blocks().get(f.id).block).unwrap_or(f.id);
                    self.drop(Stack::new(item, 1), f.at);
                }
                return false;
            }
            if land.info(p[0], p[1], p[2]).is_some_and(|i| i.gives_way || (i.boxes.is_empty() && !i.fluid && i.block != "powder_snow")) {
                self.change(land, p, f.id);
            } else {
                self.drop(Stack::new(f.id, 1), f.at);
            }
            false
        });
        all.append(&mut self.falling);
        self.falling = all;
        booms.into_iter().for_each(|at| self.explode(land, at, 4.0));
    }

    /// `ServerExplosion`: rays from the middle, each spent on the blocks it passes, and a push for all that is near.
    pub fn explode(&mut self, land: &mut dyn Land, at: [f64; 3], power: f32) {
        let pitch = (1.0 + self.random.triangle() * 0.2) * 0.7;
        self.say("entity.generic.explode", at, 4.0, pitch);
        let from = at;
        let mut broken = std::collections::HashSet::new();
        for i in 0..16 {
            for j in 0..16 {
                for k in 0..16 {
                    if ![i, j, k].iter().any(|v| *v == 0 || *v == 15) {
                        continue;
                    }
                    let d = [i, j, k].map(|v| v as f64 / 15.0 * 2.0 - 1.0);
                    let l = d.iter().map(|v| v * v).sum::<f64>().sqrt();
                    let mut left = power * (0.7 + self.random.float() * 0.6);
                    let mut p = from;
                    while left > 0.0 {
                        let b = p.map(|v| v.floor() as i32);
                        let Some(info) = land.info(b[0], b[1], b[2]) else { break };
                        if !info.boxes.is_empty() || info.hardness == 0.0 || info.fluid {
                            left -= (toughness(info) + 0.3) * 0.3;
                            if left > 0.0 {
                                broken.insert(b);
                            }
                        }
                        (0..3).for_each(|i| p[i] += d[i] / l * 0.3);
                        left -= 0.225;
                    }
                }
            }
        }
        // From the outside in and the top down, so that light has the least to do.
        let mut broken: Vec<[i32; 3]> = broken.into_iter().filter(|b| land.block(b[0], b[1], b[2]).is_some_and(|b| b != 0)).collect();
        broken.sort_unstable_by_key(|b| (-b[1], b[0], b[2]));
        self.flash(from, power);
        // `ClientLevel.trackExplosionEffects`: puffs that fly off from the blocks that were blown away.
        for i in 0..broken.len().min(40) {
            let b = broken[self.random.int(broken.len() as i32) as usize];
            let p: [f64; 3] = b.map(|c| c as f64 + self.random.double());
            let far = distance2(p, from).sqrt().max(0.1);
            let speed = (0.5 / (far / power as f64 + 0.1)) as f32 * (self.random.float() * self.random.float() + 0.3);
            let away: Vec3 = std::array::from_fn(|i| ((p[i] - from[i]) / far) as f32 * speed);
            let half = std::array::from_fn(|i| (p[i] + from[i]) / 2.0);
            if i % 2 == 0 { self.puff(Bit::Poof, half, away) } else { self.puff(Bit::Smoke, p, away) }
        }
        self.blast.extend(broken.into_iter().map(|p| (p, power > 3.5)));
        self.shove_all(land, from, power);
    }
    /// `ServerExplosion.hurtEntities`: who is near is hurt and pushed away by how near they are and how much of them
    /// the middle sees. What the blast itself sets off, such as other TNT, comes only after.
    fn shove_all(&mut self, land: &mut dyn Land, from: [f64; 3], power: f32) {
        let reach = power as f64 * 2.0;
        // The harm, and the push from the middle toward `point`.
        let blow = |feet: [f64; 3], point: [f64; 3], [wide, high]: [f32; 2], w: &dyn World| -> Option<(f32, Vec3)> {
            let far = distance2(from, feet).sqrt() / reach;
            if far > 1.0 {
                return None;
            }
            let hit = (1.0 - far) as f32 * exposure(w, from, feet, [wide, high]);
            let l = distance2(from, point).sqrt().max(1e-4);
            Some((((hit * hit + hit) / 2.0 * 7.0 * reach as f32 + 1.0).floor(), std::array::from_fn(|i| ((point[i] - from[i]) / l) as f32 * hit)))
        };
        let push = |v: &mut Vec3, by: Vec3| (0..3).for_each(|i| v[i] += by[i]);
        let me = [WIDTH, self.player.height()];
        if let Some((harm, by)) = blow(self.player.pos, self.eye(), me, land.world()) {
            self.harm(harm, Cause::Blast);
            if !self.player.flying {
                push(&mut self.player.velocity, by);
            }
        }
        let mut events = Vec::new();
        for m in &mut self.mobs {
            let Some((harm, by)) = blow(m.at, m.eye(), [m.width(), m.height()], land.world()) else { continue };
            if m.is_ball() {
                let fuse = 15 + (m.id % 30) as i32;
                if !m.prime(land.world(), fuse, &mut events) {
                    m.bat(land.world(), harm, from, &mut events);
                }
            }
            m.damage(harm, None, None, &mut events);
            push(&mut m.velocity, by);
        }
        for f in &mut self.falling {
            // `PrimedTnt` is taken by its feet, all else by its eyes.
            let point = [f.at[0], f.at[1] + if f.fuse.is_some() { 0.0 } else { 0.833 }, f.at[2]];
            if let Some((_, by)) = blow(f.at, point, [0.98, 0.98], land.world()) {
                push(&mut f.velocity, by);
            }
        }
        // Things that lie about bear five points.
        let w = land.world();
        self.drops.retain_mut(|d| {
            let hit = blow(d.at, [d.at[0], d.at[1] + 0.2125, d.at[2]], [0.25, 0.25], w);
            if let Some((_, by)) = hit {
                push(&mut d.velocity, by);
            }
            !hit.is_some_and(|h| d.hurt(h.0))
        });
        self.orbs.retain_mut(|o| {
            let hit = blow(o.at, [o.at[0], o.at[1] + 0.425, o.at[2]], [0.5, 0.5], w);
            if let Some((_, by)) = hit {
                o.push(by);
            }
            hit.is_none_or(|h| h.0 < 5.0)
        });
        for a in self.arrows.iter_mut().filter(|a| !a.stuck) {
            if let Some((_, by)) = blow(a.at, a.at, [0.5, 0.5], w) {
                push(&mut a.velocity, by);
            }
        }
        let known: Vec<([f64; 3], [f32; 2], Option<(f32, Vec3)>)> = self.crafts.iter().map(|c| (c.at, c.size(), blow(c.at, c.at, c.size(), w))).collect();
        let near: Vec<([f64; 3], bool)> = self.fixtures.iter().map(|f| (f.at, blow(f.at, f.at, [0.5, 0.5], w).is_some())).collect();
        self.blast_crafts(land, &mut |at, _| known.iter().find(|k| k.0 == at).and_then(|k| k.2));
        self.blast_fixtures(land, &mut |at| near.iter().any(|n| n.0 == at && n.1));
        self.carry_out(land, events);
    }

    /// Items, arrows and particles.
    fn things(&mut self, land: &mut dyn Land) {
        self.lie(land);
        self.shots(land);
        let w = land.world();
        self.orbs(w);
        self.drift(w);
    }

    /// Everything but the blocks, a line each. The last line tells a whole file from one cut short.
    pub fn save(&self, blocks: &Blocks) -> String {
        let p = &self.player;
        let mut o = format!("horizon-vita 1\ntime {}\nrules {} {} {}\nplayer {} {} {} {} {} {} {} {}\nheld {}\n", self.time, self.survival as u8, self.wild as u8, self.clock_runs as u8, p.pos[0], p.pos[1], p.pos[2], p.yaw, p.pitch, p.flying as u8, self.health, self.air, self.inventory.held);
        o += &format!("needs {} {} {} {}\nspawn {} {} {}\nlevels {} {}\nweather {} {} {} {}\n", self.needs.food, self.needs.rest, self.needs.tired, self.fire, self.spawn[0], self.spawn[1], self.spawn[2], self.levels.level, self.levels.part, self.weather.raining as u8, self.weather.thundering as u8, self.weather.until[0], self.weather.until[1]);
        let line = |kind: &str, i: usize, s: &Stack| format!("{kind} {i} {} {} {} {}\n", s.count, items::name(blocks, s.item), s.worn, crate::extra::text(blocks, s.more));
        // What lies on an open crafting grid is saved with the rest.
        let laid = self.window.iter().flat_map(|w| w.grid.iter().chain([&w.carried])).filter(|s| !s.empty());
        for (i, s) in self.inventory.slots.iter().enumerate().filter(|s| !s.1.empty()) {
            o += &line("slot", i, s);
        }
        for (i, s) in self.inventory.armor.iter().enumerate().filter(|s| !s.1.empty()) {
            o += &line("armor", i, s);
        }
        if !self.inventory.off.empty() {
            o += &line("other", 0, &self.inventory.off);
        }
        o += &format!("self {} {} {} {} {} {}\n", self.spare, self.enchanting, self.home[0], self.home[1], self.home[2], self.ills.text());
        if let Some(g) = self.grave {
            o += &format!("grave {} {} {}\n", g[0], g[1], g[2]);
        }
        o += &self.map_lines();
        for p in &self.hoppers {
            o += &format!("hopper {} {} {}\n", p[0], p[1], p[2]);
        }
        for (p, s) in &self.stores {
            o += &format!("store {} {} {} {} {} {} {} {} {} {}\n", p[0], p[1], p[2], s.furnace as u8, s.items.len(), s.burn, s.burns, s.cook, s.cooks, s.worth);
            s.items.iter().enumerate().filter(|s| !s.1.empty()).for_each(|(i, s)| o += &line("in", i, s));
        }
        let lies = |at: [f64; 3], s: &Stack| format!("drop {} {} {} {} {} {} {}\n", at[0], at[1], at[2], s.count, items::name(blocks, s.item), s.worn, crate::extra::text(blocks, s.more));
        for s in laid {
            o += &lies(p.pos, s);
        }
        o += &self.fitting_lines(blocks);
        o += &self.fixture_lines(blocks);
        self.crafts.iter().for_each(|c| o += &self.craft_line(blocks, c));
        self.rods.iter().for_each(|p| o += &format!("rod {} {} {}\n", p[0], p[1], p[2]));
        for m in self.mobs.iter().chain(self.perched.iter().map(|m| &m.0)).filter(|m| m.alive()) {
            o += &format!("mob {}\n", wild::mob_line(m, blocks));
        }
        for l in self.asleep.values().flatten() {
            o += &format!("mob {l}\n");
        }
        for (r, p) in &self.peopled {
            o += &format!("peopled {} {} {:x} {:x} {:x} {:x}\n", r.0, r.1, p[0], p[1], p[2], p[3]);
        }
        for (p, h) in &self.hives {
            o += &format!("hive {} {} {} {} {}\n", p[0], p[1], p[2], h.bees, h.honey);
        }
        self.lived.iter().for_each(|((x, z), n)| o += &format!("lived {x} {z} {n}\n"));
        o += &format!("wild {} {} {} {}\n", self.days, self.awake, self.luck, self.waits.map(|w| w.to_string()).join(" "));
        for d in &self.drops {
            o += &lies(d.at, &d.stack);
        }
        for f in &self.falling {
            o += &format!("drop {} {} {} 1 {}\n", f.at[0], f.at[1], f.at[2], items::name(blocks, f.id));
        }
        o += &self.course_lines();
        o + "end\n"
    }
    /// Who sits on whom has to agree once all of a saved game is there.
    fn settle_riders(&mut self) {
        let ids: Vec<u32> = self.mobs.iter().map(|m| m.id).collect();
        for c in &mut self.crafts {
            c.riders.retain(|r| ids.contains(r));
            self.next_id = self.next_id.max(c.id);
        }
        self.next_id = self.fixtures.iter().map(|f| f.id).fold(self.next_id, u32::max);
        self.mount = self.mobs.iter().find(|m| m.rider == Some(PLAYER)).map(|m| m.id);
        let on: Vec<(u32, u32)> = self.mobs.iter().filter_map(|m| Some((m.id, m.mount?))).collect();
        for (id, on) in on {
            let craft = self.crafts.iter().any(|c| c.id == on && c.riders.contains(&id));
            let mob = self.mobs.iter_mut().find(|m| m.id == on);
            if let Some(m) = mob {
                m.rider = Some(id);
            } else if !craft && let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                m.mount = None;
            }
        }
    }
    /// Takes up a saved game. `None` for a file that is damaged; unknown lines are passed over.
    pub fn load(&mut self, blocks: &Blocks, text: &str) -> Option<()> {
        if !text.starts_with("horizon-vita ") || !text.ends_with("end\n") {
            return None;
        }
        let mut new = Self::new(self.spawn, self.player.yaw);
        new.seed = self.seed;
        let mut last = None;
        let mut homed = false;
        for line in text.lines() {
            let mut words = line.split(' ');
            let kind = words.next()?;
            let words: Vec<&str> = words.collect();
            let n = |i: usize| words.get(i).and_then(|w| w.parse::<f64>().ok()).filter(|v| v.is_finite());
            match kind {
                "time" => new.time = n(0)? as u32 % clock::DAY,
                "rules" => (new.survival, new.wild, new.clock_runs) = (n(0)? != 0.0, n(1)? != 0.0, n(2)? != 0.0),
                "player" => {
                    new.player = Player::new([n(0)?, n(1)?, n(2)?], n(3)? as f32);
                    new.player.pitch = n(4)? as f32;
                    new.player.flying = n(5)? != 0.0;
                    (new.health, new.air) = (n(6)? as f32, n(7)? as i32);
                }
                "held" => new.inventory.held = (n(0)? as usize).min(items::BAR - 1),
                "needs" => {
                    new.needs = Needs { food: n(0)?.clamp(0.0, 20.0) as i32, rest: n(1)? as f32, tired: n(2)? as f32, tick: 0 };
                    new.fire = n(3)? as i32;
                }
                "weather" => {
                    let on = [n(0)? != 0.0, n(1)? != 0.0];
                    let full = |b: bool| b as i32 as f32;
                    new.weather = Weather { raining: on[0], thundering: on[1], until: [n(2)? as i32, n(3)? as i32], rain: full(on[0]), thunder: full(on[0] && on[1]), flash: 0 };
                }
                "levels" => new.levels = Levels { level: n(0)?.clamp(0.0, 21863.0) as i32, part: n(1)?.clamp(0.0, 0.999) as f32 },
                "spawn" => new.spawn = [n(0)?, n(1)?, n(2)?],
                "slot" | "armor" | "in" | "other" => {
                    let i = n(0)? as usize;
                    let to = match kind {
                        "slot" => new.inventory.slots.get_mut(i),
                        "armor" => new.inventory.armor.get_mut(i),
                        "other" => Some(&mut new.inventory.off),
                        _ => last.and_then(|p| new.stores.get_mut(&p)).and_then(|s| s.items.get_mut(i)),
                    };
                    if let (Some(s), Some(item)) = (to, words.get(2).and_then(|w| items::by_name(blocks, w))) {
                        *s = Stack { worn: n(3).unwrap_or(0.0) as u16, more: words.get(4).map_or_else(Default::default, |w| crate::extra::parse(blocks, w)), ..Stack::new(item, n(1)?.clamp(1.0, 64.0) as u8) };
                    }
                }
                "hopper" => _ = new.hoppers.insert([n(0)? as i32, n(1)? as i32, n(2)? as i32]),
                "store" => {
                    let p = [n(0)? as i32, n(1)? as i32, n(2)? as i32];
                    let mut s = Store::new(n(3)? != 0.0, (n(4)? as usize).min(54));
                    (s.burn, s.burns, s.cook, s.cooks) = (n(5)? as i32, n(6)? as i32, n(7)? as i32, n(8)? as i32);
                    s.worth = n(9).unwrap_or(0.0).clamp(0.0, 1e4) as f32;
                    new.stores.insert(p, s);
                    last = Some(p);
                }
                "mob" => {
                    // Those far away stay asleep.
                    let far = (n(1)? - new.player.pos[0]).abs().max((n(3)? - new.player.pos[2]).abs()) > 150.0;
                    if far && words.len() > 9 {
                        // Its number stays its own.
                        let id = words.iter().find_map(|w| w.strip_prefix("+id=")?.parse().ok());
                        new.next_id = new.next_id.max(id.unwrap_or(0));
                        new.asleep.entry((n(1)?.floor() as i32 >> 4, n(3)?.floor() as i32 >> 4)).or_default().push(words.join(" "));
                    } else {
                        new.take_mob(blocks, &words.join(" "));
                    }
                }
                "self" => {
                    (new.spare, new.home) = (n(0)?.clamp(0.0, 1000.0) as f32, [n(2)?, n(3)?, n(4)?]);
                    new.enchanting = words.get(1).and_then(|w| w.parse().ok()).unwrap_or(1);
                    new.ills = Effects::read(words.get(5).unwrap_or(&""));
                    homed = true;
                }
                "grave" => new.grave = Some([n(0)?, n(1)?, n(2)?]),
                "map" => _ = new.take_map(&words),
                "fitting" => _ = new.take_fitting(blocks, &words),
                "fixed" => _ = new.take_fixture(blocks, &words),
                "craft" => _ = new.take_craft(blocks, &words),
                "rod" => _ = new.rods.insert([n(0)? as i32, n(1)? as i32, n(2)? as i32]),
                "tick" => _ = new.course_line(n),
                "peopled" => {
                    let bits = |i: usize| words.get(i).and_then(|w| u64::from_str_radix(w, 16).ok()).unwrap_or(0);
                    new.peopled.insert((n(0)? as i32, n(1)? as i32), [bits(2), bits(3), bits(4), bits(5)]);
                }
                "hive" => _ = new.hives.insert([n(0)? as i32, n(1)? as i32, n(2)? as i32], Hive { bees: n(3)? as u8, honey: n(4)? as u8, wait: 200 }),
                "lived" => _ = new.lived.insert((n(0)? as i32, n(1)? as i32), n(2)? as u32),
                "wild" => {
                    (new.days, new.awake, new.luck) = (n(0)? as u32, n(1)? as i32, n(2)? as i32);
                    new.waits = std::array::from_fn(|i| n(3 + i).unwrap_or(1200.0) as i32);
                }
                "drop" => {
                    if let Some(item) = words.get(4).and_then(|w| items::by_name(blocks, w)) {
                        new.drop(Stack { worn: n(5).unwrap_or(0.0) as u16, more: words.get(6).map_or_else(Default::default, |w| crate::extra::parse(blocks, w)), ..Stack::new(item, n(3)?.clamp(1.0, 64.0) as u8) }, [n(0)?, n(1)?, n(2)?]);
                    }
                }
                _ => {}
            }
        }
        // An older game did not tell where the world begins.
        if !homed {
            new.home = self.home;
        }
        new.settle_riders();
        new.book = std::mem::take(&mut self.book);
        new.rules = self.rules.take();
        *self = new;
        Some(())
    }
}

/// The block that sounds under a step: what lies thinly on the ground, or the ground.
fn trodden(w: &dyn World, at: [f64; 3]) -> Option<u16> {
    let [x, y, z] = at.map(|v| v.floor() as i32);
    let low = (at[1] - 0.2).floor() as i32;
    let cover = |id: &u16| {
        let i = w.blocks().get(*id);
        i.kind == Kind::Carpet || matches!(i.block, "snow" | "powder_snow" | "leaf_litter" | "lily_pad" | "vine" | "glow_lichen" | "sculk_vein" | "wildflowers" | "pink_petals")
    };
    let above = w.block(x, if low < y { y } else { low + 1 }, z).filter(cover);
    above.or_else(|| w.block(x, low, z).filter(|&id| !w.blocks().get(id).boxes.is_empty()))
}

/// `&dyn World` where a sized one is asked for.
struct Dyn<'a>(&'a dyn World);
impl crate::player::Ground for Dyn<'_> {
    fn boxes(&self, x: i32, y: i32, z: i32, each: &mut dyn FnMut([f32; 6])) {
        self.0.boxes(x, y, z, each)
    }
    fn liquid(&self, x: i32, y: i32, z: i32) -> Option<crate::player::Liquid> {
        self.0.liquid(x, y, z)
    }
    fn climbs(&self, x: i32, y: i32, z: i32) -> bool {
        self.0.climbs(x, y, z)
    }
    fn feel(&self, x: i32, y: i32, z: i32) -> crate::player::Feel {
        self.0.feel(x, y, z)
    }
}

pub fn middle(p: [i32; 3]) -> [f64; 3] {
    p.map(|v| v as f64 + 0.5)
}
/// What a block withstands of a blast.
fn toughness(i: &crate::blocks::Info) -> f32 {
    // Water around a block shields it as well as it does itself.
    if i.fluid {
        return i.resists.unwrap_or(0.0).max(100.0);
    }
    if let Some(r) = i.resists {
        return r;
    }
    match i.hardness {
        h if h < 0.0 => 1e6,
        h if h >= 50.0 => 1200.0,
        _ => match i.material {
            Material::Stone => 6.0,
            Material::Wood => 2.5,
            Material::Dirt | Material::Sand | Material::Cloth => 0.6,
            Material::Plant | Material::Glass => 0.3,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::tests::Field;

    const STILL: Input = Input { walk: [0.0; 2], jump: false, sneak: false, sprint: false, hungry: false };
    /// On the grass at the origin, looking down at a block in front.
    fn sim(survival: bool) -> (Sim, Field) {
        let mut s = Sim::new([0.5, 64.0, 0.5], 0.0);
        (s.survival, s.wild) = (survival, false);
        s.player.pitch = 0.9;
        (s, Field::new())
    }
    fn run(s: &mut Sim, w: &mut Field, ticks: usize, act: Act) {
        for i in 0..ticks {
            s.tick(w, &STILL, &Act { attack_now: act.attack && i == 0, use_now: act.use_ && i == 0, ..act });
        }
    }
    const HIT: Act = Act { attack: true, use_: false, attack_now: false, use_now: false };
    const USE: Act = Act { attack: false, use_: true, attack_now: false, use_now: false };

    #[test]
    fn mining_takes_its_time_and_gives_the_block() {
        let (mut s, mut w) = sim(true);
        run(&mut s, &mut w, 3, Act::default());
        let at = s.hit.unwrap().at;
        // Grass by hand: 0.6 hardness, 18 ticks.
        run(&mut s, &mut w, 17, HIT);
        assert_eq!(w.block(at[0], at[1], at[2]), Some(w.blocks.grass));
        run(&mut s, &mut w, 2, HIT);
        assert_eq!(w.block(at[0], at[1], at[2]), Some(0));
        s.player.pos = [at[0] as f64 + 0.5, 64.0, at[2] as f64 + 0.5];
        run(&mut s, &mut w, 30, Act::default());
        assert_eq!(s.inventory.slots[0], Stack::new(w.id("dirt"), 1));
    }
    #[test]
    fn creative_breaks_at_once_and_places_without_end() {
        let (mut s, mut w) = sim(false);
        run(&mut s, &mut w, 3, Act::default());
        let at = s.hit.unwrap().at;
        run(&mut s, &mut w, 1, HIT);
        assert_eq!((w.block(at[0], at[1], at[2]), s.drops.len()), (Some(0), 0));
        s.inventory.pick(w.id("stone"));
        run(&mut s, &mut w, 1, USE);
        assert_eq!(w.set.values().filter(|&&b| b == w.id("stone")).count(), 1);
        assert_eq!(s.inventory.hand().count, 64);
        // Not into oneself.
        s.player.pitch = 1.55;
        run(&mut s, &mut w, 2, Act::default());
        run(&mut s, &mut w, 1, USE);
        assert_eq!(w.block(0, 64, 0), Some(0));
    }
    #[test]
    fn sand_falls_and_torches_break_without_ground() {
        let (mut s, mut w) = sim(true);
        for y in 70..73 {
            w.put([5, y, 5], "sand");
        }
        w.put([5, 73, 5], "torch");
        w.put([5, 69, 5], "stone");
        s.shatter(&mut w, [5, 69, 5], false);
        run(&mut s, &mut w, 60, Act::default());
        let sand = w.id("sand");
        assert!((64..67).all(|y| w.block(5, y, 5) == Some(sand)) && (67..75).all(|y| w.block(5, y, 5) == Some(0)));
        assert!(s.drops.iter().any(|d| d.stack.item == w.id("torch")));
    }
    #[test]
    fn water_runs_seven_blocks_and_dries_when_its_source_goes() {
        let (mut s, mut w) = sim(false);
        let source = w.id("water[level=0]");
        s.change(&mut w, [20, 64, 20], source);
        run(&mut s, &mut w, 200, Act::default());
        let wet = |w: &Field, x: i32| w.info(20 + x, 64, 20).unwrap().amount;
        assert_eq!((0..9).map(|x| wet(&w, x)).collect::<Vec<_>>(), [8, 7, 6, 5, 4, 3, 2, 1, 0]);
        s.change(&mut w, [20, 64, 20], 0);
        run(&mut s, &mut w, 400, Act::default());
        assert!((-8..9).all(|x| wet(&w, x) == 0));
    }
    #[test]
    fn water_seeks_the_hole_and_two_sources_make_a_third() {
        let (mut s, mut w) = sim(false);
        s.change(&mut w, [23, 63, 20], 0);
        let source = w.id("water[level=0]");
        s.change(&mut w, [20, 64, 20], source);
        run(&mut s, &mut w, 60, Act::default());
        assert!(w.info(23, 63, 20).unwrap().falling && w.info(18, 64, 20).unwrap().amount == 0);
        for (x, id) in [(40, source), (41, 0), (42, source)] {
            s.change(&mut w, [x, 63, 40], id);
        }
        run(&mut s, &mut w, 30, Act::default());
        assert_eq!(w.block(41, 63, 40), Some(source));
    }
    /// New land has many at once: none may wait for ever behind the others.
    #[test]
    fn a_hundred_springs_all_run() {
        let (mut s, mut w) = sim(false);
        let lava = w.id("lava[level=0]");
        let all: Vec<_> = (0..100).map(|i| [i % 10 * 12 - 60, 64, i / 10 * 12 - 60]).collect();
        for p in &all {
            w.set.insert(*p, lava);
        }
        s.runs.extend(&all);
        run(&mut s, &mut w, 200, Act::default());
        assert!(all.iter().all(|p| w.info(p[0] + 1, 64, p[2]).unwrap().lava));
    }
    #[test]
    fn a_vine_goes_with_what_it_hangs_on_and_so_do_those_below() {
        let (mut s, mut w) = sim(false);
        w.put([10, 70, 10], "stone");
        for y in 66..71 {
            w.put([10, y, 11], "vine[north=true]");
        }
        // The lowest have a block of their own.
        w.put([10, 66, 10], "stone");
        s.change(&mut w, [10, 70, 10], 0);
        run(&mut s, &mut w, 40, Act::default());
        assert_eq!((66..71).map(|y| w.block(10, y, 11) != Some(0)).collect::<Vec<_>>(), [true, false, false, false, false]);
    }
    #[test]
    fn a_sunken_chest_is_reached_and_leaves_its_water() {
        let (mut s, mut w) = sim(false);
        let hit = s.eye();
        let at = [hit[0].floor() as i32, 64, hit[2].floor() as i32 + 1];
        w.put(at, "chest[facing=north,waterlogged=true]");
        run(&mut s, &mut w, 1, Act::default());
        assert_eq!(s.hit.map(|h| h.at), Some(at));
        s.shatter(&mut w, at, true);
        assert_eq!(w.block(at[0], at[1], at[2]), Some(w.blocks.water[8]));
    }
    #[test]
    fn falls_and_zombies_hurt_only_in_survival() {
        for survival in [true, false] {
            let (mut s, mut w) = sim(survival);
            s.player.pos[1] = 72.0;
            // Not so well fed that it heals meanwhile.
            s.needs.food = 17;
            run(&mut s, &mut w, 40, Act::default());
            assert_eq!(s.health, if survival { 15.0 } else { 20.0 });
            (s.time, w.sky) = (18000, 0);
            s.birth(Species::Zombie, [4.5, 64.0, 0.5], false);
            run(&mut s, &mut w, 600, Act::default());
            assert_eq!(s.dead(), survival);
        }
    }
    #[test]
    fn a_blast_throws_lit_tnt_that_stands_beside_it() {
        let (mut s, mut w) = sim(true);
        s.player.pos = [0.5, 64.0, -20.0];
        for x in [2, 3] {
            w.put([x, 64, 8], "tnt");
        }
        s.prime(&mut w, [2, 64, 8], 2);
        s.prime(&mut w, [3, 64, 8], 60);
        run(&mut s, &mut w, 20, Act::default());
        // One is gone; the other flew off to its own side, and burns on.
        assert_eq!(s.falling.iter().filter(|f| f.fuse.is_some()).count(), 1);
        let left = s.falling.iter().find(|f| f.fuse.is_some()).unwrap();
        assert!(left.at[0] > 5.0, "{:?}", left.at);
    }
    #[test]
    fn a_creeper_leaves_a_crater_but_bedrock_stands() {
        let (mut s, mut w) = sim(true);
        w.put([4, 63, 3], "bedrock");
        s.explode(&mut w, [3.5, 64.0, 3.5], 3.0);
        run(&mut s, &mut w, 40, Act::default());
        let gone = w.set.values().filter(|&&b| b == 0).count();
        assert!((20..200).contains(&gone), "{gone} blocks");
        assert_eq!(w.block(4, 63, 3), Some(w.id("bedrock")));
        assert!(s.health < 20.0);
    }
    #[test]
    fn animals_come_by_day_and_monsters_by_night() {
        let (mut s, mut w) = sim(true);
        s.wild = true;
        s.player.pos = [0.5, 64.0, 0.5];
        run(&mut s, &mut w, 160, Act::default());
        assert!(s.mobs.len() > 5 && s.mobs.iter().all(|m| !m.hostile()), "{}", s.mobs.len());
        s.health = 1e9;
        s.time = 17000;
        run(&mut s, &mut w, 1500, Act::default());
        let hostile = s.mobs.iter().filter(|m| m.hostile()).count();
        // `MobCategory.MONSTER`: seventy, and the group that fills it up.
        assert!((60..=74).contains(&hostile), "{hostile}");
    }
    #[test]
    fn a_saved_game_comes_back() {
        let (mut s, w) = sim(true);
        s.outfit(&w.blocks);
        s.inventory.held = 7;
        s.time = 12345;
        s.birth(Species::Sheep, [4.25, 64.0, -9.5], true);
        s.mobs[0].set(mobs::flag::SHORN, true);
        s.mobs[0].color = 12;
        s.birth(Species::Enderman, [3.0, 64.0, 3.0], false);
        s.mobs[1].carries = w.id("sand");
        s.birth(Species::Slime, [900.0, 64.0, 3.0], false);
        mobs::grow(&mut s.mobs[2], 2);
        s.drop(Stack::new(w.id("sand"), 5), [1.0, 65.0, 2.0]);
        let text = s.save(&w.blocks);
        let mut t = Sim::new([0.0; 3], 0.0);
        t.load(&w.blocks, &text).unwrap();
        assert_eq!((t.time, t.survival, &t.inventory, t.player.pos), (12345, true, &s.inventory, s.player.pos));
        let m = &t.mobs[0];
        assert_eq!((m.species, m.at, m.is(mobs::flag::SHORN), m.color, m.baby()), (Species::Sheep, [4.25, 64.0, -9.5], true, 12, true));
        assert_eq!((t.mobs.len(), t.mobs[1].carries), (2, w.id("sand")));
        // The one far away sleeps until somebody comes, and is saved again.
        assert_eq!(t.save(&w.blocks).lines().filter(|l| l.starts_with("mob ")).count(), 3);
        t.take_mob(&w.blocks, "slime 1 64 1 0 4 0 0 0 0 0 2 4 0.4 0 0 0 0 - -").unwrap();
        assert_eq!((t.mobs[2].size, t.mobs[2].health), (2, 4.0));
        // As 0.6 wrote them: wool had numbers of its own.
        t.take_mob(&w.blocks, "sheep 1 64 1 0 8 0 3 1").unwrap();
        t.take_mob(&w.blocks, "puffer 1 64 1 0 20 0 0 0").unwrap();
        assert_eq!((t.mobs[3].color, t.mobs[3].is(mobs::flag::SHORN), t.mobs[4].species), (12, true, Species::Creeper));
        assert_eq!(t.drops[0].stack, Stack::new(w.id("sand"), 5));
        // One cut short is refused and changes nothing.
        assert!(t.load(&w.blocks, &text[..text.len() - 9]).is_none() && t.time == 12345);
    }
    /// Looks at the middle of a block from two blocks away, at eye height.
    fn face(s: &mut Sim, at: [i32; 3]) {
        s.player.pos = [at[0] as f64 + 0.5, at[1] as f64 - 1.0, at[2] as f64 - 1.6];
        s.player.last = s.player.pos;
        s.player.flying = true;
        (s.player.yaw, s.player.pitch) = (0.0, 0.05);
    }
    fn hold(s: &mut Sim, w: &Field, name: &str, count: u8) {
        s.inventory.slots[s.inventory.held] = Stack::new(items::by_name(&w.blocks, name).unwrap(), count);
    }
    #[test]
    fn a_door_opens_whole_and_breaks_whole() {
        let (mut s, mut w) = sim(false);
        let door = |half: &str, open: &str| format!("oak_door[facing=south,half={half},hinge=left,open={open}]");
        w.put([0, 65, 4], &door("lower", "false"));
        w.put([0, 66, 4], &door("upper", "false"));
        w.put([0, 64, 4], "stone");
        face(&mut s, [0, 65, 4]);
        run(&mut s, &mut w, 2, Act::default());
        // Held down, it opens once.
        run(&mut s, &mut w, 12, USE);
        assert_eq!((w.block(0, 65, 4), w.block(0, 66, 4)), (Some(w.id(&door("lower", "true"))), Some(w.id(&door("upper", "true")))));
        s.shatter(&mut w, [0, 66, 4], false);
        run(&mut s, &mut w, 5, Act::default());
        assert_eq!(w.block(0, 65, 4), Some(0));
    }
    #[test]
    fn a_chest_keeps_its_things_and_spills_them_when_broken() {
        use crate::window::{Press, Slot};
        let (mut s, mut w) = sim(true);
        w.put([0, 65, 4], "chest[facing=north]");
        face(&mut s, [0, 65, 4]);
        hold(&mut s, &w, "stone", 9);
        run(&mut s, &mut w, 2, Act::default());
        run(&mut s, &mut w, 1, USE);
        let mut open = s.window.take().unwrap();
        open.press(Slot::Bag(0), Press::Quick, &mut s.inventory, &mut s.stores, &s.book, &w.blocks);
        assert!(s.inventory.hand().empty());
        let text = s.save(&w.blocks);
        let mut t = Sim::new([0.0; 3], 0.0);
        t.load(&w.blocks, &text).unwrap();
        assert_eq!(t.stores, s.stores);
        s.shatter(&mut w, [0, 65, 4], false);
        assert_eq!((s.drops[0].stack, s.stores.len()), (Stack::new(w.id("stone"), 9), 0));
    }
    #[test]
    fn torches_are_put_on_walls() {
        let (mut s, mut w) = sim(true);
        w.put([0, 65, 4], "stone");
        face(&mut s, [0, 65, 4]);
        hold(&mut s, &w, "torch", 2);
        run(&mut s, &mut w, 2, Act::default());
        run(&mut s, &mut w, 1, USE);
        assert_eq!((w.block(0, 65, 3), s.inventory.hand().count), (Some(w.id("wall_torch[facing=north]")), 1));
        s.shatter(&mut w, [0, 65, 4], false);
        run(&mut s, &mut w, 5, Act::default());
        assert_eq!(w.block(0, 65, 3), Some(0));
    }
    #[test]
    fn running_makes_hungry_and_food_helps() {
        let (mut s, mut w) = sim(true);
        s.health = 10.0;
        for _ in 0..600 {
            s.tick(&mut w, &Input { walk: [0.0, 1.0], sprint: true, ..STILL }, &Act::default());
        }
        let hungry = s.needs.food;
        assert!(hungry < 20 && s.health > 10.0, "{hungry}");
        s.needs.food = 10;
        hold(&mut s, &w, "apple", 3);
        run(&mut s, &mut w, 34, USE);
        assert_eq!((s.needs.food, s.inventory.hand().count), (14, 2));
        // Starving takes all but the last of it.
        (s.needs, s.health) = (Needs { food: 0, rest: 0.0, tired: 0.0, tick: 0 }, 3.0);
        run(&mut s, &mut w, 600, Act::default());
        assert_eq!(s.health, 1.0);
    }
    #[test]
    fn lava_and_water_make_stone() {
        let (mut s, mut w) = sim(false);
        for x in 20..=24 {
            s.change(&mut w, [x, 63, 20], 0);
        }
        let (lava, water) = (w.id("lava[level=0]"), w.id("water[level=0]"));
        s.change(&mut w, [20, 63, 20], lava);
        run(&mut s, &mut w, 200, Act::default());
        // Two less with every step.
        assert_eq!((21..=24).map(|x| w.info(x, 63, 20).unwrap().amount).collect::<Vec<_>>(), [6, 4, 2, 0]);
        s.change(&mut w, [24, 63, 20], water);
        run(&mut s, &mut w, 100, Act::default());
        assert_eq!(w.block(23, 63, 20), Some(w.id("cobblestone")));
        s.change(&mut w, [20, 64, 20], water);
        run(&mut s, &mut w, 100, Act::default());
        assert_eq!(w.block(20, 63, 20), Some(w.id("obsidian")));
    }
    #[test]
    fn wheat_ripens_on_a_wet_field_and_saplings_become_trees() {
        let (mut s, mut w) = sim(true);
        s.player.pos = [30.5, 64.0, 30.5];
        for z in 0..6 {
            w.put([2, 63, z], "water[level=0]");
            w.put([3, 63, z], "farmland[moisture=0]");
            w.put([3, 64, z], "wheat[age=0]");
        }
        w.put([12, 64, 12], "oak_sapling");
        // As random ticks would, only sooner.
        for _ in 0..400 {
            for p in (0..6).flat_map(|z| [[3, 63, z], [3, 64, z]]).chain([[12, 64, 12]]) {
                if let Some(id) = w.block(p[0], p[1], p[2]).filter(|&id| w.blocks.get(id).lives) {
                    s.live_on(&mut w, p, id);
                }
            }
        }
        run(&mut s, &mut w, 20, Act::default());
        assert!((0..6).all(|z| w.block(3, 64, z) == Some(w.id("wheat[age=7]"))), "{:?}", w.info(3, 64, 0));
        let (log, leaf) = (w.id("oak_log[axis=y]"), w.id("oak_leaves"));
        assert!((64..68).all(|y| w.block(12, y, 12) == Some(log)) && w.set.values().filter(|&&b| b == leaf).count() > 30);
        // Felled, its leaves go too.
        for y in 64..72 {
            if w.block(12, y, 12) == Some(log) {
                s.shatter(&mut w, [12, y, 12], true);
            }
        }
        run(&mut s, &mut w, 6000, Act::default());
        assert_eq!(w.set.values().filter(|&&b| b == leaf).count(), 0);
    }
    #[test]
    fn lit_tnt_goes_off_after_four_seconds() {
        let (mut s, mut w) = sim(false);
        w.put([20, 64, 20], "tnt");
        s.prime(&mut w, [20, 64, 20], 80);
        run(&mut s, &mut w, 78, Act::default());
        assert!(w.block(20, 63, 20) == Some(w.blocks.grass) && s.falling.len() == 1);
        run(&mut s, &mut w, 30, Act::default());
        assert!(w.block(20, 63, 20) == Some(0) && s.falling.is_empty());
    }
    #[test]
    fn a_dying_mob_does_not_walk_on() {
        let (mut s, mut w) = sim(true);
        s.time = 6000;
        s.birth(Species::Cow, [6.5, 64.0, 6.5], false);
        // Fleeing at a run.
        while s.mobs[0].shown(1.0).limb_speed < 0.5 {
            s.mobs[0].damage(0.0, None, Some(mobs::Who::Player), &mut Vec::new());
            run(&mut s, &mut w, 1, Act::default());
        }
        s.mobs[0].health = 0.0;
        run(&mut s, &mut w, 1, Act::default());
        let at = s.mobs[0].shown(1.0);
        run(&mut s, &mut w, 15, Act::default());
        let now = s.mobs[0].shown(1.0);
        assert_eq!((now.limb, now.limb_speed), (at.limb, 0.0));
        assert!((now.at[0] - at.at[0]).abs() + (now.at[2] - at.at[2]).abs() < 0.6);
    }
}
