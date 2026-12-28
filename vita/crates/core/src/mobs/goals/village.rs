//! Villagers, after `VillagerGoalPackages`: they work, meet, play and sleep by the time of day.
use super::own::middle;
use super::*;

/// What a villager may have a use for, `PoiTypes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Site {
    /// The head of a bed.
    Bed,
    Bell,
    /// Where a trade is done, by its number in `looks::TRADES`.
    Job(u8),
}
impl Site {
    /// What a block is to them, by its whole name.
    pub fn of(name: &str) -> Option<Self> {
        let block = name.split('[').next().unwrap_or("");
        if block.ends_with("_bed") {
            return name.contains("part=head").then_some(Self::Bed);
        }
        if block == "bell" {
            return Some(Self::Bell);
        }
        (1..crate::looks::TRADES.len() as u8).find(|&t| t != NITWIT && workplace(t).0.split('|').any(|b| b == block)).map(Self::Job)
    }
}
const NITWIT: u8 = 11;
/// What each trade works at, and how that sounds.
fn workplace(trade: u8) -> (&'static str, &'static str) {
    match crate::looks::TRADES[trade as usize % crate::looks::TRADES.len()] {
        "armorer" => ("blast_furnace", "entity.villager.work_armorer"),
        "butcher" => ("smoker", "entity.villager.work_butcher"),
        "cartographer" => ("cartography_table", "entity.villager.work_cartographer"),
        "cleric" => ("brewing_stand", "entity.villager.work_cleric"),
        "farmer" => ("composter", "entity.villager.work_farmer"),
        "fisherman" => ("barrel", "entity.villager.work_fisherman"),
        "fletcher" => ("fletching_table", "entity.villager.work_fletcher"),
        "leatherworker" => ("cauldron|water_cauldron|lava_cauldron|powder_snow_cauldron", "entity.villager.work_leatherworker"),
        "librarian" => ("lectern", "entity.villager.work_librarian"),
        "mason" => ("stonecutter", "entity.villager.work_mason"),
        "shepherd" => ("loom", "entity.villager.work_shepherd"),
        "toolsmith" => ("smithing_table", "entity.villager.work_toolsmith"),
        "weaponsmith" => ("grindstone", "entity.villager.work_weaponsmith"),
        _ => ("", ""),
    }
}
fn farmer(m: &Mob) -> bool {
    crate::looks::TRADES[m.second as usize % crate::looks::TRADES.len()] == "farmer"
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hour {
    Idle,
    Work,
    Meet,
    Play,
    Rest,
}
/// `timeline/villager_schedule`.
fn hour(m: &Mob, cx: &Cx) -> Hour {
    match (m.baby(), cx.time) {
        (_, 0..10 | 12000..) => Hour::Rest,
        (true, 3000..6000 | 10000..) => Hour::Play,
        (false, 2000..9000) if m.mark.is_some() => Hour::Work,
        (false, 9000..11000) if bell(m, cx).is_some() => Hour::Meet,
        _ => Hour::Idle,
    }
}
fn bell(m: &Mob, cx: &Cx) -> Option<[i32; 3]> {
    cx.sites.iter().filter(|s| s.1 == Site::Bell).map(|s| s.0).filter(|p| distance2(m.at, middle(*p)) < 48.0 * 48.0).min_by(|a, b| distance2(m.at, middle(*a)).total_cmp(&distance2(m.at, middle(*b))))
}
fn manhattan(m: &Mob, p: [i32; 3]) -> i32 {
    (0..3).map(|i| (m.at[i].floor() as i32 - p[i]).abs()).sum()
}
/// `VillagerHostilesSensor`: the nearest of those it fears, each from its own distance.
fn hostile(m: &Mob, cx: &Cx) -> Option<[f64; 3]> {
    use Species as S;
    let eye = m.eye();
    cx.nearest(m, 15.0, |o| {
        let far = match o.species {
            S::Zombie | S::Husk | S::Drowned | S::Frostbite | S::ZombieVillager | S::Vex => 8.0,
            S::Vindicator => 10.0,
            S::Evoker | S::Ravager => 12.0,
            S::Pillager => 15.0,
            _ => return false,
        };
        distance2(o.at, m.at) <= far * far && crate::blocks::clear(cx.w, eye, [o.at[0], o.at[1] + o.eye as f64, o.at[2]])
    })
    .map(|o| o.at)
}
/// `Villager.spawnGolemIfNeeded`.
fn golem(m: &mut Mob, cx: &mut Cx, agree: usize) {
    if !m.wants_golem() {
        return;
    }
    let near = |o: &&Seen| (0..3).all(|i| (o.at[i] - m.at[i]).abs() < if i == 1 { 11.0 } else { 10.6 });
    if 1 + cx.others.iter().filter(|o| o.id != m.id && o.species == Species::Villager && o.wants_golem).filter(near).take(4).count() < agree {
        return;
    }
    let p = m.at.map(|v| v.floor() as i32);
    for _ in 0..10 {
        let (x, z) = (p[0] + m.random.int(17) - 8, p[2] + m.random.int(17) - 8);
        let found = (p[1] - 6..=p[1] + 6).rev().find(|&y| cx.w.info(x, y - 1, z).is_some_and(|i| i.solid()) && super::super::ways::room(cx.w, Species::IronGolem, 1.0, [x, y, z]));
        if let Some(y) = found {
            cx.events.push(Event::Birth { species: Species::IronGolem, at: middle([x, y, z]), size: 1, look: 0, baby: false, by: m.id });
            m.count[7] = m.age + 599;
            return;
        }
    }
}

/// `VillagerPanicTrigger` and the panic activity: away from what it fears, and in threes they call for a golem.
#[derive(Clone, Debug)]
pub(super) struct Flee;
impl Goal for Flee {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK | JUMP
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.frightened() || hostile(m, cx).is_some()
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        // `VillagerCalmDown`: whoever struck it is still near.
        let by = m.struck.and_then(|w| cx.foe(w)).is_some_and(|f| distance2(f.at, m.at) <= 36.0);
        m.frightened() || by || hostile(m, cx).is_some()
    }
    fn start(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        m.stop();
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        if m.age % 100 < 2 {
            golem(m, cx, 3);
        }
        if !m.idle_nav() || cx.paths == 0 {
            return;
        }
        let near = |at: &[f64; 3]| distance2(*at, m.at) < 36.0;
        let from = hostile(m, cx).filter(near).or_else(|| m.struck.and_then(|w| cx.foe(w)).map(|f| f.at).filter(near));
        let to = if from.is_some() { somewhere(m, cx, 16, 7, from) } else { somewhere(m, cx, 2, 2, None) };
        if let Some(to) = to {
            m.go_to(cx, to, 0, 0.75);
        }
    }
}

