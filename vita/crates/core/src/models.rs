//! Mobs and loose things as boxes, posed by Minecraft's animation formulas (Horizon's `mobs/anim.rs`) and turned into
//! triangles each frame.
use crate::art::{self, Look, Patch, Picture};
use crate::pack::{Cube, Layer, Part};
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

/// How a part moves, by its name.
#[derive(Clone, Copy, Debug)]
enum Role {
    Still,
    Head,
    /// Swings with the step; the number is its place in the gait.
    Leg(f32),
    Arm(bool),
    Wing(bool),
    /// A spider's: its place in the gait, and which side.
    Crawl(f32, bool),
}
fn role(s: Species, name: &str) -> Role {
    let left = name.starts_with("left");
    let half = if left { PI } else { 0.0 };
    match name {
        "head" => Role::Head,
        "right_arm" | "left_arm" => Role::Arm(left),
        "right_wing" | "left_wing" => Role::Wing(left),
        _ if !name.ends_with("_leg") => Role::Still,
        _ if s == Species::Spider => {
            let place = if name.contains("middle_hind") { PI } else if name.contains("middle_front") { PI / 2.0 } else if name.contains("hind") { 0.0 } else { PI * 1.5 };
            Role::Crawl(place, left)
        }
        "right_front_leg" | "left_front_leg" => Role::Leg(PI - half),
        _ => Role::Leg(half),
    }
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

/// A mob of this project's own make: its layers, and what each box is painted as.
pub struct Own {
    layers: Vec<Layer>,
    looks: Vec<Vec<Look>>,
}
impl Own {
    pub fn cubes(&self) -> impl Iterator<Item = (&Cube, Look)> {
        self.layers.iter().zip(&self.looks).flat_map(|(l, k)| l.parts.iter().flat_map(|p| &p.cubes).zip(k.iter().copied()))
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
                cubes.push(Cube { from, size, grow: [if wool { 1.6 } else { 0.0 }; 3], uv, mirror: false });
                self.own.looks[wool as usize].push(look);
            }
            if !cubes.is_empty() {
                self.own.layers[wool as usize].parts.push(Part { name: name.into(), parent: None, pivot, turn, cubes });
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

pub fn own(s: Species) -> &'static Own {
    static MODELS: OnceLock<Vec<Own>> = OnceLock::new();
    &MODELS.get_or_init(|| Species::ALL.into_iter().map(make).collect())[s as usize]
}
fn make(s: Species) -> Own {
    use Look::*;
    let layer = |wool| Layer { skin: art::skin(s), wool, parts: Vec::new() };
    let mut m = Maker { own: Own { layers: vec![layer(false), layer(true)], looks: vec![Vec::new(); 2] }, shelf: [0; 3] };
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
        Species::Puffer => {
            m.part("body", [0.0, 5.0, 0.0], &[([-4.0, 0.0, -4.0], [8.0, 8.0, 8.0], Stalk)]);
            m.part("head", [0.0, 12.0, 0.0], &[([-7.0, 0.0, -7.0], [14.0, 11.0, 14.0], Cap)]);
            m.four_legs(2.6, 3.0, -3.0, [4.0, 5.0, 4.0]);
        }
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

    fn apply(&self, p: Vec3) -> Vec3 {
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
    // The game's own young have models of their own, as small as they are.
    let own_young = m.baby() && crate::pack::pack().is_none_or(|p| p.mobs[m.species as usize][1].is_empty());
    let scale = if own_young { 0.5 } else { 1.0 };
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
    let swollen = if crate::pack::pack().is_some() { 1.0 + s.swell * s.swell * 0.4 } else { 1.0 };
    let k = scale * swollen / 16.0;
    let ground = Frame([[k, 0.0, 0.0], [0.0, k, 0.0], [0.0, 0.0, k]], at).at([0.0; 3], [0.0, s.yaw.to_radians(), 0.0], 1.0).at([0.0; 3], [0.0, 0.0, fallen], 1.0);
    let from_pack = crate::pack::pack().map(|p| &p.mobs[m.species as usize]);
    let layers = match from_pack {
        Some(both) if m.baby() && !both[1].is_empty() => &both[1],
        Some(both) => &both[0],
        None => &own(m.species).layers,
    };
    let sheet = art::size() as f32;
    let mut frames: Vec<Frame> = Vec::with_capacity(16);
    let mut arm = None;
    for l in layers {
        if l.wool && m.shorn {
            continue;
        }
        const DYES: [Vec3; 5] = [[1.0, 1.0, 1.0], [0.6, 0.6, 0.62], [0.33, 0.33, 0.36], [0.56, 0.4, 0.28], [1.0, 0.72, 0.8]];
        let color = if l.wool { std::array::from_fn(|i| light[i] * DYES[m.color as usize % 5][i]) } else { light };
        frames.clear();
        for p in &l.parts {
            let role = role(m.species, &p.name);
            let (turn, lift, mut size) = pose(m, &s, role, p.turn, part);
            if own_young && matches!(role, Role::Head) {
                size *= 1.6;
            }
            let f = p.parent.map_or(&ground, |i| &frames[i as usize]).at([p.pivot[0], p.pivot[1] + lift, p.pivot[2]], turn, size);
            if matches!(role, Role::Arm(false)) {
                arm = Some(f);
            }
            for b in &p.cubes {
                skinned(out, &f, b, l.skin, sheet, color);
            }
            frames.push(f);
        }
    }
    if let (Some(f), Species::Skeleton, Some(p)) = (arm, m.species, crate::pack::pack()) {
        // From the arm's sixteenths to the bow's blocks.
        let f = f.then(&crate::math::sized([16.0; 3])).then(&crate::hand::bow());
        extruded(out, p.pictures[Picture::Bow as usize], &f, &crate::math::moved([0.0; 3]), light);
    }
}
/// A box with its net's paint on it.
fn skinned(out: &mut Vec<Vertex>, f: &Frame, b: &Cube, skin: [u16; 2], sheet: f32, color: Vec3) {
    let lo = std::array::from_fn(|i| b.from[i] - b.grow[i]);
    let hi: Vec3 = std::array::from_fn(|i| b.from[i] + b.size[i] + b.grow[i]);
    let size = b.size.map(|v| v as i32);
    cuboid(out, f, lo, hi, color, |d| {
        // A mirrored box also trades the paint of its two sides.
        let ([x, y], [w, h]) = net(if b.mirror && d > 3 { d ^ 1 } else { d }, size);
        let (x, y) = ((skin[0] + b.uv[0]) as f32 + x as f32, (skin[1] + b.uv[1]) as f32 + y as f32);
        let (mut x0, y0, mut x1, y1) = ((x + 0.02) / sheet, (y + 0.02) / sheet, (x + w as f32 - 0.02) / sheet, (y + h as f32 - 0.02) / sheet);
        if b.mirror {
            (x0, x1) = (x1, x0);
        }
        if d == 0 && crate::pack::pack().is_some() {
            // Minecraft lays the underside the other way up.
            return [[x0, y1], [x0, y0], [x1, y0], [x1, y1]];
        }
        [[x0, y0], [x0, y1], [x1, y1], [x1, y0]]
    });
}

/// A part's turns, how far it is lifted, and its size.
fn pose(m: &Mob, s: &Shown, role: Role, base: Vec3, part: f32) -> (Vec3, f32, f32) {
    let step = s.limb * 0.6662 * if m.baby() { 3.0 } else { 1.0 };
    let sp = s.limb_speed;
    let bob = (m.age as f32 + part) * 0.09;
    match role {
        Role::Still => (base, 0.0, 1.0),
        Role::Head => {
            let turn = wrap(s.head_yaw - s.yaw).to_radians();
            if s.graze > 0.0 {
                // `Sheep.getHeadEatPositionScale` and `getHeadEatAngleScale`.
                let t = s.graze - part;
                let down = if t < 4.0 { t.max(0.0) / 4.0 } else if t > 36.0 { (40.0 - t).max(0.0) / 4.0 } else { 1.0 };
                let nod = PI / 5.0 + if t > 4.0 && t < 36.0 { 0.22 * ((t - 4.0) / 32.0 * 28.7).sin() } else { 0.0 };
                return ([nod, turn, base[2]], -9.0 * down * if m.baby() { 0.5 } else { 1.0 }, 1.0);
            }
            if m.species == Species::Puffer && crate::pack::pack().is_none() {
                return ([sp * 0.1 * step.sin(), turn, 0.0], 0.0, 1.0 + s.swell * 0.35);
            }
            ([s.pitch.to_radians(), turn, base[2]], 0.0, 1.0)
        }
        Role::Leg(phase) => ([(step + phase).cos() * 1.4 * sp, base[1], base[2]], 0.0, 1.0),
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
            ([base[0], base[1], base[2] + if left { a } else { -a }], 0.0, 1.0)
        }
        Role::Crawl(place, left) => {
            let swing = -((step * 2.0 + place).cos() * 0.4) * sp;
            let lift = ((step + place).sin() * 0.4).abs() * sp;
            let side = if left { 1.0 } else { -1.0 };
            ([base[0], base[1] - side * swing, base[2] + side * lift], 0.0, 1.0)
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

/// A block's quads as a small thing around the origin of a frame.
pub fn block(out: &mut Vec<Vertex>, quads: &[crate::format::Quad], uv: impl Fn(u16, [u8; 2]) -> [f32; 2], tint: [Vec3; 4], f: &Frame, light: Vec3) {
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
    let r: Rim = (0..256).map(|i| (i % 16, i / 16)).filter(|p| on(p.0, p.1)).flat_map(|(x, y)| (0..6).filter(move |&d| !beside(x, y)[d]).map(move |d| ([x as u8, y as u8], d as u8))).collect();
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
    let corner = |lo: Vec3, hi: Vec3, i: usize| f.apply([if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }]);
    let mut sides: Vec<(f32, [Vertex; 4])> = rim(patch)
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
    let uv = art::picture(Picture::White).uv(0.5, 0.5);
    for face in FACES {
        out.extend(face.map(|i| Vertex { pos: [if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }], uv, color }));
    }
}
/// The player's bare arm in eye space, given its matrix from `hand::arm`.
pub fn arm(out: &mut Vec<Vertex>, m: &crate::math::Mat4, light: Vec3) {
    // The arm's box in the player's model hangs at (-5, 2, 0) from -3 to 1 across; y and z are turned round to ours.
    let f = Frame::EYE.then(m).then(&crate::math::sized([1.0 / 16.0, -1.0 / 16.0, -1.0 / 16.0]));
    let cube = Cube { from: [-8.0, -12.0, -2.0], size: [4.0, 12.0, 4.0], grow: [0.0; 3], uv: [0, 0], mirror: false };
    match crate::pack::pack() {
        Some(p) => {
            let at = p.pictures[Picture::Arm as usize];
            skinned(out, &f, &cube, [at.0, at.1], p.size as f32, light);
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
        for t in crate::items::Thing::all() {
            let mut out = Vec::new();
            extruded(&mut out, art::icon(t), &Frame::EYE.at([0.0, 0.0, -3.0], [0.0; 3], 16.0), &crate::math::moved([0.0; 3]), [1.0; 3]);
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
