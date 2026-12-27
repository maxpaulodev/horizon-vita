//! What mobs want: `GoalSelector` and the goals of all of them, ported from Horizon's `mobs/goals.rs` and the files of
//! the mobs themselves. Those that the game gives a `Brain` have goals of the same effect here. `own` has the lists and
//! what only some want.
use super::{Dust, Event, Foe, Goes, Ill, Lying, Mob, Move, Prey, Seen, Shot, Class, Species, Who, distance2, facing, flag, path, toward, ways};
use crate::blocks::World;
use crate::items::Thing;
use path::Medium;
use std::f32::consts::{PI, TAU};

/// What a mob can know during its tick.
pub struct Cx<'a> {
    pub w: &'a dyn World,
    pub player: &'a Prey,
    pub others: &'a [Seen],
    pub lying: &'a [Lying],
    pub dark: u8,
    /// It rains enough to put out fires.
    pub rain: bool,
    pub thunder: bool,
    /// Ways that may still be looked for in this tick.
    pub paths: u32,
    /// The last mob the player struck, and the last that struck the player.
    pub quarry: Option<u32>,
    pub bane: Option<u32>,
    pub events: &'a mut Vec<Event>,
}
impl Cx<'_> {
    pub fn foe(&self, who: Who) -> Option<Foe> {
        match who {
            Who::Player => {
                let p = self.player;
                p.alive.then_some(Foe { who, at: p.at, eye: p.eye, width: 0.6, height: 1.8, velocity: p.velocity, wet: false })
            }
            Who::Mob(id) => self.others.iter().find(|o| o.id == id).map(|o| Foe { who, at: o.at, eye: [o.at[0], o.at[1] + o.eye as f64, o.at[2]], width: o.width, height: o.height, velocity: o.velocity, wet: o.wet }),
        }
    }
    /// The nearest other for which `is` holds, within `range`.
    fn nearest(&self, m: &Mob, range: f64, is: impl Fn(&Seen) -> bool) -> Option<&Seen> {
        let mut best: Option<(f64, &Seen)> = None;
        for o in self.others {
            let d = distance2(m.at, o.at);
            if o.id != m.id && d < range * range && best.is_none_or(|b| d < b.0) && is(o) {
                best = Some((d, o));
            }
        }
        best.map(|b| b.1)
    }
    pub fn day(&self) -> bool {
        self.dark < 4
    }
    fn block(&self, p: [i32; 3]) -> &str {
        self.w.info(p[0], p[1], p[2]).map_or("", |i| i.block.as_str())
    }
}

