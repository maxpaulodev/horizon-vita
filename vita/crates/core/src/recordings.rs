//! The game's own sounds, made from the player's copy by the converter: `sounds.hvs`. A list of events by name, each
//! with its takes, what every block sounds like, and the takes themselves at 4 bits a sample. The list is read at
//! the start and stays; the takes are read when they are first heard.
use crate::format::{In, Out, bad};
use crate::random::Random;
use std::collections::HashMap;
use std::io;

const MAGIC: [u8; 4] = *b"HVS1";

/// One recording.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Clip {
    /// Where its bytes are in the file, and how many samples they hold, two to a byte.
    pub at: u32,
    pub samples: u32,
    pub rate: u16,
}
impl Clip {
    pub fn bytes(&self) -> usize {
        self.samples.div_ceil(2) as usize
    }
}

/// One of the takes of an event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Take {
    pub clip: u16,
    pub volume: f32,
    pub pitch: f32,
    /// How often it is chosen, next to the others.
    pub weight: u8,
}

/// What happens to a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Deed {
    Break,
    Step,
    Place,
    Dig,
    Fall,
}
impl Deed {
    /// How loud and high the game plays it, from the block's own two (`SoundType`).
    pub fn play(self, volume: f32, pitch: f32) -> (f32, f32) {
        match self {
            Deed::Break | Deed::Place => ((volume + 1.0) / 2.0, pitch * 0.8),
            Deed::Step => (volume * 0.15, pitch),
            Deed::Dig => ((volume + 1.0) / 8.0, pitch * 0.5),
            Deed::Fall => (volume * 0.5, pitch * 0.75),
        }
    }
}

/// How a kind of block sounds: `SoundType`, with an event for each [`Deed`].
#[derive(Clone, Debug, PartialEq)]
pub struct Tone {
    pub volume: f32,
    pub pitch: f32,
    pub events: [String; 5],
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Book {
    pub clips: Vec<Clip>,
    pub events: HashMap<String, Vec<Take>>,
    pub tones: Vec<Tone>,
    /// The tone of each block, by its name.
    pub blocks: HashMap<String, u16>,
}

impl Book {
    /// The list, with the length of itself before it; `Clip::at` counts from its end.
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::new());
        o.u16(self.clips.len() as u16);
        for c in &self.clips {
            o.u32(c.at);
            o.u32(c.samples);
            o.u16(c.rate);
        }
        let mut events: Vec<_> = self.events.iter().collect();
        events.sort_by_key(|e| e.0);
        o.u16(events.len() as u16);
        for (name, takes) in events {
            o.text(name);
            o.u8(takes.len() as u8);
            for t in takes {
                o.u16(t.clip);
                o.f32(t.volume);
                o.f32(t.pitch);
                o.u8(t.weight);
            }
        }
        o.u16(self.tones.len() as u16);
        for t in &self.tones {
            o.f32(t.volume);
            o.f32(t.pitch);
            t.events.iter().for_each(|e| o.text(e));
        }
        let mut blocks: Vec<_> = self.blocks.iter().collect();
        blocks.sort();
        o.u16(blocks.len() as u16);
        for (name, tone) in blocks {
            o.text(name);
            o.u16(*tone);
        }
        let mut out = MAGIC.to_vec();
        out.extend((o.0.len() as u32).to_le_bytes());
        out.extend(o.0);
        out
    }
    /// Reads the list from the start of a file. Gives it and where the takes begin.
    pub fn read(from: &mut impl io::Read) -> io::Result<(Self, u64)> {
        let mut head = [0; 8];
        from.read_exact(&mut head)?;
        let len = u32::from_le_bytes(head[4..].try_into().unwrap());
        if head[..4] != MAGIC || len > 4 << 20 {
            return Err(bad("not sounds of this version"));
        }
        let mut body = vec![0; len as usize];
        from.read_exact(&mut body)?;
        let mut i = In(&body);
        let mut b = Self::default();
        for _ in 0..i.u16()? {
            let c = Clip { at: i.u32()?, samples: i.u32()?, rate: i.u16()? };
            if c.samples > 4 << 20 || c.rate == 0 {
                return Err(bad("a take is too long"));
            }
            b.clips.push(c);
        }
        for _ in 0..i.u16()? {
            let name = i.text()?;
            let mut takes = Vec::new();
            for _ in 0..i.u8()? {
                let t = Take { clip: i.u16()?, volume: i.f32()?, pitch: i.f32()?, weight: i.u8()? };
                if t.clip as usize >= b.clips.len() {
                    return Err(bad("a take is missing"));
                }
                takes.push(t);
            }
            b.events.insert(name, takes);
        }
        for _ in 0..i.u16()? {
            let (volume, pitch) = (i.f32()?, i.f32()?);
            let mut events: [String; 5] = Default::default();
            for e in &mut events {
                *e = i.text()?;
            }
            b.tones.push(Tone { volume, pitch, events });
        }
        for _ in 0..i.u16()? {
            let (name, tone) = (i.text()?, i.u16()?);
            if tone as usize >= b.tones.len() {
                return Err(bad("a block has no such sound"));
            }
            b.blocks.insert(name, tone);
        }
        Ok((b, 8 + len as u64))
    }
    /// One of an event's takes, by their weights.
    pub fn choose(&self, event: &str, random: &mut Random) -> Option<Take> {
        let takes = self.events.get(event)?;
        let all: i32 = takes.iter().map(|t| t.weight as i32).sum();
        let mut n = random.int(all.max(1));
        takes.iter().copied().find(|t| {
            n -= t.weight as i32;
            n < 0
        })
    }
}

