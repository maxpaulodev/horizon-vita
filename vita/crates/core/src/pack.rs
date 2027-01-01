//! `game.hvp`: looks taken from the player's own copy of the game by the converter. The console draws from it when it
//! is there, and from this project's own pictures when it is not.
use crate::format::{In, Out, bad};
use crate::loot::{self, Pool};
use std::collections::HashMap;
use std::io;
use std::sync::{Mutex, OnceLock};

pub const MAGIC: [u8; 4] = *b"HVG8";

/// A rectangle on the sheet: left, top, width and height in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Patch(pub u16, pub u16, pub u16, pub u16);

/// A side of a box: its corners by the bits 1, 2 and 4 for the far end of x, y and z, where each lies on the skin in
/// 1/16 pixel, and the way it looks: down, up, north, south, west or east in the model's own space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    pub corners: [u8; 4],
    pub uv: [[u16; 2]; 4],
    pub dir: u8,
}
/// A box of a mob, in 1/16 block, y down and the front toward -z, as the game has its models.
#[derive(Clone, Debug, PartialEq)]
pub struct Cube {
    pub lo: [f32; 3],
    pub hi: [f32; 3],
    pub faces: Vec<Face>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// Its name, as `anim::key` has it.
    pub key: u32,
    /// An earlier part it hangs on.
    pub parent: Option<u8>,
    pub pose: crate::anim::Pose,
    pub cubes: Vec<Cube>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub key: u32,
    pub parts: Vec<Part>,
}
/// A motion of the game's `AnimationDefinition`s.
#[derive(Clone, Debug, PartialEq)]
pub struct Motion {
    pub key: u32,
    /// Seconds.
    pub length: f32,
    pub looping: bool,
    pub channels: Vec<Channel>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Channel {
    pub part: u32,
    /// What it changes: 0 the place, 1 the turn, 2 the size.
    pub what: u8,
    pub frames: Vec<Still>,
}
/// A moment of a channel: what it comes to and what it goes on from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Still {
    pub time: f32,
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub smooth: bool,
}

/// What the game says of a block, by its name.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Fact {
    pub name: String,
    /// Below zero: it cannot be broken.
    pub hardness: f32,
    /// How well it stands an explosion.
    pub resists: f32,
    pub needs_tool: bool,
    /// Which tool digs it, as `blocks::Tool`, and how good that must be.
    pub tool: u8,
    pub tier: u8,
    pub loot: Vec<Pool>,
}
/// A trade as it is written: who and at which level, as `deals::Deal` has it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Bargain {
    pub who: u8,
    pub level: u8,
    pub homes: u8,
    pub wants: (String, u8),
    pub also: Option<(String, u8)>,
    pub gives: (String, u8),
    pub uses: u8,
    pub worth: u8,
    pub discount: f32,
    /// What is done to what he gives.
    pub changes: Vec<(crate::loot::When, crate::loot::Change)>,
}
/// A recipe as it is written: the cells are places in `Pack::sets`.
#[derive(Clone, Debug, PartialEq)]
pub struct Written {
    pub wide: u8,
    pub high: u8,
    pub cells: Vec<u16>,
    pub makes: String,
    pub count: u8,
    /// Its tab in the recipe book: tools, building, all kinds of things, redstone.
    pub page: u8,
    /// Those of one group share a button there.
    pub group: String,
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
    /// The screen of trades, its arrows, whole and crossed, and the bar of what a villager has learned.
    Market,
    Deal,
    NoDeal,
    Skill0,
    Skill1,
    /// The screens of dispensers and of hoppers.
    Nine,
    Five,
}
pub const PICTURES: usize = 50;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Pack {
    /// How items are seen, for those that differ from [`View::usual`].
    pub views: Vec<(String, [View; PLACES])>,
    /// The sheet's width and height, and its RGBA pixels.
    pub size: [u32; 2],
    pub sheet: Vec<u8>,
    pub pictures: Vec<Patch>,
    pub cracks: Vec<Patch>,
    /// Everything that is no block: name and picture.
    pub items: Vec<(String, Patch)>,
    /// Blocks that are held and shown as a flat picture, by name.
    pub flat: Vec<(String, Patch)>,
    /// All that is asked for by the game's own name for its picture.
    pub named: Vec<(String, Patch)>,
    /// What mobs are made of and wear, each in the order of its key.
    pub models: Vec<Model>,
    pub skins: Vec<(u32, Patch)>,
    pub motions: Vec<Motion>,
    /// Which mobs appear in each biome.
    pub biomes: Vec<Biome>,
    pub facts: Vec<Fact>,
    /// Items that will do for one another.
    pub sets: Vec<Vec<String>>,
    pub recipes: Vec<Written>,
    pub cooking: Vec<Cooking>,
    /// What each species leaves.
    pub spoils: Vec<Vec<Pool>>,
    /// The game's own list of all there is, a tab at a time: what it is called, the item it shows, and its items, each
    /// with what is written on it after a bar.
    pub tabs: Vec<(String, String, Vec<String>)>,
    /// What lies in the chests of buildings, by the name of the table.
    pub chests: Vec<(String, Vec<Pool>)>,
    /// The pictures of each kind of particle, in the order of `Bit::ALL`.
    pub bits: Vec<Vec<Patch>>,
    pub bargains: Vec<Bargain>,
    /// How many of a level each has: who, level, number.
    pub counts: Vec<(u8, u8, u8)>,
    /// What `wares` reads: a line for each item and each enchantment.
    pub wares: String,
    /// By the state's number the colour a map shows it in, and these colours; 0 is none.
    pub tints: Vec<u8>,
    pub colors: Vec<u32>,
    /// The font: 16×16 characters of 8×8 pixels, RGBA, and how far each moves the pen.
    pub font: Vec<u8>,
    pub widths: Vec<u8>,
}

