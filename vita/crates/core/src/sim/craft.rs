//! Boats and minecarts (`AbstractBoat`, `AbstractMinecart` with `OldMinecartBehavior`, and the kinds of the latter).
use super::*;
use crate::blocks::point;
use crate::currents::bath;
use crate::mobs;
use std::f32::consts::{PI, TAU};

/// The player as somebody's rider.
pub const PLAYER: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Make {
    Boat,
    Cart,
    /// What only lies there to sit on, and what goes off at a touch.
    Cushion,
    Crystal,
}
/// Where a boat is (`AbstractBoat.Status`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Lies {
    Water,
    Under,
    UnderFlowing,
    Land,
    #[default]
    Air,
}
#[derive(Clone, Debug)]
pub struct Craft {
    pub id: u32,
    /// The item it is: `oak_chest_boat`, `hopper_minecart`.
    pub name: &'static str,
    pub label: String,
    pub at: [f64; 3],
    pub last: [f64; 3],
    pub velocity: [f64; 3],
    /// Radians, now and a tick before.
    pub yaw: f32,
    pub last_yaw: f32,
    /// How it lies on a slope.
    pub pitch: f32,
    pub last_pitch: f32,
    turn: f32,
    lies: Lies,
    water: f64,
    friction: f32,
    last_y: f64,
    sunk: i32,
    /// Ticks it still shakes from a blow, to which side, and how much of it is broken.
    pub hurt: i32,
    pub side: f32,
    pub damage: f32,
    pub oars: [f32; 2],
    pub rows: [bool; 2],
    pub riders: Vec<u32>,
    on_ground: bool,
    fall: f64,
    flipped: bool,
    pub fuel: i32,
    push: [f64; 2],
    /// Ticks until its TNT goes off; below zero it is not lit.
    pub fuse: i32,
    /// A hopper that a powered rail has shut off.
    shut: bool,
    pub age: i32,
    pub leash: Option<leads::Tie>,
}
impl Craft {
    pub fn new(id: u32, name: &'static str, at: [f64; 3], yaw: f32) -> Self {
        Self {
            id, name, label: String::new(), at, last: at, velocity: [0.0; 3], yaw, last_yaw: yaw, pitch: 0.0, last_pitch: 0.0, turn: 0.0,
            lies: Lies::Air, water: 0.0, friction: 0.0, last_y: 0.0, sunk: 0, hurt: 0, side: 1.0, damage: 0.0, oars: [0.0; 2], rows: [false; 2],
            riders: Vec::new(), on_ground: false, fall: 0.0, flipped: false, fuel: 0, push: [0.0; 2], fuse: -1, shut: false, age: 0, leash: None,
        }
    }
    pub fn make(&self) -> Make {
        match self.name {
            "end_crystal" => Make::Crystal,
            n if n.ends_with("minecart") => Make::Cart,
            n if n.ends_with("cushion") => Make::Cushion,
            _ => Make::Boat,
        }
    }
    pub fn size(&self) -> [f32; 2] {
        match self.make() {
            Make::Cart => [0.98, 0.7],
            Make::Boat => [1.375, 0.5625],
            Make::Cushion => [1.0, 0.25],
            Make::Crystal => [2.0, 2.0],
        }
    }
    pub fn bounds(&self, by: f64) -> [f64; 6] {
        let ([w, h], p) = (self.size().map(f64::from), self.at);
        let r = w / 2.0 + by;
        [p[0] - r, p[1] - by, p[2] - r, p[0] + r, p[1] + h + by, p[2] + r]
    }
    /// `isUnderWater`.
    pub fn under_water(&self) -> bool {
        matches!(self.lies, Lies::Under | Lies::UnderFlowing)
    }
    /// How many things it holds.
    pub fn places(&self) -> usize {
        match self.name {
            "chest_minecart" => 27,
            "hopper_minecart" => 5,
            n if n.contains("_chest_") => 27,
            _ => 0,
        }
    }
    /// Where its things lie among the stores.
    pub fn key(&self) -> [i32; 3] {
        [self.id as i32, HOLD, 0]
    }
    fn room(&self) -> usize {
        match self.make() {
            Make::Boat => if self.places() > 0 { 1 } else { 2 },
            Make::Cart => (self.name == "minecart") as usize,
            Make::Cushion => 1,
            Make::Crystal => 0,
        }
    }
    /// Where a rider sits: `getPassengerAttachmentPoint`; `foot` is how far below the seat his own feet are.
    pub fn seat(&self, who: usize, animal: bool, foot: f64) -> [f64; 3] {
        let mut ahead = 0.0;
        let up = match self.make() {
            Make::Cart => 0.1875,
            Make::Cushion | Make::Crystal => self.size()[1] as f64,
            Make::Boat => {
                ahead = if self.places() > 0 { 0.15 } else { 0.0 };
                if self.riders.len() > 1 {
                    ahead = if who == 0 { 0.2 } else { -0.6 };
                    ahead += if animal { 0.2 } else { 0.0 };
                }
                if self.name.starts_with("bamboo") { 0.5 } else { 0.1875 }
            }
        };
        let (sin, cos) = (self.yaw.sin() as f64, self.yaw.cos() as f64);
        [self.at[0] - sin * ahead, self.at[1] + up - foot, self.at[2] + cos * ahead]
    }
}
/// `Cushion.wouldSurviveAt`: there is something right under it, and no whole block over it.
fn lies(w: &dyn World, at: [f64; 3]) -> bool {
    let mut under = cells([at[0] - 0.5, at[1] - 0.14, at[2] - 0.5, at[0] + 0.4999, at[1] - 1e-6, at[2] + 0.4999]);
    let rests = under.any(|c| {
        w.info(c[0], c[1], c[2]).is_some_and(|i| {
            let (low, high) = (c[1] as f64 + i.outline[1] as f64, c[1] as f64 + i.outline[4] as f64);
            high > low && low < at[1] && high > at[1] - 1.0 / 64.0
        })
    });
    let p = at.map(|v| v.floor() as i32);
    rests && w.info(p[0], p[1], p[2]).is_none_or(|i| !i.opaque)
}
/// The height at which the stores of crafts are kept, where no block can be.
pub const HOLD: i32 = -30000;

