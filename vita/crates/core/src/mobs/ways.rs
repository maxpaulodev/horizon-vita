//! What only some do, tick by tick: `Mob.aiStep` and `customServerAiStep` of each, and how they come into the world.
use super::goals::Cx;
use crate::blocks::Kind;
use super::path;
use super::{Dust, Event, Goes, Ill, Mob, Species, Who, distance2, flag, wrap};
use crate::items::Thing;
use crate::random::Random;
use crate::sound::{Cry, Sound};
use std::f32::consts::PI;

/// What every one of a kind has from the start.
pub(super) fn born(m: &mut Mob) {
    use Species as S;
    match m.species {
        S::Chicken => m.count[0] = 6000 + m.random.int(6000),
        S::Armadillo => m.count[1] = 6000 + m.random.int(6000),
        S::Squid | S::GlowSquid => {
            m.v[4] = 1.0 / (m.random.float() + 1.0) * 0.2;
            m.aim = [0.0; 3];
        }
        S::Guardian | S::ElderGuardian => m.v[0] = m.random.float(),
        S::Slime | S::SulfurCube => {
            grow(m, if m.species == S::Slime { 1 } else { 2 });
            m.v[2] = m.yaw;
        }
        S::Bat => {
            m.set(flag::REST, true);
            m.clock[1] = 0;
        }
        S::Pufferfish => m.size = 0,
        S::Dolphin => m.air = 4800,
        S::Phantom => (m.pace, m.might) = (0.1, 6.0),
        S::Breeze => m.clock[0] = 0,
        S::Skeleton | S::Stray | S::Bogged | S::Parched => m.held = Thing::named("bow"),
        S::Pillager => m.held = Thing::named("crossbow"),
        S::Vindicator => {
            m.held = Thing::named("iron_axe");
            m.might += 8.0;
        }
        S::Vex => {
            m.held = Thing::named("iron_sword");
            m.might += 5.0;
            m.count[7] = 20 * (30 + m.random.int(90));
        }
        S::Horse => horse(m, 15 + m.random.clone().int(8) + m.random.clone().int(9), true),
        S::Donkey | S::Mule | S::Llama | S::TraderLlama => {
            let health = 15 + m.random.int(8) + m.random.int(9);
            horse(m, health, false);
        }
        S::Creeper => m.might = 0.0,
        _ => {}
    }
    m.health = m.most;
}
fn horse(m: &mut Mob, health: i32, quick: bool) {
    m.most = health as f32;
    if quick {
        // `AbstractHorse.generateSpeed`.
        m.pace = (0.45 + (m.random.float() + m.random.float() + m.random.float()) * 0.3) * 0.25;
    }
}
/// `Slime.setSize`.
pub fn grow(m: &mut Mob, size: i32) {
    m.size = size.clamp(1, 4);
    m.most = (m.size * m.size) as f32;
    m.health = m.most;
    m.pace = 0.2 + 0.1 * m.size as f32;
    m.might = if m.species == Species::Slime && m.size > 1 { m.size as f32 } else { 0.0 };
}

/// What a place has to say about those that are born there.
#[derive(Clone, Copy, Debug, Default)]
pub struct Place<'a> {
    /// The biome's name.
    pub biome: &'a str,
}
impl Place<'_> {
    fn any(&self, list: &[&str]) -> bool {
        list.contains(&self.biome)
    }
    /// 0 temperate, 1 warm, 2 cold, as `spawns_warm_variant_farm_animals` and its cold twin say.
    fn climate(&self) -> u8 {
        if self.any(&["desert", "savanna", "savanna_plateau", "windswept_savanna", "badlands", "eroded_badlands", "wooded_badlands", "jungle", "sparse_jungle", "bamboo_jungle", "mangrove_swamp", "warm_ocean", "lukewarm_ocean", "deep_lukewarm_ocean"]) {
            1
        } else if self.any(&["snowy_plains", "ice_spikes", "frozen_peaks", "jagged_peaks", "snowy_slopes", "snowy_taiga", "snowy_beach", "frozen_river", "frozen_ocean", "deep_frozen_ocean", "grove", "deep_dark", "taiga", "old_growth_pine_taiga", "old_growth_spruce_taiga", "windswept_hills", "windswept_gravelly_hills", "windswept_forest", "stony_peaks", "cold_ocean", "deep_cold_ocean", "ice_caves"]) {
            2
        } else {
            0
        }
    }
    fn snowy(&self) -> bool {
        self.biome.contains("snowy") || self.biome.contains("frozen") || self.any(&["ice_spikes", "jagged_peaks", "grove", "ice_caves"])
    }
}

