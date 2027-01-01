//! How the player moves: `LocalPlayer.aiStep`, `Player.travel` and `LivingEntity.travel` as Horizon has them in
//! `horizon-world`, over this client's blocks. Twenty ticks a second, drawn between ticks.
use crate::math::Vec3;
use horizon_core::geometry::{Aabb, Direction, Vec3 as V};
use horizon_core::position::BlockPos;
use horizon_world::edge_backoff::{EdgeBackoffInput, EdgeBackoffWorld, back_off_from_edge};
use horizon_world::entity_fluid::{CurrentTarget, EntityFluidInteraction, FluidInteractionWorld, FluidMembership, FluidSections, FluidTagId};
use horizon_world::fluid::{FluidHeightWorld, FluidKind, FluidState};
use horizon_world::fluid_flow::{FluidFlowWorld, flow_at};
use horizon_world::living_air::{LivingAirWorld, travel_in_air};
use horizon_world::living_fluid::{LivingFluidWorld, TravelFluidTag, travel_in_fluid};
use horizon_world::living_motion::{LivingMotionWorld, jump_from_ground};
use horizon_world::move_gate::MoveGate;
use horizon_world::swimming::{self, SwimmingWorld};
use std::convert::Infallible;

pub const WIDTH: f32 = 0.6;
const STEP: f32 = 0.6;
pub const TICK: f32 = 0.05;
const WATER: FluidTagId = FluidTagId(0);
const LAVA: FluidTagId = FluidTagId(1);
/// Ticks between jumps while the button is held.
const JUMP_PAUSE: i32 = 10;

#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    /// Right and forward, each -1..=1.
    pub walk: [f32; 2],
    pub jump: bool,
    pub sneak: bool,
    pub sprint: bool,
    /// Too hungry to run.
    pub hungry: bool,
}

/// What a block does to those who walk on it or in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feel {
    pub friction: f32,
    /// What it leaves of the speed, and of a jump.
    pub speed: f32,
    pub jump: f32,
    /// How much of a fall it gives back.
    pub bounce: f32,
    /// Holds what is in it, as cobwebs do: how much of a move is left each way, 0 for one that does not.
    pub hold: Vec3,
}
impl Default for Feel {
    fn default() -> Self {
        Self { friction: 0.6, speed: 1.0, jump: 1.0, bounce: 0.0, hold: [0.0; 3] }
    }
}

/// A liquid in a block.
#[derive(Clone, Copy, Debug)]
pub struct Liquid {
    pub lava: bool,
    /// 8 for a source.
    pub amount: u8,
    pub falling: bool,
}

/// What the player can touch.
pub trait Ground {
    /// Calls `each` with the collision boxes of a block, in blocks from its corner. Unloaded land must be solid.
    fn boxes(&self, x: i32, y: i32, z: i32, each: &mut dyn FnMut([f32; 6]));
    fn liquid(&self, _x: i32, _y: i32, _z: i32) -> Option<Liquid> {
        None
    }
    /// Ladders, vines.
    fn climbs(&self, _x: i32, _y: i32, _z: i32) -> bool {
        false
    }
    fn feel(&self, _x: i32, _y: i32, _z: i32) -> Feel {
        Feel::default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Pose {
    #[default]
    Standing,
    Crouching,
    /// Swimming, or crawling where nothing else fits.
    Swimming,
}
impl Pose {
    pub fn height(self) -> f32 {
        [1.8, 1.5, 0.6][self as usize]
    }
    /// `Avatar.POSES`: how high the eyes are.
    pub fn eye(self) -> f32 {
        [1.62, 1.27, 0.4][self as usize]
    }
}

/// The liquids around the body, from tick to tick.
#[derive(Clone, Default)]
struct Fluids(EntityFluidInteraction);
impl std::fmt::Debug for Fluids {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} in {}", self.0.fluid_height(&Tags, WATER), self.0.fluid_height(&Tags, LAVA))
    }
}
struct Tags;
impl FluidMembership for Tags {
    fn fluid_in_tag(&self, fluid: FluidKind, tag: FluidTagId) -> bool {
        matches!(fluid, FluidKind::Lava | FluidKind::FlowingLava) == (tag == LAVA)
    }
}

/// What potions, enchantments and armour change about how one moves (`Attributes`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Traits {
    /// The factor to one's speed, and to that of sneaking.
    pub speed: f32,
    pub sneak: f32,
    /// How much the stronger one jumps: 0 without `jump_boost`.
    pub jump: u8,
    pub slow_fall: bool,
    /// How strongly one is lifted: 0 not at all.
    pub lift: u8,
    /// How little water slows one down, 0 to 1.
    pub wade: f32,
    /// Leather boots carry one over powder snow.
    pub snow: bool,
    /// Wings on the back that are not worn out, and a rocket that pushes.
    pub wings: bool,
    pub rocket: bool,
}
impl Default for Traits {
    fn default() -> Self {
        Self { speed: 1.0, sneak: 0.3, jump: 0, slow_fall: false, lift: 0, wade: 0.0, snow: false, wings: false, rocket: false }
    }
}
#[derive(Clone, Debug)]
pub struct Player {
    /// The middle of the feet.
    pub pos: [f64; 3],
    pub last: [f64; 3],
    pub velocity: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub on_ground: bool,
    pub flying: bool,
    /// In water or lava, and with the head in water.
    pub wet: bool,
    pub under: bool,
    /// How far the player has fallen since last on the ground, and that same distance on the tick of the landing.
    pub fall: f32,
    pub landed: Option<f32>,
    /// Blocks walked, for footsteps and the swing of the view.
    pub walked: f32,
    /// Jumped off the ground in this tick.
    pub jumped: bool,
    pub climbing: bool,
    pub sprinting: bool,
    pub swimming: bool,
    /// Swims as fast as a dolphin, `DolphinsGrace`.
    pub grace: bool,
    pub traits: Traits,
    /// Sails through the air on wings, and how hard the last wall was run into.
    pub gliding: bool,
    pub crash: f32,
    /// Some of the body is in powder snow.
    pub snowed: bool,
    /// The jump button was down a tick ago.
    held_jump: bool,
    pub pose: Pose,
    /// The height of the eyes, which follows the pose, now and a tick before.
    looks: [f32; 2],
    crouching: bool,
    jump_wait: i32,
    /// Ran into something sideways in the last move, and whether that was only a graze.
    bumped: bool,
    grazed: bool,
    fluids: Fluids,
    hold: Vec3,
}

