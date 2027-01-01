//! The player as others see him, and as he sees himself in the bag and from behind: how the body follows the head and the
//! feet (`LivingEntity.tick`, `ElytraAnimationState`), how it is posed (`HumanoidModel.setupAnim`, `SpearAnimations`) and how
//! it stands (`AvatarRenderer.setupRotations`).
use crate::anim::Poses;
use crate::math::Vec3;
use crate::models::Frame;
use crate::player::{Player, Pose};
use crate::spear::{self, Spear};
use std::f32::consts::PI;

/// What of the body changes from tick to tick, each now and a tick before; turns in degrees.
#[derive(Clone, Copy, Debug)]
pub struct Figure {
    yaw: [f32; 2],
    walked: f32,
    speed: [f32; 2],
    swims: [f32; 2],
    wings: [Vec3; 2],
    glided: i32,
    dead: i32,
    age: i32,
}
const FOLDED: Vec3 = [PI / 12.0, 0.0, -PI / 12.0];
impl Default for Figure {
    fn default() -> Self {
        Self { yaw: [0.0; 2], walked: 0.0, speed: [0.0; 2], swims: [0.0; 2], wings: [FOLDED; 2], glided: 0, dead: 0, age: 0 }
    }
}
fn wrap(d: f32) -> f32 {
    (d + 180.0).rem_euclid(360.0) - 180.0
}
fn mix(a: f32, [now, was]: [f32; 2]) -> f32 {
    was + (now - was) * a
}
impl Figure {
    /// `rides` with the way his seat looks, if he looks that way with it; `strikes` when an arm swings.
    pub fn tick(&mut self, p: &Player, rides: Option<Option<f32>>, strikes: bool, dead: bool) {
        self.age += 1;
        self.dead = if dead { self.dead + 1 } else { 0 };
        let look = p.yaw.to_degrees();
        let d = [0, 2].map(|i| (p.pos[i] - p.last[i]) as f32);
        let far = d[0] * d[0] + d[1] * d[1];
        // The body turns the way one goes, or the other way if that is behind.
        let mut to = self.yaw[0];
        if far > 0.0025 {
            let way = d[1].atan2(d[0]).to_degrees() - 90.0;
            let off = (wrap(look) - way).abs();
            to = if off > 95.0 && off < 265.0 { way - 180.0 } else { way };
        }
        if strikes {
            to = look;
        }
        let was = self.yaw[0];
        let mut now = was + wrap(to - was) * 0.3;
        let turned = wrap(look - now);
        if turned.abs() > 50.0 {
            now += turned - turned.signum() * 50.0;
        }
        let now = rides.flatten().unwrap_or(now);
        // The short way round, for whoever looks between two ticks.
        self.yaw = [now, now - wrap(now - was)];
        if rides.is_some() || dead {
            self.speed = [0.0; 2];
        } else {
            self.speed = [self.speed[0] + ((far.sqrt() * 4.0).min(1.0) - self.speed[0]) * 0.4, self.speed[0]];
        }
        self.walked += self.speed[0];
        self.swims = [(self.swims[0] + if p.pose == Pose::Swimming && !p.gliding { 0.09 } else { -0.09 }).clamp(0.0, 1.0), self.swims[0]];
        self.glided = if p.gliding { self.glided + 1 } else { 0 };
        let v = p.velocity;
        let goal = if p.gliding {
            let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            let k = if v[1] < 0.0 { 1.0 - (-v[1] / l).powf(1.5) } else { 1.0 };
            [PI / 12.0 + (PI / 9.0 - PI / 12.0) * k, 0.0, -PI / 12.0 + (PI / 12.0 - PI / 2.0) * k]
        } else if p.pose == Pose::Crouching {
            [PI * 2.0 / 9.0, 0.087_266_46, -PI / 4.0]
        } else {
            FOLDED
        };
        let w = self.wings[0];
        self.wings = [std::array::from_fn(|i| w[i] + (goal[i] - w[i]) * 0.3), w];
    }
    pub fn yaw(&self, part: f32) -> f32 {
        mix(part, self.yaw)
    }
    /// Looks this way at once, as one does who comes from elsewhere.
    pub fn face(&mut self, yaw: f32) {
        self.yaw = [yaw.to_degrees(); 2];
    }
    /// How he is `part` of the way to the next tick; what he does with his hands is still to be told.
    pub fn shown(&self, p: &Player, part: f32) -> Human {
        let yaw = self.yaw(part);
        let v = p.velocity;
        let mut speed_value = 1.0;
        if p.gliding {
            speed_value = ((v[0] * v[0] + v[1] * v[1] + v[2] * v[2]) / 0.2).powi(3).max(1.0);
        }
        // `AvatarRenderer.extractFlightData`: leaning into a turn.
        let (look, across) = ([-p.yaw.sin(), p.yaw.cos()], v[0].hypot(v[2]));
        let lean = if across > 0.003 && p.pitch.cos() > 0.003 {
            let dot = (v[0] * look[0] + v[2] * look[1]) / across;
            (v[0] * look[1] - v[2] * look[0]).signum() * dot.abs().min(1.0).acos()
        } else {
            0.0
        };
        Human {
            yaw,
            pos: self.walked - self.speed[0] * (1.0 - part),
            speed: mix(part, self.speed).min(1.0),
            speed_value,
            age: self.age as f32 + part,
            y_rot: wrap(p.yaw.to_degrees() - yaw),
            x_rot: p.pitch.to_degrees(),
            crouches: p.pose == Pose::Crouching,
            swim: mix(part, self.swims),
            swims: p.pose == Pose::Swimming,
            wet: p.wet,
            glides: p.gliding.then(|| ((self.glided as f32 + part).powi(2) / 100.0).min(1.0)),
            lean,
            wings: std::array::from_fn(|i| mix(part, [self.wings[0][i], self.wings[1][i]])),
            dead: if self.dead > 0 { self.dead as f32 + part } else { 0.0 },
            ..Human::default()
        }
    }
}

