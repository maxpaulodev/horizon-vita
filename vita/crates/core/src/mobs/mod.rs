//! Mobs. Their behaviour is Minecraft's, ported from Horizon's `horizon-client/src/mobs`: goals, path following,
//! head and body turning, walking physics. Their looks and names here are this project's own.
pub mod goals;
pub mod path;

use crate::blocks::World;
use crate::items::Thing;
use crate::math::Vec3;
use crate::player::sweep;
use crate::random::Random;
use crate::sound::{Cry, Sound};
use goals::{Cx, Goals};
use path::{Costs, Path, Walker};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Species {
    Pig,
    Cow,
    Sheep,
    Chicken,
    Zombie,
    Skeleton,
    Spider,
    /// A walking puffball that swells and bursts: this project's own creature, on the creeper's rules.
    Puffer,
}

/// The numbers Minecraft gives each.
pub struct Kind {
    pub width: f32,
    pub height: f32,
    pub eye: f32,
    pub health: f32,
    pub speed: f32,
    pub damage: f32,
    pub hostile: bool,
    /// How far it notices a player.
    pub range: f32,
    pub food: &'static [&'static str],
}

impl Species {
    pub const ALL: [Species; 8] = [Self::Pig, Self::Cow, Self::Sheep, Self::Chicken, Self::Zombie, Self::Skeleton, Self::Spider, Self::Puffer];
    pub fn name(self) -> &'static str {
        ["pig", "cow", "sheep", "chicken", "zombie", "skeleton", "spider", "puffer"][self as usize]
    }
    pub fn by_name(n: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.name() == n)
    }
    pub fn kind(self) -> &'static Kind {
        const fn tame(width: f32, height: f32, eye: f32, health: f32, speed: f32, food: &'static [&'static str]) -> Kind {
            Kind { width, height, eye, health, speed, damage: 0.0, hostile: false, range: 16.0, food }
        }
        const fn wild(width: f32, height: f32, eye: f32, health: f32, speed: f32, damage: f32, range: f32) -> Kind {
            Kind { width, height, eye, health, speed, damage, hostile: true, range, food: &[] }
        }
        static KINDS: [Kind; 8] = [
            tame(0.9, 0.9, 0.77, 10.0, 0.25, &["carrot", "potato", "beetroot"]),
            tame(0.9, 1.4, 1.3, 10.0, 0.2, &["wheat"]),
            tame(0.9, 1.3, 1.23, 8.0, 0.23, &["wheat"]),
            tame(0.4, 0.7, 0.64, 4.0, 0.25, &["wheat_seeds", "beetroot_seeds", "melon_seeds", "pumpkin_seeds", "torchflower_seeds", "pitcher_pod"]),
            wild(0.6, 1.95, 1.74, 20.0, 0.23, 3.0, 35.0),
            wild(0.6, 1.99, 1.74, 20.0, 0.25, 2.0, 16.0),
            wild(1.4, 0.9, 0.65, 16.0, 0.3, 2.0, 16.0),
            wild(0.6, 1.5, 1.2, 20.0, 0.25, 0.0, 16.0),
        ];
        &KINDS[self as usize]
    }
}

/// What a mob does to the world around it, carried out after all have moved.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Hurt { damage: f32, from: [f64; 3] },
    Shoot { from: [f64; 3], velocity: Vec3 },
    Explode { at: [f64; 3], power: f32 },
    /// `partner` rests too.
    Baby { species: Species, at: [f64; 3], color: u8, partner: u32 },
    Graze { at: [i32; 3] },
    /// `high` is the pitch: the young have higher voices.
    Sound { sound: Sound, at: [f64; 3], high: f32 },
}

