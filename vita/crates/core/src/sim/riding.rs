//! Riding what lives: horses and their kin, camels, pigs and nautiluses; saddles, armour and chests on them
//! (`AbstractHorse`, `AbstractChestedHorse`, `Llama`, `Camel`, `Pig`, `ItemBasedSteering`, `AbstractNautilus`).
use super::craft::PLAYER;
use super::*;
use crate::mobs::{Reins, flag};

/// Whether an item goes on such a mob's back or body: a horse's armour, a llama's carpet, a wolf's.
pub fn dresses(s: Species, name: &str) -> bool {
    use Species as S;
    match s {
        S::Horse | S::ZombieHorse => name.ends_with("_horse_armor"),
        S::Llama | S::TraderLlama => name.ends_with("_carpet") && !name.contains("moss"),
        S::Wolf => name == "wolf_armor",
        S::Nautilus | S::ZombieNautilus => name.ends_with("_nautilus_armor"),
        _ => false,
    }
}
/// Which can be ridden at all, and which bear a saddle.
pub(super) fn bears(s: Species) -> bool {
    use Species as S;
    matches!(s, S::Horse | S::Donkey | S::Mule | S::SkeletonHorse | S::ZombieHorse | S::Llama | S::TraderLlama | S::Camel | S::Pig | S::Nautilus | S::ZombieNautilus)
}
fn saddled(s: Species) -> bool {
    bears(s) && !matches!(s, Species::Llama | Species::TraderLlama)
}
fn horselike(s: Species) -> bool {
    use Species as S;
    matches!(s, S::Horse | S::Donkey | S::Mule | S::SkeletonHorse | S::ZombieHorse | S::Llama | S::TraderLlama)
}
/// Whether it can wear anything besides a saddle.
pub fn clad(s: Species) -> bool {
    use Species as S;
    matches!(s, S::Horse | S::ZombieHorse | S::Llama | S::TraderLlama | S::Nautilus | S::ZombieNautilus)
}
/// `AbstractArmor.getProtection` of what is worn by an animal.
pub fn plate(name: &str) -> f32 {
    crate::items::named(name).and_then(|i| i.guards).unwrap_or(0.0)
}
/// How many columns of three its chest has.
pub fn columns(m: &Mob) -> usize {
    match m.species {
        _ if !m.is(flag::CHEST) => 0,
        Species::Llama | Species::TraderLlama => m.burden() as usize,
        _ => 5,
    }
}

