//! Turns a section into triangles, with Minecraft's smooth light and ambient occlusion baked into the vertices.
use crate::format::*;
use crate::DIRS;

/// 16 bytes. Positions are in 1/32 block from the section's [`origin`], so most draws share one origin uniform.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub pos: [i16; 3],
    /// `sky * 128 + block`, each 0..=120 (light level times eight).
    pub light: i16,
    /// Fractions of the atlas, 65535 = 1.
    pub uv: [u16; 2],
    /// Tint, face shade and occlusion multiplied together.
    pub color: [u8; 4],
}

/// The largest index a `u16` index buffer reaches, in quads.
pub const MAX_QUADS: usize = 16384;

/// Vertex positions are kept within an `i16` by measuring them from the middle of a 512-block cell.
pub fn origin(block: i32) -> i32 {
    block.div_euclid(512) * 512 + 256
}

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    /// Four per quad: opaque quads by direction (0..=5, then 6), plants, other cutout, translucent.
    pub vertices: Vec<Vertex>,
    /// Where each group starts, in quads: 7 opaque groups, plants, other cutout, translucent, then the end.
    pub starts: [u32; GROUPS + 1],
    /// The same for the faces that stand for all of those from afar, which come after them: neighbours that look
    /// alike are one there.
    pub far: [u32; GROUPS + 1],
    pub links: Links,
    /// No sky reaches the section: most of these lie in caves that nobody sees into.
    pub dark: bool,
    /// Its faces were left out, for whoever comes to see it to ask for.
    pub held: bool,
    /// Which of the textures that move are on it, a bit each; the last stands for all from there on.
    pub moves: u64,
}
/// Cutout that lies along no axis, as grass and flowers, or is small. From afar it can be left out.
pub const PLANT_GROUP: usize = 7;
pub const CUTOUT_GROUP: usize = 8;
pub const TRANSLUCENT_GROUP: usize = 9;
pub const GROUPS: usize = 10;

/// Which pairs of a section's faces can see each other through it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Links(pub u64);
impl Default for Links {
    fn default() -> Self {
        Links(!0)
    }
}
impl Links {
    pub fn connects(self, a: usize, b: usize) -> bool {
        self.0 >> (a * 6 + b) & 1 != 0
    }
}

/// A section with one block of its neighbours around it.
pub struct Padded {
    blocks: [u16; PAD * PAD * PAD],
    light: [u8; PAD * PAD * PAD],
}
const PAD: usize = S + 2;
const fn pad(x: i32, y: i32, z: i32) -> usize {
    ((y + 1) as usize * PAD + (z + 1) as usize) * PAD + (x + 1) as usize
}

impl Padded {
    pub fn new() -> Box<Self> {
        Box::new(Self { blocks: [0; PAD * PAD * PAD], light: [0; PAD * PAD * PAD] })
    }
    /// Whether no light of the sky falls into it.
    fn dark(&self) -> bool {
        self.light.iter().all(|l| l >> 4 == 0)
    }
    /// The liquids that have a free place under or beside them to run into: those of new land lie as they were put
    /// there until somebody wakes them.
    pub fn runs(&self, m: &Models, mut each: impl FnMut([i32; 3])) {
        for i in 0..SECTION as i32 {
            let p = [i & 15, i >> 8, i >> 4 & 15];
            let at = pad(p[0], p[1], p[2]);
            let id = self.blocks[at] as usize;
            // The last trickle runs no farther.
            if id == 0 || !m.liquid[id] || m.states[id].fluid_height <= if m.states[id].is(TRANSLUCENT) { 3 } else { 7 } {
                continue;
            }
            if [0, 2, 3, 4, 5].into_iter().any(|d: usize| m.free[self.blocks[(at as i32 + STEPS[d]) as usize] as usize]) {
                each(p);
            }
        }
    }
    /// Copies section `sy` of the middle column. `around` is the 3×3 columns, z first then x; a missing one is
    /// taken as solid dark rock (`edge`), which draws nothing against it.
    pub fn fill(&mut self, around: &[Option<&Column>; 9], sy: usize, edge: u16) {
        let sections = around[4].map_or(0, |c| c.sections.len()) as i32;
        for y in -1..=S as i32 {
            let by = sy as i32 * S as i32 + y;
            let (section, ly) = (by.div_euclid(16), by.rem_euclid(16) as usize);
            for z in -1..=S as i32 {
                let (cz, lz) = ((z + 16) / 16, (z & 15) as usize);
                for (cx, x0, x1) in [(0, -1, 0), (1, 0, S as i32), (2, S as i32, S as i32 + 1)] {
                    let at = pad(x0, y, z);
                    let n = (x1 - x0) as usize;
                    let from = index((x0 & 15) as usize, ly, lz);
                    let (blocks, light) = (&mut self.blocks[at..at + n], &mut self.light[at..at + n]);
                    let column = around[(cz * 3 + cx) as usize];
                    match column {
                        None => {
                            blocks.fill(edge);
                            light.fill(0);
                        }
                        // Nobody sees the world's floor from below.
                        Some(_) if section < 0 => {
                            blocks.fill(edge);
                            light.fill(0);
                        }
                        Some(c) => match (section < sections).then(|| c.sections[section as usize].as_ref()).flatten() {
                            Some(s) => {
                                blocks.copy_from_slice(&s.blocks[from..from + n]);
                                light.copy_from_slice(&s.light[from..from + n]);
                            }
                            None => {
                                blocks.fill(0);
                                light.fill(0xf0);
                            }
                        },
                    }
                }
            }
        }
    }
}

