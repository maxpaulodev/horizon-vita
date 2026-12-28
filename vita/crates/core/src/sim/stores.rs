//! What blocks hold and pass on: dispensers and droppers, hoppers, shulker boxes, ender chests, and what comparators
//! read of all of them.
use super::*;
use crate::items::most;
use crate::window::{Kind as Screen, Shelf};
use horizon_world::fluid::FluidKind;
use horizon_world::level::BucketContent;

/// Where the player's own chest is kept, out of any world.
pub const ENDER: [i32; 3] = [0, -9999, 0];
/// A hopper's rest between two things.
const REST: i64 = 8;

/// What a block that holds things is opened as.
pub(super) fn shelf_of(block: &str) -> Option<Shelf> {
    Some(match block {
        "dispenser" | "dropper" => Shelf::Nine,
        "hopper" => Shelf::Five,
        "ender_chest" => Shelf::Ender,
        b if b.ends_with("shulker_box") => Shelf::Box,
        _ => return None,
    })
}
/// How many places a block has for things; nought for those that hold none.
fn places(kind: Kind, block: &str) -> usize {
    match kind {
        Kind::Chest => 27,
        Kind::Furnace(_) => 3,
        _ => shelf_of(block).filter(|s| *s != Shelf::Ender).map_or(0, Shelf::places),
    }
}
fn facing(name: Option<&str>) -> [i32; 3] {
    DIRS[["down", "up", "north", "south", "west", "east"].iter().position(|d| Some(*d) == name).unwrap_or(2)]
}

impl Sim {
    /// Opens a shelf that is no chest. False where there is none.
    pub(super) fn open_shelf(&mut self, land: &dyn Land, p: [i32; 3], block: &str) -> bool {
        let Some(shelf) = shelf_of(block) else { return false };
        // Nothing may lie on the lid of an ender chest.
        if shelf == Shelf::Ender && land.info(p[0], p[1] + 1, p[2]).is_some_and(|i| i.opaque) {
            return true;
        }
        let at = if shelf == Shelf::Ender { ENDER } else { p };
        self.stores.entry(at).or_insert_with(|| Store::new(false, shelf.places()));
        self.window = Some(Window::new(Screen::Shelf(p, shelf)));
        let pitch = 0.9 + self.random.float() * 0.1;
        match shelf {
            Shelf::Box => self.say("block.shulker_box.open", middle(p), 0.5, pitch),
            Shelf::Ender => self.say("block.ender_chest.open", middle(p), 0.5, pitch),
            _ => {}
        }
        true
    }

