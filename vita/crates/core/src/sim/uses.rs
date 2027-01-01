//! What each thing does when it is used: eaten, thrown, drawn, held up or put on (`Item.use`, `Item.useOn`,
//! `Item.finishUsingItem`, `Item.releaseUsing`).
use super::*;
use crate::blocks::{Tool, point};
use crate::special;
use crate::effects::{self as fx, Effect};
use crate::enchant;
use crate::extra::{Extra, More};
use crate::items::Item;
use crate::mobs::flag;
use crate::spear::Spear;
use crate::wares;

/// How long a thing may be held in use that is not eaten; 0 for what cannot be.
fn lasting(name: &str) -> i32 {
    match name {
        "bow" | "trident" | "shield" | "crossbow" => 72000,
        "spyglass" => 1200,
        "brush" => 200,
        _ if name.ends_with("_spear") => 72000,
        _ => 0,
    }
}

/// How many ticks a crossbow takes to be wound (`CrossbowItem.getChargeDuration`).
pub fn winding(s: &Stack) -> f32 {
    (1.25 - 0.25 * enchant::of(s, "quick_charge") as f32).max(0.05) * 20.0
}
impl Sim {
    pub(super) fn acting(&self) -> Stack {
        self.inventory.hand()
    }
    /// `LivingEntity.createItemStackToDrop`, thrown: away from the eyes, and not to be had again for two seconds.
    pub(super) fn fling(&mut self, what: Stack) {
        let eye = self.eye();
        let dir = math::forward(self.player.yaw, self.player.pitch);
        let turn = self.random.float() * std::f32::consts::TAU;
        let far = 0.02 * self.random.float();
        let up = (self.random.float() - self.random.float()) * 0.1;
        let at = [eye[0], eye[1] - 0.3, eye[2]];
        let velocity = [dir[0] * 0.3 + turn.cos() * far, dir[1] * 0.3 + 0.1 + up, dir[2] * 0.3 + turn.sin() * far];
        self.drop_at(what, at, velocity, 40);
    }
    /// Something out of a window is thrown away.
    pub fn throw(&mut self, what: Stack) {
        if !what.empty() {
            self.fling(what);
        }
    }
    /// The two hands change what they hold.
    pub fn swap_hands(&mut self) {
        let i = self.inventory.held;
        std::mem::swap(&mut self.inventory.slots[i], &mut self.inventory.off);
        (self.eating, self.drawing) = (0, 0);
    }
    /// The held thing is thrown away: one of it, or all.
    pub fn throw_held(&mut self, all: bool) {
        let hand = &mut self.inventory.slots[self.inventory.held];
        let out = hand.take(if all { hand.count } else { 1 });
        if !out.empty() && !self.dead() {
            self.beat();
            self.fling(out);
        }
    }
    /// `BundleItem.dropContent`: a bundle that is used throws out what was put in last.
    fn empty_bundle(&mut self) -> bool {
        let mut b = self.acting();
        let Some(out) = special::unstow(&mut b, 0) else { return false };
        *self.inventory.hand_mut() = b;
        self.fling(out);
        let at = self.eye();
        self.say("item.bundle.drop_contents", at, 0.8, 1.0);
        true
    }
    /// How long until an item can be used again, as a part of the whole wait.
    pub fn cooling(&self, item: u16) -> f32 {
        self.cools.iter().find(|c| c.0 == item).map_or(0.0, |c| c.1 as f32 / c.2 as f32)
    }
    pub(super) fn cool(&mut self, item: u16, ticks: i32) {
        self.cools.retain(|c| c.0 != item);
        if ticks > 0 {
            self.cools.push((item, ticks, ticks));
        }
    }
    /// The button is no longer held (`LivingEntity.releaseUsingItem`).
    pub(super) fn let_go(&mut self, land: &mut dyn Land) {
        if self.drawing > 0 {
            self.inventory.other = self.with_other;
            let ticks = std::mem::take(&mut self.drawing);
            match self.acting().name() {
                "bow" => self.shoot(ticks),
                "crossbow" => self.load_crossbow(ticks),
                "trident" => self.throw_trident(land, ticks),
                "spyglass" => {
                    let at = self.eye();
                    self.say("item.spyglass.stop_using", at, 1.0, 1.0);
                }
                _ => {}
            }
            self.inventory.other = false;
        }
        (self.eating, self.drawing, self.taken) = (0, 0, false);
    }
    /// Goes on with what was begun: a meal, a drawn bow. Whether anything was.
    pub(super) fn go_on(&mut self, land: &mut dyn Land) -> bool {
        if self.eating == 0 && self.drawing == 0 {
            return false;
        }
        self.inventory.other = self.with_other;
        let held = self.acting();
        let i = held.info();
        if self.eating > 0 {
            self.eating += 1;
            let whole = i.map_or(32, |i| i.eats.max(1));
            let drinks = i.is_some_and(|i| i.drinks);
            if self.eating > whole / 5 && self.eating % 4 == 0 {
                let (at, loud) = (self.eye(), 0.5 + 0.5 * self.random.int(2) as f32);
                let pitch = 1.0 + self.random.triangle() * 0.2;
                self.say(if held.name() == "honey_bottle" { "item.honey_bottle.drink" } else if drinks { "entity.generic.drink" } else { "entity.generic.eat" }, at, loud, pitch);
            }
            if self.eating > whole {
                self.eating = 0;
                self.finish(land, held);
            }
        } else {
            self.drawing += 1;
            let ticks = self.drawing;
            match held.name() {
                "crossbow" => {
                    let whole = winding(&held);
                    let at = self.eye();
                    if ticks == (whole * 0.2) as i32 + 1 {
                        self.say("item.crossbow.loading_start", at, 0.5, 1.0);
                    } else if ticks == (whole * 0.5) as i32 + 1 {
                        self.say("item.crossbow.loading_middle", at, 0.5, 1.0);
                    }
                }
                "brush" => self.brush(land, ticks),
                n if n.ends_with("_spear") => self.charge(land, ticks),
                _ => {}
            }
        }
        self.inventory.other = false;
        true
    }
    /// `Consumable.onConsume`: the meal is over.
    pub(super) fn finish(&mut self, land: &mut dyn Land, held: Stack) {
        let Some(i) = held.info() else { return };
        let e = held.more.get();
        if let Some((food, rest)) = i.food {
            self.eat(food, rest);
            let (at, pitch) = (self.eye(), 0.9 + self.random.float() * 0.1);
            self.say("entity.player.burp", at, 0.5, pitch);
        }
        for (chance, all) in &i.brings {
            if self.random.float() < *chance {
                all.iter().for_each(|f| self.feel(Effect { kind: f.0, ticks: f.1, amp: f.2 }, 1.0));
            }
        }
        // Potions, stews and ominous bottles have theirs in them.
        match held.name() {
            "ominous_bottle" => self.feel(Effect::new(fx::OMEN, 120_000, e.kept[0].saturating_sub(1)), 1.0),
            "potion" | "suspicious_stew" => fx::of_potion(e.potion, &e.effects).into_iter().for_each(|f| self.feel(f, 1.0)),
            _ => {}
        }
        match i.cures.as_str() {
            "" => {}
            "all" => {
                self.ills.clear();
                self.spare = 0.0;
            }
            n => _ = wares::effect(n).map(|k| self.ills.remove(k)),
        }
        if i.jumps {
            self.flit(land);
        }
        if i.wait > 0 {
            self.cool(held.item, i.wait);
        }
        self.swap(&i.leaves);
    }
    /// `TeleportRandomlyConsumeEffect`: somewhere within eight blocks where one can stand.
    fn flit(&mut self, land: &dyn Land) {
        let from = self.player.pos;
        for _ in 0..16 {
            let p: [f64; 3] = std::array::from_fn(|i| from[i] + (self.random.double() - 0.5) * 16.0);
            let [x, mut y, z] = p.map(|v| v.floor() as i32);
            while y > land.heights().0 && land.info(x, y - 1, z).is_some_and(|i| i.boxes.is_empty()) {
                y -= 1;
            }
            let free = |y: i32| land.info(x, y, z).is_some_and(|i| i.boxes.is_empty() && !i.fluid);
            if free(y) && free(y + 1) && y > land.heights().0 {
                self.step_down();
                self.say("item.chorus_fruit.teleport", from, 1.0, 1.0);
                let to = [x as f64 + 0.5, y as f64, z as f64 + 0.5];
                (self.player.pos, self.player.last, self.player.velocity, self.player.fall) = (to, to, [0.0; 3], 0.0);
                self.say("item.chorus_fruit.teleport", to, 1.0, 1.0);
                return;
            }
        }
    }

