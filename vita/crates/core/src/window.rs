//! The screens with slots: the player's own, the crafting table, chests, furnaces and the stonecutter. What a press on
//! a slot does is `AbstractContainerMenu.clicked`; places are the game's own, in pixels of its pictures.
use crate::blocks::Blocks;
use crate::deals::Offer;
use crate::items::{self, ARMOR, BAR, Inventory, SLOTS, Stack, Thing, most};
use crate::random::Random;
use crate::recipes::{Recipe, Recipes, left_over};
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
    Brew(At),
    /// The tables that make one thing of others, and the beacon.
    Bench(At, Bench),
    /// What an animal wears and bears: whose, and how many places its chest has.
    Mount(u32, u8),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bench {
    Enchant,
    Anvil,
    Grind,
    Smith,
    Loom,
    Chart,
    Beacon,
}
/// What else holds things: dispensers and droppers, hoppers, shulker boxes, and the player's own in ender chests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shelf {
    Nine,
    Five,
    Box,
    Ender,
    /// The chest of a cart or a boat.
    Hold,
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
    /// One of the trades, or of what an enchanting table offers.
    Offer(usize),
    /// The other hand.
    Other,
    /// A beacon's effects, and its button.
    Power(usize),
    /// The line an anvil gives a name on.
    Name,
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
    /// Something was moved: what comes out has to be worked out anew, by the simulation.
    pub stale: bool,
    /// The name an anvil gives, the item it was asked for, what it costs in levels, how many of the second thing it
    /// takes, and whether the player lacks the levels.
    pub title: String,
    pub first: Stack,
    pub cost: i32,
    pub used: u8,
    pub poor: bool,
    /// What was just taken out, and what that cost.
    pub taken: Stack,
    pub paid: i32,
    /// The patterns a loom offers.
    pub weaves: Vec<u8>,
    /// What an enchanting table asks, and one enchantment of each that it lets one see.
    pub prices: [i32; 3],
    pub clues: [Option<(u8, u8)>; 3],
    /// Which offer was pressed.
    pub wish: Option<usize>,
    /// A beacon's steps, and the effects that are chosen: 1 and their place.
    pub level: u8,
    pub powers: [u8; 2],
    /// Someone wants to write a name.
    pub names: bool,
    /// Whose things they are.
    pub who: Option<crate::mobs::Species>,
    /// Places of the grid that are not used up by what is made now.
    pub(crate) kept: Vec<usize>,
}
/// The effects of a beacon, by the step that brings them, and the two of the last.
pub const POWERS: [(u8, u8); 6] = [(1, crate::effects::SPEED), (1, crate::effects::HASTE), (2, crate::effects::RESISTANCE), (2, crate::effects::JUMP), (3, crate::effects::STRENGTH), (4, crate::effects::REGENERATION)];
/// How many trades are in sight at once.
pub const OFFERS: usize = 7;

