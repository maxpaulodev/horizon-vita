//! A sulfur cube that has swallowed a block is a ball: what `sulfur_cube_archetype` makes of each block, and how it rolls,
//! bounces and is kicked.
use super::goals::Cx;
use super::{Event, Mob, Species, Who, distance2, flag};
use crate::blocks::World;
use crate::math::Vec3;
use crate::player::sweep;

pub(super) struct Ball {
    /// `knockback_resistance`, `bounciness`, and what is left of the ground's friction and the air's drag.
    firm: f32,
    bounce: f32,
    slip: f32,
    drag: f32,
    floats: bool,
    /// How hard a blow sends it off, along and up.
    power: [f32; 2],
    /// The sound of a kick, from which speed on, and how long until the next.
    push: &'static str,
    least: f32,
    wait: i32,
    hit: &'static str,
}
macro_rules! ball {
    ($name:literal, $firm:expr, $bounce:expr, $slip:expr, $drag:expr, $floats:expr, $power:expr, $wait:expr, $least:expr) => {
        Ball { firm: $firm, bounce: $bounce, slip: 1.0 + $slip, drag: 1.0 + $drag, floats: $floats, power: $power, push: concat!("entity.sulfur_cube.", $name, ".push"), least: $least, wait: $wait, hit: concat!("entity.sulfur_cube.", $name, ".hit") }
    };
}
impl Ball {
    /// By the block's name, as the tags of the same names sort them.
    fn of(n: &str) -> Self {
        let has = |all: &[&str]| all.iter().any(|w| n.contains(w));
        let metal = has(&["copper", "iron", "gold", "netherite", "ancient_debris"]) && !has(&["pressure", "gilded"]);
        match n {
            "blue_ice" => ball!("cold", 0.5, 0.1, -0.95, -0.99, false, [0.6625, 0.09], 20, 0.05),
            "tnt" => ball!("explosive", -1.0, 0.5, -0.7, -0.7, true, [0.4125, 0.09], 14, 0.1),
            "magma_block" => ball!("hot", -1.0, 0.5, -0.7, -0.9, true, [0.4125, 0.09], 14, 0.2),
            "honeycomb_block" => ball!("sticky", -2.0, 0.0, 1.0, -0.99, false, [0.4125, 0.09], 10, 0.05),
            "soul_sand" | "soul_soil" => ball!("high_resistance", 0.7, 0.2, 0.0, -0.99, false, [0.4125, 0.09], 14, 0.03),
            "snow_block" => ball!("fast_sliding", 0.5, 0.1, -0.95, -0.99, false, [0.6625, 0.09], 20, 0.05),
            "mycelium" | "shroomlight" | "mushroom_stem" => ball!("slow_sliding", 0.8, 0.1, -0.95, -0.99, false, [0.4125, 0.09], 20, 0.02),
            "sponge" | "wet_sponge" | "dried_kelp_block" | "moss_block" | "pale_moss_block" | "melon" | "hay_block" | "jack_o_lantern" => ball!("fast_flat", -1.0, 0.5, -0.8, -0.99, false, [0.9125, 0.09], 18, 0.03),
            "mud" | "packed_mud" | "muddy_mangrove_roots" | "coal_block" | "podzol" | "grass_block" | "clay" | "bone_block" => ball!("regular", -1.0, 0.5, -0.7, -0.9, true, [0.4125, 0.09], 10, 0.2),
            _ if n.ends_with("dirt") || n.ends_with("concrete_powder") => ball!("regular", -1.0, 0.5, -0.7, -0.9, true, [0.4125, 0.09], 10, 0.2),
            _ if n.ends_with("_wool") => ball!("light", -1.0, 1.0, -0.7, 0.8, true, [0.4125, 0.18], 14, 0.2),
            _ if has(&["planks", "_log", "_wood", "_hyphae", "bamboo_mosaic", "bamboo_block", "_stem"]) => ball!("bouncy", -2.0, 0.9, -0.7, -0.99, true, [0.4125, 0.105], 14, 0.3),
            _ if has(&["packed_ice", "snow_bricks"]) => ball!("fast_sliding", 0.5, 0.1, -0.95, -0.99, false, [0.6625, 0.09], 20, 0.05),
            _ if has(&["mushroom_block", "wart_block"]) => ball!("slow_sliding", 0.8, 0.1, -0.95, -0.99, false, [0.4125, 0.09], 20, 0.02),
            _ if has(&["coral_block", "froglight", "pumpkin", "resin"]) => ball!("fast_flat", -1.0, 0.5, -0.8, -0.99, false, [0.9125, 0.09], 18, 0.03),
            _ if metal => ball!("slow_flat", 0.5, 0.4, -0.6, -0.9, false, [0.4125, 0.105], 18, 0.03),
            _ => ball!("slow_bouncy", 0.4, 0.6, -0.7, -0.95, false, [0.4125, 0.24], 10, 0.05),
        }
    }
}
/// `computeModifiedFriction`.
fn less(friction: f32, by: f32) -> f32 {
    (1.0 - (1.0 - friction) * by).clamp(0.0, 1.0)
}

