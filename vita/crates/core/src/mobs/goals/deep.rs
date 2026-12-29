//! The warden, the breeze, nautiluses and the allay, after their `Brain`s.
use super::own::middle;
use super::*;

// The warden.

/// What a warden does. `Mob::home` is where it was last disturbed, for as long as `anger` says, `count[1]` how angry
/// it is at the player, `count[4]` at `angry_at`, another mob, `count[2]` how long until it goes back into the ground,
/// `count[7]` how long until it sniffs again.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Deed {
    #[default]
    Idle,
    Dig,
    Roar,
    Fight,
    Boom,
    Seek,
    Sniff,
}
#[derive(Clone, Debug, Default)]
pub(super) struct Lurk {
    deed: Deed,
    time: i32,
    /// Whom it roars at.
    at: Option<Who>,
    /// Until it can strike, and shout, again.
    strike: i32,
    boom: i32,
    rest: i32,
}
/// How angry it is at somebody.
fn anger(m: &Mob, who: Who) -> i32 {
    if who == Who::Player { m.count[1] } else if m.angry_at == Some(who) { m.count[4] } else { 0 }
}
/// `Warden.increaseAngerAt`.
pub(in crate::mobs) fn enrage(m: &mut Mob, who: Who, by: i32) {
    m.count[2] = 1200;
    match who {
        Who::Player => {
            m.count[1] = (m.count[1] + by).min(150);
            if m.count[1] >= 80 && matches!(m.foe, Some(Who::Mob(_))) {
                m.foe = None;
            }
        }
        _ if m.angry_at == Some(who) => m.count[4] = (m.count[4] + by).min(150),
        // It keeps one of them in mind, the one it is the angriest with.
        _ if m.count[4] <= by => (m.angry_at, m.count[4]) = (Some(who), by),
        _ => {}
    }
}
/// `WardenAi.setDisturbanceLocation`.
pub(in crate::mobs) fn disturb(m: &mut Mob, at: [i32; 3]) {
    if m.foe.is_none() && m.count[1] < 80 && m.count[4] < 80 {
        (m.home, m.anger, m.count[2]) = (Some(at), 100, 1200);
        m.count[7] = m.count[7].max(100);
        m.stop();
    }
}
/// `WardenEntitySensor`: the player if they are near, or else whoever is.
fn nearest(m: &Mob, cx: &Cx) -> Option<Foe> {
    let near = |at: [f64; 3]| (0..3).all(|i| (at[i] - m.at[i]).abs() < 24.0 + 1.5);
    let p = cx.player;
    if p.alive && p.hunted && near(p.at) {
        return cx.foe(Who::Player);
    }
    cx.nearest(m, 40.0, |o| o.species != Species::Warden && near(o.at)).map(|o| o.id).and_then(|id| cx.foe(Who::Mob(id)))
}
impl Lurk {
    fn turn(&mut self, m: &mut Mob, cx: &mut Cx, deed: Deed) {
        for i in [1, 2, 4, 5] {
            m.play(i, false);
        }
        (self.deed, self.time) = (deed, 0);
        m.stop();
        match deed {
            Deed::Dig => {
                m.play(2, true);
                m.say("entity.warden.dig", cx.events);
            }
            Deed::Roar => m.play(4, true),
            Deed::Boom => {
                m.play(1, true);
                m.say("entity.warden.sonic_charge", cx.events);
            }
            Deed::Sniff => {
                m.play(5, true);
                m.say("entity.warden.sniff", cx.events);
            }
            _ => {}
        }
    }
    /// `Warden.setAttackTarget`.
    fn attack(&mut self, m: &mut Mob, cx: &mut Cx, who: Who) {
        m.foe = Some(who);
        self.boom = 200;
        self.turn(m, cx, Deed::Fight);
    }
    fn near(m: &Mob, f: &Foe, flat: f64, high: f64) -> bool {
        (f.at[0] - m.at[0]).hypot(f.at[2] - m.at[2]) < flat && (f.at[1] - m.at[1]).abs() < high
    }
}
impl Goal for Lurk {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.count[3] <= 0
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.time += 1;
        self.strike = (self.strike - 1).max(0);
        self.boom = (self.boom - 1).max(0);
        // Struck from nearby it does not roar first.
        if m.foe.is_some() && !matches!(self.deed, Deed::Fight | Deed::Boom | Deed::Dig) {
            let who = m.foe.expect("just seen");
            self.attack(m, cx, who);
        }
        let angry = [Some(Who::Player), m.angry_at].into_iter().flatten().find(|w| anger(m, *w) >= 80 && cx.foe(*w).is_some());
        match self.deed {
            Deed::Dig => {
                if self.time >= 100 {
                    (m.health, m.dying) = (0.0, 100);
                }
                return;
            }
            Deed::Roar => {
                let f = self.at.and_then(|w| cx.foe(w));
                if let Some(f) = f {
                    m.look_at(f.eye, 30.0, 30.0);
                }
                if self.time == 25 {
                    m.say("entity.warden.roar", cx.events);
                }
                if self.time >= 84 {
                    match f {
                        Some(f) => self.attack(m, cx, f.who),
                        None => self.turn(m, cx, Deed::Idle),
                    }
                }
                return;
            }
            Deed::Fight | Deed::Boom => {
                let f = m.foe.and_then(|w| cx.foe(w)).filter(|f| anger(m, f.who) >= 80 && (f.who != Who::Player || cx.player.hunted));
                let Some(f) = f else {
                    m.foe = None;
                    self.turn(m, cx, Deed::Idle);
                    return;
                };
                m.count[2] = 1200;
                m.look_at(f.eye, 30.0, 30.0);
                if self.deed == Deed::Boom {
                    if self.time == 34 && Self::near(m, &f, 15.0, 20.0) {
                        m.say("entity.warden.sonic_boom", cx.events);
                        let from = [m.at[0], m.at[1] + 1.6, m.at[2]];
                        let l = distance2(from, f.eye).sqrt().max(1e-3);
                        for i in 1..(l as i32 + 7) {
                            let t = i as f64 / l;
                            cx.events.push(Event::Dust { dust: Bit::SonicBoom, at: std::array::from_fn(|k| from[k] + (f.eye[k] - from[k]) * t), spread: 0.0, count: 1 });
                        }
                        cx.events.push(Event::Boom { who: f.who, by: m.id, way: std::array::from_fn(|i| ((f.eye[i] - from[i]) / l) as f32) });
                    }
                    if self.time >= 60 {
                        self.turn(m, cx, Deed::Fight);
                        (self.boom, self.strike) = (40, 0);
                    }
                    return;
                }
                if in_reach(m, &f) {
                    m.stop();
                } else if m.idle_nav() || self.time % 10 == 0 {
                    m.go_to(cx, f.at, 0, 1.2);
                }
                if self.boom == 0 && Self::near(m, &f, 15.0, 20.0) {
                    self.turn(m, cx, Deed::Boom);
                } else if self.strike == 0 && in_reach(m, &f) {
                    self.strike = 18;
                    self.boom = 40;
                    m.swing_arm();
                    strike(m, &f, cx);
                }
                return;
            }
            _ => {}
        }
        // `SetRoarTarget`.
        if let Some(who) = angry {
            self.at = Some(who);
            self.turn(m, cx, Deed::Roar);
            enrage(m, who, 20);
            return;
        }
        if m.home.is_some() && self.deed != Deed::Seek && self.deed != Deed::Sniff {
            self.turn(m, cx, Deed::Seek);
        }
        match self.deed {
            Deed::Seek => {
                let Some(h) = m.home else {
                    self.turn(m, cx, Deed::Idle);
                    return;
                };
                m.look_at(middle(h), 30.0, 30.0);
                if distance2(m.at, middle(h)) < 6.0 {
                    m.home = None;
                    self.turn(m, cx, Deed::Idle);
                } else if m.idle_nav() {
                    m.go_to(cx, middle(h), 2, 0.7);
                }
            }
            Deed::Sniff => {
                if self.time >= 84 {
                    if let Some(f) = nearest(m, cx) {
                        if Self::near(m, &f, 6.0, 20.0) {
                            enrage(m, f.who, 35);
                            m.say(if anger(m, f.who) >= 40 { "entity.warden.listening_angry" } else { "entity.warden.listening" }, cx.events);
                        }
                        disturb(m, f.at.map(|v| v.floor() as i32));
                    }
                    self.turn(m, cx, Deed::Idle);
                }
            }
            _ => {
                // A minute in which it heard nothing, and it goes back down.
                if m.count[2] <= 0 && m.idle_nav() && (m.on_ground || m.wet) {
                    self.turn(m, cx, Deed::Dig);
                } else if m.count[7] <= 0 && nearest(m, cx).is_some() {
                    m.count[7] = 100 + m.random.int(101);
                    self.turn(m, cx, Deed::Sniff);
                } else if m.idle_nav() && self.time >= self.rest {
                    (self.time, self.rest) = (0, 0);
                    if m.random.int(3) == 0 {
                        self.rest = 30 + m.random.int(31);
                    } else if cx.paths > 0 && let Some(to) = somewhere(m, cx, 10, 7, None) {
                        m.go_to(cx, to, 0, 0.5);
                    }
                }
            }
        }
    }
}

