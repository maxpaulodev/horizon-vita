//! How mobs move their parts: Minecraft's `EntityModel.setupAnim` of each family, ported from Horizon's `mobs/anim.rs`,
//! `mobs/body_anim.rs` and the files of the mobs themselves. Everything here is in the game's own space, y down, the
//! front toward -z.
use crate::mobs::{Mob, Species, flag};
use crate::pack::Motion;
use horizon_core::geometry::trig::Mth;
use std::f32::consts::PI;

/// A part's name in a number.
pub const fn key(name: &str) -> u32 {
    let (b, mut h, mut i) = (name.as_bytes(), 0x811c_9dc5u32, 0);
    while i < b.len() {
        h = (h ^ b[i] as u32).wrapping_mul(0x0100_0193);
        i += 1;
    }
    h
}
/// A move, turns about x, y and z, and sizes.
pub type Pose = [f32; 9];

/// The parts of a model as they are posed for one drawing.
#[derive(Default)]
pub struct Poses {
    pub keys: Vec<u32>,
    pub all: Vec<Pose>,
    /// Neither these nor what hangs on them is drawn; of those in `bare` only what hangs on them.
    pub hidden: u128,
    pub bare: u128,
    none: Pose,
}
impl Poses {
    pub fn reset(&mut self, parts: &[crate::pack::Part]) {
        self.keys.clear();
        self.all.clear();
        self.keys.extend(parts.iter().map(|p| p.key));
        self.all.extend(parts.iter().map(|p| p.pose));
        (self.hidden, self.bare) = (0, 0);
    }
    fn find(&self, name: &str) -> Option<usize> {
        let k = key(name);
        self.keys.iter().position(|&x| x == k)
    }
    fn has(&self, name: &str) -> bool {
        self.find(name).is_some()
    }
    pub fn get(&mut self, name: &str) -> &mut Pose {
        match self.find(name) {
            Some(i) => &mut self.all[i],
            None => &mut self.none,
        }
    }
    fn xrot(&mut self, name: &str, v: f32) {
        self.get(name)[3] = v;
    }
    fn yrot(&mut self, name: &str, v: f32) {
        self.get(name)[4] = v;
    }
    fn zrot(&mut self, name: &str, v: f32) {
        self.get(name)[5] = v;
    }
    fn visible(&mut self, name: &str, yes: bool) {
        if let Some(i) = self.find(name) {
            self.hidden = self.hidden & !(1 << i) | (!yes as u128) << i;
        }
    }
    fn skip_draw(&mut self, name: &str) {
        if let Some(i) = self.find(name) {
            self.bare |= 1 << i;
        }
    }
}

/// `LivingEntityRenderState`, what the poses are worked out from.
#[derive(Clone, Copy, Debug)]
pub struct State {
    pub pos: f32,
    pub speed: f32,
    pub age: f32,
    /// The head's turn from the body, and its nod, in degrees.
    pub y_rot: f32,
    pub x_rot: f32,
    pub swing: f32,
    pub baby: bool,
    pub partial: f32,
    /// `Mob::v` between two ticks.
    pub v: [f32; 8],
}
/// Since when a motion plays.
type Clock = Option<f32>;

fn rot_lerp_rad(a: f32, from: f32, to: f32) -> f32 {
    from + a * ((to - from + PI).rem_euclid(PI * 2.0) - PI)
}
/// `Mth.rotLerp`, which the game feeds these angles as they are.
fn rot_lerp(t: f32, from: f32, to: f32) -> f32 {
    from + t * crate::mobs::wrap(to - from)
}
fn lerp(a: f32, p: f32, q: f32) -> f32 {
    p + a * (q - p)
}
fn head_look(p: &mut Poses, s: &State) {
    p.xrot("head", s.x_rot.to_radians());
    p.yrot("head", s.y_rot.to_radians());
}
fn adds(p: &mut Poses, part: &str, i: usize, v: f32) {
    p.get(part)[i] += v;
}

fn motion(name: &str) -> Option<&'static Motion> {
    let k = key(name);
    crate::pack::pack()?.motions.iter().find(|m| m.key == k)
}
/// `KeyframeAnimation.Entry.apply`.
fn play(m: &Motion, seconds: f32, scale: f32, p: &mut Poses) {
    let t = if m.looping && m.length > 0.0 { seconds % m.length } else { seconds };
    for c in &m.channels {
        let Some(i) = p.keys.iter().position(|&k| k == c.part) else { continue };
        let k = &c.frames;
        let first = k.iter().position(|f| t <= f.time).unwrap_or(k.len());
        let prev = first.saturating_sub(1);
        let next = (prev + 1).min(k.len() - 1);
        let a = if next != prev { ((t - k[prev].time) / (k[next].time - k[prev].time)).clamp(0.0, 1.0) } else { 0.0 };
        let v: [f32; 3] = if k[next].smooth {
            let [p0, p1, p2, p3] = [prev.saturating_sub(1), prev, next, (next + 1).min(k.len() - 1)].map(|i| k[i].to);
            std::array::from_fn(|i| 0.5 * (2.0 * p1[i] + (p2[i] - p0[i]) * a + (2.0 * p0[i] - 5.0 * p1[i] + 4.0 * p2[i] - p3[i]) * a * a + (3.0 * p1[i] - p0[i] - 3.0 * p2[i] + p3[i]) * a * a * a))
        } else {
            std::array::from_fn(|i| lerp(a, k[prev].to[i], k[next].from[i]))
        };
        let pose = &mut p.all[i];
        (0..3).for_each(|i| pose[c.what as usize * 3 + i] += v[i] * scale);
    }
}
fn run(name: &str, clock: &Clock, s: &State, p: &mut Poses) {
    if let (Some(from), Some(m)) = (clock, motion(name)) {
        play(m, (s.age - from) * 0.05, 1.0, p);
    }
}
fn walk(name: &str, s: &State, factor: f32, scale: f32, p: &mut Poses) {
    if let Some(m) = motion(name) {
        play(m, s.pos * 0.05 * factor, (s.speed * scale).min(1.0), p);
    }
}

fn quadruped(p: &mut Poses, s: &State) {
    head_look(p, s);
    legs(p, s, 1.4);
}
fn legs(p: &mut Poses, s: &State, much: f32) {
    let (a, b) = ((s.pos * 0.6662).mcos() * much * s.speed, (s.pos * 0.6662 + PI).mcos() * much * s.speed);
    p.xrot("right_hind_leg", a);
    p.xrot("left_hind_leg", b);
    p.xrot("right_front_leg", b);
    p.xrot("left_front_leg", a);
}
/// `AnimationUtils.bobModelPart`.
fn bob(p: &mut Poses, n: &str, age: f32, scale: f32) {
    let q = p.get(n);
    q[5] += scale * ((age * 0.09).mcos() * 0.05 + 0.05);
    q[3] += scale * ((age * 0.067).msin() * 0.05);
}

