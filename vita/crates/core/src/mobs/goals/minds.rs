//! Those that the game gives a `Brain`: goats, armadillos, camels, frogs, axolotls. What their activities do, as goals.
//! They are livelier than the others: as soon as one has arrived it thinks of something new.
use super::own::middle;
use super::*;

/// `SetEntityLookTargetSometimes` and `LookAtTargetSink`: every other second or so it looks at a player close to it.
#[derive(Clone, Debug, Default)]
pub(super) struct Glance {
    wait: i32,
    time: i32,
}
impl Goal for Glance {
    copy!();
    fn flags(&self) -> u8 {
        LOOK
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.wait -= 1;
        if self.wait > 0 {
            return false;
        }
        self.wait = reduced(30 + m.random.int(31));
        cx.player.alive && distance2(m.at, cx.player.at) <= 36.0 && cx.foe(Who::Player).is_some_and(|f| m.sees(cx.w, &f))
    }
    fn can_continue(&mut self, _: &mut Mob, cx: &mut Cx) -> bool {
        self.time > 0 && cx.player.alive
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        self.time = reduced(45 + m.random.int(46));
        m.set(flag::GAZES, true);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::GAZES, false);
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.time -= 1;
        m.look_at(cx.player.eye, 10.0, 40.0);
    }
}
/// `RandomLookAround`: every ten seconds a little to the side.
#[derive(Clone, Debug)]
pub(super) struct Peer {
    wait: i32,
    time: i32,
    to: f32,
}
impl Peer {
    pub(super) fn new() -> Self {
        Self { wait: 100, time: 0, to: 0.0 }
    }
}
impl Goal for Peer {
    copy!();
    fn flags(&self) -> u8 {
        LOOK
    }
    fn can_use(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        self.wait -= 1;
        self.wait <= 0
    }
    fn can_continue(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        self.time > 0
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        (self.wait, self.time) = (reduced(150 + m.random.int(101)), reduced(45 + m.random.int(46)));
        self.to = m.yaw + (2.0 * m.random.float() - 1.0) * 30.0;
    }
    fn tick(&mut self, m: &mut Mob, _: &mut Cx) {
        self.time -= 1;
        let (s, c) = self.to.to_radians().sin_cos();
        let e = m.eye();
        m.look_at([e[0] - s as f64 * 4.0, e[1], e[2] + c as f64 * 4.0], 10.0, 40.0);
    }
}
/// `BabyFollowAdult`: a young one comes after a grown one that is five blocks off.
#[derive(Clone, Debug)]
pub(super) struct FollowAdult(pub f32);
impl Goal for FollowAdult {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if !m.baby() || cx.paths == 0 {
            return false;
        }
        let at = cx.nearest(m, 17.0, |o| o.species == m.species && !o.baby).map(|o| o.at);
        // Slower on land, those of the water.
        let speed = if m.species == Species::Axolotl && !m.wet { 0.15 } else { self.0 };
        at.is_some_and(|at| distance2(at, m.at) >= 25.0 && m.go_to(cx, at, 4, speed))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav()
    }
}
/// What one may do besides walking about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Extra {
    None,
    /// `CamelAi.RandomSitting`.
    Sit,
    Croak,
}
/// The `RunOne` at the end of an idle activity: it strolls, goes to what it looks at, rests or does something of its own,
/// each as likely as its weight says.
#[derive(Clone, Debug)]
pub(super) struct Roam {
    speed: f32,
    weights: [i32; 5],
    extra: Extra,
    until: i32,
    croaks: bool,
}
impl Roam {
    pub(super) fn new(speed: f32, stroll: i32, look: i32, rest: i32) -> Self {
        Self { speed, weights: [stroll, look, rest, 0, 0], extra: Extra::None, until: 0, croaks: false }
    }
    /// Something of its own, and how often it does nothing at all.
    pub(super) fn with(self, extra: Extra, often: i32, nothing: i32) -> Self {
        let [a, b, c, ..] = self.weights;
        Self { extra, weights: [a, b, c, often, nothing], ..self }
    }
}
impl Goal for Roam {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if cx.paths == 0 || !m.idle_nav() {
            return false;
        }
        // A camel that sits, or is about to, does not go anywhere.
        let fixed = m.species == Species::Camel && refuses(m);
        let mut left = self.weights;
        while left.iter().sum::<i32>() > 0 {
            let mut n = m.random.int(left.iter().sum());
            let i = left.iter().position(|w| { n -= w; n < 0 }).unwrap_or(0);
            left[i] = 0;
            match i {
                0 if !fixed => return somewhere(m, cx, 10, 7, None).is_some_and(|to| m.go_to(cx, to, 0, self.speed)),
                1 if !fixed && m.is(flag::GAZES) => return m.go_to(cx, cx.player.at, 3, self.speed),
                2 => {
                    self.until = m.age + 30 + m.random.int(31);
                    return true;
                }
                3 if self.extra == Extra::Croak && !m.wet => {
                    (self.until, self.croaks) = (m.age + 60, true);
                    m.play(1, true);
                    return true;
                }
                3 if self.extra == Extra::Sit && !m.wet && m.on_ground && m.tie.is_none() && m.rider.is_none() && pose_time(m) >= 400 => {
                    if m.is(flag::SIT) { stand_up(m, cx) } else if !m.frightened() { sit_down(m, cx) }
                    return false;
                }
                4 if m.on_ground => return false,
                _ => {}
            }
        }
        false
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav() || m.age < self.until
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        self.until = 0;
        if std::mem::take(&mut self.croaks) {
            m.play(1, false);
        }
    }
}
/// The `GateBehavior` of those that live in water: in it they swim on and on, out of it they walk.
#[derive(Clone, Debug)]
pub(super) struct SwimOn {
    pub swim: f32,
    pub walk: f32,
}
impl Goal for SwimOn {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if cx.paths == 0 || !m.idle_nav() || m.mount.is_some() {
            return false;
        }
        if m.wet {
            through(m, cx, 10, 7, None).is_some_and(|to| m.go_to(cx, to, 0, self.swim))
        } else {
            self.walk > 0.0 && m.on_ground && somewhere(m, cx, 10, 7, None).is_some_and(|to| m.go_to(cx, to, 0, self.walk))
        }
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav()
    }
}
/// The nearest place within `r` blocks for which `is` holds, counted along the axes; it looks no farther than it has to.
fn closest(o: [i32; 3], r: i32, is: impl Fn([i32; 3]) -> bool) -> Option<[i32; 3]> {
    (0..=3 * r).find_map(|far| {
        let wide = far.min(r);
        (-wide..=wide).find_map(|x| {
            let left = far - x.abs();
            let high = left.min(r);
            (-high..=high).filter(|y| left - y.abs() <= r).find_map(|y| {
                let z = left - y.abs();
                [z, -z].into_iter().map(|z| [o[0] + x, o[1] + y, o[2] + z]).find(|p| is(*p))
            })
        })
    })
}
/// `TryFindLand` and `TryFindLiquid`: to the nearest of the one or the other. `true` for land.
#[derive(Clone, Debug)]
pub(super) struct Find {
    pub land: bool,
    pub range: i32,
    pub speed: f32,
    pub next: i32,
}
impl Goal for Find {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.wet != self.land || m.age < self.next || cx.paths == 0 {
            return false;
        }
        self.next = m.age + if self.land { 60 } else { 40 };
        let o = m.at.map(|v| v.floor() as i32);
        let want = if self.land { path::Kind::Walkable } else { path::Kind::Water };
        let found = closest(o, self.range, |p| (p[0], p[2]) != (o[0], o[2]) && path::kind(cx.w, p[0], p[1], p[2]) == want);
        found.is_some_and(|p| m.go_to(cx, middle(p), 1, self.speed))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav()
    }
}