/// Who appears in a biome: species, weight, and the least and the most at once.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Biome {
    pub name: String,
    pub list: Vec<(u8, u16, u8, u8)>,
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
    /// In the right and in the left hand of somebody else.
    Third,
    ThirdLeft,
}
pub const PLACES: usize = 5;
impl View {
    pub const fn usual(place: Where, block: bool) -> Self {
        let (turn, at, size) = match (place, block) {
            (Where::Screen, true) => ([30.0, 225.0, 0.0], [0.0; 3], 0.625),
            (Where::Screen, false) => ([0.0; 3], [0.0; 3], 1.0),
            (Where::Hand, true) => ([0.0, 45.0, 0.0], [0.0; 3], 0.4),
            (Where::Hand, false) => ([0.0, -90.0, 25.0], [1.13, 3.2, 1.13], 0.68),
            (Where::Ground, true) => ([0.0; 3], [0.0, 3.0, 0.0], 0.25),
            (Where::Ground, false) => ([0.0; 3], [0.0, 2.0, 0.0], 0.5),
            (Where::Third, true) => ([75.0, 45.0, 0.0], [0.0, 2.5, 0.0], 0.375),
            (Where::ThirdLeft, true) => ([75.0, -45.0, 0.0], [0.0, 2.5, 0.0], 0.375),
            (Where::Third | Where::ThirdLeft, false) => ([0.0; 3], [0.0, 3.0, 1.0], 0.55),
        };
        Self { turn, at, size }
    }
    /// How the item called `name` is seen there; `block` when it has a model of its own shape.
    pub fn of(name: &str, place: Where, block: bool) -> Self {
        static VIEWS: OnceLock<HashMap<&str, [View; PLACES]>> = OnceLock::new();
        let all = VIEWS.get_or_init(|| pack().map_or_else(HashMap::new, |p| p.views.iter().map(|v| (v.0.as_str(), v.1)).collect()));
        all.get(name).map_or(Self::usual(place, block), |v| v[place as usize])
    }
    pub fn all(&self) -> crate::math::Mat4 {
        use crate::math::{chain, moved, sized, turned};
        chain(&[moved(self.at.map(|v| v / 16.0)), turned(0, self.turn[0]), turned(1, self.turn[1]), turned(2, self.turn[2]), sized([self.size; 3])])
    }
}

