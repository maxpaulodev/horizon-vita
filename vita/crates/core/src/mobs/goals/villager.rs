//! The villager's brain: the behaviours of `VillagerGoalPackages`, tried and run in their order every tick. What it
//! remembers (`MemoryModuleType`) are the fields of [`Brain`]; its bed is `Mob::home`, its workplace `Mob::mark`.
use super::own::middle;
use super::village::*;
use super::*;

/// `PositionTracker`: something to look at or to walk to, that may move.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    At([f64; 3]),
    Block([i32; 3]),
    Who(Who),
}
/// `WalkTarget`.
#[derive(Clone, Copy, Debug)]
struct Walk {
    to: Target,
    speed: f32,
    close: i32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Activity {
    Idle,
    Work,
    Play,
    Meet,
    Rest,
    Panic,
    Hide,
}
/// What goes on for a while of the activity's `RunOne`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Task {
    /// `DoNothing`.
    Nothing,
    WorkAtPoi,
    /// Above which field.
    Harvest(Option<[i32; 3]>),
    Bonemeal([i32; 3]),
    JumpOnBed { bed: [i32; 3], patience: i32, jumps: i32, wait: i32 },
}
/// `AcquirePoi`: when it looks for a place again, and those it found no way to, with when it tried and will try again.
#[derive(Clone, Debug, Default)]
struct Seek {
    next: i32,
    tried: Vec<([i32; 3], i32, i32, i32)>,
}

/// `VillagerGoalPackages.INTERACT_SPEED_MODIFIER`; all of a grown villager's errands go at this pace.
const PACE: f32 = 0.5;

#[derive(Clone, Debug)]
pub(super) struct Brain {
    activity: Activity,
    walk: Option<Walk>,
    look: Option<Target>,
    look_until: i32,
    // `MoveToTargetSink`.
    moving: bool,
    move_until: i32,
    cooldown: i32,
    last: [i32; 3],
    cant_reach: Option<i32>,
    // What it knows.
    hostile: Option<[f64; 3]>,
    meeting: Option<[i32; 3]>,
    interaction: Option<Who>,
    breed: Option<u32>,
    fields: Vec<[i32; 3]>,
    bed: Option<[i32; 3]>,
    potential_until: i32,
    seek: [Seek; 3],
    // What runs.
    task: Option<Task>,
    task_until: i32,
    watch_until: i32,
    trade_until: i32,
    birth: i32,
    show_until: i32,
    // When each may start again.
    worked: i32,
    strolls: [i32; 4],
    harvests: i32,
    bonemealed: i32,
    homes: i32,
    gossiped: i32,
    was_asleep: bool,
    woken: i32,
    sleeps: i32,
    hiding: Option<[i32; 3]>,
    hidden: i32,
}
impl Brain {
    pub(super) fn new() -> Self {
        Self {
            activity: Activity::Idle, walk: None, look: None, look_until: 0, moving: false, move_until: 0, cooldown: 0, last: [0; 3], cant_reach: None,
            hostile: None, meeting: None, interaction: None, breed: None, fields: Vec::new(), bed: None, potential_until: 0, seek: Default::default(),
            task: None, task_until: 0, watch_until: 0, trade_until: 0, birth: 0, show_until: 0,
            worked: -300, strolls: [0; 4], harvests: 0, bonemealed: -160, homes: 0, gossiped: -1200, was_asleep: false, woken: -100, sleeps: 0, hiding: None, hidden: 0,
        }
    }

    fn place(cx: &Cx, t: Target) -> Option<[f64; 3]> {
        match t {
            Target::At(p) => Some(p),
            Target::Block(p) => Some(middle(p)),
            Target::Who(w) => cx.foe(w).map(|f| f.at),
        }
    }
    fn walk_to(&mut self, to: Target, speed: f32, close: i32) {
        self.walk = Some(Walk { to, speed, close });
    }
    fn look_at(&mut self, m: &mut Mob, to: Target) {
        self.look = Some(to);
        self.look_until = m.age + 45 + m.random.int(46);
    }

    // The senses.

    fn sense(&mut self, m: &mut Mob, cx: &mut Cx) {
        let turn = m.age.wrapping_add(m.id as i32);
        if turn % 20 == 0 {
            self.hostile = hostile(m, cx);
        }
        if turn % 40 == 0 && farmer(m) {
            // `SecondaryPoiSensor`.
            let c = m.at.map(|v| v.floor() as i32);
            self.fields.clear();
            for (x, y, z) in (-4..=4).flat_map(|x| (-2..=2).flat_map(move |y| (-4..=4).map(move |z| (x, y, z)))) {
                let p = [c[0] + x, c[1] + y, c[2] + z];
                if cx.block(p) == "farmland" {
                    self.fields.push(p);
                }
            }
        }
        if turn % 20 == 0 && m.baby() {
            // `NearestBedSensor`.
            self.bed = nearest_site(m, cx, 48.0, |s| s == Site::Bed);
        }
        let asleep = m.is(flag::SLEEP);
        if self.was_asleep && !asleep {
            (self.woken, self.sleeps) = (m.age, m.age + 40);
        }
        self.was_asleep = asleep;
    }

    // `MoveToTargetSink` and `LookAtTargetSink`.

