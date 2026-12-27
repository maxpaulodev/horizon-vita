//! What mobs want: `GoalSelector` and the goals of these eight, ported from Horizon's `mobs/goals.rs`, `farm.rs`,
//! `hostile.rs` and `undead.rs`.
use super::{Event, Mob, Move, Prey, Seen, Species, distance2, path};
use crate::blocks::World;
use crate::items::Thing;
use crate::sound::Sound;

/// What a mob can know during its tick.
pub struct Cx<'a> {
    pub w: &'a dyn World,
    pub player: &'a Prey,
    pub others: &'a [Seen],
    pub dark: u8,
    /// It rains enough to put out fires.
    pub rain: bool,
    /// Ways that may still be looked for in this tick.
    pub paths: u32,
    pub events: &'a mut Vec<Event>,
}

const MOVE: u8 = 1;
const LOOK: u8 = 2;
const JUMP: u8 = 4;
const TARGET: u8 = 8;

trait Goal: std::fmt::Debug + Send {
    fn flags(&self) -> u8;
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool;
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.can_use(m, cx)
    }
    fn start(&mut self, _: &mut Mob, _: &mut Cx) {}
    fn stop(&mut self, _: &mut Mob, _: &mut Cx) {}
    fn tick(&mut self, _: &mut Mob, _: &mut Cx) {}
    fn every_tick(&self) -> bool {
        false
    }
    fn copy(&self) -> Box<dyn Goal>;
}
/// `Goal.reducedTickDelay`: goals are weighed every second tick.
fn reduced(ticks: i32) -> i32 {
    (ticks + 1) / 2
}

#[derive(Debug)]
struct Held {
    priority: i32,
    goal: Box<dyn Goal>,
    running: bool,
}
impl Clone for Held {
    fn clone(&self) -> Self {
        Self { priority: self.priority, goal: self.goal.copy(), running: self.running }
    }
}
/// `GoalSelector`: goals that need the same control give way to the more important.
#[derive(Clone, Debug, Default)]
pub struct Goals {
    all: Vec<Held>,
    locked: [Option<usize>; 4],
}

impl Goals {
    pub fn of(s: Species) -> Self {
        let mut g = Goals::default();
        let mut add = |priority, goal: Box<dyn Goal>| g.all.push(Held { priority, goal, running: false });
        let look = |range| Box::new(LookAtPlayer { range, time: 0 });
        add(0, Box::new(Float));
        match s {
            Species::Pig | Species::Cow | Species::Sheep | Species::Chicken => {
                let (panic, tempt, parent) = [(1.25, 1.2, 1.1), (2.0, 1.25, 1.25), (1.25, 1.1, 1.1), (1.4, 1.0, 1.1)][s as usize];
                add(1, Box::new(Panic(panic)));
                add(2, Box::new(Breed { partner: None, time: 0 }));
                add(3, Box::new(Tempt { speed: tempt, calm: 0 }));
                add(4, Box::new(FollowParent { speed: parent, parent: None, wait: 0 }));
                if s == Species::Sheep {
                    add(5, Box::new(Graze(0)));
                }
                add(6, Box::new(Stroll(1.0)));
                add(7, look(6.0));
            }
            Species::Zombie => {
                add(3, Box::new(Melee { zombie: true, ..Default::default() }));
                add(7, Box::new(Stroll(1.0)));
                add(8, look(8.0));
            }
            Species::Skeleton => {
                add(2, Box::new(FleeSun([0.0; 3])));
                add(4, Box::new(Bow::default()));
                add(5, Box::new(Stroll(1.0)));
                add(6, look(8.0));
            }
            Species::Spider => {
                add(3, Box::new(Leap));
                add(4, Box::new(Melee { spider: true, ..Default::default() }));
                add(5, Box::new(Stroll(0.8)));
                add(6, look(8.0));
            }
            Species::Puffer => {
                add(2, Box::new(Swell));
                add(4, Box::new(Melee::default()));
                add(5, Box::new(Stroll(0.8)));
                add(6, look(8.0));
            }
        }
        add(9, Box::new(LookAround { to: [0.0; 2], time: 0 }));
        if s.kind().hostile {
            add(1, Box::new(Hunt(0)));
        }
        g
    }
    pub fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        for g in &mut self.all {
            if g.running && !g.goal.can_continue(m, cx) {
                g.running = false;
                g.goal.stop(m, cx);
            }
        }
        for l in &mut self.locked {
            if l.is_some_and(|i| !self.all[i].running) {
                *l = None;
            }
        }
        for i in 0..self.all.len() {
            let flags = self.all[i].goal.flags();
            let bits = || (0..4).filter(move |b| flags >> b & 1 != 0);
            let free = bits().all(|b| self.locked[b].is_none_or(|j| self.all[i].priority < self.all[j].priority));
            if self.all[i].running || !free || !self.all[i].goal.can_use(m, cx) {
                continue;
            }
            for b in bits() {
                if let Some(j) = self.locked[b].replace(i)
                    && self.all[j].running
                {
                    self.all[j].running = false;
                    self.all[j].goal.stop(m, cx);
                }
            }
            self.all[i].running = true;
            self.all[i].goal.start(m, cx);
        }
        self.tick_running(m, cx, true);
    }
    pub fn tick_running(&mut self, m: &mut Mob, cx: &mut Cx, all: bool) {
        for g in self.all.iter_mut().filter(|g| g.running) {
            if all || g.goal.every_tick() {
                g.goal.tick(m, cx);
            }
        }
    }
}

