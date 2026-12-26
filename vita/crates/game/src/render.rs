//! Draws the terrain and the overlay.
use crate::gl::*;
use crate::stream::At;
use horizon_vita_core::cull::{Culler, Frustum};
use horizon_vita_core::format::Header;
use horizon_vita_core::math::{self, Vec3};
use horizon_vita_core::mesh::{CUTOUT_GROUP, Links, MAX_QUADS, Mesh, TRANSLUCENT_GROUP, Vertex, origin};
use horizon_vita_core::font;
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;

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
    buffer: u32,
    starts: [u32; 10],
}
struct Meshed {
    sections: Vec<Option<Section>>,
    links: Vec<Links>,
}

struct Terrain {
    program: Program,
    viewproj: i32,
    origin: i32,
    fog: i32,
    sky: i32,
    fog_color: i32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub sections: u32,
    pub draws: u32,
    pub quads: u32,
}

pub struct Scene {
    pub eye: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub radius: i32,
    /// 0 night, 1 day.
    pub daylight: f32,
    pub under_water: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct HudVertex {
    pos: [f32; 2],
    uv: [f32; 2],
    color: [u8; 4],
}

pub struct Renderer {
    passes: [Terrain; 3],
    hud: Program,
    atlas: u32,
    font: u32,
    quads: u32,
    hud_buffer: u32,
    text: Vec<HudVertex>,
    columns: HashMap<At, Meshed>,
    uploads: VecDeque<(At, usize, Mesh)>,
    culler: Culler,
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

impl Renderer {
    pub fn new(h: &Header) -> Result<Self, String> {
        let terrain = |name: &str, define: &str| -> Result<Terrain, String> {
            let program = Program::new(name, shader!("terrain.vert"), &format!("{define}{}", shader!("terrain.frag")), &[c"aPosition", c"aLight", c"aTexcoord", c"aColor"])?;
            Ok(Terrain { viewproj: program.uniform(c"viewproj"), origin: program.uniform(c"origin"), fog: program.uniform(c"fog"), sky: program.uniform(c"sky"), fog_color: program.uniform(c"fogColor"), program })
        };
        let passes = [terrain("terrain", "")?, terrain("plants", "#define CUTOUT\n")?, terrain("water", "#define WATER\n")?];
        let hud = Program::new("overlay", shader!("hud.vert"), shader!("hud.frag"), &[c"aPosition", c"aTexcoord", c"aColor"])?;
        let index: Vec<u16> = (0..MAX_QUADS).flat_map(|q| [0, 1, 2, 0, 2, 3].map(|i| (q * 4 + i) as u16)).collect();
        let quads = buffer(ELEMENT_ARRAY_BUFFER, &index, STATIC_DRAW);
        let atlas = texture(&mips(&h.atlas, h.atlas_size as usize), h.atlas_size as usize, LINEAR_MIPMAP_NEAREST);
        let font = texture(&[font::sheet()], 64, NEAREST);
        crate::platform::log("start: textures");
        let mut hud_buffer = 0;
        unsafe { glGenBuffers(1, &mut hud_buffer) };
        Ok(Self { passes, hud, atlas, font, quads, hud_buffer, text: Vec::new(), columns: HashMap::new(), uploads: VecDeque::new(), culler: Culler::default(), min_section: h.min_section, sections: h.sections as i32 })
    }

    pub fn add(&mut self, at: At, meshes: Vec<Mesh>) {
        self.forget(at);
        let links = meshes.iter().map(|m| m.links).collect();
        self.columns.insert(at, Meshed { sections: meshes.iter().map(|_| None).collect(), links });
        self.uploads.extend(meshes.into_iter().enumerate().filter(|(_, m)| !m.vertices.is_empty()).map(|(i, m)| (at, i, m)));
    }
    pub fn forget(&mut self, at: At) {
        self.uploads.retain(|u| u.0 != at);
        for s in self.columns.remove(&at).into_iter().flat_map(|m| m.sections).flatten() {
            unsafe { glDeleteBuffers(1, &s.buffer) };
        }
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
                c.sections[i] = Some(Section { buffer: buffer(ARRAY_BUFFER, &mesh.vertices, STATIC_DRAW), starts: mesh.starts });
            }
        }
    }

