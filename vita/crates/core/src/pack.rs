//! `game.hvp`: looks taken from the player's own copy of the game by the converter. The console draws from it when it
//! is there, and from this project's own pictures when it is not.
use crate::format::{In, Out, bad};
use std::io;
use std::sync::OnceLock;

pub const MAGIC: [u8; 4] = *b"HVG1";

/// A rectangle on the sheet: left, top, width and height in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Patch(pub u16, pub u16, pub u16, pub u16);

/// A box of a mob, in 1/16 block; the mob looks along +z, y is up.
#[derive(Clone, Debug, PartialEq)]
pub struct Cube {
    pub from: [f32; 3],
    pub size: [f32; 3],
    pub grow: [f32; 3],
    /// Its net's corner on the mob's skin.
    pub uv: [u16; 2],
    pub mirror: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub name: String,
    /// An earlier part it hangs on.
    pub parent: Option<u8>,
    pub pivot: [f32; 3],
    /// Turns about x, y and z, in the sense of `models::Frame`.
    pub turn: [f32; 3],
    pub cubes: Vec<Cube>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    /// Where its skin lies on the sheet.
    pub skin: [u16; 2],
    /// Dyed, and gone when shorn.
    pub wool: bool,
    pub parts: Vec<Part>,
}

/// Pictures besides those of items, in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picture {
    Sun,
    Moon,
    Heart,
    HalfHeart,
    NoHeart,
    Air,
    White,
    Smoke,
    Flame,
    Love,
    Arrow,
    Crosshair,
    Bar,
    Chosen,
    /// The player's right arm, as its skin's net.
    Arm,
    Bow,
}
pub const PICTURES: usize = 16;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Pack {
    /// The sheet's side, and its RGBA pixels.
    pub size: u32,
    pub sheet: Vec<u8>,
    pub pictures: Vec<Patch>,
    pub cracks: Vec<Patch>,
    /// The item's name and picture, in the order of `items::Thing::all`.
    pub items: Vec<(String, Patch)>,
    /// Blocks that are held and shown as a flat picture, by name.
    pub flat: Vec<(String, Patch)>,
    /// For each species the layers of a grown one, then of a young one.
    pub mobs: Vec<[Vec<Layer>; 2]>,
    /// The font: 16×16 characters of 8×8 pixels, RGBA, and how far each moves the pen.
    pub font: Vec<u8>,
    pub widths: Vec<u8>,
}

static PACK: OnceLock<Pack> = OnceLock::new();
/// The pack in use, if any.
pub fn pack() -> Option<&'static Pack> {
    PACK.get()
}
/// Takes a pack into use. To be called before anything is drawn, once.
pub fn use_pack(p: Pack) {
    let _ = PACK.set(p);
}