    /// Uses what the acting hand holds. `fresh` is the press itself, not the button held on. Whether that did anything.
    pub(super) fn use_held(&mut self, land: &mut dyn Land, fresh: bool) -> bool {
        let held = self.acting();
        if held.empty() || self.cooling(held.item) > 0.0 {
            return false;
        }
        let hit = self.hit.filter(|_| self.target.is_none());
        let Some(t) = held.thing() else {
            let Some(h) = hit else { return false };
            return self.put(land, held.item, h);
        };
        let (name, item) = (t.name(), t.item());
        if fresh && let Some(h) = hit && self.use_at(land, h, held, name, item) {
            return true;
        }
        // What is eaten.
        if item.eats > 0 {
            let hungry = item.food.is_none() || item.always || !self.survival || self.needs.food < 20;
            if hungry {
                (self.eating, self.with_other) = (1, self.inventory.other);
            }
            return hungry;
        }
        if lasting(name) > 0 {
            return self.begin(land, held, name);
        }
        let planted = self.rules.as_ref().is_some_and(|r| r.blocks.item_binding(&format!("minecraft:{name}")).is_some());
        if planted {
            return hit.is_some_and(|h| self.put(land, held.item, h));
        }
        if let Some(block) = crate::place::plants(name) {
            let Some(h) = hit.filter(|h| h.face == 1) else { return false };
            return land.blocks().state(block).is_some_and(|s| self.put(land, s, h));
        }
        if let Some(h) = hit && self.work(land, h, name, item) {
            return true;
        }
        fresh && self.use_air(land, held, name, item)
    }
    /// Begins what lasts as long as the button is down.
    fn begin(&mut self, land: &mut dyn Land, held: Stack, name: &'static str) -> bool {
        let at = self.eye();
        match name {
            "bow" if self.survival && self.quiver().is_none() => return false,
            "crossbow" => {
                if !held.more.get().inside.is_empty() {
                    self.shoot_crossbow(held);
                    self.taken = true;
                    return true;
                }
                if self.survival && self.quiver().is_none() && self.inventory.off.name() != "firework_rocket" {
                    return false;
                }
            }
            "trident" => {
                let last = held.worn + 1 >= held.info().map_or(250, |i| i.lasts);
                if last || enchant::of(&held, "riptide") > 0 && !self.soaked(land) {
                    return false;
                }
            }
            "spyglass" => self.say("item.spyglass.use", at, 1.0, 1.0),
            "brush" if self.hit.is_none() => return false,
            n if n.ends_with("_spear") => {
                self.charged.clear();
                self.say("item.spear.use", at, 1.0, 1.0);
            }
            _ => {}
        }
        (self.drawing, self.with_other) = (1, self.inventory.other);
        true
    }
    /// In water, or in the rain.
    fn soaked(&self, land: &dyn Land) -> bool {
        self.player.wet || self.rains_at(land.world(), self.eye().map(|v| v.floor() as i32))
    }