/// How high the water stands in a block, from the ground of the world.
fn water_top(w: &dyn World, x: i32, y: i32, z: i32) -> Option<(f64, bool)> {
    let i = w.info(x, y, z).filter(|i| i.fluid && !i.lava)?;
    let more = w.info(x, y + 1, z).is_some_and(|i| i.fluid && !i.lava);
    Some((y as f64 + if more { 1.0 } else { i.amount as f64 / 9.0 }, i.amount >= 8 && !i.falling))
}
fn cells(b: [f64; 6]) -> impl Iterator<Item = [i32; 3]> {
    let (lo, hi) = ([b[0], b[1], b[2]].map(|v| v.floor() as i32), [b[3], b[4], b[5]].map(|v| v.ceil() as i32));
    (lo[0]..hi[0]).flat_map(move |x| (lo[1]..hi[1]).flat_map(move |y| (lo[2]..hi[2]).map(move |z| [x, y, z])))
}
/// Whether nothing solid is in a box.
pub(super) fn free(w: &dyn World, b: [f64; 6]) -> bool {
    let lo = [b[0], b[1] - 1.0, b[2]];
    cells([lo[0], lo[1], lo[2], b[3], b[4], b[5]]).all(|c| {
        w.info(c[0], c[1], c[2]).is_some_and(|i| i.boxes.iter().all(|o| (0..3).any(|k| c[k] as f64 + o[k] as f64 >= b[k + 3] - 1e-6 || c[k] as f64 + o[k + 3] as f64 <= b[k] + 1e-6)))
    })
}
/// The ends of a piece of rail, as `AbstractMinecart.EXITS` has them.
fn exits(shape: &str) -> [[i32; 3]; 2] {
    const W: [i32; 3] = [-1, 0, 0];
    const E: [i32; 3] = [1, 0, 0];
    const N: [i32; 3] = [0, 0, -1];
    const S: [i32; 3] = [0, 0, 1];
    let low = |d: [i32; 3]| [d[0], -1, d[2]];
    match shape {
        "east_west" => [W, E],
        "ascending_east" => [low(W), E],
        "ascending_west" => [W, low(E)],
        "ascending_north" => [N, low(S)],
        "ascending_south" => [low(N), S],
        "south_east" => [S, E],
        "south_west" => [S, W],
        "north_west" => [N, W],
        "north_east" => [N, E],
        _ => [N, S],
    }
}
/// The rail at a place or just under it, and its shape.
fn rail(w: &dyn World, at: [f64; 3]) -> Option<([i32; 3], &str)> {
    let p = at.map(|v| v.floor() as i32);
    let is = |p: [i32; 3]| {
        let id = w.block(p[0], p[1], p[2])?;
        w.blocks().get(id).block.ends_with("rail").then(|| w.blocks().property(id, "shape").unwrap_or("north_south"))
    };
    let under = [p[0], p[1] - 1, p[2]];
    is(under).map(|s| (under, s)).or_else(|| is(p).map(|s| (p, s)))
}
/// `OldMinecartBehavior.getPos`: the point of the track nearest to a place.
fn on_track(w: &dyn World, at: [f64; 3]) -> Option<[f64; 3]> {
    let (p, shape) = rail(w, at)?;
    let [a, b] = exits(shape);
    let end = |e: [i32; 3]| [p[0] as f64 + 0.5 + e[0] as f64 * 0.5, p[1] as f64 + 0.0625 + e[1] as f64 * 0.5, p[2] as f64 + 0.5 + e[2] as f64 * 0.5];
    let (a, b) = (end(a), end(b));
    let d = [b[0] - a[0], (b[1] - a[1]) * 2.0, b[2] - a[2]];
    let part = if d[0] == 0.0 { at[2] - p[2] as f64 } else if d[2] == 0.0 { at[0] - p[0] as f64 } else { ((at[0] - a[0]) * d[0] + (at[2] - a[2]) * d[2]) * 2.0 };
    let y = a[1] + d[1] * part + if d[1] < 0.0 { 1.0 } else if d[1] > 0.0 { 0.5 } else { 0.0 };
    Some([a[0] + d[0] * part, y, a[2] + d[2] * part])
}

impl Craft {
    /// `Entity.move`; what is hit stops it.
    fn go(&mut self, w: &dyn World, by: [f64; 3]) -> bool {
        let want = by.map(|v| v as f32);
        let got = sweep(self.at, want, self.size(), w);
        let moved: [f64; 3] = std::array::from_fn(|i| if got[i] == want[i] { by[i] } else { got[i] as f64 });
        (0..3).for_each(|i| self.at[i] += moved[i]);
        let hit: [bool; 3] = std::array::from_fn(|i| got[i] != want[i]);
        (0..3).for_each(|i| if hit[i] { self.velocity[i] = 0.0 });
        self.on_ground = hit[1] && want[1] < 0.0;
        self.fall = if self.on_ground { 0.0 } else { self.fall - moved[1].min(0.0) };
        hit[0] || hit[2]
    }

    // The boat.

