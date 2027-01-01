//! What potions, food and mobs do to the player and to mobs for a while (`MobEffect`, `MobEffectInstance`).
use crate::wares;

/// The places of the effects in the game's list.
pub const SPEED: u8 = 0;
pub const SLOWNESS: u8 = 1;
pub const HASTE: u8 = 2;
pub const FATIGUE: u8 = 3;
pub const STRENGTH: u8 = 4;
pub const HEALTH: u8 = 5;
pub const DAMAGE: u8 = 6;
pub const JUMP: u8 = 7;
pub const NAUSEA: u8 = 8;
pub const REGENERATION: u8 = 9;
pub const RESISTANCE: u8 = 10;
pub const FIREPROOF: u8 = 11;
pub const BREATHING: u8 = 12;
pub const INVISIBLE: u8 = 13;
pub const BLINDNESS: u8 = 14;
pub const NIGHT_VISION: u8 = 15;
pub const HUNGER: u8 = 16;
pub const WEAKNESS: u8 = 17;
pub const POISON: u8 = 18;
pub const WITHER: u8 = 19;
pub const HEALTH_BOOST: u8 = 20;
pub const ABSORPTION: u8 = 21;
pub const SATURATION: u8 = 22;
pub const GLOWING: u8 = 23;
pub const LEVITATION: u8 = 24;
pub const LUCK: u8 = 25;
pub const UNLUCK: u8 = 26;
pub const SLOW_FALLING: u8 = 27;
pub const CONDUIT: u8 = 28;
pub const DOLPHIN: u8 = 29;
pub const OMEN: u8 = 30;
pub const HERO: u8 = 31;
pub const DARKNESS: u8 = 32;
pub const WIND: u8 = 35;
pub const WEAVING: u8 = 36;
pub const OOZING: u8 = 37;
pub const INFESTED: u8 = 38;
pub const NAUTILUS: u8 = 39;
pub const FREEZING: u8 = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Effect {
    pub kind: u8,
    /// Ticks left.
    pub ticks: i32,
    /// 0 for the first level.
    pub amp: u8,
}
impl Effect {
    pub const fn new(kind: u8, ticks: i32, amp: u8) -> Self {
        Self { kind, ticks, amp }
    }
    pub fn color(&self) -> u32 {
        wares::effects()[self.kind as usize].color
    }
}

/// What works on somebody now. A stronger one hides a weaker of its kind, which comes back when that ends.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Effects(Vec<Effect>);

/// What a tick of them does to whoever has them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Felt {
    pub heals: f32,
    pub poison: bool,
    pub wither: bool,
    pub tires: f32,
}