/// How an arm is held: `HumanoidModel.ArmPose`.
#[derive(Clone, Copy, PartialEq)]
enum Arm {
    Empty,
    Bow,
    Throw,
}
/// `HumanoidModel.setupAnim`; `zombie` holds the arms out, higher when it is after something.
fn humanoid(p: &mut Poses, s: &State, right: Arm, zombie: Option<bool>, rides: bool) {
    head_look(p, s);
    let (pos, sp) = (s.pos, s.speed);
    p.xrot("right_arm", (pos * 0.6662 + PI).mcos() * sp);
    p.xrot("left_arm", (pos * 0.6662).mcos() * sp);
    p.xrot("right_leg", (pos * 0.6662).mcos() * 1.4 * sp);
    p.xrot("left_leg", (pos * 0.6662 + PI).mcos() * 1.4 * sp);
    if rides {
        seated(p);
        adds(p, "right_arm", 3, -PI / 5.0);
        adds(p, "left_arm", 3, -PI / 5.0);
    }
    let (hx, hy) = (p.get("head")[3], p.get("head")[4]);
    match right {
        Arm::Empty => {}
        Arm::Bow => {
            p.yrot("right_arm", -0.1 + hy);
            p.yrot("left_arm", 0.5 + hy);
            p.xrot("right_arm", -PI / 2.0 + hx);
            p.xrot("left_arm", -PI / 2.0 + hx);
        }
        Arm::Throw => {
            let x = p.get("right_arm")[3];
            p.xrot("right_arm", x * 0.5 - PI);
        }
    }
    let swing = s.swing;
    if swing > 0.0 {
        let body = (swing.sqrt() * PI * 2.0).msin() * 0.2;
        p.yrot("body", body);
        let scale = if s.baby { 0.5 } else { 1.0 };
        let (dx, dz) = (body.mcos() * 5.0 * scale, body.msin() * 5.0 * scale);
        let r = p.get("right_arm");
        (r[0], r[2]) = (-dx, dz);
        r[4] += body;
        let l = p.get("left_arm");
        (l[0], l[2]) = (dx, -dz);
        l[4] += body;
        l[3] += body;
        let a = ((1.0 - (1.0 - swing).powi(4)) * PI).msin();
        let b = (swing * PI).msin() * -(hx - 0.7) * 0.75;
        let r = p.get("right_arm");
        r[3] -= a * 1.2 + b;
        r[4] += body * 2.0;
        r[5] += (swing * PI).msin() * -0.4;
    }
    if let Some(after) = zombie {
        // `AnimationUtils.animateZombieArms`.
        let (y, x) = strike(swing);
        let x = -PI / if after { 1.5 } else { 2.25 } + y * 1.2 - x * 0.4;
        let y = 0.1 - y * 0.6;
        for (arm, side) in [("right_arm", -1.0), ("left_arm", 1.0)] {
            if arm == "right_arm" && right == Arm::Throw {
                continue;
            }
            let v = p.get(arm);
            (v[3], v[4], v[5]) = (x, side * y, 0.0);
        }
    }
    bob(p, "right_arm", s.age, 1.0);
    bob(p, "left_arm", s.age, -1.0);
}
fn strike(swing: f32) -> (f32, f32) {
    ((swing * PI).msin(), ((1.0 - (1.0 - swing) * (1.0 - swing)) * PI).msin())
}
/// The legs of someone who rides.
fn seated(p: &mut Poses) {
    for (leg, side) in [("right_leg", 1.0), ("left_leg", -1.0)] {
        let v = p.get(leg);
        (v[3], v[4], v[5]) = (-1.413_716_7, side * PI / 10.0, side * 0.078_539_82);
    }
}
/// `DrownedModel.setupSwimAnimation`.
fn drowned_swim(p: &mut Poses, s: &State, amount: f32) {
    if amount <= 0.0 {
        return;
    }
    let (sway, kick) = (amount * 0.35 * (0.1 * s.age).msin(), amount * 0.55 * (0.1 * s.age).msin());
    for (arm, side) in [("right_arm", 1.0), ("left_arm", -1.0)] {
        let v = p.get(arm);
        v[3] = rot_lerp_rad(amount, v[3], -PI * 4.0 / 5.0) + side * sway;
        v[5] = rot_lerp_rad(amount, v[5], -side * 0.15);
    }
    adds(p, "left_leg", 3, -kick);
    adds(p, "right_leg", 3, kick);
    p.xrot("head", 0.0);
}
fn triangle_wave(at: f32, period: f32) -> f32 {
    ((at.abs() % period - period * 0.5).abs() - period * 0.25) / (period * 0.25)
}
/// The walk and the arms of illagers; `Armed` with a crossbow or an axe.
#[derive(Clone, Copy, PartialEq)]
enum Illager {
    Crossed,
    Attacking,
    Hold,
    Charge(f32),
    Casting,
}
fn illager(p: &mut Poses, s: &State, pose: Illager, armed: bool, rides: bool) {
    p.visible("hat", false);
    head_look(p, s);
    let (hx, hy) = (s.x_rot.to_radians(), s.y_rot.to_radians());
    let (pos, sp) = (s.pos, s.speed);
    p.xrot("right_arm", (pos * 0.6662 + PI).mcos() * sp);
    p.xrot("left_arm", (pos * 0.6662).mcos() * sp);
    p.xrot("right_leg", (pos * 0.6662).mcos() * 0.7 * sp);
    p.xrot("left_leg", (pos * 0.6662 + PI).mcos() * 0.7 * sp);
    if rides {
        seated(p);
    }
    match pose {
        Illager::Attacking => {
            let (a2, a) = strike(s.swing);
            if armed {
                p.yrot("right_arm", PI / 20.0);
                p.yrot("left_arm", -PI / 20.0);
                p.xrot("right_arm", -1.884_955_8 + (s.age * 0.09).mcos() * 0.15 + a2 * 2.2 - a * 0.4);
                p.xrot("left_arm", (s.age * 0.19).mcos() * 0.5 + a2 * 1.2 - a * 0.4);
            } else {
                for (arm, side) in [("right_arm", -1.0), ("left_arm", 1.0)] {
                    p.yrot(arm, side * (0.1 - a2 * 0.6));
                    p.xrot(arm, -PI / 1.5 + a2 * 1.2 - a * 0.4);
                }
            }
            bob(p, "right_arm", s.age, 1.0);
            bob(p, "left_arm", s.age, -1.0);
        }
        Illager::Hold => {
            p.yrot("right_arm", -0.3 + hy);
            p.yrot("left_arm", 0.6 + hy);
            p.xrot("right_arm", -PI / 2.0 + hx + 0.1);
            p.xrot("left_arm", -1.5 + hx);
        }
        Illager::Charge(a) => {
            p.yrot("right_arm", -0.8);
            p.xrot("right_arm", -0.970_796_35);
            p.yrot("left_arm", lerp(a, 0.4, 0.85));
            p.xrot("left_arm", lerp(a, -0.970_796_35, -PI / 2.0));
        }
        Illager::Casting => {
            for (arm, side) in [("right_arm", -1.0), ("left_arm", 1.0)] {
                let v = p.get(arm);
                (v[0], v[2]) = (side * 5.0, 0.0);
                (v[3], v[4], v[5]) = ((s.age * 0.6662).mcos() * 0.25, 0.0, -side * PI * 0.75);
            }
        }
        Illager::Crossed => {}
    }
    if pose == Illager::Crossed {
        p.visible("left_arm", false);
        p.visible("right_arm", false);
    } else {
        p.visible("arms", false);
    }
}

