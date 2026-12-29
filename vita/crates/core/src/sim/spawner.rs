//! Who appears by himself: `NaturalSpawner` in every column around the player, the animals new land comes with, and the
//! game's `CustomSpawner`s for phantoms, patrols, cats, the wandering trader and sieges.
use super::wild::{name_of, slimes};
use super::*;
use crate::format::NOWHERE;
use crate::blocks::{Info, SEA};
use crate::mobs::goals::Site;
use crate::mobs::{Class, Goes, Young, flag};

/// `MobCategory`: how many of each there may be around a player who has 17 columns to each side loaded.
const CAPS: [(Class, usize); 7] = [(Class::Monster, 70), (Class::Creature, 10), (Class::Ambient, 15), (Class::Axolotl, 5), (Class::Cave, 5), (Class::Water, 5), (Class::Fish, 20)];
/// The game tries in every column in every tick, two hundred of them. Here it is so many, picked at random: what
/// there is room for takes a few seconds longer to come.
const COLUMNS: i32 = 48;
/// No more than these together, whatever happens. The game has no such number.
pub(super) const MOST: usize = 260;

/// `VillageSiege`: zombies that come over a village at midnight, one night in ten.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Siege {
    left: i32,
    wait: i32,
    at: [i32; 3],
}

/// `isFaceSturdy(UP)` with the whole of its top, and too dark to keep mobs off (`BlockBehaviour.isValidSpawn`).
fn carries(i: &Info) -> bool {
    let whole = i.solid() || i.block == "soul_sand" || i.boxes.iter().any(|b| b[0] <= 0.0 && b[2] <= 0.0 && b[3] >= 1.0 && b[5] >= 1.0 && b[4] == 1.0);
    whole && i.glow < 14 && i.kind != Kind::Leaves && !matches!(i.block, "bedrock" | "magma_block" | "ice" | "frosted_ice" | "barrier" | "piston_head" | "moving_piston") && !i.block.ends_with("glass")
}
/// `NaturalSpawner.isValidEmptySpawnBlock`.
fn empty(i: Option<&Info>) -> bool {
    i.is_some_and(|i| !i.solid() && !i.fluid && !i.wet && !i.block.ends_with("rail") && !matches!(i.block, "sweet_berry_bush" | "powder_snow" | "fire" | "soul_fire" | "wither_rose" | "cactus" | "lava" | "campfire" | "soul_campfire" | "redstone_wire" | "lever" | "tripwire_hook") && !i.block.ends_with("_button") && !i.block.ends_with("pressure_plate") && !i.block.ends_with("redstone_torch"))
}
fn is_water(i: &Info) -> bool {
    i.fluid && !i.lava || i.wet
}
/// `Heightmap.Types.WORLD_SURFACE`: the first place over all that is not air.
pub(super) fn surface(w: &dyn World, x: i32, z: i32) -> Option<i32> {
    let mut y = w.top(x, z)?;
    while y > w.heights().0 && w.block(x, y - 1, z) == Some(0) {
        y -= 1;
    }
    Some(y)
}
/// `MOTION_BLOCKING_NO_LEAVES`: over the ground or the water under the trees. `leaves`: with them, `MOTION_BLOCKING`.
fn ground(w: &dyn World, x: i32, z: i32, leaves: bool) -> Option<i32> {
    let mut y = surface(w, x, z)?;
    while y > w.heights().0 && w.info(x, y - 1, z).is_some_and(|i| i.block == "snow" || i.boxes.is_empty() && !i.fluid && !i.wet || !leaves && i.kind == Kind::Leaves) {
        y -= 1;
    }
    Some(y)
}
/// `Mob.getMaxSpawnClusterSize`.
fn cluster(s: Species) -> usize {
    use Species as S;
    match s {
        S::Cod | S::TropicalFish | S::Pufferfish | S::Wolf => 8,
        S::Horse | S::Donkey | S::Mule | S::SkeletonHorse | S::ZombieHorse | S::Camel | S::Llama | S::TraderLlama => 6,
        S::Salmon => 5,
        S::Pillager => 1,
        _ => 4,
    }
}