    fn reached(m: &Mob, at: [f64; 3], close: i32) -> bool {
        manhattan(m, at.map(|v| v.floor() as i32)) <= close
    }
    fn walk_on(&mut self, m: &mut Mob, cx: &mut Cx) {
        let there = self.walk.and_then(|w| Self::place(cx, w.to).map(|at| (w, at)));
        if self.moving {
            let on = m.age <= self.move_until && !m.idle_nav();
            match there {
                Some((w, at)) if on && !Self::reached(m, at, w.close) => {
                    if distance2(at.map(f64::floor), self.last.map(f64::from)) > 4.0 && cx.paths > 0 && self.way(m, cx, w, at) {
                        self.last = at.map(|v| v.floor() as i32);
                    }
                }
                _ => {
                    if there.is_some_and(|(w, at)| !Self::reached(m, at, w.close)) && m.nav.path.is_none() {
                        self.cooldown = m.random.int(40);
                    }
                    m.stop();
                    (self.moving, self.walk) = (false, None);
                }
            }
            return;
        }
        if self.walk.is_none() {
            return;
        }
        if self.cooldown > 0 {
            self.cooldown -= 1;
            return;
        }
        let Some((w, at)) = there else {
            self.walk = None;
            return;
        };
        let reached = Self::reached(m, at, w.close);
        if !reached {
            // Others were first this tick.
            if cx.paths == 0 {
                return;
            }
            if self.way(m, cx, w, at) {
                self.last = at.map(|v| v.floor() as i32);
                self.moving = true;
                self.move_until = m.age + if self.activity == Activity::Play { 80 + m.random.int(41) } else { 150 + m.random.int(101) };
                return;
            }
        }
        self.walk = None;
        if reached {
            self.cant_reach = None;
        }
    }
    /// `tryComputePath`: the way there, as far as it goes; or some steps toward it.
    fn way(&mut self, m: &mut Mob, cx: &mut Cx, w: Walk, at: [f64; 3]) -> bool {
        if !m.on_ground && !m.wet || m.mount.is_some() {
            return false;
        }
        m.stop();
        let gone = m.go_to(cx, at, 0, w.speed);
        if gone && m.nav.path.as_ref().is_some_and(|p| p.reached) {
            self.cant_reach = None;
        } else if self.cant_reach.is_none() {
            self.cant_reach = Some(m.age);
        }
        gone || ahead_to(m, cx, 10, 7, at, PI / 2.0).is_some_and(|to| m.go_to(cx, to, 0, w.speed))
    }
    fn look_on(&mut self, m: &mut Mob, cx: &Cx) {
        let Some(t) = self.look else { return };
        let at = match t {
            Target::At(p) => Some(p),
            Target::Block(p) => Some([p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5]),
            Target::Who(w) => cx.foe(w).map(|f| f.eye).filter(|e| m.age % 10 != 0 || crate::blocks::clear(cx.w, m.eye(), *e)),
        };
        match at.filter(|_| m.age <= self.look_until) {
            Some(at) => m.look_at(at, 10.0, 40.0),
            None => self.look = None,
        }
    }

    // Beds, workplaces and bells: `AcquirePoi`, `ValidateNearbyPoi` and what comes of them.

    /// The nearest place of a kind that is free and that there is a way to.
    fn acquire(&mut self, m: &mut Mob, cx: &mut Cx, which: usize, is: impl Fn(Site) -> bool, taken: impl Fn(&Seen, [i32; 3]) -> bool) -> Option<([i32; 3], Site)> {
        let now = m.age;
        let seek = &mut self.seek[which];
        if seek.next == 0 {
            seek.next = now + 1 + m.random.int(20);
        }
        if now < seek.next || cx.paths == 0 {
            return None;
        }
        seek.next = now + 20 + m.random.int(20);
        seek.tried.retain(|t| now - t.1 < 400);
        let mut near: Vec<(f64, [i32; 3], Site)> = cx.sites.iter().filter(|s| is(s.1)).map(|s| (distance2(m.at, middle(s.0)), s.0, s.1)).filter(|s| s.0 <= 48.0 * 48.0).collect();
        near.retain(|s| !cx.others.iter().any(|o| o.id != m.id && o.species == Species::Villager && taken(o, s.1)));
        near.retain(|s| match seek.tried.iter_mut().find(|t| t.0 == s.1) {
            None => true,
            Some(t) if now < t.2 => false,
            Some(t) => {
                // `JitteredLinearRetry.markAttempt`.
                let wait = (t.3 + 40 + m.random.int(40)).min(400);
                *t = (t.0, now, now + wait, wait);
                true
            }
        });
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.truncate(5);
        let reach = if which == 2 { 6 } else { 1 };
        for (_, p, site) in &near {
            if m.finds(cx, *p, reach) {
                self.seek[which].tried.clear();
                return Some((*p, *site));
            }
            if cx.paths == 0 {
                break;
            }
        }
        let seek = &mut self.seek[which];
        for (_, p, _) in near {
            if !seek.tried.iter().any(|t| t.0 == p) {
                let wait = 40 + m.random.int(40);
                seek.tried.push((p, now, now + wait, wait));
            }
        }
        None
    }
    /// Whether a place near it still is what it was; what is far off is taken on trust.
    fn still(m: &Mob, cx: &Cx, p: [i32; 3], want: Site) -> bool {
        distance2(m.at, [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5]) >= 256.0 || cx.w.block(p[0], p[1], p[2]).is_none_or(|id| cx.w.blocks().get(id).site == Some(want))
    }
    fn places(&mut self, m: &mut Mob, cx: &mut Cx) {
        let trade = m.second;
        if m.age % 5 == 0 {
            if m.mark.is_some_and(|p| !Self::still(m, cx, p, Site::Job(trade)) || cx.others.iter().any(|o| o.id < m.id && o.species == Species::Villager && o.mark == Some(p))) {
                m.mark = None;
            }
            // One it only meant to take, of whatever trade that is.
            if m.claim.is_some_and(|p| cx.w.block(p[0], p[1], p[2]).is_some_and(|id| !matches!(cx.w.blocks().get(id).site, Some(Site::Job(_))))) {
                m.claim = None;
            }
            let slept_in = |h: [i32; 3]| cx.others.iter().any(|o| o.id != m.id && o.sleeps && o.home == Some(h));
            if m.home.is_some_and(|h| !Self::still(m, cx, h, Site::Bed) || !m.is(flag::SLEEP) && slept_in(h)) {
                m.home = None;
            }
            if self.meeting.is_some_and(|p| !Self::still(m, cx, p, Site::Bell)) {
                self.meeting = None;
            }
        }
        if m.mark.is_none() && m.claim.is_none() && !m.baby() && trade != NITWIT {
            let wants = move |s| matches!(s, Site::Job(t) if trade == 0 || t == trade);
            if let Some((p, _)) = self.acquire(m, cx, 0, wants, |o, p| o.mark == Some(p) || o.claim == Some(p)) {
                (m.claim, self.potential_until) = (Some(p), m.age + 1200);
            }
        }
        if let Some(p) = m.claim {
            // `GoToPotentialJobSite`, and `YieldJobSite`: one that has learnt the trade comes first.
            let job = match cx.w.block(p[0], p[1], p[2]).and_then(|id| cx.w.blocks().get(id).site) {
                Some(Site::Job(t)) => Some(t),
                _ => None,
            };
            let yields = trade == 0 && cx.others.iter().any(|o| o.id != m.id && o.species == Species::Villager && !o.baby && Some(o.trade) == job && o.mark.is_none() && o.claim.is_none() && distance2(o.at, m.at) < 256.0);
            if m.age > self.potential_until || yields {
                (m.claim, self.walk, self.look) = (None, None, None);
            } else if matches!(self.activity, Activity::Idle | Activity::Work | Activity::Play) {
                self.look_at(m, Target::Block(p));
                self.walk_to(Target::Block(p), PACE, 1);
            }
            // `AssignProfessionFromJobSite`.
            if m.claim.is_some() && let Some(t) = job && distance2(m.at, [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5]) < 4.0 {
                (m.mark, m.claim) = (Some(p), None);
                cheer(m, cx);
                if trade == 0 {
                    (m.second, m.deals) = (t, None);
                }
            }
        }
        if m.home.is_none() && let Some((p, _)) = self.acquire(m, cx, 1, |s| s == Site::Bed, |o, p| o.home == Some(p)) {
            m.home = Some(p);
            cheer(m, cx);
        }
        if self.meeting.is_none() && !m.baby() && let Some((p, _)) = self.acquire(m, cx, 2, |s| s == Site::Bell, |_, _| false) {
            self.meeting = Some(p);
            cheer(m, cx);
        }
        // `ResetProfession`: one that has never traded has no trade without a workplace.
        if m.mark.is_none() && !matches!(m.second, 0 | NITWIT) && m.deals.as_ref().is_none_or(|d| d.worth == 0 && d.level <= 1) {
            (m.second, m.deals) = (0, None);
        }
    }
    /// `SetWalkTargetFromBlockMemory`: to a place of its own if that is farther than `close`; one it has not come to for
    /// `patience` ticks it gives up. Whether it still has it.
    fn head_for(&mut self, m: &mut Mob, cx: &Cx, p: [i32; 3], close: i32, far: i32, patience: i32) -> bool {
        if self.walk.is_some() {
            return true;
        }
        if self.cant_reach.is_some_and(|t| m.age - t > patience) {
            self.cant_reach = Some(m.age);
            return false;
        }
        let d = manhattan(m, p);
        if d > far {
            if let Some(to) = ahead_to(m, cx, 15, 7, middle(p), PI / 2.0) {
                self.walk_to(Target::At(to), PACE, close);
            }
        } else if d > close {
            self.walk_to(Target::Block(p), PACE, close);
        }
        true
    }