// The breeze.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Blow {
    #[default]
    Stand,
    Shoot,
    Inhale,
    Leap,
    Slide,
}
/// `BreezeAi`'s fight: it leaps about its foe, slides, and shoots wind at it after each of them.
#[derive(Clone, Debug, Default)]
pub(super) struct Gale {
    act: Blow,
    time: i32,
    /// For how long it may shoot, until it may again, until it may leap again, and whether it leaps out of the water.
    shoots: i32,
    shot: i32,
    leapt: i32,
    from_water: bool,
    to: [i32; 3],
}
impl Gale {
    fn turn(&mut self, m: &mut Mob, act: Blow) {
        for (i, a) in [(1, Blow::Shoot), (2, Blow::Slide), (4, Blow::Inhale), (5, Blow::Leap)] {
            m.play(i, act == a);
        }
        m.play(3, self.act == Blow::Slide && act != Blow::Slide);
        m.set(flag::SOARS, act == Blow::Leap);
        (self.act, self.time) = (act, 0);
    }
    /// `BreezeUtil.randomPointBehindTarget`: behind its foe, four to eight blocks off.
    fn behind(m: &mut Mob, cx: &Cx, f: &Foe) -> [f64; 3] {
        let yaw = if f.who == Who::Player { cx.player.sight[2].atan2(cx.player.sight[0]) } else { (f.velocity[2]).atan2(f.velocity[0]) };
        let a = yaw + PI + m.random.gaussian() as f32 * PI / 4.0;
        let r = (4.0 + 4.0 * m.random.float()) as f64;
        [f.at[0] + a.cos() as f64 * r, f.at[1], f.at[2] + a.sin() as f64 * r]
    }
    /// `LongJump.snapToSurface`.
    fn surface(cx: &Cx, at: [f64; 3]) -> Option<[i32; 3]> {
        let [x, y, z] = at.map(|v| v.floor() as i32);
        let solid = |y: i32| cx.w.info(x, y, z).is_some_and(|i| !i.boxes.is_empty());
        (y - 10..=y).rev().chain(y + 1..=y + 10).find(|&y| solid(y) && !solid(y + 1)).map(|y| [x, y + 1, z])
    }
    fn may_leap(&mut self, m: &mut Mob, cx: &mut Cx, f: &Foe) -> bool {
        let p = m.at.map(|v| (v + 0.01).floor() as i32);
        if !m.on_ground && !m.wet || m.under || cx.block(p) == "honey_block" || distance2(m.at, f.at) <= 16.0 {
            return false;
        }
        if (1..=4).any(|i| cx.w.block(p[0], p[1] + i, p[2]) != Some(0) && cx.block([p[0], p[1] + i, p[2]]) != "water") {
            return false;
        }
        let to = Self::behind(m, cx, f);
        let Some(to) = Self::surface(cx, to) else { return false };
        if matches!(cx.block([to[0], to[1] - 1, to[2]]), "lava" | "fire" | "magma_block" | "cactus" | "campfire" | "wither_rose" | "sweet_berry_bush") {
            return false;
        }
        let sees = |up: f64| crate::blocks::clear(cx.w, [m.at[0], m.at[1] + 0.1, m.at[2]], [to[0] as f64 + 0.5, to[1] as f64 + 0.5 + up, to[2] as f64 + 0.5]);
        self.to = to;
        sees(0.0) || sees(4.0)
    }
}
impl Goal for Gale {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.foe.is_some()
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        self.turn(m, Blow::Stand);
        m.stop();
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return };
        self.time += 1;
        for t in [&mut self.shoots, &mut self.shot, &mut self.leapt] {
            *t = (*t - 1).max(0);
        }
        m.look_at(f.eye, 30.0, 40.0);
        match self.act {
            Blow::Shoot => {
                m.yaw = facing(m.at, f.at).0;
                if self.time == 15 {
                    throw(m, &f, 0.3, 0.0, 0.7, -3.0, Shot::Wind, 1.0, cx);
                    m.say("entity.breeze.shoot", cx.events);
                } else if self.time >= 20 {
                    (self.shoots, self.shot) = (0, 10);
                    self.turn(m, Blow::Stand);
                }
            }
            Blow::Inhale => {
                m.yaw = facing(m.at, middle(self.to)).0;
                if self.time >= 10 {
                    let mut angles = [40.0, 55.0, 60.0, 75.0, 80.0];
                    for i in (1..5).rev() {
                        angles.swap(i, m.random.int(i as i32 + 1) as usize);
                    }
                    let most = 0.058_333_334 * m.range;
                    let to = middle(self.to);
                    let Some(v) = angles.into_iter().find_map(|a| super::minds::arc(m, to, a, most)) else {
                        self.turn(m, Blow::Stand);
                        return;
                    };
                    self.from_water = m.wet;
                    m.say("entity.breeze.jump", cx.events);
                    (m.velocity, m.on_ground) = (v, false);
                    self.turn(m, Blow::Leap);
                }
            }
            Blow::Leap => {
                self.from_water &= m.wet;
                if self.time > 2 && (m.on_ground || m.wet && !self.from_water) || self.time > 200 {
                    m.say("entity.breeze.land", cx.events);
                    self.leapt = if m.age - m.struck_at < 40 { 2 } else { 10 };
                    self.shoots = 100;
                    self.turn(m, Blow::Stand);
                }
            }
            Blow::Slide => {
                if m.idle_nav() || self.time > 40 {
                    m.stop();
                    self.shoots = 60;
                    self.turn(m, Blow::Stand);
                }
            }
            Blow::Stand => {
                let far = distance2(m.at, f.at);
                if self.shoots > 0 && self.shot == 0 {
                    if far < 256.0 {
                        m.stop();
                        m.say("entity.breeze.inhale", cx.events);
                        self.turn(m, Blow::Shoot);
                        return;
                    }
                    self.shoots = 0;
                }
                if self.shoots > 0 {
                    return;
                }
                if self.leapt == 0 && self.may_leap(m, cx, &f) {
                    m.stop();
                    m.say("entity.breeze.charge", cx.events);
                    self.turn(m, Blow::Inhale);
                } else if m.wet {
                    // `ShootWhenStuck`.
                    self.shoots = 60;
                } else if m.on_ground && self.leapt == 0 && cx.paths > 0 {
                    let mut to = None;
                    let c = m.at.map(|v| v.floor() + 0.5);
                    if (f.at[0] - c[0]).hypot(f.at[2] - c[2]) < 4.0 && (f.at[1] - c[1]).abs() < 10.0 {
                        to = somewhere(m, cx, 5, 5, Some(f.at)).filter(|t| distance2(*t, f.at) > far && crate::blocks::clear(cx.w, m.at, *t));
                    }
                    let to = to.unwrap_or_else(|| {
                        if m.random.int(2) == 0 {
                            Self::behind(m, cx, &f)
                        } else {
                            let l = far.sqrt().max(1e-3);
                            let d = l - (8.0 - 4.0 * m.random.double());
                            std::array::from_fn(|i| m.at[i] + (f.at[i] - m.at[i]) / l * d)
                        }
                    });
                    if m.go_to(cx, to, 1, 0.6) {
                        m.say("entity.breeze.slide", cx.events);
                        self.turn(m, Blow::Slide);
                    }
                }
            }
        }
    }
}

