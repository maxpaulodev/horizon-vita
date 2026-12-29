//! What only some do, tick by tick: `Mob.aiStep` and `customServerAiStep` of each, and how they come into the world.
use super::goals::{Cx, disturb, enrage};
use crate::blocks::Kind;
use crate::effects;
use super::path;
use super::{Bit, Event, Goes, Ill, Mob, Species, Who, distance2, flag, wrap};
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
            if matches!(m.species, S::Llama | S::TraderLlama) {
                // `Llama.setRandomStrength`.
                let most = if m.random.float() < 0.04 { 5 } else { 3 };
                m.size = 1 + m.random.int(most);
            }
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
        m.spring = 0.4 + (m.random.float() + m.random.float() + m.random.float()) * 0.2;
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
        S::Llama | S::TraderLlama => {
            m.look = first.map_or_else(|| r.int(4) as u8, |f| f.look);
            // `setRandomStrength`.
            m.size = 1 + if r.float() < 0.04 { r.int(5) } else { r.int(3) };
        }
        S::Goat => {
            m.set(flag::SCREAMS, r.int(50) == 0);
            if !m.baby() && r.float() < 0.1 {
                m.set(if r.int(2) == 0 { flag::LEFT_LOST } else { flag::RIGHT_LOST }, true);
            }
        }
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
        S::Turtle | S::ElderGuardian => m.home = Some(m.at.map(|v| v.floor() as i32)),
        S::Phantom => m.home = Some([m.at[0].floor() as i32, m.at[1].floor() as i32 + 5, m.at[2].floor() as i32]),
        S::Nautilus | S::ZombieNautilus => m.count[0] = 2400 + r.int(1201),
        S::Camel => m.count[4] = -52,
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
        S::SulfurCube => {
            grow(m, 1 + r.int(2));
            m.growth = if m.size == 1 { -super::CHILDHOOD } else { 0 };
        }
        S::Drowned => {
            if r.float() > 0.9 {
                m.held = Thing::named(if r.int(16) < 10 { "trident" } else { "fishing_rod" });
            }
            // Some have a shell in the other hand, which they always leave.
            if r.float() < 0.03 {
                m.sure |= 32;
            }
        }
        // Some have a ball of ice to throw.
        S::Frostbite => m.set(flag::DANCE, r.int(4) == 0),
        _ => {}
    }
    if m.species == S::ZombieNautilus {
        m.look = (place.biome == "warm_ocean") as u8;
    }
    // `Zombie.populateDefaultEquipmentSlots`: one in a hundred is armed.
    if matches!(m.species, S::Zombie | S::Husk | S::ZombieVillager) && r.float() < 0.01 {
        m.arm_with(["iron_sword", "iron_spear", "iron_shovel"][r.int(6).min(2) as usize]);
    }
    if m.species == S::Fox && r.float() < 0.2 {
        let odds = r.float();
        m.held = Thing::named(match odds {
            ..0.05 => "emerald",
            ..0.2 => "egg",
            ..0.4 => if r.int(2) == 0 { "rabbit_foot" } else { "rabbit_hide" },
            ..0.6 => "wheat",
            ..0.8 => "leather",
            _ => "feather",
        });
    }
    // `Mob.finalizeSpawn`: some see farther than others.
    m.range = m.kind().range * (1.0 + r.triangle() * 0.114_85);
    // One group in twenty of the walking dead is of children (`ZombieGroupData`).
    if m.species.zombie() && first.map_or_else(|| r.float() < 0.05, Mob::baby) {
        m.growth = i32::MIN / 2;
    }
    m.health = m.most;
    m.random = r;
}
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
        Species::Armadillo => m.is(flag::POSE),
        Species::Creaking => m.is(flag::ANGRY),
        // Neither while it roars nor in the ground.
        Species::Warden => m.count[3] > 0 || m.clock[4] != i32::MIN || m.clock[2] != i32::MIN,
        _ => false,
    }
}
/// What a blow does to those that take it in a way of their own; `None` where it does nothing.
pub(super) fn struck(m: &mut Mob, amount: f32, by: Option<Who>, events: &mut Vec<Event>) -> Option<f32> {
    use Species as S;
    match m.species {
        S::Bat => m.set(flag::REST, false),
        S::Armadillo if m.is(flag::POSE) => return Some(((amount - 1.0) / 2.0).max(0.0)),
        // The one it likes cannot hurt it.
        S::Allay if by == Some(Who::Player) && m.is(flag::TAME) => return None,
        S::Warden if m.count[3] > 0 || m.clock[2] != i32::MIN => return None,
        S::Warden => if let Some(who) = by {
            enrage(m, who, 100);
            m.foe = m.foe.or(Some(who));
        },
        S::Camel => {
            m.set(flag::SIT, false);
            m.count[4] = m.age - 52;
            m.play(0, false);
            m.play(1, false);
        }
        S::IronGolem => {
            // `Crackiness`: it cracks at three quarters, a half and a quarter.
            let worn = |h: f32| [0.75, 0.5, 0.25].iter().filter(|p| h / m.most < **p).count();
            if worn(m.health - amount) != worn(m.health) {
                m.say("entity.iron_golem.damage", events);
            }
        }
        S::Axolotl if by.is_some() && m.wet && amount < m.health && m.random.int(3) == 0 && (m.random.int(3) < amount as i32 || m.health / m.most < 0.5) => m.count[0] = 200,
        S::Squid | S::GlowSquid => {
            if by.is_some() {
                events.push(Event::Dust { dust: if m.species == S::Squid { Bit::Ink } else { Bit::GlowInk }, at: m.eye(), spread: 0.4, count: 30 });
                m.say(if m.species == S::Squid { "entity.squid.squirt" } else { "entity.glow_squid.squirt" }, events);
            }
            // A glow squid goes dark for five seconds.
            m.count[0] = 100;
        }
        S::Creaking if by.is_some() && m.home.is_some() => {
            // Only its heart can be hurt.
            if m.count[1] > 0 {
                return None;
            }
            m.count[1] = 8;
            m.hurt = 10;
            m.say("entity.creaking.sway", events);
            return None;
        }
        S::Creaking if by.is_none() && m.home.is_some() => return None,
        S::Villager => {
            if m.is(flag::SLEEP) {
                m.set(flag::SLEEP, false);
                m.at[1] += 0.3;
            }
            if by == Some(Who::Player) {
                m.count[5] += 25;
                events.push(Event::Dust { dust: Bit::Angry, at: [m.at[0], m.at[1] + 1.8, m.at[2]], spread: 0.4, count: 5 });
            }
        }
        S::Silverfish if by.is_some() && m.count[0] == 0 => m.count[0] = 10,
        S::Wolf | S::Cat | S::Parrot | S::Panda => m.set(flag::SIT, false),
        S::Horse | S::Donkey | S::Mule | S::SkeletonHorse | S::ZombieHorse if m.random.int(3) == 0 => m.count[1] = 20,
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
            cx.events.push(Event::Put { at, name: name.to_string(), loud: false });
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
    cx.events.push(Event::Dust { dust: Bit::Portal, at: m.at, spread: 1.0, count: 24 });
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

/// `powder_snow_walkable_mobs`.
pub(super) fn light_footed(s: Species) -> bool {
    matches!(s, Species::Rabbit | Species::Silverfish | Species::Fox | Species::Frostbite)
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
            if m.species == S::Chicken && !m.baby() && m.rider.is_none() {
                m.count[0] -= 1;
                if m.count[0] <= 0 {
                    m.count[0] = 6000 + m.random.int(6000);
                    m.say("entity.chicken.egg", cx.events);
                    cx.events.push(Event::Drop { name: ["egg", "brown_egg", "blue_egg"][m.look.min(2) as usize], count: 1, at: m.at });
                }
            }
            // `Parrot.imitateNearbyMobs`.
            if m.species == S::Parrot && m.random.int(800) == 0 {
                let known: Vec<&'static str> = cx.others.iter().filter(|o| distance2(o.at, m.at) < 400.0).filter_map(|o| imitation(o.species)).collect();
                if !known.is_empty() {
                    let name = known[m.random.int(known.len() as i32) as usize];
                    m.say(name, cx.events);
                }
            }
        }
        S::Creeper => {
            // Lit by the player it cannot stop any more.
            if m.count[0] > 0 {
                m.swell_dir = 1;
            }
            if m.swell_dir > 0 && m.swell == 0 {
                cx.events.push(Event::Sound { sound: Sound::Named("entity.creeper.primed"), at: m.at, high: 0.5 });
            }
            m.swell = (m.swell + m.swell_dir).max(0);
            if m.swell >= super::FUSE {
                m.health = 0.0;
                m.dying = 20;
                cx.events.push(Event::Explode { at: m.at, power: if m.is(flag::CHARGED) { 6.0 } else { 3.0 } });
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
            // `Pufferfish.aiStep`: it stings whoever it frightens and touches.
            if m.size > 0 && m.age % 10 == 0 {
                let r = m.width() as f64 / 2.0 + 0.3;
                let touched: Vec<u32> = cx.others.iter().filter(|o| super::goals::frightens(o.species) && (o.at[0] - m.at[0]).abs() < r + o.width as f64 / 2.0 && (o.at[2] - m.at[2]).abs() < r + o.width as f64 / 2.0 && o.at[1] < m.at[1] + 1.0 && o.at[1] + o.height as f64 > m.at[1] - 0.3).map(|o| o.id).collect();
                for id in touched {
                    cx.events.push(Event::Hurt { who: Who::Mob(id), damage: 1.0 + m.size as f32, from: m.at, by: m.id, ill: Some(Ill::new(effects::POISON, 60 * m.size)), push: 0.0 });
                    m.say("entity.puffer_fish.sting", cx.events);
                }
                let p = cx.player;
                let near = |at: [f64; 3], w: f64| (m.at[0] - at[0]).abs() < 0.45 + w && (m.at[2] - at[2]).abs() < 0.45 + w && (m.at[1] - at[1]).abs() < 1.4;
                if p.alive && p.hunted && near(p.at, 0.3) {
                    cx.events.push(Event::Hurt { who: Who::Player, damage: 1.0 + m.size as f32, from: m.at, by: m.id, ill: Some(Ill::new(effects::POISON, 60 * m.size)), push: 0.0 });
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
            if m.species == S::ElderGuardian && (m.age + m.id as i32) % 1200 == 0 && cx.player.hunted && distance2(m.at, cx.player.at) < 2500.0 {
                cx.events.push(Event::Hurt { who: Who::Player, damage: 0.0, from: m.at, by: m.id, ill: Some(Ill::Has(effects::Effect::new(effects::FATIGUE, 6000, 2))), push: 0.0 });
                m.say("entity.elder_guardian.curse", cx.events);
            }
        }
        S::Slime | S::SulfurCube => {
            // `v[0]` how squashed it is, `v[1]` how squashed it will be; `count[1]` whether it stood.
            m.v[0] += (m.v[1] - m.v[0]) * 0.5;
            let stood = m.count[1] != 0;
            if m.on_ground && !stood {
                let (at, spread, count) = (m.at, m.width() * 0.5, 8 * m.size as u8);
                cx.events.push(if m.species == S::Slime { Event::Scraps { of: "slime_ball", at, spread, count } } else { Event::Dust { dust: Bit::SulfurGoo, at, spread, count } });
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
            // `AbstractCubeMob.playerTouch`: whoever it touches, players and golems.
            let harms = m.species == S::Slime && m.size > 1;
            if harms && m.age % 5 == 0 {
                let near = |f: &super::Foe| distance2(m.at, f.at) < (0.6 * m.width() as f64).powi(2) + (f.width as f64 * 0.5).powi(2);
                let player = cx.player.hunted.then(|| cx.foe(Who::Player)).flatten().filter(near);
                let golem = || m.foe.and_then(|w| cx.foe(w)).filter(|f| f.who != Who::Player).filter(near);
                if let Some(f) = player.or_else(golem) && m.sees(cx.w, &f) {
                    cx.events.push(Event::Hurt { who: f.who, damage: m.size as f32, from: m.at, by: m.id, ill: None, push: 0.0 });
                    m.say("entity.slime.attack", cx.events);
                }
            }
            if m.is_ball() {
                m.roll_on(cx);
            } else if m.species == S::SulfurCube {
                if m.size == 1 && !m.baby() {
                    grow(m, 2);
                }
                m.count[3] = (m.count[3] - 1).max(0);
                if m.size > 1 && m.carries == 0 && m.count[3] == 0 {
                    picks(m, cx, |t| t.whole);
                }
            }
        }
        S::Fox => {
            m.v[0] += (if m.is(flag::INTERESTED) { 1.0 } else { 0.0 } - m.v[0]) * 0.4;
            m.v[1] = if m.is(flag::CROUCH) { (m.v[1] + 0.2).min(5.0) } else { 0.0 };
            if m.foe.is_none() {
                m.set(flag::CROUCH | flag::INTERESTED | flag::DEFENDS, false);
            }
            if m.wet || m.foe.is_some() || cx.thunder {
                m.set(flag::SLEEP, false);
            }
            if m.wet || m.is(flag::SLEEP) {
                m.set(flag::SIT, false);
            }
            if m.is(flag::DEFENDS) && m.random.float() < 0.05 {
                m.say("entity.fox.aggro", cx.events);
            }
            // It eats what it carries, in time.
            m.count[0] += 1;
            let eatable = |t: Thing| t.item().food.is_some();
            if m.held.is_some_and(eatable) && m.foe.is_none() && m.on_ground && !m.is(flag::SLEEP) {
                if m.count[0] > 600 {
                    (m.held, m.count[0]) = (None, 0);
                } else if m.count[0] > 560 && m.random.float() < 0.1 {
                    m.say("entity.fox.eat", cx.events);
                    cx.events.push(Event::Scraps { of: m.held.map_or("bread", |t| t.item().name.as_str()), at: m.eye(), spread: 0.2, count: 8 });
                }
            }
            // `canHoldItem`: food rather than anything else.
            let holds = m.held;
            picks(m, cx, |t| holds.is_none() || t.food() && !holds.is_some_and(eatable));
        }
        S::Wolf => {
            m.v[0] += (if m.is(flag::INTERESTED) { 1.0 } else { 0.0 } - m.v[0]) * 0.4;
            // Wet, it shakes itself once it is out: `v[1]` is how far that has got.
            if m.wet || cx.rain && cx.w.light(m.at[0].floor() as i32, m.at[1].floor() as i32 + 1, m.at[2].floor() as i32).0 == 15 {
                (m.count[0], m.v[1]) = (1, 0.0);
            } else if m.count[0] != 0 && (m.v[1] > 0.0 || m.on_ground && m.idle_nav()) {
                if m.v[1] == 0.0 {
                    m.say("entity.wolf.shake", cx.events);
                }
                m.v[1] += 0.05;
                if m.v[1] > 0.4 {
                    cx.events.push(Event::Dust { dust: Bit::Splash, at: [m.at[0], m.at[1] + 0.8, m.at[2]], spread: 0.3, count: 2 });
                }
                if m.v[1] >= 2.0 {
                    (m.count[0], m.v[1]) = (0, 0.0);
                }
            }
        }
        S::Cat | S::Ocelot => {
            let lies = m.is(flag::REST);
            ease(&mut m.v[0], lies, 0.15, 0.22, 1.0);
            ease(&mut m.v[1], lies, 0.08, 0.13, 1.0);
            // `Cat.customServerAiStep`: slow it creeps, fast it runs.
            m.set(flag::CROUCH, !m.idle_nav() && m.nav.speed == 0.6);
        }
        S::Panda => {
            let on = m.is(flag::SIT);
            ease(&mut m.v[0], on, 0.15, 0.19, 1.0);
            let on = m.is(flag::REST);
            ease(&mut m.v[1], on, 0.15, 0.19, 1.0);
            ease(&mut m.v[2], m.count[1] > 0, 0.15, 0.19, 1.0);
            let scared = m.look == 2 && cx.thunder;
            m.set(flag::SCARED, scared);
            if m.look == 2 {
                // The worried ones sit through a storm.
                if scared && !m.wet {
                    m.set(flag::SIT, true);
                    m.count[3] = 0;
                } else if m.count[3] == 0 {
                    m.set(flag::SIT, false);
                }
            }
            if m.count[2] == 29 || m.count[2] == 14 {
                m.say("entity.panda.cant_breed", cx.events);
            }
            m.count[2] = (m.count[2] - 1).max(0);
            if m.count[0] > 0 {
                m.count[0] += 1;
                if m.count[0] > 20 {
                    // `Panda.afterSneeze`: the old ones near it jump, and now and then there is slime.
                    m.count[0] = 0;
                    m.say("entity.panda.sneeze", cx.events);
                    cx.events.push(Event::Startle { by: m.id });
                    if m.random.int(700) == 0 {
                        cx.events.push(Event::Drop { name: "slime_ball", count: 1, at: m.at });
                    }
                }
            }
            if m.count[1] > 0 {
                let (s, c) = m.yaw.to_radians().sin_cos();
                match m.count[1] {
                    1 => {
                        let k = if m.baby() { 0.1 } else { 0.2 };
                        m.aim = [(m.velocity[0] - s * k) as f64, 0.0, (m.velocity[2] + c * k) as f64];
                        m.velocity = [m.aim[0] as f32, 0.27, m.aim[2] as f32];
                    }
                    7 | 15 | 23 => m.velocity = [0.0, if m.on_ground { 0.27 } else { m.velocity[1] }, 0.0],
                    _ => (m.velocity[0], m.velocity[2]) = (m.aim[0] as f32, m.aim[2] as f32),
                }
                m.count[1] = if m.count[1] >= 32 { 0 } else { m.count[1] + 1 };
            }
            // `Panda.handleEating`: `count[3]` is how long it has been at it.
            let sits = m.is(flag::SIT);
            if m.count[3] == 0 && sits && !scared && m.carries != 0 && m.random.int(80) == 1 {
                m.count[3] = 1;
            } else if m.carries == 0 || !sits {
                m.count[3] = 0;
            }
            if m.count[3] > 0 {
                if m.count[3] % 5 == 0 {
                    m.say("entity.panda.eat", cx.events);
                    cx.events.push(Event::Scraps { of: m.held.map_or("bamboo", |t| t.item().name.as_str()), at: m.eye(), spread: 0.3, count: 6 });
                }
                if m.count[3] > 80 && m.random.int(20) == 1 {
                    if m.count[3] > 100 {
                        m.carries = 0;
                        m.set(flag::SIT, false);
                    }
                    m.count[3] = 0;
                } else {
                    m.count[3] += 1;
                }
            }
            m.set(flag::EATS, m.count[3] > 0);
            if m.carries == 0 && !m.baby() {
                picks(m, cx, |t| matches!(t.name, "bamboo" | "cake"));
            }
        }
        S::Rabbit => {
            // `Rabbit.customServerAiStep`: how long a carrot keeps it.
            if m.count[3] > 0 {
                m.count[3] = (m.count[3] - m.random.int(3)).max(0);
            }
        }
        S::Llama | S::TraderLlama if m.owner.is_some() => led(m, cx),
        S::PolarBear => {
            let on = m.is(flag::DANCE);
            ease(&mut m.v[0], on, 1.0, 1.0, 6.0);
            m.count[0] = (m.count[0] - 1).max(0);
        }
        S::Horse | S::Donkey | S::Mule | S::SkeletonHorse | S::ZombieHorse => {
            // `v[0]` how low its head is at the grass, `v[1]` how high it stands, `v[2]` its mouth, `v[3]` its tail.
            let grass = || cx.w.block(m.at[0].floor() as i32, m.at[1].floor() as i32 - 1, m.at[2].floor() as i32) == Some(cx.w.blocks().grass);
            if m.count[2] == 0 && m.random.clone().int(300) == 0 && grass() {
                m.count[2] = 51;
            }
            m.random.int(300);
            if m.random.int(900) == 0 {
                m.health = (m.health + 1.0).min(m.most);
            }
            m.count[2] = (m.count[2] - 1).max(0);
            m.count[1] = (m.count[1] - 1).max(0);
            let (eats, stands) = (m.count[2] > 0, m.count[1] > 0);
            m.v[0] = if eats { (m.v[0] + (1.0 - m.v[0]) * 0.4 + 0.05).min(1.0) } else { (m.v[0] - m.v[0] * 0.4 - 0.05).max(0.0) };
            m.v[1] = if stands { (m.v[1] + (1.0 - m.v[1]) * 0.4 + 0.05).min(1.0) } else { (m.v[1] + (0.8 * m.v[1] * m.v[1] * m.v[1] - m.v[1]) * 0.6 - 0.05).max(0.0) };
            m.v[3] = if m.random.int(200) == 0 { 8.0 } else { (m.v[3] - 1.0).max(0.0) };
        }
        S::Goat => {
            let low = m.is(flag::CROUCH);
            m.count[0] = (m.count[0] + if low { 1 } else { -2 }).clamp(0, 20);
        }
        S::Bee => {
            // `Bee.updateRollAmount`: it turns over just before it stings.
            let close = m.anger > 0 && m.foe.and_then(|w| cx.foe(w)).is_some_and(|f| distance2(f.at, m.at) < 4.0) && !m.is(flag::STUNG);
            ease(&mut m.v[2], close, 0.2, 0.24, 1.0);
            for i in 3..=5 {
                m.count[i] = (m.count[i] - 1).max(0);
            }
            m.count[6] = if m.is(flag::NECTAR) { 0 } else { m.count[6] + 1 };
            m.count[2] = if m.under { m.count[2] + 1 } else { 0 };
            if m.count[2] > 20 {
                m.damage(1.0, None, None, cx.events);
            }
            if m.is(flag::STUNG) {
                // It does not outlive its sting for long.
                m.count[1] += 1;
                if m.count[1] % 5 == 0 && m.random.int((1200 - m.count[1]).clamp(1, 1200)) == 0 {
                    m.health = 0.0;
                    cx.events.push(m.cry(Cry::Death));
                }
            }
            // `isHiveValid`: it may have been taken down.
            if m.age % 20 == 0 && m.home.is_some_and(|h| cx.w.info(h[0], h[1], h[2]).is_some_and(|i| !matches!(i.block, "bee_nest" | "beehive"))) {
                m.home = None;
            }
            if m.is(flag::NECTAR) && m.random.float() < 0.05 {
                cx.events.push(Event::Dust { dust: Bit::FallingNectar, at: [m.at[0], m.at[1] + 0.3, m.at[2]], spread: 0.3, count: 1 });
            }
        }
        S::Turtle => {
            // `TurtleLayEggGoal`: sand flies while it digs.
            if m.is(flag::LAYING) && m.count[0] > 0 && m.count[0] % 5 == 0 {
                cx.events.push(Event::Scraps { of: "sand", at: m.at, spread: 0.5, count: 12 });
            }
        }
        S::Dolphin => {
            // `count[6]` is how dry it has become.
            m.count[6] = if m.wet || cx.rain && cx.w.light(m.at[0].floor() as i32, m.at[1].floor() as i32 + 1, m.at[2].floor() as i32).0 == 15 { 0 } else { m.count[6] + 1 };
            if m.count[6] >= 2400 {
                m.damage(1.0, None, None, cx.events);
            }
            if m.held.is_none() {
                picks(m, cx, |_| true);
            }
        }
        S::Armadillo => {
            m.count[4] = (m.count[4] - 1).max(0);
            // `ArmadilloState.shouldHideInShell`.
            m.set(flag::SHELL, match m.count[3] {
                1 => m.count[2] > 5,
                2 => true,
                3 => m.count[2] < 26,
                _ => false,
            });
            m.count[1] -= 1;
            if m.count[1] <= 0 && !m.baby() {
                m.count[1] = 6000 + m.random.int(6000);
                m.say("entity.armadillo.scute_drop", cx.events);
                cx.events.push(Event::Drop { name: "armadillo_scute", count: 1, at: m.at });
            }
        }
        S::Camel => {
            // In water it gets up at once.
            if m.is(flag::SIT) && m.wet {
                m.set(flag::SIT, false);
                m.count[4] = m.age - 52;
                m.play(0, false);
                m.play(1, false);
            }
            let posed = m.age - m.count[4];
            if m.is(flag::SIT) && posed > 40 {
                m.play(0, false);
                m.play(1, true);
            }
            if m.clock[2] != i32::MIN && posed > 52 {
                m.play(2, false);
            }
            m.count[0] -= 1;
            if m.count[0] <= 0 {
                m.count[0] = 80 + m.random.int(40);
                m.clock[3] = m.age;
            }
        }
        S::Frog => m.play(3, m.wet && m.limb_speed < 0.02),
        S::Tadpole => {
            if m.age + m.growth.max(0) >= super::CHILDHOOD {
                m.say("entity.tadpole.grow_up", cx.events);
                m.becomes = Some(S::Frog);
            }
        }
        S::Axolotl => {
            let dead = m.count[0] > 0;
            m.count[0] = (m.count[0] - 1).max(0);
            m.count[1] = (m.count[1] - 1).max(0);
            // `Regeneration I` while it plays dead.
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
            if m.species == S::IronGolem {
                // `doPush`: it goes for the enemies it bumps into, one time in twenty.
                let r = m.width() as f64 / 2.0;
                let bumped = cx.others.iter().find(|o| o.species.monster() && o.species != S::Creeper && (o.at[0] - m.at[0]).abs() < r + o.width as f64 / 2.0 && (o.at[2] - m.at[2]).abs() < r + o.width as f64 / 2.0 && (o.at[1] - m.at[1]).abs() < 2.5).map(|o| o.id);
                if let Some(id) = bumped && m.random.int(20) == 0 {
                    m.foe = Some(Who::Mob(id));
                }
            } else {
                // `count[1]` is how long a shield has it stunned, `count[2]` its roar after that.
                if m.count[2] > 0 {
                    m.count[2] -= 1;
                    if m.count[2] == 10 {
                        cx.events.push(Event::Roar { by: m.id });
                    }
                }
                if m.count[1] > 0 {
                    m.count[1] -= 1;
                    if m.count[1] == 0 {
                        m.say("entity.ravager.roar", cx.events);
                        m.count[2] = 20;
                    }
                }
                // `Ravager.aiStep`: while it bites it stands, it gathers speed when it is after somebody.
                let to = if fixed(m) { 0.0 } else if m.foe.is_some() { 0.35 } else { 0.3 };
                m.pace = if to == 0.0 { 0.0 } else { m.pace + (to - m.pace) * 0.1 };
                // It goes straight through leaves, and over what else is in its way.
                if m.bumped {
                    let r = m.width() as f64 / 2.0 + 0.2;
                    let (lo, hi) = ([m.at[0] - r, m.at[1], m.at[2] - r].map(|v| v.floor() as i32), [m.at[0] + r, m.at[1] + m.height() as f64, m.at[2] + r].map(|v| v.floor() as i32));
                    let mut broke = false;
                    for (x, y, z) in (lo[0]..=hi[0]).flat_map(|x| (lo[1]..=hi[1]).flat_map(move |y| (lo[2]..=hi[2]).map(move |z| (x, y, z)))) {
                        if cx.w.info(x, y, z).is_some_and(|i| i.block.ends_with("_leaves")) {
                            cx.events.push(Event::Put { at: [x, y, z], name: "air".into(), loud: true });
                            broke = true;
                        }
                    }
                    if !broke && m.on_ground {
                        m.leap();
                    }
                }
            }
        }
        S::Evoker => m.count[0] = (m.count[0] - 1).max(0),
        S::Villager => {
            m.count[2] = (m.count[2] - 1).max(0);
            // What it was wronged with fades by twenty a day.
            if m.count[5] > 0 && m.age % 1200 == 0 {
                m.count[5] -= 1;
            }
            if m.age % 10 == 0 && cx.others.iter().any(|o| o.species == S::IronGolem && distance2(o.at, m.at) < 256.0) {
                m.count[7] = m.age + 599;
            }
            if m.is(flag::SLEEP) {
                m.velocity = [0.0; 3];
            } else if m.age % 5 == 0 {
                gathers(m, cx);
            }
        }
        S::Drowned => {
            ease(&mut m.v[0], m.wet && !m.on_ground, 0.09, 0.09, 1.0);
            // `Zombie.tick`, for all of them: long under water or in loose snow they turn into others.
            turns(m, cx, None, Some(S::Zombie));
        }
        S::Zombie => turns(m, cx, Some(S::Drowned), Some(S::Frostbite)),
        S::Husk => turns(m, cx, Some(S::Zombie), Some(S::Zombie)),
        S::Frostbite => turns(m, cx, Some(S::Zombie), None),
        S::ZombieVillager => {
            // `count[2]` is how long its cure still takes, faster with beds and iron bars about.
            if m.count[2] > 0 {
                let mut by = 1;
                if m.random.float() < 0.01 {
                    let p = m.at.map(|v| v.floor() as i32);
                    let mut found = 0;
                    'all: for (x, y, z) in (-4..4).flat_map(|x| (-4..4).flat_map(move |y| (-4..4).map(move |z| (x, y, z)))) {
                        if cx.w.info(p[0] + x, p[1] + y, p[2] + z).is_some_and(|i| i.block == "iron_bars" || i.block.ends_with("_bed")) {
                            by += (m.random.float() < 0.3) as i32;
                            found += 1;
                            if found == 14 {
                                break 'all;
                            }
                        }
                    }
                }
                m.count[2] -= by;
                if m.count[2] <= 0 {
                    m.say("entity.zombie_villager.converted", cx.events);
                    m.becomes = Some(S::Villager);
                }
            }
        }
        S::Skeleton => {
            // 140 ticks in loose snow, then 300 more.
            let p = m.at.map(|v| (v + 0.1).floor() as i32);
            m.count[0] = if cx.w.info(p[0], p[1], p[2]).is_some_and(|i| i.block == "powder_snow") { m.count[0] + 1 } else { 0 };
            if m.count[0] > 440 {
                m.say("entity.skeleton.converted_to_stray", cx.events);
                m.becomes = Some(S::Stray);
            }
        }
        S::Witch => {
            // `Witch.aiStep`: `count[0]` is how long it still drinks, `count[1]` what: healing, speed, against fire or
            // for water; `count[3]`, `count[4]` and `count[5]` how long the last three go on working.
            for i in 3..=5 {
                m.count[i] = (m.count[i] - 1).max(0);
            }
            if m.count[4] > 0 {
                m.fire = 0;
            }
            if m.count[5] > 0 {
                m.air = 300;
            }
            if m.count[0] > 0 {
                m.count[0] -= 1;
                if m.count[0] == 0 {
                    m.set(flag::EATS, false);
                    m.held = None;
                    match m.count[1] {
                        0 => m.health = (m.health + 4.0).min(m.most),
                        1 => m.count[3] = 3600,
                        2 => m.count[4] = 3600,
                        _ => m.count[5] = 3600,
                    }
                }
            } else {
                let far = m.foe.and_then(|w| cx.foe(w)).is_some_and(|f| distance2(f.at, m.at) > 121.0);
                let what = if m.random.float() < 0.15 && m.under && m.count[5] == 0 {
                    3
                } else if m.random.float() < 0.15 && m.fire > 0 && m.count[4] == 0 {
                    2
                } else if m.random.float() < 0.05 && m.health < m.most {
                    0
                } else if m.random.float() < 0.5 && far && m.count[3] == 0 {
                    1
                } else {
                    -1
                };
                if what >= 0 {
                    (m.count[0], m.count[1]) = (32, what);
                    m.set(flag::EATS, true);
                    m.held = Thing::named("potion");
                    m.say("entity.witch.drink", cx.events);
                }
            }
            // It walks a quarter slower while it drinks, and a fifth faster after a potion of swiftness.
            m.pace = 0.25 * if m.count[0] > 0 { 0.75 } else { 1.0 } * if m.count[3] > 0 { 1.2 } else { 1.0 };
        }
        S::Enderman => {
            for _ in 0..2 {
                cx.events.push(Event::Dust { dust: Bit::Portal, at: [m.at[0], m.at[1] + 1.4, m.at[2]], spread: 0.6, count: (m.random.int(3) == 0) as u8 });
            }
            // It hurries after whom it is angry at; `count[2]` is since when.
            m.pace = if m.foe.is_some() { 0.45 } else { 0.3 };
            if m.foe.is_none() {
                m.count[2] = m.age;
            }
            let p = m.at.map(|v| v.floor() as i32);
            let sun = cx.day() && m.age - m.count[2].min(m.age) >= 600 && cx.w.light(p[0], p[1], p[2]).0 == 15;
            if sun && m.foe.is_some() && m.random.float() * 30.0 < 1.2 {
                m.foe = None;
                teleport(m, cx, None);
            }
            // No arrow ever hits it: it is gone before, `count[3]`.
            if std::mem::take(&mut m.count[3]) > 0 {
                (0..64).any(|_| teleport(m, cx, None));
            }
            // What nobody did to it makes it go elsewhere.
            if m.age - m.hurt_at < 2 && m.hurt > 8 && m.struck_at != m.hurt_at && m.random.int(10) != 0 {
                teleport(m, cx, None);
            }
        }
        S::Phantom => {
            if m.age % 2 == 0 && m.random.int(4) == 0 {
                cx.events.push(Event::Dust { dust: Bit::Mycelium, at: m.at, spread: 0.6, count: 1 });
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
            // `count[2]` is until it can be doubled again, `count[3]` how long it still minds a note block.
            for i in [2, 3] {
                m.count[i] = (m.count[i] - 1).max(0);
            }
            if m.count[3] == 0 {
                m.home = None;
            }
            ease(&mut m.v[0], m.carries != 0, 1.0, 1.0, 5.0);
            if m.age % 10 == 0 {
                m.health = (m.health + 1.0).min(m.most);
            }
        }
        S::Creaking => creaking(m, cx),
        S::Warden => warden(m, cx),
        S::Breeze => {
            if m.age % 3 == 0 {
                cx.events.push(Event::Ground { at: m.at, spread: 0.6, count: if m.on_ground { 1 } else { 0 } });
            }
            m.count[0] -= 1;
            if m.count[0] <= 0 {
                m.count[0] = 1 + m.random.int(80);
                m.say("entity.breeze.whirl", cx.events);
            }
        }
        S::WanderingTrader => {
            // It drinks itself invisible at night; here it only stands by a while and is gone.
            if m.age > 48000 && !m.is(flag::KEEP) && !m.busy {
                (m.health, m.dying) = (0.0, 100);
            }
        }
        _ => {}
    }
    if m.kind().goes == Goes::Swim && m.species == S::Dolphin && !m.wet && m.on_ground {
        m.velocity = [m.velocity[0] + (m.random.float() * 2.0 - 1.0) * 0.2, 0.5, m.velocity[2] + (m.random.float() * 2.0 - 1.0) * 0.2];
        m.yaw = m.random.float() * 360.0;
        m.on_ground = false;
    }
}
/// `LivingEntity.isImmobile`, and what comes to the same: neither thinks nor goes for now.
pub(super) fn fixed(m: &Mob) -> bool {
    use Species as S;
    match m.species {
        S::Horse | S::Donkey | S::Mule | S::SkeletonHorse | S::ZombieHorse => m.count[1] > 0 || m.count[2] > 0,
        S::Creaking => m.is(flag::STILL),
        S::SulfurCube => m.carries != 0,
        S::Warden => m.count[3] > 0,
        S::Ravager => m.count[..3].iter().any(|c| *c > 0),
        _ => false,
    }
}
/// `Mob.pickUpItem`: takes one of what lies at its feet, and spits out what it had.
fn picks(m: &mut Mob, cx: &mut Cx, is: impl Fn(super::Ware) -> bool) {
    let r = m.width() as f64 / 2.0 + 1.0 + 0.125;
    let near = |at: [f64; 3]| (at[0] - m.at[0]).abs() < r && (at[2] - m.at[2]).abs() < r && at[1] > m.at[1] - 0.25 && at[1] < m.at[1] + m.height() as f64;
    let Some(l) = cx.lying.iter().find(|l| near(l.at) && is(l.ware)) else { return };
    match l.ware.thing() {
        // Blocks are kept as what they are.
        None if matches!(m.species, Species::Panda | Species::SulfurCube) => m.carries = l.ware.item,
        None => return,
        Some(t) => {
            if let Some(old) = m.held.replace(t) {
                cx.events.push(Event::Drop { name: old.name(), count: 1, at: m.at });
            }
            if m.species == Species::Fox {
                m.count[0] = 0;
            }
        }
    }
    cx.events.push(Event::Take { by: m.id, at: l.at });
}
/// `Leashable.tickLeash` for those the trader leads: near it, or drawn along, or free once the lead breaks.
fn led(m: &mut Mob, cx: &mut Cx) {
    let Some(t) = m.owner.and_then(|t| cx.others.iter().find(|o| o.id == t)).copied() else {
        // Its trader is gone for good: `TraderLlama.maybeDespawn` counts on by itself.
        m.owner = None;
        return;
    };
    let l = distance2(m.at, t.at).sqrt();
    let d: [f64; 3] = std::array::from_fn(|i| (t.at[i] - m.at[i]) / l.max(1e-3));
    if l > 12.0 {
        m.owner = None;
        m.say("item.lead.break", cx.events);
        cx.events.push(Event::Drop { name: "lead", count: 1, at: m.at });
    } else if l > 6.0 {
        // Drawn by it.
        let pull = (l - 6.0) as f32 * 0.11;
        (0..3).for_each(|i| m.velocity[i] += d[i] as f32 * pull * [0.8, 0.2, 0.8][i]);
        m.fall = 0.0;
    } else if l > 2.0 && !m.frightened() && m.age % 5 == 0 {
        m.go_to(cx, std::array::from_fn(|i| m.at[i] + d[i] * (l - 2.0)), 1, 2.0);
    }
}
/// `Parrot.MOB_SOUND_MAP`.
fn imitation(s: Species) -> Option<&'static str> {
    use Species as S;
    Some(match s {
        S::Bogged => "entity.parrot.imitate.bogged",
        S::Breeze => "entity.parrot.imitate.breeze",
        S::Spider | S::CaveSpider => "entity.parrot.imitate.spider",
        S::Creaking => "entity.parrot.imitate.creaking",
        S::Creeper => "entity.parrot.imitate.creeper",
        S::Drowned => "entity.parrot.imitate.drowned",
        S::ElderGuardian => "entity.parrot.imitate.elder_guardian",
        S::Evoker => "entity.parrot.imitate.evoker",
        S::Frostbite => "entity.parrot.imitate.frostbite",
        S::Guardian => "entity.parrot.imitate.guardian",
        S::Husk => "entity.parrot.imitate.husk",
        S::Parched => "entity.parrot.imitate.parched",
        S::Phantom => "entity.parrot.imitate.phantom",
        S::Pillager => "entity.parrot.imitate.pillager",
        S::Ravager => "entity.parrot.imitate.ravager",
        S::Silverfish => "entity.parrot.imitate.silverfish",
        S::Skeleton => "entity.parrot.imitate.skeleton",
        S::Slime => "entity.parrot.imitate.slime",
        S::Stray => "entity.parrot.imitate.stray",
        S::Vex => "entity.parrot.imitate.vex",
        S::Vindicator => "entity.parrot.imitate.vindicator",
        S::Warden => "entity.parrot.imitate.warden",
        S::Witch => "entity.parrot.imitate.witch",
        S::Zombie => "entity.parrot.imitate.zombie",
        S::ZombieHorse => "entity.parrot.imitate.zombie_horse",
        S::ZombieNautilus => "entity.parrot.imitate.zombie_nautilus",
        S::ZombieVillager => "entity.parrot.imitate.zombie_villager",
        _ => return None,
    })
}
/// The next age of what a bee helps to grow.
pub(super) fn older(cx: &Cx, p: [i32; 3]) -> Option<String> {
    let id = cx.w.block(p[0], p[1], p[2])?;
    let i = cx.w.blocks().get(id);
    let most = match i.block {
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
    let strayed = m.home.is_some_and(|h| distance2(m.at, h.map(f64::from)) > 34.0 * 34.0);
    // One that no heart made stays.
    if gone || strayed || cx.day() && m.home.is_some() {
        m.health = 0.0;
        cx.events.push(Event::Scraps { of: "pale_oak_wood", at: [m.at[0], m.at[1] + 1.4, m.at[2]], spread: 0.6, count: 80 });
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
/// `Warden.tick` and what it hears, `VibrationSystem`. `count[3]` is how long it still climbs out of the ground,
/// `count[6]` how long until it can hear again; for the rest see `goals::deep`.
fn warden(m: &mut Mob, cx: &mut Cx) {
    m.v[0] = (m.v[0] - 1.0).max(0.0);
    m.count[5] = (m.count[5] - 1).max(0);
    let angry = match m.foe {
        Some(Who::Mob(_)) => m.count[4],
        Some(Who::Player) => m.count[1],
        None => m.count[1].max(m.count[4]),
    };
    if m.age % (40 - (angry.min(80) * 30 / 80)) == 0 {
        m.count[5] = 10;
        m.say("entity.warden.heartbeat", cx.events);
    }
    if m.count[3] > 0 {
        if m.count[3] == 134 {
            m.play(3, true);
            m.say("entity.warden.emerge", cx.events);
        }
        m.count[3] -= 1;
        m.count[2] = 1200;
        (m.velocity[0], m.velocity[2]) = (0.0, 0.0);
        if m.count[3] == 0 {
            m.play(3, false);
        }
        return;
    }
    if m.swing == 5 {
        m.play(0, false);
        m.play(0, true);
    } else if m.clock[0] != i32::MIN && m.age - m.clock[0] > 7 {
        m.play(0, false);
    }
    for i in [2, 6, 7] {
        m.count[i] = (m.count[i] - 1).max(0);
    }
    // One with a name stays up here.
    if m.is(flag::KEEP) {
        m.count[2] = 1200;
    }
    m.anger -= 1;
    if m.anger <= 0 {
        m.home = None;
    }
    let p = cx.player;
    if m.age % 20 == 0 {
        m.count[1] = if p.alive && p.hunted { (m.count[1] - 1).max(0) } else { 0 };
        m.count[4] = (m.count[4] - 1).max(0);
        if m.count[4] == 0 || m.angry_at.is_some_and(|w| cx.foe(w).is_none()) {
            (m.angry_at, m.count[4]) = (None, 0);
        }
    }
    if p.alive && p.hunted && distance2(m.at, p.at) < 400.0 && (m.age + m.id as i32) % 120 == 0 {
        cx.events.push(Event::Hurt { who: Who::Player, damage: 0.0, from: m.at, by: m.id, ill: Some(Ill::new(effects::DARKNESS, 260)), push: 0.0 });
    }
    if m.clock[2] != i32::MIN {
        return;
    }
    // Who touches it, once a second.
    let r = m.width() as f64 / 2.0;
    let touches = |at: [f64; 3], w: f32, h: f32| (at[0] - m.at[0]).abs() < r + w as f64 / 2.0 && (at[2] - m.at[2]).abs() < r + w as f64 / 2.0 && at[1] < m.at[1] + 2.9 && at[1] + h as f64 > m.at[1];
    if m.age % 20 == 0 {
        let who = if p.alive && p.hunted && touches(p.at, 0.6, 1.8) { Some((Who::Player, p.at)) } else { cx.others.iter().find(|o| o.id != m.id && o.species != Species::Warden && touches(o.at, o.width, o.height)).map(|o| (Who::Mob(o.id), o.at)) };
        if let Some((who, at)) = who {
            enrage(m, who, 35);
            disturb(m, at.map(|v| v.floor() as i32));
        }
    }
    // Steps, within sixteen blocks; the nearest are heard first. Those that sneak make none.
    if m.count[6] > 0 {
        return;
    }
    let steps = |v: [f32; 3]| v[0].hypot(v[2]) > 0.05;
    let mut heard = (p.alive && p.hunted && !p.sneaks && steps(p.velocity)).then_some((distance2(m.at, p.at), Who::Player, p.at));
    for o in cx.others.iter().filter(|o| o.id != m.id && o.species != Species::Warden && steps(o.velocity) && !matches!(o.species.kind().goes, Goes::Fly | Goes::Swoop | Goes::Ghost)) {
        let d = distance2(m.at, o.at);
        if heard.is_none_or(|h| d < h.0) {
            heard = Some((d, Who::Mob(o.id), o.at));
        }
    }
    // And whatever else happened; it blames that on the player if they are beside it.
    let noise = cx.noises.iter().map(|n| (distance2(m.at, *n), *n)).min_by(|a, b| a.0.total_cmp(&b.0));
    let mut heard = heard.map(|(d, w, at)| (d, Some(w), at));
    if let Some((d, at)) = noise.filter(|n| heard.is_none_or(|h| n.0 < h.0)) {
        heard = Some((d, (p.alive && p.hunted && distance2(at, p.at) < 49.0).then_some(Who::Player), at));
    }
    if let Some((_, who, at)) = heard.filter(|h| h.0 < 256.0) {
        m.count[6] = 40;
        m.v[0] = 10.0;
        m.say("entity.warden.tendril_clicks", cx.events);
        if let Some(who) = who {
            enrage(m, who, 35);
        }
        m.say(if m.count[1].max(m.count[4]) >= 40 { "entity.warden.listening_angry" } else { "entity.warden.listening" }, cx.events);
        disturb(m, at.map(|v| v.floor() as i32));
    }
}
/// `Zombie.tick`: with the eyes under water for thirty seconds it begins to turn, which takes fifteen more; in loose snow
/// after seven. `count[0]` and `count[1]` count the ticks.
fn turns(m: &mut Mob, cx: &mut Cx, water: Option<Species>, snow: Option<Species>) {
    if let Some(s) = water {
        m.count[0] = if m.under || m.count[0] > 600 { m.count[0] + 1 } else { 0 };
        if m.count[0] == 601 {
            m.say("entity.zombie.ambient", cx.events);
        }
        if m.count[0] > 900 {
            m.say(match m.species {
                Species::Husk => "entity.husk.converted_to_zombie",
                Species::Frostbite => "entity.frostbite.converted_to_zombie",
                _ => "entity.zombie.converted_to_drowned",
            }, cx.events);
            (m.count[0], m.becomes) = (0, Some(s));
            return;
        }
    }
    if let Some(s) = snow {
        let p = m.at.map(|v| (v + 0.1).floor() as i32);
        let inside = cx.w.info(p[0], p[1], p[2]).is_some_and(|i| i.block == "powder_snow");
        m.count[1] = if inside { m.count[1] + 1 } else { 0 };
        if m.count[1] > 440 {
            m.say(match m.species {
                Species::Husk => "entity.husk.converted_to_zombie",
                Species::Drowned => "entity.drowned.converted_to_zombie",
                _ => "entity.zombie.converted_to_frostbite",
            }, cx.events);
            (m.count[1], m.becomes) = (0, Some(s));
        }
    }
}
/// `Villager.wantsToPickUp`: what one can eat, and sow; see `goals::village` for how it is counted.
fn gathers(m: &mut Mob, cx: &mut Cx) {
    let near = |at: [f64; 3]| (at[0] - m.at[0]).abs() < 1.3 && (at[2] - m.at[2]).abs() < 1.3 && (at[1] - m.at[1]).abs() < 1.5;
    let found = cx.lying.iter().filter(|l| near(l.at)).find_map(|l| {
        let (count, by, seed) = match l.ware.name {
            "bread" => (0, 4, None),
            "carrot" | "carrots" => (0, 1, Some(1)),
            "potato" | "potatoes" => (0, 1, Some(2)),
            "beetroot" => (0, 1, None),
            "wheat" => (4, 1, None),
            "wheat_seeds" => (6, 1, Some(0)),
            "beetroot_seeds" => (6, 1, Some(3)),
            "bone_meal" => (1, 1, None),
            _ => return None,
        };
        Some((l.at, count, by, seed))
    });
    if let Some((at, count, by, seed)) = found.filter(|f| m.count[f.1] < 256) {
        m.count[count] += by;
        if let Some(kind) = seed {
            m.color = kind;
            // Carrots and potatoes are their own seeds.
            m.count[6] += (count == 0) as i32;
        }
        cx.events.push(Event::Take { by: m.id, at });
    }
}
/// `ageBoundaryReached`: it has just grown up.
pub(super) fn grown(m: &mut Mob, events: &mut Vec<Event>) {
    match m.species {
        Species::Turtle => events.push(Event::Drop { name: "turtle_scute", count: 1, at: m.at }),
        Species::Goat => m.might = 2.0,
        _ => {}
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