impl Pack {
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::new());
        let patch = |o: &mut Out, p: &Patch| [p.0, p.1, p.2, p.3].iter().for_each(|&v| o.u16(v));
        o.u32(self.size);
        for list in [&self.pictures, &self.cracks] {
            o.u16(list.len() as u16);
            list.iter().for_each(|p| patch(&mut o, p));
        }
        for list in [&self.items, &self.flat] {
            o.u16(list.len() as u16);
            for (name, p) in list {
                o.text(name);
                patch(&mut o, p);
            }
        }
        o.u16(self.mobs.len() as u16);
        for layers in self.mobs.iter().flatten() {
            o.u8(layers.len() as u8);
            for l in layers {
                l.skin.iter().for_each(|&v| o.u16(v));
                o.u8(l.wool as u8);
                o.u8(l.parts.len() as u8);
                for p in &l.parts {
                    o.text(&p.name);
                    o.u8(p.parent.unwrap_or(255));
                    p.pivot.iter().chain(&p.turn).for_each(|&v| o.f32(v));
                    o.u8(p.cubes.len() as u8);
                    for c in &p.cubes {
                        c.from.iter().chain(&c.size).chain(&c.grow).for_each(|&v| o.f32(v));
                        c.uv.iter().for_each(|&v| o.u16(v));
                        o.u8(c.mirror as u8);
                    }
                }
            }
        }
        o.0.extend(&self.widths);
        o.0.extend(&self.font);
        o.0.extend(&self.sheet);
        let mut out = MAGIC.to_vec();
        out.extend(lz4_flex::block::compress_prepend_size(&o.0));
        out
    }
    pub fn decode(bytes: &[u8]) -> io::Result<Self> {
        let body = bytes.strip_prefix(&MAGIC).ok_or_else(|| bad("not a pack of this version"))?;
        if body.len() < 4 || u32::from_le_bytes(body[..4].try_into().unwrap()) > 32 << 20 {
            return Err(bad("pack too large"));
        }
        let raw = lz4_flex::block::decompress_size_prepended(body).map_err(|_| bad("damaged pack"))?;
        let mut i = In(&raw);
        let mut p = Pack { size: i.u32()?, ..Default::default() };
        if !p.size.is_power_of_two() || !(64..=2048).contains(&p.size) {
            return Err(bad("bad sheet"));
        }
        let size = p.size;
        let patch = move |i: &mut In| -> io::Result<Patch> {
            let p = Patch(i.u16()?, i.u16()?, i.u16()?, i.u16()?);
            if p.0 as u32 + p.2 as u32 > size || p.1 as u32 + p.3 as u32 > size { Err(bad("a picture lies outside the sheet")) } else { Ok(p) }
        };
        for _ in 0..i.u16()? {
            p.pictures.push(patch(&mut i)?);
        }
        for _ in 0..i.u16()? {
            p.cracks.push(patch(&mut i)?);
        }
        for list in [&mut p.items, &mut p.flat] {
            for _ in 0..i.u16()? {
                list.push((i.text()?, patch(&mut i)?));
            }
        }
        for _ in 0..i.u16()? {
            let mut both: [Vec<Layer>; 2] = Default::default();
            for layers in &mut both {
                for _ in 0..i.u8()? {
                    let mut l = Layer { skin: [i.u16()?, i.u16()?], wool: i.u8()? != 0, parts: Vec::new() };
                    for at in 0..i.u8()? {
                        let name = i.text()?;
                        let parent = Some(i.u8()?).filter(|&v| v != 255);
                        if parent.is_some_and(|v| v >= at) {
                            return Err(bad("bad mob"));
                        }
                        let three = |i: &mut In| -> io::Result<[f32; 3]> { Ok([i.f32()?, i.f32()?, i.f32()?]) };
                        let mut part = Part { name, parent, pivot: three(&mut i)?, turn: three(&mut i)?, cubes: Vec::new() };
                        for _ in 0..i.u8()? {
                            part.cubes.push(Cube { from: three(&mut i)?, size: three(&mut i)?, grow: three(&mut i)?, uv: [i.u16()?, i.u16()?], mirror: i.u8()? != 0 });
                        }
                        l.parts.push(part);
                    }
                    layers.push(l);
                }
            }
            p.mobs.push(both);
        }
        p.widths = i.take(256)?.to_vec();
        p.font = i.take(128 * 128 * 4)?.to_vec();
        p.sheet = i.take(size as usize * size as usize * 4)?.to_vec();
        let whole = p.pictures.len() == PICTURES && !p.cracks.is_empty() && p.items.len() == crate::items::Thing::all().count() && p.mobs.len() == crate::mobs::Species::ALL.len();
        if whole { Ok(p) } else { Err(bad("made for another version of Horizon Vita; prepare it again")) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_pack_reads_back_as_written_and_a_wrong_one_is_refused() {
        let part = Part { name: "head".into(), parent: Some(0), pivot: [1.0, 2.0, 3.0], turn: [0.5, 0.0, -0.5], cubes: vec![Cube { from: [-4.0, 0.0, 1.5], size: [8.0; 3], grow: [0.25; 3], uv: [16, 8], mirror: true }] };
        let layer = Layer { skin: [64, 0], wool: true, parts: vec![Part { parent: None, ..part.clone() }, part] };
        let p = Pack {
            size: 64,
            sheet: vec![9; 64 * 64 * 4],
            pictures: vec![Patch(1, 2, 3, 4); PICTURES],
            cracks: vec![Patch(0, 0, 16, 16); 10],
            items: crate::items::Thing::all().map(|t| (t.name(), Patch(0, 0, 16, 16))).collect(),
            flat: vec![("torch".into(), Patch(16, 0, 16, 16))],
            mobs: vec![[vec![layer.clone()], vec![layer.clone(), layer]]; crate::mobs::Species::ALL.len()],
            font: vec![3; 128 * 128 * 4],
            widths: vec![6; 256],
        };
        let bytes = p.encode();
        assert_eq!(Pack::decode(&bytes).unwrap(), p);
        assert!(Pack::decode(&bytes[..bytes.len() / 2]).is_err() && Pack::decode(b"HVG0").is_err());
        let short = Pack { items: Vec::new(), ..p.clone() };
        assert!(Pack::decode(&short.encode()).is_err());
        let outside = Pack { cracks: vec![Patch(60, 0, 16, 16)], ..p };
        assert!(Pack::decode(&outside.encode()).is_err());
    }
}
