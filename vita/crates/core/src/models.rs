//! Mobs and loose things as boxes, posed by Minecraft's animation formulas (Horizon's `mobs/anim.rs`) and turned into
//! triangles each frame.
use crate::art::{self, Look, Patch};
use crate::items::Thing;
use crate::math::Vec3;
use crate::mobs::{Mob, Shown, Species, wrap};
use std::f32::consts::PI;
use std::sync::OnceLock;

/// Moving things, 24 bytes a corner, relative to the eye.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub pos: Vec3,
    pub uv: [f32; 2],
    pub color: [u8; 4],
}

#[derive(Clone, Copy, Debug)]
enum Role {
    Body,
    Head,
    /// Swings with the step; the number is its place in the gait.
    Leg(f32),
    Arm(bool),
    Wing(bool),
    /// Which pair, and which side.
    Crawl(usize, bool),
}
#[derive(Clone, Debug)]
struct Part {
    role: Role,
    pivot: Vec3,
    boxes: std::ops::Range<usize>,
}
#[derive(Clone, Debug)]
pub struct Cuboid {
    /// The lowest corner from the part's pivot, in 1/16 block; the mob looks along +z.
    pub from: Vec3,
    pub size: [f32; 3],
    /// Drawn this much larger all round.
    pub grow: f32,
    pub look: Look,
    /// Its net's corner in the mob's 64×64 of the sheet.
    pub skin: [usize; 2],
}
pub struct Model {
    parts: Vec<Part>,
    pub boxes: Vec<Cuboid>,
}

/// Where a face lies in a box's net, and its size: top and bottom above, the four sides in a row under them.
pub fn net(face: usize, [w, h, d]: [i32; 3]) -> ([i32; 2], [i32; 2]) {
    match face {
        0 => ([d + w, 0], [w, d]),
        1 => ([d, 0], [w, d]),
        2 => ([d * 2 + w, d], [w, h]),
        3 => ([d, d], [w, h]),
        4 => ([0, d], [d, h]),
        _ => ([d + w, d], [d, h]),
    }
}

struct Maker {
    model: Model,
    shelf: [usize; 3],
}
impl Maker {
    fn part(&mut self, role: Role, pivot: Vec3, boxes: &[(Vec3, [f32; 3], Look)]) -> &mut Self {
        let first = self.model.boxes.len();
        for &(from, size, look) in boxes {
            // Equal boxes with equal looks share their paint.
            let same = self.model.boxes.iter().find(|b| b.size == size && b.look == look).map(|b| b.skin);
            let skin = same.unwrap_or_else(|| self.place([(size[0] + size[2]) as usize * 2, (size[1] + size[2]) as usize]));
            self.model.boxes.push(Cuboid { from, size, grow: if look == Look::Wool { 1.6 } else { 0.0 }, look, skin });
        }
        self.model.parts.push(Part { role, pivot, boxes: first..self.model.boxes.len() });
        self
    }
    fn place(&mut self, [w, h]: [usize; 2]) -> [usize; 2] {
        let [x, y, tall] = &mut self.shelf;
        if *x + w > 64 {
            (*x, *y, *tall) = (0, *y + *tall, 0);
        }
        let at = [*x, *y];
        *x += w;
        *tall = (*tall).max(h);
        assert!(w <= 64 && at[1] + h <= 64, "a skin does not fit");
        at
    }
    fn four_legs(&mut self, x: f32, front: f32, back: f32, size: [f32; 3]) -> &mut Self {
        for (sx, z, phase) in [(1.0, back, 0.0), (-1.0, back, PI), (1.0, front, PI), (-1.0, front, 0.0)] {
            self.part(Role::Leg(phase), [x * sx, size[1], z], &[([-size[0] / 2.0, -size[1], -size[2] / 2.0], size, Look::Leg)]);
        }
        self
    }
}

