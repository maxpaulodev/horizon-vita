//! Things that lie about (`ItemEntity`): how they fall, float and burn, how they join their like, and how the player
//! takes them up.
use super::craft::free;
use super::*;
use crate::currents::bath;

/// `ItemEntity.LIFETIME`: five minutes.
const LIFETIME: i32 = 6000;
/// The game has no such number. More than several blasts leave; the oldest make way.
const MOST: usize = 512;
const SIZE: [f32; 2] = [0.25, 0.25];

/// A stack that lies about.
#[derive(Clone, Copy, Debug)]
pub struct Drop {
    pub stack: Stack,
    pub at: [f64; 3],
    pub last: [f64; 3],
    pub velocity: Vec3,
    /// `age`: what it takes from its like when it joins them, up to [`LIFETIME`].
    pub age: i32,
    /// `pickupDelay`.
    pub wait: i32,
    /// `tickCount`, for how it turns and bobs, and `bobOffs`.
    pub ticks: u32,
    pub phase: f32,
    health: i32,
    burning: i32,
    on_ground: bool,
}
impl Drop {
    fn new(stack: Stack, at: [f64; 3], velocity: Vec3, wait: i32, phase: f32) -> Self {
        Self { stack, at, last: at, velocity, age: 0, wait, ticks: 0, phase, health: 5, burning: 0, on_ground: false }
    }
    /// `getSpin`: how far it has turned, in radians.
    pub fn spin(&self, part: f32) -> f32 {
        (self.ticks as f32 + part) / 20.0 + self.phase
    }
    /// `hurtServer`. Whether that is the end of it.
    pub(super) fn hurt(&mut self, by: f32) -> bool {
        self.health = (self.health as f32 - by) as i32;
        self.health <= 0
    }
    fn mergeable(&self) -> bool {
        !self.stack.empty() && self.age < LIFETIME && self.stack.count < items::most(self.stack.item)
    }
    /// `getBoundingBox().inflate(0.5, 0.0, 0.5)`.
    fn beside(&self, o: &Drop) -> bool {
        (self.at[0] - o.at[0]).abs() < 0.75 && (self.at[1] - o.at[1]).abs() < 0.25 && (self.at[2] - o.at[2]).abs() < 0.75
    }
}
/// `areMergable`: alike, and together no more than one stack.
fn alike(a: &Stack, b: &Stack) -> bool {
    a.like(b) && a.count as u32 + b.count as u32 <= items::most(a.item) as u32
}
/// `damage_resistant` of `is_fire`, as `items.json` has it.
fn fireproof(name: &str) -> bool {
    name.starts_with("netherite_") || name == "ancient_debris"
}

impl Sim {
    /// `new ItemEntity`: something springs from a place.
    pub fn drop(&mut self, stack: Stack, at: [f64; 3]) {
        let velocity = [self.random.float() * 0.2 - 0.1, 0.2, self.random.float() * 0.2 - 0.1];
        self.drop_at(stack, at, velocity, 10);
    }
    /// The same with a speed of its own, and ticks before anyone can have it.
    pub fn drop_at(&mut self, stack: Stack, at: [f64; 3], velocity: Vec3, wait: i32) {
        if stack.empty() {
            return;
        }
        if self.drops.len() >= MOST {
            self.drops.remove(0);
        }
        let phase = self.random.float() * std::f32::consts::TAU;
        self.drops.push(Drop::new(stack, at, velocity, wait, phase));
    }
    /// `Block.popResource`: out of a block. What a blast leaves is heaped up first (`ServerExplosion.addOrAppendStack`).
    pub(super) fn pop(&mut self, mut stack: Stack, p: [i32; 3]) {
        if self.heaping {
            for (_, s) in &mut self.heap {
                if alike(s, &stack) {
                    let n = 16u8.saturating_sub(s.count).min(stack.count);
                    (s.count, stack.count) = (s.count + n, stack.count - n);
                }
            }
            if !stack.empty() {
                self.heap.push((p, stack));
            }
            return;
        }
        let mut off = || self.random.double() * 0.5 - 0.25;
        let at = [p[0] as f64 + 0.5 + off(), p[1] as f64 + 0.375 + off(), p[2] as f64 + 0.5 + off()];
        self.drop(stack, at);
    }
    /// What a blast has heaped up lies there now.
    pub(super) fn drop_heap(&mut self) {
        for (p, s) in std::mem::take(&mut self.heap) {
            self.pop(s, p);
        }
    }
    /// `Containers.dropItemStack`: out of a chest that is gone, in handfuls.
    pub(super) fn spill(&mut self, mut stack: Stack, p: [i32; 3]) {
        let mut off = || self.random.double() * 0.75;
        let at = [p[0] as f64 + off() + 0.125, p[1] as f64 + off(), p[2] as f64 + off() + 0.125];
        while !stack.empty() {
            let n = (self.random.int(21) + 10).min(stack.count as i32) as u8;
            stack.count -= n;
            let velocity = [0.0, 0.2, 0.0].map(|v| v + self.random.triangle() * 0.11485);
            self.drop_at(Stack { count: n, ..stack }, at, velocity, 0);
        }
    }