impl Player {
    pub fn new(pos: [f64; 3], yaw: f32) -> Self {
        Self {
            pos,
            last: pos,
            velocity: [0.0; 3],
            yaw,
            pitch: 0.0,
            on_ground: false,
            flying: false,
            wet: false,
            under: false,
            fall: 0.0,
            landed: None,
            walked: 0.0,
            jumped: false,
            climbing: false,
            sprinting: false,
            swimming: false,
            grace: false,
            traits: Traits::default(),
            gliding: false,
            crash: 0.0,
            snowed: false,
            held_jump: false,
            pose: Pose::Standing,
            looks: [Pose::Standing.eye(); 2],
            crouching: false,
            jump_wait: 0,
            bumped: false,
            grazed: false,
            fluids: Fluids::default(),
            hold: [0.0; 3],
        }
    }

    pub fn height(&self) -> f32 {
        self.pose.height()
    }
    /// The eye, `part` of the way from the last tick to this one.
    pub fn eye(&self, part: f32) -> [f64; 3] {
        let mut e: [f64; 3] = std::array::from_fn(|i| self.last[i] + (self.pos[i] - self.last[i]) * part as f64);
        e[1] += (self.looks[1] + (self.looks[0] - self.looks[1]) * part) as f64;
        e
    }

    pub fn tick(&mut self, input: &Input, ground: &impl Ground) {
        self.last = self.pos;
        (self.landed, self.jumped) = (None, false);
        // As the camera does it.
        self.looks = [self.looks[0] + (self.pose.eye() - self.looks[0]) * 0.5, self.looks[0]];
        let mut b = Body { jumping: input.jump && !self.flying, bumped: false, velocity: wide(self.velocity), p: self, g: ground, input: V::ZERO };
        let Ok(()) = b.tick(input);
        let velocity = b.velocity;
        self.velocity = [velocity.x as f32, velocity.y as f32, velocity.z as f32];
        self.held_jump = input.jump;
    }
    /// Carried by something else: only the eyes follow.
    pub fn sit(&mut self, at: [f64; 3]) {
        (self.last, self.pos) = (self.pos, at);
        (self.landed, self.jumped, self.fall) = (None, false, 0.0);
        (self.sprinting, self.swimming, self.gliding, self.climbing, self.on_ground) = (false, false, false, false, true);
        self.snowed = false;
        (self.velocity, self.pose, self.crouching) = ([0.0; 3], Pose::Standing, false);
        self.looks = [self.looks[0] + (self.pose.eye() - self.looks[0]) * 0.5, self.looks[0]];
    }
}

/// The ground with powder snow on it, which carries who wears leather boots and catches who falls far
/// (`PowderSnowBlock.getCollisionShape`).
pub(crate) struct Trodden<'a, G> {
    g: &'a G,
    feet: f64,
    boots: bool,
    falls: bool,
}
impl<'a, G> Trodden<'a, G> {
    /// As sand that falls finds it.
    pub(crate) fn firm(g: &'a G) -> Self {
        Self { g, feet: f64::INFINITY, boots: true, falls: false }
    }
}
/// What powder snow does to who is in it.
pub const POWDER: Vec3 = [0.9, 1.5, 0.9];
impl<G: Ground> Ground for Trodden<'_, G> {
    fn boxes(&self, x: i32, y: i32, z: i32, each: &mut dyn FnMut([f32; 6])) {
        self.g.boxes(x, y, z, each);
        if (self.falls || self.boots && self.feet >= (y + 1) as f64 - 1e-4) && self.g.feel(x, y, z).hold == POWDER {
            each([0.0, 0.0, 0.0, 1.0, if self.falls { 0.9 } else { 1.0 }, 1.0]);
        }
    }
}

fn wide(v: Vec3) -> V {
    V::new(v[0] as f64, v[1] as f64, v[2] as f64)
}

/// The player in the middle of a tick.
struct Body<'a, G> {
    p: &'a mut Player,
    g: &'a G,
    velocity: V,
    jumping: bool,
    /// Ran into something in this tick's move.
    bumped: bool,
    /// Left and forward, scaled.
    input: V,
}

type Never<T> = Result<T, Infallible>;