pub fn model(s: Species) -> &'static Model {
    static MODELS: OnceLock<Vec<Model>> = OnceLock::new();
    &MODELS.get_or_init(|| Species::ALL.into_iter().map(make).collect())[s as usize]
}
fn make(s: Species) -> Model {
    use Look::*;
    let mut m = Maker { model: Model { parts: Vec::new(), boxes: Vec::new() }, shelf: [0; 3] };
    match s {
        Species::Pig => {
            m.part(Role::Body, [0.0, 6.0, 0.0], &[([-5.0, 0.0, -8.0], [10.0, 8.0, 16.0], Hide)]);
            m.part(Role::Head, [0.0, 12.0, 7.0], &[([-4.0, -4.0, 0.0], [8.0, 8.0, 7.0], Face), ([-2.0, -3.0, 7.0], [4.0, 3.0, 1.0], Snout), ([-4.0, 3.0, 2.0], [2.0, 2.0, 1.0], Hide), ([2.0, 3.0, 2.0], [2.0, 2.0, 1.0], Hide)]);
            m.four_legs(3.0, 5.0, -6.0, [4.0, 6.0, 4.0]);
        }
        Species::Cow => {
            m.part(Role::Body, [0.0, 12.0, 0.0], &[([-6.0, 0.0, -9.0], [12.0, 10.0, 18.0], Hide)]);
            m.part(Role::Head, [0.0, 20.0, 8.0], &[([-4.0, -4.0, 0.0], [8.0, 8.0, 6.0], Face), ([-3.0, -4.0, 6.0], [6.0, 3.0, 1.0], Snout), ([-6.0, 2.0, 2.0], [2.0, 3.0, 1.0], Horn), ([4.0, 2.0, 2.0], [2.0, 3.0, 1.0], Horn)]);
            m.four_legs(4.0, 6.0, -7.0, [4.0, 12.0, 4.0]);
        }
        Species::Sheep => {
            m.part(Role::Body, [0.0, 12.0, 0.0], &[([-4.0, 0.0, -8.0], [8.0, 6.0, 15.0], Hide), ([-4.0, 0.0, -8.0], [8.0, 7.0, 15.0], Wool)]);
            m.part(Role::Head, [0.0, 18.0, 6.0], &[([-3.0, -4.0, 0.0], [6.0, 6.0, 7.0], Face), ([-3.0, -3.0, -1.0], [6.0, 6.0, 5.0], Wool)]);
            m.four_legs(3.0, 5.0, -6.0, [4.0, 12.0, 4.0]);
        }
        Species::Chicken => {
            m.part(Role::Body, [0.0, 5.0, 0.0], &[([-3.0, 0.0, -4.0], [6.0, 6.0, 8.0], Hide), ([-2.0, 4.0, -6.0], [4.0, 4.0, 3.0], Wing)]);
            m.part(Role::Head, [0.0, 9.0, 4.0], &[([-2.0, 0.0, -2.0], [4.0, 6.0, 3.0], Face), ([-1.0, 2.0, 1.0], [2.0, 2.0, 2.0], Beak), ([0.0, 6.0, -2.0], [1.0, 1.0, 3.0], Comb)]);
            for (x, phase) in [(1.5, 0.0), (-1.5, PI)] {
                m.part(Role::Leg(phase), [x, 5.0, 0.0], &[([-0.5, -5.0, -0.5], [1.0, 5.0, 1.0], Leg), ([-1.5, -5.0, -0.5], [3.0, 1.0, 3.0], Leg)]);
            }
            m.part(Role::Wing(true), [4.0, 11.0, 0.0], &[([-1.0, -4.0, -3.0], [1.0, 4.0, 6.0], Wing)]);
            m.part(Role::Wing(false), [-4.0, 11.0, 0.0], &[([0.0, -4.0, -3.0], [1.0, 4.0, 6.0], Wing)]);
        }
        Species::Zombie | Species::Skeleton => {
            let bony = s == Species::Skeleton;
            let (chest, arm, leg, limb) = if bony { (Ribs, Bone, Bone, 2.0) } else { (Shirt, Sleeve, Trousers, 4.0) };
            m.part(Role::Body, [0.0, 12.0, 0.0], &[([-4.0, 0.0, -2.0], [8.0, 12.0, 4.0], chest)]);
            m.part(Role::Head, [0.0, 24.0, 0.0], &[([-4.0, 0.0, -4.0], [8.0; 3], Face)]);
            let out = 4.0 + limb / 2.0;
            for (left, x, phase) in [(true, 1.0, PI), (false, -1.0, 0.0)] {
                let mut boxes = vec![([-limb / 2.0, -10.0, -limb / 2.0], [limb, 12.0, limb], arm)];
                if bony && !left {
                    boxes.extend([([-0.5, -11.0, -6.0], [1.0, 2.0, 12.0], Bow), ([-0.5, -9.0, -7.0], [1.0, 2.0, 2.0], Bow), ([-0.5, -9.0, 5.0], [1.0, 2.0, 2.0], Bow)]);
                }
                m.part(Role::Arm(left), [out * x, 22.0, 0.0], &boxes);
                m.part(Role::Leg(phase), [2.0 * x, 12.0, 0.0], &[([-limb / 2.0, -12.0, -limb / 2.0], [limb, 12.0, limb], leg)]);
            }
        }
        Species::Spider => {
            m.part(Role::Body, [0.0, 9.0, 0.0], &[([-3.0, -3.0, -3.0], [6.0; 3], Leg), ([-5.0, -4.0, -13.0], [10.0, 8.0, 10.0], Hide)]);
            m.part(Role::Head, [0.0, 9.0, 3.0], &[([-4.0, -4.0, 0.0], [8.0, 8.0, 7.0], Face)]);
            for pair in 0..4 {
                let z = 1.5 - pair as f32;
                m.part(Role::Crawl(pair, true), [3.0, 9.0, z], &[([-1.0, -1.0, -1.0], [16.0, 2.0, 2.0], Leg)]);
                m.part(Role::Crawl(pair, false), [-3.0, 9.0, z], &[([-15.0, -1.0, -1.0], [16.0, 2.0, 2.0], Leg)]);
            }
        }
        Species::Puffer => {
            m.part(Role::Body, [0.0, 5.0, 0.0], &[([-4.0, 0.0, -4.0], [8.0, 8.0, 8.0], Stalk)]);
            m.part(Role::Head, [0.0, 12.0, 0.0], &[([-7.0, 0.0, -7.0], [14.0, 11.0, 14.0], Cap)]);
            m.four_legs(2.6, 3.0, -3.0, [4.0, 5.0, 4.0]);
        }
    }
    m.model
}

