//! `world.hvw`: a world prepared on a PC for the Vita. One file holds the atlas, the block models and the columns.
//! Columns are LZ4 blocks found through an index, so the console reads one with a single seek.
use std::collections::{HashMap, HashSet};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::sync::{Arc, Mutex, OnceLock};

pub const MAGIC: [u8; 4] = *b"HVW4";
/// Up to 0.7 each state had its own quads, and only those of the land were there.
const OWN_QUADS: [u8; 4] = *b"HVW3";
/// Up to 0.4 the atlas was written as it is.
const RAW_ATLAS: [u8; 4] = *b"HVW2";
/// Blocks along a section's edge.
pub const S: usize = 16;
pub const SECTION: usize = S * S * S;
/// Model and vertex positions are in 1/32 block.
pub const UNITS: i16 = 32;
/// An atlas cell: a 16×16 texture with 8 pixels of itself repeated around it, so three mip levels don't bleed.
pub const CELL: usize = 32;
pub const GUTTER: usize = 8;

/// The state hides whatever is behind it.
pub const OPAQUE: u16 = 1;
/// Drawn with an alpha test.
pub const CUTOUT: u16 = 2;
/// Blended, after everything else.
pub const TRANSLUCENT: u16 = 4;
/// A liquid. Its first six quads are the liquid's own faces, one per direction, fitted to its surface by the mesher;
/// any others are a plant or block standing in it, drawn with an alpha test.
pub const FLUID: u16 = 8;
/// Faces between two of the same group are not drawn (glass, leaves).
pub const CULL_SAME: u16 = 16;
/// Vines, litter and the like: seen from close by only.
pub const SMALL: u16 = 32;
/// The state a block has unless something else is said.
pub const USUAL: u16 = 64;
/// With `FLUID`: a block or plant that stands in water, not the water itself.
pub const SOAKED: u16 = 128;

/// Something can be put in its place.
pub const YIELDS: u16 = 256;
/// Its block is an item by the same name.
pub const GIVEN: u16 = 512;
/// It grows, spreads or withers by itself.
pub const LIVES: u16 = 1024;

/// The tint of a block's side that has turf along its top: the green is in the texture, which there is one of for each
/// of the file's `greens`, one after the other.
pub const TURF: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Quad {
    /// Corners in 1/32 block, counter-clockwise from the front.
    pub pos: [[i16; 3]; 4],
    /// In 1/8 texel: 0..=128.
    pub uv: [[u8; 2]; 4],
    pub tile: u16,
    /// The neighbour that hides this quad when it is opaque; 6 = nothing does.
    pub cull: u8,
    /// The way the quad faces; 6 = no axis (plants).
    pub dir: u8,
    /// 0 none, 1 grass, 2 foliage, 3 water, `TURF`.
    pub tint: u8,
    /// Whether the face is darkened by its direction.
    pub shade: u8,
}
/// A quad without its picture. Most of the hundred thousands there are look like one of a few thousand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Face {
    pub pos: [[i16; 3]; 4],
    pub uv: [[u8; 2]; 4],
    pub cull: u8,
    pub dir: u8,
    pub shade: u8,
}
/// A quad as states keep it.
#[derive(Clone, Copy, PartialEq)]
pub struct Laid {
    pub face: &'static Face,
    pub tile: u16,
    pub tint: u8,
}
impl std::fmt::Debug for Laid {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{:p} {} {}", self.face, self.tile, self.tint)
    }
}
impl std::ops::Deref for Laid {
    type Target = Face;
    fn deref(&self) -> &Face {
        self.face
    }
}
impl Laid {
    /// Which of a place's colours the whole quad takes: white, grass, foliage or water.
    pub fn hue(&self) -> usize {
        (self.tint % TURF) as usize
    }
}
/// Every face there is once, for as long as the program runs.
fn known(f: Face) -> &'static Face {
    static ALL: Mutex<Option<HashSet<&'static Face>>> = Mutex::new(None);
    let mut all = ALL.lock().unwrap_or_else(|e| e.into_inner());
    let all = all.get_or_insert_default();
    all.get(&f).copied().unwrap_or_else(|| {
        let f: &'static Face = Box::leak(Box::new(f));
        all.insert(f);
        f
    })
}
pub fn lay(quads: impl IntoIterator<Item = Quad>) -> Arc<[Laid]> {
    quads.into_iter().map(|q| Laid { face: known(Face { pos: q.pos, uv: q.uv, cull: q.cull, dir: q.dir, shade: q.shade }), tile: q.tile, tint: q.tint }).collect()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// The block and its properties, as `oak_log[axis=y]`. Saved edits find their blocks again by it.
    pub name: Arc<str>,
    pub flags: u16,
    /// How much light the block takes away (15 = all) and gives.
    pub opacity: u8,
    pub glow: u8,
    /// States of one block share a group.
    pub group: u16,
    /// The surface of a liquid in 1/32 block.
    pub fluid_height: u8,
    /// Shared by states that look alike, as the boxes are.
    pub quads: Arc<[Laid]>,
    /// Collision boxes in 1/32 block: min x, y, z, max x, y, z.
    pub boxes: Arc<[[i16; 6]]>,
    /// What the pointer finds, where that is not the collision boxes.
    pub outline: Arc<[[i16; 6]]>,
}
impl State {
    /// Whether nobody could tell one from the other by looking.
    pub fn looks_like(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.quads, &other.quads) && (self.flags, self.opacity, self.glow, self.group, self.fluid_height) == (other.flags, other.opacity, other.glow, other.group, other.fluid_height)
    }
    pub fn is(&self, flag: u16) -> bool {
        self.flags & flag != 0
    }
}