impl Sim {
    /// `ServerChunkCache.tickChunks` and `ServerLevel.tickCustomSpawners`.
    pub(super) fn spawn_naturally(&mut self, w: &dyn World) {
        let counts = self.count_by_category();
        // Those that stay, animals, get a chance only every twenty seconds.
        let persistent = self.ticks.is_multiple_of(400);
        let part = self.density as usize;
        let caps = CAPS.map(|c| (c.0, (c.1 * part).div_ceil(100)));
        let mut open: Vec<(Class, usize)> = caps.iter().zip(counts).filter(|(c, n)| *n < c.1 && (persistent || c.0 != Class::Creature)).map(|(c, n)| (c.0, c.1 - n)).collect();
        if open.is_empty() {
            return;
        }
        let me = self.player.pos;
        let c = [me[0], me[2]].map(|v| (v.floor() as i32) >> 4);
        let all = open.iter().any(|o| o.0 == Class::Creature);
        for i in 0..if all { 289 } else { COLUMNS } {
            let (x, z) = if all { (i % 17 - 8, i / 17 - 8) } else { (self.random.int(17) - 8, self.random.int(17) - 8) };
            let (x, z) = (c[0] + x, c[1] + z);
            // `playerIsCloseEnoughForSpawning`.
            if ((x * 16 + 8) as f64 - me[0]).powi(2) + ((z * 16 + 8) as f64 - me[2]).powi(2) >= 16384.0 {
                continue;
            }
            // The game picks a place anew for each category; only the height is another here, for it costs the least.
            let (sx, sz) = (x * 16 + self.random.int(16), z * 16 + self.random.int(16));
            let Some(top) = surface(w, sx, sz) else { continue };
            for o in &mut open {
                if o.1 == 0 || self.mobs.len() >= MOST || all && i >= COLUMNS && o.0 != Class::Creature {
                    continue;
                }
                let lo = w.heights().0;
                let y = lo + self.random.int(top - lo + 1);
                o.1 = o.1.saturating_sub(self.spawn_at(w, o.0, [sx, y, sz]));
            }
        }
    }
    /// `NaturalSpawner.createState`: all but those that will never go.
    pub fn count_by_category(&self) -> [usize; CAPS.len()] {
        let mut counts = [0; CAPS.len()];
        for m in self.mobs.iter().filter(|m| m.alive() && !m.stays()) {
            if let Some(i) = CAPS.iter().position(|c| c.0 == m.kind().class) {
                counts[i] += 1;
            }
        }
        counts
    }
    /// `spawnCategoryForPosition`: three groups about a place. How many came.
    fn spawn_at(&mut self, w: &dyn World, class: Class, start: [i32; 3]) -> usize {
        let [sx, y, sz] = start;
        if y <= w.heights().0 || w.info(sx, y, sz).is_none_or(|i| i.solid()) {
            return 0;
        }
        let me = self.player.pos;
        let despawn = if class == Class::Fish { 64.0f64 } else { 128.0 };
        let mut born = 0;
        for _ in 0..3 {
            let (mut x, mut z) = (sx, sz);
            let mut kind = None;
            let (mut first, mut group) = (None, 0);
            let mut most = (self.random.float() * 4.0).ceil() as i32;
            let mut i = 0;
            while i < most {
                i += 1;
                x += self.random.int(6) - self.random.int(6);
                z += self.random.int(6) - self.random.int(6);
                let at = [x as f64 + 0.5, y as f64, z as f64 + 0.5];
                let far = distance2(at, me);
                // `isRightDistanceToPlayerAndSpawnPoint`.
                if far <= 576.0 || distance2(at, self.home) < 576.0 || class != Class::Creature && far > despawn * despawn {
                    continue;
                }
                let s = match kind {
                    Some(s) => s,
                    None => {
                        let Some((s, count)) = self.kind_for(w, class, [x, y, z]) else { break };
                        (kind, most) = (Some(s), count);
                        s
                    }
                };
                if !self.may_spawn(w, s, [x, y, z]) || self.crowded(s, at) {
                    continue;
                }
                let baby = self.random.float() <= little(s, group);
                let id = self.appear(w, s, at, baby, first);
                (first, group) = (first.or(Some(id)), group + 1);
                self.company(w, id);
                born += 1;
                if born >= cluster(s) || self.mobs.len() >= MOST {
                    return born;
                }
                // `TropicalFish.isMaxGroupSizeReached`: those of a pattern of their own keep to themselves.
                if s == Species::TropicalFish && self.random.float() >= 0.9 {
                    break;
                }
            }
        }
        born
    }
    /// `EntityGetter.isUnobstructed`: nobody stands there already.
    fn crowded(&self, s: Species, at: [f64; 3]) -> bool {
        let (r, h) = (s.kind().width as f64 / 2.0, s.kind().height as f64);
        self.mobs.iter().any(|m| {
            let b = m.bounds(0.0);
            at[0] + r > b[0] && at[0] - r < b[3] && at[1] + h > b[1] && at[1] < b[4] && at[2] + r > b[2] && at[2] - r < b[5]
        })
    }
    /// `getRandomSpawnMobAt`: one of those that live in a place, by weight, and how many come at once.
    fn kind_for(&mut self, w: &dyn World, class: Class, p: [i32; 3]) -> Option<(Species, i32)> {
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
        let biome = w.biome(p);
        if biome == NOWHERE {
            return None;
        }
        let name = name_of(biome);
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
    /// `SpawnPlacements.isSpawnPositionOk` and `checkSpawnRules` of each kind, with room for its box.
    pub(super) fn may_spawn(&mut self, w: &dyn World, s: Species, p: [i32; 3]) -> bool {
        use Species as S;
        let [x, y, z] = p;
        let (Some(here), Some(below), over) = (w.info(x, y, z), w.info(x, y - 1, z), w.info(x, y + 1, z)) else { return false };
        let k = s.kind();
        let sinks = matches!(k.goes, Goes::Fish | Goes::Squid | Goes::Swim | Goes::Guard) || matches!(s, S::Axolotl | S::Drowned);
        if sinks {
            if !is_water(here) || over.is_none_or(|i| i.solid()) {
                return false;
            }
        } else if !matches!(s, S::Fox | S::Panda | S::TraderLlama) {
            let stands = carries(below) || matches!(s, S::Parrot | S::Ocelot) && below.kind == Kind::Leaves || s == S::PolarBear && below.block == "ice";
            if !stands || !empty(Some(here)) || !empty(over) {
                return false;
            }
        }
        if !mobs::room(w, s, 1.0, p) {
            return false;
        }
        let on = below.block;
        let biome = name_of(w.biome(p));
        let (sky, block) = w.light(x, y, z);
        let bright = sky.max(block) > 8;
        // `isDarkEnoughToSpawn`; a thunderstorm is as dark as it gets.
        let dimmed = |by: u8| sky.saturating_sub(by).max(block) as i32;
        let now = dimmed(clock::darkness(self.time as f32, self.weather.light()));
        let least = if self.weather.thundering && self.weather.raining { dimmed(10) } else { now };
        let mut dark = || sky as i32 <= self.random.int(32) && block == 0 && least <= self.random.int(8);
        let open = sky == 15;
        let deep = is_water(below) && over.is_some_and(|i| i.fluid && !i.lava);
        let shallow = (SEA - 13..=SEA).contains(&y) && deep;
        match s {
            S::Axolotl => mobs_like(s, on),
            S::Cod | S::Pufferfish | S::Salmon | S::Dolphin | S::Squid => shallow,
            S::TropicalFish => deep && (shallow || biome == "lush_caves"),
            S::Nautilus => (SEA - 25..=SEA - 5).contains(&y) && deep,
            S::GlowSquid => y <= SEA - 33 && sky.max(block) == 0 && here.fluid,
            S::Drowned => dark() && is_water(below) && if biome.ends_with("river") { self.random.int(15) == 0 } else { self.random.int(40) == 0 && y < SEA - 5 },
            S::Guardian => (self.random.int(20) == 0 || !open) && is_water(below),
            S::Bat => surface(w, x, z).is_some_and(|t| y < t) && self.random.int(2) == 0 && now <= self.random.int(4) && mobs_like(s, on),
            S::Husk | S::Parched => dark() && open,
            // `checkColdVariantSpawnRules`: powder snow over them does not count.
            S::Frostbite | S::Stray => {
                let mut top = y + 1;
                while w.info(x, top, z).is_some_and(|i| i.block == "powder_snow") {
                    top += 1;
                }
                dark() && (biome == "ice_caves" || w.light(x, top - 1, z).0 == 15 || top > y + 1 && w.light(x, top, z).0 == 15)
            }
            S::Slime => {
                let marsh = matches!(biome, "swamp" | "mangrove_swamp") && (51..70).contains(&y);
                marsh && self.random.float() < 0.5 * clock::moon(self.days) && now <= self.random.int(8) || self.random.int(10) == 0 && y < 40 && slimes(self.seed, x >> 4, z >> 4)
            }
            S::SulfurCube => true,
            S::Ocelot => self.random.int(3) != 0 && y >= SEA && (on == "grass_block" || below.kind == Kind::Leaves),
            S::PolarBear if biome.ends_with("frozen_ocean") => bright && on == "ice",
            S::Turtle => y < SEA + 4 && mobs_like(s, on) && bright,
            S::Pillager => block <= 8,
            _ if k.class == Class::Monster => dark(),
            _ => mobs_like(s, on) && bright,
        }
    }
    /// Riders: spiders with skeletons, chickens under small zombies, and the horses of the dead.
    fn company(&mut self, w: &dyn World, id: u32) {
        use Species as S;
        let Some(m) = self.mobs.iter().find(|m| m.id == id) else { return };
        let (s, at, baby) = (m.species, m.at, m.baby());
        let armed = m.holds("trident");
        let river = name_of(w.biome(at.map(|v| v.floor() as i32))).ends_with("river");
        let small = baby && s.zombie();
        if small && self.random.int(20) == 0 {
            // `Zombie.finalizeSpawn`: it takes a chicken that is there already.
            let near = |c: &&mut Mob| c.species == S::Chicken && c.alive() && c.rider.is_none() && (0..3).all(|i| (c.at[i] - at[i]).abs() < [5.4, 3.7, 5.4][i]);
            if let Some(c) = self.mobs.iter_mut().find(near) {
                c.rider = Some(id);
                let on = c.id;
                self.mobs.iter_mut().filter(|m| m.id == id).for_each(|m| m.mount = Some(on));
            }
            return;
        }
        let (rides, on) = match s {
            S::Spider if self.random.int(100) == 0 => (Some(S::Skeleton), None),
            S::ZombieHorse => (Some(S::Zombie), None),
            _ if small && self.random.int(20) == 0 => (None, Some(S::Chicken)),
            S::Drowned if armed && !baby && !river && self.random.int(2) == 0 => (None, Some(S::ZombieNautilus)),
            _ => (None, None),
        };
        let other = rides.or(on);
        let Some(o) = other else { return };
        let new = self.appear(w, o, at, false, None);
        let (rider, mount) = if rides.is_some() { (new, id) } else { (id, new) };
        for m in &mut self.mobs {
            if m.id == rider {
                m.mount = Some(mount);
                if s == S::ZombieHorse {
                    m.arm_with("iron_spear");
                }
            } else if m.id == mount {
                m.rider = Some(rider);
            }
        }
    }

    /// `spawnMobsForChunkGeneration`: the animals a new column comes with.
    pub(super) fn spawn_for_new_column(&mut self, w: &dyn World, cx: i32, cz: i32) {
        // `creature_world_gen_spawn_probability`.
        let likely = match name_of(w.biome([cx * 16, w.heights().1 - 1, cz * 16])) {
            "badlands" | "eroded_badlands" => 0.03,
            "wooded_badlands" => 0.04,
            "snowy_plains" | "ice_spikes" => 0.07,
            _ => 0.1,
        };
        let (xo, zo) = (cx * 16, cz * 16);
        while self.random.float() < likely {
            if self.random.int(100) >= self.density as i32 {
                continue;
            }
            let Some((s, count)) = self.kind_for(w, Class::Creature, [xo, w.heights().1 - 1, zo]) else { return };
            let start = [xo + self.random.int(16), zo + self.random.int(16)];
            let [mut x, mut z] = start;
            let (mut first, mut group) = (None, 0);
            for _ in 0..count {
                for _ in 0..4 {
                    let Some(y) = ground(w, x, z, matches!(s, Species::Parrot | Species::Ocelot)) else { return };
                    let here = self.may_spawn(w, s, [x, y, z]);
                    if here {
                        let r = s.kind().width as f64;
                        let at = [(x as f64).clamp(xo as f64 + r, xo as f64 + 16.0 - r), y as f64, (z as f64).clamp(zo as f64 + r, zo as f64 + 16.0 - r)];
                        let baby = self.random.float() <= little(s, group);
                        let id = self.appear(w, s, at, baby, first);
                        (first, group) = (first.or(Some(id)), group + 1);
                    }
                    let mut step = || self.random.int(5) - self.random.int(5);
                    (x, z) = (x + step(), z + step());
                    while !(xo..xo + 16).contains(&x) || !(zo..zo + 16).contains(&z) {
                        (x, z) = (start[0] + step(), start[1] + step());
                    }
                    if here {
                        break;
                    }
                }
            }
        }
    }

    /// `ServerLevel.isCloseToVillage`: something villagers have a use for is within so many sections of 16.
    fn near_village(&self, p: [i32; 3], sections: i32) -> bool {
        self.sites.all.iter().any(|s| (0..3).all(|i| ((s.0[i] >> 4) - (p[i] >> 4)).abs() <= sections))
    }
    /// A place some way off to either side: from `least`, and less than `more` further.
    fn aside(&mut self, least: i32, more: i32) -> i32 {
        (least + self.random.int(more)) * if self.random.int(2) == 0 { -1 } else { 1 }
    }
    /// `ServerLevel.tickCustomSpawners`.
    pub(super) fn spawn_specially(&mut self, w: &dyn World) {
        if crate::pack::pack().is_none() {
            return;
        }
        self.awake += 1;
        let me = self.player.pos.map(|v| v.floor() as i32);
        let dim = clock::darkness(self.time as f32, self.weather.light());
        self.waits.iter_mut().for_each(|t| *t -= 1);
        if self.waits[0] <= 0 {
            self.waits[0] = (60 + self.random.int(60)) * 20;
            self.spawn_phantoms(w, me, dim);
        }
        if self.waits[1] <= 0 {
            self.waits[1] = 24000;
            // `WanderingTraderSpawner`: ever likelier, until one has come.
            let chance = self.luck.max(25);
            self.luck = (chance + 25).min(75);
            if self.random.int(100) <= chance && self.random.int(10) == 0 && self.spawn_trader(w, me) {
                self.luck = 25;
            }
        }
        if self.waits[2] <= 0 {
            self.waits[2] = 12000 + self.random.int(1200);
            if dim < 4 && self.days >= 5 && self.random.int(5) == 0 && !self.near_village(me, 2) {
                self.spawn_patrol(w, me);
            }
        }
        if self.waits[3] <= 0 {
            self.waits[3] = 1200;
            self.spawn_cat(w, me);
        }
        self.besiege(w, me, dim);
        self.spawn_trap(w);
    }
    /// `PhantomSpawner`.
    fn spawn_phantoms(&mut self, w: &dyn World, p: [i32; 3], dim: u8) {
        let hard = self.effective_difficulty(self.player.pos) > self.random.float() * 3.0;
        if dim < 5 || self.dead() || p[1] < SEA || w.light(p[0], p[1], p[2]).0 < 15 || !hard || self.random.int(self.awake.max(1)) < 72000 {
            return;
        }
        let at = [p[0] - 10 + self.random.int(21), p[1] + 20 + self.random.int(15), p[2] - 10 + self.random.int(21)];
        if !empty(w.info(at[0], at[1], at[2])) {
            return;
        }
        for _ in 0..1 + self.random.int(3) {
            let id = self.birth(Species::Phantom, [at[0] as f64, at[1] as f64, at[2] as f64], false);
            if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                m.home = Some([at[0], at[1] + 5, at[2]]);
            }
        }
    }
    /// `WanderingTraderSpawner.spawn`: about a village's bell or the player, with two llamas.
    fn spawn_trader(&mut self, w: &dyn World, p: [i32; 3]) -> bool {
        let to = self.sites.all.iter().filter(|s| s.1 == Site::Bell).map(|s| s.0).filter(|s| distance2(middle(*s), middle(p)) < 2304.0).min_by(|a, b| distance2(middle(*a), middle(p)).total_cmp(&distance2(middle(*b), middle(p)))).unwrap_or(p);
        let Some(at) = self.place_near(w, to, 48) else { return false };
        let trader = self.appear(w, Species::WanderingTrader, at, false, None);
        if let Some(m) = self.mobs.iter_mut().find(|m| m.id == trader) {
            (m.mark, m.home) = (Some(to), Some(to));
        }
        for _ in 0..2 {
            let Some(at) = self.place_near(w, at.map(|v| v.floor() as i32), 4) else { continue };
            let llama = self.appear(w, Species::TraderLlama, at, false, None);
            if let Some(m) = self.mobs.iter_mut().find(|m| m.id == llama) {
                m.owner = Some(trader);
            }
        }
        true
    }
    /// `findSpawnPositionNear`: ten tries for firm ground within `far`.
    fn place_near(&mut self, w: &dyn World, p: [i32; 3], far: i32) -> Option<[f64; 3]> {
        (0..10).find_map(|_| {
            let (x, z) = (p[0] + self.random.int(far * 2) - far, p[2] + self.random.int(far * 2) - far);
            let y = ground(w, x, z, false)?;
            let ok = w.info(x, y - 1, z).is_some_and(carries) && empty(w.info(x, y, z)) && empty(w.info(x, y + 1, z));
            ok.then_some([x as f64 + 0.5, y as f64, z as f64 + 0.5])
        })
    }
    /// `PatrolSpawner`.
    fn spawn_patrol(&mut self, w: &dyn World, p: [i32; 3]) {
        let (mut x, mut z) = (p[0] + self.aside(24, 24), p[2] + self.aside(24, 24));
        if name_of(w.biome([x, p[1], z])) == "mushroom_fields" {
            return;
        }
        let many = self.effective_difficulty([x as f64, 0.0, z as f64]).ceil() as i32 + 1;
        for i in 0..many {
            let Some(y) = ground(w, x, z, false) else { return };
            let ok = empty(w.info(x, y, z)) && w.info(x, y - 1, z).is_some_and(carries) && w.light(x, y, z).1 <= 8;
            if !ok && i == 0 {
                return;
            }
            if ok {
                let id = self.appear(w, Species::Pillager, [x as f64 + 0.5, y as f64, z as f64 + 0.5], false, None);
                // `PatrollingMonster.finalizeSpawn`: the first leads the others.
                if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                    m.set(flag::PATROLS, true);
                    m.color = (i == 0) as u8;
                    if i == 0 {
                        m.mark = Some([p[0] - 500 + m.random.int(1000), p[1], p[2] - 500 + m.random.int(1000)]);
                    }
                }
            }
            x += self.random.int(5) - self.random.int(5);
            z += self.random.int(5) - self.random.int(5);
        }
    }
    /// `CatSpawner`: in villages with people in their beds, and one to a witch's hut.
    fn spawn_cat(&mut self, w: &dyn World, p: [i32; 3]) {
        let at = [p[0] + self.aside(8, 24), p[1], p[2] + self.aside(8, 24)];
        if !empty(w.info(at[0], at[1], at[2])) || !empty(w.info(at[0], at[1] + 1, at[2])) || !w.info(at[0], at[1] - 1, at[2]).is_some_and(carries) {
            return;
        }
        let place = [at[0] as f64 + 0.5, at[1] as f64, at[2] as f64 + 0.5];
        let cats = |s: &Self, far: f64| s.mobs.iter().filter(|m| m.species == Species::Cat && (m.at[0] - place[0]).abs() < far && (m.at[1] - place[1]).abs() < 8.0 && (m.at[2] - place[2]).abs() < far).count();
        if self.near_village(at, 2) {
            let beds = self.mobs.iter().filter(|m| m.species == Species::Villager && m.home.is_some_and(|h| distance2(middle(h), place) < 2304.0)).count();
            if beds > 4 && cats(self, 48.0) < 5 {
                self.appear(w, Species::Cat, place, false, None);
            }
        } else if w.built(at) == Some("swamp_hut") && cats(self, 16.0) == 0 {
            let id = self.appear(w, Species::Cat, place, false, None);
            if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                m.set(flag::KEEP, true);
            }
        }
    }
    /// `VillageSiege`.
    fn besiege(&mut self, w: &dyn World, p: [i32; 3], dim: u8) {
        if dim < 4 {
            self.siege = Siege::default();
            return;
        }
        if self.time % clock::DAY == 18000 && self.random.int(10) == 0 && self.near_village(p, 1) && name_of(w.biome(p)) != "mushroom_fields" {
            for _ in 0..10 {
                let angle = self.random.float() * std::f32::consts::TAU;
                let at = [p[0] + (angle.cos() * 32.0).floor() as i32, p[1], p[2] + (angle.sin() * 32.0).floor() as i32];
                if self.siege_place(w, at).is_some() {
                    self.siege = Siege { left: 20, wait: 0, at };
                    break;
                }
            }
        }
        if self.siege.left == 0 {
            return;
        }
        if self.siege.wait > 0 {
            self.siege.wait -= 1;
            return;
        }
        (self.siege.wait, self.siege.left) = (2, self.siege.left - 1);
        if let Some(at) = self.siege_place(w, self.siege.at) {
            self.appear(w, Species::Zombie, at, false, None);
        }
    }
    fn siege_place(&mut self, w: &dyn World, p: [i32; 3]) -> Option<[f64; 3]> {
        (0..10).find_map(|_| {
            let (x, z) = (p[0] + self.random.int(16) - 8, p[2] + self.random.int(16) - 8);
            let y = surface(w, x, z)?;
            (self.near_village([x, y, z], 1) && self.may_spawn(w, Species::Zombie, [x, y, z])).then_some([x as f64 + 0.5, y as f64, z as f64 + 0.5])
        })
    }
    /// One lightning in some is a trap (`ServerLevel.tickThunder`, `SkeletonTrapGoal`).
    fn spawn_trap(&mut self, w: &dyn World) {
        let p = self.player.pos.map(|v| v.floor() as i32);
        if self.weather.flash != 6 || self.random.float() >= self.effective_difficulty(self.player.pos) * 0.01 {
            return;
        }
        let Some(at) = self.place_near(w, p, 32) else { return };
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

/// `*_spawnable_on`: what a kind may appear on.
fn mobs_like(s: Species, n: &str) -> bool {
    use Species as S;
    let turf = n == "grass_block";
    let snow = matches!(n, "snow" | "snow_block");
    match s {
        S::Armadillo => turf || matches!(n, "red_sand" | "coarse_dirt" | "terracotta" | "white_terracotta" | "yellow_terracotta" | "orange_terracotta" | "red_terracotta" | "brown_terracotta" | "light_gray_terracotta"),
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

/// `AgeableMobGroupData`: how likely one is young that comes with `group` others; the first is always grown.
fn little(s: Species, group: i32) -> f32 {
    use Species as S;
    match s {
        _ if group == 0 || s.kind().young == Young::None => -1.0,
        S::PolarBear | S::Ocelot | S::Rabbit => 1.0,
        S::Fox | S::Axolotl => if group >= 2 { 1.0 } else { -1.0 },
        S::Wolf | S::Parrot | S::Frog | S::TraderLlama | S::ZombieNautilus => -1.0,
        S::Donkey | S::Mule | S::Panda => 0.2,
        S::Dolphin => 0.1,
        _ => 0.05,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::tests::Field;

    #[test]
    fn density_thins_out_herds_and_monsters_alike() {
        let lives = |density: u8| {
            let (mut s, w) = (Sim::new([0.5, 64.0, 0.5], 0.0), Field::new());
            s.density = density;
            // The same land many times over, each time without those before.
            let mut animals = 0;
            for i in 0..4000 {
                s.spawn_for_new_column(&w, i % 20 - 10, 3);
                animals += std::mem::take(&mut s.mobs).len();
            }
            s.time = 18000;
            for _ in 0..3000 {
                s.ticks += 1;
                s.spawn_naturally(&w);
            }
            (animals as f32, s.mobs.iter().filter(|m| m.kind().class == Class::Monster).count())
        };
        let ((all, crowd), (some, few)) = (lives(100), lives(50));
        assert!((0.4..0.6).contains(&(some / all)), "{some} of {all}");
        // A last group may go a little over.
        assert!((70..74).contains(&crowd) && (35..39).contains(&few), "{crowd} and {few}");
    }
}