impl<G: Ground> Body<'_, G> {
    fn tick(&mut self, input: &Input) -> Never<()> {
        self.soak()?;
        swimming::update(self)?;
        self.p.swimming &= !self.p.flying;
        let fits = |p: Pose| self.fits(p);
        self.p.crouching = !self.p.flying && !self.p.swimming && fits(Pose::Crouching) && (input.sneak || !fits(Pose::Standing));
        self.run(input);
        self.glide(input.jump);
        // `LocalPlayer.modifyInput`.
        let [right, ahead] = input.walk;
        let mut push = [-right, ahead];
        let length = push[0].hypot(push[1]);
        if length > 1.0 {
            push = push.map(|v| v / length);
        }
        let crawling = self.p.pose == Pose::Swimming && !self.water();
        let slow = if self.p.crouching || crawling { self.p.traits.sneak } else { 1.0 };
        self.input = V::new((push[0] * 0.98 * slow) as f64, 0.0, (push[1] * 0.98 * slow) as f64);
        if input.sneak && !self.p.flying && self.water() {
            self.velocity.y -= f64::from(0.04f32);
        }
        if self.p.flying {
            self.velocity.y += f64::from((input.jump as i32 - input.sneak as i32) as f32 * 0.15);
        }
        // What is too slow to see stops: `LivingEntity.aiStep`.
        if self.velocity.x * self.velocity.x + self.velocity.z * self.velocity.z < 9.0e-6 {
            (self.velocity.x, self.velocity.z) = (0.0, 0.0);
        }
        if self.velocity.y.abs() < 0.003 {
            self.velocity.y = 0.0;
        }
        self.jump()?;
        self.travel()?;
        let p = &mut *self.p;
        if p.flying && p.on_ground {
            p.flying = false;
        }
        self.settle();
        Ok(())
    }

    /// `Entity.updateFluidInteraction`: what the body is in, and where that carries it.
    fn soak(&mut self) -> Never<()> {
        let mut fluids = std::mem::take(&mut self.p.fluids);
        // A body is in a handful of blocks; there is no way to run out.
        let _ = fluids.0.update(self, self.p.flying, 4096);
        if !self.p.flying {
            fluids.0.apply_currents_to(self)?;
        }
        self.p.fluids = fluids;
        self.p.wet = self.water() || self.lava() > 0.0;
        self.p.under = self.p.fluids.0.is_eye_in_fluid(&Tags, WATER);
        if self.water() {
            self.p.fall = 0.0;
        } else if self.p.wet {
            self.p.fall *= 0.5;
        }
        Ok(())
    }
    fn water(&self) -> bool {
        self.p.fluids.0.is_in_fluid(&Tags, WATER)
    }
    fn lava(&self) -> f64 {
        self.p.fluids.0.fluid_height(&Tags, LAVA)
    }

    /// `LocalPlayer.aiStep`: when a run begins and ends.
    fn run(&mut self, input: &Input) {
        let p = &*self.p;
        let (water, crawling) = (self.water(), p.pose == Pose::Swimming && !self.water());
        // The stick points ahead, not aside.
        let forward = input.walk[1] > 0.3 && input.walk[1] > input.walk[0].abs() * 0.4;
        let possible = |shallow: bool| (!input.hungry || p.flying) && (shallow || !water || p.under);
        let mut sprinting = p.sprinting;
        if !sprinting && input.sprint && forward && possible(p.flying) && (!(p.crouching || crawling) || p.under) {
            sprinting = true;
        }
        if sprinting {
            let stop = if p.swimming { !possible(true) || !water || (!forward && !p.on_ground && !input.sneak) } else { !possible(p.flying) || !forward || (p.bumped && !p.grazed) };
            sprinting = !stop;
        }
        self.p.sprinting = sprinting;
    }

    /// `LivingEntity.aiStep`: jumping, or treading water.
    fn jump(&mut self) -> Never<()> {
        self.p.jump_wait = (self.p.jump_wait - 1).max(0);
        if !self.jumping {
            self.p.jump_wait = 0;
            return Ok(());
        }
        let (water, lava) = (self.p.fluids.0.fluid_height(&Tags, WATER), self.lava());
        let deep = swimming::fluid_jump_threshold(self.p.pose.eye());
        let height = if lava > 0.0 { lava } else { water };
        if height > 0.0 && (!self.p.on_ground || height > deep) {
            self.velocity.y += f64::from(0.04f32);
        } else if (self.p.on_ground || water > 0.0 && water <= deep) && self.p.jump_wait == 0 {
            jump_from_ground(self)?;
            (self.p.jumped, self.p.jump_wait) = (true, JUMP_PAUSE);
        }
        Ok(())
    }

    /// `Player.travel`.
    fn travel(&mut self) -> Never<()> {
        if self.p.swimming {
            let look = -f64::from(self.p.pitch.sin());
            let [x, y, z] = self.p.pos;
            let surface = [x, y + 0.9, z].map(|v| v.floor() as i32);
            if look <= 0.0 || self.jumping || self.g.liquid(surface[0], surface[1], surface[2]).is_some() {
                self.velocity.y += (look - self.velocity.y) * if look < -0.2 { 0.085 } else { 0.06 };
            }
        }
        if self.p.gliding && !self.water() {
            return self.sail();
        }
        let flying = self.p.flying.then_some(self.velocity.y);
        let mut gate = MoveGate::new();
        let input = self.input;
        if !self.p.flying && (self.water() || self.lava() > 0.0) {
            travel_in_fluid(self, &mut gate, input)?;
        } else {
            travel_in_air(self, &mut gate, input)?;
        }
        if let Some(y) = flying {
            self.velocity.y = y * 0.6;
        }
        Ok(())
    }

    /// `Player.tryToStartFallFlying` and `LivingEntity.updateFallFlying`: a second jump in the air opens the wings.
    fn glide(&mut self, jump: bool) {
        let p = &mut *self.p;
        let may = p.traits.wings && !p.on_ground && !p.flying && !p.climbing && p.traits.lift == 0;
        p.gliding = may && (p.gliding || jump && !p.held_jump && !p.wet);
        p.crash = 0.0;
    }
    /// `LivingEntity.travelFallFlying`, with `FireworkRocketEntity.tick` for whoever has one.
    fn sail(&mut self) -> Never<()> {
        let (sin, cos) = (self.p.pitch.sin() as f64, self.p.pitch.cos() as f64);
        let (x, z) = (-self.p.yaw.sin() as f64, self.p.yaw.cos() as f64);
        let look = V::new(x * cos, -sin, z * cos);
        let mut v = self.velocity;
        if self.p.traits.rocket {
            let on = |l: f64, v: f64| v + l * 0.1 + (l * 1.5 - v) * 0.5;
            v = V::new(on(look.x, v.x), on(look.y, v.y), on(look.z, v.z));
        }
        let was = v.x.hypot(v.z);
        let gravity = if v.y <= 0.0 && self.p.traits.slow_fall { 0.01 } else { 0.08 };
        let lift = cos * cos;
        v.y += gravity * (-1.0 + lift * 0.75);
        if v.y < 0.0 && cos > 1e-6 {
            let k = v.y * -0.1 * lift;
            v = V::new(v.x + x * k, v.y + k, v.z + z * k);
        }
        if sin < 0.0 && cos > 1e-6 {
            let k = was * -sin * 0.04;
            v = V::new(v.x - x * k, v.y + k * 3.2, v.z - z * k);
        }
        if cos > 1e-6 {
            v = V::new(v.x + (x * was - v.x) * 0.1, v.y, v.z + (z * was - v.z) * 0.1);
        }
        self.velocity = V::new(v.x * f64::from(0.99f32), v.y * f64::from(0.98f32), v.z * f64::from(0.99f32));
        let was = self.velocity.x.hypot(self.velocity.z);
        if v.y > -0.5 {
            self.p.fall = self.p.fall.min(1.0);
        }
        self.go(self.velocity)?;
        if self.bumped {
            self.p.crash = ((was - self.velocity.x.hypot(self.velocity.z)) * 10.0 - 3.0).max(0.0) as f32;
        }
        Ok(())
    }

    /// `Entity.move`.
    fn go(&mut self, mut by: V) -> Never<()> {
        let hold = std::mem::take(&mut self.p.hold);
        if hold != [0.0; 3] {
            by = V::new(by.x * hold[0] as f64, by.y * hold[1] as f64, by.z * hold[2] as f64);
            self.velocity = V::ZERO;
        }
        let edge = EdgeBackoffInput { movement: by, bounds: self.bounds(self.p.pose), flying: self.p.flying, self_or_player: true, fall_distance: self.p.fall as f64, query_budget: 512 };
        by = back_off_from_edge(self, edge).unwrap_or(by);
        let want = [by.x as f32, by.y as f32, by.z as f32];
        let me = [WIDTH, self.p.height()];
        let g = &Trodden { g: self.g, feet: self.p.pos[1], boots: self.p.traits.snow && !self.p.crouching, falls: self.p.fall > 2.5 };
        let got = sweep(self.p.pos, want, me, g);
        let blocked = |g: &Vec3| g[0] != want[0] || g[2] != want[2];
        let mut best = got;
        // Steps up ledges as the game does, by trying the same move from higher up.
        if blocked(&got) && (self.p.on_ground || want[1] < 0.0 && got[1] != want[1]) {
            let up = sweep(self.p.pos, [0.0, STEP, 0.0], me, g)[1];
            let lifted = [self.p.pos[0], self.p.pos[1] + up as f64, self.p.pos[2]];
            let across = sweep(lifted, [want[0], 0.0, want[2]], me, g);
            let there = [lifted[0] + across[0] as f64, lifted[1], lifted[2] + across[2] as f64];
            let down = sweep(there, [0.0, -up, 0.0], me, g)[1];
            if across[0].powi(2) + across[2].powi(2) > got[0].powi(2) + got[2].powi(2) + 1e-7 {
                best = [across[0], up + down, across[2]];
            }
        }
        let exact = [by.x, by.y, by.z];
        let moved: [f64; 3] = std::array::from_fn(|i| if best[i] == want[i] { exact[i] } else { best[i] as f64 });
        for i in 0..3 {
            self.p.pos[i] += moved[i];
        }
        let hit: [bool; 3] = std::array::from_fn(|i| if i == 1 { got[1] != want[1] } else { (exact[i] - moved[i]).abs() >= 1e-5 });
        self.bumped = hit[0] || hit[2];
        self.p.bumped = self.bumped;
        self.p.grazed = self.bumped && self.grazes(moved);
        self.p.on_ground = hit[1] && want[1] < 0.0;
        let below = self.under(0.2);
        let feel = self.g.feel(below[0], below[1], below[2]);
        if hit[0] {
            self.velocity.x = 0.0;
        }
        if hit[2] {
            self.velocity.z = 0.0;
        }
        if hit[1] {
            // `restitute_movement`, for the one thing that bounces: the block under a fall.
            let old = self.velocity.y;
            let back = if self.p.crouching || !self.p.on_ground || -old <= 0.08 { 0.0 } else { feel.bounce as f64 };
            let part = if back > 0.0 { moved[1] / old } else { 0.0 };
            self.velocity.y = (part * 0.08 - old) * (1.0 + part * (f64::from(0.98f32) - 1.0)) * back;
        }
        // Falls and steps.
        let p = &mut *self.p;
        let down = (p.last[1] - p.pos[1]) as f32;
        if p.on_ground {
            let fell = p.fall + down.max(0.0);
            p.landed = (p.fall > 0.0).then_some(if p.crouching { fell } else { fell * (1.0 - feel.bounce).clamp(0.0, 1.0) });
            p.fall = 0.0;
            p.walked += (moved[0].powi(2) + moved[2].powi(2)).sqrt() as f32;
        } else {
            p.fall = if p.flying || p.climbing { 0.0 } else { p.fall + down.max(0.0) };
            if p.wet || p.climbing {
                p.walked += moved.iter().map(|v| v * v).sum::<f64>().sqrt() as f32;
            }
        }
        // `Entity.getBlockSpeedFactor`: of the block stood in, or else on.
        if !p.flying {
            let speed = self.factor(|f| f.speed) as f64;
            (self.velocity.x, self.velocity.z) = (self.velocity.x * speed, self.velocity.z * speed);
        }
        Ok(())
    }
    /// `LocalPlayer.isHorizontalCollisionMinor`: along a wall rather than into it.
    fn grazes(&self, moved: [f64; 3]) -> bool {
        let (sin, cos) = (self.p.yaw as f64).sin_cos();
        let i = self.input;
        let (x, z) = (i.x * cos - i.z * sin, i.z * cos + i.x * sin);
        let (a, m) = (x * x + z * z, moved[0].powi(2) + moved[2].powi(2));
        a >= 1e-5 && m >= 1e-5 && ((x * moved[0] + z * moved[2]) / (a * m).sqrt()).acos() < 0.139_626_34
    }

    /// Takes the pose the player is in now: `Player.updatePlayerPose`. And what the blocks around do.
    fn settle(&mut self) {
        let wanted = if self.p.swimming || self.p.gliding { Pose::Swimming } else if self.p.crouching { Pose::Crouching } else { Pose::Standing };
        if self.fits(Pose::Swimming) {
            self.p.pose = if self.fits(wanted) { wanted } else if self.fits(Pose::Crouching) { Pose::Crouching } else { Pose::Swimming };
        }
        self.p.climbing = self.climbs();
        self.p.snowed = false;
        if self.p.traits.slow_fall || self.p.traits.lift > 0 {
            self.p.fall = 0.0;
        }
        let feet = self.p.pos.map(|v| v.floor() as i32);
        let b = self.bounds(self.p.pose);
        let (lo, hi) = (b.min_position(), b.max_position());
        let lo = [lo.x + 1e-5, lo.y + 1e-5, lo.z + 1e-5].map(|v| v.floor() as i32);
        let hi = [hi.x - 1e-5, hi.y - 1e-5, hi.z - 1e-5].map(|v| v.floor() as i32);
        for (x, y, z) in cells(lo, hi) {
            let hold = self.g.feel(x, y, z).hold;
            self.p.snowed |= hold == POWDER;
            // Powder snow holds only those whose feet are in it.
            if hold != [0.0; 3] && !self.p.flying && (hold != POWDER || [x, y, z] == feet) {
                (self.p.hold, self.p.fall) = (hold, 0.0);
            }
        }
    }
    fn climbs(&self) -> bool {
        let [x, y, z] = self.p.pos.map(|v| v.floor() as i32);
        !self.p.flying && self.g.climbs(x, y, z)
    }

    fn bounds(&self, pose: Pose) -> Aabb {
        let ([x, y, z], r) = (self.p.pos, WIDTH as f64 / 2.0);
        Aabb::new(V::new(x - r, y, z - r), V::new(x + r, y + pose.height() as f64, z + r))
    }
    fn fits(&self, pose: Pose) -> bool {
        self.empty(self.bounds(pose))
    }
    /// Whether nothing solid is in a box; what only touches it does not count.
    fn empty(&self, b: Aabb) -> bool {
        const E: f64 = 1e-4;
        let (lo, hi) = (b.min_position(), b.max_position());
        let (lo, hi) = ([lo.x + E, lo.y + E, lo.z + E], [hi.x - E, hi.y - E, hi.z - E]);
        let first = lo.map(|v| v.floor() as i32);
        let mut free = true;
        for c in cells([first[0], first[1] - 1, first[2]], hi.map(|v| v.floor() as i32)) {
            let at = [c.0 as f64, c.1 as f64, c.2 as f64];
            self.g.boxes(c.0, c.1, c.2, &mut |b| free &= (0..3).any(|i| at[i] + b[i] as f64 >= hi[i] || at[i] + b[i + 3] as f64 <= lo[i]));
            if !free {
                return false;
            }
        }
        true
    }
    /// The block that carries the player, looked for so far below the feet.
    fn under(&self, down: f64) -> [i32; 3] {
        let [x, y, z] = self.p.pos;
        let middle = [x, y - down, z].map(|v| v.floor() as i32);
        let solid = |c: [i32; 3]| {
            let mut any = false;
            self.g.boxes(c[0], c[1], c[2], &mut |_| any = true);
            any
        };
        if !self.p.on_ground || solid(middle) {
            return middle;
        }
        // Over an edge: the nearest one under the feet.
        let r = WIDTH as f64 / 2.0 - 1e-4;
        let far = |c: &[i32; 3]| (c[0] as f64 + 0.5 - x).powi(2) + (c[2] as f64 + 0.5 - z).powi(2);
        let around = cells([(x - r).floor() as i32, middle[1], (z - r).floor() as i32], [(x + r).floor() as i32, middle[1], (z + r).floor() as i32]).map(|c| [c.0, c.1, c.2]);
        around.filter(|&c| solid(c)).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap_or(middle)
    }
    /// A block's effect: of the one stood in, or else of the one stood on.
    fn factor(&self, of: impl Fn(Feel) -> f32) -> f32 {
        let [x, y, z] = self.p.pos.map(|v| v.floor() as i32);
        let own = of(self.g.feel(x, y, z));
        if own != 1.0 || self.g.liquid(x, y, z).is_some() {
            return own;
        }
        let u = self.under(0.500_001);
        of(self.g.feel(u[0], u[1], u[2]))
    }
    fn fluid(&self, p: BlockPos) -> FluidState {
        self.g.liquid(p.x, p.y, p.z).map_or(FluidState::EMPTY, |l| {
            let still = l.amount >= 8 && !l.falling;
            let kind = match (l.lava, still) {
                (false, true) => FluidKind::Water,
                (false, false) => FluidKind::FlowingWater,
                (true, true) => FluidKind::Lava,
                (true, false) => FluidKind::FlowingLava,
            };
            FluidState::new(kind, l.amount, l.falling)
        })
    }
    fn full(&self, p: BlockPos) -> bool {
        let mut full = false;
        self.g.boxes(p.x, p.y, p.z, &mut |b| full |= b == [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
        full
    }
}
fn cells(lo: [i32; 3], hi: [i32; 3]) -> impl Iterator<Item = (i32, i32, i32)> {
    (lo[1]..=hi[1]).flat_map(move |y| (lo[2]..=hi[2]).flat_map(move |z| (lo[0]..=hi[0]).map(move |x| (x, y, z))))
}

impl<G: Ground> LivingAirWorld for Body<'_, G> {
    type Error = Infallible;
    fn movement_support_position(&mut self) -> Never<BlockPos> {
        let [x, y, z] = self.under(0.500_001);
        Ok(BlockPos::new(x, y, z))
    }
    fn on_ground(&mut self) -> Never<bool> {
        Ok(self.p.on_ground)
    }
    fn block_friction(&mut self, p: BlockPos) -> Never<f32> {
        Ok(self.g.feel(p.x, p.y, p.z).friction)
    }
    fn friction_modifier(&mut self) -> Never<f64> {
        Ok(1.0)
    }
    fn speed(&mut self) -> Never<f32> {
        Ok(if self.p.sprinting { 0.1 * 1.3 } else { 0.1 } * self.p.traits.speed)
    }
    /// `Player.getFlyingSpeed`: in the air, flying or not.
    fn flying_speed(&mut self) -> Never<f32> {
        Ok(match (self.p.flying, self.p.sprinting) {
            (true, run) => 0.05 * if run { 2.0 } else { 1.0 },
            (false, true) => 0.026,
            (false, false) => 0.02,
        })
    }
    fn yaw(&mut self) -> Never<f32> {
        Ok(self.p.yaw.to_degrees())
    }
    fn velocity(&self) -> V {
        self.velocity
    }
    fn set_velocity(&mut self, v: V) -> Never<()> {
        self.velocity = v;
        Ok(())
    }
    fn on_climbable(&mut self) -> Never<bool> {
        Ok(self.climbs())
    }
    fn reset_fall_distance(&mut self) -> Never<()> {
        self.p.fall = 0.0;
        Ok(())
    }
    fn in_scaffolding(&mut self) -> Never<bool> {
        Ok(false)
    }
    fn suppressing_ladder_slide(&mut self) -> Never<bool> {
        Ok(self.p.crouching)
    }
    fn is_player_class(&self) -> bool {
        true
    }
    fn move_self(&mut self, _: &mut MoveGate, by: V) -> Never<()> {
        self.go(by)
    }
    fn horizontal_collision(&self) -> bool {
        self.bumped
    }
    fn jumping(&self) -> bool {
        self.jumping
    }
    fn was_in_powder_snow(&self) -> bool {
        self.p.snowed
    }
    fn can_walk_powder_snow(&mut self) -> Never<bool> {
        Ok(self.p.traits.snow)
    }
    fn levitation_amplifier(&mut self) -> Never<Option<i32>> {
        Ok((self.p.traits.lift as i32).checked_sub(1).filter(|&a| a >= 0))
    }
    fn is_client_side(&mut self) -> Never<bool> {
        Ok(false)
    }
    fn has_chunk_at(&mut self, _: BlockPos) -> Never<bool> {
        Ok(true)
    }
    fn effective_gravity(&mut self) -> Never<f64> {
        Ok(if self.velocity.y <= 0.0 && self.p.traits.slow_fall { 0.01 } else { 0.08 })
    }
    fn y(&self) -> f64 {
        self.p.pos[1]
    }
    fn minimum_y(&mut self) -> Never<i32> {
        Ok(-64)
    }
    fn discard_friction(&mut self) -> Never<bool> {
        Ok(false)
    }
    fn air_drag_modifier(&mut self) -> Never<f64> {
        Ok(1.0)
    }
    fn omnidirectional_air_mover(&mut self) -> Never<bool> {
        Ok(false)
    }
}
impl<G: Ground> LivingFluidWorld for Body<'_, G> {
    fn in_water(&mut self) -> Never<bool> {
        Ok(self.water())
    }
    fn sprinting(&mut self) -> Never<bool> {
        Ok(self.p.sprinting)
    }
    fn water_slow_down(&mut self) -> Never<f32> {
        Ok(0.8)
    }
    fn water_movement_efficiency(&mut self) -> Never<f64> {
        Ok(self.p.traits.wade as f64)
    }
    fn dolphins_grace(&mut self) -> Never<bool> {
        Ok(self.p.grace)
    }
    fn fluid_height(&mut self, tag: TravelFluidTag) -> Never<f64> {
        Ok(self.p.fluids.0.fluid_height(&Tags, if tag == TravelFluidTag::Lava { LAVA } else { WATER }))
    }
    fn fluid_jump_threshold(&mut self) -> Never<f64> {
        Ok(swimming::fluid_jump_threshold(self.p.pose.eye()))
    }
    /// `Entity.isFree`: neither anything solid nor any liquid there.
    fn is_free(&mut self, by: V) -> Never<bool> {
        let b = self.bounds(self.p.pose);
        let (lo, hi) = (b.min_position().add_vector(by), b.max_position().add_vector(by));
        let (first, last) = ([lo.x, lo.y, lo.z].map(|v| v.floor() as i32), [hi.x, hi.y, hi.z].map(|v| v.ceil() as i32 - 1));
        Ok(self.empty(Aabb::new(lo, hi)) && !cells(first, last).any(|c| self.g.liquid(c.0, c.1, c.2).is_some()))
    }
    fn is_vehicle(&mut self) -> Never<bool> {
        Ok(false)
    }
    fn can_float_while_ridden(&mut self) -> Never<bool> {
        Ok(false)
    }
    fn swimming(&mut self) -> Never<bool> {
        Ok(self.p.swimming)
    }
}
impl<G: Ground> LivingMotionWorld for Body<'_, G> {
    type Error = Infallible;
    fn velocity(&self) -> V {
        self.velocity
    }
    fn set_velocity(&mut self, v: V) -> Never<()> {
        self.velocity = v;
        Ok(())
    }
    fn jump_strength(&mut self) -> Never<f64> {
        Ok(f64::from(0.42f32))
    }
    fn block_jump_factor(&mut self) -> Never<f32> {
        Ok(self.factor(|f| f.jump))
    }
    fn has_jump_boost(&mut self) -> Never<bool> {
        Ok(self.p.traits.jump > 0)
    }
    fn jump_boost_amplifier(&mut self) -> Never<i32> {
        Ok(self.p.traits.jump as i32 - 1)
    }
    fn sprinting(&mut self) -> Never<bool> {
        Ok(self.p.sprinting)
    }
    fn yaw(&mut self) -> Never<f32> {
        Ok(self.p.yaw.to_degrees())
    }
    fn mark_needs_sync(&mut self) {}
    fn no_gravity(&mut self) -> Never<bool> {
        Ok(false)
    }
    fn gravity_attribute(&mut self) -> Never<f64> {
        Ok(0.08)
    }
    fn has_slow_falling(&mut self) -> Never<bool> {
        Ok(self.p.traits.slow_fall)
    }
    fn controlling_passenger_is_player(&mut self) -> Never<bool> {
        Ok(false)
    }
    fn speed(&mut self) -> Never<f32> {
        LivingAirWorld::speed(self)
    }
    fn omnidirectional_air_mover(&mut self) -> Never<bool> {
        Ok(false)
    }
    fn air_drag_modifier(&mut self) -> Never<f64> {
        Ok(1.0)
    }
}
impl<G: Ground> SwimmingWorld for Body<'_, G> {
    type Error = Infallible;
    fn is_swimming(&mut self) -> Never<bool> {
        Ok(self.p.swimming)
    }
    fn is_sprinting(&mut self) -> Never<bool> {
        Ok(self.p.sprinting)
    }
    fn is_in_swimmable_liquid(&mut self) -> Never<bool> {
        Ok(self.water())
    }
    fn is_passenger(&mut self) -> Never<bool> {
        Ok(false)
    }
    fn is_eye_in_swimmable(&mut self) -> Never<bool> {
        Ok(self.p.under)
    }
    fn block_position(&self) -> BlockPos {
        let [x, y, z] = self.p.pos.map(|v| v.floor() as i32);
        BlockPos::new(x, y, z)
    }
    fn swimmable_at(&mut self, p: BlockPos) -> Never<bool> {
        Ok(self.g.liquid(p.x, p.y, p.z).is_some_and(|l| !l.lava))
    }
    fn is_in_water(&mut self) -> Never<bool> {
        Ok(self.water())
    }
    fn is_under_water(&mut self) -> Never<bool> {
        Ok(self.p.under)
    }
    fn set_swimming(&mut self, on: bool) -> Never<()> {
        self.p.swimming = on;
        Ok(())
    }
}
impl<G: Ground> EdgeBackoffWorld for Body<'_, G> {
    type Error = Infallible;
    fn max_up_step(&mut self) -> Never<f32> {
        Ok(STEP)
    }
    fn staying_on_ground_surface(&mut self) -> Never<bool> {
        Ok(self.p.crouching)
    }
    fn on_ground(&mut self) -> Never<bool> {
        Ok(self.p.on_ground)
    }
    fn no_collision(&mut self, b: Aabb) -> Never<bool> {
        Ok(self.empty(b))
    }
}
impl<G: Ground> FluidMembership for Body<'_, G> {
    fn fluid_in_tag(&self, fluid: FluidKind, tag: FluidTagId) -> bool {
        Tags.fluid_in_tag(fluid, tag)
    }
}
impl<G: Ground> CurrentTarget for Body<'_, G> {
    type Error = Infallible;
    fn is_player_class(&self) -> bool {
        true
    }
    fn velocity(&mut self) -> Never<V> {
        Ok(self.velocity)
    }
    fn add_delta_movement(&mut self, by: V) -> Never<()> {
        self.velocity = self.velocity.add_vector(by);
        Ok(())
    }
}
impl<G: Ground> FluidHeightWorld for Body<'_, G> {
    type Error = Infallible;
    fn fluid(&mut self, [x, y, z]: [i32; 3]) -> Never<FluidState> {
        Ok(Body::fluid(self, BlockPos::new(x, y, z)))
    }
    fn sturdy_down(&mut self, [x, y, z]: [i32; 3]) -> Never<bool> {
        Ok(self.full(BlockPos::new(x, y, z)))
    }
}
impl<G: Ground> FluidFlowWorld for Body<'_, G> {
    type Error = Infallible;
    type Block = BlockPos;
    fn fluid(&mut self, p: BlockPos) -> Never<FluidState> {
        Ok(Body::fluid(self, p))
    }
    fn block(&mut self, p: BlockPos) -> Never<BlockPos> {
        Ok(p)
    }
    fn blocks_fluid_flow(&self, p: BlockPos) -> bool {
        self.full(p)
    }
    fn is_ice_class(&self, p: BlockPos) -> bool {
        // Nothing else is as smooth.
        self.g.feel(p.x, p.y, p.z).friction > 0.9
    }
    fn is_face_sturdy(&mut self, p: BlockPos, _: BlockPos, _: Direction) -> Never<bool> {
        Ok(self.full(p))
    }
}
impl<G: Ground> FluidInteractionWorld for Body<'_, G> {
    type Error = Infallible;
    type Chunk = ();
    fn interaction_box(&mut self) -> Never<Option<Aabb>> {
        let b = self.bounds(self.p.pose);
        let (lo, hi) = (b.min_position(), b.max_position());
        Ok(Some(Aabb::new(V::new(lo.x + 1e-3, lo.y + 1e-3, lo.z + 1e-3), V::new(hi.x - 1e-3, hi.y - 1e-3, hi.z - 1e-3))))
    }
    fn loaded_chunk(&mut self, _: i32, _: i32) -> Never<Option<()>> {
        Ok(Some(()))
    }
    fn chunk_sections(&mut self, (): ()) -> Never<FluidSections<'_>> {
        // Any may hold some: a look at the few blocks costs no more than keeping count.
        Ok(FluidSections { minimum_section_y: (self.p.pos[1].floor() as i32 >> 4) - 2, has_fluid: &[true; 5] })
    }
    fn bounding_box_min_y(&self) -> f64 {
        self.p.pos[1]
    }
    fn block_x(&self) -> i32 {
        self.p.pos[0].floor() as i32
    }
    fn eye_y(&mut self) -> Never<f64> {
        Ok(self.p.pos[1] + self.p.pose.eye() as f64)
    }
    fn block_z(&self) -> i32 {
        self.p.pos[2].floor() as i32
    }
    fn fluid_state(&mut self, p: BlockPos) -> Never<FluidState> {
        Ok(Body::fluid(self, p))
    }
    fn fluid_height(&mut self, s: FluidState, p: BlockPos) -> Never<f32> {
        s.height_at(self, [p.x, p.y, p.z])
    }
    fn camera_height(&mut self, s: FluidState, p: BlockPos) -> Never<f32> {
        s.camera_height_at(self, [p.x, p.y, p.z])
    }
    fn flow(&mut self, s: FluidState, p: BlockPos) -> Never<V> {
        flow_at(self, s, p)
    }
    fn flow_scale(&mut self, fluid: FluidKind) -> Never<f64> {
        Ok(if matches!(fluid, FluidKind::Lava | FluidKind::FlowingLava) { 0.007 / 3.0 } else { 0.014 })
    }
}