/// The directions of a face's plane (which axes its corners run along).
const TANGENTS: [[usize; 2]; 6] = [[0, 2], [0, 2], [0, 1], [0, 1], [2, 1], [2, 1]];
const SHADE: [f32; 7] = [0.5, 1.0, 0.8, 0.8, 0.6, 0.6, 1.0];

/// Everything a mesh needs to know about the states, laid out for the inner loop.
pub struct Models {
    pub states: Vec<State>,
    opaque: Vec<bool>,
    /// States that hide what is behind them: opaque ones, and leaves, whose holes are filled in here.
    hides: Vec<bool>,
    /// Full blocks standing in water, which hide each other's sides.
    wet: Vec<bool>,
    /// Water and lava themselves, and what they wash away.
    liquid: Vec<bool>,
    free: Vec<bool>,
    /// An opaque state used beyond the loaded world.
    pub edge: u16,
    atlas_cells: usize,
    atlas_size: usize,
    greens: Vec<[u8; 3]>,
    /// The bit of each tile that moves.
    moves: Vec<u64>,
}
impl Models {
    pub fn new(states: Vec<State>, atlas_size: usize, greens: Vec<[u8; 3]>) -> Self {
        let opaque: Vec<bool> = states.iter().map(|s| s.is(OPAQUE)).collect();
        let full = |quads: &[Laid]| (0..6u8).all(|d| quads.iter().any(|q| q.cull == d && q.dir == d && q.pos.iter().flatten().all(|v| [0, UNITS].contains(v)) && q.pos[0] != q.pos[2]));
        let hides = states.iter().map(|s| s.is(OPAQUE) || s.flags == CULL_SAME && full(&s.quads)).collect();
        let wet = states.iter().map(|s| s.is(FLUID) && s.quads.get(6..).is_some_and(full)).collect();
        let edge = opaque.iter().position(|&o| o).unwrap_or(0) as u16;
        let liquid = states.iter().map(|s| s.is(FLUID) && s.quads.len() <= 6).collect();
        let free = states.iter().map(|s| !s.is(FLUID | OPAQUE) && s.boxes.is_empty() && !["sign", "door", "ladder", "sugar_cane", "portal", "wall_banner"].iter().any(|n| s.name.contains(n))).collect();
        Self { states, opaque, hides, wet, liquid, free, edge, atlas_cells: atlas_size / CELL, atlas_size, greens, moves: Vec::new() }
    }
    /// Tells which tiles move, in the order of their bits.
    pub fn moving(mut self, tiles: impl Iterator<Item = u16>) -> Self {
        self.moves = vec![0; self.atlas_cells * self.atlas_cells];
        tiles.enumerate().for_each(|(i, t)| self.moves[t as usize] = 1 << i.min(63));
        self
    }
    /// Which of the greens is nearest to a colour.
    fn green(&self, c: [u8; 3]) -> u16 {
        let far = |g: &[u8; 3]| (0..3).map(|i| (g[i] as i32 - c[i] as i32).pow(2)).sum::<i32>();
        self.greens.iter().enumerate().min_by_key(|g| far(g.1)).map_or(0, |g| g.0 as u16)
    }
    /// Where a point of a tile lies on the atlas, 65535 = 1.
    pub fn uv(&self, tile: u16, uv: [u8; 2]) -> [u16; 2] {
        let t = tile as usize;
        let cell = [t % self.atlas_cells, t / self.atlas_cells];
        std::array::from_fn(|i| {
            let eighths = (cell[i] * CELL + GUTTER) * 8 + uv[i] as usize;
            (eighths * 65535 / (self.atlas_size * 8)) as u16
        })
    }
}

