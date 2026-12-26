//! Sounds made from noise and tones by this project, and the mixer that plays them. No recordings, none of Mojang's.
use crate::blocks::Material;
use crate::mobs::Species;
use crate::random::Random;
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sound {
    Dig(Material),
    Break(Material),
    Place(Material),
    Step(Material),
    MobIdle(Species),
    MobHurt(Species),
    MobDeath(Species),
    Hurt,
    Explode,
    Fuse,
    Bow,
    Thud,
    Pop,
    Eat,
    Splash,
    Click,
    Shear,
}

/// Samples a second of the made sounds; the mixer plays at twice that.
pub const RATE: f32 = 24000.0;
pub const OUT: usize = 48000;

impl Sound {
    pub fn all() -> Vec<Sound> {
        use Material::*;
        let mut v = vec![Self::Hurt, Self::Explode, Self::Fuse, Self::Bow, Self::Thud, Self::Pop, Self::Eat, Self::Splash, Self::Click, Self::Shear];
        for m in [Stone, Wood, Dirt, Sand, Plant, Glass, Cloth] {
            v.extend([Self::Dig(m), Self::Break(m), Self::Place(m), Self::Step(m)]);
        }
        for s in Species::ALL {
            v.extend([Self::MobIdle(s), Self::MobHurt(s), Self::MobDeath(s)]);
        }
        v
    }
}

/// A burst of noise between two pitches, fading; `grit` breaks it into grains.
fn burst(seconds: f32, low: f32, high: f32, grit: f32, seed: u64) -> Vec<f32> {
    let mut r = Random::new(seed);
    let (a, b) = ((-TAU * high / RATE).exp(), (-TAU * low / RATE).exp());
    let (mut fast, mut slow, mut gate) = (0.0, 0.0, 1.0);
    (0..(seconds * RATE) as usize)
        .map(|i| {
            let t = i as f32 / (seconds * RATE);
            if i % 60 == 0 {
                gate = if r.float() < grit { r.float() * 0.3 } else { 0.6 + r.float() * 0.4 };
            }
            let n = r.float() * 2.0 - 1.0;
            fast = fast * a + n * (1.0 - a);
            slow = slow * b + n * (1.0 - b);
            (fast - slow) * gate * (1.0 - t).powi(3) * (i as f32 / 40.0).min(1.0)
        })
        .collect()
}
/// A throat: a buzzing tone gliding from `from` to `to` Hz, muffled at `mouth` Hz, trembling, a little hoarse.
fn voice(seconds: f32, from: f32, to: f32, mouth: f32, tremble: f32, hoarse: f32, seed: u64) -> Vec<f32> {
    let mut r = Random::new(seed);
    let (mut phase, mut one, mut two) = (0.0f32, 0.0, 0.0);
    let k = 1.0 - (-TAU * mouth / RATE).exp();
    (0..(seconds * RATE) as usize)
        .map(|i| {
            let t = i as f32 / (seconds * RATE);
            phase = (phase + (from + (to - from) * t) * (1.0 + 0.02 * (t * 31.0).sin()) / RATE).fract();
            let raw = (phase * 2.0 - 1.0) * (1.0 - hoarse) + (r.float() * 2.0 - 1.0) * hoarse;
            one += (raw - one) * k;
            two += (one - two) * k;
            let shake = 1.0 - tremble * 0.5 * (1.0 + (i as f32 / RATE * TAU * 9.0).sin());
            two * shake * (t * 14.0).min(1.0) * ((1.0 - t) * 5.0).min(1.0)
        })
        .collect()
}
fn after(mut a: Vec<f32>, gap: f32, b: Vec<f32>) -> Vec<f32> {
    a.extend(std::iter::repeat_n(0.0, (gap * RATE) as usize));
    a.extend(b);
    a
}
fn with(mut a: Vec<f32>, b: Vec<f32>) -> Vec<f32> {
    a.resize(a.len().max(b.len()), 0.0);
    a.iter_mut().zip(b).for_each(|(a, b)| *a += b);
    a
}