/// How far a box standing at `from`, `size` wide and high, gets along `by`: down or up first, then the longer way
/// across.
pub fn sweep(from: [f64; 3], by: Vec3, size: [f32; 2], ground: &(impl Ground + ?Sized)) -> Vec3 {
    // Relative to the block at the feet, so that single precision is enough anywhere in the world.
    let base = from.map(|v| v.floor() as i32);
    let p: Vec3 = std::array::from_fn(|i| (from[i] - base[i] as f64) as f32);
    let h = size[0] / 2.0;
    let mut me = [p[0] - h, p[1], p[2] - h, p[0] + h, p[1] + size[1], p[2] + h];
    // One more below: fences reach half a block over their own. Nothing reaches out sideways.
    let lo: [i32; 3] = std::array::from_fn(|i| (me[i] + by[i].min(0.0) - 1e-3).floor() as i32 - (i == 1) as i32);
    let hi: [i32; 3] = std::array::from_fn(|i| (me[i + 3] + by[i].max(0.0) + 1e-3).floor() as i32);
    let mut boxes: Vec<[f32; 6]> = Vec::with_capacity(8);
    for y in lo[1]..=hi[1] {
        for z in lo[2]..=hi[2] {
            for x in lo[0]..=hi[0] {
                let o = [x as f32, y as f32, z as f32];
                ground.boxes(x + base[0], y + base[1], z + base[2], &mut |b| boxes.push(std::array::from_fn(|i| b[i] + o[i % 3])));
            }
        }
    }
    let mut out = by;
    let order = if by[0].abs() < by[2].abs() { [1, 2, 0] } else { [1, 0, 2] };
    const E: f32 = 1e-4;
    for a in order {
        let mut d = by[a];
        for b in &boxes {
            if (0..3).filter(|&i| i != a).all(|i| me[i] < b[i + 3] - E && me[i + 3] > b[i] + E) {
                if d > 0.0 && me[a + 3] <= b[a] + E {
                    d = d.min((b[a] - me[a + 3]).max(0.0));
                } else if d < 0.0 && me[a] >= b[a + 3] - E {
                    d = d.max((b[a + 3] - me[a]).min(0.0));
                }
            }
        }
        me[a] += d;
        me[a + 3] += d;
        out[a] = d;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Flat ground to y 64, a half block at x 3, a wall two high at x 8. Behind z 20 a basin, five deep, filled to
    /// the brim but for what water always leaves; ice behind z 40, and a stream that runs along x behind z -20.
    struct Flat;
    impl Flat {
        fn basin(x: i32, y: i32, z: i32) -> bool {
            (21..30).contains(&z) && (0..12).contains(&x) && (59..64).contains(&y)
        }
    }
    impl Ground for Flat {
        fn boxes(&self, x: i32, y: i32, z: i32, each: &mut dyn FnMut([f32; 6])) {
            if (y < 64 && !Self::basin(x, y, z)) || (x == 8 && y < 66 && z < 20) {
                each([0.0, 0.0, 0.0, 1.0, 1.0, 1.0]);
            } else if x == 3 && y == 64 && z < 20 {
                each([0.0, 0.0, 0.0, 1.0, 0.5, 1.0]);
            }
        }
        fn liquid(&self, x: i32, y: i32, z: i32) -> Option<Liquid> {
            if z == -20 && y == 64 && (100..108).contains(&x) {
                return Some(Liquid { lava: false, amount: (108 - x) as u8, falling: false });
            }
            Self::basin(x, y, z).then_some(Liquid { lava: false, amount: 8, falling: false })
        }
        fn feel(&self, _: i32, y: i32, z: i32) -> Feel {
            if z > 40 && y < 64 { Feel { friction: 0.98, ..Feel::default() } } else { Feel::default() }
        }
    }
    /// Yaw that walks toward +x.
    const EAST: f32 = -std::f32::consts::FRAC_PI_2;
    const AHEAD: Input = Input { walk: [0.0, 1.0], jump: false, sneak: false, sprint: false, hungry: false };
    /// Blocks a second along z, once the speed no longer changes.
    fn pace(from: [f64; 3], input: Input, settle: usize) -> f64 {
        let mut p = Player::new(from, 0.0);
        (0..settle).for_each(|_| p.tick(&input, &Flat));
        let start = p.pos[2];
        (0..20).for_each(|_| p.tick(&input, &Flat));
        p.pos[2] - start
    }
    #[test]
    fn falls_and_lands() {
        let mut p = Player::new([0.5, 70.0, 0.5], 0.0);
        let mut fell = None;
        for _ in 0..60 {
            p.tick(&Input::default(), &Flat);
            fell = fell.or(p.landed);
        }
        assert!(p.on_ground && (p.pos[1] - 64.0).abs() < 1e-3, "{p:?}");
        assert!((fell.unwrap() - 6.0).abs() < 0.01, "{fell:?}");
    }
    /// The speeds measured in the game: https://minecraft.wiki/w/Transportation.
    #[test]
    fn moves_at_the_games_speeds() {
        let near = |a: f64, b: f64| (a - b).abs() < 0.02;
        let on_foot = pace([100.5, 64.0, -100.5], AHEAD, 40);
        assert!(near(on_foot, 4.317), "walking {on_foot}");
        let run = pace([100.5, 64.0, -100.5], Input { sprint: true, ..AHEAD }, 40);
        assert!(near(run, 5.612), "running {run}");
        let sneak = pace([100.5, 64.0, -100.5], Input { sneak: true, ..AHEAD }, 40);
        assert!(near(sneak, 1.295), "sneaking {sneak}");
        let mut p = Player::new([100.5, 90.0, 0.5], 0.0);
        p.flying = true;
        (0..80).for_each(|_| p.tick(&AHEAD, &Flat));
        let start = p.pos[2];
        (0..20).for_each(|_| p.tick(&AHEAD, &Flat));
        assert!(near(p.pos[2] - start, 10.89), "flying {}", p.pos[2] - start);
        // Hungry, one only walks.
        let hungry = pace([100.5, 64.0, -100.5], Input { sprint: true, hungry: true, ..AHEAD }, 40);
        assert!(near(hungry, 4.317), "{hungry}");
    }
    #[test]
    fn a_run_lasts_until_one_stops_or_hits_a_wall() {
        let mut p = Player::new([4.5, 64.0, 0.5], EAST);
        p.tick(&Input { sprint: true, ..AHEAD }, &Flat);
        p.tick(&AHEAD, &Flat);
        assert!(p.sprinting);
        (0..40).for_each(|_| p.tick(&AHEAD, &Flat));
        assert!(!p.sprinting && (p.pos[0] - 7.7).abs() < 0.01, "{p:?}");
    }
    #[test]
    fn steps_onto_a_slab_and_stops_at_a_wall() {
        let mut p = Player::new([1.5, 64.0, 0.5], EAST);
        let mut top = 0.0f64;
        for _ in 0..80 {
            p.tick(&AHEAD, &Flat);
            top = top.max(p.pos[1]);
        }
        assert!((top - 64.5).abs() < 0.01 && (p.pos[0] - 7.7).abs() < 0.01, "{p:?} {top}");
    }
    #[test]
    fn sneaking_stops_at_an_edge_and_a_fall_is_measured() {
        let mut p = Player::new([8.5, 66.0, 0.5], EAST);
        let sneak = Input { sneak: true, ..AHEAD };
        (0..80).for_each(|_| p.tick(&sneak, &Flat));
        assert!(p.on_ground && (p.pos[1] - 66.0).abs() < 1e-3 && p.pos[0] < 9.31, "{p:?}");
        let mut fell = None;
        for _ in 0..60 {
            p.tick(&AHEAD, &Flat);
            fell = fell.or(p.landed);
        }
        assert!((fell.unwrap() - 2.0).abs() < 0.01, "{fell:?}");
    }
    #[test]
    fn jumps_a_block_and_a_quarter() {
        let mut p = Player::new([0.5, 64.0, 0.5], 0.0);
        (0..2).for_each(|_| p.tick(&Input::default(), &Flat));
        let mut top = 0.0f64;
        for i in 0..12 {
            p.tick(&Input { jump: i == 0, ..Default::default() }, &Flat);
            top = top.max(p.pos[1]);
        }
        assert!((top - 65.252).abs() < 0.01, "{top}");
    }
    #[test]
    fn climbs_out_of_water_onto_the_bank() {
        let mut p = Player::new([5.5, 60.0, 27.5], 0.0);
        let out = Input { jump: true, ..AHEAD };
        let mut ticks = 0;
        while !(p.on_ground && p.pos[1] >= 64.0) {
            p.tick(&out, &Flat);
            ticks += 1;
            assert!(ticks < 200, "still in the water: {p:?}");
        }
        assert!(p.pos[2] > 29.7, "{p:?}");
    }
    #[test]
    fn swims_with_the_head_under_and_sinks_without_doing_anything() {
        let mut p = Player::new([5.5, 60.0, 21.5], 0.0);
        let swim = Input { sprint: true, ..AHEAD };
        (0..6).for_each(|_| p.tick(&swim, &Flat));
        assert!(p.swimming && p.pose == Pose::Swimming && p.height() == 0.6, "{p:?}");
        let mut p = Player::new([5.5, 62.0, 25.5], 0.0);
        (0..160).for_each(|_| p.tick(&Input::default(), &Flat));
        assert!(p.on_ground && (p.pos[1] - 59.0).abs() < 1e-3, "{p:?}");
    }
    #[test]
    fn ice_is_slippery_and_a_stream_carries_one_along() {
        let slide = |z: f64| {
            let mut p = Player::new([50.5, 64.0, z], EAST);
            (0..30).for_each(|_| p.tick(&AHEAD, &Flat));
            let at = p.pos[0];
            (0..30).for_each(|_| p.tick(&Input::default(), &Flat));
            p.pos[0] - at
        };
        assert!(slide(50.5) > 1.5 && slide(-50.5) < 0.3, "{} {}", slide(50.5), slide(-50.5));
        let mut p = Player::new([101.5, 64.0, -19.5], 0.0);
        (0..60).for_each(|_| p.tick(&Input::default(), &Flat));
        assert!(p.pos[0] > 103.0, "{p:?}");
    }
}
