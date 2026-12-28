//! Maps (`MapItem`, `MapItemSavedData`) and what compasses and clocks show (`CompassItem`, the item models' angles).
use super::*;
use crate::extra::Extra;
use crate::pack::pack;
use std::f32::consts::TAU;

pub const SIDE: usize = 128;
/// How many of a map's columns are drawn anew in a tick; the game does sixteenths of all.
const COLUMNS: i32 = 6;

/// A sign on a map: what, where from its middle in half places, and which way, in sixteenths.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub kind: String,
    pub at: [i8; 2],
    pub turn: u8,
    pub name: String,
}
#[derive(Clone, Debug)]
pub struct Map {
    pub center: [i32; 2],
    pub scale: u8,
    pub locked: bool,
    /// Four shades of each colour: 4 × its place in the pack's list, and the shade.
    pub colors: Vec<u8>,
    pub marks: Vec<Mark>,
    /// The structure it leads to.
    pub target: Option<[i32; 2]>,
    pub(super) step: i32,
    /// Grows with every change, so that whoever draws it knows.
    pub changes: u32,
}
impl Map {
    pub fn new(center: [i32; 2], scale: u8) -> Self {
        Self { center, scale, locked: false, colors: vec![0; SIDE * SIDE], marks: Vec::new(), target: None, step: 0, changes: 1 }
    }
    /// The color of a place, RGBA (`MapColor.getColorFromPackedId`).
    pub fn color(packed: u8) -> [u8; 4] {
        let Some(&c) = pack().and_then(|p| p.colors.get(packed as usize / 4)).filter(|_| packed >= 4) else { return [0; 4] };
        let by = [180, 220, 255, 135][packed as usize % 4];
        [c >> 16, c >> 8, c].map(|v| ((v & 255) * by / 255) as u8).iter().copied().chain([255]).collect::<Vec<_>>().try_into().unwrap()
    }
    /// Where in the world's plane something is on it, in half places; `None` far outside.
    pub(super) fn spot(&self, x: f64, z: f64) -> [f32; 2] {
        let k = (1 << self.scale) as f64;
        [((x - self.center[0] as f64) / k) as f32, ((z - self.center[1] as f64) / k) as f32]
    }
    /// `MapItemSavedData.addDecoration` for the player.
    fn player(&self, at: [f64; 3], yaw: f32) -> Option<Mark> {
        let [x, z] = self.spot(at[0], at[2]);
        let clamp = |v: f32| if v <= -63.0 { -128 } else if v >= 63.0 { 127 } else { (v as f64 * 2.0 + 0.5) as i8 };
        let inside = x.abs() <= 63.0 && z.abs() <= 63.0;
        let kind = if inside { "player" } else if x.abs() < 320.0 && z.abs() < 320.0 { "player_off_map" } else { "player_off_limits" };
        let deg = yaw.to_degrees().rem_euclid(360.0);
        let turn = if inside { ((deg + 8.0) * 16.0 / 360.0) as u8 & 15 } else { 0 };
        Some(Mark { kind: kind.into(), at: [clamp(x), clamp(z)], turn, name: String::new() })
    }
}