/// How an arm is held: `HumanoidModel.ArmPose`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Arm {
    #[default]
    Empty,
    Item,
    Block,
    Bow,
    Throw,
    Wind,
    Loaded,
    Spyglass,
    Horn,
    Brush,
    Spear,
}
impl Arm {
    fn two_handed(self) -> bool {
        matches!(self, Arm::Bow | Arm::Wind | Arm::Loaded)
    }
}
/// All that a drawing of the player hangs on (`AvatarRenderState`). Turns are in degrees, but for the wings; of what there is
/// two of the right one comes first.
#[derive(Clone, Copy, Default)]
pub struct Human {
    pub yaw: f32,
    pub pos: f32,
    pub speed: f32,
    pub speed_value: f32,
    pub age: f32,
    pub y_rot: f32,
    pub x_rot: f32,
    pub swing: f32,
    pub swings_left: bool,
    pub jabs: bool,
    pub arms: [Arm; 2],
    /// The hand that uses what it holds, for how long already, and how long a crossbow takes.
    pub uses: Option<usize>,
    pub ticks: f32,
    pub winds: f32,
    pub spear: Option<&'static Spear>,
    /// Since when the spear has met nobody.
    pub met: f32,
    pub crouches: bool,
    pub swim: f32,
    pub swims: bool,
    pub wet: bool,
    pub glides: Option<f32>,
    pub lean: f32,
    pub rides: bool,
    pub spins: bool,
    pub shakes: bool,
    pub wings: Vec3,
    pub dead: f32,
}