static PACK: OnceLock<Pack> = OnceLock::new();
/// Its sheet until the GPU has it, and after that only which of the pixels there is something at, a bit each.
static SHEET: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static SOLID: OnceLock<Vec<u8>> = OnceLock::new();
/// The pack in use, if any.
pub fn pack() -> Option<&'static Pack> {
    PACK.get()
}
/// Takes a pack into use. To be called before anything is drawn, once.
pub fn use_pack(mut p: Pack) {
    let sheet = std::mem::take(&mut p.sheet);
    let bits = |px: &[u8]| px.as_chunks::<4>().0.iter().enumerate().fold(0, |b, (i, p)| b | ((p[3] > SEEN) as u8) << i);
    if PACK.set(p).is_ok() {
        let _ = SOLID.set(sheet.chunks(32).map(bits).collect());
        *SHEET.lock().unwrap_or_else(|e| e.into_inner()) = sheet;
    }
}
/// Gives the sheet away, once: it is large, and nobody else needs its colours.
pub fn take_sheet() -> Vec<u8> {
    std::mem::take(&mut SHEET.lock().unwrap_or_else(|e| e.into_inner()))
}
/// Whether there is something at a pixel of the sheet, by its place in it.
pub fn solid(at: usize) -> bool {
    SOLID.get().and_then(|s| s.get(at / 8)).is_some_and(|b| b >> (at % 8) & 1 != 0)
}
/// The least alpha that counts as something.
pub const SEEN: u8 = 25;