/// A turn and a move: columns, then where the origin goes.
#[derive(Clone, Copy)]
struct Frame([Vec3; 3], Vec3);
impl Frame {
    fn apply(&self, p: Vec3) -> Vec3 {
        std::array::from_fn(|i| self.1[i] + self.0[0][i] * p[0] + self.0[1][i] * p[1] + self.0[2][i] * p[2])
    }
    /// This frame with a part's pivot, its turns about x, then y, then z, and a size.
    fn at(&self, pivot: Vec3, turn: Vec3, size: f32) -> Frame {
        let [(sx, cx), (sy, cy), (sz, cz)] = turn.map(f32::sin_cos);
        // x about x: +z sinks. y: +z goes toward -x, as Minecraft's yaw.
        let rotate = |[x, y, z]: Vec3| {
            let (y, z) = (y * cx - z * sx, y * sx + z * cx);
            let (x, z) = (x * cy - z * sy, x * sy + z * cy);
            [x * cz - y * sz, x * sz + y * cz, z]
        };
        let turned = |p: Vec3| {
            let p = rotate(p);
            std::array::from_fn(|i| (self.0[0][i] * p[0] + self.0[1][i] * p[1] + self.0[2][i] * p[2]) * size)
        };
        Frame([turned([1.0, 0.0, 0.0]), turned([0.0, 1.0, 0.0]), turned([0.0, 0.0, 1.0])], self.apply(pivot))
    }
}

/// How bright a face is by the way it looks.
fn shade(n: Vec3) -> f32 {
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
    let n = n.map(|v| v / l);
    n[0] * n[0] * 0.6 + n[2] * n[2] * 0.8 + n[1] * n[1] * if n[1] > 0.0 { 1.0 } else { 0.5 }
}
pub fn tinted(c: Vec3, k: f32, alpha: u8) -> [u8; 4] {
    let v = c.map(|c| (c * k * 255.0).clamp(0.0, 255.0) as u8);
    [v[0], v[1], v[2], alpha]
}

/// The corners of a box's faces, counter-clockwise from outside, from the upper left as one looks at the face.
const FACES: [[usize; 4]; 6] = [[4, 0, 1, 5], [2, 6, 7, 3], [3, 1, 0, 2], [6, 4, 5, 7], [2, 0, 4, 6], [7, 5, 1, 3]];