    // The behaviours of the activities.

    /// `RunOne`: those that can start are tried in a random order that the weights favour, until one does.
    fn one(&mut self, m: &mut Mob, cx: &mut Cx, weights: &[i32], each: impl Fn(&mut Self, &mut Mob, &mut Cx, usize) -> bool) {
        let mut left: [i32; 8] = [0; 8];
        left[..weights.len()].copy_from_slice(weights);
        while left.iter().sum::<i32>() > 0 {
            let mut n = m.random.int(left.iter().sum());
            let i = left.iter().position(|w| { n -= w; n < 0 }).unwrap_or(0);
            left[i] = 0;
            if each(self, m, cx, i) {
                return;
            }
        }
    }
    fn nothing(&mut self, m: &mut Mob, least: i32, most: i32) -> bool {
        (self.task, self.task_until) = (Some(Task::Nothing), m.age + least + m.random.int(most + 1 - least));
        true
    }
    /// `InteractWith`.
    fn interact(&mut self, m: &mut Mob, cx: &Cx, is: impl Fn(&Seen) -> bool, breeds: bool) -> bool {
        if self.walk.is_some() {
            return false;
        }
        let eye = m.eye();
        let Some(o) = cx.nearest(m, 8.0, is).filter(|o| crate::blocks::clear(cx.w, eye, [o.at[0], o.at[1] + o.eye as f64, o.at[2]])).map(|o| o.id) else { return false };
        if breeds { self.breed = Some(o) } else { self.interaction = Some(Who::Mob(o)) }
        self.look_at(m, Target::Who(Who::Mob(o)));
        self.walk_to(Target::Who(Who::Mob(o)), PACE, 2);
        true
    }
    /// `VillageBoundRandomStroll`.
    fn stroll(&mut self, m: &mut Mob, cx: &Cx, speed: f32, h: i32, v: i32) -> bool {
        if self.walk.is_some() {
            return false;
        }
        let to = match village_way(cx, m.at) {
            Some(center) => ahead_to(m, cx, h, v, center, PI / 2.0),
            None => somewhere(m, cx, h, v, None),
        };
        self.walk = to.map(|to| Walk { to: Target::At(to), speed, close: 0 });
        true
    }
    /// `SetWalkTargetFromLookTarget`.
    fn follow_look(&mut self) -> bool {
        match self.look {
            Some(t) if self.walk.is_none() => {
                self.walk_to(t, PACE, 2);
                true
            }
            _ => false,
        }
    }
    fn jump_on_bed(&mut self, m: &mut Mob) -> bool {
        let Some(bed) = self.bed.filter(|_| m.baby() && self.walk.is_none()) else { return false };
        self.walk_to(Target::Block(bed), PACE, 0);
        self.task = Some(Task::JumpOnBed { bed, patience: 100, jumps: 3 + m.random.int(4), wait: 0 });
        self.task_until = i32::MAX;
        true
    }
    /// `StrollAroundPoi`, `StrollToPoi`: near it a stroll counts as done even if it is too early for the next.
    fn about(&mut self, m: &mut Mob, cx: &Cx, timer: usize, p: [i32; 3], within: f64, to: bool) -> bool {
        if distance2(m.at, [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5]) >= within * within {
            return false;
        }
        if m.age > self.strolls[timer] {
            self.strolls[timer] = m.age + if to { 80 } else { 180 };
            self.walk = if to { Some(Walk { to: Target::Block(p), speed: 0.4, close: 1 }) } else { somewhere(m, cx, 8, 6, None).map(|at| Walk { to: Target::At(at), speed: 0.4, close: 1 }) };
        }
        true
    }

