//! How the hand and what it holds are seen in the first person: Minecraft's own chain of moves and turns, as Horizon's
//! `first_person.rs` and `game/interface/fov.rs` have it. Eye space: x right, y up, the view along -z.
use crate::math::{Mat4, chain, moved, sized, turned};
use std::f32::consts::{PI, TAU};

/// A swing of the arm (`LivingEntity.SwingState`).
#[derive(Clone, Copy, Default)]
pub struct Swing {
    ticks: i32,
    whole: i32,
    was: f32,
    now: f32,
    pub jab: bool,
}
impl Swing {
    /// Begins one of `whole` ticks, but for within the first half of the last.
    pub fn begin(&mut self, jab: bool, whole: i32) {
        if self.whole > 0 && self.ticks > 0 && self.ticks <= self.whole / 2 {
            return;
        }
        if (self.jab, self.whole) != (jab, whole) {
            (self.was, self.now) = (0.0, 0.0);
        }
        (self.jab, self.whole, self.ticks) = (jab, whole.max(1), 0);
    }
    pub fn tick(&mut self) {
        self.was = self.now;
        self.now = if self.whole > 0 { (self.ticks as f32 / self.whole as f32).min(1.0) } else { 0.0 };
        self.ticks += 1;
        if self.whole > 0 && self.ticks > self.whole + 1 {
            (self.whole, self.now) = (0, 0.0);
        }
    }
    /// How far it is.
    pub fn at(&self, part: f32) -> f32 {
        let to = if self.now >= self.was { self.now } else { self.now + 1.0 };
        self.was + (to - self.was) * part
    }
}
/// Where an item sits in the hand. `lowered` is how far it is still down after a change, 0..=1; `swing` how far a
/// blow is, 0..=1; `eaten` the share of a meal that is left, with the ticks it still takes.
pub fn item(swing: f32, lowered: f32, eaten: Option<(f32, f32)>) -> Mat4 {
    let rest = moved([0.56, -0.52 - lowered * 0.6, -0.72]);
    if let Some((left, ticks)) = eaten {
        let chew = if left < 0.8 { ((ticks / 4.0 * PI).cos() * 0.1).abs() } else { 0.0 };
        let near = 1.0 - left.powi(27);
        return chain(&[moved([0.0, chew, 0.0]), moved([near * 0.6, near * -0.5, 0.0]), turned(1, near * 90.0), turned(0, near * 10.0), turned(2, near * 30.0), rest]);
    }
    let root = swing.sqrt() * PI;
    let (late, early) = ((swing * swing * PI).sin(), root.sin());
    chain(&[
        moved([-0.4 * early, 0.2 * (root * 2.0).sin(), -0.2 * (swing * PI).sin()]),
        rest,
        turned(1, 45.0 + late * -20.0),
        turned(2, early * -20.0),
        turned(0, early * -80.0),
        turned(1, -45.0),
    ])
}
/// A bow drawn for `ticks`.
pub fn drawn(lowered: f32, ticks: f32) -> Mat4 {
    let t = ticks / 20.0;
    let power = ((t * t + t * 2.0) / 3.0).min(1.0);
    let shake = if power > 0.1 { ((ticks - 0.1) * 1.3).sin() * (power - 0.1) * 0.004 } else { 0.0 };
    chain(&[
        moved([0.56, -0.52 - lowered * 0.6, -0.72]),
        moved([-0.278_568_2, 0.183_443_87, 0.157_315_31]),
        turned(0, -13.935),
        turned(1, 35.3),
        turned(2, -9.785),
        moved([0.0, shake, power * 0.04]),
        sized([1.0, 1.0, 1.0 + power * 0.2]),
        turned(1, -45.0),
    ])
}
/// The same for the left hand.
pub fn mirrored(m: &Mat4) -> Mat4 {
    let flip = sized([-1.0, 1.0, 1.0]);
    chain(&[flip, *m, sized([-1.0, 1.0, 1.0])])
}
/// A crossbow while it is wound, `part` of the way.
pub fn wound(lowered: f32, ticks: f32, part: f32) -> Mat4 {
    let part = part.min(1.0);
    let shake = if part > 0.1 { ((ticks - 0.1) * 1.3).sin() * (part - 0.1) * 0.004 } else { 0.0 };
    chain(&[
        moved([0.56, -0.52 - lowered * 0.6, -0.72]),
        moved([-0.478_568_2, -0.094_387, 0.057_315_31]),
        turned(0, -11.935),
        turned(1, 65.3),
        turned(2, -9.785),
        moved([0.0, shake, part * 0.04]),
        sized([1.0, 1.0, 1.0 + part * 0.2]),
        turned(1, -45.0),
    ])
}
/// One that is loaded points ahead.
pub fn loaded(m: &Mat4) -> Mat4 {
    chain(&[*m, moved([-0.641_864, 0.0, 0.0]), turned(1, 10.0)])
}
/// A trident held back to be thrown.
pub fn raised(lowered: f32, ticks: f32) -> Mat4 {
    let part = (ticks / 10.0).min(1.0);
    let shake = if part > 0.1 { ((ticks - 0.1) * 1.3).sin() * (part - 0.1) * 0.004 } else { 0.0 };
    chain(&[
        moved([0.56, -0.52 - lowered * 0.6, -0.72]),
        moved([-0.5, 0.7, 0.1]),
        turned(0, -55.0),
        turned(1, 35.3),
        turned(2, -9.785),
        moved([0.0, shake, part * 0.2]),
        sized([1.0, 1.0, 1.0 + part * 0.2]),
        turned(1, -45.0),
    ])
}
/// A map held with both hands, or with one; its place is a square of 128 with y down (`renderTwoHandedMap`,
/// `renderOneHandedMap`).
pub fn chart(pitch: f32, lowered: f32, swing: f32, both: bool) -> Mat4 {
    let root = swing.sqrt();
    let small = [turned(1, 180.0), turned(2, 180.0), sized([0.38; 3]), moved([-0.5, -0.5, 0.0]), sized([1.0 / 128.0; 3])];
    if both {
        let (a, b) = (-0.2 * (swing * PI).sin(), -0.4 * (root * PI).sin());
        let tilt = (1.0 - pitch / 45.0 + 0.1).clamp(0.0, 1.0);
        let tilt = 0.5 - 0.5 * (tilt * PI).cos();
        let mut all = vec![moved([0.0, -a / 2.0, b]), moved([0.0, 0.04 - lowered * 1.2 - tilt * 0.5, -0.72]), turned(0, tilt * -85.0), turned(0, (root * PI).sin() * 20.0), sized([2.0; 3])];
        all.extend(small);
        return chain(&all);
    }
    let s = (root * PI).sin();
    let mut all = vec![moved([0.125, -0.125, 0.0]), moved([0.51, -0.08 - lowered * 1.2, -0.75]), moved([-0.5 * s, 0.4 * (root * TAU).sin() - 0.3 * s, -0.3 * (swing * PI).sin()]), turned(0, s * -45.0), turned(1, s * -30.0)];
    all.extend(small);
    chain(&all)
}
/// The arm under a map that is held with both hands: the right one; the left is its [`mirrored`].
pub fn under_chart(pitch: f32, lowered: f32, swing: f32) -> Mat4 {
    let (a, b) = (-0.2 * (swing * PI).sin(), -0.4 * (swing.sqrt() * PI).sin());
    let tilt = (1.0 - pitch / 45.0 + 0.1).clamp(0.0, 1.0);
    let tilt = 0.5 - 0.5 * (tilt * PI).cos();
    chain(&[moved([0.0, -a / 2.0, b]), moved([0.0, 0.04 - lowered * 1.2 - tilt * 0.5, -0.72]), turned(0, tilt * -85.0), turned(1, 90.0), turned(1, 92.0), turned(0, 45.0), turned(2, -41.0), moved([0.3, -1.1, 0.45])])
}
/// Where a shield is held, from the hand's own place to the model's sixteenths (`models/item/shield*.json`).
pub fn shield(left: bool, blocks: bool) -> Mat4 {
    let (turn, at) = match (left, blocks) {
        (false, false) => ([0.0, 180.0, 5.0], [-10.0, 1.75, -10.0]),
        (true, false) => ([0.0, -180.0, -5.0], [-10.0, 0.0, -10.0]),
        (false, true) => ([0.0, 180.0, -5.0], [-15.0, 3.25, -11.0]),
        (true, true) => ([0.0, -180.0, 5.0], [-5.0, 5.0, -11.0]),
    };
    special(turn, at, 1.25)
}
/// The same for a trident (`models/item/trident_in_hand.json`).
pub fn trident(left: bool) -> Mat4 {
    if left { special([0.0, -90.0, 25.0], [-13.0, 17.0, 1.0], 1.0) } else { special([0.0, -90.0, 25.0], [-3.0, 17.0, 1.0], 1.0) }
}
/// The two in the hands of somebody else (`thirdperson_righthand` and the left hand's, which is seen in a mirror).
pub fn shield_afar(left: bool, blocks: bool) -> Mat4 {
    match (left, blocks) {
        (false, false) => special([0.0, 90.0, 0.0], [10.0, 6.0, -4.0], 1.0),
        (true, false) => special([0.0, -90.0, 0.0], [-10.0, 6.0, 12.0], 1.0),
        (false, true) => special([45.0, 155.0, 0.0], [-3.49, 11.0, -2.0], 1.0),
        (true, true) => special([45.0, -155.0, 0.0], [-11.51, 7.0, 2.5], 1.0),
    }
}
pub fn trident_afar(left: bool, thrown: bool) -> Mat4 {
    match (left, thrown) {
        (false, false) => special([0.0, 60.0, 0.0], [11.0, 17.0, -2.0], 1.0),
        (true, false) => special([0.0, -60.0, 0.0], [-3.0, 17.0, 12.0], 1.0),
        (false, true) => special([0.0, 90.0, 180.0], [8.0, -17.0, 9.0], 1.0),
        (true, true) => special([0.0, -90.0, -180.0], [-8.0, -17.0, -7.0], 1.0),
    }
}
/// `models/item/spear_in_hand.json`, which is the same in both hands.
pub fn spear_afar() -> Mat4 {
    chain(&[moved([0.0, 2.0 / 16.0, 2.0 / 16.0]), turned(0, 5.0), turned(1, 270.0), turned(2, -40.0), sized([1.7, 1.7, 0.85])])
}
fn special(turn: [f32; 3], at: [f32; 3], size: f32) -> Mat4 {
    chain(&[moved(at.map(|v| v / 16.0)), turned(0, turn[0]), turned(1, turn[1]), turned(2, turn[2]), sized([size; 3]), moved([-0.5; 3]), sized([1.0 / 16.0, -1.0 / 16.0, -1.0 / 16.0])])
}
/// The bare right arm; its box is in blocks, y down, as the player's model has it.
pub fn arm(swing: f32, lowered: f32) -> Mat4 {
    let root = swing.sqrt();
    let (x, y, z) = (-0.3 * (root * PI).sin(), 0.4 * (root * TAU).sin(), -0.4 * (swing * PI).sin());
    chain(&[
        moved([x + 0.64, y - 0.6 - lowered * 0.6, z - 0.72]),
        turned(1, 45.0 + (root * PI).sin() * 70.0),
        turned(2, (swing * swing * PI).sin() * -20.0),
        moved([-1.0, 3.6, 3.5]),
        turned(2, 120.0),
        turned(0, 200.0),
        turned(1, -135.0),
        moved([5.6, 0.0, 0.0]),
    ])
}
/// A bow in a skeleton's right hand, from the arm's own space in blocks (y up, the front along +z).
pub fn bow() -> Mat4 {
    chain(&[
        sized([1.0, -1.0, -1.0]),
        turned(0, -90.0),
        turned(1, 180.0),
        moved([1.0 / 16.0, 0.125, -0.625]),
        moved([-1.0 / 16.0, -2.0 / 16.0, 2.5 / 16.0]),
        turned(0, -80.0),
        turned(1, 260.0),
        turned(2, -40.0),
        sized([0.9; 3]),
    ])
}

