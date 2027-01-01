//! Mobs and loose things as boxes, posed by Minecraft's animation formulas ([`crate::anim`]) and turned into triangles
//! each frame.
use crate::anim::{Pose, Poses, State, key, setup};
use crate::art::{self, Look, Patch, Picture};
use crate::items::Thing;
use crate::looks::{self, Dress};
use crate::math::Vec3;
use crate::mobs::{Mob, Shown, Species, flag, wrap};
use crate::pack::{Cube, Face, Model, Part};
use std::sync::OnceLock;

/// Moving things, 24 bytes a corner, relative to the eye.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub pos: Vec3,
    pub uv: [f32; 2],
    pub color: [u8; 4],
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

/// A box of this project's own mobs, y up and the front toward +z, with its net's corner on the skin.
#[derive(Clone, Copy, Debug)]
pub struct Box {
    pub from: Vec3,
    pub size: Vec3,
    pub uv: [u16; 2],
}
/// A mob of this project's own make: its body and its wool, and what each box is painted as.
pub struct Own {
    models: [Model; 2],
    boxes: Vec<(Box, Look)>,
}
impl Own {
    pub fn cubes(&self) -> impl Iterator<Item = (&Box, Look)> {
        self.boxes.iter().map(|b| (&b.0, b.1))
    }
}
struct Maker {
    own: Own,
    shelf: [usize; 3],
}
impl Maker {
    fn part(&mut self, name: &str, pivot: Vec3, boxes: &[(Vec3, [f32; 3], Look)]) -> &mut Self {
        self.turned(name, pivot, [0.0; 3], boxes)
    }
    fn turned(&mut self, name: &str, pivot: Vec3, turn: Vec3, boxes: &[(Vec3, [f32; 3], Look)]) -> &mut Self {
        for wool in [false, true] {
            let mut cubes = Vec::new();
            for &(from, size, look) in boxes.iter().filter(|b| (b.2 == Look::Wool) == wool) {
                // Equal boxes with equal looks share their paint.
                let same = self.own.cubes().find(|b| b.0.size == size && b.1 == look).map(|b| b.0.uv);
                let uv = same.unwrap_or_else(|| self.place([(size[0] + size[2]) as usize * 2, (size[1] + size[2]) as usize]).map(|v| v as u16));
                let b = Box { from, size, uv };
                self.own.boxes.push((b, look));
                cubes.push(cube(&b, if wool { 1.6 } else { 0.0 }));
            }
            if !cubes.is_empty() {
                // From here to the game's own space.
                let pose = [pivot[0], 24.0 - pivot[1], -pivot[2], turn[0], turn[1], -turn[2], 1.0, 1.0, 1.0];
                self.own.models[wool as usize].parts.push(Part { key: key(name), parent: None, pose, cubes });
            }
        }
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
        for (side, sx) in [("left", 1.0), ("right", -1.0)] {
            for (end, z) in [("hind", back), ("front", front)] {
                self.part(&format!("{side}_{end}_leg"), [x * sx, size[1], z], &[([-size[0] / 2.0, -size[1], -size[2] / 2.0], size, Look::Leg)]);
            }
        }
        self
    }
}

/// A box of the net's paint as one of the game's kind.
fn cube(b: &Box, grow: f32) -> Cube {
    let size = b.size.map(|v| v as i32);
    let lo: Vec3 = std::array::from_fn(|i| b.from[i] - grow);
    let hi: Vec3 = std::array::from_fn(|i| b.from[i] + b.size[i] + grow);
    let faces = (0..6).map(|d| {
        let ([x, y], [w, h]) = net(d, size);
        let (x0, y0) = ((b.uv[0] as i32 + x) as u16 * 16, (b.uv[1] as i32 + y) as u16 * 16);
        let (x1, y1) = (x0 + w as u16 * 16, y0 + h as u16 * 16);
        // Up and down and before and behind trade places in the game's space, and the corners with them.
        Face { corners: FACES[d].map(|c| (c ^ 6) as u8), uv: [[x0, y0], [x0, y1], [x1, y1], [x1, y0]], dir: [1, 0, 3, 2, 4, 5][d] }
    });
    Cube { lo: [lo[0], -hi[1], -hi[2]], hi: [hi[0], -lo[1], -lo[2]], faces: faces.collect() }
}