impl Effects {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
    /// How strong one is: 0 without it.
    pub fn level(&self, kind: u8) -> u8 {
        self.0.iter().filter(|e| e.kind == kind).map(|e| e.amp + 1).max().unwrap_or(0)
    }
    pub fn has(&self, kind: u8) -> bool {
        self.0.iter().any(|e| e.kind == kind)
    }
    pub fn left(&self, kind: u8) -> i32 {
        self.shown().find(|e| e.kind == kind).map_or(0, |e| e.ticks)
    }
    /// `MobEffectInstance.update`.
    pub fn add(&mut self, e: Effect) {
        let over = |a: &Effect, b: &Effect| a.kind == b.kind && a.amp >= b.amp && a.ticks >= b.ticks;
        if self.0.iter().any(|o| over(o, &e)) {
            return;
        }
        self.0.retain(|o| !over(&e, o));
        self.0.push(e);
        self.0.sort_by_key(|e| (e.kind, std::cmp::Reverse(e.amp)));
    }
    pub fn remove(&mut self, kind: u8) -> bool {
        let n = self.0.len();
        self.0.retain(|e| e.kind != kind);
        self.0.len() < n
    }
    /// The one that counts of each kind.
    pub fn shown(&self) -> impl Iterator<Item = Effect> + '_ {
        self.0.iter().enumerate().filter(|(i, e)| *i == 0 || self.0[i - 1].kind != e.kind).map(|e| *e.1)
    }
    pub fn tick(&mut self) -> Felt {
        let mut f = Felt::default();
        let every = |e: &Effect, n: i32| {
            let n = n >> e.amp.min(8);
            n <= 0 || e.ticks % n == 0
        };
        for e in self.shown() {
            match e.kind {
                REGENERATION if every(&e, 50) => f.heals += 1.0,
                POISON if every(&e, 25) => f.poison = true,
                WITHER if every(&e, 40) => f.wither = true,
                HUNGER => f.tires = 0.005 * (e.amp + 1) as f32,
                _ => {}
            }
        }
        self.0.retain_mut(|e| {
            e.ticks -= 1;
            e.ticks > 0
        });
        f
    }
    /// `PotionContents.getColorOptional`: all of them mixed, or none.
    pub fn color(&self) -> Option<u32> {
        mixed(self.shown())
    }
    /// The factor to how fast one walks.
    pub fn pace(&self) -> f32 {
        (1.0 + 0.2 * self.level(SPEED) as f32) * (1.0 - 0.15 * self.level(SLOWNESS) as f32).max(0.0)
    }
    /// What it adds to a blow.
    pub fn might(&self) -> f32 {
        3.0 * self.level(STRENGTH) as f32 - 4.0 * self.level(WEAKNESS) as f32
    }
    /// `Player.getDestroySpeed`: the factor to digging.
    pub fn diligence(&self) -> f32 {
        let haste = self.level(HASTE).max(self.level(CONDUIT)) as f32;
        (1.0 + 0.2 * haste) * match self.level(FATIGUE) {
            0 => 1.0,
            1 => 0.3,
            2 => 0.09,
            3 => 0.0027,
            _ => 0.00081,
        }
    }
    /// As words, for saving.
    pub fn text(&self) -> String {
        self.0.iter().map(|e| format!("{}:{}:{}", wares::effects()[e.kind as usize].id, e.ticks, e.amp)).collect::<Vec<_>>().join(",")
    }
    pub fn read(s: &str) -> Self {
        let mut out = Self::default();
        for e in s.split(',') {
            let mut p = e.split(':');
            if let (Some(kind), Some(Ok(ticks)), Some(Ok(amp))) = (p.next().and_then(wares::effect), p.next().map(str::parse), p.next().map(str::parse)) {
                out.add(Effect { kind, ticks, amp });
            }
        }
        out
    }
}
pub fn mixed(all: impl Iterator<Item = Effect>) -> Option<u32> {
    let (mut sum, mut n) = ([0; 3], 0);
    for e in all {
        let (c, by) = (e.color(), e.amp as u32 + 1);
        (0..3).for_each(|i| sum[i] += (c >> (16 - 8 * i) & 255) * by);
        n += by;
    }
    (n > 0).then(|| sum.iter().fold(0, |c, s| c << 8 | s / n))
}
/// What a potion holds, by its number in [`wares::potions`] and what else is in it.
pub fn of_potion(potion: u8, more: &[(u8, i32, u8)]) -> Vec<Effect> {
    let def = (potion as usize).checked_sub(1).and_then(|i| wares::potions().get(i));
    let own = def.into_iter().flat_map(|p| p.effects).filter_map(|e| Some(Effect { kind: wares::effect(e.0)?, ticks: e.1, amp: e.2 as u8 }));
    own.chain(more.iter().map(|e| Effect { kind: e.0, ticks: e.1, amp: e.2 })).collect()
}
/// The color of what is in a bottle.
pub fn potion_color(potion: u8, more: &[(u8, i32, u8)]) -> u32 {
    mixed(of_potion(potion, more).into_iter()).unwrap_or(horizon_world::potions::BASE_POTION_COLOR)
}

/// How far something that comes and goes slowly has come: `MobEffectInstance.BlendState`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Blend(pub f32, f32);
impl Blend {
    /// `early` ticks before its end it begins to go, and takes `out` for that.
    pub fn tick(&mut self, left: i32, [into, out, early]: [i32; 3]) {
        let on = left > early;
        self.1 = self.0;
        self.0 = if on { (self.0 + 1.0 / into as f32).min(1.0) } else { (self.0 - 1.0 / out as f32).max(0.0) };
    }
    pub fn at(&self, part: f32) -> f32 {
        self.1 + (self.0 - self.1) * part
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_numbers_are_those_of_the_games_list() {
        for (kind, name) in [(HASTE, "haste"), (NAUSEA, "nausea"), (WITHER, "wither"), (SATURATION, "saturation"), (SLOW_FALLING, "slow_falling"), (DOLPHIN, "dolphins_grace"), (OMEN, "bad_omen"), (HERO, "hero_of_the_village"), (DARKNESS, "darkness"), (WIND, "wind_charged"), (WEAVING, "weaving"), (OOZING, "oozing"), (INFESTED, "infested"), (NAUTILUS, "breath_of_the_nautilus"), (FREEZING, "freezing")] {
            assert_eq!(wares::effect(name), Some(kind), "{name}");
        }
    }
    #[test]
    fn a_stronger_one_hides_the_weaker_until_it_ends() {
        let mut e = Effects::default();
        e.add(Effect::new(SPEED, 100, 0));
        e.add(Effect::new(SPEED, 10, 1));
        e.add(Effect::new(SPEED, 5, 0));
        assert_eq!((e.level(SPEED), e.shown().count()), (2, 1));
        (0..10).for_each(|_| _ = e.tick());
        assert_eq!((e.level(SPEED), e.left(SPEED)), (1, 90));
        assert_eq!(Effects::read(&e.text()), e);
        // Poison bites every 25 ticks, twice as often one level up.
        let bites = |amp| {
            let mut e = Effects::default();
            e.add(Effect::new(POISON, 100, amp));
            (0..200).filter(|_| e.tick().poison).count()
        };
        assert_eq!((bites(0), bites(1)), (4, 8));
        assert_eq!(potion_color(wares::potion("swiftness"), &[]), 3402751);
    }
}