/// `Mob.finalizeSpawn`: which coat it wears, how large it is, what it holds. `first` is another of the same group, which
/// some take after.
pub fn finish(m: &mut Mob, place: &Place, first: Option<&Mob>) {
    use Species as S;
    let mut r = m.random.clone();
    let pick = |r: &mut Random, list: &[u8]| list[r.int(list.len() as i32) as usize];
    match m.species {
        S::Pig | S::Cow | S::Chicken => m.look = place.climate(),
        S::Frog => m.look = place.climate(),
        S::Mooshroom => m.look = 0,
        S::Sheep => {
            // `SheepColorSpawnRules`.
            let (list, usual) = match place.climate() {
                1 => ([(7, 5), (8, 5), (0, 5), (15, 3)], 12),
                2 => ([(8, 5), (7, 5), (0, 5), (12, 3)], 15),
                _ => ([(15, 5), (7, 5), (8, 5), (12, 3)], 0),
            };
            let mut n = r.int(100);
            m.color = if r.int(500) == 0 { 6 } else { usual };
            for (color, weight) in list {
                if n < weight {
                    m.color = color;
                    break;
                }
                n -= weight;
            }
        }
        S::Rabbit => {
            let n = r.int(100);
            m.look = if place.snowy() { if n < 80 { 1 } else { 3 } } else if place.biome == "desert" { 4 } else if n < 50 { 0 } else if n < 90 { 5 } else { 2 };
        }
        S::Horse => {
            m.look = first.map_or_else(|| r.int(7) as u8, |f| f.look);
            m.color = r.int(5) as u8;
        }
        S::Llama | S::TraderLlama => m.look = first.map_or_else(|| r.int(4) as u8, |f| f.look),
        S::Goat => m.set(flag::SCREAMS, r.int(50) == 0),
        S::Panda => {
            // `Panda.Gene.getRandom`; the two rare ones only show when both genes are theirs.
            let gene = |r: &mut Random| match r.int(16) {
                0 => 1,
                1 => 2,
                2 => 3,
                4 => 6,
                3 | 5..=8 => 5,
                9..=10 => 4,
                _ => 0,
            };
            let (a, b) = (gene(&mut r), gene(&mut r));
            m.look = if matches!(a, 4 | 5) && a != b { 0 } else { a };
            if m.look == 5 {
                m.most = 10.0;
            }
            if m.look == 1 {
                m.pace = 0.07;
            }
        }
        S::Fox => m.look = place.snowy() as u8,
        S::Wolf => {
            // `wolf_variant`'s spawn conditions.
            m.look = match place.biome {
                "forest" => 1,
                "snowy_taiga" => 2,
                "old_growth_pine_taiga" => 3,
                "old_growth_spruce_taiga" => 4,
                "jungle" | "sparse_jungle" | "bamboo_jungle" => 5,
                "savanna_plateau" | "savanna" | "windswept_savanna" => 6,
                "wooded_badlands" | "badlands" | "eroded_badlands" => 7,
                "grove" => 8,
                _ => 0,
            };
            m.color = 14;
        }
        S::Cat => {
            m.look = if place.biome == "witch" { 10 } else { r.int(10) as u8 };
            m.color = 14;
        }
        S::Parrot => m.look = r.int(5) as u8,
        S::Axolotl => m.look = if r.int(1200) == 0 { 4 } else { r.int(4) as u8 },
        S::Salmon => m.size = [0, 0, 0, 1, 1, 1, 1, 1, 2, 2][r.int(10) as usize],
        S::TropicalFish => {
            // Nine in ten are of the common sorts, and a shoal is all of one.
            const COMMON: [(u8, u8, u8); 22] = [(6, 1, 7), (7, 7, 7), (7, 7, 11), (0, 0, 7), (1, 11, 7), (0, 1, 0), (4, 6, 3), (10, 10, 4), (0, 0, 4), (5, 0, 14), (11, 14, 0), (9, 0, 4), (11, 14, 0), (6, 0, 7), (8, 14, 0), (5, 0, 14), (2, 14, 0), (3, 9, 6), (3, 5, 3), (10, 14, 0), (7, 7, 0), (4, 14, 0)];
            if let Some(f) = first {
                (m.look, m.color, m.second) = (f.look, f.color, f.second);
            } else if r.int(10) != 0 {
                (m.look, m.color, m.second) = COMMON[r.int(22) as usize];
            } else {
                (m.look, m.color, m.second) = (r.int(12) as u8, r.int(16) as u8, r.int(16) as u8);
            }
        }
        S::Turtle => m.home = Some(m.at.map(|v| v.floor() as i32)),
        S::ZombieNautilus => m.look = (place.biome == "warm_ocean") as u8,
        S::Villager | S::ZombieVillager => {
            m.look = match place.biome {
                "desert" | "badlands" | "eroded_badlands" | "wooded_badlands" => 1,
                "jungle" | "sparse_jungle" | "bamboo_jungle" => 2,
                "savanna" | "savanna_plateau" | "windswept_savanna" => 3,
                b if b.contains("snowy") || b.contains("frozen") || matches!(b, "ice_spikes" | "grove" | "jagged_peaks" | "ice_caves") => 4,
                "swamp" | "mangrove_swamp" => 5,
                b if b.contains("taiga") || b.starts_with("windswept") => 6,
                _ => 0,
            };
            if m.species == S::ZombieVillager {
                m.second = r.int(15) as u8;
            }
        }
        S::Slime => grow(m, 1 << r.int(3)),
        S::SulfurCube => grow(m, 1 + r.int(2)),
        S::Drowned => {
            if r.float() > 0.9 {
                m.held = Thing::named(if r.int(16) < 10 { "trident" } else { "fishing_rod" });
            }
        }
        // Some have a ball of ice to throw.
        S::Frostbite => m.set(flag::DANCE, r.int(4) == 0),
        _ => {}
    }
    if m.species == S::Fox && r.float() < 0.2 {
        m.held = Thing::named(pick(&mut r, &[0, 0, 0, 0, 1, 1, 2, 2, 3, 4]).pipe(|i| ["egg", "rabbit_foot", "rabbit_hide", "wheat", "feather"][i as usize]));
    }
    // One in twenty of the walking dead is a child.
    if matches!(m.species, S::Zombie | S::Husk | S::Drowned | S::Frostbite | S::ZombieVillager) && r.float() < 0.05 {
        m.growth = i32::MIN / 2;
    }
    m.health = m.most;
    m.random = r;
}
trait Pipe: Sized {
    fn pipe<T>(self, f: impl FnOnce(Self) -> T) -> T {
        f(self)
    }
}
impl Pipe for u8 {}

/// Whether two of them can have young: tame ones only, of those that are tamed.
pub(super) fn breeds(m: &Mob) -> bool {
    use Species as S;
    match m.species {
        S::Wolf | S::Cat | S::Horse | S::Donkey | S::Llama | S::Nautilus => m.is(flag::TAME) || m.baby(),
        S::Mule | S::SkeletonHorse | S::ZombieHorse | S::Parrot | S::Allay | S::TraderLlama | S::ZombieNautilus => false,
        S::Panda => true,
        _ => true,
    }
}
/// Whether it keeps its voice to itself just now.
pub(super) fn quiet(m: &Mob) -> bool {
    match m.species {
        Species::Bat => m.random.clone().int(4) != 0,
        Species::Fox | Species::Villager => m.is(flag::SLEEP),
        Species::Cat => false,
        Species::Armadillo => m.is(flag::SHELL),
        Species::Creaking => !m.is(flag::ANGRY),
        _ => false,
    }
}
/// What a blow does to those that take it in a way of their own; `None` where it does nothing.
pub(super) fn struck(m: &mut Mob, amount: f32, by: Option<Who>, events: &mut Vec<Event>) -> Option<f32> {
    use Species as S;
    match m.species {
        S::Bat => m.set(flag::REST, false),
        S::Armadillo if m.is(flag::SHELL) => return Some(((amount - 1.0) / 2.0).max(0.0)),
        S::Axolotl if by.is_some() && m.wet && amount < m.health && m.random.int(3) == 0 && (m.random.int(3) < amount as i32 || m.health / m.most < 0.5) => m.count[0] = 200,
        S::Squid | S::GlowSquid => {
            if m.wet {
                events.push(Event::Dust { dust: if m.species == S::Squid { Dust::Ink } else { Dust::GlowInk }, at: m.eye(), spread: 0.4, count: 12 });
                m.say(if m.species == S::Squid { "entity.squid.squirt" } else { "entity.glow_squid.squirt" }, events);
            }
            m.count[0] = 100;
        }
        S::Creaking if by.is_some() && m.home.is_some() => {
            // Only its heart can be hurt.
            m.count[1] = 8;
            m.hurt = 10;
            m.say("entity.creaking.sway", events);
            return None;
        }
        S::Creaking if by.is_none() && m.home.is_some() => return None,
        S::Panda => m.count[2] = if by == Some(Who::Player) { 32 } else { 0 },
        S::Villager => m.count[2] = 40,
        S::Silverfish if by.is_some() => m.count[0] = 20,
        S::Wolf | S::Cat | S::Parrot | S::Fox => m.set(flag::SIT, false),
        S::Vex if by.is_none() => return None,
        _ => {}
    }
    Some(amount)
}

