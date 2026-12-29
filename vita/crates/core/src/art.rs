//! Every picture that is not a block, painted here pixel by pixel: mobs, items, cracks, sun and moon. One sheet of
//! 256×256. Nothing in it is Mojang's.
use crate::items::Thing;
use crate::mobs::Species;

pub const SIZE: usize = 256;
pub type Color = [u8; 4];

pub use crate::pack::{Patch, Picture};
use crate::pack::pack;

/// The width and height of the sheet in use.
pub fn size() -> [usize; 2] {
    pack().map_or([SIZE; 2], |p| p.size.map(|v| v as usize))
}
impl Patch {
    /// The sheet coordinates of a point of the patch, 0..1 each way.
    pub fn uv(self, u: f32, v: f32) -> [f32; 2] {
        // A hair inside, so that rounding never takes the neighbour's edge.
        let k = |at: u16, side: u16, t: f32, whole: usize| (at as f32 + 0.02 + t * (side as f32 - 0.04)) / whole as f32;
        let [w, h] = size();
        [k(self.0, self.2, u, w), k(self.1, self.3, v, h)]
    }
}
const CRACKS: usize = 8;
const fn square(x: u16, y: u16) -> Patch {
    Patch(x, y, 16, 16)
}
/// This project's own pictures; the overlay has a plainer look where there is none.
fn own(p: Picture) -> Patch {
    match p {
        Picture::Sun => square(128, 176),
        Picture::Moon => square(144, 176),
        Picture::Heart | Picture::Love => square(160, 176),
        Picture::HalfHeart => square(176, 176),
        Picture::NoHeart => square(192, 176),
        Picture::Smoke | Picture::Flame => square(224, 176),
        Picture::Arrow => square(240, 176),
        _ => Patch(214, 182, 4, 4),
    }
}
pub fn picture(p: Picture) -> Patch {
    pack().map_or_else(|| own(p), |k| k.pictures[p as usize])
}
/// The picture a particle shows now; without the game's own, what comes nearest.
pub fn bit(b: crate::specks::Bit, p: &crate::specks::Particle) -> Patch {
    use crate::specks::Bit as B;
    if let Some(all) = pack().and_then(|k| k.bits.get(b as usize)).filter(|a| !a.is_empty()) {
        return all[p.frame(all.len())];
    }
    picture(match b {
        B::Smoke | B::LargeSmoke | B::WhiteSmoke | B::Poof | B::Cloud | B::Cosy | B::Signal | B::Explosion | B::NoxiousGas => Picture::Smoke,
        B::Flame | B::SoulFlame | B::SmallFlame | B::Lava => Picture::Flame,
        B::Heart => Picture::Love,
        _ => Picture::White,
    })
}
/// How cracked a block looks `progress` of the way, 0..1.
pub fn crack(progress: f32) -> Patch {
    let stage = |n: usize| ((progress * n as f32) as usize).min(n - 1);
    match pack() {
        Some(p) => p.cracks[stage(p.cracks.len())],
        None => square(stage(CRACKS) as u16 * 16, 176),
    }
}
fn own_icon(t: Thing) -> Patch {
    let i = t.index() as u16;
    square(i % 16 * 16, 128 + i / 16 * 16)
}
pub fn icon(t: Thing) -> Patch {
    pack().map_or_else(|| own_icon(t), |p| p.items[t.index()].1)
}
/// The flat picture a block is held and shown as, if it is one of those and the game's own pictures are there.
pub fn flat(block: &str) -> Option<Patch> {
    // Asked for every slot of every frame.
    static PLACES: std::sync::OnceLock<std::collections::HashMap<&str, Patch>> = std::sync::OnceLock::new();
    PLACES.get_or_init(|| pack().map_or_else(Default::default, |p| p.flat.iter().map(|f| (f.0.as_str(), f.1)).collect())).get(block).copied()
}
/// A picture by the game's own name for it, as `mob_effect/speed`; there is none without the game's own pictures.
pub fn named(name: &str) -> Option<Patch> {
    static PLACES: std::sync::OnceLock<std::collections::HashMap<&str, Patch>> = std::sync::OnceLock::new();
    PLACES.get_or_init(|| pack().map_or_else(Default::default, |p| p.named.iter().map(|f| (f.0.as_str(), f.1)).collect())).get(name).copied()
}
/// What a thing is drawn from, one picture on the other, each with a colour of its own.
#[derive(Clone, Copy, Debug, Default)]
pub struct Layers {
    all: [(Patch, u32); 3],
    count: u8,
    /// It shimmers.
    pub foil: bool,
}
impl Layers {
    fn put(&mut self, p: Option<Patch>, color: u32) {
        if let Some(p) = p.filter(|_| (self.count as usize) < self.all.len()) {
            self.all[self.count as usize] = (p, color);
            self.count += 1;
        }
    }
    pub fn iter(&self) -> impl Iterator<Item = (Patch, u32)> + '_ {
        self.all[..self.count as usize].iter().copied()
    }
    pub fn first(&self) -> Option<Patch> {
        self.iter().next().map(|l| l.0)
    }
}
/// What tells how a thing looks besides itself: the hand of its dial, and how far a bow is drawn, in ticks.
#[derive(Clone, Copy, Debug, Default)]
pub struct State {
    pub dial: Option<usize>,
    pub drawn: i32,
    pub cast: bool,
}
/// The pictures of a stack; nothing for what has a shape of its own (`assets/minecraft/items/*.json`).
pub fn layers(s: &crate::items::Stack, block: &str, state: State) -> Layers {
    let mut out = Layers { foil: crate::extra::shines(s), ..Default::default() };
    let Some(t) = Thing::of(s.item) else {
        out.put(flat(block), 0xffffff);
        return out;
    };
    const PLAIN: u32 = 0xffffff;
    let name = t.name();
    if pack().is_none() || s.more.none() && state.dial.is_none() && state.drawn == 0 && !state.cast && !matches!(name, "potion" | "splash_potion" | "lingering_potion") {
        out.put(Some(icon(t)), PLAIN);
        return out;
    }
    let e = s.more.get();
    let mut text = String::with_capacity(40);
    let mut find = |parts: &[&str]| {
        text.clear();
        text.push_str("item/");
        parts.iter().for_each(|p| text.push_str(p));
        named(&text)
    };
    match name {
        "potion" | "splash_potion" | "lingering_potion" => {
            out.put(find(&["potion_overlay"]), crate::effects::potion_color(e.potion, &e.effects));
            out.put(find(&[name]), PLAIN);
        }
        "tipped_arrow" => {
            out.put(find(&["tipped_arrow_head"]), crate::effects::potion_color(e.potion, &e.effects));
            out.put(find(&["tipped_arrow_base"]), PLAIN);
        }
        "firework_star" => {
            out.put(find(&["firework_star"]), PLAIN);
            let c = e.bursts.first().and_then(|b| b.colors.first()).copied().unwrap_or(0x8a8a8a);
            out.put(find(&["firework_star_overlay"]), c);
        }
        "compass" | "recovery_compass" | "clock" => {
            // `items/compass.json`: its first picture, of a needle ahead, is the sixteenth; a clock's is the first.
            let n = if name == "clock" { state.dial.unwrap_or(0) } else { (state.dial.unwrap_or(0) + 16) % 32 };
            let digits = [(b'0' + n as u8 / 10) as char, (b'0' + n as u8 % 10) as char];
            let mut b = [0; 2];
            digits.iter().enumerate().for_each(|(i, c)| b[i] = *c as u8);
            out.put(find(&[name, "_", std::str::from_utf8(&b).unwrap_or("00")]), PLAIN);
        }
        "bow" if state.drawn > 0 => out.put(find(&["bow_pulling_", if state.drawn < 13 { "0" } else if state.drawn < 18 { "1" } else { "2" }]), PLAIN),
        "crossbow" if !e.inside.is_empty() => out.put(find(&[if e.inside[0].1.name() == "firework_rocket" { "crossbow_firework" } else { "crossbow_arrow" }]), PLAIN),
        "crossbow" if state.drawn > 0 => {
            let part = state.drawn as f32 / crate::sim::winding(s);
            out.put(find(&["crossbow_pulling_", if part < 0.58 { "0" } else if part < 1.0 { "1" } else { "2" }]), PLAIN);
        }
        "fishing_rod" if state.cast => out.put(find(&["fishing_rod_cast"]), PLAIN),
        n if n.starts_with("leather_") && e.color != 0 => {
            out.put(find(&[n]), e.color);
            out.put(find(&[n, "_overlay"]), PLAIN);
        }
        _ => {}
    }
    if out.count == 0 {
        out.put(Some(icon(t)), PLAIN);
    }
    // `trims/items`: an edge in the colour of the metal.
    if let (Some((metal, _)), Some((at, ..))) = (e.trim, t.item().armor) {
        let metal = crate::wares::lists().materials.get(metal as usize).map_or("", String::as_str);
        out.put(named(["trims/items/helmet_trim", "trims/items/chestplate_trim", "trims/items/leggings_trim", "trims/items/boots_trim"][at.min(3)]), metal_color(metal));
    }
    out
}
/// The middle of each material's palette (`trims/color_palettes`).
pub fn metal_color(name: &str) -> u32 {
    match name {
        "amethyst" => 0x9a5cc6,
        "copper" => 0xb4684d,
        "diamond" => 0x6eecd2,
        "emerald" => 0x11a036,
        "gold" => 0xdeb12d,
        "iron" => 0xececec,
        "lapis" => 0x416e97,
        "netherite" => 0x625859,
        "quartz" => 0xe3d4c4,
        "redstone" => 0x971607,
        "resin" => 0xfc7812,
        _ => 0xffffff,
    }
}
/// Whether there is anything at a pixel of a picture of the sheet.
pub fn solid(p: Patch, x: i32, y: i32) -> bool {
    static OWN: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    if !(0..p.2 as i32).contains(&x) || !(0..p.3 as i32).contains(&y) {
        return false;
    }
    let at = (p.1 as usize + y as usize) * size()[0] + p.0 as usize + x as usize;
    if pack().is_some() { crate::pack::solid(at) } else { OWN.get_or_init(own_sheet)[at * 4 + 3] > crate::pack::SEEN }
}
/// The sheet to draw from, for whoever hands it to the GPU.
pub fn sheet() -> Vec<u8> {
    if pack().is_some() { crate::pack::take_sheet() } else { own_sheet() }
}
/// Each mob's skin is a 64×64 part of the sheet.
pub fn skin(s: Species) -> [u16; 2] {
    [s as u16 % 4 * 64, s as u16 / 4 * 64]
}