/// Working memory, kept by each worker thread.
pub struct Mesher {
    pub padded: Box<Padded>,
    groups: [Vec<Vertex>; GROUPS],
    /// Those of them for the view from afar: what cannot be joined, and what can, with where in the section each is.
    far: [Vec<Vertex>; GROUPS],
    flats: Vec<Flat>,
    /// For each direction and block the number of its flat face, from 1.
    faces: Box<[[u16; SECTION]; 6]>,
    seen: Box<[bool; SECTION]>,
    stack: Vec<u16>,
    /// The green of each 4×4 cell's turf.
    turf: [u16; 16],
    moves: u64,
}
impl Default for Mesher {
    fn default() -> Self {
        Self { padded: Padded::new(), groups: Default::default(), far: Default::default(), flats: Vec::new(), faces: Box::new([[0; SECTION]; 6]), seen: Box::new([false; SECTION]), stack: Vec::new(), turf: [0; 16], moves: 0 }
    }
}

/// A face as wide and high as its block, lying along two axes.
struct Flat {
    corners: [Vertex; 4],
    /// How bright and of what colour it is all over.
    light: [i16; 2],
    color: [u8; 3],
    block: u16,
    dir: u8,
    group: u8,
}
impl Flat {
    /// Whether one would not tell them apart from afar.
    fn like(&self, o: &Flat) -> bool {
        const NEAR: i32 = 28;
        let axis = [1, 1, 2, 2, 0, 0][self.dir as usize];
        self.group == o.group
            && self.corners[0].pos[axis] == o.corners[0].pos[axis]
            && self.corners.iter().zip(&o.corners).all(|(a, b)| a.uv == b.uv)
            && self.light.iter().zip(&o.light).all(|(a, b)| (a - b).abs() <= 12)
            && self.color.iter().zip(&o.color).all(|(a, b)| (*a as i32 - *b as i32).abs() <= NEAR)
    }
}
/// How many blocks a face stands for from afar, each way. Its picture is stretched as much.
const JOINED: usize = 2;
/// How far such a face reaches over its edges. Where the corner of one lies on the edge of another the GPU's rounding
/// would leave gaps between the two, through which the sky shines.
const LIP: i16 = 1;

struct Corner {
    sky: f32,
    block: f32,
    ao: f32,
}

impl Mesher {
    /// Meshes the section in `self.padded`; `base` is its lowest corner in blocks from the [`origin`].
    /// Without `fine` only the faces for the view from afar are kept, which then stand for the others too.
    pub fn build(&mut self, models: &Models, base: [i32; 3], tints: &[Tint; 16], fine: bool) -> Mesh {
        self.groups.iter_mut().chain(&mut self.far).for_each(Vec::clear);
        self.turf = tints.map(|t| models.green(t[0]));
        self.moves = 0;
        let mut opaque_count = 0;
        for y in 0..S as i32 {
            for z in 0..S as i32 {
                for x in 0..S as i32 {
                    let at = pad(x, y, z);
                    let id = self.padded.blocks[at];
                    if id == 0 {
                        continue;
                    }
                    opaque_count += models.opaque[id as usize] as usize;
                    self.block(models, base, tints, [x, y, z], at, id);
                }
            }
        }
        let mut mesh = Mesh { links: self.links(models, opaque_count), dark: self.padded.dark(), moves: self.moves, ..Default::default() };
        self.join();
        if !fine {
            self.groups.iter_mut().for_each(Vec::clear);
        }
        let total: usize = self.groups.iter().chain(&self.far).map(Vec::len).sum();
        mesh.vertices.reserve_exact(total);
        for (starts, groups) in [(&mut mesh.starts, &self.groups), (&mut mesh.far, &self.far)] {
            for (start, g) in starts.iter_mut().zip(groups) {
                *start = (mesh.vertices.len() / 4) as u32;
                mesh.vertices.extend_from_slice(g);
            }
            starts[GROUPS] = (mesh.vertices.len() / 4) as u32;
        }
        if !fine {
            mesh.starts = mesh.far;
        }
        mesh
    }