    /// `ItemEntity.tick` for all of them, and `Player.touch`.
    pub(super) fn lie(&mut self, land: &dyn Land) {
        let w = land.world();
        let wet_sky = self.weather.raining;
        let me = self.player.pos;
        let (tall, alive) = (self.player.height() as f64, !self.dead());
        self.picked_up.retain_mut(|t| {
            t.1 += 1;
            t.1 < 3
        });
        let mut all = std::mem::take(&mut self.drops);
        let mut picked = false;
        for i in 0..all.len() {
            let d = &mut all[i];
            let cell = d.at.map(|v| v.floor() as i32);
            // Where nothing is loaded nothing happens.
            if d.stack.empty() || w.block(cell[0], cell[1], cell[2]).is_none() {
                continue;
            }
            d.last = d.at;
            d.ticks += 1;
            d.wait = (d.wait - 1).max(0);
            let soaked = bath(w, d.at, SIZE, d.velocity.map(f64::from));
            // The game asks the current twice a tick.
            (0..3).for_each(|k| d.velocity[k] += soaked.by[k] as f32 * 2.0);
            let v = &mut d.velocity;
            if soaked.water > 0.1 || soaked.lava > 0.1 {
                let keep = if soaked.water > 0.1 { 0.99 } else { 0.95 };
                *v = [v[0] * keep, v[1] + if v[1] < 0.06 { 5e-4 } else { 0.0 }, v[2] * keep];
            } else {
                v[1] -= 0.04;
            }
            let resting = d.on_ground && v[0] * v[0] + v[2] * v[2] <= 1e-5;
            if !resting || (d.ticks as usize + i).is_multiple_of(4) {
                Self::shift(w, d, &mut self.random);
            }
            if self.scorch(w, i, &mut all, &soaked, wet_sky) {
                all[i].stack.count = 0;
                continue;
            }
            let d = &all[i];
            let moved = d.last.map(f64::floor) != d.at.map(f64::floor);
            if d.ticks.is_multiple_of(if moved { 2 } else { 40 }) {
                merge(&mut all, i);
            }
            let d = &mut all[i];
            d.age += 1;
            if d.age >= LIFETIME || d.at[1] < land.heights().0 as f64 - 64.0 {
                d.stack.count = 0;
            }
            // `Player.aiStep`: its box grown by one across and a half up and down.
            let by: [f64; 3] = std::array::from_fn(|k| d.at[k] - me[k]);
            if alive && d.wait == 0 && !d.stack.empty() && by[0].abs() < 1.425 && by[2].abs() < 1.425 && by[1] > -0.75 && by[1] < tall + 0.5 {
                let left = self.inventory.give(d.stack).count;
                if left < d.stack.count {
                    picked = true;
                    self.picked_up.push((*d, 0));
                }
                d.stack.count = left;
            }
        }
        all.retain(|d| !d.stack.empty());
        all.append(&mut self.drops);
        self.drops = all;
        if picked {
            let pitch = (self.random.triangle() * 0.7 + 1.0) * 2.0;
            self.say("entity.item.pickup", me, 0.2, pitch);
        }
    }

