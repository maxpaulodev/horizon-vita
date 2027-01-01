//! Spears: how long each is raised, what its charge does and how it is seen in the hand (`KineticWeapon` and
//! `SpearAnimations`, by way of Horizon's `spear.rs`).
use crate::math::{Mat4, chain, moved, turned};
use std::f32::consts::PI;

pub struct Spear {
    /// Ticks of a jab, those until the charge counts, and what the speed is worth in damage.
    pub jab: i32,
    pub delay: i32,
    pub factor: f32,
    /// How long the charge unseats, throws back and hurts, each with the speed it takes in blocks a second.
    pub unseats: (i32, f32),
    pub throws: (i32, f32),
    pub hurts: (i32, f32),
}

impl Spear {
    pub fn of(name: &str) -> Option<&'static Spear> {
        let tier = ["wooden_spear", "stone_spear", "copper_spear", "iron_spear", "golden_spear", "diamond_spear", "netherite_spear"].iter().position(|n| *n == name)?;
        Some(&SPEARS[tier])
    }
}
const fn spear(jab: i32, delay: i32, factor: f32, unseats: (i32, f32), throws: i32, hurts: i32) -> Spear {
    Spear { jab, delay, factor, unseats, throws: (throws, 5.1), hurts: (hurts, 4.6) }
}
/// The items' own `kinetic_weapon` and `attack_animation`.
static SPEARS: [Spear; 7] = [
    spear(13, 15, 0.7, (100, 14.0), 200, 300),
    spear(15, 14, 0.82, (90, 13.0), 180, 275),
    spear(17, 13, 0.82, (80, 12.0), 165, 250),
    spear(19, 12, 0.95, (50, 11.0), 135, 225),
    spear(19, 14, 0.7, (70, 13.0), 170, 275),
    spear(21, 10, 1.075, (60, 10.0), 130, 200),
    spear(23, 8, 1.2, (50, 9.0), 110, 175),
];

/// How far `time` is between two moments, 0..=1.
fn part(time: f32, start: f32, end: f32) -> f32 {
    ((time - start) / (end - start)).clamp(0.0, 1.0)
}
fn sine(x: f32) -> f32 {
    0.5 - 0.5 * (PI * x).cos()
}
fn past(x: f32) -> f32 {
    1.0 + 2.701_58 * (x - 1.0).powi(3) + 1.701_58 * (x - 1.0).powi(2)
}
fn steep(x: f32) -> f32 {
    if x <= 0.0 || x >= 1.0 {
        x.clamp(0.0, 1.0)
    } else if x < 0.5 {
        (20.0 * x - 10.0).exp2() / 2.0
    } else {
        1.0 - (10.0 - 20.0 * x).exp2() / 2.0
    }
}
fn past_both(x: f32) -> f32 {
    if x < 0.5 {
        return 2.0 * x * x * (7.189_819 * x - 2.594_909_4);
    }
    let d = 2.0 * x - 2.0;
    (d * d * (3.594_909_4 * d + 2.594_909_4) + 2.0) / 2.0
}
fn springy(x: f32) -> f32 {
    if x <= 0.0 || x >= 1.0 {
        return x.clamp(0.0, 1.0);
    }
    let s = ((20.0 * x - 11.125) * PI * 4.0 / 9.0).sin();
    if x < 0.5 { -(20.0 * x - 10.0).exp2() * s / 2.0 } else { (10.0 - 20.0 * x).exp2() * s / 2.0 + 1.0 }
}
fn about(turn: Mat4, p: [f32; 3]) -> Mat4 {
    chain(&[moved(p), turn, moved(p.map(|v| -v))])
}

