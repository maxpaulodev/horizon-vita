//! Mobs and the world: their turns and what comes of them, who appears where and when (`NaturalSpawner` and the
//! game's `CustomSpawner`s), what buildings came with, spawners, nests, and what blows leave behind.
use super::*;
use crate::format::BIOMES;
use crate::blocks::SEA;
use crate::mobs::goals::Site;
use crate::mobs::{Class, Goes, Ill, Lying, Place, Ware, Who, flag, grow};

/// Something in the world that mobs come out of.
#[derive(Clone, Debug)]
pub struct Lair {
    pub at: [i32; 3],
    what: Den,
    wait: i32,
    /// How many a trial still has to send, and those it sent.
    left: i32,
    sent: Vec<u32>,
}
#[derive(Clone, Debug, PartialEq)]
enum Den {
    Spawner(Species),
    Trial(Vec<Species>),
    Heart,
    Shrieker,
    Hive,
}
/// The beds, bells and workplaces near villagers. The game keeps lists of them, `PoiManager`; here the land around each
/// villager is looked through, a few layers in a tick.
#[derive(Clone, Debug, Default)]
pub struct Sites {
    pub all: Vec<([i32; 3], Site)>,
    /// The columns that have been looked through, by what height.
    known: BTreeSet<[i32; 3]>,
    /// Where it is just now: a column, and how many layers of it are done.
    now: Option<([i32; 3], i32)>,
}
impl Sites {
    /// Layers of a column that are looked at together, and how many in one tick.
    const HIGH: i32 = 32;
    const STEP: i32 = 2;
    pub fn changed(&mut self, b: &Blocks, p: [i32; 3], id: u16) {
        self.all.retain(|s| s.0 != p);
        self.all.extend(b.get(id).site.map(|s| (p, s)));
    }
    fn look(&mut self, w: &dyn World, mobs: &[Mob], me: [f64; 3], tick: u32) {
        if tick.is_multiple_of(200) {
            let c = me.map(|v| v.floor() as i32 >> 4);
            self.known.retain(|k| (k[0] - c[0]).abs().max((k[2] - c[2]).abs()) <= NEAR + 1);
            self.all.retain(|s| (s.0[0] - me[0] as i32).abs().max((s.0[2] - me[2] as i32).abs()) <= (NEAR + 2) * 16);
        }
        let Some((c, done)) = self.now else {
            // One of them, and the nearest column about it that is not known yet.
            let n = mobs.iter().filter(|m| m.species == Species::Villager).count();
            if n == 0 {
                return;
            }
            let Some(m) = mobs.iter().filter(|m| m.species == Species::Villager).nth(tick as usize % n) else { return };
            let at = [m.at[0].floor() as i32 >> 4, (m.at[1].floor() as i32).div_euclid(Self::HIGH), m.at[2].floor() as i32 >> 4];
            let next = (0..=2i32).flat_map(|r| (-r..=r).flat_map(move |x| (-r..=r).map(move |z| (r, x, z)))).filter(|(r, x, z)| x.abs().max(z.abs()) == *r).map(|(_, x, z)| [at[0] + x, at[1], at[2] + z]).find(|c| !self.known.contains(c) && w.block(c[0] * 16, 64, c[2] * 16).is_some());
            self.now = next.map(|c| (c, 0));
            return;
        };
        let all = &mut self.all;
        for y in done..done + Self::STEP {
            let places: [[i32; 3]; 256] = std::array::from_fn(|i| [c[0] * 16 + (i as i32 & 15), c[1] * Self::HIGH + y, c[2] * 16 + (i as i32 >> 4)]);
            w.probe(&places, &mut |p, id| {
                if let Some(s) = w.blocks().get(id).site
                    && !all.iter().any(|o| o.0 == p)
                {
                    all.push((p, s));
                }
            });
        }
        self.now = (done + Self::STEP < Self::HIGH).then_some((c, done + Self::STEP));
        if self.now.is_none() {
            self.known.insert(c);
        }
    }
}
/// Bees at home, and how much honey there is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hive {
    pub bees: u8,
    pub honey: u8,
    pub wait: i32,
}
/// An evoker's fangs, before and after they snap.
#[derive(Clone, Copy, Debug)]
pub struct Fang {
    pub at: [f64; 3],
    pub yaw: f32,
    /// Ticks until they come up, below zero once they are.
    pub wait: i32,
    by: u32,
}

/// The mobs there may be of each class. The game has 70, 10, 15, 5, 5, 5 and 20 for as much land as is loaded here; there
/// are fewer monsters and fish for the console's sake.
const CAPS: [(Class, usize); 7] = [(Class::Monster, 36), (Class::Creature, 10), (Class::Ambient, 8), (Class::Axolotl, 4), (Class::Cave, 4), (Class::Water, 5), (Class::Fish, 14)];
/// No more than these together, whatever happens.
const MOST: usize = 140;
/// Mobs further than this many columns from the player are put away until one comes back.
const NEAR: i32 = 9;

fn tag(what: Species, n: &str) -> bool {
    use Species as S;
    let turf = n == "grass_block";
    let snow = matches!(n, "snow" | "snow_block");
    match what {
        S::Armadillo => turf || matches!(n, "red_sand" | "coarse_dirt") || n.ends_with("terracotta"),
        S::Axolotl => n == "clay",
        S::Camel | S::Turtle => matches!(n, "sand" | "red_sand" | "suspicious_sand"),
        S::Fox | S::Wolf => turf || snow || matches!(n, "podzol" | "coarse_dirt"),
        S::Frog => turf || matches!(n, "mud" | "mangrove_roots" | "muddy_mangrove_roots"),
        S::Goat => turf || snow || matches!(n, "stone" | "packed_ice" | "gravel"),
        S::Mooshroom => n == "mycelium",
        S::Parrot => turf || n.ends_with("_leaves") || n.ends_with("_log") || n.ends_with("_wood"),
        S::Rabbit => turf || snow || n == "sand",
        S::Bat => matches!(n, "stone" | "granite" | "diorite" | "andesite" | "tuff" | "deepslate"),
        _ => turf,
    }
}
/// An item as mobs see it.
fn ware(blocks: &Blocks, item: u16) -> Ware<'_> {
    match Thing::of(item) {
        Some(t) => Ware { name: t.name(), item, whole: false },
        None => {
            let i = blocks.get(item);
            Ware { name: &i.block, item, whole: i.solid() }
        }
    }
}
fn name_of(b: u8) -> &'static str {
    BIOMES.get(b as usize).copied().unwrap_or("plains")
}

impl Sim {
    pub fn birth(&mut self, species: Species, at: [f64; 3], baby: bool) -> u32 {
        let yaw = self.random.float() * 360.0;
        let seed = self.random.int(i32::MAX) as u64;
        let mut m = Mob::new(self.next_id, species, at, yaw, seed);
        self.next_id += 1;
        if baby {
            m.growth = -mobs::CHILDHOOD;
        }
        self.mobs.push(m);
        self.next_id - 1
    }
    /// One that appears by itself or out of an egg, as the place would have it. Its number.
    pub fn appear(&mut self, w: &dyn World, species: Species, at: [f64; 3], baby: bool, first: Option<u32>) -> u32 {
        let id = self.birth(species, at, baby);
        let p = at.map(|v| v.floor() as i32);
        let place = Place { biome: name_of(w.biome(p)) };
        let mut m = self.mobs.pop().expect("just born");
        let kin = first.and_then(|f| self.mobs.iter().find(|m| m.id == f));
        mobs::finish(&mut m, &place, kin);
        self.arm(&mut m);
        self.mobs.push(m);
        id
    }
    /// `DifficultyInstance.getSpecialMultiplier` on normal difficulty: it grows with the age of the world, the moon
    /// and the time somebody has spent about a place.
    pub fn hardship(&self, at: [f64; 3]) -> f32 {
        let ticks = self.days as f32 * clock::DAY as f32 + self.time as f32;
        let world = ((ticks - 72_000.0) / 1_440_000.0).clamp(0.0, 1.0) * 0.25;
        let lived = self.lived.get(&region(at)).copied().unwrap_or(0) as f32;
        let place = (lived / 3_600_000.0).min(1.0) * 0.75 + (clock::moon(self.days) * 0.25).clamp(0.0, world);
        ((2.0 * (0.75 + world + place) - 2.0) / 2.0).clamp(0.0, 1.0)
    }
    /// Counts the time spent about a place, a second at a time.
    pub(super) fn dwell(&mut self) {
        if self.ticks % 20 != 0 {
            return;
        }
        let me = self.player.pos;
        let all: BTreeSet<(i32, i32)> = (0..9).map(|i| region([me[0] + (i % 3 - 1) as f64 * 64.0, 0.0, me[2] + (i / 3 - 1) as f64 * 64.0])).collect();
        for r in all {
            *self.lived.entry(r).or_insert(0) += 20;
        }
    }
    /// `Mob.populateDefaultEquipmentSlots` for those that may wear something.
    fn arm(&mut self, m: &mut Mob) {
        use Species as S;
        if !matches!(m.species, S::Zombie | S::Husk | S::ZombieVillager | S::Skeleton | S::Stray | S::Bogged | S::Parched) {
            return;
        }
        let hard = self.hardship(m.at);
        let r = &mut self.random;
        if r.float() >= 0.15 * hard {
            return;
        }
        let made = r.int(3) + (0..3).filter(|_| r.float() < 0.1087).count() as i32;
        let made = ["leather", "copper", "golden", "chainmail", "iron", "diamond"][made as usize];
        for (i, piece) in ["helmet", "chestplate", "leggings", "boots"].into_iter().enumerate() {
            if i > 0 && r.float() < 0.25 {
                break;
            }
            let Some(t) = Thing::named(&format!("{made}_{piece}")) else { continue };
            m.wears[i] = Stack::new(t.id(), 1);
            // `VanillaEnchantmentProviders.MOB_SPAWN_EQUIPMENT`.
            if r.float() < 0.5 * hard {
                let cost = 5 + (hard * 12.0) as i32;
                let found = enchant::choose(t.name(), cost, &enchant::tabled(), r);
                m.wears[i] = m.wears[i].with(|e| found.iter().for_each(|f| e.enchant(f.0, f.1)));
            }
        }
    }