/// `SleepInBed`, and the way there. The bed is `Mob::home`.
#[derive(Clone, Debug, Default)]
pub(super) struct Bed(i32);
impl Goal for Bed {
    copy!();
    fn flags(&self) -> u8 {
        MOVE | LOOK | JUMP
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        m.age >= self.0 && m.home.is_some() && hour(m, cx) == Hour::Rest
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        hour(m, cx) == Hour::Rest && m.home.is_some_and(|h| !m.is(flag::SLEEP) || distance2(m.at, middle(h)) < 1.3)
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        if m.is(flag::SLEEP) {
            m.set(flag::SLEEP, false);
            m.at[1] += 0.3;
        }
        self.0 = m.age + 100;
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some(h) = m.home else { return };
        if m.is(flag::SLEEP) {
            m.moving = Move::Wait;
        } else if distance2(m.at, [h[0] as f64 + 0.5, h[1] as f64 + 0.5, h[2] as f64 + 0.5]) < 4.0 {
            m.set(flag::SLEEP, true);
            m.stop();
            m.at = [h[0] as f64 + 0.5, h[1] as f64 + 0.5625, h[2] as f64 + 0.5];
            m.velocity = [0.0; 3];
            m.count[3] = m.age.max(1);
            m.yaw = match cx.w.block(h[0], h[1], h[2]).and_then(|id| cx.w.blocks().property(id, "facing")) {
                Some("south") => 0.0,
                Some("west") => 90.0,
                Some("east") => 270.0,
                _ => 180.0,
            };
            (m.body_yaw, m.head_yaw) = (m.yaw, m.yaw);
        } else if m.idle_nav() {
            m.go_to(cx, middle(h), 1, 0.5);
        }
    }
}