    /// Hoppers' turns, and comparators beside what has changed.
    pub(super) fn pass_on(&mut self, land: &mut dyn Land) {
        let all: Vec<[i32; 3]> = self.hoppers.iter().copied().collect();
        for (n, p) in all.into_iter().enumerate() {
            let Some(id) = land.block(p[0], p[1], p[2]) else { continue };
            if land.blocks().get(id).block != "hopper" {
                self.hoppers.remove(&p);
            } else if (self.ticks as i64 + n as i64) % REST == 0 && land.blocks().property(id, "enabled") != Some("false") {
                self.hop(land, p, id);
            }
        }
        if self.ruled() && self.ticks.is_multiple_of(2) {
            let full = |s: &Store| (s.items.iter().filter(|i| !i.empty()).map(|i| i.count as f32 / most(i.item) as f32).sum::<f32>() / s.items.len().max(1) as f32 * 14.0).floor() as i32 + s.items.iter().any(|i| !i.empty()) as i32;
            let changed: Vec<[i32; 3]> = self.stores.iter_mut().filter_map(|(p, s)| {
                let now = full(s);
                (std::mem::replace(&mut s.told, now) != now).then_some(*p)
            }).collect();
            for p in changed.into_iter().filter(|p| *p != ENDER) {
                self.act(land, |r, l, t| r.blocks.update_neighbour_for_output_signal(l, t, crate::rules::at(p)));
            }
        }
    }
    /// The store at a place that things can go through, made if there is none yet.
    fn shelf(&mut self, land: &mut dyn Land, p: [i32; 3]) -> Option<Kind> {
        let id = land.block(p[0], p[1], p[2])?;
        let (kind, n) = {
            let i = land.blocks().get(id);
            (i.kind, places(i.kind, i.block))
        };
        if n == 0 {
            return None;
        }
        if kind == Kind::Chest {
            self.unlock(land, p);
        }
        self.stores.entry(p).or_insert_with(|| Store::new(matches!(kind, Kind::Furnace(_)), n));
        Some(kind)
    }
    /// Puts one thing into a store from a side. Whether it went in. `HopperBlockEntity.addItem`.
    fn insert(&mut self, land: &mut dyn Land, to: [i32; 3], what: Stack, from: usize) -> bool {
        let Some(kind) = self.shelf(land, to) else { return false };
        let range = match kind {
            Kind::Furnace(k) => {
                let ok = if from == 1 { self.book.cook[k as usize].contains_key(&what.item) } else { items::fuel(&items::name(land.blocks(), what.item)) > 0 };
                if !ok {
                    return false;
                }
                if from == 1 { 0..1 } else { 1..2 }
            }
            _ => 0..usize::MAX,
        };
        let Some(s) = self.stores.get_mut(&to) else { return false };
        let range = range.start..range.end.min(s.items.len());
        let place = s.items[range.clone()].iter().position(|i| i.empty() || i.like(&what) && i.count < most(i.item));
        let Some(i) = place else { return false };
        let mut one = Stack { count: 1, ..what };
        s.items[range.start + i].put(&mut one);
        true
    }
    /// `HopperBlockEntity.tryMoveItems`.
    fn hop(&mut self, land: &mut dyn Land, p: [i32; 3], id: u16) {
        self.stores.entry(p).or_insert_with(|| Store::new(false, 5));
        let d = facing(land.blocks().property(id, "facing"));
        let to = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
        let from = if d[1] < 0 { 1 } else { 2 };
        let first = self.stores[&p].items.iter().position(|s| !s.empty());
        if let Some(i) = first
            && self.insert(land, to, self.stores[&p].items[i], from)
        {
            self.stores.get_mut(&p).expect("it is there").items[i].take(1);
        }
        if self.draw_from(land, [p[0], p[1] + 1, p[2]], p) {
            return;
        }
        // What lies on it or over it.
        let near = |d: &Drop| (0..3).all(|k| (0.0..if k == 1 { 2.0 } else { 1.0 }).contains(&(d.at[k] - p[k] as f64))) && d.at[1] > p[1] as f64 + 0.5;
        if let Some(i) = self.drops.iter().position(near)
            && let Some(s) = self.stores.get_mut(&p)
        {
            let mut left = self.drops[i].stack;
            for place in &mut s.items {
                place.put(&mut left);
            }
            if left.empty() {
                self.drops.remove(i);
            } else {
                self.drops[i].stack = left;
            }
        }
    }

    /// `HopperBlockEntity.suckInItems`: one thing out of what stands over it, into the store `into`. Returns whether
    /// anything with places stands there.
    pub(super) fn draw_from(&mut self, land: &mut dyn Land, over: [i32; 3], into: [i32; 3]) -> bool {
        let Some(kind) = self.shelf(land, over) else { return false };
        // Of a furnace only what is done, and emptied buckets.
        let may = |i: usize, s: &Stack| !s.empty() && (!matches!(kind, Kind::Furnace(_)) || i == 2 || i == 1 && s.name() == "bucket");
        let Some(i) = self.stores[&over].items.iter().enumerate().position(|(i, s)| may(i, s)) else { return true };
        let mut one = Stack { count: 1, ..self.stores[&over].items[i] };
        if let Some(s) = self.stores.get_mut(&into) {
            s.items.iter_mut().for_each(|t| t.put(&mut one));
        }
        if one.empty() {
            self.stores.get_mut(&over).expect("it is there").items[i].take(1);
        }
        true
    }

