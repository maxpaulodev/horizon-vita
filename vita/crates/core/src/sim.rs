//! The game's rules, a twentieth of a second at a time: the player and what it does to blocks and mobs, mobs, items on
//! the ground, water, falling sand, explosions, day and night, and what is written to the memory card.
use crate::DIRS;
use crate::blocks::{Blocks, Hit, Kind, Land, Material, World, aim, clear, enter};
pub use needs::{Cause, Needs};
use crate::clock;
use crate::items::{self, Inventory, Stack, Thing};
use crate::math::{self, Vec3};
use crate::mobs::goals::Cx;
use crate::mobs::{self, Event, Mob, Prey, Seen, Species, distance2, path};
use crate::player::{Input, Player, WIDTH, sweep};
use crate::random::Random;
use crate::place;
use crate::recipes::Recipes;
use crate::recordings::Deed;
use crate::sound::{Cry, Heard, Sound};
use crate::window::{Store, Window};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

mod fluids;
mod grow;
mod hands;
mod hum;
mod needs;
mod weather;
mod worth;
pub use weather::{Falls, Weather, falls};
pub use worth::{Levels, Orb};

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
/// An item on the ground.
#[derive(Clone, Copy, Debug)]
pub struct Drop {
    pub stack: Stack,
    pub at: [f64; 3],
    pub last: [f64; 3],
    pub velocity: Vec3,
    pub age: i32,
}
/// Sand on its way down.
#[derive(Clone, Copy, Debug)]
pub struct Falling {
    pub id: u16,
    pub at: [f64; 3],
    pub last: [f64; 3],
    pub speed: f32,
    /// Lit TNT: ticks until it goes off.
    pub fuse: Option<i32>,
}
#[derive(Clone, Copy, Debug)]
pub struct Arrow {
    pub at: [f64; 3],
    pub last: [f64; 3],
    pub velocity: Vec3,
    pub age: i32,
    pub stuck: bool,
    /// Shot by the player, and with the bow fully drawn.
    pub own: bool,
    pub full: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Speck {
    /// A crumb of a block: its state, and where on its texture.
    Crumb(u16, [u8; 2]),
    Smoke,
    Flame,
    Heart,
    /// A telling blow, and bone meal at work.
    Spark,
    Growth,
    Splash,
}
#[derive(Clone, Copy, Debug)]
pub struct Particle {
    pub kind: Speck,
    pub at: [f64; 3],
    pub last: [f64; 3],
    pub velocity: Vec3,
    pub age: i32,
    pub life: i32,
    pub size: f32,
}

pub const HEALTH: f32 = 20.0;
pub const AIR: i32 = 300;
const REACH: f64 = 4.5;
const PARTICLES: usize = 220;
const HOSTILE_CAP: usize = 14;
const ANIMAL_CAP: usize = 16;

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
    pub air: i32,
    pub calm: i32,
    pub needs: Needs,
    /// Ticks the player burns on.
    pub fire: i32,
    pub inventory: Inventory,
    pub mobs: Vec<Mob>,
    pub drops: Vec<Drop>,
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
    pub mining: Option<Mining>,
    /// The block pointed at, and the mob if one is nearer.
    pub hit: Option<Hit>,
    pub target: Option<u32>,
    pub swing: i32,
    pub eating: i32,
    /// Ticks the bow has been drawn.
    pub drawing: i32,
    /// Goes from 20 to 0 after a night slept through.
    pub slept: i32,
    /// Something to tell the player.
    pub notice: Option<&'static str>,
    /// The chests and furnaces that hold something, by where they are.
    pub stores: BTreeMap<[i32; 3], Store>,
    pub window: Option<Window>,
    pub book: Recipes,
    pub sounds: Vec<Heard>,
    pub random: Random,
    /// Chance for what is only heard, and how eerie it has become.
    hums: Random,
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
    /// What an explosion still takes, and whether all of it is left lying.
    blast: VecDeque<([i32; 3], bool)>,
    /// A tree on its way up.
    rising: VecDeque<([i32; 3], u16)>,
    /// Leaves whose tree may be gone.
    bare: BTreeSet<[i32; 3]>,
    walked: f32,
    settling: i32,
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
            air: AIR,
            calm: 0,
            needs: Needs::default(),
            fire: 0,
            inventory: Inventory::default(),
            mobs: Vec::new(),
            drops: Vec::new(),
            orbs: Vec::new(),
            levels: Levels::default(),
            weather: Weather::default(),
            dripped: 0,
            picked: 0,
            falling: Vec::new(),
            arrows: Vec::new(),
            particles: Vec::new(),
            mining: None,
            hit: None,
            target: None,
            swing: 0,
            eating: 0,
            drawing: 0,
            slept: 0,
            notice: None,
            stores: BTreeMap::new(),
            window: None,
            book: Recipes::default(),
            sounds: Vec::new(),
            random: Random::new(20261226),
            hums: Random::new(26),
            mood: 0.0,
            wait: 0,
            rested: 100,
            was_held: (0, 0),
            taken: false,
            sneaking: false,
            sprinting: false,
            next_id: 1,
            later: BTreeSet::new(),
            blast: VecDeque::new(),
            rising: VecDeque::new(),
            bare: BTreeSet::new(),
            walked: 0.0,
            settling: 60,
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
        new.stores = std::mem::take(&mut self.stores);
        (new.survival, new.wild, new.clock_runs) = (true, self.wild, self.clock_runs);
        new.random = self.random.clone();
        *self = new;
    }
    pub fn respawn(&mut self) {
        self.player = Player::new(self.spawn, self.player.yaw);
        (self.health, self.hurt, self.air, self.calm) = (HEALTH, 0, AIR, 0);
        (self.needs, self.fire, self.eating, self.drawing) = (Needs::default(), 0, 0, 0);
        self.mobs.iter_mut().for_each(|m| m.hunting = false);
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
        if self.sounds.len() < 32 {
            self.sounds.push(Heard { sound, at, volume, pitch });
        }
    }

    pub fn tick(&mut self, land: &mut dyn Land, input: &Input, act: &Act) {
        self.ticks = self.ticks.wrapping_add(1);
        if self.clock_runs {
            self.time = (self.time + 1) % clock::DAY;
        }
        self.hurt = (self.hurt - 1).max(0);
        self.swing = (self.swing - 1).max(0);
        self.wait = (self.wait - 1).max(0);
        self.slept = (self.slept - 1).max(0);
        self.calm += 1;
        self.sneaking = input.sneak;
        let under = self.player.under;
        if !self.dead() {
            self.walk(land, input);
            self.point(land.world());
            self.hands(land, act);
        }
        self.blocks(land);
        self.live(land);
        self.things(land);
        self.weather(land);
        self.nature(land.world());
        self.hum(land.world(), under);
        self.grow(land);
        self.cook(land);
    }

    fn walk(&mut self, land: &mut dyn Land, input: &Input) {
        let was_wet = self.player.wet;
        let input = &Input { hungry: self.survival && self.needs.food <= 6, ..*input };
        self.player.tick(input, &Dyn(land.world()));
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
        let near = self.mobs.iter().filter(|m| m.alive()).filter_map(|m| enter(eye, dir, m.bounds(0.1)).map(|e| (e.0, m.id)));
        self.target = near.filter(|n| n.0 <= far).min_by(|a, b| a.0.total_cmp(&b.0)).map(|n| n.1);
        if self.target.is_some() {
            self.hit = None;
        }
    }

    /// Breaks a block, with its crumbs and its sound, and its loot if `loot`.
    pub fn shatter(&mut self, land: &mut dyn Land, p: [i32; 3], loot: bool) {
        let Some(id) = land.block(p[0], p[1], p[2]).filter(|&b| b != 0) else { return };
        let info = land.blocks().get(id);
        if info.fluid || (info.hardness < 0.0 && self.survival) {
            return;
        }
        let log = info.block.ends_with("_log") || info.block.ends_with("_wood");
        let at = middle(p);
        self.crumbs(land.blocks(), id, at, 14, 0.12);
        self.sound(Sound::Block(Deed::Break, id), at);
        self.change(land, p, 0);
        if log {
            self.bare_around(land.world(), p);
        }
        if loot {
            if let Some((least, most)) = worth::of_block(&land.blocks().get(id).block) {
                let points = least + self.random.int(most - least + 1);
                self.reward(points, at);
            }
            self.spoils(land.blocks(), id, at);
        }
    }
    /// What a broken block leaves.
    fn spoils(&mut self, blocks: &Blocks, id: u16, at: [f64; 3]) {
        let shears = self.inventory.hand().name() == "shears";
        match blocks.loot(id, shears, &mut self.random) {
            Some(list) => {
                for (name, count) in list {
                    if let Some(item) = items::by_name(blocks, &name) {
                        self.drop(Stack::new(item, count), at);
                    }
                }
            }
            None if blocks.get(id).loot != 0 => self.drop(Stack::new(blocks.get(id).loot, 1), at),
            None if blocks.get(id).block == "short_grass" && self.random.int(8) == 0 => {
                if let Some(seeds) = Thing::named("wheat_seeds") {
                    self.drop(Stack::new(seeds.id(), 1), at);
                }
            }
            _ => {}
        }
    }
    pub fn drop(&mut self, stack: Stack, at: [f64; 3]) {
        // Beside its like it joins that.
        let near = |d: &&mut Drop| d.stack.like(&stack) && d.stack.count + stack.count <= items::most(stack.item) && distance2(d.at, at) < 1.0;
        if let Some(d) = self.drops.iter_mut().find(near) {
            d.stack.count += stack.count;
            d.age = 0;
            return;
        }
        if self.drops.len() >= 96 {
            self.drops.remove(0);
        }
        let velocity = [self.random.triangle() * 0.1, 0.2, self.random.triangle() * 0.1];
        self.drops.push(Drop { stack, at, last: at, velocity, age: 0 });
    }

    fn crumbs(&mut self, blocks: &Blocks, id: u16, at: [f64; 3], count: usize, speed: f32) {
        let o = blocks.get(id).outline;
        for _ in 0..count {
            let spread: [f32; 3] = std::array::from_fn(|i| (self.random.float() - 0.5) * (o[i + 3] - o[i]) * if count > 4 { 0.9 } else { 0.2 });
            let velocity = [spread[0] * speed * 2.5, spread[1] * speed * 2.0 + speed, spread[2] * speed * 2.5];
            let uv = [(self.random.int(12) * 8) as u8, (self.random.int(12) * 8) as u8];
            let life = 10 + self.random.int(14);
            self.speck(Speck::Crumb(id, uv), std::array::from_fn(|i| at[i] + spread[i] as f64), velocity, life, 0.11);
        }
    }
    fn speck(&mut self, kind: Speck, at: [f64; 3], velocity: Vec3, life: i32, size: f32) {
        if self.particles.len() < PARTICLES {
            self.particles.push(Particle { kind, at, last: at, velocity, age: 0, life, size });
        }
    }

    /// Sets a block and has it and its neighbours looked at soon.
    fn change(&mut self, land: &mut dyn Land, p: [i32; 3], id: u16) {
        if self.still {
            return;
        }
        let old = land.block(p[0], p[1], p[2]).unwrap_or(0);
        if land.blocks().get(old).kind == Kind::Chest && land.blocks().get(old).block != land.blocks().get(id).block {
            self.unlock(land, p);
        }
        if land.set(p[0], p[1], p[2], id) {
            self.stir(p);
            // A chest or a furnace that is gone lets go of what it held; one that only lights up does not.
            if land.blocks().get(old).block != land.blocks().get(id).block && let Some(store) = self.stores.remove(&p) {
                store.items.into_iter().filter(|s| !s.empty()).for_each(|s| self.drop(s, middle(p)));
            }
        }
    }
    fn stir(&mut self, p: [i32; 3]) {
        self.later.insert((self.ticks + 2, p));
        for d in DIRS {
            self.later.insert((self.ticks + 2, [p[0] + d[0], p[1] + d[1], p[2] + d[2]]));
        }
    }

    pub fn birth(&mut self, species: Species, at: [f64; 3], baby: bool) -> u32 {
        let yaw = self.random.float() * 360.0;
        let seed = self.random.int(i32::MAX) as u64;
        let mut m = Mob::new(self.next_id, species, at, yaw, seed);
        self.next_id += 1;
        if baby {
            m.growth = -mobs::CHILDHOOD;
        }
        if species == Species::Sheep {
            // `SheepColorSpawnRules`: mostly white, some grey, black or brown, rarely pink.
            m.color = match self.random.int(1000) {
                0..50 => 1,
                50..100 => 2,
                100..130 => 3,
                130..133 => 4,
                _ => 0,
            };
        }
        self.mobs.push(m);
        self.next_id - 1
    }

    /// Water, sand, and what has lost its footing.
    fn blocks(&mut self, land: &mut dyn Land) {
        for _ in 0..16 {
            let Some((p, all)) = self.blast.pop_front() else { break };
            let chance = all || self.random.int(3) == 0;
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
            if chance && self.survival {
                self.spoils(land.blocks(), id, middle(p));
            }
        }
        // A few blocks a tick: light has to follow each.
        for _ in 0..10 {
            let Some((p, id)) = self.rising.pop_front() else { break };
            if land.info(p[0], p[1], p[2]).is_some_and(|i| !i.fluid && (i.gives_way || i.boxes.is_empty() || i.kind == Kind::Leaves && land.blocks().get(id).kind != Kind::Leaves)) {
                self.change(land, p, id);
            }
        }
        for _ in 0..48 {
            let Some(&first) = self.later.first().filter(|l| l.0 <= self.ticks) else { break };
            self.later.remove(&first);
            let p = first.1;
            let Some(id) = land.block(p[0], p[1], p[2]).filter(|&b| b != 0) else { continue };
            let info = land.blocks().get(id);
            let below = land.info(p[0], p[1] - 1, p[2]);
            if info.fluid {
                self.flow(land, p, id);
            } else if info.drops_down && below.is_some_and(|b| b.gives_way || b.boxes.is_empty()) && p[1] > land.heights().0 {
                self.change(land, p, 0);
                let at = [p[0] as f64 + 0.5, p[1] as f64, p[2] as f64 + 0.5];
                self.falling.push(Falling { id, at, last: at, speed: 0.0, fuse: None });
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
        let mut booms = Vec::new();
        let mut all = std::mem::take(&mut self.falling);
        all.retain_mut(|f| {
            f.last = f.at;
            f.speed = (f.speed - 0.04) * 0.98;
            let got = sweep(f.at, [0.0, f.speed, 0.0], [0.98, 0.98], land.world())[1];
            f.at[1] += got as f64;
            if let Some(fuse) = &mut f.fuse {
                *fuse -= 1;
                if got != f.speed {
                    f.speed = 0.0;
                }
                if *fuse <= 0 {
                    booms.push([f.at[0], f.at[1] + 0.06, f.at[2]]);
                }
                return *fuse > 0;
            }
            if got == f.speed && f.at[1] > land.heights().0 as f64 - 8.0 {
                return true;
            }
            let p = [f.at[0].floor() as i32, (f.at[1] + 0.01).floor() as i32, f.at[2].floor() as i32];
            if land.info(p[0], p[1], p[2]).is_some_and(|i| i.gives_way || (i.boxes.is_empty() && !i.fluid)) {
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

    /// Mobs' turns, and what comes of them.
    fn live(&mut self, land: &mut dyn Land) {
        let held = self.inventory.hand();
        let prey = Prey { at: self.player.pos, eye: self.eye(), alive: !self.dead(), hunted: self.survival, holds: (!held.empty()).then(|| Thing::of(held.item)).flatten() };
        let dark = clock::darkness(self.time as f32, self.weather.light());
        let rain = self.weather.rain > 0.2;
        let mut mobs = std::mem::take(&mut self.mobs);
        let mut events = Vec::new();
        let there = |m: &Mob| land.block(m.at[0].floor() as i32, m.at[1].floor().max(land.heights().0 as f64) as i32, m.at[2].floor() as i32).is_some();
        // Those on land that is not loaded wait for it.
        let seen: Vec<Seen> = mobs.iter().filter(|m| m.alive() && there(m)).map(Mob::seen).collect();
        let count = mobs.len().max(1);
        let first = self.ticks as usize % count;
        let mut paths = 2;
        for i in 0..mobs.len() {
            // Another one is first each tick, so that all get their turn at looking for a way.
            let m = &mut mobs[(first + i) % count];
            if !there(m) {
                continue;
            }
            let mut cx = Cx { w: land.world(), player: &prey, others: &seen, dark, rain, paths, events: &mut events };
            m.tick(&mut cx);
            paths = cx.paths;
            // Monsters do not stay where nobody is.
            let far = distance2(m.at, prey.at);
            if m.kind().hostile {
                m.idle = if far > 32.0 * 32.0 { m.idle + 1 } else { 0 };
                if far > 96.0 * 96.0 || m.idle > 600 && self.random.int(800) == 0 {
                    (m.health, m.dying) = (0.0, 100);
                }
            }
            if m.fire > 0 && self.random.int(3) == 0 {
                let at = [m.at[0] + self.random.triangle() as f64 * 0.4, m.at[1] + self.random.double() * m.height() as f64, m.at[2] + self.random.triangle() as f64 * 0.4];
                self.speck(Speck::Flame, at, [0.0, 0.05, 0.0], 12, 0.3);
            }
        }
        for m in mobs.iter().filter(|m| m.dying == 20 && !m.alive()) {
            for _ in 0..12 {
                let at = [m.at[0] + self.random.triangle() as f64 * 0.7, m.at[1] + self.random.double() * m.height() as f64, m.at[2] + self.random.triangle() as f64 * 0.7];
                self.speck(Speck::Smoke, at, [0.0, 0.02, 0.0], 16, 0.35);
            }
            if self.survival && !m.baby() && m.swell < mobs::FUSE {
                let at = [m.at[0], m.at[1] + 0.3, m.at[2]];
                if m.by_player {
                    // `Animal` and `Monster.getBaseExperienceReward`.
                    let points = if m.kind().hostile { 5 } else { 1 + self.random.int(3) };
                    self.reward(points, at);
                }
                for (name, count) in self.remains(m) {
                    if let Some(item) = items::by_name(land.blocks(), &name) {
                        self.drop(Stack::new(item, count), at);
                    }
                }
            }
        }
        mobs.retain(|m| m.alive() || m.dying < 20);
        mobs.append(&mut self.mobs);
        self.mobs = mobs;
        self.carry_out(land, events);
    }

    fn carry_out(&mut self, land: &mut dyn Land, events: Vec<Event>) {
        for e in events {
            match e {
                Event::Hurt { damage, from } => self.harm(damage, Cause::Blow(from)),
                Event::Shoot { from, velocity } => self.arrows.push(Arrow { at: from, last: from, velocity, age: 0, stuck: false, own: false, full: false }),
                Event::Explode { at, power } => self.explode(land, at, power),
                Event::Baby { species, at, color, partner } => {
                    let id = self.birth(species, at, true);
                    for m in &mut self.mobs {
                        if m.id == id {
                            m.color = color;
                        } else if m.id == partner {
                            m.rested();
                        }
                    }
                    let points = 1 + self.random.int(7);
                    self.reward(points, at);
                }
                Event::Graze { at } => {
                    let (grass, dirt) = (land.blocks().grass, land.blocks().dirt);
                    if land.block(at[0], at[1], at[2]) == Some(grass) {
                        self.crumbs(land.blocks(), grass, [at[0] as f64 + 0.5, at[1] as f64 + 1.0, at[2] as f64 + 0.5], 8, 0.08);
                        self.sound(Sound::Block(Deed::Break, grass), middle(at));
                        self.change(land, at, dirt);
                    }
                }
                Event::Sound { sound: Sound::Mob(Cry::Step, Species::Puffer), at, .. } => {
                    if let Some(id) = trodden(land.world(), at) {
                        self.sound(Sound::Block(Deed::Step, id), at);
                    }
                }
                Event::Sound { sound, at, high } => {
                    let pitch = high + self.random.triangle() * 0.2;
                    self.hear(sound, at, sound.volume(), pitch);
                }
            }
        }
    }

    /// `Explosion`: rays from the middle, each spent on the blocks it passes.
    pub fn explode(&mut self, land: &mut dyn Land, at: [f64; 3], power: f32) {
        let pitch = (1.0 + self.random.triangle() * 0.2) * 0.7;
        self.say("entity.generic.explode", at, 4.0, pitch);
        let from = [at[0], at[1] + 0.5, at[2]];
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
        self.blast.extend(broken.into_iter().map(|p| (p, power > 3.5)));
        for _ in 0..40 {
            let v: Vec3 = std::array::from_fn(|_| self.random.triangle() * 0.35);
            let p = std::array::from_fn(|i| from[i] + v[i] as f64 * 4.0);
            let life = 14 + self.random.int(16);
            self.speck(Speck::Smoke, p, v, life, 0.9);
        }
        let reach = power as f64 * 2.0;
        let blow = |to: [f64; 3], w: &dyn World| -> Option<f32> {
            let d = distance2(from, to).sqrt() / reach;
            (d < 1.0).then(|| ((1.0 - d) * if clear(w, from, to) { 1.0 } else { 0.25 }) as f32)
        };
        let hurt = |i: f32| ((i * i + i) / 2.0 * 7.0 * reach as f32 + 1.0).floor();
        if let Some(i) = blow([self.player.pos[0], self.player.pos[1] + 0.9, self.player.pos[2]], land.world()) {
            self.harm(hurt(i), Cause::Blow(at));
        }
        let mut events = Vec::new();
        for m in &mut self.mobs {
            let c = [m.at[0], m.at[1] + m.height() as f64 / 2.0, m.at[2]];
            if let Some(i) = blow(c, land.world()) {
                m.damage(hurt(i), Some(at), false, &mut events);
            }
        }
        self.carry_out(land, events);
    }

    /// Items, arrows and particles.
    fn things(&mut self, land: &mut dyn Land) {
        let w = land.world();
        let me = self.player.pos;
        let alive = !self.dead();
        let mut popped = 0;
        let inventory = &mut self.inventory;
        self.drops.retain_mut(|d| {
            d.age += 1;
            d.last = d.at;
            let wet = w.info(d.at[0].floor() as i32, d.at[1].floor() as i32, d.at[2].floor() as i32).is_some_and(|i| i.fluid);
            d.velocity[1] += if wet { 0.012 } else { -0.04 };
            let got = sweep(d.at, d.velocity, [0.25, 0.25], w);
            let landed = got[1] != d.velocity[1];
            (0..3).for_each(|i| d.at[i] += got[i] as f64);
            let slip = if landed { 0.6 * 0.98 } else { 0.98 };
            d.velocity = [got[0] * slip, if landed { 0.0 } else { got[1] * if wet { 0.8 } else { 0.98 } }, got[2] * slip];
            let reach: [f64; 3] = std::array::from_fn(|i| d.at[i] - me[i]);
            if alive && d.age > 10 && reach[0].abs() < 1.3 && reach[2].abs() < 1.3 && (-0.7..2.3).contains(&reach[1]) {
                let left = inventory.give(d.stack).count;
                popped += (left < d.stack.count) as i32;
                d.stack.count = left;
            }
            d.stack.count > 0 && d.age < 6000
        });
        if popped > 0 {
            let pitch = (self.random.triangle() * 0.7 + 1.0) * 2.0;
            self.say("entity.item.pickup", me, 0.2, pitch);
        }
        self.shots(land);
        let w = land.world();
        self.orbs(w);
        self.particles.retain_mut(|p| {
            p.age += 1;
            p.last = p.at;
            if let Speck::Crumb(..) = p.kind {
                p.velocity[1] -= 0.04;
                let next: [f64; 3] = std::array::from_fn(|i| p.at[i] + p.velocity[i] as f64);
                let b = next.map(|v| v.floor() as i32);
                if w.info(b[0], b[1], b[2]).is_some_and(|i| i.boxes.is_empty()) {
                    p.at = next;
                } else {
                    p.velocity = [p.velocity[0] * 0.5, 0.0, p.velocity[2] * 0.5];
                }
            } else {
                (0..3).for_each(|i| p.at[i] += p.velocity[i] as f64);
                p.velocity = p.velocity.map(|v| v * 0.92);
            }
            p.age < p.life
        });
    }

    /// `NaturalSpawner`: monsters in the dark, animals on bright grass, never within 24 blocks of the player.
    fn nature(&mut self, w: &dyn World) {
        if !self.wild {
            return;
        }
        let near = |m: &&Mob| distance2(m.at, self.player.pos) < 110.0 * 110.0;
        let (hostile, tame) = self.mobs.iter().filter(near).fold((0, 0), |a, m| if m.kind().hostile { (a.0 + 1, a.1) } else { (a.0, a.1 + 1) });
        // A new world is given its animals quickly; later they are rare.
        self.settling = (self.settling - 1).max(0);
        if tame < ANIMAL_CAP && self.mobs.len() < 60 && (self.settling > 0 || self.ticks % 400 == 0) {
            let s = Species::ALL[self.random.int(4) as usize];
            self.pack(w, s, 3 + self.random.clone().int(2));
        }
        if self.survival && hostile < HOSTILE_CAP && self.ticks % 4 == 0 {
            // Zombies, skeletons, spiders and puffers are equally common.
            let s = Species::ALL[4 + self.random.int(4) as usize];
            self.pack(w, s, 2);
        }
    }
    fn pack(&mut self, w: &dyn World, s: Species, count: i32) {
        let me = self.player.pos;
        let mut x = me[0].floor() as i32 + self.random.int(129) - 64;
        let mut z = me[2].floor() as i32 + self.random.int(129) - 64;
        let (lo, hi) = w.heights();
        let y = if s.kind().hostile {
            let top = (lo..hi.min(me[1] as i32 + 48)).rev().find(|&y| w.block(x, y, z) != Some(0)).unwrap_or(lo);
            lo + self.random.int((top + 2 - lo).max(1))
        } else {
            match (lo..hi).rev().find(|&y| w.block(x, y, z) != Some(0)) {
                Some(y) if w.block(x, y, z).is_some() => y + 1,
                _ => return,
            }
        };
        for _ in 0..count * 2 {
            let at = [x as f64 + 0.5, y as f64, z as f64 + 0.5];
            let (dx, dz) = (at[0] - me[0], at[2] - me[2]);
            let far = distance2(at, me);
            if far > 24.0 * 24.0 && dx.abs().max(dz.abs()) < 72.0 && self.fits(w, s, [x, y, z]) {
                let baby = !s.kind().hostile && self.random.int(20) == 0;
                self.birth(s, at, baby);
            }
            x += self.random.int(6) - self.random.int(6);
            z += self.random.int(6) - self.random.int(6);
        }
    }
    /// `SpawnPlacements.checkSpawnRules` and room for its box.
    fn fits(&mut self, w: &dyn World, s: Species, [x, y, z]: [i32; 3]) -> bool {
        if !matches!(path::kind(w, x, y, z), path::Kind::Walkable) || !w.info(x, y - 1, z).is_some_and(|i| i.solid()) {
            return false;
        }
        let k = s.kind();
        let r = (k.width / 2.0).ceil() as i32 - (k.width <= 1.0) as i32;
        let clear = (-r..=r).all(|a| (-r..=r).all(|b| (0..k.height.ceil() as i32).all(|c| w.info(x + a, y + c, z + b).is_some_and(|i| i.boxes.is_empty() && !i.fluid))));
        let (sky, block) = w.light(x, y, z);
        let now = sky.saturating_sub(clock::darkness(self.time as f32, self.weather.light())).max(block);
        clear && if k.hostile { block == 0 && (sky as i32) <= self.random.int(32) && (now as i32) <= self.random.int(8) } else { w.block(x, y - 1, z) == Some(w.blocks().grass) && now > 8 }
    }

    /// Everything but the blocks, a line each. The last line tells a whole file from one cut short.
    pub fn save(&self, blocks: &Blocks) -> String {
        let p = &self.player;
        let mut o = format!("horizon-vita 1\ntime {}\nrules {} {} {}\nplayer {} {} {} {} {} {} {} {}\nheld {}\n", self.time, self.survival as u8, self.wild as u8, self.clock_runs as u8, p.pos[0], p.pos[1], p.pos[2], p.yaw, p.pitch, p.flying as u8, self.health, self.air, self.inventory.held);
        o += &format!("needs {} {} {} {}\nspawn {} {} {}\nlevels {} {}\nweather {} {} {} {}\n", self.needs.food, self.needs.rest, self.needs.tired, self.fire, self.spawn[0], self.spawn[1], self.spawn[2], self.levels.level, self.levels.part, self.weather.raining as u8, self.weather.thundering as u8, self.weather.until[0], self.weather.until[1]);
        let line = |kind: &str, i: usize, s: &Stack| format!("{kind} {i} {} {} {}\n", s.count, items::name(blocks, s.item), s.worn);
        // What lies on an open crafting grid is saved with the rest.
        let laid = self.window.iter().flat_map(|w| w.grid.iter().chain([&w.carried])).filter(|s| !s.empty());
        for (i, s) in self.inventory.slots.iter().enumerate().filter(|s| !s.1.empty()) {
            o += &line("slot", i, s);
        }
        for (i, s) in self.inventory.armor.iter().enumerate().filter(|s| !s.1.empty()) {
            o += &line("armor", i, s);
        }
        for (p, s) in &self.stores {
            o += &format!("store {} {} {} {} {} {} {} {} {} {}\n", p[0], p[1], p[2], s.furnace as u8, s.items.len(), s.burn, s.burns, s.cook, s.cooks, s.worth);
            s.items.iter().enumerate().filter(|s| !s.1.empty()).for_each(|(i, s)| o += &line("in", i, s));
        }
        for s in laid {
            o += &format!("drop {} {} {} {} {} {}\n", p.pos[0], p.pos[1], p.pos[2], s.count, items::name(blocks, s.item), s.worn);
        }
        for m in self.mobs.iter().filter(|m| m.alive()) {
            o += &format!("mob {} {} {} {} {} {} {} {} {}\n", m.species.name(), m.at[0], m.at[1], m.at[2], m.yaw, m.health, m.growth, m.color, m.shorn as u8);
        }
        for d in &self.drops {
            o += &format!("drop {} {} {} {} {} {}\n", d.at[0], d.at[1], d.at[2], d.stack.count, items::name(blocks, d.stack.item), d.stack.worn);
        }
        for f in &self.falling {
            o += &format!("drop {} {} {} 1 {}\n", f.at[0], f.at[1], f.at[2], items::name(blocks, f.id));
        }
        o + "end\n"
    }
    /// Takes up a saved game. `None` for a file that is damaged; unknown lines are passed over.
    pub fn load(&mut self, blocks: &Blocks, text: &str) -> Option<()> {
        if !text.starts_with("horizon-vita ") || !text.ends_with("end\n") {
            return None;
        }
        let mut new = Self::new(self.spawn, self.player.yaw);
        new.settling = 0;
        let mut last = None;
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
                "slot" | "armor" | "in" => {
                    let i = n(0)? as usize;
                    let to = match kind {
                        "slot" => new.inventory.slots.get_mut(i),
                        "armor" => new.inventory.armor.get_mut(i),
                        _ => last.and_then(|p| new.stores.get_mut(&p)).and_then(|s| s.items.get_mut(i)),
                    };
                    if let (Some(s), Some(item)) = (to, words.get(2).and_then(|w| items::by_name(blocks, w))) {
                        *s = Stack { worn: n(3).unwrap_or(0.0) as u16, ..Stack::new(item, n(1)?.clamp(1.0, 64.0) as u8) };
                    }
                }
                "store" => {
                    let p = [n(0)? as i32, n(1)? as i32, n(2)? as i32];
                    let mut s = Store::new(n(3)? != 0.0, (n(4)? as usize).min(54));
                    (s.burn, s.burns, s.cook, s.cooks) = (n(5)? as i32, n(6)? as i32, n(7)? as i32, n(8)? as i32);
                    s.worth = n(9).unwrap_or(0.0).clamp(0.0, 1e4) as f32;
                    new.stores.insert(p, s);
                    last = Some(p);
                }
                "mob" => {
                    if let Some(s) = Species::by_name(words.first()?) {
                        new.birth(s, [n(1)?, n(2)?, n(3)?], false);
                        let m = new.mobs.last_mut()?;
                        (m.yaw, m.health) = (n(4)? as f32, n(5)? as f32);
                        (m.body_yaw, m.head_yaw) = (m.yaw, m.yaw);
                        (m.growth, m.color, m.shorn) = (n(6)? as i32, n(7)? as u8, n(8)? != 0.0);
                    }
                }
                "drop" => {
                    if let Some(item) = words.get(4).and_then(|w| items::by_name(blocks, w)) {
                        new.drop(Stack { worn: n(5).unwrap_or(0.0) as u16, ..Stack::new(item, n(3)?.clamp(1.0, 64.0) as u8) }, [n(0)?, n(1)?, n(2)?]);
                    }
                }
                _ => {}
            }
        }
        new.book = std::mem::take(&mut self.book);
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
        i.kind == Kind::Carpet || matches!(i.block.as_str(), "snow" | "powder_snow" | "leaf_litter" | "lily_pad" | "vine" | "glow_lichen" | "sculk_vein" | "wildflowers" | "pink_petals")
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
    if i.fluid {
        return 100.0;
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
        (s.survival, s.wild, s.settling) = (survival, false, 0);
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
    fn a_puffer_leaves_a_crater_but_bedrock_stands() {
        let (mut s, mut w) = sim(true);
        w.put([3, 63, 3], "bedrock");
        s.explode(&mut w, [3.5, 64.0, 3.5], 3.0);
        run(&mut s, &mut w, 40, Act::default());
        let gone = w.set.values().filter(|&&b| b == 0).count();
        assert!((20..200).contains(&gone), "{gone} blocks");
        assert_eq!(w.block(3, 63, 3), Some(w.id("bedrock")));
        assert!(s.health < 20.0);
    }
    #[test]
    fn animals_come_by_day_and_monsters_by_night() {
        let (mut s, mut w) = sim(true);
        (s.wild, s.settling) = (true, 60);
        s.player.pos = [0.5, 64.0, 0.5];
        run(&mut s, &mut w, 100, Act::default());
        assert!(s.mobs.len() > 5 && s.mobs.iter().all(|m| !m.kind().hostile), "{}", s.mobs.len());
        s.health = 1e9;
        s.time = 17000;
        run(&mut s, &mut w, 1500, Act::default());
        let hostile = s.mobs.iter().filter(|m| m.kind().hostile).count();
        assert!((1..=HOSTILE_CAP + 4).contains(&hostile), "{hostile}");
    }
    #[test]
    fn a_saved_game_comes_back() {
        let (mut s, w) = sim(true);
        s.outfit(&w.blocks);
        s.inventory.held = 7;
        s.time = 12345;
        s.birth(Species::Sheep, [4.25, 64.0, -9.5], true);
        (s.mobs[0].shorn, s.mobs[0].color) = (true, 3);
        s.drop(Stack::new(w.id("sand"), 5), [1.0, 65.0, 2.0]);
        let text = s.save(&w.blocks);
        let mut t = Sim::new([0.0; 3], 0.0);
        t.load(&w.blocks, &text).unwrap();
        assert_eq!((t.time, t.survival, &t.inventory, t.player.pos), (12345, true, &s.inventory, s.player.pos));
        let m = &t.mobs[0];
        assert_eq!((m.species, m.at, m.shorn, m.color, m.baby()), (Species::Sheep, [4.25, 64.0, -9.5], true, 3, true));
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
        s.mobs[0].hurt_at = 0;
        // Fleeing at a run.
        while s.mobs[0].shown(1.0).limb_speed < 0.5 {
            s.mobs[0].hurt_at = s.mobs[0].age;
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
