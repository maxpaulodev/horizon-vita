//! Draws the sky, the terrain, everything that moves, the hand and the overlay.
use crate::gl::*;
use crate::stream::{At, Map, Quick, Set};
use horizon_vita_core::cull::{Culler, Frustum, Open};
use horizon_vita_core::format::{CELL, FRAME, GUTTER, Header, Moving as Strip};
use horizon_vita_core::math::{self, Vec3};
use horizon_vita_core::mesh::{CLEAR_GROUP, CUTOUT_GROUP, GROUPS, LIQUID_GROUP, Links, MAX_QUADS, Mesh, PLANT_GROUP, SHEET_GROUP, Vertex, origin};
use horizon_vita_core::art::Picture;
use horizon_vita_core::models::{self, Vertex as Corner};
use horizon_vita_core::{art, font};
use horizon_vita_core::far::{self, Key};
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::hash::BuildHasherDefault;

pub const WIDTH: i32 = 960;
pub const HEIGHT: i32 = 544;
/// Vertex bytes sent to the GPU in one frame, so that arriving terrain does not stall it.
const UPLOAD: usize = 384 << 10;
const MIPS: usize = 4;

macro_rules! shader {
    ($name:literal) => {{
        #[cfg(target_os = "vita")]
        let text = include_str!(concat!("../shaders/", $name, ".cg"));
        #[cfg(not(target_os = "vita"))]
        let text = include_str!(concat!("../shaders/", $name, ".glsl"));
        text
    }};
}

struct Section {
    /// What stands for all its faces from afar.
    buffer: u32,
    far: [u32; GROUPS + 1],
    /// All of them, while it is near: a buffer of their own, to be let go of without meshing anything again.
    near: Option<(u32, [u32; GROUPS + 1])>,
    /// The frame it was last looked for, where no sky shines.
    seen: u32,
    /// Its textures that move.
    moves: u64,
}
impl Section {
    /// `joined`: with what stands for its faces from afar, if it has all of them too.
    fn new(mesh: &Mesh, frame: u32, joined: bool) -> Option<Self> {
        if mesh.vertices.is_empty() {
            return None;
        }
        let split = if mesh.starts == mesh.far { 0 } else { mesh.starts[GROUPS] };
        let (near, far) = mesh.vertices.split_at(split as usize * 4);
        let there = joined || split == 0;
        Some(Self {
            buffer: if there { buffer(ARRAY_BUFFER, far, STATIC_DRAW) } else { 0 },
            far: if there { mesh.far.map(|q| q - split) } else { [0; GROUPS + 1] },
            near: (split > 0).then(|| (buffer(ARRAY_BUFFER, near, STATIC_DRAW), mesh.starts)),
            seen: frame,
            moves: mesh.moves,
        })
    }
    fn delete(self) {
        if self.buffer != 0 {
            unsafe { glDeleteBuffers(1, &self.buffer) };
        }
        if let Some((near, _)) = self.near {
            unsafe { glDeleteBuffers(1, &near) };
        }
    }
}
struct Meshed {
    sections: Vec<Option<Section>>,
    links: Vec<Links>,
    /// A bit for each section without the sky's light, and for those whose faces are not here.
    dark: u64,
    held: u64,
    /// Far land is still drawn in its place.
    ghost: bool,
    /// All of its faces were here once. New ones that come later take the place of old ones, not of far land.
    whole: bool,
}
/// A tile of far land.
struct Afar {
    buffer: u32,
    starts: [u32; 6],
    /// Heights it lies between, in blocks.
    low: f32,
    high: f32,
    /// Its columns that are drawn block by block instead.
    hidden: u64,
    /// Whether it is, or only waits to take the place of others.
    drawn: bool,
}
/// Frames a dark section is kept after it was last in sight, and how often that is looked into.
const KEEP: u32 = 900;
const SWEEP: u32 = 128;
/// Blocks from the eye beyond which plants and the like are left out.
pub const PLANTS: [f32; 3] = [32.0, 64.0, 96.0];
/// From here on neighbouring faces that look alike are drawn as one: a block is 8 pixels wide there.
const JOINED: f32 = 48.0;
/// How far from the eye textures are seen to move.
const STIRS: f32 = 56.0;
/// Columns around the eye whose dark sections are fetched before one turns to them.
const NEAR: i32 = 4;

struct Terrain {
    program: Program,
    viewproj: i32,
    origin: i32,
    fog: i32,
    sky: i32,
    bright: i32,
    least: i32,
    fog_color: i32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub sections: u32,
    pub draws: u32,
    pub quads: u32,
    /// The same by pass: solid, with holes, seen through.
    pub by: [u32; 3],
    /// And of far land.
    pub far: u32,
}

/// A picture sheet the overlay and moving things are drawn from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sheet {
    Font,
    Atlas,
    Art,
}

/// The triangles of moving things, relative to the eye, gathered anew each frame.
#[derive(Default)]
pub struct Moving {
    /// Solid, from the art sheet and from the block atlas.
    pub art: Vec<Corner>,
    pub atlas: Vec<Corner>,
    /// Not seen themselves: no water is drawn behind them.
    pub lids: Vec<Corner>,
    /// Blended, over everything.
    pub glass: Vec<Corner>,
    /// In the hand: in front of all, in eye space.
    pub hand_art: Vec<Corner>,
    pub hand_atlas: Vec<Corner>,
}

pub struct Scene {
    pub eye: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub radius: i32,
    /// How far one sees, in blocks, where far land goes on from what is there block by block.
    pub reach: Option<f32>,
    /// 0 night, 1 day.
    pub daylight: f32,
    /// How much the dark is lifted, 0 to 1.
    pub bright: f32,
    /// The light there is anywhere, and how well one sees by night.
    pub least: f32,
    pub night: f32,
    /// What lies thickly before the eyes.
    pub haze: Option<Haze>,
    /// How far grass and flowers are drawn.
    pub plants: f32,
    /// In ticks, for the sun, the moon and the stars.
    pub time: f32,
    pub under_water: bool,
    /// How the steps move the view.
    pub sway: math::Mat4,
    /// How much wider than usual the view is.
    pub wide: f32,
    /// How hard it rains and thunders, 0 to 1.
    pub rain: f32,
    pub thunder: f32,
}

/// Lava or powder snow around the head, or blindness: from where to where it takes all, its own colour if it has one, and how
/// far it takes the light (`FogEnvironment`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Haze {
    pub near: f32,
    pub far: f32,
    pub color: Option<Vec3>,
    pub dark: f32,
}
/// Beyond this the open sky still shows.
const THICK: f32 = 64.0;

#[repr(C)]
#[derive(Clone, Copy)]
struct HudVertex {
    pos: [f32; 2],
    uv: [f32; 2],
    color: [u8; 4],
}