/// `InteractWithDoor`: opens the door on its way, and shuts it once nobody stands in it.
pub(super) fn doors(m: &mut Mob, cx: &mut Cx) {
    let set = |m: &Mob, cx: &mut Cx, p: [i32; 3], open: bool| {
        let word = if open { "true" } else { "false" };
        let halves = [p, [p[0], p[1] + 1, p[2]]].map(|q| Some((q, cx.w.blocks().alter(cx.w.block(q[0], q[1], q[2]).filter(|_| cx.w.info(q[0], q[1], q[2]).is_some_and(|i| i.kind == Kind::Door))?, &[("open", word)])?)));
        for (at, id) in halves.into_iter().flatten() {
            let name = cx.w.blocks().names[id as usize].clone();
            cx.events.push(Event::Put { at, name, loud: false });
        }
        m.say(if open { "block.wooden_door.open" } else { "block.wooden_door.close" }, cx.events);
    };
    if let Some(p) = m.nav.path.as_ref().filter(|p| !p.done())
        && m.door.is_none()
        && let Some(&d) = p.nodes[p.next..].iter().take(2).chain(p.next.checked_sub(1).map(|i| &p.nodes[i])).find(|n| path::closed(cx.w, **n))
        && distance2(m.at, [d[0] as f64 + 0.5, d[1] as f64, d[2] as f64 + 0.5]) < 4.0
    {
        set(m, cx, d, true);
        m.door = Some(d);
    }
    if let Some(d) = m.door {
        let there = |at: [f64; 3], r: f64| (at[0] - d[0] as f64 - 0.5).abs() < r && (at[2] - d[2] as f64 - 0.5).abs() < r && (at[1] - d[1] as f64).abs() < 2.0;
        let coming = m.nav.path.as_ref().is_some_and(|p| p.nodes[p.next.min(p.nodes.len())..].iter().take(3).any(|n| *n == d));
        if !coming && !there(m.at, 1.1) && !there(cx.player.at, 1.1) && !cx.others.iter().any(|o| o.id != m.id && there(o.at, 1.1)) {
            m.door = None;
            // Somebody else may have done it.
            if !path::closed(cx.w, d) {
                set(m, cx, d, false);
            }
        }
    }
}

/// `EnderMan.teleport`: some thirty blocks off, or part of the way towards somewhere.
pub(super) fn teleport(m: &mut Mob, cx: &mut Cx, towards: Option<[f64; 3]>) -> bool {
    let to = match towards {
        Some(t) => {
            let d: [f64; 3] = std::array::from_fn(|i| m.at[i] - t[i]);
            let l = distance2(m.at, t).sqrt().max(0.1);
            let mut r = |s: f64| (m.random.double() - 0.5) * s;
            [m.at[0] + r(8.0) - d[0] / l * 16.0, m.at[1] + r(16.0) - d[1] / l * 16.0, m.at[2] + r(8.0) - d[2] / l * 16.0]
        }
        None => {
            let mut r = |s: f64| (m.random.double() - 0.5) * s;
            [m.at[0] + r(64.0), m.at[1] + r(64.0), m.at[2] + r(64.0)]
        }
    };
    let [x, mut y, z] = to.map(|v| v.floor() as i32);
    let lo = cx.w.heights().0;
    // Down to the ground, and there must be some.
    while y > lo && cx.w.info(x, y - 1, z).is_some_and(|i| i.boxes.is_empty()) {
        y -= 1;
    }
    let room = (0..3).all(|k| cx.w.info(x, y + k, z).is_some_and(|i| i.boxes.is_empty() && !i.fluid));
    if y <= lo || !room || cx.w.info(x, y - 1, z).is_none_or(|i| i.fluid) {
        return false;
    }
    cx.events.push(Event::Dust { dust: Dust::Portal, at: m.at, spread: 1.0, count: 24 });
    m.say("entity.enderman.teleport", cx.events);
    m.at = [x as f64 + 0.5, y as f64, z as f64 + 0.5];
    m.velocity = [0.0; 3];
    m.stop();
    m.say("entity.enderman.teleport", cx.events);
    true
}

/// Lets a value come nearer to where it should be.
fn ease(v: &mut f32, up: bool, rise: f32, fall: f32, most: f32) {
    *v = if up { (*v + rise).min(most) } else { (*v - fall).max(0.0) };
}