/// Poses a mob's model, which `p` holds at rest.
pub fn setup(m: &Mob, s: &State, p: &mut Poses) {
    use Species as S;
    let v = &s.v;
    let clock = |i: usize| -> Clock { (m.clock[i] != i32::MIN).then(|| m.clock[i] as f32) };
    let rides = m.mount.is_some();
    match m.species {
        S::Pig | S::Cow | S::Mooshroom => quadruped(p, s),
        S::Sheep => {
            quadruped(p, s);
            let t = m.graze as f32;
            let down = if t <= 0.0 { 0.0 } else if t < 4.0 { (t - s.partial) / 4.0 } else if t <= 36.0 { 1.0 } else { -(t - 40.0 - s.partial) / 4.0 };
            if t > 0.0 {
                adds(p, "head", 1, down * 9.0 * if s.baby { 0.5 } else { 1.0 });
                p.xrot("head", PI / 5.0 + if t > 4.0 && t <= 36.0 { 0.219_911_49 * ((t - 4.0 - s.partial) / 32.0 * 28.7).msin() } else { 0.0 });
            }
        }
        S::Chicken => {
            let flap = (s.v[0].msin() + 1.0) * s.v[1];
            p.xrot("right_leg", (s.pos * 0.6662).mcos() * 1.4 * s.speed);
            p.xrot("left_leg", (s.pos * 0.6662 + PI).mcos() * 1.4 * s.speed);
            p.zrot("right_wing", flap);
            p.zrot("left_wing", -flap);
            if !s.baby {
                head_look(p, s);
            }
        }
        S::Zombie | S::Husk | S::Frostbite | S::ZombieVillager => humanoid(p, s, Arm::Empty, Some(m.raised), rides),
        S::Drowned => {
            humanoid(p, s, if m.raised && m.holds("trident") { Arm::Throw } else { Arm::Empty }, Some(m.raised), rides);
            drowned_swim(p, s, v[0]);
        }
        S::Skeleton | S::Stray | S::Bogged | S::Parched => {
            humanoid(p, s, if m.raised { Arm::Bow } else { Arm::Empty }, None, rides);
            p.visible("mushrooms", !m.is(flag::SHORN));
        }
        S::Creeper => {
            quadruped(p, s);
            // Its model has left and right the other way round.
            let (a, b) = (p.get("right_hind_leg")[3], p.get("left_hind_leg")[3]);
            p.xrot("left_hind_leg", a);
            p.xrot("right_hind_leg", b);
            p.xrot("left_front_leg", b);
            p.xrot("right_front_leg", a);
        }
        S::Spider | S::CaveSpider => {
            head_look(p, s);
            let (pos, sp) = (s.pos * 0.6662, s.speed);
            for (right, left, o) in [("right_hind_leg", "left_hind_leg", 0.0), ("right_middle_hind_leg", "left_middle_hind_leg", PI), ("right_middle_front_leg", "left_middle_front_leg", PI / 2.0), ("right_front_leg", "left_front_leg", PI * 1.5)] {
                let swing = -((pos * 2.0 + o).mcos() * 0.4) * sp;
                let lift = ((pos + o).msin() * 0.4).abs() * sp;
                adds(p, right, 4, swing);
                adds(p, left, 4, -swing);
                adds(p, right, 5, lift);
                adds(p, left, 5, -lift);
            }
        }
        S::Enderman => {
            humanoid(p, &State { swing: 0.0, ..*s }, Arm::Empty, None, rides);
            for part in ["right_arm", "left_arm", "right_leg", "left_leg"] {
                let x = p.get(part)[3] * 0.5;
                p.xrot(part, x.clamp(-0.4, 0.4));
            }
            if m.carries != 0 {
                for (arm, z) in [("right_arm", 0.05), ("left_arm", -0.05)] {
                    p.xrot(arm, -0.5);
                    p.zrot(arm, z);
                }
            }
            if m.is(flag::ANGRY) {
                adds(p, "head", 1, -5.0);
                adds(p, "hat", 1, 5.0);
            }
        }
        S::Horse | S::Donkey | S::Mule | S::SkeletonHorse | S::ZombieHorse => {
            horse(p, s, matches!(m.species, S::Donkey | S::Mule), m.wet, v);
            ["left_chest", "right_chest"].iter().for_each(|c| p.visible(c, m.is(flag::CHEST)));
            // The reins are there while somebody holds them.
            ["left_saddle_line", "right_saddle_line"].iter().for_each(|c| p.visible(c, m.rider.is_some()));
        }
        S::Llama | S::TraderLlama => llama(p, s, m.is(flag::CHEST)),
        S::Goat => {
            // `Goat.getRammingXHeadRot`.
            let low = m.count[0] as f32 / 20.0 * 30.0;
            goat(p, s, &Goat { left_horn: !m.is(flag::LEFT_LOST), right_horn: !m.is(flag::RIGHT_LOST), ramming_x_head_rot: low.to_radians() });
        }
        S::PolarBear => polar_bear(p, s, v[0] / 6.0),
        S::Panda => panda(p, s, &Panda { unhappy: m.count[2] > 0, sneezing: m.count[0] > 0, sneeze_time: m.count[0], eating: m.is(flag::EATS), scared: m.is(flag::SCARED), sit_amount: v[0], lie_on_back_amount: v[1], roll_amount: v[2] }),
        S::Turtle => turtle(p, s, &Turtle { on_land: !m.wet && m.on_ground, laying_egg: m.is(flag::LAYING), has_egg: m.is(flag::EGG) }),
        S::Fox => fox(p, s, &Fox { crouching: m.is(flag::CROUCH), sleeping: m.is(flag::SLEEP), sitting: m.is(flag::SIT), pouncing: m.is(flag::POUNCE), faceplanted: m.is(flag::PLANTED), head_roll_angle: v[0] * 0.11 * PI, crouch_amount: v[1], leg_motion_pos: s.age * 0.67 * 3.0 }),
        S::Wolf => wolf(p, s, m, v),
        S::Cat | S::Ocelot => feline(p, s, &Feline { crouching: m.is(flag::CROUCH), sprinting: m.speed_wanted() >= 1.33, sitting: m.is(flag::SIT | flag::POSE) && !m.is(flag::REST), lie_down: v[0], lie_down_tail: v[1], relax_one: v[2] }),
        S::Parrot => parrot(p, s, if m.is(flag::DANCE) { ParrotPose::Party } else if m.is(flag::SIT) { ParrotPose::Sitting } else if !m.on_ground { ParrotPose::Flying } else { ParrotPose::Standing }, (v[0].msin() + 1.0) * v[1]),
        S::Bee => bee(p, s, &Bee { has_stinger: !m.is(flag::STUNG), on_ground: m.on_ground && m.velocity.iter().all(|v| v.abs() < 1e-3), angry: m.is(flag::ANGRY), roll_amount: v[2] }),
        S::Bat => bat(p, s, m.is(flag::REST), &clock(0), &clock(1)),
        S::Armadillo => armadillo(p, s, &Armadillo { hiding_in_shell: m.is(flag::SHELL), roll_out: clock(0), roll_up: clock(1), peek: clock(2) }),
        S::Axolotl => axolotl(p, s, &Axolotl { playing_dead: v[0], in_water: v[1], on_ground: v[2], moving: v[3], swim: clock(0), walk: clock(1), idle_on_ground: clock(2), idle_underwater_on_ground: clock(3), idle_underwater: clock(4), play_dead: clock(5) }),
        S::Frog => frog(p, s, &Frog { swimming: m.wet, jump: clock(0), croak: clock(1), tongue: clock(2), swim_idle: clock(3) }),
        S::Rabbit => rabbit(p, s, &clock(0), &clock(1)),
        S::Camel => {
            let baby = s.baby;
            p.yrot("head", s.y_rot.clamp(-30.0, 30.0).to_radians());
            p.xrot("head", s.x_rot.clamp(-25.0, 45.0).to_radians());
            let pick = |a: &'static str, b: &'static str| if baby { b } else { a };
            walk(pick("CamelAnimation.CAMEL_WALK", "CamelBabyAnimation.CAMEL_BABY_WALK"), s, 2.0, 2.5, p);
            for (i, (grown, young)) in [("CamelAnimation.CAMEL_SIT", "CamelBabyAnimation.CAMEL_BABY_SIT"), ("CamelAnimation.CAMEL_SIT_POSE", "CamelBabyAnimation.CAMEL_BABY_SIT_POSE"), ("CamelAnimation.CAMEL_STANDUP", "CamelBabyAnimation.CAMEL_BABY_STANDUP"), ("CamelAnimation.CAMEL_IDLE", "CamelBabyAnimation.CAMEL_BABY_IDLE")].into_iter().enumerate() {
                run(pick(grown, young), &clock(i), s, p);
            }
        }
        S::Villager | S::WanderingTrader => {
            head_look(p, s);
            if m.is(flag::SLEEP) {
                p.xrot("head", 0.0);
                p.yrot("head", 0.0);
            }
            if m.count[2] > 0 {
                p.zrot("head", 0.3 * (0.45 * s.age).msin());
                p.xrot("head", 0.4);
            }
            p.xrot("right_leg", (s.pos * 0.6662).mcos() * 0.7 * s.speed);
            p.xrot("left_leg", (s.pos * 0.6662 + PI).mcos() * 0.7 * s.speed);
        }
        S::Witch => {
            head_look(p, s);
            p.xrot("right_leg", (s.pos * 0.6662).mcos() * 0.7 * s.speed);
            p.xrot("left_leg", (s.pos * 0.6662 + PI).mcos() * 0.7 * s.speed);
            let a = s.age * 0.01 * (m.id % 10) as f32;
            p.xrot("nose", a.msin() * 4.5f32.to_radians());
            p.zrot("nose", a.mcos() * 2.5f32.to_radians());
            if m.is(flag::EATS) {
                let n = p.get("nose");
                (n[0], n[1], n[2], n[3]) = (0.0, 1.0, -1.5, -0.9);
            }
        }
        S::IronGolem => {
            let hit = if m.count[0] > 0 { m.count[0] as f32 - s.partial } else { 0.0 };
            let wave = 1.5 * triangle_wave(s.pos, 13.0);
            if hit > 0.0 {
                p.xrot("right_arm", -2.0 + 1.5 * triangle_wave(hit, 10.0));
                p.xrot("left_arm", -2.0 + 1.5 * triangle_wave(hit, 10.0));
            } else if m.count[1] > 0 {
                p.xrot("right_arm", -0.8 + 0.025 * triangle_wave(m.count[1] as f32, 70.0));
            } else {
                p.xrot("right_arm", (-0.2 + wave) * s.speed);
                p.xrot("left_arm", (-0.2 - wave) * s.speed);
            }
            head_look(p, s);
            p.xrot("right_leg", -wave * s.speed);
            p.xrot("left_leg", wave * s.speed);
        }
        S::Pillager => {
            let pose = if m.is(flag::CHARGE) { Illager::Charge((m.drawing as f32 / 25.0).min(1.0)) } else { Illager::Hold };
            illager(p, s, pose, true, rides);
        }
        S::Vindicator => illager(p, s, if m.foe.is_some() { Illager::Attacking } else { Illager::Crossed }, true, rides),
        S::Evoker => illager(p, s, if m.count[0] > 0 { Illager::Casting } else { Illager::Crossed }, false, rides),
        S::Vex => vex(p, s, m.is(flag::CHARGE)),
        S::Ravager => ravager(p, s, m),
        S::Silverfish => silverfish(p, s),
        S::Squid | S::GlowSquid => {
            for name in ["tentacle0", "tentacle1", "tentacle2", "tentacle3", "tentacle4", "tentacle5", "tentacle6", "tentacle7"] {
                p.xrot(name, v[1]);
            }
        }
        S::Cod => p.yrot("tail_fin", -if m.wet { 0.45 } else { 0.675 } * (0.6 * s.age).msin()),
        S::TropicalFish => p.yrot("tail", -if m.wet { 0.45 } else { 0.675 } * (0.6 * s.age).msin()),
        S::Tadpole => p.yrot("tail", -if m.wet { 0.25 } else { 0.375 } * (0.3 * s.age).msin()),
        S::Salmon => {
            let (a, k) = if m.wet { (1.0, 1.0) } else { (1.3, 1.7) };
            p.yrot("body_back", -a * 0.25 * (k * 0.6 * s.age).msin());
        }
        S::Pufferfish => {
            let fin = 0.2 - 0.4 * (s.age * 0.2).msin();
            let (right, left) = if p.has("right_blue_fin") { ("right_blue_fin", "left_blue_fin") } else { ("right_fin", "left_fin") };
            p.zrot(right, -fin);
            p.zrot(left, fin);
        }
        S::Dolphin => {
            p.xrot("body", s.x_rot.to_radians());
            p.yrot("body", s.y_rot.to_radians());
            if m.velocity[0] * m.velocity[0] + m.velocity[2] * m.velocity[2] > 1e-7 {
                let c = (s.age * 0.3).mcos();
                adds(p, "body", 3, -0.05 - 0.05 * c);
                p.xrot("tail", -0.1 * c);
                p.xrot("tail_fin", -0.2 * c);
            }
        }
        S::Nautilus | S::ZombieNautilus => {
            p.yrot("body", s.y_rot.clamp(-10.0, 10.0).to_radians());
            p.xrot("body", s.x_rot.clamp(-10.0, 10.0).to_radians());
            walk("NautilusAnimation.SWIMMING", &State { pos: s.pos + s.age / 5.0, speed: s.speed + 0.2, ..*s }, 2.0, 3.0, p);
        }
        S::Phantom => {
            let flap = (m.id as f32 * 3.0 + s.age) * 7.448_451f32.to_radians();
            let wing = flap.mcos() * 16f32.to_radians();
            p.zrot("left_wing_base", wing);
            p.zrot("left_wing_tip", wing);
            p.zrot("right_wing_base", -wing);
            p.zrot("right_wing_tip", -wing);
            let tail = -(5.0 + (flap * 2.0).mcos() * 5.0f32).to_radians();
            p.xrot("tail_base", tail);
            p.xrot("tail_tip", tail);
        }
        S::Guardian | S::ElderGuardian => guardian(p, s, m, v),
        S::Slime | S::SulfurCube => {}
        S::Allay => allay(p, s, m, v),
        S::Creaking => {
            head_look(p, s);
            if !m.is(flag::STILL) {
                walk("CreakingAnimation.CREAKING_WALK", s, 1.0, 1.0, p);
            }
            for (i, name) in ["CreakingAnimation.CREAKING_ATTACK", "CreakingAnimation.CREAKING_INVULNERABLE", "CreakingAnimation.CREAKING_DEATH"].into_iter().enumerate() {
                run(name, &clock(i), s, p);
            }
        }
        S::Breeze => {
            for (i, name) in ["BreezeAnimation.IDLE", "BreezeAnimation.SHOOT", "BreezeAnimation.SLIDE", "BreezeAnimation.SLIDE_BACK", "BreezeAnimation.INHALE", "BreezeAnimation.JUMP"].into_iter().enumerate() {
                run(name, &clock(i), s, p);
            }
        }
        S::Warden => warden(p, s, m, v),
    }
}