/// The game's biomes; columns have them by their place here, so new ones go to the end.
pub const BIOMES: [&str; 68] = [
    "badlands", "bamboo_jungle", "basalt_deltas", "beach", "birch_forest", "cherry_grove", "cold_ocean",
    "crimson_forest", "dappled_forest", "dark_forest", "deep_cold_ocean", "deep_dark", "deep_frozen_ocean",
    "deep_lukewarm_ocean", "deep_ocean", "desert", "dripstone_caves", "end_barrens", "end_highlands", "end_midlands",
    "eroded_badlands", "flower_forest", "forest", "frozen_ocean", "frozen_peaks", "frozen_river", "grove",
    "ice_caves", "ice_spikes", "jagged_peaks", "jungle", "lukewarm_ocean", "lush_caves", "mangrove_swamp", "meadow",
    "mushroom_fields", "nether_wastes", "ocean", "old_growth_birch_forest", "old_growth_pine_taiga",
    "old_growth_spruce_taiga", "pale_garden", "plains", "river", "savanna", "savanna_plateau", "small_end_islands",
    "snowy_beach", "snowy_plains", "snowy_slopes", "snowy_taiga", "soul_sand_valley", "sparse_jungle", "stony_peaks",
    "stony_shore", "sulfur_caves", "sunflower_plains", "swamp", "taiga", "the_end", "the_void", "warm_ocean",
    "warped_forest", "windswept_forest", "windswept_gravelly_hills", "windswept_hills", "windswept_savanna",
    "wooded_badlands",
];
pub fn biome(name: &str) -> u8 {
    BIOMES.iter().position(|b| *b == name).map_or(NOWHERE, |i| i as u8)
}
/// The game's full name of a biome.
pub fn biome_name(n: u8) -> Option<&'static str> {
    static FULL: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    FULL.get_or_init(|| BIOMES.iter().map(|b| format!("minecraft:{b}")).collect()).get(n as usize).map(String::as_str)
}
/// What a column has where nobody has said what biome it is.
pub const NOWHERE: u8 = 255;
/// The biomes of a column: of its surface four by four, and below it two by two by two for each section.
#[derive(Clone, Debug, PartialEq)]
pub struct Biomes {
    pub top: [u8; 16],
    pub deep: Vec<[u8; 8]>,
}
/// Somebody or something that a building or a tree came with: a villager, a spawner, a nest of bees.
#[derive(Clone, Debug, PartialEq)]
pub struct Dweller {
    /// What it is, and what more there is to say, with colons between.
    pub what: String,
    pub at: [i32; 3],
}
/// The box of a building with inhabitants of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct Built {
    pub what: String,
    pub lo: [i32; 3],
    pub hi: [i32; 3],
}

/// Grass, foliage and water colours of a 4×4 block cell.
pub type Tint = [[u8; 3]; 3];

/// Something large that copies share until one of them is written to.
#[derive(Clone, Debug, PartialEq)]
pub struct Apart<T>(Arc<T>);
impl<T> Apart<T> {
    pub fn new(v: T) -> Self {
        Self(Arc::new(v))
    }
    /// Whether neither was written to since one was copied from the other.
    pub fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl<T> std::ops::Deref for Apart<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}
impl<T: Clone> std::ops::DerefMut for Apart<T> {
    fn deref_mut(&mut self) -> &mut T {
        Arc::make_mut(&mut self.0)
    }
}