    /// Mobs' turns, and what comes of them.
    pub(super) fn live(&mut self, land: &mut dyn Land) {
        let held = self.inventory.hand();
        let sight = math::forward(self.player.yaw, self.player.pitch);
        let blocks = land.blocks();
        let prey = Prey { at: self.player.pos, eye: self.eye(), alive: !self.dead(), hunted: self.survival, holds: (!held.empty()).then(|| ware(blocks, held.item)), sneaks: self.sneaking, runs: self.sprinting, velocity: self.player.velocity, sight, swims: self.player.swimming, wet: self.player.wet, health: self.health, ills: mobs::ills(&self.ills) };
        let dark = clock::darkness(self.time as f32, self.weather.light());
        let rain = self.weather.rain > 0.2;
        let mut mobs = std::mem::take(&mut self.mobs);
        let mut events = Vec::new();
        let there = |m: &Mob| land.block(m.at[0].floor() as i32, m.at[1].floor().max(land.heights().0 as f64) as i32, m.at[2].floor() as i32).is_some();
        // Those on land that is not loaded wait for it.
        let mut seen: Vec<Seen> = Vec::with_capacity(mobs.len());
        seen.extend(mobs.iter().filter(|m| m.alive() && there(m)).map(Mob::seen));
        let lying: Vec<Lying> = self.drops.iter().filter(|d| d.age > 10).map(|d| Lying { ware: ware(blocks, d.stack.item), at: d.at }).collect();
        // Whoever struck the player is forgotten after five seconds.
        let (quarry, bane) = (self.quarry, self.bane.filter(|b| self.ticks.wrapping_sub(b.1) < 100));
        let hives: Vec<([i32; 3], u8)> = self.hives.iter().filter(|h| distance2(middle(*h.0), prey.at) < 128.0 * 128.0).map(|h| (*h.0, h.1.bees)).collect();
        self.sites.look(land.world(), &mobs, prey.at, self.ticks);
        let sites = std::mem::take(&mut self.sites.all);
        let time = self.time % 24000;
        let count = mobs.len().max(1);
        let first = self.ticks as usize % count;
        let mut paths = 2;
        for i in 0..mobs.len() {
            // Another one is first each tick, so that all get their turn at looking for a way.
            let m = &mut mobs[(first + i) % count];
            if !there(m) {
                continue;
            }
            // What is far off and has nobody in mind takes a turn in four: nobody sees the difference from there.
            let slow = m.foe.is_none() && m.alive() && m.mount.is_none() && m.rider.is_none() && distance2(m.at, prey.at) > 56.0 * 56.0;
            if slow {
                if !(self.ticks + m.id).is_multiple_of(4) {
                    m.settle();
                    continue;
                }
                m.growth -= m.growth.signum() * m.growth.abs().min(3);
            }
            let mut cx = Cx { w: land.world(), player: &prey, others: &seen, lying: &lying, dark, rain, thunder: self.weather.thundering && rain, paths, quarry, bane, hives: &hives, sites: &sites, time, events: &mut events };
            m.tick(&mut cx);
            paths = cx.paths;
            // Those that belong to no place do not stay where nobody is.
            let k = m.kind();
            let tame = matches!(k.class, Class::Creature | Class::People) || m.is(flag::KEEP | flag::TAME) || m.species == Species::ElderGuardian;
            if !tame {
                let far = distance2(m.at, prey.at);
                let gone = if k.class == Class::Fish { 64.0 } else { 128.0 };
                m.idle = if far > 32.0 * 32.0 { m.idle + 1 } else { 0 };
                if far > gone * gone || m.idle > 600 && self.random.int(800) == 0 {
                    (m.health, m.dying) = (0.0, 100);
                }
            }
            if m.fire > 0 && self.random.int(3) == 0 {
                let at = [m.at[0] + self.random.triangle() as f64 * 0.4, m.at[1] + self.random.double() * m.height() as f64, m.at[2] + self.random.triangle() as f64 * 0.4];
                self.puff(Bit::Flame, at, [0.0; 3]);
            }
            if let Some(s) = m.becomes.take() {
                let mut new = Mob::new(m.id, s, m.at, m.yaw, self.random.int(i32::MAX) as u64);
                (new.look, new.second, new.color, new.growth, new.held, new.home) = (m.look, m.second, m.color, m.growth, m.held, m.home);
                new.flags = m.flags & (flag::KEEP | flag::TAME);
                (new.name, new.tie) = (std::mem::take(&mut m.name), m.tie);
                if s == Species::Frog {
                    let p = m.at.map(|v| v.floor() as i32);
                    mobs::finish(&mut new, &Place { biome: name_of(land.biome(p)) }, None);
                }
                (new.velocity, new.body_yaw, new.head_yaw) = (m.velocity, m.body_yaw, m.head_yaw);
                *m = new;
            }
        }
        self.sites.all = sites;
        // Riders sit where their mounts are, and the mounts go where the riders want to.
        for i in 0..mobs.len() {
            let Some(on) = mobs[i].mount else { continue };
            // Boats and carts see to theirs themselves.
            if self.crafts.iter().any(|c| c.id == on && c.riders.contains(&mobs[i].id)) {
                continue;
            }
            let Some(k) = mobs.iter().position(|m| m.id == on && m.alive()).filter(|_| mobs[i].alive()) else {
                mobs[i].mount = None;
                continue;
            };
            let (at, h, yaw, foe) = (mobs[k].at, mobs[k].height() as f64, mobs[k].body_yaw, mobs[i].foe);
            let seat = if mobs[k].species == Species::Chicken { h * 0.8 } else { h * 0.75 };
            let sits = mobs[k].seat(mobs[i].foot());
            let r = &mut mobs[i];
            let _ = (at, seat);
            r.at = sits;
            (r.velocity, r.body_yaw, r.on_ground) = ([0.0; 3], yaw, false);
            if foe.is_some() {
                mobs[k].foe = foe;
            }
        }
        for i in 0..mobs.len() {
            if mobs[i].alive() || mobs[i].dying != 20 {
                continue;
            }
            let m = mobs[i].clone();
            self.vanish(&m);
            self.leave(land, &m, &mut events);
        }
        mobs.retain(|m| m.alive() || m.dying < 20);
        mobs.append(&mut self.mobs);
        self.mobs = mobs;
        self.carry_out(land, events);
        self.snap(land.world());
    }
    /// What one leaves when it is gone for good.
    fn leave(&mut self, land: &mut dyn Land, m: &Mob, events: &mut Vec<Event>) {
        let at = [m.at[0], m.at[1] + 0.3, m.at[2]];
        // `AbstractCubeMob.remove`, and `SulfurCube.SPLIT_COUNT`.
        if matches!(m.species, Species::Slime | Species::SulfurCube) && m.size > 1 {
            let n = if m.species == Species::Slime { 2 + self.random.int(3) } else { 2 };
            for i in 0..n {
                let off = (m.width() / 2.0) as f64;
                let to = [m.at[0] + ((i % 2) as f64 - 0.5) * off, m.at[1] + 0.5, m.at[2] + ((i / 2) as f64 - 0.5) * off];
                events.push(Event::Birth { species: m.species, at: to, size: m.size / 2, look: 0, baby: false, by: m.id });
            }
        }
        if m.rider == Some(craft::PLAYER) {
            self.step_down();
        }
        // What it carried falls in any game.
        if let Some(s) = self.stores.remove(&Self::pack_of(m.id)) {
            s.items.into_iter().skip(2).filter(|s| !s.empty()).for_each(|s| self.drop(s, at));
        }
        if matches!(m.tie, Some(Tie::Player | Tie::Post(_))) {
            self.drop_lead(at);
        }
        if !self.survival || m.baby() && !m.hostile() || m.swell >= mobs::FUSE {
            return;
        }
        if m.by_player {
            use Species as S;
            let points = match m.species {
                S::Slime => m.size,
                S::ElderGuardian | S::Guardian | S::Evoker | S::Breeze => 10,
                S::Ravager => 20,
                S::Vex => 3,
                S::Villager | S::WanderingTrader | S::IronGolem | S::Bat | S::Allay | S::SulfurCube | S::Tadpole | S::Creaking => 0,
                _ if m.hostile() => if m.baby() { 12 } else { 5 },
                _ => 1 + self.random.int(3),
            };
            self.reward(points, at);
        }
        for f in self.remains(m) {
            if let Some(s) = f.stack(land.blocks()) {
                self.drop(s, at);
            }
        }
        // Its saddle, its armour, its chest with all in it, and its lead.
        for s in [m.saddle, m.gear].into_iter().filter(|s| !s.empty()) {
            self.drop(s, at);
        }
        if m.is(flag::CHEST) {
            let s = self.made(land.blocks(), "chest", 1, Default::default());
            self.drop(s, at);
        }
        // `Mob.dropCustomDeathLoot`: what it wore and held, seldom, and worn out.
        if m.by_player {
            let held = m.held.filter(|_| m.hostile() && m.species != Species::Witch).map(|t| Stack::new(t.id(), 1));
            for s in m.wears.into_iter().chain(held).filter(|s| !s.empty()) {
                if self.random.float() < 0.085 + 0.01 * m.looting as f32 {
                    let lasts = s.info().map_or(0, |i| i.lasts as i32);
                    let worn = if lasts > 0 { let n = 1 + self.random.int((lasts - 3).max(1)); (lasts - self.random.int(n)) as u16 } else { 0 };
                    self.drop(Stack { worn: worn.min(lasts.max(1) as u16 - 1), ..s }, at);
                }
            }
        }
        // What an enderman carried, or a fox had in its mouth.
        if m.carries != 0 {
            let item = land.blocks().get(m.carries).block;
            if let Some(item) = items::by_name(land.blocks(), &item) {
                self.drop(Stack::new(item, 1), at);
            }
        }
        if m.species == Species::Fox
            && let Some(t) = m.held
        {
            self.drop(Stack::new(t.id(), 1), at);
        }
    }