impl Mob {
    pub fn is_ball(&self) -> bool {
        self.species == Species::SulfurCube && self.carries != 0
    }
    fn ball(&self, w: &dyn World) -> Ball {
        Ball::of(&w.blocks().get(self.carries).block)
    }
    /// `LivingEntity.travelInAir` and `Entity.restituteMovementAfterCollisions` for one that does nothing itself.
    pub(super) fn roll(&mut self, w: &dyn World) {
        let b = self.ball(w);
        let ground = w.info(self.at[0].floor() as i32, (self.at[1] - 0.500_001).floor() as i32, self.at[2].floor() as i32).map_or(0.6, |i| i.feel.friction);
        let slip = if self.on_ground { less(ground, b.slip) } else { 1.0 };
        let want = self.velocity;
        let got = sweep(self.at, want, [self.width(), self.height()], w);
        (0..3).for_each(|i| self.at[i] += got[i] as f64);
        let mut v = want;
        for i in [0, 2] {
            if got[i] != want[i] {
                v[i] = -want[i] * b.bounce;
            }
        }
        self.bumped = got[0] != want[0] || got[2] != want[2];
        let landed = want[1] < 0.0 && got[1] != want[1];
        self.on_ground = landed || self.on_ground && want[1] == 0.0;
        if got[1] != want[1] {
            let back = if landed && -want[1] <= 0.08 { 0.0 } else { b.bounce };
            let part = got[1] / want[1];
            let air = less(0.98, b.drag);
            v[1] = if back > 0.0 { (part * 0.08 - want[1]) * (1.0 + part * (air - 1.0)) * back } else { 0.0 };
        }
        self.fall = 0.0;
        if self.wet {
            v = [v[0] * 0.8, v[1] * 0.8 - 0.005, v[2] * 0.8];
            let y = self.at[1].floor() as i32;
            let (x, z) = (self.at[0].floor() as i32, self.at[2].floor() as i32);
            let top = (y..y + 3).take_while(|&y| w.info(x, y, z).is_some_and(|i| i.fluid)).last().map_or(0.0, |y| y as f32 + 0.89);
            let deep = top - self.at[1] as f32 - 0.4 + 0.2 * (self.age as f32 * 0.4).sin();
            if b.floats && deep > 0.0 {
                v[1] += deep.min(1.0) * 0.04;
            }
        } else {
            let along = slip * less(0.91, b.drag);
            v = [v[0] * along, (v[1] - 0.08) * less(0.98, b.drag), v[2] * along];
        }
        self.velocity = v;
        // It turns to the nearest side.
        let off = (self.yaw + 45.0).rem_euclid(90.0) - 45.0;
        self.yaw -= off;
        (self.head_yaw, self.body_yaw) = (self.yaw, self.yaw);
    }
    /// `SulfurCube.playerPush`: whoever walks into it pushes it along; and the fuse of one with TNT inside, `count[4]`.
    pub(super) fn roll_on(&mut self, cx: &mut Cx) {
        let b = self.ball(cx.w);
        self.count[5] = (self.count[5] - 1).max(0);
        let p = cx.player;
        let d = [(self.at[0] - p.at[0]) as f32, (self.at[2] - p.at[2]) as f32];
        let l = d[0].hypot(d[1]);
        if p.alive && l < 1.3 && p.at[1] <= self.at[1] + self.height() as f64 && p.at[1] + 1.8 > self.at[1] {
            let give = (1.0 - b.firm).max(0.0);
            let speed = (p.velocity.iter().map(|v| v * v).sum::<f32>().sqrt() * 0.6).clamp(0.0, 0.5);
            let l = l.max(1e-3);
            let v: Vec3 = [d[0] / l * give * speed, if self.on_ground { give * 0.3 * speed } else { 0.0 }, d[1] / l * give * speed];
            if v.iter().map(|v| v * v).sum::<f32>() > b.least * b.least && self.count[5] == 0 {
                self.count[5] = b.wait;
                self.say(b.push, cx.events);
            }
            (0..3).for_each(|i| self.velocity[i] += v[i]);
            if p.hunted && self.age % 10 == 0 && cx.w.blocks().get(self.carries).block == "magma_block" {
                cx.events.push(Event::Hurt { who: Who::Player, damage: 1.0, from: self.at, by: self.id, ill: None, push: 0.0 });
            }
        }
        if self.count[4] > 0 {
            self.count[4] -= 1;
            if self.count[4] == 0 {
                (self.health, self.dying, self.carries) = (0.0, 20, 0);
                cx.events.push(Event::Explode { at: self.at, power: 3.0 });
            }
        } else if self.fire > 0 {
            self.prime(cx.w, 120, cx.events);
        }
    }
    /// `SulfurCube.primeTime`. Returns whether there is something to go off.
    pub fn prime(&mut self, w: &dyn World, fuse: i32, events: &mut Vec<Event>) -> bool {
        if !self.is_ball() || self.count[4] > 0 || w.blocks().get(self.carries).block != "tnt" {
            return false;
        }
        self.count[4] = fuse;
        self.set(flag::KEEP, true);
        self.say("entity.tnt.primed", events);
        true
    }
    /// `SulfurCube.knockback`: where it goes depends on where it is hit, from what height, and how hard.
    pub fn kick(&mut self, w: &dyn World, damage: f32, eye: [f64; 3], feet: [f64; 3], sight: Vec3, events: &mut Vec<Event>) {
        let b = self.ball(w);
        let turn = |v: [f32; 2], a: f32| {
            let (s, c) = a.sin_cos();
            [v[0] * c + v[1] * s, v[1] * c - v[0] * s]
        };
        let h = self.height() as f64;
        let to = |y: f64| -> [f32; 3] {
            let d = [self.at[0] - eye[0], self.at[1] + y - eye[1], self.at[2] - eye[2]];
            let l = d.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-6);
            d.map(|v| (v / l) as f32)
        };
        let middle = to(h / 2.0);
        // To the side of where one aims past its middle.
        let off = (sight[0] * middle[2] - sight[2] * middle[0]).atan2(sight[0] * middle[0] + sight[2] * middle[2]);
        let away = turn([(feet[0] - self.at[0]) as f32, (feet[2] - self.at[2]) as f32], off * 1.6);
        // Hit low it goes up, hit high it goes along.
        let (top, foot) = (to(h)[1], to(0.0)[1]);
        let where_ = if (foot - top).abs() < 1e-6 { 0.0 } else { (-1.0 + 2.0 * (sight[1] - top) / (foot - top)).clamp(-1.0, 1.0) };
        let part = where_ * 0.5;
        let power = [b.power[0] * (1.0 - part), b.power[1] * (1.0 + part)];
        let d = [self.at[0] - feet[0], self.at[1] - feet[1], self.at[2] - feet[2]];
        let slope = (-d[1]).atan2(d[0].hypot(d[2])) as f32;
        let mut power = turn(power, -slope * 0.8);
        let most = (power[0].abs() / b.power[0]).max(power[1].abs() / b.power[1]);
        if most > 1.0 {
            power = power.map(|p| p / most);
        }
        let hard = damage.max(0.0).sqrt() * (1.0 - b.firm);
        let along = power[0] * hard * 0.4;
        let l = away[0].hypot(away[1]).max(1e-4);
        self.velocity = [self.velocity[0] - away[0] / l * along, self.velocity[1] + power[1] * hard * 1.2, self.velocity[2] - away[1] / l * along];
        self.on_ground = false;
        self.say(b.hit, events);
    }
    /// The same from anything else that strikes it from somewhere.
    pub fn bat(&mut self, w: &dyn World, damage: f32, from: [f64; 3], events: &mut Vec<Event>) {
        let l = distance2(self.at, from).sqrt().max(1e-3);
        let sight = std::array::from_fn(|i| ((self.at[i] - from[i]) / l) as f32);
        self.kick(w, damage, from, from, sight, events);
    }
}