    fn idle(&mut self, m: &mut Mob, cx: &mut Cx) {
        if self.task.is_none() {
            let ready = m.willing();
            self.one(m, cx, &[2, 1, 1, 1, 1, 1, 1], |b, m, cx, i| match i {
                0 => b.interact(m, cx, |o| o.species == Species::Villager, false),
                1 => ready && b.interact(m, cx, |o| o.species == Species::Villager && o.willing, true),
                2 => b.interact(m, cx, |o| o.species == Species::Cat, false),
                3 => b.stroll(m, cx, PACE, 10, 7),
                4 => b.follow_look(),
                5 => b.jump_on_bed(m),
                _ => b.nothing(m, 30, 60),
            });
        }
        self.greet(m, cx);
        self.trade_with(m, cx);
        self.make_love(m, cx);
    }
    fn play(&mut self, m: &mut Mob, cx: &mut Cx) {
        let kids: Vec<Seen> = cx.others.iter().filter(|o| o.id != m.id && o.species == Species::Villager && o.baby && distance2(o.at, m.at) < 256.0).copied().collect();
        if kids.is_empty() {
            m.leader = None;
            if self.task.is_none() {
                self.one(m, cx, &[2, 1, 1, 1, 2, 2], |b, m, cx, i| match i {
                    0 => b.interact(m, cx, |o| o.species == Species::Villager, false),
                    1 => b.interact(m, cx, |o| o.species == Species::Cat, false),
                    2 => b.stroll(m, cx, PACE, 10, 7),
                    3 => b.follow_look(),
                    4 => b.jump_on_bed(m),
                    _ => b.nothing(m, 20, 40),
                });
            }
            return;
        }
        // `PlayTagWithOtherKids`. Whom it chases the others see as its leader.
        if self.walk.is_some() || m.random.int(10) != 0 {
            return;
        }
        if kids.iter().any(|k| k.leader == Some(m.id)) {
            if let Some(to) = somewhere(m, cx, 20, 8, None).filter(|to| is_village(cx, *to)) {
                self.walk_to(Target::At(to), 0.6, 0);
            }
            return;
        }
        let hunters = |k: &Seen| kids.iter().filter(|c| c.leader == Some(k.id)).count();
        let k = kids.iter().filter(|k| (1..=5).contains(&hunters(k))).min_by_key(|k| hunters(k)).unwrap_or(&kids[0]).id;
        m.leader = Some(k);
        self.look_at(m, Target::Who(Who::Mob(k)));
        self.walk_to(Target::Who(Who::Mob(k)), 0.6, 1);
    }
    fn work(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(p) = m.mark else { return };
        if !self.head_for(m, cx, p, 9, 100, 1200) {
            m.mark = None;
            return;
        }
        if self.task.is_none() {
            let farms = farmer(m);
            let far = distance2(m.at, [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5]);
            self.one(m, cx, &[7, 2, 5, 5, if farms { 2 } else { 5 }, if farms { 4 } else { 7 }], |b, m, cx, i| match i {
                0 => {
                    if m.age - b.worked < 300 || m.random.int(2) != 0 {
                        return false;
                    }
                    b.worked = m.age;
                    if far >= 1.73 * 1.73 {
                        return false;
                    }
                    b.look_at(m, Target::Block(p));
                    m.say(workplace(m.second).1, cx.events);
                    if farms {
                        compost(m, cx, p);
                    }
                    let age = m.age;
                    if let Some(d) = &mut m.deals {
                        d.restock(age);
                    }
                    (b.task, b.task_until) = (Some(Task::WorkAtPoi), m.age + 60);
                    true
                }
                1 => b.about(m, cx, 0, p, 4.0, false),
                2 => b.about(m, cx, 1, p, 10.0, true),
                3 if farms && !b.fields.is_empty() && far < 36.0 => {
                    // `StrollToPoiList`: to one of its fields.
                    if m.age > b.strolls[2] {
                        b.strolls[2] = m.age + 100;
                        let q = b.fields[m.random.int(b.fields.len() as i32) as usize];
                        b.walk_to(Target::Block(q), PACE, 1);
                    }
                    true
                }
                4 if farms && !b.fields.is_empty() && b.look.is_none() && b.walk.is_none() => {
                    let Some(q) = field(m, cx, true) else { return false };
                    if m.age > b.harvests {
                        b.look_at(m, Target::Block(q));
                        b.walk_to(Target::Block(q), PACE, 1);
                    }
                    (b.task, b.task_until) = (Some(Task::Harvest(Some(q))), m.age + 60);
                    true
                }
                5 if m.age % 10 == 0 && m.age >= b.bonemealed + 160 && m.count[1] > 0 && b.look.is_none() && b.walk.is_none() => {
                    let Some(q) = field(m, cx, false) else { return false };
                    b.look_at(m, Target::Block(q));
                    b.walk_to(Target::Block(q), PACE, 1);
                    m.held = Thing::named("bone_meal");
                    (b.task, b.task_until) = (Some(Task::Bonemeal(q)), m.age + 60);
                    true
                }
                _ => false,
            });
        }
        self.greet(m, cx);
    }
    fn meet(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(p) = self.meeting else { return };
        if !self.head_for(m, cx, p, 6, 100, 200) {
            self.meeting = None;
            return;
        }
        // Of a stroll and a talk the first that can be done.
        let first = m.random.int(2);
        for i in [first, 1 - first] {
            let done = if i == 0 {
                self.about(m, cx, 3, p, 40.0, false)
            } else if self.interaction.is_none() && m.random.int(100) == 0 && distance2(m.at, [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5]) < 16.0 {
                // `SocializeAtBell`.
                let id = cx.nearest(m, 32f64.sqrt(), |o| o.species == Species::Villager).map(|o| o.id);
                if let Some(id) = id {
                    self.interaction = Some(Who::Mob(id));
                    self.look_at(m, Target::Who(Who::Mob(id)));
                    self.walk_to(Target::Who(Who::Mob(id)), 0.3, 1);
                }
                id.is_some()
            } else {
                false
            };
            if done {
                break;
            }
        }
        self.greet(m, cx);
        self.trade_with(m, cx);
    }
    fn rest(&mut self, m: &mut Mob, cx: &mut Cx) {
        if let Some(h) = m.home {
            if !self.head_for(m, cx, h, 1, 150, 1200) {
                m.home = None;
                return;
            }
            // `SleepInBed`.
            let bed = [h[0] as f64 + 0.5, h[1] as f64 + 0.5, h[2] as f64 + 0.5];
            if m.is(flag::SLEEP) {
                if m.at[1] <= h[1] as f64 + 0.4 || distance2(m.at, bed) >= 1.14 * 1.14 {
                    get_up(m, cx);
                }
            } else if distance2(m.at, bed) < 4.0 && m.mount.is_none() && m.age - self.woken >= 100 && m.age > self.sleeps && Self::still(m, cx, h, Site::Bed) {
                m.set(flag::SLEEP, true);
                m.stop();
                m.at = [bed[0], h[1] as f64 + 0.5625, bed[2]];
                m.velocity = [0.0; 3];
                m.count[3] = m.age.max(1);
                m.yaw = match cx.w.block(h[0], h[1], h[2]).and_then(|id| cx.w.blocks().property(id, "facing")) {
                    Some("south") => 0.0,
                    Some("west") => 90.0,
                    Some("east") => 270.0,
                    _ => 180.0,
                };
                (m.body_yaw, m.head_yaw) = (m.yaw, m.yaw);
                (self.walk, self.moving, self.look, self.cant_reach) = (None, false, None, None);
                (self.was_asleep, self.task) = (true, None);
            }
            return;
        }
        if m.is(flag::SLEEP) {
            get_up(m, cx);
        }
        // Those without a bed.
        if self.task.is_none() {
            self.one(m, cx, &[1, 4, 2, 2], |b, m, cx, i| match i {
                0 => {
                    // `SetClosestHomeAsWalkTarget`: to any bed, though it is another's.
                    if b.walk.is_some() || m.age < b.homes || cx.paths == 0 {
                        return false;
                    }
                    let Some(p) = nearest_site(m, cx, 48.0, |s| s == Site::Bed).filter(|p| distance2(middle(*p), m.at) > 4.0) else { return false };
                    b.homes = m.age + 20 + m.random.int(20);
                    if m.finds(cx, p, 1) {
                        b.walk_to(Target::Block(p), PACE, 1);
                    }
                    true
                }
                1 => {
                    // `InsideBrownianWalk`: under a roof it goes a step this way or that.
                    let sky = |p: [i32; 3]| cx.w.light(p[0], p[1], p[2]).0 == 15;
                    let p = m.at.map(|v| v.floor() as i32);
                    if b.walk.is_some() || sky(p) {
                        return false;
                    }
                    let mut all: Vec<[i32; 3]> = (0..27).map(|i| [p[0] + i % 3 - 1, p[1] + i / 3 % 3 - 1, p[2] + i / 9 - 1]).filter(|q| !sky(*q) && path::kind(cx.w, q[0], q[1], q[2]) == path::Kind::Walkable).collect();
                    if !all.is_empty() {
                        let q = all.swap_remove(m.random.int(all.len() as i32) as usize);
                        b.walk_to(Target::Block(q), PACE, 0);
                    }
                    true
                }
                2 => {
                    // `GoToClosestVillage`.
                    let Some(center) = village_way(cx, m.at).filter(|_| b.walk.is_none()) else { return false };
                    if let Some(to) = ahead_to(m, cx, 15, 7, center, PI / 2.0) {
                        b.walk_to(Target::At(to), PACE, 4);
                    }
                    true
                }
                _ => b.nothing(m, 20, 40),
            });
        }
    }
    fn panic(&mut self, m: &mut Mob, cx: &mut Cx) {
        // `VillagerCalmDown`: whoever struck it is still near.
        let by = m.struck.filter(|_| m.age - m.struck_at < 100).and_then(|w| cx.foe(w)).map(|f| f.at);
        if !m.frightened() && self.hostile.is_none() && by.is_none_or(|p| distance2(p, m.at) > 36.0) {
            self.activity = self.scheduled(m, cx);
            return;
        }
        for from in [self.hostile, by].into_iter().flatten() {
            if self.walk.is_none() && distance2(from, m.at) < 36.0 && let Some(to) = somewhere(m, cx, 16, 7, Some(from)) {
                self.walk_to(Target::At(to), PACE * 1.5, 0);
            }
        }
        self.stroll(m, cx, PACE * 1.5, 2, 2);
    }
    /// `SetHiddenState` and `LocateHidingPlace`, after a bell was rung.
    fn hide(&mut self, m: &mut Mob, cx: &mut Cx) {
        if self.hiding.is_some() && (self.hidden > 300 || m.age > m.bell + 300) {
            (m.bell, self.hiding, self.hidden) = (0, None, 0);
            self.activity = self.scheduled(m, cx);
            return;
        }
        if self.hiding.is_some_and(|p| distance2(m.at, middle(p)) < 9.0) {
            self.hidden += 1;
        }
        if self.walk.is_none() {
            let near = nearest_site(m, cx, 3.0, |s| s == Site::Bed);
            let beds: Vec<[i32; 3]> = cx.sites.iter().filter(|s| s.1 == Site::Bed && distance2(m.at, middle(s.0)) < 1024.0).map(|s| s.0).collect();
            let any = (!beds.is_empty()).then(|| beds[m.random.int(beds.len() as i32) as usize]);
            if let Some(p) = near.or(any).or(m.home) {
                self.hiding = Some(p);
                (self.breed, self.interaction, self.look) = (None, None, None);
                if distance2(m.at, middle(p)) >= 4.0 {
                    self.walk_to(Target::Block(p), PACE * 1.25, 2);
                }
            } else {
                // Nowhere to hide.
                (m.bell, self.activity) = (0, self.scheduled(m, cx));
            }
        }
    }