/// `SpearAnimations.firstPersonUse`: raised for `held` ticks, `struck` ticks after it last met someone.
pub fn raised(s: &Spear, held: f32, struck: f32) -> Mat4 {
    let ends = |n: i32| (n + s.delay) as f32;
    let up = part(held, 0.0, s.delay as f32);
    let (first, middle, last) = (part(up, 0.0, 0.5), part(up, 0.5, 0.8), part(up, 0.8, 1.0));
    let sway = part(held, ends(s.unseats.0) - 20.0, ends(s.unseats.0));
    let lower = 1.0 - (1.0 - springy(part(held - 20.0, ends(s.throws.0) - 40.0, ends(s.throws.0)))).powi(3);
    let back = part(held, ends(s.hurts.0) - 5.0, ends(s.hurts.0));
    let much = 2.0 * (1.0 - (sway - 1.0).powi(2)).sqrt() - 2.0 * (1.0 - (1.0 - back * back).sqrt());
    let (slow, fast) = ((held * 19.0).to_radians().sin() * much, (held * 30.0).to_radians().sin() * much);
    let quart = |x: f32| 1.0 - (1.0 - x).powi(4);
    let feels = 0.4 * (quart(part(struck, 1.0, 3.0)) - sine(part(struck, 3.0, 10.0)));
    chain(&[
        moved([0.56, -0.52, -0.72]),
        moved([up * 0.15 - last * 0.05 - sway * 0.1 + slow * 0.005, up * -0.075 + middle * 0.075 + fast * 0.01, first * 0.05 - last * 0.05 + slow * 0.005]),
        about(turned(0, -65.0 * past_both(up) - 35.0 * lower + 100.0 * back - 0.5 * fast), [0.0, 0.1, 0.0]),
        about(turned(1, 90.0 * part(up, 0.5, 0.55) - 90.0 * sway - 2.0 * slow), [0.15, 0.0, 0.0]),
        moved([0.0, -feels, 0.0]),
    ])
}
/// `SpearAnimations.firstPersonAttack`: a jab, `swing` of the way.
pub fn jabbed(lowered: f32, swing: f32) -> Mat4 {
    let (start, middle, end) = (sine(part(swing, 0.0, 0.05)), past(part(swing, 0.05, 0.2)), steep(part(swing, 0.4, 1.0)));
    chain(&[
        moved([0.56, -0.52 - lowered * 0.6, -0.72]),
        moved([0.1 * (start - middle), -0.075 * (start - end), 0.65 * (start - middle)]),
        turned(0, -70.0 * (start - end)),
        moved([0.0, 0.0, -0.25 * (end - middle)]),
    ])
}
/// `SpearAnimations.thirdPersonAttackHand`: how far a jab turns the arm, degrees.
pub fn thrust(swing: f32) -> f32 {
    90.0 * sine(part(swing, 0.0, 0.05)) - 120.0 * part(swing, 0.05, 0.2).powi(2) + 30.0 * steep(part(swing, 0.4, 1.0))
}
/// `SpearAnimations.thirdPersonHandUse`: what the arm does under a spear that has been raised for `held` ticks, degrees
/// up, inward and round.
pub fn brace(s: &Spear, held: f32) -> [f32; 3] {
    let u = Use::of(s, held);
    let (first, middle, last) = (part(u.up, 0.0, 0.5), part(u.up, 0.5, 0.8), part(u.up, 0.8, 1.0));
    [-40.0 * first + 30.0 * middle - 20.0 * last + 20.0 * u.lower + 10.0 * u.back + 0.6 * u.slow * u.much, u.fast * u.much, u.slow * u.much * 0.5]
}
/// `UseParams`, as far as it is seen from outside.
struct Use {
    up: f32,
    sway: f32,
    lower: f32,
    back: f32,
    much: f32,
    slow: f32,
    fast: f32,
}
impl Use {
    fn of(s: &Spear, held: f32) -> Self {
        let ends = |n: i32| (n + s.delay) as f32;
        let sway = part(held, ends(s.unseats.0) - 20.0, ends(s.unseats.0));
        let back = part(held, ends(s.hurts.0) - 5.0, ends(s.hurts.0));
        Self {
            up: part(held, 0.0, s.delay as f32),
            sway,
            lower: 1.0 - (1.0 - springy(part(held - 20.0, ends(s.throws.0) - 40.0, ends(s.throws.0)))).powi(3),
            back,
            much: 2.0 * (1.0 - (sway - 1.0).powi(2)).sqrt() - 2.0 * (1.0 - (1.0 - back * back).sqrt()),
            slow: (held * 19.0).to_radians().sin(),
            fast: (held * 30.0).to_radians().sin(),
        }
    }
}
/// How far a spear goes ahead in the hand (`KineticWeapon.forwardMovement`).
const AHEAD: f32 = 0.38;
/// `SpearAnimations.thirdPersonAttackItem`.
pub fn stabbed(swing: f32) -> Mat4 {
    let by = part(swing, 0.05, 0.2).powi(2) - steep(part(swing, 0.4, 1.0));
    chain(&[about(turned(0, -70.0 * by), [0.0, -0.125, 0.125]), moved([0.0, AHEAD * by, 0.0])])
}
/// `SpearAnimations.thirdPersonUseItem`: levelled at whoever comes.
pub fn levelled(s: &Spear, held: f32, struck: f32, left: bool) -> Mat4 {
    let u = Use::of(s, held);
    let quart = |x: f32| 1.0 - (1.0 - x).powi(4);
    let feels = 0.4 * (quart(part(struck, 1.0, 3.0)) - sine(part(struck, 3.0, 10.0)));
    let up = 1.0 - past(1.0 - u.up);
    chain(&[
        moved([0.0, -feels * 0.4, -AHEAD * (up - u.back) + feels]),
        about(turned(0, -70.0 * (u.up - u.back)), [0.0, -0.03125, 0.125]),
        about(turned(1, if left { -90.0 } else { 90.0 } * (u.up - u.sway)), [0.0, 0.0, 0.125]),
    ])
}
/// `ItemInHandRenderer.applyBrushTransform`, `left` ticks before the brush is put down.
pub fn brushed(lowered: f32, left: f32) -> Mat4 {
    let turn = -15.0 + 75.0 * ((1.0 - left / 10.0) * PI * 2.0).cos();
    chain(&[moved([0.56, -0.52 - lowered * 0.6, -0.72]), moved([-0.25, 0.22, 0.35]), turned(0, -80.0), turned(1, 90.0), turned(0, turn)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tip_goes_ahead_in_a_jab_and_comes_back() {
        // How far ahead of the eye what is up on the shaft is.
        let tip = |swing: f32| {
            let m = jabbed(0.0, swing);
            -(m[6] * 0.8 + m[14])
        };
        assert!((tip(0.0) - 0.72).abs() < 1e-3 && (tip(1.0) - 0.72).abs() < 1e-3, "{} {}", tip(0.0), tip(1.0));
        assert!(tip(0.2) > 1.2, "{}", tip(0.2));
    }
}
