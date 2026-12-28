//! What hangs on walls or stands about without living: paintings, item frames, armour stands
//! (`Painting`, `ItemFrame`, `HangingEntity`, `ArmorStand`).
use super::*;
use crate::extra::Extra;
use crate::wares;

#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// Which picture, by its place in the game's list.
    Painting(u8),
    /// Whether it glows, what is in it, and how often that is turned by an eighth.
    Frame(bool, Stack, u8),
    /// Head, chest, legs, feet, hand and other hand.
    Stand([Stack; 6]),
}
#[derive(Clone, Debug)]
pub struct Fixture {
    pub id: u32,
    pub what: What,
    /// The block it is in, and the side of the wall behind it that it hangs on.
    pub cell: [i32; 3],
    pub face: usize,
    /// The middle, for a stand the feet.
    pub at: [f64; 3],
    pub yaw: f32,
    pub label: String,
    /// Ticks since it was last struck, for the shake of a stand.
    pub struck: u32,
    fall: f32,
}
/// To the left of whoever looks at a wall with this side: `Direction.getCounterClockWise`.
pub fn left_of(face: usize) -> [i32; 3] {
    match face {
        2 => [-1, 0, 0],
        3 => [1, 0, 0],
        4 => [0, 0, 1],
        5 => [0, 0, -1],
        _ => [1, 0, 0],
    }
}
impl Fixture {
    /// Width, height and depth, blocks.
    pub fn size(&self) -> [f64; 3] {
        match &self.what {
            What::Painting(p) => wares::lists().paintings.get(*p as usize).map_or([1.0, 1.0, 0.0625], |p| [p.wide as f64, p.high as f64, 0.0625]),
            What::Frame(..) => [0.75, 0.75, 0.0625],
            What::Stand(_) => [0.5, 1.975, 0.5],
        }
    }
    pub fn bounds(&self) -> [f64; 6] {
        let (at, [w, h, d]) = (self.at, self.size());
        if let What::Stand(_) = self.what {
            return [at[0] - w / 2.0, at[1], at[2] - w / 2.0, at[0] + w / 2.0, at[1] + h, at[2] + w / 2.0];
        }
        let r = match self.face {
            0 | 1 => [w, d, h],
            2 | 3 => [w, h, d],
            _ => [d, h, w],
        };
        std::array::from_fn(|i| if i < 3 { at[i] - r[i] / 2.0 } else { at[i - 3] + r[i - 3] / 2.0 })
    }
    fn is_painting(&self) -> bool {
        matches!(self.what, What::Painting(_))
    }
}
/// The middle of something so large that hangs in a cell.
fn center(cell: [i32; 3], face: usize, wide: i32, high: i32) -> [f64; 3] {
    let (d, l) = (DIRS[face], left_of(face));
    let off = |n: i32| if n % 2 == 0 { 0.5 } else { 0.0 };
    std::array::from_fn(|i| cell[i] as f64 + 0.5 - d[i] as f64 * 0.46875 + l[i] as f64 * off(wide) + if i == 1 { off(high) } else { 0.0 })
}
/// The cells a painting covers.
fn covers(cell: [i32; 3], face: usize, wide: i32, high: i32) -> impl Iterator<Item = [i32; 3]> {
    let l = left_of(face);
    (0..wide).flat_map(move |x| (0..high).map(move |y| {
        let (a, b) = (x - (wide - 1) / 2, y - (high - 1) / 2);
        [cell[0] + l[0] * a, cell[1] + b, cell[2] + l[2] * a]
    }))
}
fn meet(a: &[f64; 6], b: &[f64; 6]) -> bool {
    (0..3).all(|i| a[i] < b[i + 3] - 1e-4 && a[i + 3] > b[i] + 1e-4)
}