    pub(super) fn carry_out(&mut self, land: &mut dyn Land, events: Vec<Event>) {
        let mut events = std::collections::VecDeque::from(events);
        while let Some(e) = events.pop_front() {
            match e {
                Event::Hurt { who, damage, from, by, ill, push } => {
                    let struck = match who {
                        Who::Player => {
                            if self.survival && !self.dead() && self.hurt == 0 {
                                if damage > 0.0 {
                                    self.bane = Some((by, self.ticks));
                                    self.harm(damage, Cause::Blow(from));
                                    if push > 0.0 {
                                        // `LivingEntity.knockback` once more, as hard as this one hits.
                                        let (x, z) = ((self.player.pos[0] - from[0]) as f32, (self.player.pos[2] - from[2]) as f32);
                                        let l = x.hypot(z).max(1e-3);
                                        let v = &mut self.player.velocity;
                                        *v = [v[0] / 2.0 + x / l * push, (v[1] / 2.0 + push).min(0.4), v[2] / 2.0 + z / l * push];
                                    }
                                }
                                if let Some(ill) = ill {
                                    self.sicken(ill);
                                }
                                true
                            } else {
                                false
                            }
                        }
                        Who::Mob(id) => {
                            let mut more = Vec::new();
                            let mut hit = false;
                            if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                                if m.is_ball() {
                                    m.bat(land.world(), damage, from, &mut more);
                                }
                                hit = m.damage(damage, Some(from), Some(Who::Mob(by)), &mut more);
                                if hit {
                                    // `Guardian.hurtServer`: whoever bites it has its thorns in the mouth.
                                    if matches!(m.species, Species::Guardian | Species::ElderGuardian) && !m.is(flag::DANCE) && distance2(m.at, from) < 9.0 {
                                        more.push(Event::Hurt { who: Who::Mob(by), damage: 2.0, from: m.at, by: id, ill: None, push: 0.0 });
                                    }
                                    if push > 0.0 {
                                        m.knock(push, from[0] - m.at[0], from[2] - m.at[2]);
                                    }
                                    if let Some(ill) = ill {
                                        m.sicken(ill);
                                    }
                                    // A golem throws them up, and the dead make more of their kind.
                                    let dead = !m.alive();
                                    if dead && m.species == Species::Villager && self.random.int(2) == 0 && let Some(z) = self.mobs.iter().find(|m| m.id == by) && matches!(z.species, Species::Zombie | Species::Husk | Species::Drowned | Species::ZombieVillager) {
                                        let m = self.mobs.iter_mut().find(|m| m.id == id).expect("it was there");
                                        (m.health, m.becomes) = (m.most, Some(Species::ZombieVillager));
                                        m.set(flag::KEEP, true);
                                    }
                                }
                            }
                            events.extend(more);
                            hit
                        }
                    };
                    if struck && let Some(m) = self.mobs.iter_mut().find(|m| m.id == by) {
                        match m.species {
                            Species::Bee => {
                                m.set(flag::STUNG, true);
                                m.foe = None;
                            }
                            Species::Vex => m.set(flag::CHARGE, false),
                            Species::IronGolem => if let Who::Mob(id) = who && let Some(v) = self.mobs.iter_mut().find(|m| m.id == id) {
                                v.velocity[1] += 0.4;
                            },
                            // What it eats leaves something of its own.
                            Species::Frog => {}
                            _ => {}
                        }
                    }
                }
                Event::Shoot { shot, from, velocity, by, damage } => self.send_off(shot, from, velocity, by, damage),
                Event::Explode { at, power } => self.explode(land, at, power),
                Event::Baby { species, at, color, look, partner } => {
                    let id = self.birth(species, at, true);
                    let other = self.mobs.iter().find(|m| m.id == partner).map(|m| (m.look, m.color));
                    let half = self.random.int(2) == 0;
                    for m in &mut self.mobs {
                        if m.id == id {
                            // After one parent or the other.
                            (m.look, m.color) = other.filter(|_| half).unwrap_or((look, color));
                            if species == Species::Mule {
                                m.look = 0;
                            }
                        } else if m.id == partner {
                            m.rested();
                        }
                    }
                    if species != Species::Villager {
                        let points = 1 + self.random.int(7);
                        self.reward(points, at);
                    }
                }
                Event::Graze { at } => {
                    let (grass, dirt) = (land.blocks().grass, land.blocks().dirt);
                    if land.block(at[0], at[1], at[2]) == Some(grass) {
                        self.crumble(land.blocks(), grass, at);
                        self.sound(Sound::Block(Deed::Break, grass), middle(at));
                        self.change(land, at, dirt);
                    }
                }
                Event::Sound { sound: sound @ Sound::Mob(Cry::Step, s), at, .. } => {
                    // Those without steps of their own walk as softly as the ground lets them.
                    if !s.kind().step.is_empty() {
                        self.sound(sound, at);
                    } else if !matches!(s.kind().goes, Goes::Hop | Goes::Cube | Goes::Fly)
                        && let Some(id) = trodden(land.world(), at)
                    {
                        self.sound(Sound::Block(Deed::Step, id), at);
                    }
                }
                Event::Sound { sound, at, high } => {
                    // What is out of hearing takes up no place.
                    if distance2(at, self.player.pos) < 48.0 * 48.0 {
                        let pitch = high + self.random.triangle() * 0.2;
                        self.hear(sound, at, sound.volume(), pitch);
                    }
                }
                Event::Drop { name, count, at } => {
                    if let Some(item) = items::by_name(land.blocks(), name) {
                        self.drop(Stack::new(item, count), [at[0], at[1] + 0.2, at[2]]);
                    }
                }
                Event::Put { at, name, loud } => {
                    let old = land.block(at[0], at[1], at[2]).unwrap_or(0);
                    if name == "air" {
                        let hatches = land.blocks().get(old).block.starts_with("infested_");
                        if loud {
                            self.crumble(land.blocks(), old, at);
                            self.sound(Sound::Block(Deed::Break, old), middle(at));
                        }
                        self.change(land, at, 0);
                        if hatches {
                            self.birth(Species::Silverfish, [at[0] as f64 + 0.5, at[1] as f64, at[2] as f64 + 0.5], false);
                        }
                    } else if let Some(id) = land.blocks().state(&name) {
                        self.change(land, at, id);
                        if loud {
                            self.sound(Sound::Block(Deed::Place, id), middle(at));
                        }
                    }
                }
                Event::Birth { species, at, size, look, baby, by } => {
                    // There is always room for the parts of one that came apart.
                    if self.mobs.len() < MOST + if matches!(species, Species::Slime | Species::SulfurCube) { 60 } else { 0 } {
                        let id = self.birth(species, at, baby);
                        let foe = self.mobs.iter().find(|m| m.id == by).and_then(|m| m.foe);
                        if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                            m.look = look;
                            match species {
                                Species::Slime => grow(m, size),
                                Species::SulfurCube => {
                                    grow(m, size);
                                    m.growth = -mobs::CHILDHOOD;
                                }
                                Species::Vex => (m.owner, m.foe, m.home) = (Some(by), foe, Some(at.map(|v| v.floor() as i32))),
                                _ => {}
                            }
                        }
                    }
                }
                Event::Dust { dust, at, spread, count } => self.dust(dust, at, spread, count),
                Event::Scraps { of, at, spread, count } => self.scraps(land.blocks(), of, at, spread, count as i32),
                Event::Ground { at, spread, count } => {
                    let p = at.map(|v| v.floor() as i32);
                    if let Some(id) = [0, 1].iter().find_map(|d| land.block(p[0], p[1] - d, p[2]).filter(|&b| b != 0)) {
                        self.crumbs(id, at, spread, count as i32);
                    }
                }
                Event::Hive { by, at } => {
                    let h = self.hives.entry(at).or_insert(Hive { bees: 0, honey: 0, wait: 0 });
                    let Some(i) = self.mobs.iter().position(|m| m.id == by) else { continue };
                    if h.bees >= 3 {
                        // No room: it looks for another.
                        (self.mobs[i].home, self.mobs[i].count[4]) = (None, 200);
                        continue;
                    }
                    let m = self.mobs.swap_remove(i);
                    h.bees += 1;
                    h.wait = if m.is(flag::NECTAR) { 2400 } else { 600 };
                    // One in a hundred brings twice as much.
                    h.honey = (h.honey + if !m.is(flag::NECTAR) { 0 } else if self.random.int(100) == 0 { 2 } else { 1 }).min(5);
                    let honey = h.honey;
                    self.sweeten(land, at, honey);
                    self.say("block.beehive.enter", middle(at), 1.0, 1.0);
                }
                // `HurtByTargetGoal.alertOthers`.
                Event::Call { by, who, reach } => {
                    let Some(c) = self.mobs.iter().find(|m| m.id == by) else { continue };
                    let (at, species, tame, rallies) = (c.at, c.species, c.is(flag::TAME), c.is(flag::PATROLS) && c.species.raider());
                    for m in self.mobs.iter_mut().filter(|m| m.id != by && m.alive() && who != Who::Mob(m.id)) {
                        if (m.at[0] - at[0]).abs() > reach || (m.at[2] - at[2]).abs() > reach || (m.at[1] - at[1]).abs() > 10.0 {
                            continue;
                        }
                        use Species as S;
                        let kin = if rallies { m.species.raider() } else { m.species == species || species == S::Zombie && m.species.zombie() };
                        let heeds = match m.species {
                            S::Wolf => m.is(flag::TAME) == tame && !m.is(flag::SIT),
                            // Only the aggressive ones.
                            S::Panda => m.look == 6,
                            S::PolarBear => !m.baby(),
                            _ => true,
                        };
                        if kin && heeds && (rallies || m.foe.is_none()) {
                            m.foe = Some(who);
                            m.set(flag::AROUSED, rallies);
                            if matches!(m.species, S::Wolf | S::Bee | S::PolarBear | S::IronGolem | S::Enderman) {
                                (m.angry_at, m.anger) = (Some(who), 400 + m.random.int(381));
                            }
                        }
                    }
                }
                Event::Fangs { at, down, wait, by } => {
                    let [x, y, z] = at.map(|v| v.floor() as i32);
                    let ground = (down..=y).rev().find(|&y| land.info(x, y, z).is_some_and(|i| i.boxes.is_empty()) && land.info(x, y - 1, z).is_some_and(|i| !i.boxes.is_empty()));
                    if let Some(y) = ground {
                        self.fangs.push(Fang { at: [at[0], y as f64, at[2]], yaw: self.random.float() * 360.0, wait: wait + 8, by });
                    }
                }
                Event::Spill { item, at } => {
                    let block = &land.blocks().get(item).block;
                    let item = if crate::items::Thing::of(item).is_some() { Some(item) } else { items::by_name(land.blocks(), block) };
                    if let Some(item) = item {
                        self.drop(Stack::new(item, 1), [at[0], at[1] + 0.2, at[2]]);
                    }
                }
                Event::Lead { by, to } => {
                    let Some(at) = self.mobs.iter().find(|m| m.id == by).map(|m| m.at) else { continue };
                    for m in self.mobs.iter_mut().filter(|m| m.id != by && m.species.raider() && m.is(flag::PATROLS) && distance2(m.at, at) < 256.0) {
                        m.mark = Some(to);
                    }
                }
                Event::Dye { who, color } => {
                    if let Some(m) = self.mobs.iter_mut().find(|m| m.id == who) {
                        m.color = color;
                    }
                }
                Event::Grace => self.grace = 100,
                Event::Startle { by } => {
                    let Some(at) = self.mobs.iter().find(|m| m.id == by).map(|m| m.at) else { continue };
                    for m in self.mobs.iter_mut().filter(|m| m.id != by && m.species == Species::Panda && !m.baby() && m.on_ground && !m.wet && distance2(m.at, at) < 100.0) {
                        (m.velocity[1], m.on_ground) = (0.42, false);
                    }
                }
                Event::Pull { who, velocity } => {
                    if let Some(m) = self.mobs.iter_mut().find(|m| m.id == who) {
                        m.velocity = velocity;
                    }
                }
                Event::Boom { who, by, way } => {
                    let thrown = way.map(|v| v * 2.5);
                    match who {
                        Who::Player if self.survival && !self.dead() && self.hurt == 0 => {
                            self.bane = Some((by, self.ticks));
                            // No armour keeps it off.
                            self.harm(10.0, Cause::Own);
                            let v = &mut self.player.velocity;
                            *v = [v[0] + thrown[0], v[1] + way[1] * 0.5, v[2] + thrown[2]];
                        }
                        Who::Mob(id) => {
                            let mut more = Vec::new();
                            if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) && m.damage(10.0, None, Some(Who::Mob(by)), &mut more) {
                                m.velocity = [m.velocity[0] + thrown[0], m.velocity[1] + way[1] * 0.5, m.velocity[2] + thrown[2]];
                            }
                            events.extend(more);
                        }
                        Who::Player => {}
                    }
                }
                Event::Reap { at } => {
                    let Some(id) = land.block(at[0], at[1], at[2]).filter(|id| *id != 0) else { continue };
                    if id != 0 {
                        self.shatter(land, at, true);
                    }
                }
                // `Axolotl.applySupportingEffects`: regeneration for five seconds, and no more tired arms.
                Event::Thank => {
                    self.health = (self.health + 2.0).min(20.0);
                    self.ills.remove(crate::effects::FATIGUE);
                }
                Event::Take { by: _, at } => {
                    if let Some(i) = self.drops.iter().position(|d| distance2(d.at, at) < 0.6) {
                        self.drops[i].stack.count -= 1;
                        if self.drops[i].stack.count == 0 {
                            self.drops.remove(i);
                        }
                        self.say("entity.item.pickup", at, 0.2, 2.0);
                    }
                }
            }
        }
    }
    /// `EvokerFangs`: they come up, snap once, and are gone.
    fn snap(&mut self, _: &dyn World) {
        let mut events = Vec::new();
        for i in 0..self.fangs.len() {
            let f = &mut self.fangs[i];
            f.wait -= 1;
            let f = *f;
            if f.wait == -1 {
                self.say("entity.evoker_fangs.attack", f.at, 1.0, 1.0);
            }
            if f.wait == -8 {
                let p = self.player.pos;
                let on = |at: [f64; 3], w: f64| (at[0] - f.at[0]).abs() < 0.45 + w && (at[2] - f.at[2]).abs() < 0.45 + w && (at[1] - f.at[1]).abs() < 1.0;
                if on(p, 0.3) {
                    events.push(Event::Hurt { who: Who::Player, damage: 6.0, from: f.at, by: f.by, ill: None, push: 0.0 });
                }
                for m in self.mobs.iter().filter(|m| m.id != f.by && m.alive() && !matches!(m.species, Species::Vex | Species::Evoker | Species::Vindicator | Species::Pillager) && on(m.at, m.width() as f64 / 2.0)) {
                    events.push(Event::Hurt { who: Who::Mob(m.id), damage: 6.0, from: f.at, by: f.by, ill: None, push: 0.0 });
                }
            }
        }
        self.fangs.retain(|f| f.wait > -22);
        for e in events {
            if let Event::Hurt { who: Who::Player, damage, .. } = e {
                self.harm(damage, Cause::Touch);
            } else if let Event::Hurt { who: Who::Mob(id), damage, by, .. } = e
                && let Some(m) = self.mobs.iter_mut().find(|m| m.id == id)
            {
                m.damage(damage, None, Some(Who::Mob(by)), &mut Vec::new());
            }
        }
    }
    // What ails the player.

    pub fn sicken(&mut self, ill: Ill) {
        match ill {
            Ill::Fire(t) if self.survival => self.fire = self.fire.max(t),
            Ill::Has(e) if self.survival => self.feel(e, 1.0),
            _ => {}
        }
    }

    // Who appears.

    /// `NaturalSpawner`: each class by its own rules wherever it has room, never within 24 blocks of the player.
    pub(super) fn nature(&mut self, land: &mut dyn Land) {
        self.put_away(land.world());
        if !self.wild {
            return;
        }
        for _ in 0..2 {
            self.people(land.world());
        }
        self.dens(land);
        self.wanderers(land.world());
        let mut counts = [0; CAPS.len()];
        for m in self.mobs.iter().filter(|m| !m.is(flag::KEEP | flag::TAME)) {
            if let Some(i) = CAPS.iter().position(|c| c.0 == m.kind().class) {
                counts[i] += 1;
            }
        }
        for (i, (class, cap)) in CAPS.into_iter().enumerate() {
            let rare = class == Class::Creature;
            // Land full of cattle still has its monsters at night.
            let most = if class == Class::Monster { MOST + cap } else { MOST };
            if self.mobs.len() >= most || counts[i] >= cap || class == Class::Monster && !self.survival || rare && !self.ticks.is_multiple_of(400) {
                continue;
            }
            // The game tries once in every column; here a few are tried, more while there are few mobs.
            let tries = if rare { 40 } else if class == Class::Monster { 3 + (cap - counts[i]) / 6 } else { 1 };
            for _ in 0..tries {
                self.pack(land.world(), class, most);
            }
        }
    }
    /// `spawnCategoryForPosition`.
    fn pack(&mut self, w: &dyn World, class: Class, full: usize) {
        let me = self.player.pos;
        let sx = me[0].floor() as i32 + self.random.int(257) - 128;
        let sz = me[2].floor() as i32 + self.random.int(257) - 128;
        let (lo, hi) = w.heights();
        let Some(top) = top(w, sx, sz, hi) else { return };
        let y = lo + self.random.int(top + 2 - lo);
        if w.info(sx, y, sz).is_none_or(|i| i.solid()) {
            return;
        }
        let mut born = 0;
        for _ in 0..3 {
            let (mut x, mut z) = (sx, sz);
            let mut choice: Option<(Species, i32)> = None;
            let mut first = None;
            let mut most = 1 + self.random.int(4);
            let mut i = 0;
            while i < most {
                i += 1;
                x += self.random.int(6) - self.random.int(6);
                z += self.random.int(6) - self.random.int(6);
                let at = [x as f64 + 0.5, y as f64, z as f64 + 0.5];
                let far = distance2(at, me);
                if far <= 24.0 * 24.0 || far > if class == Class::Fish { 64.0f64.powi(2) } else { 128.0f64.powi(2) } {
                    continue;
                }
                let (s, group) = match choice {
                    Some(c) => c,
                    None => {
                        let Some(c) = self.choose(w, class, [x, y, z]) else { break };
                        most = c.1;
                        choice = Some(c);
                        c
                    }
                };
                let _ = group;
                if !self.may(w, s, [x, y, z]) {
                    continue;
                }
                let baby = class == Class::Creature && self.random.int(20) == 0;
                let id = self.appear(w, s, at, baby && !matches!(s.kind().young, mobs::Young::None), first);
                first = first.or(Some(id));
                self.company(w, id);
                born += 1;
                if born >= if matches!(s, Species::Cod | Species::TropicalFish | Species::Wolf) { 8 } else { 4 } || self.mobs.len() >= full {
                    return;
                }
            }
        }
    }
    /// One of those that live in a place, by weight, and how many come at once.
    fn choose(&mut self, w: &dyn World, class: Class, p: [i32; 3]) -> Option<(Species, i32)> {
        // Some buildings have inhabitants of their own, or want none.
        match w.built(p) {
            Some("swamp_hut") if class == Class::Monster => return Some((Species::Witch, 1)),
            Some("swamp_hut") if class == Class::Creature => return Some((Species::Cat, 1)),
            Some("pillager_outpost") if class == Class::Monster => return Some((Species::Pillager, 1)),
            Some("monument") if class == Class::Monster => return Some((Species::Guardian, 2 + self.random.int(3))),
            Some("monument") if matches!(class, Class::Axolotl | Class::Cave) => return None,
            Some("trial_chambers" | "ancient_city") => return None,
            _ => {}
        }
        let Some(pack) = crate::pack::pack() else {
            let all: &[Species] = match class {
                Class::Creature => &Species::ALL[..4],
                Class::Monster => &Species::ALL[4..8],
                _ => return None,
            };
            return Some((all[self.random.int(4) as usize], 4));
        };
        let name = name_of(w.biome(p));
        let biome = pack.biomes.iter().find(|b| b.name == name)?;
        let of = |m: &&(u8, u16, u8, u8)| Species::ALL[m.0 as usize].kind().class == class;
        let whole: i32 = biome.list.iter().filter(of).map(|m| m.1 as i32).sum();
        // Rivers have fewer fish.
        if whole == 0 || class == Class::Fish && name.ends_with("river") && self.random.float() < 0.98 {
            return None;
        }
        let mut n = self.random.int(whole);
        let m = biome.list.iter().filter(of).find(|m| {
            n -= m.1 as i32;
            n < 0
        })?;
        Some((Species::ALL[m.0 as usize], m.2 as i32 + self.random.int(m.3 as i32 - m.2 as i32 + 1)))
    }
    /// `SpawnPlacements.checkSpawnRules` of each, with room for its box.
    fn may(&mut self, w: &dyn World, s: Species, p: [i32; 3]) -> bool {
        use Species as S;
        let [x, y, z] = p;
        let (Some(here), Some(below)) = (w.info(x, y, z), w.info(x, y - 1, z)) else { return false };
        let water = |i: &crate::blocks::Info| i.fluid && !i.lava;
        let k = s.kind();
        let (sky, block) = w.light(x, y, z);
        let bright = sky.max(block) > 8;
        let now = sky.saturating_sub(clock::darkness(self.time as f32, self.weather.light())).max(block);
        let sinks = matches!(k.goes, Goes::Fish | Goes::Squid | Goes::Swim | Goes::Guard) || matches!(s, S::Axolotl | S::Drowned);
        if sinks {
            if !water(here) || w.info(x, y + 1, z).is_none_or(|i| i.solid()) {
                return false;
            }
        } else {
            let stands = below.solid() && !matches!(below.block, "bedrock" | "magma_block") || matches!(s, S::Parrot | S::Ocelot) && below.kind == Kind::Leaves || s == S::PolarBear && below.block == "ice";
            let empty = |i: Option<&crate::blocks::Info>| i.is_some_and(|i| i.boxes.is_empty() && !i.fluid && !i.block.contains("rail") && !matches!(i.block, "sweet_berry_bush" | "powder_snow" | "fire"));
            if !stands || !empty(Some(here)) || !empty(w.info(x, y + 1, z)) {
                return false;
            }
        }
        if !mobs::room(w, s, 1.0, p) {
            return false;
        }
        let ground = below.block;
        // `Monster.isDarkEnoughToSpawn`.
        let mut dark = || block == 0 && sky as i32 <= self.random.int(32) && now as i32 <= self.random.int(8);
        let open = sky == 15;
        let shallow = (SEA - 13..=SEA).contains(&y) && water(below) && w.info(x, y + 1, z).is_some_and(water);
        match s {
            S::Axolotl => tag(s, ground),
            S::Cod | S::Pufferfish | S::Salmon | S::Dolphin | S::Squid => shallow,
            S::TropicalFish => water(below) && w.info(x, y + 1, z).is_some_and(water) && (shallow || name_of(w.biome(p)) == "lush_caves"),
            S::Nautilus => (SEA - 25..=SEA - 5).contains(&y) && water(below) && w.info(x, y + 1, z).is_some_and(water),
            S::GlowSquid => y <= SEA - 33 && sky.max(block) == 0,
            S::Drowned => dark() && water(below) && if name_of(w.biome(p)).ends_with("river") { self.random.int(15) == 0 } else { self.random.int(40) == 0 && y < SEA - 5 },
            S::Guardian => (self.random.int(20) == 0 || !open) && water(below),
            S::Bat => y < SEA + 60 && !open && self.random.int(2) == 0 && now as i32 <= self.random.int(4) && tag(s, ground),
            S::Husk | S::Parched | S::Stray => dark() && open,
            S::Frostbite => dark() && (open || name_of(w.biome(p)) == "ice_caves"),
            S::Slime => {
                if matches!(name_of(w.biome(p)), "swamp" | "mangrove_swamp") && (51..70).contains(&y) {
                    self.random.float() < 0.5 * clock::moon(self.days) && now as i32 <= self.random.int(8)
                } else {
                    self.random.int(10) == 0 && y < 40 && slimes(self.seed, x >> 4, z >> 4)
                }
            }
            S::SulfurCube => true,
            S::Ocelot => self.random.int(3) != 0,
            S::PolarBear if name_of(w.biome(p)).ends_with("frozen_ocean") => bright && ground == "ice",
            S::Turtle => y < SEA + 4 && tag(s, ground) && bright,
            S::Pillager => block <= 8,
            _ if k.class == Class::Monster => dark(),
            _ => tag(s, ground) && bright,
        }
    }
    /// Riders: spiders with skeletons, chickens under small zombies, and the horses of the dead.
    fn company(&mut self, w: &dyn World, id: u32) {
        use Species as S;
        let Some(m) = self.mobs.iter().find(|m| m.id == id) else { return };
        let (s, at, baby) = (m.species, m.at, m.baby());
        let (rides, on) = match s {
            S::Spider if self.random.int(100) == 0 => (Some(S::Skeleton), None),
            S::ZombieHorse => (Some(S::Zombie), None),
            S::ZombieNautilus => (Some(S::Drowned), None),
            S::Zombie | S::Husk | S::ZombieVillager if baby && self.random.int(20) == 0 => (None, Some(S::Chicken)),
            S::Drowned if name_of(w.biome(at.map(|v| v.floor() as i32))).contains("ocean") && self.random.int(20) == 0 => (None, Some(S::ZombieNautilus)),
            _ => (None, None),
        };
        let other = rides.or(on);
        let Some(o) = other else { return };
        let new = self.appear(w, o, at, false, None);
        let (rider, mount) = if rides.is_some() { (new, id) } else { (id, new) };
        for m in &mut self.mobs {
            if m.id == rider {
                m.mount = Some(mount);
            } else if m.id == mount {
                m.rider = Some(rider);
            }
        }
    }

    /// New land is given its animals and the people of its buildings, a column at a time (`spawnMobsForChunkGeneration`).
    fn people(&mut self, w: &dyn World) {
        const SIDE: i32 = NEAR * 2 - 1;
        let i = (self.round % (SIDE * SIDE) as u32) as i32;
        self.round = self.round.wrapping_add(1);
        let me = [self.player.pos[0].floor() as i32 >> 4, self.player.pos[2].floor() as i32 >> 4];
        let (cx, cz) = (me[0] + i % SIDE - (NEAR - 1), me[1] + i / SIDE - (NEAR - 1));
        // Not before the column is there, nor while the land is full.
        if self.mobs.len() > MOST + 30 || w.block(cx * 16, 64, cz * 16).is_none() {
            return;
        }
        if let Some(lines) = self.asleep.remove(&(cx, cz)) {
            for l in lines {
                self.take_mob(w.blocks(), &l);
            }
        }
        let (part, bit) = ((cz & 15) as usize / 4, (cz & 3) * 16 + (cx & 15));
        let known = self.peopled.entry((cx >> 4, cz >> 4)).or_default();
        if known[part] >> bit & 1 != 0 {
            return;
        }
        known[part] |= 1 << bit;
        for d in w.dwellers(cx, cz).to_vec() {
            self.settle(w, &d.what, d.at);
        }
        let mut n = 0;
        // `creature_world_gen_spawn_probability`.
        let likely = match name_of(w.biome([cx * 16 + 8, w.heights().1 - 1, cz * 16 + 8])) {
            "badlands" | "eroded_badlands" => 0.03,
            "wooded_badlands" => 0.04,
            "snowy_plains" | "ice_spikes" => 0.07,
            _ => 0.1,
        };
        while self.random.float() < likely && n < 3 {
            n += 1;
            let (mut x, mut z) = (cx * 16 + self.random.int(16), cz * 16 + self.random.int(16));
            let hi = w.heights().1;
            let Some(y) = top(w, x, z, hi) else { continue };
            let Some((s, count)) = self.choose(w, Class::Creature, [x, y + 1, z]) else { continue };
            let mut first = None;
            for _ in 0..count {
                for _ in 0..4 {
                    let y = top(w, x, z, hi).unwrap_or(0) + 1;
                    if self.may(w, s, [x, y, z]) {
                        let baby = self.random.int(20) == 0 && !matches!(s.kind().young, mobs::Young::None);
                        let id = self.appear(w, s, [x as f64 + 0.5, y as f64, z as f64 + 0.5], baby, first);
                        first = first.or(Some(id));
                        break;
                    }
                    x += self.random.int(5) - self.random.int(5);
                    z += self.random.int(5) - self.random.int(5);
                }
                x += self.random.int(5) - self.random.int(5);
                z += self.random.int(5) - self.random.int(5);
            }
        }
    }
    /// One of those a building came with.
    fn settle(&mut self, w: &dyn World, what: &str, at: [i32; 3]) {
        let mut words = what.split(':');
        let name = words.next().unwrap_or("");
        let Some(s) = Species::by_name(name) else {
            if name == "hive" {
                self.hives.entry(at).or_insert(Hive { bees: 2 + self.random.int(2) as u8, honey: 0, wait: 200 });
            }
            return;
        };
        let words: Vec<&str> = words.collect();
        let id = self.appear(w, s, [at[0] as f64 + 0.5, at[1] as f64, at[2] as f64 + 0.5], words.last() == Some(&"baby"), None);
        let m = self.mobs.iter_mut().find(|m| m.id == id).expect("just born");
        m.set(flag::KEEP, true);
        if matches!(s, Species::Villager | Species::ZombieVillager) {
            if let Some(i) = words.first().and_then(|t| ["plains", "desert", "jungle", "savanna", "snow", "swamp", "taiga"].iter().position(|k| k == t)) {
                m.look = i as u8;
            }
            m.second = words.get(1).and_then(|t| crate::looks::TRADES.iter().position(|k| k == t)).unwrap_or(0) as u8;
        }
        if matches!(s, Species::IronGolem | Species::Cat) {
            m.home = Some(at);
        }
    }
    /// Those far from the player are kept as they would be saved.
    fn put_away(&mut self, w: &dyn World) {
        if !self.ticks.is_multiple_of(40) {
            return;
        }
        let me = [self.player.pos[0], self.player.pos[2]].map(|v| v.floor() as i32 >> 4);
        let mut i = 0;
        while i < self.mobs.len() {
            let m = &self.mobs[i];
            let at = [m.at[0], m.at[2]].map(|v| v.floor() as i32 >> 4);
            if (at[0] - me[0]).abs().max((at[1] - me[1]).abs()) > NEAR && m.alive() && m.mount.is_none() && m.rider.is_none() && m.tie != Some(Tie::Player) {
                let m = self.mobs.swap_remove(i);
                self.asleep.entry((at[0], at[1])).or_default().push(mob_line(&m, w.blocks()));
            } else {
                i += 1;
            }
        }
    }

    /// A spawn egg on a spawner changes who comes out of it.
    pub(super) fn set_lair(&mut self, at: [i32; 3], who: Species) {
        self.lairs.retain(|l| l.at != at);
        self.lairs.push(Lair { at, what: Den::Spawner(who), wait: 20, left: -1, sent: Vec::new() });
    }
    /// Spawners, trials, nests, hearts and shriekers near the player.
    fn dens(&mut self, land: &mut dyn Land) {
        let me = self.player.pos;
        if self.ticks.is_multiple_of(20) {
            let c = [me[0].floor() as i32 >> 4, me[2].floor() as i32 >> 4];
            for cz in c[1] - 2..=c[1] + 2 {
                for cx in c[0] - 2..=c[0] + 2 {
                    for d in land.dwellers(cx, cz) {
                        let what = match d.what.split_once(':') {
                            Some(("spawner", s)) => Species::by_name(s).map(Den::Spawner),
                            Some(("trial", plan)) => Some(Den::Trial(trial(plan))),
                            _ => match d.what.as_str() {
                                "heart" => Some(Den::Heart),
                                "shrieker" => Some(Den::Shrieker),
                                "hive" => Some(Den::Hive),
                                _ => None,
                            },
                        };
                        if let Some(what) = what
                            && !self.lairs.iter().any(|l| l.at == d.at)
                        {
                            self.lairs.push(Lair { at: d.at, what, wait: 20, left: -1, sent: Vec::new() });
                        }
                    }
                }
            }
            // Hives that bees were kept in by the player.
            for (&at, _) in self.hives.iter().filter(|h| distance2(middle(*h.0), me) < 48.0 * 48.0) {
                if !self.lairs.iter().any(|l| l.at == at) {
                    self.lairs.push(Lair { at, what: Den::Hive, wait: 20, left: -1, sent: Vec::new() });
                }
            }
            self.lairs.retain(|l| distance2(middle(l.at), me) < 80.0 * 80.0);
        }
        let mut lairs = std::mem::take(&mut self.lairs);
        lairs.retain_mut(|l| self.den(land, l));
        self.lairs = lairs;
    }
    /// A lair's turn. Returns whether it is still there.
    fn den(&mut self, land: &mut dyn Land, l: &mut Lair) -> bool {
        let [x, y, z] = l.at;
        let Some(info) = land.info(x, y, z) else { return true };
        let block = info.block;
        let near = distance2(middle(l.at), self.player.pos);
        l.wait -= 1;
        match &l.what {
            Den::Spawner(s) => {
                if block != "spawner" {
                    return false;
                }
                // `BaseSpawner`: four at a time while the player is within sixteen blocks, no more than six about it.
                if near > 256.0 || !self.survival {
                    l.wait = l.wait.max(20);
                    return true;
                }
                if self.random.int(4) == 0 {
                    self.dust(Bit::Smoke, middle(l.at), 0.5, 1);
                    self.dust(Bit::Flame, middle(l.at), 0.5, 1);
                }
                if l.wait > 0 {
                    return true;
                }
                l.wait = 200 + self.random.int(600);
                let s = *s;
                for _ in 0..4 {
                    if self.mobs.iter().filter(|m| m.species == s && distance2(m.at, middle(l.at)) < 81.0).count() >= 6 || self.mobs.len() >= MOST {
                        break;
                    }
                    let p = [x + self.random.int(7) - 3, y + self.random.int(3) - 1, z + self.random.int(7) - 3];
                    let (sky, light) = land.light(p[0], p[1], p[2]);
                    if land.info(p[0], p[1] - 1, p[2]).is_some_and(|i| i.solid()) && mobs::room(land.world(), s, 1.0, p) && light as i32 <= 0 && sky < 8 {
                        self.appear(land.world(), s, [p[0] as f64 + 0.5, p[1] as f64, p[2] as f64 + 0.5], false, None);
                        self.dust(Bit::Poof, middle(p), 0.5, 20);
                    }
                }
            }
            Den::Trial(kinds) => {
                if block != "trial_spawner" {
                    return false;
                }
                let me = near < 196.0 && self.survival && !self.dead();
                if l.left < 0 {
                    if me && l.wait <= 0 {
                        l.left = if kinds.contains(&Species::Breeze) { 2 } else { 6 };
                        l.sent.clear();
                        self.say("block.trial_spawner.detect_player", middle(l.at), 1.0, 1.0);
                        self.light_up(land, l.at, "active");
                    }
                    return true;
                }
                let about = l.sent.iter().filter(|id| self.mobs.iter().any(|m| m.id == **id)).count();
                if l.left == 0 {
                    if about == 0 {
                        // Won: it gives its reward and rests for half an hour.
                        self.light_up(land, l.at, "cooldown");
                        let name = ["trial_key", "bread", "cooked_chicken", "golden_carrot"][self.random.int(4) as usize];
                        if let Some(item) = items::by_name(land.blocks(), name) {
                            self.drop(Stack::new(item, 1), [x as f64 + 0.5, y as f64 + 1.1, z as f64 + 0.5]);
                        }
                        self.say("block.trial_spawner.eject_item", middle(l.at), 1.0, 1.0);
                        (l.left, l.wait) = (-1, 36000);
                    }
                    return true;
                }
                if l.wait <= 0 && about < 2 && !kinds.is_empty() {
                    let s = kinds[self.random.int(kinds.len() as i32) as usize];
                    let p = [x + self.random.int(7) - 3, y + self.random.int(3), z + self.random.int(7) - 3];
                    if land.info(p[0], p[1] - 1, p[2]).is_some_and(|i| i.solid()) && mobs::room(land.world(), s, 1.0, p) {
                        let id = self.appear(land.world(), s, [p[0] as f64 + 0.5, p[1] as f64, p[2] as f64 + 0.5], false, None);
                        if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                            m.set(flag::KEEP, true);
                        }
                        l.sent.push(id);
                        l.left -= 1;
                        l.wait = 40;
                        self.say("block.trial_spawner.spawn_mob", middle(l.at), 1.0, 1.0);
                        self.dust(Bit::Flame, middle(p), 0.5, 20);
                        self.dust(Bit::Smoke, middle(p), 0.5, 20);
                    }
                }
            }
            Den::Heart => {
                if block != "creaking_heart" {
                    return false;
                }
                // `CreakingHeartBlockEntity`: at night, with the player within thirty-two blocks.
                let night = clock::darkness(self.time as f32, self.weather.light()) >= 4;
                let mine = l.sent.first().is_some_and(|id| self.mobs.iter().any(|m| m.id == *id));
                if l.wait > 0 || !night || mine || near > 1024.0 || !self.survival {
                    return true;
                }
                l.wait = 20;
                for _ in 0..5 {
                    let (px, pz) = (x + self.random.int(33) - 16, z + self.random.int(33) - 16);
                    let Some(py) = (y - 8..y + 8).rev().find(|&py| land.info(px, py - 1, pz).is_some_and(|i| i.solid()) && mobs::room(land.world(), Species::Creaking, 1.0, [px, py, pz])) else { continue };
                    let id = self.birth(Species::Creaking, [px as f64 + 0.5, py as f64, pz as f64 + 0.5], false);
                    if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                        m.home = Some(l.at);
                    }
                    l.sent = vec![id];
                    self.say("entity.creaking.spawn", middle([px, py, pz]), 1.0, 1.0);
                    break;
                }
            }
            Den::Shrieker => {
                if block != "sculk_shrieker" {
                    return false;
                }
                // Trodden upon, it calls; the third time or so somebody answers.
                let p = self.player.pos;
                let on = p[0].floor() as i32 == x && p[2].floor() as i32 == z && (p[1] - y as f64) < 1.2 && p[1] >= y as f64;
                let moving = self.player.velocity[0].hypot(self.player.velocity[2]) > 0.05 && !self.sneaking && near < 64.0;
                let heard = on || moving && self.random.int(60) == 0;
                if l.wait > 0 || !self.survival || self.dead() || !heard || self.mobs.iter().any(|m| m.species == Species::Warden) {
                    return true;
                }
                l.wait = 200;
                self.warned = (self.warned + 1).min(4);
                self.say("block.sculk_shrieker.shriek", middle(l.at), 2.0, 1.0);
                self.sicken(Ill::new(crate::effects::DARKNESS, 200));
                if self.warned >= 4 {
                    for _ in 0..20 {
                        let q = [x + self.random.int(11) - 5, y + self.random.int(7) - 3, z + self.random.int(11) - 5];
                        if land.info(q[0], q[1] - 1, q[2]).is_some_and(|i| i.solid()) && mobs::room(land.world(), Species::Warden, 1.0, q) {
                            self.warned = 0;
                            let id = self.birth(Species::Warden, [q[0] as f64 + 0.5, q[1] as f64, q[2] as f64 + 0.5], false);
                            if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                                m.count[3] = 134;
                            }
                            break;
                        }
                    }
                } else {
                    self.say(["entity.warden.nearby_close", "entity.warden.nearby_closer", "entity.warden.nearby_closest"][self.warned as usize % 3], middle(l.at), 3.0, 1.0);
                }
            }
            Den::Hive => {
                if !matches!(block, "bee_nest" | "beehive") {
                    // Whoever breaks it has them all about their ears.
                    if let Some(h) = self.hives.remove(&l.at) {
                        for _ in 0..h.bees {
                            let id = self.birth(Species::Bee, middle(l.at), false);
                            if self.survival && let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                                m.struck = Some(Who::Player);
                                m.hurt_at = m.age;
                            }
                        }
                    }
                    return false;
                }
                let day = clock::darkness(self.time as f32, self.weather.light()) < 4 && self.weather.rain < 0.2;
                let Some(h) = self.hives.get_mut(&l.at) else { return true };
                h.wait -= 1;
                if h.wait <= 0 && h.bees > 0 && day {
                    h.bees -= 1;
                    h.wait = 100;
                    let out = [[0, 0, 1], [0, 0, -1], [1, 0, 0], [-1, 0, 0]].map(|d| [x + d[0], y + d[1], z + d[2]]).into_iter().find(|p| land.block(p[0], p[1], p[2]) == Some(0));
                    if let Some(p) = out {
                        let id = self.birth(Species::Bee, middle(p), false);
                        if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                            (m.home, m.count[3]) = (Some(l.at), 400);
                        }
                        self.say("block.beehive.exit", middle(l.at), 1.0, 1.0);
                    } else if let Some(h) = self.hives.get_mut(&l.at) {
                        h.bees += 1;
                    }
                }
            }
        }
        true
    }
    /// Shows how much honey a hive holds.
    pub(super) fn sweeten(&mut self, land: &mut dyn Land, at: [i32; 3], honey: u8) {
        if let Some(id) = land.block(at[0], at[1], at[2])
            && let Some(new) = land.blocks().alter(id, &[("honey_level", ["0", "1", "2", "3", "4", "5"][honey.min(5) as usize])])
        {
            self.change(land, at, new);
        }
    }
    /// `BeehiveBlockEntity.emptyAllLivingFromHive`: all of them come out, at the player if they are angry.
    pub(super) fn rouse(&mut self, at: [i32; 3], angry: bool) {
        let Some(h) = self.hives.get_mut(&at) else { return };
        let bees = std::mem::take(&mut h.bees);
        for _ in 0..bees {
            let id = self.birth(Species::Bee, middle([at[0], at[1] + 1, at[2]]), false);
            if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                (m.home, m.count[3]) = (Some(at), 400);
                if angry && self.survival {
                    (m.foe, m.angry_at, m.anger) = (Some(Who::Player), Some(Who::Player), 400 + m.random.int(381));
                }
            }
        }
    }
    fn light_up(&mut self, land: &mut dyn Land, at: [i32; 3], state: &str) {
        if let Some(id) = land.block(at[0], at[1], at[2])
            && let Some(new) = land.blocks().alter(id, &[("trial_spawner_state", state)])
        {
            self.change(land, at, new);
        }
    }

    /// Those that come by themselves: phantoms, traders, patrols, cats, and the horses that lightning brings.
    fn wanderers(&mut self, w: &dyn World) {
        if crate::pack::pack().is_none() {
            return;
        }
        let me = self.player.pos;
        self.awake += 1;
        let night = clock::darkness(self.time as f32, self.weather.light()) >= 5;
        let p = me.map(|v| v.floor() as i32);
        // `PhantomSpawner`.
        self.waits[0] -= 1;
        if self.waits[0] <= 0 {
            self.waits[0] = (60 + self.random.int(60)) * 20;
            let sleepless = self.awake > 72000 && self.random.int(self.awake) >= 72000;
            if night && self.survival && !self.dead() && me[1] >= 63.0 && w.light(p[0], p[1] + 1, p[2]).0 == 15 && sleepless {
                let at = [p[0] - 10 + self.random.int(21), p[1] + 20 + self.random.int(15), p[2] - 10 + self.random.int(21)];
                if w.block(at[0], at[1], at[2]) == Some(0) {
                    for _ in 0..1 + self.random.int(3) {
                        let id = self.birth(Species::Phantom, middle(at), false);
                        if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                            m.home = Some([at[0], at[1] + 5, at[2]]);
                        }
                    }
                }
            }
        }
        // `WanderingTraderSpawner`: once a day, ever likelier.
        self.waits[1] -= 1;
        if self.waits[1] <= 0 {
            self.waits[1] = 24000;
            self.luck = (self.luck + 25).clamp(25, 75);
            if self.random.int(100) <= self.luck && self.random.int(4) == 0 && !self.mobs.iter().any(|m| m.species == Species::WanderingTrader) && let Some(at) = self.beside(w, 48) {
                self.luck = 25;
                let trader = self.appear(w, Species::WanderingTrader, at, false, None);
                let to = self.sites.all.iter().find(|s| s.1 == Site::Bell).map_or(p, |s| s.0);
                if let Some(m) = self.mobs.iter_mut().find(|m| m.id == trader) {
                    (m.mark, m.home) = (Some(to), Some(to));
                }
                for d in [2.0, -2.0] {
                    let llama = self.appear(w, Species::TraderLlama, [at[0] + d, at[1], at[2] + 1.0], false, None);
                    if let Some(m) = self.mobs.iter_mut().find(|m| m.id == llama) {
                        m.owner = Some(trader);
                    }
                }
            }
        }
        // `PatrolSpawner`: from the fifth day on.
        self.waits[2] -= 1;
        if self.waits[2] <= 0 {
            self.waits[2] = 12000 + self.random.int(1200);
            if self.days >= 5 && !night && self.survival && name_of(w.biome(p)) != "mushroom_fields" && self.random.int(5) == 0 && let Some(at) = self.beside(w, 40) {
                for i in 0..2 + self.random.int(3) {
                    let id = self.appear(w, Species::Pillager, [at[0] + (i % 2) as f64, at[1], at[2] + (i / 2) as f64], false, None);
                    // `PatrollingMonster.finalizeSpawn`: the first leads the others.
                    if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                        m.set(flag::PATROLS, true);
                        m.color = (i == 0) as u8;
                        if i == 0 {
                            m.mark = Some([p[0] - 500 + m.random.int(1000), p[1], p[2] - 500 + m.random.int(1000)]);
                        }
                    }
                }
            }
        }
        // `CatSpawner`: where there are people.
        self.waits[3] -= 1;
        if self.waits[3] <= 0 {
            self.waits[3] = 1200;
            let near = |m: &&Mob| distance2(m.at, me) < 48.0 * 48.0;
            let people = self.mobs.iter().filter(near).filter(|m| m.species == Species::Villager).count();
            let cats = self.mobs.iter().filter(near).filter(|m| m.species == Species::Cat).count();
            if people >= 5 && cats < 5 && let Some(at) = self.beside(w, 20) {
                self.appear(w, Species::Cat, at, false, None);
            }
        }
        // One lightning in a hundred is a trap.
        if self.weather.flash == 6 && self.random.int(100) == 0 && self.survival && let Some(at) = self.beside(w, 32) {
            for i in 0..4 {
                let horse = self.appear(w, Species::SkeletonHorse, [at[0] + (i % 2) as f64 * 1.5, at[1], at[2] + (i / 2) as f64 * 1.5], false, None);
                let rider = self.appear(w, Species::Skeleton, at, false, None);
                for m in &mut self.mobs {
                    if m.id == rider {
                        m.mount = Some(horse);
                    } else if m.id == horse {
                        m.rider = Some(rider);
                        m.set(flag::KEEP, true);
                    }
                }
            }
        }
    }
    /// A place under the open sky some way from the player.
    fn beside(&mut self, w: &dyn World, far: i32) -> Option<[f64; 3]> {
        let me = self.player.pos.map(|v| v.floor() as i32);
        (0..10).find_map(|_| {
            let (x, z) = (me[0] + self.random.int(far * 2 + 1) - far, me[2] + self.random.int(far * 2 + 1) - far);
            let y = top(w, x, z, w.heights().1)? + 1;
            let ok = (x - me[0]).abs().max((z - me[2]).abs()) > far / 3 && w.info(x, y - 1, z).is_some_and(|i| i.solid()) && w.info(x, y, z).is_some_and(|i| i.boxes.is_empty() && !i.fluid);
            ok.then_some([x as f64 + 0.5, y as f64, z as f64 + 0.5])
        })
    }

    /// Takes up a mob as `mob_line` wrote it.
    pub(super) fn take_mob(&mut self, blocks: &Blocks, line: &str) -> Option<()> {
        let words: Vec<&str> = line.split(' ').collect();
        let n = |i: usize| words.get(i).and_then(|w| w.parse::<f64>().ok()).filter(|v| v.is_finite());
        let s = Species::by_name(words.first()?)?;
        self.birth(s, [n(1)?, n(2)?, n(3)?], false);
        let m = self.mobs.last_mut()?;
        (m.yaw, m.health) = (n(4)? as f32, n(5)? as f32);
        (m.body_yaw, m.head_yaw) = (m.yaw, m.yaw);
        (m.growth, m.color) = (n(6)? as i32, n(7)? as u8);
        let Some(look) = n(9) else {
            // Up to 0.6 the wool had five colours of its own.
            m.color = [0, 8, 7, 12, 6][m.color as usize % 5];
            m.set(flag::SHORN, n(8)? != 0.0);
            return Some(());
        };
        m.flags = n(8)? as u64 & flag::KEPT;
        // Only those that were told to sit still do.
        if !m.is(flag::TAME) {
            m.set(flag::SIT, false);
        }
        (m.look, m.second) = (look as u8, n(10)? as u8);
        if matches!(s, Species::Slime | Species::SulfurCube) {
            grow(m, n(11)? as i32);
            m.health = n(5)? as f32;
        } else {
            m.size = n(11)? as i32;
        }
        (m.most, m.pace) = (n(12)? as f32, n(13)? as f32);
        if n(14)? != 0.0 {
            m.home = Some([n(15)? as i32, n(16)? as i32, n(17)? as i32]);
        }
        m.held = words.get(18).filter(|w| **w != "-").and_then(|w| Thing::named(w));
        m.carries = words.get(19).filter(|w| **w != "-").and_then(|w| blocks.state(w)).unwrap_or(0);
        m.deals = words.get(20).filter(|w| !w.starts_with('+')).and_then(|w| crate::deals::Deals::read(w, blocks)).map(Box::new);
        words.iter().filter_map(|w| w.strip_prefix('+')).for_each(|w| take_more(m, w, blocks));
        let id = m.id;
        self.next_id = self.next_id.max(id);
        // An older game gave no numbers: then two may have got the same.
        if self.mobs.iter().filter(|m| m.id == id).count() > 1 {
            self.next_id += 1;
            let new = self.next_id;
            self.mobs.last_mut()?.id = new;
        }
        Some(())
    }
}
/// A mob as a line of the saved game, without the first word.
pub(super) fn mob_line(m: &Mob, blocks: &Blocks) -> String {
    let h = m.home.unwrap_or_default();
    let round = |v: f64| (v * 100.0).round() / 100.0;
    format!(
        "{} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}{}{}",
        m.species.name(), round(m.at[0]), (m.at[1] * 1000.0).round() / 1000.0, round(m.at[2]), m.yaw.round(), m.health, m.growth, m.color, m.flags & flag::KEPT, m.look, m.second, m.size, m.most, m.pace,
        m.home.is_some() as u8, h[0], h[1], h[2], m.held.map_or("-", Thing::name), if m.carries == 0 { "-" } else { &blocks.names[m.carries as usize] },
        m.deals.as_ref().map_or(String::new(), |d| format!(" {}", d.write(blocks))),
        more_of(m, blocks)
    )
}
/// What few mobs have: a word each, that begins with a sign no other word has.
fn more_of(m: &Mob, blocks: &Blocks) -> String {
    let mut o = format!(" +id={}", m.id);
    let mut word = |k: &str, v: String| {
        if !v.is_empty() {
            o += &format!(" +{k}={v}");
        }
    };
    let name = Stack::default().with(|e| e.name = m.name.clone());
    word("name", crate::extra::text(blocks, name.more));
    for (k, s) in [("saddle", &m.saddle), ("gear", &m.gear)] {
        if !s.empty() {
            word(k, crate::extra::write(blocks, s));
        }
    }
    if let Some(t) = m.tie {
        word("tie", leads::word(Some(t)));
    }
    if riding::bears(m.species) {
        word("ride", format!("{},{}", m.temper, m.spring));
    }
    word("ills", m.ills.text());
    if let Some(id) = m.mount {
        word("on", id.to_string());
    }
    if m.rider == Some(craft::PLAYER) {
        word("me", "1".into());
    }
    for (i, w) in m.wears.iter().enumerate().filter(|w| !w.1.empty()) {
        word(["head", "chest", "legs", "feet"][i], crate::extra::write(blocks, w));
    }
    o
}
/// Places are counted by four chunks to a side.
fn region(at: [f64; 3]) -> (i32, i32) {
    ((at[0] / 64.0).floor() as i32, (at[2] / 64.0).floor() as i32)
}
fn take_more(m: &mut Mob, word: &str, blocks: &Blocks) {
    let Some((k, v)) = word.split_once('=') else { return };
    match k {
        "id" => m.id = v.parse().unwrap_or(m.id),
        "name" => m.name = crate::extra::parse(blocks, v).get().name.clone(),
        "saddle" => m.saddle = crate::extra::read(blocks, v).unwrap_or_default(),
        "gear" => m.gear = crate::extra::read(blocks, v).unwrap_or_default(),
        "tie" => m.tie = leads::tie_of(v),
        "ride" => {
            let mut p = v.split(',');
            m.temper = p.next().and_then(|v| v.parse().ok()).unwrap_or(0);
            m.spring = p.next().and_then(|v| v.parse().ok()).unwrap_or(0.5);
        }
        "ills" => m.ills = crate::effects::Effects::read(v),
        "on" => m.mount = v.parse().ok(),
        "me" => m.rider = Some(craft::PLAYER),
        "head" | "chest" | "legs" | "feet" => m.wears[["head", "chest", "legs", "feet"].iter().position(|p| *p == k).unwrap_or(0)] = crate::extra::read(blocks, v).unwrap_or_default(),
        _ => {}
    }
}
/// The highest block of a place that is not air.
fn top(w: &dyn World, x: i32, z: i32, hi: i32) -> Option<i32> {
    w.block(x, 0, z)?;
    (w.heights().0..hi).rev().find(|&y| w.block(x, y, z) != Some(0))
}
/// What the plans of trial chambers send.
fn trial(plan: &str) -> Vec<Species> {
    use Species as S;
    let has = |w: &str| plan.contains(w);
    if has("breeze") { vec![S::Breeze] } else if has("zombie") && !has("baby") { vec![S::Zombie] } else if has("husk") { vec![S::Husk] } else if has("cave_spider") { vec![S::CaveSpider] } else if has("spider") { vec![S::Spider] } else if has("silverfish") { vec![S::Silverfish] } else if has("slime") { vec![S::Slime] } else if has("stray") { vec![S::Stray] } else if has("poison_skeleton") || has("bogged") { vec![S::Bogged] } else if has("skeleton") { vec![S::Skeleton] } else { vec![S::Zombie] }
}
/// `WorldgenRandom.seedSlimeChunk`: one column in ten.
fn slimes(seed: i64, x: i32, z: i32) -> bool {
    let s = seed.wrapping_add((x.wrapping_mul(x).wrapping_mul(4_987_142)) as i64).wrapping_add(x.wrapping_mul(5_947_611) as i64).wrapping_add((z.wrapping_mul(z)) as i64 * 4_392_871).wrapping_add(z.wrapping_mul(389_711) as i64) ^ 987_234_911;
    // One step of Java's own generator, asked for ten.
    let s = (s ^ 0x5_DEEC_E66D) & ((1 << 48) - 1);
    let s = s.wrapping_mul(0x5_DEEC_E66D).wrapping_add(0xB) & ((1 << 48) - 1);
    ((s >> 17) as i32) % 10 == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::tests::Field;

    fn sim() -> (Sim, Field) {
        let mut s = Sim::new([0.5, 64.0, 0.5], 0.0);
        (s.survival, s.wild) = (true, false);
        (s, Field::new())
    }
    fn run(s: &mut Sim, w: &mut Field, ticks: usize) {
        for _ in 0..ticks {
            s.tick(w, &Input::default(), &Act::default());
        }
    }
    #[test]
    fn a_big_slime_comes_apart_and_the_smallest_do_not() {
        let (mut s, mut w) = sim();
        s.survival = false;
        let id = s.birth(Species::Slime, [6.5, 64.0, 0.5], false);
        grow(s.mobs.iter_mut().find(|m| m.id == id).unwrap(), 2);
        // Killed by the player, as it mostly is.
        s.mobs[0].damage(50.0, Some([4.5, 64.0, 0.5]), Some(Who::Player), &mut Vec::new());
        run(&mut s, &mut w, 30);
        assert!((2..=4).contains(&s.mobs.len()) && s.mobs.iter().all(|m| m.size == 1), "{}", s.mobs.len());
        s.mobs.iter_mut().for_each(|m| m.health = 0.0);
        run(&mut s, &mut w, 30);
        assert!(s.mobs.is_empty());
    }
    #[test]
    fn a_sulfur_cube_leaves_two_young_ones_that_grow_up() {
        let (mut s, mut w) = sim();
        s.survival = false;
        s.birth(Species::SulfurCube, [6.5, 64.0, 0.5], false);
        grow(&mut s.mobs[0], 2);
        s.mobs[0].damage(50.0, Some([4.5, 64.0, 0.5]), Some(Who::Player), &mut Vec::new());
        run(&mut s, &mut w, 30);
        assert!(s.mobs.len() == 2 && s.mobs.iter().all(|m| m.size == 1 && m.baby()));
        s.mobs[0].growth = -2;
        run(&mut s, &mut w, 4);
        assert_eq!([s.mobs[0].size, s.mobs[1].size], [2, 1]);
    }
    #[test]
    fn whoever_is_struck_by_another_strikes_back() {
        let (mut s, mut w) = sim();
        let golem = s.birth(Species::IronGolem, [6.5, 64.0, 0.5], false);
        s.birth(Species::Zombie, [9.5, 64.0, 0.5], false);
        s.mobs[1].fire = -100000;
        s.time = 14000;
        run(&mut s, &mut w, 300);
        assert_eq!(s.mobs.iter().map(|m| m.id).collect::<Vec<_>>(), [golem]);
    }
    #[test]
    fn poison_never_kills_and_wears_off() {
        let (mut s, mut w) = sim();
        (s.health, s.needs.food) = (4.0, 10);
        s.sicken(Ill::new(crate::effects::POISON, 300));
        run(&mut s, &mut w, 290);
        assert_eq!(s.health, 1.0);
        run(&mut s, &mut w, 20);
        assert!(s.ills.is_empty());
    }
    #[test]
    fn seeds_make_a_parrot_ones_own() {
        let (mut s, mut w) = sim();
        s.birth(Species::Parrot, [0.5, 64.0, 2.5], false);
        s.player.pitch = 0.5;
        s.inventory.slots[0] = Stack::new(Thing::named("wheat_seeds").unwrap().id(), 64);
        for _ in 0..60 {
            if s.mobs[0].is(flag::TAME) {
                break;
            }
            let at = s.mobs[0].at;
            s.player.yaw = (-(at[0] - 0.5) as f32).atan2((at[2] - 0.5) as f32);
            s.player.pitch = (1.2f32 / ((at[0] - 0.5).hypot(at[2] - 0.5) as f32)).atan();
            s.tick(&mut w, &Input::default(), &Act { use_: true, use_now: true, ..Default::default() });
            s.tick(&mut w, &Input::default(), &Act::default());
            s.mobs[0].at = [0.5, 64.0, 2.5];
        }
        assert!(s.mobs[0].is(flag::TAME) && s.inventory.hand().count < 64);
    }
    /// `WorldgenRandom.seedSlimeChunk(x, z, seed, 987234911).nextInt(10)`, against Java's own `Random`.
    #[test]
    fn one_column_in_ten_has_slimes() {
        let n = (0..100).flat_map(|x| (0..100).map(move |z| (x, z))).filter(|c| slimes(960, c.0, c.1)).count();
        assert!((900..1100).contains(&n), "{n}");
    }
}