fn wolf(p: &mut Poses, s: &State, m: &Mob, v: &[f32; 8]) {
    let baby = s.baby;
    p.yrot("tail", if m.is(flag::ANGRY) { 0.0 } else { (s.pos * 0.6662).mcos() * 1.4 * s.speed });
    if m.is(flag::SIT) {
        let age = if baby { 0.5 } else { 1.0 };
        let add = |p: &mut Poses, part: &str, x: f32, y: f32, z: f32| {
            let v = p.get(part);
            (v[0], v[1], v[2]) = (v[0] + x, v[1] + y, v[2] + z);
        };
        add(p, "body", 0.0, 4.0 * age, -2.0 * age);
        p.xrot("body", PI / 4.0);
        add(p, "tail", 0.0, 9.0 * age, -2.0 * age);
        for (leg, side) in [("right_hind_leg", 1.0), ("left_hind_leg", 1.0)] {
            add(p, leg, 0.0, 6.7 * age * side, -5.0 * age);
            p.xrot(leg, PI * 1.5);
        }
        for (leg, side) in [("right_front_leg", 1.0), ("left_front_leg", -1.0)] {
            p.xrot(leg, 5.811_947);
            add(p, leg, side * 0.01 * age, age, 0.0);
        }
        if baby {
            adds(p, "body", 3, -PI / 2.0);
        } else {
            adds(p, "upper_body", 1, 2.0);
            p.xrot("upper_body", PI * 2.0 / 5.0);
            p.yrot("upper_body", 0.0);
        }
    } else {
        legs(p, s, 1.4);
    }
    let shake = |offset: f32| {
        let p = ((v[1] + offset) / 1.8).clamp(0.0, 1.0);
        (p * PI).msin() * (p * PI * 11.0).msin() * 0.15 * PI
    };
    let roll = v[0] * 0.15 * PI;
    p.zrot("body", shake(-0.16));
    for (part, z) in if baby { [("head", roll + shake(0.0)), ("tail", shake(-0.2)), ("", 0.0)] } else { [("real_head", roll + shake(0.0)), ("upper_body", shake(-0.08)), ("real_tail", shake(-0.2))] } {
        p.zrot(part, z);
    }
    head_look(p, s);
    p.xrot("tail", if m.is(flag::ANGRY) { 1.539_380_4 } else if m.is(flag::TAME) { (0.55 - (1.0 - m.health / m.most_health()) * 0.4) * PI } else { PI / 5.0 });
}

fn horse(p: &mut Poses, s: &State, donkey: bool, wet: bool, v: &[f32; 8]) {
    let baby = s.baby;
    let (stand_angle, stand_y, stand_z, stand_x, tail) = match (baby, donkey) {
        (false, _) => (PI / 12.0, 12.0, 4.0, -PI / 3.0, 0.0),
        (true, false) => (PI / 12.0, 4.0, 0.0, -PI / 3.0, -PI / 2.0),
        (true, true) => (PI / 3.0, 1.0, 0.5, 0.0, -PI / 4.0),
    };
    let turn = s.y_rot.clamp(-20.0, 20.0).to_radians();
    let mut head = s.x_rot.to_radians();
    let (speed, pos) = (s.speed, s.pos);
    if speed > 0.2 {
        head += (pos * 0.8).mcos() * 0.15 * speed;
    }
    let (eating, standing, feeding) = (v[0], v[1], v[2]);
    let still = 1.0 - standing;
    let step = (if wet { 0.2 } else { 1.0 } * pos * 0.6662 + PI).mcos();
    let rest = 1.0 - standing.max(eating);
    let head = if baby && donkey { -30f32.to_radians() } else { head };
    p.xrot("head_parts", standing * (PI / 12.0 + head) + eating * (if baby && donkey { PI / 2.0 } else { 2.181_661_6 } + s.age.msin() * 0.05) + rest * (PI / 6.0 + head + feeding * s.age.msin() * 0.05));
    p.yrot("head_parts", standing * turn + rest * turn);
    let h = p.get("head_parts");
    if baby && donkey {
        h[1] = lerp(eating, h[1], -1.2);
        h[2] = lerp(standing, h[2], -3.6);
    } else {
        h[1] += lerp(eating, lerp(standing, 0.0, if baby { -2.0 } else { -8.0 }), if baby { 2.0 } else { 7.0 });
        h[2] = lerp(standing, h[2], -4.0);
    }
    let b = p.get("body");
    b[3] = standing * -PI / 4.0 + still * b[3];
    let f = p.get("left_front_leg");
    f[1] -= stand_y * standing;
    f[2] += stand_z * standing;
    let (y, z) = (f[1], f[2]);
    let f = p.get("right_front_leg");
    (f[1], f[2]) = (y, z);
    let bob = (s.age * 0.6 + PI).mcos();
    let leg = step * 0.8 * speed;
    p.xrot("left_hind_leg", stand_angle * standing - step * 0.5 * speed * still);
    p.xrot("right_hind_leg", stand_angle * standing + step * 0.5 * speed * still);
    p.xrot("left_front_leg", (stand_x + bob) * standing + leg * still);
    p.xrot("right_front_leg", (stand_x - bob) * standing - leg * still);
    let age = if baby { 0.5 } else { 1.0 };
    let t = p.get("tail");
    t[3] = tail + PI / 6.0 + speed * 0.75;
    t[1] += speed * age;
    t[2] += speed * 2.0 * age;
    t[4] = if v[3] > 0.0 { (s.age * 0.7).mcos() } else { 0.0 };
}

fn vex(p: &mut Poses, s: &State, charging: bool) {
    head_look(p, s);
    let bob = (s.age * 5.5f32.to_radians()).mcos() * 0.1;
    p.zrot("right_arm", PI / 5.0 + bob);
    p.zrot("left_arm", -(PI / 5.0 + bob));
    p.xrot("body", if charging { 0.0 } else { PI / 20.0 });
    if charging {
        p.xrot("right_arm", PI * 7.0 / 6.0);
        p.yrot("right_arm", PI / 12.0);
        p.zrot("right_arm", -0.471_238_88 - bob);
    }
    let wing = 1.099_557_4 + (s.age * 45.836_624f32.to_radians()).mcos() * 16.2f32.to_radians();
    for (part, side) in [("left_wing", 1.0), ("right_wing", -1.0)] {
        let v = p.get(part);
        (v[3], v[4], v[5]) = (0.471_238_88, side * wing, -side * 0.471_238_88);
    }
}

fn ravager(p: &mut Poses, s: &State, m: &Mob) {
    let left = |n: i32| if n > 0 { n as f32 - s.partial } else { 0.0 };
    let (attack, stunned) = (left(m.count[0]), left(m.count[1]));
    if attack > 0.0 {
        let scaled = (1.0 + triangle_wave(attack, 10.0)) * 0.5;
        let head = scaled * scaled * scaled * 12.0;
        let n = p.get("neck");
        n[2] = -6.5 + head;
        n[1] = -7.0 - head * n[3].msin();
        p.xrot("mouth", if attack > 5.0 { ((-4.0 + attack) / 4.0).msin() * PI * 0.4 } else { PI / 20.0 * (PI * attack / 10.0).msin() });
    } else {
        let x = if stunned > 0.0 { 0.219_911_49 } else { 0.0 };
        let n = p.get("neck");
        let y = -n[3].msin();
        (n[0], n[1], n[2], n[3]) = (if stunned > 0.0 { (stunned / 40.0 * 10.0).sin() * 3.0 } else { 0.0 }, -7.0 - y, 5.5, x);
        p.xrot("mouth", PI * if stunned > 0.0 { 0.05 } else { 0.01 });
        if stunned <= 0.0 && m.count[2] > 0 {
            let roar = (20.0 - m.count[2] as f32 + s.partial) / 20.0;
            p.xrot("mouth", PI / 2.0 * (roar * PI * 0.25).msin());
        }
    }
    head_look(p, s);
    legs(p, s, 0.4);
}

fn guardian(p: &mut Poses, s: &State, m: &Mob, v: &[f32; 8]) {
    head_look(p, s);
    let withdrawal = (1.0 - v[1]) * 0.55;
    const AT: [[f32; 3]; 12] = [[0.0, -8.0, 8.0], [0.0, -8.0, -8.0], [8.0, -8.0, 0.0], [-8.0, -8.0, 0.0], [-8.0, 0.0, -8.0], [8.0, 0.0, -8.0], [8.0, 0.0, 8.0], [-8.0, 0.0, 8.0], [0.0, 8.0, 8.0], [0.0, 8.0, -8.0], [8.0, 8.0, 0.0], [-8.0, 8.0, 0.0]];
    for (i, (name, at)) in ["spike0", "spike1", "spike2", "spike3", "spike4", "spike5", "spike6", "spike7", "spike8", "spike9", "spike10", "spike11"].into_iter().zip(AT).enumerate() {
        let o = 1.0 + (s.age * 1.5 + i as f32).mcos() * 0.01 - withdrawal;
        let part = p.get(name);
        (part[0], part[1], part[2]) = (at[0] * o, 16.0 + at[1] * o, at[2] * o);
    }
    p.get("eye")[1] = m.eye_up();
    let tail = v[0].msin() * PI;
    p.yrot("tail0", tail * 0.05);
    p.yrot("tail1", tail * 0.1);
    p.yrot("tail2", tail * 0.15);
}

fn allay(p: &mut Poses, s: &State, m: &Mob, v: &[f32; 8]) {
    let flap = ((s.age * 20.0).to_radians() + s.pos).mcos() * PI * 0.15 + s.speed;
    let bob = (s.age * 9.0).to_radians();
    let flying = (s.speed / 0.3).min(1.0);
    let idle = 1.0 - flying;
    let hold = v[0] / 5.0;
    if m.is(flag::DANCE) {
        let dance = (s.age * 8.0).to_radians() + s.speed;
        p.zrot("root", dance.mcos() * 16f32.to_radians());
        p.yrot("head", dance.mcos() * 30f32.to_radians());
        p.zrot("head", dance.mcos() * 14f32.to_radians());
    } else {
        head_look(p, s);
    }
    for (wing, side) in [("right_wing", 1.0), ("left_wing", -1.0)] {
        p.xrot(wing, 0.436_332_32 * idle);
        p.yrot(wing, side * (-PI / 4.0 + flap));
    }
    p.xrot("body", flying * PI / 4.0);
    adds(p, "root", 1, bob.mcos() * 0.25 * idle);
    let arm = 0.436_332_32 - (bob + PI * 1.5).mcos() * PI * 0.075 * idle * (1.0 - hold);
    for (part, side) in [("right_arm", 1.0), ("left_arm", -1.0)] {
        p.xrot(part, hold * lerp(flying, -PI / 3.0, -1.134_464));
        p.zrot(part, side * arm);
        p.yrot(part, side * 0.279_252_68 * hold);
    }
}