// Goats.

/// `LongJumpUtil.calculateJumpVectorForAngle`: how one leaps to a place, no faster than `most`.
pub(super) fn arc(m: &Mob, to: [f64; 3], angle: f32, most: f32) -> Option<[f32; 3]> {
    let flat = [to[0] - m.at[0], to[2] - m.at[2]];
    let l = flat[0].hypot(flat[1]).max(1e-6);
    // Half a block short of the middle.
    let d = [flat[0] - flat[0] / l * 0.5, to[1] - m.at[1], flat[1] - flat[1] / l * 0.5];
    let (r, y) = (d[0].hypot(d[2]), d[1]);
    let a = (angle as f64).to_radians();
    let (s, c) = a.sin_cos();
    let v2 = r * r * 0.08 / (r * (2.0 * a).sin() - 2.0 * y * c * c);
    if v2.is_nan() || v2 < 0.0 || v2.sqrt() > most as f64 {
        return None;
    }
    let v = v2.sqrt();
    let way = [d[0] / r.max(1e-6), d[2] / r.max(1e-6)];
    Some([(v * c * way[0]) as f32 * 0.95, (v * s) as f32 * 0.95, (v * c * way[1]) as f32 * 0.95])
}
/// `LongJumpToRandomPos`: goats leap from ledge to ledge, frogs to lily pads.
#[derive(Clone, Debug)]
pub(super) struct Spring {
    /// How long until it thinks of it again.
    wait: i32,
    tries: i32,
    velocity: Option<[f32; 3]>,
    /// When it goes off, and whether it has.
    at: i32,
    flies: bool,
    from: [f64; 3],
    to: [i32; 3],
    fancies: bool,
}
impl Spring {
    pub(super) fn new() -> Self {
        Self { wait: -1, tries: 0, velocity: None, at: 0, flies: false, from: [0.0; 3], to: [0; 3], fancies: false }
    }
    fn between(m: &mut Mob) -> i32 {
        if m.species == Species::Frog { 100 + m.random.int(41) } else { 600 + m.random.int(601) }
    }
    /// `LongJumpUtil.calculateJumpVectorForAngle`, where nothing stands in its way.
    fn throw(m: &Mob, cx: &Cx, to: [f64; 3], angle: f32) -> Option<[f32; 3]> {
        let v = arc(m, to, angle, 0.42 * 3.571_428_8)?;
        let half = m.width() as f64 / 2.0 - 1e-3;
        let mut p = m.at;
        let mut go = v.map(|v| v as f64 / 0.95);
        let far = (to[0] - m.at[0]).hypot(to[2] - m.at[2]) - 0.5;
        while (p[0] - m.at[0]).hypot(p[2] - m.at[2]) < far - 0.5 {
            (0..3).for_each(|i| p[i] += go[i]);
            go[1] -= 0.08;
            let hits = [[-half, -half], [half, -half], [-half, half], [half, half]].iter().any(|k| {
                [0.05, m.height() as f64 - 0.05].iter().any(|h| {
                    let q = [p[0] + k[0], p[1] + h, p[2] + k[1]].map(|v| v.floor() as i32);
                    cx.w.info(q[0], q[1], q[2]).is_none_or(|i| !i.boxes.is_empty())
                })
            });
            if hits || p[1] < m.at[1] - 24.0 {
                return None;
            }
        }
        Some(v)
    }
    fn pick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let frog = m.species == Species::Frog;
        let (h, v) = if frog { (4, 2) } else { (5, 5) };
        let o = m.at.map(|v| v.floor() as i32);
        // The farther, the likelier. All of them at once would be too much for one tick.
        for _ in 0..60 {
            let d = [m.random.int(2 * h + 1) - h, m.random.int(2 * v + 1) - v, m.random.int(2 * h + 1) - h];
            let far = d.iter().map(|v| v * v).sum::<i32>();
            if d[0] == 0 && d[2] == 0 || m.random.int(2 * h * h + v * v) >= far {
                continue;
            }
            let p = [o[0] + d[0], o[1] + d[1], o[2] + d[2]];
            let under = [p[0], p[1] - 1, p[2]];
            let pad = matches!(cx.block(under), "lily_pad" | "big_dripleaf") || matches!(cx.block(p), "lily_pad" | "big_dripleaf");
            if self.fancies && !pad {
                continue;
            }
            let lands = if frog && pad { cx.w.info(p[0], p[1] + 1, p[2]).is_some_and(|i| i.boxes.is_empty() && !i.fluid) } else { cx.w.info(under[0], under[1], under[2]).is_some_and(|i| i.solid()) && path::kind(cx.w, p[0], p[1], p[2]) == path::Kind::Walkable };
            if !lands {
                continue;
            }
            let angle = [65.0, 70.0, 75.0, 80.0][m.random.int(4) as usize];
            let to = p.map(|v| v as f64 + 0.5);
            let Some(v) = Self::throw(m, cx, to, angle) else { continue };
            // Not where it could as well walk.
            if cx.paths == 0 || m.reaches(cx, middle(p)) {
                return;
            }
            (self.velocity, self.at, self.to) = (Some(v), m.age + 40, p);
            return;
        }
        self.fancies = false;
    }
}
impl Goal for Spring {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK | JUMP
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        if self.wait < 0 {
            self.wait = Self::between(m);
        }
        self.wait = (self.wait - 2).max(0);
        if self.wait > 0 || !m.idle_nav() || m.love > 0 || m.is(flag::TEMPTED) {
            return false;
        }
        if !m.on_ground || m.wet {
            self.wait = Self::between(m) / 2;
            return false;
        }
        true
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        if self.flies {
            return !m.on_ground && !m.wet;
        }
        self.tries > 0 && !m.wet && self.from == m.at
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        (self.tries, self.velocity, self.flies, self.from) = (20, None, false, m.at);
        self.fancies = m.species == Species::Frog && m.random.float() < 0.5;
        m.stop();
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        self.wait = Self::between(m) / if self.flies { 1 } else { 2 };
        if self.flies {
            // `LongJumpMidJump.stop`.
            (m.velocity[0], m.velocity[2]) = (m.velocity[0] * 0.1, m.velocity[2] * 0.1);
        }
        m.set(flag::SOARS, false);
        if m.species == Species::Frog {
            m.play(0, false);
        }
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        if self.flies {
            return;
        }
        let Some(v) = self.velocity else {
            self.tries -= 1;
            self.pick(m, cx);
            return;
        };
        m.look_at(self.to.map(|v| v as f64 + 0.5), 30.0, 40.0);
        if m.age < self.at {
            return;
        }
        m.yaw = v[2].atan2(v[0]).to_degrees() - 90.0;
        (m.velocity, m.on_ground, self.flies) = (v, false, true);
        m.set(flag::SOARS, true);
        let frog = m.species == Species::Frog;
        if frog {
            m.play(0, true);
        }
        m.say(if frog { "entity.frog.long_jump" } else if m.is(flag::SCREAMS) { "entity.goat.screaming.long_jump" } else { "entity.goat.long_jump" }, cx.events);
    }
}
/// `PrepareRamNearestTarget` and `RamTarget`: a goat goes where it can run at somebody, lowers its head and charges.
#[derive(Clone, Debug)]
pub(super) struct Ram {
    wait: i32,
    time: i32,
    who: Option<Who>,
    /// Where it starts from, where its victim stands, and since when it has been ready.
    start: [i32; 3],
    victim: [i32; 3],
    ready: i32,
    to: Option<[f64; 3]>,
    way: [f64; 2],
}
impl Ram {
    pub(super) fn new() -> Self {
        Self { wait: -1, time: 0, who: None, start: [0; 3], victim: [0; 3], ready: -1, to: None, way: [0.0; 2] }
    }
    fn between(m: &mut Mob) -> i32 {
        if m.is(flag::SCREAMS) { 100 + m.random.int(201) } else { 600 + m.random.int(5401) }
    }
    /// `calculateRammingStartPosition`: four to seven blocks off, in a straight line.
    fn place(&mut self, m: &mut Mob, cx: &mut Cx, at: [f64; 3]) -> bool {
        let v = at.map(|v| (v + 0.01).floor() as i32);
        let walks = |p: [i32; 3]| path::kind(cx.w, p[0], p[1], p[2]) == path::Kind::Walkable;
        if !walks(v) {
            return false;
        }
        let mut all: Vec<[i32; 3]> = [[1, 0], [-1, 0], [0, 1], [0, -1]]
            .into_iter()
            .filter_map(|d| {
                let n = (1..=7).take_while(|n| walks([v[0] + d[0] * n, v[1], v[2] + d[1] * n])).count() as i32;
                (n >= 4).then(|| [v[0] + d[0] * n, v[1], v[2] + d[1] * n])
            })
            .collect();
        all.sort_by(|a, b| distance2(m.at, middle(*a)).total_cmp(&distance2(m.at, middle(*b))));
        let feet = m.at.map(|v| v.floor() as i32);
        for p in all {
            if p == feet || m.go_to(cx, middle(p), 0, 1.25) && m.nav.path.as_ref().is_some_and(|p| p.reached) {
                (self.start, self.victim, self.ready) = (p, v, -1);
                return true;
            }
        }
        false
    }
}
impl Goal for Ram {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if self.wait < 0 {
            self.wait = 600 + m.random.int(5401);
        }
        self.wait = (self.wait - 2).max(0);
        if self.wait > 0 || m.love > 0 || m.is(flag::TEMPTED) || cx.paths == 0 {
            return false;
        }
        let eye = m.eye();
        let sees = |at: [f64; 3], up: f64| crate::blocks::clear(cx.w, eye, [at[0], at[1] + up, at[2]]);
        let mut near = cx.nearest(m, 16.0, |s| s.species != Species::Goat && sees(s.at, s.eye as f64)).map(|s| (distance2(m.at, s.at), Who::Mob(s.id), s.at));
        let d = distance2(m.at, cx.player.at);
        if cx.player.alive && cx.player.hunted && d < 256.0 && near.is_none_or(|n| d < n.0) && sees(cx.player.at, 1.6) {
            near = Some((d, Who::Player, cx.player.at));
        }
        let Some((_, who, at)) = near else { return false };
        self.who = Some(who);
        if !self.place(m, cx, at) {
            self.wait = if m.is(flag::SCREAMS) { 100 } else { 600 };
            return false;
        }
        true
    }
    fn can_continue(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        self.time > 0
    }
    fn start(&mut self, _: &mut Mob, _: &mut Cx) {
        (self.time, self.to) = (160, None);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        if self.to.is_none() {
            self.wait = if m.is(flag::SCREAMS) { 100 } else { 600 };
        }
        m.set(flag::CROUCH, false);
        m.stop();
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.time -= 1;
        let Some(to) = self.to else {
            let Some(f) = self.who.and_then(|w| cx.foe(w)) else {
                self.time = 0;
                return;
            };
            m.look_at(f.eye, 30.0, 30.0);
            if f.at.map(|v| (v + 0.01).floor() as i32) != self.victim {
                // It has moved: from somewhere else then.
                m.set(flag::CROUCH, false);
                if cx.paths > 0 && !self.place(m, cx, f.at) {
                    self.time = 0;
                }
                return;
            }
            if m.at.map(|v| (v + 0.01).floor() as i32) == self.start {
                m.set(flag::CROUCH, true);
                m.stop();
                if self.ready < 0 {
                    self.ready = m.age;
                }
                if m.age - self.ready >= 20 {
                    let v = self.victim;
                    let sign = |i: usize| (v[i] - self.start[i]).signum() as f64 * 0.5;
                    let edge = [v[0] as f64 + 0.5 + sign(0), v[1] as f64, v[2] as f64 + 0.5 + sign(2)];
                    let d = [self.start[0] as f64 - edge[0], self.start[2] as f64 - edge[2]];
                    let l = d[0].hypot(d[1]).max(1e-3);
                    (self.to, self.way, self.time) = (Some(edge), d.map(|v| v / l), 200);
                    m.say(if m.is(flag::SCREAMS) { "entity.goat.screaming.prepare_ram" } else { "entity.goat.prepare_ram" }, cx.events);
                }
            } else if m.idle_nav() {
                m.go_to(cx, middle(self.start), 0, 1.25);
            }
            return;
        };
        (m.moving, m.speed) = (Move::To(to), 3.0);
        let screams = m.is(flag::SCREAMS);
        let impact = if screams { "entity.goat.screaming.ram_impact" } else { "entity.goat.ram_impact" };
        // Whoever stands in its way.
        let player = cx.player.hunted.then(|| cx.foe(Who::Player)).flatten().filter(|f| touches(m, f, 0.0));
        let hit = player.or_else(|| cx.others.iter().filter(|o| o.id != m.id && o.species != Species::Goat).filter_map(|o| cx.foe(Who::Mob(o.id))).find(|f| touches(m, f, 0.0)));
        if let Some(f) = hit {
            let push = (m.speed_now * 1.65).clamp(0.2, 3.0) * if m.baby() { 1.0 } else { 2.5 };
            let from = [f.at[0] + self.way[0], f.at[1], f.at[2] + self.way[1]];
            cx.events.push(Event::Hurt { who: f.who, damage: if m.baby() { 1.0 } else { m.might }, from, by: m.id, ill: None, push });
            m.say(impact, cx.events);
            (self.time, self.wait) = (0, Self::between(m));
            return;
        }
        let v = [m.velocity[0] as f64, m.velocity[2] as f64];
        let l = v[0].hypot(v[1]);
        let ahead = [m.at[0] + if l > 1e-4 { v[0] / l } else { 0.0 }, m.at[1], m.at[2] + if l > 1e-4 { v[1] / l } else { 0.0 }].map(|v| v.floor() as i32);
        // `snaps_goat_horn`.
        let hard = |p: [i32; 3]| {
            let n = cx.block(p);
            matches!(n, "stone" | "packed_ice" | "iron_ore" | "coal_ore" | "copper_ore" | "emerald_ore") || n.ends_with("_log") && !n.starts_with("stripped")
        };
        if hard(ahead) || hard([ahead[0], ahead[1] + 1, ahead[2]]) {
            m.say(impact, cx.events);
            let left = !m.is(flag::LEFT_LOST) && (m.is(flag::RIGHT_LOST) || m.random.int(2) == 0);
            let lost = if left { flag::LEFT_LOST } else { flag::RIGHT_LOST };
            if !m.baby() && !m.is(lost) {
                m.set(lost, true);
                cx.events.push(Event::Drop { name: "goat_horn", count: 1, at: m.at });
                m.say("entity.goat.horn_break", cx.events);
            }
            (self.time, self.wait) = (0, Self::between(m));
        } else if distance2(m.at, to) < 0.3 {
            (self.time, self.wait) = (0, Self::between(m));
        }
        if self.time == 0 && self.wait == 0 {
            self.wait = Self::between(m);
        }
    }
}