fn cuboid(out: &mut Vec<Vertex>, f: &Frame, lo: Vec3, hi: Vec3, color: Vec3, uv: impl Fn(usize) -> [[f32; 2]; 4]) {
    let corners: [Vec3; 8] = std::array::from_fn(|i| f.apply([if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }]));
    for (d, face) in FACES.iter().enumerate() {
        let axis = [1, 1, 2, 2, 0, 0][d];
        let sign = if d & 1 == 0 { -1.0 } else { 1.0 };
        let c = tinted(color, shade(f.0[axis].map(|v| v * sign)), 255);
        let uv = uv(d);
        out.extend((0..4).map(|i| Vertex { pos: corners[face[i]], uv: uv[i], color: c }));
    }
}

/// Adds a mob's triangles. `light` is the colour of the light it stands in.
pub fn mob(out: &mut Vec<Vertex>, m: &Mob, eye: [f64; 3], part: f32, light: Vec3) {
    let s = m.shown(part);
    let scale = m.scale();
    let mut light = light;
    if m.hurt > 0 || !m.alive() {
        light = [light[0].max(0.3), light[1] * 0.45, light[2] * 0.45];
    } else if m.fire > 0 {
        light = [1.0, 0.75, 0.45];
    } else if m.swell > 0 && (s.swell * 10.0) as i32 % 2 == 0 {
        light = [1.0, 0.92, 0.7];
    }
    let fallen = ((m.dying as f32 + part) / 20.0 * 1.6).max(0.0).sqrt().min(1.0) * if m.alive() { 0.0 } else { PI / 2.0 };
    let at: Vec3 = std::array::from_fn(|i| (s.at[i] - eye[i]) as f32);
    let k = scale / 16.0;
    let ground = Frame([[k, 0.0, 0.0], [0.0, k, 0.0], [0.0, 0.0, k]], at).at([0.0; 3], [0.0, s.yaw.to_radians(), 0.0], 1.0).at([0.0; 3], [0.0, 0.0, fallen], 1.0);
    let model = model(m.species);
    let corner = art::skin(m.species);
    for p in &model.parts {
        let (turn, mut lift, mut size) = pose(m, &s, p.role, part);
        if m.baby() && matches!(p.role, Role::Head) {
            size *= 1.6;
        }
        lift += p.pivot[1];
        let f = ground.at([p.pivot[0], lift, p.pivot[2]], turn, size);
        for b in &model.boxes[p.boxes.clone()] {
            if b.look == Look::Wool && m.shorn {
                continue;
            }
            const DYES: [Vec3; 5] = [[1.0, 1.0, 1.0], [0.6, 0.6, 0.62], [0.33, 0.33, 0.36], [0.56, 0.4, 0.28], [1.0, 0.72, 0.8]];
            let color = if b.look == Look::Wool { std::array::from_fn(|i| light[i] * DYES[m.color as usize % 5][i]) } else { light };
            let lo = b.from.map(|v| v - b.grow);
            let hi: Vec3 = std::array::from_fn(|i| b.from[i] + b.size[i] + b.grow);
            let whole = b.size.map(|v| v as i32);
            cuboid(out, &f, lo, hi, color, |d| {
                let ([x, y], [w, h]) = net(d, whole);
                let x = (corner[0] + b.skin[0]) as f32 + x as f32;
                let y = (corner[1] + b.skin[1]) as f32 + y as f32;
                let u = |v: f32| v / art::SIZE as f32;
                let (x0, y0, x1, y1) = (u(x + 0.02), u(y + 0.02), u(x + w as f32 - 0.02), u(y + h as f32 - 0.02));
                [[x0, y0], [x0, y1], [x1, y1], [x1, y0]]
            });
        }
    }
}

