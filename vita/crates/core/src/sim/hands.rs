//! What the player's hands do: blows, digging, putting blocks down, and what each thing does when it is used.
use super::*;
use crate::blocks::{Tool, point};
use crate::mobs::{Class, Who, flag};
use crate::looks::COLORS;
use crate::window;

impl Sim {
    pub(super) fn hands(&mut self, land: &mut dyn Land, act: &Act) {
        let held = self.inventory.hand();
        let thing = held.thing();
        self.rested = self.rested.saturating_add(1);
        if (self.inventory.held, held.item) != self.was_held {
            self.was_held = (self.inventory.held, held.item);
            (self.rested, self.eating, self.drawing) = (0, 0, 0);
        }
        if act.attack_now {
            self.swing = 6;
        }
        if !act.attack {
            self.mining = None;
        } else if let Some(id) = self.target {
            if act.attack_now {
                self.blow(land, id, thing);
            }
        } else if let Some(h) = self.hit {
            self.dig(land, h, thing);
        } else {
            self.mining = None;
            if act.attack_now {
                self.rested = 0;
            }
        }
        if !act.use_ {
            if self.drawing > 0 {
                self.shoot();
            }
            (self.eating, self.drawing, self.taken) = (0, 0, false);
            return;
        }
        if act.use_now {
            self.taken = false;
        }
        if self.taken {
            return;
        }
        let busy = self.eating > 0 || self.drawing > 0;
        if act.use_now && !busy && self.reach_out(land, thing) {
            (self.taken, self.wait) = (true, 4);
            self.swing = 6;
            return;
        }
        let name = held.name();
        if let Some((food, rest)) = thing.and_then(|t| t.item().food)
            && (self.survival && self.needs.food < 20 || name.contains("golden_apple") || name == "honey_bottle")
            && self.target.is_none_or(|_| busy)
        {
            self.eating += 1;
            if self.eating % 6 == 4 {
                let (at, loud) = (self.eye(), 0.5 + 0.5 * self.random.int(2) as f32);
                let pitch = 1.0 + self.random.triangle() * 0.2;
                self.say(if name.ends_with("_bottle") || name == "potion" { "entity.generic.drink" } else { "entity.generic.eat" }, at, loud, pitch);
            }
            if self.eating >= 32 {
                self.eating = 0;
                self.eat(food, rest);
                let (at, pitch) = (self.eye(), 0.9 + self.random.float() * 0.1);
                self.say("entity.player.burp", at, 0.5, pitch);
                if name.contains("golden_apple") {
                    self.health = (self.health + if name == "golden_apple" { 4.0 } else { 16.0 }).min(HEALTH);
                }
                let left = if name.ends_with("_stew") || name.ends_with("_soup") { "bowl" } else if name == "honey_bottle" { "glass_bottle" } else { "" };
                self.swap(left);
            }
        } else if name == "milk_bucket" {
            self.eating += 1;
            if self.eating >= 32 {
                self.eating = 0;
                self.fire = 0;
                self.swap("bucket");
            }
        } else if name == "bow" {
            if !self.survival || self.quiver().is_some() {
                self.drawing += 1;
            }
        } else if act.use_now || self.wait == 0 {
            self.wait = 4;
            self.use_held(land, held, thing, act.use_now);
        }
    }

    /// How near the next full blow is, 0..=1.
    pub fn ready(&self) -> f32 {
        let pause = self.inventory.hand().thing().map_or(5.0, |t| t.item().pause);
        if pause <= 5.0 { 1.0 } else { ((self.rested as f32 + 0.5) / pause).min(1.0) }
    }
    /// Uses up what is held, and puts `left` in its place where it leaves something.
    fn swap(&mut self, left: &str) {
        if !self.survival {
            return;
        }
        self.inventory.spend();
        if let Some(t) = Thing::named(left) {
            let s = Stack::new(t.id(), 1);
            if self.inventory.hand().empty() {
                self.inventory.slots[self.inventory.held] = s;
            } else {
                let rest = self.inventory.give(s);
                if !rest.empty() {
                    let at = self.eye();
                    self.drop(rest, at);
                }
            }
        }
    }
    /// Wears the tool in hand.
    fn wear(&mut self, by: u16) {
        if self.survival && self.inventory.wear(by) {
            let (at, pitch) = (self.eye(), 0.8 + self.random.float() * 0.4);
            self.say("entity.item.break", at, 0.8, pitch);
        }
    }