/// What each does at the end of its tick.
pub(super) fn live(m: &mut Mob, cx: &mut Cx) {
    use Species as S;
    match m.species {
        S::Chicken | S::Parrot => {
            // `v[0]` is where the wings are, `v[1]` how wide they go.
            let still = m.on_ground || m.mount.is_some();
            m.v[1] = (m.v[1] + if still { -0.3 } else { 1.2 }).clamp(0.0, 1.0);
            if !still {
                m.flapping = m.flapping.max(1.0);
            }
            m.flapping *= 0.9;
            m.v[0] += m.flapping * 2.0;
            if m.species == S::Chicken && !m.baby() {
                m.count[0] -= 1;
                if m.count[0] <= 0 {
                    m.count[0] = 6000 + m.random.int(6000);
                    m.say("entity.chicken.egg", cx.events);
                    cx.events.push(Event::Drop { name: ["egg", "brown_egg", "blue_egg"][m.look.min(2) as usize], count: 1, at: m.at });
                }
            }
        }
        S::Creeper => {
            if m.swell_dir > 0 && m.swell == 0 {
                cx.events.push(Event::Sound { sound: Sound::Named("entity.creeper.primed"), at: m.at, high: 0.5 });
            }
            m.swell = (m.swell + m.swell_dir).max(0);
            if m.swell >= super::FUSE {
                m.health = 0.0;
                m.dying = 20;
                cx.events.push(Event::Explode { at: m.at, power: 3.0 });
            }
        }
        S::Bat => bat(m, cx),
        S::Squid | S::GlowSquid => squid(m),
        S::Pufferfish => {
            // `count[0]` blows it up, `count[1]` lets it down again.
            if m.count[0] > 0 {
                if m.size == 0 || m.count[0] > 40 && m.size == 1 {
                    m.size += 1;
                    m.say("entity.puffer_fish.blow_up", cx.events);
                }
                m.count[0] += 1;
            } else if m.size > 0 {
                m.count[1] += 1;
                if m.count[1] > 60 && m.size == 2 || m.count[1] > 100 {
                    m.size -= 1;
                    m.say("entity.puffer_fish.blow_out", cx.events);
                }
            }
            if m.size > 0 && m.age % 10 == 0 {
                let p = cx.player;
                let near = |at: [f64; 3], w: f64| (m.at[0] - at[0]).abs() < 0.45 + w && (m.at[2] - at[2]).abs() < 0.45 + w && (m.at[1] - at[1]).abs() < 1.4;
                if p.alive && p.hunted && near(p.at, 0.3) {
                    cx.events.push(Event::Hurt { who: Who::Player, damage: 1.0 + m.size as f32, from: m.at, by: m.id, ill: Some(Ill::Poison(60 * m.size)), push: 0.0 });
                    m.say("entity.puffer_fish.sting", cx.events);
                }
            }
        }
        S::Guardian | S::ElderGuardian => {
            // `v[0]` its tail, `v[1]` its spikes, `v[2]` how fast the tail goes.
            let moving = m.is(flag::DANCE);
            m.v[2] = if !m.wet { 2.0 } else if moving { if m.v[2] < 0.5 { 4.0 } else { m.v[2] + (0.5 - m.v[2]) * 0.1 } } else { m.v[2] + (0.125 - m.v[2]) * 0.2 };
            m.v[0] += m.v[2];
            m.v[1] = if !m.wet { m.random.float() } else if moving { m.v[1] * 0.75 } else { m.v[1] + (1.0 - m.v[1]) * 0.06 };
            if !m.wet && m.on_ground {
                m.velocity = [m.velocity[0] + (m.random.float() * 2.0 - 1.0) * 0.4, 0.5, m.velocity[2] + (m.random.float() * 2.0 - 1.0) * 0.4];
                m.yaw = m.random.float() * 360.0;
                m.on_ground = false;
            }
            if m.count[0] > 0 {
                m.yaw = m.head_yaw;
                m.body_yaw = m.yaw;
            }
            if m.species == S::ElderGuardian && m.age % 1200 == 0 && cx.player.hunted && distance2(m.at, cx.player.at) < 2500.0 {
                cx.events.push(Event::Hurt { who: Who::Player, damage: 0.0, from: m.at, by: m.id, ill: Some(Ill::Fatigue(6000)), push: 0.0 });
                m.say("entity.elder_guardian.curse", cx.events);
            }
        }
        S::Slime | S::SulfurCube => {
            // `v[0]` how squashed it is, `v[1]` how squashed it will be; `count[1]` whether it stood.
            m.v[0] += (m.v[1] - m.v[0]) * 0.5;
            let stood = m.count[1] != 0;
            if m.on_ground && !stood {
                cx.events.push(Event::Dust { dust: Dust::Slime, at: m.at, spread: m.width() * 0.5, count: 4 + 4 * m.size as u8 });
                let name = match (m.species, m.size) {
                    (S::SulfurCube, _) => "entity.sulfur_cube.squish",
                    (_, ..=1) => "entity.slime.squish_small",
                    _ => "entity.slime.squish",
                };
                cx.events.push(Event::Sound { sound: Sound::Named(name), at: m.at, high: 1.0 });
                m.v[1] = -0.5;
            } else if !m.on_ground && stood {
                m.v[1] = 1.0;
            }
            m.count[1] = m.on_ground as i32;
            m.v[1] *= 0.6;
            if m.might > 0.0
                && m.age % 5 == 0
                && let Some(f) = m.foe.and_then(|w| cx.foe(w))
                && distance2(m.at, f.at) < (0.6 * 0.52 * 2.0 * m.size as f64 + 0.4).powi(2)
                && m.sees(cx.w, &f)
            {
                cx.events.push(Event::Hurt { who: f.who, damage: m.might, from: m.at, by: m.id, ill: None, push: 0.0 });
                m.say("entity.slime.attack", cx.events);
            }
        }
        S::Fox => {
            ease(&mut m.v[0], m.flags & flag::EATS != 0, 0.4, 0.4, 1.0);
            if m.is(flag::CROUCH) {
                m.v[1] = (m.v[1] + 0.2).min(3.0);
            } else {
                m.v[1] = 0.0;
            }
            if m.is(flag::SLEEP | flag::SIT | flag::PLANTED) {
                (m.ahead, m.side) = (0.0, 0.0);
            }
            if m.is(flag::SLEEP) && m.age % 40 == 0 && m.random.int(4) == 0 {
                m.say("entity.fox.sleep", cx.events);
            }
            // It eats what it carries, in time.
            if m.held.is_some() && m.foe.is_none() && !m.is(flag::SLEEP) {
                m.count[0] += 1;
                if m.count[0] > 600 {
                    if m.held.is_some_and(|t| t.item().food.is_some()) {
                        m.say("entity.fox.eat", cx.events);
                        m.held = None;
                    }
                    m.count[0] = 0;
                }
            }
        }
        S::Wolf => {
            ease(&mut m.v[0], m.flags & flag::EATS != 0, 0.4, 0.4, 1.0);
            // Wet, it shakes itself once it is out: `v[1]` is how far that has got.
            if m.wet || cx.rain && cx.w.light(m.at[0].floor() as i32, m.at[1].floor() as i32 + 1, m.at[2].floor() as i32).0 == 15 {
                (m.count[0], m.v[1]) = (1, 0.0);
            } else if m.count[0] != 0 && m.on_ground && m.idle_nav() {
                if m.v[1] == 0.0 {
                    m.say("entity.wolf.shake", cx.events);
                }
                m.v[1] += 0.05;
                if m.v[1] > 0.4 {
                    cx.events.push(Event::Dust { dust: Dust::Splash, at: [m.at[0], m.at[1] + 0.8, m.at[2]], spread: 0.3, count: 2 });
                }
                if m.v[1] >= 2.0 {
                    (m.count[0], m.v[1]) = (0, 0.0);
                }
            }
        }
        S::Cat => {
            let lies = m.is(flag::REST);
            ease(&mut m.v[0], lies, 0.15, 0.22, 1.0);
            ease(&mut m.v[1], lies, 0.08, 0.13, 1.0);
        }
        S::Panda => {
            ease(&mut m.v[0], m.flags & flag::SIT != 0, 0.15, 0.19, 1.0);
            ease(&mut m.v[1], m.flags & flag::REST != 0, 0.15, 0.19, 1.0);
            ease(&mut m.v[2], m.count[1] > 0, 0.15, 0.19, 1.0);
            m.set(flag::SCARED, m.look == 2 && cx.thunder);
            m.count[2] = (m.count[2] - 1).max(0);
            if m.count[0] > 0 {
                m.count[0] += 1;
                if m.count[0] > 20 {
                    m.count[0] = 0;
                    m.say("entity.panda.sneeze", cx.events);
                    if m.random.int(700) == 0 {
                        cx.events.push(Event::Drop { name: "slime_ball", count: 1, at: m.at });
                    }
                }
            }
            if m.count[1] > 0 {
                m.count[1] += 1;
                let (s, c) = m.yaw.to_radians().sin_cos();
                if m.count[1] == 2 {
                    let k = if m.baby() { 0.1 } else { 0.2 };
                    m.aim = [(m.velocity[0] - s * k) as f64, 0.0, (m.velocity[2] + c * k) as f64];
                    m.velocity[1] = 0.27;
                } else if matches!(m.count[1], 8 | 16 | 24) {
                    m.velocity = [0.0, if m.on_ground { 0.27 } else { m.velocity[1] }, 0.0];
                } else {
                    (m.velocity[0], m.velocity[2]) = (m.aim[0] as f32, m.aim[2] as f32);
                }
                if m.count[1] > 33 {
                    m.count[1] = 0;
                }
            }
        }
        S::PolarBear => ease(&mut m.v[0], m.flags & flag::DANCE != 0, 1.0, 1.0, 6.0),
        S::Horse | S::Donkey | S::Mule | S::SkeletonHorse | S::ZombieHorse => {
            // `v[0]` how low its head is at the grass, `v[1]` how high it stands, `v[2]` its mouth, `v[3]` its tail.
            let grass = cx.w.block(m.at[0].floor() as i32, m.at[1].floor() as i32 - 1, m.at[2].floor() as i32) == Some(cx.w.blocks().grass);
            if m.count[2] == 0 && m.idle_nav() && m.on_ground && grass && m.random.int(300) == 0 && !matches!(m.species, S::SkeletonHorse | S::ZombieHorse) {
                m.count[2] = 50;
                m.say("entity.horse.eat", cx.events);
            }
            m.count[2] = (m.count[2] - 1).max(0);
            m.count[1] = (m.count[1] - 1).max(0);
            let (eats, stands) = (m.count[2] > 0 && m.idle_nav(), m.count[1] > 0);
            m.v[0] = if eats { (m.v[0] + (1.0 - m.v[0]) * 0.4 + 0.05).min(1.0) } else { (m.v[0] - m.v[0] * 0.4 - 0.05).max(0.0) };
            m.v[1] = if stands { (m.v[1] + (1.0 - m.v[1]) * 0.4 + 0.05).min(1.0) } else { (m.v[1] + (0.8 * m.v[1] * m.v[1] * m.v[1] - m.v[1]) * 0.6 - 0.05).max(0.0) };
            m.v[3] = if m.random.int(200) == 0 { 8.0 } else { (m.v[3] - 1.0).max(0.0) };
        }
        S::Goat => {
            let low = m.is(flag::CROUCH);
            m.count[0] = (m.count[0] + if low { 1 } else { -2 }).clamp(0, 20);
        }
        S::Bee => {
            ease(&mut m.v[2], m.flags & flag::DANCE != 0, 0.2, 0.24, 1.0);
            m.count[3] = (m.count[3] - 1).max(0);
            m.set(flag::ANGRY, m.foe.is_some());
            if m.is(flag::STUNG) {
                // It does not outlive its sting for long.
                m.count[1] += 1;
                if m.count[1] % 5 == 0 && m.random.int((1200 - m.count[1]).clamp(1, 1200)) == 0 {
                    m.health = 0.0;
                    cx.events.push(m.cry(Cry::Death));
                }
            }
            if m.is(flag::NECTAR) && m.random.float() < 0.05 {
                cx.events.push(Event::Dust { dust: Dust::Nectar, at: [m.at[0], m.at[1] + 0.3, m.at[2]], spread: 0.3, count: 1 });
            }
            // With nectar on it, what grows under it grows faster.
            if m.is(flag::NECTAR) && m.random.int(30) == 0 {
                let p = m.at.map(|v| v.floor() as i32);
                for d in 1..=2 {
                    let at = [p[0], p[1] - d, p[2]];
                    if let Some(name) = older(cx, at) {
                        cx.events.push(Event::Put { at, name, loud: false });
                        cx.events.push(Event::Dust { dust: Dust::Happy, at: at.map(|v| v as f64 + 0.5), spread: 0.5, count: 6 });
                        break;
                    }
                }
            }
            if m.age % 25 == 0 && !m.on_ground {
                cx.events.push(Event::Sound { sound: Sound::Named(if m.is(flag::ANGRY) { "entity.bee.loop_aggressive" } else { "entity.bee.loop" }), at: m.at, high: if m.baby() { 1.5 } else { 1.0 } });
            }
        }
        S::Armadillo => {
            m.count[0] = (m.count[0] - 1).max(0);
            m.count[1] -= 1;
            if m.count[1] <= 0 && !m.baby() {
                m.count[1] = 6000 + m.random.int(6000);
                m.say("entity.armadillo.scute_drop", cx.events);
                cx.events.push(Event::Drop { name: "armadillo_scute", count: 1, at: m.at });
            }
            if m.clock[0] != i32::MIN && m.age - m.clock[0] > 30 {
                m.play(0, false);
            }
        }
        S::Camel => {
            if m.clock[2] != i32::MIN && m.age - m.clock[2] > 52 {
                m.play(2, false);
            }
            if m.random.int(400) == 0 && m.idle_nav() {
                m.clock[3] = m.age;
            } else if m.clock[3] != i32::MIN && m.age - m.clock[3] > 80 {
                m.play(3, false);
            }
        }
        S::Frog => {
            m.play(3, m.wet && m.limb_speed < 0.02);
            if m.clock[1] != i32::MIN && m.age - m.clock[1] > 60 {
                m.play(1, false);
            } else if m.clock[1] == i32::MIN && m.on_ground && m.idle_nav() && m.random.int(400) == 0 {
                m.play(1, true);
            }
            // The shallows are where its spawn goes.
            if m.is(flag::EGG) && m.random.int(40) == 0 {
                let p = m.at.map(|v| v.floor() as i32);
                let q = [p[0] + m.random.int(9) - 4, p[1] + m.random.int(3) - 1, p[2] + m.random.int(9) - 4];
                if cx.w.info(q[0], q[1], q[2]).is_some_and(|i| i.fluid && i.amount == 8 && !i.lava) && cx.w.block(q[0], q[1] + 1, q[2]) == Some(0) {
                    m.set(flag::EGG, false);
                    cx.events.push(Event::Put { at: [q[0], q[1] + 1, q[2]], name: "frogspawn".into(), loud: true });
                    m.say("entity.frog.lay_spawn", cx.events);
                }
            }
        }
        S::Tadpole => {
            if m.age >= super::CHILDHOOD {
                m.becomes = Some(S::Frog);
            }
        }
        S::Axolotl => {
            let dead = m.count[0] > 0;
            m.count[0] = (m.count[0] - 1).max(0);
            if dead && m.age % 50 == 0 {
                m.health = (m.health + 1.0).min(m.most);
            }
            let moving = m.limb_speed > 0.05;
            for (i, on) in [dead, m.wet, m.on_ground, moving].into_iter().enumerate() {
                ease(&mut m.v[i], on, 0.1, 0.1, 1.0);
            }
            // The young have motions of their own.
            for (i, on) in [m.wet && moving && !m.on_ground, moving && m.on_ground, !moving && !m.wet, !moving && m.wet && m.on_ground, !moving && m.wet && !m.on_ground, dead].into_iter().enumerate() {
                m.play(i, on && (i == 5 || !dead));
            }
        }
        S::IronGolem | S::Ravager => {
            if m.swing == 5 {
                m.count[0] = 10;
            }
            m.count[0] = (m.count[0] - 1).max(0);
            if m.species == S::Ravager {
                m.count[1] = (m.count[1] - 1).max(0);
                m.count[2] = (m.count[2] - 1).max(0);
                // It goes straight through leaves.
                if m.bumped && m.age % 4 == 0 {
                    let (s, c) = m.yaw.to_radians().sin_cos();
                    for y in 0..3 {
                        for side in [-1.0, 0.0, 1.0] {
                            let p = [m.at[0] - s as f64 * 1.4 + c as f64 * side, m.at[1] + y as f64, m.at[2] + c as f64 * 1.4 + s as f64 * side].map(|v| v.floor() as i32);
                            if cx.w.info(p[0], p[1], p[2]).is_some_and(|i| i.block.ends_with("_leaves")) {
                                cx.events.push(Event::Put { at: p, name: "air".into(), loud: true });
                            }
                        }
                    }
                }
            }
        }
        S::Evoker => m.count[0] = (m.count[0] - 1).max(0),
        S::Villager => {
            m.count[2] = (m.count[2] - 1).max(0);
            if m.is(flag::SLEEP) {
                m.velocity = [0.0; 3];
            }
        }
        S::Drowned => {
            ease(&mut m.v[0], m.wet && !m.on_ground, 0.09, 0.09, 1.0);
        }
        // Long under water it turns.
        S::Zombie | S::Husk => {
            m.count[0] = if m.under { m.count[0] + 1 } else { 0 };
            if m.count[0] > 900 {
                m.becomes = Some(if m.species == S::Husk { S::Zombie } else { S::Drowned });
                m.count[0] = 0;
            }
        }
        S::Skeleton => {
            let p = m.at.map(|v| (v + 0.1).floor() as i32);
            m.count[0] = if cx.w.info(p[0], p[1], p[2]).is_some_and(|i| i.block == "powder_snow") { m.count[0] + 1 } else { 0 };
            if m.count[0] > 440 {
                m.becomes = Some(S::Stray);
            }
        }
        S::Witch => {
            // Hurt, it drinks: `count[0]` is how long it still does.
            if m.count[0] > 0 {
                m.count[0] -= 1;
                if m.count[0] == 0 {
                    m.set(flag::EATS, false);
                    m.held = None;
                    m.health = (m.health + 8.0).min(m.most);
                }
            } else if m.health < m.most && m.random.float() < 0.05 {
                m.count[0] = 32;
                m.set(flag::EATS, true);
                m.held = Thing::named("potion");
                m.say("entity.witch.drink", cx.events);
            }
        }
        S::Enderman => {
            for _ in 0..2 {
                if m.random.int(3) == 0 {
                    cx.events.push(Event::Dust { dust: Dust::Portal, at: [m.at[0], m.at[1] + 1.4, m.at[2]], spread: 0.6, count: 1 });
                }
            }
            if m.age - m.hurt_at < 2 && m.hurt > 8 && (m.struck.is_none() || m.random.int(10) == 0) {
                (0..8).any(|_| teleport(m, cx, None));
            }
        }
        S::Silverfish => {
            // Struck, it wakes those in the stone around it.
            if m.count[0] > 0 {
                m.count[0] -= 1;
                if m.count[0] == 0 {
                    let p = m.at.map(|v| v.floor() as i32);
                    let mut woken = 0;
                    'all: for y in [0, 1, -1, 2, -2, 3, -3, 4, -4, 5, -5] {
                        for x in -8..=8 {
                            for z in -8..=8 {
                                let at = [p[0] + x, p[1] + y, p[2] + z];
                                if cx.w.info(at[0], at[1], at[2]).is_some_and(|i| i.block.starts_with("infested_")) {
                                    cx.events.push(Event::Put { at, name: "air".into(), loud: true });
                                    woken += 1;
                                    if m.random.int(2) == 0 || woken > 6 {
                                        break 'all;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        S::Phantom => {
            if m.age % 2 == 0 && m.random.int(4) == 0 {
                cx.events.push(Event::Dust { dust: Dust::Smoke, at: m.at, spread: 0.6, count: 1 });
            }
            if (m.age + m.id as i32 * 3) % 25 == 0 {
                m.say("entity.phantom.flap", cx.events);
            }
        }
        S::Vex => {
            m.afloat = true;
            m.count[7] -= 1;
            if m.count[7] <= 0 && m.owner.is_some() && m.age % 20 == 0 {
                m.damage(1.0, None, Some(Who::Mob(m.id)), cx.events);
            }
        }
        S::Allay => {
            ease(&mut m.v[0], m.held.is_some(), 1.0, 1.0, 5.0);
            if m.age % 10 == 0 {
                m.health = (m.health + 1.0).min(m.most);
            }
        }
        S::Creaking => creaking(m, cx),
        S::Warden => warden(m, cx),
        S::Breeze => {
            if m.age % 3 == 0 {
                cx.events.push(Event::Dust { dust: Dust::Snow, at: m.at, spread: 0.6, count: 1 });
            }
        }
        S::WanderingTrader => {
            // It drinks itself invisible at night; here it only stands by a while and is gone.
            if m.age > 48000 && !m.is(flag::KEEP) {
                (m.health, m.dying) = (0.0, 100);
            }
        }
        S::TraderLlama if m.age > 48000 && !m.is(flag::TAME) => (m.health, m.dying) = (0.0, 100),
        _ => {}
    }
    if m.kind().goes == Goes::Swim && m.species == S::Dolphin && !m.wet && m.on_ground {
        m.velocity = [m.velocity[0] + (m.random.float() * 2.0 - 1.0) * 0.2, 0.5, m.velocity[2] + (m.random.float() * 2.0 - 1.0) * 0.2];
        m.yaw = m.random.float() * 360.0;
        m.on_ground = false;
    }
}
/// The next age of what a bee helps to grow.
fn older(cx: &Cx, p: [i32; 3]) -> Option<String> {
    let id = cx.w.block(p[0], p[1], p[2])?;
    let i = cx.w.blocks().get(id);
    let most = match i.block.as_str() {
        "wheat" | "carrots" | "potatoes" | "melon_stem" | "pumpkin_stem" => 7,
        "beetroots" | "sweet_berry_bush" => 3,
        _ => return None,
    };
    let age: i32 = cx.w.blocks().property(id, "age")?.parse().ok()?;
    (age < most).then(|| format!("{}[age={}]", i.block, age + 1))
}

/// `Bat.customServerAiStep`.
fn bat(m: &mut Mob, cx: &mut Cx) {
    let p = m.at.map(|v| v.floor() as i32);
    let roof = |y: i32| cx.w.info(p[0], y, p[2]).is_some_and(|i| i.solid());
    if m.is(flag::REST) {
        let close = cx.player.alive && distance2(m.at, cx.player.at) < 16.0;
        if !roof(p[1] + 1) || close {
            m.set(flag::REST, false);
            m.say("entity.bat.takeoff", cx.events);
        } else {
            if m.random.int(200) == 0 {
                m.head_yaw = m.random.int(360) as f32;
            }
            m.velocity = [0.0; 3];
            m.at[1] = m.at[1].floor() + 1.0 - m.height() as f64;
        }
    } else {
        let blocked = cx.w.block(m.aim[0].floor() as i32, m.aim[1].floor() as i32, m.aim[2].floor() as i32) != Some(0);
        if blocked || m.random.int(30) == 0 || distance2(m.at, m.aim) < 4.0 {
            let mut r = |n: i32| m.random.int(n);
            m.aim = [p[0] + r(7) - r(7), p[1] + r(6) - 2, p[2] + r(7) - r(7)].map(|v| v as f64 + 0.5);
        }
        let d: [f64; 3] = std::array::from_fn(|i| m.aim[i] - m.at[i]);
        let v = &mut m.velocity;
        v[1] *= 0.6;
        *v = [v[0] + (d[0].signum() as f32 * 0.5 - v[0]) * 0.1, v[1] + (d[1].signum() as f32 * 0.7 - v[1]) * 0.1, v[2] + (d[2].signum() as f32 * 0.5 - v[2]) * 0.1];
        m.yaw = v[2].atan2(v[0]).to_degrees() - 90.0;
        m.ahead = 0.5;
        if m.random.int(100) == 0 && roof(p[1] + 1) {
            m.set(flag::REST, true);
        }
    }
    let rests = m.is(flag::REST);
    m.play(0, !rests);
    m.play(1, rests);
}
/// `Squid.aiStep`: `v[0]` is where its stroke is, `v[1]` how its arms stand, `v[2]` and `v[3]` its turns, `v[4]` how fast
/// it strokes, `v[5]` how fast it spins.
fn squid(m: &mut Mob) {
    let speed = m.v[4];
    m.v[0] += speed;
    if m.v[0] > PI * 2.0 {
        m.v[0] -= PI * 2.0;
        m.last.v[0] -= PI * 2.0;
        if m.random.int(10) == 0 {
            m.v[4] = 1.0 / (m.random.float() + 1.0) * 0.2;
        }
    }
    m.count[0] = (m.count[0] - 1).max(0);
    if !m.wet {
        m.v[1] = m.v[0].sin().abs() * PI * 0.25;
        m.v[2] += (-90.0 - m.v[2]) * 0.02;
        return;
    }
    if m.v[0] < PI {
        let k = m.v[0] / PI;
        m.v[1] = (k * k * PI).sin() * PI * 0.25;
        if k > 0.75 {
            m.velocity = m.aim.map(|v| v as f32);
            m.v[5] = 1.0;
        } else {
            m.v[5] *= 0.8;
        }
    } else {
        m.v[1] = 0.0;
        m.velocity = m.velocity.map(|v| v * 0.9);
        m.v[5] *= 0.99;
    }
    let v = m.velocity;
    let flat = v[0].hypot(v[2]);
    m.body_yaw += wrap(-v[0].atan2(v[2]).to_degrees() - m.body_yaw) * 0.1;
    m.yaw = m.body_yaw;
    m.head_yaw = m.yaw;
    m.v[3] += PI * m.v[5] * 1.5;
    m.v[2] += (-flat.atan2(v[1]).to_degrees() - m.v[2]) * 0.1;
}
/// `Creaking.checkCanMove`: stands still while it is looked at.
fn creaking(m: &mut Mob, cx: &mut Cx) {
    m.count[1] = (m.count[1] - 1).max(0);
    if m.swing == 5 {
        m.clock[0] = m.age;
    } else if m.clock[0] != i32::MIN && m.age - m.clock[0] > 15 {
        m.play(0, false);
    }
    m.play(1, m.count[1] > 0);
    // Without its heart, or by day, it falls apart.
    let gone = m.home.is_some_and(|h| cx.w.info(h[0], h[1], h[2]).is_some_and(|i| i.block != "creaking_heart"));
    if gone || cx.day() && !m.is(flag::KEEP) {
        m.health = 0.0;
        cx.events.push(Event::Dust { dust: Dust::Smoke, at: [m.at[0], m.at[1] + 1.4, m.at[2]], spread: 0.6, count: 20 });
        cx.events.push(m.cry(Cry::Death));
        return;
    }
    let p = cx.player;
    let near = p.alive && p.hunted && distance2(m.at, p.at) < 32.0 * 32.0;
    let looked = near && {
        let e = m.eye();
        [e[1], (e[1] + m.at[1]) / 2.0, m.at[1] + 0.5].into_iter().any(|y| {
            let d = [m.at[0] - p.eye[0], y - p.eye[1], m.at[2] - p.eye[2]];
            let l = d.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-3);
            (0..3).map(|i| d[i] / l * p.sight[i] as f64).sum::<f64>() > 0.5 && crate::blocks::clear(cx.w, p.eye, [m.at[0], y, m.at[2]])
        })
    };
    if !near && m.is(flag::ANGRY) {
        m.set(flag::ANGRY, false);
        m.foe = None;
        m.say("entity.creaking.deactivate", cx.events);
    }
    if looked && !m.is(flag::ANGRY) && distance2(m.at, p.at) < 144.0 {
        m.set(flag::ANGRY, true);
        m.foe = Some(Who::Player);
        m.say("entity.creaking.activate", cx.events);
    }
    let still = looked && m.is(flag::ANGRY);
    if still != m.is(flag::STILL) {
        m.say(if still { "entity.creaking.freeze" } else { "entity.creaking.unfreeze" }, cx.events);
        m.set(flag::STILL, still);
    }
    if still {
        m.stop();
        (m.ahead, m.side, m.jump) = (0.0, 0.0, false);
        (m.velocity[0], m.velocity[2]) = (0.0, 0.0);
    }
}
/// `Warden`: `count[1]` its anger at the player, `count[2]` ticks of quiet, `count[3]` ticks of climbing out of the ground
/// or into it.
fn warden(m: &mut Mob, cx: &mut Cx) {
    if m.age == 1 {
        m.count[3] = 134;
        m.play(3, true);
        m.say("entity.warden.emerge", cx.events);
    }
    m.v[0] = (m.v[0] - 1.0).max(0.0);
    m.count[5] -= 1;
    let beat = 40 - (m.count[1].min(80) * 30 / 80);
    if m.age % beat.max(10) == 0 {
        m.count[5] = 10;
        m.say("entity.warden.heartbeat", cx.events);
    }
    if m.count[3] > 0 {
        m.count[3] -= 1;
        (m.velocity[0], m.velocity[2], m.ahead) = (0.0, 0.0, 0.0);
        m.stop();
        if m.count[3] == 0 {
            if m.clock[2] != i32::MIN {
                (m.health, m.dying) = (0.0, 100);
            }
            m.play(3, false);
        }
        return;
    }
    if m.swing == 5 {
        m.clock[0] = m.age;
    } else if m.clock[0] != i32::MIN && m.age - m.clock[0] > 7 {
        m.play(0, false);
    }
    let p = cx.player;
    let speed = p.velocity[0].hypot(p.velocity[2]);
    let d = distance2(m.at, p.at);
    // It hears steps, and whoever strikes it or stands beside it.
    let heard = p.alive && p.hunted && (!p.sneaks && speed > 0.05 && d < 256.0 || d < 4.0 || m.age - m.hurt_at < 5 && m.struck == Some(Who::Player));
    if heard && m.age % 10 == 0 {
        m.v[0] = 10.0;
        m.count[2] = 0;
        m.count[1] = (m.count[1] + if m.age - m.hurt_at < 20 { 100 } else { 15 }).min(150);
        m.home = Some(p.at.map(|v| v.floor() as i32));
        m.say("entity.warden.tendril_clicks", cx.events);
        if m.count[1] >= 80 && m.foe.is_none() {
            m.foe = Some(Who::Player);
            m.clock[4] = m.age;
            m.say("entity.warden.roar", cx.events);
        }
    }
    if m.age % 20 == 0 {
        m.count[1] = (m.count[1] - 1).max(0);
        m.count[2] += 20;
    }
    if m.clock[4] != i32::MIN && m.age - m.clock[4] > 84 {
        m.play(4, false);
    }
    if m.foe.is_some() && (m.count[1] < 40 || !p.alive || !p.hunted || d > 48.0 * 48.0) {
        m.foe = None;
    }
    // A minute without a sound, and it goes back down.
    if m.count[2] > 1200 && m.foe.is_none() && m.on_ground {
        m.count[3] = 100;
        m.play(2, true);
        m.say("entity.warden.dig", cx.events);
    }
    if d < 400.0 && p.hunted && m.age % 120 == 0 {
        cx.events.push(Event::Hurt { who: Who::Player, damage: 0.0, from: m.at, by: m.id, ill: Some(Ill::Dark(260)), push: 0.0 });
    }
}

/// Whether there is room for one of them here.
pub fn room(w: &dyn crate::blocks::World, s: Species, size: f32, [x, y, z]: [i32; 3]) -> bool {
    let k = s.kind();
    let (width, height) = (k.width * size, k.height * size);
    let r = (width / 2.0 - 0.5).ceil().max(0.0) as i32;
    let water = !matches!(path_medium(s), path::Medium::Ground | path::Medium::Air);
    (-r..=r).all(|a| (-r..=r).all(|b| (0..height.ceil() as i32).all(|c| w.info(x + a, y + c, z + b).is_some_and(|i| i.boxes.is_empty() && (water || !i.fluid)))))
}
fn path_medium(s: Species) -> path::Medium {
    match s.kind().goes {
        Goes::Fish | Goes::Squid | Goes::Swim | Goes::Guard => path::Medium::Water,
        Goes::Both => path::Medium::Both,
        _ => path::Medium::Ground,
    }
}