// Armadillos.

/// `ArmadilloAi.ArmadilloBallUp`, and `Armadillo`'s states: `count[3]` which (rolling, scared, unrolling), `count[2]` for
/// how long, `count[4]` for how long it still remembers the danger.
#[derive(Clone, Debug, Default)]
pub(super) struct BallUp {
    peek: i32,
    danger: bool,
}
impl BallUp {
    fn turn(m: &mut Mob, state: i32) {
        (m.count[3], m.count[2]) = (state, 0);
        m.set(flag::POSE, state != 0);
        m.play(1, state == 1);
        m.play(0, state == 3);
        m.play(2, state == 2);
    }
    /// `Armadillo.isScaredBy`.
    fn scared(m: &Mob, cx: &Cx) -> bool {
        let near = |at: [f64; 3], wide: f32, tall: f32| {
            let r = (m.width() + wide) as f64 / 2.0 + 7.0;
            (at[0] - m.at[0]).abs() < r && (at[2] - m.at[2]).abs() < r && at[1] < m.at[1] + m.height() as f64 + 2.0 && at[1] + tall as f64 > m.at[1] - 2.0
        };
        let p = cx.player;
        p.alive && near(p.at, 0.6, 1.8) && (p.runs || m.struck == Some(Who::Player)) || cx.others.iter().any(|o| near(o.at, o.width, o.height) && (o.species.kind().undead || m.struck == Some(Who::Mob(o.id))))
    }
    /// Whether it may stay rolled up.
    fn may(m: &Mob) -> bool {
        !m.wet && !(m.frightened() && m.fright.1)
    }
}
impl Goal for BallUp {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK | JUMP
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if !Self::may(m) {
            m.count[4] = 0;
            return false;
        }
        if m.age % 5 < 2 && Self::scared(m, cx) || m.age - m.struck_at < 3 && m.struck.is_some() {
            m.count[4] = 80;
        }
        m.count[4] > 0 && m.on_ground
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.count[3] != 0 && m.count[4] > 0 && Self::may(m)
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        (self.peek, self.danger) = (0, false);
        if m.count[3] == 0 {
            m.stop();
            m.love = 0;
            m.say("entity.armadillo.roll", cx.events);
            Self::turn(m, 1);
        }
    }
    fn stop(&mut self, m: &mut Mob, cx: &mut Cx) {
        m.say("entity.armadillo.unroll_finish", cx.events);
        Self::turn(m, 0);
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        if m.age % 5 == 0 && Self::scared(m, cx) || m.age - m.struck_at < 2 && m.struck.is_some() {
            m.count[4] = 80;
        }
        m.count[2] += 1;
        self.peek = (self.peek - 1).max(0);
        m.head_yaw = m.body_yaw;
        if m.count[3] == 1 && m.count[2] > 10 {
            Self::turn(m, 2);
            if m.on_ground {
                m.say("entity.armadillo.land", cx.events);
            }
            return;
        }
        let danger = m.count[4] > 75;
        if danger != self.danger {
            self.peek = 150 + m.random.int(301);
        }
        self.danger = danger;
        if m.count[3] == 2 {
            if self.peek == 0 && m.on_ground && danger {
                m.play(2, false);
                m.play(2, true);
                m.say("entity.armadillo.peek", cx.events);
                self.peek = 150 + m.random.int(301);
            }
            if m.count[4] < 30 {
                m.say("entity.armadillo.unroll_start", cx.events);
                Self::turn(m, 3);
            }
        } else if m.count[3] == 3 && m.count[4] > 30 {
            Self::turn(m, 2);
        }
    }
}