macro_rules! copy {
    () => {
        fn copy(&self) -> Box<dyn Goal> {
            Box::new(self.clone())
        }
    };
}

/// How good a place is to an animal or a monster: `getWalkTargetValue`.
fn worth(m: &Mob, cx: &Cx, p: [i32; 3]) -> f32 {
    let (sky, block) = cx.w.light(p[0], p[1], p[2]);
    let bright = sky.saturating_sub(cx.dark).max(block) as f32 / 15.0;
    let bright = bright / (4.0 - 3.0 * bright);
    if m.kind().hostile {
        0.5 - bright
    } else if cx.w.block(p[0], p[1] - 1, p[2]) == Some(cx.w.blocks().grass) {
        10.0
    } else {
        bright - 0.5
    }
}
/// `LandRandomPos` and its kin: the best of ten places within `h` and `v` blocks, in the half away from `flee`.
fn somewhere(m: &mut Mob, cx: &Cx, h: i32, v: i32, flee: Option<[f64; 3]>) -> Option<[f64; 3]> {
    let mut best: Option<(f32, [i32; 3])> = None;
    for _ in 0..10 {
        let d = [m.random.int(2 * h + 1) - h, m.random.int(2 * v + 1) - v, m.random.int(2 * h + 1) - h];
        if let Some(f) = flee
            && d[0] as f64 * (m.at[0] - f[0]) + d[2] as f64 * (m.at[2] - f[2]) < 0.0
        {
            continue;
        }
        let mut p: [i32; 3] = std::array::from_fn(|i| m.at[i].floor() as i32 + d[i]);
        let solid = |p: [i32; 3]| cx.w.info(p[0], p[1], p[2]).is_none_or(|i| i.way == crate::blocks::Way::Blocked);
        if !solid([p[0], p[1] - 1, p[2]]) {
            continue;
        }
        for _ in 0..v + 2 {
            if solid(p) {
                p[1] += 1;
            }
        }
        if !matches!(path::kind(cx.w, p[0], p[1], p[2]), path::Kind::Walkable) {
            continue;
        }
        let w = worth(m, cx, p);
        if best.is_none_or(|b| w > b.0) {
            best = Some((w, p));
        }
    }
    best.map(|(_, p)| [p[0] as f64 + 0.5, p[1] as f64, p[2] as f64 + 0.5])
}

#[derive(Clone, Debug)]
struct Float;
impl Goal for Float {
    copy!();
    fn flags(&self) -> u8 {
        JUMP
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.wet
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, _: &mut Cx) {
        if m.random.float() < 0.8 {
            m.jump = true;
        }
    }
}

#[derive(Clone, Debug)]
struct Panic(f32);
impl Goal for Panic {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if !m.frightened() {
            return false;
        }
        let from = m.by_player.then_some(cx.player.at);
        let to = somewhere(m, cx, 5, 4, None).or_else(|| somewhere(m, cx, 8, 4, from));
        m.stop();
        to.is_some_and(|to| m.go_to(cx, to, 0, self.0))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav()
    }
}