fn warden(p: &mut Poses, s: &State, m: &Mob, v: &[f32; 8]) {
    head_look(p, s);
    let much = (3.0 * s.speed).min(0.5);
    let at = s.pos * 0.8662;
    let (cos, sin) = (at.mcos(), at.msin());
    let less = much.min(0.35);
    adds(p, "head", 5, 0.3 * sin * much);
    adds(p, "head", 3, 1.2 * (at + PI / 2.0).mcos() * less);
    p.zrot("body", 0.1 * sin * much);
    p.xrot("body", cos * less);
    p.xrot("left_leg", cos * much);
    p.xrot("right_leg", (at + PI).mcos() * much);
    for (arm, x, swing) in [("left_arm", 13.0, cos), ("right_arm", -13.0, sin)] {
        let a = p.get(arm);
        (a[0], a[1], a[2], a[3], a[4], a[5]) = (x, -13.0, 1.0, -(0.8 * swing * much), 0.0, 0.0);
    }
    let (c, w) = ((s.age * 0.1).mcos(), (s.age * 0.1).msin());
    adds(p, "head", 5, 0.06 * c);
    adds(p, "head", 3, 0.06 * w);
    adds(p, "body", 5, 0.025 * w);
    adds(p, "body", 3, 0.025 * c);
    let tendril = v[0] / 10.0 * (s.age * 2.25).cos() * PI * 0.1;
    p.xrot("left_tendril", tendril);
    p.xrot("right_tendril", -tendril);
    for (i, name) in ["WardenAnimation.WARDEN_ATTACK", "WardenAnimation.WARDEN_SONIC_BOOM", "WardenAnimation.WARDEN_DIG", "WardenAnimation.WARDEN_EMERGE", "WardenAnimation.WARDEN_ROAR", "WardenAnimation.WARDEN_SNIFF"].into_iter().enumerate() {
        run(name, &(m.clock[i] != i32::MIN).then(|| m.clock[i] as f32), s, p);
    }
}

struct Feline {
    crouching: bool,
    sprinting: bool,
    sitting: bool,
    lie_down: f32,
    lie_down_tail: f32,
    relax_one: f32,
}

struct Goat {
    left_horn: bool,
    right_horn: bool,
    ramming_x_head_rot: f32,
}

struct Panda {
    unhappy: bool,
    sneezing: bool,
    sneeze_time: i32,
    eating: bool,
    scared: bool,
    sit_amount: f32,
    lie_on_back_amount: f32,
    roll_amount: f32,
}