pub struct Renderer {
    passes: [Terrain; 3],
    /// The same without textures. The game goes on without far land if there is none.
    plain: Option<Terrain>,
    hud: Program,
    models: Program,
    models_at: [i32; 3],
    atlas: u32,
    atlas_size: usize,
    /// The textures that move, what each shows, and which are in sight.
    moves: Vec<Strip>,
    shown: Vec<(usize, u32)>,
    stirring: u64,
    font: u32,
    art: u32,
    /// The maps that are on it: number, how often it had changed, and the frame it was last seen in.
    charts: Vec<(u32, u32, u32)>,
    /// One for each list of moving things and the sky. vitaGL keeps an attribute's place in a buffer in 16 bits, so
    /// what is drawn has to start at a buffer's beginning.
    moving_buffers: [u32; 7],
    pub moving: Moving,
    sky: Vec<Corner>,
    quads: u32,
    /// Two of them take turns: a screen may be drawn in two parts.
    hud_buffers: [u32; 2],
    /// For a figure on the overlay.
    figure_buffers: [u32; 2],
    text: Vec<HudVertex>,
    /// Which sheet the overlay's corners from here on use.
    runs: Vec<(Sheet, usize)>,
    /// Pictures, and what lies on them, until the next settling.
    late: [Vec<HudVertex>; 2],
    columns: Map<Meshed>,
    far: HashMap<Key, Afar, BuildHasherDefault<Quick>>,
    /// Those of them in sight, and the view they were found in.
    sights: Vec<Key>,
    frustum: Frustum,
    /// Paints whatever nothing is drawn on in a colour that nothing has, to find holes.
    #[cfg(not(target_os = "vita"))]
    pub bare: bool,
    /// Whether columns have come whole or gone since that was last asked.
    pub arrived: bool,
    uploads: VecDeque<(At, usize, Mesh)>,
    culler: Culler,
    /// Looks all around, for what is held back.
    scout: Culler,
    /// Where the culler has been, and how it looked.
    pub open: Open,
    projection: math::Mat4,
    fog: [f32; 3],
    /// Whether faces that look alike are drawn as one from afar.
    pub joined: bool,
    /// Where it last looked from, and whether anything has changed since.
    scouted: ([i32; 3], bool),
    frame: u32,
    /// Sections held back that somebody could see now.
    pub wanted: Vec<(At, u64)>,
    min_section: i32,
    sections: i32,
}

/// Mip levels made in each cell alone; past the fourth the gutter would no longer keep neighbours apart.
fn mips(base: &[u8], size: usize) -> Vec<Vec<u8>> {
    let mut out = vec![base.to_vec()];
    // The PC's GLES wants the chain down to one pixel.
    let count = if cfg!(target_os = "vita") { MIPS } else { size.ilog2() as usize + 1 };
    for level in 1..count {
        let (from, w) = (&out[level - 1], size >> (level - 1));
        let mut px = Vec::with_capacity(from.len() / 4);
        for y in (0..w).step_by(2) {
            for x in (0..w).step_by(2) {
                let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(a, b)| &from[((y + b) * w + x + a) * 4..][..4]);
                let alpha: u32 = four.iter().map(|p| p[3] as u32).sum();
                for c in 0..3 {
                    // Clear pixels lend no colour, or leaves get dark rims.
                    let sum: u32 = four.iter().map(|p| p[c] as u32 * p[3] as u32).sum();
                    px.push(sum.checked_div(alpha).unwrap_or(four[0][c] as u32) as u8);
                }
                // Rounded up a little, so that far leaves do not thin out.
                px.push(if alpha == 1020 { 255 } else { (alpha * 5 / 16).min(255) as u8 });
            }
        }
        out.push(px);
    }
    out
}

/// A dome from the haze up to the open sky, the stars, the sun and the moon.
fn sky(out: &mut Vec<Corner>, time: f32, haze: Vec3, dusk: Option<[f32; 4]>, day: f32, rain: f32) {
    use horizon_vita_core::clock;
    use std::f32::consts::TAU;
    const FAR: f32 = 90.0;
    let uv = art::picture(Picture::White).uv(0.5, 0.5);
    let byte = |c: Vec3| models::tinted(c, 1.0, 255);
    let angle = clock::angle(time) * TAU;
    // The sun goes over from the east, +x, to the west.
    let sun = [-angle.sin(), angle.cos(), 0.0f32];
    let clear = [0.34 * day, 0.55 * day, 0.95 * day];
    // Clouds from one end to the other.
    let zenith: Vec3 = std::array::from_fn(|i| clear[i] + (haze[i] * 0.8 - clear[i]) * rain);
    let ring = |i: i32, up: f32| {
        let a = i as f32 / 16.0 * TAU;
        [a.cos() * FAR * (1.0 - up * up).sqrt(), up * FAR, a.sin() * FAR * (1.0 - up * up).sqrt()]
    };
    let shade = |i: i32, up: f32| -> Vec3 {
        let base: Vec3 = std::array::from_fn(|c| haze[c] + (zenith[c] - haze[c]) * (up * 1.6).min(1.0));
        let Some(d) = dusk else { return base };
        let toward = ((i as f32 / 16.0 * TAU).cos() * sun[0].signum()).max(0.0).powi(2) * (1.0 - up * 2.2).max(0.0) * d[3];
        std::array::from_fn(|c| base[c] + (d[c] - base[c]) * toward)
    };
    for (low, high) in [(-0.12, 0.03), (0.03, 0.2), (0.2, 0.5), (0.5, 1.0)] {
        for i in 0..16 {
            for (i, up) in [(i, high), (i, low), (i + 1, low), (i + 1, high)] {
                out.push(Corner { pos: ring(i, up), uv, color: byte(shade(i, up.max(0.0))) });
            }
        }
    }
    // Their own axes: along the path, and north.
    let along = [sun[1], -sun[0], 0.0];
    let mut disc = |to: Vec3, side: f32, up: f32, half: f32, p: Option<art::Patch>, alpha: u8| {
        let north = [0.0, 0.0, 1.0];
        let at: Vec3 = std::array::from_fn(|i| to[i] * FAR * 0.95 + along[i] * side + north[i] * up);
        let corners = [(-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0), (1.0, 1.0)].map(|(a, b): (f32, f32)| std::array::from_fn(|i| at[i] + (along[i] * a + north[i] * b) * half));
        models::card(out, corners, p.unwrap_or(art::picture(Picture::White)), [255, 255, 255, alpha]);
    };
    let stars = clock::stars(time) * (1.0 - rain);
    let seen = ((1.0 - rain) * 255.0) as u8;
    if stars > 0.02 {
        for i in 0..90 {
            // Spread over the whole turning sky, by the golden angle.
            let h = 1.0 - (i as f32 + 0.5) / 45.0;
            let a = i as f32 * 2.399_963;
            let r = (1.0 - h * h).sqrt();
            let v = [a.cos() * r, h, a.sin() * r];
            let to: Vec3 = std::array::from_fn(|k| along[k] * v[0] + sun[k] * v[1] + if k == 2 { v[2] } else { 0.0 });
            if to[1] > -0.05 {
                disc(to, 0.0, 0.0, 0.22 + (i % 5) as f32 * 0.05, None, (stars * 2.0 * 230.0) as u8);
            }
        }
    }
    // The game's own pictures have much of nothing around the disc.
    let (big, small) = if horizon_vita_core::pack::pack().is_some() { (25.6, 17.1) } else { (11.0, 7.5) };
    disc(sun, 0.0, 0.0, big, Some(art::picture(Picture::Sun)), seen);
    disc(sun.map(|v| -v), 0.0, 0.0, small, Some(art::picture(Picture::Moon)), seen);
}