#[derive(Clone, Debug)]
struct Stroll(f32);
impl Goal for Stroll {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.random.int(reduced(120)) != 0 {
            return false;
        }
        let to = if m.wet { somewhere(m, cx, 15, 7, None) } else { somewhere(m, cx, 10, 7, None) };
        to.is_some_and(|to| m.go_to(cx, to, 0, self.0))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav()
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
    }
}

#[derive(Clone, Debug)]
struct LookAtPlayer {
    range: f64,
    time: i32,
}
impl Goal for LookAtPlayer {
    copy!();
    fn flags(&self) -> u8 {
        LOOK
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.random.float() < 0.02 && cx.player.alive && distance2(m.at, cx.player.at) < self.range * self.range && m.sees(cx.w, cx.player)
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.time > 0 && cx.player.alive && distance2(m.at, cx.player.at) <= self.range * self.range
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        self.time = reduced(40 + m.random.int(40));
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        m.look_at(cx.player.eye, 10.0, 40.0);
        self.time -= 1;
    }
}

#[derive(Clone, Debug)]
struct LookAround {
    to: [f64; 2],
    time: i32,
}
impl Goal for LookAround {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.random.float() < 0.02
    }
    fn can_continue(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        self.time >= 0
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        let a = m.random.double() * std::f64::consts::TAU;
        self.to = [a.cos(), a.sin()];
        self.time = 20 + m.random.int(20);
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, _: &mut Cx) {
        self.time -= 1;
        let e = m.eye();
        m.look_at([e[0] + self.to[0], e[1], e[2] + self.to[1]], 10.0, 40.0);
    }
}

/// Follows a player who holds its food.
#[derive(Clone, Debug)]
struct Tempt {
    speed: f32,
    calm: i32,
}
impl Goal for Tempt {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if self.calm > 0 {
            self.calm -= 1;
            return false;
        }
        cx.player.alive && cx.player.holds.is_some_and(|t| m.eats(t)) && distance2(m.at, cx.player.at) < 100.0
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
        self.calm = reduced(100);
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        m.look_at(cx.player.eye, 95.0, 40.0);
        if distance2(m.at, cx.player.at) < 6.25 {
            m.stop();
        } else {
            m.go_to(cx, cx.player.at, 1, self.speed);
        }
    }
}

#[derive(Clone, Debug)]
struct Breed {
    partner: Option<u32>,
    time: i32,
}
impl Goal for Breed {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.love <= 0 {
            return false;
        }
        let near = cx.others.iter().filter(|o| o.id != m.id && o.species == m.species && o.in_love && !o.baby).map(|o| (distance2(m.at, o.at), o.id));
        self.partner = near.filter(|n| n.0 < 64.0).min_by(|a, b| a.0.total_cmp(&b.0)).map(|n| n.1);
        self.partner.is_some()
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.love > 0 && self.time < 60 && cx.others.iter().any(|o| Some(o.id) == self.partner && o.in_love)
    }
    fn stop(&mut self, _: &mut Mob, _: &mut Cx) {
        (self.partner, self.time) = (None, 0);
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(p) = cx.others.iter().find(|o| Some(o.id) == self.partner).copied() else { return };
        m.look_at([p.at[0], p.at[1] + p.height as f64, p.at[2]], 10.0, 40.0);
        m.go_to(cx, p.at, 1, 1.0);
        self.time += 1;
        // The first of the pair to be done has the young; the other rests when the event is carried out.
        if self.time >= reduced(60) && distance2(m.at, p.at) < 9.0 {
            cx.events.push(Event::Baby { species: m.species, at: m.at, color: m.color, partner: p.id });
            m.rested();
        }
    }
}