    /// Turns the flat faces into fewer, larger ones for the view from afar.
    fn join(&mut self) {
        let flats = std::mem::take(&mut self.flats);
        for i in 0..flats.len() {
            let first = &flats[i];
            let faces = &mut self.faces[first.dir as usize];
            // Taken already by one before.
            if faces[first.block as usize] != i as u16 + 1 {
                continue;
            }
            let [a, b] = TANGENTS[first.dir as usize];
            let step = [1, 256, 16];
            let at = |n: usize| [first.block as usize & 15, first.block as usize >> 8, first.block as usize >> 4 & 15][n];
            let alike = |u: usize, v: usize| {
                if at(a) + u > 15 || at(b) + v > 15 {
                    return None;
                }
                let n = faces[first.block as usize + u * step[a] + v * step[b]] as usize;
                (n > 0 && first.like(&flats[n - 1])).then(|| n - 1)
            };
            let wide = (1..JOINED).take_while(|&u| alike(u, 0).is_some()).count() + 1;
            let high = (1..JOINED).take_while(|&v| (0..wide).all(|u| alike(u, v).is_some())).count() + 1;
            let (mut color, mut light) = ([0u32; 3], [0i32; 2]);
            for (u, v) in (0..high).flat_map(|v| (0..wide).map(move |u| (u, v))) {
                let block = first.block as usize + u * step[a] + v * step[b];
                let f = &flats[faces[block] as usize - 1];
                (0..3).for_each(|c| color[c] += f.color[c] as u32);
                (0..2).for_each(|l| light[l] += f.light[l] as i32);
                faces[block] = 0;
            }
            let n = (wide * high) as u32;
            let mut out = first.corners;
            let low = [a, b].map(|axis| out.iter().map(|c| c.pos[axis]).min().unwrap_or(0));
            // Water would show the strips where two lie over each other.
            let lip = if (first.group as usize) < PLANT_GROUP { LIP } else { 0 };
            for c in &mut out {
                for (i, (axis, blocks)) in [(a, wide), (b, high)].into_iter().enumerate() {
                    c.pos[axis] += if c.pos[axis] > low[i] { (blocks as i16 - 1) * UNITS + lip } else { -lip };
                }
                let [sky, block] = light.map(|l| (l / n as i32) as i16);
                c.light = sky * 128 + block;
                (0..3).for_each(|i| c.color[i] = (color[i] / n) as u8);
            }
            self.far[first.group as usize].extend_from_slice(&out);
        }
        self.flats = flats;
        self.flats.clear();
    }

    /// As `build`, but a dark section is only looked at, not turned into faces.
    pub fn glance(&mut self, models: &Models, base: [i32; 3], tints: &[Tint; 16], fine: bool) -> Mesh {
        if !self.padded.dark() {
            return self.build(models, base, tints, fine);
        }
        let opaque = (0..SECTION as i32).filter(|i| models.opaque[self.padded.blocks[pad(i & 15, i >> 8, i >> 4 & 15)] as usize]).count();
        // Solid rock amid rock has no faces to ask for, and neither has air.
        let held = self.padded.blocks.iter().any(|&b| !models.hides[b as usize]) && (0..SECTION as i32).any(|i| self.padded.blocks[pad(i & 15, i >> 8, i >> 4 & 15)] != 0);
        Mesh { links: self.links(models, opaque), dark: true, held, ..Default::default() }
    }

    fn block(&mut self, m: &Models, base: [i32; 3], tints: &[Tint; 16], p: [i32; 3], at: usize, id: u16) {
        let state = &m.states[id as usize];
        let mut quads = &state.quads[..];
        if state.is(FLUID) {
            self.fluid(m, state, base, tints, p, at);
            quads = quads.get(6..).unwrap_or_default();
            if quads.is_empty() {
                return;
            }
        }
        // Bit per neighbour that hides the faces toward it.
        let mut hidden = 0u8;
        for (d, step) in STEPS.iter().enumerate() {
            let n = self.padded.blocks[(at as i32 + step) as usize] as usize;
            if m.hides[n] || (n == id as usize && m.wet[n]) || (state.is(CULL_SAME) && !state.is(FLUID) && n != 0 && m.states[n].group == state.group) {
                hidden |= 1 << d;
            }
        }
        if hidden == 0x3f && quads.iter().all(|q| q.cull < 6) {
            return;
        }
        // What sways under water cannot be made out from afar, and of a bed of flowers only the petals can.
        let drowned = state.is(FLUID) && state.boxes.is_empty();
        let bed = state.is(SMALL) && quads.len() > 8;
        for q in quads {
            if q.cull < 6 && hidden >> q.cull & 1 != 0 {
                continue;
            }
            let group = if state.is(TRANSLUCENT) && !state.is(FLUID) {
                TRANSLUCENT_GROUP
            } else if state.is(CUTOUT) || state.is(FLUID) {
                if q.dir == 6 || state.is(SMALL) || drowned { PLANT_GROUP } else { CUTOUT_GROUP }
            } else {
                q.dir as usize
            };
            self.quad(m, base, tints, p, at, q.face, (q.tile, q.tint), group, !drowned && (!bed || q.dir == 1));
        }
    }

