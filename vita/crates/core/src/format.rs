//! `world.hvw`: a world prepared on a PC for the Vita. One file holds the atlas, the block models and the columns.
//! Columns are LZ4 blocks found through an index, so the console reads one with a single seek.
use std::io::{self, Read, Seek, SeekFrom, Write};

pub const MAGIC: [u8; 4] = *b"HVW3";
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
pub const OPAQUE: u8 = 1;
/// Drawn with an alpha test.
pub const CUTOUT: u8 = 2;
/// Blended, after everything else.
pub const TRANSLUCENT: u8 = 4;
/// A liquid. Its first six quads are the liquid's own faces, one per direction, fitted to its surface by the mesher;
/// any others are a plant or block standing in it, drawn with an alpha test.
pub const FLUID: u8 = 8;
/// Faces between two of the same group are not drawn (glass, leaves).
pub const CULL_SAME: u8 = 16;
/// Vines, litter and the like: seen from close by only.
pub const SMALL: u8 = 32;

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
impl Quad {
    /// Which of a place's colours the whole quad takes: white, grass, foliage or water.
    pub fn hue(&self) -> usize {
        (self.tint % TURF) as usize
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// The block and its properties, as `oak_log[axis=y]`. Saved edits find their blocks again by it.
    pub name: String,
    pub flags: u8,
    /// How much light the block takes away (15 = all) and gives.
    pub opacity: u8,
    pub glow: u8,
    /// States of one block share a group.
    pub group: u16,
    /// The surface of a liquid in 1/32 block.
    pub fluid_height: u8,
    pub quads: Vec<Quad>,
    /// Collision boxes in 1/32 block: min x, y, z, max x, y, z.
    pub boxes: Vec<[i16; 6]>,
}
impl State {
    pub fn is(&self, flag: u8) -> bool {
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

#[derive(Clone, Debug)]
pub struct Section {
    /// State ids, `y << 8 | z << 4 | x`. State 0 is air.
    pub blocks: Box<[u16; SECTION]>,
    /// Sky light in the high four bits, block light in the low.
    pub light: Box<[u8; SECTION]>,
}
impl Section {
    pub fn new(sky: u8) -> Self {
        Self { blocks: Box::new([0; SECTION]), light: Box::new([sky << 4; SECTION]) }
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
        o.u32(self.states.len() as u32);
        for s in &self.states {
            o.text(&s.name);
            o.u8(s.opacity << 4 | s.glow & 15);
            o.u8(s.flags);
            o.u8(s.fluid_height);
            o.u16(s.group);
            o.u16(s.quads.len() as u16);
            o.u16(s.boxes.len() as u16);
            for q in &s.quads {
                q.pos.iter().flatten().for_each(|&v| o.u16(v as u16));
                q.uv.iter().flatten().for_each(|&v| o.u8(v));
                o.u16(q.tile);
                [q.cull, q.dir, q.tint, q.shade].iter().for_each(|&v| o.u8(v));
            }
            s.boxes.iter().flatten().for_each(|&v| o.u16(v as u16));
        }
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
        o.0
    }
    fn decode(bytes: &[u8], raw_atlas: bool) -> io::Result<Self> {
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
        let states = i.u32()?;
        if states == 0 || states > u16::MAX as u32 + 1 {
            return Err(bad("bad state count"));
        }
        for _ in 0..states {
            let (name, optics) = (i.text()?, i.u8()?);
            let mut s = State { name, opacity: optics >> 4, glow: optics & 15, flags: i.u8()?, fluid_height: i.u8()?, group: i.u16()?, ..Default::default() };
            let (quads, boxes) = (i.u16()?, i.u16()?);
            for _ in 0..quads {
                let mut q = Quad::default();
                for v in q.pos.iter_mut().flatten() {
                    *v = i.u16()? as i16;
                }
                for v in q.uv.iter_mut().flatten() {
                    *v = i.u8()?;
                }
                q.tile = i.u16()?;
                (q.cull, q.dir, q.tint, q.shade) = (i.u8()?, i.u8()?, i.u8()?, i.u8()?);
                if q.cull > 6 || q.dir > 6 || q.tint > TURF {
                    return Err(bad("bad quad"));
                }
                s.quads.push(q);
            }
            for _ in 0..boxes {
                let mut b = [0; 6];
                for v in &mut b {
                    *v = i.u16()? as i16;
                }
                s.boxes.push(b);
            }
            h.states.push(s);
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
        Ok(h)
    }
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
    if start[..4] != MAGIC && !raw_atlas {
        return Err(bad("not a Horizon Vita world"));
    }
    let len = u32::from_le_bytes(start[4..].try_into().unwrap()) as usize;
    if len > 96 << 20 {
        return Err(bad("header too large"));
    }
    let mut bytes = vec![0; len];
    file.read_exact(&mut bytes)?;
    Header::decode(&bytes, raw_atlas)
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
        let c = Column { x: -3, z: 5, sections: vec![Some(s), None, Some(wide)], tints: [[[1, 2, 3], [4, 5, 6], [7, 8, 9]]; 16], loot: vec![([-35, -9, 92], "chests/igloo".into())], biomes: Some(Biomes { top: [7; 16], deep: vec![[1, 2, 3, 4, 5, 6, 7, 8]; 3] }), dwellers: vec![Dweller { what: "villager:plains:farmer".into(), at: [-40, 12, 95] }], built: vec![Built { what: "swamp_hut".into(), lo: [-60, 3, 4], hi: [1, 2, 300] }] };
        let state = State { name: "oak_log[axis=y]".into(), opacity: 15, glow: 3, flags: OPAQUE, group: 9, fluid_height: 28, quads: vec![Quad { cull: 6, tile: 4, ..Default::default() }], boxes: vec![[0, 0, 0, 32, 32, -1]] };
        let h = Header { min_section: -4, sections: 3, min_x: -4, min_z: 4, size_x: 3, size_z: 2, atlas_size: 32, atlas: vec![7; 4096], states: vec![state; 300], seed: Some(-5), greens: vec![[1, 2, 3]], ..Default::default() };
        let mut file = io::Cursor::new(Vec::new());
        write(&mut file, h.clone(), std::slice::from_ref(&c)).unwrap();
        file.set_position(0);
        let r = read_header(&mut file).unwrap();
        assert_eq!((r.min_section, r.atlas, r.states, r.seed, r.greens), (-4, h.atlas.clone(), h.states.clone(), Some(-5), vec![[1, 2, 3]]));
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
        assert!(read_header(&mut &b"HVW3\x10\0\0\0abc"[..]).is_err());
        assert!(decode_column(&[255; 40], 0, 0, 4, 1).is_err());
    }
}