#[derive(Clone, Debug)]
struct FollowParent {
    speed: f32,
    parent: Option<u32>,
    wait: i32,
}
impl Goal for FollowParent {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if !m.baby() {
            return false;
        }
        let grown = cx.others.iter().filter(|o| o.species == m.species && !o.baby).map(|o| (distance2(m.at, o.at), o.id));
        self.parent = grown.filter(|g| g.0 < 100.0).min_by(|a, b| a.0.total_cmp(&b.0)).filter(|g| g.0 >= 9.0).map(|g| g.1);
        self.parent.is_some()
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.baby() && cx.others.iter().find(|o| Some(o.id) == self.parent).is_some_and(|o| (9.0..=256.0).contains(&distance2(m.at, o.at)))
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.wait -= 1;
        if self.wait <= 0 {
            self.wait = reduced(10);
            if let Some(o) = cx.others.iter().find(|o| Some(o.id) == self.parent) {
                m.go_to(cx, o.at, 1, self.speed);
            }
        }
    }
}

/// `EatBlockGoal`: a sheep crops the grass, which gives a shorn one its wool back.
#[derive(Clone, Debug)]
struct Graze(i32);
impl Goal for Graze {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK | JUMP
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let p = m.at.map(|v| v.floor() as i32);
        m.random.int(reduced(if m.baby() { 50 } else { 1000 })) == 0 && cx.w.block(p[0], p[1] - 1, p[2]) == Some(cx.w.blocks().grass)
    }
    fn can_continue(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        self.0 > 0
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        (self.0, m.graze) = (reduced(40), 40);
        m.stop();
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.0 -= 1;
        if self.0 == reduced(4) {
            let p = m.at.map(|v| v.floor() as i32);
            let below = [p[0], p[1] - 1, p[2]];
            if cx.w.block(below[0], below[1], below[2]) == Some(cx.w.blocks().grass) {
                cx.events.push(Event::Graze { at: below });
                m.shorn = false;
                if m.baby() {
                    m.growth = (m.growth + 1200).min(0);
                }
            }
        }
    }
}

/// `NearestAttackableTargetGoal` and `HurtByTargetGoal`, for the player.
#[derive(Clone, Debug)]
struct Hunt(i32);
impl Goal for Hunt {
    copy!();
    fn flags(&self) -> u8 {
        TARGET
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if !cx.player.alive || !cx.player.hunted {
            return false;
        }
        let struck = m.by_player && m.age - m.hurt_at < 100;
        if !struck && m.random.int(reduced(10)) != 0 {
            return false;
        }
        // A spider in the light minds its own business.
        if m.species == Species::Spider && !struck {
            let e = m.eye().map(|v| v.floor() as i32);
            let (sky, block) = cx.w.light(e[0], e[1], e[2]);
            if sky.saturating_sub(cx.dark).max(block) >= 12 {
                return false;
            }
        }
        let range = m.kind().range as f64 * if struck { 2.0 } else { 1.0 };
        distance2(m.at, cx.player.at) < range * range && (struck || m.sees(cx.w, cx.player))
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let range = m.kind().range as f64 * 1.2;
        if !cx.player.alive || !cx.player.hunted || distance2(m.at, cx.player.at) > range * range {
            return false;
        }
        // It gives up three seconds after losing sight.
        self.0 = if m.sees(cx.w, cx.player) { 0 } else { self.0 + 1 };
        self.0 < reduced(60)
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        (self.0, m.hunting) = (0, true);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.hunting = false;
    }
}

#[derive(Clone, Debug, Default)]
struct Melee {
    zombie: bool,
    spider: bool,
    again: i32,
    until: i32,
    arm: i32,
    at: [f64; 3],
}
impl Goal for Melee {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.hunting
    }
    fn start(&mut self, _: &mut Mob, _: &mut Cx) {
        (self.again, self.until, self.arm) = (0, 0, 0);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.raised = false;
        m.stop();
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let p = cx.player;
        m.look_at(p.eye, 30.0, 30.0);
        self.again -= 1;
        let d = distance2(m.at, p.at);
        if self.again <= 0 && (distance2(self.at, p.at) >= 1.0 || m.idle_nav() || m.random.float() < 0.05) {
            self.at = p.at;
            self.again = 4 + m.random.int(7) + if d > 1024.0 { 10 } else if d > 256.0 { 5 } else { 0 };
            let asked = cx.paths;
            if !m.go_to(cx, p.at, 0, 1.0) {
                // Too late in the tick: at once next time. No way at all: not so soon.
                self.again = if asked == 0 { 1 } else { self.again + 15 };
            } else if m.nav.path.as_ref().is_some_and(|p| !p.reached) {
                self.again += 10;
            }
        }
        self.until = (self.until - 1).max(0);
        // `Mob.isWithinMeleeAttackRange`: its box grown by 0.83 across touches the player's.
        let reach = m.width() as f64 / 2.0 + 0.83 + 0.3;
        let near = (m.at[0] - p.at[0]).abs() < reach && (m.at[2] - p.at[2]).abs() < reach && m.at[1] < p.at[1] + 1.8 && p.at[1] < m.at[1] + m.height() as f64;
        if near && self.until == 0 && m.kind().damage > 0.0 && m.sees(cx.w, p) {
            self.until = 20;
            m.swing_arm();
            cx.events.push(Event::Hurt { damage: m.kind().damage, from: m.at });
        }
        if self.zombie {
            self.arm += 1;
            m.raised = self.arm >= 5 && self.until < 10;
        }
        if self.spider && !p.hunted {
            m.hunting = false;
        }
    }
}