    /// `getStatus`.
    fn status(&mut self, w: &dyn World) -> Lies {
        let b = self.bounds(0.0);
        let mut under = None;
        for c in cells([b[0], b[4], b[2], b[3], b[4] + 0.001, b[5]]) {
            if let Some((top, still)) = water_top(w, c[0], c[1], c[2]).filter(|t| b[4] + 0.001 < t.0) {
                let _ = top;
                if !still {
                    under = Some(Lies::UnderFlowing);
                    break;
                }
                under = Some(Lies::Under);
            }
        }
        if let Some(u) = under {
            self.water = b[4];
            return u;
        }
        let mut wet = false;
        self.water = f64::NEG_INFINITY;
        for c in cells([b[0], b[1], b[2], b[3], b[1] + 0.001, b[5]]) {
            if let Some((top, _)) = water_top(w, c[0], c[1], c[2]) {
                self.water = self.water.max(top);
                wet |= b[1] < top;
            }
        }
        if wet {
            return Lies::Water;
        }
        // `getGroundFriction`: of all it stands on.
        let (mut sum, mut n) = (0.0, 0);
        for c in cells([b[0], b[1] - 1.001, b[2], b[3], b[1], b[5]]) {
            let Some(i) = w.info(c[0], c[1], c[2]).filter(|i| i.block != "lily_pad") else { continue };
            let touches = i.boxes.iter().any(|o| {
                (c[0] as f64 + o[0] as f64) < b[3] && c[0] as f64 + o[3] as f64 > b[0] && (c[2] as f64 + o[2] as f64) < b[5] && c[2] as f64 + o[5] as f64 > b[2]
                    && (c[1] as f64 + o[4] as f64) > b[1] - 0.001 - 1e-9 && c[1] as f64 + (o[1] as f64) < b[1]
            });
            if touches {
                (sum, n) = (sum + i.feel.friction, n + 1);
            }
        }
        if n > 0 {
            self.friction = sum / n as f32;
            return Lies::Land;
        }
        Lies::Air
    }
    /// `floatBoat`.
    fn float(&mut self, w: &dyn World, was: Lies, driven: bool) {
        let high = self.size()[1] as f64;
        let (mut fall, mut lift) = (-0.04, 0.0);
        let keep: f32;
        if was == Lies::Air && !matches!(self.lies, Lies::Air | Lies::Land) {
            // It lands on the water and stays there.
            let b = self.bounds(0.0);
            let mut level = (b[4] - self.last_y).ceil() + 1.0;
            for y in b[4].floor() as i32..(b[4] - self.last_y).ceil() as i32 {
                let top = cells([b[0], y as f64, b[2], b[3], y as f64 + 1.0, b[5]]).filter_map(|c| water_top(w, c[0], c[1], c[2])).fold(0.0f64, |a, t| a.max(t.0 - y as f64));
                if top < 1.0 {
                    level = y as f64 + top;
                    break;
                }
            }
            let to = level - high + 0.101;
            let d = to - self.at[1];
            if free(w, [b[0], b[1] + d, b[2], b[3], b[4] + d, b[5]]) {
                self.at[1] = to;
                (self.velocity[1], self.last_y) = (0.0, 0.0);
            }
            self.lies = Lies::Water;
            return;
        }
        match self.lies {
            Lies::Water => {
                lift = (self.water - self.at[1]) / high;
                keep = 0.9;
            }
            Lies::UnderFlowing => {
                fall = -7.0e-4;
                keep = 0.9;
            }
            Lies::Under => {
                lift = 0.01;
                keep = 0.45;
            }
            Lies::Air => keep = 0.9,
            Lies::Land => {
                keep = self.friction;
                if driven {
                    self.friction /= 2.0;
                }
            }
        }
        let v = &mut self.velocity;
        *v = [v[0] * keep as f64, v[1] + fall, v[2] * keep as f64];
        self.turn *= keep;
        if lift > 0.0 {
            v[1] = (v[1] + lift * (0.04 / 0.65)) * 0.75;
        }
    }
    /// `controlBoat`. `turn` and `ahead` as the stick has them.
    fn row(&mut self, turn: f32, ahead: f32) {
        let (left, right, up, down) = (turn < -0.35, turn > 0.35, ahead > 0.35, ahead < -0.35);
        self.turn += right as i32 as f32 - left as i32 as f32;
        let mut push = if right != left && !up && !down { 0.005 } else { 0.0 };
        self.yaw += self.turn.to_radians();
        push += if up { 0.04 } else { 0.0 } - if down { 0.005 } else { 0.0 };
        self.velocity[0] -= (self.yaw.sin() * push) as f64;
        self.velocity[2] += (self.yaw.cos() * push) as f64;
        self.rows = [right && !left || up, left && !right || up];
    }

    // The minecart.

    /// `OldMinecartBehavior.moveAlongTrack`.
    fn track(&mut self, w: &dyn World, p: [i32; 3], shape: &str, wish: Option<[f64; 2]>, wet: bool) {
        self.fall = 0.0;
        let was = on_track(w, self.at);
        let id = w.block(p[0], p[1], p[2]).unwrap_or(0);
        let golden = w.blocks().get(id).block == "powered_rail";
        let powered = golden && w.blocks().property(id, "powered") == Some("true");
        let mut halt = golden && !powered;
        let slide = 0.0078125 * if wet { 0.2 } else { 1.0 };
        let mut y = p[1] as f64;
        let v = &mut self.velocity;
        match shape {
            "ascending_east" => v[0] -= slide,
            "ascending_west" => v[0] += slide,
            "ascending_north" => v[2] += slide,
            "ascending_south" => v[2] -= slide,
            _ => y -= 1.0,
        }
        y += 1.0;
        let [a, b] = exits(shape);
        let mut d = [(b[0] - a[0]) as f64, (b[2] - a[2]) as f64];
        let l = d[0].hypot(d[1]);
        if v[0] * d[0] + v[2] * d[1] < 0.0 {
            d = d.map(|v| -v);
        }
        let pow = v[0].hypot(v[2]).min(2.0);
        (v[0], v[2]) = (pow * d[0] / l, pow * d[1] / l);
        // Whoever sits in it can push it off.
        if let Some(wish) = wish.filter(|w| w[0].hypot(w[1]) > 0.0) && v[0] * v[0] + v[2] * v[2] < 0.01 {
            (v[0], v[2]) = (v[0] + wish[0] * 0.001, v[2] + wish[1] * 0.001);
            halt = false;
        }
        if halt {
            if v[0].hypot(v[2]) < 0.03 { *v = [0.0; 3] } else { *v = [v[0] * 0.5, 0.0, v[2] * 0.5] }
        }
        let (x0, z0) = (p[0] as f64 + 0.5 + a[0] as f64 * 0.5, p[2] as f64 + 0.5 + a[2] as f64 * 0.5);
        let (x1, z1) = (p[0] as f64 + 0.5 + b[0] as f64 * 0.5, p[2] as f64 + 0.5 + b[2] as f64 * 0.5);
        let (xd, zd) = (x1 - x0, z1 - z0);
        let part = if xd == 0.0 { self.at[2] - p[2] as f64 } else if zd == 0.0 { self.at[0] - p[0] as f64 } else { ((self.at[0] - x0) * xd + (self.at[2] - z0) * zd) * 2.0 };
        self.at = [x0 + xd * part, y, z0 + zd * part];
        let scale = if self.riders.is_empty() { 1.0 } else { 0.75 };
        let most = self.fastest(wet);
        let by = [(self.velocity[0] * scale).clamp(-most, most), 0.0, (self.velocity[2] * scale).clamp(-most, most)];
        self.go(w, by);
        let here = [self.at[0].floor() as i32 - p[0], self.at[2].floor() as i32 - p[2]];
        if a[1] != 0 && here == [a[0], a[2]] {
            self.at[1] += a[1] as f64;
        } else if b[1] != 0 && here == [b[0], b[2]] {
            self.at[1] += b[1] as f64;
        }
        self.slow_down(wet);
        if let (Some(new), Some(old)) = (on_track(w, self.at), was) {
            let speed = (old[1] - new[1]) * 0.05;
            let v = &mut self.velocity;
            let pow = v[0].hypot(v[2]);
            if pow > 0.0 {
                let k = (pow + speed) / pow;
                (v[0], v[2]) = (v[0] * k, v[2] * k);
            }
            self.at[1] = new[1];
        }
        let v = &mut self.velocity;
        if here != [0, 0] {
            let pow = v[0].hypot(v[2]);
            (v[0], v[2]) = (pow * here[0] as f64, pow * here[1] as f64);
        }
        if powered {
            let l = v[0].hypot(v[2]);
            if l > 0.01 {
                (v[0], v[2]) = (v[0] + v[0] / l * 0.06, v[2] + v[2] / l * 0.06);
            } else {
                let solid = |x: i32, z: i32| w.info(p[0] + x, p[1], p[2] + z).is_some_and(|i| i.opaque);
                match shape {
                    "east_west" if solid(-1, 0) => v[0] = 0.02,
                    "east_west" if solid(1, 0) => v[0] = -0.02,
                    "north_south" if solid(0, -1) => v[2] = 0.02,
                    "north_south" if solid(0, 1) => v[2] = -0.02,
                    _ => {}
                }
            }
        }
    }
    fn fastest(&self, wet: bool) -> f64 {
        let most = if wet { 0.2 } else { 0.4 };
        if self.name == "furnace_minecart" { most * if wet { 0.75 } else { 0.5 } } else { most }
    }
    /// `applyNaturalSlowdown`, a furnace's own push with it.
    fn slow_down(&mut self, wet: bool) {
        let v = &mut self.velocity;
        if self.name == "furnace_minecart" {
            let p = &mut self.push;
            if p[0] * p[0] + p[1] * p[1] > 1.0e-7 {
                let l = v[0] * v[0] + v[2] * v[2];
                if l > 0.001 {
                    let (own, dot) = (p[0].hypot(p[1]), p[0] * v[0] + p[1] * v[2]);
                    let k = own / l.sqrt() * if dot < 0.0 { -1.0 } else { 1.0 };
                    *p = [v[0] * k, v[2] * k];
                }
                (v[0], v[2]) = (v[0] * 0.8 + p[0], v[2] * 0.8 + p[1]);
                if wet {
                    (v[0], v[2]) = (v[0] * 0.1, v[2] * 0.1);
                }
            } else {
                (v[0], v[2]) = (v[0] * 0.98, v[2] * 0.98);
            }
        }
        let keep = if self.riders.is_empty() { 0.96 } else { 0.997 } * if wet { 0.95 } else { 1.0 };
        *v = [v[0] * keep, 0.0, v[2] * keep];
    }
}