const ARMS: [&str; 2] = ["right_arm", "left_arm"];
fn turn_to(a: f32, from: f32, to: f32) -> f32 {
    from + a * ((to - from + PI).rem_euclid(PI * 2.0) - PI)
}
fn lerp(a: f32, p: f32, q: f32) -> f32 {
    p + a * (q - p)
}
/// Poses the player's model, or the armour on it, which `p` holds at rest.
pub fn pose(p: &mut Poses, h: &Human) {
    let hx = if h.glides.is_some() { -PI / 4.0 } else { h.x_rot.to_radians() };
    let hy = h.y_rot.to_radians();
    (p.get("head")[3], p.get("head")[4]) = (hx, hy);
    let (step, sp) = (h.pos * 0.6662, h.speed / h.speed_value.max(1.0));
    // All of the arms' and legs' turns first: armour has not every part, but hangs on them all the same.
    let mut arm = [[(step + PI).cos() * sp, 0.0, 0.0f32], [step.cos() * sp, 0.0, 0.0]];
    let mut leg = [[step.cos() * 1.4 * sp, 0.005, 0.005f32], [(step + PI).cos() * 1.4 * sp, -0.005, -0.005]];
    if h.rides {
        arm.iter_mut().for_each(|a| a[0] -= PI / 5.0);
        leg = [1.0, -1.0].map(|s| [-1.413_716_7, s * PI / 10.0, s * 0.078_539_82]);
    }
    let first = h.uses.unwrap_or(if h.arms[1].two_handed() { 0 } else { 1 });
    hold(&mut arm, h, first, [hx, hy]);
    if !h.arms[first].two_handed() && h.arms[first] != Arm::Throw {
        hold(&mut arm, h, 1 - first, [hx, hy]);
    }
    let mut body = 0.0;
    let mut at = [[-5.0, 2.0, 0.0f32], [5.0, 2.0, 0.0]];
    if h.swing > 0.0 {
        let (s, k) = (h.swing, h.swings_left as usize);
        body = (s.sqrt() * PI * 2.0).sin() * 0.2 * if h.swings_left { -1.0 } else { 1.0 };
        at = [[-body.cos() * 5.0, 2.0, body.sin() * 5.0], [body.cos() * 5.0, 2.0, -body.sin() * 5.0]];
        if h.jabs {
            arm[k][0] += spear::thrust(s).to_radians();
        } else {
            arm[0][1] += body;
            arm[1][1] += body;
            arm[1][0] += body;
            let a = ((1.0 - (1.0 - s).powi(4)) * PI).sin();
            let b = (s * PI).sin() * -(hx - 0.7) * 0.75;
            arm[k][0] -= a * 1.2 + b;
            arm[k][1] += body * 2.0;
            arm[k][2] += (s * PI).sin() * -0.4;
        }
    }
    let trunk = p.get("body");
    trunk[4] = body;
    if h.crouches {
        trunk[3] = 0.5;
        trunk[1] += 3.2;
        p.get("head")[1] += 4.2;
        for i in 0..2 {
            arm[i][0] += 0.4;
            at[i][1] += 3.2;
            p.get(["right_leg", "left_leg"][i])[2] += 4.0;
        }
    }
    for (i, s) in [1.0, -1.0].into_iter().enumerate().filter(|i| h.arms[i.0] != Arm::Spyglass) {
        arm[i][2] += s * ((h.age * 0.09).cos() * 0.05 + 0.05);
        arm[i][0] += s * ((h.age * 0.067).sin() * 0.05);
    }
    if h.swim > 0.0 {
        swim(p, h, hx, &mut arm, &mut leg);
    }
    for i in 0..2 {
        let a = p.get(ARMS[i]);
        a[..3].copy_from_slice(&at[i]);
        a[3..6].copy_from_slice(&arm[i]);
        p.get(["right_leg", "left_leg"][i])[3..6].copy_from_slice(&leg[i]);
    }
}
fn hold(arm: &mut [Vec3; 2], h: &Human, i: usize, [hx, hy]: [f32; 2]) {
    let s = [1.0, -1.0][i];
    let other = 1 - i;
    let mut lift = |x: f32| (arm[i][0], arm[i][1]) = (arm[i][0] * 0.5 - x, 0.0);
    match h.arms[i] {
        Arm::Empty => arm[i][1] = 0.0,
        Arm::Item => lift(PI / 10.0),
        Arm::Throw => lift(PI),
        Arm::Brush => lift(PI / 5.0),
        Arm::Block => {
            arm[i][0] = arm[i][0] * 0.5 - 0.942_477_9 + hx.clamp(-PI * 4.0 / 9.0, 0.436_332_32);
            arm[i][1] = -s * PI / 6.0 + hy.clamp(-PI / 6.0, PI / 6.0);
        }
        Arm::Bow => {
            arm[0][1] = -0.1 + hy - if i == 1 { 0.4 } else { 0.0 };
            arm[1][1] = 0.1 + hy + if i == 0 { 0.4 } else { 0.0 };
            arm.iter_mut().for_each(|a| a[0] = -PI / 2.0 + hx);
        }
        Arm::Wind => {
            let k = (h.ticks / h.winds.max(1.0)).clamp(0.0, 1.0);
            (arm[i][0], arm[i][1]) = (-0.970_796_35, -0.8 * s);
            (arm[other][0], arm[other][1]) = (lerp(k, -0.970_796_35, -PI / 2.0), lerp(k, 0.4, 0.85) * s);
        }
        Arm::Loaded => {
            (arm[i][0], arm[i][1]) = (-PI / 2.0 + hx + 0.1, -0.3 * s + hy);
            (arm[other][0], arm[other][1]) = (-1.5 + hx, 0.6 * s + hy);
        }
        Arm::Spyglass => {
            arm[i][0] = (hx - 1.919_862_2 - if h.crouches { PI / 12.0 } else { 0.0 }).clamp(-2.4, 3.3);
            arm[i][1] = hy - s * PI / 12.0;
        }
        Arm::Horn => (arm[i][0], arm[i][1]) = (hx.clamp(-1.2, 1.2) - 1.483_529_8, hy - s * PI / 6.0),
        Arm::Spear => {
            let flat = h.glides.is_some() || h.swim > 0.0;
            let x = -PI / 2.0 + hx + 0.8 - if flat { 0.959_931_1 } else { 0.0 };
            (arm[i][0], arm[i][1]) = (x.clamp(-PI * 2.0 / 3.0, PI / 6.0), (-0.1 * s + hy).clamp(-PI / 3.0, PI / 3.0));
            if let Some(k) = h.spear.filter(|_| h.ticks > 0.0 && h.uses == Some(i)) {
                let by = spear::brace(k, h.ticks);
                arm[i][0] += by[0].to_radians();
                arm[i][1] -= s * by[1].to_radians();
                arm[i][2] -= s * by[2].to_radians();
            }
        }
    }
}
/// `HumanoidModel.setupSwimAnimation`: a stroke takes 26 steps.
fn swim(p: &mut Poses, h: &Human, hx: f32, arm: &mut [Vec3; 2], leg: &mut [Vec3; 2]) {
    let much = h.swim;
    if h.glides.is_none() {
        p.get("head")[3] = turn_to(much, hx, -PI / 4.0);
    }
    let t = h.pos.rem_euclid(26.0);
    let swinging = (h.swing > 0.0).then_some(h.swings_left as usize);
    if h.uses.is_none() {
        let pull = |x: f32| -65.0 * x + x * x;
        let to = if t < 14.0 {
            [0.0, PI, 1.870_796_4 * pull(t) / pull(14.0)]
        } else if t < 22.0 {
            let k = (t - 14.0) / 8.0;
            [PI / 2.0 * k, PI, 1.870_796_4 * (1.0 - k)]
        } else {
            [PI / 2.0 * (1.0 - (t - 22.0) / 4.0), PI, 0.0]
        };
        for (i, a) in arm.iter_mut().enumerate() {
            let much = if h.arms[i] == Arm::Spear || swinging == Some(i) { 0.0 } else { much };
            let goal = [to[0], to[1], PI + [-to[2], to[2]][i]];
            for k in 0..3 {
                a[k] = if i == 0 { lerp(much, a[k], goal[k]) } else { turn_to(much, a[k], goal[k]) };
            }
        }
    }
    leg[1][0] = lerp(much, leg[1][0], 0.3 * (h.pos / 3.0 + PI).cos());
    leg[0][0] = lerp(much, leg[0][0], 0.3 * (h.pos / 3.0).cos());
}
/// `ElytraModel.setupAnim`.
pub fn wings(p: &mut Poses, h: &Human) {
    for (part, k) in [("left_wing", 1.0f32), ("right_wing", -1.0)] {
        let w = p.get(part);
        w[1] = if h.crouches { 3.0 } else { 0.0 };
        (w[3], w[4], w[5]) = (h.wings[0], h.wings[1] * k, h.wings[2] * k);
    }
}
/// The model's own space, sixteenths with y down, for a player whose feet are here.
pub fn stance(h: &Human, at: Vec3) -> Frame {
    let mut f = Frame(Frame::EYE.0, [at[0], at[1] - if h.crouches && h.glides.is_none() { 0.125 } else { 0.0 }, at[2]]);
    let shake = if h.shakes { (h.age.floor() * 3.25).cos() * PI * 0.4 } else { 0.0 };
    f = f.turned(1, 180.0 - h.yaw - shake);
    if h.dead > 0.0 {
        f = f.turned(2, ((h.dead - 1.0).max(0.0) / 20.0 * 1.6).sqrt().min(1.0) * 90.0);
    } else if h.spins {
        f = f.turned(0, -90.0 - h.x_rot).turned(1, h.age * -75.0);
    }
    if let Some(k) = h.glides {
        if !h.spins {
            f = f.turned(0, k * (-90.0 - h.x_rot));
        }
        f = f.turned(1, h.lean.to_degrees());
    } else if h.swim > 0.0 && h.dead == 0.0 {
        f = f.turned(0, h.swim * if h.wet { -90.0 - h.x_rot } else { -90.0 });
        if h.swims {
            f = f.shift([0.0, -1.0, 0.3]);
        }
    }
    f.sized([-0.9375, -0.9375, 0.9375]).shift([0.0, -1.501, 0.0]).sized([1.0 / 16.0; 3])
}