macro_rules! copy {
    () => {
        fn copy(&self) -> Box<dyn Goal> {
            Box::new(self.clone())
        }
    };
}
mod own;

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
    /// Whether it is a stroll of its own, so that it needs no other.
    fn strolls(&self) -> bool {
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

type Is = fn(&Mob, &Seen) -> bool;

impl Goals {
    fn add(&mut self, priority: i32, goal: impl Goal + 'static) {
        self.all.push(Held { priority, goal: Box::new(goal), running: false });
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
            if self.all[i].running {
                continue;
            }
            let flags = self.all[i].goal.flags();
            let bits = || (0..4).filter(move |b| flags >> b & 1 != 0);
            let free = bits().all(|b| self.locked[b].is_none_or(|j| self.all[i].priority < self.all[j].priority));
            if !free || !self.all[i].goal.can_use(m, cx) {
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

/// How good a place is to an animal or a monster: `getWalkTargetValue`.
fn worth(m: &Mob, cx: &Cx, p: [i32; 3]) -> f32 {
    let (sky, block) = cx.w.light(p[0], p[1], p[2]);
    let bright = sky.saturating_sub(cx.dark).max(block) as f32 / 15.0;
    let bright = bright / (4.0 - 3.0 * bright);
    if m.hostile() {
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

/// A place to swim or fly to: `BehaviorUtils.getRandomSwimmablePos`, `HoverRandomPos`.
fn through(m: &mut Mob, cx: &Cx, h: i32, v: i32, flee: Option<[f64; 3]>) -> Option<[f64; 3]> {
    let medium = m.medium();
    let from = m.at.map(|v| v.floor() as i32);
    (0..10).find_map(|_| {
        let d = [m.random.int(2 * h + 1) - h, m.random.int(2 * v + 1) - v, m.random.int(2 * h + 1) - h];
        if let Some(f) = flee
            && d[0] as f64 * (m.at[0] - f[0]) + d[2] as f64 * (m.at[2] - f[2]) < 0.0
        {
            return None;
        }
        let p = [from[0] + d[0], from[1] + d[1], from[2] + d[2]];
        let k = path::kind(cx.w, p[0], p[1], p[2]);
        let fits = match medium {
            Medium::Water => k == path::Kind::Water,
            Medium::Air => {
                // Not far above what is under it.
                matches!(k, path::Kind::Open | path::Kind::Walkable) && (1..7).any(|y| cx.w.info(p[0], p[1] - y, p[2]).is_some_and(|i| !i.boxes.is_empty() || i.fluid))
            }
            _ => matches!(k, path::Kind::Water | path::Kind::Walkable | path::Kind::WaterBorder),
        };
        fits.then(|| p.map(|v| v as f64 + 0.5))
    })
}
/// Where the nearest danger is: the player, if `shy` of them, or one of those that `is` tells.
fn danger(m: &Mob, cx: &Cx, range: f64, shy: bool, is: impl Fn(&Seen) -> bool) -> Option<[f64; 3]> {
    let p = cx.player;
    if shy && p.alive && p.hunted && distance2(m.at, p.at) < range * range {
        return Some(p.at);
    }
    cx.nearest(m, range, is).map(|s| s.at)
}
fn touches(m: &Mob, f: &Foe, reach: f64) -> bool {
    let r = m.width() as f64 / 2.0 + f.width as f64 / 2.0 + reach;
    (m.at[0] - f.at[0]).abs() < r && (m.at[2] - f.at[2]).abs() < r && m.at[1] < f.at[1] + f.height as f64 + reach.min(0.2) && f.at[1] < m.at[1] + m.height() as f64 + reach.min(0.2)
}
/// `Mob.doHurtTarget`: a blow with whatever comes with it.
pub(super) fn strike(m: &mut Mob, f: &Foe, cx: &mut Cx) {
    use Species as S;
    let ill = match m.species {
        S::CaveSpider => Some(Ill::Poison(140)),
        S::Husk => Some(Ill::Hunger(140)),
        S::Bee => Some(Ill::Poison(200)),
        S::Frostbite => Some(Ill::Freeze(140)),
        S::Zombie | S::ZombieVillager if m.fire > 0 && m.random.float() < 0.3 => Some(Ill::Fire(80)),
        _ => None,
    };
    let push = match m.species {
        S::Ravager => 1.5,
        S::Warden => 1.5,
        S::Goat => 1.0,
        _ => 0.0,
    };
    let damage = match m.species {
        S::IronGolem => m.might / 2.0 + m.random.int(m.might as i32) as f32,
        S::PolarBear | S::Wolf | S::Panda => m.might,
        _ => m.might,
    } * if m.ills.iter().any(|i| matches!(i, Ill::Weak(_))) { 0.4 } else { 1.0 };
    m.swing_arm();
    cx.events.push(Event::Hurt { who: f.who, damage, from: m.at, by: m.id, ill, push });
    let sound = match m.species {
        S::IronGolem => "entity.iron_golem.attack",
        S::Ravager => "entity.ravager.attack",
        S::PolarBear => "entity.polar_bear.warning",
        S::Fox => "entity.fox.bite",
        S::Panda => "entity.panda.bite",
        S::Bee => "entity.bee.sting",
        S::Dolphin => "entity.dolphin.attack",
        S::Axolotl => "entity.axolotl.attack",
        S::Warden => "entity.warden.attack_impact",
        S::Creaking => "entity.creaking.attack",
        S::Vex => "entity.vex.charge",
        S::Phantom => "entity.phantom.bite",
        _ => return,
    };
    m.say(sound, cx.events);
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
        // Those that strike back do not run while they have somebody to strike.
        if !m.frightened() || m.foe.is_some() {
            return false;
        }
        let from = m.struck.and_then(|s| cx.foe(s)).map(|f| f.at);
        let to = if matches!(m.medium(), Medium::Ground) { somewhere(m, cx, 5, 4, None).or_else(|| somewhere(m, cx, 8, 4, from)) } else { through(m, cx, 7, 4, from) };
        m.stop();
        to.is_some_and(|to| m.go_to(cx, to, 0, self.0))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav()
    }
}

#[derive(Clone, Debug)]
struct Stroll {
    speed: f32,
    every: i32,
}
impl Stroll {
    fn new(speed: f32, every: i32) -> Self {
        Self { speed, every }
    }
}
impl Goal for Stroll {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn strolls(&self) -> bool {
        true
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.random.int(reduced(self.every)) != 0 || m.is(flag::SIT | flag::SLEEP | flag::STILL) {
            return false;
        }
        let to = if m.wet { somewhere(m, cx, 15, 7, None) } else { somewhere(m, cx, 10, 7, None) };
        to.is_some_and(|to| m.go_to(cx, to, 0, self.speed))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav()
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
    }
}
/// `RandomSwimmingGoal`, and for those of both elements also along the shore.
#[derive(Clone, Debug)]
struct Paddle {
    speed: f32,
    every: i32,
}
impl Goal for Paddle {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.random.int(reduced(self.every)) != 0 {
            return false;
        }
        let to = if m.medium() == Medium::Both && !m.wet { somewhere(m, cx, 10, 7, None) } else { through(m, cx, 10, 7, None) };
        to.is_some_and(|to| m.go_to(cx, to, 0, self.speed))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav()
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
    }
}
/// `BeeWanderGoal`, `WaterAvoidingRandomFlyingGoal`.
#[derive(Clone, Debug)]
struct FlyAbout {
    speed: f32,
    every: i32,
}
impl Goal for FlyAbout {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.is(flag::SIT) || !m.idle_nav() || m.random.int(reduced(self.every)) != 0 {
            return false;
        }
        // Back towards home when it has strayed.
        let back = m.home.filter(|h| distance2(m.at, h.map(f64::from)) > 22.0 * 22.0);
        let to = match back {
            Some(h) => through(m, cx, 8, 6, Some(std::array::from_fn(|i| 2.0 * m.at[i] - h[i] as f64))),
            None => through(m, cx, 8, 4, None),
        };
        to.is_some_and(|to| m.go_to(cx, to, 1, self.speed))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav()
    }
}

#[derive(Clone, Debug)]
struct LookAtPlayer {
    range: f64,
    time: i32,
}
impl LookAtPlayer {
    fn new(range: f64) -> Self {
        Self { range, time: 0 }
    }
}
impl Goal for LookAtPlayer {
    copy!();
    fn flags(&self) -> u8 {
        LOOK
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.random.float() < 0.02 && cx.player.alive && distance2(m.at, cx.player.at) < self.range * self.range && cx.foe(Who::Player).is_some_and(|f| m.sees(cx.w, &f))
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
#[derive(Clone, Debug, Default)]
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
impl Tempt {
    fn new(speed: f32) -> Self {
        Self { speed, calm: 0 }
    }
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
        cx.player.alive && !m.is(flag::SIT) && cx.player.holds.is_some_and(|t| m.eats(t)) && distance2(m.at, cx.player.at) < 100.0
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
    speed: f32,
    partner: Option<u32>,
    time: i32,
}
impl Breed {
    fn new(speed: f32) -> Self {
        Self { speed, partner: None, time: 0 }
    }
}
/// Whether two can have young together: horses and donkeys have mules.
fn suits(a: Species, b: Species) -> bool {
    a == b || matches!((a, b), (Species::Horse, Species::Donkey) | (Species::Donkey, Species::Horse))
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
        self.partner = cx.nearest(m, 8.0, |o| suits(m.species, o.species) && o.in_love && !o.baby).map(|o| o.id);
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
        m.go_to(cx, p.at, 1, self.speed);
        self.time += 1;
        // The first of the pair to be done has the young; the other rests when the event is carried out.
        if self.time >= reduced(60) && distance2(m.at, p.at) < 9.0 + (m.width() as f64).powi(2) {
            match m.species {
                // These lay eggs and spawn instead.
                Species::Turtle | Species::Frog => m.set(flag::EGG, true),
                s => {
                    let species = if s != p.species { Species::Mule } else { s };
                    cx.events.push(Event::Baby { species, at: m.at, color: m.color, look: m.look, partner: p.id });
                }
            }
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
impl FollowParent {
    fn new(speed: f32) -> Self {
        Self { speed, parent: None, wait: 0 }
    }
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
        self.parent = cx.nearest(m, 10.0, |o| o.species == m.species && !o.baby).filter(|o| distance2(o.at, m.at) >= 9.0).map(|o| o.id);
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
                m.set(flag::SHORN, false);
                if m.baby() {
                    m.growth = (m.growth + 1200).min(0);
                }
            }
        }
    }
}

/// `AvoidEntityGoal`: away from what `what` finds, faster when that is close.
#[derive(Clone)]
struct Avoid {
    what: fn(&Mob, &Cx) -> Option<[f64; 3]>,
    walk: f32,
    run: f32,
    from: [f64; 3],
}
impl std::fmt::Debug for Avoid {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Avoid")
    }
}
impl Avoid {
    fn new(what: fn(&Mob, &Cx) -> Option<[f64; 3]>, walk: f32, run: f32) -> Self {
        Self { what, walk, run, from: [0.0; 3] }
    }
}
impl Goal for Avoid {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        // Those told to sit stay, and it need not be looked for every time.
        if m.is(flag::SIT) || m.random.int(3) != 0 {
            return false;
        }
        let Some(from) = (self.what)(m, cx) else { return false };
        self.from = from;
        let to = if m.medium() == Medium::Ground { somewhere(m, cx, 16, 7, Some(from)) } else { through(m, cx, 12, 5, Some(from)) };
        to.is_some_and(|to| distance2(from, to) > distance2(from, m.at) && m.go_to(cx, to, 0, self.walk))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav()
    }
    fn tick(&mut self, m: &mut Mob, _: &mut Cx) {
        m.nav.speed = if distance2(m.at, self.from) < 49.0 { self.run } else { self.walk };
    }
}

// Whom they are after.

/// `NearestAttackableTargetGoal`.
#[derive(Clone)]
struct Hunt {
    player: Option<fn(&Mob, &Cx) -> bool>,
    others: Option<Is>,
    every: i32,
    /// It looks from above, however far down.
    scan: bool,
    unseen: i32,
}
impl std::fmt::Debug for Hunt {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Hunt")
    }
}
impl Hunt {
    fn player() -> Self {
        Self { player: Some(|_, _| true), others: None, every: 10, scan: false, unseen: 0 }
    }
    fn of(is: Is, every: i32) -> Self {
        Self { player: None, others: Some(is), every, scan: false, unseen: 0 }
    }
}
impl Goal for Hunt {
    copy!();
    fn flags(&self) -> u8 {
        TARGET
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.random.int(reduced(self.every)) != 0 || m.is(flag::SIT | flag::SLEEP) {
            return false;
        }
        let range = m.kind().range as f64;
        if let Some(when) = self.player
            && cx.player.alive
            && cx.player.hunted
        {
            // A spider in the light minds its own business.
            let lit = matches!(m.species, Species::Spider | Species::CaveSpider) && {
                let e = m.eye().map(|v| v.floor() as i32);
                let (sky, block) = cx.w.light(e[0], e[1], e[2]);
                sky.saturating_sub(cx.dark).max(block) >= 12
            };
            let range = if cx.player.sneaks { range * 0.8 } else { range };
            let flat = (m.at[0] - cx.player.at[0]).powi(2) + (m.at[2] - cx.player.at[2]).powi(2);
            let near = if self.scan { flat < 32.0 * 32.0 && (m.at[1] - cx.player.at[1]).abs() < 64.0 } else { distance2(m.at, cx.player.at) < range * range };
            if near && !lit && when(m, cx) && cx.foe(Who::Player).is_some_and(|f| m.sees(cx.w, &f)) {
                m.foe = Some(Who::Player);
                return true;
            }
        }
        if let Some(is) = self.others
            && let Some(id) = cx.nearest(m, range, |o| is(m, o)).map(|o| o.id)
            && cx.foe(Who::Mob(id)).is_some_and(|f| m.sees(cx.w, &f))
        {
            m.foe = Some(Who::Mob(id));
            return true;
        }
        false
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        keeps(m, cx, &mut self.unseen, if self.scan { 80.0 } else { m.kind().range as f64 * 1.2 })
    }
    fn start(&mut self, _: &mut Mob, _: &mut Cx) {
        self.unseen = 0;
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.foe = None;
    }
}
/// `TargetGoal.canContinueToUse`: it gives up three seconds after losing sight.
fn keeps(m: &mut Mob, cx: &mut Cx, unseen: &mut i32, range: f64) -> bool {
    let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return false };
    if f.who == Who::Player && !cx.player.hunted || distance2(m.at, f.at) > range * range {
        return false;
    }
    *unseen = if m.sees(cx.w, &f) { 0 } else { *unseen + 1 };
    *unseen < reduced(60)
}
/// `HurtByTargetGoal`; the number is how far it calls others of its kind.
#[derive(Clone, Debug)]
struct Revenge(f64);
impl Goal for Revenge {
    copy!();
    fn flags(&self) -> u8 {
        TARGET
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let Some(who) = m.struck.take_if(|_| m.age - m.hurt_at < 100) else { return false };
        // Pandas are too gentle for it, all but the aggressive; so are young bears.
        if m.species == Species::Panda && m.look != 6 && m.random.int(2) == 0 || m.baby() && m.species == Species::PolarBear {
            return false;
        }
        let kin = matches!(who, Who::Mob(id) if cx.others.iter().any(|o| o.id == id && o.species == m.species));
        if kin || who == Who::Player && (!cx.player.hunted || m.is(flag::TAME)) || cx.foe(who).is_none() {
            return false;
        }
        m.foe = Some(who);
        if self.0 > 0.0 {
            cx.events.push(Event::Call { by: m.id, who, reach: self.0 });
        }
        true
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        // Whoever strikes it now counts more.
        if let Some(who) = m.struck.take()
            && cx.foe(who).is_some()
            && !(who == Who::Player && !cx.player.hunted)
        {
            m.foe = Some(who);
        }
        let mut never = -1000;
        keeps(m, cx, &mut never, m.kind().range as f64 * 1.5)
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        if matches!(m.species, Species::Wolf | Species::Bee | Species::PolarBear | Species::Enderman) {
            m.set(flag::ANGRY, true);
        }
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.foe = None;
        if m.species != Species::Enderman {
            m.set(flag::ANGRY, false);
        }
    }
}
/// `OwnerHurtByTargetGoal` and `OwnerHurtTargetGoal`: a tame wolf's foes are the player's.
#[derive(Clone, Debug)]
struct Guard;
impl Goal for Guard {
    copy!();
    fn flags(&self) -> u8 {
        TARGET
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if !m.is(flag::TAME) || m.is(flag::SIT) {
            return false;
        }
        let who = cx.bane.or(cx.quarry).filter(|id| cx.others.iter().any(|o| o.id == *id && !o.tame && !matches!(o.species, Species::Creeper)));
        m.foe = who.map(Who::Mob).or(m.foe);
        who.is_some()
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        !m.is(flag::SIT) && keeps(m, cx, &mut -1000, 32.0)
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.foe = None;
    }
}