    /// `Player.attack`, with its pause between two full blows.
    fn blow(&mut self, land: &mut dyn Land, id: u32, thing: Option<Thing>) {
        let (damage, pause) = thing.map_or((1.0, 5.0), |t| (t.item().damage, t.item().pause));
        let full = ((self.rested as f32 + 0.5) / pause).clamp(0.0, 1.0);
        self.rested = 0;
        let mut damage = (damage * (0.2 + full * full * 0.8) - self.weakened()).max(0.0);
        let p = &self.player;
        let (from, yaw) = (p.pos, p.yaw);
        let eye = self.eye();
        let hard = full > 0.9 && p.fall > 0.0 && !p.on_ground && !p.wet && !p.climbing && !self.sprinting;
        if hard {
            damage *= 1.5;
        }
        let push = self.sprinting && full > 0.9;
        let mut events = Vec::new();
        let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) else { return };
        if m.is_ball() {
            let sight = math::forward(self.player.yaw, self.player.pitch);
            m.kick(land.world(), damage, eye, from, sight, &mut events);
            self.tire(0.1);
            self.carry_out(land, events);
            return;
        }
        let before = m.health;
        let struck = m.damage(damage, Some(from), Some(Who::Player), &mut events);
        let lost = before - m.health.max(0.0);
        if struck && push {
            m.knock(0.5, yaw.sin() as f64, -yaw.cos() as f64);
        }
        // `Guardian.hurtServer`: its thorns, while it stays where it is.
        if struck && matches!(m.species, Species::Guardian | Species::ElderGuardian) && !m.is(flag::DANCE) {
            events.push(Event::Hurt { who: Who::Player, damage: 2.0, from: m.at, by: id, ill: None, push: 0.0 });
        }
        let murdered = struck && m.species == Species::Villager && !m.alive();
        let (at, size) = (m.at, [m.width(), m.height()]);
        // `Player.isSweepAttack`: a sword goes on to what stands beside.
        let sweeps = full > 0.9 && !hard && !push && p.on_ground && !self.sprinting && thing.is_some_and(|t| t.item().tool == Tool::Sword);
        let blow = if !struck {
            "entity.player.attack.nodamage"
        } else if hard {
            "entity.player.attack.crit"
        } else if full > 0.9 {
            "entity.player.attack.strong"
        } else {
            "entity.player.attack.weak"
        };
        self.say(blow, from, 1.0, 1.0);
        if struck && push {
            self.say("entity.player.attack.knockback", from, 1.0, 1.0);
        }
        if struck {
            // `Villager.tellWitnessesThatIWasMurdered`.
            if murdered {
                for w in self.mobs.iter_mut().filter(|w| w.id != id && w.species == Species::Villager && distance2(w.at, at) < 256.0) {
                    w.count[5] += 125;
                }
            }
            self.quarry = Some((id, self.ticks));
            self.tire(0.1);
            if hard {
                self.sparks(Bit::Crit, at, size);
            }
            if lost > 2.0 {
                self.cloud(Bit::Damage, [at[0], at[1] + size[1] as f64 * 0.5, at[2]], [0.1, 0.0, 0.1], 0.2, (lost * 0.5) as i32);
            }
            if sweeps {
                self.sweep_round(id, at, size, yaw, &mut events);
            }
            if let Some(t) = thing.filter(|t| t.item().tool != Tool::None) {
                self.wear(if t.item().tool == Tool::Sword { 1 } else { 2 });
            }
        }
        self.carry_out(land, events);
    }

    /// `Player.doSweepAttack`: those within a block of the one that was struck are struck lightly too.
    fn sweep_round(&mut self, id: u32, at: [f64; 3], size: [f32; 2], yaw: f32, events: &mut Vec<Event>) {
        let me = self.player.pos;
        for m in self.mobs.iter_mut().filter(|m| m.id != id && m.alive() && !m.is_ball()) {
            let near = (size[0] + m.width()) as f64 / 2.0 + 1.0;
            let beside = (m.at[0] - at[0]).abs() < near && (m.at[2] - at[2]).abs() < near && m.at[1] < at[1] + size[1] as f64 + 0.25 && m.at[1] + m.height() as f64 > at[1] - 0.25;
            if beside && distance2(m.at, me) < 9.0 && !(m.is(flag::TAME) && matches!(m.species, Species::Wolf | Species::Cat)) {
                m.knock(0.4, yaw.sin() as f64, -yaw.cos() as f64);
                m.damage(1.0, Some(me), Some(Who::Player), events);
            }
        }
        self.say("entity.player.attack.sweep", me, 1.0, 1.0);
        let (x, z) = (-yaw.sin() as f64, yaw.cos() as f64);
        self.puff(Bit::Sweep, [me[0] + x, me[1] + 0.9, me[2] + z], [0.0; 3]);
    }

    fn dig(&mut self, land: &mut dyn Land, h: Hit, thing: Option<Thing>) {
        let [x, y, z] = h.at;
        let Some(id) = land.block(x, y, z) else { return };
        let info = land.blocks().get(id);
        let at = middle(h.at);
        if !self.survival {
            // Creative breaks at once, then again every five ticks.
            if self.mining.is_none_or(|m| m.progress >= 5.0) {
                self.mining = Some(Mining { at: h.at, progress: 0.0 });
                self.swing = 6;
                self.by_hand = true;
                self.shatter(land, h.at, false);
                self.by_hand = false;
            }
            if let Some(m) = &mut self.mining {
                m.progress += 1.0;
            }
            return;
        }
        let (gets, hard) = (items::gets(info, thing), info.hardness > 0.0);
        let part = items::mining(info, thing, self.player.on_ground, self.player.under) * if self.tired_arms() { 0.027 } else { 1.0 };
        if self.ruled() && self.mining.is_none_or(|m| m.at != h.at) {
            self.act(land, |r, l, t| r.blocks.attack_block(l, t, crate::rules::at(h.at)));
        }
        let progress = self.mining.filter(|m| m.at == h.at).map_or(0.0, |m| m.progress) + part;
        self.mining = Some(Mining { at: h.at, progress });
        if self.swing == 0 {
            self.swing = 6;
        }
        if self.ticks.is_multiple_of(4) {
            self.sound(Sound::Block(Deed::Dig, id), at);
            self.chip(land.blocks().get(id), id, h.at, h.face);
        }
        if progress >= 1.0 {
            self.mining = None;
            self.by_hand = true;
            self.shatter(land, h.at, gets);
            self.by_hand = false;
            self.tire(0.005);
            if let Some(t) = thing.filter(|t| hard && t.item().tool != Tool::None) {
                self.wear(if t.item().tool == Tool::Sword { 2 } else { 1 });
            }
        }
    }

    fn quiver(&self) -> Option<u16> {
        let arrow = Thing::named("arrow")?.id();
        (self.inventory.count(arrow) > 0).then_some(arrow)
    }
    /// `BowItem.releaseUsing`.
    fn shoot(&mut self) {
        let t = self.drawing as f32 / 20.0;
        let power = ((t * t + t * 2.0) / 3.0).min(1.0);
        if power < 0.1 {
            return;
        }
        if self.survival {
            let Some(arrow) = self.quiver() else { return };
            self.inventory.remove(arrow);
            self.wear(1);
        }
        let dir = math::forward(self.player.yaw, self.player.pitch);
        let mut from = self.eye();
        from[1] -= 0.1;
        let velocity = std::array::from_fn(|i| dir[i] * power * 3.0 + self.random.triangle() * 0.0172);
        self.arrows.push(Arrow { at: from, last: from, velocity, age: 0, stuck: false, own: true, full: power >= 1.0, shot: Shot::Arrow, by: None, damage: 2.0 });
        let pitch = 1.0 / (self.random.float() * 0.4 + 1.2) + power * 0.5;
        self.say("entity.arrow.shoot", from, 1.0, pitch);
    }

    /// The first press: a mob or a block that answers to being used. Returns whether one did.
    fn reach_out(&mut self, land: &mut dyn Land, thing: Option<Thing>) -> bool {
        if let Some(id) = self.target {
            return self.use_on(id, thing, land);
        }
        let Some(h) = self.hit else { return false };
        // Whoever sneaks with something in hand means that.
        (!self.sneaking || self.inventory.hand().empty()) && self.use_block(land, h)
    }

    /// `BeehiveBlock.useItemOn`: shears for its comb, a bottle for its honey, once it is full.
    fn harvest(&mut self, land: &mut dyn Land, p: [i32; 3]) -> bool {
        let held = Thing::of(self.inventory.hand().item).map_or("", |t| t.name());
        if !matches!(held, "shears" | "glass_bottle") || self.hives.get(&p).is_none_or(|h| h.honey < 5) {
            return false;
        }
        if held == "shears" {
            self.say("block.beehive.shear", middle(p), 1.0, 1.0);
            if let Some(i) = items::by_name(land.blocks(), "honeycomb") {
                self.drop(Stack::new(i, 3), [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5]);
            }
            self.wear(1);
        } else {
            self.say("item.bottle.fill", middle(p), 1.0, 1.0);
            self.swap("honey_bottle");
        }
        if let Some(h) = self.hives.get_mut(&p) {
            h.honey = 0;
        }
        self.sweeten(land, p, 0);
        // `CampfireBlock.isSmokeyPos`: smoke keeps them calm.
        let smoke = (1..=5).map(|i| [p[0], p[1] - i, p[2]]).find(|q| land.info(q[0], q[1], q[2]).is_none_or(|i| !i.boxes.is_empty())).and_then(|q| land.block(q[0], q[1], q[2])).is_some_and(|id| land.blocks().get(id).block.ends_with("campfire") && land.blocks().property(id, "lit") == Some("true"));
        if !smoke {
            self.rouse(p, true);
        }
        true
    }
    fn use_block(&mut self, land: &mut dyn Land, h: Hit) -> bool {
        let p = h.at;
        let Some(id) = land.block(p[0], p[1], p[2]) else { return false };
        if matches!(land.blocks().get(id).block, "beehive" | "bee_nest") {
            return self.harvest(land, p);
        }
        if self.ruled() {
            if self.compost(land, p, id) {
                return true;
            }
            let held = self.inventory.hand();
            let name = if held.empty() { String::new() } else { items::name(land.blocks(), held.item) };
            let filled = matches!(land.blocks().get(id).block, "flower_pot" | "cake" | "respawn_anchor") && !name.is_empty();
            let done = self.click(land, &h, &name);
            // What went into the block is gone from the hand.
            if filled && land.block(p[0], p[1], p[2]) != Some(id) && done.should_swing() && !name.is_empty() && land.blocks().get(land.block(p[0], p[1], p[2]).unwrap_or(0)).block != "cake" {
                self.swap("");
            }
            return done.consumes_action();
        }
        let b = land.blocks();
        let info = b.get(id);
        let property = |k: &str| b.property(id, k).unwrap_or("");
        match info.kind {
            Kind::Door | Kind::Trapdoor | Kind::Gate if info.block.starts_with("iron_") => return false,
            Kind::Door | Kind::Trapdoor | Kind::Gate => {
                let open = if property("open") == "true" { "false" } else { "true" };
                let mut to = vec![("open", open)];
                // A gate swings away from whoever opens it.
                let mine = ["down", "up", "north", "south", "west", "east"][place::ahead(self.player.yaw)];
                let gone = |a: &str, b: &str| matches!((a, b), ("north", "south") | ("south", "north") | ("east", "west") | ("west", "east"));
                if info.kind == Kind::Gate && open == "true" && gone(property("facing"), mine) {
                    to.push(("facing", mine));
                }
                let creak = creak(&info.block, info.kind, open == "true");
                let other = place::other(land.world(), p, id).and_then(|q| Some((q, b.alter(land.block(q[0], q[1], q[2])?, &to)?)));
                let Some(new) = b.alter(id, &to) else { return false };
                self.change(land, p, new);
                if let Some((q, new)) = other {
                    self.change(land, q, new);
                }
                let pitch = 0.9 + self.random.float() * 0.1;
                self.say(creak, middle(p), 1.0, pitch);
            }
            Kind::Table | Kind::Cutter | Kind::Furnace(_) | Kind::Chest => return self.open(land, p, id),
            Kind::Bed => self.sleep(p),
            Kind::Cake => {
                if self.survival && self.needs.food >= 20 {
                    return false;
                }
                self.eat(2, 0.4);
                let bites: u8 = property("bites").parse().unwrap_or(0) + 1;
                let next = b.alter(id, &[("bites", &bites.to_string())]).filter(|_| bites < 7).unwrap_or(0);
                self.change(land, p, next);
                self.sound(Sound::Named("entity.generic.eat"), middle(p));
            }
            Kind::Berry => {
                let age: i32 = property("age").parse().unwrap_or(0);
                if age < 2 || self.inventory.hand().name() == "bone_meal" && age < 3 {
                    return false;
                }
                let (young, berries) = (b.alter(id, &[("age", "1")]).unwrap_or(id), Thing::named("sweet_berries"));
                let n = 1 + self.random.int(2) + (age == 3) as i32;
                self.change(land, p, young);
                if let Some(t) = berries {
                    self.drop(Stack::new(t.id(), n as u8), middle(p));
                }
                let pitch = 0.8 + self.random.float() * 0.4;
                self.say("block.sweet_berry_bush.pick_berries", middle(p), 1.0, pitch);
            }
            _ => return false,
        }
        true
    }

    /// Opens the screen of a block that has one. Whether it did.
    pub(super) fn open(&mut self, land: &mut dyn Land, p: [i32; 3], id: u16) -> bool {
        let info = land.blocks().get(id);
        if self.open_shelf(land, p, info.block) {
            return true;
        }
        match info.kind {
            Kind::Table => self.window = Some(Window::new(window::Kind::Table)),
            Kind::Cutter => self.window = Some(Window::new(window::Kind::Cutter)),
            Kind::Furnace(k) => {
                self.stores.entry(p).or_insert_with(|| Store::new(true, 3));
                self.window = Some(Window::new(window::Kind::Furnace(p, k)));
            }
            Kind::Chest => {
                let (first, second) = place::halves(land.world(), p, id);
                // Nothing may lie on its lid.
                if info.block != "barrel" && [Some(first), second].into_iter().flatten().any(|p| land.info(p[0], p[1] + 1, p[2]).is_some_and(|i| i.opaque)) {
                    return false;
                }
                let lid = if info.block == "barrel" { "block.barrel.open" } else { "block.chest.open" };
                for p in [Some(first), second].into_iter().flatten() {
                    self.unlock(land, p);
                    self.stores.entry(p).or_insert_with(|| Store::new(false, 27));
                }
                self.window = Some(Window::new(window::Kind::Chest(first, second)));
                let pitch = 0.9 + self.random.float() * 0.1;
                self.say(lid, middle(p), 0.5, pitch);
            }
            _ => return false,
        }
        true
    }

    /// `ServerPlayer.startSleepInBed`, without the wait.
    pub(super) fn sleep(&mut self, p: [i32; 3]) {
        let at = middle(p);
        let near = |m: &Mob| m.hostile() && m.kind().class == Class::Monster && m.alive() && (m.at[0] - at[0]).abs() < 8.0 && (m.at[2] - at[2]).abs() < 8.0 && (m.at[1] - at[1]).abs() < 5.0;
        let fresh = self.spawn != self.player.pos;
        self.spawn = self.player.pos;
        // By day only a thunderstorm lets one sleep.
        self.notice = Some(if !(12542..23460).contains(&self.time) && self.weather.thunder < 0.9 {
            if fresh { "Respawn point set. You can sleep only at night" } else { "You can sleep only at night" }
        } else if self.mobs.iter().any(near) {
            "You may not rest now; there are monsters nearby"
        } else {
            (self.time, self.slept) = (0, 20);
            self.weather.clear();
            (self.awake, self.days) = (0, self.days + 1);
            self.mobs.retain(|m| m.kind().class != Class::Monster || m.is(flag::KEEP));
            self.morning_gift();
            "Good morning"
        });
    }

    /// `Cat.CatRelaxOnOwnerGoal`: one that was free to lie down beside its owner brings something, seven times in ten.
    fn morning_gift(&mut self) {
        let me = self.player.pos;
        let near = |m: &&Mob| m.species == Species::Cat && m.is(flag::TAME) && !m.is(flag::SIT) && m.alive() && distance2(m.at, me) <= 100.0;
        let Some(at) = self.mobs.iter().find(near).map(|m| m.at) else { return };
        if self.random.float() >= 0.7 {
            return;
        }
        let all = ["rabbit_hide", "rabbit_foot", "chicken", "feather", "rotten_flesh", "string", "phantom_membrane"];
        if let Some(t) = Thing::named(all[(self.random.int(62) / 10) as usize]) {
            self.drop(Stack::new(t.id(), 1), [at[0], at[1] + 0.2, at[2]]);
        }
    }

    /// Uses the held thing on whatever is pointed at.
    fn use_held(&mut self, land: &mut dyn Land, held: Stack, thing: Option<Thing>, fresh: bool) {
        if held.empty() || self.target.is_some() {
            return;
        }
        let Some(t) = thing else {
            if let Some(h) = self.hit {
                self.put(land, held.item, h);
            }
            return;
        };
        let name = t.name();
        if fresh && let Some((at, ..)) = t.item().armor {
            // Puts it on, and takes off what was there.
            std::mem::swap(&mut self.inventory.armor[at], &mut self.inventory.slots[self.inventory.held]);
            let at = self.eye();
            self.say(dress(name), at, 1.0, 1.0);
            self.swing = 6;
            return;
        }
        if fresh && (name == "bucket" || name.ends_with("_bucket") && name != "milk_bucket" && (self.ruled() || matches!(name, "water_bucket" | "lava_bucket"))) {
            self.bucket(land, name);
            return;
        }
        let Some(h) = self.hit else { return };
        let beside = place::beside(h.at, h.face);
        let id = land.block(h.at[0], h.at[1], h.at[2]).unwrap_or(0);
        let binds = |s: &Self| s.rules.as_ref().is_some_and(|r| r.blocks.item_binding(&format!("minecraft:{name}")).is_some());
        if binds(self) {
            self.put(land, held.item, h);
        } else if let Some(block) = place::plants(name) {
            if let Some(state) = land.blocks().state(block).filter(|_| h.face == 1) {
                self.put(land, state, h);
            }
        } else if let (Some(s), true) = (t.egg(), fresh) {
            let baby = self.random.int(12) == 0 && s.kind().class != Class::Monster && !matches!(s.kind().young, mobs::Young::None);
            let id = self.appear(land.world(), s, [beside[0] as f64 + 0.5, beside[1] as f64, beside[2] as f64 + 0.5], baby, None);
            if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                m.set(flag::KEEP, true);
            }
            self.swing = 6;
            self.swap("");
        } else if matches!(t.item().tool, Tool::Hoe | Tool::Shovel | Tool::Axe) {
            let clear = land.info(h.at[0], h.at[1] + 1, h.at[2]).is_none_or(|i| i.boxes.is_empty()) && h.face != 0;
            let new = place::worked(land.blocks(), id, t.item().tool).filter(|_| clear || t.item().tool == Tool::Axe);
            if let Some(new) = new {
                self.change(land, h.at, new);
                self.say(match t.item().tool { Tool::Hoe => "item.hoe.till", Tool::Shovel => "item.shovel.flatten", _ => "item.axe.strip" }, middle(h.at), 1.0, 1.0);
                self.swing = 6;
                self.wear(1);
            }
        } else if name == "bone_meal" && self.ruled() {
            if self.act(land, |r, l, t| r.blocks.use_bone_meal(l, t, crate::rules::at(h.at), crate::rules::side(h.face), None, None)) == Some(true) {
                self.swing = 6;
                self.swap("");
            }
        } else if name == "bone_meal" {
            if self.nourish(land, h.at, id) {
                self.say("item.bone_meal.use", middle(h.at), 1.0, 1.0);
                self.swing = 6;
                self.swap("");
                self.sprinkle(h.at, 8);
            }
        } else if matches!(name, "flint_and_steel" | "fire_charge") && fresh {
            if land.blocks().get(id).kind == Kind::Tnt {
                self.prime(land, h.at, 80);
            } else {
                if self.ruled() {
                    if !self.ignite(land, beside) {
                        return;
                    }
                } else {
                    let fire = land.blocks().state("fire").filter(|&f| land.block(beside[0], beside[1], beside[2]) == Some(0) && place::stands(land.world(), beside, f));
                    let Some(fire) = fire else { return };
                    self.change(land, beside, fire);
                }
            }
            let pitch = 0.8 + self.random.float() * 0.4;
            self.say(if name == "fire_charge" { "item.firecharge.use" } else { "item.flintandsteel.use" }, middle(beside), 1.0, pitch);
            self.swing = 6;
            if name == "fire_charge" { self.swap("") } else { self.wear(1) }
        }
    }

    /// The green sparks of bone meal at work.
    pub(super) fn sprinkle(&mut self, p: [i32; 3], count: i32) {
        for _ in 0..count.min(24) {
            let at = [p[0] as f64 + self.random.double(), p[1] as f64 + self.random.double(), p[2] as f64 + self.random.double()];
            self.puff(Bit::Happy, at, [0.0; 3]);
        }
    }
    /// `ComposterBlock.useItemOn`. Whether what is held went in, or could have.
    fn compost(&mut self, land: &mut dyn Land, p: [i32; 3], id: u16) -> bool {
        if land.blocks().get(id).block != "composter" {
            return false;
        }
        let level: i32 = land.blocks().property(id, "level").and_then(|l| l.parse().ok()).unwrap_or(0);
        let held = self.inventory.hand();
        let chance = if held.empty() { 0.0 } else { items::compost(&items::name(land.blocks(), held.item)) };
        if level >= 7 || chance == 0.0 {
            return false;
        }
        let layers = (level == 0 || self.random.float() < chance) as i32;
        self.act(land, |r, l, t| r.blocks.composter_insert(l, t, crate::rules::at(p), layers));
        self.swap("");
        true
    }

    /// `BucketItem.use` by the rules: what a bucket takes up and gives back.
    fn ladle(&mut self, land: &mut dyn Land, name: &str, h: Hit) {
        use horizon_world::fluid::FluidKind;
        use horizon_world::level::BucketContent;
        let (at, creative, sneaking) = (crate::rules::at(h.at), !self.survival, self.sneaking);
        if name == "bucket" {
            let Some(id) = land.block(h.at[0], h.at[1], h.at[2]) else { return };
            let i = land.blocks().get(id);
            let sound = if i.lava { "item.bucket.fill_lava" } else if i.block == "powder_snow" { "item.bucket.fill_powder_snow" } else { "item.bucket.fill" };
            if let Some(Some(full)) = self.act(land, |r, l, t| r.blocks.bucket_pickup(l, t, at, creative)) {
                self.say(sound, middle(h.at), 1.0, 1.0);
                self.swing = 6;
                self.swap(full.trim_start_matches("minecraft:"));
            }
            return;
        }
        let who = name.strip_suffix("_bucket").and_then(Species::by_name);
        let (content, sound) = match name {
            "lava_bucket" => (BucketContent::Fluid(FluidKind::Lava), "item.bucket.empty_lava"),
            "powder_snow_bucket" => (BucketContent::Powder, "item.bucket.empty_powder_snow"),
            "water_bucket" => (BucketContent::Fluid(FluidKind::Water), "item.bucket.empty"),
            "sulfur_cube_bucket" => (BucketContent::Nothing, "item.bucket.empty_sulfur_cube"),
            "axolotl_bucket" => (BucketContent::MobWater, "item.bucket.empty_axolotl"),
            "tadpole_bucket" => (BucketContent::MobWater, "item.bucket.empty_tadpole"),
            _ => (BucketContent::MobWater, "item.bucket.empty_fish"),
        };
        let beside = crate::rules::at(place::beside(h.at, h.face));
        let wet = !matches!(name, "lava_bucket" | "powder_snow_bucket" | "sulfur_cube_bucket");
        let full = format!("minecraft:{sound}");
        let went = self.act(land, |r, l, t| {
            let first = if wet && r.blocks.is_liquid_container(horizon_world::level::LevelAccess::block_state(l, at)) { at } else { beside };
            r.blocks.bucket_empty(l, t, first, Some(beside), content, &full, sneaking, creative)
        });
        let Some(Some(p)) = went else { return };
        if let Some(s) = who {
            let was = self.inventory.hand().worn;
            let baby = s == Species::Tadpole || was.wrapping_sub(1) >> 12 & 1 != 0 && was > 0;
            let id = self.appear(land.world(), s, [p.x as f64 + 0.5, p.y as f64, p.z as f64 + 0.5], baby, None);
            if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                m.set(flag::KEEP, true);
                if s == Species::SulfurCube {
                    mobs::grow(m, 1);
                }
                if let Some(k) = was.checked_sub(1) {
                    (m.look, m.color, m.second) = ((k & 15) as u8, (k >> 4 & 15) as u8, (k >> 8 & 15) as u8);
                }
            }
        }
        self.swing = 6;
        self.swap("bucket");
    }
    /// Fills a bucket, or empties it.
    fn bucket(&mut self, land: &mut dyn Land, name: &str) {
        let dir = math::forward(self.player.yaw, self.player.pitch).map(f64::from);
        let Some(h) = point(land.world(), self.eye(), dir, if self.survival { REACH } else { REACH + 0.5 }, name == "bucket") else { return };
        if self.ruled() {
            return self.ladle(land, name, h);
        }
        if name == "bucket" {
            let Some(i) = land.info(h.at[0], h.at[1], h.at[2]).filter(|i| i.fluid && !i.wet) else { return };
            let i_lava = i.lava;
            let full = if i_lava { "lava_bucket" } else { "water_bucket" };
            self.change(land, h.at, 0);
            self.say(if i_lava { "item.bucket.fill_lava" } else { "item.bucket.fill" }, middle(h.at), 1.0, 1.0);
            self.swing = 6;
            self.swap(full);
            return;
        }
        let source = if name == "water_bucket" { land.blocks().water[8] } else { land.blocks().lava[8] };
        let here = land.info(h.at[0], h.at[1], h.at[2]).is_some_and(|i| i.gives_way);
        let p = if here { h.at } else { place::beside(h.at, h.face) };
        let free = land.info(p[0], p[1], p[2]).is_some_and(|i| i.boxes.is_empty() && (!i.fluid || i.amount < 8 || i.falling || i.lava == (name == "water_bucket")));
        if source != 0 && free {
            self.pour(land, p, source);
            self.say(if name == "water_bucket" { "item.bucket.empty" } else { "item.bucket.empty_lava" }, middle(p), 1.0, 1.0);
            self.swing = 6;
            self.swap("bucket");
        }
    }

    /// Puts a block down where the pointer is, unless somebody stands there.
    fn put(&mut self, land: &mut dyn Land, item: u16, h: Hit) {
        if self.ruled() {
            let name = items::name(land.blocks(), item);
            if let Some(p) = self.lay(land, &name, &h) {
                if matches!(name.as_str(), "beehive" | "bee_nest") {
                    self.hives.insert(p, super::wild::Hive { bees: 0, honey: 0, wait: 0 });
                }
                self.swing = 6;
                self.swap("");
            }
            return;
        }
        let Some(made) = place::place(land.world(), item, &h, self.player.yaw, self.sneaking) else { return };
        let b = land.blocks();
        let touches = |p: [i32; 3], id: u16, lo: [f64; 3], hi: [f64; 3]| {
            b.get(id).boxes.iter().any(|c| (0..3).all(|i| p[i] as f64 + (c[i] as f64) < hi[i] - 1e-3 && p[i] as f64 + c[i + 3] as f64 > lo[i] + 1e-3))
        };
        let me = self.player.pos;
        let r = WIDTH as f64 / 2.0;
        let mine = ([me[0] - r, me[1], me[2] - r], [me[0] + r, me[1] + self.player.height() as f64, me[2] + r]);
        for &(p, id) in &made {
            let mobs = self.mobs.iter().map(|m| m.bounds(0.0)).any(|b| touches(p, id, [b[0], b[1], b[2]], [b[3], b[4], b[5]]));
            if mobs || touches(p, id, mine.0, mine.1) {
                return;
            }
        }
        for (p, id) in made.iter().rev() {
            self.change(land, *p, *id);
            if matches!(land.blocks().get(*id).block, "beehive" | "bee_nest") {
                self.hives.insert(*p, super::wild::Hive { bees: 0, honey: 0, wait: 0 });
            }
        }
        // Its neighbours may reach out for it at once.
        self.sound(Sound::Block(Deed::Place, made[0].1), middle(made[0].0));
        self.swing = 6;
        self.swap("");
    }

    /// Offers what is held to a mob. Returns whether it answered.
    fn use_on(&mut self, id: u32, thing: Option<Thing>, land: &dyn Land) -> bool {
        use Species as S;
        let held = self.inventory.hand();
        let name = match thing {
            Some(t) => t.name(),
            None if held.empty() => "",
            None => land.blocks().get(held.item).block,
        };
        let whole = thing.is_none() && !held.empty() && land.blocks().get(held.item).solid();
        let near = distance2(self.player.pos, self.mobs.iter().find(|m| m.id == id).map_or([0.0; 3], |m| m.at)) < 9.0;
        let Some(m) = self.mobs.iter_mut().find(|m| m.id == id && m.alive()) else { return false };
        let (at, top, s) = (m.at, m.height() as f64, m.species);
        let above = [at[0], at[1] + top * 0.8, at[2]];
        let grown = !m.baby();
        let item = |n: &str| items::by_name(land.blocks(), n);
        let tame = m.is(flag::TAME);
        let dye = name.strip_suffix("_dye").and_then(|n| COLORS.iter().position(|d| *d == n)).map(|i| i as u8);
        // What tames those that can be, and how often it takes one try.
        let tamed = match s {
            S::Wolf => Some((name == "bone" && !m.is(flag::ANGRY), 3)),
            S::Cat => Some((matches!(name, "cod" | "salmon"), 3)),
            S::Parrot => Some((name.ends_with("_seeds"), 10)),
            // It has to come by itself.
            S::Ocelot => Some((matches!(name, "cod" | "salmon") && m.is(flag::TEMPTED) && near, 3)),
            _ => None,
        };
        // `Bucketable.bucketMobPickup`; a sulfur cube only while it is small.
        let kept = match s {
            S::Cod | S::Salmon | S::TropicalFish | S::Pufferfish | S::Axolotl | S::Tadpole => name == "water_bucket",
            S::SulfurCube => name == "bucket" && m.size == 1,
            _ => false,
        };
        if kept && let Some(full) = Thing::named(&format!("{}_bucket", s.name())) {
            // Which one it was goes with the bucket, in what tells other things' wear.
            let worn = 1 + (m.look as u16 % 16 | (m.color as u16 % 16) << 4 | (m.second as u16 % 16) << 8 | (m.baby() as u16) << 12);
            (m.health, m.dying) = (0.0, 100);
            self.say(match s { S::Axolotl => "item.bucket.fill_axolotl", S::Tadpole => "item.bucket.fill_tadpole", S::SulfurCube => "item.bucket.fill_sulfur_cube", _ => "item.bucket.fill_fish" }, at, 1.0, 1.0);
            let new = Stack { worn, ..Stack::new(full.id(), 1) };
            if self.inventory.hand().count > 1 {
                self.inventory.spend();
                let rest = self.inventory.give(new);
                if !rest.empty() {
                    self.drop(rest, at);
                }
            } else {
                self.inventory.slots[self.inventory.held] = new;
            }
            return true;
        }
        match (name, s) {
            ("shears", S::Sheep) if !m.is(flag::SHORN) && grown => {
                m.set(flag::SHORN, true);
                let wool = item(&format!("{}_wool", COLORS[m.color as usize % 16]));
                self.say("entity.sheep.shear", at, 1.0, 1.0);
                if let Some(w) = wool {
                    let n = 1 + self.random.int(3) as u8;
                    self.drop(Stack::new(w, n), [at[0], at[1] + 1.0, at[2]]);
                }
                self.wear(1);
            }
            ("shears", S::Mooshroom) if grown => {
                m.becomes = Some(S::Cow);
                let mushroom = item(if m.look == 0 { "red_mushroom" } else { "brown_mushroom" });
                self.say("entity.mooshroom.shear", at, 1.0, 1.0);
                self.dust(Bit::Explosion, above, 0.0, 1);
                if let Some(i) = mushroom {
                    self.drop(Stack::new(i, 5), above);
                }
                self.wear(1);
            }
            ("shears", S::Bogged) if !m.is(flag::SHORN) => {
                m.set(flag::SHORN, true);
                self.say("entity.bogged.shear", at, 1.0, 1.0);
                for n in ["red_mushroom", "brown_mushroom"] {
                    if let Some(i) = item(n) {
                        self.drop(Stack::new(i, 1), above);
                    }
                }
                self.wear(1);
            }
            ("brush", S::Armadillo) if grown => {
                self.say("entity.armadillo.brush", at, 1.0, 1.0);
                if let Some(i) = item("armadillo_scute") {
                    self.drop(Stack::new(i, 1), above);
                }
                self.wear(16);
            }
            ("bucket", S::Cow | S::Mooshroom | S::Goat) if grown => {
                self.say(if s == S::Goat { "entity.goat.milk" } else { "entity.cow.milk" }, at, 1.0, 1.0);
                self.swap("milk_bucket");
            }
            ("bowl", S::Mooshroom) if grown => {
                self.say("entity.mooshroom.milk", at, 1.0, 1.0);
                self.swap("mushroom_stew");
            }
            ("iron_ingot", S::IronGolem) if m.health < m.most => {
                m.health = (m.health + 25.0).min(m.most);
                self.say("entity.iron_golem.repair", at, 1.0, 1.0);
                self.swap("");
            }
            (_, S::Allay) if name != "" && m.carries == 0 => {
                (m.held, m.carries) = (thing, held.item);
                m.set(flag::KEEP | flag::TAME, true);
                self.say("entity.allay.item_given", at, 2.0, 1.0);
                self.swap("");
            }
            ("", S::Allay) if m.carries != 0 => {
                // With what it gathered.
                let (item, more) = (std::mem::take(&mut m.carries), std::mem::take(&mut m.count[1]));
                m.held = None;
                m.set(flag::TAME, false);
                self.say("entity.allay.item_taken", at, 2.0, 1.0);
                self.drop(Stack::new(item, 1 + more.clamp(0, 63) as u8), above);
            }
            // `Creeper.mobInteract`.
            ("flint_and_steel" | "fire_charge", S::Creeper) if m.count[0] == 0 => {
                m.count[0] = 1;
                self.say(if name == "fire_charge" { "item.firecharge.use" } else { "item.flintandsteel.use" }, at, 1.0, 1.0);
                if name == "fire_charge" { self.swap("") } else { self.wear(1) }
            }
            // `ZombieVillager.mobInteract`: weak, it can be cured.
            ("golden_apple", S::ZombieVillager) if m.count[2] == 0 && mobs::ills(&m.ills) & 4 != 0 => {
                m.count[2] = 3600 + m.random.int(2401);
                m.set(flag::KEEP, true);
                m.ills.retain(|i| !matches!(i, Ill::Weak(_)));
                self.say("entity.zombie_villager.cure", at, 1.0, 1.0);
                self.swap("");
            }
            ("shears", S::SulfurCube) if m.carries != 0 => {
                let item = std::mem::take(&mut m.carries);
                m.count[3] = 100;
                self.say("entity.sulfur_cube.eject", at, 1.0, 1.0);
                self.drop(Stack::new(item, 1), above);
                self.wear(1);
            }
            ("flint_and_steel" | "fire_charge", S::SulfurCube) if m.is_ball() => {
                let mut events = Vec::new();
                if !m.prime(land.world(), 120, &mut events) {
                    return false;
                }
                self.say(if name == "fire_charge" { "item.firecharge.use" } else { "item.flintandsteel.use" }, at, 1.0, 1.0);
                self.say("entity.tnt.primed", at, 1.0, 1.0);
                if name == "fire_charge" { self.swap("") } else { self.wear(1) }
            }
            // For another block it gives back the one it has.
            (_, S::SulfurCube) if whole && m.size > 1 && m.carries != held.item && m.count[4] == 0 && m.carries != 0 => {
                let old = std::mem::replace(&mut m.carries, held.item);
                self.say("entity.sulfur_cube.absorb", at, 1.0, 1.0);
                self.swap("");
                self.drop(Stack::new(old, 1), above);
            }
            (_, S::SulfurCube) if whole && m.size > 1 && m.carries == 0 => {
                m.carries = held.item;
                m.set(flag::KEEP, true);
                self.say("entity.sulfur_cube.absorb", at, 1.0, 1.0);
                self.swap("");
            }
            // `Dolphin.mobInteract`: for a fish it shows the way to a wreck.
            ("cod" | "salmon" | "tropical_fish" | "pufferfish" | "cooked_cod" | "cooked_salmon", S::Dolphin) => {
                if grown {
                    m.set(flag::FED, true);
                } else {
                    m.growth += -m.growth / 10;
                }
                self.say("entity.dolphin.eat", at, 1.0, 1.0);
                self.swap("");
            }
            // Chocolate is poison to them.
            ("cookie", S::Parrot) => {
                m.damage(1000.0, None, Some(Who::Player), &mut Vec::new());
                self.say("entity.parrot.death", at, 1.0, 1.0);
                self.swap("");
            }
            (_, S::Sheep) if dye.is_some_and(|d| d != m.color) && !m.is(flag::SHORN) => {
                m.color = dye.expect("just looked at");
                self.say("item.dye.use", at, 1.0, 1.0);
                self.swap("");
            }
            (_, S::Wolf | S::Cat) if tame && dye.is_some_and(|d| d != m.color) => {
                m.color = dye.expect("just looked at");
                self.swap("");
            }
            _ if !tame && tamed.is_some_and(|t| t.0) => {
                let lucky = m.random.int(tamed.expect("just looked at").1) == 0;
                if lucky {
                    m.set(flag::TAME | flag::KEEP, true);
                    m.set(flag::SIT, s != S::Parrot);
                    m.foe = None;
                    m.stop();
                    if s == S::Wolf {
                        (m.most, m.health, m.might, m.color) = (40.0, 40.0, 4.0, 14);
                    } else if s == S::Cat {
                        m.color = 14;
                    }
                }
                self.swap("");
                self.dust(if lucky { Bit::Heart } else { Bit::Smoke }, above, 0.5, 7);
            }
            _ => {
                let eats = m.eats(name);
                // What each food heals: `Wolf`, `Cat`, `AbstractHorse.handleEating` and their like.
                let points = thing.and_then(|t| t.item().food).map_or(1.0, |f| f.0 as f32);
                let heals = match s {
                    S::Wolf if tame => points * 2.0,
                    S::Cat if tame => points,
                    S::Horse | S::Donkey | S::Mule | S::SkeletonHorse | S::ZombieHorse => match name {
                        "wheat" => 2.0,
                        "sugar" => 1.0,
                        "hay_block" => 20.0,
                        "apple" | "carrot" => 3.0,
                        "golden_carrot" => 4.0,
                        _ => 10.0,
                    },
                    S::Llama | S::TraderLlama => if name == "hay_block" { 10.0 } else { 2.0 },
                    S::Camel | S::Nautilus => 2.0,
                    _ => 0.0,
                };
                if eats && heals > 0.0 && m.health < m.most {
                    m.health = (m.health + heals).min(m.most);
                } else if eats && !m.is(flag::POSE) | (s != S::Armadillo) && m.feed(name) {
                    self.dust(Bit::Heart, [at[0], at[1] + top * 0.8, at[2]], 0.6, 7);
                } else if tame && matches!(s, S::Wolf | S::Cat | S::Parrot) {
                    let sits = m.is(flag::SIT);
                    m.set(flag::SIT, !sits);
                    m.foe = None;
                    m.stop();
                    return true;
                } else if matches!(s, S::Villager | S::WanderingTrader) && grown {
                    let who = super::trade::trade_of(m).filter(|_| !m.is(flag::SLEEP));
                    if let Some(who) = who.filter(|_| m.deals.is_none()) {
                        m.deals = Some(Box::new(crate::deals::Deals::new(&self.book.market, who, m.look, &mut self.random)));
                    }
                    if who.is_some() && m.deals.as_ref().is_some_and(|d| !d.offers.is_empty()) {
                        self.window = Some(Window::new(window::Kind::Trade(m.id)));
                    } else {
                        // He has nothing to offer, and shakes his head.
                        m.count[2] = 40;
                        self.say(if s == S::Villager { "entity.villager.no" } else { "entity.wandering_trader.no" }, at, 1.0, 1.0);
                    }
                    return true;
                } else {
                    return false;
                }
                self.swap("");
                self.sound(Sound::Named("entity.generic.eat"), at);
            }
        }
        true
    }

    /// Arrows on their way.
    pub(super) fn shots(&mut self, land: &mut dyn Land) {
        let me = self.player.pos;
        let tall = self.player.height() as f64;
        let alive = !self.dead();
        let mut arrows = std::mem::take(&mut self.arrows);
        arrows.retain_mut(|a| {
            a.age += 1;
            a.last = a.at;
            if a.stuck {
                // One's own can be taken up again.
                let near = (0..3).all(|i| (a.at[i] - me[i] - if i == 1 { 0.9 } else { 0.0 }).abs() < if i == 1 { 1.4 } else { 1.0 });
                if a.own && near && alive && a.age > 6 && self.survival {
                    let Some(t) = Thing::named("arrow") else { return false };
                    if self.inventory.add(t.id(), 1) == 0 {
                        let pitch = (self.random.triangle() * 0.7 + 1.0) * 2.0;
                        self.say("entity.item.pickup", me, 0.2, pitch);
                        return false;
                    }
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
            let mine = if a.own || !alive { None } else { enter(a.at, dir, [me[0] - r, me[1] - 0.1, me[2] - r, me[0] + r, me[1] + tall + 0.1, me[2] + r]).map(|e| e.0) };
            let near = self.mobs.iter().filter(|m| m.alive() && Some(m.id) != a.by && m.mount != a.by.or(Some(0))).filter_map(|m| enter(a.at, dir, m.bounds(0.3)).map(|e| (e.0, Some(m.id))));
            let first = near.chain(mine.map(|d| (d, None))).filter(|e| e.0 <= far).min_by(|x, y| x.0.total_cmp(&y.0));
            let splashes = matches!(a.shot, Shot::Potion(_) | Shot::Harm);
            if splashes && (first.is_some() || wall.is_some()) {
                let d = first.map_or(far, |f| f.0);
                self.splash(land, std::array::from_fn(|i| a.at[i] + dir[i] * d), a);
                return false;
            }
            if let Some((_, who)) = first {
                let straight = matches!(a.shot, Shot::Arrow | Shot::Slow | Shot::Poison | Shot::Weak);
                let mut damage = if straight { (l as f32 * a.damage).ceil() } else { a.damage };
                if a.full {
                    damage += self.random.int(damage as i32 / 2 + 2) as f32;
                }
                let ill = match a.shot {
                    Shot::Slow => Some(Ill::Slow(600)),
                    Shot::Poison => Some(Ill::Poison(100)),
                    Shot::Weak => Some(Ill::Weak(600)),
                    Shot::Ice => Some(Ill::Freeze(100)),
                    _ => None,
                };
                let push = 0.0;
                let from = a.at;
                let mut events = Vec::new();
                match who {
                    None => events.push(Event::Hurt { who: Who::Player, damage, from, by: a.by.unwrap_or(0), ill, push }),
                    Some(id) => {
                        let by = if a.own { Some(Who::Player) } else { a.by.map(Who::Mob) };
                        if a.own {
                            self.quarry = Some((id, self.ticks));
                        }
                        let m = self.mobs.iter_mut().find(|m| m.id == id).expect("it was just hit");
                        // `Breeze.hurtServer` and an enderman that is gone before it arrives.
                        if m.species == Species::Enderman && !matches!(a.shot, Shot::Wind) {
                            m.count[3] = 1;
                            return false;
                        }
                        // `Breeze.deflection`: back it flies, at half its speed.
                        if m.species == Species::Breeze {
                            if a.shot != Shot::Wind {
                                a.velocity = a.velocity.map(|v| v * -0.5);
                                (a.by, a.own) = (Some(id), false);
                                self.say("entity.breeze.deflect", from, 1.0, 1.0);
                                return true;
                            }
                            return false;
                        }
                        if m.is_ball() {
                            m.bat(land.world(), damage, a.last, &mut events);
                        } else if m.damage(damage, Some([m.at[0] - dir[0], 0.0, m.at[2] - dir[2]]), by, &mut events) {
                            if let Some(ill) = ill {
                                m.sicken(ill);
                            }
                            if push > 0.0 {
                                m.knock(push, -dir[0], -dir[2]);
                            }
                        }
                    }
                }
                self.land_shot(a, from);
                self.carry_out(land, events);
                return false;
            }
            (0..3).for_each(|i| a.at[i] += dir[i] * far);
            if wall.is_some() {
                (a.stuck, a.age) = (true, 0);
                let at = a.at;
                self.land_shot(a, at);
                if !matches!(a.shot, Shot::Arrow | Shot::Slow | Shot::Poison | Shot::Weak | Shot::Trident) {
                    return false;
                }
            }
            let (keep, fall) = match a.shot {
                Shot::Wind => (1.0, 0.0),
                Shot::Spit => (0.99, 0.06),
                Shot::Ice => (0.99, 0.03),
                _ => (0.99, 0.05),
            };
            a.velocity = [a.velocity[0] * keep, a.velocity[1] * keep - fall, a.velocity[2] * keep];
            a.age < 1200
        });
        arrows.append(&mut self.arrows);
        self.arrows = arrows;
    }

    /// What is heard and seen where something that was sent arrives.
    fn land_shot(&mut self, a: &Arrow, at: [f64; 3]) {
        let pitch = 1.2 / (self.random.float() * 0.2 + 0.9);
        match a.shot {
            Shot::Trident => self.say("item.trident.hit", at, 1.0, 1.0),
            Shot::Wind => {
                self.say("entity.breeze.wind_burst", at, 1.0, 1.0);
                self.dust(Bit::Gust, at, 0.6, 3);
                // `BreezeWindCharge.explode`: it hurts nobody, but all within six blocks are blown away.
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
    /// `ThrownSplashPotion`: all within four blocks have some of it.
    fn splash(&mut self, land: &mut dyn Land, at: [f64; 3], a: &Arrow) {
        self.say("entity.splash_potion.break", at, 1.0, 1.0);
        self.scraps(land.blocks(), "splash_potion", at, 0.1, 8);
        // `PotionContents.getColor` of what the witches throw.
        let color = match a.shot {
            Shot::Harm => 0xa9656a,
            Shot::Potion(Ill::Poison(_)) => 0x87a363,
            Shot::Potion(Ill::Slow(_)) => 0x8bafe0,
            _ => 0x484d48,
        };
        for _ in 0..60 {
            let (far, turn) = (self.random.float() * 4.0, self.random.float() * std::f32::consts::TAU);
            let v = [turn.cos() * far, 0.01 + self.random.float() * 0.5, turn.sin() * far];
            let p = [at[0] + v[0] as f64 * 0.1, at[1] + 0.3, at[2] + v[2] as f64 * 0.1];
            let bit = if a.shot == Shot::Harm { Bit::InstantEffect } else { Bit::Effect };
            self.puff(Puff { scale: far, ..Puff::tinted(bit, color) }, p, v);
        }
        let by = a.by.unwrap_or(0);
        let share = |p: [f64; 3]| 1.0 - distance2(p, at).sqrt() as f32 / 4.0;
        let mut on = vec![(Who::Player, share(self.player.pos))];
        // Witches feel little of it.
        on.extend(self.mobs.iter().filter(|m| m.alive()).map(|m| (Who::Mob(m.id), share(m.at) * if m.species == Species::Witch { 0.15 } else { 1.0 })));
        let events = on.into_iter().filter(|o| o.1 > 0.0).map(|(who, part)| {
            let some = |t: i32| ((t as f32 * part) as i32).max(20);
            let (damage, ill) = match a.shot {
                Shot::Harm => (6.0 * part, None),
                Shot::Potion(Ill::Poison(t)) => (0.0, Some(Ill::Poison(some(t)))),
                Shot::Potion(Ill::Slow(t)) => (0.0, Some(Ill::Slow(some(t)))),
                Shot::Potion(Ill::Weak(t)) => (0.0, Some(Ill::Weak(some(t)))),
                _ => (0.0, None),
            };
            Event::Hurt { who, damage, from: at, by, ill, push: 0.0 }
        }).collect();
        self.carry_out(land, events);
    }

    /// The furnaces' fires.
    pub(super) fn cook(&mut self, land: &mut dyn Land) {
        let mut turned = Vec::new();
        for (&p, s) in self.stores.iter_mut().filter(|s| s.1.furnace) {
            let Some(id) = land.block(p[0], p[1], p[2]) else { continue };
            let Kind::Furnace(kind) = land.blocks().get(id).kind else { continue };
            let lit = window::burn(s, kind, &self.book, land.blocks());
            if lit != (land.blocks().property(id, "lit") == Some("true")) {
                turned.push((p, land.blocks().alter(id, &[("lit", if lit { "true" } else { "false" })])));
            }
        }
        // What a furnace has made is worth something once it is taken out.
        let taken: f32 = self.stores.values_mut().filter(|s| s.furnace && s.worth > 0.0 && s.items[2].empty()).map(|s| std::mem::take(&mut s.worth)).sum();
        if taken > 0.0 {
            let at = self.player.pos;
            self.reward_part(taken, at);
        }
        for (p, id) in turned {
            if let Some(id) = id {
                self.change(land, p, id);
            }
        }
        // Whoever is far from it, or whose block is gone, no longer has it open.
        if let Some(window::Kind::Chest(p, _) | window::Kind::Furnace(p, _) | window::Kind::Shelf(p, _)) = self.window.as_ref().map(|w| w.kind)
            && (!self.stores.contains_key(&if land.info(p[0], p[1], p[2]).is_some_and(|i| i.block == "ender_chest") { super::ENDER } else { p }) || distance2(middle(p), self.eye()) > 64.0)
        {
            self.shut();
        }
        if self.window.is_none() {
            // An empty chest needs no remembering.
            self.stores.retain(|_, s| s.burn > 0 || s.items.iter().any(|s| !s.empty()));
        }
    }

    /// Fills a chest of the game's own buildings when somebody first gets at it.
    pub(super) fn unlock(&mut self, land: &mut dyn Land, p: [i32; 3]) {
        let Some(table) = land.unlock(p) else { return };
        let Some((_, pools)) = crate::pack::pack().and_then(|k| k.chests.iter().find(|c| c.0 == table)) else { return };
        let found = crate::loot::roll(pools, &crate::loot::Case { shears: false, is: &|_| None }, &mut self.random);
        let things = found.into_iter().filter_map(|(name, n)| {
            let item = crate::items::by_name(land.blocks(), &name)?;
            Some(Stack::new(item, n.min(crate::items::most(item))))
        }).filter(|s| !s.empty()).collect();
        self.stores.entry(p).or_insert_with(|| Store::new(false, 27)).scatter(things, &mut self.random);
    }

    /// What a mob leaves, by the game's own tables where they are there.
    pub(super) fn remains(&mut self, m: &Mob) -> Vec<(String, u8)> {
        let (fire, player) = (m.fire > 0, m.by_player);
        if let Some(p) = crate::pack::pack() {
            let color = COLORS[m.color as usize % 16];
            let is = |k: &str| match k {
                "fire" => Some(if fire { "true" } else { "false" }),
                "player" => Some(if player { "true" } else { "false" }),
                "sheared" => Some(if m.is(flag::SHORN) { "true" } else { "false" }),
                "color" => Some(color),
                _ => None,
            };
            return crate::loot::roll(&p.spoils[m.species as usize], &crate::loot::Case { shears: false, is: &is }, &mut self.random);
        }
        let name = match m.species {
            Species::Chicken if self.random.int(2) == 0 => "wheat_seeds",
            Species::Pig | Species::Cow | Species::Chicken | Species::Sheep => "cooked_beef",
            Species::Zombie if self.random.int(4) == 0 => "carrot",
            _ => return Vec::new(),
        };
        vec![(name.into(), 1 + self.random.int(2) as u8)]
    }
}

/// What a door, a gate or a trapdoor of its stuff sounds like (`BlockSetType`, `WoodType`).
fn creak(block: &str, kind: Kind, open: bool) -> &'static str {
    let stuff = ["iron", "copper", "bamboo", "cherry", "crimson", "warped"].iter().position(|s| block.contains(s)).map_or(0, |i| [1, 2, 3, 4, 5, 5][i]);
    let all: [[&str; 2]; 6] = match kind {
        Kind::Door => [
            ["block.wooden_door.close", "block.wooden_door.open"],
            ["block.iron_door.close", "block.iron_door.open"],
            ["block.copper_door.close", "block.copper_door.open"],
            ["block.bamboo_wood_door.close", "block.bamboo_wood_door.open"],
            ["block.cherry_wood_door.close", "block.cherry_wood_door.open"],
            ["block.nether_wood_door.close", "block.nether_wood_door.open"],
        ],
        Kind::Gate => [
            ["block.fence_gate.close", "block.fence_gate.open"],
            ["block.fence_gate.close", "block.fence_gate.open"],
            ["block.fence_gate.close", "block.fence_gate.open"],
            ["block.bamboo_wood_fence_gate.close", "block.bamboo_wood_fence_gate.open"],
            ["block.cherry_wood_fence_gate.close", "block.cherry_wood_fence_gate.open"],
            ["block.nether_wood_fence_gate.close", "block.nether_wood_fence_gate.open"],
        ],
        _ => [
            ["block.wooden_trapdoor.close", "block.wooden_trapdoor.open"],
            ["block.iron_trapdoor.close", "block.iron_trapdoor.open"],
            ["block.copper_trapdoor.close", "block.copper_trapdoor.open"],
            ["block.bamboo_wood_trapdoor.close", "block.bamboo_wood_trapdoor.open"],
            ["block.cherry_wood_trapdoor.close", "block.cherry_wood_trapdoor.open"],
            ["block.nether_wood_trapdoor.close", "block.nether_wood_trapdoor.open"],
        ],
    };
    all[stuff][open as usize]
}
/// Putting on armor (`ArmorMaterials`).
fn dress(item: &str) -> &'static str {
    match item.split('_').next().unwrap_or("") {
        "leather" => "item.armor.equip_leather",
        "chainmail" => "item.armor.equip_chain",
        "iron" => "item.armor.equip_iron",
        "golden" => "item.armor.equip_gold",
        "diamond" => "item.armor.equip_diamond",
        "netherite" => "item.armor.equip_netherite",
        "turtle" => "item.armor.equip_turtle",
        "copper" => "item.armor.equip_copper",
        _ => "item.armor.equip_generic",
    }
}
