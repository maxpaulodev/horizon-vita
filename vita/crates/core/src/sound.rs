//! What there is to hear, and the mixer that plays it. Without the player's own copy of the game's sounds
//! ([`crate::recordings`]) there are some made here from noise and tones.
use crate::blocks::Material;
use crate::mobs::Species;
use crate::random::Random;
use crate::recordings::Deed;
use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::sync::Arc;

/// What happens to a mob.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cry {
    Idle,
    Hurt,
    Death,
    Step,
}

/// Something to hear.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sound {
    /// Of a block's state.
    Block(Deed, u16),
    Mob(Cry, Species),
    /// By the name the game has for it.
    Named(&'static str),
    /// The music that plays there stops.
    Hush,
}

/// One that is heard: where, how loud and how high.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heard {
    pub sound: Sound,
    pub at: [f64; 3],
    pub volume: f32,
    pub pitch: f32,
}

impl Sound {
    /// The game's name for it. Blocks have theirs in [`crate::recordings::Book`].
    pub fn event(self) -> Option<&'static str> {
        Some(match self {
            Sound::Block(..) | Sound::Hush => return None,
            Sound::Named(n) => n,
            Sound::Mob(cry, s) => {
                let k = s.kind();
                let name = match cry {
                    Cry::Idle => k.voice[0],
                    Cry::Hurt => k.voice[1],
                    Cry::Death => k.voice[2],
                    Cry::Step => k.step,
                };
                Some(name).filter(|n| !n.is_empty())?
            }
        })
    }
    /// How loud it is before the event's own volume.
    pub fn volume(self) -> f32 {
        match self {
            Sound::Mob(Cry::Step, _) => 0.15,
            // `getSoundVolume`.
            Sound::Mob(_, Species::Cow | Species::Mooshroom | Species::Wolf | Species::Llama | Species::TraderLlama) => 0.4,
            Sound::Mob(_, Species::Bat) => 0.1,
            Sound::Mob(_, Species::Warden) => 4.0,
            _ => 1.0,
        }
    }
    /// What stands in for it without the game's own sounds.
    pub fn made(self, material: impl Fn(u16) -> Material) -> Option<Made> {
        Some(match self {
            Sound::Hush => return None,
            Sound::Block(d, id) => {
                let m = material(id);
                match d {
                    Deed::Break => Made::Break(m),
                    Deed::Step | Deed::Fall => Made::Step(m),
                    Deed::Place => Made::Place(m),
                    Deed::Dig => Made::Dig(m),
                }
            }
            // Only the first few have voices made here.
            Sound::Mob(c, s) if !s.own() && c != Cry::Step => return None,
            Sound::Mob(Cry::Idle, s) => Made::MobIdle(s),
            Sound::Mob(Cry::Hurt, s) => Made::MobHurt(s),
            Sound::Mob(Cry::Death, s) => Made::MobDeath(s),
            Sound::Mob(Cry::Step, _) => Made::Step(Material::Plant),
            Sound::Named(n) => {
                let has = |list: &[&str]| list.iter().any(|w| n.contains(w));
                if n.ends_with(".explode") {
                    Made::Explode
                } else if has(&["primed", "extinguish"]) {
                    Made::Fuse
                } else if has(&["shoot"]) {
                    Made::Bow
                } else if has(&["arrow.hit", "_fall", "attack"]) {
                    Made::Thud
                } else if has(&["pickup", "burp"]) {
                    Made::Pop
                } else if has(&["generic.eat", "generic.drink"]) {
                    Made::Eat
                } else if has(&["splash", "swim", "bucket", "milk"]) {
                    Made::Splash
                } else if has(&["shear"]) {
                    Made::Shear
                } else if has(&["player.hurt", "player.death"]) {
                    Made::Hurt
                } else if has(&["item.break"]) {
                    Made::Break(Material::Glass)
                } else if has(&["door.", "gate.", "chest.", "barrel."]) {
                    Made::Place(Material::Wood)
                } else if has(&["click", "flintandsteel", "target"]) {
                    Made::Click
                } else if has(&["armor"]) {
                    Made::Place(Material::Cloth)
                } else if has(&["hoe.till", "shovel.flatten", "axe."]) {
                    Made::Dig(Material::Dirt)
                } else if has(&["sweet_berry"]) {
                    Made::Break(Material::Plant)
                } else {
                    return None;
                }
            }
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Made {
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

impl Made {
    pub fn all() -> Vec<Made> {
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

fn make(s: Made) -> (Vec<f32>, f32) {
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
        _ => with(burst(0.45 * cut, 200.0, 900.0 * high, 0.1, 10), voice(0.4 * cut, 210.0 * high, 320.0 * high, 700.0, 0.2, 0.2, 10)),
    };
    match s {
        Made::Dig(m) => (ground(m, 0.09, 21), 0.35),
        Made::Break(m) => (ground(m, 0.28, 22), 0.9),
        Made::Place(m) => (ground(m, 0.15, 23), 0.8),
        Made::Step(m) => (ground(m, 0.1, 24), 0.22),
        Made::MobIdle(s) => (animal(s, 1.0, 1.0), 0.5),
        Made::MobHurt(s) => (animal(s, 0.6, 1.35), 0.7),
        Made::MobDeath(s) => (animal(s, 1.2, 0.8), 0.7),
        Made::Hurt => (with(voice(0.22, 210.0, 130.0, 900.0, 0.0, 0.25, 31), burst(0.12, 100.0, 700.0, 0.0, 31)), 0.8),
        Made::Explode => (with(burst(1.6, 30.0, 420.0, 0.3, 32), burst(0.5, 200.0, 3000.0, 0.3, 33)), 1.0),
        Made::Fuse => (burst(1.5, 2800.0, 8000.0, 0.4, 34).into_iter().rev().collect(), 0.5),
        Made::Bow => (with(voice(0.18, 330.0, 150.0, 1800.0, 0.6, 0.0, 35), burst(0.12, 800.0, 3000.0, 0.0, 35)), 0.6),
        Made::Thud => (burst(0.1, 200.0, 1400.0, 0.0, 36), 0.7),
        Made::Pop => (voice(0.07, 420.0, 980.0, 3000.0, 0.0, 0.0, 37), 0.35),
        Made::Eat => (after(burst(0.09, 500.0, 2400.0, 0.5, 38), 0.05, burst(0.09, 400.0, 2000.0, 0.5, 39)), 0.6),
        Made::Splash => (burst(0.7, 500.0, 4200.0, 0.3, 40), 0.6),
        Made::Click => (tone(0.03, 1200.0, 1.0), 0.25),
        Made::Shear => (after(burst(0.06, 3000.0, 9000.0, 0.0, 41), 0.07, burst(0.07, 2500.0, 8000.0, 0.0, 42)), 0.6),
    }
}
fn tone(seconds: f32, hz: f32, volume: f32) -> Vec<f32> {
    (0..(seconds * RATE) as usize).map(|i| (i as f32 / RATE * hz * TAU).sin() * volume * (1.0 - i as f32 / (seconds * RATE)).powi(2)).collect()
}
/// A sound's samples, as loud as it is meant to be whatever it was made of.
pub fn synthesize(s: Made) -> Vec<i16> {
    let (wave, volume) = make(s);
    let top = wave.iter().fold(1e-6f32, |a, v| a.max(v.abs()));
    wave.iter().map(|v| (v / top * volume * 26000.0) as i16).collect()
}

/// What goes on sounding, as wings in the wind do: called by a number of its own.
#[derive(Clone, Copy, Debug)]
pub struct Hum {
    pub key: u32,
    pub name: &'static str,
    pub at: [f64; 3],
    pub volume: f32,
    pub pitch: f32,
}

struct Voice {
    /// The number of a hum, which begins anew at its end; nothing for all else.
    hum: Option<u32>,
    data: Arc<Vec<i16>>,
    rate: f32,
    at: f32,
    step: f32,
    left: f32,
    right: f32,
}
/// Music as it comes from its file: left and right at a rate of its own.
#[derive(Default)]
pub struct Music {
    pub samples: VecDeque<[i16; 2]>,
    pub rate: u32,
    pub volume: f32,
    /// How far between two of its samples.
    at: f32,
}
#[derive(Default)]
pub struct Mixer {
    voices: Vec<Voice>,
    pub music: Music,
}
const VOICES: usize = 24;
impl Voice {
    fn new(hum: Option<u32>, data: Arc<Vec<i16>>, rate: f32, volume: f32, pan: f32, pitch: f32) -> Self {
        let mut v = Self { hum, data, rate, at: 0.0, step: 0.0, left: 0.0, right: 0.0 };
        v.set(volume, pan, pitch);
        v
    }
    fn set(&mut self, volume: f32, pan: f32, pitch: f32) {
        let pan = pan.clamp(-0.8, 0.8);
        (self.left, self.right) = (volume * (1.0 - pan).min(1.0), volume * (1.0 + pan).min(1.0));
        self.step = pitch * self.rate / OUT as f32;
    }
}
impl Mixer {
    /// Plays samples of `rate` a second. `pan` is -1 left to 1 right.
    pub fn play(&mut self, data: Arc<Vec<i16>>, rate: f32, volume: f32, pan: f32, pitch: f32) {
        if volume < 0.005 {
            return;
        }
        if self.voices.len() >= VOICES {
            let i = self.voices.iter().position(|v| v.hum.is_none()).unwrap_or(0);
            self.voices.remove(i);
        }
        self.voices.push(Voice::new(None, data, rate, volume, pan, pitch));
    }
    /// Begins a hum, unless there is one of that number.
    pub fn hum(&mut self, key: u32, data: Arc<Vec<i16>>, rate: f32) {
        if !data.is_empty() && self.voices.iter().all(|v| v.hum != Some(key)) {
            self.voices.push(Voice::new(Some(key), data, rate, 0.0, 0.0, 1.0));
        }
    }
    /// How the hums sound now; those that are not among them end.
    pub fn hums(&mut self, all: &[(u32, f32, f32, f32)]) {
        self.voices.retain_mut(|v| {
            let Some(key) = v.hum else { return true };
            let Some(h) = all.iter().find(|h| h.0 == key) else { return false };
            v.set(h.1, h.2, h.3);
            true
        });
    }
    /// Fills interleaved left and right samples.
    pub fn mix(&mut self, out: &mut [i16]) {
        let m = &mut self.music;
        let step = m.rate as f32 / OUT as f32;
        for frame in out.as_chunks_mut::<2>().0 {
            let (mut l, mut r) = (0.0f32, 0.0f32);
            for v in &mut self.voices {
                let i = v.at as usize;
                let Some(&a) = v.data.get(i) else { continue };
                let b = v.data.get(i + 1).copied().unwrap_or(0);
                let s = a as f32 + (b as f32 - a as f32) * (v.at - i as f32);
                (l, r) = (l + s * v.left, r + s * v.right);
                v.at += v.step;
                if v.hum.is_some() && v.at >= v.data.len() as f32 {
                    v.at -= v.data.len() as f32;
                }
            }
            if m.samples.len() > 1 {
                let (a, b) = (m.samples[0], m.samples[1]);
                let at = |i: usize| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * m.at) * m.volume;
                (l, r) = (l + at(0), r + at(1));
                m.at += step;
                while m.at >= 1.0 {
                    m.at -= 1.0;
                    m.samples.pop_front();
                }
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
    fn every_made_sound_can_be_heard_and_ends() {
        let mut m = Mixer::default();
        for s in Made::all() {
            let data = synthesize(s);
            let loud = data.iter().map(|v| v.unsigned_abs()).max().unwrap();
            assert!(loud > 4000 && data.len() > 500 && data.len() < 60000, "{s:?}: {loud}, {} samples", data.len());
        }
        m.play(Arc::new(synthesize(Made::Explode)), RATE, 1.0, 1.0, 1.0);
        let mut out = vec![0; OUT * 2 * 2];
        m.mix(&mut out);
        let sum = |o: usize| out[o..].iter().step_by(2).map(|v| v.unsigned_abs() as u64).sum::<u64>();
        assert!(sum(1) > sum(0) * 2 && m.voices.is_empty());
    }
    #[test]
    fn a_hum_goes_on_until_it_is_gone() {
        let mut m = Mixer::default();
        m.hum(7, Arc::new(vec![1000; 100]), OUT as f32);
        m.hums(&[(7, 1.0, 0.0, 1.0)]);
        let mut out = vec![0i16; 1200];
        m.mix(&mut out);
        assert!(out.iter().all(|v| *v > 900));
        m.hums(&[]);
        m.mix(&mut out);
        assert!(out.iter().all(|v| *v == 0));
    }
    #[test]
    fn music_plays_at_its_own_speed() {
        let mut m = Mixer::default();
        m.music.rate = 24000;
        m.music.volume = 0.5;
        m.music.samples.extend((0..24000).map(|_| [1000, -2000]));
        let mut out = vec![0; OUT * 2 / 2];
        m.mix(&mut out);
        assert_eq!((m.music.samples.len(), out[100], out[101]), (12000, 500, -1000));
    }
}