impl Renderer {
    pub fn new(h: &Header) -> Result<Self, String> {
        let terrain = |name: &str, define: &str| -> Result<Terrain, String> {
            let program = Program::new(name, shader!("terrain.vert"), &format!("{define}{}", shader!("terrain.frag")), &[c"aPosition", c"aLight", c"aTexcoord", c"aColor"])?;
            Ok(Terrain { viewproj: program.uniform(c"viewproj"), origin: program.uniform(c"origin"), fog: program.uniform(c"fog"), sky: program.uniform(c"sky"), bright: program.uniform(c"bright"), least: program.uniform(c"least"), fog_color: program.uniform(c"fogColor"), program })
        };
        let passes = [terrain("terrain", "")?, terrain("plants", "#define CUTOUT\n")?, terrain("water", "#define WATER\n")?];
        let plain = terrain("far land", "#define FAR\n").map_err(|e| crate::platform::log(&format!("no far land: {e}"))).ok();
        let hud = Program::new("overlay", shader!("hud.vert"), shader!("hud.frag"), &[c"aPosition", c"aTexcoord", c"aColor"])?;
        let models = Program::new("models", shader!("models.vert"), shader!("models.frag"), &[c"aPosition", c"aTexcoord", c"aColor"])?;
        let models_at = [models.uniform(c"viewproj"), models.uniform(c"fog"), models.uniform(c"fogColor")];
        let index: Vec<u16> = (0..MAX_QUADS).flat_map(|q| [0, 1, 2, 0, 2, 3].map(|i| (q * 4 + i) as u16)).collect();
        let quads = buffer(ELEMENT_ARRAY_BUFFER, &index, STATIC_DRAW);
        let atlas = texture(&mips(&h.atlas, h.atlas_size as usize), [h.atlas_size as usize; 2], LINEAR_MIPMAP_NEAREST);
        let font = texture(&[font::sheet()], [font::side(); 2], NEAREST);
        let art = texture(&[art::sheet()], art::size(), NEAREST);
        crate::platform::log("start: textures");
        let (mut hud_buffers, mut figure_buffers, mut moving_buffers) = ([0; 2], [0; 2], [0; 7]);
        unsafe {
            glGenBuffers(2, hud_buffers.as_mut_ptr());
            glGenBuffers(2, figure_buffers.as_mut_ptr());
            glGenBuffers(7, moving_buffers.as_mut_ptr());
        }
        Ok(Self { passes, plain, far: HashMap::default(), sights: Vec::new(), frustum: Frustum::everywhere(), #[cfg(not(target_os = "vita"))] bare: false, arrived: false, hud, models, models_at, atlas, atlas_size: h.atlas_size as usize, moves: h.moves.clone(), shown: vec![(0, 0); h.moves.len()], stirring: 0, font, art, charts: Vec::new(), moving_buffers, moving: Moving::default(), sky: Vec::new(), quads, hud_buffers, figure_buffers, text: Vec::new(), runs: Vec::new(), late: Default::default(), columns: Map::default(), uploads: VecDeque::new(), culler: Culler::default(), scout: Culler::default(), open: Open::default(), projection: math::moved([0.0; 3]), fog: [0.0, 1.0, 0.0], joined: true, scouted: ([i32::MAX; 3], true), frame: 0, wanted: Vec::new(), min_section: h.min_section, sections: h.sections as i32 })
    }

    /// The place of a map on the art sheet, whose lowest rows are kept for them; sixteen at most are there at once.
    pub fn chart(&mut self, id: u32, m: &horizon_vita_core::sim::Map) -> Option<art::Patch> {
        const SIDE: usize = horizon_vita_core::sim::SIDE;
        let [wide, high] = art::size();
        if wide < SIDE * 4 || high < SIDE * 2 {
            return None;
        }
        let i = match self.charts.iter().position(|c| c.0 == id) {
            Some(i) => i,
            None if self.charts.len() < wide / SIDE => {
                self.charts.push((id, 0, 0));
                self.charts.len() - 1
            }
            // The one that was not seen for longest makes way.
            None => (0..self.charts.len()).min_by_key(|&i| self.charts[i].2)?,
        };
        let at = [i * SIDE, high - SIDE];
        let c = &mut self.charts[i];
        // One that is being drawn is brought up to date only now and then.
        let old = self.frame.wrapping_sub(c.2) > 4 || c.0 != id || c.1 == 0;
        if (c.0 != id || c.1 != m.changes) && (old || self.frame % 6 == 0) {
            (c.0, c.1) = (id, m.changes);
            patch(self.art, wide, 0, at, SIDE, &crate::things::paint(m));
        }
        c.2 = self.frame;
        Some(art::Patch(at[0] as u16, at[1] as u16, SIDE as u16, SIDE as u16))
    }
    /// Lets what was in sight in the last frame, and moves, go on: fire, water, lanterns.
    pub fn stir(&mut self, tick: u32) {
        let mut px = [0; FRAME];
        for (i, m) in self.moves.iter().enumerate() {
            // Those that melt from one picture into the next do so in steps of two ticks.
            let (step, into) = m.at(tick);
            let now = (step, if m.blend { into & !1 } else { 0 });
            if self.stirring >> i.min(63) & 1 == 0 || self.shown[i] == now {
                continue;
            }
            self.shown[i] = now;
            m.show(now, &mut px);
            let across = self.atlas_size / CELL;
            let at = [m.tile as usize % across * CELL, m.tile as usize / across * CELL];
            // The cell with its edge repeated around it, then the smaller levels of just that.
            let inner = |v: usize| (v as i32 - GUTTER as i32).clamp(0, 15) as usize;
            let cell: Vec<u8> = (0..CELL * CELL).flat_map(|k| <[u8; 4]>::try_from(&px[(inner(k / CELL) * 16 + inner(k % CELL)) * 4..][..4]).unwrap_or_default()).collect();
            for (level, px) in mips(&cell, CELL).iter().enumerate().take(MIPS) {
                patch(self.atlas, self.atlas_size, level, at.map(|v| v >> level), CELL >> level, px);
            }
        }
        self.stirring = 0;
    }
    pub fn add(&mut self, at: At, meshes: Vec<Mesh>) {
        self.forget(at);
        let links = meshes.iter().map(|m| m.links).collect();
        let bits = |f: fn(&Mesh) -> bool| meshes.iter().enumerate().fold(0, |b, (i, m)| b | (f(m) as u64) << i);
        self.columns.insert(at, Meshed { sections: meshes.iter().map(|_| None).collect(), links, dark: bits(|m| m.dark), held: bits(|m| m.held), ghost: self.covers(at), whole: false });
        (self.scouted.1, self.arrived) = (true, true);
        self.uploads.extend(meshes.into_iter().enumerate().filter(|(_, m)| !m.vertices.is_empty()).map(|(i, m)| (at, i, m)));
    }
    pub fn forget(&mut self, at: At) {
        self.arrived = true;
        self.uploads.retain(|u| u.0 != at);
        self.columns.remove(&at).into_iter().flat_map(|m| m.sections).flatten().for_each(Section::delete);
    }
    /// Lets go of what only one who is near a column sees of it.
    pub fn coarsen(&mut self, at: At) {
        self.uploads.retain_mut(|u| u.0 != at || {
            let m = &mut u.2;
            if m.starts != m.far {
                let split = m.starts[GROUPS];
                m.vertices.drain(..split as usize * 4);
                m.far = m.far.map(|q| q - split);
                m.starts = m.far;
            }
            true
        });
        for s in self.columns.get_mut(&at).into_iter().flat_map(|c| &mut c.sections).flatten() {
            if let Some((near, _)) = s.near.take() {
                unsafe { glDeleteBuffers(1, &near) };
            }
        }
    }
    /// Takes a column's sections again with more faces, a few in each frame.
    pub fn regrade(&mut self, at: At, meshes: Vec<Mesh>) {
        // What is held back stays as it is, unless its faces are here: then they are asked for anew.
        let Some(c) = self.columns.get(&at) else { return };
        let again = meshes.iter().enumerate().filter(|(i, m)| m.held && c.sections[*i].is_some()).fold(0, |b, (i, _)| b | 1 << i);
        if again != 0 {
            self.wanted.push((at, again));
        }
        self.uploads.extend(meshes.into_iter().enumerate().filter(|(_, m)| !m.held).map(|(i, m)| (at, i, m)));
    }
    /// Puts sections meshed anew in the place of the old, at once: these are changes the player waits for.
    pub fn patch(&mut self, at: At, sections: Vec<(usize, Mesh)>) {
        let Some(c) = self.columns.get_mut(&at) else { return };
        self.arrived |= !c.whole;
        for (i, mesh) in sections {
            self.uploads.retain(|u| (u.0, u.1) != (at, i));
            c.links[i] = mesh.links;
            let bit = 1 << i;
            c.held &= !bit;
            c.dark = c.dark & !bit | if mesh.dark { bit } else { 0 };
            self.scouted.1 = true;
            if mesh.held {
                // Nobody was known to see it. Whoever does keeps the old faces until the new ones are here.
                match c.sections[i].as_ref().is_some_and(|s| self.frame - s.seen < SWEEP) {
                    true => self.wanted.push((at, bit)),
                    false => {
                        c.held |= bit;
                        c.sections[i].take().into_iter().for_each(Section::delete);
                    }
                }
                continue;
            }
            if let Some(old) = std::mem::replace(&mut c.sections[i], Section::new(&mesh, self.frame, self.joined)) {
                old.delete();
            }
        }
    }
    /// The columns whose faces are here, or were already when they were last changed.
    pub fn whole(&mut self) -> Set {
        let coming: Set = self.uploads.iter().map(|u| u.0).collect();
        self.columns.iter_mut().filter_map(|(at, c)| {
            c.whole |= !coming.contains(at);
            c.whole.then_some(*at)
        }).collect()
    }
    /// Whether far land is drawn where a column is.
    fn covers(&self, at: At) -> bool {
        (0..far::LEVELS).any(|level| {
            let n = far::wide(level) as i32;
            let bit = at.1.rem_euclid(n) * n + at.0.rem_euclid(n);
            self.far.get(&(level, at.0.div_euclid(n), at.1.div_euclid(n))).is_some_and(|t| t.drawn && t.hidden >> bit & 1 == 0)
        })
    }
    fn ghosts(&mut self, (level, x, z): Key) {
        let n = far::wide(level) as i32;
        for at in (0..n * n).map(|i| (x * n + i % n, z * n + i / n)) {
            let ghost = self.covers(at);
            if let Some(c) = self.columns.get_mut(&at) {
                c.ghost = ghost;
            }
        }
    }
    /// Takes a tile of far land without its `hidden` columns, in the place of the one that was there. Unless it is
    /// `drawn` it waits for [`Self::far_swap`].
    pub fn far_put(&mut self, key: Key, mesh: &far::Mesh, hidden: u64, drawn: bool) {
        self.far_drop(key, false);
        self.far.insert(key, Afar { buffer: if mesh.vertices.is_empty() { 0 } else { buffer(ARRAY_BUFFER, &mesh.vertices, STATIC_DRAW) }, starts: mesh.starts, low: mesh.low as f32, high: mesh.high as f32, hidden, drawn });
        self.ghosts(key);
    }
    /// What has waited is drawn from now on, and what was in its place is not.
    pub fn far_swap(&mut self, gone: &[Key], come: &[Key]) {
        gone.iter().for_each(|k| self.far_drop(*k, true));
        for k in come {
            if let Some(t) = self.far.get_mut(k) {
                t.drawn = true;
                self.ghosts(*k);
            }
        }
    }
    fn far_drop(&mut self, key: Key, ghosts: bool) {
        if let Some(old) = self.far.remove(&key) {
            if old.buffer != 0 {
                unsafe { glDeleteBuffers(1, &old.buffer) };
            }
            if ghosts {
                self.ghosts(key);
            }
        }
    }
    pub fn sees_far(&self) -> bool {
        self.plain.is_some()
    }
    /// Quads of far land on the GPU.
    pub fn far_weight(&self) -> usize {
        self.far.values().map(|t| t.starts[5] as usize).sum()
    }
    /// Finds the tiles in sight. From underground there is nothing to be seen of them unless one looks out; and where that
    /// is only into the dark of a cave that goes on, the walls they end in there are enough.
    fn far_look(&mut self, s: &Scene, eye: Vec3) {
        self.sights.clear();
        let Some(mut reach) = s.reach.filter(|_| !s.under_water && s.haze.is_none_or(|h| h.far > THICK)) else { return };
        let here = [eye[0], eye[2]].map(|v| (v / 16.0).floor() as i32);
        if eye[1] < 60.0 {
            let mut edge = self.culler.seen.iter().filter(|v| (v.x - here[0]).pow(2) + (v.z - here[1]).pow(2) >= (s.radius - 1).pow(2)).peekable();
            if edge.peek().is_none() {
                return;
            }
            let lo = self.min_section;
            if edge.all(|v| self.columns.get(&(v.x, v.z)).is_some_and(|c| c.dark >> (v.y - lo) & 1 != 0)) {
                reach = reach.min(((s.radius + 2) * 16) as f32);
            }
        }
        for (k, t) in self.far.iter().filter(|t| t.1.drawn && t.1.starts[5] > 0) {
            let size = far::span(k.0) as f32;
            let lo = [k.1 as f32 * size - eye[0], t.low - eye[1], k.2 as f32 * size - eye[2]];
            let off = |v: f32| v.max(-v - size).max(0.0);
            if off(lo[0]).hypot(off(lo[2])) < reach && self.frustum.meets(lo, [size, t.high - t.low, size]) {
                self.sights.push(*k);
            }
        }
    }
    /// Bytes of terrain on the GPU.
    pub fn weight(&self) -> usize {
        self.columns.values().flat_map(|c| &c.sections).flatten().map(|s| (s.far[GROUPS] + s.near.map_or(0, |n| n.1[GROUPS])) as usize * 4 * size_of::<Vertex>()).sum()
    }
    /// Sections within a few columns that have only the faces for the view from afar.
    #[cfg(not(target_os = "vita"))]
    pub fn coarse(&self, eye: [f64; 3]) -> usize {
        let at = [eye[0], eye[2]].map(|v| v.floor() as i32 >> 4);
        let near = self.columns.iter().filter(|(p, _)| (p.0 - at[0]).abs().max((p.1 - at[1]).abs()) <= 3);
        near.flat_map(|c| &c.1.sections).flatten().filter(|s| s.near.is_none()).count()
    }
    pub fn uploading(&self) -> bool {
        !self.uploads.is_empty()
    }
    /// Sends the next meshes to the GPU, as many as one frame bears.
    pub fn upload(&mut self) {
        let mut sent = 0;
        while sent < UPLOAD {
            let Some((at, i, mesh)) = self.uploads.pop_front() else { return };
            sent += mesh.vertices.len() * size_of::<Vertex>();
            if let Some(c) = self.columns.get_mut(&at) {
                if let Some(old) = std::mem::replace(&mut c.sections[i], Section::new(&mesh, self.frame, self.joined)) {
                    old.delete();
                }
            }
            self.arrived |= self.uploads.front().is_none_or(|u| u.0 != at);
        }
    }
    /// Asks for dark sections that are in sight or about to be, and lets go of those that have long not been.
    pub fn tend(&mut self, eye: Vec3) {
        self.frame += 1;
        let place = eye.map(|v| (v / 16.0).floor() as i32);
        if place != self.scouted.0 || (self.scouted.1 && self.frame.is_multiple_of(32)) {
            self.scouted = (place, false);
            let (lo, columns) = (self.min_section, &self.columns);
            self.scout.run(eye, &Frustum::everywhere(), NEAR, (lo, lo + self.sections), |x, y, z| columns.get(&(x, z)).map(|c| c.links[(y - lo) as usize]));
        } else {
            self.scout.seen.clear();
        }
        for v in self.culler.seen.iter().chain(&self.scout.seen) {
            let Some(c) = self.columns.get_mut(&(v.x, v.z)) else { continue };
            let i = (v.y - self.min_section) as usize;
            if c.dark >> i & 1 == 0 {
                continue;
            }
            if c.held >> i & 1 != 0 {
                c.held &= !(1 << i);
                self.wanted.push(((v.x, v.z), 1 << i));
            } else if let Some(s) = &mut c.sections[i] {
                s.seen = self.frame;
            }
        }
        if self.frame.is_multiple_of(SWEEP) {
            for c in self.columns.values_mut() {
                for (i, s) in c.sections.iter_mut().enumerate().filter(|(i, _)| c.dark >> i & 1 != 0) {
                    if let Some(old) = s.take_if(|s| self.frame - s.seen > KEEP) {
                        old.delete();
                        c.held |= 1 << i;
                    }
                }
            }
        }
    }

    /// Draws one of the lists of moving things.
    fn batch(&self, list: usize, count: usize, sheet: Sheet) {
        self.batch_of(self.moving_buffers[list], count, sheet);
    }
    fn batch_of(&self, buffer: u32, count: usize, sheet: Sheet) {
        if count == 0 {
            return;
        }
        unsafe {
            glBindTexture(TEXTURE_2D, self.sheet(sheet));
            glBindBuffer(ARRAY_BUFFER, buffer);
            for (i, (n, kind, norm, at)) in [(3, FLOAT, 0, 0), (2, FLOAT, 0, 12), (4, UNSIGNED_BYTE, 1, 20)].into_iter().enumerate() {
                glVertexAttribPointer(i as u32, n, kind, norm, 24, at as *const c_void);
            }
            glDrawElements(TRIANGLES, count.min(MAX_QUADS * 4) as i32 / 4 * 6, UNSIGNED_SHORT, std::ptr::null());
        }
    }
    fn sheet(&self, s: Sheet) -> u32 {
        match s {
            Sheet::Font => self.font,
            Sheet::Atlas => self.atlas,
            Sheet::Art => self.art,
        }
    }
    fn use_models(&self, m: &math::Mat4, fog: Vec3, color: Vec3) {
        unsafe {
            glUseProgram(self.models.0);
            glUniformMatrix4fv(self.models_at[0], 1, 0, m.as_ptr());
            glUniform3f(self.models_at[1], fog[0], fog[1], fog[2]);
            glUniform3f(self.models_at[2], color[0], color[1], color[2]);
            glBindBuffer(ELEMENT_ARRAY_BUFFER, self.quads);
            (0..3).for_each(|i| glEnableVertexAttribArray(i));
        }
    }

    /// What will be seen of the land in a frame: things that are nowhere in it need not be gathered.
    pub fn look(&mut self, s: &Scene) {
        self.upload();
        let far = s.reach.unwrap_or((s.radius * 16) as f32);
        let fog = match s.haze {
            Some(h) if h.far < far => [h.near, 1.0 / (h.far - h.near), 1.0],
            _ if s.under_water => [2.0, 1.0 / 22.0, 0.0],
            _ => [far * 0.72, 1.0 / (far * 0.26), 0.0],
        };
        let whole = s.eye.map(|v| v as f32);
        let m = math::mul(&math::perspective((70.0 * s.wide).to_radians(), WIDTH as f32 / HEIGHT as f32, 0.05, far * 1.8 + 64.0), &math::mul(&s.sway, &math::view(s.yaw, s.pitch)));
        let (lo, n) = (self.min_section, self.sections);
        let columns = &self.columns;
        self.frustum = Frustum::new(&m);
        // What one has just left stays until far land has taken its place.
        self.culler.run(whole, &self.frustum, s.radius + s.reach.is_some() as i32, (lo, lo + n), |x, y, z| columns.get(&(x, z)).map(|c| c.links[(y - lo) as usize]));
        self.culler.within(whole, fog[0] + 1.0 / fog[1]);
        self.far_look(s, whole);
        self.open.fill(&self.culler.seen);
        (self.projection, self.fog) = (m, fog);
        self.tend(whole);
    }
    /// Draws what [`Self::look`] found and what has been gathered since.
    pub fn draw(&mut self, s: &Scene) -> Stats {
        let day = 0.05 + 0.95 * s.daylight;
        let dusk = horizon_vita_core::clock::dusk(s.time);
        let mut color = if s.under_water { [0.05 * day, 0.16 * day, 0.35 * day] } else { [0.62 * day, 0.77 * day, 0.98 * day] };
        // `getSkyColor`: rain takes the colour, thunder the light.
        for (by, dim, keep) in [(s.rain, 0.6, 0.75), (s.thunder, 0.2, 0.75)] {
            let grey = (color[0] * 0.3 + color[1] * 0.59 + color[2] * 0.11) * dim;
            let k = 1.0 - by * keep;
            color = color.map(|c| c * k + grey * (1.0 - k));
        }
        let dusk = dusk.filter(|_| s.rain < 0.5);
        let sun = std::f32::consts::TAU * horizon_vita_core::clock::angle(s.time);
        if let (Some(d), false) = (dusk, s.under_water) {
            // The haze takes the dusk's colour when one looks toward the sun.
            let k = (-math::forward(s.yaw, 0.0)[0] * sun.sin()).max(0.0) * d[3] * 0.6;
            (0..3).for_each(|i| color[i] += (d[i] - color[i]) * k);
        }
        // `FogRenderer.computeFogColor`: it gets dark over the last 32 blocks above the bottom of the world.
        let floor = (self.min_section * 16) as f64;
        let deep = ((32.0 + floor - s.eye[1]) / 32.0).clamp(0.0, 1.0) as f32;
        color = color.map(|c| c * (1.0 - s.haze.map_or(deep, |h| deep.max(h.dark))).powi(2));
        let most = color.iter().fold(0.0, |a: f32, c| a.max(*c));
        if !s.under_water && most > 0.0 {
            color = color.map(|c| c + (c / most - c) * s.night);
        }
        color = s.haze.and_then(|h| h.color).unwrap_or(color);
        let (m, fog) = (self.projection, self.fog);
        // Single precision holds from the section grid's point of view: the eye is kept to its own 512-block cell.
        let base = s.eye.map(|v| origin(v.floor() as i32));
        let eye: Vec3 = std::array::from_fn(|i| (s.eye[i] - base[i] as f64) as f32);
        let whole = s.eye.map(|v| v as f32);
        let lo = self.min_section;
        let mut stats = Stats { sections: self.culler.seen.len() as u32, ..Default::default() };
        unsafe {
            glViewport(0, 0, WIDTH, HEIGHT);
            glClearColor(color[0], color[1], color[2], 1.0);
            glDepthMask(1);
            glClear(COLOR_AND_DEPTH);
            glEnable(BLEND);
            glBlendFunc(SRC_ALPHA, ONE_MINUS_SRC_ALPHA);
            glDisable(DEPTH_TEST);
            glDisable(CULL_FACE);
            glDepthMask(0);
        }
        self.sky.clear();
        #[cfg(not(target_os = "vita"))]
        if self.bare {
            unsafe {
                glDepthMask(1);
                glClearColor(1.0, 0.0, 1.0, 1.0);
                glClear(COLOR_AND_DEPTH);
                glDepthMask(0);
            }
        }
        #[cfg(target_os = "vita")]
        let bare = false;
        #[cfg(not(target_os = "vita"))]
        let bare = self.bare;
        if !s.under_water && !bare && s.haze.is_none_or(|h| h.far > THICK) {
            sky(&mut self.sky, s.time, color, dusk, day, s.rain);
        }
        let mv = &self.moving;
        let lists = [&self.sky, &mv.art, &mv.atlas, &mv.glass, &mv.hand_art, &mv.hand_atlas, &mv.lids];
        let counts = lists.map(Vec::len);
        for (list, id) in lists.into_iter().zip(self.moving_buffers) {
            if !list.is_empty() {
                unsafe {
                    glBindBuffer(ARRAY_BUFFER, id);
                    glBufferData(ARRAY_BUFFER, size_of_val(&list[..]) as Size, list.as_ptr().cast(), STREAM_DRAW);
                }
            }
        }
        self.use_models(&m, [0.0; 3], color);
        unsafe {
            self.batch(0, counts[0], Sheet::Art);
            glDepthMask(1);
            glEnable(DEPTH_TEST);
            glDisable(BLEND);
            glEnable(CULL_FACE);
            glBindTexture(TEXTURE_2D, self.atlas);
            glBindBuffer(ELEMENT_ARRAY_BUFFER, self.quads);
            (0..4).for_each(|i| glEnableVertexAttribArray(i));
            let start = |t: &Terrain| {
                glUseProgram(t.program.0);
                glUniformMatrix4fv(t.viewproj, 1, 0, m.as_ptr());
                glUniform3f(t.fog, fog[0], fog[1], fog[2]);
                glUniform1f(t.sky, s.daylight);
                glUniform1f(t.bright, s.bright);
                glUniform1f(t.least, s.least);
                glUniform3f(t.fog_color, color[0], color[1], color[2]);
            };
            if let Some(p) = self.plain.as_ref().filter(|_| !self.sights.is_empty()) {
                start(p);
            }
            for k in &self.sights {
                let (Some(t), Some(plain)) = (self.far.get(k), &self.plain) else { continue };
                let size = far::span(k.0);
                let corner = [k.1 * size, k.2 * size];
                let o = [origin(corner[0]), origin(0), origin(corner[1])];
                let d: Vec3 = std::array::from_fn(|i| (o[i] - base[i]) as f32 - eye[i]);
                glUniform3f(plain.origin, d[0], d[1], d[2]);
                glBindBuffer(ARRAY_BUFFER, t.buffer);
                let p = |o: usize| o as *const c_void;
                glVertexAttribPointer(0, 3, SHORT, 0, 16, p(0));
                glVertexAttribPointer(1, 1, SHORT, 0, 16, p(6));
                glVertexAttribPointer(2, 2, UNSIGNED_SHORT, 1, 16, p(8));
                glVertexAttribPointer(3, 4, UNSIGNED_BYTE, 1, 16, p(12));
                // Faces toward -x are seen by whoever stands on that side of them, and so on; upward ones by all.
                let on = [s.eye[0] < (corner[0] + size) as f64, s.eye[2] < (corner[1] + size) as f64, true, s.eye[2] > corner[1] as f64, s.eye[0] > corner[0] as f64];
                let mut from = None;
                for i in 0..=5 {
                    match (i < 5 && on[i], from) {
                        (true, None) => from = Some(t.starts[i]),
                        (false, Some(a)) => {
                            let b = t.starts[i].min(MAX_QUADS as u32);
                            if a < b {
                                glDrawElements(TRIANGLES, (b - a) as i32 * 6, UNSIGNED_SHORT, (a as usize * 12) as *const c_void);
                                stats.draws += 1;
                                stats.quads += b - a;
                                stats.far += b - a;
                            }
                            from = None;
                        }
                        _ => {}
                    }
                }
            }
            for (pass, t) in self.passes.iter().enumerate() {
                start(t);
                if pass == 2 {
                    // Mobs and things before the water they may stand in.
                    glDisableVertexAttribArray(3);
                    self.use_models(&m, fog, color);
                    glDisable(CULL_FACE);
                    // A mob's eyes and clothes lie right on its skin.
                    glDepthFunc(LEQUAL);
                    self.batch(1, counts[1], Sheet::Art);
                    glDepthFunc(LESS);
                    self.batch(2, counts[2], Sheet::Atlas);
                    if counts[6] > 0 {
                        glColorMask(0, 0, 0, 0);
                        self.batch(6, counts[6], Sheet::Art);
                        glColorMask(1, 1, 1, 1);
                    }
                    glEnableVertexAttribArray(3);
                    glBindTexture(TEXTURE_2D, self.atlas);
                    glUseProgram(t.program.0);
                    glEnable(BLEND);
                    glBlendFunc(SRC_ALPHA, ONE_MINUS_SRC_ALPHA);
                    glDisable(CULL_FACE);
                }
                let mut last = None;
                let count = self.culler.seen.len();
                for i in 0..count {
                    // Water is drawn from the back.
                    let v = self.culler.seen[if pass == 2 { count - 1 - i } else { i }];
                    let Some(Some(sec)) = self.columns.get(&(v.x, v.z)).filter(|c| !c.ghost).map(|c| &c.sections[(v.y - lo) as usize]) else { continue };
                    let middle = horizon_vita_core::cull::corner([v.x, v.y, v.z], whole).map(|c| c + 8.0);
                    let far = math::dot(middle, middle);
                    let (from, g, afar) = match &sec.near {
                        Some((b, g)) if far <= JOINED * JOINED || sec.buffer == 0 => (*b, g, false),
                        _ => (sec.buffer, &sec.far, true),
                    };
                    if far < STIRS * STIRS {
                        self.stirring |= sec.moves;
                    }
                    let (a, b) = match pass {
                        0 => (g[0], g[PLANT_GROUP]),
                        1 => {
                            // From high above, far grass is a few pixels of green on green, and dear: its holes keep
                            // the GPU from knowing early what is seen.
                            // Beyond that the haze has begun to take it anyway.
                            let small = middle[1] < -28.0 && far > 72.0 * 72.0 || far > s.plants * s.plants;
                            (g[if small { SHEET_GROUP } else { PLANT_GROUP }], g[LIQUID_GROUP])
                        }
                        _ => (g[LIQUID_GROUP], g[GROUPS]),
                    };
                    if a == b {
                        continue;
                    }
                    let o = [v.x, v.y, v.z].map(|c| origin(c * 16));
                    if last != Some(o) {
                        last = Some(o);
                        let d: Vec3 = std::array::from_fn(|i| (o[i] - base[i]) as f32 - eye[i]);
                        glUniform3f(t.origin, d[0], d[1], d[2]);
                    }
                    glBindBuffer(ARRAY_BUFFER, from);
                    let p = |o: usize| o as *const c_void;
                    glVertexAttribPointer(0, 3, SHORT, 0, 16, p(0));
                    glVertexAttribPointer(1, 1, SHORT, 0, 16, p(6));
                    glVertexAttribPointer(2, 2, UNSIGNED_SHORT, 1, 16, p(8));
                    glVertexAttribPointer(3, 4, UNSIGNED_BYTE, 1, 16, p(12));
                    let mut run = |a: u32, b: u32| {
                        // The indices reach the first 16384 quads. Only a section stuffed with plants has more.
                        let b = b.min(MAX_QUADS as u32);
                        if a < b {
                            glDrawElements(TRIANGLES, (b - a) as i32 * 6, UNSIGNED_SHORT, (a as usize * 12) as *const c_void);
                            stats.draws += 1;
                            stats.quads += b - a;
                            stats.by[pass] += b - a;
                        }
                    };
                    if pass == 2 {
                        // What lies nearer to the eye comes last: ice lies on water.
                        for clear in [s.under_water, !s.under_water] {
                            if !clear {
                                run(g[LIQUID_GROUP], g[CLEAR_GROUP]);
                            } else if g[CLEAR_GROUP] < g[GROUPS] {
                                glEnable(CULL_FACE);
                                run(g[CLEAR_GROUP], g[GROUPS]);
                                glDisable(CULL_FACE);
                            }
                        }
                        continue;
                    }
                    if pass == 1 {
                        // From afar there is one side of what has two.
                        if afar && a < g[CUTOUT_GROUP] {
                            glDisable(CULL_FACE);
                            run(a, g[CUTOUT_GROUP]);
                            glEnable(CULL_FACE);
                            run(g[CUTOUT_GROUP], b);
                        } else {
                            run(a, b);
                        }
                        continue;
                    }
                    // Neighbouring groups that face the camera go in one draw.
                    let mut from = None;
                    for d in 0..=7 {
                        let on = d < 7 && v.faces >> d & 1 != 0;
                        match (on, from) {
                            (true, None) => from = Some(g[d]),
                            (false, Some(f)) if d == 7 || g[d] != g[d + 1] => {
                                run(f, g[d]);
                                from = None;
                            }
                            _ => {}
                        }
                    }
                }
            }
            glDisableVertexAttribArray(3);
            self.use_models(&m, fog, color);
            glDepthMask(0);
            glDepthFunc(LEQUAL);
            self.batch(3, counts[3], Sheet::Art);
            glDepthFunc(LESS);
            glDepthMask(1);
            if counts[4] + counts[5] > 0 {
                // The hand is all outer faces of one shape: it needs no depth, only its back faces left out.
                let hand = math::perspective(70f32.to_radians(), WIDTH as f32 / HEIGHT as f32, 0.05, 10.0);
                self.use_models(&hand, [0.0; 3], color);
                glDisable(DEPTH_TEST);
                glEnable(CULL_FACE);
                self.batch(5, counts[5], Sheet::Atlas);
                self.batch(4, counts[4], Sheet::Art);
            }
        }
        stats.quads += (counts.iter().sum::<usize>() / 4) as u32;
        let mv = &mut self.moving;
        [&mut mv.art, &mut mv.atlas, &mut mv.lids, &mut mv.glass, &mut mv.hand_art, &mut mv.hand_atlas].into_iter().for_each(Vec::clear);
        stats
    }

    /// A plain rectangle of the overlay.
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [u8; 4]) {
        self.glyph(x, y, w, h, font::solid(), [0.0, 0.0], color);
    }
    #[allow(clippy::too_many_arguments)]
    fn glyph(&mut self, x: f32, y: f32, w: f32, h: f32, uv: [f32; 2], size: [f32; 2], color: [u8; 4]) {
        let side = font::side() as f32;
        let corner = |a: f32, b: f32| ([x + a * w, y + b * h], [(uv[0] + a * size[0]) / side, (uv[1] + b * size[1]) / side]);
        self.quad(Sheet::Font, [corner(0.0, 0.0), corner(0.0, 1.0), corner(1.0, 1.0), corner(1.0, 0.0)], color);
    }
    /// Any four corners of the overlay, each a place on the screen and one on the sheet.
    pub fn quad(&mut self, sheet: Sheet, corners: [([f32; 2], [f32; 2]); 4], color: [u8; 4]) {
        if self.runs.last().is_none_or(|r| r.0 != sheet) {
            self.runs.push((sheet, self.text.len()));
        }
        self.text.extend(corners.map(|(pos, uv)| HudVertex { pos, uv, color }));
    }
    /// A picture and a word that wait for [`Self::settle`], so that many slots do not each change sheets.
    pub fn picture_late(&mut self, x: f32, y: f32, w: f32, h: f32, p: art::Patch) {
        self.tinted_late(x, y, w, h, p, [255; 4]);
    }
    pub fn tinted_late(&mut self, x: f32, y: f32, w: f32, h: f32, p: art::Patch, color: [u8; 4]) {
        let corner = |a: f32, b: f32| HudVertex { pos: [x + a * w, y + b * h], uv: p.uv(a, b), color };
        self.late[0].extend([corner(0.0, 0.0), corner(0.0, 1.0), corner(1.0, 1.0), corner(1.0, 0.0)]);
    }
    /// The same between any four corners, from the upper left one down and round.
    pub fn bent_late(&mut self, at: [[f32; 2]; 4], p: art::Patch, color: [u8; 4]) {
        let uv = [p.uv(0.0, 0.0), p.uv(0.0, 1.0), p.uv(1.0, 1.0), p.uv(1.0, 0.0)];
        self.late[0].extend((0..4).map(|i| HudVertex { pos: at[i], uv: uv[i], color }));
    }
    /// What `draw` lays on the font's sheet waits likewise, above the pictures.
    pub fn over(&mut self, draw: impl FnOnce(&mut Self)) {
        let (text, runs) = (std::mem::take(&mut self.text), std::mem::take(&mut self.runs));
        draw(self);
        let made = std::mem::replace(&mut self.text, text);
        self.runs = runs;
        self.late[1].extend(made);
    }
    pub fn settle(&mut self) {
        for (i, sheet) in [Sheet::Art, Sheet::Font].into_iter().enumerate() {
            if !self.late[i].is_empty() {
                self.runs.push((sheet, self.text.len()));
                self.text.append(&mut self.late[i]);
            }
        }
    }
    /// A picture of the art sheet.
    pub fn picture(&mut self, x: f32, y: f32, w: f32, h: f32, p: art::Patch) {
        self.tinted(x, y, w, h, p, [255; 4]);
    }
    pub fn tinted(&mut self, x: f32, y: f32, w: f32, h: f32, p: art::Patch, color: [u8; 4]) {
        let corner = |a: f32, b: f32| ([x + a * w, y + b * h], p.uv(a, b));
        self.quad(Sheet::Art, [corner(0.0, 0.0), corner(0.0, 1.0), corner(1.0, 1.0), corner(1.0, 0.0)], color);
    }
    /// A part of one: its left, top, right and bottom, 0..1.
    pub fn part(&mut self, x: f32, y: f32, w: f32, h: f32, p: art::Patch, of: [f32; 4]) {
        let corner = |a: f32, b: f32| ([x + a * w, y + b * h], p.uv(of[0] + (of[2] - of[0]) * a, of[1] + (of[3] - of[1]) * b));
        self.quad(Sheet::Art, [corner(0.0, 0.0), corner(0.0, 1.0), corner(1.0, 1.0), corner(1.0, 0.0)], [255; 4]);
    }
    pub fn text(&mut self, x: f32, y: f32, scale: f32, text: &str, color: [u8; 4]) {
        let mut x = x;
        for c in text.chars() {
            let (uv, wide) = font::letter(c);
            if c != ' ' {
                self.glyph(x, y, 8.0 * scale, 8.0 * scale, uv, [8.0, 8.0], color);
            }
            x += wide * scale;
        }
    }
    pub fn clear(&mut self) {
        unsafe {
            glViewport(0, 0, WIDTH, HEIGHT);
            glClearColor(0.06, 0.08, 0.12, 1.0);
            glDepthMask(1);
            glClear(COLOR_AND_DEPTH);
        }
    }
    /// A figure on the overlay: what [`Self::moving`] holds, by a matrix of its own, over all that was gathered before.
    pub fn stand(&mut self, m: &math::Mat4) {
        self.settle();
        self.overlay();
        let lists = [&self.moving.art, &self.moving.atlas];
        for (list, buffer) in lists.into_iter().zip(self.figure_buffers) {
            if !list.is_empty() {
                unsafe {
                    glBindBuffer(ARRAY_BUFFER, buffer);
                    glBufferData(ARRAY_BUFFER, size_of_val(&list[..]) as Size, list.as_ptr().cast(), STREAM_DRAW);
                }
            }
        }
        unsafe {
            glDepthMask(1);
            glClear(DEPTH_ONLY);
            glEnable(DEPTH_TEST);
            glEnable(CULL_FACE);
            glDisable(BLEND);
        }
        self.use_models(m, [0.0; 3], [0.0; 3]);
        self.batch_of(self.figure_buffers[0], self.moving.art.len(), Sheet::Art);
        self.batch_of(self.figure_buffers[1], self.moving.atlas.len(), Sheet::Atlas);
        unsafe {
            glDisable(DEPTH_TEST);
            glDisable(CULL_FACE);
            glEnable(BLEND);
        }
        let mv = &mut self.moving;
        [&mut mv.art, &mut mv.atlas, &mut mv.lids, &mut mv.glass, &mut mv.hand_art, &mut mv.hand_atlas].into_iter().for_each(Vec::clear);
    }
    /// Draws what [`Self::text`] and [`Self::rect`] gathered.
    pub fn overlay(&mut self) {
        if self.text.is_empty() {
            return;
        }
        self.text.truncate(MAX_QUADS * 4);
        unsafe {
            glDisable(DEPTH_TEST);
            glDisable(CULL_FACE);
            glEnable(BLEND);
            glBlendFunc(SRC_ALPHA, ONE_MINUS_SRC_ALPHA);
            glUseProgram(self.hud.0);
            self.hud_buffers.swap(0, 1);
            glBindBuffer(ARRAY_BUFFER, self.hud_buffers[0]);
            glBufferData(ARRAY_BUFFER, size_of_val(&self.text[..]) as Size, self.text.as_ptr().cast(), STREAM_DRAW);
            glBindBuffer(ELEMENT_ARRAY_BUFFER, self.quads);
            for (i, (n, kind, norm, at)) in [(2, FLOAT, 0, 0), (2, FLOAT, 0, 8), (4, UNSIGNED_BYTE, 1, 16)].into_iter().enumerate() {
                glEnableVertexAttribArray(i as u32);
                glVertexAttribPointer(i as u32, n, kind, norm, 20, at as *const c_void);
            }
            for (i, &(sheet, from)) in self.runs.iter().enumerate() {
                let to = self.runs.get(i + 1).map_or(self.text.len(), |r| r.1).min(self.text.len());
                if to > from {
                    glBindTexture(TEXTURE_2D, self.sheet(sheet));
                    glDrawElements(TRIANGLES, (to - from) as i32 / 4 * 6, UNSIGNED_SHORT, (from / 4 * 12) as *const c_void);
                }
            }
        }
        self.text.clear();
        self.runs.clear();
    }
}