pub fn hash(x: i32, y: i32, salt: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77) ^ salt.wrapping_mul(0x27d4_eb2f);
    h = (h ^ h >> 15).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ h >> 12).wrapping_mul(0x297a_2d39);
    h ^ h >> 15
}
/// A colour a little lighter or darker, by `by`.
pub fn lit(c: [i32; 3], by: i32) -> Color {
    let k = |v: i32| (v + by).clamp(0, 255) as u8;
    [k(c[0]), k(c[1]), k(c[2]), 255]
}
fn noise(c: [i32; 3], x: i32, y: i32, spread: i32, salt: u32) -> Color {
    lit(c, (hash(x, y, salt) % 256) as i32 * spread / 256 - spread / 2)
}

struct Canvas(Vec<u8>);
impl Canvas {
    fn dot(&mut self, x: i32, y: i32, c: Color) {
        if (0..SIZE as i32).contains(&x) && (0..SIZE as i32).contains(&y) {
            self.0[(y as usize * SIZE + x as usize) * 4..][..4].copy_from_slice(&c);
        }
    }
    fn patch(&mut self, p: Patch, f: impl Fn(i32, i32) -> Option<Color>) {
        for y in 0..p.2 as i32 {
            for x in 0..p.2 as i32 {
                if let Some(c) = f(x, y) {
                    self.dot(p.0 as i32 + x, p.1 as i32 + y, c);
                }
            }
        }
    }
}