/// `LeapAtTargetGoal`.
#[derive(Clone, Debug)]
struct Leap;
impl Goal for Leap {
    copy!();
    fn flags(&self) -> u8 {
        JUMP | MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.hunting && m.on_ground && (4.0..=16.0).contains(&distance2(m.at, cx.player.at)) && m.random.int(reduced(5)) == 0
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.on_ground
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        let (x, z) = ((cx.player.at[0] - m.at[0]) as f32, (cx.player.at[2] - m.at[2]) as f32);
        let l = (x * x + z * z).sqrt().max(1e-4);
        m.velocity = [x / l * 0.4 + m.velocity[0] * 0.2, 0.4, z / l * 0.4 + m.velocity[2] * 0.2];
    }
}

/// `SwellGoal`: stands still and swells while its prey is close and in sight.
#[derive(Clone, Debug)]
struct Swell;
impl Goal for Swell {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.swell_dir > 0 || m.hunting && distance2(m.at, cx.player.at) < 9.0
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.swell_dir = -1;
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let near = m.hunting && cx.player.alive && distance2(m.at, cx.player.at) <= 49.0 && m.sees(cx.w, cx.player);
        m.swell_dir = if near { 1 } else { -1 };
    }
}

/// `RangedBowAttackGoal`: keeps its distance, circles, and shoots a drawn bow.
#[derive(Clone, Debug, Default)]
struct Bow {
    wait: i32,
    seen: i32,
    strafe: i32,
    round: bool,
    back: bool,
}
impl Goal for Bow {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.hunting
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        *self = Self { strafe: -1, ..Self::default() };
        m.raised = true;
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        (m.raised, m.drawing) = (false, 0);
        m.stop();
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let p = cx.player;
        let d = distance2(m.at, p.at);
        let sees = m.sees(cx.w, p);
        if sees != (self.seen > 0) {
            self.seen = 0;
        }
        self.seen += if sees { 1 } else { -1 };
        const RADIUS2: f64 = 225.0;
        if d <= RADIUS2 && self.seen >= 20 {
            m.stop();
            self.strafe += 1;
        } else {
            m.go_to(cx, p.at, 1, 1.0);
            self.strafe = -1;
        }
        if self.strafe >= 20 {
            if m.random.float() < 0.3 {
                self.round = !self.round;
            }
            if m.random.float() < 0.3 {
                self.back = !self.back;
            }
            self.strafe = 0;
        }
        m.look_at(p.eye, 30.0, 30.0);
        if self.strafe > -1 {
            if d > RADIUS2 * 0.75 {
                self.back = false;
            } else if d < RADIUS2 * 0.25 {
                self.back = true;
            }
            m.moving = Move::Strafe(if self.back { -0.5 } else { 0.5 }, if self.round { 0.5 } else { -0.5 });
            m.yaw = super::toward(m.yaw, ((p.at[2] - m.at[2]).atan2(p.at[0] - m.at[0]) as f32).to_degrees() - 90.0, 30.0);
        }
        if m.drawing > 0 {
            m.drawing += 1;
            if !sees && self.seen < -60 {
                m.drawing = 0;
            } else if sees && m.drawing >= 20 {
                m.drawing = 0;
                self.wait = 40;
                shoot(m, cx);
            }
        } else {
            self.wait -= 1;
            if self.wait <= 0 && self.seen >= -60 {
                m.drawing = 1;
            }
        }
    }
}
/// `AbstractSkeleton.performRangedAttack`, on normal difficulty.
fn shoot(m: &mut Mob, cx: &mut Cx) {
    let from = [m.at[0], m.eye()[1] - 0.1, m.at[2]];
    let to = [cx.player.at[0], cx.player.at[1] + 0.6, cx.player.at[2]];
    let d: [f64; 3] = std::array::from_fn(|i| to[i] - from[i]);
    let flat = (d[0] * d[0] + d[2] * d[2]).sqrt();
    let d = [d[0], d[1] + flat * 0.2, d[2]];
    let l = d.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-6);
    let velocity = std::array::from_fn(|i| ((d[i] / l) as f32 + m.random.triangle() * 0.0172 * 6.0) * 1.6);
    cx.events.push(Event::Shoot { from, velocity });
    cx.events.push(Event::Sound { sound: Sound::Named("entity.skeleton.shoot"), at: m.at, high: 1.0 });
}