    pub fn draw(&mut self, s: &Scene) -> Stats {
        self.upload();
        let far = (s.radius * 16) as f32;
        let day = 0.05 + 0.95 * s.daylight;
        let color = if s.under_water { [0.05 * day, 0.16 * day, 0.35 * day] } else { [0.62 * day, 0.77 * day, 0.98 * day] };
        let fog = if s.under_water { (2.0, 1.0 / 22.0) } else { (far * 0.72, 1.0 / (far * 0.26)) };
        // Single precision holds from the section grid's point of view: the eye is kept to its own 512-block cell.
        let base = s.eye.map(|v| origin(v.floor() as i32));
        let eye: Vec3 = std::array::from_fn(|i| (s.eye[i] - base[i] as f64) as f32);
        let whole = s.eye.map(|v| v as f32);
        let m = math::mul(&math::perspective(70f32.to_radians(), WIDTH as f32 / HEIGHT as f32, 0.05, far * 1.8 + 64.0), &math::view(s.yaw, s.pitch));
        let (lo, n) = (self.min_section, self.sections);
        let columns = &self.columns;
        self.culler.run(whole, &Frustum::new(&m), s.radius, (lo, lo + n), |x, y, z| columns.get(&(x, z)).map(|c| c.links[(y - lo) as usize]));
        let mut stats = Stats { sections: self.culler.seen.len() as u32, ..Default::default() };
        unsafe {
            glViewport(0, 0, WIDTH, HEIGHT);
            glClearColor(color[0], color[1], color[2], 1.0);
            glDepthMask(1);
            glClear(COLOR_AND_DEPTH);
            glEnable(DEPTH_TEST);
            glDisable(BLEND);
            glEnable(CULL_FACE);
            glBindTexture(TEXTURE_2D, self.atlas);
            glBindBuffer(ELEMENT_ARRAY_BUFFER, self.quads);
            (0..4).for_each(|i| glEnableVertexAttribArray(i));
            for (pass, t) in self.passes.iter().enumerate() {
                glUseProgram(t.program.0);
                glUniformMatrix4fv(t.viewproj, 1, 0, m.as_ptr());
                glUniform2f(t.fog, fog.0, fog.1);
                glUniform1f(t.sky, s.daylight);
                glUniform3f(t.fog_color, color[0], color[1], color[2]);
                if pass == 2 {
                    glEnable(BLEND);
                    glBlendFunc(SRC_ALPHA, ONE_MINUS_SRC_ALPHA);
                    glDisable(CULL_FACE);
                }
                let mut last = None;
                let count = self.culler.seen.len();
                for i in 0..count {
                    // Water is drawn from the back.
                    let v = self.culler.seen[if pass == 2 { count - 1 - i } else { i }];
                    let Some(Some(sec)) = self.columns.get(&(v.x, v.z)).map(|c| &c.sections[(v.y - lo) as usize]) else { continue };
                    let g = &sec.starts;
                    let (a, b) = match pass {
                        0 => (g[0], g[CUTOUT_GROUP]),
                        1 => (g[CUTOUT_GROUP], g[TRANSLUCENT_GROUP]),
                        _ => (g[TRANSLUCENT_GROUP], g[9]),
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
                    glBindBuffer(ARRAY_BUFFER, sec.buffer);
                    let mut moved = u32::MAX;
                    let mut run = |a: u32, b: u32| {
                        let mut a = a;
                        while a < b {
                            // The shared indices reach the first 16384 quads; past them the vertices are moved.
                            let start = if b as usize <= MAX_QUADS { 0 } else { a };
                            if moved != start {
                                moved = start;
                                let p = |o: usize| (start as usize * 64 + o) as *const c_void;
                                glVertexAttribPointer(0, 3, SHORT, 0, 16, p(0));
                                glVertexAttribPointer(1, 1, SHORT, 0, 16, p(6));
                                glVertexAttribPointer(2, 2, UNSIGNED_SHORT, 1, 16, p(8));
                                glVertexAttribPointer(3, 4, UNSIGNED_BYTE, 1, 16, p(12));
                            }
                            let n = (b - a).min(MAX_QUADS as u32);
                            glDrawElements(TRIANGLES, n as i32 * 6, UNSIGNED_SHORT, ((a - start) as usize * 12) as *const c_void);
                            stats.draws += 1;
                            stats.quads += n;
                            a += n;
                        }
                    };
                    if pass > 0 {
                        run(a, b);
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
        }
        stats
    }

    /// A plain rectangle of the overlay.
    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [u8; 4]) {
        // The middle of `[`'s stem is solid.
        const STEM: u32 = b'[' as u32 - 32;
        self.glyph(x, y, w, h, [(STEM % 8 * 8) as f32 + 1.5, (STEM / 8 * 8) as f32 + 3.5], [0.0, 0.0], color);
    }
    #[allow(clippy::too_many_arguments)]
    fn glyph(&mut self, x: f32, y: f32, w: f32, h: f32, uv: [f32; 2], size: [f32; 2], color: [u8; 4]) {
        for (a, b) in [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)] {
            self.text.push(HudVertex { pos: [x + a * w, y + b * h], uv: [(uv[0] + a * size[0]) / 64.0, (uv[1] + b * size[1]) / 64.0], color });
        }
    }
    pub fn text(&mut self, x: f32, y: f32, scale: f32, text: &str, color: [u8; 4]) {
        for (i, c) in text.chars().enumerate() {
            let k = (c.to_ascii_uppercase() as u32).wrapping_sub(32);
            if (1..64).contains(&k) {
                let uv = [(k % 8 * 8) as f32, (k / 8 * 8) as f32];
                self.glyph(x + i as f32 * 6.0 * scale, y, 8.0 * scale, 8.0 * scale, uv, [8.0, 8.0], color);
            }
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
            glBindTexture(TEXTURE_2D, self.font);
            glBindBuffer(ARRAY_BUFFER, self.hud_buffer);
            glBufferData(ARRAY_BUFFER, size_of_val(&self.text[..]) as Size, self.text.as_ptr().cast(), STREAM_DRAW);
            glBindBuffer(ELEMENT_ARRAY_BUFFER, self.quads);
            for (i, (n, kind, norm, at)) in [(2, FLOAT, 0, 0), (2, FLOAT, 0, 8), (4, UNSIGNED_BYTE, 1, 16)].into_iter().enumerate() {
                glEnableVertexAttribArray(i as u32);
                glVertexAttribPointer(i as u32, n, kind, norm, 20, at as *const c_void);
            }
            glDrawElements(TRIANGLES, self.text.len() as i32 / 4 * 6, UNSIGNED_SHORT, std::ptr::null());
        }
        self.text.clear();
    }
}