    fn fluid(&mut self, m: &Models, state: &State, base: [i32; 3], tints: &[Tint; 16], p: [i32; 3], at: usize) {
        let same = |n: usize| m.states[self.padded.blocks[n] as usize].group == state.group;
        let above = (at as i32 + STEPS[1]) as usize;
        // The surface at the corners: north-west, north-east, south-west, south-east.
        let tops: [i16; 4] = if same(above) {
            [UNITS; 4]
        } else {
            std::array::from_fn(|i| self.surface(m, state.group, at, [i as i32 % 2, i as i32 / 2]))
        };
        let full = tops == [UNITS; 4];
        let faces: [Option<(Face, u16, u8)>; 6] = std::array::from_fn(|d| {
            let n = (at as i32 + STEPS[d]) as usize;
            // Side and bottom faces vanish against rock; the surface is lower than the block above, so it stays.
            if same(n) || (m.opaque[self.padded.blocks[n] as usize] && (d != 1 || full)) {
                return None;
            }
            let l = state.quads.get(d)?;
            let mut q = *l.face;
            q.pos.iter_mut().filter(|c| c[1] > 0).for_each(|c| c[1] = tops[(c[0] > 0) as usize + (c[2] > 0) as usize * 2]);
            Some((q, l.tile, l.tint))
        });
        let group = if state.is(TRANSLUCENT) { Some(TRANSLUCENT_GROUP) } else { None };
        for (d, q) in faces.iter().enumerate() {
            if let Some((q, tile, tint)) = q {
                self.quad(m, base, tints, p, at, q, (*tile, *tint), group.unwrap_or(d), true);
            }
        }
    }

    /// The height of a liquid at a corner: the mean of the four blocks that meet there, sources counting most.
    fn surface(&self, m: &Models, group: u16, at: usize, corner: [i32; 2]) -> i16 {
        let (mut sum, mut count) = (0, 0);
        for i in 0..4 {
            let n = at as i32 + (corner[0] + i % 2 - 1) * STEPS[5] + (corner[1] + i / 2 - 1) * STEPS[3];
            let s = &m.states[self.padded.blocks[n as usize] as usize];
            if s.is(FLUID) && s.group == group {
                if m.states[self.padded.blocks[(n + STEPS[1]) as usize] as usize].group == group {
                    return UNITS;
                }
                let h = s.fluid_height as i32;
                let weight = if h >= 26 { 10 } else { 1 };
                (sum, count) = (sum + h * weight, count + weight);
            } else if s.boxes.is_empty() {
                count += 1;
            }
        }
        (sum / count.max(1)) as i16
    }

    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn quad(&mut self, m: &Models, base: [i32; 3], tints: &[Tint; 16], p: [i32; 3], at: usize, q: &Face, (tile, tint): (u16, u8), group: usize, afar: bool) {
        let shade = if q.shade != 0 { SHADE[q.dir as usize] } else { 1.0 };
        let cell = ((p[2] >> 2) * 4 + (p[0] >> 2)) as usize;
        let (tint, tile) = match tint {
            0 => ([255.0; 3], tile),
            TURF => ([255.0; 3], tile + self.turf[cell]),
            t => (tints[cell][t as usize - 1].map(f32::from), tile),
        };
        self.moves |= m.moves.get(tile as usize).copied().unwrap_or(0);
        let mut out = [Vertex { pos: [0; 3], light: 0, uv: [0; 2], color: [255; 4] }; 4];
        let mut bright = [0.0; 4];
        for (i, v) in out.iter_mut().enumerate() {
            let c = if q.cull < 6 && q.dir == q.cull {
                self.smooth(m, at, q.dir as usize, q.pos[i])
            } else {
                let l = self.padded.light[at];
                Corner { sky: (l >> 4) as f32, block: (l & 15) as f32, ao: 1.0 }
            };
            v.pos = std::array::from_fn(|a| ((base[a] + p[a]) * UNITS as i32) as i16 + q.pos[i][a]);
            v.light = (c.sky * 8.0) as i16 * 128 + (c.block * 8.0) as i16;
            v.uv = m.uv(tile, q.uv[i]);
            let k = shade * c.ao;
            v.color = [(tint[0] * k) as u8, (tint[1] * k) as u8, (tint[2] * k) as u8, 255];
            bright[i] = c.ao * 16.0 + c.sky.max(c.block);
        }
        let [a, b] = TANGENTS[q.dir.min(5) as usize];
        let (low, high) = (|axis: usize| q.pos.iter().all(|c| c[axis] == 0 || c[axis] == UNITS), |axis: usize| q.pos.iter().filter(|c| c[axis] == 0).count() == 2);
        let normal = 3 - a - b;
        let block = (p[1] << 8 | p[2] << 4 | p[0]) as usize;
        if afar && q.dir < 6 && low(a) && low(b) && high(a) && high(b) && q.pos.iter().all(|c| c[normal] == q.pos[0][normal]) && self.faces[q.dir as usize][block] == 0 && self.flats.len() < u16::MAX as usize {
            let mean = |of: fn(&Vertex) -> i32| out.iter().map(of).sum::<i32>() / 4;
            let color = [mean(|v| v.color[0] as i32) as u8, mean(|v| v.color[1] as i32) as u8, mean(|v| v.color[2] as i32) as u8];
            self.flats.push(Flat { corners: out, light: [mean(|v| (v.light >> 7) as i32) as i16, mean(|v| (v.light & 127) as i32) as i16], color, block: block as u16, dir: q.dir, group: group as u8 });
            self.faces[q.dir as usize][block] = self.flats.len() as u16;
        } else if afar {
            self.far[group].extend_from_slice(&out);
        }
        // Split the quad along its brighter diagonal, or occlusion shows as a crease.
        if bright[0] + bright[2] < bright[1] + bright[3] {
            out.rotate_left(1);
        }
        self.groups[group].extend_from_slice(&out);
    }