/// `FleeSunGoal`: a burning skeleton looks for shade.
#[derive(Clone, Debug)]
struct FleeSun([f64; 3]);
impl Goal for FleeSun {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.hunting || cx.dark > 3 || m.fire <= 0 {
            return false;
        }
        for _ in 0..10 {
            let p = [m.at[0].floor() as i32 + m.random.int(20) - 10, m.at[1].floor() as i32 + m.random.int(6) - 3, m.at[2].floor() as i32 + m.random.int(20) - 10];
            if cx.w.light(p[0], p[1], p[2]).0 < 15 && path::kind(cx.w, p[0], p[1], p[2]) == path::Kind::Walkable {
                self.0 = p.map(|v| v as f64 + 0.5);
                return m.go_to(cx, self.0, 0, 1.0);
            }
        }
        false
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav()
    }
}

/// Whether the player's food is for this mob, for the pointer's hint.
pub fn wants(m: &Mob, held: Option<Thing>) -> bool {
    held.is_some_and(|t| m.eats(t))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::tests::Field;
    fn food(name: &str) -> Thing {
        Thing::named(name).unwrap()
    }

    struct Pen {
        w: Field,
        mobs: Vec<Mob>,
        player: Prey,
        dark: u8,
        events: Vec<Event>,
    }
    impl Pen {
        fn new(species: &[(Species, [f64; 3])]) -> Self {
            let mobs = species.iter().enumerate().map(|(i, s)| Mob::new(i as u32 + 1, s.0, s.1, 0.0, 5)).collect();
            let mut p = Self { w: Field::new(), mobs, player: Prey { at: [100.0, 64.0, 100.0], eye: [100.0, 65.6, 100.0], alive: true, hunted: true, holds: None }, dark: 0, events: Vec::new() };
            p.stand([100.0, 64.0, 100.0]);
            p
        }
        fn stand(&mut self, at: [f64; 3]) {
            (self.player.at, self.player.eye) = (at, [at[0], at[1] + 1.62, at[2]]);
        }
        fn run(&mut self, ticks: usize) {
            for _ in 0..ticks {
                let seen: Vec<Seen> = self.mobs.iter().filter(|m| m.alive()).map(Mob::seen).collect();
                for i in 0..self.mobs.len() {
                    let from = self.events.len();
                    self.mobs[i].tick(&mut Cx { w: &self.w, player: &self.player, others: &seen, dark: self.dark, rain: false, paths: 9, events: &mut self.events });
                    for e in &self.events[from..] {
                        if let Event::Baby { partner, .. } = e {
                            self.mobs.iter_mut().filter(|m| m.id == *partner).for_each(Mob::rested);
                        }
                    }
                }
            }
        }
        fn count(&self, f: impl Fn(&Event) -> bool) -> usize {
            self.events.iter().filter(|e| f(e)).count()
        }
    }

    #[test]
    fn animals_wander_but_stay_on_the_ground() {
        let mut p = Pen::new(&[(Species::Pig, [0.5, 64.0, 0.5]), (Species::Cow, [6.5, 64.0, 0.5]), (Species::Chicken, [0.5, 64.0, 6.5])]);
        let from: Vec<_> = p.mobs.iter().map(|m| m.at).collect();
        p.run(1200);
        for (m, from) in p.mobs.iter().zip(from) {
            assert!(distance2(m.at, from) > 1.0 && (m.at[1] - 64.0).abs() < 0.01, "{:?} went from {from:?} to {:?}", m.species, m.at);
        }
    }
    #[test]
    fn a_zombie_walks_round_a_wall_and_hits() {
        let mut p = Pen::new(&[(Species::Zombie, [0.5, 64.0, 0.5])]);
        p.dark = 11;
        p.w.sky = 0;
        // Low enough to see over, too high to jump.
        (-3..=3).for_each(|z| {
            p.w.put([5, 64, z], "stone");
            p.w.put([5, 65, z], "oak_slab[type=bottom]");
        });
        p.stand([9.5, 64.0, 0.5]);
        p.run(400);
        let hits = p.count(|e| matches!(e, Event::Hurt { damage, .. } if *damage == 3.0));
        assert!(hits >= 2, "{hits} hits, zombie at {:?}", p.mobs[0].at);
    }
    #[test]
    fn a_creative_player_is_left_alone() {
        let mut p = Pen::new(&[(Species::Zombie, [0.5, 64.0, 0.5]), (Species::Puffer, [2.5, 64.0, 0.5])]);
        p.dark = 11;
        p.player.hunted = false;
        p.stand([4.5, 64.0, 0.5]);
        p.run(300);
        assert_eq!(p.count(|e| !matches!(e, Event::Sound { .. })), 0);
    }
    #[test]
    fn a_puffer_bursts_beside_its_prey() {
        let mut p = Pen::new(&[(Species::Puffer, [0.5, 64.0, 0.5])]);
        p.stand([8.5, 64.0, 0.5]);
        p.run(300);
        assert_eq!(p.count(|e| matches!(e, Event::Explode { .. })), 1);
        assert!(distance2(p.mobs[0].at, p.player.at) < 16.0 && !p.mobs[0].alive());
    }
    #[test]
    fn a_skeleton_shoots_from_afar() {
        let mut p = Pen::new(&[(Species::Skeleton, [0.5, 64.0, 0.5])]);
        p.dark = 11;
        p.stand([10.5, 64.0, 0.5]);
        p.run(400);
        let shots: Vec<_> = p.events.iter().filter_map(|e| if let Event::Shoot { velocity, .. } = e { Some(velocity) } else { None }).collect();
        assert!(shots.len() >= 3 && shots.iter().all(|v| (v[0].powi(2) + v[1].powi(2) + v[2].powi(2)).sqrt() > 1.2), "{shots:?}");
        assert!(distance2(p.mobs[0].at, p.player.at) > 9.0);
    }
    #[test]
    fn fed_cows_have_a_calf_and_food_leads_them() {
        let mut p = Pen::new(&[(Species::Cow, [0.5, 64.0, 0.5]), (Species::Cow, [5.5, 64.0, 0.5])]);
        assert!(!p.mobs[0].feed(food("carrot")) && p.mobs[0].feed(food("wheat")) && p.mobs[1].feed(food("wheat")));
        p.run(300);
        assert_eq!(p.count(|e| matches!(e, Event::Baby { species: Species::Cow, .. })), 1);
        assert!(p.mobs.iter().all(|m| m.love == 0 && m.growth > 0), "both rest");
        p.player.holds = Some(food("wheat"));
        p.stand([p.mobs[0].at[0] + 7.0, 64.0, p.mobs[0].at[2]]);
        p.run(200);
        assert!(distance2(p.mobs[0].at, p.player.at) < 9.0);
    }
    #[test]
    fn a_hit_animal_runs_and_the_undead_burn_by_day() {
        let mut p = Pen::new(&[(Species::Sheep, [0.5, 64.0, 0.5]), (Species::Zombie, [30.5, 64.0, 0.5])]);
        p.stand([1.5, 64.0, 0.5]);
        let mut events = Vec::new();
        assert!(p.mobs[0].damage(2.0, Some(p.player.at), true, &mut events) && !p.mobs[0].damage(2.0, None, true, &mut events));
        p.run(60);
        assert!(distance2(p.mobs[0].at, p.player.at) > 9.0);
        p.run(900);
        assert!(!p.mobs[1].alive());
    }
}
