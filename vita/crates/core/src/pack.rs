//! `game.hvp`: looks taken from the player's own copy of the game by the converter. The console draws from it when it
//! is there, and from this project's own pictures when it is not.
use crate::format::{In, Out, bad};
use crate::loot::{self, Pool};
use std::collections::HashMap;
use std::io;
use std::sync::OnceLock;

pub const MAGIC: [u8; 4] = *b"HVG4";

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

/// What the game says of a block, by its name.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Fact {
    pub name: String,
    /// Below zero: it cannot be broken.
    pub hardness: f32,
    pub needs_tool: bool,
    /// Which tool digs it, as `blocks::Tool`, and how good that must be.
    pub tool: u8,
    pub tier: u8,
    pub loot: Vec<Pool>,
}
/// A recipe as it is written: the cells are places in `Pack::sets`.
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    pub wide: u8,
    pub high: u8,
    pub cells: Vec<u16>,
    pub makes: String,
    pub count: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cook {
    Furnace,
    Blast,
    Smoker,
    Stonecutter,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Cooking {
    pub kind: Cook,
    pub from: u16,
    pub makes: String,
    pub count: u8,
    pub ticks: u16,
    /// Its experience.
    pub worth: f32,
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
    Food,
    HalfFood,
    NoFood,
    Armor,
    HalfArmor,
    NoArmor,
    /// The screens of the inventory, the crafting table, a chest, the furnace and the stonecutter.
    Bag,
    Table,
    Chest,
    Furnace,
    Cutter,
    /// The furnace's flame and arrow.
    Lit,
    Done,
    /// The player's front, 16 by 32.
    Me,
    /// Empty armour places, from head to feet.
    Helmet,
    Chestplate,
    Leggings,
    Boots,
    /// The bow as it is drawn, further and further.
    Drawn,
    Further,
    Furthest,
    /// The screen of two chests that stand together.
    Large,
    /// The bar of experience, empty and full, and the orbs that bring it, four by four sizes.
    Bar0,
    Bar1,
    Orbs,
    /// Falling rain and snow, sixteen blocks high.
    Rain,
    Snow,
}
pub const PICTURES: usize = 43;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Pack {
    /// How items are seen, for those that differ from [`View::usual`].
    pub views: Vec<(String, [View; 3])>,
    /// The sheet's side, and its RGBA pixels.
    pub size: u32,
    pub sheet: Vec<u8>,
    pub pictures: Vec<Patch>,
    pub cracks: Vec<Patch>,
    /// Everything that is no block: name and picture.
    pub items: Vec<(String, Patch)>,
    /// Blocks that are held and shown as a flat picture, by name.
    pub flat: Vec<(String, Patch)>,
    /// For each species the layers of a grown one, then of a young one.
    pub mobs: Vec<[Vec<Layer>; 2]>,
    pub facts: Vec<Fact>,
    /// Items that will do for one another.
    pub sets: Vec<Vec<String>>,
    pub recipes: Vec<Written>,
    pub cooking: Vec<Cooking>,
    /// What each species leaves.
    pub spoils: Vec<Vec<Pool>>,
    /// What lies in the chests of buildings, by the name of the table.
    pub chests: Vec<(String, Vec<Pool>)>,
    /// The font: 16×16 characters of 8×8 pixels, RGBA, and how far each moves the pen.
    pub font: Vec<u8>,
    pub widths: Vec<u8>,
}

/// How an item's model is laid: turned, moved by sixteenths of a block, and sized (`ItemTransform`).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct View {
    pub turn: [f32; 3],
    pub at: [f32; 3],
    pub size: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    Screen,
    Hand,
    Ground,
}
impl View {
    pub const fn usual(place: Where, block: bool) -> Self {
        let (turn, at, size) = match (place, block) {
            (Where::Screen, true) => ([30.0, 225.0, 0.0], [0.0; 3], 0.625),
            (Where::Screen, false) => ([0.0; 3], [0.0; 3], 1.0),
            (Where::Hand, true) => ([0.0, 45.0, 0.0], [0.0; 3], 0.4),
            (Where::Hand, false) => ([0.0, -90.0, 25.0], [1.13, 3.2, 1.13], 0.68),
            (Where::Ground, true) => ([0.0; 3], [0.0, 3.0, 0.0], 0.25),
            (Where::Ground, false) => ([0.0; 3], [0.0, 2.0, 0.0], 0.5),
        };
        Self { turn, at, size }
    }
    /// How the item called `name` is seen there; `block` when it has a model of its own shape.
    pub fn of(name: &str, place: Where, block: bool) -> Self {
        static VIEWS: OnceLock<HashMap<&str, [View; 3]>> = OnceLock::new();
        let all = VIEWS.get_or_init(|| pack().map_or_else(HashMap::new, |p| p.views.iter().map(|v| (v.0.as_str(), v.1)).collect()));
        all.get(name).map_or(Self::usual(place, block), |v| v[place as usize])
    }
    pub fn all(&self) -> crate::math::Mat4 {
        use crate::math::{chain, moved, sized, turned};
        chain(&[moved(self.at.map(|v| v / 16.0)), turned(0, self.turn[0]), turned(1, self.turn[1]), turned(2, self.turn[2]), sized([self.size; 3])])
    }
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
        o.u16(self.views.len() as u16);
        for (name, all) in &self.views {
            o.text(name);
            all.iter().flat_map(|v| v.turn.into_iter().chain(v.at).chain([v.size])).for_each(|v| o.f32(v));
        }
        o.u16(self.facts.len() as u16);
        for f in &self.facts {
            o.text(&f.name);
            o.f32(f.hardness);
            [f.needs_tool as u8, f.tool, f.tier].iter().for_each(|&v| o.u8(v));
            loot::write(&f.loot, &mut o);
        }
        o.u16(self.sets.len() as u16);
        for s in &self.sets {
            o.u16(s.len() as u16);
            s.iter().for_each(|n| o.text(n));
        }
        o.u16(self.recipes.len() as u16);
        for r in &self.recipes {
            [r.wide, r.high, r.cells.len() as u8, r.count].iter().for_each(|&v| o.u8(v));
            r.cells.iter().for_each(|&c| o.u16(c));
            o.text(&r.makes);
        }
        o.u16(self.cooking.len() as u16);
        for c in &self.cooking {
            o.u8(c.kind as u8);
            o.u8(c.count);
            o.u16(c.from);
            o.u16(c.ticks);
            o.f32(c.worth);
            o.text(&c.makes);
        }
        o.u8(self.spoils.len() as u8);
        self.spoils.iter().for_each(|s| loot::write(s, &mut o));
        o.u16(self.chests.len() as u16);
        for (name, pools) in &self.chests {
            o.text(name);
            loot::write(pools, &mut o);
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
        for _ in 0..i.u16()? {
            let name = i.text()?;
            let mut v = [View::default(); 3];
            for v in &mut v {
                v.turn = [i.f32()?, i.f32()?, i.f32()?];
                v.at = [i.f32()?, i.f32()?, i.f32()?];
                v.size = i.f32()?;
            }
            p.views.push((name, v));
        }
        for _ in 0..i.u16()? {
            p.facts.push(Fact { name: i.text()?, hardness: i.f32()?, needs_tool: i.u8()? != 0, tool: i.u8()?, tier: i.u8()?, loot: loot::read(&mut i)? });
        }
        for _ in 0..i.u16()? {
            p.sets.push((0..i.u16()?).map(|_| i.text()).collect::<io::Result<_>>()?);
        }
        for _ in 0..i.u16()? {
            let [wide, high, n, count] = [i.u8()?, i.u8()?, i.u8()?, i.u8()?];
            let cells = (0..n).map(|_| i.u16()).collect::<io::Result<Vec<_>>>()?;
            if high != 0 && wide as usize * high as usize != cells.len() || cells.is_empty() {
                return Err(bad("bad recipe"));
            }
            p.recipes.push(Written { wide, high, cells, makes: i.text()?, count });
        }
        for _ in 0..i.u16()? {
            let kind = *[Cook::Furnace, Cook::Blast, Cook::Smoker, Cook::Stonecutter].get(i.u8()? as usize).ok_or_else(|| bad("bad recipe"))?;
            p.cooking.push(Cooking { kind, count: i.u8()?, from: i.u16()?, ticks: i.u16()?.max(1), worth: i.f32()?.clamp(0.0, 100.0), makes: i.text()? });
        }
        for _ in 0..i.u8()? {
            p.spoils.push(loot::read(&mut i)?);
        }
        for _ in 0..i.u16()? {
            p.chests.push((i.text()?, loot::read(&mut i)?));
        }
        p.widths = i.take(256)?.to_vec();
        p.font = i.take(128 * 128 * 4)?.to_vec();
        p.sheet = i.take(size as usize * size as usize * 4)?.to_vec();
        let whole = p.pictures.len() == PICTURES && !p.cracks.is_empty() && !p.items.is_empty() && p.mobs.len() == crate::mobs::Species::ALL.len() && p.spoils.len() == p.mobs.len();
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
            items: vec![("stick".into(), Patch(0, 0, 16, 16))],
            views: vec![("stick".into(), [View::usual(Where::Screen, true), View::default(), View::usual(Where::Ground, false)])],
            facts: vec![Fact { name: "stone".into(), hardness: 1.5, needs_tool: true, tool: 1, tier: 0, loot: vec![] }],
            sets: vec![vec!["stick".into(), "bone".into()]],
            recipes: vec![Written { wide: 1, high: 2, cells: vec![0, 0xffff], makes: "stone".into(), count: 3 }],
            cooking: vec![Cooking { kind: Cook::Smoker, from: 0, makes: "stone".into(), count: 1, ticks: 100, worth: 0.5 }],
            spoils: vec![vec![]; crate::mobs::Species::ALL.len()],
            chests: vec![("chests/igloo".into(), vec![])],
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