pub fn own(s: Species) -> &'static Own {
    static MODELS: OnceLock<Vec<Own>> = OnceLock::new();
    &MODELS.get_or_init(|| Species::ALL.into_iter().filter(|s| s.own()).map(make).collect())[s as usize]
}
fn make(s: Species) -> Own {
    use Look::*;
    let mut m = Maker { own: Own { models: [0, 1].map(|key| Model { key, parts: Vec::new() }), boxes: Vec::new() }, shelf: [0; 3] };
    match s {
        Species::Pig => {
            m.part("body", [0.0, 6.0, 0.0], &[([-5.0, 0.0, -8.0], [10.0, 8.0, 16.0], Hide)]);
            m.part("head", [0.0, 12.0, 7.0], &[([-4.0, -4.0, 0.0], [8.0, 8.0, 7.0], Face), ([-2.0, -3.0, 7.0], [4.0, 3.0, 1.0], Snout), ([-4.0, 3.0, 2.0], [2.0, 2.0, 1.0], Hide), ([2.0, 3.0, 2.0], [2.0, 2.0, 1.0], Hide)]);
            m.four_legs(3.0, 5.0, -6.0, [4.0, 6.0, 4.0]);
        }
        Species::Cow => {
            m.part("body", [0.0, 12.0, 0.0], &[([-6.0, 0.0, -9.0], [12.0, 10.0, 18.0], Hide)]);
            m.part("head", [0.0, 20.0, 8.0], &[([-4.0, -4.0, 0.0], [8.0, 8.0, 6.0], Face), ([-3.0, -4.0, 6.0], [6.0, 3.0, 1.0], Snout), ([-6.0, 2.0, 2.0], [2.0, 3.0, 1.0], Horn), ([4.0, 2.0, 2.0], [2.0, 3.0, 1.0], Horn)]);
            m.four_legs(4.0, 6.0, -7.0, [4.0, 12.0, 4.0]);
        }
        Species::Sheep => {
            m.part("body", [0.0, 12.0, 0.0], &[([-4.0, 0.0, -8.0], [8.0, 6.0, 15.0], Hide), ([-4.0, 0.0, -8.0], [8.0, 7.0, 15.0], Wool)]);
            m.part("head", [0.0, 18.0, 6.0], &[([-3.0, -4.0, 0.0], [6.0, 6.0, 7.0], Face), ([-3.0, -3.0, -1.0], [6.0, 6.0, 5.0], Wool)]);
            m.four_legs(3.0, 5.0, -6.0, [4.0, 12.0, 4.0]);
        }
        Species::Chicken => {
            m.part("body", [0.0, 5.0, 0.0], &[([-3.0, 0.0, -4.0], [6.0, 6.0, 8.0], Hide), ([-2.0, 4.0, -6.0], [4.0, 4.0, 3.0], Wing)]);
            m.part("head", [0.0, 9.0, 4.0], &[([-2.0, 0.0, -2.0], [4.0, 6.0, 3.0], Face), ([-1.0, 2.0, 1.0], [2.0, 2.0, 2.0], Beak), ([0.0, 6.0, -2.0], [1.0, 1.0, 3.0], Comb)]);
            for (x, side) in [(1.5, "left"), (-1.5, "right")] {
                m.part(&format!("{side}_leg"), [x, 5.0, 0.0], &[([-0.5, -5.0, -0.5], [1.0, 5.0, 1.0], Leg), ([-1.5, -5.0, -0.5], [3.0, 1.0, 3.0], Leg)]);
            }
            m.part("left_wing", [4.0, 11.0, 0.0], &[([-1.0, -4.0, -3.0], [1.0, 4.0, 6.0], Wing)]);
            m.part("right_wing", [-4.0, 11.0, 0.0], &[([0.0, -4.0, -3.0], [1.0, 4.0, 6.0], Wing)]);
        }
        Species::Zombie | Species::Skeleton => {
            let bony = s == Species::Skeleton;
            let (chest, arm, leg, limb) = if bony { (Ribs, Bone, Bone, 2.0) } else { (Shirt, Sleeve, Trousers, 4.0) };
            m.part("body", [0.0, 12.0, 0.0], &[([-4.0, 0.0, -2.0], [8.0, 12.0, 4.0], chest)]);
            m.part("head", [0.0, 24.0, 0.0], &[([-4.0, 0.0, -4.0], [8.0; 3], Face)]);
            let out = 4.0 + limb / 2.0;
            for (left, x, side) in [(true, 1.0, "left"), (false, -1.0, "right")] {
                let mut boxes = vec![([-limb / 2.0, -10.0, -limb / 2.0], [limb, 12.0, limb], arm)];
                if bony && !left {
                    boxes.extend([([-0.5, -11.0, -6.0], [1.0, 2.0, 12.0], Bow), ([-0.5, -9.0, -7.0], [1.0, 2.0, 2.0], Bow), ([-0.5, -9.0, 5.0], [1.0, 2.0, 2.0], Bow)]);
                }
                m.part(&format!("{side}_arm"), [out * x, 22.0, 0.0], &boxes);
                m.part(&format!("{side}_leg"), [2.0 * x, 12.0, 0.0], &[([-limb / 2.0, -12.0, -limb / 2.0], [limb, 12.0, limb], leg)]);
            }
        }
        Species::Spider => {
            m.part("body", [0.0, 9.0, 0.0], &[([-3.0, -3.0, -3.0], [6.0; 3], Leg), ([-5.0, -4.0, -13.0], [10.0, 8.0, 10.0], Hide)]);
            m.part("head", [0.0, 9.0, 3.0], &[([-4.0, -4.0, 0.0], [8.0, 8.0, 7.0], Face)]);
            // Spread fore and aft, and hanging down from the body.
            const LEGS: [(&str, f32, f32); 4] = [("front", 0.785, -0.785), ("middle_front", 0.39, -0.58), ("middle_hind", -0.39, -0.58), ("hind", -0.785, -0.785)];
            for (i, (name, spread, drop)) in LEGS.into_iter().enumerate() {
                let z = 1.5 - i as f32;
                m.turned(&format!("left_{name}_leg"), [3.0, 9.0, z], [0.0, spread, drop], &[([-1.0, -1.0, -1.0], [16.0, 2.0, 2.0], Leg)]);
                m.turned(&format!("right_{name}_leg"), [-3.0, 9.0, z], [0.0, -spread, -drop], &[([-15.0, -1.0, -1.0], [16.0, 2.0, 2.0], Leg)]);
            }
        }
        Species::Creeper => {
            m.part("body", [0.0, 5.0, 0.0], &[([-4.0, 0.0, -4.0], [8.0, 8.0, 8.0], Stalk)]);
            m.part("head", [0.0, 12.0, 0.0], &[([-7.0, 0.0, -7.0], [14.0, 11.0, 14.0], Cap)]);
            m.four_legs(2.6, 3.0, -3.0, [4.0, 5.0, 4.0]);
        }
        _ => unreachable!("{s:?} has no looks of this project's own"),
    }
    m.own
}

/// A turn and a move: columns, then where the origin goes.
#[derive(Clone, Copy)]
pub struct Frame(pub [Vec3; 3], pub Vec3);
impl Frame {
    pub const EYE: Frame = Frame([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], [0.0; 3]);
    /// This frame with a matrix's moves in it.
    pub fn then(&self, m: &crate::math::Mat4) -> Frame {
        let turned = |p: Vec3| std::array::from_fn(|i| self.0[0][i] * p[0] + self.0[1][i] * p[1] + self.0[2][i] * p[2]);
        let column = |c: usize| [m[c * 4], m[c * 4 + 1], m[c * 4 + 2]];
        Frame([turned(column(0)), turned(column(1)), turned(column(2))], self.apply(column(3)))
    }