impl Sim {
    /// The key under which what a mob carries lies among the stores.
    pub(crate) fn pack_of(id: u32) -> [i32; 3] {
        [id as i32, super::craft::HOLD, 1]
    }
    /// The mob that is ridden gets the rider's will before it moves.
    pub(super) fn steer(&mut self, input: &Input) {
        let Some(id) = self.mount else { return };
        let (yaw, pitch) = (self.player.yaw.to_degrees(), self.player.pitch.to_degrees());
        let sprint = input.sprint;
        let rod = |n: &str| self.inventory.slots[self.inventory.held].name() == n || self.inventory.off.name() == n;
        let carrot = rod("carrot_on_a_stick");
        let Some(m) = self.mobs.iter_mut().find(|m| m.id == id && m.alive()) else {
            self.mount = None;
            return;
        };
        let [right, ahead] = input.walk;
        // `LocalPlayer.aiStep`: the longer the button is held the higher, but after half a second it wanes.
        let can_leap = !m.saddle.empty() && (horselike(m.species) || matches!(m.species, Species::Camel | Species::Nautilus | Species::ZombieNautilus));
        let mut leap = 0.0;
        if can_leap && m.dash == 0 {
            if input.jump {
                self.windup += 1;
                self.wound = if self.windup < 10 { self.windup as f32 * 0.1 } else { 0.8 + 2.0 / (self.windup - 9) as f32 * 0.1 };
            } else if self.windup > 0 {
                let part = (self.wound * 100.0).floor();
                leap = if part >= 90.0 { 1.0 } else { 0.4 + 0.4 * part / 90.0 };
                (self.windup, self.wound) = (0, 0.0);
            }
        } else {
            (self.windup, self.wound) = (0, 0.0);
        }
        m.reins = None;
        let back = if ahead <= 0.0 { ahead * 0.25 } else { ahead };
        match m.species {
            Species::Pig => {
                if !m.saddle.empty() && carrot {
                    let boost = if m.boost.0 > 0 { 1.0 + 1.15 * (m.boost.1 as f32 / m.boost.0 as f32 * std::f32::consts::PI).sin() } else { 1.0 };
                    if m.boost.0 > 0 {
                        m.boost.1 += 1;
                        if m.boost.1 > m.boost.0 {
                            m.boost = (0, 0);
                        }
                    }
                    m.reins = Some(Reins { ahead: 1.0, side: 0.0, up: 0.0, speed: m.pace * 0.225 * boost, yaw, pitch: pitch * 0.5, leap: 0.0 });
                }
            }
            Species::Nautilus | Species::ZombieNautilus => {
                if !m.saddle.empty() {
                    let (s, c) = pitch.to_radians().sin_cos();
                    let k = if ahead < 0.0 { -0.5 } else { 1.0 };
                    let (up, go) = if ahead == 0.0 { (0.0, 0.0) } else { (-s * k, c * k) };
                    let turn = m.yaw + mobs::wrap(yaw - m.yaw) * 0.5;
                    m.reins = Some(Reins { ahead: go, side: -right, up, speed: m.pace * if m.wet { 0.0325 } else { 0.02 }, yaw: turn, pitch: pitch * 0.5, leap });
                }
            }
            Species::Llama | Species::TraderLlama => {}
            _ if !m.saddle.empty() => {
                let bonus = if m.species == Species::Camel && sprint && m.dash == 0 { 0.1 } else { 0.0 };
                m.reins = Some(Reins { ahead: back, side: -right * 0.5, up: 0.0, speed: m.pace + bonus, yaw, pitch: pitch * 0.5, leap });
            }
            _ => {}
        }
    }
    /// How far the jump is wound up, for the bar at the bottom, and whether there is such a bar.
    pub fn leap_ready(&self) -> Option<f32> {
        let m = self.mobs.iter().find(|m| Some(m.id) == self.mount)?;
        (!m.saddle.empty() && m.species != Species::Pig).then(|| if m.dash > 0 { -(m.dash as f32) / 55.0 } else { self.wound })
    }
    /// The health of what one rides, now and at most.
    pub fn steed(&self) -> Option<(f32, f32)> {
        self.mobs.iter().find(|m| Some(m.id) == self.mount).map(|m| (m.health, m.most))
    }
    /// After the mobs have moved: the player sits where the back is.
    pub(super) fn hold_on(&mut self, land: &dyn Land) {
        let Some(id) = self.mount else { return };
        let Some(m) = self.mobs.iter_mut().find(|m| m.id == id && m.alive()) else {
            let (at, yaw) = (self.player.pos, self.player.yaw);
            self.mount = None;
            self.set_down(land.world(), PLAYER, at, yaw, 0.9);
            return;
        };
        let at = m.seat(0.6);
        // `RunAroundLikeCrazyGoal`: a wild one throws its rider off until it trusts him.
        let mut thrown = false;
        if horselike(m.species) && !m.is(flag::TAME) && m.random.int(50) == 0 {
            let most = if matches!(m.species, Species::Llama | Species::TraderLlama) { 30 } else { 100 };
            if m.random.int(most) < m.temper {
                m.set(flag::TAME | flag::KEEP, true);
                let (at, high) = (m.at, m.height() as f64);
                self.dust(Bit::Heart, [at[0], at[1] + high * 0.8, at[2]], 0.6, 7);
            } else {
                m.temper = (m.temper + 5).min(most);
                thrown = true;
                m.rear();
                let (at, high, s) = (m.at, m.height() as f64, m.species);
                self.dust(Bit::Smoke, [at[0], at[1] + high * 0.8, at[2]], 0.6, 7);
                self.say(match s {
                    Species::Donkey => "entity.donkey.angry",
                    Species::Mule => "entity.mule.angry",
                    Species::Llama | Species::TraderLlama => "entity.llama.angry",
                    _ => "entity.horse.angry",
                }, at, 1.0, 1.0);
            }
        }
        self.player.sit(at);
        // `AbstractNautilus.applyEffects`.
        if self.mobs.iter().any(|m| m.id == id && matches!(m.species, Species::Nautilus | Species::ZombieNautilus)) && (self.ticks % 40 == 0 || !self.ills.has(effects::NAUTILUS)) {
            self.feel(effects::Effect::new(effects::NAUTILUS, 60, 0), 1.0);
        }
        // `Entity.removeVehicle` of who is under water on what cannot swim there.
        let drowned = self.mobs.iter().find(|m| m.id == id).is_some_and(|m| m.under && !matches!(m.species, Species::SkeletonHorse | Species::ZombieHorse | Species::Nautilus | Species::ZombieNautilus));
        if thrown || drowned {
            self.dismount(land);
        }
    }
    /// `Player.startRiding`.
    fn get_on(&mut self, land: &dyn Land, id: u32) {
        self.dismount(land);
        let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) else { return };
        m.rider = Some(PLAYER);
        m.set(flag::EATS, false);
        m.set(flag::KEEP, true);
        m.stop();
        self.player.yaw = m.yaw.to_radians();
        (self.windup, self.wound, self.mount) = (0, 0.0, Some(id));
    }
    /// `FoodOnAStickItem.use`: the pig runs for a while.
    pub(super) fn spur(&mut self, name: &str) -> bool {
        if name != "carrot_on_a_stick" {
            return false;
        }
        let Some(m) = self.mobs.iter_mut().find(|m| Some(m.id) == self.mount && m.species == Species::Pig && m.boost.0 == 0) else { return false };
        m.boost = (140 + m.random.int(561), 0);
        self.wear_into(7, "fishing_rod");
        true
    }
    /// Wears what is held; once it breaks something else is left of it.
    pub(super) fn wear_into(&mut self, by: u16, left: &str) {
        let before = self.inventory.hand();
        self.wear(by);
        if self.inventory.hand().empty() && !before.empty() && let Some(t) = Thing::named(left) {
            *self.inventory.hand_mut() = Stack::new(t.id(), 1);
        }
    }

    /// `mobInteract` of all that can be ridden. `None` leaves it to the rest.
    pub(super) fn use_mount(&mut self, land: &dyn Land, id: u32, name: &str) -> Option<bool> {
        let held = self.acting();
        let sneaks = self.sneaking;
        let Some(m) = self.mobs.iter_mut().find(|m| m.id == id && m.alive()) else { return Some(false) };
        let s = m.species;
        let (at, tame, grown) = (m.at, m.is(flag::TAME), !m.baby());
        let free = m.rider.is_none();
        // Shears take off what it wears, as from wolves.
        if name == "shears" && !m.gear.empty() && matches!(s, Species::Horse | Species::ZombieHorse | Species::Wolf | Species::Nautilus | Species::ZombieNautilus) && (s != Species::Wolf || tame) {
            let gear = std::mem::take(&mut m.gear);
            self.drop(gear, [at[0], at[1] + 1.0, at[2]]);
            self.say(if s == Species::Wolf { "item.armor.unequip_wolf" } else { "item.horse_armor.unequip" }, at, 1.0, 1.0);
            self.wear(1);
            return Some(true);
        }
        if name == "shears" && !m.saddle.empty() && free {
            let saddle = std::mem::take(&mut m.saddle);
            self.drop(saddle, [at[0], at[1] + 1.0, at[2]]);
            self.say("item.saddle.unequip", at, 1.0, 1.0);
            self.wear(1);
            return Some(true);
        }
        if s == Species::Wolf && tame && grown && name == "wolf_armor" && m.gear.empty() {
            m.gear = Stack { count: 1, ..held };
            self.say("item.armor.equip_wolf", at, 1.0, 1.0);
            self.swap("");
            return Some(true);
        }
        // `Wolf.mobInteract`: a scute mends an eighth of its armour.
        if s == Species::Wolf && tame && name == "armadillo_scute" && m.gear.worn > 0 && m.is(flag::SIT) {
            m.gear.worn = m.gear.worn.saturating_sub(8);
            self.say("item.wolf_armor.repair", at, 1.0, 1.0);
            self.swap("");
            return Some(true);
        }
        if !bears(s) {
            return None;
        }
        if !grown {
            return None;
        }
        // `Saddleable` and the rest of its gear.
        let trained = tame || matches!(s, Species::Camel | Species::Pig);
        if sneaks && trained && s != Species::Pig {
            let places = columns(m) * 3;
            let store = self.stores.entry(Self::pack_of(id)).or_insert_with(|| Store::new(false, places + 2));
            store.items.resize(places + 2, Stack::default());
            (store.items[0], store.items[1]) = (m.saddle, m.gear);
            self.window = Some(Window { who: Some(s), ..Window::new(window::Kind::Mount(id, places as u8)) });
            return Some(true);
        }
        if name == "saddle" && saddled(s) && trained && m.saddle.empty() {
            m.saddle = Stack { count: 1, ..held };
            m.set(flag::KEEP, true);
            self.say(match s { Species::Pig => "entity.pig.saddle", Species::Camel => "entity.camel.saddle", Species::Nautilus | Species::ZombieNautilus => "item.nautilus_saddle_equip", _ => "entity.horse.saddle" }, at, 0.5, 1.0);
            self.swap("");
            return Some(true);
        }
        if dresses(s, name) && trained && m.gear.empty() {
            m.gear = Stack { count: 1, ..held };
            self.say(if matches!(s, Species::Llama | Species::TraderLlama) { "entity.llama.swag" } else { "entity.horse.armor" }, at, 0.5, 1.0);
            self.swap("");
            return Some(true);
        }
        if name == "chest" && tame && matches!(s, Species::Donkey | Species::Mule | Species::Llama | Species::TraderLlama) && !m.is(flag::CHEST) {
            m.set(flag::CHEST, true);
            let pitch = 1.0 + self.random.triangle() * 0.2;
            self.say(if matches!(s, Species::Llama | Species::TraderLlama) { "entity.llama.chest" } else { "entity.donkey.chest" }, at, 1.0, pitch);
            self.swap("");
            return Some(true);
        }
        if horselike(s) && !name.is_empty() && let Some(done) = m.graze_on(name) {
            if !done {
                return Some(true);
            }
            let high = m.height() as f64;
            let hearts = m.love == 600;
            let sound = match s {
                Species::Donkey => "entity.donkey.eat",
                Species::Mule => "entity.mule.eat",
                Species::Llama | Species::TraderLlama => "entity.llama.eat",
                _ => "entity.horse.eat",
            };
            self.say(sound, at, 1.0, 1.0);
            if hearts {
                self.dust(Bit::Heart, [at[0], at[1] + high * 0.8, at[2]], 0.6, 7);
            }
            self.swap("");
            return Some(true);
        }
        if horselike(s) && !tame && !name.is_empty() {
            // It minds being bothered with things it cannot eat.
            m.rear();
            let sound = m.anger_cry();
            self.say(sound, at, 1.0, 1.0);
            return Some(true);
        }
        let rides = match s {
            Species::Pig => !m.saddle.empty() && !sneaks && !m.eats(name),
            Species::Camel => !m.eats(name),
            Species::Nautilus | Species::ZombieNautilus => tame && !m.eats(name),
            _ => true,
        };
        if rides && free && m.tie.is_none() | (s != Species::Pig) {
            self.get_on(land, id);
            return Some(true);
        }
        None
    }
}