/// A copy of a column is made whenever a change comes while its mesh is under way: only what the change touches is
/// copied then.
#[derive(Clone, Debug)]
pub struct Section {
    /// State ids, `y << 8 | z << 4 | x`. State 0 is air.
    pub blocks: Apart<[u16; SECTION]>,
    /// Sky light in the high four bits, block light in the low.
    pub light: Apart<[u8; SECTION]>,
}
impl Section {
    pub fn new(sky: u8) -> Self {
        Self { blocks: Apart::new([0; SECTION]), light: Apart::new([sky << 4; SECTION]) }
    }
    /// Has what is the same all over (air, darkness, the open sky) lie in memory once for all sections.
    pub fn share(&mut self) {
        static AIR: OnceLock<Apart<[u16; SECTION]>> = OnceLock::new();
        static NIGHT: OnceLock<Apart<[u8; SECTION]>> = OnceLock::new();
        static DAY: OnceLock<Apart<[u8; SECTION]>> = OnceLock::new();
        if self.blocks.iter().all(|&b| b == 0) {
            self.blocks = AIR.get_or_init(|| Apart::new([0; SECTION])).clone();
        }
        let first = self.light[0];
        let one = match first {
            0 => &NIGHT,
            0xf0 => &DAY,
            _ => return,
        };
        if self.light.iter().all(|&l| l == first) {
            self.light = one.get_or_init(|| Apart::new([first; SECTION])).clone();
        }
    }
}
pub const fn index(x: usize, y: usize, z: usize) -> usize {
    y << 8 | z << 4 | x
}

#[derive(Clone, Debug, Default)]
pub struct Column {
    pub x: i32,
    pub z: i32,
    /// `None` is air under open sky.
    pub sections: Vec<Option<Section>>,
    pub tints: [Tint; 16],
    /// Chests that nobody has opened yet, and the table that says what is in them.
    pub loot: Vec<([i32; 3], String)>,
    /// None for land made before 0.7.
    pub biomes: Option<Biomes>,
    pub dwellers: Vec<Dweller>,
    pub built: Vec<Built>,
    /// Sections with blocks that grow or wither by themselves, a bit each; not in the file.
    pub lively: u64,
}
impl Column {
    /// Notes which sections have any of the `lives` states.
    pub fn enliven(&mut self, lives: &[bool]) {
        let any = |s: &Option<Section>| s.as_ref().is_some_and(|s| s.blocks.iter().any(|&b| lives[b as usize]));
        self.lively = self.sections.iter().enumerate().fold(0, |bits, (i, s)| bits | (any(s) as u64) << i);
    }
}