// Camels.

/// `Camel.getPoseTime`: for how long it has sat or stood. `count[4]` is when that began.
fn pose_time(m: &Mob) -> i32 {
    m.age - m.count[4]
}
/// `Camel.refuseToMove`.
pub(in crate::mobs) fn refuses(m: &Mob) -> bool {
    m.is(flag::SIT) || pose_time(m) < 52
}
fn sit_down(m: &mut Mob, cx: &mut Cx) {
    m.set(flag::SIT, true);
    m.count[4] = m.age;
    m.stop();
    m.play(2, false);
    m.play(0, true);
    m.say("entity.camel.sit", cx.events);
}
pub(in crate::mobs) fn stand_up(m: &mut Mob, cx: &mut Cx) {
    m.set(flag::SIT, false);
    m.count[4] = m.age;
    m.play(0, false);
    m.play(1, false);
    m.play(2, true);
    m.say("entity.camel.stand", cx.events);
}

// Frogs.

/// `ShootTongue`.
#[derive(Clone, Debug, Default)]
pub(super) struct Lick {
    state: u8,
    time: i32,
    wait: i32,
}
impl Goal for Lick {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.love > 0 || m.clock[1] != i32::MIN || cx.paths == 0 || m.age < self.wait {
            return false;
        }
        let near = cx.nearest(m, 10.0, |o| o.species == Species::Slime && o.size == 1).map(|o| (o.id, o.at));
        let Some((id, at)) = near else { return false };
        // One that it cannot get to is left alone for a while.
        let gets = distance2(m.at, at) < 1.75 * 1.75 || m.go_to(cx, at, 1, 2.0) && m.nav.path.as_ref().is_some_and(|p| p.reached);
        if gets { m.foe = Some(Who::Mob(id)) } else { self.wait = m.age + 100 }
        gets
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        self.state < 3 && !m.frightened() && (m.foe.is_some() || self.state == 2)
    }
    fn start(&mut self, _: &mut Mob, _: &mut Cx) {
        (self.state, self.time) = (0, 0);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.foe = None;
        m.play(2, false);
        m.stop();
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.time += 1;
        let f = m.foe.and_then(|w| cx.foe(w));
        if let Some(f) = f {
            m.look_at(f.eye, 30.0, 40.0);
        }
        match (self.state, f) {
            (0, Some(f)) if distance2(f.at, m.at) < 1.75 * 1.75 => {
                m.say("entity.frog.tongue", cx.events);
                m.play(2, true);
                m.stop();
                if let Who::Mob(id) = f.who {
                    let d: [f64; 3] = std::array::from_fn(|i| m.at[i] - f.at[i]);
                    let l = d.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-3);
                    cx.events.push(Event::Pull { who: id, velocity: d.map(|v| (v / l * 0.75) as f32) });
                }
                (self.state, self.time) = (1, 0);
            }
            (0, Some(f)) if self.time % 11 == 0 => _ = m.go_to(cx, f.at, 0, 2.0),
            (1, f) if self.time > 6 => {
                self.state = 2;
                m.say("entity.frog.eat", cx.events);
                if let Some(f) = f {
                    cx.events.push(Event::Hurt { who: f.who, damage: m.might, from: m.at, by: m.id, ill: None, push: 0.0 });
                }
            }
            (2, _) if self.time > 10 => self.state = 3,
            _ => {}
        }
    }
}
/// `TryFindLandNearLiquid` and `TryLaySpawnOnFluidNearLand`.
#[derive(Clone, Debug)]
pub(super) struct LaySpawn(pub i32);
impl Goal for LaySpawn {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if !m.is(flag::EGG) {
            return false;
        }
        let o = m.at.map(|v| v.floor() as i32);
        let source = |p: [i32; 3]| cx.w.info(p[0], p[1], p[2]).is_some_and(|i| i.block == "water" && i.amount == 8 && !i.falling);
        const SIDES: [[i32; 2]; 4] = [[1, 0], [-1, 0], [0, 1], [0, -1]];
        if !m.wet && m.on_ground {
            // On the water beside the block it stands on.
            if let Some(d) = SIDES.iter().find(|d| source([o[0] + d[0], o[1] - 1, o[2] + d[1]]) && cx.w.block(o[0] + d[0], o[1], o[2] + d[1]) == Some(0)) {
                cx.events.push(Event::Put { at: [o[0] + d[0], o[1], o[2] + d[1]], name: "frogspawn".into(), loud: false });
                m.say("entity.frog.lay_spawn", cx.events);
                m.set(flag::EGG, false);
                return false;
            }
        }
        if m.age < self.0 || cx.paths == 0 {
            return false;
        }
        self.0 = m.age + 40;
        let found = closest(o, 8, |p| SIDES.iter().any(|d| source([p[0] + d[0], p[1] - 1, p[2] + d[1]])) && path::kind(cx.w, p[0], p[1], p[2]) == path::Kind::Walkable);
        found.is_some_and(|p| m.go_to(cx, middle(p), 0, 1.0))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav()
    }
}