// IMA ADPCM: every sample as a step from the one before, the steps growing and shrinking with the sound.
const STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796, 876,
    963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];
#[derive(Default)]
struct Coder {
    value: i32,
    step: i32,
}
impl Coder {
    fn next(&mut self, code: u8) -> i16 {
        let step = STEPS[self.step as usize];
        let by = (step >> 3) + (code as i32 >> 2 & 1) * step + (code as i32 >> 1 & 1) * (step >> 1) + (code as i32 & 1) * (step >> 2);
        self.value = (self.value + if code & 8 != 0 { -by } else { by }).clamp(-32768, 32767);
        self.step = (self.step + [-1, -1, -1, -1, 2, 4, 6, 8][code as usize & 7]).clamp(0, 88);
        self.value as i16
    }
}
pub fn squeeze(samples: &[i16]) -> Vec<u8> {
    let mut c = Coder::default();
    let mut codes = samples.iter().map(|&s| {
        let (off, step) = (s as i32 - c.value, STEPS[c.step as usize]);
        let code = (off.abs() * 4 / step).min(7) as u8 | if off < 0 { 8 } else { 0 };
        c.next(code);
        code
    });
    let mut out = Vec::with_capacity(samples.len().div_ceil(2));
    while let Some(low) = codes.next() {
        out.push(low | codes.next().unwrap_or(0) << 4);
    }
    out
}
///
/// Nothing if there is no room for it: better one sound less than no game.
pub fn unfold(bytes: &[u8], samples: usize) -> Option<Vec<i16>> {
    let mut c = Coder::default();
    let mut out = Vec::new();
    out.try_reserve_exact(samples).ok()?;
    out.extend(bytes.iter().flat_map(|b| [b & 15, b >> 4]).take(samples).map(|code| c.next(code)));
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_book_survives_the_file_and_chooses_by_weight() {
        let take = |clip, weight| Take { clip, volume: 0.5, pitch: 1.25, weight };
        let mut b = Book { clips: vec![Clip { at: 0, samples: 5, rate: 24000 }, Clip { at: 3, samples: 9, rate: 22050 }], ..Default::default() };
        b.events.insert("entity.cow.ambient".into(), vec![take(0, 9), take(1, 1)]);
        b.tones.push(Tone { volume: 1.0, pitch: 1.0, events: std::array::from_fn(|i| format!("block.stone.{i}")) });
        b.blocks.insert("stone".into(), 0);
        let mut file = b.encode();
        let start = file.len() as u64;
        file.extend([1, 2, 3]);
        assert_eq!(Book::read(&mut &file[..]).unwrap(), (b.clone(), start));
        assert!(Book::read(&mut &file[..40]).is_err());
        let mut r = Random::new(4);
        let rare = (0..1000).filter(|_| b.choose("entity.cow.ambient", &mut r).unwrap().clip == 1).count();
        assert!((60..150).contains(&rare), "{rare}");
        assert!(b.choose("entity.cow.none", &mut r).is_none());
    }
    #[test]
    fn four_bits_keep_a_sound_close() {
        let wave: Vec<i16> = (0..9001).map(|i| ((i as f32 * 0.11).sin() * 9000.0 + (i as f32 * 0.031).sin() * 7000.0) as i16).collect();
        let bytes = squeeze(&wave);
        assert_eq!(bytes.len(), 4501);
        let back = unfold(&bytes, wave.len()).unwrap();
        assert_eq!(back.len(), wave.len());
        // Once it has caught up with the wave.
        let (noise, sound) = wave.iter().zip(&back).skip(200).fold((0.0, 0.0), |a, (w, b)| (a.0 + (*w as f64 - *b as f64).powi(2), a.1 + (*w as f64).powi(2)));
        assert!(noise < sound / 1000.0, "{:.1} dB", 10.0 * (sound / noise).log10());
    }
}