// Nautiluses.

/// `NautilusAi.findNearestValidAttackTarget` and `ChargeAttack`: whoever struck it, and now and then a pufferfish.
/// `count[0]` is how long until it looks for one of those.
#[derive(Clone, Debug, Default)]
pub(super) struct Dash {
    who: Option<Who>,
    wait: i32,
    time: i32,
    from: [f64; 3],
    way: Vec3,
}
impl Goal for Dash {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.wait = (self.wait - 2).max(0);
        m.count[0] = (m.count[0] - 2).max(0);
        if m.love > 0 || !m.wet || m.baby() || m.is(flag::TAME) {
            return false;
        }
        // For twenty seconds it does not forget.
        let angry = m.struck.filter(|_| m.age - m.struck_at < 400).filter(|w| *w != Who::Player || cx.player.hunted);
        self.who = angry.filter(|w| cx.foe(*w).is_some_and(|f| f.wet)).or(m.foe);
        if self.who.is_none() && m.count[0] == 0 {
            m.count[0] = 2400 + m.random.int(1201);
            if m.random.float() >= 0.5 {
                let eye = m.eye();
                self.who = cx.nearest(m, 16.0, |o| o.species == Species::Pufferfish && o.wet && crate::blocks::clear(cx.w, eye, o.at)).map(|o| Who::Mob(o.id));
            }
        }
        let Some(f) = self.who.and_then(|w| cx.foe(w)) else { return false };
        self.wait == 0 && !m.is(flag::TEMPTED) && distance2(f.at, m.at) < 121.0 && m.sees(cx.w, &f)
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let Some(f) = self.who.and_then(|w| cx.foe(w)) else { return false };
        self.time > 0 && distance2(m.at, self.from) < 144.0 && distance2(f.at, m.at) < 121.0 && m.sees(cx.w, &f)
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(f) = self.who.and_then(|w| cx.foe(w)) else { return };
        (self.time, self.from) = (60, m.at);
        let l = distance2(f.at, m.at).sqrt().max(1e-3);
        let speed = if m.species == Species::ZombieNautilus { 0.5 } else { 0.6 };
        self.way = std::array::from_fn(|i| (f.at[i] - m.at[i]) as f32 / l as f32 * speed);
        m.stop();
        m.say(if m.species == Species::ZombieNautilus { "entity.zombie_nautilus.dash" } else { "entity.nautilus.dash" }, cx.events);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        (self.wait, self.who) = (80, None);
        m.struck = None;
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.time -= 1;
        let Some(f) = self.who.and_then(|w| cx.foe(w)) else { return };
        m.yaw = facing(m.at, f.at).0;
        (m.body_yaw, m.head_yaw) = (m.yaw, m.yaw);
        m.velocity = self.way;
        if touches(m, &f, 0.0) {
            let push = ((if m.species == Species::ZombieNautilus { 0.5 } else { 0.6 }) * m.pace).clamp(0.2, 2.0) * 2.0;
            cx.events.push(Event::Hurt { who: f.who, damage: m.might, from: m.at, by: m.id, ill: None, push });
            self.time = 0;
        }
    }
}

