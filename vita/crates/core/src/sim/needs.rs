//! What the player must bear: hunger, blows, fire, drowning, and what armour keeps off.
use super::*;

/// `FoodData`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Needs {
    pub food: i32,
    /// Saturation: used up before the food is.
    pub rest: f32,
    /// Exhaustion: at 4 it costs a point.
    pub tired: f32,
    pub tick: i32,
}
impl Default for Needs {
    fn default() -> Self {
        Self { food: 20, rest: 5.0, tired: 0.0, tick: 0 }
    }
}
/// Why the player is hurt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cause {
    /// Struck from there: armour helps, and one is thrown back.
    Blow([f64; 3]),
    /// Lava, flames, thorns: armour helps.
    Touch,
    /// A fall, hunger, want of air.
    Own,
}

impl Sim {
    pub fn tire(&mut self, by: f32) {
        if self.survival {
            self.needs.tired = (self.needs.tired + by).min(40.0);
        }
    }
    pub(super) fn eat(&mut self, food: u8, rest: f32) {
        self.needs.food = (self.needs.food + food as i32).min(20);
        self.needs.rest = (self.needs.rest + rest).min(self.needs.food as f32);
    }
    /// `FoodData.tick`, at normal difficulty.
    fn hunger(&mut self) {
        let n = &mut self.needs;
        if n.tired > 4.0 {
            n.tired -= 4.0;
            if n.rest > 0.0 { n.rest = (n.rest - 1.0).max(0.0) } else { n.food = (n.food - 1).max(0) }
        }
        let hurt = self.health < HEALTH;
        n.tick += 1;
        if n.food >= 20 && n.rest > 0.0 && hurt {
            if n.tick >= 10 {
                let by = n.rest.min(6.0);
                (n.tick, n.tired) = (0, n.tired + by);
                self.health = (self.health + by / 6.0).min(HEALTH);
            }
        } else if n.food >= 18 && hurt {
            if n.tick >= 80 {
                (n.tick, n.tired) = (0, n.tired + 6.0);
                self.health = (self.health + 1.0).min(HEALTH);
            }
        } else if n.food <= 0 {
            if n.tick >= 80 {
                n.tick = 0;
                if self.health > 1.0 {
                    self.harm(1.0, Cause::Own);
                }
            }
        } else {
            n.tick = 0;
        }
    }

    /// All that wears on the player in a tick, after it has moved.
    pub(super) fn suffer(&mut self, land: &mut dyn Land) {
        let p = &self.player;
        let at = p.pos;
        if !self.survival {
            (self.health, self.air, self.fire, self.needs) = (HEALTH, AIR, 0, Needs::default());
            return;
        }
        let went = ((at[0] - p.last[0]).powi(2) + (at[2] - p.last[2]).powi(2)).sqrt() as f32;
        let (jumped, wet) = (p.jumped, p.wet);
        if wet {
            self.tire(0.01 * went);
        } else if self.sprinting {
            self.tire(0.1 * went);
        }
        if jumped {
            self.tire(if self.sprinting { 0.2 } else { 0.05 });
        }
        if let Some(fall) = self.player.landed
            && fall > 3.0
        {
            self.say(if fall > 7.0 { "entity.player.big_fall" } else { "entity.player.small_fall" }, at, 1.0, 1.0);
            if let Some(id) = trodden(land.world(), at) {
                self.sound(Sound::Block(Deed::Fall, id), at);
            }
            let under = land.info(at[0].floor() as i32, (at[1] - 0.2).floor() as i32, at[2].floor() as i32);
            let soft = under.is_some_and(|i| i.block == "hay_block" || i.block == "honey_block");
            self.harm((fall - 3.0).ceil() * if soft { 0.2 } else { 1.0 }, Cause::Own);
        }
        let eye = [at[0], at[1] + self.player.pose.eye() as f64, at[2]].map(|v| v.floor() as i32);
        if land.info(eye[0], eye[1], eye[2]).is_some_and(|i| i.fluid && !i.lava) {
            self.air -= 1;
            if self.air <= -20 {
                self.air = 0;
                self.harm(2.0, Cause::Own);
            }
        } else {
            self.air = (self.air + 4).min(AIR);
        }
        // What the body touches.
        let r = WIDTH as f64 / 2.0 + 0.01;
        let (lo, hi) = ([at[0] - r, at[1] + 0.01, at[2] - r].map(|v| v.floor() as i32), [at[0] + r, at[1] + self.player.height() as f64 - 0.01, at[2] + r].map(|v| v.floor() as i32));
        let (mut lava, mut flames, mut thorns, mut water) = (false, false, false, false);
        for (x, y, z) in (lo[0]..=hi[0]).flat_map(|x| (lo[1]..=hi[1]).flat_map(move |y| (lo[2]..=hi[2]).map(move |z| (x, y, z)))) {
            let Some(i) = land.info(x, y, z) else { continue };
            lava |= i.lava;
            water |= i.fluid && !i.lava;
            flames |= i.kind == Kind::Fire;
            thorns |= i.kind == Kind::Cactus || i.kind == Kind::Berry && went > 0.003;
        }
        if lava {
            self.fire = 300;
            self.harm(4.0, Cause::Touch);
        } else if flames {
            self.fire = self.fire.max(160);
            self.harm(1.0, Cause::Touch);
        }
        if thorns {
            self.harm(1.0, Cause::Touch);
        }
        if water {
            self.fire = 0;
        }
        if self.fire > 0 {
            self.fire -= 1;
            if self.fire % 20 == 0 && !lava {
                self.harm(1.0, Cause::Own);
            }
        }
        self.hunger();
        if at[1] < land.heights().0 as f64 - 24.0 {
            self.health = 0.0;
            self.harm_done();
        }
    }