// How they fight.

#[derive(Clone, Debug, Default)]
struct Melee {
    speed: f32,
    zombie: bool,
    bear: bool,
    /// Strikes when it is good and ready: golems and ravagers.
    slow: bool,
    again: i32,
    until: i32,
    arm: i32,
    at: [f64; 3],
}
impl Melee {
    fn new(speed: f32) -> Self {
        Self { speed, ..Default::default() }
    }
}
impl Goal for Melee {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.foe.is_some() && !m.is(flag::SIT | flag::STUNG | flag::SLEEP | flag::STILL) && !(m.species == Species::Creeper && m.swell_dir > 0)
    }
    fn start(&mut self, _: &mut Mob, _: &mut Cx) {
        (self.again, self.until, self.arm) = (0, 0, 0);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.raised = false;
        if self.bear {
            m.set(flag::DANCE, false);
        }
        m.stop();
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return };
        m.look_at(f.eye, 30.0, 30.0);
        self.again -= 1;
        let d = distance2(m.at, f.at);
        if self.again <= 0 && (distance2(self.at, f.at) >= 1.0 || m.idle_nav() || m.random.float() < 0.05) {
            self.at = f.at;
            self.again = 4 + m.random.int(7) + if d > 1024.0 { 10 } else if d > 256.0 { 5 } else { 0 };
            let asked = cx.paths;
            let to = if m.medium() == Medium::Air { [f.at[0], f.at[1] + f.height as f64 * 0.5, f.at[2]] } else { f.at };
            if !m.go_to(cx, to, 0, self.speed) {
                // Too late in the tick: at once next time. No way at all: not so soon.
                self.again = if asked == 0 { 1 } else { self.again + 15 };
            } else if m.nav.path.as_ref().is_some_and(|p| !p.reached) {
                self.again += 10;
            }
        }
        // The last stretch through water or air goes straight.
        if m.medium() != Medium::Ground && m.idle_nav() && d < 16.0 && (m.wet || m.medium() == Medium::Air) {
            m.moving = Move::To([f.at[0], f.at[1] + f.height as f64 * 0.3, f.at[2]]);
            m.speed = self.speed;
        }
        self.until = (self.until - 1).max(0);
        // `Mob.isWithinMeleeAttackRange`: its box grown by 0.83 across touches the other's.
        let near = touches(m, &f, if m.species == Species::Ravager { 0.6 } else { 0.83 });
        if near && self.until == 0 && m.might > 0.0 && m.sees(cx.w, &f) {
            self.until = if m.species == Species::Warden { 18 } else if self.slow && m.species == Species::Creaking { 40 } else { 20 };
            strike(m, &f, cx);
            if self.bear {
                m.set(flag::DANCE, false);
            }
        } else if self.bear && d < (m.width() as f64 + 3.0).powi(2) {
            // It rears before it strikes.
            m.set(flag::DANCE, self.until <= 10);
            if self.until == 10 {
                m.say("entity.polar_bear.warning", cx.events);
            }
        } else if self.bear {
            m.set(flag::DANCE, false);
        }
        if self.zombie {
            self.arm += 1;
            m.raised = self.arm >= 5 && self.until < 10;
        }
        if m.species == Species::Spider && f.who == Who::Player && !cx.player.hunted {
            m.foe = None;
        }
    }
}