impl Window {
    pub fn new(kind: Kind) -> Self {
        Self { kind, grid: [Stack::default(); 9], made: Stack::default(), carried: Stack::default(), shapes: Vec::new(), chosen: None, top: 0, offers: Vec::new(), trust: 0, sold: Vec::new(),
            stale: true, title: String::new(), first: Stack::default(), cost: 0, used: 0, poor: false, taken: Stack::default(), paid: 0, weaves: Vec::new(), prices: [0; 3], clues: [None; 3], wish: None,
            level: 0, powers: [0; 2], names: false, who: None, kept: Vec::new() }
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
        match self.kind {
            Kind::Trade(_) => 276,
            Kind::Bench(_, Bench::Beacon) => 230,
            _ => 176,
        }
    }
    /// The picture's height.
    pub fn high(&self) -> i32 {
        match self.kind {
            Kind::Chest(_, Some(_)) => 222,
            Kind::Chest(..) | Kind::Shelf(_, Shelf::Box | Shelf::Ender | Shelf::Hold) => 167,
            Kind::Bench(_, Bench::Beacon) => 219,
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
                out.push((Slot::Other, [77, 62]));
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
            _ => {}
        }
        match self.kind {
            Kind::Brew(_) => out.extend([[56, 51], [79, 58], [102, 51], [79, 17], [17, 17]].iter().enumerate().map(|(i, p)| (Slot::Store(i), *p))),
            Kind::Mount(_, n) => {
                if self.who.is_some_and(|w| !matches!(w, crate::mobs::Species::Llama | crate::mobs::Species::TraderLlama)) {
                    out.push((Slot::Store(0), [8, 18]));
                }
                if self.who.is_some_and(crate::sim::clad) {
                    out.push((Slot::Store(1), [8, 36]));
                }
                let wide = (n as usize / 3).max(1);
                out.extend((0..n as usize).map(|i| (Slot::Store(i + 2), cell(i, wide, 80, 18))));
            }
            Kind::Bench(_, b) => {
                let (grid, made): (&[[i32; 2]], Option<[i32; 2]>) = match b {
                    Bench::Anvil => (&[[27, 47], [76, 47]], Some([134, 47])),
                    Bench::Grind => (&[[49, 19], [49, 40]], Some([129, 34])),
                    Bench::Smith => (&[[8, 48], [26, 48], [44, 48]], Some([98, 48])),
                    Bench::Loom => (&[[13, 26], [33, 26], [23, 45]], Some([143, 57])),
                    Bench::Chart => (&[[15, 15], [15, 52]], Some([145, 39])),
                    Bench::Enchant => (&[[15, 47], [35, 47]], None),
                    Bench::Beacon => (&[[136, 110]], None),
                };
                if b == Bench::Anvil {
                    out.push((Slot::Name, [59, 20]));
                }
                out.extend(grid.iter().enumerate().map(|(i, p)| (Slot::Grid(i), *p)));
                out.extend(made.map(|p| (Slot::Made, p)));
                if b == Bench::Loom {
                    out.extend((self.top * 4..self.weaves.len().min(self.top * 4 + 16)).map(|i| (Slot::Shape(i), [60 + (i % 4) as i32 * 14, 13 + (i / 4 - self.top) as i32 * 14])));
                }
                if b == Bench::Enchant {
                    out.extend((0..3).map(|i| (Slot::Offer(i), [60, 14 + i as i32 * 19])));
                }
                if b == Bench::Beacon {
                    let at = [[53, 22], [77, 22], [53, 47], [77, 47], [65, 72], [144, 47], [168, 47], [164, 107]];
                    out.extend(at.iter().enumerate().map(|(i, p)| (Slot::Power(i), *p)));
                }
            }
            _ => {}
        }
        let beacon = matches!(self.kind, Kind::Bench(_, Bench::Beacon));
        let left = if matches!(self.kind, Kind::Trade(_)) { 108 } else if beacon { 36 } else { 8 };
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
            Kind::Chest(p, _) | Kind::Furnace(p, _) | Kind::Shelf(p, _) | Kind::Brew(p) => Some((p, i)),
            Kind::Mount(id, _) => Some((crate::sim::Sim::pack_of(id), i)),
            _ => None,
        }
    }
    pub fn place<'a>(&'a mut self, s: Slot, bag: &'a mut Inventory, stores: &'a mut BTreeMap<At, Store>) -> Option<&'a mut Stack> {
        match s {
            Slot::Bag(i) => bag.slots.get_mut(i),
            Slot::Armor(i) => bag.armor.get_mut(i),
            Slot::Other => Some(&mut bag.off),
            Slot::Grid(i) => self.grid.get_mut(i),
            Slot::Store(i) => {
                let (p, i) = self.shelf(i)?;
                stores.get_mut(&p)?.items.get_mut(i)
            }
            Slot::Made | Slot::Shape(_) | Slot::Offer(_) | Slot::Power(_) | Slot::Name => None,
        }
    }
    /// What lies in a slot.
    pub fn at(&self, s: Slot, bag: &Inventory, stores: &BTreeMap<At, Store>) -> Stack {
        match s {
            Slot::Bag(i) => bag.slots[i],
            Slot::Armor(i) => bag.armor[i],
            Slot::Other => bag.off,
            Slot::Power(_) | Slot::Name => Stack::default(),
            Slot::Grid(i) => self.grid[i],
            Slot::Made => self.made,
            Slot::Shape(i) => self.shapes.get(i).copied().unwrap_or_default(),
            Slot::Offer(i) => self.offers.get(i).map_or_else(Stack::default, |o| o.gives),
            Slot::Store(i) => self.shelf(i).and_then(|(p, i)| stores.get(&p)?.items.get(i).copied()).unwrap_or_default(),
        }
    }
    /// Whether a slot takes such a thing.
    fn takes(&self, s: Slot, what: &Stack, book: &Recipes, blocks: &Blocks) -> bool {
        let name = || items::name(blocks, what.item);
        let known = crate::wares::book();
        match (s, self.kind) {
            (Slot::Armor(i), _) => what.info().and_then(|t| t.armor).is_some_and(|a| a.0 == i),
            (Slot::Made | Slot::Shape(_) | Slot::Offer(_) | Slot::Power(_) | Slot::Name, _) | (Slot::Store(2), Kind::Furnace(..)) => false,
            (Slot::Store(1), Kind::Furnace(..)) => items::fuel(&name()) > 0 || what.name() == "bucket",
            (Slot::Store(0), Kind::Furnace(_, k)) => book.cook[k as usize].contains_key(&what.item),
            (Slot::Store(i), Kind::Brew(_)) => match i {
                0..=2 => matches!(what.name(), "potion" | "splash_potion" | "lingering_potion" | "glass_bottle"),
                3 => {
                    let n = name();
                    known.brews.iter().any(|b| b.by.contains(&n))
                }
                _ => what.name() == "blaze_powder",
            },
            (Slot::Store(0), Kind::Mount(..)) => what.name() == "saddle",
            (Slot::Store(1), Kind::Mount(..)) => self.who.is_some_and(|w| crate::sim::dresses(w, &name())),
            // What is a box itself does not go into one.
            (Slot::Store(_), Kind::Shelf(_, Shelf::Box)) => !name().ends_with("shulker_box"),
            (Slot::Grid(i), Kind::Bench(_, b)) => {
                let n = name();
                match (b, i) {
                    (Bench::Enchant, 1) => n == "lapis_lazuli",
                    (Bench::Grind, _) => what.info().is_some_and(|w| w.lasts > 0) || !what.more.get().enchants.is_empty(),
                    (Bench::Smith, 0) => known.forges.iter().any(|f| f.template == n),
                    (Bench::Smith, 1) => known.forges.iter().any(|f| f.base.contains(&n)),
                    (Bench::Smith, _) => known.forges.iter().any(|f| f.addition.contains(&n)),
                    (Bench::Loom, 0) => n.ends_with("_banner"),
                    (Bench::Loom, 1) => crate::special::dye(&n).is_some(),
                    (Bench::Loom, _) => what.info().is_some_and(|w| !w.layers.is_empty()),
                    (Bench::Chart, 0) => n == "filled_map",
                    (Bench::Chart, _) => matches!(n.as_str(), "paper" | "map" | "glass_pane"),
                    (Bench::Beacon, _) => matches!(n.as_str(), "iron_ingot" | "gold_ingot" | "diamond" | "emerald" | "netherite_ingot"),
                    _ => true,
                }
            }
            _ => true,
        }
    }
    /// How many of a thing go on a slot.
    fn holds(&self, s: Slot, what: &Stack) -> u8 {
        let one = matches!((s, self.kind), (Slot::Armor(_), _) | (Slot::Store(0 | 1), Kind::Mount(..)) | (Slot::Store(0..=2), Kind::Brew(_)) | (Slot::Grid(0), Kind::Bench(_, Bench::Enchant | Bench::Beacon)));
        if one { 1 } else { most(what.item) }
    }
    /// Works out anew what the grid makes.
    pub fn refresh(&mut self, book: &Recipes, blocks: &Blocks) {
        self.stale = true;
        self.kept.clear();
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
            let grid = &self.grid[..side * side];
            self.made = book.made(grid, side).unwrap_or_default();
            // What looks at more than which things lie there comes first: a banner on a banner, a dye on a full box.
            if let Some((made, kept)) = crate::special::craft(grid, side, blocks) {
                (self.made, self.kept) = (made, kept);
            }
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
        if let Kind::Bench(_, b) = self.kind {
            (self.taken, self.paid) = (self.made, self.cost);
            match b {
                Bench::Anvil => {
                    self.grid[0] = Stack::default();
                    let n = if self.used > 0 { self.used } else { u8::MAX };
                    self.grid[1].take(n);
                }
                Bench::Grind => (self.grid[0], self.grid[1]) = Default::default(),
                Bench::Loom => {
                    self.grid[0].take(1);
                    self.grid[1].take(1);
                }
                _ => self.grid[..3].iter_mut().for_each(|s| _ = s.take(1)),
            }
            (self.made, self.stale) = (Stack::default(), true);
            return;
        }
        let kept = std::mem::take(&mut self.kept);
        for (_, s) in self.grid.iter_mut().enumerate().filter(|(i, s)| !s.empty() && !kept.contains(i)) {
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
            (Slot::Offer(i), _) if matches!(self.kind, Kind::Bench(..)) => self.wish = Some(i),
            (Slot::Name, _) => self.names = true,
            (Slot::Power(i), _) => self.choose(i),
            (Slot::Offer(i), _) => self.lay_out(i, bag),
            (Slot::Made, Press::Quick) => {
                // As many as the grid and the bag allow.
                let what = self.made;
                for _ in 0..if matches!(self.kind, Kind::Bench(..)) { 1 } else { 64 } {
                    if self.made.empty() || self.poor || self.made.item != what.item || !room(bag, &self.made) {
                        break;
                    }
                    bag.give(self.made);
                    self.consume(blocks, bag);
                    self.refresh(book, blocks);
                }
            }
            (Slot::Made, _) => {
                if !self.made.empty() && !self.poor && Recipes::room(&self.carried, &self.made) {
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
                    let most = self.holds(to, &what);
                    if let Some(t) = self.place(to, bag, stores) {
                        t.put_some(&mut what, most);
                    }
                }
                if let Some(t) = self.place(s, bag, stores) {
                    *t = if what.empty() { Stack::default() } else { what };
                }
            }
            _ => {
                let takes = self.carried.empty() || self.takes(s, &self.carried, book, blocks);
                let mut hand = self.carried;
                let most_there = self.holds(s, &hand);
                let fits = |s: &Stack| s.name().ends_with("bundle");
                let Some(t) = self.place(s, bag, stores) else { return };
                // `BundleItem.overrideStackedOnOther` and `overrideOtherStackedOnMe`.
                if fits(&hand) && (!t.empty() && how == Press::Whole && !fits(t) || t.empty() && how == Press::Part) {
                    if t.empty() {
                        if let Some(out) = crate::special::unstow(&mut hand, 0) {
                            *t = out;
                        }
                    } else {
                        crate::special::stow(&mut hand, t);
                    }
                    self.carried = hand;
                    self.refresh(book, blocks);
                    return;
                }
                if fits(t) && (hand.empty() && how == Press::Part || !hand.empty() && how == Press::Whole) {
                    if hand.empty() {
                        hand = crate::special::unstow(t, 0).unwrap_or_default();
                    } else {
                        crate::special::stow(t, &mut hand);
                    }
                    self.carried = if hand.empty() { Stack::default() } else { hand };
                    self.refresh(book, blocks);
                    return;
                }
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
                        t.put_some(&mut one, most_there);
                        hand = if hand.empty() { one } else { Stack { count: hand.count + one.count, ..hand } };
                    } else {
                        t.put_some(&mut hand, most_there);
                    }
                } else if hand.count <= most_there {
                    std::mem::swap(t, &mut hand);
                }
                self.carried = if hand.empty() { Stack::default() } else { hand };
            }
        }
        self.refresh(book, blocks);
    }
    /// `ServerPlaceRecipe`: lays a recipe out on the grid from what one has: one more of it each time, or as many as go.
    /// Whether there was enough; if not the grid is empty after it.
    pub fn lay(&mut self, r: &Recipe, all: bool, bag: &mut Inventory, book: &Recipes, blocks: &Blocks) -> bool {
        let side = self.side();
        let spots = Recipes::spots(r, side);
        if !Recipes::on(r, side as u8) || spots.is_empty() {
            return false;
        }
        let set = |c: u16| &book.sets[c as usize];
        let grid = self.grid;
        let same = (0..side * side).all(|i| match spots.iter().find(|s| s.0 == i) {
            Some(s) => !grid[i].empty() && set(s.1).contains(&grid[i].item),
            None => grid[i].empty(),
        });
        let there = if same { spots.iter().map(|s| grid[s.0].count).min().unwrap_or(0) } else { 0 };
        let before = bag.clone();
        for s in &mut self.grid[..side * side] {
            if !s.empty() && !bag.give(std::mem::take(s)).empty() {
                // No room for what lies there.
                (self.grid, *bag) = (grid, before);
                return false;
            }
        }
        // `Inventory.isUsableForCrafting`: nothing worn, enchanted or named.
        let plain = |s: &Stack| !s.empty() && s.worn == 0 && s.more.none();
        let mut have: Vec<(u16, u16)> = Vec::new();
        for s in bag.slots.iter().filter(|s| plain(s)) {
            match have.iter_mut().find(|h| h.0 == s.item) {
                Some(h) => h.1 += s.count as u16,
                None => have.push((s.item, s.count as u16)),
            }
        }
        // For so many of it each cell takes what there is most of.
        let share = |n: u8| -> Option<Vec<(usize, u16)>> {
            let mut left = have.clone();
            spots.iter().map(|&(at, c)| {
                let l = left.iter_mut().filter(|l| l.1 >= n as u16 && most(l.0) >= n && set(c).contains(&l.0)).max_by_key(|l| l.1)?;
                l.1 -= n as u16;
                Some((at, l.0))
            }).collect()
        };
        let want = if all { 64 } else { (there + 1).min(64) };
        let Some((n, cells)) = (1..=want).rev().find_map(|n| Some((n, share(n)?))) else {
            self.refresh(book, blocks);
            return false;
        };
        for (at, item) in cells {
            let mut need = n;
            for s in bag.slots.iter_mut().filter(|s| plain(s) && s.item == item) {
                need -= s.take(need).count;
            }
            self.grid[at] = Stack::new(item, n);
        }
        self.refresh(book, blocks);
        true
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
            Kind::Brew(_) => (0..5).map(Slot::Store).filter(|&t| self.takes(t, what, book, blocks)).collect(),
            Kind::Mount(_, n) => (0..2 + n as usize).map(Slot::Store).filter(|&t| self.takes(t, what, book, blocks)).collect(),
            // `EnchantmentMenu.quickMoveStack`: lapis is only ever the price.
            Kind::Bench(_, Bench::Enchant) if what.name() == "lapis_lazuli" => vec![Slot::Grid(1)],
            Kind::Bench(_, _) => {
                let slots = self.slots();
                slots.into_iter().map(|s| s.0).filter(|&t| matches!(t, Slot::Grid(_)) && self.takes(t, what, book, blocks)).collect()
            }
            Kind::Cutter if book.cut.iter().any(|c| c.0 == what.item) => vec![Slot::Grid(0)],
            _ => Vec::new(),
        };
        if to.is_empty() || self.kind == Kind::Bag {
            to.extend(if from < BAR { BAR..SLOTS } else { 0..BAR }.map(Slot::Bag));
        }
        to
    }
    /// A beacon's button: an effect its steps allow, or the one that says yes.
    fn choose(&mut self, i: usize) {
        match i {
            0..=4 if self.level >= POWERS[i].0 => {
                let same = self.powers[1] > 0 && self.powers[1] == self.powers[0];
                self.powers[0] = POWERS[i].1 + 1;
                if same {
                    self.powers[1] = self.powers[0];
                }
            }
            5 if self.level >= 4 => self.powers[1] = POWERS[5].1 + 1,
            6 if self.level >= 4 && self.powers[0] > 0 => self.powers[1] = self.powers[0],
            7 => self.wish = Some(0),
            _ => {}
        }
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


    /// Planks make a table; cobblestone smelts to stone; stone is cut to slabs.
    fn book(b: &Blocks) -> Recipes {
        let id = |n: &str| b.item(n).unwrap();
        let mut r = Recipes { sets: vec![vec![id("oak_planks")]], ..Default::default() };
        r.craft.push(Recipe { wide: 2, high: 2, cells: vec![0; 4], makes: Stack::new(id("crafting_table"), 1), page: 2, group: 0 });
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
    fn the_recipe_book_lays_out_one_more_each_time_and_all_at_once() {
        let b = Blocks::new(&crate::blocks::tests::states());
        let (book, planks) = (book(&b), b.item("oak_planks").unwrap());
        let r = book.craft[0].clone();
        let (mut bag, mut w) = (Inventory::default(), Window::new(Kind::Table));
        bag.slots[5] = Stack::new(planks, 15);
        assert!(w.lay(&r, false, &mut bag, &book, &b));
        // Two by two of three by three.
        assert_eq!(w.grid.map(|s| s.count), [1, 1, 0, 1, 1, 0, 0, 0, 0]);
        assert_eq!((b.get(w.made.item).block, bag.count(planks)), ("crafting_table", 11));
        assert!(w.lay(&r, false, &mut bag, &book, &b));
        assert_eq!((w.grid[4].count, bag.count(planks)), (2, 7));
        assert!(w.lay(&r, true, &mut bag, &book, &b));
        assert_eq!((w.grid[0].count, bag.count(planks)), (3, 3));
        // With too few it goes back to the bag.
        w.close(&mut bag);
        bag.slots.iter_mut().for_each(|s| *s = Stack::default());
        bag.slots[0] = Stack::new(planks, 3);
        assert!(!w.lay(&r, false, &mut bag, &book, &b) && w.made.empty() && bag.count(planks) == 3);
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