fn own_sheet() -> Vec<u8> {
    let mut c = Canvas(vec![0; SIZE * SIZE * 4]);
    for s in Species::ALL.into_iter().filter(|s| s.own()) {
        let [sx, sy] = skin(s);
        for (i, (b, look)) in crate::models::own(s).cubes().enumerate() {
            let size = b.size.map(|v| v as i32);
            for face in 0..6 {
                let ([fx, fy], [fw, fh]) = crate::models::net(face, size);
                for y in 0..fh {
                    for x in 0..fw {
                        let to = [sx as i32 + b.uv[0] as i32 + fx + x, sy as i32 + b.uv[1] as i32 + fy + y];
                        c.dot(to[0], to[1], paint(s, look, face, x, y, [fw, fh], i as u32));
                    }
                }
            }
        }
    }
    for t in Thing::all() {
        c.patch(own_icon(t), |x, y| thing(t, x, y));
    }
    for stage in 0..CRACKS {
        // Four cracks wander out from the middle, longer at each stage.
        for arm in 0..5i32 {
            let (mut x, mut y) = (8, 8);
            for step in 0..(stage as i32 + 1) * 2 + arm % 2 {
                let r = hash(arm, step, 77) % 4;
                let out = [[1, 0], [0, 1], [-1, 0], [0, -1], [1, 1]][arm as usize];
                let side = [[0, 1], [1, 0], [0, -1], [-1, 0], [1, -1]][arm as usize];
                let go = if r == 0 { side } else if r == 1 { [-side[0], -side[1]] } else { out };
                (x, y) = (x + go[0], y + go[1]);
                if (0..16).contains(&x) && (0..16).contains(&y) {
                    let p = square(stage as u16 * 16, 176);
                    c.dot(p.0 as i32 + x, p.1 as i32 + y, [16, 14, 12, 190]);
                }
            }
        }
    }
    let round = |x: i32, y: i32| (2 * x - 15).pow(2) + (2 * y - 15).pow(2);
    c.patch(own(Picture::Sun), |x, y| (round(x, y) < 230).then(|| if round(x, y) < 130 { [255, 250, 214, 255] } else { [255, 226, 140, 200] }));
    c.patch(own(Picture::Moon), |x, y| {
        let crater = [(5, 6, 5), (10, 9, 7), (8, 4, 2), (6, 11, 3)].iter().any(|&(a, b, r)| (x - a).pow(2) + (y - b).pow(2) < r);
        (round(x, y) < 150).then_some(if crater { [178, 184, 204, 255] } else { [226, 230, 242, 255] })
    });
    for (p, part) in [(own(Picture::Heart), 2), (own(Picture::HalfHeart), 1), (own(Picture::NoHeart), 0)] {
        const ROWS: [u16; 13] = [0b0011100011100, 0b0111110111110, 0b1111111111111, 0b1111111111111, 0b1111111111111, 0b1111111111111, 0b0111111111110, 0b0011111111100, 0b0001111111000, 0b0000111110000, 0b0000011100000, 0b0000001000000, 0];
        let on = |x: i32, y: i32| (0..13).contains(&x) && (0..13).contains(&y) && ROWS[y as usize] >> x & 1 != 0;
        c.patch(p, |x, y| {
            let (x, y) = (x - 1, y - 2);
            let rim = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| on(x + d.0, y + d.1));
            if !on(x, y) {
                return rim.then_some([26, 8, 14, 255]);
            }
            Some(if x < part * 13 / 2 + part / 2 {
                if (2..4).contains(&x) && (2..4).contains(&y) { [255, 200, 200, 255] } else { lit([222, 48, 60], -y * 5) }
            } else {
                [60, 34, 40, 220]
            })
        });
    }
    c.patch(square(208, 176), |_, _| Some([255; 4]));
    c.patch(own(Picture::Smoke), |x, y| (round(x, y) < 160 && !hash(x, y, 5).is_multiple_of(5)).then(|| lit([225, 225, 225], (hash(x, y, 6) % 30) as i32)));
    c.patch(own(Picture::Arrow), |x, y| match (x, y) {
        (0..=2, 6 | 9) | (1..=3, 7..=8) => Some([226, 226, 220, 255]),
        (4..=12, 7..=8) => Some(lit([128, 92, 54], (x % 3) * 6)),
        (13, 6..=9) | (14, 7..=8) => Some([168, 168, 176, 255]),
        _ => None,
    });
    c.0
}