impl Sim {
    /// The craft or the mob one sits on, a tick on. `turn` and `ahead` as the stick has them.
    pub(super) fn sail(&mut self, land: &mut dyn Land, input: &Input) {
        self.turned = 0.0;
        let mut crafts = std::mem::take(&mut self.crafts);
        let mut booms: Vec<([f64; 3], f32)> = Vec::new();
        let me = self.player.pos;
        let mut i = 0;
        while i < crafts.len() {
            let c = &mut crafts[i];
            // Far from the player nothing moves, as in columns that do not tick.
            if (c.at[0] - me[0]).abs().max((c.at[2] - me[2]).abs()) > 112.0 || land.block(c.at[0].floor() as i32, 64, c.at[2].floor() as i32).is_none() {
                (c.last, c.last_yaw, c.last_pitch) = (c.at, c.yaw, c.pitch);
                i += 1;
                continue;
            }
            c.age += 1;
            (c.last, c.last_yaw, c.last_pitch) = (c.at, c.yaw, c.pitch);
            c.hurt = (c.hurt - 1).max(0);
            c.damage = (c.damage - 1.0).max(0.0);
            if matches!(c.make(), Make::Boat | Make::Cart) {
                let by = bath(land.world(), c.at, c.size(), c.velocity).by;
                (0..3).for_each(|k| c.velocity[k] += by[k]);
            }
            let mine = c.riders.contains(&PLAYER);
            let gone = match c.make() {
                Make::Boat => {
                    self.boat(land, c, input, mine);
                    false
                }
                Make::Cart => self.cart(land, c, input, mine, &mut booms),
                Make::Crystal => false,
                Make::Cushion => {
                    // `BlockAttachedEntity.tick`: it looks now and then whether it still lies on something.
                    let gone = c.age % 100 == 0 && !lies(land.world(), c.at);
                    if gone {
                        self.burst_cushion(land, c, true);
                    }
                    gone
                }
            };
            if c.at[1] < land.heights().0 as f64 - 64.0 || gone {
                let c = crafts.remove(i);
                self.unseat(land, &c);
                continue;
            }
            i += 1;
        }
        self.bump(land, &mut crafts);
        // Their riders go with them.
        for c in &crafts {
            for (n, &r) in c.riders.iter().enumerate() {
                if r == PLAYER {
                    let at = c.seat(n, false, 0.6);
                    self.player.sit(at);
                    // `clampRotation`: one can look no further round than the shoulders go.
                    if c.make() == Make::Boat {
                        let was = self.player.yaw;
                        self.player.yaw += wrap(c.yaw - c.last_yaw);
                        let off = wrap(self.player.yaw - c.yaw);
                        self.player.yaw = c.yaw + off.clamp(-1.8326, 1.8326);
                        self.turned = wrap(self.player.yaw - was);
                    }
                } else if let Some(m) = self.mobs.iter_mut().find(|m| m.id == r) {
                    let animal = m.kind().class == mobs::Class::Creature;
                    m.at = c.seat(n, animal, m.foot());
                    m.velocity = [0.0; 3];
                    m.fall = 0.0;
                    if c.make() == Make::Boat {
                        m.yaw = (c.yaw + if animal && c.riders.len() == c.room() { if m.id.is_multiple_of(2) { PI / 2.0 } else { -PI / 2.0 } } else { 0.0 }).to_degrees();
                        m.body_yaw = m.yaw;
                    }
                }
            }
        }
        for c in &mut crafts {
            let mobs = &self.mobs;
            c.riders.retain(|r| *r == PLAYER || mobs.iter().any(|m| m.id == *r && m.alive()));
        }
        crafts.append(&mut self.crafts);
        self.crafts = crafts;
        for (at, power) in booms {
            self.explode(land, at, power);
        }
    }