    /// Light at a corner of a face on the block's edge: the average of the four cells that meet there.
    fn smooth(&self, m: &Models, at: usize, dir: usize, pos: [i16; 3]) -> Corner {
        let front = at as i32 + STEPS[dir];
        let [a, b] = TANGENTS[dir].map(|axis| {
            let step = [1, (PAD * PAD) as i32, PAD as i32][axis];
            if pos[axis] * 2 >= UNITS { step } else { -step }
        });
        let solid = |i: i32| m.opaque[self.padded.blocks[i as usize] as usize];
        let (sa, sb) = (solid(front + a), solid(front + b));
        // Behind two solid sides the corner cell is out of sight.
        let cells = [(front, solid(front)), (front + a, sa), (front + b, sb), (front + a + b, (sa && sb) || solid(front + a + b))];
        let (mut sky, mut block, mut open, mut dark) = (0, 0, 0, 0);
        for (i, solid) in cells {
            if solid {
                dark += 1;
            } else {
                let l = self.padded.light[i as usize];
                sky += (l >> 4) as i32;
                block += (l & 15) as i32;
                open += 1;
            }
        }
        let n = open.max(1) as f32;
        Corner { sky: sky as f32 / n, block: block as f32 / n, ao: 1.0 - dark as f32 * 0.2 }
    }

    /// Floods the section's open space to find which faces it joins.
    fn links(&mut self, m: &Models, opaque: usize) -> Links {
        // Fewer opaque blocks than one layer cannot separate two faces.
        if opaque < S * S {
            return Links(!0);
        }
        if opaque == SECTION {
            return Links(0);
        }
        let mut out = 0u64;
        for i in 0..SECTION {
            let (x, y, z) = (i & 15, i >> 8, i >> 4 & 15);
            self.seen[i] = m.opaque[self.padded.blocks[pad(x as i32, y as i32, z as i32)] as usize];
        }
        for start in 0..SECTION {
            let on_edge = |i: usize| {
                let (x, y, z) = (i & 15, i >> 8, i >> 4 & 15);
                (y == 0) as u64 | ((y == 15) as u64) << 1 | ((z == 0) as u64) << 2 | ((z == 15) as u64) << 3 | ((x == 0) as u64) << 4 | ((x == 15) as u64) << 5
            };
            if self.seen[start] || on_edge(start) == 0 {
                continue;
            }
            self.seen[start] = true;
            self.stack.push(start as u16);
            let mut faces = 0u64;
            while let Some(i) = self.stack.pop() {
                let i = i as usize;
                let edge = on_edge(i);
                faces |= edge;
                for (d, step) in [-256i32, 256, -16, 16, -1, 1].into_iter().enumerate() {
                    if edge >> d & 1 == 0 {
                        let n = (i as i32 + step) as usize;
                        if !self.seen[n] {
                            self.seen[n] = true;
                            self.stack.push(n as u16);
                        }
                    }
                }
            }
            for a in 0..6 {
                if faces >> a & 1 != 0 {
                    out |= faces << (a * 6);
                }
            }
        }
        Links(out)
    }
}

