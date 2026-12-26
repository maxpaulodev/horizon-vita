//! Items: every block of the world file, and a few things that are no block.
use crate::blocks::{Blocks, Info, Tool};
use crate::mobs::Species;

/// Items from here on are no blocks.
pub const THINGS: u16 = 0x8000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thing {
    Sword,
    Pickaxe,
    Axe,
    Shovel,
    Shears,
    Wheat,
    Carrot,
    Seeds,
    Meat,
    Apple,
    /// Pours water wherever it is used, and is never empty.
    Water,
    Egg(Species),
}
const PLAIN: [(Thing, &str); 11] = [
    (Thing::Sword, "sword"),
    (Thing::Pickaxe, "pickaxe"),
    (Thing::Axe, "axe"),
    (Thing::Shovel, "shovel"),
    (Thing::Shears, "shears"),
    (Thing::Wheat, "wheat"),
    (Thing::Carrot, "carrot"),
    (Thing::Seeds, "seeds"),
    (Thing::Meat, "meat"),
    (Thing::Apple, "apple"),
    (Thing::Water, "water_bucket"),
];

impl Thing {
    pub fn all() -> impl Iterator<Item = Thing> {
        PLAIN.iter().map(|p| p.0).chain(Species::ALL.into_iter().map(Thing::Egg))
    }
    pub fn id(self) -> u16 {
        THINGS + Self::all().position(|t| t == self).unwrap_or(0) as u16
    }
    pub fn of(item: u16) -> Option<Thing> {
        item.checked_sub(THINGS).and_then(|i| Self::all().nth(i as usize))
    }
    pub fn name(self) -> String {
        match self {
            Thing::Egg(s) => format!("{}_egg", s.name()),
            t => PLAIN.iter().find(|p| p.0 == t).map_or("", |p| p.1).into(),
        }
    }
    pub fn most(self) -> u8 {
        if matches!(self, Thing::Sword | Thing::Pickaxe | Thing::Axe | Thing::Shovel | Thing::Shears | Thing::Water) { 1 } else { 64 }
    }
    /// Health it gives back when eaten.
    pub fn food(self) -> f32 {
        match self {
            Thing::Meat => 6.0,
            Thing::Apple => 4.0,
            Thing::Carrot => 3.0,
            _ => 0.0,
        }
    }
    pub fn tool(self) -> Tool {
        match self {
            Thing::Sword => Tool::Sword,
            Thing::Pickaxe => Tool::Pickaxe,
            Thing::Axe => Tool::Axe,
            Thing::Shovel => Tool::Shovel,
            Thing::Shears => Tool::Shears,
            _ => Tool::None,
        }
    }
    /// Iron's strength.
    pub fn damage(self) -> f32 {
        match self {
            Thing::Sword => 6.0,
            Thing::Axe => 9.0,
            Thing::Pickaxe => 4.0,
            Thing::Shovel => 4.5,
            _ => 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Stack {
    /// A block's state, or [`THINGS`] and up. 0 with a count of 0 is an empty slot.
    pub item: u16,
    pub count: u8,
}
impl Stack {
    pub fn new(item: u16, count: u8) -> Self {
        Self { item, count }
    }
    pub fn empty(&self) -> bool {
        self.count == 0
    }
}

/// The name an item is saved and shown by.
pub fn name(blocks: &Blocks, item: u16) -> String {
    match Thing::of(item) {
        Some(t) => t.name(),
        None => blocks.info.get(item as usize).map_or(String::new(), |i| i.block.clone()),
    }
}
pub fn by_name(blocks: &Blocks, name: &str) -> Option<u16> {
    Thing::all().find(|t| t.name() == name).map(Thing::id).or_else(|| blocks.item(name))
}

pub const BAR: usize = 9;
/// The bar and three rows of nine.
pub const SLOTS: usize = 36;

#[derive(Clone, Debug, PartialEq)]
pub struct Inventory {
    pub slots: [Stack; SLOTS],
    pub held: usize,
}
impl Default for Inventory {
    fn default() -> Self {
        Self { slots: [Stack::default(); SLOTS], held: 0 }
    }
}
impl Inventory {
    pub fn hand(&self) -> Stack {
        self.slots[self.held]
    }
    /// Puts items in, onto their like first; returns how many did not fit.
    pub fn add(&mut self, item: u16, mut count: u8) -> u8 {
        let most = Thing::of(item).map_or(64, Thing::most);
        for like in [true, false] {
            for s in &mut self.slots {
                if count == 0 {
                    return 0;
                }
                if if like { !s.empty() && s.item == item && s.count < most } else { s.empty() } {
                    let have = if like { s.count } else { 0 };
                    let n = count.min(most - have);
                    *s = Stack::new(item, have + n);
                    count -= n;
                }
            }
        }
        count
    }
    /// Uses up one of what is held.
    pub fn spend(&mut self) {
        let s = &mut self.slots[self.held];
        s.count = s.count.saturating_sub(1);
        if s.count == 0 {
            *s = Stack::default();
        }
    }
    /// Picks an item from the creative list: selects it on the bar if it is there, else replaces what is held.
    pub fn pick(&mut self, item: u16) {
        if let Some(i) = self.slots[..BAR].iter().position(|s| !s.empty() && s.item == item) {
            self.held = i;
            return;
        }
        if !self.hand().empty() && let Some(i) = self.slots[..BAR].iter().position(Stack::empty) {
            self.held = i;
        }
        self.slots[self.held] = Stack::new(item, Thing::of(item).map_or(64, Thing::most));
    }
}

/// The share of a block one tick of mining takes away; 1 or more breaks it at once. As Horizon's `mining.rs`:
/// `Player.getDestroySpeed` and `BlockBehaviour.getDestroyProgress`, with iron tools.
pub fn mining(block: &Info, held: Option<Thing>, on_ground: bool, under_water: bool) -> f32 {
    if block.hardness < 0.0 {
        return 0.0;
    }
    let tool = held.map_or(Tool::None, Thing::tool);
    let right = tool != Tool::None && tool == block.tool;
    let mut speed = if right { 6.0 } else { 1.0 };
    if under_water {
        speed *= 0.2;
    }
    if !on_ground {
        speed /= 5.0;
    }
    speed / block.hardness / if right || !block.needs_tool { 30.0 } else { 100.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ticks(p: f32) -> i32 {
        (1.0 / p).ceil() as i32
    }
    #[test]
    fn blocks_break_in_minecrafts_times() {
        let b = Blocks::new(&crate::blocks::tests::states());
        let of = |n: &str| b.get(b.item(n).unwrap());
        // Its published times: stone by hand 7.5 s, with iron 0.4 s; dirt by hand 0.75 s.
        assert_eq!(ticks(mining(of("stone"), None, true, false)), 150);
        assert_eq!(ticks(mining(of("stone"), Some(Thing::Pickaxe), true, false)), 8);
        assert_eq!(ticks(mining(of("dirt"), None, true, false)), 15);
        assert_eq!(ticks(mining(of("dirt"), None, false, false)), 75);
        assert_eq!(mining(of("bedrock"), Some(Thing::Pickaxe), true, false), 0.0);
        assert!(mining(of("torch"), None, false, false) >= 1.0);
    }
    #[test]
    fn stacks_fill_before_new_ones_start() {
        let mut i = Inventory::default();
        assert_eq!(i.add(1, 60), 0);
        assert_eq!(i.add(2, 1), 0);
        assert_eq!(i.add(1, 10), 0);
        assert_eq!((i.slots[0], i.slots[1], i.slots[2]), (Stack::new(1, 64), Stack::new(2, 1), Stack::new(1, 6)));
        i.slots.fill(Stack::new(2, 64));
        assert_eq!(i.add(1, 5), 5);
        // A tool never stacks.
        let mut i = Inventory::default();
        i.add(Thing::Sword.id(), 2);
        assert_eq!((i.slots[0].count, i.slots[1].count), (1, 1));
    }
    #[test]
    fn every_item_is_found_by_its_name() {
        let b = Blocks::new(&crate::blocks::tests::states());
        for item in b.items.iter().copied().chain(Thing::all().map(Thing::id)) {
            assert_eq!(by_name(&b, &name(&b, item)), Some(item));
        }
    }
}
