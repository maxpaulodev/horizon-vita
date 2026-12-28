//! Fishing (`FishingRodItem`, `FishingHook`).
use super::*;
use crate::enchant;
use crate::mobs::Who;

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Flying,
    Hooked(u32),
    Bobbing,
}
#[derive(Clone, Debug)]
pub struct Hook {
    pub at: [f64; 3],
    pub last: [f64; 3],
    velocity: [f64; 3],
    state: State,
    /// Ticks until a fish comes, how long it takes to reach the hook, and how long it nibbles.
    lure: i32,
    coming: i32,
    nibble: i32,
    angle: f32,
    /// What the rod adds: fewer ticks to wait, and luck.
    quick: i32,
    luck: f32,
    open: bool,
    on_ground: bool,
    life: i32,
}

impl Hook {
    /// Whether a fish is at it.
    pub fn bitten(&self) -> bool {
        self.nibble > 0
    }
}
impl Sim {
    /// The rod is used: out goes the hook, or in with what is on it.
    pub(super) fn cast(&mut self, land: &mut dyn Land) -> bool {
        let at = self.eye();
        let low = 0.4 / (self.random.float() * 0.4 + 0.8);
        if self.hook.is_some() {
            let wear = self.reel(land);
            self.wear(wear);
            self.say("entity.fishing_bobber.retrieve", at, 1.0, low);
            return true;
        }
        let rod = self.acting();
        self.say("entity.fishing_bobber.throw", at, 0.5, low);
        // `FishingHook(Player, …)`.
        let (yaw, pitch) = (self.player.yaw, self.player.pitch);
        let (sin, cos) = (yaw.sin() as f64, yaw.cos() as f64);
        let mut v = [-sin, (-(pitch.sin() / pitch.cos().max(0.05)) as f64).clamp(-5.0, 5.0), cos];
        let l = v.iter().map(|v| v * v).sum::<f64>().sqrt();
        let mut some = || 0.6 / l + 0.5 + self.random.triangle() as f64 * 0.0103365;
        v = [v[0] * some(), v[1] * some(), v[2] * some()];
        let from = [at[0] - sin * 0.3, at[1], at[2] + cos * 0.3];
        self.hook = Some(Hook { at: from, last: from, velocity: v, state: State::Flying, lure: 0, coming: 0, nibble: 0, angle: 0.0, quick: enchant::of(&rod, "lure") as i32 * 100, luck: enchant::of(&rod, "luck_of_the_sea") as f32, open: true, on_ground: false, life: 0 });
        true
    }
    /// `FishingHook.retrieve`: how much that wears the rod.
    fn reel(&mut self, land: &mut dyn Land) -> u16 {
        let Some(h) = self.hook.take() else { return 0 };
        let me = self.player.pos;
        let pull = |at: [f64; 3]| -> [f64; 3] { std::array::from_fn(|i| me[i] - at[i]) };
        let mut wear = 0;
        if let State::Hooked(id) = h.state {
            let d = pull(h.at);
            if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                (0..3).for_each(|i| m.velocity[i] += (d[i] * 0.1) as f32);
                wear = 5;
            }
        } else if h.nibble > 0 {
            let open = if h.open { "true" } else { "false" };
            let biome = crate::format::biome_name(land.biome(h.at.map(|v| v.floor() as i32))).unwrap_or("");
            let is = |k: &str| match k { "open" => Some(open), "biome" => Some(biome), _ => None };
            let luck = h.luck + self.ills.level(crate::effects::LUCK) as f32 - self.ills.level(crate::effects::UNLUCK) as f32;
            for f in crate::loot::from("gameplay/fishing", &crate::loot::Case { is: &is, luck, ..Default::default() }, &mut self.random) {
                let Some(s) = f.stack(land.blocks()) else { continue };
                let d = pull(h.at);
                let far = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().sqrt();
                self.drops.push(Drop { stack: s, at: h.at, last: h.at, velocity: [(d[0] * 0.1) as f32, (d[1] * 0.1 + far * 0.08) as f32, (d[2] * 0.1) as f32], age: 0 });
            }
            let worth = self.random.int(6) + 1;
            self.reward(worth, me);
            wear = 1;
        }
        if h.on_ground { 2 } else { wear }
    }
    /// `FishingHook.tick`.
    pub(super) fn fish(&mut self, land: &mut dyn Land) {
        let Some(mut h) = self.hook.take() else { return };
        let rod = self.inventory.slots[self.inventory.held].name() == "fishing_rod" || self.inventory.off.name() == "fishing_rod";
        if !rod || self.dead() || distance2(h.at, self.player.pos) > 1024.0 {
            return;
        }
        h.last = h.at;
        let cell = h.at.map(|v| v.floor() as i32);
        let w = land.world();
        let deep = w.info(cell[0], cell[1], cell[2]).filter(|i| i.fluid && !i.lava).map_or(0.0, |i| {
            if w.info(cell[0], cell[1] + 1, cell[2]).is_some_and(|i| i.fluid) { 1.0 } else { i.amount as f64 / 9.0 }
        });
        let wet = deep > 0.0;
        h.life = if h.on_ground { h.life + 1 } else { 0 };
        if h.life >= 1200 {
            return;
        }
        match h.state {
            State::Flying => {
                if wet {
                    h.velocity = [h.velocity[0] * 0.3, h.velocity[1] * 0.2, h.velocity[2] * 0.3];
                    h.state = State::Bobbing;
                    self.hook = Some(h);
                    return;
                }
                let v = h.velocity;
                let l = v.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-6);
                let dir = v.map(|v| v / l);
                let met = self.mobs.iter().filter(|m| m.alive()).filter_map(|m| enter(h.at, dir, m.bounds(0.3)).map(|e| (e.0, m.id))).filter(|e| e.0 <= l).min_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((_, id)) = met {
                    let mut events = Vec::new();
                    let from = self.player.pos;
                    if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                        m.damage(0.0, Some(from), Some(Who::Player), &mut events);
                    }
                    self.carry_out(land, events);
                    h.state = State::Hooked(id);
                }
            }
            State::Hooked(id) => {
                let Some(m) = self.mobs.iter().find(|m| m.id == id && m.alive()) else {
                    h.state = State::Flying;
                    self.hook = Some(h);
                    return;
                };
                h.at = [m.at[0], m.at[1] + m.height() as f64 * 0.8, m.at[2]];
                self.hook = Some(h);
                return;
            }
            State::Bobbing => {
                let mut lift = h.at[1] + h.velocity[1] - cell[1] as f64 - deep;
                if lift.abs() < 0.01 {
                    lift += lift.signum() * 0.1;
                }
                h.velocity = [h.velocity[0] * 0.9, h.velocity[1] - lift * self.random.float() as f64 * 0.2, h.velocity[2] * 0.9];
                if h.nibble <= 0 && h.coming <= 0 {
                    h.open = true;
                } else {
                    h.open = h.open && open_water(land.world(), cell);
                }
                if wet {
                    if h.nibble > 0 {
                        h.velocity[1] -= 0.1 * self.random.float() as f64 * self.random.float() as f64;
                    }
                    self.nibble(land, &mut h, cell);
                }
            }
        }
        if !wet && h.state == State::Flying || !wet {
            h.velocity[1] -= 0.03;
        }
        let want = h.velocity.map(|v| v as f32);
        let got = sweep(h.at, want, [0.25, 0.25], land.world());
        (0..3).for_each(|i| h.at[i] += got[i] as f64);
        h.on_ground = got[1] != want[1] && want[1] < 0.0;
        if h.state == State::Flying && (h.on_ground || got[0] != want[0] || got[2] != want[2]) {
            h.velocity = [0.0; 3];
        }
        h.velocity = h.velocity.map(|v| v * 0.92);
        self.hook = Some(h);
    }
    /// `FishingHook.catchingFish`.
    fn nibble(&mut self, land: &mut dyn Land, h: &mut Hook, cell: [i32; 3]) {
        let mut speed = 1;
        let over = [cell[0], cell[1] + 1, cell[2]];
        if self.random.float() < 0.25 && self.rains_at(land.world(), over) {
            speed += 1;
        }
        if self.random.float() < 0.5 && land.light(over[0], over[1], over[2]).0 < 15 {
            speed -= 1;
        }
        if h.nibble > 0 {
            h.nibble -= 1;
            if h.nibble <= 0 {
                (h.lure, h.coming) = (0, 0);
            }
        } else if h.coming > 0 {
            h.coming -= speed;
            if h.coming > 0 {
                h.angle += self.random.triangle() * 9.188;
                let (s, c) = h.angle.to_radians().sin_cos();
                let far = h.coming as f64 * 0.1;
                let at = [h.at[0] + s as f64 * far, cell[1] as f64 + 1.0, h.at[2] + c as f64 * far];
                if self.random.float() < 0.15 {
                    self.puff(Bit::Bubble, [at[0], at[1] - 0.1, at[2]], [s, 0.1, c]);
                }
                self.puff(Bit::Fishing, at, [c * 0.04, 0.01, -s * 0.04]);
            } else {
                let pitch = 1.0 + self.random.triangle() * 0.4;
                self.say("entity.fishing_bobber.splash", h.at, 0.25, pitch);
                for _ in 0..8 {
                    let v = [self.random.triangle() * 0.2, 0.1, self.random.triangle() * 0.2];
                    self.puff(Bit::Bubble, [h.at[0], h.at[1] + 0.5, h.at[2]], v);
                    self.puff(Bit::Fishing, [h.at[0], h.at[1] + 0.5, h.at[2]], v);
                }
                h.nibble = 20 + self.random.int(21);
                h.velocity[1] -= 0.4 * (0.6 + self.random.float() as f64 * 0.4);
            }
        } else if h.lure > 0 {
            h.lure -= speed;
            let part = if h.lure < 20 { 0.15 + (20 - h.lure) as f32 * 0.05 } else if h.lure < 40 { 0.15 + (40 - h.lure) as f32 * 0.02 } else if h.lure < 60 { 0.15 + (60 - h.lure) as f32 * 0.01 } else { 0.15 };
            if self.random.float() < part {
                let (a, far) = (self.random.float() * std::f32::consts::TAU, 2.5 + self.random.float() * 3.5);
                let at = [h.at[0] + (a.sin() * far) as f64, cell[1] as f64 + 1.0, h.at[2] + (a.cos() * far) as f64];
                self.puff(Bit::Splash, at, [0.1, 0.0, 0.1]);
            }
            if h.lure <= 0 {
                h.angle = self.random.float() * 360.0;
                h.coming = 20 + self.random.int(61);
            }
        } else {
            h.lure = 100 + self.random.int(501) - h.quick;
        }
    }
}
/// `FishingHook.calculateOpenWater`: five by five of open water, with two of air over it.
fn open_water(w: &dyn World, c: [i32; 3]) -> bool {
    let kind = |y: i32| {
        let mut seen = None;
        for x in -2..=2 {
            for z in -2..=2 {
                let Some(i) = w.info(c[0] + x, c[1] + y, c[2] + z) else { return 2 };
                let k = if i.fluid && !i.wet && !i.lava && i.amount >= 8 { 1 } else if i.boxes.is_empty() && !i.fluid || i.block == "lily_pad" { 0 } else { return 2 };
                if *seen.get_or_insert(k) != k {
                    return 2;
                }
            }
        }
        seen.unwrap_or(2)
    };
    let mut was = 2;
    for y in -1..=2 {
        let k = kind(y);
        match k {
            2 => return false,
            0 if was == 2 => return false,
            1 if was == 0 => return false,
            _ => {}
        }
        was = k;
    }
    true
}