/// [`DIRS`] as offsets in a padded section.
const STEPS: [i32; 6] = {
    let mut out = [0; 6];
    let mut i = 0;
    while i < 6 {
        out[i] = DIRS[i][0] + DIRS[i][1] * (PAD * PAD) as i32 + DIRS[i][2] * PAD as i32;
        i += 1;
    }
    out
};

/// A box's six faces with textures laid as Minecraft lays them. `b` is min and max in 1/32 block.
pub fn box_quads(b: [i16; 6], tiles: [u16; 6], tint: [u8; 6]) -> Vec<Quad> {
    (0..6)
        .map(|d| {
            let [x0, y0, z0, x1, y1, z1] = b;
            let pos = match d {
                0 => [[x0, y0, z1], [x0, y0, z0], [x1, y0, z0], [x1, y0, z1]],
                1 => [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
                2 => [[x1, y1, z0], [x1, y0, z0], [x0, y0, z0], [x0, y1, z0]],
                3 => [[x0, y1, z1], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1]],
                4 => [[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]],
                _ => [[x1, y1, z1], [x1, y0, z1], [x1, y0, z0], [x1, y1, z0]],
            };
            let axis = [1, 1, 2, 2, 0, 0][d];
            let on_edge = if d & 1 == 0 { b[axis] == 0 } else { b[axis + 3] == UNITS };
            Quad { pos, uv: pos.map(|c| project_uv(d, c)), tile: tiles[d], cull: if on_edge { d as u8 } else { 6 }, dir: d as u8, tint: tint[d], shade: 1 }
        })
        .collect()
}

/// Texture coordinates of a point on a face, in 1/8 texel, when a model gives none.
pub fn project_uv(d: usize, [x, y, z]: [i16; 3]) -> [u8; 2] {
    let (u, v) = match d {
        0 => (x, 32 - z),
        1 => (x, z),
        2 => (32 - x, 32 - y),
        3 => (x, 32 - y),
        4 => (z, 32 - y),
        _ => (32 - z, 32 - y),
    };
    [(u * 4).clamp(0, 128) as u8, (v * 4).clamp(0, 128) as u8]
}