impl Pack {
    pub fn model(&self, key: u32) -> Option<&Model> {
        self.models.binary_search_by_key(&key, |m| m.key).ok().map(|i| &self.models[i])
    }
    pub fn skin(&self, key: u32) -> Option<Patch> {
        self.skins.binary_search_by_key(&key, |s| s.0).ok().map(|i| self.skins[i].1)
    }
    pub fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::new());
        let patch = |o: &mut Out, p: &Patch| [p.0, p.1, p.2, p.3].iter().for_each(|&v| o.u16(v));
        self.size.iter().for_each(|&v| o.u32(v));
        for list in [&self.pictures, &self.cracks] {
            o.u16(list.len() as u16);
            list.iter().for_each(|p| patch(&mut o, p));
        }
        for list in [&self.items, &self.flat, &self.named] {
            o.u16(list.len() as u16);
            for (name, p) in list {
                o.text(name);
                patch(&mut o, p);
            }
        }
        o.u16(self.models.len() as u16);
        for m in &self.models {
            o.u32(m.key);
            o.u8(m.parts.len() as u8);
            for p in &m.parts {
                o.u32(p.key);
                o.u8(p.parent.unwrap_or(255));
                p.pose.iter().for_each(|&v| o.f32(v));
                o.u8(p.cubes.len() as u8);
                for c in &p.cubes {
                    c.lo.iter().chain(&c.hi).for_each(|&v| o.f32(v));
                    o.u8(c.faces.len() as u8);
                    for f in &c.faces {
                        o.u8(f.dir);
                        f.corners.iter().for_each(|&v| o.u8(v));
                        f.uv.iter().flatten().for_each(|&v| o.u16(v));
                    }
                }
            }
        }
        o.u16(self.skins.len() as u16);
        for (key, p) in &self.skins {
            o.u32(*key);
            patch(&mut o, p);
        }
        o.u16(self.motions.len() as u16);
        for m in &self.motions {
            o.u32(m.key);
            o.f32(m.length);
            o.u8(m.looping as u8);
            o.u8(m.channels.len() as u8);
            for c in &m.channels {
                o.u32(c.part);
                o.u8(c.what);
                o.u8(c.frames.len() as u8);
                for f in &c.frames {
                    o.f32(f.time);
                    f.from.iter().chain(&f.to).for_each(|&v| o.f32(v));
                    o.u8(f.smooth as u8);
                }
            }
        }
        o.u16(self.biomes.len() as u16);
        for b in &self.biomes {
            o.text(&b.name);
            o.u8(b.list.len() as u8);
            for &(s, weight, least, most) in &b.list {
                o.u8(s);
                o.u16(weight);
                o.u8(least);
                o.u8(most);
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
            o.f32(f.resists);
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
            [r.wide, r.high, r.cells.len() as u8, r.count, r.page].iter().for_each(|&v| o.u8(v));
            r.cells.iter().for_each(|&c| o.u16(c));
            o.text(&r.makes);
            o.text(&r.group);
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
        o.u8(self.tabs.len() as u8);
        for (name, icon, items) in &self.tabs {
            o.text(name);
            o.text(icon);
            o.u16(items.len() as u16);
            items.iter().for_each(|n| o.text(n));
        }
        o.u8(self.bits.len() as u8);
        for all in &self.bits {
            o.u8(all.len() as u8);
            all.iter().for_each(|p| patch(&mut o, p));
        }
        o.u16(self.bargains.len() as u16);
        for b in &self.bargains {
            [b.who, b.level, b.homes, b.uses, b.worth, b.wants.1, b.gives.1, b.also.as_ref().map_or(0, |a| a.1)].iter().for_each(|&v| o.u8(v));
            o.f32(b.discount);
            o.text(&b.wants.0);
            o.text(&b.gives.0);
            o.text(b.also.as_ref().map_or("", |a| &a.0));
            loot::write_changes(&b.changes, &mut o);
        }
        o.u8(self.counts.len() as u8);
        self.counts.iter().for_each(|c| [c.0, c.1, c.2].iter().for_each(|&v| o.u8(v)));
        o.u32(self.wares.len() as u32);
        o.0.extend(self.wares.as_bytes());
        o.u32(self.tints.len() as u32);
        o.0.extend(&self.tints);
        o.u8(self.colors.len() as u8);
        self.colors.iter().for_each(|&c| o.u32(c));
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
        let mut p = Pack { size: [i.u32()?, i.u32()?], ..Default::default() };
        if p.size.iter().any(|s| !s.is_power_of_two() || !(64..=2048).contains(s)) {
            return Err(bad("bad sheet"));
        }
        let size = p.size;
        let patch = move |i: &mut In| -> io::Result<Patch> {
            let p = Patch(i.u16()?, i.u16()?, i.u16()?, i.u16()?);
            if p.0 as u32 + p.2 as u32 > size[0] || p.1 as u32 + p.3 as u32 > size[1] { Err(bad("a picture lies outside the sheet")) } else { Ok(p) }
        };
        for _ in 0..i.u16()? {
            p.pictures.push(patch(&mut i)?);
        }
        for _ in 0..i.u16()? {
            p.cracks.push(patch(&mut i)?);
        }
        for list in [&mut p.items, &mut p.flat, &mut p.named] {
            for _ in 0..i.u16()? {
                list.push((i.text()?, patch(&mut i)?));
            }
        }
        fn three(i: &mut In) -> io::Result<[f32; 3]> {
            Ok([i.f32()?, i.f32()?, i.f32()?])
        }
        for _ in 0..i.u16()? {
            let mut m = Model { key: i.u32()?, parts: Vec::new() };
            for at in 0..i.u8()? {
                let key = i.u32()?;
                let parent = Some(i.u8()?).filter(|&v| v != 255);
                if parent.is_some_and(|v| v >= at) || at >= 128 {
                    return Err(bad("bad mob"));
                }
                let (a, b, c) = (three(&mut i)?, three(&mut i)?, three(&mut i)?);
                let mut part = Part { key, parent, pose: std::array::from_fn(|i| [a, b, c][i / 3][i % 3]), cubes: Vec::new() };
                for _ in 0..i.u8()? {
                    let mut cube = Cube { lo: three(&mut i)?, hi: three(&mut i)?, faces: Vec::new() };
                    for _ in 0..i.u8()? {
                        let mut f = Face { dir: i.u8()?, corners: i.take(4)?.try_into().unwrap(), uv: [[0; 2]; 4] };
                        for v in f.uv.iter_mut().flatten() {
                            *v = i.u16()?;
                        }
                        if f.dir > 5 || f.corners.iter().any(|&c| c > 7) {
                            return Err(bad("bad mob"));
                        }
                        cube.faces.push(f);
                    }
                    part.cubes.push(cube);
                }
                m.parts.push(part);
            }
            p.models.push(m);
        }
        for _ in 0..i.u16()? {
            p.skins.push((i.u32()?, patch(&mut i)?));
        }
        for _ in 0..i.u16()? {
            let mut m = Motion { key: i.u32()?, length: i.f32()?, looping: i.u8()? != 0, channels: Vec::new() };
            for _ in 0..i.u8()? {
                let mut c = Channel { part: i.u32()?, what: i.u8()?, frames: Vec::new() };
                for _ in 0..i.u8()? {
                    c.frames.push(Still { time: i.f32()?, from: three(&mut i)?, to: three(&mut i)?, smooth: i.u8()? != 0 });
                }
                if c.what > 2 || c.frames.is_empty() {
                    return Err(bad("bad motion"));
                }
                m.channels.push(c);
            }
            p.motions.push(m);
        }
        for _ in 0..i.u16()? {
            let mut b = Biome { name: i.text()?, list: Vec::new() };
            for _ in 0..i.u8()? {
                b.list.push((i.u8()?, i.u16()?, i.u8()?, i.u8()?));
            }
            if b.list.iter().any(|m| m.0 as usize >= crate::mobs::Species::ALL.len()) {
                return Err(bad("bad biome"));
            }
            p.biomes.push(b);
        }
        for _ in 0..i.u16()? {
            let name = i.text()?;
            let mut v = [View::default(); PLACES];
            for v in &mut v {
                v.turn = [i.f32()?, i.f32()?, i.f32()?];
                v.at = [i.f32()?, i.f32()?, i.f32()?];
                v.size = i.f32()?;
            }
            p.views.push((name, v));
        }
        for _ in 0..i.u16()? {
            p.facts.push(Fact { name: i.text()?, hardness: i.f32()?, resists: i.f32()?, needs_tool: i.u8()? != 0, tool: i.u8()?, tier: i.u8()?, loot: loot::read(&mut i)? });
        }
        for _ in 0..i.u16()? {
            p.sets.push((0..i.u16()?).map(|_| i.text()).collect::<io::Result<_>>()?);
        }
        for _ in 0..i.u16()? {
            let [wide, high, n, count, page] = [i.u8()?, i.u8()?, i.u8()?, i.u8()?, i.u8()?];
            let cells = (0..n).map(|_| i.u16()).collect::<io::Result<Vec<_>>>()?;
            if high != 0 && wide as usize * high as usize != cells.len() || cells.is_empty() {
                return Err(bad("bad recipe"));
            }
            p.recipes.push(Written { wide, high, cells, makes: i.text()?, count, page, group: i.text()? });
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
        for _ in 0..i.u8()? {
            let (name, icon) = (i.text()?, i.text()?);
            p.tabs.push((name, icon, (0..i.u16()?).map(|_| i.text()).collect::<io::Result<_>>()?));
        }
        for _ in 0..i.u8()? {
            let n = i.u8()?;
            p.bits.push((0..n).map(|_| patch(&mut i)).collect::<io::Result<_>>()?);
        }
        for _ in 0..i.u16()? {
            let n: [u8; 8] = i.take(8)?.try_into().unwrap();
            let discount = i.f32()?.clamp(0.0, 1.0);
            let (wants, gives, also) = (i.text()?, i.text()?, i.text()?);
            let changes = loot::read_changes(&mut i)?;
            p.bargains.push(Bargain { who: n[0], level: n[1], homes: n[2], uses: n[3], worth: n[4], wants: (wants, n[5]), gives: (gives, n[6]), also: (n[7] > 0).then_some((also, n[7])), discount, changes });
        }
        for _ in 0..i.u8()? {
            p.counts.push((i.u8()?, i.u8()?, i.u8()?));
        }
        let n = i.u32()? as usize;
        p.wares = String::from_utf8(i.take(n)?.to_vec()).map_err(|_| bad("damaged pack"))?;
        let n = i.u32()? as usize;
        p.tints = i.take(n)?.to_vec();
        for _ in 0..i.u8()? {
            p.colors.push(i.u32()?);
        }
        p.widths = i.take(256)?.to_vec();
        p.font = i.take(128 * 128 * 4)?.to_vec();
        p.sheet = i.take(size[0] as usize * size[1] as usize * 4)?.to_vec();
        let whole = p.pictures.len() == PICTURES && !p.cracks.is_empty() && !p.items.is_empty() && p.spoils.len() == crate::mobs::Species::ALL.len();
        if whole { Ok(p) } else { Err(bad("made for another version of Horizon Vita; prepare it again")) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_pack_reads_back_as_written_and_a_wrong_one_is_refused() {
        let face = Face { corners: [0, 1, 3, 2], uv: [[0, 16], [32, 16], [32, 48], [0, 48]], dir: 2 };
        let part = Part { key: 7, parent: Some(0), pose: [1.0, 2.0, 3.0, 0.5, 0.0, -0.5, 1.0, 1.0, 1.0], cubes: vec![Cube { lo: [-4.0, 0.0, 1.5], hi: [8.0; 3], faces: vec![face; 6] }] };
        let model = Model { key: 5, parts: vec![Part { parent: None, ..part.clone() }, part] };
        let still = Still { time: 0.5, from: [1.0; 3], to: [2.0; 3], smooth: true };
        let p = Pack {
            size: [128, 64],
            sheet: vec![9; 128 * 64 * 4],
            pictures: vec![Patch(1, 2, 3, 4); PICTURES],
            cracks: vec![Patch(0, 0, 16, 16); 10],
            items: vec![("stick".into(), Patch(0, 0, 16, 16))],
            views: vec![("stick".into(), [View::usual(Where::Screen, true), View::default(), View::usual(Where::Ground, false), View::usual(Where::Third, false), View::default()])],
            facts: vec![Fact { name: "stone".into(), hardness: 1.5, resists: 6.0, needs_tool: true, tool: 1, tier: 0, loot: vec![] }],
            sets: vec![vec!["stick".into(), "bone".into()]],
            recipes: vec![Written { wide: 1, high: 2, cells: vec![0, 0xffff], makes: "stone".into(), count: 3, page: 2, group: "stones".into() }],
            cooking: vec![Cooking { kind: Cook::Smoker, from: 0, makes: "stone".into(), count: 1, ticks: 100, worth: 0.5 }],
            spoils: vec![vec![]; crate::mobs::Species::ALL.len()],
            chests: vec![("chests/igloo".into(), vec![])],
            tabs: vec![("Food".into(), "apple".into(), vec!["apple".into(), "potion|p=water".into()])],
            bits: vec![vec![Patch(0, 0, 8, 8), Patch(8, 0, 8, 8)], vec![]],
            bargains: vec![Bargain { who: 5, level: 1, homes: 3, wants: ("wheat".into(), 20), also: Some(("stick".into(), 1)), gives: ("emerald".into(), 1), uses: 16, worth: 2, discount: 0.05, changes: vec![(crate::loot::When::Always, crate::loot::Change::Potions(vec![1, 2]))] }],
            counts: vec![(5, 1, 2)],
            wares: "i stick m=64\n".into(),
            tints: vec![0, 1],
            colors: vec![0, 0x707070],
            flat: vec![("torch".into(), Patch(16, 0, 16, 16))],
            named: vec![("mob_effect/speed".into(), Patch(16, 0, 16, 16))],
            models: vec![model],
            skins: vec![(9, Patch(0, 0, 64, 32))],
            motions: vec![Motion { key: 3, length: 1.5, looping: true, channels: vec![Channel { part: 7, what: 2, frames: vec![still] }] }],
            biomes: vec![Biome { name: "swamp".into(), list: vec![(2, 100, 1, 4)] }],
            font: vec![3; 128 * 128 * 4],
            widths: vec![6; 256],
        };
        let bytes = p.encode();
        assert_eq!(Pack::decode(&bytes).unwrap(), p);
        assert!(Pack::decode(&bytes[..bytes.len() / 2]).is_err() && Pack::decode(b"HVG0").is_err());
        let short = Pack { items: Vec::new(), ..p.clone() };
        assert!(Pack::decode(&short.encode()).is_err());
        let outside = Pack { cracks: vec![Patch(120, 0, 16, 16)], ..p };
        assert!(Pack::decode(&outside.encode()).is_err());
    }
}