    pub fn harm(&mut self, damage: f32, cause: Cause) {
        if !self.survival || self.dead() || self.hurt > 0 {
            return;
        }
        let mut damage = damage;
        if cause != Cause::Own {
            // `CombatRules.getDamageAfterAbsorb`.
            let (points, tough) = self.inventory.guard();
            let kept = (points - damage / (2.0 + tough / 4.0)).clamp(points * 0.2, 20.0);
            let worn = (damage / 4.0).max(1.0) as u16;
            damage *= 1.0 - kept / 25.0;
            for a in &mut self.inventory.armor {
                items::wear(a, worn);
            }
        }
        self.tire(0.1);
        self.health = (self.health - damage).max(0.0);
        (self.hurt, self.calm) = (10, 0);
        if let Cause::Blow(f) = cause {
            let (x, z) = ((f[0] - self.player.pos[0]) as f32, (f[2] - self.player.pos[2]) as f32);
            let l = (x * x + z * z).sqrt().max(1e-3);
            let v = &mut self.player.velocity;
            *v = [v[0] / 2.0 - x / l * 0.4, 0.4, v[2] / 2.0 - z / l * 0.4];
        }
        let at = self.player.pos;
        self.sound(Sound::Named(if self.dead() { "entity.player.death" } else if self.fire > 0 && cause == Cause::Touch { "entity.player.hurt_on_fire" } else if self.air <= 0 { "entity.player.hurt_drown" } else { "entity.player.hurt" }), at);
        self.harm_done();
    }
    fn harm_done(&mut self) {
        if self.dead() {
            (self.mining, self.eating, self.drawing) = (None, 0, 0);
            self.shut();
            self.forfeit();
            // All one had lies where one fell.
            let at = [self.player.pos[0], self.player.pos[1] + 0.5, self.player.pos[2]];
            let all: Vec<Stack> = self.inventory.slots.iter_mut().chain(&mut self.inventory.armor).map(std::mem::take).filter(|s| !s.empty()).collect();
            for s in all {
                let angle = self.random.float() * std::f32::consts::TAU;
                let far = self.random.double() * 0.6;
                self.drop(s, [at[0] + angle.sin() as f64 * far, at[1], at[2] + angle.cos() as f64 * far]);
            }
        }
    }
    /// Closes the open window; what has no room falls to the ground.
    pub fn shut(&mut self) {
        self.close_sales();
        if let Some(mut w) = self.window.take() {
            let at = self.eye();
            if let crate::window::Kind::Chest(p, _) = w.kind {
                let pitch = 0.9 + self.random.float() * 0.1;
                self.say("block.chest.close", middle(p), 0.5, pitch);
            }
            if let crate::window::Kind::Shelf(p, s @ (crate::window::Shelf::Box | crate::window::Shelf::Ender)) = w.kind {
                let pitch = 0.9 + self.random.float() * 0.1;
                self.say(if s == crate::window::Shelf::Box { "block.shulker_box.close" } else { "block.ender_chest.close" }, middle(p), 0.5, pitch);
            }
            w.close(&mut self.inventory).into_iter().for_each(|s| self.drop(s, at));
        }
    }
}
