//! What the player's hands do: blows, digging, putting blocks down, and what each thing does when it is used.
use super::*;
use crate::blocks::{Tool, point};
use crate::effects as fx;
use crate::enchant;
use crate::mobs::{Class, Who, flag};
use crate::looks::COLORS;
use crate::spear::Spear;
use crate::window;

impl Sim {
    pub(super) fn hands(&mut self, land: &mut dyn Land, act: &Act) {
        let held = self.inventory.hand();
        let thing = held.thing();
        self.rested = self.rested.saturating_add(1);
        if (self.inventory.held, held.item) != self.was_held {
            self.was_held = (self.inventory.held, held.item);
            self.rested = 0;
            if !self.with_other {
                (self.eating, self.drawing) = (0, 0);
            }
        }
        let spear = Spear::of(held.name());
        self.missed = if act.attack { (self.missed - 1).max(0) } else { 0 };
        if let Some(s) = spear.filter(|_| act.attack_now && self.ready() >= 1.0) {
            self.jab(land, held, s);
        } else if act.attack_now && spear.is_none() {
            self.beat();
        }
        // Whoever holds a spear neither digs nor strikes with it.
        if !act.attack || spear.is_some() || self.missed > 0 {
            self.mining = None;
        } else if let Some(id) = self.target {
            if act.attack_now {
                self.blow(land, id, thing);
            }
        } else if let Some(a) = self.aimed {
            self.mining = None;
            if act.attack_now {
                self.knock_off(land, a, thing);
            }
        } else if let Some(h) = self.hit {
            self.dig(land, h, thing);
        } else {
            self.mining = None;
            if act.attack_now {
                (self.rested, self.missed) = (0, if self.survival { 10 } else { 0 });
            }
        }
        if !act.use_ {
            self.let_go(land);
            return;
        }
        if act.use_now {
            self.taken = false;
        }
        if self.taken || self.go_on(land) {
            return;
        }
        if act.use_now && self.reach_out(land, thing) {
            (self.taken, self.wait) = (true, 4);
            self.beat();
            return;
        }
        if act.use_now || self.wait == 0 {
            self.wait = 4;
            // The one hand, and where that has no use the other.
            for other in [false, true] {
                self.inventory.other = other;
                let done = self.use_held(land, act.use_now);
                self.inventory.other = false;
                if done {
                    break;
                }
            }
        }
    }

