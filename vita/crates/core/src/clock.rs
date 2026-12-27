//! Day and night: 24000 ticks, twenty minutes. Minecraft's sun, darkness, stars and dusk colours.
use std::f32::consts::{PI, TAU};

pub const DAY: u32 = 24000;

/// The sun's place on its circle, 0 at noon, 0.5 at midnight.
pub fn angle(time: f32) -> f32 {
    let f = (time / DAY as f32 - 0.25).rem_euclid(1.0);
    let eased = 0.5 - (f * PI).cos() / 2.0;
    f + (eased - f) / 3.0
}
/// How bright the sky is, 0.2 at night to 1.
pub fn daylight(time: f32) -> f32 {
    ((angle(time) * TAU).cos() * 2.0 + 0.5).clamp(0.0, 1.0) * 0.8 + 0.2
}
/// Levels taken off the sky light at night, 0..=11: what mobs go by.
/// `left` is what the weather leaves of the light.
pub fn darkness(time: f32, left: f32) -> u8 {
    ((1.0 - ((angle(time) * TAU).cos() * 2.0 + 0.5).clamp(0.0, 1.0) * left) * 11.0) as u8
}
/// How full the moon is on a day: `DimensionType.MOON_BRIGHTNESS_PER_PHASE`.
pub fn moon(day: u32) -> f32 {
    [1.0, 0.75, 0.5, 0.25, 0.0, 0.25, 0.5, 0.75][day as usize % 8]
}
pub fn stars(time: f32) -> f32 {
    let f = (1.0 - ((angle(time) * TAU).cos() * 2.0 + 0.25)).clamp(0.0, 1.0);
    f * f * 0.5
}
/// The glow round the sun at its rising and setting: a colour and its strength.
pub fn dusk(time: f32) -> Option<[f32; 4]> {
    let c = (angle(time) * TAU).cos();
    (-0.4..=0.4).contains(&c).then(|| {
        let f = c / 0.4 * 0.5 + 0.5;
        let a = 1.0 - (1.0 - (f * PI).sin()) * 0.99;
        [f * 0.3 + 0.7, f * f * 0.7 + 0.2, 0.2, a * a]
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn noon_is_bright_and_midnight_is_dark() {
        assert!(daylight(6000.0) > 0.999 && (daylight(18000.0) - 0.2).abs() < 1e-3);
        assert_eq!((darkness(6000.0, 1.0), darkness(18000.0, 1.0)), (0, 11));
        // A thunderstorm lets monsters come out by day.
        assert_eq!((darkness(6000.0, 11.0 / 16.0), darkness(6000.0, 121.0 / 256.0)), (3, 5));
        assert!(dusk(6000.0).is_none() && dusk(12800.0).is_some() && stars(18000.0) > 0.4 && stars(6000.0) == 0.0);
    }
}
