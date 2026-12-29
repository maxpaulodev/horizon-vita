//! What mobs want: `GoalSelector` and the goals of all of them, ported from Horizon's `mobs/goals.rs` and the files of
//! the mobs themselves. Those that the game gives a `Brain` have goals of the same effect here. `own` has the lists and
//! what only some want.
use crate::math::Vec3;
use super::{Bit, Event, Foe, Ill, Lying, Mob, Move, Prey, Seen, Shot, Species, Who, distance2, facing, flag, path, ways};
use crate::blocks::World;
use crate::effects;
use crate::items::Thing;
use path::Medium;
use std::f32::consts::{PI, TAU};

/// What a mob can know during its tick.
pub struct Cx<'a> {
    pub w: &'a dyn World,
    pub player: &'a Prey<'a>,
    pub others: &'a [Seen],
    pub lying: &'a [Lying<'a>],
    pub dark: u8,
    /// It rains enough to put out fires.
    pub rain: bool,
    pub thunder: bool,
    /// Ways that may still be looked for in this tick.
    pub paths: u32,
    /// The last mob the player struck, and the last that struck the player.
    /// Each with when that was.
    pub quarry: Option<(u32, u32)>,
    pub bane: Option<(u32, u32)>,
    /// The hives about, and how many bees are in each.
    pub hives: &'a [([i32; 3], u8)],
    /// Beds, bells and workplaces about.
    pub sites: &'a [([i32; 3], Site)],
    /// The time of day.
    pub time: u32,
    /// Where something happened that can be felt.
    pub noises: &'a [[f64; 3]],
    pub events: &'a mut Vec<Event>,
}
impl Cx<'_> {
    pub fn foe(&self, who: Who) -> Option<Foe> {
        match who {
            Who::Player => {
                let p = self.player;
                p.alive.then_some(Foe { who, at: p.at, eye: p.eye, width: 0.6, height: 1.8, velocity: p.velocity, wet: p.wet })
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
    pub(super) fn block(&self, p: [i32; 3]) -> &str {
        self.w.info(p[0], p[1], p[2]).map_or("", |i| i.block)
    }
}

macro_rules! copy {
    () => {
        fn copy(&self) -> Box<dyn Goal> {
            Box::new(self.clone())
        }
    };
}
mod deep;
pub(super) mod minds;
mod own;
mod village;
mod villager;
pub(super) use deep::{disturb, enrage};
pub(super) use own::frightens;
pub use village::Site;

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
    /// It swims at the surface.
    fn floats(&self) -> bool {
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
    floats: bool,
    locked: [Option<usize>; 4],
}

type Is = fn(&Mob, &Seen) -> bool;

impl Goals {
    fn add(&mut self, priority: i32, goal: impl Goal + 'static) {
        self.floats |= goal.floats();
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
    /// `NodeEvaluator.canFloat`.
    pub fn floats(&self) -> bool {
        self.floats
    }
    pub fn tick_running(&mut self, m: &mut Mob, cx: &mut Cx, all: bool) {
        for g in self.all.iter_mut().filter(|g| g.running) {
            if all || g.goal.every_tick() {
                g.goal.tick(m, cx);
            }
        }
    }
}

/// How good a place is to it: `getWalkTargetValue`.
fn worth(m: &Mob, cx: &Cx, p: [i32; 3]) -> f32 {
    use Species as S;
    let below = |names: &[&str]| names.contains(&cx.block([p[0], p[1] - 1, p[2]]));
    let water = || cx.w.info(p[0], p[1], p[2]).is_some_and(|i| i.fluid && !i.lava);
    let light = || {
        let (sky, block) = cx.w.light(p[0], p[1], p[2]);
        let bright = sky.saturating_sub(cx.dark).max(block) as f32 / 15.0;
        bright / (4.0 - 3.0 * bright) - 0.5
    };
    match m.species {
        S::Villager | S::WanderingTrader | S::IronGolem | S::Enderman | S::Axolotl | S::Nautilus | S::ZombieNautilus | S::Allay | S::Dolphin => 0.0,
        S::Bee => if cx.w.block(p[0], p[1], p[2]) == Some(0) { 10.0 } else { 0.0 },
        S::Mooshroom => if below(&["mycelium"]) { 10.0 } else { light() },
        S::Turtle => if !m.is(flag::HOMING) && water() || below(&["sand", "red_sand", "suspicious_sand"]) { 10.0 } else { light() },
        S::Silverfish if own::infests(cx.block([p[0], p[1] - 1, p[2]])) => 10.0,
        S::Guardian | S::ElderGuardian if water() => 10.0 + light(),
        _ if m.hostile() => -light(),
        _ if cx.w.block(p[0], p[1] - 1, p[2]) == Some(cx.w.blocks().grass) => 10.0,
        _ => light(),
    }
}
/// `PathNavigation.isStableDestination`: a whole block is under it.
fn stable(cx: &Cx, p: [i32; 3]) -> bool {
    cx.w.info(p[0], p[1] - 1, p[2]).is_some_and(|i| i.opaque)
}
/// `RandomPos.moveUpOutOfSolid`.
fn rise(cx: &Cx, p: &mut [i32; 3]) {
    while p[1] < cx.w.heights().1 && cx.w.info(p[0], p[1], p[2]).is_some_and(|i| !i.fluid && !i.boxes.is_empty() && i.kind != crate::blocks::Kind::Carpet) {
        p[1] += 1;
    }
}
/// `LandRandomPos` and its kin: the best of ten places within `h` and `v` blocks, in the half away from `flee`.
fn somewhere(m: &mut Mob, cx: &Cx, h: i32, v: i32, flee: Option<[f64; 3]>) -> Option<[f64; 3]> {
    if let Some(f) = flee {
        let to = std::array::from_fn(|i| 2.0 * m.at[i] - f[i]);
        return ahead_to(m, cx, h, v, to, PI / 2.0);
    }
    somewhere_by(m, cx, h, v, |m, p| worth(m, cx, p))
}
/// `LandRandomPos.getPos` with a weight of its own; what weighs nothing at all (`f32::NEG_INFINITY`) is not taken.
fn somewhere_by(m: &mut Mob, cx: &Cx, h: i32, v: i32, weight: impl Fn(&Mob, [i32; 3]) -> f32) -> Option<[f64; 3]> {
    let costs = m.costs();
    let mut best: Option<(f32, [i32; 3])> = None;
    for _ in 0..10 {
        let d = [m.random.int(2 * h + 1) - h, m.random.int(2 * v + 1) - v, m.random.int(2 * h + 1) - h];
        let mut p: [i32; 3] = std::array::from_fn(|i| m.at[i].floor() as i32 + d[i]);
        if !stable(cx, p) {
            continue;
        }
        rise(cx, &mut p);
        let k = path::kind(cx.w, p[0], p[1], p[2]);
        if k == path::Kind::Water || costs.of(k) != 0.0 {
            continue;
        }
        let w = weight(m, p);
        if w > best.map_or(f32::NEG_INFINITY, |b| b.0) {
            best = Some((w, p));
        }
    }
    best.map(|(_, p)| [p[0] as f64 + 0.5, p[1] as f64, p[2] as f64 + 0.5])
}

/// `RandomPos.getPosTowards`: some place within `h` and `v` blocks, no more than `cone` off the way to `to`.
fn ahead_to(m: &mut Mob, cx: &Cx, h: i32, v: i32, to: [f64; 3], cone: f32) -> Option<[f64; 3]> {
    let (medium, costs) = (m.medium(), m.costs());
    let from = m.at.map(|v| v.floor() as i32);
    let way = ((to[2] - m.at[2]) as f32).atan2((to[0] - m.at[0]) as f32);
    let mut best: Option<(f32, [i32; 3])> = None;
    for _ in 0..10 {
        let a = way + (2.0 * m.random.float() - 1.0) * cone;
        let far = m.random.float().sqrt() * std::f32::consts::SQRT_2 * h as f32;
        let (x, z) = (far * a.cos(), far * a.sin());
        if x.abs() > h as f32 || z.abs() > h as f32 {
            continue;
        }
        let mut p = [from[0] + x.floor() as i32, from[1] + m.random.int(2 * v + 1) - v, from[2] + z.floor() as i32];
        if medium == Medium::Ground {
            if !stable(cx, p) {
                continue;
            }
            rise(cx, &mut p);
        }
        let fits = match (medium, path::kind(cx.w, p[0], p[1], p[2])) {
            (Medium::Ground, k) => k != path::Kind::Water && costs.of(k) == 0.0,
            (Medium::Both, path::Kind::Walkable) | (Medium::Water | Medium::Both, path::Kind::Water) | (Medium::Air, path::Kind::Open | path::Kind::Walkable) => true,
            (Medium::Both, path::Kind::WaterBorder) => true,
            _ => false,
        };
        if fits {
            let w = worth(m, cx, p);
            if best.is_none_or(|b| w > b.0) {
                best = Some((w, p));
            }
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
///
/// `AvoidEntityGoal` looks three blocks up and down, and only at what it can see.
fn danger(m: &Mob, cx: &Cx, range: f64, shy: bool, is: impl Fn(&Seen) -> bool) -> Option<[f64; 3]> {
    let p = cx.player;
    if shy && p.hunted && by_player(m, cx, range).is_some() {
        return Some(p.at);
    }
    let level = |at: [f64; 3], tall: f32| at[1] < m.at[1] + m.height() as f64 + 3.0 && at[1] + tall as f64 > m.at[1] - 3.0;
    cx.nearest(m, range, |s| level(s.at, s.height) && is(s) && crate::blocks::clear(cx.w, m.eye(), [s.at[0], s.at[1] + s.eye as f64, s.at[2]])).map(|s| s.at)
}
/// The same for a player of any mode.
fn by_player(m: &Mob, cx: &Cx, range: f64) -> Option<[f64; 3]> {
    let p = cx.player;
    let range = (range * p.seen_by(m.species)).max(2.0);
    let level = p.at[1] < m.at[1] + m.height() as f64 + 3.0 && p.at[1] + 1.8 > m.at[1] - 3.0;
    (p.alive && level && distance2(m.at, p.at) < range * range && crate::blocks::clear(cx.w, m.eye(), p.eye)).then_some(p.at)
}
/// Whether its box, grown by `flat` across, touches the other's.
fn touches(m: &Mob, f: &Foe, flat: f64) -> bool {
    let r = m.width() as f64 / 2.0 + f.width as f64 / 2.0 + flat;
    (m.at[0] - f.at[0]).abs() < r && (m.at[2] - f.at[2]).abs() < r && m.at[1] < f.at[1] + f.height as f64 && f.at[1] < m.at[1] + m.height() as f64
}
/// `Mob.isWithinMeleeAttackRange`: 0.83 across, and as high as it is.
fn in_reach(m: &Mob, f: &Foe) -> bool {
    touches(m, f, if m.species == Species::Ravager { 0.778 } else { 0.828 })
}
/// `Mob.doHurtTarget`: a blow with whatever comes with it. Difficulty is normal, in a world that is still new.
pub(super) fn strike(m: &mut Mob, f: &Foe, cx: &mut Cx) {
    use Species as S;
    let ill = match m.species {
        S::CaveSpider => Some(Ill::new(effects::POISON, 140)),
        S::Husk if m.held.is_none() => Some(Ill::new(effects::HUNGER, 140)),
        S::Bee => Some(Ill::new(effects::POISON, 200)),
        S::Frostbite => Some(Ill::new(effects::FREEZING, 60)),
        S::Zombie | S::ZombieVillager | S::Drowned if m.fire > 0 && m.held.is_none() && m.random.float() < 0.45 => Some(Ill::Fire(40)),
        _ => None,
    };
    let push = if matches!(m.species, S::Ravager | S::Warden) { 0.75 } else { 0.0 };
    let might = (m.might + m.ills.might()).max(0.0);
    let damage = if m.species == S::IronGolem { might / 2.0 + m.random.int((might as i32).max(1)) as f32 } else { might };
    m.set(flag::BIT, true);
    cx.events.push(Event::Hurt { who: f.who, damage, from: m.at, by: m.id, ill, push });
    let sound = match m.species {
        S::IronGolem => "entity.iron_golem.attack",
        S::Ravager => "entity.ravager.attack",
        S::Fox => "entity.fox.bite",
        S::Panda => "entity.panda.bite",
        S::Bee => "entity.bee.sting",
        S::Dolphin => "entity.dolphin.attack",
        S::Axolotl => "entity.axolotl.attack",
        S::Warden => "entity.warden.attack_impact",
        S::Creaking => "entity.creaking.attack",
        S::Phantom => "entity.phantom.bite",
        _ => return,
    };
    m.say(sound, cx.events);
}

/// `HoverRandomPos`: a little over the ground, or over the water.
fn low_over(m: &mut Mob, cx: &Cx, h: i32, v: i32, towards: [f64; 3]) -> Option<[f64; 3]> {
    let p = ahead_to(m, cx, h, v, towards, PI / 2.0)?;
    let up = 1 + m.random.int(3);
    let mut q = p.map(|v| v.floor() as i32);
    while cx.w.block(q[0], q[1] - 1, q[2]) == Some(0) && q[1] > p[1] as i32 - 2 * v {
        q[1] -= 1;
    }
    (0..up).for_each(|_| q[1] += (cx.w.block(q[0], q[1] + 1, q[2]) == Some(0)) as i32);
    (cx.w.block(q[0], q[1], q[2]) == Some(0)).then(|| q.map(|v| v as f64 + 0.5))
}

#[derive(Clone, Debug)]
struct Float;
impl Goal for Float {
    copy!();
    fn flags(&self) -> u8 {
        JUMP
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.wet || m.lava > 0.0
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn floats(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, _: &mut Cx) {
        if m.random.float() < 0.8 {
            m.jump = true;
        }
    }
}

/// `PanicGoal`, and `AnimalPanic` of those with a brain, who do not calm down for five or six seconds.
#[derive(Clone, Debug)]
struct Panic {
    speed: f32,
    /// Only for what the place does to it, not for blows.
    place: bool,
    lasts: bool,
    until: i32,
    /// How far it looks for water, burning or not.
    water: i32,
}
impl Panic {
    fn new(speed: f32) -> Self {
        Self { speed, place: false, lasts: false, until: 0, water: 0 }
    }
    fn of_place(speed: f32) -> Self {
        Self { place: true, ..Self::new(speed) }
    }
    fn lasting(speed: f32) -> Self {
        Self { lasts: true, ..Self::new(speed) }
    }
    fn run(&self, m: &mut Mob, cx: &mut Cx) -> bool {
        let to = if self.water > 0 { water_near(m, cx, self.water) } else if m.fire > 0 { water_near(m, cx, 5) } else { None };
        let to = to.or_else(|| if m.medium() == Medium::Ground || m.medium() == Medium::Both && !m.wet { somewhere(m, cx, 5, 4, None) } else { through(m, cx, 5, 4, None) });
        m.stop();
        to.is_some_and(|to| m.go_to(cx, to, 0, self.speed))
    }
}
/// `PanicGoal.lookForWater`.
fn water_near(m: &Mob, cx: &Cx, r: i32) -> Option<[f64; 3]> {
    let p = m.at.map(|v| v.floor() as i32);
    let places = (-1..=1i32).flat_map(|y| (-r..=r).flat_map(move |x| (-r..=r).map(move |z| [x, y, z])));
    let near = places.filter(|d| cx.w.info(p[0] + d[0], p[1] + d[1], p[2] + d[2]).is_some_and(|i| i.fluid && !i.lava)).min_by_key(|d| d[0].abs() + d[1].abs() + d[2].abs());
    near.map(|d| [(p[0] + d[0]) as f64 + 0.5, (p[1] + d[1]) as f64, (p[2] + d[2]) as f64 + 0.5])
}
impl Goal for Panic {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.frightened() && (!self.place || m.baby() && m.species == Species::PolarBear || m.fright.1) && self.run(m, cx)
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        self.until = m.age + 100 + m.random.int(20);
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav() || self.lasts && m.age < self.until
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        if self.lasts && m.idle_nav() {
            self.run(m, cx);
        }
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
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        // Far from everybody it stays where it is.
        // A turtle does so on land, when it has nothing else to do.
        if m.idle >= 100 || m.random.int(reduced(self.every)) != 0 || m.species == Species::Turtle && (m.wet || m.is(flag::HOMING | flag::EGG)) {
            return false;
        }
        let to = if m.wet { somewhere(m, cx, 15, 7, None).or_else(|| through(m, cx, 10, 7, None)) } else { somewhere(m, cx, 10, 7, None) };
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
        // Fish that follow another swim as it does; a guardian that has been struck does not stay.
        let stirred = matches!(m.species, Species::Guardian | Species::ElderGuardian) && (m.hurt > 8 || std::mem::take(&mut m.count[1]) > 0);
        if !stirred && (m.idle >= 100 || m.random.int(reduced(self.every)) != 0) || m.leader.is_some() {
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
        if m.random.int(reduced(self.every)) != 0 || cx.paths == 0 {
            return false;
        }
        if m.species == Species::Parrot {
            // `Parrot.ParrotWanderGoal`: from tree to tree.
            if m.idle >= 100 {
                return false;
            }
            let to = if m.wet { somewhere(m, cx, 15, 15, None) } else if m.random.float() >= 0.001 { own::perch(m, cx) } else { None };
            let to = to.or_else(|| through(m, cx, 8, 7, None));
            return to.is_some_and(|to| m.go_to(cx, to, 0, self.speed));
        }
        if !m.idle_nav() {
            return false;
        }
        // `Bee.BeeWanderGoal`: back towards the hive when it has strayed, and else the way it looks.
        let back = m.home.filter(|h| distance2(m.at, h.map(f64::from)) > 24.0 * 24.0);
        let (s, c) = m.yaw.to_radians().sin_cos();
        let towards = back.map_or([m.at[0] - s as f64 * 8.0, m.at[1], m.at[2] + c as f64 * 8.0], |h| h.map(|v| v as f64 + 0.5));
        let to = low_over(m, cx, 8, 7, towards).or_else(|| ahead_to(m, cx, 8, 4, towards, PI / 2.0));
        to.is_some_and(|to| m.go_to(cx, to, 1, self.speed))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav()
    }
}

/// `LookAtPlayerGoal`: now and then it looks at the player, or at another one.
#[derive(Clone)]
struct LookAt {
    range: f64,
    chance: f32,
    others: Option<Is>,
    /// `InteractGoal`: it stands still meanwhile.
    stands: bool,
    who: Who,
    time: i32,
}
impl std::fmt::Debug for LookAt {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "LookAt")
    }
}
impl LookAt {
    fn player(range: f64) -> Self {
        Self { range, chance: 0.02, others: None, stands: false, who: Who::Player, time: 0 }
    }
    fn others(range: f64, is: Is) -> Self {
        Self { others: Some(is), ..Self::player(range) }
    }
}
impl Goal for LookAt {
    copy!();
    fn flags(&self) -> u8 {
        if self.stands { LOOK | MOVE } else { LOOK }
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.random.float() >= self.chance {
            return false;
        }
        let who = match self.others {
            None => Some(Who::Player).filter(|_| cx.player.alive && distance2(m.at, cx.player.at) <= self.range * self.range),
            Some(is) => cx.nearest(m, self.range, |o| is(m, o) && (o.at[1] - m.at[1]).abs() < 4.0).map(|o| Who::Mob(o.id)),
        };
        let Some(f) = who.and_then(|w| cx.foe(w)).filter(|f| crate::blocks::clear(cx.w, m.eye(), f.eye)) else { return false };
        self.who = f.who;
        true
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.time > 0 && cx.foe(self.who).is_some_and(|f| distance2(m.at, f.at) <= self.range * self.range)
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        self.time = reduced(40 + m.random.int(40));
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        if let Some(f) = cx.foe(self.who) {
            m.look_at(f.eye, 10.0, 40.0);
        }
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

/// `TemptGoal`: follows a player who holds its food.
#[derive(Clone, Debug)]
struct Tempt {
    speed: f32,
    calm: i32,
    /// Cats and ocelots are frightened off by one who moves close to them.
    shy: bool,
    /// The player's place and sight when it last looked, and whether a cat trusts them for now.
    last: ([f64; 3], Vec3),
    trusts: bool,
}
impl Tempt {
    fn new(speed: f32) -> Self {
        Self { speed, calm: 0, shy: false, last: ([0.0; 3], [0.0; 3]), trusts: false }
    }
    fn shy(speed: f32) -> Self {
        Self { shy: true, ..Self::new(speed) }
    }
    fn follows(m: &Mob, cx: &Cx) -> bool {
        cx.player.alive && cx.player.holds.is_some_and(|t| tempts(m, t.name)) && distance2(m.at, cx.player.at) <= 100.0 && !(m.species == Species::Cat && m.is(flag::TAME))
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
        Self::follows(m, cx)
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if self.shy && !self.trusts && !m.is(flag::TAME) {
            let p = cx.player;
            if distance2(m.at, p.at) < 36.0 {
                // A twentieth of a turn is too much.
                let turned = (0..3).map(|i| self.last.1[i] * p.sight[i]).sum::<f32>() < 0.9962;
                if distance2(p.at, self.last.0) > 0.01 || turned {
                    return false;
                }
            } else {
                self.last.0 = p.at;
            }
            self.last.1 = p.sight;
        }
        Self::follows(m, cx)
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.last = (cx.player.at, cx.player.sight);
        m.set(flag::TEMPTED, true);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
        m.set(flag::TEMPTED, false);
        self.calm = reduced(100);
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        if m.species == Species::Cat {
            // `Cat.CatTemptGoal`.
            if !self.trusts && m.random.int(reduced(600)) == 0 {
                self.trusts = true;
            } else if m.random.int(reduced(500)) == 0 {
                self.trusts = false;
            }
        }
        m.look_at(cx.player.eye, 95.0, 40.0);
        // `FollowTemptation`'s distances, and how fast an axolotl gets on out of the water.
        let near: f64 = match (m.species, m.baby()) {
            (Species::Camel | Species::Nautilus | Species::ZombieNautilus, false) => 3.5,
            (Species::Armadillo, small) => if small { 1.0 } else { 2.0 },
            _ => 2.5,
        };
        if distance2(m.at, cx.player.at) < near * near {
            m.stop();
        } else {
            m.go_to(cx, cx.player.at, 1, if m.species == Species::Axolotl && !m.wet { 0.15 } else { self.speed });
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
        // One that carries eggs, a wolf that sits and those that run for their lives have other things in mind.
        self.partner = cx.nearest(m, 8.0, |o| suits(m.species, o.species) && o.in_love && !o.panics && !(o.sits && o.species == Species::Wolf)).map(|o| o.id);
        self.partner.is_some() && !(m.species == Species::Turtle && m.is(flag::EGG)) && own::content(m, cx)
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.love > 0 && self.time < 60 && cx.others.iter().any(|o| Some(o.id) == self.partner && o.in_love && !o.panics)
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
        if self.time >= reduced(60) && distance2(m.at, p.at) < 9.0 {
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
        self.parent = cx.nearest(m, 14.0, |o| o.species == m.species && !o.baby && (o.at[0] - m.at[0]).abs() < 8.8 && (o.at[2] - m.at[2]).abs() < 8.8 && (o.at[1] - m.at[1]).abs() < 5.0).filter(|o| distance2(o.at, m.at) >= 9.0).map(|o| o.id);
        self.parent.is_some()
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.baby() && cx.others.iter().find(|o| Some(o.id) == self.parent).is_some_and(|o| (9.0..=256.0).contains(&distance2(m.at, o.at)))
    }
    fn start(&mut self, _: &mut Mob, _: &mut Cx) {
        self.wait = 0;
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

/// `edible_for_sheep`.
fn fodder(name: &str) -> bool {
    matches!(name, "short_grass" | "short_dry_grass" | "tall_dry_grass" | "fern")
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
        m.random.int(reduced(if m.baby() { 50 } else { 1000 })) == 0 && (fodder(cx.block(p)) || cx.w.block(p[0], p[1] - 1, p[2]) == Some(cx.w.blocks().grass))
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
            let plant = fodder(cx.block(p));
            if plant || cx.w.block(below[0], below[1], below[2]) == Some(cx.w.blocks().grass) {
                cx.events.push(if plant { Event::Put { at: p, name: "air".into(), loud: true } } else { Event::Graze { at: below } });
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
        if m.is(flag::SIT) {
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
    /// `mustSee`, and for how many ticks it goes on without.
    sees: bool,
    memory: i32,
    /// `mustReach`.
    reach: bool,
    /// How much of its range it uses.
    part: f64,
    /// Those that are no longer wild leave it.
    wild: bool,
    unseen: i32,
}
impl std::fmt::Debug for Hunt {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Hunt")
    }
}
impl Hunt {
    fn when(when: fn(&Mob, &Cx) -> bool) -> Self {
        Self { player: Some(when), others: None, every: 10, sees: true, memory: 60, reach: false, part: 1.0, wild: false, unseen: 0 }
    }
    fn player() -> Self {
        Self::when(|_, _| true)
    }
    /// `isAngryAt`: the player it bears a grudge against.
    fn grudge() -> Self {
        Self::when(|m, _| m.angry_at == Some(Who::Player))
    }
    fn of(is: Is, every: i32) -> Self {
        Self { player: None, others: Some(is), every, ..Self::player() }
    }
    /// It does not mind losing sight of them.
    fn blind(self) -> Self {
        Self { sees: false, ..self }
    }
    fn range(&self, m: &Mob) -> f64 {
        m.range as f64 * self.part
    }
}
impl Goal for Hunt {
    copy!();
    fn flags(&self) -> u8 {
        TARGET
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.random.int(reduced(self.every)) != 0 || self.wild && m.is(flag::TAME) {
            return false;
        }
        let range = self.range(m);
        let mut found = None;
        if let Some(when) = self.player
            && cx.player.alive
            && cx.player.hunted
        {
            let far = (range * cx.player.seen_by(m.species)).max(2.0);
            if distance2(m.at, cx.player.at) <= far * far && when(m, cx) && cx.foe(Who::Player).is_some_and(|f| m.sees(cx.w, &f)) {
                found = Some(Who::Player);
            }
        }
        if found.is_none()
            && let Some(is) = self.others
        {
            let eye = m.eye();
            found = cx.nearest(m, range, |o| is(m, o) && crate::blocks::clear(cx.w, eye, [o.at[0], o.at[1] + o.eye as f64, o.at[2]])).map(|o| Who::Mob(o.id));
        }
        if self.reach && found.and_then(|w| cx.foe(w)).is_some_and(|f| !m.reaches(cx, f.at)) {
            return false;
        }
        m.foe = found.or(m.foe);
        found.is_some()
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let range = self.range(m);
        keeps(m, cx, self.sees.then_some((&mut self.unseen, self.memory)), range) && !(self.wild && m.is(flag::TAME))
    }
    fn start(&mut self, _: &mut Mob, _: &mut Cx) {
        self.unseen = 0;
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.foe = None;
    }
}
/// `TargetGoal.canContinueToUse`; the first is for how long it has not seen it and how long it may.
fn keeps(m: &mut Mob, cx: &mut Cx, unseen: Option<(&mut i32, i32)>, range: f64) -> bool {
    let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return false };
    if f.who == Who::Player && !cx.player.hunted || distance2(m.at, f.at) > range * range {
        return false;
    }
    let Some((unseen, most)) = unseen else { return true };
    *unseen = if m.sees(cx.w, &f) { 0 } else { *unseen + 1 };
    *unseen <= reduced(most)
}
/// `HurtByTargetGoal`.
#[derive(Clone)]
struct Revenge {
    /// `setAlertOthers`.
    calls: bool,
    /// Those it takes blows from.
    spares: fn(Species) -> bool,
    done: i32,
    unseen: i32,
}
impl std::fmt::Debug for Revenge {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Revenge")
    }
}
impl Revenge {
    fn new() -> Self {
        Self { calls: false, spares: |_| false, done: -1000, unseen: 0 }
    }
    fn calling() -> Self {
        Self { calls: true, ..Self::new() }
    }
    fn sparing(self, spares: fn(Species) -> bool) -> Self {
        Self { spares, ..self }
    }
}
impl Goal for Revenge {
    copy!();
    fn flags(&self) -> u8 {
        TARGET
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let Some(who) = m.struck.filter(|_| m.struck_at != self.done) else { return false };
        if who == Who::Player && !cx.player.hunted || matches!(who, Who::Mob(id) if cx.others.iter().any(|o| o.id == id && (self.spares)(o.species))) {
            return false;
        }
        cx.foe(who).is_some()
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        match m.species {
            // A young bear only cries for the old ones.
            Species::PolarBear if m.baby() => return false,
            // One bite, or some bamboo, and a panda is content.
            Species::Panda if m.is(flag::BIT) && m.look != 6 || m.is(flag::FED) => return false,
            // One spit and they are even.
            Species::Llama | Species::TraderLlama if m.is(flag::BIT) => return false,
            Species::Bee if m.anger == 0 => return false,
            _ => {}
        }
        keeps(m, cx, Some((&mut self.unseen, 300)), m.range as f64)
    }
    fn start(&mut self, m: &mut Mob, cx: &mut Cx) {
        (self.done, self.unseen) = (m.struck_at, 0);
        m.set(flag::BIT | flag::FED, false);
        let Some(who) = m.struck else { return };
        m.foe = Some(who);
        if self.calls && (m.species != Species::Bee || cx.foe(who).is_some_and(|f| m.sees(cx.w, &f))) {
            cx.events.push(Event::Call { by: m.id, who, reach: m.range as f64 });
        }
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.foe = None;
        m.set(flag::BIT | flag::FED, false);
    }
}
/// `OwnerHurtByTargetGoal`, and `OwnerHurtTargetGoal` with `quarry`: a tame wolf's foes are the player's.
#[derive(Clone, Debug)]
struct Guard {
    quarry: bool,
    done: u32,
}
impl Guard {
    fn for_player() -> Self {
        Self { quarry: false, done: 0 }
    }
}
impl Goal for Guard {
    copy!();
    fn flags(&self) -> u8 {
        TARGET
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if !m.is(flag::TAME) || m.is(flag::SIT) {
            return false;
        }
        let Some((id, at)) = (if self.quarry { cx.quarry } else { cx.bane }) else { return false };
        // `Wolf.wantsToAttack`.
        if at == self.done || !cx.others.iter().any(|o| o.id == id && !o.tame && o.species != Species::Creeper) || cx.foe(Who::Mob(id)).is_none_or(|f| !m.sees(cx.w, &f)) {
            return false;
        }
        self.done = at;
        m.foe = Some(Who::Mob(id));
        if m.species == Species::Fox {
            // `Fox.DefendTrustedTargetGoal`.
            m.set(flag::SLEEP, false);
            m.set(flag::DEFENDS, true);
            m.say("entity.fox.aggro", cx.events);
        }
        true
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        keeps(m, cx, None, m.range as f64)
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.foe = None;
    }
}

// How they fight.

/// `MeleeAttackGoal`.
#[derive(Clone, Debug, Default)]
struct Melee {
    speed: f32,
    /// It goes on after one it no longer sees.
    follows: bool,
    zombie: bool,
    bear: bool,
    /// Ticks between two blows.
    every: i32,
    asked: i32,
    again: i32,
    until: i32,
    arm: i32,
    at: [f64; 3],
}
impl Melee {
    fn new(speed: f32) -> Self {
        Self { speed, every: 20, asked: -100, ..Default::default() }
    }
    fn after(speed: f32) -> Self {
        Self { follows: true, ..Self::new(speed) }
    }
    /// What keeps some from it.
    fn may(m: &Mob, cx: &Cx) -> bool {
        use Species as S;
        match m.species {
            S::Fox => !m.is(flag::SIT | flag::SLEEP | flag::CROUCH | flag::PLANTED),
            S::Bee => m.anger > 0 && !m.is(flag::STUNG),
            S::Panda => own::at_ease(m, cx),
            S::Drowned => own::fair_game(m, cx),
            S::Skeleton | S::Stray | S::Bogged | S::Parched => m.held.is_some() && !m.holds("bow"),
            _ => true,
        }
    }
}
impl Goal for Melee {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if !Self::may(m, cx) || m.age - self.asked < 20 {
            return false;
        }
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else {
            self.asked = m.age;
            return false;
        };
        // Too late in the tick to look for a way: at the next.
        let near = in_reach(m, &f);
        if near || cx.paths > 0 {
            self.asked = m.age;
        }
        near || m.go_to(cx, f.at, 0, self.speed)
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        use Species as S;
        if m.foe.is_none() || matches!(m.species, S::Bee | S::Drowned) && !Self::may(m, cx) {
            return false;
        }
        // In the light a spider may think better of it.
        if matches!(m.species, S::Spider | S::CaveSpider) && brightness(m, cx) >= 0.5 && m.random.int(100) == 0 {
            m.foe = None;
            return false;
        }
        self.follows || !m.idle_nav()
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        (self.again, self.until, self.arm) = (0, 0, 0);
        m.raised = !self.zombie;
        if m.species == Species::Fox {
            m.set(flag::INTERESTED, false);
        }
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
        self.again = (self.again - 1).max(0);
        let d = distance2(m.at, f.at);
        let sees = m.sees(cx.w, &f);
        if (self.follows || sees) && self.again == 0 && cx.paths > 0 && (self.at == [0.0; 3] || distance2(self.at, f.at) >= 1.0 || m.random.float() < 0.05) {
            self.at = f.at;
            self.again = 4 + m.random.int(7) + if d > 1024.0 { 10 } else if d > 256.0 { 5 } else { 0 };
            let to = if m.medium() == Medium::Air { [f.at[0], f.at[1] + f.height as f64 * 0.5, f.at[2]] } else { f.at };
            if !m.go_to(cx, to, 0, self.speed) {
                self.again += 15;
            }
        }
        // The last stretch through water or air goes straight.
        if m.medium() != Medium::Ground && m.idle_nav() && d < 16.0 && (m.wet || m.medium() == Medium::Air) {
            m.moving = Move::To([f.at[0], f.at[1] + f.height as f64 * 0.3, f.at[2]]);
            m.speed = self.speed;
        }
        self.until = (self.until - 1).max(0);
        if self.until == 0 && in_reach(m, &f) && sees && m.might > 0.0 {
            self.until = self.every;
            m.swing_arm();
            strike(m, &f, cx);
            if self.bear {
                m.set(flag::DANCE, false);
            }
        } else if self.bear && d < (f.width as f64 + 3.0).powi(2) {
            // `PolarBear.PolarBearMeleeAttackGoal`: it rears before it strikes.
            if self.until == 0 {
                m.set(flag::DANCE, false);
                self.until = self.every;
            }
            if self.until <= 10 {
                m.set(flag::DANCE, true);
                if m.count[0] <= 0 {
                    m.count[0] = 40;
                    m.say("entity.polar_bear.warning", cx.events);
                }
            }
        } else if self.bear {
            self.until = self.every;
            m.set(flag::DANCE, false);
        }
        if self.zombie {
            self.arm += 1;
            m.raised = self.arm >= 5 && self.until < self.every / 2;
        }
    }
}
/// `getLightLevelDependentMagicValue`.
fn brightness(m: &Mob, cx: &Cx) -> f32 {
    let e = m.eye().map(|v| v.floor() as i32);
    let (sky, block) = cx.w.light(e[0], e[1], e[2]);
    let bright = sky.saturating_sub(cx.dark).max(block) as f32 / 15.0;
    bright / (4.0 - 3.0 * bright)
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
        // Without the game's own files they have bows that nobody sees.
        m.foe.is_some() && (m.held.is_none() || m.holds("bow"))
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
                self.wait = self.every;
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
/// `Witch.performRangedAttack`: what it throws goes by how far its foe is and what it has already.
fn potion(m: &mut Mob, f: &Foe, cx: &mut Cx) {
    if m.is(flag::EATS) {
        return;
    }
    let aim = [f.at[0] + f.velocity[0] as f64, f.at[1], f.at[2] + f.velocity[2] as f64];
    let flat = (aim[0] - m.at[0]).hypot(aim[2] - m.at[2]);
    let (health, has) = match f.who {
        Who::Player => (cx.player.health, cx.player.ills),
        Who::Mob(id) => cx.others.iter().find(|o| o.id == id).map_or((20.0, 0), |o| (o.health, o.ills)),
    };
    let shot = if flat >= 8.0 && has & 1 == 0 {
        Shot::Potion(crate::wares::potion("slowness"))
    } else if health >= 8.0 && has & 2 == 0 {
        Shot::Potion(crate::wares::potion("poison"))
    } else if flat <= 3.0 && has & 4 == 0 && m.random.float() < 0.25 {
        Shot::Potion(crate::wares::potion("weakness"))
    } else {
        Shot::Potion(crate::wares::potion("harming"))
    };
    let f = Foe { at: aim, ..*f };
    throw(m, &f, ((f.eye[1] - 1.1 - f.at[1]) / f.height as f64).max(0.0), 0.2, if flat <= 2.0 { 0.45 } else { 0.75 }, 6.0, shot, 6.0, cx);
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
    throws: bool,
}
impl std::fmt::Debug for Ranged {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Ranged")
    }
}
impl Ranged {
    fn new(speed: f32, least: i32, most: i32, range: f64, shot: fn(&mut Mob, &Foe, &mut Cx)) -> Self {
        Self { speed, least, most, range, stops: true, shot, wait: -1, seen: 0, throws: false }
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
            // `RangedZombie.shouldDoRangedAttack`: close by it strikes, unless there is no way to get there.
            Species::Frostbite => m.is(flag::DANCE) && m.foe.and_then(|w| cx.foe(w)).is_some_and(|f| {
                let d = distance2(m.at, f.at);
                d <= 256.0 && (d >= if self.throws { 9.0 } else { 25.0 } || !in_reach(m, &f) && m.nav.path.as_ref().is_some_and(|p| !p.reached))
            }),
            _ => true,
        };
        armed && m.foe.is_some()
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        self.throws = true;
        m.raised = matches!(m.species, Species::Drowned | Species::Frostbite);
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        (self.wait, self.seen, self.throws, m.raised) = (-1, 0, false, false);
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return };
        let d = distance2(m.at, f.at);
        let sees = m.sees(cx.w, &f);
        self.seen = if sees { self.seen + 1 } else { 0 };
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
            if sees {
                (self.shot)(m, &f, cx);
                self.wait = next;
            }
        } else if self.wait < 0 {
            self.wait = next;
        }
    }
}
/// `RangedCrossbowAttackGoal`: winds the crossbow, then walks and shoots.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Bolt {
    #[default]
    None,
    Winding,
    Wound,
    Ready,
}
#[derive(Clone, Debug, Default)]
struct Crossbow {
    state: Bolt,
    wait: i32,
    seen: i32,
    path: i32,
}
impl Goal for Crossbow {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn can_use(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.foe.is_some() && (m.held.is_none() || m.holds("crossbow"))
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.set(flag::AROUSED, false);
        (m.foe, self.seen) = (None, 0);
        if self.state == Bolt::Winding {
            self.state = Bolt::None;
            m.set(flag::CHARGE, false);
            m.drawing = 0;
        }
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(f) = m.foe.and_then(|w| cx.foe(w)) else { return };
        let sees = m.sees(cx.w, &f);
        if sees != (self.seen > 0) {
            self.seen = 0;
        }
        self.seen += if sees { 1 } else { -1 };
        let moves = (distance2(m.at, f.at) > 64.0 || self.seen < 5) && self.wait == 0;
        if moves {
            self.path -= 1;
            if self.path <= 0 && cx.paths > 0 {
                m.go_to(cx, f.at, 1, if self.state == Bolt::None { 1.0 } else { 0.5 });
                self.path = 20 + m.random.int(21);
            }
        } else {
            self.path = 0;
            m.stop();
        }
        m.look_at(f.eye, 30.0, 30.0);
        match self.state {
            Bolt::None if !moves => {
                self.state = Bolt::Winding;
                m.set(flag::CHARGE, true);
                m.drawing = 1;
            }
            Bolt::Winding => {
                m.drawing += 1;
                if m.drawing == 5 {
                    m.say("item.crossbow.loading_middle", cx.events);
                }
                if m.drawing >= 25 {
                    self.state = Bolt::Wound;
                    self.wait = 20 + m.random.int(20);
                    m.set(flag::CHARGE, false);
                    m.say("item.crossbow.loading_end", cx.events);
                }
            }
            Bolt::Wound => {
                self.wait -= 1;
                if self.wait == 0 {
                    self.state = Bolt::Ready;
                }
            }
            Bolt::Ready if sees => {
                m.drawing = 0;
                throw(m, &f, 1.0 / 3.0, 0.2, 1.6, 6.0, Shot::Arrow, 2.0, cx);
                m.say("item.crossbow.shoot", cx.events);
                self.state = Bolt::None;
            }
            _ => {}
        }
    }
}

/// `FleeSunGoal`: a burning skeleton looks for shade.
#[derive(Clone, Debug)]
struct FleeSun;
impl Goal for FleeSun {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.foe.is_some() || !cx.day() || m.fire <= 0 {
            return false;
        }
        let p = m.at.map(|v| v.floor() as i32);
        if cx.w.light(p[0], p[1], p[2]).0 < 15 {
            return false;
        }
        own::hide(m, cx).is_some_and(|to| m.go_to(cx, to, 0, 1.0))
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        !m.idle_nav()
    }
}

/// What makes one come: most what they eat, but horses only for gold and llamas only for hay.
pub fn tempts(m: &Mob, food: &str) -> bool {
    use Species as S;
    match m.species {
        S::Horse | S::Donkey | S::Mule => matches!(food, "golden_carrot" | "golden_apple" | "enchanted_golden_apple"),
        S::Llama | S::TraderLlama => food == "hay_block",
        S::Pig => m.eats(food) || food == "carrot_on_a_stick",
        _ => m.eats(food),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobs::{Class, Goes};
    use crate::blocks::tests::Field;
    fn food(name: &'static str) -> Option<super::super::Ware<'static>> {
        Some(super::super::Ware { name, item: Thing::named(name).map_or(1, |t| t.id()), whole: Thing::named(name).is_none() })
    }

    struct Pen {
        w: Field,
        mobs: Vec<Mob>,
        player: Prey<'static>,
        dark: u8,
        time: u32,
        sites: Vec<([i32; 3], Site)>,
        lying: Vec<Lying<'static>>,
        events: Vec<Event>,
    }
    impl Pen {
        fn new(species: &[(Species, [f64; 3])]) -> Self {
            let mobs = species.iter().enumerate().map(|(i, s)| Mob::new(i as u32 + 1, s.0, s.1, 0.0, 5)).collect();
            let mut p = Self { w: Field::new(), mobs, player: Prey { at: [100.0, 64.0, 100.0], eye: [100.0, 65.6, 100.0], alive: true, hunted: true, holds: None, sneaks: false, runs: false, velocity: [0.0; 3], sight: [0.0, 0.0, 1.0], swims: false, wet: false, health: 20.0, ills: 0, mask: "", veil: 1.0, sails: false }, dark: 0, time: 5000, sites: Vec::new(), lying: Vec::new(), events: Vec::new() };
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
                    self.mobs[i].tick(&mut Cx { w: &self.w, player: &self.player, others: &seen, lying: &self.lying, dark: self.dark, rain: false, thunder: false, paths: crate::mobs::PATHS, quarry: None, bane: None, hives: &[], sites: &self.sites, time: self.time, noises: &[], events: &mut self.events });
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
        assert!(!p.mobs[0].feed("carrot") && p.mobs[0].feed("wheat") && p.mobs[1].feed("wheat"));
        p.run(300);
        assert_eq!(p.count(|e| matches!(e, Event::Baby { species: Species::Cow, .. })), 1);
        assert!(p.mobs.iter().all(|m| m.love == 0 && m.growth > 0), "both rest");
        p.player.holds = food("wheat");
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
        let mut far = 0.0f64;
        for _ in 0..60 {
            p.run(1);
            far = far.max(distance2(p.mobs[0].at, p.player.at));
        }
        assert!(far > 9.0, "{far}");
        p.run(900);
        assert!(!p.mobs[1].alive());
    }
    /// Whatever is out for the player gets at somebody eight blocks away, each in its own way.
    #[test]
    fn every_monster_does_harm_and_no_animal_does() {
        let water = |p: &mut Pen| {
            sea(p, 6);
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
            let harm = p.count(|e| matches!(e, Event::Hurt { who: Who::Player, damage, .. } if *damage > 0.0) || matches!(e, Event::Shoot { .. } | Event::Explode { .. } | Event::Fangs { .. } | Event::Boom { .. }));
            // A small slime only bumps, and a cube of sulfur does nothing at all.
            let wild = s.kind().class == Class::Monster && s != Species::SulfurCube && !(s == Species::Slime && p.mobs[0].size == 1) && !matches!(s, Species::SkeletonHorse | Species::ZombieHorse | Species::ZombieNautilus);
            assert_eq!(harm > 0, wild, "{s:?} at {:?}: {harm}", p.mobs[0].at);
        }
    }
    fn sea(p: &mut Pen, high: i32) {
        for (x, y, z) in (-14..=14i32).flat_map(|x| (64..64 + high).flat_map(move |y| (-14..=14i32).map(move |z| (x, y, z)))) {
            p.w.put([x, y, z], if x.abs().max(z.abs()) == 14 { "stone" } else { "water[level=0]" });
        }
    }
    /// Carries out what the mobs did to blocks and what they took.
    fn settle(p: &mut Pen) {
        for e in std::mem::take(&mut p.events) {
            match e {
                Event::Put { at, name, .. } => p.w.put(at, &name),
                Event::Reap { at } => {
                    p.w.set.insert(at, 0);
                    let (name, item) = ("wheat_seeds", Thing::named("wheat_seeds").unwrap().id());
                    p.lying.push(Lying { ware: super::super::Ware { name, item, whole: false }, at: middle(at) });
                }
                Event::Take { at, .. } => p.lying.retain(|l| l.at != at),
                _ => {}
            }
        }
    }
    fn middle(p: [i32; 3]) -> [f64; 3] {
        [p[0] as f64 + 0.5, p[1] as f64, p[2] as f64 + 0.5]
    }
    /// Much of what animals eat is a block.
    #[test]
    fn food_that_is_a_block_leads_and_feeds() {
        for (s, name) in [(Species::Panda, "bamboo"), (Species::Llama, "hay_block"), (Species::Camel, "cactus"), (Species::Bee, "poppy")] {
            let mut p = Pen::new(&[(s, [0.5, 64.0, 0.5])]);
            p.mobs[0].set(flag::TAME, s == Species::Llama);
            p.mobs[0].count[4] = -100;
            p.player.holds = food(name);
            p.stand([8.5, 64.0, 0.5]);
            p.run(160);
            assert!(distance2(p.mobs[0].at, p.player.at) < 20.0, "{s:?} at {:?}", p.mobs[0].at);
            assert!(p.mobs[0].feed(name), "{s:?} eats {name}");
        }
    }
    #[test]
    fn a_villager_keeps_the_hours_of_its_day() {
        let mut p = Pen::new(&[(Species::Villager, [0.5, 64.0, 0.5])]);
        p.w.put([5, 64, 5], "composter[level=0]");
        p.w.put([-6, 64, 0], "red_bed[facing=north,occupied=false,part=head]");
        p.w.put([-6, 64, 1], "red_bed[facing=north,occupied=false,part=foot]");
        (p.w.put([4, 63, 4], "farmland[moisture=7]"), p.w.put([4, 64, 4], "wheat[age=7]"));
        p.sites = vec![([5, 64, 5], Site::Job(5)), ([-6, 64, 0], Site::Bed)];
        assert_eq!(crate::looks::TRADES[5], "farmer");
        let mut reaped = false;
        for _ in 0..6000 {
            p.run(1);
            reaped |= p.count(|e| matches!(e, Event::Reap { .. })) > 0;
            settle(&mut p);
        }
        assert_eq!((p.mobs[0].second, p.mobs[0].mark, p.mobs[0].home), (5, Some([5, 64, 5]), Some([-6, 64, 0])));
        assert!(distance2(p.mobs[0].at, [5.5, 64.0, 5.5]) < 170.0, "near its work, at {:?}", p.mobs[0].at);
        assert!(reaped && p.w.set[&[4, 64, 4]] != p.w.id("wheat[age=7]"));
        (p.time, p.dark, p.w.sky) = (13000, 11, 4);
        p.run(600);
        assert!(p.mobs[0].is(flag::SLEEP) && distance2(p.mobs[0].at, [-5.5, 64.56, 0.5]) < 0.1, "at {:?}", p.mobs[0].at);
        (p.time, p.dark) = (100, 0);
        p.run(10);
        assert!(!p.mobs[0].is(flag::SLEEP));
    }
    #[test]
    fn frightened_villagers_call_a_golem_if_they_slept() {
        let all: Vec<_> = (0..3).map(|i| (Species::Villager, [i as f64 + 0.5, 64.0, 0.5])).chain([(Species::Zombie, [7.5, 64.0, 0.5])]).collect();
        for slept in [false, true] {
            let mut p = Pen::new(&all);
            p.mobs.iter_mut().filter(|_| slept).for_each(|m| m.count[3] = 1);
            p.dark = 11;
            p.w.sky = 0;
            // They ask each other once in five seconds, here before they have run apart.
            p.mobs.iter_mut().for_each(|m| m.age = 70);
            p.run(40);
            assert_eq!(p.count(|e| matches!(e, Event::Birth { species: Species::IronGolem, .. })) > 0, slept);
        }
    }
    #[test]
    fn a_stream_carries_a_cow_and_not_a_turtle() {
        for (species, goes) in [(Species::Cow, true), (Species::Turtle, false)] {
            let mut p = Pen::new(&[(species, [2.5, 64.0, 0.5])]);
            for x in 0..8 {
                (-3..=3).for_each(|z| p.w.put([x, 64, z], &format!("water[level={x}]")));
            }
            // Only what the water does.
            p.mobs[0].busy = true;
            p.run(60);
            assert_eq!(p.mobs[0].at[0] > 4.0, goes, "{species:?} at {:?}", p.mobs[0].at);
        }
    }
    #[test]
    fn a_ladder_slows_a_fall_and_a_wall_takes_the_breath() {
        let mut p = Pen::new(&[(Species::Zombie, [0.5, 76.0, 0.5]), (Species::Cow, [8.5, 64.0, 0.5])]);
        (64..80).for_each(|y| p.w.put([0, y, 0], "ladder[facing=north,waterlogged=false]"));
        (64..67).for_each(|y| p.w.put([8, y, 0], "stone"));
        let health = p.mobs[1].health;
        p.dark = 11;
        p.mobs.iter_mut().for_each(|m| m.busy = true);
        p.run(40);
        assert!(p.mobs[0].at[1] > 69.0 && p.mobs[0].health == p.mobs[0].most, "at {:?}", p.mobs[0].at);
        assert!(p.mobs[1].health < health);
    }
    #[test]
    fn a_worse_blow_counts_for_what_it_is_worse() {
        let mut m = Mob::new(1, Species::Cow, [0.5, 64.0, 0.5], 0.0, 5);
        let whole = m.health;
        assert!(m.damage(2.0, None, None, &mut Vec::new()));
        assert!(!m.damage(1.0, None, None, &mut Vec::new()));
        assert!(m.damage(5.0, None, None, &mut Vec::new()));
        assert_eq!(m.health, whole - 5.0);
    }
    #[test]
    fn an_armadillo_rolls_up_before_whoever_runs() {
        let mut p = Pen::new(&[(Species::Armadillo, [0.5, 64.0, 0.5])]);
        p.stand([4.5, 64.0, 0.5]);
        p.run(100);
        assert!(!p.mobs[0].is(flag::POSE));
        p.stand([p.mobs[0].at[0] + 3.0, 64.0, p.mobs[0].at[2]]);
        p.player.runs = true;
        p.run(40);
        assert!(p.mobs[0].is(flag::POSE | flag::SHELL));
        // Rolled up it takes half of what is left of a blow.
        p.mobs[0].damage(5.0, None, Some(Who::Player), &mut Vec::new());
        assert_eq!(p.mobs[0].health, 10.0);
        p.player.runs = false;
        p.run(200);
        assert!(!p.mobs[0].is(flag::POSE));
    }
    #[test]
    fn goats_ram_and_frogs_eat() {
        let mut p = Pen::new(&[(Species::Goat, [0.5, 64.0, 0.5])]);
        p.stand([5.5, 64.0, 0.5]);
        p.mobs[0].set(flag::SCREAMS, true);
        p.run(7000);
        assert!(p.count(|e| matches!(e, Event::Hurt { who: Who::Player, push, .. } if *push > 0.4)) >= 1);
        let mut p = Pen::new(&[(Species::Frog, [0.5, 64.0, 0.5]), (Species::Slime, [6.5, 64.0, 0.5])]);
        p.run(400);
        assert!(p.count(|e| matches!(e, Event::Hurt { who: Who::Mob(2), .. })) >= 1);
    }
    #[test]
    fn a_warden_hears_steps_roars_and_digs_itself_in_again() {
        let mut p = Pen::new(&[(Species::Warden, [0.5, 64.0, 0.5])]);
        (p.dark, p.w.sky) = (11, 0);
        p.stand([12.5, 64.0, 0.5]);
        // Whoever sneaks is not heard, but found by the nose, and that takes a while.
        (p.player.velocity, p.player.sneaks) = ([0.1, 0.0, 0.0], true);
        p.run(80);
        assert_eq!(p.mobs[0].count[1], 0);
        p.player.sneaks = false;
        p.run(140);
        assert!(p.count(|e| matches!(e, Event::Sound { sound: crate::sound::Sound::Named("entity.warden.roar"), .. })) == 1 && p.mobs[0].foe.is_none());
        p.run(400);
        assert!(p.count(|e| matches!(e, Event::Boom { .. }) || matches!(e, Event::Hurt { who: Who::Player, damage, .. } if *damage == 30.0)) >= 1);
        p.player.alive = false;
        p.run(1600);
        assert!(!p.mobs[0].alive());
    }
    #[test]
    fn a_breeze_leaps_and_shoots_and_a_nautilus_only_strikes_back() {
        let mut p = Pen::new(&[(Species::Breeze, [0.5, 64.0, 0.5])]);
        p.stand([9.5, 64.0, 0.5]);
        let mut high = 0.0f64;
        for _ in 0..400 {
            p.run(1);
            high = high.max(p.mobs[0].at[1]);
        }
        let shots = p.count(|e| matches!(e, Event::Shoot { shot: Shot::Wind, .. }));
        assert!(shots >= 3 && high > 66.0, "{shots} shots, {high} high");
        for s in [Species::Nautilus, Species::ZombieNautilus] {
            let mut p = Pen::new(&[(s, [0.5, 66.0, 0.5])]);
            sea(&mut p, 6);
            p.player.wet = true;
            p.stand([5.5, 66.0, 0.5]);
            p.run(200);
            assert_eq!(p.count(|e| matches!(e, Event::Hurt { .. })), 0);
            p.stand([p.mobs[0].at[0] + 4.0, p.mobs[0].at[1], p.mobs[0].at[2]]);
            p.mobs[0].damage(1.0, None, Some(Who::Player), &mut Vec::new());
            p.run(100);
            assert!(p.count(|e| matches!(e, Event::Hurt { who: Who::Player, .. })) >= 1, "{s:?} at {:?}", p.mobs[0].at);
        }
    }
    /// With a block inside it is a ball: nothing hurts it, wool flies far, and it bounces off walls.
    #[test]
    fn a_cube_of_sulfur_with_a_block_inside_is_kicked_about() {
        let kick = |block: &str| {
            let mut p = Pen::new(&[(Species::SulfurCube, [0.5, 64.0, 0.5])]);
            p.mobs[0].carries = p.w.id(block);
            p.run(5);
            let (from, events) = ([-1.5, 64.0, 0.5], &mut Vec::new());
            assert!(!p.mobs[0].damage(9.0, Some(from), Some(Who::Player), events));
            p.mobs[0].kick(&p.w, 4.0, [-1.5, 65.6, 0.5], from, [0.95, -0.3, 0.0], events);
            p.run(100);
            assert!((p.mobs[0].at[2] - 0.5).abs() < 0.01 && p.mobs[0].health == p.mobs[0].most);
            p.mobs[0].at[0]
        };
        let (planks, stone) = (kick("oak_planks"), kick("stone"));
        assert!(planks > stone + 1.0 && stone > 1.0, "{planks} {stone}");
        let mut p = Pen::new(&[(Species::SulfurCube, [0.5, 64.0, 0.5])]);
        p.mobs[0].carries = p.w.id("tnt");
        assert!(p.mobs[0].prime(&p.w, 120, &mut Vec::new()));
        p.run(121);
        assert_eq!(p.count(|e| matches!(e, Event::Explode { .. })), 1);
    }
    #[test]
    fn a_creaking_stands_while_it_is_looked_at() {
        let mut p = Pen::new(&[(Species::Creaking, [0.5, 64.0, 0.5])]);
        (p.dark, p.w.sky) = (11, 0);
        p.stand([8.5, 64.0, 0.5]);
        p.player.sight = [-1.0, 0.0, 0.0];
        p.run(40);
        let at = p.mobs[0].at;
        p.run(100);
        assert!(p.mobs[0].is(flag::ANGRY | flag::STILL) && distance2(at, p.mobs[0].at) < 1e-6);
        p.player.sight = [1.0, 0.0, 0.0];
        p.run(100);
        assert!(p.count(|e| matches!(e, Event::Hurt { who: Who::Player, .. })) >= 1);
    }
    #[test]
    fn the_drowning_dead_turn_into_others() {
        for (s, into) in [(Species::Zombie, Some(Species::Drowned)), (Species::Husk, Some(Species::Zombie)), (Species::ZombieVillager, None)] {
            let mut p = Pen::new(&[(s, [0.5, 64.0, 0.5])]);
            (p.dark, p.w.sky) = (11, 0);
            sea(&mut p, 6);
            let mut got = None;
            for _ in 0..1500 {
                p.run(1);
                got = got.or(p.mobs[0].becomes);
            }
            assert_eq!(got, into, "{s:?}");
        }
    }
    #[test]
    fn an_allay_brings_more_of_the_same() {
        let mut p = Pen::new(&[(Species::Allay, [0.5, 65.0, 0.5])]);
        p.stand([3.5, 64.0, 0.5]);
        p.mobs[0].set(flag::TAME, true);
        p.mobs[0].carries = 7;
        p.lying = [7, 8].map(|item| Lying { ware: super::super::Ware { name: "stone", item, whole: true }, at: [10.5, 64.0, 0.5] }).to_vec();
        let mut taken = 0;
        for _ in 0..600 {
            p.run(1);
            taken += p.count(|e| matches!(e, Event::Take { .. }));
            if taken > 0 {
                p.lying.retain(|l| l.ware.item != 7);
            }
            if p.count(|e| matches!(e, Event::Spill { item: 7, .. })) > 0 {
                assert_eq!((taken, p.lying.len()), (1, 1));
                return;
            }
            p.events.clear();
        }
        panic!("took {taken}, at {:?}", p.mobs[0].at);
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