/// The view's swing at each step and the hand's lag behind a turn: `bobView`, `LocalPlayer.xBob` and `yBob`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Sway {
    walked: f32,
    walked_before: f32,
    bob: f32,
    bob_before: f32,
    /// Pitch and yaw as the hand has them, degrees, now and a tick ago.
    lag: [f32; 2],
    lag_before: [f32; 2],
    /// How high what is held is raised, and what that is.
    height: f32,
    height_before: f32,
    pub item: u16,
}
fn wrap(d: f32) -> f32 {
    (d + 180.0).rem_euclid(360.0) - 180.0
}
impl Sway {
    /// `moved` is what the player went across in this tick; angles in degrees.
    pub fn tick(&mut self, moved: f32, on_ground: bool, pitch: f32, yaw: f32, held: u16) {
        (self.walked_before, self.bob_before, self.lag_before, self.height_before) = (self.walked, self.bob, self.lag, self.height);
        self.walked += moved * 0.6;
        self.bob += (if on_ground { moved.min(0.1) } else { 0.0 } - self.bob) * 0.4;
        for (lag, to) in self.lag.iter_mut().zip([pitch, yaw]) {
            *lag += wrap(to - *lag) * 0.5;
        }
        // The old item goes down, the new one comes up.
        let to = if held == self.item { 1.0 } else { 0.0 };
        self.height += (to - self.height).clamp(-0.4, 0.4);
        if self.height < 0.1 {
            self.item = held;
        }
    }
    pub fn lowered(&self, part: f32) -> f32 {
        1.0 - (self.height_before + (self.height - self.height_before) * part)
    }
    /// What the whole view is moved by.
    pub fn view(&self, part: f32) -> Mat4 {
        let step = -(self.walked + (self.walked - self.walked_before) * part) * PI;
        let bob = self.bob_before + (self.bob - self.bob_before) * part;
        chain(&[moved([step.sin() * bob * 0.5, -(step.cos() * bob).abs(), 0.0]), turned(2, step.sin() * bob * 3.0), turned(0, ((step - 0.2).cos() * bob).abs() * 5.0)])
    }
    /// What the hand is moved by besides.
    pub fn hand(&self, part: f32, pitch: f32, yaw: f32) -> Mat4 {
        let behind = |i: usize, to: f32| wrap(to - (self.lag_before[i] + wrap(self.lag[i] - self.lag_before[i]) * part)) * 0.1;
        chain(&[turned(0, behind(0, pitch)), turned(1, behind(1, yaw))])
    }
}

