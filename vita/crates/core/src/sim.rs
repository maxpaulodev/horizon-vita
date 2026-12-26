//! The game's rules, a twentieth of a second at a time: the player and what it does to blocks and mobs, mobs, items on
//! the ground, water, falling sand, explosions, day and night, and what is written to the memory card.
use crate::DIRS;
use crate::blocks::{Blocks, Hit, Land, Material, World, aim, clear, enter};
use crate::clock;
use crate::items::{self, Inventory, Stack, Thing};
use crate::math::{self, Vec3};
use crate::mobs::goals::Cx;
use crate::mobs::{self, Event, Mob, Prey, Seen, Species, distance2, path};
use crate::player::{HEIGHT, Input, Player, WIDTH, sweep};
use crate::random::Random;
use crate::sound::Sound;
use std::collections::{BTreeSet, VecDeque};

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
}
#[derive(Clone, Copy, Debug)]
pub struct Arrow {
    pub at: [f64; 3],
    pub last: [f64; 3],
    pub velocity: Vec3,
    pub age: i32,
    pub stuck: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Speck {
    /// A crumb of a block: its state, and where on its texture.
    Crumb(u16, [u8; 2]),
    Smoke,
    Flame,
    Heart,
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
    pub inventory: Inventory,
    pub mobs: Vec<Mob>,
    pub drops: Vec<Drop>,
    pub falling: Vec<Falling>,
    pub arrows: Vec<Arrow>,
    pub particles: Vec<Particle>,
    pub mining: Option<Mining>,
    /// The block pointed at, and the mob if one is nearer.
    pub hit: Option<Hit>,
    pub target: Option<u32>,
    pub swing: i32,
    pub eating: i32,
    pub sounds: Vec<(Sound, [f64; 3])>,
    pub random: Random,
    wait: i32,
    next_id: u32,
    /// Blocks to look at again, by when.
    later: BTreeSet<(u32, [i32; 3])>,
    blast: VecDeque<[i32; 3]>,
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
            inventory: Inventory::default(),
            mobs: Vec::new(),
            drops: Vec::new(),
            falling: Vec::new(),
            arrows: Vec::new(),
            particles: Vec::new(),
            mining: None,
            hit: None,
            target: None,
            swing: 0,
            eating: 0,
            sounds: Vec::new(),
            random: Random::new(20261226),
            wait: 0,
            next_id: 1,
            later: BTreeSet::new(),
            blast: VecDeque::new(),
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
        for (i, t) in [Thing::Pickaxe, Thing::Sword, Thing::Axe, Thing::Shovel, Thing::Shears].into_iter().enumerate() {
            self.inventory.slots[7 + i] = Stack::new(t.id(), 1);
        }
        for (i, t) in [Thing::Apple, Thing::Wheat, Thing::Carrot, Thing::Seeds, Thing::Water].into_iter().enumerate() {
            self.inventory.slots[12 + i] = Stack::new(t.id(), t.most().min(16));
        }
    }
    pub fn respawn(&mut self) {
        let flying = false;
        self.player = Player { flying, ..Player::new(self.spawn, self.player.yaw) };
        (self.health, self.hurt, self.air, self.calm) = (HEALTH, 0, AIR, 0);
        self.mobs.iter_mut().for_each(|m| m.hunting = false);
    }
    fn sound(&mut self, s: Sound, at: [f64; 3]) {
        if self.sounds.len() < 24 {
            self.sounds.push((s, at));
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
        self.calm += 1;
        if !self.dead() {
            self.walk(land, input);
            self.point(land.world());
            self.hands(land, act);
        }
        self.blocks(land);
        self.live(land);
        self.things(land.world());
        self.nature(land.world());
    }

    fn walk(&mut self, land: &mut dyn Land, input: &Input) {
        let was_wet = self.player.wet;
        self.player.tick(input, &Dyn(land.world()));
        let p = &self.player;
        let at = p.pos;
        if p.wet && !was_wet && p.velocity[1] < -0.2 {
            self.sound(Sound::Splash, at);
        }
        if self.player.walked - self.walked > 1.7 {
            self.walked = self.player.walked;
            let under = at.map(|v| v.floor() as i32);
            if let Some(i) = land.info(under[0], (at[1] - 0.2).floor() as i32, under[2]).filter(|i| !i.boxes.is_empty()) {
                self.sounds.push((Sound::Step(i.material), at));
            }
        }
        if !self.survival {
            (self.health, self.air) = (HEALTH, AIR);
            return;
        }
        if let Some(fall) = self.player.landed
            && fall > 3.0
        {
            self.sound(Sound::Thud, at);
            self.harm((fall - 3.0).ceil(), None);
        }
        let eye = [at[0], at[1] + crate::player::EYE as f64, at[2]].map(|v| v.floor() as i32);
        if land.info(eye[0], eye[1], eye[2]).is_some_and(|i| i.fluid) {
            self.air -= 1;
            if self.air <= -20 {
                self.air = 0;
                self.harm(2.0, None);
            }
        } else {
            self.air = (self.air + 4).min(AIR);
        }
        // Without hunger, rest heals.
        if self.calm > 100 && self.calm % 60 == 0 {
            self.health = (self.health + 1.0).min(HEALTH);
        }
        if at[1] < land.heights().0 as f64 - 24.0 {
            self.harm(1000.0, None);
        }
    }

    pub fn harm(&mut self, damage: f32, from: Option<[f64; 3]>) {
        if !self.survival || self.dead() || self.hurt > 0 {
            return;
        }
        self.health = (self.health - damage).max(0.0);
        (self.hurt, self.calm) = (10, 0);
        if let Some(f) = from {
            let (x, z) = ((f[0] - self.player.pos[0]) as f32, (f[2] - self.player.pos[2]) as f32);
            let l = (x * x + z * z).sqrt().max(1e-3);
            let v = &mut self.player.velocity;
            *v = [v[0] / 2.0 - x / l * 0.4, 0.4, v[2] / 2.0 - z / l * 0.4];
        }
        let at = self.player.pos;
        self.sound(Sound::Hurt, at);
        if self.dead() {
            (self.mining, self.eating) = (None, 0);
        }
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

    fn hands(&mut self, land: &mut dyn Land, act: &Act) {
        let held = self.inventory.hand();
        let thing = (!held.empty()).then(|| Thing::of(held.item)).flatten();
        if act.attack_now {
            self.swing = 6;
        }
        if !act.attack {
            self.mining = None;
        } else if let Some(id) = self.target {
            if act.attack_now {
                let damage = thing.map_or(1.0, Thing::damage);
                let from = self.player.pos;
                let mut events = Vec::new();
                if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                    m.damage(damage, Some(from), true, &mut events);
                }
                self.carry_out(land, events);
            }
        } else if let Some(h) = self.hit {
            self.dig(land, h, thing);
        } else {
            self.mining = None;
        }
        self.eating = match thing {
            Some(t) if act.use_ && t.food() > 0.0 && self.survival && self.health < HEALTH && self.target.is_none() => self.eating + 1,
            _ => 0,
        };
        if self.eating > 0 {
            if self.eating % 6 == 4 {
                let at = self.eye();
                self.sound(Sound::Eat, at);
            }
            if self.eating >= 32 {
                self.eating = 0;
                self.health = (self.health + thing.map_or(0.0, Thing::food)).min(HEALTH);
                self.inventory.spend();
            }
        } else if act.use_now || act.use_ && self.wait == 0 {
            self.wait = 4;
            self.use_held(land, held, thing, act.use_now);
        }
    }

    fn dig(&mut self, land: &mut dyn Land, h: Hit, thing: Option<Thing>) {
        let [x, y, z] = h.at;
        let Some(id) = land.block(x, y, z) else { return };
        let info = land.blocks().get(id);
        let material = info.material;
        let at = middle(h.at);
        if !self.survival {
            // Creative breaks at once, then again every five ticks.
            if self.mining.is_none_or(|m| m.progress >= 5.0) {
                self.mining = Some(Mining { at: h.at, progress: 0.0 });
                self.swing = 6;
                self.shatter(land, h.at, false);
            }
            if let Some(m) = &mut self.mining {
                m.progress += 1.0;
            }
            return;
        }
        let part = items::mining(info, thing, self.player.on_ground, self.player.wet);
        let progress = self.mining.filter(|m| m.at == h.at).map_or(0.0, |m| m.progress) + part;
        self.mining = Some(Mining { at: h.at, progress });
        if self.swing == 0 {
            self.swing = 6;
        }
        if self.ticks % 4 == 0 {
            self.sound(Sound::Dig(material), at);
            self.crumbs(land.blocks(), id, h.point, 1, 0.05);
        }
        if progress >= 1.0 {
            self.mining = None;
            let right = !info.needs_tool || thing.is_some_and(|t| t.tool() == info.tool);
            self.shatter(land, h.at, right);
        }
    }

    /// Breaks a block, with its crumbs and its sound, and its loot if `loot`.
    pub fn shatter(&mut self, land: &mut dyn Land, p: [i32; 3], loot: bool) {
        let Some(id) = land.block(p[0], p[1], p[2]).filter(|&b| b != 0) else { return };
        let info = land.blocks().get(id);
        if info.fluid || (info.hardness < 0.0 && self.survival) {
            return;
        }
        let (material, gives, plant) = (info.material, info.loot, info.block == "short_grass");
        let at = middle(p);
        self.crumbs(land.blocks(), id, at, 14, 0.12);
        self.sound(Sound::Break(material), at);
        self.change(land, p, 0);
        if loot && gives != 0 {
            self.drop(Stack::new(gives, 1), at);
        } else if loot && plant && self.random.int(8) == 0 {
            let t = if self.random.int(3) == 0 { Thing::Wheat } else { Thing::Seeds };
            self.drop(Stack::new(t.id(), 1), at);
        }
    }
    pub fn drop(&mut self, stack: Stack, at: [f64; 3]) {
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
        if !self.still && land.set(p[0], p[1], p[2], id) {
            self.stir(p);
        }
    }
    fn stir(&mut self, p: [i32; 3]) {
        self.later.insert((self.ticks + 2, p));
        for d in DIRS {
            self.later.insert((self.ticks + 2, [p[0] + d[0], p[1] + d[1], p[2] + d[2]]));
        }
    }

    fn use_held(&mut self, land: &mut dyn Land, held: Stack, thing: Option<Thing>, fresh: bool) {
        if let Some(id) = self.target {
            if let (true, Some(t)) = (fresh, thing) {
                self.use_on(id, t, land);
            }
            return;
        }
        let Some(h) = self.hit.filter(|_| !held.empty()) else { return };
        let beside: [i32; 3] = std::array::from_fn(|i| h.at[i] + DIRS[h.face][i]);
        if let Some(t) = thing {
            let source = land.blocks().water[8];
            if t == Thing::Water && fresh && source != 0 {
                let old = land.info(beside[0], beside[1], beside[2]);
                if old.is_some_and(|i| i.boxes.is_empty() && !i.lava) {
                    self.pour(land, beside, source);
                    self.sound(Sound::Splash, middle(beside));
                    self.swing = 6;
                }
            }
            if let (Thing::Egg(s), true) = (t, fresh) {
                let baby = self.random.int(12) == 0 && !s.kind().hostile;
                self.birth(s, [beside[0] as f64 + 0.5, beside[1] as f64, beside[2] as f64 + 0.5], baby);
                self.swing = 6;
                if self.survival {
                    self.inventory.spend();
                }
            }
            return;
        }
        let b = land.blocks();
        let here = land.block(h.at[0], h.at[1], h.at[2]).unwrap_or(0);
        let (p, up) = if b.get(here).gives_way { (h.at, 0.0) } else { (beside, (h.point[1] - h.at[1] as f64) as f32) };
        let Some(old) = land.block(p[0], p[1], p[2]) else { return };
        let (lo, hi) = land.heights();
        if !b.get(old).gives_way || !(lo..hi).contains(&p[1]) {
            return;
        }
        let name = land.name(held.item);
        let id = b.placed(held.item, &name, h.face, up, self.player.yaw);
        let info = b.get(id);
        let under = land.info(p[0], p[1] - 1, p[2]);
        if info.rests && !under.is_some_and(|u| u.solid()) {
            return;
        }
        // Never into somebody.
        let touches = |lo: [f64; 3], hi: [f64; 3]| {
            info.boxes.iter().any(|c| (0..3).all(|i| p[i] as f64 + (c[i] as f64) < hi[i] - 1e-3 && p[i] as f64 + c[i + 3] as f64 > lo[i] + 1e-3))
        };
        let me = self.player.pos;
        let r = WIDTH as f64 / 2.0;
        if touches([me[0] - r, me[1], me[2] - r], [me[0] + r, me[1] + HEIGHT as f64, me[2] + r]) {
            return;
        }
        if self.mobs.iter().any(|m| {
            let b = m.bounds(0.0);
            touches([b[0], b[1], b[2]], [b[3], b[4], b[5]])
        }) {
            return;
        }
        let material = info.material;
        self.change(land, p, id);
        self.sound(Sound::Place(material), middle(p));
        self.swing = 6;
        if self.survival {
            self.inventory.spend();
        }
    }

    fn use_on(&mut self, id: u32, t: Thing, land: &dyn Land) {
        let survival = self.survival;
        let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) else { return };
        let (at, top) = (m.at, m.height() as f64);
        if t == Thing::Shears && m.species == Species::Sheep && !m.shorn && !m.baby() && m.alive() {
            m.shorn = true;
            let wool = ["white_wool", "light_gray_wool", "gray_wool", "brown_wool", "pink_wool"][m.color as usize % 5];
            let wool = land.blocks().item(wool).or_else(|| land.blocks().item("white_wool"));
            self.sound(Sound::Shear, at);
            if let Some(w) = wool {
                let n = 1 + self.random.int(3) as u8;
                self.drop(Stack::new(w, n), [at[0], at[1] + 1.0, at[2]]);
            }
        } else if m.feed(t) {
            if survival {
                self.inventory.spend();
            }
            self.sound(Sound::Eat, at);
            for _ in 0..7 {
                let p = [at[0] + self.random.triangle() as f64 * 0.6, at[1] + top * 0.6 + self.random.double() * 0.6, at[2] + self.random.triangle() as f64 * 0.6];
                self.speck(Speck::Heart, p, [0.0, 0.03, 0.0], 24, 0.28);
            }
        } else {
            return;
        }
        self.swing = 6;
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
            let Some(p) = self.blast.pop_front() else { break };
            let chance = self.random.int(3) == 0;
            let id = land.block(p[0], p[1], p[2]).unwrap_or(0);
            let info = land.blocks().get(id);
            if id == 0 || info.fluid || info.hardness < 0.0 {
                continue;
            }
            let loot = info.loot;
            self.change(land, p, 0);
            if chance && loot != 0 && self.survival {
                self.drop(Stack::new(loot, 1), middle(p));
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
                if !info.lava {
                    self.water(land, p, id);
                }
            } else if info.drops_down && below.is_some_and(|b| b.gives_way || b.boxes.is_empty()) && p[1] > land.heights().0 {
                self.change(land, p, 0);
                let at = [p[0] as f64 + 0.5, p[1] as f64, p[2] as f64 + 0.5];
                self.falling.push(Falling { id, at, last: at, speed: 0.0 });
            } else if info.rests && !below.is_some_and(|b| b.solid()) {
                self.shatter(land, p, self.survival);
            }
        }
        let mut all = std::mem::take(&mut self.falling);
        all.retain_mut(|f| {
            f.last = f.at;
            f.speed = (f.speed - 0.04) * 0.98;
            let got = sweep(f.at, [0.0, f.speed, 0.0], [0.98, 0.98], land.world())[1];
            f.at[1] += got as f64;
            if got == f.speed && f.at[1] > land.heights().0 as f64 - 8.0 {
                return true;
            }
            let p = [f.at[0].floor() as i32, (f.at[1] + 0.01).floor() as i32, f.at[2].floor() as i32];
            if land.info(p[0], p[1], p[2]).is_some_and(|i| i.gives_way || (i.boxes.is_empty() && !i.fluid)) {
                self.change(land, p, f.id);
                let m = land.blocks().get(f.id).material;
                self.sound(Sound::Place(m), f.at);
            } else {
                self.drop(Stack::new(f.id, 1), f.at);
            }
            false
        });
        self.falling = all;
    }

    /// `FlowingFluid.tick`, ported from Horizon's `level/fluids.rs`, for water.
    fn water(&mut self, land: &mut dyn Land, p: [i32; 3], mut id: u16) {
        let ids = land.blocks().water;
        // Plants standing in water stay as they are, and a world without flowing water has none.
        if !ids.contains(&id) || ids.contains(&0) {
            return;
        }
        // Five ticks a step: it was stirred two ticks ago.
        if self.ticks % 5 != 0 {
            self.later.insert((self.ticks + 1, p));
            return;
        }
        if id != ids[8] {
            let new = liquid(land.world(), p);
            if new != id {
                self.change(land, p, new);
                id = new;
            }
            if id == 0 {
                return;
            }
        }
        let info = land.blocks().get(id);
        let (amount, falling, source) = (info.amount, info.falling, id == ids[8]);
        let below = [p[0], p[1] - 1, p[2]];
        if holds(land.world(), below) && !is_source(land.world(), below) {
            let new = liquid(land.world(), below);
            if land.info(below[0], below[1], below[2]).is_some_and(|i| !i.fluid) {
                self.pour(land, below, new);
            }
            let around = SIDES.iter().filter(|d| is_source(land.world(), [p[0] + d[0], p[1], p[2] + d[1]])).count();
            if around < 3 {
                return;
            }
        } else if !source && land.info(below[0], below[1], below[2]).is_some_and(|i| i.fluid) {
            return;
        }
        let next = if falling { 7 } else { amount as i32 - 1 };
        if next <= 0 {
            return;
        }
        // Toward the nearest way down, within four blocks.
        let mut best = 1000;
        let mut to = Vec::new();
        for d in SIDES {
            let n = [p[0] + d[0], p[1], p[2] + d[1]];
            if !holds(land.world(), n) || is_source(land.world(), n) {
                continue;
            }
            let far = slope(land.world(), n, [-d[0], -d[1]], 0);
            if far < best {
                to.clear();
            }
            if far <= best {
                best = far;
                to.push(n);
            }
        }
        for n in to {
            if land.info(n[0], n[1], n[2]).is_some_and(|i| !i.fluid) {
                let new = liquid(land.world(), n);
                self.pour(land, n, new);
            }
        }
    }
    fn pour(&mut self, land: &mut dyn Land, p: [i32; 3], id: u16) {
        if land.block(p[0], p[1], p[2]).is_some_and(|b| b != 0) {
            self.shatter(land, p, self.survival);
        }
        self.change(land, p, id);
    }

    /// Mobs' turns, and what comes of them.
    fn live(&mut self, land: &mut dyn Land) {
        let held = self.inventory.hand();
        let prey = Prey { at: self.player.pos, eye: self.eye(), alive: !self.dead(), hunted: self.survival, holds: (!held.empty()).then(|| Thing::of(held.item)).flatten() };
        let dark = clock::darkness(self.time as f32);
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
            let mut cx = Cx { w: land.world(), player: &prey, others: &seen, dark, paths, events: &mut events };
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
                let thing = match m.species {
                    Species::Chicken if self.random.int(2) == 0 => Some(Thing::Seeds),
                    Species::Pig | Species::Cow | Species::Chicken | Species::Sheep => Some(Thing::Meat),
                    Species::Zombie if self.random.int(4) == 0 => Some(Thing::Carrot),
                    _ => None,
                };
                if let Some(t) = thing {
                    let n = 1 + self.random.int(2) as u8;
                    self.drop(Stack::new(t.id(), n), [m.at[0], m.at[1] + 0.3, m.at[2]]);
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
                Event::Hurt { damage, from } => self.harm(damage, Some(from)),
                Event::Shoot { from, velocity } => self.arrows.push(Arrow { at: from, last: from, velocity, age: 0, stuck: false }),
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
                }
                Event::Graze { at } => {
                    let (grass, dirt) = (land.blocks().grass, land.blocks().dirt);
                    if land.block(at[0], at[1], at[2]) == Some(grass) {
                        self.crumbs(land.blocks(), grass, [at[0] as f64 + 0.5, at[1] as f64 + 1.0, at[2] as f64 + 0.5], 8, 0.08);
                        self.sound(Sound::Break(Material::Plant), middle(at));
                        self.change(land, at, dirt);
                    }
                }
                Event::Sound { sound: Sound::Step(_), at } => {
                    let u = at.map(|v| v.floor() as i32);
                    if let Some(m) = land.info(u[0], (at[1] - 0.2).floor() as i32, u[2]).filter(|i| !i.boxes.is_empty()).map(|i| i.material) {
                        self.sound(Sound::Step(m), at);
                    }
                }
                Event::Sound { sound, at } => self.sound(sound, at),
            }
        }
    }

    /// `Explosion`: rays from the middle, each spent on the blocks it passes.
    pub fn explode(&mut self, land: &mut dyn Land, at: [f64; 3], power: f32) {
        self.sound(Sound::Explode, at);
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
        self.blast.extend(broken);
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
            self.harm(hurt(i), Some(at));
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
    fn things(&mut self, w: &dyn World) {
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
                let left = inventory.add(d.stack.item, d.stack.count);
                popped += (left < d.stack.count) as i32;
                d.stack.count = left;
            }
            d.stack.count > 0 && d.age < 6000
        });
        if popped > 0 {
            self.sound(Sound::Pop, me);
        }
        let mut hits = Vec::new();
        let mut thuds = Vec::new();
        self.arrows.retain_mut(|a| {
            a.age += 1;
            a.last = a.at;
            if a.stuck {
                return a.age < 400;
            }
            let v = a.velocity.map(f64::from);
            let l = v.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-6);
            let dir = v.map(|v| v / l);
            let wall = aim(w, a.at, dir, l).filter(|h| w.info(h.at[0], h.at[1], h.at[2]).is_none_or(|i| !i.boxes.is_empty()));
            let far = wall.map_or(l, |h| h.distance);
            let r = WIDTH as f64 / 2.0 + 0.3;
            if alive && enter(a.at, dir, [me[0] - r, me[1] - 0.1, me[2] - r, me[0] + r, me[1] + HEIGHT as f64 + 0.1, me[2] + r]).is_some_and(|e| e.0 <= far) {
                hits.push((l as f32 * 2.0, a.at));
                return false;
            }
            (0..3).for_each(|i| a.at[i] += dir[i] * far);
            if wall.is_some() {
                a.stuck = true;
                a.age = 0;
                thuds.push(a.at);
            }
            a.velocity = [a.velocity[0] * 0.99, a.velocity[1] * 0.99 - 0.05, a.velocity[2] * 0.99];
            a.age < 1200
        });
        thuds.into_iter().for_each(|at| self.sound(Sound::Thud, at));
        for (damage, from) in hits {
            self.harm(damage.ceil(), Some(from));
        }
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
        let now = sky.saturating_sub(clock::darkness(self.time as f32)).max(block);
        clear && if k.hostile { block == 0 && (sky as i32) <= self.random.int(32) && (now as i32) <= self.random.int(8) } else { w.block(x, y - 1, z) == Some(w.blocks().grass) && now > 8 }
    }

    /// Everything but the blocks, a line each. The last line tells a whole file from one cut short.
    pub fn save(&self, blocks: &Blocks) -> String {
        let p = &self.player;
        let mut o = format!("horizon-vita 1\ntime {}\nrules {} {} {}\nplayer {} {} {} {} {} {} {} {}\nheld {}\n", self.time, self.survival as u8, self.wild as u8, self.clock_runs as u8, p.pos[0], p.pos[1], p.pos[2], p.yaw, p.pitch, p.flying as u8, self.health, self.air, self.inventory.held);
        for (i, s) in self.inventory.slots.iter().enumerate().filter(|s| !s.1.empty()) {
            o += &format!("slot {i} {} {}\n", s.count, items::name(blocks, s.item));
        }
        for m in self.mobs.iter().filter(|m| m.alive()) {
            o += &format!("mob {} {} {} {} {} {} {} {} {}\n", m.species.name(), m.at[0], m.at[1], m.at[2], m.yaw, m.health, m.growth, m.color, m.shorn as u8);
        }
        for d in &self.drops {
            o += &format!("drop {} {} {} {} {}\n", d.at[0], d.at[1], d.at[2], d.stack.count, items::name(blocks, d.stack.item));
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
                "slot" => {
                    let i = n(0)? as usize;
                    if let (Some(s), Some(item)) = (new.inventory.slots.get_mut(i), words.get(2).and_then(|w| items::by_name(blocks, w))) {
                        *s = Stack::new(item, n(1)?.clamp(1.0, 64.0) as u8);
                    }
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
                        new.drop(Stack::new(item, n(3)?.clamp(1.0, 64.0) as u8), [n(0)?, n(1)?, n(2)?]);
                    }
                }
                _ => {}
            }
        }
        *self = new;
        Some(())
    }
}

