//! What the player must bear: hunger, blows, fire, drowning, and what armour keeps off.
use super::*;
use crate::mobs::flag;
use crate::sound::Hum;
use super::craft::{Make, PLAYER};
use crate::effects as fx;
use crate::enchant::Harm;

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
    /// An explosion: armour helps, and the push comes with it.
    Blast,
    /// Cactus, thorns, lightning: armour helps.
    Touch,
    /// Lava and flames one stands in; armour helps against these too, and flames on oneself, where it does not.
    Flame,
    Burn,
    /// The end of a fall.
    Fall,
    /// Hunger, want of air, magic.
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
    /// What is underfoot: magma, soul sand under quick boots, water that freezes under others, and loose snow all round.
    fn trample(&mut self, land: &mut dyn Land, at: [f64; 3]) {
        let boots = self.inventory.armor[3];
        let [x, y, z] = [at[0], at[1] - 0.2, at[2]].map(|v| v.floor() as i32);
        let under = land.info(x, y, z).map_or("", |i| i.block);
        self.on_soul = matches!(under, "soul_sand" | "soul_soil");
        if self.on_soul && self.player.on_ground && enchant::of(&boots, "soul_speed") > 0 && self.player.walked - self.walked > 1.5 && self.random.float() < 0.04 {
            items::wear(&mut self.inventory.armor[3], 1);
        }
        let frost = enchant::of(&boots, "frost_walker") as i32;
        if self.player.on_ground && under == "magma_block" && !self.sneaking && frost == 0 {
            self.harm(1.0, Cause::Flame);
        }
        if frost > 0 && self.player.on_ground && let Some(ice) = land.blocks().state("frosted_ice[age=0]") {
            let r = (2 + frost).min(16);
            let floor = at[1].floor() as i32 - 1;
            for (dx, dz) in (-r..=r).flat_map(|x| (-r..=r).map(move |z| (x, z))).filter(|d| d.0 * d.0 + d.1 * d.1 <= r * r) {
                let p = [at[0].floor() as i32 + dx, floor, at[2].floor() as i32 + dz];
                let still = land.info(p[0], p[1], p[2]).is_some_and(|i| i.fluid && !i.wet && !i.lava && i.amount >= 8 && !i.falling);
                if still && land.block(p[0], p[1] + 1, p[2]) == Some(0) {
                    self.change(land, p, ice);
                }
            }
        }
        // `PowderSnowBlock.entityInside`: it puts out who burns, and is gone with that.
        if self.player.snowed && self.fire > 0 {
            self.fire = 0;
            for p in [at, [at[0], at[1] + 1.0, at[2]]].map(|p| p.map(|v| v.floor() as i32)) {
                if land.info(p[0], p[1], p[2]).is_some_and(|i| i.block == "powder_snow") {
                    self.change(land, p, 0);
                }
            }
        }
    }
    /// Wings on the back: they wear a little every second (`LivingEntity.updateFallFlying`).
    pub(super) fn glide_on(&mut self) {
        if !self.player.gliding {
            self.glided = 0;
            return;
        }
        self.glided += 1;
        if self.glided % 20 == 0 {
            let by = enchant::worn(&self.inventory.armor[1], 1, &mut self.random);
            let a = &mut self.inventory.armor[1];
            a.worn = (a.worn + by).min(a.info().map_or(432, |i| i.lasts) - 1);
        }
    }
    /// What goes on sounding: wings (`ElytraOnPlayerSoundInstance`), carts on their rails and bees.
    pub fn hums(&self) -> Vec<Hum> {
        let mut out = Vec::new();
        if self.player.gliding && self.glided > 20 {
            let fast = self.player.velocity.iter().map(|v| v * v).sum::<f32>();
            let volume = (fast / 4.0).min(1.0) * ((self.glided - 20) as f32 / 20.0).min(1.0);
            out.push(Hum { key: PLAYER, name: "item.elytra.flying", at: self.eye(), volume, pitch: 1.0 + (volume - 0.8).max(0.0) });
        }
        let near = |at: [f64; 3], far: f64| distance2(at, self.player.pos) < far * far;
        for c in self.crafts.iter().filter(|c| c.make() == Make::Cart && near(c.at, 16.0)) {
            let speed = c.velocity[0].hypot(c.velocity[2]) as f32;
            if speed >= 0.01 {
                let mine = self.craft == Some(c.id);
                out.push(Hum { key: c.id, name: if mine { "entity.minecart.inside" } else { "entity.minecart.riding" }, at: c.at, volume: speed.min(0.5) * 0.7, pitch: 1.0 });
            }
        }
        for m in self.mobs.iter().filter(|m| m.species == Species::Bee && m.alive() && near(m.at, 10.0)).take(4) {
            let speed = m.velocity[0].hypot(m.velocity[2]);
            if speed >= 0.01 {
                let (low, high) = if m.baby() { (1.1, 1.5) } else { (0.7, 1.1) };
                let name = if m.is(flag::ANGRY) { "entity.bee.loop_aggressive" } else { "entity.bee.loop" };
                out.push(Hum { key: m.id, name, at: m.at, volume: speed.min(0.5) * 1.2, pitch: low + (high - low) * speed.clamp(low, high) });
            }
        }
        out
    }
    /// `FoodData.tick`, at normal difficulty.
    fn hunger(&mut self) {
        let n = &mut self.needs;
        if n.tired > 4.0 {
            n.tired -= 4.0;
            if n.rest > 0.0 { n.rest = (n.rest - 1.0).max(0.0) } else { n.food = (n.food - 1).max(0) }
        }
        let most = HEALTH + 4.0 * self.ills.level(fx::HEALTH_BOOST) as f32;
        let hurt = self.health < most;
        n.tick += 1;
        if n.food >= 20 && n.rest > 0.0 && hurt {
            if n.tick >= 10 {
                let by = n.rest.min(6.0);
                (n.tick, n.tired) = (0, n.tired + by);
                self.health = (self.health + by / 6.0).min(most);
            }
        } else if n.food >= 18 && hurt {
            if n.tick >= 80 {
                (n.tick, n.tired) = (0, n.tired + 6.0);
                self.health = (self.health + 1.0).min(most);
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
            && land.info(at[0].floor() as i32, (at[1] - 0.2).floor() as i32, at[2].floor() as i32).is_none_or(|i| i.block != "powder_snow")
        {
            self.say(if fall > 7.0 { "entity.player.big_fall" } else { "entity.player.small_fall" }, at, 1.0, 1.0);
            if let Some(id) = trodden(land.world(), at) {
                self.sound(Sound::Block(Deed::Fall, id), at);
            }
            let under = land.info(at[0].floor() as i32, (at[1] - 0.2).floor() as i32, at[2].floor() as i32);
            let soft = under.is_some_and(|i| i.block == "hay_block" || i.block == "honey_block");
            // `safe_fall_distance` grows with a leap's effect, and who falls slowly is not hurt at all.
            let safe = 3.0 + self.ills.level(fx::JUMP) as f32;
            // Blown up by oneself, or thrown back by a mace, one only falls from there.
            let fall = self.leapt.take().map_or(fall, |y| fall.min((y - at[1]).max(0.0) as f32));
            if !self.ills.has(fx::SLOW_FALLING) && fall > safe {
                self.harm(((fall - safe) * if soft { 0.2 } else { 1.0 }).ceil(), Cause::Fall);
            }
        }
        if self.player.crash > 0.0 {
            let crash = std::mem::take(&mut self.player.crash);
            self.say(if crash > 4.0 { "entity.player.big_fall" } else { "entity.player.small_fall" }, at, 1.0, 1.0);
            self.harm(crash, Cause::Own);
        }
        let eye = [at[0], at[1] + self.player.pose.eye() as f64, at[2]].map(|v| v.floor() as i32);
        if land.info(eye[0], eye[1], eye[2]).is_some_and(|i| i.fluid && !i.lava) {
            // `LivingEntity.decreaseAirSupply`: a helmet that breathes, a potion, a conduit.
            let breathes = self.ills.has(fx::BREATHING) || self.ills.has(fx::CONDUIT);
            // On a nautilus one holds one's breath.
            let rides = self.ills.has(fx::NAUTILUS);
            let helm = enchant::of(&self.inventory.armor[0], "respiration") as i32;
            if breathes {
                self.air = (self.air + 4).min(AIR);
            } else if rides {
            } else if helm == 0 || self.random.int(helm + 1) == 0 {
                self.air -= 1;
            }
            // A turtle's shell gives ten seconds before that.
            if self.inventory.armor[0].name() == "turtle_helmet" && self.air == AIR - 1 && !self.ills.has(fx::BREATHING) {
                self.ills.add(fx::Effect::new(fx::BREATHING, 200, 0));
            }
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
            self.harm(4.0, Cause::Flame);
        } else if flames {
            self.fire = self.fire.max(160);
            self.harm(1.0, Cause::Flame);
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
                self.harm(1.0, Cause::Burn);
            }
        }
        self.trample(land, at);
        self.hunger();
        if at[1] < land.heights().0 as f64 - 24.0 {
            self.health = 0.0;
            self.harm_done();
        }
    }

    pub fn harm(&mut self, damage: f32, cause: Cause) {
        self.takes(damage, cause);
    }
    /// `LivingEntity.hurtServer`: whether it got through.
    pub(super) fn takes(&mut self, damage: f32, cause: Cause) -> bool {
        // Before the last blow is over only what is worse counts, and only by how much.
        let again = self.hurt > 0;
        if !self.survival || self.dead() || again && damage <= self.last_hurt {
            return false;
        }
        if matches!(cause, Cause::Flame | Cause::Burn) && self.ills.has(fx::FIREPROOF) {
            return false;
        }
        // A shield takes all that comes from the front; an axe strikes it down.
        if let Cause::Blow(from) = cause && self.blocks_from(from) {
            let by = self.bane.and_then(|b| self.mobs.iter().find(|m| m.id == b.0));
            let axe = !self.shot_at && by.is_some_and(|m| m.species == mobs::Species::Warden || m.held.is_some_and(|t| t.name().ends_with("_axe")));
            self.parry(damage, axe);
            (self.hurt, self.last_hurt) = (10, damage);
            return false;
        }
        let before = std::mem::replace(&mut self.last_hurt, damage);
        let mut damage = if again { damage - before } else { damage };
        if !matches!(cause, Cause::Own | Cause::Burn | Cause::Fall) {
            // `CombatRules.getDamageAfterAbsorb`.
            let (points, tough) = self.inventory.guard();
            let kept = (points - damage / (2.0 + tough / 4.0)).clamp(points * 0.2, 20.0);
            let by = (damage / 4.0).max(1.0) as u16;
            damage *= 1.0 - kept / 25.0;
            for i in 0..self.inventory.armor.len() {
                let a = self.inventory.armor[i];
                // Netherite does not mind fire, and wings are no armour.
                if a.name() == "elytra" || cause == Cause::Flame && a.info().is_some_and(|i| i.fireproof) {
                    continue;
                }
                let by = enchant::worn(&a, by, &mut self.random);
                if by > 0 && items::wear(&mut self.inventory.armor[i], by) {
                    let at = self.player.pos;
                    self.say("entity.item.break", at, 0.8, 1.0);
                }
            }
        }
        damage *= (1.0 - 0.2 * self.ills.level(fx::RESISTANCE) as f32).max(0.0);
        self.infest();
        let harm = match cause {
            Cause::Blow(_) if self.shot_at => Harm::Shot,
            Cause::Blast => Harm::Blast,
            Cause::Flame | Cause::Burn => Harm::Fire,
            Cause::Fall => Harm::Fall,
            Cause::Own => Harm::Bare,
            _ => Harm::Plain,
        };
        damage = enchant::shielded(damage, &self.inventory.armor, harm);
        self.tire(0.1);
        // What absorption gave goes first.
        let spared = damage.min(self.spare);
        self.spare -= spared;
        self.health = (self.health - damage + spared).max(0.0);
        self.calm = 0;
        let at = self.player.pos;
        if again {
            if self.dead() && !self.saved() {
                self.sound(Sound::Named("entity.player.death"), at);
            }
            self.harm_done();
            return true;
        }
        self.hurt = 10;
        if let Cause::Blow(f) = cause {
            let (x, z) = ((f[0] - at[0]) as f32, (f[2] - at[2]) as f32);
            let l = (x * x + z * z).sqrt().max(1e-3);
            let firm = 1.0 - self.inventory.armor.iter().filter_map(|a| a.info()).map(|i| i.firm).sum::<f32>().min(1.0);
            let v = &mut self.player.velocity;
            *v = [v[0] / 2.0 - x / l * 0.4 * firm, if firm > 0.0 { 0.4 * firm } else { v[1] }, v[2] / 2.0 - z / l * 0.4 * firm];
            self.prick(damage);
        }
        if self.dead() && self.saved() {
            return true;
        }
        self.sound(Sound::Named(if self.dead() { "entity.player.death" } else if matches!(cause, Cause::Flame | Cause::Burn) { "entity.player.hurt_on_fire" } else if self.air <= 0 { "entity.player.hurt_drown" } else { "entity.player.hurt" }), at);
        self.harm_done();
        true
    }
    /// `thorns`: who strikes the armour is struck himself, now and then.
    fn prick(&mut self, _: f32) {
        let Some(id) = self.bane.filter(|b| b.1 == self.ticks && !self.shot_at).map(|b| b.0) else { return };
        for i in 0..self.inventory.armor.len() {
            let level = enchant::of(&self.inventory.armor[i], "thorns");
            if level == 0 || self.random.float() >= 0.15 * level as f32 {
                continue;
            }
            let hard = 1.0 + self.random.float() * 4.0;
            let me = self.player.pos;
            if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                m.damage(hard, Some(me), Some(mobs::Who::Player), &mut Vec::new());
                self.say("enchant.thorns.hit", me, 1.0, 1.0);
            }
            let by = enchant::worn(&self.inventory.armor[i], 2, &mut self.random);
            items::wear(&mut self.inventory.armor[i], by);
        }
    }
    fn harm_done(&mut self) {
        if self.dead() {
            (self.mining, self.eating, self.drawing) = (None, 0, 0);
            (self.grave, self.hook) = (Some(self.player.pos), None);
            self.parting.push((self.player.pos, self.player.height(), self.ills.clone()));
            self.step_down();
            self.shut();
            self.forfeit();
            // All one had lies where one fell.
            let at = [self.player.pos[0], self.player.pos[1] + 0.5, self.player.pos[2]];
            let all: Vec<Stack> = self.inventory.slots.iter_mut().chain(&mut self.inventory.armor).chain([&mut self.inventory.off]).map(std::mem::take).filter(|s| !s.empty() && enchant::of(s, "vanishing_curse") == 0).collect();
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