fn make(s: Sound) -> (Vec<f32>, f32) {
    let ground = |m: Material, seconds: f32, seed| match m {
        Material::Stone => burst(seconds, 700.0, 3200.0, 0.3, seed),
        Material::Wood => with(burst(seconds, 250.0, 1100.0, 0.2, seed), voice(seconds * 0.5, 190.0, 120.0, 500.0, 0.0, 0.1, seed)),
        Material::Dirt => burst(seconds, 160.0, 1000.0, 0.5, seed),
        Material::Sand => burst(seconds, 900.0, 5200.0, 0.55, seed),
        Material::Plant => burst(seconds, 1300.0, 5000.0, 0.65, seed),
        Material::Glass => (0..5).fold(burst(seconds, 3000.0, 9000.0, 0.4, seed), |a, i| with(a, tone(seconds, 2100.0 + i as f32 * 730.0, 0.08))),
        Material::Cloth => burst(seconds, 120.0, 650.0, 0.2, seed),
    };
    let animal = |s: Species, cut: f32, high: f32| match s {
        Species::Pig => after(voice(0.16 * cut, 130.0 * high, 95.0 * high, 900.0, 0.0, 0.35, 1), 0.05, voice(0.2 * cut, 150.0 * high, 100.0 * high, 800.0, 0.0, 0.4, 2)),
        Species::Cow => voice(1.1 * cut, 150.0 * high, 105.0 * high, 520.0, 0.1, 0.06, 3),
        Species::Sheep => voice(0.7 * cut, 370.0 * high, 320.0 * high, 1500.0, 0.8, 0.08, 4),
        Species::Chicken => after(voice(0.07, 620.0 * high, 480.0 * high, 2600.0, 0.0, 0.1, 5), 0.06, voice(0.13 * cut, 760.0 * high, 430.0 * high, 2600.0, 0.0, 0.1, 6)),
        Species::Zombie => voice(1.2 * cut, 88.0 * high, 66.0 * high, 620.0, 0.3, 0.3, 7),
        Species::Skeleton => (0..5).fold(Vec::new(), |a, i| after(a, 0.03 + i as f32 * 0.008, burst(0.035, 900.0, 2600.0, 0.0, 80 + i))),
        Species::Spider => with(burst(0.5 * cut, 2600.0 * high, 7000.0, 0.7, 9), voice(0.3 * cut, 240.0 * high, 190.0, 900.0, 1.0, 0.4, 9)),
        Species::Puffer => with(burst(0.45 * cut, 200.0, 900.0 * high, 0.1, 10), voice(0.4 * cut, 210.0 * high, 320.0 * high, 700.0, 0.2, 0.2, 10)),
    };
    match s {
        Sound::Dig(m) => (ground(m, 0.09, 21), 0.35),
        Sound::Break(m) => (ground(m, 0.28, 22), 0.9),
        Sound::Place(m) => (ground(m, 0.15, 23), 0.8),
        Sound::Step(m) => (ground(m, 0.1, 24), 0.22),
        Sound::MobIdle(s) => (animal(s, 1.0, 1.0), 0.5),
        Sound::MobHurt(s) => (animal(s, 0.6, 1.35), 0.7),
        Sound::MobDeath(s) => (animal(s, 1.2, 0.8), 0.7),
        Sound::Hurt => (with(voice(0.22, 210.0, 130.0, 900.0, 0.0, 0.25, 31), burst(0.12, 100.0, 700.0, 0.0, 31)), 0.8),
        Sound::Explode => (with(burst(1.6, 30.0, 420.0, 0.3, 32), burst(0.5, 200.0, 3000.0, 0.3, 33)), 1.0),
        Sound::Fuse => (burst(1.5, 2800.0, 8000.0, 0.4, 34).into_iter().rev().collect(), 0.5),
        Sound::Bow => (with(voice(0.18, 330.0, 150.0, 1800.0, 0.6, 0.0, 35), burst(0.12, 800.0, 3000.0, 0.0, 35)), 0.6),
        Sound::Thud => (burst(0.1, 200.0, 1400.0, 0.0, 36), 0.7),
        Sound::Pop => (voice(0.07, 420.0, 980.0, 3000.0, 0.0, 0.0, 37), 0.35),
        Sound::Eat => (after(burst(0.09, 500.0, 2400.0, 0.5, 38), 0.05, burst(0.09, 400.0, 2000.0, 0.5, 39)), 0.6),
        Sound::Splash => (burst(0.7, 500.0, 4200.0, 0.3, 40), 0.6),
        Sound::Click => (tone(0.03, 1200.0, 1.0), 0.25),
        Sound::Shear => (after(burst(0.06, 3000.0, 9000.0, 0.0, 41), 0.07, burst(0.07, 2500.0, 8000.0, 0.0, 42)), 0.6),
    }
}
fn tone(seconds: f32, hz: f32, volume: f32) -> Vec<f32> {
    (0..(seconds * RATE) as usize).map(|i| (i as f32 / RATE * hz * TAU).sin() * volume * (1.0 - i as f32 / (seconds * RATE)).powi(2)).collect()
}
/// A sound's samples, as loud as it is meant to be whatever it was made of.
pub fn synthesize(s: Sound) -> Vec<i16> {
    let (wave, volume) = make(s);
    let top = wave.iter().fold(1e-6f32, |a, v| a.max(v.abs()));
    wave.iter().map(|v| (v / top * volume * 26000.0) as i16).collect()
}