    /// How near the next full blow is, 0..=1.
    pub fn ready(&self) -> f32 {
        let pause = self.inventory.hand().thing().map_or(5.0, |t| t.item().pause);
        if pause <= 5.0 { 1.0 } else { ((self.rested as f32 + 0.5) / pause).min(1.0) }
    }
    /// Uses up what is held, and puts `left` in its place where it leaves something.
    pub(super) fn swap(&mut self, left: &str) {
        if !self.survival {
            return;
        }
        self.inventory.spend();
        if let Some(t) = Thing::named(left) {
            let s = Stack::new(t.id(), 1);
            if self.inventory.hand().empty() {
                *self.inventory.hand_mut() = s;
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
    pub(super) fn wear(&mut self, by: u16) {
        if !self.survival {
            return;
        }
        let by = enchant::worn(&self.inventory.hand(), by, &mut self.random);
        if by > 0 && self.inventory.wear(by) {
            let (at, pitch) = (self.eye(), 0.8 + self.random.float() * 0.4);
            self.say("entity.item.break", at, 0.8, pitch);
        }
    }

    /// `Player.attack`, with its pause between two full blows.
    fn blow(&mut self, land: &mut dyn Land, id: u32, thing: Option<Thing>) {
        let held = self.inventory.hand();
        let (damage, pause) = thing.map_or((1.0, 5.0), |t| (t.item().damage, t.item().pause));
        // `Attributes.ATTACK_SPEED`: haste and tired arms change it.
        let pause = pause / (1.0 + 0.1 * self.ills.level(fx::HASTE) as f32 - 0.1 * self.ills.level(fx::FATIGUE) as f32).max(0.1);
        let full = ((self.rested as f32 + 0.5) / pause).clamp(0.0, 1.0);
        self.rested = 0;
        let p = &self.player;
        let (from, yaw, fell) = (p.pos, p.yaw, p.fall);
        let eye = self.eye();
        let mut base = ((damage + self.ills.might()) * (0.2 + full * full * 0.8)).max(0.0);
        let hard = full > 0.9 && fell > 0.0 && !p.on_ground && !p.wet && !p.climbing && !self.sprinting && !self.ills.has(fx::BLINDNESS);
        // `MaceItem.getAttackDamageBonus`.
        let smash = held.name() == "mace" && fell > 1.5 && !p.gliding;
        if smash {
            base += if fell <= 3.0 { 4.0 * fell } else if fell <= 8.0 { 12.0 + 2.0 * (fell - 3.0) } else { 22.0 + fell - 8.0 };
        }
        if hard {
            base *= 1.5;
        }
        let push = self.sprinting && full > 0.9;
        let l = |n| enchant::of(&held, n);
        let far = l("knockback") as f32 + push as u8 as f32;
        let (burns, breach, sweep) = (l("fire_aspect") as i32 * 80, l("breach"), l("sweeping_edge") as f32);
        let mut events = Vec::new();
        let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) else { return };
        let damage = base + enchant::bonus(&held, Some(m.species), if smash { fell } else { 0.0 }) * full;
        if m.is_ball() {
            let sight = math::forward(self.player.yaw, self.player.pitch);
            m.kick(land.world(), damage, eye, from, sight, &mut events);
            self.tire(0.1);
            self.carry_out(land, events);
            return;
        }
        let before = m.health;
        m.pierced = 0.15 * breach as f32;
        let was = m.fire;
        if burns > 0 {
            m.fire = m.fire.max(1);
        }
        m.looting = l("looting");
        let struck = m.damage(damage, Some(from), Some(Who::Player), &mut events);
        m.pierced = 0.0;
        let lost = before - m.health.max(0.0);
        if struck && far > 0.0 {
            m.knock(far * 0.5, yaw.sin() as f64, -yaw.cos() as f64);
        }
        m.fire = if struck { was.max(burns) } else { was };
        if struck && l("bane_of_arthropods") > 0 && enchant::many_legged(m.species) {
            let ticks = 20 + self.random.int(10 * l("bane_of_arthropods") as i32);
            m.affect(fx::Effect::new(fx::SLOWNESS, ticks, 3), 1.0, &mut events);
        }
        // `Guardian.hurtServer`: its thorns, while it stays where it is.
        if struck && matches!(m.species, Species::Guardian | Species::ElderGuardian) && !m.is(flag::DANCE) {
            events.push(Event::Hurt { who: Who::Player, damage: 2.0, from: m.at, by: id, ill: None, push: 0.0 });
        }
        let murdered = struck && m.species == Species::Villager && !m.alive();
        let (at, size) = (m.at, [m.width(), m.height()]);
        // `Player.isSweepAttack`: a sword goes on to what stands beside.
        let sweeps = full > 0.9 && !hard && !push && self.player.on_ground && !self.sprinting && thing.is_some_and(|t| t.item().tool == Tool::Sword);
        let blow = if !struck {
            "entity.player.attack.nodamage"
        } else if sweeps {
            ""
        } else if hard {
            "entity.player.attack.crit"
        } else if full > 0.9 {
            "entity.player.attack.strong"
        } else {
            "entity.player.attack.weak"
        };
        if !blow.is_empty() {
            self.say(blow, from, 1.0, 1.0);
        }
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
                let ratio = if sweep > 0.0 { sweep / (sweep + 1.0) } else { 0.0 };
                self.sweep_round(id, at, size, yaw, 1.0 + ratio * base, burns, &mut events);
            }
            if smash {
                self.smash(id, at, fell);
            }
            if let Some(t) = thing.filter(|t| t.item().hits > 0) {
                self.wear(t.item().hits);
            }
        }
        self.carry_out(land, events);
        let burst = enchant::of(&held, "wind_burst");
        if struck && smash && burst > 0 {
            let me = self.player.pos;
            self.gust(land, me, 3.5, [1.2, 1.75, 2.2][(burst as usize - 1).min(2)], None);
        }
    }
    /// All that a spear meets: those between its shortest and its longest reach, where no block is before them
    /// (`ProjectileUtil.getHitEntitiesAlong` with the spears' own `attack_range`).
    pub(super) fn speared(&self, land: &dyn Land) -> Vec<usize> {
        let d = math::forward(self.player.yaw, self.player.pitch).map(f64::from);
        let eye = self.eye();
        let moves = (0..3).map(|i| (self.player.pos[i] - self.player.last[i]) * d[i]).sum::<f64>().max(0.0);
        let reach = if self.survival { 4.5 } else { 6.5 } + moves;
        let reach = crate::blocks::aim(land.world(), eye, d, reach).map_or(reach, |h| distance2(h.point, eye).sqrt());
        if reach < 2.0 {
            return Vec::new();
        }
        let from: [f64; 3] = std::array::from_fn(|i| eye[i] + d[i] * 2.0);
        let meets = |m: &Mob| m.alive() && Some(m.id) != self.mount && crate::blocks::enter(from, d, m.bounds(0.125)).is_some_and(|(far, _)| far <= reach - 2.0);
        (0..self.mobs.len()).filter(|i| meets(&self.mobs[*i])).collect()
    }
    /// `Player.stabAttack`; `unseats` those that ride. Whether it did anything.
    pub(super) fn stab(&mut self, i: usize, held: &Stack, hard: f32, hurts: bool, throws: bool, unseats: bool, events: &mut Vec<Event>) -> bool {
        let l = |n| enchant::of(held, n);
        let yaw = self.player.yaw;
        let m = &mut self.mobs[i];
        let before = m.health;
        m.looting = l("looting");
        let struck = hurts && m.damage(hard, None, Some(Who::Player), events);
        if throws {
            m.knock(0.4, yaw.sin() as f64, -yaw.cos() as f64);
            if l("knockback") > 0 {
                m.knock(l("knockback") as f32 * 0.5, yaw.sin() as f64, -yaw.cos() as f64);
            }
        }
        let falls = unseats && m.mount.take().is_some();
        if struck {
            m.fire = m.fire.max(l("fire_aspect") as i32 * 80);
        }
        let (id, lost, at) = (m.id, before - m.health.max(0.0), [m.at[0], m.at[1] + m.height() as f64 * 0.5, m.at[2]]);
        if !struck && !throws && !falls {
            return false;
        }
        self.quarry = Some((id, self.ticks));
        self.tire(0.1);
        self.wear(1);
        if lost > 2.0 {
            self.cloud(Bit::Damage, at, [0.1, 0.0, 0.1], 0.2, (lost * 0.5) as i32);
        }
        true
    }
    /// `PiercingWeapon.attack`: the thrust of a spear goes through all that stand in its line.
    fn jab(&mut self, land: &mut dyn Land, held: Stack, spear: &Spear) {
        let base = held.info().map_or(1.0, |i| i.damage) + self.ills.might();
        let mut events = Vec::new();
        let mut met = false;
        for i in self.speared(land) {
            let hard = (base + enchant::bonus(&held, Some(self.mobs[i].species), 0.0)).max(0.0);
            met |= self.stab(i, &held, hard, true, true, false, &mut events);
        }
        self.rested = 0;
        let at = self.eye();
        // The enchantment lunge: ahead, over the ground, for hunger and wear.
        let lunge = enchant::of(&held, "lunge");
        let p = &self.player;
        if lunge > 0 && self.mount.is_none() && self.craft.is_none() && !p.gliding && !p.wet && (!self.survival || self.needs.food >= 7) {
            let (d, power) = (math::forward(p.yaw, p.pitch), 0.458 * lunge as f32);
            self.player.velocity[0] += d[0] * power;
            self.player.velocity[2] += d[2] * power;
            self.wear(1);
            self.tire(4.0 * lunge as f32);
            self.say(["item.spear.lunge_1", "item.spear.lunge_2", "item.spear.lunge_3"][(lunge as usize - 1).min(2)], at, 1.0, 1.0);
        }
        let wood = held.name() == "wooden_spear";
        if met {
            self.say(if wood { "item.spear_wood.hit" } else { "item.spear.hit" }, at, 1.0, 1.0);
        }
        self.say(if wood { "item.spear_wood.attack" } else { "item.spear.attack" }, at, 1.0, 1.0);
        let whole = self.hurried(spear.jab);
        self.swing.begin(true, whole);
        self.carry_out(land, events);
    }
    /// `LivingEntity.getModifiedSwingDuration`: haste and tired arms.
    fn hurried(&self, ticks: i32) -> i32 {
        match (self.ills.level(fx::HASTE) as i32, self.ills.level(fx::FATIGUE) as i32) {
            (0, n) => ticks + n * 2,
            (n, _) => ticks - n,
        }
    }
    /// A swing of the arm, as for most that it does.
    pub(super) fn beat(&mut self) {
        let whole = self.hurried(6);
        self.swing.begin(false, whole);
    }
    /// `MaceItem.hurtEnemy`: the fall ends in the blow, and throws back all that stand around.
    fn smash(&mut self, id: u32, at: [f64; 3], fell: f32) {
        (self.player.fall, self.player.velocity[1]) = (0.0, 0.01);
        self.leapt = Some(self.player.pos[1]);
        self.say(if fell > 5.0 { "item.mace.smash_ground_heavy" } else { "item.mace.smash_ground" }, at, 1.0, 1.0);
        for m in self.mobs.iter_mut().filter(|m| m.id != id && m.alive() && distance2(m.at, at) < 12.25 && !(m.is(flag::TAME))) {
            let d = [m.at[0] - at[0], m.at[2] - at[2]];
            let l = d[0].hypot(d[1]).max(1e-3);
            let k = (3.5 - l) * 0.7 * if fell > 5.0 { 2.0 } else { 1.0 } * (1.0 - m.kind().firm as f64);
            if k > 0.0 {
                m.velocity = [m.velocity[0] + (d[0] / l * k) as f32, 0.7, m.velocity[2] + (d[1] / l * k) as f32];
            }
        }
        self.cloud(Bit::Poof, [at[0], at[1] + 0.1, at[2]], [1.2, 0.1, 1.2], 0.1, 20);
    }