// Axolotls.

/// `PlayDead`: it heals while its foes look elsewhere. `count[0]` is for how long.
#[derive(Clone, Debug)]
pub(super) struct PlayDead;
impl Goal for PlayDead {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK | JUMP
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.count[0] > 0 && m.wet && m.love == 0
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
        m.foe = None;
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.count[0] = 0;
    }
    fn tick(&mut self, m: &mut Mob, _: &mut Cx) {
        m.moving = Move::Wait;
    }
}
/// `AxolotlAi`'s fight: what it hunts it leaves alone for two minutes after each time, but never drowned and guardians.
/// `count[1]` counts those down.
#[derive(Clone, Debug, Default)]
pub(super) struct AxolotlFight {
    who: Option<u32>,
    wait: i32,
    again: i32,
}
impl Goal for AxolotlFight {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.love > 0 {
            return false;
        }
        let hunts = m.count[1] <= 0;
        let eye = m.eye();
        let near = cx.nearest(m, 8.0, |o| {
            use Species as S;
            let fair = match o.species {
                S::Drowned | S::Guardian | S::ElderGuardian => true,
                S::TropicalFish | S::Pufferfish | S::Salmon | S::Cod | S::Squid | S::GlowSquid | S::Tadpole => hunts,
                _ => false,
            };
            fair && o.wet && crate::blocks::clear(cx.w, eye, [o.at[0], o.at[1] + o.eye as f64, o.at[2]])
        });
        self.who = near.map(|o| o.id);
        m.foe = self.who.map(Who::Mob);
        m.foe.is_some()
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.love == 0 && m.count[0] == 0 && m.foe.and_then(|w| cx.foe(w)).is_some_and(|f| distance2(f.at, m.at) < 256.0)
    }
    fn stop(&mut self, m: &mut Mob, cx: &mut Cx) {
        // `Axolotl.onStopAttacking`: it is good to those that fought with it.
        let dead = self.who.is_some_and(|id| cx.foe(Who::Mob(id)).is_none());
        if dead && cx.quarry.map(|q| q.0) == self.who && distance2(m.at, cx.player.at) < 400.0 {
            cx.events.push(Event::Thank);
        }
        m.foe = None;
        m.count[1] = 2400;
        m.stop();
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return };
        m.look_at(f.eye, 20.0, 40.0);
        self.wait = (self.wait - 1).max(0);
        self.again -= 1;
        if in_reach(m, &f) {
            m.stop();
            if self.wait == 0 && m.sees(cx.w, &f) {
                self.wait = 20;
                m.swing_arm();
                strike(m, &f, cx);
            }
        } else {
            let speed = if m.wet { 0.6 } else { 0.15 };
            if self.again <= 0 {
                self.again = 8;
                m.go_to(cx, f.at, 0, speed);
            }
            if m.idle_nav() && distance2(m.at, f.at) < 16.0 {
                (m.moving, m.speed) = (Move::To([f.at[0], f.at[1] + f.height as f64 * 0.3, f.at[2]]), speed);
            }
        }
    }
}