    /// `SetLookAndInteract` for the player, and `ShowTradesToPlayer`: what it would give for what he holds.
    fn greet(&mut self, m: &mut Mob, cx: &Cx) {
        let p = cx.player;
        if self.interaction.is_none() && p.alive && distance2(p.at, m.at) <= 16.0 && crate::blocks::clear(cx.w, m.eye(), p.eye) {
            self.interaction = Some(Who::Player);
            self.look_at(m, Target::Who(Who::Player));
        }
        if self.interaction != Some(Who::Player) {
            return;
        }
        let gives = p.holds.zip(m.deals.as_ref()).map(|(w, d)| d.offers.iter().filter(|o| o.used < o.most && (o.wants.item == w.item || o.also.item == w.item)).filter_map(|o| Thing::of(o.gives.item)).collect::<Vec<_>>()).unwrap_or_default();
        if !gives.is_empty() && distance2(p.at, m.at) <= 17.0 {
            if self.show_until < m.age {
                self.show_until = m.age + 400;
            }
            m.held = Some(gives[(m.age / 40) as usize % gives.len()]);
        } else if self.show_until > 0 {
            (m.held, self.show_until, self.interaction) = (None, 0, None);
        }
    }
    /// `TradeWithVillager`: they gossip, and who has more than enough gives of it.
    fn trade_with(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(who) = self.interaction else { return };
        let Some(o) = (if let Who::Mob(id) = who { cx.others.iter().find(|o| o.id == id && o.species == Species::Villager && distance2(o.at, m.at) < 256.0).copied() } else { None }) else {
            if self.show_until == 0 {
                self.interaction = None;
            }
            return;
        };
        if self.trade_until == 0 {
            self.trade_until = m.age + 60;
            self.look_at(m, Target::Who(who));
            self.walk_to(Target::Who(who), PACE, 2);
        } else if m.age > self.trade_until {
            (self.trade_until, self.interaction) = (0, None);
            return;
        }
        if distance2(o.at, m.at) > 5.0 {
            return;
        }
        self.look_at(m, Target::Who(who));
        if m.age - self.gossiped >= 1200 {
            self.gossiped = m.age;
            golem(m, cx, 5);
        }
        if m.count[0] >= 24 && (farmer(m) || o.hungry) {
            // `throwHalfStack`, of its bread.
            let n = match m.count[0] / 4 {
                n if n > 32 => n / 2,
                n if n > 24 => n - 24,
                _ => 0,
            };
            if n > 0 {
                m.count[0] -= n * 4;
                cx.events.push(Event::Drop { name: "bread", count: n.min(64) as u8, at: [(m.at[0] + o.at[0]) / 2.0, m.at[1] + 0.8, (m.at[2] + o.at[2]) / 2.0] });
            }
        }
    }
    /// `VillagerMakeLove`.
    fn make_love(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(id) = self.breed else { return };
        let o = cx.others.iter().find(|o| o.id == id && o.willing && distance2(o.at, m.at) < 256.0).copied().filter(|_| m.willing());
        let Some(o) = o.filter(|_| self.birth == 0 || m.age <= self.birth) else {
            (self.breed, self.birth) = (None, 0);
            return;
        };
        let who = Target::Who(Who::Mob(id));
        if self.birth == 0 {
            self.birth = m.age + 275 + m.random.int(50);
            self.look_at(m, who);
            self.walk_to(who, PACE, 2);
        }
        if distance2(o.at, m.at) > 5.0 {
            return;
        }
        self.look_at(m, who);
        self.walk_to(who, PACE, 2);
        if m.age < self.birth {
            if m.random.int(35) == 0 {
                cx.events.push(Event::Dust { dust: Bit::Heart, at: [m.at[0], m.at[1] + 1.6, m.at[2]], spread: 0.5, count: 5 });
            }
            return;
        }
        (self.breed, self.birth) = (None, 0);
        m.count[0] -= 12;
        // `tryToGiveBirth`: only where there is a bed left for the child.
        let mut beds: Vec<[i32; 3]> = cx.sites.iter().filter(|s| s.1 == Site::Bed && Some(s.0) != m.home && distance2(m.at, middle(s.0)) < 2304.0 && !cx.others.iter().any(|o| o.home == Some(s.0))).map(|s| s.0).collect();
        beds.sort_by(|a, b| distance2(m.at, middle(*a)).total_cmp(&distance2(m.at, middle(*b))));
        if !beds.into_iter().take(3).any(|b| m.finds(cx, b, 1)) {
            cx.events.push(Event::Dust { dust: Bit::Angry, at: [m.at[0], m.at[1] + 1.8, m.at[2]], spread: 0.4, count: 4 });
            return;
        }
        m.growth = 6000;
        cx.events.push(Event::Dust { dust: Bit::Heart, at: [m.at[0], m.at[1] + 1.6, m.at[2]], spread: 0.5, count: 3 });
        cx.events.push(Event::Baby { species: Species::Villager, at: m.at, color: 0, look: m.look, partner: o.id });
    }