    /// `AbstractBoat.tick`.
    fn boat(&mut self, land: &mut dyn Land, c: &mut Craft, input: &Input, mine: bool) {
        let w = land.world();
        let was = c.lies;
        c.lies = c.status(w);
        c.sunk = if matches!(c.lies, Lies::Under | Lies::UnderFlowing) { c.sunk + 1 } else { 0 };
        if c.sunk >= 60 {
            for r in std::mem::take(&mut c.riders) {
                self.set_down(land.world(), r, c.at, c.yaw, c.size()[0]);
            }
        }
        let w = land.world();
        let drives = mine && c.riders.first() == Some(&PLAYER);
        c.rows = [false; 2];
        c.float(w, was, drives);
        if drives {
            c.row(input.walk[0], input.walk[1]);
        }
        let v = c.velocity;
        c.last_y = v[1];
        c.go(w, v);
        // `BubbleColumnBlock` under it: up it is thrown, or down.
        let [x, y, z] = c.at.map(|v| v.floor() as i32);
        if let Some(id) = w.block(x, y, z).filter(|&b| w.blocks().get(b).block == "bubble_column") {
            c.velocity[1] = if w.blocks().property(id, "drag") == Some("true") { -0.7 } else { 0.6 };
        }
        for i in 0..2 {
            if c.rows[i] {
                let o = c.oars[i];
                if o % TAU <= PI / 4.0 && (o + PI / 8.0) % TAU >= PI / 4.0 && c.lies != Lies::Air {
                    let pitch = 0.8 + 0.4 * self.random.float();
                    self.say(if c.lies == Lies::Land { "entity.boat.paddle_land" } else { "entity.boat.paddle_water" }, c.at, 1.0, pitch);
                }
                c.oars[i] = o + PI / 8.0;
            } else {
                c.oars[i] = 0.0;
            }
        }
        if let Some(t) = c.leash {
            self.tug_craft(c, t);
        }
    }

    /// `AbstractMinecart.tick`, and what each kind does besides. Whether it is no more.
    fn cart(&mut self, land: &mut dyn Land, c: &mut Craft, input: &Input, mine: bool, booms: &mut Vec<([f64; 3], f32)>) -> bool {
        let w = land.world();
        let p = c.at.map(|v| v.floor() as i32);
        let wet = w.info(p[0], p[1], p[2]).is_some_and(|i| i.fluid && !i.lava);
        c.velocity[1] -= if wet { 0.005 } else { 0.04 };
        let fell = c.fall;
        let mut wall = false;
        if let Some((p, shape)) = rail(w, c.at) {
            let wish = mine.then(|| {
                let (sin, cos) = (self.player.yaw.sin() as f64, self.player.yaw.cos() as f64);
                let [right, ahead] = input.walk.map(f64::from);
                [-sin * ahead - cos * right, cos * ahead - sin * right]
            });
            c.track(w, p, shape, wish, wet);
            let id = w.block(p[0], p[1], p[2]).unwrap_or(0);
            if w.blocks().get(id).block == "activator_rail" {
                let on = w.blocks().property(id, "powered") == Some("true");
                match c.name {
                    "tnt_minecart" if on && c.fuse < 0 => {
                        c.fuse = 80;
                        self.say("entity.tnt.primed", c.at, 1.0, 1.0);
                    }
                    "hopper_minecart" => c.shut = on,
                    "minecart" if on => {
                        // Whoever rides is thrown out.
                        for r in std::mem::take(&mut c.riders) {
                            self.set_down(land.world(), r, c.at, c.yaw, 1.0);
                        }
                        if c.hurt == 0 {
                            (c.side, c.hurt, c.damage) = (-c.side, 10, 50.0);
                        }
                    }
                    _ => {}
                }
            }
        } else {
            // `comeOffTrack`.
            let most = c.fastest(wet);
            let v = &mut c.velocity;
            (v[0], v[2]) = (v[0].clamp(-most, most), v[2].clamp(-most, most));
            if c.on_ground {
                *v = v.map(|v| v * 0.5);
            }
            let v = c.velocity;
            let speed = v[0] * v[0] + v[2] * v[2];
            wall = c.go(w, v) && speed >= 0.01;
            if !c.on_ground {
                c.velocity = c.velocity.map(|v| v * 0.95);
            }
        }
        // Which way it looks.
        let d = [c.last[0] - c.at[0], c.last[2] - c.at[2]];
        if d[0] * d[0] + d[1] * d[1] > 0.001 {
            c.yaw = d[1].atan2(d[0]) as f32 + if c.flipped { PI } else { 0.0 };
        }
        let turn = wrap(c.yaw - c.last_yaw);
        if turn.abs() >= 170.0f32.to_radians() {
            c.yaw += PI;
            c.flipped = !c.flipped;
        }
        c.yaw = c.last_yaw + wrap(c.yaw - c.last_yaw);
        // How it leans on a slope, from the track before and behind it (`AbstractMinecartRenderer`).
        c.pitch = 0.0;
        let w = land.world();
        if let Some(here) = on_track(w, c.at) {
            let (sin, cos) = (c.yaw.sin() as f64, c.yaw.cos() as f64);
            let near = |k: f64| on_track(w, [here[0] + cos * k, here[1] + 0.01, here[2] + sin * k]);
            if let (Some(a), Some(b)) = (near(0.3), near(-0.3)) {
                c.pitch = (a[1] - b[1]).atan2((a[0] - b[0]).hypot(a[2] - b[2])) as f32;
            }
        }
        match c.name {
            "furnace_minecart" => {
                c.fuel = (c.fuel - 1).max(0);
                if c.fuel == 0 {
                    c.push = [0.0; 2];
                } else if self.random.int(4) == 0 {
                    self.puff(Bit::LargeSmoke, [c.at[0], c.at[1] + 0.8, c.at[2]], [0.0; 3]);
                }
            }
            "hopper_minecart" if !c.shut => self.suck(land, c),
            "tnt_minecart" => {
                if c.fuse > 0 {
                    c.fuse -= 1;
                    self.puff(Bit::Smoke, [c.at[0], c.at[1] + 0.5, c.at[2]], [0.0; 3]);
                }
                let fallen = fell >= 3.0 && c.on_ground;
                if c.fuse == 0 || wall || fallen {
                    let hard = if fallen { fell / 10.0 } else { c.velocity[0].hypot(c.velocity[2]).min(5.0) };
                    booms.push((c.at, (4.0 + self.random.double() * 1.5 * hard) as f32));
                    return true;
                }
            }
            _ => {}
        }
        false
    }
    /// `MinecartHopper.suckInItems`: from what is over it, and what lies about.
    fn suck(&mut self, land: &mut dyn Land, c: &Craft) {
        let key = c.key();
        self.stores.entry(key).or_insert_with(|| Store::new(false, 5));
        let over = [c.at[0].floor() as i32, (c.at[1] + 1.5).floor() as i32, c.at[2].floor() as i32];
        if self.ticks.is_multiple_of(4) && self.draw_from(land, over, key) {
            return;
        }
        let b = c.bounds(0.25);
        let near = |d: &Drop| (0..3).all(|i| (b[i]..b[i + 3]).contains(&d.at[i]));
        if let Some(i) = self.drops.iter().position(near)
            && let Some(s) = self.stores.get_mut(&key)
        {
            let mut left = self.drops[i].stack;
            s.items.iter_mut().for_each(|p| p.put(&mut left));
            if left.empty() { _ = self.drops.remove(i) } else { self.drops[i].stack = left }
        }
    }