struct Turtle {
    on_land: bool,
    laying_egg: bool,
    has_egg: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum ParrotPose {
    Standing,
    Flying,
    Sitting,
    Party,
}

struct Bee {
    has_stinger: bool,
    on_ground: bool,
    angry: bool,
    roll_amount: f32,
}

struct Armadillo {
    hiding_in_shell: bool,
    roll_out: Clock,
    roll_up: Clock,
    peek: Clock,
}

struct Axolotl {
    playing_dead: f32,
    in_water: f32,
    on_ground: f32,
    moving: f32,
    swim: Clock,
    walk: Clock,
    idle_on_ground: Clock,
    idle_underwater_on_ground: Clock,
    idle_underwater: Clock,
    play_dead: Clock,
}

struct Frog {
    swimming: bool,
    jump: Clock,
    croak: Clock,
    tongue: Clock,
    swim_idle: Clock,
}

struct Fox {
    crouching: bool,
    sleeping: bool,
    sitting: bool,
    pouncing: bool,
    faceplanted: bool,
    head_roll_angle: f32,
    crouch_amount: f32,
    leg_motion_pos: f32,
}
fn goat(p: &mut Poses, s: &State, g: &Goat) {
    quadruped(p, s);
    p.visible("left_horn", g.left_horn);
    p.visible("right_horn", g.right_horn);
    if g.ramming_x_head_rot != 0.0 {
        p.xrot("head", g.ramming_x_head_rot);
    }
    if s.baby && g.ramming_x_head_rot == 0.0 {
        p.xrot("head", PI / 8.0);
    }
}
fn polar_bear(p: &mut Poses, s: &State, stand_scale: f32) {
    quadruped(p, s);
    let stand = stand_scale * stand_scale;
    let age_scale = if s.baby { 0.5 } else { 1.0 };
    adds(p, "body", 3, -(stand * PI * 0.35));
    adds(p, "body", 1, stand * age_scale * 2.0);
    adds(p, "right_front_leg", 1, -(stand * age_scale * 20.0));
    adds(p, "right_front_leg", 2, stand * age_scale * 4.0);
    adds(p, "right_front_leg", 3, -(stand * PI * 0.45));
    let (y, z) = {
        let r = p.get("right_front_leg");
        (r[1], r[2])
    };
    let l = p.get("left_front_leg");
    l[1] = y;
    l[2] = z;
    l[3] -= stand * PI * 0.45;
    adds(p, "head", 1, -(stand * 24.0));
    adds(p, "head", 2, stand * 13.0);
    adds(p, "head", 3, stand * PI * 0.15);
}
fn panda(p: &mut Poses, s: &State, st: &Panda) {
    quadruped(p, s);
    let age = s.age;
    if st.unhappy {
        p.yrot("head", 0.35 * (0.6 * age).msin());
        p.zrot("head", 0.35 * (0.6 * age).msin());
        p.xrot("right_front_leg", -0.75 * (0.3 * age).msin());
        p.xrot("left_front_leg", 0.75 * (0.3 * age).msin());
    } else {
        p.zrot("head", 0.0);
    }
    if st.sneezing {
        if st.sneeze_time < 15 {
            p.xrot("head", (-PI / 4.0) * st.sneeze_time as f32 / 14.0);
        } else if st.sneeze_time < 20 {
            let pos = ((st.sneeze_time - 15) / 5) as f32;
            p.xrot("head", (-PI / 4.0) + (PI / 4.0) * pos);
        }
    }
    if st.sit_amount > 0.0 {
        let a = st.sit_amount;
        if s.baby {
            let x = rot_lerp_rad(a, p.get("body")[3], PI / 18.0);
            p.xrot("body", x);
            let v = lerp(a, p.get("body")[2], -1.5);
            p.get("body")[2] = v;
            let v = lerp(a, p.get("head")[2], -11.5);
            p.get("head")[2] = v;
            let v = lerp(a, p.get("head")[1], 17.5);
            p.get("head")[1] = v;
            for (part, z) in [
                ("right_front_leg", -5.0),
                ("left_front_leg", -5.0),
                ("right_hind_leg", 3.0),
                ("left_hind_leg", 3.0),
            ] {
                let v = lerp(a, p.get(part)[2], z);
                p.get(part)[2] = v;
            }
        } else {
            let x = rot_lerp_rad(a, p.get("body")[3], 1.740_796_3);
            p.xrot("body", x);
            let x = rot_lerp_rad(a, p.get("head")[3], PI / 2.0);
            p.xrot("head", x);
        }
        p.zrot("right_front_leg", -0.270_796_42);
        p.zrot("left_front_leg", 0.270_796_42);
        p.zrot("right_hind_leg", 0.570_796_4);
        p.zrot("left_hind_leg", -0.570_796_4);
        if st.eating {
            p.xrot("head", (PI / 2.0) + 0.2 * (age * 0.6).msin());
            p.xrot("right_front_leg", -0.4 - 0.2 * (age * 0.6).msin());
            p.xrot("left_front_leg", -0.4 - 0.2 * (age * 0.6).msin());
        }
        if st.scared {
            p.xrot("head", 2.170_796_4);
            p.xrot("right_front_leg", -0.9);
            p.xrot("left_front_leg", -0.9);
        }
    } else {
        for leg in [
            "right_hind_leg",
            "left_hind_leg",
            "right_front_leg",
            "left_front_leg",
        ] {
            p.zrot(leg, 0.0);
        }
    }
    if st.lie_on_back_amount > 0.0 {
        p.xrot("right_hind_leg", -0.6 * (age * 0.15).msin());
        p.xrot("left_hind_leg", 0.6 * (age * 0.15).msin());
        p.xrot("right_front_leg", 0.3 * (age * 0.25).msin());
        p.xrot("left_front_leg", -0.3 * (age * 0.25).msin());
        let x = rot_lerp_rad(st.lie_on_back_amount, p.get("head")[3], PI / 2.0);
        p.xrot("head", x);
    }
    if st.roll_amount > 0.0 {
        let x = rot_lerp_rad(st.roll_amount, p.get("head")[3], 2.056_194_5);
        p.xrot("head", x);
        p.xrot("right_hind_leg", -0.5 * (age * 0.5).msin());
        p.xrot("left_hind_leg", 0.5 * (age * 0.5).msin());
        p.xrot("right_front_leg", 0.5 * (age * 0.5).msin());
        p.xrot("left_front_leg", -0.5 * (age * 0.5).msin());
    }
}
fn llama(p: &mut Poses, s: &State, has_chest: bool) {
    quadruped(p, s);
    p.visible("right_chest", has_chest);
    p.visible("left_chest", has_chest);
}
fn turtle(p: &mut Poses, s: &State, t: &Turtle) {
    quadruped(p, s);
    let (pos, speed) = (s.pos, s.speed);
    if t.on_land {
        let lay = if t.laying_egg { 4.0 } else { 1.0 };
        let amp = if t.laying_egg { 2.0 } else { 1.0 };
        let swing = pos * 5.0;
        let front = (lay * swing).mcos();
        let hind = swing.mcos();
        p.yrot("right_front_leg", -front * 8.0 * speed * amp);
        p.yrot("left_front_leg", front * 8.0 * speed * amp);
        p.yrot("right_hind_leg", -hind * 3.0 * speed);
        p.yrot("left_hind_leg", hind * 3.0 * speed);
    } else {
        let scale = 0.5 * speed;
        let swing = (pos * 0.6662 * 0.6).mcos() * scale;
        p.xrot("right_hind_leg", swing);
        p.xrot("left_hind_leg", -swing);
        p.zrot("right_front_leg", -swing);
        p.zrot("left_front_leg", swing);
    }
    if !s.baby {
        p.visible("egg_belly", t.has_egg);
        if t.has_egg {
            adds(p, "root", 1, -1.0);
        }
    }
}
fn silverfish(p: &mut Poses, s: &State) {
    let mut ys = [0.0f32; 7];
    let mut xs = [0.0f32; 7];
    for i in 0..7usize {
        let d = (i as i32 - 2).abs();
        let phase = s.age * 0.9 + i as f32 * 0.15 * PI;
        ys[i] = phase.mcos() * PI * 0.05 * (1 + d) as f32;
        xs[i] = phase.msin() * PI * 0.2 * d as f32;
        let name = SEGMENTS[i];
        p.yrot(name, ys[i]);
        p.get(name)[0] = xs[i];
    }
    p.yrot("layer0", ys[2]);
    p.yrot("layer1", ys[4]);
    p.get("layer1")[0] = xs[4];
    p.yrot("layer2", ys[1]);
    p.get("layer2")[0] = xs[1];
}
fn parrot(p: &mut Poses, s: &State, pose: ParrotPose, flap_angle: f32) {
    use ParrotPose as P;
    match pose {
        P::Flying => {
            adds(p, "left_leg", 3, PI * 2.0 / 9.0);
            adds(p, "right_leg", 3, PI * 2.0 / 9.0);
        }
        P::Sitting => {
            adds(p, "head", 1, 1.9);
            adds(p, "tail", 3, PI / 6.0);
            adds(p, "tail", 1, 1.9);
            adds(p, "body", 1, 1.9);
            p.zrot("left_wing", -0.0873);
            adds(p, "left_wing", 1, 1.9);
            p.zrot("right_wing", 0.0873);
            adds(p, "right_wing", 1, 1.9);
            adds(p, "left_leg", 1, 1.9);
            adds(p, "right_leg", 1, 1.9);
            adds(p, "left_leg", 3, PI / 2.0);
            adds(p, "right_leg", 3, PI / 2.0);
        }
        P::Party => {
            p.zrot("left_leg", -PI / 9.0);
            p.zrot("right_leg", PI / 9.0);
        }
        _ => {}
    }
    head_look(p, s);
    let flutter = |p: &mut Poses| {
        let bob = flap_angle * 0.3;
        adds(p, "head", 1, bob);
        adds(p, "tail", 3, (s.pos * 0.6662).mcos() * 0.3 * s.speed);
        adds(p, "tail", 1, bob);
        adds(p, "body", 1, bob);
        p.zrot("left_wing", -0.0873 - flap_angle);
        adds(p, "left_wing", 1, bob);
        p.zrot("right_wing", 0.0873 + flap_angle);
        adds(p, "right_wing", 1, bob);
        adds(p, "left_leg", 1, bob);
        adds(p, "right_leg", 1, bob);
    };
    match pose {
        P::Standing => {
            adds(p, "left_leg", 3, (s.pos * 0.6662).mcos() * 1.4 * s.speed);
            adds(
                p,
                "right_leg",
                3,
                (s.pos * 0.6662 + PI).mcos() * 1.4 * s.speed,
            );
            flutter(p);
        }
        P::Flying => flutter(p),
        P::Sitting => {}
        P::Party => {
            let (x, y) = (s.age.mcos(), s.age.msin());
            adds(p, "head", 0, x);
            adds(p, "head", 1, y);
            p.xrot("head", 0.0);
            p.yrot("head", 0.0);
            p.zrot("head", s.age.msin() * 0.4);
            adds(p, "body", 0, x);
            adds(p, "body", 1, y);
            p.zrot("left_wing", -0.0873 - flap_angle);
            adds(p, "left_wing", 0, x);
            adds(p, "left_wing", 1, y);
            p.zrot("right_wing", 0.0873 + flap_angle);
            adds(p, "right_wing", 0, x);
            adds(p, "right_wing", 1, y);
            adds(p, "tail", 0, x);
            adds(p, "tail", 1, y);
        }
    }
}
fn bee(p: &mut Poses, s: &State, b: &Bee) {
    p.visible("stinger", b.has_stinger);
    let age = s.age;
    if !b.on_ground {
        let speed = age * 120.32113 * (PI / 180.0);
        p.yrot("right_wing", 0.0);
        p.zrot("right_wing", speed.mcos() * PI * 0.15);
        let (x, y, z) = {
            let r = p.get("right_wing");
            (r[3], r[4], r[5])
        };
        p.xrot("left_wing", x);
        p.yrot("left_wing", y);
        p.zrot("left_wing", -z);
        p.xrot("front_legs", PI / 4.0);
        p.xrot("middle_legs", PI / 4.0);
        p.xrot("back_legs", PI / 4.0);
    }
    if !b.angry && !b.on_ground {
        let speed = (age * 0.18).mcos();
        p.xrot("bone", 0.1 + speed * PI * 0.025);
        adds(p, "bone", 1, -((age * 0.18).mcos() * 0.9));
        p.xrot("front_legs", -speed * PI * 0.1 + (PI / 8.0));
        p.xrot("back_legs", -speed * PI * 0.05 + (PI / 4.0));
        if !s.baby {
            p.xrot("left_antenna", speed * PI * 0.03);
            p.xrot("right_antenna", speed * PI * 0.03);
        }
    }
    if b.roll_amount > 0.0 {
        let x = rot_lerp_rad(b.roll_amount, p.get("bone")[3], 3.091_592_8);
        p.xrot("bone", x);
    }
}
fn bat(
    p: &mut Poses,
    s: &State,
    resting: bool,
    fly: &Clock,
    rest: &Clock
) {
    if resting {
        p.yrot("head", s.y_rot * (PI / 180.0));
    }
    run("BatAnimation.BAT_FLYING", fly, s, p);
    run("BatAnimation.BAT_RESTING", rest, s, p);
}
fn armadillo(p: &mut Poses, s: &State, st: &Armadillo) {
    let (walk_anim, roll_out_anim, roll_up_anim, peek_anim) = if s.baby {
        (
            "BabyArmadilloAnimation.ARMADILLO_BABY_WALK",
            "BabyArmadilloAnimation.ARMADILLO_BABY_ROLL_OUT",
            "BabyArmadilloAnimation.ARMADILLO_BABY_ROLL_UP",
            "BabyArmadilloAnimation.ARMADILLO_BABY_PEEK",
        )
    } else {
        (
            "ArmadilloAnimation.ARMADILLO_WALK",
            "ArmadilloAnimation.ARMADILLO_ROLL_OUT",
            "ArmadilloAnimation.ARMADILLO_ROLL_UP",
            "ArmadilloAnimation.ARMADILLO_PEEK",
        )
    };
    if st.hiding_in_shell {
        p.skip_draw("body");
        p.visible("left_hind_leg", false);
        p.visible("right_hind_leg", false);
        p.visible("tail", false);
    } else {
        p.visible("cube", false);
        p.xrot("head", s.x_rot.clamp(-22.5, 25.0) * (PI / 180.0));
        p.yrot("head", s.y_rot.clamp(-32.5, 32.5) * (PI / 180.0));
        walk(walk_anim, s, 16.5, 2.5, p);
    }
    run(roll_out_anim, &st.roll_out, s, p);
    run(roll_up_anim, &st.roll_up, s, p);
    run(peek_anim, &st.peek, s, p);
}
fn axolotl(p: &mut Poses, s: &State, x: &Axolotl) {
    if s.baby {
        if x.walk.is_some() {
            walk("BabyAxolotlAnimation.AXOLOTL_WALK_FLOOR",
                s,
                15.0,
                30.0,
                p,
            );
        }
        run("BabyAxolotlAnimation.BABY_AXOLOTL_SWIM", &x.swim, s, p);
        run("BabyAxolotlAnimation.WALK_FLOOR_UNDERWATER",
            &x.walk,
            s,
            p,
        );
        run("BabyAxolotlAnimation.BABY_AXOLOTL_IDLE_FLOOR",
            &x.idle_on_ground,
            s,
            p,
        );
        run("BabyAxolotlAnimation.IDLE_UNDERWATER",
            &x.idle_underwater,
            s,
            p,
        );
        run("BabyAxolotlAnimation.IDLE_FLOOR_UNDERWATER",
            &x.idle_underwater_on_ground,
            s,
            p,
        );
        run("BabyAxolotlAnimation.BABY_AXOLOTL_PLAY_DEAD",
            &x.play_dead,
            s,
            p,
        );
        return;
    }
    let not_moving = 1.0 - x.moving;
    let mirrored = 1.0 - x.on_ground.min(x.moving);
    adds(p, "body", 4, s.y_rot * (PI / 180.0));
    axolotl_swim(p, s.age, s.x_rot, x.moving.min(x.in_water));
    axolotl_hover(p, s.age, not_moving.min(x.in_water));
    axolotl_crawl(p, s.age, x.moving.min(x.on_ground));
    axolotl_lay(p, s.age, not_moving.min(x.on_ground));
    axolotl_dead(p, x.playing_dead);
    if mirrored > 1.0e-5 {
        let l_hind = [
            p.get("left_hind_leg")[3],
            p.get("left_hind_leg")[4],
            p.get("left_hind_leg")[5],
        ];
        let l_front = [
            p.get("left_front_leg")[3],
            p.get("left_front_leg")[4],
            p.get("left_front_leg")[5],
        ];
        for (part, l) in [("right_hind_leg", l_hind), ("right_front_leg", l_front)] {
            let r = p.get(part);
            r[3] += l[0] * mirrored;
            r[4] += -l[1] * mirrored;
            r[5] += -l[2] * mirrored;
        }
    }
}
fn axolotl_lay(p: &mut Poses, age: f32, factor: f32) {
    if factor <= 1.0e-5 {
        return;
    }
    let sway = age * 0.09;
    let sine = sway.msin();
    let cosine = sway.mcos();
    let movement = sine * sine - 2.0 * sine;
    let movement2 = cosine * cosine - 3.0 * sine;
    adds(p, "head", 3, -0.09 * movement * factor);
    adds(p, "head", 5, -0.2 * factor);
    adds(p, "tail", 4, (-0.1 + 0.1 * movement) * factor);
    let gill = (0.6 + 0.05 * movement2) * factor;
    adds(p, "top_gills", 3, gill);
    adds(p, "left_gills", 4, -gill);
    adds(p, "right_gills", 4, gill);
    adds(p, "left_hind_leg", 3, 1.1 * factor);
    adds(p, "left_hind_leg", 4, 1.0 * factor);
    adds(p, "left_front_leg", 3, 0.8 * factor);
    adds(p, "left_front_leg", 4, 2.3 * factor);
    adds(p, "left_front_leg", 5, -0.5 * factor);
}
fn axolotl_crawl(p: &mut Poses, age: f32, factor: f32) {
    if factor <= 1.0e-5 {
        return;
    }
    let sway = age * 0.11;
    let cosine = sway.mcos();
    let hind_y = (cosine * cosine - 2.0 * cosine) / 5.0;
    let front_y = 0.7 * cosine;
    let head_tail = 0.09 * cosine * factor;
    adds(p, "head", 4, head_tail);
    adds(p, "tail", 4, head_tail);
    let gill = (0.6 - 0.08 * (cosine * cosine + 2.0 * sway.msin())) * factor;
    adds(p, "top_gills", 3, gill);
    adds(p, "left_gills", 4, -gill);
    adds(p, "right_gills", 4, gill);
    let hind_x = 0.942_477_9 * factor;
    let front_x = 1.099_557_4 * factor;
    adds(p, "left_hind_leg", 3, hind_x);
    adds(p, "left_hind_leg", 4, (1.5 - hind_y) * factor);
    adds(p, "left_hind_leg", 5, -0.1 * factor);
    adds(p, "left_front_leg", 3, front_x);
    adds(p, "left_front_leg", 4, ((PI / 2.0) - front_y) * factor);
    adds(p, "right_hind_leg", 3, hind_x);
    adds(p, "right_hind_leg", 4, (-1.0 - hind_y) * factor);
    adds(p, "right_front_leg", 3, front_x);
    adds(p, "right_front_leg", 4, ((-PI / 2.0) - front_y) * factor);
}
fn axolotl_hover(p: &mut Poses, age: f32, factor: f32) {
    if factor <= 1.0e-5 {
        return;
    }
    let sway = age * 0.075;
    let cosine = sway.mcos();
    let sine = sway.msin() * 0.15;
    let body_x = (-0.15 + 0.075 * cosine) * factor;
    adds(p, "body", 3, body_x);
    adds(p, "body", 1, -(sine * factor));
    adds(p, "head", 3, -body_x);
    adds(p, "top_gills", 3, 0.2 * cosine * factor);
    let gill_y = (-0.3 * cosine - 0.19) * factor;
    adds(p, "left_gills", 4, gill_y);
    adds(p, "right_gills", 4, -gill_y);
    adds(
        p,
        "left_hind_leg",
        3,
        ((PI * 3.0 / 4.0) - cosine * 0.11) * factor,
    );
    adds(p, "left_hind_leg", 4, 0.471_238_94 * factor);
    adds(p, "left_hind_leg", 5, 1.727_876_1 * factor);
    adds(
        p,
        "left_front_leg",
        3,
        ((PI / 4.0) - cosine * 0.2) * factor,
    );
    adds(p, "left_front_leg", 4, 2.042_035 * factor);
    adds(p, "tail", 4, 0.5 * cosine * factor);
}
fn axolotl_swim(p: &mut Poses, age: f32, x_rot: f32, factor: f32) {
    if factor <= 1.0e-5 {
        return;
    }
    let sway = age * 0.33;
    let sine = sway.msin();
    let cosine = sway.mcos();
    let body_sway = 0.13 * sine;
    adds(p, "body", 3, (x_rot * (PI / 180.0) + body_sway) * factor);
    adds(p, "head", 3, -(body_sway * 1.8 * factor));
    adds(p, "body", 1, -(0.45 * cosine * factor));
    adds(p, "top_gills", 3, (-0.5 * sine - 0.8) * factor);
    let gill_y = (0.3 * sine + 0.9) * factor;
    adds(p, "left_gills", 4, gill_y);
    adds(p, "right_gills", 4, -gill_y);
    let tail = p.get("tail")[4] + 0.3 * (sway * 0.9).mcos() * factor;
    p.yrot("tail", tail);
    adds(p, "left_hind_leg", 3, 1.884_955_8 * factor);
    adds(p, "left_hind_leg", 4, -0.4 * sine * factor);
    adds(p, "left_hind_leg", 5, (PI / 2.0) * factor);
    adds(p, "left_front_leg", 3, 1.884_955_8 * factor);
    adds(p, "left_front_leg", 4, (-0.2 * cosine - 0.1) * factor);
    adds(p, "left_front_leg", 5, (PI / 2.0) * factor);
}
fn axolotl_dead(p: &mut Poses, factor: f32) {
    if factor <= 1.0e-5 {
        return;
    }
    adds(p, "left_hind_leg", 3, 1.413_716_7 * factor);
    adds(p, "left_hind_leg", 4, 1.099_557_4 * factor);
    adds(p, "left_hind_leg", 5, (PI / 4.0) * factor);
    adds(p, "left_front_leg", 3, (PI / 4.0) * factor);
    adds(p, "left_front_leg", 4, 2.042_035 * factor);
    adds(p, "body", 3, -0.15 * factor);
    adds(p, "body", 5, 0.35 * factor);
}
fn frog(p: &mut Poses, s: &State, f: &Frog) {
    run("FrogAnimation.FROG_JUMP", &f.jump, s, p);
    run("FrogAnimation.FROG_CROAK", &f.croak, s, p);
    run("FrogAnimation.FROG_TONGUE", &f.tongue, s, p);
    if f.swimming {
        walk("FrogAnimation.FROG_SWIM", s, 1.0, 2.5, p);
    } else {
        walk("FrogAnimation.FROG_WALK", s, 1.5, 2.5, p);
    }
    run("FrogAnimation.FROG_IDLE_WATER", &f.swim_idle, s, p);
    p.visible("croaking_body", f.croak.is_some());
}
fn rabbit(
    p: &mut Poses,
    s: &State,
    hop: &Clock,
    tilt: &Clock
) {
    if tilt.is_none() {
        p.yrot("head", s.y_rot * (PI / 180.0));
        p.xrot("head", s.x_rot * (PI / 180.0));
    }
    let (hop_anim, tilt_anim) = if s.baby {
        (
            "BabyRabbitAnimation.HOP",
            "BabyRabbitAnimation.IDLE_HEAD_TILT",
        )
    } else {
        ("RabbitAnimation.HOP", "RabbitAnimation.IDLE_HEAD_TILT")
    };
    run(hop_anim, hop, s, p);
    run(tilt_anim, tilt, s, p);
}
fn fox(p: &mut Poses, s: &State, f: &Fox) {
    let baby = s.baby;
    let age_scale = if baby { 0.5 } else { 1.0 };
    p.zrot("head", f.head_roll_angle);
    if baby {
        walk("FoxBabyAnimation.FOX_BABY_WALK", s, 1.0, 2.5, p);
    } else {
        let (pos, speed) = (s.pos, s.speed);
        p.xrot("right_hind_leg", (pos * 0.6662).mcos() * 1.4 * speed);
        p.xrot("left_hind_leg", (pos * 0.6662 + PI).mcos() * 1.4 * speed);
        p.xrot("right_front_leg", (pos * 0.6662 + PI).mcos() * 1.4 * speed);
        p.xrot("left_front_leg", (pos * 0.6662).mcos() * 1.4 * speed);
    }
    if f.crouching {
        adds(p, "body", 3, 0.104_719_76);
        adds(p, "head", 1, f.crouch_amount * age_scale);
        let wiggle = s.age.mcos() * 0.05;
        p.yrot("body", wiggle);
        p.zrot("right_hind_leg", wiggle);
        p.zrot("left_hind_leg", wiggle);
        p.zrot("right_front_leg", wiggle / 2.0);
        p.zrot("left_front_leg", wiggle / 2.0);
        if baby {
            adds(p, "body", 1, f.crouch_amount / 6.0);
        } else {
            adds(p, "body", 1, f.crouch_amount);
        }
    } else if f.sleeping {
        for leg in [
            "right_hind_leg",
            "left_hind_leg",
            "right_front_leg",
            "left_front_leg",
        ] {
            p.visible(leg, false);
        }
        if baby {
            p.zrot("body", -PI / 2.0);
            p.xrot("body", -PI / 18.0);
            adds(p, "body", 1, 1.5);
            adds(p, "body", 2, -1.5);
            adds(p, "body", 0, -1.5);
            p.xrot("tail", -PI * 5.0 / 6.0);
            p.xrot("tail", -2.181_661_6);
            adds(p, "tail", 0, -0.7);
            adds(p, "tail", 2, 0.6);
            adds(p, "tail", 1, 0.9);
            adds(p, "head", 0, -2.0);
            adds(p, "head", 1, 2.8);
            adds(p, "head", 2, -4.0);
            p.yrot("head", -PI * 2.0 / 3.0);
            p.zrot("head", 0.0);
        } else {
            p.zrot("body", -PI / 2.0);
            adds(p, "body", 1, 5.0);
            p.xrot("tail", -PI * 5.0 / 6.0);
            adds(p, "head", 0, 2.0);
            adds(p, "head", 1, 2.99);
            p.yrot("head", -PI * 2.0 / 3.0);
            p.zrot("head", 0.0);
        }
    } else if f.sitting {
        p.xrot("head", 0.0);
        p.yrot("head", 0.0);
        if baby {
            p.xrot("body", -0.959_931);
            adds(p, "body", 2, -(4.5 * age_scale));
            adds(p, "body", 1, 3.0 * age_scale);
            adds(p, "tail", 1, -0.6);
            adds(p, "tail", 2, -(2.0 * age_scale));
            p.xrot("tail", 0.959_931_14);
            adds(p, "head", 1, -0.75);
            adds(p, "head", 2, 0.0);
            p.xrot("right_front_leg", -PI / 12.0);
            p.xrot("left_front_leg", -PI / 12.0);
            adds(p, "right_front_leg", 2, -1.5);
            adds(p, "left_front_leg", 2, -1.5);
            adds(p, "right_front_leg", 0, 0.01);
            adds(p, "left_front_leg", 0, -0.01);
            adds(p, "right_hind_leg", 2, -3.75);
            adds(p, "left_hind_leg", 2, -3.75);
            adds(p, "right_hind_leg", 0, 0.01);
            adds(p, "left_hind_leg", 0, -0.01);
        } else {
            p.xrot("body", PI / 6.0);
            adds(p, "body", 1, -7.0);
            adds(p, "body", 2, 3.0);
            p.xrot("tail", PI / 4.0);
            adds(p, "head", 1, -6.5);
            adds(p, "head", 2, 2.75);
            p.xrot("right_front_leg", -PI / 12.0);
            p.xrot("left_front_leg", -PI / 12.0);
            p.xrot("right_hind_leg", -PI * 5.0 / 12.0);
            adds(p, "right_hind_leg", 1, 4.0);
            adds(p, "right_hind_leg", 2, -0.25);
            p.xrot("left_hind_leg", -PI * 5.0 / 12.0);
            adds(p, "left_hind_leg", 1, 4.0);
            adds(p, "left_hind_leg", 2, -0.25);
            adds(p, "tail", 2, -1.0);
        }
    }
    if f.pouncing && !baby {
        let crouch = f.crouch_amount / 2.0;
        adds(p, "body", 1, -crouch);
        adds(p, "head", 1, -crouch);
    }
    if !f.sleeping && !f.faceplanted && !f.crouching {
        p.xrot("head", s.x_rot * (PI / 180.0));
        p.yrot("head", s.y_rot * (PI / 180.0));
    }
    if f.sleeping {
        p.xrot("head", 0.0);
        p.yrot("head", -PI * 2.0 / 3.0);
        p.zrot("head", (s.age * 0.027).mcos() / 22.0);
    }
    if f.faceplanted {
        let m = f.leg_motion_pos;
        p.xrot("right_hind_leg", (m * 0.4662).mcos() * 0.1);
        p.xrot("left_hind_leg", (m * 0.4662 + PI).mcos() * 0.1);
        p.xrot("right_front_leg", (m * 0.4662 + PI).mcos() * 0.1);
        p.xrot("left_front_leg", (m * 0.4662).mcos() * 0.1);
    }
}
const SEGMENTS: [&str; 7] = [
    "segment0", "segment1", "segment2", "segment3", "segment4", "segment5", "segment6",
];
fn feline(p: &mut Poses, s: &State, st: &Feline) {
    let baby = s.baby;
    let age = if baby { 0.5 } else { 1.0 };
    let (crouching, sprinting, sitting) = (st.crouching, st.sprinting, st.sitting);
    let add = |p: &mut Poses, part: &str, x: f32, y: f32, z: f32| {
        let v = p.get(part);
        v[0] += x;
        v[1] += y;
        v[2] += z;
    };
    if crouching {
        add(p, "body", 0.0, age, 0.0);
        add(p, "head", 0.0, 2.0 * age, 0.0);
        add(p, "tail1", 0.0, age, 0.0);
        add(p, "tail2", 0.0, -4.0 * age, 2.0 * age);
        p.xrot("tail1", PI / 2.0);
        p.xrot("tail2", PI / 2.0);
    } else if sprinting {
        let y1 = p.get("tail1")[1];
        p.get("tail2")[1] = y1;
        add(p, "tail2", 0.0, 0.0, 2.0 * age);
        p.xrot("tail1", PI / 2.0);
        p.xrot("tail2", PI / 2.0);
    }
    p.xrot("head", s.x_rot.to_radians());
    p.yrot("head", s.y_rot.to_radians());
    let (pos, sp) = (s.pos, s.speed);
    if !sitting {
        if !baby {
            p.xrot("body", PI / 2.0);
        }
        p.xrot("left_hind_leg", (pos * 0.6662).mcos() * sp);
        if sprinting {
            p.xrot("right_hind_leg", (pos * 0.6662 + 0.3).mcos() * sp);
            p.xrot("left_front_leg", (pos * 0.6662 + PI + 0.3).mcos() * sp);
            p.xrot("right_front_leg", (pos * 0.6662 + PI).mcos() * sp);
            p.xrot("tail2", 1.727_876_1 + PI / 10.0 * pos.mcos() * sp);
        } else {
            p.xrot("right_hind_leg", (pos * 0.6662 + PI).mcos() * sp);
            p.xrot("left_front_leg", (pos * 0.6662 + PI).mcos() * sp);
            p.xrot("right_front_leg", (pos * 0.6662).mcos() * sp);
            let swing = if crouching { 0.471_238_94 } else { PI / 4.0 };
            p.xrot("tail2", 1.727_876_1 + swing * pos.mcos() * sp);
        }
    } else if baby {
        let x = p.get("body")[3] - 0.436_332_32;
        p.xrot("body", x);
        add(p, "body", 0.0, 1.25, 0.0);
        add(p, "head", 0.0, 0.0, 0.75);
        let t = p.get("tail1")[3] + 0.545_415_4;
        p.xrot("tail1", t);
        add(p, "tail1", 0.0, 4.0, -0.9);
        add(p, "left_hind_leg", 0.0, 0.0, -0.9);
        add(p, "right_hind_leg", 0.0, 0.0, -0.9);
    } else {
        p.xrot("body", PI / 4.0);
        add(p, "body", 0.0, -4.0 * age, 5.0 * age);
        add(p, "head", 0.0, -3.3 * age, age);
        add(p, "tail1", 0.0, 8.0 * age, -2.0 * age);
        add(p, "tail2", 0.0, 2.0 * age, -0.8 * age);
        p.xrot("tail1", 1.727_876_1);
        p.xrot("tail2", 2.670_354);
        p.xrot("left_front_leg", -PI / 20.0);
        add(p, "left_front_leg", 0.0, 2.0 * age, -2.0 * age);
        p.xrot("right_front_leg", -PI / 20.0);
        add(p, "right_front_leg", 0.0, 2.0 * age, -2.0 * age);
        p.xrot("left_hind_leg", -PI / 2.0);
        add(p, "left_hind_leg", 0.0, 3.0 * age, -4.0 * age);
        p.xrot("right_hind_leg", -PI / 2.0);
        add(p, "right_hind_leg", 0.0, 3.0 * age, -4.0 * age);
    }
    let lie = st.lie_down;
    let lie_tail = st.lie_down_tail;
    if lie > 0.0 && baby {
        add(p, "body", 1.0, 0.0, 0.0);
        let hx = p.get("head")[3];
        p.xrot("head", rot_lerp(lie, hx, PI / 18.0));
        let hz = p.get("head")[5];
        p.zrot("head", rot_lerp(lie, hz, -PI * 5.0 / 12.0));
        add(p, "head", 1.5, 0.75, -0.5);
        p.xrot("right_front_leg", -PI / 4.0);
        add(p, "right_front_leg", 3.5, -0.5, 0.0);
        p.xrot("left_front_leg", -PI / 2.0);
        add(p, "left_front_leg", 1.5, -1.0, -2.0);
        p.xrot("right_hind_leg", PI * 2.0 / 9.0);
        p.yrot("right_hind_leg", PI / 9.0);
        p.zrot("right_hind_leg", -PI / 9.0);
        add(p, "right_hind_leg", 2.5, -0.25, 0.5);
        add(p, "left_hind_leg", 1.5, 0.0, -1.0);
        let t = p.get("tail1");
        let (tx, ty, tz) = (t[3], t[4], t[5]);
        p.xrot("tail1", tx + rot_lerp(lie_tail, tx, -PI / 6.0));
        p.yrot("tail1", ty + rot_lerp(lie_tail, ty, 0.0));
        p.zrot("tail1", tz + rot_lerp(lie_tail, tz, -PI / 18.0));
        add(p, "tail1", 1.0, 0.5, -0.25);
    } else if lie > 0.0 {
        let (hz, hy) = (p.get("head")[5], p.get("head")[4]);
        p.zrot("head", rot_lerp(lie, hz, -1.270_796_3));
        p.yrot("head", rot_lerp(lie, hy, 1.270_796_3));
        p.xrot("left_front_leg", -1.270_796_3);
        p.xrot("right_front_leg", -0.470_796_35);
        p.zrot("right_front_leg", -0.2);
        add(p, "right_front_leg", age, 0.0, 0.0);
        p.xrot("left_hind_leg", -0.4);
        p.xrot("right_hind_leg", 0.5);
        p.zrot("right_hind_leg", -0.5);
        add(p, "right_hind_leg", 0.8 * age, 2.0 * age, 0.0);
        let (t1, t2) = (p.get("tail1")[3], p.get("tail2")[3]);
        p.xrot("tail1", rot_lerp(lie_tail, t1, 0.8));
        p.xrot("tail2", rot_lerp(lie_tail, t2, -0.4));
    }
    let relax = st.relax_one;
    if relax > 0.0 {
        let hx = p.get("head")[3];
        p.xrot("head", rot_lerp(relax, hx, -0.581_776_44));
    }
}