/// What a part of a skin shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Hide,
    Face,
    Snout,
    Leg,
    Horn,
    Wool,
    Wing,
    Beak,
    Comb,
    Shirt,
    Sleeve,
    Trousers,
    Bone,
    Ribs,
    Bow,
    Cap,
    Stalk,
}

/// One pixel of a mob: `face` in the order of `DIRS` with 3 the front, from its upper left corner.
fn paint(s: Species, look: Look, face: usize, x: i32, y: i32, [w, h]: [i32; 2], salt: u32) -> Color {
    use Look::*;
    let salt = salt * 8 + face as u32 + s as u32 * 97;
    let front = face == 3;
    // Eyes: `at` from the outer edge, seen from the front; mirrored on the other side.
    let eye = |at: i32, row: i32, wide: i32| front && (row..row + 2).contains(&y) && ((at..at + wide).contains(&x) || (at..at + wide).contains(&(w - 1 - x)));
    let blotch = |size: i32, part: u32| hash((x + salt as i32) / size, y / size, salt) % 100 < part;
    match (s, look) {
        (Species::Pig, Snout) => if front && y == 1 && (x == 0 || x == w - 1) { [120, 62, 58, 255] } else { noise([232, 160, 150], x, y, 12, salt) },
        (Species::Pig, Leg) if y >= h - 2 && face > 1 => [104, 76, 66, 255],
        (Species::Pig, _) => {
            if look == Face && eye(1, 3, 1) {
                return [34, 26, 30, 255];
            }
            if blotch(3, if look == Hide { 22 } else { 8 }) { noise([150, 104, 84], x, y, 18, salt) } else { noise([226, 172, 154], x, y, 16, salt) }
        }
        (Species::Cow, Horn) => noise([224, 214, 190], x, y, 16, salt),
        (Species::Cow, Snout) => if front && y == 0 && (x == 0 || x == w - 1) { [92, 60, 58, 255] } else { noise([222, 178, 160], x, y, 10, salt) },
        (Species::Cow, Leg) if y >= h - 2 && face > 1 => [58, 48, 44, 255],
        (Species::Cow, _) => {
            if look == Face && eye(1, 2, 1) {
                return [24, 20, 20, 255];
            }
            let blaze = look == Face && front && (3..5).contains(&x);
            if blaze || blotch(4, if look == Face { 0 } else { 30 }) { noise([236, 226, 206], x, y, 14, salt) } else { noise([166, 92, 48], x, y, 22, salt) }
        }
        (Species::Sheep, Wool) => {
            let curl = hash(x / 2, y / 2, salt) % 3;
            noise([232, 230, 224], x, y, 10, salt).map_rgb(|v| v - curl as i32 * 9)
        }
        (Species::Sheep, Face) => {
            if eye(0, 2, 1) { [238, 206, 116, 255] } else if face == 1 || front && y == 0 { noise([224, 220, 212], x, y, 16, salt) } else { noise([66, 58, 58], x, y, 14, salt) }
        }
        (Species::Sheep, Leg) => if y >= h - 1 && face > 1 { [34, 30, 32, 255] } else { noise([72, 64, 62], x, y, 14, salt) },
        (Species::Sheep, _) => noise([214, 186, 172], x, y, 14, salt),
        (Species::Chicken, Beak) => noise([238, 170, 60], x, y, 14, salt),
        (Species::Chicken, Comb) => noise([206, 48, 44], x, y, 20, salt),
        (Species::Chicken, Leg) => noise([222, 160, 70], x, y, 20, salt),
        (Species::Chicken, _) => {
            if look == Face && [4, 5].contains(&face) && x == if face == 4 { w - 2 } else { 1 } && y == 1 {
                return [20, 18, 20, 255];
            }
            let feather = (x + y * 2 + (hash(x, y / 2, salt) % 2) as i32) % 4 == 0;
            let base = if look == Face { [214, 142, 84] } else if look == Wing { [150, 82, 44] } else { [186, 108, 58] };
            if face == 2 && look == Hide { [50, 62, 58, 255] } else { noise(base, x, y, 16, salt).map_rgb(|v| if feather { v - 26 } else { v }) }
        }
        (Species::Zombie, Shirt | Sleeve) => {
            let torn = y >= h - 1 - (hash(x, 0, salt) % 3) as i32 && face > 1;
            if torn && look == Sleeve || look == Sleeve && y > 5 && face > 1 {
                noise([134, 142, 150], x, y, 16, salt)
            } else if look == Shirt && front && x == w / 2 && y < 6 {
                [96, 64, 40, 255]
            } else {
                noise([172, 118, 58], x, y, 26, salt)
            }
        }
        (Species::Zombie, Trousers) => if y >= h - 2 && face > 1 { noise([44, 38, 36], x, y, 10, salt) } else { noise([62, 66, 80], x, y, 18, salt) },
        (Species::Zombie, _) => {
            let hair = face == 1 || face > 1 && y < 1 + (hash(x, 1, salt) % 2) as i32 || face == 2 && y < 5;
            if hair {
                noise([58, 46, 42], x, y, 14, salt)
            } else if eye(1, 3, 2) {
                [236, 232, 206, 255]
            } else if front && y == 6 && (2..6).contains(&x) {
                [70, 52, 58, 255]
            } else {
                noise([140, 148, 156], x, y, 18, salt)
            }
        }
        (Species::Skeleton, Ribs) => if face > 1 && y % 3 == 2 && !(front && x == w / 2) { [66, 62, 58, 255] } else { noise([222, 214, 192], x, y, 16, salt) },
        (Species::Skeleton, Bow) => noise([134, 88, 48], x, y, 24, salt),
        (Species::Skeleton, _) => {
            if look == Face && eye(1, 3, 2) {
                [28, 24, 26, 255]
            } else if look == Face && front && y == 6 && x % 2 == 1 {
                [96, 88, 78, 255]
            } else {
                noise([226, 218, 198], x, y, 18, salt)
            }
        }
        (Species::Spider, Face) if front && matches!((x.min(w - 1 - x), y), (1, 2..=3) | (3, 1) | (2, 5)) => [255, 190, 70, 255],
        (Species::Spider, Hide) if face == 1 && (x - w / 2).abs() < 2 && y % 4 < 2 => noise([170, 92, 50], x, y, 14, salt),
        (Species::Spider, _) => noise([72, 58, 54], x, y, 26, salt),
        (Species::Creeper, Cap) => {
            if eye(3, 5, 2) {
                [40, 26, 34, 255]
            } else if face == 1 && blotch(3, 24) || face > 1 && y < 6 && blotch(3, 18) {
                noise([246, 222, 176], x, y, 14, salt)
            } else {
                noise([202, 96, 52], x, y, 22, salt).map_rgb(|v| if face > 1 { v - y * 4 } else { v })
            }
        }
        (Species::Creeper, Stalk) => noise([232, 212, 174], x, y, 18, salt).map_rgb(|v| if x % 3 == 0 { v - 14 } else { v }),
        (Species::Creeper, _) => noise([186, 154, 112], x, y, 18, salt),
        // The others are only there with the game's own pictures.
        _ => [0; 4],
    }
}
trait MapRgb {
    fn map_rgb(self, f: impl Fn(i32) -> i32) -> Self;
}
impl MapRgb for Color {
    fn map_rgb(self, f: impl Fn(i32) -> i32) -> Self {
        let k = |v: u8| f(v as i32).clamp(0, 255) as u8;
        [k(self[0]), k(self[1]), k(self[2]), self[3]]
    }
}