/// The player as mobs see them.
#[derive(Clone, Copy, Debug)]
pub struct Prey {
    pub at: [f64; 3],
    pub eye: [f64; 3],
    pub alive: bool,
    /// Creative players are left alone.
    pub hunted: bool,
    pub holds: Option<Thing>,
}
/// Another mob as mobs see it.
#[derive(Clone, Copy, Debug)]
pub struct Seen {
    pub id: u32,
    pub species: Species,
    pub at: [f64; 3],
    pub width: f32,
    pub height: f32,
    pub baby: bool,
    pub in_love: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Move {
    #[default]
    Wait,
    To([f64; 3]),
    Jumping,
    Strafe(f32, f32),
}
#[derive(Clone, Debug, Default)]
pub struct Nav {
    pub path: Option<Path>,
    pub speed: f32,
    tick: i32,
    stuck_check: i32,
    stuck_at: [f64; 3],
    node: [i32; 3],
    node_ticks: i32,
}
#[derive(Clone, Copy, Debug, Default)]
struct Look {
    at: [f64; 3],
    yaw_speed: f32,
    pitch_max: f32,
    ticks: i32,
}

/// What is drawn between two ticks.
#[derive(Clone, Copy, Debug, Default)]
pub struct Shown {
    pub at: [f64; 3],
    pub yaw: f32,
    pub head_yaw: f32,
    pub pitch: f32,
    pub limb: f32,
    pub limb_speed: f32,
    pub flap: f32,
    pub flap_speed: f32,
    pub swell: f32,
    pub swing: f32,
    pub graze: f32,
}

#[derive(Clone, Debug)]
pub struct Mob {
    pub id: u32,
    pub species: Species,
    /// The middle of the feet.
    pub at: [f64; 3],
    pub velocity: Vec3,
    /// Degrees, as Minecraft counts them.
    pub yaw: f32,
    pub head_yaw: f32,
    pub body_yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub wet: bool,
    pub bumped: bool,
    pub health: f32,
    /// Ticks lived; below zero a baby's time to grow.
    pub age: i32,
    pub growth: i32,
    pub love: i32,
    pub hurt: i32,
    pub dying: i32,
    pub fire: i32,
    pub fall: f32,
    /// The last tick it was hurt, for panic, and whether the player did it.
    pub hurt_at: i32,
    pub by_player: bool,
    pub random: Random,
    pub hunting: bool,
    pub raised: bool,
    /// Sheep: its wool's colour, and whether it is shorn.
    pub color: u8,
    pub shorn: bool,
    pub drawing: i32,
    pub swell_dir: i32,
    pub swell: i32,
    pub graze: i32,
    pub idle: i32,
    pub nav: Nav,
    pub moving: Move,
    speed: f32,
    pub speed_now: f32,
    ahead: f32,
    side: f32,
    jump: bool,
    jump_wait: i32,
    look: Look,
    steady_head: f32,
    steady: i32,
    sees: (i32, bool),
    limb: f32,
    limb_speed: f32,
    flap: f32,
    flap_speed: f32,
    flapping: f32,
    swing: i32,
    talk: i32,
    step: f32,
    thud: f32,
    goals: Goals,
    last: Shown,
}

pub fn wrap(d: f32) -> f32 {
    (d + 180.0).rem_euclid(360.0) - 180.0
}
fn toward(from: f32, to: f32, most: f32) -> f32 {
    from + wrap(to - from).clamp(-most, most)
}
/// The turn that keeps `turning` within `most` degrees of `target`.
fn near(turning: f32, target: f32, most: f32) -> f32 {
    target - wrap(target - turning).clamp(-most, most)
}
pub fn distance2(a: [f64; 3], b: [f64; 3]) -> f64 {
    (0..3).map(|i| (a[i] - b[i]).powi(2)).sum()
}

/// Blocks a search looks at before it takes the best way so far. Minecraft allows a pig as many, a zombie twice that.
const NODES: usize = 192;
/// Ticks a baby takes to grow up, and a parent to be ready again.
pub const CHILDHOOD: i32 = 24000;
const REST: i32 = 6000;
/// Ticks a puffer swells before it bursts.
pub const FUSE: i32 = 30;

impl Mob {
    pub fn new(id: u32, species: Species, at: [f64; 3], yaw: f32, seed: u64) -> Self {
        let mut random = Random::new(seed ^ (id as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let talk = random.int(120);
        let mut m = Self {
            id,
            species,
            at,
            velocity: [0.0; 3],
            yaw,
            head_yaw: yaw,
            body_yaw: yaw,
            pitch: 0.0,
            on_ground: false,
            wet: false,
            bumped: false,
            health: species.kind().health,
            age: 0,
            growth: 0,
            love: 0,
            hurt: 0,
            dying: 0,
            fire: 0,
            fall: 0.0,
            hurt_at: -1000,
            by_player: false,
            random,
            hunting: false,
            raised: false,
            color: 0,
            shorn: false,
            drawing: 0,
            swell_dir: -1,
            swell: 0,
            graze: 0,
            idle: 0,
            nav: Nav::default(),
            moving: Move::Wait,
            speed: 0.0,
            speed_now: 0.0,
            ahead: 0.0,
            side: 0.0,
            jump: false,
            jump_wait: 0,
            look: Look::default(),
            steady_head: yaw,
            steady: 0,
            sees: (-1, false),
            limb: 0.0,
            limb_speed: 0.0,
            flap: 0.0,
            flap_speed: 0.0,
            flapping: 1.0,
            swing: 0,
            talk,
            step: 0.0,
            thud: 0.0,
            goals: Goals::of(species),
            last: Shown::default(),
        };
        m.last = m.now();
        m
    }
    fn now(&self) -> Shown {
        Shown {
            at: self.at,
            yaw: self.body_yaw,
            head_yaw: self.head_yaw,
            pitch: self.pitch,
            limb: self.limb,
            limb_speed: self.limb_speed,
            flap: self.flap,
            flap_speed: self.flap_speed,
            swell: self.swell as f32 / FUSE as f32,
            swing: self.swing as f32 / 6.0,
            graze: self.graze as f32,
        }
    }
    /// How it stands `part` of the way from the last tick to this one.
    pub fn shown(&self, part: f32) -> Shown {
        let (a, b) = (&self.last, self.now());
        let mix = |a: f32, b: f32| a + (b - a) * part;
        let turn = |a: f32, b: f32| a + wrap(b - a) * part;
        Shown {
            at: std::array::from_fn(|i| a.at[i] + (b.at[i] - a.at[i]) * part as f64),
            yaw: turn(a.yaw, b.yaw),
            head_yaw: turn(a.head_yaw, b.head_yaw),
            pitch: mix(a.pitch, b.pitch),
            limb: mix(a.limb, b.limb),
            limb_speed: mix(a.limb_speed, b.limb_speed).min(1.0),
            flap: mix(a.flap, b.flap),
            flap_speed: mix(a.flap_speed, b.flap_speed),
            swell: mix(a.swell, b.swell),
            swing: if b.swing > a.swing { a.swing } else { mix(a.swing, b.swing) },
            graze: b.graze,
        }
    }
    pub fn kind(&self) -> &'static Kind {
        self.species.kind()
    }
    pub fn alive(&self) -> bool {
        self.health > 0.0
    }
    pub fn baby(&self) -> bool {
        self.growth < 0
    }
    pub fn scale(&self) -> f32 {
        if self.baby() { 0.5 } else { 1.0 }
    }
    pub fn width(&self) -> f32 {
        self.kind().width * self.scale()
    }
    pub fn height(&self) -> f32 {
        self.kind().height * self.scale()
    }
    pub fn eye(&self) -> [f64; 3] {
        [self.at[0], self.at[1] + (self.kind().eye * self.scale()) as f64, self.at[2]]
    }
    /// Its box, a little larger for the pointer's sake when `grow` is.
    pub fn bounds(&self, grow: f64) -> [f64; 6] {
        let h = self.width() as f64 / 2.0 + grow;
        [self.at[0] - h, self.at[1] - grow, self.at[2] - h, self.at[0] + h, self.at[1] + self.height() as f64 + grow, self.at[2] + h]
    }
    pub fn seen(&self) -> Seen {
        Seen { id: self.id, species: self.species, at: self.at, width: self.width(), height: self.height(), baby: self.baby(), in_love: self.love > 0 }
    }

    /// `causes_panic` damage within the last two seconds.
    pub fn frightened(&self) -> bool {
        self.age - self.hurt_at <= 40 || self.fire > 0
    }
    /// Takes a hit; `from` is where it came from, if from anywhere. Returns whether it counted.
    pub fn damage(&mut self, amount: f32, from: Option<[f64; 3]>, by_player: bool, events: &mut Vec<Event>) -> bool {
        // Half a second's grace between hits, as every living thing has.
        if !self.alive() || self.hurt > 0 {
            return false;
        }
        self.health -= amount;
        (self.hurt, self.hurt_at, self.love) = (10, self.age, 0);
        self.by_player |= by_player;
        if let Some(from) = from {
            self.knock(0.4, from[0] - self.at[0], from[2] - self.at[2]);
        }
        events.push(self.cry(if self.alive() { Cry::Hurt } else { Cry::Death }));
        true
    }
    fn cry(&self, cry: Cry) -> Event {
        Event::Sound { sound: Sound::Mob(cry, self.species), at: self.at, high: if self.baby() && cry != Cry::Step { 1.5 } else { 1.0 } }
    }
    /// `LivingEntity.knockback`.
    pub fn knock(&mut self, power: f32, x: f64, z: f64) {
        let l = (x * x + z * z).sqrt().max(1e-4);
        let v = &mut self.velocity;
        *v = [v[0] / 2.0 - (x / l) as f32 * power, if self.on_ground { (v[1] / 2.0 + power).min(0.4) } else { v[1] }, v[2] / 2.0 - (z / l) as f32 * power];
    }
    pub fn eats(&self, food: Thing) -> bool {
        self.kind().food.contains(&food.name())
    }
    /// Offers food: grown animals fall in love, young ones grow. Returns whether it was taken.
    pub fn feed(&mut self, food: Thing) -> bool {
        if !self.eats(food) || !self.alive() {
            return false;
        }
        if self.baby() {
            self.growth += -self.growth / 10;
            return true;
        }
        if self.growth > 0 || self.love > 0 {
            return false;
        }
        self.love = 600;
        true
    }

    // The controls goals use.

    pub fn look_at(&mut self, at: [f64; 3], yaw_speed: f32, pitch_max: f32) {
        self.look = Look { at, yaw_speed, pitch_max, ticks: 2 };
    }
    pub fn swing_arm(&mut self) {
        self.swing = 6;
    }
    pub fn costs(&self) -> Costs {
        if self.species == Species::Chicken { Costs { water: 0.0, border: 8.0 } } else { Costs { water: 8.0, border: 8.0 } }
    }
    /// Looks for a way and takes it. Only so many are looked for in one tick: whoever comes too late asks again.
    pub fn go_to(&mut self, cx: &mut Cx, to: [f64; 3], reach: i32, speed: f32) -> bool {
        let to = to.map(|v| v.floor() as i32);
        // The way there is kept while it still ends in the same place.
        if let Some(p) = &self.nav.path
            && !p.done()
            && p.reached
            && p.nodes.last().is_some_and(|l| (0..3).map(|i| (l[i] - to[i]).abs()).sum::<i32>() <= reach)
        {
            self.nav.speed = speed;
            return true;
        }
        if !self.on_ground && !self.wet || cx.paths == 0 {
            return false;
        }
        cx.paths -= 1;
        let walker = Walker { at: self.at, width: self.width(), height: self.height(), on_ground: self.on_ground, costs: self.costs(), drop: if self.hunting { 6 } else { 3 } };
        let range = self.kind().range;
        let p = path::find(cx.w, &walker, to, reach, range, NODES);
        self.nav = Nav { path: p.filter(|p| p.nodes.len() > 1), speed, tick: self.nav.tick, stuck_check: self.nav.tick, stuck_at: self.at, ..Default::default() };
        self.nav.path.is_some()
    }
    pub fn stop(&mut self) {
        self.nav.path = None;
    }
    pub fn idle_nav(&self) -> bool {
        self.nav.path.as_ref().is_none_or(Path::done)
    }
    /// Whether it can see the player; asked once a tick.
    pub fn sees(&mut self, w: &dyn World, p: &Prey) -> bool {
        if self.sees.0 != self.age {
            self.sees = (self.age, crate::blocks::clear(w, self.eye(), p.eye));
        }
        self.sees.1
    }

    /// One tick. `dark` is what night takes off the sky light.
    pub fn tick(&mut self, cx: &mut Cx) {
        self.last = self.now();
        self.age += 1;
        self.hurt = (self.hurt - 1).max(0);
        self.swing = (self.swing - 1).max(0);
        if !self.alive() {
            // It falls where it was hit; its legs are still.
            (self.ahead, self.side, self.limb_speed) = (0.0, 0.0, 0.0);
            self.dying += 1;
            let limb = self.limb;
            self.travel(cx.w);
            (self.limb, self.limb_speed) = (limb, 0.0);
            return;
        }
        self.growth -= self.growth.signum();
        self.love = (self.love - 1).max(0);
        self.graze = (self.graze - 1).max(0);
        let feet = self.at.map(|v| v.floor() as i32);
        self.wet = cx.w.info(feet[0], (self.at[1] + 0.4).floor() as i32, feet[2]).is_some_and(|i| i.fluid);
        self.weather(cx);
        self.velocity.iter_mut().filter(|v| v.abs() < 0.003).for_each(|v| *v = 0.0);

        // Goals are weighed every second tick, as the game's servers do.
        let mut goals = std::mem::take(&mut self.goals);
        if (self.age as u32 + self.id) % 2 == 0 { goals.tick(self, cx) } else { goals.tick_running(self, cx, false) }
        self.goals = goals;
        self.follow(cx.w);
        self.steer(cx.w);
        self.turn_head();
        if self.jump {
            if self.wet {
                self.velocity[1] += 0.04;
            } else if self.on_ground && self.jump_wait == 0 {
                self.velocity[1] = 0.42;
                self.jump_wait = 10;
            }
        } else {
            self.jump_wait = 0;
        }
        self.jump_wait = (self.jump_wait - 1).max(0);
        self.jump = false;
        self.push(cx.others);
        self.travel(cx.w);
        self.turn_body();
        self.own_ways(cx);
        self.voice(cx);
    }

    /// Sunlight burns the undead, falls hurt, the void kills.
    fn weather(&mut self, cx: &mut Cx) {
        let e = self.eye().map(|v| v.floor() as i32);
        let rained = cx.rain && cx.w.light(e[0], e[1], e[2]).0 == 15 && crate::sim::falls(cx.w.grass(e[0], e[2])) == crate::sim::Falls::Rain;
        if rained {
            self.fire = 0;
        }
        if matches!(self.species, Species::Zombie | Species::Skeleton) && self.age % 5 == 0 && !self.wet && !rained && cx.dark < 4 && cx.w.light(e[0], e[1], e[2]).0 == 15 && self.random.float() * 6.0 < 1.0 {
            self.fire = 160;
        }
        if self.wet {
            self.fire = 0;
        }
        if self.thud > 0.0 {
            let thud = std::mem::take(&mut self.thud);
            self.damage(thud, None, false, cx.events);
        }
        if self.fire > 0 {
            self.fire -= 1;
            if self.fire % 20 == 0 {
                self.damage(1.0, None, false, cx.events);
            }
        }
        if self.at[1] < cx.w.heights().0 as f64 - 16.0 {
            self.health = 0.0;
        }
    }

    /// `PathNavigation.tick`: heads for the next node, and drops a way it gets nowhere on.
    fn follow(&mut self, w: &dyn World) {
        self.nav.tick += 1;
        let width = self.width();
        let at = self.at;
        let speed = self.speed_now;
        let nav = &mut self.nav;
        let Some(p) = &mut nav.path else { return };
        if p.done() {
            return;
        }
        let near = if width > 0.75 { width / 2.0 } else { 0.75 - width / 2.0 } as f64;
        let n = p.nodes[p.next];
        let half = (width + 1.0).floor() as f64 * 0.5;
        let close = (at[0] - (n[0] as f64 + half)).abs() < near && (at[2] - (n[2] as f64 + half)).abs() < near && (at[1] - n[1] as f64).abs() < 1.0;
        if close || (self.on_ground || self.wet) && turns_back(p, at) {
            p.next += 1;
            (nav.stuck_check, nav.stuck_at) = (nav.tick, at);
        }
        if nav.tick - nav.stuck_check > 100 {
            let least = (if speed >= 1.0 { speed } else { speed * speed } * 25.0) as f64;
            if distance2(at, nav.stuck_at) < least * least {
                nav.path = None;
                return;
            }
            (nav.stuck_check, nav.stuck_at) = (nav.tick, at);
        }
        if p.done() {
            return;
        }
        let n = p.nodes[p.next];
        if n == nav.node {
            nav.node_ticks += 1;
            if nav.node_ticks > 60 + (60.0 / speed.max(0.1)) as i32 {
                nav.path = None;
                return;
            }
        } else {
            (nav.node, nav.node_ticks) = (n, 0);
        }
        let mut to = p.spot(p.next, width);
        to[1] = path::floor(w, n[0], n[1], n[2]).max(n[1] as f64 - 1.0);
        self.moving = Move::To(to);
        self.speed = nav.speed;
    }

    /// `MoveControl.tick`.
    fn steer(&mut self, w: &dyn World) {
        let own = self.kind().speed;
        match self.moving {
            Move::Strafe(ahead, side) => {
                self.speed_now = 0.25 * own;
                let (s, c) = self.yaw.to_radians().sin_cos();
                let step = [side * c - ahead * s, ahead * c + side * s];
                let to = [self.at[0] + step[0] as f64, self.at[1], self.at[2] + step[1] as f64].map(|v| v.floor() as i32);
                let safe = path::kind(w, to[0], to[1], to[2]) == path::Kind::Walkable;
                (self.ahead, self.side) = if safe { (ahead, side) } else { (0.0, 0.0) };
                self.moving = Move::Wait;
            }
            Move::To(to) => {
                self.moving = Move::Wait;
                self.side = 0.0;
                let d: [f64; 3] = std::array::from_fn(|i| to[i] - self.at[i]);
                if d.iter().map(|v| v * v).sum::<f64>() < 2.5e-7 {
                    self.ahead = 0.0;
                    return;
                }
                self.yaw = toward(self.yaw, (d[2].atan2(d[0]) as f32).to_degrees() - 90.0, 90.0);
                self.speed_now = self.speed * own;
                self.ahead = self.speed_now;
                let feet = self.at.map(|v| v.floor() as i32);
                let ledge = d[1] > 0.6 && d[0] * d[0] + d[2] * d[2] < (self.width().max(1.0) as f64);
                let inside = w.info(feet[0], feet[1], feet[2]).is_some_and(|i| i.way != crate::blocks::Way::Fence && i.boxes.iter().any(|b| self.at[1] < feet[1] as f64 + b[4] as f64 - 1e-3));
                if ledge || inside {
                    self.jump = true;
                    self.moving = Move::Jumping;
                }
            }
            Move::Jumping => {
                self.speed_now = self.speed * own;
                self.ahead = self.speed_now;
                if self.on_ground || self.wet {
                    self.moving = Move::Wait;
                }
            }
            Move::Wait => (self.ahead, self.side) = (0.0, 0.0),
        }
    }

    /// `LookControl.tick`.
    fn turn_head(&mut self) {
        self.pitch = 0.0;
        if self.look.ticks > 0 {
            self.look.ticks -= 1;
            let e = self.eye();
            let d: [f64; 3] = std::array::from_fn(|i| self.look.at[i] - e[i]);
            let flat = (d[0] * d[0] + d[2] * d[2]).sqrt();
            self.head_yaw = toward(self.head_yaw, (d[2].atan2(d[0]) as f32).to_degrees() - 90.0, self.look.yaw_speed);
            self.pitch = toward(self.last.pitch, -(d[1].atan2(flat) as f32).to_degrees(), self.look.pitch_max);
        } else {
            self.head_yaw = toward(self.head_yaw, self.body_yaw, 10.0);
        }
        if !self.idle_nav() {
            self.head_yaw = near(self.head_yaw, self.body_yaw, 75.0);
        }
    }

    /// `BodyRotationControl.clientTick`.
    fn turn_body(&mut self) {
        let moved = (self.at[0] - self.last.at[0]).powi(2) + (self.at[2] - self.last.at[2]).powi(2);
        if moved > 2.5e-7 {
            self.body_yaw = self.yaw;
            self.head_yaw = near(self.head_yaw, self.body_yaw, 75.0);
            (self.steady_head, self.steady) = (self.head_yaw, 0);
        } else if wrap(self.head_yaw - self.steady_head).abs() > 15.0 {
            (self.steady_head, self.steady) = (self.head_yaw, 0);
            self.body_yaw = near(self.body_yaw, self.head_yaw, 75.0);
        } else {
            self.steady += 1;
            if self.steady > 10 {
                let part = ((self.steady - 10) as f32 / 10.0).min(1.0);
                self.body_yaw = near(self.body_yaw, self.head_yaw, 75.0 * (1.0 - part));
            }
        }
    }

    /// Mobs do not stand inside each other.
    fn push(&mut self, others: &[Seen]) {
        for o in others {
            if o.id == self.id || (self.at[1] - o.at[1]).abs() > self.height().max(o.height) as f64 {
                continue;
            }
            let (x, z) = ((self.at[0] - o.at[0]) as f32, (self.at[2] - o.at[2]) as f32);
            let reach = (self.width() + o.width) / 2.0;
            if x.abs() < reach && z.abs() < reach {
                let l = x.abs().max(z.abs()).max(0.01).sqrt();
                let k = 0.05 * (1.0 / l).min(1.0) / l;
                self.velocity[0] += x * k;
                self.velocity[2] += z * k;
            }
        }
    }

    /// `LivingEntity.travel` on the ground, in the air and in water.
    fn travel(&mut self, w: &dyn World) {
        let (mut ahead, mut side) = (self.ahead * 0.98, self.side * 0.98);
        let l = (ahead * ahead + side * side).sqrt();
        if l > 1.0 {
            (ahead, side) = (ahead / l, side / l);
        }
        let slip = if self.on_ground { 0.6 } else { 1.0 };
        let accel = if self.wet || !self.on_ground { 0.02 } else { self.speed_now };
        let (s, c) = self.yaw.to_radians().sin_cos();
        self.velocity[0] += (side * c - ahead * s) * accel;
        self.velocity[2] += (ahead * c + side * s) * accel;
        let size = [self.width(), self.height()];
        let want = self.velocity;
        let mut got = sweep(self.at, want, size, w);
        if self.on_ground && (got[0] != want[0] || got[2] != want[2]) {
            // Up half steps without a jump, as all walkers.
            let up = sweep(self.at, [0.0, 0.6, 0.0], size, w)[1];
            let lifted = [self.at[0], self.at[1] + up as f64, self.at[2]];
            let across = sweep(lifted, [want[0], 0.0, want[2]], size, w);
            let there = [lifted[0] + across[0] as f64, lifted[1], lifted[2] + across[2] as f64];
            if across[0].powi(2) + across[2].powi(2) > got[0].powi(2) + got[2].powi(2) + 1e-7 {
                got = [across[0], up + sweep(there, [0.0, -up, 0.0], size, w)[1], across[2]];
            }
        }
        (0..3).for_each(|i| self.at[i] += got[i] as f64);
        self.bumped = got[0] != want[0] || got[2] != want[2];
        let landed = want[1] < 0.0 && got[1] != want[1];
        self.on_ground = landed || (self.on_ground && want[1] == 0.0);
        if landed && self.fall > 3.0 {
            self.thud = (self.fall - 3.0).ceil();
        }
        self.fall = if landed || self.wet || self.species == Species::Chicken { 0.0 } else { self.fall - got[1].min(0.0) };
        let v = &mut self.velocity;
        (0..3).filter(|&i| got[i] != want[i] && (i == 1 || got[i].abs() < want[i].abs())).for_each(|i| v[i] = 0.0);
        if self.species == Species::Spider && self.bumped {
            v[1] = 0.2;
            self.fall = 0.0;
        }
        if self.wet {
            v.iter_mut().for_each(|a| *a *= 0.8);
            v[1] -= 0.005;
            if self.bumped {
                v[1] = 0.3;
            }
        } else {
            v[0] *= slip * 0.91;
            v[2] *= slip * 0.91;
            v[1] = (v[1] - 0.08) * 0.98;
        }
        // `WalkAnimationState.update`.
        let moved = (((self.at[0] - self.last.at[0]).powi(2) + (self.at[2] - self.last.at[2]).powi(2)).sqrt()) as f32;
        self.limb_speed += ((moved * 4.0).min(1.0) - self.limb_speed) * 0.4;
        self.limb += self.limb_speed;
        self.step += if self.on_ground { moved } else { 0.0 };
    }

    /// What only some do: wings, swelling.
    fn own_ways(&mut self, cx: &mut Cx) {
        match self.species {
            Species::Chicken => {
                self.flap_speed = (self.flap_speed + if self.on_ground { -0.3 } else { 1.2 }).clamp(0.0, 1.0);
                if !self.on_ground {
                    self.flapping = self.flapping.max(1.0);
                    if self.velocity[1] < 0.0 {
                        self.velocity[1] *= 0.6;
                    }
                }
                self.flapping *= 0.9;
                self.flap += self.flapping * 2.0;
            }
            Species::Puffer => {
                if self.swell_dir > 0 && self.swell == 0 {
                    cx.events.push(Event::Sound { sound: Sound::Named("entity.creeper.primed"), at: self.at, high: 0.5 });
                }
                self.swell = (self.swell + self.swell_dir).max(0);
                if self.swell >= FUSE {
                    self.health = 0.0;
                    self.dying = 20;
                    cx.events.push(Event::Explode { at: self.at, power: 3.0 });
                }
            }
            _ => {}
        }
    }

    fn voice(&mut self, cx: &mut Cx) {
        if self.step > 1.6 {
            self.step = 0.0;
            cx.events.push(self.cry(Cry::Step));
        }
        // `Mob.playAmbientSound`: likelier the longer it has been quiet.
        self.talk += 1;
        if self.random.int(1000) < self.talk && self.talk > 0 {
            self.talk = -120;
            cx.events.push(self.cry(Cry::Idle));
        }
    }

    /// After having young: out of love, and not ready again for a while.
    pub fn rested(&mut self) {
        (self.love, self.growth) = (0, REST);
    }
}

/// Whether the next node lies the other way from this one: then this one has been passed.
fn turns_back(p: &Path, at: [f64; 3]) -> bool {
    let Some(next) = p.nodes.get(p.next + 1) else { return false };
    let middle = |n: &[i32; 3]| [n[0] as f64 + 0.5 - at[0], n[1] as f64 - at[1], n[2] as f64 + 0.5 - at[2]];
    let (a, b) = (middle(&p.nodes[p.next]), middle(next));
    let len = |v: &[f64; 3]| v.iter().map(|v| v * v).sum::<f64>();
    len(&a) < 4.0 && (len(&b) < len(&a) || len(&a) < 0.5) && (0..3).map(|i| a[i] * b[i]).sum::<f64>() < 0.0
}