/// A part's turns, how far it is lifted, and its size.
fn pose(m: &Mob, s: &Shown, role: Role, part: f32) -> (Vec3, f32, f32) {
    let step = s.limb * 0.6662 * if m.baby() { 3.0 } else { 1.0 };
    let sp = s.limb_speed;
    let bob = (m.age as f32 + part) * 0.09;
    match role {
        Role::Body => ([0.0; 3], 0.0, 1.0),
        Role::Head => {
            let turn = wrap(s.head_yaw - s.yaw).to_radians();
            if s.graze > 0.0 {
                // `Sheep.getHeadEatPositionScale` and `getHeadEatAngleScale`.
                let t = s.graze - part;
                let down = if t < 4.0 { t.max(0.0) / 4.0 } else if t > 36.0 { (40.0 - t).max(0.0) / 4.0 } else { 1.0 };
                let nod = PI / 5.0 + if t > 4.0 && t < 36.0 { 0.22 * ((t - 4.0) / 32.0 * 28.7).sin() } else { 0.0 };
                return ([nod, turn, 0.0], -9.0 * down, 1.0);
            }
            if m.species == Species::Puffer {
                return ([sp * 0.1 * step.sin(), turn, 0.0], 0.0, 1.0 + s.swell * 0.35);
            }
            ([s.pitch.to_radians(), turn, 0.0], 0.0, 1.0)
        }
        Role::Leg(phase) => ([(step + phase).cos() * 1.4 * sp, 0.0, 0.0], 0.0, 1.0),
        Role::Arm(left) => {
            let side = if left { 1.0 } else { -1.0 };
            let sway = [(bob * 0.744).sin() * 0.05, 0.0, side * (bob.cos() * 0.05 + 0.05)];
            let blow = ((1.0 - (1.0 - s.swing).powi(2)) * PI).sin();
            if m.species == Species::Skeleton && m.raised {
                // `ArmPose.BOW_AND_ARROW`: both arms toward what it aims at.
                let aim = [-PI / 2.0 + s.pitch.to_radians(), wrap(s.head_yaw - s.yaw).to_radians() + if left { 0.5 } else { -0.1 }, 0.0];
                return (aim, 0.0, 1.0);
            }
            if m.species == Species::Zombie {
                let up = if m.raised { PI / 1.5 } else { PI / 2.25 };
                return ([-up - blow * 0.6 + sway[0], side * 0.1, sway[2]], 0.0, 1.0);
            }
            ([(step + if left { 0.0 } else { PI }).cos() * sp + sway[0], 0.0, sway[2]], 0.0, 1.0)
        }
        Role::Wing(left) => {
            let a = (s.flap.sin() + 1.0) * s.flap_speed;
            ([0.0, 0.0, if left { a } else { -a }], 0.0, 1.0)
        }
        Role::Crawl(pair, left) => {
            const SPREAD: [f32; 4] = [-0.785, -0.39, 0.39, 0.785];
            const DROP: [f32; 4] = [-0.785, -0.58, -0.58, -0.785];
            let phase = [PI * 1.5, PI / 2.0, PI, 0.0][pair];
            let swing = -((step * 2.0 + phase).cos() * 0.4) * sp;
            let lift = ((step + phase).sin() * 0.4).abs() * sp;
            let side = if left { 1.0 } else { -1.0 };
            // Front legs reach forward: +z for the left ones is a turn toward -yaw.
            ([0.0, side * (-SPREAD[pair] + swing), side * (DROP[pair] + lift)], 0.0, 1.0)
        }
    }
}

/// A block's quads as a small thing: `size` blocks wide, turned by `yaw`, its middle at `at` from the eye.
pub fn block(out: &mut Vec<Vertex>, quads: &[crate::format::Quad], uv: impl Fn(u16, [u8; 2]) -> [f32; 2], tint: [Vec3; 4], at: Vec3, turn: Vec3, size: f32, light: Vec3) {
    let f = Frame([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], at).at([0.0; 3], turn, size);
    for q in quads {
        let bright = if q.dir < 6 && q.shade != 0 {
            let axis = [1, 1, 2, 2, 0, 0][q.dir as usize];
            shade(f.0[axis].map(|v| if q.dir & 1 == 0 { -v } else { v }))
        } else {
            1.0
        };
        let t = tint[q.tint as usize];
        let color = tinted(std::array::from_fn(|i| light[i] * t[i]), bright, 255);
        out.extend((0..4).map(|i| Vertex { pos: f.apply(q.pos[i].map(|v| v as f32 / 32.0 - 0.5)), uv: uv(q.tile, q.uv[i]), color }));
    }
}

