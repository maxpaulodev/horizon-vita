//! Rain, snow and thunder: `ServerLevel.advanceWeatherCycle`, and what they do to the land.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Weather {
    pub raining: bool,
    pub thundering: bool,
    /// Ticks until each changes; 0 before it is known.
    pub until: [i32; 2],
    /// How hard it rains and thunders by now, 0 to 1.
    pub rain: f32,
    pub thunder: f32,
    /// Ticks the sky is still lit by lightning.
    pub flash: i32,
}

/// What comes down in a place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Falls {
    Nothing,
    Rain,
    Snow,
}
/// By the colour of its grass, which tells the dry biomes and the frozen ones from the rest.
pub fn falls(grass: Option<[u8; 3]>) -> Falls {
    let Some([r, g, b]) = grass else { return Falls::Rain };
    let near = |c: [u8; 3]| r.abs_diff(c[0]) < 4 && g.abs_diff(c[1]) < 4 && b.abs_diff(c[2]) < 4;
    if near([191, 183, 85]) || near([144, 129, 77]) {
        Falls::Nothing
    } else if near([128, 180, 151]) || near([131, 181, 147]) {
        Falls::Snow
    } else {
        Falls::Rain
    }
}

impl Weather {
    fn tick(&mut self, r: &mut Random) {
        let mut turn = |on: &mut bool, until: &mut i32, lasts: (i32, i32)| {
            if *until > 0 {
                *until -= 1;
                if *until == 0 {
                    *on = !*on;
                }
            }
            if *until == 0 {
                let (from, to) = if *on { lasts } else { (12000, 180000) };
                *until = from + r.int(to - from + 1);
            }
        };
        turn(&mut self.thundering, &mut self.until[1], (3600, 15600));
        turn(&mut self.raining, &mut self.until[0], (12000, 24000));
        self.settle();
    }
    fn settle(&mut self) {
        let toward = |v: f32, on: bool| (v + if on { 0.01 } else { -0.01 }).clamp(0.0, 1.0);
        self.rain = toward(self.rain, self.raining);
        self.thunder = toward(self.thunder, self.raining && self.thundering);
        self.flash = (self.flash - 1).max(0);
    }
    /// A night's sleep ends it.
    pub(super) fn clear(&mut self) {
        *self = Self { rain: self.rain, thunder: self.thunder, ..Self::default() };
    }
    /// What is left of daylight.
    pub fn light(&self) -> f32 {
        (1.0 - self.rain * 5.0 / 16.0) * (1.0 - self.thunder * 5.0 / 16.0)
    }
}

impl Sim {
    /// `Level.isRainingAt`: under the open sky, where it is neither too dry nor too cold.
    pub(super) fn rains_at(&self, w: &dyn World, p: [i32; 3]) -> bool {
        self.weather.rain > 0.2 && w.light(p[0], p[1], p[2]).0 == 15 && falls(w.grass(p[0], p[2])) == Falls::Rain
    }

    pub(super) fn weather(&mut self, land: &mut dyn Land) {
        if self.clock_runs {
            self.weather.tick(&mut self.random);
        } else {
            self.weather.settle();
        }
        let w = land.world();
        let eye = self.eye();
        let [x, y, z] = eye.map(|v| v.floor() as i32);
        if self.weather.thunder > 0.9 && self.random.int(500) == 0 {
            // Somewhere over the land that is there.
            let mut off = || self.random.int(129) as f64 - 64.0;
            let at = [eye[0] + off(), eye[1] + 20.0, eye[2] + off()];
            if falls(w.grass(at[0] as i32, at[2] as i32)) != Falls::Nothing {
                self.weather.flash = 3;
                let pitch = 0.8 + self.random.float() * 0.2;
                // Heard all over.
                let near: [f64; 3] = std::array::from_fn(|i| eye[i] + (at[i] - eye[i]) * 0.1);
                self.say("entity.lightning_bolt.thunder", near, 1.0, pitch);
            }
        }
        if self.weather.rain <= 0.0 {
            return;
        }
        if self.fire > 0 && self.rains_at(w, [x, y, z]) {
            self.fire = 0;
        }
        // `LevelRenderer.tickRainParticles`: drops on the ground near by, and their sound.
        let mut heard = None;
        for _ in 0..(12.0 * self.weather.rain * self.weather.rain) as i32 {
            let (px, pz) = (x + self.random.int(17) - 8, z + self.random.int(17) - 8);
            if w.light(px, y + 8, pz).0 < 15 || falls(w.grass(px, pz)) != Falls::Rain {
                continue;
            }
            let Some(top) = (y - 8..y + 8).rev().find(|&y| w.info(px, y, pz).is_some_and(|i| i.fluid || !i.boxes.is_empty())) else { continue };
            let i = w.info(px, top, pz);
            let high = i.map_or(1.0, |i| if i.fluid { 0.9 } else { i.boxes.iter().fold(0.0, |a: f32, b| a.max(b[4])) });
            let at = [px as f64 + self.random.double(), top as f64 + high as f64, pz as f64 + self.random.double()];
            self.puff(if i.is_some_and(|i| i.lava) { Bit::Smoke } else { Bit::Rain }, at, [0.0; 3]);
            heard = Some(at);
        }
        if let Some(at) = heard {
            self.dripped += 1;
            if self.random.int(3) < self.dripped {
                self.dripped = 0;
                if at[1] > eye[1] + 1.0 && w.light(x, y, z).0 < 15 {
                    self.say("weather.rain.above", at, 0.1, 0.5);
                } else {
                    self.say("weather.rain", at, 0.2, 1.0);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rain_comes_and_goes_as_long_as_the_game_lets_it() {
        let (mut w, mut r) = (Weather::default(), Random::new(5));
        let mut spells = Vec::new();
        let mut since = 0;
        let mut was = false;
        for t in 0..2_000_000 {
            w.tick(&mut r);
            if w.raining != was {
                spells.push((was, t - since));
                (was, since) = (w.raining, t);
            }
        }
        assert!(spells.len() > 8);
        assert!(spells[1..].iter().all(|&(rain, t)| (12000..=if rain { 24001 } else { 180001 }).contains(&t)), "{spells:?}");
        // It thunders only while it rains.
        assert!(w.raining || w.thunder < 1.0);
    }
    #[test]
    fn deserts_stay_dry_and_cold_lands_get_snow() {
        assert_eq!([Some([191, 183, 85]), Some([128, 180, 151]), Some([145, 189, 89]), None].map(falls), [Falls::Nothing, Falls::Snow, Falls::Rain, Falls::Rain]);
    }
}