    /// This frame with a part's place, turns and size in it, the game's way.
    pub fn posed(&self, p: &Pose) -> Frame {
        let [(sx, cx), (sy, cy), (sz, cz)] = [p[3], p[4], p[5]].map(f32::sin_cos);
        let cols = [[cz * cy, sz * cy, -sy], [cz * sy * sx - sz * cx, sz * sy * sx + cz * cx, cy * sx], [cz * sy * cx + sz * sx, sz * sy * cx - cz * sx, cy * cx]];
        let turned = |i: usize| {
            let c = cols[i].map(|v| v * p[6 + i]);
            std::array::from_fn(|k| self.0[0][k] * c[0] + self.0[1][k] * c[1] + self.0[2][k] * c[2])
        };
        Frame([turned(0), turned(1), turned(2)], self.apply([p[0], p[1], p[2]]))
    }
    pub fn shift(&self, by: Vec3) -> Frame {
        Frame(self.0, self.apply(by))
    }
    /// Turned about one of its axes, in degrees.
    pub fn turned(&self, axis: usize, degrees: f32) -> Frame {
        let mut p = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0];
        p[3 + axis] = degrees.to_radians();
        self.posed(&p)
    }
    pub fn sized(&self, by: Vec3) -> Frame {
        Frame(std::array::from_fn(|i| self.0[i].map(|v| v * by[i])), self.1)
    }

    pub fn apply(&self, p: Vec3) -> Vec3 {
        std::array::from_fn(|i| self.1[i] + self.0[0][i] * p[0] + self.0[1][i] * p[1] + self.0[2][i] * p[2])
    }
    /// This frame with a part's pivot, its turns about x, then y, then z, and a size.
    pub fn at(&self, pivot: Vec3, turn: Vec3, size: f32) -> Frame {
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
/// `minecraft_mix_light`: how items are lit, by two lamps from above.
fn lit(n: Vec3) -> f32 {
    let one = |v: Vec3| {
        let l = crate::math::dot(v, v).sqrt().max(1e-6);
        v.map(|v| v / l)
    };
    let n = one(n);
    let lamp = |v: Vec3| crate::math::dot(one(v), n).max(0.0);
    ((lamp([0.2, 1.0, -0.7]) + lamp([-0.2, 1.0, 0.7])) * 0.6 + 0.4).min(1.0)
}
pub fn mixed(light: Vec3, rgb: u32) -> Vec3 {
    std::array::from_fn(|i| light[i] * (rgb >> (16 - i * 8) & 255) as f32 / 255.0)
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

/// Where a mob stands and how it is turned and sized: `LivingEntityRenderer.setupRotations` and `scale` of each kind. The
/// frame it gives is the models' own, in sixteenths.
fn stance(m: &Mob, s: &Shown, part: f32, at: Vec3) -> Frame {
    use Species as S;
    let mut f = Frame(Frame::EYE.0, at);
    let age = m.age as f32 + part;
    let turn = 180.0 - s.yaw;
    f = match m.species {
        S::Slime | S::SulfurCube => f.turned(1, turn).sized([m.size as f32; 3]),
        S::Pufferfish => f.shift([0.0, (age * 0.05).cos() * 0.08, 0.0]).turned(1, turn),
        S::Squid | S::GlowSquid => {
            let (up, down) = if m.baby() { (0.25, -0.6) } else { (0.5, -1.2) };
            f.shift([0.0, up, 0.0]).turned(1, turn).turned(0, s.v[2]).turned(1, s.v[3]).shift([0.0, down, 0.0])
        }
        S::Cod | S::Salmon | S::TropicalFish => {
            let f = f.turned(1, turn).turned(1, 4.3 * (0.6 * age).sin());
            if m.wet { f } else { f.shift([0.15, 0.1, 0.0]).turned(2, 90.0) }
        }
        // Asleep it lies on its back, the head where the bed's is.
        S::Villager if m.is(flag::SLEEP) => {
            let (sin, cos) = s.yaw.to_radians().sin_cos();
            let head = 1.4;
            f.shift([sin * head, 0.0, -cos * head]).turned(1, 180.0 - s.yaw).turned(0, -90.0).turned(1, 180.0)
        }
        _ => f.turned(1, turn),
    };
    if m.dying > 0 && !m.alive() && m.species != S::Creaking {
        let fallen = ((m.dying as f32 + part - 1.0).max(0.0) / 20.0 * 1.6).sqrt().min(1.0);
        f = f.turned(2, fallen * if matches!(m.species, S::Spider | S::CaveSpider | S::Silverfish) { 180.0 } else { 90.0 });
    }
    match m.species {
        S::IronGolem if s.limb_speed >= 0.01 => {
            let wave = (((s.limb + 6.0) % 13.0 - 6.5).abs() - 3.25) / 3.25;
            f = f.turned(2, 6.5 * wave);
        }
        S::Drowned if s.v[0] > 0.0 => {
            let h = m.height() / 2.0;
            f = f.shift([0.0, h, 0.0]).turned(0, s.v[0] * (-10.0 - s.pitch)).shift([0.0, -h, 0.0]);
        }
        S::Fox if m.is(flag::POUNCE | flag::PLANTED) => f = f.turned(0, -s.pitch),
        S::Phantom => f = f.turned(0, s.pitch),
        S::Cat if s.v[0] > 0.0 => f = f.shift([0.4 * s.v[0], 0.15 * s.v[0], 0.1 * s.v[0]]).turned(2, 90.0 * s.v[0]),
        S::Panda => f = panda(m, s, part, f),
        _ => {}
    }
    f = f.sized([-1.0, -1.0, 1.0]);
    match m.species {
        S::Creeper => {
            let g = s.swell * FUSE_OVER;
            let wobble = 1.0 + (g * 100.0).sin() * g * 0.01;
            let k = g.clamp(0.0, 1.0).powi(4);
            f = f.sized([(1.0 + k * 0.4) * wobble, (1.0 + k * 0.1) / wobble, (1.0 + k * 0.4) * wobble]);
        }
        S::Slime | S::SulfurCube => {
            let squish = if m.is_ball() { 0.0 } else { s.v[0] / (m.size as f32 * 0.5 + 1.0) };
            let k = 1.0 / (squish + 1.0);
            f = f.sized([0.999 * k, 0.999 / k, 0.999 * k]);
            // `SulfurCubeRenderer.scale`: its model is twice as large as a slime's, and higher.
            if m.species == S::SulfurCube {
                let (down, small) = if m.size <= 1 { (1.24, 1.0) } else { (0.98, 0.5) };
                f = f.sized([small; 3]).shift([0.0, down - 0.0625, 0.0]);
            }
        }
        S::Phantom => f = f.shift([0.0, 1.3125, 0.1875]),
        _ => {}
    }
    f.shift([0.0, -1.501, 0.0]).sized([1.0 / 16.0; 3])
}
/// `getSwelling` counts to two ticks before the end.
const FUSE_OVER: f32 = 30.0 / 28.0;
/// `PandaRenderer.setupRotations`: rolls, sits and lies on its back.
fn panda(m: &Mob, s: &Shown, part: f32, mut f: Frame) -> Frame {
    let baby = m.baby();
    if m.count[1] > 0 {
        let y = if baby { 0.3 } else { 0.8 };
        let t = m.count[1] as f32 + part;
        let quarter = (t / 8.0).floor().min(4.0);
        if quarter < 4.0 {
            let a = 90.0 * quarter + 90.0 * ((t - quarter * 8.0) / 7.0).min(1.0);
            let lift = match quarter as i32 {
                0 => (y + 0.2) * (a / 90.0),
                1 => y + 0.2 + (y - 0.2) * (a - 90.0) / 90.0,
                2 => y + y * (270.0 - a) / 90.0,
                _ => y * (360.0 - a) / 90.0,
            };
            f = f.shift([0.0, lift, 0.0]).turned(0, -a);
        }
    }
    let (sit, back) = (s.v[0], s.v[1]);
    if sit > 0.0 {
        f = f.shift([0.0, 0.8 * sit, 0.0]).turned(0, s.pitch + 90.0 * sit).shift([0.0, -sit, 0.0]);
    }
    if back > 0.0 {
        f = f.shift([0.0, if baby { 0.5 } else { 1.3 } * back, 0.0]).turned(0, s.pitch + 180.0 * back);
    }
    f
}

/// What a drawing works with, kept from one mob to the next.
#[derive(Default)]
struct Desk {
    dress: Vec<Dress>,
    poses: Poses,
    frames: Vec<Frame>,
}
thread_local! {
    static DESK: std::cell::RefCell<Desk> = std::cell::RefCell::default();
}

/// Adds a mob's triangles. `light` is the colour of the light it stands in.
pub fn mob(out: &mut Vec<Vertex>, glass: &mut Vec<Vertex>, m: &Mob, eye: [f64; 3], part: f32, light: Vec3) {
    DESK.with_borrow_mut(|desk| draw(desk, out, glass, m, eye, part, light));
}
/// One of the game's models by itself, as `pose` has it.
pub fn thing(out: &mut Vec<Vertex>, model: &str, skin: &str, ground: &Frame, light: Vec3, pose: impl FnOnce(&mut Poses)) {
    let Some(p) = crate::pack::pack() else { return };
    let (Some(model), Some(skin)) = (p.model(key(model)), p.skin(key(skin))) else { return };
    DESK.with_borrow_mut(|Desk { poses, frames, .. }| {
        poses.reset(&model.parts);
        pose(poses);
        frame(model, poses, ground, frames);
        wear(out, model, poses, frames, [skin.0, skin.1], art::size().map(|v| v as f32), light, 255);
    });
}
/// The player, and where his head and his two arms are.
pub fn person(out: &mut Vec<Vertex>, skin: &str, h: &crate::person::Human, ground: &Frame, light: Vec3) -> Option<[Frame; 3]> {
    let p = crate::pack::pack()?;
    let (model, skin) = (p.model(key("player#main"))?, p.skin(key(skin))?);
    DESK.with_borrow_mut(|Desk { poses, frames, .. }| {
        poses.reset(&model.parts);
        crate::person::pose(poses, h);
        frame(model, poses, ground, frames);
        wear(out, model, poses, frames, [skin.0, skin.1], art::size().map(|v| v as f32), light, 255);
        let of = |name: &str| poses.keys.iter().position(|&k| k == key(name)).map(|i| frames[i]);
        Some([of("head")?, of("right_arm")?, of("left_arm")?])
    })
}
/// A model with a picture of the sheet on it that is no skin of its own.
pub fn overlaid(out: &mut Vec<Vertex>, model: &str, skin: Patch, ground: &Frame, light: Vec3, pose: impl FnOnce(&mut Poses)) {
    let Some(model) = crate::pack::pack().and_then(|p| p.model(key(model))) else { return };
    DESK.with_borrow_mut(|Desk { poses, frames, .. }| {
        poses.reset(&model.parts);
        pose(poses);
        frame(model, poses, ground, frames);
        wear(out, model, poses, frames, [skin.0, skin.1], art::size().map(|v| v as f32), light, 255);
    });
}
/// The space of the game's models where a thing is, sixteenths of a block with y down.
pub fn space(at: Vec3, yaw: f32) -> Frame {
    Frame([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], at).turned(1, -yaw).sized([-1.0 / 16.0, -1.0 / 16.0, 1.0 / 16.0])
}
/// The same for what lives: turned about, and with the feet at the model's 24th sixteenth.
pub fn stood(at: Vec3, yaw: f32) -> Frame {
    Frame(Frame::EYE.0, at).turned(1, 180.0 - yaw).sized([-1.0, -1.0, 1.0]).shift([0.0, -1.501, 0.0]).sized([1.0 / 16.0; 3])
}
/// `ArmorStand.DEFAULT_*_POSE`; its arms are not seen.
pub fn stand(p: &mut Poses) {
    for (part, turn) in [("left_arm", [-10.0, 0.0, -10.0f32]), ("right_arm", [-15.0, 0.0, 10.0]), ("left_leg", [-1.0, 0.0, -1.0]), ("right_leg", [1.0, 0.0, 1.0])] {
        let a = p.get(part);
        (0..3).for_each(|i| a[3 + i] = turn[i].to_radians());
    }
}
/// `AbstractBoatModel.animatePaddle`: how far each oar has gone.
pub fn oars(p: &mut Poses, rowed: [f32; 2]) {
    use std::f32::consts::PI;
    for (i, (part, t)) in ["left_paddle", "right_paddle"].into_iter().zip(rowed).enumerate() {
        let a = p.get(part);
        let up = ((-t).sin() + 1.0) / 2.0;
        a[3] = -PI / 3.0 + (PI / 3.0 - PI / 12.0) * up;
        let around = -PI / 4.0 + PI / 2.0 * (((-t + 1.0).sin() + 1.0) / 2.0);
        a[4] = if i == 1 { PI - around } else { around };
    }
}
/// `BookModel.setupAnim`: open so far, with two leaves on their way.
pub fn book(p: &mut Poses, open: f32, leaves: [f32; 2]) {
    let mut turn = |part: &str, a: f32, x: f32| {
        let q = p.get(part);
        q[4] = a;
        q[0] += x;
    };
    turn("left_lid", std::f32::consts::PI + open, 0.0);
    turn("right_lid", -open, 0.0);
    turn("left_pages", open, open.sin());
    turn("right_pages", -open, open.sin());
    turn("flip_page1", open - open * 2.0 * leaves[0], open.sin());
    turn("flip_page2", open - open * 2.0 * leaves[1], open.sin());
}
/// `EvokerFangsModel`: they rise and snap, `t` from 0 to 1.
pub fn fangs(p: &mut Poses, t: f32) {
    let open = 1.0 - (t * 2.0).min(1.0).powi(3);
    p.get("upper_jaw")[5] = std::f32::consts::PI - open * 0.35 * std::f32::consts::PI;
    p.get("lower_jaw")[5] = std::f32::consts::PI + open * 0.35 * std::f32::consts::PI;
    p.get("base")[1] -= (t + (t * 2.7).sin()) * 7.2;
}
fn draw(desk: &mut Desk, out: &mut Vec<Vertex>, glass: &mut Vec<Vertex>, m: &Mob, eye: [f64; 3], part: f32, light: Vec3) {
    let s = m.shown(part);
    let hurt = m.hurt > 0 || !m.alive() && m.species != Species::Creaking;
    let mood = |light: Vec3| {
        if hurt {
            [light[0].max(0.3), light[1] * 0.45, light[2] * 0.45]
        } else if m.fire > 0 {
            [1.0, 0.75, 0.45]
        } else if m.swell > 0 && (s.swell * 10.0) as i32 % 2 == 0 {
            [1.0, 0.92, 0.7]
        } else {
            light
        }
    };
    let at: Vec3 = std::array::from_fn(|i| (s.at[i] - eye[i]) as f32);
    let ground = stance(m, &s, part, at);
    let state = State {
        pos: (s.limb - s.limb_speed * (1.0 - part)) * if m.baby() { 3.0 } else { 1.0 },
        speed: if m.alive() && m.mount.is_none() { s.limb_speed } else { 0.0 },
        age: m.age as f32 + part,
        y_rot: wrap(s.head_yaw - s.yaw),
        x_rot: s.pitch,
        swing: if s.swing > 0.0 { 1.0 - s.swing } else { 0.0 },
        baby: m.baby(),
        partial: part,
        v: s.v,
    };
    let sheet = art::size().map(|v| v as f32);
    let Desk { dress, poses, frames } = desk;
    dress.clear();
    let mut hand = None;
    if let Some(p) = crate::pack::pack() {
        looks::dress(m, dress);
        let mut posed = 0;
        for (i, d) in dress.iter().enumerate() {
            let (Some(model), Some(skin)) = (p.model(d.model), p.skin(d.skin)) else { continue };
            // Layers on one model share its pose.
            if posed != d.model {
                poses.reset(&model.parts);
                setup(m, &state, poses);
                frame(model, poses, &ground, frames);
                posed = d.model;
                let arm = key("right_arm");
                hand = hand.or_else(|| poses.keys.iter().position(|&k| k == arm).map(|i| frames[i]));
            }
            let light = if d.bright { [1.0; 3] } else { mood(light) };
            // What one sees through comes after all else.
            let through = d.alpha < 255 || m.is_ball() || i == 1 && matches!(m.species, Species::Slime | Species::SulfurCube | Species::Breeze);
            let out = if through { &mut *glass } else { &mut *out };
            wear(out, model, poses, frames, [skin.0, skin.1], sheet, std::array::from_fn(|i| light[i] * d.color[i]), d.alpha);
        }
        if m.species == Species::Mooshroom && !m.baby() {
            mushrooms(out, m, poses, frames, light);
        }
        if let Some(h) = m.held {
            held(out, m, h, hand, poses, frames, light, p);
        }
    } else if m.species.own() {
        let own = own(m.species);
        for (i, model) in own.models.iter().enumerate() {
            if i == 1 && m.is(flag::SHORN) {
                continue;
            }
            poses.reset(&model.parts);
            setup(m, &state, poses);
            let small = if m.baby() { 0.5 } else { 1.0 };
            let ground = ground.shift([0.0, 24.0 * (1.0 - small), 0.0]).sized([small; 3]);
            frame(model, poses, &ground, frames);
            let light = mood(light);
            let color = if i == 1 { looks::wool(m.color) } else { [1.0; 3] };
            wear(out, model, poses, frames, art::skin(m.species), sheet, std::array::from_fn(|k| light[k] * color[k]), 255);
        }
    }
}
fn frame(model: &Model, poses: &Poses, ground: &Frame, frames: &mut Vec<Frame>) {
    frames.clear();
    for (p, pose) in model.parts.iter().zip(&poses.all) {
        let on = p.parent.map_or(ground, |i| &frames[i as usize]);
        frames.push(on.posed(pose));
    }
}
/// A model's boxes with a skin on them.
#[allow(clippy::too_many_arguments)]
fn wear(out: &mut Vec<Vertex>, model: &Model, poses: &Poses, frames: &[Frame], skin: [u16; 2], sheet: [f32; 2], light: Vec3, alpha: u8) {
    if alpha == 0 {
        return;
    }
    // What hangs on a hidden part is hidden with it.
    let mut hidden = poses.hidden;
    for (i, p) in model.parts.iter().enumerate() {
        if p.parent.is_some_and(|k| hidden >> k & 1 != 0) {
            hidden |= 1 << i;
        }
        if p.cubes.is_empty() || (hidden | poses.bare) >> i & 1 != 0 || poses.all[i][6] == 0.0 {
            continue;
        }
        let f = &frames[i];
        let colors: [[u8; 4]; 6] = std::array::from_fn(|d| tinted(light, shade(f.0[[1, 1, 2, 2, 0, 0][d]].map(|v| if d & 1 == 0 { -v } else { v })), alpha));
        for c in &p.cubes {
            let corners: [Vec3; 8] = std::array::from_fn(|i| f.apply([if i & 1 == 0 { c.lo[0] } else { c.hi[0] }, if i & 2 == 0 { c.lo[1] } else { c.hi[1] }, if i & 4 == 0 { c.lo[2] } else { c.hi[2] }]));
            for q in &c.faces {
                // A hair inside its paint, so that rounding never takes the neighbour's.
                let mid = [(q.uv[0][0] as f32 + q.uv[2][0] as f32) * 0.5, (q.uv[0][1] as f32 + q.uv[2][1] as f32) * 0.5];
                out.extend((0..4).map(|i| {
                    let uv = std::array::from_fn(|k| {
                        let v = q.uv[i][k] as f32;
                        (skin[k] as f32 + (v + (mid[k] - v).signum() * 0.3) / 16.0) / sheet[k]
                    });
                    Vertex { pos: corners[q.corners[i] as usize], uv, color: colors[q.dir as usize] }
                }));
            }
        }
    }
}
/// `MushroomCowMushroomLayer`: two on its back and one on its head.
fn mushrooms(out: &mut Vec<Vertex>, m: &Mob, poses: &Poses, frames: &[Frame], light: Vec3) {
    let Some(patch) = art::flat(if m.look == 1 { "brown_mushroom" } else { "red_mushroom" }) else { return };
    let head = key("head");
    let on_head = poses.keys.iter().position(|&k| k == head).map(|i| frames[i].shift([0.0, -11.2, -3.2]).turned(1, -78.0));
    let ground = frames[0];
    let spots = [Some(ground.shift([3.2, -5.6, 8.0]).turned(1, -48.0)), Some(ground.shift([3.2, -5.6, 8.0]).turned(1, 42.0).shift([1.6, 0.0, -9.6]).turned(1, -48.0)), on_head];
    let color = tinted(light, 1.0, 255);
    for f in spots.into_iter().flatten() {
        for turn in [45.0, -45.0] {
            let f = f.turned(1, turn);
            let q = [[-8.0, -8.0, 0.0], [-8.0, 8.0, 0.0], [8.0, 8.0, 0.0], [8.0, -8.0, 0.0]].map(|p| f.apply(p));
            card(out, q, patch, color);
            card(out, [q[3], q[2], q[1], q[0]], patch, color);
        }
    }
}
/// What a mob has in its hand, or in its mouth.
#[allow(clippy::too_many_arguments)]
fn held(out: &mut Vec<Vertex>, m: &Mob, h: Thing, hand: Option<Frame>, poses: &Poses, frames: &[Frame], light: Vec3, p: &crate::pack::Pack) {
    use Species as S;
    let still = crate::math::moved([0.0; 3]);
    let part = |name: &str| poses.keys.iter().position(|&k| k == key(name)).map(|i| frames[i]);
    // The frames here are the models': y down and before behind. The hand's own space is ours.
    let ours = |f: Frame| f.sized([-1.0, -1.0, 1.0]);
    match m.species {
        S::Fox => {
            if let Some(f) = part("head") {
                let f = ours(f.shift(if m.baby() { [0.0, 2.0, -5.0] } else { [0.96, 2.2, -8.0] })).turned(0, 90.0).sized([8.0; 3]);
                extruded(out, art::icon(h), &f, &still, light);
            }
        }
        S::Panda | S::Dolphin => {
            if let Some(f) = part("head").or(part("body")) {
                let f = ours(f.shift([0.0, 4.0, -9.0])).sized([8.0; 3]);
                extruded(out, art::icon(h), &f, &still, light);
            }
        }
        S::Allay => {
            if let Some(f) = part("body") {
                let f = ours(f.shift([0.0, 5.0, -4.5])).sized([5.0; 3]);
                extruded(out, art::icon(h), &f, &still, light);
            }
        }
        // Folded arms hide what they hold.
        S::Vindicator if m.foe.is_none() => {}
        S::Witch => {
            if let Some(f) = part("nose") {
                let f = ours(f.shift([1.0, 2.0, -4.0])).sized([7.0; 3]);
                extruded(out, art::icon(h), &f, &still, light);
            }
        }
        _ => {
            let Some(f) = hand else { return };
            // `VexModel.translateToHand`.
            let f = if m.species == S::Vex { f.sized([0.55; 3]).shift([0.75, -2.5, 1.25]) } else { f };
            if h.name() == "bow" {
                // From the arm's sixteenths to the bow's blocks.
                let f = f.sized([1.0, -1.0, -1.0]).then(&crate::math::sized([16.0; 3])).then(&crate::hand::bow());
                return extruded(out, p.pictures[Picture::Bow as usize], &f, &still, light);
            }
            // `thirdperson_righthand` of what is held upright, and of crossbows.
            let f = f.shift([-1.0, 10.0, -2.0]).turned(0, -90.0).turned(1, 180.0);
            let f = if h.name() == "crossbow" { f.shift([2.0, 0.1, -3.0]).turned(0, -90.0).turned(2, -60.0).sized([14.4; 3]) } else { f.shift([0.0, 4.0, 0.5]).turned(1, -90.0).turned(2, 55.0).sized([13.6; 3]) };
            extruded(out, art::icon(h), &f, &still, light);
        }
    }
}

/// Puts quads around the eye in order from the farthest, for shapes with hollows drawn without depth.
pub fn far_first(out: &mut [Vertex]) {
    let (quads, _) = out.as_chunks_mut::<4>();
    let far = |q: &[Vertex; 4]| {
        let mid: Vec3 = std::array::from_fn(|i| q.iter().map(|v| v.pos[i]).sum());
        crate::math::dot(mid, mid)
    };
    quads.sort_by(|a, b| far(b).total_cmp(&far(a)));
}

/// `EndCrystalModel.setupAnim` without the slab below it: three cubes, each turned about a slanted axis in the last.
pub fn crystal(p: &mut Poses, time: f32) {
    use std::f32::consts::{FRAC_1_SQRT_2, PI};
    let high = (time * 0.2).sin() / 2.0 + 0.5;
    p.get("outer_glass")[1] += ((high * high + high) * 0.4 - 1.4) * 8.0;
    p.get("base")[6..9].fill(0.0);
    // Sixty degrees about the axis halfway between x and z, by Rodrigues.
    let (sin, cos) = (PI / 3.0).sin_cos();
    let (u, k) = (FRAC_1_SQRT_2, 1.0 - cos);
    let slant = [[cos + u * u * k, -u * sin, u * u * k], [u * sin, cos, -u * sin], [u * u * k, u * sin, cos + u * u * k]];
    let (s, c) = (time * 3.0).to_radians().sin_cos();
    let spin = [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]];
    type Turn = [[f32; 3]; 3];
    let times = |a: Turn, b: Turn| -> Turn { std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum())) };
    for (part, r) in [("outer_glass", times(spin, slant)), ("inner_glass", times(slant, spin)), ("cube", times(slant, spin))] {
        let to = p.get(part);
        (to[3], to[4], to[5]) = (r[2][1].atan2(r[2][2]), (-r[2][0]).clamp(-1.0, 1.0).asin(), r[1][0].atan2(r[0][0]));
    }
}