    /// `Entity.push`: crafts, mobs and the player get out of each other's way, and mobs get in.
    fn bump(&mut self, land: &dyn Land, crafts: &mut [Craft]) {
        let _ = land;
        let meet = |a: &[f64; 6], b: &[f64; 6]| (0..3).all(|i| a[i] < b[i + 3] && a[i + 3] > b[i]);
        for i in 0..crafts.len() {
            for j in i + 1..crafts.len() {
                let (a, b) = crafts.split_at_mut(j);
                let (a, b) = (&mut a[i], &mut b[0]);
                let still = |c: &Craft| matches!(c.make(), Make::Cushion | Make::Crystal);
                if still(a) || still(b) || a.riders.contains(&b.id) || !meet(&a.bounds(0.2), &b.bounds(0.0)) {
                    continue;
                }
                let d = [b.at[0] - a.at[0], b.at[2] - a.at[2]];
                let l = d[0].hypot(d[1]);
                if l < 0.01 {
                    continue;
                }
                let k = 0.05 / l * (1.0 / l).min(1.0);
                if a.make() == Make::Cart && b.make() == Make::Cart {
                    // `pushOtherMinecart`: they share their speed.
                    let (va, vb) = (a.velocity, b.velocity);
                    let both = [(va[0] + vb[0]) / 2.0, (va[2] + vb[2]) / 2.0];
                    a.velocity = [va[0] * 0.2 + both[0] - d[0] * k, va[1], va[2] * 0.2 + both[1] - d[1] * k];
                    b.velocity = [vb[0] * 0.2 + both[0] + d[0] * k, vb[1], vb[2] * 0.2 + both[1] + d[1] * k];
                } else {
                    a.velocity = [a.velocity[0] - d[0] * k, a.velocity[1], a.velocity[2] - d[1] * k];
                    b.velocity = [b.velocity[0] + d[0] * k, b.velocity[1], b.velocity[2] + d[1] * k];
                }
            }
        }
        let me = self.player.pos;
        let r = WIDTH as f64 / 2.0;
        let mine = [me[0] - r, me[1], me[2] - r, me[0] + r, me[1] + self.player.height() as f64, me[2] + r];
        for c in crafts.iter_mut().filter(|c| matches!(c.make(), Make::Boat | Make::Cart)) {
            let b = c.bounds(0.2);
            let boat = c.make() == Make::Boat;
            let moving = c.velocity[0].powi(2) + c.velocity[2].powi(2) >= 0.01;
            let push = |c: &mut Craft, at: [f64; 3], v: &mut Vec3| {
                let d = [at[0] - c.at[0], at[2] - c.at[2]];
                let l = d[0].hypot(d[1]);
                if l >= 0.01 {
                    let k = 0.05 / l * (1.0 / l).min(1.0);
                    c.velocity[0] -= d[0] * k;
                    c.velocity[2] -= d[1] * k;
                    let part = if boat { 1.0 } else { 0.25 };
                    v[0] += (d[0] * k * part) as f32;
                    v[2] += (d[1] * k * part) as f32;
                }
            };
            if !self.player.flying && self.craft.is_none() && self.mount.is_none() && meet(&b, &mine) && (!boat || me[1] <= c.at[1]) {
                push(c, me, &mut self.player.velocity);
            }
            let driven = c.riders.first() == Some(&PLAYER);
            for m in self.mobs.iter_mut().filter(|m| m.alive() && m.mount.is_none() && meet(&b, &m.bounds(0.0))) {
                let rides = c.riders.len() < c.room() && m.rider.is_none() && !driven && c.sunk == 0
                    && if boat { m.width() < 1.375 && !matches!(m.kind().class, mobs::Class::Water) && !matches!(m.kind().goes, mobs::Goes::Fish | mobs::Goes::Squid | mobs::Goes::Swim | mobs::Goes::Guard) } else { moving && m.species != Species::IronGolem };
                if rides {
                    m.mount = Some(c.id);
                    c.riders.push(m.id);
                    m.stop();
                } else if !boat || m.at[1] <= c.at[1] {
                    push(c, m.at, &mut m.velocity);
                }
            }
        }
    }

    // Getting in and out, and breaking them.