/// `&dyn World` where a sized one is asked for.
struct Dyn<'a>(&'a dyn World);
impl crate::player::Ground for Dyn<'_> {
    fn boxes(&self, x: i32, y: i32, z: i32, each: &mut dyn FnMut([f32; 6])) {
        self.0.boxes(x, y, z, each)
    }
    fn is_liquid(&self, x: i32, y: i32, z: i32) -> bool {
        self.0.is_liquid(x, y, z)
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

const SIDES: [[i32; 2]; 4] = [[0, -1], [1, 0], [0, 1], [-1, 0]];
fn is_source(w: &dyn World, p: [i32; 3]) -> bool {
    w.info(p[0], p[1], p[2]).is_some_and(|i| i.fluid && !i.lava && i.amount == 8 && !i.falling)
}
/// Whether water can be where this is.
fn holds(w: &dyn World, p: [i32; 3]) -> bool {
    p[1] >= w.heights().0 && w.info(p[0], p[1], p[2]).is_some_and(|i| i.boxes.is_empty() && !i.lava)
}
/// `FlowingFluid.getNewLiquid`: what water a block gets from those around it.
fn liquid(w: &dyn World, p: [i32; 3]) -> u16 {
    let ids = w.blocks().water;
    let wet = |p: [i32; 3]| w.info(p[0], p[1], p[2]).filter(|i| i.fluid && !i.lava).map(|i| i.amount as usize);
    let (mut most, mut sources) = (0, 0);
    for d in SIDES {
        let n = [p[0] + d[0], p[1], p[2] + d[1]];
        most = most.max(wet(n).unwrap_or(0));
        sources += is_source(w, n) as i32;
    }
    let below = [p[0], p[1] - 1, p[2]];
    if sources >= 2 && (is_source(w, below) || w.info(below[0], below[1], below[2]).is_some_and(|i| i.solid())) {
        return ids[8];
    }
    if wet([p[0], p[1] + 1, p[2]]).is_some() {
        return ids[0];
    }
    if most > 1 { ids[most - 1] } else { 0 }
}
/// `FlowingFluid.getSlopeDistance`: steps to the nearest way down, 1000 when there is none near.
fn slope(w: &dyn World, p: [i32; 3], back: [i32; 2], steps: i32) -> i32 {
    if holds(w, [p[0], p[1] - 1, p[2]]) {
        return steps;
    }
    if steps >= 4 {
        return 1000;
    }
    SIDES.iter().filter(|d| **d != back).filter_map(|d| {
        let n = [p[0] + d[0], p[1], p[2] + d[1]];
        (holds(w, n) && !is_source(w, n)).then(|| slope(w, n, [-d[0], -d[1]], steps + 1))
    }).min().unwrap_or(1000)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::tests::Field;

    const STILL: Input = Input { walk: [0.0; 2], jump: false, sneak: false, sprint: false };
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
}