struct Voice {
    data: Arc<Vec<i16>>,
    at: f32,
    step: f32,
    left: f32,
    right: f32,
}
#[derive(Default)]
pub struct Mixer {
    bank: HashMap<Sound, Arc<Vec<i16>>>,
    voices: Vec<Voice>,
}
const VOICES: usize = 14;
impl Mixer {
    pub fn learn(&mut self, s: Sound, data: Vec<i16>) {
        self.bank.insert(s, Arc::new(data));
    }
    /// `pan` is -1 left to 1 right. A sound not made yet is not heard.
    pub fn play(&mut self, s: Sound, volume: f32, pan: f32, pitch: f32) {
        let Some(data) = self.bank.get(&s).cloned() else { return };
        if volume < 0.01 {
            return;
        }
        if self.voices.len() >= VOICES {
            self.voices.remove(0);
        }
        let pan = pan.clamp(-0.8, 0.8);
        self.voices.push(Voice { data, at: 0.0, step: pitch * RATE / OUT as f32, left: volume * (1.0 - pan).min(1.0), right: volume * (1.0 + pan).min(1.0) });
    }
    /// Fills interleaved left and right samples.
    pub fn mix(&mut self, out: &mut [i16]) {
        for frame in out.chunks_exact_mut(2) {
            let (mut l, mut r) = (0.0f32, 0.0f32);
            for v in &mut self.voices {
                let i = v.at as usize;
                let Some(&a) = v.data.get(i) else { continue };
                let b = v.data.get(i + 1).copied().unwrap_or(0);
                let s = a as f32 + (b as f32 - a as f32) * v.at.fract();
                (l, r) = (l + s * v.left, r + s * v.right);
                v.at += v.step;
            }
            // `as` holds the sum within the range.
            (frame[0], frame[1]) = (l as i16, r as i16);
        }
        self.voices.retain(|v| (v.at as usize) < v.data.len());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_sound_can_be_heard_and_ends() {
        let mut m = Mixer::default();
        for s in Sound::all() {
            let data = synthesize(s);
            let loud = data.iter().map(|v| v.unsigned_abs()).max().unwrap();
            assert!(loud > 4000 && data.len() > 500 && data.len() < 60000, "{s:?}: {loud}, {} samples", data.len());
            m.learn(s, data);
        }
        m.play(Sound::Explode, 1.0, 1.0, 1.0);
        let mut out = vec![0; OUT * 2 * 2];
        m.mix(&mut out);
        let sum = |o: usize| out[o..].iter().step_by(2).map(|v| v.unsigned_abs() as u64).sum::<u64>();
        assert!(sum(1) > sum(0) * 2 && m.voices.is_empty());
    }
}