    /// `Entity.interact` of a craft.
    pub(super) fn use_craft(&mut self, land: &mut dyn Land, id: u32) -> bool {
        let Some(i) = self.crafts.iter().position(|c| c.id == id) else { return false };
        let held = self.acting();
        let whole = held.name();
        let on = self.crafts[i].leash == Some(leads::Tie::Player);
        if (whole == "lead" || on || self.leads_any()) && self.tie_craft(land, id) {
            return true;
        }
        let c = &self.crafts[i];
        let places = c.places();
        if whole == "name_tag" && !held.more.get().name.is_empty() {
            self.crafts[i].label = held.more.get().name.clone();
            self.swap("");
            return true;
        }
        if c.name == "furnace_minecart" {
            if matches!(whole, "coal" | "charcoal") && c.fuel + 3600 <= 32000 {
                let from = self.player.pos;
                let c = &mut self.crafts[i];
                c.fuel += 3600;
                c.push = [c.at[0] - from[0], c.at[2] - from[2]];
                self.swap("");
            }
            return true;
        }
        if places > 0 && (c.make() == Make::Cart || self.sneaking || c.riders.len() >= c.room()) {
            let key = c.key();
            self.unlock(land, key);
            self.stores.entry(key).or_insert_with(|| Store::new(false, places));
            self.window = Some(Window::new(window::Kind::Shelf(key, if places == 5 { window::Shelf::Five } else { window::Shelf::Hold })));
            return true;
        }
        if self.sneaking || c.riders.len() >= c.room() || c.sunk >= 60 {
            return false;
        }
        self.dismount(land);
        self.crafts[i].riders.push(PLAYER);
        self.craft = Some(id);
        if self.crafts[i].make() == Make::Cushion {
            self.say("entity.cushion.sit", self.crafts[i].at, 1.0, 1.0);
        }
        true
    }
    /// `VehicleEntity.hurtServer`.
    pub(super) fn hit_craft(&mut self, land: &mut dyn Land, id: u32, damage: f32) {
        let Some(i) = self.crafts.iter().position(|c| c.id == id) else { return };
        let c = &mut self.crafts[i];
        (c.side, c.hurt) = (-c.side, 10);
        c.damage += damage * 10.0;
        if self.survival && c.damage <= 40.0 && matches!(c.make(), Make::Boat | Make::Cart) {
            return;
        }
        let c = self.crafts.remove(i);
        self.unseat(land, &c);
        match c.make() {
            // `EndCrystal.hurtServer`.
            Make::Crystal => return self.explode(land, c.at, 6.0),
            Make::Cushion => return self.burst_cushion(land, &c, self.survival),
            _ => {}
        }
        if self.survival {
            self.leave_craft(land, &c);
        }
    }
    /// `Cushion.dropItem`.
    fn burst_cushion(&mut self, land: &dyn Land, c: &Craft, leaves: bool) {
        self.say("entity.cushion.break", c.at, 1.0, 1.0);
        self.scraps(land.blocks(), &format!("{}_wool", c.name.trim_end_matches("_cushion")), [c.at[0], c.at[1] + 0.17, c.at[2]], 0.25, 10);
        if leaves {
            self.leave_craft(land, c);
        }
    }
    /// `CushionItem.useOn`: on the top of a block, where none lies yet.
    pub(super) fn lay_cushion(&mut self, land: &mut dyn Land, h: Hit, name: &'static str) -> bool {
        let p = if land.info(h.at[0], h.at[1], h.at[2]).is_some_and(|i| i.gives_way) { h.at } else { [h.at[0], h.at[1] + 1, h.at[2]] };
        let at = [p[0] as f64 + 0.5, h.point[1], p[2] as f64 + 0.5];
        let free = |c: &Craft| c.make() != Make::Cushion || (0..3).any(|i| (c.at[i] - at[i]).abs() >= [1.0, 0.25, 1.0][i]);
        if h.face != 1 || !lies(land.world(), at) || !self.crafts.iter().all(free) {
            return false;
        }
        let (id, label) = (self.new_id(), self.acting().more.get().name.clone());
        let yaw = (self.player.yaw / (PI / 2.0)).round() * (PI / 2.0);
        self.crafts.push(Craft { label, ..Craft::new(id, name, at, yaw) });
        self.say("entity.cushion.place", at, 0.75, 0.8);
        self.swap("");
        true
    }
    /// `EndCrystalItem.useOn`.
    pub(super) fn set_crystal(&mut self, land: &mut dyn Land, p: [i32; 3], block: &str) -> bool {
        let at = [p[0] as f64 + 0.5, p[1] as f64 + 1.0, p[2] as f64 + 0.5];
        let room = [at[0] - 0.5, at[1], at[2] - 0.5, at[0] + 0.5, at[1] + 2.0, at[2] + 0.5];
        let meet = |b: [f64; 6]| (0..3).all(|i| b[i] < room[i + 3] && b[i + 3] > room[i]);
        let (me, r) = (self.player.pos, WIDTH as f64 / 2.0);
        let mine = [me[0] - r, me[1], me[2] - r, me[0] + r, me[1] + self.player.height() as f64, me[2] + r];
        if !matches!(block, "obsidian" | "bedrock") || land.block(p[0], p[1] + 1, p[2]) != Some(0) || meet(mine) || self.mobs.iter().any(|m| meet(m.bounds(0.0))) || self.crafts.iter().any(|c| meet(c.bounds(0.0))) {
            return false;
        }
        let id = self.new_id();
        self.crafts.push(Craft::new(id, "end_crystal", at, 0.0));
        self.swap("");
        true
    }
    /// What is left of one: itself as a thing, and what was in it.
    fn leave_craft(&mut self, land: &dyn Land, c: &Craft) {
        let s = self.made(land.blocks(), c.name, 1, crate::extra::Extra { name: c.label.clone(), ..Default::default() });
        self.drop(s, c.at);
        if let Some(s) = self.stores.remove(&c.key()) {
            s.items.into_iter().filter(|s| !s.empty()).for_each(|s| self.drop(s, c.at));
        }
    }
    fn unseat(&mut self, land: &dyn Land, c: &Craft) {
        for &r in &c.riders {
            self.set_down(land.world(), r, c.at, c.yaw, c.size()[0]);
        }
        if let Some(leads::Tie::Player | leads::Tie::Post(_)) = c.leash {
            self.drop_lead(c.at);
        }
    }
    /// Puts a rider down beside what it rode: `getDismountLocationForPassenger`.
    pub(super) fn set_down(&mut self, w: &dyn World, who: u32, at: [f64; 3], yaw: f32, wide: f32) {
        let (size, look) = if who == PLAYER {
            ([WIDTH, 1.8], self.player.yaw)
        } else {
            let Some(m) = self.mobs.iter_mut().find(|m| m.id == who) else { return };
            m.mount = None;
            ([m.width(), m.height()], m.yaw)
        };
        let far = (wide as f64 * std::f64::consts::SQRT_2 + size[0] as f64 + 1e-5) / 2.0;
        let mut spot = [at[0], at[1] + 0.6, at[2]];
        'found: for turn in [look, yaw + PI / 2.0, yaw - PI / 2.0, yaw, yaw + PI] {
            // As far as the escape goes along the longer side.
            let (x, z) = (-turn.sin() as f64, turn.cos() as f64);
            let k = far / x.abs().max(z.abs());
            let p = [at[0] + x * k, at[2] + z * k];
            for up in [1, 0, -1] {
                let c = [p[0].floor() as i32, at[1].floor() as i32 + up, p[1].floor() as i32];
                let floor = w.info(c[0], c[1] - 1, c[2]).and_then(|i| i.boxes.iter().map(|b| b[4]).reduce(f32::max)).map(|h| c[1] as f64 - 1.0 + h as f64);
                let own = w.info(c[0], c[1], c[2]).and_then(|i| i.boxes.iter().map(|b| b[4]).reduce(f32::max)).map(|h| c[1] as f64 + h as f64);
                let Some(y) = own.filter(|y| *y < c[1] as f64 + 0.6).or(floor).filter(|y| (y - at[1]).abs() < 1.6) else { continue };
                let r = size[0] as f64 / 2.0;
                if free(w, [p[0] - r, y + 1e-3, p[1] - r, p[0] + r, y + size[1] as f64, p[1] + r]) {
                    spot = [p[0], y, p[1]];
                    break 'found;
                }
            }
        }
        if who == PLAYER {
            (self.craft, self.mount) = (None, None);
            (self.player.pos, self.player.last) = (spot, spot);
            self.player.velocity = [0.0; 3];
        } else if let Some(m) = self.mobs.iter_mut().find(|m| m.id == who) {
            m.at = spot;
        }
    }
    /// Gets off whatever one sits on.
    pub fn step_down(&mut self) {
        if let Some(id) = self.craft.take()
            && let Some(c) = self.crafts.iter_mut().find(|c| c.id == id)
        {
            c.riders.retain(|r| *r != PLAYER);
        }
        if let Some(id) = self.mount.take()
            && let Some(m) = self.mobs.iter_mut().find(|m| m.id == id)
        {
            m.rider = None;
        }
    }
    pub(super) fn dismount(&mut self, land: &dyn Land) {
        let from = self.crafts.iter().find(|c| Some(c.id) == self.craft).map(|c| (c.at, c.yaw, c.size()[0]));
        if let Some(c) = self.crafts.iter().find(|c| Some(c.id) == self.craft && c.make() == Make::Cushion) {
            self.say("entity.cushion.get_up", c.at, 1.0, 1.0);
        }
        let from = from.or_else(|| self.mobs.iter().find(|m| Some(m.id) == self.mount).map(|m| (m.at, m.yaw, m.width())));
        self.step_down();
        if let Some((at, yaw, wide)) = from {
            self.set_down(land.world(), PLAYER, at, yaw, wide);
        }
    }

    /// `BoatItem.use`: onto the water, or the ground.
    pub(super) fn launch_boat(&mut self, land: &mut dyn Land, name: &'static str) -> bool {
        let dir = math::forward(self.player.yaw, self.player.pitch).map(f64::from);
        let Some(h) = point(land.world(), self.eye(), dir, 5.0, true) else { return false };
        let id = self.new_id();
        let label = self.acting().more.get().name.clone();
        let c = Craft { label, ..Craft::new(id, name, h.point, self.player.yaw) };
        let b = c.bounds(0.0);
        if !free(land.world(), [b[0] + 0.01, b[1] + 0.01, b[2] + 0.01, b[3] - 0.01, b[4], b[5] - 0.01]) {
            return false;
        }
        self.crafts.push(c);
        self.beat();
        self.swap("");
        true
    }
    /// `MinecartItem.useOn`: only on rails.
    pub(super) fn lay_cart(&mut self, land: &mut dyn Land, p: [i32; 3], block: u16, name: &'static str) -> bool {
        if !land.blocks().get(block).block.ends_with("rail") {
            return false;
        }
        let shape = land.blocks().property(block, "shape").unwrap_or("");
        let up = if shape.starts_with("ascending") { 0.5 } else { 0.0 };
        let id = self.new_id();
        let label = self.acting().more.get().name.clone();
        let yaw = if matches!(shape, "east_west" | "ascending_east" | "ascending_west") { 0.0 } else { PI / 2.0 };
        self.crafts.push(Craft { label, ..Craft::new(id, name, [p[0] as f64 + 0.5, p[1] as f64 + 0.0625 + up, p[2] as f64 + 0.5], yaw) });
        self.swap("");
        true
    }
    pub(super) fn new_id(&mut self) -> u32 {
        self.next_id += 1;
        self.next_id
    }
    /// All that breaks crafts besides blows: explosions, fire and falling into lava are the simulation's.
    pub(super) fn blast_crafts(&mut self, land: &mut dyn Land, blow: &mut dyn FnMut([f64; 3], [f32; 2]) -> Option<(f32, Vec3)>) {
        let mut broken = Vec::new();
        for c in &mut self.crafts {
            if let Some((harm, by)) = blow(c.at, c.size()) {
                (0..3).for_each(|i| c.velocity[i] += by[i] as f64);
                (c.side, c.hurt) = (-c.side, 10);
                c.damage += harm * 10.0;
                if c.name == "tnt_minecart" && c.fuse < 0 {
                    c.fuse = 1 + self.random.int(20) + self.random.int(20);
                } else if c.damage > 40.0 || matches!(c.make(), Make::Cushion | Make::Crystal) {
                    broken.push(c.id);
                }
            }
        }
        for id in broken {
            let Some(i) = self.crafts.iter().position(|c| c.id == id) else { continue };
            let c = self.crafts.remove(i);
            self.unseat(land, &c);
            match c.make() {
                // One blast does not set off the next.
                Make::Crystal => {}
                Make::Cushion => self.burst_cushion(land, &c, true),
                _ => self.leave_craft(land, &c),
            }
        }
    }
    /// The nearest craft the player points at, within `reach`.
    pub(super) fn craft_ahead(&self, eye: [f64; 3], dir: [f64; 3], reach: f64) -> Option<(f64, u32)> {
        let near = self.crafts.iter().filter(|c| Some(c.id) != self.craft).filter_map(|c| enter(eye, dir, c.bounds(0.0)).map(|e| (e.0, c.id)));
        near.filter(|n| n.0 <= reach).min_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// As a line for the saved game, and back.
    pub(super) fn craft_line(&self, blocks: &Blocks, c: &Craft) -> String {
        let label = if c.label.is_empty() { "-".into() } else { crate::extra::text(blocks, crate::extra::More::of(crate::extra::Extra { name: c.label.clone(), ..Default::default() })) };
        let riders: Vec<String> = c.riders.iter().map(|r| if *r == PLAYER { "me".into() } else { r.to_string() }).collect();
        format!("craft {} {} {} {} {} {} {} {} {} {} {} {label} {}\n", c.id, c.name, c.at[0], c.at[1], c.at[2], c.yaw, c.velocity[0], c.velocity[2], c.fuel, c.fuse, leads::word(c.leash), if riders.is_empty() { "-".into() } else { riders.join(",") })
    }
    pub(super) fn take_craft(&mut self, blocks: &Blocks, w: &[&str]) -> Option<()> {
        let n = |i: usize| w.get(i).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
        let name = Thing::named(w.get(1)?)?.name();
        let mut c = Craft::new(n(0)? as u32, name, [n(2)?, n(3)?, n(4)?], n(5)? as f32);
        c.velocity = [n(6)?, 0.0, n(7)?];
        (c.fuel, c.fuse) = (n(8)? as i32, n(9)? as i32);
        c.leash = leads::tie_of(w.get(10)?);
        c.label = crate::extra::parse(blocks, w.get(11)?).get().name.clone();
        c.riders = w.get(12)?.split(',').filter_map(|r| if r == "me" { Some(PLAYER) } else { r.parse().ok() }).collect();
        if c.riders.contains(&PLAYER) {
            self.craft = Some(c.id);
        }
        self.next_id = self.next_id.max(c.id);
        self.crafts.push(c);
        Some(())
    }
}
/// An angle between -π and π.
pub fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}