    /// One tick of what goes on.
    fn go_on(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(task) = self.task else { return };
        if m.age > self.task_until {
            self.end(m, task);
            return;
        }
        match task {
            Task::Nothing => {}
            Task::WorkAtPoi => {
                if m.mark.is_none_or(|p| distance2(m.at, [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5]) >= 1.73 * 1.73) {
                    self.end(m, task);
                }
            }
            Task::Harvest(None) => {}
            Task::Harvest(Some(q)) => {
                if distance2(m.at, [q[0] as f64 + 0.5, q[1] as f64 + 0.5, q[2] as f64 + 0.5]) >= 1.0 || m.age <= self.harvests {
                    return;
                }
                match crop(cx, q) {
                    Some(Some((age, most))) if age == most => cx.events.push(Event::Reap { at: q }),
                    Some(None) if m.count[6] > 0 && cx.block([q[0], q[1] - 1, q[2]]) == "farmland" => {
                        m.count[6] -= 1;
                        let what = ["wheat", "carrots", "potatoes", "beetroots"][m.color.min(3) as usize];
                        cx.events.push(Event::Put { at: q, name: format!("{what}[age=0]"), loud: false });
                        m.say("item.crop.plant", cx.events);
                    }
                    _ => {
                        let next = field(m, cx, true).filter(|n| *n != q);
                        self.task = Some(Task::Harvest(next));
                        if let Some(n) = next {
                            self.harvests = m.age + 20;
                            self.walk_to(Target::Block(n), PACE, 1);
                            self.look_at(m, Target::Block(n));
                        }
                    }
                }
            }
            Task::Bonemeal(q) => {
                if (self.task_until - m.age) % 40 != 0 || distance2(m.at, [q[0] as f64 + 0.5, q[1] as f64 + 0.5, q[2] as f64 + 0.5]) >= 1.0 || m.count[1] == 0 {
                    return;
                }
                if let Some(Some((age, most))) = crop(cx, q) && age < most {
                    m.count[1] -= 1;
                    let new = (age + 2 + m.random.int(4)).min(most);
                    let block = cx.block(q).to_string();
                    cx.events.push(Event::Put { at: q, name: format!("{block}[age={new}]"), loud: false });
                    cx.events.push(Event::Dust { dust: Bit::Happy, at: middle(q), spread: 0.5, count: 8 });
                }
                if let Some(n) = field(m, cx, false) {
                    self.task = Some(Task::Bonemeal(n));
                    self.walk_to(Target::Block(n), PACE, 1);
                    self.look_at(m, Target::Block(n));
                }
            }
            Task::JumpOnBed { bed, mut patience, mut jumps, mut wait } => {
                let is_bed = |p: [i32; 3]| cx.block(p).ends_with("_bed");
                let p = m.at.map(|v| v.floor() as i32);
                let on = is_bed(p);
                let over = on || is_bed([p[0], p[1] - 1, p[2]]);
                if !is_bed(bed) || !m.baby() || !over && patience <= 0 || over && jumps <= 0 {
                    self.end(m, task);
                    return;
                }
                if !over {
                    patience -= 1;
                } else if wait > 0 {
                    wait -= 1;
                } else if on && m.on_ground {
                    m.jump = true;
                    (jumps, wait) = (jumps - 1, 5);
                }
                self.task = Some(Task::JumpOnBed { bed, patience, jumps, wait });
            }
        }
    }
    fn end(&mut self, m: &mut Mob, task: Task) {
        self.task = None;
        match task {
            Task::Harvest(_) => {
                (self.look, self.walk) = (None, None);
                self.harvests = m.age + 40;
            }
            Task::Bonemeal(_) => {
                m.held = None;
                self.bonemealed = m.age;
            }
            _ => {}
        }
    }
    /// `SetEntityLookTarget`, one of several: all kinds of beings, or only their own and the player.
    fn watch(&mut self, m: &mut Mob, cx: &mut Cx, all: bool) {
        use super::super::Class as C;
        if m.age < self.watch_until || self.look.is_some() || m.is(flag::SLEEP) {
            return;
        }
        let weights: &[i32] = if all { &[8, 2, 2, 3, 3, 2] } else { &[0, 2, 2, 0, 0, 8] };
        self.one(m, cx, weights, |b, m, cx, i| {
            let eye = m.eye();
            let sees = |e: [f64; 3]| crate::blocks::clear(cx.w, eye, e);
            let who = match i {
                0 => cx.nearest(m, 8.0, |o| o.species == Species::Cat),
                1 => cx.nearest(m, 8.0, |o| o.species == Species::Villager),
                2 => {
                    let near = cx.player.alive && distance2(cx.player.at, m.at) <= 64.0 && sees(cx.player.eye);
                    if near {
                        b.look_at(m, Target::Who(Who::Player));
                    }
                    return near;
                }
                3 => cx.nearest(m, 8.0, |o| matches!(o.species.kind().class, C::Creature | C::Monster)),
                4 => cx.nearest(m, 8.0, |o| matches!(o.species.kind().class, C::Water | C::Axolotl | C::Cave | C::Fish)),
                _ => {
                    b.watch_until = m.age + 30 + m.random.int(31);
                    return true;
                }
            };
            let Some(id) = who.filter(|o| sees([o.at[0], o.at[1] + o.eye as f64, o.at[2]])).map(|o| o.id) else { return false };
            b.look_at(m, Target::Who(Who::Mob(id)));
            true
        });
    }
    /// `UpdateActivityFromSchedule`: work needs a workplace and a meeting a bell, or it idles.
    fn scheduled(&self, m: &Mob, cx: &Cx) -> Activity {
        match hour(m, cx) {
            Hour::Rest => Activity::Rest,
            Hour::Play => Activity::Play,
            Hour::Work if m.mark.is_some() => Activity::Work,
            Hour::Meet if self.meeting.is_some() => Activity::Meet,
            _ => Activity::Idle,
        }
    }
}