    /// `Player.doSweepAttack`: those within a block of the one that was struck are struck lightly too.
    #[expect(clippy::too_many_arguments, reason = "one caller")]
    fn sweep_round(&mut self, id: u32, at: [f64; 3], size: [f32; 2], yaw: f32, damage: f32, burns: i32, events: &mut Vec<Event>) {
        let me = self.player.pos;
        for m in self.mobs.iter_mut().filter(|m| m.id != id && m.alive() && !m.is_ball()) {
            let near = (size[0] + m.width()) as f64 / 2.0 + 1.0;
            let beside = (m.at[0] - at[0]).abs() < near && (m.at[2] - at[2]).abs() < near && m.at[1] < at[1] + size[1] as f64 + 0.25 && m.at[1] + m.height() as f64 > at[1] - 0.25;
            if beside && distance2(m.at, me) < 9.0 && !(m.is(flag::TAME) && matches!(m.species, Species::Wolf | Species::Cat)) {
                m.knock(0.4, yaw.sin() as f64, -yaw.cos() as f64);
                m.damage(damage, Some(me), Some(Who::Player), events);
                m.fire = m.fire.max(burns);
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
                self.beat();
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
        let part = {
            let held = self.inventory.hand();
            let l = |n| enchant::of(&held, n) as f32;
            let keen = l("efficiency");
            let dives = enchant::of(&self.inventory.armor[0], "aqua_affinity") > 0;
            items::mining(info, thing, self.player.on_ground, self.player.under && !dives, if keen > 0.0 { keen * keen + 1.0 } else { 0.0 }) * self.ills.diligence()
        };
        if self.ruled() && self.mining.is_none_or(|m| m.at != h.at) {
            self.act(land, |r, l, t| r.blocks.attack_block(l, t, crate::rules::at(h.at)));
        }
        let progress = self.mining.filter(|m| m.at == h.at).map_or(0.0, |m| m.progress) + part;
        self.mining = Some(Mining { at: h.at, progress });
        self.beat();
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

    /// A blow on a boat, a cart, a frame, a stand or a knot.
    fn knock_off(&mut self, land: &mut dyn Land, a: Aim, thing: Option<Thing>) {
        self.rested = 0;
        match a {
            Aim::Craft(id) => {
                let damage = thing.map_or(1.0, |t| t.item().damage) + self.ills.might();
                self.hit_craft(land, id, damage.max(0.0));
            }
            Aim::Fixture(id) => self.hit_fixture(land, id),
            // `LeashFenceKnotEntity.hurtServer`: all that is tied there is free.
            Aim::Knot(p) => {
                let at = middle(p);
                let mut n = 0;
                for m in self.mobs.iter_mut().filter(|m| m.tie == Some(Tie::Post(p))) {
                    (m.tie, n) = (None, n + 1);
                }
                for c in self.crafts.iter_mut().filter(|c| c.leash == Some(Tie::Post(p))) {
                    (c.leash, n) = (None, n + 1);
                }
                (0..n).for_each(|_| self.drop_lead(at));
                self.say("item.lead.untied", at, 1.0, 1.0);
            }
        }
    }

    /// The first press: a mob or a block that answers to being used. Returns whether one did.
    fn reach_out(&mut self, land: &mut dyn Land, thing: Option<Thing>) -> bool {
        if let Some(id) = self.target {
            return self.use_on(id, thing, land);
        }
        match self.aimed {
            Some(Aim::Craft(id)) => return self.use_craft(land, id),
            Some(Aim::Fixture(id)) => return self.use_fixture(land, id),
            Some(Aim::Knot(p)) => return self.use_knot(p),
            None => {}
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
        let block = land.blocks().get(id).block;
        let held = self.inventory.hand();
        if let Some(done) = self.furnish(land, h, held, id, block) {
            return done;
        }
        // `FenceBlock.useWithoutItem`.
        if self.leads_any() && block.ends_with("_fence") && self.tie(land, p, block) {
            return true;
        }
        if matches!(block, "beehive" | "bee_nest") {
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
                    self.pop(Stack::new(t.id(), n as u8), p);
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
        self.notice = Some(std::borrow::Cow::Borrowed(if !(12542..23460).contains(&self.time) && self.weather.thunder < 0.9 {
            if fresh { "Respawn point set. You can sleep only at night" } else { "You can sleep only at night" }
        } else if self.mobs.iter().any(near) {
            "You may not rest now; there are monsters nearby"
        } else {
            (self.time, self.slept) = (0, 20);
            self.weather.clear();
            (self.awake, self.days) = (0, self.days + 1);
            self.morning_gift();
            "Good morning"
        }));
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
    fn ladle(&mut self, land: &mut dyn Land, name: &str, h: Hit) -> bool {
        use horizon_world::fluid::FluidKind;
        use horizon_world::level::BucketContent;
        let (at, creative, sneaking) = (crate::rules::at(h.at), !self.survival, self.sneaking);
        if name == "bucket" {
            let Some(id) = land.block(h.at[0], h.at[1], h.at[2]) else { return false };
            let i = land.blocks().get(id);
            let sound = if i.lava { "item.bucket.fill_lava" } else if i.block == "powder_snow" { "item.bucket.fill_powder_snow" } else { "item.bucket.fill" };
            if let Some(Some(full)) = self.act(land, |r, l, t| r.blocks.bucket_pickup(l, t, at, creative)) {
                self.say(sound, middle(h.at), 1.0, 1.0);
                self.beat();
                self.swap(full.trim_start_matches("minecraft:"));
                return true;
            }
            return false;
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
        let Some(Some(p)) = went else { return false };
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
        self.beat();
        self.swap("bucket");
        true
    }
    /// Fills a bucket, or empties it.
    pub(super) fn bucket(&mut self, land: &mut dyn Land, name: &str) -> bool {
        let dir = math::forward(self.player.yaw, self.player.pitch).map(f64::from);
        let Some(h) = point(land.world(), self.eye(), dir, if self.survival { REACH } else { REACH + 0.5 }, name == "bucket") else { return false };
        if self.ruled() {
            return self.ladle(land, name, h);
        }
        if name == "bucket" {
            let Some(i) = land.info(h.at[0], h.at[1], h.at[2]).filter(|i| i.fluid && !i.wet) else { return false };
            let i_lava = i.lava;
            let full = if i_lava { "lava_bucket" } else { "water_bucket" };
            self.change(land, h.at, 0);
            self.say(if i_lava { "item.bucket.fill_lava" } else { "item.bucket.fill" }, middle(h.at), 1.0, 1.0);
            self.beat();
            self.swap(full);
            return true;
        }
        let source = if name == "water_bucket" { land.blocks().water[8] } else { land.blocks().lava[8] };
        let here = land.info(h.at[0], h.at[1], h.at[2]).is_some_and(|i| i.gives_way);
        let p = if here { h.at } else { place::beside(h.at, h.face) };
        let free = land.info(p[0], p[1], p[2]).is_some_and(|i| i.boxes.is_empty() && (!i.fluid || i.amount < 8 || i.falling || i.lava == (name == "water_bucket")));
        if source != 0 && free {
            self.pour(land, p, source);
            self.say(if name == "water_bucket" { "item.bucket.empty" } else { "item.bucket.empty_lava" }, middle(p), 1.0, 1.0);
            self.beat();
            self.swap("bucket");
        }
        source != 0 && free
    }

    /// Puts a block down where the pointer is, unless somebody stands there.
    pub(super) fn put(&mut self, land: &mut dyn Land, item: u16, h: Hit) -> bool {
        if self.ruled() {
            let name = items::name(land.blocks(), item);
            let held = self.acting();
            if let Some(p) = self.lay(land, &name, &h) {
                if matches!(name.as_str(), "beehive" | "bee_nest") {
                    self.hives.insert(p, super::wild::Hive { bees: 0, honey: 0, wait: 0 });
                }
                self.beat();
                self.settle_in(land, p, &name, &held);
                self.swap("");
                return true;
            }
            return false;
        }
        let Some(made) = place::place(land.world(), item, &h, self.player.yaw, self.sneaking) else { return false };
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
                return false;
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
        self.beat();
        self.swap("");
        true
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
        if self.use_lead(id, name) {
            return true;
        }
        if let Some(done) = self.use_mount(land, id, name) {
            return done;
        }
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
                *self.inventory.hand_mut() = new;
            }
            return true;
        }
        // `Shearable` or not: shears cut a lead first of all.
        if name == "shears" && self.sneaking && m.tie.is_some() {
            m.tie = None;
            self.say("item.lead.untied", at, 1.0, 1.0);
            self.drop_lead(at);
            self.wear(1);
            return true;
        }
        match (name, s) {
            // `NameTagItem`.
            ("name_tag", _) if !held.more.get().name.is_empty() => {
                m.name = held.more.get().name.clone();
                m.set(flag::KEEP, true);
                self.swap("");
            }
            // `AgeableMob`: a golden dandelion keeps a young one young, and another lets it grow again.
            ("golden_dandelion", _) if m.baby() && !matches!(s, S::Villager | S::WanderingTrader) && !m.hostile() => {
                let on = !m.is(flag::LOCKED);
                m.set(flag::LOCKED, on);
                m.growth = -24000;
                m.set(flag::KEEP, true);
                self.dust(if on { Bit::PauseGrowth } else { Bit::ResetGrowth }, above, 0.4, 7);
                self.say(if on { "item.golden_dandelion.use" } else { "item.golden_dandelion.unuse" }, at, 1.0, 1.0);
                self.swap("");
            }
            // `SpawnEggItem.spawnOffspringFromSpawnEgg`.
            (n, _) if n.strip_suffix("_spawn_egg") == Some(s.name()) => {
                self.appear(land.world(), s, at, true, None);
                self.swap("");
            }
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
            ("amethyst_shard", S::Allay) if m.is(flag::DANCE) && m.count[2] == 0 => {
                // `Allay.duplicateAllay`.
                m.count[2] = 6000;
                let from = m.at;
                self.say("block.amethyst_block.chime", at, 2.0, 1.0);
                self.swap("");
                let id = self.birth(S::Allay, from, false);
                if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                    m.count[2] = 6000;
                    m.set(flag::KEEP, true);
                }
                for _ in 0..3 {
                    self.puff(Bit::Heart, [at[0], at[1] + 0.3, at[2]], [0.0; 3]);
                }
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
            ("golden_apple", S::ZombieVillager) if m.count[2] == 0 && m.ills.has(fx::WEAKNESS) => {
                m.count[2] = 3600 + m.random.int(2401);
                m.set(flag::KEEP, true);
                m.ills.remove(fx::WEAKNESS);
                m.ills.add(fx::Effect::new(fx::STRENGTH, m.count[2], 0));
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
        let kind = self.window.as_ref().map(|w| w.kind);
        if let Some(window::Kind::Chest(p, _) | window::Kind::Furnace(p, _) | window::Kind::Shelf(p, _) | window::Kind::Brew(p) | window::Kind::Bench(p, _)) = kind {
            let block = land.info(p[0], p[1], p[2]).map_or("", |i| i.block);
            let there = if let Some(window::Kind::Bench(..)) = kind { !matches!(block, "" | "air") } else { self.stores.contains_key(&if block == "ender_chest" { super::ENDER } else { p }) };
            // What a cart or a boat holds is where that is.
            let at = if p[1] == super::craft::HOLD { self.crafts.iter().find(|c| c.key() == p).map(|c| c.at) } else { Some(middle(p)) };
            if !there || at.is_none_or(|at| distance2(at, self.eye()) > 64.0) {
                self.shut();
            }
        }
        if self.window.is_none() {
            // An empty chest needs no remembering.
            self.stores.retain(|_, s| s.burn > 0 || s.items.iter().any(|s| !s.empty()));
        }
    }

    /// Fills a chest of the game's own buildings when somebody first gets at it.
    pub(super) fn unlock(&mut self, land: &mut dyn Land, p: [i32; 3]) {
        let Some(table) = land.unlock(p) else { return };
        let things = self.treasure(land, &table, p);
        self.stores.entry(p).or_insert_with(|| Store::new(false, 27)).scatter(things, &mut self.random);
    }

    /// What one of the game's tables gives at a place.
    pub(super) fn treasure(&mut self, land: &dyn Land, table: &str, p: [i32; 3]) -> Vec<Stack> {
        let biome = crate::format::biome_name(land.biome(p)).unwrap_or("");
        let is = |k: &str| if k == "biome" { Some(biome) } else { None };
        let found = crate::loot::from(table, &crate::loot::Case { is: &is, ..Default::default() }, &mut self.random);
        let mut out = Vec::new();
        for f in found {
            let Some(mut s) = f.stack(land.blocks()) else { continue };
            if let Some(c) = &f.chart {
                let id = self.chart_to(c, p);
                s = s.with(|e| e.map = id + 1);
            }
            // More than go on one place are divided.
            let mut left = f.count;
            while left > 0 {
                let n = left.min(items::most(s.item));
                out.push(Stack { count: n, ..s });
                left -= n;
            }
        }
        out
    }
    /// What a mob leaves, by the game's own tables where they are there.
    pub(super) fn remains(&mut self, m: &Mob) -> Vec<crate::loot::Found> {
        if let Some(p) = crate::pack::pack() {
            let word = |b: bool| if b { "true" } else { "false" };
            let by = match m.struck {
                Some(Who::Mob(id)) => self.mobs.iter().find(|o| o.id == id),
                _ => None,
            };
            let mount = m.mount.and_then(|id| self.mobs.iter().find(|o| o.id == id)).map_or("", |o| o.species.name());
            let bones = |s: Species| matches!(s.name(), "skeleton" | "stray" | "wither_skeleton" | "bogged" | "parched");
            let look = match m.species {
                Species::Mooshroom => ["red", "brown"][m.look as usize % 2],
                Species::Chicken => ["temperate", "warm", "cold"][m.look as usize % 3],
                _ => "",
            };
            let is = |k: &str| Some(match k {
                // Fire aspect on what killed it counts too.
                "fire" => word(m.fire > 0),
                "burns" => word(m.by_player && enchant::of(&self.inventory.hand(), "fire_aspect") > 0),
                "player" => word(m.by_player),
                "sheared" => word(m.is(flag::SHORN)),
                "color" => COLORS[m.color as usize % 16],
                "size" => if m.size == 1 { "1" } else { "more" },
                "baby" => word(m.baby()),
                "captain" => word(m.species == Species::Pillager && m.color == 1),
                "rides" => mount,
                "look" => look,
                "by" => by.map_or("", |o| if bones(o.species) { "#skeletons" } else { o.species.name() }),
                "bylook" => by.map_or("", |o| ["temperate", "warm", "cold"][o.look as usize % 3]),
                _ => "",
            });
            let looting = if m.by_player { m.looting } else { 0 };
            return crate::loot::roll(&p.spoils[m.species as usize], &crate::loot::Case { is: &is, looting, ..Default::default() }, &mut self.random);
        }
        let name = match m.species {
            Species::Chicken if self.random.int(2) == 0 => "wheat_seeds",
            Species::Pig | Species::Cow | Species::Chicken | Species::Sheep => "cooked_beef",
            Species::Zombie if self.random.int(4) == 0 => "carrot",
            _ => return Vec::new(),
        };
        vec![crate::loot::Found { name: name.into(), count: 1 + self.random.int(2) as u8, ..Default::default() }]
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