impl Sim {
    /// `HangingEntity.survives`.
    fn hangs(&self, w: &dyn World, f: &Fixture) -> bool {
        let solid = |p: [i32; 3]| w.info(p[0], p[1], p[2]).is_none_or(|i| i.solid() || i.block.ends_with("repeater") || i.block.ends_with("comparator"));
        let d = DIRS[f.face];
        let behind = |c: [i32; 3]| [c[0] - d[0], c[1] - d[1], c[2] - d[2]];
        let b = f.bounds();
        if self.fixtures.iter().any(|o| o.id != f.id && !matches!(o.what, What::Stand(_)) && (o.face == f.face || f.is_painting()) && meet(&b, &o.bounds())) {
            return false;
        }
        match f.what {
            What::Painting(_) => {
                let [w0, h0, _] = f.size().map(|v| v as i32);
                covers(f.cell, f.face, w0, h0).all(|c| solid(behind(c)) && w.info(c[0], c[1], c[2]).is_none_or(|i| i.boxes.is_empty()))
            }
            _ => solid(behind(f.cell)),
        }
    }
    /// `HangingEntityItem.useOn` and `Painting.create`: the largest that has room, by chance among those.
    pub(super) fn hang_painting(&mut self, land: &mut dyn Land, h: Hit) -> bool {
        if h.face < 2 {
            return false;
        }
        let cell = place::beside(h.at, h.face);
        let all = &wares::lists().paintings;
        let id = self.new_id();
        let at = |i: usize| Fixture { id, what: What::Painting(i as u8), cell, face: h.face, at: center(cell, h.face, all[i].wide as i32, all[i].high as i32), yaw: 0.0, label: String::new(), struck: 0, fall: 0.0 };
        let mut fit: Vec<usize> = (0..all.len()).filter(|&i| all[i].usual && self.hangs(land.world(), &at(i))).collect();
        let most = fit.iter().map(|&i| all[i].wide as i32 * all[i].high as i32).max().unwrap_or(0);
        fit.retain(|&i| all[i].wide as i32 * all[i].high as i32 == most);
        // One that is meant to be a certain picture is that or none.
        if let Some(i) = (self.acting().more.get().picture as usize).checked_sub(1).filter(|i| *i < all.len()) {
            fit = Some(i).filter(|&i| self.hangs(land.world(), &at(i))).into_iter().collect();
        }
        if fit.is_empty() {
            return false;
        }
        let f = at(fit[self.random.int(fit.len() as i32) as usize]);
        self.say("entity.painting.place", f.at, 1.0, 1.0);
        self.fixtures.push(f);
        self.swap("");
        true
    }
    pub(super) fn hang_frame(&mut self, land: &mut dyn Land, h: Hit, name: &str) -> bool {
        let cell = place::beside(h.at, h.face);
        let id = self.new_id();
        let label = self.acting().more.get().name.clone();
        let f = Fixture { id, what: What::Frame(name == "glow_item_frame", Stack::default(), 0), cell, face: h.face, at: center(cell, h.face, 1, 1), yaw: 0.0, label, struck: 0, fall: 0.0 };
        if !self.hangs(land.world(), &f) {
            return false;
        }
        self.say(if name == "glow_item_frame" { "entity.glow_item_frame.place" } else { "entity.item_frame.place" }, f.at, 1.0, 1.0);
        self.fixtures.push(f);
        self.swap("");
        true
    }
    /// `ArmorStandItem.useOn`.
    pub(super) fn stand(&mut self, land: &mut dyn Land, h: Hit) -> bool {
        if h.face == 0 {
            return false;
        }
        let here = land.info(h.at[0], h.at[1], h.at[2]).is_some_and(|i| i.gives_way);
        let c = if here { h.at } else { place::beside(h.at, h.face) };
        let at = [c[0] as f64 + 0.5, c[1] as f64, c[2] as f64 + 0.5];
        let turn = ((self.player.yaw.to_degrees() - 180.0 + 22.5) / 45.0).floor() * 45.0;
        let id = self.new_id();
        let label = self.acting().more.get().name.clone();
        let f = Fixture { id, what: What::Stand([Stack::default(); 6]), cell: c, face: 1, at, yaw: turn.to_radians(), label, struck: 0, fall: 0.0 };
        let b = f.bounds();
        if !craft::free(land.world(), b) || self.fixtures.iter().any(|o| meet(&b, &o.bounds())) || self.mobs.iter().any(|m| meet(&b, &m.bounds(0.0))) {
            return false;
        }
        self.say("entity.armor_stand.place", at, 0.75, 0.8);
        self.fixtures.push(f);
        self.swap("");
        true
    }
    pub(super) fn fixture_ahead(&self, eye: [f64; 3], dir: [f64; 3], reach: f64) -> Option<(f64, u32)> {
        let near = self.fixtures.iter().filter_map(|c| enter(eye, dir, c.bounds()).map(|e| (e.0, c.id)));
        near.filter(|n| n.0 <= reach).min_by(|a, b| a.0.total_cmp(&b.0))
    }
    /// `ItemFrame.interact`, `ArmorStand.interactAt`.
    pub(super) fn use_fixture(&mut self, land: &dyn Land, id: u32) -> bool {
        let held = self.acting();
        let (eye, dir) = (self.eye(), math::forward(self.player.yaw, self.player.pitch).map(f64::from));
        let Some(i) = self.fixtures.iter().position(|f| f.id == id) else { return false };
        let at = self.fixtures[i].at;
        let high = enter(eye, dir, self.fixtures[i].bounds()).map_or(1.0, |e| eye[1] + dir[1] * e.0 - at[1]);
        match &mut self.fixtures[i].what {
            What::Painting(_) => false,
            What::Frame(glow, item, turn) => {
                let glow = *glow;
                if item.empty() {
                    if held.empty() {
                        return false;
                    }
                    *item = Stack { count: 1, ..held };
                    *turn = 0;
                    self.swap("");
                    self.say(if glow { "entity.glow_item_frame.add_item" } else { "entity.item_frame.add_item" }, at, 1.0, 1.0);
                } else {
                    *turn = (*turn + 1) % 8;
                    self.say(if glow { "entity.glow_item_frame.rotate_item" } else { "entity.item_frame.rotate_item" }, at, 1.0, 1.0);
                }
                let cell = self.fixtures[i].cell;
                self.stir(cell);
                true
            }
            What::Stand(gear) => {
                let _ = land;
                if !held.empty() {
                    let Some((to, ..)) = held.info().and_then(|i| i.armor) else { return false };
                    if held.count > 1 && !gear[to].empty() {
                        return false;
                    }
                    let old = std::mem::replace(&mut gear[to], Stack { count: 1, ..held });
                    let hand = self.inventory.hand_mut();
                    hand.take(1);
                    if hand.empty() {
                        *hand = old;
                    }
                    let dress = held.info().map_or("item.armor.equip_generic", |i| i.dress.as_str());
                    self.say(dress, at, 1.0, 1.0);
                    return true;
                }
                // `getClickedSlot`: by the height one points at.
                let want = if (0.1..0.55).contains(&high) && !gear[3].empty() {
                    3
                } else if (0.9..1.6).contains(&high) && !gear[1].empty() {
                    1
                } else if (0.4..1.2).contains(&high) && !gear[2].empty() {
                    2
                } else if high >= 1.6 && !gear[0].empty() {
                    0
                } else {
                    return false;
                };
                *self.inventory.hand_mut() = std::mem::take(&mut gear[want]);
                true
            }
        }
    }
    /// A blow on it: a frame lets go of its thing first, a stand takes two.
    pub(super) fn hit_fixture(&mut self, land: &dyn Land, id: u32) {
        let Some(i) = self.fixtures.iter().position(|f| f.id == id) else { return };
        let (at, ticks) = (self.fixtures[i].at, self.ticks);
        let f = &mut self.fixtures[i];
        match &mut f.what {
            What::Frame(glow, item, _) if !item.empty() => {
                let (item, glow) = (std::mem::take(item), *glow);
                if self.survival {
                    self.drop(item, at);
                }
                self.say(if glow { "entity.glow_item_frame.remove_item" } else { "entity.item_frame.remove_item" }, at, 1.0, 1.0);
            }
            What::Stand(_) if self.survival && (f.struck == 0 || ticks.wrapping_sub(f.struck) > 5) => {
                f.struck = ticks;
                self.say("entity.armor_stand.hit", at, 0.3, 1.0);
            }
            _ => self.fell(land, i),
        }
    }
    pub(super) fn fell_by(&mut self, land: &dyn Land, id: u32) {
        if let Some(i) = self.fixtures.iter().position(|f| f.id == id) {
            self.fell(land, i);
        }
    }
    /// It comes off, and leaves what it was and what it held.
    fn fell(&mut self, land: &dyn Land, i: usize) {
        let f = self.fixtures.remove(i);
        let e = Extra { name: f.label.clone(), ..Default::default() };
        let (name, sound, held): (&str, &'static str, Vec<Stack>) = match f.what {
            What::Painting(_) => ("painting", "entity.painting.break", vec![]),
            What::Frame(true, s, _) => ("glow_item_frame", "entity.glow_item_frame.break", vec![s]),
            What::Frame(false, s, _) => ("item_frame", "entity.item_frame.break", vec![s]),
            What::Stand(g) => ("armor_stand", "entity.armor_stand.break", g.to_vec()),
        };
        self.say(sound, f.at, 1.0, 1.0);
        if let (What::Stand(_), Some(id)) = (&f.what, land.blocks().item("oak_planks")) {
            self.crumble(land.blocks(), id, f.cell);
        }
        if self.survival {
            let s = self.made(land.blocks(), name, 1, e);
            for s in std::iter::once(s).chain(held).filter(|s| !s.empty()) {
                self.drop(s, f.at);
            }
        }
    }
    /// Once in a while each looks whether its wall is still there (`HangingEntity.tick`); stands fall.
    pub(super) fn hang_on(&mut self, land: &mut dyn Land) {
        let w = land.world();
        let mut gone = Vec::new();
        for i in 0..self.fixtures.len() {
            let f = &self.fixtures[i];
            if w.block(f.cell[0], 64, f.cell[2]).is_none() {
                continue;
            }
            if let What::Stand(_) = f.what {
                let p = f.at.map(|v| (v + 0.1).floor() as i32);
                let burns = w.info(p[0], p[1], p[2]).is_some_and(|i| i.lava || i.kind == Kind::Fire);
                let f = &mut self.fixtures[i];
                f.fall -= 0.04;
                let got = sweep(f.at, [0.0, f.fall, 0.0], [0.5, 1.975], w)[1];
                f.at[1] += got as f64;
                f.fall = if got == f.fall { f.fall * 0.98 } else { 0.0 };
                f.cell = f.at.map(|v| v.floor() as i32);
                if burns {
                    gone.push(f.id);
                }
            } else if self.ticks.wrapping_add(f.id).is_multiple_of(20) && !self.hangs(w, f) {
                gone.push(f.id);
            }
        }
        for id in gone {
            if let Some(i) = self.fixtures.iter().position(|f| f.id == id) {
                self.fell(land, i);
            }
        }
    }
    /// All that an explosion reaches comes down.
    pub(super) fn blast_fixtures(&mut self, land: &dyn Land, reaches: &mut dyn FnMut([f64; 3]) -> bool) {
        let all: Vec<u32> = self.fixtures.iter().filter(|f| reaches(f.at)).map(|f| f.id).collect();
        for id in all {
            if let Some(i) = self.fixtures.iter().position(|f| f.id == id) {
                self.fell(land, i);
            }
        }
    }
    pub(super) fn fixture_lines(&self, blocks: &Blocks) -> String {
        let mut o = String::new();
        for f in &self.fixtures {
            let label = crate::extra::text(blocks, crate::extra::More::of(Extra { name: f.label.clone(), ..Default::default() }));
            let what = match &f.what {
                What::Painting(p) => format!("painting {}", wares::lists().paintings.get(*p as usize).map_or("kebab", |p| p.name.as_str())),
                What::Frame(glow, s, turn) => format!("frame {} {turn} {}", *glow as u8, crate::extra::write(blocks, s)),
                What::Stand(g) => format!("stand {}", g.iter().map(|s| if s.empty() { "-".into() } else { crate::extra::write(blocks, s) }).collect::<Vec<_>>().join(" ")),
            };
            o += &format!("fixed {} {} {} {} {} {} {} {} {} {what}\n", f.cell[0], f.cell[1], f.cell[2], f.face, f.at[0], f.at[1], f.at[2], f.yaw, if label.is_empty() { "-" } else { &label });
        }
        o
    }
    pub(super) fn take_fixture(&mut self, blocks: &Blocks, w: &[&str]) -> Option<()> {
        let n = |i: usize| w.get(i).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
        let stack = |s: &&str| crate::extra::read(blocks, s).unwrap_or_default();
        let what = match *w.get(9)? {
            "painting" => What::Painting(wares::lists().paintings.iter().position(|p| Some(&p.name.as_str()) == w.get(10)).unwrap_or(0) as u8),
            "frame" => What::Frame(n(10)? != 0.0, w.get(12).map_or_else(Stack::default, stack), n(11)? as u8 % 8),
            _ => What::Stand(std::array::from_fn(|i| w.get(10 + i).map_or_else(Stack::default, stack))),
        };
        let id = self.new_id();
        let label = crate::extra::parse(blocks, w.get(8)?).get().name.clone();
        self.fixtures.push(Fixture { id, what, cell: [n(0)? as i32, n(1)? as i32, n(2)? as i32], face: (n(3)? as usize).min(5), at: [n(4)?, n(5)?, n(6)?], yaw: n(7)? as f32, label, struck: 0, fall: 0.0 });
        Some(())
    }
}