    /// `DispenserBlock.dispenseFrom`, `DropperBlock.dispenseFrom`.
    pub(super) fn dispense(&mut self, land: &mut dyn Land, p: [i32; 3]) {
        let Some(id) = land.block(p[0], p[1], p[2]) else { return };
        let (block, side) = (land.blocks().get(id).block, land.blocks().property(id, "facing"));
        let d = facing(side);
        let side = DIRS.iter().position(|k| *k == d).unwrap_or(2);
        // `getRandomSlot`: all that hold something are as likely.
        let full: Vec<usize> = self.stores.get(&p).map_or(Vec::new(), |s| (0..s.items.len()).filter(|&i| !s.items[i].empty()).collect());
        if full.is_empty() {
            self.signal(land, 1001, p, 0);
            return;
        }
        let slot = full[self.random.int(full.len() as i32) as usize];
        let what = self.stores[&p].items[slot];
        let to = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
        let left = if block == "dropper" {
            // Into what stands before it, or out.
            if land.block(to[0], to[1], to[2]).is_some_and(|b| places(land.blocks().get(b).kind, land.blocks().get(b).block) > 0) {
                if !self.insert(land, to, what, if d[1] < 0 { 1 } else { 2 }) {
                    return;
                }
            } else {
                self.toss(p, d, what);
            }
            Some("")
        } else {
            self.send(land, p, to, d, what)
        };
        match left {
            Some(left) => {
                let Some(place) = self.stores.get_mut(&p).and_then(|s| s.items.get_mut(slot)) else { return };
                place.take(1);
                if let Some(t) = Thing::named(left) {
                    let mut back = Stack::new(t.id(), 1);
                    if place.empty() {
                        *place = back;
                    } else if let Some(s) = self.stores.get_mut(&p) {
                        s.items.iter_mut().for_each(|i| i.put(&mut back));
                        if !back.empty() {
                            self.toss(p, d, back);
                        }
                    }
                }
                self.signal(land, 1000, p, 0);
                self.signal(land, 2000, p, side as i32);
            }
            None => self.signal(land, 1001, p, 0),
        }
    }
    /// `DefaultDispenseItemBehavior.spawnItem`.
    fn toss(&mut self, p: [i32; 3], d: [i32; 3], what: Stack) {
        let at: [f64; 3] = std::array::from_fn(|i| p[i] as f64 + 0.5 + d[i] as f64 * 0.7);
        self.drop(Stack { count: 1, ..what }, [at[0], at[1] - if d[1] == 0 { 0.15625 } else { 0.125 }, at[2]]);
        let pace = self.random.float() * 0.1 + 0.2;
        if let Some(new) = self.drops.last_mut().filter(|n| n.age == 0) {
            new.velocity = std::array::from_fn(|i| d[i] as f32 * pace + if i == 1 { 0.2 } else { 0.0 });
        }
    }
    /// What a dispenser does with a thing; what is left of it, or `None` if it could not.
    fn send(&mut self, land: &mut dyn Land, p: [i32; 3], to: [i32; 3], d: [i32; 3], what: Stack) -> Option<&'static str> {
        let name = items::name(land.blocks(), what.item);
        let there = crate::rules::at(to);
        match name.as_str() {
            "arrow" | "spectral_arrow" | "tipped_arrow" => {
                let from: [f64; 3] = std::array::from_fn(|i| p[i] as f64 + 0.5 + d[i] as f64 * 0.7);
                let velocity = std::array::from_fn(|i| (d[i] as f32 + if i == 1 { 0.1 } else { 0.0 } + self.random.triangle() * 0.0172275 * 6.0) * 1.1);
                let what = Stack { count: 1, ..what };
                let ill = shots::tip(&what);
                self.arrows.push(Arrow { at: from, last: from, velocity, own: true, lies: true, damage: 2.0, what, ill, ..Default::default() });
                self.signal(land, 1002, p, 0);
                Some("")
            }
            "bucket" => {
                let full = self.act(land, |r, l, t| r.blocks.bucket_pickup(l, t, there, false))??;
                Some(full.trim_start_matches("minecraft:"))
            }
            "water_bucket" | "lava_bucket" | "powder_snow_bucket" => {
                let (content, sound) = match name.as_str() {
                    "lava_bucket" => (BucketContent::Fluid(FluidKind::Lava), "minecraft:item.bucket.empty_lava"),
                    "powder_snow_bucket" => (BucketContent::Powder, "minecraft:item.bucket.empty_powder_snow"),
                    _ => (BucketContent::Fluid(FluidKind::Water), "minecraft:item.bucket.empty"),
                };
                self.act(land, |r, l, t| r.blocks.bucket_empty(l, t, there, None, content, sound, false, false))??;
                Some("bucket")
            }
            "bone_meal" => {
                let grew = self.act(land, |r, l, t| r.blocks.use_bone_meal(l, t, there, crate::rules::side(1), None, None))?;
                grew.then(|| {
                    self.sprinkle(to, 15);
                    ""
                })
            }
            "tnt" => {
                let at = [to[0] as f64 + 0.5, to[1] as f64, to[2] as f64 + 0.5];
                let velocity = self.primed();
                self.falling.push(Falling { id: what.item, at, last: at, velocity, fuse: Some(80) });
                self.say("entity.tnt.primed", at, 1.0, 1.0);
                Some("")
            }
            "flint_and_steel" | "fire_charge" => {
                let b = land.block(to[0], to[1], to[2])?;
                let new = if b == 0 {
                    if !self.ignite(land, to) {
                        return None;
                    }
                    land.block(to[0], to[1], to[2])
                } else {
                    let i = land.blocks().get(b);
                    let lights = i.block.ends_with("campfire") || i.block.ends_with("candle") || i.block.ends_with("candle_cake");
                    land.blocks().alter(b, &[("lit", "true")]).filter(|&n| lights && n != b)
                };
                self.change(land, to, new?);
                self.say("item.flintandsteel.use", middle(to), 1.0, 1.0);
                // Flint and steel wears where it lies.
                if name == "flint_and_steel" {
                    let place = self.stores.get_mut(&p)?.items.iter_mut().find(|s| **s == what)?;
                    place.worn += 1;
                    let gone = place.worn >= place.thing().map_or(64, |t| t.item().lasts);
                    if !gone {
                        place.count += 1;
                    }
                }
                Some("")
            }
            _ => {
                if let Some(s) = what.thing().and_then(Thing::egg) {
                    let id = self.appear(land.world(), s, [to[0] as f64 + 0.5, to[1] as f64, to[2] as f64 + 0.5], false, None);
                    if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                        m.set(mobs::flag::KEEP, true);
                    }
                    return Some("");
                }
                self.toss(p, d, what);
                Some("")
            }
        }
    }

    /// `CarvedPumpkinBlock.trySpawnGolem`: iron golems, the only ones there are so far.
    pub(super) fn build_golem(&mut self, land: &mut dyn Land, p: [i32; 3]) {
        let is = |land: &dyn Land, p: [i32; 3], name: &str| land.info(p[0], p[1], p[2]).is_some_and(|i| i.block == name);
        let (body, legs) = ([p[0], p[1] - 1, p[2]], [p[0], p[1] - 2, p[2]]);
        for d in [[1, 0], [0, 1]] {
            let arm = |k: i32, y: i32| [p[0] + d[0] * k, p[1] - y, p[2] + d[1] * k];
            let whole = [body, legs, arm(1, 1), arm(-1, 1)].iter().all(|&q| is(land, q, "iron_block"));
            let free = [arm(1, 0), arm(-1, 0), arm(1, 2), arm(-1, 2)].iter().all(|q| land.block(q[0], q[1], q[2]) == Some(0));
            if whole && free {
                for q in [p, body, legs, arm(1, 1), arm(-1, 1)] {
                    let old = land.block(q[0], q[1], q[2]).unwrap_or(0);
                    self.crumble(land.blocks(), old, q);
                    self.change(land, q, 0);
                }
                let id = self.birth(Species::IronGolem, [legs[0] as f64 + 0.5, legs[1] as f64 + 0.05, legs[2] as f64 + 0.5], false);
                if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                    m.set(mobs::flag::KEEP, true);
                    // `isPlayerCreated`.
                    m.color = 1;
                }
                return;
            }
        }
    }
    /// Young ones come out of what was laid.
    pub(super) fn hatch(&mut self, p: [i32; 3], s: Species, count: i32) {
        for i in 0..count {
            let at = match s {
                Species::Turtle => [p[0] as f64 + 0.3 + i as f64 * 0.2, p[1] as f64, p[2] as f64 + 0.3],
                _ => [p[0] as f64 + 0.2 + self.random.double() * 0.6, p[1] as f64 - if s == Species::Tadpole { 0.5 } else { 0.0 }, p[2] as f64 + 0.2 + self.random.double() * 0.6],
            };
            let id = self.birth(s, at, true);
            if let Some(m) = self.mobs.iter_mut().find(|m| m.id == id) {
                m.set(mobs::flag::KEEP, true);
                if s == Species::Turtle {
                    m.home = Some(p);
                }
            }
        }
    }
}