/// A block's quads as a small thing around the origin of a frame.
pub fn block(out: &mut Vec<Vertex>, quads: &[crate::format::Laid], uv: impl Fn(u16, [u8; 2]) -> [f32; 2], tint: [Vec3; 4], f: &Frame, light: Vec3) {
    // Whatever moves or is held has no water around it.
    for q in quads.iter().filter(|q| q.hue() != 3) {
        let bright = if q.dir < 6 && q.shade != 0 {
            let axis = [1, 1, 2, 2, 0, 0][q.dir as usize];
            shade(f.0[axis].map(|v| if q.dir & 1 == 0 { -v } else { v }))
        } else {
            1.0
        };
        let t = tint[q.hue()];
        let color = tinted(std::array::from_fn(|i| light[i] * t[i]), bright, 255);
        out.extend((0..4).map(|i| Vertex { pos: f.apply(q.pos[i].map(|v| v as f32 / 32.0 - 0.5)), uv: uv(q.tile, q.uv[i]), color }));
    }
}

/// The sides of a picture's pixels that have none beside them: the pixel, and which way the side looks.
type Rim = std::sync::Arc<[([u8; 2], u8)]>;
fn rim(p: Patch) -> Rim {
    static KNOWN: std::sync::Mutex<Vec<(Patch, Rim)>> = std::sync::Mutex::new(Vec::new());
    let mut known = KNOWN.lock().unwrap();
    if let Some(r) = known.iter().find(|k| k.0 == p) {
        return r.1.clone();
    }
    let on = |x: i32, y: i32| art::solid(p, x, y);
    let beside = |x, y| [on(x, y + 1), on(x, y - 1), true, true, on(x - 1, y), on(x + 1, y)];
    let (w, h) = (p.2 as i32, p.3 as i32);
    let r: Rim = (0..w * h).map(|i| (i % w, i / w)).filter(|p| on(p.0, p.1)).flat_map(|(x, y)| (0..6).filter(move |&d| !beside(x, y)[d]).map(move |d| ([x as u8, y as u8], d as u8))).collect();
    known.push((p, r.clone()));
    r
}
/// A picture given the depth of a pixel, as Minecraft does with everything held that is no block: a block wide and high
/// around the origin of a frame. The faces come from the farthest to the nearest, so that it also looks right without
/// depth.
///
/// `view` turns the world into the frame's space, for the lamps hang in the world.
pub fn extruded(out: &mut Vec<Vertex>, patch: Patch, f: &Frame, view: &crate::math::Mat4, light: Vec3) {
    let bright = |d: usize| {
        let axis = [1, 1, 2, 2, 0, 0][d];
        if crate::pack::pack().is_some() {
            let n = f.0[axis].map(|v| if d & 1 == 0 { -v } else { v });
            return tinted(light, lit(std::array::from_fn(|i| (0..3).map(|k| view[i * 4 + k] * n[k]).sum())), 255);
        }
        // The rim is darker than the picture, or its depth would not show.
        tinted(light, if d == 2 || d == 3 { 0.4 } else { 0.05 } + 0.6 * shade(f.0[axis].map(|v| if d & 1 == 0 { -v } else { v })), 255)
    };
    const HALF: f32 = 1.0 / 32.0;
    let n = patch.2.max(1) as f32;
    let corner = |lo: Vec3, hi: Vec3, i: usize| f.apply([if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }]);
    // The rim lies a little under the two pictures and its sides over each other's ends: where edges only meet, the
    // GPU's rounding leaves gaps that one sees through.
    const LIP: f32 = 0.05 / 16.0;
    let mut sides: Vec<(f32, [Vertex; 4])> = rim(patch)
        .iter()
        .map(|&([x, y], d)| {
            let (x, y, d) = (x as f32, y as f32, d as usize);
            let (mut lo, mut hi) = ([x / n - 0.5, 0.5 - (y + 1.0) / n, -HALF], [(x + 1.0) / n - 0.5, 0.5 - y / n, HALF]);
            let across = if d > 3 { 1 } else { 0 };
            (lo[1 - across], hi[1 - across]) = (lo[1 - across] + LIP, hi[1 - across] - LIP);
            (lo[across], hi[across]) = (lo[across] - LIP, hi[across] + LIP);
            let uv = patch.uv((x + 0.5) / n, (y + 0.5) / n);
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

/// The edges of a picture's pixels, those of one line together: the way they look, the line, and from where to where.
/// What lies between two edges of a line is within the thing, or a hole in the picture, which is not drawn.
type Lines = std::sync::Arc<[[u8; 4]]>;
fn lines(p: Patch) -> Lines {
    static KNOWN: std::sync::Mutex<Vec<(Patch, Lines)>> = std::sync::Mutex::new(Vec::new());
    let mut known = KNOWN.lock().unwrap();
    if let Some(l) = known.iter().find(|k| k.0 == p) {
        return l.1.clone();
    }
    let mut all: std::collections::BTreeMap<(u8, u8), [u8; 2]> = Default::default();
    for &([x, y], d) in rim(p).iter() {
        let (line, at) = if d < 4 { (y, x) } else { (x, y) };
        let to = all.entry((d, line)).or_insert([at, at + 1]);
        *to = [to[0].min(at), to[1].max(at + 1)];
    }
    let l: Lines = all.into_iter().map(|((d, line), [a, b])| [d, line, a, b]).collect();
    known.push((p, l.clone()));
    l
}
/// The same as [`extruded`] with a third of its faces, for what is drawn with depth; how many they are.
pub fn solid(out: &mut Vec<Vertex>, patch: Patch, f: &Frame, light: Vec3) -> usize {
    const HALF: f32 = 1.0 / 32.0;
    const LIP: f32 = 0.05 / 16.0;
    let n = patch.2.max(1) as f32;
    let bright: [[u8; 4]; 6] = std::array::from_fn(|d| {
        let normal = f.0[[1, 1, 2, 2, 0, 0][d]].map(|v| if d & 1 == 0 { -v } else { v });
        let k = if crate::pack::pack().is_some() { lit(normal) } else { 0.6 * shade(normal) + if d == 2 || d == 3 { 0.4 } else { 0.05 } };
        tinted(light, k, 255)
    });
    let corner = |lo: Vec3, hi: Vec3, i: usize| f.apply([if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }]);
    let lines = lines(patch);
    for &[d, line, a, b] in lines.iter() {
        let (d, line, a, b) = (d as usize, line as f32, a as f32, b as f32);
        // Seen from behind it is hidden by the thing itself.
        let (lo, hi, from, to) = if d < 4 {
            let y = if d == 0 { 0.5 - (line + 1.0) / n + LIP } else { 0.5 - line / n - LIP };
            ([a / n - 0.5 - LIP, y, -HALF], [b / n - 0.5 + LIP, y, HALF], [a, line + 0.5], [b, line + 0.5])
        } else {
            let x = if d == 4 { line / n - 0.5 + LIP } else { (line + 1.0) / n - 0.5 - LIP };
            ([x, 0.5 - b / n - LIP, -HALF], [x, 0.5 - a / n + LIP, HALF], [line + 0.5, a], [line + 0.5, b])
        };
        for i in FACES[d] {
            // Which end of the line the corner is at.
            let end = if d < 4 { i & 1 != 0 } else { i & 2 == 0 };
            let at = if end { to } else { from };
            out.push(Vertex { pos: corner(lo, hi, i), uv: patch.uv(at[0].clamp(0.02, n - 0.02) / n, at[1].clamp(0.02, n - 0.02) / n), color: bright[d] });
        }
    }
    for d in [2, 3] {
        // The back shows the picture mirrored.
        let u = |v: f32| if d == 2 { 1.0 - v } else { v };
        let uv = [patch.uv(u(0.0), 0.0), patch.uv(u(0.0), 1.0), patch.uv(u(1.0), 1.0), patch.uv(u(1.0), 0.0)];
        out.extend((0..4).map(|i| Vertex { pos: corner([-0.5, -0.5, -HALF], [0.5, 0.5, HALF], FACES[d][i]), uv: uv[i], color: bright[d] }));
    }
    lines.len() + 2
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
/// The same, turned about the line of sight.
pub fn facing_turned(at: Vec3, yaw: f32, pitch: f32, size: f32, turn: f32) -> [Vec3; 4] {
    if turn == 0.0 {
        return facing(at, yaw, pitch, size);
    }
    let m = crate::math::view(yaw, pitch);
    let (r, u) = ([m[0], m[4], m[8]], [m[1], m[5], m[9]]);
    let (s, c) = turn.sin_cos();
    [(-0.5, 0.5), (-0.5, -0.5), (0.5, -0.5), (0.5, 0.5)].map(|(a, b): (f32, f32)| {
        let (a, b) = (a * c - b * s, a * s + b * c);
        std::array::from_fn(|i| at[i] + (r[i] * a + u[i] * b) * size)
    })
}
/// The corners of a flat square that lies `half` to each side of `at`.
pub fn laid(at: Vec3, half: f32) -> [Vec3; 4] {
    [(-1.0, -1.0), (-1.0, 1.0), (1.0, 1.0), (1.0, -1.0)].map(|(x, z)| [at[0] + x * half, at[1], at[2] + z * half])
}
/// A box with its net's paint on it.
fn skinned(out: &mut Vec<Vertex>, f: &Frame, b: &Box, skin: [u16; 2], color: Vec3) {
    let sheet = art::size().map(|v| v as f32);
    let hi: Vec3 = std::array::from_fn(|i| b.from[i] + b.size[i]);
    let size = b.size.map(|v| v as i32);
    cuboid(out, f, b.from, hi, color, |d| {
        let ([x, y], [w, h]) = net(d, size);
        let (x, y) = ((skin[0] + b.uv[0]) as f32 + x as f32, (skin[1] + b.uv[1]) as f32 + y as f32);
        let (x0, y0, x1, y1) = ((x + 0.02) / sheet[0], (y + 0.02) / sheet[1], (x + w as f32 - 0.02) / sheet[0], (y + h as f32 - 0.02) / sheet[1]);
        // Minecraft lays the underside the other way up.
        if d == 0 { [[x0, y1], [x0, y0], [x1, y0], [x1, y1]] } else { [[x0, y0], [x0, y1], [x1, y1], [x1, y0]] }
    });
}
/// A plain box from `lo` to `hi`, relative to the eye.
pub fn plain(out: &mut Vec<Vertex>, lo: Vec3, hi: Vec3, color: [u8; 4]) {
    let uv = art::picture(Picture::White).uv(0.5, 0.5);
    for face in FACES {
        out.extend(face.map(|i| Vertex { pos: [if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }], uv, color }));
    }
}
/// The player's bare arm in eye space, given its matrix from `hand::arm`.
pub fn arm(out: &mut Vec<Vertex>, m: &crate::math::Mat4, light: Vec3) {
    // The arm's box in the player's model hangs at (-5, 2, 0) from -3 to 1 across; y and z are turned round to ours.
    let f = Frame::EYE.then(m).then(&crate::math::sized([1.0 / 16.0, -1.0 / 16.0, -1.0 / 16.0]));
    let cube = Box { from: [-8.0, -12.0, -2.0], size: [4.0, 12.0, 4.0], uv: [0, 0] };
    match crate::pack::pack() {
        Some(p) => {
            let at = p.pictures[Picture::Arm as usize];
            skinned(out, &f, &cube, [at.0, at.1], light);
        }
        None => {
            let uv = art::picture(Picture::White).uv(0.5, 0.5);
            let hi = std::array::from_fn(|i| cube.from[i] + cube.size[i]);
            cuboid(out, &f, cube.from, hi, std::array::from_fn(|i| light[i] * [0.82, 0.62, 0.48][i]), |_| [uv; 4]);
        }
    }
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
        for s in Species::ALL.into_iter().filter(|s| s.own()) {
            let m = Mob::new(1, s, [10.0, 64.0, 10.0], 0.0, 1);
            let mut out = Vec::new();
            mob(&mut out, &mut Vec::new(), &m, [10.0, 64.0, 10.0], 1.0, [1.0; 3]);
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
        for t in crate::items::Thing::all() {
            let mut out = Vec::new();
            extruded(&mut out, art::icon(t), &Frame::EYE.at([0.0, 0.0, -3.0], [0.0; 3], 16.0), &crate::math::moved([0.0; 3]), [1.0; 3]);
            let mut area = [0.0f32; 3];
            for q in out[..out.len() - 8].chunks_exact(4) {
                let e = |a: Vec3, b: Vec3| [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let (a, b) = (e(q[0].pos, q[1].pos), e(q[1].pos, q[2].pos));
                let n = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
                assert!((crate::math::dot(n, n).sqrt() - 1.1).abs() < 1e-3, "{t:?}: a side is one pixel by one, and laps over");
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
        mob(&mut out, &mut Vec::new(), &m, [0.0; 3], 1.0, [1.0; 3]);
        // The snout is the second box of the second part: yaw 60 looks along (-sin, cos).
        let snout = &out[48..72];
        let mean = |i: usize| snout.iter().map(|v| v.pos[i]).sum::<f32>() / 24.0;
        assert!(mean(0) < -0.2 && mean(2) > 0.5 && mean(1) < 0.6, "{:?}", [mean(0), mean(1), mean(2)]);
    }
}
