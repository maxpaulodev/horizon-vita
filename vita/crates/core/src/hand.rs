//! How the hand and what it holds are seen in the first person: Minecraft's own chain of moves and turns, as Horizon's
//! `first_person.rs` and `game/interface/fov.rs` have it. Eye space: x right, y up, the view along -z.
use crate::math::{Mat4, chain, moved, sized, turned};
use std::f32::consts::{PI, TAU};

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
/// The model's own place in that: `display.firstperson_righthand` of `item/handheld`, `item/generated` and
/// `block/block`. The model is a block wide around the origin.
pub fn shown(block: bool) -> Mat4 {
    if block {
        return chain(&[turned(1, 45.0), sized([0.4; 3])]);
    }
    chain(&[moved([1.13 / 16.0, 3.2 / 16.0, 1.13 / 16.0]), turned(1, -90.0), turned(2, 25.0), sized([0.68; 3])])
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
        let m = chain(&[item(0.0, 0.0, None), shown(true)]);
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