impl Goal for Brain {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK
    }
    fn every_tick(&self) -> bool {
        true
    }
    fn can_use(&mut self, _: &mut Mob, _: &mut Cx) -> bool {
        true
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
        (self.walk, self.moving) = (None, false);
    }
    /// `Brain.tick`: the senses, then what may start, the core before the activity, then what runs.
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        self.sense(m, cx);
        // `VillagerPanicTrigger`.
        if m.frightened() || self.hostile.is_some() {
            if self.activity != Activity::Panic {
                m.stop();
                (self.walk, self.moving, self.look, self.breed, self.interaction) = (None, false, None, None, None);
                if let Some(t) = self.task {
                    self.end(m, t);
                }
                self.activity = Activity::Panic;
            }
            if m.age % 100 == 0 {
                golem(m, cx, 3);
            }
        } else if m.bell > 0 && self.activity != Activity::Hide {
            self.activity = Activity::Hide;
            m.stop();
            (self.walk, self.moving) = (None, false);
        } else if !matches!(self.activity, Activity::Panic | Activity::Hide) {
            let now = self.scheduled(m, cx);
            if now != self.activity {
                self.activity = now;
                // What only belongs to the old one is forgotten (`eraseMemoriesForOtherActivitesThan`).
                (self.breed, self.birth) = (None, 0);
            }
        }
        // `WakeUp`.
        if self.activity != Activity::Rest && m.is(flag::SLEEP) {
            get_up(m, cx);
        }
        self.places(m, cx);
        match self.activity {
            Activity::Idle => self.idle(m, cx),
            Activity::Work => self.work(m, cx),
            Activity::Play => self.play(m, cx),
            Activity::Meet => self.meet(m, cx),
            Activity::Rest => self.rest(m, cx),
            Activity::Panic => self.panic(m, cx),
            Activity::Hide => self.hide(m, cx),
        }
        self.watch(m, cx, matches!(self.activity, Activity::Idle | Activity::Play | Activity::Meet));
        if !m.is(flag::SLEEP) {
            self.walk_on(m, cx);
            self.go_on(m, cx);
            self.look_on(m, cx);
        }
    }
}