/// The sides of an item's pixels that have none beside them: the pixel, and which way the side looks.
fn rims(t: Thing) -> &'static [([u8; 2], u8)] {
    static RIMS: OnceLock<Vec<Vec<([u8; 2], u8)>>> = OnceLock::new();
    let all = RIMS.get_or_init(|| {
        Thing::all()
            .map(|t| {
                let on = |x: i32, y: i32| (0..16).contains(&x) && (0..16).contains(&y) && art::thing(t, x, y).is_some();
                let beside = |x, y| [on(x, y + 1), on(x, y - 1), true, true, on(x - 1, y), on(x + 1, y)];
                (0..256).map(|i| (i % 16, i / 16)).filter(|p| on(p.0, p.1)).flat_map(|(x, y)| (0..6).filter(move |&d| !beside(x, y)[d]).map(move |d| ([x as u8, y as u8], d as u8))).collect()
            })
            .collect()
    });
    &all[(t.id() - crate::items::THINGS) as usize]
}
/// An item's picture given the depth of a pixel, as Minecraft does with everything held that is no block. `size` is
/// its height in blocks. The faces come from the farthest to the nearest, so that it also looks right without depth.
pub fn thing(out: &mut Vec<Vertex>, t: Thing, at: Vec3, turn: Vec3, size: f32, light: Vec3) {
    let f = Frame([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], at).at([0.0; 3], turn, size);
    let patch = art::icon(t);
    let bright = |d: usize| {
        let axis = [1, 1, 2, 2, 0, 0][d];
        // The rim is darker than the picture, or its depth would not show.
        tinted(light, if d == 2 || d == 3 { 0.4 } else { 0.05 } + 0.6 * shade(f.0[axis].map(|v| if d & 1 == 0 { -v } else { v })), 255)
    };
    const HALF: f32 = 1.0 / 32.0;
    let corner = |lo: Vec3, hi: Vec3, i: usize| f.apply([if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }]);
    let mut sides: Vec<(f32, [Vertex; 4])> = rims(t)
        .iter()
        .map(|&([x, y], d)| {
            let (x, y, d) = (x as f32, y as f32, d as usize);
            let (lo, hi) = ([x / 16.0 - 0.5, 0.5 - (y + 1.0) / 16.0, -HALF], [(x + 1.0) / 16.0 - 0.5, 0.5 - y / 16.0, HALF]);
            let uv = patch.uv((x + 0.5) / 16.0, (y + 0.5) / 16.0);
            let q = FACES[d].map(|i| Vertex { pos: corner(lo, hi, i), uv, color: bright(d) });
            let mid: Vec3 = std::array::from_fn(|i| q[0].pos[i] + q[2].pos[i]);
            (crate::math::dot(mid, mid), q)
        })
        .collect();
    sides.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.extend(sides.iter().flat_map(|s| s.1));
    for d in [2, 3] {
        // The back shows the picture mirrored.
        let u = |v: f32| if d == 2 { 1.0 - v } else { v };
        let uv = [patch.uv(u(0.0), 0.0), patch.uv(u(0.0), 1.0), patch.uv(u(1.0), 1.0), patch.uv(u(1.0), 0.0)];
        out.extend((0..4).map(|i| Vertex { pos: corner([-0.5, -0.5, -HALF], [0.5, 0.5, HALF], FACES[d][i]), uv: uv[i], color: bright(d) }));
    }
}