/// `AcquirePoi`, `ValidateNearbyPoi`, `ResetProfession`: finds itself a bed and a workplace, and takes up its trade.
/// The workplace is `Mob::mark`.
#[derive(Clone, Debug)]
pub(super) struct Settle {
    next: i32,
    /// Where it goes to take up a trade.
    to: Option<([i32; 3], u8)>,
}
impl Settle {
    pub(super) fn new() -> Self {
        Self { next: 40, to: None }
    }
    /// The nearest that nobody else has and that there is a way to.
    fn free(m: &Mob, cx: &mut Cx, is: impl Fn(Site) -> bool, taken: impl Fn(&Seen) -> Option<[i32; 3]>) -> Option<([i32; 3], Site)> {
        let mut near: Vec<(f64, [i32; 3], Site)> = cx.sites.iter().filter(|s| is(s.1) && !cx.others.iter().any(|o| o.id != m.id && taken(o) == Some(s.0))).map(|s| (distance2(m.at, middle(s.0)), s.0, s.1)).filter(|s| s.0 < 48.0 * 48.0).collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        near.into_iter().take(5).find(|s| s.0 < 4.0 || m.reaches(cx, middle(s.1))).map(|s| (s.1, s.2))
    }
}
impl Goal for Settle {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if m.age < self.next || cx.paths == 0 {
            return false;
        }
        self.next = m.age + 20 + m.random.int(20);
        let is = |p: [i32; 3], want: Site| cx.w.block(p[0], p[1], p[2]).is_none_or(|id| Site::of(&cx.w.blocks().names[id as usize]) == Some(want));
        // What it had may be gone.
        if m.home.is_some_and(|h| !is(h, Site::Bed)) {
            m.home = None;
        }
        if m.mark.is_some_and(|p| !is(p, Site::Job(m.second))) {
            m.mark = None;
        }
        if m.home.is_none() {
            m.home = Self::free(m, cx, |s| s == Site::Bed, |o| o.home).map(|f| f.0);
            self.next += if m.home.is_none() { 80 } else { 0 };
            return false;
        }
        if m.mark.is_some() || m.baby() || m.second == NITWIT || hour(m, cx) == Hour::Rest {
            return false;
        }
        let trade = m.second;
        self.to = Self::free(m, cx, |s| matches!(s, Site::Job(t) if trade == 0 || t == trade), |o| o.mark).and_then(|(p, s)| if let Site::Job(t) = s { Some((p, t)) } else { None });
        if self.to.is_none() {
            self.next += 80;
            // One that has never traded has no trade without a workplace.
            if m.age > 600 && m.deals.as_ref().is_none_or(|d| d.worth == 0 && d.level == 1) {
                (m.second, m.deals) = (0, None);
            }
        }
        self.to.is_some_and(|(p, _)| manhattan(m, p) <= 2 || m.go_to(cx, middle(p), 1, 0.5))
    }
    fn can_continue(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        self.to.is_some_and(|(p, _)| !cx.others.iter().any(|o| o.id != m.id && o.mark == Some(p)) && (!m.idle_nav() || distance2(m.at, middle(p)) < 6.0))
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        let Some((p, trade)) = self.to else { return };
        if distance2(m.at, middle(p)) < 6.0 {
            if m.second != trade {
                cx.events.push(Event::Dust { dust: Bit::Happy, at: [m.at[0], m.at[1] + 1.2, m.at[2]], spread: 0.6, count: 5 });
            }
            (m.mark, m.second, self.to) = (Some(p), trade, None);
            m.stop();
        }
    }
}