/// `SetEntityEvent` 14: something has come right for it.
fn cheer(m: &Mob, cx: &mut Cx) {
    cx.events.push(Event::Dust { dust: Bit::Happy, at: [m.at[0], m.at[1] + 1.2, m.at[2]], spread: 0.6, count: 5 });
}
fn nearest_site(m: &Mob, cx: &Cx, far: f64, is: impl Fn(Site) -> bool) -> Option<[i32; 3]> {
    let away = |p: [i32; 3]| distance2(m.at, middle(p));
    cx.sites.iter().filter(|s| is(s.1) && away(s.0) <= far * far).map(|s| s.0).min_by(|a, b| away(*a).total_cmp(&away(*b)))
}
/// `findSectionClosestToVillage`: where to for one that is not in a village.
fn village_way(cx: &Cx, at: [f64; 3]) -> Option<[f64; 3]> {
    let here = at.map(|v| v.floor() as i32);
    (sections(cx, here) > 1).then(|| used(cx).min_by(|a, b| distance2(middle(*a), at).total_cmp(&distance2(middle(*b), at))).map(middle)).flatten()
}
/// Ripe or bare ground beside it (`HarvestFarmland`), or what is not ripe yet (`UseBonemeal`).
fn field(m: &mut Mob, cx: &Cx, ripe: bool) -> Option<[i32; 3]> {
    let p = m.at.map(|v| v.floor() as i32);
    let mut n = 0;
    let mut found = None;
    for (x, y, z) in (-1..=1).flat_map(|x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| (x, y, z)))) {
        let q = [p[0] + x, p[1] + y, p[2] + z];
        let Some(age) = crop(cx, q) else { continue };
        let good = match age {
            Some((age, most)) => (age == most) == ripe,
            None => ripe && cx.block([q[0], q[1] - 1, q[2]]) == "farmland" && m.count[6] > 0,
        };
        if good {
            n += 1;
            if m.random.int(n) == 0 {
                found = Some(q);
            }
        }
    }
    found
}
/// `LivingEntity.stopSleeping`: it stands beside its bed, or on it where there is no room (`BedBlock.findStandUpPosition`).
fn get_up(m: &mut Mob, cx: &Cx) {
    m.set(flag::SLEEP, false);
    let Some(h) = m.home else {
        m.at[1] += 0.1;
        return;
    };
    let foot = match cx.w.block(h[0], h[1], h[2]).and_then(|id| cx.w.blocks().property(id, "facing")) {
        Some("south") => [0, -1],
        Some("west") => [1, 0],
        Some("east") => [-1, 0],
        _ => [0, 1],
    };
    let side = [foot[1], foot[0]];
    let spots = [[side[0], side[1]], [-side[0], -side[1]], [side[0] + foot[0], side[1] + foot[1]], [foot[0] - side[0], foot[1] - side[1]], [foot[0] * 2, foot[1] * 2], [-foot[0], -foot[1]]];
    let open = |p: [i32; 3]| cx.w.info(p[0], p[1], p[2]).is_some_and(|i| i.boxes.is_empty() && !i.fluid);
    let spot = spots.iter().map(|s| [h[0] + s[0], h[1], h[2] + s[1]]).find(|p| open(*p) && open([p[0], p[1] + 1, p[2]]) && cx.w.info(p[0], p[1] - 1, p[2]).is_some_and(|i| i.solid()));
    m.at = spot.map_or([h[0] as f64 + 0.5, h[1] as f64 + 0.6, h[2] as f64 + 0.5], middle);
}