/// Ticks a meal takes.
pub const MEAL: f32 = 32.0;
#[cfg(test)]
mod tests {
    use super::*;
    fn point(m: &Mat4, p: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|i| m[12 + i] + (0..3).map(|k| m[k * 4 + i] * p[k]).sum::<f32>())
    }
    #[test]
    fn a_block_rests_and_swings_where_minecraft_has_it() {
        let m = chain(&[item(0.0, 0.0, None), crate::pack::View::usual(crate::pack::Where::Hand, true).all()]);
        let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|i| (a[i] - b[i]).abs() < 1e-4);
        assert!(near(point(&m, [0.0; 3]), [0.56, -0.52, -0.72]));
        // Its corner after the turn by 45 degrees and the size 0.4.
        let c = 0.5f32.sqrt() * 0.4;
        assert!(near(point(&m, [0.5, 0.0, 0.5]), [0.56 + c, -0.52, -0.72]));
        // A blow ends where it began, and lowers and brings in the hand on the way.
        assert!(near(point(&item(1.0, 0.0, None), [0.0; 3]), [0.56, -0.52, -0.72]));
        let mid = point(&item(0.5, 0.0, None), [0.0; 3]);
        assert!(mid[0] < 0.3 && mid[2] < -0.9, "{mid:?}");
    }
    #[test]
    fn digging_begins_the_swing_anew_once_half_of_it_is_done() {
        let mut s = Swing::default();
        let seen: Vec<i32> = (0..9)
            .map(|_| {
                s.begin(false, 6);
                s.tick();
                (s.at(1.0) * 6.0).round() as i32
            })
            .collect();
        assert_eq!(seen, [0, 1, 2, 3, 6, 1, 2, 3, 6]);
    }
    #[test]
    fn a_new_item_comes_up_after_the_old_went_down() {
        let mut s = Sway::default();
        (0..5).for_each(|_| s.tick(0.0, true, 0.0, 0.0, 3));
        assert!(s.item == 3 && s.lowered(1.0) < 1e-6);
        s.tick(0.0, true, 0.0, 0.0, 7);
        assert!(s.item == 3 && s.lowered(1.0) > 0.3);
        (0..6).for_each(|_| s.tick(0.0, true, 0.0, 0.0, 7));
        assert!(s.item == 7 && s.lowered(1.0) < 1e-6);
    }
}