/// What it may do at each time of its day.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    Wait,
    Go,
    /// To another one, to talk; or to have a child with.
    Visit(u32),
    Love(u32),
    /// A child on a bed.
    Bounce([i32; 3]),
    Harvest([i32; 3]),
    Feed([i32; 3]),
}
/// The `RunOne`s of a villager's activities.
#[derive(Clone, Debug)]
pub(super) struct Routine {
    act: Act,
    until: i32,
    /// When it last worked, strolled about its workplace and went back to it, and may harvest again.
    worked: i32,
    strolled: i32,
    returned: i32,
    farmed: i32,
    /// When it last talked.
    talked: i32,
}
impl Routine {
    pub(super) fn new() -> Self {
        Self { act: Act::Wait, until: 0, worked: -300, strolled: -200, returned: -100, farmed: 0, talked: -1200 }
    }
    /// One of these, at random, until one can be done. `weights` and `each` belong together.
    fn one(&mut self, m: &mut Mob, cx: &mut Cx, weights: &[i32], each: impl Fn(&mut Self, &mut Mob, &mut Cx, usize) -> bool) -> bool {
        let mut left = weights.to_vec();
        while left.iter().sum::<i32>() > 0 {
            let mut n = m.random.int(left.iter().sum());
            let i = left.iter().position(|w| { n -= w; n < 0 }).unwrap_or(0);
            left[i] = 0;
            if each(self, m, cx, i) {
                return true;
            }
        }
        false
    }
    fn go(&mut self, m: &mut Mob, cx: &mut Cx, to: Option<[f64; 3]>, close: i32, speed: f32) -> bool {
        self.act = Act::Go;
        self.until = m.age + 150 + m.random.int(100);
        to.is_some_and(|to| m.go_to(cx, to, close, speed))
    }
    fn wait(&mut self, m: &mut Mob, least: i32, most: i32) -> bool {
        self.act = Act::Wait;
        self.until = m.age + least + m.random.int(most - least + 1);
        true
    }
    /// `VillageBoundRandomStroll`: about the village, or back to it.
    fn stroll(&mut self, m: &mut Mob, cx: &mut Cx, speed: f32) -> bool {
        let home = m.home.or(m.mark).map(middle).filter(|h| distance2(*h, m.at) > 48.0 * 48.0);
        let to = match home {
            Some(h) => ahead_to(m, cx, 10, 7, h, PI / 2.0),
            None => somewhere(m, cx, 10, 7, None),
        };
        self.go(m, cx, to, 0, speed)
    }
    /// `InteractWith`.
    fn visit(&mut self, m: &mut Mob, cx: &mut Cx, is: impl Fn(&Seen) -> bool, love: bool) -> bool {
        let Some((id, at)) = cx.nearest(m, 8.0, is).map(|o| (o.id, o.at)) else { return false };
        if distance2(at, m.at) > 5.0 && !self.go(m, cx, Some(at), 2, 0.5) {
            return false;
        }
        self.act = if love { Act::Love(id) } else { Act::Visit(id) };
        self.until = m.age + if love { 275 + m.random.int(50) } else { 60 + m.random.int(60) };
        true
    }
    fn bounce(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if !m.baby() {
            return false;
        }
        let bed = cx.sites.iter().filter(|s| s.1 == Site::Bed).map(|s| s.0).filter(|p| distance2(middle(*p), m.at) < 256.0).min_by(|a, b| distance2(middle(*a), m.at).total_cmp(&distance2(middle(*b), m.at)));
        let Some(p) = bed else { return false };
        if !self.go(m, cx, Some(middle(p)), 1, 0.5) {
            return false;
        }
        (self.act, self.until) = (Act::Bounce(p), m.age + 200);
        true
    }
    /// Ripe or bare ground beside it. `HarvestFarmland`, and what is not ripe, `UseBonemeal`.
    fn field(m: &mut Mob, cx: &Cx, ripe: bool) -> Option<[i32; 3]> {
        let p = m.at.map(|v| (v + 0.1).floor() as i32);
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
    fn work(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let Some(p) = m.mark else { return false };
        if manhattan(m, p) > 9 {
            return self.go(m, cx, Some(middle(p)), 9, 0.5);
        }
        let farms = farmer(m);
        let far = distance2(m.at, [p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5]);
        self.one(m, cx, &[7, 2, 5, 5, if farms { 2 } else { 5 }, if farms { 4 } else { 7 }], |s, m, cx, i| match i {
            0 => {
                if m.age - s.worked < 300 || m.random.int(2) != 0 || far > 1.73 * 1.73 {
                    return false;
                }
                s.worked = m.age;
                m.look_at([p[0] as f64 + 0.5, p[1] as f64 + 0.5, p[2] as f64 + 0.5], 10.0, 40.0);
                m.say(workplace(m.second).1, cx.events);
                let age = m.age;
                if let Some(d) = &mut m.deals {
                    d.restock(age);
                }
                if farms {
                    compost(m, cx, p);
                }
                s.wait(m, 40, 60)
            }
            1 if far < 16.0 => {
                if m.age - s.strolled > 180 {
                    s.strolled = m.age;
                    let to = somewhere(m, cx, 8, 6, None);
                    s.go(m, cx, to, 1, 0.4);
                }
                true
            }
            2 if far < 100.0 => {
                if m.age - s.returned > 80 {
                    s.returned = m.age;
                    s.go(m, cx, Some(middle(p)), 1, 0.4);
                }
                true
            }
            // `SecondaryPoiSensor`: a farmer's fields.
            3 if farms => {
                let o = m.at.map(|v| v.floor() as i32);
                let q = (0..12).map(|_| [o[0] + m.random.int(9) - 4, o[1] + m.random.int(5) - 2, o[2] + m.random.int(9) - 4]).find(|q| cx.block(*q) == "farmland");
                let to = q.map(|q| middle([q[0], q[1] + 1, q[2]]));
                s.go(m, cx, to, 1, 0.5)
            }
            4 if farms && m.age > s.farmed => {
                let Some(q) = Self::field(m, cx, true) else { return false };
                m.go_to(cx, middle(q), 1, 0.5);
                (s.act, s.until) = (Act::Harvest(q), m.age + 200);
                true
            }
            5 if farms && m.count[1] > 0 => {
                let Some(q) = Self::field(m, cx, false) else { return false };
                m.go_to(cx, middle(q), 1, 0.5);
                (s.act, s.until) = (Act::Feed(q), m.age + 80);
                m.held = Thing::named("bone_meal");
                true
            }
            _ => false,
        })
    }
    fn idle(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        use Species as S;
        let ready = m.willing();
        self.one(m, cx, &[2, 1, 1, 1, 1, 1, 1], |s, m, cx, i| match i {
            0 => s.visit(m, cx, |o| o.species == S::Villager && !o.sits, false),
            1 => ready && s.visit(m, cx, |o| o.species == S::Villager && o.willing, true),
            2 => s.visit(m, cx, |o| o.species == S::Cat, false),
            3 => s.stroll(m, cx, 0.5),
            4 => {
                let to = cx.foe(Who::Player).filter(|f| distance2(f.at, m.at) < 64.0).map(|f| f.at);
                s.go(m, cx, to, 2, 0.5)
            }
            5 => s.bounce(m, cx),
            _ => s.wait(m, 30, 60),
        })
    }
    fn play(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        // `PlayTagWithOtherKids`.
        let kids: Vec<Seen> = cx.others.iter().filter(|o| o.id != m.id && o.species == Species::Villager && o.baby && distance2(o.at, m.at) < 256.0).copied().collect();
        if !kids.is_empty() {
            if m.random.int(5) != 0 {
                return false;
            }
            m.leader = None;
            if kids.iter().any(|k| k.leader == Some(m.id)) {
                let to = somewhere(m, cx, 20, 8, None);
                return self.go(m, cx, to, 0, 0.6);
            }
            let chased = kids.iter().find(|k| (1..=5).contains(&kids.iter().filter(|c| c.leader == Some(k.id)).count()));
            let k = chased.unwrap_or(&kids[m.random.int(kids.len() as i32) as usize]);
            m.leader = Some(k.id);
            return self.go(m, cx, Some(k.at), 1, 0.6);
        }
        m.leader = None;
        self.one(m, cx, &[2, 1, 1, 1, 2, 2], |s, m, cx, i| match i {
            0 => s.visit(m, cx, |o| o.species == Species::Villager, false),
            1 => s.visit(m, cx, |o| o.species == Species::Cat, false),
            2 => s.stroll(m, cx, 0.5),
            3 => {
                let to = cx.foe(Who::Player).filter(|f| distance2(f.at, m.at) < 64.0).map(|f| f.at);
                s.go(m, cx, to, 2, 0.5)
            }
            4 => s.bounce(m, cx),
            _ => s.wait(m, 20, 40),
        })
    }
    fn meet(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let Some(p) = bell(m, cx) else { return false };
        if manhattan(m, p) > 6 {
            return self.go(m, cx, Some(middle(p)), 6, 0.5);
        }
        if m.random.int(2) == 0 {
            if m.age - self.strolled <= 180 {
                return false;
            }
            self.strolled = m.age;
            let to = somewhere(m, cx, 8, 6, None);
            return self.go(m, cx, to, 1, 0.4);
        }
        // `SocializeAtBell`.
        if m.random.int(50) != 0 || distance2(m.at, middle(p)) > 16.0 {
            return false;
        }
        let Some((id, at)) = cx.nearest(m, 5.65, |o| o.species == Species::Villager).map(|o| (o.id, o.at)) else { return false };
        m.go_to(cx, at, 1, 0.3);
        (self.act, self.until) = (Act::Visit(id), m.age + 60 + m.random.int(60));
        true
    }
    /// Those without a bed: under a roof, `InsideBrownianWalk`.
    fn homeless(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        let p = m.at.map(|v| v.floor() as i32);
        let covered = |cx: &Cx, p: [i32; 3]| cx.w.light(p[0], p[1] + 1, p[2]).0 < 15;
        self.one(m, cx, &[1, 4, 2, 2], |s, m, cx, i| match i {
            0 => {
                let bed = cx.sites.iter().filter(|b| b.1 == Site::Bed).map(|b| middle(b.0)).filter(|b| distance2(*b, m.at) > 4.0).min_by(|a, b| distance2(*a, m.at).total_cmp(&distance2(*b, m.at)));
                s.go(m, cx, bed, 1, 0.5)
            }
            1 if covered(cx, p) => {
                let q = (0..8).map(|_| [p[0] + m.random.int(3) - 1, p[1] + m.random.int(3) - 1, p[2] + m.random.int(3) - 1]).find(|q| covered(cx, *q) && path::kind(cx.w, q[0], q[1], q[2]) == path::Kind::Walkable);
                s.go(m, cx, q.map(middle), 0, 0.5)
            }
            3 => s.wait(m, 20, 40),
            _ => false,
        })
    }
}
/// `Some(None)` for air, `Some(Some(age, most))` for a crop, `None` for anything else.
#[allow(clippy::option_option)]
fn crop(cx: &Cx, p: [i32; 3]) -> Option<Option<(i32, i32)>> {
    let id = cx.w.block(p[0], p[1], p[2])?;
    if id == 0 {
        return Some(None);
    }
    let most = match cx.block(p) {
        "wheat" | "carrots" | "potatoes" => 7,
        "beetroots" => 3,
        _ => return None,
    };
    Some(Some((cx.w.blocks().property(id, "age")?.parse().ok()?, most)))
}
/// `WorkAtComposter`: bread of its wheat, and its seeds into the composter, which gives bone meal.
fn compost(m: &mut Mob, cx: &mut Cx, p: [i32; 3]) {
    let bread = (m.count[4] / 3).min(3);
    m.count[4] -= bread * 3;
    m.count[0] += bread * 4;
    let Some(id) = cx.w.block(p[0], p[1], p[2]) else { return };
    let Some(old) = cx.w.blocks().property(id, "level").and_then(|l| l.parse::<i32>().ok()) else { return };
    let mut level = old;
    if level == 8 {
        level = 0;
        m.count[1] += 1;
        m.say("block.composter.empty", cx.events);
    }
    // Ten seeds it keeps.
    let mut left = (m.count[6] - 10).clamp(0, 20);
    while left > 0 && level < 7 {
        (left, m.count[6]) = (left - 1, m.count[6] - 1);
        if level == 0 || m.random.float() < 0.3 {
            level += 1;
        }
    }
    if level != old {
        cx.events.push(Event::Put { at: p, name: format!("composter[level={}]", if level == 7 { 8 } else { level }), loud: false });
        cx.events.push(Event::Dust { dust: Bit::Happy, at: [p[0] as f64 + 0.5, p[1] as f64 + 1.0, p[2] as f64 + 0.5], spread: 0.3, count: 5 });
        m.say("block.composter.fill_success", cx.events);
    }
}
impl Goal for Routine {
    copy!();
    fn flags(&self) -> u8 {
        MOVE
    }
    fn can_use(&mut self, m: &mut Mob, cx: &mut Cx) -> bool {
        if cx.paths == 0 || !m.idle_nav() {
            return false;
        }
        match hour(m, cx) {
            Hour::Idle => self.idle(m, cx),
            Hour::Work => self.work(m, cx),
            Hour::Meet => self.meet(m, cx),
            Hour::Play => self.play(m, cx),
            Hour::Rest => m.home.is_none() && self.homeless(m, cx),
        }
    }
    fn can_continue(&mut self, m: &mut Mob, _: &mut Cx) -> bool {
        m.age < self.until && (self.act != Act::Go || !m.idle_nav())
    }
    fn stop(&mut self, m: &mut Mob, _: &mut Cx) {
        if matches!(self.act, Act::Harvest(_)) {
            self.farmed = m.age + 40;
        }
        if matches!(self.act, Act::Feed(_)) {
            m.held = None;
        }
        (self.act, self.until) = (Act::Wait, 0);
        m.stop();
    }
    fn tick(&mut self, m: &mut Mob, cx: &mut Cx) {
        match self.act {
            Act::Wait | Act::Go => {}
            Act::Visit(id) | Act::Love(id) => {
                let Some(o) = cx.others.iter().find(|o| o.id == id).copied() else {
                    self.until = 0;
                    return;
                };
                m.look_at([o.at[0], o.at[1] + o.eye as f64, o.at[2]], 10.0, 40.0);
                if distance2(o.at, m.at) > 5.0 {
                    if m.idle_nav() {
                        m.go_to(cx, o.at, 2, 0.5);
                    }
                    return;
                }
                m.stop();
                let love = matches!(self.act, Act::Love(_));
                if love {
                    if !(m.willing() && o.willing) {
                        self.until = 0;
                    } else if m.age >= self.until - 2 {
                        self.child(m, cx, &o);
                    } else if m.random.int(17) == 0 {
                        cx.events.push(Event::Dust { dust: Bit::Heart, at: [m.at[0], m.at[1] + 1.6, m.at[2]], spread: 0.5, count: 2 });
                    }
                } else if o.species == Species::Villager && m.age - self.talked >= 1200 {
                    // `TradeWithVillager`: they gossip, and who has more than enough gives of it.
                    self.talked = m.age;
                    golem(m, cx, 5);
                    if m.count[0] >= 24 + 12 && (farmer(m) || o.hungry) {
                        let n = (m.count[0] / 8).clamp(1, 32);
                        m.count[0] -= n * 4;
                        cx.events.push(Event::Drop { name: "bread", count: n as u8, at: [(m.at[0] + o.at[0]) / 2.0, m.at[1] + 0.8, (m.at[2] + o.at[2]) / 2.0] });
                    }
                }
            }
            Act::Bounce(p) => {
                // `JumpOnBed`.
                if distance2(m.at, middle(p)) < 3.0 && m.idle_nav() {
                    (m.moving, m.speed) = (Move::To([p[0] as f64 + 0.5, p[1] as f64 + 0.56, p[2] as f64 + 0.5]), 0.5);
                    if m.on_ground && m.at[1] > p[1] as f64 + 0.4 {
                        m.jump = true;
                    }
                }
            }
            Act::Harvest(q) => {
                m.look_at(middle(q), 10.0, 40.0);
                if distance2(m.at, [q[0] as f64 + 0.5, q[1] as f64 + 0.5, q[2] as f64 + 0.5]) > 2.0 {
                    if m.idle_nav() {
                        m.go_to(cx, middle(q), 0, 0.5);
                    }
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
                    _ => match Self::field(m, cx, true) {
                        Some(next) => self.act = Act::Harvest(next),
                        None => self.until = 0,
                    },
                }
            }
            Act::Feed(q) => {
                m.look_at(middle(q), 10.0, 40.0);
                if m.idle_nav() && (self.until - m.age) % 40 < 2 && m.count[1] > 0 && let Some(Some((age, most))) = crop(cx, q) && age < most {
                    m.count[1] -= 1;
                    let new = (age + 2 + m.random.int(4)).min(most);
                    let block = cx.block(q).to_string();
                    cx.events.push(Event::Put { at: q, name: format!("{block}[age={new}]"), loud: false });
                    cx.events.push(Event::Dust { dust: Bit::Happy, at: middle(q), spread: 0.5, count: 8 });
                }
            }
        }
    }
}
impl Routine {
    /// `VillagerMakeLove.tryToGiveBirth`: only where there is a bed left for the child.
    fn child(&mut self, m: &mut Mob, cx: &mut Cx, o: &Seen) {
        self.until = 0;
        m.count[0] -= 12;
        let bed = Settle::free(m, cx, |s| s == Site::Bed, |o| o.home).filter(|b| Some(b.0) != m.home);
        if bed.is_none() {
            cx.events.push(Event::Dust { dust: Bit::Angry, at: [m.at[0], m.at[1] + 1.8, m.at[2]], spread: 0.4, count: 4 });
            return;
        }
        m.growth = REST;
        cx.events.push(Event::Dust { dust: Bit::Heart, at: [m.at[0], m.at[1] + 1.6, m.at[2]], spread: 0.5, count: 3 });
        cx.events.push(Event::Baby { species: Species::Villager, at: m.at, color: 0, look: m.look, partner: o.id });
    }
}
const REST: i32 = 6000;