/// A picture standing in the world, seen from both sides or turned to the viewer.
pub fn card(out: &mut Vec<Vertex>, corners: [Vec3; 4], p: Patch, color: [u8; 4]) {
    let uv = [p.uv(0.0, 0.0), p.uv(0.0, 1.0), p.uv(1.0, 1.0), p.uv(1.0, 0.0)];
    out.extend((0..4).map(|i| Vertex { pos: corners[i], uv: uv[i], color }));
}
/// The corners of an upright square of side `size` around `at` that faces someone looking along `yaw` and `pitch`.
pub fn facing(at: Vec3, yaw: f32, pitch: f32, size: f32) -> [Vec3; 4] {
    let m = crate::math::view(yaw, pitch);
    let (r, u) = ([m[0], m[4], m[8]], [m[1], m[5], m[9]]);
    [(-0.5, 0.5), (-0.5, -0.5), (0.5, -0.5), (0.5, 0.5)].map(|(a, b): (f32, f32)| std::array::from_fn(|i| at[i] + (r[i] * a + u[i] * b) * size))
}
/// A plain box from `lo` to `hi`, relative to the eye.
pub fn plain(out: &mut Vec<Vertex>, lo: Vec3, hi: Vec3, color: [u8; 4]) {
    let uv = art::WHITE.uv(0.5, 0.5);
    for face in FACES {
        out.extend(face.map(|i| Vertex { pos: [if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }], uv, color }));
    }
}
/// A box with one patch on every side, in a frame of its own: the empty hand.
pub fn arm(out: &mut Vec<Vertex>, at: Vec3, turn: Vec3, size: Vec3, color: Vec3) {
    let f = Frame([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], at).at([0.0; 3], turn, 1.0);
    let uv = art::WHITE.uv(0.5, 0.5);
    cuboid(out, &f, size.map(|v| -v / 2.0), size.map(|v| v / 2.0), color, |_| [uv; 4]);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DIRS;
    #[test]
    fn boxes_face_outward() {
        let mut out = Vec::new();
        plain(&mut out, [0.0; 3], [1.0, 2.0, 3.0], [255; 4]);
        for (d, q) in out.chunks_exact(4).enumerate() {
            let e = |a: Vec3, b: Vec3| [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let (a, b) = (e(q[0].pos, q[1].pos), e(q[1].pos, q[2].pos));
            let n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
            assert_eq!(n.map(|v| if v.abs() < 1e-6 { 0 } else { v.signum() as i32 }), DIRS[d], "face {d}");
        }
    }
    /// Every mob stands on the ground, looks where its yaw says, and is about as large as what mobs bump into.
    #[test]
    fn mobs_stand_as_large_as_their_boxes() {
        for s in Species::ALL {
            let m = Mob::new(1, s, [10.0, 64.0, 10.0], 0.0, 1);
            let mut out = Vec::new();
            mob(&mut out, &m, [10.0, 64.0, 10.0], 1.0, [1.0; 3]);
            let most = |i: usize| out.iter().map(|v| v.pos[i]).fold(f32::MIN, f32::max);
            let least = out.iter().map(|v| v.pos[1]).fold(f32::MAX, f32::min);
            assert!(least.abs() < 0.25, "{s:?} stands at {least}");
            assert!((most(1) - s.kind().height).abs() < 0.4, "{s:?} is {} high, not {}", most(1), s.kind().height);
            assert!(out.len() % 4 == 0 && out.iter().all(|v| v.uv.iter().all(|u| (0.0..=1.0).contains(u))));
        }
    }
    /// Each open side of each pixel once, looking out: the sides must close the shape the two pictures leave open.
    #[test]
    fn items_have_a_closed_rim_a_pixel_deep() {
        for t in Thing::all() {
            let mut out = Vec::new();
            thing(&mut out, t, [0.0, 0.0, -3.0], [0.0; 3], 16.0, [1.0; 3]);
            let mut area = [0.0f32; 3];
            for q in out[..out.len() - 8].chunks_exact(4) {
                let e = |a: Vec3, b: Vec3| [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let (a, b) = (e(q[0].pos, q[1].pos), e(q[1].pos, q[2].pos));
                let n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
                assert!((crate::math::dot(n, n) - 1.0).abs() < 1e-3, "{t:?}: a side is one pixel by one");
                (0..3).for_each(|i| area[i] += n[i]);
            }
            assert!(out.len() > 60 && area.iter().all(|a| a.abs() < 1e-2), "{t:?}: {area:?}");
        }
    }
    #[test]
    fn heads_turn_and_nod_the_way_the_mob_looks() {
        let mut m = Mob::new(1, Species::Pig, [0.0; 3], 0.0, 1);
        m.head_yaw = 60.0;
        m.pitch = 30.0;
        let mut out = Vec::new();
        mob(&mut out, &m, [0.0; 3], 1.0, [1.0; 3]);
        // The snout is the second box of the second part: yaw 60 looks along (-sin, cos).
        let snout = &out[48..72];
        let mean = |i: usize| snout.iter().map(|v| v.pos[i]).sum::<f32>() / 24.0;
        assert!(mean(0) < -0.2 && mean(2) > 0.5 && mean(1) < 0.6, "{:?}", [mean(0), mean(1), mean(2)]);
    }
}
