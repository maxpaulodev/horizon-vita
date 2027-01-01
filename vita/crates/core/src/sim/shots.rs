//! All that flies through the air after somebody shot or threw it: `AbstractArrow`, `ThrowableItemProjectile`,
//! `ThrownPotion`, `AreaEffectCloud`, `WindCharge`, `FireworkRocketEntity`.
use super::*;
use crate::effects::{self, Effect};
use crate::enchant;
use crate::extra::{Extra, More};
use crate::mobs::Who;
use crate::wares;

/// Something in flight, or stuck where it landed.
#[derive(Clone, Copy, Debug, Default)]
pub struct Arrow {
    pub at: [f64; 3],
    pub last: [f64; 3],
    pub velocity: Vec3,
    pub age: i32,
    pub stuck: bool,
    /// Shot by the player, and with the bow fully drawn.
    pub own: bool,
    pub full: bool,
    pub shot: Shot,
    /// The mob that sent it, and how hard it hits.
    pub by: Option<u32>,
    pub damage: f32,
    /// The thing it is: what one takes up again, with what it is tipped with or enchanted.
    pub what: Stack,
    /// What it leaves on whoever it hits.
    pub ill: Option<Effect>,
    pub burns: bool,
    pub punch: u8,
    /// How many more it goes through, and whom it has hit.
    pub pierce: u8,
    pub met: [u32; 4],
    /// Whether it can be taken up.
    pub lies: bool,
    /// A trident on its way back.
    pub returns: bool,
    /// Ticks a rocket flies; it goes with the player if he sails.
    pub life: i32,
    pub carried: bool,
    /// Where an eye of ender flies.
    pub goal: [f64; 3],
}
/// What an arrow leaves on whoever it hits: `Arrow.doPostHurtEffects`, an eighth of what the bottle holds.
pub(super) fn tip(arrow: &Stack) -> Option<Effect> {
    tips(arrow).first().copied()
}
fn tips(arrow: &Stack) -> Vec<Effect> {
    if arrow.name() == "spectral_arrow" {
        return vec![Effect::new(effects::GLOWING, 200, 0)];
    }
    let e = arrow.more.get();
    let all = effects::of_potion(e.potion, &e.effects);
    all.iter().map(|t| Effect { ticks: if wares::effects()[t.kind as usize].instant { 1 } else { (t.ticks / 8).max(1) }, ..*t }).collect()
}
/// What a lingering potion leaves hanging (`AreaEffectCloud`).
#[derive(Clone, Debug)]
pub struct Cloud {
    pub at: [f64; 3],
    pub radius: f32,
    pub age: i32,
    pub color: u32,
    pub holds: Vec<Effect>,
    /// Who has had some, and until when that lasts.
    met: Vec<(Who, i32)>,
}
/// The name of a potion a mob throws or tips its arrows with, as `Shot` has it.
pub(super) fn sent(shot: Shot) -> (Shot, Option<Effect>, u8) {
    match shot {
        Shot::Slow => (Shot::Arrow, Some(Effect::new(effects::SLOWNESS, 600, 0)), wares::potion("slowness")),
        Shot::Poison => (Shot::Arrow, Some(Effect::new(effects::POISON, 100, 0)), wares::potion("poison")),
        Shot::Weak => (Shot::Arrow, Some(Effect::new(effects::WEAKNESS, 600, 0)), wares::potion("weakness")),
        Shot::Ice => (Shot::Ice, Some(Effect::new(effects::FREEZING, 100, 0)), 0),
        Shot::Potion(p) => (Shot::Splash, None, p),
        s => (s, None, 0),
    }
}

impl Sim {
    /// `Projectile.shootFromRotation`: along the sight, `up` degrees above it, with the thrower's own speed.
    pub(super) fn launch(&mut self, shot: Shot, what: Stack, up: f32, power: f32, spread: f32) -> &mut Arrow {
        let (yaw, pitch) = (self.player.yaw, self.player.pitch);
        let mut d = math::forward(yaw, pitch);
        d[1] = -(pitch - up.to_radians()).sin();
        let l = d.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
        let p = &self.player;
        let own = [p.velocity[0], if p.on_ground { 0.0 } else { p.velocity[1] }, p.velocity[2]];
        let mut from = self.eye();
        from[1] -= 0.1;
        let velocity = std::array::from_fn(|i| (d[i] / l + self.random.triangle() * 0.0172275 * spread) * power + own[i]);
        self.arrows.push(Arrow { at: from, last: from, velocity, own: true, shot, what: Stack { count: 1, ..what }, damage: 0.0, ..Default::default() });
        let n = self.arrows.len() - 1;
        &mut self.arrows[n]
    }
    /// The first arrows to be had: the other hand first, then the bag (`Player.getProjectile`).
    pub(super) fn quiver(&self) -> Option<(Option<usize>, Stack)> {
        let is = |s: &Stack| matches!(s.name(), "arrow" | "spectral_arrow" | "tipped_arrow");
        if is(&self.inventory.off) {
            return Some((None, self.inventory.off));
        }
        let i = self.inventory.slots.iter().position(is);
        i.map(|i| (Some(i), self.inventory.slots[i]))
    }
    /// Takes an arrow out of the quiver, or makes one up in creative.
    pub(super) fn nock(&mut self, spares: bool) -> Option<Stack> {
        let found = self.quiver();
        if !self.survival || spares && found.is_some_and(|f| f.1.name() == "arrow") {
            return found.map(|f| f.1).or_else(|| Some(Stack::new(Thing::named("arrow")?.id(), 1)));
        }
        let (at, s) = found?;
        match at {
            Some(i) => self.inventory.slots[i].take(1),
            None => self.inventory.off.take(1),
        };
        Some(Stack { count: 1, ..s })
    }
    /// Makes an arrow of what was nocked and of the bow it comes from.
    pub(super) fn fletch(&mut self, arrow: Stack, bow: &Stack, power: f32, spread: f32, free: bool) {
        let l = |n| enchant::of(bow, n);
        let strong = l("power") as f32;
        let (burns, punch, pierce) = (l("flame") > 0, l("punch"), l("piercing"));
        let ill = tip(&arrow);
        let lies = self.survival && !free;
        let a = self.launch(Shot::Arrow, arrow, 0.0, power, spread);
        a.damage = 2.0 + if strong > 0.0 { 0.5 + 0.5 * strong } else { 0.0 };
        (a.burns, a.punch, a.pierce, a.lies) = (burns, punch, pierce, lies);
        a.ill = ill;
    }