#[cfg(test)]
mod tests {
    use super::*;
    fn walker(yaw: f32) -> Player {
        Player::new([0.0; 3], yaw)
    }
    #[test]
    fn the_body_follows_the_way_one_goes_and_never_lags_far_behind_the_head() {
        let mut p = walker(0.0);
        let mut f = Figure::default();
        // Sideways to the left (+x), still looking south.
        for _ in 0..60 {
            p.last = p.pos;
            p.pos[0] += 0.2;
            f.tick(&p, None, false, false);
        }
        assert!((f.yaw(1.0) + 50.0).abs() < 1.0, "{}", f.yaw(1.0));
        assert!((f.shown(&p, 1.0).y_rot - 50.0).abs() < 1.0);
        // Standing still the head may turn by fifty degrees before the body comes along.
        p.last = p.pos;
        let before = f.yaw(1.0);
        p.yaw = (before + 40.0).to_radians();
        (0..20).for_each(|_| f.tick(&p, None, false, false));
        assert!((f.yaw(1.0) - before).abs() < 1e-3);
        p.yaw = (before + 120.0).to_radians();
        (0..20).for_each(|_| f.tick(&p, None, false, false));
        assert!((f.yaw(1.0) - before - 70.0).abs() < 1e-2);
        // Backwards the body looks ahead all the same.
        let (mut p, mut f) = (walker(0.0), Figure::default());
        for _ in 0..60 {
            p.last = p.pos;
            p.pos[2] -= 0.2;
            f.tick(&p, None, false, false);
        }
        assert!(f.yaw(1.0).abs() < 1.0);
    }
}