    /// `Entity.move` and what the ground and the air leave of its speed.
    fn shift(w: &dyn World, d: &mut Drop, random: &mut Random) {
        let around = |at: [f64; 3]| [at[0] - 0.125, at[1], at[2] - 0.125, at[0] + 0.125, at[1] + 0.25, at[2] + 0.125];
        let v = &mut d.velocity;
        if !free(w, around(d.at)) {
            // `moveTowardsClosestSpace`: inside a block it is pushed out of it, never down.
            let p = [d.at[0], d.at[1] + 0.125, d.at[2]];
            let cell = p.map(|v| v.floor() as i32);
            let far = |axis: usize, up: bool| { let f = p[axis] - cell[axis] as f64; if up { 1.0 - f } else { f } };
            let open = |axis: usize, up: bool| {
                let mut c = cell;
                c[axis] += if up { 1 } else { -1 };
                w.info(c[0], c[1], c[2]).is_some_and(|i| i.boxes[..] != [[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]])
            };
            let way = [(2, false), (2, true), (0, false), (0, true), (1, true)].into_iter().filter(|o| open(o.0, o.1)).min_by(|a, b| far(a.0, a.1).total_cmp(&far(b.0, b.1))).unwrap_or((1, true));
            let pace = random.float() * 0.2 + 0.1;
            *v = v.map(|v| v * 0.75);
            v[way.0] = if way.1 { pace } else { -pace };
            (0..3).for_each(|k| d.at[k] += v[k] as f64);
            *v = v.map(|v| v * 0.98);
            return;
        }
        let cell = d.at.map(|v| v.floor() as i32);
        // A cobweb holds it.
        let hold = w.info(cell[0], cell[1], cell[2]).map_or([0.0; 3], |i| i.feel.hold);
        let held = hold != [0.0; 3];
        let by = if held { std::array::from_fn(|k| v[k] * hold[k]) } else { *v };
        let got = sweep(d.at, by, SIZE, w);
        (0..3).for_each(|k| d.at[k] += got[k] as f64);
        d.on_ground = by[1] < 0.0 && got[1] != by[1];
        if held {
            *v = [0.0; 3];
        }
        (0..3).for_each(|k| if got[k] != by[k] { v[k] = 0.0 });
        let keep = if d.on_ground {
            let under = [d.at[0], d.at[1] - 0.500001, d.at[2]].map(|v| v.floor() as i32);
            0.98 * w.info(under[0], under[1], under[2]).map_or(0.6, |i| i.feel.friction)
        } else {
            0.98
        };
        *v = [v[0] * keep, v[1] * 0.98, v[2] * keep];
    }

    /// What the blocks it is in do to it: lava, fire, cactus and bubbles. Whether nothing is left.
    fn scorch(&mut self, w: &dyn World, i: usize, all: &mut [Drop], soaked: &crate::currents::Bath, rain: bool) -> bool {
        let d = &mut all[i];
        let mut harm = 0.0;
        let mut burns = soaked.lava > 0.0;
        let (lo, hi) = ([d.at[0] - 0.125 + 1e-5, d.at[1] + 1e-5, d.at[2] - 0.125 + 1e-5], [d.at[0] + 0.125 - 1e-5, d.at[1] + 0.25 - 1e-5, d.at[2] + 0.125 - 1e-5]);
        let (a, b) = (lo.map(|v| v.floor() as i32), hi.map(|v| v.floor() as i32));
        for y in a[1]..=b[1] {
            for z in a[2]..=b[2] {
                for x in a[0]..=b[0] {
                    let Some(id) = w.block(x, y, z).filter(|&b| b != 0) else { continue };
                    match w.blocks().get(id).block {
                        "cactus" => harm += 1.0,
                        "fire" => burns = true,
                        "soul_fire" => (burns, harm) = (true, harm + if fireproof(d.stack.name()) { 0.0 } else { 1.0 }),
                        "bubble_column" => {
                            // `BubbleColumnBlock.entityInside`, over its end and within it.
                            let end = w.block(x, y + 1, z) == Some(0);
                            let v = &mut d.velocity[1];
                            *v = match (w.blocks().property(id, "drag") == Some("true"), end) {
                                (true, true) => (*v - 0.03).max(-0.9),
                                (true, false) => (*v - 0.03).max(-0.3),
                                (false, true) => (*v + 0.1).min(1.8),
                                (false, false) => (*v + 0.06).min(0.7),
                            };
                        }
                        _ => {}
                    }
                }
            }
        }
        if fireproof(d.stack.name()) {
            burns = false;
            d.burning = 0;
        }
        if burns {
            d.burning = 160;
            harm += if soaked.lava > 0.0 { 4.0 } else { 1.0 };
        } else if d.burning > 0 {
            d.burning = if soaked.water > 0.0 || rain && w.light(a[0], a[1], a[2]).0 == 15 { 0 } else { d.burning - 1 };
            harm += (d.burning % 20 == 1) as i32 as f32;
        }
        let (gone, at) = (harm > 0.0 && d.hurt(harm), d.at);
        if gone && soaked.lava > 0.0 {
            let pitch = 2.0 + self.random.float() * 0.4;
            self.say("entity.generic.burn", at, 0.4, pitch);
        }
        gone
    }
}

/// `mergeWithNeighbours`: the smaller goes over to the larger.
fn merge(all: &mut [Drop], i: usize) {
    for j in 0..all.len() {
        if j == i || !all[i].mergeable() || !all[j].mergeable() || !all[i].beside(&all[j]) || !alike(&all[i].stack, &all[j].stack) {
            continue;
        }
        let (to, from) = if all[j].stack.count < all[i].stack.count { (i, j) } else { (j, i) };
        let f = all[from];
        let t = &mut all[to];
        t.stack.count += f.stack.count;
        (t.wait, t.age) = (t.wait.max(f.wait), t.age.min(f.age));
        all[from].stack.count = 0;
        if from == i {
            break;
        }
    }
}