// The allay.

/// `AllayAi`: it gathers more of what it was given and brings it to the one it likes. `count[1]` is how many it has.
#[derive(Clone, Debug, Default)]
pub(super) struct Fetch {
    /// Until it picks something up again.
    wait: i32,
    asked: i32,
}
impl Goal for Fetch {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.wait = (self.wait - 2).max(0);
        let to = Self::giver(m, cx);
        m.carries != 0 && (self.seeks(m, cx).is_some() || m.count[1] > 0 && to.is_some()) || to.is_some_and(|to| distance2(m.at, to) > 256.0)
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.can_use(m, cx)
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.asked -= 1;
        if let Some(at) = self.seeks(m, cx) {
            if distance2(at, m.at) < 2.0 {
                cx.events.push(Event::Take { by: m.id, at });
                m.count[1] += 1;
            } else if self.asked <= 0 || m.idle_nav() {
                self.asked = 10;
                m.go_to(cx, [at[0], at[1] + 0.3, at[2]], 0, 1.75);
            }
            return;
        }
        let Some(eye) = Self::giver(m, cx) else { return };
        m.look_at(eye, 10.0, 40.0);
        if m.count[1] > 0 && distance2(m.eye(), eye) < 9.0 {
            m.count[1] -= 1;
            self.wait = 60;
            cx.events.push(Event::Spill { item: m.carries, at: [m.at[0], m.at[1] + 0.2, m.at[2]] });
            if m.age % 7 < 2 && m.random.float() < 0.9 {
                m.say("entity.allay.item_thrown", cx.events);
            }
        } else if self.asked <= 0 || m.idle_nav() {
            self.asked = 10;
            m.go_to(cx, eye, 3, 2.25);
        }
    }
}
impl Fetch {
    /// `AllayAi.getItemDepositPosition`: over the note block it heard within the last half minute, or else to the player.
    fn giver(m: &Mob, cx: &Cx) -> Option<[f64; 3]> {
        let note = m.home.filter(|h| m.count[3] > 0 && distance2(m.at, middle(*h)) < 1024.0 * 1024.0 && cx.block(*h) == "note_block");
        note.map(|h| [h[0] as f64 + 0.5, h[1] as f64 + 1.5, h[2] as f64 + 0.5]).or_else(|| (m.is(flag::TAME) && cx.player.alive && distance2(m.at, cx.player.at) < 4096.0).then_some(cx.player.eye))
    }
    /// `GoToWantedItem`: the nearest that is the same as what it holds.
    fn seeks(&self, m: &Mob, cx: &Cx) -> Option<[f64; 3]> {
        if self.wait > 0 || m.carries == 0 || m.count[1] >= 64 {
            return None;
        }
        cx.lying.iter().filter(|l| l.ware.item == m.carries).map(|l| (distance2(l.at, m.at), l.at)).filter(|l| l.0 < 1024.0).min_by(|a, b| a.0.total_cmp(&b.0)).map(|l| l.1)
    }
}