    /// `BowItem.releaseUsing`.
    fn shoot(&mut self, ticks: i32) {
        let t = ticks as f32 / 20.0;
        let power = ((t * t + t * 2.0) / 3.0).min(1.0);
        if power < 0.1 {
            return;
        }
        let bow = self.acting();
        let free = enchant::of(&bow, "infinity") > 0;
        let Some(arrow) = self.nock(free) else { return };
        let kept = free && arrow.name() == "arrow";
        self.fletch(arrow, &bow, power * 3.0, 1.0, kept);
        if let Some(a) = self.arrows.last_mut() {
            a.full = power >= 1.0;
        }
        self.wear(1);
        let (at, pitch) = (self.eye(), 1.0 / (self.random.float() * 0.4 + 1.2) + power * 0.5);
        self.say("entity.arrow.shoot", at, 1.0, pitch);
    }
    fn load_crossbow(&mut self, ticks: i32) {
        let bow = self.acting();
        if (ticks as f32) < winding(&bow) {
            return;
        }
        // Rockets go in from the other hand.
        let load = if self.inventory.off.name() == "firework_rocket" && !self.inventory.other {
            let one = Stack { count: 1, ..self.inventory.off };
            if self.survival {
                self.inventory.off.take(1);
            }
            Some(one)
        } else {
            self.nock(false)
        };
        let Some(load) = load else { return };
        let n = if enchant::of(&bow, "multishot") > 0 { 3 } else { 1 };
        *self.inventory.hand_mut() = bow.with(|e| e.inside = (0..n).map(|i| (i, load)).collect());
        let at = self.eye();
        self.say("item.crossbow.loading_end", at, 1.0, 1.0);
    }
    /// `CrossbowItem.performShooting`.
    fn shoot_crossbow(&mut self, bow: Stack) {
        let load = bow.more.get().inside.clone();
        *self.inventory.hand_mut() = bow.with(|e| e.inside.clear());
        let yaw = self.player.yaw;
        for (i, what) in load {
            self.player.yaw = yaw + [0.0, -10.0f32, 10.0][i as usize % 3].to_radians();
            if what.name() == "firework_rocket" {
                let life = self.fuse(&what);
                let a = self.launch(Shot::Rocket, what, 0.0, 1.6, 1.0);
                a.life = life;
                self.wear(3);
            } else {
                self.fletch(what, &bow, 3.15, 1.0, i > 0);
                if let Some(a) = self.arrows.last_mut() {
                    a.full = true;
                }
                self.wear(1);
            }
        }
        self.player.yaw = yaw;
        let (at, pitch) = (self.eye(), 1.0 / (self.random.float() * 0.5 + 1.8) + 0.53);
        self.say("item.crossbow.shoot", at, 1.0, pitch);
    }
    /// How many ticks a rocket flies.
    fn fuse(&mut self, rocket: &Stack) -> i32 {
        10 * (1 + rocket.more.get().flight.max(1) as i32) + self.random.int(6) + self.random.int(7)
    }
    /// `TridentItem.releaseUsing`.
    fn throw_trident(&mut self, land: &mut dyn Land, ticks: i32) {
        if ticks < 10 {
            return;
        }
        let what = self.acting();
        let rush = enchant::of(&what, "riptide");
        let at = self.eye();
        if rush > 0 {
            if !self.soaked(land) {
                return;
            }
            self.wear(1);
            let d = math::forward(self.player.yaw, self.player.pitch);
            let power = 1.5 + 0.75 * (rush - 1) as f32;
            (0..3).for_each(|i| self.player.velocity[i] += d[i] * power);
            if self.player.on_ground {
                self.player.pos[1] += 1.2;
                self.player.on_ground = false;
            }
            self.spin = 20;
            self.say(["item.trident.riptide_1", "item.trident.riptide_2", "item.trident.riptide_3"][(rush as usize - 1).min(2)], at, 1.0, 1.0);
            return;
        }
        self.wear(1);
        let what = if self.survival { self.acting() } else { what };
        if what.empty() {
            return;
        }
        let lies = self.survival;
        let a = self.launch(Shot::Trident, what, 0.0, 2.5, 1.0);
        (a.damage, a.lies) = (8.0, lies);
        self.say("item.trident.throw", at, 1.0, 1.0);
        self.swap("");
    }
    /// `KineticWeapon.damageEntities`: a spear held out strikes by how fast one runs into them.
    fn charge(&mut self, land: &mut dyn Land, ticks: i32) {
        let held = self.acting();
        let Some(spear) = Spear::of(held.name()) else { return };
        let ticks = ticks - spear.delay;
        if ticks < 0 {
            return;
        }
        let d = math::forward(self.player.yaw, self.player.pitch);
        let ahead = |v: [f32; 3]| (0..3).map(|i| v[i] * d[i]).sum::<f32>() * 20.0;
        let own = ahead(std::array::from_fn(|i| (self.player.pos[i] - self.player.last[i]) as f32));
        let mut events = Vec::new();
        let mut met = false;
        for i in self.speared(land) {
            let m = &self.mobs[i];
            let id = m.id;
            if self.charged.iter().any(|c| c.0 == id && self.ticks < c.1) {
                continue;
            }
            let speed = (own - ahead(m.velocity)).max(0.0);
            self.charged.push((id, self.ticks + 10));
            let does = |(until, takes): (i32, f32), fast: f32| ticks <= until && fast >= takes;
            let (unseats, throws, hurts) = (does(spear.unseats, own), does(spear.throws, own), does(spear.hurts, speed));
            if unseats || throws || hurts {
                let hard = 1.0 + (speed * spear.factor).floor() + enchant::bonus(&held, Some(self.mobs[i].species), 0.0);
                met |= self.stab(i, &held, hard, hurts, throws, unseats, &mut events);
            }
        }
        if met {
            self.met = self.ticks;
            let at = self.eye();
            self.say(if held.name() == "wooden_spear" { "item.spear_wood.hit" } else { "item.spear.hit" }, at, 1.0, 1.0);
        }
        self.carry_out(land, events);
    }