/// `LeapAtTargetGoal`.
#[derive(Clone, Debug)]
struct Leap(f32);
impl Goal for Leap {
    copy!();
    fn flags(&self) -> u8 {
        JUMP | MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return false };
        self.leaps(m, &f)
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.on_ground
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return };
        let (x, z) = ((f.at[0] - m.at[0]) as f32, (f.at[2] - m.at[2]) as f32);
        let l = (x * x + z * z).sqrt().max(1e-4);
        m.velocity = [x / l * 0.4 + m.velocity[0] * 0.2, self.0, z / l * 0.4 + m.velocity[2] * 0.2];
        m.on_ground = false;
    }
}
impl Leap {
    fn leaps(&self, m: &mut Mob, f: &Foe) -> bool {
        m.on_ground && !m.is(flag::SIT) && (4.0..=16.0).contains(&distance2(m.at, f.at)) && m.random.int(reduced(5)) == 0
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
        m.swell_dir > 0 || m.foe.and_then(|w| cx.foe(w)).is_some_and(|f| distance2(m.at, f.at) < 9.0)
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
        let near = m.foe.and_then(|w| cx.foe(w)).is_some_and(|f| distance2(m.at, f.at) <= 49.0 && m.sees(cx.w, &f));
        m.swell_dir = if near { 1 } else { -1 };
    }
}