impl Sim {
    /// `EmptyMapItem.use`.
    pub(super) fn draw_map(&mut self, land: &dyn Land) -> bool {
        let me = self.player.pos;
        // `MapItemSavedData.createFresh`: maps lie side by side.
        let id = self.new_map([me[0], me[2]], 0);
        let at = self.eye();
        self.say("ui.cartography_table.take_result", at, 1.0, 1.0);
        let new = self.made(land.blocks(), "filled_map", 1, Extra { map: id + 1, ..Default::default() });
        self.trade_one(new);
        true
    }
    pub(super) fn new_map(&mut self, at: [f64; 2], scale: u8) -> u32 {
        let center = quests::middle_of(at, scale);
        let id = self.maps.keys().last().map_or(0, |k| k + 1);
        self.maps.insert(id, Map::new(center, scale));
        id
    }
    /// The number of the map in a stack.
    pub fn map_of(&self, s: &Stack) -> Option<u32> {
        s.more.get().map.checked_sub(1)
    }
    /// The marks of a map with that of the player, and of the frames it hangs in.
    pub fn marks(&self, id: u32) -> Vec<Mark> {
        let Some(m) = self.maps.get(&id) else { return Vec::new() };
        let mut out = m.marks.clone();
        for f in &self.fixtures {
            if let frames::What::Frame(_, s, _) = &f.what
                && self.map_of(s) == Some(id)
            {
                let [x, z] = m.spot(f.at[0], f.at[2]);
                if x.abs() <= 63.0 && z.abs() <= 63.0 {
                    let turn = [0, 0, 8, 0, 4, 12][f.face];
                    out.push(Mark { kind: "frame".into(), at: [(x * 2.0) as i8, (z * 2.0) as i8], turn, name: String::new() });
                }
            }
        }
        // `tracksUnlimited` for maps to a structure: one sees which way one stands from it.
        out.extend(m.player(self.player.pos, self.player.yaw).filter(|k| m.target.is_some() || k.kind != "player_off_limits"));
        out
    }
    /// `MapItem.update` for those that are held.
    pub(super) fn survey(&mut self, land: &dyn Land) {
        let held = [self.inventory.slots[self.inventory.held], self.inventory.off].map(|s| self.map_of(&s));
        for id in held.into_iter().flatten() {
            let Some(mut m) = self.maps.remove(&id) else { continue };
            if !m.locked {
                self.paint(land.world(), &mut m);
            }
            self.maps.insert(id, m);
        }
    }
    fn paint(&self, w: &dyn World, m: &mut Map) {
        let Some(p) = pack().filter(|p| !p.tints.is_empty()) else { return };
        let tint = |b: u16| p.tints.get(b as usize).copied().unwrap_or(0);
        let scale = 1 << m.scale;
        let at = [self.player.pos[0], self.player.pos[2]];
        let here: [i32; 2] = std::array::from_fn(|i| (at[i] - m.center[i] as f64).floor() as i32 / scale + 64);
        let radius = 128 / scale;
        let water = tint(w.blocks().water[8]);
        let mut changed = false;
        for _ in 0..COLUMNS {
            // Every sixteenth column, and then their neighbours.
            m.step = (m.step + 16) % (radius * 2 + 16);
            if m.step < 16 {
                m.step = (m.step + 1) % 16;
            }
            let x = here[0] - radius + 1 + m.step;
            if !(0..128).contains(&x) || x >= here[0] + radius {
                continue;
            }
            let mut before = 0.0;
            for y in here[1] - radius - 1..here[1] + radius {
                if !(-1..128).contains(&y) {
                    continue;
                }
                let far = (x - here[0]).pow(2) + (y - here[1]).pow(2);
                let edge = far > (radius - 2).pow(2);
                let from = [(m.center[0] / scale + x - 64) * scale, (m.center[1] / scale + y - 64) * scale];
                // Of a larger place a few columns stand for all.
                let few = scale.min(2);
                let (mut high, mut deep, mut seen, mut n) = (0.0, 0, [(0u8, 0); 4], 0);
                for i in 0..few * few {
                    let (dx, dz) = (i % few * (scale / few), i / few * (scale / few));
                    let Some((top, id, depth)) = w.skyline(from[0] + dx, from[1] + dz, &|b| tint(b) == 0) else { continue };
                    let c = tint(id);
                    high += top as f64;
                    deep += depth;
                    n += 1;
                    if let Some(s) = seen.iter_mut().find(|s| s.1 == 0 || s.0 == c) {
                        *s = (c, s.1 + 1);
                    }
                }
                if n == 0 {
                    continue;
                }
                high /= n as f64;
                deep /= n;
                let c = seen.iter().max_by_key(|s| s.1).map_or(0, |s| s.0);
                let odd = (x + y & 1) as f64;
                let shade = if c == water {
                    let d = deep as f64 * 0.1 + odd * 0.2;
                    if d < 0.5 { 2 } else if d > 0.9 { 0 } else { 1 }
                } else {
                    let d = (high - before) * 4.0 / (scale + 4) as f64 + (odd - 0.5) * 0.4;
                    if d > 0.6 { 2 } else if d < -0.6 { 0 } else { 1 }
                };
                before = high;
                if y >= 0 && far < radius.pow(2) && (!edge || x + y & 1 != 0) {
                    let to = &mut m.colors[y as usize * SIDE + x as usize];
                    let new = c * 4 + shade;
                    changed |= *to != new;
                    *to = new;
                }
            }
        }
        m.changes += changed as u32;
    }
    /// `MapItem.useOn`: a banner is marked on it, or taken off again.
    pub(super) fn mark_banner(&mut self, held: &Stack, p: [i32; 3], block: &str, name: &str) -> bool {
        let Some(m) = self.map_of(held).and_then(|id| self.maps.get_mut(&id)) else { return false };
        let kind = block.replace("_wall_banner", "_banner");
        let [x, z] = m.spot(p[0] as f64 + 0.5, p[2] as f64 + 0.5);
        if x.abs() > 63.0 || z.abs() > 63.0 {
            return false;
        }
        let new = Mark { kind, at: [(x * 2.0) as i8, (z * 2.0) as i8], turn: 8, name: name.into() };
        match m.marks.iter().position(|k| k.at == new.at && k.kind == new.kind) {
            Some(i) => _ = m.marks.remove(i),
            None if m.marks.len() < 256 => m.marks.push(new),
            None => return false,
        }
        m.changes += 1;
        true
    }