    /// Everything in flight, a tick on.
    pub(super) fn shots(&mut self, land: &mut dyn Land) {
        let mut arrows = std::mem::take(&mut self.arrows);
        arrows.retain_mut(|a| self.wing(land, a));
        arrows.append(&mut self.arrows);
        self.arrows = arrows;
        self.linger(land);
    }
    /// Whether it is still there afterwards.
    fn wing(&mut self, land: &mut dyn Land, a: &mut Arrow) -> bool {
        a.age += 1;
        a.last = a.at;
        let me = self.player.pos;
        let tall = self.player.height() as f64;
        let alive = !self.dead();
        if a.shot == Shot::Rocket {
            return self.soar(land, a);
        }
        if a.shot == Shot::Eye {
            return self.seek(a);
        }
        // `ThrownTrident.tick`: a loyal one comes back from where it struck, or from the void.
        if a.shot == Shot::Trident && a.own && !a.returns {
            let loyal = enchant::of(&a.what, "loyalty");
            if loyal > 0 && alive && (a.stuck && a.age > 4 || a.met[0] != 0 || a.at[1] < land.heights().0 as f64 - 8.0) {
                (a.returns, a.stuck) = (true, false);
                self.say("item.trident.return", a.at, 10.0, 1.0);
            }
        }
        let near = (0..3).all(|i| (a.at[i] - me[i] - if i == 1 { 0.9 } else { 0.0 }).abs() < if i == 1 { 1.4 } else { 1.0 });
        if a.returns {
            let loyal = enchant::of(&a.what, "loyalty") as f32;
            let to = self.eye();
            let l = distance2(to, a.at).sqrt().max(1e-3);
            if near || l < 1.0 || !alive {
                return !self.take_up(a, me);
            }
            a.at[1] += (to[1] - a.at[1]) * 0.015 * loyal as f64;
            a.velocity = std::array::from_fn(|i| a.velocity[i] * 0.95 + ((to[i] - a.at[i]) / l) as f32 * 0.05 * loyal);
            (0..3).for_each(|i| a.at[i] += a.velocity[i] as f64);
            return true;
        }
        if a.stuck {
            // One's own can be taken up again.
            if a.own && near && alive && a.age > 6 && (a.lies || !self.survival) {
                return !self.take_up(a, me);
            }
            // What it stuck in may be gone.
            let p = a.met.map(|v| v as i32);
            if a.age % 5 == 0 && land.info(p[0], p[1], p[2]).is_some_and(|i| i.boxes.is_empty()) {
                (a.stuck, a.age, a.met) = (false, 0, [0; 4]);
                a.velocity = [0.0, -0.05, 0.0];
                return true;
            }
            return a.age < 1200;
        }
        let v = a.velocity.map(f64::from);
        let l = v.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-6);
        let dir = v.map(|v| v / l);
        let wall = aim(land.world(), a.at, dir, l).filter(|h| land.info(h.at[0], h.at[1], h.at[2]).is_none_or(|i| !i.boxes.is_empty()));
        let far = wall.map_or(l, |h| h.distance);
        // The player and mobs alike stand in its way, but not whoever sent it.
        let r = WIDTH as f64 / 2.0 + 0.3;
        let mine = if a.own && a.age < 5 || !alive || a.own && !matches!(a.shot, Shot::Arrow) { None } else { enter(a.at, dir, [me[0] - r, me[1] - 0.1, me[2] - r, me[0] + r, me[1] + tall + 0.1, me[2] + r]).map(|e| e.0) };
        let seat = self.mount;
        let near = self.mobs.iter().filter(|m| m.alive() && Some(m.id) != a.by && m.mount != a.by.or(Some(0)) && !a.met.contains(&m.id) && !(a.own && Some(m.id) == seat)).filter_map(|m| enter(a.at, dir, m.bounds(0.3)).map(|e| (e.0, Some(m.id))));
        let first = near.chain(mine.map(|d| (d, None))).filter(|e| e.0 <= far).min_by(|x, y| x.0.total_cmp(&y.0));
        // Boats and carts, frames and stands are no less in the way.
        let far = first.map_or(far, |f| f.0);
        let craft = self.crafts.iter().filter(|c| Some(c.id) != self.craft || !a.own).filter_map(|c| enter(a.at, dir, c.bounds(0.3)).map(|e| (e.0, Aim::Craft(c.id))));
        let hung = self.fixtures.iter().filter_map(|f| enter(a.at, dir, f.bounds()).map(|e| (e.0, Aim::Fixture(f.id))));
        if let Some((d, what)) = craft.chain(hung).filter(|e| e.0 < far).min_by(|x, y| x.0.total_cmp(&y.0)) {
            let at: [f64; 3] = std::array::from_fn(|i| a.at[i] + dir[i] * d);
            return self.strike_thing(land, a, at, what, l as f32);
        }
        let far = wall.map_or(l, |h| h.distance);
        if let Some((d, who)) = first {
            let at: [f64; 3] = std::array::from_fn(|i| a.at[i] + dir[i] * d);
            if !matches!(a.shot, Shot::Arrow | Shot::Trident | Shot::Spit | Shot::Ice | Shot::Wind) {
                self.burst_on(land, a, at, who, None);
                return false;
            }
            return self.pierce(land, a, at, dir, l as f32, who);
        }
        (0..3).for_each(|i| a.at[i] += dir[i] * far);
        if let Some(h) = wall {
            let at = a.at;
            if !matches!(a.shot, Shot::Arrow | Shot::Trident) {
                self.burst_on(land, a, at, None, Some(h));
                return false;
            }
            (a.stuck, a.age, a.returns) = (true, 0, false);
            a.met = [h.at[0] as u32, h.at[1] as u32, h.at[2] as u32, 0];
            self.arrive(land, a, h);
        }
        let wet = land.info(a.at[0].floor() as i32, a.at[1].floor() as i32, a.at[2].floor() as i32).is_some_and(|i| i.fluid && !i.lava);
        if wet && a.burns {
            a.burns = false;
        }
        let (keep, wade, fall) = match a.shot {
            Shot::Wind => (1.0, 1.0, 0.0),
            Shot::Spit => (0.99, 0.8, 0.06),
            Shot::Trident => (0.99, 0.99, 0.05),
            Shot::Arrow => (0.99, 0.6, 0.05),
            Shot::Bottle => (0.99, 0.8, 0.07),
            Shot::Splash | Shot::Linger => (0.99, 0.8, 0.05),
            _ => (0.99, 0.8, 0.03),
        };
        let keep = if wet { wade } else { keep };
        a.velocity = [a.velocity[0] * keep, a.velocity[1] * keep - fall, a.velocity[2] * keep];
        if a.full && a.shot == Shot::Arrow {
            let at = a.at;
            self.puff(Bit::Crit, at, a.velocity.map(|v| -v * 0.2));
        } else if let Some(ill) = a.ill.filter(|_| a.age % 2 == 0 && a.shot == Shot::Arrow) {
            let at = a.at;
            self.puff(Puff::tinted(Bit::Effect, ill.color()), at, [0.0; 3]);
        }
        a.age < 1200 && a.at[1] > land.heights().0 as f64 - 64.0
    }
    /// Something that is no mob is hit. Whether the shot goes on.
    fn strike_thing(&mut self, land: &mut dyn Land, a: &mut Arrow, at: [f64; 3], what: Aim, speed: f32) -> bool {
        let sharp = matches!(a.shot, Shot::Arrow | Shot::Trident);
        match what {
            Aim::Craft(id) => {
                let hard = match a.shot {
                    Shot::Arrow => (speed * a.damage).ceil(),
                    Shot::Trident | Shot::Ice => a.damage,
                    _ => 0.0,
                };
                self.hit_craft(land, id, hard);
            }
            // `ArmorStand.hurtServer`: arrows and tridents fell it at once, what is soft does nothing to it.
            Aim::Fixture(id) if self.fixtures.iter().any(|f| f.id == id && matches!(f.what, What::Stand(_))) => {
                if !sharp {
                    self.burst_on(land, a, at, None, None);
                    return false;
                }
                self.fell_by(land, id);
            }
            Aim::Fixture(id) => self.hit_fixture(land, id),
            Aim::Knot(_) => {}
        }
        if a.shot == Shot::Trident {
            // It falls down there.
            a.at = at;
            a.velocity = [a.velocity[0] * -0.01, a.velocity[1] * -0.1, a.velocity[2] * -0.01];
            return true;
        }
        if sharp {
            self.say("entity.arrow.hit", at, 1.0, 1.1);
        } else {
            self.burst_on(land, a, at, None, None);
        }
        false
    }
    /// Puts it in the bag. Whether there was room.
    fn take_up(&mut self, a: &Arrow, me: [f64; 3]) -> bool {
        if a.what.empty() {
            return true;
        }
        if self.survival && !self.inventory.give(a.what).empty() {
            return false;
        }
        let pitch = (self.random.triangle() * 0.7 + 1.0) * 2.0;
        self.say("entity.item.pickup", me, 0.2, pitch);
        true
    }
    /// `AbstractArrow.onHitEntity`. Whether it flies on.
    fn pierce(&mut self, land: &mut dyn Land, a: &mut Arrow, at: [f64; 3], dir: [f64; 3], speed: f32, who: Option<u32>) -> bool {
        let from = a.at;
        let own = a.own;
        let mut damage = match a.shot {
            Shot::Arrow => (speed * a.damage).ceil(),
            _ => a.damage,
        };
        if a.full && a.shot == Shot::Arrow {
            damage += self.random.int(damage as i32 / 2 + 2) as f32;
        }
        let mut events = Vec::new();
        let ill = a.ill.map(Ill::Has);
        let Some(id) = who else {
            if a.shot == Shot::Trident || a.shot == Shot::Arrow {
                self.shot_at = true;
            }
            events.push(Event::Hurt { who: Who::Player, damage, from, by: a.by.unwrap_or(0), ill, push: 0.0 });
            if a.burns && !self.blocks_from(from) {
                self.fire = self.fire.max(100);
            }
            self.land_shot(a, at);
            self.carry_out(land, events);
            self.shot_at = false;
            return false;
        };
        let by = if own { Some(Who::Player) } else { a.by.map(Who::Mob) };
        if own {
            self.quarry = Some((id, self.ticks));
        }
        let m = self.mobs.iter_mut().find(|m| m.id == id).expect("it was just hit");
        // An enderman is gone before it arrives.
        if m.species == Species::Enderman && !matches!(a.shot, Shot::Wind) {
            m.count[3] = 1;
            return false;
        }
        // `Breeze.deflection`: back it flies, at half its speed.
        if m.species == Species::Breeze {
            if a.shot == Shot::Wind {
                return false;
            }
            a.velocity = a.velocity.map(|v| v * -0.5);
            (a.by, a.own) = (Some(id), false);
            self.say("entity.breeze.deflect", from, 1.0, 1.0);
            return true;
        }
        let species = m.species;
        if a.shot == Shot::Trident {
            damage += enchant::bonus(&a.what, Some(species), 0.0);
        }
        let struck = if m.is_ball() {
            m.bat(land.world(), damage, a.last, &mut events);
            true
        } else {
            m.damage(damage, Some([m.at[0] - dir[0], 0.0, m.at[2] - dir[2]]), by, &mut events)
        };
        if struck {
            if let Some(e) = a.ill {
                m.affect(e, 1.0, &mut events);
                // The turtle master's have two.
                tips(&a.what).into_iter().skip(1).for_each(|e| m.affect(e, 1.0, &mut events));
            }
            if a.burns {
                m.fire = m.fire.max(100);
            }
            if a.punch > 0 {
                let (l, p) = (dir[0].hypot(dir[2]).max(1e-3), a.punch as f64 * 0.6);
                m.velocity[0] += (dir[0] / l * p) as f32;
                m.velocity[1] += 0.1;
                m.velocity[2] += (dir[2] / l * p) as f32;
            }
        }
        let spot = m.at;
        let storm = a.shot == Shot::Trident && enchant::of(&a.what, "channeling") > 0 && self.weather.thunder > 0.9 && self.weather.rain > 0.2;
        self.land_shot(a, at);
        self.carry_out(land, events);
        if storm && land.light(spot[0].floor() as i32, spot[1].floor() as i32 + 1, spot[2].floor() as i32).0 == 15 {
            self.strike_lightning(land, spot);
            self.say("item.trident.thunder", spot, 5.0, 1.0);
        }
        match a.shot {
            // It falls to the ground there.
            Shot::Trident => {
                a.met[0] = id;
                a.velocity = [a.velocity[0] * -0.01, a.velocity[1] * -0.1, a.velocity[2] * -0.01];
                true
            }
            Shot::Arrow if !struck => {
                a.velocity = a.velocity.map(|v| v * -0.1);
                a.met[0] = id;
                speed > 0.3
            }
            Shot::Arrow if a.pierce > 0 => {
                a.pierce -= 1;
                a.met.rotate_right(1);
                a.met[0] = id;
                true
            }
            _ => false,
        }
    }
    /// An arrow that comes to rest in a block has that hear of it: targets, bells, TNT that burns.
    fn arrive(&mut self, land: &mut dyn Land, a: &mut Arrow, h: Hit) {
        let at = a.at;
        self.land_shot(a, at);
        let p = h.at;
        let Some(id) = land.block(p[0], p[1], p[2]) else { return };
        let block = land.blocks().get(id).block;
        if self.ruled() {
            self.strike_block(land, a, h, block);
        }
        if a.burns && block == "tnt" {
            self.prime(land, p, 80);
        }
        if a.shot == Shot::Trident && block.ends_with("lightning_rod") && enchant::of(&a.what, "channeling") > 0 && self.weather.thunder > 0.9 {
            self.strike_lightning(land, middle([p[0], p[1] + 1, p[2]]));
        }
        a.full = false;
    }

    /// `Projectile.onHitBlock`, for blocks that care: targets, bells, large dripleaves, chimes, and pots that break.
    fn strike_block(&mut self, land: &mut dyn Land, a: &Arrow, h: Hit, block: &'static str) {
        let (p, at) = (crate::rules::at(h.at), a.at);
        let shaft = matches!(a.shot, Shot::Arrow | Shot::Trident);
        match block {
            "target" => {
                let side = crate::DIRS.get(h.face).copied().unwrap_or([0, 1, 0]);
                self.act(land, |r, l, t| r.blocks.target_projectile_hit(l, t, p, at, side, shaft));
            }
            "bell" => {
                self.act(land, |r, l, t| r.blocks.bell_projectile_hit(l, t, p, crate::rules::side(h.face), at[1]));
            }
            "big_dripleaf" => {
                self.act(land, |r, l, t| r.blocks.big_dripleaf_projectile_hit(l, t, p, u32::MAX));
            }
            "amethyst_block" | "budding_amethyst" => {
                self.say("block.amethyst_block.hit", at, 1.0, 1.0);
                let pitch = 0.5 + self.random.float() * 1.2;
                self.say("block.amethyst_block.chime", at, 1.0, pitch);
            }
            "decorated_pot" | "chorus_flower" => self.shatter(land, h.at, true),
            "pointed_dripstone" if a.shot == Shot::Trident && a.velocity.iter().map(|v| v * v).sum::<f32>() > 0.36 => self.shatter(land, h.at, true),
            _ => {}
        }
    }

    /// What breaks where it lands: snowballs, eggs, pearls, bottles.
    fn burst_on(&mut self, land: &mut dyn Land, a: &mut Arrow, at: [f64; 3], who: Option<u32>, wall: Option<Hit>) {
        let mut events = Vec::new();
        match a.shot {
            Shot::Snowball | Shot::Egg => {
                if let Some(m) = who.and_then(|id| self.mobs.iter_mut().find(|m| m.id == id)) {
                    let hard = if a.shot == Shot::Snowball && m.species.name() == "blaze" { 3.0 } else { 0.0 };
                    let from = [m.at[0] - a.velocity[0] as f64, 0.0, m.at[2] - a.velocity[2] as f64];
                    m.damage(hard, Some(from), Some(Who::Player), &mut events);
                }
                let name = a.what.name();
                self.scraps(land.blocks(), if name.is_empty() { "snowball" } else { name }, at, 0.08, 8);
                if a.shot == Shot::Egg && self.random.int(8) == 0 {
                    let n = if self.random.int(32) == 0 { 4 } else { 1 };
                    // Each kind of egg holds its own kind of chick.
                    let look = match name { "blue_egg" => 2, "brown_egg" => 1, _ => 0 };
                    for _ in 0..n {
                        let id = self.appear(land.world(), Species::Chicken, at, true, None);
                        if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                            m.look = look;
                        }
                    }
                }
            }
            Shot::Pearl => {
                for _ in 0..32 {
                    let p = [at[0], at[1] + self.random.double() * 2.0, at[2]];
                    let v = [self.random.triangle(), 0.0, self.random.triangle()];
                    self.puff(Bit::Portal, p, v);
                }
                if a.own && !self.dead() {
                    self.step_down();
                    if self.random.float() < 0.05 && self.wild && let Some(mite) = Species::by_name("endermite") {
                        let me = self.player.pos;
                        self.appear(land.world(), mite, me, false, None);
                    }
                    self.player.pos = at;
                    self.player.last = at;
                    (self.player.velocity, self.player.fall) = ([0.0; 3], 0.0);
                    self.harm(5.0, Cause::Own);
                    self.say("entity.player.teleport", at, 1.0, 1.0);
                }
            }
            Shot::Bottle => {
                self.say("entity.splash_potion.break", at, 1.0, 1.0);
                self.spray(at, wares::potion("water"), &[], false);
                let worth = 3 + self.random.int(5) + self.random.int(5);
                self.reward(worth, at);
            }
            Shot::Splash => self.splash(land, at, a, &mut events),
            Shot::Linger => {
                self.say("entity.splash_potion.break", at, 1.0, 1.0);
                let e = a.what.more.get();
                self.spray(at, e.potion, &e.effects, false);
                let holds = effects::of_potion(e.potion, &e.effects);
                let holds: Vec<Effect> = holds.into_iter().map(|h| Effect { ticks: h.ticks / 4, ..h }).collect();
                if holds.is_empty() {
                    self.douse(land, at, wall);
                } else {
                    self.clouds.push(Cloud { at, radius: 3.0, age: 0, color: effects::potion_color(e.potion, &e.effects), holds, met: Vec::new() });
                }
            }
            Shot::Wind if a.own => self.gust(land, at, 1.2, 1.22, None),
            _ => self.land_shot(a, at),
        }
        self.carry_out(land, events);
    }
    /// `ThrownSplashPotion.onHitAsPotion`: all within four blocks have some of it.
    fn splash(&mut self, land: &mut dyn Land, at: [f64; 3], a: &Arrow, events: &mut Vec<Event>) {
        self.say("entity.splash_potion.break", at, 1.0, 1.0);
        self.scraps(land.blocks(), "splash_potion", at, 0.1, 8);
        let e = a.what.more.get();
        let holds = effects::of_potion(e.potion, &e.effects);
        self.spray(at, e.potion, &e.effects, holds.iter().any(|h| wares::effects()[h.kind as usize].instant));
        if holds.is_empty() {
            self.douse(land, at, None);
        }
        let share = |p: [f64; 3], tall: f64| {
            let y = at[1].clamp(p[1], p[1] + tall);
            let far = distance2([p[0], y, p[2]], at).sqrt() as f32;
            (far < 4.0 && (p[1] - at[1]).abs() < 2.0 + tall).then_some(1.0 - far / 4.0)
        };
        let mine = share(self.player.pos, self.player.height() as f64);
        for h in &holds {
            let instant = wares::effects()[h.kind as usize].instant;
            let part = |p: f32| Effect { ticks: if instant { 1 } else { (h.ticks as f32 * p + 0.5) as i32 }, ..*h };
            if let Some(p) = mine.filter(|p| instant || part(*p).ticks > 20) {
                self.feel(part(p), p);
            }
            for m in &mut self.mobs {
                // Witches feel little of it.
                if let Some(p) = share(m.at, m.height() as f64).filter(|p| m.alive() && (instant || part(*p).ticks > 20)) {
                    let little = if m.species == Species::Witch && instant { 0.15 } else { 1.0 };
                    if a.own && wares::effects()[h.kind as usize].category == horizon_world::potions::Category::Harmful {
                        m.by_player = true;
                    }
                    m.affect(part(p), p * little, events);
                }
            }
        }
    }
    /// `ThrownPotion.onHit` of plain water: it puts out fires, and hurts those that hate it.
    fn douse(&mut self, land: &mut dyn Land, at: [f64; 3], wall: Option<Hit>) {
        let p = wall.map_or(at.map(|v| v.floor() as i32), |h| crate::place::beside(h.at, h.face));
        for d in [[0, 0, 0], [1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1], [0, -1, 0]] {
            let q: [i32; 3] = std::array::from_fn(|i| p[i] + d[i]);
            let Some(id) = land.block(q[0], q[1], q[2]) else { continue };
            let i = land.blocks().get(id);
            if i.kind == Kind::Fire {
                self.change(land, q, 0);
                self.say("block.fire.extinguish", middle(q), 0.5, 2.6);
            } else if (i.block.ends_with("campfire") || i.block.ends_with("candle") || i.block.ends_with("candle_cake")) && let Some(new) = land.blocks().alter(id, &[("lit", "false")]).filter(|&n| n != id) {
                self.change(land, q, new);
            }
        }
        let mut events = Vec::new();
        for m in self.mobs.iter_mut().filter(|m| m.alive() && distance2(m.at, at) < 16.0) {
            if matches!(m.species, Species::Enderman) || matches!(m.species.name(), "blaze" | "strider" | "snow_golem") {
                m.damage(1.0, None, Some(Who::Player), &mut events);
            }
            m.fire = 0;
            if m.species == Species::Axolotl {
                m.air = 6000;
            }
        }
        if distance2(self.player.pos, at) < 16.0 {
            self.fire = 0;
        }
        self.carry_out(land, events);
    }
    /// The colors of a broken bottle.
    fn spray(&mut self, at: [f64; 3], potion: u8, more: &[(u8, i32, u8)], instant: bool) {
        let color = effects::potion_color(potion, more);
        for _ in 0..60 {
            let (far, turn) = (self.random.float() * 4.0, self.random.float() * std::f32::consts::TAU);
            let v = [turn.cos() * far, 0.01 + self.random.float() * 0.5, turn.sin() * far];
            let p = [at[0] + v[0] as f64 * 0.1, at[1] + 0.3, at[2] + v[2] as f64 * 0.1];
            let bit = if instant { Bit::InstantEffect } else { Bit::Effect };
            self.puff(Puff { scale: far, ..Puff::tinted(bit, color) }, p, v);
        }
    }
    /// `AreaEffectCloud.serverTick`.
    fn linger(&mut self, land: &mut dyn Land) {
        let mut clouds = std::mem::take(&mut self.clouds);
        let mut events = Vec::new();
        clouds.retain_mut(|c| {
            c.age += 1;
            if c.age < 10 {
                return true;
            }
            let area = std::f32::consts::PI * c.radius * c.radius;
            for _ in 0..(area * 0.4).ceil() as i32 {
                let (turn, far) = (self.random.float() * std::f32::consts::TAU, self.random.float().sqrt() * c.radius);
                let p = [c.at[0] + (turn.cos() * far) as f64, c.at[1], c.at[2] + (turn.sin() * far) as f64];
                self.puff(Puff::tinted(Bit::Effect, c.color), p, [0.0; 3]);
            }
            c.radius -= 3.0 / 600.0;
            if c.age % 5 == 0 {
                c.met.retain(|m| m.1 > c.age);
                let in_it = |p: [f64; 3], r: f32| (p[0] - c.at[0]).powi(2) + (p[2] - c.at[2]).powi(2) <= (r as f64).powi(2) && p[1] < c.at[1] + 0.5 && p[1] > c.at[1] - 2.0;
                let mut had = Vec::new();
                if in_it(self.player.pos, c.radius) && !self.dead() && !c.met.iter().any(|m| m.0 == Who::Player) {
                    c.holds.iter().for_each(|h| self.feel(*h, 0.5));
                    had.push(Who::Player);
                }
                for m in self.mobs.iter_mut().filter(|m| m.alive() && in_it(m.at, c.radius)) {
                    if !c.met.iter().any(|o| o.0 == Who::Mob(m.id)) {
                        c.holds.iter().for_each(|h| m.affect(*h, 0.5, &mut events));
                        had.push(Who::Mob(m.id));
                    }
                }
                for w in had {
                    c.met.push((w, c.age + 20));
                    c.radius -= 0.5;
                }
            }
            c.radius >= 0.5 && c.age < 610
        });
        clouds.append(&mut self.clouds);
        self.clouds = clouds;
        self.carry_out(land, events);
    }

    /// `WindCharge.explode` and `BreezeWindCharge.explode`: it hurts nobody, but blows all away that are near, and
    /// moves doors, levers and buttons.
    pub(super) fn gust(&mut self, land: &mut dyn Land, at: [f64; 3], radius: f32, power: f32, spares: Option<Species>) {
        self.say(if spares.is_some() { "entity.breeze.wind_burst" } else { "entity.wind_charge.wind_burst" }, at, 1.0, 1.0);
        self.dust(Bit::Gust, at, 0.6, 3);
        let reach = radius as f64 * 2.0;
        let w = land.world();
        let blown = |to: [f64; 3], feet: [f64; 3], size: [f32; 2]| {
            let far = distance2(feet, at).sqrt() / reach;
            let l = distance2(to, at).sqrt().max(1e-3);
            (far <= 1.0).then(|| {
                let k = (1.0 - far) * exposure(w, at, feet, size) as f64 * power as f64;
                std::array::from_fn::<f32, 3, _>(|i| ((to[i] - at[i]) / l * k) as f32)
            })
        };
        if let Some(v) = blown(self.eye(), self.player.pos, [WIDTH, self.player.height()]).filter(|_| !self.player.flying) {
            (0..3).for_each(|i| self.player.velocity[i] += v[i]);
            self.player.on_ground = false;
            // `Player.currentImpulseImpactPos`: who blows himself up falls only from there.
            if spares.is_none() {
                self.leapt = Some(self.player.pos[1]);
            }
        }
        for m in self.mobs.iter_mut().filter(|m| m.alive() && Some(m.species) != spares) {
            if let Some(v) = blown(m.eye(), m.at, [m.width(), m.height()]) {
                (0..3).for_each(|i| m.velocity[i] += v[i]);
            }
        }
        // `ServerExplosion.TRIGGER_BLOCK`.
        let r = radius.ceil() as i32;
        let c = at.map(|v| v.floor() as i32);
        for p in (-r..=r).flat_map(|x| (-r..=r).flat_map(move |y| (-r..=r).map(move |z| [c[0] + x, c[1] + y, c[2] + z]))) {
            if distance2(middle(p), at) > (radius as f64 + 0.5).powi(2) {
                continue;
            }
            let Some(id) = land.block(p[0], p[1], p[2]).filter(|&b| b != 0) else { continue };
            let i = land.blocks().get(id);
            let moves = matches!(i.kind, Kind::Door | Kind::Trapdoor | Kind::Gate) && !i.block.starts_with("iron_") || i.block == "lever" || i.block.ends_with("_button");
            if moves && land.blocks().property(id, "half") != Some("upper") || i.block.contains("trapdoor") && moves {
                let h = Hit { at: p, face: 1, distance: 0.0, point: middle(p) };
                self.click(land, &h, "");
            } else if i.block.ends_with("candle") && let Some(new) = land.blocks().alter(id, &[("lit", "false")]).filter(|&n| n != id) {
                self.change(land, p, new);
            }
        }
    }

    /// What is heard and seen where something that was sent arrives.
    pub(super) fn land_shot(&mut self, a: &Arrow, at: [f64; 3]) {
        let pitch = 1.2 / (self.random.float() * 0.2 + 0.9);
        match a.shot {
            Shot::Trident => self.say(if a.stuck { "item.trident.hit_ground" } else { "item.trident.hit" }, at, 1.0, 1.0),
            Shot::Wind => {
                self.say("entity.breeze.wind_burst", at, 1.0, 1.0);
                self.dust(Bit::Gust, at, 0.6, 3);
                // `BreezeWindCharge.explode`: all within six blocks are blown away.
                let blown = |to: [f64; 3], feet: [f64; 3]| {
                    let far = distance2(feet, at).sqrt() / 6.0;
                    let l = distance2(to, at).sqrt().max(1e-3);
                    (far < 1.0).then(|| std::array::from_fn::<f32, 3, _>(|i| ((to[i] - at[i]) / l * (1.0 - far)) as f32))
                };
                if let Some(v) = blown(self.eye(), self.player.pos).filter(|_| !self.player.flying) {
                    (0..3).for_each(|i| self.player.velocity[i] += v[i]);
                    self.player.on_ground = false;
                }
                for m in self.mobs.iter_mut().filter(|m| m.alive() && m.species != Species::Breeze) {
                    if let Some(v) = blown(m.eye(), m.at) {
                        (0..3).for_each(|i| m.velocity[i] += v[i]);
                    }
                }
            }
            Shot::Ice => self.dust(Bit::Snowflake, at, 0.2, 8),
            Shot::Spit => self.dust(Bit::Spit, at, 0.2, 8),
            _ => self.say("entity.arrow.hit", at, 1.0, pitch),
        }
    }

    /// `FireworkRocketEntity.tick`.
    fn soar(&mut self, land: &mut dyn Land, a: &mut Arrow) -> bool {
        if a.carried {
            a.at = self.player.pos;
            self.player.traits.rocket |= self.player.gliding;
        } else {
            let v = &mut a.velocity;
            (v[0], v[1], v[2]) = (v[0] * 1.15, v[1] + 0.04, v[2] * 1.15);
            let got = sweep(a.at, *v, [0.25, 0.25], land.world());
            let hit = got != *v;
            (0..3).for_each(|i| a.at[i] += got[i] as f64);
            if hit && !a.what.more.get().bursts.is_empty() {
                a.life = 0;
            } else if hit {
                *v = got;
            }
        }
        if a.age == 1 {
            self.say("entity.firework_rocket.launch", a.at, 3.0, 1.0);
        }
        if a.age % 2 == 1 {
            let v = [self.random.triangle() * 0.05, -a.velocity[1] * 0.5, self.random.triangle() * 0.05];
            self.puff(Bit::Firework, a.at, v);
        }
        if a.age <= a.life {
            return true;
        }
        self.go_off(land, a);
        false
    }
    /// `FireworkRocketEntity.dealExplosionDamage`, and what is seen of it.
    fn go_off(&mut self, land: &mut dyn Land, a: &Arrow) {
        let e = a.what.more.get();
        if e.bursts.is_empty() {
            self.dust(Bit::Poof, a.at, 0.05, 6);
            return;
        }
        let hard = 5.0 + 2.0 * e.bursts.len() as f32;
        let at = a.at;
        let mut events = Vec::new();
        for m in self.mobs.iter_mut().filter(|m| m.alive()) {
            let far = distance2(m.at, at).sqrt();
            if far <= 5.0 && clear(land.world(), at, m.eye()) {
                m.damage(hard * ((5.0 - far) / 5.0).sqrt() as f32, None, Some(Who::Player), &mut events);
            }
        }
        let far = distance2(self.player.pos, at).sqrt();
        if far <= 5.0 && clear(land.world(), at, self.eye()) {
            self.harm(hard * ((5.0 - far) / 5.0).sqrt() as f32, Cause::Own);
        }
        self.carry_out(land, events);
        self.fireworks(at, &e.bursts);
    }
    /// `FireworkParticles.Starter`, with fewer sparks than on a computer.
    fn fireworks(&mut self, at: [f64; 3], bursts: &[crate::extra::Burst]) {
        let far = distance2(self.player.pos, at).sqrt() > 16.0;
        let large = bursts.iter().any(|b| b.shape == 1);
        self.say(match (large, far) {
            (true, true) => "entity.firework_rocket.large_blast_far",
            (true, false) => "entity.firework_rocket.large_blast",
            (false, true) => "entity.firework_rocket.blast_far",
            _ => "entity.firework_rocket.blast",
        }, at, 20.0, 1.0);
        for b in bursts {
            let color = |s: &mut Self| if b.colors.is_empty() { 0xffffff } else { b.colors[s.random.int(b.colors.len() as i32) as usize] };
            let n = match b.shape { 1 => 90, 4 => 50, _ => 56 };
            for i in 0..n {
                let c = color(self);
                let v: Vec3 = match b.shape {
                    // A star of five points, a face, or an even ball.
                    2 => {
                        let (t, k) = (i as f32 / n as f32 * std::f32::consts::TAU, if i / 6 % 2 == 0 { 0.5 } else { 0.22 });
                        let turn = (i % 3) as f32 * std::f32::consts::FRAC_PI_3;
                        [t.sin() * k * turn.cos(), t.cos() * k, t.sin() * k * turn.sin()]
                    }
                    3 => {
                        const FACE: [&str; 8] = ["........", "........", ".XX..XX.", ".XX..XX.", "...XX...", "..XXXX..", "..XXXX..", "..X..X.."];
                        let (x, y) = (self.random.int(8) as usize, self.random.int(8) as usize);
                        if FACE[y].as_bytes()[x] != b'X' && i % 4 != 0 {
                            continue;
                        }
                        [(x as f32 - 3.5) * 0.09, (3.5 - y as f32) * 0.09, 0.0]
                    }
                    _ => {
                        let (z, t) = (self.random.triangle(), self.random.float() * std::f32::consts::TAU);
                        let (flat, k) = ((1.0 - z * z).max(0.0).sqrt(), if b.shape == 1 { 0.5 } else { 0.25 });
                        let k = if b.shape == 4 { self.random.float() * 0.5 } else { k };
                        [flat * t.cos() * k, z * k, flat * t.sin() * k]
                    }
                };
                self.puff(Puff::tinted(Bit::Firework, c), at, v);
            }
        }
        if bursts.iter().any(|b| b.twinkle) {
            self.say(if far { "entity.firework_rocket.twinkle_far" } else { "entity.firework_rocket.twinkle" }, at, 20.0, 1.0);
        }
    }
    /// `EyeOfEnder.tick`: up and toward the place, then it falls or breaks.
    fn seek(&mut self, a: &mut Arrow) -> bool {
        (0..3).for_each(|i| a.at[i] += a.velocity[i] as f64);
        let at = a.at;
        // `updateDeltaMovement`.
        let d = [a.goal[0] - at[0], a.goal[2] - at[2]];
        let far = d[0].hypot(d[1]);
        let v = a.velocity.map(f64::from);
        let pace = v[0].hypot(v[2]);
        let (mut want, mut up) = (pace + (far - pace) * 0.0025, v[1]);
        if far < 1.0 {
            (want, up) = (want * 0.8, up * 0.8);
        }
        let to = if at[1] - v[1] < a.goal[1] { 1.0 } else { -1.0 };
        let k = want / far.max(1e-6);
        a.velocity = [d[0] * k, up + (to - up) * 0.015, d[1] * k].map(|v| v as f32);
        let puff = [self.random.triangle() * 0.3, 0.1, self.random.triangle() * 0.3];
        self.puff(Bit::Portal, at, puff);
        if a.age <= 80 {
            return true;
        }
        self.say("entity.ender_eye.death", at, 1.0, 1.0);
        if a.full {
            self.drop(a.what, at);
        } else {
            self.dust(Bit::Portal, at, 0.4, 16);
        }
        false
    }
    /// What a mob sends, as it asked for it.
    pub(super) fn send_off(&mut self, shot: Shot, from: [f64; 3], velocity: Vec3, by: u32, damage: f32) {
        let (shot, ill, potion) = sent(shot);
        let name = match shot { Shot::Splash => "splash_potion", Shot::Trident => "trident", _ => "arrow" };
        let what = Thing::named(name).map_or_else(Stack::default, |t| Stack { more: More::of(Extra { potion, ..Default::default() }), ..Stack::new(t.id(), 1) });
        self.arrows.push(Arrow { at: from, last: from, velocity, shot, by: Some(by), damage, what, ill, ..Default::default() });
    }
}