    /// What is thrown, blown, worn or read.
    fn use_air(&mut self, land: &mut dyn Land, held: Stack, name: &'static str, item: &'static Item) -> bool {
        let at = self.eye();
        let low = 0.4 / (self.random.float() * 0.4 + 0.8);
        let hurl = |s: &mut Self, shot: Shot, up: f32, power: f32, sound: &'static str| {
            s.say(sound, at, 0.5, low);
            s.launch(shot, held, up, power, 1.0);
            s.cool(held.item, item.wait);
            s.swap("");
            true
        };
        match name {
            "snowball" => hurl(self, Shot::Snowball, 0.0, 1.5, "entity.snowball.throw"),
            "ice_ball" => {
                hurl(self, Shot::Ice, 0.0, 1.5, "entity.ice_ball.throw");
                // `IceBall.getDamage`: by how fast it still is.
                self.arrows.last_mut().expect("it was just thrown").damage = 2.0;
                true
            }
            "egg" | "blue_egg" | "brown_egg" => hurl(self, Shot::Egg, 0.0, 1.5, "entity.egg.throw"),
            "ender_pearl" => hurl(self, Shot::Pearl, 0.0, 1.5, "entity.ender_pearl.throw"),
            "experience_bottle" => hurl(self, Shot::Bottle, 20.0, 0.7, "entity.experience_bottle.throw"),
            "splash_potion" => hurl(self, Shot::Splash, 20.0, 0.5, "entity.splash_potion.throw"),
            "lingering_potion" => hurl(self, Shot::Linger, 20.0, 0.5, "entity.lingering_potion.throw"),
            "wind_charge" => hurl(self, Shot::Wind, 0.0, 1.5, "entity.wind_charge.throw"),
            "ender_eye" => self.throw_eye(land, held),
            "firework_rocket" if self.player.gliding => {
                let life = self.fuse(&held);
                let from = self.player.pos;
                self.arrows.push(Arrow { at: from, last: from, own: true, shot: Shot::Rocket, what: Stack { count: 1, ..held }, life, carried: true, ..Default::default() });
                self.swap("");
                true
            }
            "fishing_rod" => self.cast(land),
            "glass_bottle" => self.scoop(land),
            "goat_horn" => {
                let horn = held.more.get().horn.saturating_sub(1) as usize;
                let Some(h) = wares::lists().horns.get(horn) else { return false };
                self.say(h.sound.as_str(), at, h.range / 16.0, 1.0);
                self.cool(held.item, h.ticks);
                true
            }
            "map" => self.draw_map(land),
            "written_book" | "writable_book" => {
                self.reading = Some((held, None));
                true
            }
            "carrot_on_a_stick" | "warped_fungus_on_a_stick" => self.spur(name),
            "bucket" => self.bucket(land, name),
            _ if name.ends_with("_bucket") => (self.ruled() || matches!(name, "water_bucket" | "lava_bucket")) && self.bucket(land, name),
            _ if name == "bundle" || name.ends_with("_bundle") => self.empty_bundle(),
            _ if name.ends_with("_boat") || name.ends_with("_raft") => self.launch_boat(land, name),
            _ if item.armor.is_some() => {
                let (to, _, _) = item.armor.expect("just looked at");
                // What is cursed stays on.
                if enchant::of(&self.inventory.armor[to], "binding_curse") > 0 && self.survival {
                    return false;
                }
                let old = std::mem::replace(&mut self.inventory.armor[to], Stack { count: 1, ..held });
                let hand = self.inventory.hand_mut();
                hand.take(1);
                if hand.empty() {
                    *hand = old;
                } else if !old.empty() {
                    let rest = self.inventory.give(old);
                    if !rest.empty() {
                        self.drop(rest, at);
                    }
                }
                self.say(item.dress.as_str(), at, 1.0, 1.0);
                self.beat();
                true
            }
            _ => false,
        }
    }

    /// `Item.useOn` of those things that do something to the block they are held to.
    fn use_at(&mut self, land: &mut dyn Land, h: Hit, held: Stack, name: &'static str, item: &'static Item) -> bool {
        let p = h.at;
        let beside = crate::place::beside(p, h.face);
        let id = land.block(p[0], p[1], p[2]).unwrap_or(0);
        let block = land.blocks().get(id).block;
        let done = match name {
            "firework_rocket" => {
                let life = self.fuse(&held);
                let d = crate::DIRS[h.face];
                let from: [f64; 3] = std::array::from_fn(|i| h.point[i] + d[i] as f64 * 0.15);
                let velocity = [self.random.triangle() * 0.0023, 0.05, self.random.triangle() * 0.0023];
                self.arrows.push(Arrow { at: from, last: from, velocity, own: true, shot: Shot::Rocket, what: Stack { count: 1, ..held }, life, ..Default::default() });
                self.swap("");
                true
            }
            // Water makes mud.
            "potion" if held.more.get().potion == wares::potion("water") && matches!(block, "dirt" | "coarse_dirt" | "rooted_dirt") && h.face != 0 => {
                let Some(mud) = land.blocks().state("mud") else { return false };
                self.change(land, p, mud);
                self.say("entity.generic.splash", middle(p), 1.0, 1.0);
                self.say("item.bottle.empty", middle(p), 1.0, 1.0);
                self.swap("glass_bottle");
                true
            }
            "compass" if block == "lodestone" => {
                self.say("item.lodestone_compass.lock", middle(p), 1.0, 1.0);
                let new = Stack { count: 1, ..held }.with(|e| e.target = Some(p));
                self.trade_one(new);
                true
            }
            "honeycomb" => self.wax(land, p, id, true),
            "lead" => self.tie(land, p, block),
            "painting" => self.hang_painting(land, h),
            "item_frame" | "glow_item_frame" => self.hang_frame(land, h, name),
            "armor_stand" => self.stand(land, h),
            "end_crystal" => self.set_crystal(land, p, block),
            _ if name.ends_with("_cushion") => self.lay_cushion(land, h, name),
            _ if name.ends_with("minecart") => self.lay_cart(land, p, id, name),
            _ => match self.furnish(land, h, held, id, block) {
                Some(done) => done,
                None => {
                    let Some(s) = held.thing().and_then(Thing::egg) else { return false };
                    // On a mob spawner it changes what comes out of it; anywhere else one steps out.
                    let baby = false;
                    let at = if land.info(p[0], p[1], p[2]).is_some_and(|i| i.boxes.is_empty()) { p } else { beside };
                    let id = self.appear(land.world(), s, [at[0] as f64 + 0.5, at[1] as f64, at[2] as f64 + 0.5], baby, None);
                    if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                        m.set(flag::KEEP, true);
                        m.name = held.more.get().name.clone();
                    }
                    self.swap("");
                    true
                }
            },
        };
        if done {
            self.beat();
        }
        let _ = item;
        done
    }
    /// Takes one off what is held and puts this in its place.
    pub(super) fn trade_one(&mut self, new: Stack) {
        if self.survival {
            self.inventory.hand_mut().take(1);
        }
        if self.inventory.hand().empty() {
            *self.inventory.hand_mut() = new;
        } else {
            let rest = self.inventory.give(new);
            if !rest.empty() {
                let at = self.eye();
                self.drop(rest, at);
            }
        }
    }
    /// `HoneycombItem.useOn`, and an axe that takes the wax or the green off again (`AxeItem`).
    pub(super) fn wax(&mut self, land: &mut dyn Land, p: [i32; 3], id: u16, on: bool) -> bool {
        let block = land.blocks().get(id).block;
        let new = if on {
            if !block.contains("copper") || block.starts_with("waxed_") || block.ends_with("_ore") {
                return false;
            }
            format!("waxed_{block}")
        } else if let Some(bare) = block.strip_prefix("waxed_") {
            bare.to_string()
        } else {
            match ["oxidized_", "weathered_", "exposed_"].iter().position(|k| block.starts_with(k)) {
                Some(0) => block.replacen("oxidized_", "weathered_", 1),
                Some(1) => block.replacen("weathered_", "exposed_", 1),
                Some(_) => {
                    let bare = &block[8..];
                    if bare == "copper" { "copper_block".into() } else { bare.to_string() }
                }
                None => return false,
            }
        };
        let Some(new) = land.blocks().like(id, &new) else { return false };
        self.change(land, p, new);
        let (sound, bit) = if on {
            ("item.honeycomb.wax_on", Bit::WaxOn)
        } else if block.starts_with("waxed_") {
            ("item.axe.wax_off", Bit::WaxOff)
        } else {
            ("item.axe.scrape", Bit::Scrape)
        };
        self.say(sound, middle(p), 1.0, 1.0);
        for _ in 0..12 {
            let d = crate::DIRS[self.random.int(6) as usize];
            let at: [f64; 3] = std::array::from_fn(|i| p[i] as f64 + if d[i] == 0 { self.random.double() } else { 0.5 + d[i] as f64 * 0.55 });
            self.puff(bit, at, [0.0; 3]);
        }
        // The other half of a door follows.
        if on {
            self.swap("");
        } else {
            self.wear(1);
        }
        true
    }
    /// Tools and the like: they work on what is pointed at as long as the button is down.
    fn work(&mut self, land: &mut dyn Land, h: Hit, name: &'static str, item: &'static Item) -> bool {
        let p = h.at;
        let beside = crate::place::beside(p, h.face);
        let id = land.block(p[0], p[1], p[2]).unwrap_or(0);
        if matches!(item.tool, Tool::Hoe | Tool::Shovel | Tool::Axe) {
            let clear = land.info(p[0], p[1] + 1, p[2]).is_none_or(|i| i.boxes.is_empty()) && h.face != 0;
            let block = land.blocks().get(id).block;
            // `ShovelItem.useOn`: it puts out campfires.
            if item.tool == Tool::Shovel && block.ends_with("campfire") && land.blocks().property(id, "lit") == Some("true") {
                let Some(new) = land.blocks().alter(id, &[("lit", "false")]) else { return false };
                self.change(land, p, new);
                self.say("entity.generic.extinguish_fire", middle(p), 1.0, 1.0);
            } else if item.tool == Tool::Axe && (block.starts_with("waxed_") || ["oxidized_", "weathered_", "exposed_"].iter().any(|k| block.starts_with(k))) {
                if !self.wax(land, p, id, false) {
                    return false;
                }
                self.beat();
                return true;
            } else {
                let Some(new) = crate::place::worked(land.blocks(), id, item.tool).filter(|_| clear || item.tool == Tool::Axe) else { return false };
                self.change(land, p, new);
                if block == "rooted_dirt" && item.tool == Tool::Hoe && let Some(roots) = land.blocks().item("hanging_roots") {
                    self.drop(Stack::new(roots, 1), middle(beside));
                }
                self.say(match item.tool { Tool::Hoe => "item.hoe.till", Tool::Shovel => "item.shovel.flatten", _ => "item.axe.strip" }, middle(p), 1.0, 1.0);
            }
            self.beat();
            self.wear(1);
            return true;
        }
        match name {
            "bone_meal" => {
                let done = if self.ruled() {
                    self.act(land, |r, l, t| r.blocks.use_bone_meal(l, t, crate::rules::at(p), crate::rules::side(h.face), None, None)) == Some(true)
                } else if self.nourish(land, p, id) {
                    self.say("item.bone_meal.use", middle(p), 1.0, 1.0);
                    self.sprinkle(p, 8);
                    true
                } else {
                    false
                };
                if done {
                    self.beat();
                    self.swap("");
                }
                done
            }
            "flint_and_steel" | "fire_charge" => {
                if land.blocks().get(id).kind == Kind::Tnt {
                    self.prime(land, p, 80);
                } else if self.ruled() {
                    if !self.ignite(land, beside) {
                        return false;
                    }
                } else {
                    let fire = land.blocks().state("fire").filter(|&f| land.block(beside[0], beside[1], beside[2]) == Some(0) && crate::place::stands(land.world(), beside, f));
                    let Some(fire) = fire else { return false };
                    self.change(land, beside, fire);
                }
                let pitch = 0.8 + self.random.float() * 0.4;
                self.say(if name == "fire_charge" { "item.firecharge.use" } else { "item.flintandsteel.use" }, middle(beside), 1.0, pitch);
                self.beat();
                self.taken = true;
                if name == "fire_charge" { self.swap("") } else { self.wear(1) }
                true
            }
            _ => false,
        }
    }
    /// `BottleItem.use`: water from a source, or honey and such by the block.
    fn scoop(&mut self, land: &mut dyn Land) -> bool {
        let dir = math::forward(self.player.yaw, self.player.pitch).map(f64::from);
        let Some(h) = point(land.world(), self.eye(), dir, REACH, true) else { return false };
        if !land.info(h.at[0], h.at[1], h.at[2]).is_some_and(|i| i.fluid && !i.lava) {
            return false;
        }
        let at = self.eye();
        self.say("item.bottle.fill", at, 1.0, 1.0);
        let Some(t) = Thing::named("potion") else { return false };
        self.trade_one(Stack::new(t.id(), 1).with(|e| e.potion = wares::potion("water")));
        true
    }

    // What lasts on the player.

    /// `LivingEntity.addEffect`; `part` of it for what only comes from afar.
    pub fn feel(&mut self, e: Effect, part: f32) {
        match e.kind {
            fx::HEALTH => self.health = (self.health + ((4 << e.amp) as f32 * part + 0.5).floor()).min(self.strength()),
            fx::DAMAGE => self.harm(((6 << e.amp) as f32 * part + 0.5).floor(), Cause::Own),
            fx::SATURATION => self.eat(e.amp + 1, (e.amp + 1) as f32 * 2.0),
            _ => {
                if e.kind == fx::ABSORPTION && e.amp + 1 >= self.ills.level(fx::ABSORPTION) {
                    self.spare = 4.0 * (e.amp + 1) as f32;
                }
                self.ills.add(e);
            }
        }
    }
    /// The health one can have.
    pub fn strength(&self) -> f32 {
        HEALTH + 4.0 * self.ills.level(fx::HEALTH_BOOST) as f32
    }
    pub(super) fn ail(&mut self) {
        self.cools.retain_mut(|c| {
            c.1 -= 1;
            c.1 > 0
        });
        self.spin = (self.spin - 1).max(0);
        // `LivingEntity.aiStep`: seven seconds in powder snow, or with ice in the blood, and one freezes, unless leather keeps one warm.
        let icy = self.ills.has(fx::FREEZING);
        let warm = self.fire > 0 || self.inventory.armor.iter().any(|a| a.name().starts_with("leather_"));
        let cold = self.player.snowed as i32 + icy as i32;
        self.frozen = if warm || cold == 0 { (self.frozen - 2).max(0) } else { (self.frozen + cold).min(140) };
        if self.frozen >= 140 && !warm && self.ticks.is_multiple_of(40) {
            self.harm(if icy { 1.5 } else { 1.0 }, Cause::Own);
        }
        let v = self.player.velocity;
        if self.player.snowed && v[0].hypot(v[2]) > 0.003 && self.random.int(2) == 0 {
            let p = self.player.pos;
            let mut r = || (self.random.float() * 2.0 - 1.0) / 12.0;
            let way = [r(), 0.05, r()];
            self.puff(Bit::Snowflake, [p[0], p[1].floor() + 1.0, p[2]], way);
        }
        self.gloom.tick(self.ills.left(fx::DARKNESS), [22, 22, 22]);
        self.sway.tick(self.ills.left(fx::NAUSEA), [150, 20, 60]);
        self.reel = if self.sway.0 > 0.0 { self.reel + 7.0 } else { 0.0 };
        let f = self.ills.tick();
        if !self.ills.has(fx::ABSORPTION) {
            self.spare = 0.0;
        }
        if f.heals > 0.0 {
            self.health = (self.health + f.heals).min(self.strength());
        }
        self.health = self.health.min(self.strength());
        self.tire(f.tires);
        if f.poison && self.health > 1.0 || f.wither {
            self.harm(1.0, Cause::Own);
        }
        // `LivingEntity.tickEffects`: bubbles of its colors.
        if let Some(c) = self.ills.color().filter(|_| self.random.int(if self.ills.has(fx::INVISIBLE) { 15 } else { 4 }) == 0) {
            let p = self.player.pos;
            let at = [p[0] + self.random.triangle() as f64 * 0.3, p[1] + self.random.double() * 1.8, p[2] + self.random.triangle() as f64 * 0.3];
            self.puff(Puff::tinted(Bit::Effect, c), at, [0.0; 3]);
        }
        // What boots, leggings and the rest change.
        let a = &self.inventory.armor;
        let l = |i: usize, n| enchant::of(&a[i], n) as f32;
        let p = &self.player;
        let soul = l(3, "soul_speed");
        let wings = a[1].name() == "elytra" && a[1].worn + 1 < a[1].info().map_or(432, |i| i.lasts);
        self.player.traits = crate::player::Traits {
            speed: self.ills.pace() * (1.0 - 0.5 * self.frozen as f32 / 140.0) * if soul > 0.0 && self.on_soul { 1.0 + 0.3 + 0.105 * soul } else { 1.0 },
            sneak: (0.3 + 0.15 * l(2, "swift_sneak")).min(1.0),
            jump: self.ills.level(fx::JUMP),
            slow_fall: self.ills.has(fx::SLOW_FALLING),
            lift: self.ills.level(fx::LEVITATION),
            wade: (l(3, "depth_strider") / 3.0).min(1.0) * if p.on_ground { 1.0 } else { 0.5 },
            snow: a[3].name() == "leather_boots",
            wings,
            rocket: false,
        };
    }
    /// `InfestedMobEffect.onMobHurt`: now and then something crawls out of whoever is hurt.
    pub(super) fn infest(&mut self) {
        if self.ills.has(fx::INFESTED) && self.random.float() <= 0.1 {
            let p = self.player.pos;
            for _ in 0..1 + self.random.int(2) {
                self.birth(Species::Silverfish, [p[0], p[1] + self.player.height() as f64 / 2.0, p[2]], false);
            }
        }
    }
    /// `MobEffect.onMobRemoved`: what some potions do when whoever drank them dies.
    pub(super) fn part(&mut self, land: &mut dyn Land) {
        for (at, tall, ills) in std::mem::take(&mut self.parting) {
            if ills.has(fx::WIND) {
                let power = 3.0 + self.random.float() * 2.0;
                self.gust(land, [at[0], at[1] + tall as f64 / 2.0, at[2]], power, 1.0, Some(Species::Breeze));
            }
            if ills.has(fx::WEAVING) && let Some(web) = land.blocks().state("cobweb") {
                let (mut left, c) = (2 + self.random.int(2), at.map(|v| v.floor() as i32));
                for _ in 0..15 {
                    let p = c.map(|v| v + self.random.int(3) - 1);
                    let under = land.info(p[0], p[1] - 1, p[2]).is_some_and(|i| i.solid());
                    if left > 0 && under && land.info(p[0], p[1], p[2]).is_some_and(|i| i.gives_way) {
                        self.change(land, p, web);
                        left -= 1;
                    }
                }
            }
            if ills.has(fx::OOZING) {
                let near = self.mobs.iter().filter(|m| m.species == Species::Slime && distance2(m.at, at) < 9.0).count();
                for _ in 0..2.min(24usize.saturating_sub(near)) {
                    let id = self.birth(Species::Slime, [at[0], at[1] + 0.5, at[2]], false);
                    if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                        mobs::grow(m, 2);
                    }
                }
            }
        }
    }
    /// How blind the player is, 0 to 1 (`BlindnessFogEnvironment`).
    pub fn blinded(&self) -> f32 {
        (self.ills.left(fx::BLINDNESS) as f32 / 20.0).min(1.0)
    }
    /// `GameRenderer.getNightVisionScale`: it flickers when it ends.
    pub fn sees_at_night(&self, part: f32) -> f32 {
        let left = self.ills.left(fx::NIGHT_VISION);
        match left {
            0 => 0.0,
            201.. => 1.0,
            _ => 0.7 + ((left as f32 - part) * std::f32::consts::PI * 0.2).sin() * 0.3,
        }
    }

    /// The body after a tick.
    pub(super) fn embody(&mut self) {
        let seat = match (self.mount, self.craft) {
            (Some(id), _) => Some(self.mobs.iter().find(|m| m.id == id).map(|m| m.body_yaw)),
            (_, Some(id)) => Some(self.crafts.iter().find(|c| c.id == id && c.make() == super::craft::Make::Boat).map(|c| c.yaw.to_degrees())),
            _ => None,
        };
        let strikes = self.swing.at(1.0) > 0.0;
        self.figure.tick(&self.player, seat, strikes, self.dead());
    }
    /// How the player looks to others, `part` of the way to the next tick (`AvatarRenderer.extractRenderState`).
    pub fn human(&self, part: f32) -> crate::person::Human {
        use crate::person::Arm;
        let h = self.figure.shown(&self.player, part);
        let swing = self.swing.at(part).clamp(0.0, 1.0);
        let busy = self.eating > 0 || self.drawing > 0;
        let uses = busy.then_some(self.with_other as usize);
        let hands = [self.inventory.slots[self.inventory.held], self.inventory.off];
        let arms = [0, 1].map(|i| {
            let s = &hands[i];
            let name = s.name();
            if s.empty() {
                Arm::Empty
            } else if name == "crossbow" && swing == 0.0 && !s.more.get().inside.is_empty() {
                Arm::Loaded
            } else if name.ends_with("_spear") {
                Arm::Spear
            } else if uses == Some(i) && self.drawing > 0 {
                match name {
                    "shield" => Arm::Block,
                    "bow" => Arm::Bow,
                    "trident" => Arm::Throw,
                    "crossbow" => Arm::Wind,
                    "spyglass" => Arm::Spyglass,
                    "goat_horn" => Arm::Horn,
                    "brush" => Arm::Brush,
                    _ => Arm::Item,
                }
            } else {
                Arm::Item
            }
        });
        let used = &hands[self.with_other as usize];
        crate::person::Human {
            swing,
            jabs: self.swing.jab,
            arms,
            uses,
            ticks: if self.drawing > 0 { self.drawing as f32 + part } else { 0.0 },
            winds: winding(used),
            spear: crate::spear::Spear::of(used.name()),
            met: self.ticks.wrapping_sub(self.met) as f32 + part,
            rides: self.mount.is_some() || self.craft.is_some(),
            spins: self.spin > 0,
            shakes: self.frozen >= 140,
            ..h
        }
    }

    /// `BlocksAttacks`: a shield held up for a quarter of a second takes all that comes from the front.
    pub fn blocks_from(&self, from: [f64; 3]) -> bool {
        let held = if self.with_other { self.inventory.off } else { self.inventory.slots[self.inventory.held] };
        if self.drawing < 5 || held.name() != "shield" {
            return false;
        }
        let to = [from[0] - self.player.pos[0], from[2] - self.player.pos[2]];
        let l = to[0].hypot(to[1]).max(1e-6);
        let (x, z) = (-self.player.yaw.sin() as f64, self.player.yaw.cos() as f64);
        (to[0] * x + to[1] * z) / l > 0.0
    }
    /// The shield takes a blow; an axe strikes it down for five seconds.
    pub(super) fn parry(&mut self, damage: f32, by_axe: bool) {
        let at = self.player.pos;
        self.inventory.other = self.with_other;
        let shield = self.acting();
        if damage >= 3.0 {
            self.wear(1 + damage.floor() as u16);
        }
        self.inventory.other = false;
        let pitch = 0.8 + self.random.float() * 0.4;
        self.say("item.shield.block", at, 1.0, pitch);
        if by_axe {
            self.cool(shield.item, 100);
            self.drawing = 0;
            self.taken = true;
            self.say("item.shield.break", at, 0.8, pitch);
        }
    }
    /// `LivingEntity.checkTotemDeathProtection`.
    pub(super) fn saved(&mut self) -> bool {
        let slot = if self.inventory.slots[self.inventory.held].name() == "totem_of_undying" {
            &mut self.inventory.slots[self.inventory.held]
        } else if self.inventory.off.name() == "totem_of_undying" {
            &mut self.inventory.off
        } else {
            return false;
        };
        slot.take(1);
        self.health = 1.0;
        self.ills.clear();
        for e in [Effect::new(fx::REGENERATION, 900, 1), Effect::new(fx::ABSORPTION, 100, 1), Effect::new(fx::FIREPROOF, 800, 0)] {
            self.feel(e, 1.0);
        }
        let at = self.player.pos;
        self.say("item.totem.use", at, 1.0, 1.0);
        for _ in 0..60 {
            let v = [self.random.triangle() * 0.5, self.random.float() * 0.6, self.random.triangle() * 0.5];
            self.puff(Bit::Totem, [at[0], at[1] + 1.0, at[2]], v);
        }
        self.revived = 40;
        true
    }
    /// How far the view is drawn near: by a spyglass, or a bow (`Player.getFieldOfViewModifier`).
    pub fn zoom(&self) -> f32 {
        let held = if self.with_other { self.inventory.off } else { self.inventory.slots[self.inventory.held] };
        if self.drawing == 0 {
            return 1.0;
        }
        match held.name() {
            "spyglass" => 0.1,
            "bow" => {
                let t = (self.drawing as f32 / 20.0).min(1.0);
                1.0 - t * t * 0.15
            }
            _ => 1.0,
        }
    }
    /// A stack of a thing by its name, with something said about it.
    pub(super) fn made(&self, blocks: &Blocks, name: &str, count: u8, e: Extra) -> Stack {
        items::by_name(blocks, name).map_or_else(Stack::default, |i| Stack { more: More::of(e), ..Stack::new(i, count) })
    }
}