    // Compasses and clocks.

    /// Which of its 32 pictures a compass shows, or of its 64 a clock: one that the player has, or one that lies or
    /// hangs elsewhere, facing `from.1` radians.
    pub fn dial(&self, s: &Stack, from: Option<([f64; 3], f32)>) -> Option<usize> {
        let (at, yaw) = from.unwrap_or((self.player.pos, self.player.yaw));
        let name = s.name();
        let to = match name {
            "clock" => {
                // `Time.DAYTIME`: the sun's own angle.
                return Some((clock::angle(self.time as f32) * 64.0 + 0.5) as usize % 64);
            }
            "recovery_compass" => self.grave,
            "compass" => match s.more.get().target {
                Some(t) => Some(t.map(|v| v as f64 + 0.5)),
                None => Some(self.home),
            },
            _ => return None,
        };
        let turn = match to.filter(|t| (t[0] - at[0]).hypot(t[2] - at[2]) > 0.05) {
            Some(t) => {
                let to = (t[2] - at[2]).atan2(t[0] - at[0]) as f32 / TAU;
                0.5 - ((yaw / TAU).rem_euclid(1.0) - 0.25 - to)
            }
            // Nothing to point at: it turns about.
            _ => (self.ticks as f32 * 0.013).sin() * 0.7 + (self.ticks as f32 * 0.0047).cos(),
        };
        Some((turn.rem_euclid(1.0) * 32.0 + 0.5) as usize % 32)
    }

    pub(super) fn map_lines(&self) -> String {
        let mut o = String::new();
        for (id, m) in &self.maps {
            o += &format!("map {id} {} {} {} {} ", m.center[0], m.center[1], m.scale, m.locked as u8);
            // Runs of the same: how many, and which.
            let mut i = 0;
            while i < m.colors.len() {
                let n = m.colors[i..].iter().take(255).take_while(|c| **c == m.colors[i]).count();
                o += &format!("{:02x}{:02x}", n, m.colors[i]);
                i += n;
            }
            if let Some(t) = m.target {
                o += &format!(" to:{}:{}", t[0], t[1]);
            }
            for k in &m.marks {
                let name: String = k.name.chars().map(|c| if c.is_whitespace() || c == ':' { '_' } else { c }).collect();
                o += &format!(" {}:{}:{}:{}:{name}", k.kind, k.at[0], k.at[1], k.turn);
            }
            o.push('\n');
        }
        o
    }
    pub(super) fn take_map(&mut self, w: &[&str]) -> Option<()> {
        let n = |i: usize| w.get(i).and_then(|v| v.parse::<i32>().ok());
        let mut m = Map::new([n(1)?, n(2)?], (n(3)? as u8).min(4));
        m.locked = n(4)? != 0;
        let runs = w.get(5)?.as_bytes();
        let hex = |b: &[u8]| std::str::from_utf8(b).ok().and_then(|s| u8::from_str_radix(s, 16).ok());
        m.colors.clear();
        for r in runs.chunks_exact(4) {
            let (many, c) = (hex(&r[..2])?, hex(&r[2..])?);
            m.colors.extend(std::iter::repeat_n(c, many as usize));
        }
        m.colors.resize(SIDE * SIDE, 0);
        for k in &w[6..] {
            let p: Vec<&str> = k.split(':').collect();
            if let ["to", x, z] = p[..] {
                m.target = Some([x.parse().ok()?, z.parse().ok()?]);
            }
            if let [kind, x, z, turn, name] = p[..] {
                m.marks.push(Mark { kind: kind.into(), at: [x.parse().ok()?, z.parse().ok()?], turn: turn.parse().ok()?, name: name.replace('_', " ") });
            }
        }
        self.maps.insert(n(0)? as u32, m);
        Some(())
    }
}