/// `RangedBowAttackGoal`: keeps its distance, circles, and shoots a drawn bow.
#[derive(Clone, Debug, Default)]
struct Bow {
    every: i32,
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
        m.foe.is_some()
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        *self = Self { strafe: -1, every: self.every, ..Self::default() };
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
        let Some(p) = m.foe.and_then(|w| cx.foe(w)) else { return };
        let d = distance2(m.at, p.at);
        let sees = m.sees(cx.w, &p);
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
            m.yaw = super::toward(m.yaw, facing(m.at, p.at).0, 30.0);
        }
        if m.drawing > 0 {
            m.drawing += 1;
            if !sees && self.seen < -60 {
                m.drawing = 0;
            } else if sees && m.drawing >= 20 {
                m.drawing = 0;
                self.wait = self.every * 2;
                shoot(m, &p, cx);
            }
        } else {
            self.wait -= 1;
            if self.wait <= 0 && self.seen >= -60 {
                m.drawing = 1;
            }
        }
    }
}
/// Sends something on its way as `Projectile.shoot` does; `up` is how much is added for the fall.
fn throw(m: &mut Mob, f: &Foe, at: f64, up: f64, power: f32, spread: f32, shot: Shot, damage: f32, cx: &mut Cx) {
    let from = [m.at[0], m.eye()[1] - 0.1, m.at[2]];
    let to = [f.at[0], f.at[1] + f.height as f64 * at, f.at[2]];
    let d: [f64; 3] = std::array::from_fn(|i| to[i] - from[i]);
    let flat = (d[0] * d[0] + d[2] * d[2]).sqrt();
    let d = [d[0], d[1] + flat * up, d[2]];
    let l = d.iter().map(|v| v * v).sum::<f64>().sqrt().max(1e-6);
    let velocity = std::array::from_fn(|i| ((d[i] / l) as f32 + m.random.triangle() * 0.0172 * spread) * power);
    cx.events.push(Event::Shoot { shot, from, velocity, by: m.id, damage });
}
/// `AbstractSkeleton.performRangedAttack`, on normal difficulty.
fn shoot(m: &mut Mob, f: &Foe, cx: &mut Cx) {
    let shot = match m.species {
        Species::Stray => Shot::Slow,
        Species::Bogged => Shot::Poison,
        Species::Parched => Shot::Weak,
        _ => Shot::Arrow,
    };
    throw(m, f, 1.0 / 3.0, 0.2, 1.6, 6.0, shot, 2.0, cx);
    m.say("entity.skeleton.shoot", cx.events);
}
fn spit(m: &mut Mob, f: &Foe, cx: &mut Cx) {
    throw(m, f, 1.0 / 3.0, 0.2, 1.5, 10.0, Shot::Spit, 1.0, cx);
    m.say("entity.llama.spit", cx.events);
}
fn ice(m: &mut Mob, f: &Foe, cx: &mut Cx) {
    throw(m, f, 1.0 / 3.0, 0.12, 1.6, 6.0, Shot::Ice, 1.0, cx);
    m.swing_arm();
    m.say("entity.frostbite.throw", cx.events);
}
fn trident(m: &mut Mob, f: &Foe, cx: &mut Cx) {
    throw(m, f, 1.0 / 3.0, 0.2, 1.6, 6.0, Shot::Trident, 8.0, cx);
    m.swing_arm();
    m.say("entity.drowned.shoot", cx.events);
}
/// `Witch.performRangedAttack`.
fn potion(m: &mut Mob, f: &Foe, cx: &mut Cx) {
    let d = distance2(m.at, f.at);
    let shot = if d >= 64.0 && m.random.int(3) != 0 { Shot::Potion(Ill::Slow(1800)) } else if m.random.int(4) == 0 { Shot::Potion(Ill::Poison(900)) } else if d <= 9.0 && m.random.float() < 0.25 { Shot::Potion(Ill::Weak(1800)) } else { Shot::Harm };
    throw(m, f, 0.6, 0.2, 0.75, 8.0, shot, 6.0, cx);
    m.say("entity.witch.throw", cx.events);
}
/// `RangedAttackGoal`.
#[derive(Clone)]
struct Ranged {
    speed: f32,
    least: i32,
    most: i32,
    range: f64,
    /// Whether it stands while it throws.
    stops: bool,
    shot: fn(&mut Mob, &Foe, &mut Cx),
    wait: i32,
    seen: i32,
}
impl std::fmt::Debug for Ranged {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Ranged")
    }
}
impl Ranged {
    fn new(speed: f32, least: i32, most: i32, range: f64, shot: fn(&mut Mob, &Foe, &mut Cx)) -> Self {
        Self { speed, least, most, range, stops: true, shot, wait: -1, seen: 0 }
    }
}
impl Goal for Ranged {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let armed = match m.species {
            Species::Drowned => m.holds("trident"),
            // Close by it strikes.
            Species::Frostbite => m.is(flag::DANCE) && m.foe.and_then(|w| cx.foe(w)).is_some_and(|f| (16.0..256.0).contains(&distance2(m.at, f.at))),
            _ => true,
        };
        armed && m.foe.is_some() && !m.is(flag::EATS)
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        (self.wait, self.seen, m.raised) = (-1, 0, false);
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return };
        let d = distance2(m.at, f.at);
        let sees = m.sees(cx.w, &f);
        self.seen = if sees { self.seen + 1 } else { 0 };
        m.raised = m.species == Species::Drowned;
        if d <= self.range * self.range && self.seen >= 5 && self.stops {
            m.stop();
        } else {
            m.go_to(cx, f.at, 1, self.speed);
        }
        m.look_at(f.eye, 30.0, 30.0);
        self.wait -= 1;
        let far = (d.sqrt() / self.range) as f32;
        let next = (self.least as f32 + far * (self.most - self.least) as f32) as i32;
        if self.wait == 0 {
            if sees && far <= 1.0 {
                (self.shot)(m, &f, cx);
            }
            self.wait = next.max(5);
        } else if self.wait < 0 {
            self.wait = next.max(5);
        }
    }
}
/// `RangedCrossbowAttackGoal`: winds the crossbow, then walks and shoots.
#[derive(Clone, Debug)]
struct Crossbow {
    wait: i32,
    seen: i32,
}
impl Goal for Crossbow {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.foe.is_some()
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::CHARGE, false);
        (m.drawing, self.seen) = (0, 0);
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return };
        let d = distance2(m.at, f.at);
        let sees = m.sees(cx.w, &f);
        self.seen = if sees { self.seen.max(0) + 1 } else { self.seen.min(0) - 1 };
        m.look_at(f.eye, 30.0, 30.0);
        if d > 64.0 || self.seen < 5 {
            m.go_to(cx, f.at, 1, if m.is(flag::CHARGE) { 0.5 } else { 1.0 });
        } else {
            m.stop();
        }
        if m.is(flag::CHARGE) {
            m.drawing += 1;
            if m.drawing == 5 {
                m.say("item.crossbow.loading_middle", cx.events);
            }
            if m.drawing >= 25 {
                m.set(flag::CHARGE, false);
                m.say("item.crossbow.loading_end", cx.events);
                self.wait = 20 + m.random.int(20);
            }
        } else if m.drawing >= 25 {
            self.wait -= 1;
            if self.wait <= 0 && sees {
                m.drawing = 0;
                throw(m, &f, 1.0 / 3.0, 0.2, 1.6, 6.0, Shot::Arrow, 2.0, cx);
                m.say("item.crossbow.shoot", cx.events);
            }
        } else if self.seen > 0 {
            m.set(flag::CHARGE, true);
            m.drawing = 1;
        }
    }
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
        if m.foe.is_some() || !cx.day() || m.fire <= 0 {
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
            let mut p = Self { w: Field::new(), mobs, player: Prey { at: [100.0, 64.0, 100.0], eye: [100.0, 65.6, 100.0], alive: true, hunted: true, holds: None, sneaks: false, velocity: [0.0; 3], sight: [0.0, 0.0, 1.0] }, dark: 0, events: Vec::new() };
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
                    self.mobs[i].tick(&mut Cx { w: &self.w, player: &self.player, others: &seen, lying: &[], dark: self.dark, rain: false, thunder: false, paths: 9, quarry: None, bane: None, events: &mut self.events });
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
    /// Out of a house of one room by its only door, which is shut again after him.
    #[test]
    fn a_villager_goes_out_by_the_door() {
        let mut p = Pen::new(&[(Species::Villager, [2.5, 64.0, 2.5])]);
        for (a, y) in (0..=4).flat_map(|a| (64..67).map(move |y| (a, y))) {
            for at in [[a, y, 0], [a, y, 4], [0, y, a], [4, y, a]] {
                p.w.put(at, "stone");
            }
        }
        let door = |half: &str, open: bool| format!("oak_door[facing=south,half={half},hinge=left,open={open}]");
        p.w.put([2, 64, 4], &door("lower", false));
        p.w.put([2, 65, 4], &door("upper", false));
        let mut opened = false;
        for _ in 0..6000 {
            p.run(1);
            let events = std::mem::take(&mut p.events);
            for e in events {
                if let Event::Put { at, name, .. } = e {
                    opened |= name.ends_with("open=true]");
                    p.w.put(at, &name);
                }
            }
            let [x, _, z] = p.mobs[0].at;
            let shut = p.w.set[&[2, 64, 4]] == p.w.id(&door("lower", false));
            if opened && shut && (z > 6.0 || x.abs() > 6.0) {
                return;
            }
        }
        panic!("opened {opened}, now at {:?}", p.mobs[0].at);
    }
    #[test]
    fn a_creative_player_is_left_alone() {
        let mut p = Pen::new(&[(Species::Zombie, [0.5, 64.0, 0.5]), (Species::Creeper, [2.5, 64.0, 0.5])]);
        p.dark = 11;
        p.player.hunted = false;
        p.stand([4.5, 64.0, 0.5]);
        p.run(300);
        assert_eq!(p.count(|e| !matches!(e, Event::Sound { .. })), 0);
    }
    #[test]
    fn a_creeper_bursts_beside_its_prey() {
        let mut p = Pen::new(&[(Species::Creeper, [0.5, 64.0, 0.5])]);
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
        assert!(p.mobs[0].damage(2.0, Some(p.player.at), Some(Who::Player), &mut events) && !p.mobs[0].damage(2.0, None, Some(Who::Player), &mut events));
        p.run(60);
        assert!(distance2(p.mobs[0].at, p.player.at) > 9.0);
        p.run(900);
        assert!(!p.mobs[1].alive());
    }
    /// Whatever is out for the player gets at somebody eight blocks away, each in its own way.
    #[test]
    fn every_monster_does_harm_and_no_animal_does() {
        let water = |p: &mut Pen| {
            for (x, y, z) in (-14..14).flat_map(|x| (64..70).flat_map(move |y| (-14..14).map(move |z| (x, y, z)))) {
                p.w.put([x, y, z], "water[level=0]");
            }
        };
        for s in Species::ALL {
            let mut p = Pen::new(&[(s, [0.5, 64.0, 0.5])]);
            if matches!(s.kind().goes, Goes::Fish | Goes::Squid | Goes::Swim | Goes::Guard) || s == Species::Drowned {
                water(&mut p);
            }
            crate::mobs::finish(&mut p.mobs[0], &crate::mobs::Place { biome: "forest" }, None);
            p.mobs[0].growth = 0;
            (p.dark, p.w.sky) = (11, 0);
            // They run about, look at it, and look away.
            p.stand([8.5, 64.0, 0.5]);
            (p.player.sight, p.player.velocity) = ([-1.0, 0.1, 0.0], [0.2, 0.0, 0.1]);
            p.run(40);
            p.player.sight = [1.0, 0.0, 0.0];
            p.run(900);
            let harm = p.count(|e| matches!(e, Event::Hurt { who: Who::Player, damage, .. } if *damage > 0.0) || matches!(e, Event::Shoot { .. } | Event::Explode { .. } | Event::Fangs { .. }));
            // A small slime only bumps, and a cube of sulfur does nothing at all.
            let wild = s.kind().class == Class::Monster && s != Species::SulfurCube && !(s == Species::Slime && p.mobs[0].size == 1) && !matches!(s, Species::SkeletonHorse | Species::ZombieHorse);
            assert_eq!(harm > 0, wild, "{s:?} at {:?}: {harm}", p.mobs[0].at);
        }
    }
    /// All of them, on land and in water, by day and by night, with somebody near to hunt.
    #[test]
    fn every_kind_lives_a_minute_without_going_astray() {
        for (s, wet) in Species::ALL.into_iter().flat_map(|s| [(s, false), (s, true)]) {
            let mut p = Pen::new(&[(s, [0.5, if wet { 66.0 } else { 64.0 }, 0.5]), (s, [3.5, if wet { 66.0 } else { 64.0 }, 1.5])]);
            if wet {
                for (x, y, z) in (-14..14).flat_map(|x| (64..70).flat_map(move |y| (-14..14).map(move |z| (x, y, z)))) {
                    p.w.put([x, y, z], "water[level=0]");
                }
            }
            for i in 0..2 {
                crate::mobs::finish(&mut p.mobs[i], &crate::mobs::Place { biome: "forest" }, None);
            }
            p.mobs[1].flags |= flag::TAME;
            p.stand([8.5, 64.0, 0.5]);
            p.run(600);
            p.dark = 11;
            p.w.sky = 0;
            p.run(600);
            for m in &p.mobs {
                let ok = m.at.iter().all(|v| v.is_finite()) && m.at[1] > 63.9 && m.at[1] < 130.0 && m.at[0].hypot(m.at[2]) < 120.0;
                assert!(ok && m.velocity.iter().all(|v| v.abs() < 4.0), "{s:?} in water {wet}: at {:?} with {:?}", m.at, m.velocity);
                assert!(m.shown(0.5).v.iter().all(|v| v.is_finite()), "{s:?}");
            }
        }
    }
}
