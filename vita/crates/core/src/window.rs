//! The screens with slots: the player's own, the crafting table, chests, furnaces and the stonecutter. What a press on
//! a slot does is `AbstractContainerMenu.clicked`; places are the game's own, in pixels of its pictures.
use crate::blocks::Blocks;
use crate::deals::Offer;
use crate::items::{self, ARMOR, BAR, Inventory, SLOTS, Stack, Thing, most};
use crate::random::Random;
use crate::recipes::{Recipes, left_over};
use std::collections::BTreeMap;

pub type At = [i32; 3];

/// What a chest or a furnace holds. A furnace: what is cooked, what burns, what is done.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Store {
    pub furnace: bool,
    pub items: Vec<Stack>,
    /// Ticks the fire still burns, and burned from the start.
    pub burn: i32,
    pub burns: i32,
    pub cook: i32,
    pub cooks: i32,
    /// The experience in what was made since it was last taken out.
    pub worth: f32,
    /// What a comparator last read of it.
    pub told: i32,
}
impl Store {
    pub fn new(furnace: bool, size: usize) -> Self {
        Self { furnace, items: vec![Stack::default(); size], ..Default::default() }
    }
    /// Spreads things over the free slots, some of them divided. `LootTable.fill`.
    pub fn scatter(&mut self, mut things: Vec<Stack>, r: &mut Random) {
        let mut free: Vec<usize> = (0..self.items.len()).filter(|&i| self.items[i].empty()).collect();
        while things.len() < free.len() {
            let many: Vec<usize> = (0..things.len()).filter(|&i| things[i].count > 1).collect();
            // About half of the heaps stay whole.
            if many.is_empty() || r.int(3) == 0 {
                break;
            }
            let i = many[r.int(many.len() as i32) as usize];
            let part = 1 + r.int(things[i].count as i32 / 2) as u8;
            things[i].count -= part;
            things.push(Stack { count: part, ..things[i] });
        }
        for t in things {
            if free.is_empty() {
                return;
            }
            let slot = free.swap_remove(r.int(free.len() as i32) as usize);
            self.items[slot] = t;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Bag,
    Table,
    /// A chest, and its other half if it has one: the first holds the upper rows.
    Chest(At, Option<At>),
    /// And which of the three furnaces it is.
    Furnace(At, u8),
    Cutter,
    /// With whom one trades.
    Trade(u32),
    Shelf(At, Shelf),
}
/// What else holds things: dispensers and droppers, hoppers, shulker boxes, and the player's own in ender chests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shelf {
    Nine,
    Five,
    Box,
    Ender,
}
impl Shelf {
    pub fn places(self) -> usize {
        match self {
            Self::Nine => 9,
            Self::Five => 5,
            _ => 27,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Bag(usize),
    Armor(usize),
    Grid(usize),
    Made,
    Store(usize),
    /// One of the shapes the stonecutter offers.
    Shape(usize),
    /// One of the trades.
    Offer(usize),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// Takes or puts all.
    Whole,
    /// Takes half, puts one.
    Part,
    /// Sends it to the other side.
    Quick,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Window {
    pub kind: Kind,
    /// The crafting grid; the stonecutter uses its first place.
    pub grid: [Stack; 9],
    pub made: Stack,
    pub carried: Stack,
    /// What the stonecutter's stone can become, and which of it is chosen.
    pub shapes: Vec<Stack>,
    pub chosen: Option<usize>,
    /// The first row of shapes in sight; there is room for three. Of trades there is room for seven.
    pub top: usize,
    pub offers: Vec<Offer>,
    /// What he thinks of the player.
    pub trust: i32,
    /// The trades done since the world last looked.
    pub sold: Vec<usize>,
}
/// How many trades are in sight at once.
pub const OFFERS: usize = 7;

impl Window {
    pub fn new(kind: Kind) -> Self {
        Self { kind, grid: [Stack::default(); 9], made: Stack::default(), carried: Stack::default(), shapes: Vec::new(), chosen: None, top: 0, offers: Vec::new(), trust: 0, sold: Vec::new() }
    }
    /// How wide its crafting grid is.
    pub fn side(&self) -> usize {
        match self.kind {
            Kind::Bag => 2,
            Kind::Table => 3,
            Kind::Cutter => 1,
            _ => 0,
        }
    }
    pub fn wide(&self) -> i32 {
        if matches!(self.kind, Kind::Trade(_)) { 276 } else { 176 }
    }
    /// The picture's height.
    pub fn high(&self) -> i32 {
        match self.kind {
            Kind::Chest(_, Some(_)) => 222,
            Kind::Chest(..) | Kind::Shelf(_, Shelf::Box | Shelf::Ender) => 167,
            Kind::Shelf(_, Shelf::Five) => 133,
            _ => 166,
        }
    }
    /// Every slot and where its picture is.
    pub fn slots(&self) -> Vec<(Slot, [i32; 2])> {
        let mut out = Vec::new();
        let cell = |i: usize, wide: usize, x: i32, y: i32| [x + (i % wide) as i32 * 18, y + (i / wide) as i32 * 18];
        match self.kind {
            Kind::Bag => {
                out.extend((0..ARMOR).map(|i| (Slot::Armor(i), [8, 8 + i as i32 * 18])));
                out.extend((0..4).map(|i| (Slot::Grid(i), cell(i, 2, 98, 18))));
                out.push((Slot::Made, [154, 28]));
            }
            Kind::Table => {
                out.extend((0..9).map(|i| (Slot::Grid(i), cell(i, 3, 30, 17))));
                out.push((Slot::Made, [124, 35]));
            }
            Kind::Chest(_, more) => out.extend((0..if more.is_some() { 54 } else { 27 }).map(|i| (Slot::Store(i), cell(i, 9, 8, 18)))),
            Kind::Shelf(_, s) => out.extend((0..s.places()).map(|i| (Slot::Store(i), match s {
                Shelf::Nine => cell(i, 3, 62, 17),
                Shelf::Five => cell(i, 5, 44, 20),
                _ => cell(i, 9, 8, 18),
            }))),
            Kind::Furnace(..) => out.extend([[56, 17], [56, 53], [116, 35]].iter().enumerate().map(|(i, p)| (Slot::Store(i), *p))),
            Kind::Cutter => {
                out.push((Slot::Grid(0), [20, 33]));
                out.extend((self.top * 4..self.shapes.len().min(self.top * 4 + 12)).map(|i| (Slot::Shape(i), [52 + (i % 4) as i32 * 16, 15 + (i / 4 - self.top) as i32 * 18])));
                out.push((Slot::Made, [143, 33]));
            }
            Kind::Trade(_) => {
                out.extend((self.top..self.offers.len().min(self.top + OFFERS)).map(|i| (Slot::Offer(i), [6, 19 + (i - self.top) as i32 * 20])));
                out.extend([(Slot::Grid(0), [136, 37]), (Slot::Grid(1), [162, 37]), (Slot::Made, [220, 38])]);
            }
        }
        let left = if matches!(self.kind, Kind::Trade(_)) { 108 } else { 8 };
        let top = if self.high() == 222 { 140 } else { self.high() - 82 };
        out.extend((BAR..SLOTS).map(|i| (Slot::Bag(i), cell(i - BAR, 9, left, top))));
        out.extend((0..BAR).map(|i| (Slot::Bag(i), cell(i, 9, left, top + 58))));
        out
    }
    /// Which store a place of the window is in, and where there.
    fn shelf(&self, i: usize) -> Option<(At, usize)> {
        match self.kind {
            Kind::Chest(_, Some(p)) if i >= 27 => Some((p, i - 27)),
            Kind::Shelf(_, Shelf::Ender) => Some((crate::sim::ENDER, i)),
            Kind::Chest(p, _) | Kind::Furnace(p, _) | Kind::Shelf(p, _) => Some((p, i)),
            _ => None,
        }
    }
    fn place<'a>(&'a mut self, s: Slot, bag: &'a mut Inventory, stores: &'a mut BTreeMap<At, Store>) -> Option<&'a mut Stack> {
        match s {
            Slot::Bag(i) => bag.slots.get_mut(i),
            Slot::Armor(i) => bag.armor.get_mut(i),
            Slot::Grid(i) => self.grid.get_mut(i),
            Slot::Store(i) => {
                let (p, i) = self.shelf(i)?;
                stores.get_mut(&p)?.items.get_mut(i)
            }
            Slot::Made | Slot::Shape(_) | Slot::Offer(_) => None,
        }
    }
    /// What lies in a slot.
    pub fn at(&self, s: Slot, bag: &Inventory, stores: &BTreeMap<At, Store>) -> Stack {
        match s {
            Slot::Bag(i) => bag.slots[i],
            Slot::Armor(i) => bag.armor[i],
            Slot::Grid(i) => self.grid[i],
            Slot::Made => self.made,
            Slot::Shape(i) => self.shapes.get(i).copied().unwrap_or_default(),
            Slot::Offer(i) => self.offers.get(i).map_or_else(Stack::default, |o| o.gives),
            Slot::Store(i) => self.shelf(i).and_then(|(p, i)| stores.get(&p)?.items.get(i).copied()).unwrap_or_default(),
        }
    }
    /// Whether a slot takes such a thing.
    fn takes(&self, s: Slot, what: &Stack, book: &Recipes, blocks: &Blocks) -> bool {
        match (s, self.kind) {
            (Slot::Armor(i), _) => what.thing().and_then(|t| t.item().armor).is_some_and(|a| a.0 == i),
            (Slot::Made | Slot::Shape(_) | Slot::Offer(_), _) | (Slot::Store(2), Kind::Furnace(..)) => false,
            (Slot::Store(1), Kind::Furnace(..)) => items::fuel(&items::name(blocks, what.item)) > 0 || what.name() == "bucket",
            (Slot::Store(0), Kind::Furnace(_, k)) => book.cook[k as usize].contains_key(&what.item),
            _ => true,
        }
    }
    /// Works out anew what the grid makes.
    pub fn refresh(&mut self, book: &Recipes) {
        if self.kind == Kind::Cutter {
            let stone = self.grid[0];
            let shapes: Vec<Stack> = if stone.empty() { Vec::new() } else { book.cut.iter().filter(|c| c.0 == stone.item).map(|c| c.1).collect() };
            if shapes != self.shapes {
                (self.shapes, self.chosen, self.top) = (shapes, None, 0);
            }
            self.made = self.chosen.and_then(|i| self.shapes.get(i)).copied().unwrap_or_default();
        } else if matches!(self.kind, Kind::Trade(_)) {
            // `MerchantContainer.updateSellItem`: the chosen one, or any other that would do.
            let met = |i: &usize| self.offers.get(*i).is_some_and(|o| o.met(&self.grid[0], &self.grid[1], self.trust));
            let found = self.chosen.filter(met).or_else(|| (0..self.offers.len()).find(met));
            self.made = found.map(|i| self.offers[i]).filter(|o| !o.out()).map_or_else(Stack::default, |o| o.gives);
        } else if self.side() > 0 {
            let side = self.side();
            self.made = book.made(&self.grid[..side * side], side).unwrap_or_default();
        }
    }
    /// `MerchantMenu.tryMoveItems`: what the chosen trade takes goes from the bag to its places.
    fn lay_out(&mut self, i: usize, bag: &mut Inventory) {
        let Some(o) = self.offers.get(i).copied() else { return };
        self.chosen = Some(i);
        for s in self.grid.iter_mut().filter(|s| !s.empty()) {
            let rest = bag.give(std::mem::take(s));
            if !rest.empty() {
                *s = rest;
                return;
            }
        }
        for (to, what) in self.grid.iter_mut().zip([o.wants, o.also]).filter(|g| !g.1.empty()) {
            for s in bag.slots.iter_mut().filter(|s| s.like(&what)) {
                let mut some = s.take(most(what.item) - to.count);
                if some.count > 0 {
                    some.count += to.count;
                    *to = some;
                }
            }
        }
    }
    /// Takes one of each from the grid.
    fn consume(&mut self, blocks: &Blocks, bag: &mut Inventory) {
        if matches!(self.kind, Kind::Trade(_)) {
            let met = |i: &usize| self.offers.get(*i).is_some_and(|o| o.met(&self.grid[0], &self.grid[1], self.trust));
            if let Some(i) = self.chosen.filter(met).or_else(|| (0..self.offers.len()).find(met)) {
                let o = &mut self.offers[i];
                self.grid[0].take(o.price(self.trust));
                self.grid[1].take(o.also.count);
                o.used += 1;
                self.sold.push(i);
            }
            return;
        }
        for s in self.grid.iter_mut().filter(|s| !s.empty()) {
            let back = left_over(blocks, s.item);
            s.take(1);
            if let Some(back) = back {
                if s.empty() {
                    *s = back;
                } else {
                    bag.give(back);
                }
            }
        }
    }
    /// A press on a slot.
    pub fn press(&mut self, s: Slot, how: Press, bag: &mut Inventory, stores: &mut BTreeMap<At, Store>, book: &Recipes, blocks: &Blocks) {
        match (s, how) {
            (Slot::Shape(i), _) => self.chosen = Some(i),
            (Slot::Offer(i), _) => self.lay_out(i, bag),
            (Slot::Made, Press::Quick) => {
                // As many as the grid and the bag allow.
                let what = self.made;
                for _ in 0..64 {
                    if self.made.empty() || self.made.item != what.item || !room(bag, &self.made) {
                        break;
                    }
                    bag.give(self.made);
                    self.consume(blocks, bag);
                    self.refresh(book);
                }
            }
            (Slot::Made, _) => {
                if !self.made.empty() && Recipes::room(&self.carried, &self.made) {
                    self.carried = Stack { count: self.carried.count + self.made.count, ..self.made };
                    self.consume(blocks, bag);
                }
            }
            (_, Press::Quick) => {
                let mut what = self.at(s, bag, stores);
                if what.empty() {
                    return;
                }
                for to in self.other_side(s, &what, book, blocks) {
                    if let Some(t) = self.place(to, bag, stores) {
                        // Armour goes on one at a time by itself: it does not stack.
                        t.put(&mut what);
                    }
                }
                if let Some(t) = self.place(s, bag, stores) {
                    *t = if what.empty() { Stack::default() } else { what };
                }
            }
            _ => {
                let takes = self.carried.empty() || self.takes(s, &self.carried, book, blocks);
                let mut hand = self.carried;
                let Some(t) = self.place(s, bag, stores) else { return };
                if hand.empty() {
                    let n = if how == Press::Part { t.count.div_ceil(2) } else { t.count };
                    hand = t.take(n);
                } else if !takes {
                    // What a furnace has made can still be added to what one carries.
                    if hand.like(t) && hand.count + t.count <= most(t.item) {
                        hand.count += t.take(64).count;
                    }
                } else if t.empty() || t.like(&hand) {
                    if how == Press::Part {
                        let mut one = hand.take(1);
                        t.put(&mut one);
                        hand = if hand.empty() { one } else { Stack { count: hand.count + one.count, ..hand } };
                    } else {
                        t.put(&mut hand);
                    }
                } else {
                    std::mem::swap(t, &mut hand);
                }
                self.carried = if hand.empty() { Stack::default() } else { hand };
            }
        }
        self.refresh(book);
    }
    /// Where a quick move from `s` goes, likes first.
    fn other_side(&self, s: Slot, what: &Stack, book: &Recipes, blocks: &Blocks) -> Vec<Slot> {
        let bag: Vec<Slot> = (BAR..SLOTS).chain(0..BAR).map(Slot::Bag).collect();
        let Slot::Bag(from) = s else { return bag };
        let mut to: Vec<Slot> = match self.kind {
            Kind::Chest(_, more) => (0..if more.is_some() { 54 } else { 27 }).map(Slot::Store).collect(),
            Kind::Shelf(_, s) => (0..s.places()).map(Slot::Store).collect(),
            Kind::Furnace(..) => (0..2).map(Slot::Store).filter(|&t| self.takes(t, what, book, blocks)).collect(),
            Kind::Bag => (0..ARMOR).map(Slot::Armor).filter(|&t| self.takes(t, what, book, blocks)).collect(),
            Kind::Trade(_) => (0..2).map(Slot::Grid).collect(),
            Kind::Cutter if book.cut.iter().any(|c| c.0 == what.item) => vec![Slot::Grid(0)],
            _ => Vec::new(),
        };
        if to.is_empty() || self.kind == Kind::Bag {
            to.extend(if from < BAR { BAR..SLOTS } else { 0..BAR }.map(Slot::Bag));
        }
        to
    }
    /// Takes back what lies about in it; returns what the bag has no room for.
    pub fn close(&mut self, bag: &mut Inventory) -> Vec<Stack> {
        let mut out = Vec::new();
        for s in self.grid.iter_mut().chain([&mut self.carried]) {
            let left = bag.give(std::mem::take(s));
            if !left.empty() {
                out.push(left);
            }
        }
        self.made = Stack::default();
        out
    }
}
fn room(bag: &Inventory, s: &Stack) -> bool {
    bag.clone().give(*s).empty()
}

/// `AbstractFurnaceBlockEntity.serverTick`. Returns whether it burns.
pub fn burn(s: &mut Store, kind: u8, book: &Recipes, blocks: &Blocks) -> bool {
    let recipe = if s.items[0].empty() { None } else { book.cook[kind as usize].get(&s.items[0].item) }.filter(|r| Recipes::room(&s.items[2], &r.0));
    s.burn = (s.burn - 1).max(0);
    if s.burn == 0 && recipe.is_some() && !s.items[1].empty() {
        let fuel = items::fuel(&items::name(blocks, s.items[1].item)) / if kind == 0 { 1 } else { 2 };
        if fuel > 0 {
            (s.burn, s.burns) = (fuel, fuel);
            let back = (s.items[1].name() == "lava_bucket").then(|| Thing::named("bucket")).flatten();
            s.items[1].take(1);
            if let Some(b) = back {
                s.items[1] = Stack::new(b.id(), 1);
            }
        }
    }
    match recipe {
        Some((made, ticks, worth)) if s.burn > 0 => {
            (s.cook, s.cooks) = (s.cook + 1, *ticks as i32);
            if s.cook >= s.cooks {
                s.cook = 0;
                s.worth += worth;
                s.items[0].take(1);
                s.items[2] = Stack { count: s.items[2].count + made.count, ..*made };
            }
        }
        Some(_) => s.cook = (s.cook - 2).max(0),
        None => s.cook = 0,
    }
    s.burn > 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipes::Recipe;

    /// Planks make a table; cobblestone smelts to stone; stone is cut to slabs.
    fn book(b: &Blocks) -> Recipes {
        let id = |n: &str| b.item(n).unwrap();
        let mut r = Recipes { sets: vec![vec![id("oak_planks")]], ..Default::default() };
        r.craft.push(Recipe { wide: 2, high: 2, cells: vec![0; 4], makes: Stack::new(id("crafting_table"), 1) });
        r.cook[0].insert(id("cobblestone"), (Stack::new(id("stone"), 1), 200, 0.1));
        r.cut.push((id("stone"), Stack::new(id("oak_slab"), 2)));
        r
    }
    #[test]
    fn scattered_things_are_all_there() {
        let mut r = Random::new(8);
        for _ in 0..50 {
            let mut s = Store::new(false, 27);
            s.items[3] = Stack::new(1, 7);
            s.scatter(vec![Stack::new(5, 40), Stack::new(6, 1), Stack::new(7, 3)], &mut r);
            let count = |item| s.items.iter().filter(|s| !s.empty() && s.item == item).map(|s| s.count as i32).sum::<i32>();
            assert_eq!((count(5), count(6), count(7), s.items[3]), (40, 1, 3, Stack::new(1, 7)));
        }
    }
    #[test]
    fn planks_laid_on_the_grid_become_a_table() {
        let b = Blocks::new(&crate::blocks::tests::states());
        let (book, planks) = (book(&b), b.item("oak_planks").unwrap());
        let (mut bag, mut none, mut w) = (Inventory::default(), BTreeMap::new(), Window::new(Kind::Bag));
        bag.slots[0] = Stack::new(planks, 9);
        let mut press = |w: &mut Window, bag: &mut Inventory, s, how| w.press(s, how, bag, &mut none, &book, &b);
        // Half, and one on each place, then one more on each.
        press(&mut w, &mut bag, Slot::Bag(0), Press::Part);
        assert_eq!((w.carried.count, bag.slots[0].count), (5, 4));
        for i in 0..4 {
            press(&mut w, &mut bag, Slot::Grid(i), Press::Part);
        }
        assert_eq!((w.carried.count, w.made.count, b.get(w.made.item).block), (1, 1, "crafting_table"));
        // Not while something else is in hand.
        press(&mut w, &mut bag, Slot::Made, Press::Whole);
        assert_eq!(w.carried.item, planks);
        press(&mut w, &mut bag, Slot::Bag(0), Press::Whole);
        press(&mut w, &mut bag, Slot::Made, Press::Whole);
        assert_eq!((w.carried.item, w.made.empty(), w.grid[0].empty()), (b.item("crafting_table").unwrap(), true, true));
        assert!(w.close(&mut bag).is_empty());
        assert_eq!((bag.count(planks), bag.count(b.item("crafting_table").unwrap())), (5, 1));
    }
    #[test]
    fn a_furnace_cooks_as_long_as_its_fuel_lasts() {
        let b = Blocks::new(&crate::blocks::tests::states());
        let book = book(&b);
        let at = [0, 64, 0];
        let mut stores = BTreeMap::from([(at, Store::new(true, 3))]);
        let (mut bag, mut w) = (Inventory::default(), Window::new(Kind::Furnace(at, 0)));
        bag.slots[0] = Stack::new(b.item("cobblestone").unwrap(), 10);
        bag.slots[1] = Stack::new(b.item("oak_planks").unwrap(), 1);
        // Each finds its own place.
        for i in [0, 1] {
            w.press(Slot::Bag(i), Press::Quick, &mut bag, &mut stores, &book, &b);
        }
        let s = stores.get_mut(&at).unwrap();
        assert_eq!((s.items[0].count, s.items[1].count), (10, 1));
        // A plank burns 300 ticks: one and a half stones.
        let lit = (0..1000).filter(|_| burn(s, 0, &book, &b)).count();
        assert_eq!((lit, s.items[0].count, s.items[2].count, s.items[1].empty(), s.cook), (300, 9, 1, true, 0));
        w.press(Slot::Store(2), Press::Whole, &mut bag, &mut stores, &book, &b);
        assert_eq!(w.carried, Stack::new(b.item("stone").unwrap(), 1));
        // Nothing can be put where the result comes.
        w.press(Slot::Store(2), Press::Whole, &mut bag, &mut stores, &book, &b);
        assert!(stores[&at].items[2].empty() && w.carried.count == 1);
    }
    #[test]
    fn the_stonecutter_offers_and_cuts() {
        let b = Blocks::new(&crate::blocks::tests::states());
        let book = book(&b);
        let (mut bag, mut none, mut w) = (Inventory::default(), BTreeMap::new(), Window::new(Kind::Cutter));
        bag.slots[3] = Stack::new(b.item("stone").unwrap(), 5);
        w.press(Slot::Bag(3), Press::Quick, &mut bag, &mut none, &book, &b);
        assert!(w.shapes.len() == 1 && w.made.empty());
        w.press(Slot::Shape(0), Press::Whole, &mut bag, &mut none, &book, &b);
        w.press(Slot::Made, Press::Quick, &mut bag, &mut none, &book, &b);
        assert_eq!((bag.count(b.item("oak_slab").unwrap()), w.grid[0].empty()), (10, true));
    }
}