#[cfg(test)]
mod tests {
    use super::*;
    fn models() -> Models {
        let cube = |flags| State { flags, group: 1, quads: lay(box_quads([0, 0, 0, 32, 32, 32], [0; 6], [0; 6])), ..Default::default() };
        Models::new(vec![State::default(), cube(OPAQUE), State { group: 2, fluid_height: 28, ..cube(FLUID | TRANSLUCENT) }], 64, Vec::new())
    }
    fn mesh(set: &[([usize; 3], u16)]) -> Mesh {
        let mut c = Column { x: 0, z: 0, sections: vec![Some(Section::new(15)), Some(Section::new(15)), None], tints: [[[255; 3]; 3]; 16], ..Default::default() };
        for &([x, y, z], id) in set {
            c.sections[y / 16].as_mut().unwrap().blocks[index(x, y % 16, z)] = id;
        }
        let air = Column { sections: vec![None; 3], ..c.clone() };
        let mut m = Mesher::default();
        let mut around = [Some(&air); 9];
        around[4] = Some(&c);
        m.padded.fill(&around, 1, 1);
        m.build(&models(), [0, 0, 0], &c.tints, true)
    }
    #[test]
    fn a_lone_block_has_six_faces_that_look_outward() {
        let m = mesh(&[([5, 20, 5], 1)]);
        assert_eq!(m.starts, [0, 1, 2, 3, 4, 5, 6, 6, 6, 6, 6]);
        // Alone it looks the same from afar.
        assert_eq!(m.far, m.starts.map(|s| s + 6));
        for (d, q) in m.vertices.chunks_exact(4).take(6).enumerate() {
            let p = |i: usize| q[i].pos.map(i32::from);
            let e = |a: [i32; 3], b: [i32; 3]| [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let (a, b) = (e(p(0), p(1)), e(p(1), p(2)));
            let n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
            assert_eq!(n.map(i32::signum), DIRS[d], "face {d}");
        }
    }
    #[test]
    fn faces_between_blocks_are_dropped() {
        assert_eq!(mesh(&[([5, 20, 5], 1), ([6, 20, 5], 1)]).starts[GROUPS], 10);
        // Across a section border too: the block below is in another section.
        assert_eq!(mesh(&[([5, 16, 5], 1), ([5, 15, 5], 1)]).starts[GROUPS], 5);
    }
    #[test]
    fn from_afar_neighbours_that_look_alike_are_one_face() {
        // A floor of 6 by 5 blocks: its top in joined faces covers the same ground, and none twice.
        let floor: Vec<_> = (0..30).map(|i| ([4 + i % 6, 20, 3 + i / 6], 1)).collect();
        let m = mesh(&floor);
        let top = |g: &[u32; GROUPS + 1]| m.vertices[g[1] as usize * 4..g[2] as usize * 4].to_vec();
        let area = |v: &[Vertex], lip: i16| v.chunks_exact(4).map(|q| [0, 2].map(|a| (q.iter().map(|c| c.pos[a]).max().unwrap() - q.iter().map(|c| c.pos[a]).min().unwrap() - 2 * lip) as i32).iter().product::<i32>()).sum::<i32>();
        let (near, far) = (top(&m.starts), top(&m.far));
        assert_eq!((near.len() / 4, area(&near, 0)), (30, 30 * 32 * 32));
        assert_eq!((far.len() / 4, area(&far, LIP)), (9, 30 * 32 * 32));
        // Different blocks stay apart.
        let mixed = mesh(&[([5, 20, 5], 1), ([6, 20, 5], 2)]);
        assert_eq!(mixed.far[GROUPS] - mixed.far[0], mixed.starts[GROUPS]);
    }
    #[test]
    fn water_joins_and_has_a_low_surface() {
        let m = mesh(&[([5, 20, 5], 2), ([5, 21, 5], 2)]);
        assert_eq!(m.starts[GROUPS] - m.starts[TRANSLUCENT_GROUP], 10);
        // Alone, its corners sink toward the air around: 10 parts of 28 to 3 of nothing.
        assert_eq!(m.vertices.iter().map(|v| v.pos[1]).max(), Some(5 * 32 + 21));
        // In a pool the middle lies flat at its full height.
        let pool: Vec<_> = (0..9).map(|i| ([5 + i % 3, 20, 5 + i / 3], 2)).collect();
        assert_eq!(mesh(&pool).vertices.iter().map(|v| v.pos[1]).max(), Some(4 * 32 + 28));
    }
    #[test]
    fn a_spring_in_a_wall_runs_and_a_closed_pool_does_not() {
        let runs = |hole: bool| {
            let mut c = Column { x: 0, z: 0, sections: vec![Some(Section::new(15)), None, None], tints: [[[255; 3]; 3]; 16], ..Default::default() };
            let s = c.sections[0].as_mut().unwrap();
            s.blocks.fill(1);
            s.blocks[index(8, 8, 8)] = 2;
            if hole {
                s.blocks[index(8, 8, 9)] = 0;
            }
            let mut p = Padded::new();
            let mut around = [None; 9];
            around[4] = Some(&c);
            p.fill(&around, 0, 1);
            let mut all = Vec::new();
            p.runs(&models(), |at| all.push(at));
            all
        };
        assert_eq!((runs(true), runs(false)), (vec![[8, 8, 8]], vec![]));
    }
    #[test]
    fn a_wall_separates_the_faces_on_its_two_sides() {
        let wall: Vec<_> = (0..256).map(|i| ([8, 16 + i / 16, i % 16], 1)).collect();
        let l = mesh(&wall).links;
        assert!(!l.connects(4, 5) && l.connects(4, 1) && l.connects(5, 1));
        assert!(mesh(&wall[1..]).links.connects(4, 5));
    }
    #[test]
    fn corners_beside_a_wall_are_darker() {
        let floor = mesh(&[([5, 20, 5], 1), ([6, 21, 5], 1)]);
        let top = &floor.vertices[floor.starts[1] as usize * 4..][..4];
        assert!(top.iter().any(|v| v.color[0] < 220) && top.iter().any(|v| v.color[0] == 255));
    }
}