/// One pixel of an item's 16×16 picture.
fn thing(t: Thing, x: i32, y: i32) -> Option<Color> {
    // Along the diagonal from the lower left, and across it.
    let (along, across) = (x + 15 - y, x - (15 - y));
    let handle = |from: i32, to: i32| ((from..=to).contains(&along) && across.abs() <= 1).then(|| lit([130, 90, 50], if across == 0 { 14 } else { -16 }));
    let iron = |edge: bool| if edge { [112, 116, 128, 255] } else { lit([206, 210, 220], (x - y) * 2) };
    let round = |cx: i32, cy: i32, r: i32| (2 * x - cx).pow(2) + (2 * y - cy).pow(2) < r * r * 4;
    match t.name() {
        "iron_sword" => {
            if (12..=28).contains(&along) && across.abs() <= 1 {
                return Some(iron(across != 0));
            }
            if (9..=11).contains(&along) && across.abs() <= 5 {
                return Some([92, 78, 60, 255]);
            }
            handle(3, 8)
        }
        "iron_pickaxe" => {
            let r = (x - 2).pow(2) + (13 - y).pow(2);
            if (118..=176).contains(&r) && x > 2 && y < 14 { return Some(iron(!(130..=164).contains(&r))); }
            handle(2, 22)
        }
        "iron_axe" => {
            // A blade to one side of the handle's end, wider at its edge.
            let blade = (-10..=-2).contains(&across) && (along - 21).abs() <= 2 + (-across) / 3;
            if blade { return Some(iron(across <= -9 || (along - 21).abs() == 2 + (-across) / 3)); }
            handle(2, 26)
        }
        "iron_shovel" => {
            if (20..=28).contains(&along) && across.abs() <= 4 && (along < 26 || across.abs() < 3) { return Some(iron(across.abs() == 4 || along == 28)); }
            handle(2, 19)
        }
        "shears" => {
            let blade = (x - y).abs() <= 1 && x > 6 && x < 15 || (x + y - 15).abs() <= 1 && y < 9 && x > 6;
            let ring = [(6, 20), (18, 26)].iter().any(|&(a, b)| { let d = (2 * x - a).pow(2) + (2 * y - b).pow(2); (18..64).contains(&d) });
            if blade { Some(iron((x + y) % 5 == 0)) } else if ring { Some([150, 60, 50, 255]) } else { None }
        }
        "wheat" => {
            let stalk = [-3, 0, 3].contains(&across);
            if along < 14 && along > 1 && stalk { Some([176, 146, 60, 255]) } else if (13..=28).contains(&along) && [-4, -3, 0, 1, 4, 5].contains(&across) && (along / 2 + across) % 3 != 0 { Some(lit([224, 188, 84], (along % 4) * 8)) } else { None }
        }
        "carrot" => {
            if (22..=29).contains(&along) && [-3, 0, 3].contains(&across) { return Some([86, 156, 62, 255]); }
            ((3..=22).contains(&along) && across.abs() <= (along + 4) / 6).then(|| lit([236, 134, 40], if along % 5 == 0 { -26 } else { 0 }))
        }
        "wheat_seeds" => [(5, 6), (10, 5), (7, 10), (12, 10), (4, 13)].iter().any(|&(a, b)| (x - a).abs() + (y - b).abs() * 2 < 3).then(|| lit([150, 178, 92], (x * 7 + y * 5) % 30)),
        "cooked_beef" => {
            let bone = round(6, 24, 3) || round(8, 26, 3) || (x + y == 15 || x + y == 16) && x < 7 && y > 8;
            if round(18, 12, 6) { Some(if round(16, 12, 3) { [226, 142, 110, 255] } else { lit([172, 82, 56], (hash(x, y, 9) % 24) as i32) }) } else if bone { Some([236, 228, 206, 255]) } else { None }
        }
        "apple" => {
            if (7..=8).contains(&x) && (1..4).contains(&y) { return Some([104, 72, 40, 255]); }
            if (9..=11).contains(&x) && (2..4).contains(&y) { return Some([92, 160, 66, 255]); }
            (round(11, 18, 5) || round(19, 18, 5) || round(15, 20, 5)).then(|| if (4..6).contains(&x) && (7..9).contains(&y) { [250, 190, 180, 255] } else { lit([204, 44, 48], -(x + y)) })
        }
        "water_bucket" => {
            // A pail, narrower at the foot, full to the brim.
            let half = 6 - (y - 5) / 4;
            let inside = (2 * x - 15).abs() < half * 2 + 1;
            let hoop = (2 * x - 15).pow(2) / 4 + (y - 6).pow(2) * 2;
            if (5..=14).contains(&y) && inside {
                return Some(if (6..=7).contains(&y) && (2 * x - 15).abs() < 9 { lit([64, 124, 232], (x % 3) * 12) } else { iron((2 * x - 15).abs() > half * 2 - 2 || y == 14) });
            }
            (y < 6 && (30..46).contains(&hoop)).then_some([112, 116, 128, 255])
        }
        _ => {
            let s = t.egg()?;
            let (base, spots) = [([226, 172, 154], [150, 104, 84]), ([166, 92, 48], [236, 226, 206]), ([232, 230, 224], [66, 58, 58]), ([186, 108, 58], [206, 48, 44]), ([140, 148, 156], [172, 118, 58]), ([226, 218, 198], [90, 84, 78]), ([72, 58, 54], [255, 190, 70]), ([202, 96, 52], [246, 222, 176])][s as usize % 8];
            let d = (2 * x - 15).pow(2) * 14 / 10 + if y < 9 { (2 * y - 18).pow(2) * 7 / 10 } else { (2 * y - 18).pow(2) * 14 / 10 };
            (d < 170).then(|| if d > 128 { lit(base, -50) } else if hash(x / 2, y / 2, 40 + s as u32).is_multiple_of(4) { lit(spots, 0) } else { lit(base, 12 - y * 2) })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_picture_is_there_and_in_its_place() {
        let px = sheet();
        let filled = |p: Patch| (0..p.2 as usize * p.3 as usize).filter(|i| px[((p.1 as usize + i / p.2 as usize) * SIZE + p.0 as usize + i % p.2 as usize) * 4 + 3] > 0).count();
        for t in Thing::all() {
            assert!((20..240).contains(&filled(icon(t))), "{t:?}: {}", filled(icon(t)));
        }
        assert!((1..CRACKS).all(|i| filled(square(i as u16 * 16, 176)) > filled(square(i as u16 * 16 - 16, 176))));
        assert!([Picture::Sun, Picture::Moon, Picture::Heart, Picture::HalfHeart, Picture::NoHeart, Picture::White, Picture::Smoke, Picture::Arrow].iter().all(|p| filled(picture(*p)) > 10));
    }
}