/// A texture that moves: fire, water, lanterns.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moving {
    pub tile: u16,
    /// Whether one picture melts into the next.
    pub blend: bool,
    /// The pictures in their order, and how many ticks each is seen.
    pub steps: Vec<(u16, u16)>,
    /// 16×16 RGBA each.
    pub frames: Vec<u8>,
}
/// Bytes of one picture.
pub const FRAME: usize = 16 * 16 * 4;
impl Moving {
    /// Which step it is at, and how many ticks into it.
    pub fn at(&self, tick: u32) -> (usize, u32) {
        let round: u32 = self.steps.iter().map(|s| s.1 as u32).sum();
        let mut left = tick % round.max(1);
        for (i, s) in self.steps.iter().enumerate() {
            if left < s.1 as u32 {
                return (i, left);
            }
            left -= s.1 as u32;
        }
        (0, 0)
    }
    /// What it shows then, `out` being one picture.
    pub fn show(&self, (step, into): (usize, u32), out: &mut [u8]) {
        let frame = |i: usize| &self.frames[self.steps[i % self.steps.len()].0 as usize * FRAME..][..FRAME];
        out.copy_from_slice(frame(step));
        let long = self.steps[step].1 as u32;
        if self.blend && into > 0 {
            for (o, n) in out.iter_mut().zip(frame(step + 1)) {
                *o = ((*o as u32 * (long - into) + *n as u32 * into) / long) as u8;
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Header {
    pub min_section: i32,
    pub sections: u32,
    pub min_x: i32,
    pub min_z: i32,
    pub size_x: u32,
    pub size_z: u32,
    pub spawn: [f32; 3],
    pub yaw: f32,
    pub atlas_size: u32,
    pub states: Vec<State>,
    /// RGBA, `atlas_size` squared.
    pub atlas: Vec<u8>,
    /// Offset and length of each column, x first; length 0 = no column.
    pub index: Vec<(u32, u32)>,
    /// The seed the land was made from, where more of it can be made.
    pub seed: Option<i64>,
    /// The colours that `TURF` textures come in, the most usual first.
    pub greens: Vec<[u8; 3]>,
    pub moves: Vec<Moving>,
}
impl Column {
    /// The biome of a block, `min` being the lowest section. Those of caves count only where they are.
    pub fn biome(&self, p: [i32; 3], min: i32) -> u8 {
        let Some(b) = &self.biomes else { return NOWHERE };
        let [x, z] = [p[0] & 15, p[2] & 15].map(|v| v as usize);
        let deep = b.deep.get(((p[1] >> 4) - min).max(0) as usize).map(|d| d[(p[1] >> 3 & 1) as usize * 4 + z / 8 * 2 + x / 8]);
        let cave = |b: &u8| matches!(BIOMES.get(*b as usize), Some(&("lush_caves" | "dripstone_caves" | "deep_dark" | "sulfur_caves" | "ice_caves")));
        deep.filter(cave).unwrap_or(b.top[z / 4 * 4 + x / 4])
    }
}
impl Header {
    pub fn slot(&self, x: i32, z: i32) -> Option<usize> {
        let (dx, dz) = (x.checked_sub(self.min_x)?, z.checked_sub(self.min_z)?);
        (dx >= 0 && dz >= 0 && (dx as u32) < self.size_x && (dz as u32) < self.size_z)
            .then(|| dz as usize * self.size_x as usize + dx as usize)
    }
}

pub(crate) fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what.to_string())
}

pub(crate) struct Out(pub Vec<u8>);
impl Out {
    pub fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    pub fn text(&mut self, v: &str) {
        let v = &v.as_bytes()[..v.len().min(255)];
        self.u8(v.len() as u8);
        self.0.extend(v);
    }
    pub fn u16(&mut self, v: u16) {
        self.0.extend(v.to_le_bytes());
    }
    pub fn u32(&mut self, v: u32) {
        self.0.extend(v.to_le_bytes());
    }
    pub fn f32(&mut self, v: f32) {
        self.0.extend(v.to_le_bytes());
    }
}
pub(crate) struct In<'a>(pub &'a [u8]);
impl<'a> In<'a> {
    pub fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        if n > self.0.len() {
            return Err(bad("truncated"));
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Ok(a)
    }
    pub fn u8(&mut self) -> io::Result<u8> {
        Ok(self.take(1)?[0])
    }
    pub fn u16(&mut self) -> io::Result<u16> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    pub fn u32(&mut self) -> io::Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn text(&mut self) -> io::Result<String> {
        let n = self.u8()? as usize;
        Ok(String::from_utf8_lossy(self.take(n)?).into_owned())
    }
    pub fn f32(&mut self) -> io::Result<f32> {
        Ok(f32::from_bits(self.u32()?))
    }
}

impl Header {
    fn encode(&self) -> Vec<u8> {
        let mut o = Out(Vec::new());
        o.u32(self.min_section as u32);
        o.u32(self.sections);
        o.u32(self.min_x as u32);
        o.u32(self.min_z as u32);
        o.u32(self.size_x);
        o.u32(self.size_z);
        self.spawn.iter().for_each(|&v| o.f32(v));
        o.f32(self.yaw);
        o.u32(self.atlas_size);
        // Lists of quads and of boxes once each, then the states by the numbers of theirs.
        let mut t = Out(Vec::new());
        let (mut quads, mut boxes) = (Lists::default(), Lists::default());
        let of: Vec<[u32; 3]> = self.states.iter().map(|s| [quads.number(&s.quads), boxes.number(&s.boxes), boxes.number(&s.outline)]).collect();
        let mut faces: HashMap<*const Face, (usize, &Face)> = HashMap::new();
        for q in quads.0.iter().flat_map(|l| l.iter()) {
            let next = faces.len();
            faces.entry(q.face).or_insert((next, q.face));
        }
        let mut list: Vec<(usize, &Face)> = faces.values().copied().collect();
        list.sort_by_key(|f| f.0);
        t.u32(list.len() as u32);
        for (_, f) in list {
            f.pos.iter().flatten().for_each(|&v| t.u16(v as u16));
            f.uv.iter().flatten().for_each(|&v| t.u8(v));
            [f.cull, f.dir, f.shade].iter().for_each(|&v| t.u8(v));
        }
        t.u32(quads.0.len() as u32);
        for l in &quads.0 {
            t.u16(l.len() as u16);
            for q in l.iter() {
                t.u16(faces[&(q.face as *const Face)].0 as u16);
                t.u16(q.tile);
                t.u8(q.tint);
            }
        }
        t.u32(boxes.0.len() as u32);
        for l in &boxes.0 {
            t.u8(l.len() as u8);
            l.iter().flatten().for_each(|&v| t.u16(v as u16));
        }
        t.u32(self.states.len() as u32);
        for (s, of) in self.states.iter().zip(of) {
            t.text(&s.name);
            t.u8(s.opacity << 4 | s.glow & 15);
            t.u16(s.flags);
            t.u8(s.fluid_height);
            t.u16(s.group);
            of.iter().for_each(|&n| t.u32(n));
        }
        let states = lz4_flex::block::compress_prepend_size(&t.0);
        o.u32(states.len() as u32);
        o.0.extend(states);
        let atlas = lz4_flex::block::compress(&self.atlas);
        o.u32(atlas.len() as u32);
        o.0.extend(atlas);
        for &(at, len) in &self.index {
            o.u32(at);
            o.u32(len);
        }
        // Files from before there was any of this end here.
        o.u8(self.seed.is_some() as u8);
        o.0.extend(self.seed.unwrap_or(0).to_le_bytes());
        o.u8(self.greens.len() as u8);
        o.0.extend(self.greens.iter().flatten());
        let mut m = Out(Vec::new());
        m.u8(self.moves.len() as u8);
        for v in &self.moves {
            m.u16(v.tile);
            m.u8(v.blend as u8);
            m.u8(v.steps.len() as u8);
            v.steps.iter().for_each(|s| [s.0, s.1].iter().for_each(|&n| m.u16(n)));
            m.u8((v.frames.len() / FRAME) as u8);
            m.0.extend(&v.frames);
        }
        let moves = lz4_flex::block::compress_prepend_size(&m.0);
        o.u32(moves.len() as u32);
        o.0.extend(moves);
        o.0
    }
    fn decode(bytes: &[u8], raw_atlas: bool, own_quads: bool) -> io::Result<Self> {
        let mut i = In(bytes);
        let mut h = Header {
            min_section: i.u32()? as i32,
            sections: i.u32()?,
            min_x: i.u32()? as i32,
            min_z: i.u32()? as i32,
            size_x: i.u32()?,
            size_z: i.u32()?,
            spawn: [i.f32()?, i.f32()?, i.f32()?],
            yaw: i.f32()?,
            atlas_size: i.u32()?,
            ..Default::default()
        };
        if h.sections == 0 || h.sections > 128 || h.atlas_size > 4096 || h.size_x > 4096 || h.size_z > 4096 {
            return Err(bad("sizes out of range"));
        }
        if own_quads {
            old_states(&mut i, &mut h.states)?;
        } else {
            let packed = i.u32()? as usize;
            let packed = i.take(packed)?;
            if packed.len() < 4 || u32::from_le_bytes(packed[..4].try_into().unwrap()) > 64 << 20 {
                return Err(bad("states too large"));
            }
            let raw = lz4_flex::block::decompress_size_prepended(packed).map_err(|_| bad("damaged states"))?;
            h.states = states(&mut In(&raw))?;
        }
        let size = h.atlas_size as usize * h.atlas_size as usize * 4;
        h.atlas = if raw_atlas {
            i.take(size)?.to_vec()
        } else {
            let packed = i.u32()? as usize;
            lz4_flex::block::decompress(i.take(packed)?, size).ok().filter(|a| a.len() == size).ok_or_else(|| bad("damaged atlas"))?
        };
        for _ in 0..h.size_x as usize * h.size_z as usize {
            h.index.push((i.u32()?, i.u32()?));
        }
        if !i.0.is_empty() {
            let there = i.u8()? != 0;
            let seed = i64::from_le_bytes(i.take(8)?.try_into().unwrap());
            h.seed = there.then_some(seed);
            for _ in 0..i.u8()? {
                h.greens.push([i.u8()?, i.u8()?, i.u8()?]);
            }
        }
        if !i.0.is_empty() {
            let packed = i.u32()? as usize;
            let packed = i.take(packed)?;
            if packed.len() < 4 || u32::from_le_bytes(packed[..4].try_into().unwrap()) > 16 << 20 {
                return Err(bad("moving textures too large"));
            }
            let raw = lz4_flex::block::decompress_size_prepended(packed).map_err(|_| bad("damaged moving textures"))?;
            let mut i = In(&raw);
            for _ in 0..i.u8()? {
                let mut v = Moving { tile: i.u16()?, blend: i.u8()? != 0, ..Default::default() };
                for _ in 0..i.u8()? {
                    v.steps.push((i.u16()?, i.u16()?.max(1)));
                }
                let frames = i.u8()?;
                v.frames = i.take(frames as usize * FRAME)?.to_vec();
                if v.steps.is_empty() || v.steps.iter().any(|s| s.0 >= frames as u16) || v.tile as usize >= (h.atlas_size as usize / CELL).pow(2) {
                    return Err(bad("damaged moving textures"));
                }
                h.moves.push(v);
            }
        }
        Ok(h)
    }
}

/// Equal lists once each, and the numbers they go by.
struct Lists<T>(Vec<Arc<[T]>>, HashMap<Vec<u8>, u32>);
impl<T> Default for Lists<T> {
    fn default() -> Self {
        Self(Vec::new(), HashMap::new())
    }
}
impl<T: std::fmt::Debug> Lists<T> {
    fn number(&mut self, l: &Arc<[T]>) -> u32 {
        // What a list says is what it is.
        let key = format!("{l:?}").into_bytes();
        let next = self.0.len() as u32;
        *self.1.entry(key).or_insert_with(|| {
            self.0.push(l.clone());
            next
        })
    }
}
fn quad(i: &mut In) -> io::Result<Quad> {
    let mut q = Quad::default();
    for v in q.pos.iter_mut().flatten() {
        *v = i.u16()? as i16;
    }
    for v in q.uv.iter_mut().flatten() {
        *v = i.u8()?;
    }
    q.tile = i.u16()?;
    (q.cull, q.dir, q.tint, q.shade) = (i.u8()?, i.u8()?, i.u8()?, i.u8()?);
    if q.cull > 6 || q.dir > 6 || q.tint > TURF { Err(bad("bad quad")) } else { Ok(q) }
}
fn six(i: &mut In) -> io::Result<[i16; 6]> {
    let mut b = [0; 6];
    for v in &mut b {
        *v = i.u16()? as i16;
    }
    Ok(b)
}
fn states(i: &mut In) -> io::Result<Vec<State>> {
    let mut faces: Vec<&'static Face> = Vec::new();
    for _ in 0..i.u32()? {
        let mut f = Face::default();
        for v in f.pos.iter_mut().flatten() {
            *v = i.u16()? as i16;
        }
        for v in f.uv.iter_mut().flatten() {
            *v = i.u8()?;
        }
        (f.cull, f.dir, f.shade) = (i.u8()?, i.u8()?, i.u8()?);
        if f.cull > 6 || f.dir > 6 {
            return Err(bad("bad face"));
        }
        faces.push(known(f));
    }
    let one = |i: &mut In| -> io::Result<Laid> {
        let (face, tile, tint) = (i.u16()?, i.u16()?, i.u8()?);
        let face = faces.get(face as usize).filter(|_| tint <= TURF).ok_or_else(|| bad("bad quad"))?;
        Ok(Laid { face, tile, tint })
    };
    let quads: Vec<Arc<[Laid]>> = (0..i.u32()?).map(|_| (0..i.u16()?).map(|_| one(i)).collect()).collect::<io::Result<_>>()?;
    let boxes: Vec<Arc<[[i16; 6]]>> = (0..i.u32()?).map(|_| (0..i.u8()?).map(|_| six(i)).collect()).collect::<io::Result<_>>()?;
    let count = i.u32()?;
    if count == 0 || count > u16::MAX as u32 + 1 {
        return Err(bad("bad state count"));
    }
    (0..count).map(|_| {
        let (name, optics) = (i.text()?.into(), i.u8()?);
        let (flags, fluid_height, group) = (i.u16()?, i.u8()?, i.u16()?);
        let of = [i.u32()?, i.u32()?, i.u32()?].map(|n| n as usize);
        let list = |n: usize| boxes.get(n).cloned().ok_or_else(|| bad("bad boxes"));
        Ok(State { name, opacity: optics >> 4, glow: optics & 15, flags, fluid_height, group, quads: quads.get(of[0]).cloned().ok_or_else(|| bad("bad quads"))?, boxes: list(of[1])?, outline: list(of[2])? })
    }).collect()
}
fn old_states(i: &mut In, out: &mut Vec<State>) -> io::Result<()> {
    let count = i.u32()?;
    if count == 0 || count > u16::MAX as u32 + 1 {
        return Err(bad("bad state count"));
    }
    for _ in 0..count {
        let (name, optics): (Arc<str>, u8) = (i.text()?.into(), i.u8()?);
        let mut s = State { opacity: optics >> 4, glow: optics & 15, flags: i.u8()? as u16, fluid_height: i.u8()?, group: i.u16()?, ..Default::default() };
        let (quads, boxes) = (i.u16()?, i.u16()?);
        s.quads = lay((0..quads).map(|_| quad(i)).collect::<io::Result<Vec<_>>>()?);
        s.boxes = (0..boxes).map(|_| six(i)).collect::<io::Result<_>>()?;
        if s.is(FLUID) && !name.starts_with("water") && !name.starts_with("lava") && &*name != "bubble_column" {
            s.flags |= SOAKED;
        }
        out.push(State { name, ..s });
    }
    Ok(())
}

/// Packs a column. Each section is absent, or a palette with one-byte or two-byte entries and its light.
pub fn encode_column(c: &Column) -> Vec<u8> {
    let mut o = Out(Vec::new());
    c.tints.iter().flatten().flatten().for_each(|&v| o.u8(v));
    for section in &c.sections {
        let Some(s) = section else {
            o.u8(0);
            continue;
        };
        let mut palette: Vec<u16> = s.blocks.to_vec();
        palette.sort_unstable();
        palette.dedup();
        if palette.len() <= 256 {
            o.u8(1);
            o.u16(palette.len() as u16);
            palette.iter().for_each(|&v| o.u16(v));
            for b in s.blocks.iter() {
                o.u8(palette.binary_search(b).unwrap() as u8);
            }
        } else {
            o.u8(2);
            s.blocks.iter().for_each(|&v| o.u16(v));
        }
        o.0.extend(s.light.iter());
    }
    for (at, table) in &c.loot {
        o.u8((at[0] & 15) as u8 | ((at[2] & 15) as u8) << 4);
        o.u16(at[1] as i16 as u16);
        o.text(table);
    }
    // What came later goes by the same form, with a sign before its name that no table has.
    let head = |o: &mut Out, at: [i32; 3], name: &str| {
        o.u8((at[0] & 15) as u8 | ((at[2] & 15) as u8) << 4);
        o.u16(at[1] as i16 as u16);
        o.text(name);
    };
    if let Some(b) = &c.biomes {
        head(&mut o, [0; 3], "+biomes");
        o.0.extend(b.top);
        o.0.extend(b.deep.iter().flatten());
    }
    for d in &c.dwellers {
        head(&mut o, d.at, &format!("@{}", d.what));
    }
    for b in &c.built {
        head(&mut o, [0; 3], &format!("#{}", b.what));
        b.lo.iter().chain(&b.hi).for_each(|&v| o.u32(v as u32));
    }
    lz4_flex::block::compress_prepend_size(&o.0)
}

pub fn decode_column(bytes: &[u8], x: i32, z: i32, sections: usize, states: usize) -> io::Result<Column> {
    let most = 144 + sections * (1 + SECTION * 3) + (96 << 10);
    if bytes.len() < 4 || u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize > most {
        return Err(bad("column too large"));
    }
    let raw = lz4_flex::block::decompress_size_prepended(bytes).map_err(|_| bad("damaged column"))?;
    let mut i = In(&raw);
    let mut c = Column { x, z, sections: Vec::with_capacity(sections), ..Default::default() };
    for v in c.tints.iter_mut().flatten().flatten() {
        *v = i.u8()?;
    }
    for _ in 0..sections {
        let kind = i.u8()?;
        if kind == 0 {
            c.sections.push(None);
            continue;
        }
        let mut s = Section::new(0);
        if kind == 1 {
            let count = i.u16()? as usize;
            let mut palette = [0u16; 256];
            for p in palette.get_mut(..count).ok_or_else(|| bad("palette too large"))? {
                *p = i.u16()?;
            }
            for (b, &e) in s.blocks.iter_mut().zip(i.take(SECTION)?) {
                *b = palette[e as usize];
            }
        } else {
            for (b, e) in s.blocks.iter_mut().zip(i.take(SECTION * 2)?.chunks_exact(2)) {
                *b = u16::from_le_bytes([e[0], e[1]]);
            }
        }
        if s.blocks.iter().any(|&b| b as usize >= states) {
            return Err(bad("unknown state"));
        }
        s.light.copy_from_slice(i.take(SECTION)?);
        s.share();
        c.sections.push(Some(s));
    }
    while !i.0.is_empty() {
        let (at, y) = (i.u8()? as i32, i.u16()? as i16);
        let (at, name) = ([x * 16 + (at & 15), y as i32, z * 16 + (at >> 4)], i.text()?);
        if name == "+biomes" {
            let top = i.take(16)?.try_into().unwrap();
            let deep = i.take(8 * sections)?.as_chunks::<8>().0.to_vec();
            c.biomes = Some(Biomes { top, deep });
        } else if let Some(what) = name.strip_prefix('@') {
            c.dwellers.push(Dweller { what: what.into(), at });
        } else if let Some(what) = name.strip_prefix('#') {
            let mut six = [0; 6];
            for v in &mut six {
                *v = i.u32()? as i32;
            }
            c.built.push(Built { what: what.into(), lo: [six[0], six[1], six[2]], hi: [six[3], six[4], six[5]] });
        } else {
            c.loot.push((at, name));
        }
    }
    Ok(c)
}

/// Writes the whole file. `header.index` is filled in here.
pub fn write(out: &mut (impl Write + Seek), mut header: Header, columns: &[Column]) -> io::Result<u64> {
    header.index = vec![(0, 0); header.size_x as usize * header.size_z as usize];
    let head = header.encode().len() as u32;
    let mut at = 8 + head;
    let mut data = Vec::new();
    for c in columns {
        let slot = header.slot(c.x, c.z).ok_or_else(|| bad("column outside the world"))?;
        let bytes = encode_column(c);
        header.index[slot] = (at, bytes.len() as u32);
        at = at.checked_add(bytes.len() as u32).ok_or_else(|| bad("over 4 GB"))?;
        data.push(bytes);
    }
    out.write_all(&MAGIC)?;
    out.write_all(&head.to_le_bytes())?;
    out.write_all(&header.encode())?;
    for d in data {
        out.write_all(&d)?;
    }
    out.stream_position()
}

pub fn read_header(file: &mut impl Read) -> io::Result<Header> {
    let mut start = [0; 8];
    file.read_exact(&mut start)?;
    if start[..4] == *b"HVW1" {
        return Err(bad("made for Horizon Vita 0.1; prepare it again with this version's converter"));
    }
    let raw_atlas = start[..4] == RAW_ATLAS;
    let own_quads = raw_atlas || start[..4] == OWN_QUADS;
    if start[..4] != MAGIC && !own_quads {
        return Err(bad("not a Horizon Vita world"));
    }
    let len = u32::from_le_bytes(start[4..].try_into().unwrap()) as usize;
    if len > 96 << 20 {
        return Err(bad("header too large"));
    }
    let mut bytes = vec![0; len];
    file.read_exact(&mut bytes)?;
    Header::decode(&bytes, raw_atlas, own_quads)
}

pub fn read_column(file: &mut (impl Read + Seek), h: &Header, x: i32, z: i32) -> io::Result<Option<Column>> {
    let Some(&(at, len)) = h.slot(x, z).and_then(|s| h.index.get(s)) else { return Ok(None) };
    if len == 0 {
        return Ok(None);
    }
    if len > 8 << 20 {
        return Err(bad("column too large"));
    }
    file.seek(SeekFrom::Start(at as u64))?;
    let mut bytes = vec![0; len as usize];
    file.read_exact(&mut bytes)?;
    decode_column(&bytes, x, z, h.sections as usize, h.states.len()).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_world_reads_back_as_written() {
        let mut s = Section::new(15);
        for (i, b) in s.blocks.iter_mut().enumerate() {
            *b = (i % 3) as u16;
        }
        let mut wide = Section::new(7);
        for (i, b) in wide.blocks.iter_mut().enumerate() {
            *b = (i % 300) as u16;
        }
        let c = Column { x: -3, z: 5, sections: vec![Some(s), None, Some(wide)], tints: [[[1, 2, 3], [4, 5, 6], [7, 8, 9]]; 16], loot: vec![([-35, -9, 92], "chests/igloo".into())], biomes: Some(Biomes { top: [7; 16], deep: vec![[1, 2, 3, 4, 5, 6, 7, 8]; 3] }), dwellers: vec![Dweller { what: "villager:plains:farmer".into(), at: [-40, 12, 95] }], lively: 0, built: vec![Built { what: "swamp_hut".into(), lo: [-60, 3, 4], hi: [1, 2, 300] }] };
        let state = State { name: "oak_log[axis=y]".into(), opacity: 15, glow: 3, flags: OPAQUE, group: 9, fluid_height: 28, quads: lay([Quad { cull: 6, tile: 4, ..Default::default() }]), boxes: vec![[0, 0, 0, 32, 32, -1]].into(), ..Default::default() };
        let moving = Moving { tile: 0, blend: true, steps: vec![(1, 4), (0, 2)], frames: [[10; FRAME], [50; FRAME]].concat() };
        let mut px = [0; FRAME];
        for (tick, seen) in [(0, 50), (2, 30), (4, 10), (5, 30), (6, 50)] {
            moving.show(moving.at(tick), &mut px);
            assert_eq!(px, [seen; FRAME]);
        }
        let h = Header { min_section: -4, sections: 3, min_x: -4, min_z: 4, size_x: 3, size_z: 2, atlas_size: 32, atlas: vec![7; 4096], states: vec![state; 300], seed: Some(-5), greens: vec![[1, 2, 3]], moves: vec![moving], ..Default::default() };
        let mut file = io::Cursor::new(Vec::new());
        write(&mut file, h.clone(), std::slice::from_ref(&c)).unwrap();
        file.set_position(0);
        let r = read_header(&mut file).unwrap();
        assert_eq!((r.min_section, r.atlas, r.states, r.seed, r.greens, r.moves), (-4, h.atlas.clone(), h.states.clone(), Some(-5), vec![[1, 2, 3]], h.moves.clone()));
        let h = Header { index: r.index, ..h };
        let b = read_column(&mut file, &h, -3, 5).unwrap().unwrap();
        assert_eq!((b.tints, &b.loot, &b.biomes, &b.dwellers, &b.built), (c.tints, &c.loot, &c.biomes, &c.dwellers, &c.built));
        for (a, b) in c.sections.iter().zip(&b.sections) {
            assert_eq!(a.as_ref().map(|s| (&s.blocks, &s.light)), b.as_ref().map(|s| (&s.blocks, &s.light)));
        }
        assert!(read_column(&mut file, &h, -4, 4).unwrap().is_none());
        assert!(read_column(&mut file, &h, 90, 4).unwrap().is_none());
    }
    #[test]
    fn damage_is_an_error_not_a_crash() {
        assert!(read_header(&mut &b"HVW4\x10\0\0\0abc"[..]).is_err());
        assert!(decode_column(&[255; 40], 0, 0, 4, 1).is_err());
    }
}
